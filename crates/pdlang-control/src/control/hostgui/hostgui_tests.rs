//! `-fhost-gui`'s control part (`control/hostgui.rs`): the keep-set, the listed `tgl`'s rewrite and the display
//! entries of the run-time queue plan, on patches whose box table is written by hand (a flat patch: a box's node is
//! its index).
use super::super::super::*;
use super::gui_keep_set;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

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
        let n = p.node(NodeId::new(0)).expect("the radio");
        assert_eq!(super::gui_start_value(&n.name, n), want, "{}", rec);
    }
}

const HSL_INIT: &str =
    "hsl 128 15 0 127 0 1 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 6350 1";
const VSL_INIT: &str =
    "vsl 15 128 0 100 0 1 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 2500 1";
const NBX_INIT: &str =
    "nbx 5 14 0 100 0 1 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 42 256";
const HRADIO_INIT: &str = "hradio 15 1 1 5 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 3";
const VRADIO_INIT: &str = "vradio 15 1 1 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 6";

/// "label: atoms" of each print of queue plan `q`'s run in its first 512 samples.
fn printed(q: &QueuePlan) -> Vec<String> {
    q.run(48000.0, 512)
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
        .collect()
}

/// A listed value GUI with its init flag set, which the init lowering (`desugar::lower_iemgui_init`) turns into a
/// `loadbang` at the box's node banging the box's body, a `float` of its init value: the box's value node is that
/// `float`, each box its own (one per GUI, the one feeding the box's print), and the queue reports every box.
#[test]
fn a_listed_init_guis_value_node_is_the_float_the_init_lowering_keeps() {
    let classes = ["hsl", "vsl", "nbx", "hradio", "vradio"];
    let recs = [HSL_INIT, VSL_INIT, NBX_INIT, HRADIO_INIT, VRADIO_INIT];
    let mut body = String::new();
    for (k, r) in recs.iter().enumerate() {
        body += &format!(
            "#X obj 20 {} {};\n#X obj 20 {} print P{};\n",
            20 + 60 * k,
            r,
            50 + 60 * k,
            k
        );
    }
    for k in 0..recs.len() {
        body += &format!("#X connect {} 0 {} 0;\n", 2 * k, 2 * k + 1);
    }
    for mode in PD_MODES {
        let mut p = pt(&body);
        p.compat = mode;
        let boxes: Vec<(usize, &'static str, u32)> = classes
            .iter()
            .enumerate()
            .map(|(k, c)| (2 * k, *c, 3))
            .collect();
        let o = gui_opts(&boxes);
        with_host_opts(o, || {
            let d = desugar_gui(&p);
            let mut seen = HashSet::new();
            for b in super::listed_gui_boxes().iter() {
                let node = b.node.expect("a node");
                let n = d.node(NodeId::from_untyped(node)).expect("the box's node");
                assert!(
                    n.name == "loadbang",
                    "{:?} {}: the init lowering's loadbang",
                    mode,
                    b.cls
                );
                let v = super::gui_value_node(&d, b)
                    .unwrap_or_else(|| panic!("{:?} {}: a value node", mode, b.cls));
                let vn = d.node(NodeId::from_untyped(v)).expect("the value node");
                let want = crate::control::desugar::iemgui_init_value(
                    p.node(NodeId::from_untyped(node)).expect("record"),
                )
                .expect("an init value");
                assert_eq!(vn.name, "float", "{:?} {}", mode, b.cls);
                assert_eq!(vn.args, vec![Arg::Num(want as f64)], "{:?} {}", mode, b.cls);
                assert!(
                    d.edges.iter().any(|e| e.src_node == NodeId::from_untyped(v)
                        && e.dst_node == NodeId::from_untyped(node + 1)),
                    "{:?} {}: the value node feeds the box's print",
                    mode,
                    b.cls
                );
                assert!(
                    seen.insert(v),
                    "{:?} {}: a value node of its own",
                    mode,
                    b.cls
                );
            }
            let q = build_queue(&d).unwrap_or_else(|e| panic!("{:?} lowers: {}", mode, e));
            let idx: Vec<u32> = q.gui.iter().map(|g| g.index).collect();
            assert_eq!(idx, vec![0, 1, 2, 3, 4], "{:?}: every box reported", mode);
        });
    }
}

/// tests/patches/hostgui/phg_inilb.pd: `[loadbang] -> [10(` into an hsl, an nbx and a vradio, each with its init
/// flag set and into a print. The host's input enters each box at its value node (the init lowering's `float`), the
/// loadbang's 10 sets each box, whose own load then sends the 10 it holds (Pd sends a GUI's current value at load).
#[test]
fn a_listed_init_gui_takes_the_host_input_at_its_value_node() {
    let body = format!(
        "#X obj 20 20 loadbang;\n#X msg 20 50 10;\n#X obj 20 80 {};\n#X obj 20 110 print H;\n#X obj 200 80 {};\n\
         #X obj 200 110 print N;\n#X obj 400 80 {};\n#X obj 400 110 print V;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 4 0;\n#X connect 1 0 6 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
         #X connect 6 0 7 0;\n",
        HSL_INIT, NBX_INIT, VRADIO_INIT
    );
    for mode in PD_MODES {
        let mut p = pt(&body);
        p.compat = mode;
        let o = gui_opts(&[(2, "hsl", 3), (4, "nbx", 3), (6, "vradio", 3)]);
        with_host_opts(o, || {
            let d = desugar_gui(&p);
            let s = super::with_gui_sources(&d).expect("the boxes' sources");
            for b in super::listed_gui_boxes().iter() {
                let v = super::gui_value_node(&d, b).expect("a value node");
                assert_ne!(
                    Some(v),
                    b.node,
                    "{:?} {}: moved off the box's node",
                    mode,
                    b.cls
                );
                let src = s
                    .nodes
                    .iter()
                    .find(|n| {
                        n.name == super::GUI_SOURCE && n.args == vec![Arg::Num(b.index as f64)]
                    })
                    .unwrap_or_else(|| panic!("{:?} {}: a source", mode, b.cls));
                let into: Vec<(usize, usize)> = s
                    .edges
                    .iter()
                    .filter(|e| e.src_node == src.index)
                    .map(|e| (e.dst_node.untyped(), e.dst_inlet.index()))
                    .collect();
                assert_eq!(
                    into,
                    vec![(v, 0)],
                    "{:?} {}: the source enters the value node",
                    mode,
                    b.cls
                );
            }
            let q = build_queue(&d).unwrap_or_else(|e| panic!("{:?} lowers: {}", mode, e));
            let idx: Vec<u32> = q.gui_in.iter().map(|g| g.index).collect();
            assert_eq!(idx, vec![0, 1, 2], "{:?}: every box takes input", mode);
            assert_eq!(
                printed(&q),
                ["H: 10", "N: 10", "V: 10", "H: 10", "N: 10", "V: 10"],
                "{:?}",
                mode
            );
        });
    }
}

/// A listed slider, `nbx` or radio with its init flag set starts at the value its load sends: one with no outgoing
/// connection, which the init lowering leaves at `float 0`, is shown that value first (tests/patches/hostgui/
/// phg_iniunc.pd). Without the flag a slider starts at its `x_min` and an `nbx` keeps the lowering's 0.
#[test]
fn a_listed_init_gui_starts_at_its_init_value() {
    let off = |r: &str| r.replacen(" 0 1 empty", " 0 0 empty", 1);
    for (rec, want) in [
        (HSL_INIT.to_string(), Some(63.0)),
        (NBX_INIT.to_string(), Some(42.0)),
        (HRADIO_INIT.to_string(), Some(3.0)),
        (off(HSL_INIT), Some(0.0)),
        (off(NBX_INIT), None),
    ] {
        let p = pt(&format!("#X obj 20 20 {};\n", rec));
        let n = p.node(NodeId::new(0)).expect("the box");
        assert_eq!(super::gui_start_value(&n.name, n), want, "{}", rec);
    }
    let p = pt(&format!("#X obj 20 20 {};\n", VSL_INIT));
    let n = p.node(NodeId::new(0)).expect("the vsl");
    assert_eq!(
        super::gui_start_value("vsl", n),
        crate::control::desugar::iemgui_init_value(n)
    );
    assert!(super::gui_start_value("vsl", n).is_some_and(|v| v > 0.0));
}

/// A listed slider whose send name is its receive name with its init flag set stays refused (at load it sends its
/// value to the name, docs/DESIGN-host-gui.md section 4).
#[test]
fn a_listed_send_equals_receive_init_gui_stays_refused() {
    let hsl = "hsl 128 15 0 127 0 1 q q empty -2 -8 0 10 #fcfcfc #000000 #000000 6350 1";
    let body = format!(
        "#X obj 20 20 {};\n#X obj 20 50 r q;\n#X obj 20 80 print Q;\n#X connect 1 0 2 0;\n",
        hsl
    );
    for mode in PD_MODES {
        let mut p = pt(&body);
        p.compat = mode;
        let o = gui_opts(&[(0, "hsl", 3)]);
        let r = with_host_opts(o, || build_queue(&desugar_gui(&p)));
        let e = r.err().unwrap_or_else(|| panic!("{:?}: refused", mode));
        assert!(e.to_string().contains("hsl"), "{:?}: {}", mode, e);
    }
}
