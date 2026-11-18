//! `text sequence` over a written text on the pd-mode queue (text.rs, "Written texts"): the onset is an atom index
//! into a binbuf the writers reshape, read back through the line layout at run time. The renders against libpd are
//! the `vanobj-pd` leg's p216 probes (harness/testdata/text-cycle216/probes).
use super::super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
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

fn v(x: &[&str]) -> Vec<String> {
    x.iter().map(|s| s.to_string()).collect()
}

/// A `text sequence` (`seq`'s arguments after the name) over the text `t` (`-k` contents `contents`, `\\;` for
/// `;`), driven by a loadbang that sends `steps` in order, each `(target, message)`: the target is `set` (`text set
/// t 1`), `insert` (`text insert t 0`), `delete` or `seq`. The sequence's outlets print as `o` (the main one, or
/// the target's), `w` (the wait outlet) and `e` (the end).
fn seq_patch(contents: &str, seq: &str, steps: &[(&str, &str)]) -> String {
    let k = steps.len();
    let trig = format!("t{}", " b".repeat(k));
    let mut s = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 text define -k t;\n#A set {};\n\
         #X obj 0 0 text set t 1;\n#X obj 0 0 text insert t 0;\n#X obj 0 0 text delete t;\n\
         #X obj 0 0 text sequence t {};\n#X obj 0 0 print o;\n#X obj 0 0 print w;\n#X obj 0 0 print e;\n\
         #X obj 0 0 r pin;\n",
        trig, contents, seq
    );
    let g = seq.contains("-g");
    let waits = g || seq.contains("-w");
    // Objects: 0 loadbang, 1 trigger, 2 define, 3 set, 4 insert, 5 delete, 6 sequence, 7 o, 8 w, 9 e, 10 r pin.
    let (main, wait, end) = if g {
        (None, Some(0), 1)
    } else if waits {
        (Some(0), Some(1), 2)
    } else {
        (Some(0), None, 1)
    };
    s += "#X connect 0 0 1 0;\n";
    if let Some(m) = main {
        s += &format!("#X connect 6 {} 7 0;\n", m);
    }
    if let Some(w) = wait {
        s += &format!("#X connect 6 {} 8 0;\n", w);
    }
    s += &format!("#X connect 6 {} 9 0;\n", end);
    for (i, (target, msg)) in steps.iter().enumerate() {
        let t = match *target {
            "set" => 3,
            "insert" => 4,
            "delete" => 5,
            _ => 6,
        };
        let m = 11 + i;
        s += &format!("#X msg 0 0 {};\n", msg);
        s += &format!("#X connect 1 {} {} 0;\n", k - 1 - i, m);
        s += &format!("#X connect {} 0 {} 0;\n", m, t);
    }
    s
}

fn run(body: &str, mode: CompatMode) -> Vec<String> {
    prints(&queue(&pt(body, mode)), 480)
}

/// `body` prints `want` in both pd modes.
fn both(body: &str, want: &[&str]) {
    for mode in PD_MODES {
        assert_eq!(run(body, mode), v(want), "{:?}\n{}", mode, body);
    }
}

#[test]
fn a_sequence_plays_a_text_the_writers_changed() {
    // The contents, then an insert before line 1, a set of line 1 and a delete of line 0, then the whole text.
    let body = seq_patch(
        "1 \\; 2 3 \\;",
        "",
        &[
            ("insert", "7 8"),
            ("set", "9"),
            ("delete", "0"),
            ("seq", "line 0"),
            ("seq", "bang"),
        ],
    );
    both(&body, &["o: 9", "o: 2 3", "e: bang"]);
}

#[test]
fn the_onset_is_an_atom_index_the_writers_do_not_move() {
    // After one step the onset is line 1's first atom (index 2); a line inserted before it shifts the text, so
    // the next step reads what is now at index 2: line 1 of the new text (its second atom).
    let body = seq_patch(
        "1 \\; 2 \\; 3 \\;",
        "",
        &[
            ("seq", "line 0"),
            ("seq", "step"),
            ("insert", "9 9 9"),
            ("seq", "step"),
            ("seq", "step"),
        ],
    );
    both(&body, &["o: 1", "o: 9", "o: 1"]);
}

#[test]
fn the_end_is_reached_and_stays() {
    let body = seq_patch(
        "1 \\;",
        "",
        &[("seq", "step"), ("seq", "line 0"), ("seq", "bang")],
    );
    both(&body, &["e: bang", "o: 1", "e: bang"]);
}

