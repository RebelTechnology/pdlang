//! `cyclone/<class>` in libpd / pdlang mode: a box spelled with the library prefix is the class `<class>` when that is a
//! lowered C external (a built-in descriptor or one loaded with `--ext-path`); any other `cyclone/<x>` keeps the name
//! as written, and hvcc mode renames nothing (its `cyclone/` names are hvcc's own `libs/cyclone` abstractions).
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;
use crate::pdtree::PdFile;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn text(body: &str) -> String {
    format!("{}{}", H, body)
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text(body)).expect("parses");
    p.compat = mode;
    p
}

/// `loadbang -> [<class> 1 2] -> print P`.
fn one_box(class: &str) -> String {
    format!(
        "#X obj 10 10 loadbang;\n#X obj 10 40 {} 1 2;\n#X obj 10 70 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        class
    )
}

/// The fixture descriptors' directory: classes loaded as with `--ext-path`, under `pfx` names no other test uses.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../harness/testdata/extpath/fixtures"
);

/// The fixtures the tests load: a signal unit, a mixed unit with a clock, control classes.
const LOADED: [&str; 4] = ["pfxdelta~", "pfxpeakamp~", "pfxacos", "pfxscale"];

/// The lowered classes: the built-in ones and the loaded fixtures (registered here for the whole process).
fn lowered_names() -> Vec<&'static str> {
    ExtClass::load_ext_path(&[FIXTURES.to_string()], &LOADED).expect("the fixtures load");
    let mut v: Vec<&'static str> = ["bob~", "choice", "lrshift~"].to_vec();
    v.extend(LOADED);
    for c in &v {
        assert!(is_lowered_external(c), "{}", c);
    }
    v
}

fn names(p: &Patch) -> Vec<String> {
    p.nodes.iter().map(|n| n.name.clone()).collect()
}

#[test]
fn every_lowered_name_with_the_prefix_lowers_to_the_plain_patch() {
    for mode in PD_MODES {
        for class in lowered_names() {
            let prefixed = else_knob_as_knob(&pt(&one_box(&format!("cyclone/{}", class)), mode));
            let plain = else_knob_as_knob(&pt(&one_box(class), mode));
            assert_eq!(names(&prefixed), names(&plain), "{} in {:?}", class, mode);
            assert_eq!(prefixed.nodes[1].name, class, "{} in {:?}", class, mode);
            // The creation arguments and the connections are the plain patch's.
            assert_eq!(prefixed, plain, "{} in {:?}", class, mode);
        }
    }
}

/// No `cyclone/<lowered class>` is also a name of hvcc's `libs/cyclone`: the front end knows none of them, so the
/// driver reports each as an unknown class, and the renaming never shadows an abstraction of hvcc.
#[test]
fn no_lowered_class_with_the_prefix_is_a_class_hvcc_knows() {
    for class in lowered_names() {
        let name = format!("cyclone/{}", class);
        let f = PdFile::parse("t.pd", &text(&one_box(&name)));
        let unknown: Vec<String> = crate::pdtree::unknown_classes(&f, &[])
            .into_iter()
            .map(|u| u.class)
            .collect();
        assert!(unknown.contains(&name), "{} is known: {:?}", name, unknown);
    }
}

#[test]
fn other_prefixed_names_keep_the_name_as_written() {
    // `cyclone/zl`, `cyclone/flush` and `cyclone/cosh` have no descriptor (built in or loaded); `cyclone/sinx~` and
    // `cyclone/lessthan~` are hvcc's `libs/cyclone` abstractions, and so is `cosh~`.
    for class in [
        "cyclone/zl",
        "cyclone/flush",
        "cyclone/sinx~",
        "cyclone/lessthan~",
        "cyclone/cosh~",
        "cyclone/cosh",
        "cyclone/",
        "cyclone/cyclone/cosh",
        "else/cosh",
    ] {
        for mode in MODES {
            let p = pt(&one_box(class), mode);
            assert_eq!(else_knob_as_knob(&p).nodes[1].name, class, "{:?}", mode);
            assert_eq!(cyclone_prefixed_external(class), None, "{}", class);
        }
    }
}

#[test]
fn the_prefix_is_not_removed_in_hvcc_mode() {
    for class in lowered_names() {
        let p = pt(&one_box(&format!("cyclone/{}", class)), CompatMode::Hvcc);
        assert_eq!(else_knob_as_knob(&p), p, "{}", class);
    }
}

