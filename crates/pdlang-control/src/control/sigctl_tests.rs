use super::hvcc_test::parse_patch_file;
use super::*;
use pdlang_front::diag::Diag;

/// hvcc mode: these tests check hvcc's signal -> control rules; the libpd / pdlang `snapshot~`
/// is tested in lower/timed_delivery_tests.rs.
fn build(text: &str) -> Result<Option<ControlPlan>, Diag> {
    let p =
        parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses");
    ControlPlan::build(&desugar_gui(&crate::pdparse::hvcc_mode(p)))
}
const S: f32 = TS_ONE_SAMPLE;

/// The one-sample term is an exact constant 1 at every sr, never "dominated" by an ms term.
#[test]
fn one_sample_term_comparisons() {
    assert_eq!(ts_eval(&[S, 5.0], 48000.0), 241);
    assert_eq!(ts_eval(&[S, S], 44100.0), 2);
    assert_eq!(decide_le(&[S], &[], &[]).2, Some(false));
    assert_eq!(decide_le(&[], &[S], &[]).2, Some(true));
    assert_eq!(decide_le(&[S, 5.0], &[S, 5.0], &[]).2, Some(true));
    assert_eq!(decide_le(&[S, S], &[S], &[]).2, Some(false));
    assert!(
        !dominated(&[S], &[1.0]),
        "1 sample <= floor(1 ms * r) fails for r < 1"
    );
    // 1 sample vs 5 ms: not provable for every r: a fork.
    assert_eq!(decide_le(&[S], &[5.0], &[]).2, None);
    // le_constraint without the term is the plain formula.
    const E: f64 = 1e-9;
    assert_eq!(
        le_constraint(&[2.0], &[3.0], true),
        (2.0 * (1.0 - E) - 3.0 * (1.0 + E), 1.0, true)
    );
}

/// `threshold~` args as sSchmitt_init stores them; non-numbers and an overflowing dead time
/// are refused.
#[test]
fn threshold_args() {
    let n = |args: &str| -> Node {
        let p = parse_patch_file(
            "t.pd",
            &format!(
                "#N canvas 0 0 100 100 10;\n#X obj 0 0 threshold~ {};\n",
                args
            ),
        )
        .unwrap();
        p.nodes[0].clone()
    };
    assert_eq!(thr_args(&n("1 -5 0.1")).unwrap(), (1.0, 0.0, 0.1f32, 0.0));
    assert_eq!(thr_args(&n("")).unwrap(), (0.0, 0.0, 0.0, 0.0));
    assert!(thr_args(&n("a"))
        .unwrap_err()
        .text()
        .contains(SIGCTL_ARGS_REFUSAL));
    assert!(thr_args(&n("1 2 3 4 5"))
        .unwrap_err()
        .text()
        .contains(SIGCTL_ARGS_REFUSAL));
    assert!(thr_args(&n("1 2e+07"))
        .unwrap_err()
        .text()
        .contains(SIGCTL_DEB_REFUSAL));
}

/// `snapshot~`'s creation args: hvcc's abstraction takes none (refused); Pd's `snapshot_tilde_new` takes none
/// and ignores any given, so the pd modes build the box as a plain `snapshot~`. `threshold~` keeps its check in
/// every mode.
#[test]
fn snapshot_args_ignored_in_the_pd_modes() {
    let body = |obj: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 delay 10;\n#X obj 0 0 sig~ 0.25;\n\
             #X obj 0 0 {};\n#X obj 0 0 print S;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            obj
        )
    };
    let plan = |obj: &str, mode: crate::pdparse::CompatMode| {
        let text = format!("#N canvas 0 0 100 100 10;\n{}", body(obj));
        let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
        p.compat = mode;
        ControlPlan::build(&desugar_gui(&p))
    };
    let e = build(&body("snapshot~ foo")).expect_err("hvcc refuses");
    assert!(e.text().contains(SIGCTL_ARGS_REFUSAL), "{}", e);
    for mode in [
        crate::pdparse::CompatMode::Libpd,
        crate::pdparse::CompatMode::Pdlang,
    ] {
        for obj in ["snapshot~ foo", "snapshot~ 1 2 bar"] {
            let r = plan(obj, mode);
            assert!(
                !matches!(&r, Err(e) if e.text().contains(SIGCTL_ARGS_REFUSAL)),
                "{} {:?}: {:?}",
                obj,
                mode,
                r.err()
            );
        }
        let e = plan("threshold~ a", mode).expect_err("threshold~ keeps its check");
        assert!(e.text().contains(SIGCTL_ARGS_REFUSAL), "{:?}: {}", mode, e);
    }
}

