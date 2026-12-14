//! hvcc mode's OWL PatchLibrary shapes: a message sent to a table's name (an `[s NAME]`, a message box's `; NAME ...`
//! part) is no writer of the table, as hvcc gives a table no receiver (`tabsig.rs` `hv_writer_of`), so the readers read
//! its saved `#A` points; the pd modes keep the refusal of one that can come after load. An unconnected `hip~` / `lop~` signal inlet reads hvcc's zero
//! buffer (`resolve.rs` `HV_ZERO_INLET_CLASSES`); other classes keep the refusal. The rows against hvcc's own C are
//! the compliance suite's `tests/cases/hvplib.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", p).map(|_| ());
    r.expect_err("lowers").into_text()
}

/// `[sig~ 2] -> [READER t] -> [dac~]` over the saved 4-point table `t` (box 4), with `extra` as boxes 3.. (wired by
/// `wires`).
fn reader(class: &str, extra: &str, wires: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 2;\n#X obj 20 50 {class} t;\n#X obj 20 80 dac~;\n{extra}\
         #N canvas 0 0 450 300 (subpatch) 0;\n#X array t 4 float 3;\n#A 0 0.1 0.2 0.3 0.4;\n\
         #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 300 20 graph;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n{wires}"
    )
}

/// The messages to the table's name hvcc delivers to the `[r t]` boxes only, at load (a `loadbang` box 3).
const SENDS: [(&str, &str); 4] = [
    (
        "#X obj 0 0 loadbang;\n#X msg 0 0 \\; t 0 1 2;\n",
        "#X connect 3 0 4 0;\n",
    ),
    (
        "#X obj 0 0 loadbang;\n#X msg 0 0 \\; t sinesum 4 1 0.5;\n",
        "#X connect 3 0 4 0;\n",
    ),
    (
        "#X obj 0 0 loadbang;\n#X msg 0 0 0 1 2;\n#X obj 0 0 s t;\n#X obj 0 0 r t;\n#X obj 0 0 print rt;\n",
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n",
    ),
    ("#X obj 0 0 send t;\n", ""),
];

/// The left channel of `p`'s ctx module over 64 samples (48 kHz), JIT-executed (a table reader's points live in the
/// ctx: `pdlang_render` does not run it).
fn run_ctx(p: &Patch) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    unsafe { init.call(cp, 48000.0) };
    unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    out[..64].to_vec()
}

/// hvcc mode: a `tabread~` reads the saved points with a `[send t]` beside it (index 2: 0.3). The load-time
/// messages of the other shapes run in the control plan, which this JIT run does not drive: the suite's `hvplib`
/// rows measure them against hvcc's C.
#[test]
fn hv_sends_to_a_table_name_leave_its_points() {
    let (extra, wires) = SENDS[3];
    let out = run_ctx(&patch(&reader("tabread~", extra, wires), CompatMode::Hvcc));
    assert!(out.iter().all(|v| *v == 0.3), "{extra}: {:?}", &out[..4]);
}

/// hvcc mode: `tabread4~` and `tabosc4~` over the same table lower too (the same writer scan). The `tabosc4~` takes
/// no signal (hvcc's `phasor~` inside it lowers only a constant frequency): its `sig~` wire is dropped.
#[test]
fn hv_sends_to_a_table_name_lower_every_reader() {
    for class in ["tabread4~", "tabosc4~"] {
        for (extra, wires) in SENDS {
            let mut text = reader(class, extra, wires);
            if class == "tabosc4~" {
                text = text.replacen("#X connect 0 0 1 0;\n", "", 1);
            }
            let p = patch(&text, CompatMode::Hvcc);
            let ctx = Context::create();
            let r = build_module_from_graph(&ctx, "m", &p).map(|_| ());
            assert!(r.is_ok(), "{class} {extra}: {:?}", r.err());
        }
    }
}

/// hvcc mode: the table's name anywhere but a receiver's place, and a receiver named at run time, stay refused.
#[test]
fn hv_other_addressers_stay_refused() {
    for (extra, want) in [
        ("#X msg 0 0 \\; other t;\n", "a message box names it"),
        ("#X msg 0 0 \\; \\$1 1;\n", "a receiver named at run time"),
        ("#X obj 0 0 s;\n", "`s` names its receiver at run time"),
        // no timing class: no run-time queue holds the table in cells, so the `tabwrite` stays a refused writer
        ("#X obj 0 0 tabwrite t;\n", "`tabwrite` writes it"),
    ] {
        let e = refusal(&patch(&reader("tabread~", extra, ""), CompatMode::Hvcc));
        assert!(e.contains(want), "{extra}: {e}");
    }
}

