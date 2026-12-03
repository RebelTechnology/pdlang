//! Cycle 159 (w3-tr4float, B125): the pd-mode `tabread4~` splits its read position in f32 when it has no onset
//! (an unconnected inlet 1, or a constant +-0 one) and in f64 otherwise. Both equal the scalar model `tabsig_ref`
//! (d_array.c as libpd.a computes it) bit for bit: through a JIT of `tabsig_sample` alone over every power-of-two band
//! of x from 2^-30 to 2^31, the integers and half-integers near 1 and n - 3, +-inf and NaN, on tables of 4, 5 and
//! 2^20 points; through whole patches in both pd modes; and the shipped -O2 IR of a no-onset reader has no double
//! operation in its render loop while a signal onset keeps its fpext.
use super::tabsig::*;
use crate::lower::*;
use std::rc::Rc;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// A table of `n` points with values that differ point to point (so every one of the 4 taps matters).
fn table(n: usize) -> Vec<f32> {
    let mut s = 0x1234_5678u32;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0
        })
        .collect()
}

/// Every x the bit-exact tests read for a table of `n` points.
fn xs(n: usize) -> Vec<f32> {
    let mut v = vec![0.0f32, -0.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN];
    // Several values in every power-of-two band 2^-30 .. 2^31, both signs.
    for e in -30..=31 {
        let p = 2f32.powi(e);
        let top = 2f32.powi(e + 1);
        for m in [
            p,
            f32::from_bits(p.to_bits() + 1),
            p * 1.25,
            p * 1.5,
            p * 1.7071,
            f32::from_bits(top.to_bits() - 1),
        ] {
            v.push(m);
            v.push(-m);
        }
    }
    // The integers and half-integers near both clamps (1 and n - 3), and just either side of each.
    let max = n as f32 - 3.0;
    for c in [1.0f32, max] {
        for d in [-2.0f32, -1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0] {
            let y = c + d;
            v.push(y);
            v.push(f32::from_bits(y.to_bits().wrapping_add(1)));
            if y != 0.0 {
                v.push(f32::from_bits(y.to_bits() - 1));
            }
        }
    }
    v
}

/// The tables the tests read: 4, 5 and 2^20 points.
const SIZES: [usize; 3] = [4, 5, 1 << 20];

/// A JIT of `tabsig_sample` alone: `f(x) -> out` with no onset (`signal_onset` false) or `f(x, o) -> out` with a
/// signal onset; `level` > 0 runs the mid-end for the host first. Calls `check(f)` with the compiled function.
fn with_jit(
    data: &[f32],
    signal_onset: bool,
    level: u8,
    check: impl FnOnce(&dyn Fn(f32, f32) -> f32),
) {
    use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let module = ctx.create_module("tr4");
    let builder = ctx.create_builder();
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let fnty = f32t.fn_type(&[f32t.into(), f32t.into()], false);
    let f = module.add_function("tr4", fnty, None);
    builder.position_at_end(ctx.append_basic_block(f, "entry"));
    let t = TabSig {
        interp: true,
        name: "t".to_string(),
        data: Rc::from(data.to_vec().into_boxed_slice()),
        slot: None,
        alts: Vec::new(),
    };
    let x = f.get_nth_param(0).unwrap().into_float_value();
    let o = f.get_nth_param(1).unwrap().into_float_value();
    let onset = if signal_onset { Some(o) } else { None };
    let out = tabsig_sample(&module, &builder, f32t, i32t, &t, x, onset, None);
    builder.build_return(Some(&out)).unwrap();
    module.verify().expect("verifies");
    if level > 0 {
        let triple = TargetMachine::get_default_triple();
        let tm = Target::from_triple(&triple)
            .unwrap()
            .create_target_machine(
                &triple,
                &TargetMachine::get_host_cpu_name().to_string(),
                &TargetMachine::get_host_cpu_features().to_string(),
                OptimizationLevel::Aggressive,
                RelocMode::PIC,
                CodeModel::Default,
            )
            .unwrap();
        module.set_triple(&triple);
        module.set_data_layout(&tm.get_target_data().get_data_layout());
        crate::midend::run(&module, &tm, level).expect("mid-end");
        module.verify().expect("verifies after the mid-end");
    }
    let ee = module
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type F = unsafe extern "C" fn(f32, f32) -> f32;
    let jf = unsafe { ee.get_function::<F>("tr4") }.unwrap();
    check(&|x, o| unsafe { jf.call(x, o) });
}

