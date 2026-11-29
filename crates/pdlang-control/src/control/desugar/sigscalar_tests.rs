//! A control float into a signal inlet of `vcf~` (inlets 0 / 1), `samphold~` (inlets 0 / 1) or `bp~` (inlet 0)
//! ([`pd_sigscalar_inlet`]): libpd / pdlang mode keep it as the inlet's Pd scalar, a message-driven `sig~ 0` that
//! [`insert_binop_vars`] puts in front of the inlet, when no signal is connected there; with a signal connected the
//! float is ignored (dropped, with its warning), as in Pd; hvcc mode drops it as before. The rows vs libpd: the
//! compliance suite's p340 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p340*`).

use super::*;
use crate::pdparse::CompatMode;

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
fn pp(obj: &str, inlet: usize, mixed: bool, mode: CompatMode) -> Patch {
    let mut sig = String::new();
    if inlet != 0 {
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
        .filter(|n| n.name == "sig~" && n.index > 5)
        .collect()
}

#[test]
fn a_float_into_a_signal_inlet_is_its_pd_scalar() {
    for mode in PD_MODES {
        for (obj, k) in LIFTED {
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, k, false, mode));
            assert!(w.is_empty(), "{:?} {} inlet {}: {:?}", mode, obj, k, w);
            assert!(
                q.node(4).is_some(),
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
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == var.index && e.dst_node == 0 && e.dst_inlet == k));
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == 4 && e.dst_node == var.index && e.dst_inlet == 0));
            assert!(
                !r.edges.iter().any(|e| e.src_node == 4 && e.dst_node == 0),
                "{} {}: the float goes through the sig~",
                obj,
                k
            );
            assert_eq!(
                r.node(0).map(|n| n.args.clone()),
                q.node(0).map(|n| n.args.clone()),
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
            let (q, w) = drop_plain_inlet_messages_named(&pp(obj, k, true, mode));
            assert_eq!(w.len(), 1, "{:?} {} {}", mode, obj, k);
            assert_eq!(w[0].name, super::super::warn::IGNORED_SIGNAL_MESSAGE);
            assert!(!q.edges.iter().any(|e| e.src_node == 4 && e.dst_node == 0));
            assert!(
                q.node(4).is_none(),
                "{} {}: the msg box that only fed it goes",
                obj,
                k
            );
            assert!(q
                .edges
                .iter()
                .any(|e| e.src_node == 1 && e.dst_node == 0 && e.dst_inlet == k));
            assert!(new_sigs(&insert_binop_vars(&q)).is_empty(), "{} {}", obj, k);
        }
    }
}

/// hvcc mode: the drop and its warning text are unchanged.
#[test]
fn hvcc_mode_drops_the_float() {
    for (obj, k) in LIFTED {
        let (q, w) = drop_plain_inlet_messages(&pp(obj, k, false, CompatMode::Hvcc));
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
        assert!(!q.edges.iter().any(|e| e.src_node == 4 && e.dst_node == 0));
        assert!(q.node(4).is_none());
    }
}

/// The float inlets (`bp~` 1 / 2, `vcf~` 2) are control inlets in every mode: kept, silent, and given no `sig~`.
#[test]
fn float_inlets_are_untouched() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        for (obj, k) in [
            ("bp~ 1000 5", 1),
            ("bp~ 1000 5", 2),
            ("vcf~ 1", 2),
            ("bp~", 1),
        ] {
            let p = pp(obj, k, false, mode);
            let (q, w) = drop_plain_inlet_messages_named(&p);
            assert!(w.is_empty(), "{:?} {} {}: {:?}", mode, obj, k, w);
            assert_eq!(q.edges.len(), p.edges.len(), "{:?} {} {}", mode, obj, k);
            assert!(
                new_sigs(&insert_binop_vars(&q)).is_empty(),
                "{:?} {} {}",
                mode,
                obj,
                k
            );
        }
    }
}
