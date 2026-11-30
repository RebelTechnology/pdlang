//! libpd / pdlang mode: a `/~` of Pd's scalar class (a creation argument, `over_new` in src/d_arithmetic.c) multiplies
//! by the float reciprocal of its divisor (`scalarover_perform`: `if (f) f = 1./f;`), a divisor of 0 by 0, whether the
//! divisor is the argument or the float last sent to the right inlet; the vector class (no argument, a signal on the
//! right inlet) divides, 0 for a divisor of 0; hvcc mode divides. Each patch renders one tick through the JIT: a
//! `[phasor~] -> [*~ 5000]` ramp on the right channel and its quotient on the left, compared bit for bit with the model.
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// One 64-sample tick of `text` in `mode`: (left, right).
fn run(text: &str, mode: pdparse::CompatMode) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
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
    (out[..64].to_vec(), out[64..].to_vec())
}

/// `[phasor~ 300] -> [*~ 5000]` to the right channel and into `[<div>]`, whose output is the left channel; `extra` is
/// appended (boxes from index 5 on, then wires): box 0 phasor~, 1 `*~ 5000`, 2 the `/~`, 3 dac~, 4 loadbang.
fn patch(div: &str, extra: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 300;\n#X obj 0 0 *~ 5000;\n#X obj 0 0 {div};\n#X obj 0 0 dac~;\n\
         #X obj 0 0 loadbang;\n{extra}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 1 0 3 1;\n"
    )
}

/// Pd's scalar class: `x * (1/g)` with the reciprocal rounded to float, `x * 0` for `g` 0.
fn scalar_model(x: f32, g: f32) -> f32 {
    x * if g != 0.0 { 1.0 / g } else { 0.0 }
}

/// Pd's vector class (and hvcc's guard): `x / g`, 0 for `g` 0.
fn vector_model(x: f32, g: f32) -> f32 {
    if g != 0.0 {
        x / g
    } else {
        0.0
    }
}

fn assert_bits(got: &[f32], want: impl Fn(usize) -> f32, what: &str) {
    for (i, v) in got.iter().enumerate() {
        assert_eq!(
            v.to_bits(),
            want(i).to_bits(),
            "{what}: sample {i}: {v} vs {}",
            want(i)
        );
    }
}

#[test]
fn a_creation_argument_is_a_multiply_by_its_float_reciprocal() {
    for mode in MODES {
        for g in [44100.0f32, 7.0, 3.0, 0.1] {
            let (l, r) = run(&patch(&format!("/~ {g}"), ""), mode);
            assert_bits(&l, |i| scalar_model(r[i], g), &format!("{mode:?} /~ {g}"));
            // The model tells the two apart on this ramp: the correctly rounded quotient is not Pd's value.
            if g != 3.0 {
                assert!(
                    (0..64).any(|i| scalar_model(r[i], g).to_bits() != vector_model(r[i], g).to_bits()),
                    "/~ {g}: the ramp does not discriminate"
                );
            }
        }
        let (l, r) = run(&patch("/~ 0", ""), mode);
        assert_bits(&l, |i| r[i] * 0.0, &format!("{mode:?} /~ 0"));
    }
}

#[test]
fn a_float_on_the_right_inlet_of_the_scalar_class_is_its_divisor() {
    // `[loadbang] -> [44100(` into the right inlet of `[/~ 3]`: Pd's scalar class keeps the float as `x_g`.
    let extra = "#X msg 0 0 44100;\n#X connect 4 0 5 0;\n#X connect 5 0 2 1;\n";
    for mode in MODES {
        let (l, r) = run(&patch("/~ 3", extra), mode);
        assert_bits(
            &l,
            |i| scalar_model(r[i], 44100.0),
            &format!("{mode:?} /~ 3 <- 44100"),
        );
        assert!((0..64).any(|i| l[i].to_bits() != vector_model(r[i], 44100.0).to_bits()));
    }
}

#[test]
fn the_vector_class_and_hvcc_mode_divide() {
    // No argument, `[sig~ 44100]` on the right inlet: Pd's vector class, `over_perform`'s guarded division (libpd.a's
    // -ffast-math build vectorises it with rcpps and a Newton step, not modelled: tests/cases/qtick.mk).
    let extra = "#X obj 0 0 sig~ 44100;\n#X connect 5 0 2 1;\n";
    for mode in MODES {
        let (l, r) = run(&patch("/~", extra), mode);
        assert_bits(
            &l,
            |i| vector_model(r[i], 44100.0),
            &format!("{mode:?} /~ <- sig~"),
        );
    }
    let (l, r) = run(&patch("/~ 44100", ""), pdparse::CompatMode::Hvcc);
    assert_bits(&l, |i| vector_model(r[i], 44100.0), "hvcc /~ 44100");
}
