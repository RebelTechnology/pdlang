use super::*;

const B: usize = pdparse::SUB_BASE;

fn load(rel: &str) -> Patch {
    let path = format!(
        "{}/harness/testdata/fm7-cycle71/probes/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        rel
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    )
}

fn reads(p: &Patch) -> Vec<(usize, ReadKind)> {
    let srp = SendRecvPlan::build(p).expect("plans");
    let mut v: Vec<(usize, ReadKind)> = srp.reads.into_iter().collect();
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
        vec![(B + 2, ReadKind::Delayed(B + 1))]
    );
    assert_eq!(
        reads(&load("p71g_sr_sub_dac_write_first.pd")),
        vec![(B + 2, ReadKind::Alias(B + 1))]
    );
    let r = reads(&load("p71h_two_instances_dollar0.pd"));
    assert_eq!(r.len(), 2, "{:?}", r);
    for (ri, k) in r {
        assert_eq!(k, ReadKind::Delayed(ri - 1), "instance read {}", ri);
    }
}

/// The refused shapes keep a cause (C6): an s~ / r~ at the root beside one in a sub-patch, one name in two
/// graphs, two connected s~ of one name in a sub-patch, a sub-patch read reaching an unmodelled leaf.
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
    let e = SendRecvPlan::build(&parse(&root)).unwrap_err();
    assert!(
        e.contains("at the root") && e.contains("their order across graphs is not modelled"),
        "{}",
        e
    );
    let two = format!(
            "{}#N canvas 0 0 100 100 b 0;\n#X obj 0 0 r~ q;\n#X obj 0 30 outlet~;\n#X connect 0 0 1 0;\n\
             #X restore 0 0 pd b;\n#X connect 3 0 2 1;\n",
            base
        );
    let e = SendRecvPlan::build(&parse(&two)).unwrap_err();
    assert!(e.contains("two graphs"), "{}", e);
    let sends = base.replace(
        "#X obj 100 60 outlet~;\n",
        "#X obj 100 60 outlet~;\n#X obj 200 60 s~ q;\n#X connect 0 0 4 0;\n",
    );
    let e = SendRecvPlan::build(&parse(&sends)).unwrap_err();
    assert!(e.contains("2 connected s~"), "{}", e);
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
        e.contains("sends a message out of it on the path of a signal `r~`"),
        "{}",
        e
    );
}

/// FascinationMachine V's birds (used in place, read-only; skipped where the corpus is absent): its `$0-modall`
/// read resolves to the PREVIOUS sample, as hvcc's generated C orders it (varread at the loop's start, varwrite
/// later; predicted.txt ADDENDUM 1).
#[test]
fn fm_v_birds_read_first() {
    let fm = std::env::var("PDLANG_FM_SRC").unwrap_or_else(|_| {
        "/work/crew/workspace/owl-patch-repos/FascinationMachine".into()
    });
    let path = format!("{}/FascinationMachineV.pd", fm);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return,
    };
    let p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    );
    assert_eq!(p.node(B + 48).map(|n| n.name.as_str()), Some("s~"));
    assert_eq!(p.node(B + 49).map(|n| n.name.as_str()), Some("r~"));
    assert_eq!(
        HvGraphs::delay(&p).var_read_first(B + 48, B + 49, &[B + 48]),
        Ok(true)
    );
    // Cycle 71 measured SendRecvPlan::build stopping in DelayPlan on pingpong5~'s `line~` -> `delread~`
    // (runtime delay-time messages). Cycle 72 (w1-fm8): that SIGNAL edge is dropped as hvcc drops it (quotes
    // fm8-cycle72 [D2]-[D7]), so the plan builds; the birds read stays the previous sample and both pingpong5~
    // reads keep their creation-argument 100 ms.
    let srp = SendRecvPlan::build(&p).expect("plans");
    assert_eq!(srp.reads.get(&(B + 49)), Some(&ReadKind::Delayed(B + 48)));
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
            (B + 2, ReadKind::Alias(B + 1)),
            (B + 5, ReadKind::Delayed(B + 4))
        ]
    );
    let swapped = plan(&sub("#X obj 200 10 r~ b;\n", 1));
    assert_eq!(
        swapped[1],
        (B + 3, ReadKind::Delayed(B + 2)),
        "{:?}",
        swapped
    );
    assert_eq!(
        swapped[2],
        (B + 6, ReadKind::Delayed(B + 5)),
        "{:?}",
        swapped
    );
}
