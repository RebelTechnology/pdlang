//! A control float into a filter's coefficient inlet in libpd / pdlang mode: `lop~`'s cutoff (inlet 1, a signal inlet
//! with a scalar: a message-driven `sig~` holding the creation cutoff, [`insert_binop_vars`]), `hip~`'s cutoff
//! (inlet 1, its `HipFc` carrier), `bp~`'s centre (inlet 1, `BpFc`) and `vcf~`'s q (inlet 2, `VcfQ`)
//! ([`pd_sigmeth_inlets`]). A loadbang-time float there is a `SigSet` of the static loadbang schedule; a source that
//! may send a word keeps its edge (Pd posts for it), and hvcc mode is unchanged. The renders against libpd:
//! `tests/cases/filtstatic.mk`.
use super::super::{ControlPlan, CtlOp};
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `objs` (index = position; `msg ...` is a message box) and `conns` as `(src, outlet, dst, inlet)`.
fn pm(objs: &[&str], conns: &[(usize, usize, usize, usize)], mode: CompatMode) -> Patch {
    let mut s = String::from("#N canvas 0 0 400 300 10;\n");
    for o in objs {
        match o.strip_prefix("msg ") {
            Some(m) => s.push_str(&format!("#X msg 0 0 {};\n", m)),
            None => s.push_str(&format!("#X obj 0 0 {};\n", o)),
        }
    }
    for (a, b, c, d) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, b, c, d));
    }
    let mut p = crate::pdtree::parse_patch_file("t.pd", &s).expect("parses");
    p.compat = mode;
    p
}

/// `<obj>` (node 0) fed by `noise~` (1) on inlet 0 (and `sig~ 1000` (5) on inlet 1 for a `vcf~`), into `dac~` (2);
/// `loadbang` (3) -> `msg` (4) -> `<obj>` inlet `k`.
fn lb(obj: &str, msg: &str, k: usize, mode: CompatMode) -> Patch {
    let m = format!("msg {}", msg);
    let mut conns = vec![(1, 0, 0, 0), (0, 0, 2, 0), (3, 0, 4, 0), (4, 0, 0, k)];
    if obj.starts_with("vcf~") {
        conns.push((5, 0, 0, 1));
    }
    pm(
        &[obj, "noise~", "dac~", "loadbang", &m, "sig~ 1000"],
        &conns,
        mode,
    )
}

/// The front end's rewrites the control plan sees here, in the driver's order.
fn desugared(p: &Patch) -> Patch {
    let (q, w) = drop_plain_inlet_messages_named(p);
    assert!(w.is_empty(), "{:?}", w);
    desugar_gui(&insert_binop_vars(&expand_lop_controls(&q)))
}

/// The `sig~` nodes past the input's (index > 5).
fn new_sigs(p: &Patch) -> Vec<&Node> {
    p.nodes
        .iter()
        .filter(|n| n.name == "sig~" && n.index > NodeId::new(5))
        .collect()
}

/// The values of the plan's loadbang-instant `SigSet`s into `node`, in order.
fn sets(pl: &ControlPlan, node: usize) -> Vec<f32> {
    pl.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::SigSet { node: n, v } if *n == node => Some(*v),
            _ => None,
        })
        .collect()
}

/// The one new `sig~` of `q`, fed by the message box (node 4), and the filter inlet it feeds.
fn carrier_of(q: &Patch) -> (usize, usize, String) {
    let s = new_sigs(q);
    assert_eq!(s.len(), 1, "{:?}", s);
    let c = s[0];
    assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(4)
        && e.dst_node == c.index
        && e.dst_inlet == InletIdx::new(0)));
    assert!(!q
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
    let into = q
        .edges
        .iter()
        .find(|e| e.src_node == c.index && e.dst_node == NodeId::new(0))
        .expect("the sig~ feeds the filter")
        .dst_inlet;
    (c.index.untyped(), into.index(), format!("{:?}", c.args))
}

