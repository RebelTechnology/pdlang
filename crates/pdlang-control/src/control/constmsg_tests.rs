//! Pd's `garray` method messages sent to a table's name in libpd / pdlang mode (prims.rs, "Pd's `garray` method
//! messages"): `const` fills a run-time table's queue cells (`QStmt::Fill`) or folds into a load-time table at load,
//! the other selectors into a table something reads are refused by name, and a `[$0] -> [; $1-NAME ...(` box realises
//! its receiver (desugar.rs `lower_pd_dollar0_msgs`). Renders against libpd: the suite's `tests/cases/constmsg.mk`.
use super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The driver's parse in `compat` mode, through `desugar_gui` as lower runs it.
fn patch(pd: &str, compat: CompatMode) -> crate::pdparse::Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", pd).expect("parses");
    p.compat = compat;
    desugar_gui(&p)
}

fn build(pd: &str, compat: CompatMode) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&patch(pd, compat))
}

fn refusal(pd: &str, compat: CompatMode) -> String {
    match build(pd, compat) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// Does `body` (through `If` arms) hold a `Fill`?
fn has_fill(body: &[QStmt]) -> bool {
    body.iter().any(|s| match s {
        QStmt::Fill { .. } => true,
        QStmt::If(_, a, b) => has_fill(a) || has_fill(b),
        _ => false,
    })
}

/// `array tl 8` with its load points (0.1 .. 0.8); a metro 10 reads point 3 into `[print rd]`, a metro 35 sends
/// `msg` (a `;` message box body) once per period: Pd's reader sees the method's effect from the first read after it.
fn plainr(msg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X msg 10 70 3;\n\
         #X obj 10 100 tabread tl;\n#X obj 10 130 print rd;\n#X obj 200 40 metro 35;\n#X msg 200 70 {};\n\
         #N canvas 0 0 450 300 (subpatch) 0;\n#X array tl 8 float 2;\n#X coords 0 1 8 -1 200 140 1;\n\
         #A 0 0.1 0.2 0.3 0.4 0.5 0.6 0.7 0.8;\n#X restore 300 10 graph;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 0 0 5 0;\n#X connect 5 0 6 0;\n",
        msg
    )
}

/// The `rd` prints of `pd` run on the reference machine for `ms` milliseconds at 48 kHz: (sample, value).
fn reads(pd: &str, compat: CompatMode, ms: u64) -> Vec<(u32, f32)> {
    let q = build(pd, compat)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    q.run(48000.0, ms * 48)
        .into_iter()
        .filter(|(_, l, _)| l == "rd")
        .map(|(t, _, v)| match v.as_slice() {
            [TVal::F(x)] => (t, *x),
            other => panic!("a float print, got {:?}", other),
        })
        .collect()
}

/// A `const` into a load-time table a control `tabread` reads: the table is queue cells, the `const` a `Fill` of
/// them at message time; the reads before it see the load points, every read after it the constant.
#[test]
fn const_fills_a_load_time_table_at_message_time() {
    for m in PD_MODES {
        let pd = plainr("\\; tl const 0.5");
        let q = build(&pd, m).unwrap().unwrap().queue.unwrap();
        assert!(
            q.targets.iter().any(|t| has_fill(&t.body))
                || q.procs.iter().any(|p| has_fill(&p.body)),
            "{m:?}: no Fill"
        );
        let r = reads(&pd, m, 100);
        assert!(!r.is_empty(), "{m:?}");
        // The first const is at time 0, with the first read: every read after time 0 is 0.5.
        assert!(
            r.iter().filter(|(t, _)| *t > 0).all(|(_, v)| *v == 0.5),
            "{m:?}: {r:?}"
        );
        // `const` with no argument sets every point to 0.
        let r0 = reads(&plainr("\\; tl const"), m, 100);
        assert!(
            r0.iter().filter(|(t, _)| *t > 0).all(|(_, v)| *v == 0.0),
            "{m:?}: {r0:?}"
        );
    }
}

