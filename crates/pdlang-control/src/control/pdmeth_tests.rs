//! Pd's control methods the pd modes dispatch by Pd's class tables: `line~`'s ramp-time inlet (`d_ctl.c:164-178`,
//! `:200`) on the static schedule and on the run-time queue, a further inlet's method sent by name into the left
//! inlet (`ft1` into `delay` / `metro` / `line`, `bang2` into `timer`; `x_time.c`), and `makenote`'s `stop` /
//! `clear` (`x_midi.c:910-933`). The suite's rows: `tests/cases/ctlmeth.mk`.

use super::super::*;
use crate::pdparse::{parse_patch, CompatMode};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn plan(body: &str, compat: CompatMode) -> ControlPlan {
    let mut p = parse_patch(&format!("#N canvas 0 0 450 300 10;\n{body}")).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p).expect("lowers").expect("engaged")
}

/// The ops of the loadbang instant and of each dispatch, in dispatch order.
fn static_ops(pl: &ControlPlan) -> Vec<CtlOp> {
    assert!(pl.queue.is_none() && pl.timed.is_none(), "a static plan");
    let mut v = pl.root_ops.clone();
    for d in &pl.dispatches {
        v.extend(d.ops.iter().cloned());
    }
    v
}

/// The timed plan's prints over one second at 48 kHz: (sample, label, atoms).
fn timed_prints(pl: &ControlPlan) -> Vec<(u32, String, String)> {
    let t = pl.timed.as_ref().expect("a timed plan");
    t.trace_at(48000.0, 48000)
        .into_iter()
        .map(|(ts, l, v)| {
            let a: Vec<String> = v
                .iter()
                .map(|a| match a {
                    TVal::Bang => "bang".to_string(),
                    TVal::F(f) => format!("{f}"),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            (ts, l, a.join(" "))
        })
        .collect()
}

fn row(ts: u32, l: &str, a: &str) -> (u32, String, String) {
    (ts, l.to_string(), a.to_string())
}

/// `loadbang` -> `[t b b]`: `[50(` into `line~`'s right inlet, then `[1(` into its left; a `[delay 100]` sends `[0.25(`.
const LINE_STATIC: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 50;\n#X msg 0 0 1;\n\
     #X obj 0 0 delay 100;\n#X msg 0 0 0.25;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 6 1;\n\
     #X connect 3 0 6 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";

#[test]
fn line_tilde_ramp_time_inlet_on_the_static_schedule() {
    for mode in MODES {
        let ops = static_ops(&plan(LINE_STATIC, mode));
        let lines: Vec<&CtlOp> = ops
            .iter()
            .filter(|o| {
                matches!(
                    o,
                    CtlOp::LineRamp { .. } | CtlOp::LineJump { .. } | CtlOp::LineStop { .. }
                )
            })
            .collect();
        // The ramp time is used by the next float only: a 50 ms ramp to 1, then a jump to 0.25.
        assert_eq!(
            lines,
            [
                &CtlOp::LineRamp {
                    node: NodeId::new(6),
                    v: 1.0,
                    ms: 50.0
                },
                &CtlOp::LineJump {
                    node: NodeId::new(6),
                    v: 0.25
                }
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn line_tilde_list_and_stop_keep_pds_inlet_value() {
    // `[1 0(` sets the inlet value to 0 (a jump), `stop` leaves a stored 30 for the next float.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 1 0;\n#X msg 0 0 30;\n#X msg 0 0 stop;\n\
                #X msg 0 0 0.5;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 3 2 0;\n\
                #X connect 1 2 3 0;\n#X connect 1 1 4 0;\n#X connect 1 0 5 0;\n#X connect 2 0 6 0;\n\
                #X connect 3 0 6 1;\n#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in MODES {
        let ops = static_ops(&plan(body, mode));
        assert_eq!(
            ops,
            [
                CtlOp::LineJump {
                    node: NodeId::new(6),
                    v: 1.0
                },
                CtlOp::LineStop {
                    node: NodeId::new(6)
                },
                CtlOp::LineRamp {
                    node: NodeId::new(6),
                    v: 0.5,
                    ms: 30.0
                }
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn line_tilde_ramp_time_inlet_is_ignored_in_hvcc_mode() {
    // hvcc's sLine_onMessage ignores the inlet: the 50 is a jump.
    let ops = static_ops(&plan(LINE_STATIC, CompatMode::Hvcc));
    assert!(matches!(
        ops.first(),
        Some(CtlOp::LineJump { v, .. }) if *v == 50.0
    ));
}

#[test]
fn line_tilde_ramp_time_inlet_on_the_queue() {
    // A `metro` drives the line~ on the run-time queue: at 0 ms `[50(` into its right inlet and `[1(` into its
    // left (a ramp: retarget = nticks), at 10 ms `[0.5(` from a delay (a jump: retarget 0).
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1000;\n#X obj 0 0 t b b;\n#X msg 0 0 50;\n#X msg 0 0 1;\n\
                #X obj 0 0 delay 10;\n#X msg 0 0 0.5;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 5 0;\n#X connect 2 1 3 0;\n\
                #X connect 2 0 4 0;\n#X connect 3 0 7 1;\n#X connect 4 0 7 0;\n#X connect 5 0 6 0;\n\
                #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";
    for mode in MODES {
        let q = plan(body, mode).queue.expect("a queue plan");
        let c = q
            .line_cells
            .iter()
            .find(|(n, _)| *n == NodeId::new(7))
            .expect("line~ cells")
            .1;
        let (target, _) = q.run_cell(48000.0, 960, c.offset(3));
        let (retarget, _) = q.run_cell(48000.0, 960, c.offset(6));
        let (inv, _) = q.run_cell(48000.0, 960, c.offset(7));
        assert_eq!((target[10], retarget[10].to_bits()), (1.0, 37), "{mode:?}");
        assert_eq!((target[900], retarget[900].to_bits()), (0.5, 0), "{mode:?}");
        assert!(
            inv.iter().all(|v| *v == 0.0),
            "{mode:?}: reset by the float"
        );
    }
}

#[test]
fn only_a_line_tilde_with_a_right_inlet_edge_takes_the_inlet_cell() {
    // The same patch with and without a `[50(` into the line~'s right inlet: one cell more with it (pd modes),
    // none in hvcc mode.
    let base = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1000;\n#X msg 0 0 1 50;\n#X obj 0 0 line~;\n\
                #X obj 0 0 dac~;\n#X msg 0 0 50;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n";
    let fed = format!("{base}#X connect 1 0 5 0;\n#X connect 5 0 3 1;\n");
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let n = |b: &str| plan(b, mode).queue.expect("a queue plan").cells.len();
        let more = usize::from(mode != CompatMode::Hvcc);
        assert_eq!(n(&fed), n(base) + more, "{mode:?}");
    }
}

#[test]
fn delay_ft1_into_the_left_inlet_on_the_queue() {
    // `[ft1 20(` sets the time (no dispatch); the bang then schedules one 20 ms dispatch, whose `[0.5(` reaches the
    // line~ at 20 ms. The static schedule refuses the symbol message by its own rule; the run-time queue builds it.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 ft1 20;\n#X msg 0 0 bang;\n\
                #X obj 0 0 delay 10;\n#X msg 0 0 0.5;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n\
                #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in MODES {
        let mut p = parse_patch(&format!("#N canvas 0 0 450 300 10;\n{body}")).expect("parses");
        p.compat = mode;
        let e = ControlPlan::build_mode_lift(&insert_binop_vars(&p), false, true).unwrap_err();
        assert!(e.text().contains("symbol atom `ft1`"), "{mode:?}: {e}");
        let q = ControlPlan::build(&p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a queue plan");
        let (target, _) = q.run_cell(48000.0, 1200, CellId::new(q.line_cells[0].1.get() + 3));
        assert_eq!((target[959], target[960]), (0.0, 0.5), "{mode:?}");
    }
}

#[test]
fn delay_ft1_and_timer_bang2_on_the_timed_path() {
    // delay: `[ft1 20(` then a bang (one bang at 20 ms); timer: a bang, then `[bang2(` after 50 ms (50).
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 ft1 20;\n#X msg 0 0 bang;\n\
                #X msg 0 0 bang;\n#X obj 0 0 delay 10;\n#X obj 0 0 print dly;\n#X obj 0 0 timer;\n\
                #X obj 0 0 delay 50;\n#X msg 0 0 bang2;\n#X obj 0 0 print tmr;\n#X obj 0 0 osc~ 440;\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n\
                #X connect 1 0 4 0;\n#X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n\
                #X connect 4 0 7 0;\n#X connect 4 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 7 0;\n\
                #X connect 7 0 10 0;\n#X connect 11 0 12 0;\n";
    for mode in MODES {
        let pr = timed_prints(&plan(body, mode));
        assert_eq!(
            pr,
            [row(960, "dly", "bang"), row(2400, "tmr", "50")],
            "{mode:?}"
        );
    }
}

/// `[metro 10]` fed `[ft1 15(` and then a bang into its left inlet, stopped after 40 ms; `[line]` fed `[ft1 40(`
/// then `[10(`; both print.
const QUEUE_FT1: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 ft1 15;\n#X msg 0 0 bang;\n\
     #X msg 0 0 ft1 40;\n#X msg 0 0 10;\n#X obj 0 0 metro 10;\n#X obj 0 0 print met;\n#X obj 0 0 line;\n\
     #X obj 0 0 print line;\n#X obj 0 0 delay 40;\n#X msg 0 0 stop;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 3 2 0;\n#X connect 1 2 3 0;\n#X connect 1 1 4 0;\n#X connect 1 0 5 0;\n\
     #X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 3 0 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 6 0;\n\
     #X connect 6 0 7 0;\n#X connect 4 0 8 0;\n#X connect 5 0 8 0;\n#X connect 8 0 9 0;\n#X connect 12 0 13 0;\n";

#[test]
fn metro_and_line_ft1_on_the_queue() {
    for mode in MODES {
        let q = plan(QUEUE_FT1, mode).queue.expect("a queue plan");
        let tr = q.run(48000.0, 48 * 60);
        let met: Vec<u32> = tr
            .iter()
            .filter(|(_, l, _)| l == "met")
            .map(|(t, _, _)| *t)
            .collect();
        // a 15 ms period from the bang at 0 (ft1 does not start it): 0, 15, 30 ms
        assert_eq!(met, [0, 720, 1440], "{mode:?}");
        let line: Vec<(u32, String)> = tr
            .iter()
            .filter(|(_, l, _)| l == "line")
            .map(|(t, _, v)| (*t, format!("{v:?}")))
            .collect();
        // a 40 ms ramp from 0 (Pd's 20 ms grain): the first output is the start value, the last 10 at 40 ms
        assert_eq!(line.first().map(|x| x.0), Some(0), "{mode:?} {line:?}");
        assert_eq!(line.len(), 3, "{mode:?} {line:?}");
        assert_eq!(line[2].0, 1920, "{mode:?} {line:?}");
    }
}

#[test]
fn ft1_into_the_left_inlet_in_hvcc_mode_is_unchanged() {
    // hvcc's metro.pd starts on any message into its left inlet: the `ft1 15` starts it with its 10 ms period.
    let q = plan(QUEUE_FT1, CompatMode::Hvcc)
        .queue
        .expect("a queue plan");
    let tr = q.run(48000.0, 48 * 60);
    let met: Vec<u32> = tr
        .iter()
        .filter(|(_, l, _)| l == "met")
        .map(|(t, _, _)| *t)
        .collect();
    assert_ne!(met.get(1), Some(&720), "{met:?}");
}

/// `[makenote 0 500]`: velocity 100, pitches 61 and 62 at load, then `[stop(` (or `[clear(`) after 10 ms.
fn makenote(method: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 100;\n#X msg 0 0 61;\n#X msg 0 0 62;\n\
         #X obj 0 0 delay 10;\n#X msg 0 0 {method};\n#X obj 0 0 makenote 0 500;\n#X obj 0 0 print mkp;\n\
         #X obj 0 0 print mkv;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 0 0 5 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
         #X connect 2 0 7 1;\n#X connect 3 0 7 0;\n#X connect 4 0 7 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 7 1 9 0;\n#X connect 10 0 11 0;\n"
    )
}

#[test]
fn makenote_stop_sends_both_note_offs_newest_first() {
    for mode in MODES {
        let pr = timed_prints(&plan(&makenote("stop"), mode));
        let on = [
            row(0, "mkv", "100"),
            row(0, "mkp", "61"),
            row(0, "mkv", "100"),
            row(0, "mkp", "62"),
        ];
        let off = [
            row(480, "mkv", "0"),
            row(480, "mkp", "62"),
            row(480, "mkv", "0"),
            row(480, "mkp", "61"),
        ];
        assert_eq!(pr, [on, off].concat(), "{mode:?}: none left at 500 ms");
    }
}

#[test]
fn makenote_clear_drops_both_note_offs() {
    for mode in MODES {
        let pr = timed_prints(&plan(&makenote("clear"), mode));
        assert_eq!(pr.len(), 4, "{mode:?}: the two note-ons only: {pr:?}");
        assert!(pr.iter().all(|p| p.0 == 0), "{mode:?}: {pr:?}");
    }
}

/// Pd's `badarg` post for an `ft1` with no float argument into a box of `class`.
fn badarg(class: &str) -> String {
    format!("bad arguments for message 'ft1' to object '{class}'")
}

/// On the run-time queue: `[delay 30]` sent `[ft1(` and `[ft1 foo(` then a bang; a running `[metro 10]` sent
/// `[ft1(` and `[ft1 foo(` after 25 ms, stopped after 45 ms; `[line]` sent `ft1 40`, `ft1`, `ft1 foo`, then `10`.
const QUEUE_FT1_BAD: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b b;\n#X msg 0 0 ft1;\n\
     #X msg 0 0 ft1 foo;\n#X msg 0 0 bang;\n#X obj 0 0 delay 30;\n#X obj 0 0 print dly;\n#X obj 0 0 metro 10;\n\
     #X obj 0 0 print met;\n#X obj 0 0 delay 25;\n#X msg 0 0 ft1 \\, ft1 foo;\n#X obj 0 0 delay 45;\n\
     #X msg 0 0 stop;\n#X msg 0 0 ft1 40 \\, ft1 \\, ft1 foo \\, 10;\n#X obj 0 0 line;\n#X obj 0 0 print line;\n\
     #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 5 2 0;\n#X connect 1 4 3 0;\n\
     #X connect 1 3 4 0;\n#X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
     #X connect 1 2 7 0;\n#X connect 1 2 9 0;\n#X connect 1 2 11 0;\n#X connect 9 0 10 0;\n#X connect 10 0 7 0;\n\
     #X connect 11 0 12 0;\n#X connect 12 0 7 0;\n#X connect 7 0 8 0;\n#X connect 1 0 13 0;\n\
     #X connect 13 0 14 0;\n#X connect 14 0 15 0;\n#X connect 16 0 17 0;\n";

#[test]
fn ft1_without_a_float_posts_and_keeps_the_time_on_the_queue() {
    for mode in MODES {
        let q = plan(QUEUE_FT1_BAD, mode).queue.expect("a queue plan");
        let tr: Vec<(u32, String, String)> = q
            .run(48000.0, 48 * 60)
            .into_iter()
            .map(|(t, l, v)| {
                let a: Vec<String> = v
                    .iter()
                    .map(|a| match a {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(f) => format!("{f}"),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                (t, l, a.join(" "))
            })
            .collect();
        let pick = |l: &str| -> Vec<(u32, String, String)> {
            tr.iter().filter(|r| r.1 == l).cloned().collect()
        };
        assert_eq!(
            pick("error"),
            [
                row(0, "error", &badarg("delay")),
                row(0, "error", &badarg("delay")),
                row(0, "error", &badarg("line")),
                row(0, "error", &badarg("line")),
                row(1200, "error", &badarg("metro")),
                row(1200, "error", &badarg("metro")),
            ],
            "{mode:?}: {tr:?}"
        );
        // the delay keeps its 30 ms, the metro its 10 ms period
        assert_eq!(pick("dly"), [row(1440, "dly", "bang")], "{mode:?}");
        let met: Vec<u32> = pick("met").iter().map(|r| r.0).collect();
        assert_eq!(met, [0, 480, 960, 1440, 1920], "{mode:?}");
        // the line keeps its 40 ms ramp time: the last output, 10, at 40 ms
        let line = pick("line");
        assert_eq!(line.len(), 3, "{mode:?} {line:?}");
        assert_eq!(line[2], row(1920, "line", "10"), "{mode:?}");
    }
}

#[test]
fn ft1_without_a_float_posts_and_keeps_the_time_on_the_timed_path() {
    // `[ft1 20(`, then `[ft1(` (Pd's post, the time stays 20 ms), then a bang: one bang at 20 ms. The static
    // schedule refuses the symbol messages by its own rule.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 ft1 20;\n#X msg 0 0 ft1;\n\
                #X msg 0 0 ft1 foo;\n#X msg 0 0 bang;\n#X obj 0 0 delay 10;\n#X obj 0 0 print dly;\n\
                #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 3 2 0;\n\
                #X connect 1 2 3 0;\n#X connect 1 1 4 0;\n#X connect 1 0 5 0;\n#X connect 2 0 6 0;\n\
                #X connect 3 0 6 0;\n#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
                #X connect 8 0 9 0;\n";
    for mode in MODES {
        let mut p = parse_patch(&format!("#N canvas 0 0 450 300 10;\n{body}")).expect("parses");
        p.compat = mode;
        let e = ControlPlan::build_mode_lift(&insert_binop_vars(&p), false, true).unwrap_err();
        assert!(e.text().contains("symbol atom `ft1`"), "{mode:?}: {e}");
        let pr = timed_prints(&plan(body, mode));
        assert_eq!(
            pr,
            [
                row(0, "error", &badarg("delay")),
                row(0, "error", &badarg("delay")),
                row(960, "dly", "bang"),
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn ft1_without_a_float_names_the_delay_class_for_a_del_box() {
    use super::super::msg::{pd_inlet_method, pd_inlet_method_m, PdInletMethod};
    for class in ["delay", "del", "metro", "line"] {
        assert_eq!(
            pd_inlet_method(class, "ft1", None),
            Some(PdInletMethod::BadArgs)
        );
        assert_eq!(
            pd_inlet_method(class, "ft1", Some(None)),
            Some(PdInletMethod::BadArgs)
        );
        assert_eq!(
            pd_inlet_method(class, "ft1", Some(Some(30.0))),
            Some(PdInletMethod::Float(30.0))
        );
    }
    let post = pd_inlet_method_m("del", &[MAtom::Sym("ft1".to_string())]).expect("a method");
    assert_eq!(post.map_err(|w| w.join(" ")), Err(badarg("delay")));
    // a float, then further atoms: the float (Pd drops the rest)
    let m = [
        MAtom::Sym("ft1".to_string()),
        MAtom::F(30.0),
        MAtom::Sym("foo".to_string()),
    ];
    assert_eq!(pd_inlet_method_m("metro", &m), Some(Ok(MAtom::F(30.0))));
}
