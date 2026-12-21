//! A control float into a signal inlet of `vcf~` (inlets 0 / 1), `samphold~` (inlets 0 / 1), `bp~` (inlet 0) or a
//! unary class (inlet 0, [`pd_unary_sigscalar`]) ([`pd_sigscalar_inlet`]): libpd / pdlang mode keep it as the inlet's
//! Pd scalar, a message-driven `sig~ 0` that [`insert_binop_vars`] puts in front of the inlet, when no signal is
//! connected there; with a signal connected the float is ignored (dropped, with its warning), as in Pd; hvcc mode
//! drops it as before (the unary classes: refuses it, except a float into `tabread~` / `tabread4~`'s index, which
//! hvcc drops too). The filters' left-inlet methods ([`pd_sigmeth_inlets`]). The
//! rows vs libpd: the compliance suite's p340 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p340*`), its
//! covsigin rows (`tests/cases/covsigin.mk`) and its mainsig rows (`tests/cases/mainsig.mk`: `env~`, `log~ <base>`,
//! `biquad~` and the sinks).

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The lifted (object text, inlet) pairs.
const LIFTED: [(&str, usize); 5] = [
    ("vcf~ 1", 0),
    ("vcf~ 1", 1),
    ("samphold~", 0),
    ("samphold~", 1),
    ("bp~ 1000 5", 0),
];

/// `<obj>` (node 0), [osc~ 300] (node 1), [loadbang] (2) -> [delay 50] (3) -> [msg 0.9( (4) -> `<obj>` inlet
/// `inlet`, `<obj>` -> [dac~] (5). The `osc~` feeds inlet 0 unless `inlet` is 0, and also `inlet` when `mixed`.
fn pp(obj: &str, inlet: InletIdx, mixed: bool, mode: CompatMode) -> Patch {
    let mut sig = String::new();
    if inlet != InletIdx::new(0) {
        sig.push_str("#X connect 1 0 0 0;\n");
    }
    if mixed {
        sig.push_str(&format!("#X connect 1 0 0 {};\n", inlet));
    }
    let text = format!(
        "#N canvas 0 0 400 300 10;\n#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 delay 50;\n#X msg 0 0 0.9;\n#X obj 0 0 dac~;\n{}#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 0 {};\n#X connect 0 0 5 0;\n",
        obj, sig, inlet
    );
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

/// The `sig~` nodes `insert_binop_vars` added (index past the input's).
fn new_sigs(r: &Patch) -> Vec<&Node> {
    r.nodes
        .iter()
        .filter(|n| n.name == "sig~" && n.index > NodeId::new(5))
        .collect()
}

#[test]
fn a_float_into_a_signal_inlet_is_its_pd_scalar() {
    for mode in PD_MODES {
        for (obj, k) in LIFTED {
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(k), false, mode));
            assert!(w.is_empty(), "{:?} {} inlet {}: {:?}", mode, obj, k, w);
            assert!(
                q.node(NodeId::new(4)).is_some(),
                "{:?} {} {}: the msg box stays",
                mode,
                obj,
                k
            );
            let r = insert_binop_vars(&q);
            let sigs = new_sigs(&r);
            assert_eq!(sigs.len(), 1, "{:?} {} {}: one sig~", mode, obj, k);
            let var = sigs[0];
            // Pd's scalar starts at 0, never vcf~'s creation argument (its q).
            assert_eq!(format!("{:?}", var.args), "[Num(0.0)]", "{} {}", obj, k);
            assert!(r.edges.iter().any(|e| e.src_node == var.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(k)));
            assert!(r.edges.iter().any(|e| e.src_node == NodeId::new(4)
                && e.dst_node == var.index
                && e.dst_inlet == InletIdx::new(0)));
            assert!(
                !r.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)),
                "{} {}: the float goes through the sig~",
                obj,
                k
            );
            assert_eq!(
                r.node(NodeId::new(0)).map(|n| n.args.clone()),
                q.node(NodeId::new(0)).map(|n| n.args.clone()),
                "{} {}: the creation arguments stay",
                obj,
                k
            );
        }
    }
}

/// An inlet that also has a signal connection ignores the float in Pd: dropped, with one warning, and no `sig~`.
#[test]
fn a_float_beside_a_signal_is_ignored() {
    for mode in PD_MODES {
        for (obj, k) in LIFTED {
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(k), true, mode));
            assert_eq!(w.len(), 1, "{:?} {} {}", mode, obj, k);
            assert_eq!(w[0].name, super::super::warn::IGNORED_SIGNAL_MESSAGE);
            assert!(!q
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
            assert!(
                q.node(NodeId::new(4)).is_none(),
                "{} {}: the msg box that only fed it goes",
                obj,
                k
            );
            assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(1)
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(k)));
            assert!(new_sigs(&insert_binop_vars(&q)).is_empty(), "{} {}", obj, k);
        }
    }
}

/// hvcc mode: the drop and its warning text are unchanged.
#[test]
fn hvcc_mode_drops_the_float() {
    for (obj, k) in LIFTED {
        let (q, w) = drop_plain_inlet_messages(&pp(obj, InletIdx::new(k), false, CompatMode::Hvcc));
        assert_eq!(w.len(), 1, "{} {}", obj, k);
        let name = obj.split(' ').next().unwrap();
        assert!(
            w[0].contains(&format!(
                "a control message into signal inlet {} of `{}` is ignored (hvcc: the inlet is a plain [inlet~]",
                k, name
            )),
            "{}",
            w[0]
        );
        assert!(!q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
        assert!(q.node(NodeId::new(4)).is_none());
    }
}

/// The float inlets (`bp~` 1 / 2, `vcf~` 2) are control inlets in hvcc mode: kept, silent, and given no `sig~` (in
/// libpd / pdlang mode each is its carrier's: `q_inlet_of_bp_is_its_carrier`, `filtstatic_tests`).
#[test]
fn float_inlets_are_untouched() {
    for (obj, k) in [
        ("bp~ 1000 5", 1),
        ("bp~ 1000 5", 2),
        ("vcf~ 1", 2),
        ("bp~", 1),
    ] {
        let p = pp(obj, InletIdx::new(k), false, CompatMode::Hvcc);
        let (q, w) = drop_plain_inlet_messages_named(&p);
        assert!(w.is_empty(), "{} {}: {:?}", obj, k, w);
        assert_eq!(q.edges.len(), p.edges.len(), "{} {}", obj, k);
        assert!(new_sigs(&insert_binop_vars(&q)).is_empty(), "{} {}", obj, k);
    }
}

/// A patch of `objs` (index = position; `msg ...` is a message box) and `conns` as `(src, outlet, dst, inlet)`.
fn pm(objs: &[&str], conns: &[(usize, usize, usize, usize)], mode: CompatMode) -> Patch {
    let mut s = String::from("#N canvas 0 0 400 300 10;\n");
    for o in objs {
        match o.strip_prefix("msg ") {
            Some(m) => s.push_str(&format!("#X msg 0 0 {};\n", m)),
            None => s.push_str(&format!("#X obj 0 0 {};\n", o)),
        }
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    let mut p = crate::pdtree::parse_patch_file("t.pd", &s).expect("parses");
    p.compat = mode;
    p
}

/// `<obj>` (node 0) fed by [osc~ 300] (1) into inlet 0, [loadbang] (2) -> [`msg`( (3) -> inlet 0, `<obj>` -> [dac~] (4).
fn meth(obj: &str, msg: &str, mode: CompatMode) -> Patch {
    let m = format!("msg {}", msg);
    pm(
        &[obj, "osc~ 300", "loadbang", &m, "dac~"],
        &[(1, 0, 0, 0), (2, 0, 3, 0), (3, 0, 0, 0), (0, 0, 4, 0)],
        mode,
    )
}

/// The carriers `pd_sigmeth_inlets` added, in index (= role) order.
fn carriers(p: &Patch) -> Vec<&Node> {
    p.nodes
        .iter()
        .filter(|n| n.name == "sig~" && n.body.first().map(String::as_str) == Some(SIGMETH_TAG))
        .collect()
}

/// A raw filter's `set` / `clear` and `samphold~`'s `set` / `reset` beside a signal: one carrier per role, each fed by
/// the message box and feeding the filter's inlet past its own; the box's edge into the filter goes, with no warning.
#[test]
fn a_method_beside_a_signal_gets_its_carriers() {
    for mode in PD_MODES {
        for (obj, msg, nin, nc) in [
            ("rpole~ 0.9", "set 0.5", 2, 2),
            ("rzero~", "clear", 2, 2),
            ("rzero_rev~ 0.5", "set", 2, 2),
            ("cpole~ 0.5 0.2", "set 0.1 0.2", 4, 3),
            ("czero~", "clear", 4, 3),
            ("czero_rev~", "set 1", 4, 3),
            ("samphold~", "set 0.5", 2, 4),
            ("samphold~", "reset", 2, 4),
        ] {
            let (q, w) = drop_plain_inlet_messages_named(&meth(obj, msg, mode));
            assert!(w.is_empty(), "{:?} {} {}: {:?}", mode, obj, msg, w);
            let cs = carriers(&q);
            assert_eq!(cs.len(), nc, "{} {}", obj, msg);
            for (r, c) in cs.iter().enumerate() {
                assert_eq!(format!("{:?}", c.args), "[Num(0.0)]", "{} {}", obj, r);
                assert!(q.edges.iter().any(|e| e.src_node == c.index
                    && e.dst_node == NodeId::new(0)
                    && e.dst_inlet == InletIdx::new(nin + r)));
                assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(3)
                    && e.dst_node == c.index
                    && e.dst_inlet == InletIdx::new(0)));
            }
            assert!(
                !q.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)),
                "{} {}: the edge into the filter goes",
                obj,
                msg
            );
            assert!(
                q.node(NodeId::new(3)).is_some(),
                "{} {}: the box stays",
                obj,
                msg
            );
        }
    }
}

