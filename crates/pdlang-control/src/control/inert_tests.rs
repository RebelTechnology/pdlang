//! Unconnected inert boxes (classes.rs `dropped_box`, desugar.rs `drop_inert_boxes`): a box the class check would
//! refuse is dropped with a `dropped-box` warning when it has no connection, no name and no effect without input, in
//! every mode; every other box keeps the result it had. The renders against libpd are the compliance suite's p308
//! rows (tests/patches/vanobj/p308*, tests/cases/vanobj.mk); the driver's tests cover the flags and the unknown classes.
use super::super::desugar::drop_inert_boxes;
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `extra` (node 2) beside an audible `osc~` -> `dac~`, plus the connection lines `wires`, in `mode`.
fn beside(extra: &str, wires: &str, mode: CompatMode) -> Patch {
    let text = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 60 dac~;\n{}\n#X connect 0 0 1 0;\n{}",
        H, extra, wires
    );
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

/// The pass on `p`: the patch it returns and the warnings it raised.
fn drop_pass(p: &Patch) -> (Patch, Vec<Warning>) {
    warn::collect(|| drop_inert_boxes(p.clone()))
}

/// `extra` (node 2, of class `class`) is refused by the class check, then dropped by the pass with one
/// `dropped-box` warning naming it, after which the class check accepts the patch and every other node is unchanged.
fn assert_dropped(extra: &str, class: &str, mode: CompatMode) {
    let p = beside(extra, "", mode);
    assert!(
        check_lowered_classes_env(&p, true, false).is_err(),
        "{mode:?} {extra}: refused before the pass"
    );
    let (q, w) = drop_pass(&p);
    assert_eq!(w.len(), 1, "{mode:?} {extra}: {w:?}");
    assert_eq!(w[0].name, warn::DROPPED_BOX);
    assert_eq!(w[0].node, Some(NodeId::new(2)));
    assert!(
        w[0].starts_with(&format!(
            "control: `{}` (node 2): an unconnected, unnamed ",
            class
        )),
        "{}",
        w[0]
    );
    assert!(
        w[0].ends_with("has no effect without input: dropped"),
        "{}",
        w[0]
    );
    assert_eq!(q.nodes.len(), p.nodes.len());
    assert_eq!(
        (q.nodes[2].kind, q.nodes[2].name.as_str()),
        (NodeKind::Placeholder, "text")
    );
    assert_eq!(q.nodes[..2], p.nodes[..2]);
    assert_eq!(q.edges, p.edges);
    assert_eq!(
        check_lowered_classes_env(&q, true, false),
        Ok(()),
        "{mode:?} {extra}"
    );
}

/// The pass leaves `p` as it is and raises nothing.
fn assert_kept(p: &Patch, what: &str) {
    let (q, w) = drop_pass(p);
    assert!(w.is_empty(), "{what}: {w:?}");
    assert_eq!(&q, p, "{what}");
}

#[test]
fn each_unlowered_inert_class_is_dropped_in_every_mode() {
    for mode in MODES {
        for (extra, class) in [
            ("#X obj 200 10 openpanel;", "openpanel"),
            ("#X obj 200 10 key;", "key"),
            ("#X obj 200 10 pdcontrol;", "pdcontrol"),
            ("#X obj 200 10 env~ 1024;", "env~"),
            ("#X obj 200 10 stdout;", "stdout"),
            ("#X obj 200 10 nosuchclass 3;", "nosuchclass"),
            ("#X obj 200 10 print~ x;", "print~"),
        ] {
            assert_dropped(extra, class, mode);
        }
    }
}

#[test]
fn hvcc_mode_drops_the_classes_only_hvcc_refuses() {
    // libpd / pdlang mode lower `vu` and `switch~` (a reblocking `switch~` is never dropped there): hvcc mode, which
    // refuses both, drops an unconnected, unnamed one.
    let vu = "#X obj 200 10 vu 15 120 empty empty -1 -8 0 10 -66577 -1 1 0;";
    assert_dropped(vu, "vu", CompatMode::Hvcc);
    assert_dropped("#X obj 200 10 switch~ 64;", "switch~", CompatMode::Hvcc);
    // A table reader binds no name (hvcc knows `tabread`, pdlang's hvcc mode does not lower it).
    assert_dropped("#X obj 200 10 tabread tt;", "tabread", CompatMode::Hvcc);
    for mode in PD_MODES {
        assert_kept(&beside(vu, "", mode), "vu");
        assert_kept(&beside("#X obj 200 10 switch~ 64;", "", mode), "switch~");
    }
}

#[test]
fn an_unnamed_old_dial_is_dropped_in_the_pd_modes() {
    for mode in PD_MODES {
        // ELSE's popmenu (not lowered in the pd modes) with no names: dropped
        assert_dropped(
            "#X obj 200 10 else/popmenu 128 16 12 #ffffff #000000 0 empty empty;",
            "else/popmenu",
            mode,
        );
        assert_dropped(
            "#X obj 200 10 hdl 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0;",
            "hdl",
            mode,
        );
    }
}

