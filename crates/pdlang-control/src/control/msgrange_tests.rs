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
            e.text().contains(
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

/// `loadbang` -> `[metro 300]`; each bang into `[1(` -> `[$1 $2(` -> `[print e]`.
fn queue_metro() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X obj 0 0 metro 300;",
            "#X msg 0 0 1;",
            "#X msg 0 0 \\$1 \\$2;",
            "#X obj 0 0 print e;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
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
        let tick = |t: u32| vec![format!("{t} {}", post(2)), format!("{t} e: 1 0")];
        let want: Vec<String> = [0, 14400].into_iter().flat_map(tick).collect();
        assert_eq!(tr, want, "{m:?}");
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = ControlPlan::build(&parsed(&load_one(), CompatMode::Hvcc)).unwrap_err();
    assert!(e.text().contains(&hvcc_refusal(2, 2, 1)), "{e}");
    // The public build reports the static route's `metro` refusal; the queue's own is the box's.
    let e = match build_queue(&parsed(&queue_metro(), CompatMode::Hvcc)) {
        Err(e) => e,
        Ok(_) => panic!("expected the queue's refusal"),
    };
    assert!(e.text().contains(&hvcc_refusal(3, 2, 1)), "{e}");
}

// A bang into a message box: Pd's `message_bang` (src/g_text.c) calls `binbuf_eval` with no atoms, so in the pd
// modes each `$k` of the box is past the message (posted, 0); hvcc's bang is a 1-atom message whose `$1` is the
// bang. The suite's rows: `tests/cases/bangmsg.mk`.

/// The queue's trace over `frames` at 48 kHz: `frame label: atoms`.
fn queue_trace(body: &str, m: CompatMode, frames: u64) -> Vec<String> {
    queue_run(plan(body, m), frames)
}

fn queue_run(pl: ControlPlan, frames: u64) -> Vec<String> {
    pl.queue
        .expect("a queue plan")
        .run(48000.0, frames)
        .into_iter()
        .map(|(t, l, v)| {
            format!(
                "{t} {l}: {}",
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

/// `loadbang` -> `[$1 5(` -> `[print a]`.
fn bang_load() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 \\$1 5;",
            "#X obj 0 0 print a;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0)],
    )
}

#[test]
fn a_bang_at_load_hands_the_box_no_atoms() {
    for m in PD_MODES {
        assert_eq!(
            static_prints(&plan(&bang_load(), m)),
            [post(1), "a: 0 5".to_string()],
            "{m:?}"
        );
    }
    // hvcc mode: the bang is the message's one atom.
    assert_eq!(
        static_prints(&plan(&bang_load(), CompatMode::Hvcc)),
        ["a: bang 5".to_string()]
    );
}

/// `loadbang` -> `[del 100]` -> `[$1(` -> `[print b]`.
fn bang_del() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X obj 0 0 del 100;",
            "#X msg 0 0 \\$1;",
            "#X obj 0 0 print b;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
    )
}

#[test]
fn a_del_bang_hands_the_box_no_atoms_on_the_lifted_and_timed_paths() {
    for m in PD_MODES {
        let p = insert_binop_vars(&parsed(&bang_del(), m));
        let pl = ControlPlan::build_mode_lift(&p, false, true)
            .expect("lowers")
            .expect("engaged");
        assert_eq!(static_prints(&pl), [post(1), "b: 0".to_string()], "{m:?}");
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
                    "$1: argument number out of range".to_string()
                ),
                (4800, "b".to_string(), "0".to_string()),
            ],
            "{m:?}"
        );
    }
}

/// `loadbang` -> `[metro 300]`; each bang into `[foo $1 $2(` -> `[print c]`.
fn bang_metro() -> String {
    with_tone(
        &[
            "#X obj 0 0 loadbang;",
            "#X obj 0 0 metro 300;",
            "#X msg 0 0 foo \\$1 \\$2;",
            "#X obj 0 0 print c;",
        ],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
    )
}

#[test]
fn on_the_queue_a_bang_hands_the_box_no_atoms() {
    for m in PD_MODES {
        let tick = |t: u32| {
            vec![
                format!("{t} {}", post(1)),
                format!("{t} {}", post(2)),
                format!("{t} c: foo 0 0"),
            ]
        };
        let want: Vec<String> = [0, 14400].into_iter().flat_map(tick).collect();
        assert_eq!(queue_trace(&bang_metro(), m, 48 * 400), want, "{m:?}");
    }
    // hvcc mode: `$2` is past the bang's one atom, refused as before.
    let e = match build_queue(&parsed(&bang_metro(), CompatMode::Hvcc)) {
        Err(e) => e,
        Ok(_) => panic!("expected the queue's refusal"),
    };
    assert!(e.text().contains(&hvcc_refusal(2, 2, 1)), "{e}");
}

/// `loadbang` (or a `metro 300` it starts, with `metro`) -> `[; x <msg>(`, `[r x]` -> `[print d]`.
fn bang_semi(msg: &str, metro: bool) -> String {
    let mut boxes = vec!["#X obj 0 0 loadbang;"];
    let mut wires = vec![];
    if metro {
        boxes.push("#X obj 0 0 metro 300;");
        wires.push((0, 0, 1, 0));
    }
    let m = boxes.len();
    let text = format!("#X msg 0 0 {msg};");
    boxes.push(&text);
    boxes.extend(["#X obj 0 0 r x;", "#X obj 0 0 print d;"]);
    wires.push((m - 1, 0, m, 0));
    wires.push((m + 1, 0, m + 2, 0));
    with_tone(&boxes, &wires)
}

#[test]
fn a_bang_into_a_semicolon_box_hands_its_messages_no_atoms() {
    // The driver's desugaring makes each constant `;` target a `[s x]` (desugar.rs `lower_pd_sends`); the box builds
    // on the run-time queue.
    let semi = |msg: &str, metro: bool, m: CompatMode| {
        ControlPlan::build(&desugar_gui(&parsed(&bang_semi(msg, metro), m)))
            .expect("lowers")
            .expect("engaged")
    };
    for m in PD_MODES {
        assert_eq!(
            queue_run(semi("\\; x \\$1 7", false, m), 48 * 400),
            [format!("0 {}", post(1)), "0 d: 0 7".to_string()],
            "{m:?}"
        );
        let tick = |t: u32| {
            vec![
                format!("{t} {}", post(1)),
                format!("{t} d: 0"),
                format!("{t} {}", post(2)),
                format!("{t} d: 0 3"),
            ]
        };
        let want: Vec<String> = [0, 14400].into_iter().flat_map(tick).collect();
        assert_eq!(
            queue_run(semi("\\; x \\$1 \\, \\$2 3", true, m), 48 * 400),
            want,
            "{m:?}"
        );
    }
}

#[test]
fn a_bang_into_a_dollar_target_box_is_refused_by_name() {
    // Pd posts "$1: not enough arguments supplied" and skips the part; the local `$1` is reached first, but the
    // refusal names the target.
    for msg in ["\\; \\$1 5", "\\$1 \\; \\$1 5"] {
        for m in PD_MODES {
            let e = match build_queue(&desugar_gui(&parsed(&bang_semi(msg, true), m))) {
                Err(e) => e,
                Ok(_) => panic!("{m:?} {msg}: expected the queue's refusal"),
            };
            assert!(
                e.text().contains(super::symvals::PD_SEMI_DEST_REFUSAL),
                "{m:?} {msg}: {e}"
            );
        }
    }
}
