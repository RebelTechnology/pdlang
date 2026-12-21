//! A constant message whose selector is a symbol (`-gain 0.5`) into `route` / `select` with symbol cases on the pd
//! modes' static loadbang schedule ([`super::pd_box_targets_ready`], [`super::pd_sym_case_switch`]): Pd's
//! `route_anything` / `route_list` and `sel1_symbol` / `sel2_symbol` (src/x_connective.c at f009fd8d). The expected
//! prints are libpd's traces of the `tests/cases/symroute.mk` rows of the same shape; a symbol that reaches a box
//! with no method for it keeps a refusal naming that box, or is Pd's post where the schedule models it.
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn build(body: &str, mode: CompatMode) -> Result<ControlPlan, Diag> {
    let p = pt(body, mode);
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
        .map(|o| o.expect("engaged"))
}

fn plan(body: &str, mode: CompatMode) -> ControlPlan {
    build(body, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
}

/// The static schedule's prints as `label: atoms`, in order.
fn prints(ops: &[CtlOp]) -> Vec<String> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Sym(s) => s.clone(),
                        other => format!("{:?}", other),
                    })
                    .collect();
                Some(format!("{}: {}", label, v.join(" ")))
            }
            _ => None,
        })
        .collect()
}

/// `[loadbang] -> [<msg>( -> [<router>]`, outlet i of the router into `[print P<i>]` (`outs` outlets), and an
/// `osc~ 440 -> *~ 1 -> dac~` whose gain outlet 0 sets when `gain` is set.
fn body(msg: &str, router: &str, outs: usize, gain: bool) -> String {
    let mut b = format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 1;\n\
         #X obj 0 0 dac~;\n",
        msg, router
    );
    for i in 0..outs {
        b.push_str(&format!("#X obj 0 0 print P{};\n", i));
    }
    b.push_str(
        "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    for i in 0..outs {
        b.push_str(&format!("#X connect 2 {} {} 0;\n", i, 6 + i));
    }
    if gain {
        b.push_str("#X connect 2 0 4 1;\n");
    }
    b
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn a_symbol_selector_message_into_route_takes_its_case() {
    // `route_anything`: the selector matches a case, the rest of the message leaves its outlet; one the cases do not
    // name leaves by the reject outlet whole.
    for m in PD_MODES {
        let p = plan(
            &body(
                "-gain 0.5 \\, -lo -0.25 \\, -hi 3",
                "route -gain -lo",
                3,
                true,
            ),
            m,
        );
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        assert_eq!(
            prints(&p.root_ops),
            s(&["P0: 0.5", "P1: -0.25", "P2: -hi 3"]),
            "{:?}",
            m
        );
    }
}

#[test]
fn type_and_symbol_cases_in_one_route_are_pds() {
    // libpd's trace of `syr_mix`: the type cases match a list by its type, the symbol cases a selector, a bare
    // selector no case names is rejected whole and a case's empty rest is a bang.
    let msg = "0.3 \\, bang \\, 1 2 \\, -gain 0.5 \\, -mode 4 \\, -other 7 \\, symbol zz \\, -bare \\, -mode";
    let want = s(&[
        "P0: 0.3",
        "P1: bang",
        "P2: 1 2",
        "P3: 0.5",
        "P4: 4",
        "P6: -other 7",
        "P5: symbol zz",
        "P6: -bare",
        "P4: bang",
    ]);
    for m in PD_MODES {
        let p = plan(
            &body(msg, "route float bang list -gain -mode symbol", 7, false),
            m,
        );
        assert_eq!(prints(&p.root_ops), want, "{:?}", m);
    }
}

