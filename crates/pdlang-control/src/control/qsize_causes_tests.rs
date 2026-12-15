//! The run-time control queue's size and loop refusals, one per cause: each small patch below trips one cause, in
//! hvcc mode and in a pd mode, and the refusal names the box and the cause's limit (`host.rs`).

use crate::control::host::{
    QUEUE_DEPTH_REFUSAL, QUEUE_EXPAND_REFUSAL, QUEUE_FLAT_STMTS_REFUSAL, QUEUE_LOOP_REFUSAL,
    QUEUE_STMTS_REFUSAL, QUEUE_TARGETS_REFUSAL,
};
use crate::control::queue_libs::MAX_EXPAND_ROUNDS;
use crate::control::sim::MAX_DEPTH;
use crate::control::*;
use crate::pdparse::{hvcc_mode, parse_patch, CompatMode};

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// `objs` (`#X` lines without the `#X ` and `;`) and `(src, outlet, dst, inlet)` connections as a patch file.
fn patch(objs: &[String], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 400 300 10;\n");
    for o in objs {
        s += &format!("#X {};\n", o);
    }
    for (a, o, b, i) in conns {
        s += &format!("#X connect {} {} {} {};\n", a, o, b, i);
    }
    s
}

/// The run-time queue's refusal of `pd` in mode `m` (the class check and `build_queue` as `pdlang dev queue-diag`
/// runs them, on a thread with the build's stack), the loop path at its real default.
fn refusal(pd: &str, m: CompatMode) -> String {
    refusal_loops(pd, m, None)
}

/// [`refusal`] with the loop path override `loops` ([`LOOPS_TEST`]: `Some(false)` = forced off).
fn refusal_loops(pd: &str, m: CompatMode, loops: Option<bool>) -> String {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = m;
    if m == CompatMode::Hvcc {
        p = hvcc_mode(p);
    }
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                super::LOOPS_TEST.with(|c| c.set(loops));
                check_lowered_classes_env(&p, true, true)
                    .and_then(|_| build_queue(&p).map_err(String::from))
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
    .expect_err("refused")
}

fn objs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn every_text_names_the_route_and_its_limit() {
    for (t, n) in [
        (QUEUE_FLAT_STMTS_REFUSAL, MAX_QUEUE_FLAT_STMTS),
        (QUEUE_STMTS_REFUSAL, MAX_QUEUE_STMTS),
        (QUEUE_TARGETS_REFUSAL, MAX_QUEUE_TARGETS),
        (QUEUE_DEPTH_REFUSAL, MAX_DEPTH),
        (QUEUE_EXPAND_REFUSAL, MAX_EXPAND_ROUNDS),
    ] {
        assert!(t.contains("run-time control queue"), "{}", t);
        assert!(
            t.contains(&format!("more than {} ", n)),
            "{} lacks {}",
            t,
            n
        );
    }
    let t = QUEUE_LOOP_REFUSAL;
    assert!(
        t.contains("run-time control queue")
            && t.contains("synchronous message loop")
            && t.contains("cannot build"),
        "{}",
        t
    );
    // No two causes share a text, and none still reads as the single size refusal.
    let all = [
        QUEUE_FLAT_STMTS_REFUSAL,
        QUEUE_STMTS_REFUSAL,
        QUEUE_TARGETS_REFUSAL,
        QUEUE_LOOP_REFUSAL,
        QUEUE_DEPTH_REFUSAL,
        QUEUE_EXPAND_REFUSAL,
    ];
    for (i, a) in all.iter().enumerate() {
        assert!(!a.contains("too large"), "{}", a);
        for b in &all[i + 1..] {
            assert!(!a.contains(b) && !b.contains(a), "{} / {}", a, b);
        }
    }
}

