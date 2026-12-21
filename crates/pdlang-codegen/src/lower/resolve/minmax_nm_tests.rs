//! pdlang mode's `minmax-nm` deviation: `max~` / `min~` / `clip~` keep libpd's compare-and-select
//! (`Signal::PdMax` / `PdMin` / `PdClip`), and pdlang mode marks each of those compares and selects `nnan nsz`, so
//! LLVM may pick the target's single min / max instruction (Cortex-M7 `vmaxnm` / `vminnm`). libpd mode keeps them
//! unflagged (Pd's value for a NaN and a signed zero, bit for bit); hvcc mode keeps `llvm.maxnum` / `llvm.minnum`
//! with no flag. A `clip~` with constant bounds in order compares its lower bound with the upper select instead, on
//! every target with a float min / max instruction (`compile::has_float_min_max`); on the Cortex-M4F, which has none,
//! it is libpd mode's unflagged form. A `max~` / `min~` whose right inlet takes messages and no signal takes Pd's
//! scalar order on every route. The gated rows against libpd are the compliance suite's `tests/cases/maxnm.mk` and
//! `tests/cases/maxmsg.mk`.

use crate::compile::{self, Target};
use crate::lower::pdosc_tests::ir;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

/// `osc~ 220` (and `osc~ 330` into inlet 1 when `two`) `-> <obj> -> dac~` (both channels).
fn patch(obj: &str, two: bool) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 10 10 osc~ 220;\n#X obj 10 70 {};\n#X obj 10 130 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        obj
    );
    if two {
        s.push_str("#X obj 200 10 osc~ 330;\n#X connect 3 0 1 1;\n");
    }
    s
}

/// The patches under test: each a `max~` / `min~` with a signal or a scalar right operand, and a `clip~`.
const CASES: [(&str, bool); 6] = [
    ("max~", true),
    ("max~ 0.25", false),
    ("min~", true),
    ("min~ 0.25", false),
    ("clip~ -0.5 0.5", false),
    ("clip~ 0.5 -0.25", false),
];

/// The `fcmp` / `select` lines of `ir` whose value is one of the pd-mode `max~` / `min~` / `clip~` selects
/// (`%pdmax*`, `%pdmin*`, `%pdclip*`).
fn minmax_lines(ir: &str) -> Vec<&str> {
    ir.lines()
        .map(str::trim)
        .filter(|l| {
            (l.starts_with("%pdmax") || l.starts_with("%pdmin") || l.starts_with("%pdclip"))
                && (l.contains("= fcmp ") || l.contains("= select "))
        })
        .collect()
}

#[test]
fn pdlang_mode_marks_each_compare_and_select_nnan_nsz() {
    for (obj, two) in CASES {
        let t = ir(&patch(obj, two), CompatMode::Pdlang);
        let lines = minmax_lines(&t);
        let want = if obj.starts_with("clip~") { 4 } else { 2 };
        assert!(lines.len() >= want, "{}: {:?}", obj, lines);
        for l in &lines {
            assert!(
                l.contains("= fcmp nnan nsz ") || l.contains("= select nnan nsz "),
                "{}: {}",
                obj,
                l
            );
        }
        assert!(
            !t.contains("llvm.maxnum.f32") && !t.contains("llvm.minnum.f32"),
            "{}",
            obj
        );
    }
}

/// The lower-bound compare (`%pdclip_ge`) of `t`.
fn ge(t: &str) -> String {
    t.lines()
        .map(str::trim)
        .find(|l| l.starts_with("%pdclip_ge"))
        .expect("the lower-bound compare")
        .to_string()
}

/// [`ir`] built for the object of `target` with CPU `cpu`, as the driver builds it
/// (`compile::with_float_min_max` of `compile::has_float_min_max`).
fn ir_for(text: &str, compat: CompatMode, target: Target, cpu: Option<&str>) -> String {
    compile::with_float_min_max(compile::has_float_min_max(target, cpu), || ir(text, compat))
}

/// Every target and CPU an object is emitted for, and whether it has a float min / max instruction.
const TARGETS: [(Target, Option<&str>, bool); 5] = [
    (Target::Arm, None, false),
    (Target::Arm, Some("cortex-m4"), false),
    (Target::Arm, Some("cortex-m7"), true),
    (Target::Native, None, true),
    (Target::Wasm, None, true),
];

