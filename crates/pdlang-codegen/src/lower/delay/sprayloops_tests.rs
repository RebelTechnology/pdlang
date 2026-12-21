//! Three pd-mode lifts on the way to the FFT-corpus patch `sprayloops.pd` (docs/DESIGN-delay.md section 11):
//!
//! * the capped delay pool (`delay-pool-cap`): the compiled queue drops a schedule into a full pool and posts the
//!   box's first drop, exactly as the queue's reference run does;
//! * a `$0` delay-line name in the ROOT file is resolved, in every mode (hvcc mode refuses a `$1` one);
//! * a signal table reader beside a delay line inside a sub-patch builds in the pd modes, beside a signal table
//!   writer too (`lower/delay/tabwrite_order_tests.rs`); hvcc mode keeps its per-graph order refusal.
//!
//! The renders against libpd: the p299 / p300 / p301 rows of `tests/cases/vanobj.mk`.

use crate::lower::*;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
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
    let t: Vec<String> = atoms
        .iter()
        .map(|x| match x.ty {
            0 => "bang".to_string(),
            1 => format!("{:?}", x.f),
            _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect();
    SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
}

/// The front end the driver uses (`load_patch_file_mode`: `$` resolution and abstraction loading) under `mode`.
fn loaded(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

/// JIT the ctx module and render `n` frames in one call: the left channel and the prints.
fn render(p: &Patch, n: usize) -> (Vec<f32>, Vec<(u32, String, String)>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, hook as *const () as usize);
    }
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0.0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    (out[..n].to_vec(), SEEN.with(|s| s.borrow().clone()))
}

/// The error a build of `p` refuses with.
fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).map(|_| ());
    match r {
        Ok(()) => panic!("builds; a refusal was expected"),
        Err(e) => e.into_text(),
    }
}

/// loadbang -> metro 1 -> pipe 1000 -> print p, beside a tone (1001 messages would be pending: the pool keeps 256).
const CAPPED: &str = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1;\n\
                      #X obj 10 70 pipe 1000;\n#X obj 10 100 print p;\n#X obj 120 10 osc~ 440;\n\
                      #X obj 120 40 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                      #X connect 4 0 5 0;\n";

/// The compiled queue drops a schedule into a full capped pool and posts the first drop once: its whole trace is the
/// queue's reference run's (`QueuePlan::run`), and the one `error` line is the cap's.
#[test]
fn compiled_capped_pool_drops_as_the_reference_run() {
    for mode in PD_MODES {
        let p = loaded(CAPPED, mode);
        let q = pdlang_control::control::build_queue(&p).expect("the queue takes it");
        assert_eq!(q.capped_warnings().len(), 1, "{:?}", mode);
        // two seconds: the first drop at 256 ms, the kept messages out from 1000 ms
        let n = 2 * 48000;
        let (_, got) = render(&p, n);
        let want: Vec<(u32, String, String)> = q
            .run(48000.0, n as u64)
            .into_iter()
            .map(|(t, l, v)| {
                let s: Vec<String> = v
                    .iter()
                    .map(|x| match x {
                        pdlang_control::control::TVal::Bang => "bang".to_string(),
                        pdlang_control::control::TVal::F(f) => format!("{:?}", f),
                        pdlang_control::control::TVal::S(s) => s.clone(),
                    })
                    .collect();
                (t, l, s.join(" "))
            })
            .collect();
        assert_eq!(got, want, "{:?}", mode);
        let errs: Vec<&(u32, String, String)> = got.iter().filter(|x| x.1 == "error").collect();
        assert_eq!(errs.len(), 1, "{:?}", mode);
        assert_eq!(
            errs[0].2, "pipe: pending capacity 256 full: message dropped",
            "{:?}",
            mode
        );
    }
}

/// The queue's reference run (`QueuePlan::run`) of `q` over `n` frames, as the hook's lines.
fn reference(q: &pdlang_control::control::QueuePlan, n: usize) -> Vec<(u32, String, String)> {
    q.run(48000.0, n as u64)
        .into_iter()
        .map(|(t, l, v)| {
            let s: Vec<String> = v
                .iter()
                .map(|x| match x {
                    pdlang_control::control::TVal::Bang => "bang".to_string(),
                    pdlang_control::control::TVal::F(f) => format!("{:?}", f),
                    pdlang_control::control::TVal::S(s) => s.clone(),
                })
                .collect();
            (t, l, s.join(" "))
        })
        .collect()
}

