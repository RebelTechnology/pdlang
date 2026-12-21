//! A root `s~` / `r~` block send and a root `throw~` / `catch~` ring in a patch with a block unit (a `block~ 128`
//! canvas): the cut tick places each read as Pd's DSP order has it (`build.rs` `bgm_units`). A reader Pd runs after its
//! sender reads the sender's input, evaluated in the reader's own segment; one Pd runs before it reads the block the
//! sender stored a tick ago, a block-ring read (`Signal::VarRead`) the first segment seeds from the sender's ring and a
//! later segment takes through a tap, while the ring's input is a sink of the last segment. A `catch~` sums one such
//! term per `throw~`, each placed by its own throw's order. The renders against libpd: the tests/cases/srunit.mk rows
//! `srun_*`.
use super::super::*;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A `block~ 128` canvas `osc~ 220 -> outlet~`.
const SRC_UNIT: &str =
    "#N canvas 0 22 450 300 u128 0;\n#X obj 20 20 osc~ 220;\n#X obj 20 50 outlet~;\n\
                        #X obj 20 80 block~ 128;\n#X connect 0 0 1 0;\n#X restore 20 20 pd u128;\n";

/// A `block~ 128` canvas `inlet~ -> *~ 0.5 -> outlet~`.
const PASS_UNIT: &str =
    "#N canvas 0 22 450 300 u128 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 *~ 0.5;\n\
                         #X obj 20 80 outlet~;\n#X obj 20 110 block~ 128;\n#X connect 0 0 1 0;\n\
                         #X connect 1 0 2 0;\n#X restore 20 20 pd u128;\n";

/// A root patch of `boxes` in creation order (`"u"` the unit `unit`, any other text an object box), then an idle
/// `r pin`; `wires` are `(from box, outlet, to box, inlet)` by the boxes' indices (each box's node index).
fn patch(unit: &str, boxes: &[&str], wires: &[(usize, usize, usize, usize)]) -> String {
    let mut t = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, b) in boxes.iter().enumerate() {
        if *b == "u" {
            t.push_str(unit);
        } else {
            t.push_str(&format!("#X obj 20 {} {};\n", 50 + 30 * i, b));
        }
    }
    t.push_str("#X obj 400 20 r pin;\n");
    for (a, o, b, i) in wires {
        t.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    t
}

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Builds `text` and returns the cut tick's view by memo key.
fn plan_of(text: &str, mode: CompatMode) -> unit::KeyPlanView {
    unit::KEY_PLAN.with(|p| *p.borrow_mut() = None);
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    m.verify().expect("verifies");
    unit::KEY_PLAN
        .with(|p| p.borrow().clone())
        .expect("a cut tick was planned")
}

fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|_| ());
    r.expect_err("refused").into_text()
}

/// Where the plan places `key`: the segment that evaluates it, the segments that take it through a tap, and whether
/// it is a block-ring read.
fn place(v: &unit::KeyPlanView, key: MemoKey) -> (Option<usize>, Vec<usize>, bool) {
    let seg = v.evals.iter().position(|e| e.contains(&key));
    let taps = (0..v.tapped.len())
        .filter(|s| v.tapped[*s].contains(&key))
        .collect();
    (seg, taps, v.rings.contains(&key))
}

/// Every shape's plan has two segments: the unit's loop (0), then the last one (1).
fn plans(text: &str) -> Vec<(CompatMode, unit::KeyPlanView)> {
    MODES
        .iter()
        .map(|m| {
            let v = plan_of(text, *m);
            assert_eq!((v.evals.len(), v.tapped.len()), (2, 2), "{:?}", m);
            (*m, v)
        })
        .collect()
}

/// `osc~ 440 -> s~ x` and `r~ x -> *~ 0.1 -> dac~` right, the unit into `*~ 0.1 -> dac~` left; the `r~` created
/// after the `s~` (`rfirst` false: boxes 0 `osc~`, 1 `s~`, 2 `r~`) or before it (0 `r~`, 1 `osc~`, 2 `s~`).
fn send_beside(rfirst: bool) -> String {
    let b = if rfirst {
        ["r~ x", "osc~ 440", "s~ x"]
    } else {
        ["osc~ 440", "s~ x", "r~ x"]
    };
    let (o, s, r) = if rfirst { (1, 2, 0) } else { (0, 1, 2) };
    patch(
        SRC_UNIT,
        &[b[0], b[1], b[2], "u", "*~ 0.1", "*~ 0.1", "dac~"],
        &[
            (o, 0, s, 0),
            (r, 0, 4, 0),
            (4, 0, 6, 1),
            (3, 0, 5, 0),
            (5, 0, 6, 0),
        ],
    )
}