/// The pd modes keep each refusal of a message that can come after load: Pd's table receives the message
/// (`garray_list`, `garray_sinesum`). A `sinesum` only load time sends is the table's points from the start
/// (`unit/loadfix.rs`), so that build lowers.
#[test]
fn pd_sends_to_a_table_name_stay_refused() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let load = "#X obj 0 0 loadbang;\n#X msg 0 0 \\; t sinesum 4 1 0.5;\n";
        let ctx = Context::create();
        let p = patch(&reader("tabread~", load, "#X connect 3 0 4 0;\n"), mode);
        let r = build_module_from_graph(&ctx, "m", &p).map(|_| ());
        assert!(r.is_ok(), "{mode:?}: {:?}", r.err());
        for (extra, wires, want) in [
            (
                "#X obj 0 0 r pin;\n#X msg 0 0 \\; t sinesum 4 1 0.5;\n",
                "#X connect 3 0 4 0;\n",
                "a `sinesum` message sent to table `t`",
            ),
            ("#X obj 0 0 send t;\n", "", "`send` sends a message to it"),
        ] {
            let e = refusal(&patch(&reader("tabread~", extra, wires), mode));
            assert!(e.contains(want), "{mode:?} {extra}: {e}");
        }
    }
}

/// `BOX -> *~ (osc~ 330 on its right) -> dac~`, the box's inlet 0 unconnected: hvcc mode builds `hip~` and `lop~` as
/// a zero input (their output, and the product, 0); another class stays refused. (A message edge into the inlet is
/// refused before lowering, by the control layer: "a message edge into a signal-only object is not supported".)
#[test]
fn hv_unconnected_filter_reads_zero() {
    let text = |bx: &str| {
        format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 {bx};\n#X obj 120 20 osc~ 330;\n#X obj 20 60 *~;\n\
             #X obj 20 100 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
             #X connect 2 0 3 1;\n"
        )
    };
    for bx in ["hip~ 800", "lop~ 1000"] {
        let out = run_ctx(&patch(&text(bx), CompatMode::Hvcc));
        assert!(out.iter().all(|v| *v == 0.0), "{bx}: {:?}", &out[..4]);
    }
    let e = refusal(&patch(&text("wrap~"), CompatMode::Hvcc));
    assert!(e.contains("no connection into"), "wrap~: {e}");
}

/// `[pd b: osc~ 440 -> *~ -> s~ x]`, a root `[r~ x]` into `CONSUMER`, `[osc~ 330] -> [dac~]` beside it.
fn dead_send(consumer: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#N canvas 0 22 450 300 b 0;\n#X obj 20 20 osc~ 440;\n#X obj 20 50 *~;\n\
         #X obj 20 80 s~ x;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 20 20 pd b;\n\
         #X obj 20 80 r~ x;\n#X obj 200 80 osc~ 330;\n#X obj 20 180 dac~;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n\
         {consumer}"
    )
}

/// hvcc mode: an `s~` fed only by a `*~` hvcc deletes reads +0 when its `r~` feeds `dac~`, or a `*~` into `dac~`
/// (`resolve.rs` `hv_dead_send`): the output is the other oscillator's alone. Another consumer keeps the refusal; the
/// pd modes keep Pd's product (`x * 0`).
#[test]
fn hv_dead_send_reads_zero() {
    let into_dac = "#X connect 1 0 3 0;\n";
    let into_mul =
        "#X obj 20 140 *~;\n#X obj 120 110 osc~ 220;\n#X connect 1 0 4 0;\n#X connect 5 0 4 1;\n\
                    #X connect 4 0 3 0;\n";
    let alone = run_ctx(&patch(&dead_send(""), CompatMode::Hvcc));
    assert!(alone.iter().any(|v| *v != 0.0));
    for consumer in [into_dac, into_mul] {
        let p = dead_send(consumer);
        assert_eq!(run_ctx(&patch(&p, CompatMode::Hvcc)), alone, "{consumer}");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ctx = Context::create();
            let r = build_module_from_graph(&ctx, "m", &patch(&p, mode)).map(|_| ());
            assert!(r.is_ok(), "{mode:?} {consumer}: {:?}", r.err());
        }
    }
    for consumer in [
        // the `r~` into an `osc~`'s frequency inlet: hvcc's osc~ would keep running with its wire gone
        "#X obj 20 140 osc~;\n#X connect 1 0 4 0;\n#X connect 4 0 3 0;\n",
        // a chain past the `*~`
        "#X obj 20 140 *~;\n#X obj 120 110 osc~ 220;\n#X obj 20 160 +~ 1;\n#X connect 1 0 4 0;\n\
         #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 3 0;\n",
    ] {
        let e = refusal(&patch(&dead_send(consumer), CompatMode::Hvcc));
        assert!(
            e.contains("is deleted by hvcc with its connections"),
            "{consumer}: {e}"
        );
    }
}
