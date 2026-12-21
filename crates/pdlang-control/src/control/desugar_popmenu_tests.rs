//! `popmenu` / `else/popmenu` in hvcc mode: pd2hv builds both from libs/else/popmenu.pd (`inlet -> float 0 -> outlet`,
//! byte-identical to libs/else/knob.pd at hvcc 6fa166d) and wires its GUI names from `arg_index`'s
//! `"popmenu": (7, 6)` / `"else/popmenu": (7, 6)` (PdParser.py:573-576): the send name is argument 7, the receive name
//! argument 6 (PdParser.py:579-587, `obj_args = line[5:]`). In libpd / pdlang mode both stay as written (ELSE's compiled
//! object), so their "not lowered" refusal is unchanged.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `s rr` -> `popmenu ... rr ss` -> `print P`: the receive name `rr` is argument 6, the send name `ss` argument 7.
fn named(class: &str) -> String {
    format!(
        "#X obj 10 10 loadbang;\n#X msg 10 30 5;\n#X obj 10 50 s rr;\n\
         #X obj 100 10 {} 128 16 12 #ffffff #000000 0 rr ss;\n#X obj 100 50 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        class
    )
}

fn names_of(p: &Patch, class: &str) -> Vec<String> {
    p.nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == class)
        .map(|n| match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            other => panic!("{} without a name: {:?}", class, other),
        })
        .collect()
}

#[test]
fn popmenu_name_indices_are_pd2hvs() {
    let row = GUI_NAME_ARGS.iter().find(|(k, _, _)| *k == "popmenu");
    assert_eq!(
        row,
        Some(&("popmenu", 7, 6)),
        "send index 7, receive index 6"
    );
    assert!(GUI_FLOAT_LIBS.contains(&"popmenu"));
    // knob keeps its own (send 5, receive 6).
    assert_eq!(
        GUI_NAME_ARGS.iter().find(|(k, _, _)| *k == "knob"),
        Some(&("knob", 5, 6))
    );
}

#[test]
fn else_popmenu_is_renamed_in_hvcc_mode_only() {
    for mode in MODES {
        let p = else_knob_as_knob(&pt(&named("else/popmenu"), mode));
        let want = if mode.follows_hvcc() {
            "popmenu"
        } else {
            "else/popmenu"
        };
        assert_eq!(p.nodes[3].name, want, "{:?}", mode);
        // else/knob is renamed in every mode, as before.
        let k = else_knob_as_knob(&pt(
            "#X obj 10 10 else/knob 50 0 127 0 0 empty empty;\n",
            mode,
        ));
        assert_eq!(k.nodes[0].name, "knob", "{:?}", mode);
    }
}

#[test]
fn hvcc_popmenu_becomes_float_with_send_arg7_and_receive_arg6() {
    for class in ["popmenu", "else/popmenu"] {
        let p = desugar_gui(&else_knob_as_knob(&pt(&named(class), CompatMode::Hvcc)));
        let gui = p.node(NodeId::new(3)).expect("the GUI node");
        assert_eq!(gui.name, "float", "{}", class);
        assert!(
            matches!(gui.args.as_slice(), [Arg::Num(v)] if *v == 0.0),
            "{}",
            class
        );
        assert_eq!(names_of(&p, "send"), vec!["ss".to_string()], "{}", class);
        assert_eq!(names_of(&p, "receive"), vec!["rr".to_string()], "{}", class);
        // The generated send is fed from the GUI's outlet 0, the generated receive feeds its inlet 0.
        let send = p
            .nodes
            .iter()
            .find(|n| n.name == "send")
            .expect("send")
            .index;
        let recv = p
            .nodes
            .iter()
            .find(|n| n.name == "receive")
            .expect("receive")
            .index;
        assert!(p.edges.iter().any(|e| e.src_node == NodeId::new(3)
            && e.src_outlet == OutletIdx::new(0)
            && e.dst_node == send));
        assert!(p.edges.iter().any(|e| e.src_node == recv
            && e.dst_node == NodeId::new(3)
            && e.dst_inlet == InletIdx::new(0)));
    }
}

#[test]
fn hvcc_unnamed_popmenu_is_a_plain_float() {
    let body = "#X obj 10 10 loadbang;\n#X msg 10 30 3;\n\
                #X obj 10 50 popmenu 128 16 12 #ffffff #000000 0 empty empty;\n#X obj 10 70 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let p = desugar_gui(&pt(body, CompatMode::Hvcc));
    assert_eq!(p.nodes[2].name, "float");
    assert!(names_of(&p, "send").is_empty() && names_of(&p, "receive").is_empty());
    assert!(ControlPlan::build(&p).is_ok());
}

#[test]
fn hvcc_popmenu_with_unproven_names_is_left_as_written() {
    // A missing name atom (argument 7) or a `$` name is not read: the box keeps its refusal.
    for rec in [
        "popmenu 128 16 12 #ffffff #000000 0 rr",
        "popmenu 128 16 12 #ffffff #000000 0 rr \\$1-s",
    ] {
        let body = format!(
            "#X obj 10 10 {};\n#X obj 10 50 print P;\n#X connect 0 0 1 0;\n",
            rec
        );
        let p = desugar_gui(&pt(&body, CompatMode::Hvcc));
        assert_eq!(p.nodes[0].name, "popmenu", "{}", rec);
        assert_eq!(p.nodes.len(), 2, "{}", rec);
    }
}

#[test]
fn pd_modes_keep_popmenu_as_written() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for class in ["popmenu", "else/popmenu"] {
            let p = desugar_gui(&else_knob_as_knob(&pt(&named(class), mode)));
            assert_eq!(p.nodes[3].name, class, "{:?}", mode);
            assert!(names_of(&p, "send").is_empty(), "{:?} {}", mode, class);
            assert!(names_of(&p, "receive").is_empty(), "{:?} {}", mode, class);
        }
    }
}