/// Created after its `s~`, the `r~` runs before it in Pd's DSP order: it reads the block stored a tick ago, a ring
/// read segment 0 seeds and taps for the last segment, where `dac~` reads it; the ring's input (`osc~ 440`) is a sink
/// of the last segment.
#[test]
fn an_r_pd_runs_before_its_s_reads_the_ring_from_segment_0() {
    for (mode, v) in plans(&send_beside(false)) {
        assert_eq!(
            place(&v, node_key(NodeId::new(2))),
            (Some(0), vec![1], true),
            "{:?}",
            mode
        );
        assert_eq!(
            place(&v, node_key(NodeId::new(0))),
            (Some(1), vec![], false),
            "{:?}",
            mode
        );
        assert_eq!(v.rings.len(), 1, "{:?}", mode);
    }
}

/// Created before its `s~`, the `r~` runs after it: it is the `s~`'s input (`osc~ 440`), evaluated in the last segment
/// beside the `dac~` it feeds; no ring.
#[test]
fn an_r_pd_runs_after_its_s_reads_the_input_in_the_last_segment() {
    for (mode, v) in plans(&send_beside(true)) {
        assert_eq!(
            place(&v, node_key(NodeId::new(0))),
            (None, vec![], false),
            "{:?}",
            mode
        );
        assert_eq!(
            place(&v, node_key(NodeId::new(1))),
            (Some(1), vec![], false),
            "{:?}",
            mode
        );
        assert!(v.rings.is_empty(), "{:?}", mode);
    }
}

/// `osc~ 440 -> throw~ y`, `osc~ 330 -> throw~ y` and `catch~ y -> *~ 0.1 -> dac~` right, the unit into `*~ 0.1 ->
/// dac~` left, in the creation order `order` (each of "a" / "b" the throw of 440 / 330 with its `osc~` before it, "c"
/// the `catch~`). Returns the patch and the boxes of the `catch~`, the 440 `osc~` and the 330 `osc~`.
fn throws_beside(order: [&str; 3]) -> (String, [usize; 3]) {
    let mut boxes: Vec<&str> = Vec::new();
    let (mut c, mut a, mut b) = (0, 0, 0);
    for k in order {
        match k {
            "a" => {
                a = boxes.len();
                boxes.extend(["osc~ 440", "throw~ y"]);
            }
            "b" => {
                b = boxes.len();
                boxes.extend(["osc~ 330", "throw~ y"]);
            }
            _ => {
                c = boxes.len();
                boxes.push("catch~ y");
            }
        }
    }
    boxes.extend(["u", "*~ 0.1", "*~ 0.1", "dac~"]);
    let u = 5;
    let t = patch(
        SRC_UNIT,
        &boxes,
        &[
            (a, 0, a + 1, 0),
            (b, 0, b + 1, 0),
            (c, 0, u + 1, 0),
            (u + 1, 0, u + 3, 1),
            (u, 0, u + 2, 0),
            (u + 2, 0, u + 3, 0),
        ],
    );
    (t, [c, a, b])
}

/// Created after both throws, the `catch~` runs before them: each throw's term is a ring read of segment 0, tapped
/// for the last, where the sum feeds `dac~`; both throws' inputs are sinks of the last segment.
#[test]
fn a_catch_pd_runs_before_both_throws_sums_two_ring_reads() {
    let (t, [c, a, b]) = throws_beside(["a", "b", "c"]);
    for (mode, v) in plans(&t) {
        for j in [0, 2] {
            let k = catch_elem_key(NodeId::new(c), j);
            assert_eq!(place(&v, k), (Some(0), vec![1], true), "{:?} {}", mode, j);
        }
        assert_eq!(v.rings.len(), 2, "{:?}", mode);
        assert_eq!(place(&v, node_key(NodeId::new(c))).0, Some(1), "{:?}", mode);
        for o in [a, b] {
            assert_eq!(
                place(&v, node_key(NodeId::new(o))),
                (Some(1), vec![], false),
                "{:?}",
                mode
            );
        }
    }
}

/// Created before both throws, the `catch~` runs after them: the sum of both throws' inputs, evaluated in the last
/// segment; no ring.
#[test]
fn a_catch_pd_runs_after_both_throws_sums_their_inputs_in_the_last_segment() {
    let (t, [c, a, b]) = throws_beside(["c", "a", "b"]);
    for (mode, v) in plans(&t) {
        assert!(v.rings.is_empty(), "{:?}", mode);
        for n in [c, a, b] {
            assert_eq!(
                place(&v, node_key(NodeId::new(n))),
                (Some(1), vec![], false),
                "{:?}",
                mode
            );
        }
    }
}

