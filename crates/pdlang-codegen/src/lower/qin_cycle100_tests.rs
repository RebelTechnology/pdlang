//! Cycle 100 (w2-qin, BACKLOG B-OP7): the signal-graph side of `adc~` beside a control `env~` / a `metro`-driven `lop~` and of an IEM value
//! GUI with a receive name on the run-time queue path. The control-plan side is `control::qin_cycle100_tests`. Probes:
//! `844c83ab:harness/testdata/qin-cycle100/probes/q100*.pd` (rows `hvfpar-q100*-hvcc` of `tests/cases/hvfpar.mk`, `7b0a12d8:harness/forms/sweep-rows-qin100.txt`).

use super::*;

fn patch(t: &str) -> Patch {
    pdlang_front::pdtree::parse_patch_file("t.pd", t).expect("parses")
}

/// q100g: `adc~` L -> `env~ 64 32` -> `f` <- `r Go`; `f` / 100 -> `*~` right inlet; `adc~` L -> `*~` left; an unnamed `hsl` -> `+ 0.5` -> `f`.
const ADC_ENV: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 adc~;\n#X obj 10 120 env~ 64 32;\n#X obj 10 160 f;\n#X obj 120 10 r Go;\n\
#X obj 10 200 / 100;\n#X obj 10 260 *~;\n#X obj 10 300 dac~;\n#X obj 200 160 hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
#X obj 200 200 + 0.5;\n#X connect 0 0 1 0;\n#X connect 0 0 5 0;\n#X connect 1 0 2 1;\n#X connect 3 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 1;\n\
#X connect 5 0 6 0;\n#X connect 0 1 6 1;\n#X connect 7 0 8 0;\n#X connect 8 0 2 1;\n";

/// q100h: `adc~` L -> `lop~ 1000`, whose cutoff a host-less `metro 2` counter sets.
const ADC_METRO_LOP: &str = "#N canvas 0 0 500 300 10;\n#X obj 10 10 adc~;\n#X obj 10 90 lop~ 1000;\n#X obj 10 150 dac~;\n#X obj 150 10 loadbang;\n\
#X obj 150 40 metro 2;\n#X obj 150 70 f;\n#X obj 200 70 + 1;\n#X obj 200 100 mod 4;\n#X obj 150 130 * 500;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 1 2 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
#X connect 6 0 7 0;\n#X connect 7 0 5 1;\n#X connect 5 0 8 0;\n#X connect 8 0 1 1;\n";

/// q100c: an `hsl` receive name nothing sends to, into the RIGHT inlet of a no-arg `*~` (quadsine's sliders).
const HSL_INTO_BINOP: &str = "#N canvas 0 0 500 300 10;\n#X obj 10 10 hsl 128 15 0 1 0 0 empty knob100 empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
#X obj 10 60 sig~ 0.5;\n#X obj 10 100 *~;\n#X obj 10 140 dac~;\n#X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// The ctx ABI lowers both `adc~` patches (an input buffer, `pdlang_process_in`; the queue's `pdlang_send`); the render ABI keeps its
/// refusal naming the `adc~`, whatever route the control part took (lower runs the class check with the ABI's own answer).
#[test]
fn adc_with_a_queue_lowers_on_the_ctx_abi_and_is_refused_on_the_render_abi() {
    for (what, text) in [("env~", ADC_ENV), ("metro lop~", ADC_METRO_LOP)] {
        let p = patch(text);
        let c = Context::create();
        let m = build_ctx_module_from_graph_seeded(&c, "t", &p, None)
            .unwrap_or_else(|e| panic!("{}: ctx ABI: {}", what, e));
        m.verify().expect("verifies");
        assert!(m.get_function("pdlang_process_in").is_some(), "{}", what);
        // Every ctx module defines `pdlang_send`; the `env~` patch's is the real one.
        let stub = super::abi::test_proc::is_zero_stub(&m, "pdlang_send");
        assert!(stub.is_some(), "{}", what);
        assert!(stub == Some(false) || what == "metro lop~", "{}", what);
        let c2 = Context::create();
        let e = build_module_from_graph_seeded(&c2, "t", &p, None)
            .err()
            .unwrap_or_else(|| panic!("{}: the render ABI must refuse adc~", what));
        assert!(e.contains("adc~"), "{}: {}", what, e);
    }
}

/// q100c: the GUI's receive is a host receiver on the ctx ABI (`pdlang_send` and the descriptor `pdlang_param_info`
/// exported); on the render ABI it compiles too (the receive never fires there, the stderr warning says so).
#[test]
fn a_value_gui_receive_into_the_signal_graph_lowers_on_both_abis() {
    let p = patch(HSL_INTO_BINOP);
    let c = Context::create();
    let m = build_ctx_module_from_graph_seeded(&c, "t", &p, None).expect("ctx ABI lowers");
    m.verify().expect("verifies");
    use super::abi::test_proc::is_zero_stub;
    assert_eq!(is_zero_stub(&m, "pdlang_send"), Some(false));
    assert_eq!(is_zero_stub(&m, "pdlang_param_info"), Some(false));
    let c2 = Context::create();
    let m2 = build_module_from_graph_seeded(&c2, "t", &p, None).expect("render ABI lowers");
    m2.verify().expect("verifies");
}
