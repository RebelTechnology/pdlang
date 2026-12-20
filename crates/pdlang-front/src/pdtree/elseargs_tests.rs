//! ELSE's `args` lowered at expansion ([`elseargs`]): in the pd modes an `else/args` box (a bare `args` only with an
//! ELSE descriptor loaded) becomes the vanilla box that sends the same messages on a bang, reading the arguments of
//! the instance `depth` owners up; a box something other than a bang may reach is refused; hvcc mode is unchanged.

use super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_elseargs_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

/// Every node as `name args...`, a message box as `msg <body>`.
fn names(p: &Patch) -> Vec<String> {
    p.nodes
        .iter()
        .map(|n| {
            if n.name == "msg" {
                return format!("msg {}", n.body.join(" "));
            }
            let mut s = n.name.clone();
            for a in &n.args {
                s.push(' ');
                s.push_str(&match a {
                    Arg::Num(x) => format!("{}", x),
                    Arg::Sym(x) => x.clone(),
                });
            }
            s
        })
        .collect()
}

fn ok(d: &std::path::Path, m: CompatMode) -> Vec<String> {
    match load(d, m) {
        Ok((p, _)) => names(&p),
        Err(e) => panic!("{:?}: expected a patch, got {:?}", m, e),
    }
}

fn refused(d: &std::path::Path, m: CompatMode) -> String {
    match load(d, m) {
        Ok((p, _)) => panic!("{:?}: expected a refusal, got {:?}", m, names(&p)),
        Err(LoadError::Refused(es)) => es
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        Err(e) => panic!("{:?}: expected a refusal, got {:?}", m, e),
    }
}

/// An abstraction holding `[loadbang] -> [<args box>] -> [print a]`.
fn abs(args_box: &str) -> String {
    format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 {};\n#X obj 0 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        args_box
    )
}

#[test]
fn no_separator_is_a_list_append_of_the_instance_arguments() {
    let d = dir(
        "plain",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pea_a 0.5 foo -2;\n")),
            ("pea_a.pd", &abs("else/args")),
        ],
    );
    for m in PD_MODES {
        let n = ok(&d, m);
        assert!(
            n.contains(&"list append 0.5 foo -2".to_string()),
            "{:?}: {:?}",
            m,
            n
        );
        assert!(!n.iter().any(|s| s.contains("args")), "{:?}: {:?}", m, n);
    }
}

#[test]
fn no_arguments_is_an_empty_list_append() {
    let d = dir(
        "none",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pea_a;\n")),
            ("pea_a.pd", &abs("else/args")),
        ],
    );
    for m in PD_MODES {
        assert!(ok(&d, m).contains(&"list append".to_string()), "{:?}", m);
    }
}

#[test]
fn a_sub_patch_reads_its_abstraction_and_depth_one_the_owner() {
    // pea_o 7 8 holds pea_i 3, whose sub-patch holds `args` (depth 0: 3) and `args 1` (depth 1: 7 8); depth 5 stops at
    // the root patch, whose arguments are none.
    let inner = format!(
        "{C}#N canvas 0 0 100 100 init 0;\n#X obj 0 0 loadbang;\n#X obj 0 30 else/args;\n#X obj 0 60 else/args 1;\n\
         #X obj 0 90 else/args 5;\n#X obj 0 120 print a;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
         #X connect 0 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X restore 0 0 pd init;\n"
    );
    let d = dir(
        "depth",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pea_o 7 8;\n")),
            ("pea_o.pd", &format!("{C}#X obj 0 0 pea_i 3;\n")),
            ("pea_i.pd", &inner),
        ],
    );
    for m in PD_MODES {
        let n = ok(&d, m);
        for want in ["list append 3", "list append 7 8", "list append"] {
            assert!(
                n.contains(&want.to_string()),
                "{:?}: {} not in {:?}",
                m,
                want,
                n
            );
        }
    }
}

#[test]
fn break_mode_is_a_message_box_of_one_message_per_segment() {
    let d = dir(
        "break",
        &[
            (
                "root.pd",
                &format!("{C}#X obj 0 0 pea_a 1 2 -mode 4 -gain 0.5 -off;\n"),
            ),
            ("pea_a.pd", &abs("else/args -")),
        ],
    );
    for m in PD_MODES {
        let n = ok(&d, m);
        assert!(
            n.contains(&"msg list 1 2 \\, -mode 4 \\, -gain 0.5 \\, -off".to_string()),
            "{:?}: {:?}",
            m,
            n
        );
    }
}

#[test]
fn break_segments_follow_args_break() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let seg = |sel: Option<&str>, a: &[&str]| (sel.map(str::to_string), s(a));
    // a leading separator symbol is the first message's selector
    assert_eq!(
        elseargs::break_segments(&s(&["-a", "1", "-b", "2", "3"]), '-'),
        vec![seg(Some("-a"), &["1"]), seg(Some("-b"), &["2", "3"])]
    );
    // the atom right after a separator is never one itself
    assert_eq!(
        elseargs::break_segments(&s(&["-a", "-b", "-c", "1"]), '-'),
        vec![seg(Some("-a"), &[]), seg(Some("-b"), &["-c", "1"])]
    );
    // a first segment of a leading symbol that is no separator is a list
    assert_eq!(
        elseargs::break_segments(&s(&["foo", "1", "-x"]), '-'),
        vec![seg(None, &["foo", "1"]), seg(Some("-x"), &[])]
    );
    // a negative number is a float, never a separator
    assert_eq!(
        elseargs::break_segments(&s(&["1", "-2", "-y", "-3"]), '-'),
        vec![seg(None, &["1", "-2"]), seg(Some("-y"), &["-3"])]
    );
    assert_eq!(elseargs::break_segments(&[], '-'), vec![seg(None, &[])]);
}

