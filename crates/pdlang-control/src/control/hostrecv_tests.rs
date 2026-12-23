use super::hvcc_test::parse_patch_file;
use super::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}
fn build(text: &str) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(&pp(text)))
}

/// A CONNECTED receive with no in-patch sender is a HOST receiver on the
/// run-time queue: one dispatch target per name taking five
/// messages (a bang and 1..4 floats), the same hash as hvcc's, a type-4 descriptor entry, no warning; a bus WITH
/// a sender gets the same target; the loadbang trace is target 0's.
#[test]
fn hostless_receive_is_a_host_receiver() {
    let p = build(
        "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s bus;\n#X obj 0 0 r bus;\n\
             #X obj 0 0 print A;\n#X obj 0 0 r nobody;\n#X obj 0 0 print B;\n#X obj 0 0 r nobody;\n\
             #X obj 0 0 print C;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
             #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n",
    )
    .expect("lowers")
    .expect("has control");
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let q = p.queue.expect("a queue plan");
    assert_eq!(q.plain_host, vec![(NodeId::new(5), "nobody".to_string())]);
    assert_eq!(
        q.params
            .iter()
            .map(|x| (x.name.as_str(), x.ptype, x.hash))
            .collect::<Vec<_>>(),
        vec![
            ("bus", 4, hv_hash_str("bus")),
            ("nobody", 4, hv_hash_str("nobody"))
        ],
        "a type-4 entry per plain host receiver, by name"
    );
    let h = hv_hash_str("nobody");
    // one host target, taking a bang and 1..4 floats
    let takes = |h: u32| -> Vec<Vec<u32>> {
        q.targets
            .iter()
            .filter(|t| t.host == Some(h))
            .map(|t| (0..=HOST_MAX_FLOATS).filter(|n| t.host_takes(*n)).collect())
            .collect()
    };
    assert_eq!(takes(h), vec![vec![0, 1, 2, 3, 4]]);
    // `bus` HAS a sender and is a host receiver too (hvcc's switch ignores senders): the same five
    // messages, but it is no entry of `plain_host` (that list is the receives nothing sends to).
    assert_eq!(takes(hv_hash_str("bus")), vec![vec![0, 1, 2, 3, 4]]);
    assert!(q.no_host_input.is_empty());
    // The loadbang (target 0) prints A through the bus; both receives of `nobody` print in file order (B then C).
    let prints = |b: &[QStmt]| -> Vec<String> {
        b.iter()
            .filter_map(|s| match s {
                QStmt::Print { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(prints(&q.targets[0].body), ["A"]);
    let bang = q
        .targets
        .iter()
        .find(|t| t.host == Some(h))
        .and_then(|t| t.host_arm(0))
        .unwrap();
    assert_eq!(prints(bang), ["B", "C"]);
}

/// A host-less receive into a signal object the queue drives (`osc~`'s frequency inlet) is lowered on the
/// queue with the osc~ cell, and so is one into `osc~`'s PHASE inlet (its phase cells). `@hv_param` / `@hv_event` receives are host receivers of a queue plan with a
/// descriptor entry.
#[test]
fn hostless_receive_to_signal_and_extern_receives() {
    let sig = |inlet: InletIdx| {
        build(&format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 print p;\n#X obj 0 0 r f;\n\
             #X obj 0 0 osc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 {};\n#X connect 4 0 5 0;\n",
            inlet
        ))
    };
    let q = sig(InletIdx::new(0))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    assert_eq!(q.osc_cells.len(), 1);
    assert!(q.targets.iter().any(|t| t.host == Some(hv_hash_str("f"))
        && t.arms()
            .iter()
            .any(|b| b.iter().any(|s| matches!(s, QStmt::SetInc { .. })))));
    // into the PHASE inlet: hvcc mode lowers it too (the run-time phase conversion into the phase cells)
    let q = sig(InletIdx::new(1))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    assert_eq!(q.phase_cells.len(), 1);
    assert!(q.targets.iter().any(|t| t.host == Some(hv_hash_str("f"))
        && t.arms()
            .iter()
            .any(|b| b.iter().any(|s| matches!(s, QStmt::HvPhase { .. })))));
    for (ext, ptype) in [("@hv_param", 0), ("@hv_event", 2)] {
        let p = build(&format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 print p;\n#X obj 0 0 r g {};\n\
                 #X obj 0 0 print q;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
                ext
            ))
            .unwrap()
            .unwrap();
        let q = p.queue.expect("a queue plan");
        assert!(q.targets.iter().any(|t| t.host == Some(hv_hash_str("g"))));
        assert_eq!(
            q.params
                .iter()
                .map(|x| (x.name.as_str(), x.ptype))
                .collect::<Vec<_>>(),
            vec![("g", ptype)]
        );
    }
}

/// A patch refused later (after a host-less receive was accepted) still names the receive's
/// static-path refusal (no corpus-errors text moves).
#[test]
fn later_refusal_reports_the_receive_as_before() {
    let e = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 r nobody;\n#X obj 0 0 print p;\n\
             #X obj 0 0 realtime;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 2 0;\n",
    )
    .unwrap_err();
    assert!(
        e.text().contains("`r` (node 1): runtime / host input"),
        "{}",
        e
    );
}

/// `list store` `send`: a deferred event per print behind each receiver (timed path), the
/// receivers fed by it get no warning, a host-less one does.
#[test]
fn list_store_send_is_deferred_and_proves_its_receivers() {
    let p = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7 8;\n#X msg 0 0 send foo;\n\
             #X obj 0 0 list store;\n#X obj 0 0 print L;\n#X obj 0 0 r foo;\n#X obj 0 0 print F;\n\
             #X obj 0 0 r bar;\n#X obj 0 0 print B;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
             #X connect 1 1 2 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
             #X connect 6 0 7 0;\n#X connect 8 0 9 0;\n",
    )
    .expect("lowers")
    .expect("has control");
    let t = p.timed.as_ref().expect("timed path");
    assert!(t.leaves.iter().all(|l| l.is_empty()));
    assert_eq!(t.deferred.len(), t.leaves.len());
    let d = &t.deferred[0];
    assert_eq!(d.len(), 1);
    assert!(d[0].ts.is_empty(), "sent at the loadbang instant (ts 0)");
    assert_eq!(
        t.templates[d[0].tpl],
        (
            "F".to_string(),
            vec![TAtom::C(MAtom::F(7.0)), TAtom::C(MAtom::F(8.0))]
        )
    );
    assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    assert!(p.warnings[0].contains("receive `bar`"), "{:?}", p.warnings);
}