/// Two messages into `snapshot~` before its read store ONE timestamp: one read, one output
/// stamped one sample later; the plan carries the snapshot and the Snap atom.
#[test]
fn snapshot_one_slot_and_plus_one_sample() {
    let p = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 phasor~ 375;\n#X obj 0 0 snapshot~;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 3 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    )
    .unwrap()
    .unwrap();
    assert_eq!(p.sigctl.as_ref().unwrap().snaps, vec![NodeId::new(3)]);
    let tp = p.timed.as_ref().unwrap();
    let leaf = &tp.leaves[tp.leaf_at(48000.0)];
    let arms = leaf
        .iter()
        .filter(|e| tp.act(e.tpl) == TAct::SnapArm(0))
        .count();
    assert_eq!(arms, 1);
    let prints: Vec<&TEvent> = leaf
        .iter()
        .filter(|e| tp.act(e.tpl) == TAct::Print)
        .collect();
    assert_eq!(prints.len(), 1);
    assert_eq!(prints[0].ts, vec![TS_ONE_SAMPLE]);
    assert_eq!(
        tp.templates[prints[0].tpl],
        ("P".to_string(), vec![TAtom::Snap(0)])
    );
}

/// `threshold~`'s left-inlet messages (incl. `set`) are no-ops; its right inlet sets the
/// state; a timed `sig~` float is an action; the outlets' prints go through bng.
#[test]
fn threshold_set_noop_state_and_sig_actions() {
    let p = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 1;\n#X msg 0 0 set 0 0 100 0;\n\
             #X obj 0 0 del 1;\n#X msg 0 0 0.75;\n#X obj 0 0 sig~;\n#X obj 0 0 threshold~ 0.7 0 0.5 0;\n\
             #X obj 0 0 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;\n\
             #X obj 0 0 print trig;\n#X obj 0 0 print rest;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 4 0;\n#X connect 1 1 3 0;\n#X connect 1 2 2 0;\n\
             #X connect 2 0 7 1;\n#X connect 3 0 7 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 7 1 10 0;\n",
        )
        .unwrap()
        .unwrap();
    let thr = p.sigctl.as_ref().unwrap().thr.clone().unwrap();
    assert_eq!(
        (thr.t_val, thr.t_deb, thr.r_val, thr.r_deb),
        (0.7f32, 0.0, 0.5, 0.0)
    );
    assert_eq!(
        thr.outs,
        [vec!["trig".to_string()], vec!["rest".to_string()]]
    );
    let tp = p.timed.as_ref().unwrap();
    let acts: Vec<TAct> = tp.leaves[0].iter().map(|e| tp.act(e.tpl)).collect();
    assert_eq!(
        acts,
        vec![
            TAct::SchmittState { v: 1.0 },
            TAct::Sig {
                node: NodeId::new(6),
                v: 0.75
            }
        ],
        "the `set` message leaves no trace"
    );
    assert_eq!(tp.leaves[0][1].ts, vec![1.0]);
}

/// The shapes pdlang does not lower name their cause (hvcc accepts each: corpus-errors r53_*).
#[test]
fn sigctl_refusals() {
    let e = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 375;\n#X obj 0 0 snapshot~;\n#X obj 0 0 + 1;\n\
             #X obj 0 0 print S;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
    )
    .unwrap_err();
    assert!(e.text().contains(SIGCTL_SNAP_OUT_REFUSAL), "{}", e);
    let e = build(
            "#X obj 0 0 phasor~ 375;\n#X obj 0 0 threshold~ 0.5;\n#X obj 0 0 f 7;\n#X obj 0 0 print T;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        )
        .unwrap_err();
    assert!(e.text().contains(SIGCTL_THR_OUT_REFUSAL), "{}", e);
    let e = build(
        "#X obj 0 0 phasor~ 375;\n#X obj 0 0 threshold~ 0.5;\n#X obj 0 0 threshold~ 0.2;\n\
             #X obj 0 0 print T;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 2 0 3 0;\n",
    )
    .unwrap_err();
    assert!(e.text().contains(SIGCTL_MANY_REFUSAL), "{}", e);
    let e = build(
        "#X obj 0 0 phasor~ 375;\n#X obj 0 0 threshold~ 0.5;\n#X obj 0 0 print T;\n\
             #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
    )
    .unwrap_err();
    assert!(e.text().contains(SIGCTL_INLET_REFUSAL), "{}", e);
    // A patch without a signal -> control object keeps its earlier verdict.
    let e = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 del 5;\n#X msg 0 0 1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 print X;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 1 0 5 0;\n",
        )
        .unwrap_err();
    assert!(!e.holds_any(&SIGCTL_NEW), "{}", e);
}

