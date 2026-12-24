//! The static loadbang schedule models `list append`, `list prepend`, `list split`, `list trim` and `list length`
//! (and `[list <float>...]`, Pd's `list append`) whose output reaches a signal object. In the pd modes the float
//! creation arguments are used as Pd's `x_list.c` does (`list_append_new` / `list_prepend_new` store them,
//! `list_split_new` takes the split point), a bang is Pd's empty list (`list length` counts 0, `list split` splits
//! it) and a negative split point is 0; hvcc mode lifts the forms without creation arguments, where hvcc's `__list`
//! has Pd's meaning. The pd modes also lift Pd's `list fromsymbol` / `list tosymbol` (src/x_list.c), each refusing
//! by name what it does not model. `list store`, `fromsymbol` / `tosymbol` (hvcc mode), a symbol, a list or an empty
//! list into a signal object (the pd modes), a bang into `split` / `length` (hvcc mode), creation arguments (hvcc
//! mode) and a `del` dispatch stay refused, and the public build keeps the old text for each. The renders against
//! libpd and hvcc: `tests/patches/vanobj/p316*` (rows of `tests/cases/vanobj.mk`; the hvcc rows of
//! `tests/corpus/corpus.txt`) and `tests/patches/listsym/` (`tests/cases/listsym.mk`).
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::OutletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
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

/// `loadbang -> [t b b b]`, its outlets right to left sending `msgs[0]`, `msgs[1]`, `msgs[2]` (each into the inlet of
/// `class` beside it); `class`'s outlet 0 feeds `[unpack 0 0 0]`, whose outlet `outlet` feeds `sig~` (nodes: 0
/// loadbang, 1 t, 2 .. 4 msgs, 5 class, 6 unpack, 7 sig~).
fn three(class: &str, msgs: [(&str, usize); 3], outlet: OutletIdx) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X msg 0 0 {};\n\
         #X obj 0 0 {};\n#X obj 0 0 unpack 0 0 0;\n#X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n\
         #X connect 2 0 5 {};\n#X connect 1 1 3 0;\n#X connect 3 0 5 {};\n#X connect 1 0 4 0;\n\
         #X connect 4 0 5 {};\n#X connect 5 0 6 0;\n#X connect 6 {} 7 0;\n",
        msgs[0].0, msgs[1].0, msgs[2].0, class, msgs[0].1, msgs[1].1, msgs[2].1, outlet
    )
}

/// The text the base gives for class `name` at node `node`.
fn old_text(name: &str, node: usize) -> String {
    format!("`{}` (node {}): {}", name, node, NOT_MODELLED)
}

