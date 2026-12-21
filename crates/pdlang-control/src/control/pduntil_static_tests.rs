//! A libpd / pdlang-mode `until` on the static loadbang schedule is Pd's object (`x_connective.c:1235-1251`,
//! `expand::pd_until_static_tmpl`, `Sim::pd_until`): the plan's prints for counts, a bang stopped through the right
//! inlet, nested and re-entered loops, and the refusals of a loop the schedule cannot finish and of the messages
//! Pd posts an error for. Each expected print list is libpd 0.56-5's for the row of the same shape in
//! `tests/patches/vanobj/p336*` (the `p336` rows of `tests/cases/vanobj.mk`, line-exact in both pd modes). hvcc mode keeps
//! libs/pd/until.pd (`tests.rs` `until_counts_and_error_print`).
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A connection `(src, outlet, dst, inlet)`.
type Conn = (usize, usize, usize, usize);

/// A patch of `objs` (each a box line's text after `#X `, so `obj 0 0 until` or `msg 0 0 3`) and `conns`
/// (`(src, outlet, dst, inlet)`), in mode `mode`.
fn pt(objs: &[&str], conns: &[Conn], mode: CompatMode) -> Patch {
    let mut s = String::from(H);
    for o in objs {
        s.push_str(&format!("#X {};\n", o));
    }
    for (a, ao, b, bi) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, ao, b, bi));
    }
    let mut p = crate::pdtree::parse_patch_file("t.pd", &s).unwrap();
    p.compat = mode;
    p
}

fn atoms_text(atoms: &[MAtom]) -> String {
    atoms
        .iter()
        .map(|a| match a {
            MAtom::F(v) => format!("{}", v),
            MAtom::Bang => "bang".to_string(),
            MAtom::Stop => "stop".to_string(),
            MAtom::Sym(s) => s.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The plan of `p`, which must be the static loadbang schedule's (no run-time queue).
fn static_plan(p: &Patch) -> Result<ControlPlan, String> {
    let plan = ControlPlan::build(p)?.expect("a control plan");
    assert!(
        plan.queue.is_none(),
        "the static schedule's plan, not the queue's"
    );
    Ok(plan)
}

/// The static plan's prints `label: value`, in order.
fn prints(p: &Patch) -> Result<Vec<String>, String> {
    Ok(static_plan(p)?
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!("{}: {}", label, atoms_text(atoms))),
            _ => None,
        })
        .collect())
}

/// `want` in both pd modes.
fn check(objs: &[&str], conns: &[Conn], want: &[String]) {
    for mode in PD_MODES {
        assert_eq!(prints(&pt(objs, conns, mode)).unwrap(), want, "{:?}", mode);
    }
}

/// The refusal in both pd modes, which must name `until` (node `node`) and hold `text`.
fn check_refused(objs: &[&str], conns: &[Conn], node: usize, text: &str) {
    for mode in PD_MODES {
        let e = prints(&pt(objs, conns, mode)).unwrap_err();
        assert!(
            e.contains(&format!("`until` (node {}): {}", node, text)),
            "{:?}: {}",
            mode,
            e
        );
    }
}

fn bangs(label: &str, n: usize) -> Vec<String> {
    vec![format!("{}: bang", label); n]
}

fn counts(label: &str, r: std::ops::Range<usize>) -> Vec<String> {
    r.map(|i| format!("{}: {}", label, i)).collect()
}

/// The boxes of a counter `[f]` x `[+ 1]` printed by `[print U]` at indices `at`, `at + 1`, `at + 2`, and its
/// connections (`[f]`'s left inlet is the counter's input).
fn counter(at: usize) -> (Vec<&'static str>, Vec<Conn>) {
    (
        vec!["obj 0 0 f", "obj 0 0 + 1", "obj 0 0 print U"],
        vec![(at, 0, at + 1, 0), (at + 1, 0, at, 1), (at, 0, at + 2, 0)],
    )
}

#[test]
fn counts_truncate_and_a_negative_count_is_zero() {
    // loadbang -> [t b b b b] -> [3( [0( [-2( [2.7( -> [t f f] -> print M (the count), until -> print U (p336a)
    let objs = [
        "obj 0 0 loadbang",
        "obj 0 0 t b b b b",
        "msg 0 0 3",
        "msg 0 0 0",
        "msg 0 0 -2",
        "msg 0 0 2.7",
        "obj 0 0 t f f",
        "obj 0 0 print M",
        "obj 0 0 until",
        "obj 0 0 print U",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 3, 2, 0),
        (1, 2, 3, 0),
        (1, 1, 4, 0),
        (1, 0, 5, 0),
        (2, 0, 6, 0),
        (3, 0, 6, 0),
        (4, 0, 6, 0),
        (5, 0, 6, 0),
        (6, 1, 7, 0),
        (6, 0, 8, 0),
        (8, 0, 9, 0),
    ];
    let mut want = vec!["M: 3".to_string()];
    want.extend(bangs("U", 3));
    want.extend(["M: 0", "M: -2", "M: 2.7"].map(String::from));
    want.extend(bangs("U", 2));
    check(&objs, &conns, &want);
}