/// loadbang -> metro -> a `levels`-deep doubling chain of `t b b` -> one print: 2^levels prints flat.
fn doubling_chain(levels: usize) -> String {
    let mut o = objs(&["obj 10 10 loadbang", "obj 10 40 metro 1000"]);
    o.extend((0..levels).map(|i| format!("obj 10 {} t b b", 70 + 30 * i)));
    o.push("obj 10 900 print D".into());
    let mut c = vec![(0, 0, 1, 0), (1, 0, 2, 0)];
    for i in 0..levels {
        let next = if i + 1 < levels { i + 3 } else { levels + 2 };
        c.push((i + 2, 1, next, 0));
        c.push((i + 2, 0, next, 0));
    }
    patch(&o, &c)
}

/// The size causes are mode-independent, and their patches are large (a debug build takes seconds per mode): each
/// runs in hvcc mode only; queue_tests.rs's `share74_flat_bound_still_refused` runs the flat bound in pdlang mode.
#[test]
fn the_fully_expanded_program_past_its_limit_names_the_box_being_lowered() {
    // 2^20 = 1048576 prints flat, past MAX_QUEUE_FLAT_STMTS.
    let e = refusal(&doubling_chain(20), CompatMode::Hvcc);
    assert!(e.contains(QUEUE_FLAT_STMTS_REFUSAL), "{}", e);
    assert!(e.starts_with("control: `"), "{}", e);
}

#[test]
fn the_emitted_program_past_its_limit_names_its_largest_body_and_counts() {
    // metro -> [t b b] -> two 250-outlet triggers, both into each of 250 210-outlet triggers -> one print: each
    // second-level trigger is a body shared by two callers, together over MAX_QUEUE_STMTS.
    let (k, w) = (250, 210);
    let bs = |n: usize| vec!["b"; n].join(" ");
    let mut o = objs(&[
        "obj 10 10 loadbang",
        "obj 10 40 metro 100",
        "obj 10 60 t b b",
    ]);
    o.push(format!("obj 10 70 t {}", bs(k)));
    o.push(format!("obj 10 80 t {}", bs(k)));
    o.push("obj 10 90 print S".into());
    o.extend((0..k).map(|i| format!("obj 10 {} t {}", 100 + i, bs(w))));
    let mut c = vec![(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0), (2, 1, 4, 0)];
    c.extend((0..k).map(|i| (3, i, 6 + i, 0)));
    c.extend((0..k).map(|i| (4, i, 6 + i, 0)));
    c.extend((0..k).flat_map(|i| (0..w).map(move |j| (6 + i, j, 5, 0))));
    let e = refusal(&patch(&o, &c), CompatMode::Hvcc);
    assert!(e.contains(QUEUE_STMTS_REFUSAL), "{}", e);
    assert!(
        e.contains("after sharing repeated bodies; the largest is a body shared by its callers"),
        "{}",
        e
    );
    assert!(e.contains("(inside `metro`, node 1)"), "{}", e);
}

