//! `list store`'s `send` in the libpd / pdlang modes into receives that feed other objects than `print`: Pd's
//! synchronous `list_store_send` (`pd_list` on what the name is bound to, src/x_list.c), on the static loadbang
//! schedule, the timed path and the run-time queue. Expected lines are libpd 0.56-5's (tests/cases/lssend.mk).
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(v) => format!("{}", v),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The static schedule's prints `label: atoms`, in order (the build that models scheduled dispatches: a `delay`'s
/// send is folded at its instant).
fn prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build_mode_lift(&pt(body, mode), false, true)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("a control plan");
    plan.all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms.iter().map(atom_text).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// A loadbang's `t b b`: `[3 4(` into the store's right inlet, then `[send foo(` into its left; `[r foo] -> [print A]`
/// and a later `[r foo] -> [+ 1] -> [print B]`, nothing out of the store's outlets.
const TWO_RECEIVES: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n#X msg 20 80 3 4;\n\
    #X msg 20 110 send foo;\n#X obj 20 140 list store;\n#X obj 20 170 r foo;\n#X obj 20 200 r foo;\n\
    #X obj 20 230 + 1;\n#X obj 20 260 print A;\n#X obj 20 290 print B;\n#X connect 0 0 1 0;\n\
    #X connect 1 1 2 0;\n#X connect 2 0 4 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n\
    #X connect 5 0 8 0;\n#X connect 6 0 7 0;\n#X connect 7 0 9 0;\n";

/// Both receives take the stored list at once, the later-created one first (Pd's bind order): `+ 1` of the list
/// `3 4` is 3 + 4.
#[test]
#[ignore = "the static schedule observes a `list store` with no outlet wire only once `observable_values` follows its `send` names"]
fn static_send_into_two_receives_in_bind_order() {
    for mode in PD_MODES {
        assert_eq!(prints(TWO_RECEIVES, mode), ["B: 7", "A: 3 4"], "{:?}", mode);
    }
    let e = ControlPlan::build(&pt(TWO_RECEIVES, CompatMode::Hvcc)).expect_err("hvcc refuses");
    assert!(
        e.contains("value computation is not modelled"),
        "hvcc: {}",
        e
    );
}

/// The list stored at load, `[send foo(` after a `delay 5`: `[r foo] -> [+ 1] -> [print B]` prints at that instant.
#[test]
#[ignore = "the static schedule observes a `list store` with no outlet wire only once `observable_values` follows its `send` names"]
fn delayed_send_into_a_receive() {
    let body = "#X obj 20 20 loadbang;\n#X msg 20 50 3 4;\n#X obj 20 80 delay 5;\n#X msg 20 110 send foo;\n\
                #X obj 20 140 list store;\n#X obj 20 170 r foo;\n#X obj 20 200 + 1;\n#X obj 20 230 print B;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 4 1;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        assert_eq!(prints(body, mode), ["B: 7"], "{:?}", mode);
    }
}

/// The `send` names a pd-mode `list store` can reach are known when only constant message boxes feed its left inlet;
/// a `$1` box, or any other object into it, makes them run-time names. hvcc mode knows none.
#[test]
fn send_names_known_before_the_run() {
    let store = |left: &str| {
        format!(
            "#X obj 20 20 loadbang;\n#X msg 20 50 {};\n#X obj 20 80 list store 1;\n#X obj 20 110 r foo;\n\
             #X obj 20 140 print A;\n#X msg 20 170 bang;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
            left
        )
    };
    for mode in PD_MODES {
        let p = pt(&store("send foo"), mode);
        assert_eq!(
            super::super::msg::pd_list_store_sends_known(&p),
            Some(vec!["foo".to_string()])
        );
        let p = pt(&store("send \\$1"), mode);
        assert_eq!(super::super::msg::pd_list_store_sends_known(&p), None);
        let p = pt(&store("send foo 3"), mode);
        assert_eq!(super::super::msg::pd_list_store_sends_known(&p), None);
    }
    let p = pt(&store("send foo"), CompatMode::Hvcc);
    assert_eq!(super::super::msg::pd_list_store_sends_known(&p), None);
}

/// On the run-time queue a pd-mode `list store` takes the list method and `send` only: another method, a `send` to a
/// name nothing is bound to and a right inlet fed by another object than a constant message box are refused with
/// the queue's own reason.
#[test]
fn queue_refuses_what_it_does_not_model() {
    let body = |left: &str, right_src: &str| {
        format!(
            "#X obj 20 20 r go @hv_event;\n#X obj 20 50 t b b;\n#X {};\n#X msg 20 110 {};\n\
             #X obj 20 140 list store;\n#X obj 20 170 print L;\n#X obj 20 200 r foo;\n#X obj 20 230 print A;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 4 1;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n",
            right_src, left
        )
    };
    let refused = |b: &str, why: &str| {
        for mode in PD_MODES {
            let e = build_queue(&pt(b, mode)).map(|_| ()).expect_err("refused");
            assert!(
                e.contains(super::super::qsim::PD_LSTORE_QUEUE_REFUSAL) && e.contains(why),
                "{:?}: {}",
                mode,
                e
            );
        }
    };
    refused(&body("get 0", "msg 20 80 3 4"), "the `get` method");
    refused(
        &body("send bar", "msg 20 80 3 4"),
        "\"bar: no such object\"",
    );
    refused(
        &body("send foo", "obj 20 80 f 3"),
        "a message other than a message box's constant atoms",
    );
    for mode in PD_MODES {
        assert!(build_queue(&pt(&body("send foo", "msg 20 80 3 4"), mode)).is_ok());
    }
}

/// A `print` whose label is the `send` name binds nothing: `[send lsr(` reaches `[r lsr] -> [print lsr]`.
#[test]
fn a_print_labelled_with_the_name_binds_nothing() {
    let body = "#X obj 20 20 loadbang;\n#X msg 20 50 send lsr;\n#X obj 20 80 list store 1 2 3;\n\
                #X obj 20 110 print ls;\n#X obj 20 140 r lsr;\n#X obj 20 170 print lsr;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    for mode in PD_MODES {
        assert_eq!(prints(body, mode), ["lsr: 1 2 3"], "{:?}", mode);
    }
}
