//! Pd's `fudiformat` / `fudiparse` in libpd / pdlang mode: the byte texts and messages of [`super`]'s functions, and
//! the plans that run them (the static loadbang schedule and the timed path print what libpd prints for the same
//! shapes, `tests/patches/fudi/`; the run-time queue and hvcc mode refuse them).
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn f(v: f32) -> MAtom {
    MAtom::F(v)
}

fn s(v: &str) -> MAtom {
    MAtom::Sym(v.to_string())
}

/// The floats of `text`'s bytes, each its C `char`.
fn bytes(text: &str) -> Vec<MAtom> {
    text.bytes().map(|b| f(b as i8 as f32)).collect()
}

/// The text of a `fudiformat` output (its floats as bytes).
fn text_of(m: &[MAtom]) -> String {
    let atoms = match m {
        [MAtom::Sym(l), rest @ ..] if l == "list" => rest,
        _ => m,
    };
    let b: Vec<u8> = atoms
        .iter()
        .map(|a| match a {
            MAtom::F(v) => *v as i8 as u8,
            _ => panic!("not a byte: {:?}", a),
        })
        .collect();
    String::from_utf8(b).expect("utf-8")
}

fn fmt(msg: &[MAtom], udp: bool) -> String {
    text_of(&pd_fudiformat(msg, udp).expect("formats"))
}

fn parse(text: &str) -> Vec<Option<Vec<MAtom>>> {
    match pd_fudiparse(&bytes(text)).expect("parses") {
        FudiParse::Msgs(m) => m,
        FudiParse::NoMethod(sel) => panic!("no method for {}", sel),
    }
}

#[test]
fn fudiformat_writes_the_selector_the_atoms_and_a_semicolon() {
    // A message box's float-led list reaches `fudiformat_any` under `list`; `-u` drops the `;` and its newline.
    let list = [f(1.0), f(2.5), s("foo")];
    assert_eq!(fmt(&list, false), "list 1 2.5 foo;\n");
    assert_eq!(fmt(&list, true), "list 1 2.5 foo");
    assert_eq!(fmt(&[MAtom::Bang], false), "bang;\n");
    assert_eq!(fmt(&[f(5.0)], false), "float 5;\n");
    assert_eq!(fmt(&[s("symbol"), s("bar")], false), "symbol bar;\n");
    assert_eq!(fmt(&[s("foo"), f(1.0), s("bar")], true), "foo 1 bar");
    assert_eq!(fmt(&[s("list")], false), "list;\n");
    assert_eq!(fmt(&[s("list"), s("foo")], false), "list foo;\n");
    // The empty symbol leaves its space before the `;`.
    assert_eq!(fmt(&[s("symbol")], false), "symbol ;\n");
}

#[test]
fn fudiformat_writes_floats_with_g() {
    assert_eq!(
        fmt(&[f(0.5), f(1e20), f(-0.0)], false),
        "list 0.5 1e+20 -0;\n"
    );
    assert_eq!(fmt(&[f(16777217.0), f(0.1)], true), "list 1.67772e+07 0.1");
}

#[test]
fn fudiformat_quotes_what_binbuf_text_would_split() {
    // `atom_string`: `;` `,` `\` and a space quoted, a `$` only before a digit; the selector too.
    assert_eq!(
        fmt(&[s("a,b"), s("a b"), s("$1"), s("a$x"), s("x;\\")], true),
        "a\\,b a\\ b \\$1 a$x x\\;\\\\"
    );
}

#[test]
fn a_box_arguments_unexpanded_dollar_is_quoted_once() {
    // `[symbol \$1-\$10]` in a root canvas: the front end keeps the saved `\$`, which Pd's print writes as it is.
    assert_eq!(print_sym_text("\\$1-\\$10"), "\\$1-\\$10");
    assert_eq!(print_sym_text("$1-\\$10"), "\\$1-\\$10");
    assert_eq!(print_sym_text("a\\b"), "a\\\\b");
}

