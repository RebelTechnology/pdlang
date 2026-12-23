use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

fn plan(pd: &str) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
}

/// The STATIC path alone (it gives its own diagnostics, also for shapes the
/// timed path lowers).
fn plan_static(pd: &str) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build_mode(&parse_patch(pd).expect("parses"), false)
}

const TEST_LINE: &str = "#N canvas 446 209 231 190 10;\n\
        #X obj 14 9 loadbang;\n#X obj 14 129 line~;\n#X obj 14 152 dac~ 1;\n\
        #X obj 93 73 del 500;\n#X msg 14 73 1 2000;\n#X obj 14 33 t a a a a;\n\
        #X msg 63 73 0;\n#X obj 147 73 del 750;\n#X msg 93 95 1 500;\n#X msg 147 95 1;\n\
        #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 3 0 8 0;\n#X connect 4 0 1 0;\n\
        #X connect 5 0 4 0;\n#X connect 5 1 6 0;\n#X connect 5 2 3 0;\n#X connect 5 3 7 0;\n\
        #X connect 6 0 1 0;\n#X connect 7 0 9 0;\n#X connect 8 0 1 0;\n#X connect 9 0 1 0;\n";

/// test-line.pd: `t a a a a` fires right to left: del 750, del 500, [0(,
/// [1 2000( (DESIGN-control section 1, generated C).
#[test]
fn test_line_schedule_trigger_order_and_del_sums() {
    let p = plan(TEST_LINE).unwrap().unwrap();
    assert_eq!(
        p.root_ops,
        vec![
            CtlOp::LineJump {
                node: NodeId::new(1),
                v: 0.0
            },
            CtlOp::LineRamp {
                node: NodeId::new(1),
                v: 1.0,
                ms: 2000.0
            }
        ]
    );
    assert_eq!(p.dispatches.len(), 2);
    assert_eq!(
        p.dispatches[0].del_node,
        NodeId::new(7),
        "del 750 first (outlet 3)"
    );
    assert_eq!(p.dispatches[0].dfs, 0);
    assert_eq!(p.dispatches[1].del_node, NodeId::new(3));
    assert_eq!(p.dispatches[1].dfs, 1);
    assert_eq!(
        p.dispatches[0].ops,
        vec![CtlOp::LineJump {
            node: NodeId::new(1),
            v: 1.0
        }]
    );
    assert_eq!(
        p.dispatches[1].ops,
        vec![CtlOp::LineRamp {
            node: NodeId::new(1),
            v: 1.0,
            ms: 500.0
        }]
    );
    // The model's event list (DESIGN-control section 3): 24000, 36000 @48k;
    // 22050, 33075 @44.1k.
    let (ts, ord) = p.order_at(48000.0);
    assert_eq!(ts, vec![36000, 24000]);
    assert_eq!(ord, vec![1, 0]);
    let (ts, _) = p.order_at(44100.0);
    assert_eq!(ts, vec![33075, 22050]);
}

/// p2: a depth-2 chain `del 10 -> t b b b -> {del 0, del 20, msg}`; the del 0
/// bang is queued AFTER the synchronous msg of the same instant, and the
/// chain offsets sum.
#[test]
fn depth2_chain_and_del0_order() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 del 10;\n\
            #X obj 10 70 t b b b;\n#X msg 10 100 -0.3 10;\n#X obj 80 100 del 0;\n\
            #X msg 80 130 0.6 1.3333;\n#X obj 150 100 del 20;\n#X msg 150 130 0.125;\n\
            #X obj 10 160 line~;\n#X obj 10 190 dac~ 1;\n#X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 6 0;\n#X connect 2 2 4 0;\n\
            #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 3 0 8 0;\n#X connect 5 0 8 0;\n\
            #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert!(p.root_ops.is_empty());
    assert_eq!(p.dispatches.len(), 3);
    assert_eq!(p.dispatches[0].parent, None);
    assert_eq!(
        p.dispatches[1].del_node,
        NodeId::new(4),
        "del 0 (outlet 2) scheduled first"
    );
    assert_eq!(p.dispatches[1].parent, Some(0));
    assert_eq!(p.dispatches[2].del_node, NodeId::new(6));
    assert_eq!(p.dispatches[2].parent, Some(0));
    let (ts, ord) = p.order_at(48000.0);
    assert_eq!(ts, vec![480, 480, 1440]);
    assert_eq!(
        ord,
        vec![0, 1, 2],
        "del 10 instant, then its del 0, then del 20"
    );
}

/// `$N`, a float into del's left inlet (sets the delay), and `stop`.
#[test]
fn dollar_del_float_and_stop() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.6 125;\n\
            #X obj 10 70 t a a;\n#X msg 10 100 \\$1 \\$2;\n#X msg 80 100 \\$2;\n\
            #X obj 80 130 del 900;\n#X msg 80 160 stop;\n#X obj 10 200 line~;\n\
            #X obj 10 230 dac~ 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
            #X connect 3 0 7 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";
    let p = plan(pd).unwrap().unwrap();
    let v06 = c_float_literal(0.6);
    assert_eq!(
        p.root_ops,
        vec![CtlOp::LineRamp {
            node: NodeId::new(7),
            v: v06,
            ms: 125.0
        }]
    );
    assert_eq!(p.dispatches.len(), 1);
    assert_eq!(p.dispatches[0].ms, 125.0, "the float $2 set the del time");
    assert_eq!(
        p.dispatches[0].ops,
        vec![CtlOp::LineStop {
            node: NodeId::new(7)
        }]
    );
}

/// A re-triggered del (clear) keeps only its last scheduling (p7).
#[test]
fn retrigger_clears() {
    let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
            #X msg 10 70 50;\n#X obj 10 100 del 100;\n#X msg 10 130 1 20;\n#X obj 10 160 line~;\n\
            #X obj 10 190 dac~ 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n\
            #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(p.dispatches.len(), 1);
    assert_eq!(p.dispatches[0].ms, 50.0);
    assert_eq!(
        p.dispatches[0].dfs, 1,
        "the cancelled first bang kept rank 0"
    );
}

#[test]
fn literals_round_like_c() {
    assert_eq!(c_float_literal(0.6), 0.6f32);
    assert_eq!(c_float_literal(1.3333), 1.3333f32);
    assert_eq!(c_float_literal(-440.0), -440.0f32);
    assert_eq!(phasor_phase_bits(0.25), 0x4000_0000);
    assert_eq!(phasor_phase_bits(-0.75), 0x4000_0000);
    // hvcc's C is undefined at 1.0 and for a NaN: phase 0
    assert_eq!(phasor_phase_bits(1.0), 0);
    assert_eq!(phasor_phase_bits(f32::NAN), 0);
    assert_eq!(ms2samples(7.3, 48000.0), 350);
    assert_eq!(ms2samples(-5.0, 48000.0), 0);
}

#[test]
fn non_control_patch_is_not_engaged() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n";
    assert_eq!(plan(pd).unwrap(), None);
}

/// Every section-5 shape is a hard error naming the cause.
#[test]
fn section5_hard_errors() {
    let head = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 160 line~;\n\
                    #X obj 10 190 dac~ 1;\n#X connect 1 0 2 0;\n";
    // The STATIC path's own diagnostics; the public build lowers several of these
    // line~-fed shapes on the run-time queue (their corpus-errors twins are retired, MATCH hvcc).
    let err = |extra: &str| plan_static(&format!("{}{}", head, extra)).unwrap_err();
    // value object: `f` into a queue-driven line~ lowers on the queue (= retired rows
    // herr35_h02_value_f / qe1_float_obj, MATCH hvcc); so does a metro (= herr35_h01_metro)
    let ok = |extra: &str| {
        plan(&format!("{}{}", head, extra))
            .unwrap()
            .unwrap()
            .queue
            .is_some()
    };
    assert!(ok(
        "#X obj 50 50 f 3;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n"
    ));
    assert!(ok(
        "#X obj 50 50 metro 100;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n"
    ));
    // control out (`print` is lowered; `s` is an internal
    // bus; `outlet` keeps the refusal)
    let e = err("#X obj 50 50 outlet;\n#X connect 0 0 3 0;\n");
    assert!(e.text().contains("control output"), "{}", e);
    // host input
    let e = err("#X obj 50 50 r foo;\n#X connect 3 0 1 0;\n");
    assert!(e.text().contains("host input"), "{}", e);
    // a signal read by control
    let e = err("#X obj 50 50 env~;\n#X connect 2 0 3 0;\n");
    assert!(e.text().contains("reads a signal"), "{}", e);
    let e = err("#X msg 50 50 1;\n#X connect 1 0 3 0;\n");
    assert!(e.text().contains("reads a signal"), "{}", e);
    // tables
    let e = err("#X obj 50 50 tabread t;\n");
    assert!(e.text().contains("tables"), "{}", e);
    // symbol other than stop
    let e = err("#X msg 50 50 set 3;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
    assert!(e.text().contains("symbols other than `stop`"), "{}", e);
    // control fan-out (lowered in file order; a binop reached
    // from a del dispatch keeps a refusal)
    let e = err(
        "#X obj 50 50 del 5;\n#X obj 50 80 + 1;\n#X connect 0 0 3 0;\n\
                     #X connect 3 0 4 0;\n#X connect 3 0 1 0;\n",
    );
    assert!(
        e.text().contains("binop reached from a scheduled del bang"),
        "{}",
        e
    );
    // > 1 loadbang (lowered in hvcc's order; a priority arg is ordered as hvcc
    // orders it)
    assert!(plan_static(&format!("{}{}", head, "#X obj 50 50 loadbang 3;\n")).is_ok());
    // self-retriggering del
    let e = err(
        "#X obj 50 50 del 10;\n#X obj 50 80 t b b;\n#X connect 0 0 3 0;\n\
                     #X connect 3 0 4 0;\n#X connect 4 0 3 0;\n#X connect 4 1 1 0;\n",
    );
    assert!(e.text().contains("self-retriggering"), "{}", e);
    // message into a signal-only object (osc~ / sig~ take
    // schedule messages, so the example target is abs~)
    let e = err("#X obj 50 50 abs~;\n#X msg 50 80 3;\n#X connect 0 0 4 0;\n\
                     #X connect 4 0 3 0;\n");
    assert!(
        e.text().contains("signal-only") && e.text().contains("`msg`"),
        "{}",
        e
    );
    // message box with a comma
    let e = err("#X msg 50 50 1 \\, 2;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
    assert!(e.text().contains("`,`"), "{}", e);
    // $N beyond the message
    let e = err("#X msg 50 50 \\$2;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
    assert!(e.text().contains("beyond"), "{}", e);
    // $0
    let e = err("#X msg 50 50 \\$0;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
    assert!(e.text().contains("$0"), "{}", e);
    // bng with a receive name / with an input
    let e = err("#X obj 50 50 bng 15 250 50 0 empty foo empty 17 7 0 10 -1 -1 -1;\n");
    assert!(e.text().contains("send/receive"), "{}", e);
    let e = err(
        "#X obj 50 50 bng 15 250 50 0 empty empty empty 17 7 0 10 -1 -1 -1;\n\
             #X connect 0 0 3 0;\n",
    );
    assert!(e.text().contains("with an input"), "{}", e);
    // trigger cast s / line~ args / del units
    let e = err("#X obj 50 50 t s;\n#X connect 0 0 3 0;\n");
    assert!(e.text().contains("trigger cast"), "{}", e);
    let e = plan(&head.replace("line~;", "line~ 3;")).unwrap_err();
    assert!(e.text().contains("line~ creation"), "{}", e);
    let e = err("#X obj 50 50 del 1 2 msec;\n#X connect 0 0 3 0;\n");
    assert!(e.text().contains("time units"), "{}", e);
    // phasor~ phase that wraps to exactly 1.0 (UB in C): hvcc mode lowers it as phase 0
    let p = plan(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 phasor~ 5;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
    )
    .unwrap()
    .unwrap();
    assert!(p.root_ops.contains(&CtlOp::PhasorPhase {
        node: NodeId::new(2),
        phase: 0
    }));
    // a message into the frequency inlet of a signal-rate phasor~
    let e = plan(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X obj 0 0 osc~ 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 4 0 2 0;\n#X connect 2 0 3 0;\n",
    )
    .unwrap_err();
    assert!(e.text().contains("signal-rate phasor~"), "{}", e);
}

/// `t b b b` fires right to left: [0.5( -> sig~, [550( -> osc~
/// frequency, [0.125( -> osc~ phase, all at the loadbang instant.
#[test]
fn sig_osc_ops_in_trigger_order() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n\
            #X msg 0 0 0.5;\n#X msg 0 0 550;\n#X msg 0 0 0.125;\n#X obj 0 0 sig~;\n\
            #X obj 0 0 osc~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n\
            #X connect 1 1 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 5 0;\n#X connect 3 0 6 0;\n\
            #X connect 4 0 6 1;\n#X connect 6 0 7 0;\n#X connect 5 0 7 1;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(
        p.root_ops,
        vec![
            CtlOp::SigSet {
                node: NodeId::new(5),
                v: 0.5
            },
            CtlOp::PhasorFreq {
                node: NodeId::new(6),
                f: 550.0
            },
            CtlOp::PhasorPhase {
                node: NodeId::new(6),
                phase: 0x2000_0000
            },
        ]
    );
    assert_eq!(p.oscs, vec![NodeId::new(6)]);
    assert_eq!(p.sigs, vec![(NodeId::new(5), 0.0)]);
    assert!(p.phasors.is_empty());
}

/// test-print.pd verbatim — bare `t` (= `t b b`), `t a a`, `t f f`,
/// a `symbol dog` message and two labels, in hvcc's golden order.
#[test]
fn print_test_print_order_and_atoms() {
    let pd = "#N canvas 231 101 279 228 10;\n#X obj 33 124 t;\n#X obj 61 124 t b b;\n\
            #X obj 33 32 loadbang;\n#X obj 182 179 print B;\n#X obj 33 178 print A;\n\
            #X obj 106 125 t a a;\n#X msg 155 93 0.5;\n#X obj 155 124 t f f;\n\
            #X msg 76 94 symbol dog;\n#X obj 33 54 t b b b b;\n#X connect 0 0 4 0;\n\
            #X connect 0 1 3 0;\n#X connect 1 0 4 0;\n#X connect 1 1 3 0;\n#X connect 2 0 9 0;\n\
            #X connect 5 0 4 0;\n#X connect 5 1 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 4 0;\n\
            #X connect 7 1 3 0;\n#X connect 8 0 5 0;\n#X connect 9 0 0 0;\n#X connect 9 1 1 0;\n\
            #X connect 9 2 8 0;\n#X connect 9 3 6 0;\n";
    let p = plan(pd).unwrap().unwrap();
    let pr = |l: &str, a: Vec<MAtom>| CtlOp::Print {
        label: l.to_string(),
        atoms: a,
    };
    let dog = || vec![MAtom::Sym("symbol".into()), MAtom::Sym("dog".into())];
    assert_eq!(
        p.root_ops,
        vec![
            pr("B", vec![MAtom::F(0.5)]),
            pr("A", vec![MAtom::F(0.5)]),
            pr("B", dog()),
            pr("A", dog()),
            pr("B", vec![MAtom::Bang]),
            pr("A", vec![MAtom::Bang]),
            pr("B", vec![MAtom::Bang]),
            pr("A", vec![MAtom::Bang]),
        ]
    );
    assert!(p.dispatches.is_empty());
}

/// Default label, raw-text label, `$N` substitution of a symbol,
/// the naked `$` symbol, `t f` dropping a symbol, `stop` printed as a symbol.
#[test]
fn print_labels_dollars_and_casts() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n\
            #X msg 0 0 0.25 dog;\n#X msg 0 0 \\$2 \\$1 $;\n#X obj 0 0 print;\n#X msg 0 0 symbol zz;\n\
            #X obj 0 0 t f a;\n#X obj 0 0 print 1.50;\n#X msg 0 0 stop;\n#X connect 0 0 1 0;\n\
            #X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 1 1 5 0;\n\
            #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 1 7 0;\n#X connect 1 0 8 0;\n\
            #X connect 8 0 4 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(
        p.root_ops,
        vec![
            CtlOp::Print {
                label: "print".into(),
                atoms: vec![
                    MAtom::Sym("dog".into()),
                    MAtom::F(0.25),
                    MAtom::Sym("$".into())
                ]
            },
            CtlOp::Print {
                label: "1.50".into(),
                atoms: vec![MAtom::Sym("symbol".into()), MAtom::Sym("zz".into())]
            },
            CtlOp::Print {
                label: "print".into(),
                atoms: vec![MAtom::Stop]
            },
        ],
        "t f a: `a` (outlet 1) first, then `f` drops the symbol message"
    );
}

