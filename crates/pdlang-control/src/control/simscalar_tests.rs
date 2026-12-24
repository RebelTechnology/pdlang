//! The static loadbang schedule models `clip`, `mtof`, `ftom`, `dbtopow`, `dbtorms`, `powtodb`, `rmstodb`, `change`
//! and `swap` whose output reaches a signal object, in every compat mode: the clamps, Pd's acoustics in double (the pd
//! modes) and hvcc's abstractions (hvcc mode), the right inlets, `change`'s dropped repeat and `swap`'s order. The
//! messages a class has no Pd method for and a `del` dispatch stay refused, the classes not lifted keep their text,
//! and the public build keeps the old text for each. The renders against libpd and hvcc:
//! `tests/patches/vanobj/p302*` / `p303*` (rows of `tests/cases/vanobj.mk`; the hvcc rows of
//! `tests/corpus/corpus.txt`).
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::OutletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";
/// The base's text for `dbtopow` / `powtodb` (they are not in the value refusal list of `msg.rs`).
const NOT_TARGET: &str = "is not a supported control target";
const CLASSES: [(&str, &str); 9] = [
    ("clip 0 1", "clip"),
    ("mtof", "mtof"),
    ("ftom", "ftom"),
    ("dbtopow", "dbtopow"),
    ("dbtorms", "dbtorms"),
    ("powtodb", "powtodb"),
    ("rmstodb", "rmstodb"),
    ("change", "change"),
    ("swap 1", "swap"),
];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

/// The static schedule with the lifted classes modelled.
fn lifted(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build_mode_lift(p, false, true)
}

/// The static schedule without the lift.
fn base(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build_mode_lift(p, false, false)
}

/// The plan, which must be the static schedule's own (no run-time queue, no timed path), and the one the public
/// build takes.
fn static_plan(p: &Patch) -> ControlPlan {
    let plan = lifted(p).expect("lowers").expect("engaged");
    assert!(plan.queue.is_none() && plan.timed.is_none());
    assert_eq!(ControlPlan::build(p).unwrap().as_ref(), Some(&plan));
    plan
}

/// Every float the loadbang instant sets into a `sig~`, in order.
fn sig_values(plan: &ControlPlan) -> Vec<f32> {
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::SigSet { v, .. } => Some(*v),
            _ => None,
        })
        .collect()
}

/// The one value set into `sig~` by `chain(class, msg, outlet)`.
fn one(class: &str, msg: &str, outlet: OutletIdx, mode: CompatMode) -> f32 {
    let v = sig_values(&static_plan(&pt(&chain(class, msg, outlet), mode)));
    assert_eq!(v.len(), 1, "{:?} {} [{}]: {:?}", mode, class, msg, v);
    v[0]
}

/// The text the base gives for class `name` at node `node`.
fn old_text(name: &str, node: usize) -> String {
    let why = if matches!(name, "dbtopow" | "powtodb") {
        NOT_TARGET
    } else {
        NOT_MODELLED
    };
    format!("`{}` (node {}): {}", name, node, why)
}

/// `loadbang -> [msg] -> [class] -outlet-> sig~ -> dac~` (nodes 0 .. 4).
fn chain(class: &str, msg: &str, outlet: OutletIdx) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 {} 3 0;\n#X connect 3 0 4 0;\n",
        msg, class, outlet
    )
}

/// `loadbang -> [t b b b]`, its outlets right to left sending `msgs[0]`, `msgs[1]`, `msgs[2]` (each into the class's
/// inlet beside it); outlet `outlet` of the class feeds `sig~` (nodes: 0 loadbang, 1 t, 2 .. 4 msgs, 5 class,
/// 6 sig~).
fn three(class: &str, msgs: [(&str, usize); 3], outlet: OutletIdx) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X msg 0 0 {};\n\
         #X obj 0 0 {};\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 5 {};\n\
         #X connect 1 1 3 0;\n#X connect 3 0 5 {};\n#X connect 1 0 4 0;\n#X connect 4 0 5 {};\n\
         #X connect 5 {} 6 0;\n",
        msgs[0].0, msgs[1].0, msgs[2].0, class, msgs[0].1, msgs[1].1, msgs[2].1, outlet
    )
}