/// DoD 1: the float split (no onset) equals the model with onset 0 bit for bit, at -O0 and -O2, on every x and table.
#[test]
fn float_split_equals_pd_model_bit_for_bit() {
    for n in SIZES {
        let data = table(n);
        let xv = xs(n);
        for level in [0u8, 2] {
            with_jit(&data, false, level, |f| {
                for &x in &xv {
                    for o in [0.0f32, -0.0] {
                        let e = tabsig_ref(&data, true, x, o);
                        let g = f(x, 12345.0);
                        assert_eq!(
                            g.to_bits(),
                            e.to_bits(),
                            "n={n} O{level} x={x:e} ({:#010x}) onset {o}: {g:e} vs {e:e}",
                            x.to_bits()
                        );
                    }
                }
            });
        }
    }
}

/// The double split (a signal onset) still equals the model, with onsets that move x across both clamps.
#[test]
fn double_split_with_a_signal_onset_equals_pd_model() {
    for n in SIZES {
        let data = table(n);
        let xv = xs(n);
        with_jit(&data, true, 0, |f| {
            for &x in &xv {
                for o in [0.0f32, -0.0, 0.5, -1.25, 1e-7, 3.0, -1e9, f32::NAN] {
                    let e = tabsig_ref(&data, true, x, o);
                    let g = f(x, o);
                    assert_eq!(
                        g.to_bits(),
                        e.to_bits(),
                        "n={n} x={x:e} onset {o:e}: {g:e} vs {e:e}"
                    );
                }
            }
        });
    }
}

/// The model's float split is the same function: `(float)((double)x - i) == x - (float)i` wherever frac is used
/// (the exactness argument, checked on the same x set and every x in [1, 2^14) at step 2^-9 on a 2^20 table).
#[test]
fn float_split_is_exact_where_frac_is_used() {
    let max = (1i32 << 20) - 3;
    let mut xv = xs(1 << 20);
    xv.extend((1..(1 << 23)).map(|k| k as f32 / 512.0));
    for x in xv {
        let fi = x as f64;
        let i = if fi > -2147483649.0 && fi < 2147483648.0 {
            fi.trunc() as i32
        } else {
            i32::MIN
        };
        if (1..=max).contains(&i) {
            assert_eq!(
                (x - i as f32).to_bits(),
                ((fi - i as f64) as f32).to_bits(),
                "x={x:e}"
            );
            assert_eq!((x.trunc() as i32), i, "x={x:e}");
        }
    }
}

/// Whole patches in both pd modes: an unconnected onset, a `[sig~ 0]` and a `[sig~ -0]` onset (float split) and a
/// `[sig~ 0.25]` onset (double split) all equal the model.
#[test]
fn patches_with_zero_and_nonzero_onsets_equal_the_model() {
    let data: [f32; 7] = [0.11, -0.52, 0.93, 0.31, -0.74, 0.27, 0.66];
    let decl = "#N canvas 0 0 450 250 (subpatch) 0;\n#X array t 7 float 3;\n\
                #A 0 0.11 -0.52 0.93 0.31 -0.74 0.27 0.66;\n#X coords 0 1 7 -1 200 140 1 0 0;\n\
                #X restore 0 0 graph;\n";
    for mode in MODES {
        for x in [
            "-1", "0.5", "1", "1.37", "2.5", "3.999", "4", "4.25", "6", "1e+30",
        ] {
            for o in [None, Some("0"), Some("-0"), Some("0.25")] {
                let onset = match o {
                    Some(v) => format!("#X obj 0 0 sig~ {v};\n"),
                    None => "#X obj 0 0 sig~ 9;\n".to_string(),
                };
                let conn = if o.is_some() {
                    "#X connect 1 0 2 1;\n"
                } else {
                    ""
                };
                let text = format!(
                    "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n{onset}#X obj 0 0 tabread4~ t;\n\
                     #X obj 0 0 dac~;\n{decl}#X connect 0 0 2 0;\n{conn}#X connect 2 0 3 0;\n"
                );
                let l = run(&text, mode);
                let xf = x.parse::<f64>().unwrap() as f32;
                let of = o.map_or(0.0, |v| v.parse::<f64>().unwrap() as f32);
                let e = tabsig_ref(&data, true, xf, of);
                assert!(
                    l.iter().all(|v| v.to_bits() == e.to_bits()),
                    "{mode:?} x={x} onset {o:?}: {} vs {e}",
                    l[0]
                );
            }
        }
    }
}

