//! Vanilla Pd's `switch~` without reblocking in libpd / pdlang mode
//! (pure-data f009fd8d src/d_ugen.c:254-296, :301-338, src/g_io.c:667-676; `lower::switch`). A switched-off canvas
//! outputs zeros and does not advance; a float switches it at a tick start; every shape pdlang does not build is refused
//! with its own text naming `switch~`; hvcc mode keeps its refusal.
use crate::lower::*;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn patch(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &patch(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// Render `total` samples of the left channel through the ctx ABI, `part` samples per call.
fn render(text: &str, mode: CompatMode, total: usize, part: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &patch(text, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        extern "C" fn quiet(_: *mut u8, _: *const u8, _: u32, _: *const u8, _: i32) {}
        ee.add_global_mapping(&f, quiet as *const () as usize);
    }
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let mut l = Vec::new();
    unsafe { init.call(cp, 48000.0) };
    let mut left = total;
    while left > 0 {
        let c = left.min(part);
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c]);
        left -= c;
    }
    l
}

/// A `pd sw` sub-patch: `phasor~ 1000 -> outlet~`, its `switch~` fed by `[del D]` -> `[1(` (D ms after load; none
/// when `on_ms` is None), out to the root `dac~`; plus an idle `[r pin] -> [print p]` (the run-time queue route).
fn sub(on_ms: Option<u32>) -> String {
    let mut s = String::from(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 20 20 phasor~ 1000;\n#X obj 20 60 outlet~;\n\
         #X obj 100 20 inlet;\n#X obj 100 60 switch~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X restore 20 60 pd sw;\n\
         #X obj 20 100 dac~;\n#X obj 200 20 r pin;\n#X obj 200 50 print p;\n",
    );
    s += "#X obj 100 10 loadbang;\n#X obj 100 30 del 1;\n#X msg 100 40 1;\n";
    s += "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n";
    if let Some(ms) = on_ms {
        s = s.replace("del 1", &format!("del {}", ms));
        s += "#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 0 0;\n";
    }
    s
}

#[test]
fn a_switch_canvas_is_off_at_load_and_silent() {
    for mode in PD_MODES {
        let l = render(&sub(None), mode, 512, 64);
        assert!(l.iter().all(|x| *x == 0.0), "{:?}", mode);
    }
}

#[test]
fn a_float_turns_it_on_at_a_tick_start_and_its_phasor_starts_from_zero() {
    // del 2 at 48 kHz = 96 samples: Pd runs it in the sched_tick of the tick holding it (m_sched.c:365-389), before
    // that tick's DSP: from sample 64 the canvas runs; its phasor~ (state not advanced while off) outputs 0 there.
    for mode in PD_MODES {
        let l = render(&sub(Some(2)), mode, 512, 64);
        assert!(
            l[..64].iter().all(|x| *x == 0.0),
            "{:?} {:?}",
            mode,
            &l[56..72]
        );
        assert_eq!(l[64], 0.0, "{:?}", mode);
        assert!(l[65] > 0.0 && l[65] < 0.05, "{:?} {}", mode, l[65]);
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = lower(ROOT, CompatMode::Hvcc).expect_err("refused");
    assert!(
        e.text()
            .contains("class `switch~` is not lowered by pdlang")
            && e.text().contains("hvcc rejects it too"),
        "{}",
        e
    );
}

/// The root-canvas probe of tests/tools/forms/vanilla.py: `switch~ 64` alone with `[r pin]` into it.
const ROOT: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 r pin;\n#X obj 100 10 sig~ 1;\n#X obj 100 40 *~ 0;\n\
#X obj 10 360 dac~;\n#X obj 200 150 switch~ 64;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 0 0 4 0;\n";

#[test]
fn the_root_canvas_box_probe_is_lowered() {
    for mode in PD_MODES {
        lower(ROOT, mode).expect("lowers");
    }
}

/// A canvas holding `body` (objects after `[switch~ ARGS]` = object 0 and `[inlet]` = object 1 -> switch~).
fn refused(args: &str, body: &str, conns: &str) -> String {
    let t = format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~{};\n#X obj 100 20 inlet;\n{}\
         #X connect 1 0 0 0;\n{}#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 20 20 loadbang;\n#X msg 20 40 1;\n\
         #X obj 200 20 r pin;\n#X obj 200 50 print p;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X connect 4 0 5 0;\n",
        args, body, conns
    );
    let mut out = None;
    for mode in PD_MODES {
        let e = lower(&t, mode).expect_err("refused");
        assert!(
            e.text().contains("`switch~`") || e.text().contains("switch~"),
            "{}",
            e
        );
        if let Some(o) = &out {
            assert_eq!(o, &e, "the same text in both pd modes");
        }
        out = Some(e);
    }
    out.unwrap().into_text()
}

#[test]
fn reblocking_arguments_are_refused() {
    // A period that is no power of two, an overlap above 4 or a hop below one tick, resampling, an offset; below one
    // tick, a block that is no power of two, an overlap above 1, resampling or an offset.
    for a in [
        " 192",
        " 1024 8",
        " 128 4",
        " 128 1 2",
        " 128 1 1 3",
        " 24",
        " 16 2",
        " 16 1 2",
        " 16 1 1 3",
        " 64 2",
        " 64 1 2",
        " 64 1 0.5",
        " 64 1 1 3",
        " foo",
    ] {
        let e = refused(a, "", "");
        assert!(e.contains(switch::SWITCH_ARGS_REFUSAL), "{}: {}", a, e);
    }
    for a in ["", " 64", " 64 1 1", " 0", " 64 1 1 0"] {
        let t = format!(
            "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~{};\n#X obj 20 20 osc~ 100;\n\
             #X obj 20 60 outlet~;\n#X connect 1 0 2 0;\n#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X connect 0 0 1 0;\n",
            a
        );
        for mode in PD_MODES {
            lower(&t, mode).unwrap_or_else(|e| panic!("{:?} `switch~{}`: {}", mode, a, e));
        }
    }
}

#[test]
fn a_set_message_is_refused() {
    for a in ["", " 128", " 256 4"] {
        let e = refused(a, "#X msg 200 20 set 64 1 1;\n", "#X connect 2 0 0 0;\n");
        assert!(e.contains(switch::SWITCH_SET_REFUSAL), "{}: {}", a, e);
    }
}

#[test]
fn two_switches_in_one_canvas_are_refused() {
    for a in ["", " 128", " 256 4"] {
        for second in ["switch~", "block~"] {
            let e = refused(a, &format!("#X obj 200 60 {};\n", second), "");
            assert!(
                e.contains(switch::SWITCH_TWO_REFUSAL),
                "{}{}: {}",
                a,
                second,
                e
            );
        }
    }
}

/// `[sig~ 1] -> [rpole~ 1]` (sample `n` holds `n + 1`) into `[pd sw]`: `inlet~ -> outlet~` under `[switch~ ARGS]`,
/// whose sources `conns` wires from `[loadbang]` (object 3), `[del 2]` (4), `[1(` (5) and `[0(` (6); out to the left
/// channel.
fn region_sw(args: &str, conns: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 sig~ 1;\n#X obj 20 40 rpole~ 1;\n#N canvas 0 0 300 200 sw 0;\n\
         #X obj 20 20 inlet~;\n#X obj 20 60 outlet~;\n#X obj 100 60 switch~{};\n#X obj 100 10 loadbang;\n\
         #X obj 100 30 del 2;\n#X msg 100 40 1;\n#X msg 140 40 0;\n#X connect 0 0 1 0;\n{}#X restore 20 60 pd sw;\n\
         #X obj 20 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        args, conns
    )
}

#[test]
fn a_region_switch_runs_only_on_a_due_tick_it_is_on() {
    // On at the start of tick 1 (del 2 = 96 samples, run in tick 1's sched_tick): `switch~ 128` (period 2) first runs
    // at tick 2, whose output is the input of tick 1 (the window's latency N - 64); ticks 0 and 1 are silent.
    let on = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n";
    for mode in PD_MODES {
        let l = render(&region_sw(" 128", on), mode, 512, 64);
        assert!(
            l[..128].iter().all(|x| *x == 0.0),
            "{:?} {:?}",
            mode,
            &l[..8]
        );
        let want: Vec<f32> = (64..448).map(|n| (n + 1) as f32).collect();
        assert_eq!(&l[128..], &want[..], "{:?}", mode);
    }
    // Off from load: no source, or only `[0(`; the rings run, the body never does.
    for conns in ["", "#X connect 3 0 6 0;\n#X connect 6 0 2 0;\n"] {
        for mode in PD_MODES {
            let l = render(&region_sw(" 128", conns), mode, 512, 64);
            assert!(l.iter().all(|x| *x == 0.0), "{:?} {:?}", mode, conns);
        }
    }
}

