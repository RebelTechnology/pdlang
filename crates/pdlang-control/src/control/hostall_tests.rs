//! A connected plain `r NAME` that HAS an in-patch sender is a host
//! receiver on the run-time queue too. Probes with hvcc's own traces:
//! `crates/pdlang-codegen/testdata/hostall/probes/` (their rows are the `hvfpar-h94*-hvcc` rows of `tests/cases/hvfpar.mk`).

use super::hvcc_test::parse_patch_file;
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

fn build(text: &str) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(&pp(text)))
}

/// The probe j93e: `loadbang -> 4 -> s hostM`, `r hostM -> print P`.
const J93E: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 4;\n#X obj 0 0 s hostM;\n#X obj 0 0 r hostM;\n#X obj 0 0 print P;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";

/// The host messages `name` takes (a bang and 1..=HOST_MAX_FLOATS floats is 5), each an arm of its one host target.
fn host_targets(q: &QueuePlan, name: &str) -> usize {
    q.targets
        .iter()
        .filter(|t| t.host == Some(hv_hash_str(name)))
        .map(|t| (0..=HOST_MAX_FLOATS).filter(|n| t.host_takes(*n)).count())
        .sum()
}

/// j93e: the patch takes the run-time queue (it was a static schedule with no host entry), `hostM` takes the five host messages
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
    assert!(q.plain_host.is_empty() && q.no_host_input.is_empty());
    // the sent receive is a host receiver, so it has the descriptor's type-4 entry
    assert_eq!(
        q.params
            .iter()
            .map(|x| (x.name.as_str(), x.ptype))
            .collect::<Vec<_>>(),
        vec![("hostM", 4)]
    );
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
            (NodeId::new(2), "a".to_string(), true),
            (NodeId::new(4), "b".to_string(), false),
            (NodeId::new(7), "c".to_string(), false),
            (NodeId::new(10), "d".to_string(), true)
        ]
    );
    // a `list store` makes "no sender" unproven for the unsent names; a name that HAS a sender needs no proof
    let p = pp("#X obj 0 0 list store;\n#X obj 0 0 loadbang;\n#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n\
                #X obj 0 0 r b;\n#X obj 0 0 print;\n\
                #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n");
    assert_eq!(
        plain_host_recvs_all(&p),
        vec![(NodeId::new(3), "a".to_string(), true)]
    );
}

/// hvcc rejects a connection into the right inlet of `s` (HA05): such a patch has no host receivers, the queue never takes it
/// first, and it keeps the static path's refusal.
#[test]
fn a_send_with_a_connected_right_inlet_stays_refused() {
    let t = "#X obj 0 0 loadbang;\n#X obj 0 0 s a;\n#X obj 0 0 r a;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n";
    assert!(plain_host_recvs_all(&pp(t)).is_empty());
    let e = build(t).unwrap_err();
    assert!(e.text().contains("right inlet of a control send"), "{}", e);
}

/// `[r pin] -> [metro 100] -> [symbol foo( -> [t b s]` into a nameless `[s]` (right outlet its name, left a bang),
/// `[r foo] -> [print bus]`, `[loadbang] -> [1( -> [s pin]`, and `[r q] -> [print q]`, whose `[s q]` only a message
/// box nothing triggers feeds.
const NAMELESS_S: &str = "#X obj 0 0 r pin;\n#X obj 0 0 metro 100;\n#X msg 0 0 symbol foo;\n#X obj 0 0 t b s;\n\
     #X obj 0 0 s;\n#X obj 0 0 r foo;\n#X obj 0 0 print bus;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s pin;\n\
     #X msg 0 0 2;\n#X obj 0 0 s q;\n#X obj 0 0 r q;\n#X obj 0 0 print q;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 4 1;\n\
     #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 10 0 11 0;\n#X connect 12 0 13 0;\n";