/// A bare `t` is `t b b` (PdTriggerObject.py:40-42).
#[test]
fn bare_trigger_is_t_b_b() {
    let n = crate::pdparse::parse_patch_hvcc("#N canvas 0 0 1 1 10;\n#X obj 0 0 t;\n")
        .unwrap()
        .nodes[0]
        .clone();
    assert_eq!(trigger_casts(&n).unwrap(), vec![Cast::B, Cast::B]);
}

/// The refusals that stay — a symbol that can reach a non-print
/// target, a print fed from a del dispatch, a label with `$`, and every
/// pre-existing diagnostic text unchanged.
#[test]
fn print_refusals() {
    let head = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n";
    // symbol into a t whose other outlet reaches line~: line~ is a queue target and ignores
    // a symbol (sLine_onMessage), so the patch lowers on the queue (= retired row herr39_e03, MATCH hvcc)
    let q = plan(&format!(
        "{}#X msg 0 0 symbol a;\n#X obj 0 0 t a a;\n#X obj 0 0 print;\n#X obj 0 0 line~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 2 1 4 0;\n#X connect 4 0 5 0;\n",
        head
    ))
    .unwrap()
    .unwrap();
    assert!(q.queue.is_some());
    // print reached from a del dispatch: the static path refuses it in every mode (a control-only patch then takes
    // the timed path); in libpd / pdlang mode the build a patch no route takes gets prints it as an op of the
    // dispatch (the del bang below also sets a `*~` gain, which keeps the patch off the timed path)
    let del_print = format!(
        "{}#X obj 0 0 del 10;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        head
    );
    let e = plan_static(&del_print).unwrap_err();
    assert!(
        e.text().contains("reached from a scheduled del bang"),
        "{}",
        e
    );
    let del_gain = format!(
        "{}#X obj 0 0 del 10;\n#X obj 0 0 print;\n#X msg 0 0 0.5;\n#X obj 0 0 osc~ 220;\n#X obj 0 0 *~;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 3 0 5 1;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
        head
    );
    let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&del_gain).expect("parses")))
        .unwrap_err();
    assert!(
        e.text().contains("reached from a scheduled del bang"),
        "{}",
        e
    );
    for mode in [
        crate::pdparse::CompatMode::Libpd,
        crate::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = parse_patch(&del_print).expect("parses");
        p.compat = mode;
        let e = ControlPlan::build_mode(&p, false).unwrap_err();
        assert!(
            e.text().contains("reached from a scheduled del bang"),
            "{}",
            e
        );
        let plan = ControlPlan::build(&p).expect("lowers").expect("engaged");
        assert!(plan.timed.is_some(), "{:?}: keeps the timed path", mode);
        let mut p = parse_patch(&del_gain).expect("parses");
        p.compat = mode;
        let p = insert_binop_vars(&p);
        let plan = ControlPlan::build(&p).expect("lowers").expect("engaged");
        assert!(plan.queue.is_none() && plan.timed.is_none(), "{:?}", mode);
        assert_eq!(plan.dispatches.len(), 1, "{:?}", mode);
        let prints: Vec<&CtlOp> = plan.dispatches[0]
            .ops
            .iter()
            .filter(|o| matches!(o, CtlOp::Print { .. }))
            .collect();
        assert_eq!(
            prints,
            vec![&CtlOp::Print {
                label: "print".to_string(),
                atoms: vec![MAtom::Bang],
            }],
            "{:?}",
            mode
        );
    }
    // a `$` in the label
    let e = plan(&format!(
        "{}#X obj 0 0 print \\$0-x;\n#X connect 0 0 1 0;\n",
        head
    ))
    .unwrap_err();
    assert!(e.text().contains("print label"), "{}", e);
    // an unconnected symbol message box keeps its refusal
    let e = plan(&format!(
        "{}#X msg 0 0 hello;\n#X obj 0 0 print;\n#X connect 0 0 2 0;\n",
        head
    ))
    .unwrap_err();
    assert!(e.text().contains("symbols other than `stop`"), "{}", e);
}

/// hvcc's width suffix (`, f N`) is stripped (test-width.pd).
#[test]
fn width_suffix_is_ignored() {
    let pd = "#N canvas 447 194 167 93 10;\n#X obj 15 10 loadbang, f 13;\n\
            #X obj 15 56 print, f 10;\n#X msg 15 33 hello, f 9;\n#X connect 0 0 2 0;\n\
            #X connect 2 0 1 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(
        p.root_ops,
        vec![CtlOp::Print {
            label: "print".into(),
            atoms: vec![MAtom::Sym("hello".into())]
        }]
    );
}

#[test]
fn binop_eval_matches_hvcc_c() {
    use BinOp::*;
    assert_eq!(binop_eval(Add, 5.0, 7.0).unwrap(), 12.0);
    assert_eq!(binop_eval(Sub, 5.0, 7.0).unwrap(), -2.0);
    assert_eq!(binop_eval(Mul, 5.0, 7.0).unwrap(), 35.0);
    assert_eq!(binop_eval(Div, 5.0, 7.0).unwrap(), 5.0f32 / 7.0f32);
    assert_eq!(binop_eval(Div, 5.0, 0.0).unwrap(), 0.0); // (k!=0)?f/k:0
    assert_eq!(binop_eval(IntDiv, 13.0, 4.0).unwrap(), 3.0); // (int)13/(int)4
    assert_eq!(binop_eval(IntDiv, 13.0, 0.0).unwrap(), 0.0); // ik==0 -> 0
                                                             // NaN result is refused (sign/payload target-defined)
    assert!(binop_eval(Mul, f32::INFINITY, 0.0).is_err());
    // out-of-range float -> int is UB -> refused
    assert!(binop_eval(IntDiv, 3e9, 2.0).is_err());
}

/// Fan-out from one outlet fires its receivers in `#X connect` FILE order
/// (hvcc's order). loadbang -> msg3 (file-first) then two prints on msg 2's
/// own fan-out (Y before X before the plain one).
#[test]
fn fanout_is_connect_file_order() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X msg 0 0 1;\n\
            #X msg 0 0 2;\n#X obj 0 0 print;\n#X obj 0 0 print X;\n#X obj 0 0 print Y;\n\
            #X connect 0 0 3 0;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 4 0;\n\
            #X connect 2 0 4 0;\n#X connect 3 0 6 0;\n#X connect 3 0 5 0;\n#X connect 3 0 4 0;\n";
    let p = plan(pd).unwrap().unwrap();
    let labels: Vec<(String, f32)> = p
        .root_ops
        .iter()
        .map(|o| match o {
            CtlOp::Print { label, atoms } => match atoms[..] {
                [MAtom::F(v)] => (label.clone(), v),
                _ => panic!("float atom"),
            },
            _ => panic!("print"),
        })
        .collect();
    // loadbang outlet fans out in file order 3,1,2; the receiver of a msg
    // box is its own fan-out — but each msg box forwards to its targets, so
    // msg 3's and msg 2's prints interleave as hvcc emits them. Verified
    // line-exact against hvcc by the compliance suite's row
    // ctlprobe-f1_fanout_msgs-hvcc (tests/cases/ctlprobe.mk).
    assert_eq!(
        labels,
        vec![
            ("Y".into(), 2.0),
            ("X".into(), 2.0),
            ("print".into(), 2.0),
            ("print".into(), 3.0),
            ("print".into(), 1.0),
        ]
    );
}

