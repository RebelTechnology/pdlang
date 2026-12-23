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
    let n = p.node(NodeId::new(i)).expect("node");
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
            .map(|n| n.index.index())
            .collect();
        assert_eq!(sigs.len(), 2, "{:?}", mode);
        assert_eq!(
            q.tabosc_scalar_sigs
                .iter()
                .map(|n| n.index())
                .collect::<Vec<_>>(),
            sigs
        );
        for (k, msg) in [(1usize, 3usize), (2, 4)] {
            let into: Vec<usize> = q
                .edges
                .iter()
                .filter(|e| e.dst_node == NodeId::new(1) && e.dst_inlet == InletIdx::new(k))
                .map(|e| e.src_node.index())
                .collect();
            assert_eq!(into.len(), 1);
            assert!(sigs.contains(&into[0]));
            assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(msg)
                && e.dst_node == NodeId::new(into[0])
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
            .map(|x| x.src_node.index())
            .collect();
        let now: Vec<usize> = q
            .edges
            .iter()
            .filter(|x| x.dst_node == s.index)
            .map(|x| x.src_node.index())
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

/// `[MSG( -> [t a] -> [BOX] -> dac~` (nodes 0 .. 3).
fn list_into(msg: &str, b: &str, mode: CompatMode) -> Patch {
    parsed(
        &format!(
            "#N canvas 0 0 450 300 12;\n#X msg 10 10 {msg};\n#X obj 10 40 t a;\n#X obj 10 70 {b};\n\
             #X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        ),
        mode,
    )
}

/// The outlet of the hidden `unpack` that reaches the `sig~` in front of each inlet of node 2, by inlet.
fn spread_outlets(q: &Patch) -> Vec<(usize, usize)> {
    let Some(u) = q.nodes.iter().find(|n| n.name == "unpack") else {
        return Vec::new();
    };
    let sigs = q.edges.iter().filter(|e| e.dst_node == NodeId::new(2));
    let mut outs: Vec<(usize, usize)> = sigs
        .flat_map(|s| {
            let into = move |e: &&Edge| e.src_node == u.index && e.dst_node == s.src_node;
            let into = q.edges.iter().filter(into);
            into.map(|e| (s.dst_inlet.index(), e.src_outlet.index()))
        })
        .collect();
    outs.sort_unstable();
    outs
}

#[test]
fn a_list_into_the_main_inlet_is_spread_over_the_boxs_inlets() {
    for (b, inlets) in [
        ("expr~ \\$v1 + \\$f2 * 2", 2),
        ("expr~ \\$v1 * 0.1 + \\$v2 + \\$f3", 3),
        ("fexpr~ \\$x1 * 0.5 + \\$f2", 2),
        ("fexpr~ \\$x1 * 0.5 + \\$x2", 2),
    ] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = pd_sig_expr_inlets(&list_into("0.3 0.25 0.2 9", b, mode));
            let want: Vec<_> = (0..inlets).map(|k| (k, k)).collect();
            assert_eq!(spread_outlets(&q), want, "{mode:?} {b}");
            // One float: no `unpack`.
            let q = pd_sig_expr_inlets(&list_into("0.3", b, mode));
            assert!(q.nodes.iter().all(|n| n.name != "unpack"), "{mode:?} {b}");
        }
        let p = list_into("0.3 0.25 0.2 9", b, CompatMode::Hvcc);
        assert_eq!(pd_sig_expr_inlets(&p), p, "hvcc {b}");
    }
}

/// The method reaches the `fexpr~` from a `list trim`, which its lowering refuses by name, so the message is not lost.
#[test]
fn a_method_beside_a_list_is_not_taken_as_a_float() {
    for msg in ["stop", "set 1", "clear"] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let msg = format!("{msg} \\, 0.3 0.25");
            let q = pd_sig_expr_inlets(&list_into(&msg, "fexpr~ \\$x1 + \\$f2 + \\$y1", mode));
            let into = q.edges.iter().filter(|e| e.dst_node == NodeId::new(2));
            let mut names = into.filter_map(|e| q.node(e.src_node).map(|n| n.name.as_str()));
            assert!(names.any(|n| n == "list"), "{mode:?} {msg}");
        }
    }
}

#[test]
fn a_symbol_atom_of_a_list_posts_the_type_of_its_inlet() {
    for (b, ty) in [
        ("expr~ \\$v1 + \\$v2", "signal"),
        ("expr~ \\$v1 + \\$f2 + \\$v12", "float"),
        ("fexpr~ \\$x1 + \\$x2[-1]", "signal"),
        ("fexpr~ \\$x1 + \\$f2", "float"),
    ] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = pd_sig_expr_inlets(&list_into("0.3 foo", b, mode));
            let line = format!("inlet: expected '{ty}' but got 'symbol'");
            let posts = q.nodes.iter().filter(|n| n.body.join(" ") == line);
            assert_eq!(posts.count(), 1, "{mode:?} {b}");
        }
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
