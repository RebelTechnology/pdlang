//! Cycle 120 (w2-iemguiinit, D2): an iemgui with the init flag sends its saved value at load in libpd / pdlang mode
//! (`iemgui_init_value`, `lower_iemgui_init`); hvcc mode is unchanged (C3). The values and orders are the ones vanilla
//! Pd 0.56-5 printed for harness/evidence/iemguiinit-cycle120/probes/*.pd (RESULTS.md there).
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 100 100 10;\n";
const PROBES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/harness/evidence/iemguiinit-cycle120/probes"
);

fn obj(rec: &str) -> Node {
    let p = parse_patch(&format!("{}#X obj 0 0 {};\n", H, rec)).expect("parses");
    p.nodes[0].clone()
}

fn patch(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn probe(name: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}", PROBES, name);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

/// "label: atoms" of every loadbang-instant print of `p` after desugar_gui, in order.
fn prints(p: &Patch) -> Vec<String> {
    let plan = ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged");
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

const T: &str = "empty empty empty -2 -8 0 10 -262144 -1 -1";

/// The saved value each class sends (Pd printed these for g1_classes.pd: 63, 8.80809, 1, 1, 5, 0, 42.5, 10, 3, 11).
#[test]
fn init_values_follow_pd() {
    let v = |r: &str| iemgui_init_value(&obj(r));
    assert_eq!(v(&format!("hsl 128 15 0 127 0 1 {} 6350 1", T)), Some(63.0));
    // log: 1 * exp(ln(1000) / 127 * 40), as t_float
    let lg = (1000f64.ln() / 127.0 * 4000.0 * 0.01).exp() as f32;
    assert_eq!(v(&format!("hsl 128 15 1 1000 1 1 {} 4000 1", T)), Some(lg));
    assert_eq!(format!("{}", lg), "8.808093");
    // the saved pixel position is clipped to the slider (vsl: its height)
    assert_eq!(v(&format!("vsl 15 128 -1 1 0 1 {} 20000 1", T)), Some(1.0));
    // whole pixels: 5730 -> 57 of 99 (h1_hsl_init.pd, Pd 0.575758)
    assert_eq!(
        v(&format!("hsl 100 15 0 1 0 1 {} 5730 1", T)),
        Some((57.0f64 / 99.0) as f32)
    );
    let tg = "empty empty empty 17 7 0 10 -262144 -1 -1";
    assert_eq!(v(&format!("tgl 15 1 {} 1 1", tg)), Some(1.0));
    assert_eq!(v(&format!("tgl 15 1 {} 1 5", tg)), Some(5.0));
    assert_eq!(v(&format!("tgl 15 1 {} 0 1", tg)), Some(0.0));
    assert_eq!(v(&format!("tgl 15 1 {} 1", tg)), Some(1.0));
    let nb = "empty empty empty 0 -8 0 10 -262144 -1 -1";
    assert_eq!(
        v(&format!("nbx 5 14 -1e+37 1e+37 0 1 {} 42.5 256", nb)),
        Some(42.5)
    );
    assert_eq!(v(&format!("nbx 5 14 0 10 0 1 {} 42 256", nb)), Some(10.0));
    let rd = "empty empty empty 0 -8 0 10 -262144 -1 -1";
    assert_eq!(v(&format!("hradio 15 1 1 8 {} 3", rd)), Some(3.0));
    // not clipped to the cells (radio_bang sends x_fval)
    assert_eq!(v(&format!("vradio 15 1 1 8 {} 11", rd)), Some(11.0));
}

/// Init flag clear, a record `_new` does not read, or another class: nothing is sent.
#[test]
fn no_init_no_value() {
    let v = |r: &str| iemgui_init_value(&obj(r));
    assert_eq!(v(&format!("hsl 128 15 0 127 0 0 {} 6350 1", T)), None);
    assert_eq!(v(&format!("vsl 15 128 0 127 0 2 {} 6350 1", T)), None);
    assert_eq!(
        v("tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 1 1"),
        None
    );
    assert_eq!(
        v("nbx 5 14 0 10 0 0 empty empty empty 0 -8 0 10 -262144 -1 -1 4 256"),
        None
    );
    assert_eq!(
        v("hradio 15 1 0 8 empty empty empty 0 -8 0 10 -262144 -1 -1 3"),
        None
    );
    // too few args: slider_new keeps its defaults (init clear)
    assert_eq!(v("hsl 128 15 0 127 0 1"), None);
    // a radio needs exactly 15 args
    assert_eq!(
        v("hradio 15 1 1 8 empty empty empty 0 -8 0 10 -262144 -1 -1 3 9"),
        None
    );
    assert_eq!(
        v("bng 15 250 50 1 empty empty empty 17 7 0 10 -262144 -1 -1"),
        None
    );
}

/// hvcc mode (C3): desugar_gui adds nothing for an init iemgui.
#[test]
fn hvcc_mode_unchanged() {
    let body = format!(
        "#X obj 0 0 hsl 100 15 0 1 0 1 {} 5730 1;\n#X obj 0 0 print a;\n#X connect 0 0 1 0;\n",
        T
    );
    let h = desugar_gui(&patch(&body, CompatMode::Hvcc));
    assert!(!h.nodes.iter().any(|n| n.name == "loadbang"));
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let d = desugar_gui(&patch(&body, m));
        // the GUI's index is the init source; its body moved, with its edge
        let n0 = d.node(0).expect("node 0");
        assert_eq!(n0.name, "loadbang");
        let body_idx = d
            .nodes
            .iter()
            .find(|n| n.name == "float")
            .expect("body")
            .index;
        assert!(d
            .edges
            .iter()
            .any(|e| e.src_node == body_idx && e.dst_node == 1));
    }
}

/// An init GUI with no outgoing connection (and no send name) is not rewritten.
#[test]
fn unobserved_gui_untouched() {
    let body = format!("#X obj 0 0 hsl 100 15 0 1 0 1 {} 5730 1;\n", T);
    let p = patch(&body, CompatMode::Libpd);
    assert!(!desugar_gui(&p).nodes.iter().any(|n| n.name == "loadbang"));
}

/// h1_hsl_init.pd: the init GUI fires at its own place in the canvas, before the later `[loadbang]`; init 0 is silent.
#[test]
fn h1_order() {
    let body = format!(
        "#X obj 30 30 hsl 100 15 0 1 0 1 {} 5730 1;\n#X obj 30 60 print init1;\n\
         #X obj 200 30 hsl 100 15 0 1 0 0 {} 5730 1;\n#X obj 200 60 print init0;\n\
         #X obj 30 100 loadbang;\n#X msg 30 130 0.2;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 0 0;\n#X connect 5 0 2 0;\n",
        T, T
    );
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            prints(&patch(&body, m)),
            vec!["init1: 0.57575756", "init1: 0.2", "init0: 0.2"]
        );
    }
    // hvcc mode keeps dropping the init (its GUI library has no loadbang)
    assert_eq!(
        prints(&patch(&body, CompatMode::Hvcc)),
        vec!["init1: 0.2", "init0: 0.2"]
    );
}