/// A list `a b` into a stateful binop's left inlet: right := b, then output
/// op(a, b) (cBinop_onMessage: `if (msg_isFloat(m,1)) o->k = msg_getFloat(m,1)`).
#[test]
fn binop_list_split_and_cold_store() {
    // stateful + : right inlet connected. msg `5 7` -> + -> 12; then a lone
    // `2` into the left inlet reuses the stored 7 -> 9.
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n\
            #X msg 0 0 5 7;\n#X msg 0 0 2;\n#X obj 0 0 + 0;\n#X obj 0 0 print;\n\
            #X msg 0 0 1;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
            #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 4 1;\n";
    // node 6 (an unfired msg `1`) wires the right inlet, so + is the stateful
    // form; its own box never fires (no loadbang edge).
    let p = plan(pd).unwrap().unwrap();
    let vals: Vec<f32> = p
        .root_ops
        .iter()
        .map(|o| match o {
            CtlOp::Print { atoms, .. } => match atoms[..] {
                [MAtom::F(v)] => v,
                _ => panic!(),
            },
            _ => panic!(),
        })
        .collect();
    assert_eq!(vals, vec![12.0, 9.0]);
}

/// The constant `_k` form (right inlet NOT connected): a list `5 7` uses 7
/// as the operand but does NOT store it; a later lone float reuses the
/// creation arg. `+ 4` with `5 7` -> 12, then `2` -> 6.
#[test]
fn binop_k_form_does_not_store_list() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n\
            #X msg 0 0 5 7;\n#X msg 0 0 2;\n#X obj 0 0 + 4;\n#X obj 0 0 print;\n\
            #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n\
            #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let p = plan(pd).unwrap().unwrap();
    let vals: Vec<f32> = p
        .root_ops
        .iter()
        .map(|o| match o {
            CtlOp::Print { atoms, .. } => match atoms[..] {
                [MAtom::F(v)] => v,
                _ => panic!(),
            },
            _ => panic!(),
        })
        .collect();
    assert_eq!(vals, vec![12.0, 6.0]);
}

#[test]
fn b34_nonfinite_arg_refused_and_overflow_ok() {
    use crate::pdparse::{check_nonfinite_args, is_nonfinite_text, CompatMode};
    assert!(is_nonfinite_text("inf") && is_nonfinite_text("-NaN") && is_nonfinite_text("Infinity"));
    assert!(!is_nonfinite_text("1e39") && !is_nonfinite_text("info"));
    let text = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ inf;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n";
    let p = parse_patch(text).unwrap();
    let e = check_nonfinite_args(&p).unwrap_err();
    assert!(
        e.text().contains("sig~") && e.text().contains("inf"),
        "{}",
        e
    );
    // The pd modes read `inf` as a symbol (Pd's `binbuf_text`): no text is recorded and none is refused.
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (mut p, _) = crate::pdtree::load_patch_file_mode("t.pd", text, mode).unwrap();
        p.compat = mode;
        assert!(p.nonfinite_args.is_empty(), "{:?}", mode);
        assert_eq!(p.nodes[0].args, vec![Arg::Sym("inf".into())], "{:?}", mode);
        assert!(check_nonfinite_args(&p).is_ok(), "{:?}", mode);
    }
    // overflow stays a number (accepted)
    let p = parse_patch(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1e39;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n",
    )
    .unwrap();
    assert!(check_nonfinite_args(&p).is_ok());
    // a label arg (print) is a string, not refused
    let p = parse_patch(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print nan;\n\
             #X connect 0 0 1 0;\n",
    )
    .unwrap();
    assert!(check_nonfinite_args(&p).is_ok());
}

#[test]
fn empty_and_hanging_binop_are_control_only() {
    use crate::control::is_control_only;
    use crate::pdparse::parse_patch;
    let empty = parse_patch("#N canvas 0 0 1 1 10;\n").unwrap();
    assert!(is_control_only(&empty));
    // test-hanging_binop: loadbang -> t a a a -> unconnected `+` objects
    let p = parse_patch(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print;\n#X obj 0 0 +;\n\
             #X obj 0 0 +;\n#X msg 0 0 1;\n#X obj 0 0 t a a a;\n#X connect 0 0 4 0;\n\
             #X connect 2 0 1 0;\n#X connect 3 0 1 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 1;\n",
    )
    .unwrap();
    assert!(is_control_only(&p));
}

fn prints(p: &ControlPlan) -> Vec<String> {
    p.root_ops
        .iter()
        .map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let a: Vec<String> = atoms
                    .iter()
                    .map(|x| match x {
                        MAtom::F(v) => format!("{}", v),
                        MAtom::Bang => "bang".into(),
                        MAtom::Stop => "stop".into(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect();
                format!("{}: {}", label, a.join(" "))
            }
            other => panic!("not a print: {:?}", other),
        })
        .collect()
}

/// hvcc's PdMessageObject split: local parts by `\,`, remote by `\;`, empty
/// parts dropped, a LEADING `\;` leaves the first part local (quirk kept).
#[test]
fn split_msg_matches_pd2hv() {
    let n = |body: &str| Node {
        index: NodeId::new(0),
        kind: NodeKind::Placeholder,
        name: "msg".into(),
        args: vec![],
        body: body.split_whitespace().map(|t| t.to_string()).collect(),
    };
    let s = split_msg(&n("_ \\; bla 1 \\; die \\$1 2 \\; blub 4 \\, \\$2 1")).unwrap();
    assert_eq!(s.local, vec![vec!["_".to_string()]]);
    assert_eq!(s.remote.len(), 3);
    assert_eq!(s.remote[2].0, "blub");
    assert_eq!(s.remote[2].1.join(" "), "4 \\, $2 1");
    let s = split_msg(&n("message 1 \\, message 2 \\;")).unwrap();
    assert_eq!(s.local.len(), 2);
    assert!(s.remote.is_empty());
    let s = split_msg(&n("\\; x 1")).unwrap();
    assert_eq!(s.local, vec![vec!["x".to_string(), "1".to_string()]]);
    assert!(split_msg(&n("a \\; \\; b 1")).is_err());
}

/// `,` parts are sent one after another, each with its own `$N`.
#[test]
fn comma_parts_in_order_with_dollars() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3 4;\n\
            #X msg 0 0 \\$2 \\$1 \\, sym \\$1 \\, \\$1 \\$2 \\$1;\n#X obj 0 0 print;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(
        prints(&p),
        vec!["print: 4 3", "print: sym 3", "print: 3 4 3"]
    );
}

/// test-remote-msg.pd: remote parts fire after the upstream outlet's file
/// connections, `$N` from the ORIGINAL incoming message, `\,` inside a remote.
#[test]
fn remote_parts_after_fanout() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 r bla;\n\
            #X obj 0 0 print;\n#X obj 0 0 r die;\n#X obj 0 0 r blub;\n#X msg 0 0 3 2;\n\
            #X msg 0 0 _ \\; bla 1 \\; die \\$1 2 \\; blub 4 \\, \\$2 1;\n\
            #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 3 0 2 0;\n#X connect 4 0 2 0;\n\
            #X connect 5 0 6 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(
        prints(&p),
        vec!["print: 1", "print: 3 2", "print: 4", "print: 2 1"]
    );
}

/// Receivers of one bus fire in FILE order (not connect order, not x).
#[test]
fn bus_receivers_in_file_order() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 s x;\n\
            #X obj 200 0 r x;\n#X obj 300 0 r x;\n#X obj 250 0 r x;\n#X obj 0 0 print A;\n\
            #X obj 0 0 print B;\n#X obj 0 0 print C;\n#X connect 0 0 1 0;\n\
            #X connect 4 0 7 0;\n#X connect 3 0 6 0;\n#X connect 2 0 5 0;\n";
    // The STATIC schedule's order (`plan` takes this patch on the run-time queue, where `x` is a host
    // receiver; the queue's order is proven by `hostall_tests`).
    let p = plan_static(pd).unwrap().unwrap();
    assert_eq!(prints(&p), vec!["A: bang", "B: bang", "C: bang"]);
    // an `s` with no receiver is a no-op; an `r` with no sender never fires
    // (lowered, one warning). It is a host receiver of a
    // run-time queue plan (no warning, nothing in the static schedule).
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 s nobody;\n\
            #X obj 0 0 r foo;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert!(prints(&p).is_empty());
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(p.queue.is_some());
}

/// Deeper receivers fire first (sub-patch), and sub-patch inlets are ordered
/// by x position.
#[test]
fn subpatch_depth_first_and_inlet_x_order() {
    let pd = "#N canvas 0 0 500 300 10;\n#X obj 10 10 r w;\n#X obj 10 40 print TOP;\n\
            #X obj 100 10 loadbang;\n#X obj 100 40 t b b;\n#X obj 200 70 s w;\n#X msg 100 70 4;\n\
            #X msg 150 70 10;\n#N canvas 0 0 200 200 sub 0;\n#X obj 10 10 r w;\n\
            #X obj 10 40 print SUB;\n#X connect 0 0 1 0;\n#X restore 300 40 pd sub;\n\
            #N canvas 0 0 200 200 sub2 0;\n#X obj 100 10 inlet;\n#X obj 10 10 inlet;\n\
            #X obj 10 50 -;\n#X obj 10 90 outlet;\n#X connect 0 0 2 1;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n#X restore 400 40 pd sub2;\n#X obj 400 100 print O;\n\
            #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 3 0 5 0;\n\
            #X connect 3 0 6 0;\n#X connect 5 0 8 1;\n#X connect 6 0 8 0;\n#X connect 8 0 9 0;\n";
    // The static schedule (`w` has a sender, so `plan` takes the patch on the run-time queue).
    let p = plan_static(pd).unwrap().unwrap();
    assert_eq!(prints(&p), vec!["SUB: bang", "TOP: bang", "O: 6"]);
}

/// A control self-connection and the control-message refusals.
#[test]
fn ctlmsg_refusals() {
    let head = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n";
    let e = plan(&format!(
        "{}#X obj 0 0 + 1;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 1 1;\n\
             #X connect 1 0 2 0;\n",
        head
    ))
    .unwrap_err();
    // hvcc mode (`plan` parses in hvcc mode); the pd modes build it (`selfconn`).
    assert!(
        e.text().contains(
            "`+` (node 1): is connected to its own inlet (outlet 0 -> inlet 1): hvcc fails at \
             generation on a control self-connection, so it is not supported"
        ),
        "{}",
        e
    );
    // `,` message reached from a del dispatch: the static schedule's text
    let e = plan_static(&format!(
        "{}#X obj 0 0 del 1;\n#X msg 0 0 1 \\, 2;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        head
    ))
    .unwrap_err();
    assert!(e.text().contains(SEQ_REFUSAL), "{}", e);
    // a send from a del dispatch
    let e = plan_static(&format!(
        "{}#X obj 0 0 del 1;\n#X obj 0 0 s x;\n#X obj 0 0 r x;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        head
    ))
    .unwrap_err();
    assert!(
        e.text()
            .contains("control send reached from a scheduled del"),
        "{}",
        e
    );
    // `;` fed from outlet 1
    let e = plan(&format!(
        "{}#X obj 0 0 t b b;\n#X msg 0 0 a \\; x 1;\n#X obj 0 0 r x;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 3 0 4 0;\n",
        head
    ))
    .unwrap_err();
    assert!(e.text().contains("OUTLET 0"), "{}", e);
}