#[test]
fn fudiformat_bytes_past_127_are_negative() {
    // `SETFLOAT(..., buf[i])` of a C `char`.
    let out = pd_fudiformat(&[s("symbol"), s("é")], true).expect("formats");
    let tail: Vec<MAtom> = out[out.len() - 2..].to_vec();
    assert_eq!(tail, vec![f(-61.0), f(-87.0)]);
}

#[test]
fn fudiformat_mode() {
    let node = |args: &str| {
        let p = crate::pdtree::parse_patch_file(
            "t.pd",
            &format!("{}#X obj 10 10 fudiformat{};\n", H, args),
        )
        .expect("parses");
        p.nodes[0].clone()
    };
    assert_eq!(fudiformat_udp(&node("")), Ok(false));
    assert_eq!(fudiformat_udp(&node(" -t")), Ok(false));
    assert_eq!(fudiformat_udp(&node(" -u")), Ok(true));
    assert_eq!(fudiformat_udp(&node(" 0")), Ok(false));
    let e = fudiformat_udp(&node(" -x")).expect_err("Pd posts an error");
    assert!(e.text().contains("unsupported mode '-x'"), "{}", e);
    assert!(fudiformat_udp(&node(" 3")).is_err());
}

#[test]
fn fudiparse_sends_each_message() {
    assert_eq!(
        parse("a 1;b 2,c"),
        vec![
            Some(vec![s("a"), f(1.0)]),
            Some(vec![s("b"), f(2.0)]),
            Some(vec![s("c")])
        ]
    );
    // A float-led message is a list (one float a float); `list` / `symbol` / `float` selectors are the messages
    // `outlet_anything` gives those methods.
    assert_eq!(parse("1 2 3"), vec![Some(vec![f(1.0), f(2.0), f(3.0)])]);
    assert_eq!(parse("7"), vec![Some(vec![f(7.0)])]);
    assert_eq!(parse("list 4"), vec![Some(vec![s("list"), f(4.0)])]);
    assert_eq!(parse("list 4 5"), vec![Some(vec![f(4.0), f(5.0)])]);
    assert_eq!(parse("symbol x"), vec![Some(vec![s("symbol"), s("x")])]);
    assert_eq!(parse("float 3 4"), vec![Some(vec![f(3.0)])]);
    assert_eq!(parse("stop"), vec![Some(vec![MAtom::Stop])]);
    // Empty messages send nothing.
    assert_eq!(parse(";;, \n\t"), vec![]);
    assert_eq!(parse(""), vec![]);
}

#[test]
fn fudiparse_reads_floats_as_binbuf_text_does() {
    // Pd's float grammar: no leading `+`, one `.`, an exponent after digits.
    assert_eq!(
        parse("1e+20 .5 -0 +5 1.5.3 1. -.5e-1 1e 5-"),
        vec![Some(vec![
            f(1e20),
            f(0.5),
            f(-0.0),
            s("+5"),
            s("1.5.3"),
            f(1.0),
            f(-0.05),
            s("1e"),
            s("5-")
        ])]
    );
    let neg = parse("-0");
    assert!(
        matches!(neg.as_slice(), [Some(m)] if matches!(m[0], MAtom::F(v) if v.is_sign_negative()))
    );
}

#[test]
fn fudiparse_reads_backslashes_and_dollars() {
    // A `\` quotes the next byte (a `\$1` is no dollar); a `$` before a digit anywhere in an atom drops its message.
    assert_eq!(
        parse("a\\,b a\\ b \\$1 $x"),
        vec![Some(vec![s("a,b"), s("a b"), s("$1"), s("$x")])]
    );
    assert_eq!(parse("a $1;b 2"), vec![None, Some(vec![s("b"), f(2.0)])]);
    assert_eq!(parse("x$1y"), vec![None]);
    // A trailing lone backslash is dropped.
    assert_eq!(parse("ab\\"), vec![Some(vec![s("ab")])]);
}

