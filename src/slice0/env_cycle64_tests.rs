use super::*;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, f32)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    a: *const Atom,
    n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    SEEN.with(|s| s.borrow_mut().push((ts, l, atoms[0].f)));
}

/// JIT run of `total` samples in blocks `parts` (cycled); returns (prints, L channel).
fn jit(pd: &str, total: u32, parts: &[u32]) -> (Vec<(u32, String, f32)>, Vec<f32>) {
    jit_o(pd, total, parts, 0)
}

/// [`jit`] after the IR mid-end at `level` (cycle 114, B114), run for the host target as the native emit does.
fn jit_o(pd: &str, total: u32, parts: &[u32], level: u8) -> (Vec<(u32, String, f32)>, Vec<f32>) {
    use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch_hvcc(pd).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    assert!(
        m.get_function("pdlang_env_init0").is_some(),
        "the env~ kernels exist"
    );
    if level > 0 {
        let triple = TargetMachine::get_default_triple();
        let tm = Target::from_triple(&triple)
            .unwrap()
            .create_target_machine(
                &triple,
                &TargetMachine::get_host_cpu_name().to_string(),
                &TargetMachine::get_host_cpu_features().to_string(),
                OptimizationLevel::Aggressive,
                RelocMode::PIC,
                CodeModel::Default,
            )
            .unwrap();
        m.set_triple(&triple);
        m.set_data_layout(&tm.get_target_data().get_data_layout());
        crate::midend::run(&m, &tm, level).expect("mid-end");
        m.verify().expect("verifies after the mid-end");
    }
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, hook as *const () as usize);
    }
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut left = total;
    let mut k = 0usize;
    let mut l = Vec::new();
    while left > 0 {
        let c = parts[k % parts.len()].min(left);
        k += 1;
        let mut out = vec![0f32; 2 * c as usize];
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c as usize]);
        left -= c;
    }
    (SEEN.with(|s| s.borrow().clone()), l)
}

/// sEnv HV_SIMD_NONE (quotes fire2-cycle64 [E5]-[E7]) in f32, the reference for the JIT.
fn env_ref(x: impl Fn(usize) -> f32, total: usize, w: usize, p: usize) -> Vec<(usize, f32)> {
    let mut h: Vec<f32> = (0..w)
        .map(|i| {
            let a = ((2.0 * std::f64::consts::PI * i as f64) as f32) / ((w - 1) as f32);
            0.5f32 * (1.0f32 - a.cos())
        })
        .collect();
    let s: f32 = h.iter().fold(0.0f32, |acc, v| acc + *v);
    for v in h.iter_mut() {
        *v /= s;
    }
    let k: f32 = "4.342944819032518".parse().unwrap();
    let (mut buf, mut n, mut out) = (vec![0f32; 2 * w], 0usize, Vec::new());
    for i in 0..total {
        buf[n] = x(i) * x(i);
        n += 1;
        if n >= w {
            let mut sum = 0.0f32;
            for (hv, bv) in h.iter().zip(&buf[..w]) {
                sum += *hv * *bv;
            }
            let db = k * sum.ln() + 100.0;
            out.push((i, if db < 0.0 { 0.0 } else { db }));
            buf.copy_within(p..n, 0);
            n -= p;
        }
    }
    out
}

const P64A: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 50 env~;\n\
                        #X obj 10 90 print E;\n#X obj 120 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                        #X connect 0 0 3 0;\n";

