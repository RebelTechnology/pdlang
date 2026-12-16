//! A `pd @hv_obj <type>` box of a type pdlang does not collapse (`log2` / `log10`) is an object of hvcc's internal IR, a
//! non-goal: in hvcc mode the loader refuses it at the box, before any later check sees the patch ([`hv_ir_box`]). In
//! libpd and pdlang mode one whose canvas holds a box (with or without lets) is what Pd makes of it, a sub-patch named
//! `@hv_obj`, compiled with an `hv-obj-subpatch` warning per file; one holding no box (nothing, or comments only) is
//! refused there too. The refused probes are the
//! compliance suite's `tests/patches/hvrefused/phvir_*.pd` (also its `refused` rows), the sub-patch ones its
//! `tests/patches/hvlib/` rows; the one that loads in every mode, `phvir_log2.pd`, is in
//! `crates/pdlang-front/testdata/hvir/`.

use super::*;
use crate::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// The probe `name` in `dir` (relative to the repository root): its path (for the abstraction lookup) and text.
fn probe_in(dir: &str, name: &str) -> (String, String) {
    let p = format!("{}/../../{}/{}", env!("CARGO_MANIFEST_DIR"), dir, name);
    let t = std::fs::read_to_string(&p).expect("probe");
    (p, t)
}

/// The refused probe `name` of `tests/patches/hvrefused/`.
fn probe(name: &str) -> (String, String) {
    probe_in("tests/patches/hvrefused", name)
}

/// The probe `phvir_log2.pd` of `crates/pdlang-front/testdata/hvir/`, which loads.
fn log2_probe() -> (String, String) {
    probe_in("crates/pdlang-front/testdata/hvir", "phvir_log2.pd")
}

/// The load of probe `name` in `mode`: its diagnostics when refused, else `None`.
fn refused(name: &str, mode: CompatMode) -> Option<Vec<String>> {
    let (p, t) = probe(name);
    match load_patch_file_mode(&p, &t, mode) {
        Ok(_) => None,
        Err(LoadError::Refused(ds)) => Some(ds.iter().map(ToString::to_string).collect()),
        Err(LoadError::Parse(e)) => panic!("{}: parse error {:?}", name, e),
    }
}

/// The one diagnostic every mode gives for probe `name`: at `file:line:col` (`file` the probe's or `in` when set), the
/// box `pd @hv_obj <box>`.
fn assert_refused(name: &str, in_file: Option<&str>, line_col: &str, boxt: &str) {
    assert_refused_in(&MODES, name, in_file, line_col, boxt);
}

/// [`assert_refused`] in the modes `modes` only.
fn assert_refused_in(
    modes: &[CompatMode],
    name: &str,
    in_file: Option<&str>,
    line_col: &str,
    boxt: &str,
) {
    let (p, _) = probe(name);
    let file = match in_file {
        Some(f) => p.replace(name, f),
        None => p,
    };
    for &m in modes {
        let why = if m == CompatMode::Hvcc {
            HV_IR_OBJECT_REFUSAL
        } else {
            PD_HV_IR_OBJECT_REFUSAL
        };
        let want = format!(
            "{}:{}: error: `pd @hv_obj {}`: {}",
            file, line_col, boxt, why
        );
        assert_eq!(refused(name, m), Some(vec![want]), "{:?}", m);
    }
}

#[test]
fn a_signal_ir_box_is_refused_at_the_box() {
    assert_refused("phvir_sig.pd", None, "4:18", "__rpole~f");
}

#[test]
fn a_control_ir_box_is_refused_at_the_box() {
    assert_refused("phvir_ctl.pd", None, "4:18", "var");
}

#[test]
fn an_ir_box_with_arguments_is_named_with_them() {
    assert_refused("phvir_args.pd", None, "4:18", "table phvir_buf 1024");
}

#[test]
fn an_ir_box_in_a_sub_patch_is_refused_at_the_box() {
    assert_refused("phvir_nested.pd", None, "6:18", "__gt~f 0.5");
}

#[test]
fn the_first_box_in_file_order_is_the_error_and_a_box_inside_an_ir_box_is_not_one() {
    // hvcc mode: `random` is inside the `__delay` canvas (pd2hv ignores the contents), so the `__delay` box is the
    // first box. The pd modes: `random`'s canvas is a box of `__delay`'s, which is then Pd's sub-patch, so the empty
    // `random` box is a box of the patch, and the first.
    assert_refused_in(&[CompatMode::Hvcc], "phvir_two.pd", None, "6:18", "__delay");
    assert_refused_in(
        &[CompatMode::Libpd, CompatMode::Pdlang],
        "phvir_two.pd",
        None,
        "5:18",
        "random",
    );
}