#[test]
fn a_symbol_led_rest_leaves_route_as_a_message() {
    // `outlet_anything` of the rest when it starts with a symbol: `-mode lin 0.4` leaves as `lin 0.4`.
    for m in PD_MODES {
        let p = plan(
            &body("-mode lin 0.4 \\, -mode exp", "route -mode", 2, false),
            m,
        );
        assert_eq!(
            prints(&p.root_ops),
            s(&["P0: lin 0.4", "P0: exp"]),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_list_led_by_a_symbol_is_matched_by_its_type() {
    // `route_list` with symbol cases: `list -gain 0.5` is a list of two atoms (only a `list` case takes it), the
    // one-symbol `list -gain` a symbol (libpd's trace of `syr_h2`).
    for m in PD_MODES {
        let p = plan(
            &body("list -gain 0.5 \\, list -gain", "route -gain", 2, false),
            m,
        );
        assert_eq!(
            prints(&p.root_ops),
            s(&["P1: list -gain 0.5", "P1: symbol -gain"]),
            "{:?}",
            m
        );
        let p = plan(
            &body(
                "list -gain 0.5 \\, list -gain",
                "route -gain list",
                3,
                false,
            ),
            m,
        );
        assert_eq!(
            prints(&p.root_ops),
            s(&["P1: -gain 0.5", "P2: symbol -gain"]),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_selector_from_dollar_atoms_is_routed() {
    // A list `-gain 0.5` into `[$1 $2(` makes the message `-gain 0.5` (`binbuf_eval`): its selector is a symbol.
    let b = "#X obj 0 0 loadbang;\n#X msg 0 0 list -lo 0.25 \\, list -gain 0.5;\n#X msg 0 0 \\$1 \\$2;\n\
             #X obj 0 0 route -gain -lo;\n#X obj 0 0 print P0;\n#X obj 0 0 print P1;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n";
    for m in PD_MODES {
        let p = plan(b, m);
        assert_eq!(prints(&p.root_ops), s(&["P1: 0.25", "P0: 0.5"]), "{:?}", m);
    }
}

#[test]
fn symbol_messages_into_sel_with_symbol_cases() {
    // `sel2_symbol` / `sel1_symbol`: a case bangs its outlet, a symbol no case names leaves by the reject outlet.
    for m in PD_MODES {
        let p = plan(
            &body(
                "symbol -ramp \\, symbol zz \\, symbol -mode",
                "sel -mode -ramp",
                3,
                false,
            ),
            m,
        );
        assert_eq!(
            prints(&p.root_ops),
            s(&["P1: bang", "P2: symbol zz", "P0: bang"]),
            "{:?}",
            m
        );
        let p = plan(
            &body("symbol zz \\, symbol -mode", "select -mode", 2, false),
            m,
        );
        assert_eq!(
            prints(&p.root_ops),
            s(&["P1: symbol zz", "P0: bang"]),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_selector_sel_has_no_method_for_is_pds_post() {
    // `-mode 4` into `select`: no method for `-mode` (Pd's `pd_defaultanything` post), nothing sent.
    for m in PD_MODES {
        let p = plan(&body("-mode 4", "sel -mode", 2, false), m);
        assert_eq!(
            prints(&p.root_ops),
            s(&["error: select: no method for '-mode'"]),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_rejected_selector_into_f_is_pds_post() {
    // The reject outlet's `-gain 0.5` into `f`: `float: no method for '-gain'` (libpd's trace of the probe).
    let b = "#X obj 0 0 loadbang;\n#X msg 0 0 -gain 0.5;\n#X obj 0 0 route -lo;\n#X obj 0 0 f;\n\
             #X obj 0 0 print P0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n\
             #X connect 3 0 4 0;\n";
    for m in PD_MODES {
        let p = plan(b, m);
        assert_eq!(
            prints(&p.root_ops),
            s(&["error: float: no method for '-gain'"]),
            "{:?}",
            m
        );
    }
}

/// The driver's order of the rewrites the static schedule's build sees: [`drop_plain_inlet_messages_named`], then
/// [`insert_binop_vars`]; the prints of the built plan.
fn driver_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    let (p, _) = drop_plain_inlet_messages_named(&p);
    let p = insert_binop_vars(&p);
    let pl = with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    prints(&pl.root_ops)
}

#[test]
fn a_symbol_into_a_signal_object_is_pds_post() {
    // The `ssg_symosc`, `ssg_symgain` and `ssg_upsym` rows' shapes, with libpd's error lines.
    let osc =
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 0.1;\n\
               #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
               #X connect 3 0 4 0;\n";
    let gain =
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 0.1;\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n";
    let up = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 3;\n#X msg 0 0 symbol x;\n#X obj 0 0 pack s f;\n\
              #X obj 0 0 unpack s f;\n#X obj 0 0 osc~;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n\
              #X obj 0 0 print n;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
              #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
              #X connect 5 1 9 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";
    for m in PD_MODES {
        assert_eq!(
            driver_prints(osc, m),
            s(&["error: osc~: no method for 'symbol'"]),
            "{:?}",
            m
        );
        assert_eq!(
            driver_prints(gain, m),
            s(&["error: inlet: expected 'float' but got 'symbol'"]),
            "{:?}",
            m
        );
        assert_eq!(
            driver_prints(up, m),
            s(&["n: 3", "error: osc~: no method for 'symbol'"]),
            "{:?}",
            m
        );
    }
    // hvcc mode drops the box into the float inlet as hvcc's `sVarf` ignores it: no post.
    assert!(driver_prints(gain, CompatMode::Hvcc).is_empty());
}

#[test]
fn a_symbol_selector_into_a_signal_object_is_pds_post_or_refused() {
    // Straight into `*~ 1`'s float inlet: Pd's `inlet_wrong` post (the `ssg_selgain` row), once the driver's
    // `drop_plain_inlet_messages_named` has re-pointed the box; the gain stays 1.
    let b = "#X obj 0 0 loadbang;\n#X msg 0 0 -gain 0.5;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 1;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n";
    for m in PD_MODES {
        assert_eq!(
            driver_prints(b, m),
            s(&["error: inlet: expected 'float' but got '-gain'"]),
            "{:?}",
            m
        );
    }
    // Through `route`'s reject outlet into `*~`: refused at the route (Pd posts "inlet: expected 'float' but got
    // '-gain'").
    let b = "#X obj 0 0 loadbang;\n#X msg 0 0 -gain 0.5;\n#X obj 0 0 route -lo;\n#X obj 0 0 osc~ 440;\n\
             #X obj 0 0 *~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 4 1;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        let e = build(b, m).expect_err("refused");
        assert!(
            e.text()
                .contains("`route` (node 2): value computation is not modelled"),
            "{:?}: {}",
            m,
            e
        );
        // The build modelling the lifted classes refuses at the route's reject outlet.
        let e = ControlPlan::take_lift_verdict()
            .expect("the lifted build ran")
            .expect_err("refused");
        assert!(
            e.text().contains("a list from `route` into a signal object (Pd spreads it over the object's inlets) is not modelled"),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e =
        build(&body("-gain 0.5", "route -gain", 2, true), CompatMode::Hvcc).expect_err("refused");
    assert!(
        e.text().contains(
            "`route` (node 2): value computation is not modelled by the static loadbang schedule"
        ),
        "{}",
        e
    );
}

#[test]
fn only_a_sel_or_route_with_symbol_cases_takes_the_symbol() {
    use super::{pd_sym_case_switch, HV_SWITCH};
    use crate::control::desugar::USER_CASES_TAG;
    let n = |name: &str, args: &[&str], user: bool| Node {
        index: NodeId::new(0),
        kind: NodeKind::Object,
        name: name.to_string(),
        args: args.iter().map(|a| Arg::Sym(a.to_string())).collect(),
        body: if user {
            vec![USER_CASES_TAG.to_string()]
        } else {
            Vec::new()
        },
    };
    let route = format!("{} route", HV_SWITCH);
    assert!(pd_sym_case_switch(&n(HV_SWITCH, &["-mode", "-ramp"], true)));
    assert!(pd_sym_case_switch(&n(&route, &["bang"], true)));
    // A switchcase of another class's expansion (`swap`'s `bang`, `change`'s `route bang set`).
    assert!(!pd_sym_case_switch(&n(HV_SWITCH, &["bang"], false)));
    assert!(!pd_sym_case_switch(&n(&route, &["bang", "set"], false)));
    // Float cases.
    let mut f = n(HV_SWITCH, &[], true);
    f.args = vec![Arg::Num(1.0)];
    assert!(!pd_sym_case_switch(&f));
}

#[test]
fn the_switchcases_of_a_user_box_alone_are_tagged() {
    // `expand_values` tags the switchcase of the patch's own `route` / `sel`, not the one `change` is made of.
    use crate::control::desugar::{expand_values, USER_CASES_TAG};
    let b = "#X obj 0 0 route -a;\n#X obj 0 0 sel -b;\n#X obj 0 0 change;\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for m in PD_MODES {
        let (p, origin) = expand_values(&pt(b, m), &Default::default()).expect("expands");
        let tagged: Vec<String> = p
            .nodes
            .iter()
            .filter(|n| n.body.first().map(String::as_str) == Some(USER_CASES_TAG))
            .map(|n| origin[&n.index.untyped()].1.clone())
            .collect();
        assert_eq!(
            tagged,
            vec!["route".to_string(), "sel".to_string()],
            "{:?}",
            m
        );
    }
}
