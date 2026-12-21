//! Vanilla Pd's old dials `hdl` / `vdl` in libpd / pdlang mode ([`dial::lower_pd_dials`]), on the static loadbang
//! schedule and on the run-time queue; hvcc mode keeps the refusal. Each expected print is libpd's own
//! (tests/patches/guidial/, the rows of tests/cases/guidial.mk).
use super::dial::{dial_record, Dial};
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The saved record of a dial: change flag, init field, cells, send / receive name, saved index.
fn rec(chg: u32, init: u32, cells: i32, snd: &str, rcv: &str, val: f32) -> String {
    format!(
        "15 {} {} {} {} {} empty 0 -8 0 10 #fcfcfc #000000 #000000 {}",
        chg, init, cells, snd, rcv, val
    )
}

/// The patch as the lowering sees it: aliases and defaults, then the GUI rewrites.
fn lowered(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    desugar_gui(&else_knob_as_knob(&p))
}

fn atoms_text(atoms: impl Iterator<Item = String>) -> String {
    atoms.collect::<Vec<_>>().join(" ")
}

/// The static plan's prints `label: atoms`, in order.
fn sprints(p: &Patch) -> Vec<String> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms_text(atoms.iter().map(|a| match a {
                    MAtom::F(v) => format!("{}", v),
                    a => format!("{:?}", a),
                }))
            )),
            _ => None,
        })
        .collect()
}

/// The queue plan's prints on its reference machine (48 kHz, 50 ms).
fn qprints(p: &Patch) -> Vec<String> {
    build_queue(p)
        .unwrap()
        .run(48000.0, 2400)
        .into_iter()
        .map(|(_, label, atoms)| {
            format!(
                "{}: {}",
                label,
                atoms_text(atoms.iter().map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                }))
            )
        })
        .collect()
}

/// loadbang (-> `del 1` when `queue`) -> `[msg(` -> `[class record]` -> `[print out]`.
fn chain(msg: &str, class: &str, record: &str, queue: bool) -> String {
    let mut s = String::from("#X obj 10 10 loadbang;\n");
    if queue {
        s.push_str("#X obj 10 30 del 1;\n");
    }
    s.push_str(&format!("#X msg 10 50 {};\n", msg));
    s.push_str(&format!("#X obj 10 70 {} {};\n", class, record));
    s.push_str("#X obj 10 90 print out;\n");
    let n = if queue { 5 } else { 4 };
    for i in 0..n - 1 {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    s
}

fn outs(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| format!("out: {}", l)).collect()
}

/// tests/patches/guidial/pgd_a_float.pd's messages and libpd's trace.
const FLOATS: &str = "3 \\, 5 \\, 5 \\, 9 \\, -2 \\, 0.7 \\, 7.9 \\, -0.5 \\, 100 \\, 0";
const FLOATS_OUT: [&str; 18] = [
    "0 0", "3 1", "3 0", "5 1", "5 1", "5 0", "7 1", "7 0", "0 1", "0 1", "0 0", "7 1", "7 0",
    "0 1", "0 0", "7 1", "7 0", "0 1",
];

#[test]
fn floats_send_the_old_and_new_cell_on_both_routes() {
    for mode in PD {
        for class in PD_DIALS_FOR_TEST {
            for queue in [false, true] {
                let p = lowered(
                    &chain(FLOATS, class, &rec(1, 0, 8, "empty", "empty", 0.0), queue),
                    mode,
                );
                assert!(
                    p.nodes.iter().all(|n| n.name != *class),
                    "{} lowered in {:?}",
                    class,
                    mode
                );
                let got = if queue { qprints(&p) } else { sprints(&p) };
                assert_eq!(
                    got,
                    outs(&FLOATS_OUT),
                    "{} {:?} queue={}",
                    class,
                    mode,
                    queue
                );
            }
        }
    }
}

const PD_DIALS_FOR_TEST: [&str; 2] = ["hdl", "vdl"];