#[test]
fn only_the_cortex_m4_lacks_a_float_min_max_instruction() {
    for (target, cpu, has) in TARGETS {
        assert_eq!(
            compile::has_float_min_max(target, cpu),
            has,
            "{:?} {:?}",
            target,
            cpu
        );
    }
    // Every thumbv7em CPU `-mcpu=` takes is decided, the default included.
    for (c, _) in crate::ARM_CPUS {
        assert_eq!(
            compile::has_float_min_max(Target::Arm, Some(c)),
            *c != crate::ARM_CPU,
            "{}",
            c
        );
    }
}

#[test]
fn pdlang_mode_compares_constant_bounds_in_order_with_the_upper_select() {
    // `lo <= f` and `lo <= min(f, hi)` agree for every non-NaN input when `lo <= hi`, so pdlang mode tests the
    // lower bound on the inner select there (a plain max) on a target with a float min / max instruction (here the
    // Cortex-M7); bounds out of order keep Pd's `lo <= f`, as libpd mode.
    let m7 = |obj: &str, mode| ir_for(&patch(obj, false), mode, Target::Arm, Some("cortex-m7"));
    let t = m7("clip~ -0.5 0.5", CompatMode::Pdlang);
    assert!(ge(&t).ends_with("%pdclip_min"), "{}", ge(&t));
    for (obj, mode) in [
        ("clip~ 0.5 -0.25", CompatMode::Pdlang),
        ("clip~ -0.5 0.5", CompatMode::Libpd),
        ("clip~ 0.5 -0.25", CompatMode::Libpd),
    ] {
        let t = m7(obj, mode);
        assert!(
            !ge(&t).contains("%pdclip_min"),
            "{:?} {}: {}",
            mode,
            obj,
            ge(&t)
        );
    }
}

#[test]
fn the_in_order_clip_takes_the_upper_select_only_where_the_target_has_min_max() {
    // pdlang mode: the reordered, flagged compare on the Cortex-M7, native and wasm32; libpd mode's unflagged
    // compare of the input on the Cortex-M4 (named or the default CPU). libpd mode's IR is the same on all.
    let p = patch("clip~ -0.5 0.5", false);
    let libpd = ir(&p, CompatMode::Libpd);
    assert!(!ge(&libpd).contains("%pdclip_min"), "{}", ge(&libpd));
    for (target, cpu, has) in TARGETS {
        let t = ir_for(&p, CompatMode::Pdlang, target, cpu);
        assert_eq!(
            ge(&t).ends_with("%pdclip_min"),
            has,
            "{:?} {:?}: {}",
            target,
            cpu,
            ge(&t)
        );
        assert_eq!(
            ge(&t).contains("= fcmp nnan nsz ole float -5.000000e-01, "),
            has,
            "{:?} {:?}: {}",
            target,
            cpu,
            ge(&t)
        );
        assert_eq!(
            ir_for(&p, CompatMode::Libpd, target, cpu),
            libpd,
            "{:?} {:?}",
            target,
            cpu
        );
    }
    // Without a target (the JIT's module, a direct lowering) the reordered form, as every target but the M4F.
    assert!(ge(&ir(&p, CompatMode::Pdlang)).ends_with("%pdclip_min"));
}

#[test]
fn the_cortex_m4_in_order_clip_is_libpd_modes() {
    // On the M4F pdlang mode's in-order `clip~` is libpd mode's compare-and-select line for line, unflagged (the
    // flags alone let LLVM turn the selects into a min and a max, which unshares the compares); bounds out of order
    // keep the flags there, as on every target.
    let p = patch("clip~ -0.5 0.5", false);
    for cpu in [None, Some("cortex-m4")] {
        let m4 = ir_for(&p, CompatMode::Pdlang, Target::Arm, cpu);
        let a = minmax_lines(&m4);
        assert_eq!(a.len(), 4, "{:?}", a);
        assert_eq!(a, minmax_lines(&ir(&p, CompatMode::Libpd)), "{:?}", cpu);
    }
    let out = ir_for(
        &patch("clip~ 0.5 -0.25", false),
        CompatMode::Pdlang,
        Target::Arm,
        None,
    );
    let lines = minmax_lines(&out);
    assert_eq!(lines.len(), 4, "{:?}", lines);
    assert!(
        lines.iter().all(|l| l.contains(" nnan nsz ")),
        "{:?}",
        lines
    );
}

#[test]
fn pdlang_mode_keeps_a_clip_with_equal_bounds_unflagged() {
    // `clip~ k k` is `k` for every input in Pd, NaN and signed zeros included: pdlang mode keeps libpd mode's
    // unflagged compares and selects, which LLVM folds to the constant.
    for obj in ["clip~ 0.3 0.3", "clip~ 0 0"] {
        let t = ir(&patch(obj, false), CompatMode::Pdlang);
        let lines = minmax_lines(&t);
        assert_eq!(lines.len(), 4, "{}: {:?}", obj, lines);
        assert!(!t.contains("nnan") && !t.contains("nsz"), "{}", obj);
    }
}

