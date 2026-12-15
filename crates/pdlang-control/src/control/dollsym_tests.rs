//! Message-box dollar symbols in libpd / pdlang mode (dollsym.rs): Pd's realisation of each `$N` (`src/m_binbuf.c`
//! `binbuf_realizedollsym`, a float argument as `atom_string`'s `%g`), as an argument and as a `;` destination, on the
//! static loadbang schedule; hvcc mode keeps its refusal. The renders against libpd are the `pdollsym` rows of the
//! compliance test suite (tests/cases/dollsym.mk).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// The plan of `body` (desugared as the driver does) in `mode`.
fn plan(body: &str, mode: CompatMode) -> Result<ControlPlan, Diag> {
    ControlPlan::build(&desugar_gui(&pt(body, mode))).map(|p| p.expect("engaged"))
}

/// The refusal of `body` in `mode`.
fn refusal(body: &str, mode: CompatMode) -> String {
    match plan(body, mode) {
        Ok(_) => panic!("lowers"),
        Err(e) => e.into_text(),
    }
}

/// The root print calls of the static plan of `body`, as `<label>: <atoms>`.
fn prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = plan(body, mode).expect("lowers");
    p.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::Bang => "bang".to_string(),
                        MAtom::F(v) => format!("{}", v),
                        MAtom::Stop => "stop".to_string(),
                        MAtom::Sym(s) => format!("'{}'", s),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// A loadbang message box `[args(` into message box `[msg(`, whose outlet feeds `print p`, with a tone.
fn into_print(args: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 print p;\n#X obj 0 0 osc~ 440;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
        args, msg
    )
}

#[test]
fn realise_is_pds() {
    let f = MAtom::F;
    let s = |x: &str| MAtom::Sym(x.to_string());
    assert_eq!(
        pd_realize_dollsym("$1-tbl", &[f(1003.0)]),
        Ok("1003-tbl".into())
    );
    assert_eq!(
        pd_realize_dollsym("pre$2", &[s("a"), s("b")]),
        Ok("preb".into())
    );
    // A float is `%g` of the t_float: 0.5, 1e+06, 1.67772e+07 (16777217 rounds to 16777216 in binary32).
    assert_eq!(
        pd_realize_dollsym("$1-$2-$3", &[f(0.5), f(1e6), f(16777217.0)]),
        Ok("0.5-1e+06-1.67772e+07".into())
    );
    assert_eq!(pd_realize_dollsym("$1$1", &[f(-2.0)]), Ok("-2-2".into()));
    // A `$` no digit follows stays (`binbuf_expanddollsym`'s "$bla"); `$10` is argument 10.
    assert_eq!(pd_realize_dollsym("$x$1", &[f(7.0)]), Ok("$x7".into()));
    assert_eq!(pd_realize_dollsym("a$10", &[f(1.0)]), Err(10));
    // Out of range, a bang argument (Pd's box gets none) and `$0` give no symbol.
    assert_eq!(pd_realize_dollsym("$2-x", &[f(1.0)]), Err(2));
    assert_eq!(pd_realize_dollsym("$1-x", &[MAtom::Bang]), Err(1));
    assert_eq!(pd_realize_dollsym("$0-x", &[]), Err(0));
}

#[test]
fn which_tokens_are_dollar_symbols() {
    assert_eq!(pd_dollsym("\\$1-tbl").as_deref(), Some("$1-tbl"));
    assert_eq!(pd_dollsym("pre\\$2").as_deref(), Some("pre$2"));
    assert_eq!(pd_dollsym("\\$1-\\$2").as_deref(), Some("$1-$2"));
    // A `$0` reference is already Pd's 0 (`$00` too; `$01` is `$1`).
    assert_eq!(pd_dollsym("a\\$1-\\$0").as_deref(), Some("a$1-0"));
    assert_eq!(pd_dollsym("\\$00-\\$01").as_deref(), Some("0-$01"));
    // A whole `$N`, a plain symbol and a `$` with no digit are not.
    for t in ["\\$1", "foo", "\\$x"] {
        assert_eq!(pd_dollsym(t), None, "{}", t);
    }
}

