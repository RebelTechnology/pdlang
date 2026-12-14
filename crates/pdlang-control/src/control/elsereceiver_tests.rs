//! ELSE's `receiver` with a box wired into it, as the loader keeps it (elsereceiver.rs): a symbol that reaches it
//! once at load, computed or not, binds that name from then, after every creation-time receive in the name's bus,
//! and its creation names reach it only until then; every other input into it is refused. The boxes here are written
//! as the loader writes them (`else/receiver <k> <names> <$0> <n> <args> [<prefix>]`). The renders against libpd
//! running ELSE's C are pdlang-else's `pel_r_*`, `pel_n_rin` and `pel_f_*` rows.
use super::super::*;
use super::{
    ELSE_RECEIVER_INPUT_REFUSAL, ELSE_RECEIVER_REBIND_REFUSAL, ELSE_RECEIVER_UNSET_REFUSAL,
};
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The tone every patch here ends with (boxes `osc~` and `dac~`).
const TONE: &str = "#X obj 500 300 osc~ 440;\n#X obj 500 330 dac~;\n";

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

/// `[loadbang] -> [t b b b]`: its right outlet into `[symbol foo( -> [else/receiver a]` (box 3) `-> [print r]`, the
/// middle into `[7( -> [s foo]`, the left into `[3( -> [s a]`; `[r foo] -> [print before]` made before the receiver
/// and `[r foo] -> [print after]` after it.
const SYM_AT_LOAD: &str = "#X obj 300 20 r foo;\n#X obj 300 50 print before;\n#X obj 20 80 loadbang;\n\
    #X obj 20 110 t b b b;\n#X msg 120 140 symbol foo;\n#X obj 120 170 else/receiver 1 a 1001 0;\n\
    #X obj 120 200 print r;\n#X obj 400 20 r foo;\n#X obj 400 50 print after;\n#X msg 70 140 7;\n\
    #X obj 70 170 s foo;\n#X msg 20 140 3;\n#X obj 20 170 s a;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
    #X connect 3 2 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 3 1 9 0;\n\
    #X connect 9 0 10 0;\n#X connect 3 0 11 0;\n#X connect 11 0 12 0;\n";

#[test]
fn a_symbol_once_at_load_binds_its_name_first_in_the_bus_and_drops_the_creation_name() {
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", SYM_AT_LOAD, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 4800),
            vec!["r: 7", "after: 7", "before: 7"],
            "{:?}",
            m
        );
    }
}

/// `[loadbang] -> [t b b b]`: its right outlet into `[1( -> [s a]`, the middle into a `[symbol foo]` object box
/// into `[else/receiver a]` (box 5) `-> [print r]`, the left into `[2( -> [s a]` and `[3( -> [s foo]`.
const CREATION_BEFORE: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n#X msg 200 80 1;\n\
    #X obj 200 110 s a;\n#X obj 120 80 symbol foo;\n#X obj 120 110 else/receiver 1 a 1001 0;\n\
    #X obj 120 140 print r;\n#X msg 20 80 2;\n#X obj 20 110 s a;\n#X msg 60 80 3;\n#X obj 60 110 s foo;\n\
    #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 1 1 4 0;\n#X connect 4 0 5 0;\n\
    #X connect 5 0 6 0;\n#X connect 1 0 7 0;\n#X connect 7 0 8 0;\n#X connect 1 0 9 0;\n#X connect 9 0 10 0;\n";

#[test]
fn a_creation_name_reaches_the_receiver_before_the_load_bind_and_not_after() {
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", CREATION_BEFORE, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(prints(&q, 4800), vec!["r: 1", "r: 3"], "{:?}", m);
    }
}

/// A name computed at load (`[symbol knob]` into `[makefilename %s-learn]`) into a nameless receiver; a `metro`
/// counts into `[s knob-learn]`.
const COMPUTED: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 symbol knob;\n#X obj 20 80 makefilename %s-learn;\n\
    #X obj 20 110 else/receiver 0 1001 0;\n#X obj 20 140 print got;\n#X obj 300 20 loadbang;\n#X msg 300 50 1;\n\
    #X obj 300 80 metro 10;\n#X obj 300 110 f;\n#X obj 340 110 + 1;\n#X obj 300 140 s knob-learn;\n\
    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n\
    #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 8 1;\n#X connect 8 0 10 0;\n";

