//! Read-only `text`'s whole-text clients on the pd-mode queue (text.rs): `text tolist`, `text search` (its keys,
//! relations, best-match rule and `range`) and `text sequence` (`-g`, `-w`, `line` / `step` / `bang` / `stop`):
//! their compile-time models against Pd's rules, what each prints on the queue's reference machine (in output order),
//! and every refusal by name. The renders against libpd are the p196 rows of the compliance test suite
//! (tests/cases/vanobj.mk, the patches in tests/patches/vanobj), whose libpd traces the probe tests below quote.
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

fn body(atoms: &[&str]) -> Vec<String> {
    std::iter::once("set")
        .chain(atoms.iter().copied())
        .map(|x| x.to_string())
        .collect()
}

fn raw(atoms: &[&str]) -> Vec<Raw> {
    text_raw(&body(atoms)).expect("contents")
}

fn f(v: f32) -> TxAtom {
    TxAtom::F(v)
}

fn s(x: &str) -> TxAtom {
    TxAtom::S(x.to_string())
}

fn key(field: usize, op: KeyOp) -> SearchKey {
    SearchKey { field, op }
}

#[test]
fn search_lines_drop_the_last_atom_of_an_unterminated_text() {
    // `text_search_list` ends a line at each terminator and at the last atom, which it then leaves out.
    let l = search_lines(&raw(&["1", "a", "\\;", "\\,", "2", "b"]));
    assert_eq!(l, vec![vec![f(1.0), s("a")], vec![], vec![f(2.0)]]);
    let l = search_lines(&raw(&["1", "\\;", "2", "\\;"]));
    assert_eq!(l, vec![vec![f(1.0)], vec![f(2.0)]]);
    assert!(search_lines(&[]).is_empty());
    // `text get` reads the whole last line.
    let g = text_lines(&body(&["1", "a", "\\;", "2", "b"])).expect("lines");
    assert_eq!(g[1].atoms, vec![f(2.0), s("b")]);
}

#[test]
fn search_keys_and_flags_parse_as_pd_does() {
    let a = |v: &[&str]| -> Vec<Arg> {
        v.iter()
            .map(|x| match x.parse::<f64>() {
                Ok(n) => Arg::Num(n),
                Err(_) => Arg::Sym(x.to_string()),
            })
            .collect()
    };
    assert_eq!(search_keys(&a(&[])), Ok(vec![key(0, KeyOp::Eq)]));
    assert_eq!(
        search_keys(&a(&["1", ">", "2", "near", "0", "-3", "1.9"])),
        Ok(vec![
            key(1, KeyOp::Eq),
            key(2, KeyOp::Gt),
            key(0, KeyOp::Near),
            key(0, KeyOp::Eq),
            key(1, KeyOp::Eq)
        ])
    );
    // A trailing relation is ignored; an unknown or doubled one posts.
    assert_eq!(search_keys(&a(&["2", "<="])), Ok(vec![key(2, KeyOp::Eq)]));
    assert_eq!(search_keys(&a(&["foo", "1"])), Err(PD_TEXT_ARGS_REFUSAL));
    assert_eq!(search_keys(&a(&[">", "<", "1"])), Err(PD_TEXT_ARGS_REFUSAL));
    // Past the last key, each further atom compares the next field with the last relation.
    let k = [key(3, KeyOp::Lt)];
    assert_eq!(search_key_at(&k, 0), key(3, KeyOp::Lt));
    assert_eq!(search_key_at(&k, 2), key(5, KeyOp::Lt));
    let cfg = |v: &[&str]| seq_cfg(&a(v));
    assert_eq!(
        cfg(&["-g"]).map(|c| (c.global, c.wait_n, c.outlets())),
        Ok((
            true,
            0x4000_0000,
            (None, Some(OutletIdx::new(0)), OutletIdx::new(1))
        ))
    );
    assert_eq!(
        cfg(&["-w", "w"]).map(|c| (c.wait_sym.clone(), c.outlets())),
        Ok((
            Some("w".to_string()),
            (
                Some(OutletIdx::new(0)),
                Some(OutletIdx::new(1)),
                OutletIdx::new(2)
            )
        ))
    );
    assert_eq!(
        cfg(&["-w", "-2"]).map(|c| c.outlets()),
        Ok((Some(OutletIdx::new(0)), None, OutletIdx::new(1)))
    );
    assert_eq!(cfg(&["-t", "1", "msec"]), Err(PD_TEXT_SEQ_TEMPO_REFUSAL));
    assert_eq!(cfg(&["-q"]), Err(PD_TEXT_ARGS_REFUSAL));
    assert_eq!(cfg(&["-g", "-w", "2"]), Err(PD_TEXT_ARGS_REFUSAL));
    assert_eq!(cfg(&["x"]), Err(PD_TEXT_ARGS_REFUSAL));
}

