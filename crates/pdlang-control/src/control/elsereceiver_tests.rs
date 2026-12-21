//! ELSE's `receiver` with a box wired into it, as the loader keeps it (elsereceiver.rs): a symbol or a list of one or
//! two names that reaches it, computed or not, at load or while the patch runs, binds those names from then, first in
//! each name's bus, and its creation names reach it only until then; the empty symbol is ignored; `clear` unbinds its
//! names and `bang` sends them out; `learn` makes it take the next sender's ping, re-binding it to the sender's first
//! name; a list ELSE posts an error for and every other input are refused. The boxes here are written as the loader
//! writes them (`else/receiver <k> <names> <$0> <n> <args> [<prefix>]`, a sender as `[t a b]` into its ping, a
//! `[symbol <first name>(` into `[s .x-link]`, and its `[s]`). The renders against libpd running ELSE's C are
//! pdlang-else's `pel_r_*`, `pel_rl_*`, `pel_lr_*`, `pel_g_*`, `pel_n_rin` and `pel_f_*` rows.
use super::super::*;
use super::{
    ELSE_RECEIVER_INPUT_REFUSAL, ELSE_RECEIVER_OPEN_REFUSAL, ELSE_RECEIVER_SET_CAP_REFUSAL,
    ELSE_RECEIVER_VALUE_SHARED_REFUSAL,
};
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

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
        Err(e) => e.into_text(),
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

/// `[loadbang] -> [t b b b]`: its right outlet into `[symbol a( -> [else/receiver]` (box 4), the middle into `[symbol
/// b(` into it too, the left into `[5( -> [s a]` and `[6( -> [s b]`.
const TWICE: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n#X msg 200 80 symbol a;\n\
    #X msg 120 80 symbol b;\n#X obj 120 110 else/receiver 0 1001 0;\n#X obj 120 140 print got;\n#X msg 20 80 5;\n\
    #X obj 20 110 s a;\n#X msg 60 80 6;\n#X obj 60 110 s b;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n\
    #X connect 1 1 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 1 0 6 0;\n\
    #X connect 6 0 7 0;\n#X connect 1 0 8 0;\n#X connect 8 0 9 0;\n";

#[test]
fn a_symbol_twice_at_load_binds_the_last_name() {
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", TWICE, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(prints(&q, 4800), vec!["got: 6"], "{:?}", m);
    }
}

/// `[else/receiver a]` (box 5) `-> [print got]` re-bound to `b` while the patch runs (`[loadbang] -> [delay 5] -> [s
/// go]`, `[r go] -> [symbol b(` into it); a `metro 2` counts into `[t f f]`, its right outlet `[+ 100] -> [s b]`, its
/// left `[s a]`; `[r b] -> [print plain]` is created after the receiver.
const RUN_TIME: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 delay 5;\n#X obj 20 80 s go;\n#X obj 120 20 r go;\n\
    #X msg 120 50 symbol b;\n#X obj 120 80 else/receiver 1 a 1001 0;\n#X obj 120 110 print got;\n\
    #X obj 300 20 loadbang;\n#X obj 300 50 metro 2;\n#X obj 300 80 f;\n#X obj 340 80 + 1;\n#X obj 300 110 t f f;\n\
    #X obj 340 140 + 100;\n#X obj 340 170 s b;\n#X obj 300 170 s a;\n#X obj 450 20 r b;\n\
    #X obj 450 50 print plain;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
    #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 9 1;\n\
    #X connect 9 0 11 0;\n#X connect 11 1 12 0;\n#X connect 12 0 13 0;\n#X connect 11 0 14 0;\n\
    #X connect 15 0 16 0;\n";