#[test]
fn fudiparse_takes_bytes_as_c_chars() {
    // `char b = atom_getfloat(...)`: a symbol atom is 0, which ends the name; 195 169 (or -61 -87) is UTF-8 `é`.
    let m = pd_fudiparse(&[s("list"), f(97.0), s("z"), f(98.0)]).expect("parses");
    assert_eq!(m, FudiParse::Msgs(vec![Some(vec![s("a")])]));
    let e = pd_fudiparse(&[f(195.0), f(169.0)]).expect("parses");
    assert_eq!(e, FudiParse::Msgs(vec![Some(vec![s("é")])]));
    let e = pd_fudiparse(&[f(-61.5), f(-87.0)]).expect("parses");
    assert_eq!(e, FudiParse::Msgs(vec![Some(vec![s("é")])]));
    assert!(pd_fudiparse(&[f(97.0), f(300.0)]).is_err());
    assert!(pd_fudiparse(&[f(200.0)]).is_err(), "not UTF-8");
}

#[test]
fn fudiparse_methods() {
    // Only a list method: a bang reads no byte, a float one, a symbol the byte 0; another selector is Pd's post.
    assert_eq!(pd_fudiparse(&[MAtom::Bang]), Ok(FudiParse::Msgs(vec![])));
    assert_eq!(
        pd_fudiparse(&[f(65.0)]),
        Ok(FudiParse::Msgs(vec![Some(vec![s("A")])]))
    );
    assert_eq!(
        pd_fudiparse(&[s("foo"), f(1.0)]),
        Ok(FudiParse::NoMethod("foo".to_string()))
    );
}

#[test]
fn fudi_round_trip() {
    let msgs = [
        vec![f(1.0), f(2.5), s("foo")],
        vec![s("a,b"), s("a b"), s("$1"), f(-0.0)],
        vec![s("symbol"), s("x;y")],
    ];
    for m in msgs {
        let out = pd_fudiformat(&m, false).expect("formats");
        let back = pd_fudiparse(&out).expect("parses");
        let want = match m.first() {
            Some(MAtom::F(_)) => vec![s("list")]
                .into_iter()
                .chain(m.clone())
                .collect::<Vec<_>>(),
            _ => m.clone(),
        };
        let want = super::super::pd_box_msg(want);
        assert_eq!(back, FudiParse::Msgs(vec![Some(want)]), "{:?}", m);
    }
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn m_text(a: &MAtom) -> String {
    match a {
        MAtom::F(v) => format!("{}", v),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

fn t_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

fn line(label: &str, atoms: Vec<String>) -> String {
    format!("{}: {}", label, atoms.join(" "))
        .trim_end()
        .to_string()
}

fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?}: not the static schedule",
        mode
    );
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(line(label, atoms.iter().map(m_text).collect())),
            _ => None,
        })
        .collect()
}

fn timed_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    p.timed
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}: not the timed path", mode))
        .trace_at(48000.0, 4800)
        .into_iter()
        .map(|(_, l, v)| line(&l, v.iter().map(t_text).collect()))
        .collect()
}

