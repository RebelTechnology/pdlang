//! Cycle 84 (w1-dac): B93 (a `threshold~` bang computed at a process() call's last sample is sent at the start of
//! the next call, never when there is none) and B76 (e) (a message into env~'s plain inlet~ is dropped; an env~ with
//! no input reads the zero buffer). Quotes `harness/evidence/dac-cycle84/hvcc_quotes84.txt` M18-M32.

use super::*;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, u32, f32)>> = const { RefCell::new(Vec::new()) };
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
    SEEN.with(|s| s.borrow_mut().push((ts, l, atoms[0].ty, atoms[0].f)));
}

/// The ctx ABI, JIT-run for `total` samples in process() calls of `parts` (cycled): the prints.
fn prints(pd: &str, total: u32, parts: &[u32]) -> Vec<(u32, String, u32, f32)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch_hvcc(pd).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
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
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let (mut left, mut k) = (total, 0usize);
    while left > 0 {
        let c = parts[k % parts.len()].min(left);
        k += 1;
        let mut out = vec![0f32; 2 * c as usize];
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        left -= c;
    }
    SEEN.with(|s| s.borrow().clone())
}

/// The ramp 1023 - n into `threshold~ 0.5 0 0.5 0` (probe ctl/t84_thr_rest.pd): a trigger at sample 0, a rest at
/// sample 1023.
const THR_REST: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ -1;\n#X obj 150 20 rpole~;\n\
                        #X obj 150 50 sig~ 1;\n#X obj 280 20 +~ 1024;\n#X obj 410 20 dac~;\n\
                        #X obj 540 20 threshold~ 0.5 0 0.5 0;\n#X obj 20 70 print tr;\n#X obj 150 70 print rs;\n\
                        #X connect 0 0 1 0;\n#X connect 2 0 1 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n\
                        #X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n";

/// M19 M23 M25: a bang computed at sample n is sent before sample n + 1 -- the next call's first sample when n ends
/// its call -- stamped n; it is printed iff the render goes on past n, whatever the call partition.
#[test]
fn threshold_last_sample_bang_waits_for_the_next_call() {
    let bang = |ts: u32, l: &str| (ts, l.to_string(), 0u32, 0.0f32);
    for total in [1023u32, 1024, 1025, 2048] {
        let mut want = vec![bang(0, "tr")];
        if total > 1024 {
            want.push(bang(1023, "rs"));
        }
        for parts in [
            &[1024u32][..],
            &[1],
            &[7, 64, 1000],
            &[1023, 1],
            &[512],
            &[1000, 23, 1, 1],
        ] {
            let got: Vec<(u32, String, u32, f32)> = prints(THR_REST, total, parts)
                .into_iter()
                .map(|(t, l, ty, _)| (t, l, ty, 0.0))
                .collect();
            assert_eq!(got, want, "total {} parts {:?}", total, parts);
        }
    }
}

/// M26-M28: a float into env~'s plain inlet~ reaches nothing (the patch lowers as if the edge were absent, one
/// warning); M29-M32: an env~ with no input prints 0 every period (stamped the call's start + 1).
#[test]
fn env_plain_inlet_and_no_input() {
    let with_float = "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 0.5;\n#X obj 150 20 env~ 256;\n\
                      #X obj 280 20 print o0;\n#X obj 410 20 loadbang;\n#X msg 540 20 0.25;\n\
                      #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n";
    let without = "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 0.5;\n#X obj 150 20 env~ 256;\n\
                   #X obj 280 20 print o0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let (dropped, warns) = pdlang_control::control::drop_plain_inlet_messages(
        &pdparse::parse_patch_hvcc(with_float).unwrap(),
    );
    assert_eq!(warns.len(), 1, "{:?}", warns);
    assert!(warns[0].contains("signal inlet 0 of `env~`"), "{:?}", warns);
    assert!(!dropped
        .edges
        .iter()
        .any(|e| e.dst_node == 1 && e.src_node == 4));
    let a = prints(with_float, 2048, &[1024]);
    assert_eq!(a, prints(without, 2048, &[1024]));
    assert_eq!(a.len(), 7, "{:?}", a);
    let noin = "#N canvas 0 0 900 700 10;\n#X obj 20 20 env~ 512 100;\n#X obj 20 60 print z;\n\
                #X connect 0 0 1 0;\n";
    let z = prints(noin, 1024, &[1024]);
    assert_eq!(z.len(), 6, "{:?}", z);
    assert!(
        z.iter()
            .all(|(t, l, ty, f)| *t == 1 && l == "z" && *ty == 1 && f.to_bits() == 0),
        "{:?}",
        z
    );
}