/// `--max-pending-messages=<n>` (`with_max_pending_messages`): the compiled queue keeps the cap's pool. At 4 a
/// metro 1 -> pipe 50 keeps 4 pending messages and drops the 5th, posting once with the cap of 4; at 64 a
/// metro 1 -> pipe 100 (proven within the default 256) keeps 64; at 256 (the default) a metro 1 -> pipe 1000 keeps
/// 256. Each trace is the reference run's.
#[test]
fn compiled_pool_keeps_the_flag_cap() {
    use pdlang_control::control::with_max_pending_messages;
    let pipe = |delay: &str| CAPPED.replace("pipe 1000", &format!("pipe {}", delay));
    // (cap, pipe delay, frames, the kept messages printed in them)
    let cases = [
        (4u32, "50", 99 * 48, 4usize),
        (64, "100", 199 * 48, 64),
        (256, "1000", 1300 * 48, 256),
    ];
    for (cap, delay, n, kept) in cases {
        for mode in PD_MODES {
            let p = loaded(&pipe(delay), mode);
            with_max_pending_messages(cap, || {
                let q = pdlang_control::control::build_queue(&p).expect("the queue takes it");
                // the pipe (the one capped delay; the metro's own delay comes first)
                let d = q
                    .delays
                    .iter()
                    .find(|d| d.capped.is_some())
                    .expect("the pipe");
                assert_eq!((d.capped.is_some(), d.slots), (true, cap), "{:?}", mode);
                let (_, got) = render(&p, n);
                assert_eq!(got, reference(&q, n), "{:?} cap {}", mode, cap);
                let errs: Vec<&(u32, String, String)> =
                    got.iter().filter(|x| x.1 == "error").collect();
                assert_eq!(errs.len(), 1, "{:?} cap {}", mode, cap);
                assert_eq!(
                    errs[0].2,
                    format!("pipe: pending capacity {} full: message dropped", cap),
                    "{:?}",
                    mode
                );
                assert_eq!(
                    got.iter().filter(|x| x.1 == "p").count(),
                    kept,
                    "{:?}",
                    mode
                );
            });
        }
    }
}

/// `osc~` into `delwrite~ NAME 100`, `delread~ NAME 10` into `dac~` at the root.
fn root_line(name: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 delwrite~ {name} 100;\n\
         #X obj 10 70 delread~ {name} 10;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    )
}

/// A root `$0` delay-line name renders as the same patch with a plain name in every mode (hvcc mode resolves it to
/// hvcc's root `$0`); a root `$1` delay-line name keeps hvcc mode's refusal text.
#[test]
fn root_dollar_zero_delay_name_is_resolved() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let (a, _) = render(&loaded(&root_line("\\$0x"), mode), 4096);
        let (b, _) = render(&loaded(&root_line("x"), mode), 4096);
        assert_eq!(a, b, "{:?}", mode);
        assert!(a.iter().any(|v| *v != 0.0), "{:?}: audible", mode);
        // `vd~` and `delread4~` read the resolved name too
        for rd in ["vd~", "delread4~"] {
            let t = format!(
                "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 delwrite~ \\$0-y 100;\n\
                 #X obj 10 70 sig~ 10;\n#X obj 10 100 {rd} \\$0-y;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n"
            );
            let p = loaded(&t, mode);
            assert!(
                p.nodes
                    .iter()
                    .all(|n| n.args.iter().all(|a| !format!("{:?}", a).contains('$'))),
                "{:?} {}",
                mode,
                rd
            );
            render(&p, 1024);
        }
    }
    let e = refusal(&loaded(&root_line("\\$1x"), CompatMode::Hvcc));
    assert!(
        e.contains("delwrite~ (node 1) table name `\\$1x` contains `$`: dollar-argument names are not supported"),
        "{}",
        e
    );
}

/// An array `tb`, a sub-patch with a delay line, and `tabreceive~ tb` beside it (plus `extra`) into `dac~`.
fn sub_line_beside(extra: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 delwrite~ dl 100;\n#X obj 10 70 delread~ dl 10;\n#X obj 10 100 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X restore 10 40 pd sub;\n#X obj 100 10 tabreceive~ tb;\n#X obj 10 70 +~;\n\
         #X obj 10 100 dac~;\n{}#N canvas 0 0 1 1 (subpatch) 0;\n#X array tb 64 float 0;\n#X restore 0 0 graph;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
        extra
    )
}

const ORDER_TEXT: &str = "a patch with a delay line inside a signal sub-patch AND a signal send / receive / throw / \
                          catch / table object is not lowered: their relative order in hvcc's per-graph schedule is \
                          not modelled";

