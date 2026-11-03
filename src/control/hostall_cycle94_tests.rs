//! Cycle 94 (w1-hostall, BACKLOG B102, a wrong output on master): a connected plain `r NAME` that HAS an in-patch sender is a host
//! receiver on the run-time queue too. Quotes: `harness/evidence/hostall-cycle94/hvcc_quotes94.txt` (HA01-HA08) and
//! `harness/evidence/hostr-cycle93/hvcc_quotes93.txt` (HR04 HR10 HR13). Probes with hvcc's own traces:
//! `harness/evidence/hostall-cycle94/probes/` (their rows run in `harness/forms/paramvec-rows-hostall.txt`).

use super::*;
use crate::pdtree::parse_patch_file;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

fn build(text: &str) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(&pp(text)))
}

/// Judge 93's j93e: `loadbang -> 4 -> s hostM`, `r hostM -> print P`.
const J93E: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 4;\n#X obj 0 0 s hostM;\n#X obj 0 0 r hostM;\n#X obj 0 0 print P;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";

fn host_targets(q: &QueuePlan, name: &str) -> usize {
    q.targets
        .iter()
        .filter(|t| t.host == Some(hv_hash_str(name)))
        .count()
}

/// j93e: the patch takes the run-time queue (it was a static schedule with no host entry), `hostM` has the five host targets
/// (a bang and 1..4 floats) of any host receiver, it is no entry of `plain_host` (that list is the receives nothing sends to, the
/// render ABI's warning), and nothing is left out.
#[test]
fn a_sent_receive_is_a_host_receiver_on_the_queue() {
    let p = build(J93E).unwrap().unwrap();
    assert!(
        p.warnings.is_empty() && p.no_host_input.is_empty(),
        "{:?}",
        p.warnings
    );
    let q = p.queue.expect("a queue plan");
    assert_eq!(host_targets(&q, "hostM"), 5);
    assert!(q.plain_host.is_empty() && q.no_host_input.is_empty() && q.params.is_empty());
    // the loadbang's own message is target 0 and prints P (HA04: the constructor's init message runs before any host message)
    assert!(q.targets[0]
        .body
        .iter()
        .any(|s| matches!(s, QStmt::Print { label, .. } if label == "P")));
}

/// The classification: (first receive node of the name, name, has an in-patch sender). A `;` part and a connected `s` send; an `s`
/// with no incoming connection does not (hvcc removes it); an unsent name is returned only when "no sender" is PROVEN.
#[test]
fn sent_and_unsent_host_receivers() {
    let p = pp("#X obj 0 0 loadbang;\n#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X obj 0 0 r b;\n\
                #X obj 0 0 print;\n#X obj 0 0 s c;\n#X obj 0 0 r c;\n#X obj 0 0 print;\n\
                #X msg 0 0 1 \\; d 2;\n#X obj 0 0 r d;\n#X obj 0 0 print;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 7 0 8 0;\n\
                #X connect 0 0 9 0;\n#X connect 10 0 11 0;\n");
    assert_eq!(
        plain_host_recvs_all(&p),
        vec![
            (2, "a".to_string(), true),
            (4, "b".to_string(), false),
            (7, "c".to_string(), false),
            (10, "d".to_string(), true)
        ]
    );
    // a `list store` makes "no sender" unproven for the unsent names; a name that HAS a sender needs no proof
    let p = pp("#X obj 0 0 list store;\n#X obj 0 0 loadbang;\n#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n\
                #X obj 0 0 r b;\n#X obj 0 0 print;\n\
                #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n");
    assert_eq!(plain_host_recvs_all(&p), vec![(3, "a".to_string(), true)]);
}

/// hvcc rejects a connection into the right inlet of `s` (HA05): such a patch has no host receivers, the queue never takes it
/// first, and it keeps the static path's refusal.
#[test]
fn a_send_with_a_connected_right_inlet_stays_refused() {
    let t = "#X obj 0 0 loadbang;\n#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n";
    assert!(plain_host_recvs_all(&pp(t)).is_empty());
    let e = build(t).unwrap_err();
    assert!(e.contains("right inlet of a control send"), "{}", e);
}

/// A `;` remote send is not lowered on the queue (B39), so a receive whose sender is a `;` part stays on the static schedule: no
/// host input, and the plan names the receive and the queue's cause (the compiler warns once per name on the ctx ABI).
#[test]
fn a_remote_sender_keeps_the_static_plan_and_is_named() {
    let p = build(
        "#X obj 0 0 loadbang;\n#X msg 0 0 3 \\; hostN 5;\n#X obj 0 0 print L;\n#X obj 0 0 r hostN;\n#X obj 0 0 print N;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
    )
    .unwrap()
    .unwrap();
    assert!(p.queue.is_none());
    assert_eq!(p.no_host_input.len(), 1, "{:?}", p.no_host_input);
    let (i, name, cause) = &p.no_host_input[0];
    assert_eq!((*i, name.as_str()), (3, "hostN"));
    assert!(cause.contains("B39"), "{}", cause);
    // the static plan is the one it was: both prints in its schedule, no warning of D102 (the receive HAS a sender)
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
}

/// A patch the queue could take only WITHOUT its sent receives (a queue bound: five host targets per name, at most
/// MAX_QUEUE_TARGETS targets) is built as it was before cycle 94: no patch that built is refused now, and the receives left out
/// are named with the cause. 60 sent names would need 300 targets; the unsent `solo` still is a host receiver.
#[test]
fn a_queue_bound_leaves_the_sent_names_out_not_the_patch() {
    let mut t = String::from(
        "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 r solo;\n#X obj 0 0 print S;\n",
    );
    // nodes: 0 loadbang, 1 msg, 2 r solo, 3 print S; then per name k: s (4 + 3k), r (5 + 3k), print (6 + 3k)
    let mut c = String::from("#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n");
    let names = 60;
    for k in 0..names {
        t.push_str(&format!(
            "#X obj 0 0 s n{k};\n#X obj 0 0 r n{k};\n#X obj 0 0 print n{k};\n"
        ));
        c.push_str(&format!(
            "#X connect 1 0 {s} 0;\n#X connect {r} 0 {p} 0;\n",
            s = 4 + 3 * k,
            r = 5 + 3 * k,
            p = 6 + 3 * k
        ));
    }
    t.push_str(&c);
    let p = build(&t).unwrap().unwrap();
    let q = p.queue.expect("the queue takes the patch");
    assert_eq!(host_targets(&q, "solo"), 5);
    assert_eq!(host_targets(&q, "n0"), 0);
    assert_eq!(q.no_host_input.len(), names);
    assert!(
        q.no_host_input
            .iter()
            .all(|(_, _, why)| why.contains("run-time control queue")),
        "{:?}",
        q.no_host_input[0]
    );
}
