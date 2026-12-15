//! Pd's `oscformat` / `oscparse` in libpd / pdlang mode: the packets and messages of [`super`]'s functions, and the
//! plans that run them (the static loadbang schedule prints what libpd prints for the same shapes,
//! `tests/patches/oscpkt/`; the run-time queue and hvcc mode refuse them).
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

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
            CtlOp::Print { label, atoms } => Some(
                format!(
                    "{}: {}",
                    label,
                    atoms.iter().map(m_text).collect::<Vec<_>>().join(" ")
                )
                .trim_end()
                .to_string(),
            ),
            _ => None,
        })
        .collect()
}

fn f(v: f32) -> MAtom {
    MAtom::F(v)
}

fn s(v: &str) -> MAtom {
    MAtom::Sym(v.to_string())
}

fn fl(v: &[f32]) -> Vec<MAtom> {
    v.iter().map(|&x| f(x)).collect()
}

/// A box `[oscformat ARGS]` (`ARGS` the creation text).
fn node(class: &str, args: &str) -> Node {
    let text = format!("{}#X obj 10 10 {} {};\n", H, class, args);
    let p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.nodes.into_iter().next().expect("one box")
}

/// What `[oscformat ARGS]` does with each message of `msgs` in turn.
fn fmt_all(args: &str, msgs: &[Vec<MAtom>]) -> Vec<OscOut> {
    let mut st = oscformat_new(&node("oscformat", args)).expect("created");
    msgs.iter()
        .flat_map(|m| pd_oscformat(&mut st, m).expect("modelled"))
        .collect()
}

/// The packet `[oscformat ARGS]` sends for `msg`.
fn packet(args: &str, msg: &[MAtom]) -> Vec<MAtom> {
    match fmt_all(args, &[msg.to_vec()]).as_slice() {
        [OscOut::Send(0, m)] => m.clone(),
        o => panic!("not one packet: {:?}", o),
    }
}

fn post(t: &str) -> OscOut {
    OscOut::Post(t.split(' ').map(str::to_string).collect())
}

/// What `[oscparse ARGS]` does with `msg`.
fn parse(args: &str, msg: &[MAtom]) -> Vec<OscOut> {
    pd_oscparse(&node("oscparse", args), msg).expect("modelled")
}

/// The two sends `oscparse` makes for one message: the address part count, then the list.
fn parsed(n: f32, list: Vec<MAtom>) -> Vec<OscOut> {
    vec![OscOut::Send(1, vec![f(n)]), OscOut::Send(0, list)]
}

#[test]
fn oscformat_writes_the_address_types_and_data() {
    assert_eq!(
        packet("a b", &[f(1.0), f(2.5), s("foo")]),
        fl(&[
            47., 97., 47., 98., 0., 0., 0., 0., 44., 102., 102., 115., 0., 0., 0., 0., 63., 128.,
            0., 0., 64., 32., 0., 0., 102., 111., 111., 0.
        ])
    );
    // A bang (the empty list): the address and an empty type string.
    assert_eq!(
        packet("a b", &[MAtom::Bang]),
        fl(&[47., 97., 47., 98., 0., 0., 0., 0., 44., 0., 0., 0.])
    );
    // `symbol bar` is the one-symbol list; a float the one-float list.
    assert_eq!(
        packet("a", &[s("symbol"), s("bar")]),
        fl(&[47., 97., 0., 0., 44., 115., 0., 0., 98., 97., 114., 0.])
    );
    assert_eq!(
        packet("a", &[f(7.0)]),
        fl(&[47., 97., 0., 0., 44., 102., 0., 0., 64., 224., 0., 0.])
    );
}

#[test]
fn the_address_spells_floats_with_g_and_keeps_a_leading_slash() {
    let p = packet("/lead 1e+20 sym", &[MAtom::Bang]);
    let text: Vec<u8> = p
        .iter()
        .map(|a| m_text(a).parse::<f32>().unwrap() as u8)
        .collect();
    assert!(text.starts_with(b"/lead/1e+20/sym\0"), "{:?}", text);
    // No argument: the empty address; `[oscformat -f]` (one argument) the address `/-f`.
    assert_eq!(
        packet("", &[MAtom::Bang]),
        fl(&[0., 0., 0., 0., 44., 0., 0., 0.])
    );
    assert_eq!(
        packet("-f", &[MAtom::Bang]),
        fl(&[47., 45., 102., 0., 44., 0., 0., 0.])
    );
}