#[test]
fn search_takes_the_best_match_by_pds_rules() {
    let l = search_lines(&raw(&[
        "1", "a", "5", "\\;", "3", "b", "2", "\\;", "3", "a", "9", "\\;", "7", "b", "1", "\\;",
        "4", "a", "4", "\\;", "2", "a", "6",
    ]));
    let go = |keys: &[SearchKey], args: &[TxAtom]| search_const(&l, keys, args, 0, 0x7fff_ffff);
    let eq0 = [key(0, KeyOp::Eq)];
    // `=`: the first equal line; -1 for none; a symbol against a float field never matches.
    assert_eq!(go(&eq0, &[f(3.0)]), Ok(1));
    assert_eq!(go(&eq0, &[f(5.0)]), Ok(-1));
    assert_eq!(go(&eq0, &[s("a")]), Ok(-1));
    // `>`: the least field above; `<`: the greatest below; `near`: the closest, a tie keeping the first.
    assert_eq!(go(&[key(0, KeyOp::Gt)], &[f(3.0)]), Ok(4));
    assert_eq!(go(&[key(0, KeyOp::Lt)], &[f(3.0)]), Ok(5));
    assert_eq!(go(&[key(0, KeyOp::Near)], &[f(5.0)]), Ok(4));
    assert_eq!(go(&[key(0, KeyOp::Near)], &[f(2.5)]), Ok(1));
    // Two atoms into one key: the second compares field 1 with the same relation.
    assert_eq!(go(&eq0, &[f(3.0), s("a")]), Ok(2));
    // A symbol key, then a `>` key: line 5's field 2 is the last atom, which the search leaves out.
    let k = [key(1, KeyOp::Eq), key(2, KeyOp::Gt)];
    assert_eq!(go(&k, &[s("a"), f(4.5)]), Ok(0));
    assert_eq!(go(&k, &[s("a"), f(5.0)]), Ok(2));
    // The first key that decides wins: equal field 0, the second key picks the least field 2.
    let k = [key(0, KeyOp::Ge), key(2, KeyOp::Gt)];
    assert_eq!(go(&k, &[f(3.0), f(0.0)]), Ok(1));
    // A symbol with a relation other than `=` posts.
    assert_eq!(
        go(&[key(1, KeyOp::Gt)], &[s("a")]),
        Err(PD_TEXT_SEARCH_SYMOP_REFUSAL)
    );
    // `range`: lines from the onset, at most `range` of them.
    let r = |o: i64, n: i64| search_const(&l, &eq0, &[f(3.0)], o, n);
    assert_eq!((r(2, 1), r(1, 0), r(3, 5)), (Ok(2), Ok(-1), Ok(-1)));
    assert_eq!(search_range_int(1e9), 1e9);
    assert_eq!(search_range_int(3e9), 134217727.0);
    assert_eq!(search_range_int(-2.0), 0.0);
    assert_eq!(search_range_int(f32::NAN), -2147483648.0);
}

/// A patch whose metro counts 0 .. `m - 1` into `[t f f]`, its right outlet into `pre` (a message box or object
/// text) and then `client` (reading `$0-t` with contents `contents`), whose outlets go to `[print a]` / `[print b]`
/// / `[print c]`.
fn client_patch(contents: &str, pre: &str, client: &str, m: u32) -> String {
    let pre = if pre.starts_with("msg ") {
        format!("#X {};\n", pre)
    } else {
        format!("#X obj 0 0 {};\n", pre)
    };
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod {};\n{}\
         #X obj 0 0 {};\n#X obj 0 0 print a;\n#X obj 0 0 print b;\n#X obj 0 0 print c;\n\
         #X obj 0 0 text define -k \\$0-t;\n#A set {};\n#X obj 0 0 r pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 2 1;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 6 1 8 0;\n#X connect 6 2 9 0;\n",
        m, pre, client, contents
    )
}

