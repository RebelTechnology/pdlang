//! Cycle 123 (w2-pdrpole, D2 library cause 5): the creation argument of `rpole~` / `rzero~` / `rzero_rev~`.
//! Pd 0.56-5's sigrpole_new / sigrzero_new / sigrzero_rev_new (d_filter.c) `pd_float` the A_DEFFLOAT argument into the
//! coefficient signal inlet's scalar, which a signal connection into inlet 1 replaces. hvcc has no `@hv_arg`, so in
//! hvcc mode the argument is ignored (coefficient 0, C3). Probes vs libpd: `harness/evidence/pdrpole-cycle123/`.

use super::*;
use crate::pdparse::CompatMode;
use inkwell::context::Context;

/// A patch of `objs` (one per line, index = line number) and `conns` as `(src, outlet, dst, inlet)`.
fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 130 * i, o));
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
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

/// `sig~ 1` -> `<filt>` -> dac~ left; with `coef_sig`, a `sig~ <coef_sig>` into the filter's inlet 1.
fn filt_patch(filt: &str, coef_sig: Option<&str>) -> String {
    match coef_sig {
        None => pd(&["sig~ 1", filt, "dac~"], &[(0, 0, 1, 0), (1, 0, 2, 0)]),
        Some(c) => {
            let s = format!("sig~ {}", c);
            pd(
                &["sig~ 1", filt, "dac~", &s],
                &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 1, 1)],
            )
        }
    }
}

/// Pd's perform loops (d_filter.c) on x = 1 with the per-sample coefficient `a`, in f32.
fn pd_model(name: &str, a: f32) -> Vec<f32> {
    let mut last = 0.0f32;
    (0..64)
        .map(|_| {
            let next = 1.0f32;
            match name {
                "rpole~" => {
                    last = a * last + next;
                    last
                }
                "rzero~" => {
                    let y = next - a * last;
                    last = next;
                    y
                }
                _ => {
                    let y = last - a * next;
                    last = next;
                    y
                }
            }
        })
        .collect()
}

const NAMES: [&str; 3] = ["rpole~", "rzero~", "rzero_rev~"];
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

#[test]
fn pd_modes_take_the_creation_argument_as_the_coefficient() {
    for name in NAMES {
        let text = filt_patch(&format!("{} 0.5", name), None);
        for mode in PD_MODES {
            assert_eq!(
                jit_left(&text, mode),
                pd_model(name, 0.5),
                "{} 0.5 in {:?}",
                name,
                mode
            );
        }
    }
}

#[test]
fn pd_modes_round_the_argument_as_pd_atof_then_t_float() {
    // p8_rpole_lop.pd's coefficient (plibpd-cycle121): the f64 rounded once to f32.
    let a = 0.999973834f64 as f32;
    for mode in PD_MODES {
        let text = filt_patch("rpole~ 0.999973834", None);
        assert_eq!(jit_left(&text, mode), pd_model("rpole~", a), "{:?}", mode);
    }
}

#[test]
fn a_connected_coefficient_signal_replaces_the_argument() {
    for name in NAMES {
        let text = filt_patch(&format!("{} 0.5", name), Some("0.25"));
        for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(
                jit_left(&text, mode),
                pd_model(name, 0.25),
                "{} 0.5 + sig~ 0.25 on inlet 1 in {:?}",
                name,
                mode
            );
        }
    }
}

#[test]
fn no_argument_is_coefficient_zero_in_every_mode() {
    for name in NAMES {
        let text = filt_patch(name, None);
        for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(
                jit_left(&text, mode),
                pd_model(name, 0.0),
                "{} in {:?}",
                name,
                mode
            );
        }
    }
}

#[test]
fn hvcc_mode_ignores_the_argument() {
    // hvcc has no @hv_arg for these three: `<name> 0.5` renders exactly like `<name>` (coefficient 0, C3).
    for name in NAMES {
        let with = jit_left(
            &filt_patch(&format!("{} 0.5", name), None),
            CompatMode::Hvcc,
        );
        let without = jit_left(&filt_patch(name, None), CompatMode::Hvcc);
        assert_eq!(with, without, "{}", name);
        assert_eq!(with, pd_model(name, 0.0), "{}", name);
    }
}

#[test]
fn pd_modes_refuse_a_symbol_argument() {
    for name in NAMES {
        let text = filt_patch(&format!("{} foo", name), None);
        for mode in PD_MODES {
            let ctx = Context::create();
            let patch = parse_in(&text, mode);
            let err =
                build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
                    .err()
                    .expect("refused");
            assert!(
                err.contains("coefficient arg is not a number"),
                "{}: {}",
                name,
                err
            );
        }
    }
}
