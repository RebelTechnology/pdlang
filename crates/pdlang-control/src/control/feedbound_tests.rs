//! The finite-feed bound ([`super::feed_total_bound`]): a flushed `pipe` or a stopped `makenote` fed from `del`
//! bodies that each run a fixed number of times holds at most the messages ever scheduled on it, in the pd modes.
//! The patches are the `tests/cases/pfdel.mk` rows' (`tests/patches/pfdel`); hvcc mode keeps its 8-slot proof,
//! which refuses them.
use super::super::*;
use super::feed_total_bound;
use crate::pdparse::{parse_patch, CompatMode};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/patches/pfdel");

fn text(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{}.pd", DIR, name)).expect("patch file")
}

fn build(pd: &str, compat: CompatMode) -> Result<Option<QueuePlan>, String> {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p).map(|c| c.and_then(|c| c.queue))
}

fn queue(pd: &str, compat: CompatMode) -> QueuePlan {
    build(pd, compat)
        .expect("lowers")
        .expect("a run-time queue plan")
}

/// The delay of box `origin` in the queue plan of `pd`, in libpd and pdlang mode (the same bound in both).
fn delay_of(pd: &str, origin: usize) -> QDelay {
    let mut out = None;
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(pd, m);
        let d = q
            .delays
            .iter()
            .find(|d| d.origin == origin)
            .expect("the box's delay")
            .clone();
        if let Some(o) = &out {
            assert_eq!(&d, o, "{:?}", m);
        }
        out = Some(d);
    }
    out.expect("a delay")
}

/// The `print` lines with label `label` the plan's reference machine sends in the first `ms` milliseconds at 48 kHz:
/// (ms, value).
fn prints(q: &QueuePlan, label: &str, ms: u64) -> Vec<(f64, String)> {
    q.run(48000.0, ms * 48)
        .into_iter()
        .filter(|(_, l, _)| l == label)
        .map(|(ts, _, v)| {
            let v: Vec<String> = v
                .iter()
                .map(|a| match a {
                    TVal::Bang => "bang".to_string(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            (ts as f64 / 48.0, v.join(" "))
        })
        .collect()
}

/// `pfd_four`: 1 at load and 2, 3, 4 from three `del`s into a `pipe 100`, flushed from a fourth `del` that then
/// schedules 5 and 6: six messages are ever scheduled, so the pipe's bound is 6 (Pd holds at most 4), newest first.
/// Pd prints 4 3 2 1 at 45 ms, then 5 and 6 at 145 ms.
#[test]
fn feedbound_pipe_fed_by_dels() {
    let pd = text("pfd_four");
    let d = delay_of(&pd, 10);
    assert!(d.flushed && d.newest_first, "{:?}", d);
    assert_eq!((d.bound, d.slots), (6, 8), "{:?}", d);
    let got = prints(&queue(&pd, CompatMode::Libpd), "pf", 200);
    let at = |ms: f64, v: &str| (ms, v.to_string());
    assert_eq!(
        got,
        vec![
            at(45.0, "4"),
            at(45.0, "3"),
            at(45.0, "2"),
            at(45.0, "1"),
            at(145.0, "5"),
            at(145.0, "6"),
        ]
    );
    let e = build(&pd, CompatMode::Hvcc).expect_err("hvcc mode refuses");
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
}

/// `pfd_mkmany`: a `makenote 64 500` fed 60 at load and 61 .. 64, 70, 72 from six `del`s, stopped from a seventh:
/// seven note-offs are ever scheduled, so its bound is 7, newest first.
#[test]
fn feedbound_makenote_fed_by_dels() {
    let d = delay_of(&text("pfd_mkmany"), 12);
    assert!(d.flushed && d.newest_first, "{:?}", d);
    assert_eq!((d.bound, d.slots), (7, 8), "{:?}", d);
}

/// `pfd_rearm`: a `del 30` started at load and re-armed from another `del` runs twice, so the pipe it feeds once
/// per run is fed 5 messages in all; the flush runs while the re-armed `del` is pending.
#[test]
fn feedbound_rearmed_del() {
    let pd = text("pfd_rearm");
    let d = delay_of(&pd, 11);
    assert!(d.flushed && d.newest_first, "{:?}", d);
    assert_eq!(d.bound, 5, "{:?}", d);
    let got = prints(&queue(&pd, CompatMode::Libpd), "pf", 200);
    let want: Vec<(f64, String)> = [(45.0, "3"), (45.0, "2"), (45.0, "1"), (150.0, "7")]
        .iter()
        .map(|(t, v)| (*t, v.to_string()))
        .collect();
    assert_eq!(got, want);
}

/// A `del` that re-arms itself runs any number of times, so a flushed pipe it feeds has no finite feed: still
/// refused, as is one fed more than 8 messages (a flush walk covers 8).
#[test]
fn feedbound_unbounded_feed_refused() {
    let selfloop = text("pfd_rearm").replace(
        "#X connect 0 0 1 0;\n",
        "#X connect 0 0 1 0;\n#X connect 9 0 9 0;\n",
    );
    let e = build(&selfloop, CompatMode::Libpd).expect_err("refused");
    assert!(e.contains("cannot prove a bound"), "{}", e);
    // The flushing `del` also sends 4, 5 and 6 straight into their messages: nine messages in all.
    let nine = text("pfd_four").replace(
        "#X connect 15 0 10 0;\n",
        "#X connect 15 0 10 0;\n#X connect 11 0 9 0;\n#X connect 11 0 14 0;\n#X connect 11 0 15 0;\n",
    );
    let e = build(&nine, CompatMode::Libpd).expect_err("refused");
    assert!(e.contains("cannot prove a bound"), "{}", e);
}

fn sched(delay: u32, target: u32) -> QStmt {
    QStmt::Sched {
        delay,
        target,
        pay: vec![],
    }
}

fn target(delay: Option<u32>, body: Vec<QStmt>) -> QTarget {
    QTarget {
        delay,
        body,
        ..Default::default()
    }
}

/// The count itself: runs multiply along a chain, an `if` takes its larger arm, and a cycle, a loop or a host
/// target makes the feed unbounded.
#[test]
fn feedbound_counts() {
    // Target 0 schedules delay 1 (target 2) twice; each run of target 2 schedules delay 0 (target 1) three times,
    // or once on the other arm.
    let t2 = vec![QStmt::If(
        QCond::NonZero(QV::L(0)),
        vec![sched(0, 1), sched(0, 1), sched(0, 1)],
        vec![sched(0, 1)],
    )];
    let mut ts = vec![
        target(None, vec![sched(1, 2), sched(1, 2)]),
        target(Some(0), vec![]),
        target(Some(1), t2.clone()),
    ];
    assert_eq!(feed_total_bound(&ts, 1), Some(2));
    assert_eq!(feed_total_bound(&ts, 0), Some(6));
    // Target 1 re-arms delay 1: a cycle through 1 and 2.
    ts[1].body = vec![sched(1, 2)];
    assert_eq!(feed_total_bound(&ts, 0), None);
    ts[1].body = vec![];
    // A schedule inside a loop body runs a run-time number of times.
    ts[2].body = vec![QStmt::Loop {
        carried: vec![],
        body: vec![sched(0, 1)],
    }];
    assert_eq!(feed_total_bound(&ts, 0), None);
    // A host target runs whenever the host sends.
    ts[2].body = t2;
    ts.push(QTarget {
        host: Some(7),
        ..target(None, vec![sched(1, 2)])
    });
    assert_eq!(feed_total_bound(&ts, 0), None);
    assert_eq!(feed_total_bound(&ts[..3], 0), Some(6));
}
