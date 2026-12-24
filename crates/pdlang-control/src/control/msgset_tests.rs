//! A `set` message into a message box on the pd-mode run-time queue (`QSim::pd_msg_set`, src/g_text.c
//! `message_set`): a box of one message of floats and symbols (or none), wired from a message box starting with `set`,
//! holds its floats in state cells, one per place of the longest shape it or a setter gives, plus a shape cell when the
//! shapes differ; a `set` of one of those shapes replaces them with no output, and any later message makes the box
//! output the shape it now holds (none: nothing). The `add*` methods, a `set` holding a run-time symbol or a shape no
//! setter gives, and a `set` into any other box are refused by name; hvcc mode keeps its output (the box's own atoms).
//! The renders against libpd are the compliance test suite's p342 rows (tests/patches/vanobj/p342*,
//! tests/cases/vanobj.mk), mset rows (tests/patches/mset, tests/cases/mset.mk) and msets rows (tests/patches/msets,
//! tests/cases/msets.mk).
use super::super::*;
use super::{QUEUE_MSG_EDIT_REFUSAL, QUEUE_MSG_SET_BOX_REFUSAL, QUEUE_MSG_SET_SHAPE_REFUSAL};
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PROBES: &str = concat!(
    concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
    "/tests/patches/vanobj"
);
/// tests/tools/plibpd.py's render length (94 blocks of 512 frames): the metro ticks at 0 .. 1000 ms.
const SAMPLES: u64 = 94 * 512;

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn probe(row: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}.pd", PROBES, row);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

/// The queue plan's prints as `label: atoms` on its reference machine (48 kHz), without times.
fn prints(p: &Patch) -> Vec<String> {
    let q = build_queue(&desugar_gui(p)).unwrap_or_else(|e| panic!("lowers: {}", e));
    q.run(48000.0, SAMPLES)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build_queue(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A metro 200 counter: [t b f]'s right outlet into the box `set_text`, then its left outlet's bang into the box
/// `box_text` (as `sender` -> box when `via` is given: the setter's output passes through that object first), which
/// prints `W`.
fn counter_patch(set_text: &str, box_text: &str, via: Option<&str>, mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 200;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f;\n\
         #X msg 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 print W;\n",
        set_text, box_text
    );
    let mut wires = String::from(
        "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n",
    );
    match via {
        Some(obj) => {
            body.push_str(&format!("#X obj 0 0 {};\n", obj));
            wires.push_str("#X connect 5 0 8 0;\n#X connect 8 0 6 0;\n");
        }
        None => wires.push_str("#X connect 5 0 6 0;\n"),
    }
    pt(&(body + &wires), mode)
}

/// Pd 0.56-5's console for each patch without times (libpd's trace of the p342 rows, both pd modes, identical).
const PD_PRINTS: [(&str, &[&str]); 6] = [
    // qms1: a same-shape `set`, then the bang
    (
        "p342a_set_one_float",
        &["W: 0", "W: 1", "W: 2", "W: 3", "W: 4", "W: 5"],
    ),
    // qms2: a two-atom `set` (`set 1 $1`)
    (
        "p342b_set_two_floats",
        &[
            "W: 1 0", "W: 1 110", "W: 1 220", "W: 1 330", "W: 1 440", "W: 1 550",
        ],
    ),
    // qms6: the set box's output triggers another box, which outputs its own atoms
    (
        "p342c_set_retriggers_box",
        &[
            "X: 0.1", "W: 0", "X: 0.1", "W: 1", "X: 0.1", "W: 2", "X: 0.1", "W: 3", "X: 0.1",
            "W: 4", "X: 0.1", "W: 5",
        ],
    ),
    // a constant `set` at load, before the metro's first bang
    (
        "p342f_set_before_first_bang",
        &[
            "W: 0.25 330",
            "W: 0.25 330",
            "W: 0.25 330",
            "W: 0.25 330",
            "W: 0.25 330",
            "W: 0.25 330",
        ],
    ),
    // a metro 110 sets, a metro 300 bangs: the last set before each bang is read
    (
        "p342g_sets_between_bangs",
        &["W: 0", "W: 2", "W: 5", "W: 8"],
    ),
    // one setter into two boxes
    (
        "p342h_set_two_boxes",
        &[
            "W: 0", "X: 0", "W: 1", "X: 1", "W: 2", "X: 2", "W: 3", "X: 3", "W: 4", "X: 4", "W: 5",
            "X: 5",
        ],
    ),
];

#[test]
fn a_set_into_a_message_box_replaces_its_atoms_as_pd_does() {
    for m in PD_MODES {
        for (row, want) in PD_PRINTS {
            assert_eq!(prints(&probe(row, m)), *want, "{:?} {}", m, row);
        }
    }
}

#[test]
fn a_set_into_a_box_holds_one_cell_per_atom_and_outputs_nothing() {
    for m in PD_MODES {
        // `set 1 $1` into [1 343.75(: two cells; the setter is never banged here, so the box prints its creation atoms
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 200;\n#X msg 0 0 set 1 \\$1;\n#X msg 0 0 1 343.75;\n\
             #X obj 0 0 print W;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            m,
        );
        assert_eq!(prints(&p)[0], "W: 1 343.75", "{:?}", m);
        let q = build_queue(&desugar_gui(&p)).expect("lowers");
        assert!(
            q.cells.windows(2).any(|w| w == [1.0, 343.75]),
            "{:?} {:?}",
            m,
            q.cells
        );
        // a `set` alone: no print at all
        let mut p = counter_patch("set \\$1", "0.9", None, m);
        // drop the bang wire ([t b f] outlet 0 -> the box): only the `set` reaches it
        p.edges
            .retain(|e| !(e.src_node == NodeId::new(4) && e.src_outlet == OutletIdx::new(0)));
        assert!(prints(&p).is_empty(), "{:?}", m);
    }
}

