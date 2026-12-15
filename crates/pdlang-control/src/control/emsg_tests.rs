//! An empty message box in libpd / pdlang mode: any message into it is `binbuf_eval` of an empty binbuf (Pd 0.56-5,
//! src/g_text.c `message_bang` / `message_float` / `message_list`, src/m_binbuf.c), so nothing is sent and nothing
//! posted, on the static loadbang schedule and on the run-time queue; hvcc mode keeps its refusal. The renders
//! against libpd are the compliance test suite's `emsg_` rows (tests/cases/emsg.mk).
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const REFUSAL: &str = "an empty message box is not supported";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `SRC` (node 0, its outlet feeding the trigger) -> `[t b a]`: the message `[MSG(` into an empty box -> `[print X]`
/// first, then `[1(` -> `[print Y]`; with a tone.
fn patch(src: &str, msg: &str) -> String {
    format!(
        "{}#X obj 0 0 t b a;\n#X msg 0 0 {};\n#X msg 0 0;\n#X obj 0 0 print X;\n#X msg 0 0 1;\n#X obj 0 0 print Y;\n\
         #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 1 0 5 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n",
        src, msg
    )
}

/// The root print calls of the static plan of `body`, as `<label>: <atoms>`.
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = ControlPlan::build(&desugar_gui(&pt(body, mode)))
        .unwrap_or_else(|e| panic!("lowers: {}", e))
        .expect("engaged");
    p.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!("{}: {:?}", label, atoms)),
            _ => None,
        })
        .collect()
}

/// The run-time queue's prints of `body` in `mode` over `samples` at 48 kHz, as `label: atoms`.
fn queue_prints(body: &str, mode: CompatMode, samples: u64) -> Vec<String> {
    let q = build_queue(&desugar_gui(&pt(body, mode))).unwrap_or_else(|e| panic!("lowers: {}", e));
    q.run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| format!("{}: {:?}", label, atoms))
        .collect()
}

/// On the static loadbang schedule a bang, a float and a list into an empty box send nothing and post nothing: only
/// `Y` prints.
#[test]
fn empty_box_is_a_no_op_on_the_static_schedule() {
    for m in PD_MODES {
        for msg in ["bang", "3", "1 2 3"] {
            let body = patch("#X obj 0 0 loadbang;\n", msg);
            assert_eq!(static_prints(&body, m), vec!["Y: [F(1.0)]"], "{}", msg);
        }
    }
}

/// On the run-time queue (a `metro` ticking at 0 and 300 ms) a bang, a float and a list into an empty box send
/// nothing and post nothing: only `Y` prints, once a tick.
#[test]
fn empty_box_is_a_no_op_on_the_queue() {
    for m in PD_MODES {
        for msg in ["bang", "3", "1 2 3"] {
            let body = patch("#X obj 0 0 metro 300;\n", msg)
                + "#X obj 0 0 loadbang;\n#X connect 9 0 0 0;\n";
            let p = queue_prints(&body, m, 24000);
            assert_eq!(p.len(), 2, "{}: {:?}", msg, p);
            assert!(p.iter().all(|l| l.starts_with("Y: ")), "{}: {:?}", msg, p);
        }
    }
}

/// hvcc mode keeps the refusal of a fed empty box.
#[test]
fn hvcc_mode_keeps_the_refusal() {
    let body = patch("#X obj 0 0 loadbang;\n", "bang");
    match ControlPlan::build(&desugar_gui(&pt(&body, CompatMode::Hvcc))) {
        Err(e) => assert!(e.text().contains(REFUSAL), "{}", e),
        Ok(_) => panic!("expected a refusal"),
    }
}
