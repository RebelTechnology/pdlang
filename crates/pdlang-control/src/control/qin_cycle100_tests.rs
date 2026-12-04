//! Cycle 100 (w2-qin, BACKLOG B-OP7): `adc~`, an IEM value GUI with a receive name, and extra `delay` creation arguments on the run-time
//! queue path -- the three things behind the "`float` ... value computation is not modelled by the static loadbang schedule; the run-time
//! control queue refuses it: ..." refusals of quadsine, jrp-encrypter and jrp-harm-reso. Quotes `35ea9b65:harness/evidence/qin-cycle100/
//! hvcc_quotes100b.txt` (QI01-QI13); the shapes `35ea9b65:harness/evidence/qin-cycle100/logs/shapes100_*.txt`; the probes
//! `844c83ab:harness/testdata/qin-cycle100/probes/q100*.pd` (rows `hvfpar-q100*-hvcc` of `tests/cases/hvfpar.mk` and `7b0a12d8:harness/forms/sweep-rows-qin100.txt`).

use super::hvcc_test::parse_patch_file;
use super::*;

/// lower::build_graph_module's rewrite order (build.rs), up to the control plan.
fn lowered(text: &str) -> Patch {
    let p = parse_patch_file("t.pd", text).expect("parses");
    let ek = else_knob_as_knob(&p);
    let hvi = lower_hv_init(&ek).expect("hv_init");
    let cyc = drop_cyclone_bitwise_messages(&hvi);
    let (cyc, _w) = drop_plain_inlet_messages(&cyc);
    let cyc = insert_cyclone_cmp_vars(&cyc);
    let cyc = expand_clip_controls(&cyc);
    let cyc = expand_lop_controls(&cyc);
    let cyc = insert_binop_vars(&cyc);
    desugar_gui(&cyc)
}

fn queue_of(text: &str) -> QueuePlan {
    ControlPlan::build(&lowered(text))
        .expect("builds")
        .expect("a plan")
        .queue
        .expect("a run-time queue plan")
}

/// The host messages `name` takes (a bang and 1..=HOST_MAX_FLOATS floats is 5), each an arm of its one host target.
fn host_targets(q: &QueuePlan, name: &str) -> usize {
    q.targets
        .iter()
        .filter(|t| t.host == Some(hv_hash_str(name)))
        .map(|t| (0..=HOST_MAX_FLOATS).filter(|n| t.host_takes(*n)).count())
        .sum()
}

/// q100c with the GUI class and its record spelled by the caller: the GUI's output goes into the RIGHT inlet of a no-arg `*~`
/// (a signal object), its receive name `knob100` has no sender.
fn gui_into_signal(gui_record: &str) -> String {
    format!(
        "#N canvas 0 0 500 300 10;\n#X obj 10 10 {};\n#X obj 10 60 sig~ 0.5;\n#X obj 10 100 *~;\n#X obj 10 140 dac~;\n\
         #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
        gui_record
    )
}

const HSL: &str = "hsl 128 15 0 1 0 0 empty knob100 empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
const VSL: &str = "vsl 15 128 0 127 0 0 empty knob100 empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1";
const NBX: &str =
    "nbx 5 14 -1e+37 1e+37 0 0 empty knob100 empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";
const HRADIO: &str = "hradio 15 1 0 8 empty knob100 empty 0 -8 0 10 #fcfcfc #000000 #000000 0";