/// The `send` refusals: a non-symbol name; a receiver that feeds anything but `print`.
#[test]
fn list_store_send_refusals() {
    let head = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 3;\n";
    let tail = "#X obj 0 0 list store;\n#X obj 0 0 print L;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 3 0;\n#X connect 1 1 2 0;\n#X connect 2 0 4 1;\n\
                    #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let e = build(&format!("{}#X msg 0 0 send 5;\n{}", head, tail)).unwrap_err();
    assert!(e.text().contains(LS_SEND_NAME_REFUSAL), "{}", e);
    let e = build(&format!(
        "{}#X msg 0 0 send foo;\n{}#X obj 0 0 r foo;\n#X obj 0 0 + 1;\n#X obj 0 0 print F;\n\
             #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n",
        head, tail
    ))
    .unwrap_err();
    assert!(
        e.text().contains("`r` (node 6)") && e.text().contains(LS_SEND_RECV_REFUSAL),
        "{}",
        e
    );
    // A `send` with no name element does nothing (HvControlList.c:449-452).
    let p = build(&format!("{}#X msg 0 0 send;\n{}", head, tail)).expect("lowers");
    assert!(p.is_some());
}

/// `symbol <word>` -> `send $1` -> `list store`: the hash names the receiver; the same hash
/// stored by `append` is refused with its refusal text; `symbol <word>` -> print is refused
/// at expansion as before (r49_02).
#[test]
fn symbol_hash_only_as_a_send_name() {
    let body = |cmd: &str| {
        format!(
                "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 1 2;\n#X obj 0 0 symbol foo;\n\
                 #X msg 0 0 {} \\$1;\n#X obj 0 0 list store;\n#X obj 0 0 print L;\n#X obj 0 0 r foo;\n\
                 #X obj 0 0 print F;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n\
                 #X connect 2 0 5 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                 #X connect 7 0 8 0;\n",
                cmd
            )
    };
    let p = build(&body("send")).expect("lowers").expect("has control");
    let t = p.timed.as_ref().expect("timed");
    assert_eq!(t.deferred[0].len(), 1);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let e = build(&body("append")).unwrap_err();
    assert!(
        e.text().contains("`symbol` (node 3)") && e.text().contains(SYMBOL_HASH_ARG_REFUSAL),
        "{}",
        e
    );
    let e = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 symbol foo;\n#X obj 0 0 print;\n\
                       #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    )
    .unwrap_err();
    assert!(
        e.text().contains("`symbol` (node 1)") && e.text().contains(SYMBOL_HASH_ARG_REFUSAL),
        "{}",
        e
    );
}