/// Every new `cBinop_perform_op` case, values derived from HvControlBinop.c:24-61.
#[test]
fn binop_eval_ops_match_hvcc_c() {
    use BinOp::*;
    let ev = |op, f, k| binop_eval(op, f, k).unwrap();
    // HV_BINOP_MOD_BIPOLAR: (float)((int)f % (int)k), ik == 0 -> 0
    assert_eq!(ev(ModBi, -7.9, 3.0), -1.0);
    assert_eq!(ev(ModBi, 7.0, 0.5), 0.0);
    assert!(binop_eval(ModBi, -2147483648.0, -1.0).is_err()); // INT_MIN % -1
    assert!(binop_eval(ModBi, 3e9, 2.0).is_err()); // (int) 3e9
                                                   // HV_BINOP_MOD_UNIPOLAR: k == 0 -> 0; f < 0 -> f + fabsf(k)
    assert_eq!(ev(ModUni, -7.9, 3.0), 2.0);
    assert_eq!(ev(ModUni, 7.9, -3.0), 1.0);
    assert_eq!(ev(ModUni, -7.0, -2.5), 1.5);
    assert_eq!(ev(ModUni, -6.0, 0.0), 0.0);
    assert_eq!(ev(ModUni, -100.0, 4.0), 0.0);
    let e = binop_eval(ModUni, 3.0, 0.5).unwrap_err();
    assert!(e.text().contains("divides by zero"), "{}", e);
    // shifts / bitwise on (int) casts
    assert_eq!(ev(Shl, -3.7, 2.0), -12.0);
    assert_eq!(ev(Shl, 5.0, 7.0), 640.0);
    assert_eq!(ev(Shl, 1.0, 31.0), -2147483648.0);
    assert_eq!(ev(Shr, -9.0, 1.0), -5.0);
    assert_eq!(ev(Shr, 4.0, 3.0), 0.0);
    assert!(binop_eval(Shl, 1.0, 32.0)
        .unwrap_err()
        .text()
        .contains("outside 0..31"));
    assert!(binop_eval(Shr, 1.0, -1.0)
        .unwrap_err()
        .text()
        .contains("outside 0..31"));
    assert_eq!(ev(BitAnd, -1.5, 6.0), 6.0);
    assert_eq!(ev(BitAnd, 5.0, 7.0), 5.0);
    assert_eq!(ev(BitOr, 12.7, 1.9), 13.0);
    assert_eq!(ev(BitOr, 4.0, 3.0), 7.0);
    // comparisons + logical (f32 compares, 1.0f / 0.0f)
    assert_eq!(ev(Eq, 0.0, -0.0), 1.0);
    assert_eq!(ev(Neq, 0.0, -0.0), 0.0);
    assert_eq!(ev(Lt, 4.0, 5.0), 1.0);
    assert_eq!(ev(Lte, 5.0, 5.0), 1.0);
    assert_eq!(ev(Gt, 5.0, 5.0), 0.0);
    assert_eq!(ev(Gte, 5.0, 5.0), 1.0);
    assert_eq!(ev(LogAnd, 2.0, 0.0), 0.0);
    assert_eq!(ev(LogAnd, 2.0, -3.0), 1.0);
    assert_eq!(ev(LogOr, 0.0, 5.0), 1.0);
    assert_eq!(ev(LogOr, 0.0, -0.0), 0.0);
    // fmaxf / fminf; +0 / -0 refused
    assert_eq!(ev(Max, 2.0, 100.0), 100.0);
    assert_eq!(ev(Min, -4.5, 3.0), -4.5);
    assert!(binop_eval(Max, -0.0, 0.0)
        .unwrap_err()
        .text()
        .contains("+0 / -0"));
    assert!(binop_eval(Min, 0.0, -0.0).is_err());
    assert_eq!(ev(Max, 0.0, 0.0), 0.0);
    // pow: (f > 0) ? powf(f, k) : 0
    assert_eq!(ev(Pow, -5.0, 2.0), 0.0);
    assert_eq!(ev(Pow, 0.0, 2.0), 0.0);
    assert_eq!(ev(Pow, 3.0, 2.0), 9.0);
    assert_eq!(ev(Pow, 2.0, -2.0), 0.25);
    assert_eq!(ev(Pow, 10.0, 40.0), f32::INFINITY);
    // atan2: (0, 0) -> 0, else atan2f
    assert_eq!(ev(Atan2, 0.0, 0.0), 0.0);
    assert_eq!(ev(Atan2, 0.0, -2.0), std::f32::consts::PI);
    assert_eq!(ev(Atan2, 1.0, 1.0), 1.0f32.atan2(1.0));
}

/// `cUnop_onMessage` (HvControlUnop.c:19-51).
#[test]
fn unop_eval_matches_hvcc_c() {
    use UnOp::*;
    let ev = |op, f| unop_eval(op, f).unwrap();
    assert_eq!(ev(Abs, -14.3), 14.3);
    assert!(ev(Abs, -0.0).is_sign_positive());
    assert_eq!(ev(Sin, 0.0), 0.0);
    assert_eq!(ev(Cos, 0.0), 1.0);
    assert!(ev(Tan, -0.0).is_sign_negative());
    assert_eq!(ev(Atan, 3.7), 3.7f32.atan());
    assert_eq!(ev(Exp, 2.0), 2.0f32.exp());
    assert_eq!(ev(Log, -2.0), 0.0); // f > 0 guard
    assert_eq!(ev(Log, 0.0), 0.0);
    assert_eq!(ev(Log, 3.7), 3.7f32.ln());
    // log2 / log10 are `K * logf(f)` with C float literals, NOT log2f / log10f
    // (the C literals round to the same binary32 as LOG2_E / LOG10_E)
    assert_eq!(unop_k_log2(), std::f32::consts::LOG2_E);
    assert_eq!(unop_k_log10(), std::f32::consts::LOG10_E);
    assert_eq!(ev(Log2, 3.7), std::f32::consts::LOG2_E * 3.7f32.ln());
    assert_eq!(ev(Log10, 3.7), std::f32::consts::LOG10_E * 3.7f32.ln());
    assert_eq!(ev(Log2, -1.0), 0.0);
    assert_eq!(ev(Sqrt, -100.0), 0.0);
    assert_eq!(ev(Sqrt, 10000.0), 100.0);
    assert!(ev(Sqrt, -0.0).is_sign_positive());
    assert_eq!(ev(Wrap, -0.25), 0.75);
    assert_eq!(ev(Wrap, 0.75), 0.75);
    assert_eq!(ev(Wrap, -3.0), 0.0);
    assert_eq!(ev(Wrap, 1000.92), 1000.92f32 - 1000.0);
    assert!(unop_eval(Sin, f32::INFINITY)
        .unwrap_err()
        .text()
        .contains("NaN"));
    assert_eq!(exp_clamp(), 87.3365f32);
}

#[test]
fn number_object_value() {
    let obj = |name: &str| Node {
        index: NodeId::new(0),
        kind: NodeKind::Object,
        name: name.into(),
        args: vec![],
        body: vec![],
    };
    assert_eq!(float_obj_value(&obj("1")), Some(1.0));
    assert_eq!(float_obj_value(&obj("-2.5")), Some(-2.5));
    assert_eq!(float_obj_value(&obj("1e3")), Some(1000.0));
    assert_eq!(float_obj_value(&obj("0.1")), Some(0.1f32));
    assert_eq!(float_obj_value(&obj("inf")), None);
    assert_eq!(float_obj_value(&obj("nan")), None);
    assert_eq!(float_obj_value(&obj("f")), None);
    assert_eq!(float_obj_value(&obj("1e39")), Some(f32::INFINITY));
}

const HEAD42: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n";

/// test-eq's shape: a number object `1` banged, `== 0` cold / hot.
#[test]
fn number_object_and_comparison_fanout() {
    let p = plan(&format!(
        "{}#X obj 0 0 t b b;\n#X obj 0 0 3.5;\n#X obj 0 0 == 3.5;\n#X obj 0 0 print;\n\
             #X msg 0 0 7 8;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 1 0 5 0;\n#X connect 5 0 2 0;\n#X connect 2 0 4 0;\n",
        HEAD42
    ))
    .unwrap()
    .unwrap();
    // bang -> 3.5 -> (== 3.5) 1, and print 3.5; then `7 8` -> var stores 7,
    // passes `7 8` -> (== k form, k = 8) 7 == 8 -> 0, and print `7 8`.
    assert_eq!(
        prints(&p),
        vec!["print: 1", "print: 3.5", "print: 0", "print: 7 8"]
    );
}

/// pd2hv makes `__var float(class)` and DROPS a number class's
/// other args, so `[3 4]` (the retired row ctl42_e12) and `[-3 junk]` (a `$1 junk` class
/// after substitution) behave as `[3]` / `[-3]`.
#[test]
fn fm1_number_class_args_dropped() {
    let p = plan(&format!(
        "{}#X obj 0 0 t b b;\n#X msg 0 0 4;\n#X obj 0 0 3 4;\n#X obj 0 0 -3 junk;\n\
             #X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 1 4 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n",
        HEAD42
    ))
    .unwrap()
    .unwrap();
    assert_eq!(prints(&p), vec!["print: -3", "print: 4"]);
}

#[test]
fn exp_clamp_list_and_wrap_and_bang_obj() {
    let p = plan(&format!(
        "{}#X obj 0 0 t b b b;\n#X msg 0 0 200 1;\n#X msg 0 0 88;\n#X msg 0 0 abc;\n\
             #X obj 0 0 exp;\n#X obj 0 0 wrap;\n#X obj 0 0 bang;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
             #X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 3 0 6 0;\n#X connect 4 0 7 0;\n\
             #X connect 4 0 6 0;\n#X connect 5 0 8 0;\n#X connect 6 0 8 0;\n#X connect 7 0 8 0;\n",
        HEAD42
    ))
    .unwrap()
    .unwrap();
    let e1 = 1.0f32.exp();
    let e2 = 87.3365f32.exp();
    assert_eq!(
        prints(&p),
        vec![
            format!("print: {}", e1),
            format!("print: {}", e2),
            format!("print: {}", 88.0f32 - 88.0),
            "print: bang".to_string(),
        ]
    );
}

/// pd2hv passes `k = 0.0` for a binop with no creation arg (a default 1 for `/`
/// is not hvcc's; `pow` 6^0 = 1); atan2 starts at 1 (heavy.ir.json).
#[test]
fn no_arg_binop_defaults_are_pd2hv_zero() {
    for (cls, want) in [
        ("/", "0"),
        ("mod", "0"),
        ("%", "0"),
        ("pow", "1"),
        ("atan2", ""),
    ] {
        let p = plan(&format!(
            "{}#X msg 0 0 6;\n#X obj 0 0 {};\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            HEAD42, cls
        ))
        .unwrap()
        .unwrap();
        let want = if cls == "atan2" {
            format!("print: {}", 6.0f32.atan2(1.0))
        } else {
            format!("print: {}", want)
        };
        assert_eq!(prints(&p), vec![want], "{}", cls);
    }
}

#[test]
fn hv_obj_log2_subpatch_is_one_unop() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print;\n\
                  #X msg 0 0 8;\n#N canvas 0 0 10 10 @hv_obj 0;\n#X obj 0 0 inlet;\n\
                  #X obj 0 0 outlet;\n#X connect 0 0 1 0;\n#X restore 0 0 pd @hv_obj log2;\n\
                  #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n";
    let p = plan(pd).unwrap().unwrap();
    assert_eq!(
        prints(&p),
        vec![format!("print: {}", std::f32::consts::LOG2_E * 8.0f32.ln())]
    );
}