#[test]
fn libpd_mode_keeps_the_compare_and_select_unflagged() {
    for (obj, two) in CASES {
        let t = ir(&patch(obj, two), CompatMode::Libpd);
        let lines = minmax_lines(&t);
        let want = if obj.starts_with("clip~") { 4 } else { 2 };
        assert!(lines.len() >= want, "{}: {:?}", obj, lines);
        for l in &lines {
            assert!(
                !l.contains("nnan") && !l.contains("nsz") && !l.contains("fast"),
                "{}: {}",
                obj,
                l
            );
        }
        assert!(
            !t.contains("llvm.maxnum.f32") && !t.contains("llvm.minnum.f32"),
            "{}",
            obj
        );
    }
}

/// The ctx module's IR before optimisation, the patch read as the driver reads a file (sub-patches flattened).
#[allow(clippy::let_and_return)]
fn ctx_ir(text: &str, compat: CompatMode) -> String {
    let ctx = inkwell::context::Context::create();
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = compat;
    let m = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("builds");
    let s = m.print_to_string().to_string();
    s
}

/// The operands of each pd-mode `max~` / `min~` compare of `ir` (`%pdmax* = fcmp` / `%pdmin* = fcmp`), in order.
fn compare_operands(ir: &str) -> Vec<(String, String)> {
    ir.lines()
        .map(str::trim)
        .filter(|l| (l.starts_with("%pdmax") || l.starts_with("%pdmin")) && l.contains("= fcmp "))
        .map(|l| {
            let ops = l.split(" float ").nth(1).expect("operands");
            let (a, b) = ops.split_once(", ").expect("two operands");
            (a.to_string(), b.to_string())
        })
        .collect()
}

/// `osc~ 220 -> <obj> -> dac~`, and `loadbang [-> metro 50] -> [0.5( -> <obj>` (`via` the classes between the
/// loadbang and the message box, e.g. `metro 50`) on the right inlet, through a user's `sig~` when `sig`.
fn msg_patch(obj: &str, via: &str, sig: bool) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 10 10 osc~ 220;\n#X obj 10 70 {};\n#X obj 10 130 dac~;\n\
         #X obj 200 10 loadbang;\n#X msg 200 70 0.5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n",
        obj
    );
    let mut next = 5;
    let mut from = 3;
    if !via.is_empty() {
        s.push_str(&format!(
            "#X obj 200 40 {};\n#X connect 3 0 {} 0;\n",
            via, next
        ));
        from = next;
        next += 1;
    }
    s.push_str(&format!("#X connect {} 0 4 0;\n", from));
    if sig {
        s.push_str(&format!(
            "#X obj 200 100 sig~;\n#X connect 4 0 {} 0;\n#X connect {} 0 1 1;\n",
            next, next
        ));
    } else {
        s.push_str("#X connect 4 0 1 1;\n");
    }
    s
}

/// `osc~ 220 -> [pd sub] -> dac~`, the sub-patch reblocked by `block~ 128` holding `inlet~ -> <obj> -> outlet~` and
/// `loadbang [-> <via>] -> [0.5( -> <obj>` on the right inlet.
fn region_patch(obj: &str, via: &str) -> String {
    let (chain, msg_src) = if via.is_empty() {
        (String::new(), 4)
    } else {
        (format!("#X obj 200 40 {};\n", via), 6)
    };
    let via_edge = if via.is_empty() {
        String::new()
    } else {
        "#X connect 4 0 6 0;\n".to_string()
    };
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 10 10 osc~ 220;\n#N canvas 0 0 400 300 sub 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 70 {obj};\n#X obj 10 130 outlet~;\n#X obj 100 10 block~ 128;\n#X obj 200 10 loadbang;\n\
         #X msg 200 70 0.5;\n{chain}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{via_edge}#X connect {msg_src} 0 5 0;\n\
         #X connect 5 0 1 1;\n#X restore 10 70 pd sub;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"
    )
}

/// Is `op` the value of the floats sent to the right inlet: a value cell (`%ksig*` on the static schedule and in a
/// region, `%qsig*` on the run-time queue) or the load-time float a region folds in (`0.5`)?
fn is_right_value(op: &str) -> bool {
    op.contains("ksig") || op.contains("qsig") || op == "5.000000e-01"
}