#[test]
fn a_set_of_constant_symbols_replaces_the_boxs_atoms_as_pd_does() {
    for m in PD_MODES {
        // a symbol and a `$k`; a symbol alone, of the box's own count; a symbol into an empty box; `bang`, `symbol`
        // and `list` first, which the box's responder sends as a bang, a symbol and a float list
        let n = |f: &dyn Fn(i32) -> String| (0..6).map(f).collect::<Vec<String>>();
        for (set, b, want) in [
            ("set foo \\$1", "0.9", n(&|i| format!("W: foo {}", i))),
            ("set foo", "0.9", n(&|_| "W: foo".to_string())),
            ("set foo \\$1", "", n(&|i| format!("W: foo {}", i))),
            ("set bang", "0.9", n(&|_| "W: bang".to_string())),
            ("set symbol foo", "", n(&|_| "W: symbol foo".to_string())),
            ("set list \\$1 2", "", n(&|i| format!("W: {} 2", i))),
        ] {
            let p = counter_patch(set, b, None, m);
            assert_eq!(prints(&p), want, "{:?} {} into [{}(", m, set, b);
        }
    }
}

#[test]
fn a_symbol_shape_and_a_float_shape_share_a_shape_cell() {
    for m in PD_MODES {
        // `set foo $1` into [0.9(: shapes [f] (code 1, the box's own) and [foo f] (code -1); value cells 0.9 and 0, then
        // the shape cell at 1
        let p = counter_patch("set foo \\$1", "0.9", None, m);
        let q = build_queue(&desugar_gui(&p)).expect("lowers");
        assert!(
            q.cells.windows(3).any(|w| w == [0.9, 0.0, 1.0]),
            "{:?} {:?}",
            m,
            q.cells
        );
        // never set: the box keeps its own float through the shape cell's branch
        let mut p = counter_patch("set foo \\$1", "0.9", None, m);
        p.edges
            .retain(|e| !(e.src_node == NodeId::new(4) && e.src_outlet == OutletIdx::new(1)));
        assert_eq!(prints(&p), ["W: 0.9"; 6], "{:?}", m);
        // [foo 1( set only by `set foo $1`: one shape, no shape cell; a value cell for each place, 0 at the symbol's
        let p = counter_patch("set foo \\$1", "foo 1", None, m);
        let q = build_queue(&desugar_gui(&p)).expect("lowers");
        assert!(
            q.cells.windows(2).any(|w| w == [0.0, 1.0]),
            "{:?} {:?}",
            m,
            q.cells
        );
        let want: Vec<String> = (0..6).map(|n| format!("W: foo {}", n)).collect();
        assert_eq!(prints(&p), want, "{:?}", m);
    }
}