/// Each carrier's role, from its edge into the filter; a user's `sig~` is none.
#[test]
fn carrier_roles() {
    use SigMethRole::*;
    for (obj, roles) in [
        ("rpole~", vec![RawGen(false), RawRe(false)]),
        ("czero~", vec![RawGen(true), RawRe(true), RawIm]),
        ("samphold~", vec![SetGen, SetVal, ResetGen, ResetVal]),
    ] {
        let (q, _) = drop_plain_inlet_messages_named(&meth(obj, "set 1", CompatMode::Libpd));
        let got: Vec<_> = carriers(&q)
            .iter()
            .map(|c| sigmeth_role(&q, c.index.untyped()).expect("a carrier has a role"))
            .collect();
        assert_eq!(got, roles, "{}", obj);
    }
    let user = pm(
        &["rpole~", "sig~ 3", "dac~"],
        &[(1, 0, 0, 2), (0, 0, 2, 0)],
        CompatMode::Libpd,
    );
    assert_eq!(sigmeth_role(&user, 1), None);
}

/// Pd's argument rules for each method (atom 0 is the selector).
#[test]
fn methods_as_pd_reads_them() {
    use MethArg::{Num, Sym};
    use SigMethAct::*;
    use SigMethRole::*;
    let act = |role: SigMethRole, sel: &str, kinds: &[MethArg]| {
        let kinds = kinds.to_vec();
        sigmeth_act(role, sel, move |i| {
            kinds.get(i).copied().unwrap_or(MethArg::Missing)
        })
    };
    assert_eq!(act(RawGen(false), "set", &[Sym, Num]), Some(Inc));
    assert_eq!(act(RawRe(false), "set", &[Sym, Num]), Some(Arg(1)));
    assert_eq!(act(RawRe(false), "set", &[Sym]), Some(Const(0.0)));
    // A symbol argument is Pd's "Bad arguments": nothing changes.
    assert_eq!(act(RawGen(false), "set", &[Sym, Sym]), None);
    assert_eq!(act(RawRe(false), "set", &[Sym, Sym]), None);
    // A real filter reads one float (a symbol after it is not read), a complex one two.
    assert_eq!(act(RawGen(false), "set", &[Sym, Num, Sym]), Some(Inc));
    assert_eq!(act(RawGen(true), "set", &[Sym, Num, Sym]), None);
    assert_eq!(act(RawIm, "set", &[Sym, Num]), Some(Const(0.0)));
    assert_eq!(act(RawIm, "set", &[Sym, Num, Num]), Some(Arg(2)));
    assert_eq!(act(RawGen(true), "clear", &[Sym]), Some(Inc));
    assert_eq!(act(RawIm, "clear", &[Sym]), Some(Const(0.0)));
    assert_eq!(act(RawGen(false), "reset", &[Sym]), None);
    assert_eq!(act(SetGen, "set", &[Sym]), Some(Inc));
    assert_eq!(act(SetVal, "set", &[Sym]), Some(Const(0.0)));
    assert_eq!(act(SetVal, "set", &[Sym, Num]), Some(Arg(1)));
    assert_eq!(act(SetGen, "reset", &[Sym]), None);
    // `reset` is A_GIMME: never an error, 1e20 without a float.
    assert_eq!(act(ResetGen, "reset", &[Sym, Sym]), Some(Inc));
    assert_eq!(act(ResetVal, "reset", &[Sym]), Some(Const(1e20)));
    assert_eq!(act(ResetVal, "reset", &[Sym, Sym]), Some(Const(1e20)));
    assert_eq!(act(ResetVal, "reset", &[Sym, Num]), Some(Arg(1)));
    assert_eq!(act(ResetVal, "set", &[Sym, Num]), None);
    assert_eq!(act(BpFc, "ft1", &[Sym, Num]), Some(Arg(1)));
    assert_eq!(act(BpFc, "ft1", &[Sym]), None);
    assert_eq!(act(BpFc, "ft2", &[Sym, Num]), None);
    assert_eq!(act(BpQ, "ft2", &[Sym, Num]), Some(Arg(1)));
    assert_eq!(sigmeth_next_gen(0.0), 1.0);
    assert_eq!(sigmeth_next_gen(41.0), 42.0);
    assert_eq!(sigmeth_next_gen(SIGMETH_GEN_WRAP - 1.0), 1.0);
}

/// `bp~`'s `ft1` / `ft2` reach its fc / q carriers (its creation values, feeding inlets 3 / 4) on their method inlet 1;
/// `vcf~`'s `ft1` reaches its q carrier (`VcfQ`, its creation q, feeding inlet 4) through a `route ft1`.
#[test]
fn ft_methods_of_bp_and_vcf_are_routed() {
    for mode in PD_MODES {
        let (q, w) = drop_plain_inlet_messages_named(&meth("bp~ 1000 5", "ft1 800", mode));
        assert!(w.is_empty(), "{:?}", w);
        assert!(!q.nodes.iter().any(|n| n.name == "route"));
        let cs = carriers(&q);
        assert_eq!(cs.len(), 2);
        let roles = [SigMethRole::BpFc, SigMethRole::BpQ];
        for (j, (c, v)) in cs.iter().zip(["[Num(1000.0)]", "[Num(5.0)]"]).enumerate() {
            assert_eq!(format!("{:?}", c.args), v);
            assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(3)
                && e.dst_node == c.index
                && e.dst_inlet == InletIdx::new(1)));
            assert!(q.edges.iter().any(|e| e.src_node == c.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(3 + j)));
            assert_eq!(sigmeth_role(&q, c.index.untyped()), Some(roles[j]));
            assert!(roles[j].takes_floats());
        }
        let (q, w) = drop_plain_inlet_messages_named(&meth("vcf~ 2", "ft1 4", mode));
        assert!(w.is_empty(), "{:?}", w);
        let r = q.nodes.iter().find(|n| n.name == "route").expect("a route");
        assert_eq!(format!("{:?}", r.args), "[Sym(\"ft1\")]");
        let cs = carriers(&q);
        assert_eq!(cs.len(), 1);
        assert_eq!(format!("{:?}", cs[0].args), "[Num(2.0)]");
        assert!(q.edges.iter().any(|e| e.src_node == r.index
            && e.dst_node == cs[0].index
            && e.dst_inlet == InletIdx::new(0)));
        assert!(q.edges.iter().any(|e| e.src_node == cs[0].index
            && e.dst_node == NodeId::new(0)
            && e.dst_inlet == InletIdx::new(4)));
        assert!(!q
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(2)));
        assert_eq!(
            sigmeth_role(&q, cs[0].index.untyped()),
            Some(SigMethRole::VcfQ)
        );
    }
}