#[test]
fn oscformat_encodes_f_bit_exactly_and_i_truncated() {
    // `-0`, 0.1, 1e+20, -3e+38 as IEEE floats, high byte first.
    let p = packet("x", &[f(-0.0), f(0.1), f(1e20), f(-3e38)]);
    let want: Vec<f32> = [-0.0f32, 0.1, 1e20, -3e38]
        .iter()
        .flat_map(|v| v.to_bits().to_be_bytes())
        .map(|b| b as f32)
        .collect();
    assert_eq!(p[12..].to_vec(), fl(&want));
    // `i` of -2.7 is -2 (`(int)` truncates); of a symbol 0.
    let p = packet("-f ii x", &[f(-2.7), s("q")]);
    assert_eq!(
        p[8..].to_vec(),
        fl(&[255., 255., 255., 254., 0., 0., 0., 0.])
    );
}

#[test]
fn oscformat_blobs() {
    // A size, its bytes (a float as it is, a symbol its first byte), then the atoms left take `s` / `f`.
    let p = packet("-f b /bl", &[f(2.0), f(7.0), s("hello"), f(9.0), s("x")]);
    assert_eq!(
        p,
        fl(&[
            47., 98., 108., 0., 44., 98., 102., 115., 0., 0., 0., 0., 0., 0., 0., 2., 7., 104., 0.,
            0., 65., 16., 0., 0., 120., 0., 0., 0.
        ])
    );
    // A symbol or a negative size eats all; a size past the end is cut.
    let all = packet("-f b /bl", &[s("list"), s("a"), s("b"), s("c")]);
    assert_eq!(all[8..].to_vec(), fl(&[0., 0., 0., 2., 98., 99., 0., 0.]));
    let neg = packet("-f b /bl", &[f(-1.0), f(5.0), f(300.0)]);
    assert_eq!(neg[8..].to_vec(), fl(&[0., 0., 0., 2., 5., 300., 0., 0.]));
    let cut = packet("-f b /bl", &[f(10.0), f(5.0)]);
    assert_eq!(cut[8..].to_vec(), fl(&[0., 0., 0., 1., 5., 0., 0., 0.]));
}

#[test]
fn oscformat_methods_and_posts() {
    let out = fmt_all(
        "a",
        &[
            vec![s("set"), s("/c"), f(1.0), s("d")],
            vec![f(4.0)],
            vec![s("format"), s("i")],
            vec![f(5.7)],
            vec![s("format"), s("fz")],
            vec![s("foo"), f(1.0)],
            vec![s("set")],
            vec![f(9.0)],
        ],
    );
    assert_eq!(
        out,
        vec![
            OscOut::Send(
                0,
                fl(&[47., 99., 47., 49., 47., 100., 0., 0., 44., 102., 0., 0., 64., 128., 0., 0.])
            ),
            OscOut::Send(
                0,
                fl(&[47., 99., 47., 49., 47., 100., 0., 0., 44., 105., 0., 0., 0., 0., 0., 5.])
            ),
            post("oscformat 'z' may only contain 'f', 'i'. 's', and/or 'b'"),
            post("oscformat: no method for 'foo'"),
            OscOut::Send(0, fl(&[0., 0., 0., 0., 44., 105., 0., 0., 0., 0., 0., 9.])),
        ]
    );
    assert_eq!(
        fmt_all("-f s x", &[vec![f(5.0)]]),
        vec![post("oscformat: expected symbol for argument 1")]
    );
}

#[test]
fn oscformat_refuses_what_it_does_not_model() {
    let e = oscformat_new(&node("oscformat", "-f fq a")).expect_err("refused");
    assert!(e.text().contains("'q' may only contain"), "{}", e);
    let mut st = oscformat_new(&node("oscformat", "a")).expect("created");
    let e = pd_oscformat(&mut st, &[s("format"), f(1.0)]).expect_err("refused");
    assert!(
        e.text().contains("bad arguments for message 'format'"),
        "{}",
        e
    );
    let e = pd_oscformat(&mut st, &[s("-f"), s("i")]);
    assert_eq!(e, Ok(vec![post("oscformat: no method for '-f'")]));
    let e = pd_oscformat(&mut st, &[f(1e10)]).map(|_| ());
    assert_eq!(e, Ok(()), "an `f` of any float is modelled");
    st.format = "i".to_string();
    let e = pd_oscformat(&mut st, &[f(1e10)]).expect_err("refused");
    assert!(e.text().contains("C `int`"), "{}", e);
}

#[test]
fn oscparse_reads_a_message() {
    let p = packet(
        "-f fisb /r 7",
        &[f(1.5), f(-2.7), s("hi"), f(2.0), f(9.0), f(300.0), s("q")],
    );
    assert_eq!(
        parse("", &p),
        parsed(
            2.0,
            vec![
                s("list"),
                s("r"),
                s("7"),
                f(1.5),
                f(-2.0),
                s("hi"),
                f(2.0),
                f(9.0),
                f(300.0),
                s("q")
            ]
        )
    );
    // A one-atom list is carried under `list`; a float-led one as its atoms.
    assert_eq!(
        parse("", &fl(&[47., 97., 0., 0., 44., 0., 0., 0.])),
        parsed(1.0, vec![s("list"), s("a")])
    );
    assert_eq!(
        parse(
            "-n",
            &fl(&[47., 49., 0., 0., 44., 105., 0., 0., 0., 0., 0., 5.])
        ),
        parsed(1.0, fl(&[1.0, 5.0]))
    );
    // A doubled `/` makes no empty part.
    assert_eq!(
        parse(
            "",
            &fl(&[47., 97., 47., 47., 98., 0., 0., 0., 44., 0., 0., 0.])
        ),
        parsed(2.0, vec![s("list"), s("a"), s("b")])
    );
}

