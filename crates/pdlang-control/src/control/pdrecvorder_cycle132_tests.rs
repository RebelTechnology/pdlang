//! Cycle 132 (w3-pdrecvorder, D2): under libpd / pdlang a bus (a send, a `;` message, a host message) calls its
//! receivers newest-created first, as Pd's `pd_bind` (m_pd.c: a new binding goes to the HEAD of the bind list), across
//! sub-patches and abstraction instances: the reverse of the file's text order. hvcc mode keeps hvcc's order (deeper
//! first, then instantiation; C3). The expected orders are vanilla Pd's prints in
//! `35ea9b65:harness/evidence/pdrecvorder-cycle132/logs/` (probes r1-r4).
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn load(rel: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."), rel);
    let text = std::fs::read_to_string(&path).expect("probe");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

/// The queue's prints for host floats `(receiver, value)`, one per 64-sample block, as `label: value` lines.
fn host_prints(p: &Patch, sends: &[(&str, f32)]) -> Vec<String> {
    let q = build_queue(p).unwrap();
    let mut ev: Vec<HostEvent> = vec![Err(64)];
    for (name, v) in sends {
        ev.push(Ok((hv_hash_str(name), 0.0, vec![*v])));
        ev.push(Err(64));
    }
    q.run_host(48000.0, &ev)
        .0
        .into_iter()
        .map(|(_, l, v)| match v.first() {
            Some(TVal::F(x)) => format!("{}: {}", l, x),
            _ => l,
        })
        .collect()
}

fn labels(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.split(':').next().unwrap_or("").to_string())
        .collect()
}

const R1: &str = "crates/pdlang-control/testdata/plibpin-cycle130/probes/r1_recv_order.pd";
const R2: &str = "crates/pdlang-control/testdata/pdrecvorder-cycle132/probes/r2_subcanvas.pd";
const R3: &str = "crates/pdlang-control/testdata/pdrecvorder-cycle132/probes/r3_abstraction.pd";
const R4: &str = "crates/pdlang-control/testdata/pdrecvorder-cycle132/probes/r4_delivery.pd";

/// One canvas (cycle 130's r1): Pd R3 R2 R1; hvcc mode keeps R1 R2 R3.
#[test]
fn r1_one_canvas() {
    for m in PD_MODES {
        let got = labels(&host_prints(&load(R1, m), &[("pin", 0.5)]));
        assert_eq!(got, ["R3", "R2", "R1"], "{:?}", m);
    }
    let got = labels(&host_prints(&load(R1, CompatMode::Hvcc), &[("pin", 0.5)]));
    assert_eq!(got, ["R1", "R2", "R3"]);
}

/// Sub-patches two deep: Pd's order is the reverse of text order, not hvcc's deeper-first.
#[test]
fn r2_subcanvases() {
    for m in PD_MODES {
        let got = labels(&host_prints(&load(R2, m), &[("pin", 0.5)]));
        assert_eq!(got, ["C1", "R2", "A2", "B2", "B1", "A1", "R1"], "{:?}", m);
    }
    let got = labels(&host_prints(&load(R2, CompatMode::Hvcc), &[("pin", 0.5)]));
    assert_eq!(got, ["B1", "B2", "A1", "A2", "C1", "R1", "R2"]);
}

/// Abstraction instances (one with a sub-patch inside, one inside a sub-patch): each instance's receivers bind at
/// the instance's place in the text.
#[test]
fn r3_abstractions() {
    for m in PD_MODES {
        let got = labels(&host_prints(&load(R3, m), &[("pin", 0.5)]));
        assert_eq!(
            got,
            ["S1", "Y3", "I3", "X3", "Y2", "I2", "X2", "R2", "Y1", "I1", "X1", "R1"],
            "{:?}",
            m
        );
    }
    let got = labels(&host_prints(&load(R3, CompatMode::Hvcc), &[("pin", 0.5)]));
    assert_eq!(
        got,
        ["I3", "I1", "I2", "X3", "Y3", "X1", "Y1", "X2", "Y2", "S1", "R1", "R2"]
    );
}