/// libpd / pdlang mode: a float into `bp~`'s q inlet 2 goes to its q carrier (which holds the creation q).
#[test]
fn q_inlet_of_bp_is_its_carrier() {
    for mode in PD_MODES {
        let (q, w) =
            drop_plain_inlet_messages_named(&pp("bp~ 1000 5", InletIdx::new(2), false, mode));
        assert!(w.is_empty(), "{:?}", w);
        let cs = carriers(&q);
        assert_eq!(cs.len(), 1);
        assert_eq!(format!("{:?}", cs[0].args), "[Num(5.0)]");
        assert!(q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(4) && e.dst_node == cs[0].index));
        assert!(q.edges.iter().any(|e| e.src_node == cs[0].index
            && e.dst_node == NodeId::new(0)
            && e.dst_inlet == InletIdx::new(4)));
        assert!(!q
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(2)));
    }
}

/// A float into a filter's left inlet beside a signal stays ignored, with a warning that says it is a float; a message
/// pdlang does not lower is named.
#[test]
fn a_float_beside_a_signal_warns_as_a_float() {
    for mode in PD_MODES {
        for (obj, msg) in [
            ("rpole~ 0.9", "0.5"),
            ("cpole~", "1"),
            ("samphold~", "2"),
            ("bp~ 1000 5", "3"),
            ("vcf~ 2", "3"),
        ] {
            let (_, w) = drop_plain_inlet_messages_named(&meth(obj, msg, mode));
            assert_eq!(w.len(), 1, "{:?} {}", mode, obj);
            assert_eq!(w[0].name, super::super::warn::IGNORED_SIGNAL_MESSAGE);
            let name = obj.split(' ').next().unwrap();
            assert!(
                w[0].text.contains(&format!(
                    "a float into signal inlet 0 of `{}` is ignored",
                    name
                )),
                "{}",
                w[0].text
            );
        }
        // A box that sends both: the float's warning, and the method's carriers.
        let (q, w) = drop_plain_inlet_messages_named(&meth("rpole~", "set 0.5 \\, 0.25", mode));
        assert_eq!(w.len(), 1);
        assert!(
            w[0].text.contains("a float into signal inlet 0"),
            "{}",
            w[0].text
        );
        assert_eq!(carriers(&q).len(), 2);
        // A message pdlang does not lower is named.
        let (_, w) = drop_plain_inlet_messages_named(&meth("bp~ 1000 5", "foo", mode));
        assert!(
            w[0].text.contains(
                "a `foo` message into signal inlet 0 of `bp~` is not lowered and is ignored"
            ),
            "{}",
            w[0].text
        );
    }
}

/// libpd / pdlang mode: a `clear` into `bp~` / `vcf~` beside a signal gets one count carrier (`ClearGen`, their last
/// carrier: inlet 5 / 3), fed by the box, with no warning and no fc / q carrier or `ft1` route.
#[test]
fn a_clear_into_bp_or_vcf_gets_its_count_carrier() {
    for mode in PD_MODES {
        for (obj, into) in [("bp~ 1000 5", 5), ("vcf~ 2", 3)] {
            let (q, w) = drop_plain_inlet_messages_named(&meth(obj, "clear", mode));
            assert!(w.is_empty(), "{:?}", w);
            let cs = carriers(&q);
            assert_eq!(cs.len(), 1, "{}", obj);
            assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(3)
                && e.dst_node == cs[0].index
                && e.dst_inlet == InletIdx::new(0)));
            assert!(q.edges.iter().any(|e| e.src_node == cs[0].index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(into)));
            assert_eq!(
                sigmeth_role(&q, cs[0].index.untyped()),
                Some(SigMethRole::ClearGen)
            );
            assert!(!q.nodes.iter().any(|n| n.name == "route"));
        }
        // A `vcf~` whose q inlet 2 takes a float keeps it in its q carrier, beside its `clear` count carrier; one
        // whose q its carrier does not take (a creation q below 0) keeps its `clear` ignored, with the warning naming
        // it.
        let qp = |obj: &str| {
            pm(
                &[obj, "osc~ 300", "loadbang", "msg clear", "dac~", "msg 3"],
                &[
                    (1, 0, 0, 0),
                    (2, 0, 3, 0),
                    (3, 0, 0, 0),
                    (0, 0, 4, 0),
                    (2, 0, 5, 0),
                    (5, 0, 0, 2),
                ],
                mode,
            )
        };
        let (q, w) = drop_plain_inlet_messages_named(&qp("vcf~ 2"));
        assert!(w.is_empty(), "{:?}", w);
        let roles: Vec<_> = carriers(&q)
            .iter()
            .map(|c| sigmeth_role(&q, c.index.untyped()))
            .collect();
        assert_eq!(
            roles,
            vec![Some(SigMethRole::ClearGen), Some(SigMethRole::VcfQ)]
        );
        let (q, w) = drop_plain_inlet_messages_named(&qp("vcf~ -1"));
        assert!(carriers(&q).is_empty());
        assert_eq!(w.len(), 1, "{:?}", w);
        assert!(
            w[0].text.contains(
                "a `clear` message into signal inlet 0 of `vcf~` is not lowered and is ignored"
            ),
            "{}",
            w[0].text
        );
    }
}

/// The desugared patch as the lowering builds its plan from it (`insert_binop_vars`, `desugar_gui`).
fn planned(p: &Patch) -> (Patch, super::super::ControlPlan) {
    let (q, _) = drop_plain_inlet_messages_named(p);
    let q = desugar_gui(&insert_binop_vars(&q));
    let plan = super::super::ControlPlan::build(&q)
        .expect("builds")
        .expect("a plan");
    (q, plan)
}

/// A `set` at load is the static schedule's: the generation carrier gets its first count and the value carrier the
/// value, at the loadbang instant.
#[test]
fn a_method_at_load_sets_its_carriers_on_the_static_schedule() {
    for mode in PD_MODES {
        let (q, plan) = planned(&meth("rpole~ 0.9", "set 0.5", mode));
        assert!(plan.queue.is_none(), "{:?}", mode);
        let cs = carriers(&q);
        for (c, v) in [(cs[0].index, 1.0f32), (cs[1].index, 0.5)] {
            assert!(
                plan.sigs.iter().any(|s| s.0 == c.untyped()),
                "{:?} carrier {}",
                mode,
                c
            );
            assert!(
                plan.root_ops.iter().any(
                    |o| matches!(o, super::super::CtlOp::SigSet { node, v: x } if *node == c.untyped() && *x == v)
                ),
                "{:?} {}: {:?}",
                mode,
                c,
                plan.root_ops
            );
        }
        // `reset` with no argument: the count and 1e20.
        let (q, plan) = planned(&meth("samphold~", "reset", mode));
        let cs = carriers(&q);
        for (c, v) in [(cs[2].index, 1.0f32), (cs[3].index, 1e20)] {
            assert!(plan.root_ops.iter().any(
                |o| matches!(o, super::super::CtlOp::SigSet { node, v: x } if *node == c.untyped() && *x == v)
            ));
        }
        assert!(!plan.root_ops.iter().any(
            |o| matches!(o, super::super::CtlOp::SigSet { node, .. } if *node == cs[0].index.untyped() || *node == cs[1].index.untyped())
        ));
    }
}

