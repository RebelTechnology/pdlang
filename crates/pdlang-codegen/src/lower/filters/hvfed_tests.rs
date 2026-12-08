//! hvcc mode's fed `lop~` / `hip~` / `bp~` / `biquad~` / `clip~` with a symbol creation argument
//! (`resolve_hv_sym_filter`, `biquad_args_mode`, `clip~`'s bound): built as hvcc builds them, while the pd modes
//! keep refusing the box with the same text.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `sig~ <input>` -> `<filt>` -> dac~ left.
fn fed(filt: &str, input: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ {};\n#X obj 20 50 {};\n#X obj 20 80 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        input, filt
    )
}

fn parse_in(text: &str, compat: CompatMode) -> Patch {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = compat;
    p
}

/// JIT `pdlang_render` in `compat` mode at 48 kHz: one block of 64 frames; the left channel.
fn jit_left(text: &str, compat: CompatMode) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = parse_in(text, compat);
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, 1) };
    out[..64].to_vec()
}

fn refusal(text: &str, compat: CompatMode) -> String {
    let ctx = Context::create();
    let patch = parse_in(text, compat);
    let built = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR);
    match built {
        Ok(_) => panic!("expected a refusal: {}", text),
        Err(e) => e,
    }
}

/// Each fed form, its input and hvcc's render of it (hvcc's generated C: the never-fired chain's init values).
fn cases() -> Vec<(&'static str, &'static str, Vec<f32>)> {
    let c = |v: f32| vec![v; 64];
    vec![
        ("lop~ foo", "0.75", c(0.0)),
        ("hip~ foo", "0.75", c(0.0)),
        ("bp~ 1 foo", "0.75", c(0.0)),
        ("bp~ foo", "0.75", c(0.75)),
        ("biquad~ foo", "0.75", c(0.75)),
        // a1 = -1, a2 = 0: y[n] = x + y[n-1].
        (
            "biquad~ 1 foo",
            "0.75",
            (1..=64).map(|n| 0.75 * n as f32).collect(),
        ),
        // Lower bound 0 (the zero buffer), upper 1.
        ("clip~ foo", "-0.5", c(0.0)),
        ("clip~ foo", "0.75", c(0.75)),
        ("clip~ foo 0.5", "0.75", c(0.5)),
        // Upper bound 0, then the lower bound 1 wins: max(min(x, 0), 1).
        ("clip~ 1 foo", "0.75", c(1.0)),
    ]
}

#[test]
fn hvcc_mode_builds_a_fed_symbol_argument_as_hvcc() {
    for (filt, input, want) in cases() {
        let got = jit_left(&fed(filt, input), CompatMode::Hvcc);
        assert_eq!(got, want, "[{}] fed sig~ {}", filt, input);
    }
}

#[test]
fn pd_modes_keep_refusing_a_symbol_argument() {
    let texts = [
        ("lop~ foo", "lop~ (node 1) cutoff arg is not a number"),
        ("hip~ foo", "hip~ (node 1) cutoff arg is not a number"),
        ("bp~ foo", "bp~ (node 1) fc arg is not a number"),
        ("bp~ 1 foo", "bp~ (node 1) q arg is not a number"),
        ("biquad~ foo", "biquad~ (node 1) arg 1 is not a number"),
        ("biquad~ 1 foo", "biquad~ (node 1) arg 2 is not a number"),
        ("clip~ foo", "clip~ (node 1) lower ($1) arg is not a number"),
        (
            "clip~ 1 foo",
            "clip~ (node 1) upper ($2) arg is not a number",
        ),
    ];
    for (filt, text) in texts {
        for mode in PD_MODES {
            let err = refusal(&fed(filt, "0.75"), mode);
            assert!(err.contains(text), "[{}] {:?}: {}", filt, mode, err);
        }
    }
}

/// A control connection into the cutoff would fire the chain hvcc leaves idle: that form stays refused.
#[test]
fn hvcc_mode_refuses_a_symbol_filter_with_a_cutoff_connection() {
    for filt in ["lop~ foo", "hip~ foo", "bp~ foo"] {
        let text = format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 0.75;\n#X obj 20 50 {};\n#X obj 20 80 dac~;\n\
             #X obj 120 20 sig~ 100;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n",
            filt
        );
        let err = refusal(&text, CompatMode::Hvcc);
        assert!(err.contains("inlet 1 is connected"), "[{}]: {}", filt, err);
    }
}

#[test]
fn hv_sym_filter_scale_per_class() {
    let node = |text: &str| {
        let p = pdparse::parse_patch(&fed(text, "0")).expect("parses");
        p.nodes[1].clone()
    };
    for (filt, want) in [
        ("lop~ foo", Some(0.0)),
        ("hip~ foo", Some(0.0)),
        ("bp~ foo", Some(1.0)),
        ("bp~ foo 3", Some(1.0)),
        ("bp~ 1 foo", Some(0.0)),
        ("lop~ 100", None),
        ("bp~ 100 2", None),
        ("biquad~ foo", None),
    ] {
        assert_eq!(hv_sym_filter_scale(&node(filt)), want, "[{}]", filt);
    }
}

/// A symbol `$1` / `$2` keeps the biquad's init +0, where a missing one gives hvcc's `0 * -1` = -0.
#[test]
fn biquad_symbol_feedback_is_positive_zero_in_hvcc_mode() {
    let args = |text: &str| {
        let p = pdparse::parse_patch(&fed(text, "0")).expect("parses");
        biquad_args_mode(&p.nodes[1], false).expect("hvcc reads it")
    };
    let (b0, b1, b2, a1, a2) = args("biquad~ 1 foo");
    assert_eq!((b0, b1, b2), (1.0, 0.0, 0.0));
    assert_eq!(a1.to_bits(), (-1.0f32).to_bits());
    assert_eq!(a2.to_bits(), 0.0f32.to_bits());
    let (.., a1, a2) = args("biquad~ foo");
    assert_eq!(a1.to_bits(), 0.0f32.to_bits());
    assert_eq!(a2.to_bits(), (-0.0f32).to_bits());
    let (.., a1, a2) = args("biquad~ 1");
    assert_eq!(a1.to_bits(), (-1.0f32).to_bits());
    assert_eq!(a2.to_bits(), (-0.0f32).to_bits());
}
