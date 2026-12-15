//! `-fhost-gui`'s control part (`control/hostgui.rs`): the keep-set, the listed `tgl`'s rewrite and the display
//! entries of the run-time queue plan, on patches whose box table is written by hand (a flat patch: a box's node is
//! its index).
use super::super::super::*;
use super::gui_keep_set;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pt(body: &str) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = CompatMode::Libpd;
    p
}

/// The build's host options under `-fhost-gui` with the listed boxes `(node, class, flags)`, table index in order.
fn gui_opts(boxes: &[(usize, &'static str, u32)]) -> HostOpts {
    let mut o = HostOpts {
        host_gui: true,
        ..HostOpts::default()
    };
    for (i, (n, cls, flags)) in boxes.iter().enumerate() {
        o.add_gui_box(i as u32, Some(*n), cls, *flags);
    }
    o
}

const NBX: &str =
    "nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";
const HSL: &str = "hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
const TGL: &str = "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1";

/// tests/patches/hostgui/phg_set.pd: `[r s] -> [set $1(` into an nbx, an hsl and a tgl, each into a print.
fn set_patch() -> Patch {
    pt(&format!(
        "#X obj 20 20 r s;\n#X msg 20 50 set \\$1;\n#X obj 20 80 {};\n#X obj 20 110 {};\n#X obj 20 140 {};\n\
         #X obj 20 170 print N;\n#X obj 20 200 print H;\n#X obj 20 230 print T;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 5 0;\n#X connect 3 0 6 0;\n\
         #X connect 4 0 7 0;\n",
        NBX, HSL, TGL
    ))
}

#[test]
fn without_the_flag_nothing_is_kept_listed_or_reported() {
    let p = set_patch();
    assert!(gui_keep_set(&p).is_empty());
    let q = build_queue(&desugar_gui(&p));
    // without the flag the boxes' `set` is lowered (desugar/iemmeth.rs) and nothing is reported to a host
    let q = q.expect("lowered");
    assert!(q.gui.is_empty() && q.gui_in.is_empty());
}

#[test]
fn a_set_into_listed_boxes_is_stored_and_reported() {
    let p = set_patch();
    let o = gui_opts(&[(1, "msg", 1), (2, "nbx", 3), (3, "hsl", 3), (4, "tgl", 3)]);
    let q = with_host_opts(o, || build_queue(&desugar_gui(&p)))
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    let idx: Vec<u32> = q.gui.iter().map(|g| g.index).collect();
    assert_eq!(idx, vec![1, 2, 3]);
    assert!(q.gui.iter().all(|g| g.n == 1));
    // nothing prints: a `set` outputs nothing
    assert!(q.run(48000.0, 512).is_empty());
}

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `body` loaded as the pd modes' driver loads a file (`pdtree::load_patch_file_mode`: the atom boxes' name fields
/// read as Pd reads them) in `mode`.
fn loaded(body: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = crate::pdtree::load_patch_file_mode("t.pd", &format!("{}{}", H, body), mode)
        .expect("loads");
    p.compat = mode;
    p
}

/// "label: atoms" of every print of the plan of `p` (desugared first) in its first 512 samples: the loadbang
/// instant's prints of the static schedule, or the run-time queue's run when the plan takes the queue.
fn static_lines(p: &Patch) -> Vec<String> {
    let plan = ControlPlan::build(&desugar_gui(p))
        .unwrap_or_else(|e| panic!("lowers: {}", e))
        .expect("engaged");
    if let Some(q) = &plan.queue {
        return q
            .run(48000.0, 512)
            .into_iter()
            .map(|(_, l, v)| {
                let t: Vec<String> = v
                    .iter()
                    .map(|a| match a {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                format!("{}: {}", l, t.join(" "))
            })
            .collect();
    }
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Stop => "stop".to_string(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect();
                Some(format!("{}: {}", label, t.join(" ")))
            }
            _ => None,
        })
        .collect()
}

/// `[loadbang] -> [t b b b b b b]` whose outlets, right to left, send the messages `msgs` (at most 6) into one
/// unnamed `listbox` wired to `[print out1]`.
fn into_listbox(msgs: &[&str]) -> String {
    let k = msgs.len();
    let mut s = format!(
        "#X obj 20 20 loadbang;\n#X obj 20 50 t{};\n#X listbox 20 200 20 0 0 0 - - - 0;\n\
         #X obj 20 230 print out1;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        " b".repeat(k)
    );
    for (i, m) in msgs.iter().enumerate() {
        s.push_str(&format!(
            "#X msg 20 {} {};\n#X connect 1 {} {} 0;\n#X connect {} 0 2 0;\n",
            80 + 20 * i,
            m,
            k - 1 - i,
            4 + i,
            4 + i
        ));
    }
    s
}

/// A fed `listbox` whose outlet is used is Pd's list box on the static schedule (src/g_text.c `gatom_*`): a bang into
/// the empty box outputs a bang, a list, a float or a symbol is stored and output as `outlet_list` sends it, a bang
/// or an empty list outputs the stored list, `set` stores without output and `set` alone empties the box.
#[test]
fn a_fed_listbox_is_pds_list_box_on_the_static_schedule() {
    for mode in PD_MODES {
        let p = pt(&into_listbox(&[
            "bang",
            "3 4 5",
            "bang",
            "list",
            "symbol foo",
            "bang",
        ]));
        let mut p = p;
        p.compat = mode;
        assert_eq!(
            static_lines(&p),
            [
                "out1: bang",
                "out1: 3 4 5",
                "out1: 3 4 5",
                "out1: 3 4 5",
                "out1: symbol foo",
                "out1: symbol foo"
            ],
            "{:?}",
            mode
        );
        let mut p = pt(&into_listbox(&[
            "5", "list a 2", "set 1", "bang", "set", "bang",
        ]));
        p.compat = mode;
        assert_eq!(
            static_lines(&p),
            ["out1: 5", "out1: list a 2", "out1: 1", "out1: bang"],
            "{:?}",
            mode
        );
    }
}

/// A listbox with a send name sends its output to the name's receivers; one with a receive name takes what is sent
/// to it (Pd's `pd_list` / `pd_bind`, src/g_text.c `gatom_bang`, `canvas_atom`).
#[test]
fn a_send_or_receive_named_listbox_is_lowered() {
    let send = "#X obj 20 20 loadbang;\n#X msg 20 50 7 8;\n#X listbox 20 80 10 0 0 0 - - abnds 0;\n\
                #X obj 20 110 r abnds;\n#X obj 20 140 print viasend;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 3 0 4 0;\n";
    let recv = "#X obj 20 20 loadbang;\n#X msg 20 50 4 5;\n#X obj 20 80 s abndr;\n\
                #X listbox 20 110 10 0 0 0 - abndr - 0;\n#X obj 20 140 print out1;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    for mode in PD_MODES {
        for (text, want) in [(send, "viasend: 7 8"), (recv, "out1: 4 5")] {
            let mut p = pt(text);
            p.compat = mode;
            assert_eq!(static_lines(&p), [want], "{:?}", mode);
        }
    }
}

/// A listbox on the run-time queue: a host bang starts a metro whose counter feeds the box, which stores each count
/// and prints it; a host bang into another receive bangs the box, which prints the count it holds again.
#[test]
fn a_fed_listbox_is_lowered_on_the_run_time_queue() {
    let text = "#X obj 20 20 r pin;\n#X obj 20 50 metro 5;\n#X obj 20 80 f;\n#X obj 20 110 + 1;\n\
                #X obj 20 140 r pin2;\n#X listbox 20 170 10 0 0 0 - - - 0;\n#X obj 20 200 print Q;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                #X connect 2 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for mode in PD_MODES {
        let mut p = pt(text);
        p.compat = mode;
        let q = with_host_receives(Some(vec!["pin".into(), "pin2".into()]), || {
            build_queue(&desugar_gui(&p))
        })
        .unwrap_or_else(|e| panic!("{:?}: lowers: {}", mode, e));
        // pin2 first (the empty box: a bang), pin (the metro: 0 at once, then every 5 ms), pin2 after 512 samples
        let events: Vec<HostEvent> = vec![
            Err(64),
            Ok((hv_hash_str("pin2"), 0.0, Vec::new())),
            Ok((hv_hash_str("pin"), 0.0, Vec::new())),
            Err(512),
            Ok((hv_hash_str("pin2"), 0.0, Vec::new())),
            Err(64),
        ];
        let lines: Vec<String> = q
            .run_host(48000.0, &events)
            .0
            .into_iter()
            .filter(|(_, l, _)| l == "Q")
            .map(|(_, _, v)| {
                v.iter()
                    .map(|a| match a {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        // 512 samples at 48 kHz are 10.7 ms: the counts 0, 1 and 2, then 2 again
        assert_eq!(lines, ["bang", "0", "1", "2", "2"], "{:?}", mode);
    }
}

/// The pd modes read an atom box's name fields as Pd's `gatom_unescapit` does (one leading `-` dropped; `-` and `--`
/// kept); hvcc mode keeps them as written, as pd2hv reads them.
#[test]
fn a_dash_escaped_atom_box_name_is_pds_name_in_the_pd_modes() {
    let text =
        "#X floatatom 20 20 5 0 0 0 -lab -fr -fs 0;\n#X symbolatom 20 50 10 0 0 0 - -sr - 0;\n\
                #X listbox 20 80 20 0 0 0 - -- -ls 0;\n";
    let names =
        |p: &Patch| -> Vec<Vec<String>> { p.nodes.iter().map(|n| n.body[4..7].to_vec()).collect() };
    for mode in PD_MODES {
        assert_eq!(
            names(&loaded(text, mode)),
            [
                vec!["lab", "fr", "fs"],
                vec!["-", "sr", "-"],
                vec!["-", "--", "ls"]
            ],
            "{:?}",
            mode
        );
    }
    let p = loaded(text, CompatMode::Hvcc);
    assert_eq!(names(&p)[0], ["-lab", "-fr", "-fs"]);
}

/// A `#0` receive name (how Pd before 0.52 saved `$0`) of a floatatom, symbolatom and listbox takes what is sent to
/// `$0`'s name, in the pd modes (`gatom_unescapit` bashes the `#` to `$`, `canvas_realizedollar` realises it).
#[test]
fn a_hash_zero_receive_name_takes_what_is_sent_to_dollar_zero() {
    for (rec, msg, want) in [
        ("floatatom 20 80 5 0 0 0 - #0-ahr - 0", "9", "out1: 9"),
        (
            "symbolatom 20 80 10 0 0 0 - #0-ahr - 0",
            "symbol foo",
            "out1: symbol foo",
        ),
        ("listbox 20 80 20 0 0 0 - #0-ahr - 0", "4 5", "out1: 4 5"),
    ] {
        let text = format!(
            "#X obj 20 20 loadbang;\n#X msg 20 50 {};\n#X obj 20 60 s \\$0-ahr;\n#X {};\n\
             #X obj 20 110 print out1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
            msg, rec
        );
        for mode in PD_MODES {
            assert_eq!(
                static_lines(&loaded(&text, mode)),
                [want],
                "{:?} {}",
                mode,
                rec
            );
        }
    }
}

/// A `-`-escaped receive name of a floatatom, symbolatom and listbox takes what is sent to the name, in the pd modes.
#[test]
fn a_dash_escaped_receive_name_takes_what_is_sent_to_it() {
    for (rec, msg, want) in [
        ("floatatom 20 80 5 0 0 0 - -abnex - 0", "9", "out1: 9"),
        (
            "symbolatom 20 80 10 0 0 0 - -abnex - 0",
            "symbol foo",
            "out1: symbol foo",
        ),
        ("listbox 20 80 20 0 0 0 - -abnex - 0", "4 5", "out1: 4 5"),
    ] {
        let text = format!(
            "#X obj 20 20 loadbang;\n#X msg 20 50 {};\n#X obj 20 60 s abnex;\n#X {};\n#X obj 20 110 print out1;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
            msg, rec
        );
        for mode in PD_MODES {
            assert_eq!(
                static_lines(&loaded(&text, mode)),
                [want],
                "{:?} {}",
                mode,
                rec
            );
        }
    }
}

/// Two listed nbx on one receive name are both lowered, in the pd modes: a message to the name reaches them
/// newest-created first, as Pd's bind list, and each has its display entry.
#[test]
fn listed_boxes_sharing_a_receive_name_are_lowered() {
    let nbx = "nbx 5 14 -1e+37 1e+37 0 0 empty m empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";
    let body = format!(
        "#X obj 20 20 loadbang;\n#X msg 20 50 5;\n#X obj 20 80 s m;\n#X obj 20 110 {};\n#X obj 120 110 {};\n\
         #X obj 20 140 print A;\n#X obj 120 140 print B;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 3 0 5 0;\n#X connect 4 0 6 0;\n",
        nbx, nbx
    );
    for mode in PD_MODES {
        let mut p = pt(&body);
        p.compat = mode;
        let o = gui_opts(&[(3, "nbx", 3), (4, "nbx", 3)]);
        let q = with_host_opts(o, || build_queue(&desugar_gui(&p)))
            .unwrap_or_else(|e| panic!("{:?} lowers: {}", mode, e));
        let idx: Vec<u32> = q.gui.iter().map(|g| g.index).collect();
        assert_eq!(idx, vec![0, 1], "{:?}", mode);
        let lines: Vec<String> = q
            .run(48000.0, 512)
            .into_iter()
            .map(|(_, l, v)| {
                let t: Vec<String> = v
                    .iter()
                    .map(|a| match a {
                        TVal::F(f) => format!("{}", f),
                        other => format!("{:?}", other),
                    })
                    .collect();
                format!("{}: {}", l, t.join(" "))
            })
            .collect();
        assert_eq!(lines, ["B: 5", "A: 5"], "{:?}", mode);
    }
}

/// A listed radio starts at its saved value, argument 14 of its 15-argument record, unclipped and whatever its init
/// flag (`radio_donew`'s `x_fval`); a record `radio_donew` does not read, or a symbol there, keeps the lowering's.
#[test]
fn a_listed_radio_starts_at_its_saved_value() {
    for (rec, want) in [
        (
            "hradio 15 1 0 5 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 4",
            Some(4.0),
        ),
        (
            "vradio 15 1 0 5 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 9",
            Some(9.0),
        ),
        (
            "hradio 15 1 1 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 2.5",
            Some(2.5),
        ),
        (
            "hradio 15 1 0 5 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 x",
            None,
        ),
        (
            "hradio 15 1 0 5 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000",
            None,
        ),
        ("hradio", None),
    ] {
        let p = pt(&format!("#X obj 20 20 {};\n", rec));
        let n = p.node(0).expect("the radio");
        assert_eq!(super::gui_start_value(&n.name, n), want, "{}", rec);
    }
}