/// quadsine's sliders: a value GUI with a receive name nothing sends to, whose output reaches a signal object, is no longer kept as a
/// refused `hsl` (desugar_gui, cycle 52's D102 rule): it is `float 0` plus the `receive` pd2hv adds (QI05 QI09 QI10), and that receive is a
/// host receiver on the run-time queue (a bang and 1..4 floats, hvcc's hash of the name; cycle 93).
#[test]
fn a_value_gui_receive_that_reaches_a_signal_object_is_a_host_receiver() {
    for rec in [HSL, VSL, NBX, HRADIO] {
        let text = gui_into_signal(rec);
        let p = lowered(&text);
        let class = rec.split(' ').next().unwrap();
        assert!(
            !p.nodes.iter().any(|n| n.name == class),
            "{}: the GUI is lowered to its library body",
            class
        );
        assert!(
            p.nodes.iter().any(|n| n.name == "float"),
            "{}: float 0",
            class
        );
        assert!(
            p.nodes
                .iter()
                .any(|n| n.name == "receive" && n.args == vec![Arg::Sym("knob100".to_string())]),
            "{}: the generated receive",
            class
        );
        let q = queue_of(&text);
        assert_eq!(host_targets(&q, "knob100"), 5, "{}", class);
    }
}

/// The GUI's other names are unchanged: a send name and a receive name together (quadsine's `\$0-a \$0-ra` spelling) with a `r` of the
/// send name in the patch.
#[test]
fn a_value_gui_with_both_names_is_lowered_with_a_send_and_a_receive() {
    let text = "#N canvas 0 0 500 300 10;\n#X obj 10 10 hsl 128 15 0 1 0 0 sname rname empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
                #X obj 10 60 sig~ 0.5;\n#X obj 10 100 *~;\n#X obj 10 140 dac~;\n#X obj 250 10 r sname;\n#X obj 250 40 print S;\n\
                #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 4 0 5 0;\n";
    let p = lowered(text);
    assert!(!p.nodes.iter().any(|n| n.name == "hsl"));
    assert!(p.nodes.iter().any(|n| n.name == "send"));
    assert!(p.nodes.iter().any(|n| n.name == "receive"));
    let q = queue_of(text);
    assert_eq!(host_targets(&q, "rname"), 5);
}

/// Kept as they were (B26): two value GUIs that share one receive name (the receiver order of the generated receives is not
/// modelled). A `bng` / `tgl` with a receive name whose output reaches a signal object is a host receiver like an IEM GUI
/// (hostfed_gui_tests).
#[test]
fn the_cases_that_stay_refused_stay_kept() {
    let bng = "#N canvas 0 0 500 300 10;\n#X obj 10 10 bng 15 250 50 0 empty foo empty 17 7 0 10 -1 -1 -1;\n#X obj 10 60 sig~ 0.5;\n\
               #X obj 10 100 *~;\n#X obj 10 140 dac~;\n#X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let p = lowered(bng);
    assert!(
        p.nodes.iter().any(|n| n.name == "receive"),
        "the bng's receive is generated"
    );
    let two = "#N canvas 0 0 500 300 10;\n#X obj 10 10 hsl 128 15 0 1 0 0 empty shared empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
               #X obj 10 40 hsl 128 15 0 1 0 0 empty shared empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n#X obj 10 80 sig~ 0.5;\n\
               #X obj 10 100 *~;\n#X obj 10 140 dac~;\n#X connect 0 0 3 1;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let p = lowered(two);
    assert_eq!(
        p.nodes.iter().filter(|n| n.name == "hsl").count(),
        2,
        "two GUIs on one receive name keep their refusal"
    );
}

/// An unnamed, unconnected-input `hsl` (jrp-encrypter's RelGlide: `float 0` that never fires) is lowered as before.
#[test]
fn an_unnamed_value_gui_is_unchanged() {
    let text = "#N canvas 0 0 500 300 10;\n#X obj 10 10 hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
                #X obj 10 60 + 0.5;\n#X connect 0 0 1 0;\n";
    let p = lowered(text);
    assert!(p.nodes.iter().any(|n| n.name == "float"));
    assert!(!p.nodes.iter().any(|n| n.name == "receive"));
}