#[test]
fn each_class_into_sig_lowers_on_the_static_schedule_and_the_base_refused_it() {
    for mode in MODES {
        for (class, name, msg, outlet, want) in [
            ("clip 0 2", "clip", "5", 0, 2.0),
            ("clip 0 2", "clip", "-3", 0, 0.0),
            ("clip 0 2", "clip", "1.5", 0, 1.5),
            ("clip 2 1", "clip", "1.5", 0, 2.0),
            ("mtof", "mtof", "69", 0, 440.0),
            ("ftom", "ftom", "440", 0, 69.0),
            ("ftom", "ftom", "0", 0, -1500.0),
            ("ftom", "ftom", "-3", 0, -1500.0),
            ("dbtopow", "dbtopow", "110", 0, 10.0),
            ("dbtopow", "dbtopow", "0", 0, 0.0),
            ("dbtorms", "dbtorms", "100", 0, 1.0),
            ("dbtorms", "dbtorms", "-5", 0, 0.0),
            ("powtodb", "powtodb", "1", 0, 100.0),
            ("powtodb", "powtodb", "0", 0, 0.0),
            ("rmstodb", "rmstodb", "1", 0, 100.0),
            ("rmstodb", "rmstodb", "1e-06", 0, 0.0),
            ("change", "change", "3", 0, 3.0),
            ("swap 5", "swap", "2", 0, 5.0),
            ("swap 5", "swap", "2", 1, 2.0),
        ] {
            assert_eq!(
                one(class, msg, OutletIdx::new(outlet), mode),
                want,
                "{:?} {} [{}]",
                mode,
                class,
                msg
            );
            let e = base(&pt(&chain(class, msg, OutletIdx::new(outlet)), mode)).unwrap_err();
            assert!(
                e.text().contains(&old_text(name, 2)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

#[test]
fn each_maths_class_computes_the_value_pinned_as_bits() {
    // The schedule computes the value at compile time: in the pd modes Pd's x_acoustics.c in double through the
    // image's glibc `exp` / `log` (`ops::pd_acoustic`), in hvcc mode hvcc's libs/pd abstraction in float (`pow`,
    // `log2`, `log10`). The bits equal libpd's and hvcc's renders (p302 / p303, inf dB): `mtof 0.5` is one ulp apart.
    for mode in MODES {
        let pd = mode != CompatMode::Hvcc;
        for (class, msg, bits) in [
            ("mtof", "0.5", if pd { 0x4106_a559 } else { 0x4106_a558 }),
            ("ftom", "3000", 0x42cc_771d),
            ("dbtopow", "97", 0x3f00_4dce),
            ("dbtorms", "94", 0x3f00_4dce),
            ("powtodb", "2", 0x42ce_0546),
            ("rmstodb", "0.5", 0x42bb_f574),
        ] {
            let v = one(class, msg, OutletIdx::new(0), mode);
            assert_eq!(v.to_bits(), bits, "{:?} {} [{}]: {}", mode, class, msg, v);
        }
    }
}

#[test]
fn the_pd_modes_clamp_as_x_acoustics_does() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // mtof: f <= -1500 -> 0, f > 1499 -> mtof(1499)
        assert_eq!(one("mtof", "-1500", OutletIdx::new(0), mode), 0.0);
        assert_eq!(
            one("mtof", "1600", OutletIdx::new(0), mode),
            one("mtof", "1499", OutletIdx::new(0), mode)
        );
        // dbtorms: f clamped to 485; dbtopow: f clamped to 870 (10^77 is inf in float)
        assert_eq!(
            one("dbtorms", "600", OutletIdx::new(0), mode),
            one("dbtorms", "485", OutletIdx::new(0), mode)
        );
        assert_eq!(
            one("dbtopow", "900", OutletIdx::new(0), mode),
            f32::INFINITY
        );
        // powtodb / rmstodb: f <= 0 -> 0, a result below 0 -> 0
        assert_eq!(one("powtodb", "-2", OutletIdx::new(0), mode), 0.0);
        assert_eq!(one("powtodb", "1e-12", OutletIdx::new(0), mode), 0.0);
    }
    // hvcc's mtof (libs/pd/mtof.pd) has no clamp: 1600 overflows to inf
    assert_eq!(
        one("mtof", "1600", OutletIdx::new(0), CompatMode::Hvcc),
        f32::INFINITY
    );
}

#[test]
fn clip_with_lo_above_hi_and_a_bang_follow_pd_in_the_pd_modes_and_hvcc_in_hvcc_mode() {
    for mode in MODES {
        let pd = mode != CompatMode::Hvcc;
        // Pd's clip_float: `f < lo ? lo : f > hi ? hi : f` (5 into `clip 2 1` gives hi); hvcc's libs/pd/clip.pd is
        // `max lo` after `min hi` (lo)
        assert_eq!(
            one("clip 2 1", "5", OutletIdx::new(0), mode),
            if pd { 1.0 } else { 2.0 },
            "{:?}",
            mode
        );
        // Pd's clip_bang clips the stored float again; a bang into hvcc's `min` sends nothing
        let p = pt(
            &three(
                "clip -2 5",
                [("-7", 0), ("bang", 0), ("3", 0)],
                OutletIdx::new(0),
            ),
            mode,
        );
        let want = if pd {
            vec![-2.0, -2.0, 3.0]
        } else {
            vec![-2.0, 3.0]
        };
        assert_eq!(sig_values(&static_plan(&p)), want, "{:?}", mode);
    }
}

#[test]
fn the_classes_keep_their_state_across_messages() {
    for mode in MODES {
        for (class, msgs, outlet, want) in [
            // change drops a repeat; a bang outputs the stored value; the creation arg is the first stored value
            ("change", [("3", 0), ("3", 0), ("4", 0)], 0, vec![3.0, 4.0]),
            (
                "change 5",
                [("bang", 0), ("6", 0), ("bang", 0)],
                0,
                vec![5.0, 6.0, 6.0],
            ),
            ("change 5", [("5", 0), ("5", 0), ("5", 0)], 0, vec![]),
            // swap: the right inlet stores, a float into the left sends the right then the left outlet
            ("swap", [("9", 1), ("2", 0), ("bang", 0)], 0, vec![9.0, 9.0]),
            ("swap", [("9", 1), ("2", 0), ("bang", 0)], 1, vec![2.0, 2.0]),
            (
                "swap 4",
                [("bang", 0), ("7", 1), ("bang", 0)],
                1,
                vec![0.0, 0.0],
            ),
            // clip: the right inlets store lo / hi, a bang clips the stored float again
            ("clip 0 1", [("10", 2), ("4", 1), ("20", 0)], 0, vec![10.0]),
            ("clip 0 1", [("10", 2), ("4", 1), ("-3", 0)], 0, vec![4.0]),
        ] {
            let p = pt(&three(class, msgs, OutletIdx::new(outlet)), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                want,
                "{:?} {} {:?}",
                mode,
                class,
                msgs
            );
        }
    }
}

#[test]
fn a_message_pd_has_no_method_for_is_refused_with_its_own_text_and_the_old_text_stays() {
    for mode in MODES {
        for (class, name, msgs, why) in [
            (
                "mtof",
                "mtof",
                [("1 2", 0), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into `mtof`",
            ),
            (
                "ftom",
                "ftom",
                [("1 2", 0), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into `ftom`",
            ),
            (
                "dbtopow",
                "dbtopow",
                [("1 2", 0), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into `dbtopow`",
            ),
            (
                "rmstodb",
                "rmstodb",
                [("1 2", 0), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into `rmstodb`",
            ),
            (
                "clip 0 1",
                "clip",
                [("1 2", 0), ("1", 0), ("1", 0)],
                "a list or a symbol into `clip`",
            ),
            (
                "clip 0 1",
                "clip",
                [("bang", 1), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into a right inlet of `clip`",
            ),
            (
                "swap",
                "swap",
                [("3 4", 0), ("1", 0), ("1", 0)],
                "a list or a symbol into `swap`",
            ),
            (
                "swap",
                "swap",
                [("bang", 1), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into a right inlet of `swap`",
            ),
            (
                "change",
                "change",
                [("1 2", 0), ("1", 0), ("1", 0)],
                "a list or a symbol into `change`",
            ),
        ] {
            let p = pt(&three(class, msgs, OutletIdx::new(0)), mode);
            // The pd modes spread a list over `swap`'s two inlets: its left outlet sends the right value, 4, each time.
            if msgs[0].0 == "3 4" && mode.follows_pd() {
                let node = NodeId::new(6);
                for plan in [lifted(&p), ControlPlan::build(&p)] {
                    let plan = plan.expect("lowers").expect("engaged");
                    let want = vec![CtlOp::SigSet { node, v: 4.0 }; 3];
                    assert_eq!(plan.root_ops, want, "{mode:?}");
                }
                continue;
            }
            // The pd modes post a bang into a right inlet, a float inlet, and the box runs on.
            if msgs[0] == ("bang", 1) && mode.follows_pd() {
                let post = "inlet: expected 'float' but got 'bang'".split(' ');
                let post = CtlOp::Print {
                    label: "error".to_string(),
                    atoms: post.map(|w| MAtom::Sym(w.to_string())).collect(),
                };
                for plan in [lifted(&p), ControlPlan::build(&p)] {
                    let ops = plan.expect("lowers").expect("engaged").root_ops;
                    assert_eq!(ops[0], post, "{mode:?} {class}");
                    let set = |o: &CtlOp| matches!(o, CtlOp::SigSet { .. });
                    assert!(
                        ops.len() == 3 && ops[1..].iter().all(set),
                        "{mode:?} {class}"
                    );
                }
                continue;
            }
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text().contains(why),
                "{:?} {} {:?}: {}",
                mode,
                class,
                msgs,
                e
            );
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text().contains(&old_text(name, 5)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
        // `set`: the static schedule's message box refuses the symbol first, and the public build keeps the old text
        let p = pt(
            &three(
                "change",
                [("set 7", 0), ("7", 0), ("bang", 0)],
                OutletIdx::new(0),
            ),
            mode,
        );
        assert!(lifted(&p).unwrap_err().text().contains("symbol atom `set`"));
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(
            e.text().contains(&old_text("change", 5)),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn the_classes_not_lifted_keep_their_text() {
    for mode in MODES {
        for (class, name) in [
            ("list store", "list"),
            ("list store 4", "list"),
            ("until", "until"),
            ("line", "line"),
        ] {
            let p = pt(&chain(class, "1", OutletIdx::new(0)), mode);
            // The pd modes' lifted build models a control `line` the loadbang instant feeds (`pdctlline.rs`): the
            // float is a jump.
            if name == "line" && mode != CompatMode::Hvcc {
                assert_eq!(sig_values(&static_plan(&p)), [1.0], "{:?}", mode);
                continue;
            }
            assert_eq!(lifted(&p), base(&p), "{:?} {}", mode, class);
            // The pd modes build the class-level refusal on the run-time queue.
            if mode != CompatMode::Hvcc {
                let got = ControlPlan::build(&p);
                assert!(
                    crate::control::plan::qfallback_tests::fell_back(&got),
                    "{:?} {}: {:?}",
                    mode,
                    class,
                    got
                );
                continue;
            }
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text().contains(&old_text(name, 2)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
    // hvcc mode: `value` / `v` / `makefilename` (the pd modes lower them before the control layer)
    for (class, name) in [
        ("value vx", "value"),
        ("v vx", "v"),
        ("makefilename %d", "makefilename"),
    ] {
        let p = pt(&chain(class, "1", OutletIdx::new(0)), CompatMode::Hvcc);
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(e.text().contains(&old_text(name, 2)), "{}: {}", class, e);
    }
}

#[test]
fn a_lifted_class_that_reaches_a_refused_class_moves_no_text() {
    for mode in MODES {
        for (class, _) in CLASSES {
            for refused in ["list store", "until", "line"] {
                // loadbang -> [1( -> class -> refused -> sig~
                let p = pt(
                    &format!(
                        "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
                         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
                        class, refused
                    ),
                    mode,
                );
                // a value class downstream drops the lift (`observable_values`); `line` is not one: in hvcc mode the
                // lifted build refuses at `line` and the public build reports the first build's text, and in the pd
                // modes the lifted build models the line (`pdctlline.rs`), so the public build takes that build's
                // plan, or the first build's text where it refuses
                if refused == "line" && mode != CompatMode::Hvcc {
                    let want = lifted(&p).or_else(|_| base(&p));
                    assert_eq!(ControlPlan::build(&p), want, "{:?} {}", mode, class);
                    if class == "clip 0 1" {
                        assert_eq!(sig_values(&static_plan(&p)), [1.0], "{:?}", mode);
                    }
                    continue;
                }
                if refused != "line" {
                    assert_eq!(lifted(&p), base(&p), "{:?} {} {}", mode, class, refused);
                }
                // The pd modes build the class-level refusal on the run-time queue.
                let got = ControlPlan::build(&p);
                if mode == CompatMode::Hvcc {
                    assert_eq!(got, base(&p), "{:?} {} {}", mode, class, refused);
                } else {
                    assert!(
                        crate::control::plan::qfallback_tests::fell_back(&got),
                        "{:?} {} {}: {:?}",
                        mode,
                        class,
                        refused,
                        got
                    );
                }
            }
        }
    }
}

#[test]
fn each_class_reached_from_a_del_dispatch_folds_in_the_pd_modes_only() {
    for mode in MODES {
        for (class, name) in CLASSES {
            // loadbang -> del 10 -> [3( -> class -> sig~
            let chain = |first: &str| {
                format!(
                    "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X msg 0 0 3;\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
                    first, class
                )
            };
            let p = pt(&chain("del 10"), mode);
            if mode != CompatMode::Hvcc {
                // The dispatch folds the class as the loadbang instant folds `loadbang -> [t b] -> [3( -> class`.
                let plan = static_plan(&p);
                assert!(plan.root_ops.is_empty());
                assert_eq!(
                    plan.dispatches[0].ops,
                    static_plan(&pt(&chain("t b"), mode)).root_ops,
                    "{:?} {}",
                    mode,
                    class
                );
                assert!(!plan.dispatches[0].ops.is_empty(), "{:?} {}", mode, class);
                continue;
            }
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text().contains(VALUE_DEL_REFUSAL),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
            assert!(
                e.text().contains(&format!("(inside `{}`, node 3)", name)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn a_chain_of_lifted_classes_and_a_fan_out_into_two_of_them() {
    for mode in MODES {
        // [80( -> clip 0 60 -> mtof -> change -> swap 330 -> sig~
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 80;\n#X obj 0 0 clip 0 60;\n#X obj 0 0 mtof;\n#X obj 0 0 change;\n\
             #X obj 0 0 swap 330;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![330.0], "{:?}", mode);
        // [60( into clip 0 2 and mtof, both into one sig~: two sets, each value once
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 60;\n#X obj 0 0 clip 0 2;\n#X obj 0 0 mtof;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n\
             #X connect 3 0 4 0;\n",
            mode,
        );
        let mut v = sig_values(&static_plan(&p));
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(
            v,
            vec![2.0, one("mtof", "60", OutletIdx::new(0), mode)],
            "{:?}",
            mode
        );
    }
}
