//! A root `tabsend~` and its root `tabreceive~` in a patch with a block unit (a `block~ 128` canvas): the cut tick
//! places each read as Pd's DSP order has it (`build.rs` `bgm_units`, `unit.rs` `is_seeded_leaf`). A receiver Pd runs
//! after the sender reads the sender's input in the receiver's own segment; one Pd runs before it reads the sender's
//! ring, which the first segment seeds and a later segment takes through a tap, while the ring's input is a sink of the
//! last segment. The renders against libpd: the tests/cases/tsunit.mk rows `tsun_*`.
use super::super::*;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The array `ts` (64 points) and a `block~ 128` canvas (`osc~ 220 -> outlet~`): nodes 0 and 1 of every patch here.
const HEAD: &str = "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array ts 64 float 1;\n\
     #X coords 0 1 64 -1 200 140 1 0 0;\n#X restore 20 20 graph;\n#N canvas 0 22 450 300 u128 0;\n\
     #X obj 20 20 osc~ 220;\n#X obj 20 50 outlet~;\n#X obj 20 80 block~ 128;\n#X connect 0 0 1 0;\n\
     #X restore 20 50 pd u128;\n";

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The node index of the root box `name` (the only one of its class).
fn node_of(p: &pdlang_front::pdparse::Patch, name: &str) -> usize {
    let mut it = p.nodes.iter().filter(|n| n.name == name);
    let n = it.next().unwrap_or_else(|| panic!("no {}", name)).index;
    assert!(it.next().is_none(), "one {}", name);
    n
}

/// Builds `text` and returns the cut tick's view of its `tabreceive~` reads.
fn plan_of(text: &str, mode: CompatMode) -> unit::TabPlanView {
    unit::TAB_PLAN.with(|p| *p.borrow_mut() = None);
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    m.verify().expect("verifies");
    unit::TAB_PLAN
        .with(|p| p.borrow().clone())
        .expect("a cut tick was planned")
}

fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|_| ());
    r.expect_err("refused")
}

/// `osc~ 440 -> tabsend~ ts` and `tabreceive~ ts -> *~ 0.1 -> dac~` right, the unit into `*~ 0.1 -> dac~` left; the
/// receiver created after the sender (`rfirst` false) or before it.
fn beside(rfirst: bool) -> String {
    let (o, w, r) = if rfirst { (3, 4, 2) } else { (2, 3, 4) };
    let mut boxes = vec![""; 3];
    boxes[o - 2] = "#X obj 20 80 osc~ 440;\n";
    boxes[w - 2] = "#X obj 20 110 tabsend~ ts;\n";
    boxes[r - 2] = "#X obj 20 140 tabreceive~ ts;\n";
    format!(
        "{}{}#X obj 20 170 *~ 0.1;\n#X obj 20 200 *~ 0.1;\n#X obj 20 230 dac~;\n#X obj 20 260 r pin;\n\
         #X connect 1 0 6 0;\n#X connect 6 0 7 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 5 0;\n#X connect 5 0 7 1;\n",
        HEAD,
        boxes.concat(),
        o,
        w,
        r
    )
}

/// The unit's output into `tabsend~ ts`; `tabreceive~ ts -> *~ 0.1 -> dac~` both channels.
fn unit_in(rfirst: bool) -> String {
    let (w, r) = if rfirst { (3, 2) } else { (2, 3) };
    let mut boxes = vec![""; 2];
    boxes[w - 2] = "#X obj 20 80 tabsend~ ts;\n";
    boxes[r - 2] = "#X obj 20 110 tabreceive~ ts;\n";
    format!(
        "{}{}#X obj 20 140 *~ 0.1;\n#X obj 20 170 dac~;\n#X obj 20 200 r pin;\n\
         #X connect 1 0 {} 0;\n#X connect {} 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n",
        HEAD,
        boxes.concat(),
        w,
        r
    )
}

/// `tabreceive~ ts` into a `block~ 128` canvas (`inlet~ -> *~ 0.5 -> outlet~`) into `*~ 0.1 -> dac~`; `osc~ 440 ->
/// tabsend~ ts`, created before the receiver (`rfirst` false) or after it (nodes: 0 the array, then 1 the canvas, 2 /
/// 3 / 4 the receiver, `osc~` and `tabsend~` in creation order, 5 `*~`, 6 `dac~`, 7 `r pin`).
fn into_unit(rfirst: bool) -> String {
    let (r, o, w) = if rfirst { (1, 3, 4) } else { (3, 1, 2) };
    let u = if rfirst { 2 } else { 4 };
    let mut boxes = vec![String::new(); 4];
    boxes[r - 1] = "#X obj 20 50 tabreceive~ ts;\n".to_string();
    boxes[o - 1] = "#X obj 20 110 osc~ 440;\n".to_string();
    boxes[w - 1] = "#X obj 20 140 tabsend~ ts;\n".to_string();
    boxes[u - 1] = "#N canvas 0 22 450 300 u128 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 *~ 0.5;\n\
                    #X obj 20 80 outlet~;\n#X obj 20 110 block~ 128;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                    #X restore 20 80 pd u128;\n"
        .to_string();
    format!(
        "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array ts 64 float 1;\n\
         #X coords 0 1 64 -1 200 140 1 0 0;\n#X restore 20 20 graph;\n{}#X obj 20 170 *~ 0.1;\n#X obj 20 200 dac~;\n\
         #X obj 20 230 r pin;\n#X connect {} 0 {} 0;\n#X connect {} 0 5 0;\n#X connect {} 0 {} 0;\n\
         #X connect 5 0 6 0;\n#X connect 5 0 6 1;\n",
        boxes.concat(),
        r,
        u,
        u,
        o,
        w
    )
}