#[test]
fn a_dispatch_target_past_its_limit_names_the_delay_that_needs_it() {
    // loadbang -> 257 `del` boxes -> one print: one target per delay.
    let mut o = objs(&["obj 10 10 loadbang", "obj 10 40 print D"]);
    o.extend((0..257).map(|i| format!("obj 10 {} del {}", 70 + i, 10 + i)));
    let mut c: Vec<_> = (0..257).map(|i| (0, 0, 2 + i, 0)).collect();
    c.extend((0..257).map(|i| (2 + i, 0, 1, 0)));
    let pd = patch(&o, &c);
    for m in MODES {
        let e = refusal(&pd, m);
        assert!(
            e.contains(&format!(
                "`del` (node {}): {}",
                1 + MAX_QUEUE_TARGETS,
                QUEUE_TARGETS_REFUSAL
            )),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn an_unbounded_feedback_loop_is_a_loop_refusal_at_its_box_in_hvcc_mode() {
    // metro -> f -> + 1 -> back into f's left inlet: Pd recurses until its 1000th nested outlet call. hvcc's C
    // recursion has no such limit: hvcc mode keeps the refusal. The pd modes stop it there, as Pd: `[f]` outputs count
    // `v` at nested outlet call 2 + 2v (the metro's is the first), so its output of 499 is the 1000th, refused with
    // Pd's post, and each count below it reaches `[print F]` as the recursion returns (`stackiter_tests.rs`).
    let pd = patch(
        &objs(&[
            "obj 10 10 loadbang",
            "obj 10 40 metro 100",
            "obj 10 70 f",
            "obj 10 100 + 1",
            "obj 10 130 print F",
        ]),
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (2, 0, 3, 0),
            (3, 0, 2, 0),
            (2, 0, 4, 0),
        ],
    );
    // The loop's box and the box that sends the message back into it, user boxes both (hvcc's `f` is expanded).
    let e = refusal(&pd, CompatMode::Hvcc);
    assert_eq!(
        e,
        format!(
            "control: `+` (node 3): its output reaches it again through `f` (node 2) before it has finished, {}",
            QUEUE_LOOP_REFUSAL
        )
    );
    let mut want = vec!["error: stack overflow".to_string()];
    want.extend((0..499).rev().map(|v| format!("F: {}", v)));
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = parse_patch(&pd).expect("parses");
        p.compat = m;
        let got: Vec<String> = std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(CTL_STACK_BYTES)
                .spawn_scoped(s, || {
                    let q = build_queue(&p).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
                    q.run(48000.0, 64)
                })
                .expect("spawns")
                .join()
                .expect("joins")
        })
        .into_iter()
        .map(|(_, l, a)| {
            let a: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".into(),
                })
                .collect();
            format!("{}: {}", l, a.join(" "))
        })
        .collect();
        assert_eq!(got, want, "{:?}", m);
    }
}

/// metro -> T0 [t b b]: right -> [0( -> F's right inlet (the count restarts at a constant); left -> T1 [t b b];
/// T1 right -> F (bang) x [+ 1]; F -> [moses 2] left -> [t b] -> T1 again (a bang, the same message); T1 left ->
/// print, after the recursion. Pd runs T1 twice per tick.
fn bang_loop() -> String {
    patch(
        &objs(&[
            "obj 10 10 loadbang",
            "obj 10 40 metro 100",
            "obj 10 70 t b b",
            "msg 100 70 0",
            "obj 10 100 t b b",
            "obj 10 130 f",
            "obj 10 160 + 1",
            "obj 10 190 moses 2",
            "obj 10 220 t b",
            "obj 10 250 print L",
        ]),
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (2, 1, 3, 0),
            (3, 0, 5, 1),
            (2, 0, 4, 0),
            (4, 1, 5, 0),
            (5, 0, 6, 0),
            (6, 0, 5, 1),
            (5, 0, 7, 0),
            (7, 0, 8, 0),
            (8, 0, 4, 0),
            (4, 0, 9, 0),
        ],
    )
}

#[test]
fn a_loop_that_recurses_before_its_last_step_builds_as_a_procedure() {
    // The loop path tries a loop at T1; the print after the recursion makes it a non-tail one, which every mode
    // builds as a re-entrant procedure whose re-entry is a nested call, as Pd and hvcc's C run it
    // (`reentry_tests.rs`). With the loop path off, the counter (a cell the simulator reads as a run-time value)
    // never ends the unrolling: the depth cause, in every mode.
    for m in MODES {
        assert!(builds(&bang_loop(), m), "{:?}", m);
    }
    for m in MODES {
        let e = refusal_loops(&bang_loop(), m, Some(false));
        assert!(e.contains(QUEUE_DEPTH_REFUSAL), "{:?}: {}", m, e);
    }
}

/// Does the run-time queue build `pd` in mode `m` (as [`refusal`] runs it)?
fn builds(pd: &str, m: CompatMode) -> bool {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = m;
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                check_lowered_classes_env(&p, true, true)
                    .and_then(|_| build_queue(&p).map_err(String::from))
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
    .is_ok()
}

