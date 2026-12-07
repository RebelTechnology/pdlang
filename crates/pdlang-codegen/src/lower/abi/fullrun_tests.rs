//! The mid-end's full-tick path of a tick run (`midend::split_tick_runs`): every pd filter with a tick-end step, in
//! the sample loop and in the block loop, in both pd modes, is split (a body over the size limit is not), the split
//! module verifies, and its output is the unsplit module's, bit for bit, for every split of the frames into host
//! calls: whole ticks, part ticks, calls of 1 frame, calls that start inside a tick. The same through the whole -O2
//! mid-end. hvcc mode and the lowering's own IR are never split.
use super::super::*;
use super::noalias_tests::ctx_module;
use super::test_proc::PlanarProcIn;
use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const TOTAL: usize = 256;

/// `[adc~] -> [<obj>] -> [dac~]`, with `pin` an `[r pin]` (a host receive: the block loop) into inlet `pin`, and
/// `extra` more wires.
fn probe(obj: &str, pin: Option<usize>, extra: &str) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r pin;\n\
         #X obj 20 110 {};\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X connect 3 0 1 1;\n{}",
        obj, extra
    );
    if let Some(i) = pin {
        s.push_str(&format!("#X connect 2 0 3 {};\n", i));
    }
    s
}

/// (name, patch, how many runs split): each filter with a tick-end step, in each loop.
fn probes() -> Vec<(String, String, usize)> {
    let objs = [
        ("lop~ 500", 1, "", 1),
        // hip~'s two run copies (`coef < 1` and the per-sample test), each split
        ("hip~ 500", 1, "", 2),
        ("rpole~ 0.9", 1, "", 1),
        ("cpole~ 0.9 0", 2, "", 1),
        ("slop~ 1000 0.5 0.5 0.5 0.5", 1, "", 1),
        ("bp~ 1000 10", 1, "", 1),
        // the exact osc~'s block-end phase rounding (the input its frequency, `pin` its phase)
        ("osc~", 1, "", 1),
        // vcf~'s centre inlet is wired too; its body is over the limit
        ("vcf~ 2", 2, "#X connect 0 0 3 1;\n", 0),
    ];
    let mut v = Vec::new();
    for (obj, inlet, extra, splits) in objs {
        v.push((format!("{obj} loop"), probe(obj, None, extra), splits));
        v.push((
            format!("{obj} block loop"),
            probe(obj, Some(inlet), extra),
            splits,
        ));
    }
    v
}

fn with_pin<R>(f: impl FnOnce() -> R) -> R {
    pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), f)
}

/// A host input with small values Pd flushes (`PD_BIGORSMALL`) among ordinary ones.
fn input() -> Vec<f32> {
    let mut x = 0x2545_f491u32;
    (0..TOTAL)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            if i % 37 == 5 {
                1e-30
            } else {
                (x as f32 / u32::MAX as f32) * 2.0 - 1.0
            }
        })
        .collect()
}

const SPLITS: [&[usize]; 6] = [
    &[256],
    &[128, 128],
    &[64, 64, 64, 64],
    &[100, 28, 64, 64],
    &[1, 63, 1, 65, 62, 64],
    &[37, 91, 128],
];

/// The left channel of `m` over [`TOTAL`] frames of [`input`], per split of [`SPLITS`] (in host calls of it, from
/// a fresh state).
fn render(m: &inkwell::module::Module) -> Vec<Vec<f32>> {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = PlanarProcIn::get(&ee).unwrap();
    let inp = input();
    let sz = unsafe { size.call() } as usize;
    SPLITS
        .iter()
        .map(|split| {
            let mut st = vec![0u128; sz / 16 + 1];
            unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
            let mut out = Vec::with_capacity(TOTAL);
            let mut at = 0;
            for &n in split.iter() {
                let mut o = vec![0f32; 2 * n];
                unsafe {
                    pr.call(
                        st.as_mut_ptr() as *mut u8,
                        inp[at..at + n].as_ptr(),
                        1,
                        o.as_mut_ptr(),
                        n as i32,
                    )
                };
                out.extend_from_slice(&o[..n]);
                at += n;
            }
            out
        })
        .collect()
}

fn host_tm() -> TargetMachine {
    let triple = TargetMachine::get_default_triple();
    Target::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .unwrap()
}

fn same(a: &[f32], b: &[f32]) -> Option<usize> {
    a.iter()
        .zip(b)
        .position(|(x, y)| x.to_bits() != y.to_bits())
}

#[test]
fn a_split_run_renders_as_the_unsplit_one() {
    Target::initialize_native(&InitializationConfig::default()).expect("native");
    let tm = host_tm();
    for (name, text, splits) in probes() {
        for mode in PD_MODES {
            let c = Context::create();
            let build = || with_pin(|| ctx_module(&c, &text, mode, DEFAULT_MAX_SR));
            let base = build();
            let split = build();
            let n = crate::midend::split_tick_runs(&split);
            assert_eq!(n, splits, "{name} {mode:?}: runs split");
            split
                .verify()
                .unwrap_or_else(|e| panic!("{name} {mode:?}: {e}"));
            let ir = split.print_to_string().to_string();
            assert_eq!(
                ir.contains("i.body.part:"),
                splits > 0,
                "{name} {mode:?}\n{ir}"
            );
            assert_eq!(
                ir.contains("i.body.hip.part:"),
                splits == 2,
                "{name} {mode:?}\n{ir}"
            );
            let o2 = build();
            o2.set_triple(&tm.get_triple());
            o2.set_data_layout(&tm.get_target_data().get_data_layout());
            crate::midend::run(&o2, &tm, 2).expect("O2");
            let want = render(&base);
            for (what, m) in [("split", &split), ("O2", &o2)] {
                for ((s, w), g) in SPLITS.iter().zip(&want).zip(render(m)) {
                    assert_eq!(
                        same(w, &g),
                        None,
                        "{name} {mode:?} {what} calls {s:?}: first differing frame"
                    );
                }
            }
        }
    }
}

/// hvcc mode has no tick run; the -O0 mid-end and the lowering leave a pd-mode run as it is.
#[test]
fn only_an_optimised_pd_mode_tick_run_is_split() {
    let text = probe("lop~ 500", None, "");
    let c = Context::create();
    let m = ctx_module(&c, &text, CompatMode::Hvcc, DEFAULT_MAX_SR);
    assert_eq!(crate::midend::split_tick_runs(&m), 0);
    for mode in PD_MODES {
        let m = ctx_module(&c, &text, mode, DEFAULT_MAX_SR);
        assert!(!m.print_to_string().to_string().contains(".part"));
        crate::init_all_targets();
        crate::midend::run(&m, &host_tm(), 0).expect("O0");
        assert!(!m.print_to_string().to_string().contains(".part"));
    }
}

/// `-Os` does not split a pd-mode tick run (the copy doubles its body's code), which -O2 does.
#[test]
fn os_does_not_split_a_tick_run() {
    let text = probe("lop~ 500", None, "");
    crate::init_all_targets();
    let tm = host_tm();
    for mode in PD_MODES {
        for (level, split) in [(2, true), (crate::midend::OS_LEVEL, false)] {
            let c = Context::create();
            let m = ctx_module(&c, &text, mode, DEFAULT_MAX_SR);
            m.set_triple(&tm.get_triple());
            m.set_data_layout(&tm.get_target_data().get_data_layout());
            crate::midend::run(&m, &tm, level).expect("mid-end");
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.contains(".part"), split, "{mode:?} level {level}\n{ir}");
        }
    }
}