/// desugar_gui keeps a GUI whose receive name has no sender only if it has an outgoing edge
/// and cannot reach a signal object. Its generated `receive` (an ordinary one) is a host receiver on the queue; a
/// diagnostic names the GUI box.
#[test]
fn gui_hostless_receive() {
    let tail = "empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
    let p = build(&format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 print p;\n\
             #X obj 0 0 hsl 128 15 0 127 0 0 empty knob {};\n#X obj 0 0 print g;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        tail
    ))
    .expect("lowers")
    .expect("has control");
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let q = p.queue.expect("a queue plan");
    assert_eq!(q.plain_host.len(), 1);
    assert_eq!(q.plain_host[0].1, "knob");
    assert!(q
        .targets
        .iter()
        .any(|t| t.host == Some(hv_hash_str("knob"))));
    // Unconnected: left as it was (refused, s48_r05's shape).
    let d = desugar_gui(&pp(&format!(
        "#X obj 0 0 hsl 128 15 0 127 0 0 empty knob {};\n",
        tail
    )));
    assert_eq!(d.node(NodeId::new(0)).unwrap().name, "hsl");
}

/// Two `@hv_param` receives (`a` into `[print a]`, `b` into `[f 7] -> [print b]`) and an `@hv_event` one (`e`).
const H3_PARAMS: &str =
    "#X obj 0 0 r a @hv_param;\n#X obj 0 0 print a;\n#X obj 0 0 r b @hv_param;\n\
     #X obj 0 0 f 7;\n#X obj 0 0 print b;\n#X obj 0 0 r e @hv_event;\n#X obj 0 0 print e;\n\
     #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";

/// The plan of [`H3_PARAMS`] in `mode`, with the added bang arm of receiver `fail` (if any) failing
/// (`HOST_BANG_FAIL_TEST`).
fn h3_plan(mode: crate::pdparse::CompatMode, fail: Option<&str>) -> QueuePlan {
    let mut p = pp(H3_PARAMS);
    p.compat = mode;
    super::build_queue::HOST_BANG_FAIL_TEST.with(|c| *c.borrow_mut() = fail.map(str::to_string));
    let r = ControlPlan::build(&desugar_gui(&p));
    super::build_queue::HOST_BANG_FAIL_TEST.with(|c| *c.borrow_mut() = None);
    r.expect("lowers")
        .expect("has control")
        .queue
        .expect("a queue plan")
}

/// The counts (0 = a bang) the host target of `name` takes.
fn h3_takes(q: &QueuePlan, name: &str) -> Vec<u32> {
    let t = q
        .targets
        .iter()
        .find(|t| t.host == Some(hv_hash_str(name)))
        .expect("a host target");
    (0..=HOST_MAX_FLOATS).filter(|n| t.host_takes(*n)).collect()
}

/// libpd / pdlang mode: every host receiver takes a bang, its arm after the float arms (as `[r NAME]` passes one on);
/// hvcc mode only the `@hv_event` one. The bang arm of `[f 7]` outputs the float it holds.
#[test]
fn pd_modes_give_every_host_receiver_a_bang() {
    use crate::pdparse::CompatMode;
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = h3_plan(mode, None);
        for name in ["a", "b", "e"] {
            assert_eq!(h3_takes(&q, name), vec![0, 1, 2, 3, 4], "{mode:?} {name}");
        }
        let b = q
            .targets
            .iter()
            .find(|t| t.host == Some(hv_hash_str("b")))
            .unwrap();
        assert_eq!(
            b.host_hdrs,
            [1, 2, 3, 4, 0].map(QTarget::host_header).to_vec(),
            "{mode:?}: the bang arm last"
        );
        let arm = b.host_arm(0).expect("a bang arm");
        assert!(
            arm.iter()
                .any(|s| matches!(s, QStmt::Print { label, .. } if label == "b")),
            "{mode:?}: {arm:?}"
        );
    }
    // hvcc mode: a bang into every receiver at `all` (hv_sendBangToReceiver), only into the `@hv_event` one at
    // `float`
    let q = h3_plan(CompatMode::Hvcc, None);
    for name in ["a", "b", "e"] {
        assert_eq!(h3_takes(&q, name), vec![0, 1, 2, 3, 4], "hvcc {name}");
    }
    let q = crate::control::with_host_atoms(crate::control::HostAtoms::Float, || {
        h3_plan(CompatMode::Hvcc, None)
    });
    assert_eq!(h3_takes(&q, "a"), vec![1, 2, 3, 4]);
    assert_eq!(h3_takes(&q, "b"), vec![1, 2, 3, 4]);
    assert_eq!(h3_takes(&q, "e"), vec![0, 1, 2, 3, 4]);
}