/// A patch whose only external box is `cyclone/<class>`: the driver loads the descriptor by the name the box is
/// spelled with, which finds `<class>.desc`, and the box is then renamed and lowered. The class (Pd's `loop~` under a
/// name no other test uses) is written to a directory of its own.
#[test]
fn a_patch_with_only_a_prefixed_box_loads_the_plain_class_and_renames_the_box() {
    let loop_desc = include_str!("../../../../harness/testdata/extpath/descriptors/loop~.desc");
    let d = std::env::temp_dir().join(format!("pdlang_desugar_prefix_{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    std::fs::write(
        d.join("pdesugcyc~.desc"),
        loop_desc.replace("class              loop~", "class              pdesugcyc~"),
    )
    .expect("write");
    let body = "#X obj 10 10 osc~ 3;\n#X obj 10 40 cyclone/pdesugcyc~;\n#X obj 10 70 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let names: Vec<String> = pt(body, CompatMode::Pdlang)
        .nodes
        .iter()
        .map(|n| n.name.clone())
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &refs).expect("loads");
    assert!(is_lowered_external("pdesugcyc~"));
    for mode in PD_MODES {
        let p = else_knob_as_knob(&pt(body, mode));
        assert_eq!(p.nodes[1].name, "pdesugcyc~", "{:?}", mode);
        check_lowered_classes(&p).expect("the renamed box is a lowered class");
    }
    let hv = pt(body, CompatMode::Hvcc);
    assert_eq!(else_knob_as_knob(&hv).nodes[1].name, "cyclone/pdesugcyc~");
}

#[test]
fn a_prefixed_box_in_a_sub_patch_is_renamed() {
    let sub = |class: &str| {
        format!(
            "#N canvas 0 0 300 200 sub 0;\n#X obj 10 10 inlet;\n#X obj 10 40 {} 1;\n#X obj 10 70 outlet;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 10 pd sub;\n",
            class
        )
    };
    lowered_names();
    for mode in PD_MODES {
        let prefixed = else_knob_as_knob(&pt(&sub("cyclone/pfxacos"), mode));
        let plain = else_knob_as_knob(&pt(&sub("pfxacos"), mode));
        assert!(
            names(&plain).iter().any(|n| n == "pfxacos"),
            "{:?}",
            names(&plain)
        );
        assert_eq!(names(&prefixed), names(&plain), "{:?}", mode);
        assert_eq!(prefixed, plain, "{:?}", mode);
    }
    let hv = pt(&sub("cyclone/pfxacos"), CompatMode::Hvcc);
    assert!(names(&else_knob_as_knob(&hv))
        .iter()
        .any(|n| n == "cyclone/pfxacos"));
}

/// A patch holding a bare `atanh~` and `cyclone/atanh~` with an `--ext-path` descriptor of `atanh~`: the bare box is
/// the external, the prefixed one keeps its name and so cyclone's kernel (no other test of this binary names
/// `atanh~`; the loaded registry is the process's).
#[test]
fn a_prefixed_cyclone_signal_class_is_not_renamed_to_a_loaded_external() {
    let loop_desc = include_str!("../../../../harness/testdata/extpath/descriptors/loop~.desc");
    let d = std::env::temp_dir().join(format!("pdlang_desugar_both_{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    std::fs::write(
        d.join("atanh~.desc"),
        loop_desc.replace("class              loop~", "class              atanh~"),
    )
    .expect("write");
    let body = "#X obj 10 10 osc~ 3;\n#X obj 10 40 atanh~;\n#X obj 80 40 cyclone/atanh~;\n#X obj 10 70 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n";
    let names_of: Vec<String> = names(&pt(body, CompatMode::Pdlang));
    let refs: Vec<&str> = names_of.iter().map(String::as_str).collect();
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &refs).expect("loads");
    assert!(is_lowered_external("atanh~"));
    assert!(crate::cyclone_classes::is_ext_path_class("atanh~"));
    assert_eq!(cyclone_prefixed_external("cyclone/atanh~"), None);
    for mode in PD_MODES {
        let p = else_knob_as_knob(&pt(body, mode));
        assert_eq!(p.nodes[1].name, "atanh~", "{:?}", mode);
        assert_eq!(p.nodes[2].name, "cyclone/atanh~", "{:?}", mode);
        assert!(crate::cyclone_classes::is_cyclone_unop(&p.nodes[2].name));
    }
    let _ = std::fs::remove_dir_all(&d);
}
