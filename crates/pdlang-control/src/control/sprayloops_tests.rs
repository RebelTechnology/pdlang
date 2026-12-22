//! The pd-mode capped delay pool (`delay-pool-cap`, docs/DESIGN-compat.md "Static capacities"): in libpd / pdlang
//! mode a delay whose pending count no rule bounds by [`PD_DELAY_SLOTS_MAX`] (no bound, or one above it) gets a pool
//! of that many slots; a schedule into a full pool is dropped and the box's first drop posts
//! `<class>: pending capacity 256 full: message dropped`. hvcc mode keeps its 8-slot refusal byte for byte, and a
//! flushed delay keeps the pd refusal. The drop differs from Pd (which keeps any number) by design, so it is pinned
//! here and not by a libpd probe. `--max-pending-messages=<n>` ([`with_max_pending_messages`]) moves the cap: the
//! last tests pin 4, 64 and 256.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The run-time queue's plan (`build_queue`, what `dev queue-diag` reports): a host-fed or `env~`-fed patch with no
/// timing class takes the queue only beside a signal graph, which the control-only parse here does not build.
fn build(pd: &str, compat: CompatMode) -> Result<QueuePlan, Diag> {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    build_queue(&p)
}

fn count(tr: &[(u32, String, Vec<TVal>)], label: &str) -> usize {
    tr.iter().filter(|(_, l, _)| l == label).count()
}

