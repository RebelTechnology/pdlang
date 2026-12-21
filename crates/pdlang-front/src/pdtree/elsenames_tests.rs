//! ELSE's `receiver` and `sender` with creation names lowered at expansion ([`elsenames`]): in the pd modes an
//! `else/receiver` box (a bare `receiver` only with an ELSE descriptor loaded) becomes a `[pd receiver]` sub-patch
//! of an `[r]` per name into a `[route bang float symbol]`, an `else/sender` box a sub-patch of a `[t a.. b]` whose
//! right outlet pings the link name with its first name and whose others go into an `[s]` per name (an `[s]`, or
//! `[t a a]` into two, when it never pings), each name realised against the canvas its depth walks to; a receiver
//! with a box wired into it is
//! kept as an `else/receiver` box of its names and canvas environment for the control layer; a box wired into a
//! sender's name inlets is refused; hvcc mode is unchanged.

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
    let d = base.join(format!("pdtree_elsenames_{}_{}", tag, std::process::id()));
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

/// A node as `name args...`.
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

/// The names of the patch's `r` boxes, in node order.
fn receives(p: &Patch) -> Vec<String> {
    names(p)
        .into_iter()
        .filter_map(|n| n.strip_prefix("r ").map(str::to_string))
        .collect()
}

/// The names of the patch's `s` boxes, in node order, but the senders' pings' ([`elsenames::LINK_NAME`]).
fn sends(p: &Patch) -> Vec<String> {
    names(p)
        .into_iter()
        .filter_map(|n| n.strip_prefix("s ").map(str::to_string))
        .filter(|n| n != elsenames::LINK_NAME)
        .collect()
}

/// A root patch holding `[loadbang] -> [5( -> [<sender>]` and `[<receiver>] -> [print r]`.
fn pair(sender: &str, receiver: &str) -> String {
    format!(
        "{C}#X obj 0 0 loadbang;\n#X msg 0 30 5;\n#X obj 0 60 {sender};\n#X obj 0 90 {receiver};\n\
         #X obj 0 120 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n"
    )
}

#[test]
fn a_creation_name_becomes_a_receive_and_a_send() {
    let d = dir(
        "one",
        &[("root.pd", &pair("else/sender foo", "else/receiver foo"))],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        let n = names(&p);
        assert!(!n.iter().any(|s| s.contains("else/")), "{:?}", n);
        assert_eq!(receives(&p), vec!["foo"], "{:?}", n);
        assert_eq!(sends(&p), vec!["foo"], "{:?}", n);
        let w = wires(&p);
        for want in [
            "msg 5:0 -> t a b:0",
            "t a b:1 -> msg symbol foo:0",
            "msg symbol foo:0 -> s .x-link:0",
            "t a b:0 -> s foo:0",
        ] {
            assert!(w.contains(&want.to_string()), "{}: {:?}", want, w);
        }
        assert!(
            w.contains(&"r foo:0 -> route bang float symbol:0".to_string()),
            "{:?}",
            w
        );
        for o in 0..4 {
            assert!(
                w.contains(&format!("route bang float symbol:{} -> print r:0", o)),
                "{:?}",
                w
            );
        }
    }
}

#[test]
fn two_names_bind_both_and_send_first_name_first() {
    let d = dir(
        "two",
        &[("root.pd", &pair("else/sender a b", "else/receiver a b"))],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        assert_eq!(receives(&p), vec!["a", "b"]);
        assert_eq!(sends(&p), vec!["a", "b"]);
        let w = wires(&p);
        for want in [
            "msg 5:0 -> t a a b:0",
            "t a a b:2 -> msg symbol a:0",
            "t a a b:1 -> s a:0",
            "t a a b:0 -> s b:0",
            "r a:0 -> route bang float symbol:0",
            "r b:0 -> route bang float symbol:0",
        ] {
            assert!(w.contains(&want.to_string()), "{}: {:?}", want, w);
        }
    }
}

#[test]
fn no_name_never_fires_and_sends_nowhere() {
    let d = dir(
        "none",
        &[("root.pd", &pair("else/sender", "else/receiver"))],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        assert!(
            receives(&p).is_empty() && sends(&p).is_empty(),
            "{:?}",
            names(&p)
        );
        assert!(!names(&p).iter().any(|s| s.contains("else/")));
        assert!(!wires(&p).iter().any(|w| w.ends_with("-> print r:0")));
    }
    // a depth with no name, and a float where a name would be, name nothing
    let d = dir(
        "nonef",
        &[(
            "root.pd",
            &pair("else/sender 1 2 x", "else/receiver -local 0"),
        )],
    );
    let p = ok(&d, CompatMode::Libpd);
    assert!(
        receives(&p).is_empty() && sends(&p).is_empty(),
        "{:?}",
        names(&p)
    );
}