/// A `set` from a `[delay]` a receive restarts is the run-time queue's: the carriers are its message-driven `sig~`
/// cells.
#[test]
fn a_method_from_a_delay_is_a_queue_cell() {
    for mode in PD_MODES {
        let p = pm(
            &[
                "cpole~",
                "osc~ 300",
                "loadbang",
                "delay 10",
                "msg set 0.5 0.1",
                "dac~",
                "r pin",
            ],
            &[
                (1, 0, 0, 0),
                (2, 0, 3, 0),
                (6, 0, 3, 0),
                (3, 0, 4, 0),
                (4, 0, 0, 0),
                (0, 0, 5, 0),
            ],
            mode,
        );
        let (q, plan) = planned(&p);
        let qp = plan.queue.as_ref().expect("a queue plan");
        for c in carriers(&q) {
            assert!(
                qp.sig_cells.iter().any(|(n, _)| *n == c.index.untyped()),
                "{:?} carrier {}",
                mode,
                c.index
            );
        }
    }
}

/// The unary classes' inlet 0 (`pd_unary_sigscalar`), one creation text each.
const UNARY: [&str; 16] = [
    "rsqrt~",
    "sqrt~",
    "wrap~",
    "mtof~",
    "ftom~",
    "dbtorms~",
    "rmstodb~",
    "dbtopow~",
    "powtodb~",
    "exp~",
    "abs~",
    "cos~",
    "tabread~ t",
    "tabread4~ t",
    "hip~ 100",
    "lop~ 1000",
];

/// A float into a unary class's main inlet with no signal there is its Pd scalar (a message-driven `sig~ 0`); beside
/// a signal it is ignored, with its warning.
#[test]
fn a_float_into_a_unary_class_is_its_scalar() {
    for mode in PD_MODES {
        for obj in UNARY {
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(0), false, mode));
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
            let r = insert_binop_vars(&q);
            let sigs = new_sigs(&r);
            assert_eq!(sigs.len(), 1, "{:?} {}: one sig~", mode, obj);
            assert_eq!(format!("{:?}", sigs[0].args), "[Num(0.0)]", "{}", obj);
            assert!(r.edges.iter().any(|e| e.src_node == NodeId::new(4)
                && e.dst_node == sigs[0].index
                && e.dst_inlet == InletIdx::new(0)));
            assert!(r.edges.iter().any(|e| e.src_node == sigs[0].index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(0)));
            assert!(!r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(0), true, mode));
            assert_eq!(w.len(), 1, "{:?} {}: {:?}", mode, obj, w);
            assert!(!q
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
            assert!(new_sigs(&insert_binop_vars(&q)).is_empty(), "{}", obj);
        }
    }
    // hvcc mode: a float into a table reader's index is dropped, as hvcc drops it (the reader reads table point 0),
    // with one warning; every other unary class keeps the edge (the control plan refuses it).
    for obj in UNARY {
        let (q, w) =
            drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(0), false, CompatMode::Hvcc));
        let reader = obj.starts_with("tabread");
        if reader {
            assert_eq!(w.len(), 1, "{}: {:?}", obj, w);
            assert_eq!(w[0].name, crate::control::warn::IGNORED_SIGNAL_MESSAGE);
            assert!(w[0].line().contains("reads table point 0"), "{:?}", w);
        } else {
            assert!(w.is_empty(), "{}: {:?}", obj, w);
        }
        assert_eq!(
            q.edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)),
            !reader,
            "{}",
            obj
        );
        assert!(new_sigs(&insert_binop_vars(&q)).is_empty(), "{}", obj);
    }
}

/// A `set` source into a `tabread~` keeps its edge (the reader's own lowering of `set`); only the float box goes
/// through the `sig~`.
#[test]
fn a_set_into_a_table_reader_keeps_its_edge() {
    for mode in PD_MODES {
        let p = pm(
            &["tabread~ t", "loadbang", "msg 2", "msg set u", "dac~"],
            &[
                (1, 0, 2, 0),
                (1, 0, 3, 0),
                (2, 0, 0, 0),
                (3, 0, 0, 0),
                (0, 0, 4, 0),
            ],
            mode,
        );
        let (q, w) = drop_plain_inlet_messages_named(&p);
        assert!(w.is_empty(), "{:?}", w);
        let r = insert_binop_vars(&q);
        let v = r
            .nodes
            .iter()
            .find(|n| n.name == "sig~" && n.index > NodeId::new(4))
            .expect("a sig~");
        assert!(r
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(2) && e.dst_node == v.index));
        assert!(r
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
    }
    // hvcc mode: the float box's edge is dropped (with its message box), the `set` box keeps its edge.
    let p = pm(
        &["tabread~ t", "loadbang", "msg 2", "msg set u", "dac~"],
        &[
            (1, 0, 2, 0),
            (1, 0, 3, 0),
            (2, 0, 0, 0),
            (3, 0, 0, 0),
            (0, 0, 4, 0),
        ],
        CompatMode::Hvcc,
    );
    let (q, w) = drop_plain_inlet_messages_named(&p);
    assert_eq!(w.len(), 1, "{:?}", w);
    assert!(!q.edges.iter().any(|e| e.src_node == NodeId::new(2)));
    assert!(q
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
}

/// `hip~`'s `ft1` and `clear`, `lop~`'s `clear`: carriers (`HipFc` with the creation cutoff, taking the right inlet's
/// floats on inlet 0 and `ft1` on inlet 1; `ClearGen`); `osc~` / `phasor~` `ft1`: a `route ft1` into the phase inlet 1.
#[test]
fn hip_lop_osc_phasor_methods() {
    use SigMethRole::*;
    for mode in PD_MODES {
        // hip~ with `ft1 800` and `clear` beside a signal, and 500 into its right inlet (node 5).
        let p = pm(
            &[
                "hip~ 100",
                "osc~ 300",
                "loadbang",
                "msg ft1 800",
                "dac~",
                "msg 500",
                "msg clear",
            ],
            &[
                (1, 0, 0, 0),
                (2, 0, 3, 0),
                (3, 0, 0, 0),
                (5, 0, 0, 1),
                (6, 0, 0, 0),
                (0, 0, 4, 0),
            ],
            mode,
        );
        let (q, w) = drop_plain_inlet_messages_named(&p);
        assert!(w.is_empty(), "{:?}", w);
        let cs = carriers(&q);
        assert_eq!(cs.len(), 2);
        assert_eq!(sigmeth_role(&q, cs[0].index.untyped()), Some(HipFc));
        assert_eq!(sigmeth_role(&q, cs[1].index.untyped()), Some(ClearGen));
        assert_eq!(format!("{:?}", cs[0].args), "[Num(100.0)]");
        let has = |s: usize, d: usize, i: usize| {
            q.edges.iter().any(|e| {
                e.src_node == NodeId::from_untyped(s)
                    && e.dst_node == NodeId::from_untyped(d)
                    && e.dst_inlet == InletIdx::new(i)
            })
        };
        assert!(
            has(5, cs[0].index.untyped(), 0)
                && has(3, cs[0].index.untyped(), 1)
                && has(6, cs[1].index.untyped(), 0)
        );
        assert!(has(cs[0].index.untyped(), 0, 2) && has(cs[1].index.untyped(), 0, 3));
        assert!(!q
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::new(0) && matches!(e.src_node.untyped(), 3 | 5 | 6)));
        // lop~ `clear` with no signal into it: its carrier, and no scalar `sig~`.
        let p = pm(
            &["lop~ 1000", "loadbang", "msg clear", "dac~"],
            &[(1, 0, 2, 0), (2, 0, 0, 0), (0, 0, 3, 0)],
            mode,
        );
        let (q, w) = drop_plain_inlet_messages_named(&p);
        assert!(w.is_empty(), "{:?}", w);
        let cs = carriers(&q);
        assert_eq!(cs.len(), 1);
        assert_eq!(sigmeth_role(&q, cs[0].index.untyped()), Some(ClearGen));
        assert!(!q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(2) && e.dst_node == NodeId::new(0)));
        let r = insert_binop_vars(&q);
        assert!(!r
            .nodes
            .iter()
            .any(|n| n.name == "sig~" && n.body.is_empty()));
        for obj in ["osc~ 440", "phasor~ 100"] {
            let (q, w) = drop_plain_inlet_messages_named(&pm(
                &[obj, "loadbang", "msg ft1 0.25", "dac~"],
                &[(1, 0, 2, 0), (2, 0, 0, 0), (0, 0, 3, 0)],
                mode,
            ));
            assert!(w.is_empty(), "{:?}", w);
            let r = q.nodes.iter().find(|n| n.name == "route").expect("a route");
            assert!(q.edges.iter().any(|e| e.src_node == r.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(1)));
            assert!(carriers(&q).is_empty());
        }
        // A box that passes on what it receives (`unpack`) into osc~ gets no route.
        let (q, _) = drop_plain_inlet_messages_named(&pm(
            &["osc~", "loadbang", "msg 220 0.5", "unpack 0 0", "dac~"],
            &[(1, 0, 2, 0), (2, 0, 3, 0), (3, 0, 0, 0), (0, 0, 4, 0)],
            mode,
        ));
        assert!(!q.nodes.iter().any(|n| n.name == "route"));
    }
    let act = |role: SigMethRole, sel: &str, num: bool| {
        sigmeth_act(role, sel, move |i| match (i, num) {
            (1, true) => MethArg::Num,
            (0, _) => MethArg::Sym,
            _ => MethArg::Missing,
        })
    };
    assert_eq!(act(HipFc, "ft1", true), Some(SigMethAct::Arg(1)));
    assert_eq!(act(HipFc, "ft1", false), None);
    assert_eq!(act(HipFc, "clear", false), None);
    assert_eq!(act(ClearGen, "clear", false), Some(SigMethAct::Inc));
    assert_eq!(act(ClearGen, "clear", true), Some(SigMethAct::Inc));
    assert_eq!(act(ClearGen, "ft1", true), None);
    assert!(HipFc.takes_floats() && !ClearGen.takes_floats());
}

