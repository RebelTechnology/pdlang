//! A `pd @hv_obj <type>` box of a type pdlang does not collapse (`log2` / `log10`) is an object of hvcc's internal IR, a
//! non-goal: the loader refuses it at the box, in every mode, before any later check sees the patch ([`hv_ir_box`]).
//! The refused probes are the compliance suite's `tests/patches/hvrefused/phvir_*.pd` (also its `refused` rows); the
//! one that loads, `phvir_log2.pd`, is in `crates/pdlang-front/testdata/hvir/`.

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
    let (p, _) = probe(name);
    let file = match in_file {
        Some(f) => p.replace(name, f),
        None => p,
    };
    for m in MODES {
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
    // `random` is inside the `__delay` canvas (pd2hv ignores the contents): the `__delay` box is the first box.
    assert_refused("phvir_two.pd", None, "6:18", "__delay");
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

#[test]
fn a_typed_hv_obj_object_is_not_an_ir_box() {
    // `#X obj x y @hv_obj log2` is the class `@hv_obj`, not a `pd @hv_obj` canvas
    let f = PdFile::parse(
        "t.pd",
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 @hv_obj __rpole~f;\n",
    );
    assert!(hv_ir_box(&f).is_none());
}
