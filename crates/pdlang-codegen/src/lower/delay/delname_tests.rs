//! A numeric delay-line name in the pd modes: a nonzero one is Pd's `bad arguments` (the box is not created), a 0 is
//! the empty symbol, a `delwrite~` of which Pd names `delwrite~` and a reader of which reads no line
//! (`pd_numeric_name`, `delwrite_args_pd`, `pd_empty_name`); hvcc mode's refusals unchanged.

use super::*;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `osc~ 300` into `[<w>]`, `[<r>]` (fed `sig~ 5` when it is a `vd~` / `delread4~`) to both dac~ inlets.
fn root(w: &str, r: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 150 20 {w};\n#X obj 280 20 {r};\n\
         #X obj 410 20 dac~;\n#X obj 280 0 sig~ 5;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n{}",
        if r.starts_with("delread~") {
            ""
        } else {
            "#X connect 4 0 2 0;\n"
        }
    )
}

fn plan_in(text: &str, compat: CompatMode) -> Result<DelayPlan, Diag> {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = compat;
    DelayPlan::build(&p)
}

const BAD: &str =
    "vanilla Pd does not create the object (bad arguments: its name argument is a symbol, \
                   src/m_class.c `pd_typedmess`)";

#[test]
fn a_nonzero_numeric_name_is_pds_bad_arguments() {
    for m in PD_MODES {
        for (w, r, refused) in [
            ("delwrite~ 3 100", "delread~ 3 10", "delwrite~ (node 1)"),
            ("delwrite~ a 100", "delread~ 3 10", "delread~ (node 2)"),
            ("delwrite~ a 100", "vd~ 3", "vd~ (node 2)"),
            ("delwrite~ a 100", "delread4~ -2", "delread4~ (node 2)"),
        ] {
            let e = plan_in(&root(w, r), m)
                .err()
                .unwrap_or_else(|| panic!("{m:?} {w} {r}"));
            assert!(e.text().starts_with(refused), "{m:?} {w} {r}: {e}");
            assert!(
                e.text().contains("numeric table name"),
                "{m:?} {w} {r}: {e}"
            );
            assert!(e.text().contains(BAD), "{m:?} {w} {r}: {e}");
            assert!(!e.text().contains("unverified"), "{m:?} {w} {r}: {e}");
        }
    }
}

#[test]
fn a_delwrite_named_0_is_pds_line_named_delwrite() {
    for m in PD_MODES {
        for r in [
            "delread~ delwrite~ 10",
            "vd~ delwrite~",
            "delread4~ delwrite~",
        ] {
            let plan = plan_in(&root("delwrite~ 0 100", r), m)
                .unwrap_or_else(|e| panic!("{m:?} {r}: {e}"));
            assert_eq!(plan.tables.len(), 1, "{m:?} {r}");
            assert_eq!(plan.tables[0].name, "delwrite~", "{m:?} {r}");
            assert!(plan.tables[0].pd, "{m:?} {r}");
        }
    }
}

/// A reader named 0 reads no line, as Pd's does (a zero read): beside `[delwrite~ 0 100]`, whose line `delwrite~` it
/// does not read, the writer is then refused for having no reader.
#[test]
fn a_reader_named_0_reads_no_line() {
    for m in PD_MODES {
        for r in ["delread~ 0 10", "vd~ 0", "delread4~ 0"] {
            let e = plan_in(&root("delwrite~ 0 100", r), m)
                .err()
                .unwrap_or_else(|| panic!("{m:?} {r}"));
            assert!(e.is("DELWRITE_UNREAD"), "{m:?} {r}: {e}");
            assert_eq!(e.table(), Some("delwrite~"), "{m:?} {r}: {e}");
            assert!(
                e.text()
                    .starts_with("delwrite~ (node 1) table `delwrite~` has no delread~ / vd~"),
                "{m:?} {r}: {e}"
            );
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_numeric_name_refusal() {
    for (w, r) in [
        ("delwrite~ 3 100", "delread~ 3 10"),
        ("delwrite~ 0 100", "delread~ delwrite~ 10"),
        ("delwrite~ a 100", "vd~ 0"),
    ] {
        let e = plan_in(&root(w, r), CompatMode::Hvcc)
            .err()
            .unwrap_or_else(|| panic!("{w} {r}"));
        assert!(
            e.text().contains("has a numeric table name")
                && e.text().contains("not supported (unverified)"),
            "{w} {r}: {e}"
        );
    }
}
