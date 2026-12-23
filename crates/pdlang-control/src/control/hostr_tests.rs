//! A plain `r NAME` that nothing in the patch sends to is a host receiver on the
//! run-time queue. Probes with hvcc's own traces:
//! `crates/pdlang-codegen/testdata/hostr/probes/` (their rows are the `hvfpar-p93*-hvcc` rows of `tests/cases/hvfpar.mk`).

use super::hvcc_test::parse_patch_file;
use super::*;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

fn names(p: &Patch) -> Vec<String> {
    plain_host_recvs(p).into_iter().map(|(_, n)| n).collect()
}

/// A connected, unsent, plain, non-MIDI, non-extern receive is a host receiver (HR01-HR05); nothing else is.
#[test]
fn which_receives_are_host_receivers() {
    // connected and unsent
    let p = pp("#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n");
    assert_eq!(names(&p), ["a"]);
    // two receives of one name: one entry, the first node (file order)
    let p = pp(
        "#X obj 0 0 r a;\n#X obj 0 0 print;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    assert_eq!(
        plain_host_recvs(&p),
        vec![(NodeId::new(0), "a".to_string())]
    );
    // no outgoing connection: hvcc removes the receive (HR03), so it is no host receiver
    let p = pp("#X obj 0 0 r a;\n#X obj 0 0 print;\n");
    assert!(names(&p).is_empty());
    // a connected `s` of the name is an in-patch sender: not a host receiver (hvcc would still address it, HR13; recorded)
    let p = pp(
        "#X obj 0 0 loadbang;\n#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    assert!(names(&p).is_empty());
    // an `s` with no incoming connection is removed by hvcc (HLangSend.reduce): it is no sender
    let p = pp("#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 1 0 2 0;\n");
    assert_eq!(names(&p), ["a"]);
    // a `;` remote part is a sender
    let p = pp(
        "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\; a 2;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    assert!(names(&p).is_empty());
    // an extern receive is the parameter path's, a MIDI input name is the MIDI input path's
    let p = pp(
        "#X obj 0 0 r a @hv_param 0 1 0.5;\n#X obj 0 0 print;\n#X obj 0 0 r __hv_notein;\n#X obj 0 0 print;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    assert!(names(&p).is_empty());
    // a numeric / `$` name stays what it was
    let p = pp("#X obj 0 0 r 5;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n");
    assert!(names(&p).is_empty());
}

/// An unsent receive with no outgoing connection is no receiver in hvcc (HR03): the queue accepts it as inert (it was refused as
/// "host input"), and it makes no host target; a connected one beside it still does.
#[test]
fn an_unconnected_receive_is_inert_on_the_queue() {
    let p = pp(
        "#X obj 0 0 loadbang;\n#X obj 0 0 print a;\n#X obj 0 0 r zz;\n#X obj 0 0 r yy;\n#X obj 0 0 print y;\n\
         #X connect 0 0 1 0;\n#X connect 3 0 4 0;\n",
    );
    let q = build_queue(&p).expect("lowers");
    assert_eq!(q.plain_host, vec![(NodeId::new(3), "yy".to_string())]);
    assert!(!q.targets.iter().any(|t| t.host == Some(hv_hash_str("zz"))));
    assert!(q.targets.iter().any(|t| t.host == Some(hv_hash_str("yy"))));
    // all-unconnected: nothing is a host receiver, and the queue still lowers it
    let p =
        pp("#X obj 0 0 loadbang;\n#X obj 0 0 print a;\n#X obj 0 0 r zz;\n#X connect 0 0 1 0;\n");
    let q = build_queue(&p).expect("lowers");
    assert!(q.plain_host.is_empty() && q.targets.iter().all(|t| t.host.is_none()));
}

/// The run-time-sender proof rule: anything that can send to a name chosen at run time keeps every receive unproven (it
/// stays refused on the queue, with the host-receiver refusal text).
#[test]
fn a_run_time_named_sender_keeps_every_receive_unproven() {
    // `list store` (its `send` message)
    let p = pp("#X obj 0 0 list store;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 1 0 2 0;\n");
    assert!(names(&p).is_empty());
    assert!(build_queue(&p)
        .unwrap_err()
        .text()
        .contains(QUEUE_HOST_REFUSAL));
    // an `s` whose right inlet is connected
    let p = pp(
        "#X obj 0 0 loadbang;\n#X obj 0 0 s b;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n\
         #X connect 2 0 3 0;\n",
    );
    assert!(names(&p).is_empty());
    // an `s` whose name is not a plain symbol
    let p = pp(
        "#X obj 0 0 loadbang;\n#X obj 0 0 s a\"1;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    assert!(names(&p).is_empty());
}

/// A static-eligible patch with a host receiver goes to the queue (the receive is a host entry, not inert); a patch the queue does
/// not take keeps its static lowering and its warning, whose text does not claim that host input is unimplemented.
#[test]
fn queue_when_it_takes_the_patch_else_the_inert_lowering() {
    let build = |t: &str| ControlPlan::build(&desugar_gui(&pp(t)));
    let ok = build("#X obj 0 0 loadbang;\n#X obj 0 0 print a;\n#X obj 0 0 r foo;\n#X obj 0 0 print f;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n")
        .unwrap()
        .unwrap();
    assert!(ok.queue.is_some() && ok.warnings.is_empty());
    // a `;` remote send on the queue path is not lowered: the queue refuses, the static path lowers
    let fb = build(
        "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\; bar 2;\n#X obj 0 0 print a;\n#X obj 0 0 r foo;\n#X obj 0 0 print f;\n\
         #X obj 0 0 r bar;\n#X obj 0 0 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n",
    )
    .unwrap()
    .unwrap();
    assert!(fb.queue.is_none());
    assert_eq!(fb.warnings.len(), 1, "{:?}", fb.warnings);
    assert!(
        fb.warnings[0].contains("receive `foo` has no in-patch sender")
            && fb.warnings[0].contains("not lowered as a host receiver"),
        "{:?}",
        fb.warnings
    );
    // an unconnected receive is no host receiver: the static path's inert lowering and warning, as before
    let un = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 print a;\n#X obj 0 0 r foo;\n#X connect 0 0 1 0;\n",
    )
    .unwrap()
    .unwrap();
    assert!(un.queue.is_none());
}

/// A refusal after a host receiver was tried names the queue's own cause after the old text (never replaces it).
#[test]
fn a_refusal_keeps_its_text_and_gains_the_queue_cause() {
    // `delwrite~`-free: a `del` chain the queue cannot bound next to a host receiver and a `realtime` (refused by both paths)
    let e = ControlPlan::build(&desugar_gui(&pp(
        "#X obj 0 0 loadbang;\n#X obj 0 0 r nobody;\n#X obj 0 0 print p;\n#X obj 0 0 realtime;\n\
         #X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 2 0;\n",
    )))
    .unwrap_err();
    assert!(
        e.text().contains("`r` (node 1): runtime / host input"),
        "{}",
        e
    );
    assert!(e.text().contains(QUEUE_REFUSES_IT), "{}", e);
}