#[test]
fn an_overlapping_region_switch_on_from_load_renders_as_its_block() {
    // `switch~ 256 2` turned on by the loadbang runs every hop from the first tick, as `block~ 256 2` does: the same
    // overlap-add, so the same samples (each input sample twice, `N - 64` later).
    let on = "#X connect 3 0 5 0;\n#X connect 5 0 2 0;\n";
    let sw = region_sw(" 256 2", on);
    let blk = region_sw(" 256 2", "").replace("switch~ 256 2", "block~ 256 2");
    for mode in PD_MODES {
        for part in [64, 512] {
            let a = render(&sw, mode, 2048, part);
            let b = render(&blk, mode, 2048, part);
            assert_eq!(a, b, "{:?} part {}", mode, part);
            assert_eq!(a[256], 2.0 * 65.0, "{:?} part {}", mode, part);
        }
    }
}

#[test]
fn a_region_switch_refuses_a_bang_source_a_bang_tilde_and_the_root_canvas() {
    // A `[bang(`: Pd runs the canvas at once, off the tick grid (`block_bang`). The same at an overlap above 1.
    for a in [" 128", " 256 2"] {
        let e = refused(
            a,
            "#X obj 100 100 loadbang;\n#X msg 100 120 bang;\n",
            "#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n",
        );
        assert!(e.contains(switch::SWITCH_BANG_REFUSAL), "{}: {}", a, e);
        let t = region_sw(a, "#X obj 200 10 bang~;\n");
        for mode in PD_MODES {
            let e = lower(&t, mode).expect_err("refused").into_text();
            assert!(
                e.contains(switch::SWITCH_REGION_BANG_TILDE_REFUSAL),
                "{:?}{}: {}",
                mode,
                a,
                e
            );
        }
    }
    for mode in PD_MODES {
        let root = ROOT.replace("switch~ 64", "switch~ 128");
        let e = lower(&root, mode).expect_err("refused").into_text();
        assert!(e.contains(switch::SWITCH_ARGS_REFUSAL), "{:?}: {}", mode, e);
    }
}

#[test]
fn a_switch_below_one_tick_is_a_gated_canvas_below_one_tick() {
    // `switch~ N` (N < 64) on from load renders as `block~ N` (no latency below one tick); turned off at the start of
    // tick 1 by `[del 2] -> [0(`, the canvas outputs zeros from there.
    let on = "#X connect 3 0 5 0;\n#X connect 5 0 2 0;\n";
    let off =
        "#X connect 3 0 5 0;\n#X connect 5 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 6 0;\n\
               #X connect 6 0 2 0;\n";
    for a in [" 16", " 1", " 32 1 1 0", " 2 0 0"] {
        let blk = region_sw(a, "").replace("switch~", "block~");
        for mode in PD_MODES {
            let want = render(&blk, mode, 512, 64);
            assert_eq!(want[100], 101.0, "{:?}{}", mode, a);
            assert_eq!(
                render(&region_sw(a, on), mode, 512, 64),
                want,
                "{:?}{}",
                mode,
                a
            );
            let l = render(&region_sw(a, off), mode, 512, 64);
            assert_eq!(&l[..64], &want[..64], "{:?}{}", mode, a);
            assert!(l[64..].iter().all(|x| *x == 0.0), "{:?}{}", mode, a);
            assert!(render(&region_sw(a, ""), mode, 512, 64)
                .iter()
                .all(|x| *x == 0.0));
        }
    }
    // A `phasor~` inside does not advance while off: on at the start of tick 1, it starts from 0 there.
    for mode in PD_MODES {
        let l = render(
            &sub(Some(2)).replace("switch~;", "switch~ 16;"),
            mode,
            512,
            64,
        );
        assert!(l[..65].iter().all(|x| *x == 0.0), "{:?}", mode);
        assert!(l[65] > 0.0 && l[65] < 0.05, "{:?} {}", mode, l[65]);
    }
}

/// `[pd sw]` holding `body` after `[switch~ ARGS]` (object 0) and `[r swq]` (object 1, a receive only the host sends
/// to) into it, `conns` its wires.
fn sub_tick_sw(args: &str, body: &str, conns: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 sig~ 1;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~{};\n\
         #X obj 100 20 r swq;\n{}#X connect 1 0 0 0;\n{}#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        args, body, conns
    )
}

#[test]
fn a_switch_below_one_tick_refuses_a_bang_source_even_on_a_stateless_canvas() {
    // `inlet~ -> outlet~` holds no state: a plain `switch~` takes a bang source there, one below one tick does not (Pd
    // runs the canvas once at the bang, off the grid of its runs). A host-only receive or a float source builds.
    let body =
        "#X obj 20 20 inlet~;\n#X obj 20 60 outlet~;\n#X obj 200 20 r other;\n#X obj 200 40 t b;\n";
    let lets = "#X connect 2 0 3 0;\n";
    let bang = "#X connect 4 0 5 0;\n#X connect 5 0 0 0;\n";
    for mode in PD_MODES {
        lower(&sub_tick_sw("", body, &format!("{}{}", lets, bang)), mode).expect("lowers");
        for a in [" 16", " 1"] {
            let e = lower(&sub_tick_sw(a, body, &format!("{}{}", lets, bang)), mode)
                .expect_err("refused")
                .into_text();
            assert!(
                e.contains(switch::SWITCH_BANG_REFUSAL),
                "{:?}{}: {}",
                mode,
                a,
                e
            );
            lower(&sub_tick_sw(a, body, lets), mode).expect("lowers");
        }
    }
}

#[test]
fn a_switch_below_one_tick_keeps_the_refusals_of_both_canvases() {
    let cases: [(&str, &str, &str); 4] = [
        // A class the canvas below one tick refuses, which a plain switched canvas holds.
        (
            "#X obj 20 20 inlet~;\n#X obj 20 40 hip~ 100;\n#X obj 20 60 outlet~;\n",
            "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            "a canvas below one tick (`block~ 16`) holds `hip~`",
        ),
        // A class a switched canvas refuses, which a canvas below one tick holds.
        (
            "#X obj 20 20 inlet~;\n#X obj 20 40 delwrite~ pswtd 10;\n#X obj 20 60 vd~ pswtd;\n#X obj 20 80 outlet~;\n",
            "#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n",
            switch::SWITCH_CLASS_REFUSAL,
        ),
        (
            "#X obj 20 20 inlet~;\n#X obj 20 40 tabsend~ pswtt;\n#X obj 20 60 outlet~;\n",
            "#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n",
            switch::SWITCH_SUB_TICK_TABSEND_REFUSAL,
        ),
        (
            "#X obj 20 20 inlet~;\n#X obj 20 40 bang~;\n#X obj 20 60 outlet~;\n",
            "#X connect 2 0 4 0;\n",
            switch::SWITCH_CLASS_REFUSAL,
        ),
    ];
    for (body, conns, want) in cases {
        let t = sub_tick_sw(" 16", body, conns).replace(
            "#X obj 20 100 dac~;\n",
            "#X obj 20 100 dac~;\n#X obj 300 20 table pswtt 64;\n",
        );
        for mode in PD_MODES {
            let e = lower(&t, mode).expect_err("refused").into_text();
            assert!(e.contains(want), "{:?} {}: {}", mode, want, e);
        }
    }
}

#[test]
fn a_reblocking_switch_nested_with_a_switch_is_refused() {
    // A region (`switch~ 128`) or a canvas below one tick (`switch~ 32`) inside a plain `switch~` canvas, and a plain
    // `switch~` canvas inside a region.
    for (outer, inner) in [("", " 128"), ("", " 32"), (" 128", "")] {
        let e = refused(
            outer,
            &format!(
                "#N canvas 0 0 200 100 in 0;\n#X obj 10 10 switch~{};\n#X restore 200 100 pd in;\n",
                inner
            ),
            "",
        );
        assert!(
            e.contains(switch::SWITCH_NESTED_REFUSAL),
            "{:?} {:?}: {}",
            outer,
            inner,
            e
        );
    }
}