/// The committed probes, in the order vanilla Pd printed them (RESULTS.md).
#[test]
fn probe_orders() {
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            prints(&probe("g1_classes.pd", m)),
            vec![
                "hsl_lin: 63",
                "hsl_log: 8.808093",
                "lb1: bang",
                "vsl: 1",
                "tgl1: 1",
                "tgl5: 5",
                "tgl0: 0",
                "nbx: 42.5",
                "nbxclip: 10",
                "hradio: 3",
                "vradio: 11",
            ]
        );
        // abstraction beside a root [loadbang]: the abstraction's objects first, in creation order
        assert_eq!(
            prints(&probe("g2_abs.pd", m)),
            vec![
                "a_hsl: 2.440945",
                "a_lb: bang",
                "a_tgl: 1",
                "root_lb: bang",
                "root_hsl: 0.4488189",
            ]
        );
        // sub-patches: the innermost first, then each canvas's objects in creation order
        assert_eq!(
            prints(&probe("g3_sub.pd", m)),
            vec![
                "i_radio: 5",
                "s_nbx: 7",
                "s_lb: bang",
                "r_hsl: 12",
                "r_lb: bang",
            ]
        );
        // g4_send_fed.pd (a send name; its prints run on the run-time queue, measured by the probe): the GUI body
        // feeds its outlet connection first, then its generated `send`, as slider_bang does (outlet, then send)
        let d = desugar_gui(&probe("g4_send_fed.pd", m));
        assert_eq!(d.node(0).map(|n| n.name.as_str()), Some("loadbang"));
        let body = d
            .nodes
            .iter()
            .find(|n| n.name == "float")
            .expect("hsl body")
            .index;
        let outs: Vec<String> = d
            .edges
            .iter()
            .filter(|e| e.src_node == body)
            .map(|e| d.node(e.dst_node).expect("dst").name.clone())
            .collect();
        assert_eq!(outs, vec!["print", "send"]);
    }
}
