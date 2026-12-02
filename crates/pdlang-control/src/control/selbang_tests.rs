//! A bang into `sel` / `select` in libpd / pdlang mode is Pd's: the post `select: no method for 'bang'` (an `error`
//! print) and no output, on the static loadbang schedule, at a scheduled `del` dispatch and on the run-time queue
//! (a multi-case box and the one-case box with its right inlet connected). hvcc mode keeps hvcc's `__switchcase`
//! rule (the bang leaves the reject outlet). The renders against libpd: `tests/cases/selbang.mk`.
use super::super::symvals::PD_SEL_BANG_POST;
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn plan(body: &str, mode: CompatMode) -> ControlPlan {
    let p = pt(body, mode);
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged")
}

/// Each print of `ops` as `label: atoms`.
fn prints(ops: &[CtlOp]) -> Vec<String> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Sym(s) => s.clone(),
                        other => format!("{:?}", other),
                    })
                    .collect();
                Some(format!("{}: {}", label, v.join(" ")))
            }
            _ => None,
        })
        .collect()
}

/// The queue plan's prints as `label: atoms` over `ms` milliseconds at 48 kHz, without times.
fn qprints(q: &QueuePlan, ms: u64) -> Vec<String> {
    q.run(48000.0, 48 * ms)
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

fn post() -> String {
    format!("error: {}", PD_SEL_BANG_POST.join(" "))
}

/// `loadbang -> <sel>`, its first outlet to `[print hit]`, its last to `[print miss]`, a constant tone to `dac~`.
fn static_body(sel: &str, last: usize) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 print hit;\n#X obj 0 0 print miss;\n\
         #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 {} 3 0;\n#X connect 4 0 5 0;\n",
        sel, last
    )
}

#[test]
fn a_loadbang_into_sel_posts_pds_error_and_sends_nothing() {
    for (sel, last) in [
        ("sel 3", 1),
        ("sel foo", 1),
        ("sel 1 2", 2),
        ("select 3 4 5", 3),
    ] {
        for m in PD_MODES {
            let p = plan(&static_body(sel, last), m);
            assert!(p.queue.is_none(), "{:?} {}: the static schedule", m, sel);
            assert_eq!(prints(&p.root_ops), vec![post()], "{:?} {}", m, sel);
        }
    }
}

#[test]
fn hvcc_mode_sends_the_bang_out_of_the_reject_outlet() {
    let p = plan(&static_body("sel 3", 1), CompatMode::Hvcc);
    assert_eq!(prints(&p.root_ops), vec!["miss: bang".to_string()]);
}

#[test]
fn a_float_and_a_symbol_into_the_same_sel_keep_their_paths() {
    // `[3(`, `[4(` and `[symbol foo(` into `sel 3`, then a bang: hit, reject, reject, the post.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 3;\n#X msg 0 0 4;\n\
                #X msg 0 0 symbol foo;\n#X obj 0 0 sel 3;\n#X obj 0 0 print hit;\n#X obj 0 0 print miss;\n\
                #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 3 2 0;\n\
                #X connect 1 2 3 0;\n#X connect 1 1 4 0;\n#X connect 1 0 5 0;\n#X connect 2 0 5 0;\n\
                #X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n\
                #X connect 8 0 9 0;\n";
    for m in PD_MODES {
        let p = plan(body, m);
        assert_eq!(
            prints(&p.root_ops),
            vec![
                "hit: bang".to_string(),
                "miss: 4".to_string(),
                "miss: symbol foo".to_string(),
                post()
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_del_bang_into_sel_posts_at_the_dispatch() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X obj 0 0 sel 3;\n#X obj 0 0 print hit;\n\
                #X obj 0 0 print miss;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 5 0 6 0;\n";
    // The static schedule refuses a post at a dispatch's time; the timed path takes the patch (the post is an event
    // at 10 ms there, as a `print`'s).
    for m in PD_MODES {
        let p = plan(body, m);
        let t = p.timed.as_ref().expect("the timed path");
        let all: Vec<(u32, String)> = t
            .trace_at(48000.0, 48 * 20)
            .into_iter()
            .map(|(ts, label, atoms)| {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        TVal::S(s) => s.clone(),
                        other => format!("{:?}", other),
                    })
                    .collect();
                (ts, format!("{}: {}", label, v.join(" ")))
            })
            .collect();
        assert_eq!(all, vec![(480, post())], "{:?}: the timed path", m);
    }
}

#[test]
fn a_metro_bang_into_sel_posts_on_the_queue() {
    // A two-case `sel` and a one-case `sel` whose right inlet `[5(` sets (Pd's `floatinlet_new`).
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 sel 1 2;\n#X obj 0 0 print m1;\n\
                #X obj 0 0 t b b;\n#X msg 0 0 5;\n#X obj 0 0 sel 3;\n#X obj 0 0 print m2;\n\
                #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 2 3 0;\n#X connect 1 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 1;\n\
                #X connect 4 0 6 0;\n#X connect 6 1 7 0;\n#X connect 8 0 9 0;\n";
    for m in PD_MODES {
        let p = plan(body, m);
        let q = p.queue.as_ref().expect("the run-time queue");
        assert_eq!(qprints(q, 15), vec![post(); 4], "{:?}", m);
    }
}

#[test]
fn the_generic_post_of_select_is_the_sel_post() {
    assert_eq!(
        super::super::symvals::pd_bang_post_words("select"),
        PD_SEL_BANG_POST.to_vec()
    );
}

/// `moses 5`: `[3(`, `[7(`, then a bang (from the trigger's left outlet).
const MOSES: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 3;\n#X msg 0 0 7;\n\
     #X obj 0 0 moses 5;\n#X obj 0 0 print lo;\n#X obj 0 0 print hi;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 4 0;\n\
     #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n#X connect 7 0 8 0;\n";

#[test]
fn a_bang_into_moses_posts_pds_error_and_sends_nothing() {
    let moses = "error: moses: no method for 'bang'".to_string();
    for m in PD_MODES {
        let p = plan(MOSES, m);
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        assert_eq!(
            prints(&p.root_ops),
            vec!["lo: 3".to_string(), "hi: 7".to_string(), moses.clone()],
            "{:?}",
            m
        );
        // A metro's bang on the queue.
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 moses 5;\n#X obj 0 0 print lo;\n\
                    #X obj 0 0 print hi;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 5 0 6 0;\n";
        let q = plan(body, m).queue.expect("the run-time queue");
        assert_eq!(qprints(&q, 15), vec![moses.clone(); 2], "{:?}", m);
    }
    // hvcc mode: moses.pd's `__if` passes the bang on (its left outlet at k 0, a bang being not >= 5).
    let p = plan(MOSES, CompatMode::Hvcc);
    assert_eq!(prints(&p.root_ops).len(), 3);
    assert!(!prints(&p.root_ops).contains(&moses));
}
