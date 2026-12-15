//! Vanilla Pd's `bag` in libpd / pdlang mode (pure-data f009fd8d src/x_midi.c:1152-1309): the lowering in `bag.rs` run
//! through `desugar_gui` and `ControlPlan::build` on the queue's reference machine, the capacity overflow and every
//! refusal. The renders against libpd are the compliance suite's `p245` rows (`tests/cases/vanobj.mk`).
use super::super::*;
use super::{BAG_CAP, PD_BAG_ARGS_REFUSAL, PD_BAG_INLET1_REFUSAL};
use super::{PD_BAG_MSG_REFUSAL, PD_BAG_REENTER_REFUSAL};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

/// The queue plan's prints `@sample label: atoms` on its reference machine (48 kHz, 64 samples).
fn qprints(p: &Patch) -> Vec<String> {
    let q = build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    q.run(48000.0, 64)
        .into_iter()
        .map(|(t, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("@{} {}: {}", t, label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A patch: `[loadbang]` into a `[t b ...]` whose outlets, right to left, send each step's message box into the bag
/// (`bag_args` its creation arguments; a step is (the message text, the bag inlet)); the bag's two outlets go to
/// `[print o0]` and `[print o1]`.
fn seq(bag_args: &str, steps: &[(&str, usize)]) -> String {
    let n = steps.len();
    let mut s = String::from("#X obj 0 0 loadbang;\n");
    s += &format!("#X obj 0 0 t{};\n", " b".repeat(n));
    s += &format!("#X obj 0 0 bag{};\n", bag_args);
    s += "#X obj 0 0 print o0;\n#X obj 0 0 print o1;\n";
    for (text, _) in steps {
        s += &format!("#X msg 0 0 {};\n", text);
    }
    s += "#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n";
    for (k, (_, inlet)) in steps.iter().enumerate() {
        let m = 5 + k;
        s += &format!("#X connect 1 {} {} 0;\n", n - 1 - k, m);
        s += &format!("#X connect {} 0 2 {};\n", m, inlet);
    }
    s
}

fn run(bag_args: &str, steps: &[(&str, usize)]) -> Vec<String> {
    let body = seq(bag_args, steps);
    let a = qprints(&pt(&body, CompatMode::Libpd));
    assert_eq!(
        a,
        qprints(&pt(&body, CompatMode::Pdlang)),
        "the two pd modes agree"
    );
    a
}

fn o0(vals: &[&str]) -> Vec<String> {
    vals.iter().map(|v| format!("@0 o0: {}", v)).collect()
}

#[test]
fn a_float_appends_with_a_velocity_and_a_bang_outputs_in_insertion_order() {
    let got = run(
        "",
        &[
            ("1", 1),
            ("5", 0),
            ("7", 0),
            ("5", 0),
            ("bang", 0),
            ("bang", 0),
        ],
    );
    // The list is kept by a bang: the second one outputs it again.
    assert_eq!(got, o0(&["5", "7", "5", "5", "7", "5"]));
}

#[test]
fn a_float_with_velocity_zero_removes_the_first_match_only() {
    let got = run(
        "",
        &[
            ("1", 1),
            ("5", 0),
            ("7", 0),
            ("5", 0),
            ("9", 0),
            ("0", 1),
            ("5", 0),
            ("6", 0),
            ("bang", 0),
        ],
    );
    assert_eq!(got, o0(&["7", "5", "9"]));
    // A float with velocity 0 on an empty bag does nothing.
    assert_eq!(run("", &[("3", 0), ("bang", 0)]), Vec::<String>::new());
}

#[test]
fn the_unique_flag_bangs_outlet_one_for_a_duplicate_and_does_not_add_it() {
    let got = run(
        " -u",
        &[("1", 1), ("5", 0), ("7", 0), ("5", 0), ("bang", 0)],
    );
    assert_eq!(got, vec!["@0 o1: bang", "@0 o0: 5", "@0 o0: 7"]);
}

#[test]
fn unique_sets_the_flag_mid_stream_and_keeps_the_duplicates_already_in() {
    let got = run(
        "",
        &[
            ("1", 1),
            ("5", 0),
            ("5", 0),
            ("unique 1", 0),
            ("5", 0),
            ("7", 0),
            ("unique 0", 0),
            ("7", 0),
            ("bang", 0),
        ],
    );
    // The third 5 is the duplicate under `unique 1`; the second 7 is added once the flag is off again.
    assert_eq!(
        got,
        vec![
            "@0 o1: bang",
            "@0 o0: 5",
            "@0 o0: 5",
            "@0 o0: 7",
            "@0 o0: 7"
        ]
    );
}

#[test]
fn count_outputs_the_number_of_matches_on_outlet_one() {
    let got = run(
        "",
        &[
            ("1", 1),
            ("5", 0),
            ("7", 0),
            ("5", 0),
            ("count 5", 0),
            ("count 7", 0),
            ("count 8", 0),
        ],
    );
    assert_eq!(got, vec!["@0 o1: 2", "@0 o1: 1", "@0 o1: 0"]);
}

#[test]
fn clear_empties_and_flush_outputs_then_empties() {
    let got = run(
        "",
        &[
            ("1", 1),
            ("5", 0),
            ("7", 0),
            ("clear", 0),
            ("bang", 0),
            ("3", 0),
            ("flush", 0),
            ("bang", 0),
        ],
    );
    assert_eq!(got, o0(&["3"]));
}

#[test]
fn a_list_sets_the_velocity_from_atom_one_then_adds_atom_zero() {
    // `5 1` adds 5; `5 0` removes it; `6 1 9` adds 6 (the third atom has no inlet).
    let got = run(
        "",
        &[
            ("5 1", 0),
            ("7 1", 0),
            ("5 0", 0),
            ("6 1 9", 0),
            ("bang", 0),
        ],
    );
    assert_eq!(got, o0(&["7", "6"]));
}

#[test]
fn the_right_inlet_velocity_is_kept_between_floats() {
    let got = run(
        "",
        &[
            ("5", 0),
            ("1", 1),
            ("6", 0),
            ("2.5", 1),
            ("7", 0),
            ("bang", 0),
        ],
    );
    // The first 5 came with velocity 0 (a removal of nothing).
    assert_eq!(got, o0(&["6", "7"]));
}

#[test]
fn a_full_bag_drops_the_adds_and_posts_once() {
    let n = BAG_CAP + 3;
    let mut steps: Vec<(String, usize)> = vec![("1".to_string(), 1)];
    for k in 0..n {
        steps.push((format!("{}", 100 + k), 0));
    }
    steps.push(("bang".to_string(), 0));
    let steps: Vec<(&str, usize)> = steps.iter().map(|(t, i)| (t.as_str(), *i)).collect();
    let got = run("", &steps);
    let posts: Vec<&String> = got.iter().filter(|l| l.contains("capacity")).collect();
    assert_eq!(posts.len(), 1, "{:?}", posts);
    assert!(
        posts[0].contains(&format!("capacity {} full", BAG_CAP)),
        "{}",
        posts[0]
    );
    // The bang outputs the first CAP elements; the dropped adds never appear.
    let outs: Vec<&String> = got.iter().filter(|l| l.contains("o0:")).collect();
    assert_eq!(outs.len(), BAG_CAP);
    assert_eq!(outs[0], "@0 o0: 100");
    assert_eq!(outs[BAG_CAP - 1], &format!("@0 o0: {}", 100 + BAG_CAP - 1));
}

#[test]
fn a_removal_makes_room_after_a_full_bag_dropped_an_add() {
    let mut steps: Vec<(String, usize)> = vec![("1".to_string(), 1)];
    for k in 0..BAG_CAP + 1 {
        steps.push((format!("{}", 100 + k), 0));
    }
    steps.push(("0".to_string(), 1));
    steps.push(("100".to_string(), 0));
    steps.push(("1".to_string(), 1));
    steps.push(("500".to_string(), 0));
    steps.push(("bang".to_string(), 0));
    let steps: Vec<(&str, usize)> = steps.iter().map(|(t, i)| (t.as_str(), *i)).collect();
    let got = run("", &steps);
    let outs: Vec<&String> = got.iter().filter(|l| l.contains("o0:")).collect();
    assert_eq!(outs.len(), BAG_CAP);
    assert_eq!(outs[0], "@0 o0: 101");
    assert_eq!(outs[BAG_CAP - 1], "@0 o0: 500");
}

#[test]
fn a_creation_flag_other_than_dash_u_is_a_plain_bag() {
    // `bag_new`: `bag -x: unknown flag` at creation, the unique flag clear, so a duplicate is added.
    for flag in [" -x", " foo"] {
        let got = run(flag, &[("1", 1), ("5", 0), ("5", 0), ("bang", 0)]);
        assert_eq!(got, o0(&["5", "5"]), "{}", flag);
    }
}

#[test]
fn a_bag_creation_argument_other_than_nothing_or_one_symbol_is_refused_by_name() {
    for m in PD_MODES {
        let e = refusal(&pt(&seq(" 3", &[("bang", 0)]), m));
        assert!(e.contains(PD_BAG_ARGS_REFUSAL), "{}", e);
        let e = refusal(&pt(&seq(" -u -u", &[("bang", 0)]), m));
        assert!(e.contains(PD_BAG_ARGS_REFUSAL), "{}", e);
    }
}

#[test]
fn a_message_the_bag_has_no_method_for_is_refused_by_name() {
    for m in PD_MODES {
        for text in ["foo", "symbol a", "count", "5 a", "clear 1"] {
            let e = refusal(&pt(&seq("", &[(text, 0)]), m));
            assert!(e.contains(PD_BAG_MSG_REFUSAL), "{}: {}", text, e);
        }
        // The velocity inlet takes a float; a symbol or a selector is refused.
        for text in ["foo", "symbol a", "clear"] {
            let e = refusal(&pt(&seq("", &[(text, 1)]), m));
            assert!(e.contains(PD_BAG_INLET1_REFUSAL), "{}: {}", text, e);
        }
    }
}

#[test]
fn a_bang_or_list_into_the_velocity_inlet_posts_inlet_wrong_and_changes_nothing() {
    // The velocity stays 0 after both, so the float is a removal of nothing and the bag stays empty.
    let got = run("", &[("bang", 1), ("1 2", 1), ("5", 0), ("bang", 0)]);
    assert_eq!(
        got,
        vec![
            "@0 error: inlet: expected 'float' but got 'bang'",
            "@0 error: inlet: expected 'float' but got 'list'"
        ]
    );
}

#[test]
fn an_output_that_feeds_back_into_its_own_bag_is_refused_by_name() {
    // `[bag]` out 0 -> `[+ 1]` -> the bag's left inlet again: Pd posts "unable to reenter" at the first element.
    let feedback = "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 bag;\n#X msg 0 0 5;\n#X msg 0 0 bang;\n\
                    #X obj 0 0 t b b b;\n#X obj 0 0 + 1;\n\
                    #X connect 0 0 5 0;\n#X connect 5 2 1 0;\n#X connect 1 0 2 1;\n#X connect 5 1 3 0;\n\
                    #X connect 3 0 2 0;\n#X connect 5 0 4 0;\n#X connect 4 0 2 0;\n\
                    #X connect 2 0 6 0;\n#X connect 6 0 2 0;\n";
    for m in PD_MODES {
        let e = refusal(&pt(feedback, m));
        assert!(e.contains(PD_BAG_REENTER_REFUSAL), "{}", e);
    }
}

fn stmts(b: &[QStmt]) -> usize {
    b.iter()
        .map(|s| match s {
            QStmt::If(_, a, c) => 1 + stmts(a) + stmts(c),
            _ => 1,
        })
        .sum()
}

/// The statements of every dispatch body of the plan of `seq("", steps)` (the flat program).
fn plan_size(steps: &[(&str, usize)]) -> usize {
    let q = build(&pt(&seq("", steps), CompatMode::Pdlang))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("queue");
    q.targets.iter().map(|t| stmts(&t.body)).sum()
}

#[test]
fn the_emitted_program_stays_small_per_message() {
    // The whole flat program of a patch of one message into one bag with both outlets printed (the loadbang chain
    // and the two prints included): a bang is one guarded output per slot, a count one comparison per slot, a float
    // the velocity test, the duplicate search (5 statements per slot), the append and the removal (7 per slot and a
    // shift of 4 per slot).
    let size = |m: &str| plan_size(&[(m, 0)]);
    assert_eq!((size("bang"), size("count 5"), size("5")), (129, 162, 539));
}

#[test]
fn hvcc_mode_keeps_refusing_bag_with_its_class_text() {
    let e = refusal(&pt(&seq("", &[("bang", 0)]), CompatMode::Hvcc));
    // The text the class had before it was lowered in the pd modes.
    assert_eq!(
        e,
        "control: `bag` (node 2): is not a supported control source (loadbang, msg, t, del, bng)"
    );
}
