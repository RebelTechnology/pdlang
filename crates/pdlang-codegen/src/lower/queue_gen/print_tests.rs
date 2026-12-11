//! A pd-mode `print` on the run-time queue writes a run-time id after the selector as Pd's `atom_string` does
//! (src/m_atom.c:83-109): the JIT of the ctx module against the reference machine (`QueuePlan::run_host`) in both
//! pd modes, the printed texts pinned, and the quoted copy of the symbol table emitted only when a text needs it.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    _ts: u32,
    a: *const Atom,
    n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }.to_string_lossy();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    let t: Vec<String> = atoms
        .iter()
        .map(|x| match x.ty {
            0 => "bang".to_string(),
            1 => format!("{}", x.f),
            _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect();
    let line = format!("{}: {}", l, t.join(" "));
    SEEN.with(|s| s.borrow_mut().push(line));
}

/// A `metro 10` counter through `mod 3` into `makefilename fmt` into `print m`; `sel 1` bangs a `symbol` that holds
/// the last string into `print h`.
fn counter(fmt: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 metro 10;
#X obj 10 70 f;
#X obj 60 70 + 1;
#X obj 10 100 mod 3;
#X obj 10 130 makefilename {};
#X obj 10 160 print m;
#X obj 100 130 sel 1;
#X obj 100 160 symbol;
#X obj 100 190 print h;
#X obj 200 10 osc~ 440;
#X obj 200 40 dac~;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
#X connect 3 0 2 1;
#X connect 2 0 4 0;
#X connect 4 0 7 0;
#X connect 4 0 5 0;
#X connect 5 0 6 0;
#X connect 5 0 8 1;
#X connect 7 0 8 0;
#X connect 8 0 9 0;
#X connect 10 0 11 0;
#X connect 10 0 11 1;
",
        fmt
    )
}

fn patch(pd: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).unwrap();
    p.compat = mode;
    p
}

/// The JIT's prints over `blocks` blocks of 64 and whether the module holds the quoted table.
fn jit(pd: &str, mode: CompatMode, blocks: usize) -> (Vec<String>, bool) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let quoted = m.get_global("pdlang_qsyms_pr").is_some();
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
    let mut out = vec![0f32; 2 * 64];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    for _ in 0..blocks {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    }
    (SEEN.with(|s| s.borrow().clone()), quoted)
}

/// The reference machine's prints over the same samples.
fn reference(pd: &str, mode: CompatMode, blocks: usize) -> Vec<String> {
    let q = pdlang_control::control::ControlPlan::build(&patch(pd, mode))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    q.run(48000.0, 64 * blocks as u64)
        .into_iter()
        .map(|(_, l, v)| {
            let a: Vec<String> = v
                .iter()
                .map(|x| match x {
                    pdlang_control::control::TVal::Bang => "bang".to_string(),
                    pdlang_control::control::TVal::F(f) => format!("{}", f),
                    pdlang_control::control::TVal::S(s) => s.clone(),
                })
                .collect();
            format!("{}: {}", l, a.join(" "))
        })
        .collect()
}

#[test]
fn a_run_time_id_prints_quoted_and_the_quoted_table_is_emitted_only_when_needed() {
    // 25 ms: the counter's 0, 1, 2 at 0, 10 and 20 ms; at 10 ms the `sel 1` bang comes first and prints the
    // string of 0 the `symbol` holds.
    let blocks = 48000 * 25 / 1000 / 64;
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (fmt, want) in [
            (
                "%3d",
                [
                    "m: symbol \\ \\ 0",
                    "h: symbol \\ \\ 0",
                    "m: symbol \\ \\ 1",
                ],
            ),
            (
                "a\\;%d",
                ["m: symbol a\\;0", "h: symbol a\\;0", "m: symbol a\\;1"],
            ),
            ("x\\\\%d", ["m: symbol x0", "h: symbol x0", "m: symbol x1"]),
        ] {
            let pd = counter(fmt);
            let (got, quoted) = jit(&pd, mode, blocks);
            assert_eq!(got, reference(&pd, mode, blocks), "{:?} {}", mode, fmt);
            assert_eq!(&got[..3], &want[..], "{:?} {}", mode, fmt);
            assert_eq!(quoted, fmt != "x\\\\%d", "{:?} {}", mode, fmt);
        }
    }
}
