//! A message box's `$k` past the atoms of its incoming message (msg.rs `substitute`, sim.rs `pd_range_posts`, qsim.rs
//! `pd_dollar_posts`): in libpd and pdlang mode Pd's `binbuf_eval` (src/m_binbuf.c, case `A_DOLLAR`) posts
//! `error: $k: argument number out of range` for each such atom, in the message's order, uses 0 for it and sends
//! the message; hvcc mode refuses it, as hvcc stops its run there. The suite's rows: `tests/cases/msgrange.mk`.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// hvcc mode's refusal of box `node` reading `$k` past a `len`-atom message (the driver names the box `object`).
fn hvcc_refusal(node: usize, k: usize, len: usize) -> String {
    format!("`msg` (node {node}): `${k}` beyond the incoming {len}-atom message (hvcc stops its run there)")
}

fn parsed(body: &str, compat: CompatMode) -> crate::pdparse::Patch {
    let mut p = parse_patch(&format!("#N canvas 0 0 450 300 10;\n{body}")).expect("parses");
    p.compat = compat;
    p
}

fn plan(body: &str, compat: CompatMode) -> ControlPlan {
    ControlPlan::build(&parsed(body, compat))
        .expect("lowers")
        .expect("engaged")
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{f}"),
        MAtom::Sym(s) => s.clone(),
        MAtom::Bang => "bang".to_string(),
        other => format!("{other:?}"),
    }
}

fn tval_text(a: &TVal) -> String {
    match a {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{f}"),
        TVal::S(s) => s.clone(),
    }
}

/// The prints of a static plan's loadbang instant and of each dispatch, in order: `label: atoms`.
fn static_prints(pl: &ControlPlan) -> Vec<String> {
    assert!(pl.queue.is_none() && pl.timed.is_none(), "a static plan");
    let mut ops = pl.root_ops.clone();
    for d in &pl.dispatches {
        ops.extend(d.ops.iter().cloned());
    }
    ops.iter()
        .filter_map(|op| match op {
            CtlOp::Print { label, atoms } => Some(format!(
                "{label}: {}",
                atoms.iter().map(atom_text).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// A body of `boxes` (one `#X ...;` record each, object 0 a `loadbang`) with an `osc~` into a `dac~` after them.
fn with_tone(boxes: &[&str], wires: &[(usize, usize, usize, usize)]) -> String {
    let n = boxes.len();
    let mut s: String = boxes.iter().map(|b| format!("{b}\n")).collect();
    s.push_str("#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n");
    for (a, o, b, i) in wires {
        s.push_str(&format!("#X connect {a} {o} {b} {i};\n"));
    }
    s.push_str(&format!("#X connect {n} 0 {} 0;\n", n + 1));
    s
}

fn post(k: usize) -> String {
    format!("error: ${k}: argument number out of range")
}

/// `loadbang` -> `[1(` -> `[$2(` -> `[print a]`.
fn load_one() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 1;",
            "#X msg 0 0 \\$2;",
            "#X obj 0 0 print a;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
    )
}

#[test]
fn at_load_the_post_comes_before_the_message_with_zero() {
    for m in PD_MODES {
        assert_eq!(
            static_prints(&plan(&load_one(), m)),
            [post(2), "a: 0".to_string()],
            "{m:?}"
        );
    }
}

#[test]
fn two_atoms_past_the_message_post_in_the_messages_order() {
    let body = with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 1;",
            "#X msg 0 0 foo \\$1 \\$3 \\$2;",
            "#X obj 0 0 print c;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
    );
    for m in PD_MODES {
        assert_eq!(
            static_prints(&plan(&body, m)),
            [post(3), post(2), "c: foo 1 0 0".to_string()],
            "{m:?}"
        );
    }
}

#[test]
fn a_comma_box_posts_for_each_part_before_it_sends() {
    let body = with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 5;",
            "#X msg 0 0 \\$1 \\, \\$2 7;",
            "#X obj 0 0 print b;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
    );
    for m in PD_MODES {
        assert_eq!(
            static_prints(&plan(&body, m)),
            ["b: 5".to_string(), post(2), "b: 0 7".to_string()],
            "{m:?}"
        );
    }
}

/// `loadbang` -> `[del 100]` -> `[1(` -> `[$2 9(` -> `[print d]`.
fn del_one() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X obj 0 0 del 100;",
            "#X msg 0 0 1;",
            "#X msg 0 0 \\$2 9;",
            "#X obj 0 0 print d;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
    )
}