/// `biquad~`'s `set` / `clear`, `slop~`'s `set` and `noise~`'s `seed` from a box that sends only them: one carrier per
/// role into the inlets past the class's own, the box's edge into inlet 0 gone; a box that also sends a float keeps
/// its edge. The roles' actions are Pd's methods' (`sigbiquad_set`, `slop_tilde_set`, `noise_float`). The rows vs
/// libpd: `tests/cases/covsigm.mk`.
#[test]
fn biquad_slop_noise_methods_get_carriers() {
    use SigMethRole::*;
    for mode in PD_MODES {
        for (obj, msg, nin, roles) in [
            (
                "biquad~ 0.5 0 1 0 0",
                "set 0.1 0.2",
                1,
                vec![BqGen, BqLast, BqPrev],
            ),
            ("biquad~", "clear", 1, vec![BqGen, BqLast, BqPrev]),
            ("slop~ 50 0 0 0 0", "set 0.5", 6, vec![SlopGen, SlopVal]),
            ("noise~", "seed 5", 1, vec![SeedGen, SeedVal]),
        ] {
            // noise~ has no signal input: the osc~ feeds the dac~ only.
            let p = pm(
                &[obj, "osc~ 300", "loadbang", &format!("msg {}", msg), "dac~"],
                &[
                    (1, 0, if obj == "noise~" { 4 } else { 0 }, 0),
                    (2, 0, 3, 0),
                    (3, 0, 0, 0),
                    (0, 0, 4, 0),
                ],
                mode,
            );
            let (q, w) = drop_plain_inlet_messages_named(&p);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
            let cs = carriers(&q);
            assert_eq!(cs.len(), roles.len(), "{:?} {}", mode, obj);
            for (r, (c, role)) in cs.iter().zip(&roles).enumerate() {
                assert_eq!(
                    sigmeth_role(&q, c.index.untyped()),
                    Some(*role),
                    "{} carrier {}",
                    obj,
                    r
                );
                assert!(q.edges.iter().any(|e| e.src_node == c.index
                    && e.dst_node == NodeId::new(0)
                    && e.dst_inlet == InletIdx::new(nin + r)));
                assert!(q
                    .edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(3) && e.dst_node == c.index));
            }
            assert!(
                !q.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)),
                "{:?} {}: the box's edge into inlet 0 goes",
                mode,
                obj
            );
        }
        // A box that also sends a list keeps its edge (refused as before).
        let (q, _) =
            drop_plain_inlet_messages_named(&meth("biquad~", "set 0 0 \\, 0.5 0 1 0 0", mode));
        assert!(q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
    }
    let act = |role: SigMethRole, sel: &str, a1: MethArg, a2: MethArg| {
        sigmeth_act(role, sel, move |i| match i {
            1 => a1,
            2 => a2,
            _ => MethArg::Missing,
        })
    };
    use MethArg::{Missing, Num, Sym};
    assert_eq!(act(BqGen, "clear", Missing, Missing), Some(SigMethAct::Inc));
    assert_eq!(act(BqLast, "set", Num, Num), Some(SigMethAct::Arg(1)));
    assert_eq!(act(BqPrev, "set", Num, Num), Some(SigMethAct::Arg(2)));
    // `atom_getfloatarg`: a missing or symbol atom is 0.
    assert_eq!(act(BqPrev, "set", Num, Sym), Some(SigMethAct::Const(0.0)));
    assert_eq!(
        act(BqLast, "clear", Missing, Missing),
        Some(SigMethAct::Const(0.0))
    );
    // A_FLOAT: without a float Pd posts "Bad arguments" and the method is not called.
    assert_eq!(act(SlopGen, "set", Num, Missing), Some(SigMethAct::Inc));
    assert_eq!(act(SlopVal, "set", Num, Missing), Some(SigMethAct::Arg(1)));
    assert_eq!(act(SlopGen, "set", Missing, Missing), None);
    assert_eq!(act(SeedGen, "seed", Sym, Missing), None);
    assert_eq!(act(SeedVal, "seed", Num, Missing), Some(SigMethAct::Arg(1)));
    assert_eq!(act(SeedVal, "set", Num, Missing), None);
}

/// `threshold~`: `ft1` from a box gets a `[route ft1]` into its right inlet (the method that inlet calls); a `set` of
/// four numbers from a box only a `loadbang` feeds becomes its creation arguments, the box's edge gone; a `set` from a
/// `delay` keeps its edge and the arguments. The rows vs libpd: `tests/cases/covsigm.mk`.
#[test]
fn threshold_ft1_route_and_load_set() {
    for mode in PD_MODES {
        let (q, _) =
            drop_plain_inlet_messages_named(&meth("threshold~ 0.5 10 -0.5 10", "ft1 1", mode));
        let r = q.nodes.iter().find(|n| n.name == "route").expect("a route");
        assert!(q.edges.iter().any(|e| e.src_node == r.index
            && e.dst_node == NodeId::new(0)
            && e.dst_inlet == InletIdx::new(1)));
        assert!(q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(3) && e.dst_node == r.index));
        let (q, _) = drop_plain_inlet_messages_named(&meth(
            "threshold~ 0.5 10 -0.5 10",
            "set 0.3 20 -0.3 20",
            mode,
        ));
        assert_eq!(
            format!("{:?}", q.node(NodeId::new(0)).expect("threshold~").args),
            "[Num(0.3), Num(20.0), Num(-0.3), Num(20.0)]"
        );
        assert!(!q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
        // Three numbers are Pd's "Bad arguments": not folded.
        let (q, _) = drop_plain_inlet_messages_named(&meth(
            "threshold~ 0.5 10 -0.5 10",
            "set 0.3 20 -0.3",
            mode,
        ));
        assert_eq!(
            format!("{:?}", q.node(NodeId::new(0)).expect("threshold~").args[0]),
            "Num(0.5)"
        );
        // From a `delay` (node 5) the `set` runs at a later tick: not folded.
        let p = pm(
            &[
                "threshold~ 0.5 10 -0.5 10",
                "osc~ 300",
                "loadbang",
                "msg set 0.3 20 -0.3 20",
                "dac~",
                "delay 10",
            ],
            &[
                (1, 0, 0, 0),
                (2, 0, 5, 0),
                (5, 0, 3, 0),
                (3, 0, 0, 0),
                (1, 0, 4, 0),
            ],
            mode,
        );
        let (q, _) = drop_plain_inlet_messages_named(&p);
        assert_eq!(
            format!("{:?}", q.node(NodeId::new(0)).expect("threshold~").args[0]),
            "Num(0.5)"
        );
        assert!(q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
    }
}

/// `delwrite~`'s `clear` is not lowered: the pd modes' static schedule refuses it by name; hvcc mode keeps its
/// signal-only-object text.
#[test]
fn delwrite_clear_is_refused_by_name() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let (q, _) = drop_plain_inlet_messages_named(&meth("delwrite~ pcsm_dl 100", "clear", mode));
        let q = desugar_gui(&insert_binop_vars(&q));
        let e = super::super::ControlPlan::build(&q).expect_err("refused");
        let named = e
            .text()
            .contains("into `delwrite~` (node 0) inlet 0: the `clear` message is not lowered");
        assert_eq!(named, mode != CompatMode::Hvcc, "{:?}: {}", mode, e);
    }
}

