//! A pd-mode `vd~`'s ring-edge tests (`pd_vd_ir`'s window wrap and its stale `c` / `d` slots, `pd_mirror_index`'s
//! guard copy) compare a per-sample difference with a constant, so no `S - k` bound stays live over the sample loop.
//! Each shape here renders every output sample and every ctx byte, after every host call, bit for bit as the build
//! with the earlier form of those tests ([`super::VD_EDGE_INVARIANT`]: each against a run-invariant `S - k`): the
//! reader first and the writer first on a 1 ms line under a delay that sweeps below the `1.00001` clamp and past
//! `limit`, the same in a `block~ 64` canvas, and two `vd~` on one 10 ms line, over host calls of 1, 32, 64 and 100
//! frames, in both pd modes.

use super::pdvd_tests::tree;
use super::*;
use crate::lower::abi::test_proc::{jit_engine, PlanarProc};
use crate::lower::*;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f64 = 48000.0;
const TOTAL: usize = 64 * 60;

/// One test shape.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// `noise~ -> delwrite~ a 1`, read by `vd~ a` at `osc~ 37 * 2 + 1` ms (-1 .. 3), the writer first in Pd's
    /// order when `true`. Both clamps either way: at 48 kHz `c_n` is 112 and `limit` 48 samples, so `delsamps =
    /// 48 ms - zerodel` passes `limit` above 1 ms (writer first) or 2.33 ms (reader first, `zerodel` 64), where
    /// a tick's first sample reads the stale `c` and `d` slots.
    Root(bool),
    /// [`Shape::Root`] inside a `[pd sub]` holding `block~ 64`.
    Block(bool),
    /// `noise~ -> delwrite~ b 10`, read by two `vd~ b` (the reader first): at `osc~ 29 * 7 + 5` ms (-2 .. 12, past
    /// `limit` above 11.33 ms) on the left and at `osc~ 41 * 2 + 1` ms on the right.
    Two,
}

const SHAPES: [Shape; 5] = [
    Shape::Root(false),
    Shape::Root(true),
    Shape::Block(false),
    Shape::Block(true),
    Shape::Two,
];

/// The records of one canvas: `objs` in order, then the wires `(from, outlet, to, inlet)`.
fn canvas(objs: &[&str], wires: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::new();
    for (i, o) in objs.iter().enumerate() {
        s += &format!("#X obj 20 {} {};\n", 20 + 30 * i, o);
    }
    for (a, o, b, i) in wires {
        s += &format!("#X connect {a} {o} {b} {i};\n");
    }
    s
}

/// A 1 ms line and its reader: the reader's chain created before the writer's when `wf` (Pd then runs the writer
/// first, `pdvdrun_tests::root`). Left: the `vd~`; right: the writer's input.
fn one_line(wf: bool) -> String {
    let chain = ["osc~ 37", "*~ 2", "+~ 1", "vd~ a"];
    let wr = ["noise~", "delwrite~ a 1"];
    let (c, w) = if wf { (0, chain.len()) } else { (wr.len(), 0) };
    let objs: Vec<&str> = if wf {
        chain
            .iter()
            .chain(wr.iter())
            .chain(["dac~"].iter())
            .copied()
            .collect()
    } else {
        wr.iter()
            .chain(chain.iter())
            .chain(["dac~"].iter())
            .copied()
            .collect()
    };
    let dac = objs.len() - 1;
    canvas(
        &objs,
        &[
            (c, 0, c + 1, 0),
            (c + 1, 0, c + 2, 0),
            (c + 2, 0, c + 3, 0),
            (c + 3, 0, dac, 0),
            (w, 0, w + 1, 0),
            (w, 0, dac, 1),
        ],
    )
}

fn patch(s: Shape) -> String {
    let head = "#N canvas 0 0 900 700 10;\n";
    match s {
        Shape::Root(wf) => format!("{head}{}", one_line(wf)),
        Shape::Block(wf) => format!(
            "{head}#N canvas 0 0 450 300 sub 0;\n{}#X obj 300 20 block~ 64;\n#X restore 20 20 pd sub;\n",
            one_line(wf)
        ),
        Shape::Two => {
            let objs = [
                "noise~",
                "delwrite~ b 10",
                "osc~ 29",
                "*~ 7",
                "+~ 5",
                "vd~ b",
                "osc~ 41",
                "*~ 2",
                "+~ 1",
                "vd~ b",
                "dac~",
            ];
            let w = [
                (0, 0, 1, 0),
                (2, 0, 3, 0),
                (3, 0, 4, 0),
                (4, 0, 5, 0),
                (5, 0, 10, 0),
                (6, 0, 7, 0),
                (7, 0, 8, 0),
                (8, 0, 9, 0),
                (9, 0, 10, 1),
            ];
            format!("{head}{}", canvas(&objs, &w))
        }
    }
}

/// `text`'s unoptimised ctx module in `mode`, with the ring-edge tests in their run-invariant form when `inv`.
fn module<'c>(
    c: &'c Context,
    text: &str,
    mode: CompatMode,
    inv: bool,
) -> inkwell::module::Module<'c> {
    super::VD_EDGE_INVARIANT.with(|f| f.set(inv));
    let m = build_ctx_module_from_graph_seeded(c, "t", &tree(text, mode), None);
    super::VD_EDGE_INVARIANT.with(|f| f.set(false));
    let m = m.expect("builds");
    m.verify().expect("verifies");
    m
}