#[test]
fn msg_right_takes_the_scalar_order_on_every_route() {
    // Pd's scalar routine `l > k ? l : k` (`l < k ? l : k`): the left signal is the compare's first operand and the
    // floats sent to the right inlet its second, on the static schedule, the run-time queue (`metro`) and in a
    // reblocked canvas (a load-time float folded in, or a value cell the queue sets), with or without an argument.
    for obj in ["max~ 0", "max~", "min~ 0", "min~"] {
        for (route, text) in [
            ("static", msg_patch(obj, "", false)),
            ("queue", msg_patch(obj, "metro 50", false)),
            ("region", region_patch(obj, "")),
            ("region queue", region_patch(obj, "metro 50")),
        ] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ops = compare_operands(&ctx_ir(&text, mode));
                assert_eq!(ops.len(), 1, "{} {} {:?}: {:?}", obj, route, mode, ops);
                let (a, b) = &ops[0];
                assert!(
                    !is_right_value(a) && is_right_value(b),
                    "{} {} {:?}: {:?}",
                    obj,
                    route,
                    mode,
                    ops
                );
            }
        }
    }
}

#[test]
fn msg_right_through_a_users_sig_keeps_the_two_signal_order() {
    // A `sig~` of the patch's own on the right inlet is a signal connection: Pd's two-signal routine `r > l ? r : l`,
    // the right operand first, whatever drives the `sig~`.
    for obj in ["max~", "min~"] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ops = compare_operands(&ctx_ir(&msg_patch(obj, "", true), mode));
            assert_eq!(ops.len(), 1, "{} {:?}: {:?}", obj, mode, ops);
            let (a, b) = &ops[0];
            assert!(
                is_right_value(a) && !is_right_value(b),
                "{} {:?}: {:?}",
                obj,
                mode,
                ops
            );
        }
    }
}

#[test]
fn msg_right_hvcc_mode_keeps_the_intrinsics() {
    for obj in ["max~ 0", "max~", "min~ 0", "min~"] {
        let t = ctx_ir(&msg_patch(obj, "", false), CompatMode::Hvcc);
        assert!(compare_operands(&t).is_empty(), "{}", obj);
        assert!(
            t.contains("@llvm.maxnum.f32") || t.contains("@llvm.minnum.f32"),
            "{}",
            obj
        );
    }
}

#[test]
fn msg_right_tag_marks_the_boxes_pd_reads_as_a_scalar() {
    use crate::lower::resolve::{tag_pd_scalar_rights, PD_SCALAR_RIGHT_TAG};
    let tagged = |text: &str, mode: CompatMode| {
        let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
        p.compat = mode;
        let q = tag_pd_scalar_rights(&p);
        q.node(NodeId::new(1)).expect("the box").body == vec![PD_SCALAR_RIGHT_TAG.to_string()]
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // Messages only, with or without an argument.
        assert!(tagged(&msg_patch("max~", "", false), mode));
        assert!(tagged(&msg_patch("min~ 0", "metro 50", false), mode));
        // A signal on the right inlet: Pd's two-signal routine, or (with an argument) a connection Pd ignores.
        assert!(!tagged(&msg_patch("max~", "", true), mode));
        let both = format!(
            "{}#X obj 300 10 osc~ 3;\n#X connect 5 0 1 1;\n",
            msg_patch("max~ 1", "", false)
        );
        assert!(tagged(&both, mode));
        let mixed = format!(
            "{}#X obj 300 10 osc~ 3;\n#X connect 5 0 1 1;\n",
            msg_patch("max~", "", false)
        );
        assert!(!tagged(&mixed, mode));
        // Nothing on the right inlet: the argument (or 0) is the scalar already.
        assert!(!tagged(&patch("max~ 0.25", false), mode));
    }
    assert!(!tagged(&msg_patch("max~", "", false), CompatMode::Hvcc));
}

#[test]
fn hvcc_mode_keeps_the_unflagged_intrinsics() {
    for (obj, two) in CASES {
        let t = ir(&patch(obj, two), CompatMode::Hvcc);
        assert!(minmax_lines(&t).is_empty(), "{}", obj);
        let calls: Vec<&str> = t
            .lines()
            .filter(|l| {
                l.contains("call")
                    && (l.contains("@llvm.maxnum.f32") || l.contains("@llvm.minnum.f32"))
            })
            .collect();
        assert!(!calls.is_empty(), "{}", obj);
        for l in calls {
            assert!(!l.contains("nnan") && !l.contains("nsz"), "{}: {}", obj, l);
        }
    }
}