#[test]
fn a_sender_pings_the_link_name_with_its_first_name_first() {
    // a nameless sender pings the empty symbol; one named `empty` never pings; a `-local` one pings its name as
    // realised, unprefixed
    for (sender, want) in [
        ("else/sender", Some("msg symbol")),
        ("else/sender empty", None),
        ("else/sender empty foo", None),
        ("else/sender -local q", Some("msg symbol q")),
        ("else/sender 0 foo", Some("msg symbol foo")),
    ] {
        let d = dir("ping", &[("root.pd", &pair(sender, "else/receiver foo"))]);
        for m in PD_MODES {
            let p = ok(&d, m);
            let n = names(&p);
            let w = wires(&p);
            match want {
                Some(msg) => {
                    let k = n.iter().filter(|s| s.starts_with("s ")).count() - 1;
                    let t = format!("t{} b", " a".repeat(k));
                    for want in [
                        format!("msg 5:0 -> {}:0", t),
                        format!("{}:{} -> {}:0", t, k, msg),
                        format!("{}:0 -> s {}:0", msg, elsenames::LINK_NAME),
                    ] {
                        assert!(w.contains(&want), "{} {:?}: {}: {:?}", sender, m, want, w);
                    }
                }
                None => assert!(
                    !n.iter()
                        .any(|s| s.contains(elsenames::LINK_NAME) || s.starts_with("msg symbol")),
                    "{} {:?}: {:?}",
                    sender,
                    m,
                    n
                ),
            }
        }
    }
}

#[test]
fn the_ping_symbol_is_the_first_name_unprefixed() {
    let s = |v: &[&str], z: u32| {
        let names: Vec<String> = v.iter().map(|x| x.to_string()).collect();
        elsenames::ping_symbol(&names, z)
    };
    assert_eq!(s(&[], 1001), Some(String::new()));
    assert_eq!(s(&["foo", "bar"], 1001), Some("foo".into()));
    assert_eq!(s(&[".x1001.3-foo"], 1001), Some("foo".into()));
    // another instance's prefix, or none of its form, is part of the name
    assert_eq!(s(&[".x1002.3-foo"], 1001), Some(".x1002.3-foo".into()));
    assert_eq!(s(&[".x1001.-foo"], 1001), Some(".x1001.-foo".into()));
    assert_eq!(s(&["empty"], 1001), None);
    assert_eq!(s(&[".x1001.0-empty"], 1001), None);
}

/// The root holding `[pen_a 7]`, whose box holds `[pen_b 8]`, whose file holds `inner` (a box per line).
fn nested(tag: &str, inner: &[&str]) -> std::path::PathBuf {
    let mut b = String::from(C);
    for (i, t) in inner.iter().enumerate() {
        b.push_str(&format!("#X obj 0 {} {};\n", 30 * i, t));
    }
    dir(
        tag,
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pen_a 7;\n")),
            ("pen_a.pd", &format!("{C}#X obj 0 0 pen_b 8;\n")),
            ("pen_b.pd", &b),
        ],
    )
}

#[test]
fn an_escaped_dollar_is_realised_against_the_walked_root() {
    // root $0 1001, pen_a 1002 (argument 7), pen_b 1003 (argument 8)
    let d = nested(
        "depth",
        &[
            "else/receiver \\\\\\$0-x",
            "else/receiver 1 \\\\\\$0-x",
            "else/receiver 2 \\\\\\$0-x",
            "else/receiver 9 \\\\\\$0-x",
            "else/sender -1 \\\\\\$1-y",
            "else/sender 1 \\\\\\$1-y \\\\\\$0-\\\\\\$1",
            "else/receiver 1.9 \\\\\\$1-z",
        ],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        assert_eq!(
            receives(&p),
            vec!["1003-x", "1002-x", "1001-x", "1001-x", "7-z"],
            "{:?}: {:?}",
            m,
            names(&p)
        );
        assert_eq!(
            sends(&p),
            vec!["8-y", "7-y", "1002-7"],
            "{:?}: {:?}",
            m,
            names(&p)
        );
    }
}

#[test]
fn a_name_left_with_a_dollar_is_refused() {
    // the root patch has no argument 1: Pd's name keeps `$1`
    let d = nested("past", &["else/sender 2 \\\\\\$1-y"]);
    for m in PD_MODES {
        let e = refused(&d, m);
        assert!(
            e.contains("pen_b.pd:2:12: error: `else/sender` names `$1-y` (realised `$1-y`), which is not one plain symbol"),
            "{}",
            e
        );
    }
}