#[test]
fn a_chain_past_the_depth_limit_is_a_depth_refusal_with_no_loop_named() {
    // metro -> 300 distinct `t b` in a row -> print.
    let mut o = objs(&["obj 10 10 loadbang", "obj 10 40 metro 100"]);
    o.extend((0..300).map(|i| format!("obj 10 {} t b", 70 + i)));
    o.push("obj 10 9 print C".into());
    let mut c = vec![(0, 0, 1, 0), (1, 0, 2, 0)];
    c.extend((0..300).map(|i| (2 + i, 0, 3 + i, 0)));
    let pd = patch(&o, &c);
    for m in MODES {
        let e = refusal(&pd, m);
        assert!(
            e.contains(&format!(
                "`t` (node {}): {}: a very long chain of boxes",
                // the pd modes' metro has a `route ft1` and a `t f` in front of its template, hvcc's two boxes more
                254,
                QUEUE_DEPTH_REFUSAL
            )),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_loop_the_queue_cannot_bound_is_a_depth_refusal_naming_the_box_it_reenters() {
    // metro -> random 10 -> f -> sel 5: a 5 draws again (Pd ends the loop at the first other draw). Every mode builds
    // it as a re-entrant procedure (`reentry_tests.rs`). When the `f` also feeds a `pipe` (one more pending message
    // per draw, which no procedure bounds) every mode refuses it with the pending-slot bound's text: in hvcc mode the
    // pipe's target, made inside the loop's first attempt, stays for the widened one, whose procedure that bound
    // refuses.
    let mut o = objs(&[
        "obj 10 10 loadbang",
        "obj 10 40 metro 100",
        "obj 10 70 random 10",
        "obj 10 100 f",
        "obj 10 130 sel 5",
        "obj 10 160 print R",
    ]);
    let mut c = vec![
        (0, 0, 1, 0),
        (1, 0, 2, 0),
        (2, 0, 3, 0),
        (3, 0, 4, 0),
        (4, 0, 2, 0),
        (4, 1, 5, 0),
    ];
    let pd = patch(&o, &c);
    assert!(builds(&pd, CompatMode::Libpd) && builds(&pd, CompatMode::Pdlang));
    o.push("obj 100 130 pipe 5".into());
    c.push((3, 0, 6, 0));
    let piped = patch(&o, &c);
    assert!(builds(&pd, CompatMode::Hvcc));
    for m in MODES {
        let e = refusal(&piped, m);
        assert_eq!(
            e,
            crate::control::sim::loop_analysis_refusal("pending-slot bound"),
            "{:?}",
            m
        );
        assert!(
            e.contains("how many messages each `delay`, `pipe` or `metro` keeps pending only outside a loop"),
            "{}",
            e
        );
    }
}

#[test]
fn an_expansion_past_its_limit_names_the_box_it_stopped_at() {
    let mut o = objs(&[
        "obj 10 10 loadbang",
        "obj 10 40 metro 100",
        "obj 10 70 print V",
    ]);
    o.extend((0..=MAX_EXPAND_ROUNDS).map(|i| format!("obj 10 {} f", 100 + i)));
    let e = refusal(&patch(&o, &[(0, 0, 1, 0), (1, 0, 2, 0)]), CompatMode::Hvcc);
    assert!(
        e.contains(&format!(
            "`f` (node {}): {}",
            2 + MAX_EXPAND_ROUNDS,
            QUEUE_EXPAND_REFUSAL
        )),
        "{}",
        e
    );
}

// ---- the loop texts in the patch's terms (docs/DESIGN-control-runtime.md 100.5) ---------------------------------

/// `[r go]` -> 1 `until` -> 2 `[f]` x 3 `[+ 1]`, 2 -> 4 `[print n]` (tests/patches/msgloop/msgloop-unstop.pd's
/// shape), with `extra` boxes from 5 on and `conns` added.
fn until_patch(extra: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut o = objs(&[
        "obj 20 20 r go",
        "obj 20 60 until",
        "obj 20 100 f",
        "obj 80 100 + 1",
        "obj 20 140 print n",
    ]);
    o.extend(objs(extra));
    let mut c = vec![
        (0, 0, 1, 0),
        (1, 0, 2, 0),
        (2, 0, 3, 0),
        (3, 0, 2, 1),
        (2, 0, 4, 0),
    ];
    c.extend_from_slice(conns);
    patch(&o, &c)
}

#[test]
fn an_until_nothing_stops_is_refused_in_the_pd_modes_and_builds_in_hvcc_mode() {
    let pd = until_patch(&[], &[]);
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = refusal(&pd, m);
        assert_eq!(
            e,
            format!(
                "control: `until` (node 1): {}",
                crate::control::host::PD_UNTIL_UNSTOPPED_REFUSAL
            ),
            "{:?}",
            m
        );
    }
    // hvcc mode keeps hvcc's `until`: no such refusal, and the patch builds on the run-time queue.
    let hv = hvcc_mode(parse_patch(&pd).expect("parses"));
    assert!(matches!(
        ControlPlan::build(&hv),
        Ok(Some(ControlPlan { queue: Some(_), .. }))
    ));
    // Behind a `[t b]` the bang is the same.
    let tb = patch(
        &objs(&[
            "obj 20 20 r go",
            "obj 20 40 t b",
            "obj 20 60 until",
            "obj 20 100 print n",
        ]),
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
    );
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert!(
            refusal(&tb, m).contains("`until` (node 2): a bang starts a loop"),
            "{:?}",
            m
        );
    }
}

#[test]
fn an_until_with_a_count_or_a_stop_still_builds() {
    let shapes = [
        // A count: `[4(` into the until.
        until_patch(&["msg 20 40 4"], &[(0, 0, 5, 0)]).replace("#X connect 0 0 1 0;\n", "")
            + "#X connect 5 0 1 0;\n",
        // A stop from the body: `[+ 1]` -> `[sel 10]` -> the right inlet.
        until_patch(&["obj 140 100 sel 10"], &[(3, 0, 5, 0), (5, 0, 1, 1)]),
        // A `[bang(` the body sends into the right inlet.
        until_patch(
            &["obj 140 100 moses 10", "msg 140 130 bang"],
            &[(3, 0, 5, 0), (5, 1, 6, 0), (6, 0, 1, 1)],
        ),
        // A stop through a send: the body's `[s stopit]` -> `[r stopit]` -> the right inlet.
        until_patch(
            &[
                "obj 140 100 sel 10",
                "obj 140 130 s stopit",
                "obj 200 20 r stopit",
            ],
            &[(3, 0, 5, 0), (5, 0, 6, 0), (7, 0, 1, 1)],
        ),
    ];
    for (i, pd) in shapes.iter().enumerate() {
        for m in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(builds(pd, m), "shape {} {:?}: {}", i, m, pd);
        }
    }
}

