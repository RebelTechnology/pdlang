use super::*;
use pdlang_front::ids::NodeId;
// These tests check hvcc's output, so they parse in hvcc mode explicitly.
use crate::pdparse::parse_patch_hvcc as parse_patch;

fn tplan(pd: &str) -> TimedPlan {
    // The TIMED path alone (a patch whose receives have in-patch senders is taken by the run-time queue first
    // by `ControlPlan::build`, which gives it host input; this module tests the timed schedule).
    let p = ControlPlan::build_mode(&parse_patch(pd).expect("parses"), true)
        .expect("lowers")
        .expect("engaged");
    p.timed.expect("a timed plan")
}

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

fn up(name: &str) -> String {
    std::fs::read_to_string(hvcc_path(&format!("tests/pd/control/{name}")))
        .expect("hvcc test patch")
}

/// A fixture of this crate's `testdata/`.
fn ev(name: &str) -> String {
    std::fs::read_to_string(format!("{}/testdata/{}", env!("CARGO_MANIFEST_DIR"), name))
        .expect("evidence patch")
}

/// A probe of `fm7`, a fixture of pdlang-codegen (whose `lower/fm7_tests.rs` reads it too).
fn fm7(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../pdlang-codegen/testdata/fm7/probes/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .expect("fm7 probe")
}

/// The compliance suite's hvcc-mode refusal patch `name` (`tests/patches/hvrefused/`, also its `refused` rows).
fn hvrefused(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/patches/hvrefused/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        name
    ))
    .expect("hvrefused patch")
}