/// `[pd o]` with a `switch~` (root inlet 0) holding `[pd i]` with a `switch~` (root inlet 1) and `body` (its objects
/// numbered from 2, after `[inlet]` and `[switch~]`; `conns` its wires), `[pd i]`'s first outlet out through `[pd o]`
/// to the root `dac~`. The root turns the switch of inlet `late` on 5 ms after load and the other at load.
fn nested(body: &str, conns: &str, late: usize) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 o 0;\n#X obj 100 20 inlet;\n#X obj 100 60 switch~;\n\
         #N canvas 0 0 300 200 i 0;\n#X obj 100 20 inlet;\n#X obj 100 60 switch~;\n{}#X connect 0 0 1 0;\n{}\
         #X restore 20 100 pd i;\n#X obj 20 140 outlet~;\n#X obj 200 20 inlet;\n#X connect 0 0 1 0;\n\
         #X connect 4 0 2 0;\n#X connect 2 0 3 0;\n#X restore 20 60 pd o;\n#X obj 20 100 dac~;\n\
         #X obj 20 20 loadbang;\n#X msg 20 40 1;\n#X obj 100 20 del 5;\n#X msg 100 40 1;\n#X obj 200 20 r pin;\n\
         #X obj 200 50 print p;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 {};\n#X connect 2 0 4 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 0 {};\n#X connect 6 0 7 0;\n",
        body,
        conns,
        1 - late,
        late
    )
}

#[test]
fn a_nested_switch_canvas_runs_only_while_every_switch_around_it_is_on() {
    // A `line~` ramp sent at load in the inner canvas: whichever switch comes on 5 ms later (240 samples, the tick
    // from sample 192), the ramp starts there from 0 (Pd's `block_prolog` skips the inner canvas's code while either
    // is off, src/d_ugen.c:301-321).
    let body =
        "#X obj 20 10 loadbang;\n#X msg 20 30 1 10;\n#X obj 20 60 line~;\n#X obj 20 100 outlet~;\n";
    let conns = "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for late in [0, 1] {
        for mode in PD_MODES {
            let l = render(&nested(body, conns, late), mode, 512, 64);
            assert!(l[..193].iter().all(|x| *x == 0.0), "{} {:?}", late, mode);
            assert!(
                l[193] > 0.0 && l[193] < 0.01,
                "{} {:?} {}",
                late,
                mode,
                l[193]
            );
        }
    }
}

#[test]
fn a_nested_canvas_builds_the_writers_receives_print_and_signal_to_control_objects() {
    // `[phasor~ 300] -> [CLASS]` for a writer, `print~` or signal -> control object, `[CLASS] -> [outlet~]` for a
    // receive or `catch~`, in the inner canvas.
    for (c, reads) in [
        ("tabsend~ t", false),
        ("s~ t", false),
        ("send~ t", false),
        ("throw~ t", false),
        ("r~ t", true),
        ("receive~ t", true),
        ("catch~ t", true),
        ("print~", false),
        ("snapshot~", false),
        ("env~", false),
        ("threshold~ 0.5 10 0.1 10", false),
    ] {
        let conns = if reads {
            "#X connect 3 0 4 0;\n"
        } else {
            "#X connect 2 0 3 0;\n"
        };
        let t = nested(
            &format!(
                "#X obj 120 10 phasor~ 300;\n#X obj 20 10 {};\n#X obj 20 100 outlet~;\n#X obj 220 10 table t 64;\n",
                c
            ),
            conns,
            0,
        );
        for mode in PD_MODES {
            lower(&t, mode).unwrap_or_else(|e| panic!("{} {:?}: {}", c, mode, e));
        }
    }
}

#[test]
fn a_nested_catch_reads_its_own_canvas_throw_in_pds_order() {
    // `[sig~ 1] -> [throw~ t]` and `[catch~ t] -> [outlet~]` in the inner canvas, both switches on from the tick at
    // sample 192: a throw~ created after the catch~ is read in the same block, one created before it in the next, and
    // nothing was thrown while either switch was off.
    let after = "#X obj 20 10 catch~ t;\n#X obj 120 10 sig~ 1;\n#X obj 120 40 throw~ t;\n#X obj 20 100 outlet~;\n";
    let after_c = "#X connect 2 0 5 0;\n#X connect 3 0 4 0;\n";
    let before = "#X obj 120 10 sig~ 1;\n#X obj 120 40 throw~ t;\n#X obj 20 10 catch~ t;\n#X obj 20 100 outlet~;\n";
    let before_c = "#X connect 4 0 5 0;\n#X connect 2 0 3 0;\n";
    for late in [0, 1] {
        for mode in PD_MODES {
            let a = render(&nested(after, after_c, late), mode, 512, 64);
            assert!(a[..192].iter().all(|x| *x == 0.0), "{} {:?}", late, mode);
            assert!(a[192..].iter().all(|x| *x == 1.0), "{} {:?}", late, mode);
            let b = render(&nested(before, before_c, late), mode, 512, 64);
            assert!(b[..256].iter().all(|x| *x == 0.0), "{} {:?}", late, mode);
            assert!(b[256..].iter().all(|x| *x == 1.0), "{} {:?}", late, mode);
        }
    }
}

#[test]
fn a_nested_canvas_refuses_a_c_external_and_a_throw_of_another_switched_canvas() {
    let ext = nested(
        "#X obj 120 10 phasor~ 300;\n#X obj 20 10 lrshift~ 1;\n#X obj 20 100 outlet~;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        0,
    );
    // A `catch~` of the inner canvas fed by a `throw~` of the outer one, and the reverse: they run under different
    // flags, which the bus sum of the `catch~`'s gate does not take.
    let outer_box = "#X obj 200 20 inlet;\n";
    let catch_in = nested(
        "#X obj 20 10 catch~ t;\n#X obj 20 100 outlet~;\n",
        "#X connect 2 0 3 0;\n",
        0,
    )
    .replacen(
        outer_box,
        "#X obj 200 20 inlet;\n#X obj 300 20 sig~ 1;\n#X obj 300 40 throw~ t;\n#X connect 5 0 6 0;\n",
        1,
    );
    let throw_in = nested(
        "#X obj 120 10 sig~ 1;\n#X obj 120 40 throw~ t;\n#X obj 20 100 outlet~;\n",
        "#X connect 2 0 3 0;\n",
        0,
    )
    .replacen(
        outer_box,
        "#X obj 200 20 inlet;\n#X obj 300 20 catch~ t;\n",
        1,
    );
    for mode in PD_MODES {
        let e = lower(&ext, mode).expect_err("external").into_text();
        assert!(
            e.contains(&format!(
                "`lrshift~` {}",
                switch::SWITCH_NESTED_CLASS_REFUSAL
            )),
            "{:?}: {}",
            mode,
            e
        );
        for (what, t) in [("catch~ inside", &catch_in), ("throw~ inside", &throw_in)] {
            let e = lower(t, mode).expect_err(what).into_text();
            assert!(
                e.contains("`catch~` (node") && e.contains(switch::SWITCH_READ_REFUSAL),
                "{} {:?}: {}",
                what,
                mode,
                e
            );
        }
    }
}

#[test]
fn an_unmodelled_class_inside_is_refused() {
    for c in ["dac~", "vd~ p155v", "delread4~ p155v"] {
        let e = refused("", &format!("#X obj 200 60 {};\n", c), "");
        let cls = c.split(' ').next().unwrap();
        assert!(
            e.contains(&format!("`{}` {}", cls, switch::SWITCH_CLASS_REFUSAL)),
            "{}: {}",
            c,
            e
        );
    }
}

#[test]
fn a_message_into_a_stateful_kernel_inside_is_built() {
    // A frequency into an `osc~` / `phasor~`, a phase into its inlet 1, a `seed` into a `noise~`, each -> outlet~.
    for (c, m, inlet) in [
        ("osc~", "440", 0),
        ("osc~", "0.25", 1),
        ("phasor~", "440", 0),
        ("phasor~", "0.25", 1),
        ("noise~", "seed 7", 0),
    ] {
        let t = built(
            &format!(
                "#X obj 200 60 {};\n#X obj 200 100 outlet~;\n#X msg 200 20 {};\n",
                c, m
            ),
            &format!("#X connect 4 0 2 {};\n#X connect 2 0 3 0;\n", inlet),
        );
        for mode in PD_MODES {
            lower(&t, mode).unwrap_or_else(|e| panic!("{:?} `{}` `{}`: {}", mode, c, m, e));
        }
    }
}

