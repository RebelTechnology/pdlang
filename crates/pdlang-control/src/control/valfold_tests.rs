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
        Err(e) => e,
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
