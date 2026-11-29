//! A control `tabread` of a table one `tabsend~` writes, libpd / pdlang mode (control prims.rs `pd_sendtab_init`;
//! eval/tabsig.rs `tabsend_cells` / `tabsend_store`, build.rs `root_tabsend_stores`, unit/region.rs `tab_stores`). Pd's
//! `tabsend_perform` (src/d_array.c) stores `min(N, points)` samples of its input from point 0 at each run of its
//! canvas, and the `tabread` reads the table between ticks. The JIT of the ctx module: a reader's value, through a
//! message-driven `sig~` into `dac~`, is the point as loaded before the sender's first store and the sender's input
//! once it stored it, while a point past `min(N, points)` keeps its load-time value. The reference machine does not
//! model a signal object's stores (`tests/cases/tabsendread.mk` judges the values against libpd); the shapes still not
//! built keep a refusal naming them; hvcc mode keeps its refusal.
use super::tabreceive_cycle239_tests::{array, points, pp, refusal, MODES};
use crate::lower::*;

/// dac~ channels 0 and 1 of `p` over `n` samples (48 kHz, host blocks of 64).
fn run(p: &Patch, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    l.truncate(n);
    r.truncate(n);
    (l, r)
}

/// `sender` (the boxes from node 0 on, its `tabsend~ ts` fed `sig~ 0.375`), then a `loadbang -> metro 1` that bangs
/// `[A(` -> `tabread ts` -> `sig~` -> `dac~` channel 0 and `[B(` -> `tabread ts` -> `sig~` -> channel 1, the table
/// `ts` of `pts` points ([`points`]) last. `k` is the sender's box count.
fn readers(sender: &str, k: usize, a: usize, b: usize, pts: usize) -> String {
    // (source, destination, inlet), counted from the loadbang.
    let wires = [
        (0, 1, 0),
        (1, 2, 0),
        (2, 3, 0),
        (3, 4, 0),
        (1, 5, 0),
        (5, 6, 0),
        (6, 7, 0),
        (4, 8, 0),
        (7, 8, 1),
    ];
    let connects: String = wires
        .iter()
        .map(|(s, d, i)| format!("#X connect {} 0 {} {};\n", k + s, k + d, i))
        .collect();
    format!(
        "#N canvas 0 0 1 1 10;\n{sender}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X msg 0 0 {a};\n\
         #X obj 0 0 tabread ts;\n#X obj 0 0 sig~;\n#X msg 0 0 {b};\n#X obj 0 0 tabread ts;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n{}{connects}",
        array("ts", pts)
    )
}

/// The root sender: `sig~ 0.375` (node 0) -> `tabsend~ ts` (node 1).
const ROOT: &str = "#X obj 0 0 sig~ 0.375;\n#X obj 0 0 tabsend~ ts;\n#X connect 0 0 1 0;\n";

/// A sender in a `block~ 128` canvas (`[pd blk]`, node 1, its boxes 0 .. 3 inside): `sig~ 0.375` (node 0) -> its inlet~
/// -> `tabsend~ ts`, and its `outlet~` (from the `inlet~`) unconnected.
const REGION: &str = "#X obj 0 0 sig~ 0.375;\n#N canvas 0 0 1 1 blk 0;\n#X obj 0 0 block~ 128;\n\
                      #X obj 0 0 inlet~;\n#X obj 0 0 tabsend~ ts;\n#X obj 0 0 outlet~;\n#X connect 1 0 2 0;\n\
                      #X connect 1 0 3 0;\n#X restore 0 0 pd blk;\n#X connect 0 0 1 0;\n";

/// At the root, a reader of point 3 sees the point as loaded in the first tick (the metro's first bang reads before
/// the first DSP tick) and the sender's input from the next tick on; point 70 of a 100-point table is past the 64 the
/// sender stores, so it keeps its load-time value. A 40-point table: point 30 is stored, point 50 (clamped by
/// `tabread` to 39) too.
#[test]
fn a_root_sender_stores_min_64_points_each_tick() {
    let pts = points(100);
    for m in MODES {
        let (l, r) = run(&pp(&readers(ROOT, 2, 3, 70, 100), m), 64 * 8);
        assert!(l[..64].iter().all(|v| *v == pts[3]), "{m:?}: {:?}", &l[..4]);
        assert!(
            l[64..].iter().all(|v| *v == 0.375),
            "{m:?}: {:?}",
            &l[64..68]
        );
        assert!(r.iter().all(|v| *v == pts[70]), "{m:?}: {:?}", &r[..4]);
        let (l, r) = run(&pp(&readers(ROOT, 2, 30, 50, 40), m), 64 * 8);
        assert!(
            l[64..].iter().all(|v| *v == 0.375),
            "{m:?}: {:?}",
            &l[64..68]
        );
        assert!(
            r[64..].iter().all(|v| *v == 0.375),
            "{m:?}: {:?}",
            &r[64..68]
        );
    }
}

/// In a `block~ 128` canvas the sender stores 128 points each run: after the canvas's runs, point 100 holds its input
/// and point 150 of a 200-point table its load-time value.
#[test]
fn a_region_sender_stores_min_n_points_each_run() {
    let pts = points(200);
    for m in MODES {
        let (l, r) = run(&pp(&readers(REGION, 2, 100, 150, 200), m), 64 * 12);
        assert!(
            l[64 * 8..].iter().all(|v| *v == 0.375),
            "{m:?}: {:?}",
            &l[64 * 8..64 * 8 + 4]
        );
        assert!(r.iter().all(|v| *v == pts[150]), "{m:?}: {:?}", &r[..4]);
    }
}

/// A signal reader beside the control one keeps the `tabsend~`'s refusal (Pd's sender writes the tick's points in one
/// call, which a per-sample reader cannot show); hvcc mode keeps its class refusal.
#[test]
fn a_signal_reader_beside_it_and_hvcc_mode_keep_their_refusals() {
    let text = readers(
        "#X obj 0 0 sig~ 0.375;\n#X obj 0 0 tabsend~ ts;\n#X obj 0 0 tabread~ ts;\n#X connect 0 0 1 0;\n\
         #X connect 0 0 2 0;\n",
        3,
        3,
        5,
        64,
    );
    for m in MODES {
        let e = refusal(&text, m);
        assert!(
            e.contains("`tabsend~` (node 1)") && e.contains("is also read by `tabread~` (node 2)"),
            "{m:?}: {e}"
        );
    }
    let e = refusal(&readers(ROOT, 2, 3, 5, 64), pdparse::CompatMode::Hvcc);
    assert!(e.contains("tabsend~"), "{e}");
}
