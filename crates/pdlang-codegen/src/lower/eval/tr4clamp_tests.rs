//! The pd-mode `tabread4~` clamp (`tr4_split_f32`: a saturating unsigned conversion read as signed, one compare per
//! clamp) equals the scalar model `tabsig_ref` (d_array.c as libpd.a computes it) bit for bit at every edge of Pd's
//! `index < 1` and `index > maxindex` branches and of x86's conversion range: through a JIT of `tabsig_sample_len`
//! alone at -O0 and after the host mid-end, over a table of fixed length, a table `array size` resizes (its current
//! length a run-time argument: 3, 4, 5 and its capacity) and the `-fprecision=single` onset sum.
use super::*;
use crate::lower::*;

/// A table of `n` points with values that differ point to point (so every one of the 4 taps matters).
fn table(n: usize) -> Vec<f32> {
    let mut s = 0x9e37_79b9u32;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0
        })
        .collect()
}

/// The read positions for a table whose `maxindex` is `maxi`: each side of both clamps, of the int range
/// (2^31 - 128 is the largest f32 below 2^31) and of the unsigned range the conversion saturates at, the
/// infinities and NaNs.
fn xs(maxi: f32) -> Vec<f32> {
    let two31 = 2147483648.0f32;
    let two32 = 4294967296.0f32;
    vec![
        f32::NEG_INFINITY,
        -two32,
        -two31,
        -1.5,
        -1.0,
        -0.5,
        -1e-30,
        -0.0,
        0.0,
        1e-30,
        0.5,
        0.999,
        f32::from_bits(1.0f32.to_bits() - 1),
        1.0,
        f32::from_bits(1.0f32.to_bits() + 1),
        1.5,
        2.0,
        maxi - 0.5,
        maxi,
        maxi + 0.5,
        f32::from_bits((maxi + 1.0).to_bits() - 1),
        maxi + 1.0,
        maxi + 1.5,
        maxi + 2.0,
        1e9,
        two31 - 128.0,
        two31,
        two31 + 256.0,
        f32::from_bits(two32.to_bits() - 1),
        two32,
        1e30,
        f32::INFINITY,
        f32::NAN,
        -f32::NAN,
        f32::from_bits(0x7fc0_1234),
    ]
}

/// A JIT of `tabsig_sample_len` alone: `f(x, o, len)`, with a signal onset `o` iff `onset`, at the run-time length
/// `len` iff `resized` (else the table's own length); `level` > 0 runs the host mid-end first. Lowered under
/// `precision`. Calls `check(f)` with the compiled function.
fn with_jit(
    data: &[f32],
    onset: bool,
    resized: bool,
    precision: crate::compile::Precision,
    level: u8,
    check: impl FnOnce(&dyn Fn(f32, f32, i32) -> f32),
) {
    use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let module = ctx.create_module("tr4c");
    let builder = ctx.create_builder();
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let fnty = f32t.fn_type(&[f32t.into(), f32t.into(), i32t.into()], false);
    let f = module.add_function("tr4c", fnty, None);
    builder.position_at_end(ctx.append_basic_block(f, "entry"));
    let t = TabSig {
        interp: true,
        name: "t".to_string(),
        data: std::rc::Rc::from(data.to_vec().into_boxed_slice()),
        slot: None,
        alts: Vec::new(),
    };
    let x = f.get_nth_param(0).unwrap().into_float_value();
    let o = f.get_nth_param(1).unwrap().into_float_value();
    let l = f.get_nth_param(2).unwrap().into_int_value();
    let out = crate::compile::with_lowering_precision(precision, || {
        tabsig_sample_len(
            &module,
            &builder,
            f32t,
            i32t,
            &t,
            x,
            onset.then_some(o),
            None,
            resized.then_some(l),
        )
    });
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
    type F = unsafe extern "C" fn(f32, f32, i32) -> f32;
    let jf = unsafe { ee.get_function::<F>("tr4c") }.unwrap();
    check(&|x, o, l| unsafe { jf.call(x, o, l) });
}

fn same(g: f32, e: f32, what: &str) {
    assert_eq!(g.to_bits(), e.to_bits(), "{what}: {g:e} vs {e:e}");
}

