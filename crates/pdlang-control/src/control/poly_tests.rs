//! Tests of the `poly` box. hvcc mode builds it from hvcc's libs/pd/poly.pd, which the loader supplies (the embedded
//! text) when no `poly.pd` is found, so the control layer sees the body and never a `poly` box; a `poly.pd` on `-I`
//! wins, as in hvcc. libpd and pdlang mode lower the box on the run-time queue (`poly.rs`, pure-data f009fd8d
//! src/x_midi.c:981-1139): the lowering run through `desugar_gui` and `ControlPlan::build` on the queue's reference
//! machine, and every refusal. The renders against libpd are the compliance suite's `p275` rows
//! (`tests/cases/vanobj.mk`).
use super::super::*;
use super::{
    PD_POLY_ARGS_REFUSAL, PD_POLY_CAP_REFUSAL, PD_POLY_INLET1_REFUSAL, PD_POLY_MSG_REFUSAL,
    PD_POLY_REENTER_REFUSAL, PD_POLY_RESIZE_REFUSAL, POLY_CAP,
};
use crate::pdparse::CompatMode;
use crate::pdtree::{load_patch_file_include, LoadError};
use pdlang_front::diag::Diag;

/// hvcc's tests/pd/control/test-poly.pd, cut down: a loadbang drives two notes into `poly 8 1`, whose three outlets go
/// to a `pack 0 0 0` and a `print`.
const POLY: &str = "#N canvas 0 0 400 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 60 64;\n\
#X obj 10 70 poly 8 1;\n#X obj 10 100 pack 0 0 0;\n#X obj 10 130 print;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 2 2 3 2;\n\
#X connect 3 0 4 0;\n";

/// A fresh directory for one test (no `poly.pd` in it unless the test writes one).
fn scratch_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pdlang_poly_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("creates the dir");
    d
}

fn load(
    dir: &std::path::Path,
    text: &str,
    mode: CompatMode,
    include: &[String],
) -> Result<Patch, LoadError> {
    let path = dir.join("p.pd").display().to_string();
    load_patch_file_include(&path, text, mode, include).map(|(p, _)| p)
}