/// The constants a message box's `$0` makes (`desugar`'s rewrite): a whole `$0` is `0`, a symbol whose only references
/// are `$0` is the plain symbol; a symbol that also holds `$N`, a numeric text and every other token are left.
#[test]
fn dollar_zero_constants() {
    for (t, want) in [
        ("\\$0", Some("0")),
        ("\\$0-x", Some("0-x")),
        ("pre\\$0", Some("pre0")),
        ("\\$0-\\$0", Some("0-0")),
        ("\\$0-\\$1", None),
        ("\\$0.5", None),
        ("\\$1", None),
        ("\\$1-x", None),
        ("foo", None),
        ("7", None),
    ] {
        assert_eq!(pd_msg_dollar0(t).as_deref(), want, "{}", t);
    }
}

#[test]
fn destination_patterns_match_names() {
    assert!(pd_dollsym_matches("$1-x", "7-x"));
    assert!(pd_dollsym_matches("$1-x", "-x"));
    assert!(pd_dollsym_matches("$1-$2", "a-b-c"));
    assert!(pd_dollsym_matches("pre$1", "pre"));
    assert!(!pd_dollsym_matches("$1-x", "7-y"));
    assert!(!pd_dollsym_matches("pre$1", "pr"));
    assert!(pd_dollsym_matches("$x$1", "$x7"));
}

/// An argument: `[7(` -> `[foo $1-x(` sends `foo 7-x`.
#[test]
fn argument_is_realised() {
    for m in PD_MODES {
        assert_eq!(
            prints(&into_print("7", "foo \\$1-x"), m),
            vec!["p: 'foo' '7-x'"]
        );
    }
}

/// Two dollars in one symbol, floats written as Pd's `%g`.
#[test]
fn two_dollars_and_float_text() {
    for m in PD_MODES {
        assert_eq!(
            prints(&into_print("0.5 1e+06", "list \\$1-\\$2 \\$2"), m),
            vec!["p: 'list' '0.5-1e+06' 1000000"]
        );
    }
}

/// hvcc mode keeps the message-atom refusal.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = refusal(&into_print("7", "foo \\$1-x"), CompatMode::Hvcc);
    assert!(
        e.contains("message atom `\\$1-x` ($0 / non-numeric $) is not supported"),
        "{}",
        e
    );
}

/// A message box's `$0` is 0 on the static schedule (Pd 0.56-5 at loadbang: `[$0 7(` prints `b: 0 7`, `[symbol
/// $0-x(` prints `c: symbol 0-x`; the libpd goldens of tests/cases/msgdollar0.mk): a whole `$0`, `$0-x`, `pre$0`.
#[test]
fn dollar_zero_is_zero_on_the_static_schedule() {
    for m in PD_MODES {
        assert_eq!(prints(&into_print("7", "\\$0 \\$1"), m), vec!["p: 0 7"]);
        assert_eq!(
            prints(&into_print("7", "foo \\$0-x pre\\$0"), m),
            vec!["p: 'foo' '0-x' 'pre0'"]
        );
    }
}

/// A symbol mixing `$0` and `$1` is realised with 0 for `$0` where the static schedule realises dollar symbols.
#[test]
fn dollar_zero_and_one_symbol_is_realised() {
    for m in PD_MODES {
        assert_eq!(
            prints(&into_print("7", "foo \\$0-\\$1"), m),
            vec!["p: 'foo' '0-7'"]
        );
    }
}

/// hvcc mode keeps the message-atom refusal of a whole `$0` and of `$0-x`.
#[test]
fn hvcc_mode_keeps_the_dollar_zero_refusal() {
    for (msg, tok) in [("\\$0 7", "\\$0"), ("foo \\$0-x", "\\$0-x")] {
        let e = refusal(&into_print("7", msg), CompatMode::Hvcc);
        assert!(
            e.contains(&format!(
                "message atom `{}` ($0 / non-numeric $) is not supported",
                tok
            )),
            "{}",
            e
        );
    }
}

/// A `[loadbang]` -> `[metro 300]` -> `[MSG(` -> `[print p]` patch, with a tone: the box fires on the run-time queue.
fn on_queue(msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 300;\n#X msg 0 0 {};\n#X obj 0 0 print p;\n#X obj 0 0 osc~ 440;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
        msg
    )
}

