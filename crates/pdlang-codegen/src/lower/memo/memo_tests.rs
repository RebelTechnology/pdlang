//! Unit tests of `lower/memo.rs`: memo keys are equal only when their family and every field are.

use super::*;
use std::collections::{HashMap, HashSet};

/// Node ids around the canvas stride (`SUB_BASE` = 2^20) and the 32-bit sign bit, where packed keys could collide.
const NODES: [usize; 7] = [
    0,
    1,
    1 << 20,
    (1 << 20) + 1,
    1 << 31,
    (1 << 31) + 1,
    u32::MAX as usize,
];

/// Every key family, as a constructor of up to three fields (the fields a family does not have are ignored).
type Family = (&'static str, usize, fn(usize, usize, usize) -> MemoKey);

fn families() -> Vec<Family> {
    vec![
        ("node", 1, |a, _, _| node_key(NodeId::new(a))),
        ("zero_inlet", 1, |a, _, _| zero_inlet_key(NodeId::new(a))),
        ("hip_inner", 2, |a, b, _| hip_inner_key(NodeId::new(a), b)),
        ("clip_inner", 1, |a, _, _| clip_inner_key(NodeId::new(a))),
        ("wrap_inner", 1, |a, _, _| wrap_inner_key(NodeId::new(a))),
        ("cos_inner", 2, |a, b, _| cos_inner_key(NodeId::new(a), b)),
        ("unop_abs", 2, |a, b, _| unop_abs_key(NodeId::new(a), b)),
        ("catch_elem", 2, |a, b, _| catch_elem_key(NodeId::new(a), b)),
        ("fanin_add", 3, |a, b, c| {
            fanin_add_key(NodeId::new(a), InletIdx::new(b), c)
        }),
        ("bp_coef", 2, |a, b, _| bp_coef_key(NodeId::new(a), b)),
        ("lop_coef", 2, |a, b, _| lop_coef_key(a, b)),
        ("vcf_inner", 2, |a, b, _| vcf_inner_key(NodeId::new(a), b)),
        ("vcf_coef", 2, |a, b, _| vcf_coef_key(a, b)),
        ("pd_bq_coef", 2, |a, b, _| pd_bq_coef_key(NodeId::new(a), b)),
        ("pd_coef", 2, |a, b, _| {
            pd_coef_key(NodeId::new(a), InletIdx::new(b))
        }),
        ("pd_slop", 2, |a, b, _| {
            pd_slop_key(NodeId::new(a), InletIdx::new(b))
        }),
        ("hv_tab", 2, |a, b, _| hv_tab_key(NodeId::new(a), b)),
        ("sigexpr_out", 2, |a, b, _| {
            sigexpr_out_key(NodeId::new(a), OutletIdx::new(b))
        }),
        ("adc_out", 2, |a, b, _| {
            adc_out_key(NodeId::new(a), OutletIdx::new(b))
        }),
        ("cfilt_out1", 1, |a, _, _| cfilt_out1_key(NodeId::new(a))),
        ("root_gate", 1, |a, _, _| root_gate_key(a)),
        ("unit_out", 2, |a, b, _| unit_out_key(NodeId::new(a), b)),
        ("tabrecv_ring", 1, |a, _, _| {
            tabrecv_ring_key(NodeId::new(a))
        }),
        ("tick_run_slot", 1, |a, _, _| pd_tick_run_slot_key(a)),
        ("tick_run_osc", 1, |a, _, _| pd_tick_run_osc_key(a)),
        ("tick_run_tabosc", 1, |a, _, _| pd_tick_run_tabosc_key(a)),
        ("phase_run", 1, |a, _, _| pd_phase_run_key(a)),
        ("phase_run_next", 1, |a, _, _| pd_phase_run_next_key(a)),
    ]
}

/// Two keys of one family that differ in one field are unequal and are two entries of a `HashMap`, for every field
/// of every family and node ids past 2^20 and 2^31.
#[test]
fn keys_differing_in_one_field_are_distinct() {
    for (name, arity, make) in families() {
        for &a in &NODES {
            for (b, c) in [(0, 0), (1, 2), (7, 5)] {
                let base = make(a, b, c);
                let mut changed = vec![make(a ^ 1, b, c)];
                if arity >= 2 {
                    changed.push(make(a, b + 1, c));
                }
                if arity >= 3 {
                    changed.push(make(a, b, c + 1));
                }
                for k in changed {
                    assert_ne!(base, k, "{name}({a}, {b}, {c})");
                    let mut m = HashMap::new();
                    m.insert(base, 1);
                    m.insert(k, 2);
                    assert_eq!(
                        m.len(),
                        2,
                        "{name}({a}, {b}, {c}): {base:?} and {k:?} share an entry"
                    );
                    assert_eq!(m[&base], 1);
                }
                assert_eq!(
                    base,
                    make(a, b, c),
                    "{name} is not a function of its fields"
                );
            }
        }
    }
}

/// Keys of two families never meet, whatever their fields: in particular a node id of 2^20 or 2^31 is never any
/// other family's key (the packed keys of a 32-bit host overlapped there).
#[test]
fn keys_of_different_families_are_distinct() {
    let mut all: HashSet<MemoKey> = HashSet::new();
    let mut n = 0;
    for (_, _, make) in families() {
        for &a in &NODES {
            for (b, c) in [(0, 0), (1, 2)] {
                all.insert(make(a, b, c));
                n += 1;
            }
        }
    }
    // Within a family, a one-field family repeats its key for each (b, c): count those once.
    let repeats: usize = families()
        .iter()
        .filter(|(_, arity, _)| *arity == 1)
        .count()
        * NODES.len();
    assert_eq!(all.len(), n - repeats);
    for flag in [
        MemoKey::TabrecvTick,
        MemoKey::TickRun,
        MemoKey::TaboscRun,
        MemoKey::PhasorRun,
    ] {
        assert!(all.insert(flag), "{flag:?}");
    }
}

/// A node key keeps its node: `as_node` / `expect_node` give it back and `Display` prints it as the node index.
#[test]
fn a_node_key_is_its_node() {
    for &a in &NODES {
        let k = node_key(NodeId::new(a));
        assert_eq!(k.as_node(), Some(NodeId::new(a)));
        assert_eq!(k.expect_node(), NodeId::new(a));
        assert_eq!(k.to_string(), a.to_string());
    }
    assert_eq!(
        fanin_add_key(NodeId::new(3), InletIdx::new(0), 1).as_node(),
        None
    );
}

/// A node index past 32 bits is refused, never wrapped onto another node's key.
#[cfg(target_pointer_width = "64")]
#[test]
#[should_panic(expected = "does not fit a NodeId")]
fn a_node_index_past_32_bits_is_refused() {
    node_key(NodeId::new(1 << 32));
}