/// (ts, label, atoms-as-text) of the reference trace.
fn tr(p: &TimedPlan, sr: f64, horizon: u64) -> Vec<(u32, String, String)> {
    p.trace_at(sr, horizon)
        .into_iter()
        .map(|(ts, l, v)| {
            let t: Vec<String> = v
                .iter()
                .map(|a| match a {
                    TVal::Bang => "bang".to_string(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            (ts, l, t.join(" "))
        })
        .collect()
}

fn row(ts: u32, l: &str, a: &str) -> (u32, String, String) {
    (ts, l.to_string(), a.to_string())
}

/// hvcc's switchcase key -- element 1 after a leading `symbol` (a symbol, or a float whose
/// bits are its hash), else element 0; a lone `symbol` has none (hvcc asserts).
#[test]
fn b79_switchcase_key() {
    let sy = |s: &str| MAtom::Sym(s.to_string());
    let hs = f32::from_bits(hv_hash_str("symbol"));
    assert_eq!(switchcase_key(&[]), None);
    assert_eq!(switchcase_key(&[MAtom::Stop]), Some(Some(&MAtom::Stop)));
    assert_eq!(
        switchcase_key(&[sy("symbol"), MAtom::Stop]),
        Some(Some(&MAtom::Stop))
    );
    assert_eq!(
        switchcase_key(&[MAtom::F(hs), MAtom::Stop]),
        Some(Some(&MAtom::Stop))
    );
    assert_eq!(switchcase_key(&[sy("symbol")]), Some(None));
    assert_eq!(
        switchcase_key(&[sy("dog"), MAtom::Stop]),
        Some(Some(&sy("dog")))
    );
    let n = parse_patch("#N canvas 0 0 10 10 10;\n#X obj 0 0 delay 5;\n")
        .expect("parses")
        .nodes[0]
        .clone();
    assert!(del_is_stop(&n, &[sy("symbol"), MAtom::Stop], false).unwrap());
    assert!(!del_is_stop(&n, &[sy("symbol"), sy("dog")], false).unwrap());
    assert!(!del_is_stop(&n, &[sy("symbol"), MAtom::F(7.0)], false).unwrap());
    assert!(!del_is_stop(&n, &[MAtom::Bang], false).unwrap());
    let e = del_is_stop(&n, &[sy("symbol")], false).unwrap_err();
    assert!(e.text().contains(DEL_LONE_SYMBOL_REFUSAL), "{}", e);
    let e = del_is_stop(&n, &[MAtom::F(hs)], false).unwrap_err();
    assert!(e.text().contains(DEL_LONE_SYMBOL_REFUSAL), "{}", e);
    // The pd modes: Pd's `stop` method only; a float of the hash's bits is a float.
    assert!(del_is_stop(&n, &[MAtom::Stop], true).unwrap());
    assert!(!del_is_stop(&n, &[MAtom::F(hs)], true).unwrap());
    assert!(!del_is_stop(&n, &[MAtom::F(hs), MAtom::Stop], true).unwrap());
    assert!(!del_is_stop(&n, &[MAtom::Bang], true).unwrap());
}

/// `[symbol stop(` into a pending `delay` cancels it (stop case), on the timed table (del18's
/// shape, probe p71a) and the static schedule alike; `symbol dog` / `symbol 7` take the default (clear +
/// reschedule, the time unchanged: element 0 is not a float), probe p71b.
#[test]
fn b79_symbol_stop_into_delay() {
    let trace = |pd: &str| -> Vec<(u32, String, String)> {
        let p = ControlPlan::build(&parse_patch(pd).expect("parses"))
            .expect("lowers")
            .expect("engaged");
        tr(p.timed.as_ref().expect("a timed plan"), 48000.0, 4096)
    };
    assert_eq!(
        trace(&fm7("p71a_del_symstop_same_instant.pd")),
        vec![row(144, "E", "bang")]
    );
    assert_eq!(
        trace(&fm7("p71b_del_symdog_sym7_retrigger.pd")),
        vec![row(1200, "D", "bang"), row(2400, "D", "bang")]
    );
    let p = ControlPlan::build_mode(
        &parse_patch(&fm7("p71a_del_symstop_same_instant.pd")).expect("parses"),
        false,
    );
    if let Ok(Some(p)) = p {
        let live: Vec<usize> = p.dispatches.iter().map(|d| d.del_node.index()).collect();
        assert!(
            !live.contains(&4),
            "the static schedule cancels delay 10: {:?}",
            live
        );
    }
}

/// The event table of test-delay.pd: re-trigger + stop of `delay 10`, a float
/// into `delay 5` sets the delay, a right-inlet float into `del 5`.
#[test]
fn event_table_test_delay() {
    let p = tplan(&up("test-delay.pd"));
    assert_eq!(
        tr(&p, 48000.0, 1024),
        vec![
            row(384, "print", "first"),
            row(480, "print", "second"),
            row(720, "print", "third")
        ]
    );
    assert!(p.has_print());
    assert!(p.leaves.len() <= MAX_TIMED_LEAVES);
}

/// Equal timestamps are FIFO by insertion (HvMessageQueue.c): three `del 10`
/// scheduled on one sample fire in insertion order, and a `del 0` scheduled
/// during the first one runs after all three (probe t1).
#[test]
fn fifo_ties_t1() {
    let p = tplan(&ev("timedmodel/probes/t1_del_same_sample_fifo.pd"));
    assert_eq!(
        tr(&p, 48000.0, 1024),
        vec![
            row(1, "print", "E"),
            row(480, "print", "A"),
            row(480, "print", "B"),
            row(480, "print", "C"),
            row(480, "print", "D")
        ]
    );
}

/// ms -> samples is `(hv_uint32_t)(fmaxf(0,ms) * sr / 1000.0)`: truncated, per
/// term; `del 0.03` = 1.44 -> 1 sample; a sum of truncations can differ from
/// the truncation of the sum, which flips the FIFO order with the sample rate.
#[test]
fn ms_to_samples_truncation_and_sr_dependent_order() {
    assert_eq!(ms2samples(0.03, 48000.0), 1);
    assert_eq!(ms2samples(2.51, 48000.0), 120);
    assert_eq!(ms2samples(5.0, 44100.0), 220);
    assert_eq!(ms2samples(-3.0, 48000.0), 0);
    assert_eq!(ts_eval(&[5.0, 5.0], 44100.0), 440);
    assert_eq!(ts_eval(&[10.0], 44100.0), 441);
    let p = tplan(&ev("ctltimed/probes/c6_sr_dependent_order.pd"));
    assert!(p.leaves.len() >= 2, "the order is sr-dependent: a guard");
    assert_eq!(
        tr(&p, 48000.0, 1024),
        vec![
            row(240, "print", "5"),
            row(480, "print", "ten"),
            row(480, "print", "twice")
        ]
    );
    let t44 = tr(&p, 44100.0, 1024);
    assert_eq!(t44[1], row(440, "print", "twice"));
    assert_eq!(t44[2], row(441, "print", "ten"));
    // timer at 44.1 kHz: (float) 220 / ((float) 44100 / 1000), f32.
    assert_eq!(
        timer_value(220, None, 44100.0),
        220.0f32 / (44100.0f32 / 1000.0)
    );
    assert_eq!(t44[0].2, format!("{}", 220.0f32 / (44100.0f32 / 1000.0)));
}

/// Cancellation: `del` re-trigger / `stop`, `pipe` `clear` / `flush` (slot order,
/// re-stamped to now), a right-inlet change before a re-trigger.
#[test]
fn cancellation_retrigger_stop_clear_flush() {
    let c1 = tplan(&ev("ctltimed/probes/c1_del_retrigger_rightinlet.pd"));
    assert_eq!(
        tr(&c1, 48000.0, 1024),
        vec![
            row(192, "print", "D"),
            row(336, "print", "B"),
            row(672, "print", "A")
        ]
    );
    let t3 = tplan(&ev("timedmodel/probes/t3_pipe_pending_flush_slots.pd"));
    assert_eq!(
        tr(&t3, 48000.0, 1024),
        vec![
            row(96, "print", "1"),
            row(96, "print", "2 7"),
            row(96, "print", "9"),
            row(288, "print", "5")
        ]
    );
    let c2 = tplan(&ev("ctltimed/probes/c2_pipe_clear_between.pd"));
    assert_eq!(
        tr(&c2, 48000.0, 100 * 1024),
        vec![
            row(144, "print", "1"),
            row(144, "print", "foo 5"),
            row(1200, "print", "4")
        ]
    );
}

/// The horizon: an event at or past the processed sample count is not in the
/// trace (test-pipe: 1 iteration prints only the flushed `100`).
#[test]
fn horizon_bounds_the_trace() {
    let p = tplan(&up("test-pipe.pd"));
    assert_eq!(tr(&p, 48000.0, 1024), vec![row(0, "print", "100")]);
    assert_eq!(
        tr(&p, 48000.0, 100 * 1024),
        vec![
            row(0, "print", "100"),
            row(48000, "print", "1 500"),
            row(52800, "print", "-200")
        ]
    );
    assert_eq!(
        tr(&p, 48000.0, 48000).len(),
        1,
        "ts 48000 needs 48001 samples"
    );
    assert_eq!(tr(&p, 48000.0, 48001).len(), 2);
    let t = tplan(&up("test-timer.pd"));
    assert_eq!(
        tr(&t, 48000.0, 20 * 1024),
        vec![
            row(3312, "print", "69"),
            row(10272, "print", "214"),
            row(16560, "print", "345")
        ]
    );
}

/// Guards that hold for EVERY sample rate are decided at compile time; only
/// an undecidable one forks.
#[test]
fn decide_le_rules() {
    let none: Vec<(TsExpr, TsExpr, bool)> = Vec::new();
    assert_eq!(decide_le(&[], &[5.0], &none).2, Some(true));
    assert_eq!(decide_le(&[5.0], &[5.0, 3.0], &none).2, Some(true));
    assert_eq!(decide_le(&[3.0, 4.0], &[5.0, 4.0], &none).2, Some(true));
    assert_eq!(decide_le(&[10.0], &[5.0], &none).2, None);
    assert_eq!(decide_le(&[5.0, 5.0], &[10.0], &none).2, None);
    let asm = vec![(vec![10.0f32], vec![5.0f32], false)];
    assert_eq!(decide_le(&[10.0], &[5.0], &asm).2, Some(false));
}

/// metro / control line / a self-rearming del get the NEW run-time-queue
/// diagnostic; a timer into a binop and the other timed-only forms are refused.
#[test]
fn timed_refusals() {
    // What needs the run-time queue lowers there (queue_tests).
    for f in ["test-metro.pd", "test-line.pd"] {
        let p = ControlPlan::build(&parse_patch(&up(f)).unwrap())
            .unwrap()
            .unwrap();
        assert!(p.timed.is_none() && p.queue.is_some(), "{}", f);
    }
    for f in ["r03_self_rearming_del.pd", "r05_flush_reenters_pipe.pd"] {
        let pd = ev(&format!("ctltimed/herr/{}", f));
        let p = ControlPlan::build(&parse_patch(&pd).unwrap())
            .unwrap()
            .unwrap();
        assert!(p.queue.is_some(), "{}", f);
    }
    for (f, want) in [
        ("r06_ts_2pow32.pd", TIMED_TS_REFUSAL),
        ("r07_timer_into_binop.pd", TIMED_TIMER_OUT),
        ("r08_timer_arg.pd", TIMED_TIMER_ARGS),
        ("r09_pipe_two_args.pd", TIMED_PIPE_ARGS),
        ("r10_del_overflow_inf.pd", TIMED_MS_REFUSAL),
    ] {
        let pd = hvrefused(f);
        let e = ControlPlan::build(&parse_patch(&pd).unwrap()).unwrap_err();
        assert!(e.text().contains(want), "{}: {}", f, e);
    }
}

/// The retired corpus-errors shapes (and a `,` message in a dispatch) lower on
/// the timed path with the trace hvcc printed (ctltimed/retired/*.golden.txt).
#[test]
fn retired_shapes_lower() {
    for (f, want) in [
        (
            "retired/herr39_e01_print_after_del.pd",
            vec![row(480, "late", "bang")],
        ),
        (
            "retired/herr39_e05_print_retrigger_del.pd",
            vec![row(96, "again", "bang"), row(96, "again", "bang")],
        ),
        (
            "retired/ctl41_e03_send_from_del.pd",
            vec![row(240, "print", "bang")],
        ),
        (
            "retired/ctl42_e01_unop_from_del.pd",
            vec![row(48, "print", "1")],
        ),
        (
            "retired/ctl42_e09_number_obj_from_del.pd",
            vec![row(48, "print", "2")],
        ),
        (
            "retired/herr43_e01_value_from_del.pd",
            vec![row(48, "print", "bang")],
        ),
        (
            "retired/herr44_e01_list_from_del.pd",
            vec![row(48, "print", "1 2")],
        ),
        (
            "probes/c7_comma_msg_in_del_dispatch.pd",
            vec![row(48, "print", "1"), row(48, "print", "2")],
        ),
    ] {
        let p = tplan(&ev(&format!("ctltimed/{}", f)));
        assert_eq!(tr(&p, 48000.0, 1024), want, "{}", f);
    }
}

/// A patch the static schedule lowers keeps its static plan (no timed plan).
#[test]
fn static_patches_keep_the_static_plan() {
    let line = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 del 5;\n\
                    #X msg 10 70 1 10;\n#X obj 10 100 line~;\n#X obj 10 130 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 4 0;\n";
    let p = ControlPlan::build(&parse_patch(line).unwrap())
        .unwrap()
        .unwrap();
    assert!(p.timed.is_none());
    assert_eq!(p.dispatches.len(), 1);
}

/// A timed plan of `pd` under `compat` (the timed path alone, as [`tplan`]).
fn tplan_in(pd: &str, compat: crate::pdparse::CompatMode) -> TimedPlan {
    let mut p = crate::pdparse::parse_patch(pd).expect("parses");
    p.compat = compat;
    ControlPlan::build_mode(&p, true)
        .expect("lowers")
        .expect("engaged")
        .timed
        .expect("a timed plan")
}

/// A schedule into a `__delay` with all 8 slots taken: hvcc mode drops it, as hvcc's `__delay` built without asserts
/// does (HvControlDelay.c:51-62), and names the box for the `delay-pool-cap` warning; the pd modes keep every pending
/// message, as Pd's `pipe` does. r04 sends 9 messages into `pipe 5` at once. pi22 (`pipe 10`, 8 messages at 0..7 ms,
/// 8 more at 20..27 ms) has all 16 pending only on the orderings of a sample rate so low that every delay rounds to
/// 0 samples; with those, the tree over every sr > 0 exceeds the leaf bound, so it is tabulated under the
/// sample-rate floor, where at most 8 are pending: no drop, no warning, all 16 in every mode.
#[test]
fn full_delay_drops_in_hvcc_and_keeps_in_pd() {
    use crate::pdparse::CompatMode;
    let r04 = ev("ctltimed/herr/r04_nine_pending_pipe.pd");
    let pi22 = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/forms-probes/probes/f72_pi22.pd"
    ))
    .expect("pi22 probe");
    let vals = |p: &TimedPlan| -> Vec<(u32, String)> {
        tr(p, 48000.0, 1 << 20)
            .into_iter()
            .map(|(ts, _, v)| (ts, v))
            .collect()
    };
    let ramp = |n: u32, ts: &dyn Fn(u32) -> u32| -> Vec<(u32, String)> {
        (1..=n).map(|k| (ts(k), k.to_string())).collect()
    };
    let h = tplan_in(&r04, CompatMode::Hvcc);
    assert_eq!(vals(&h), ramp(8, &|_| 240));
    assert_eq!(h.capped, vec![(NodeId::new(11), "pipe".to_string())]);
    let w = h.capped_warnings();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].name, crate::control::warn::DELAY_POOL_CAP);
    assert_eq!(w[0].node, Some(NodeId::new(11)));
    assert!(
        w[0].text.starts_with("control: `pipe` (node 11): "),
        "{}",
        w[0].text
    );
    // pi22's outputs at 48 kHz: 10..17 ms and 30..37 ms.
    let at = |k: u32| {
        if k <= 8 {
            480 + 48 * (k - 1)
        } else {
            1440 + 48 * (k - 9)
        }
    };
    let h = tplan_in(&pi22, CompatMode::Hvcc);
    assert_eq!(vals(&h), ramp(16, &at));
    assert_eq!(h.sr_floor, Some(TIMED_SR_FLOOR_HZ));
    assert!(h.capped.is_empty());
    assert!(h.leaves.iter().all(|l| l.len() == 16));
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = tplan_in(&r04, m);
        assert_eq!(vals(&p), ramp(9, &|_| 240), "{:?}", m);
        assert!(p.capped.is_empty() && p.capped_warnings().is_empty());
        let p = tplan_in(&pi22, m);
        assert_eq!(vals(&p), ramp(16, &at), "{:?}", m);
        assert!(p.leaves.iter().all(|l| l.len() == 16), "{:?}", m);
        assert!(p.capped.is_empty());
    }
}