/// `fexpr~`'s `stop` / `start` and bare `clear` (Pd's `expr_stop`, `expr_start`, `fexpr_tilde_clear`): a box of one
/// of them into the left inlet is re-pointed into the carriers its method writes, past the box's inlets (its largest
/// `$x`): `FxStop` for `stop` / `start`, `FxClear` for `clear`. A method Pd only posts about (`clear x3`, no signal
/// at inlet 3) keeps its edge (refused
/// by the `fexpr~` checks); hvcc mode is unchanged. At load the static schedule writes the stop flag.
#[test]
fn fexpr_stop_start_clear_get_carriers() {
    use SigMethRole::*;
    // fexpr~ of two inlets (node 0) fed by osc~ (1), loadbang (2) -> [stop( (3) / [start( (4) / [clear( (5), each into
    // inlet 0 as [clear x3( (6) is, fexpr~ -> dac~ (7).
    let fx = |mode| {
        pm(
            &[
                "fexpr~ \\$x1 + \\$x2 + \\$y1*0.5",
                "osc~ 300",
                "loadbang",
                "msg stop",
                "msg start",
                "msg clear",
                "msg clear x3",
                "dac~",
            ],
            &[
                (1, 0, 0, 0),
                (2, 0, 3, 0),
                (2, 0, 4, 0),
                (2, 0, 5, 0),
                (3, 0, 0, 0),
                (4, 0, 0, 0),
                (5, 0, 0, 0),
                (6, 0, 0, 0),
                (0, 0, 7, 0),
            ],
            mode,
        )
    };
    for mode in PD_MODES {
        let (q, w) = drop_plain_inlet_messages_named(&fx(mode));
        assert!(w.is_empty(), "{:?}", w);
        let cs = carriers(&q);
        assert_eq!(cs.len(), 2, "{:?}", mode);
        assert_eq!(sigmeth_role(&q, cs[0].index.untyped()), Some(FxStop));
        assert_eq!(sigmeth_role(&q, cs[1].index.untyped()), Some(FxClear));
        let has = |s: usize, d: usize, i: usize| {
            q.edges.iter().any(|e| {
                e.src_node == NodeId::from_untyped(s)
                    && e.dst_node == NodeId::from_untyped(d)
                    && e.dst_inlet == InletIdx::new(i)
            })
        };
        assert!(
            has(3, cs[0].index.untyped(), 0)
                && has(4, cs[0].index.untyped(), 0)
                && has(5, cs[1].index.untyped(), 0)
        );
        assert!(
            !has(5, cs[0].index.untyped(), 0)
                && !has(3, cs[1].index.untyped(), 0)
                && !has(4, cs[1].index.untyped(), 0)
        );
        assert!(has(cs[0].index.untyped(), 0, 2) && has(cs[1].index.untyped(), 0, 3));
        assert!(!q
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::new(0) && matches!(e.src_node.untyped(), 3..=5)));
        assert!(has(6, 0, 0) && has(1, 0, 0));
        // `clear` alone: its carrier only, into the inlet past `FxStop`'s (none).
        let (q, _) = drop_plain_inlet_messages_named(&pm(
            &["fexpr~ \\$x1[-1]", "loadbang", "msg clear", "dac~"],
            &[(1, 0, 2, 0), (2, 0, 0, 0), (0, 0, 3, 0)],
            mode,
        ));
        let cs = carriers(&q);
        assert_eq!(cs.len(), 1);
        assert_eq!(sigmeth_role(&q, cs[0].index.untyped()), Some(FxClear));
        assert!(q.edges.iter().any(|e| e.src_node == cs[0].index
            && e.dst_node == NodeId::new(0)
            && e.dst_inlet == InletIdx::new(2)));
        // A `stop` at load: the static schedule sets the stop flag to 1.
        let (q, plan) = planned(&pm(
            &[
                "fexpr~ \\$x1 + \\$y1*0.5",
                "osc~ 300",
                "loadbang",
                "msg stop",
                "dac~",
            ],
            &[(1, 0, 0, 0), (2, 0, 3, 0), (3, 0, 0, 0), (0, 0, 4, 0)],
            mode,
        ));
        assert!(plan.queue.is_none(), "{:?}", mode);
        let c = carriers(&q)[0].index;
        assert!(plan.root_ops.iter().any(
            |o| matches!(o, super::super::CtlOp::SigSet { node, v } if *node == c.untyped() && *v == 1.0)
        ));
    }
    let (q, _) = drop_plain_inlet_messages_named(&fx(CompatMode::Hvcc));
    assert!(carriers(&q).is_empty());
    let arg = |none: bool| {
        move |i: usize| {
            if i == 1 && !none {
                MethArg::Sym
            } else {
                MethArg::Missing
            }
        }
    };
    assert_eq!(
        sigmeth_act(FxStop, "stop", arg(true)),
        Some(SigMethAct::Const(1.0))
    );
    assert_eq!(
        sigmeth_act(FxStop, "start", arg(true)),
        Some(SigMethAct::Const(0.0))
    );
    assert_eq!(sigmeth_act(FxStop, "clear", arg(true)), None);
    assert_eq!(
        sigmeth_act(FxClear, "clear", arg(true)),
        Some(SigMethAct::Inc)
    );
    assert_eq!(sigmeth_act(FxClear, "clear", arg(false)), None);
    assert_eq!(sigmeth_act(FxClear, "stop", arg(true)), None);
    assert!(!FxStop.takes_floats() && !FxClear.takes_floats());
}

