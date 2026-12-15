//! The load-time fold of a pd-mode nameless `value` (symvals.rs `pd_value_folds`): a `[v]` whose name inlet gets
//! one constant `symbol` once at load shares the empty name's `vcommon` until then and the name's after, and a float
//! sent to the name reaches that `vcommon` first in the bus, once it exists. The renders against libpd are the
//! `pefo_*` rows of the compliance test suite (tests/cases/valfold.mk).
use super::super::*;
use super::PD_VALUE_REBIND_REFUSAL;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let text = format!("#N canvas 0 0 400 300 10;\n{}", body);
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<QueuePlan, String> {
    Ok(ControlPlan::build(&desugar_gui(p))?
        .expect("engaged")
        .queue
        .expect("a run-time queue plan"))
}

/// The plan's prints as `label: atoms` on its reference machine (48 kHz, `samples`), without times.
fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// Two nameless `[v]` named `foo` at load, the second by a later `loadbang`: the first takes the name, `[9( -> [s
/// foo]` sets its `vcommon`, then the second, still on the empty name, is read (Pd: 0).
const TWO_SWITCHES: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n#X msg 160 80 symbol foo;\n\
    #X obj 160 110 v;\n#X msg 90 80 9;\n#X obj 90 110 s foo;\n#X obj 20 170 v;\n#X msg 300 20 symbol foo;\n\
    #X obj 20 200 print read;\n#X obj 20 260 osc~ 440;\n#X obj 20 290 dac~;\n#X obj 300 50 loadbang;\n\
    #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 1;\n#X connect 1 1 4 0;\n#X connect 4 0 5 0;\n\
    #X connect 1 0 6 0;\n#X connect 11 0 7 0;\n#X connect 7 0 6 1;\n#X connect 6 0 8 0;\n#X connect 9 0 10 0;\n";

/// A nameless `[v]` named `foo` at load and no named `value`: a `metro` counter into `[s foo]`, and `[r foo]`
/// (bound at creation, so after the `vcommon` in the bus) bangs the `[v]`: each read sees the float just sent.
const METRO_SEND: &str = "#X obj 20 20 r pin;\n#X obj 20 50 metro 100;\n#X obj 20 80 f;\n#X obj 60 80 + 1;\n\
    #X obj 20 110 s foo;\n#X obj 300 20 loadbang;\n#X msg 300 50 symbol foo;\n#X obj 300 80 v;\n\
    #X obj 300 140 print read;\n#X obj 400 20 r foo;\n#X obj 400 50 t b;\n#X obj 20 260 osc~ 440;\n\
    #X obj 20 290 dac~;\n#X obj 600 20 loadbang;\n#X msg 600 50 1;\n#X obj 600 80 s pin;\n#X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 5 0 6 0;\n\
    #X connect 6 0 7 1;\n#X connect 9 0 10 0;\n#X connect 10 0 7 0;\n#X connect 7 0 8 0;\n\
    #X connect 11 0 12 0;\n#X connect 13 0 14 0;\n#X connect 14 0 15 0;\n";

/// A nameless `[v]` whose `symbol foo` fires twice at load (two outlets of one `trigger`), while `[9( -> [s foo]`
/// sends to the name: the second `symbol` re-binds (Pd: `value_release`, `value_get`, the vcommon at 0 again).
const SET_TWICE: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b b;\n#X msg 160 80 symbol foo;\n\
    #X obj 160 110 v;\n#X msg 90 80 9;\n#X obj 90 110 s foo;\n#X obj 20 200 print read;\n#X obj 20 260 osc~ 440;\n\
    #X obj 20 290 dac~;\n#X connect 0 0 1 0;\n#X connect 1 3 2 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 1;\n\
    #X connect 1 2 4 0;\n#X connect 4 0 5 0;\n#X connect 1 0 3 0;\n#X connect 3 0 6 0;\n#X connect 7 0 8 0;\n";

/// The same `[v]` named while the patch runs: a `metro` fires its `symbol foo` and bangs it, while `[9( -> [s foo]`
/// sends to the name at load.
const SET_AT_RUN_TIME: &str = "#X obj 20 20 loadbang;\n#X obj 20 80 metro 100;\n#X msg 160 110 symbol foo;\n\
    #X obj 160 140 v;\n#X msg 90 80 9;\n#X obj 90 110 s foo;\n#X obj 20 200 print read;\n#X obj 20 260 osc~ 440;\n\
    #X obj 20 290 dac~;\n#X obj 20 50 t b b;\n#X connect 0 0 9 0;\n#X connect 9 1 4 0;\n#X connect 4 0 5 0;\n\
    #X connect 9 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 1 0 3 0;\n#X connect 3 0 6 0;\n\
    #X connect 7 0 8 0;\n";

