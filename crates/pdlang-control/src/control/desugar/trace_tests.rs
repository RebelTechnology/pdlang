//! Vanilla Pd's `trace` in libpd / pdlang mode ([`trace::lower_pd_traces`]), on the static loadbang schedule and on
//! the run-time queue; hvcc mode keeps the refusal. Each expected print is libpd's own (tests/patches/trace/, the rows
//! of tests/cases/trace.mk).
use super::trace::{may_set_tracing, trace_args_ok, TRACE_POST, TRACE_TRACING_REFUSAL};
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const POST: &str = "error: trace requested but tracing is not enabled";

fn parsed(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// The patch as the lowering sees it: aliases and defaults, then the GUI rewrites.
fn lowered(body: &str, mode: CompatMode) -> Patch {
    desugar_gui(&else_knob_as_knob(&parsed(body, mode)))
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
                    MAtom::Sym(s) => s.clone(),
                    MAtom::Bang => "bang".to_string(),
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
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                }))
            )
        })
        .collect()
}

/// loadbang (-> `del 1` when `queue`) -> `[t b ...]` whose outlets, right to left, send `msgs` (each `(text, inlet)`)
/// into `[trace args]` -> `[print o]`.
fn chain(msgs: &[(&str, usize)], args: &str, queue: bool) -> String {
    let mut s = String::from("#X obj 10 10 loadbang;\n");
    let first = if queue {
        s.push_str("#X obj 10 30 del 1;\n");
        2
    } else {
        1
    };
    let bs = vec!["b"; msgs.len()].join(" ");
    s.push_str(&format!("#X obj 10 50 t {};\n", bs));
    for (m, _) in msgs {
        s.push_str(&format!("#X msg 10 70 {};\n", m));
    }
    let tr = first + 1 + msgs.len();
    let args = if args.is_empty() {
        String::new()
    } else {
        format!(" {}", args)
    };
    s.push_str(&format!("#X obj 10 90 trace{};\n", args));
    s.push_str("#X obj 10 110 print o;\n");
    for i in 0..first {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    // The first message fires first: it hangs on the trigger's rightmost outlet.
    for (k, (_, inlet)) in msgs.iter().enumerate() {
        let m = first + 1 + k;
        s.push_str(&format!(
            "#X connect {} {} {} 0;\n",
            first,
            msgs.len() - 1 - k,
            m
        ));
        s.push_str(&format!("#X connect {} 0 {} {};\n", m, tr, inlet));
    }
    s.push_str(&format!("#X connect {} 0 {} 0;\n", tr, tr + 1));
    s
}

fn outs(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .map(|l| {
            if l.starts_with("error:") {
                l.to_string()
            } else {
                format!("o: {}", l)
            }
        })
        .collect()
}

fn both(msgs: &[(&str, usize)], args: &str, mode: CompatMode) -> [Vec<String>; 2] {
    let s = sprints(&lowered(&chain(msgs, args, false), mode));
    let q = qprints(&lowered(&chain(msgs, args, true), mode));
    [s, q]
}

#[test]
fn the_post_is_pds_text() {
    assert_eq!(
        TRACE_POST.join(" "),
        "trace requested but tracing is not enabled"
    );
}

#[test]
fn an_unconnected_count_inlet_is_a_pass_through() {
    // tests/patches/trace/ptrc_a_pass.pd's messages and libpd's trace.
    let msgs = [
        ("bang", 0),
        ("3", 0),
        ("symbol foo", 0),
        ("list 1 2 3", 0),
        ("foo 1 2", 0),
    ];
    let want = outs(&["bang", "3", "symbol foo", "1 2 3", "foo 1 2"]);
    for mode in PD {
        for args in ["", "nm", "0"] {
            let p = lowered(&chain(&msgs, args, false), mode);
            let t = p.node(NodeId::new(7)).unwrap();
            assert_eq!(
                (t.name.as_str(), &t.args),
                ("t", &vec![Arg::Sym("a".into())])
            );
            assert!(p.nodes.iter().all(|n| n.name != "trace"));
            let [s, q] = both(&msgs, args, mode);
            assert_eq!(s, want, "static {:?} {:?}", mode, args);
            assert_eq!(q, want, "queue {:?} {:?}", mode, args);
        }
    }
}

#[test]
fn a_connected_count_inlet_becomes_the_counting_graph() {
    for mode in PD {
        let p = lowered(&chain(&[("0", 1), ("3", 0)], "", false), mode);
        assert!(p.nodes.iter().all(|n| n.name != "trace"));
        // The entry `[t a b]` keeps the trace's index; the count's message goes into the new `[f]`'s right inlet.
        let t = p.node(NodeId::new(4)).unwrap();
        assert_eq!(t.name, "t");
        assert_eq!(t.args, vec![Arg::Sym("a".into()), Arg::Sym("b".into())]);
        let into_t: Vec<usize> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::new(4))
            .map(|e| e.dst_inlet.index())
            .collect();
        assert_eq!(into_t, vec![0]);
        let count = p
            .edges
            .iter()
            .find(|e| e.src_node == NodeId::new(2))
            .map(|e| (e.dst_node, e.dst_inlet))
            .unwrap();
        assert_eq!(p.node(count.0).unwrap().name, "f");
        assert_eq!(count.1, InletIdx::new(1));
        let print = p
            .nodes
            .iter()
            .find(|n| n.name == "print" && n.index != NodeId::new(5))
            .expect("the post's print");
        assert_eq!(print.body, vec!["error".to_string()]);
        for name in ["spigot", ">=", "==", "sel"] {
            assert!(p.nodes.iter().any(|n| n.name == name), "{}", name);
        }
    }
}

