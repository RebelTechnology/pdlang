//! The descriptor path (`--ext-path`, [`ExtClass::load_ext_path`]) and the kinds the lowering derives from a
//! descriptor's lets ([`ExtClass::kind`]). The loaded registry is the process's, so every test loads classes under
//! names no other test uses (`p287...~`), or a built-in class's descriptor changed only in its `library` line, which
//! nothing in this crate's lowering reads.

use super::*;
use crate::control::{
    check_lowered_classes, is_lowered_external, PD_LOWERED_CONTROL_EXTERNALS, PD_LOWERED_EXTERNALS,
    PD_LOWERED_MIXED_EXTERNALS,
};
use crate::pdparse::CompatMode;

/// The descriptor `harness/ext_descgen.py` writes for Pd's `extra/loop~/loop~.c`.
const LOOP_DESC: &str =
    include_str!("../../../../harness/testdata/extpath-cycle287/descriptors/loop~.desc");

/// A fresh directory under the system's temp dir, holding `files` (name, text).
fn dir_with(tag: &str, files: &[(&str, &str)]) -> String {
    let d = std::env::temp_dir().join(format!("pdlang_extpath_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("temp dir");
    for (name, text) in files {
        std::fs::write(d.join(name), text).expect("write");
    }
    d.to_string_lossy().to_string()
}

/// `loop~`'s descriptor under another class name.
fn loop_as(name: &str) -> String {
    LOOP_DESC.replace(
        "class              loop~",
        &format!("class              {}", name),
    )
}

#[test]
fn the_built_in_classes_are_the_three_of_pds_extra_directory() {
    let names: Vec<&str> = table().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["bob~", "choice", "lrshift~"]);
    assert_eq!(table().len(), DESCRIPTORS.len());
    for c in table() {
        assert!(c.kind().is_ok(), "{}", c.name);
        assert!(is_lowered_external(&c.name), "{}", c.name);
    }
}

/// The harness-facing lists of `classes.rs` are the kinds derived over the descriptors of `externals/descriptors/`,
/// parsed from the repository at test time and not registered. The lists and this test leave the core together with
/// the cyclone descriptors.
#[test]
fn the_derived_kinds_of_the_repositorys_descriptors_are_the_three_lists() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../externals/descriptors");
    let mut parsed = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {}", dir.display(), e)) {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) == Some("desc") {
            let text = std::fs::read_to_string(&p).unwrap();
            parsed
                .push(parse_descriptor(&text).unwrap_or_else(|e| panic!("{}: {}", p.display(), e)));
        }
    }
    // a lowered class is in one of the lists; a descriptor of a class the lowering does not build (one that sends
    // from `perform`, or a mixed one with a signal outlet and a clock) is in none
    let listed =
        |n: &str| PD_LOWERED_EXTERNALS.contains(&n) || PD_LOWERED_CONTROL_EXTERNALS.contains(&n);
    let mut units = Vec::new();
    let mut controls = Vec::new();
    let mut mixed = Vec::new();
    for c in parsed.iter().filter(|c| listed(&c.name)) {
        match c.kind() {
            Ok(ExtKind::Unit) => units.push(c.name.as_str()),
            Ok(ExtKind::Mixed) => {
                units.push(c.name.as_str());
                mixed.push(c.name.as_str());
            }
            Ok(ExtKind::Control) => controls.push(c.name.as_str()),
            Err(e) => panic!("a built-in class the lowering cannot build: {}", e),
        }
    }
    fn sorted<'a>(v: &[&'a str]) -> Vec<&'a str> {
        let mut v = v.to_vec();
        v.sort_unstable();
        v
    }
    assert_eq!(sorted(&units), sorted(&PD_LOWERED_EXTERNALS));
    assert_eq!(sorted(&controls), sorted(&PD_LOWERED_CONTROL_EXTERNALS));
    assert_eq!(sorted(&mixed), sorted(&PD_LOWERED_MIXED_EXTERNALS));
}

