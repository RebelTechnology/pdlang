//! The pd-mode `expr~` inlet rewrite ([`pd_sig_expr_inlets`]): what it does to the box and the edges, and what it
//! leaves alone.
use super::*;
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
    let n = p.node(i).expect("node");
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
            .map(|n| n.index)
            .collect();
        assert_eq!(sigs.len(), 2, "{:?}", mode);
        assert_eq!(q.tabosc_scalar_sigs, sigs);
        for (k, msg) in [(1usize, 3usize), (2, 4)] {
            let into: Vec<usize> = q
                .edges
                .iter()
                .filter(|e| e.dst_node == 1 && e.dst_inlet == k)
                .map(|e| e.src_node)
                .collect();
            assert_eq!(into.len(), 1);
            assert!(sigs.contains(&into[0]));
            assert!(q
                .edges
                .iter()
                .any(|e| e.src_node == msg && e.dst_node == into[0] && e.dst_inlet == 0));
        }
    }
}

#[test]
fn hvcc_mode_and_a_scalar_f_are_unchanged() {
    let p = patch("expr~ ($v1<$v2)*$f3", CompatMode::Hvcc);
    let q = pd_sig_expr_inlets(&p);
    assert_eq!(
        (q.nodes.len(), q.edges.len()),
        (p.nodes.len(), p.edges.len())
    );
    assert_eq!(text_of(&q, 1), text_of(&p, 1));
    for b in ["expr~ $v1*($f3+1)+$v2", "expr~ $v2+if($f3, $v1, 0)"] {
        let p = patch(b, CompatMode::Libpd);
        let q = pd_sig_expr_inlets(&p);
        assert_eq!(
            (q.nodes.len(), q.edges.len()),
            (p.nodes.len(), p.edges.len()),
            "{}",
            b
        );
        assert_eq!(text_of(&q, 1), text_of(&p, 1), "{}", b);
    }
}

#[test]
fn f_to_v_spells_only_the_inlet_named() {
    assert_eq!(f_to_v("\\$f3+\\$f30*$f3", 3), "\\$v3+\\$f30*$v3");
    assert_eq!(f_to_v("$f1", 3), "$f1");
}