fn names(p: &Patch) -> Vec<&str> {
    p.nodes.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn hvcc_mode_lowers_the_poly_box_from_the_embedded_body() {
    let dir = scratch_dir("embedded");
    let p = load(&dir, POLY, CompatMode::Hvcc, &[]).expect("loads");
    // The box is the body of hvcc's poly.pd: its voice tables are in the patch, the `poly` class is not.
    assert!(!names(&p).contains(&"poly"), "{:?}", names(&p));
    assert_eq!(names(&p).iter().filter(|n| **n == "table").count(), 3);
    assert!(
        matches!(ControlPlan::build(&p), Ok(Some(_))),
        "no plan for the lowered poly"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The voice count of the first `table` of `p`: `table $0-pitches $1`, `$1` the box's first argument.
fn voices(p: &Patch) -> f64 {
    let t = p.nodes.iter().find(|n| n.name == "table").expect("a table");
    t.args[1].as_num().expect("a size")
}

/// hvcc resolves a missing `$N` of poly.pd's top canvas to its `@hv_arg` default (`NumVoices` 1, `VoiceStealing` 0),
/// and a missing `$N` in one of its sub-patches, which hold no `@hv_arg`, to `0`.
#[test]
fn a_poly_with_fewer_arguments_takes_the_hv_arg_defaults_in_its_top_canvas() {
    let dir = scratch_dir("defaults");
    for (args, n) in [("", 1.0), (" 4", 4.0), (" 4 1", 4.0), (" 64 1", 64.0)] {
        let text = format!(
            "#N canvas 0 0 400 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 print;\n\
#X obj 100 70 poly{};\n#X connect 0 0 1 0;\n",
            args
        );
        let p = load(&dir, &text, CompatMode::Hvcc, &[]).expect("loads");
        assert!(!names(&p).contains(&"poly"), "{:?}", names(&p));
        assert_eq!(voices(&p), n, "poly{}", args);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_poly_pd_in_the_files_dir_or_on_the_include_path_wins_over_the_embedded_text() {
    let own = "#N canvas 0 0 200 200 10;\n#X obj 10 10 inlet;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n";
    // beside the patch
    let dir = scratch_dir("beside");
    std::fs::write(dir.join("poly.pd"), own).expect("writes");
    let p = load(&dir, POLY, CompatMode::Hvcc, &[]).expect("loads");
    assert!(!names(&p).contains(&"table"), "{:?}", names(&p));
    // on -I
    let inc = scratch_dir("inc");
    std::fs::write(inc.join("poly.pd"), own).expect("writes");
    let dir2 = scratch_dir("root");
    let p = load(&dir2, POLY, CompatMode::Hvcc, &[inc.display().to_string()]).expect("loads");
    assert!(!names(&p).contains(&"table"), "{:?}", names(&p));
    for d in [dir, inc, dir2] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// hvcc numbers `$0` per library instance: a `poly` takes 76 of them (the embedded body's own instances included),
/// so the user abstraction after it gets 1002 + 76, as when the box was a counted library class.
#[test]
fn a_poly_box_costs_the_dollar_zero_count_hvcc_measured() {
    let dir = scratch_dir("dollar0");
    std::fs::write(
        dir.join("lab.pd"),
        "#N canvas 0 0 200 200 10;\n#X obj 10 10 print \\$0-x;\n",
    )
    .expect("writes");
    let text = "#N canvas 0 0 400 400 10;\n#X obj 10 10 poly 4 1;\n#X obj 10 40 lab;\n";
    let p = load(&dir, text, CompatMode::Hvcc, &[]).expect("loads");
    let print = p.nodes.iter().find(|n| n.name == "print").expect("print");
    assert_eq!(print.args, vec![Arg::Sym("1078-x".to_string())]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_pd_modes_build_a_plan_for_the_poly_box_and_hvcc_mode_still_expands_the_body() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let dir = scratch_dir("pdmode");
        let p = load(&dir, POLY, mode, &[]).expect("loads");
        assert!(names(&p).contains(&"poly"), "{:?}: {:?}", mode, names(&p));
        let plan = ControlPlan::build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(
            plan.expect("engaged").queue.is_some(),
            "{:?}: a run-time queue plan",
            mode
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    let dir = scratch_dir("hvccmode");
    let p = load(&dir, POLY, CompatMode::Hvcc, &[]).expect("loads");
    assert!(!names(&p).contains(&"poly"), "{:?}", names(&p));
    assert!(matches!(ControlPlan::build(&p), Ok(Some(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- the lowering on the queue's reference machine ----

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

/// A patch: `[loadbang]` into a `[t b ...]` whose outlets, right to left, send each step's message box into the poly
/// (`args` its creation arguments; a step is (the message text, the poly inlet)); the poly's three outlets go to
/// `[print o0]` (the voice), `[print o1]` (the pitch) and `[print o2]` (the velocity).
fn seq(args: &str, steps: &[(&str, usize)]) -> String {
    let n = steps.len();
    let mut s = String::from("#X obj 0 0 loadbang;\n");
    s += &format!("#X obj 0 0 t{};\n", " b".repeat(n));
    s += &format!("#X obj 0 0 poly{};\n", args);
    s += "#X obj 0 0 print o0;\n#X obj 0 0 print o1;\n#X obj 0 0 print o2;\n";
    for (text, _) in steps {
        s += &format!("#X msg 0 0 {};\n", text);
    }
    s += "#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 2 2 5 0;\n";
    for (k, (_, inlet)) in steps.iter().enumerate() {
        let m = 6 + k;
        s += &format!("#X connect 1 {} {} 0;\n", n - 1 - k, m);
        s += &format!("#X connect {} 0 2 {};\n", m, inlet);
    }
    s
}

fn run(args: &str, steps: &[(&str, usize)]) -> Vec<String> {
    let body = seq(args, steps);
    let a = qprints(&pt(&body, CompatMode::Libpd));
    assert_eq!(
        a,
        qprints(&pt(&body, CompatMode::Pdlang)),
        "the two pd modes agree"
    );
    a
}

/// The prints of the notes, as (velocity, pitch, voice) triples in the order Pd's outlets fire.
fn notes(t: &[(&str, &str, &str)]) -> Vec<String> {
    t.iter()
        .flat_map(|(v, p, n)| {
            [
                format!("@0 o2: {}", v),
                format!("@0 o1: {}", p),
                format!("@0 o0: {}", n),
            ]
        })
        .collect()
}

/// A step list that sets the velocity first.
fn vel(v: &'static str) -> (&'static str, usize) {
    (v, 1)
}

#[test]
fn notes_take_the_vacant_voices_in_order_and_fire_the_outlets_right_to_left() {
    let got = run(" 4", &[vel("100"), ("60", 0), ("64", 0), ("67", 0)]);
    assert_eq!(
        got,
        notes(&[("100", "60", "1"), ("100", "64", "2"), ("100", "67", "3")])
    );
}

#[test]
fn a_full_poly_with_stealing_flushes_the_oldest_voice_and_gives_it_the_note() {
    let got = run(
        " 2 1",
        &[vel("100"), ("60", 0), ("64", 0), ("67", 0), ("69", 0)],
    );
    // 67 takes voice 1 (serial 0): its flush, then the note; 69 takes voice 2 (serial 1) the same way.
    assert_eq!(
        got,
        notes(&[
            ("100", "60", "1"),
            ("100", "64", "2"),
            ("0", "60", "1"),
            ("100", "67", "1"),
            ("0", "64", "2"),
            ("100", "69", "2"),
        ])
    );
}

#[test]
fn a_full_poly_without_stealing_outputs_nothing_for_the_extra_note() {
    let got = run(" 2 0", &[vel("100"), ("60", 0), ("64", 0), ("67", 0)]);
    assert_eq!(got, notes(&[("100", "60", "1"), ("100", "64", "2")]));
    // a bare `poly 2` has the flag clear as well
    let got = run(" 2", &[vel("100"), ("60", 0), ("64", 0), ("67", 0)]);
    assert_eq!(got, notes(&[("100", "60", "1"), ("100", "64", "2")]));
}

#[test]
fn a_note_off_flushes_the_oldest_voice_holding_the_pitch_and_the_freed_voice_is_taken_last() {
    let got = run(
        " 3",
        &[
            vel("100"),
            ("60", 0),
            ("60", 0),
            vel("0"),
            ("60", 0),
            vel("100"),
            ("62", 0),
            ("64", 0),
        ],
    );
    // the off takes voice 1 (the older 60); the next note takes voice 3 (never used, serial 0) before voice 1
    // (freed, serial 2), and the one after that voice 1.
    assert_eq!(
        got,
        notes(&[
            ("100", "60", "1"),
            ("100", "60", "2"),
            ("0", "60", "1"),
            ("100", "62", "3"),
            ("100", "64", "1"),
        ])
    );
}

#[test]
fn a_note_off_for_a_pitch_not_held_outputs_nothing() {
    let got = run(
        " 2",
        &[
            vel("100"),
            ("60", 0),
            vel("0"),
            ("61", 0),
            ("60", 0),
            ("60", 0),
        ],
    );
    assert_eq!(got, notes(&[("100", "60", "1"), ("0", "60", "1")]));
}

#[test]
fn a_negative_velocity_is_a_note_off() {
    let got = run(" 2", &[vel("100"), ("60", 0), vel("-5"), ("60", 0)]);
    assert_eq!(got, notes(&[("100", "60", "1"), ("0", "60", "1")]));
}

#[test]
fn stop_flushes_every_used_voice_in_index_order() {
    let got = run(
        " 4",
        &[
            vel("100"),
            ("60", 0),
            ("62", 0),
            ("64", 0),
            vel("0"),
            ("62", 0),
            ("stop", 0),
        ],
    );
    assert_eq!(
        got,
        notes(&[
            ("100", "60", "1"),
            ("100", "62", "2"),
            ("100", "64", "3"),
            ("0", "62", "2"),
            ("0", "60", "1"),
            ("0", "64", "3"),
        ])
    );
}

#[test]
fn clear_makes_every_voice_vacant_without_output() {
    let got = run(
        " 2",
        &[
            vel("100"),
            ("60", 0),
            ("64", 0),
            ("clear", 0),
            ("70", 0),
            ("72", 0),
            ("stop", 0),
        ],
    );
    assert_eq!(
        got,
        notes(&[
            ("100", "60", "1"),
            ("100", "64", "2"),
            ("100", "70", "1"),
            ("100", "72", "2"),
            ("0", "70", "1"),
            ("0", "72", "2"),
        ])
    );
}

#[test]
fn steal_sets_the_flag_mid_stream() {
    let got = run(
        " 1",
        &[
            vel("100"),
            ("60", 0),
            ("62", 0),
            ("steal 1", 0),
            ("64", 0),
            ("steal 0", 0),
            ("66", 0),
        ],
    );
    assert_eq!(
        got,
        notes(&[("100", "60", "1"), ("0", "60", "1"), ("100", "64", "1")])
    );
}

#[test]
fn a_bare_poly_has_one_voice() {
    let got = run(
        "",
        &[
            vel("100"),
            ("60", 0),
            ("62", 0),
            vel("0"),
            ("60", 0),
            vel("100"),
            ("62", 0),
        ],
    );
    assert_eq!(
        got,
        notes(&[("100", "60", "1"), ("0", "60", "1"), ("100", "62", "1")])
    );
}

#[test]
fn the_voice_count_is_truncated_and_below_one_is_one() {
    let two = notes(&[("100", "60", "1"), ("100", "64", "2")]);
    assert_eq!(
        run(" 2.9", &[vel("100"), ("60", 0), ("64", 0), ("67", 0)]),
        two
    );
    let one = notes(&[("100", "60", "1")]);
    assert_eq!(run(" 0", &[vel("100"), ("60", 0), ("64", 0)]), one);
    assert_eq!(run(" -3", &[vel("100"), ("60", 0), ("64", 0)]), one);
    assert_eq!(run(" 0.5", &[vel("100"), ("60", 0), ("64", 0)]), one);
}

#[test]
fn a_third_creation_argument_is_ignored() {
    let got = run(" 2 0 7", &[vel("100"), ("60", 0), ("64", 0), ("67", 0)]);
    assert_eq!(got, notes(&[("100", "60", "1"), ("100", "64", "2")]));
}

#[test]
fn a_list_sets_the_velocity_from_atom_one_then_plays_atom_zero() {
    // `60 100` plays 60 at velocity 100; `60 0` is a note off; `62 80 9` plays 62 at 80 (the third atom has no inlet)
    let got = run(
        " 2",
        &[("60 100", 0), ("60 0", 0), ("62 80 9", 0), ("64", 0)],
    );
    assert_eq!(
        got,
        notes(&[
            ("100", "60", "1"),
            ("0", "60", "1"),
            ("80", "62", "2"),
            ("80", "64", "1"),
        ])
    );
}

#[test]
fn the_right_inlet_velocity_is_kept_between_floats() {
    let got = run(
        " 3",
        &[
            vel("100"),
            ("60", 0),
            vel("50"),
            ("62", 0),
            vel("0.5"),
            ("64", 0),
        ],
    );
    assert_eq!(
        got,
        notes(&[("100", "60", "1"), ("50", "62", "2"), ("0.5", "64", "3")])
    );
}

#[test]
fn a_float_before_any_velocity_is_a_note_off_of_nothing() {
    assert_eq!(run(" 2", &[("60", 0), ("61", 0)]), Vec::<String>::new());
}

#[test]
fn a_bang_or_list_into_the_velocity_inlet_posts_inlet_wrong_and_changes_nothing() {
    // The velocity stays 0 after both, so the float is a note off of nothing.
    let got = run(" 2", &[("bang", 1), ("1 2", 1), ("60", 0)]);
    assert_eq!(
        got,
        vec![
            "@0 error: inlet: expected 'float' but got 'bang'",
            "@0 error: inlet: expected 'float' but got 'list'"
        ]
    );
}

#[test]
fn a_bang_into_the_left_inlet_posts_no_method_and_changes_nothing() {
    // Between a note on and its note off: the post, then the note off flushes the voice as if no bang came.
    let got = run(
        " 2",
        &[("100", 1), ("60", 0), ("bang", 0), ("0", 1), ("60", 0)],
    );
    assert_eq!(
        got,
        vec![
            "@0 o2: 100",
            "@0 o1: 60",
            "@0 o0: 1",
            "@0 error: poly: no method for 'bang'",
            "@0 o2: 0",
            "@0 o1: 60",
            "@0 o0: 1"
        ]
    );
}

#[test]
fn a_poly_voice_search_covers_the_largest_voice_count() {
    let mut steps = vec![vel("100")];
    let pitches: Vec<String> = (0..POLY_CAP + 1).map(|k| (60 + k).to_string()).collect();
    for p in &pitches {
        steps.push((p.as_str(), 0));
    }
    let got = run(&format!(" {} 1", POLY_CAP), &steps);
    // every voice in turn, then the extra note steals voice 1
    let voices: Vec<String> = got
        .iter()
        .filter(|l| l.contains(" o0: "))
        .map(|l| l.rsplit(' ').next().unwrap().to_string())
        .collect();
    let want: Vec<String> = (1..=POLY_CAP)
        .chain([1, 1])
        .map(|v| v.to_string())
        .collect();
    assert_eq!(voices, want);
}

/// Pd's `poly` (x_midi.c:1006-1131) restated on plain integers: the voices' (pitch, used, serial), the counter, the
/// velocity and the steal flag. `step` returns the (velocity, pitch, voice) triples one message outputs, in order.
struct PolyModel {
    v: Vec<(i64, bool, u64)>,
    counter: u64,
    vel: i64,
    steal: bool,
}

impl PolyModel {
    fn flush(&mut self, i: usize, out: &mut Vec<(i64, i64, usize)>) {
        out.push((0, self.v[i].0, i + 1));
        self.v[i].1 = false;
        self.v[i].2 = self.counter;
        self.counter += 1;
    }

    fn step(&mut self, msg: &str) -> Vec<(i64, i64, usize)> {
        let mut out = Vec::new();
        let words: Vec<&str> = msg.split(' ').collect();
        match words.as_slice() {
            ["stop"] => {
                for i in 0..self.v.len() {
                    if self.v[i].1 {
                        self.flush(i, &mut out);
                    }
                }
            }
            ["clear"] => self.v.iter_mut().for_each(|x| {
                x.1 = false;
                x.2 = 0;
            }),
            ["steal", f] => self.steal = f.parse::<f64>().unwrap() != 0.0,
            [f] => {
                let f: i64 = f.parse().unwrap();
                if self.vel > 0 {
                    // the smallest serial wins, the lowest index among equals (a strict `<`)
                    let pick = |used: bool| {
                        (0..self.v.len()).filter(|&i| self.v[i].1 == used).fold(
                            None,
                            |b: Option<usize>, i| match b {
                                Some(j) if self.v[j].2 <= self.v[i].2 => Some(j),
                                _ => Some(i),
                            },
                        )
                    };
                    let target = pick(false).or(if self.steal { pick(true) } else { None });
                    if let Some(i) = target {
                        if self.v[i].1 {
                            self.flush(i, &mut out);
                        }
                        out.push((self.vel, f, i + 1));
                        self.v[i] = (f, true, self.counter);
                        self.counter += 1;
                    }
                } else if let Some(i) = (0..self.v.len())
                    .filter(|&i| self.v[i].1 && self.v[i].0 == f)
                    .fold(None, |b: Option<usize>, i| match b {
                        Some(j) if self.v[j].2 <= self.v[i].2 => Some(j),
                        _ => Some(i),
                    })
                {
                    self.flush(i, &mut out);
                }
            }
            _ => unreachable!("{}", msg),
        }
        out
    }
}

#[test]
fn random_streams_follow_pds_poly_on_voice_counts_up_to_the_cap() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for (voices, steal) in [(1, 0), (3, 1), (5, 0), (7, 1), (POLY_CAP, 1)] {
        let mut model = PolyModel {
            v: vec![(0, false, 0); voices],
            counter: 0,
            vel: 0,
            steal: steal != 0,
        };
        let mut texts: Vec<String> = Vec::new();
        let mut inlets: Vec<usize> = Vec::new();
        for _ in 0..60 {
            let (t, i) = match next(14) {
                0 => ("stop".to_string(), 0),
                1 => ("clear".to_string(), 0),
                2 => (format!("steal {}", next(2)), 0),
                3..=5 => (["100", "64", "0", "-1"][next(4) as usize].to_string(), 1),
                _ => ((60 + next(6)).to_string(), 0),
            };
            texts.push(t);
            inlets.push(i);
        }
        let steps: Vec<(&str, usize)> = texts
            .iter()
            .zip(&inlets)
            .map(|(t, i)| (t.as_str(), *i))
            .collect();
        let mut want = Vec::new();
        for (t, i) in &steps {
            if *i == 1 {
                model.vel = t.parse().unwrap();
            } else {
                want.extend(notes(
                    &model
                        .step(t)
                        .iter()
                        .map(|(v, p, n)| (v.to_string(), p.to_string(), n.to_string()))
                        .collect::<Vec<_>>()
                        .iter()
                        .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
                        .collect::<Vec<_>>(),
                ));
            }
        }
        assert_eq!(
            run(&format!(" {} {}", voices, steal), &steps),
            want,
            "{} voices, steal {}",
            voices,
            steal
        );
    }
}

// ---- the refusals ----

#[test]
fn a_voice_count_past_the_cap_is_refused_by_name() {
    for m in PD_MODES {
        for a in [" 17", " 1000", " 17.5 1", " 100000"] {
            let e = refusal(&pt(&seq(a, &[("60", 0)]), m));
            assert!(e.contains(PD_POLY_CAP_REFUSAL), "{}: {}", a, e);
        }
        // the cap itself is lowered, and so is a count that truncates to it
        for a in [" 16", " 16.9"] {
            let _ = qprints(&pt(&seq(a, &[("60", 0)]), m));
        }
    }
}

#[test]
fn a_non_float_creation_argument_is_refused_by_name() {
    for m in PD_MODES {
        for a in [" x", " 4 x", " x 1"] {
            let e = refusal(&pt(&seq(a, &[("60", 0)]), m));
            assert!(e.contains(PD_POLY_ARGS_REFUSAL), "{}: {}", a, e);
        }
        // past the second argument Pd ignores what it is
        let _ = qprints(&pt(&seq(" 4 1 x", &[("60", 0)]), m));
    }
}

#[test]
fn resize_and_every_other_message_the_poly_has_no_method_for_are_refused_by_name() {
    for m in PD_MODES {
        let e = refusal(&pt(&seq(" 4", &[("resize 8", 0)]), m));
        assert!(e.contains(PD_POLY_RESIZE_REFUSAL), "{}", e);
        for text in [
            "foo", "symbol a", "stop 1", "clear 1", "steal", "steal a", "60 a",
        ] {
            let e = refusal(&pt(&seq(" 4", &[(text, 0)]), m));
            assert!(e.contains(PD_POLY_MSG_REFUSAL), "{}: {}", text, e);
        }
    }
}

#[test]
fn a_symbol_or_selector_into_the_velocity_inlet_is_refused_by_name() {
    for m in PD_MODES {
        for text in ["foo", "symbol a", "stop", "clear"] {
            let e = refusal(&pt(&seq(" 4", &[(text, 1)]), m));
            assert!(e.contains(PD_POLY_INLET1_REFUSAL), "{}: {}", text, e);
        }
    }
}

/// A poly 2 played by a loadbang (velocity 100, then a 60), its outlet `out` wired to inlet `inl` of itself.
fn feedback(out: usize, inl: usize) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 100;\n#X msg 0 0 60;\n#X obj 0 0 poly 2;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 {} 3 {};\n",
        out, inl
    )
}

#[test]
fn an_output_that_feeds_back_into_its_own_poly_is_refused() {
    // Pd runs a message that comes back from an outlet in the middle of the outputs (no guard), on voice state it has
    // not updated yet. A float of the same shape into the same inlet may be the queue's own synchronous-loop refusal
    // first (it names the poly too); every other path reaches `poly.rs`'s, by name.
    for m in PD_MODES {
        for (out, inl) in [(0, 0), (1, 0), (2, 0)] {
            let e = refusal(&pt(&feedback(out, inl), m));
            assert!(
                e.contains("`poly` (node 3)")
                    && (e.contains("synchronous message loop")
                        || e.contains(PD_POLY_REENTER_REFUSAL)),
                "{} -> {}: {}",
                out,
                inl,
                e
            );
        }
        for (out, inl) in [(0, 1), (1, 1), (2, 1)] {
            let e = refusal(&pt(&feedback(out, inl), m));
            assert!(
                e.contains(PD_POLY_REENTER_REFUSAL),
                "{} -> {}: {}",
                out,
                inl,
                e
            );
        }
    }
}

#[test]
fn an_output_that_reaches_its_own_poly_through_a_stop_or_a_clear_is_refused_by_name() {
    // the voice outlet bangs a message box that sends `stop` (or `clear`) back into the poly that is outputting
    for what in ["stop", "clear", "steal 1"] {
        let text = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 100;\n#X msg 0 0 60;\n#X obj 0 0 poly 2;\n#X obj 0 0 t b;\n\
             #X msg 0 0 {};\n#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
            what
        );
        for m in PD_MODES {
            let e = refusal(&pt(&text, m));
            assert!(e.contains(PD_POLY_REENTER_REFUSAL), "{}: {}", what, e);
        }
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

/// The statements of every dispatch body of the plan of `seq(args, steps)` (the flat program).
fn plan_size(args: &str, steps: &[(&str, usize)]) -> usize {
    let q = build(&pt(&seq(args, steps), CompatMode::Pdlang))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("queue");
    q.targets.iter().map(|t| stmts(&t.body)).sum()
}

#[test]
fn the_emitted_program_stays_small_per_message() {
    // The whole flat program of a patch of one message into a 16-voice poly with its three outlets printed (the
    // loadbang chain and the prints included): a float is the velocity test, a search per voice for the note on and
    // another for the note off, `stop` one flush per voice.
    let size = |m: &str| plan_size(&format!(" {}", POLY_CAP), &[(m, 0)]);
    assert_eq!((size("60"), size("stop"), size("clear")), (449, 176, 32));
}