#[test]
fn a_name_computed_at_load_binds_the_receiver() {
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", COMPUTED, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 35 / 1000),
            vec!["got: 0", "got: 1", "got: 2", "got: 3"],
            "{:?}",
            m
        );
    }
}

/// Two instances of one module, as the loader expands them (receivers of `$0` 1002 and 1003): each instance's
/// `[symbol pid_x]` names its nameless `[value]` at load, then bangs it, so the shared value counts the instances
/// (0, then 1) into each one's `[makefilename mod-%d] -> [else/receiver]`; a `metro` counts into `[s mod-0]` and,
/// `+ 100`, `[s mod-1]`.
const TWO_INSTANCES: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b b;\n#X obj 200 80 symbol pid_x;\n\
    #X obj 20 110 value;\n#X obj 60 140 + 1;\n#X obj 20 170 makefilename mod-%d;\n\
    #X obj 20 200 else/receiver 0 1002 0;\n#X obj 20 230 print a;\n#X obj 300 80 symbol pid_x;\n\
    #X obj 120 110 value;\n#X obj 160 140 + 1;\n#X obj 120 170 makefilename mod-%d;\n\
    #X obj 120 200 else/receiver 0 1003 0;\n#X obj 120 230 print b;\n#X obj 450 20 loadbang;\n#X msg 450 50 1;\n\
    #X obj 450 80 metro 10;\n#X obj 450 110 f;\n#X obj 490 110 + 1;\n#X obj 450 140 s mod-0;\n\
    #X obj 550 140 + 100;\n#X obj 550 170 s mod-1;\n#X connect 0 0 1 0;\n#X connect 1 3 2 0;\n#X connect 2 0 3 1;\n\
    #X connect 1 2 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n\
    #X connect 6 0 7 0;\n#X connect 1 1 8 0;\n#X connect 8 0 9 1;\n#X connect 1 0 9 0;\n#X connect 9 0 10 0;\n\
    #X connect 10 0 9 0;\n#X connect 9 0 11 0;\n#X connect 11 0 12 0;\n#X connect 12 0 13 0;\n\
    #X connect 14 0 15 0;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n#X connect 17 0 18 0;\n\
    #X connect 18 0 17 1;\n#X connect 17 0 19 0;\n#X connect 17 0 20 0;\n#X connect 20 0 21 0;\n";

#[test]
fn two_instances_bind_the_names_their_shared_load_count_makes() {
    // the second instance's count is the value the first stored: the load's walk takes only the arm of the value's
    // name test that the load's own name decides, so each receiver is named by one count
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", TWO_INSTANCES, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 25 / 1000),
            vec!["a: 0", "b: 100", "a: 1", "b: 101", "a: 2", "b: 102"],
            "{:?}",
            m
        );
    }
}

/// A `-local` receiver of no creation name prefixing what it binds: `[symbol q(` at load, then `[5( -> [s
/// .x1001.0-q]` and `[6( -> [s q]`.
const LOCAL: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n#X msg 100 80 symbol q;\n\
    #X obj 100 110 else/receiver 0 1001 0 .x1001.0-;\n#X obj 100 140 print r;\n#X msg 20 80 5;\n\
    #X obj 20 110 s .x1001.0-q;\n#X msg 60 80 6;\n#X obj 60 110 s q;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n\
    #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 1 1 5 0;\n#X connect 5 0 6 0;\n#X connect 1 0 7 0;\n\
    #X connect 7 0 8 0;\n";

#[test]
fn a_symbol_into_a_local_receiver_is_prefixed() {
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", LOCAL, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(prints(&q, 4800), vec!["r: 5"], "{:?}", m);
    }
}

/// [`SYM_AT_LOAD`]'s receiver with `msg` sent to `foo` after the bind (`[t b b]`'s left outlet into `[<msg>( ->
/// [s foo]`).
fn delivered(msg: &str) -> String {
    format!(
        "#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n#X msg 100 80 symbol foo;\n\
         #X obj 100 110 else/receiver 0 1001 0;\n#X obj 100 140 print r;\n#X msg 20 80 {};\n#X obj 20 110 s foo;\n\
         #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 1 0 5 0;\n\
         #X connect 5 0 6 0;\n{}",
        msg, TONE
    )
}