#[test]
fn a_zero_count_passes_every_message_on_the_queue() {
    // tests/patches/trace/ptrc_b_named.pd (the static schedule's symbol rows need `spigot`'s symbol readiness).
    let msgs = [
        ("0", 1),
        ("bang", 0),
        ("3", 0),
        ("symbol foo", 0),
        ("list 1 2 3", 0),
        ("foo 1 2", 0),
    ];
    let want = outs(&["bang", "3", "symbol foo", "1 2 3", "foo 1 2"]);
    for mode in PD {
        let q = qprints(&lowered(&chain(&msgs, "nm", true), mode));
        assert_eq!(q, want, "{:?}", mode);
    }
    let floats = [("0", 1), ("bang", 0), ("3", 0), ("list 1 2 3", 0)];
    for mode in PD {
        assert_eq!(
            both(&floats, "nm", mode),
            [outs(&["bang", "3", "1 2 3"]), outs(&["bang", "3", "1 2 3"])],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_positive_count_posts_once_resets_and_swallows() {
    // tests/patches/trace/ptrc_c_count.pd and ptrc_d_negfrac.pd with float messages, and libpd's traces.
    let count = [("2", 1), ("1", 0), ("2", 0), ("3", 0)];
    let negfrac = [
        ("-3", 1),
        ("1", 0),
        ("0.9", 1),
        ("2", 0),
        ("1.5", 1),
        ("3", 0),
        ("4", 0),
    ];
    for mode in PD {
        let [s, q] = both(&count, "", mode);
        assert_eq!(s, outs(&[POST, "2", "3"]), "static {:?}", mode);
        assert_eq!(q, outs(&[POST, "2", "3"]), "queue {:?}", mode);
        let [s, q] = both(&negfrac, "", mode);
        assert_eq!(s, outs(&["1", "2", POST, "4"]), "static {:?}", mode);
        assert_eq!(q, outs(&["1", "2", POST, "4"]), "queue {:?}", mode);
        // A selector message is swallowed and passed as Pd does (ptrc_c_count.pd's `foo 1` / `bar 2`), on the queue.
        let sel = [("2", 1), ("foo 1", 0), ("bar 2", 0)];
        assert_eq!(
            qprints(&lowered(&chain(&sel, "", true), mode)),
            outs(&[POST, "bar 2"]),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_set_tracing_message_keeps_a_counted_trace_refused() {
    let tracing = "#X msg 200 10 \\; pd set-tracing 1;\n";
    for mode in PD {
        let body = format!("{}{}", chain(&[("1", 1), ("3", 0)], "", false), tracing);
        let p = lowered(&body, mode);
        assert!(may_set_tracing(&p));
        let t = p.node(NodeId::new(4)).unwrap();
        assert_eq!(t.name, "trace");
        assert_eq!(
            check_lowered_classes(&p).unwrap_err().text(),
            format!("control: `trace` (node 4): {}", TRACE_TRACING_REFUSAL)
        );
        // With the count inlet unconnected the count stays 0: Pd passes every message, tracing or not.
        let body = format!("{}{}", chain(&[("3", 0)], "", false), tracing);
        let p = lowered(&body, mode);
        assert!(p.nodes.iter().all(|n| n.name != "trace"));
    }
}

#[test]
fn arguments_pd_refuses_keep_the_box() {
    let n = |args: &str| {
        parsed(&format!("#X obj 0 0 trace {};\n", args), CompatMode::Libpd).nodes[0].clone()
    };
    assert!(trace_args_ok(&n("")));
    assert!(trace_args_ok(&n("nm 3")));
    assert!(trace_args_ok(&n("0")));
    assert!(!trace_args_ok(&n("3")));
    for mode in PD {
        let p = lowered(&chain(&[("3", 0)], "3", false), mode);
        assert!(p.nodes.iter().any(|n| n.name == "trace"), "{:?}", mode);
        let e = check_lowered_classes(&p).unwrap_err();
        assert!(
            e.text()
                .contains("class `trace` is not lowered by pdlang yet"),
            "{}",
            e
        );
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    for queue in [false, true] {
        for msgs in [&[("3", 0)][..], &[("1", 1), ("3", 0)][..]] {
            let p = parsed(&chain(msgs, "", queue), CompatMode::Hvcc);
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
}