/// An atom box whose record the front end keeps (its atoms in `body`): dropped when unnamed, kept when it names a
/// receive or a send, kept when its atoms are not known (an empty body).
#[test]
fn an_atom_record_is_dropped_only_when_its_names_are_known_to_be_empty() {
    let lb = |body: &[&str]| {
        let mut p = beside("#X obj 200 10 print~ x;", "", CompatMode::Libpd);
        p.nodes[2] = Node {
            index: NodeId::new(2),
            kind: NodeKind::Placeholder,
            name: "listbox".to_string(),
            args: Vec::new(),
            body: body.iter().map(|s| s.to_string()).collect(),
        };
        p
    };
    for mode in MODES {
        let mut p = lb(&["20", "0", "0", "0", "-", "-", "-", "0"]);
        p.compat = mode;
        let (q, w) = drop_pass(&p);
        assert_eq!(w.len(), 1, "{mode:?}: {w:?}");
        assert_eq!(
            w[0].text,
            "control: `listbox` (node 2): an unconnected, unnamed `#X listbox` record has no effect without input: \
             dropped"
        );
        assert_eq!(q.nodes[2].name, "text");
        for (body, what) in [
            (
                &["20", "0", "0", "0", "-", "foo", "-", "0"][..],
                "a receive name",
            ),
            (
                &["20", "0", "0", "0", "-", "-", "bar", "0"][..],
                "a send name",
            ),
            (
                &["20", "0", "0", "0", "-", "-foo", "-", "0"][..],
                "an escaped receive name",
            ),
            (&[][..], "unknown atoms"),
        ] {
            let mut p = lb(body);
            p.compat = mode;
            assert_kept(&p, what);
        }
    }
    // A named `floatatom`: the refusal stands.
    for mode in MODES {
        assert_kept(
            &beside("#X floatatom 200 50 5 0 0 0 - fa - 0;", "", mode),
            "named floatatom",
        );
    }
}

#[test]
fn a_named_or_connected_or_containing_box_keeps_its_result() {
    for mode in MODES {
        for (extra, what) in [
            ("#X obj 200 10 clone nosuchabs 4;", "clone"),
            ("#X obj 200 10 netreceive 3000;", "netreceive"),
            ("#X obj 200 10 catch~ bus;", "catch~ NAME"),
            ("#X obj 200 10 r~ bus;", "r~ NAME"),
            ("#X obj 200 10 namecanvas c;", "namecanvas"),
            // It writes its (silent) input into its table every block.
            ("#X obj 200 10 tabsend~ tt;", "tabsend~"),
            (
                "#X obj 200 10 hradio 15 1 0 8 empty rcv empty 0 -8 0 10 #fcfcfc #000000 #000000 0;",
                "named hradio",
            ),
            (
                "#X obj 200 10 bng 15 250 50 0 snd empty empty 17 7 0 10 #fcfcfc #000000 #000000;",
                "named bng",
            ),
            (
                "#X obj 200 10 else/popmenu 128 16 12 #ffffff #000000 0 pm_r pm_s;",
                "named else/popmenu",
            ),
        ] {
            assert_kept(&beside(extra, "", mode), what);
        }
        // Connected (into the dac~, or fed by the osc~): kept, so the class check refuses it as before.
        for (extra, wires) in [
            ("#X obj 200 10 openpanel;", "#X connect 2 0 1 1;\n"),
            ("#X obj 200 10 env~;", "#X connect 0 0 2 0;\n"),
            ("#X obj 200 10 nosuchclass;", "#X connect 2 0 1 0;\n"),
        ] {
            let p = beside(extra, wires, mode);
            assert_kept(&p, extra);
            assert!(
                check_lowered_classes_env(&p, true, false).is_err(),
                "{mode:?} {extra}"
            );
        }
        // A box the class check accepts is never the pass's: an unconnected `print`, `metro`, `osc~`.
        for extra in [
            "#X obj 200 10 print p;",
            "#X obj 200 10 metro 100;",
            "#X obj 200 10 osc~ 3;",
        ] {
            assert_kept(&beside(extra, "", mode), extra);
        }
    }
    // The pd modes: `block~` reblocks its canvas, a named `value` / `table` / `delwrite~` binds its name.
    for mode in PD_MODES {
        for extra in [
            "#X obj 200 10 block~ 128;",
            "#X obj 200 10 value v;",
            "#X obj 200 10 table t 10;",
            "#X obj 200 10 delwrite~ d 100;",
        ] {
            assert_kept(&beside(extra, "", mode), extra);
        }
    }
}

#[test]
fn an_unconnected_box_in_a_sub_patch_is_dropped_by_its_node() {
    let text = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 60 dac~;\n#N canvas 0 0 300 200 sub 0;\n#X obj 10 10 key;\n\
         #X restore 200 100 pd sub;\n#X connect 0 0 1 0;\n",
        H
    );
    for mode in MODES {
        let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
        p.compat = mode;
        let (q, w) = drop_pass(&p);
        assert_eq!(w.len(), 1, "{mode:?}: {w:?}");
        assert!(w[0].starts_with("control: `key` (node "), "{}", w[0]);
        assert_eq!(
            check_lowered_classes_env(&q, true, false),
            Ok(()),
            "{mode:?}"
        );
    }
}