#[test]
fn a_symbol_while_running_rebinds_the_receiver_first_in_the_new_names_bus() {
    // before the re-bind at 5 ms the receiver gets `a` and the plain receive `b`; after it the receiver is at the
    // head of `b`'s bind list (`pd_bind`), though created before the plain receive, and `a` no longer reaches it
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", RUN_TIME, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 7 / 1000),
            vec![
                "plain: 100",
                "got: 0",
                "plain: 101",
                "got: 1",
                "plain: 102",
                "got: 2",
                "got: 103",
                "plain: 103"
            ],
            "{:?}",
            m
        );
    }
}

/// `[symbol(` (the empty symbol) at load into `[else/receiver a]` (box 2) `-> [print got]`; a `metro 10` counts into
/// `[s a]`.
const EMPTY: &str = "#X obj 20 20 loadbang;\n#X msg 20 50 symbol;\n#X obj 20 80 else/receiver 1 a 1001 0;\n\
    #X obj 20 110 print got;\n#X obj 300 20 loadbang;\n#X msg 300 50 1;\n#X obj 300 80 metro 10;\n#X obj 300 110 f;\n\
    #X obj 340 110 + 1;\n#X obj 300 140 s a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
    #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 7 1;\n\
    #X connect 7 0 9 0;\n";

