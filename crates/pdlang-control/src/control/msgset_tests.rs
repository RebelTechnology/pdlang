//! A `set` message into a message box on the pd-mode run-time queue (`QSim::pd_msg_set`, src/g_text.c
//! `message_set`): a box of float atoms alone, wired from a message box starting with `set`, holds its atoms in one
//! state cell each; a `set` of as many floats replaces them with no output, and any later message makes the box output
//! them. The `add*` methods, a `set` of another shape and a `set` into any other box are refused by name; hvcc mode
//! keeps its output (the box's own atoms). The renders against libpd are the `vanobj-pd` leg's p342 probes
//! (harness/testdata/simvalue-cycle285/probes).
use super::super::*;
use super::{QUEUE_MSG_EDIT_REFUSAL, QUEUE_MSG_SET_BOX_REFUSAL, QUEUE_MSG_SET_SHAPE_REFUSAL};
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PROBES: &str = concat!(
    concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
    "/harness/testdata/simvalue-cycle285/probes"
);
/// harness/plibpd.py's render length (94 blocks of 512 frames): the metro ticks at 0 .. 1000 ms.
const SAMPLES: u64 = 94 * 512;

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn probe(row: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}/{}.pd", PROBES, row, row);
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
        Err(e) => e,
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

/// Pd 0.56-5's console for each probe without times (libpd's trace: `harness/plibpd.py` on the p342 rows, both pd
/// modes, identical).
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
        p.edges.retain(|e| !(e.src_node == 4 && e.src_outlet == 0));
        assert!(prints(&p).is_empty(), "{:?}", m);
    }
}

#[test]
fn a_set_of_another_shape_is_refused_by_name() {
    for m in PD_MODES {
        // qms3: two atoms into a one-atom box; qms4: a symbol; a `set` with no atom (Pd empties the box)
        for set in ["set \\$1 7", "set foo \\$1", "set"] {
            let e = refusal(&counter_patch(set, "0.9", None, m));
            assert!(
                e.contains(QUEUE_MSG_SET_SHAPE_REFUSAL),
                "{:?} {}: {}",
                m,
                set,
                e
            );
        }
        // one atom into a two-atom box
        let e = refusal(&counter_patch("set \\$1", "1 343.75", None, m));
        assert!(e.contains(QUEUE_MSG_SET_SHAPE_REFUSAL), "{:?}: {}", m, e);
    }
}

#[test]
fn a_set_into_a_box_the_queue_cannot_type_is_refused_by_name() {
    for m in PD_MODES {
        // a `$k`, a symbol atom, a `,` part, a `;` part (desugared into its local part and a `[1( -> [s r]` chain
        // both wired from the setter), a box of `;` parts alone, and a box the patch wires into a `send`
        for b in ["\\$1", "foo 1", "0.9 \\, 0.5", "0.9 \\; r 1", "\\; r 1"] {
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
            index: s,
            kind: NodeKind::Object,
            name: "s".to_string(),
            args: vec![Arg::Sym("r".to_string())],
            body: Vec::new(),
        });
        p.edges.push(Edge {
            src_node: 6,
            src_outlet: 0,
            dst_node: s,
            dst_inlet: 0,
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
