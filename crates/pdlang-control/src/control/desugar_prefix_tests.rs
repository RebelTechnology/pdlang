//! `cyclone/<class>` in libpd / pdlang mode: a box spelled with the library prefix is the class `<class>` when that is a
//! lowered C external ([`PD_LOWERED_EXTERNALS`], [`PD_LOWERED_CONTROL_EXTERNALS`]); any other `cyclone/<x>` keeps the name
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

fn lowered_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = PD_LOWERED_EXTERNALS.to_vec();
    v.extend(PD_LOWERED_CONTROL_EXTERNALS);
    v.sort_unstable();
    v.dedup();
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
    // `cyclone/zl` and `cyclone/flush` are not lowered; `cyclone/sinx~` and `cyclone/lessthan~` are hvcc's `libs/cyclone`
    // abstractions; `cosh~` is a hvcc library name whose control form `cosh` is the lowered one.
    for class in [
        "cyclone/zl",
        "cyclone/flush",
        "cyclone/sinx~",
        "cyclone/lessthan~",
        "cyclone/cosh~",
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

#[test]
fn a_prefixed_box_in_a_sub_patch_is_renamed() {
    let sub = |class: &str| {
        format!(
            "#N canvas 0 0 300 200 sub 0;\n#X obj 10 10 inlet;\n#X obj 10 40 {} 1;\n#X obj 10 70 outlet;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 10 pd sub;\n",
            class
        )
    };
    for mode in PD_MODES {
        let prefixed = else_knob_as_knob(&pt(&sub("cyclone/cosh"), mode));
        let plain = else_knob_as_knob(&pt(&sub("cosh"), mode));
        assert!(
            names(&plain).iter().any(|n| n == "cosh"),
            "{:?}",
            names(&plain)
        );
        assert_eq!(names(&prefixed), names(&plain), "{:?}", mode);
        assert_eq!(prefixed, plain, "{:?}", mode);
    }
    let hv = pt(&sub("cyclone/cosh"), CompatMode::Hvcc);
    assert!(names(&else_knob_as_knob(&hv))
        .iter()
        .any(|n| n == "cyclone/cosh"));
}
