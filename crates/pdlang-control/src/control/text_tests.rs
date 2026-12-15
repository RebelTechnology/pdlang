//! Read-only `text` on the pd-mode queue (text.rs): the contents the front end reads from `#A`, their lines and
//! shapes, the rodata a run-time read builds, what a read prints on the queue's reference machine, the shape cap and
//! every refusal by name. The renders against libpd are the p195 rows of the
//! compliance test suite (tests/cases/vanobj.mk).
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

/// A patch reading `$0-t` (contents `contents`) with `reader` at the line a metro counts 0 .. `m - 1`, its outlets
/// into `[print g]` / `[print t]`.
fn reader_patch(contents: &str, reader: &str, m: u32) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod {};\n\
         #X obj 0 0 {};\n#X obj 0 0 print g;\n#X obj 0 0 print t;\n#X obj 0 0 text define -k \\$0-t;\n\
         #A set {};\n#X obj 0 0 r pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 2 1;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n",
        m, reader, contents
    )
}

fn s(x: &str) -> String {
    x.to_string()
}

#[test]
fn contents_split_into_lines_as_text_nthline_finds_them() {
    let body: Vec<String> = ["set", "1", "a", "\\;", "\\;", "b", "2.5", "\\,", "c"]
        .iter()
        .map(|x| s(x))
        .collect();
    let l = text_lines(&body).expect("contents");
    assert_eq!(
        l,
        vec![
            TxLine {
                atoms: vec![TxAtom::F(1.0), TxAtom::S(s("a"))],
                comma: false
            },
            TxLine {
                atoms: vec![],
                comma: false
            },
            TxLine {
                atoms: vec![TxAtom::S(s("b")), TxAtom::F(2.5)],
                comma: true
            },
            TxLine {
                atoms: vec![TxAtom::S(s("c"))],
                comma: false
            },
        ]
    );
    // No `#A` record: an empty text; a terminated last line adds no line.
    assert_eq!(text_lines(&[]).expect("empty"), Vec::<TxLine>::new());
    let t: Vec<String> = ["set", "x", "\\;"].iter().map(|x| s(x)).collect();
    assert_eq!(text_lines(&t).expect("one").len(), 1);
    // `$` atoms, non-finite numbers, escapes and an `#A` other than `set` are refused.
    for bad in [
        vec!["set", "$1"],
        vec!["set", "a$1"],
        vec!["set", "inf"],
        vec!["set", "a\\b"],
        vec!["set", ","],
        vec!["addline", "1"],
    ] {
        let b: Vec<String> = bad.iter().map(|x| s(x)).collect();
        assert_eq!(text_lines(&b), Err(PD_TEXT_CONTENTS_REFUSAL), "{:?}", bad);
    }
}

#[test]
fn the_front_end_gives_text_define_its_a_record() {
    let p = pt(
        "#X obj 0 0 text define -k foo;\n#A set 1 2 \\; x \\,;\n#X obj 0 0 text d bar;\n\
         #X array arr 2 float 0;\n#A 0 5 6;\n",
        CompatMode::Libpd,
    );
    assert_eq!(
        p.nodes[0].body,
        vec![s("set"), s("1"), s("2"), s("\\;"), s("x"), s("\\,")]
    );
    // The `#A` after an `#X array` is the array's, not the earlier text define's.
    assert!(p.nodes[1].body.is_empty());
    // The tree: no orphan warning for a text define's `#A`; one still for an `#A` that follows neither.
    let ok = crate::pdtree::PdFile::parse(
        "t.pd",
        &format!("{}#X obj 0 0 text define -k foo;\n#A set 1 2;\n", H),
    );
    assert!(!ok.diags.iter().any(|d| d.id == Some("orphan-array-data")));
    let orphan = crate::pdtree::PdFile::parse(
        "t.pd",
        &format!(
            "{}#X obj 0 0 f;\n#A set 1 2;\n#X obj 0 0 text get foo;\n#A set 3;\n",
            H
        ),
    );
    assert_eq!(
        orphan
            .diags
            .iter()
            .filter(|d| d.id == Some("orphan-array-data"))
            .count(),
        2
    );
}

