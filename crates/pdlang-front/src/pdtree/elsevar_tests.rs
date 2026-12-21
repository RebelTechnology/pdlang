//! ELSE's `var` and `canvas.edit` lowered at expansion ([`elsevar`]): in the pd modes an `else/var` box (a bare
//! `var` only with an ELSE descriptor loaded) becomes a `[pd var]` sub-patch of `route bang`, `[value]`s, `pack` and
//! `unpack`, an `else/canvas.edit` box an init number box of value 0; a source that may send what the lowering does
//! not give as ELSE does is refused; hvcc mode is unchanged.

use super::*;
use crate::pdparse::CompatMode;
use crate::pdparse::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_elsevar_{}_{}", tag, std::process::id()));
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

/// A node as `name args...`, a message box as `msg <body>`.
fn name(n: &Node) -> String {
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
}

/// Every node's [`name`].
fn names(p: &Patch) -> Vec<String> {
    p.nodes.iter().map(name).collect()
}

/// Every wire as `<src>:<outlet> -> <dst>:<inlet>`, the ends by [`name`].
fn wires(p: &Patch) -> Vec<String> {
    let at = |i: usize| {
        p.nodes
            .iter()
            .find(|n| n.index == NodeId::from_untyped(i))
            .map(name)
            .unwrap_or_default()
    };
    p.edges
        .iter()
        .map(|e| {
            format!(
                "{}:{} -> {}:{}",
                at(e.src_node.untyped()),
                e.src_outlet,
                at(e.dst_node.untyped()),
                e.dst_inlet
            )
        })
        .collect()
}