#[test]
fn a_loadbang_float_into_a_coefficient_inlet_is_a_static_sigset() {
    // (object, inlet, the sig~'s inlet into the filter, its initial value, the carrier's role)
    let cases = [
        ("lop~ 1000", 1, 1, "[Num(1000.0)]", None),
        ("hip~ 1000", 1, 2, "[Num(1000.0)]", Some(SigMethRole::HipFc)),
        ("bp~ 1000 2", 1, 3, "[Num(1000.0)]", Some(SigMethRole::BpFc)),
        ("bp~ 1000 2", 2, 4, "[Num(2.0)]", Some(SigMethRole::BpQ)),
        ("vcf~ 1", 2, 4, "[Num(1.0)]", Some(SigMethRole::VcfQ)),
    ];
    for mode in PD_MODES {
        for (obj, k, into, init, role) in cases {
            let q = desugared(&lb(obj, "500", k, mode));
            let (c, i, args) = carrier_of(&q);
            assert_eq!((i, args.as_str()), (into, init), "{:?} {} {}", mode, obj, k);
            assert_eq!(
                sigmeth_role(&q, NodeId::from_untyped(c)),
                role,
                "{:?} {} {}",
                mode,
                obj,
                k
            );
            let pl = ControlPlan::build(&q)
                .unwrap_or_else(|e| panic!("{:?} {} {}: {}", mode, obj, k, e))
                .expect("engaged");
            assert!(pl.queue.is_none(), "{:?} {} {}", mode, obj, k);
            assert_eq!(sets(&pl, c), vec![500.0], "{:?} {} {}", mode, obj, k);
        }
    }
}

#[test]
fn the_later_of_two_loadbang_floats_is_set_last() {
    // loadbang (3) -> t b b (4): the right outlet's `msg 700` (5) first, then the left's `msg 1500` (6).
    for mode in PD_MODES {
        for (obj, k) in [("lop~ 1000", 1), ("hip~ 1000", 1), ("vcf~ 1", 2)] {
            let mut conns = vec![
                (1, 0, 0, 0),
                (0, 0, 2, 0),
                (3, 0, 4, 0),
                (4, 1, 5, 0),
                (4, 0, 6, 0),
                (5, 0, 0, k),
                (6, 0, 0, k),
            ];
            if obj.starts_with("vcf~") {
                conns.push((7, 0, 0, 1));
            }
            let p = pm(
                &[
                    obj,
                    "noise~",
                    "dac~",
                    "loadbang",
                    "t b b",
                    "msg 700",
                    "msg 1500",
                    "sig~ 1000",
                ],
                &conns,
                mode,
            );
            let q = desugared(&p);
            let c = q
                .nodes
                .iter()
                .find(|n| n.name == "sig~" && n.index > NodeId::new(7))
                .expect("the inlet's sig~")
                .index;
            let pl = ControlPlan::build(&q).expect("lowers").expect("engaged");
            assert!(pl.queue.is_none(), "{:?} {}", mode, obj);
            assert_eq!(
                sets(&pl, c.untyped()),
                vec![700.0, 1500.0],
                "{:?} {}",
                mode,
                obj
            );
        }
    }
}

/// A `[symbol x(` into a coefficient inlet is Pd's `inlet_wrong` post, which a carrier would drop: the edge goes to
/// the post's hidden `[t b]` and no carrier is made; a `vcf~` whose creation q `sigvcf_ft1` would clamp keeps its edge.
#[test]
fn a_word_source_and_a_clamped_creation_q_keep_their_edges() {
    for mode in PD_MODES {
        for (obj, k, ty) in [
            ("lop~ 1000", 1, "signal"),
            ("hip~ 1000", 1, "float"),
            ("bp~ 1000 2", 1, "float"),
            ("vcf~ 1", 2, "float"),
        ] {
            let q = desugared(&lb(obj, "symbol x", k, mode));
            assert!(new_sigs(&q).is_empty(), "{:?} {} {}", mode, obj, k);
            let t = q
                .edges
                .iter()
                .find(|e| e.src_node == NodeId::new(4))
                .map(|e| e.dst_node)
                .expect("the box's edge");
            let post = q
                .edges
                .iter()
                .find(|e| e.src_node == t)
                .and_then(|e| q.node(e.dst_node))
                .expect("the post's message box");
            assert_eq!(
                post.body.join(" "),
                format!("inlet: expected '{ty}' but got 'symbol'"),
                "{:?} {}",
                mode,
                obj
            );
        }
        let q = desugared(&lb("vcf~ -1", "3", 2, mode));
        assert!(new_sigs(&q).is_empty(), "{:?}", mode);
        assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(4)
            && e.dst_node == NodeId::new(0)
            && e.dst_inlet == InletIdx::new(2)));
    }
}

