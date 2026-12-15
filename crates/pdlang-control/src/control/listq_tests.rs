//! Pd's `list append` / `split` / `trim` / `length` on the run-time queue in the libpd / pdlang modes
//! (`QSim::pd_list_q`, after x_list.c at f009fd8d), symbol creation atoms of `list append` and `[list <float> ...]`
//! on both schedules, the right-inlet refusals by name, and hvcc mode's refusals unchanged. The metro-driven rows of
//! tests/cases/vanobj.mk (p343) check the same objects line by line against libpd.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// `[r go<k>] -> [msg( -> obj` for each message `msgs[k-1]`, obj's outlets 0, 1, 2 to `print A` / `B` / `C` (the
/// ones it has: `outlets`). Boxes: 0 the object, 1..=3 the prints, then a receiver and a message box per message.
fn host_body(obj: &str, outlets: usize, msgs: &[&str]) -> String {
    let mut s = format!(
        "#X obj 10 200 {};\n#X obj 10 260 print A;\n#X obj 60 260 print B;\n#X obj 110 260 print C;\n",
        obj
    );
    for o in 0..outlets {
        s += &format!("#X connect 0 {} {} 0;\n", o, o + 1);
    }
    let mut n = 4;
    for (k, m) in msgs.iter().enumerate() {
        s += &format!("#X obj 10 10 r go{};\n#X msg 10 60 {};\n", k + 1, m);
        s += &format!(
            "#X connect {} 0 {} 0;\n#X connect {} 0 0 0;\n",
            n,
            n + 1,
            n + 1
        );
        n += 2;
    }
    s
}