/// hvcc mode keeps its lowering: no `Fill` (hvcc's `table` has no receiver).
#[test]
fn hvcc_mode_has_no_fill() {
    let pd = plainr("\\; tl const 0.5");
    if let Ok(Some(p)) = build(&pd, CompatMode::Hvcc) {
        if let Some(q) = p.queue {
            assert!(!q.targets.iter().any(|t| has_fill(&t.body)));
        }
    }
    assert!(pd_const_tables(&patch(&pd, CompatMode::Hvcc)).is_empty());
}

/// Any other `garray` method than `const` and `normalize` into a table something reads is refused by name, on the
/// run-time queue and on the static loadbang schedule, never dropped.
#[test]
fn other_methods_are_refused_by_name() {
    for m in PD_MODES {
        for sel in [
            "sinesum 8 1",
            "cosinesum 16 1 0.5",
            "resize 16",
            "read x.txt",
        ] {
            let e = refusal(&plainr(&format!("\\; tl {}", sel)), m);
            let s = sel.split(' ').next().unwrap();
            assert!(
                e.contains(&format!("a `{}` message sent to table `tl`", s))
                    && e.contains(PD_GARRAY_METHOD_WHY),
                "{m:?} {sel}: {e}"
            );
        }
        // the static loadbang schedule: loadbang -> t b b, the right outlet resizes, the left reads
        let e = refusal(&ldr("resize 16"), m);
        assert!(
            e.contains("a `resize` message sent to table `tl`"),
            "{m:?}: {e}"
        );
    }
}

/// The static loadbang schedule's shape: loadbang -> `t b b`, the right outlet sends `msg` to `tl` (a `;` part), the
/// left reads point 3 into `[print rd]`.
fn ldr(msg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X msg 10 70 3;\n\
         #X obj 10 100 tabread tl;\n#X obj 10 130 print rd;\n#X msg 200 70 \\; tl {};\n\
         #N canvas 0 0 450 300 (subpatch) 0;\n#X array tl 8 float 2;\n#X coords 0 1 8 -1 200 140 1;\n\
         #A 0 0.1 0.2 0.3 0.4 0.5 0.6 0.7 0.8;\n#X restore 300 10 graph;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 1 1 5 0;\n",
        msg
    )
}

/// Point 3 (0.4) of `plainr`'s table after Pd's `garray_normalize` with factor `f`.
fn normed3(f: f32) -> f32 {
    let mut t: Vec<f32> = [0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8].to_vec();
    pd_garray_normalize(&mut t, f);
    t[3]
}

/// Does `body` (through `If` arms) hold a `Normalize`?
fn has_normalize(body: &[QStmt]) -> bool {
    body.iter().any(|s| match s {
        QStmt::Normalize { .. } => true,
        QStmt::If(_, a, b) => has_normalize(a) || has_normalize(b),
        _ => false,
    })
}

/// Pd's `garray_normalize` itself: the largest `|point|` scaled to `f` in double, a factor of 0 or less is 1, all-zero
/// points stay, a NaN point is skipped by the max.
#[test]
fn garray_normalize_is_pds() {
    let mut t = vec![0.25f32, -0.5, 0.125];
    pd_garray_normalize(&mut t, 2.0);
    assert_eq!(t, vec![1.0, -2.0, 0.5]);
    for f in [0.0f32, -3.0] {
        let mut t = vec![0.25f32, -0.5];
        pd_garray_normalize(&mut t, f);
        assert_eq!(t, vec![0.5, -1.0], "{f}");
    }
    let mut z = vec![0.0f32; 4];
    pd_garray_normalize(&mut z, 1.0);
    assert_eq!(z, vec![0.0; 4]);
    let mut n = vec![f32::NAN, 0.5];
    pd_garray_normalize(&mut n, 1.0);
    assert!(n[0].is_nan() && n[1] == 1.0, "{n:?}");
    // 0.4 / 0.8 in double, then stored: the double product rounded once.
    assert_eq!(
        normed3(1.0),
        (f64::from(0.4f32) * (1.0 / f64::from(0.8f32))) as f32
    );
}