#[test]
fn ctlmath_refusals() {
    let one = |obj: &str, msg: &str| {
        plan(&format!(
            "{}#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            HEAD42, msg, obj
        ))
    };
    let e = one("sqrt 2", "4").unwrap_err();
    assert!(
        e.text().contains("a control unop takes no creation arg"),
        "{}",
        e
    );
    // `atan2 2` is not refused: hvcc ignores the arg (k = 1), as pdlang does.
    let p = one("atan2 2", "4").unwrap().unwrap();
    assert_eq!(prints(&p), vec![format!("print: {}", 4.0f32.atan2(1.0))]);
    let e = one("mod 0.5", "3").unwrap_err();
    assert!(e.text().contains("divides by zero"), "{}", e);
    let e = one("<< 32", "1").unwrap_err();
    assert!(e.text().contains("outside 0..31"), "{}", e);
    let e = one("max 0", "-0").unwrap_err();
    assert!(e.text().contains("+0 / -0"), "{}", e);
    let e = one("2", "dog").unwrap_err();
    assert!(e.text().contains("symbol"), "{}", e);
    let e = one("sin", "1e39").unwrap_err();
    assert!(e.text().contains("NaN"), "{}", e);
    // an unop reached from a del dispatch
    let e = plan_static(&format!(
        "{}#X obj 0 0 del 1;\n#X msg 0 0 1;\n#X obj 0 0 abs;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        HEAD42
    ))
    .unwrap_err();
    assert!(
        e.text()
            .contains("control unop reached from a scheduled del"),
        "{}",
        e
    );
    // the remaining value-computation classes keep their text;
    // `f` into a print is lowered, `list` stays refused. `random` is
    // libs/pd/random.pd; an output before any `seed` draws from the box's default seed
    // (`pd_random_init_state(0)` through `cRandom_init`).
    let (_, f) = random_step(pd_random_init_state(0));
    assert_eq!(
        prints(&one("random 4", "1").unwrap().unwrap()),
        vec![format!("print: {}", (f * 4.0).floor())]
    );
    assert_eq!(prints(&one("f", "1").unwrap().unwrap()), vec!["print: 1"]);
}

/// loadbang -> `t b b ...` (one outlet per message, fired right to left, so
/// `msgs` run in list order) -> each message box -> (`obj`, inlet) -> prints.
/// `outs` = the print label per outlet of `obj`.
fn vplan(obj: &str, msgs: &[(&str, usize)], outs: &[&str]) -> Result<Vec<String>, Diag> {
    let k = msgs.len();
    let mut s = format!("{}#X obj 0 0 t{};\n", HEAD42, " b".repeat(k));
    for (m, _) in msgs {
        s += &format!("#X msg 0 0 {};\n", m);
    }
    let ob = 2 + k;
    s += &format!("#X obj 0 0 {};\n", obj);
    for l in outs {
        s += &format!("#X obj 0 0 print {};\n", l);
    }
    s += "#X connect 0 0 1 0;\n";
    for (i, (_, inl)) in msgs.iter().enumerate() {
        s += &format!("#X connect 1 {} {} 0;\n", k - 1 - i, 2 + i);
        s += &format!("#X connect {} 0 {} {};\n", 2 + i, ob, inl);
    }
    for j in 0..outs.len() {
        s += &format!("#X connect {} {} {} 0;\n", ob, j, ob + 1 + j);
    }
    plan(&s).map(|p| prints(&p.expect("control")))
}

#[test]
fn hv_hash_matches_hvcc() {
    // HeavyObject.get_hash / hv_string_to_hash (MurmurHash2, seed 0 ^ len),
    // values computed by hvcc's Python get_hash.
    assert_eq!(atom_hash(&MAtom::Bang), 0xFFFF_FFFF);
    assert_eq!(atom_hash(&MAtom::F(1.0)), 0x3F80_0000);
    assert_eq!(atom_hash(&MAtom::F(-0.0)), 0x8000_0000);
    assert_eq!(hv_hash_str(""), 0);
    // case labels hvcc generated
    assert_eq!(hv_hash_str("symbol"), 0x06D6_0E6E);
    assert_eq!(hv_hash_str("set"), 0x3E00_4DAB);
    assert_eq!(hv_hash_str("stop"), 0x7A5B_032D);
    assert_eq!(hv_hash_str("a"), 0x9268_5F5E);
    assert_eq!(hv_hash_str("float"), 0xE270_CAB2);
    // every tail length (0..3) and a 4-byte block take distinct paths
    let hs: Vec<u32> = ["a", "ab", "abc", "abcd", "abcde", "symbol"]
        .iter()
        .map(|s| hv_hash_str(s))
        .collect();
    let uniq: HashSet<u32> = hs.iter().copied().collect();
    assert_eq!(uniq.len(), hs.len());
}

#[test]
fn f_and_i_cold_hot_lists() {
    let r = vplan(
        "f 2.5",
        &[("bang", 0), ("7", 1), ("bang", 0), ("3 9", 0)],
        &["F"],
    )
    .unwrap();
    assert_eq!(r, vec!["F: 2.5", "F: 7", "F: 3 9"]);
    // int.pd: f -> t a a -> `> 0` -> if -> floor (true) / ceil (false)
    let r = vplan(
        "i 9.7",
        &[
            ("bang", 0),
            ("-2.5", 1),
            ("bang", 0),
            ("4.9 1", 0),
            ("-0.5", 0),
        ],
        &["I"],
    )
    .unwrap();
    assert_eq!(r, vec!["I: 9", "I: -2", "I: 4", "I: -0"]);
    let e = vplan("f", &[("symbol x", 0)], &["F"]).unwrap_err();
    assert!(e.text().contains("a symbol into `f` / `float`"), "{}", e);
    assert!(e.text().contains("(inside `f`, node"), "{}", e);
    let e = vplan("int foo", &[("1", 0)], &["I"]).unwrap_err();
    assert!(e.text().contains("is not a finite number"), "{}", e);
    let e = vplan("f 1 2", &[("1", 0)], &["F"]).unwrap_err();
    assert!(e.text().contains("takes at most 1 creation arg"), "{}", e);
}

#[test]
fn change_repeats_set_and_signed_zero() {
    let r = vplan(
        "change 3",
        &[
            ("3", 0),
            ("4", 0),
            ("4", 0),
            ("set 9", 0),
            ("9", 0),
            ("bang", 0),
            ("set", 0),
            ("-0", 0),
            ("2 5", 0),
        ],
        &["C"],
    )
    .unwrap();
    assert_eq!(r, vec!["C: 4", "C: 9", "C: -0", "C: 2"]);
    // -0 != 0 is false in C: not a change
    let r = vplan("change", &[("-0", 0), ("bang", 0)], &["C"]).unwrap();
    assert_eq!(r, vec!["C: 0"]);
}

#[test]
fn moses_spigot_swap_clip() {
    // moses' `>=` is stateful only when its right inlet is wired (a list stores k)
    let r = vplan(
        "moses 5",
        &[
            ("5", 0),
            ("4.99", 0),
            ("10", 1),
            ("7", 0),
            ("8 2", 0),
            ("7", 0),
        ],
        &["L", "R"],
    )
    .unwrap();
    assert_eq!(r, vec!["R: 5", "L: 4.99", "L: 7", "R: 8 2", "R: 7"]);
    let r = vplan("moses 5", &[("4 2", 0), ("4", 0)], &["L", "R"]).unwrap();
    assert_eq!(
        r,
        vec!["R: 4 2", "L: 4"],
        "unwired right inlet: the `_k` form"
    );
    let r = vplan(
        "spigot",
        &[
            ("1", 0),
            ("0.5", 1),
            ("x 1", 0),
            ("-0", 1),
            ("2", 0),
            ("3 4", 1),
            ("bang", 0),
        ],
        &["S"],
    )
    .unwrap();
    assert_eq!(r, vec!["S: x 1", "S: bang"]);
    let r = vplan(
        "swap 2",
        &[("9", 0), ("5", 1), ("bang", 0), ("1 2", 0), ("symbol z", 0)],
        &["L", "R"],
    )
    .unwrap();
    assert_eq!(
        r,
        vec!["R: 9", "L: 2", "R: 9", "L: 5", "R: 1", "L: 5", "L: 5"]
    );
    let r = vplan("clip -1 1", &[("3", 0), ("-7", 0), ("5 0.5", 0)], &["K"]).unwrap();
    assert_eq!(r, vec!["K: 1", "K: -1", "K: 0.5"]);
    let r = vplan("clip 0 10", &[("4", 2), ("6 2", 0), ("6", 0)], &["K"]).unwrap();
    assert_eq!(
        r,
        vec!["K: 2", "K: 2"],
        "wired upper inlet: `min` stores the list's k"
    );
}

#[test]
fn sel_route_cases_and_reject() {
    let r = vplan(
        "sel 1 2.5 foo",
        &[
            ("2.5", 0),
            ("symbol foo", 0),
            ("3", 0),
            ("1 7", 0),
            ("bang", 0),
            ("foo 3", 0),
            ("symbol 1", 0),
            ("9", 1),
        ],
        &["s0", "s1", "s2", "sR"],
    )
    .unwrap();
    assert_eq!(
        r,
        vec!["s1: bang", "s2: bang", "sR: 3", "s0: bang", "sR: bang", "s2: bang", "s0: bang"],
        "the right inlet does nothing (hvcc)"
    );
    let r = vplan(
        "route 3 bar",
        &[
            ("3 x y", 0),
            ("bar 9", 0),
            ("bar", 0),
            ("3", 0),
            ("symbol bar", 0),
            ("baz 1", 0),
        ],
        &["r0", "r1", "rR"],
    )
    .unwrap();
    assert_eq!(
        r,
        vec![
            "r0: x y",
            "r1: 9",
            "r1: bang",
            "r0: bang",
            "r1: bar",
            "rR: baz 1"
        ]
    );
    // route's `float` first case wraps a lone float (ControlSwitchcase)
    let r = vplan(
        "route float",
        &[("2", 0), ("float 3", 0), ("2 3", 0)],
        &["L", "R"],
    )
    .unwrap();
    assert_eq!(r, vec!["L: 2", "L: 3", "R: 2 3"]);
    let r = vplan(
        "select float",
        &[("symbol float", 0), ("3", 0)],
        &["L", "R"],
    )
    .unwrap();
    assert_eq!(r, vec!["L: bang", "R: 3"]);
    let e = vplan("sel", &[("1", 0)], &["A"]).unwrap_err();
    assert!(e.text().contains("needs at least one argument"), "{}", e);
    let e = vplan("sel 1 1.0", &[("1", 0)], &["A", "B"]).unwrap_err();
    assert!(e.text().contains("two cases with the same hash"), "{}", e);
    let e = vplan("sel 1_0", &[("1", 0)], &["A"]).unwrap_err();
    assert!(e.text().contains("digit underscores"), "{}", e);
    let e = vplan("route a", &[("symbol", 0)], &["A"]).unwrap_err();
    assert!(e.text().contains("a lone `symbol` atom"), "{}", e);
}

#[test]
fn pack_unpack_bang_obj() {
    let r = vplan(
        "pack 0 s f",
        &[("5", 2), ("7", 1), ("1 2", 0), ("bang", 0), ("9 8 7 6", 0)],
        &["P"],
    )
    .unwrap();
    assert_eq!(r, vec!["P: 1 2 5", "P: 1 2 5", "P: 9 8 7"]);
    let r = vplan("pack", &[("3", 0)], &["P"]).unwrap();
    assert_eq!(r, vec!["P: 3 0"]);
    let e = vplan("pack s f", &[("3", 0)], &["P"]).unwrap_err();
    assert!(e.text().contains("ERROR_PACK_FLOAT_ARGUMENTS"), "{}", e);
    let e = vplan("pack f f", &[("symbol x", 1)], &["P"]).unwrap_err();
    assert!(e.text().contains("a symbol into `pack`"), "{}", e);
    let r = vplan(
        "unpack f s f",
        &[("a 2 b 4", 0), ("5", 0), ("bang", 0)],
        &["U0", "U1", "U2"],
    )
    .unwrap();
    assert_eq!(r, vec!["U2: b", "U1: 2", "U0: a", "U0: 5", "U0: bang"]);
    let e = vplan("unpack", &[("1", 0)], &["U"]).unwrap_err();
    assert!(e.text().contains("needs at least one argument"), "{}", e);
    // a bng WITH an input = libs/pd/bng.pd `__cast_b`
    let r = vplan(
        "bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1",
        &[("1 2", 0), ("hello", 0)],
        &["B"],
    )
    .unwrap();
    assert_eq!(r, vec!["B: bang", "B: bang"]);
}

