//! A message into the cell of an unnamed vanilla value GUI (`desugar_gui`'s marked `[f]` / `[float 0]`) in the
//! libpd / pdlang modes takes the GUI class's methods (`qsim::pd_gui_cell_nomethod`), on the static loadbang
//! schedule (`Sim::pd_value_method_s`) and the run-time queue (`QSim::send_hv_prim`'s `__var` arm): a selector the
//! class has no method for is its `pd_defaultanything` post alone, named by Pd's class (`gatom` for a `floatatom`,
//! `hsl` for both sliders, `hradio` for both radios; src/m_class.c), `symbol` into a `gatom` stores and outputs 0
//! (src/g_text.c `gatom_symbol`), and a selector another method takes keeps its refusal. hvcc mode keeps its
//! refusals. The rows of tests/cases/guisel.mk check the same shapes line by line against libpd.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const FATOM: &str = "#X floatatom 0 0 5 0 0 0 - - - 0;";
const NBX: &str =
    "#X obj 0 0 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;";
const HSL: &str =
    "#X obj 0 0 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;";
const VSL: &str =
    "#X obj 0 0 vsl 15 128 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;";
const HRADIO: &str =
    "#X obj 0 0 hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0;";
const VRADIO: &str =
    "#X obj 0 0 vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0;";

/// `<src>` (box 0) sends `[<msg>(` (1) through a `[t a]` (2) into the GUI record `gui` (3), which prints `fa` (4);
/// an `osc~` to the `dac~` (5, 6).
fn gui_patch(src: &str, msg: &str, gui: &str) -> Patch {
    let body = format!(
        "#X obj 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 t a;\n{}\n#X obj 0 0 print fa;\n#X obj 0 0 osc~ 440;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 5 0 6 0;\n",
        src, msg, gui
    );
    crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses")
}

/// `gui_patch` in mode `mode` as the driver hands it on with every receive exposed.
fn lowered(src: &str, msg: &str, gui: &str, mode: CompatMode) -> Patch {
    let mut p = gui_patch(src, msg, gui);
    p.compat = mode;
    let p = desugar_gui(&insert_binop_vars(&p));
    with_host_receives(None, || without_unexposed_recvs(&p).0)
}

/// The loadbang instant's prints (`label: atoms`) of the static schedule's plan of the loadbang shape.
fn static_prints(msg: &str, gui: &str, mode: CompatMode) -> Vec<String> {
    let p = lowered("loadbang", msg, gui, mode);
    let plan = ControlPlan::build(&p)
        .unwrap_or_else(|e| panic!("{:?} {} {}: {}", mode, gui, msg, e))
        .expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?} {} {}: not the static schedule",
        mode,
        gui,
        msg
    );
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Sym(s) => s.clone(),
                        a => format!("{:?}", a),
                    })
                    .collect();
                Some(format!("{}: {}", label, t.join(" ")))
            }
            _ => None,
        })
        .collect()
}

/// The queue's prints of the host-bang shape after one bang to `pin`.
fn queue_prints(msg: &str, gui: &str, mode: CompatMode) -> Vec<String> {
    let events: Vec<HostEvent> = vec![
        Err(512),
        Ok((hv_hash_str("pin"), 0.0, Vec::new())),
        Err(512),
    ];
    let p = lowered("r pin", msg, gui, mode);
    with_host_receives(None, || {
        build_queue(&p)
            .unwrap_or_else(|e| panic!("{:?} {} {}: {}", mode, gui, msg, e))
            .run_host(48000.0, &events)
            .0
            .into_iter()
            .map(|(_, l, v)| {
                let t: Vec<String> = v
                    .iter()
                    .map(|a| match a {
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                        TVal::Bang => "bang".to_string(),
                    })
                    .collect();
                format!("{}: {}", l, t.join(" "))
            })
            .collect()
    })
}

/// Each GUI, the message and the one line Pd prints for it (src/m_class.c `pd_defaultanything`, src/g_text.c
/// `gatom_symbol`).
fn posting_cases() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (FATOM, "foo", "error: gatom: no method for 'foo'"),
        (NBX, "foo", "error: nbx: no method for 'foo'"),
        (HSL, "foo", "error: hsl: no method for 'foo'"),
        (VSL, "foo", "error: hsl: no method for 'foo'"),
        (HRADIO, "foo", "error: hradio: no method for 'foo'"),
        (VRADIO, "foo 2", "error: hradio: no method for 'foo'"),
        (FATOM, "send foo", "error: gatom: no method for 'send'"),
        (HSL, "symbol foo", "error: hsl: no method for 'symbol'"),
        (
            HRADIO,
            "symbol foo",
            "error: hradio: no method for 'symbol'",
        ),
        (FATOM, "symbol foo", "fa: 0"),
    ]
}

#[test]
fn the_static_schedule_posts_the_gui_class_line() {
    for m in PD {
        for (gui, msg, want) in posting_cases() {
            assert_eq!(
                static_prints(msg, gui, m),
                vec![want.to_string()],
                "{:?} {} {}",
                m,
                gui,
                msg
            );
        }
    }
}

#[test]
fn the_queue_posts_the_gui_class_line() {
    for m in PD {
        for (gui, msg, want) in posting_cases() {
            assert_eq!(
                queue_prints(msg, gui, m),
                vec![want.to_string()],
                "{:?} {} {}",
                m,
                gui,
                msg
            );
        }
    }
}

/// A selector one of the GUI's methods takes keeps its refusal on both routes: `set` and `param` into a `gatom`,
/// `range` and `symbol` (its list method) into an `nbx`, `set` into a slider and `number` into a radio.
#[test]
fn a_selector_the_gui_has_a_method_for_keeps_its_refusal() {
    for m in PD {
        for (gui, msg) in [
            (FATOM, "set 5"),
            (FATOM, "param 1"),
            (NBX, "range 0 10"),
            (NBX, "symbol foo"),
            (HSL, "set 5"),
            (HRADIO, "number 4"),
        ] {
            let p = lowered("loadbang", msg, gui, m);
            assert!(
                ControlPlan::build(&p).is_err(),
                "{:?} {} {}: static builds",
                m,
                gui,
                msg
            );
            let p = lowered("r pin", msg, gui, m);
            let e = with_host_receives(None, || build_queue(&p).map(|_| ()))
                .expect_err(&format!("{:?} {} {}: the queue builds", m, gui, msg));
            assert!(
                e.text().contains(crate::control::host::QUEUE_VALUE_REFUSAL),
                "{:?} {} {}: {}",
                m,
                gui,
                msg,
                e
            );
        }
    }
}

/// hvcc mode keeps its refusals: the static schedule's symbol refusal and the queue's value refusal.
#[test]
fn hvcc_mode_keeps_its_refusals() {
    for (gui, msg, _) in posting_cases() {
        let p = lowered("loadbang", msg, gui, CompatMode::Hvcc);
        assert!(
            ControlPlan::build(&p).is_err(),
            "{} {}: static builds",
            gui,
            msg
        );
        let p = lowered("r pin", msg, gui, CompatMode::Hvcc);
        let e = with_host_receives(None, || build_queue(&p).map(|_| ()))
            .expect_err(&format!("{} {}: the queue builds", gui, msg));
        assert!(
            e.text().contains(crate::control::host::QUEUE_VALUE_REFUSAL),
            "{} {}: {}",
            gui,
            msg,
            e
        );
    }
}