#[test]
fn the_empty_symbol_leaves_the_creation_name_bound() {
    for m in PD_MODES {
        let q = build(&pt(&format!("{}{}", EMPTY, TONE), m))
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 25 / 1000),
            vec!["got: 0", "got: 1", "got: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_symbol_from_a_set_past_the_cap_is_refused_as_open() {
    // `aa`, `bb` and `x0` .. `x4095` (a `metro`'s count into `[makefilename x%d]`): more than 4096 ids
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                #X obj 0 0 mod 4096;\n#X obj 0 0 t f f;\n#X obj 0 0 sel 0 1;\n#X msg 0 0 symbol aa;\n\
                #X msg 0 0 symbol bb;\n#X obj 0 0 makefilename x%d;\n#X obj 0 0 else/receiver 0 1001 0;\n\
                #X obj 0 0 print r;\n#X obj 0 0 s x1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n\
                #X connect 6 0 7 0;\n#X connect 6 1 8 0;\n#X connect 6 2 9 0;\n#X connect 7 0 10 0;\n\
                #X connect 8 0 10 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n#X connect 5 0 12 0;\n";
    for m in PD_MODES {
        let e = refusal(&pt(&format!("{}{}", body, TONE), m));
        assert!(e.contains(ELSE_RECEIVER_OPEN_REFUSAL), "{:?}: {}", m, e);
        assert!(e.contains("`else/receiver`"), "{}", e);
    }
}

/// Receivers `[else/receiver <recvs[i]>] -> [print r<i+1>]` (boxes `2i`, `2i + 1`); per `(ms, i, msg)` of `ctl` a
/// `[loadbang] -> [delay ms] -> [<msg>(` into receiver `i` (`ms` 0: the loadbang straight into the message box); a
/// `metro 10` counts from 0 into `[s c]`.
fn rebinds(recvs: &[&str], ctl: &[(u32, usize, &str)]) -> String {
    let mut boxes = Vec::new();
    let mut wires = Vec::new();
    for (i, r) in recvs.iter().enumerate() {
        boxes.push(format!("#X obj 20 20 else/receiver {};", r));
        boxes.push(format!("#X obj 20 50 print r{};", i + 1));
        wires.push((2 * i, 2 * i + 1, 0));
    }
    let lb = boxes.len();
    boxes.push("#X obj 200 20 loadbang;".to_string());
    for (ms, i, msg) in ctl {
        let from = if *ms == 0 {
            lb
        } else {
            boxes.push(format!("#X obj 200 50 delay {};", ms));
            wires.push((lb, boxes.len() - 1, 0));
            boxes.len() - 1
        };
        boxes.push(format!("#X msg 200 80 {};", msg));
        let k = boxes.len() - 1;
        wires.extend([(from, k, 0), (k, 2 * i, 0)]);
    }
    let m = boxes.len();
    for b in [
        "#X obj 400 20 metro 10;",
        "#X obj 400 50 f;",
        "#X obj 440 50 + 1;",
        "#X obj 400 80 s c;",
    ] {
        boxes.push(b.to_string());
    }
    wires.extend([
        (lb, m, 0),
        (m, m + 1, 0),
        (m + 1, m + 2, 0),
        (m + 2, m + 1, 1),
        (m + 1, m + 3, 0),
    ]);
    let mut text = boxes.join("\n");
    for (a, b, i) in wires {
        text.push_str(&format!("\n#X connect {} 0 {} {};", a, b, i));
    }
    format!("{}\n{}", text, TONE)
}

/// [`rebinds`]' prints for the first `ms` milliseconds, in both pd modes (the same in each).
fn rebinds_prints(recvs: &[&str], ctl: &[(u32, usize, &str)], ms: u64) -> Vec<String> {
    let mut seen: Option<Vec<String>> = None;
    for m in PD_MODES {
        let q = build(&pt(&rebinds(recvs, ctl), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        let v = prints(&q, 48 * ms);
        if let Some(s) = &seen {
            assert_eq!(&v, s, "{:?}", m);
        }
        seen = Some(v);
    }
    seen.expect("two modes")
}

/// Two receivers created `x` and `y`.
const XY: [&str; 2] = ["1 x 1001 0", "1 y 1001 0"];

#[test]
fn two_receivers_rebound_onto_one_name_get_its_messages_newest_bind_first_in_either_order() {
    // Pd's `pd_bind` puts each bind at the head of `c`'s bind list, whatever the boxes' creation order
    let got = rebinds_prints(&XY, &[(15, 0, "symbol c"), (35, 1, "symbol c")], 55);
    assert_eq!(
        got,
        vec!["r1: 2", "r1: 3", "r2: 4", "r1: 4", "r2: 5", "r1: 5"]
    );
    let got = rebinds_prints(&XY, &[(15, 1, "symbol c"), (35, 0, "symbol c")], 55);
    assert_eq!(
        got,
        vec!["r2: 2", "r2: 3", "r1: 4", "r2: 4", "r1: 5", "r2: 5"]
    );
}

#[test]
fn a_rebind_to_the_name_a_receiver_holds_moves_it_first() {
    // `receiver_proxy_symbol` unbinds the box and binds it again, at the head
    let got = rebinds_prints(
        &XY,
        &[
            (15, 0, "symbol c"),
            (35, 1, "symbol c"),
            (55, 0, "symbol c"),
        ],
        65,
    );
    assert_eq!(
        got,
        vec!["r1: 2", "r1: 3", "r2: 4", "r1: 4", "r2: 5", "r1: 5", "r1: 6", "r2: 6"]
    );
}

#[test]
fn a_receiver_rebound_away_leaves_the_others_order() {
    // three on `c`, then the newest leaves for `d` (no receive) and comes back: the other two keep their order
    let got = rebinds_prints(
        &["1 x 1001 0", "1 y 1001 0", "1 z 1001 0"],
        &[
            (15, 0, "symbol c"),
            (25, 1, "symbol c"),
            (35, 2, "symbol c"),
            (45, 2, "symbol d"),
            (55, 2, "symbol c"),
        ],
        65,
    );
    assert_eq!(
        got,
        vec![
            "r1: 2", "r2: 3", "r1: 3", "r3: 4", "r2: 4", "r1: 4", "r2: 5", "r1: 5", "r3: 6",
            "r2: 6", "r1: 6"
        ]
    );
}

#[test]
fn a_receiver_named_at_load_gets_a_name_after_one_rebound_to_it_while_running() {
    // the nameless box named `c` at load (a fold) is bound before the second's re-bind at 35 ms
    let got = rebinds_prints(
        &["0 1001 0", "1 y 1001 0"],
        &[(0, 0, "symbol c"), (35, 1, "symbol c")],
        55,
    );
    assert_eq!(
        got,
        vec!["r1: 0", "r1: 1", "r1: 2", "r1: 3", "r2: 4", "r1: 4", "r2: 5", "r1: 5"]
    );
}

#[test]
fn a_box_with_both_slots_on_a_shared_name_gets_it_twice_at_its_place() {
    // `list c c` binds both slots; the other box's `symbol c` at 35 ms is newer than both
    let got = rebinds_prints(&XY, &[(15, 0, "list c c"), (35, 1, "symbol c")], 45);
    assert_eq!(
        got,
        vec!["r1: 2", "r1: 2", "r1: 3", "r1: 3", "r2: 4", "r1: 4", "r1: 4"]
    );
}

#[test]
fn more_receivers_on_one_name_than_the_cap_are_refused() {
    // each nameless box re-bound to `c` at 1, 2, ... ms
    let ctl = |k: usize| -> Vec<(u32, usize, &'static str)> {
        (0..k).map(|i| (1 + i as u32, i, "symbol c")).collect()
    };
    let k = super::ER_SET_CAP;
    assert!(ELSE_RECEIVER_SET_CAP_REFUSAL.contains(&format!("more than {} ", k)));
    let recvs = vec!["0 1001 0"; k + 1];
    for m in PD_MODES {
        let e = refusal(&pt(&rebinds(&recvs, &ctl(k + 1)), m));
        assert!(e.contains(ELSE_RECEIVER_SET_CAP_REFUSAL), "{:?}: {}", m, e);
    }
    let got = rebinds_prints(&recvs[..k], &ctl(k), 15);
    let want: Vec<String> = (1..=k).rev().map(|i| format!("r{}: 1", i)).collect();
    assert_eq!(got, want);
}

#[test]
fn a_receiver_rebound_to_a_name_a_nameless_value_takes_at_load_is_refused() {
    // `[loadbang] -> [symbol c( -> [v]`'s name inlet, beside a receiver re-bound to `c` at 15 ms
    let body = rebinds(&["1 x 1001 0"], &[(15, 0, "symbol c")]).replace(
        "\n#X obj 500 300 osc~",
        "\n#X msg 600 50 symbol c;\n#X obj 600 80 v;\n#X connect 2 0 9 0;\n#X connect 9 0 10 1;\n#X obj 500 300 osc~",
    );
    for m in PD_MODES {
        let e = refusal(&pt(&body, m));
        assert!(
            e.contains(ELSE_RECEIVER_VALUE_SHARED_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

/// `[else/receiver <recv>]` (box 0) `-> [print r]`; per `(ms, msg)` of `ctl` a `[loadbang] -> [delay ms] -> [<msg>(`
/// into the receiver (`ms` 0: the loadbang straight into the message box); a `metro 2` counts from 0 into `[+ add]
/// -> [s name]` for each `(add, name)` of `sends`, in that order.
fn counted(recv: &str, ctl: &[(u32, &str)], sends: &[(u32, &str)]) -> String {
    let mut boxes = vec![
        format!("#X obj 20 20 else/receiver {};", recv),
        "#X obj 20 50 print r;".to_string(),
        "#X obj 200 20 loadbang;".to_string(),
    ];
    let mut wires = vec![(0, 1, 0)];
    let add = |b: String, boxes: &mut Vec<String>| {
        boxes.push(b);
        boxes.len() - 1
    };
    for (ms, msg) in ctl {
        let k = if *ms == 0 {
            let k = add(format!("#X msg 200 80 {};", msg), &mut boxes);
            wires.push((2, k, 0));
            k
        } else {
            let d = add(format!("#X obj 200 50 delay {};", ms), &mut boxes);
            let k = add(format!("#X msg 200 80 {};", msg), &mut boxes);
            wires.extend([(2, d, 0), (d, k, 0)]);
            k
        };
        wires.push((k, 0, 0));
    }
    let m = add("#X obj 400 20 metro 2;".to_string(), &mut boxes);
    let f = add("#X obj 400 50 f;".to_string(), &mut boxes);
    let p = add("#X obj 440 50 + 1;".to_string(), &mut boxes);
    wires.extend([(2, m, 0), (m, f, 0), (f, p, 0), (p, f, 1)]);
    for (a, name) in sends {
        let pa = add(format!("#X obj 400 80 + {};", a), &mut boxes);
        let s = add(format!("#X obj 400 110 s {};", name), &mut boxes);
        wires.extend([(f, pa, 0), (pa, s, 0)]);
    }
    let mut text = boxes.join("\n");
    for (a, b, i) in wires {
        text.push_str(&format!("\n#X connect {} 0 {} {};", a, b, i));
    }
    format!("{}\n{}", text, TONE)
}

/// [`counted`]'s prints for the first `ms` milliseconds, in both pd modes (the same in each).
fn counted_prints(recv: &str, ctl: &[(u32, &str)], sends: &[(u32, &str)], ms: u64) -> Vec<String> {
    let mut seen: Option<Vec<String>> = None;
    for m in PD_MODES {
        let q =
            build(&pt(&counted(recv, ctl, sends), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        let v = prints(&q, 48 * ms);
        if let Some(s) = &seen {
            assert_eq!(&v, s, "{:?}", m);
        }
        seen = Some(v);
    }
    seen.expect("two modes")
}

#[test]
fn a_list_of_one_name_while_running_rebinds_the_first_slot() {
    let got = counted_prints("1 a 1001 0", &[(5, "list b")], &[(0, "a"), (100, "b")], 9);
    assert_eq!(got, vec!["r: 0", "r: 1", "r: 2", "r: 103", "r: 104"]);
}

#[test]
fn a_list_of_two_names_while_running_binds_both_slots() {
    let got = counted_prints(
        "1 a 1001 0",
        &[(5, "list b c")],
        &[(0, "a"), (100, "b"), (200, "c")],
        9,
    );
    assert_eq!(
        got,
        vec!["r: 0", "r: 1", "r: 2", "r: 103", "r: 203", "r: 104", "r: 204"]
    );
}

#[test]
fn a_list_of_two_names_at_load_binds_both_from_the_load_on() {
    // a second slot's store rules out the load-time fold of the first: both names are bound
    let got = counted_prints(
        "1 a 1001 0",
        &[(0, "list foo bar")],
        &[(0, "a"), (100, "foo"), (200, "bar")],
        3,
    );
    assert_eq!(got, vec!["r: 100", "r: 200", "r: 101", "r: 201"]);
}

#[test]
fn one_name_in_both_slots_delivers_each_message_twice() {
    // Pd's bind list holds the box twice (`pd_bind` once per slot)
    let got = counted_prints("1 a 1001 0", &[(1, "list b b")], &[(100, "b")], 5);
    assert_eq!(got, vec!["r: 101", "r: 101", "r: 102", "r: 102"]);
}

#[test]
fn clear_unbinds_both_creation_names_until_a_symbol_binds_one() {
    let got = counted_prints(
        "2 a b 1001 0",
        &[(3, "clear"), (7, "symbol b")],
        &[(0, "a"), (100, "b")],
        9,
    );
    assert_eq!(got, vec!["r: 0", "r: 100", "r: 1", "r: 101", "r: 104"]);
}

#[test]
fn bang_sends_the_slots_out_before_and_after_rebinds() {
    let ctl = [
        (0, "bang"),
        (2, "symbol c"),
        (3, "bang"),
        (4, "list d e"),
        (5, "bang"),
        (6, "clear"),
        (7, "bang"),
    ];
    let got = counted_prints("2 a b 1001 0", &ctl, &[], 9);
    assert_eq!(got, vec!["r: list a b", "r: symbol c", "r: list d e"]);
}

#[test]
fn bang_sends_a_local_receivers_prefixed_names() {
    let ctl = [
        (0, "bang"),
        (2, "symbol foo"),
        (3, "bang"),
        (4, "list g h"),
        (5, "bang"),
    ];
    let got = counted_prints("1 .x5-a 1001 0 .x5-", &ctl, &[], 7);
    assert_eq!(
        got,
        vec![
            "r: symbol .x5-a",
            "r: symbol .x5-foo",
            "r: list .x5-g .x5-h"
        ]
    );
}

#[test]
fn a_list_else_posts_an_error_for_is_refused_by_its_post() {
    for (msg, text) in [
        ("list b c d", super::ELSE_RECEIVER_LIST_LONG_REFUSAL),
        ("list 1 b", super::ELSE_RECEIVER_LIST_FLOAT_REFUSAL),
        ("list b 2", super::ELSE_RECEIVER_LIST_FLOAT_REFUSAL),
    ] {
        for m in PD_MODES {
            let e = refusal(&pt(&counted("1 a 1001 0", &[(5, msg)], &[(0, "a")]), m));
            assert!(e.contains(text), "{:?} {}: {}", m, msg, e);
        }
    }
    // the empty symbol first: `[symbol(` into `[list append b]`
    let body = format!(
        "#X obj 20 20 loadbang;\n#X msg 20 50 symbol;\n#X obj 20 80 list append b;\n\
         #X obj 20 110 else/receiver 1 a 1001 0;\n#X obj 20 140 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n{}",
        TONE
    );
    for m in PD_MODES {
        let e = refusal(&pt(&body, m));
        assert!(
            e.contains(super::ELSE_RECEIVER_LIST_EMPTY_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_list_into_a_local_receiver_that_may_bind_a_dollar_name_is_refused() {
    // a first-slot candidate `$0-q` realises to `1001-q`: a list would prefix `$0-q` as it came
    for m in PD_MODES {
        let p = pt(&counted("1 .x5-a 1001 0 .x5-", &[(5, "list b")], &[]), m);
        let p = super::er_mark_cands(
            &p,
            &[(NodeId::new(0), [vec!["$0-q".to_string()], Vec::new()])],
        );
        let e = refusal(&p);
        assert!(
            e.contains(super::ELSE_RECEIVER_LOCAL_LIST_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_float_and_other_selectors_are_refused() {
    for m in PD_MODES {
        for msg in ["5", "foo"] {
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
        super::er_bound_name(&p.nodes[0], &b, "$1-$2-$3")
            .unwrap_err()
            .into_text(),
        super::super::cerr::<String>(
            &p.nodes[0],
            &super::else_receiver_name_refusal("$1-$2-$3", ".x1002.0-7-x-$3")
        )
    );
    assert_eq!(
        super::er_bound_name(&p.nodes[0], &b, "$0-$2").unwrap(),
        ".x1002.0-1002-x"
    );
}

/// `[loadbang] -> [t b b b]`, its right outlet into `[learn( -> [else/receiver <names>]` (box 3), whose left outlet
/// goes to `[print got]` and learn outlet to `[print learned]`; then `rest` (boxes from 6 on) and its wires.
fn learner(names: &str, rest: &str) -> String {
    format!(
        "#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n#X msg 200 80 learn;\n\
         #X obj 200 110 else/receiver {} 1001 0;\n#X obj 200 140 print got;\n#X obj 300 140 print learned;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 3 1 5 0;\n{}",
        names, rest, TONE
    )
}

/// The boxes of a `[metro 100]` (box `m`) counting from 0 through `[f]` (`m + 1`) and `[+ 1]`, and of a sender of
/// `foo` as the loader writes it (`m + 3` on: `[t a b]`, its ping `[symbol foo( -> [s .x-link]`, `[s foo]`), the
/// counter into it.
fn counted_sender(m: usize) -> (String, String) {
    let boxes =
        "#X obj 20 200 metro 100;\n#X obj 20 230 f;\n#X obj 60 230 + 1;\n#X obj 20 260 t a b;\n\
                 #X msg 100 290 symbol foo;\n#X obj 100 320 s .x-link;\n#X obj 20 320 s foo;\n";
    let w =
        |a: usize, o: usize, b: usize, i: usize| format!("#X connect {} {} {} {};\n", a, o, b, i);
    let wires = [
        w(m, 0, m + 1, 0),
        w(m + 1, 0, m + 2, 0),
        w(m + 2, 0, m + 1, 1),
        w(m + 1, 0, m + 3, 0),
        w(m + 3, 1, m + 4, 0),
        w(m + 4, 0, m + 5, 0),
        w(m + 3, 0, m + 6, 0),
    ]
    .concat();
    (boxes.to_string(), wires)
}

#[test]
fn learn_then_a_sender_binds_its_first_name_and_sends_it_out_of_the_learn_outlet() {
    let (b, w) = counted_sender(6);
    for m in PD_MODES {
        let body = learner("0", &format!("{}#X connect 1 0 6 0;\n{}", b, w));
        let q = build(&pt(&body, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        // the ping comes before the sender's own send, which the box takes at once, newly bound
        assert_eq!(
            prints(&q, 12000),
            vec!["learned: symbol foo", "got: 0", "got: 1", "got: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn deactivate_before_a_ping_learns_nothing() {
    let (b, w) = counted_sender(7);
    for m in PD_MODES {
        let rest = format!(
            "#X msg 300 80 deactivate;\n{}#X obj 200 320 s a;\n#X connect 1 1 6 0;\n#X connect 6 0 3 0;\n\
             #X connect 1 0 7 0;\n{}#X connect 8 0 14 0;\n",
            b, w
        );
        let q = build(&pt(&learner("1 a", &rest), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 12000),
            vec!["got: 0", "got: 1", "got: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn forget_after_learning_clears_the_learned_name_and_sends_none() {
    let (b, w) = counted_sender(6);
    for m in PD_MODES {
        let rest = format!(
            "{}#X obj 300 200 delay 250;\n#X msg 300 230 forget;\n#X connect 1 1 6 0;\n{}#X connect 1 0 13 0;\n\
             #X connect 13 0 14 0;\n#X connect 14 0 3 0;\n",
            b, w
        );
        let q = build(&pt(&learner("0", &rest), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 450 / 1000),
            vec![
                "learned: symbol foo",
                "got: 0",
                "got: 1",
                "got: 2",
                "learned: symbol none"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_sender_named_empty_does_not_ping_and_a_later_one_does() {
    // the `metro` counts into a sender of `empty` (no ping: `[s empty]`); a `delay` bangs a sender of `foo`
    for m in PD_MODES {
        let rest = "#X obj 20 200 metro 100;\n#X obj 20 230 f;\n#X obj 60 230 + 1;\n#X obj 20 260 s empty;\n\
                    #X obj 300 200 delay 250;\n#X obj 300 230 t a b;\n#X msg 380 260 symbol foo;\n\
                    #X obj 380 290 s .x-link;\n#X obj 300 290 s foo;\n#X connect 1 1 6 0;\n#X connect 6 0 7 0;\n\
                    #X connect 7 0 8 0;\n#X connect 8 0 7 1;\n#X connect 7 0 9 0;\n#X connect 1 0 10 0;\n\
                    #X connect 10 0 11 0;\n#X connect 11 1 12 0;\n#X connect 12 0 13 0;\n#X connect 11 0 14 0;\n";
        let q = build(&pt(&learner("0", rest), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 300 / 1000),
            vec!["learned: symbol foo", "got: bang"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_learner_with_no_sender_keeps_its_creation_name() {
    for m in PD_MODES {
        let rest = "#X obj 20 200 metro 100;\n#X obj 20 230 f;\n#X obj 60 230 + 1;\n#X obj 20 260 s a;\n\
                    #X connect 1 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 7 1;\n\
                    #X connect 7 0 9 0;\n";
        let q = build(&pt(&learner("1 a", rest), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 12000),
            vec!["got: 0", "got: 1", "got: 2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_nameless_sender_pings_the_empty_symbol_and_ends_learn_mode() {
    // a `delay 150` bangs a nameless sender (its ping alone), a `delay 300` a sender of `foo`, no longer taken
    for m in PD_MODES {
        let rest = "#X obj 20 200 delay 150;\n#X obj 20 230 t b;\n#X msg 20 260 symbol;\n#X obj 20 290 s .x-link;\n\
                    #X obj 300 200 delay 300;\n#X obj 300 230 t a b;\n#X msg 380 260 symbol foo;\n\
                    #X obj 380 290 s .x-link;\n#X obj 300 290 s foo;\n#X connect 1 1 6 0;\n#X connect 6 0 7 0;\n\
                    #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 1 0 10 0;\n#X connect 10 0 11 0;\n\
                    #X connect 11 1 12 0;\n#X connect 12 0 13 0;\n#X connect 11 0 14 0;\n";
        let q = build(&pt(&learner("0", rest), m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        assert_eq!(
            prints(&q, 48000 * 400 / 1000),
            vec!["learned: symbol "],
            "{:?}",
            m
        );
    }
}

#[test]
fn two_learners_are_refused() {
    for m in PD_MODES {
        let body = format!(
            "#X obj 20 20 loadbang;\n#X msg 20 50 learn;\n#X obj 20 80 else/receiver 1 a 1001 0;\n\
             #X obj 120 80 else/receiver 1 b 1001 0;\n#X obj 20 110 print got;\n#X obj 300 20 metro 100;\n\
             #X obj 300 50 t a b;\n#X msg 380 80 symbol foo;\n#X obj 380 110 s .x-link;\n#X obj 300 110 s foo;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n\
             #X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 1 7 0;\n\
             #X connect 7 0 8 0;\n#X connect 6 0 9 0;\n{}",
            TONE
        );
        let e = refusal(&pt(&body, m));
        assert!(
            e.contains(super::ELSE_RECEIVER_LEARNERS_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_learner_beside_a_knob_is_refused() {
    // a `knob` the host drives through its receive name (`kr`), sending to `ks`
    for m in PD_MODES {
        let rest =
            "#X obj 20 230 knob 50 0 127 0 0 ks kr 0 0 0 0 0 0 0 0 0 0;\n#X obj 20 260 r ks;\n\
                    #X obj 20 290 print k;\n#X connect 7 0 8 0;\n";
        let e = refusal(&pt(&learner("0", rest), m));
        assert!(
            e.contains(super::ELSE_RECEIVER_KNOB_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn learn_while_a_ping_is_delivered_is_refused() {
    // the learn outlet bangs `[learn(` again, so the box gets `learn` from inside the ping's delivery
    let (b, w) = counted_sender(7);
    for m in PD_MODES {
        let rest = format!(
            "#X obj 300 170 t b;\n{}#X connect 3 1 6 0;\n#X connect 6 0 2 0;\n#X connect 1 0 7 0;\n{}",
            b, w
        );
        let e = refusal(&pt(&learner("0", &rest), m));
        assert!(
            e.contains(super::ELSE_RECEIVER_PING_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn learn_while_the_patch_runs_is_refused_where_it_may_be_in_learn_mode() {
    // a `metro` sends `learn` at each tick: the interval analysis cannot show the box out of learn mode then
    for m in PD_MODES {
        let body = format!(
            "#X obj 20 20 loadbang;\n#X obj 20 50 metro 100;\n#X msg 20 80 learn;\n\
             #X obj 20 110 else/receiver 0 1001 0;\n#X obj 20 140 print learned;\n#X obj 200 80 t a b;\n\
             #X msg 280 110 symbol foo;\n#X obj 280 140 s .x-link;\n#X obj 200 140 s foo;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 1 0 5 0;\n\
             #X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 5 0 8 0;\n{}",
            TONE
        );
        let e = refusal(&pt(&body, m));
        assert!(
            e.contains(super::ELSE_RECEIVER_RELEARN_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}