/// `fexpr~`'s `clear x#` / `clear y#` and `set` (Pd's `fexpr_tilde_clear` with an argument, `fexpr_tilde_set`): each
/// distinct constant method gets an `FxAct` carrier of its own, past the two shared ones' inlets, in the order of the
/// boxes' first edges, and every box of that method is wired into it alone; a bare `set` (Pd returns at once) loses
/// its edge and gets none; a method Pd only posts about (`clear y2` on one expression) keeps its edge (refused by the
/// `fexpr~` checks). An `FxAct` counts every `set` and every `clear` with an argument it is sent.
#[test]
fn fexpr_clear_and_set_get_act_carriers() {
    use SigMethRole::*;
    // fexpr~ of one inlet (node 0), loadbang (1) -> [clear y1( (2), [set y1 3( (3), [clear y1( (4), [set x1 2( (5),
    // [set( (6), [clear y2( (7), each into inlet 0; fexpr~ -> dac~ (8).
    let objs = [
        "fexpr~ \\$x1[-1] + \\$y1*0.5",
        "loadbang",
        "msg clear y1",
        "msg set y1 3",
        "msg clear y1",
        "msg set x1 2",
        "msg set",
        "msg clear y2",
        "dac~",
    ];
    let mut conns: Vec<(usize, usize, usize, usize)> = (2..=7).map(|b| (1, 0, b, 0)).collect();
    conns.extend((2..=7).map(|b| (b, 0, 0, 0)));
    conns.push((0, 0, 8, 0));
    for mode in PD_MODES {
        let (q, w) = drop_plain_inlet_messages_named(&pm(&objs, &conns, mode));
        assert!(w.is_empty(), "{:?}", w);
        let cs = carriers(&q);
        assert_eq!(cs.len(), 3, "{:?}", mode);
        let has = |s: usize, d: usize, i: usize| {
            q.edges.iter().any(|e| {
                e.src_node == NodeId::from_untyped(s)
                    && e.dst_node == NodeId::from_untyped(d)
                    && e.dst_inlet == InletIdx::new(i)
            })
        };
        for (k, (c, boxes)) in cs.iter().zip([&[2, 4][..], &[3], &[5]]).enumerate() {
            assert_eq!(
                sigmeth_role(&q, c.index.untyped()),
                Some(FxAct(k)),
                "{:?} {}",
                mode,
                k
            );
            assert!(has(c.index.untyped(), 0, 3 + k), "{:?} {}", mode, k);
            for b in 2..=7 {
                assert_eq!(
                    has(b, c.index.untyped(), 0),
                    boxes.contains(&b),
                    "{:?} {} {}",
                    mode,
                    k,
                    b
                );
            }
        }
        for b in 2..=6 {
            assert!(!has(b, 0, 0), "{:?} {}", mode, b);
        }
        assert!(has(7, 0, 0), "{:?}", mode);
    }
    let (q, _) = drop_plain_inlet_messages_named(&pm(&objs, &conns, CompatMode::Hvcc));
    assert!(carriers(&q).is_empty());
    let arg = |a: MethArg| move |i: usize| if i == 1 { a } else { MethArg::Missing };
    assert_eq!(
        sigmeth_act(FxAct(0), "clear", arg(MethArg::Sym)),
        Some(SigMethAct::Inc)
    );
    assert_eq!(sigmeth_act(FxAct(0), "clear", arg(MethArg::Missing)), None);
    assert_eq!(
        sigmeth_act(FxAct(1), "set", arg(MethArg::Num)),
        Some(SigMethAct::Inc)
    );
    assert_eq!(sigmeth_act(FxAct(1), "stop", arg(MethArg::Missing)), None);
    assert!(!FxAct(0).takes_floats());
}

/// The main-inlet classes beyond the unary maths whose float [`pd_unary_sigscalar`] keeps, and whether their `sig~` is
/// marked as no Pd object for the DSP-order models (`Patch::tabosc_scalar_sigs`).
const MAINSIG: [(&str, bool); 9] = [
    ("env~", true),
    ("env~ 256", true),
    ("log~ 2", false),
    ("biquad~ 0.5 0 1 0 0", false),
    ("dac~", false),
    ("s~ x", true),
    ("send~ x", true),
    ("throw~ x", true),
    ("delwrite~ d 100", true),
];

/// The `sig~` nodes `insert_binop_vars` added in front of node 0 (in [`pp`], `env~`'s control outlet into the `dac~`
/// gets a `sig~` of the `dac~`'s own).
fn sigs_into_0(r: &Patch) -> Vec<&Node> {
    new_sigs(r)
        .into_iter()
        .filter(|s| {
            r.edges
                .iter()
                .any(|e| e.src_node == s.index && e.dst_node == NodeId::new(0))
        })
        .collect()
}

/// A float into the main inlet of `env~`, `log~ <base>`, `biquad~` and the sinks with no signal there is its Pd scalar
/// in the pd modes; beside a signal it is ignored, with its warning. hvcc mode: `env~` drops it as before (hvcc's
/// plain `[inlet~]`), the others keep the edge (the control plan refuses it). An argument-less `log~` takes it through
/// a `sig~` in the pd modes too ([`pd_log_noarg`]).
#[test]
fn a_float_into_a_main_inlet_is_its_scalar() {
    for mode in PD_MODES {
        for (obj, unsorted) in MAINSIG {
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(0), false, mode));
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
            let r = insert_binop_vars(&q);
            let sigs = sigs_into_0(&r);
            assert_eq!(sigs.len(), 1, "{:?} {}: one sig~", mode, obj);
            let v = sigs[0].index;
            assert!(r.edges.iter().any(|e| e.src_node == NodeId::new(4)
                && e.dst_node == v
                && e.dst_inlet == InletIdx::new(0)));
            assert!(r.edges.iter().any(|e| e.src_node == v
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(0)));
            assert!(!r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
            assert_eq!(
                r.tabosc_scalar_sigs.contains(&v),
                unsorted,
                "{:?} {}",
                mode,
                obj
            );
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(0), true, mode));
            assert_eq!(w.len(), 1, "{:?} {}: {:?}", mode, obj, w);
            assert!(
                w[0].line().contains("is ignored, as in Pd"),
                "{:?} {}: {:?}",
                mode,
                obj,
                w
            );
            assert!(!q
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
            assert!(sigs_into_0(&insert_binop_vars(&q)).is_empty(), "{}", obj);
        }
        // An argument-less `log~` (not promoted: its scalar is the reverse / two-scalar operand) takes the float
        // through a `sig~` too, unmarked while nothing is on its right inlet.
        let (q, w) = drop_plain_inlet_messages_named(&pp("log~", InletIdx::new(0), false, mode));
        assert!(w.is_empty(), "{:?}", w);
        assert!(q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
        let r = insert_binop_vars(&q);
        assert_eq!(sigs_into_0(&r).len(), 1, "{:?}", mode);
        assert!(!r
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
        assert!(r.node(NodeId::new(0)).unwrap().args.is_empty());
        // A bang (an empty list, `biquad~`'s coefficients) or a list into `biquad~` keeps its edge.
        for src in ["loadbang", "msg 0.1 0.2 0.3 0.4 0.5", "msg "] {
            let p = pm(
                &["biquad~ 0.5 0 1 0 0", "loadbang", src, "dac~"],
                &[(1, 0, 2, 0), (2, 0, 0, 0), (0, 0, 3, 0)],
                mode,
            );
            let (q, w) = drop_plain_inlet_messages_named(&p);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, src, w);
            let r = insert_binop_vars(&q);
            assert!(
                r.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(2) && e.dst_node == NodeId::new(0)),
                "{:?} {}",
                mode,
                src
            );
        }
    }
    for (obj, _) in MAINSIG {
        let (q, w) =
            drop_plain_inlet_messages_named(&pp(obj, InletIdx::new(0), false, CompatMode::Hvcc));
        let env = obj.starts_with("env~");
        if env {
            assert_eq!(w.len(), 1, "{}: {:?}", obj, w);
            assert!(
                w[0].line().contains("(hvcc: the inlet is a plain [inlet~]"),
                "{:?}",
                w
            );
        } else {
            assert!(w.is_empty(), "{}: {:?}", obj, w);
        }
        assert_eq!(
            q.edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)),
            !env,
            "{}",
            obj
        );
        assert!(sigs_into_0(&insert_binop_vars(&q)).is_empty(), "{}", obj);
    }
}

