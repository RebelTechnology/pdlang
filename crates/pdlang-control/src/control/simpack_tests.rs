//! The static loadbang schedule models `pack` and `unpack` with float slots whose output reaches a signal object, in
//! every compat mode: `unpack`'s outlets right to left (Pd's `unpack_list`, hvcc's last `__slice` first), a list
//! longer than the outlets truncated and a shorter one leaving the right outlets silent; `pack`'s right inlets storing
//! without output, a bang sending the stored list and a list spread over the inlets. A symbol or pointer slot (but
//! an `unpack` symbol slot in the pd modes, `simsym_tests.rs`), the
//! messages where Pd and hvcc differ, a list into a signal object that Pd spreads over its inlets (the pd modes) and a
//! `del` dispatch stay refused, and the public build keeps the old text for each. The renders against libpd and
//! hvcc: `tests/patches/vanobj/p314*` (rows of `tests/cases/vanobj.mk`; the hvcc rows of `tests/corpus/corpus.txt`).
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

/// `loadbang -> [t b b b]`, its outlets right to left sending `msgs[0]`, `msgs[1]`, `msgs[2]` (each into the inlet of
/// `class` beside it); `class` feeds `[unpack 0 0 0]`, whose outlet `outlet` feeds `sig~` (nodes: 0 loadbang, 1 t,
/// 2 .. 4 msgs, 5 class, 6 unpack, 7 sig~).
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

