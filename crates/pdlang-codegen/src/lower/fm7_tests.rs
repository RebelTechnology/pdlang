use super::*;
use pdlang_front::ids::NodeId;

const B: usize = pdparse::SUB_BASE;

fn load(rel: &str) -> Patch {
    let path = format!("{}/testdata/fm7/probes/{}", env!("CARGO_MANIFEST_DIR"), rel);
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    )
}

fn reads(p: &Patch) -> Vec<(NodeId, ReadKind)> {
    let srp = SendRecvPlan::build(p).expect("plans");
    let mut v: Vec<(NodeId, ReadKind)> = srp.reads.into_iter().collect();
    v.sort_by_key(|x| x.0);
    v
}

/// p71f: outlet~ (a kept IR leaf) reaches the read first -> the previous sample; p71g: only a dac~ (replaced by
/// reduce, after the remap's varwrite) reaches it -> the current sample; p71h: two `$0` instances, each its own
/// var in its own graph, both read first.
#[test]
fn sub_graph_read_order_probes() {
    assert_eq!(
        reads(&load("p71f_sr_sub_read_first.pd")),
        vec![(NodeId::new(B + 2), ReadKind::Delayed(NodeId::new(B + 1)))]
    );
    assert_eq!(
        reads(&load("p71g_sr_sub_dac_write_first.pd")),
        vec![(NodeId::new(B + 2), ReadKind::Alias(NodeId::new(B + 1)))]
    );
    let r = reads(&load("p71h_two_instances_dollar0.pd"));
    assert_eq!(r.len(), 2, "{:?}", r);
    for (ri, k) in r {
        assert_eq!(
            k,
            ReadKind::Delayed(NodeId::new(ri.index() - 1)),
            "instance read {}",
            ri
        );
    }
}

/// The refused shapes keep a cause: a read and its send in two graphs first reached from one leaf, two connected
/// s~ of one name in a sub-patch, a sub-patch read reaching an unmodelled leaf. An `r~` at the root beside sends and
/// receives in a sub-patch is planned on its own (here: no send of its name, the read's own error).
#[test]
fn sub_graph_refusals() {
    let base = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n#N canvas 0 0 300 200 sr 0;\n\
            #X obj 10 10 inlet~;\n#X obj 10 60 s~ q;\n#X obj 100 10 r~ q;\n#X obj 100 60 outlet~;\n\
            #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X restore 10 50 pd sr;\n#X obj 10 90 dac~;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let parse = |t: &str| {
        pdlang_front::pdparse::hvcc_mode(
            pdlang_front::pdtree::parse_patch_file("t.pd", t).expect("parses"),
        )
    };
    let root = base.replace(
        "#X obj 10 90 dac~;\n",
        "#X obj 10 90 dac~;\n#X obj 200 10 r~ z;\n",
    );
    let plan = SendRecvPlan::build(&parse(&root)).expect("plans");
    assert!(
        matches!(plan.reads.get(&NodeId::new(3)), Some(ReadKind::Error(e)) if e.text().contains("has no connected s~")),
        "{:?}",
        plan.reads
    );
    assert_eq!(
        plan.reads.get(&(NodeId::new(B + 2))),
        Some(&ReadKind::Delayed(NodeId::new(B + 1)))
    );
    // `pd b`'s `r~ q` and `pd sr`'s `s~ q`: both sub-patches feed the root `dac~`, the one leaf that places them.
    let two = format!(
            "{}#N canvas 0 0 100 100 b 0;\n#X obj 0 0 r~ q;\n#X obj 0 30 outlet~;\n#X connect 0 0 1 0;\n\
             #X restore 0 0 pd b;\n#X connect 3 0 2 1;\n",
            base
        );
    let e = SendRecvPlan::build(&parse(&two)).unwrap_err();
    assert_eq!(
        e.text(),
        format!(
            "r~ (node {}) `q`: its signal send `s~` (node {}) is in another graph, and hvcc's order of the two is \
             not proven: `sub-canvas 2` and `sub-canvas 1` (a signal receive and a send of its name) are first \
             reached from the same leaf: their order depends on hvcc's connection order there, which is not \
             modelled",
            2 * B,
            B + 1
        )
    );
    let sends = base.replace(
        "#X obj 100 60 outlet~;\n",
        "#X obj 100 60 outlet~;\n#X obj 200 60 s~ q;\n#X connect 0 0 4 0;\n",
    );
    let e = SendRecvPlan::build(&parse(&sends)).unwrap_err();
    assert!(e.text().contains("2 connected s~"), "{}", e);
    let ext = base
        .replace(
            "#X obj 100 60 outlet~;\n",
            "#X obj 100 60 snapshot~;\n#X obj 100 90 outlet;\n#X connect 3 0 4 0;\n",
        )
        .replace(
            "#X connect 1 0 2 0;\n",
            "#X obj 10 120 print;\n#X connect 1 0 3 0;\n",
        );
    let e = SendRecvPlan::build(&parse(&ext)).unwrap_err();
    assert!(
        e.text()
            .contains("sends a message out of it on the path of a signal `r~`"),
        "{}",
        e
    );
}

