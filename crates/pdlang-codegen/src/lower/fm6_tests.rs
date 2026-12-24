use super::*;
use pdlang_front::ids::NodeId;

const P70A: &str = include_str!(
    "../../../../crates/pdlang-codegen/testdata/fm6/probes/p70a_two_snaps_sub_outlet_order.pd"
);
const P70B: &str = include_str!(
    "../../../../crates/pdlang-codegen/testdata/fm6/probes/p70b_nested_subs_outlet_order.pd"
);
const P70C: &str = include_str!(
    "../../../../crates/pdlang-codegen/testdata/fm6/probes/p70c_unconnected_outlet_leaf.pd"
);

fn parse(pd: &str) -> Patch {
    pdlang_front::pdtree::parse_patch_file("t.pd", pd).expect("parses")
}

const B: usize = pdparse::SUB_BASE;

/// The S5 flattening records every control outlet of a sub-canvas with its in-canvas sources,
/// connected in the parent (p70a's two) or not (p70c's outlet 2, fed by `+ 1`); a flat patch records none.
#[test]
fn hv_outlets_recorded() {
    let p = parse(P70A);
    // snapshot~ and no outlet~: the historical flattening, so `canvases` (S5-only) stays empty
    assert!(p.canvases.is_empty());
    assert_eq!(p.hv_tree.get(&1), Some(&(0, 1)));
    assert_eq!(
        p.hv_outlets.get(&(NodeId::new(B + 5))),
        Some(&vec![NodeId::new(B + 4)])
    );
    assert_eq!(
        p.hv_outlets.get(&(NodeId::new(B + 6))),
        Some(&vec![NodeId::new(B + 3)])
    );
    assert_eq!(p.hv_outlets.len(), 2);
    let p = parse(P70C);
    assert_eq!(
        p.hv_outlets.get(&(NodeId::new(B + 6))),
        Some(&vec![NodeId::new(B + 5)])
    );
    assert_eq!(p.hv_outlets.len(), 3);
    let flat = parse(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
    );
    assert!(flat.hv_outlets.is_empty());
}

/// Rule G: the outlet leaves decide. p70a: outlet object 5 (sig~ 7's snapshot~) is the first leaf;
/// p70b: the same one level up (`pd Y` before `pd X` inside `pd outer`); p70c: an UNCONNECTED outlet (object 6,
/// via `+ 1`) puts sig~ 3's snapshot~ first -- the delay model refuses that shape (its `+ 1` leaf).
#[test]
fn snap_order_follows_outlet_leaves() {
    let hv = |pd: &str| {
        let mut p = parse(pd);
        p.compat = pdparse::CompatMode::Hvcc;
        p
    };
    let p = hv(P70A);
    assert_eq!(
        HvGraphs::snap(&p).before(NodeId::new(B + 4), NodeId::new(B + 3)),
        Ok(true)
    );
    assert_eq!(
        hv_snap_order(&p, &[NodeId::new(B + 3), NodeId::new(B + 4)]),
        Ok(vec![1, 0])
    );
    let p = hv(P70B);
    let (x, y) = (NodeId::new(2 * B + 2), NodeId::new(3 * B + 2));
    assert_eq!(HvGraphs::snap(&p).before(y, x), Ok(true));
    assert_eq!(hv_snap_order(&p, &[x, y]), Ok(vec![1, 0]));
    let p = hv(P70C);
    assert_eq!(
        HvGraphs::snap(&p).before(NodeId::new(B + 3), NodeId::new(B + 4)),
        Ok(true)
    );
    assert_eq!(
        hv_snap_order(&p, &[NodeId::new(B + 4), NodeId::new(B + 3)]),
        Ok(vec![1, 0])
    );
    assert!(HvGraphs::delay(&p)
        .before(NodeId::new(B + 3), NodeId::new(B + 4))
        .is_err());
}

/// In libpd / pdlang mode hvcc's per-graph order does not apply: the snapshot~s keep the plan order, as in a flat
/// patch (a Pd `snapshot~` outputs when its control inlet is banged).
#[test]
fn pd_modes_keep_the_plan_order_of_nested_snapshots() {
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        let mut p = parse(P70A);
        p.compat = mode;
        assert_eq!(
            hv_snap_order(&p, &[NodeId::new(B + 3), NodeId::new(B + 4)]),
            Ok(vec![0, 1]),
            "{:?}",
            mode
        );
    }
}

/// The delay-line model's texts, byte for byte (HvWhat).
#[test]
fn delay_texts_unchanged() {
    let p = parse(P70C);
    let e = HvGraphs::delay(&p)
        .before(NodeId::new(B + 3), NodeId::new(B + 4))
        .unwrap_err();
    assert_eq!(
            e.text(),
            "`snapshot~` inside the sub-patch sends a message out of it on the path of a delay-line read / write: \
             hvcc's leaf there is the sub-patch's `outlet`, whose place in the signal order pdlang does not model"
        );
    // p70a's chronos-free shape without the `+ 1`: the "same" text for a leaf of unknown class.
    let q = parse(
            "#N canvas 0 0 450 300 10;\n#N canvas 0 0 400 300 s 0;\n#X obj 10 10 sig~ 3;\n#X obj 10 60 snapshot~;\n\
             #X obj 200 10 sig~ 7;\n#X obj 200 60 snapshot~;\n#X obj 200 90 + 1;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 1 0 4 1;\n#X restore 10 50 pd s;\n\
             #X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n",
        );
    assert_eq!(
            HvGraphs::delay(&q).before(NodeId::new(B + 1), NodeId::new(B + 3)).unwrap_err().text(),
            "`+` ends a path through a delay-line read / write inside a signal sub-patch: whether hvcc keeps it \
             in place or re-adds it at the end of its graph (reduce) is not modelled"
        );
}
