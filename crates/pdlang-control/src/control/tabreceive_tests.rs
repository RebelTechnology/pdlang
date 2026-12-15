//! `tabreceive~` in the control layer (libpd / pdlang mode; the signal side is lowered in codegen, eval/tabsig.rs
//! `pd_tabrecv`, tested in `crates/pdlang-codegen/src/lower/eval/tabreceive_tests.rs` and, through the whole
//! graph, in src/control_lowering_tests.rs). The class check lets the box through in the pd modes; a message
//! into it, a table a control object writes and a table `array size` resizes each name `tabreceive~`; a table named
//! like a non-finite number is a symbol; hvcc mode is not changed.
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

/// `tabreceive~ tt` into `dac~`, then `extra` boxes from node 2, the table `tt` last, and `edges`.
fn patch(extra: &str, edges: &str) -> String {
    format!(
        "#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n{extra}{}#X connect 0 0 1 0;\n{edges}",
        table("tt")
    )
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

/// The class check passes a `tabreceive~` in libpd / pdlang mode (it is a signal object lower lowers or refuses).
#[test]
fn the_class_check_lets_it_through_in_the_pd_modes() {
    for mode in PD_MODES {
        build(&pt(&patch("", ""), mode)).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    }
}

/// A control `tabwrite` writes the table at run time: the control layer passes the `tabreceive~` (it copies the table's
/// cells each tick, lower eval/tabsig.rs `pd_tabrecv`) and lists the table among the written ones; a second writer
/// `tabwrite~` beside it is refused, naming it, the table and the control writer.
#[test]
fn a_table_a_control_tabwrite_writes_passes_and_a_second_writer_is_refused() {
    let text = patch(
        "#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 tabwrite tt;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    let second = patch(
        "#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 tabwrite tt;\n#X obj 0 0 tabwrite~ tt;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 5 0;\n",
    );
    for mode in PD_MODES {
        let p = pt(&text, mode);
        build(&p).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        let m = pd_mtab_init(&p).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        assert_eq!(m.get("tt").map(|v| v.len()), Some(8), "{mode:?}");
        // The control writer's check names the second writer.
        let want = "`tabwrite` over table `tt`: `tabwrite~` (node 5) may write it (a second writer";
        let e = build(&pt(&second, mode)).expect_err("refused");
        assert!(e.text().contains(want), "{mode:?}: {e}");
        let e = pd_mtab_init(&pt(&second, mode)).expect_err("refused");
        assert!(e.text().contains(want), "{mode:?}: {e}");
    }
}

/// `array size` resizes the table at run time: Pd copies `min(length, 64)` points each tick, which is not built.
#[test]
fn a_table_array_size_resizes_is_refused_naming_tabreceive() {
    let text = patch(
        "#X obj 0 0 loadbang;\n#X msg 0 0 4;\n#X obj 0 0 array size tt;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    for mode in PD_MODES {
        let e = build(&pt(&text, mode)).expect_err("refused");
        assert!(
            e.text().contains("`tabreceive~`")
                && e.text()
                    .contains("a `tabreceive~` over a table resized at run time is not built"),
            "{mode:?}: {e}"
        );
    }
}

/// A float, a bang or a `set` box into it: its only method is `set`, which the control layer refuses by name.
#[test]
fn a_message_into_it_is_refused_naming_tabreceive() {
    for body in [
        "#X msg 0 0 set tt;\n",
        "#X msg 0 0 3;\n",
        "#X msg 0 0 bang;\n",
    ] {
        let text = patch(body, "#X connect 2 0 0 0;\n");
        for mode in PD_MODES {
            let e = build(&pt(&text, mode)).expect_err("refused");
            assert!(
                e.text().contains("into `tabreceive~` (node 0) inlet 0: ")
                    && e.text()
                        .contains("its only method is `set`, which re-targets it at run time"),
                "{mode:?} {body}: {e}"
            );
        }
    }
}

/// The class's name argument is a string: `inf` / `nan` text is a table name, which the non-finite-argument check
/// (it refuses such text where a float is expected) lets pass, as it does for `tabread~`.
#[test]
fn a_table_named_like_a_non_finite_number_passes_the_non_finite_argument_check() {
    for name in ["inf", "nan"] {
        for class in ["tabreceive~", "tabread~"] {
            let text =
                format!("#X obj 0 0 {class} {name};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n");
            for mode in PD_MODES {
                crate::pdparse::check_nonfinite_args(&pt(&text, mode))
                    .unwrap_or_else(|e| panic!("{mode:?} {class} {name}: {e}"));
            }
        }
    }
    let other = pt("#X obj 0 0 metro inf;\n", CompatMode::Hvcc);
    assert!(crate::pdparse::check_nonfinite_args(&other).is_err());
}