/// In libpd and pdlang mode a nameless `[s]` leaves "no sender" unproven, so `[r foo]`, which only it can reach, is no
/// host receiver; the receives WITH an in-patch sender (`pin`, `q`) still are, under every receive rule that exposes
/// them, and the queue gives each a host target. hvcc mode rejects the wire into the `s`'s right inlet (HA05): no host
/// receivers there, so the queue refuses the patch's receives as runtime input.
#[test]
fn a_nameless_send_keeps_the_sent_receives_host_receivers_in_the_pd_modes() {
    let sent = vec![
        (NodeId::new(0), "pin".to_string(), true),
        (NodeId::new(12), "q".to_string(), true),
    ];
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = pp(NAMELESS_S);
        p.compat = mode;
        for rule in [None, Some(vec!["pin".to_string(), "q".to_string()])] {
            let all = super::with_host_receives(rule.clone(), || plain_host_recvs_all(&p));
            assert_eq!(all, sent, "{:?} {:?}", mode, rule);
        }
        let only_pin =
            super::with_host_receives(Some(vec!["pin".to_string()]), || plain_host_recvs_all(&p));
        assert_eq!(only_pin, sent[..1], "{:?}", mode);
        let plan = ControlPlan::build(&desugar_gui(&p))
            .unwrap()
            .expect("a plan");
        let q = plan.queue.expect("a queue plan");
        assert!(
            host_targets(&q, "pin") > 0 && host_targets(&q, "q") > 0,
            "{:?}",
            mode
        );
        assert_eq!(host_targets(&q, "foo"), 0, "{:?}", mode);
    }
    let mut p = pp(NAMELESS_S);
    p.compat = CompatMode::Hvcc;
    assert!(plain_host_recvs_all(&p).is_empty());
    let e = ControlPlan::build(&desugar_gui(&p)).unwrap_err();
    assert!(
        e.text()
            .contains("host / runtime input is outside the run-time control queue"),
        "{}",
        e
    );
}

/// A `;` remote send is not lowered on the queue, so a receive whose sender is a `;` part stays on the static schedule: no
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
    assert_eq!((*i, name.as_str()), (NodeId::new(3), "hostN"));
    assert!(
        cause
            .text()
            .contains("a `;` remote send on the run-time control queue path is not lowered"),
        "{}",
        cause
    );
    // the static plan is unchanged: both prints in its schedule, no never-fires warning (the receive HAS a sender)
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
}

/// A patch with `unsent` receives nothing sends to (`u0..`, each a host receiver, five target slots) and `sent` sender / receiver pairs
/// (`names[k]`: `loadbang -> msg 1 -> s NAME`, `r NAME -> print NAME`), in this node order: 0 loadbang, 1 msg, then per unsent
/// name `r uK`, `print uK`, then per pair `s`, `r`, `print`.
fn pairs_patch(unsent: usize, names: &[String]) -> String {
    filled_pairs_patch(0, unsent, names)
}

/// [`pairs_patch`] with `dels` more `del` boxes after its nodes, each a dispatch target, that the loadbang starts and that
/// bang one `print D`: they fill the queue's targets more cheaply than host receivers (a plan of 200 of those takes minutes).
fn filled_pairs_patch(dels: usize, unsent: usize, names: &[String]) -> String {
    let mut t = String::from("#X obj 0 0 loadbang;\n#X msg 0 0 1;\n");
    let mut c = String::from("#X connect 0 0 1 0;\n");
    for k in 0..unsent {
        t.push_str(&format!("#X obj 0 0 r u{k};\n#X obj 0 0 print u{k};\n"));
        c.push_str(&format!("#X connect {} 0 {} 0;\n", 2 + 2 * k, 3 + 2 * k));
    }
    let base = 2 + 2 * unsent;
    for (k, nm) in names.iter().enumerate() {
        t.push_str(&format!(
            "#X obj 0 0 s {nm};\n#X obj 0 0 r {nm};\n#X obj 0 0 print {nm};\n"
        ));
        c.push_str(&format!(
            "#X connect 1 0 {} 0;\n#X connect {} 0 {} 0;\n",
            base + 3 * k,
            base + 3 * k + 1,
            base + 3 * k + 2
        ));
    }
    let print = base + 3 * names.len();
    if dels > 0 {
        t.push_str("#X obj 0 0 print D;\n");
    }
    for k in 0..dels {
        t.push_str(&format!("#X obj 0 0 del {};\n", 10 + k));
        c.push_str(&format!(
            "#X connect 0 0 {} 0;\n#X connect {} 0 {print} 0;\n",
            print + 1 + k,
            print + 1 + k
        ));
    }
    t.push_str(&c);
    t
}

fn plain_names(n: usize) -> Vec<String> {
    (0..n).map(|k| format!("n{k}")).collect()
}