/// Created between the throws, the `catch~` runs after the later one and before the earlier one: one ring read of
/// segment 0 (the earlier throw's, whose input is a sink of the last segment) beside the later throw's input,
/// evaluated in the last segment with the sum.
#[test]
fn a_catch_between_its_throws_sums_one_ring_read_and_one_input() {
    let (t, [c, a, b]) = throws_beside(["a", "c", "b"]);
    for (mode, v) in plans(&t) {
        assert_eq!(v.rings.len(), 1, "{:?}", mode);
        let k = *v.rings.iter().next().expect("one ring");
        assert!(matches!(k, MemoKey::CatchElem { .. }), "{:?} {:?}", mode, k);
        assert_eq!(place(&v, k), (Some(0), vec![1], true), "{:?}", mode);
        for n in [c, a, b] {
            assert_eq!(
                place(&v, node_key(NodeId::new(n))),
                (Some(1), vec![], false),
                "{:?}",
                mode
            );
        }
    }
}

/// The unit's output into `s~ x` (or `throw~ x`) and `r~ x` (`catch~ x`) `-> *~ 0.1 -> dac~` both channels, the boxes
/// `boxes` in creation order (`"u"` the unit). Returns the patch and the boxes of the reader and the sender.
fn unit_fed(boxes: [&str; 3]) -> (String, usize, usize) {
    let find = |p: &[&str]| boxes.iter().position(|b| p.contains(b)).expect("box");
    let (u, s, r) = (
        find(&["u"]),
        find(&["s~ x", "throw~ x"]),
        find(&["r~ x", "catch~ x"]),
    );
    let t = patch(
        SRC_UNIT,
        &[boxes[0], boxes[1], boxes[2], "*~ 0.1", "dac~"],
        &[(u, 0, s, 0), (r, 0, 3, 0), (3, 0, 4, 0), (3, 0, 4, 1)],
    );
    (t, r, s)
}

/// A unit created after its `s~` and `r~` runs first of the three in Pd's DSP order, so the `s~` it feeds runs before
/// the `r~`: the `r~` is the unit's output, read in the last segment; no ring.
#[test]
fn a_unit_created_last_feeds_its_s_before_the_r_runs() {
    let (t, r, _) = unit_fed(["r~ x", "s~ x", "u"]);
    for (mode, v) in plans(&t) {
        assert!(v.rings.is_empty(), "{:?}", mode);
        assert_eq!(
            place(&v, node_key(NodeId::new(r))),
            (None, vec![], false),
            "{:?}",
            mode
        );
    }
}

/// A unit created first runs after the reader: the `r~` (or `catch~`) reads the ring in segment 0, tapped for the
/// last; the ring's input, the unit's output, is a sink of the last segment.
#[test]
fn a_unit_created_first_feeds_a_ring_its_reader_reads_a_tick_late() {
    for b in [
        ["u", "s~ x", "r~ x"],
        ["u", "r~ x", "s~ x"],
        ["u", "throw~ x", "catch~ x"],
    ] {
        let (t, r, _) = unit_fed(b);
        for (mode, v) in plans(&t) {
            assert_eq!(
                place(&v, node_key(NodeId::new(r))),
                (Some(0), vec![1], true),
                "{:?} {:?}",
                mode,
                b
            );
            assert_eq!(v.rings.len(), 1, "{:?} {:?}", mode, b);
        }
    }
}

/// `osc~ 440 -> s~ x` (or `throw~ x`), `r~ x` (`catch~ x`) into the unit `inlet~ -> *~ 0.5 -> outlet~`, the unit into
/// `*~ 0.1 -> dac~` both channels; the boxes `boxes` in creation order (`"u"` the unit). Returns the patch and the
/// boxes of the reader and the `osc~`.
fn into_unit(boxes: [&str; 4]) -> (String, usize, usize) {
    let find = |p: &[&str]| boxes.iter().position(|b| p.contains(b)).expect("box");
    let (o, s) = (find(&["osc~ 440"]), find(&["s~ x", "throw~ x"]));
    let (r, u) = (find(&["r~ x", "catch~ x"]), find(&["u"]));
    let t = patch(
        PASS_UNIT,
        &[boxes[0], boxes[1], boxes[2], boxes[3], "*~ 0.1", "dac~"],
        &[
            (o, 0, s, 0),
            (r, 0, u, 0),
            (u, 0, 4, 0),
            (4, 0, 5, 0),
            (4, 0, 5, 1),
        ],
    );
    (t, r, o)
}

