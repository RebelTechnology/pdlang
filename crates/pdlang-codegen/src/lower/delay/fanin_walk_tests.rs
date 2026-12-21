//! A signal fan-in fed by a source with two connected signal outlets: under `-fcompat=libpd` / `pdlang` the sum adds
//! in the order Pd's DSP sort walks the connections (`delay::pd_dsp_walk`, `resolve::pd_fanin_order`; d_ugen.c
//! `ugen_doit`), so the subtrees an outlet-0 connection schedules add before the same source's outlet-1 connection.
//! The shape (`harness/testdata/sigsub/probes/p62{b,e}_fanin_inlet_fanout.pd`): input 0 into `*~ 1048576`
//! and `*~ -1048576`, both and input 1 into one inlet. With input 0 = 1 and input 1 = y, Pd's sum `(-2^20 + 2^20) + y`
//! is y exactly; the sources' chain order `(y + -2^20) + 2^20` rounds y away. The renders against libpd: the
//! `pfanin_*` rows of `tests/cases/fanin.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Input 1 of every render: far below the 2^20 ulp (0.125), so a sum that adds it before the two `*~` cancel loses it.
const Y: f32 = 1e-3;

/// Pd's sum: the outlet-0 subtrees (newest connection first) then the outlet-1 connection.
fn pd_sum() -> f32 {
    (-1048576.0f32 + 1048576.0f32) + Y
}

