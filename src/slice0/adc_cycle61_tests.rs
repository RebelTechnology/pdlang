    use super::*;
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;

    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcInFn = unsafe extern "C" fn(*mut u8, *const f32, *mut f32, i32);
    type NumFn = unsafe extern "C" fn() -> i32;

    fn patch(t: &str) -> Patch {
        pdparse::parse_patch(t).expect("parses")
    }

    fn ctx_mod<'c>(c: &'c Context, t: &str) -> Result<Module<'c>, String> {
        build_ctx_module_from_graph_seeded(c, "pdlang_graph", &patch(t), None)
    }

    /// Run `blocks` blocks of `n` with the NON-interleaved input `inp(ch, sample)` for `nin` channels.
    fn run(
        t: &str,
        nin: usize,
        n: usize,
        blocks: usize,
        inp: &dyn Fn(usize, usize) -> f32,
    ) -> Vec<f32> {
        let c = Context::create();
        let m = ctx_mod(&c, t).expect("lowers");
        Target::initialize_native(&InitializationConfig::default()).expect("native");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = unsafe { ee.get_function::<ProcInFn>("pdlang_process_in") }.unwrap();
        let ni = unsafe { ee.get_function::<NumFn>("pdlang_num_inputs") }.unwrap();
        assert_eq!(unsafe { ni.call() } as usize, nin);
        let mut st = vec![0u128; 64];
        unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
        let mut out_all = Vec::new();
        for b in 0..blocks {
            let mut i = vec![0f32; nin * n];
            for ch in 0..nin {
                for j in 0..n {
                    i[ch * n + j] = inp(ch, b * n + j);
                }
            }
            let mut o = vec![0f32; 2 * n];
            unsafe {
                pr.call(
                    st.as_mut_ptr() as *mut u8,
                    i.as_ptr(),
                    o.as_mut_ptr(),
                    n as i32,
                )
            };
            out_all.extend_from_slice(&o);
        }
        out_all
    }

    #[test]
    fn adc_channels_rules() {
        let n = |t: &str| patch(t).nodes[0].clone();
        let one = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~";
        assert_eq!(
            adc_channels(&n(&format!("{};\n", one))).unwrap(),
            vec![1, 2]
        );
        assert_eq!(adc_channels(&n(&format!("{} 3;\n", one))).unwrap(), vec![3]);
        assert_eq!(
            adc_channels(&n(&format!("{} 2 1;\n", one))).unwrap(),
            vec![2, 1]
        );
        assert!(adc_channels(&n(&format!("{} 1.5;\n", one)))
            .unwrap_err()
            .contains("not an integer"));
        assert!(adc_channels(&n(&format!("{} 0;\n", one)))
            .unwrap_err()
            .contains("outside 1..64"));
        // hvcc numInputBuffers = max over every adc~, connected or not ([V2] [V4], gen_c g4).
        let p = patch("#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X obj 0 0 adc~ 4;\n#X connect 0 0 1 0;\n");
        assert_eq!(adc_num_inputs(&p).unwrap(), 4);
        let q = patch(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
        );
        assert_eq!(adc_num_inputs(&q).unwrap(), 0);
    }

    const PASS: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";

    #[test]
    fn adc_ctx_exports_process_in_and_render_keeps_its_refusal() {
        let c = Context::create();
        let m = ctx_mod(&c, PASS).unwrap();
        assert!(m.get_function("pdlang_process").is_none());
        assert!(m.get_function("pdlang_process_in").is_some());
        assert!(m.get_function("pdlang_num_inputs").is_some());
        let e = build_module_from_graph_seeded(&c, "r", &patch(PASS), None)
            .err()
            .unwrap();
        assert!(e.contains("is driven by `adc~`"), "{}", e);
        // A patch without adc~ keeps the 3-argument pdlang_process and no pdlang_num_inputs.
        let m2 = ctx_mod(
            &c,
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
        )
        .unwrap();
        assert!(m2.get_function("pdlang_process").is_some());
        assert!(
            m2.get_function("pdlang_process_in").is_none()
                && m2.get_function("pdlang_num_inputs").is_none()
        );
        // An incoming edge into adc~ is refused (hvcc's adc has no inlet).
        let bad = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        assert!(ctx_mod(&c, bad)
            .err()
            .unwrap()
            .contains("adc~ (node 1) has an incoming connection"));
    }

    #[test]
    fn adc_passthrough_bits_and_minus_zero() {
        // L = in ch 0, R = in ch 1, through the dac~'s `x + 0.0` (-0.0 -> +0.0, [C2]); 3 blocks of 5.
        let v = |ch: usize, i: usize| {
            if i == 3 {
                -0.0
            } else {
                (ch * 100 + i) as f32 * 0.5 - 7.0
            }
        };
        let o = run(PASS, 2, 5, 3, &v);
        for b in 0..3 {
            for j in 0..5 {
                let i = b * 5 + j;
                let want = |ch: usize| (v(ch, i) + 0.0).to_bits();
                assert_eq!(o[b * 10 + j].to_bits(), want(0), "L {}", i);
                assert_eq!(o[b * 10 + 5 + j].to_bits(), want(1), "R {}", i);
            }
        }
        assert_eq!(o[3].to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn adc_channel_map_and_missing_channel_count() {
        // `adc~ 2 3` -> numInputs 3; L = channel 2, R = channel 3.
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 2 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";
        let v = |ch: usize, i: usize| (ch * 10 + i) as f32;
        let o = run(t, 3, 4, 2, &v);
        assert_eq!(&o[0..4], &[10.0, 11.0, 12.0, 13.0]);
        assert_eq!(&o[4..8], &[20.0, 21.0, 22.0, 23.0]);
        assert_eq!(&o[8..12], &[14.0, 15.0, 16.0, 17.0]);
    }

    #[test]
    fn adc_in_place_host_is_safe() {
        // c2owl passes the same buffers as input and output ([O1]): in == out must work.
        let c = Context::create();
        let m = ctx_mod(&c, "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 1 1 0;\n#X connect 0 0 1 1;\n").unwrap();
        Target::initialize_native(&InitializationConfig::default()).expect("native");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = unsafe { ee.get_function::<ProcInFn>("pdlang_process_in") }.unwrap();
        let mut st = vec![0u128; 4];
        unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
        let mut buf: Vec<f32> = (0..8).map(|k| k as f32 + 1.0).collect();
        let p = buf.as_mut_ptr();
        unsafe { pr.call(st.as_mut_ptr() as *mut u8, p, p, 4) };
        // swapped channels, read before written per sample
        assert_eq!(buf, vec![5.0, 6.0, 7.0, 8.0, 1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn adc_fanin_order_is_hvcc_reduce_order() {
        // gen_c g6 (hvcc's generated C: `__hv_fma_f(-2, 0.5, I0); __hv_add_f(.., I1)`): dac~ inlet 0 <- adc~ out 0,
        // `*~ 0.5`, adc~ out 1 in file order, with the `*~` BEFORE the adc~ in object order. hvcc's reduce moves the
        // `*~`'s connection first, then the adc~'s two (outlet order): ((s*0.5 + I0) + I1), the mul fused. With
        // s = -2, I0 = 1, I1 = 1e-8: fma(-2, 0.5, 1) + 1e-8 = 1e-8, while the connect order (I0 + I1) + .. gives 0.
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ -2;\n#X obj 0 0 *~ 0.5;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 2 0 3 0;\n#X connect 1 0 3 0;\n#X connect 0 0 1 0;\n#X connect 2 1 3 0;\n";
        let o = run(t, 2, 1, 1, &|ch, _| if ch == 0 { 1.0 } else { 1e-8 });
        let want = (-2.0f32).mul_add(0.5, 1.0) + 1e-8f32 + 0.0;
        assert_eq!(o[0].to_bits(), want.to_bits());
        assert_eq!(o[0], 1e-8f32);
    }

    #[test]
    fn adc_with_static_control_part_lowers() {
        // Cycle 61: adc~ left control.rs's host-input refusal list (it has no control let).
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
        let c = Context::create();
        assert!(ctx_mod(&c, t).is_ok());
    }
