//! The pd-mode capped delay pool (`delay-pool-cap`, docs/DESIGN-compat.md "Static capacities"): in libpd / pdlang
//! mode a delay whose pending count no rule bounds by [`PD_DELAY_SLOTS_MAX`] (no bound, or one above it) gets a pool
//! of that many slots; a schedule into a full pool is dropped and the box's first drop posts
//! `<class>: pending capacity 64 full: message dropped`. hvcc mode keeps its 8-slot refusal byte for byte, and a
//! flushed delay keeps the pd refusal. The drop differs from Pd (which keeps any number) by design, so it is pinned
//! here and not by a libpd probe.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The run-time queue's plan (`build_queue`, what `dev queue-diag` reports): a host-fed or `env~`-fed patch with no
/// timing class takes the queue only beside a signal graph, which the control-only parse here does not build.
fn build(pd: &str, compat: CompatMode) -> Result<QueuePlan, String> {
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

/// The warnings as the lines the `render-emit-*` commands print.
fn lines(w: &[Warning]) -> Vec<String> {
    w.iter().map(Warning::line).collect()
}

fn warning(node: usize) -> String {
    format!(
        "pdlang: warning: control: `pipe` (node {}): no rule bounds its pending messages, so it keeps at most 64 \
         (a schedule into a full pool is dropped and posts `pipe: pending capacity 64 full: message dropped` once)",
        node
    )
}

fn post() -> Vec<TVal> {
    [
        "pipe:", "pending", "capacity", "64", "full:", "message", "dropped",
    ]
    .iter()
    .map(|s| TVal::S(s.to_string()))
    .collect()
}

/// An unbounded pipe (101 pending behind a 1 ms metro, a host-fed one, two env~-fed ones) is capped at 64 in pd
/// modes, each with its warning; hvcc mode keeps hvcc's 8-slot refusal.
#[test]
fn unbounded_pipes_are_capped_in_pd_modes() {
    let cases: [(String, Vec<usize>); 3] = [
        (metro_pipe("1", "100"), vec![2]),
        (HOST_PIPE.to_string(), vec![1]),
        (ENV_PIPES.to_string(), vec![3, 4]),
    ];
    for (pd, nodes) in &cases {
        let e = build(pd, CompatMode::Hvcc).expect_err("hvcc refuses");
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        for mode in PD_MODES {
            let q = build(pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
            let capped: Vec<usize> = q
                .delays
                .iter()
                .filter(|d| d.capped.is_some())
                .map(|d| d.origin)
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
        assert_eq!(q.capped_warnings()[0].node, Some(5));
    }
}

/// The over-cap drop: 101 messages would be pending in a pipe 100 behind a metro 1; the pool keeps 64, every later
/// tick inside a full window is dropped, and only the first drop posts. Pd prints one `p` per tick (no drop): the
/// queue prints one per kept message.
#[test]
fn a_full_pool_drops_and_posts_once() {
    let pd = metro_pipe("1", "100");
    for mode in PD_MODES {
        let q = build(&pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(q.max_in_use(48000.0, 48000) <= q.capacity, "{:?}", mode);
        let tr = q.run(48000.0, 48000);
        let errs: Vec<&(u32, String, Vec<TVal>)> =
            tr.iter().filter(|(_, l, _)| l == "error").collect();
        assert_eq!(errs.len(), 1, "{:?}: {:?}", mode, errs);
        assert_eq!(errs[0].2, post(), "{:?}", mode);
        // the first drop is the 65th tick, at 64 ms (the pool fills with the ticks at 0..=63 ms)
        assert_eq!(errs[0].0, 64 * 48, "{:?}", mode);
        // Pd's 1000 ticks of the second come out from 100 ms on (900 of them): the queue keeps 64 of every 101
        let got = count(&tr, "p");
        assert!(got > 0 && got < 900, "{:?}: {}", mode, got);
        // a print stamp never repeats a dropped tick's
        let mut last = 0u32;
        for (t, l, _) in tr.iter().filter(|(_, l, _)| l == "p") {
            assert!(*t >= last, "{:?}: {} {}", mode, l, t);
            last = *t;
        }
    }
}

/// Under the cap nothing is dropped and nothing posts: a host-fed pipe with no host message, and a 1 ms metro into
/// a pipe 50 (51 pending, proven, no cap).
#[test]
fn under_the_cap_nothing_posts() {
    for mode in PD_MODES {
        let q = build(&metro_pipe("1", "50"), mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(q.delays.iter().all(|d| d.capped.is_none()), "{:?}", mode);
        let tr = q.run(48000.0, 48000);
        assert_eq!(count(&tr, "error"), 0, "{:?}", mode);
        let q = build(HOST_PIPE, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let tr = q.run(48000.0, 48000);
        assert_eq!(count(&tr, "error"), 0, "{:?}", mode);
    }
}

/// A flushed delay is never capped (a flush dispatches every pending message): an unbounded flushed pipe keeps
/// the pd refusal texts, and hvcc mode keeps hvcc's.
#[test]
fn a_flushed_unbounded_pipe_keeps_its_refusal() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1;\n\
              #X obj 10 70 pipe 100;\n#X obj 10 100 print p;\n#X obj 120 10 r fl;\n#X msg 120 40 flush;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
              #X connect 5 0 2 0;\n";
    let e = build(pd, CompatMode::Hvcc).expect_err("hvcc refuses");
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    for mode in PD_MODES {
        let e = build(pd, mode).expect_err("pd modes refuse");
        assert!(
            e.contains(QUEUE_PD_SLOTS_REFUSAL) || e.contains(PD_PIPE_FLUSH_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// hvcc mode's text of the refusal the cap replaces in pd modes, pinned byte for byte.
#[test]
fn hvcc_slots_text_is_unchanged() {
    let e = build(&metro_pipe("1", "100"), CompatMode::Hvcc).expect_err("hvcc refuses");
    assert_eq!(
        e,
        "control: `pipe` (node 2): the run-time control queue cannot prove at most 8 pending messages on this delay \
         (hvcc's `__delay` has 8 slots; a 9th trips hv_assert, HvControlDelay.c:61)"
    );
    // and the pd text the cap replaces, for the shapes that keep it (a flushed delay)
    assert_eq!(
        QUEUE_PD_SLOTS_REFUSAL,
        "the run-time control queue cannot prove a bound of at most 64 pending messages on this delay (Pd's `pipe` / \
         `delay` keep any number; the queue gives each delay a fixed pool sized to a proven bound)"
    );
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
            q.no_host_input[0].2.contains(QUEUE_PD_SLOTS_REFUSAL),
            "{:?}",
            mode
        );
    }
}