/// The compliance suite's `pdtimed` patch `name` (`tests/patches/pdtimed/`, also its rows).
fn pdtimed(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/patches/pdtimed/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        name
    ))
    .expect("pdtimed patch")
}

/// The delay-time limits of the timed path by mode. hvcc mode refuses every non-finite time and a timestamp that can
/// reach 2^32 samples with hvcc's reasons; libpd / pdlang mode takes Pd's `delay` (a +inf time never fires, -inf is
/// 0, NaN is refused) and `pipe` (NaN and -inf are 0, +inf is refused) and gives the 2^32 bound the timed table's
/// own reason.
#[test]
fn timed_delay_limits_by_mode() {
    use super::timed::{
        timed_ms_ok_m, TIMED_MS_NAN_PD_REFUSAL, TIMED_PIPE_INF_PD_REFUSAL, TIMED_TS_PD_REFUSAL,
    };
    use crate::pdparse::CompatMode;
    let build_in = |pd: &str, m: CompatMode| {
        let mut p = crate::pdparse::parse_patch(pd).expect("parses");
        p.compat = m;
        ControlPlan::build(&p)
    };
    let ts = pdtimed("pdtimed_tsbound.pd");
    let inf = pdtimed("pdtimed_delinfmsg.pd");
    let pipe = pdtimed("pdtimed_pipeinf.pd");
    let e = build_in(&ts, CompatMode::Hvcc).unwrap_err();
    assert!(e.text().contains(TIMED_TS_REFUSAL), "{}", e);
    let e = build_in(&inf, CompatMode::Hvcc).unwrap_err();
    assert!(e.text().contains(TIMED_MS_REFUSAL), "{}", e);
    assert!(build_in(&pipe, CompatMode::Hvcc).is_ok());
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = build_in(&ts, m).unwrap_err();
        assert!(
            e.text().contains(TIMED_TS_PD_REFUSAL) && !e.text().contains("hvcc"),
            "{:?}: {}",
            m,
            e
        );
        let e = build_in(&pipe, m).unwrap_err();
        assert!(
            e.text().contains(TIMED_PIPE_INF_PD_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
        // The `1e+39` message never fires, nor do the two bangs that re-arm it; the `7` at 40 ms fires at 47 ms.
        let p = tplan_in(&inf, m);
        let got: Vec<(u32, String)> = tr(&p, 48000.0, 48000)
            .into_iter()
            .map(|(t, l, _)| (t, l))
            .collect();
        let want: Vec<(u32, String)> = [(240, "a"), (1920, "b"), (2256, "x")]
            .iter()
            .map(|(t, l)| (*t, l.to_string()))
            .collect();
        assert_eq!(got, want, "{:?}", m);
        // A `1e+39` creation time: the bangs at 5 and 10 ms never fire; the `7` at 40 ms fires at 47 ms.
        let p = tplan_in(&pdtimed("pdtimed_delinfarg.pd"), m);
        let got: Vec<(u32, String)> = tr(&p, 48000.0, 48000)
            .into_iter()
            .map(|(t, l, _)| (t, l))
            .collect();
        assert_eq!(got, want, "{:?}", m);
    }
    let e = build_in(&pdtimed("pdtimed_delinfarg.pd"), CompatMode::Hvcc).unwrap_err();
    assert!(e.text().contains(TIMED_MS_REFUSAL), "{}", e);
    let pd = crate::pdparse::parse_patch(&inf).unwrap();
    let mut hv = pd.clone();
    hv.compat = CompatMode::Hvcc;
    let del = pd.nodes.iter().find(|n| n.name == "del").unwrap();
    let mut pipe_n = del.clone();
    pipe_n.name = "pipe".to_string();
    for ms in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        for n in [del, &pipe_n] {
            let e = timed_ms_ok_m(&hv, n, ms).unwrap_err();
            assert!(
                e.text().contains(TIMED_MS_REFUSAL),
                "{} {}: {}",
                n.name,
                ms,
                e
            );
        }
    }
    assert!(timed_ms_ok_m(&pd, del, f32::INFINITY).is_ok());
    assert!(timed_ms_ok_m(&pd, del, f32::NEG_INFINITY).is_ok());
    let e = timed_ms_ok_m(&pd, del, f32::NAN).unwrap_err();
    assert!(e.text().contains(TIMED_MS_NAN_PD_REFUSAL), "{}", e);
    assert!(timed_ms_ok_m(&pd, &pipe_n, f32::NAN).is_ok());
    assert!(timed_ms_ok_m(&pd, &pipe_n, f32::NEG_INFINITY).is_ok());
    let e = timed_ms_ok_m(&pd, &pipe_n, f32::INFINITY).unwrap_err();
    assert!(e.text().contains(TIMED_PIPE_INF_PD_REFUSAL), "{}", e);
}