#[test]
fn an_ir_box_in_an_abstraction_is_refused_in_the_abstraction_file() {
    assert_refused(
        "phvir_abs.pd",
        Some("phvir_absbox.pd"),
        "4:18",
        "__samphold~f",
    );
}

#[test]
fn log2_and_log10_still_collapse_and_load() {
    let (p, t) = log2_probe();
    let names: Vec<String> = parse_patch_file(&p, &t)
        .expect("parses")
        .nodes
        .iter()
        .map(|n| n.name.clone())
        .collect();
    assert_eq!(
        names,
        vec!["loadbang", "msg", "@hv_obj log2", "@hv_obj log10", "print"]
    );
    for m in MODES {
        let (q, _) = load_patch_file_mode(&p, &t, m).expect("loads");
        let names: Vec<&str> = q.nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"@hv_obj log2"), "{:?}: {:?}", m, names);
        assert!(names.contains(&"@hv_obj log10"), "{:?}: {:?}", m, names);
    }
}

#[test]
fn a_log2_box_with_arguments_is_read_as_before() {
    // not collapsed (pdparse's eligibility rule), and not refused as an IR box: its type is one pdlang models
    let (p, t) = log2_probe();
    let t = t.replace("pd @hv_obj log2;", "pd @hv_obj log2 3;");
    let f = PdFile::parse(&p, &t);
    assert!(hv_ir_box(&f).is_none());
    assert_eq!(
        load_patch_file_info(&p, &t).map(|(q, _)| q),
        parse_patch_file(&p, &t).map_err(LoadError::Parse)
    );
}

/// The suite probe `name` of `tests/patches/hvlib/` (a `pd @hv_obj` box whose canvas holds boxes, or none).
fn hvlib(name: &str) -> (String, String) {
    probe_in("tests/patches/hvlib", name)
}

/// The pd modes' load of hvlib probe `name`: its node names and its `hv-obj-subpatch` warnings' texts.
fn pd_load(name: &str, m: CompatMode) -> (Vec<String>, Vec<String>) {
    let (p, t) = hvlib(name);
    let (q, info) =
        load_patch_file_mode(&p, &t, m).unwrap_or_else(|e| panic!("{} {:?}: {:?}", name, m, e));
    let warns = info
        .warnings
        .iter()
        .filter(|w| w.name == crate::diag::HV_OBJ_SUBPATCH)
        .map(|w| w.text.clone())
        .collect();
    (q.nodes.iter().map(|n| n.name.clone()).collect(), warns)
}

/// The refusal of hvlib probe `name` in mode `m`, its diagnostics one a line.
fn hvlib_refusal(name: &str, m: CompatMode) -> String {
    let (p, t) = hvlib(name);
    match load_patch_file_mode(&p, &t, m) {
        Err(LoadError::Refused(ds)) => ds
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        other => panic!("{} {:?}: {:?}", name, m, other.map(|(q, _)| q.nodes.len())),
    }
}

/// The box text and position of the one warning of `file` at `line_col`.
fn warning_text(file: &str, line_col: &str, boxt: &str) -> String {
    format!(
        "{}:{}: `{}`: {}",
        file, line_col, boxt, HV_OBJ_SUBPATCH_TEXT
    )
}

#[test]
fn a_signal_box_with_lets_is_pds_sub_patch_in_the_pd_modes_and_refused_in_hvcc_mode() {
    let (p, _) = hvlib("hvl_mand.pd");
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (nodes, warns) = pd_load("hvl_mand.pd", m);
        assert!(nodes.iter().any(|n| n == "*~"), "{:?}: {:?}", m, nodes);
        assert!(!nodes.iter().any(|n| n.contains("@hv_obj")), "{:?}", nodes);
        assert_eq!(
            warns,
            vec![warning_text(&p, "12:18", "pd @hv_obj __and~f")],
            "{:?}",
            m
        );
    }
    assert_eq!(
        hvlib_refusal("hvl_mand.pd", CompatMode::Hvcc),
        format!(
            "{}:12:18: error: `pd @hv_obj __and~f`: {}",
            p, HV_IR_OBJECT_REFUSAL
        )
    );
}