#[test]
fn a_dollar_the_load_expands_is_the_box_own_root() {
    let d = nested(
        "plain",
        &["else/receiver 1 \\$0-x", "else/sender 2 \\$1-y \\$0"],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        assert_eq!(receives(&p), vec!["1003-x"], "{:?}", names(&p));
        // a whole `$0` is a float once loaded: no name
        assert_eq!(sends(&p), vec!["8-y"], "{:?}", names(&p));
    }
}

#[test]
fn local_names_are_one_per_canvas() {
    // two instances of pen_l, each with the pair at its top level and in a sub-patch
    let abs = format!(
        "{C}#X obj 0 0 else/sender -local q;\n#X obj 0 30 else/receiver -local q;\n\
         #N canvas 0 0 100 100 sub 0;\n#X obj 0 0 else/sender -local q;\n#X obj 0 30 else/receiver -local 1 q;\n\
         #X restore 0 60 pd sub;\n"
    );
    let d = dir(
        "local",
        &[
            (
                "root.pd",
                &format!("{C}#X obj 0 0 pen_l;\n#X obj 0 30 pen_l;\n"),
            ),
            ("pen_l.pd", &abs),
        ],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        let (r, s) = (receives(&p), sends(&p));
        assert_eq!(r.len(), 4, "{:?}", names(&p));
        assert_eq!(r, s, "a sender and a receiver of one canvas meet");
        let mut u = r.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), 4, "every canvas its own name: {:?}", r);
        assert!(
            r.iter().all(|n| n.starts_with(".x") && n.ends_with("-q")),
            "{:?}",
            r
        );
    }
    assert_eq!(elsenames::local_prefix(1002, 1), ".x1002.1-");
}