#[test]
fn kinds_follow_the_lets_clock_and_perform() {
    let base = parse_descriptor(LOOP_DESC).expect("loop~ validates");
    assert_eq!(base.kind(), Ok(ExtKind::Unit));
    // every outlet a message: mixed
    let msg_out = parse_descriptor(
        &LOOP_DESC.replace("outlets            s s", "outlets            c:float"),
    )
    .expect("validates");
    assert_eq!(msg_out.kind(), Ok(ExtKind::Mixed));
    // a message outlet beside a signal one stays a unit (`mstosamps~`)
    let both_out = parse_descriptor(
        &LOOP_DESC.replace("outlets            s s", "outlets            s c:float"),
    )
    .expect("validates");
    assert_eq!(both_out.kind(), Ok(ExtKind::Unit));
    // no signal let: control
    let ctl = parse_descriptor(
        &LOOP_DESC
            .replace("inlets             s s", "inlets             c")
            .replace("outlets            s s", "outlets            c:float"),
    )
    .expect("validates");
    assert_eq!(ctl.kind(), Ok(ExtKind::Control));
    // a clock and a signal outlet: not lowered
    let clocked =
        parse_descriptor(&LOOP_DESC.replace("clocks             0", "clocks             1"))
            .expect("validates");
    assert!(clocked
        .kind()
        .unwrap_err()
        .contains("has a clock and a signal outlet"));
    // sends from perform: not lowered
    let emits =
        parse_descriptor(&LOOP_DESC.replace("emits_from_perform no", "emits_from_perform yes"))
            .expect("validates");
    assert!(emits
        .kind()
        .unwrap_err()
        .contains("sends a message from its perform routine"));
}

#[test]
fn a_loaded_descriptor_is_a_lowered_unit_class() {
    let d = dir_with("lowers", &[("p287lowers~.desc", &loop_as("p287lowers~"))]);
    assert!(ext_class("p287lowers~").is_none());
    let w =
        ExtClass::load_ext_path(std::slice::from_ref(&d), &["p287lowers~", "osc~"]).expect("loads");
    assert!(w.is_empty(), "{:?}", w);
    let c = ext_class("p287lowers~").expect("registered");
    assert_eq!(c.setup, "loop_tilde_setup");
    assert!(!c.is_built_in());
    assert!(c.is_unit() && !c.is_mixed() && !c.is_control());
    assert!(is_lowered_external("p287lowers~"));
    assert!(ext_class_names().contains(&"p287lowers~"));
    // the class check of libpd / pdlang mode admits the box; hvcc mode still refuses it
    let body = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#X obj 10 40 p287lowers~;\n\
                #X obj 10 70 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = crate::pdtree::parse_patch_file("t.pd", body).expect("parses");
        p.compat = mode;
        check_lowered_classes(&p).expect("a loaded unit class is lowered");
        let boxes = super::super::ext_boxes(&p).expect("an instance");
        assert_eq!(boxes.len(), 1);
    }
    let mut p = crate::pdtree::parse_patch_file("t.pd", body).expect("parses");
    p.compat = CompatMode::Hvcc;
    let e = check_lowered_classes(&p).expect_err("hvcc mode has no externals");
    assert!(e.contains("p287lowers~"), "{}", e);
    assert!(super::super::ext_boxes(&p).expect("none").is_empty());
}

#[test]
fn the_first_dir_in_order_wins() {
    let a = dir_with("order_a", &[("p287order~.desc", &loop_as("p287order~"))]);
    let other = loop_as("p287order~").replace("size               80", "size               96");
    let b = dir_with("order_b", &[("p287order~.desc", &other)]);
    ExtClass::load_ext_path(&[a, b], &["p287order~"]).expect("loads");
    assert_eq!(ext_class("p287order~").expect("registered").size, 80);
}

#[test]
fn a_dir_that_does_not_exist_is_an_error() {
    let missing = std::env::temp_dir().join("pdlang_extpath_no_such_dir_p287");
    let m = missing.to_string_lossy().to_string();
    let e = ExtClass::load_ext_path(std::slice::from_ref(&m), &["osc~"]).expect_err("refused");
    assert_eq!(
        e,
        format!(
            "the --ext-path directory '{}' does not exist or is not a directory",
            m
        )
    );
}

#[test]
fn a_descriptor_that_fails_validation_names_the_file_the_class_and_the_key() {
    let bad = loop_as("p287bad~").replace("size               80", "size               0");
    let d = dir_with("invalid", &[("p287bad~.desc", &bad)]);
    let e = ExtClass::load_ext_path(std::slice::from_ref(&d), &["p287bad~"]).expect_err("refused");
    let file = std::path::Path::new(&d).join("p287bad~.desc");
    assert_eq!(
        e,
        format!(
            "{}: descriptor of `p287bad~`: key `size`: is 0",
            file.display()
        )
    );
    assert!(ext_class("p287bad~").is_none());
    // a file named for another class
    let d = dir_with("misnamed", &[("p287named~.desc", &loop_as("p287other~"))]);
    let e =
        ExtClass::load_ext_path(std::slice::from_ref(&d), &["p287named~"]).expect_err("refused");
    assert!(
        e.contains("key `class`: the file is named for the class `p287named~`"),
        "{}",
        e
    );
    // a class the lowering cannot build
    let clocked = loop_as("p287clock~").replace("clocks             0", "clocks             2");
    let d = dir_with("clocked", &[("p287clock~.desc", &clocked)]);
    let e =
        ExtClass::load_ext_path(std::slice::from_ref(&d), &["p287clock~"]).expect_err("refused");
    assert!(
        e.contains("p287clock~.desc: the C external `p287clock~` has a clock"),
        "{}",
        e
    );
}

