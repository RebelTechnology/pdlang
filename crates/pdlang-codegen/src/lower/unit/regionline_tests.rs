//! `line~` and `tabread4~` in a reblocked canvas (a region, `lower/unit/region.rs`), libpd / pdlang mode
//! (docs/DESIGN-region-control.md 2.2 items 5-6): a region's `line~` steps once a run of its canvas, its ramp counted in
//! runs at `sr * overlap / (1000 N)` ticks a ms (`src/d_ctl.c:186-194`); a `tabread4~` reads its table per sample, its
//! onset float a value cell (also at the root) and a `set` its table-select cell. The gated rows against libpd are
//! `tests/cases/vanobj.mk`'s p329.
use super::super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_control::control::{pd_line_nticks_at, with_host_atoms, HostAtoms, LineBlock, PdLine};
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// JIT the ctx module and render `n` frames in one call: `(left, right)`.
fn render(text: &str, mode: CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("builds");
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
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    (out[..n].to_vec(), out[n..].to_vec())
}

/// `pd r -> dac~ 1 2` (channel 1) with the sub-patch `pd r` holding `outlet~` (node `SUB_BASE`), `block~ <block>`
/// (`SUB_BASE + 1`), then `inner` (its boxes from `SUB_BASE + 2`, then its connections); `top` boxes follow the root's
/// `dac~` (node 1), then its connections.
fn region(block: &str, inner: &str, top: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 200 outlet~;\n#X obj 200 10 block~ {};\n\
         {}#X restore 10 50 pd r;\n#X obj 10 130 dac~ 1 2;\n#X connect 0 0 1 0;\n{}",
        block, inner, top
    )
}

/// The `[1 50(` ramp from a `del 5` after load (Pd's clock at 240 samples fires before tick 3), `line~ -> outlet~` in
/// the region and the same chain at the root into channel 2.
fn line_patch(block: &str, start: &str) -> String {
    let chain = |a: usize| {
        format!(
            "#X obj 10 40 loadbang;\n#X obj 10 70 del 5;\n#X msg 10 100 {};\n#X obj 10 130 line~;\n\
             #X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
            start,
            a,
            a + 1,
            a + 1,
            a + 2,
            a + 2,
            a + 3
        )
    };
    region(
        block,
        &format!("{}#X connect 5 0 0 0;\n", chain(2)),
        &format!("{}#X connect 5 0 1 1;\n", chain(2)),
    )
}

/// Pd's rule for [`line_patch`]: the message reaches both `line~`s before tick `at`; the region's runs at the ticks
/// that are a multiple of its period step `PdLine` over its `N` samples (`PdLine::sample_of`), each run's window
/// overlap-added into its outlet ring at the run's slot (DESIGN-block-unit.md 2.4), the root's one sample at a time.
fn line_model(
    b: LineBlock,
    v: f32,
    ms: Option<f32>,
    at: usize,
    ticks: usize,
) -> (Vec<f32>, Vec<f32>) {
    let n = b.n as usize;
    let period = n / b.overlap as usize / 64;
    let (mut reg, mut root) = (PdLine::default(), PdLine::default());
    let mut ring = vec![0f32; n];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for t in 0..ticks {
        if t == at {
            reg.msg_at(v, ms, 48000.0, b);
            root.msg(v, ms, 48000.0);
        }
        let off = (t % (n / 64)) * 64;
        if t % period == 0 {
            for s in 0..n {
                ring[(off + s) % n] += reg.sample_of(s as u32, b.n);
            }
        }
        for s in 0..64 {
            l.push(ring[off + s]);
            ring[off + s] = 0.0;
            r.push(root.sample((t * 64 + s) as u32));
        }
    }
    (l, r)
}