/// Each case's value into `sig~` (one float out of the class), and whether hvcc mode lifts it too.
#[test]
fn list_into_sig_lowers_on_the_static_schedule_and_the_base_refused_it() {
    for (class, msg, outlet, want, hvcc) in [
        ("list append", "5", 0, vec![5.0], true),
        ("list prepend", "5", 0, vec![5.0], true),
        ("list trim", "4", 0, vec![4.0], true),
        ("list length", "1 2 3", 0, vec![3.0], true),
        ("list length", "-1", 0, vec![1.0], true),
        // split point 0 (hvcc's stored bang reads 0): the whole list by outlet 1
        ("list split", "6", 1, vec![6.0], true),
        // Pd's `list_new`: `list append` with every atom
        ("list 9", "bang", 0, vec![9.0], false),
        ("list append 2", "bang", 0, vec![2.0], false),
        ("list prepend 2", "bang", 0, vec![2.0], false),
        // the head by outlet 0, the tail by outlet 1, a shorter list whole by outlet 2
        ("list split 1", "3 5 7", 0, vec![3.0], false),
        ("list split 2", "3 5 7", 1, vec![7.0], false),
        ("list split 3", "4", 2, vec![4.0], false),
        // `(int) x_f`, and a negative point is 0
        ("list split 1.9", "3 5", 1, vec![5.0], false),
        ("list split -1", "6", 1, vec![6.0], false),
        // a bang is Pd's empty list: `list length` counts 0
        ("list length", "bang", 0, vec![0.0], false),
    ] {
        for mode in MODES {
            if mode == CompatMode::Hvcc && !hvcc {
                continue;
            }
            let p = pt(&chain(class, msg, OutletIdx::new(outlet)), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                want,
                "{:?} {} [{}] {}",
                mode,
                class,
                msg,
                outlet
            );
            let e = base(&p).unwrap_err();
            assert!(
                e.text().contains(&old_text("list", 2)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

#[test]
fn the_inlets_store_and_output_as_pd_in_every_mode() {
    for mode in MODES {
        for (class, msgs, outlet, want) in [
            // a right-inlet list replaces the stored list without output; the left one appends it
            (
                "list append",
                [("7", 1), ("3", 0), ("4", 0)],
                0,
                vec![3.0, 4.0],
            ),
            (
                "list append",
                [("7", 1), ("3", 0), ("4", 0)],
                1,
                vec![7.0, 7.0],
            ),
            (
                "list append",
                [("7 8", 1), ("bang", 0), ("1 7", 1)],
                1,
                vec![8.0],
            ),
            // prepend: the stored list first
            (
                "list prepend",
                [("7", 1), ("3", 0), ("4", 0)],
                1,
                vec![3.0, 4.0],
            ),
            // split's right inlet sets the point: `1 2` by outlet 0, then `4 5` whole by outlet 0 (the tail empty)
            (
                "list split",
                [("2", 1), ("1 2 3", 0), ("4 5", 0)],
                1,
                vec![2.0, 5.0],
            ),
            // trim and length on a list of floats
            (
                "list trim",
                [("1 2", 0), ("3 4 5", 0), ("6", 0)],
                0,
                vec![1.0, 3.0, 6.0],
            ),
        ] {
            let p = pt(&three(class, msgs, OutletIdx::new(outlet)), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                want,
                "{:?} {} {:?} {}",
                mode,
                class,
                msgs,
                outlet
            );
            assert!(
                base(&p).unwrap_err().text().contains(&old_text("list", 5)),
                "{:?} {}",
                mode,
                class
            );
        }
    }
}

#[test]
fn the_pd_modes_use_the_creation_arguments_through_unpack() {
    for mode in PD_MODES {
        for (class, msgs, outlet, want) in [
            (
                "list append 7",
                [("3", 0), ("4 5", 0), ("bang", 0)],
                1,
                vec![7.0, 5.0],
            ),
            (
                "list append 7",
                [("3", 0), ("4 5", 0), ("bang", 0)],
                0,
                vec![3.0, 4.0, 7.0],
            ),
            (
                "list prepend 1 2",
                [("3", 0), ("9", 1), ("4", 0)],
                1,
                vec![2.0, 4.0],
            ),
            (
                "list 0.5 0.25",
                [("bang", 0), ("3", 0), ("bang", 0)],
                1,
                vec![0.25, 0.5, 0.25],
            ),
            // the right inlet replaces the split point of the creation argument
            (
                "list split 1",
                [("1 2 3", 0), ("2", 1), ("4 5 6", 0)],
                0,
                vec![1.0, 4.0],
            ),
        ] {
            let p = pt(&three(class, msgs, OutletIdx::new(outlet)), mode);
            assert_eq!(
                sig_values(&static_plan(&p)),
                want,
                "{:?} {} {:?} {}",
                mode,
                class,
                msgs,
                outlet
            );
            assert!(
                base(&p).unwrap_err().text().contains(&old_text("list", 5)),
                "{:?} {}",
                mode,
                class
            );
        }
    }
}

#[test]
fn a_list_or_an_empty_list_into_a_signal_object_stays_refused_in_the_pd_modes() {
    for mode in PD_MODES {
        for (class, msg, outlet, why) in [
            // Pd's `obj_list` spreads a list over the signal object's inlets
            (
                "list append 7",
                "3",
                0,
                "a list from `list` into a signal object",
            ),
            (
                "list append",
                "3 5",
                0,
                "a list from `list` into a signal object",
            ),
            // an empty list calls a bang method no signal object has
            (
                "list split 1",
                "5",
                1,
                "an empty list from `list` into a signal object",
            ),
            (
                "list append",
                "bang",
                0,
                "an empty list from `list` into a signal object",
            ),
        ] {
            let p = pt(&chain(class, msg, OutletIdx::new(outlet)), mode);
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text().contains(why),
                "{:?} {} [{}]: {}",
                mode,
                class,
                msg,
                e
            );
            assert!(e.text().contains("(inside `list`, node 2)"), "{}", e);
            // the public build keeps the base's text, but for an empty list, which `sig~` has no method for: the
            // queue drops it where Pd posts the error, and the patch builds on the queue
            let got = ControlPlan::build(&p);
            if why.starts_with("an empty list") {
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
            assert!(base(&p).unwrap_err().text().contains(&old_text("list", 2)));
        }
    }
    // hvcc mode reads element 0, as hvcc's `sig~` does
    let p = pt(
        &chain("list append", "3 5", OutletIdx::new(0)),
        CompatMode::Hvcc,
    );
    assert_eq!(sig_values(&static_plan(&p)), vec![3.0]);
}

#[test]
fn the_messages_where_pd_and_hvcc_differ_stay_refused() {
    // a list into `list split`'s right inlet (Pd's float inlet), every mode
    for mode in MODES {
        let p = pt(
            &three(
                "list split",
                [("2 3", 1), ("1 2 3", 0), ("4", 0)],
                OutletIdx::new(0),
            ),
            mode,
        );
        let e = lifted(&p).unwrap_err();
        assert!(
            e.text().contains(
                "a bang, a list or a symbol into the right inlet of `list` is not modelled"
            ),
            "{:?}: {}",
            mode,
            e
        );
        assert_eq!(ControlPlan::build(&p), base(&p), "{:?}", mode);
    }
    // hvcc mode: a bang into `list length` (hvcc counts 1) or `list split` (hvcc passes it by outlet 2)
    for (class, outlet) in [("list length", 0), ("list split", 2)] {
        let p = pt(
            &chain(class, "bang", OutletIdx::new(outlet)),
            CompatMode::Hvcc,
        );
        let e = lifted(&p).unwrap_err();
        assert!(
            e.text().contains("a bang (Pd's empty list; hvcc's `__list` counts or splits it as one element) into `list`"),
            "{}: {}",
            class,
            e
        );
        assert!(base(&p).unwrap_err().text().contains(&old_text("list", 2)));
        assert_eq!(ControlPlan::build(&p), base(&p), "{}", class);
    }
}

#[test]
fn a_symbol_is_not_a_list_of_floats() {
    use super::pd_list_floats;
    let s = |t: &str| MAtom::Sym(t.to_string());
    assert_eq!(pd_list_floats(&[MAtom::Bang]), Some(vec![]));
    assert_eq!(
        pd_list_floats(&[MAtom::F(1.0), MAtom::F(2.0)]),
        Some(vec![MAtom::F(1.0), MAtom::F(2.0)])
    );
    assert_eq!(
        pd_list_floats(&[s("list"), MAtom::F(3.0)]),
        Some(vec![MAtom::F(3.0)])
    );
    assert_eq!(pd_list_floats(&[s("list")]), Some(vec![]));
    assert_eq!(pd_list_floats(&[s("symbol"), s("hi")]), None);
    assert_eq!(pd_list_floats(&[s("foo"), MAtom::F(2.0)]), None);
    assert_eq!(pd_list_floats(&[MAtom::F(1.0), s("foo")]), None);
    assert_eq!(pd_list_floats(&[MAtom::Stop]), None);
}

#[test]
fn the_classes_not_lifted_keep_their_text() {
    for mode in MODES {
        for (class, name) in [
            ("list store", "list"),
            ("list store 1 2", "list"),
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
    // hvcc mode: `value` / `v` / `makefilename` (the pd modes lower them before the control layer), and the forms with
    // creation arguments (hvcc drops them), and `list fromsymbol` / `list tosymbol` (hvcc's `__list` has neither type;
    // the pd modes lift Pd's objects: `list_fromsymbol_and_tosymbol_are_pds_on_the_static_schedule`)
    for (class, name) in [
        ("list fromsymbol", "list"),
        ("list tosymbol", "list"),
        ("value vx", "value"),
        ("v vx", "v"),
        ("makefilename %d", "makefilename"),
        ("list append 7", "list"),
        ("list prepend 7", "list"),
        ("list split 1", "list"),
        ("list 9", "list"),
    ] {
        let p = pt(&chain(class, "1", OutletIdx::new(0)), CompatMode::Hvcc);
        assert_eq!(lifted(&p), base(&p), "{}", class);
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(e.text().contains(&old_text(name, 2)), "{}: {}", class, e);
    }
}

#[test]
fn hvcc_mode_keeps_both_creation_argument_texts() {
    // observed through `print`, a form with creation arguments reaches the expansion, which refuses it as before
    for (class, why) in [
        (
            "list append 7",
            "`list append` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only `$1` to \
             `__list` and drops the rest (Pd would use them), so it is not supported",
        ),
        (
            "list split 1",
            "`list split` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only `$1` to \
             `__list` and drops the rest (Pd would use them), so it is not supported",
        ),
        (
            "list 9",
            "`list 9`: hvcc's `__list` has no type `9` (its types: append prepend split store trim length), so it \
             is not supported",
        ),
    ] {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 {};\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            class
        );
        let e = ControlPlan::build(&pt(&body, CompatMode::Hvcc)).unwrap_err();
        assert!(e.text().contains(why), "{}: {}", class, e);
        // the pd modes use the arguments
        for mode in PD_MODES {
            assert!(ControlPlan::build(&pt(&body, mode)).unwrap().is_some(), "{:?} {}", mode, class);
        }
    }
}

#[test]
fn a_list_that_reaches_a_refused_class_moves_no_text() {
    for mode in MODES {
        for refused in ["list store", "until", "line"] {
            // loadbang -> [1( -> list append -> refused -> sig~
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 list append;\n#X obj 0 0 {};\n\
                     #X obj 0 0 sig~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                     #X connect 3 0 4 0;\n",
                    refused
                ),
                mode,
            );
            // The pd modes model a control `line` at load (`pdctlline.rs`): the list's float is its jump.
            if refused == "line" && mode != CompatMode::Hvcc {
                assert_eq!(sig_values(&static_plan(&p)), [1.0], "{:?}", mode);
                continue;
            }
            if refused != "line" {
                assert_eq!(lifted(&p), base(&p), "{:?} {}", mode, refused);
            }
            // The pd modes build the class-level refusal on the run-time queue.
            let got = ControlPlan::build(&p);
            if mode == CompatMode::Hvcc {
                assert_eq!(got, base(&p), "{:?} {}", mode, refused);
            } else {
                assert!(
                    crate::control::plan::qfallback_tests::fell_back(&got),
                    "{:?} {}: {:?}",
                    mode,
                    refused,
                    got
                );
            }
        }
    }
}

#[test]
fn a_list_reached_from_a_del_dispatch_folds_in_the_pd_modes_only() {
    for mode in MODES {
        for class in ["list append", "list split", "list length"] {
            // loadbang -> del 10 -> [3( -> class -> sig~
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 3;\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
                    class
                ),
                mode,
            );
            if mode != CompatMode::Hvcc {
                // The dispatch folds the class as the loadbang instant folds `loadbang -> [3( -> class -> sig~`.
                let at_load = pt(
                    &format!(
                        "#X obj 0 0 loadbang;\n#X obj 0 0 t b;\n#X msg 0 0 3;\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
                         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
                        class
                    ),
                    mode,
                );
                // (or refuses it with the loadbang instant's text: `list split`'s empty list into a signal object)
                assert_eq!(
                    lifted(&p).map(|pl| pl.expect("engaged").dispatches[0].ops.clone()),
                    lifted(&at_load).map(|pl| pl.expect("engaged").root_ops),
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
            assert!(e.text().contains("(inside `list`, node 3)"), "{}", e);
        }
    }
}

#[test]
fn a_list_observed_through_print_builds_as_before() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3 5;\n#X obj 0 0 list append;\n#X obj 0 0 list split 1;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            mode,
        );
        if mode == CompatMode::Hvcc {
            assert!(base(&p).is_err());
        } else {
            assert_eq!(lifted(&p), base(&p));
            assert!(base(&p).unwrap().is_some());
        }
    }
}

/// Pd's `list fromsymbol` / `list tosymbol` (src/x_list.c) on the messages Pd's default methods (src/m_class.c) route
/// to their one method, and Pd's "no method" posts and the codes not modelled refused by name.
#[test]
fn list_fromsymbol_and_tosymbol_take_pds_messages() {
    use super::{pd_list_fromsymbol, pd_list_tosymbol};
    let s = |x: &str| MAtom::Sym(x.to_string());
    let f = MAtom::F;
    assert_eq!(
        pd_list_fromsymbol(&[s("symbol"), s("ab")]),
        Ok(vec![f(97.0), f(98.0)])
    );
    // `obj_list`: the first atom to the symbol method, the rest to inlets the class does not have
    assert_eq!(
        pd_list_fromsymbol(&[s("list"), s("ab"), f(3.0)]),
        Ok(vec![f(97.0), f(98.0)])
    );
    assert_eq!(pd_list_fromsymbol(&[s("symbol")]), Ok(vec![]));
    assert_eq!(
        pd_list_fromsymbol(&[s("symbol"), MAtom::Stop]),
        Ok(vec![f(115.0), f(116.0), f(111.0), f(112.0)])
    );
    for (m, sel) in [
        (vec![MAtom::Bang], "bang"),
        (vec![f(1.0)], "float"),
        (vec![f(1.0), f(2.0)], "float"),
        (vec![s("list")], "bang"),
        (vec![s("foo"), f(1.0)], "foo"),
    ] {
        let e = pd_list_fromsymbol(&m).unwrap_err();
        assert!(
            e.text().contains(&format!("no method for '{}'", sel)),
            "{:?}: {}",
            m,
            e
        );
    }
    assert_eq!(pd_list_tosymbol(&[f(97.0), f(98.0)]), Ok("ab".to_string()));
    assert_eq!(pd_list_tosymbol(&[MAtom::Bang]), Ok(String::new()));
    assert_eq!(pd_list_tosymbol(&[f(65.0)]), Ok("A".to_string()));
    // the first 0 ends the string, and a symbol atom reads 0
    assert_eq!(
        pd_list_tosymbol(&[s("list"), f(104.0), f(0.0), f(105.0)]),
        Ok("h".to_string())
    );
    assert_eq!(
        pd_list_tosymbol(&[s("list"), f(104.0), s("x"), f(105.0)]),
        Ok("h".to_string())
    );
    assert_eq!(pd_list_tosymbol(&[s("symbol"), s("x")]), Ok(String::new()));
    // `(char)` truncates
    assert_eq!(pd_list_tosymbol(&[f(72.9), f(105.2)]), Ok("Hi".to_string()));
    let e = pd_list_tosymbol(&[s("foo"), f(3.0)]).unwrap_err();
    assert!(e.text().contains("no method for 'foo'"), "{}", e);
    for c in [32.0, 44.0, 59.0, 92.0, 36.0, 127.0, 200.0, -65.0, f32::NAN] {
        let e = pd_list_tosymbol(&[f(97.0), f(c)]).unwrap_err();
        assert!(e.text().contains("a character code of"), "{}: {}", c, e);
    }
}

/// In the pd modes `list fromsymbol` / `list tosymbol` lower on the static schedule into a signal object; a message
/// Pd has no method for is refused by name, and so is either object on the run-time queue.
#[test]
fn list_fromsymbol_and_tosymbol_are_pds_on_the_static_schedule() {
    for mode in PD_MODES {
        // the code of `a` into `sig~`
        let p = pt(
            &chain("list fromsymbol", "symbol a", OutletIdx::new(0)),
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), [97.0], "{:?}", mode);
        // `list 66 67` spelled by `list tosymbol`, taken apart by `list fromsymbol` and counted
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 list 66 67;\n#X obj 0 0 list tosymbol;\n#X obj 0 0 list fromsymbol;\n\
             #X obj 0 0 list length;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), [2.0], "{:?}", mode);
        // a float: the lifted build refuses it by name (the public build keeps the base's text, as for every patch
        // the lift does not build)
        let p = pt(&chain("list fromsymbol", "1", OutletIdx::new(0)), mode);
        assert!(ControlPlan::build(&p)
            .unwrap_err()
            .text()
            .contains(&old_text("list", 2)));
        let e = lifted(&p).unwrap_err();
        assert!(
            e.text()
                .contains("`list` (node 2): `list fromsymbol`: a message other than a symbol")
                && e.text().contains("no method for 'float'"),
            "{:?}: {}",
            mode,
            e
        );
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X msg 0 0 symbol a;\n#X obj 0 0 list fromsymbol;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            mode,
        );
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(
            e.text()
                .contains(crate::control::prims::PD_LIST_SYM_QUEUE_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}
