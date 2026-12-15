//! A libpd / pdlang-mode `[pipe <symbol>]` on the run-time queue: Pd's `pipe_new` (`src/x_time.c:437-466` at
//! pure-data f009fd8d) posts `bad time delay value` and makes a one-float pipe of delay 0, so the box runs as
//! `[pipe 0]`. A typed pipe with a symbol delay and every hvcc-mode form stay refused. The renders against libpd are
//! the compliance suite's `bgpf_` rows (`tests/cases/bagpipe.mk`).
use super::super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `[loadbang]` -> `[metro 10]` -> `[f]` counting up -> `[pipe <args>]` -> `[print P]` (the metro puts the patch on
/// the run-time queue); a `[7(` into the pipe's right inlet at load when `set_delay`.
fn body(pipe_args: &str, set_delay: bool) -> String {
    let mut s = String::from("#N canvas 0 0 400 300 10;\n");
    s += "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n";
    s += &format!(
        "#X obj 0 0 pipe {};\n#X obj 0 0 print P;\n#X msg 0 0 7;\n",
        pipe_args
    );
    s += "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n";
    s += "#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";
    if set_delay {
        s += "#X connect 0 0 6 0;\n#X connect 6 0 4 1;\n";
    }
    s
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", body).expect("parses");
    p.compat = mode;
    p
}

/// The queue plan's prints over 25 ms at 48 kHz, `@sample label: atoms`.
fn qprints(p: &Patch) -> Vec<String> {
    let q = ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    q.run(48000.0, 1200)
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
    match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

#[test]
fn a_symbol_delay_is_a_one_float_pipe_of_delay_zero_in_the_pd_modes() {
    for m in PD_MODES {
        let want = qprints(&pt(&body("0", false), m));
        assert_eq!(want, vec!["@0 P: 0", "@480 P: 1", "@960 P: 2"], "{:?}", m);
        assert_eq!(qprints(&pt(&body("foo", false), m)), want, "{:?}", m);
    }
}

#[test]
fn a_symbol_delay_pipe_takes_a_delay_from_its_right_inlet() {
    for m in PD_MODES {
        let got = qprints(&pt(&body("foo", true), m));
        assert_eq!(got, qprints(&pt(&body("0", true), m)), "{:?}", m);
        // The loadbang starts the metro before it sends the `7` (connection order): the first count leaves at
        // delay 0, the next ones 7 ms (336 samples) after their tick.
        assert_eq!(got, vec!["@0 P: 0", "@816 P: 1"], "{:?}", m);
    }
}

#[test]
fn a_typed_pipe_with_a_symbol_delay_and_the_hvcc_mode_form_stay_refused() {
    for m in PD_MODES {
        let e = refusal(&pt(&body("1 foo", false), m));
        assert!(e.contains("`pipe`"), "{:?}: {}", m, e);
    }
    let e = refusal(&pt(&body("foo", false), CompatMode::Hvcc));
    assert!(e.contains("`pipe`"), "{}", e);
}
