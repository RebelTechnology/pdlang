//! Written `text` on the pd-mode queue (text.rs, "Written texts"): the shape fixpoint (finite, capped, refused),
//! each writer's lowering (`text set` / `insert` / `delete`, `text define`'s `clear` / `set` / `addline`) and the
//! readers over the cells, on the queue's reference machine, the line capacity's drop and its one post, and every
//! refusal by name. The renders against libpd are the p199 rows of the compliance test suite
//! (tests/cases/vanobj.mk, the patches in tests/patches/vanobj).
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

fn probe(name: &str, mode: CompatMode) -> Patch {
    let path = format!(
        "{}/../../tests/patches/vanobj/{}.pd",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let src = std::fs::read_to_string(&path).expect("probe");
    let mut p = crate::pdtree::parse_patch_file("t.pd", &src).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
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

/// A metro (10 ms) counting 0, 1, .. (object 2, `[f]`) from a loadbang, then `rest` (objects from 4, wires
/// included) and an idle `[r pin]`.
fn ticks(rest: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n{}#X obj 0 0 r pin;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n",
        rest
    )
}

/// Each tick: the counter inserted by `writer` (object 5, its line inlet unfed), then line `line` read (`[print
/// g]`, its terminator `[print t]`) and the line count (`[print n]`). `contents`: the `-k` record, if any.
fn writer_patch(writer: &str, contents: &str, line: &str) -> String {
    let def = if contents.is_empty() {
        "#X obj 0 0 text define \\$0-t;\n".to_string()
    } else {
        format!("#X obj 0 0 text define -k \\$0-t;\n#A set {};\n", contents)
    };
    ticks(&format!(
        "#X obj 0 0 t b f;\n#X obj 0 0 {};\n{}#X msg 0 0 {};\n#X obj 0 0 text get \\$0-t;\n\
         #X obj 0 0 print g;\n#X obj 0 0 print t;\n#X obj 0 0 text size \\$0-t;\n#X obj 0 0 print n;\n\
         #X obj 0 0 t b b;\n#X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 4 0 13 0;\n#X connect 13 1 7 0;\n\
         #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 8 1 10 0;\n#X connect 13 0 11 0;\n#X connect 11 0 12 0;\n",
        writer, def, line
    ))
}

/// The prints of the first `k` ticks.
fn run_ticks(body: &str, mode: CompatMode, k: u64) -> Vec<String> {
    prints(&queue(&pt(body, mode)), 480 * (k - 1) + 240)
}

fn v(x: &[&str]) -> Vec<String> {
    x.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_line_capacity_is_a_named_constant() {
    assert_eq!(TEXT_LINE_CAP, 64);
    // Outside a `with_text_line_cap` scope the capacity is the default, and a scope restores it.
    assert_eq!(text_line_cap(), TEXT_LINE_CAP);
    with_text_line_cap(7, || assert_eq!(text_line_cap(), 7));
    assert_eq!(text_line_cap(), TEXT_LINE_CAP);
    // A written text holds its count, the post flag, a shape index per line and `w` atoms per line.
    let q = queue(&pt(
        &writer_patch("text insert \\$0-t", "", "0"),
        CompatMode::Libpd,
    ));
    let words = 2 + text_line_cap() * (1 + 1);
    assert!(q.cells.len() >= words, "{}", q.cells.len());
}

#[test]
fn a_smaller_capacity_drops_the_write_past_it_and_posts_once() {
    for mode in PD_MODES {
        let out = with_text_line_cap(4, || {
            run_ticks(&writer_patch("text insert \\$0-t 1e+09", "", "3"), mode, 8)
        });
        let posts: Vec<&String> = out.iter().filter(|s| s.starts_with("error:")).collect();
        assert_eq!(posts.len(), 1, "{:?}", posts);
        assert!(
            posts[0].ends_with(": line capacity 4 full: write dropped"),
            "{}",
            posts[0]
        );
        // The 5th write (tick 5) is the first dropped one: the count stays 4.
        assert!(out.ends_with(&v(&["t: 0", "g: 3", "n: 4"])), "{:?}", out);
        let k = out
            .iter()
            .position(|s| s.starts_with("error:"))
            .expect("post");
        assert_eq!(out[k - 1], "n: 4");
    }
}

#[test]
fn a_larger_capacity_holds_lines_past_the_default() {
    for mode in PD_MODES {
        // 100 inserts at the front: the first one ends at line 99.
        let out = with_text_line_cap(128, || {
            run_ticks(&writer_patch("text insert \\$0-t", "", "99"), mode, 100)
        });
        assert!(
            out.iter().all(|s| !s.starts_with("error:")),
            "{:?}",
            out.iter().find(|s| s.starts_with("error:"))
        );
        assert!(
            out.ends_with(&v(&["t: 0", "g: 0", "n: 100"])),
            "{:?}",
            &out[out.len() - 3..]
        );
    }
}

#[test]
fn insert_at_the_front_is_a_stack() {
    for mode in PD_MODES {
        assert_eq!(
            run_ticks(&writer_patch("text insert \\$0-t", "", "0"), mode, 3),
            v(&["t: 0", "g: 0", "n: 1", "t: 0", "g: 1", "n: 2", "t: 0", "g: 2", "n: 3"])
        );
        // Line 1 of the same stack: past the end after the first insert.
        assert_eq!(
            run_ticks(&writer_patch("text insert \\$0-t", "", "1"), mode, 3),
            v(&["t: 2", "g: bang", "n: 1", "t: 0", "g: 0", "n: 2", "t: 0", "g: 1", "n: 3"])
        );
    }
}

#[test]
fn insert_past_the_end_appends_after_the_k_contents() {
    for mode in PD_MODES {
        assert_eq!(
            run_ticks(
                &writer_patch("text insert \\$0-t 1e+16", "a \\; b c \\,", "1"),
                mode,
                2
            ),
            v(&["t: 1", "g: list b c", "n: 3", "t: 1", "g: list b c", "n: 4"])
        );
        // The new lines: line 2 (the first insert), `;`-terminated.
        assert_eq!(
            run_ticks(
                &writer_patch("text insert \\$0-t 1e+16", "a \\; b c \\,", "2"),
                mode,
                2
            ),
            v(&["t: 0", "g: 0", "n: 3", "t: 0", "g: 0", "n: 4"])
        );
    }
}

#[test]
fn text_set_replaces_a_line_keeping_its_terminator_and_appends_past_the_end() {
    for mode in PD_MODES {
        // Line 1 (`b c ,`) becomes the counter, still `,`-ended.
        assert_eq!(
            run_ticks(
                &writer_patch("text set \\$0-t 1", "a \\; b c \\,", "1"),
                mode,
                2
            ),
            v(&["t: 1", "g: 0", "n: 2", "t: 1", "g: 1", "n: 2"])
        );
        // Line 5 is past the end: each set appends a line.
        assert_eq!(
            run_ticks(&writer_patch("text set \\$0-t 5", "a \\;", "1"), mode, 3),
            v(&["t: 0", "g: 0", "n: 2", "t: 0", "g: 0", "n: 3", "t: 0", "g: 0", "n: 4"])
        );
    }
}

#[test]
fn a_field_write_changes_the_lines_shape_and_drops_atoms_past_its_end() {
    for mode in PD_MODES {
        // Field 1 of line 0 (`x 1 2`): the counter, then the shape stays `s f f`.
        assert_eq!(
            run_ticks(
                &writer_patch("text set \\$0-t 0 1", "x 1 2 \\;", "0"),
                mode,
                2
            ),
            v(&[
                "t: 0",
                "g: list x 0 2",
                "n: 1",
                "t: 0",
                "g: list x 1 2",
                "n: 1"
            ])
        );
    }
    // A symbol into a float field (`list y z` from field 1 of `1 2 3`: two atoms), and one past the line's end
    // (`list y z w` from field 2: only `y` fits).
    let body = |field: &str, m: &str| {
        ticks(&format!(
            "#X obj 0 0 t b b;\n#X msg 0 0 {};\n#X obj 0 0 text set \\$0-t 0 {};\n#X obj 0 0 text define -k \\$0-t;\n\
             #A set 1 2 3 \\;;\n#X msg 0 0 0;\n#X obj 0 0 text get \\$0-t;\n#X obj 0 0 print g;\n\
             #X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 0;\n#X connect 4 0 8 0;\n#X connect 8 0 9 0;\n\
             #X connect 9 0 10 0;\n",
            m, field
        ))
    };
    for mode in PD_MODES {
        assert_eq!(run_ticks(&body("1", "list y z"), mode, 1), v(&["g: 1 y z"]));
        assert_eq!(
            run_ticks(&body("2", "list y z w"), mode, 1),
            v(&["g: 1 2 y"])
        );
    }
}

#[test]
fn text_delete_removes_a_line_or_every_line_below_zero() {
    // Each tick: insert the counter at the end, then delete line `k`, then read line 0 and the count.
    let body = |k: &str| {
        ticks(&format!(
            "#X obj 0 0 t b b f;\n#X obj 0 0 text insert \\$0-t 1e+09;\n#X obj 0 0 text define -k \\$0-t;\n\
             #A set 7 \\; 8 \\;;\n#X msg 0 0 {};\n#X obj 0 0 text delete \\$0-t;\n#X msg 0 0 0;\n\
             #X obj 0 0 text get \\$0-t;\n#X obj 0 0 print g;\n#X obj 0 0 text size \\$0-t;\n#X obj 0 0 print n;\n\
             #X obj 0 0 t b b;\n#X connect 2 0 4 0;\n#X connect 4 2 5 0;\n#X connect 4 1 7 0;\n#X connect 7 0 8 0;\n\
             #X connect 4 0 14 0;\n#X connect 14 1 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
             #X connect 14 0 12 0;\n#X connect 12 0 13 0;\n",
            k
        ))
    };
    for mode in PD_MODES {
        // Line 0 each time: 7, 8, then the counters.
        assert_eq!(
            run_ticks(&body("0"), mode, 3),
            v(&["g: 8", "n: 2", "g: 0", "n: 2", "g: 1", "n: 2"])
        );
        // The last line (2 after the insert): line 0 stays 7.
        assert_eq!(
            run_ticks(&body("2"), mode, 2),
            v(&["g: 7", "n: 2", "g: 7", "n: 2"])
        );
        // Below 0: every line (the next tick's insert is then the only line).
        assert_eq!(
            run_ticks(&body("-1"), mode, 2),
            v(&["g: bang", "n: 0", "g: bang", "n: 0"])
        );
        // Past the end: nothing (Pd posts "line number out of range"; no post here).
        assert_eq!(
            run_ticks(&body("9"), mode, 2),
            v(&["g: 7", "n: 3", "g: 7", "n: 4"])
        );
    }
}

#[test]
fn text_define_clear_and_an_empty_set_empty_the_text() {
    for clear in ["clear", "set"] {
        let body = ticks(&format!(
            "#X obj 0 0 t b b b;\n#X msg 0 0 {};\n#X obj 0 0 text define -k \\$0-t;\n#A set 1 \\; 2 \\;;\n\
             #X obj 0 0 text size \\$0-t;\n#X obj 0 0 print n;\n#X obj 0 0 text insert \\$0-t;\n#X msg 0 0 5;\n\
             #X obj 0 0 sel 1;\n#X connect 2 0 11 0;\n#X connect 11 0 4 0;\n#X connect 4 2 5 0;\n\
             #X connect 5 0 6 0;\n#X connect 4 1 10 0;\n#X connect 10 0 9 0;\n#X connect 4 0 7 0;\n\
             #X connect 7 0 8 0;\n",
            clear
        ));
        for mode in PD_MODES {
            // Tick 1 (`sel 1`): cleared, then one line inserted.
            assert_eq!(run_ticks(&body, mode, 2), v(&["n: 1"]), "{}", clear);
        }
    }
    // `binbuf_restore`'s lines of a `set` / `addline` message: `;` / `,` symbols end lines.
    let a = |s: &str| QAtom::Sym(s.to_string());
    let f = |x: f32| QAtom::F(QV::K(x));
    assert_eq!(
        restored_lines(&[f(1.0), a("x"), a(";"), a("y"), a(",")]),
        Some(vec![(vec![f(1.0), a("x")], false), (vec![a("y")], true)])
    );
    assert_eq!(restored_lines(&[]), Some(vec![]));
    // An unterminated last line, a run-time symbol, a `$` atom.
    assert_eq!(restored_lines(&[f(1.0)]), None);
    assert_eq!(restored_lines(&[QAtom::Id(QV::K(1.0)), a(";")]), None);
    assert_eq!(restored_lines(&[a("$1"), a(";")]), None);
}

#[test]
fn a_write_past_the_capacity_is_dropped_and_posted_once() {
    for mode in PD_MODES {
        let out = run_ticks(
            &writer_patch("text insert \\$0-t 1e+09", "", "63"),
            mode,
            70,
        );
        let posts: Vec<&String> = out.iter().filter(|s| s.starts_with("error:")).collect();
        assert_eq!(posts.len(), 1, "{:?}", posts);
        assert!(
            posts[0].ends_with(": line capacity 64 full: write dropped"),
            "{}",
            posts[0]
        );
        // The count stops at the capacity; line 63 is the 64th insert, 63.
        assert!(
            out.ends_with(&v(&["t: 0", "g: 63", "n: 64"])),
            "{:?}",
            &out[out.len() - 3..]
        );
        // The post comes with the first dropped write (tick 64), before that tick's read.
        let k = out
            .iter()
            .position(|s| s.starts_with("error:"))
            .expect("post");
        assert_eq!(out[k + 1..k + 4], v(&["t: 0", "g: 63", "n: 64"]));
        assert_eq!(out[k - 1], "n: 64");
    }
}

#[test]
fn the_shape_fixpoint_closes_through_reader_writer_chains() {
    // The `-k` lines' shapes seed it; a text no writer names is not in it.
    let p = pt(
        &writer_patch("text insert \\$0-t", "a 1 \\; 2 \\, a 3 \\;", "0"),
        CompatMode::Libpd,
    );
    let seed = text_shape_seed(&p);
    assert_eq!(seed.shapes.len(), 1);
    let s = seed.shapes.values().next().expect("one text");
    assert_eq!(s, &vec![(vec![true, false], false), (vec![false], true)]);
    assert!(text_shape_seed(&pt(
        "#X obj 0 0 text define -k t;\n#A set 1 \\;;\n#X obj 0 0 text get t;\n",
        CompatMode::Libpd
    ))
    .shapes
    .is_empty());
    // A `text define` is written when a message into it can be `clear` / `set` / `addline`: not from a `t b`
    // outlet or a `click` message, but from a `t a` or a `clear` message.
    for (src, written) in [("t b", false), ("t a", true)] {
        let p = pt(
            &format!(
                "#X obj 0 0 {};\n#X msg 0 0 click;\n#X obj 0 0 text define -k t;\n#A set 1 \\;;\n\
                 #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n",
                src
            ),
            CompatMode::Libpd,
        );
        assert_eq!(text_written(&p, "t"), written, "{}", src);
    }
    let p = pt(
        "#X msg 0 0 click \\, clear;\n#X obj 0 0 text define t;\n#X connect 0 0 1 0;\n",
        CompatMode::Libpd,
    );
    assert!(text_written(&p, "t"));
    // Finite: a ring (`text get` -> `text insert` of the same text) and a copy into a second text, both
    // line-exact vs libpd (p199e_closure, a `tests/cases/vanobj.mk` row).
    for mode in PD_MODES {
        let q = queue(&probe("p199e_closure", mode));
        let out = prints(&q, 48 * 45);
        assert_eq!(
            out[..6],
            // Tick 1: `2` is inserted before `a 1` in the copy, whose line 1 is read.
            v(&[
                "ring: list a 1",
                "copy: list a 1",
                "n: 1",
                "ring: 2",
                "copy: list a 1",
                "n: 2"
            ])
        );
    }
    // Capped: a symbol written into field `k` of a 7-float line, for each `k` (each write dispatches on the line's
    // shape): every type sequence of 7 atoms, 128 shapes, past the cap; with 6 such writers, 64 (at the cap).
    let fields = |k: usize| {
        let mut b = String::from(
            "#X obj 0 0 text define -k \\$0-t;\n#A set 1 2 3 4 5 6 7 \\;;\n#X msg 0 0 symbol s;\n",
        );
        b.push_str(&format!("#X obj 0 0 t{};\n", " a".repeat(k)));
        for j in 0..k {
            b.push_str(&format!("#X obj 0 0 text set \\$0-t 0 {};\n", j));
        }
        b.push_str("#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n");
        for j in 0..k {
            b.push_str(&format!("#X connect 6 {} {} 0;\n", j, 7 + j));
        }
        ticks(&b)
    };
    for mode in PD_MODES {
        let e = build(&pt(&fields(7), mode)).expect_err("capped");
        assert!(e.text().contains(PD_TEXT_SHAPE_CAP_REFUSAL), "{}", e);
        assert!(build(&pt(&fields(6), mode)).is_ok());
    }
}

/// `body` refuses with `why` in both pd modes.
fn refuses(body: &str, why: &str) {
    for mode in PD_MODES {
        let e = build(&pt(body, mode)).expect_err(body);
        assert!(e.text().contains(why), "{}\n{}", body, e);
    }
}

#[test]
fn every_unbuilt_use_of_a_written_text_is_refused_by_name() {
    let w = |reader: &str| {
        format!(
            "{}#X obj 0 0 {};\n#X connect 2 0 15 0;\n",
            writer_patch("text insert \\$0-t", "", "0"),
            reader
        )
    };
    // Its whole-text reader `text tolist` (`text search`, a `text get` field from an inlet and `text sequence` are
    // built: text4_tests.rs, text5_tests.rs).
    refuses(&w("text tolist \\$0-t"), PD_TEXT_WRITTEN_READER_REFUSAL);
    // A constant field request some shape is too short for.
    refuses(&w("text get \\$0-t 0 2"), PD_TEXT_FIELD_REFUSAL);
    // `text set`'s field inlet; a constant line number below 0; the name inlets.
    refuses(
        &format!(
            "{}#X obj 0 0 text set \\$0-t;\n#X connect 2 0 15 2;\n",
            writer_patch("text insert \\$0-t", "", "0")
        ),
        PD_TEXT_SET_FIELD_REFUSAL,
    );
    refuses(
        &writer_patch("text insert \\$0-t -1", "", "0"),
        PD_TEXT_WRITE_LINE_REFUSAL,
    );
    refuses(
        &writer_patch("text set \\$0-t -2", "", "0"),
        PD_TEXT_WRITE_LINE_REFUSAL,
    );
    for (box_, inlet) in [
        ("text insert \\$0-t", 2),
        ("text delete \\$0-t", 1),
        ("text set \\$0-t", 3),
    ] {
        refuses(
            &format!(
                "{}#X obj 0 0 {};\n#X msg 0 0 1;\n#X connect 16 0 15 {};\n",
                writer_patch("text insert \\$0-t", "", "0"),
                box_,
                inlet
            ),
            PD_TEXT_NAME_INLET_REFUSAL,
        );
    }
    // `-k` contents with an unterminated last line, or more lines than the capacity.
    refuses(
        &writer_patch("text insert \\$0-t", "1 2", "0"),
        &pd_text_written_contents_refusal(),
    );
    let many = "1 \\; ".repeat(TEXT_LINE_CAP + 1);
    refuses(
        &writer_patch("text insert \\$0-t", &many, "0"),
        &pd_text_written_contents_refusal(),
    );
    // At another `--text-line-cap` the refusal names that cap: 5 lines over a cap of 4 are refused, and the text says
    // `(4, ...)`.
    with_text_line_cap(4, || {
        let why = pd_text_written_contents_refusal();
        assert!(
            why.contains("line capacity (4, `--text-line-cap`)"),
            "{}",
            why
        );
        refuses(
            &writer_patch("text insert \\$0-t", &"1 \\; ".repeat(5), "0"),
            &why,
        );
    });
    assert!(pd_text_written_contents_refusal().contains("line capacity (64, `--text-line-cap`)"));
    // A bang into `text delete` (a float method only) is Pd's post, and the text is unchanged (nomethod_tests.rs).
    for mode in PD_MODES {
        let body = writer_patch("text delete \\$0-t", "1 \\;", "0")
            .replace("#X connect 4 1 5 0;", "#X connect 4 0 5 0;");
        let out = run_ticks(&body, mode, 1);
        assert!(
            out.contains(&"error: text delete: no method for 'bang'".to_string()),
            "{:?}",
            out
        );
        assert!(out.contains(&"n: 1".to_string()), "{:?}", out);
    }
    // A float into `text fromlist` (a list of one atom: an unterminated line); a writer with no name.
    refuses(
        &writer_patch("text fromlist \\$0-t", "", "0"),
        PD_TEXT_FROMLIST_REFUSAL,
    );
    refuses(&writer_patch("text set", "", "0"), PD_TEXT_NO_NAME_REFUSAL);
}

#[test]
fn hvcc_mode_keeps_the_writers_refused() {
    let body = "#X obj 0 0 text define t;\n#X obj 0 0 text insert t;\n#X obj 0 0 text delete t;\n";
    let e = check_lowered_classes(&pt(body, CompatMode::Hvcc)).expect_err("hvcc mode");
    assert!(e.text().contains(B50_NOT_LOWERED), "{}", e);
    for mode in PD_MODES {
        assert!(check_lowered_classes(&pt(body, mode)).is_ok());
    }
}

/// From a loadbang: the message box `msg` into `fromlist` (a `text fromlist` box naming `t`, `-k` contents `7 ;
/// 8 ;`), then the line count (`[print n]`) and line 0 (`[print g]`, its terminator `[print c]`).
fn fromlist_patch(fromlist: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 {};\n#X obj 0 0 {};\n\
         #X obj 0 0 text define -k t;\n#A set 7 \\; 8 \\;;\n#X obj 0 0 text size t;\n#X obj 0 0 print n;\n\
         #X msg 0 0 0;\n#X obj 0 0 text get t;\n#X obj 0 0 print g;\n#X obj 0 0 print c;\n#X obj 0 0 r pin;\n\
         #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 1 1 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 1 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 8 1 10 0;\n",
        msg, fromlist
    )
}

#[test]
fn text_fromlist_is_a_set_of_the_lists_atoms() {
    let run = |msg: &str, mode| {
        prints(
            &queue(&pt(&fromlist_patch("text fromlist t", msg), mode)),
            48,
        )
    };
    for mode in PD_MODES {
        // The list's atoms replace the text; `;` / `,` symbols end lines.
        assert_eq!(
            run("list 1 2 x \\\\\\; 4 \\\\\\;", mode),
            v(&["n: 2", "c: 0", "g: 1 2 x"])
        );
        assert_eq!(
            run("list 5 \\\\\\, 6 \\\\\\;", mode),
            v(&["n: 2", "c: 1", "g: 5"])
        );
        // A list without the `list` selector, led by a float.
        assert_eq!(run("3 4 \\\\\\;", mode), v(&["n: 1", "c: 0", "g: 3 4"]));
        // A bang is an empty list: the text cleared (line 0 past the end: 2, then an empty list).
        assert_eq!(run("bang", mode), v(&["n: 0", "c: 2", "g: bang"]));
        // Two in a row: the second's text.
        assert_eq!(
            run("list 1 \\\\\\; \\, list 2 3 \\\\\\; 9 \\\\\\;", mode),
            v(&["n: 2", "c: 0", "g: 2 3"])
        );
    }
    // A `text fromlist` whose name inlet is fed names the text at run time (`QSim::pd_text_rt_q`): here `t`.
    let body = format!(
        "{}#X msg 0 0 symbol t;\n#X connect 1 3 12 0;\n#X connect 12 0 3 1;\n",
        fromlist_patch("text fromlist u", "list 6 \\\\\\;")
    )
    .replace("#X obj 0 0 t b b b;\n", "#X obj 0 0 t b b b b;\n")
    .replace("#X obj 0 0 r pin;\n", "#X obj 0 0 text define u;\n");
    for mode in PD_MODES {
        assert_eq!(
            prints(&queue(&pt(&body, mode)), 48),
            v(&["n: 1", "c: 0", "g: 6"])
        );
    }
}

#[test]
fn text_fromlist_keeps_a_refusal_that_says_why() {
    // An unterminated last line (a float or a symbol is a list of one atom).
    for msg in ["list 1 2", "1", "symbol x", "list 1 \\\\\\; 2"] {
        refuses(
            &fromlist_patch("text fromlist t", msg),
            PD_TEXT_FROMLIST_REFUSAL,
        );
    }
    // A message led by another selector (Pd: "no method for 'foo'").
    refuses(
        &fromlist_patch("text fromlist t", "foo 1 \\\\\\;"),
        PD_TEXT_MSG_REFUSAL,
    );
    // No name; a pointer client; an extra argument is the front end's (xargs_tests.rs).
    refuses(
        &fromlist_patch("text fromlist", "list 1 \\\\\\;"),
        PD_TEXT_FROMLIST_REFUSAL,
    );
    refuses(
        &fromlist_patch("text fromlist -s st f", "list 1 \\\\\\;"),
        PD_TEXT_POINTER_REFUSAL,
    );
    // hvcc mode keeps the class refused.
    let e = check_lowered_classes(&pt(
        &fromlist_patch("text fromlist t", "list 1 \\\\\\;"),
        CompatMode::Hvcc,
    ))
    .expect_err("hvcc mode");
    assert!(e.text().contains(B50_NOT_LOWERED), "{}", e);
}
