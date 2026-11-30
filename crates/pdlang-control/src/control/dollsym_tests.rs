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
fn plan(body: &str, mode: CompatMode) -> Result<ControlPlan, String> {
    ControlPlan::build(&desugar_gui(&pt(body, mode))).map(|p| p.expect("engaged"))
}

/// The refusal of `body` in `mode`.
fn refusal(body: &str, mode: CompatMode) -> String {
    match plan(body, mode) {
        Ok(_) => panic!("lowers"),
        Err(e) => e,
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
    // A whole `$N`, a plain symbol, a `$` with no digit and a `$0` inside a symbol are not.
    for t in ["\\$1", "foo", "\\$x", "\\$0-tbl", "a\\$1-\\$0"] {
        assert_eq!(pd_dollsym(t), None, "{}", t);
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

/// hvcc mode (C3) keeps the message-atom refusal.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = refusal(&into_print("7", "foo \\$1-x"), CompatMode::Hvcc);
    assert!(
        e.contains("message atom `\\$1-x` ($0 / non-numeric $) is not supported"),
        "{}",
        e
    );
}

/// `$0` inside a message-box symbol keeps the message-atom refusal in every mode.
#[test]
fn dollar_zero_symbol_keeps_its_refusal() {
    for m in PD_MODES {
        let e = refusal(&into_print("7", "foo \\$0-x"), m);
        assert!(
            e.contains("message atom `\\$0-x` ($0 / non-numeric $)"),
            "{}",
            e
        );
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