/// loadbang -> metro `period` -> pipe `delay` -> print p.
fn metro_pipe(period: &str, delay: &str) -> String {
    format!(
        "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro {period};\n\
         #X obj 10 70 pipe {delay};\n#X obj 10 100 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    )
}

/// A host-fed pipe (`r x` -> pipe 500 -> print p): the host may send any number of messages, so no rule bounds it.
const HOST_PIPE: &str = "#N canvas 0 0 300 300 10;\n#X obj 10 10 r x;\n#X obj 10 40 pipe 500;\n\
                         #X obj 10 70 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// sprayloops' shape: `env~` (every 1024 samples) -> `t b` -> pipe 1000 (node 3) and pipe 700 (node 4).
const ENV_PIPES: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#X obj 10 40 env~;\n\
                         #X obj 10 70 t b;\n#X obj 10 100 pipe 1000;\n#X obj 90 100 pipe 700;\n\
                         #X obj 10 130 print a;\n#X obj 90 130 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                         #X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 6 0;\n";

/// An unbounded pipe (metro 1 -> pipe 100, node 2) that a host-fed `flush` (`r fl`) also reaches.
const FLUSHED_PIPE: &str = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1;\n\
                            #X obj 10 70 pipe 100;\n#X obj 10 100 print p;\n#X obj 120 10 r fl;\n\
                            #X msg 120 40 flush;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                            #X connect 4 0 5 0;\n#X connect 5 0 2 0;\n";

/// The warnings as the lines the `render-emit-*` commands print.
fn lines(w: &[Warning]) -> Vec<String> {
    w.iter().map(Warning::line).collect()
}

/// The warning of a `pipe` capped at the default pool cap (256).
fn warning(node: usize) -> String {
    format!(
        "pdlang: warning: control: `pipe` (node {}): no rule bounds its pending messages, so it keeps at most 256 \
         (a schedule into a full pool is dropped and posts `pipe: pending capacity 256 full: message dropped` once)",
        node
    )
}

/// The hvcc-mode warning of a `pipe` given hvcc's 8-slot pool.
fn hvcc_warning(node: usize) -> String {
    format!(
        "pdlang: warning: control: `pipe` (node {}): no rule bounds its pending messages by 8, so it keeps at most 8 \
         as hvcc's `__delay` does (a schedule into a full pool is dropped silently; hvcc built with asserts aborts \
         there instead)",
        node
    )
}

/// The first drop's post of a `pipe` capped at the default pool cap (256).
fn post() -> Vec<TVal> {
    [
        "pipe:", "pending", "capacity", "256", "full:", "message", "dropped",
    ]
    .iter()
    .map(|s| TVal::S(s.to_string()))
    .collect()
}

/// An unbounded pipe (1001 pending behind a 1 ms metro, a host-fed one, two env~-fed ones) is capped at 256 in pd
/// modes, each with its warning; hvcc mode gives the same pipes hvcc's 8-slot pool, silent at run time.
#[test]
fn unbounded_pipes_are_capped_in_pd_modes() {
    let cases: [(String, Vec<usize>); 3] = [
        (metro_pipe("1", "1000"), vec![2]),
        (HOST_PIPE.to_string(), vec![1]),
        (ENV_PIPES.to_string(), vec![3, 4]),
    ];
    for (pd, nodes) in &cases {
        let q = build(pd, CompatMode::Hvcc).unwrap_or_else(|e| panic!("hvcc caps: {}", e));
        let silent: Vec<usize> = q
            .delays
            .iter()
            .filter(|d| d.silent_cap.is_some())
            .map(|d| d.origin.untyped())
            .collect();
        assert_eq!(&silent, nodes);
        assert!(q.delays.iter().all(|d| d.capped.is_none() && d.slots == 8));
        let want: Vec<String> = nodes.iter().map(|n| hvcc_warning(*n)).collect();
        assert_eq!(lines(&q.capped_warnings()), want);
        for mode in PD_MODES {
            let q = build(pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
            let capped: Vec<usize> = q
                .delays
                .iter()
                .filter(|d| d.capped.is_some())
                .map(|d| d.origin.untyped())
                .collect();
            assert_eq!(&capped, nodes, "{:?}", mode);
            for d in q.delays.iter().filter(|d| d.capped.is_some()) {
                assert_eq!(d.bound, PD_DELAY_SLOTS_MAX, "{:?}", mode);
                assert_eq!(d.slots, PD_DELAY_SLOTS_MAX, "{:?}", mode);
                let (cell, class) = d.capped.as_ref().expect("capped");
                assert_eq!(class, "pipe");
                assert_eq!(q.cells[*cell as usize], 0.0, "posted starts at 0");
            }
            let want: Vec<String> = nodes.iter().map(|n| warning(*n)).collect();
            assert_eq!(lines(&q.capped_warnings()), want, "{:?}", mode);
        }
    }
}

/// A pipe a rule bounds keeps its proven pool beside a capped one (metro 10 -> pipe 95 holds 10).
#[test]
fn a_provable_pipe_beside_a_capped_one_keeps_its_bound() {
    let pd = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
              #X obj 10 70 pipe 95;\n#X obj 10 100 print p;\n#X obj 120 10 r x;\n#X obj 120 40 pipe 50;\n\
              #X obj 120 70 print q;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
              #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for mode in PD_MODES {
        let q = build(pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let p95 = q
            .delays
            .iter()
            .find(|d| d.init_ms == 95.0)
            .expect("pipe 95");
        assert!(p95.capped.is_none(), "{:?}", mode);
        assert!(
            p95.bound >= 10 && p95.bound < PD_DELAY_SLOTS_MAX,
            "{:?}: {}",
            mode,
            p95.bound
        );
        let p50 = q
            .delays
            .iter()
            .find(|d| d.init_ms == 50.0)
            .expect("pipe 50");
        assert!(p50.capped.is_some(), "{:?}", mode);
        assert_eq!(lines(&q.capped_warnings()), vec![warning(5)], "{:?}", mode);
        assert_eq!(q.capped_warnings()[0].name, "delay-pool-cap");
        assert_eq!(q.capped_warnings()[0].node, Some(NodeId::new(5)));
    }
}

/// The over-cap drop: 1001 messages would be pending in a pipe 1000 behind a metro 1; the pool keeps 256, every
/// later tick inside a full window is dropped, and only the first drop posts. Pd prints one `p` per tick (no drop):
/// the queue prints one per kept message.
#[test]
fn a_full_pool_drops_and_posts_once() {
    let pd = metro_pipe("1", "1000");
    for mode in PD_MODES {
        let q = build(&pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(q.max_in_use(48000.0, 2 * 48000) <= q.capacity, "{:?}", mode);
        let tr = q.run(48000.0, 2 * 48000);
        let errs: Vec<&(u32, String, Vec<TVal>)> =
            tr.iter().filter(|(_, l, _)| l == "error").collect();
        assert_eq!(errs.len(), 1, "{:?}: {:?}", mode, errs);
        assert_eq!(errs[0].2, post(), "{:?}", mode);
        // the first drop is the 257th tick, at 256 ms (the pool fills with the ticks at 0..=255 ms)
        assert_eq!(errs[0].0, 256 * 48, "{:?}", mode);
        // Pd's 2000 ticks of two seconds come out from 1000 ms on (1000 of them): the queue keeps 256 of every 1001
        let got = count(&tr, "p");
        assert!(got > 0 && got < 1000, "{:?}: {}", mode, got);
        // a print stamp never repeats a dropped tick's
        let mut last = 0u32;
        for (t, l, _) in tr.iter().filter(|(_, l, _)| l == "p") {
            assert!(*t >= last, "{:?}: {} {}", mode, l, t);
            last = *t;
        }
    }
}

/// Under the cap nothing is dropped and nothing posts: a host-fed pipe with no host message, and a 1 ms metro into
/// a pipe 50 or a pipe 100 (51 or 101 pending, proven within the default cap of 256, no cap; the pipe 100 overflowed
/// a cap of 64).
#[test]
fn under_the_cap_nothing_posts() {
    for mode in PD_MODES {
        for delay in ["50", "100"] {
            let q = build(&metro_pipe("1", delay), mode)
                .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
            assert!(q.delays.iter().all(|d| d.capped.is_none()), "{:?}", mode);
            let tr = q.run(48000.0, 48000);
            assert_eq!(count(&tr, "error"), 0, "{:?}", mode);
        }
        let q = build(HOST_PIPE, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let tr = q.run(48000.0, 48000);
        assert_eq!(count(&tr, "error"), 0, "{:?}", mode);
    }
}

/// A flushed delay is never capped (a flush dispatches every pending message): an unbounded flushed pipe keeps
/// the pd refusal texts, and hvcc mode keeps hvcc's.
#[test]
fn a_flushed_unbounded_pipe_keeps_its_refusal() {
    let pd = FLUSHED_PIPE;
    let e = build(pd, CompatMode::Hvcc).expect_err("hvcc refuses");
    assert!(e.text().contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    for mode in PD_MODES {
        let e = build(pd, mode).expect_err("pd modes refuse");
        assert!(
            e.text().contains(QUEUE_PD_SLOTS_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// hvcc mode's text of the refusal a flushed unbounded delay keeps (the cap takes every other), pinned byte for byte.
#[test]
fn hvcc_slots_text_is_unchanged() {
    let e = build(FLUSHED_PIPE, CompatMode::Hvcc).expect_err("hvcc refuses");
    assert_eq!(
        e.text(),
        "control: `pipe` (node 2): the run-time control queue cannot prove at most 8 pending messages on this delay \
         (hvcc's delay holds 8 pending messages; a 9th stops hvcc's run)"
    );
    // and the pd text, for the shapes that keep it (a flushed delay): it names the pool cap in force
    let pd_text = |cap: u32| {
        format!(
            "the run-time control queue cannot prove a bound of at most {} pending messages on this delay (Pd's \
             `pipe` / `delay` keep any number; the queue gives each delay a fixed pool sized to a proven bound)",
            cap
        )
    };
    assert_eq!(queue_pd_slots_refusal(), pd_text(256));
    with_max_pending_messages(64, || assert_eq!(queue_pd_slots_refusal(), pd_text(64)));
    assert!(pd_text(4096).ends_with(QUEUE_PD_SLOTS_REFUSAL));
}

/// The cap is the last resort: a receive with an in-patch sender (`s x` at load) into a pipe is a host receiver only
/// if the plan with it builds; with it the pipe is unbounded, without it the pipe holds one message. The plan keeps the
/// receive out (as before the cap, `no_host_input` with the pipe's refusal as the cause) and caps nothing.
#[test]
fn a_plan_without_host_receivers_wins_over_a_capped_pool() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 5;\n#X obj 10 70 s x;\n\
              #X obj 120 10 r x;\n#X obj 120 40 pipe 500;\n#X obj 120 70 print p;\n#X connect 0 0 1 0;\n\
              #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for mode in PD_MODES {
        let q = build(pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(q.delays.iter().all(|d| d.capped.is_none()), "{:?}", mode);
        assert!(q.capped_warnings().is_empty(), "{:?}", mode);
        assert_eq!(q.no_host_input.len(), 1, "{:?}", mode);
        assert_eq!(q.no_host_input[0].1, "x", "{:?}", mode);
        assert!(
            q.no_host_input[0].2.text().contains(QUEUE_PD_SLOTS_REFUSAL),
            "{:?}",
            mode
        );
    }
}

/// [`build`] with the pool cap `cap` (`--max-pending-messages`).
fn build_cap(pd: &str, compat: CompatMode, cap: u32) -> QueuePlan {
    with_max_pending_messages(cap, || build(pd, compat))
        .unwrap_or_else(|e| panic!("{:?} cap {}: {}", compat, cap, e))
}

/// The pipe's delay of a [`metro_pipe`] plan (node 2; the metro's own delay comes first).
fn pipe_of(q: &QueuePlan) -> &QDelay {
    q.delays
        .iter()
        .find(|d| d.origin == NodeId::new(2))
        .expect("the pipe")
}

/// The pool cap is a per-build setting: outside a `with_max_pending_messages` scope it is the default, and a scope
/// restores it.
#[test]
fn the_pool_cap_is_scoped() {
    assert_eq!(pd_delay_slots_max(), PD_DELAY_SLOTS_MAX);
    assert_eq!(pend_walk_cap_pd(), pipebound::PEND_WALK_CAP_PD);
    with_max_pending_messages(256, || assert_eq!(pend_walk_cap_pd(), 4096));
    with_max_pending_messages(7, || assert_eq!(pd_delay_slots_max(), 7));
    with_max_pending_messages(4096, || assert_eq!(pend_walk_cap_pd(), 65536));
    assert_eq!(pd_delay_slots_max(), PD_DELAY_SLOTS_MAX);
}

/// `--max-pending-messages=4`: a metro 1 -> pipe 50 (51 pending, proven at the default cap) is capped at 4 slots,
/// below hvcc's 8: the 5th tick (4 ms) is dropped and posts once, and the first 99 ms print the 4 kept messages
/// (sent at 0..=3 ms, out at 50..=53 ms). Its warning and post name 4.
#[test]
fn a_cap_of_4_keeps_4_and_drops_the_5th() {
    let pd = metro_pipe("1", "50");
    for mode in PD_MODES {
        let q = build_cap(&pd, mode, 4);
        let d = pipe_of(&q);
        assert!(d.capped.is_some(), "{:?}", mode);
        assert_eq!((d.bound, d.slots), (4, 4), "{:?}", mode);
        assert_eq!(
            lines(&q.capped_warnings()),
            vec![warning(2).replace("256", "4")],
            "{:?}",
            mode
        );
        let tr = q.run(48000.0, 99 * 48);
        let errs: Vec<&(u32, String, Vec<TVal>)> =
            tr.iter().filter(|(_, l, _)| l == "error").collect();
        assert_eq!(errs.len(), 1, "{:?}: {:?}", mode, errs);
        assert_eq!(errs[0].0, 4 * 48, "{:?}", mode);
        let want: Vec<TVal> = post()
            .into_iter()
            .map(|a| match a {
                TVal::S(s) if s == "256" => TVal::S("4".to_string()),
                a => a,
            })
            .collect();
        assert_eq!(errs[0].2, want, "{:?}", mode);
        assert_eq!(count(&tr, "p"), 4, "{:?}", mode);
        // the default cap proves the same patch: no cap, nothing dropped
        let q = build_cap(&pd, mode, PD_DELAY_SLOTS_MAX);
        assert!(pipe_of(&q).capped.is_none(), "{:?}", mode);
    }
}

/// `--max-pending-messages=256` (the default): a metro 1 -> pipe 1000 (1001 pending) keeps a pool of 256 (a cap of
/// 64 keeps 64), and a metro 1 -> pipe 100 that overflows a cap of 64 is proven under 256 and drops nothing.
#[test]
fn a_cap_of_256_keeps_256() {
    assert_eq!(PD_DELAY_SLOTS_MAX, 256);
    for mode in PD_MODES {
        let pd = metro_pipe("1", "1000");
        let q = build_cap(&pd, mode, 64);
        let d = pipe_of(&q);
        assert_eq!((d.capped.is_some(), d.slots), (true, 64), "{:?}", mode);
        let q = build_cap(&pd, mode, 256);
        let d = pipe_of(&q);
        assert!(d.capped.is_some(), "{:?}", mode);
        assert_eq!((d.bound, d.slots), (256, 256), "{:?}", mode);
        let tr = q.run(48000.0, 1300 * 48);
        assert_eq!(count(&tr, "error"), 1, "{:?}", mode);
        assert_eq!(count(&tr, "p"), 256, "{:?}", mode);
        let pd = metro_pipe("1", "100");
        let q = build_cap(&pd, mode, 64);
        let d = pipe_of(&q);
        assert_eq!((d.capped.is_some(), d.slots), (true, 64), "{:?}", mode);
        let q = build_cap(&pd, mode, 256);
        let d = pipe_of(&q);
        assert!(d.capped.is_none(), "{:?}", mode);
        assert!(d.bound > 64 && d.bound <= 256, "{:?}: {}", mode, d.bound);
        assert_eq!(d.slots, d.bound, "{:?}", mode);
        assert_eq!(count(&q.run(48000.0, 48000), "error"), 0, "{:?}", mode);
    }
}

/// A bound a rule proves below the cap sizes its pool as at the default cap, whatever the cap: metro 10 -> pipe 95,
/// metro 1 -> pipe 50, and a single loadbang message into a pipe (proven 1: 8 slots, never capped, at a cap of 1).
#[test]
fn a_proven_bound_below_the_cap_keeps_its_pool() {
    let one = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 pipe 10;\n\
               #X obj 10 70 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in PD_MODES {
        for pd in [
            metro_pipe("10", "95"),
            metro_pipe("1", "50"),
            one.to_string(),
        ] {
            let base = build_cap(&pd, mode, PD_DELAY_SLOTS_MAX);
            let caps: &[u32] = if pd == one {
                &[1, 4, 256, 4096]
            } else {
                &[64, 4096]
            };
            for cap in caps {
                let q = build_cap(&pd, mode, *cap);
                assert_eq!(q.delays, base.delays, "{:?} cap {}: {}", mode, cap, pd);
            }
        }
    }
}

/// hvcc mode: a metro 1 -> pipe 100 (101 pending) keeps hvcc's 8 slots and drops a schedule into a full pool
/// silently, as hvcc's `__delay` (HvControlDelay.c:54-61, no slot free: nothing scheduled): the ticks at 0..=7 ms are
/// kept (out at 100..=107 ms), the 9th (8 ms) and every later one before the first slot frees are dropped, and no
/// run-time post enters the trace. Its warning names 8.
#[test]
fn hvcc_mode_drops_the_9th_silently() {
    let q = build(&metro_pipe("1", "100"), CompatMode::Hvcc).expect("hvcc caps");
    let d = pipe_of(&q);
    assert_eq!(
        (d.silent_cap.as_deref(), d.capped.is_none()),
        (Some("pipe"), true)
    );
    assert_eq!((d.bound, d.slots), (8, 8));
    assert_eq!(lines(&q.capped_warnings()), vec![hvcc_warning(2)]);
    // the first 120 ms: the 8 kept messages, then (from 100 ms) the ticks the freed slots take, 20 ms later out
    let tr = q.run(48000.0, 120 * 48);
    let ps: Vec<u32> = tr
        .iter()
        .filter(|(_, l, _)| l == "p")
        .map(|(t, _, _)| *t)
        .collect();
    let want: Vec<u32> = (0..8).map(|k| (100 + k) * 48).collect();
    assert_eq!(ps, want);
    assert!(tr.iter().all(|(_, l, _)| l == "p"), "{:?}", tr);
    // a long run never overflows (the sim panics on a slot past the pool) and stays silent
    let tr = q.run(48000.0, 48000);
    assert!(tr.iter().all(|(_, l, _)| l == "p"));
    assert!(count(&tr, "p") > 8);
}

/// hvcc mode ignores `--max-pending-messages`: its pool is hvcc's 8 at every cap, capped or proven.
#[test]
fn hvcc_mode_ignores_the_pool_cap() {
    for pd in [metro_pipe("1", "100"), metro_pipe("10", "15")] {
        let base = build_cap(&pd, CompatMode::Hvcc, PD_DELAY_SLOTS_MAX);
        assert!(base.delays.iter().all(|d| d.slots == 8));
        for cap in [1, 4, 64, 4096] {
            let q = build_cap(&pd, CompatMode::Hvcc, cap);
            assert_eq!(q, base, "cap {}: {}", cap, pd);
        }
    }
}

/// hvcc mode: a delay the rules bound by 8 keeps its proven pool and no cap (metro 10 -> pipe 15); a flushed
/// unbounded one keeps hvcc's refusal (hvcc_slots_text_is_unchanged).
#[test]
fn hvcc_mode_caps_only_what_it_cannot_prove() {
    let q = build(&metro_pipe("10", "15"), CompatMode::Hvcc).expect("hvcc proves it");
    assert!(q
        .delays
        .iter()
        .all(|d| d.silent_cap.is_none() && d.capped.is_none()));
    assert!(q.capped_warnings().is_empty());
    assert!(pipe_of(&q).bound <= 8);
    let e = build(FLUSHED_PIPE, CompatMode::Hvcc).expect_err("hvcc refuses");
    assert!(e.text().contains(QUEUE_SLOTS_REFUSAL), "{}", e);
}