#[test]
fn a_region_line_tilde_steps_once_a_run_at_the_canvas_rate() {
    // Pd's `x_dspticktomsec = sr * overlap / (1000 N)`: a 50 ms ramp is 9 runs at `256 1` and at `1024 4` (measured in
    // libpd, design 1(c)), 4 at `2048 4`; the root's 37 ticks.
    let shapes = [((256, 1), 9), ((1024, 4), 9), ((2048, 4), 4)];
    for ((n, o), runs) in shapes {
        let b = LineBlock { n, overlap: o };
        assert_eq!(pd_line_nticks_at(50.0, 48000.0, b), runs, "{} {}", n, o);
    }
    assert_eq!(pd_line_nticks_at(50.0, 48000.0, LineBlock::ROOT), 37);
    let ticks = 160;
    for ((n, o), _) in shapes {
        let b = LineBlock { n, overlap: o };
        let (wl, wr) = line_model(b, 1.0, Some(50.0), 3, ticks);
        assert!(wl.iter().any(|v| *v != 0.0) && wl[wl.len() - 1] == o as f32);
        for mode in MODES {
            let (l, r) = render(
                &line_patch(&format!("{} {}", n, o), "1 50"),
                mode,
                64 * ticks,
            );
            let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
            assert_eq!(
                bits(&l),
                bits(&wl),
                "{:?} {} {}: the region's line~",
                mode,
                n,
                o
            );
            assert_eq!(
                bits(&r),
                bits(&wr),
                "{:?} {} {}: the root's line~",
                mode,
                n,
                o
            );
        }
    }
}

#[test]
fn a_region_line_tilde_jump_and_a_ramp_below_one_run_follow_pd() {
    // A jump (one number) holds from the next run; a 2 ms ramp is `int(2 * 0.1875) = 0` runs, which Pd makes 1.
    let ticks = 64;
    let b = LineBlock {
        n: 1024,
        overlap: 4,
    };
    for (start, v, ms) in [("0.5", 0.5, None), ("1 2", 1.0, Some(2.0))] {
        let (wl, wr) = line_model(b, v, ms, 3, ticks);
        for mode in MODES {
            let (l, r) = render(&line_patch("1024 4", start), mode, 64 * ticks);
            assert_eq!(l, wl, "{:?} `{}`: the region's line~", mode, start);
            assert_eq!(r, wr, "{:?} `{}`: the root's line~", mode, start);
        }
    }
}

#[test]
fn a_region_line_tilde_set_at_load_ramps_from_the_first_run() {
    // `[loadbang] -> [1 50(` (no clock): the message reaches the `line~` before tick 0.
    let ticks = 96;
    let b = LineBlock { n: 256, overlap: 1 };
    let t = region(
        "256 1",
        "#X obj 10 40 loadbang;\n#X msg 10 70 1 50;\n#X obj 10 100 line~;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 0 0;\n",
        "",
    );
    let (wl, _) = line_model(b, 1.0, Some(50.0), 0, ticks);
    for mode in MODES {
        let (l, _) = render(&t, mode, 64 * ticks);
        assert_eq!(l, wl, "{:?}", mode);
    }
}

/// Two root tables `t` (points 0, 0.1, ... 1.5) and `u` (0.5, 0.6, ...), boxes 0 and 1 of the root.
const TABLES: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array t 16 float 1;\n#A 0 0 0.1 0.2 0.3 0.4 0.5 0.6 \
     0.7 0.8 0.9 1 1.1 1.2 1.3 1.4 1.5;\n#X restore 20 20 graph;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array u 16 \
     float 1;\n#A 0 0.5 0.6 0.7 0.8 0.9 1 1.1 1.2 1.3 1.4 1.5 1.6 1.7 1.8 1.9 2;\n#X restore 20 50 graph;\n";

/// The canvas of [`tab_region`]'s `pd r` (the two graphs are canvases 1 and 2).
const TAB_CANVAS: usize = 3;

/// `TABLES`, then `pd r` (node 2, canvas [`TAB_CANVAS`] after the two graphs: `outlet~` box 0, `block~ <block>` box 1,
/// `inner` from box 2), then `dac~` (node 3) and `top`.
fn tab_region(block: &str, inner: &str, top: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n{}#N canvas 0 0 450 300 r 0;\n#X obj 10 200 outlet~;\n#X obj 200 10 block~ {};\n\
         {}#X restore 10 50 pd r;\n#X obj 10 130 dac~ 1 2;\n#X connect 2 0 3 0;\n{}",
        TABLES, block, inner, top
    )
}