/// A bang arm that does not compile is left out, never a refusal: the receiver takes its floats only (`pdlang_send`
/// answers 0 for its bang), the sim is restored to its state before the arm (the same cells, targets and the other
/// receivers' arms as a plan whose arm compiled), and an `@hv_event` receiver's own bang is not such an arm.
#[test]
fn a_bang_arm_that_fails_is_left_out() {
    use crate::pdparse::CompatMode;
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ok = h3_plan(mode, None);
        let q = h3_plan(mode, Some("b"));
        assert_eq!(h3_takes(&q, "a"), vec![0, 1, 2, 3, 4], "{mode:?}");
        assert_eq!(h3_takes(&q, "b"), vec![1, 2, 3, 4], "{mode:?}");
        assert_eq!(q.targets.len(), ok.targets.len(), "{mode:?}");
        assert_eq!(q.cells, ok.cells, "{mode:?}");
        let body = |q: &QueuePlan, n: &str| {
            q.targets
                .iter()
                .find(|t| t.host == Some(hv_hash_str(n)))
                .map(|t| t.body.clone())
        };
        assert_eq!(body(&q, "a"), body(&ok, "a"), "{mode:?}");
        let e = h3_plan(mode, Some("e"));
        assert_eq!(h3_takes(&e, "e"), vec![0, 1, 2, 3, 4], "{mode:?}");
    }
}

/// `--host-atoms=float`: no receiver gets an added arm (bang, `symbol S`, selector), so a plain receiver takes 1..=4
/// floats only and an `@hv_event` one also its bang, in every mode; hvcc mode's plan is the same at either value.
#[test]
fn host_atoms_float_leaves_out_the_added_arms() {
    use crate::pdparse::CompatMode;
    let float = |mode| super::with_host_atoms(super::HostAtoms::Float, || h3_plan(mode, None));
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let q = float(mode);
        assert_eq!(h3_takes(&q, "a"), vec![1, 2, 3, 4], "{mode:?}");
        assert_eq!(h3_takes(&q, "b"), vec![1, 2, 3, 4], "{mode:?}");
        assert_eq!(h3_takes(&q, "e"), vec![0, 1, 2, 3, 4], "{mode:?}");
        for t in q.targets.iter().filter(|t| t.host.is_some()) {
            assert!(
                t.host_hdrs.iter().all(|h| (h >> 8) & 3 != 2),
                "{mode:?}: a symbol arm {:?}",
                t.host_hdrs
            );
        }
    }
    let all = h3_plan(CompatMode::Hvcc, None);
    let q = float(CompatMode::Hvcc);
    assert_eq!(q.targets.len(), all.targets.len());
    assert_eq!(q.cells, all.cells);
}

/// `r pin -> metro 10 -> f`, the `f`'s outlet wired to its own right inlet (tests/patches/selfconn/slc_g_qforder.pd).
const SELFCONN_PIN: &str = "#X obj 0 0 r pin;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
     #X obj 0 0 print X;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n#X connect 2 0 2 1;\n#X connect 2 0 3 0;\n\
     #X connect 3 0 2 1;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n";

/// hvcc mode refuses [`SELFCONN_PIN`] on the run-time queue (a control self-connection) and the static schedule
/// builds no control of it, so there is no plan: the exposed `r pin` (every receive, or `pin` listed) never fires, and
/// the build emits its `-Wunsent-receive` warning naming the queue's refusal. The pd modes build the patch on the
/// queue, with `pin` a host receiver and no warning.
#[test]
fn an_exposed_receive_the_refused_queue_leaves_inert_is_warned() {
    use crate::pdparse::CompatMode;
    for names in [None, Some(vec!["pin".to_string()])] {
        let plan = |mode| {
            let mut p = pp(SELFCONN_PIN);
            p.compat = mode;
            crate::control::warn::collect(|| {
                super::with_host_receives(names.clone(), || ControlPlan::build(&desugar_gui(&p)))
                    .expect("builds")
            })
        };
        let (h, emitted) = plan(CompatMode::Hvcc);
        assert!(h.is_none(), "{names:?}");
        let w: Vec<_> = emitted
            .iter()
            .map(|w| (w.name, w.node, w.text.as_str()))
            .collect();
        assert_eq!(
            w,
            vec![(
                crate::control::warn::UNSENT_RECEIVE,
                Some(NodeId::new(0)),
                "control: `r` (node 0): receive `pin` has no in-patch sender and is not lowered as a host receiver in \
                 this patch (the run-time control queue refuses this patch: `f` (node 2): is connected to its own \
                 inlet (outlet 0 -> inlet 1): hvcc fails at generation on a control self-connection, so it is not \
                 supported), so it never fires"
            )],
            "{names:?}"
        );
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let (q, emitted) = plan(mode);
            let q = q.expect("a plan");
            assert!(
                emitted.is_empty() && q.warnings.is_empty(),
                "{mode:?} {names:?}: {:?}",
                q.warnings
            );
            assert_eq!(
                h3_takes(&q.queue.expect("a queue plan"), "pin"),
                vec![0, 1, 2, 3, 4]
            );
        }
    }
}
