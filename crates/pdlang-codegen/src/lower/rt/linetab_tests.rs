//! The static loadbang schedule's dispatch groups (`build_ctl_rt`, `emit_static_dispatch`): in libpd and pdlang
//! mode the dispatches whose updates have one shape (op kinds and targets) share one dispatch case, which reads
//! each dispatch's constants from compile-time tables, so a long control `line` ramp's code does not grow with
//! its grain ticks. The shape and set rules, the IR's shape (one case per set, no per-dispatch case, hvcc mode
//! untouched) and the output: bit-identical to the same patch built with one case per dispatch, in both ABIs.
use super::{
    group_sets, group_shape, GroupConst, GroupOp, GroupTargets, DISP_GROUP_MIN, DISP_GROUP_MIN_TEST,
};
use crate::lower::*;
use inkwell::execution_engine::ExecutionEngine;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_control::control::{CtlOp, MAtom};
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

/// `[loadbang] -> [msgs( -> [line 0 1] -> [osc~]` per message box (one ramp each), summed into both `dac~`
/// channels at 0.25.
fn ramps(msgs: &[&str]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n");
    let mut wires = Vec::new();
    for (i, m) in msgs.iter().enumerate() {
        let b = 1 + 3 * i;
        s += &format!(
            "#X msg {x} 50 {m};\n#X obj {x} 80 line 0 1;\n#X obj {x} 110 osc~;\n",
            x = 20 + 200 * i,
            m = m
        );
        wires.push(format!("#X connect 0 0 {} 0;", b));
        wires.push(format!("#X connect {} 0 {} 0;", b, b + 1));
        wires.push(format!("#X connect {} 0 {} 0;", b + 1, b + 2));
    }
    let mul = 1 + 3 * msgs.len();
    s += "#X obj 20 200 *~ 0.25;\n#X obj 20 230 dac~;\n";
    for i in 0..msgs.len() {
        wires.push(format!("#X connect {} 0 {} 0;", 3 + 3 * i, mul));
    }
    wires.push(format!("#X connect {} 0 {} 0;", mul, mul + 1));
    wires.push(format!("#X connect {} 0 {} 1;", mul, mul + 1));
    s + &wires.join("\n") + "\n"
}

fn patch_of(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

/// Run `f` with the group minimum `min` (`usize::MAX`: no group), restoring the default after.
fn with_min<T>(min: usize, f: impl FnOnce() -> T) -> T {
    DISP_GROUP_MIN_TEST.with(|c| c.set(Some(min)));
    let r = f();
    DISP_GROUP_MIN_TEST.with(|c| c.set(None));
    r
}

/// The ctx module's IR.
// The binding drops the module's temporaries before `ctx` (a tail expression would outlive it).
#[allow(clippy::let_and_return)]
fn ctx_ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "c", &patch_of(text, mode), None)
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    let s = m.print_to_string().to_string();
    s
}

/// The labels of `pdlang_process`'s blocks named `<prefix><digits>`.
fn blocks(ir: &str, prefix: &str) -> usize {
    let p = ir
        .split("define void @pdlang_process")
        .nth(1)
        .expect("pdlang_process");
    p.lines()
        .filter(|l| {
            l.strip_prefix(prefix)
                .and_then(|r| r.strip_suffix(':').or_else(|| r.split(':').next()))
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        })
        .count()
}

/// The render ABI: `nblk` blocks of 64 frames at 48 kHz (block-major L, R), as bits.
fn render(text: &str, mode: CompatMode, nblk: usize) -> Vec<u32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_module_from_graph_opts(&ctx, "r", &patch_of(text, mode), None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * nblk];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, nblk as i32) };
    out.iter().map(|x| x.to_bits()).collect()
}

/// The ctx ABI: `pdlang_init(ctx, 48000)`, then `nblk` `pdlang_process` calls of 64 frames, as bits.
fn render_ctx(text: &str, mode: CompatMode, nblk: usize) -> Vec<u32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "c", &patch_of(text, mode), None)
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    let ee: ExecutionEngine = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
    let pr = crate::lower::abi::test_proc::PlanarProc::get(&ee).expect("process");
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0u128; sz.div_ceil(16)];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = Vec::new();
    for _ in 0..nblk {
        let mut blk = vec![f32::NAN; 2 * 64];
        unsafe { pr.call(cp, blk.as_mut_ptr(), 64) };
        out.extend(blk.iter().map(|x| x.to_bits()));
    }
    out
}

