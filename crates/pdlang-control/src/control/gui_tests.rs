use super::hvcc_test::parse_patch_file;
use super::*;
use pdlang_front::ids::NodeId;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}
const HSL: &str = "hsl 128 15 0 127 0 0";
const TAIL: &str = "empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";

fn class(p: &Patch, i: usize) -> (NodeKind, String, Vec<Arg>) {
    let n = p.node(NodeId::from_untyped(i)).expect("node");
    (n.kind, n.name.clone(), n.args.clone())
}

/// floatatom -> `f`, the float-bodied IEM GUIs -> `float 0`; the generated sends come first,
/// then the receives, each in object order, wired after every `#X connect`.
#[test]
fn floatatom_and_iem_become_their_library_body() {
    let p = pp(&format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s in;\n\
             #X floatatom 0 0 5 0 0 0 - in out;\n#X obj 0 0 {} out2 in2 {};\n\
             #X obj 0 0 s in2;\n#X obj 0 0 print p;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 5 0;\n#X connect 3 0 6 0;\n",
        HSL, TAIL
    ));
    assert_eq!(
        p.node(NodeId::new(3)).unwrap().body[5..7],
        ["in".to_string(), "out".to_string()]
    );
    let d = desugar_gui(&p);
    assert_eq!(class(&d, 3), (NodeKind::Object, "f".into(), vec![]));
    assert_eq!(
        class(&d, 4),
        (NodeKind::Object, "float".into(), vec![Arg::Num(0.0)])
    );
    let added: Vec<(String, Vec<Arg>)> = d.nodes[7..]
        .iter()
        .map(|n| (n.name.clone(), n.args.clone()))
        .collect();
    let s = |x: &str| vec![Arg::Sym(x.to_string())];
    assert_eq!(
        added,
        vec![
            ("send".into(), s("out")),
            ("send".into(), s("out2")),
            ("receive".into(), s("in")),
            ("receive".into(), s("in2")),
        ]
    );
    let tail: Vec<(usize, usize)> = d.edges[p.edges.len()..]
        .iter()
        .map(|e| (e.src_node.untyped(), e.dst_node.untyped()))
        .collect();
    assert_eq!(tail, vec![(3, 7), (4, 8), (9, 3), (10, 4)]);
    assert_eq!(&d.edges[..p.edges.len()], &p.edges[..]);
}

/// A shape whose hvcc reading is not proven is left exactly as it was (its refusal is kept).
#[test]
fn unproven_shapes_are_left_alone() {
    let same = |t: &str| {
        let p = pp(t);
        assert_eq!(desugar_gui(&p), p, "{}", t);
    };
    // a receive name with no in-patch sender on a GUI whose value never leaves it (no outgoing connection, no send
    // name); with one, every value GUI is a host receiver (hostfed_gui_tests)
    same(&format!("#X obj 0 0 {} empty rx {};\n", HSL, TAIL));
    same("#X obj 0 0 bng 15 250 50 0 empty rx empty 17 7 0 10 -1 -1 -1;\n");
    // a numeric / `$` name
    same(&format!(
        "#X obj 0 0 {} 5 empty {};\n#X obj 0 0 loadbang;\n#X connect 1 0 0 0;\n",
        HSL, TAIL
    ));
    same("#X floatatom 0 0 5 0 0 0 - - \\$1;\n");
    // a second receiver of the name
    same(&format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 s rx;\n#X obj 0 0 {} empty rx {};\n#X obj 0 0 r rx;\n\
             #X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 2 0 4 0;\n",
        HSL, TAIL
    ));
    // a connection to inlet 1; a record too short for pd2hv's index
    same("#X obj 0 0 loadbang;\n#X floatatom 0 0 5 0 0 0 - - -;\n#X connect 0 0 1 1;\n");
    same("#X obj 0 0 loadbang;\n#X floatatom 0 0 5 0 0;\n#X connect 0 0 1 0;\n");
    // send == receive
    same(&format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 s x;\n#X obj 0 0 {} x x {};\n#X connect 0 0 1 0;\n",
        HSL, TAIL
    ));
    // an unnamed bng / tgl keeps its library path untouched
    same(
        "#X obj 0 0 loadbang;\n#X obj 0 0 bng 15 250 50 0 empty empty empty 17 7 0 10 -1 -1 -1;\n\
              #X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    // a connected symbolatom is libs/pd/symbolatom.pd's `__var` in hvcc mode only
    let sa = "#X obj 0 0 loadbang;\n#X symbolatom 0 0 10 0 0 0 - - -;\n#X connect 0 0 1 0;\n";
    let d = desugar_gui(&pp(sa));
    assert_eq!(
        class(&d, 1),
        (NodeKind::Object, "@hv __symatom".into(), vec![])
    );
    // libpd mode: wired to a `print`, so it is not a display box that desugar/neverfire.rs drops with its chain; it
    // is Pd's symbol atom box, a `symbol` box tagged for its expansion
    let mut pd = pp(&format!("{}#X obj 0 0 print s;\n#X connect 1 0 2 0;\n", sa));
    pd.compat = crate::pdparse::CompatMode::Libpd;
    let d = desugar_gui(&pd);
    assert_eq!(class(&d, 1), (NodeKind::Object, "symbol".into(), vec![]));
    assert_eq!(
        d.node(NodeId::new(1)).map(|n| n.body.clone()),
        Some(vec![super::symvals::PD_SYMATOM_TAG.to_string()])
    );
}