#[test]
fn unpack_into_sig_lowers_on_the_static_schedule_and_the_base_refused_it() {
    for mode in MODES {
        for (class, msg, outlet, want) in [
            ("unpack 0 0", "3 5", 0, vec![3.0]),
            ("unpack 0 0", "3 5", 1, vec![5.0]),
            ("unpack f float", "3 5", 1, vec![5.0]),
            ("unpack 0 0", "4", 0, vec![4.0]),
            // a list longer than the outlets is truncated (Pd posts nothing)
            ("unpack 0 0", "1 2 3 4", 1, vec![2.0]),
            // a shorter one leaves the right outlets silent
            ("unpack 0 0", "4", 1, vec![]),
            ("unpack 0 0 0", "6 7", 2, vec![]),
            ("unpack 0 0", "-1 0.5", 1, vec![0.5]),
        ] {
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
                e.text().contains(&old_text("unpack", 2)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

#[test]
fn unpack_sends_its_outlets_right_to_left_in_every_mode() {
    for mode in MODES {
        // [3 5( -> unpack: the right outlet sets [+]'s right inlet first, then the left one adds: 8 (left first: 3)
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3 5;\n#X obj 0 0 unpack 0 0;\n#X obj 0 0 +;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n\
             #X connect 3 0 4 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), [8.0], "{:?}", mode);
        // both outlets into one sig~: 5, then 3
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3 5;\n#X obj 0 0 unpack 0 0;\n#X obj 0 0 sig~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 0;\n",
            mode,
        );
        assert_eq!(sig_values(&static_plan(&p)), [5.0, 3.0], "{:?}", mode);
    }
}

#[test]
fn pack_stores_its_right_inlets_and_sends_on_a_left_float_a_bang_or_a_list() {
    for mode in MODES {
        for (class, msgs, outlet, want) in [
            // a right-inlet float stores without output; the left float sends `2 9`
            (
                "pack 0 0",
                [("9", 1), ("2", 0), ("bang", 0)],
                1,
                vec![9.0, 9.0],
            ),
            (
                "pack f f",
                [("9", 1), ("2", 0), ("bang", 0)],
                0,
                vec![2.0, 2.0],
            ),
            // a bang sends the creation values
            (
                "pack 0.25 0.5 4",
                [("bang", 0), ("bang", 0), ("bang", 0)],
                2,
                vec![4.0; 3],
            ),
            // a list spreads over the inlets
            (
                "pack 0 0 0",
                [("1 2 3", 0), ("bang", 0), ("7", 0)],
                2,
                vec![3.0, 3.0, 3.0],
            ),
            (
                "pack 0 0 0",
                [("1 2 3", 0), ("8", 2), ("bang", 0)],
                2,
                vec![3.0, 8.0],
            ),
            // a list longer than the slots is truncated
            (
                "pack 0 0",
                [("1 2 3", 0), ("bang", 0), ("bang", 0)],
                2,
                vec![],
            ),
            (
                "pack 0 0",
                [("1 2 3", 0), ("bang", 0), ("bang", 0)],
                1,
                vec![2.0; 3],
            ),
            // no argument: two float slots
            (
                "pack",
                [("4", 1), ("440", 0), ("bang", 0)],
                1,
                vec![4.0, 4.0],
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
            let e = base(&p).unwrap_err();
            assert!(
                e.text().contains(&old_text("pack", 5)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

#[test]
fn a_list_from_pack_into_sig_takes_its_first_atom_in_hvcc_mode() {
    let p = pt(&chain("pack 0 9", "2", OutletIdx::new(0)), CompatMode::Hvcc);
    assert_eq!(sig_values(&static_plan(&p)), [2.0]);
}

#[test]
fn a_list_from_pack_into_line_tilde_builds_on_the_run_time_queue_as_before() {
    // the public build's first route, the run-time queue, builds `pack -> line~` (it did before the lift); the static
    // schedule's lift reads the ramp in hvcc mode and refuses the list in the pd modes
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 0.8;\n#X obj 0 0 pack 0 50;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            mode,
        );
        let plan = ControlPlan::build(&p).expect("lowers").expect("engaged");
        assert!(plan.queue.is_some(), "{:?}", mode);
        match lifted(&p) {
            Ok(Some(plan)) if mode == CompatMode::Hvcc => assert!(
                plan.root_ops.iter().any(
                    |o| matches!(o, CtlOp::LineRamp { v, ms, .. } if *v == 0.8 && *ms == 50.0)
                ),
                "{:?}",
                plan.root_ops
            ),
            Err(e) if mode != CompatMode::Hvcc => {
                assert!(
                    e.text().contains("a list from `pack` into a signal object"),
                    "{}",
                    e
                )
            }
            r => panic!("{:?}: {:?}", mode, r),
        }
    }
}

#[test]
fn a_list_from_pack_into_a_signal_object_is_refused_in_the_pd_modes() {
    // Pd's `obj_list` spreads `220 0.25` over the inlets of `osc~` and `phasor~` (0.25 into the phase), and the pd
    // modes do it with a hidden `unpack` in front of the object: nothing to refuse. hvcc reads element 0. The pd modes'
    // own `sig~` in front of a message-fed signal inlet stands for that inlet, so a `sig~` is refused too.
    for (target, inlet, spread) in [
        ("osc~ 100", 0, true),
        ("*~", 1, false),
        ("phasor~ 1", 0, true),
        ("sig~", 0, false),
    ] {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 220;\n#X obj 0 0 pack 0 0.25;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n\
             #X obj 0 0 osc~ 50;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 {};\n\
             #X connect 5 0 3 0;\n#X connect 3 0 4 0;\n",
            target, inlet
        );
        let body = if inlet == 0 {
            body.replace("#X connect 5 0 3 0;\n", "")
        } else {
            body
        };
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let p = pt(&body, mode);
            if spread {
                let plan = lifted(&p).expect("lowers").expect("a plan");
                // Pd sends the right inlet's float first.
                let ops = &plan.root_ops;
                let phase = ops
                    .iter()
                    .position(|o| matches!(o, CtlOp::PhasorPhase { .. }));
                let freq = ops
                    .iter()
                    .position(|o| matches!(o, CtlOp::PhasorFreq { .. }));
                assert!(
                    phase.is_some() && phase < freq,
                    "{mode:?} {target}: {ops:?}"
                );
                assert!(ControlPlan::build(&p).expect("lowers").is_some());
                continue;
            }
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text().contains(
                    "a list from `pack` into a signal object (Pd spreads it over the object's inlets) is not \
                     modelled by the static loadbang schedule"
                ),
                "{:?} {}: {}",
                mode,
                target,
                e
            );
            assert!(e.text().contains("(inside `pack`, node 2)"), "{}", e);
            // the public build takes no lifted plan: the run-time queue's (which builds some of these shapes without
            // the lift) or the old text
            match ControlPlan::build(&p) {
                Ok(Some(plan)) => assert!(plan.queue.is_some(), "{:?} {}", mode, target),
                Err(e) => assert!(
                    e.text().contains(&old_text("pack", 2)),
                    "{:?} {}: {}",
                    mode,
                    target,
                    e
                ),
                r => panic!("{:?} {}: {:?}", mode, target, r),
            }
        }
        // hvcc mode: the lift reads element 0 as hvcc's message handlers do (the hvprobes rows p314s .. p314u measure
        // it vs hvcc); the public build may still take the run-time queue first
        let p = pt(&body, CompatMode::Hvcc);
        assert!(lifted(&p).expect("lowers").is_some(), "{}", target);
        assert!(
            ControlPlan::build(&p).expect("lowers").is_some(),
            "{}",
            target
        );
    }
}

#[test]
fn a_message_pd_and_hvcc_differ_on_is_refused_with_its_own_text_and_the_old_text_stays() {
    for mode in MODES {
        // Pd's bang into `unpack` is the empty list (nothing out); hvcc's `__slice` passes the bang on: refused in
        // hvcc mode, Pd's in the pd modes
        let unpack_bang = [("unpack 0 0 0", [("bang", 0), ("1", 0), ("1", 0)])];
        for (class, msgs) in unpack_bang {
            let p = pt(&three(class, msgs, OutletIdx::new(0)), mode);
            if mode != CompatMode::Hvcc {
                assert_eq!(sig_values(&static_plan(&p)), [1.0, 1.0], "{:?}", mode);
                continue;
            }
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text()
                    .contains("a bang or a symbol, or a list holding one, into `unpack`"),
                "{:?}: {}",
                mode,
                e
            );
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text().contains(&old_text("unpack", 5)),
                "{:?}: {}",
                mode,
                e
            );
        }
        for (class, msgs, why) in [
            // a bang or a list into a right inlet: Pd's float inlet posts an error
            (
                "pack 0 0 0",
                [("bang", 1), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into a right inlet of `pack`",
            ),
            (
                "pack 0 0 0",
                [("3 4", 2), ("1", 0), ("1", 0)],
                "a bang, a list or a symbol into a right inlet of `pack`",
            ),
        ] {
            let p = pt(&three(class, msgs, OutletIdx::new(0)), mode);
            // The pd modes run Pd's `pack` (`Sim::pd_pack`): its float inlet's post, then one output per float.
            if mode != CompatMode::Hvcc {
                let plan = static_plan(&p);
                let got = if msgs[0].0 == "bang" { "bang" } else { "list" };
                let post = plan.root_ops.iter().any(|o| {
                    matches!(o, CtlOp::Print { label, atoms } if label == "error"
                        && atoms.iter().map(|a| match a {
                            MAtom::Sym(s) => s.as_str(),
                            _ => "",
                        }).collect::<Vec<_>>().join(" ")
                            == format!("inlet: expected 'float' but got '{}'", got))
                });
                assert!(post, "{:?} {:?}: {:?}", mode, msgs, plan.root_ops);
                assert_eq!(sig_values(&plan), [1.0, 1.0], "{:?} {:?}", mode, msgs);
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
            let name = class.split(' ').next().unwrap();
            assert!(
                e.text().contains(&old_text(name, 5)),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
        // a bang into the first unpack: in hvcc mode its own refusal, and the public build's first text is the same
        // box's; in the pd modes nothing reaches the `sig~`
        let p = pt(&chain("unpack 0 0", "bang", OutletIdx::new(0)), mode);
        if mode == CompatMode::Hvcc {
            let e = lifted(&p).unwrap_err();
            assert!(
                e.text()
                    .contains("a bang or a symbol, or a list holding one, into `unpack`"),
                "{:?}: {}",
                mode,
                e
            );
            let e = ControlPlan::build(&p).unwrap_err();
            assert!(
                e.text().contains(&old_text("unpack", 2)),
                "{:?}: {}",
                mode,
                e
            );
        } else {
            assert!(sig_values(&static_plan(&p)).is_empty(), "{:?}", mode);
        }
        // a symbol: the static schedule's message box refuses it first, and the public build keeps the old text; in
        // the pd modes a `pack` takes `symbol x` as Pd's `pack` does, its `pack_symbol: wrong type` posted and
        // nothing sent (`1 x` is the lifted build's refusal of the list `1 0` into the `sig~`)
        for msg in ["symbol x", "1 x"] {
            for class in ["unpack 0 0", "pack 0 0"] {
                let p = pt(&chain(class, msg, OutletIdx::new(0)), mode);
                if mode != CompatMode::Hvcc && class == "pack 0 0" && msg == "symbol x" {
                    let plan = static_plan(&p);
                    let posted = plan.root_ops.iter().any(|o| {
                        matches!(o, CtlOp::Print { label, atoms } if label == "error"
                            && atoms.iter().map(|a| match a {
                                MAtom::Sym(s) => s.as_str(),
                                _ => "",
                            }).collect::<Vec<_>>().join(" ") == "pack_symbol: wrong type")
                    });
                    assert!(posted, "{:?} [{}]: {:?}", mode, msg, plan.root_ops);
                    assert!(sig_values(&plan).is_empty(), "{:?} [{}]", mode, msg);
                    continue;
                }
                assert!(lifted(&p).is_err(), "{:?} {} [{}]", mode, class, msg);
                let e = ControlPlan::build(&p).unwrap_err();
                let name = class.split(' ').next().unwrap();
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
}

#[test]
fn a_symbol_or_pointer_slot_keeps_the_old_text() {
    for mode in MODES {
        for (class, name) in [
            ("pack 0 s", "pack"),
            ("pack 0 symbol", "pack"),
            ("unpack 0 s", "unpack"),
            ("unpack s 0", "unpack"),
            ("unpack 0 p", "unpack"),
        ] {
            let p = pt(&chain(class, "1", OutletIdx::new(0)), mode);
            // The pd modes lift an `unpack` symbol slot (simsym_tests.rs): `1` leaves slot 0 of `unpack 0 s`, and
            // into `unpack s 0`'s symbol slot it is Pd's type mismatch.
            if mode != CompatMode::Hvcc && class == "unpack 0 s" {
                assert_eq!(sig_values(&static_plan(&p)), [1.0], "{:?} {}", mode, class);
                continue;
            }
            if mode != CompatMode::Hvcc && class == "unpack s 0" {
                let e = lifted(&p).unwrap_err();
                assert!(
                    e.text().contains(super::PD_UNPACK_TYPE_REFUSAL),
                    "{:?}: {}",
                    mode,
                    e
                );
                let e = ControlPlan::build(&p).unwrap_err();
                assert!(e.text().contains(&old_text(name, 2)), "{:?}: {}", mode, e);
                continue;
            }
            // The pd modes lift a `pack` symbol slot too (Pd's `pack`): its list `1 symbol` into the `sig~` is the
            // lifted build's refusal, and the public build keeps the old text.
            if mode != CompatMode::Hvcc && name == "pack" {
                let e = lifted(&p).unwrap_err();
                assert!(
                    e.text().contains("a list from `pack` into a signal object"),
                    "{:?}: {}",
                    mode,
                    e
                );
                let e = ControlPlan::build(&p).unwrap_err();
                assert!(e.text().contains(&old_text(name, 2)), "{:?}: {}", mode, e);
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
    // hvcc mode: `value` / `v` / `makefilename` (the pd modes lower them before the control layer) and `list
    // fromsymbol` (the pd modes lift Pd's object: simlist_tests.rs)
    for (class, name) in [
        ("list fromsymbol", "list"),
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
fn pack_or_unpack_that_reaches_a_refused_class_moves_no_text() {
    for mode in MODES {
        for class in ["pack 0 0", "unpack 0 0"] {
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
                // The pd modes model a control `line` at load (`pdctlline.rs`): `pack 0 0`'s list `1 0` is a ramp
                // time of 0 (a jump to 1), `unpack 0 0`'s float 1 a jump.
                if refused == "line" && mode != CompatMode::Hvcc {
                    assert_eq!(sig_values(&static_plan(&p)), [1.0], "{:?} {}", mode, class);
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
fn pack_or_unpack_reached_from_a_del_dispatch_folds_in_the_pd_modes_only() {
    for mode in MODES {
        for (class, name) in [("pack 0 0", "pack"), ("unpack 0 0", "unpack")] {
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
                // The dispatch folds the class as the loadbang instant folds `loadbang -> [t b] -> [3( -> class`, or
                // refuses it with the loadbang instant's text (`pack`'s list into a signal object).
                assert_eq!(
                    lifted(&p).map(|pl| pl.expect("engaged").dispatches[0].ops.clone()),
                    lifted(&pt(&chain("t b"), mode)).map(|pl| pl.expect("engaged").root_ops),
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
            assert!(
                e.text().contains(&format!("(inside `{}`, node 3)", name)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn pack_and_unpack_observed_through_print_build_as_before() {
    for mode in MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3 5;\n#X obj 0 0 unpack 0 0;\n#X obj 0 0 pack 0 0;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 2 1 3 1;\n#X connect 3 0 4 0;\n",
            mode,
        );
        assert_eq!(lifted(&p), base(&p));
        assert!(base(&p).unwrap().is_some());
    }
}
