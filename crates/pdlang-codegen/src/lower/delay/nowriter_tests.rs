//! A delay reader of a line no `delwrite~` writes in the pd modes: Pd's `dsp` method adds a zero vector
//! (d_delay.c:299-300, 422-423), so the reader is a zero read (`DelayPlan::zero_reads`) with the `missing-delwrite`
//! warning naming Pd's post, none for the empty name Pd posts nothing for; hvcc mode keeps its refusals.

use super::pdvd_tests::{jit, pd, tree};
use super::*;
use pdlang_control::control::warn;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `[<r>]` (fed `sig~ 1` unless a `delread~`) into the left `dac~` inlet, `osc~ 440` into the right, plus `extra`
/// boxes after them; the reader is node 1.
fn patch(r: &str, extra: &[&str]) -> String {
    let mut objs = vec!["sig~ 1", r, "dac~", "osc~ 440"];
    objs.extend_from_slice(extra);
    let mut conns = vec![(1, 0, 2, 0), (3, 0, 2, 1)];
    if !r.starts_with("delread~") {
        conns.push((0, 0, 1, 0));
    }
    pd(&objs, &conns)
}

/// The plan of `text` in `m` and the warnings its build raised.
fn plan_warned(text: &str, m: CompatMode) -> (Result<DelayPlan, Diag>, Vec<warn::Warning>) {
    let p = tree(text, m);
    warn::collect(|| DelayPlan::build(&p))
}

/// The left channel is the reader's zeros, the right the tone.
fn renders_zeros(text: &str, m: CompatMode) {
    let (l, r) = jit(&tree(text, m), 48000.0, 8);
    assert!(l.iter().all(|x| x.to_bits() == 0), "{m:?}: {:?}", &l[..8]);
    assert!(r.iter().any(|x| *x != 0.0), "{m:?}");
}

#[test]
fn nowriter_each_reader_reads_zeros_with_the_warning() {
    for m in PD_MODES {
        for (r, post) in [
            ("vd~ name", "delread4~: name: no such delwrite~"),
            ("delread4~ name", "delread4~: name: no such delwrite~"),
            ("delread~ name 5", "delread~: name: no such delwrite~"),
        ] {
            let text = patch(r, &[]);
            let (plan, ws) = plan_warned(&text, m);
            let plan = plan.unwrap_or_else(|e| panic!("{m:?} {r}: {e}"));
            assert_eq!(plan.zero_reads, vec![NodeId::new(1)], "{m:?} {r}");
            assert!(plan.tables.is_empty() && plan.readers.is_empty() && plan.vds.is_empty());
            assert_eq!(ws.len(), 1, "{m:?} {r}: {ws:?}");
            assert_eq!(ws[0].name, warn::MISSING_DELWRITE);
            assert_eq!(ws[0].node, Some(NodeId::new(1)));
            let class = r.split(' ').next().unwrap();
            assert_eq!(
                ws[0].text,
                format!(
                    "`{class}` (node 1): no `delwrite~` writes `name`, so it outputs zeros, as in Pd (Pd posts \
                     `{post}`)"
                ),
                "{m:?} {r}"
            );
            renders_zeros(&text, m);
        }
    }
}

#[test]
fn nowriter_vd_beside_a_table_warns_and_reads_zeros() {
    // The `table del-name` is no delay line in Pd: the plan does not take it (hvcc's zero table is hvcc mode's).
    for m in PD_MODES {
        let text = patch("vd~ name", &["table del-name 1024"]);
        let (plan, ws) = plan_warned(&text, m);
        let plan = plan.unwrap_or_else(|e| panic!("{m:?}: {e}"));
        assert_eq!(plan.zero_reads, vec![NodeId::new(1)], "{m:?}");
        assert!(plan.tables.is_empty(), "{m:?}");
        assert_eq!(ws.len(), 1, "{m:?}: {ws:?}");
        assert_eq!(ws[0].name, warn::MISSING_DELWRITE);
        renders_zeros(&text, m);
    }
}

#[test]
fn nowriter_the_empty_name_reads_zeros_without_a_warning() {
    for m in PD_MODES {
        for r in ["delread~ 0 10", "vd~ 0", "delread4~ 0"] {
            let text = patch(r, &[]);
            let (plan, ws) = plan_warned(&text, m);
            let plan = plan.unwrap_or_else(|e| panic!("{m:?} {r}: {e}"));
            assert_eq!(plan.zero_reads, vec![NodeId::new(1)], "{m:?} {r}");
            assert!(ws.is_empty(), "{m:?} {r}: {ws:?}");
            renders_zeros(&text, m);
        }
    }
}

#[test]
fn nowriter_a_named_delread_without_a_delay_time_stays_refused() {
    for m in PD_MODES {
        let (plan, ws) = plan_warned(&patch("delread~ name", &[]), m);
        let e = plan.err().unwrap_or_else(|| panic!("{m:?}"));
        assert!(e.text().contains("has no delay time"), "{m:?}: {e}");
        assert!(ws.is_empty(), "{m:?}: {ws:?}");
    }
}

#[test]
fn nowriter_hvcc_mode_keeps_its_refusals() {
    for (r, want) in [
        (
            "vd~ name",
            "vd~ (node 1) reads table `name` but no delwrite~ writes it (and there is no `table del-name <size>`)",
        ),
        (
            "delread~ name 5",
            "delread~ (node 1) reads table `name` but no delwrite~ writes it",
        ),
        ("vd~ 0", "vd~ (node 1) has a numeric table name `0`: not supported (unverified)"),
    ] {
        let (plan, ws) = plan_warned(&patch(r, &[]), CompatMode::Hvcc);
        let e = plan.err().unwrap_or_else(|| panic!("{r}"));
        assert_eq!(e.text(), want, "{r}");
        assert!(ws.is_empty(), "{r}: {ws:?}");
    }
    // A bare table beside it: hvcc's zero table, no warning.
    let (plan, ws) = plan_warned(
        &patch("vd~ name", &["table del-name 1024"]),
        CompatMode::Hvcc,
    );
    assert_eq!(plan.expect("builds").tables[0].bare, Some(1024));
    assert!(ws.is_empty(), "{ws:?}");
}