/// A table of fixed length (4, 5, 1024 and 2^20 points), no onset: the f32 split at every edge.
#[test]
fn fixed_table_clamps_equal_pd_model_bit_for_bit() {
    for n in [4usize, 5, 1024, 1 << 20] {
        let data = table(n);
        for level in [0u8, 2] {
            with_jit(
                &data,
                false,
                false,
                crate::compile::Precision::Double,
                level,
                |f| {
                    for x in xs(n as f32 - 3.0) {
                        let e = tabsig_ref(&data, true, x, 0.0);
                        same(
                            f(x, 7.0, 0),
                            e,
                            &format!("n={n} O{level} x={x:e} ({:#010x})", x.to_bits()),
                        );
                    }
                },
            );
        }
    }
}

/// A resized table of capacity 16 at its current lengths 3 (fewer than 4 points: zeros), 4, 5 and 16: the model over
/// the points below the length, at the edges of that length's clamps and of the capacity's.
#[test]
fn resized_table_clamps_equal_pd_model_bit_for_bit() {
    let cap = 16usize;
    let data = table(cap);
    for level in [0u8, 2] {
        with_jit(
            &data,
            false,
            true,
            crate::compile::Precision::Double,
            level,
            |f| {
                for len in [3usize, 4, 5, cap] {
                    let mut xv = xs(len as f32 - 3.0);
                    xv.extend(xs(cap as f32 - 3.0));
                    for x in xv {
                        let e = tabsig_ref(&data[..len], true, x, 0.0);
                        same(
                            f(x, 7.0, len as i32),
                            e,
                            &format!("len={len} O{level} x={x:e} ({:#010x})", x.to_bits()),
                        );
                    }
                }
            },
        );
    }
}

/// `-fprecision=single` with a signal onset: Pd's `findex` is the float sum `x + onset`, split as the no-onset
/// reader splits `x` (the model at the sum with onset 0: `(double)` of an f32 is exact). The onsets move each x
/// across the clamps and the int range.
#[test]
fn single_precision_onset_clamps_equal_pd_model_bit_for_bit() {
    for n in [4usize, 1024] {
        let data = table(n);
        for level in [0u8, 2] {
            with_jit(
                &data,
                true,
                false,
                crate::compile::Precision::Single,
                level,
                |f| {
                    for x in xs(n as f32 - 3.0) {
                        for o in [0.0f32, -0.0, 0.5, -1.0, 1.0, 2147483648.0, -2147483648.0] {
                            let e = tabsig_ref(&data, true, x + o, 0.0);
                            same(
                                f(x, o, 0),
                                e,
                                &format!("n={n} O{level} x={x:e} onset {o:e}"),
                            );
                        }
                    }
                },
            );
        }
    }
}

/// The f32 split converts with the saturating `fptoui.sat`: no `fabs` range test and no INT_MIN select, and the
/// double split of a default-precision signal onset keeps its conversion (`fptosi` of a double).
#[test]
fn f32_split_has_no_range_test_and_double_split_keeps_it() {
    use inkwell::values::AnyValue;
    let data = table(8);
    let t = TabSig {
        interp: true,
        name: "t".to_string(),
        data: std::rc::Rc::from(data.into_boxed_slice()),
        slot: None,
        alts: Vec::new(),
    };
    for onset in [false, true] {
        let ctx = Context::create();
        let module = ctx.create_module("tr4c");
        let builder = ctx.create_builder();
        let f32t = ctx.f32_type();
        let i32t = ctx.i32_type();
        let f = module.add_function(
            "tr4c",
            f32t.fn_type(&[f32t.into(), f32t.into()], false),
            None,
        );
        builder.position_at_end(ctx.append_basic_block(f, "entry"));
        let x = f.get_nth_param(0).unwrap().into_float_value();
        let o = f.get_nth_param(1).unwrap().into_float_value();
        let out = tabsig_sample(
            &module,
            &builder,
            f32t,
            i32t,
            &t,
            x,
            onset.then_some(o),
            None,
        );
        builder.build_return(Some(&out)).unwrap();
        let ir = f.print_to_string().to_string();
        if onset {
            assert!(ir.contains("fptosi double"), "double split:\n{ir}");
            assert!(!ir.contains("fptoui.sat"), "double split:\n{ir}");
        } else {
            assert!(ir.contains("@llvm.fptoui.sat.i32.f32"), "f32 split:\n{ir}");
            assert!(!ir.contains("-2147483648"), "f32 split:\n{ir}");
            assert!(!ir.contains("fptosi"), "f32 split:\n{ir}");
        }
    }
}
