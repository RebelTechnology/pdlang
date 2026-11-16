//! Cycle 155 (w1-switch, D5 / B-OP10 step 2): vanilla Pd's `switch~` without reblocking in libpd / pdlang mode
//! (pure-data f009fd8d src/d_ugen.c:254-296, :301-338, src/g_io.c:667-676; `lower::switch`). A switched-off canvas
//! outputs zeros and does not advance; a float switches it at a tick start; every shape pdlang does not build is refused
//! with its own text naming `switch~`; hvcc mode keeps its B50 refusal. The renders against libpd:
//! 35ea9b65:harness/evidence/switch-cycle155/RESULTS.md.
use crate::lower::*;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn patch(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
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
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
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
        e.contains("class `switch~` is not lowered by pdlang") && e.contains("hvcc rejects it too"),
        "{}",
        e
    );
}

/// The root-canvas probe of harness/forms/vanilla.py: `switch~ 64` alone with `[r pin]` into it.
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
        assert!(e.contains("`switch~`") || e.contains("switch~"), "{}", e);
        if let Some(o) = &out {
            assert_eq!(o, &e, "the same text in both pd modes");
        }
        out = Some(e);
    }
    out.unwrap()
}

#[test]
fn reblocking_arguments_are_refused() {
    for a in [
        " 128",
        " 32",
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
    let e = refused("", "#X msg 200 20 set 64 1 1;\n", "#X connect 2 0 0 0;\n");
    assert!(e.contains(switch::SWITCH_SET_REFUSAL), "{}", e);
}

#[test]
fn two_switches_in_one_canvas_are_refused() {
    for second in ["switch~", "block~"] {
        let e = refused("", &format!("#X obj 200 60 {};\n", second), "");
        assert!(e.contains(switch::SWITCH_TWO_REFUSAL), "{}: {}", second, e);
    }
}

#[test]
fn a_switch_inside_a_switched_canvas_is_refused() {
    let e = refused(
        "",
        "#N canvas 0 0 200 100 in 0;\n#X obj 10 10 switch~;\n#X restore 200 100 pd in;\n",
        "",
    );
    assert!(e.contains(switch::SWITCH_NESTED_REFUSAL), "{}", e);
}

#[test]
fn an_unmodelled_class_inside_is_refused() {
    for c in [
        "lop~ 100",
        "line~",
        "snapshot~",
        "env~",
        "s~ p155x",
        "throw~ p155x",
        "delwrite~ p155x 10",
        "print~",
        "dac~",
        "vline~",
        "tabwrite~ p155t",
        "threshold~ 0.5 10 0.1 10",
    ] {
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
fn a_message_into_a_stateful_kernel_inside_is_refused() {
    for c in ["osc~", "phasor~", "noise~"] {
        let e = refused(
            "",
            &format!("#X obj 200 60 {};\n#X msg 200 20 440;\n", c),
            "#X connect 3 0 2 0;\n",
        );
        assert!(e.contains(switch::SWITCH_MSG_REFUSAL), "{}: {}", c, e);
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
        assert!(e.contains(switch::SWITCH_BANG_REFUSAL), "{}", e);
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
}
