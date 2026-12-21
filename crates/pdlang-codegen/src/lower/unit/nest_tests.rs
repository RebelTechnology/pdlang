//! `unit/nest.rs`: which `inlet~`s read late, by how much, and the refusal of a message into one. The renders against
//! Pd's lag are `unit/subtick_tests.rs`; the rows against libpd `tests/cases/nestmn.mk`.
use super::super::super::*;
use super::{canvas_nest, lag_inlets, NEST_LAG};
use pdlang_front::pdparse::{Arg, CompatMode, SUB_BASE};

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `osc~ 440` into `[pd a]` (`outer`, node 1) holding `[pd b]` (`inner`, its node 2) with a `lop~`, out to `dac~`.
fn two(outer: &str, inner: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 a 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 outlet~;\n#N canvas 0 0 450 300 b 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 lop~ 1000;\n\
         #X obj 10 70 outlet~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 70 pd b;\n#X obj 100 10 {};\n#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n\
         #X restore 10 50 pd a;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        inner, outer
    )
}

/// The canvas of `[pd b]`: the one whose `inlet~` is a node of the patch's second canvas.
fn inner_canvas(p: &pdlang_front::pdparse::Patch) -> usize {
    p.nodes
        .iter()
        .filter(|n| n.name == pdlang_front::pdparse::SIG_LET_IN)
        .map(|n| n.index.untyped() / SUB_BASE)
        .max()
        .expect("two inlet~s")
}

#[test]
fn only_the_inlet_of_a_larger_block_is_lagged() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (n, m, d) in [
            (16, 32, Some(16)),
            (4, 8, Some(4)),
            (16, 64, Some(48)),
            (16, 16, None),
            (32, 8, None),
        ] {
            let p = parsed(
                &two(&format!("block~ {}", n), &format!("block~ {}", m)),
                mode,
            );
            let c = inner_canvas(&p);
            assert_eq!(
                canvas_nest(&p, c).map(|(m, n)| m - n),
                d,
                "{:?} {} in {}",
                mode,
                m,
                n
            );
            match (lag_inlets(&p), d) {
                (None, None) => {}
                (Some(q), Some(d)) => {
                    let lagged: Vec<_> = q.nodes.iter().filter(|x| x.name == NEST_LAG).collect();
                    assert_eq!(lagged.len(), 1, "{:?} {} in {}", mode, m, n);
                    assert_eq!(lagged[0].index.untyped() / SUB_BASE, c);
                    assert!(matches!(lagged[0].args.as_slice(), [Arg::Num(x)] if *x == d as f64));
                    // The outer canvas's own `inlet~` is untouched.
                    assert_eq!(
                        q.nodes
                            .iter()
                            .filter(|x| x.name == pdlang_front::pdparse::SIG_LET_IN)
                            .count(),
                        1
                    );
                }
                (got, want) => panic!(
                    "{:?} {} in {}: {:?} vs {:?}",
                    mode,
                    m,
                    n,
                    got.is_some(),
                    want
                ),
            }
        }
    }
    // hvcc mode never reads `block~`.
    let p = parsed(&two("block~ 16", "block~ 32"), CompatMode::Hvcc);
    assert!(lag_inlets(&p).is_none());
}

#[test]
fn a_message_into_a_lagged_inlet_is_refused() {
    // A message box in `[pd a]` (`block~ 16`) into `[pd b]` (`block~ 32`)'s `inlet~`.
    let t = two("block~ 16", "block~ 32").replace(
        "#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X restore 10 50 pd a;",
        "#X msg 200 10 1;\n#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X connect 4 0 2 0;\n#X restore 10 50 pd a;",
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let e = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(&t, mode), None)
            .map(|_| ())
            .expect_err("refused");
        assert!(
            e.text().contains("of a `block~ 32` canvas inside a canvas of a smaller block (`block~ 16`) takes a message"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