fn loaded(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

/// The first left sample of one 64-frame block of `p` with input channel 0 all 1 and channel 1 all [`Y`].
fn first_left(p: &Patch) -> f32 {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = crate::lower::abi::test_proc::PlanarProcIn::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut st = vec![0u128; sz / 16 + 1];
    let mut inp = vec![1.0f32; 64];
    inp.extend(std::iter::repeat_n(Y, 64));
    let mut out = vec![0f32; 2 * 64];
    unsafe {
        init.call(st.as_mut_ptr() as *mut u8, 48000.0);
        pr.call(
            st.as_mut_ptr() as *mut u8,
            inp.as_ptr(),
            2,
            out.as_mut_ptr(),
            64,
        );
    }
    out[0]
}

/// Asserts `text` renders `want` (bit-exact) in both pd modes.
fn renders(text: &str, want: f32, what: &str) {
    for mode in PD_MODES {
        let got = first_left(&loaded(text, mode));
        assert_eq!(
            got.to_bits(),
            want.to_bits(),
            "{what} {mode:?}: {got} vs Pd's {want}"
        );
    }
}

/// The fan-in's three connections, `sink` the box they go into (boxes 0-2 `adc~`, `*~ 1048576`, `*~ -1048576`),
/// in the probes' file order.
fn fanin_wires(sink: usize) -> String {
    format!(
        "#X connect 2 0 {sink} 0;\n#X connect 0 1 {sink} 0;\n#X connect 1 0 {sink} 0;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n"
    )
}

const SOURCES: &str =
    "#X obj 10 10 adc~ 1 2;\n#X obj 10 40 *~ 1048576;\n#X obj 120 40 *~ -1048576;\n";

/// One canvas: the fan-in into a `clip~` (a pass-through) -> `dac~`.
fn flat() -> String {
    format!(
        "#N canvas 0 0 400 300 10;\n{SOURCES}#X obj 10 100 clip~ -1e+09 1e+09;\n#X obj 10 160 dac~;\n{}\
         #X connect 3 0 4 0;\n",
        fanin_wires(3)
    )
}

/// The probes: the fan-in into a `[pd mix]`'s `inlet~`; `body` the boxes between the `inlet~` (box 0) and the
/// `outlet~` (the last box), chained.
fn into_subpatch(body: &[&str]) -> String {
    let mut t = format!(
        "#N canvas 0 0 400 300 10;\n{SOURCES}#N canvas 0 0 300 200 mix 0;\n#X obj 10 10 inlet~;\n"
    );
    for b in body {
        t.push_str(&format!("#X obj 10 30 {b};\n"));
    }
    t.push_str("#X obj 10 60 outlet~;\n");
    for i in 0..=body.len() {
        t.push_str(&format!("#X connect {i} 0 {} 0;\n", i + 1));
    }
    t.push_str("#X restore 10 100 pd mix;\n#X obj 10 160 dac~;\n");
    t.push_str(&fanin_wires(3));
    t.push_str("#X connect 3 0 4 0;\n");
    t
}

#[test]
fn flat_fanin_adds_outlet0_subtrees_first() {
    renders(&flat(), pd_sum(), "flat");
}

/// The walk lists the connections as `ugen_doit` reaches them: `adc~` outlet 0 newest first (`-> *~ -1048576`, whose
/// own connection into the `clip~` is walked at once, then `-> *~ 1048576` and its), then `adc~` outlet 1.
#[test]
fn walk_lists_connections_as_pd_reaches_them() {
    for mode in PD_MODES {
        let p = loaded(&flat(), mode);
        let w = crate::lower::delay::pd_dsp_walk(&p).expect("modelled");
        let at = |s: usize, o: OutletIdx, d: usize| {
            let i = p
                .edges
                .iter()
                .position(|e| {
                    e.src_node == NodeId::from_untyped(s)
                        && e.src_outlet == o
                        && e.dst_node == NodeId::from_untyped(d)
                })
                .expect("edge");
            w.edges.iter().position(|&k| k == i).expect("walked")
        };
        let want = [
            at(0, OutletIdx::new(0), 2),
            at(2, OutletIdx::new(0), 3),
            at(0, OutletIdx::new(0), 1),
            at(1, OutletIdx::new(0), 3),
            at(0, OutletIdx::new(1), 3),
            at(3, OutletIdx::new(0), 4),
        ];
        assert_eq!(want.to_vec(), (0..6).collect::<Vec<_>>(), "{mode:?}");
    }
}

/// `p62b_fanin_inlet_fanout`: the `[pd mix]` passes its `inlet~` straight to its `outlet~`.
#[test]
fn fanin_into_a_subpatch_inlet() {
    renders(&into_subpatch(&[]), pd_sum(), "p62b");
}

/// `p62e_fanin_inlet_fanout` / `n62_fanin_wrong_order`: a `*~ 3` between the `inlet~` and the `outlet~`.
#[test]
fn fanin_into_a_subpatch_inlet_scaled() {
    renders(&into_subpatch(&["*~ 3"]), pd_sum() * 3.0, "p62e");
}

/// The fan-in's sources are a sub-patch box's two `outlet~`: `[pd two]` holds the `adc~`, its outlet 0 to the
/// left `outlet~` (box outlet 0, by x) and outlet 1 to the right one. The parent walks the box's outlet 0
/// connections, with the `*~` they schedule, before its outlet 1 connection.
#[test]
fn fanin_from_a_subpatch_with_two_outlets() {
    let t = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 two 0;\n#X obj 10 10 adc~ 1 2;\n\
             #X obj 10 60 outlet~;\n#X obj 100 60 outlet~;\n#X obj 10 30 *~ 1;\n#X obj 100 30 *~ 1;\n\
             #X connect 0 0 3 0;\n#X connect 0 1 4 0;\n#X connect 3 0 1 0;\n#X connect 4 0 2 0;\n\
             #X restore 10 10 pd two;\n#X obj 10 40 *~ 1048576;\n#X obj 120 40 *~ -1048576;\n\
             #X obj 10 100 clip~ -1e+09 1e+09;\n#X obj 10 160 dac~;\n\
             #X connect 2 0 3 0;\n#X connect 0 1 3 0;\n#X connect 1 0 3 0;\n#X connect 0 0 1 0;\n\
             #X connect 0 0 2 0;\n#X connect 3 0 4 0;\n";
    renders(t, pd_sum(), "two outlets");
}

/// The flat shape two canvases down (`[pd outer]` -> `[pd inner]`, each passing its result to an `outlet~`): each
/// canvas's own walk orders the fan-ins it holds.
#[test]
fn fanin_in_a_nested_canvas() {
    let t = format!(
        "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 outer 0;\n#N canvas 0 0 300 200 inner 0;\n{SOURCES}\
         #X obj 10 100 clip~ -1e+09 1e+09;\n#X obj 10 160 outlet~;\n{}#X connect 3 0 4 0;\n\
         #X restore 10 10 pd inner;\n#X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 10 pd outer;\n\
         #X obj 10 160 dac~;\n#X connect 0 0 1 0;\n",
        fanin_wires(3)
    );
    renders(&t, pd_sum(), "nested");
}