/// The queue's prints `label: atoms` after a bang to each `go<k>` in turn, a 512-sample block after each, the init
/// target having run first.
fn queue_prints(p: &Patch, nmsgs: usize) -> Vec<String> {
    let mut events: Vec<HostEvent> = vec![Err(512)];
    for k in 1..=nmsgs {
        events.push(Ok((hv_hash_str(&format!("go{}", k)), 0.0, Vec::new())));
        events.push(Err(512));
    }
    build_queue(p)
        .unwrap()
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .filter(|(_, l, _)| l == "A" || l == "B" || l == "C")
        .map(|(_, l, v)| {
            format!(
                "{}: {}",
                l,
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

/// The shapes every type is sent: a list, a float, a bang, a symbol, a message of another selector, a list whose
/// first atom is a symbol.
const SHAPES: [&str; 6] = ["1 2 3", "5", "bang", "symbol hi", "foo 2", "list foo 2"];

fn check(obj: &str, outlets: usize, want: &[&str]) {
    for mode in PD_MODES {
        let q = queue_prints(&pt(&host_body(obj, outlets, &SHAPES), mode), SHAPES.len());
        assert_eq!(q, want, "{} {:?}", obj, mode);
    }
}

#[test]
fn append_sends_the_message_then_the_stored_list() {
    // x_list.c `list_append_list` / `_anything` (:210-255)
    check(
        "list append 7 8",
        1,
        &[
            "A: 1 2 3 7 8",
            "A: 5 7 8",
            "A: 7 8",
            "A: list hi 7 8",
            "A: list foo 2 7 8",
            "A: list foo 2 7 8",
        ],
    );
    // `[list]`: `list append` with nothing stored
    check(
        "list",
        1,
        &[
            "A: 1 2 3",
            "A: 5",
            "A: bang",
            "A: symbol hi",
            "A: list foo 2",
            "A: list foo 2",
        ],
    );
}

#[test]
fn split_sends_tail_then_head_or_a_shorter_list_whole() {
    // x_list.c `list_split_list` / `_anything` (:637-659): the selector of a `foo` message is its first atom
    check(
        "list split 1",
        3,
        &[
            "B: 2 3",
            "A: 1",
            "B: bang",
            "A: 5",
            "C: bang",
            "B: bang",
            "A: symbol hi",
            "B: 2",
            "A: symbol foo",
            "B: 2",
            "A: symbol foo",
        ],
    );
    // no creation atom: point 0, an empty head after the whole list
    check(
        "list split",
        3,
        &[
            "B: 1 2 3",
            "A: bang",
            "B: 5",
            "A: bang",
            "B: bang",
            "A: bang",
            "B: symbol hi",
            "A: bang",
            "B: list foo 2",
            "A: bang",
            "B: list foo 2",
            "A: bang",
        ],
    );
    // a point past every message but the three-atom list; a negative point is 0 (`if (n < 0) n = 0`)
    check(
        "list split 3",
        3,
        &[
            "B: bang",
            "A: 1 2 3",
            "C: 5",
            "C: bang",
            "C: symbol hi",
            "C: list foo 2",
            "C: list foo 2",
        ],
    );
    check(
        "list split -2",
        3,
        &[
            "B: 1 2 3",
            "A: bang",
            "B: 5",
            "A: bang",
            "B: bang",
            "A: bang",
            "B: symbol hi",
            "A: bang",
            "B: list foo 2",
            "A: bang",
            "B: list foo 2",
            "A: bang",
        ],
    );
}

#[test]
fn trim_makes_a_leading_symbol_the_selector() {
    // x_list.c `list_trim_list` / `_anything` (:688-700)
    check(
        "list trim",
        1,
        &[
            "A: 1 2 3", "A: 5", "A: bang", "A: hi", "A: foo 2", "A: foo 2",
        ],
    );
}

#[test]
fn length_counts_the_atoms_and_a_messages_selector() {
    // x_list.c `list_length_list` / `_anything` (:729-739)
    check(
        "list length",
        1,
        &["A: 3", "A: 1", "A: 0", "A: 1", "A: 2", "A: 2"],
    );
}

/// `[loadbang] -> [msg right(` into inlet 1 of the object (box 0), before the host messages.
fn with_right(obj: &str, outlets: usize, right: &str, msgs: &[&str]) -> String {
    let n = 4 + 2 * msgs.len();
    host_body(obj, outlets, msgs)
        + &format!(
            "#X obj 200 10 loadbang;\n#X msg 200 40 {};\n#X connect {} 0 {} 0;\n#X connect {} 0 0 1;\n",
            right,
            n,
            n + 1,
            n + 1
        )
}

#[test]
fn a_constant_at_load_sets_the_stored_list_or_the_split_point() {
    for mode in PD_MODES {
        let p = pt(&with_right("list append 1", 1, "5 6", &["3"]), mode);
        assert_eq!(queue_prints(&p, 1), ["A: 3 5 6"], "{:?}", mode);
        let p = pt(&with_right("list append 1", 1, "symbol q", &["3"]), mode);
        assert_eq!(queue_prints(&p, 1), ["A: 3 q"], "{:?}", mode);
        let p = pt(&with_right("list split 1", 3, "2", &["1 2 3"]), mode);
        assert_eq!(queue_prints(&p, 1), ["B: 3", "A: 1 2"], "{:?}", mode);
    }
}

#[test]
fn a_run_time_right_inlet_is_refused_by_name() {
    for mode in PD_MODES {
        for (obj, outlets, detail) in [
            (
                "list append 1",
                1,
                "(a message of 2 atoms into a stored list of 1: its length would be known only at run time)",
            ),
            ("list split 1", 3, "(a split point other than one float)"),
        ] {
            // `[r go2] -> [msg 2 3(` into the right inlet: sent by the host, not at load, and of another shape than
            // the creation atoms' (one float; listright_tests.rs lowers that shape)
            let body = host_body(obj, outlets, &["3 4", "2 3"])
                .replace("#X connect 7 0 0 0;", "#X connect 7 0 0 1;");
            let e = build_queue(&pt(&body, mode)).expect_err("refused");
            let ty = obj.split(' ').nth(1).unwrap();
            assert!(
                e.text().contains(&format!(
                    "`list {}`: a run-time right inlet is not lowered by pdlang {}",
                    ty, detail
                )),
                "{:?} {}: {}",
                mode,
                obj,
                e
            );
        }
        // a split point Pd's float inlet would not take: a list at load
        let e = build_queue(&pt(&with_right("list split 1", 3, "2 3", &["3"]), mode))
            .expect_err("refused");
        assert!(
            e.text()
                .contains("`list split`: a run-time right inlet is not lowered by pdlang"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn symbol_creation_atoms_are_stored_as_pd_does() {
    for mode in PD_MODES {
        for (obj, want) in [
            ("list append foo", ["A: 1 2 3 foo", "A: 5 foo"]),
            ("list append a 1", ["A: 1 2 3 a 1", "A: 5 a 1"]),
            ("list prepend a 1", ["A: list a 1 1 2 3", "A: list a 1 5"]),
            ("list 1 foo", ["A: 1 2 3 1 foo", "A: 5 1 foo"]),
        ] {
            let q = queue_prints(&pt(&host_body(obj, 1, &["1 2 3", "5"]), mode), 2);
            assert_eq!(q, want, "{} {:?}", obj, mode);
        }
        // the static schedule: `[loadbang] -> [5( -> [list append foo] -> [print A]`
        let body = "#X obj 10 10 loadbang;\n#X msg 10 40 5;\n#X obj 10 80 list append foo;\n\
                    #X obj 10 120 print A;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let prints: Vec<String> = ControlPlan::build(&pt(body, mode))
            .unwrap()
            .expect("a control plan")
            .all_ops()
            .filter_map(|o| match o {
                CtlOp::Print { label, atoms } => Some(format!(
                    "{}: {}",
                    label,
                    atoms
                        .iter()
                        .map(|a| match a {
                            MAtom::F(v) => format!("{}", v),
                            MAtom::Sym(s) => s.clone(),
                            MAtom::Bang => "bang".to_string(),
                            MAtom::Stop => "stop".to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                )),
                _ => None,
            })
            .collect();
        assert_eq!(prints, ["A: 5 foo"], "{:?}", mode);
    }
}

#[test]
fn hvcc_mode_keeps_its_texts() {
    let creation = |t: &str| {
        format!(
            "`list {}` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only `$1` to \
             `__list` and drops the rest (Pd would use them), so it is not supported",
            t
        )
    };
    for (obj, outlets, want) in [
        ("list append foo", 1, creation("append")),
        ("list append 3", 1, creation("append")),
        ("list split 1", 3, creation("split")),
        (
            "list trim",
            1,
            "is not lowered by the run-time control queue".to_string(),
        ),
        (
            "list length",
            1,
            "is not lowered by the run-time control queue".to_string(),
        ),
    ] {
        let e = build_queue(&pt(&host_body(obj, outlets, &["1 2 3"]), CompatMode::Hvcc))
            .expect_err("refused");
        assert!(e.text().contains(&want), "{}: {}", obj, e);
    }
}

#[test]
fn trim_and_length_ignore_creation_atoms_and_split_takes_the_first() {
    // `list_new`: `list_trim_new()` / `list_length_new()` get no argument, `list_split_new(atom_getfloatarg(1, ..))`
    // the first after the type (0 for a symbol)
    check(
        "list trim 5 x",
        1,
        &[
            "A: 1 2 3", "A: 5", "A: bang", "A: hi", "A: foo 2", "A: foo 2",
        ],
    );
    check(
        "list length x",
        1,
        &["A: 3", "A: 1", "A: 0", "A: 1", "A: 2", "A: 2"],
    );
    for mode in PD_MODES {
        let q = queue_prints(&pt(&host_body("list split 2 9", 3, &["1 2 3"]), mode), 1);
        assert_eq!(q, ["B: 3", "A: 1 2"], "{:?}", mode);
        let q = queue_prints(&pt(&host_body("list split x", 3, &["1 2 3"]), mode), 1);
        assert_eq!(q, ["B: 1 2 3", "A: bang"], "{:?}", mode);
    }
}
