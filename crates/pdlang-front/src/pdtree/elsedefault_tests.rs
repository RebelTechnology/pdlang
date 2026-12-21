//! ELSE's `default` lowered at expansion ([`elsedefault`]): in the pd modes an `else/default` box (a bare `default`
//! only with an ELSE descriptor loaded) with a free right inlet becomes a `[pd default]` sub-patch of `route bang`
//! and a message box of the stored message; a connected right inlet is refused; hvcc mode is unchanged.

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
    let d = base.join(format!("pdtree_elsedefault_{}_{}", tag, std::process::id()));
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

/// An abstraction holding `[loadbang] -> [<default box>] -> [print a]`.
fn abs(default_box: &str) -> String {
    format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 {};\n#X obj 0 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        default_box
    )
}

/// Does `p` hold the lowered `default` of the stored message `msg`, wired from `[loadbang]` to `[print a]`?
fn lowered(p: &Patch, msg: &str) -> Result<(), String> {
    let (n, w) = (names(p), wires(p));
    if n.iter().any(|s| s.contains("default")) {
        return Err(format!("a default box is left: {:?}", n));
    }
    let m = format!("msg {}", msg);
    for want in [
        "loadbang:0 -> route bang:0".to_string(),
        format!("route bang:0 -> {}:0", m),
        "route bang:1 -> print a:0".to_string(),
        format!("{}:0 -> print a:0", m),
    ] {
        if !w.iter().any(|s| s.ends_with(&want) || s == &want) && !reaches(p, &want) {
            return Err(format!("no wire {} in {:?} (nodes {:?})", want, w, n));
        }
    }
    Ok(())
}

/// Is the wire `want` (`<src>:<o> -> <dst>:<i>`) in `p`, through the sub-patch's `inlet` / `outlet` boxes when the
/// flattening keeps them?
fn reaches(p: &Patch, want: &str) -> bool {
    let (src, dst) = want.split_once(" -> ").expect("a wire");
    let w = wires(p);
    let via = |port: &str| {
        w.iter()
            .any(|a| a.starts_with(src) && a.ends_with(&format!("-> {}:0", port)))
            && w.iter()
                .any(|b| b.starts_with(&format!("{}:0 -> ", port)) && b.ends_with(dst))
    };
    via("inlet") || via("outlet")
}

#[test]
fn float_arguments_are_a_list() {
    let d = dir(
        "float",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a;\n")),
            ("ped_a.pd", &abs("else/default 0.25 0.75")),
        ],
    );
    for m in PD_MODES {
        lowered(&ok(&d, m), "list 0.25 0.75").unwrap_or_else(|e| panic!("{:?}: {}", m, e));
    }
}

#[test]
fn no_arguments_is_a_bang() {
    let d = dir(
        "none",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a;\n")),
            ("ped_a.pd", &abs("else/default")),
        ],
    );
    for m in PD_MODES {
        lowered(&ok(&d, m), "bang").unwrap_or_else(|e| panic!("{:?}: {}", m, e));
    }
}

#[test]
fn a_first_symbol_is_the_selector() {
    let d = dir(
        "sym",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a;\n")),
            ("ped_a.pd", &abs("else/default foo 1 bar")),
        ],
    );
    for m in PD_MODES {
        lowered(&ok(&d, m), "foo 1 bar").unwrap_or_else(|e| panic!("{:?}: {}", m, e));
    }
}

#[test]
fn the_stored_message_reads_the_instance_arguments() {
    // `[default $1 $2]` in an abstraction stores what the instance is given
    let d = dir(
        "dollar",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a 3 4;\n")),
            ("ped_a.pd", &abs("else/default \\$1 \\$2")),
        ],
    );
    for m in PD_MODES {
        lowered(&ok(&d, m), "list 3 4").unwrap_or_else(|e| panic!("{:?}: {}", m, e));
    }
}

#[test]
fn stored_message_follows_default_new() {
    let s = |a: &[&str]| {
        elsedefault::stored_message(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(s(&[]), "bang");
    // one float: the float alone (a list of one float is that float to every receiver)
    assert_eq!(s(&["5"]), "5");
    assert_eq!(s(&["-1e3", "x"]), "list -1e3 x");
    assert_eq!(s(&["set", "2"]), "set 2");
    assert_eq!(s(&["symbol", "x"]), "symbol x");
}

#[test]
fn the_sub_patch_takes_the_box_place() {
    assert_eq!(
        elsedefault::replacement("10", "20", &["7".into()]),
        "#N canvas 0 0 450 300 default 0;\n#X obj 10 10 inlet;\n#X obj 10 40 route bang;\n\
         #X msg 10 70 7;\n#X obj 10 100 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 3 0;\n#X connect 2 0 3 0;\n#X restore 10 20 pd default"
    );
}

#[test]
fn a_connected_right_inlet_is_refused() {
    let a = format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 else/default 1;\n#X obj 0 60 print a;\n#X msg 50 0 2;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n"
    );
    let d = dir(
        "right",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a;\n")),
            ("ped_a.pd", &a),
        ],
    );
    for m in PD_MODES {
        let e = refused(&d, m);
        // at the class atom of the box: line 3, column 13
        assert!(e.contains("ped_a.pd:3:13: error: `else/default`"), "{}", e);
        assert!(
            e.contains("right inlet from outlet 0 of `message box`")
                && e.contains("default_proxy_anything"),
            "{}",
            e
        );
    }
}

#[test]
fn bare_default_is_else_only_with_an_else_descriptor() {
    let d = dir(
        "bare",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a;\n")),
            ("ped_a.pd", &abs("default 2")),
        ],
    );
    // no ELSE descriptor: the box stays `default` (an unknown class the later checks refuse)
    assert!(names(&ok(&d, CompatMode::Libpd)).contains(&"default 2".to_string()));
    let p = elseargs::with_ext_libraries(vec!["else".into()], || ok(&d, CompatMode::Libpd));
    lowered(&p, "2").unwrap();
    let p = elseargs::with_ext_libraries(vec!["cyclone".into()], || ok(&d, CompatMode::Libpd));
    assert!(names(&p).contains(&"default 2".to_string()));
}

#[test]
fn a_default_in_the_root_patch_and_a_sub_patch_is_lowered() {
    let root = format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 else/default 1;\n#X obj 0 60 print a;\n\
         #N canvas 0 0 100 100 sub 0;\n#X obj 0 0 loadbang;\n#X obj 0 30 else/default 2;\n#X obj 0 60 print a;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 0 90 pd sub;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    let d = dir("root", &[("root.pd", &root)]);
    for m in PD_MODES {
        let p = ok(&d, m);
        lowered(&p, "1").unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        lowered(&p, "2").unwrap_or_else(|e| panic!("{:?}: {}", m, e));
    }
}

#[test]
fn hvcc_mode_keeps_the_box() {
    let d = dir(
        "hvcc",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 ped_a;\n")),
            ("ped_a.pd", &abs("else/default 1")),
        ],
    );
    let (p, _) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the patch");
    let n = names(&p);
    assert!(n.contains(&"else/default 1".to_string()), "{:?}", n);
    assert!(!n.iter().any(|s| s.starts_with("route")), "{:?}", n);
}
