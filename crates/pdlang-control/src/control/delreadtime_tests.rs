//! A control message into `delread~`'s delay-time inlet in libpd / pdlang mode (Pd 0.56-5 d_delay.c
//! `sigdelread_float`): every route (a loadbang message, a host receive, a `metro` chain) goes to the run-time queue,
//! which keeps the reader's delay and a pending flag in two cells (`QueuePlan::delr_cells`); the signal side re-seeks
//! the reader at the next tick start (lower/delay.rs `pd_delread_apply`). hvcc mode takes every route and every
//! message into the same two cells, re-seeked at the message's own sample (lower/delay.rs `hv_delread_apply`). The
//! renders against libpd: the p297 / p298 rows of `tests/cases/vanobj.mk`; against hvcc: `tests/cases/hvdelt.mk`.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f64 = 48000.0;

fn patch(pd: &str, compat: CompatMode) -> Patch {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    p
}

fn queue(pd: &str, compat: CompatMode) -> QueuePlan {
    ControlPlan::build(&patch(pd, compat))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// `phasor~ 50` into `delwrite~ d 100`, `delread~ d<rd>` (node 2) to `dac~` (node 3), then `ctl` (boxes from node 4,
/// its `#X connect` lines numbered from there).
fn line_with(rd: &str, ctl: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 0 0 phasor~ 50;\n#X obj 0 0 delwrite~ d 100;\n#X obj 0 0 delread~ d{rd};\n\
         #X obj 0 0 dac~;\n{ctl}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    )
}

/// A loadbang (node 4) into a message box `msg` (node 5) into the reader.
fn lb_msg(rd: &str, msg: &str) -> String {
    line_with(
        rd,
        &format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 {msg};\n#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n"
        ),
    )
}

/// `[r tm]` (node 4) into the reader.
fn host_rx() -> String {
    line_with(" 10", "#X obj 0 0 r tm;\n#X connect 4 0 2 0;\n")
}

/// loadbang -> metro 100 -> [f] x [+ 1] x [mod 4] counter -> [* 10] (node 9) -> the reader.
fn metro_chain() -> String {
    line_with(
        "",
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n\
         #X obj 0 0 * 10;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 8 0 6 1;\n#X connect 6 0 9 0;\n#X connect 9 0 2 0;\n",
    )
}

/// The reader's two cells: (delay, flag) cell indices.
fn delr(q: &QueuePlan) -> (u32, u32) {
    assert_eq!(q.delr_cells.len(), 1, "one queue-driven delread~");
    assert_eq!(q.delr_cells[0].0, NodeId::new(2), "the reader is node 2");
    let c = q.delr_cells[0].1;
    (c.get(), c.get() + 1)
}

/// Every route takes the queue in both pd modes, the reader a target with its two cells, 0 at init.
#[test]
fn every_route_goes_to_the_queue_in_the_pd_modes() {
    for mode in PD_MODES {
        for (what, text) in [
            ("loadbang", lb_msg("", "12.5")),
            ("host", host_rx()),
            ("metro", metro_chain()),
        ] {
            let p = patch(&text, mode);
            assert!(
                q_delread_target(&p, p.node(NodeId::new(2)).unwrap()),
                "{what} {mode:?}"
            );
            let q = queue(&text, mode);
            let (c, f) = delr(&q);
            assert_eq!(
                (q.cells[c as usize], q.cells[f as usize]),
                (0.0, 0.0),
                "{what} {mode:?}"
            );
            assert!(q.tabo_cells.is_empty() && q.tabw_cells.is_empty(), "{what}");
        }
    }
}