/// The view of a plan of two segments (the unit's loop, then the last one).
fn two(evals: [&[(usize, bool)]; 2], tapped: [&[usize]; 2]) -> unit::TabPlanView {
    unit::TabPlanView {
        evals: evals.iter().map(|v| v.to_vec()).collect(),
        tapped: tapped.iter().map(|v| v.to_vec()).collect(),
    }
}

/// Created after its sender, the receiver runs before it in Pd's DSP order: it copies the point stored a tick ago, a
/// ring read segment 0 seeds and taps for the last segment, where `dac~` reads it (and where the ring's input is a sink).
#[test]
fn a_receiver_pd_runs_before_its_sender_reads_the_ring_from_segment_0() {
    let t = beside(false);
    let p = parsed(&t, CompatMode::Libpd);
    let r = node_of(&p, "tabreceive~");
    assert_eq!((node_of(&p, "tabsend~"), r), (3, 4));
    for mode in MODES {
        assert_eq!(
            plan_of(&t, mode),
            two([&[(r, true)], &[]], [&[], &[r]]),
            "{:?}",
            mode
        );
    }
}

/// Created before its sender, the receiver runs after it: it reads the sender's input at the same sample, evaluated in
/// the last segment beside the `dac~` it feeds.
#[test]
fn a_receiver_pd_runs_after_its_sender_reads_the_input_in_the_last_segment() {
    let t = beside(true);
    let p = parsed(&t, CompatMode::Libpd);
    let r = node_of(&p, "tabreceive~");
    assert_eq!((node_of(&p, "tabsend~"), r), (4, 2));
    for mode in MODES {
        assert_eq!(
            plan_of(&t, mode),
            two([&[], &[(r, false)]], [&[], &[]]),
            "{:?}",
            mode
        );
    }
}

/// A sender whose input is the unit's output runs after the unit, so Pd runs the receiver first in either creation
/// order: a ring read of segment 0, tapped for the last; the ring's input (the unit's output) is a sink of the last.
#[test]
fn a_sender_of_a_units_output_is_read_through_its_ring() {
    for rfirst in [false, true] {
        let t = unit_in(rfirst);
        let r = node_of(&parsed(&t, CompatMode::Libpd), "tabreceive~");
        for mode in MODES {
            assert_eq!(
                plan_of(&t, mode),
                two([&[(r, true)], &[]], [&[], &[r]]),
                "{:?} rfirst {}",
                mode,
                rfirst
            );
        }
    }
}

/// A receiver into the unit is evaluated in segment 0, the unit's loop: through the ring (created after its sender),
/// or with the sender's input evaluated there too (created before it); the last segment reads only the unit's output.
#[test]
fn a_receiver_into_the_unit_is_read_in_segment_0() {
    for (rfirst, ring) in [(false, true), (true, false)] {
        let t = into_unit(rfirst);
        let r = node_of(&parsed(&t, CompatMode::Libpd), "tabreceive~");
        for mode in MODES {
            assert_eq!(
                plan_of(&t, mode),
                two([&[(r, ring)], &[]], [&[], &[]]),
                "{:?} rfirst {}",
                mode,
                rfirst
            );
        }
    }
}

/// With a control `tabread` of the table on the run-time queue, the sender stores each point into the table's queue
/// cells: its store (keyed by the sender) is the ring's input, a sink of the last segment, after the receiver's ring
/// read of segment 0.
#[test]
fn a_sender_storing_into_queue_cells_stores_in_the_last_segment() {
    let t = format!(
        "{}#X obj 20 290 metro 10;\n#X msg 20 320 5;\n#X obj 20 350 tabread ts;\n#X obj 20 380 print T;\n\
         #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 12 0;\n",
        beside(false)
    );
    let p = parsed(&t, CompatMode::Libpd);
    let (w, r) = (node_of(&p, "tabsend~"), node_of(&p, "tabreceive~"));
    for mode in MODES {
        assert_eq!(
            plan_of(&t, mode),
            two([&[(r, true)], &[(w, false)]], [&[], &[r]]),
            "{:?}",
            mode
        );
    }
}

/// An `s~` / `r~` block ring beside the unit is not carried by a cut tick: refused with the text the table writers
/// share (`osc~ 440 -> s~ x`, `r~ x -> *~ 0.1 -> dac~` right).
#[test]
fn a_block_send_beside_the_unit_keeps_its_refusal() {
    let t = format!(
        "{}#X obj 20 80 osc~ 440;\n#X obj 20 110 s~ x;\n#X obj 20 140 r~ x;\n#X obj 20 170 *~ 0.1;\n\
         #X obj 20 200 *~ 0.1;\n#X obj 20 230 dac~;\n#X obj 20 260 r pin;\n#X connect 1 0 6 0;\n#X connect 6 0 7 0;\n\
         #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 7 1;\n",
        HEAD
    );
    let b = node_of(&parsed(&t, CompatMode::Libpd), "block~");
    for mode in MODES {
        assert_eq!(
            refusal(&t, mode),
            format!(
                "block~ (node {}) is a block unit, and a patch with a block unit does not build table writers or \
                 `tabreceive~` yet",
                b
            ),
            "{:?}",
            mode
        );
    }
}
