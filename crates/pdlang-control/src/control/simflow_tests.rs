//! The static loadbang schedule models `sel` / `select` / `route` / `spigot` / `moses` whose output reaches a signal
//! object, in every compat mode: a match, a reject, a list's rest, an open and a closed `spigot`, `moses` around its
//! threshold, the right inlets, and in the pd modes Pd's own `sel` / `route` right inlet and float compare (where hvcc
//! differs). The messages a class has no Pd method for, symbol cases and a `del` dispatch stay refused, and the public
//! build keeps the old text for each. The renders against libpd and hvcc: `tests/patches/vanobj/p295*` / `p296*` (rows of
//! `tests/cases/vanobj.mk`; the hvcc rows of `tests/corpus/corpus.txt`).
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::OutletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";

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

/// `loadbang -> [msg] -> [class] -outlet-> sig~ -> dac~` (nodes 0 .. 4).
fn chain(class: &str, msg: &str, outlet: OutletIdx) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 {} 3 0;\n#X connect 3 0 4 0;\n",
        msg, class, outlet
    )
}

/// `loadbang -> [t b b]`: the right outlet sends `right` into the class's right inlet, then the left sends `left`
/// into its left inlet; outlet `outlet` of the class feeds `sig~` (nodes: 0 loadbang, 1 t, 2 right msg, 3 left msg,
/// 4 class, 5 sig~).
fn right_then_left(class: &str, right: &str, left: &str, outlet: OutletIdx) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 {};\n\
         #X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 4 1;\n\
         #X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 {} 5 0;\n",
        right, left, class, outlet
    )
}