/// A table reader beside a sub-patch delay line builds in the pd modes, with no signal object that writes a table and
/// with a `tabsend~` of its table (no signal path from it to the delay line: the reader sees the sender's samples
/// whatever the delay lines' place, and the line the same input), and hvcc mode keeps the per-graph order refusal,
/// text unchanged.
#[test]
fn order_free_table_reader_beside_a_sub_patch_delay_line() {
    let free = sub_line_beside("");
    let written = sub_line_beside("#X obj 200 10 tabsend~ tb;\n");
    for mode in PD_MODES {
        let (out, _) = render(&loaded(&free, mode), 1024);
        assert!(out.iter().any(|v| *v != 0.0), "{:?}: audible", mode);
        let (w, _) = render(&loaded(&written, mode), 1024);
        assert!(w.iter().any(|v| *v != 0.0), "{:?}: audible", mode);
        // The unconnected `tabsend~` writes zeros, Pd's silent input, which the receiver adds to the line's read.
        assert_eq!(w, out, "{:?}", mode);
    }
    let e = refusal(&loaded(&free, CompatMode::Hvcc));
    assert!(e.contains(ORDER_TEXT), "{}", e);
    assert!(e.contains("tabreceive~ (node"), "{}", e);
}

/// A delay read beside 4 sub-patch boxes of 3 connected signal outlets (6^4 outlet orders, more than pdlang tries one
/// by one) builds in the pd modes: the flattened patch keeps each box's outlet ranks, so Pd's sort walks them in outlet
/// order (docs/DESIGN-delay.md section 12). The reader, a source, sorts before its writer.
#[test]
fn many_box_outlets_follow_their_ranks() {
    let mut t = String::from(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 delwrite~ d 100;\n\
         #X obj 10 70 delread~ d 10;\n#X obj 10 100 dac~;\n",
    );
    for k in 0..4 {
        t.push_str(&format!(
            "#N canvas 0 0 450 300 s{k} 0;\n#X obj 10 10 osc~ {};\n#X obj 10 40 outlet~;\n#X obj 60 40 outlet~;\n\
             #X obj 110 40 outlet~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n\
             #X restore {} 130 pd s{k};\n",
            k + 1,
            10 + 60 * k
        ));
    }
    // the boxes are nodes 4..=7; each outlet into the reader's `dac~` and the writer's input
    let mut c = String::from("#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n");
    for k in 0..4 {
        for o in 0..3 {
            c.push_str(&format!(
                "#X connect {} {o} {} 0;\n",
                4 + k,
                if o == 1 { 1 } else { 3 }
            ));
        }
    }
    t.push_str(&c);
    for mode in PD_MODES {
        let p = loaded(&t, mode);
        assert_eq!(
            crate::lower::delay::pd_writer_first(&p, NodeId::new(1), NodeId::new(2)),
            Ok(false),
            "{:?}",
            mode
        );
        let (out, _) = render(&p, 1024);
        assert!(out.iter().any(|v| *v != 0.0), "{:?}: audible", mode);
    }
}

/// hvcc mode's capped pool (hvcc's 8-slot `__delay`, `QDelay::silent_cap`): the compiled queue of a metro 1 ->
/// pipe 100 keeps the ticks at 0..=7 ms (out at 100..=107 ms), drops the 9th and every later one into a full pool
/// silently (no `error` line, no post), and its whole trace is the queue's reference run's.
#[test]
fn compiled_hvcc_pool_drops_the_9th_silently() {
    let p = loaded(&CAPPED.replace("pipe 1000", "pipe 100"), CompatMode::Hvcc);
    let q = pdlang_control::control::build_queue(&p).expect("the queue takes it");
    let d = q
        .delays
        .iter()
        .find(|d| d.silent_cap.is_some())
        .expect("the pipe");
    assert_eq!((d.capped.is_none(), d.slots), (true, 8));
    let n = 48000;
    let (_, got) = render(&p, n);
    assert_eq!(got, reference(&q, n));
    assert!(got.iter().all(|x| x.1 == "p"), "{:?}", got);
    let first: Vec<u32> = got.iter().take(8).map(|x| x.0).collect();
    assert_eq!(first, (0..8).map(|k| (100 + k) * 48).collect::<Vec<u32>>());
    // the 9th message out is a tick sent after the first slot freed (100 ms), not the dropped 8 ms one
    assert!(got[8].0 >= 200 * 48, "{:?}", got[8]);
}