/// Inert: FED but its value never leaves -> a comment, its inputs dropped; an unconnected
/// floatatom stays a lowered `f`; an unconnected symbolatom is a comment.
#[test]
fn dead_ends_and_unconnected_atoms() {
    let p = pp(&format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 vradio 15 1 0 8 empty empty empty 0 -8 0 10 -1 -1 -1 0;\n\
             #X floatatom 0 0 5 0 0 0 - - -;\n#X symbolatom 0 0 10 0 0 0 - - -;\n\
             #X obj 0 0 {} empty empty {};\n#X connect 0 0 1 0;\n",
            HSL, TAIL
        ));
    let d = desugar_gui(&p);
    assert_eq!(class(&d, 1), (NodeKind::Placeholder, "text".into(), vec![]));
    assert!(d.edges.is_empty());
    assert_eq!(class(&d, 2), (NodeKind::Object, "f".into(), vec![]));
    assert_eq!(class(&d, 3), (NodeKind::Placeholder, "text".into(), vec![]));
    assert_eq!(class(&d, 4).1, "float");
    assert_eq!(d.nodes.len(), p.nodes.len());
}

/// A NAMED bng / tgl keeps its library expansion: only its names are cleared (they become the
/// generated send / receive); the receive may be fed by another GUI's send.
#[test]
fn named_bng_tgl_names_cleared() {
    let p = pp(
        "#X obj 0 0 loadbang;\n#X obj 0 0 bng 15 250 50 0 b_s empty empty 17 7 0 10 -1 -1 -1;\n\
             #X obj 0 0 tgl 15 0 t_s b_s empty 17 7 0 10 -1 -1 -1 0 1;\n#X obj 0 0 r t_s;\n\
             #X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n",
    );
    let d = desugar_gui(&p);
    let e = Arg::Sym("empty".into());
    assert_eq!(
        (
            d.node(NodeId::new(1)).unwrap().args[4].clone(),
            d.node(NodeId::new(1)).unwrap().args[5].clone()
        ),
        (e.clone(), e.clone())
    );
    assert_eq!(
        (
            d.node(NodeId::new(2)).unwrap().args[2].clone(),
            d.node(NodeId::new(2)).unwrap().args[3].clone()
        ),
        (e.clone(), e)
    );
    let names: Vec<&str> = d.nodes[5..].iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["send", "send", "receive"]);
}