#[test]
fn conversions_fold_in_f32() {
    let r = vplan("mtof", &[("69", 0), ("81", 0), ("57", 0)], &["M"]).unwrap();
    assert_eq!(r, vec!["M: 440", "M: 880", "M: 220"]);
    let r = vplan("ftom", &[("440", 0), ("0", 0), ("-3", 0)], &["M"]).unwrap();
    assert_eq!(r, vec!["M: 69", "M: -1500", "M: -1500"]);
    let r = vplan("dbtopow", &[("110", 0), ("0", 0), ("1000", 0)], &["M"]).unwrap();
    assert_eq!(r, vec!["M: 10", "M: 0", "M: inf"]);
    let r = vplan("dbtorms", &[("100", 0), ("-5", 0)], &["M"]).unwrap();
    assert_eq!(r, vec!["M: 1", "M: 0"]);
    let r = vplan("powtodb", &[("1", 0), ("0", 0)], &["M"]).unwrap();
    assert_eq!(r, vec!["M: 100", "M: 0"]);
    let r = vplan("rmstodb", &[("1", 0), ("1e-06", 0)], &["M"]).unwrap();
    assert_eq!(r, vec!["M: 100", "M: 0"]);
    let e = vplan("mtof 3", &[("1", 0)], &["M"]).unwrap_err();
    assert!(e.text().contains("takes at most 0 creation arg"), "{}", e);
}

#[test]
fn value_objects_outside_print_keep_old_refusals() {
    // into a signal object: a queue-driven line~ takes it on the run-time queue (=
    // retired row herr35_qe1_float_obj, MATCH hvcc)
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 f 3;\n\
            #X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
    assert!(plan(pd).unwrap().unwrap().queue.is_some());
    // fed but reaching no print: refused too
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 mtof;\n\
            #X obj 0 0 print;\n#X connect 0 0 1 0;\n";
    assert!(plan(pd).is_err());
    // an unconnected value object is inert (hvcc removes it)
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 swap;\n\
            #X msg 0 0 1;\n#X obj 0 0 print;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n";
    assert_eq!(prints(&plan(pd).unwrap().unwrap()), vec!["print: 1"]);
    // a fed bng that reaches no print keeps its refusal
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n\
            #X obj 0 0 bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1;\n\
            #X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
    // The static path keeps it; the public build lowers it on the queue (a bang into the
    // queue-driven line~ is ignored, sLine_onMessage).
    let e = plan_static(pd).unwrap_err();
    assert!(plan(pd).unwrap().unwrap().queue.is_some());
    assert!(e.text().contains("a loadbang / bng with an input"), "{}", e);
}

#[test]
fn value_objects_from_del_refused() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 1;\n\
            #X obj 0 0 sel 1;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 1 3 0;\n";
    let e = plan_static(pd).unwrap_err();
    // The public build lowers it on the timed path (row herr43_e01 retired).
    assert!(plan(pd).unwrap().unwrap().timed.is_some());
    assert!(
        e.text().contains("reached from a scheduled del bang"),
        "{}",
        e
    );
    assert!(e.text().contains("(inside `sel`, node 2)"), "{}", e);
}

// ---- `__list`, `pack` symbol slots, `until` ----

fn sy(s: &str) -> MAtom {
    MAtom::Sym(s.to_string())
}

/// The HvControlList.c helpers, case by case.
#[test]
fn list_helpers_match_hvcc_c() {
    let f = MAtom::F;
    // cList_trim: leading list / symbol dropped; a lone one -> bang.
    assert_eq!(list_trim(&[sy("list"), f(1.0)]), vec![f(1.0)]);
    assert_eq!(list_trim(&[sy("symbol")]), vec![MAtom::Bang]);
    assert_eq!(list_trim(&[sy("foo"), f(1.0)]), vec![sy("foo"), f(1.0)]);
    assert_eq!(list_trim(&[f(3.0), sy("list")]), vec![f(3.0), sy("list")]);
    // cList_untrim / wrap_symbol.
    assert_eq!(list_untrim(&[sy("a")]), vec![sy("symbol"), sy("a")]);
    assert_eq!(
        list_untrim(&[sy("a"), f(1.0)]),
        vec![sy("list"), sy("a"), f(1.0)]
    );
    assert_eq!(list_untrim(&[MAtom::Stop]), vec![sy("symbol"), MAtom::Stop]);
    assert_eq!(list_untrim(&[f(1.0), sy("a")]), vec![f(1.0), sy("a")]);
    // cList_combine_lists: a lone bang is empty.
    assert_eq!(
        list_combine(&[MAtom::Bang], &[MAtom::Bang]),
        vec![MAtom::Bang]
    );
    assert_eq!(list_combine(&[MAtom::Bang], &[f(2.0)]), vec![f(2.0)]);
    assert_eq!(
        list_combine(&[MAtom::Bang, f(1.0)], &[f(2.0)]),
        vec![MAtom::Bang, f(1.0), f(2.0)]
    );
    // cList_slice: negative end, out of range, tags.
    let m = [sy("a"), f(1.0), sy("b")];
    assert_eq!(list_slice(&m, 0, 1), vec![sy("symbol"), sy("a")]);
    assert_eq!(list_slice(&m, 0, 2), vec![sy("list"), sy("a"), f(1.0)]);
    assert_eq!(list_slice(&m, 1, -1), vec![f(1.0), sy("b")]);
    assert_eq!(list_slice(&m, 1, 4), vec![MAtom::Bang]);
    assert_eq!(list_slice(&m, 2, 2), vec![MAtom::Bang]);
    assert_eq!(list_slice(&m, -1, 2), vec![MAtom::Bang]);
    // (int) msg_getFloat: a bang reads 0.0f; a symbol / past the end / overflow refused.
    assert_eq!(list_int_at(&[MAtom::Bang], 0, "x"), Ok(0));
    assert_eq!(list_int_at(&[f(-1.9)], 0, "x"), Ok(-1));
    assert!(list_int_at(&[sy("a")], 0, "x")
        .unwrap_err()
        .text()
        .contains("a symbol element"));
    assert!(list_int_at(&[f(1.0)], 1, "x")
        .unwrap_err()
        .text()
        .contains("past its end"));
    assert!(list_int_at(&[f(3e9)], 0, "x")
        .unwrap_err()
        .text()
        .contains("undefined"));
}

#[test]
fn list_append_prepend_cold_hot_and_bare_list() {
    let r = vplan(
        "list append",
        &[("x 2", 1), ("bang", 0), ("3 y", 0), ("symbol z", 0)],
        &["A"],
    );
    assert_eq!(
        r.unwrap(),
        vec!["A: list x 2", "A: 3 y x 2", "A: list z x 2"]
    );
    let r = vplan(
        "list prepend",
        &[("1 2", 1), ("symbol w", 0), ("list", 1), ("symbol q", 0)],
        &["P"],
    );
    assert_eq!(r.unwrap(), vec!["P: 1 2 w", "P: symbol q"]);
    // bare `list` = `list append` (the @hv_arg default).
    let r = vplan("list", &[("list", 0), ("4 b", 0)], &["L"]);
    assert_eq!(r.unwrap(), vec!["L: bang", "L: 4 b"]);
}

#[test]
fn list_split_outlet_order_and_point() {
    let r = vplan(
        "list split",
        &[
            ("1 2", 0),
            ("2", 1),
            ("a b c", 0),
            ("list 7 8", 0),
            ("symbol k", 0),
            ("bang", 0),
            ("-1", 1),
            ("4 5", 0),
        ],
        &["S0", "S1", "S2"],
    );
    assert_eq!(
        r.unwrap(),
        vec![
            "S1: 1 2",
            "S0: bang",
            "S1: symbol c",
            "S0: list a b",
            "S1: bang",
            "S0: 7 8",
            "S2: symbol k",
            "S2: bang"
        ]
    );
}

#[test]
fn list_trim_and_length() {
    let r = vplan(
        "list trim",
        &[
            ("list 1 2", 0),
            ("symbol s", 0),
            ("foo 1", 0),
            ("symbol", 0),
        ],
        &["T"],
    );
    assert_eq!(r.unwrap(), vec!["T: 1 2", "T: s", "T: foo 1", "T: bang"]);
    let r = vplan(
        "list length",
        &[("list", 0), ("bang", 0), ("symbol a", 0), ("a b c", 0)],
        &["N"],
    );
    assert_eq!(r.unwrap(), vec!["N: 0", "N: 1", "N: 1", "N: 3"]);
}

#[test]
fn list_store_commands() {
    let r = vplan(
        "list store",
        &[
            ("1 2 3 4", 1),
            ("get 1 2", 0),
            ("get 4", 0),
            ("set 0 a b", 0),
            ("insert 2 x", 0),
            ("bang", 0),
            ("delete 9", 0),
            ("bang", 0),
            ("append 5", 0),
            ("prepend symbol", 0),
            ("get 0 -1", 0),
            ("7", 0),
        ],
        &["G", "R"],
    );
    assert_eq!(
        r.unwrap(),
        vec![
            "G: 2 3",
            "R: bang",
            "G: list list a b x 3 4",
            "G: bang",
            "G: list symbol symbol 5",
            "G: 7 symbol symbol 5"
        ]
    );
}

#[test]
fn list_refusals() {
    let err =
        |obj: &str, msgs: &[(&str, usize)], outs: &[&str]| vplan(obj, msgs, outs).unwrap_err();
    assert!(err("list fromsymbol", &[("1", 0)], &["L"])
        .text()
        .contains("has no type `fromsymbol`"));
    assert!(err("list 3 4", &[("1", 0)], &["L"])
        .text()
        .contains("has no type `3`"));
    assert!(err("list split 2", &[("1", 0)], &["L"])
        .text()
        .contains("passes only `$1`"));
    // `send foo` is lowered on the timed path (nothing receives `foo` here: no
    // print).
    assert_eq!(vplan("list store", &[("send foo", 0)], &["L"]), Ok(vec![]));
    assert!(err("list store", &[("a b", 1), ("insert 1 x", 0)], &["L"])
        .text()
        .contains("use-after-free"));
    assert!(err("list store", &[("a b", 1), ("append 1", 0)], &["L"])
        .text()
        .contains("use-after-free"));
    assert!(err("list store", &[("a b", 1), ("delete 1", 0)], &["L"])
        .text()
        .contains("use-after-free"));
    // a rebuild that keeps no copied symbol is fine (test_list_store3's `delete 0 -1`)
    assert_eq!(
        vplan(
            "list store",
            &[("a b", 1), ("delete 0 -1", 0), ("bang", 0)],
            &["L"]
        )
        .unwrap(),
        vec!["L: bang"]
    );
    assert!(err("list split", &[("symbol x", 1), ("1 2", 0)], &["L"])
        .text()
        .contains("a symbol element"));
    assert!(err("list store", &[("get", 0)], &["L"])
        .text()
        .contains("past its end"));
    assert!(err("list store", &[("1 2", 1), ("set -1 5", 0)], &["L"])
        .text()
        .contains("before the start"));
    // until.pd has no `$n`: an argument is ignored, as hvcc does.
    assert_eq!(
        vplan("until 5", &[("1", 0)], &["U"]),
        Ok(vec!["U: bang".to_string()])
    );
}

#[test]
fn list_reentrant_and_list_fed_pointer_stores_refused() {
    let pd = format!(
        "{}#X msg 0 0 1 2;\n#X obj 0 0 list append;\n#X obj 0 0 t a a;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 3 1 2 1;\n",
        HEAD42
    );
    assert!(plan(&pd)
        .unwrap_err()
        .text()
        .contains("while its own output is still being propagated"));
    let pd = format!(
        "{}#X obj 0 0 t b b;\n#X msg 0 0 5;\n#X msg 0 0 symbol b;\n#X obj 0 0 list append;\n\
             #X obj 0 0 pack f s;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 1 1 3 0;\n#X connect 2 0 5 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 1;\n\
             #X connect 5 0 6 0;\n",
        HEAD42
    );
    assert!(plan(&pd)
        .unwrap_err()
        .text()
        .contains("may come from a list object's buffer"));
}

