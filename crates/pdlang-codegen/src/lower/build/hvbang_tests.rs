//! hvcc-mode `bang~` (libs/pd/bang~.pd on the run-time queue): the JIT of the ctx module bangs once at load and once
//! per `pdlang_process` call after the first, at that call's first sample, stamped with the previous call's start
//! (hvcc's process() posts `__hv_bang~` after its inbound drain; the next call drains it first). The trace is
//! hvcc's own for the same event list (crates/pdlang-codegen/testdata/bang-cycle220/pbang_mix.golden.txt, in ms at 48 kHz).
use super::*;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    _a: *const Atom,
    _n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    SEEN.with(|s| s.borrow_mut().push((ts, l)));
}

/// JIT run of the hvcc-mode ctx module over `calls` (each a `pdlang_process` of n samples): the prints as (ts, label).
fn jit(pd: &str, calls: &[i32]) -> Vec<(u32, String)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch_hvcc(pd).unwrap();
    let m = super::build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m.get_function("pdlang_host_print").expect("print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 4096];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    for &n in calls {
        unsafe { proc_.call(cp, out.as_mut_ptr(), n) };
    }
    SEEN.with(|s| s.borrow().clone())
}

const MIX: &str = include_str!("../../../testdata/bang-cycle220/pbang_mix.pd");

#[test]
fn bang_tilde_bangs_at_load_and_after_each_process_call() {
    let got = jit(MIX, &[96, 96, 48, 144, 96]);
    let want: Vec<(u32, String)> = [
        // call 0 (samples 0..96): the load bangs (bang~'s own loadbangs first: deeper), the user loadbang's metro
        (0, "CNT"),
        (0, "B2"),
        (0, "LB"),
        (0, "M"),
        (48, "DEL"),
        // call 1 (96..192): call 0's bang, stamped 0, runs first; its `del 1` (48) is already due
        (0, "CNT"),
        (0, "B2"),
        (48, "DEL"),
        (96, "M"),
        // call 2 (192..240): call 1's bang (96)
        (96, "CNT"),
        (96, "B2"),
        (144, "DEL"),
        (192, "M"),
        // call 3 (240..384): call 2's bang (192); its `del 1` is at 240, this call's start
        (192, "CNT"),
        (192, "B2"),
        (240, "DEL"),
        (288, "M"),
        // call 4 (384..480): call 3's bang (240)
        (240, "CNT"),
        (240, "B2"),
        (288, "DEL"),
        (384, "M"),
    ]
    .iter()
    .map(|(t, l)| (*t, l.to_string()))
    .collect();
    assert_eq!(got, want);
    // One call: only the load bangs (call 0's own bang waits for a next call).
    let one: Vec<String> = jit(MIX, &[96]).into_iter().map(|(_, l)| l).collect();
    assert_eq!(one, ["CNT", "B2", "LB", "M", "DEL"]);
}

/// `bang~ 5` bangs as the argument-less `bang~`: hvcc's libs/pd/bang~.pd writes no `\$k`, so the argument is ignored
/// (a bang at load, then one per call after the first, stamped with the previous call's start).
#[test]
fn bang_tilde_with_an_argument_bangs_as_without() {
    let with_arg = |a: &str| {
        format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 bang~{};\n#X obj 150 20 print o0;\n#X connect 0 0 1 0;\n\
             #X obj 300 250 sig~ 0;\n#X obj 300 300 dac~;\n#X connect 2 0 3 0;\n",
            a
        )
    };
    let calls = [64, 64, 128, 64];
    let got = jit(&with_arg(" 5"), &calls);
    let want: Vec<(u32, String)> = [0, 0, 64, 128]
        .iter()
        .map(|t| (*t, "o0".to_string()))
        .collect();
    assert_eq!(got, want);
    assert_eq!(jit(&with_arg(""), &calls), want);
    assert_eq!(jit(&with_arg(" 5 7"), &calls), want);
}

/// The per-call post is emitted only for a module with a `__hv_bang~` host target: a queue patch without `bang~` keeps
/// its single exported `pdlang_process` (no `.body`).
#[test]
fn only_a_bang_tilde_module_wraps_its_process() {
    let ctx = Context::create();
    let p = pdparse::parse_patch_hvcc(MIX).unwrap();
    let m = super::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
    assert!(m.get_function("pdlang_process.body").is_some());
    let plain = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 2;\n#X obj 0 0 print M;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let p = pdparse::parse_patch_hvcc(plain).unwrap();
    let m = super::build_ctx_module_from_graph_seeded(&ctx, "u", &p, None).expect("lowers");
    assert!(m.get_function("pdlang_process").is_some());
    assert!(m.get_function("pdlang_process.body").is_none());
}