/// A loadbang float stores the delay and sets the flag at the first tick; a list's first float, `float 40` and
/// `list 7 9` are that float (m_obj.c `obj_list`: delread~ has no other inlet).
#[test]
fn a_float_stores_the_delay_and_the_pending_flag() {
    for mode in PD_MODES {
        for (msg, want) in [
            ("12.5", 12.5f32),
            ("20 7", 20.0),
            ("float 40", 40.0),
            ("list 7 9", 7.0),
            ("-5", -5.0),
        ] {
            let q = queue(&lb_msg(" 3", msg), mode);
            let (c, f) = delr(&q);
            let (ms, _) = q.run_cell(SR, 64, CellId::new(c));
            let (fl, _) = q.run_cell(SR, 64, CellId::new(f));
            assert_eq!(ms[0], want, "{msg} {mode:?}");
            assert_eq!(fl[0], 1.0, "{msg} {mode:?}");
        }
    }
}

/// The metro chain stores 0, 10, 20, 30 ms at 0, 100, 200, 300 ms (4800 samples apart at 48 kHz).
#[test]
fn the_metro_route_stores_each_delay_at_its_tick() {
    for mode in PD_MODES {
        let q = queue(&metro_chain(), mode);
        let (c, _) = delr(&q);
        let (ms, _) = q.run_cell(SR, 4 * 4800 + 64, CellId::new(c));
        for (k, want) in [0.0f32, 10.0, 20.0, 30.0].iter().enumerate() {
            assert_eq!(ms[k * 4800 + 63], *want, "tick {k} {mode:?}");
        }
        assert_eq!(ms[4800 - 1], 0.0, "{mode:?}");
    }
}

/// A host float into `[r tm]` stores the delay; a host bang changes nothing (Pd posts "no method for 'bang'").
#[test]
fn a_host_float_stores_the_delay_and_a_bang_changes_nothing() {
    for mode in PD_MODES {
        let q = queue(&host_rx(), mode);
        let (c, f) = delr(&q);
        let h = hv_hash_str("tm");
        let ev: Vec<HostEvent> = vec![
            Err(512),
            Ok((h, 0.0, vec![])),
            Err(512),
            Ok((h, 0.0, vec![25.0])),
            Err(512),
        ];
        let (ms, _) = q.run_host_cell(SR, &ev, CellId::new(c));
        let (fl, _) = q.run_host_cell(SR, &ev, CellId::new(f));
        assert_eq!((ms[1023], fl[1023]), (0.0, 0.0), "the bang, {mode:?}");
        assert_eq!((ms[1024], fl[1024]), (25.0, 1.0), "the float, {mode:?}");
        assert_eq!(ms[1535], 25.0, "{mode:?}");
        // The bang is Pd's post, the queue's only print.
        let (pr, _) = q.run_host(SR, &ev);
        let pr: Vec<(u32, String, usize)> =
            pr.into_iter().map(|(t, l, a)| (t, l, a.len())).collect();
        assert_eq!(pr, vec![(512, "error".to_string(), 5)], "{mode:?}");
    }
}

/// A message box whose constant message is no float makes the reader no queue target: the static schedule's
/// signal-only text stays (the corpus probes f82_rd14's `symbol x`, f82_rd13's `bang`, which Pd answers with "no
/// method for 'bang'"). A symbol that reaches the reader at run time (through `[t a]`) is refused by the queue,
/// naming Pd's float method.
#[test]
fn a_symbol_message_is_refused() {
    for mode in PD_MODES {
        for msg in ["foo", "symbol foo", "set d", "list foo", "bang", "float"] {
            let p = patch(&lb_msg("", msg), mode);
            assert!(
                !q_delread_target(&p, p.node(NodeId::new(2)).unwrap()),
                "{msg}"
            );
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text().contains("message edge from `msg` (node 5) into the signal-only object `delread~` (node 2) inlet 0"),
                "{msg} {mode:?}: {e}"
            );
        }
        let rt = line_with(
            "",
            "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 t a;\n#X connect 4 0 5 0;\n\
             #X connect 5 0 6 0;\n#X connect 6 0 2 0;\n",
        );
        let e = ControlPlan::build(&patch(&rt, mode)).unwrap_err();
        assert!(e.text().contains(PD_DELREAD_MSG_REFUSAL), "{mode:?}: {e}");
    }
}