#[test]
fn pack_symbol_slots() {
    let r = vplan(
        "pack f s",
        &[("symbol bla", 1), ("3", 0), ("bang", 0)],
        &["P"],
    );
    assert_eq!(r.unwrap(), vec!["P: 3 bla", "P: 3 bla"]);
    let r = vplan("pack 100 s", &[("symbol bla", 1), ("10", 0)], &["P"]);
    assert_eq!(r.unwrap(), vec!["P: 10 bla"]);
    // an `f` slot keeps its refusal text (row herr43_e03)
    let e = vplan("pack f f", &[("symbol x", 1)], &["P"]).unwrap_err();
    assert!(
        e.text()
            .contains("a symbol into `pack` (hvcc stores a hash"),
        "{}",
        e
    );
    // a lone symbol (msg_getSymbol(m, 1) past the end) keeps it too
    let e = vplan("pack f s", &[("x", 1)], &["P"]).unwrap_err();
    assert!(
        e.text()
            .contains("a symbol into `pack` (hvcc stores a hash"),
        "{}",
        e
    );
}

#[test]
fn until_counts_and_error_print() {
    let r = vplan("until", &[("3", 0)], &["U"]);
    assert_eq!(r.unwrap(), vec!["U: bang", "U: bang", "U: bang"]);
    let r = vplan("until", &[("0", 0)], &["U"]);
    assert_eq!(r.unwrap(), vec!["(heavy): input needs to be >= 1"]);
    // a bang into the left inlet: `t f b` drops it on the left (no count): nothing
    let r = vplan("until", &[("bang", 0)], &["U"]);
    assert_eq!(r.unwrap(), Vec::<String>::new());
}

#[test]
fn list_not_observed_through_print_keeps_old_refusal() {
    let pd = format!(
        "{}#X obj 0 0 list store;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        HEAD42
    );
    let e = plan(&pd).unwrap_err();
    assert!(
        e.text()
            .contains("`list` (node 1): value computation is not modelled"),
        "{}",
        e
    );
    let pd = format!(
        "{}#X obj 0 0 until;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        HEAD42
    );
    // The queue drives `line~`; a bang into `until`'s left inlet sends nothing (its `t f b`
    // drops it, as the static model above), so the line~ is never set: the patch lowers on the queue.
    assert!(plan(&pd).unwrap().unwrap().queue.is_some());
}

/// The float whose bits are hvcc's hash of "symbol" (0x06D60E6E) and a bare `symbol` into `del` / `sel` / `route` /
/// `swap`. hvcc's `__switchcase` switches on element 1 after an element 0 of that hash, past the end of a one-element
/// message: hvcc mode refuses both. The pd modes are Pd's (src/x_connective.c, src/x_time.c at f009fd8d): a float is
/// a float (`sel` / `route` reject it, `swap` stores it and bangs, `del` schedules), a bare `symbol` is the empty
/// symbol (`sel` / `route` reject it), and `del` / `swap`, with no symbol method, post `<class>: no method for
/// 'symbol'` and send nothing, so `symbol stop` does not stop a `del`. On the static loadbang schedule and the run-time
/// queue; tests/cases/symhash.mk checks the same shapes against libpd.
mod symhash {
    use super::super::prims::SWITCH_LONE_SYMBOL_REFUSAL;
    use super::*;
    use crate::pdparse::CompatMode;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
    const HF: &str = "8.05190557e-35";

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        insert_binop_vars(&p)
    }

    fn atom_text(a: &MAtom) -> String {
        match a {
            MAtom::F(f) => format!("{:e}", f),
            MAtom::Bang => "bang".to_string(),
            MAtom::Stop => "stop".to_string(),
            MAtom::Sym(s) => s.clone(),
        }
    }

    fn op_prints(ops: &[CtlOp]) -> Vec<String> {
        ops.iter()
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

    /// `[SRC] -> [t b ...]`, outlet k (right to left) a message box `MSG` into `OBJ`, whose outlets go to
    /// `[print <tag>0]` / `[print <tag>1]` (a `del`'s one outlet to the first).
    fn fan(src: &str, rows: &[(&str, &str, &str)]) -> String {
        let mut s = format!(
            "#X obj 10 10 {};\n#X obj 10 40 t{};\n#X connect 0 0 1 0;\n",
            src,
            " b".repeat(rows.len())
        );
        for (i, (m, o, tag)) in rows.iter().enumerate() {
            let b = 2 + 4 * i;
            s += &format!(
                "#X msg 10 70 {};\n#X obj 10 100 {};\n#X obj 10 130 print {}0;\n\
                 #X obj 10 160 print {}1;\n",
                m, o, tag, tag
            );
            s += &format!(
                "#X connect 1 {} {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
                rows.len() - 1 - i,
                b,
                b,
                b + 1,
                b + 1,
                b + 2
            );
            if !o.starts_with("del") {
                s += &format!("#X connect {} 1 {} 0;\n", b + 1, b + 3);
            }
        }
        s
    }

    fn rows(m: &'static str) -> Vec<(&'static str, &'static str, &'static str)> {
        vec![
            (m, "sel 1", "s"),
            (m, "sel a", "a"),
            (m, "route 1", "r"),
            (m, "route a", "q"),
            (m, "swap", "w"),
        ]
    }

    const WANT_F: [&str; 6] = [
        "s1: 8.0519056e-35",
        "a1: 8.0519056e-35",
        "r1: 8.0519056e-35",
        "q1: 8.0519056e-35",
        "w1: 8.0519056e-35",
        "w0: 0e0",
    ];
    const WANT_S: [&str; 5] = [
        "s1: symbol ",
        "a1: symbol ",
        "r1: symbol ",
        "q1: symbol ",
        "error: swap: no method for 'symbol'",
    ];

    fn static_plan(body: &str, mode: CompatMode) -> ControlPlan {
        let plan = ControlPlan::build(&pt(body, mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("engaged");
        assert!(
            plan.queue.is_none() && plan.timed.is_none(),
            "{:?}: not the static schedule",
            mode
        );
        plan
    }

    #[test]
    fn symhash_static_pd_modes() {
        for mode in PD {
            let p = static_plan(&fan("loadbang", &rows(HF)), mode);
            assert_eq!(op_prints(&p.root_ops), WANT_F, "{:?}", mode);
            let p = static_plan(&fan("loadbang", &rows("symbol")), mode);
            assert_eq!(op_prints(&p.root_ops), WANT_S, "{:?}", mode);
        }
    }

    /// The timed plan's events `ms label: atoms` over 100 ms at 48 kHz.
    fn timed_prints(body: &str, mode: CompatMode) -> Vec<String> {
        let p = ControlPlan::build(&pt(body, mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("engaged");
        p.timed
            .as_ref()
            .unwrap_or_else(|| panic!("{:?}: not the timed path", mode))
            .trace_at(48000.0, 4800)
            .into_iter()
            .map(|(ts, l, v)| {
                let v: Vec<String> = v.iter().map(tval_text).collect();
                format!("{} {}: {}", ts / 48, l, v.join(" "))
            })
            .collect()
    }

    /// `del 10` into a `print` (the timed path): the float schedules it at once; a bare `symbol` posts and
    /// schedules nothing; `5` then `symbol stop` posts and keeps the pending bang.
    #[test]
    fn symhash_del_timed_pd_modes() {
        let one = |m: &str| {
            format!(
                "#X obj 10 10 loadbang;\n#X msg 10 40 {};\n#X obj 10 70 del 10;\n#X obj 10 100 print d;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                m
            )
        };
        let stop = "#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X msg 10 70 5;\n#X msg 60 70 symbol stop;\n\
                    #X obj 10 100 del 10;\n#X obj 10 130 print d;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
                    #X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
        let post = "error: delay: no method for 'symbol'";
        for mode in PD {
            assert_eq!(timed_prints(&one(HF), mode), ["0 d: bang"], "{:?}", mode);
            assert_eq!(
                timed_prints(&one("symbol"), mode),
                [format!("0 {}", post)],
                "{:?}",
                mode
            );
            assert_eq!(
                timed_prints(stop, mode),
                [format!("0 {}", post), "5 d: bang".to_string()],
                "{:?}",
                mode
            );
        }
    }

    fn tval_text(v: &TVal) -> String {
        match v {
            TVal::Bang => "bang".to_string(),
            TVal::F(f) => format!("{:e}", f),
            TVal::S(s) => s.clone(),
        }
    }

    /// The run-time queue's prints for one host float into `[r go]`.
    fn queue_prints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
        let events: Vec<HostEvent> =
            vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![1.0])), Err(512)];
        Ok(build_queue(&pt(body, mode))?
            .run_host(48000.0, &events)
            .0
            .into_iter()
            .map(|(_, l, v)| {
                format!(
                    "{}: {}",
                    l,
                    v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
                )
            })
            .collect())
    }

    #[test]
    fn symhash_queue_pd_modes() {
        let mut f = rows(HF);
        f.push((HF, "del 10", "d"));
        let mut s = rows("symbol");
        s.push(("symbol", "del 10", "d"));
        s.push(("symbol stop", "del 10", "e"));
        let post = "error: delay: no method for 'symbol'";
        for mode in PD {
            let mut want: Vec<String> = WANT_F.iter().map(|s| s.to_string()).collect();
            want.push("d0: bang".to_string());
            assert_eq!(
                queue_prints(&fan("r go", &f), mode).unwrap(),
                want,
                "{:?}",
                mode
            );
            let mut want: Vec<String> = WANT_S.iter().map(|s| s.to_string()).collect();
            want.push(post.to_string());
            want.push(post.to_string());
            assert_eq!(
                queue_prints(&fan("r go", &s), mode).unwrap(),
                want,
                "{:?}",
                mode
            );
        }
    }

    /// hvcc mode keeps hvcc's rule and its refusals, on the static schedule and the queue.
    #[test]
    fn symhash_hvcc_refusals() {
        let hv = CompatMode::Hvcc;
        let one = |m: &str, o: &str| {
            format!(
                "#X obj 10 10 loadbang;\n#X msg 10 40 {};\n#X obj 10 70 {};\n#X obj 10 100 print d;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                m, o
            )
        };
        for o in ["sel 1", "sel a", "route 1", "route a", "swap"] {
            let e = ControlPlan::build(&pt(&one(HF, o), hv)).unwrap_err();
            assert!(
                e.text().contains(SWITCH_LONE_SYMBOL_REFUSAL),
                "{}: {}",
                o,
                e
            );
            let e = queue_prints(&fan("r go", &[(HF, o, "x")]), hv).unwrap_err();
            assert!(e.contains(SWITCH_LONE_SYMBOL_REFUSAL), "{}: {}", o, e);
        }
        let e = ControlPlan::build(&pt(&one(HF, "del 10"), hv)).unwrap_err();
        assert!(e.text().contains(DEL_LONE_SYMBOL_REFUSAL), "{}", e);
    }
}

/// A control object whose outlet is connected to one of its own inlets. The pd modes run it as Pd does: the outlet
/// sends along its connections in the order they were made (src/m_obj.c `obj_connect` appends), so a message into
/// a cold inlet only stores and one into the hot inlet runs the object again; hvcc mode refuses it (hvcc fails at
/// generation). On the static loadbang schedule and on the run-time queue; tests/cases/selfconn.mk checks the same
/// shapes against libpd.
mod selfconn {
    use super::*;
    use crate::pdparse::CompatMode;