#[test]
fn a_control_box_with_lets_is_pds_sub_patch_in_the_pd_modes_and_refused_in_hvcc_mode() {
    let (p, _) = hvlib("hvl_mctl.pd");
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (nodes, warns) = pd_load("hvl_mctl.pd", m);
        assert!(nodes.iter().any(|n| n == "+"), "{:?}: {:?}", m, nodes);
        assert_eq!(
            warns,
            vec![warning_text(&p, "10:18", "pd @hv_obj __add 2")],
            "{:?}",
            m
        );
    }
    assert!(hvlib_refusal("hvl_mctl.pd", CompatMode::Hvcc).contains(HV_IR_OBJECT_REFUSAL));
}

#[test]
fn a_box_with_lets_in_an_abstraction_warns_once_in_its_file_however_many_instances() {
    let (p, _) = hvlib("hvl_mabs.pd");
    let abs = p.replace("hvl_mabs.pd", "hvl_mabs_or~.pd");
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (nodes, warns) = pd_load("hvl_mabs.pd", m);
        assert_eq!(
            nodes.iter().filter(|n| *n == "+~").count(),
            2,
            "{:?}: {:?}",
            m,
            nodes
        );
        assert_eq!(
            warns,
            vec![warning_text(&abs, "12:18", "pd @hv_obj __or~f")],
            "{:?}",
            m
        );
    }
    assert_eq!(
        hvlib_refusal("hvl_mabs.pd", CompatMode::Hvcc)
            .lines()
            .next(),
        Some(
            format!(
                "{}:12:18: error: `pd @hv_obj __or~f`: {}",
                abs, HV_IR_OBJECT_REFUSAL
            )
            .as_str()
        )
    );
}

#[test]
fn heavylibs_abstractions_load_in_the_pd_modes_one_warning_per_file() {
    let (p, _) = hvlib("hvl_gt.pd");
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (_, warns) = pd_load("hvl_gt.pd", m);
        let files: Vec<&str> = warns
            .iter()
            .map(|w| w.split(':').next().unwrap().rsplit('/').next().unwrap())
            .collect();
        assert_eq!(
            files,
            vec!["hv.gt~.pd", "hv.gte~.pd", "hv.lte~.pd"],
            "{:?}",
            m
        );
        // the first box of hv.gt~.pd, with the count of the others
        assert!(
            warns[0].starts_with(&format!(
                "{}:10:19: `pd @hv_obj __and~f`: ",
                p.replace("hvl_gt.pd", "hv.gt~.pd")
            )),
            "{}",
            warns[0]
        );
        assert!(warns[0].ends_with("(and 1 more such box(es) of this file)"));
    }
}

#[test]
fn an_empty_box_is_refused_in_every_mode() {
    let (p, _) = hvlib("hvl_empty.pd");
    for m in MODES {
        let why = if m == CompatMode::Hvcc {
            HV_IR_OBJECT_REFUSAL
        } else {
            PD_HV_IR_OBJECT_REFUSAL
        };
        assert_eq!(
            hvlib_refusal("hvl_empty.pd", m),
            format!("{}:4:18: error: `pd @hv_obj __and~f`: {}", p, why),
            "{:?}",
            m
        );
    }
}

#[test]
fn the_canvas_kind_follows_the_reading_and_the_boxes() {
    let t = "#N canvas 0 0 1 1 10;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X obj 0 0 inlet~;\n#X restore 0 0 pd @hv_obj __and~f;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X obj 0 0 osc~;\n#X restore 0 0 pd @hv_obj __gt~f;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X text 0 0 a comment;\n#X coords 0 0 1 1 1 1 0;\n\
             #X restore 0 0 pd @hv_obj __add;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X msg 0 0 1;\n#X restore 0 0 pd @hv_obj __mul;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X floatatom 0 0 5 0 0 0 - - - 0;\n#X restore 0 0 pd @hv_obj __sub;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#N canvas 0 0 1 1 foo 0;\n#X restore 0 0 pd foo;\n\
             #X restore 0 0 pd @hv_obj __delay;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X obj 0 0 outlet;\n#X restore 0 0 pd @hv_obj log2;\n";
    let kinds = |f: PdFile| -> Vec<String> {
        f.canvases[1..]
            .iter()
            .map(|c| match &c.kind {
                CanvasKind::Subpatch { name } => format!("pd {}", name.as_deref().unwrap_or("")),
                CanvasKind::HvObj { ty, .. } => format!("hv {}", ty.as_deref().unwrap_or("")),
                k => format!("{:?}", k),
            })
            .collect()
    };
    // Pd's reading: a canvas holding a box (a let, an `osc~` only, a message, an atom box, a nested canvas) is a
    // sub-patch; one holding a comment and `#X coords` only, and `log2`, stay IR boxes. hvcc's: every one an IR box.
    assert_eq!(
        kinds(PdFile::parse("t.pd", t)),
        vec![
            "pd @hv_obj",
            "pd @hv_obj",
            "hv __add",
            "pd @hv_obj",
            "pd @hv_obj",
            "pd @hv_obj",
            "pd foo",
            "hv log2"
        ]
    );
    assert_eq!(
        kinds(PdFile::parse_hvcc("t.pd", t)),
        vec![
            "hv __and~f",
            "hv __gt~f",
            "hv __add",
            "hv __mul",
            "hv __sub",
            "hv __delay",
            "pd foo",
            "hv log2"
        ]
    );
}