/// A box `cyclone/<class>` is searched for as `<class>`: the desugar renames the box once the class is known. Any other
/// prefix is a path and is not searched for.
#[test]
fn a_cyclone_prefixed_name_loads_the_descriptor_of_the_plain_class() {
    let d = dir_with(
        "cyc",
        &[
            ("p287cyc~.desc", &loop_as("p287cyc~")),
            ("p287x~.desc", &loop_as("p287x~")),
        ],
    );
    let w = ExtClass::load_ext_path(
        std::slice::from_ref(&d),
        &["cyclone/p287cyc~", "a/p287x~", "else/p287x~"],
    )
    .expect("loads");
    assert!(w.is_empty(), "{:?}", w);
    let c = ext_class("p287cyc~").expect("registered as the plain class");
    assert_eq!(c.name, "p287cyc~");
    assert!(ext_class("cyclone/p287cyc~").is_none());
    assert!(ext_class("p287x~").is_none());
    assert!(!is_lowered_external("p287x~"));
}

#[test]
fn a_class_with_no_descriptor_in_the_path_is_not_loaded() {
    let d = dir_with("absent", &[]);
    let w = ExtClass::load_ext_path(
        std::slice::from_ref(&d),
        &["p287absent~", "../p287absent~", ".hidden"],
    )
    .expect("nothing to load");
    assert!(w.is_empty());
    assert!(ext_class("p287absent~").is_none());
    assert!(!is_lowered_external("p287absent~"));
}

/// `lrshift~`'s descriptor changed in its `library` line only, which no other test of this crate reads: the registry
/// is the process's, so the override stays for every later lookup of the class.
#[test]
fn a_loaded_built_in_class_warns_and_wins() {
    let i = table()
        .iter()
        .position(|c| c.name == "lrshift~")
        .expect("built in");
    let text = DESCRIPTORS[i];
    let lib = text
        .lines()
        .find(|l| l.starts_with("library"))
        .expect("a library line");
    let mine = text.replace(lib, "library            p287 own build of lrshift~.c");
    let d = dir_with("builtin", &[("lrshift~.desc", &mine)]);
    let w = ExtClass::load_ext_path(std::slice::from_ref(&d), &["lrshift~"]).expect("loads");
    let file = std::path::Path::new(&d).join("lrshift~.desc");
    assert_eq!(w[0].name, "ext-descriptor-override");
    assert_eq!(
        w.iter().map(|w| w.line()).collect::<Vec<_>>(),
        vec![format!(
            "pdlang: warning: the descriptor '{}' replaces the built-in descriptor of the class 'lrshift~' \
             (externals/descriptors/lrshift~.desc)",
            file.display()
        )]
    );
    let c = ext_class("lrshift~").expect("found");
    assert_eq!(c.library, "p287 own build of lrshift~.c");
    assert!(!c.is_built_in());
    assert!(c.is_unit() && !c.is_mixed());
    // the names keep their built-in order: one entry for the class
    assert_eq!(
        ext_class_names()
            .iter()
            .filter(|n| **n == "lrshift~")
            .count(),
        1
    );
}

/// A directory holding a copy of a built-in descriptor (`--ext-path=externals/descriptors`) loads nothing: no warning,
/// and the class stays the built-in one.
#[test]
fn a_loaded_copy_of_a_built_in_descriptor_leaves_the_class_built_in() {
    let i = table()
        .iter()
        .position(|c| c.name == "bob~")
        .expect("built in");
    let d = dir_with("identical", &[("bob~.desc", DESCRIPTORS[i])]);
    let w = ExtClass::load_ext_path(std::slice::from_ref(&d), &["bob~"]).expect("loads");
    assert!(w.is_empty(), "{:?}", w);
    let c = ext_class("bob~").expect("found");
    assert!(c.is_built_in());
    assert!(std::ptr::eq(c, &table()[i]));
    // the committed file itself, through the repository's directory, too
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../externals/descriptors")
        .to_string_lossy()
        .to_string();
    let w =
        ExtClass::load_ext_path(std::slice::from_ref(&repo), &["bob~", "choice"]).expect("loads");
    assert!(w.is_empty(), "{:?}", w);
    assert!(ext_class("bob~").unwrap().is_built_in());
    assert!(ext_class("choice").unwrap().is_built_in());
}
