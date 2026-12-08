//! A `set` into `threshold~` on the timed plan: in libpd / pdlang mode `threshold_tilde_set` at the message's time
//! ([`TAct::SchmittSet`], `lo > hi` clamped to `hi`), or Pd's bad-arguments post when the message lacks four leading
//! floats; in hvcc mode every left-inlet message stays a no-op.
use super::super::*;
use super::{TAct, TAtom, THR_SET_BADARG};
use crate::pdparse::CompatMode;

/// `loadbang -> del 100 -> [<msg>( -> threshold~ 0.5 10 -0.5 10` fed by `osc~ 3`, outlets into `print H` / `print L`.
fn patch(msg: &str) -> String {
    format!(
        "#N canvas 0 0 400 400 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 {msg};\n\
         #X obj 0 0 osc~ 3;\n#X obj 0 0 threshold~ 0.5 10 -0.5 10;\n#X obj 0 0 print H;\n\
         #X obj 0 0 print L;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n"
    )
}

fn build(text: &str, mode: CompatMode) -> ControlPlan {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
        .expect("builds")
        .expect("a plan")
}

/// Every timed event of the plan's first leaf: (its template's action, label, atoms).
fn events(p: &ControlPlan) -> Vec<(TAct, String, Vec<TAtom>)> {
    let tp = p.timed.as_ref().expect("a timed plan");
    tp.leaves[0]
        .iter()
        .map(|e| {
            let (l, a) = tp.templates[e.tpl].clone();
            (tp.act(e.tpl), l, a)
        })
        .collect()
}

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

#[test]
fn a_timed_set_is_an_action_with_four_floats() {
    for mode in PD_MODES {
        // A fifth atom is dropped, as Pd's A_FLOAT x 4 method does.
        let p = build(&patch("set 0.9 10 -0.9 12 7"), mode);
        assert!(p.sigctl.as_ref().unwrap().thr.as_ref().unwrap().pd);
        let ev = events(&p);
        assert_eq!(ev.len(), 1, "{mode:?}: {ev:?}");
        assert_eq!(
            ev[0].0,
            TAct::SchmittSet {
                hi: 0.9,
                hidead: 10.0,
                lo: -0.9,
                lodead: 12.0
            },
            "{mode:?}"
        );
        let tp = p.timed.as_ref().unwrap();
        assert_eq!(tp.leaves[0][0].ts, vec![100.0], "{mode:?}");
    }
}

#[test]
fn a_timed_set_clamps_lo_to_hi() {
    for mode in PD_MODES {
        let ev = events(&build(&patch("set 0.5 10 0.9 10"), mode));
        assert_eq!(
            ev[0].0,
            TAct::SchmittSet {
                hi: 0.5,
                hidead: 10.0,
                lo: 0.5,
                lodead: 10.0
            },
            "{mode:?}"
        );
    }
}

#[test]
fn a_set_without_four_floats_is_pds_post() {
    let want: Vec<TAtom> = THR_SET_BADARG
        .split(' ')
        .map(|w| TAtom::C(MAtom::Sym(w.to_string())))
        .collect();
    assert_eq!(
        THR_SET_BADARG,
        "bad arguments for message 'set' to object 'threshold~'"
    );
    for mode in PD_MODES {
        for msg in ["set 0.9 10", "set 0.9 x -0.9 10", "set"] {
            let ev = events(&build(&patch(msg), mode));
            assert_eq!(
                ev,
                vec![(TAct::Print, "error".to_string(), want.clone())],
                "{mode:?} {msg}"
            );
        }
    }
}

#[test]
fn another_left_inlet_message_does_nothing() {
    for mode in PD_MODES {
        for msg in ["foo 1 2 3 4", "0.25"] {
            let ev = events(&build(&patch(msg), mode));
            assert!(ev.is_empty(), "{mode:?} {msg}: {ev:?}");
        }
    }
}

#[test]
fn hvcc_mode_keeps_the_set_a_no_op() {
    for msg in ["set 0.9 10 -0.9 10", "set 0.9 10"] {
        let p = build(&patch(msg), CompatMode::Hvcc);
        assert!(!p.sigctl.as_ref().unwrap().thr.as_ref().unwrap().pd);
        let ev = events(&p);
        assert!(ev.is_empty(), "{msg}: {ev:?}");
    }
}