/// Several root `snapshot~`s are ordered as hvcc's signal functions: leaves (no
/// outgoing edge) in node order, each walked parents-first. Print `B` (node 2) comes before
/// print `A` (node 5), so snapshot~ 6 (feeding B) is first although it is later in the file.
#[test]
fn snapshot_signal_order_follows_leaves() {
    let p = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 375;\n#X obj 0 0 print B;\n\
             #X obj 0 0 snapshot~;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 print A;\n\
             #X obj 0 0 snapshot~;\n#X connect 0 0 3 0;\n#X connect 0 0 6 0;\n\
             #X connect 1 0 3 0;\n#X connect 4 0 6 0;\n#X connect 3 0 5 0;\n#X connect 6 0 2 0;\n",
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        p.sigctl.as_ref().unwrap().snaps,
        vec![NodeId::new(6), NodeId::new(3)]
    );
    let tp = p.timed.as_ref().unwrap();
    assert_eq!(tp.sr_floor, None);
    let leaf = &tp.leaves[tp.leaf_at(48000.0)];
    let prints: Vec<&(String, Vec<TAtom>)> = leaf
        .iter()
        .filter(|e| tp.act(e.tpl) == TAct::Print)
        .map(|e| &tp.templates[e.tpl])
        .collect();
    assert_eq!(
        prints,
        vec![
            &("B".to_string(), vec![TAtom::Snap(0)]),
            &("A".to_string(), vec![TAtom::Snap(1)])
        ]
    );
}

/// A `snapshot~` inside a sub-canvas next to another keeps its refusal.
#[test]
fn nested_second_snapshot_refused() {
    let e = build(
        "#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 375;\n\
             #X obj 0 0 snapshot~;\n#X obj 0 0 print A;\n#N canvas 0 0 300 300 sub 0;\n\
             #X obj 0 0 inlet;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print B;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X restore 0 0 pd sub;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 0 0 4 0;\n",
    )
    .unwrap_err();
    assert!(e.text().contains(SIGCTL_MANY_REFUSAL), "{}", e);
}

/// Five loadbang-fired `del`s in an order whose ties at a very low sample rate
/// fork the tree past MAX_TIMED_LEAVES lower under the sample-rate floor; four keep the
/// unrestricted tree (`sr_floor` None, no plan that lowered before changes).
#[test]
fn b62_floor_only_when_unrestricted_tree_is_too_large() {
    let dels = |n: usize| -> String {
        let ms = [1.0, 2.0, 2.5, 2.75, 4.0];
        let mut s = format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n#X obj 0 0 print X;\n",
            " b".repeat(n)
        );
        for m in ms.iter().take(n) {
            s += &format!("#X obj 0 0 del {};\n", m);
        }
        s += "#X connect 0 0 1 0;\n";
        for k in 0..n {
            s += &format!(
                "#X connect 1 {} {} 0;\n#X connect {} 0 2 0;\n",
                k,
                3 + k,
                3 + k
            );
        }
        s
    };
    let p4 = build(&dels(4)).unwrap().unwrap();
    assert_eq!(p4.timed.as_ref().unwrap().sr_floor, None);
    let p5 = build(&dels(5)).unwrap().unwrap();
    let tp = p5.timed.as_ref().unwrap();
    assert_eq!(tp.sr_floor, Some(TIMED_SR_FLOOR_HZ));
    assert!(tp.leaves.len() <= MAX_TIMED_LEAVES);
    // at 48 kHz: del 1, 2, 2.5, 2.75, 4 in time order
    assert_eq!(tp.trace_at(48000.0, 48000).len(), 5);
    assert_eq!(
        R_FLOOR.with(|f| f.get()),
        0.0,
        "the floor is reset after the retry"
    );
}

/// A message into a cyclone bitwise abstraction is dropped (hvcc sends it nowhere),
/// with the message box / unnamed radio chain that only fed it; any other patch is unchanged.
#[test]
fn cyclone_bitwise_messages_dropped() {
    let p = crate::pdparse::parse_patch_hvcc(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n\
             #X obj 0 0 vradio 15 1 0 4 empty empty empty 0 -8 0 10 #dcdcdc #000000 #000000 0;\n\
             #X msg 0 0 mode \\$1;\n#X obj 0 0 sig~ 3;\n#X obj 0 0 cyclone/bitand~;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 0 0 6 0;\n",
    )
    .unwrap();
    let q = drop_cyclone_bitwise_messages(&p);
    let idx: Vec<usize> = q.nodes.iter().map(|n| n.index.untyped()).collect();
    assert_eq!(idx, vec![0, 4, 5, 6]);
    assert_eq!(q.edges.len(), 2); // sig~ -> bitand~, loadbang -> print
    let plain = crate::pdparse::parse_patch_hvcc(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X connect 0 0 1 0;\n",
    )
    .unwrap();
    assert_eq!(drop_cyclone_bitwise_messages(&plain), plain);
}