/// A source that may send a lowered or refused method of a sink's main inlet (`set` of `throw~`, `clear` of
/// `delwrite~`) keeps its edge; only the float box goes through the `sig~`. The method box is also fed at run time (an
/// `[r pin]`): a `throw~`'s `set` that only load time sends is its name instead. (`s~` has no `set`: a `set` box into
/// it is Pd's post, `desugar/sigset_tests.rs`.)
#[test]
fn a_method_into_a_sink_keeps_its_edge() {
    for mode in PD_MODES {
        for (obj, m) in [("throw~ x", "set y"), ("delwrite~ d 100", "clear")] {
            let p = pm(
                &[
                    obj,
                    "loadbang",
                    "msg 2",
                    &format!("msg {m}"),
                    "dac~",
                    "r pin",
                ],
                &[
                    (1, 0, 2, 0),
                    (1, 0, 3, 0),
                    (5, 0, 3, 0),
                    (2, 0, 0, 0),
                    (3, 0, 0, 0),
                ],
                mode,
            );
            let (q, w) = drop_plain_inlet_messages_named(&p);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
            let r = insert_binop_vars(&q);
            let v = r
                .nodes
                .iter()
                .find(|n| n.name == "sig~" && n.index > NodeId::new(4))
                .expect("a sig~");
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(2) && e.dst_node == v.index));
            assert!(
                r.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)),
                "{:?} {}",
                mode,
                obj
            );
        }
    }
}

/// An argument-less `log~` whose left inlet takes floats over a signal on its right inlet is marked
/// [`PD_LOG_MSG_VALUE`] (Pd's reverse scalar form), its `sig~` in front of inlet 0; over a message-only or empty right
/// inlet it is left unmarked (the two-scalar form). A list of two or more atoms into a `log~`'s left inlet goes through
/// a hidden `unpack f f`, with or without an argument (Pd's `obj_list`: atom 2 into the base inlet, atom 1 into the
/// value; `pdlang-codegen`'s `logsig_tests` render it); hvcc mode keeps every edge.
#[test]
fn log_left_scalar_forms() {
    // [log~ <arg>] (0), [osc~ 3] (1), [loadbang] (2), [msg <m>( (3), [dac~] (4), [msg 2( (5); `right`: what feeds
    // inlet 1 (1: the osc~, 5: the message, none).
    let p = |arg: &str, m: &str, right: Option<usize>, mode: CompatMode| {
        let mut conns = vec![(2, 0, 3, 0), (3, 0, 0, 0), (0, 0, 4, 0), (2, 0, 5, 0)];
        if let Some(s) = right {
            conns.push((s, 0, 0, 1));
        }
        let obj = format!("log~{arg}");
        let msg = format!("msg {m}");
        pm(
            &[&obj, "osc~ 3", "loadbang", &msg, "dac~", "msg 2"],
            &conns,
            mode,
        )
    };
    let marked = |r: &Patch| matches!(r.node(NodeId::new(0)).unwrap().args.first(), Some(Arg::Sym(s)) if s == PD_LOG_MSG_VALUE);
    for mode in PD_MODES {
        for (right, mark) in [(Some(1), true), (Some(5), false), (None, false)] {
            let (q, _) = drop_plain_inlet_messages_named(&p("", "3", right, mode));
            let r = insert_binop_vars(&q);
            assert_eq!(marked(&r), mark, "{:?} right {:?}", mode, right);
            let v = r
                .nodes
                .iter()
                .find(|n| n.name == "sig~" && n.index > NodeId::new(5))
                .expect("a sig~");
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(3) && e.dst_node == v.index));
            assert!(r.edges.iter().any(|e| e.src_node == v.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(0)));
            // the base stays as it was (`pdlang-codegen`'s `pd_log_tilde_inlets` reads it)
            assert_eq!(
                r.edges.iter().any(|e| e.dst_node == NodeId::new(0)
                    && e.dst_inlet == InletIdx::new(1)
                    && Some(e.src_node.untyped()) == right),
                right.is_some()
            );
            // (a message base is the lowering's own rewrite, after this desugar)
            if right != Some(5) {
                let _ = planned(&p("", "3", right, mode));
            }
        }
        for (arg, m) in [
            (" 2", "8 4"),
            ("", "8 4"),
            (" 2", "list 8 4"),
            ("", "\\$1 4"),
        ] {
            let (q, _) = drop_plain_inlet_messages_named(&p(arg, m, None, mode));
            let r = insert_binop_vars(&q);
            let what = format!("{mode:?} log~{arg} [{m}(");
            assert!(
                !r.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)),
                "{what}"
            );
            // the box's list goes through an `unpack f f`: atom 2 into the base inlet, atom 1 into the value's `sig~`
            let u = r.nodes.iter().find(|n| n.name == "unpack").expect(&what);
            assert_eq!(u.args, vec![Arg::Sym("f".into()); 2], "{what}");
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(3) && e.dst_node == u.index));
            assert!(r.edges.iter().any(|e| e.src_node == u.index
                && e.src_outlet == OutletIdx::new(1)
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(1)));
            let v = r.nodes.iter().find(|n| n.name == "sig~").expect(&what);
            assert!(r.edges.iter().any(|e| e.src_node == u.index
                && e.src_outlet == OutletIdx::new(0)
                && e.dst_node == v.index));
            assert!(r.edges.iter().any(|e| e.src_node == v.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(0)));
        }
        // a one-atom list is a float
        let (q, _) = drop_plain_inlet_messages_named(&p(" 2", "list 8", None, mode));
        assert!(!insert_binop_vars(&q)
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
    }
    let (q, _) = drop_plain_inlet_messages_named(&p("", "3", Some(1), CompatMode::Hvcc));
    let r = insert_binop_vars(&q);
    assert!(r
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
    assert!(!marked(&r));
}

/// A float into `dac~`'s inlet 1, and into inlet 2 of `dac~ 1 2 2`, with no signal there is that inlet's Pd scalar in
/// the pd modes (a `sig~`, the plan builds); beside a signal it is ignored, with its warning; hvcc mode keeps the
/// edge (the control plan refuses it with the signal-only-object text).
#[test]
fn a_float_into_a_dac_inlet_is_its_scalar() {
    // [dac~ <args>] (0), [osc~ 300] (1) -> inlet 0, [loadbang] (2) -> [msg 0.25( (3) -> inlet `k`; `mixed`: the osc~
    // into inlet `k` too.
    let p = |obj: &str, k: usize, mixed: bool, mode: CompatMode| {
        let mut conns = vec![(1, 0, 0, 0), (2, 0, 3, 0), (3, 0, 0, k)];
        if mixed {
            conns.push((1, 0, 0, k));
        }
        pm(&[obj, "osc~ 300", "loadbang", "msg 0.25"], &conns, mode)
    };
    for mode in PD_MODES {
        for (obj, k) in [("dac~", 1), ("dac~ 1 2 2", 2), ("dac~ 1 2 2", 1)] {
            let (q, w) = drop_plain_inlet_messages_named(&p(obj, k, false, mode));
            assert!(w.is_empty(), "{:?} {} {}: {:?}", mode, obj, k, w);
            let r = insert_binop_vars(&q);
            let v = r
                .nodes
                .iter()
                .find(|n| n.name == "sig~" && n.index > NodeId::new(3))
                .expect("a sig~");
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(3) && e.dst_node == v.index));
            assert!(r.edges.iter().any(|e| e.src_node == v.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(k)));
            assert!(!r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
            let _ = planned(&p(obj, k, false, mode));
            let (q, w) = drop_plain_inlet_messages_named(&p(obj, k, true, mode));
            assert_eq!(w.len(), 1, "{:?} {} {}: {:?}", mode, obj, k, w);
            assert!(w[0].line().contains("is ignored, as in Pd"), "{:?}", w);
            assert!(!q
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
        }
    }
    let (q, w) = drop_plain_inlet_messages_named(&p("dac~", 1, false, CompatMode::Hvcc));
    assert!(w.is_empty(), "{:?}", w);
    let r = insert_binop_vars(&q);
    assert!(r
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
    let e = plan_err(&r);
    assert!(e.contains("signal-only object `dac~`"), "{}", e);
}

/// The control plan's refusal of `r` (after the GUI desugar).
fn plan_err(r: &Patch) -> String {
    match super::super::ControlPlan::build(&desugar_gui(r)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("the control plan builds"),
    }
}