#[test]
fn oscparse_n_reads_address_parts_with_strtod() {
    let p = packet("1 2.5x foo .5 1e 0abc - +3 e5 -2e-1x", &[MAtom::Bang]);
    assert_eq!(
        parse("-n", &p),
        parsed(
            10.0,
            vec![
                f(1.0),
                f(2.5),
                s("foo"),
                f(0.5),
                f(1.0),
                f(0.0),
                s("-"),
                f(3.0),
                s("e5"),
                f(-0.2)
            ]
        )
    );
    let p = packet("info", &[MAtom::Bang]);
    let e = pd_oscparse(&node("oscparse", "-n"), &p).expect_err("refused");
    assert!(e.text().contains("infinite"), "{}", e);
    assert_eq!(parse("", &p), parsed(1.0, vec![s("list"), s("info")]));
}

#[test]
fn oscparse_decodes_values() {
    // `-0` stays, a denormal and an infinity are 0 (`PD_BADFLOAT`), 1e+20 is exact.
    let mut v = fl(&[47., 102., 0., 0., 44., 102., 102., 102., 102., 0., 0., 0.]);
    v.extend(fl(&[
        128., 0., 0., 0., 0., 0., 0., 1., 127., 128., 0., 0., 96., 173., 120., 236.,
    ]));
    match parse("", &v).as_slice() {
        [OscOut::Send(1, _), OscOut::Send(0, m)] => {
            let bits: Vec<u32> = m[2..]
                .iter()
                .map(|a| match a {
                    MAtom::F(x) => x.to_bits(),
                    _ => panic!("{:?}", a),
                })
                .collect();
            assert_eq!(bits, vec![0x8000_0000, 0, 0, 1e20f32.to_bits()]);
        }
        o => panic!("{:?}", o),
    }
    // `i` reads a signed int; a blob its size and bytes as they are.
    assert_eq!(
        parse(
            "",
            &fl(&[
                47., 120., 0., 0., 44., 105., 98., 0., 255., 255., 255., 254., 0., 0., 0., 2., 7.,
                300., 0., 0.
            ])
        ),
        parsed(
            1.0,
            vec![s("list"), s("x"), f(-2.0), f(2.0), f(7.0), f(300.0)]
        )
    );
    // A NaN's bits are refused.
    let mut v = fl(&[47., 102., 0., 0., 44., 102., 0., 0.]);
    v.extend(fl(&[127., 192., 0., 0.]));
    assert!(pd_oscparse(&node("oscparse", ""), &v).is_err());
}

#[test]
fn oscparse_reads_a_bundle_element_by_element() {
    let mut v = fl(&[
        35., 98., 117., 110., 100., 108., 101., 0., 0., 0., 0., 0., 0., 0., 0., 1.,
    ]);
    v.extend(fl(&[
        0., 0., 0., 12., 47., 97., 0., 0., 44., 105., 0., 0., 0., 0., 0., 5.,
    ]));
    v.extend(fl(&[
        0., 0., 0., 16., 47., 98., 47., 99., 0., 0., 0., 0., 44., 115., 0., 0., 122., 122., 0., 0.,
    ]));
    let mut want = parsed(1.0, vec![s("list"), s("a"), f(5.0)]);
    want.extend(parsed(2.0, vec![s("list"), s("b"), s("c"), s("zz")]));
    assert_eq!(parse("", &v), want);
}