/// The patch's plan as the driver builds it ([`ControlPlan::build`]): its `-Wunsent-receive` texts, and whether the
/// run-time queue took it.
fn plan_warnings(pd: &str, m: CompatMode) -> (bool, Vec<String>) {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = m;
    if m == CompatMode::Hvcc {
        p = hvcc_mode(p);
    }
    let plan = ControlPlan::build(&p).expect("builds").expect("a plan");
    let w = plan
        .warnings
        .iter()
        .filter(|w| w.name == crate::control::warn::UNSENT_RECEIVE)
        .map(|w| w.text.clone())
        .collect();
    (plan.queue.is_some(), w)
}

#[test]
fn the_unsent_receive_warning_names_the_queues_refusal() {
    // The unstopped `until` behind `[r go]`: the queue refuses it, the static schedule keeps `r go` inert.
    let (queued, w) = plan_warnings(
        &until_patch(
            &["obj 300 60 osc~ 440", "obj 300 100 dac~"],
            &[(5, 0, 6, 0)],
        ),
        CompatMode::Libpd,
    );
    assert!(!queued);
    assert_eq!(w.len(), 1, "{:?}", w);
    assert!(
        w[0].contains(
            "(the run-time control queue refuses this patch: `until` (node 1): a bang starts a loop that nothing"
        ),
        "{}",
        w[0]
    );
    assert!(!w[0].contains("does not take it"), "{}", w[0]);
}

