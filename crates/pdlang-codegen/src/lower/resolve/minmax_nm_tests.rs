//! pdlang mode's `minmax-nm` deviation: `max~` / `min~` / `clip~` keep libpd's compare-and-select
//! (`Signal::PdMax` / `PdMin` / `PdClip`), and pdlang mode marks each of those compares and selects `nnan nsz`, so
//! LLVM may pick the target's single min / max instruction (Cortex-M7 `vmaxnm` / `vminnm`). libpd mode keeps them
//! unflagged (Pd's value for a NaN and a signed zero, bit for bit); hvcc mode keeps `llvm.maxnum` / `llvm.minnum`
//! with no flag. The gated rows against libpd are the compliance suite's `tests/cases/maxnm.mk`.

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
