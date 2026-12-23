//! `pipe` under `-fcompat=libpd` follows Pd 0.56-5's `pipe_list`
//! (`x_time.c:563-616`): a bang sends the stored float (`pd_defaultbang` calls the list method with no atoms,
//! `m_class.c:303-308`), a float or an all-float list stores atom 0 (atom 1 sets the delay first), `flush` sends
//! the newest pending message first (`:618-621`), and the delay inlet takes a float only (`m_obj.c:247`, any other
//! message is `inlet_wrong`). hvcc mode is unchanged (its `__delay` schedules a copy of the whole message).

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

fn patch(pd: &str, compat: CompatMode) -> crate::pdparse::Patch {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    p
}

fn queue(pd: &str, compat: CompatMode) -> QueuePlan {
    let q = ControlPlan::build(&patch(pd, compat))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    assert_eq!(q.pd, compat == CompatMode::Libpd);
    q
}

fn refusal(pd: &str, compat: CompatMode) -> String {
    match ControlPlan::build(&patch(pd, compat)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

fn sig_cell(q: &QueuePlan, node: usize) -> u32 {
    (q.sig_cells
        .iter()
        .find(|(n, _)| *n == NodeId::new(node))
        .map(|(_, c)| *c)
        .expect("a queue-driven sig~"))
    .get()
}

/// Per sample, the value of the last event (Pd time, value) whose effect sample is at or before it, else `init`.
fn expect_pd(events: &[(f64, f32)], sr: f64, n: usize, init: f32) -> Vec<f32> {
    let eff: Vec<(u32, f32)> = events
        .iter()
        .map(|(s, v)| (pd_effect(*s, sr), *v))
        .collect();
    (0..n as u32)
        .map(|i| {
            eff.iter()
                .rev()
                .find(|(e, _)| *e <= i)
                .map(|(_, v)| *v)
                .unwrap_or(init)
        })
        .collect()
}

/// The first value change of `v` after sample 0: (sample, value).
fn changes(v: &[f32]) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    for i in 1..v.len() {
        if v[i].to_bits() != v[i - 1].to_bits() {
            out.push((i, v[i]));
        }
    }
    out
}

fn assert_cell(q: &QueuePlan, node: usize, sr: f64, n: usize, want: &[f32]) {
    let (got, _) = q.run_cell(sr, n as u64, CellId::new(sig_cell(q, node)));
    if let Some(i) = (0..n).find(|i| got[*i].to_bits() != want[*i].to_bits()) {
        panic!(
            "first difference at sample {}: got {}, want {}",
            i, got[i], want[i]
        );
    }
}

/// A fixture of this crate's `testdata/`.
fn ev(name: &str) -> String {
    std::fs::read_to_string(format!("{}/testdata/{}", env!("CARGO_MANIFEST_DIR"), name))
        .expect("evidence patch")
}

const J106H: &str = "pipe-bang-probes/probes/j106h_bang_pipe_float.pd";

/// j106h `loadbang -> pipe 5.5 -> f 3 -> sig~`: Pd's pipe answers the bang with its stored 0, so `f` outputs 0 and
/// the signal never leaves 0; hvcc's `__delay` passes the bang on and `f` outputs its 3.
#[test]
fn pdpipe_j106h_bang_sends_stored_zero() {
    for sr in [48000.0, 44100.0] {
        let q = queue(&ev(J106H), CompatMode::Libpd);
        let (got, _) = q.run_cell(sr, 4800, CellId::new(sig_cell(&q, 3)));
        assert!(
            got.iter().all(|v| v.to_bits() == 0),
            "pd mode: never leaves 0"
        );
        let h = queue(&ev(J106H), CompatMode::Hvcc);
        let (got, _) = h.run_cell(sr, 4800, CellId::new(sig_cell(&h, 3)));
        let ch = changes(&got);
        assert_eq!(ch.len(), 1, "hvcc mode: one change, {:?}", ch);
        assert_eq!(ch[0].1, 3.0);
    }
}

/// p2: a float 7 at 0 sets the store (out at 5 ms); at 10 ms `50` goes into `f 3`'s cold inlet, then a bang into
/// the pipe. Pd sends the stored 7 at 15 ms (so `f` outputs 7, never 50); hvcc passes the bang (`f` outputs 50).
#[test]
fn pdpipe_bang_after_float() {
    let pd = ev("pdpipe/probes/p2_bang_after_float.pd");
    for sr in [48000.0, 44100.0] {
        let n = (sr * 0.03) as usize;
        let s_bang = pd_time(0.0, 10.0);
        let want = expect_pd(
            &[(pd_time(0.0, 5.0), 7.0), (pd_time(s_bang, 5.0), 7.0)],
            sr,
            n,
            0.0,
        );
        assert_cell(&queue(&pd, CompatMode::Libpd), 8, sr, n, &want);
        let (got, _) = queue(&pd, CompatMode::Hvcc).run_cell(
            sr,
            n as u64,
            CellId::new(sig_cell(&queue(&pd, CompatMode::Hvcc), 8)),
        );
        assert_eq!(*got.last().unwrap(), 50.0, "hvcc mode: the bang reaches f");
    }
}

/// p3: a list `40 9` and a bang into the delay inlet are errors in Pd (a float inlet) and change nothing, so `8`
/// leaves after the creation delay 5 ms (and again 5 ms after the bang at 60 ms); hvcc takes element 0 (40 ms).
#[test]
fn pdpipe_right_inlet_float_only() {
    let pd = ev("pdpipe/probes/p3_right_inlet.pd");
    for sr in [48000.0, 44100.0] {
        let n = (sr * 0.08) as usize;
        let want = expect_pd(
            &[
                (pd_time(0.0, 5.0), 8.0),
                (pd_time(pd_time(0.0, 60.0), 5.0), 8.0),
            ],
            sr,
            n,
            0.0,
        );
        assert_cell(&queue(&pd, CompatMode::Libpd), 5, sr, n, &want);
        let h = queue(&pd, CompatMode::Hvcc);
        let (got, _) = h.run_cell(sr, n as u64, CellId::new(sig_cell(&h, 5)));
        let first = changes(&got)[0].0 as f64;
        assert!(
            first >= sr * 0.04 - 1.0,
            "hvcc mode: 40 ms from the list, got sample {}",
            first
        );
    }
}

const LIST_LEFT: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 20 loadbang;\n#X msg 30 50 4 20;\n\
#X obj 30 80 pipe 5;\n#X obj 30 110 sig~;\n#X obj 30 140 dac~;\n#X obj 130 50 del 40;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n#X connect 0 0 5 0;\n\
#X connect 5 0 2 0;\n";

/// A list `4 20` into the left inlet: Pd sets the delay to 20 (`x_time.c:571-578`), stores 4 and schedules 4 at
/// 20 ms; a later bang (40 ms) sends the stored 4 after the new delay (60 ms).
#[test]
fn pdpipe_list_sets_delay_and_store() {
    for sr in [48000.0, 44100.0] {
        let n = (sr * 0.08) as usize;
        let want = expect_pd(
            &[
                (pd_time(0.0, 20.0), 4.0),
                (pd_time(pd_time(0.0, 40.0), 20.0), 4.0),
            ],
            sr,
            n,
            0.0,
        );
        assert_cell(&queue(LIST_LEFT, CompatMode::Libpd), 3, sr, n, &want);
    }
}

const SYM_LEFT: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 20 loadbang;\n#X msg 30 50 stop;\n\
#X obj 30 80 pipe 5;\n#X obj 30 110 f 3;\n#X obj 30 140 sig~;\n#X obj 30 170 dac~;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

/// A selector Pd's pipe has no method for is refused in pd mode with the clang-style text, never lowered as hvcc's.
#[test]
fn pdpipe_other_message_refused() {
    let e = refusal(SYM_LEFT, CompatMode::Libpd);
    assert!(e.contains(PD_PIPE_MSG_REFUSAL), "{}", e);
    assert!(e.contains("`pipe`"), "names the user's pipe: {}", e);
}

const FLUSH2: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 20 loadbang;\n#X obj 30 50 t b b b;\n\
#X msg 200 80 1;\n#X msg 120 80 2;\n#X obj 30 80 del 10;\n#X msg 30 110 flush;\n#X obj 30 140 pipe 50;\n\
#X obj 30 170 sig~;\n#X obj 30 200 dac~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n\
#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n#X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 5 0 6 0;\n\
#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 7 0 8 1;\n";

/// Pd flushes newest first (1 then 2 pending: 2, then 1, so the `sig~` holds 1); hvcc mode's flush walks its slots
/// (1, then 2). A pd-mode pool that may hold two messages is newest-first, one that holds at most one is not (its
/// flush sends the one message either way).
#[test]
fn pdpipe_flush_order() {
    let q = queue(FLUSH2, CompatMode::Libpd);
    assert!(q.delays.iter().any(|d| d.newest_first));
    let h = queue(FLUSH2, CompatMode::Hvcc);
    assert!(h.delays.iter().all(|d| !d.newest_first));
    for sr in [48000.0, 44100.0] {
        let n = (sr * 0.08) as usize;
        let t = pd_time(0.0, 10.0);
        let want = expect_pd(&[(t, 2.0), (t, 1.0)], sr, n, 0.0);
        assert_cell(&q, 7, sr, n, &want);
    }
    let one = FLUSH2.replace("#X connect 3 0 6 0;\n", "");
    let q1 = queue(&one, CompatMode::Libpd);
    assert!(q1.delays.iter().all(|d| !d.newest_first));
    for sr in [48000.0, 44100.0] {
        let n = (sr * 0.08) as usize;
        let want = expect_pd(&[(pd_time(0.0, 10.0), 1.0)], sr, n, 0.0);
        assert_cell(&q1, 7, sr, n, &want);
    }
}

fn tplan(pd: &str, compat: CompatMode) -> TimedPlan {
    ControlPlan::build_mode(&patch(pd, compat), true)
        .expect("lowers")
        .expect("engaged")
        .timed
        .expect("a timed plan")
}

fn trace(p: &TimedPlan, sr: f64, horizon: u64) -> Vec<(u32, String)> {
    p.trace_at(sr, horizon)
        .into_iter()
        .map(|(ts, _, v)| {
            let t: Vec<String> = v
                .iter()
                .map(|a| match a {
                    TVal::Bang => "bang".to_string(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            (ts, t.join(" "))
        })
        .collect()
}

/// p4 on the TIMED path (prints; hvcc timing is kept there): a float 3, a bang at 10 ms, a list `6 2`
/// at 20 ms. Pd prints 3, 3, 6 (`p4_pd_console.txt`); the list sets the delay to 2 ms first.
#[test]
fn pdpipe_timed_path() {
    let pd = ev("pdpipe/probes/p4_timed_print.pd");
    let t = trace(&tplan(&pd, CompatMode::Libpd), 48000.0, 4800);
    let s = |ts: u32, v: &str| (ts, v.to_string());
    assert_eq!(t, vec![s(240, "3"), s(720, "3"), s(1056, "6")]);
    let h = trace(&tplan(&pd, CompatMode::Hvcc), 48000.0, 4800);
    assert_eq!(h, vec![s(240, "3"), s(720, "bang"), s(1200, "6 2")]);
}

const TFLUSH: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 20 loadbang;\n#X obj 30 50 t b b b;\n\
#X msg 200 80 1;\n#X msg 120 80 2;\n#X obj 30 80 del 10;\n#X msg 30 110 flush;\n#X obj 30 140 pipe 50;\n\
#X obj 30 170 print o0;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
#X connect 4 0 5 0;\n#X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";

/// The timed path flushes a pd-mode pipe newest first (Pd's LIFO hang list), hvcc's in slot order.
#[test]
fn pdpipe_timed_flush_newest_first() {
    let s = |ts: u32, v: &str| (ts, v.to_string());
    let t = trace(&tplan(TFLUSH, CompatMode::Libpd), 48000.0, 4800);
    assert_eq!(t, vec![s(480, "2"), s(480, "1")]);
    let h = trace(&tplan(TFLUSH, CompatMode::Hvcc), 48000.0, 4800);
    assert_eq!(h, vec![s(480, "1"), s(480, "2")]);
}

/// The timed path refuses a selector Pd's pipe has no method for, in pd mode only.
#[test]
fn pdpipe_timed_other_message_refused() {
    let pd = "#N canvas 0 0 450 300 12;\n#X obj 30 20 loadbang;\n#X msg 30 50 stop;\n#X obj 30 80 pipe 5;\n\
#X obj 30 110 print o0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let e = match ControlPlan::build_mode(&patch(pd, CompatMode::Libpd), true) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    };
    assert!(e.text().contains(PD_PIPE_MSG_REFUSAL), "{}", e);
    tplan(pd, CompatMode::Hvcc);
}

/// A `metro 100` counter into a `pipe 300`, flushed by a `del 1000`.
const MFLUSH: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 20 loadbang;\n#X obj 30 50 metro 100;\n\
#X obj 30 80 f;\n#X obj 80 80 + 1;\n#X obj 30 110 pipe 300;\n#X obj 150 50 del 1000;\n#X msg 150 80 flush;\n\
#X obj 30 140 print pm;\n#X connect 0 0 1 0;\n#X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 4 0;\n#X connect 4 0 7 0;\n";

/// A flush only lowers the pending count, so in the pd modes the metro-fed flushed pipe takes the timing bound of the
/// same pipe unflushed, and its flush sends newest first: Pd prints 0 .. 6 as they come due, then 9, 8, 7 at the
/// flush (1000 ms). Not when the flushed messages' body sets the metro's period (an early dispatch would change the
/// spacing the bound reads), nor in hvcc mode (unchanged: its 8-slot proof refuses the flushed pipe).
#[test]
fn pdpipe_metro_fed_flush_is_bounded() {
    let q = queue(MFLUSH, CompatMode::Libpd);
    let p = q
        .delays
        .iter()
        .find(|d| d.origin == NodeId::new(4))
        .expect("the pipe");
    assert!(p.newest_first && p.bound > 1 && p.bound <= 8, "{:?}", p);
    let got: Vec<(f64, String)> = q
        .run(48000.0, 48000 + 4800)
        .into_iter()
        .filter(|(_, l, _)| l == "pm")
        .map(|(ts, _, v)| match v.as_slice() {
            [TVal::F(f)] => (ts as f64 / 48.0, format!("{}", f)),
            v => panic!("{:?}", v),
        })
        .collect();
    let at = |ms: f64, v: &str| ((ms * 48.0).floor() / 48.0, v.to_string());
    let mut want: Vec<(f64, String)> = (0..7)
        .map(|i| at(300.0 + 100.0 * i as f64, &i.to_string()))
        .collect();
    want.extend(["9", "8", "7"].iter().map(|v| at(1000.0, v)));
    assert_eq!(got, want);
    let e = refusal(MFLUSH, CompatMode::Hvcc);
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    let set_period = MFLUSH.replace(
        "#X connect 4 0 7 0;\n",
        "#X connect 4 0 7 0;\n#X connect 4 0 1 1;\n",
    );
    let e = refusal(&set_period, CompatMode::Libpd);
    assert!(e.contains(QUEUE_PD_SLOTS_REFUSAL), "{}", e);
}