fn ok(d: &std::path::Path, m: CompatMode) -> Patch {
    match load(d, m) {
        Ok((p, _)) => p,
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

/// A root patch holding `[<source>] -> [<box>] -> [print a]`, the source a message box when it starts with `msg `.
fn wired(source: &str, the_box: &str) -> String {
    let src = match source.strip_prefix("msg ") {
        Some(body) => format!("#X msg 0 0 {};\n", body),
        None => format!("#X obj 0 0 {};\n", source),
    };
    format!("{C}{src}#X obj 0 30 {the_box};\n#X obj 0 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n")
}

/// Does `p` hold the lowered `var` of the value names `vars`, with no `var` box left?
fn var_lowered(p: &Patch, vars: &[&str]) -> Result<(), String> {
    let (n, w) = (names(p), wires(p));
    if n.iter().any(|s| s.contains("var")) {
        return Err(format!("a var box is left: {:?}", n));
    }
    let k = vars.len();
    let t = format!("t {}", vec!["b"; k].join(" "));
    let pack = format!("pack {}", vec!["f"; k].join(" "));
    let unpack = format!("unpack {}", vec!["f"; k].join(" "));
    let mut want = vec![
        format!("route bang:0 -> {}:0", t),
        format!("route bang:1 -> {}:0", unpack),
    ];
    for (i, v) in vars.iter().enumerate() {
        want.push(format!("{}:{} -> v {}:0", t, i, v));
        want.push(format!("v {}:0 -> {}:{}", v, pack, i));
        want.push(format!("{}:{} -> v {}:0", unpack, i, v));
    }
    for x in want {
        if !w.contains(&x) {
            return Err(format!("no wire {} in {:?}", x, w));
        }
    }
    Ok(())
}

#[test]
fn var_of_one_two_and_three_names_is_lowered() {
    for vars in [&["a"][..], &["a", "b"], &["x", "y", "z"]] {
        let d = dir(
            &format!("n{}", vars.len()),
            &[(
                "root.pd",
                &wired("loadbang", &format!("else/var {}", vars.join(" "))),
            )],
        );
        for m in PD_MODES {
            var_lowered(&ok(&d, m), vars).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        }
    }
}

#[test]
fn var_names_read_the_instance_arguments_and_a_float_names_float() {
    let a = wired("loadbang", "else/var \\$1 \\$0-q 7");
    let d = dir(
        "dollar",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pev_a k;\n")),
            ("pev_a.pd", &a),
        ],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        let n = names(&p);
        let q = n
            .iter()
            .find(|s| s.starts_with("v ") && s.ends_with("-q"))
            .unwrap_or_else(|| panic!("{:?}: no `$0-q` value in {:?}", m, n))
            .clone();
        var_lowered(&p, &["k", &q[2..], "float"]).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
    }
}

#[test]
fn var_replacement_takes_the_box_place() {
    let s = elsevar::var_replacement("10", "20", &["a".into(), "2".into()]);
    assert!(
        s.starts_with("#N canvas 0 0 450 300 var 0;\n#X obj 10 10 inlet;\n"),
        "{}",
        s
    );
    assert!(s.ends_with("#X restore 10 20 pd var"), "{}", s);
    assert!(s.contains("#X obj 70 100 v float;\n"), "{}", s);
}

#[test]
fn var_takes_bangs_floats_and_float_lists() {
    for source in [
        "msg 1 2 3",
        "msg bang",
        "msg list 4 \\$1",
        "msg \\$1",
        "msg 5 \\, bang",
        "t b f l",
        "r rx",
    ] {
        let d = dir("srcok", &[("root.pd", &wired(source, "else/var a b"))]);
        for m in PD_MODES {
            var_lowered(&ok(&d, m), &["a", "b"])
                .unwrap_or_else(|e| panic!("{:?} {}: {}", m, source, e));
        }
    }
    // the part after `;` goes to a receiver, not to the outlet
    let d = dir(
        "semi",
        &[("root.pd", &wired("msg 1 \\; foo bar", "else/var a"))],
    );
    var_lowered(&ok(&d, CompatMode::Libpd), &["a"]).unwrap();
}

#[test]
fn var_fed_a_symbol_or_another_selector_is_refused() {
    for (source, says) in [
        ("msg foo", "gets `foo` from outlet 0 of `message box`"),
        ("msg symbol x", "gets `symbol x`"),
        ("msg 1 x", "gets `1 x`"),
        ("msg 2 \\, set 3", "gets `set 3`"),
        ("symbol", "gets a symbol from outlet 0 of `symbol`"),
        ("t a", "gets any message it gets from outlet 0 of `t`"),
        ("makefilename %d", "gets a symbol"),
    ] {
        let d = dir("srcbad", &[("root.pd", &wired(source, "else/var a"))]);
        for m in PD_MODES {
            let e = refused(&d, m);
            // at the class atom of the box: line 3, column 13
            assert!(e.contains("root.pd:3:13: error: `else/var` "), "{}", e);
            assert!(e.contains(says), "{}: {}", source, e);
            assert!(e.contains("`var_bang` and `var_list` only"), "{}", e);
        }
    }
}

#[test]
fn var_with_no_name_is_refused() {
    let d = dir("noname", &[("root.pd", &wired("loadbang", "else/var"))]);
    for m in PD_MODES {
        let e = refused(&d, m);
        assert!(
            e.contains("root.pd:3:13: error: `else/var` has no name"),
            "{}",
            e
        );
    }
}

#[test]
fn canvas_edit_becomes_an_init_number_box_at_its_index() {
    for source in ["loadbang", "bng", "t b b", "msg bang"] {
        let d = dir("ce", &[("root.pd", &wired(source, "else/canvas.edit 1"))]);
        for m in PD_MODES {
            let p = ok(&d, m);
            let n = names(&p);
            assert!(!n.iter().any(|s| s.contains("canvas.edit")), "{:?}", n);
            let nbx = &p.nodes[1];
            assert_eq!(nbx.name, "nbx", "{:?}: {:?}", m, n);
            // the init flag (its sixth argument) set, the value (its 17th) 0
            assert_eq!(name(nbx).split(' ').nth(6), Some("1"), "{}", name(nbx));
            assert_eq!(name(nbx).split(' ').nth(17), Some("0"), "{}", name(nbx));
            assert!(wires(&p)
                .iter()
                .any(|w| w.starts_with("nbx") && w.ends_with("-> print a:0")));
        }
    }
    assert_eq!(
        elsevar::canvas_edit_replacement("3", "4"),
        "#X obj 3 4 nbx 5 14 -1e+37 1e+37 0 1 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256"
    );
}

#[test]
fn canvas_edit_fed_anything_but_a_bang_is_refused() {
    for (source, from) in [("msg 1", "message box"), ("t f", "t"), ("r x", "r")] {
        let d = dir("cebad", &[("root.pd", &wired(source, "else/canvas.edit"))]);
        for m in PD_MODES {
            let e = refused(&d, m);
            assert!(
                e.contains("root.pd:3:13: error: `else/canvas.edit` gets messages"),
                "{}",
                e
            );
            assert!(e.contains(&format!("from outlet 0 of `{}`", from)), "{}", e);
        }
    }
}

#[test]
fn bare_names_are_else_only_with_an_else_descriptor() {
    let d = dir(
        "bare",
        &[(
            "root.pd",
            &format!(
                "{C}#X obj 0 0 loadbang;\n#X obj 0 30 var a;\n#X obj 0 60 canvas.edit;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n"
            ),
        )],
    );
    let n = names(&ok(&d, CompatMode::Libpd));
    assert!(
        n.contains(&"var a".to_string()) && n.contains(&"canvas.edit".to_string()),
        "{:?}",
        n
    );
    let p = elseargs::with_ext_libraries(vec!["else".into()], || ok(&d, CompatMode::Libpd));
    let n = names(&p);
    assert!(
        n.iter().any(|s| s.starts_with("nbx")) && n.contains(&"pack f".to_string()),
        "{:?}",
        n
    );
    let p = elseargs::with_ext_libraries(vec!["cyclone".into()], || ok(&d, CompatMode::Libpd));
    assert!(names(&p).contains(&"var a".to_string()));
}

#[test]
fn hvcc_mode_keeps_the_boxes() {
    let d = dir(
        "hvcc",
        &[(
            "root.pd",
            &format!("{C}#X obj 0 0 else/var a;\n#X obj 0 30 else/canvas.edit;\n"),
        )],
    );
    let (p, _) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the patch");
    let n = names(&p);
    assert!(n.contains(&"else/var a".to_string()), "{:?}", n);
    assert!(n.contains(&"else/canvas.edit".to_string()), "{:?}", n);
}

/// `canvas.setname` is ELSE's as `else/canvas.setname` always, bare only with an ELSE descriptor loaded; the loader
/// keeps the box, its `$0` name resolved, for the control layer.
#[test]
fn canvas_setname_class_spellings_and_the_box_kept() {
    assert!(elsevar::is_canvas_setname_class("else/canvas.setname"));
    assert!(!elsevar::is_canvas_setname_class("canvas.setname"));
    assert!(!elsevar::is_canvas_setname_class("else/canvas.edit"));
    assert!(elseargs::with_ext_libraries(vec!["else".into()], || {
        elsevar::is_canvas_setname_class("canvas.setname")
    }));
    assert!(!elseargs::with_ext_libraries(
        vec!["cyclone".into()],
        || elsevar::is_canvas_setname_class("canvas.setname")
    ));
    let d = dir(
        "setname",
        &[(
            "root.pd",
            &format!("{C}#X obj 0 0 else/canvas.setname \\$0-cnv 2;\n"),
        )],
    );
    for m in PD_MODES {
        let n = names(&ok(&d, m));
        assert!(
            n.contains(&"else/canvas.setname 1001-cnv 2".to_string()),
            "{:?}",
            n
        );
    }
}