#[test]
fn tabread4_builds_in_a_region_with_a_signal_index_a_set_and_an_onset_float() {
    // `sig~ 3 -> tabread4~ t -> outlet~`, with each message form in turn; `line~ -> tabread4~` (clickstrings1's shape).
    let reader = "#X obj 10 40 sig~ 3;\n#X obj 10 70 tabread4~ t;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n";
    let rows = [
        // a `set` from a host receive
        format!("{}#X obj 100 10 r x;\n#X msg 100 40 set u;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n", reader),
        // an onset float, from a host receive and from a control chain of the canvas (I07's `bang~ -> f / + 2`)
        format!("{}#X obj 100 10 r x;\n#X connect 4 0 3 1;\n", reader),
        format!(
            "{}#X obj 100 10 bang~;\n#X obj 100 40 f;\n#X obj 140 40 + 2;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 5 1;\n#X connect 5 0 3 1;\n",
            reader
        ),
        // a signal index from a `line~`
        "#X obj 100 10 r x;\n#X msg 100 40 0 \\, 12 50;\n#X obj 10 70 line~;\n#X obj 10 100 tabread4~ t;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 0 0;\n"
            .to_string(),
    ];
    for mode in MODES {
        for (k, inner) in rows.iter().enumerate() {
            for block in ["256 1", "1024 4"] {
                let t = tab_region(block, inner, "");
                lower(&t, mode).unwrap_or_else(|e| panic!("{:?} row {} {}: {}", mode, k, block, e));
            }
        }
    }
}

#[test]
fn a_region_tabread4s_onset_var_is_in_its_canvas() {
    let t = tab_region(
        "256 1",
        "#X obj 10 40 sig~ 3;\n#X obj 10 70 tabread4~ t;\n#X obj 100 10 r x;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 0 0;\n#X connect 4 0 3 1;\n",
        "#X obj 10 40 sig~ 3;\n#X obj 10 70 tabread4~ t;\n#X obj 100 10 r y;\n#X connect 4 0 5 0;\n\
         #X connect 6 0 5 1;\n#X connect 5 0 3 1;\n",
    );
    for mode in MODES {
        let p = parsed(&t, mode);
        let q = super::super::super::eval::tabsig::tabread4_onset_inlets(&p);
        let added: Vec<&pdlang_front::pdparse::Node> = q
            .nodes
            .iter()
            .filter(|n| p.node(n.index).is_none())
            .collect();
        assert_eq!(added.len(), 2, "{:?}", mode);
        for v in &added {
            assert_eq!((v.name.as_str(), v.args.len()), ("sig~", 1));
            let dst = q
                .edges
                .iter()
                .find(|e| e.src_node == v.index)
                .expect("feeds its reader");
            assert_eq!(dst.dst_inlet, InletIdx::new(1));
            if dst.dst_node.untyped() / SUB_BASE == TAB_CANVAS {
                // the region's: its canvas's next free index (after `outlet~`, `block~` and three boxes)
                assert_eq!(
                    v.index,
                    NodeId::from_untyped(TAB_CANVAS * SUB_BASE + 5),
                    "{:?}",
                    mode
                );
            } else {
                assert_eq!(dst.dst_node, NodeId::new(5), "{:?}", mode);
                assert!(
                    v.index.untyped() / SUB_BASE != TAB_CANVAS,
                    "{:?}: {}",
                    mode,
                    v.index
                );
            }
            assert!(q.tabosc_scalar_sigs.contains(&v.index));
        }
    }
    // hvcc mode: unchanged
    let p = parsed(&t, CompatMode::Hvcc);
    let q = super::super::super::eval::tabsig::tabread4_onset_inlets(&p);
    assert_eq!(
        (q.nodes.len(), q.edges.len()),
        (p.nodes.len(), p.edges.len())
    );
}

/// `TABLES`, `sig~ 3 -> tabread4~ t -> dac~` at the root (nodes 2-4) with `r x` (node 5) into the onset, and `extra`.
fn root_onset(extra: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n{}#X obj 10 40 sig~ 3;\n#X obj 10 70 tabread4~ t;\n#X obj 10 130 dac~ 1 2;\n\
         #X obj 100 10 r x;\n{}#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n#X connect 5 0 3 1;\n",
        TABLES, extra
    )
}