/// A run-time `normalize [f]` into a load-time table a control `tabread` reads: the table is queue cells, the message
/// a `Normalize` of them at message time; every read after it sees the scaled points, with no argument or one of 0 or
/// less as factor 1. The table's place among the reads is Pd's (the reads before the first one see the load points).
#[test]
fn normalize_scales_a_load_time_table_at_message_time() {
    for m in PD_MODES {
        for (arg, f) in [
            ("0.5", 0.5f32),
            ("", 1.0),
            ("0", 1.0),
            ("-2", 1.0),
            ("3", 3.0),
        ] {
            let pd = plainr(&format!("\\; tl normalize {arg}"));
            let q = build(&pd, m).unwrap().unwrap().queue.unwrap();
            assert!(
                q.targets.iter().any(|t| has_normalize(&t.body))
                    || q.procs.iter().any(|p| has_normalize(&p.body)),
                "{m:?} {arg}: no Normalize"
            );
            let r = reads(&pd, m, 100);
            assert!(!r.is_empty(), "{m:?}");
            let w = normed3(f);
            assert!(
                r.iter().filter(|(t, _)| *t > 0).all(|(_, v)| *v == w),
                "{m:?} {arg}: {r:?}"
            );
        }
    }
}

/// A load-time `normalize` before a read in the same loadbang instant: the table is queue cells (`pd_const_tables`)
/// and the read prints the scaled point. Through a `[r cc] -> [s tl]` relay the table is no queue cells: the queue folds
/// the load-time `normalize` into the table's contents (as a load-time `const`).
#[test]
fn a_load_time_normalize_scales_the_table_before_the_read() {
    for m in PD_MODES {
        let pd = ldr("normalize 0.5");
        let r = reads(&pd, m, 10);
        assert_eq!(r, vec![(0, normed3(0.5))], "{m:?}");
        let relay = ldr("normalize 0.5").replace("\\; tl normalize", "\\; cc normalize")
            + "#X obj 200 100 r cc;\n#X obj 200 130 s tl;\n#X connect 7 0 8 0;\n";
        assert!(pd_const_tables(&patch(&relay, m)).is_empty(), "{m:?}");
        assert_eq!(reads(&relay, m, 10), vec![(0, normed3(0.5))], "{m:?} relay");
    }
}

/// A `normalize` whose factor is not one constant float (a symbol, a second atom) is refused by name; so is one into a
/// table whose cells no `[normalize ...(` box writes (a `[r cc] -> [s tl]` relay).
#[test]
fn a_non_constant_normalize_factor_is_refused() {
    for m in PD_MODES {
        for arg in ["foo", "1 2"] {
            let e = refusal(&plainr(&format!("\\; tl normalize {arg}")), m);
            assert!(
                e.contains("a `normalize` message sent to table `tl`")
                    && e.contains("with a factor other than one constant float")
                    && e.contains(PD_GARRAY_METHOD_WHY),
                "{m:?} {arg}: {e}"
            );
        }
        let relay = plainr("\\; cc normalize 1").replace(
            "#X msg 200 70 \\; cc normalize 1;\n",
            "#X msg 200 70 \\; cc normalize 1;\n#X obj 200 100 r cc;\n#X obj 200 130 s tl;\n",
        ) + "#X connect 7 0 8 0;\n";
        // The relay's patch takes no route (`refusal`); the queue's own refusal names the method (the driver reports it,
        // `ControlPlan::pd_garray_method_err`).
        let p = patch(&relay, m);
        assert!(pd_const_tables(&p).is_empty(), "{m:?}");
        refusal(&relay, m);
        let Err(e) = build_queue(&p) else {
            panic!("{m:?}: the queue refuses it")
        };
        assert!(
            e.contains("a `normalize` message sent to table `tl`")
                && e.contains(PD_GARRAY_METHOD_WHY),
            "{m:?}: {e}"
        );
    }
}