/// [Q1] [Q2]: the stamp is the process() call's START + 1 (blocks of 1000: 1001, 1001, 2001, 2001; blocks of 1:
/// the completing frame + 1), the value equals the f32 reference, a message queued in the LAST frame of the
/// render does not run inside it.
#[test]
fn env_stamp_is_block_start_plus_one() {
    let r = env_ref(|_| 0.5, 3000, 1024, 512);
    assert_eq!(
        r.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![1023, 1535, 2047, 2559]
    );
    let (p, _) = jit(P64A, 3000, &[1000]);
    let st: Vec<u32> = p.iter().map(|x| x.0).collect();
    assert_eq!(st, vec![1001, 1001, 2001, 2001]);
    for (k, (_, l, v)) in p.iter().enumerate() {
        assert_eq!(l, "E");
        assert_eq!(v.to_bits(), r[k].1.to_bits(), "print {}", k);
    }
    let (p1, _) = jit(P64A, 3000, &[1]);
    assert_eq!(
        p1.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![1024, 1536, 2048, 2560]
    );
    let (p7, _) = jit(P64A, 3000, &[7, 1500, 64]);
    assert_eq!(p7.len(), 4);
    // 2560 samples: the 4th window completes in frame 2559, its message would run before frame 2560
    let (pe, _) = jit(P64A, 2560, &[1024]);
    assert_eq!(pe.len(), 3);
}

/// [E5] window / period args on a ramp (p64b's class) and an env~ value driving a queue sig~ (p64c's class): the
/// sig~ takes the value from the frame after the window completes; partitions agree.
#[test]
fn env_args_ramp_and_sig_target() {
    let ramp = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 1 10;\n#X obj 10 70 line~;\n\
                    #X obj 10 110 env~ 256 128;\n#X obj 10 150 print E;\n#X obj 120 150 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n";
    let (p, l) = jit(ramp, 700, &[64]);
    let r = env_ref(|i| l[i], 700, 256, 128);
    assert_eq!(p.len(), r.len());
    for (k, (_, _, v)) in p.iter().enumerate() {
        assert_eq!(v.to_bits(), r[k].1.to_bits(), "print {}", k);
    }
    let (p2, _) = jit(ramp, 700, &[1, 13, 300]);
    assert_eq!(
        p2.iter().map(|x| x.2.to_bits()).collect::<Vec<_>>(),
        p.iter().map(|x| x.2.to_bits()).collect::<Vec<_>>()
    );
    let sig = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 50 env~;\n#X obj 10 90 / 100;\n\
                   #X obj 10 130 sig~;\n#X obj 10 170 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                   #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let (_, l) = jit(sig, 1100, &[64]);
    let v = env_ref(|_| 0.5, 1100, 1024, 512)[0].1 / 100.0;
    assert_eq!(l[1023].to_bits(), 0f32.to_bits());
    assert_eq!(l[1024].to_bits(), v.to_bits());
    assert_eq!(l[1099].to_bits(), v.to_bits());
}

/// Cycle 114 (w1-midend, B114): `env~ 0` (window clamped to 1, harness/forms/probes/f83_ev07.pd) makes the Hann
/// weight 0.5 * (1 - cosf(0 / 0)): hvcc divides at run time and prints the target's default NaN (x86-64: sign set,
/// `-nan`). The printed value is the same NaN at every mid-end level (LLVM folds a constant 0/0 to `+nan`).
#[test]
fn env_window_one_nan_does_not_depend_on_folding() {
    let pd = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 50 env~ 0;\n\
              #X obj 10 90 print o0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let (p0, _) = jit_o(pd, 256, &[64], 0);
    assert!(!p0.is_empty(), "env~ 0 prints");
    assert!(p0.iter().all(|x| x.2.is_nan()), "every print is a NaN");
    #[cfg(target_arch = "x86_64")]
    assert!(
        p0.iter().all(|x| x.2.is_sign_negative()),
        "x86-64's default NaN (hvcc's -nan)"
    );
    for level in 1..=3u8 {
        let (p, _) = jit_o(pd, 256, &[64], level);
        assert_eq!(
            p.iter().map(|x| (x.0, x.2.to_bits())).collect::<Vec<_>>(),
            p0.iter().map(|x| (x.0, x.2.to_bits())).collect::<Vec<_>>(),
            "-O{} prints the -O0 NaN",
            level
        );
    }
}