#[test]
fn a_run_time_read_is_rodata_and_a_shape_dispatch() {
    for mode in PD_MODES {
        let p = pt(
            &reader_patch("1 a \\; b 2 3 \\, 4 c \\; d \\;", "text get \\$0-t", 4),
            mode,
        );
        let q = queue(&p);
        // No state for the text: the values (floats and ids), offsets, terminators and shape indices are tables.
        let id = |x: &str| q.syms.iter().position(|y| y == x).expect("interned") as f32;
        let vals = vec![1.0, id("a"), id("b"), 2.0, 3.0, 4.0, id("c"), id("d")];
        assert!(q.tables.contains(&vals), "{:?}", q.tables);
        assert!(q.tables.contains(&vec![0.0, 2.0, 5.0, 7.0]));
        assert!(q.tables.contains(&vec![0.0, 1.0, 0.0, 0.0]));
        assert!(q.tables.contains(&vec![0.0, 1.0, 0.0, 2.0]));
        assert!(
            q.cells.len() < 8,
            "a read-only text holds no cells: {:?}",
            q.cells
        );
        assert_eq!(
            prints(&q, 48 * 45),
            vec![
                "t: 0",
                "g: 1 a",
                "t: 1",
                "g: list b 2 3",
                "t: 0",
                "g: 4 c",
                "t: 0",
                "g: symbol d",
                "t: 0",
                "g: 1 a"
            ]
        );
        // One shape needs no shape table, one terminator no terminator table.
        let q1 = queue(&pt(
            &reader_patch("1 2 \\; 3 4 \\;", "text get \\$0-t", 2),
            mode,
        ));
        assert_eq!(q1.tables, vec![vec![0.0, 2.0], vec![1.0, 2.0, 3.0, 4.0]]);
        assert!(q1.syms.is_empty());
    }
}

#[test]
fn out_of_range_lines_size_and_fields() {
    let m = CompatMode::Libpd;
    // `mod 3` of a 2-line text: line 2 is past the end (2 and an empty list).
    let q = queue(&pt(&reader_patch("5 \\; x \\;", "text get \\$0-t", 3), m));
    assert_eq!(
        prints(&q, 48 * 25),
        vec!["t: 0", "g: 5", "t: 0", "g: symbol x", "t: 2", "g: bang"]
    );
    // `text size`: a float the line's length, -1 past the end.
    let q = queue(&pt(&reader_patch("5 6 \\; \\;", "text size \\$0-t", 3), m));
    assert_eq!(prints(&q, 48 * 25), vec!["g: 2", "g: 0", "g: -1"]);
    // Fields 1 .. 2 of each line; nothing on the right outlet.
    let q = queue(&pt(
        &reader_patch("1 a 2 \\; b 3 c \\;", "text get \\$0-t 1 2", 2),
        m,
    ));
    assert_eq!(prints(&q, 48 * 15), vec!["g: list a 2", "g: 3 c"]);
}