/// A `sinesum` / `cosinesum` whose size is no power of two (Pd rounds it down and posts "rounding to N points", a
/// console line the trace would hold) is refused with that reason, its text starting as every garray refusal's.
#[test]
fn a_rounded_sinesum_size_says_why() {
    for m in PD_MODES {
        for (sel, n, r) in [
            ("sinesum", "6", 4),
            ("cosinesum", "100", 64),
            ("sinesum", "-3", 1),
        ] {
            let want = format!("rounds it to {r} points and posts \"rounding to {r} points\"");
            for pd in [
                plainr(&format!("\\; tl {sel} {n} 1")),
                ldr(&format!("{sel} {n} 1")),
            ] {
                let e = refusal(&pd, m);
                assert!(
                    e.contains(&format!("a `{sel}` message sent to table `tl`"))
                        && e.contains(PD_GARRAY_METHOD_WHY)
                        && e.contains(&want),
                    "{m:?} {sel} {n}: {e}"
                );
            }
        }
        // A power of two keeps the generic text.
        let e = refusal(&plainr("\\; tl sinesum 8 1"), m);
        assert!(!e.contains("rounding"), "{m:?}: {e}");
    }
}

/// A `const` whose argument is not one constant float (a message-time `$1`, a symbol, two atoms) is refused.
#[test]
fn a_non_constant_const_argument_is_refused() {
    for m in PD_MODES {
        // `[f]` counter -> `[; tl const $1(`: a run-time argument.
        let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X msg 10 70 3;\n\
                  #X obj 10 100 tabread tl;\n#X obj 10 130 print rd;\n#X obj 200 40 metro 35;\n#X obj 200 60 f;\n\
                  #X obj 240 60 + 1;\n#X msg 200 90 const \\$1;\n#X obj 200 120 s tl;\n#X obj 300 10 table tl 8;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                  #X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 6 1;\n\
                  #X connect 6 0 8 0;\n#X connect 8 0 9 0;\n";
        let e = refusal(pd, m);
        assert!(e.contains(PD_TABCONST_ARG_REFUSAL), "{m:?}: {e}");
        for body in ["\\; tl const foo", "\\; tl const 1 2"] {
            let e = refusal(&plainr(body), m);
            assert!(e.contains(PD_TABCONST_ARG_REFUSAL), "{m:?} {body}: {e}");
        }
    }
}

/// A root `tabsend~` of a table longer than the block, a control `tabread` of it and a `const` into it: one more writer
/// of the cells. Two `tabsend~`s, a `tabwrite~` or a `soundfiler` beside it stay refused.
#[test]
fn const_beside_one_tabsend_and_the_kept_refusals() {
    let ts = |extra: &str, ex_edges: &str| {
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 100;\n#X obj 10 40 tabsend~ ts;\n\
             #X obj 10 70 table ts 128;\n#X obj 100 10 loadbang;\n#X obj 100 40 metro 10;\n#X msg 100 70 100;\n\
             #X obj 100 100 tabread ts;\n#X obj 100 130 print rd;\n#X obj 200 40 metro 35;\n\
             #X msg 200 70 \\; ts const 0.25;\n#X obj 300 10 dac~;\n{}\
             #X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 7 0;\n#X connect 3 0 8 0;\n#X connect 8 0 9 0;\n#X connect 0 0 10 0;\n{}",
            extra, ex_edges
        )
    };
    for m in PD_MODES {
        let pd = ts("", "");
        let q = build(&pd, m)
            .unwrap_or_else(|e| panic!("{m:?}: {e}"))
            .unwrap()
            .queue
            .unwrap();
        assert!(q.targets.iter().any(|t| has_fill(&t.body)), "{m:?}");
        // a second `tabsend~` of the table
        let e = refusal(
            &ts("#X obj 10 160 tabsend~ ts;\n", "#X connect 0 0 12 0;\n"),
            m,
        );
        assert!(e.contains("both write"), "{m:?}: {e}");
        // a `tabwrite~` beside it
        let e = refusal(
            &ts(
                "#X obj 10 160 tabwrite~ ts;\n#X msg 60 160 bang;\n",
                "#X connect 0 0 12 0;\n#X connect 13 0 12 0;\n",
            ),
            m,
        );
        assert!(e.contains("beside another writer"), "{m:?}: {e}");
    }
}