#[test]
fn a_box_holding_boxes_but_no_let_is_pds_sub_patch_in_the_pd_modes_and_refused_in_hvcc_mode() {
    for (name, line_col, boxt, node) in [
        ("hvl_nolet.pd", "7:18", "pd @hv_obj __print", "print"),
        ("hvl_ndsp.pd", "10:18", "pd @hv_obj __rpole~f", "osc~"),
    ] {
        let (p, _) = hvlib(name);
        for m in [CompatMode::Libpd, CompatMode::Pdlang] {
            let (nodes, warns) = pd_load(name, m);
            assert!(
                nodes.iter().any(|n| n == node),
                "{} {:?}: {:?}",
                name,
                m,
                nodes
            );
            assert!(!nodes.iter().any(|n| n.contains("@hv_obj")), "{:?}", nodes);
            assert_eq!(
                warns,
                vec![warning_text(&p, line_col, boxt)],
                "{} {:?}",
                name,
                m
            );
        }
        assert_eq!(
            hvlib_refusal(name, CompatMode::Hvcc),
            format!(
                "{}:{}: error: `{}`: {}",
                p, line_col, boxt, HV_IR_OBJECT_REFUSAL
            )
        );
    }
}

#[test]
fn a_box_holding_a_comment_only_is_refused_in_every_mode() {
    let (p, _) = hvlib("hvl_ncomment.pd");
    for m in MODES {
        let why = if m == CompatMode::Hvcc {
            HV_IR_OBJECT_REFUSAL
        } else {
            PD_HV_IR_OBJECT_REFUSAL
        };
        assert_eq!(
            hvlib_refusal("hvl_ncomment.pd", m),
            format!("{}:5:18: error: `pd @hv_obj __add`: {}", p, why),
            "{:?}",
            m
        );
    }
}

#[test]
fn an_empty_box_inside_a_box_with_lets_is_refused_in_the_pd_modes() {
    // Pd's reading makes the outer box a sub-patch, so the inner one is a box of the patch, and it holds no box
    let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X obj 0 0 inlet~;\n\
             #N canvas 0 0 1 1 @hv_obj 0;\n#X restore 0 0 pd @hv_obj __delay;\n\
             #X obj 0 0 outlet~;\n#X connect 0 0 2 0;\n#X restore 0 0 pd @hv_obj __and~f;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        match load_patch_file_mode("t.pd", t, m) {
            Err(LoadError::Refused(ds)) => assert_eq!(
                ds.iter().map(ToString::to_string).collect::<Vec<_>>(),
                vec![format!(
                    "t.pd:6:16: error: `pd @hv_obj __delay`: {}",
                    PD_HV_IR_OBJECT_REFUSAL
                )],
                "{:?}",
                m
            ),
            other => panic!("{:?}: {:?}", m, other.map(|(q, _)| q.nodes.len())),
        }
    }
    // hvcc mode: the outer box is the IR box, its contents are not boxes of the patch
    let f = PdFile::parse_hvcc("t.pd", t);
    assert!(hv_ir_box(&f)
        .unwrap()
        .to_string()
        .contains("`pd @hv_obj __and~f`"));
}

#[test]
fn a_typed_hv_obj_object_is_not_an_ir_box() {
    // `#X obj x y @hv_obj log2` is the class `@hv_obj`, not a `pd @hv_obj` canvas
    let f = PdFile::parse(
        "t.pd",
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 @hv_obj __rpole~f;\n",
    );
    assert!(hv_ir_box(&f).is_none());
}
