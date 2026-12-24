use super::*;
// These tests check hvcc's output, so they parse in hvcc mode explicitly.
use crate::pdparse::parse_patch_hvcc as parse_patch;

/// `$PDLANG_HVCC_SRC/<sub>` in the hvcc checkout (`ci/container.sh` sets the variable); panics naming the variable
/// when it is unset or its checkout lacks `sub`.
fn hvcc_path(sub: &str) -> String {
    let root =
        std::env::var("PDLANG_HVCC_SRC").expect("PDLANG_HVCC_SRC (the hvcc checkout) is not set");
    let p = format!("{root}/{sub}");
    assert!(
        std::path::Path::new(&p).exists(),
        "{p} does not exist: PDLANG_HVCC_SRC={root} is not an hvcc checkout"
    );
    p
}

fn hv() -> String {
    hvcc_path("tests/pd/control")
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {}", p, e))
}
/// A file of a `crates/pdlang-control/testdata/` entry.
fn ev(p: &str) -> String {
    format!(
        "{}/crates/pdlang-control/testdata/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        p
    )
}
/// A fixture of this crate's `testdata/`.
fn td(p: &str) -> String {
    format!("{}/testdata/{}", env!("CARGO_MANIFEST_DIR"), p)
}
fn qplan(pd: &str) -> QueuePlan {
    let p = ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect("lowers")
        .expect("engaged");
    assert!(p.timed.is_none() && p.dispatches.is_empty() && p.root_ops.is_empty());
    p.queue.expect("a queue plan")
}
fn qerr(pd: &str) -> String {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect_err("refused")
        .into_text()
}

/// printf("%g") of a float promoted to double.
fn fmt_g(v: f32) -> String {
    let x = v as f64;
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let e = format!("{:.5e}", x);
    let (m, ex) = e.split_once('e').unwrap();
    let ex: i32 = ex.parse().unwrap();
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if !(-4..6).contains(&ex) {
        format!(
            "{}e{}{:02}",
            trim(m),
            if ex < 0 { '-' } else { '+' },
            ex.abs()
        )
    } else {
        trim(&format!("{:.*}", (5 - ex) as usize, x))
    }
}

/// The shim's text (tests/tools/pdlang_print_shim.c) of the reference run.
fn lines(q: &QueuePlan, sr: f64, samples: u64) -> Vec<String> {
    q.run(sr, samples).iter().map(|e| fmt_line(e, sr)).collect()
}

// ---- shared dispatch bodies (DESIGN-control-runtime section 39) ----------------

fn lines_flat(q: &QueuePlan, sr: f64, samples: u64) -> Vec<String> {
    q.run_flat(sr, samples)
        .iter()
        .map(|e| fmt_line(e, sr))
        .collect()
}

/// The probes of crates/pdlang-control/testdata/fm10/probes: their hand-written goldens (= hvcc native + emcc, phase A)
/// from the SHARED program and from the flat one; each probe's receiver is reached from two places, so the plan
/// has at least one outlined body.
#[test]
fn share74_probes_match_goldens_shared_and_flat() {
    for stem in [
        "p74d_two_metros_one_receiver_same_instant",
        "p74b_tbb_same_send_twice",
        "p74c_del_metro_shared_body_rearm",
    ] {
        let q = qplan(&read(&ev(&format!("fm10/probes/{}.pd", stem))));
        let g: Vec<String> = read(&ev(&format!("fm10/probes/{}.golden.txt", stem)))
            .lines()
            .map(|s| s.to_string())
            .collect();
        assert!(q.n_procs() > 0, "{}: no shared body", stem);
        assert!(q.targets.iter().all(|t| t.sbody.is_some()), "{}", stem);
        assert_eq!(lines(&q, 48000.0, 1024), g, "{} shared", stem);
        assert_eq!(lines_flat(&q, 48000.0, 1024), g, "{} flat", stem);
    }
}