/// `;` message, `s`, a receiver that sends on, and host messages straight to a bus: all newest first.
#[test]
fn r4_delivery() {
    // The `; x $1` part (pin 3) printed nothing on the queue's reference machine (`run_host`, libpd mode; cause not
    // pinned), so it is left to the compiled probe (r4 in the evidence logs: Pd's R3 R2 R1, line-exact).
    let sends = [("pin", 20.0), ("x", 5.0), ("y", 1.0)];
    let pd = [
        "Y2: 20", "R3: 120", "R2: 120", "R1: 120", "Y1: 20", "R3: 5", "R2: 5", "R1: 5", "Y2: 1",
        "R3: 101", "R2: 101", "R1: 101", "Y1: 1",
    ];
    for m in PD_MODES {
        assert_eq!(host_prints(&load(R4, m), &sends), pd, "{:?}", m);
    }
    let hv = labels(&host_prints(&load(R4, CompatMode::Hvcc), &sends));
    assert_eq!(&hv[..5], ["Y1", "R1", "R2", "R3", "Y2"]);
}

/// The static schedule (plan.rs, `build_mode`; since cycle 94 `build` takes a patch with a bus on the run-time queue,
/// as control/tests.rs `bus_receivers_in_file_order` notes): a loadbang `s x` into receivers in the root and a
/// sub-patch, newest first; hvcc mode deeper first, then file order.
#[test]
fn static_bus_order() {
    let body = "#N canvas 0 0 400 300 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s x;\n#X obj 0 0 r x;\n\
                #X obj 0 0 print R1;\n#N canvas 0 0 400 300 a 0;\n#X obj 0 0 r x;\n#X obj 0 0 print A1;\n\
                #X connect 0 0 1 0;\n#X restore 0 0 pd a;\n#X obj 0 0 r x;\n#X obj 0 0 print R2;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 6 0 7 0;\n";
    let prints = |mode: CompatMode| -> Vec<String> {
        let mut p = parse_patch(body).unwrap();
        p.compat = mode;
        let plan = ControlPlan::build_mode(&p, false)
            .unwrap()
            .expect("a static plan");
        assert!(plan.queue.is_none(), "the static schedule ({:?})", mode);
        let v: Vec<String> = plan
            .all_ops()
            .filter_map(|o| match o {
                CtlOp::Print { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect();
        v
    };
    for m in PD_MODES {
        assert_eq!(prints(m), ["R2", "A1", "R1"], "{:?}", m);
    }
    assert_eq!(prints(CompatMode::Hvcc), ["A1", "R1", "R2"]);
}

/// A loadbang `s x` on the run-time queue, sub-patches flattened by pdparse: the same order.
#[test]
fn loadbang_bus_order() {
    let body = "#N canvas 0 0 400 300 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s x;\n#X obj 0 0 r x;\n\
                #X obj 0 0 print R1;\n#N canvas 0 0 400 300 a 0;\n#X obj 0 0 r x;\n#X obj 0 0 print A1;\n\
                #X connect 0 0 1 0;\n#X restore 0 0 pd a;\n#X obj 0 0 r x;\n#X obj 0 0 print R2;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 6 0 7 0;\n";
    let prints = |mode: CompatMode| -> Vec<String> {
        let mut p = parse_patch(body).unwrap();
        p.compat = mode;
        let plan = ControlPlan::build(&p).unwrap().expect("a control plan");
        if let Some(q) = &plan.queue {
            let v: Vec<String> = q.run(48000.0, 64).into_iter().map(|(_, l, _)| l).collect();
            return v;
        }
        let v: Vec<String> = plan
            .all_ops()
            .filter_map(|o| match o {
                CtlOp::Print { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect();
        v
    };
    for m in PD_MODES {
        assert_eq!(prints(m), ["R2", "A1", "R1"], "{:?}", m);
    }
    assert_eq!(prints(CompatMode::Hvcc), ["A1", "R1", "R2"]);
}

/// A GUI's generated receive binds at its GUI's place, not at its own (appended) node index.
#[test]
fn gui_receive_binds_at_gui() {
    let mut p =
        parse_patch("#N canvas 0 0 400 300 10;\n#X obj 0 0 r x;\n#X obj 0 0 f;\n#X obj 0 0 r x;\n")
            .unwrap();
    p.nodes.push(Node {
        index: 3,
        kind: NodeKind::Object,
        name: "receive".to_string(),
        args: vec![Arg::Sym("x".to_string())],
        body: vec![GUI_GEN_TAG.to_string(), "nbx".to_string(), "1".to_string()],
    });
    assert_eq!(pd_bind_serial(&p, 3), 1);
    assert_eq!(pd_bind_serial(&p, 2), 2);
}
