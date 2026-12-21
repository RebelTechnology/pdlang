//! Pd's DSP sort kept for a lowering (`DspWalkScope`): inside a scope a patch's second walk is its first, which is the
//! walk without the scope; another patch is walked on its own; once the scope ends a changed patch is walked again.

use super::{pd_dsp_order_tab, pd_dsp_walk, pd_dsp_walk_uncached, DspWalkScope};
use crate::lower::*;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

fn loaded(text: &str) -> Patch {
    let (mut p, _) =
        pdlang_front::pdtree::load_patch_file_mode("t.pd", text, CompatMode::Libpd).expect("loads");
    p.compat = CompatMode::Libpd;
    p
}

/// A table writer and reader at the root (Pd's flat sort).
const FLAT: &str = "#N canvas 0 0 400 400 10;\n\
    #X obj 10 10 osc~ 440;\n\
    #X obj 10 40 tabwrite~ t;\n\
    #X obj 10 70 phasor~ 3;\n\
    #X obj 10 100 tabread~ t;\n\
    #X obj 10 130 dac~;\n\
    #X obj 200 10 table t 64;\n\
    #X connect 0 0 1 0;\n\
    #X connect 2 0 3 0;\n\
    #X connect 3 0 4 0;\n\
    #X connect 3 0 4 1;\n";

/// The reader inside a sub-patch (Pd's sort canvas by canvas).
const NESTED: &str = "#N canvas 0 0 400 400 10;\n\
    #X obj 10 10 osc~ 440;\n\
    #X obj 10 40 tabwrite~ t;\n\
    #N canvas 0 0 300 300 sub 0;\n\
    #X obj 10 10 phasor~ 3;\n\
    #X obj 10 40 tabread~ t;\n\
    #X obj 10 70 outlet~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X restore 10 70 pd sub;\n\
    #X obj 10 130 dac~;\n\
    #X obj 200 10 table t 64;\n\
    #X connect 0 0 1 0;\n\
    #X connect 2 0 3 0;\n\
    #X connect 2 0 3 1;\n";

#[test]
fn second_walk_in_a_scope_is_the_first() {
    for (what, text) in [("flat", FLAT), ("nested", NESTED)] {
        let p = loaded(text);
        let fresh = pd_dsp_walk(&p);
        assert!(fresh.is_some(), "{what}: Pd's order is modelled");
        {
            let _scope = DspWalkScope::new(&p);
            assert!(
                DspWalkScope::lookup(&p).is_none(),
                "{what}: nothing kept before the first walk"
            );
            let first = pd_dsp_walk(&p);
            assert_eq!(
                DspWalkScope::lookup(&p),
                Some(first.clone()),
                "{what}: the first walk is kept"
            );
            let second = pd_dsp_walk(&p);
            assert_eq!(second, first, "{what}: the second walk is the first");
            assert_eq!(
                first, fresh,
                "{what}: the kept walk is the walk without the scope"
            );
            assert_eq!(
                pd_dsp_order_tab(&p),
                fresh
                    .as_ref()
                    .map(|w| w.order.iter().map(|&n| NodeId::new(n)).collect()),
                "{what}: the table order is the kept walk's"
            );
        }
        assert!(
            DspWalkScope::lookup(&p).is_none(),
            "{what}: the walk ends with the scope"
        );
    }
}

#[test]
fn another_patch_in_the_scope_is_walked_on_its_own() {
    let p = loaded(FLAT);
    let q = loaded(NESTED);
    let _scope = DspWalkScope::new(&p);
    let wp = pd_dsp_walk(&p);
    let wq = pd_dsp_walk(&q);
    assert_eq!(wq, pd_dsp_walk_uncached(&q));
    assert_ne!(wp, wq, "the two patches sort differently");
    assert!(
        DspWalkScope::lookup(&q).is_none(),
        "no walk kept for a patch outside the scope"
    );
}

#[test]
fn a_patch_changed_after_its_scope_is_walked_again() {
    let mut p = loaded(FLAT);
    let before = {
        let _scope = DspWalkScope::new(&p);
        pd_dsp_walk(&p)
    };
    // the writer's source becomes the reader's output: the `tabwrite~` now runs after the `tabread~`
    let e = p
        .edges
        .iter_mut()
        .find(|e| e.src_node == NodeId::new(0) && e.dst_node == NodeId::new(1))
        .expect("osc~ -> tabwrite~");
    e.src_node = NodeId::new(3);
    let _scope = DspWalkScope::new(&p);
    let after = pd_dsp_walk(&p);
    assert_eq!(after, pd_dsp_walk_uncached(&p));
    assert_ne!(after, before, "the changed patch's walk");
}