/// The run-time queue's prints of `body` in `mode` over `samples` at 48 kHz, as `label: atoms`.
fn queue_prints(body: &str, mode: CompatMode, samples: u64) -> Vec<String> {
    let q = build_queue(&desugar_gui(&pt(body, mode))).unwrap_or_else(|e| panic!("lowers: {}", e));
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

/// The run-time queue's refusal of `body` in `mode`.
fn queue_refusal(body: &str, mode: CompatMode) -> String {
    match build_queue(&desugar_gui(&pt(body, mode))) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// On the run-time queue a whole `$0` and a symbol holding only `$0` are Pd's constants (two metro ticks: 0 and
/// 300 ms); a symbol that also holds `$1`, fed the metro's bang, names no argument (Pd posts "argument number out of
/// range") and is refused by name.
#[test]
fn dollar_zero_on_the_queue() {
    for m in PD_MODES {
        assert_eq!(
            queue_prints(&on_queue("\\$0 7"), m, 24000),
            vec!["p: 0 7", "p: 0 7"]
        );
        assert_eq!(
            queue_prints(&on_queue("symbol $0-x"), m, 24000),
            vec!["p: symbol 0-x", "p: symbol 0-x"]
        );
        let e = queue_refusal(&on_queue("foo \\$0-\\$1"), m);
        assert!(
            e.contains("message atom `0-$1`: `$1` beyond the incoming 0-atom message"),
            "{}",
            e
        );
    }
}

/// `[loadbang]` -> `[metro 300]` -> `SRC` (boxes and wires after the metro, node 2 on, its outlet node `last`) ->
/// `[MSG(` -> `[print p]`, with a tone.
fn on_queue_from(src: &str, last: usize, msg: &str) -> String {
    let n = src.matches("#X ").count() - src.matches("#X connect").count();
    let (mb, pb) = (2 + n, 3 + n);
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 300;\n{}#X msg 0 0 {};\n#X obj 0 0 print p;\n#X obj 0 0 osc~ 440;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n\
         #X connect {} 0 {} 0;\n",
        src,
        msg,
        last,
        mb,
        mb,
        pb,
        pb + 1,
        pb + 2
    )
}

/// On the run-time queue a dollar symbol is realised from the message (Pd 0.56-5: `[f 5]` -> `[$0-$1(` prints
/// `d: 0-5`, `[$1-x(` `d: 5-x`; tests/cases/emsg.mk): a float the analysis bounds to one value is its `%g` text.
#[test]
fn float_of_one_value_on_the_queue() {
    for m in PD_MODES {
        assert_eq!(
            queue_prints(
                &on_queue_from("#X obj 0 0 f 5;\n", 2, "\\$0-\\$1"),
                m,
                24000
            ),
            vec!["p: 0-5", "p: 0-5"]
        );
        assert_eq!(
            queue_prints(
                &on_queue_from("#X obj 0 0 f 0.5;\n", 2, "foo \\$1-x \\$1"),
                m,
                24000
            ),
            vec!["p: foo 0.5-x 0.5", "p: foo 0.5-x 0.5"]
        );
    }
}

/// A run-time symbol is a lookup on its id: a counter `[f]` x `[+ 1]` x `[mod 2]` -> `[sel 0]` picks `[symbol foo(` or
/// `[symbol bar(` into `[symbol]`, whose output is realised into `$1-x` and `$0-$1`.
#[test]
fn run_time_symbol_on_the_queue() {
    let src = "#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 2;\n#X obj 0 0 sel 0;\n#X msg 0 0 symbol foo;\n\
               #X msg 0 0 symbol bar;\n#X obj 0 0 symbol;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
               #X connect 4 0 2 1;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n\
               #X connect 6 0 8 0;\n#X connect 7 0 8 0;\n";
    for m in PD_MODES {
        assert_eq!(
            queue_prints(&on_queue_from(src, 8, "\\$1-x \\$0-\\$1"), m, 36000),
            vec!["p: foo-x 0-foo", "p: bar-x 0-bar", "p: foo-x 0-foo"]
        );
    }
}

/// A counter's float takes an open set of values: its `%g` text is refused by name (docs/DESIGN-symbols.md Q6).
#[test]
fn open_float_on_the_queue_is_refused() {
    let src = "#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n";
    for m in PD_MODES {
        let e = queue_refusal(&on_queue_from(src, 2, "\\$1-x"), m);
        assert!(
            e.contains(
                "message atom `$1-x` realised from `$1`, a run-time float the queue's interval analysis does not \
                 bound to one value"
            ),
            "{}",
            e
        );
    }
}

/// Two run-time arguments in one dollar symbol are refused by name.
#[test]
fn two_run_time_arguments_are_refused() {
    let src = "#X obj 0 0 f 1;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f;\n#X obj 0 0 pack f f;\n#X connect 2 0 3 0;\n\
               #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 1 5 1;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        let e = queue_refusal(&on_queue_from(src, 5, "\\$1-\\$2"), m);
        assert!(
            e.contains("message atom `$1-$2`: a dollar symbol realised from two different run-time arguments"),
            "{}",
            e
        );
    }
}