#[test]
fn a_run_time_search_is_the_compile_time_model() {
    let contents = "1 a 5 \\; 3 b 2 \\; 3 a 9 \\; 7 b 1 \\; 4 a 4 \\; 2 a 6 \\;";
    let l = search_lines(&raw(&[
        "1", "a", "5", "\\;", "3", "b", "2", "\\;", "3", "a", "9", "\\;", "7", "b", "1", "\\;",
        "4", "a", "4", "\\;", "2", "a", "6", "\\;",
    ]));
    for (args, keys, pre) in [
        ("> 0", vec![key(0, KeyOp::Gt)], "+ 0"),
        ("< 0", vec![key(0, KeyOp::Lt)], "+ 0"),
        ("near 0", vec![key(0, KeyOp::Near)], "* 0.7"),
        (
            ">= 0 <= 2",
            vec![key(0, KeyOp::Ge), key(2, KeyOp::Le)],
            "msg 0 0 \\$1 5",
        ),
        ("2", vec![key(2, KeyOp::Eq)], "+ 1"),
    ] {
        for mode in PD_MODES {
            let p = pt(
                &client_patch(contents, pre, &format!("text search \\$0-t {}", args), 8),
                mode,
            );
            let q = queue(&p);
            let want: Vec<String> = (0..8)
                .map(|x| {
                    let x = x as f32;
                    let a: Vec<TxAtom> = match pre {
                        "+ 0" => vec![f(x)],
                        "* 0.7" => vec![f(x * 0.7)],
                        "+ 1" => vec![f(x + 1.0)],
                        _ => vec![f(x), f(5.0)],
                    };
                    let r = search_const(&l, &keys, &a, 0, 0x7fff_ffff).expect("search");
                    format!("a: {}", r)
                })
                .collect();
            assert_eq!(prints(&q, 48 * 75), want, "{} {:?}", args, mode);
        }
    }
}

#[test]
fn a_symbol_key_from_a_run_time_symbol_compares_ids() {
    for mode in PD_MODES {
        let q = queue(&probe("p196h_notes", mode));
        let p = prints(&q, 48 * 22);
        assert_eq!(
            p,
            vec![
                "line: 1", "note: 61", "line: 4", "note: 64", "line: -1", "line: 9", "note: 69",
                "line: 0", "note: 60"
            ]
        );
    }
}

#[test]
fn range_sets_the_searched_lines() {
    for mode in PD_MODES {
        let q = queue(&probe("p196d_range", mode));
        // pd.trace.txt of the libpd run: `range 0 10`, `2 2`, `3 1e+09`, `-1 0`, then `$1 3` at 4 and 5.
        assert_eq!(
            prints(&q, 48 * 27),
            vec![
                "r: 0", "r: 1", "r: 2", "r: 3", "r: 4", "r: 3", "r: -1", "r: -1", "r: 4", "r: -1",
                "r: -1", "r: -1"
            ]
        );
    }
}

#[test]
fn tolist_sends_the_whole_binbuf_and_print_escapes_its_terminators() {
    assert_eq!(
        tolist_msg(&raw(&["1", "\\;", "a", "\\,", "b"])),
        vec![
            QAtom::F(QV::K(1.0)),
            QAtom::Sym(";".into()),
            QAtom::Sym("a".into()),
            QAtom::Sym(",".into()),
            QAtom::Sym("b".into())
        ]
    );
    assert_eq!(tolist_msg(&[]), vec![QAtom::Bang]);
    for mode in PD_MODES {
        let q = queue(&probe("p196a_tolist", mode));
        assert_eq!(
            prints(&q, 48 * 17),
            vec![
                "tl: 1 2 \\; foo 3.5 \\, bar \\; 7 \\;",
                "tl: bang",
                "tl: symbol x",
                "tl: 1 2 \\; foo 3.5 \\, bar \\; 7 \\;"
            ]
        );
    }
}

