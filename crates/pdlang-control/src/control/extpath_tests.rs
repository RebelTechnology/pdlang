//! The descriptor path (`--ext-path`, [`ExtClass::load_ext_path`]) and the kinds the lowering derives from a
//! descriptor's lets ([`ExtClass::kind`]). A load on a thread that started no compile ([`start_ext_registry`])
//! registers its classes for every such thread, so every test loads classes under
//! names no other test uses (`p287...~`), or a built-in class's descriptor changed only in its `library` line, which
//! nothing in this crate's lowering reads.

use super::*;
use crate::control::{check_lowered_classes, is_lowered_external};
use crate::pdparse::CompatMode;

/// The descriptor `tests/tools/ext_descgen.py` writes for Pd's `extra/loop~/loop~.c`, a built-in class: each test loads
/// it under another name.
const LOOP_DESC: &str = include_str!("../../../../externals/descriptors/loop~.desc");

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
fn the_built_in_classes_are_the_seven_of_pds_extra_directory() {
    let names: Vec<&str> = table().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["bob~", "bonk~", "choice", "fiddle~", "loop~", "lrshift~", "pique", "sigmund~"]
    );
    assert_eq!(table().len(), DESCRIPTORS.len());
    for c in table() {
        assert!(c.kind().is_ok(), "{}", c.name);
        assert!(is_lowered_external(&c.name), "{}", c.name);
    }
}

/// `externals/descriptors/` holds exactly the embedded descriptors, byte for byte, and each derives the kind the
/// class's lets give it: `bob~`, `loop~` and `lrshift~` units, `choice` a call target, `bonk~`, `fiddle~` and `sigmund~` mixed. The directory is read from the
/// repository at test time and not registered.
#[test]
fn the_repositorys_descriptors_are_the_embedded_ones_and_their_kinds() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../externals/descriptors");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {}", dir.display(), e))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("desc"))
        .collect();
    files.sort();
    let texts: Vec<String> = files
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert_eq!(texts, DESCRIPTORS.to_vec());
    let kinds: Vec<(String, ExtKind)> = texts
        .iter()
        .map(|t| {
            let c = parse_descriptor(t).unwrap();
            let k = c.kind().unwrap_or_else(|e| panic!("{}: {}", c.name, e));
            (c.name, k)
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("bob~".to_string(), ExtKind::Unit),
            ("bonk~".to_string(), ExtKind::Mixed),
            ("choice".to_string(), ExtKind::Control),
            ("fiddle~".to_string(), ExtKind::Mixed),
            ("loop~".to_string(), ExtKind::Unit),
            ("lrshift~".to_string(), ExtKind::Unit),
            ("pique".to_string(), ExtKind::Control),
            ("sigmund~".to_string(), ExtKind::Mixed),
        ]
    );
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
    // a clock and only signal outlets: a unit, its clock fired from the queue (`ffdelay~`)
    let clocked =
        parse_descriptor(&LOOP_DESC.replace("clocks             0", "clocks             1"))
            .expect("validates");
    assert_eq!(clocked.kind(), Ok(ExtKind::Unit));
    // a clock with only message outlets: mixed
    let clocked_msg = parse_descriptor(
        &LOOP_DESC
            .replace("clocks             0", "clocks             1")
            .replace("outlets            s s", "outlets            c:bang"),
    )
    .expect("validates");
    assert_eq!(clocked_msg.kind(), Ok(ExtKind::Mixed));
    // a clock, a signal outlet and a message outlet: a unit whose clock sends (`ramp~`)
    let clocked_both = parse_descriptor(
        &LOOP_DESC
            .replace("clocks             0", "clocks             1")
            .replace("outlets            s s", "outlets            s c:bang"),
    )
    .expect("validates");
    assert_eq!(clocked_both.kind(), Ok(ExtKind::Unit));
    assert!(clocked_both.sends_from_clock());
    assert!(!clocked_both.sends_from_perform());
    // neither a clock with only signal outlets nor one with only message outlets sends from a clock beside a signal
    assert!(!clocked.sends_from_clock());
    assert!(!clocked_msg.sends_from_clock());
    assert!(!both_out.sends_from_clock());
    // sends from perform: the kind its lets make it (here a unit with no message outlet)
    let emits =
        parse_descriptor(&LOOP_DESC.replace("emits_from_perform no", "emits_from_perform yes"))
            .expect("validates");
    assert_eq!(emits.kind(), Ok(ExtKind::Unit));
    assert!(!emits.sends_from_perform());
    // a clock and perform sends out of a message outlet beside a signal one (ELSE's `envgen~`): a unit, both
    let both = parse_descriptor(
        &LOOP_DESC
            .replace("clocks             0", "clocks             1")
            .replace("outlets            s s", "outlets            s c:float")
            .replace("emits_from_perform no", "emits_from_perform yes"),
    )
    .expect("validates");
    assert_eq!(both.kind(), Ok(ExtKind::Unit));
    assert!(both.sends_from_clock() && both.sends_from_perform());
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
    assert!(e.text().contains("p287lowers~"), "{}", e);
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
        e.text(),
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
        e.text(),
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
        e.text()
            .contains("key `class`: the file is named for the class `p287named~`"),
        "{}",
        e
    );
    // a unit with clocks, a signal outlet and a message outlet loads: its clocks send out of the message outlet
    let clocked = loop_as("p287clock~")
        .replace("clocks             0", "clocks             2")
        .replace("outlets            s s", "outlets            s c:bang");
    let d = dir_with("clocked", &[("p287clock~.desc", &clocked)]);
    ExtClass::load_ext_path(std::slice::from_ref(&d), &["p287clock~"]).expect("loads");
    let c = ext_class("p287clock~").expect("registered");
    assert!(c.is_unit() && !c.is_mixed() && c.sends_from_clock());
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