/// tests/patches/msgloop/msgloop-karlk.pd with a 14 `[pipe 5]` between its 2 `[f 0]` and its 10 `[print karl]`
/// (`reentry_tests.rs`' `a_pipe_in_the_loop_keeps_its_refusal`): one more pending message per entry of the loop, so
/// no procedure is formed and the simulator unrolls the loop past [`MAX_DEPTH`].
fn karlk_piped() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/patches/msgloop/msgloop-karlk.pd"
    ))
    .expect("row patch")
    .replace("r go @hv_param 0 1 0", "loadbang")
    .replace(
        "#X connect 2 0 10 0;",
        "#X connect 2 0 14 0;\n#X connect 14 0 10 0;",
    ) + "#X obj 220 180 pipe 5;\n"
}

#[test]
fn a_loop_past_the_depth_limit_names_its_box_and_the_box_that_sends_it_back() {
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = refusal(&karlk_piped(), m);
        assert_eq!(
            e,
            format!(
                "control: `metro` (node 1): its output reaches it again through `msg` (node 9) before it has finished, \
                 and pdlang cannot bound how often (a synchronous message loop): {}",
                QUEUE_DEPTH_REFUSAL
            ),
            "{:?}",
            m
        );
    }
}

/// Every loop text these constants make: none names an analysis, a Rust file, a node pdlang numbers or an hvcc
/// box, apart from the `(node N)` box names the driver prints as `object N` ([`strip_boxes`]).
#[test]
fn no_loop_text_names_an_analysis_a_file_or_an_internal_box() {
    use crate::control::host::PD_UNTIL_UNSTOPPED_REFUSAL;
    let mut texts: Vec<String> = vec![
        QUEUE_LOOP_REFUSAL.to_string(),
        QUEUE_DEPTH_REFUSAL.to_string(),
        PD_UNTIL_UNSTOPPED_REFUSAL.to_string(),
    ];
    texts.extend(
        crate::control::sim::loop_analysis_texts()
            .into_iter()
            .map(|(_, t)| t),
    );
    // The texts reached on patches (the sites' own words around the constants).
    let feedback = patch(
        &objs(&[
            "obj 10 10 loadbang",
            "obj 10 40 metro 100",
            "obj 10 70 f",
            "obj 10 100 + 1",
            "obj 10 130 print fb",
        ]),
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (2, 0, 3, 0),
            (3, 0, 2, 0),
            (2, 0, 4, 0),
        ],
    );
    texts.push(refusal(&feedback, CompatMode::Hvcc));
    texts.push(refusal(&karlk_piped(), CompatMode::Libpd));
    texts.push(refusal(&until_patch(&[], &[]), CompatMode::Pdlang));
    let mut chain = objs(&["obj 10 10 loadbang", "obj 10 40 metro 100"]);
    chain.extend((0..300).map(|i| format!("obj 10 {} t b", 70 + i)));
    let mut c = vec![(0, 0, 1, 0), (1, 0, 2, 0)];
    c.extend((0..299).map(|i| (2 + i, 0, 3 + i, 0)));
    texts.push(refusal(&patch(&chain, &c), CompatMode::Libpd));
    for t in &texts {
        let bare = strip_boxes(t);
        for bad in ["node ", "analysis", ".rs", "@hv", "entered "] {
            assert!(!bare.contains(bad), "`{}` in {}", bad, t);
        }
    }
}

/// `t` with every `` `class` (node N) `` box name (the driver's `object N`) dropped.
fn strip_boxes(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find(" (node ") {
        out.push_str(&rest[..i]);
        let after = &rest[i + " (node ".len()..];
        let digits = after.chars().take_while(|c| c.is_ascii_digit()).count();
        rest = match after[digits..].strip_prefix(')') {
            Some(r) if digits > 0 => r,
            _ => {
                out.push_str(" (node ");
                after
            }
        };
    }
    out.push_str(rest);
    out
}