#[test]
fn a_box_wired_into_a_receiver_keeps_it_for_the_control_layer() {
    // whatever is wired in (the control layer refuses what it does not lower): its names, `$0` and no arguments
    for msg in ["list foo bar", "symbol foo", "clear"] {
        let t = format!(
            "{C}#X msg 0 0 {msg};\n#X obj 0 30 else/receiver a b;\n#X obj 0 60 print r;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        );
        let d = dir("rin", &[("root.pd", &t)]);
        for m in PD_MODES {
            let p = ok(&d, m);
            assert!(
                names(&p).iter().any(|n| n == "else/receiver 2 a b 1001 0"),
                "{}: {:?}",
                msg,
                names(&p)
            );
            assert!(receives(&p).is_empty(), "{:?}", names(&p));
            let w = wires(&p);
            assert!(
                w.contains(&"else/receiver 2 a b 1001 0:0 -> print r:0".to_string()),
                "{:?}",
                w
            );
        }
    }
}

#[test]
fn a_kept_receiver_carries_its_walked_frame_and_local_prefix() {
    // in an instance given `7 x`: depth 0 realises against the instance, depth 1 against the root; `-local` adds
    // the instance's prefix of canvas 0
    let abs = format!(
        "{C}#X obj 0 0 loadbang;\n#X msg 0 30 symbol q;\n#X obj 0 60 else/receiver -local \\\\\\$1-a;\n\
         #X obj 100 60 else/receiver 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n"
    );
    let d = dir(
        "keptframe",
        &[
            ("root.pd", &format!("{C}#X obj 0 0 pef_k 7 x;\n")),
            ("pef_k.pd", &abs),
        ],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        let n = names(&p);
        assert!(
            n.iter()
                .any(|x| x == "else/receiver 1 .x1002.0-7-a 1002 2 7 x .x1002.0-"),
            "{:?}",
            n
        );
        assert!(n.iter().any(|x| x == "else/receiver 0 1001 0"), "{:?}", n);
    }
}

#[test]
fn a_box_wired_into_a_sender_name_inlet_is_refused() {
    for inlet in [1, 2] {
        let t = format!(
            "{C}#X msg 0 0 symbol foo;\n#X obj 0 30 else/sender a b;\n#X connect 0 0 1 {inlet};\n"
        );
        let d = dir("sin", &[("root.pd", &t)]);
        for m in PD_MODES {
            let e = refused(&d, m);
            assert!(
                e.contains(&format!(
                    "root.pd:3:13: error: `else/sender` gets messages into its inlet {} from outlet 0 of `message box`",
                    inlet
                )),
                "{}",
                e
            );
            assert!(e.contains("`symbolinlet_new`"), "{}", e);
        }
    }
}

#[test]
fn bare_names_are_else_only_with_an_else_descriptor() {
    let d = dir("bare", &[("root.pd", &pair("sender foo", "receiver foo"))]);
    let n = names(&ok(&d, CompatMode::Libpd));
    assert!(n.contains(&"sender foo".to_string()), "{:?}", n);
    let p = elseargs::with_ext_libraries(vec!["else".into()], || ok(&d, CompatMode::Libpd));
    assert_eq!(
        (receives(&p), sends(&p)),
        (vec!["foo".into()], vec!["foo".into()])
    );
}

#[test]
fn hvcc_mode_keeps_the_boxes() {
    let d = dir(
        "hvcc",
        &[("root.pd", &pair("else/sender foo", "else/receiver foo"))],
    );
    let (p, _) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the patch");
    let n = names(&p);
    assert!(n.contains(&"else/sender foo".to_string()), "{:?}", n);
    assert!(n.contains(&"else/receiver foo".to_string()), "{:?}", n);
}

#[test]
fn creation_reads_the_arguments_as_the_classes_do() {
    use elsenames::{creation, Atom::*, Creation};
    let s = |x: &str| Symbol(x.to_string());
    let c = |local, depth, names: &[&str]| Creation {
        local,
        depth,
        names: names.iter().map(|n| n.to_string()).collect(),
    };
    assert_eq!(
        creation(&[s("-local"), Float(2.7), s("a"), s("b"), s("c")]),
        c(true, 2, &["a", "b"])
    );
    assert_eq!(creation(&[Float(-3.0), s("a")]), c(false, 0, &["a"]));
    assert_eq!(creation(&[s("a"), Float(1.0), s("b")]), c(false, 0, &["a"]));
    assert_eq!(
        creation(&[Float(1.0), s("-local")]),
        c(false, 1, &["-local"])
    );
}

#[test]
fn an_atom_is_read_as_pd_loads_it() {
    use elsenames::{atom, Atom::*};
    // a kept dollar from the file's text, an expanded one from the loader's
    assert_eq!(
        atom("\\\\\\$0-x", Some("\\\\1002-x")),
        Some(Symbol("$0-x".into()))
    );
    assert_eq!(
        atom("\\$0-x", Some("1002-x")),
        Some(Symbol("1002-x".into()))
    );
    assert_eq!(atom("\\$1", Some("5")), Some(Float(5.0)));
    assert_eq!(atom("-local", None), Some(Symbol("-local".into())));
    assert_eq!(atom("\\\\\\$0-\\$1", Some("x")), None);
    assert_eq!(atom("\\$1", None), None);
}

#[test]
fn realize_is_binbuf_realizedollsym() {
    let env = elseargs::Frame {
        zero: 1004,
        args: vec!["1.50".into(), "foo".into()],
    };
    let r = |s: &str| elsenames::realize(s, &env);
    assert_eq!(r("plain"), "plain");
    assert_eq!(r("$0-$1-$2"), "1004-1.5-foo");
    assert_eq!(r("a$3b"), "a$3b");
    assert_eq!(r("$x$"), "$x$");
    assert_eq!(r("$-1"), "$-1");
    assert_eq!(r("$01"), "1.5");
}

/// A root patch: `[loadbang] -> [t b b]`, its right outlet into `[symbol foo( -> [<receiver>] -> [print r]`, then
/// `[r foo] -> [print c]` and `extra` (more boxes, from index 7).
fn load_set(receiver: &str, extra: &str) -> String {
    format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 t b b;\n#X msg 0 60 symbol foo;\n#X obj 0 90 {receiver};\n\
         #X obj 0 120 print r;\n#X obj 200 0 r foo;\n#X obj 200 30 print c;\n{extra}#X connect 0 0 1 0;\n\
         #X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n"
    )
}

#[test]
fn a_receiver_set_at_load_is_kept_with_the_symbol_wired_in() {
    let d = dir("fold", &[("root.pd", &load_set("else/receiver a", ""))]);
    for m in PD_MODES {
        let p = ok(&d, m);
        assert_eq!(receives(&p), vec!["foo"], "{:?}", names(&p));
        let w = wires(&p);
        for want in [
            "msg symbol foo:0 -> else/receiver 1 a 1001 0:0",
            "else/receiver 1 a 1001 0:0 -> print r:0",
        ] {
            assert!(w.contains(&want.to_string()), "{:?}: {:?}", want, w);
        }
    }
}

#[test]
fn hvcc_mode_keeps_a_receiver_set_at_load() {
    let d = dir("foldhv", &[("root.pd", &load_set("else/receiver a", ""))]);
    let p = ok(&d, CompatMode::Hvcc);
    assert!(
        names(&p).iter().any(|n| n == "else/receiver a"),
        "{:?}",
        names(&p)
    );
}