/// cyclone's `Clip~` descriptor (pdlang-cyclone `descriptors/Clip~.desc`), the one class whose name differs from a
/// vanilla class's (`clip~`) only in case.
const CYCLONE_CLIP_DESC: &str = "\
class              Clip~
setup              Clip_tilde_setup
library            cyclone 9bc7fd1  cyclone_objects/binaries/audio/clip.c  licence BSD-3
pd                 0.56-5 f009fd8d  extrt 1
creation           A_GIMME
inlets             s s s
outlets            s
methods            signal dsp(!)
size               64
heap_ctor          const 0
heap_msg           0
clocks             0
alloc_in_perform   no
emits_from_perform no
variadic           none
inlet_scalars      1=arg0:0 2=arg1:0
";

/// A descriptor is found by its exact file name, compared with the directory's entry names, not by opening
/// `<class>.desc`: on a case-insensitive file system (macOS's default) that open finds `Clip~.desc` for vanilla's
/// `clip~`. A listing that holds only `Clip~.desc` stands for such a directory on any host.
#[test]
fn a_descriptor_is_found_by_its_exact_file_name_whatever_the_case_rule() {
    let listing = vec![std::ffi::OsString::from("Clip~.desc")];
    assert!(!desc_in_listing(&listing, "clip~"));
    assert!(!desc_in_listing(&listing, "CLIP~"));
    assert!(!desc_in_listing(&listing, "Clip"));
    assert!(desc_in_listing(&listing, "Clip~"));
    assert!(!desc_in_listing(&[], "Clip~"));
}

/// A patch with vanilla's `clip~` and cyclone's `Clip~`, with `--ext-path` a directory holding `Clip~.desc`, gets past
/// the descriptor load in libpd mode (the class names of the patch's boxes, as `compile::build` hands them): `Clip~`
/// loads its descriptor and is a lowered unit, `clip~` stays vanilla's built-in class, and the class check admits both.
#[test]
fn vanilla_clip_and_cyclone_clip_are_two_classes() {
    let d = dir_with("clipcase", &[("Clip~.desc", CYCLONE_CLIP_DESC)]);
    let body = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#X obj 10 40 clip~ -0.5 0.5;\n\
                #X obj 100 40 Clip~ -0.5 0.5;\n#X obj 10 70 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n";
    let mut p = crate::pdtree::parse_patch_file("t.pd", body).expect("parses");
    p.compat = CompatMode::Libpd;
    let names: Vec<&str> = p
        .nodes
        .iter()
        .filter(|n| n.kind == crate::pdparse::NodeKind::Object)
        .map(|n| n.name.as_str())
        .collect();
    assert!(
        names.contains(&"clip~") && names.contains(&"Clip~"),
        "{:?}",
        names
    );
    let w = ExtClass::load_ext_path(std::slice::from_ref(&d), &names).expect("loads");
    assert!(w.is_empty(), "{:?}", w);
    let c = ext_class("Clip~").expect("cyclone's class is loaded");
    assert_eq!(c.setup, "Clip_tilde_setup");
    assert!(c.is_unit() && !c.is_built_in());
    assert!(ext_class("clip~").is_none());
    assert!(!is_lowered_external("clip~"));
    check_lowered_classes(&p).expect("both classes are known");
    let boxes = super::super::ext_boxes(&p).expect("an instance");
    assert_eq!(boxes.len(), 1);
}