#[test]
fn sequence_steps_follow_text_sequence_doit() {
    let r = raw(&["a", "1", "\\;", "b", "2", "\\,", "3", "\\;", "\\;", "7"]);
    let plain = SeqCfg {
        global: false,
        wait_sym: None,
        wait_n: 0,
    };
    let at = |o: usize| SeqState {
        onset: Some(o),
        lastto: None,
        eaten: false,
    };
    let m = |v: Vec<QAtom>| SeqOut::Out(OutletIdx::new(0), v);
    let sym = |x: &str| QAtom::Sym(x.to_string());
    let k = |v: f32| QAtom::F(QV::K(v));
    // A `,` line: the next one is led by its first symbol.
    let (o, nx, stop) = seq_doit(&r, &plain, &at(3)).expect("step");
    assert_eq!((o, stop), (m(vec![sym("list"), sym("b"), k(2.0)]), false));
    assert_eq!(nx.lastto.as_deref(), Some("b"));
    let (o, nx, _) = seq_doit(&r, &plain, &nx).expect("step");
    assert_eq!((o, nx), (m(vec![sym("list"), sym("b"), k(3.0)]), at(8)));
    // An empty line is an empty list (a bang); the unterminated last line ends at the end.
    let (o, nx, _) = seq_doit(&r, &plain, &at(8)).expect("step");
    assert_eq!((o, nx), (m(vec![QAtom::Bang]), at(9)));
    let (o, nx, _) = seq_doit(&r, &plain, &at(9)).expect("step");
    assert_eq!((o, nx), (m(vec![k(7.0)]), SeqState::END));
    // The end: a bang out of the end outlet, a stop.
    assert_eq!(
        seq_doit(&r, &plain, &SeqState::END),
        Ok((
            SeqOut::Out(OutletIdx::new(1), vec![QAtom::Bang]),
            SeqState::END,
            true
        ))
    );
    // Every step moves to a later state, the end last.
    let (steps, line_ix) = seq_states(&r, 4, &plain).expect("states");
    assert_eq!(steps.last().map(|x| x.0.clone()), Some(SeqState::END));
    for (i, (_, _, nx, _)) in steps.iter().enumerate() {
        assert!(*nx > i || i + 1 == steps.len(), "{:?}", steps);
    }
    assert_eq!(line_ix.len(), 4);
    // `-g`: leading numbers are a wait (out of outlet 0, a stop); a line goes to its first symbol's receivers.
    let g = SeqCfg {
        global: true,
        wait_sym: None,
        wait_n: 0x4000_0000,
    };
    let r = raw(&["5", "6", "foo", "1", "\\;", "foo", "\\;"]);
    let (o, nx, stop) = seq_doit(&r, &g, &at(0)).expect("wait");
    assert_eq!(
        (o, stop),
        (SeqOut::Out(OutletIdx::new(0), vec![k(5.0), k(6.0)]), true)
    );
    let (o, nx, _) = seq_doit(&r, &g, &nx).expect("send");
    assert_eq!(o, SeqOut::Send("foo".into(), vec![k(1.0)]));
    let (o, _, _) = seq_doit(&r, &g, &nx).expect("send");
    assert_eq!(o, SeqOut::Send("foo".into(), vec![QAtom::Bang]));
}

/// The first `n` lines of a probe's libpd trace (its `tests/cases/vanobj.mk` row's golden), without times.
fn trace(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|x| x.to_string()).collect()
}