/// libpd's trace of the msets rows (tests/patches/msets, tests/cases/msets.mk) without times and without the `pin`
/// bang's extra tick at 0: ticks 0 .. 1000 ms of `[metro 100]`, the counter `n` 0 .. 10.
fn msets_prints(row: &str) -> Vec<String> {
    let mut v = Vec::new();
    for n in 0..=10 {
        match row {
            "mss_a_symset" => {
                v.push(format!("X: foo {}", n));
                v.push(format!("R: {}", n));
            }
            // `[moses 1]`'s left outlet passes `[mod 2]`'s 0: the setter's `$1` is 0
            "mss_b_symbox" => {
                let held = match n {
                    0 => "X: foo 1",
                    _ if n % 2 == 1 => "X: bar 0 2",
                    _ => "X: 5",
                };
                v.push(held.to_string());
                v.push(if n % 2 == 0 { "X: bar 0 2" } else { "X: 5" }.to_string());
            }
            "mss_c_symthenfloat" => {
                v.push(if n == 0 { "X: 7" } else { "X: 3" }.to_string());
                v.push("X: foo".to_string());
                v.push("X: 3".to_string());
            }
            _ => panic!("no row {}", row),
        }
    }
    v
}

#[test]
fn a_box_of_symbols_set_by_shapes_of_symbols_and_floats_follows_pd() {
    for m in PD_MODES {
        for row in ["mss_a_symset", "mss_b_symbox", "mss_c_symthenfloat"] {
            let path = format!("{}/../msets/{}.pd", PROBES, row);
            let text = std::fs::read_to_string(&path).expect("probe file");
            let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
            p.compat = m;
            assert_eq!(prints(&p), msets_prints(row), "{:?} {}", m, row);
        }
    }
}

#[test]
fn a_set_of_a_run_time_symbol_or_another_shape_is_refused_by_name() {
    for m in PD_MODES {
        // a dollar symbol: the setter's `foo$1` is a symbol made at run time
        let e = refusal(&counter_patch("set foo\\$1", "0.9", None, m));
        assert!(e.contains(QUEUE_MSG_SET_SHAPE_REFUSAL), "{:?}: {}", m, e);
        // `set foo` through [t a], beside a `[set 1(` the loadbang bangs: the box holds floats alone
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 200;\n#X msg 0 0 set foo;\n#X obj 0 0 t a;\n#X msg 0 0 set 1;\n\
             #X msg 0 0 0.9;\n#X obj 0 0 print W;\n#X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 1 0 5 0;\n\
             #X connect 5 0 6 0;\n",
            m,
        );
        let e = refusal(&p);
        assert!(e.contains(QUEUE_MSG_SET_SHAPE_REFUSAL), "{:?}: {}", m, e);
    }
}

/// libpd's trace of the mset rows (tests/patches/mset, tests/cases/mset.mk) without times and without the `pin`
/// bang's extra tick at 0 (the queue plan here takes no host event): ticks 0 .. 1000 ms of `[metro 100]`, the
/// counter `n` 0 .. 10.
fn mset_prints(row: &str) -> Vec<String> {
    let mut v = Vec::new();
    for n in 0..=10 {
        match row {
            "mset_a_setempty" => v.push("X: 7".to_string()),
            "mset_b_onetotwo" => {
                v.push(format!("X: {} 7", n));
                v.push("U: 7".to_string());
            }
            "mset_c_bareset" => v.push(format!("X: {}", n)),
            "mset_d_twosetters" if n % 2 == 0 => v.push("X: 1 2 3".to_string()),
            "mset_d_twosetters" => v.push("X: 1".to_string()),
            _ => panic!("no row {}", row),
        }
    }
    v
}