/// A run-time source (a `metro`) into the same inlets reaches the same `sig~` / carrier, which the run-time queue
/// drives.
#[test]
fn a_run_time_float_keeps_the_queue() {
    for mode in PD_MODES {
        for (obj, k) in [
            ("lop~ 1000", 1),
            ("hip~ 1000", 1),
            ("bp~ 1000 2", 1),
            ("vcf~ 1", 2),
        ] {
            // loadbang (3) -> metro 20 (4) -> f 300 (6) -> `<obj>` inlet `k`.
            let mut conns = vec![
                (1, 0, 0, 0),
                (0, 0, 2, 0),
                (3, 0, 4, 0),
                (4, 0, 6, 0),
                (6, 0, 0, k),
            ];
            if obj.starts_with("vcf~") {
                conns.push((5, 0, 0, 1));
            }
            let p = pm(
                &[
                    obj,
                    "noise~",
                    "dac~",
                    "loadbang",
                    "metro 20",
                    "sig~ 1000",
                    "f 300",
                ],
                &conns,
                mode,
            );
            let q = desugared(&p);
            assert_eq!(new_sigs(&q).len(), 1, "{:?} {} {}", mode, obj, k);
            let pl = ControlPlan::build(&q)
                .unwrap_or_else(|e| panic!("{:?} {} {}: {}", mode, obj, k, e))
                .expect("engaged");
            assert!(pl.queue.is_some(), "{:?} {} {}", mode, obj, k);
        }
    }
}

/// hvcc mode adds none of them.
#[test]
fn hvcc_mode_is_unchanged() {
    for (obj, k) in [
        ("lop~ 1000", 1),
        ("hip~ 1000", 1),
        ("bp~ 1000 2", 1),
        ("vcf~ 1", 2),
    ] {
        let p = lb(obj, "500", k, CompatMode::Hvcc);
        let (q, _) = drop_plain_inlet_messages_named(&p);
        let q = insert_binop_vars(&expand_lop_controls(&q));
        assert!(new_sigs(&q).is_empty(), "{} {}", obj, k);
    }
}

/// A patch the static schedule refuses for another box (a `pack` list after a `delay`) whose list reaches a
/// coefficient's `sig~` takes the run-time queue (`params::q_filt_coef_sig`), as it took the queue's own fc / q cells.
#[test]
fn a_static_refusal_elsewhere_hands_a_coefficient_sig_to_the_queue() {
    // loadbang (3) -> delay 50 (4) -> t b b (5): the right outlet's `msg 700` (6) into `pack 0 0` (7)'s right inlet,
    // the left bangs it; `pack` -> `<obj>` inlet `k`.
    for mode in PD_MODES {
        for (obj, k) in [
            ("lop~ 1000", 1),
            ("hip~ 1000", 1),
            ("bp~ 1000 2", 1),
            ("vcf~ 1", 2),
        ] {
            let mut conns = vec![
                (1, 0, 0, 0),
                (0, 0, 2, 0),
                (3, 0, 4, 0),
                (4, 0, 5, 0),
                (5, 1, 6, 0),
                (6, 0, 7, 1),
                (5, 0, 7, 0),
                (7, 0, 0, k),
            ];
            if obj.starts_with("vcf~") {
                conns.push((8, 0, 0, 1));
            }
            let p = pm(
                &[
                    obj,
                    "noise~",
                    "dac~",
                    "loadbang",
                    "delay 50",
                    "t b b",
                    "msg 700",
                    "pack 0 0",
                    "sig~ 1000",
                ],
                &conns,
                mode,
            );
            let q = desugared(&p);
            let pl = ControlPlan::build(&q)
                .unwrap_or_else(|e| panic!("{:?} {} {}: {}", mode, obj, k, e))
                .expect("engaged");
            assert!(pl.queue.is_some(), "{:?} {} {}", mode, obj, k);
        }
    }
}
