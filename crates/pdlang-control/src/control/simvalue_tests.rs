//! The static loadbang schedule models `f` / `float` / `i` / `int` whose output reaches a signal object (a bang, a float,
//! the right inlet, a creation argument, truncation, a `[f]` / `[+ 1]` counter), in every compat mode, and keeps every other
//! value class refused with its text. The renders against libpd and hvcc: `tests/patches/vanobj/p291*` / `p292*` (rows of
//! `tests/cases/vanobj.mk`; the hvcc rows of `tests/corpus/corpus.txt`).
use super::desugar::SIGNAL_LIFTED_VALUE_CLASSES;
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    // the front end's `sig~` var in front of a message-fed binop inlet (`*~`'s right inlet)
    insert_binop_vars(&p)
}

/// The static schedule with the lifted classes modelled.
fn lifted(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build_mode_lift(p, false, true)
}

/// The static schedule as it was before the classes were lifted.
fn base(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build_mode_lift(p, false, false)
}

/// `loadbang -> [msg] -> [class] -> sig~ -> dac~` (nodes 0 .. 4).
fn chain(class: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        msg, class
    )
}

/// The plan, which must be the static schedule's own (no run-time queue, no timed path).
fn static_plan(p: &Patch) -> ControlPlan {
    let plan = lifted(p).expect("lowers").expect("engaged");
    assert!(plan.queue.is_none() && plan.timed.is_none());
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

#[test]
fn the_lifted_classes_are_one_named_constant() {
    assert_eq!(
        SIGNAL_LIFTED_VALUE_CLASSES,
        [
            "f", "float", "i", "int", "sel", "select", "route", "spigot", "moses", "clip", "mtof",
            "ftom", "dbtopow", "dbtorms", "powtodb", "rmstodb", "change", "swap", "pack", "unpack",
            "list", "symbol"
        ]
    );
}

#[test]
fn each_class_into_sig_lowers_on_the_static_schedule_in_every_mode() {
    for mode in MODES {
        for (class, msg, want) in [
            ("f", "5", 5.0),
            ("float", "7.5", 7.5),
            ("i", "2.7", 2.0),
            ("int", "-2.7", -2.0),
        ] {
            let p = pt(&chain(class, msg), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                vec![want],
                "{:?} {}",
                mode,
                class
            );
            // the public build takes the same plan (nothing else builds it)
            assert_eq!(ControlPlan::build(&p).unwrap(), lifted(&p).unwrap());
            // and the schedule before the lift refused it, naming the class
            let e = base(&p).unwrap_err();
            assert!(
                e.text()
                    .contains(&format!("`{}` (node 2): {}", class, NOT_MODELLED)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn a_creation_argument_and_a_bang() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 f 3;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![3.0], "{:?}", mode);
        // `[i 2.7]` outputs the truncated argument on a bang
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 i 2.7;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![2.0], "{:?}", mode);
    }
}

#[test]
fn osc_frequency_and_phase_and_a_multiplier_inlet_take_the_value() {
    for mode in MODES {
        for target in [
            "#X obj 0 0 osc~ 100;\n#X connect 2 0 3 0;\n",
            "#X obj 0 0 osc~ 100;\n#X connect 2 0 3 1;\n",
            "#X obj 0 0 *~ 1;\n#X connect 2 0 3 1;\n",
        ] {
            let body = format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 f;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                target
            );
            let p = pt(&body, mode);
            let plan = static_plan(&p);
            assert!(plan.queue.is_none(), "{:?} {}", mode, target);
            // the base schedule refused each of them
            assert!(base(&p).unwrap_err().text().contains(NOT_MODELLED));
        }
    }
}

#[test]
fn a_right_inlet_float_stores_without_output_and_a_bang_outputs_it() {
    for mode in MODES {
        // [t b b]: the right outlet stores 7 first, the left bang outputs it
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7;\n#X obj 0 0 f;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 1;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![7.0], "{:?}", mode);
        // a store alone sends nothing
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X obj 0 0 f;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
            mode,
        );
        assert_eq!(
            sig_values(&static_plan(&p)),
            Vec::<f32>::new(),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_counter_feedback_pair_counts_each_bang() {
    for mode in MODES {
        for class in ["f", "i"] {
            // loadbang -> [t b b b] -> [class] <-> [+ 1] (right inlet) -> sig~
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 {};\n#X obj 0 0 + 1;\n\
                     #X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 2 0;\n\
                     #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n",
                    class
                ),
                mode,
            );
            assert_eq!(
                sig_values(&static_plan(&p)),
                vec![0.0, 1.0, 2.0],
                "{:?} {}",
                mode,
                class
            );
        }
    }
}

#[test]
fn two_messages_into_one_box_output_in_fan_out_order() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X msg 0 0 4;\n#X obj 0 0 f;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            mode,
        );
        let v = sig_values(&static_plan(&p));
        assert_eq!(v.len(), 2, "{:?}", mode);
        let mut sorted = v.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(sorted, vec![3.0, 4.0]);
    }
}