#[test]
fn the_shape_cap_is_a_named_constant() {
    assert_eq!(TEXT_SHAPE_CAP, 64);
    // Lines of 7 atoms whose types spell `k` in binary: `k` distinct shapes.
    let shapes = |k: usize| -> String {
        (0..k)
            .map(|i| {
                let a: Vec<&str> = (0..7)
                    .map(|b| if i >> b & 1 == 1 { "s" } else { "1" })
                    .collect();
                format!("{} \\;", a.join(" "))
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let at = pt(
        &reader_patch(&shapes(TEXT_SHAPE_CAP), "text get \\$0-t", 3),
        CompatMode::Libpd,
    );
    assert!(build(&at).is_ok());
    let over = pt(
        &reader_patch(&shapes(TEXT_SHAPE_CAP + 1), "text get \\$0-t", 3),
        CompatMode::Libpd,
    );
    let e = build(&over).expect_err("over the cap");
    assert!(e.text().contains(PD_TEXT_SHAPE_CAP_REFUSAL), "{}", e);
}

/// `reader` reading `$0-t` refuses with `why` in both pd modes.
fn refuses(body: &str, why: &str) {
    for mode in PD_MODES {
        let e = build(&pt(body, mode)).expect_err(body);
        assert!(e.text().contains(why), "{}\n{}", body, e);
    }
}

/// `body`, refused as it is, becomes `kept` (its extra arguments dropped, one `extra-arguments` warning) in the front
/// end's [`drop_extra_bus_words`], and that builds.
pub(super) fn warns_then_builds(body: &str, kept: &str) {
    for mode in PD_MODES {
        let p = pt(body, mode);
        assert!(build(&p).is_err(), "{}", body);
        let (q, w) = drop_extra_bus_words(&p);
        assert_eq!(q.nodes, pt(kept, mode).nodes, "{}", body);
        assert_eq!(w.len(), 1, "{}: {:?}", body, w);
        assert_eq!(w[0].name, super::super::super::warn::EXTRA_ARGUMENTS);
        build(&q).expect(kept);
    }
}

#[test]
fn every_other_use_is_refused_by_name() {
    let r = |reader: &str| reader_patch("1 2 \\;", reader, 2);
    // The writers `text set` / `insert` / `delete` / `fromlist` are text3_tests.rs's; a float into `text fromlist`
    // is a list of one atom, which leaves an unterminated line.
    refuses(&r("text fromlist \\$0-t"), PD_TEXT_FROMLIST_REFUSAL);
    // The whole-text clients (text2_tests.rs): a float into `text tolist` (bang only), `text sequence`'s `auto`.
    refuses(&r("text tolist \\$0-t"), PD_TEXT_MSG_REFUSAL);
    refuses(&r("text tolist"), PD_TEXT_CLIENT_NO_NAME_REFUSAL);
    refuses(
        &r("text sequence \\$0-t -t 1 msec"),
        PD_TEXT_SEQ_TEMPO_REFUSAL,
    );
    refuses(&r("text frobnicate \\$0-t"), PD_TEXT_SUB_REFUSAL);
    refuses(&r("text get"), PD_TEXT_NO_NAME_REFUSAL);
    refuses(&r("text size"), PD_TEXT_NO_NAME_REFUSAL);
    refuses(&r("text get \\$0-other"), PD_TEXT_NOT_FOUND_REFUSAL);
    refuses(&r("text get -s st f"), PD_TEXT_POINTER_REFUSAL);
    refuses(&r("text get \\$0-t x"), PD_TEXT_ARGS_REFUSAL);
    // An extra argument Pd ignores is dropped by the front end, with an `extra-arguments` warning (xargs_tests.rs).
    warns_then_builds(&r("text get \\$0-t 0 1 2"), &r("text get \\$0-t 0 1"));
    warns_then_builds(&r("text size \\$0-t 1"), &r("text size \\$0-t"));
    // A constant field request past a line's end, or a negative count (Pd posts).
    refuses(&r("text get \\$0-t 1 2"), PD_TEXT_FIELD_REFUSAL);
    refuses(&r("text get \\$0-t 0 -1"), PD_TEXT_FIELD_REFUSAL);
    // A bang into `text get` (Pd has no method for it) is Pd's post, and nothing is sent (nomethod_tests.rs).
    for mode in PD_MODES {
        let body = reader_patch("1 \\;", "text get \\$0-t", 2)
            .replace("#X connect 2 0 5 0;", "#X connect 0 0 5 0;");
        assert_eq!(
            prints(&queue(&pt(&body, mode)), 48),
            vec!["error: text get: no method for 'bang'"],
            "{:?}",
            mode
        );
    }
    // The name inlets: `text get`'s inlet 3, `text size`'s inlet 1.
    refuses(
        &format!("{}#X connect 6 0 5 3;\n", r("text get \\$0-t")),
        PD_TEXT_NAME_INLET_REFUSAL,
    );
    refuses(
        &format!("{}#X connect 6 0 5 1;\n", r("text size \\$0-t")),
        PD_TEXT_NAME_INLET_REFUSAL,
    );
    // Two texts of one name; a send to the name.
    refuses(
        &format!("{}#X obj 0 0 text define \\$0-t;\n", r("text get \\$0-t")),
        PD_TEXT_DUP_REFUSAL,
    );
    refuses(
        &format!("{}#X obj 0 0 s \\$0-t;\n", r("text get \\$0-t")),
        PD_TEXT_SEND_REFUSAL,
    );
    // `text define`'s flags and arguments.
    refuses(
        "#X obj 0 0 text define -q a;\n#X obj 0 0 r pin;\n",
        PD_TEXT_ARGS_REFUSAL,
    );
    warns_then_builds(
        "#X obj 0 0 text define a b;\n#X obj 0 0 r pin;\n",
        "#X obj 0 0 text define a;\n#X obj 0 0 r pin;\n",
    );
    // Contents with a `$` atom.
    refuses(
        &reader_patch("\\$1 \\;", "text get \\$0-t", 2),
        PD_TEXT_CONTENTS_REFUSAL,
    );
}

/// `[r pin]`, a metro (10 ms) whose counter (mod 4) picks a message into `text define -k \$0-t` (object 9), whose
/// pointer outlet goes to `dst`.
fn define_patch(msgs: [&str; 4], dst: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n\
         #X obj 0 0 sel 0 1 2 3;\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 text define -k \\$0-t;\n\
         #A set 1 \\;;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 r pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 2 1;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 5 1 7 0;\n#X connect 5 2 8 0;\n#X connect 5 3 10 0;\n#X connect 6 0 9 0;\n#X connect 7 0 9 0;\n\
         #X connect 8 0 9 0;\n#X connect 10 0 9 0;\n#X connect 9 0 11 0;\n",
        msgs[0], msgs[1], msgs[2], msgs[3], dst
    )
}

#[test]
fn text_define_takes_click_close_and_a_bang_into_print_only() {
    for mode in PD_MODES {
        let q = queue(&pt(
            &define_patch(["click", "close", "bang", "close"], "print p"),
            mode,
        ));
        assert_eq!(prints(&q, 48 * 35), vec!["p: (pointer)"]);
    }
    // `clear` writes the text (text3_tests.rs); a `set` / `addline` from a message box leaves an unterminated line.
    for w in ["set 1 2", "addline 3", "sort", "read f.txt", "write f.txt"] {
        refuses(
            &define_patch(["click", w, "close", "close"], "print p"),
            PD_TEXT_WRITER_REFUSAL,
        );
    }
    refuses(
        &define_patch(["send foo", "close", "close", "close"], "print p"),
        PD_TEXT_POINTER_REFUSAL,
    );
    refuses(
        &define_patch(["1", "close", "close", "close"], "print p"),
        PD_TEXT_MSG_REFUSAL,
    );
    // The pointer outlet into anything but `print`.
    refuses(
        &define_patch(["click", "close", "close", "close"], "t a"),
        PD_TEXT_POINTER_REFUSAL,
    );
}

#[test]
fn hvcc_mode_keeps_text_refused() {
    let body = "#X obj 0 0 text define -k t;\n#A set 1 2 \\;;\n#X obj 0 0 text get t;\n";
    let e = check_lowered_classes(&pt(body, CompatMode::Hvcc)).expect_err("hvcc mode");
    assert!(e.text().contains(B50_NOT_LOWERED), "{}", e);
    for mode in PD_MODES {
        assert!(check_lowered_classes(&pt(body, mode)).is_ok());
    }
}