#[test]
fn a_del_timed_message_posts_in_its_dispatch_and_on_the_timed_path() {
    for m in PD_MODES {
        let p = insert_binop_vars(&parsed(&del_one(), m));
        // The lifted static build folds the dispatch: the post, then the message, both of the del's dispatch.
        let pl = ControlPlan::build_mode_lift(&p, false, true)
            .expect("lowers")
            .expect("engaged");
        assert!(
            pl.root_ops
                .iter()
                .all(|op| !matches!(op, CtlOp::Print { .. })),
            "{m:?}"
        );
        assert_eq!(static_prints(&pl), [post(2), "d: 0 9".to_string()], "{m:?}");
        // The build without the lifted classes refuses the post from a scheduled dispatch, by name.
        let e = ControlPlan::build_mode_lift(&p, false, false).unwrap_err();
        assert!(
            e.contains(
                "`$2` beyond the incoming 1-atom message, from a scheduled del bang, which vanilla Pd answers \
                 with \"$2: argument number out of range\", is not modelled by the static schedule"
            ),
            "{m:?}: {e}"
        );
        // The timed path: both at 100 ms.
        let t = ControlPlan::build_mode_lift(&p, true, false)
            .expect("lowers")
            .expect("engaged");
        let tr: Vec<(u32, String, String)> = t
            .timed
            .as_ref()
            .expect("a timed plan")
            .trace_at(48000.0, 48000)
            .into_iter()
            .map(|(ts, l, v)| (ts, l, v.iter().map(tval_text).collect::<Vec<_>>().join(" ")))
            .collect();
        assert_eq!(
            tr,
            [
                (
                    4800,
                    "error".to_string(),
                    "$2: argument number out of range".to_string()
                ),
                (4800, "d".to_string(), "0 9".to_string()),
            ],
            "{m:?}"
        );
    }
}

/// `loadbang` -> `[metro 300]`; each bang into `[1(` -> `[$1 $2(` -> `[print e]`, and into `[$1(` -> `[print f]`.
fn queue_metro() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X obj 0 0 metro 300;",
            "#X msg 0 0 1;",
            "#X msg 0 0 \\$1 \\$2;",
            "#X obj 0 0 print e;",
            "#X msg 0 0 \\$1;",
            "#X obj 0 0 print f;",
        ],
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (2, 0, 3, 0),
            (3, 0, 4, 0),
            (1, 0, 5, 0),
            (5, 0, 6, 0),
        ],
    )
}

#[test]
fn on_the_queue_each_bang_posts_before_its_message() {
    for m in PD_MODES {
        let q = plan(&queue_metro(), m).queue.expect("a queue plan");
        let tr: Vec<String> = q
            .run(48000.0, 48 * 400)
            .into_iter()
            .map(|(t, l, v)| {
                format!(
                    "{t} {l}: {}",
                    v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
                )
            })
            .collect();
        let tick = |t: u32| {
            vec![
                format!("{t} {}", post(2)),
                format!("{t} e: 1 0"),
                format!("{t} {}", post(1)),
                format!("{t} f: 0"),
            ]
        };
        let want: Vec<String> = [0, 14400].into_iter().flat_map(tick).collect();
        assert_eq!(tr, want, "{m:?}");
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = ControlPlan::build(&parsed(&load_one(), CompatMode::Hvcc)).unwrap_err();
    assert!(e.contains(&hvcc_refusal(2, 2, 1)), "{e}");
    // The public build reports the static route's `metro` refusal; the queue's own is the box's.
    let e = match build_queue(&parsed(&queue_metro(), CompatMode::Hvcc)) {
        Err(e) => e,
        Ok(_) => panic!("expected the queue's refusal"),
    };
    assert!(e.contains(&hvcc_refusal(3, 2, 1)), "{e}");
}