/// q100g: an `adc~` beside a control `env~` (jrp-encrypter / jrp-harm-reso reduced). The plan is the run-time queue; the class check with
/// `adc_ok = false` (the render ABI) still refuses the `adc~`, with the B50 text.
const ADC_ENV: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 adc~;\n#X obj 10 120 env~ 64 32;\n#X obj 10 160 f;\n#X obj 120 10 r Go;\n\
#X obj 10 200 / 100;\n#X obj 10 260 *~;\n#X obj 10 300 dac~;\n#X obj 200 160 hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
#X obj 200 200 + 0.5;\n#X connect 0 0 1 0;\n#X connect 0 0 5 0;\n#X connect 1 0 2 1;\n#X connect 3 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 1;\n\
#X connect 5 0 6 0;\n#X connect 0 1 6 1;\n#X connect 7 0 8 0;\n#X connect 8 0 2 1;\n";

#[test]
fn adc_beside_a_control_env_is_a_queue_plan() {
    let p = lowered(ADC_ENV);
    let plan = ControlPlan::build(&p).expect("builds").expect("a plan");
    assert!(plan.queue.is_some());
    assert_eq!(host_targets(plan.queue.as_ref().unwrap(), "Go"), 5);
    // the class check of the render ABI keeps its refusal; the ctx ABI's answer admits the patch
    let e = check_lowered_classes_env(&p, false, true).expect_err("the render ABI refuses adc~");
    assert!(e.contains("`adc~`") && e.contains(B50_NOT_LOWERED), "{}", e);
    check_lowered_classes_env(&p, true, true).expect("the ctx ABI lowers adc~");
}

/// q100h: an `adc~` beside a host-less `metro` counter driving a `lop~` cutoff (the cycle-63 queue entry).
#[test]
fn adc_beside_a_metro_driven_lop_is_a_queue_plan() {
    let text = "#N canvas 0 0 500 300 10;\n#X obj 10 10 adc~;\n#X obj 10 90 lop~ 1000;\n#X obj 10 150 dac~;\n#X obj 150 10 loadbang;\n\
                #X obj 150 40 metro 2;\n#X obj 150 70 f;\n#X obj 200 70 + 1;\n#X obj 200 100 mod 4;\n#X obj 150 130 * 500;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 1 2 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                #X connect 6 0 7 0;\n#X connect 7 0 5 1;\n#X connect 5 0 8 0;\n#X connect 8 0 1 1;\n";
    let plan = ControlPlan::build(&lowered(text))
        .expect("builds")
        .expect("a plan");
    assert!(plan.queue.is_some());
}

/// q100a / q100b: `delay` reads one creation argument (QI11-QI13), so `delay 80 1 msec` is `delay 80`: a host bang at ts 0 prints at
/// 80 ms. Every other libs/pd abstraction keeps the creation-argument refusal until a row proves it (`metro 2 5`).
#[test]
fn delay_extra_creation_args_are_dropped_and_other_abstractions_keep_the_refusal() {
    let t = |obj: &str| {
        format!(
            "#N canvas 0 0 400 300 10;\n#X obj 10 10 r Go;\n#X obj 10 40 {};\n#X obj 10 70 print D;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            obj
        )
    };
    for obj in ["delay 80 1 msec", "delay 2 1", "delay 4 1 2 3 foo"] {
        let q = queue_of(&t(obj));
        assert_eq!(host_targets(&q, "Go"), 5, "{}", obj);
    }
    // the one argument still reads: delay 80 and delay 80 1 msec build the same queue program
    let a = format!(
        "{:?}",
        queue_of(&t("delay 80"))
            .targets
            .iter()
            .map(|x| format!("{:?}", x.body))
            .collect::<Vec<_>>()
    );
    let b = format!(
        "{:?}",
        queue_of(&t("delay 80 1 msec"))
            .targets
            .iter()
            .map(|x| format!("{:?}", x.body))
            .collect::<Vec<_>>()
    );
    assert_eq!(a, b);
    // `del` is another libs/pd file (del.pd): no row of this cycle covers its extra arguments, so it keeps the refusal
    let e = ControlPlan::build(&lowered(&t("del 80 1 msec"))).expect_err("keeps the refusal");
    assert!(e.contains(QUEUE_ARGS_REFUSAL), "{}", e);
}