#[test]
fn a_name_set_twice_or_at_run_time_that_a_send_reaches_stays_refused() {
    for m in PD_MODES {
        for (what, body) in [("twice", SET_TWICE), ("run time", SET_AT_RUN_TIME)] {
            let e = refusal(&pt(body, m));
            assert_eq!(
                e.matches(PD_VALUE_REBIND_REFUSAL).count(),
                1,
                "{:?} {}: {}",
                m,
                what,
                e
            );
        }
    }
}

#[test]
fn a_second_switch_reads_the_empty_name_until_it_takes_its_own() {
    for m in PD_MODES {
        let q = build(&pt(TWO_SWITCHES, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(prints(&q, 4800), vec!["read: 0"], "{:?}", m);
    }
}

#[test]
fn a_float_sent_to_the_name_reaches_the_vcommon_before_a_receive_made_at_creation() {
    for m in PD_MODES {
        let q = build(&pt(METRO_SEND, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 3 / 10 + 100),
            vec!["read: 0", "read: 1", "read: 2", "read: 3"],
            "{:?}",
            m
        );
    }
}

/// A nameless `[value]` named `pid-0` at load by `makefilename pid-%d` of a constant, banged (`count: 0`) and
/// counted up, beside a nameless `[s]` named `pa` at load by `[symbol pa(` that takes a `metro`'s count.
const COMPUTED_VALUE: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n#X msg 200 80 0;\n\
    #X obj 200 110 makefilename pid-%d;\n#X obj 20 140 value;\n#X obj 100 110 + 1;\n#X obj 100 170 print count;\n\
    #X msg 300 80 symbol pa;\n#X obj 300 200 s;\n#X msg 400 80 1;\n#X obj 400 110 metro 10;\n#X obj 400 140 f;\n\
    #X obj 440 140 + 1;\n#X obj 300 240 r pa;\n#X obj 300 270 print a;\n#X obj 20 300 osc~ 440;\n\
    #X obj 20 330 dac~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 1;\n\
    #X connect 1 1 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 0;\n#X connect 4 0 6 0;\n#X connect 1 0 7 0;\n\
    #X connect 7 0 8 1;\n#X connect 1 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 12 0;\n\
    #X connect 12 0 11 1;\n#X connect 11 0 8 0;\n#X connect 13 0 14 0;\n#X connect 15 0 16 0;\n";

/// A nameless `[s]` named `knob-set` at load through `[s $0-sym]` / `[r $0-sym]` into `makefilename %s-set`; a
/// `metro` from a later `loadbang` sends its count through it.
const COMPUTED_SEND: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 symbol knob;\n#X obj 20 80 s \\$0-sym;\n\
    #X obj 200 20 r \\$0-sym;\n#X obj 200 50 makefilename %s-set;\n#X obj 200 110 s;\n#X obj 400 20 loadbang;\n\
    #X msg 400 50 1;\n#X obj 400 80 metro 10;\n#X obj 400 110 f;\n#X obj 440 110 + 1;\n#X obj 20 200 r knob-set;\n\
    #X obj 20 230 print got;\n#X obj 20 300 osc~ 440;\n#X obj 20 330 dac~;\n#X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 1;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
    #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 9 1;\n#X connect 9 0 5 0;\n#X connect 11 0 12 0;\n\
    #X connect 13 0 14 0;\n";

/// [`COMPUTED_SEND`]'s shape with the `metro` started by the first `loadbang` and the name `ch-3` made by
/// `makefilename ch-%d` from the second: the first tick goes out before the name, to the empty one.
const COMPUTED_SEND_LATE: &str = "#X obj 20 20 loadbang;\n#X msg 20 50 1;\n#X obj 20 80 metro 10;\n\
    #X obj 20 110 f;\n#X obj 60 110 + 1;\n#X obj 20 200 s;\n#X obj 200 20 loadbang;\n#X msg 200 50 3;\n\
    #X obj 200 80 makefilename ch-%d;\n#X obj 300 20 r ch-3;\n#X obj 300 50 print got;\n#X obj 20 300 osc~ 440;\n\
    #X obj 20 330 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
    #X connect 4 0 3 1;\n#X connect 3 0 5 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 5 1;\n\
    #X connect 9 0 10 0;\n#X connect 11 0 12 0;\n";

/// A nameless `[v]` named `foo0` twice at load by `makefilename foo%d`, a name `[9( -> [s foo0]` sends to.
const COMPUTED_TWICE: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b b;\n#X msg 160 80 0;\n\
    #X obj 160 110 makefilename foo%d;\n#X obj 160 140 v;\n#X msg 90 80 9;\n#X obj 90 110 s foo0;\n\
    #X obj 20 200 print read;\n#X obj 20 260 osc~ 440;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n\
    #X connect 1 3 2 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 1;\n#X connect 1 2 5 0;\n\
    #X connect 5 0 6 0;\n#X connect 1 0 4 0;\n#X connect 4 0 7 0;\n#X connect 8 0 9 0;\n";

/// The same `[v]` named by `makefilename foo%d` of a `metro`'s count (`mod 2`) and banged while the patch runs,
/// `[9( -> [s foo0]` at load.
const COMPUTED_AT_RUN_TIME: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n#X obj 20 80 metro 10;\n\
    #X obj 20 110 f;\n#X obj 60 110 + 1;\n#X obj 20 140 makefilename foo%d;\n#X obj 20 170 v;\n#X msg 200 80 9;\n\
    #X obj 200 110 s foo0;\n#X obj 20 260 osc~ 440;\n#X obj 20 290 dac~;\n#X obj 20 125 mod 2;\n\
    #X connect 0 0 1 0;\n#X connect 1 1 7 0;\n#X connect 7 0 8 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
    #X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 11 0;\n#X connect 11 0 5 0;\n#X connect 5 0 6 1;\n\
    #X connect 2 0 6 0;\n#X connect 9 0 10 0;\n";

/// A nameless `[s]` named `lp` once at load, then a bang through it into `[r lp]`, which sends into it again (Pd's
/// "stack overflow"), and the same loop through `[s lp]`.
const LOOP_FOLDED: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol lp;\n#X msg 0 0 bang;\n\
    #X obj 0 0 s;\n#X obj 0 0 r lp;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
    #X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 5 0 4 0;\n\
    #X connect 6 0 7 0;\n";
const LOOP_NAMED: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol lp;\n#X msg 0 0 bang;\n\
    #X obj 0 0 s lp;\n#X obj 0 0 r lp;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
    #X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 4 0;\n#X connect 6 0 7 0;\n";

#[test]
fn a_value_and_a_send_named_once_at_load_by_computed_names_are_no_switches() {
    for m in PD_MODES {
        let q = build(&pt(COMPUTED_VALUE, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 25 / 1000 + 100),
            vec!["count: 0", "a: 0", "a: 1", "a: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_send_named_at_load_through_a_receive_and_makefilename_sends_to_that_name() {
    for m in PD_MODES {
        let q = build(&pt(COMPUTED_SEND, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 25 / 1000 + 100),
            vec!["got: 0", "got: 1", "got: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_message_through_a_folded_send_before_its_name_goes_nowhere() {
    for m in PD_MODES {
        let q = build(&pt(COMPUTED_SEND_LATE, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 25 / 1000 + 100),
            vec!["got: 1", "got: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_computed_name_set_twice_at_load_or_at_run_time_stays_refused() {
    for m in PD_MODES {
        for (what, body) in [
            ("twice", COMPUTED_TWICE),
            ("run time", COMPUTED_AT_RUN_TIME),
        ] {
            let e = refusal(&pt(body, m));
            assert_eq!(
                e.matches(PD_VALUE_REBIND_REFUSAL).count(),
                1,
                "{:?} {}: {}",
                m,
                what,
                e
            );
        }
    }
}

#[test]
fn a_send_named_once_at_load_into_its_own_receive_runs_as_the_named_send() {
    for m in PD_MODES {
        let named = build(&pt(LOOP_NAMED, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        let folded = build(&pt(LOOP_FOLDED, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        let want = prints(&named, 4800);
        assert!(!want.is_empty(), "{:?}", m);
        assert_eq!(prints(&folded, 4800), want, "{:?}", m);
    }
}