    const H: &str = "#N canvas 0 0 400 300 10;\n#X obj 0 0 loadbang;\n";
    const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
    const HVCC_TEXT: &str =
        "is connected to its own inlet (outlet 0 -> inlet 1): hvcc fails at generation on a \
                             control self-connection, so it is not supported";

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    /// The static schedule's prints at the loadbang instant.
    fn static_prints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
        let p = ControlPlan::build_mode(&pt(body, mode), false)?.expect("engaged");
        Ok(prints(&p))
    }

    /// The run-time queue's prints over `ms` milliseconds at 48 kHz, each `<ms>: <label>: <atoms>`.
    fn queue_prints(body: &str, mode: CompatMode, ms: u64) -> Result<Vec<String>, String> {
        Ok(build_queue(&pt(body, mode))?
            .run(48000.0, ms * 48)
            .into_iter()
            .map(|(t, l, v)| {
                let a: Vec<String> = v
                    .iter()
                    .map(|x| match x {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                format!("{}: {}: {}", t / 48, l, a.join(" "))
            })
            .collect())
    }

    /// `+ 1` / `* 2` with outlet 0 into the right inlet, and an `f` / `int` into its right inlet (a value object the
    /// expansion rewires to its inner node), each value stored for the next message.
    #[test]
    fn selfconn_static_cold_inlet() {
        let add =
            "#X msg 0 0 3 4 \\, 1;\n#X obj 0 0 + 1;\n#X obj 0 0 print A;\n#X connect 0 0 1 0;\n\
                   #X connect 1 0 2 0;\n#X connect 2 0 2 1;\n#X connect 2 0 3 0;\n";
        let mul = "#X msg 0 0 3 \\, 4 \\, 5;\n#X obj 0 0 * 2;\n#X obj 0 0 print M;\n#X connect 0 0 1 0;\n\
                   #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 2 1;\n";
        let val = "#X msg 0 0 bang \\, 4 \\, bang \\, 6.5 \\, bang;\n#X obj 0 0 f 2;\n#X obj 0 0 print F;\n\
                   #X obj 0 0 int 3;\n#X obj 0 0 print I;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                   #X connect 1 0 4 0;\n#X connect 2 0 3 0;\n#X connect 2 0 2 1;\n#X connect 4 0 4 1;\n\
                   #X connect 4 0 5 0;\n";
        for mode in PD {
            assert_eq!(
                static_prints(add, mode).unwrap(),
                ["A: 7", "A: 8"],
                "{:?}",
                mode
            );
            assert_eq!(
                static_prints(mul, mode).unwrap(),
                ["M: 6", "M: 24", "M: 120"],
                "{:?}",
                mode
            );
            assert_eq!(
                static_prints(val, mode).unwrap(),
                [
                    "F: 2", "I: 3", "F: 4", "I: 4", "F: 4", "I: 4", "F: 6.5", "I: 6", "F: 6.5",
                    "I: 6"
                ],
                "{:?}",
                mode
            );
        }
        for (body, class) in [(add, "`+` (node 2): "), (val, "`f` (node 2): ")] {
            let e = ControlPlan::build(&pt(body, CompatMode::Hvcc)).unwrap_err();
            assert!(
                e.text().contains(&format!("{}{}", class, HVCC_TEXT)),
                "{}",
                e
            );
        }
    }

    /// The self-connection's place among the outlet's connections: after (P) or before (Q) a `sel 2` path that
    /// re-enters the hot inlet with 5, which reads the right inlet as the self-connection has or has not yet set it.
    /// A hot-inlet self-connection that ends (`change` sends its own output back: no change, no output) builds too.
    #[test]
    fn selfconn_static_order_and_hot_inlet() {
        let order = |self_first: bool| {
            let selfc = "#X connect 2 0 2 1;\n";
            format!(
                "#X msg 0 0 1 \\, 0 \\, bang;\n#X obj 0 0 + 1;\n#X obj 0 0 print P;\n#X obj 0 0 sel 2;\n\
                 #X msg 0 0 5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}#X connect 2 0 3 0;\n\
                 #X connect 2 0 4 0;\n{}#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n",
                if self_first { selfc } else { "" },
                if self_first { "" } else { selfc }
            )
        };
        let hot = "#X msg 0 0 3 \\, 3 \\, 4 \\, 1;\n#X obj 0 0 change;\n#X obj 0 0 print C;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 2 0;\n";
        for mode in PD {
            assert_eq!(
                static_prints(&order(false), mode).unwrap(),
                ["P: 2", "P: 6", "P: 2", "P: 7", "P: 7"],
                "{:?}",
                mode
            );
            assert_eq!(
                static_prints(&order(true), mode).unwrap(),
                ["P: 2", "P: 7", "P: 7", "P: 7"],
                "{:?}",
                mode
            );
            assert_eq!(
                static_prints(hot, mode).unwrap(),
                ["C: 3", "C: 4", "C: 1"],
                "{:?}",
                mode
            );
        }
    }

    /// On the run-time queue (a `metro`): an `f` into its right inlet before (X: it counts) or after (Y: the `+ 1`
    /// result is overwritten) its `+ 1` path into the same inlet, and `list split 1`'s middle outlet into its own
    /// left inlet (the library expansion rewires it to the inner `list` node): the rest first, then each element.
    #[test]
    fn selfconn_queue_pd_modes() {
        let f = "#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 print X;\n#X obj 0 0 f 5;\n\
                 #X obj 0 0 + 1;\n#X obj 0 0 print Y;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 1 0 5 0;\n#X connect 2 0 4 0;\n#X connect 2 0 2 1;\n#X connect 2 0 3 0;\n\
                 #X connect 3 0 2 1;\n#X connect 5 0 7 0;\n#X connect 5 0 6 0;\n#X connect 5 0 5 1;\n\
                 #X connect 6 0 5 1;\n";
        let drip = "#X obj 0 0 metro 100;\n#X msg 0 0 4 5 6;\n#X obj 0 0 list split 1;\n#X obj 0 0 print L;\n\
                    #X obj 0 0 print E;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 4 0;\n#X connect 3 1 3 0;\n#X connect 3 2 5 0;\n";
        for mode in PD {
            assert_eq!(
                queue_prints(f, mode, 25).unwrap(),
                ["0: X: 0", "0: Y: 5", "10: X: 1", "10: Y: 5", "20: X: 2", "20: Y: 5"],
                "{:?}",
                mode
            );
            assert_eq!(
                queue_prints(drip, mode, 50).unwrap(),
                ["0: E: bang", "0: L: 6", "0: L: 5", "0: L: 4"],
                "{:?}",
                mode
            );
        }
    }
}

/// A message-box symbol holding an escaped space, `;` or `,` (the file's `x\ y`, `a\\\;b`, `foo\;bar`): Pd's
/// `binbuf_text` + `binbuf_restore` read each as one symbol atom, since only a whole `;` / `,` atom separates
/// messages. The pd modes read it so; hvcc mode splits the text at every `\;` / `\,` as pd2hv does. The renders
/// against libpd are the escq rows pesq_f .. pesq_h (tests/cases/escq.mk).
mod escmsg {
    use super::*;
    use crate::pdparse::CompatMode;

    const H: &str = "#N canvas 0 0 400 300 10;\n#X obj 0 0 loadbang;\n";
    const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    /// A `[metro 1000]` banging one message box `text` into `[print P]`.
    fn metro_msg(text: &str) -> String {
        format!(
            "#X obj 0 0 metro 1000;\n#X msg 0 0 {};\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            text
        )
    }

    fn msg_node(p: &Patch) -> &Node {
        p.nodes.iter().find(|n| n.name == "msg").expect("a msg box")
    }

    /// The run-time queue's prints over the first 10 ms, each `<label>: <atoms>` with every symbol as held.
    fn queue_prints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
        Ok(build_queue(&pt(body, mode))?
            .run(48000.0, 480)
            .into_iter()
            .map(|(_, l, v)| {
                let a: Vec<String> = v
                    .iter()
                    .map(|x| match x {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                format!("{}: {}", l, a.join(" "))
            })
            .collect())
    }

    #[test]
    fn a_symbol_holding_an_escaped_space_semi_or_comma_is_one_atom_in_the_pd_modes() {
        // Each text, the symbol the box holds, and that symbol as Pd's print writes it (`atom_string`).
        for (text, sym, printed) in [
            ("symbol x\\ y", "x y", "x\\ y"),
            ("symbol a\\\\\\;b", "a;b", "a\\;b"),
            ("symbol c\\\\\\,d", "c,d", "c\\,d"),
            ("symbol foo\\;bar", "foo;bar", "foo\\;bar"),
            ("symbol x\\,y", "x,y", "x\\,y"),
        ] {
            let body = metro_msg(text);
            for mode in PD {
                let p = pt(&body, mode);
                let n = msg_node(&p);
                assert!(!msg::is_seq_msg_in(mode, n), "{} {:?}", text, mode);
                let sp = msg::split_msg_in(mode, n).unwrap();
                assert!(sp.remote.is_empty(), "{} {:?}", text, mode);
                assert_eq!(sp.local.len(), 1, "{} {:?}", text, mode);
                let atoms = parse_msg_tokens(mode, n, &sp.local[0], true).unwrap();
                assert_eq!(
                    atoms,
                    [
                        BoxAtom::Lit(MAtom::Sym("symbol".into())),
                        BoxAtom::Lit(MAtom::Sym(sym.into()))
                    ],
                    "{} {:?}",
                    text,
                    mode
                );
                assert_eq!(
                    queue_prints(&body, mode).unwrap(),
                    [format!("P: symbol {}", printed)],
                    "{} {:?}",
                    text,
                    mode
                );
            }
        }
    }

    /// hvcc mode keeps pd2hv's reading: `a\\\;b` is the message `symbol a\\` and a `;` remote message to `b`, and
    /// `x y` is two atoms.
    #[test]
    fn hvcc_mode_splits_the_escaped_texts_as_pd2hv() {
        let p = pt(&metro_msg("symbol a\\\\\\;b"), CompatMode::Hvcc);
        let n = msg_node(&p);
        assert!(msg::is_seq_msg_in(CompatMode::Hvcc, n));
        let sp = msg::split_msg_in(CompatMode::Hvcc, n).unwrap();
        assert_eq!(sp, split_msg(n).unwrap());
        assert_eq!(sp.local, [vec!["symbol".to_string(), "a\\\\".to_string()]]);
        assert_eq!(sp.remote, [("b".to_string(), Vec::new())]);
        let p = pt(&metro_msg("symbol x\\ y"), CompatMode::Hvcc);
        let n = msg_node(&p);
        assert!(!msg::is_seq_msg_in(CompatMode::Hvcc, n));
        assert_eq!(
            msg::split_msg_in(CompatMode::Hvcc, n).unwrap().local,
            [vec!["symbol".to_string(), "x".to_string(), "y".to_string()]]
        );
    }

    /// A whole `\,` / `\;` atom still sequences the box in every mode, its parts split as before; a remote part's
    /// receiver name holding an escaped space is refused by name in the pd modes.
    #[test]
    fn a_whole_separator_atom_still_sequences_the_box() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
            for text in ["1 \\, 2 \\; xq 3", "\\; xq 1", "symbol a\\\\\\;b \\, 2"] {
                let p = pt(&metro_msg(text), mode);
                let n = msg_node(&p);
                assert!(msg::is_seq_msg_in(mode, n), "{} {:?}", text, mode);
                if !mode.follows_pd() || !text.contains("a\\\\") {
                    assert_eq!(
                        msg::split_msg_in(mode, n).unwrap(),
                        split_msg(n).unwrap(),
                        "{} {:?}",
                        text,
                        mode
                    );
                }
            }
        }
        for mode in PD {
            let p = pt(&metro_msg("symbol a\\\\\\;b \\, 2"), mode);
            let sp = msg::split_msg_in(mode, msg_node(&p)).unwrap();
            assert_eq!(
                sp.local,
                [
                    vec!["symbol".to_string(), "a\\\\\\;b".to_string()],
                    vec!["2".to_string()]
                ]
            );
            let p = pt(&metro_msg("1 \\; x\\ y 2"), mode);
            let e = msg::split_msg_in(mode, msg_node(&p)).unwrap_err();
            assert!(
                e.text()
                    .contains("receiver name holds a space, `;` or `,` is not supported"),
                "{}",
                e
            );
        }
    }
}