#[test]
fn each_class_into_sig_lowers_on_the_static_schedule_and_the_base_refused_it() {
    for mode in MODES {
        for (class, name, msg, outlet, want) in [
            ("sel 3", "sel", "5", 1, 5.0),
            ("select 3", "select", "6", 1, 6.0),
            ("route 3", "route", "7", 1, 7.0),
            ("spigot 1", "spigot", "0.5", 0, 0.5),
            ("moses 5", "moses", "2", 0, 2.0),
            ("moses 5", "moses", "8", 1, 8.0),
        ] {
            let p = pt(&chain(class, msg, OutletIdx::new(outlet)), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                vec![want],
                "{:?} {}",
                mode,
                class
            );
            let e = base(&p).unwrap_err();
            assert!(
                e.text()
                    .contains(&format!("`{}` (node 2): {}", name, NOT_MODELLED)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn the_outlet_not_taken_sends_nothing() {
    for mode in MODES {
        for (class, msg, outlet) in [
            ("sel 3", "3", 1),
            ("sel 3", "4", 0),
            ("route 3", "3", 1),
            ("moses 5", "5", 0),
            ("moses 5", "4", 1),
            ("spigot", "1", 0),
            ("spigot 0", "1", 0),
        ] {
            let p = pt(&chain(class, msg, OutletIdx::new(outlet)), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                Vec::<f32>::new(),
                "{:?} {} {}",
                mode,
                class,
                msg
            );
        }
    }
}

#[test]
fn a_match_bangs_and_a_routed_list_sends_its_rest() {
    for mode in MODES {
        // sel 3 -> [f 2] and route 3 -> [f 2]: the matched case bangs the float box
        for class in ["sel 3", "select 3", "route 3", "sel 1 3 5"] {
            let out = if class == "sel 1 3 5" { 1 } else { 0 };
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 {};\n#X obj 0 0 f 2;\n#X obj 0 0 sig~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 {} 3 0;\n#X connect 3 0 4 0;\n",
                    class, out
                ),
                mode,
            );
            assert_eq!(
                sig_values(&static_plan(&p)),
                vec![2.0],
                "{:?} {}",
                mode,
                class
            );
        }
        // route on a list: the first atom selects, the rest leaves
        let p = pt(&chain("route 3", "3 440", OutletIdx::new(0)), mode);
        assert_eq!(sig_values(&static_plan(&p)), vec![440.0], "{:?}", mode);
        let p = pt(&chain("route 1 2", "2 660", OutletIdx::new(1)), mode);
        assert_eq!(sig_values(&static_plan(&p)), vec![660.0], "{:?}", mode);
        // a float no case of several matches leaves by the last (reject) outlet
        let p = pt(&chain("sel 1 2 3", "9", OutletIdx::new(3)), mode);
        assert_eq!(sig_values(&static_plan(&p)), vec![9.0], "{:?}", mode);
    }
}

#[test]
fn a_bang_into_route_leaves_by_the_reject_outlet() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 route 3;\n#X obj 0 0 f 0.3;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![0.3], "{:?}", mode);
    }
}

#[test]
fn spigot_and_moses_right_inlets_act_in_message_order() {
    for mode in MODES {
        // the right inlet opens the spigot before the float arrives
        let p = pt(
            &right_then_left("spigot", "1", "0.25", OutletIdx::new(0)),
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![0.25], "{:?}", mode);
        // ... and closes an open one
        let p = pt(
            &right_then_left("spigot 1", "0", "0.25", OutletIdx::new(0)),
            mode,
        );
        assert_eq!(
            sig_values(&static_plan(&p)),
            Vec::<f32>::new(),
            "{:?}",
            mode
        );
        // moses's right inlet moves the threshold: 7 is below 10
        let p = pt(
            &right_then_left("moses 5", "10", "7", OutletIdx::new(0)),
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![7.0], "{:?}", mode);
        // open, pass, close, block in one tick: [t b b b b] fires right to left
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 1;\n#X msg 0 0 0.4;\n#X msg 0 0 0;\n\
             #X msg 0 0 0.8;\n#X obj 0 0 spigot;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 3 2 0;\n\
             #X connect 2 0 6 1;\n#X connect 1 2 3 0;\n#X connect 3 0 6 0;\n#X connect 1 1 4 0;\n\
             #X connect 4 0 6 1;\n#X connect 1 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![0.4], "{:?}", mode);
    }
}

#[test]
fn a_one_case_right_inlet_sets_the_case_in_the_pd_modes_and_does_nothing_in_hvcc_mode() {
    for mode in MODES {
        let pd = mode != CompatMode::Hvcc;
        for class in ["sel 3", "select 3", "route 3"] {
            // 7 into the right inlet, then 7 into the left: Pd matches (outlet 0), hvcc rejects (outlet 1)
            for (outlet, want_pd) in [(0, true), (1, false)] {
                let p = pt(
                    &format!(
                        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7;\n#X msg 0 0 7;\n#X obj 0 0 {};\n\
                         #X obj 0 0 f 0.5;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
                         #X connect 2 0 4 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 {} 5 0;\n\
                         #X connect 5 0 6 0;\n",
                        class, outlet
                    ),
                    mode,
                );
                let fired = !sig_values(&static_plan(&p)).is_empty();
                assert_eq!(
                    fired,
                    want_pd == pd,
                    "{:?} {} outlet {}",
                    mode,
                    class,
                    outlet
                );
            }
        }
    }
}

#[test]
fn a_right_inlet_message_pd_refuses_or_a_several_case_box_keeps_the_old_text() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (class, right, why) in [
            // Pd's `sel` with several cases has no right inlet
            (
                "sel 3 4",
                "7",
                "`sel` with several cases has no right inlet in Pd",
            ),
            // Pd's float inlet takes a float only
            (
                "route 3",
                "7 8",
                "a bang, a list or a symbol into the right inlet of `route`",
            ),
        ] {
            let p = pt(&right_then_left(class, right, "3", OutletIdx::new(0)), mode);
            let e = lifted(&p).unwrap_err();
            assert!(e.text().contains(why), "{:?} {}: {}", mode, class, e);
            // `route` keeps its case as Pd does, and its bang into the `sig~` is one Pd posts and the queue drops:
            // the patch builds on the queue
            let got = ControlPlan::build(&p);
            if class == "route 3" {
                assert!(
                    crate::control::plan::qfallback_tests::fell_back(&got),
                    "{:?} {}: {:?}",
                    mode,
                    class,
                    got
                );
            } else {
                assert_eq!(got, base(&p), "{:?} {}", mode, class);
            }
            assert!(base(&p).unwrap_err().text().contains(NOT_MODELLED));
        }
        // `spigot`'s right inlet is a float inlet: a list is Pd's post, and the gate stays closed.
        let p = pt(
            &right_then_left("spigot", "1 2", "3", OutletIdx::new(0)),
            mode,
        );
        let post = "inlet: expected 'float' but got 'list'".split(' ');
        let post = CtlOp::Print {
            label: "error".to_string(),
            atoms: post.map(|w| MAtom::Sym(w.to_string())).collect(),
        };
        assert_eq!(static_plan(&p).root_ops, [post], "{mode:?}");
    }
}

#[test]
fn zero_matches_minus_zero_in_the_pd_modes_and_not_in_hvcc_mode() {
    for mode in MODES {
        for class in ["sel 0", "route 0", "sel -0"] {
            let other = if class == "sel -0" { "0" } else { "-0" };
            // the reject outlet into sig~: a match sends nothing there
            let p = pt(&chain(class, other, OutletIdx::new(1)), mode);
            let rejected = !sig_values(&static_plan(&p)).is_empty();
            assert_eq!(rejected, mode == CompatMode::Hvcc, "{:?} {}", mode, class);
        }
    }
}

