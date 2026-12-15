//! A `text` client's name inlet (its rightmost: Pd's `symbolinlet_new`, pure-data f009fd8d src/x_text.c) re-targets
//! the client at run time. A client whose name inlet is fed holds its current text in a cell, a `symbol` into the
//! inlet stores it (a constant one, or an id the symbol-value analysis bounds), and a message into inlet 0
//! dispatches on it, each case the client's own code over that text; a name that is no `text define` posts "text:
//! couldn't find text buffer 'NAME'" and does nothing more (`text_client_getbuf`, x_text.c:658-672). The renders
//! against libpd are the p206 rows of the compliance test suite (tests/cases/vanobj.mk).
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

/// The plan's prints (`label: atoms`) over its reference machine's first 64 samples.
fn prints(p: &Patch) -> Vec<String> {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
        .run(48000.0, 64)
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

/// Two constant texts `ta` (lines `1 2`, `3`) and `tb` (one line `10 20 30`), `client` (node 4) printing its left
/// outlet as `p` (node 5), and one message box per `steps` entry `(text, inlet)` wired to the client, sent in order
/// at load (the trigger sends right to left).
fn patch(client: &str, steps: &[(&str, usize)]) -> String {
    let mut s = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n#X obj 0 0 text define -k ta;\n#A set 1 2 \\; 3 \\;;\n\
         #X obj 0 0 text define -k tb;\n#A set 10 20 30 \\;;\n#X obj 0 0 {};\n#X obj 0 0 print p;\n",
        " b".repeat(steps.len()),
        client
    );
    for (m, _) in steps {
        s.push_str(&format!("#X msg 0 0 {};\n", m));
    }
    s.push_str("#X connect 0 0 1 0;\n#X connect 4 0 5 0;\n");
    let first = 6;
    for (i, (_, inlet)) in steps.iter().enumerate() {
        s.push_str(&format!(
            "#X connect 1 {} {} 0;\n",
            steps.len() - 1 - i,
            first + i
        ));
        if *inlet != 99 {
            s.push_str(&format!("#X connect {} 0 4 {};\n", first + i, inlet));
        }
    }
    s
}

#[test]
fn a_constant_symbol_into_the_name_inlet_retargets_the_client() {
    for mode in PD_MODES {
        let size = patch(
            "text size ta",
            &[
                ("bang", 0),
                ("symbol tb", 1),
                ("bang", 0),
                ("symbol ta", 1),
                ("bang", 0),
            ],
        );
        assert_eq!(
            prints(&pt(&size, mode)),
            ["p: 2", "p: 1", "p: 2"],
            "{:?}",
            mode
        );
        let get = patch(
            "text get ta",
            &[
                ("0", 0),
                ("symbol tb", 3),
                ("0", 0),
                ("symbol ta", 3),
                ("1", 0),
            ],
        );
        assert_eq!(
            prints(&pt(&get, mode)),
            ["p: 1 2", "p: 10 20 30", "p: 3"],
            "{:?}",
            mode
        );
        let tolist = patch(
            "text tolist ta",
            &[("bang", 0), ("symbol tb", 1), ("bang", 0)],
        );
        assert_eq!(
            prints(&pt(&tolist, mode)),
            ["p: 1 2 \\; 3 \\;", "p: 10 20 30 \\;"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_name_that_is_no_text_posts_and_does_nothing() {
    for mode in PD_MODES {
        let size = patch(
            "text size ta",
            &[("symbol zz", 1), ("bang", 0), ("symbol tb", 1), ("bang", 0)],
        );
        assert_eq!(
            prints(&pt(&size, mode)),
            ["error: text: couldn't find text buffer 'zz'", "p: 1"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_writer_with_a_fed_name_inlet_writes_the_text_it_names() {
    for mode in PD_MODES {
        let mut s = patch(
            "text insert ta",
            &[("symbol tb", 2), ("7 8", 0), ("bang", 99)],
        );
        // `text size tb` (node 9) read by the last step's bang, printing as `n`.
        s.push_str("#X obj 0 0 text size tb;\n#X obj 0 0 print n;\n");
        s.push_str("#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n");
        let r = prints(&pt(&s, mode));
        assert_eq!(r, ["n: 2"], "{:?}", mode);
    }
}

#[test]
fn what_stays_refused_is_refused_by_name() {
    for mode in PD_MODES {
        // `text sequence` keeps its state for one text; a non-symbol message names no text.
        for (client, ni, m) in [
            ("text sequence ta", 1, "symbol tb"),
            ("text size ta", 1, "1"),
            ("text get ta", 3, "foo"),
        ] {
            let body = patch(client, &[(m, ni)]);
            let e = build(&pt(&body, mode)).expect_err(&body);
            assert!(
                e.text().contains(PD_TEXT_NAME_INLET_REFUSAL),
                "{}\n{}",
                body,
                e
            );
        }
    }
}