/// The negative n74 (a golden in which each call restarts from the dispatch's initial state) is NOT what the
/// shared program prints.
#[test]
fn share74_negative_differs() {
    let stem = "n74_tbb_shared_body_state_not_kept";
    let q = qplan(&read(&ev(&format!("fm10/probes/{}.pd", stem))));
    let g: Vec<String> = read(&ev(&format!("fm10/probes/{}.golden.txt", stem)))
        .lines()
        .map(|s| s.to_string())
        .collect();
    assert_ne!(lines(&q, 48000.0, 1024), g);
}

/// A queue patch with no send reached from two places keeps the flat plan exactly (no proc, no sbody).
#[test]
fn share74_no_repeated_send_keeps_flat_plan() {
    let q = qplan(
            "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 5;\n#X obj 10 70 print X;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
    assert_eq!(q.n_procs(), 0, "{:#?}", q.procs);
    assert!(q.targets.iter().all(|t| t.sbody.is_none()));
}

/// `levels` x `t b b` after `metro 1000` (the queue path): each tick's flat program holds 2^levels prints.
fn doubling_chain(levels: usize) -> String {
    let mut s = String::from(
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1000;\n",
    );
    for i in 0..levels {
        s += &format!("#X obj 10 {} t b b;\n", 70 + 30 * i);
    }
    s += "#X obj 10 900 print D;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for i in 0..levels {
        let next = if i + 1 < levels { i + 3 } else { levels + 2 };
        s += &format!(
            "#X connect {} 1 {} 0;\n#X connect {} 0 {} 0;\n",
            i + 2,
            next,
            i + 2,
            next
        );
    }
    s
}

/// A program over a 50 000-statement bound flat (2 ticks' bodies of 2^16 = 65 536 prints each) but small
/// shared lowers, and runs exactly as the flat one: 65 536 `D: bang` at 0 ms.
#[test]
fn share74_flat_over_old_bound_lowers_shared() {
    let q = qplan(&doubling_chain(16));
    assert!(q.n_procs() >= 15, "procs {}", q.n_procs());
    let shared: usize = q
        .targets
        .iter()
        .map(|t| qsize(t.sbody.as_ref().expect("sbody")))
        .sum::<usize>()
        + q.procs.iter().map(|p| qsize(&p.body)).sum::<usize>();
    assert!(shared < 400, "shared size {}", shared);
    let a = lines(&q, 48000.0, 100);
    assert_eq!(a.len(), 65536);
    assert!(a.iter().all(|l| l == "[@ 0.000] D: bang"));
    assert_eq!(lines_flat(&q, 48000.0, 100), a);
}

/// The flat program the analyses walk stays bounded: 2^21 prints (> MAX_QUEUE_FLAT_STMTS) keep the size
/// refusal.
#[test]
fn share74_flat_bound_still_refused() {
    let e = qerr(&doubling_chain(21));
    assert!(e.contains(super::host::QUEUE_FLAT_STMTS_REFUSAL), "{}", e);
}
fn fmt_line(e: &(u32, String, Vec<TVal>), sr: f64) -> String {
    let (ts, l, v) = e;
    let a: Vec<String> = v
        .iter()
        .map(|a| match a {
            TVal::Bang => "bang".to_string(),
            TVal::F(f) => fmt_g(*f),
            TVal::S(s) => s.clone(),
        })
        .collect();
    format!(
        "[@ {:.3}] {}: {}",
        (1000.0 * *ts as f64 / sr) as f32,
        l,
        a.join(" ")
    )
}
fn golden(p: &str) -> Vec<String> {
    read(p).lines().map(|s| s.to_string()).collect()
}

#[test]
fn fmt_g_matches_printf() {
    assert_eq!(fmt_g(100.0), "100");
    assert_eq!(fmt_g(0.2), "0.2");
    assert_eq!(fmt_g(1.0 / 48.0), "0.0208333");
    assert_eq!(fmt_g(1e6), "1e+06");
    assert_eq!(fmt_g(1.5e-5), "1.5e-05");
}

