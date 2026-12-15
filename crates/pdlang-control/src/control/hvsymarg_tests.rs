//! hvcc mode: a box whose hvcc libs/pd abstraction forces a creation argument to a Heavy object's `float` argument
//! (classes.rs `HV_FLOAT_ARG_CLASSES`) and holds a symbol there that Python's `float()` does not read is refused by
//! the class check with hvcc's own reason, connected or not; hvcc's generation fails such a box. The classes hvcc
//! builds with a symbol argument, and the pd modes, keep their result. The renders against hvcc are the compliance
//! suite's `hsya_*` rows (tests/cases/hvsymarg.mk).
use super::super::desugar::desugar_gui;
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

/// hvcc's reason for a box of `class` whose `k`-th creation argument `v` fails Heavy object `obj`'s argument `name`.
fn hv_text(class: &str, k: usize, obj: &str, name: &str, v: &str) -> String {
    format!(
        "`{}` creation arg {} is not a number: hvcc's pd2hv fails the box (Heavy {} cannot convert argument \"{}\" \
         with value \"{}\" to type float); {}",
        class, k, obj, name, v, HVCC_REJECTS
    )
}

/// `body` (nodes from 0) in `mode`, as parsed.
fn parse(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `obj` (node 0) with no connection, beside an audible `osc~ 440 -> *~ 0.1 -> dac~`.
fn lone(obj: &str) -> String {
    format!(
        "#X obj 10 10 {};\n#X obj 10 40 osc~ 440;\n#X obj 10 70 *~ 0.1;\n#X obj 10 100 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        obj
    )
}

/// `[sig~ 1]` (node 0) into inlet 0 of `obj` (node 1) -> `dac~` (node 2).
fn fed_sig(obj: &str) -> String {
    format!(
        "#X obj 10 10 sig~ 1;\n#X obj 10 40 {};\n#X obj 10 70 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        obj
    )
}

/// The front end's last pass and the class check on `p`: the check's result and the pass's warnings.
fn desugar_check(p: &Patch) -> (Result<(), Diag>, Vec<Warning>) {
    let (d, w) = warn::collect(|| desugar_gui(p));
    (check_lowered_classes_env(&d, true, false), w)
}

/// Each box hvcc's generation fails, with the class, slot, Heavy object and argument its error names.
const REFUSED: &[(&str, &str, usize, &str, &str)] = &[
    ("phasor~ foo", "phasor~", 1, "phasor", "frequency"),
    ("osc~ foo", "osc~", 1, "phasor", "frequency"),
    ("sig~ foo", "sig~", 1, "var", "k"),
    ("env~ foo", "env~", 1, "__env~f", "windowSize"),
    ("env~ 1024 foo", "env~", 2, "__env~f", "period"),
    ("div foo", "div", 1, "__intdiv", "k"),
    ("int foo", "int", 1, "if", "k"),
    ("i foo", "i", 1, "if", "k"),
    ("spigot foo", "spigot", 1, "if", "k"),
    ("pipe foo", "pipe", 1, "__delay", "delay"),
];

/// An unconnected box hvcc fails is refused with hvcc's reason after every pass: the inert-box pass does not drop it.
#[test]
fn hvsymarg_refuses_each_class_unconnected() {
    for (obj, class, k, hobj, name) in REFUSED {
        let p = parse(&lone(obj), CompatMode::Hvcc);
        assert_eq!(dropped_box(&p, &p.nodes[0]), None, "{obj}");
        let (r, w) = desugar_check(&p);
        let e = r.expect_err(obj);
        assert!(
            e.text().contains(&hv_text(class, *k, hobj, name, "foo")),
            "{obj}: {e}"
        );
        assert!(e.text().contains("(node 0)"), "{obj}: {e}");
        assert!(w.is_empty(), "{obj}: {w:?}");
    }
}

/// A fed signal box hvcc fails is refused with hvcc's reason, at the box.
#[test]
fn hvsymarg_refuses_a_fed_box() {
    for (obj, class, k, hobj, name) in [
        ("phasor~ foo", "phasor~", 1, "phasor", "frequency"),
        ("env~ foo", "env~", 1, "__env~f", "windowSize"),
    ] {
        let (r, _) = desugar_check(&parse(&fed_sig(obj), CompatMode::Hvcc));
        let e = r.expect_err(obj);
        assert!(
            e.text().contains(&hv_text(class, k, hobj, name, "foo")),
            "{obj}: {e}"
        );
        assert!(e.text().contains("(node 1)"), "{obj}: {e}");
    }
}

/// The check leaves what pd2hv converts: a class whose abstraction leaves the argument as text or that hvcc lowers
/// through its own object, a slot the abstraction does not read (each built by hvcc), a value `float()` reads (`1_0`
/// builds; on `inf` / `nan` hvcc's generation stops later, and pdlang's own argument checks refuse them) and a
/// `$`-led argument.
#[test]
fn hvsymarg_leaves_what_hvcc_builds() {
    for obj in [
        "lop~ foo",
        "hip~ foo",
        "bp~ foo",
        "f foo",
        "float foo",
        "moses foo",
        "metro foo",
        "line 0 foo",
        "+ foo",
        "rpole~ foo",
        "cos~ foo",
        "table t foo",
        "phasor~ 1 foo",
        "env~ 1024 512 foo",
        "int 1_0",
        "phasor~ inf",
        "sig~ nan",
        "phasor~ \\$1",
        "int \\$2",
    ] {
        let p = parse(&lone(obj), CompatMode::Hvcc);
        assert_eq!(hv_creation_arg_why(&p, &p.nodes[0]), None, "{obj}");
    }
}

/// The pd modes keep their result: no hvcc refusal, and Pd's own reason where Pd does not create the box.
#[test]
fn hvsymarg_pd_modes_unchanged() {
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (obj, ..) in REFUSED {
            let p = parse(&lone(obj), m);
            assert_eq!(hv_creation_arg_why(&p, &p.nodes[0]), None, "{m:?} {obj}");
        }
        let p = parse(&lone("phasor~ foo"), m);
        let why = pd_creation_arg_why(&p, &p.nodes[0]).expect("Pd's reason");
        assert!(why.contains("vanilla Pd does not create"), "{m:?}: {why}");
        assert_eq!(
            pd_creation_arg_refusal(&p, &p.nodes[0]),
            Some(cerr(&p.nodes[0], &why)),
            "{m:?}"
        );
    }
}

/// Python's `float()` forms: decimals, exponents, `inf` / `nan` with a sign, `_` only between digits.
#[test]
fn hvsymarg_py_float_forms() {
    for s in [
        "1",
        "-2.5",
        "1e3",
        ".5",
        "inf",
        "-Infinity",
        "NaN",
        "1_000",
        "1_0.5",
    ] {
        assert!(py_float_reads(s), "{s}");
    }
    for s in ["foo", "0x10", "_1", "1_", "1__0", "f", "s", "1e", ""] {
        assert!(!py_float_reads(s), "{s}");
    }
}