#[test]
fn oscparse_posts() {
    let cases: Vec<(Vec<MAtom>, &str)> = vec![
        (vec![f(47.0), s("a")], "oscparse: takes numbers only"),
        (vec![s("symbol"), s("x")], "oscparse: takes numbers only"),
        (fl(&[35., 98., 0., 0.]), "oscparse: malformed bundle"),
        (
            fl(&[
                35., 98., 117., 110., 100., 108., 101., 0., 0., 0., 0., 0., 0., 0., 0., 1., 0., 0.,
                0., 5., 47., 0., 0., 0.,
            ]),
            "oscparse: bad bundle element size",
        ),
        (
            fl(&[1., 2., 3.]),
            "oscparse: not an OSC message (no leading slash)",
        ),
        (
            fl(&[47., 97., 0., 0., 0., 0., 0., 0.]),
            "oscparse: malformed type string (char 0, index 4)",
        ),
        (
            fl(&[47., 97., 0., 0., 44.]),
            "oscparse: malformed type string (char 44, index 4)",
        ),
        (
            fl(&[47., 97., 0., 0., 44., 102., 0., 0., 1., 2.]),
            "oscparse: OSC message ended prematurely",
        ),
        (vec![s("foo"), f(1.0)], "oscparse: no method for 'foo'"),
    ];
    for (m, t) in cases {
        assert_eq!(parse("", &m), vec![post(t)], "{:?}", m);
    }
    assert_eq!(parse("", &[MAtom::Bang]), vec![]);
    // An unknown tag posts and the message is still sent.
    let mut want = vec![post("oscparse: unknown tag 'x' (120)")];
    want.extend(parsed(1.0, vec![s("list"), s("u"), f(5.0)]));
    assert_eq!(
        parse(
            "",
            &fl(&[47., 117., 0., 0., 44., 120., 105., 0., 0., 0., 0., 5.])
        ),
        want
    );
}

#[test]
fn oscparse_refuses_what_pd_reads_past_its_list() {
    for v in [
        fl(&[47., 97.]),
        fl(&[47., 117., 0., 0., 44., 1., 0., 0.]),
        fl(&[
            35., 98., 117., 110., 100., 108., 101., 0., 0., 0., 0., 0., 0., 0., 0., 1., 0., 0., 0.,
            64., 47., 0.,
        ]),
        fl(&[47., 400.]),
    ] {
        assert!(pd_oscparse(&node("oscparse", ""), &v).is_err(), "{:?}", v);
    }
}

#[test]
fn the_static_schedule_formats_and_parses() {
    let body = "#X obj 20 20 loadbang;\n#X msg 20 50 1 2.5 foo;\n#X obj 20 80 oscformat a b;\n\
         #X obj 20 110 print of;\n#X obj 20 140 oscparse;\n#X obj 20 170 print op;\n#X obj 20 200 print opn;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n\
         #X connect 4 0 5 0;\n#X connect 4 1 6 0;\n";
    for mode in PD {
        assert_eq!(
            static_prints(body, mode),
            vec![
                "of: 47 97 47 98 0 0 0 0 44 102 102 115 0 0 0 0 63 128 0 0 64 32 0 0 102 111 111 0",
                "opn: 2",
                "op: list a b 1 2.5 foo"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_timed_path_formats_and_parses() {
    let body = "#X obj 20 20 loadbang;\n#X obj 20 35 del 10;\n#X msg 20 50 1 foo;\n#X obj 20 80 oscformat a;\n\
         #X obj 20 140 oscparse;\n#X obj 20 170 print op;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for mode in PD {
        let p = ControlPlan::build(&pt(body, mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("engaged");
        let t = p
            .timed
            .as_ref()
            .unwrap_or_else(|| panic!("{:?}: not the timed path", mode));
        let lines: Vec<String> = t
            .trace_at(48000.0, 4800)
            .into_iter()
            .map(|(_, l, v)| {
                let atoms: Vec<String> = v
                    .iter()
                    .map(|a| match a {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(x) => format!("{}", x),
                        TVal::S(x) => x.clone(),
                    })
                    .collect();
                format!("{}: {}", l, atoms.join(" "))
            })
            .collect();
        assert_eq!(lines, vec!["op: list a 1 foo"], "{:?}", mode);
    }
}

#[test]
fn the_static_schedule_posts_in_order() {
    let body = "#X obj 10 10 loadbang;\n#X msg 10 40 list 1 2 3 \\, 47 97 0 0 44 120 0 0;\n\
         #X obj 10 70 oscparse;\n#X obj 10 100 print op;\n#X obj 100 100 print opn;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n";
    for mode in PD {
        assert_eq!(
            static_prints(body, mode),
            vec![
                "error: oscparse: not an OSC message (no leading slash)",
                "error: oscparse: unknown tag 'x' (120)",
                "opn: 1",
                "op: symbol a"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_queue_refuses_both_by_name() {
    for class in ["oscformat", "oscparse"] {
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
                e.text().contains(PD_OSC_QUEUE_REFUSAL),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
            let e = ControlPlan::build(&pt(&m, mode)).expect_err("refused");
            assert!(
                e.text().contains(PD_OSC_QUEUE_REFUSAL),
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
    for class in ["oscformat", "oscparse"] {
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
fn the_class_check_refuses_a_bad_creation_type_string() {
    let s = "#X obj 10 10 loadbang;\n#X obj 10 40 oscformat -f fq a;\n#X obj 10 70 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in PD {
        let e = check_lowered_classes(&pt(s, mode)).expect_err("refused");
        assert!(
            e.text().contains("oscformat 'q' may only contain"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