#[test]
fn sequence_probes_print_pds_trace() {
    for mode in PD_MODES {
        let q = queue(&probe("p196e_seq", mode));
        assert_eq!(
            prints(&q, 48 * 17)[..9].to_vec(),
            trace(&[
                "se: bang",
                "sm: list a 1",
                "sm: list b 2",
                "sm: list b 3",
                "sm: 4 5",
                "sm: symbol c",
                "sm: bang",
                "sm: 7",
                "se: bang"
            ])
        );
        let q = queue(&probe("p196f_seqg", mode));
        assert_eq!(
            prints(&q, 48 * 22),
            trace(&[
                "sw: 10",
                "rf: 1 2",
                "rb2: set 3",
                "rb: set 3",
                "rb2: 4",
                "rb: 4",
                "sw: 20",
                "rf: symbol q",
                "rf: bang",
                "rb2: bang",
                "rb: bang",
                "sw: 30 40",
                "rf: 5",
                "se: bang"
            ])
        );
        let q = queue(&probe("p196g_seqw", mode));
        assert_eq!(
            prints(&q, 48 * 22),
            trace(&[
                "ww: 10",
                "nw: 1 2",
                "wm: list a 1",
                "ww: 5 6",
                "nm: 3 x",
                "nw: 4",
                "wm: list b 2",
                "wm: list b c 3",
                "ww: bang",
                "nm: symbol y",
                "nm: list z 5",
                "ne: bang",
                "wm: symbol d",
                "we: bang",
                "ne: bang"
            ])
        );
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
fn every_other_whole_text_use_is_refused_by_name() {
    let c = |pre: &str, client: &str| client_patch("1 2 \\; a \\;", pre, client, 3);
    let seq = |m: &str| c(&format!("msg 0 0 {}", m), "text sequence \\$0-t");
    refuses(&seq("auto"), PD_TEXT_SEQ_AUTO_REFUSAL);
    // (A `tempo` message box in a patch with a `metro` is refused before it reaches the box.)
    refuses(
        "#X obj 0 0 loadbang;\n#X msg 0 0 tempo 1 msec;\n#X obj 0 0 text sequence t;\n\
         #X obj 0 0 text define -k t;\n#A set 1 \\;;\n#X obj 0 0 r pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        PD_TEXT_SEQ_TEMPO_REFUSAL,
    );
    refuses(&seq("line 2"), PD_TEXT_SEQ_LINE_REFUSAL);
    refuses(&seq("line a"), PD_TEXT_SEQ_LINE_REFUSAL);
    refuses(&seq("frob"), PD_TEXT_MSG_REFUSAL);
    // `-g` to a name no `receive` has, or one a table binds too.
    let g = |extra: &str| {
        format!(
            "{}{}",
            client_patch("x 1 \\;", "msg 0 0 line 0", "text sequence \\$0-t -g", 3),
            extra
        )
    };
    refuses(&g(""), PD_TEXT_SEQ_TARGET_REFUSAL);
    refuses(
        &g("#X obj 0 0 r x;\n#X obj 0 0 table x 4;\n"),
        PD_TEXT_SEQ_TARGET_REFUSAL,
    );
    assert!(build(&pt(&g("#X obj 0 0 r x;\n"), CompatMode::Libpd)).is_ok());
    // The line outlet back into the box (Pd's loop would read the onset it sets); through a `del` it is lowered.
    let back = format!("{}#X connect 6 0 5 0;\n", seq("step"));
    refuses(&back, PD_TEXT_SEQ_REENTRY_REFUSAL);
    let later = format!(
        "{}#X obj 0 0 del 1;\n#X connect 6 0 12 0;\n#X connect 12 0 5 0;\n",
        seq("step")
    );
    for mode in PD_MODES {
        assert!(build(&pt(&later, mode)).is_ok());
    }
    // The search: fewer atoms than keys, a `range` of one number, a relation on a symbol field, another selector.
    let sr = |m: &str, args: &str| {
        c(
            &format!("msg 0 0 {}", m),
            &format!("text search \\$0-t {}", args),
        )
    };
    refuses(&sr("\\$1", "0 1"), PD_TEXT_SEARCH_KEYS_REFUSAL);
    refuses(&sr("range 1", ""), PD_TEXT_SEARCH_KEYS_REFUSAL);
    refuses(&sr("symbol a", "> 0"), PD_TEXT_SEARCH_SYMOP_REFUSAL);
    refuses(&sr("foo 1", ""), PD_TEXT_MSG_REFUSAL);
    refuses(&sr("1", "foo"), PD_TEXT_ARGS_REFUSAL);
    // `text tolist`: a bang only, a name; every client's name inlet. An extra argument is dropped with a warning.
    refuses(&c("+ 0", "text tolist \\$0-t"), PD_TEXT_MSG_REFUSAL);
    super::text_tests::warns_then_builds(
        &c("msg 0 0 bang", "text tolist \\$0-t x"),
        &c("msg 0 0 bang", "text tolist \\$0-t"),
    );
    refuses(
        &c("msg 0 0 bang", "text sequence"),
        PD_TEXT_CLIENT_NO_NAME_REFUSAL,
    );
    {
        let client = "text sequence \\$0-t";
        refuses(
            &format!(
                "{}#X connect 5 0 6 1;\n",
                c("msg 0 0 symbol \\$0-t", client)
            ),
            PD_TEXT_NAME_INLET_REFUSAL,
        );
    }
}
