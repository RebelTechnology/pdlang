//! `tabsend~` in the control layer (libpd / pdlang mode; the signal side is lowered in codegen, eval/tabsig.rs
//! `pd_tabsend`, tested in `crates/pdlang-codegen/src/lower/eval/tabsend_tests.rs` and, through the whole
//! graph, in src/control_lowering_tests.rs). The class check lets the box through in the pd modes; a message
//! into it, a table a control object writes and a table `array size` resizes each name `tabsend~`; a table named like
//! a non-finite number is a symbol; hvcc mode is not changed.
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn table(name: &str) -> String {
    format!("#N canvas 0 0 1 1 (subpatch) 0;\n#X array {name} 8 float 0;\n#A 0 1 2 3 4 5 6 7 8;\n#X restore 0 0 graph;\n")
}

/// `osc~ 100` (node 0) into `tabsend~ tt` (node 1), then `extra` boxes from node 2, the table `tt` last, and `edges`.
fn patch(extra: &str, edges: &str) -> String {
    format!(
        "#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ tt;\n{extra}{}#X connect 0 0 1 0;\n{edges}",
        table("tt")
    )
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

/// The control layer's class check passes a `tabsend~` in libpd / pdlang mode (it is a signal object lower lowers or
/// refuses); hvcc mode keeps the class refused.
#[test]
fn the_class_check_lets_it_through_in_the_pd_modes_only() {
    for mode in PD_MODES {
        let p = pt(&patch("", ""), mode);
        build(&p).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        check_lowered_classes_env(&desugar_gui(&p), false, false)
            .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    }
    let hv = pt(&patch("", ""), CompatMode::Hvcc);
    let e = check_lowered_classes_env(&desugar_gui(&hv), false, false).expect_err("refused");
    assert!(e.text().contains("class `tabsend~`"), "{e}");
}

/// A float, a bang or a `set` box into it: a `set` re-targets it and a float is its scalar input, neither is lowered; the
/// control layer refuses the message by name.
#[test]
fn a_message_into_it_is_refused_naming_tabsend() {
    for body in [
        "#X msg 0 0 set tt;\n",
        "#X msg 0 0 3;\n",
        "#X msg 0 0 bang;\n",
    ] {
        let text = patch(body, "#X connect 2 0 1 0;\n");
        for mode in PD_MODES {
            let e = build(&pt(&text, mode)).expect_err("refused");
            assert!(
                e.text().contains("into `tabsend~` (node 1) inlet 0: ")
                    && e.text()
                        .contains("a message into `tabsend~` is not lowered")
                    && e.text().contains("a `set` re-targets it at run time"),
                "{mode:?} {body}: {e}"
            );
        }
    }
}

/// A control `tabwrite` writes the table at run time: the second writer is refused, naming `tabsend~`, the table and the
/// control writer (two writers of one table stay refused by design).
#[test]
fn a_table_a_control_tabwrite_writes_is_refused_naming_tabsend() {
    let text = patch(
        "#X obj 0 0 loadbang;\n#X obj 0 0 tabwrite tt;\n",
        "#X connect 2 0 3 0;\n",
    );
    for mode in PD_MODES {
        let e = build(&pt(&text, mode)).expect_err("refused");
        assert!(
            e.text().contains("`tabsend~` (node 1)")
                && e.text().contains("table `tt`")
                && e.text().contains("`tabwrite` (node 3)")
                && e.text().contains("a second writer"),
            "{mode:?}: {e}"
        );
    }
}

/// `array size` resizes the table at run time: the sender writes `min(length, 64)` points each tick, which is not built.
#[test]
fn a_table_array_size_resizes_is_refused_naming_tabsend() {
    let text = patch(
        "#X obj 0 0 loadbang;\n#X msg 0 0 4;\n#X obj 0 0 array size tt;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    for mode in PD_MODES {
        let e = build(&pt(&text, mode)).expect_err("refused");
        assert!(
            e.text().contains("`tabsend~`")
                && e.text()
                    .contains("a `tabsend~` over a table resized at run time is not built"),
            "{mode:?}: {e}"
        );
    }
}

/// The class's name argument is a string: `inf` / `nan` text is a table name, which the non-finite-argument check
/// (it refuses such text where a float is expected) lets pass, as it does for `tabreceive~`.
#[test]
fn a_table_named_like_a_non_finite_number_passes_the_non_finite_argument_check() {
    for name in ["inf", "nan"] {
        let text = format!("#X obj 0 0 tabsend~ {name};\n#X obj 0 0 osc~;\n#X connect 1 0 0 0;\n");
        for mode in PD_MODES {
            crate::pdparse::check_nonfinite_args(&pt(&text, mode))
                .unwrap_or_else(|e| panic!("{mode:?} {name}: {e}"));
        }
    }
}