/// The four hvcc test patches below: the reference run of the plan equals hvcc's golden
/// (test_metro 100 x 1024 samples; the others 1 x 1024).
#[test]
fn targets_match_goldens() {
    for (pd, g, iters) in [
        (
            format!("{}/test-metro.pd", hv()),
            format!("{}/test-metro.golden.txt", hv()),
            100u64,
        ),
        (
            format!("{}/test-line.pd", hv()),
            format!("{}/test-line.golden.txt", hv()),
            1,
        ),
        (
            td("timedmodel/probes/t2_metro_stopped_by_del_timer.pd"),
            td("timedmodel/probes/t2_metro_stopped_by_del_timer.golden.txt"),
            1,
        ),
        (
            td("metro-pipe-probes/probes/j12_metro_stop_pipe_del_trunc.pd"),
            td("metro-pipe-probes/probes/j12_metro_stop_pipe_del_trunc.golden.txt"),
            1,
        ),
    ] {
        let q = qplan(&read(&pd));
        assert_eq!(lines(&q, 48000.0, iters * 1024), golden(&g), "{}", pd);
    }
}

/// Equal timestamps are FIFO by insertion (HvMessageQueue.c:82-122): each metro
/// tick schedules `del 1` A then B; a `del 0` scheduled by A's dispatch runs
/// after B (it is inserted after every node with ts <= its own).
#[test]
fn fifo_ties_insertion_order() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
            #X obj 10 70 t b b;\n#X obj 10 100 del 1;\n#X obj 90 100 del 1;\n#X obj 10 130 t b b;\n\
            #X obj 10 160 print A;\n#X obj 90 160 print B;\n#X obj 170 160 del 0;\n#X obj 170 190 print C;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 2 0 4 0;\n\
            #X connect 3 0 5 0;\n#X connect 5 1 6 0;\n#X connect 5 0 8 0;\n#X connect 4 0 7 0;\n\
            #X connect 8 0 9 0;\n";
    let q = qplan(pd);
    let t: Vec<(u32, String)> = q
        .run(48000.0, 1000)
        .into_iter()
        .map(|(ts, l, _)| (ts, l))
        .collect();
    let want: Vec<(u32, String)> = [48u32, 528]
        .iter()
        .flat_map(|ts| ["A", "B", "C"].iter().map(move |l| (*ts, l.to_string())))
        .collect();
    assert_eq!(t, want);
}

/// A metro re-arms itself from its own dispatch forever; the queue never holds
/// more than its compile-time capacity (8 x delays + 1), and a 10 ms metro at
/// 48 kHz ticks every 480 samples for any render length.
#[test]
fn rearm_and_capacity() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
            #X obj 10 70 print tick;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let q = qplan(pd);
    assert_eq!(q.delays.len(), 1);
    assert_eq!(q.capacity, 9);
    assert_eq!(q.delays[0].bound, 1);
    let n = 48000u64 * 30;
    let t = q.run(48000.0, n);
    assert_eq!(t.len() as u64, n.div_ceil(480));
    assert!(t.iter().enumerate().all(|(i, e)| e.0 == 480 * i as u32));
    assert!(q.max_in_use(48000.0, n) <= q.capacity);
}

