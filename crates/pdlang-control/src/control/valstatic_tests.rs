//! Vanilla Pd's `value` / `v` (src/x_connective.c:1572-1708 at f009fd8d) on the pd modes' static loadbang schedule: a
//! `value` chain whose every input is a loadbang-time constant builds there (`Sim::pd_value_send`, one float per name,
//! the build modelling the lifted classes), a run-time input into the chain keeps the run-time queue, and hvcc mode
//! and the earlier static builds keep the `value` refusal. The renders against libpd: `tests/cases/valstatic.mk`.
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    // the front end's `sig~` var in front of a message-fed binop inlet (`*~`'s right inlet)
    insert_binop_vars(&desugar_gui(&p))
}

fn refused(r: Result<Option<ControlPlan>, Diag>) -> String {
    match r {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

fn plan(p: &Patch) -> ControlPlan {
    ControlPlan::build(p).expect("lowers").expect("engaged")
}

/// The prints `label: value` of the plan's ops, in order.
fn prints(pl: &ControlPlan) -> Vec<String> {
    pl.all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(v) => format!("{}", v),
                        a => format!("{:?}", a),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// `loadbang -> t b b`: the right outlet stores `0.5` into `value x`, the left bangs another box of `x` into a
/// `print` and the right inlet of a `*~` (nodes 0 .. 9).
const CHAIN: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 0.5;\n#X obj 0 0 value x;\n\
                     #X obj 0 0 value x;\n#X obj 0 0 print rd;\n#X obj 0 0 osc~ 220;\n#X obj 0 0 *~;\n\
                     #X obj 0 0 dac~;\n#X obj 0 0 r pin;\n\
                     #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
                     #X connect 4 0 5 0;\n#X connect 4 0 7 1;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";

#[test]
fn a_loadbang_value_chain_builds_on_the_static_schedule() {
    for m in PD_MODES {
        let pl = plan(&pt(CHAIN, m));
        assert!(pl.queue.is_none(), "{:?}: the static schedule's plan", m);
        assert!(pl.timed.is_none(), "{:?}", m);
        assert_eq!(prints(&pl), vec!["rd: 0.5"], "{:?}", m);
    }
}

#[test]
fn the_builds_before_the_lifted_one_and_hvcc_mode_keep_the_value_refusal() {
    for m in PD_MODES {
        let e = refused(ControlPlan::build_mode_lift(&pt(CHAIN, m), false, false));
        assert!(
            e.contains(&format!("`value` (node 3): {}", NOT_MODELLED)),
            "{:?}: {}",
            m,
            e
        );
        assert!(
            ControlPlan::build_mode_lift(&pt(CHAIN, m), false, true).is_ok(),
            "{:?}",
            m
        );
    }
    let e = refused(ControlPlan::build(&pt(CHAIN, CompatMode::Hvcc)));
    assert!(e.contains("`value` (node 3)"), "{}", e);
}

#[test]
fn a_metro_into_the_chain_keeps_the_run_time_queue() {
    // The loadbang drives a `metro` that bangs the reader: a run-time input reaches the chain.
    let body = CHAIN.replace(
        "#X connect 1 0 4 0;\n",
        "#X connect 1 0 10 0;\n#X connect 10 0 4 0;\n",
    ) + "#X obj 0 0 metro 100;\n";
    for m in PD_MODES {
        let pl = plan(&pt(&body, m));
        assert!(pl.queue.is_some(), "{:?}: the run-time queue's plan", m);
    }
}

#[test]
fn a_float_sent_to_the_name_is_stored_in_pds_bind_order() {
    // `[r x]` created before the first `value x` box, `[r x]` created after it: Pd calls the newest binding first, so
    // `late` reads the old value, the `vcommon` stores 440, then `early` reads it.
    let body = "#X obj 0 0 r x;\n#X obj 0 0 t b;\n#X obj 0 0 value x;\n#X obj 0 0 print early;\n\
                #X obj 0 0 value x;\n#X obj 0 0 r x;\n#X obj 0 0 t b;\n#X obj 0 0 value x;\n\
                #X obj 0 0 print late;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 440;\n\
                #X obj 0 0 s x;\n#X obj 0 0 value x;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 6 0;\n\
                #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 9 0 10 0;\n#X connect 10 1 11 0;\n\
                #X connect 11 0 12 0;\n#X connect 10 0 13 0;\n#X connect 13 0 14 0;\n#X connect 14 0 15 0;\n";
    for m in PD_MODES {
        // With no receive exposed to the host (the driver's default) only the patch sends to `x`.
        let pl = with_host_receives(Some(Vec::new()), || plan(&pt(body, m)));
        assert!(pl.queue.is_none(), "{:?}", m);
        assert_eq!(prints(&pl), vec!["late: 0", "early: 440"], "{:?}", m);
        // The library's default exposes every receive: the host may send to `x` at run time.
        assert!(plan(&pt(body, m)).queue.is_some(), "{:?}", m);
    }
}

#[test]
fn a_list_stores_its_first_float_and_an_empty_list_outputs() {
    // `list 3 4` stores 3 (`obj_list`: a named box has no further inlet); `list` alone is a bang (`pd_defaultlist`).
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 list 3 4;\n#X obj 0 0 v y;\n\
                #X msg 0 0 list;\n#X obj 0 0 print p;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
                #X connect 4 0 3 0;\n#X connect 3 0 5 0;\n#X connect 3 0 6 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        let pl = plan(&pt(body, m));
        assert!(pl.queue.is_none(), "{:?}", m);
        assert_eq!(prints(&pl), vec!["p: 3"], "{:?}", m);
    }
}

#[test]
fn a_control_expr_reads_and_stores_the_name() {
    // `x = $f1 + 1` (the last expression, evaluated first) stores 111; then `x * 2` reads it.
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 110;\n#X obj 0 0 expr x * 2 \\; x = $f1 + 1;\n\
                #X obj 0 0 print x0;\n#X obj 0 0 print x1;\n#X obj 0 0 value x;\n#X obj 0 0 osc~;\n\
                #X obj 0 0 dac~;\n#X obj 0 0 t b f;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 8 0;\n#X connect 8 1 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 2 1 4 0;\n#X connect 8 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        let pl = plan(&pt(body, m));
        assert!(pl.queue.is_none(), "{:?}", m);
        assert_eq!(prints(&pl), vec!["x1: 111", "x0: 222"], "{:?}", m);
    }
}

#[test]
fn a_message_the_schedule_does_not_model_keeps_the_queue_and_its_text() {
    // The rename method into the box: the static schedule refuses it, the queue refuses it with its own text.
    let body = CHAIN.replace("#X msg 0 0 0.5;", "#X msg 0 0 symbol2 foo;");
    for m in PD_MODES {
        let e = refused(ControlPlan::build(&pt(&body, m)));
        assert!(e.contains(PD_VALUE_SYMBOL_REFUSAL), "{:?}: {}", m, e);
    }
    // A symbol, which the class has no method for, is Pd's post; the value stays 0.
    let body = CHAIN.replace("#X msg 0 0 0.5;", "#X msg 0 0 symbol foo;");
    for m in PD_MODES {
        let words = ["value:", "no", "method", "for", "'symbol'"];
        let words = words.map(|w| format!("{:?}", MAtom::Sym(w.to_string())));
        let want = [format!("error: {}", words.join(" ")), "rd: 0".to_string()];
        assert_eq!(prints(&plan(&pt(&body, m))), want, "{m:?}");
    }
}