/// `$PDLANG_FM_SRC/<file>` in the FascinationMachine checkout, `None` when the variable is unset.
fn fm_path(file: &str) -> Option<String> {
    std::env::var("PDLANG_FM_SRC")
        .ok()
        .map(|fm| format!("{fm}/{file}"))
}

/// FascinationMachine V's birds (used in place, read-only; skipped where the corpus is absent): its `$0-modall`
/// read resolves to the PREVIOUS sample, as hvcc's generated C orders it (varread at the loop's start, varwrite
/// later).
#[test]
fn fm_v_birds_read_first() {
    let Some(path) = fm_path("FascinationMachineV.pd") else {
        return;
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return,
    };
    let p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    );
    assert_eq!(
        p.node(NodeId::new(B + 48)).map(|n| n.name.as_str()),
        Some("s~")
    );
    assert_eq!(
        p.node(NodeId::new(B + 49)).map(|n| n.name.as_str()),
        Some("r~")
    );
    assert_eq!(
        HvGraphs::delay(&p).var_read_first(
            NodeId::new(B + 48),
            NodeId::new(B + 49),
            &[NodeId::new(B + 48)]
        ),
        Ok(true)
    );
    // pingpong5~'s `line~` -> `delread~` (runtime delay-time messages): that SIGNAL edge is dropped as hvcc
    // drops it (`HIrInlet.get_ir_on_message` in hvcc's source), so the plan builds; the birds read stays
    // the previous sample and both pingpong5~
    // reads keep their creation-argument 100 ms.
    let srp = SendRecvPlan::build(&p).expect("plans");
    assert_eq!(
        srp.reads.get(&(NodeId::new(B + 49))),
        Some(&ReadKind::Delayed(NodeId::new(B + 48)))
    );
    assert_eq!(srp.delay.readers.len(), 2);
    assert!(srp.delay.readers.iter().all(|r| r.rms == 100.0));
}

/// Connected sends of two names in one sub-patch: hvcc's remap order writes the vars in the order their names first
/// appear. `r~ a` feeds only `s~ b`, so `s~ b`'s var write is the leaf that places the read: after `s~ a`'s write
/// when `a` appears first (the current sample), before it when `b` does (an idle `r~ b` first: the previous one).
#[test]
fn two_send_names_in_one_sub_patch_take_the_remap_order() {
    let sub = |head: &str, k: usize| {
        let o = |i: usize| i + k;
        format!(
            "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 s 0;\n{head}#X obj 10 10 osc~ 220;\n\
             #X obj 10 40 s~ a;\n#X obj 10 70 r~ a;\n#X obj 10 100 *~ 0.5;\n#X obj 10 130 s~ b;\n\
             #X obj 100 70 r~ b;\n#X obj 100 100 outlet~;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n\
             #X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X restore 10 10 pd s;\n#X obj 10 40 dac~;\n\
             #X connect 0 0 1 0;\n",
            o(0),
            o(1),
            o(2),
            o(3),
            o(3),
            o(4),
            o(5),
            o(6)
        )
    };
    let plan = |t: &str| {
        reads(&pdlang_front::pdparse::hvcc_mode(
            pdlang_front::pdtree::load_patch_file("t.pd", t).expect("loads"),
        ))
    };
    assert_eq!(
        plan(&sub("", 0)),
        vec![
            (NodeId::new(B + 2), ReadKind::Alias(NodeId::new(B + 1))),
            (NodeId::new(B + 5), ReadKind::Delayed(NodeId::new(B + 4)))
        ]
    );
    let swapped = plan(&sub("#X obj 200 10 r~ b;\n", 1));
    assert_eq!(
        swapped[1],
        (NodeId::new(B + 3), ReadKind::Delayed(NodeId::new(B + 2))),
        "{:?}",
        swapped
    );
    assert_eq!(
        swapped[2],
        (NodeId::new(B + 6), ReadKind::Delayed(NodeId::new(B + 5))),
        "{:?}",
        swapped
    );
}