fn targets() -> GroupTargets {
    GroupTargets {
        lines: vec![NodeId::new(7)],
        kph: vec![(NodeId::new(3), true), (NodeId::new(4), false)],
        kosc: vec![(NodeId::new(5), true), (NodeId::new(6), false)],
        sigs: vec![NodeId::new(8)],
        slots: vec![
            NodeId::new(3),
            NodeId::new(4),
            NodeId::new(5),
            NodeId::new(6),
        ],
    }
}

/// A dispatch's shape is its updates' kinds and targets as `conv` resolves them; its constants are the values in
/// op order (a ramp's target, then its time).
#[test]
fn linetab_shape_of_updates() {
    let t = targets();
    let (s, c) = group_shape(
        &[
            CtlOp::PhasorFreq {
                node: NodeId::new(5),
                f: 440.0,
            },
            CtlOp::LineRamp {
                node: NodeId::new(7),
                v: 2.0,
                ms: 30.0,
            },
            CtlOp::LineRamp {
                node: NodeId::new(7),
                v: 3.0,
                ms: 0.0,
            },
            CtlOp::SigSet {
                node: NodeId::new(8),
                v: 0.5,
            },
            CtlOp::PhasorPhase {
                node: NodeId::new(4),
                phase: 9,
            },
            CtlOp::LineStop {
                node: NodeId::new(7),
            },
            CtlOp::PhasorFreq {
                node: NodeId::new(3),
                f: 2.0,
            },
        ],
        &t,
    )
    .expect("groupable");
    assert_eq!(
        s,
        vec![
            GroupOp::OscFreq { kosc: 0 },
            GroupOp::Ramp { line: 0 },
            GroupOp::Jump { line: 0 },
            GroupOp::Sig { sig: 0 },
            GroupOp::Phase { slot: 1 },
            GroupOp::Stop { line: 0 },
            GroupOp::Freq { kph: 0 },
        ]
    );
    assert_eq!(
        c,
        vec![
            GroupConst::F(440.0),
            GroupConst::F(2.0),
            GroupConst::F(30.0),
            GroupConst::F(3.0),
            GroupConst::F(0.5),
            GroupConst::U(9),
            GroupConst::F(2.0),
        ]
    );
    // An update of an unreached target is dropped, as `conv` drops it.
    let (s, c) = group_shape(
        &[
            CtlOp::PhasorFreq {
                node: NodeId::new(99),
                f: 1.0,
            },
            CtlOp::SigSet {
                node: NodeId::new(99),
                v: 1.0,
            },
        ],
        &t,
    )
    .expect("groupable");
    assert!(s.is_empty() && c.is_empty());
}

/// A dispatch that prints, drives a non-pd oscillator slot or names a `line~` without cells keeps its own case.
#[test]
fn linetab_own_case_dispatches() {
    let t = targets();
    let print = CtlOp::Print {
        label: "x".into(),
        atoms: vec![MAtom::F(1.0)],
    };
    assert!(group_shape(
        &[
            CtlOp::SigSet {
                node: NodeId::new(8),
                v: 1.0
            },
            print
        ],
        &t
    )
    .is_none());
    assert!(group_shape(
        &[CtlOp::PhasorFreq {
            node: NodeId::new(4),
            f: 1.0
        }],
        &t
    )
    .is_none());
    assert!(group_shape(
        &[CtlOp::PhasorFreq {
            node: NodeId::new(6),
            f: 1.0
        }],
        &t
    )
    .is_none());
    assert!(group_shape(
        &[CtlOp::LineStop {
            node: NodeId::new(99)
        }],
        &t
    )
    .is_none());
}

/// The sets: every dispatch of one shape wherever it is (interleaved ramps), only sets of at least `min` (and
/// never one dispatch alone), ordered by their first dispatch.
#[test]
fn linetab_sets_of_one_shape() {
    let a = [GroupOp::OscFreq { kosc: 0 }];
    let b = [GroupOp::OscFreq { kosc: 1 }];
    let c = [GroupOp::Sig { sig: 0 }];
    let sh: Vec<Option<&[GroupOp]>> = vec![
        Some(&c),
        Some(&a),
        Some(&b),
        None,
        Some(&a),
        Some(&b),
        Some(&a),
        Some(&b),
    ];
    assert_eq!(group_sets(&sh, 3), vec![vec![1, 4, 6], vec![2, 5, 7]]);
    assert_eq!(group_sets(&sh, 4), Vec::<Vec<usize>>::new());
    assert_eq!(group_sets(&sh, 1), vec![vec![1, 4, 6], vec![2, 5, 7]]);
    const { assert!(DISP_GROUP_MIN >= 2) };
}