#[test]
fn a_message_driven_oscillator_inside_holds_its_phase_while_off() {
    // A loadbang `[1000(` into an `osc~` / `phasor~` of the canvas makes it message-driven (its sample is made before
    // the gate): Pd skips its perform while the canvas is off (src/d_osc.c), so the ticks on are those of the same
    // canvas never switched off, the off ticks removed.
    for c in ["phasor~ 1000", "osc~ 1000"] {
        let sub = format!(
            "#X obj 20 20 {};\n#X obj 20 60 outlet~;\n#X obj 120 20 loadbang;\n#X msg 120 40 1000;\n",
            c
        );
        let conns = "#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n";
        for mode in PD_MODES {
            let a = render(&del_patch(&sub, conns, "", true), mode, 512, 64);
            let b = render(&del_patch(&sub, conns, "", false), mode, 512, 64);
            assert!(
                b[64..].iter().any(|x| *x != 0.0),
                "{} {:?}: audible",
                c,
                mode
            );
            assert_eq!(a[..64], b[..64], "{} {:?}", c, mode);
            assert!(a[64..192].iter().all(|x| *x == 0.0), "{} {:?}", c, mode);
            assert_eq!(a[192..], b[64..384], "{} {:?}", c, mode);
        }
    }
}

#[test]
fn a_bang_source_into_a_stateful_canvas_is_refused() {
    // [inlet] -> switch~ from the root's [r pin] (the host or a patch message may bang it) with an osc~ inside.
    let t = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n\
             #X obj 20 20 osc~ 100;\n#X obj 20 60 outlet~;\n#X connect 1 0 0 0;\n#X connect 2 0 3 0;\n\
             #X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 200 20 r pin;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n";
    for mode in PD_MODES {
        let e = lower(t, mode).expect_err("refused");
        assert!(e.text().contains(switch::SWITCH_BANG_REFUSAL), "{}", e);
    }
    // ... and accepted through [f] (floats only), or into a canvas with no state.
    let f = t
        .replace(
            "#X obj 200 20 r pin;\n",
            "#X obj 200 20 r pin;\n#X obj 200 40 f;\n",
        )
        .replace(
            "#X connect 2 0 0 0;\n",
            "#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n",
        );
    let s = t.replace("osc~ 100", "sig~ 0.5");
    for mode in PD_MODES {
        lower(&f, mode).expect("through [f]");
        lower(&s, mode).expect("stateless");
    }
    // A filter is state too: the same bang source into a canvas holding a lop~ is refused; a clip~ is not state.
    let l = t.replace("#X obj 20 20 osc~ 100;\n", "#X obj 20 20 lop~ 100;\n");
    let c = t.replace("osc~ 100", "clip~ 0.2 0.8");
    for mode in PD_MODES {
        let e = lower(&l, mode).expect_err("a filter is state");
        assert!(e.text().contains(switch::SWITCH_BANG_REFUSAL), "{}", e);
        lower(&c, mode).expect("clip~ is stateless");
    }
}

#[test]
fn a_pipe_float_outlet_into_a_stateful_canvas_is_accepted() {
    // The same canvas fed `[r pin] -> [pipe ARGS]` outlet `o`: a float slot's outlet sends only floats (Pd's
    // `pipe_new`, src/x_time.c:437-514: the last argument is the delay), a symbol or pointer slot's does not.
    let t = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n\
             #X obj 20 20 osc~ 100;\n#X obj 20 60 outlet~;\n#X connect 1 0 0 0;\n#X connect 2 0 3 0;\n\
             #X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 200 20 r pin;\n#X obj 200 40 pipe ARGS;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 OUT 0 0;\n";
    let case = |args: &str, o: &str| t.replace("ARGS", args).replace("OUT", o);
    for args in ["50", "0"] {
        for mode in PD_MODES {
            lower(&case(args, "0"), mode).unwrap_or_else(|e| panic!("[pipe {}]: {}", args, e));
        }
    }
    // A `pipe` with a slot argument passes the switch~ check; the run-time queue refuses it with its own text.
    for (args, o) in [
        ("f 50", "0"),
        ("x 50", "0"),
        ("0 7 50", "0"),
        ("0 7 50", "1"),
        ("s 0 50", "1"),
    ] {
        for mode in PD_MODES {
            let e = lower(&case(args, o), mode).expect_err("the queue's pipe refusal");
            assert!(
                !e.text().contains(switch::SWITCH_BANG_REFUSAL),
                "[pipe {}] outlet {}: {}",
                args,
                o,
                e
            );
        }
    }
    for (args, o) in [("s 50", "0"), ("p 50", "0"), ("0 symbol 50", "1")] {
        for mode in PD_MODES {
            let e = lower(&case(args, o), mode).expect_err("refused");
            assert!(
                e.text().contains(switch::SWITCH_BANG_REFUSAL),
                "[pipe {}] outlet {}: {}",
                args,
                o,
                e
            );
        }
    }
}

/// A canvas holding `body` (objects 2.. after `[switch~]` = 0 and `[inlet]` = 1 -> switch~, its `outlet~` the last
/// object) whose outlet~ reaches the root's `dac~`, switched on at load.
fn built(body: &str, conns: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n{}\
         #X connect 1 0 0 0;\n{}#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 20 20 loadbang;\n#X msg 20 40 1;\n\
         #X obj 200 20 r pin;\n#X obj 200 50 print p;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X connect 4 0 5 0;\n\
         #X connect 0 0 1 0;\n",
        body, conns
    )
}

#[test]
fn the_maths_filters_and_table_readers_are_built_inside() {
    let tables = "#X obj 300 20 table p155t 64;\n";
    for c in [
        "clip~ 0.2 0.8",
        "wrap~",
        "abs~",
        "sqrt~",
        "rsqrt~",
        "q8_sqrt~",
        "q8_rsqrt~",
        "cos~",
        "mtof~",
        "ftom~",
        "dbtopow~",
        "powtodb~",
        "dbtorms~",
        "rmstodb~",
        "exp~",
        "pow~ 2",
        "log~",
        "lop~ 100",
        "hip~ 100",
        "bp~ 800 5",
        "vcf~ 5",
        "slop~ 1000 0.5 0.5 0.5 0.5",
        "rpole~ 0.9",
        "rzero~ 0.5",
        "rzero_rev~ 0.5",
        "cpole~ 0.9 0.1",
        "czero~ 0.9 0.1",
        "czero_rev~ 0.9 0.1",
        "biquad~ 1.8 -0.9 0.1 0.2 0.1",
        "samphold~",
        "tabread~ p155t",
        "tabread4~ p155t",
        "tabreceive~ p155t",
    ] {
        // phasor~ 220 (2) -> the class (3) -> outlet~ (4); tabreceive~ has no inlet
        let feed = if c.starts_with("tabreceive~") {
            ""
        } else {
            "#X connect 2 0 3 0;\n"
        };
        let t = built(
            &format!(
                "#X obj 20 20 phasor~ 220;\n#X obj 20 40 {};\n#X obj 20 60 outlet~;\n{}",
                c, tables
            ),
            &format!("{}#X connect 3 0 4 0;\n", feed),
        );
        for mode in PD_MODES {
            lower(&t, mode).unwrap_or_else(|e| panic!("{:?} `{}`: {}", mode, c, e));
        }
    }
}