#[test]
fn waits_stop_a_bang() {
    let body = seq_patch(
        "wait 5 \\; 1 \\; 2 3 \\;",
        "-w wait",
        &[("seq", "line 0"), ("seq", "bang"), ("seq", "bang")],
    );
    both(&body, &["w: 5", "o: 1", "o: 2 3", "e: bang"]);
    let body = seq_patch(
        "4 5 6 \\; 1 \\;",
        "-w 2",
        &[("seq", "line 0"), ("seq", "bang"), ("seq", "bang")],
    );
    both(&body, &["w: 4 5", "o: 6", "w: 1"]);
}

#[test]
fn a_comma_line_leads_the_next() {
    let body = seq_patch(
        "a 1 \\, 2 \\; 3 \\;",
        "",
        &[("seq", "line 0"), ("seq", "bang")],
    );
    both(&body, &["o: list a 1", "o: list a 2", "o: 3", "e: bang"]);
}

#[test]
fn a_global_sequence_sends_each_line_to_its_receiver() {
    let body = format!(
        "{}#X obj 0 0 r x;\n#X obj 0 0 print x;\n#X connect 13 0 14 0;\n",
        seq_patch(
            "x 1 \\; x \\; 5 \\;",
            "-g",
            &[("seq", "line 0"), ("seq", "bang")]
        )
    );
    both(&body, &["x: 1", "x: bang", "w: 5"]);
}

/// `body` refuses with `why` in both pd modes.
fn refuses(body: &str, why: &str) {
    for mode in PD_MODES {
        let e = build(&pt(body, mode)).expect_err(body);
        assert!(e.contains(why), "{}\n{}", body, e);
    }
}

#[test]
fn tolist_and_the_other_kept_sequence_refusals_still_refuse() {
    // `text tolist` over a written text (object 12, its bang box 13 wired from the loadbang).
    refuses(
        &format!(
            "{}#X obj 0 0 text tolist t;\n#X msg 0 0 bang;\n#X connect 0 0 13 0;\n#X connect 13 0 12 0;\n",
            seq_patch("1 \\;", "", &[("insert", "1")])
        ),
        PD_TEXT_WRITTEN_READER_REFUSAL,
    );
    refuses(
        &seq_patch("1 \\;", "-t 1 msec", &[("insert", "1")]),
        PD_TEXT_SEQ_TEMPO_REFUSAL,
    );
    // `auto`, a constant line past the cap, a sequence whose output reaches it again, no receiver under `-g`.
    refuses(
        &seq_patch("1 \\;", "", &[("insert", "1"), ("seq", "auto")]),
        PD_TEXT_SEQ_AUTO_REFUSAL,
    );
    refuses(
        &seq_patch("1 \\;", "", &[("insert", "1"), ("seq", "line 64")]),
        PD_TEXT_SEQ_LINE_REFUSAL,
    );
    refuses(
        &seq_patch("1 \\;", "", &[("insert", "1"), ("seq", "line a")]),
        PD_TEXT_SEQ_LINE_REFUSAL,
    );
    refuses(
        &format!(
            "{}#X connect 6 0 6 0;\n",
            seq_patch("1 \\;", "", &[("insert", "1"), ("seq", "step")])
        ),
        PD_TEXT_SEQ_REENTRY_REFUSAL,
    );
    refuses(
        &seq_patch("x 1 \\;", "-g", &[("insert", "1"), ("seq", "step")]).replace("r pin", "f"),
        PD_TEXT_SEQ_TARGET_REFUSAL,
    );
    refuses(
        &format!(
            "{}#X obj 0 0 text sequence;\n",
            seq_patch("1 \\;", "", &[("insert", "1")])
        ),
        PD_TEXT_CLIENT_NO_NAME_REFUSAL,
    );
}

/// The `-k` contents `0 \; 1 \; ... \; <n-1> \;`: line `i` holds the one float `i`.
fn numbered_lines(n: usize) -> String {
    (0..n).map(|i| format!("{} \\; ", i)).collect()
}

#[test]
fn a_sequence_and_a_search_reach_a_line_past_the_default_capacity() {
    // 100 lines: more than the default capacity (64) holds, so the `-k` contents are refused there.
    let body = seq_patch(
        &numbered_lines(100),
        "",
        &[("seq", "line 99"), ("seq", "step")],
    )
        + "#X msg 0 0 99;\n#X obj 0 0 text search t;\n#X obj 0 0 print s;\n#X connect 0 0 13 0;\n\
           #X connect 13 0 14 0;\n#X connect 14 0 15 0;\n";
    for mode in PD_MODES {
        let p = pt(&body, mode);
        assert!(build(&p).is_err(), "{:?}: the default capacity", mode);
        let got = with_text_line_cap(128, || prints(&queue(&p), 480));
        assert!(got.contains(&"o: 99".to_string()), "{:?} {:?}", mode, got);
        assert!(got.contains(&"s: 99".to_string()), "{:?} {:?}", mode, got);
    }
}