/// hvcc mode (libs/pd/delread~.pd): every route takes the queue too, the reader a target whose ms cell starts at its
/// creation argument (`[* $2]`); a message with a float first atom stores it, and every message, a symbol or a bang
/// included (its `[t b a]` bangs the re-seek, which takes the stored ms), sets the flag. The queue census of the
/// metro chain has no `delread~` row.
#[test]
fn hvcc_mode_takes_every_message() {
    let m = CompatMode::Hvcc;
    for (what, text) in [
        ("loadbang", lb_msg(" 10", "12.5")),
        ("host", host_rx()),
        ("metro", metro_chain()),
    ] {
        let p = patch(&text, m);
        assert!(
            q_delread_target(&p, p.node(NodeId::new(2)).unwrap()),
            "{what}"
        );
        let q = queue(&text, m);
        let (c, f) = delr(&q);
        let ms0 = if what == "metro" { 0.0 } else { 10.0 };
        assert_eq!(
            (q.cells[c as usize], q.cells[f as usize]),
            (ms0, 0.0),
            "{what}"
        );
    }
    for (msg, want) in [
        ("12.5", 12.5f32),
        ("20 7", 20.0),
        ("-5", -5.0),
        ("bang", 3.0),
        ("foo", 3.0),
        ("float 40", 3.0),
    ] {
        let p = patch(&lb_msg(" 3", msg), m);
        assert!(
            q_delread_target(&p, p.node(NodeId::new(2)).unwrap()),
            "{msg}"
        );
        let q = queue(&lb_msg(" 3", msg), m);
        let (c, f) = delr(&q);
        let (ms, _) = q.run_cell(SR, 64, CellId::new(c));
        let (fl, _) = q.run_cell(SR, 64, CellId::new(f));
        assert_eq!((ms[0], fl[0]), (want, 1.0), "{msg}");
    }
    let rows = queue_census(&patch(&metro_chain(), m));
    assert!(!rows.iter().any(|r| r.contains("delread~")), "{rows:?}");
}

/// In the pd modes the queue census of the metro chain has no `delread~` row.
#[test]
fn the_pd_mode_census_has_no_delread_row() {
    for mode in PD_MODES {
        let rows = queue_census(&patch(&metro_chain(), mode));
        assert!(
            !rows.iter().any(|r| r.contains("delread~")),
            "{mode:?}: {rows:?}"
        );
        assert_eq!(
            rows.last().map(String::as_str),
            Some("queue: OK after the removals above")
        );
    }
}

/// An `env~` (node 10, its print node 11) beside the queue-driven reader is lowered with it in the pd modes (the
/// corpus patch sprayloops), and so it is beside a message-driven `tabwrite~` too (node 12, the metro into it).
#[test]
fn an_env_beside_the_reader_is_lowered() {
    let env =
        "#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 2 0 10 0;\n#X connect 10 0 11 0;\n";
    let with_env =
        metro_chain().replace("#X connect 0 0 1 0;", &format!("{env}#X connect 0 0 1 0;"));
    for mode in PD_MODES {
        let q = queue(&with_env, mode);
        delr(&q);
        assert_eq!(q.envs.len(), 1, "{mode:?}");
        let tabw = with_env.replace(
            "#X connect 0 0 1 0;",
            "#X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 64;\n#X connect 5 0 12 0;\n#X connect 0 0 1 0;",
        );
        let q = queue(&tabw, mode);
        delr(&q);
        assert_eq!(q.envs.len(), 1, "{mode:?}");
        assert_eq!(q.envs[0].node, NodeId::new(10), "{mode:?}");
        assert_eq!(
            q.tabw_cells.iter().map(|c| c.0).collect::<Vec<_>>(),
            vec![NodeId::new(12)],
            "{mode:?}"
        );
    }
}