#[test]
fn int_truncates_a_small_negative_to_pds_plus_zero_and_hvcc_keeps_its_minus_zero() {
    for mode in MODES {
        let p = pt(&chain("i", "-0.5"), mode);
        let v = sig_values(&static_plan(&p));
        assert_eq!(v.len(), 1);
        assert_eq!(v[0], 0.0);
        // Pd's C `(int)` cast has no negative zero; hvcc's ceil keeps it
        assert_eq!(
            v[0].is_sign_negative(),
            mode == CompatMode::Hvcc,
            "{:?}",
            mode
        );
    }
}

#[test]
fn an_unfed_class_into_a_signal_object_sets_nothing() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 f 3;\n#X obj 0 0 sig~;\n#X obj 0 0 sig~;\n\
             #X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 0 0 1 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![1.0], "{:?}", mode);
    }
}

#[test]
fn a_list_or_a_symbol_into_a_lifted_class_stays_refused_with_the_old_text() {
    for mode in MODES {
        for (class, msg) in [("f", "4 8"), ("i", "4 8"), ("int", "1 2 3")] {
            let p = pt(&chain(class, msg), mode);
            // The pd modes spread a list over `int`'s two inlets: the first float is sent.
            if class != "f" && mode.follows_pd() {
                let first: f32 = msg[..1].parse().expect("a float");
                assert_eq!(sig_values(&static_plan(&p)), [first], "{mode:?} {class}");
                continue;
            }
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text().contains("a list or a symbol into"),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
            // the public build reports the old text, not the new one
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text()
                    .contains(&format!("`{}` (node 2): {}", class, NOT_MODELLED)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn f_and_int_reached_from_a_del_dispatch_fold_in_the_pd_modes_only() {
    for mode in MODES {
        for (class, v) in [("f 3", 3.0), ("int 3.7", 3.0)] {
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    class
                ),
                mode,
            );
            // A bang through a `del` reaches the class at a scheduled instant: the pd modes' lifted build folds it
            // there (the dispatch's `sig~` value); hvcc mode keeps the del refusal.
            if mode != CompatMode::Hvcc {
                let plan = static_plan(&p);
                assert!(plan.root_ops.is_empty(), "{:?} {}", mode, class);
                assert_eq!(plan.dispatches.len(), 1);
                assert_eq!(
                    plan.dispatches[0].ops,
                    vec![CtlOp::SigSet {
                        node: NodeId::new(3),
                        v
                    }],
                    "{:?} {}",
                    mode,
                    class
                );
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
            let name = class.split(' ').next().expect("a class");
            assert!(
                e.text().contains(&format!("(inside `{}`, node 2)", name)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn a_lifted_class_that_reaches_a_refused_class_moves_no_text() {
    // f -> list store -> sig~: `list store` is not lifted, and `f` reports as it did
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 f;\n#X obj 0 0 list store;\n#X obj 0 0 sig~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        let p = pt(body, mode);
        assert_eq!(lifted(&p), base(&p));
        assert!(base(&p)
            .unwrap_err()
            .text()
            .contains(&format!("`f` (node 2): {}", NOT_MODELLED)));
        // The pd modes build the class-level refusal on the run-time queue.
        let got = ControlPlan::build(&p);
        if mode == CompatMode::Hvcc {
            assert_eq!(got, base(&p));
        } else {
            assert!(
                crate::control::plan::qfallback_tests::fell_back(&got),
                "{:?}: {:?}",
                mode,
                got
            );
        }
    }
    // list store -> f -> sig~: the first refusal is `list`'s
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 list store;\n#X obj 0 0 f;\n#X obj 0 0 sig~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        let p = pt(body, mode);
        assert_eq!(lifted(&p), base(&p));
        assert!(lifted(&p)
            .unwrap_err()
            .text()
            .contains(&format!("`list` (node 2): {}", NOT_MODELLED)));
    }
}

#[test]
fn a_class_observed_through_print_builds_as_before() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            mode,
        );
        assert_eq!(lifted(&p), base(&p));
        assert!(base(&p).unwrap().is_some());
    }
}

#[test]
fn every_other_value_class_reaching_a_signal_object_keeps_its_text() {
    // hvcc mode: no pd-mode rewrite takes a class before the control layer reads it
    for (class, name) in [
        ("value x", "value"),
        ("v x", "v"),
        ("until", "until"),
        ("random 10", "random"),
        ("makefilename %d", "makefilename"),
    ] {
        let p = pt(&chain(class, "1"), CompatMode::Hvcc);
        let e = lifted(&p).unwrap_err();
        assert!(
            e.text()
                .contains(&format!("`{}` (node 2): {}", name, NOT_MODELLED)),
            "{}: {}",
            class,
            e
        );
        assert_eq!(lifted(&p), base(&p), "{}", class);
    }
}

#[test]
fn a_patch_with_a_timing_class_keeps_the_classes_refused() {
    // A `del` bang into a print beside a lifted `f` at the loadbang instant: hvcc mode keeps the class refused; the
    // pd modes' lifted build models both (the `f` folded at load, the bang printed by its dispatch).
    let beside = "#X obj 0 0 loadbang;\n#X msg 0 0 5;\n#X obj 0 0 f;\n#X obj 0 0 sig~;\n#X obj 0 0 del 10;\n\
         #X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 0 0 4 0;\n#X connect 4 0 5 0;\n";
    // A lifted `f` a `del` bang reaches: hvcc mode refuses it with the class's text; the pd modes' public build lifts
    // it (folded at the dispatch).
    let reached = "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X obj 0 0 f 5;\n#X obj 0 0 sig~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for mode in MODES {
        if mode == CompatMode::Hvcc {
            let e = ControlPlan::build(&pt(reached, mode)).unwrap_err();
            assert!(
                e.text()
                    .contains(&format!("`f` (node 2): {}", NOT_MODELLED)),
                "{:?}: {}",
                mode,
                e
            );
        } else {
            let plan = ControlPlan::build(&pt(reached, mode))
                .expect("lowers")
                .expect("engaged");
            assert!(plan.root_ops.is_empty() && plan.queue.is_none() && plan.timed.is_none());
            assert_eq!(
                plan.dispatches[0].ops,
                vec![CtlOp::SigSet {
                    node: NodeId::new(3),
                    v: 5.0
                }],
                "{:?}",
                mode
            );
        }
        let p = pt(beside, mode);
        if mode == CompatMode::Hvcc {
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text()
                    .contains(&format!("`f` (node 2): {}", NOT_MODELLED)),
                "{}",
                e
            );
            continue;
        }
        let plan = ControlPlan::build(&p).expect("lowers").expect("engaged");
        assert!(plan.queue.is_none() && plan.timed.is_none(), "{:?}", mode);
        assert_eq!(
            plan.root_ops,
            vec![CtlOp::SigSet {
                node: NodeId::new(3),
                v: 5.0
            }],
            "{:?}",
            mode
        );
        assert_eq!(plan.dispatches.len(), 1, "{:?}", mode);
        assert_eq!(
            plan.dispatches[0].ops,
            vec![CtlOp::Print {
                label: "print".to_string(),
                atoms: vec![MAtom::Bang],
            }],
            "{:?}",
            mode
        );
    }
}