/// A `const` into a table a control `tabwrite` writes is one more writer of its cells (no "may write it" refusal);
/// a `tabwrite~` beside them keeps its refusal.
#[test]
fn const_beside_a_control_tabwrite() {
    let tw = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X obj 10 70 f;\n\
              #X obj 50 70 + 1;\n#X obj 10 100 t f f;\n#X obj 10 130 tabwrite tw;\n#X obj 100 130 tabread tw;\n\
              #X obj 100 160 print rd;\n#X obj 200 40 metro 35;\n#X msg 200 70 \\; tw const 0.5;\n\
              #X obj 300 10 table tw 8;\n#X obj 300 40 osc~ 100;\n#X obj 300 70 dac~;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
              #X connect 2 0 4 0;\n#X connect 4 0 5 1;\n#X connect 4 1 6 0;\n#X connect 6 0 7 0;\n\
              #X connect 0 0 8 0;\n#X connect 8 0 9 0;\n#X connect 11 0 12 0;\n";
    for m in PD_MODES {
        let q = build(tw, m)
            .unwrap_or_else(|e| panic!("{m:?}: {e}"))
            .unwrap()
            .queue
            .unwrap();
        assert!(q.targets.iter().any(|t| has_fill(&t.body)), "{m:?}");
        assert!(pd_const_tables(&patch(tw, m)).contains(&"tw".to_string()));
    }
}

/// A load-time fill (`[loadbang] -> [const V( -> [s NAME]`) keeps its table's constant points: it is no run-time
/// table; a table nothing reads is none either.
#[test]
fn const_tables_leave_load_fills_and_unread_tables() {
    let fill = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 const 0.5;\n#X obj 10 70 s tl;\n\
                #X obj 100 10 table tl 8;\n#X obj 100 40 tabread~ tl;\n#X obj 100 70 dac~;\n#X obj 200 10 sig~ 3;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 6 0 4 0;\n#X connect 4 0 5 0;\n";
    let unread = "#N canvas 0 0 450 300 10;\n#X obj 10 10 metro 10;\n#X msg 10 40 const 0.5;\n#X obj 10 70 s tl;\n\
                  #X obj 100 10 table tl 8;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for m in PD_MODES {
        assert_eq!(pd_loadfill_of(&patch(fill, m), "tl"), Some(0.5));
        assert!(pd_const_tables(&patch(fill, m)).is_empty(), "{m:?}");
        assert!(pd_const_tables(&patch(unread, m)).is_empty(), "{m:?}");
        assert!(pd_const_tables(&patch(&plainr("\\; tl const 0.5"), m)) == vec!["tl".to_string()]);
    }
}