#[test]
fn a_one_float_list_is_a_count() {
    // [list 4( and [list 1.5( -> until -> a counter: 4 + 1 rounds (p336b)
    let (c, cc) = counter(5);
    let mut objs = vec![
        "obj 0 0 loadbang",
        "obj 0 0 t b b",
        "msg 0 0 list 4",
        "msg 0 0 list 1.5",
        "obj 0 0 until",
    ];
    objs.extend(c);
    let mut conns = vec![
        (0, 0, 1, 0),
        (1, 1, 2, 0),
        (1, 0, 3, 0),
        (2, 0, 4, 0),
        (3, 0, 4, 0),
        (4, 0, 5, 0),
    ];
    conns.extend(cc);
    check(&objs, &conns, &counts("U", 0..5));
}

/// loadbang -> [t b b] -> [n( -> until -> a counter; the count is printed after the loop (p336c, p336i).
fn counted(n: &str) -> (Vec<String>, Vec<Conn>) {
    let objs = [
        "obj 0 0 loadbang",
        "obj 0 0 t b b",
        &format!("msg 0 0 {}", n),
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 f",
        "obj 0 0 print N",
    ]
    .map(String::from)
    .to_vec();
    let conns = vec![
        (0, 0, 1, 0),
        (1, 1, 2, 0),
        (2, 0, 3, 0),
        (3, 0, 4, 0),
        (4, 0, 5, 0),
        (5, 0, 4, 1),
        (5, 0, 6, 1),
        (1, 0, 6, 0),
        (6, 0, 7, 0),
    ];
    (objs, conns)
}

#[test]
fn a_counter_of_1000_and_of_4096_runs_every_round() {
    // Pd's while loop: each round at one message depth, so the count is not bounded by the Sim's recursion depth
    for n in ["1000", "4096"] {
        let (objs, conns) = counted(n);
        let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
        check(&objs, &conns, &[format!("N: {}", n)]);
    }
}

#[test]
fn a_bang_runs_until_its_right_inlet_is_banged() {
    // [bang( -> until -> counter -> [t f f]: print U, [sel 4] -> until's right inlet (p336d)
    let objs = [
        "obj 0 0 loadbang",
        "obj 0 0 t b b",
        "msg 0 0 0",
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 t f f",
        "obj 0 0 sel 4",
        "obj 0 0 print U",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 1, 2, 0),
        (2, 0, 4, 1),
        (1, 0, 3, 0),
        (3, 0, 4, 0),
        (4, 0, 5, 0),
        (5, 0, 4, 1),
        (4, 0, 6, 0),
        (6, 1, 8, 0),
        (6, 0, 7, 0),
        (7, 0, 3, 1),
    ];
    check(&objs, &conns, &counts("U", 0..5));
}

#[test]
fn a_stop_then_a_new_count_runs_again() {
    // a bang stopped by [sel 2], a count of 3, then a stop before a count of 2 (the float sets x_run) (p336e)
    let objs = [
        "obj 0 0 loadbang",
        "obj 0 0 t b b b",
        "msg 0 0 bang",
        "msg 0 0 3",
        "obj 0 0 t b b",
        "msg 0 0 2",
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 t f f",
        "obj 0 0 sel 2",
        "obj 0 0 print U",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 2, 2, 0),
        (1, 1, 3, 0),
        (1, 0, 4, 0),
        (4, 1, 6, 1),
        (4, 0, 5, 0),
        (2, 0, 6, 0),
        (3, 0, 6, 0),
        (5, 0, 6, 0),
        (6, 0, 7, 0),
        (7, 0, 8, 0),
        (8, 0, 7, 1),
        (7, 0, 9, 0),
        (9, 1, 11, 0),
        (9, 0, 10, 0),
        (10, 0, 6, 1),
    ];
    check(&objs, &conns, &counts("U", 0..8));
}

#[test]
fn nested_untils_run_the_inner_loop_every_outer_round() {
    // [3( -> until -> counter O -> [t b f]: print O, then [2( -> until -> counter I (p336f)
    let objs = [
        "obj 0 0 loadbang",
        "msg 0 0 3",
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 t b f",
        "obj 0 0 print O",
        "msg 0 0 2",
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 print I",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 0, 2, 0),
        (2, 0, 3, 0),
        (3, 0, 4, 0),
        (4, 0, 3, 1),
        (3, 0, 5, 0),
        (5, 1, 6, 0),
        (5, 0, 7, 0),
        (7, 0, 8, 0),
        (8, 0, 9, 0),
        (9, 0, 10, 0),
        (10, 0, 9, 1),
        (9, 0, 11, 0),
    ];
    let want: Vec<String> = [
        "O: 0", "I: 0", "I: 1", "O: 1", "I: 2", "I: 3", "O: 2", "I: 4", "I: 5",
    ]
    .map(String::from)
    .to_vec();
    check(&objs, &conns, &want);
}