fn run(text: &str, mode: pdparse::CompatMode) -> Vec<f32> {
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
    out[..64].to_vec()
}

/// The -O2 IR (thumbv7em, the OWL target) of `text` in `mode`: the text of every function but `pdlang_init` (the
/// one that takes the f64 sample rate), each prefixed by its name.
fn o2_ir(text: &str, mode: pdparse::CompatMode) -> Vec<(String, String)> {
    use inkwell::targets::{CodeModel, RelocMode, Target, TargetMachine, TargetTriple};
    use inkwell::values::AnyValue;
    use inkwell::OptimizationLevel;
    crate::init_all_targets();
    let ctx = Context::create();
    let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    let t = TargetMachine::normalize_triple(&TargetTriple::create(crate::ARM_TRIPLE));
    let tm = Target::from_triple(&t)
        .unwrap()
        .create_target_machine(
            &t,
            crate::ARM_CPU,
            crate::ARM_FEATURES,
            OptimizationLevel::Default,
            RelocMode::Static,
            CodeModel::Default,
        )
        .unwrap();
    m.set_triple(&tm.get_triple());
    m.set_data_layout(&tm.get_target_data().get_data_layout());
    crate::midend::run(&m, &tm, 2).expect("mid-end");
    m.verify().expect("verifies");
    m.get_functions()
        .filter(|f| f.count_basic_blocks() > 0)
        .map(|f| {
            (
                f.get_name().to_str().unwrap().to_string(),
                f.print_to_string().to_string(),
            )
        })
        .collect()
}

/// `[noise~] -> [*~ 6] -> [tabread4~ t]` (inlet 1 unconnected, or fed by `[sig~ 0]`, or by the noise) -> dac~.
fn noise_patch(onset: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 noise~;\n#X obj 0 0 *~ 6;\n#X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 sig~ 0;\n#N canvas 0 0 450 250 (subpatch) 0;\n#X array t 7 float 3;\n\
         #A 0 0.11 -0.52 0.93 0.31 -0.74 0.27 0.66;\n#X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n{onset}"
    )
}

/// DoD 1: the shipped -O2 IR of a no-onset (or `[sig~ 0]`-onset) `tabread4~` has no double operation in its render
/// code; a signal onset keeps its fpext (and so its double split).
#[test]
fn o2_ir_of_a_zero_onset_reader_has_no_double() {
    for mode in MODES {
        for (what, onset) in [("none", ""), ("sig~ 0", "#X connect 4 0 2 1;\n")] {
            let fns = o2_ir(&noise_patch(onset), mode);
            let render: Vec<_> = fns
                .iter()
                .filter(|(n, _)| {
                    // `pdlang_send` takes its `delay_ms` as a double (every ctx object defines it).
                    n != "pdlang_init" && n != "pdlang_init_blocks" && n != "pdlang_send"
                })
                .collect();
            assert!(!render.is_empty(), "{mode:?}: no render function");
            for (name, ir) in &render {
                assert!(
                    !ir.contains("double"),
                    "{mode:?} onset {what}: {name} has a double op:\n{ir}"
                );
            }
        }
        let fns = o2_ir(&noise_patch("#X connect 1 0 2 1;\n"), mode);
        assert!(
            fns.iter()
                .any(|(n, ir)| n != "pdlang_init" && ir.contains("fpext float")),
            "{mode:?}: a signal onset lost its fpext"
        );
    }
}
