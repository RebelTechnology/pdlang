//! pdlang mode's `minmax-nm` deviation: `max~` / `min~` / `clip~` keep libpd's compare-and-select
//! (`Signal::PdMax` / `PdMin` / `PdClip`), and pdlang mode marks each of those compares and selects `nnan nsz`, so
//! LLVM may pick the target's single min / max instruction (Cortex-M7 `vmaxnm` / `vminnm`). libpd mode keeps them
//! unflagged (Pd's value for a NaN and a signed zero, bit for bit); hvcc mode keeps `llvm.maxnum` / `llvm.minnum`
//! with no flag. A `clip~` with constant bounds in order compares its lower bound with the upper select instead, on
//! every target with a float min / max instruction (`compile::has_float_min_max`); on the Cortex-M4F, which has none,
//! it is libpd mode's unflagged form. The gated rows against libpd are the compliance suite's `tests/cases/maxnm.mk`.

use crate::compile::{self, Target};
use crate::lower::pdosc_cycle105_tests::ir;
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