#[test]
fn a_list_of_none_comes_out_as_a_bang_and_a_list_of_floats_as_it_is() {
    for m in PD_MODES {
        for (msg, want) in [
            ("list", "r: bang"),
            ("list 3 4", "r: 3 4"),
            ("bang", "r: bang"),
        ] {
            let q = build(&pt(&delivered(msg), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
            assert_eq!(prints(&q, 4800), vec![want], "{:?} {}", m, msg);
        }
    }
}

#[test]
fn a_symbol_twice_at_load_or_while_running_is_refused_as_a_rebind() {
    // twice: two `symbol` object boxes, each once at load
    let twice = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n#X obj 20 80 symbol a;\n#X obj 100 80 symbol b;\n\
        #X obj 20 110 else/receiver 0 1001 0;\n#X obj 20 140 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
        #X connect 1 1 2 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    // while running: a `metro`'s `symbol a`
    let rt = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 10;\n#X msg 20 80 symbol a;\n\
        #X obj 20 110 else/receiver 0 1001 0;\n#X obj 20 140 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    for m in PD_MODES {
        for (what, body) in [("twice", twice), ("run time", rt)] {
            let e = refusal(&pt(&format!("{}{}", body, TONE), m));
            assert!(
                e.contains(ELSE_RECEIVER_REBIND_REFUSAL),
                "{:?} {}: {}",
                m,
                what,
                e
            );
            assert!(e.contains("`else/receiver`"), "{}", e);
        }
    }
}

#[test]
fn every_other_message_into_the_inlet_is_refused_and_the_empty_symbol_ignored() {
    for m in PD_MODES {
        for msg in [
            "list foo bar",
            "list foo",
            "clear",
            "bang",
            "learn",
            "forget",
            "deactivate",
            "5",
            "foo",
        ] {
            let body = format!(
                "#X obj 20 20 loadbang;\n#X msg 20 50 {};\n#X obj 20 80 else/receiver 1 a 1001 0;\n\
                 #X obj 20 110 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{}",
                msg, TONE
            );
            let e = refusal(&pt(&body, m));
            assert!(
                e.contains(ELSE_RECEIVER_INPUT_REFUSAL),
                "{:?} {}: {}",
                m,
                msg,
                e
            );
        }
        // `symbol` alone is the empty symbol, which `receiver_proxy_symbol` ignores: the generation passes it, and
        // the box, which nothing names at load, is refused with the inlet left to run time
        let body = format!(
            "#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n#X msg 100 80 symbol;\n\
             #X obj 100 110 else/receiver 1 a 1001 0;\n#X obj 100 140 print r;\n#X msg 20 80 4;\n#X obj 20 110 s a;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 1 0 5 0;\n#X connect 5 0 6 0;\n{}",
            TONE
        );
        let e = refusal(&pt(&body, m));
        assert!(e.contains(ELSE_RECEIVER_UNSET_REFUSAL), "{:?}: {}", m, e);
    }
}

#[test]
fn a_symbol_from_a_receive_is_refused_as_set_at_run_time() {
    // `[r go]` -> `[symbol foo(` -> the receiver: whether the generation reaches it (the name exposed to the host)
    // or not (`er_unset_check`), it is set while the patch runs
    let body = format!(
        "#X obj 20 20 r go;\n#X msg 20 50 symbol foo;\n#X obj 20 80 else/receiver 1 a 1001 0;\n\
         #X obj 20 110 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{}",
        TONE
    );
    for m in PD_MODES {
        let e = refusal(&pt(&body, m));
        assert!(
            e.contains("which is not its one input firing once at load"),
            "{:?}: {}",
            m,
            e
        );
        assert!(e.contains("`else/receiver`"), "{}", e);
    }
}

#[test]
fn the_kept_box_is_read_back_as_the_loader_wrote_it() {
    let p = pt(
        "#X obj 0 0 else/receiver 2 a b 1002 2 7 x .x1002.0-;\n",
        CompatMode::Libpd,
    );
    let b = super::er_box(&p.nodes[0]).expect("a kept box");
    assert_eq!(b.names, vec!["a", "b"]);
    assert_eq!(b.env.zero, 1002);
    assert_eq!(b.env.args, vec!["7", "x"]);
    assert_eq!(b.prefix.as_deref(), Some(".x1002.0-"));
    assert_eq!(
        super::er_bound_name(&p.nodes[0], &b, "$1-$2-$3").unwrap_err(),
        super::super::cerr(
            &p.nodes[0],
            &super::else_receiver_name_refusal("$1-$2-$3", ".x1002.0-7-x-$3")
        )
    );
    assert_eq!(
        super::er_bound_name(&p.nodes[0], &b, "$0-$2").unwrap(),
        ".x1002.0-1002-x"
    );
}