#[test]
fn bang_set_and_the_change_flag_messages() {
    // tests/patches/guidial/pgd_b_bang.pd and pgd_d_single.pd, libpd's traces.
    let bang = "bang \\, 4 \\, bang \\, set 6 \\, bang \\, set 2 \\, set 4 \\, bang \\, set 1 \\, 1 \\, bang \\, \
                set 20 \\, bang \\, set -3 \\, 5";
    let bang_out = [
        "0 1", "0 0", "4 1", "4 1", "4 0", "6 1", "6 0", "4 1", "4 0", "1 1", "1 1", "1 0", "7 1",
        "7 0", "5 1",
    ];
    let single = "3 \\, 5 \\, 5 \\, bang \\, double_change \\, 2 \\, set 6 \\, bang \\, single_change \\, 1 \\, \
                  set 4 \\, bang \\, double_change \\, 0";
    let single_out = [
        "3 1", "5 1", "5 1", "5 1", "5 0", "2 1", "2 0", "6 1", "1 1", "4 1", "4 0", "0 1",
    ];
    for mode in PD {
        for queue in [false, true] {
            let p = lowered(
                &chain(bang, "hdl", &rec(1, 0, 8, "empty", "empty", 0.0), queue),
                mode,
            );
            let got = if queue { qprints(&p) } else { sprints(&p) };
            assert_eq!(got, outs(&bang_out), "bang {:?} queue={}", mode, queue);
            let p = lowered(
                &chain(single, "hdl", &rec(0, 0, 8, "empty", "empty", 0.0), queue),
                mode,
            );
            let got = if queue { qprints(&p) } else { sprints(&p) };
            assert_eq!(got, outs(&single_out), "single {:?} queue={}", mode, queue);
        }
    }
}

