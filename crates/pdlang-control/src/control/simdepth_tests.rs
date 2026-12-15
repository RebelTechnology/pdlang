//! The compile-time simulation's depth limit ([`MAX_DEPTH_SIM`]): a straight control chain deeper than the limit is
//! refused with the depth text ([`sim_depth_refusal`]), a message loop with the loop text ([`SIM_LOOP_REFUSAL`]), in
//! the three modes; a chain under the limit builds.
use super::super::*;
use super::{sim_depth_refusal, MAX_DEPTH_SIM, SIM_LOOP_REFUSAL};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// `loadbang -> [1( -> n x [+ 1] -> sig~ -> dac~`: a chain of `n` distinct objects, no loop.
fn chain(n: usize) -> String {
    let mut s =
        String::from("#N canvas 0 0 400 400 12;\n#X obj 10 10 loadbang;\n#X msg 10 20 1;\n");
    for i in 0..n {
        s.push_str(&format!("#X obj 10 {} + 1;\n", 30 + i));
    }
    s.push_str("#X obj 10 9000 sig~;\n#X obj 10 9010 dac~;\n#X connect 0 0 1 0;\n");
    for i in 0..=n + 1 {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", i + 1, i + 2));
    }
    s
}

/// `loadbang -> [1( -> [+ 1] -> [+ 1] -> ` the first `[+ 1]`'s left inlet (and on to `sig~ -> dac~`): a message
/// loop nothing stops.
const LOOP: &str = "#N canvas 0 0 400 400 12;\n#X obj 10 10 loadbang;\n#X msg 10 20 1;\n#X obj 10 40 + 1;\n\
#X obj 10 70 + 1;\n#X obj 10 100 sig~;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";

fn build(text: &str, mode: CompatMode) -> Result<Option<ControlPlan>, Diag> {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
}

#[test]
fn a_chain_past_the_limit_gets_the_depth_text() {
    let depth = sim_depth_refusal();
    assert!(depth.contains(&MAX_DEPTH_SIM.to_string()), "{}", depth);
    for mode in MODES {
        let e = match build(&chain(MAX_DEPTH_SIM + 100), mode) {
            Err(e) => e,
            Ok(_) => panic!("{:?}: a {}-deep chain builds", mode, MAX_DEPTH_SIM + 100),
        };
        assert!(e.text().contains(&depth), "{:?}: {}", mode, e);
        assert!(!e.text().contains(SIM_LOOP_REFUSAL), "{:?}: {}", mode, e);
    }
}

#[test]
fn a_chain_under_the_limit_builds() {
    for mode in MODES {
        if let Err(e) = build(&chain(MAX_DEPTH_SIM - 100), mode) {
            panic!("{:?}: {}", mode, e);
        }
    }
}

#[test]
fn a_message_loop_keeps_the_loop_text() {
    for mode in MODES {
        let e = match build(LOOP, mode) {
            Err(e) => e,
            Ok(_) => panic!("{:?}: the loop builds", mode),
        };
        assert!(e.text().contains(SIM_LOOP_REFUSAL), "{:?}: {}", mode, e);
        assert!(
            !e.text().contains(&sim_depth_refusal()),
            "{:?}: {}",
            mode,
            e
        );
    }
}
