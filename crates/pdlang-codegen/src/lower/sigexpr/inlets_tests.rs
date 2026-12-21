//! The pd-mode `expr~` inlet rewrite ([`pd_sig_expr_inlets`]): what it does to the box and the edges, and what it
//! leaves alone.
use super::*;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

fn parsed(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `osc~ 1 -> expr~ BOX -> dac~`, with `msg 0.5` into inlet 1 and `msg 2` into inlet 2 (nodes 0 `osc~`, 1 the
/// `expr~`, 2 `dac~`, 3 / 4 the message boxes).
fn patch(expr_box: &str, mode: CompatMode) -> Patch {
    parsed(
        &format!(
            "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1;\n#X obj 10 40 {};\n#X obj 10 70 dac~;\n\
             #X msg 100 10 0.5;\n#X msg 150 10 2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 1 1;\n#X connect 4 0 1 2;\n",
            expr_box
        ),
        mode,
    )
}

fn text_of(p: &Patch, i: usize) -> String {
    let n = p.node(NodeId::from_untyped(i)).expect("node");
    if n.body.is_empty() {
        n.args
            .iter()
            .map(|a| match a {
                Arg::Num(x) => format!("{}", x),
                Arg::Sym(s) => s.clone(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        n.body.join(" ")
    }
}

#[test]
fn message_fed_inlets_get_a_sig_and_a_vector_operand_f_reads_as_v() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = patch("expr~ ($v1<$v2)*$f3", mode);
        let q = pd_sig_expr_inlets(&p);
        assert!(text_of(&q, 1).contains("$v3") && !text_of(&q, 1).contains("$f3"));
        let sigs: Vec<usize> = q
            .nodes
            .iter()
            .filter(|n| n.name == "sig~")
            .map(|n| n.index.untyped())
            .collect();
        assert_eq!(sigs.len(), 2, "{:?}", mode);
        assert_eq!(
            q.tabosc_scalar_sigs
                .iter()
                .map(|n| n.untyped())
                .collect::<Vec<_>>(),
            sigs
        );
        for (k, msg) in [(1usize, 3usize), (2, 4)] {
            let into: Vec<usize> = q
                .edges
                .iter()
                .filter(|e| e.dst_node == NodeId::new(1) && e.dst_inlet == InletIdx::new(k))
                .map(|e| e.src_node.untyped())
                .collect();
            assert_eq!(into.len(), 1);
            assert!(sigs.contains(&into[0]));
            assert!(q
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::from_untyped(msg)
                    && e.dst_node == NodeId::from_untyped(into[0])
                    && e.dst_inlet == InletIdx::new(0)));
        }
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    let p = patch("expr~ ($v1<$v2)*$f3", CompatMode::Hvcc);
    let q = pd_sig_expr_inlets(&p);
    assert_eq!(
        (q.nodes.len(), q.edges.len()),
        (p.nodes.len(), p.edges.len())
    );
    assert_eq!(text_of(&q, 1), text_of(&p, 1));
}

#[test]
fn a_scalar_f_or_an_i_gets_a_sig_and_keeps_its_text() {
    // A `$f` read in a scalar subtree, an `if` condition, a function argument or as a unary operand, and any `$i`:
    // each fed inlet gets its `sig~`, the text stays (the lowering reads the `$f` / `$i` as a scalar).
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for b in [
            "expr~ $v1*($f3+1)+$v2",
            "expr~ $v2+if($f3, $v1, 0)",
            "expr~ $v2*abs($f3)",
            "expr~ $v2*-$f3",
            "expr~ $v2*$i3",
        ] {
            let p = patch(b, mode);
            let q = pd_sig_expr_inlets(&p);
            assert_eq!(sigs_into(&p, &q), vec![1, 2], "{:?} {}", mode, b);
            assert_eq!(text_of(&q, 1), text_of(&p, 1), "{}", b);
        }
    }
}

/// The `sig~` nodes `q` has in front of inlets of node 1 (inlet, the `sig~`), checking each takes the message edges
/// that went into that inlet and is listed in `tabosc_scalar_sigs`.
fn sigs_into(p: &Patch, q: &Patch) -> Vec<usize> {
    let mut out = Vec::new();
    for e in q.edges.iter().filter(|e| e.dst_node == NodeId::new(1)) {
        let s = q.node(e.src_node).expect("source");
        if s.name != "sig~" || p.node(e.src_node).is_some() {
            continue;
        }
        assert!(q.tabosc_scalar_sigs.contains(&s.index));
        let before: Vec<usize> = p
            .edges
            .iter()
            .filter(|x| x.dst_node == NodeId::new(1) && x.dst_inlet == e.dst_inlet)
            .map(|x| x.src_node.untyped())
            .collect();
        let now: Vec<usize> = q
            .edges
            .iter()
            .filter(|x| x.dst_node == s.index)
            .map(|x| x.src_node.untyped())
            .collect();
        assert_eq!(before, now, "inlet {}", e.dst_inlet);
        out.push(e.dst_inlet.index());
    }
    out.sort_unstable();
    out
}

#[test]
fn fexpr_f_i_and_x_inlets_fed_floats_get_a_sig_and_keep_their_text() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (b, want) in [
            ("fexpr~ \\$x1 * \\$f2 + \\$i3", vec![1usize, 2]),
            ("fexpr~ \\$x1 + \\$x2 - \\$y1 * 0.5", vec![1]),
            ("fexpr~ \\$x1 * \\$f3", vec![2]),
        ] {
            let p = patch(b, mode);
            let q = pd_sig_expr_inlets(&p);
            assert_eq!(sigs_into(&p, &q), want, "{:?} {}", mode, b);
            assert_eq!(text_of(&q, 1), text_of(&p, 1), "{}", b);
        }
        // A float into the main inlet (nothing else there).
        let p = parsed(
            "#N canvas 0 0 450 300 12;\n#X msg 10 10 0.5;\n#X obj 10 40 fexpr~ \\$x1 + \\$y1 * 0.5;\n\
             #X obj 10 70 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert_eq!(sigs_into(&p, &pd_sig_expr_inlets(&p)), vec![0]);
    }
}

#[test]
fn fexpr_boxes_kept_as_they_are() {
    // Each box below keeps its nodes, edges and text (the `fexpr~` checks then refuse it).
    let same = |p: &Patch, b: &str| {
        let q = pd_sig_expr_inlets(p);
        assert_eq!(
            (q.nodes.len(), q.edges.len()),
            (p.nodes.len(), p.edges.len()),
            "{}",
            b
        );
        assert_eq!(text_of(&q, 1), text_of(p, 1), "{}", b);
    };
    // A `$f` / `$i` whose number the box also reads as `$x` / `$y`; hvcc mode.
    for b in [
        "fexpr~ \\$x1 + \\$f2 * \\$x2",
        "fexpr~ \\$x1 + \\$i2 + \\$y2",
    ] {
        same(&patch(b, CompatMode::Libpd), b);
    }
    same(
        &patch("fexpr~ \\$x1 * \\$f2 + \\$i3", CompatMode::Hvcc),
        "hvcc",
    );
    // A `$f` inlet a non-float message or a signal reaches.
    for (src, b) in [
        ("msg clear", "fexpr~ \\$x1 * \\$f2"),
        ("osc~ 2", "fexpr~ \\$x1 * \\$f2"),
        ("osc~ 2", "fexpr~ \\$x1 * \\$i2"),
    ] {
        let p = parsed(
            &format!(
                "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1;\n#X obj 10 40 {};\n#X obj 10 70 dac~;\n\
                 #X obj 100 10 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n",
                b, src
            ),
            CompatMode::Libpd,
        );
        same(&p, src);
    }
    // An `$x` inlet that takes a signal and a float gets no `sig~` (the `fexpr~` check refuses the message).
    let p = parsed(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1;\n#X obj 10 40 fexpr~ \\$x1 * 2;\n#X obj 10 70 dac~;\n\
         #X msg 100 10 0.5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n",
        CompatMode::Libpd,
    );
    same(&p, "signal and float");
}

#[test]
fn f_to_v_spells_only_the_inlet_named() {
    assert_eq!(f_to_v("\\$f3+\\$f30*$f3", 3), "\\$v3+\\$f30*$v3");
    assert_eq!(f_to_v("$f1", 3), "$f1");
}