/// The host calls' lengths: runs of 1, 32, 64 and 100 frames (each sums to [`TOTAL`]).
fn splits() -> Vec<Vec<usize>> {
    [1usize, 32, 64, 100]
        .iter()
        .map(|&k| {
            let mut v = vec![k; TOTAL / k];
            if TOTAL % k != 0 {
                v.push(TOTAL % k);
            }
            v
        })
        .collect()
}

/// The two forms build different IR (the switch reaches the lowering): the run-invariant form names the bounds
/// (`_glo`, and `cilim` / `dilim` for a reader before its writer), the new form none of them.
#[test]
fn the_switch_selects_the_ring_edge_form() {
    for mode in MODES {
        for s in SHAPES {
            let what = format!("{mode:?} {s:?}");
            let text = patch(s);
            let ir = |inv: bool| {
                let c = Context::create();
                let s = module(&c, &text, mode, inv).print_to_string().to_string();
                s
            };
            let (old, new) = (ir(true), ir(false));
            let reader_first = matches!(s, Shape::Root(false) | Shape::Block(false) | Shape::Two);
            assert!(
                old.contains("_glo"),
                "{what}: no guard bound in the old form"
            );
            assert!(
                !new.contains("_glo"),
                "{what}: a guard bound in the new form"
            );
            assert_eq!(
                old.contains("cilim"),
                reader_first,
                "{what}: the old stale bounds"
            );
            assert!(
                !new.contains("cilim"),
                "{what}: a stale bound in the new form"
            );
            assert_eq!(
                new.contains("_ids"),
                reader_first,
                "{what}: the new stale test"
            );
        }
    }
}

/// Every shape renders every output sample and every ctx byte, after every host call, as the build with the
/// run-invariant ring-edge tests, bit for bit, in both pd modes.
#[test]
fn the_ring_edge_tests_render_as_the_invariant_form() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(renders)
        .expect("thread")
        .join()
        .expect("joins");
}

fn renders() {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    for mode in MODES {
        for s in SHAPES {
            let text = patch(s);
            let ctxs = [Context::create(), Context::create()];
            let mods: Vec<_> = ctxs
                .iter()
                .zip([false, true])
                .map(|(cx, inv)| module(cx, &text, mode, inv))
                .collect();
            let ees: Vec<_> = mods.iter().map(jit_engine).collect();
            let sz = unsafe { ees[0].get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
            let sz = unsafe { sz.call() } as usize;
            for split in splits() {
                let what = format!("{mode:?} {s:?} calls of {}", split[0]);
                let mut sts: Vec<Vec<u128>> = vec![vec![0u128; sz / 16 + 1]; 2];
                for (ee, st) in ees.iter().zip(sts.iter_mut()) {
                    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
                    unsafe { init.call(st.as_mut_ptr() as *mut u8, SR) };
                }
                let (mut now, mut loud) = (0usize, 0usize);
                for (call, &k) in split.iter().enumerate() {
                    let mut outs: Vec<Vec<f32>> = Vec::new();
                    for (ee, st) in ees.iter().zip(sts.iter_mut()) {
                        let pr = PlanarProc::get(ee).expect("pdlang_process");
                        let mut o = vec![f32::from_bits(0x7fc0_1234); 2 * k];
                        unsafe { pr.call(st.as_mut_ptr() as *mut u8, o.as_mut_ptr(), k as i32) };
                        outs.push(o);
                    }
                    loud += outs[0][..k].iter().filter(|v| v.abs() > 1e-3).count();
                    let first = (0..2 * k).find(|&i| outs[0][i].to_bits() != outs[1][i].to_bits());
                    assert_eq!(
                        first.map(|i| (i, outs[0][i], outs[1][i])),
                        None,
                        "{what}: call {call} at frame {now}: (planar index, new form, invariant form)"
                    );
                    let bytes = |st: &Vec<u128>| -> Vec<u8> {
                        st.iter().flat_map(|w| w.to_le_bytes()).take(sz).collect()
                    };
                    let (a, b) = (bytes(&sts[0]), bytes(&sts[1]));
                    // A block's base-pointer word (docs/STATE-ABI.md) holds an address in its own ctx: equal when
                    // both point at the same offset.
                    let word = |v: &[u8], at: usize| {
                        u64::from_le_bytes(v[at..at + 8].try_into().expect("8 bytes"))
                    };
                    let (pa, pb) = (sts[0].as_ptr() as u64, sts[1].as_ptr() as u64);
                    let same_ptr = |i: usize| {
                        let at = i & !7;
                        at + 8 <= sz && {
                            let (x, y) = (word(&a, at), word(&b, at));
                            x.wrapping_sub(pa) < sz as u64
                                && x.wrapping_sub(pa) == y.wrapping_sub(pb)
                        }
                    };
                    let first = (0..sz).find(|&i| a[i] != b[i] && !same_ptr(i));
                    assert_eq!(
                        first, None,
                        "{what}: call {call} at frame {now}: the first differing ctx byte"
                    );
                    now += k;
                }
                // the vd~ reads the noise, not silence
                assert!(
                    loud > TOTAL / 4,
                    "{what}: the vd~ output is near silent ({loud} loud samples)"
                );
            }
        }
    }
}