#[test]
fn the_init_flag_bangs_the_saved_cell_where_the_dial_is_in_load_order() {
    // A dial before the [loadbang] sends first; its saved index is clipped to the cells.
    let body = format!(
        "#X obj 10 10 hdl {};\n#X obj 10 30 print out;\n#X obj 10 50 loadbang;\n#X msg 10 70 bang \\, 2;\n\
         #X obj 10 90 vdl {};\n#X obj 10 110 print b;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 0 0;\n#X connect 4 0 5 0;\n",
        rec(1, 1, 8, "empty", "empty", 5.0),
        rec(1, 3, 4, "empty", "empty", 12.0)
    );
    for mode in PD {
        let p = lowered(&body, mode);
        // The dial's index is the new loadbang's.
        assert_eq!(
            p.node(NodeId::new(0)).map(|n| n.name.as_str()),
            Some("loadbang")
        );
        assert_eq!(
            sprints(&p),
            ["out: 5 1", "out: 5 1", "out: 5 0", "out: 2 1", "b: 3 1"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_send_and_receive_name_work_as_hradios() {
    // tests/patches/guidial/pgd_e_send.pd: [s drcv] feeds the dial, each list goes to the outlet, then to [r dsnd].
    // The run-time queue: `del 1` after the loadbang.
    let body = format!(
        "#X obj 10 10 loadbang;\n#X obj 10 20 del 1;\n#X msg 10 30 3 \\, set 2 \\, bang;\n#X obj 10 50 s drcv;\n\
         #X obj 10 70 hdl {};\n#X obj 10 90 print out;\n#X obj 10 110 r dsnd;\n#X obj 10 130 print sent;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
         #X connect 6 0 7 0;\n",
        rec(1, 0, 8, "dsnd", "drcv", 0.0)
    );
    for mode in PD {
        let p = lowered(&body, mode);
        assert_eq!(
            qprints(&p),
            [
                "out: 0 0",
                "sent: 0 0",
                "out: 3 1",
                "sent: 3 1",
                "out: 3 0",
                "sent: 3 0",
                "out: 2 1",
                "sent: 2 1"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_record_reader_follows_radio_donew() {
    let n = |class: &str, record: &str| {
        let text = format!("{}#X obj 10 10 {} {};\n", H, class, record);
        let mut p = crate::pdtree::parse_patch_file("t.pd", &text).unwrap();
        p.compat = CompatMode::Libpd;
        else_knob_as_knob(&p).nodes[0].clone()
    };
    let d = |change, cells, init, start| {
        Some(Dial {
            change,
            cells,
            init,
            start,
        })
    };
    assert_eq!(
        dial_record(&n("hdl", &rec(1, 0, 8, "empty", "empty", 3.0))),
        d(true, 8, false, 0)
    );
    assert_eq!(
        dial_record(&n("vdl", &rec(5, 1, 4, "empty", "empty", 3.9))),
        d(true, 4, true, 3)
    );
    assert_eq!(
        dial_record(&n("hdl", &rec(0, 3, 4, "empty", "empty", -2.0))),
        d(false, 4, true, 0)
    );
    assert_eq!(
        dial_record(&n("hdl", &rec(1, 2, 4, "empty", "empty", 2.0))),
        d(true, 4, false, 0)
    );
    // A bare box takes Pd's defaults (8 cells, the change flag set).
    assert_eq!(dial_record(&n("vdl", "")), d(true, 8, false, 0));
    // Not lowered: cells Pd posts about, a record that is not the saved one.
    assert_eq!(
        dial_record(&n("hdl", &rec(1, 0, 0, "empty", "empty", 0.0))),
        None
    );
    assert_eq!(
        dial_record(&n("hdl", &rec(1, 0, 2049, "empty", "empty", 0.0))),
        None
    );
    assert_eq!(dial_record(&n("hdl", "15 1 0")), None);
}

#[test]
fn the_shapes_left_keep_the_refusal_and_hvcc_mode_is_unchanged() {
    let refused = |body: &str, mode: CompatMode| {
        let p = lowered(body, mode);
        assert!(
            p.nodes.iter().any(|n| n.name == "hdl"),
            "{:?}: {}",
            mode,
            body
        );
        check_lowered_classes(&p).unwrap_err()
    };
    let left = [
        rec(1, 0, 8, "dn", "dn", 0.0),
        rec(1, 0, 0, "empty", "empty", 0.0),
        "15 1 0".to_string(),
    ];
    for record in &left {
        for mode in PD {
            let e = refused(&chain("3", "hdl", record, false), mode);
            assert_eq!(
                e.text(),
                format!("control: `hdl` (node 2): {}", HDL_VDL_REFUSAL),
                "{:?}",
                mode
            );
        }
    }
    // hvcc mode: the patch is not rewritten, and the class check keeps hvcc's verdict.
    for queue in [false, true] {
        let mut p = crate::pdtree::parse_patch_file(
            "t.pd",
            &format!(
                "{}{}",
                H,
                chain(FLOATS, "hdl", &rec(1, 0, 8, "empty", "empty", 0.0), queue)
            ),
        )
        .unwrap();
        p.compat = CompatMode::Hvcc;
        let q = desugar_gui(&else_knob_as_knob(&p));
        assert_eq!(q, p, "queue={}", queue);
        let e = check_lowered_classes(&q).unwrap_err();
        assert!(
            e.text().contains(B50_NOT_LOWERED) && e.text().contains(HVCC_REJECTS),
            "{}",
            e
        );
    }
}

/// The plan's prints `label: atoms`, a symbol as its text: the static plan's, or the queue's on its reference machine.
fn text_prints(p: &Patch, queue: bool) -> Vec<String> {
    if queue {
        return build_queue(p)
            .unwrap()
            .run(48000.0, 2400)
            .into_iter()
            .map(|(_, label, atoms)| {
                let v = atoms.iter().map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                });
                format!("{}: {}", label, atoms_text(v))
            })
            .collect();
    }
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let v = atoms.iter().map(|a| match a {
                    MAtom::F(f) => format!("{}", f),
                    MAtom::Sym(s) => s.clone(),
                    a => format!("{:?}", a),
                });
                Some(format!("{}: {}", label, atoms_text(v)))
            }
            _ => None,
        })
        .collect()
}

/// libpd's traces (tests/patches/iempost/iempost_dial.pd, iempost_vdl.pd): a dial is a radio, so a `set` with a
/// symbol or with nothing fails `radio_set`'s `A_FLOAT` and a selector it has no method for posts, each under the
/// class name `hradio`, and the dial keeps its cell. The box of such parts only prints, on both routes; a box that
/// mixes them with floats and bangs (here on the queue) prints each in its place.
#[test]
fn a_message_pd_rejects_posts_pds_error_and_leaves_the_dial() {
    let bad = "error: bad arguments for message 'set' to object 'hradio'";
    let none = "error: hradio: no method for 'foo'";
    for mode in PD {
        for class in PD_DIALS_FOR_TEST {
            for queue in [false, true] {
                let p = lowered(
                    &chain(
                        "set foo \\, foo 1 \\, set",
                        class,
                        &rec(1, 0, 8, "empty", "empty", 0.0),
                        queue,
                    ),
                    mode,
                );
                assert_eq!(
                    text_prints(&p, queue),
                    vec![bad, none, bad],
                    "{} {:?} queue={}",
                    class,
                    mode,
                    queue
                );
            }
            let p = lowered(
                &chain(
                    "3 \\, set foo \\, bang \\, foo 1 \\, set 5 \\, bang",
                    class,
                    &rec(1, 0, 8, "empty", "empty", 0.0),
                    true,
                ),
                mode,
            );
            assert_eq!(
                text_prints(&p, true),
                vec!["out: 0 0", "out: 3 1", bad, "out: 3 1", none, "out: 3 0", "out: 5 1"],
                "{} {:?}",
                class,
                mode
            );
        }
    }
}