#[test]
fn a_message_into_a_filter_inside_is_accepted() {
    // [r x] (5) -> [3000( (6) -> lop~'s cutoff, and -> [clear( (7) into its left inlet: the switch's checks take it
    // (the driver's front-end passes then lower the messages: the gated rows are tests/cases/swclass.mk's).
    let t = built(
        "#X obj 20 20 phasor~ 220;\n#X obj 20 40 lop~ 300;\n#X obj 20 60 outlet~;\n#X obj 200 20 r x;\n\
         #X msg 200 40 3000;\n#X msg 250 40 clear;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 3 1;\n#X connect 5 0 7 0;\n\
         #X connect 7 0 3 0;\n",
    );
    for mode in PD_MODES {
        let p = switch::lower_switches(&patch(&t, mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(p.switched.len(), 1, "{:?}", mode);
    }
    // the same messages into an osc~ are taken too
    let o = t.replace("lop~ 300", "osc~ 300");
    for mode in PD_MODES {
        let p = switch::lower_switches(&patch(&o, mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(p.switched.len(), 1, "{:?}", mode);
    }
}

#[test]
fn a_filter_inside_holds_its_state_while_off() {
    // [sig~ 1] -> [lop~ 100] -> outlet~ in a canvas switched on at 2 ms, off at 4 ms, on again at 8 ms: the lop~ starts
    // from 0 when first on, and when on again steps on from the last output it made, not from where a running filter
    // would be.
    let t = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 20 20 sig~ 1;\n#X obj 20 40 lop~ 100;\n\
             #X obj 20 60 outlet~;\n#X obj 100 20 inlet;\n#X obj 100 60 switch~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n\
             #X obj 200 20 r pin;\n#X obj 200 50 print p;\n#X obj 100 10 loadbang;\n#X obj 100 30 del 2;\n\
             #X msg 100 40 1;\n#X obj 150 30 del 4;\n#X msg 150 40 0;\n#X obj 200 30 del 8;\n#X msg 200 40 1;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 0 0;\n#X connect 4 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 0 0;\n#X connect 4 0 9 0;\n\
             #X connect 9 0 10 0;\n#X connect 10 0 0 0;\n";
    // sigl_ft1 (src/d_filter.c): coef = f * (2 * 3.14159) / sr, in double, stored as a float; feedback 1 - coef.
    let c = (100.0f64 * crate::lower::eval::PD_FILT_TWOPI / 48000.0) as f32;
    let fb = 1.0f32 - c;
    for mode in PD_MODES {
        let l = render(t, mode, 1024, 64);
        let a = l.iter().position(|x| *x != 0.0).expect("on");
        assert_eq!(a % 64, 0, "{:?}: on at a tick start", mode);
        assert!((l[a] - c).abs() < 1e-7, "{:?}: {} vs {}", mode, l[a], c);
        let b = a + l[a..].iter().position(|x| *x == 0.0).expect("off");
        let e = b + l[b..].iter().position(|x| *x != 0.0).expect("on again");
        assert!(
            b % 64 == 0 && e % 64 == 0 && e - b >= 128,
            "{:?}: {} {} {}",
            mode,
            a,
            b,
            e
        );
        let want = fb * l[b - 1] + c;
        assert!(
            (l[e] - want).abs() < 1e-6,
            "{:?}: {} vs {}",
            mode,
            l[e],
            want
        );
    }
}

/// The root of a patch around a `pd sw` canvas holding `sub` (objects 2.. after `[switch~]` = 0 and `[inlet]` = 1 ->
/// switch~, wired by `conns`, its `outlet~` into the root's `dac~`), then the root's `root` objects (from object 5);
/// on at load, off at 2 ms and on again at 5 ms (Pd's ticks 1-2 off at 48 kHz) unless `toggle` is false.
fn del_patch(sub: &str, conns: &str, root: &str, toggle: bool) -> String {
    let mut s = format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n{}\
         #X connect 1 0 0 0;\n{}#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 20 20 loadbang;\n#X msg 20 40 1;\n\
         #X obj 200 20 r pin;\n{}#X obj 300 30 del 2;\n#X msg 300 50 0;\n#X obj 400 30 del 5;\n#X msg 400 50 1;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n",
        sub, conns, root
    );
    let k = 5 + root.lines().count();
    if toggle {
        s += &format!(
            "#X connect 2 0 {a} 0;\n#X connect {a} 0 {b} 0;\n#X connect {b} 0 0 0;\n#X connect 2 0 {c} 0;\n\
             #X connect {c} 0 {d} 0;\n#X connect {d} 0 0 0;\n",
            a = k,
            b = k + 1,
            c = k + 2,
            d = k + 3
        );
    }
    s
}

/// `[phasor~ 1000] -> [delwrite~ p155d 5]` and `[delread~ p155d 1] -> [outlet~]` in the switched canvas.
const DEL_SUB: &str = "#X obj 20 20 phasor~ 1000;\n#X obj 20 60 delwrite~ p155d 5;\n#X obj 120 20 delread~ p155d 1;\n\
#X obj 120 100 outlet~;\n";
const DEL_CONNS: &str = "#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";

#[test]
fn a_delay_line_inside_holds_while_off() {
    // Pd skips the canvas's `delwrite~` and `delread~` while it is off (d_delay.c:120-165, 251-270): the line's write
    // phase and buffer hold, so the ticks on are those of the same canvas never switched off, the off ticks removed.
    for mode in PD_MODES {
        let a = render(&del_patch(DEL_SUB, DEL_CONNS, "", true), mode, 512, 64);
        let b = render(&del_patch(DEL_SUB, DEL_CONNS, "", false), mode, 512, 64);
        assert!(b[64..].iter().any(|x| *x != 0.0), "{:?}: audible", mode);
        assert_eq!(a[..64], b[..64], "{:?}", mode);
        assert!(a[64..192].iter().all(|x| *x == 0.0), "{:?}", mode);
        assert_eq!(a[192..], b[64..384], "{:?}", mode);
    }
}

#[test]
fn a_root_delwrite_read_inside_runs_on_while_off() {
    // A root `[phasor~ 1000] -> [delwrite~]` read by the canvas's `delread~`: the line runs on while the canvas is
    // off, so the ticks on are the unswitched canvas's own ticks.
    let sub = "#X obj 120 20 delread~ p155r 1;\n#X obj 120 100 outlet~;\n";
    let conns = "#X connect 2 0 3 0;\n";
    let root = "#X obj 20 200 phasor~ 1000;\n#X obj 20 240 delwrite~ p155r 5;\n";
    for mode in PD_MODES {
        let mut ta = del_patch(sub, conns, root, true);
        let mut tb = del_patch(sub, conns, root, false);
        for t in [&mut ta, &mut tb] {
            *t += "#X connect 5 0 6 0;\n";
        }
        let a = render(&ta, mode, 512, 64);
        let b = render(&tb, mode, 512, 64);
        assert!(b[64..].iter().any(|x| *x != 0.0), "{:?}: audible", mode);
        assert_eq!(a[..64], b[..64], "{:?}", mode);
        assert!(a[64..192].iter().all(|x| *x == 0.0), "{:?}", mode);
        assert_eq!(a[192..], b[192..], "{:?}", mode);
    }
}

#[test]
fn a_delay_line_inside_read_from_outside_is_refused() {
    // A root `delread~` of the switched canvas's line repeats one block of it while the canvas is off in Pd.
    let root = "#X obj 20 200 delread~ p155d 1;\n";
    for mode in PD_MODES {
        let t = del_patch(DEL_SUB, DEL_CONNS, root, true);
        let e = lower(&t, mode).expect_err("refused");
        assert!(
            e.text().contains(switch::SWITCH_DELREAD_OUT_REFUSAL),
            "{}",
            e
        );
        assert!(e.text().contains("`delread~` (node 5)"), "{}", e);
    }
}

#[test]
fn a_root_canvas_delwrite_keeps_its_refusal() {
    let t = format!("{}#X obj 10 200 delwrite~ p155x 10;\n", ROOT);
    for mode in PD_MODES {
        let e = lower(&t, mode).expect_err("refused");
        assert!(
            e.text()
                .contains(&format!("`delwrite~` {}", switch::SWITCH_DELWRITE_REFUSAL)),
            "{}",
            e
        );
    }
}

#[test]
fn a_delwrite_inside_sharing_its_input_or_beside_a_holding_writer_is_refused() {
    // `phasor~` (2) into both the writer (3) and the `outlet~` (5): two gates would step it twice a sample.
    let e = refused(
        "",
        DEL_SUB,
        "#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 2 0 5 0;\n",
    );
    assert!(
        e.contains(&format!("`phasor~` {}", switch::SWITCH_DELSHARE_REFUSAL)),
        "{}",
        e
    );
    // A pure node may feed both: `delread~` (4) -> `*~ 0.5` (6) -> the writer and the `outlet~`.
    let sub = format!("{}#X obj 20 40 *~ 0.5;\n", DEL_SUB);
    let conns = "#X connect 4 0 6 0;\n#X connect 6 0 3 0;\n#X connect 6 0 5 0;\n";
    for mode in PD_MODES {
        lower(&del_patch(&sub, conns, "", true), mode).expect("lowers");
    }
    let e = refused(
        "",
        &format!("{}#X obj 20 140 s~ p155s;\n", DEL_SUB),
        DEL_CONNS,
    );
    assert!(
        e.contains(&format!("`delwrite~` {}", switch::SWITCH_DELHOLD_REFUSAL)),
        "{}",
        e
    );
}

/// The root of a test patch around a `pd sw` canvas (`sub`: its objects after `[switch~]` = 0 and `[inlet]` = 1 ->
/// switch~, wired by `conns`), switched on at load and off at `off_ms`, then the root's `root` objects (the first is
/// object 1 of the root) and their wires `rconns`, the first root object into both `dac~` channels.
fn writer_patch(sub: &str, conns: &str, off_ms: u32, root: &str, rconns: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n{}\
         #X connect 1 0 0 0;\n{}#X restore 20 60 pd sw;\n{}#X obj 20 100 dac~;\n#X obj 20 20 loadbang;\n\
         #X msg 20 40 1;\n#X obj 60 20 del {};\n#X msg 60 40 0;\n#X obj 200 20 r pin;\n#X obj 200 50 print p;\n{}",
        sub,
        conns,
        root,
        off_ms,
        rconns
    )
}

/// The root wires of [`writer_patch`] when the root holds `k` objects: the first into the `dac~`, the switch's
/// loadbang `[1(` and `del` `[0(` into the canvas, `[r pin]` into `[print]`.
fn writer_root_wires(k: usize) -> String {
    let d = k + 1;
    format!(
        "#X connect 1 0 {d} 0;\n#X connect 1 0 {d} 1;\n#X connect {lb} 0 {m1} 0;\n#X connect {lb} 0 {dl} 0;\n\
         #X connect {dl} 0 {m0} 0;\n#X connect {m1} 0 0 0;\n#X connect {m0} 0 0 0;\n#X connect {rp} 0 {pr} 0;\n",
        d = d,
        lb = d + 1,
        m1 = d + 2,
        dl = d + 3,
        m0 = d + 4,
        rp = d + 5,
        pr = d + 6
    )
}

#[test]
fn the_signal_writers_and_receives_are_built_inside() {
    // phasor~ 220 (2) -> the writer (3), and the root reader (object 1) of what it writes; an r~ inside reads a root s~.
    for (w, root) in [
        (
            "tabsend~ p155t",
            "#X obj 20 140 tabreceive~ p155t;\n#X obj 300 20 table p155t 64;\n",
        ),
        ("s~ p155x", "#X obj 20 140 r~ p155x;\n"),
        ("throw~ p155x", "#X obj 20 140 catch~ p155x;\n"),
        ("print~ p155p", "#X obj 20 140 sig~ 0;\n"),
    ] {
        let k = root.lines().count();
        let t = writer_patch(
            &format!("#X obj 20 20 phasor~ 220;\n#X obj 20 40 {};\n", w),
            "#X connect 2 0 3 0;\n",
            4,
            root,
            &writer_root_wires(k),
        );
        for mode in PD_MODES {
            lower(&t, mode).unwrap_or_else(|e| panic!("{:?} `{}`: {}", mode, w, e));
        }
    }
    let t = writer_patch(
        "#X obj 20 20 r~ p155x;\n#X obj 20 40 outlet~;\n",
        "#X connect 2 0 3 0;\n",
        4,
        "#X obj 20 140 osc~ 330;\n#X obj 20 160 s~ p155x;\n",
        &(writer_root_wires(2) + "#X connect 1 0 2 0;\n"),
    )
    .replace(
        "#X connect 1 0 3 0;\n#X connect 1 0 3 1;\n",
        "#X connect 0 0 3 0;\n",
    );
    for mode in PD_MODES {
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?} r~: {}", mode, e));
    }
}

#[test]
fn a_reader_inside_of_a_switched_writer_is_refused() {
    // sig~ 1 (2) -> s~ (3); r~ (4) -> outlet~ (5) -> the root's dac~.
    let t = built(
        "#X obj 200 60 sig~ 1;\n#X obj 200 80 s~ p155x;\n#X obj 200 100 r~ p155x;\n#X obj 200 120 outlet~;\n",
        "#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
    );
    for mode in PD_MODES {
        let e = lower(&t, mode).expect_err("refused");
        assert!(
            e.text().contains(switch::SWITCH_READ_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_switched_s_holds_its_last_block_while_off() {
    // phasor~ 1000 -> s~ in the canvas, read by a root r~; on at load, off at 4 ms: from the first tick off on, the r~
    // repeats the block of the last tick on, which is not silent.
    let t = writer_patch(
        "#X obj 20 20 phasor~ 1000;\n#X obj 20 40 s~ p155x;\n",
        "#X connect 2 0 3 0;\n",
        4,
        "#X obj 20 140 r~ p155x;\n",
        &writer_root_wires(1),
    );
    for mode in PD_MODES {
        let l = render(&t, mode, 1024, 64);
        // While on, the phasor's period of 48 samples is not a tick's 64; from the last tick on, every tick repeats it.
        let per = |b: usize| (b + 64..1024).all(|i| l[i] == l[i - 64]);
        let b = (0..16)
            .map(|k| 64 * k)
            .find(|b| per(*b))
            .expect("periodic once off");
        assert!(
            (128..=256).contains(&b),
            "{:?}: the last tick on is {}",
            mode,
            b
        );
        assert!(!per(b - 64), "{:?}", mode);
        assert!(l[b..b + 64].iter().any(|x| *x != 0.0), "{:?}", mode);
    }
}

#[test]
fn a_tabosc4_inside_is_built() {
    // sig~ 330 (2) -> tabosc4~ (3) -> outlet~ (4), over a table of 2^k + 3 points (5).
    let t = built(
        "#X obj 200 60 sig~ 330;\n#X obj 200 80 tabosc4~ p155o;\n#X obj 200 100 outlet~;\n\
         #X obj 300 20 table p155o 67;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    for mode in PD_MODES {
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

#[test]
fn a_message_into_a_tabosc4_inside_is_built() {
    // A phase message into its inlet 1: Pd's `ft1` sets `x_phase` at once, the perform reads it at the first tick on.
    let t = built(
        "#X obj 200 60 sig~ 330;\n#X obj 200 80 tabosc4~ p155o;\n#X obj 200 100 outlet~;\n#X msg 260 60 0.5;\n\
         #X obj 300 20 table p155o 67;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 3 1;\n",
    );
    for mode in PD_MODES {
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

#[test]
fn a_tabwrite_inside_is_built() {
    // phasor~ 220 (2) -> tabwrite~ (3), banged by a loadbang (4) inside; a root tabread~ reads the table.
    let t = writer_patch(
        "#X obj 20 20 phasor~ 220;\n#X obj 20 40 tabwrite~ p155w;\n#X obj 60 0 loadbang;\n",
        "#X connect 2 0 3 0;\n#X connect 4 0 3 0;\n",
        4,
        "#X obj 20 140 tabread~ p155w;\n#X obj 300 20 table p155w 64;\n",
        &writer_root_wires(2),
    );
    for mode in PD_MODES {
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

#[test]
fn a_switched_catch_outputs_the_bus_thrown_while_off() {
    // catch~ (2) -> outlet~ (3) in the canvas, a root sig~ 1 -> throw~ into it; on at load, off at 4 ms, on at 8 ms.
    // While off the throw keeps adding into the bus, so the first tick on again outputs the sum of every block thrown
    // since the last tick on (an integer >= 2 here), and the ticks after it 1.0 again.
    let t = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n\
             #X obj 20 20 catch~ p155c;\n#X obj 20 40 outlet~;\n#X connect 1 0 0 0;\n#X connect 2 0 3 0;\n\
             #X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 20 20 loadbang;\n#X msg 20 40 1;\n\
             #X obj 60 20 del 4;\n#X msg 60 40 0;\n#X obj 100 20 del 8;\n#X msg 100 40 1;\n#X obj 200 20 r pin;\n\
             #X obj 200 50 print p;\n#X obj 300 20 sig~ 1;\n#X obj 300 40 throw~ p155c;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n\
             #X connect 2 0 6 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 3 0 0 0;\n\
             #X connect 5 0 0 0;\n#X connect 7 0 0 0;\n#X connect 8 0 9 0;\n#X connect 10 0 11 0;\n";
    for mode in PD_MODES {
        let l = render(t, mode, 1024, 64);
        let ticks: Vec<&[f32]> = l.chunks(64).collect();
        assert!(
            ticks.iter().all(|b| b.iter().all(|x| *x == b[0])),
            "{:?}",
            mode
        );
        let off = ticks
            .iter()
            .position(|b| b[0] == 0.0)
            .unwrap_or_else(|| panic!("{:?}: never off", mode));
        let on = off
            + ticks[off..]
                .iter()
                .position(|b| b[0] != 0.0)
                .unwrap_or_else(|| panic!("{:?}: never on again", mode));
        let pile = ticks[on][0];
        assert!(pile >= 2.0 && pile.fract() == 0.0, "{:?}: {}", mode, pile);
        assert_eq!(ticks[on + 1][0], 1.0, "{:?}", mode);
    }
}

/// A `pd sw` sub-patch `[inlet] -> [line~] -> [outlet~]`, `[inlet] -> [switch~]`: at load `[1 10(` into the line~
/// (7 ticks at 48 kHz) and `[1(` into the switch~; `[del 2] -> [0(` and `[del 5] -> [1(` (from samples 64 and 192).
const LINE_SW: &str = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 20 20 inlet;\n#X obj 20 60 line~;\n\
#X obj 20 100 outlet~;\n#X obj 100 20 inlet;\n#X obj 100 60 switch~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 3 0 4 0;\n#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 100 10 loadbang;\n#X msg 100 40 1 10;\n\
#X msg 200 40 1;\n#X obj 300 30 del 2;\n#X msg 300 50 0;\n#X obj 400 30 del 5;\n#X msg 400 50 1;\n#X connect 0 0 1 0;\n\
#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X connect 2 0 4 0;\n#X connect 4 0 0 1;\n\
#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 0 1;\n#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n\
#X connect 8 0 0 1;\n";

#[test]
fn a_catch_fed_by_a_throw_of_its_own_canvas_is_lowered() {
    // `[osc~ 330] -> [throw~ b]` beside `[catch~ b] -> [outlet~]` in the switched canvas, the throw~ created after
    // the catch~ (Pd reads it in the same block) or before it (the next block); `[1(` into the switch~ at load.
    for throw_first in [false, true] {
        let (a, b) = (
            "#X obj 20 80 catch~ b;\n",
            "#X obj 20 110 osc~ 330;\n#X obj 20 140 throw~ b;\n",
        );
        let (body, conns) = if throw_first {
            (
                format!("{}{}", b, a),
                "#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
            )
        } else {
            (
                format!("{}{}", a, b),
                "#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n",
            )
        };
        let t = format!(
            "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 20 20 inlet;\n#X obj 20 50 switch~;\n{}\
             #X obj 20 300 outlet~;\n{}#X restore 20 20 pd sw;\n#X obj 20 100 dac~;\n#X obj 20 20 loadbang;\n\
             #X msg 20 40 1;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n",
            body, conns
        );
        for mode in PD_MODES {
            lower(&t, mode)
                .unwrap_or_else(|e| panic!("{:?} throw first {}: {}", mode, throw_first, e));
        }
    }
}

#[test]
fn a_line_ramp_inside_freezes_while_off_and_resumes_at_the_next_tick_on() {
    // Pd's `line_tilde_perform` (d_ctl.c:92-123) runs only while the canvas is on: the first tick ramps from 0 by
    // 1/7 a tick, the canvas is off for ticks 1-2, and tick 3 goes on with the ramp's second tick, from 1/7.
    for mode in PD_MODES {
        let l = render(LINE_SW, mode, 512, 64);
        let big = 1.0f32 / 7.0;
        assert_eq!(l[0], 0.0, "{:?}", mode);
        assert!(l[63] > 0.0 && l[63] < big, "{:?} {}", mode, l[63]);
        assert!(l[64..192].iter().all(|x| *x == 0.0), "{:?}", mode);
        assert_eq!(l[192], big, "{:?} {:?}", mode, &l[190..194]);
        assert!(l[255] > big && l[255] < 2.0 * big, "{:?} {}", mode, l[255]);
        assert_eq!(l[256], 2.0 * big, "{:?}", mode);
    }
}

#[test]
fn a_vline_ramp_inside_freezes_while_off_and_still_ends_on_time() {
    // Pd's `vline_tilde_perform` (d_ctl.c:246-307) runs only while the canvas is on: `[1 10(` ramps by 1/480 a
    // sample (sample k of the first tick outputs (k + 1) / 480), the value and slope freeze over ticks 1-2, tick 3
    // goes on from 65/480, and the ramp still ends at its scheduled 10 ms, short of where it would be.
    let t = LINE_SW.replace("line~", "vline~");
    for mode in PD_MODES {
        let l = render(&t, mode, 512, 64);
        let at = |k: usize, n: f64| {
            let want = (n / 480.0) as f32;
            assert!(
                (l[k] - want).abs() < 1e-6,
                "{:?}: sample {}: {} vs {}",
                mode,
                k,
                l[k],
                want
            );
        };
        at(0, 1.0);
        at(63, 64.0);
        assert!(l[64..192].iter().all(|x| *x == 0.0), "{:?}", mode);
        at(192, 65.0);
        at(255, 128.0);
        // The sum of the tick's start and 32 sample lengths puts sample 479's end just short of 10 ms, as in Pd's
        // doubles: the target is reached in sample 480.
        at(479, 352.0);
        assert_eq!(l[480], 1.0, "{:?} {:?}", mode, &l[476..484]);
        assert_eq!(l[511], 1.0, "{:?}", mode);
    }
}

/// A `pd sw` sub-patch holding `body` after its `[switch~]` (object 0), the `[inlet]` into it (object 1, the right
/// inlet) and a left `[inlet]` (object 2): its objects 3 (a generator) and 4 (the signal -> control object, wired from
/// object 3 and, with `bang`, from object 2) and 5 (`[outlet]`, wired from object 4). The root: `[loadbang]` starts a
/// `[metro 1]` into the left inlet (the run-time queue route) and sends `[1(` into the switch; with `off` a `[del 5]`
/// sends `[0(` (Pd turns the canvas off at the tick holding 5 ms, sample 192). The outlet reaches the `dac~` through
/// a `[sig~]`, straight or, with `count`, through a `[f] x [+ 1]` counter of its bangs.
fn sigctl_patch(body: &str, bang: bool, count: bool, off: bool) -> String {
    let mut s = format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n\
         #X obj 20 20 inlet;\n{}#X obj 20 100 outlet;\n#X connect 1 0 0 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        body
    );
    if bang {
        s += "#X connect 2 0 4 0;\n";
    }
    s += "#X restore 20 60 pd sw;\n#X obj 20 10 loadbang;\n#X obj 20 30 metro 1;\n#X msg 100 30 1;\n#X obj 160 30 del 5;\n\
          #X msg 160 50 0;\n#X obj 20 200 sig~;\n#X obj 20 240 dac~;\n#X obj 100 150 f;\n#X obj 140 150 + 1;\n";
    s += "#X connect 1 0 2 0;\n#X connect 2 0 0 0;\n#X connect 1 0 3 0;\n#X connect 3 0 0 1;\n#X connect 4 0 5 0;\n\
          #X connect 5 0 0 1;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n";
    if off {
        s += "#X connect 1 0 4 0;\n";
    }
    if count {
        s += "#X connect 0 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 8 1;\n#X connect 8 0 6 0;\n";
    } else {
        s += "#X connect 0 0 6 0;\n";
    }
    s
}

/// Render [`sigctl_patch`] with the canvas switched off at 5 ms and left on: once off, its output holds (nothing it
/// computes reaches the `sig~` any more) where the canvas left on goes on changing.
fn sigctl_holds_while_off(body: &str, bang: bool, count: bool) {
    for mode in PD_MODES {
        let off = render(&sigctl_patch(body, bang, count, true), mode, 2048, 64);
        let on = render(&sigctl_patch(body, bang, count, false), mode, 2048, 64);
        assert_eq!(off[..192], on[..192], "{:?}: {}", mode, body);
        assert!(off[400] != 0.0, "{:?}: {}", mode, body);
        assert!(
            off[400..].iter().all(|x| *x == off[400]),
            "{:?}: {}: {:?}",
            mode,
            body,
            &off[400..420]
        );
        assert!(
            on[400..].iter().any(|x| *x != on[400]),
            "{:?}: {}",
            mode,
            body
        );
    }
}

#[test]
fn a_snapshot_inside_keeps_its_value_while_off() {
    // `snapshot_tilde_perform` (d_ctl.c:454-463) runs only while the canvas is on; the metro's bang still outputs the
    // value stored by the last tick on (`snapshot_tilde_bang`, :480-483).
    sigctl_holds_while_off(
        "#X obj 20 40 phasor~ 1000;\n#X obj 20 60 snapshot~;\n",
        true,
        false,
    );
}

#[test]
fn an_env_inside_stops_while_off() {
    // `env_tilde_perform` (d_ctl.c:654-690) runs only while the canvas is on: no clock, so no output, while off.
    sigctl_holds_while_off(
        "#X obj 20 40 phasor~ 7;\n#X obj 20 60 env~ 256 128;\n",
        false,
        false,
    );
}

#[test]
fn a_threshold_inside_stops_while_off() {
    // `threshold_tilde_perform` (d_ctl.c:804-840) runs only while the canvas is on: no crossing, so no bang, while off.
    sigctl_holds_while_off(
        "#X obj 20 40 phasor~ 1000;\n#X obj 20 60 threshold~ 0.5 0 0.4 0;\n",
        false,
        true,
    );
}

#[test]
fn a_bang_source_into_a_canvas_holding_a_signal_to_control_object_is_refused() {
    // A bang into the `switch~` would run the canvas's perform routines once, which stores or sums: state.
    for c in ["snapshot~", "env~", "threshold~ 0.5 10 0.1 10"] {
        let t = format!(
            "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n\
             #X obj 20 20 osc~ 100;\n#X obj 20 60 {};\n#X connect 1 0 0 0;\n#X connect 2 0 3 0;\n\
             #X restore 20 60 pd sw;\n#X obj 200 20 r pin;\n#X connect 1 0 0 0;\n",
            c
        );
        for mode in PD_MODES {
            let e = lower(&t, mode).expect_err("refused");
            assert!(
                e.text().contains(switch::SWITCH_BANG_REFUSAL),
                "{}: {}",
                c,
                e
            );
        }
    }
}

/// A `pd sw` canvas holding `body` (objects 2.. after `[switch~]` = 0 and `[inlet]` = 1 -> switch~), its wires
/// `conns`, out to the root `dac~`: `[1(` at load, `[0(` from `[del 10]` and `[1(` from `[del 21]`, on the run-time
/// queue (the idle `[r pin] -> [print p]`). Pd runs a clock before the DSP of the tick that holds its time
/// (`sched_tick`): at 48 kHz 10 ms is in tick 7 (7.5 ticks), 21 ms in tick 15 (15.75).
fn ext_patch(body: &str, conns: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 100 60 switch~;\n#X obj 100 20 inlet;\n{}\
         #X connect 1 0 0 0;\n{}#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 100 10 loadbang;\n\
         #X msg 100 30 1;\n#X obj 200 10 del 10;\n#X msg 200 30 0;\n#X obj 300 10 del 21;\n#X msg 300 30 1;\n\
         #X obj 200 20 r pin;\n#X obj 200 50 print p;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 0 0;\n\
         #X connect 2 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 0 0;\n#X connect 8 0 9 0;\n",
        body, conns
    )
}

thread_local! {
    static PERFORMS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// JIT `text` with the externals runtime's entries as no-ops (no external is created, so its vectors stay as the ctx holds them)
/// and `pdlang_ext_perform` counted, render `ticks` ticks one call each; per tick, whether a `perform` ran.
fn ext_performs(text: &str, mode: CompatMode, ticks: usize) -> Vec<bool> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &patch(text, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    extern "C" fn stub() -> i32 {
        0
    }
    extern "C" fn perform(_block: *mut u8, _inst: i32) {
        PERFORMS.with(|c| c.set(c.get() + 1));
    }
    extern "C" fn quiet(_: *mut u8, _: *const u8, _: u32, _: *const u8, _: i32) {}
    for f in m.get_functions() {
        let name = f.get_name().to_string_lossy().into_owned();
        if f.count_basic_blocks() != 0 {
            continue;
        }
        if name == "pdlang_ext_perform" {
            ee.add_global_mapping(&f, perform as *const () as usize);
        } else if name == "pdlang_host_print" {
            ee.add_global_mapping(&f, quiet as *const () as usize);
        } else if name.starts_with("pdlang_ext") || name.ends_with("_setup") {
            // the runtime's `pdlang_ext_*` entries and its ABI version symbol `pdlang_extrt_abi_<N>`
            ee.add_global_mapping(&f, stub as *const () as usize);
        }
    }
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
    PERFORMS.with(|c| c.set(0));
    let mut ran = Vec::new();
    for _ in 0..ticks {
        let before = PERFORMS.with(|c| c.get());
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        ran.push(PERFORMS.with(|c| c.get()) > before);
    }
    ran
}

#[test]
fn a_c_external_inside_performs_only_while_on() {
    // `[phasor~ 1000] -> [lrshift~ 1] -> [outlet~]`: Pd skips the external's perform while the canvas is off.
    let t = ext_patch(
        "#X obj 20 20 phasor~ 1000;\n#X obj 20 40 lrshift~ 1;\n#X obj 20 60 outlet~;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    let want: Vec<bool> = (0..24).map(|k| !(7..15).contains(&k)).collect();
    for mode in PD_MODES {
        assert_eq!(ext_performs(&t, mode, 24), want, "{:?}", mode);
    }
    // The same canvas never switched on (its `switch~` unwired) never performs; unswitched, it performs every tick.
    let off = t
        .replace("#X connect 3 0 0 0;\n", "")
        .replace("#X connect 5 0 0 0;\n", "")
        .replace("#X connect 7 0 0 0;\n", "");
    let plain = t.replace("#X obj 100 60 switch~;\n", "#X obj 100 60 f;\n");
    for mode in PD_MODES {
        assert_eq!(
            ext_performs(&off, mode, 12),
            vec![false; 12],
            "{:?} off",
            mode
        );
        assert_eq!(
            ext_performs(&plain, mode, 12),
            vec![true; 12],
            "{:?} unswitched",
            mode
        );
    }
}

#[test]
fn an_unswitched_c_external_keeps_its_ir() {
    // The gate of a switched external (its input gate, the flag's tap, the branch around its perform) is absent
    // from a patch with no `switch~`.
    let t = ext_patch(
        "#X obj 20 20 phasor~ 1000;\n#X obj 20 40 lrshift~ 1;\n#X obj 20 60 outlet~;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    let plain = t.replace("#X obj 100 60 switch~;\n", "#X obj 100 60 f;\n");
    for mode in PD_MODES {
        let ctx = Context::create();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(&plain, mode), None)
            .expect("lowers");
        let ir = m.print_to_string().to_string();
        assert!(
            !ir.contains("unit.sw.") && !ir.contains("sw.run"),
            "{:?}",
            mode
        );
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "t", &patch(&t, mode), None).expect("lowers");
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("unit.sw.run") && ir.contains("sw.run"),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_c_external_inside_sharing_its_input_or_on_the_root_canvas_is_refused() {
    // A `phasor~` into both the external and an `outlet~`: the two gates are evaluated in two segments of the tick.
    let shared = ext_patch(
        "#X obj 20 20 phasor~ 1000;\n#X obj 20 40 lrshift~ 1;\n#X obj 20 60 outlet~;\n#X obj 120 60 outlet~;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n",
    );
    // An `inlet~` into both is the parent's signal, evaluated before either gate: built.
    let inlet = ext_patch(
        "#X obj 200 20 inlet~;\n#X obj 20 40 lrshift~ 1;\n#X obj 20 60 +~;\n#X obj 20 80 outlet~;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 4 1;\n#X connect 4 0 5 0;\n",
    );
    // A root-canvas `switch~` gates only its `dac~`.
    let root = "#N canvas 0 0 450 300 12;\n#X obj 100 60 switch~;\n#X obj 20 20 phasor~ 1000;\n#X obj 20 40 lrshift~ 1;\n\
                #X obj 20 100 dac~;\n#X obj 100 10 loadbang;\n#X msg 100 30 1;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 0 0;\n";
    // A bang source: the external is state.
    let bang = ext_patch(
        "#X obj 20 20 phasor~ 1000;\n#X obj 20 40 lrshift~ 1;\n#X obj 20 60 outlet~;\n#X obj 200 20 r sw;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 0 0;\n",
    );
    for mode in PD_MODES {
        let e = lower(&shared, mode).expect_err("shared");
        assert!(
            e.text()
                .contains(&format!("`phasor~` {}", switch::SWITCH_UNIT_SHARE_REFUSAL)),
            "{:?}: {}",
            mode,
            e
        );
        lower(&inlet, mode).unwrap_or_else(|e| panic!("{:?} inlet~: {}", mode, e));
        let e = lower(root, mode).expect_err("root");
        assert!(
            e.text()
                .contains(&format!("`lrshift~` {}", switch::SWITCH_CLASS_REFUSAL)),
            "{:?}: {}",
            mode,
            e
        );
        let e = lower(&bang, mode).expect_err("bang");
        assert!(
            e.text().contains(switch::SWITCH_BANG_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}