fn mset_probe(row: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/../mset/{}.pd", PROBES, row);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

#[test]
fn a_set_that_changes_the_boxs_count_outputs_the_new_atoms_as_pd_does() {
    for m in PD_MODES {
        for row in [
            "mset_a_setempty",
            "mset_b_onetotwo",
            "mset_c_bareset",
            "mset_d_twosetters",
        ] {
            assert_eq!(
                prints(&mset_probe(row, m)),
                mset_prints(row),
                "{:?} {}",
                m,
                row
            );
        }
    }
}

#[test]
fn a_set_into_an_empty_box_fills_it() {
    for m in PD_MODES {
        // the box prints nothing until the first `set`, then the counter's float
        let p = counter_patch("set \\$1", "", None, m);
        let want: Vec<String> = (0..6).map(|n| format!("W: {}", n)).collect();
        assert_eq!(prints(&p), want, "{:?}", m);
        // a bang before any `set` sends nothing: the setter wired, never reached
        let mut p = counter_patch("set \\$1", "", None, m);
        p.edges
            .retain(|e| !(e.src_node == NodeId::new(4) && e.src_outlet == OutletIdx::new(1)));
        assert!(prints(&p).is_empty(), "{:?}", m);
    }
}

#[test]
fn a_set_of_two_floats_into_a_one_float_box_adds_a_count_cell() {
    for m in PD_MODES {
        // qms3: `set $1 7` into [0.9(: value cells 0.9 and 0 (past the box's own atom), then the count cell, 1
        let p = counter_patch("set \\$1 7", "0.9", None, m);
        let want: Vec<String> = (0..6).map(|n| format!("W: {} 7", n)).collect();
        assert_eq!(prints(&p), want, "{:?}", m);
        let q = build_queue(&desugar_gui(&p)).expect("lowers");
        assert!(
            q.cells.windows(3).any(|w| w == [0.9, 0.0, 1.0]),
            "{:?} {:?}",
            m,
            q.cells
        );
        // never set: the box keeps its one float through the count cell's branch
        let mut p = counter_patch("set \\$1 7", "0.9", None, m);
        p.edges
            .retain(|e| !(e.src_node == NodeId::new(4) && e.src_outlet == OutletIdx::new(1)));
        assert_eq!(prints(&p), ["W: 0.9"; 6], "{:?}", m);
    }
}

#[test]
fn a_set_of_one_float_into_a_two_float_box_shrinks_it() {
    for m in PD_MODES {
        let p = counter_patch("set \\$1", "1 343.75", None, m);
        let want: Vec<String> = (0..6).map(|n| format!("W: {}", n)).collect();
        assert_eq!(prints(&p), want, "{:?}", m);
    }
}

#[test]
fn a_bare_set_empties_the_box() {
    for m in PD_MODES {
        // every tick empties [0.9( before its bang: nothing prints
        assert!(
            prints(&counter_patch("set", "0.9", None, m)).is_empty(),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_set_into_a_box_the_queue_cannot_type_is_refused_by_name() {
    for m in PD_MODES {
        // a `$k`, a dollar symbol, a `,` part, a `;` part (desugared into its local part and a `[1( -> [s r]` chain
        // both wired from the setter), a box of `;` parts alone, and a box the patch wires into a `send`
        for b in ["\\$1", "foo\\$1 1", "0.9 \\, 0.5", "0.9 \\; r 1", "\\; r 1"] {
            let e = refusal(&counter_patch("set \\$1", b, None, m));
            assert!(
                e.contains(QUEUE_MSG_SET_BOX_REFUSAL),
                "{:?} {}: {}",
                m,
                b,
                e
            );
        }
        // a `set` that reaches the box through another object ([t a]) and not from a message box
        let e = refusal(&counter_patch("set \\$1", "0.9", Some("t a"), m));
        assert!(e.contains(QUEUE_MSG_SET_BOX_REFUSAL), "{:?}: {}", m, e);
        let mut p = counter_patch("set \\$1", "0.9", None, m);
        let s = p.nodes.len();
        p.nodes.push(Node {
            index: NodeId::from_untyped(s),
            kind: NodeKind::Object,
            name: "s".to_string(),
            args: vec![Arg::Sym("r".to_string())],
            body: Vec::new(),
        });
        p.edges.push(Edge {
            src_node: NodeId::new(6),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(s),
            dst_inlet: InletIdx::new(0),
        });
        let e = refusal(&p);
        assert!(
            e.contains(QUEUE_MSG_SET_BOX_REFUSAL),
            "{:?} [s r]: {}",
            m,
            e
        );
    }
}

#[test]
fn the_add_methods_are_refused_by_name() {
    for m in PD_MODES {
        for sel in [
            "add",
            "add2",
            "addcomma",
            "addsemi",
            "adddollar",
            "adddollsym",
        ] {
            let e = refusal(&counter_patch(&format!("{} \\$1", sel), "0.9", None, m));
            assert!(e.contains(QUEUE_MSG_EDIT_REFUSAL), "{:?} {}: {}", m, sel, e);
        }
    }
}

#[test]
fn hvcc_mode_keeps_the_boxs_own_atoms() {
    // hvcc's message box has no `set` method: the `set` message and the bang each make the box output its own atoms
    let p = probe("p342a_set_one_float", CompatMode::Hvcc);
    assert_eq!(prints(&p), ["W: 0.9"; 12]);
    let p = counter_patch("add \\$1", "0.9", None, CompatMode::Hvcc);
    assert_eq!(prints(&p), ["W: 0.9"; 12]);
}