/// A `;` part's receiver `$0-r` names the receive `0-r`, as Pd realises the target (`binbuf_eval`): a constant send
/// (the plain `[r 0-r]`, a host receive, puts the patch on the run-time queue).
#[test]
fn dollar_zero_destination_is_zero() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 \\; \\$0-r go 5;\n#X obj 0 0 r 0-r;\n#X obj 0 0 print got;\n\
                #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        assert_eq!(queue_prints(body, m, 512), vec!["got: go 5"]);
    }
}

/// `$2` of a one-atom message: Pd posts "argument number out of range"; refused by name.
#[test]
fn argument_out_of_range_is_refused() {
    for m in PD_MODES {
        let e = refusal(&into_print("7", "foo \\$2-x"), m);
        assert!(
            e.contains("message atom `$2-x`: `$2` beyond the incoming 1-atom message"),
            "{}",
            e
        );
    }
}

/// A `;` part whose destination is a dollar symbol: `[7(` -> `[; $1-x go $1(` reaches `[r 7-x]` only.
fn dest_patch(dest: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X msg 0 0 \\; {} go \\$1;\n#X obj 0 0 r 7-x;\n#X obj 0 0 print got;\n\
         #X obj 0 0 r 8-x;\n#X obj 0 0 print other;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n",
        dest
    )
}

#[test]
fn destination_is_realised() {
    for m in PD_MODES {
        assert_eq!(prints(&dest_patch("\\$1-x"), m), vec!["got: 'go' 7"]);
    }
}

#[test]
fn destination_out_of_range_is_refused() {
    for m in PD_MODES {
        let e = refusal(&dest_patch("\\$2-x"), m);
        assert!(
            e.contains("`;` message destination `$2-x`: `$2` beyond the incoming 1-atom message"),
            "{}",
            e
        );
    }
}

/// A destination that realises to a name nothing binds (Pd: "no such object") is refused by name.
#[test]
fn destination_with_no_receiver_is_refused() {
    for m in PD_MODES {
        let body = dest_patch("\\$1-x").replace("#X msg 0 0 7;", "#X msg 0 0 9;");
        let e = refusal(&body, m);
        assert!(
            e.contains("`;` message destination `$1-x` realised to `9-x`"),
            "{}",
            e
        );
    }
}

/// `lower_pd_sends` wires a dollar-symbol part to one `[s NAME]` per receive or table name it can realise to.
#[test]
fn candidates_are_receives_and_tables() {
    let body = "#X obj 0 0 r 7-x;\n#X obj 0 0 r 8-y;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
                #X array 9-x 4 float 0;\n#X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n";
    let p = pt(body, CompatMode::Libpd);
    assert_eq!(
        pd_dollsym_candidates(&p, "$1-x"),
        vec!["7-x".to_string(), "9-x".to_string()]
    );
}