/// `[bang( -> [$0] -> [; $1-ts const 0(`: the box is read with `$1` realised as the canvas's `$0` (its `;` part a
/// constant send), in the pd modes; hvcc mode keeps the box as it is, and another dollar (`$2-ts`, `$1-$2`) or a
/// `[$0]` a float can reach leaves the dollar symbol for the static schedule to realise (`dollsym.rs`). (The loader resolves an object's `$0`, here the root's 1001; this parse does not, so the patch
/// is written resolved.)
#[test]
fn dollar0_box_realises_its_receiver() {
    let pd = |msg: &str, src: &str| {
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 {};\n#X obj 10 40 1001;\n#X msg 10 70 {};\n\
             #X obj 100 10 table 1001-ts 8;\n#X obj 100 40 tabread 1001-ts;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            src, msg
        )
    };
    let sends = |p: &Patch| -> Vec<String> {
        p.nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "s")
            .filter_map(|n| match n.args.first() {
                Some(Arg::Sym(s)) => Some(s.clone()),
                _ => None,
            })
            .collect()
    };
    for m in PD_MODES {
        let p = patch(&pd("\\; \\$1-ts const 0", "loadbang"), m);
        assert_eq!(sends(&p), vec!["1001-ts".to_string()], "{m:?}");
        assert!(
            p.nodes.iter().any(|n| n.body == vec!["const", "0"]),
            "{m:?}"
        );
        // a `[$0]` nothing feeds: the box never sends, its name realised all the same
        let mut p0 = crate::pdtree::parse_patch_file(
            "t.pd",
            "#N canvas 0 0 450 300 10;\n#X obj 10 40 1001;\n#X msg 10 70 \\; \\$1-ts const 0;\n\
             #X connect 0 0 1 0;\n",
        )
        .expect("parses");
        p0.compat = m;
        assert_eq!(sends(&desugar_gui(&p0)), vec!["1001-ts".to_string()]);
        // not realised here: another dollar, a float source. The box keeps its dollar-symbol destination, which the
        // static schedule realises at message time (`dollsym.rs`; `lower_pd_sends` wires it to the matching table).
        for (msg, src, dest) in [
            ("\\; \\$2-ts const 0", "loadbang", "$2-ts"),
            ("\\; \\$1-\\$2 const 0", "loadbang", "$1-$2"),
            ("\\; \\$1-ts const 0", "random 4", "$1-ts"),
        ] {
            let p = patch(&pd(msg, src), m);
            let marked: Vec<&str> = p
                .nodes
                .iter()
                .filter_map(super::dollsym::pd_dollsym_dest)
                .collect();
            assert_eq!(marked, vec![dest], "{m:?} {msg} {src}");
        }
    }
    let h = patch(&pd("\\; \\$1-ts const 0", "loadbang"), CompatMode::Hvcc);
    assert!(sends(&h).is_empty());
}

/// A run-time `const` whose table is not queue cells is refused: one built by a box other than a `[const ...(` message
/// box (a `[r cc] -> [s tl]` relay of a `; cc const 0.5`), and one into a table a `tabsend~` writes and only a
/// `tabreceive~` reads.
#[test]
fn a_run_time_const_into_a_table_without_cells_is_refused() {
    let listed = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X msg 10 70 3;\n\
                  #X obj 10 100 tabread tl;\n#X obj 10 130 print rd;\n#X obj 200 40 metro 35;\n\
                  #X msg 200 70 \\; cc const 0.5;\n#X obj 200 100 r cc;\n#X obj 200 130 s tl;\n\
                  #X obj 300 10 table tl 8;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                  #X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n";
    let recv = "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 100;\n#X obj 10 40 tabsend~ ts;\n\
                #X obj 10 70 table ts 128;\n#X obj 10 100 tabreceive~ ts;\n#X obj 10 130 dac~;\n\
                #X obj 100 10 loadbang;\n#X obj 100 40 metro 35;\n#X msg 100 70 \\; ts const 0.25;\n\
                #X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        assert!(pd_const_tables(&patch(listed, m)).is_empty(), "{m:?}");
        let e = refusal(listed, m);
        assert!(e.contains(PD_TABCONST_RUNTIME_WHY), "{m:?}: {e}");
        // No control reader: the table is no queue cells, and the lowering's `tabsend~` check refuses the send
        // ("`s` sends a message to it").
        let p = patch(recv, m);
        assert_eq!(pd_const_tables(&p), vec!["ts".to_string()], "{m:?}");
        assert!(!pd_mtab_init(&p).unwrap().contains_key("ts"), "{m:?}");
        assert!(pd_sendtab_init(&p).unwrap().is_empty(), "{m:?}");
    }
}