/// The byte codes of `text`, as `print` writes the list.
fn codes(text: &str) -> String {
    text.bytes()
        .map(|b| (b as i8).to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `[1 2.5 foo(` into `fudiformat` and on into `fudiparse` (`tests/patches/fudi/`'s first shape).
const FMT_PARSE: &str =
    "#X msg 10 40 1 2.5 foo;\n#X obj 10 70 fudiformat;\n#X obj 10 100 print ff;\n\
     #X obj 10 130 fudiparse;\n#X obj 10 160 print fp;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
     #X connect 1 0 3 0;\n#X connect 3 0 4 0;\n";

#[test]
fn the_static_schedule_formats_and_parses() {
    let body = format!(
        "{}#X obj 300 10 loadbang;\n#X connect 5 0 0 0;\n",
        FMT_PARSE
    );
    let ff = format!("ff: {}", codes("list 1 2.5 foo;\n"));
    for mode in PD {
        assert_eq!(
            static_prints(&body, mode),
            vec![ff.clone(), "fp: 1 2.5 foo".to_string()],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_timed_path_formats_and_parses() {
    let body = format!(
        "{}#X obj 300 10 loadbang;\n#X obj 300 40 del 10;\n#X connect 5 0 6 0;\n#X connect 6 0 0 0;\n",
        FMT_PARSE
    );
    let ff = format!("ff: {}", codes("list 1 2.5 foo;\n"));
    for mode in PD {
        assert_eq!(
            timed_prints(&body, mode),
            vec![ff.clone(), "fp: 1 2.5 foo".to_string()],
            "{:?}",
            mode
        );
    }
}

#[test]
fn print_quotes_the_symbols_after_the_first() {
    // `[list 97 92 44 98 32 99 92 32 100(` is `a\,b c\ d`: the selector `a,b` printed as it is, `c d` quoted.
    let body = "#X obj 10 10 loadbang;\n#X msg 10 40 list 97 92 44 98 32 99 92 32 100;\n\
         #X obj 10 70 fudiparse;\n#X obj 10 100 print fp;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n";
    for mode in PD {
        assert_eq!(
            static_prints(body, mode),
            vec!["fp: a,b c\\ d"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn fudiparse_posts_for_a_dollar_and_an_unknown_selector() {
    // `a $1;b 2` (the dollar's message dropped) then `[foo 1(`.
    let body = "#X obj 10 10 loadbang;\n#X obj 10 30 t b b;\n#X msg 10 60 list 97 32 36 49 59 98 32 50;\n\
         #X msg 200 60 foo 1;\n#X obj 10 90 fudiparse;\n#X obj 10 120 print fp;\n#X connect 0 0 1 0;\n\
         #X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n";
    for mode in PD {
        assert_eq!(
            static_prints(body, mode),
            vec![
                "error: fudiparse: got dollar sign in message",
                "fp: b 2",
                "error: fudiparse: no method for 'foo'"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_queue_refuses_both_by_name() {
    for class in ["fudiformat", "fudiparse"] {
        let q = format!(
            "#X obj 10 10 r go;\n#X obj 10 40 {};\n#X obj 10 70 print P;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n",
            class
        );
        let m = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 30 metro 100;\n#X obj 10 60 {};\n#X obj 10 90 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            class
        );
        for mode in PD {
            let e = build_queue(&pt(&q, mode)).expect_err("the queue refuses it");
            assert!(
                e.text().contains(PD_FUDI_QUEUE_REFUSAL),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
            let e = ControlPlan::build(&pt(&m, mode)).expect_err("refused");
            assert!(
                e.text().contains(PD_FUDI_QUEUE_REFUSAL),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_refusals() {
    for class in ["fudiformat", "fudiparse"] {
        let s = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X obj 10 70 print P;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n",
            class
        );
        let e = ControlPlan::build(&pt(&s, CompatMode::Hvcc)).expect_err("refused");
        assert!(
            e.text().ends_with("is not a supported control target"),
            "{}: {}",
            class,
            e
        );
        let e = check_lowered_classes(&pt(&s, CompatMode::Hvcc))
            .expect_err("hvcc mode refuses the class");
        assert!(e.text().contains("hvcc rejects it too"), "{}: {}", class, e);
        for mode in PD {
            check_lowered_classes(&pt(&s, mode)).expect("the pd modes lower it");
        }
    }
}

#[test]
fn the_class_check_refuses_an_unsupported_mode() {
    let s = "#X obj 10 10 loadbang;\n#X obj 10 40 fudiformat -x;\n#X obj 10 70 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in PD {
        let e = check_lowered_classes(&pt(s, mode)).expect_err("refused");
        assert!(
            e.text().contains("unsupported mode '-x'"),
            "{:?}: {}",
            mode,
            e
        );
        let e = ControlPlan::build(&pt(s, mode)).expect_err("refused");
        assert!(
            e.text().contains("unsupported mode '-x'"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