/// A `pipe` fed by a metro can accumulate without bound: it keeps hvcc's 8-slot pool, decided at compile time (a
/// full pool drops, never a run-time overflow); flushed, it is refused, keeping the static text as the prefix.
#[test]
fn capacity_refused_at_compile_time() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1;\n\
            #X obj 10 70 pipe 100;\n#X obj 10 100 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
    let q = qplan(pd);
    let d = q
        .delays
        .iter()
        .find(|d| d.origin == NodeId::new(2))
        .expect("the pipe");
    assert_eq!((d.silent_cap.as_deref(), d.slots), (Some("pipe"), 8));
    let flushed = format!(
        "{}#X msg 120 40 flush;\n#X obj 120 10 r fl;\n#X connect 5 0 4 0;\n#X connect 4 0 2 0;\n",
        pd
    );
    let e = qerr(&flushed);
    assert!(e.contains(TIMED_QUEUE_REFUSAL), "{}", e);
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    // 2 pending (j12's `7 \, 8` into `pipe 3`) is fine
    let q = qplan(&read(&td(
        "metro-pipe-probes/probes/j12_metro_stop_pipe_del_trunc.pd",
    )));
    assert!(q.delays.iter().any(|d| d.bound == 2));
}

/// Cancel: `stop` / `0` into a metro clears its pending tick.
#[test]
fn cancel_stop_and_zero() {
    for msg in ["stop", "0"] {
        let pd = format!(
                "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
                 #X obj 10 70 metro 2;\n#X obj 10 100 print tick;\n#X obj 90 70 del 5;\n#X msg 90 100 {};\n\
                 #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 4 0;\n#X connect 2 0 3 0;\n\
                 #X connect 4 0 5 0;\n#X connect 5 0 2 0;\n",
                msg
            );
        let q = qplan(&pd);
        let ts: Vec<u32> = q.run(48000.0, 4800).iter().map(|e| e.0).collect();
        assert_eq!(ts, vec![0, 96, 192], "{}", msg);
    }
}

/// metro's period is an INTEGER number of samples: `max(1, period * (sr/1000))`
/// in f32, then (hv_uint32_t) (`metro 1.01` = 48 at 48 kHz, not 48.48; 44 at
/// 44.1 kHz); a period below one sample is one sample.
#[test]
fn integer_metro_period() {
    let mk = |p: &str| {
        format!(
            "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro {};\n\
                 #X obj 10 70 print tick;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            p
        )
    };
    let ts = |q: &QueuePlan, sr: f64| -> Vec<u32> { q.run(sr, 200).iter().map(|e| e.0).collect() };
    let q = qplan(&mk("1.01"));
    assert_eq!(ts(&q, 48000.0), vec![0, 48, 96, 144, 192]);
    assert_eq!(ts(&q, 44100.0), vec![0, 44, 88, 132, 176]);
    let q = qplan(&mk("0.001"));
    assert_eq!(ts(&q, 48000.0), (0..200).collect::<Vec<u32>>());
}

/// Delivery is per sample in ctx: any host partition gives the same calls, and
/// a message whose ts is never reached is never printed (the horizon).
#[test]
fn delivery_across_block_partitions_and_horizon() {
    let q = qplan(&read(&format!("{}/test-metro.pd", hv())));
    let all = q.run(48000.0, 100 * 1024);
    let mut parts = Vec::new();
    let mut left = 100 * 1024u32;
    let cyc = [1u32, 7, 64, 480, 13];
    let mut i = 0;
    while left > 0 {
        let p = cyc[i % cyc.len()].min(left);
        parts.push(p);
        left -= p;
        i += 1;
    }
    assert_eq!(q.run_partitioned(48000.0, &parts), all);
    assert!(q.run(48000.0, 0).is_empty());
    assert_eq!(q.run(48000.0, 1).len(), 1); // [@ 0.000] print: 100
    assert_eq!(q.run(48000.0, 4800).len(), 1); // 100 ms = 4800 samples: not reached
    assert_eq!(q.run(48000.0, 4801).len(), 2);
}

/// Patches every earlier path lowers keep their plan (no queue).
#[test]
fn earlier_paths_keep_their_plans() {
    let p = ControlPlan::build(&parse_patch(&read(&format!("{}/test-delay.pd", hv()))).unwrap())
        .unwrap()
        .unwrap();
    assert!(p.queue.is_none() && p.timed.is_some());
}
