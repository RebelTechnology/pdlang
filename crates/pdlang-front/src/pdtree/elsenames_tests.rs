//! ELSE's `receiver` and `sender` with creation names lowered at expansion ([`elsenames`]): in the pd modes an
//! `else/receiver` box (a bare `receiver` only with an ELSE descriptor loaded) becomes a `[pd receiver]` sub-patch
//! of an `[r]` per name into a `[route bang float symbol]`, an `else/sender` box an `[s]` (or a sub-patch of a `[t a
//! a]` into two), each name realised against the canvas its depth walks to; a receiver given one constant `symbol`
//! once at load binds that name after every box; any other box wired into a receiver, or into a sender's name
//! inlets, is refused; hvcc mode is unchanged.

use super::*;
use crate::pdparse::CompatMode;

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
            .find(|n| n.index == i)
            .map(name)
            .unwrap_or_default()
    };
    p.edges
        .iter()
        .map(|e| {
            format!(
                "{}:{} -> {}:{}",
                at(e.src_node),
                e.src_outlet,
                at(e.dst_node),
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
        Err(LoadError::Refused(es)) => es.join("\n"),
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

/// The names of the patch's `s` boxes, in node order.
fn sends(p: &Patch) -> Vec<String> {
    names(p)
        .into_iter()
        .filter_map(|n| n.strip_prefix("s ").map(str::to_string))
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
        assert!(w.contains(&"msg 5:0 -> s foo:0".to_string()), "{:?}", w);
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
            "msg 5:0 -> t a a:0",
            "t a a:1 -> s a:0",
            "t a a:0 -> s b:0",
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
fn a_box_wired_into_a_receiver_is_refused() {
    let t = format!(
        "{C}#X msg 0 0 list foo bar;\n#X obj 0 30 else/receiver a;\n#X obj 0 60 print r;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    let d = dir("rin", &[("root.pd", &t)]);
    for m in PD_MODES {
        let e = refused(&d, m);
        assert!(
            e.contains(
                "root.pd:3:13: error: `else/receiver` gets messages from outlet 0 of `message box`"
            ),
            "{}",
            e
        );
        assert!(e.contains("`receiver_proxy_*`"), "{}", e);
    }
    // two boxes wired in: one error, naming the first wire
    let t = format!(
        "{C}#X msg 0 0 symbol foo;\n#X obj 0 30 else/receiver a;\n#X obj 0 60 loadbang;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 1 0;\n"
    );
    let d = dir("rin2", &[("root.pd", &t)]);
    let e = refused(&d, CompatMode::Libpd);
    assert_eq!(e.matches("error:").count(), 1, "{}", e);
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

/// The serial (creation order, `Patch::nesting`) of the first node named `n`.
fn serial(p: &Patch, n: &str) -> usize {
    let i = p
        .nodes
        .iter()
        .find(|m| name(m) == n)
        .unwrap_or_else(|| panic!("no `{}` in {:?}", n, names(p)))
        .index;
    p.nesting.get(&i).map(|(_, s)| *s).unwrap_or(i)
}

#[test]
fn a_symbol_once_at_load_binds_its_name_after_every_box() {
    let d = dir("fold", &[("root.pd", &load_set("else/receiver a", ""))]);
    for m in PD_MODES {
        let p = ok(&d, m);
        let hop = elsenames::load_bind_hop(0);
        let mut r = receives(&p);
        r.sort();
        assert_eq!(r, vec!["foo", "foo", hop.as_str()], "{:?}", names(&p));
        assert_eq!(sends(&p), vec![hop.clone()], "{:?}", names(&p));
        let w = wires(&p);
        for want in [
            format!("r foo:0 -> s {}:0", hop),
            format!("r {}:0 -> route bang float symbol:0", hop),
            "route bang float symbol:0 -> print r:0".to_string(),
            "r foo:0 -> print c:0".to_string(),
        ] {
            assert!(w.contains(&want), "{:?}: {:?}", want, w);
        }
        // the load-time receive is the newest binding of `foo`: after the `[r foo]` the patch makes at creation
        let mine = p
            .edges
            .iter()
            .find(|e| p.node(e.dst_node).map(name) == Some(format!("s {}", hop)))
            .map(|e| e.src_node)
            .expect("the load-time receive");
        let s = p.nesting.get(&mine).map(|(_, s)| *s).unwrap_or(mine);
        assert!(s > serial(&p, "print c"), "{:?}", p.nesting);
        // the symbol message's wire ends at the sub-patch's idle inlet
        assert!(
            !w.iter().any(|x| x.starts_with("msg symbol foo")),
            "{:?}",
            w
        );
    }
}

#[test]
fn a_two_name_receiver_set_at_load_binds_the_symbol_alone() {
    let d = dir("fold2", &[("root.pd", &load_set("else/receiver a b", ""))]);
    for m in PD_MODES {
        let p = ok(&d, m);
        let r = receives(&p);
        assert!(!r.iter().any(|n| n == "a" || n == "b"), "{:?}", r);
        assert_eq!(r.iter().filter(|n| *n == "foo").count(), 2, "{:?}", r);
    }
}

#[test]
fn a_local_receiver_set_at_load_takes_its_canvas_prefix() {
    // two instances, each a `-local` receiver set to `q` at load beside a `-local` sender of `q`
    let abs = format!(
        "{C}#X obj 0 0 loadbang;\n#X msg 0 30 symbol q;\n#X obj 0 60 else/receiver -local a;\n\
         #X obj 0 90 print r;\n#X obj 100 0 else/sender -local q;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let d = dir(
        "foldlocal",
        &[
            (
                "root.pd",
                &format!("{C}#X obj 0 0 pef_l;\n#X obj 0 30 pef_l;\n"),
            ),
            ("pef_l.pd", &abs),
        ],
    );
    for m in PD_MODES {
        let p = ok(&d, m);
        let w = wires(&p);
        let mut bound: Vec<String> = (0..2)
            .map(|k| {
                let hop = elsenames::load_bind_hop(k);
                let tail = format!(" -> s {}:0", hop);
                let x = w
                    .iter()
                    .find(|x| x.ends_with(&tail))
                    .unwrap_or_else(|| panic!("{:?}", w));
                x.strip_prefix("r ")
                    .and_then(|x| x.strip_suffix(&format!(":0{}", tail)))
                    .expect("r <name>")
                    .to_string()
            })
            .collect();
        bound.sort();
        let mut s: Vec<String> = sends(&p)
            .into_iter()
            .filter(|n| n.starts_with(".x"))
            .collect();
        s.sort();
        assert_eq!(bound, s, "each instance's sender meets its own receiver");
        assert_ne!(bound[0], bound[1]);
        assert!(bound.iter().all(|n| n.ends_with("-q")), "{:?}", bound);
    }
}

#[test]
fn a_symbol_set_twice_or_at_run_time_is_refused_as_a_rebind() {
    // twice: both trigger outlets into the symbol message
    let twice = format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 t b b;\n#X msg 0 60 symbol foo;\n#X obj 0 90 else/receiver a;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n"
    );
    // at run time: from a receive
    let rt = format!(
        "{C}#X obj 0 0 r go;\n#X msg 0 30 symbol foo;\n#X obj 0 60 else/receiver a;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    // two symbols, each once at load
    let two = format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 t b b;\n#X msg 0 60 symbol foo;\n#X msg 100 60 symbol bar;\n\
         #X obj 0 90 else/receiver a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n\
         #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n"
    );
    for (tag, t) in [("twice", twice), ("rt", rt), ("two", two)] {
        let d = dir(&format!("rebind_{}", tag), &[("root.pd", &t)]);
        for m in PD_MODES {
            let e = refused(&d, m);
            assert!(
                e.contains("[else-receiver-rebind]") || e.contains("gets `symbol "),
                "{}",
                e
            );
            assert!(e.contains("`receiver_proxy_symbol`"), "{}: {}", tag, e);
            assert_eq!(e.matches("error:").count(), 1, "{}: {}", tag, e);
        }
    }
}

#[test]
fn a_receiver_fed_another_message_at_load_keeps_its_refusal() {
    for msg in ["list foo bar", "clear", "bang", "learn", "forget", "symbol"] {
        let t = format!(
            "{C}#X obj 0 0 loadbang;\n#X msg 0 30 {msg};\n#X obj 0 60 else/receiver a;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        );
        let d = dir("other", &[("root.pd", &t)]);
        for m in PD_MODES {
            let e = refused(&d, m);
            assert!(e.contains("`receiver_proxy_*`"), "{}: {}", msg, e);
            assert_eq!(e.matches("error:").count(), 1, "{}: {}", msg, e);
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