/// A suite patch of `tests/cases/hvbus.mk`, loaded in hvcc mode.
fn hvbus(name: &str) -> Patch {
    let path = format!(
        "{}/tests/patches/hvbus/{}.pd",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        name
    );
    let text = std::fs::read_to_string(&path).expect("patch");
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    )
}

/// A read and its send in different graphs take hvcc's order in their nearest common graph (each send's var write a
/// leaf of its graph after the kept objects, a sub-patch running at its place): a root `r~` placed by the root `dac~`
/// reads after a sub-patch's write (hvbus-root, e71b's shape), one feeding a sub-patch placed before the writing one
/// reads first (hvbus-early); a `catch~` placed between two throwing sub-patches mixes the first throw's current sample
/// with the second's previous one (hvbus-mix); a root `s~` read in a sub-patch that is a kept leaf of the root is read
/// before the root's var write (hvbus-names). The suite rows judge each against hvcc's C.
#[test]
fn reads_across_graphs_take_hvccs_order() {
    assert_eq!(
        reads(&hvbus("hvbus-root")),
        vec![(NodeId::new(1), ReadKind::Alias(NodeId::new(B + 1)))]
    );
    assert_eq!(
        reads(&hvbus("hvbus-early")),
        vec![(NodeId::new(1), ReadKind::Delayed(NodeId::new(2 * B + 1)))]
    );
    assert_eq!(
        reads(&hvbus("hvbus-throw")),
        vec![(NodeId::new(1), ReadKind::Alias(NodeId::new(B + 1)))]
    );
    assert_eq!(
        reads(&hvbus("hvbus-mix")),
        vec![(
            NodeId::new(1),
            ReadKind::Mix(vec![
                (NodeId::new(B + 1), false),
                (NodeId::new(3 * B + 1), true)
            ])
        )]
    );
    assert_eq!(
        reads(&hvbus("hvbus-names")),
        vec![
            (NodeId::new(1), ReadKind::Alias(NodeId::new(B + 1))),
            (NodeId::new(2), ReadKind::Alias(NodeId::new(B + 3))),
            (NodeId::new(2 * B), ReadKind::Delayed(NodeId::new(5)))
        ]
    );
}

/// An `s~` that ends a delay-line read's path inside a signal sub-patch is hvcc's `__varwrite~f` there: a leaf after
/// the graph's kept `delwrite~`, so the line is written before it is read (hvbus-bell). The var leaves follow
/// `remap_send_receive`'s order: names by their first object in file order, a sub-patch's boxes at its place.
#[test]
fn a_send_leaf_orders_a_sub_patch_delay_line() {
    let p = hvbus("hvbus-bell");
    let srp = SendRecvPlan::build(&p).expect("plans");
    assert_eq!(
        srp.delay.hv_seq,
        Some(vec![DelOp::Write(0), DelOp::Read(NodeId::new(B + 4))])
    );
    assert_eq!(
        srp.reads.get(&NodeId::new(1)),
        Some(&ReadKind::Alias(NodeId::new(B + 5)))
    );
    let hg = HvGraphs::delay(&p);
    assert_eq!(hg.before(NodeId::new(B + 3), NodeId::new(B + 4)), Ok(true));
    assert_eq!(
        hv_remap_order(&hvbus("hvbus-names")),
        vec![NodeId::new(B + 1), NodeId::new(B + 3), NodeId::new(5)]
    );
    // The feedback bus in one sub-patch: the `delwrite~` leaf reaches the `r~`, which reads the previous sample.
    let echo = SendRecvPlan::build(&hvbus("hvbus-echo")).expect("plans");
    assert_eq!(
        echo.reads.get(&NodeId::new(B)),
        Some(&ReadKind::Delayed(NodeId::new(B + 6)))
    );
}

/// An `r~` with two sends in other graphs, one written before it and one after, is refused with its cause.
#[test]
fn a_read_of_two_sends_across_graphs_with_one_delayed_is_refused() {
    let t = std::fs::read_to_string(format!(
        "{}/tests/patches/hvbus/hvbus-mix.pd",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../..")
    ))
    .expect("patch")
    .replace("throw~ mix", "s~ mix")
    .replace("catch~ mix", "r~ mix");
    let p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("t.pd", &t).expect("loads"),
    );
    assert_eq!(
        SendRecvPlan::build(&p).unwrap_err().text(),
        "r~ (node 1) `mix` has 2 connected signal sends, one in another graph: only one, or two whose current \
         samples it sums, is modelled"
    );
}