#[test]
fn a_message_pd_has_no_method_for_is_refused_with_its_own_text_and_the_old_text_stays() {
    for mode in MODES {
        // A bang into `sel` / `moses`, lifted or not, is Pd's post and sends nothing in the pd modes
        // (selbang_tests.rs); hvcc mode keeps the refusal.
        for (class, post) in [("sel 3", "select"), ("moses 3", "moses")] {
            let p = pt(&chain(class, "bang", OutletIdx::new(0)), mode);
            if !mode.follows_pd() {
                let e = lifted(&p).unwrap_err();
                assert!(
                    e.text().contains("a bang, a list or a symbol into"),
                    "{:?} {}: {}",
                    mode,
                    class,
                    e
                );
                let e = ControlPlan::build(&p).unwrap_err();
                assert!(
                    e.text().contains(NOT_MODELLED),
                    "{:?} {}: {}",
                    mode,
                    class,
                    e
                );
                continue;
            }
            let want = CtlOp::Print {
                label: "error".to_string(),
                atoms: [&format!("{}:", post), "no", "method", "for", "'bang'"]
                    .iter()
                    .map(|w| MAtom::Sym(w.to_string()))
                    .collect(),
            };
            for plan in [lifted(&p), ControlPlan::build(&p)] {
                let plan = plan
                    .unwrap_or_else(|e| panic!("{:?} {}: {}", mode, class, e))
                    .expect("engaged");
                assert_eq!(plan.root_ops, vec![want.clone()], "{:?} {}", mode, class);
            }
        }
        for (class, msg, why) in [
            (
                "select 3",
                "3 4",
                "a bang, a list or a symbol into `select`",
            ),
            ("moses 3", "1 2", "a bang, a list or a symbol into `moses`"),
            ("spigot 1", "1 2", "a list or a symbol into `spigot`"),
        ] {
            let p = pt(&chain(class, msg, OutletIdx::new(0)), mode);
            // The pd modes spread a list over `moses`'s two inlets: 2 is the new split point, and 1 is below it.
            if class == "moses 3" && mode.follows_pd() {
                let node = NodeId::new(3);
                for plan in [lifted(&p), ControlPlan::build(&p)] {
                    let plan = plan.expect("lowers").expect("engaged");
                    assert_eq!(plan.root_ops, [CtlOp::SigSet { node, v: 1.0 }], "{mode:?}");
                }
                continue;
            }
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text().contains(why),
                "{:?} {} [{}]: {}",
                mode,
                class,
                msg,
                e
            );
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text().contains(NOT_MODELLED),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
        // a symbol: the static schedule's message box refuses it first, and the public build keeps the old text,
        // but where the symbol (or the selector `x`) reaches the `sig~`, which Pd posts and the queue drops: there
        // the pd modes build the patch on the queue
        for (class, msg, reaches) in [
            ("spigot 1", "symbol x", true),
            ("route 3", "symbol x", false),
            ("route 3", "3 x", true),
        ] {
            let p = pt(&chain(class, msg, OutletIdx::new(0)), mode);
            assert!(lifted(&p).is_err(), "{:?} {} [{}]", mode, class, msg);
            let got = ControlPlan::build(&p);
            if reaches && mode != CompatMode::Hvcc {
                assert!(
                    crate::control::plan::qfallback_tests::fell_back(&got),
                    "{:?} {} [{}]: {:?}",
                    mode,
                    class,
                    msg,
                    got
                );
                continue;
            }
            let e = got.unwrap_err();
            assert!(
                e.text().contains(NOT_MODELLED),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

/// A box with no case is not lifted, and in hvcc mode one with a symbol case is not either; the pd modes lift a
/// symbol case (`a_symbol_case_is_lifted_in_the_pd_modes`).
#[test]
fn a_symbol_case_or_no_case_is_not_lifted() {
    for mode in MODES {
        let symbol_cases: &[(&str, &str)] = if mode == CompatMode::Hvcc {
            &[
                ("sel foo", "sel"),
                ("select 1 foo", "select"),
                ("route bang", "route"),
                ("route float", "route"),
            ]
        } else {
            &[]
        };
        for &(class, name) in symbol_cases
            .iter()
            .chain([("sel", "sel"), ("route", "route")].iter())
        {
            let p = pt(&chain(class, "1", OutletIdx::new(0)), mode);
            assert_eq!(lifted(&p), base(&p), "{:?} {}", mode, class);
            assert!(
                base(&p)
                    .unwrap_err()
                    .text()
                    .contains(&format!("`{}` (node 2): {}", name, NOT_MODELLED)),
                "{:?} {}",
                mode,
                class
            );
        }
    }
}

/// The pd modes lift a `sel` / `select` / `route` with a symbol case: a float `1` into `sel foo` leaves by the
/// reject outlet, `route bang` rejects it, `route float` matches it, `select 1 foo` bangs its case 0 (libpd's trace
/// of the same shapes: the `sig~` gets 1 from outlets 1, 1 and 0, and a bang leaves it at its 0).
#[test]
fn a_symbol_case_is_lifted_in_the_pd_modes() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (class, outlet, want) in [
            ("sel foo", 0, None),
            ("sel foo", 1, Some(1.0)),
            ("route bang", 0, None),
            ("route bang", 1, Some(1.0)),
            ("route float", 0, Some(1.0)),
            ("select 1 foo", 2, None),
        ] {
            let p = pt(&chain(class, "1", OutletIdx::new(outlet)), mode);
            let plan = static_plan(&p);
            let got: Vec<f32> = plan
                .root_ops
                .iter()
                .filter_map(|o| match o {
                    CtlOp::SigSet { v, .. } => Some(*v),
                    _ => None,
                })
                .collect();
            assert_eq!(
                got,
                want.into_iter().collect::<Vec<f32>>(),
                "{:?} {} {}",
                mode,
                class,
                outlet
            );
        }
    }
}

#[test]
fn a_lifted_class_that_reaches_a_refused_class_moves_no_text() {
    for mode in MODES {
        for class in ["sel 1", "route 1", "spigot 1", "moses 0"] {
            // class -> list store -> sig~: `list store` stays refused, and the class reports as it did
            let out = usize::from(class.starts_with("moses"));
            let body = format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 {};\n#X obj 0 0 list store;\n#X obj 0 0 sig~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 {} 3 0;\n#X connect 3 0 4 0;\n",
                class, out
            );
            let p = pt(&body, mode);
            assert_eq!(lifted(&p), base(&p), "{:?} {}", mode, class);
            // The pd modes build the class-level refusal on the run-time queue.
            let got = ControlPlan::build(&p);
            if mode == CompatMode::Hvcc {
                assert_eq!(got, base(&p), "{:?} {}", mode, class);
            } else {
                assert!(
                    crate::control::plan::qfallback_tests::fell_back(&got),
                    "{:?} {}: {:?}",
                    mode,
                    class,
                    got
                );
            }
        }
    }
}

#[test]
fn each_class_reached_from_a_del_dispatch_folds_in_the_pd_modes_only() {
    for mode in MODES {
        // The connected outlet, and the `sig~` values the dispatch sends there (a `3` matches `sel 3` / `route 3`,
        // so their reject outlet sends nothing).
        for (class, name, out, sent) in [
            ("sel 3", "sel", 1, vec![]),
            ("route 3", "route", 1, vec![]),
            ("spigot 1", "spigot", 0, vec![3.0]),
            ("moses 3", "moses", 1, vec![3.0]),
        ] {
            // loadbang -> del 10 -> [3( -> class -> sig~
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 3;\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 {} 4 0;\n",
                    class, out
                ),
                mode,
            );
            if mode != CompatMode::Hvcc {
                let plan = static_plan(&p);
                assert!(plan.root_ops.is_empty());
                let v: Vec<f32> = plan.dispatches[0]
                    .ops
                    .iter()
                    .filter_map(|o| match o {
                        CtlOp::SigSet { v, .. } => Some(*v),
                        _ => None,
                    })
                    .collect();
                assert_eq!(v, sent, "{:?} {}", mode, class);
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
        // f -> moses 3 -> sel 9 (reject) -> spigot 1 -> sig~
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 4;\n#X obj 0 0 f;\n#X obj 0 0 moses 3;\n#X obj 0 0 sel 9;\n\
             #X obj 0 0 spigot 1;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), vec![4.0], "{:?}", mode);
        // [5( into moses 3 (-> * 2) and spigot 1, both into one sig~: two sets, each value once
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 5;\n#X obj 0 0 moses 3;\n#X obj 0 0 spigot 1;\n#X obj 0 0 * 2;\n\
             #X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 2 1 4 0;\n#X connect 4 0 5 0;\n#X connect 3 0 5 0;\n",
            mode,
        );
        let mut v = sig_values(&static_plan(&p));
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(v, vec![5.0, 10.0], "{:?}", mode);
    }
}