#[test]
fn a_count_into_the_running_loop_replaces_its_count() {
    // [3( -> until -> counter -> [t f f]: print U, [sel 1] -> [5( -> until's left inlet: the nested call runs 5
    // rounds and leaves x_count 0, so the outer loop ends (p336j)
    let objs = [
        "obj 0 0 loadbang",
        "msg 0 0 3",
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 t f f",
        "obj 0 0 sel 1",
        "msg 0 0 5",
        "obj 0 0 print U",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 0, 2, 0),
        (2, 0, 3, 0),
        (3, 0, 4, 0),
        (4, 0, 3, 1),
        (3, 0, 5, 0),
        (5, 1, 8, 0),
        (5, 0, 6, 0),
        (6, 0, 7, 0),
        (7, 0, 2, 0),
    ];
    check(&objs, &conns, &counts("U", 0..7));
}

#[test]
fn a_creation_argument_is_ignored() {
    // [until 5] with [2(: two rounds (p336g)
    let (c, cc) = counter(3);
    let mut objs = vec!["obj 0 0 loadbang", "msg 0 0 2", "obj 0 0 until 5"];
    objs.extend(c);
    let mut conns = vec![(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)];
    conns.extend(cc);
    check(&objs, &conns, &counts("U", 0..2));
}

#[test]
fn a_bang_stopped_through_a_spigot() {
    // counter -> [t f f f]: [>= 3] -> spigot's right inlet, print U, spigot -> [bang] -> until's right inlet (p336h)
    let objs = [
        "obj 0 0 loadbang",
        "obj 0 0 until",
        "obj 0 0 f",
        "obj 0 0 + 1",
        "obj 0 0 t f f f",
        "obj 0 0 >= 3",
        "obj 0 0 spigot",
        "obj 0 0 bang",
        "obj 0 0 print U",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 0, 2, 0),
        (2, 0, 3, 0),
        (3, 0, 2, 1),
        (2, 0, 4, 0),
        (4, 2, 5, 0),
        (5, 0, 6, 1),
        (4, 1, 8, 0),
        (4, 0, 6, 0),
        (6, 0, 7, 0),
        (7, 0, 1, 1),
    ];
    check(&objs, &conns, &counts("U", 0..4));
}

#[test]
fn an_unstopped_bang_is_refused_by_name() {
    // a bang into until with no stop: Pd hangs; the static schedule refuses it, never runs on
    let objs = ["obj 0 0 loadbang", "obj 0 0 until", "obj 0 0 print U"];
    check_refused(
        &objs,
        &[(0, 0, 1, 0), (1, 0, 2, 0)],
        1,
        "a bang whose loop no bang into the right inlet stops within 100000 control messages at compile time",
    );
}

#[test]
fn a_count_the_schedule_cannot_finish_is_refused_with_pds_count() {
    let (objs, conns) = counted("200000");
    let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
    check_refused(
        &objs,
        &conns,
        3,
        "a count of 200000 rounds (Pd bangs the outlet 200000 times) is more than the 100000 rounds",
    );
    let (objs, conns) = counted("60000");
    let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
    check_refused(
        &objs,
        &conns,
        3,
        "a count of 60000 rounds (Pd bangs the outlet 60000 times) needs more than 100000 control messages",
    );
}

#[test]
fn messages_pd_posts_an_error_for_are_refused_by_name() {
    let one = |m: &str, inlet: InletIdx| {
        (
            vec![
                "obj 0 0 loadbang".to_string(),
                format!("msg 0 0 {}", m),
                "obj 0 0 until".to_string(),
                "obj 0 0 print U".to_string(),
            ],
            vec![(0, 0, 1, 0), (1, 0, 2, inlet.index()), (2, 0, 3, 0)],
        )
    };
    for (m, inlet, text) in [
        ("4 9", 0, "a list of two or more atoms"),
        ("foo", 0, "a symbol, or a list holding one"),
        ("3", 1, "a message other than a bang into the right inlet"),
    ] {
        let (objs, conns) = one(m, InletIdx::new(inlet));
        let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
        check_refused(&objs, &conns, 2, text);
    }
}

#[test]
fn hvcc_mode_keeps_until_pd() {
    // libs/pd/until.pd: a count below 1 prints hvcc's error, a bang into the left inlet is dropped
    let objs = [
        "obj 0 0 loadbang",
        "obj 0 0 t b b",
        "msg 0 0 0",
        "obj 0 0 until",
        "obj 0 0 print U",
    ];
    let conns = [
        (0, 0, 1, 0),
        (1, 1, 2, 0),
        (1, 0, 3, 0),
        (2, 0, 3, 0),
        (3, 0, 4, 0),
    ];
    assert_eq!(
        prints(&pt(&objs, &conns, CompatMode::Hvcc)).unwrap(),
        vec!["(heavy): input needs to be >= 1".to_string()]
    );
}
