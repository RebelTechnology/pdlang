//! A signal graph that fans out and reconverges resolves to trees that share their operands (`resolve_edge`'s memo,
//! `SendRecvPlan::resolved`; `cos_expansion`'s nodes; `FmaPlan::apply`'s memo), so the trees hold a number of distinct
//! nodes linear in the patch. A tree copied per consumer grows by a constant factor per stage: about 60 per chained
//! `cos~` (its series reads `x` and `x2` many times and its `wrap~` reads the input twice) and 2 per `+~` fed on both
//! inlets by the box before it.

use crate::lower::*;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// `osc~ 440 -> cos~ x n -> dac~`: node 0 the `osc~`, 1..=n the `cos~`, n + 1 the `dac~`.
fn cos_chain(n: usize) -> String {
    let mut t = String::from("#N canvas 0 0 400 400 10;\n#X obj 10 10 osc~ 440;\n");
    for _ in 0..n {
        t.push_str("#X obj 10 30 cos~;\n");
    }
    t.push_str("#X obj 10 300 dac~;\n");
    for i in 0..=n {
        t.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    t
}

/// `osc~ 440 -> +~ x n -> *~ 1e-07 -> dac~`, each `+~` fed on both inlets by the box before it: node n + 2 the `dac~`.
fn diamond_chain(n: usize) -> String {
    let mut t = String::from("#N canvas 0 0 400 400 10;\n#X obj 10 10 osc~ 440;\n");
    for _ in 0..n {
        t.push_str("#X obj 10 30 +~;\n");
    }
    t.push_str("#X obj 10 900 *~ 1e-07;\n#X obj 10 920 dac~;\n");
    for i in 0..n {
        t.push_str(&format!(
            "#X connect {} 0 {} 0;\n#X connect {} 0 {} 1;\n",
            i,
            i + 1,
            i,
            i + 1
        ));
    }
    t.push_str(&format!("#X connect {} 0 {} 0;\n", n, n + 1));
    t.push_str(&format!("#X connect {} 0 {} 0;\n", n + 1, n + 2));
    t
}

/// The resolved and fma-rewritten tree feeding the `dac~` (node `dac`) inlet 0, as `build_graph_module` makes it.
fn dac_tree(text: &str, mode: CompatMode, dac: usize) -> Signal {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    let p = build::front_end_passes(&p, &build::graph_checks, &mut |_| {}).expect("rewrites");
    let mut srp = SendRecvPlan::build(&p).expect("send / receive plan");
    srp.ctl = ControlPlan::build(&p).expect("control plan");
    let (mut o, mut l, mut n) = (Vec::new(), Vec::new(), Vec::new());
    let s = resolve_signal(
        &p,
        NodeId::new(dac),
        InletIdx::new(0),
        &mut o,
        &mut l,
        &mut n,
        &srp,
    )
    .expect("resolves");
    FmaPlan::build(&p, &srp).apply(s).expect("fma plan")
}

/// The distinct nodes (by address) of the tree under `s`: a node two consumers share counts once.
fn distinct(s: &Signal) -> usize {
    fn go(s: &Signal, seen: &mut std::collections::HashSet<*const Signal>) {
        if seen.insert(s) {
            for k in s.kids() {
                go(k, seen);
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    go(s, &mut seen);
    seen.len()
}

/// A `cos~` expands to 17 nodes (`cos_expansion`); its input and its root are each copied once per consumer at most.
#[test]
fn chained_cos_tilde_share_their_input() {
    for mode in MODES {
        for n in [1usize, 2, 3] {
            let t = dac_tree(&cos_chain(n), mode, n + 1);
            let d = distinct(&t);
            assert!(
                d <= 20 * n + 2,
                "{:?} cos~ x {}: {} distinct nodes",
                mode,
                n,
                d
            );
        }
    }
}

/// Each `+~` reads the box before it on both inlets: one resolved value, shared.
#[test]
fn reconverging_fan_out_resolves_once() {
    for mode in MODES {
        for n in [4usize, 12] {
            let t = dac_tree(&diamond_chain(n), mode, n + 2);
            let d = distinct(&t);
            assert!(
                d <= 2 * n + 4,
                "{:?} +~ diamond x {}: {} distinct nodes",
                mode,
                n,
                d
            );
        }
    }
}