#[test]
fn a_root_tabread4s_onset_float_builds_on_both_routes() {
    // A load-time float through the static schedule, and the run-time queue (a `metro` puts the patch there): the
    // queue drives the onset's `sig~` (no "does not drive" coupling).
    let load = root_onset(
        "#X obj 100 40 loadbang;\n#X msg 100 70 2;\n#X connect 6 0 7 0;\n#X connect 7 0 3 1;\n",
    );
    let queue = root_onset(
        "#X obj 100 40 loadbang;\n#X obj 100 70 metro 10;\n#X obj 100 100 f;\n#X obj 140 100 + 1;\n\
         #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 8 1;\n#X connect 8 0 3 1;\n",
    );
    for mode in MODES {
        // `sig~ 3` + onset 2 reads point 5 (0.5) once the float is in.
        let (l, r) = render(&load, mode, 128);
        assert!(l.iter().all(|v| *v == 0.5), "{:?}: {:?}", mode, &l[..4]);
        assert_eq!(l, r);
        lower(&queue, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let (l, _) = render(&queue, mode, 64 * 40);
        // the metro's counter: 0 (point 3: 0.3), 1 (0.4), ... every 10 ms (7.5 ticks)
        assert_eq!(l[0], 0.3, "{:?}", mode);
        assert!(l.iter().any(|v| *v > 0.35), "{:?}", mode);
    }
}

#[test]
fn the_kept_refusals_of_tabread4_and_line_tilde_name_their_cause() {
    for mode in MODES {
        // a float into a region `tabread4~`'s index inlet (no value cell carries it)
        let t = tab_region(
            "256 1",
            "#X obj 10 70 tabread4~ t;\n#X obj 100 10 r x;\n#X connect 2 0 0 0;\n#X connect 3 0 2 0;\n",
            "",
        );
        let e = lower(&t, mode).expect_err("refused");
        assert!(
            e.text().contains(&format!(
                "`block~` (node {}): a float or message into `tabread4~` (node {}) inside the reblocked canvas is not \
                 built",
                TAB_CANVAS * SUB_BASE + 1,
                TAB_CANVAS * SUB_BASE + 2
            )),
            "{:?}: {}",
            mode,
            e
        );
        // the same at the root: the reader's own text, in a build that spreads no list of the host's over the inlets
        let t = format!(
            "#N canvas 0 0 450 300 12;\n{}#X obj 10 70 tabread4~ t;\n#X obj 10 130 dac~;\n#X obj 100 10 r x;\n\
             #X connect 2 0 3 0;\n#X connect 4 0 2 0;\n",
            TABLES
        );
        let e = with_host_atoms(HostAtoms::Float, || lower(&t, mode)).expect_err("refused");
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(
            e.text().contains("a message reaches its inlet 0 from node 4 (a `set` or a float into it is not lowered)"),
            "{:?}: {}",
            mode,
            e
        );
        // under a `switch~` that does not reblock: built (the gate reads the table only while the canvas is on)
        let t = tab_region(
            "256 1",
            "#X obj 10 40 sig~ 3;\n#X obj 10 70 tabread4~ t;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n",
            "",
        )
        .replace("block~ 256 1", "switch~");
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        // a region `line~` read on both sides of a transform
        let t = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 200 outlet~;\n\
             #X obj 200 10 block~ 256;\n#X obj 10 40 loadbang;\n#X msg 10 70 1 50;\n#X obj 10 100 line~;\n\
             #X obj 10 130 rfft~;\n#X obj 10 160 *~;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
             #X connect 5 0 6 0;\n#X connect 4 0 6 1;\n#X connect 6 0 0 0;\n#X restore 10 50 pd r;\n\
             #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n";
        let e = lower(t, mode).expect_err("refused");
        assert!(
            e.text().contains(&format!(
                "`line~` (node {}): inside a reblocked canvas with a transform, read on both sides of one of its units",
                SUB_BASE + 4
            )),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_line_tilde_no_message_reaches_outputs_zero_on_the_queue() {
    // `metro` puts the patch on the queue; the `line~`s (root, and in a region) take no message: Pd's initial 0.
    let tail = "#X obj 100 10 loadbang;\n#X obj 100 40 metro 100;\n#X obj 100 70 f;\n";
    let root = format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#X obj 10 40 line~;\n#X obj 10 70 *~;\n\
         #X obj 10 130 dac~;\n{}#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
        tail
    );
    let reg = region(
        "1024 4",
        "#X obj 10 40 line~;\n#X connect 2 0 0 0;\n",
        &format!("{}#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n", tail),
    );
    for mode in MODES {
        for t in [&root, &reg] {
            let (l, _) = render(t, mode, 64 * 40);
            assert!(l.iter().all(|v| *v == 0.0), "{:?}: {}", mode, t);
        }
    }
}