/// What one compile of the scope test sees: `lrshift~`'s library line, the external class names past the built-in
/// ones, and the control plan's verdict on a patch banging `p287scope` (a control class), built on the plan's thread.
fn scoped_compile(load: Option<&str>) -> (String, Vec<&'static str>, Result<bool, Diag>) {
    start_ext_registry();
    if let Some(d) = load {
        let w =
            ExtClass::load_ext_path(&[d.to_string()], &["lrshift~", "p287scope"]).expect("loads");
        assert_eq!(w.len(), 1, "{:?}", w);
    }
    let body = "#N canvas 0 0 400 300 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 bang;\n#X obj 0 60 p287scope;\n\
                #X obj 0 90 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let mut p = crate::pdtree::parse_patch_file("t.pd", body).expect("parses");
    p.compat = CompatMode::Libpd;
    let plan = crate::control::ControlPlan::build(&crate::control::desugar_gui(&p))
        .map(|c| c.is_some_and(|c| c.queue.is_some()));
    let lib = ext_class("lrshift~").expect("built in").library.clone();
    let loaded = ext_class_names()[table().len()..]
        .iter()
        .copied()
        .filter(|n| table().iter().all(|c| !c.aliases.iter().any(|a| a == n)))
        .collect();
    (lib, loaded, plan)
}

/// The descriptors a compile loads are its own ([`start_ext_registry`]): a compile loading `lrshift~`'s descriptor of
/// another `library` line and a control class, and one loading none, each see what they see alone, one after the
/// other either way and at once on two threads, the control plan's thread included.
#[test]
fn two_compiles_of_one_process_each_see_only_their_own_loads() {
    let i = table()
        .iter()
        .position(|c| c.name == "lrshift~")
        .expect("built in");
    let text = DESCRIPTORS[i];
    let lib = text
        .lines()
        .find(|l| l.starts_with("library"))
        .expect("a library line");
    let acos = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/pdlang-control/testdata/extpath/fixtures/pfxacos.desc"
    ))
    .expect("pfxacos")
    .replace("class              pfxacos", "class              p287scope")
    .replace(
        "setup              pfxacos_setup",
        "setup              p287scope_setup",
    );
    let mine = text.replace(lib, "library            p287 scoped build of lrshift~.c");
    let d = dir_with(
        "scope",
        &[("lrshift~.desc", &mine), ("p287scope.desc", &acos)],
    );
    let loaded = scoped_compile(Some(&d));
    assert_eq!(loaded.0, "p287 scoped build of lrshift~.c");
    assert_eq!(loaded.1, vec!["p287scope"]);
    assert_eq!(loaded.2, Ok(true));
    let plain = scoped_compile(None);
    assert_eq!(plain.0, table()[i].library);
    assert!(plain.1.is_empty(), "{:?}", plain.1);
    assert!(plain.2.is_err(), "{:?}", plain.2);
    assert_eq!(scoped_compile(Some(&d)), loaded);
    assert_eq!(scoped_compile(None), plain);
    // the compiles of each round start together
    let both = std::sync::Barrier::new(4);
    std::thread::scope(|s| {
        for k in 0..4 {
            let (d, both, want) = (&d, &both, if k % 2 == 0 { &loaded } else { &plain });
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(s, move || {
                    for _ in 0..8 {
                        both.wait();
                        let got = scoped_compile((k % 2 == 0).then_some(d.as_str()));
                        assert_eq!(&got, want, "thread {}", k);
                    }
                })
                .expect("spawns");
        }
    });
}