/// At most SENT_HOST_GLOBAL_MAX global and SENT_HOST_LOCAL_MAX `$0`-derived (a leading digit: hvcc's "1002-x") receives that have
/// an in-patch sender are made host receivers per patch (each costs five target slots and the receive's whole body per message count, ~700 B:
/// FascinationMachine V grows by 29 % on ARM with its 18 internal buses); the rest are named with the cause, and the unsent
/// receives are unaffected. Each group is admitted in file order.
#[test]
fn only_so_many_sent_receives_are_host_receivers() {
    let mut names = plain_names(10);
    // three `$0`-style names FIRST in file order: the first two are admitted, the third is not
    for (k, nm) in ["1002-x", "1003-x", "1004-x"].iter().enumerate() {
        names.insert(k, nm.to_string());
    }
    let p = build(&pairs_patch(1, &names)).unwrap().unwrap();
    let q = p.queue.expect("the queue takes the patch");
    assert_eq!(host_targets(&q, "u0"), 5);
    for k in 0..SENT_HOST_GLOBAL_MAX {
        assert_eq!(host_targets(&q, &format!("n{k}")), 5, "n{k}");
    }
    assert_eq!(host_targets(&q, "1002-x"), 5);
    assert_eq!(host_targets(&q, "1003-x"), 5);
    assert_eq!(host_targets(&q, "n8"), 0);
    assert_eq!(host_targets(&q, "1004-x"), 0);
    let left: Vec<(&str, &str)> = q
        .no_host_input
        .iter()
        .map(|x| (x.1.as_str(), x.2.text()))
        .collect();
    assert_eq!(
        left,
        [
            ("1004-x", SENT_HOST_LOCAL_CAUSE),
            ("n8", SENT_HOST_GLOBAL_CAUSE),
            ("n9", SENT_HOST_GLOBAL_CAUSE)
        ]
    );
    // within the limits nothing is left out
    let mut names = plain_names(SENT_HOST_GLOBAL_MAX);
    names.push("1002-x".to_string());
    names.push("1003-x".to_string());
    let p = build(&pairs_patch(1, &names)).unwrap().unwrap();
    assert!(p.queue.unwrap().no_host_input.is_empty());
}

/// The caps are `--host-receive-all`'s: names the user exposed by name (`--host-receive=NAME`) are all admitted, past both
/// caps, with nothing left out (docs/DESIGN-host-abi.md section 7).
#[test]
fn sent_receives_exposed_by_name_are_not_capped() {
    let mut names = plain_names(10);
    for (k, nm) in ["1002-x", "1003-x", "1004-x"].iter().enumerate() {
        names.insert(k, nm.to_string());
    }
    let mut exposed = names.clone();
    exposed.push("u0".to_string());
    let p = super::with_host_receives(Some(exposed), || build(&pairs_patch(1, &names)))
        .unwrap()
        .unwrap();
    let q = p.queue.expect("the queue takes the patch");
    for nm in &names {
        assert_eq!(host_targets(&q, nm), 5, "{nm}");
    }
    assert!(q.no_host_input.is_empty(), "{:?}", q.no_host_input);
}

/// A patch the queue could take only WITHOUT its sent receives (a queue bound: at most MAX_QUEUE_TARGETS targets; the
/// loadbang's, one unsent name's five and one per `del` leave one free, and each sent name would add five) is built
/// without them: such a patch is not refused, and the receives left out are named with the cause.
#[test]
fn a_queue_bound_leaves_the_sent_names_out_not_the_patch() {
    let per_name = HOST_MAX_FLOATS as usize + 1;
    let dels = MAX_QUEUE_TARGETS - 2 - per_name;
    let p = build(&filled_pairs_patch(dels, 1, &plain_names(3)))
        .unwrap()
        .unwrap();
    let q = p.queue.expect("the queue takes the patch");
    assert_eq!(host_targets(&q, "u0"), 5);
    assert_eq!(host_targets(&q, "n0"), 0);
    let left: Vec<&str> = q.no_host_input.iter().map(|x| x.1.as_str()).collect();
    assert_eq!(left, ["n0", "n1", "n2"]);
    assert!(
        q.no_host_input
            .iter()
            .all(|(_, _, why)| why.text().contains("run-time control queue")
                && why.text() != SENT_HOST_GLOBAL_CAUSE),
        "{:?}",
        q.no_host_input[0]
    );
}