/// Created after its sender, a reader into the unit reads the ring in segment 0, the unit's loop (no tap: the last
/// segment reads only the unit's output); the ring's input is a sink of the last segment.
#[test]
fn a_ring_read_into_the_unit_is_seeded_in_segment_0() {
    for b in [
        ["osc~ 440", "s~ x", "r~ x", "u"],
        ["osc~ 440", "throw~ x", "catch~ x", "u"],
    ] {
        let (t, r, o) = into_unit(b);
        for (mode, v) in plans(&t) {
            assert_eq!(
                place(&v, node_key(NodeId::new(r))),
                (Some(0), vec![], true),
                "{:?} {:?}",
                mode,
                b
            );
            assert_eq!(
                place(&v, node_key(NodeId::new(o))),
                (Some(1), vec![], false),
                "{:?} {:?}",
                mode,
                b
            );
        }
    }
}

/// Created before its `s~`, an `r~` into the unit is the `s~`'s input, evaluated in segment 0 where it feeds the unit;
/// no ring.
#[test]
fn an_r_pd_runs_after_its_s_feeds_the_unit_the_input_in_segment_0() {
    let (t, r, o) = into_unit(["r~ x", "osc~ 440", "s~ x", "u"]);
    for (mode, v) in plans(&t) {
        assert!(v.rings.is_empty(), "{:?}", mode);
        assert_eq!(
            place(&v, node_key(NodeId::new(r))),
            (None, vec![], false),
            "{:?}",
            mode
        );
        assert_eq!(
            place(&v, node_key(NodeId::new(o))),
            (Some(0), vec![], false),
            "{:?}",
            mode
        );
    }
}

/// `r~ x` into the unit and the unit's output into `s~ x` (a loop through the ring) and `*~ 0.1 -> dac~`: the `r~`,
/// created first, runs before the `s~` and reads the ring in segment 0.
#[test]
fn a_ring_closes_a_loop_through_the_unit() {
    let t = patch(
        PASS_UNIT,
        &["r~ x", "u", "s~ x", "*~ 0.1", "dac~"],
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (1, 0, 3, 0),
            (3, 0, 4, 0),
            (3, 0, 4, 1),
        ],
    );
    for (mode, v) in plans(&t) {
        assert_eq!(
            place(&v, node_key(NodeId::new(0))),
            (Some(0), vec![], true),
            "{:?}",
            mode
        );
    }
}

/// A metro-driven `tabplay~` (node 4) whose done outlet is connected, beside the unit: the player steps in the last
/// segment, where its done test reads its phase, and no tap carries it.
#[test]
fn a_done_connected_tabplay_beside_the_unit_steps_in_the_last_segment() {
    let t = format!(
        "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array tp 32 float 1;\n\
         #X coords 0 1 32 -1 200 140 1 0 0;\n#X restore 20 20 graph;\n{}#X obj 20 80 loadbang;\n\
         #X obj 20 110 metro 10;\n#X obj 20 140 tabplay~ tp;\n#X obj 20 170 print done;\n#X obj 20 200 *~ 0.1;\n\
         #X obj 20 230 *~ 0.1;\n#X obj 20 260 dac~;\n#X obj 20 290 r pin;\n#X connect 2 0 3 0;\n\
         #X connect 9 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 6 0;\n#X connect 4 1 5 0;\n#X connect 6 0 8 1;\n\
         #X connect 1 0 7 0;\n#X connect 7 0 8 0;\n",
        SRC_UNIT
    );
    for (mode, v) in plans(&t) {
        assert_eq!(
            place(&v, node_key(NodeId::new(4))),
            (Some(1), vec![], false),
            "{:?}",
            mode
        );
    }
}

/// A done-connected `tabplay~` (node 2) whose signal feeds the unit's `inlet~` would step through the tick in the
/// unit's segment, before the last segment's done test: refused by name.
#[test]
fn a_done_connected_tabplay_into_the_unit_is_refused() {
    let t = format!(
        "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array tp 32 float 1;\n\
         #X coords 0 1 32 -1 200 140 1 0 0;\n#X restore 20 20 graph;\n#X obj 20 80 metro 10;\n\
         #X obj 20 110 tabplay~ tp;\n#X obj 20 140 print done;\n{}#X obj 20 200 dac~;\n#X obj 20 230 loadbang;\n\
         #X obj 20 260 r pin;\n#X connect 6 0 1 0;\n#X connect 7 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n",
        PASS_UNIT
    );
    for mode in MODES {
        assert_eq!(
            refusal(&t, mode),
            "`tabplay~` (node 2) has its done outlet connected and its signal is read before the tick's last segment \
             (by a block unit's input or an early `tabwrite~`), which steps it through the tick before the done test \
             there: not built",
            "{:?}",
            mode
        );
    }
}