/// ELSE's `dollsym` as the loader writes it (`$0` 1001, one argument `7`, stored `c0`), fed by a `[t b b b b b b b]`
/// from a loadbang, right to left: a bang, a float, a `symbol` of an escaped `$1`, a bang, a one-symbol list, an
/// `anything` of an argument and one of none; then the `SRC` source (node 10) into it on outlet 0 of its own.
fn else_dollsym_patch() -> String {
    "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b b b;\n#X msg 0 0 5;\n#X obj 0 0 symbol $1-k;\n\
     #X msg 0 0 list foo;\n#X msg 0 0 bar 1;\n#X msg 0 0 bar;\n#X obj 0 0 else/dollsym 1001 1 7 c0;\n\
     #X obj 0 0 print p;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 6 7 0;\n\
     #X connect 1 5 2 0;\n#X connect 2 0 7 0;\n#X connect 1 4 3 0;\n#X connect 3 0 7 0;\n#X connect 1 3 7 0;\n\
     #X connect 1 2 4 0;\n#X connect 4 0 7 0;\n#X connect 1 1 5 0;\n#X connect 5 0 7 0;\n#X connect 1 0 6 0;\n\
     #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 9 0 10 0;\n"
        .to_string()
}

/// On the static schedule `dollsym` realises a `symbol` and an `anything` of no arguments against its canvas
/// environment, stores and outputs them, outputs the stored symbol on a bang, and does nothing for a float or an
/// `anything` of arguments.
#[test]
fn else_dollsym_on_the_static_schedule() {
    for m in PD_MODES {
        assert_eq!(
            prints(&else_dollsym_patch(), m),
            vec![
                "p: 'symbol' 'c0'",
                "p: 'symbol' '7-k'",
                "p: 'symbol' '7-k'",
                "p: 'symbol' 'foo'",
                "p: 'symbol' 'bar'"
            ],
            "{:?}",
            m
        );
    }
}

/// A symbol that realises to one holding a `$` and a digit (`$3` past the environment's one argument) is refused by
/// name.
#[test]
fn else_dollsym_keeps_no_dollar() {
    let body = else_dollsym_patch().replace("symbol $1-k", "symbol $3-k");
    for m in PD_MODES {
        let e = refusal(&body, m);
        assert!(
            e.contains("realises `$3-k` as `$3-k`, which is not one plain symbol"),
            "{}",
            e
        );
    }
}

/// A metro counting into `[sel 0 1]`, whose outlets set a `[symbol]` to an escaped `$1-p` or `$1-q` before it is
/// banged into `dollsym`: a run-time symbol from a finite set, realised over its ids on the queue (four ticks).
fn else_dollsym_rt_patch(src: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 300;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f;\n\
         #X obj 0 0 mod 2;\n#X obj 0 0 sel 0 1;\n#X obj 0 0 symbol $1-p;\n#X obj 0 0 symbol $1-q;\n\
         #X obj 0 0 symbol;\n{}\n#X obj 0 0 print p;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n\
         #X connect 4 1 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 1 8 0;\n#X connect 7 0 9 1;\n\
         #X connect 8 0 9 1;\n#X connect 4 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
         #X connect 12 0 13 0;\n",
        src
    )
}

#[test]
fn else_dollsym_realises_a_finite_set_on_the_queue() {
    for m in PD_MODES {
        assert_eq!(
            queue_prints(
                &else_dollsym_rt_patch("#X obj 0 0 else/dollsym 1001 1 7;"),
                m,
                48000
            ),
            vec![
                "p: symbol 7-p",
                "p: symbol 7-q",
                "p: symbol 7-p",
                "p: symbol 7-q"
            ],
            "{:?}",
            m
        );
    }
}

/// A run-time symbol that each tick makes longer (`dollsym` into a `makefilename %s-x` that sets the `[symbol]`
/// feeding it) is from an open set: refused by name.
#[test]
fn else_dollsym_refuses_an_open_set() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 300;\n#X obj 0 0 symbol p;\n#X obj 0 0 else/dollsym 1001 0;\n\
                #X obj 0 0 makefilename %s-x;\n#X obj 0 0 print p;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 2 1;\n#X connect 3 0 5 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        let e = queue_refusal(body, m);
        assert!(e.contains("`else/dollsym` (node 3)"), "{}", e);
        assert!(e.contains("(an id from an open set)"), "{}", e);
    }
}