/// A 1000-tick ramp into an `osc~`: one group case, no case per dispatch, its frequencies a `[1000 x float]`
/// table, in both pd modes; and `pdlang_process` is the same code at 1000 and 4000 ticks but for the dispatch
/// count it compares the next rank with (the tables grow; pdlang mode's run-time order tables are blocks of
/// their own at both sizes, so the state layout is the same too).
#[test]
fn linetab_one_case_for_a_ramp() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ctx_ir(&ramps(&["0 \\, 1000 1000"]), mode);
        assert_eq!(blocks(&ir, "ev.g"), 1, "{:?}", mode);
        assert_eq!(blocks(&ir, "ev.d"), 0, "{:?}", mode);
        assert!(
            ir.contains("@ctl_grp0_c0 = private constant [1000 x float]"),
            "{:?}",
            mode
        );
        assert!(
            ir.contains("@ctl_grp_of = private constant [1000 x i32]"),
            "{:?}",
            mode
        );
        let process = |ir: &str, nd: usize| {
            let p = ir.split("define void @pdlang_process").nth(1).unwrap();
            let p = p.split("\ndefine ").next().unwrap();
            let cmp = format!("%ev.lt = icmp ult i32 %ev.cur, {}\n", nd);
            assert!(p.contains(&cmp), "{:?}", mode);
            p.replace(&cmp, "%ev.lt = icmp ult i32 %ev.cur, ND\n")
        };
        let long = ctx_ir(&ramps(&["0 \\, 1000 4000"]), mode);
        assert_eq!(process(&ir, 1000), process(&long, 4000), "{:?}", mode);
    }
}

/// Two ramps at once interleave their grain ticks: two group cases (one per `osc~`), no case per dispatch.
#[test]
fn linetab_interleaved_ramps() {
    let ir = ctx_ir(
        &ramps(&["100 \\, 1100 500", "2000 \\, 300 400"]),
        CompatMode::Libpd,
    );
    assert_eq!(blocks(&ir, "ev.g"), 2);
    assert_eq!(blocks(&ir, "ev.d"), 0);
}

/// hvcc mode never groups: a `del` chain's dispatches keep one case each.
#[test]
fn linetab_hvcc_mode_untouched() {
    let text = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n\
                #X obj 20 80 del 10;\n#X obj 120 80 del 20;\n#X msg 20 110 440;\n#X msg 120 110 660;\n\
                #X obj 20 140 osc~ 220;\n#X obj 20 170 *~ 0.5;\n#X obj 20 200 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 2 0 4 0;\n\
                #X connect 3 0 5 0;\n#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
                #X connect 7 0 8 0;\n#X connect 7 0 8 1;\n";
    let ir = with_min(1, || ctx_ir(text, CompatMode::Hvcc));
    assert!(blocks(&ir, "ev.d") >= 2, "one case per dispatch");
    assert_eq!(blocks(&ir, "ev.g"), 0);
    assert!(!ir.contains("ctl_grp"));
}

/// The output of grouped dispatches is bit-identical to the same patch built with one case per dispatch, in the
/// render ABI and the ctx ABI, in both pd modes: one ramp past the render's end, two interleaved ramps ending
/// inside it.
#[test]
fn linetab_output_matches_one_case_per_dispatch() {
    let pats = [
        ramps(&["0 \\, 1000 200"]),
        ramps(&["100 \\, 1100 60", "2000 \\, 300 40"]),
    ];
    for text in &pats {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = ctx_ir(text, mode);
            let ir1 = with_min(usize::MAX, || ctx_ir(text, mode));
            assert!(blocks(&ir, "ev.g") >= 1 && blocks(&ir1, "ev.g") == 0);
            let nblk = 100;
            let g = render(text, mode, nblk);
            let o = with_min(usize::MAX, || render(text, mode, nblk));
            assert_eq!(g, o, "render ABI, {:?}", mode);
            let gc = render_ctx(text, mode, nblk);
            let oc = with_min(usize::MAX, || render_ctx(text, mode, nblk));
            assert_eq!(gc, oc, "ctx ABI, {:?}", mode);
            assert!(g.iter().any(|b| f32::from_bits(*b) != 0.0), "audible");
        }
    }
}