#[test]
fn creation_reads_the_separator_then_the_depth() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(elseargs::creation(&s(&[])), (None, 0));
    assert_eq!(elseargs::creation(&s(&["2"])), (None, 2));
    assert_eq!(elseargs::creation(&s(&["1.9"])), (None, 1));
    assert_eq!(elseargs::creation(&s(&["-3"])), (None, 0));
    assert_eq!(elseargs::creation(&s(&["-", "1"])), (Some('-'), 1));
    assert_eq!(elseargs::creation(&s(&["+x"])), (Some('+'), 0));
    // a second symbol is no depth
    assert_eq!(elseargs::creation(&s(&["-", "x", "1"])), (Some('-'), 0));
}

#[test]
fn an_input_that_may_send_more_than_a_bang_is_refused() {
    let a = format!(
        "{C}#X obj 0 0 inlet;\n#X obj 0 30 else/args;\n#X obj 0 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    let d = dir(
        "inlet",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pea_a 1;\n")),
            ("pea_a.pd", &a),
        ],
    );
    for m in PD_MODES {
        let e = refused(&d, m);
        // at the class atom of the box: line 3, column 13
        assert!(e.contains("pea_a.pd:3:13: error: `else/args`"), "{}", e);
        assert!(
            e.contains("outlet 0 of `inlet`") && e.contains("args_list"),
            "{}",
            e
        );
    }
}

#[test]
fn bang_sources_are_lowered() {
    for src in [
        "else/lb",
        "else/loadbanger 2",
        "bng",
        "t b f",
        "trigger bang",
    ] {
        let a = format!(
            "{C}#X obj 0 0 {};\n#X obj 0 30 else/args;\n#X obj 0 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            src
        );
        let d = dir(
            "srcs",
            &[
                ("root.pd", &format!("{C}#X obj 0 0 pea_a 1;\n")),
                ("pea_a.pd", &a),
            ],
        );
        assert!(
            ok(&d, CompatMode::Libpd).contains(&"list append 1".to_string()),
            "{}",
            src
        );
    }
    // the float outlet of `t b f` may send a float
    assert!(!elseargs::bang_only_source(
        "t",
        &["b", "f"],
        OutletIdx::new(1)
    ));
    assert!(elseargs::bang_only_source(
        "t",
        &["b", "f"],
        OutletIdx::new(0)
    ));
    assert!(!elseargs::bang_only_source("list", &[], OutletIdx::new(0)));
}

#[test]
fn bare_args_is_else_only_with_an_else_descriptor() {
    let d = dir(
        "bare",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pea_a 1;\n")),
            ("pea_a.pd", &abs("args")),
        ],
    );
    // no ELSE descriptor: the box stays `args` (an unknown class the later checks refuse)
    assert!(ok(&d, CompatMode::Libpd).contains(&"args".to_string()));
    let n = elseargs::with_ext_libraries(vec!["cyclone".into(), "else".into()], || {
        ok(&d, CompatMode::Libpd)
    });
    assert!(n.contains(&"list append 1".to_string()), "{:?}", n);
    // a library other than ELSE does not make it ELSE's
    let n = elseargs::with_ext_libraries(vec!["cyclone".into()], || ok(&d, CompatMode::Libpd));
    assert!(n.contains(&"args".to_string()), "{:?}", n);
}

#[test]
fn ext_libraries_reads_the_descriptors_library_lines() {
    let d = dir(
        "desc",
        &[
            (
                "e/lb.desc",
                "class lb\nlibrary            else ea4610c  Source/Extra/Aliases/lb.c\n",
            ),
            ("e/order.desc", "class order\nlibrary else ea4610c\n"),
            ("c/x.desc", "library cyclone 1\n"),
            ("c/notes.txt", "library other\n"),
        ],
    );
    let dirs =
        [d.join("e"), d.join("c"), d.join("missing")].map(|p| p.to_string_lossy().into_owned());
    assert_eq!(
        elseargs::ext_libraries(&dirs),
        vec!["else".to_string(), "cyclone".to_string()]
    );
}

#[test]
fn hvcc_mode_keeps_the_box() {
    let d = dir(
        "hvcc",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pea_a 1;\n")),
            ("pea_a.pd", &abs("else/args")),
        ],
    );
    let (p, _) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the patch");
    let n = names(&p);
    assert!(n.contains(&"else/args".to_string()), "{:?}", n);
    assert!(!n.iter().any(|s| s.starts_with("list append")), "{:?}", n);
}

#[test]
fn the_box_keeps_its_width_and_place() {
    let frames = vec![Vec::new(), vec!["3".to_string()]];
    assert_eq!(
        elseargs::replacement("10", "20", &[], &frames, Some(12)),
        "#X obj 10 20 list append 3, f 12"
    );
    assert_eq!(
        elseargs::replacement("1", "2", &["-".into()], &frames, None),
        "#X msg 1 2 list 3"
    );
}
