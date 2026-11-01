    use super::*;

    // ===================== CYCLE 15: max~ and min~ =========================

    fn build_from_text<'c>(ctx: &'c Context, name: &str, text: &str) -> Module<'c> {
        let patch = pdparse::parse_patch(text).expect("patch must parse");
        build_module_from_graph(ctx, name, &patch).expect("graph must lower")
    }

    /// Byte-identity anchor for `test-osc.pd` (replaces the cycle-11 comparison
    /// with the hand-built osc~/dac~ builder, deleted in cycle 43): the graph
    /// walk, emitted to wasm32 exactly as `render-emit-mul-wasm` does, prints
    /// the committed `harness/evidence/pdlang_render_wasm.ll` byte for byte.
    /// That ref was re-baselined in cycle 43 from the hand-built builder's
    /// output with only the module name changed
    /// (`harness/evidence/mainclean-cycle43/`).
    #[test]
    fn graph_walk_test_osc_matches_committed_wasm_ref() {
        crate::init_all_targets();
        let ctx = Context::create();
        let m = build_from_text(&ctx, "pdlang_graph", TEST_OSC_PD);
        let out = std::env::temp_dir().join(format!("pdlang_osc_ref_{}.o", std::process::id()));
        crate::emit_object_for_triple(&m, &out, "wasm32-unknown-unknown", "generic", "")
            .expect("wasm emit");
        let _ = std::fs::remove_file(&out);
        assert_eq!(
            m.print_to_string().to_string(),
            include_str!("../../../harness/evidence/pdlang_render_wasm.ll"),
            "graph-walk IR for test-osc.pd must equal the committed wasm ref"
        );
    }

    /// `*~` is recognised by the parser as a lowerable `NodeKind::Object` with
    /// its scalar creation arg, and the graph walk lowers the scalar-`*~` chain
    /// from the parse (C6: the numbers come from the patch, not literals).
    #[test]
    fn scalar_mul_lowers_from_parse() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_MUL_PD).expect("mul patch must parse");
        // the `*~` node is a lowerable Object carrying its scalar arg.
        let mul = patch
            .nodes
            .iter()
            .find(|n| n.name == "*~")
            .expect("*~ node");
        assert_eq!(
            mul.kind,
            pdparse::NodeKind::Object,
            "*~ is a lowerable Object"
        );
        assert_eq!(
            mul.args,
            vec![pdparse::Arg::Num(0.5)],
            "*~ carries its scalar"
        );
        // it lowers through the single pass to valid IR with pdlang_render.
        let module = build_module_from_graph(&ctx, "test_mul", &patch).expect("lowers");
        assert!(
            module.verify().is_ok(),
            "scalar *~ module invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
        let f = module
            .get_function("pdlang_render")
            .expect("pdlang_render must be defined");
        assert_eq!(f.count_params(), 4);
    }

    /// CYCLE 11 CAPABILITY: the two-signal `*~` (`osc~ * osc~`, no scalar arg) —
    /// a hard error in cycle 10 — now lowers through the graph walk to valid IR.
    /// Two oscillators (two phase slots) feed the two signal inlets of `*~`, and
    /// their product reaches dac~.
    #[test]
    fn two_signal_mul_lowers_through_graph_walk() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_MUL2_PD).expect("two-signal mul must parse");
        let module = build_module_from_graph(&ctx, "test_mul2", &patch)
            .expect("two-signal *~ must lower through the graph walk");
        assert!(
            module.verify().is_ok(),
            "two-signal *~ module invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
        let ir = module.print_to_string().to_string();
        // two oscillators -> two phase accumulators.
        assert!(ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(ir.contains("%phase_r"), "second osc~ phase slot");
        // the `*~` is a plain fmul of two SIGNALS (both operands are %s2-class
        // SSA values, not a float constant) — no scalar constant multiply.
        assert!(
            ir.contains("fmul float %s2"),
            "two-signal *~ multiplies two oscillator samples (fmul of two SSA values)"
        );
        let f = module.get_function("pdlang_render").expect("pdlang_render");
        assert_eq!(f.count_params(), 4);
    }

    /// C2: every path the single pass emits carries ZERO fast-math flags — the
    /// `*~` is the plain `build_float_mul`, the osc~ kernel the existing true-FMA
    /// one. Checked on BOTH the scalar and the two-signal forms.
    #[test]
    fn graph_walk_has_no_fast_math() {
        let ctx = Context::create();
        for (name, pd) in [
            ("scalar_mul", TEST_MUL_PD),
            ("two_signal_mul", TEST_MUL2_PD),
            ("scalar_add", TEST_ADD_PD),
            ("two_signal_add", TEST_ADD2_PD),
            ("scalar_sub", TEST_SUB_PD),
            ("two_signal_sub", TEST_SUB2_PD),
            ("scalar_div", TEST_DIV_PD),
            ("two_signal_div", TEST_DIV2_PD),
            ("scalar_max", TEST_MAX_SCALAR_PD),
            ("two_signal_max", TEST_MAX2_PD),
            ("scalar_min", TEST_MIN_SCALAR_PD),
            ("two_signal_min", TEST_MIN2_PD),
        ] {
            let ir = build_from_text(&ctx, "c2", pd)
                .print_to_string()
                .to_string();
            for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: fast-math flag `{}` in {} IR",
                    flag,
                    name
                );
            }
            assert!(
                ir.contains("llvm.fma.f32"),
                "osc~ must use true llvm.fma.f32 ({})",
                name
            );
            // The binop lowers to its OWN op: `*~`->fmul, `+~`->fadd, `-~`->fsub,
            // `/~`->fdiv (wrapped in a divide-by-zero select), `max~`->the
            // llvm.maxnum.f32 intrinsic, `min~`->llvm.minnum.f32 (NOT arithmetic,
            // NOT an fcmp+select).
            let op = if name.contains("add") {
                "fadd float"
            } else if name.contains("sub") {
                "fsub float"
            } else if name.contains("div") {
                "fdiv float"
            } else if name.contains("max") {
                "llvm.maxnum.f32"
            } else if name.contains("min") {
                "llvm.minnum.f32"
            } else {
                "fmul float"
            };
            assert!(ir.contains(op), "binop must lower to `{}` ({})", op, name);
        }
    }

    /// The scalar is LIVE in codegen (C6 negative control): changing the `*~`
    /// scalar MUST change the emitted IR. If the scalar were ignored this would
    /// wrongly stay identical.
    #[test]
    fn mul_scalar_is_live_in_codegen() {
        let ctx = Context::create();
        let half = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        let quarter_pd = TEST_MUL_PD.replace("*~ 0.5", "*~ 0.25");
        let quarter = build_from_text(&ctx, "m", &quarter_pd)
            .print_to_string()
            .to_string();
        assert_ne!(
            half, quarter,
            "changing the *~ scalar must change the IR (scalar is live)"
        );
    }

    /// The two-signal and scalar forms produce DIFFERENT IR — the graph walk
    /// genuinely expresses two signal inlets, not a scalar in disguise (the exact
    /// failure mode Task 11.1 warns against).
    #[test]
    fn two_signal_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_MUL2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal *~ must differ from scalar *~ (a second oscillator + fmul of two signals)"
        );
    }

    /// CYCLE 12 CAPABILITY: `+~` is lowered through the graph walk and emits a
    /// plain `fadd` (the sibling of `*~`'s fmul), 0 fast-math. Checked on both
    /// the scalar `+~ 0.5` and the two-signal `osc~ + osc~` forms.
    #[test]
    fn add_emits_fadd_through_graph_walk() {
        let ctx = Context::create();
        // scalar +~ 0.5 -> `fadd float %s, 5.0e-01`
        let scalar_ir = build_from_text(&ctx, "add_s", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("fadd float"),
            "+~ must lower to a plain fadd"
        );
        assert!(
            scalar_ir.contains("5.000000e-01"),
            "scalar +~ 0.5 must add the constant 0.5"
        );
        assert!(
            !scalar_ir.contains("fmul float %s2, 5.000000e-01")
                && !scalar_ir.contains("fmul float 5.000000e-01"),
            "scalar +~ must be an add, not a multiply by the scalar"
        );
        // two-signal +~ -> `fadd float %sL, %sR` (both SSA signal values)
        let two_ir = build_from_text(&ctx, "add_2", TEST_ADD2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("fadd float %s2"),
            "two-signal +~ must add two oscillator samples (fadd of two SSA values)"
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        // both produce valid IR with the pdlang_render entry.
        for pd in [TEST_ADD_PD, TEST_ADD2_PD] {
            let m = build_from_text(&ctx, "add_v", pd);
            assert!(
                m.verify().is_ok(),
                "+~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// The two-signal and scalar `+~` forms produce DIFFERENT IR — the graph
    /// walk genuinely expresses two signal inlets for `+~`, not a scalar in
    /// disguise (mirrors `two_signal_differs_from_scalar` for `*~`).
    #[test]
    fn two_signal_add_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_ADD2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal +~ must differ from scalar +~ (a second oscillator + fadd of two signals)"
        );
    }

    /// `+~` and `*~` of the same shape emit DIFFERENT IR — the dispatch arm
    /// genuinely chooses `fadd` vs `fmul` from the parsed object class, not a
    /// shared op. (Scalar forms: `+~ 0.5` vs `*~ 0.5`.)
    #[test]
    fn add_differs_from_mul() {
        let ctx = Context::create();
        let add = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let mul = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        assert_ne!(add, mul, "+~ (fadd) must emit different IR from *~ (fmul)");
        assert!(add.contains("fadd float") && !add.contains("fmul float %s2, 5"));
        assert!(mul.contains("fmul float"));
    }

    /// The `+~` scalar is LIVE in codegen (C6 negative control): changing the
    /// `+~` scalar MUST change the emitted IR.
    #[test]
    fn add_scalar_is_live_in_codegen() {
        let ctx = Context::create();
        let half = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let quarter_pd = TEST_ADD_PD.replace("+~ 0.5", "+~ 0.25");
        let quarter = build_from_text(&ctx, "m", &quarter_pd)
            .print_to_string()
            .to_string();
        assert_ne!(
            half, quarter,
            "changing the +~ scalar must change the IR (scalar is live)"
        );
    }

    // ===================== CYCLE 13: -~ and /~ =============================

    /// CYCLE 13 CAPABILITY: `-~` lowers through the graph walk and emits a plain
    /// `fsub` (the non-commutative sibling of `*~`/`+~`), 0 fast-math. Checked
    /// on both the scalar `-~ 0.5` and the two-signal `osc~ - osc~` forms.
    #[test]
    fn sub_emits_fsub_through_graph_walk() {
        let ctx = Context::create();
        // scalar -~ 0.5 -> `fsub float %s, 5.0e-01`
        let scalar_ir = build_from_text(&ctx, "sub_s", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("fsub float"),
            "-~ must lower to a plain fsub"
        );
        assert!(
            scalar_ir.contains("5.000000e-01"),
            "scalar -~ 0.5 must subtract the constant 0.5"
        );
        // two-signal -~ -> `fsub float %sL, %sR` (both SSA signal values)
        let two_ir = build_from_text(&ctx, "sub_2", TEST_SUB2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("fsub float %s2"),
            "two-signal -~ must subtract two oscillator samples (fsub of two SSA values)"
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        for pd in [TEST_SUB_PD, TEST_SUB2_PD] {
            let m = build_from_text(&ctx, "sub_v", pd);
            assert!(
                m.verify().is_ok(),
                "-~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// CYCLE 13 CAPABILITY: `/~` lowers through the graph walk and emits a plain
    /// `fdiv` WRAPPED in hvcc's divide-by-zero guard (an `fcmp oeq … 0` + a
    /// `select`), 0 fast-math. Checked on scalar `/~ 2.0` and two-signal forms.
    #[test]
    fn div_emits_fdiv_through_graph_walk() {
        let ctx = Context::create();
        // scalar /~ 2.0 -> `fdiv float %s, 2.0e+00`
        let scalar_ir = build_from_text(&ctx, "div_s", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("fdiv float"),
            "/~ must lower to a plain fdiv"
        );
        assert!(
            scalar_ir.contains("2.000000e+00"),
            "scalar /~ 2.0 must divide by the constant 2.0"
        );
        // the divide-by-zero guard (matches hvcc `(d!=0)?q:0`) is emitted as a
        // `select`. For a CONSTANT non-zero divisor (2.0) LLVM constant-folds the
        // `fcmp oeq 2.0, 0.0` to `false`, so the printed form is
        // `select i1 false, float 0.0, float %div` — the guard is present but
        // proven inert at compile time (correct: 2.0 is never zero). The live
        // `fcmp oeq` is exercised in the two-signal form (div_has_hvcc_… test).
        assert!(
            scalar_ir.contains("select i1"),
            "/~ must carry hvcc's divide-by-zero guard (a select): {}",
            scalar_ir
        );
        // two-signal /~ -> `fdiv float %sL, %sR` (both SSA signal values)
        let two_ir = build_from_text(&ctx, "div_2", TEST_DIV2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("fdiv float %s2"),
            "two-signal /~ must divide two oscillator samples (fdiv of two SSA values)"
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        assert!(
            two_ir.contains("fcmp oeq float") && two_ir.contains("select i1"),
            "two-signal /~ must carry the divide-by-zero guard"
        );
        for pd in [TEST_DIV_PD, TEST_DIV2_PD] {
            let m = build_from_text(&ctx, "div_v", pd);
            assert!(
                m.verify().is_ok(),
                "/~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// The two-signal and scalar `-~` forms produce DIFFERENT IR — the graph
    /// walk genuinely expresses two signal inlets for `-~`, not a scalar in
    /// disguise (mirrors `two_signal_differs_from_scalar`).
    #[test]
    fn two_signal_sub_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_SUB2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal -~ must differ from scalar -~ (a second oscillator + fsub of two signals)"
        );
    }

    /// The two-signal and scalar `/~` forms produce DIFFERENT IR.
    #[test]
    fn two_signal_div_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_DIV2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal /~ must differ from scalar /~ (a second oscillator + fdiv of two signals)"
        );
    }

    /// The FOUR elementary arithmetic binops emit FOUR DISTINCT ops — the
    /// dispatch arm genuinely chooses `fmul`/`fadd`/`fsub`/`fdiv` from the parsed
    /// object class, not a shared op. (Scalar forms of the same osc~→bin→dac~
    /// shape.) Extends `add_differs_from_mul` to the whole family.
    #[test]
    fn four_binops_emit_distinct_ops() {
        let ctx = Context::create();
        let mul = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        let add = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let sub = build_from_text(&ctx, "m", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        let div = build_from_text(&ctx, "m", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        // each carries its own op.
        assert!(mul.contains("fmul float"), "*~ emits fmul");
        assert!(add.contains("fadd float"), "+~ emits fadd");
        assert!(sub.contains("fsub float"), "-~ emits fsub");
        assert!(div.contains("fdiv float"), "/~ emits fdiv");
        // and the four IRs are pairwise distinct (distinct dispatch).
        let all = [&mul, &add, &sub, &div];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j], "binop IRs {} and {} must differ", i, j);
            }
        }
    }

    /// `/~` divide-by-zero MATCHES hvcc (C1): hvcc's `__hv_div_f` scalar path is
    /// `(bIn1 != 0.0f) ? (bIn0/bIn1) : 0.0f`, so pdlang wraps the fdiv in an
    /// `fcmp oeq …, 0` + `select` yielding 0 on a zero divisor. The guard must
    /// be present; a bare fdiv would diverge where the divisor crosses zero.
    #[test]
    fn div_has_hvcc_divide_by_zero_guard() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "m", TEST_DIV2_PD)
            .print_to_string()
            .to_string();
        assert!(ir.contains("fdiv float"), "the division itself (fdiv)");
        assert!(
            ir.contains("fcmp oeq float"),
            "the zero test (fcmp oeq against 0) — hvcc's `bIn1 != 0`"
        );
        assert!(
            ir.contains("select i1"),
            "the select that yields 0 on a zero divisor — hvcc's `? q : 0`"
        );
    }

    /// The `-~`/`/~` scalars are LIVE in codegen (C6 negative control): changing
    /// the creation arg MUST change the emitted IR.
    #[test]
    fn sub_div_scalars_are_live_in_codegen() {
        let ctx = Context::create();
        let sub_half = build_from_text(&ctx, "m", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        let sub_q = build_from_text(&ctx, "m", &TEST_SUB_PD.replace("-~ 0.5", "-~ 0.25"))
            .print_to_string()
            .to_string();
        assert_ne!(sub_half, sub_q, "changing the -~ scalar must change the IR");
        let div_two = build_from_text(&ctx, "m", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        let div_four = build_from_text(&ctx, "m", &TEST_DIV_PD.replace("/~ 2.0", "/~ 4.0"))
            .print_to_string()
            .to_string();
        assert_ne!(
            div_two, div_four,
            "changing the /~ scalar must change the IR"
        );
    }

    /// A `/~` with no scalar arg AND no signal on inlet 1 is an honest hard error, never a silent guess
    /// (C6). Cycle 59: an arg-less `-~` is pd2hv's k = 0.0 (paramsig-cycle59 [P1]), hv2ir's `f_` identity
    /// ([V2]): it lowers exactly as `-~ 0`.
    #[test]
    fn sub_div_with_no_second_operand_is_error() {
        let ctx = Context::create();
        let pd = |class: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                class
            )
        };
        let patch = pdparse::parse_patch(&pd("/~")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("no signal on inlet 1") || err.contains("no connection into"),
            "/~: {}",
            err
        );
        let ir = |c: &str| {
            let p = pdparse::parse_patch(&pd(c)).expect("parses");
            let m = build_module_from_graph(&ctx, "m", &p).expect("lowers");
            m.print_to_string().to_string()
        };
        assert_eq!(ir("-~"), ir("-~ 0"));
    }

    /// Cycle 59: an arg-less `+~` with nothing on inlet 1 is pd2hv's k = 0.0 (paramsig-cycle59 [P1]),
    /// hv2ir's `f_` identity ([V2] lines 101-126): it lowers exactly as `+~ 0` (before cycle 59: refused).
    #[test]
    fn add_with_no_second_operand_is_error() {
        // osc~ 440 -> +~ (no arg), second inlet left unfed.
        let pd = |c: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                c
            )
        };
        let ctx = Context::create();
        let ir = |c: &str| {
            let p = pdparse::parse_patch(&pd(c)).expect("parses");
            let m = build_module_from_graph(&ctx, "m", &p).expect("lowers");
            m.print_to_string().to_string()
        };
        assert_eq!(ir("+~"), ir("+~ 0"));
    }

    /// A `*~` with no scalar arg AND no signal on inlet 1 is an honest hard
    /// error, never a silent guess (C6).
    #[test]
    fn mul_with_no_second_operand_is_error() {
        // osc~ 440 -> *~ (no arg), second inlet left unfed.
        let pd = "#N canvas 0 0 300 200 10;\n\
            #X obj 23 21 osc~ 440;\n\
            #X obj 23 51 *~;\n\
            #X obj 23 81 dac~;\n\
            #X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n\
            #X connect 1 0 2 1;\n";
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("no signal on inlet 1") || err.contains("no connection into"),
            "{}",
            err
        );
    }

    // ===================== CYCLE 14: sig~ ==================================

    /// CYCLE 14 CAPABILITY: `sig~` lowers through the graph walk as a constant
    /// SOURCE — it emits a plain `ConstantFP` (`float 2.5e-01` for `sig~ 0.25`),
    /// NOT a kernel call, NOT an arithmetic op, and carries NO phase accumulator
    /// (unlike `osc~`). A pure `sig~ → dac~` chain has NO `%phase` slot and no
    /// `llvm.fma`/`osc` math at all.
    #[test]
    fn sig_emits_constant_float_not_kernel() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "sig", TEST_SIG_PD)
            .print_to_string()
            .to_string();
        // the constant 0.25 is present as an f32 literal stored to the output…
        assert!(
            ir.contains("2.500000e-01"),
            "sig~ 0.25 must emit the constant 0.25 as a ConstantFP:\n{}",
            ir
        );
        // …and a pure sig~ -> dac~ chain uses NO oscillator machinery: no phase
        // accumulator, no osc~ kernel call. sig~ is a leaf constant, not osc~.
        assert!(
            !ir.contains("%phase"),
            "a pure sig~ -> dac~ chain must have NO phase accumulator (sig~ is stateless)"
        );
        // The `llvm.fma.f32` DECLARATION is always emitted by the builder, but a
        // pure sig~ chain must never CALL it (no osc~ kernel runs).
        assert!(
            !ir.contains("call float @llvm.fma.f32"),
            "a pure sig~ -> dac~ chain must NOT call the osc~ FMA kernel"
        );
        // and sig~ emits no arithmetic op by itself (it is a plain constant).
        for op in ["fmul float", "fadd float", "fsub float", "fdiv float"] {
            assert!(
                !ir.contains(op),
                "a pure sig~ -> dac~ chain must emit no `{}` (sig~ is a constant source)",
                op
            );
        }
        let m = build_from_text(&ctx, "sig_v", TEST_SIG_PD);
        assert!(
            m.verify().is_ok(),
            "sig~ module invalid IR: {:?}",
            m.verify().err().map(|e| e.to_string())
        );
        assert_eq!(
            m.get_function("pdlang_render")
                .expect("pdlang_render")
                .count_params(),
            4
        );
    }

    /// `sig~` with NO creation arg defaults to the constant 0.0 — matching
    /// hvcc's `sig~` (heavy `var`/`__var_k~f` with k=0, which emits all zeros).
    /// The emitted IR stores `float 0.0...` to both output channels and carries
    /// no other non-zero constant / arithmetic (a constant-0 source).
    #[test]
    fn sig_no_arg_defaults_to_zero() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "sig0", TEST_SIG_NOARG_PD)
            .print_to_string()
            .to_string();
        // The stored sample value is 0.0 (printed as `0.000000e+00`).
        assert!(
            ir.contains("store float 0.000000e+00"),
            "no-arg sig~ must emit a constant 0.0 to the output (hvcc default):\n{}",
            ir
        );
        // No other (non-zero) signal constant appears and no arithmetic op runs.
        assert!(
            !ir.contains("2.500000e-01") && !ir.contains("5.000000e-01"),
            "no-arg sig~ must not carry a non-zero signal constant"
        );
        // And the no-arg form differs from the 0.25 form (the arg is LIVE).
        let ir_025 = build_from_text(&ctx, "sig025", TEST_SIG_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            ir, ir_025,
            "changing the sig~ creation arg must change the IR (the constant is live)"
        );
    }

    /// CYCLE 14 KEY BAR: a `sig~` output feeds a binop inlet and resolves as the
    /// SECOND SIGNAL — exactly as a second `osc~` does. In `osc~ 440 * sig~ 0.5`,
    /// the `*~` is a two-signal `fmul` whose right operand is the `sig~`
    /// constant (0.5), NOT a scalar creation arg folded into the `*~`. The `*~`
    /// node carries no creation arg, so the right operand comes from inlet 1 =
    /// the sig~ source. There is exactly ONE oscillator (ONE phase slot): the
    /// sig~ adds no phase accumulator.
    #[test]
    fn sig_feeds_binop_as_second_signal() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_SIG_MUL_PD).expect("sig*osc patch must parse");
        // The `*~` has NO creation arg — its right operand is the sig~ SIGNAL.
        let mul = patch
            .nodes
            .iter()
            .find(|n| n.name == "*~")
            .expect("*~ node");
        assert!(
            mul.args.is_empty(),
            "the *~ must have no scalar arg (its second operand is the sig~ signal)"
        );
        let ir = build_module_from_graph(&ctx, "sigmul", &patch)
            .expect("sig~-into-binop must lower")
            .print_to_string()
            .to_string();
        // The multiply is a two-operand fmul and the sig~ constant 0.5 is the
        // right operand reaching the binop (the `*~` carries no 0.5 arg itself).
        assert!(ir.contains("fmul float"), "the *~ emits an fmul");
        assert!(
            ir.contains("5.000000e-01"),
            "the sig~ 0.5 constant must reach the binop as its operand:\n{}",
            ir
        );
        // Exactly ONE oscillator: the left operand is osc~ 440 (one phase slot);
        // sig~ is a stateless constant, so it adds no second phase accumulator.
        assert!(ir.contains("%phase_l"), "the osc~ 440 phase slot");
        assert!(
            !ir.contains("%phase_r"),
            "sig~ must NOT allocate a phase accumulator (only the one osc~ has one)"
        );
        assert!(
            ir.contains("llvm.fma.f32"),
            "the osc~ 440 operand still uses the true FMA kernel"
        );
        let m = build_module_from_graph(&ctx, "sigmul_v", &patch).expect("lowers");
        assert!(
            m.verify().is_ok(),
            "sig~-into-binop module invalid IR: {:?}",
            m.verify().err().map(|e| e.to_string())
        );
    }

    /// `sig~` is DISTINCT from the `osc~` source: `sig~ 0.25 → dac~` and
    /// `osc~ 0.25 → dac~` (nonsensical freq, but valid shape) emit different IR
    /// — the sig~ path is a bare constant with no phase/FMA, the osc~ path the
    /// full phasor+poly kernel. Proves sig~ is not silently treated as an osc~.
    #[test]
    fn sig_is_distinct_from_osc() {
        let ctx = Context::create();
        let sig_ir = build_from_text(&ctx, "s", TEST_SIG_PD)
            .print_to_string()
            .to_string();
        // Same topology but an osc~ 0.25 source instead of sig~ 0.25.
        let osc_pd = TEST_SIG_PD.replace("sig~ 0.25", "osc~ 0.25");
        let osc_ir = build_from_text(&ctx, "o", &osc_pd)
            .print_to_string()
            .to_string();
        assert_ne!(
            sig_ir, osc_ir,
            "sig~ 0.25 must emit different IR from osc~ 0.25 (constant vs phasor kernel)"
        );
        // Positive discriminators: sig~ has no phase/FMA call; osc~ has both.
        assert!(!sig_ir.contains("%phase") && !sig_ir.contains("call float @llvm.fma.f32"));
        assert!(osc_ir.contains("%phase") && osc_ir.contains("call float @llvm.fma.f32"));
    }

    /// C2: the sig~ paths carry ZERO fast-math flags (a plain ConstantFP has no
    /// flags; the sig~-into-binop path keeps the plain fmul + true-FMA osc~).
    #[test]
    fn sig_has_no_fast_math() {
        let ctx = Context::create();
        for (name, pd) in [("sig", TEST_SIG_PD), ("sig_mul", TEST_SIG_MUL_PD)] {
            let ir = build_from_text(&ctx, "c2sig", pd)
                .print_to_string()
                .to_string();
            for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: fast-math flag `{}` in {} IR",
                    flag,
                    name
                );
            }
        }
    }

    // ===================== CYCLE 15: max~ and min~ =========================

    /// CYCLE 15 CAPABILITY: `max~` lowers through the graph walk to a call to the
    /// `llvm.maxnum.f32` intrinsic (= hvcc's `fmaxf`), NOT an `fcmp`+`select` or
    /// an arithmetic op (C1 match-hvcc). Checked on both the scalar `max~ 0` and
    /// the two-signal `osc~ max~ osc~` forms.
    #[test]
    fn max_emits_maxnum_through_graph_walk() {
        let ctx = Context::create();
        // scalar max~ 0 -> `call float @llvm.maxnum.f32(float %s, float 0.0)`
        let scalar_ir = build_from_text(&ctx, "max_s", TEST_MAX_SCALAR_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("call float @llvm.maxnum.f32"),
            "max~ must lower to a call to llvm.maxnum.f32:\n{}",
            scalar_ir
        );
        // it is NOT an fcmp+select and NOT an arithmetic op (C1). (The osc~
        // kernel itself legitimately uses fsub/fmul/fadd for the phasor+poly
        // math; the C1 risk is the max~ node being lowered as a compare-select
        // instead of the intrinsic, so that is what we forbid.)
        assert!(
            !scalar_ir.contains("fcmp ogt") && !scalar_ir.contains("fcmp olt"),
            "max~ must NOT be an fcmp compare-select (C1): use the intrinsic"
        );
        // two-signal max~ -> the intrinsic call on two SSA signal operands.
        let two_ir = build_from_text(&ctx, "max_2", TEST_MAX2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("call float @llvm.maxnum.f32(float %s2"),
            "two-signal max~ must call llvm.maxnum.f32 on two oscillator samples:\n{}",
            two_ir
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        for pd in [TEST_MAX_SCALAR_PD, TEST_MAX2_PD] {
            let m = build_from_text(&ctx, "max_v", pd);
            assert!(
                m.verify().is_ok(),
                "max~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// CYCLE 15 CAPABILITY: `min~` lowers to a call to `llvm.minnum.f32`
    /// (= hvcc's `fminf`), NOT an `fcmp`+`select` or arithmetic (C1). Checked on
    /// the scalar `min~ 0` and the two-signal forms.
    #[test]
    fn min_emits_minnum_through_graph_walk() {
        let ctx = Context::create();
        let scalar_ir = build_from_text(&ctx, "min_s", TEST_MIN_SCALAR_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("call float @llvm.minnum.f32"),
            "min~ must lower to a call to llvm.minnum.f32:\n{}",
            scalar_ir
        );
        assert!(
            !scalar_ir.contains("fcmp ogt") && !scalar_ir.contains("fcmp olt"),
            "min~ must NOT be an fcmp compare-select (C1): use the intrinsic"
        );
        // (The osc~ kernel legitimately uses fsub/fmul/fadd; see the max~ test.)
        let two_ir = build_from_text(&ctx, "min_2", TEST_MIN2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("call float @llvm.minnum.f32(float %s2"),
            "two-signal min~ must call llvm.minnum.f32 on two oscillator samples:\n{}",
            two_ir
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        for pd in [TEST_MIN_SCALAR_PD, TEST_MIN2_PD] {
            let m = build_from_text(&ctx, "min_v", pd);
            assert!(
                m.verify().is_ok(),
                "min~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
        }
    }

    /// `max~` and `min~` emit DIFFERENT IR — the dispatch arm genuinely chooses
    /// `llvm.maxnum.f32` vs `llvm.minnum.f32` from the parsed object class.
    #[test]
    fn max_differs_from_min() {
        let ctx = Context::create();
        let max = build_from_text(&ctx, "m", TEST_MAX2_PD)
            .print_to_string()
            .to_string();
        let min = build_from_text(&ctx, "m", TEST_MIN2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            max, min,
            "max~ (maxnum) must emit different IR from min~ (minnum)"
        );
        assert!(max.contains("llvm.maxnum.f32") && !max.contains("llvm.minnum.f32"));
        assert!(min.contains("llvm.minnum.f32") && !min.contains("llvm.maxnum.f32"));
    }

    /// The two-signal and scalar `max~`/`min~` forms produce DIFFERENT IR — the
    /// graph walk genuinely expresses two signal inlets, not a scalar in
    /// disguise (two phase slots + an intrinsic call on two SSA values).
    #[test]
    fn two_signal_minmax_differs_from_scalar() {
        let ctx = Context::create();
        for (scalar_pd, two_pd, which) in [
            (TEST_MAX_SCALAR_PD, TEST_MAX2_PD, "max~"),
            (TEST_MIN_SCALAR_PD, TEST_MIN2_PD, "min~"),
        ] {
            let scalar = build_from_text(&ctx, "m", scalar_pd)
                .print_to_string()
                .to_string();
            let two = build_from_text(&ctx, "m", two_pd)
                .print_to_string()
                .to_string();
            assert_ne!(
                scalar, two,
                "two-signal {} must differ from scalar {} (a second oscillator)",
                which, which
            );
            // the two-signal form has two phase accumulators; the scalar one.
            assert!(two.contains("%phase_l") && two.contains("%phase_r"));
            assert!(scalar.contains("%phase_l") && !scalar.contains("%phase_r"));
        }
    }

    /// `max~`/`min~` are DISTINCT from the arithmetic binops (`*~`/`+~`/`-~`/`/~`)
    /// of the same osc~→bin→dac~ shape — the dispatch genuinely chooses the
    /// intrinsic over an arithmetic op from the parsed class.
    #[test]
    fn minmax_distinct_from_arithmetic() {
        let ctx = Context::create();
        let max = build_from_text(&ctx, "m", TEST_MAX_SCALAR_PD)
            .print_to_string()
            .to_string();
        let min = build_from_text(&ctx, "m", TEST_MIN_SCALAR_PD)
            .print_to_string()
            .to_string();
        // scalar max~/min~ carry the intrinsic and no arithmetic binop on the signal.
        assert!(max.contains("llvm.maxnum.f32"));
        assert!(min.contains("llvm.minnum.f32"));
        // pairwise distinct from the four arithmetic ops.
        for arith_pd in [TEST_MUL_PD, TEST_ADD_PD, TEST_SUB_PD, TEST_DIV_PD] {
            let a = build_from_text(&ctx, "m", arith_pd)
                .print_to_string()
                .to_string();
            assert_ne!(max, a, "max~ IR must differ from an arithmetic binop");
            assert_ne!(min, a, "min~ IR must differ from an arithmetic binop");
        }
    }

    /// A `max~` / `min~` with no scalar arg AND no signal on inlet 1 is an honest
    /// hard error, never a silent guess (C6) — same discipline as the other binops.
    #[test]
    fn minmax_with_no_second_operand_is_error() {
        let ctx = Context::create();
        for class in ["max~", "min~"] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                class
            );
            let patch = pdparse::parse_patch(&pd).expect("parses");
            let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
            assert!(
                err.contains("no signal on inlet 1") || err.contains("no connection into"),
                "{}: {}",
                class,
                err
            );
        }
    }

    // ===================== CYCLE 16: clip~ (composite) =====================

    /// `sig~ <k> → clip~ <args> → dac~` (both inlets).
    fn sig_clip_pd(k: &str, clip_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 sig~ {};\n\
             #X obj 23 51 clip~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            k, clip_args
        )
    }

    /// JIT-execute the emitted `pdlang_render` for ONE block of `bs` samples and
    /// return the block-major `[bs L][bs R]` output. Runs the real emitted code.
    fn jit_render(m: &Module, bs: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * bs];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, 1) };
        out
    }

    /// CYCLE 16 CAPABILITY: `clip~ <lo> <hi>` expands to a min~-INSIDE-max~
    /// composite — hvcc's clip~.pd order `max(min(x, hi), lo)` — reusing the
    /// cycle-15 intrinsics. The `llvm.maxnum.f32` call's first operand is the
    /// `llvm.minnum.f32` result (`%min`), and the bounds sit on the right arms.
    #[test]
    fn clip_emits_min_inside_max() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "clip", TEST_CLIP_OSC_PD)
            .print_to_string()
            .to_string();
        let min_line = ir
            .lines()
            .find(|l| l.contains("= call float @llvm.minnum.f32("))
            .unwrap_or_else(|| panic!("clip~ must call llvm.minnum.f32:\n{}", ir));
        let max_line = ir
            .lines()
            .find(|l| l.contains("= call float @llvm.maxnum.f32("))
            .unwrap_or_else(|| panic!("clip~ must call llvm.maxnum.f32:\n{}", ir));
        // inner: min(osc, hi=0.5); outer: max(%min, lo=-0.5)
        assert!(
            min_line.contains("%min = ") && min_line.contains("float 5.000000e-01)"),
            "inner min~ $2 must clamp the UPPER bound 0.5: {}",
            min_line
        );
        assert!(
            max_line.contains("(float %min, float -5.000000e-01)"),
            "outer max~ $1 must take the min~ result and the LOWER bound -0.5: {}",
            max_line
        );
        // exactly one of each (one composite) and the min precedes the max.
        assert_eq!(ir.matches("= call float @llvm.minnum.f32(").count(), 1);
        assert_eq!(ir.matches("= call float @llvm.maxnum.f32(").count(), 1);
        assert!(ir.find(min_line).unwrap() < ir.find(max_line).unwrap());
        for pd in [TEST_CLIP_PD, TEST_CLIP_OSC_PD] {
            let m = build_from_text(&ctx, "clip_v", pd);
            assert!(
                m.verify().is_ok(),
                "clip~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
        }
    }

    /// The default form binds hvcc's `@hv_arg` defaults lower=0, upper=1, each
    /// independently (`clip~ 0.2` keeps upper=1).
    #[test]
    fn clip_default_binds_0_1() {
        let ctx = Context::create();
        let none = build_from_text(&ctx, "c0", &sig_clip_pd("0.25", ""))
            .print_to_string()
            .to_string();
        assert!(
            none.contains("call float @llvm.minnum.f32(float 2.500000e-01, float 1.000000e+00)"),
            "no-arg clip~ upper default must be 1:\n{}",
            none
        );
        assert!(
            none.contains("call float @llvm.maxnum.f32(float %min, float 0.000000e+00)"),
            "no-arg clip~ lower default must be 0:\n{}",
            none
        );
        let one = build_from_text(&ctx, "c1", &sig_clip_pd("0.25", " 0.125"))
            .print_to_string()
            .to_string();
        assert!(one.contains("call float @llvm.minnum.f32(float 2.500000e-01, float 1.000000e+00)"));
        assert!(one.contains("call float @llvm.maxnum.f32(float %min, float 1.250000e-01)"));
    }

    /// The clamp is numerically correct on known inputs — the EMITTED code is
    /// JIT-executed. Includes the lo > hi case, which DISCRIMINATES hvcc's
    /// max(min(x,hi),lo) order (→ lo) from min(max(x,lo),hi) (→ hi).
    #[test]
    fn clip_clamps_known_inputs() {
        let cases: [(&str, &str, f32); 7] = [
            ("2", " -0.7 1.1", 1.1_f32),     // hvcc test-clip.pd: above upper
            ("-3", " -0.7 1.1", -0.7_f32),   // below lower
            ("0.25", " -0.7 1.1", 0.25_f32), // inside: pass-through
            ("5", "", 1.0_f32),              // default upper 1
            ("-5", "", 0.0_f32),             // default lower 0
            ("0.5", "", 0.5_f32),            // default inside
            ("0", " 0.5 -0.5", 0.5_f32),     // lo > hi: hvcc order yields lo
        ];
        for (k, args, want) in cases {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "jit", &sig_clip_pd(k, args));
            let out = jit_render(&m, 8);
            for (i, v) in out.iter().enumerate() {
                assert_eq!(
                    v.to_bits(),
                    want.to_bits(),
                    "sig~ {} -> clip~{}: sample {} = {} (want {})",
                    k,
                    args,
                    i,
                    v,
                    want
                );
            }
        }
    }

    /// C2 + no new intrinsic: clip~ IR carries ZERO fast-math flags and declares
    /// nothing beyond the existing llvm.fma / llvm.fabs / llvm.maxnum / llvm.minnum.
    #[test]
    fn clip_has_no_fast_math_and_no_new_intrinsic() {
        let ctx = Context::create();
        for (name, pd) in [("clip", TEST_CLIP_PD), ("clip_osc", TEST_CLIP_OSC_PD)] {
            let ir = build_from_text(&ctx, "c2clip", pd)
                .print_to_string()
                .to_string();
            for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: fast-math flag `{}` in {} IR",
                    flag,
                    name
                );
            }
            // fma + fabs are the pre-existing osc~ kernel; maxnum/minnum the
            // cycle-15 comparison arms clip~ reuses. Anything else is new.
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.maxnum.f32")
                        || decl.contains("@llvm.minnum.f32"),
                    "{}: unexpected declaration (new intrinsic/kernel?): {}",
                    name,
                    decl
                );
            }
        }
    }

    /// Out-of-scope clip~ inputs are honest hard errors (C6): a connection into a
    /// control (bound) inlet, and a non-numeric creation arg.
    #[test]
    fn clip_out_of_scope_is_error() {
        let ctx = Context::create();
        let ctl = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 clip~ -0.5 0.5;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 0.1;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(ctl).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("control inlet 1"), "{}", err);
        let patch = pdparse::parse_patch(&sig_clip_pd("1", " lo 1")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("not a number"), "{}", err);
    }

    // ---------------- cycle 17: standalone phasor~ <f> (D41) ----------------

    /// `phasor~ <args> → dac~` (both inlets).
    fn phasor_pd(args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 phasor~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 0 0 1 1;\n",
            args
        )
    }

    /// hvcc's `__hv_phasor_k_f` (HV_SIMD_NONE) reference, computed in Rust:
    /// phase=0; inc=(int32)((double)(float)f * (2^32/sr)); out-then-advance.
    fn hvcc_phasor_ref(freq: f64, n: usize) -> Vec<f32> {
        let inc = ((freq as f32) as f64 * (4294967296.0 / 48000.0)) as i32;
        let mut phase: u32 = 0;
        (0..n)
            .map(|_| {
                let out = f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0;
                phase = phase.wrapping_add(inc as u32);
                out
            })
            .collect()
    }

    /// phasor~ lowers to the bare ramp: the `ph_` bit-trick + `fsub 1.0` +
    /// i32 advance — NO polynomial, NO `llvm.fma`/`llvm.fabs` call of its own
    /// (distinct from osc~), and a valid module.
    #[test]
    fn phasor_emits_ramp_without_polynomial() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ph", &phasor_pd(" 440"));
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        for needle in [
            "%ph_phase = load i32",
            "%ph_sh = lshr i32 %ph_phase, 9",
            "%ph_or = or i32 %ph_sh, 1065353216",
            "%ph_f = bitcast i32 %ph_or to float",
            "%ph_out = fsub float %ph_f, 1.000000e+00",
            "%ph_next = add i32 %ph_phase, %inc",
        ] {
            assert!(ir.contains(needle), "missing `{}` in:\n{}", needle, ir);
        }
        // No kernel call at all in the body: no fma, no fabs, no polynomial.
        assert!(
            !ir.contains("call float"),
            "phasor~ must not call any kernel:\n{}",
            ir
        );
        for poly in ["%x2", "%x3", "%x5", "%absf", "%s1", "%s2"] {
            assert!(
                !ir.contains(poly),
                "osc~ polynomial value `{}` leaked:\n{}",
                poly,
                ir
            );
        }
        // Fan-out to both dac~ inlets advances the ONE phase once per sample.
        assert_eq!(ir.matches("%ph_next = add").count(), 1);
        // And it is not osc~'s IR.
        let osc = build_from_text(&ctx, "o", &phasor_pd(" 440").replace("phasor~", "osc~"))
            .print_to_string()
            .to_string();
        assert_ne!(osc, ir);
    }

    /// Two `phasor~` nodes get two independent phase slots and two advances.
    #[test]
    fn two_phasors_get_two_slots() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ph2", TEST_PHASOR2_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%phase_l = alloca i32"), "{}", ir);
        assert!(ir.contains("%phase_r = alloca i32"), "{}", ir);
        assert_eq!(ir.matches("= fptosi double").count(), 2, "{}", ir);
        assert_eq!(ir.matches("= add i32 %ph_phase").count(), 2, "{}", ir);
        assert_eq!(ir.matches("fadd float %ph_out").count(), 1, "{}", ir);
        // JIT: the sum equals the two independent hvcc ramps summed (f32 add).
        let out = jit_render(&m, 64);
        let a = hvcc_phasor_ref(440.0, 64);
        let b = hvcc_phasor_ref(330.0, 64);
        for i in 0..64 {
            let want = a[i] + b[i];
            assert_eq!(out[i].to_bits(), want.to_bits(), "L sample {}", i);
            assert_eq!(out[64 + i].to_bits(), want.to_bits(), "R sample {}", i);
        }
    }

    /// No-arg `phasor~` is hvcc's default frequency 0 → inc 0 → DC 0.0.
    #[test]
    fn phasor_no_arg_is_freq_zero() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ph0", &phasor_pd(""));
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("fmul double 0.000000e+00, %two32_over_sr"),
            "no-arg phasor~ must use freq 0:\n{}",
            ir
        );
        for v in jit_render(&m, 32) {
            assert_eq!(v.to_bits(), 0.0f32.to_bits());
        }
    }

    /// The EMITTED code is JIT-executed and matches hvcc's `__hv_phasor_k_f`
    /// formula BIT-EXACTLY, incl. a high frequency that wraps the uint32
    /// phase several times inside the block.
    #[test]
    fn phasor_jit_bit_exact_vs_hvcc_formula() {
        for freq in [440.0, 1.0, 220.0, 7919.0, 0.5] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "phj", &phasor_pd(&format!(" {}", freq)));
            let out = jit_render(&m, 64);
            let want = hvcc_phasor_ref(freq, 64);
            for i in 0..64 {
                assert_eq!(
                    out[i].to_bits(),
                    want[i].to_bits(),
                    "{} Hz L sample {}",
                    freq,
                    i
                );
                assert_eq!(
                    out[64 + i].to_bits(),
                    want[i].to_bits(),
                    "{} Hz R sample {}",
                    freq,
                    i
                );
            }
            // First sample is exactly 0 (phase zeroed, output before advance).
            assert_eq!(out[0].to_bits(), 0.0f32.to_bits());
        }
    }

    /// Out-of-scope phasor~ inputs are honest hard errors (C6): a SIGNAL into
    /// inlet 1 (phase reset) and a non-numeric frequency arg. Cycle 35: a signal
    /// into inlet 0 is now hvcc's signal-rate `__phasor~f` (`Signal::PhasorSig`),
    /// so that shape lowers.
    #[test]
    fn phasor_out_of_scope_is_error() {
        let ctx = Context::create();
        let sig_in0 = "#N canvas 0 0 300 200 10;\n\
                       #X obj 23 21 osc~ 2;\n\
                       #X obj 23 51 phasor~ 440;\n\
                       #X obj 23 81 dac~;\n\
                       #X connect 0 0 1 0;\n\
                       #X connect 1 0 2 0;\n\
                       #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(sig_in0).expect("parses");
        let m = build_module_from_graph(&ctx, "m", &patch).expect("__phasor~f lowers (cycle 35)");
        let ll = m.print_to_string().to_string();
        assert!(ll.contains("phs_f2sc") && ll.contains("phs_step"), "{}", ll);
        let reset_in1 = "#N canvas 0 0 300 200 10;\n\
                         #X obj 120 21 sig~ 0.25;\n\
                         #X obj 23 51 phasor~ 440;\n\
                         #X obj 23 81 dac~;\n\
                         #X connect 0 0 1 1;\n\
                         #X connect 1 0 2 0;\n\
                         #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(reset_in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("inlet 1 (phase reset)"), "{}", err);
        let patch = pdparse::parse_patch(&phasor_pd(" fast")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("not a number"), "{}", err);
    }

    /// C2: phasor~ IR carries ZERO fast-math flags and declares nothing new.
    #[test]
    fn phasor_has_no_fast_math() {
        let ctx = Context::create();
        for pd in [
            phasor_pd(" 440"),
            phasor_pd(""),
            TEST_PHASOR2_PD.to_string(),
        ] {
            let ir = build_from_text(&ctx, "c2ph", &pd)
                .print_to_string()
                .to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: `{}` in phasor~ IR:\n{}",
                    flag,
                    ir
                );
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
    }

    // ---------------- cycle 18: wrap~ composite x - floor(x) (D42) ----------------

    /// `sig~ <k> → wrap~<args> → dac~` (both inlets).
    fn sig_wrap_pd(k: &str, wrap_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 sig~ {};\n\
             #X obj 23 61 wrap~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            k, wrap_args
        )
    }

    /// The internal `Floor` lowers to a call to `llvm.floor.f32` (hvcc `floorf`),
    /// NOT an `fptosi`/`sitofp` round-trip; wrap~ = that floor + ONE `fsub` whose
    /// minuend is the SAME input value the floor consumed.
    #[test]
    fn wrap_emits_floor_intrinsic_and_fsub() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "w", &sig_wrap_pd("-1.25", ""));
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("declare float @llvm.floor.f32(float)"),
            "llvm.floor.f32 must be declared:\n{}",
            ir
        );
        assert!(
            ir.contains("%floor = call float @llvm.floor.f32(float -1.250000e+00)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%sub = fsub float -1.250000e+00, %floor"),
            "wrap~ must be x - floor(x):\n{}",
            ir
        );
        for bad in ["fptosi", "sitofp", "fptoui", "uitofp"] {
            assert!(
                !ir.contains(bad),
                "floor must not round-trip via `{}`:\n{}",
                bad,
                ir
            );
        }
        assert_eq!(
            ir.matches("call float @llvm.floor.f32").count(),
            1,
            "{}",
            ir
        );
        assert_eq!(ir.matches("= fsub float").count(), 1, "{}", ir);
        // hvcc's verbatim test-wrap.pd: floor(%mul) and %mul - %floor.
        let tw = build_from_text(&ctx, "tw", TEST_WRAP_PD)
            .print_to_string()
            .to_string();
        assert!(
            tw.contains("%floor = call float @llvm.floor.f32(float %mul)"),
            "{}",
            tw
        );
        assert!(tw.contains("%sub = fsub float %mul, %floor"), "{}", tw);
        // The only fptosi is phasor~'s init-time `inc`, not part of the floor.
        assert_eq!(tw.matches("fptosi").count(), 1, "{}", tw);
        assert!(!tw.contains("sitofp"), "{}", tw);
    }

    /// The wrap~ input is evaluated ONCE per sample: a phasor~ feeding
    /// `*~ → wrap~` advances its phase once (one `ph_next`, one `*~` fmul), and
    /// the JIT output equals hvcc's formula `y - floorf(y)`, `y = ramp*k`,
    /// BIT-EXACTLY — a double advance would desynchronise the ramp.
    #[test]
    fn wrap_evaluates_input_once_and_matches_hvcc_formula() {
        let ctx = Context::create();
        for (pd, freq, k) in [
            (TEST_WRAP_PD, 1.0_f64, 2.5_f32),
            (TEST_WRAP_NEG_PD, 300.0, -3.5),
        ] {
            let m = build_from_text(&ctx, "wj", pd);
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.matches("%ph_next = add").count(), 1, "{}", ir);
            assert_eq!(ir.matches("store i32 %ph_next").count(), 1, "{}", ir);
            assert_eq!(ir.matches("= fmul float %ph_out").count(), 1, "{}", ir);
            let out = jit_render(&m, 256);
            let ramp = hvcc_phasor_ref(freq, 256);
            for i in 0..256 {
                let y = ramp[i] * k;
                let want = y - y.floor();
                assert_eq!(
                    out[i].to_bits(),
                    want.to_bits(),
                    "{} Hz L sample {}",
                    freq,
                    i
                );
                assert_eq!(out[256 + i].to_bits(), want.to_bits(), "R sample {}", i);
            }
        }
        // osc~ feeding wrap~ directly: one oscillator advance per sample.
        let osc = build_from_text(&ctx, "wo", TEST_WRAP_OSC_PD)
            .print_to_string()
            .to_string();
        let plain = build_from_text(&ctx, "wo", &TEST_WRAP_OSC_PD.replace("wrap~", "*~ 1"))
            .print_to_string()
            .to_string();
        let advances = |s: &str| s.matches("store i32").count();
        assert_eq!(advances(&osc), advances(&plain), "{}", osc);
    }

    /// JIT bit-exact vs `x - x.floor()` on negative, integer-boundary, tiny and
    /// large inputs (where an fptosi round-trip would be wrong or overflow).
    #[test]
    fn wrap_jit_bit_exact_on_boundaries() {
        for k in [
            2.0_f32,
            -1.25,
            0.0,
            -0.0,
            -3.0,
            0.75,
            -0.5,
            0.999_999_9,
            -1.0e-8,
            1.0e-8,
            8_388_607.5,
            -8_388_607.5,
            3.0e9,
            -3.0e9,
        ] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "wb", &sig_wrap_pd(&format!("{:e}", k), ""));
            let out = jit_render(&m, 8);
            let want = k - k.floor();
            for (i, v) in out.iter().enumerate() {
                assert_eq!(
                    v.to_bits(),
                    want.to_bits(),
                    "sig~ {} -> wrap~ sample {} = {}",
                    k,
                    i,
                    v
                );
            }
        }
        // The task's named DC cases: 2 -> 0, -1.25 -> 0.75.
        let ctx = Context::create();
        assert_eq!(
            jit_render(&build_from_text(&ctx, "w2", &sig_wrap_pd("2", "")), 4)[0],
            0.0
        );
        let ctx = Context::create();
        assert_eq!(
            jit_render(&build_from_text(&ctx, "w3", &sig_wrap_pd("-1.25", "")), 4)[0],
            0.75
        );
    }

    /// Out-of-scope wrap~ input is an honest hard error (C6): hvcc's wrap~.pd
    /// has a single `inlet~`, so any edge into inlet >= 1 is refused. Creation
    /// args, by contrast, are IGNORED exactly as hvcc ignores them (measured in
    /// the cycle-18 evidence): `wrap~ 5` emits the same IR as `wrap~`.
    #[test]
    fn wrap_out_of_scope_is_error_and_args_ignored() {
        let ctx = Context::create();
        let in1 = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 wrap~;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 0.1;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("wrap~") && err.contains("inlet 1"), "{}", err);
        // No input at all is an error too (no silent zero).
        let none = "#N canvas 0 0 300 200 10;\n\
                    #X obj 23 51 wrap~;\n\
                    #X obj 23 81 dac~;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";
        let patch = pdparse::parse_patch(none).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_err());
        // Args ignored (hvcc parity): identical IR.
        let plain = build_from_text(&ctx, "a", &sig_wrap_pd("-1.25", ""))
            .print_to_string()
            .to_string();
        for args in [" 5", " 3 7", " foo"] {
            let with = build_from_text(&ctx, "a", &sig_wrap_pd("-1.25", args))
                .print_to_string()
                .to_string();
            assert_eq!(plain, with, "wrap~{} must lower like wrap~", args);
        }
    }

    /// C2 + minimal surface: wrap~ IR carries ZERO fast-math flags and declares
    /// nothing beyond llvm.fma (always declared by the pass) and llvm.floor.
    #[test]
    fn wrap_has_no_fast_math() {
        let ctx = Context::create();
        let sig = sig_wrap_pd("-1.25", "");
        for pd in [
            TEST_WRAP_PD,
            TEST_WRAP_NEG_PD,
            TEST_WRAP_OSC_PD,
            sig.as_str(),
        ] {
            let m = build_from_text(&ctx, "c2w", pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: `{}` in wrap~ IR:\n{}",
                    flag,
                    ir
                );
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.floor.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
        // test-osc.pd declares NO floor (lazy declaration keeps it byte-identical).
        let osc = build_from_text(&ctx, "m", TEST_OSC_PD)
            .print_to_string()
            .to_string();
        assert!(!osc.contains("llvm.floor"), "{}", osc);
    }

    // ---------------- cycle 19: lop~ <f> over an internal stateful RPole (D43) ----------------

    /// `osc~ 440 → lop~<args> → dac~` (both inlets).
    fn osc_lop_pd(lop_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 osc~ 440;\n\
             #X obj 23 51 lop~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            lop_args
        )
    }

    /// JIT-render `nblk` blocks of `bs` frames at sr=48000 (block-major [L][R]).
    fn jit_render_blocks(m: &Module, bs: usize, nblk: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * bs * nblk];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, nblk as i32) };
        out
    }

    /// hvcc's lop~ control chain in f32, in hvcc's order (evidence §1):
    /// `w = 6.28319f / (float)sr; k = fmaxf(fminf(fc * w, 1), 0); b = k - 1`.
    #[allow(clippy::approx_constant, clippy::manual_clamp)]
    fn hvcc_lop_kb(fc: f32, sr: f64) -> (f32, f32) {
        let srf = sr as f32;
        let w = if srf != 0.0 { 6.28319f32 / srf } else { 0.0 };
        // fminf THEN fmaxf, hvcc's clip order (not `clamp`, which panics/differs on NaN).
        let k = (fc * w).min(1.0f32).max(0.0f32);
        (k, k - 1.0f32)
    }

    /// hvcc `__hv_rpole_f` (HV_SIMD_NONE) after `*~ k`: `y = x*k - b*ym; ym = y`.
    fn hvcc_lop_ref(fc: f32, input: &[f32]) -> Vec<f32> {
        let (k, b) = hvcc_lop_kb(fc, 48000.0);
        let mut ym = 0.0f32;
        input
            .iter()
            .map(|&x| {
                let g = x * k;
                let y = g - b * ym;
                ym = y;
                y
            })
            .collect()
    }

    /// Split a block-major stereo render into (L, R) sample streams.
    fn split_lr(out: &[f32], bs: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for blk in out.chunks(2 * bs) {
            l.extend_from_slice(&blk[..bs]);
            r.extend_from_slice(&blk[bs..]);
        }
        (l, r)
    }

    /// CYCLE 19 CAPABILITY: lop~ lowers to exactly ONE state load + ONE state
    /// store per sample, `fmul` (x*k), `fmul` (b*ym), `fsub` — no fma on the
    /// rpole path — with k/b computed ONCE in the entry block from the runtime sr.
    #[test]
    fn lop_emits_one_state_load_store_fmul_fsub() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lop", TEST_LOP_STEP_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%lop0_ym = alloca float"), "{}", ir);
        assert!(
            ir.contains("store float 0.000000e+00, ptr %lop0_ym"),
            "{}",
            ir
        );
        assert_eq!(
            ir.matches("= load float, ptr %lop0_ym").count(),
            1,
            "{}",
            ir
        );
        // exactly two stores to the slot: the zero-init and the per-sample one
        assert_eq!(
            ir.lines()
                .filter(|l| l.contains("store float") && l.contains("%lop0_ym"))
                .count(),
            2,
            "{}",
            ir
        );
        assert!(ir.contains("%lop_g = fmul float"), "{}", ir);
        assert!(
            ir.contains("%lop_fb = fmul float %lop0_b, %lop_ym"),
            "{}",
            ir
        );
        assert!(ir.contains("%lop_y = fsub float %lop_g, %lop_fb"), "{}", ir);
        assert!(ir.contains("store float %lop_y, ptr %lop0_ym"), "{}", ir);
        // k from the runtime sample rate (fptrunc of the `double sr` param).
        assert!(
            ir.contains("%lop_srf = fptrunc double %1 to float"),
            "{}",
            ir
        );
        assert!(ir.contains("%lop_wdiv = fdiv float"), "{}", ir);
        assert!(
            ir.contains("call float @llvm.minnum.f32(float %lop0_kx, float 1.000000e+00)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("call float @llvm.maxnum.f32(float %lop0_kmin, float 0.000000e+00)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%lop0_b = fsub float %lop0_k, 1.000000e+00"),
            "{}",
            ir
        );
        // sig~ input: no osc~, so no fma call at all in this module.
        assert!(!ir.contains("call float @llvm.fma.f32"), "{}", ir);
    }

    /// The f32 constant pdlang emits for hvcc's `6.28319f` has the same bits.
    #[test]
    #[allow(clippy::approx_constant)]
    fn lop_two_pi_constant_matches_hvcc_float_literal() {
        let ctx = Context::create();
        let c = ctx.f32_type().const_float(HV_LOP_TWO_PI);
        let (v, _) = c.get_constant().expect("const");
        assert_eq!((v as f32).to_bits(), 6.28319f32.to_bits());
    }

    /// lop~ JIT output is BIT-EXACT vs a Rust f32 reference of hvcc's recurrence
    /// (k in hvcc's f32 order) on a STEP, over 3 blocks (state persists across
    /// blocks; k in effect from sample 0), and matches the closed form.
    #[test]
    fn lop_step_jit_bit_exact_vs_hvcc_recurrence() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lops", TEST_LOP_STEP_PD);
        let bs = 64;
        let out = jit_render_blocks(&m, bs, 3);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_lop_ref(100.0, &vec![1.0f32; 3 * bs]);
        for i in 0..3 * bs {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
        let (k, _) = hvcc_lop_kb(100.0, 48000.0);
        assert_eq!(l[0], k, "first sample = k (y0 = k*1 - b*0)");
        for (n, y) in l.iter().take(8).enumerate() {
            let cf = 1.0 - (1.0 - k as f64).powi(n as i32 + 1);
            assert!((*y as f64 - cf).abs() < 1e-6, "n={} {} vs {}", n, y, cf);
        }
    }

    /// Sine input: the lop~ (L) of a fanned osc~ is bit-exact vs hvcc's
    /// recurrence applied to the raw osc~ (R) — which also proves the osc~
    /// advances ONCE per sample (memoised input).
    #[test]
    fn lop_sine_jit_bit_exact_and_input_memoised() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lopf", TEST_LOP_FAN_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(
            ir.matches("= add i32 %phase").count(),
            1,
            "one osc advance: {}",
            ir
        );
        let bs = 128;
        let out = jit_render_blocks(&m, bs, 4);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_lop_ref(300.0, &r);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
        assert!(
            l.iter().zip(&r).any(|(a, b)| a != b),
            "lop~ must change the signal"
        );
    }

    /// Two lop~ in series get TWO distinct state slots and render bit-exact
    /// vs two cascaded hvcc recurrences.
    #[test]
    fn two_lops_get_two_slots() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lop2", TEST_LOP_SERIES_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%lop0_ym = alloca float"), "{}", ir);
        assert!(ir.contains("%lop1_ym = alloca float"), "{}", ir);
        assert_eq!(
            ir.matches("= load float, ptr %lop0_ym").count(),
            1,
            "{}",
            ir
        );
        assert_eq!(
            ir.matches("= load float, ptr %lop1_ym").count(),
            1,
            "{}",
            ir
        );
        // Raw osc~ 1000 (via a fan-out patch: lop~ on L, raw on R).
        let one = build_from_text(
            &ctx,
            "lop1",
            "#N canvas 0 0 300 200 10;\n#X obj 23 21 osc~ 1000;\n#X obj 23 51 lop~ 500;\n\
             #X obj 23 81 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n",
        );
        let bs = 64;
        let (l1, raw) = split_lr(&jit_render_blocks(&one, bs, 2), bs);
        let first = hvcc_lop_ref(500.0, &raw);
        for i in 0..l1.len() {
            assert_eq!(l1[i].to_bits(), first[i].to_bits(), "stage-1 sample {}", i);
        }
        let want = hvcc_lop_ref(500.0, &first);
        let (l2, r2) = split_lr(&jit_render_blocks(&m, bs, 2), bs);
        for i in 0..l2.len() {
            assert_eq!(l2[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r2[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
    }

    /// No-arg lop~ = hvcc default fc 22050 → k clips to 1, b = 0 → passthrough
    /// (bit-identical to the raw osc~).
    #[test]
    fn lop_no_arg_is_passthrough() {
        let (k, b) = hvcc_lop_kb(22050.0, 48000.0);
        assert_eq!((k, b), (1.0, 0.0));
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lopn", &osc_lop_pd(""));
        // Capture IR BEFORE the JIT (the execution engine stamps a datalayout +
        // stackprotector decl into the module it runs).
        let m_ir = m.print_to_string().to_string();
        let raw = build_from_text(
            &ctx,
            "raw",
            "#N canvas 0 0 300 200 10;\n#X obj 23 21 osc~ 440;\n#X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
        );
        let bs = 64;
        let a = jit_render_blocks(&m, bs, 2);
        let b2 = jit_render_blocks(&raw, bs, 2);
        for i in 0..a.len() {
            assert_eq!(a[i].to_bits(), b2[i].to_bits(), "sample {}", i);
        }
        // An explicit default arg lowers identically.
        let d = build_from_text(&ctx, "lopn", &osc_lop_pd(" 22050"))
            .print_to_string()
            .to_string();
        assert_eq!(m_ir, d);
    }

    /// Out of scope → honest hard errors: an edge into lop~ inlet 1 (runtime
    /// cutoff), a non-numeric arg, no input at all; `rpole~` is not user-facing.
    #[test]
    fn lop_out_of_scope_is_error() {
        let ctx = Context::create();
        let in1 = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 lop~ 440;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 1000;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("lop~") && err.contains("inlet 1"), "{}", err);
        let patch = pdparse::parse_patch(&osc_lop_pd(" foo")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("lop~") && err.contains("not a number"),
            "{}",
            err
        );
        let none = "#N canvas 0 0 300 200 10;\n\
                    #X obj 23 51 lop~ 440;\n\
                    #X obj 23 81 dac~;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";
        let patch = pdparse::parse_patch(none).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_err());
        // rpole~ is a user object since cycle 28 and cpole~ since cycle 31 (its
        // creation args ignored); vcf~ since cycle 69, but not with its centre-frequency
        // inlet 1 unconnected (an unverified hvcc reduction, refused by name).
        let rp = osc_lop_pd(" 440").replace("lop~ 440", "cpole~ 0.5");
        let patch = pdparse::parse_patch(&rp).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_ok());
        let vcf = osc_lop_pd(" 440").replace("lop~ 440", "vcf~ 0.5");
        let patch = pdparse::parse_patch(&vcf).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("vcf~") && err.contains("inlet 1 is unconnected"),
            "{}",
            err
        );
    }

    /// Cycle 69 (w1-fm5): `vcf~` (libs/pd/vcf~.pd, quotes fm5-cycle69 [V1]): both outlets of a connected vcf~ lower;
    /// its IR calls the libm `cosf` (hvcc's @hv_obj __cos~f) and carries no fma and no fast-math; a non-numeric q, an
    /// unconnected signal inlet, a q message outside the run-time queue, and an edge into inlet 3 are refused by name.
    #[test]
    fn vcf_lowers_both_outlets_and_refuses_unverified_shapes() {
        let ctx = Context::create();
        let pd = |vcf: &str, extra: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n#X obj 23 21 phasor~ 440;\n#X obj 120 21 sig~ 1000;\n#X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
                 #X connect 2 1 3 1;\n{}",
                vcf, extra
            )
        };
        for v in ["vcf~", "vcf~ 3", "vcf~ 0.00001", "vcf~ 600 23"] {
            let patch = pdparse::parse_patch(&pd(v, "")).expect("parses");
            let m = build_module_from_graph(&ctx, "m", &patch)
                .unwrap_or_else(|e| panic!("{}: {}", v, e));
            let ir = m.print_to_string().to_string();
            assert!(ir.contains("@cosf("), "{}: libm cosf", v);
            assert!(
                !ir.contains("call float @llvm.fma"),
                "{}: no fma call inside vcf~ ([V12]; the module may still declare it)",
                v
            );
            assert!(
                !ir.contains(" fast ") && !ir.contains(" contract "),
                "{}: no fast-math",
                v
            );
        }
        let patch = pdparse::parse_patch(&pd("vcf~ foo", "")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("vcf~") && err.contains("not a number"),
            "{}",
            err
        );
        let unf = pd("vcf~ 2", "").replace("#X connect 0 0 2 0;\n", "");
        let patch = pdparse::parse_patch(&unf).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("inlet 0 is unconnected"), "{}", err);
        let in3 = pd("vcf~ 2", "#X connect 1 0 2 3;\n");
        let patch = pdparse::parse_patch(&in3).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("vcf~") && err.contains("inlet 3"), "{}", err);
    }

    /// Cycle 69 (w1-fm5): hvcc's vd~.pd / delread4~.pd read only `$1` (quotes [VD1] [VD2]): an arg after the table
    /// name is ignored; the name's own checks are unchanged.
    #[test]
    fn vd_name_ignores_args_after_the_name() {
        let one = |body: &str| {
            let p = pdparse::parse_patch(&format!(
                "#N canvas 0 0 300 200 10;\n#X obj 0 0 {};\n",
                body
            ))
            .expect("parses");
            vd_name(&p.nodes[0])
        };
        assert_eq!(one("vd~ dl 100").unwrap(), "dl");
        assert_eq!(one("delread4~ dl 5 7").unwrap(), "dl");
        assert_eq!(one("vd~ dl").unwrap(), "dl");
        assert!(one("vd~ 5 dl").unwrap_err().contains("numeric table name"));
        assert!(one("vd~").unwrap_err().contains("no table name"));
    }

    /// C2 + minimal surface: lop~ IR carries ZERO fast-math flags and declares
    /// nothing beyond llvm.fma/fabs (osc~) and llvm.minnum/maxnum (k clip); a
    /// lop~-free module (test-osc.pd) gets no lop code and no minnum/maxnum.
    #[test]
    fn lop_has_no_fast_math() {
        let ctx = Context::create();
        let noarg = osc_lop_pd("");
        for pd in [
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_LOP_SERIES_PD,
            TEST_LOP_FAN_PD,
            noarg.as_str(),
        ] {
            let m = build_from_text(&ctx, "c2l", pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: `{}` in lop~ IR:\n{}",
                    flag,
                    ir
                );
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.minnum.f32")
                        || decl.contains("@llvm.maxnum.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
        let osc = build_from_text(&ctx, "m", TEST_OSC_PD)
            .print_to_string()
            .to_string();
        assert!(
            !osc.contains("lop") && !osc.contains("minnum") && !osc.contains("maxnum"),
            "{}",
            osc
        );
    }

    // ---- cycle 20 (D44): hip~ <f> = RZero(RPole(x, b = -c)) * g --------------

    /// `osc~ 440 → hip~<args> → dac~` (both inlets).
    fn osc_hip_pd(hip_args: &str) -> String {
        osc_lop_pd(hip_args).replace("lop~", "hip~")
    }

    /// hvcc's hip~ control chain in f32, in hvcc's order (evidence §1):
    /// `w = (sr != 0) ? (fmaxf(fc,1) * 6.28319f) / sr : 0; c = fmaxf(fminf(1 - w, 1), 0);
    /// g = (c + 1) * 0.5; b = c * -1`. Returns `(c, g, b)`.
    // `c * -1.0` is hvcc's literal `* -1` (kept verbatim for provenance).
    #[allow(clippy::approx_constant, clippy::manual_clamp, clippy::neg_multiply)]
    fn hvcc_hip_cgb(fc: f32, sr: f64) -> (f32, f32, f32) {
        let srf = sr as f32;
        let wx = fc.max(1.0f32) * 6.28319f32;
        let w = if srf != 0.0 { wx / srf } else { 0.0 };
        // fminf THEN fmaxf, hvcc's clip order.
        let c = (1.0f32 - w).min(1.0f32).max(0.0f32);
        (c, (c + 1.0f32) * 0.5f32, c * -1.0f32)
    }

    /// hvcc's hip~ signal path (HV_SIMD_NONE): `__hv_rpole_f` (`y = x - b*ym; ym = y`),
    /// `__hv_del1_f` (`d = x1; x1 = y`), `z = y - d*1`, `out = z * g`.
    fn hvcc_hip_ref(fc: f32, input: &[f32]) -> Vec<f32> {
        let (_, g, b) = hvcc_hip_cgb(fc, 48000.0);
        let (mut ym, mut x1) = (0.0f32, 0.0f32);
        input
            .iter()
            .map(|&x| {
                let y = x - b * ym;
                ym = y;
                let d = x1;
                x1 = y;
                let z = y - d * 1.0f32;
                z * g
            })
            .collect()
    }

    /// CYCLE 20 CAPABILITY: hip~ lowers to the RPole (raw x, no pre-multiply)
    /// and the internal Del1 — exactly ONE load + ONE store per sample of EACH
    /// slot — then `fsub` (rzero) and `fmul` by g; coefficients computed ONCE in
    /// the entry block from the runtime sr in hvcc's f32 order; no fma.
    #[test]
    fn hip_emits_one_del1_and_rpole_load_store_per_sample() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hip", TEST_HIP_STEP_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        for slot in ["%hip0_ym", "%hip0_x1"] {
            assert!(ir.contains(&format!("{} = alloca float", slot)), "{}", ir);
            assert!(
                ir.contains(&format!("store float 0.000000e+00, ptr {}", slot)),
                "zero-init {}: {}",
                slot,
                ir
            );
            assert_eq!(
                ir.matches(&format!("= load float, ptr {}", slot)).count(),
                1,
                "one load of {}: {}",
                slot,
                ir
            );
            assert_eq!(
                ir.lines()
                    .filter(|l| l.contains("store float") && l.contains(slot))
                    .count(),
                2,
                "zero-init + one per-sample store of {}: {}",
                slot,
                ir
            );
        }
        // RPole on the RAW input: no `x * k` pre-multiply for hip~.
        assert!(!ir.contains("%hip_g = "), "{}", ir);
        assert!(
            !ir.contains("lop"),
            "no lop~ code in a hip~-only module: {}",
            ir
        );
        assert!(
            ir.contains("%hip_fb = fmul float %hip0_b, %hip_ym"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip_y = fsub float 1.000000e+00, %hip_fb"),
            "{}",
            ir
        );
        assert!(ir.contains("store float %hip_y, ptr %hip0_ym"), "{}", ir);
        // Del1: read previous, store current, z = y - d.
        assert!(ir.contains("%hip_d1 = load float, ptr %hip0_x1"), "{}", ir);
        assert!(ir.contains("store float %hip_y, ptr %hip0_x1"), "{}", ir);
        assert!(ir.contains("%hip_z = fsub float %hip_y, %hip_d1"), "{}", ir);
        assert!(
            ir.contains("%hip_out = fmul float %hip_z, %hip0_g"),
            "{}",
            ir
        );
        // init chain, hvcc order
        assert!(
            ir.contains("%hip_srf = fptrunc double %1 to float"),
            "{}",
            ir
        );
        assert!(
            ir.contains(
                "%hip0_fce = call float @llvm.maxnum.f32(float 1.000000e+02, float 1.000000e+00)"
            ),
            "{}",
            ir
        );
        // 6.28319f; LLVM >= 21 prints float constants as the shortest decimal
        // that round-trips in float semantics (LLVM 11: 0x401921FC80000000).
        assert!(
            ir.contains("%hip0_wx = fmul float %hip0_fce, 6.283190e+00"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_wdiv = fdiv float %hip0_wx, %hip_srf"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_c0 = fsub float 1.000000e+00, %hip0_w"),
            "{}",
            ir
        );
        assert!(
            ir.contains(
                "%hip0_cmin = call float @llvm.minnum.f32(float %hip0_c0, float 1.000000e+00)"
            ),
            "{}",
            ir
        );
        assert!(
            ir.contains(
                "%hip0_c = call float @llvm.maxnum.f32(float %hip0_cmin, float 0.000000e+00)"
            ),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_c1 = fadd float %hip0_c, 1.000000e+00"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_g = fmul float %hip0_c1, 5.000000e-01"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_b = fmul float %hip0_c, -1.000000e+00"),
            "{}",
            ir
        );
        assert!(!ir.contains("call float @llvm.fma.f32"), "{}", ir);
    }

    /// hip~ JIT output is BIT-EXACT vs a Rust f32 reference of hvcc's recurrence
    /// on a DC STEP over 3 blocks (both states persist across blocks; both inits
    /// zero; coefficients in effect from sample 0) and matches the closed form
    /// `out[n] = g * c^n`.
    #[test]
    fn hip_step_jit_bit_exact_vs_hvcc_recurrence() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hips", TEST_HIP_STEP_PD);
        let bs = 64;
        let out = jit_render_blocks(&m, bs, 3);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_hip_ref(100.0, &vec![1.0f32; 3 * bs]);
        for i in 0..3 * bs {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
        let (c, g, _) = hvcc_hip_cgb(100.0, 48000.0);
        assert_eq!(l[0], g, "first sample = g (y0 = 1, del1 = 0)");
        for (n, y) in l.iter().take(8).enumerate() {
            let cf = g as f64 * (c as f64).powi(n as i32);
            assert!((*y as f64 - cf).abs() < 1e-6, "n={} {} vs {}", n, y, cf);
        }
    }

    /// Sine input: hip~ (L) of a fanned osc~ is bit-exact vs hvcc's recurrence
    /// applied to the raw osc~ (R) — also proves the osc~ advances ONCE.
    #[test]
    fn hip_sine_jit_bit_exact_and_input_memoised() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hipf", TEST_HIP_FAN_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("= add i32 %phase").count(), 1, "{}", ir);
        let bs = 128;
        let out = jit_render_blocks(&m, bs, 4);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_hip_ref(300.0, &r);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
        assert!(
            l.iter().zip(&r).any(|(a, b)| a != b),
            "hip~ must change the signal"
        );
    }

    /// Two hip~ in series get TWO distinct slot pairs and render bit-exact vs
    /// two cascaded hvcc recurrences (fed by pdlang's own osc~ 1000).
    #[test]
    fn two_hips_get_two_slots() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hip2", TEST_HIP_SERIES_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        for slot in ["%hip0_ym", "%hip0_x1", "%hip1_ym", "%hip1_x1"] {
            assert!(ir.contains(&format!("{} = alloca float", slot)), "{}", ir);
            assert_eq!(
                ir.matches(&format!("= load float, ptr {}", slot)).count(),
                1,
                "{}: {}",
                slot,
                ir
            );
        }
        // Reference input = pdlang's own osc~ 1000 (R of the fan patch = raw osc~).
        let fan = TEST_HIP_FAN_PD.replace("osc~ 300", "osc~ 1000");
        let bs = 64;
        let (_, x) = split_lr(
            &jit_render_blocks(&build_from_text(&ctx, "x", &fan), bs, 3),
            bs,
        );
        let want = hvcc_hip_ref(500.0, &hvcc_hip_ref(500.0, &x));
        let (l, _) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
    }

    /// No arg = hvcc's `@hv_arg $1 fc float 0` → `max 1` → fc_eff 1 Hz: NOT a
    /// passthrough. Output is bit-identical to `hip~ 1` and differs from raw osc~.
    #[test]
    fn hip_no_arg_is_fc_one_not_passthrough() {
        let ctx = Context::create();
        let bs = 64;
        let noarg = build_from_text(&ctx, "h0", &osc_hip_pd(""));
        let one = build_from_text(&ctx, "h1", &osc_hip_pd(" 1"));
        let a = jit_render_blocks(&noarg, bs, 3);
        let b = jit_render_blocks(&one, bs, 3);
        assert!(a.iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits()));
        let ir = noarg.print_to_string().to_string();
        assert!(
            ir.contains("call float @llvm.maxnum.f32(float 0.000000e+00, float 1.000000e+00)"),
            "fc default 0, then max 1: {}",
            ir
        );
        let (c, g, _) = hvcc_hip_cgb(0.0, 48000.0);
        assert!(c < 1.0 && g < 1.0, "fc_eff = 1 Hz: c={} g={}", c, g);
        // vs hvcc's recurrence at fc 0 (-> 1 Hz) over pdlang's own raw osc~ 440.
        let fan = TEST_HIP_FAN_PD
            .replace("osc~ 300", "osc~ 440")
            .replace("hip~ 300", "hip~");
        let (l, r) = split_lr(
            &jit_render_blocks(&build_from_text(&ctx, "f", &fan), bs, 3),
            bs,
        );
        let want = hvcc_hip_ref(0.0, &r);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
        assert!(l.iter().zip(&r).any(|(p, q)| p != q), "not a passthrough");
    }

    /// Out of scope → honest hard errors: an edge into hip~ inlet 1 (runtime
    /// cutoff), a non-numeric arg, no input; `rzero~` is not user-facing.
    #[test]
    fn hip_out_of_scope_is_error() {
        let ctx = Context::create();
        let in1 = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 hip~ 440;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 1000;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("hip~") && err.contains("inlet 1"), "{}", err);
        let patch = pdparse::parse_patch(&osc_hip_pd(" foo")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("hip~") && err.contains("not a number"),
            "{}",
            err
        );
        let none = "#N canvas 0 0 300 200 10;\n\
                    #X obj 23 51 hip~ 440;\n\
                    #X obj 23 81 dac~;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";
        let patch = pdparse::parse_patch(none).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_err());
        // rzero~ is a user object since cycle 28; czero~ since cycle 31, but only
        // with all four signal inlets connected (this shape is a hard error).
        let rz = osc_hip_pd(" 440").replace("hip~ 440", "czero~ 1");
        let patch = pdparse::parse_patch(&rz).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("czero~") && err.contains("unconnected"),
            "{}",
            err
        );
    }

    /// lop~ + hip~ in one module (band-pass by composition): bit-exact vs the
    /// composed hvcc references; the lop~ keeps its cycle-19 prefix/names and the
    /// slots are distinct (lop0, hip1).
    #[test]
    fn lop_into_hip_bandpass_bit_exact() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "bp", TEST_HIP_BANDPASS_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("%lop_srf = fptrunc double %1 to float"),
            "{}",
            ir
        );
        assert!(!ir.contains("%hip_srf"), "shared sr_f with lop~: {}", ir);
        assert!(ir.contains("%lop0_ym = alloca float"), "{}", ir);
        assert!(ir.contains("%hip1_ym = alloca float"), "{}", ir);
        assert!(ir.contains("%hip1_x1 = alloca float"), "{}", ir);
        // drive the references from pdlang's own osc~ 700 (fan patch R = raw osc).
        let fan = TEST_HIP_FAN_PD.replace("osc~ 300", "osc~ 700");
        let bs = 64;
        let (_, x) = split_lr(
            &jit_render_blocks(&build_from_text(&ctx, "x", &fan), bs, 3),
            bs,
        );
        let want = hvcc_hip_ref(300.0, &hvcc_lop_ref(2000.0, &x));
        let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
    }

    /// C2 + minimal surface for hip~: ZERO fast-math flags; declarations only
    /// llvm.fma/fabs (osc~) + llvm.minnum/maxnum; lop~-only modules carry no hip~
    /// code (their IR is byte-identical to master — evidence §6) and test-osc.pd
    /// carries neither.
    #[test]
    fn hip_has_no_fast_math() {
        let ctx = Context::create();
        let noarg = osc_hip_pd("");
        for pd in [
            TEST_HIP_STEP_PD,
            TEST_HIP_OSC_PD,
            TEST_HIP_SERIES_PD,
            TEST_HIP_FAN_PD,
            TEST_HIP_BANDPASS_PD,
            noarg.as_str(),
        ] {
            let m = build_from_text(&ctx, "c2h", pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2 violation: `{}`:\n{}", flag, ir);
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.minnum.f32")
                        || decl.contains("@llvm.maxnum.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
        for pd in [
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_LOP_SERIES_PD,
            TEST_LOP_FAN_PD,
            TEST_OSC_PD,
        ] {
            let ir = build_from_text(&ctx, "l", pd).print_to_string().to_string();
            assert!(!ir.contains("hip") && !ir.contains("_x1"), "{}", ir);
        }
    }

    // ---------------------------------------------------------------- noise~ ---
    // Cycle 21 (D45): hvcc's `noise~` composite with an explicit per-build seed.

    /// Seed -> folded init, produced by compiling hvcc's chain VERBATIM in C
    /// (HvControlRandom.c arithmetic, `* 8388610.0f`, `floorf`, `(int)`) with
    /// gcc -O2 (cycle-21 evidence section 2, `hv_init_ref.c`). Independent of the
    /// Rust implementation under test.
    const HVCC_C_INIT_TABLE: [(i64, i32); 10] = [
        (-1570393612, 6762049),
        (0, 545840),
        (1, 545840),
        (-1, 2183361),
        (2147483647, 5013065),
        (-2147483647, 6104746),
        (2029437491, 4314938),
        (1479280588, 8083215),
        (-756632512, 594376),
        (42, 6148080),
    ];

    /// A second, straight-line Rust transcription of hvcc's chain (reference).
    fn hvcc_noise_init_ref(seed: i64) -> i32 {
        let s = seed as i32;
        let st0: u32 = if s != 0 { s as u32 } else { 1 };
        let st1 = ((st0 as u64 * 279470273u64) % 4294967291u64) as u32;
        let f = ((st1 >> 9) as f32) * 0.000_000_119_209_29f32;
        (f * 8388610.0f32).floor() as i32
    }

    /// hvcc noise~ per-sample recurrence (HV_SIMD_NONE): `x *= 16807` (wrapping
    /// int), output `(float)x * 4.65661e-10f`, post-multiply state.
    fn hvcc_noise_ref(seed: i64, n: usize) -> Vec<f32> {
        let mut x = hvcc_noise_init_ref(seed);
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(16807);
                (x as f32) * 4.65661e-10f32
            })
            .collect()
    }

    fn noise_module<'c>(ctx: &'c Context, pd: &str, seeds: &[i64]) -> Module<'c> {
        let patch = pdparse::parse_patch(pd).expect("parses");
        build_module_from_graph_seeded(ctx, "noise", &patch, Some(seeds)).expect("lowers")
    }

    /// The folded loadbang seed constant equals hvcc's C arithmetic for every
    /// tabulated seed, incl. seed 0 (-> state 1, same as seed 1), a negative seed
    /// and both int32 extremes; and equals the Rust reference transcription.
    #[test]
    fn noise_init_matches_hvcc_c_reference() {
        for (seed, want) in HVCC_C_INIT_TABLE {
            assert_eq!(hv_noise_init_state(seed), want, "seed {}", seed);
            assert_eq!(hvcc_noise_init_ref(seed), want, "ref seed {}", seed);
        }
        assert_eq!(hv_noise_init_state(0), hv_noise_init_state(1));
        // a 64-bit seed wraps like C's int conversion (2^31 -> INT_MIN)
        assert_eq!(
            hv_noise_init_state(2147483648),
            hv_noise_init_state(-2147483648)
        );
    }

    /// The emitted noise~ is exactly: one i32 slot (alloca + init store of the
    /// folded constant), ONE load and ONE store per sample, a WRAPPING `mul`
    /// (no nsw/nuw), `sitofp`, and an `fmul` by 4.65661e-10f.
    #[test]
    fn noise_emits_one_i32_slot_wrapping_mul_sitofp_fmul() {
        let ctx = Context::create();
        let ir = noise_module(&ctx, TEST_NOISE_PD, &[-1570393612])
            .print_to_string()
            .to_string();
        assert!(ir.contains("%noise0_x = alloca i32"), "{}", ir);
        assert!(ir.contains("store i32 6762049, ptr %noise0_x"), "{}", ir);
        assert_eq!(ir.matches("load i32, ptr %noise0_x").count(), 1, "{}", ir);
        assert_eq!(ir.matches("ptr %noise0_x, align").count(), 3, "{}", ir); // init st, ld, st
        assert!(ir.contains("%noise_s2 = mul i32 %noise_s, 16807"), "{}", ir);
        assert!(!ir.contains("mul nsw") && !ir.contains("mul nuw"), "{}", ir);
        assert!(
            ir.contains("%noise_f = sitofp i32 %noise_s2 to float"),
            "{}",
            ir
        );
        // LLVM >= 21 prints a float constant as the shortest decimal that
        // round-trips in FLOAT semantics (LLVM 11 printed the f64 hex form), so
        // parse the printed operand back and compare the f32 bits exactly.
        let line = ir
            .lines()
            .find(|l| l.contains("%noise_out = fmul float %noise_f, "))
            .unwrap_or_else(|| panic!("no noise_out fmul: {}", ir));
        let k: f32 = line.rsplit(", ").next().unwrap().trim().parse().unwrap();
        assert_eq!(k.to_bits(), 4.65661e-10f32.to_bits(), "{}", line);
        assert!(!ir.contains("noise1_x"), "one slot only: {}", ir);
    }

    /// JIT output is BIT-EXACT vs the Rust i32/f32 reference of hvcc's recurrence
    /// across 3 blocks (state persists across blocks), on L and R (fan-out: one
    /// state update per sample), for several seeds incl. 0 and a negative one.
    #[test]
    fn noise_jit_bit_exact_vs_hvcc_recurrence() {
        let ctx = Context::create();
        for seed in [-1570393612i64, 0, 2029437491, -1] {
            let m = noise_module(&ctx, TEST_NOISE_PD, &[seed]);
            let out = jit_render_blocks(&m, 64, 3);
            let (l, r) = split_lr(&out, 64);
            let want = hvcc_noise_ref(seed, 3 * 64);
            assert_eq!(
                l.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "L seed {}",
                seed
            );
            assert_eq!(l, r, "R must equal L (one noise~, fanned) seed {}", seed);
            assert!(l.iter().any(|v| *v != 0.0) && l.iter().all(|v| v.abs() <= 1.0));
        }
    }

    /// Two noise~ get two distinct slots, and seeds are bound in FILE order even
    /// when the graph walk meets them in the other order.
    #[test]
    fn two_noises_get_two_slots_seeded_in_file_order() {
        let ctx = Context::create();
        let (s_first, s_second) = (527858760i64, 1038467211i64);
        let m = noise_module(&ctx, TEST_NOISE2_ASYM_PD, &[s_first, s_second]);
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%noise0_x = alloca i32") && ir.contains("%noise1_x = alloca i32"));
        assert_eq!(ir.matches("load i32, ptr %noise0_x").count(), 1);
        assert_eq!(ir.matches("load i32, ptr %noise1_x").count(), 1);
        let out = jit_render_blocks(&m, 32, 2);
        let (l, r) = split_lr(&out, 32);
        // L = file-second noise~ (node 3); R = file-first noise~ (node 1) * 0.25
        assert_eq!(l, hvcc_noise_ref(s_second, 64));
        let r_want: Vec<f32> = hvcc_noise_ref(s_first, 64)
            .iter()
            .map(|v| v * 0.25f32)
            .collect();
        assert_eq!(r, r_want);
        // swapping the seeds changes the render (the binding is live)
        let m2 = noise_module(&ctx, TEST_NOISE2_ASYM_PD, &[s_second, s_first]);
        assert_ne!(jit_render_blocks(&m2, 32, 2), out);
    }

    /// Missing seed / wrong seed count are honest hard errors; noise-free patches
    /// still build unseeded (byte-identical path), but reject a stray seed list.
    #[test]
    fn noise_missing_or_mismatched_seed_is_error() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_NOISE_PD).unwrap();
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("noise~") && err.contains("no seed"), "{}", err);
        let err = build_module_from_graph_seeded(&ctx, "m", &patch, Some(&[1, 2])).unwrap_err();
        assert!(
            err.contains("1 noise~") && err.contains("2 noise seed"),
            "{}",
            err
        );
        let p2 = pdparse::parse_patch(TEST_NOISE2_ASYM_PD).unwrap();
        assert!(build_module_from_graph_seeded(&ctx, "m", &p2, Some(&[1])).is_err());
        let osc = pdparse::parse_patch(TEST_OSC_PD).unwrap();
        assert!(build_module_from_graph(&ctx, "m", &osc).is_ok());
        assert!(build_module_from_graph_seeded(&ctx, "m", &osc, Some(&[1])).is_err());
    }

    /// Any edge into noise~ ("set state") is a hard error; creation args are
    /// ignored exactly as hvcc does (identical IR to a bare `noise~`).
    #[test]
    fn noise_inlet_edge_is_error_and_args_ignored() {
        let ctx = Context::create();
        let edge = "#N canvas 0 0 300 200 10;\n\
            #X obj 20 20 noise~;\n\
            #X obj 20 80 dac~;\n\
            #X obj 120 20 sig~ 3;\n\
            #X connect 2 0 0 0;\n\
            #X connect 0 0 1 0;\n\
            #X connect 0 0 1 1;\n";
        let p = pdparse::parse_patch(edge).unwrap();
        let err = build_module_from_graph_seeded(&ctx, "m", &p, Some(&[5])).unwrap_err();
        assert!(err.contains("noise~") && err.contains("inlet 0"), "{}", err);
        let bare = noise_module(&ctx, TEST_NOISE_PD, &[9])
            .print_to_string()
            .to_string();
        for args in ["5", "3 7"] {
            let pd = TEST_NOISE_PD.replace("noise~;", &format!("noise~ {};", args));
            let ir = noise_module(&ctx, &pd, &[9]).print_to_string().to_string();
            assert_eq!(ir, bare, "args {}", args);
        }
    }

    /// C2: no fast-math in any noise~ module; and the noise~ change leaves every
    /// noise-free anchor free of noise code (lop~/hip~/test-osc unchanged shape).
    #[test]
    fn noise_has_no_fast_math_and_anchors_untouched() {
        let ctx = Context::create();
        for (pd, seeds) in [
            (TEST_NOISE_PD, vec![1i64]),
            (TEST_NOISE2_ASYM_PD, vec![2, 3]),
        ] {
            let ir = noise_module(&ctx, pd, &seeds).print_to_string().to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2: `{}` in {}", flag, ir);
            }
            assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
        }
        for pd in [
            TEST_OSC_PD,
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_HIP_OSC_PD,
            TEST_HIP_STEP_PD,
        ] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            assert!(!ir.contains("noise"), "{}", ir);
        }
    }

    // ---- cycle 22 (D46): bp~ <fc> <q> over an internal biquad (__biquad_k~f) ----

    /// hvcc's bp~ loadbang chain compiled VERBATIM in C (`hv_bp_ref.c`, gcc -O2,
    /// glibc cosf/powf, values through `volatile` so nothing is constant-folded;
    /// cycle-22 evidence section 2): `(fc, q, sr, b0, a1, a2)` as raw f32 bits.
    /// Independent of the Rust/IR code under test. Includes min-1 clipping rows
    /// (22050/1, 20000/0.5), q <= 0 (-> max 0.001) and non-48k rates. The SAME
    /// table compiled for wasm32-wasi (wasi-libc cosf) printed identical bits.
    const HVCC_C_BP_TABLE: [(f32, f32, f32, u32, u32, u32); 14] = [
        (440.0, 10.0, 48000.0, 0x3a3e4fd7, 0xbffe1a7e, 0x3f7d0f41),
        (440.0, 10.0, 44100.0, 0x3a615b1f, 0xbffde53c, 0x3f7ccce5),
        (1000.0, 2.0, 48000.0, 0x3cc95d63, 0xbfed32b3, 0x3f5f9616),
        (500.0, 5.0, 48000.0, 0x3b054884, 0xbffc1ba8, 0x3f795781),
        (22050.0, 1.0, 48000.0, 0x40000000, 0x00000000, 0x00000000),
        (440.0, 1.0, 48000.0, 0x3c53241e, 0xbff0dafb, 0x3f635c31),
        (300.0, 3.0, 48000.0, 0x3ab1e831, 0xbffc7445, 0x3f795781),
        (20000.0, 0.5, 48000.0, 0x40000000, 0x00000000, 0x00000000),
        (441.0, 10.0, 48000.0, 0x3a3f2cf8, 0xbffe1925, 0x3f7d0d8b),
        (100.0, 0.0, 48000.0, 0x40000000, 0x80000000, 0x00000000),
        (100.0, -3.0, 48000.0, 0x40000000, 0x80000000, 0x00000000),
        (5000.0, 0.7, 96000.0, 0x3f199c85, 0xbf8115ef, 0x3e912e63),
        (1.0, 100.0, 48000.0, 0x2fbe4849, 0xbfffffea, 0x3f7fffd4),
        (12345.678, 3.3, 32000.0, 0x400190be, 0x3eccc978, 0x3d904aa5),
    ];

    /// JIT the REAL init emission (`bp_coeffs_ir`, the same helper
    /// `build_module_from_graph` calls) for one (fc, q) with sr a runtime
    /// argument, and return (b0, a1, a2).
    fn jit_bp_coeffs(fc: f32, q: f32, sr: f64) -> (f32, f32, f32) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m = ctx.create_module("bpc");
        let b = ctx.create_builder();
        let f32t = ctx.f32_type();
        let f64t = ctx.f64_type();
        let pt = ctx.ptr_type(AddressSpace::default());
        let fnt = ctx.void_type().fn_type(&[f64t.into(), pt.into()], false);
        let f = m.add_function("bp_coeffs", fnt, Some(Linkage::External));
        b.position_at_end(ctx.append_basic_block(f, "entry"));
        let sr_v = f.get_nth_param(0).unwrap().into_float_value();
        let out = f.get_nth_param(1).unwrap().into_pointer_value();
        let sr_f = b.build_float_trunc(sr_v, f32t, "srf").unwrap();
        let sr_nz = b
            .build_float_compare(
                inkwell::FloatPredicate::UNE,
                sr_f,
                f32t.const_float(0.0),
                "nz",
            )
            .unwrap();
        let (b0, a1, a2) = bp_coeffs_ir(&m, &b, f32t, sr_f, sr_nz, fc, q, 0);
        let i64t = ctx.i64_type();
        for (k, v) in [b0, a1, a2].into_iter().enumerate() {
            store_at(&b, f32t, out, i64t.const_int(k as u64, false), v);
        }
        b.build_return(None).unwrap();
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type CoeffFn = unsafe extern "C" fn(f64, *mut f32);
        let cf = unsafe { ee.get_function::<CoeffFn>("bp_coeffs") }.expect("bp_coeffs");
        let mut o = [f32::NAN; 3];
        unsafe { cf.call(sr, o.as_mut_ptr()) };
        (o[0], o[1], o[2])
    }

    /// A straight-line Rust transcription of hvcc's bp~ chain (test reference).
    /// The `* -1.0` are hvcc's literal `* -1` control objects, kept verbatim.
    #[allow(clippy::approx_constant, clippy::neg_multiply)]
    fn hvcc_bp_coeffs_ref(fc: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let qq = q.max(0.001f32);
        let fcx = fc * 6.28319f32;
        let omega = if sr != 0.0 { fcx / sr } else { 0.0 };
        let c2 = omega.cos() * 2.0f32;
        let onemr = (omega / qq).min(1.0f32);
        let r = (onemr * -1.0f32) + 1.0f32;
        let pw = if r > 0.0 { r * r } else { 0.0 };
        let a2 = (pw * -1.0f32) * -1.0f32;
        let a1 = (r * c2) * -1.0f32;
        let b0 = (onemr * 2.0f32) * (onemr + r * omega);
        (b0, a1, a2)
    }

    /// FOLDED-COEFFICIENT PROOF (Do-3/Do-8): the emitted init IR (JIT, calling this
    /// host's libm cosf) is BIT-EQUAL to hvcc's chain compiled in C, for every
    /// table row incl. the min-1 clip rows, q <= 0 and three sample rates; the
    /// Rust reference transcription agrees too.
    #[test]
    fn bp_coeffs_bit_exact_vs_hvcc_c_reference() {
        for (fc, q, sr, b0, a1, a2) in HVCC_C_BP_TABLE {
            let (jb0, ja1, ja2) = jit_bp_coeffs(fc, q, sr as f64);
            assert_eq!(
                (jb0.to_bits(), ja1.to_bits(), ja2.to_bits()),
                (b0, a1, a2),
                "IR fc={} q={} sr={}",
                fc,
                q,
                sr
            );
            let (rb0, ra1, ra2) = hvcc_bp_coeffs_ref(fc, q, sr);
            assert_eq!(
                (rb0.to_bits(), ra1.to_bits(), ra2.to_bits()),
                (b0, a1, a2),
                "ref fc={} q={} sr={}",
                fc,
                q,
                sr
            );
        }
    }

    /// hvcc `__hv_biquad_k_f` HV_SIMD_NONE recurrence, C left-to-right, f32.
    fn hvcc_biquad_ref(c: (f32, f32, f32), input: &[f32]) -> Vec<f32> {
        let (b0, a1, a2) = c;
        let (b1, b2) = (0.0f32, 0.0f32);
        let (mut xm1, mut xm2, mut ym1, mut ym2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        input
            .iter()
            .map(|&x| {
                let y = b0 * x + b1 * xm1 + b2 * xm2 - a1 * ym1 - a2 * ym2;
                xm2 = xm1;
                xm1 = x;
                ym2 = ym1;
                ym1 = y;
                y
            })
            .collect()
    }

    fn table_coeffs(fc: f32, q: f32) -> (f32, f32, f32) {
        let row = HVCC_C_BP_TABLE
            .iter()
            .find(|r| r.0 == fc && r.1 == q && r.2 == 48000.0)
            .expect("row in table");
        (
            f32::from_bits(row.3),
            f32::from_bits(row.4),
            f32::from_bits(row.5),
        )
    }

    /// `<src> -> bp~<args> -> dac~` (both inlets).
    fn src_bp_pd(src: &str, bp_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 {};\n\
             #X obj 23 51 bp~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            src, bp_args
        )
    }

    /// JIT RECURRENCE PROOF (Do-8): `sig~ 1 -> bp~ 500 5` (step response) and
    /// `sig~ -0.3 -> bp~ 1000 2` render BIT-EXACT vs the Rust f32 reference of
    /// hvcc's recurrence driven by the C-table coefficients, over 7 blocks of 64
    /// (state carried across block boundaries), on both dac~ channels.
    #[test]
    fn bp_jit_bit_exact_vs_hvcc_recurrence_over_blocks() {
        for (src, x, fc, q) in [
            ("sig~ 1", 1.0f32, 500.0f32, 5.0f32),
            ("sig~ -0.3", -0.3, 1000.0, 2.0),
        ] {
            let ctx = Context::create();
            let pd = src_bp_pd(src, &format!(" {} {}", fc, q));
            let m = build_from_text(&ctx, "bp", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let (bs, nblk) = (64, 7);
            let (l, r) = split_lr(&jit_render_blocks(&m, bs, nblk), bs);
            let want = hvcc_biquad_ref(table_coeffs(fc, q), &vec![x; bs * nblk]);
            let bits = |v: &[f32]| v.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&l), bits(&want), "{} L", pd);
            assert_eq!(bits(&r), bits(&want), "{} R", pd);
            assert!(want.iter().any(|v| v.abs() > 1e-3), "non-silent");
        }
    }

    /// CYCLE 22 CAPABILITY: bp~ lowers to four zero-initialised f32 cells, the
    /// init chain (cos via llvm.cos.f32, min/max intrinsics), and per sample
    /// exactly four loads + four stores of its cells, five fmul, two fadd, two
    /// fsub in hvcc's order — no fma on the biquad path, no fast-math.
    #[test]
    fn bp_emits_four_cells_and_hvcc_order() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "bp", &src_bp_pd("sig~ 1", " 500 5"))
            .print_to_string()
            .to_string();
        for c in ["xm1", "xm2", "ym1", "ym2"] {
            assert!(ir.contains(&format!("%bp0_{} = alloca float", c)), "{}", ir);
            assert!(
                ir.contains(&format!("store float 0.000000e+00, ptr %bp0_{}", c)),
                "{}",
                ir
            );
            assert_eq!(
                ir.matches(&format!("load float, ptr %bp0_{}", c)).count(),
                1,
                "{}",
                ir
            );
        }
        assert!(
            ir.contains("call float @llvm.cos.f32(float %bp0_w)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%bp0_qq = call float @llvm.maxnum.f32"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%bp0_onemr = call float @llvm.minnum.f32"),
            "{}",
            ir
        );
        let order = [
            "%bq_p0 = fmul float %bp0_b0,",
            "%bq_p1 = fmul float 0.000000e+00, %bq_xm1",
            "%bq_s1 = fadd float %bq_p0, %bq_p1",
            "%bq_p2 = fmul float 0.000000e+00, %bq_xm2",
            "%bq_s2 = fadd float %bq_s1, %bq_p2",
            "%bq_p3 = fmul float %bp0_a1, %bq_ym1",
            "%bq_s3 = fsub float %bq_s2, %bq_p3",
            "%bq_p4 = fmul float %bp0_a2, %bq_ym2",
            "%bq_y = fsub float %bq_s3, %bq_p4",
            "store float %bq_xm1, ptr %bp0_xm2",
            "store float 1.000000e+00, ptr %bp0_xm1",
            "store float %bq_ym1, ptr %bp0_ym2",
            "store float %bq_y, ptr %bp0_ym1",
        ];
        let mut at = 0;
        for needle in order {
            let pos = ir[at..]
                .find(needle)
                .unwrap_or_else(|| panic!("missing/out of order `{}`:\n{}", needle, ir));
            at += pos + needle.len();
        }
        assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
        for flag in [
            "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
        ] {
            assert!(!ir.contains(flag), "C2: `{}` in {}", flag, ir);
        }
    }

    /// Two bp~ get two DISTINCT 4-cell states and coefficient sets, and each
    /// channel renders bit-exact vs its own reference (no shared state).
    #[test]
    fn two_bps_get_two_distinct_states() {
        let pd = "#N canvas 0 0 400 300 10;\n\
                  #X obj 23 21 sig~ 1;\n\
                  #X obj 23 51 bp~ 500 5;\n\
                  #X obj 123 51 bp~ 1000 2;\n\
                  #X obj 23 141 dac~;\n\
                  #X connect 0 0 1 0;\n\
                  #X connect 0 0 2 0;\n\
                  #X connect 1 0 3 0;\n\
                  #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "bp2", pd);
        let ir = m.print_to_string().to_string();
        for i in 0..2 {
            for c in ["xm1", "xm2", "ym1", "ym2", "b0", "a1", "a2"] {
                assert!(ir.contains(&format!("%bp{}_{} =", i, c)), "{}", ir);
            }
        }
        let bs = 48;
        let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let x = vec![1.0f32; bs * 3];
        assert_eq!(l, hvcc_biquad_ref(table_coeffs(500.0, 5.0), &x));
        assert_eq!(r, hvcc_biquad_ref(table_coeffs(1000.0, 2.0), &x));
        assert_ne!(l, r);
    }

    /// Defaults (Do-4): `bp~` == `bp~ 22050 1`, `bp~ 800` == `bp~ 800 1` (IR-identical).
    #[test]
    fn bp_defaults_follow_hv_arg() {
        let ctx = Context::create();
        let ir = |a: &str| {
            build_from_text(&ctx, "d", &src_bp_pd("osc~ 440", a))
                .print_to_string()
                .to_string()
        };
        assert_eq!(ir(""), ir(" 22050 1"));
        assert_eq!(ir(" 800"), ir(" 800 1"));
        assert_ne!(ir(" 800"), ir(" 800 2"));
    }

    /// Out of scope -> honest hard errors (Do-5): an edge into bp~ inlet 1 (fc)
    /// or inlet 2 (q); a non-numeric fc or q arg. `biquad~` stays unknown.
    #[test]
    fn bp_out_of_scope_is_error() {
        let ctx = Context::create();
        for inlet in [1, 2] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 bp~ 440 10;\n\
                 #X obj 23 81 dac~;\n\
                 #X obj 120 21 sig~ 1000;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 3 0 1 {};\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                inlet
            );
            let patch = pdparse::parse_patch(&pd).expect("parses");
            let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
            assert!(
                err.contains("bp~") && err.contains(&format!("inlet {}", inlet)),
                "{}",
                err
            );
        }
        for (args, which) in [(" foo 10", "fc"), (" 440 bar", "q")] {
            let patch = pdparse::parse_patch(&src_bp_pd("osc~ 440", args)).expect("parses");
            let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
            assert!(
                err.contains("bp~") && err.contains(which) && err.contains("not a number"),
                "{}",
                err
            );
        }
        // biquad~ is a user object since cycle 31 (creation-arg coefficients).
        let patch = pdparse::parse_patch(&src_bp_pd("osc~ 440", " 1 2").replace("bp~", "biquad~"))
            .expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_ok());
    }

    /// The bp~ change leaves every bp-free anchor free of biquad code.
    #[test]
    fn bp_anchors_untouched() {
        let ctx = Context::create();
        for pd in [
            TEST_OSC_PD,
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_HIP_OSC_PD,
            TEST_HIP_STEP_PD,
        ] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            assert!(
                !ir.contains("bp") && !ir.contains("bq_") && !ir.contains("llvm.cos"),
                "{}",
                ir
            );
        }
    }

    // ---------------------------------------------------------------------
    // CYCLE 23 (D47): signal s~/r~ (+ send~/receive~) with hvcc's var semantics.
    // ---------------------------------------------------------------------

    /// `phasor~ 100 -> s~ a; r~ a -> *~ 0.5 -> s~ b; r~ b -> dac~ L`. With
    /// `b_first` the s~ b / r~ b objects come first in the file, so hvcc
    /// registers name `b` first and reads var `a` BEFORE writing it (one-sample
    /// delay); otherwise it is a pure alias (generated C, evidence section 1).
    fn chain_pd(b_first: bool) -> String {
        let a_part =
            "#X obj 10 10 phasor~ 100;\n#X obj 10 40 s~ a;\n#X obj 10 70 r~ a;\n#X obj 10 100 *~ 0.5;\n";
        let b_part = "#X obj 10 130 s~ b;\n#X obj 10 160 r~ b;\n#X obj 10 190 dac~;\n";
        let (body, (ph, sa, ra, mul, sb, rb, dac)) = if b_first {
            (format!("{}{}", b_part, a_part), (3, 4, 5, 6, 0, 1, 2))
        } else {
            (format!("{}{}", a_part, b_part), (0, 1, 2, 3, 4, 5, 6))
        };
        format!(
            "#N canvas 0 0 300 300 10;\n{}#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
            body, ph, sa, ra, mul, mul, sb, rb, dac
        )
    }

    fn ir_body(m: &Module) -> String {
        // Drop the module-identifier/source-filename header lines.
        m.print_to_string()
            .to_string()
            .lines()
            .filter(|l| !l.starts_with("; ModuleID") && !l.starts_with("source_filename"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn lower_err(pd: &str) -> String {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).expect("patch must parse");
        let r = build_module_from_graph(&ctx, "e", &patch).map(|_| ());
        match r {
            Ok(()) => panic!("expected a hard error for:\n{}", pd),
            Err(e) => e,
        }
    }

    /// Parse: s~/r~ and send~/receive~ are Object nodes with one Sym name arg.
    #[test]
    fn sendrecv_parse_names() {
        let p = pdparse::parse_patch(TEST_SEND_RECEIVE_PD).unwrap();
        assert_eq!(p.nodes[0].name, "s~");
        assert_eq!(p.nodes[0].args, vec![pdparse::Arg::Sym("dog".into())]);
        assert_eq!(p.nodes[1].name, "r~");
        assert_eq!(p.nodes[1].args, vec![pdparse::Arg::Sym("dog".into())]);
        let t = TEST_SEND_RECEIVE_PD
            .replace(" s~ dog", " send~ dog")
            .replace(" r~ dog", " receive~ dog");
        let p = pdparse::parse_patch(&t).unwrap();
        assert_eq!(p.nodes[0].name, "send~");
        assert_eq!(p.nodes[1].name, "receive~");
    }

    /// hvcc writes before it reads for the verbatim patch, so r~ is a PURE
    /// alias: the IR is byte-identical to the same graph without s~/r~ (no
    /// state slot, no extra op). Same for reversed file order and send~/receive~.
    #[test]
    fn sendrecv_alias_ir_equals_direct_graph() {
        let ctx = Context::create();
        let a = build_from_text(&ctx, "sr", TEST_SEND_RECEIVE_PD);
        assert!(a.verify().is_ok(), "{:?}", a.verify().err());
        let b = build_from_text(&ctx, "sr", TEST_SEND_RECEIVE_DIRECT_PD);
        assert_eq!(ir_body(&a), ir_body(&b));
        assert!(!ir_body(&a).contains("srvar"));
        let rev = "#N canvas 433 131 228 233 10;\n#X obj 51 126 r~ dog;\n#X obj 51 96 s~ dog;\n#X obj 51 156 dac~;\n#X obj 51 36 osc~ 440;\n#X obj 51 66 *~ 0.5;\n#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n";
        let spell = TEST_SEND_RECEIVE_PD
            .replace(" s~ dog", " send~ dog")
            .replace(" r~ dog", " receive~ dog");
        for t in [rev.to_string(), spell] {
            let c = build_from_text(&ctx, "sr", &t);
            assert_eq!(ir_body(&c), ir_body(&b), "{}", t);
        }
    }

    /// The unconnected dac~ inlet renders silence (+0.0); JIT over 2 blocks.
    #[test]
    fn sendrecv_unconnected_dac_inlet_is_silent() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "sr", TEST_SEND_RECEIVE_PD);
        let out = jit_render_blocks(&m, 32, 2);
        let (l, r) = split_lr(&out, 32);
        assert!(r.iter().all(|x| x.to_bits() == 0), "R must be +0.0");
        assert!(l.iter().any(|x| x.abs() > 0.1), "L must be non-silent");
    }

    /// Fan-out: one s~ read by two r~ (L `*~ 0.5`, R `lop~ 500`). The source
    /// osc~ is evaluated ONCE per sample (2 fma = one osc~ kernel), no var slot.
    #[test]
    fn sendrecv_fanout_two_receives_share_one_source() {
        let pd = "#N canvas 0 0 400 400 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 s~ x;\n#X obj 10 70 r~ x;\n#X obj 10 100 *~ 0.5;\n#X obj 100 70 r~ x;\n#X obj 100 100 lop~ 500;\n#X obj 10 140 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 6 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "fan", pd);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32").count(), 2, "{}", ir);
        assert!(ir.contains("lop0_ym") && !ir.contains("srvar"), "{}", ir);
    }

    /// Chain with `b` registered first: hvcc reads var `a` BEFORE writing it, so
    /// L[n] = 0.5 * phasor[n-1] (L[0] = 0); with `a` first it is a pure alias,
    /// L[n] = 0.5 * phasor[n]. JIT bit-exact vs the Rust reference over 3 blocks.
    #[test]
    fn sendrecv_delayed_var_jit_bit_exact_vs_hvcc_order() {
        let bs = 48;
        let n = 3 * bs;
        let ph = hvcc_phasor_ref(100.0, n);
        for b_first in [true, false] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "ch", &chain_pd(b_first));
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.contains("%srvar0 = alloca float"), b_first, "{}", ir);
            let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
            for i in 0..n {
                let want = if b_first {
                    if i == 0 {
                        0.0f32
                    } else {
                        ph[i - 1] * 0.5
                    }
                } else {
                    ph[i] * 0.5
                };
                assert_eq!(
                    l[i].to_bits(),
                    want.to_bits(),
                    "b_first={} i={}",
                    b_first,
                    i
                );
                assert_eq!(r[i].to_bits(), 0);
            }
        }
    }

    /// Feedback loop through s~/r~: y[n] = (phasor[n] + y[n-1]) * 0.5, y[-1] = 0
    /// (hvcc: read fb, add, mul, write fb). JIT bit-exact over 3 blocks; one var
    /// slot, one load at sample start, one store at sample end.
    #[test]
    fn sendrecv_feedback_jit_bit_exact() {
        let bs = 40;
        let n = 3 * bs;
        let ph = hvcc_phasor_ref(100.0, n);
        let ctx = Context::create();
        let m = build_from_text(&ctx, "fb", TEST_SR_FEEDBACK_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("%srvar0 = alloca float").count(), 1, "{}", ir);
        assert_eq!(ir.matches("%srvar0_rd = load float").count(), 1, "{}", ir);
        let stores = ir
            .lines()
            .filter(|l| l.contains("store float") && l.contains("ptr %srvar0,"))
            .count();
        assert_eq!(stores, 2, "init + per-sample store\n{}", ir);
        let (l, _) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let mut y = 0.0f32;
        for i in 0..n {
            y = (ph[i] + y) * 0.5;
            assert_eq!(l[i].to_bits(), y.to_bits(), "i={}", i);
        }
    }

    /// Two s~ with one name: hvcc's per-receive `__add~f(read0, read1)` (generated
    /// C verified for exactly 2 sends) -> one fadd, no var slot. JIT exact.
    #[test]
    fn sendrecv_two_sends_summed() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ms", TEST_SR_MULTISEND_PD);
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("fadd float") && !ir.contains("srvar"), "{}", ir);
        let out = jit_render(&m, 64);
        let ph = hvcc_phasor_ref(100.0, 64);
        for i in 0..64 {
            let want = ph[i] + 0.25f32;
            assert_eq!(out[i].to_bits(), want.to_bits());
            assert_eq!(out[64 + i].to_bits(), want.to_bits());
        }
    }

    /// Every unsupported/ill-formed s~/r~ shape is an honest HARD ERROR (C6),
    /// never a hang or stack overflow.
    #[test]
    fn sendrecv_out_of_scope_is_error() {
        let h = "#N canvas 0 0 300 300 10;\n";
        let cases: Vec<(&str, &str)> = vec![
            // edge INTO r~ (hvcc: "[receive~] inlet connections are not supported")
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n", "incoming edge"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~;\n#X obj 0 0 r~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "no name"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ 1;\n#X obj 0 0 r~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "numeric name"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ $0-a;\n#X obj 0 0 r~ $0-a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "contains `$`"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a b;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "exactly one name"),
            ("#X obj 0 0 r~ none;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n", "no connected s~"),
            ("#X obj 0 0 s~ a;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n", "no connected s~"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 r~ m;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 4 0 5 0;\n", "3 connected s~"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ m;\n#X obj 0 0 r~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 dac~;\n#X obj 0 0 *~ 0.5;\n#X connect 0 0 1 0;\n#X connect 2 0 5 0;\n#X connect 5 0 3 0;\n#X connect 5 0 4 0;\n", "2 sends"),
            // (cycle 25, R18: s~ fan-in is now SUMMED like hvcc, not an error —
            // see `fanin_*` tests; the former "more than one incoming" case is gone.)
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n", "inlet 1 is connected"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", "outgoing edge"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n", "no connected inlet"),
        ];
        for (body, needle) in cases {
            let pd = format!("{}{}", h, body);
            let e = lower_err(&pd);
            assert!(
                e.contains(needle),
                "want `{}` in error `{}` for\n{}",
                needle,
                e,
                pd
            );
        }
    }

    /// C2: no fast-math flags on any s~/r~ shape (alias, delayed, feedback, sum).
    #[test]
    fn sendrecv_has_no_fast_math() {
        let ctx = Context::create();
        for pd in [
            TEST_SEND_RECEIVE_PD.to_string(),
            chain_pd(true),
            chain_pd(false),
            TEST_SR_FEEDBACK_PD.to_string(),
            TEST_SR_MULTISEND_PD.to_string(),
        ] {
            let ir = build_from_text(&ctx, "c2", &pd)
                .print_to_string()
                .to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2 violation: `{}` in\n{}", flag, ir);
            }
        }
    }

    /// Prior anchors carry no s~/r~ state (full byte-identity vs master a98aed1
    /// is checked by cmp in harness/evidence/send-receive-cycle23-native.txt).
    #[test]
    fn sendrecv_anchors_untouched() {
        let ctx = Context::create();
        for pd in [TEST_OSC_PD, TEST_LOP_OSC_PD, TEST_HIP_OSC_PD, TEST_MUL2_PD] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            assert!(!ir.contains("srvar"), "{}", ir);
        }
    }

    // ---- cycle 24 (D48, R13): persistent-state ABI ---------------------------

    fn build_ctx_from_text<'c>(ctx: &'c Context, text: &str, seeds: &[i64]) -> Module<'c> {
        let patch = pdparse::parse_patch(text).expect("patch must parse");
        let s = if seeds.is_empty() { None } else { Some(seeds) };
        build_ctx_module_from_graph_seeded(ctx, "pdlang_graph", &patch, s)
            .expect("ctx module must lower")
    }

    /// The function body of `@name` in printed IR (for per-function checks).
    fn ir_fn<'a>(ir: &'a str, name: &str) -> &'a str {
        let start = ir
            .find(&format!("@{}(", name))
            .unwrap_or_else(|| panic!("no @{} in IR", name));
        let end = ir[start..].find("\n}\n").expect("function end") + start;
        &ir[start..end]
    }

    /// JIT the ctx module: init once (on a 0xA5-garbage ctx), then process the
    /// `bs * nblk` frames per channel in chunks cycling through `parts`, and
    /// reassemble into the render file layout ([L bs][R bs] per block).
    fn jit_ctx_render(m: &Module, bs: usize, nblk: usize, parts: &[usize]) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.expect("process");
        let sz = unsafe { size.call() } as usize;
        assert!(
            sz > 0 && sz.is_multiple_of(16),
            "ctx size {} not a positive multiple of 16",
            sz
        );
        // u128 storage => 16-byte aligned ctx, pre-filled with garbage.
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let per = bs * nblk;
        let (mut l, mut r) = (vec![f32::NAN; per], vec![f32::NAN; per]);
        let mut chunk = vec![f32::NAN; 2 * parts.iter().max().unwrap()];
        unsafe { init.call(cp, 48000.0) };
        let (mut pos, mut k) = (0usize, 0usize);
        while pos < per {
            let c = parts[k % parts.len()].min(per - pos);
            k += 1;
            unsafe { proc_.call(cp, chunk.as_mut_ptr(), c as i32) };
            l[pos..pos + c].copy_from_slice(&chunk[..c]);
            r[pos..pos + c].copy_from_slice(&chunk[c..2 * c]);
            pos += c;
        }
        let mut out = Vec::with_capacity(2 * per);
        for b in 0..nblk {
            out.extend_from_slice(&l[b * bs..(b + 1) * bs]);
            out.extend_from_slice(&r[b * bs..(b + 1) * bs]);
        }
        out
    }

    /// The ctx module verifies, defines exactly the three ABI functions with the
    /// documented signatures, and does NOT define pdlang_render.
    #[test]
    fn ctx_module_verifies_with_three_entry_points() {
        let ctx = Context::create();
        let m = build_ctx_from_text(&ctx, TEST_CTX_ALLKINDS_PD, &[7]);
        m.verify().expect("ctx module verifies");
        let sz = m.get_function("pdlang_ctx_size").expect("pdlang_ctx_size");
        assert_eq!(sz.count_params(), 0);
        let init = m.get_function("pdlang_init").expect("pdlang_init");
        assert_eq!(init.count_params(), 2);
        let pr = m.get_function("pdlang_process").expect("pdlang_process");
        assert_eq!(pr.count_params(), 3);
        assert!(m.get_function("pdlang_render").is_none());
    }

    /// JIT `pdlang_init` + N x `pdlang_process` is BIT-EXACT vs JIT
    /// `pdlang_render`, per-block (n = bs), n = 1, and irregular partitions, for
    /// anchors covering every state kind.
    #[test]
    fn ctx_init_process_bit_exact_vs_render() {
        let (bs, nblk) = (64usize, 12usize);
        let anchors: [(&str, &str, &[i64]); 12] = [
            ("osc", TEST_OSC_PD, &[]),
            ("phasor2", TEST_PHASOR2_PD, &[]),
            ("lop_series", TEST_LOP_SERIES_PD, &[]),
            ("hip_fan", TEST_HIP_FAN_PD, &[]),
            ("hip_bandpass", TEST_HIP_BANDPASS_PD, &[]),
            ("bp_osc", TEST_CTX_BP_OSC_PD, &[]),
            ("noise2", TEST_NOISE2_ASYM_PD, &[11, -22]),
            ("sr_feedback", TEST_SR_FEEDBACK_PD, &[]),
            ("sr_multisend", TEST_SR_MULTISEND_PD, &[]),
            ("send_receive", TEST_SEND_RECEIVE_PD, &[]),
            ("wrap_osc", TEST_WRAP_OSC_PD, &[]),
            ("allkinds", TEST_CTX_ALLKINDS_PD, &[7]),
        ];
        for (name, pd, seeds) in anchors {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).expect("parse");
            let s = if seeds.is_empty() { None } else { Some(seeds) };
            let rm = build_module_from_graph_seeded(&ctx, "r", &patch, s).expect("render");
            let want = jit_render_blocks(&rm, bs, nblk);
            assert!(want.iter().any(|x| *x != 0.0), "{}: render is silent", name);
            for parts in [&[bs][..], &[1][..], &[1, 7, 64, 13, 100][..], &[777][..]] {
                // A fresh module per JIT engine (an engine takes ownership).
                let cm = build_ctx_from_text(&ctx, pd, seeds);
                let got = jit_ctx_render(&cm, bs, nblk, parts);
                let diff = want
                    .iter()
                    .zip(&got)
                    .position(|(a, b)| a.to_bits() != b.to_bits());
                assert!(
                    diff.is_none(),
                    "{} parts {:?}: first bit difference at {:?}",
                    name,
                    parts,
                    diff
                );
            }
        }
    }

    /// Cycle 50 (B19 step 13, docs/STATE-ABI.md 4s): every control table with at least one element
    /// gets `len` f32 words AFTER every other slot; `pdlang_init` writes hvcc's construction
    /// contents (`#A` values as pd2hv finalizes them, B59; a `table` object: zeros) into a garbage ctx, and
    /// `pdlang_ctx_size` covers them. A patch without a table has no such slot (unchanged IR).
    #[test]
    fn ctx_control_table_storage_init() {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        let text = "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n\
            #N canvas 0 22 450 278 (subpatch) 0;\n#X array a 4 float 3;\n#A 0 1 0 -1;\n\
            #X restore 10 10 graph;\n#X obj 10 10 table z 2;\n#X obj 10 10 table e;\n\
            #X connect 0 0 1 0;\n";
        let patch = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
        let ctx = Context::create();
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "pdlang_graph", &patch, None).expect("lowers");
        let ir = m.print_to_string().to_string();
        let init = ir_fn(&ir, "pdlang_init");
        let off = |name: &str| -> usize {
            let k = init
                .find(&format!(
                    "%{} = getelementptr inbounds i8, ptr %ctx, i32 ",
                    name
                ))
                .unwrap_or_else(|| panic!("no {} in init:\n{}", name, init));
            let rest = &init[k..];
            let rest = &rest[rest.find("i32 ").unwrap() + 4..];
            rest[..rest.find('\n').unwrap()].trim().parse().unwrap()
        };
        let (o0, o1) = (off("tab0_buf"), off("tab1_buf"));
        // B59 (cycle 51): `#X array a 4` with 3 `#A` values is finalized at its restore and
        // extended by max(4, 3) - 4 = 0 zeros; HLangTable then sets length = 3 values
        // (gui-cycle51/hvcc_quotes.txt [B1] [B6]), so tab0 is 3 words, not 4.
        assert_eq!(o1, o0 + 12, "tab1 follows tab0's 3 words");
        assert!(
            !init.contains("%tab2_buf"),
            "a zero-length table has no slot"
        );
        assert!(ir.contains("@pdlang_tab0_init = private constant [3 x float]"));
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
        let initf = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
        let sz = unsafe { size.call() } as usize;
        assert!(sz >= o1 + 8 && sz.is_multiple_of(16));
        let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        unsafe { initf.call(buf.as_mut_ptr() as *mut u8, 48000.0) };
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, sz) };
        let word = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let got: Vec<f32> = (0..5).map(|i| word(o0 + 4 * i)).collect();
        assert_eq!(got, vec![1.0, 0.0, -1.0, 0.0, 0.0]);
        // no table: no tab slot at all
        let plain = build_ctx_from_text(
            &ctx,
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n\
            #X obj 10 40 dac~;\n#X connect 0 0 1 0;\n",
            &[],
        );
        assert!(!plain.print_to_string().to_string().contains("tab0"));
    }

    /// `pdlang_ctx_size` covers every slot: the all-kinds patch has 20 four-byte
    /// slots (80 bytes), every kind's slot is named in pdlang_init, and NO state
    /// is an alloca in init or process (only process's loop counter `%i`).
    #[test]
    fn ctx_size_covers_every_state_kind() {
        let ctx = Context::create();
        let m = build_ctx_from_text(&ctx, TEST_CTX_ALLKINDS_PD, &[7]);
        let ir = m.print_to_string().to_string();
        assert!(
            ir_fn(&ir, "pdlang_ctx_size").contains("ret i32 80"),
            "{}",
            ir_fn(&ir, "pdlang_ctx_size")
        );
        let init = ir_fn(&ir, "pdlang_init");
        for slot in [
            "%phase_l",
            "%phase_r",
            "%lop",
            "_ym",
            "%hip",
            "_x1",
            "_xm1",
            "_xm2",
            "_ym1",
            "_ym2",
            "%noise0_x",
            "%srvar0",
            "%osc0_inc",
            "%osc1_inc",
            "_k",
            "_g",
            "_b0",
            "_a2",
        ] {
            assert!(
                init.contains(slot),
                "slot {} missing from pdlang_init:\n{}",
                slot,
                init
            );
        }
        assert!(
            !init.contains("alloca"),
            "state alloca in pdlang_init:\n{}",
            init
        );
        let pr = ir_fn(&ir, "pdlang_process");
        assert_eq!(pr.matches("alloca").count(), 1, "{}", pr);
        assert!(pr.contains("%i = alloca i64"), "{}", pr);
        // A stateless patch still gets one 16-byte unit (malloc(0) is not portable).
        let m0 = build_ctx_from_text(&ctx, TEST_SIG_PD, &[]);
        let ir0 = m0.print_to_string().to_string();
        assert!(ir_fn(&ir0, "pdlang_ctx_size").contains("ret i32 16"));
    }

    /// Two ctx instances are independent (no hidden globals) and re-init resets
    /// a used ctx (JIT, all-kinds patch incl. noise~ and the feedback var).
    #[test]
    fn ctx_instances_independent_and_reinit_resets() {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        let ctx = Context::create();
        let m = build_ctx_from_text(&ctx, TEST_CTX_ALLKINDS_PD, &[7]);
        assert!(
            m.get_globals().next().is_none(),
            "ctx module must have no globals"
        );
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let (n, blocks) = (32usize, 20usize);
        let mut a = vec![0u128; 5];
        let mut b = vec![!0u128; 5];
        let (pa, pb) = (a.as_mut_ptr() as *mut u8, b.as_mut_ptr() as *mut u8);
        let run = |p: *mut u8, out: &mut Vec<f32>| {
            let mut blk = vec![0f32; 2 * n];
            unsafe { pr.call(p, blk.as_mut_ptr(), n as i32) };
            out.extend_from_slice(&blk);
        };
        let (mut oa, mut ob, mut solo) = (Vec::new(), Vec::new(), Vec::new());
        unsafe {
            init.call(pa, 48000.0);
            init.call(pb, 48000.0);
        }
        for _ in 0..blocks {
            run(pa, &mut oa);
            run(pb, &mut ob);
        }
        // Re-init the USED ctx `a` and render solo.
        unsafe { init.call(pa, 48000.0) };
        for _ in 0..blocks {
            run(pa, &mut solo);
        }
        let bits = |v: &Vec<f32>| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert!(oa.iter().any(|x| *x != 0.0));
        assert_eq!(bits(&oa), bits(&ob), "interleaved instances differ");
        assert_eq!(bits(&oa), bits(&solo), "re-init did not reset the ctx");
    }

    /// C2: zero fast-math flags in every ctx module the sweep builds.
    #[test]
    fn ctx_module_has_no_fast_math() {
        let ctx = Context::create();
        for (pd, seeds) in [
            (TEST_OSC_PD, &[][..]),
            (TEST_CTX_ALLKINDS_PD, &[7][..]),
            (TEST_CTX_BP_OSC_PD, &[][..]),
            (TEST_HIP_BANDPASS_PD, &[][..]),
            (TEST_NOISE2_ASYM_PD, &[1, 2][..]),
            (TEST_SR_MULTISEND_PD, &[][..]),
        ] {
            let ir = build_ctx_from_text(&ctx, pd, seeds)
                .print_to_string()
                .to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "arcp", "nsz",
            ] {
                assert!(!ir.contains(flag), "C2: `{}` in ctx IR:\n{}", flag, ir);
            }
        }
    }

    /// The render (alloca) path IR is UNCHANGED by the cycle-24 refactor: the
    /// `pdlang_graph` module of every TEST_*_PD anchor, emitted to a native object
    /// and THEN printed exactly as `render-emit-mul` does (emission sets the
    /// datalayout and codegen-prepare folds the empty latch blocks), hashes
    /// (FNV-1a 64) to the `.ll` master fd07f25's `render-emit-mul` wrote for it
    /// (noise seeds 1..k, as in the cycle-24 evidence cmp). Cycle 29 (B6/R24):
    /// RE-BASELINED once to LLVM 23.1.4 / inkwell 0.11 (opaque pointers, new
    /// attribute + constant printing); parity of every anchor re-proven vs hvcc
    /// in `harness/evidence/toolchain-cycle29.txt`. Cycle 34 (R27 + B3):
    /// RE-BASELINED once more — the ONLY IR changes are the dac~ accumulation
    /// `%dac_l/%dac_r = fadd float s, 0.0` and the `%i` alloca moved to `entry`
    /// (every hunk classified by `harness/evidence/outfix-cycle34/classify_ll.py`;
    /// old hashes reproduced from the master 7d5979d binary by `anchor_hashes.py`).
    #[test]
    fn render_path_ir_unchanged_by_ctx_refactor() {
        fn fnv1a(b: &[u8]) -> u64 {
            b.iter().fold(0xcbf29ce484222325u64, |h, x| {
                (h ^ *x as u64).wrapping_mul(0x100000001b3)
            })
        }
        let anchors: [(&str, &[i64], u64); 37] = [
            (TEST_ADD2_PD, &[], 0x1019a52de0bb5c2e),
            (TEST_ADD_PD, &[], 0x7ba21ab404ff9bd7),
            (TEST_CLIP_OSC_PD, &[], 0x5d0ce5e73cddf4c7),
            (TEST_CLIP_PD, &[], 0x97633b475495dc01),
            (TEST_DIV2_PD, &[], 0xc2c920739a124f9e),
            (TEST_DIV_PD, &[], 0x98e800ff47871674),
            (TEST_HIP_BANDPASS_PD, &[], 0x84e8e38de82b4c53),
            (TEST_HIP_FAN_PD, &[], 0xcc0699388756105e),
            (TEST_HIP_OSC_PD, &[], 0xfb9bc530caf98c2b),
            (TEST_HIP_SERIES_PD, &[], 0x14858afc60e64459),
            (TEST_HIP_STEP_PD, &[], 0x7ba3b860e9bb0d92),
            (TEST_LOP_FAN_PD, &[], 0x02c880074cc800b9),
            (TEST_LOP_OSC_PD, &[], 0xd589bda3b70bc511),
            (TEST_LOP_SERIES_PD, &[], 0x7a5edf79fb971c8f),
            (TEST_LOP_STEP_PD, &[], 0xd078a191bfb353f6),
            (TEST_MAX2_PD, &[], 0x366ec1badf4cacf6),
            (TEST_MAX_SCALAR_PD, &[], 0x831d902b10f44255),
            (TEST_MIN2_PD, &[], 0xf11105412c325a14),
            (TEST_MIN_SCALAR_PD, &[], 0xfeba15f910e65a2b),
            (TEST_MUL2_PD, &[], 0x661742348a8fe42e),
            (TEST_MUL_PD, &[], 0x5af047d548285ea3),
            (TEST_NOISE2_ASYM_PD, &[1, 2], 0x4887a36072a4c806),
            (TEST_NOISE_PD, &[1], 0x067f1241f68af1e5),
            (TEST_OSC_PD, &[], 0xd9fcdd1cc584da00),
            (TEST_PHASOR2_PD, &[], 0xc7f7cb84eac2cc5c),
            (TEST_SEND_RECEIVE_DIRECT_PD, &[], 0xc4d483caefcb1e14),
            (TEST_SEND_RECEIVE_PD, &[], 0xc4d483caefcb1e14),
            (TEST_SIG_MUL_PD, &[], 0x5af047d548285ea3),
            (TEST_SIG_NOARG_PD, &[], 0x4da99f5b3d44559e),
            (TEST_SIG_PD, &[], 0x9d8eeba4d295f9ea),
            (TEST_SR_FEEDBACK_PD, &[], 0x7638df72f9f93bbf),
            (TEST_SR_MULTISEND_PD, &[], 0x7f822520188197b3),
            (TEST_SUB2_PD, &[], 0xff6c647a892c3576),
            (TEST_SUB_PD, &[], 0x45b50178a795105b),
            (TEST_WRAP_NEG_PD, &[], 0x3a765c775cadb021),
            (TEST_WRAP_OSC_PD, &[], 0x79eb4a16806c92ac),
            (TEST_WRAP_PD, &[], 0x8bd917c7913d5035),
        ];
        for (i, (pd, seeds, want)) in anchors.iter().enumerate() {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).expect("parse");
            let s = if seeds.is_empty() { None } else { Some(*seeds) };
            let m = build_module_from_graph_seeded(&ctx, "pdlang_graph", &patch, s).expect("lower");
            let obj = std::env::temp_dir().join(format!(
                "pdlang_c24_lock_{}_{}.o",
                std::process::id(),
                i
            ));
            crate::emit_native_object(&m, &obj).expect("native emit");
            let _ = std::fs::remove_file(&obj);
            let ir = m.print_to_string().to_string();
            assert_eq!(
                fnv1a(ir.as_bytes()),
                *want,
                "anchor #{} render IR changed vs the cycle-34 (R27 + B3) re-baseline:\n{}",
                i,
                ir
            );
        }
    }

    // ---------------------------------------------------------------------
    // Cycle 25 (R18): signal-inlet FAN-IN = hvcc's implicit left-fold sum.
    // ---------------------------------------------------------------------

    /// A patch: `objs` (one `#X obj` each, index = position) and `conns`
    /// `(src, dst, inlet)` in `#X connect` order.
    fn fanin_pd(objs: &[&str], conns: &[(usize, usize, usize)]) -> String {
        let mut s = String::from("#N canvas 0 0 300 300 10;\n");
        for o in objs {
            s.push_str(&format!("#X obj 0 0 {};\n", o));
        }
        for (a, b, i) in conns {
            s.push_str(&format!("#X connect {} 0 {} {};\n", a, b, i));
        }
        s
    }

    /// One per-sample f32 source of the Rust reference.
    #[derive(Clone, Copy)]
    enum RefSrc {
        K(f32),
        Ph(f64),
    }

    fn ref_src(s: RefSrc, n: usize) -> Vec<f32> {
        match s {
            RefSrc::K(k) => vec![k; n],
            RefSrc::Ph(f) => hvcc_phasor_ref(f, n),
        }
    }

    /// hvcc `cascade_expansion` reference: `((c0 + c1) + c2) + ..` per sample.
    fn ref_fold(srcs: &[RefSrc], n: usize) -> Vec<f32> {
        let cols: Vec<Vec<f32>> = srcs.iter().map(|s| ref_src(*s, n)).collect();
        (0..n)
            .map(|t| {
                let mut acc = cols[0][t];
                for c in &cols[1..] {
                    acc += c[t];
                }
                acc
            })
            .collect()
    }

    fn src_obj(s: RefSrc) -> String {
        match s {
            RefSrc::K(k) => format!("sig~ {:e}", k),
            RefSrc::Ph(f) => format!("phasor~ {}", f),
        }
    }

    /// JIT: 2/3/4 edges into dac~ L in a NON-sorted connect order are summed
    /// bit-exactly as hvcc's left fold in connect order (all sources here are
    /// abstraction graphs, which hvcc never re-orders), and the reference
    /// DISCRIMINATES the order (a different association gives other bits).
    #[test]
    fn fanin_jit_bit_exact_vs_hvcc_fold_2_3_4() {
        let ctx = Context::create();
        let (bs, nblk) = (64usize, 4usize);
        let n = bs * nblk;
        // (sources in file order, connect order as indices into them)
        let cases: Vec<(Vec<RefSrc>, Vec<usize>)> = vec![
            (vec![RefSrc::Ph(440.0), RefSrc::K(0.37)], vec![1, 0]),
            (
                vec![RefSrc::K(1e8), RefSrc::Ph(440.0), RefSrc::K(-1e8)],
                vec![2, 0, 1],
            ),
            (
                vec![
                    RefSrc::K(1e8),
                    RefSrc::Ph(440.0),
                    RefSrc::K(-1e8),
                    RefSrc::Ph(330.0),
                ],
                vec![1, 3, 0, 2],
            ),
        ];
        for (srcs, order) in cases {
            let mut objs = vec!["dac~".to_string()];
            objs.extend(srcs.iter().map(|s| src_obj(*s)));
            let objs_ref: Vec<&str> = objs.iter().map(|s| s.as_str()).collect();
            let conns: Vec<(usize, usize, usize)> = order.iter().map(|&k| (k + 1, 0, 0)).collect();
            let pd = fanin_pd(&objs_ref, &conns);
            let m = build_from_text(&ctx, "fanin", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let out = jit_render_blocks(&m, bs, nblk);
            let in_order: Vec<RefSrc> = order.iter().map(|&k| srcs[k]).collect();
            let want = ref_fold(&in_order, n);
            for b in 0..nblk {
                for i in 0..bs {
                    let got = out[b * 2 * bs + i];
                    assert_eq!(
                        got.to_bits(),
                        want[b * bs + i].to_bits(),
                        "fan-in L sample {} of\n{}",
                        b * bs + i,
                        pd
                    );
                    assert_eq!(out[b * 2 * bs + bs + i], 0.0, "R must be silent");
                }
            }
            if order.len() >= 3 {
                // File order (a plausible wrong model) is measurably different.
                assert_ne!(ref_fold(&srcs, n), want, "case does not discriminate order");
            }
        }
    }

    /// hvcc's REDUCE re-appends a binop source's connection (file order) and its
    /// remap re-appends an r~'s (InletOrder): verified orders, checked directly.
    #[test]
    fn fanin_order_replays_hvcc_rewrites() {
        // d_binsrc: 0 dac, 1 sig 1e8, 2 +~ 0.5, 3 sig 7, 4 sig -1e8, 5 max~ 2, 6 sig 3
        // connect into dac L: 5, 2, 4, 1 -> hvcc (generated C): [4, 1, 2, 5]
        let pd = fanin_pd(
            &[
                "dac~",
                "sig~ 1e+08",
                "+~ 0.5",
                "sig~ 7",
                "sig~ -1e+08",
                "max~ 2",
                "sig~ 3",
            ],
            &[
                (3, 2, 0),
                (6, 5, 0),
                (5, 0, 0),
                (2, 0, 0),
                (4, 0, 0),
                (1, 0, 0),
            ],
        );
        let p = pdparse::parse_patch(&pd).unwrap();
        let io = InletOrder::build(&p);
        let srcs: Vec<usize> = io
            .edges(0, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!(srcs, vec![4, 1, 2, 5]);
        // and the JIT value is hvcc's ((-1e8 + 1e8) + 7.5) + max(3, 2) = 10.5
        // (connect order would give ((3 + 7.5) - 1e8) + 1e8 = 8).
        let ctx = Context::create();
        let out = jit_render_blocks(&build_from_text(&ctx, "b", &pd), 16, 1);
        assert!(out[..16].iter().all(|x| *x == 10.5), "{:?}", &out[..16]);

        // r~ source: remap re-appends it. 0 dac, 1 r~ y, 2 sig 1e8, 3 sig -1e8,
        // 4 s~ y, 5 phasor 440 -> s~ y ; dac L connect: 1, 2, 3 -> [2, 3, 1]
        let pd = fanin_pd(
            &[
                "dac~",
                "r~ y",
                "sig~ 1e+08",
                "sig~ -1e+08",
                "s~ y",
                "phasor~ 440",
            ],
            &[(5, 4, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0)],
        );
        let p = pdparse::parse_patch(&pd).unwrap();
        let io = InletOrder::build(&p);
        let srcs: Vec<usize> = io
            .edges(0, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!(srcs, vec![2, 3, 1]);
        let out = jit_render_blocks(&build_from_text(&ctx, "r", &pd), 16, 1);
        assert_eq!(&out[..16], &hvcc_phasor_ref(440.0, 16)[..]);

        // Identity split, `+~ 0` BEFORE its binop source in file order: the split
        // sees connect order [max, 1e8, -1e8, ph] -> c0 = max~, rest = rest.
        let early = fanin_pd(
            &[
                "dac~",
                "+~ 0",
                "max~ 0.2",
                "phasor~ 440",
                "sig~ 1e+08",
                "sig~ -1e+08",
                "phasor~ 300",
            ],
            &[
                (3, 2, 0),
                (2, 1, 0),
                (4, 1, 0),
                (5, 1, 0),
                (6, 1, 0),
                (1, 0, 0),
            ],
        );
        let p = pdparse::parse_patch(&early).unwrap();
        let io = InletOrder::build(&p);
        assert!(io.ident_split.contains(&1));
        let c0: Vec<usize> = io
            .edges(1, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        let rest: Vec<usize> = io
            .edges(1, IDENT_REST_INLET)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!((c0, rest), (vec![2], vec![4, 5, 6]));
        // `-~ 0` AFTER its binop source: max~ is re-appended BEFORE the split.
        let late = fanin_pd(
            &[
                "dac~",
                "max~ 0.2",
                "phasor~ 440",
                "sig~ 1e+08",
                "sig~ -1e+08",
                "phasor~ 300",
                "-~ 0",
            ],
            &[
                (2, 1, 0),
                (5, 6, 0),
                (1, 6, 0),
                (3, 6, 0),
                (4, 6, 0),
                (6, 0, 0),
            ],
        );
        let p = pdparse::parse_patch(&late).unwrap();
        let io = InletOrder::build(&p);
        let c0: Vec<usize> = io
            .edges(6, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        let rest: Vec<usize> = io
            .edges(6, IDENT_REST_INLET)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!((c0, rest), (vec![5], vec![3, 4, 1]));
        // value: ph300 + ((1e8 + -1e8) + max(ph440, 0.2)) — and `-~ 0` SUMS.
        let out = jit_render_blocks(&build_from_text(&ctx, "l", &late), 32, 1);
        let (a, b) = (hvcc_phasor_ref(300.0, 32), hvcc_phasor_ref(440.0, 32));
        for t in 0..32 {
            let want = a[t] + ((1e8f32 + -1e8f32) + b[t].max(0.2));
            assert_eq!(out[t].to_bits(), want.to_bits(), "sample {}", t);
        }
    }

    /// Fan-in into every summing inlet kind lowers, and the ctx ABI renders the
    /// SAME bits as the render path (both share the lowering).
    #[test]
    fn fanin_ctx_matches_render_all_inlet_kinds() {
        let ctx = Context::create();
        let pds = [
            // *~ left, two-signal *~ right, dac~ L+R
            fanin_pd(
                &[
                    "dac~",
                    "*~ 0.5",
                    "osc~ 440",
                    "phasor~ 220",
                    "*~",
                    "osc~ 100",
                    "osc~ 330",
                    "sig~ 0.3",
                ],
                &[
                    (3, 1, 0),
                    (2, 1, 0),
                    (1, 0, 0),
                    (5, 4, 0),
                    (7, 4, 1),
                    (6, 4, 1),
                    (4, 0, 1),
                    (2, 0, 1),
                ],
            ),
            // lop~ / hip~ / bp~ / clip~ / wrap~ / s~
            fanin_pd(
                &[
                    "dac~",
                    "lop~ 2000",
                    "hip~ 50",
                    "bp~ 800 4",
                    "clip~ -0.3 0.4",
                    "wrap~",
                    "osc~ 440",
                    "phasor~ 220",
                    "s~ q",
                    "r~ q",
                ],
                &[
                    (6, 1, 0),
                    (7, 1, 0),
                    (6, 2, 0),
                    (7, 2, 0),
                    (6, 3, 0),
                    (7, 3, 0),
                    (6, 4, 0),
                    (7, 4, 0),
                    (6, 5, 0),
                    (7, 5, 0),
                    (1, 0, 0),
                    (2, 0, 0),
                    (3, 8, 0),
                    (4, 8, 0),
                    (5, 8, 0),
                    (9, 0, 1),
                ],
            ),
        ];
        for pd in &pds {
            let p = pdparse::parse_patch(pd).unwrap();
            let r = build_module_from_graph(&ctx, "r", &p).expect("render lowers");
            let c = build_ctx_module_from_graph_seeded(&ctx, "c", &p, None).expect("ctx lowers");
            let a = jit_render_blocks(&r, 64, 3);
            let b = jit_ctx_render(&c, 64, 3, &[17, 64, 1, 100]);
            assert!(a.iter().any(|x| *x != 0.0), "silent render for\n{}", pd);
            assert_eq!(
                a.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                b.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                "ctx != render for\n{}",
                pd
            );
            let ir = r.print_to_string().to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2 violation `{}`", flag);
            }
        }
    }

    /// Unverified shapes are HARD ERRORS, never a silent drop (C6).
    #[test]
    fn fanin_unverified_shapes_are_errors() {
        let cases: Vec<(String, &str)> = vec![
            // `*~ 0` (hvcc deletes it with its connections) feeding a fan-in
            (
                fanin_pd(
                    &["dac~", "*~ 0", "osc~ 440", "osc~ 220"],
                    &[(2, 1, 0), (1, 0, 0), (3, 0, 0)],
                ),
                "`*~ 0`",
            ),
            // signal into the right inlet of a scalar-arg binop
            (
                fanin_pd(
                    &["dac~", "*~ 0.5", "osc~ 440", "osc~ 220"],
                    &[(2, 1, 0), (3, 1, 1), (1, 0, 0)],
                ),
                "scalar arg",
            ),
            // any edge into sig~ (control-only inlet)
            (
                fanin_pd(&["dac~", "sig~ 1", "osc~ 440"], &[(2, 1, 0), (1, 0, 0)]),
                "sig~ (node 1) inlet 0 is connected",
            ),
        ];
        for (pd, needle) in cases {
            let e = lower_err(&pd);
            assert!(
                e.contains(needle),
                "want `{}` in `{}` for\n{}",
                needle,
                e,
                pd
            );
        }
    }

    /// A single connection takes the unchanged path: no `+ 0`, no fold, the
    /// SAME IR as before (the 47-anchor .ll/.o cmp sweep vs 39631b0 is in
    /// harness/evidence/fanin-cycle25-native.txt); here: a 1-edge inlet emits NO fold add
    /// while a k-edge inlet emits exactly k - 1 (the fold), plus — since cycle 34
    /// (R27) — the ONE dac~ output accumulation `fadd s, 0.0` of the connected
    /// channel (inlet 1 is unconnected: no add there), nothing else. (test-osc's
    /// own byte-identity is `graph_walk_test_osc_matches_committed_wasm_ref`.)
    #[test]
    fn fanin_single_edge_ir_unchanged() {
        let ctx = Context::create();
        let objs = [
            "dac~",
            "phasor~ 100",
            "phasor~ 200",
            "phasor~ 300",
            "phasor~ 400",
        ];
        for k in 1..=4usize {
            let conns: Vec<(usize, usize, usize)> = (1..=k).rev().map(|s| (s, 0, 0)).collect();
            let ir = ir_body(&build_from_text(&ctx, "m", &fanin_pd(&objs, &conns)));
            assert_eq!(ir.matches(" = fadd float").count(), k, "k={}\n{}", k, ir);
            assert_eq!(ir.matches("%dac_l = fadd float").count(), 1, "k={}", k);
            assert_eq!(ir.matches("%dac_r = fadd").count(), 0, "k={}", k);
        }
    }

    /// MUTANT helper (cycle 34 tests): replace every use of the dac~ output
    /// accumulation `%dac_l` / `%dac_r` in function `f` by its operand 0 (the raw
    /// signal) and erase it, i.e. the pre-cycle-34 lowering `O = s`.
    fn strip_dac_accumulation(m: &Module, f: &str) -> usize {
        use inkwell::values::BasicValue;
        let func = m.get_function(f).expect("function");
        let mut n = 0;
        for bb in func.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(ins) = cur {
                cur = ins.get_next_instruction();
                let nm = ins.get_name().and_then(|c| c.to_str().ok()).unwrap_or("");
                if nm == "dac_l" || nm == "dac_r" {
                    let s = ins
                        .get_operand(0)
                        .and_then(|o| o.value())
                        .and_then(|v| v.as_instruction_value())
                        .expect("dac~ operand 0 is a runtime instruction");
                    ins.replace_all_uses_with(&s);
                    ins.erase_from_basic_block();
                    n += 1;
                }
            }
        }
        n
    }

    /// R27 (cycle 34): hvcc's dac~ is `__add~f(s, O)` with `O` zeroed per block
    /// (HLangDac.py:41-56, Heavy_NAME.cpp:230-233), so a channel stores `s + 0.0f`
    /// and an UNCONNECTED channel stores the zeroed buffer `+0.0`. A runtime
    /// `-0.0` (`phasor~ 0` -> `*~ -1` = `__neg~f`) into dac~ inlet 0 only: L is
    /// `+0.0` bit-exactly (0x00000000) and R (unconnected) `+0.0`, render AND ctx
    /// (partitioned); the R channel emits NO add. Discriminating: the MUTANT with
    /// the accumulation stripped stores `-0.0` (0x80000000) on L.
    #[test]
    fn dac_signed_zero_and_unconnected_channel() {
        let pd = fanin_pd(&["phasor~ 0", "*~ -1", "dac~"], &[(0, 1, 0), (1, 2, 0)]);
        let (bs, nblk) = (8, 3);
        for mutant in [false, true] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "z", &pd);
            let ir = ir_body(&m);
            assert_eq!(ir.matches("%dac_l = fadd float %").count(), 1, "{}", ir);
            assert!(!ir.contains("%dac_r"), "unconnected R: no add\n{}", ir);
            if mutant {
                assert_eq!(strip_dac_accumulation(&m, "pdlang_render"), 1);
            }
            let out = jit_render_blocks(&m, bs, nblk);
            let want_l = if mutant { 0x8000_0000u32 } else { 0 };
            for b in 0..nblk {
                for i in 0..bs {
                    let l = out[b * 2 * bs + i].to_bits();
                    let r = out[b * 2 * bs + bs + i].to_bits();
                    assert_eq!(l, want_l, "mutant={} L b{} i{}", mutant, b, i);
                    assert_eq!(r, 0, "mutant={} R b{} i{}", mutant, b, i);
                }
            }
            let cctx = Context::create();
            let cm = build_ctx_from_text(&cctx, &pd, &[]);
            let cir = ir_fn(&cm.print_to_string().to_string(), "pdlang_process").to_string();
            assert_eq!(cir.matches("%dac_l = fadd float %").count(), 1, "{}", cir);
            assert!(!cir.contains("%dac_r"), "{}", cir);
            if mutant {
                assert_eq!(strip_dac_accumulation(&cm, "pdlang_process"), 1);
            }
            let co = jit_ctx_render(&cm, bs, nblk, &[1, 5, 3]);
            for b in 0..nblk {
                for i in 0..bs {
                    assert_eq!(
                        co[b * 2 * bs + i].to_bits(),
                        want_l,
                        "ctx mutant={}",
                        mutant
                    );
                    assert_eq!(co[b * 2 * bs + bs + i].to_bits(), 0, "ctx R");
                }
            }
        }
    }

    /// R27 (cycle 34): the dac~ accumulation comes AFTER hvcc's fan-in fold
    /// (`cascade_expansion` folds the inlet's connections into ONE signal, which
    /// HLangDac's `__add~f` takes on inlet 0: `fold(c0..ck) + O`, never
    /// `((O + c0) + c1)..`). IR: the stored value is `%dac_l = fadd <last fold
    /// add>, 0.0` with the fold result as operand 0. Values: the f32 fold order
    /// is hvcc's connect order — `((1e8 + 1) + -1e8) + 0 = +0.0` vs `((1e8 +
    /// -1e8) + 1) + 0 = 1.0` — render AND ctx; and a fold of two `-0.0` edges
    /// (`-0 + -0 = -0`) stores `+0.0` on both channels.
    #[test]
    fn dac_fanin_fold_then_accumulate_in_hvcc_order() {
        // structure, on runtime sources (no constant folding)
        let ctx = Context::create();
        let pd = fanin_pd(
            &["dac~", "phasor~ 100", "phasor~ 200", "phasor~ 300"],
            &[(3, 0, 0), (1, 0, 0), (2, 0, 0)],
        );
        let ir = ir_body(&build_from_text(&ctx, "o", &pd));
        let folds: Vec<&str> = ir
            .lines()
            .map(str::trim)
            .filter(|l| l.contains(" = fadd float") && !l.starts_with("%dac_"))
            .collect();
        assert_eq!(folds.len(), 2, "{}", ir);
        let last = folds[1].split(" = ").next().unwrap();
        let dac = ir
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("%dac_l = fadd float"))
            .expect("dac_l");
        assert_eq!(
            dac,
            format!("%dac_l = fadd float {}, 0.000000e+00", last),
            "{}",
            ir
        );
        // values: hvcc's fold order, then + 0.0
        for (conns, want) in [
            (&[(1usize, 0usize, 0usize), (2, 0, 0), (3, 0, 0)], 0.0f32),
            (&[(1, 0, 0), (3, 0, 0), (2, 0, 0)], 1.0f32),
        ] {
            let pd = fanin_pd(&["dac~", "sig~ 1e8", "sig~ 1", "sig~ -1e8"], conns);
            let ctx = Context::create();
            let out = jit_render(&build_from_text(&ctx, "v", &pd), 4);
            let cctx = Context::create();
            let co = jit_ctx_render(&build_ctx_from_text(&cctx, &pd, &[]), 4, 2, &[3, 1]);
            for v in out[..4]
                .iter()
                .chain(co[..4].iter())
                .chain(co[8..12].iter())
            {
                assert_eq!(v.to_bits(), want.to_bits(), "{:?}", conns);
            }
        }
        // two -0.0 edges (sig~ -1 * sig~ 0 twice) into each channel -> +0.0
        let pd = fanin_pd(
            &["dac~", "sig~ -1", "sig~ 0", "*~", "*~"],
            &[
                (1, 3, 0),
                (2, 3, 1),
                (2, 4, 0),
                (1, 4, 1),
                (3, 0, 0),
                (4, 0, 0),
                (4, 0, 1),
                (3, 0, 1),
            ],
        );
        let ctx = Context::create();
        let out = jit_render(&build_from_text(&ctx, "nz", &pd), 4);
        let cctx = Context::create();
        let co = jit_ctx_render(&build_ctx_from_text(&cctx, &pd, &[]), 4, 1, &[4]);
        for v in out.iter().chain(co.iter()) {
            assert_eq!(v.to_bits(), 0, "two -0.0 edges -> +0.0");
        }
    }

    // ---- cycle 26 (R16): hvcc fma_replacement -> llvm.fma.f32 ----------------

    /// A patch from `(object, ...)` + `(src, outlet, dst, inlet)` lists.
    fn fma_pd(objs: &[String], conns: &[(usize, usize, usize, usize)]) -> String {
        let mut s = String::from("#N canvas 0 0 300 300 10;\n");
        for (i, o) in objs.iter().enumerate() {
            s.push_str(&format!("#X obj 10 {} {};\n", 10 + 30 * i, o));
        }
        for (a, b, c, d) in conns {
            s.push_str(&format!("#X connect {} {} {} {};\n", a, b, c, d));
        }
        s
    }

    fn fma_calls(ir: &str) -> usize {
        ir.matches("call float @llvm.fma.f32").count()
    }

    /// True iff the IR has an `fadd float` OTHER than the dac~ output
    /// accumulation (`%dac_l` / `%dac_r = fadd float <s>, 0.000000e+00`, R27).
    fn has_non_dac_fadd(ir: &str) -> bool {
        ir.lines().any(|l| {
            l.contains("fadd float")
                && !(l.trim_start().starts_with("%dac_l = fadd float")
                    || l.trim_start().starts_with("%dac_r = fadd float"))
        })
    }

    fn assert_no_fast_math(ir: &str, what: &str) {
        for flag in [
            " fast ", "reassoc", "contract", " afn ", " nnan ", " ninf ", " nsz ", " arcp ",
        ] {
            assert!(!ir.contains(flag), "C2: flag `{}` in {} IR", flag, what);
        }
    }

    /// Deterministic "hard" f32 triples: exact-residual cancellations
    /// (`c = -(a*b rounded)`, where the fused result is the non-zero rounding
    /// error and the unfused one is 0), ties, and LCG-random near-cancellations.
    fn hard_triples() -> Vec<(f32, f32, f32)> {
        let mut v = vec![
            // (1+2^-12)^2 = 1 + 2^-11 + 2^-24: the 2^-24 tie rounds away unfused.
            (
                f32::from_bits(0x3F80_0800),
                f32::from_bits(0x3F80_0800),
                -f32::from_bits(0x3F80_1000),
            ),
            (0.1, 10.0, -1.0),
            (1.0 / 3.0, 3.0, -1.0),
            (0.3, 220.0 / 48000.0, 0.7),
        ];
        let mut s: u32 = 0x1234_5678;
        let mut next = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            s
        };
        while v.len() < 24 {
            let a = f32::from_bits(0x3F00_0000 | (next() >> 9));
            let b = f32::from_bits(0x3E00_0000 | (next() >> 9));
            let p = a * b;
            let c = f32::from_bits((-p).to_bits().wrapping_add((next() % 5).wrapping_sub(2)));
            v.push((a, b, c));
        }
        v
    }

    /// Fused shape `sig~ a -> *~ (sig~ b) -> +~ <- sig~ c` and the scalar-arg
    /// shape `sig~ a -> *~ b -> +~ c`: JIT output bit-exact vs `f32::mul_add`
    /// (one rounding) on every hard triple, render AND ctx IR carry
    /// `llvm.fma.f32` with no fast-math flag; and the triples DISCRIMINATE (the
    /// two-rounding `a*b+c` differs on at least half of them).
    #[test]
    fn fma_fused_shape_is_bit_exact_mul_add() {
        let ctx = Context::create();
        let mut discriminating = 0;
        let triples = hard_triples();
        for (i, &(a, b, c)) in triples.iter().enumerate() {
            let two_sig = fma_pd(
                &[
                    format!("sig~ {:?}", a),
                    format!("sig~ {:?}", b),
                    "*~".into(),
                    format!("sig~ {:?}", c),
                    "+~".into(),
                    "dac~".into(),
                ],
                &[
                    (0, 0, 2, 0),
                    (1, 0, 2, 1),
                    (2, 0, 4, 0),
                    (3, 0, 4, 1),
                    (4, 0, 5, 0),
                ],
            );
            let scalar = fma_pd(
                &[
                    format!("sig~ {:?}", a),
                    format!("*~ {:?}", b),
                    format!("+~ {:?}", c),
                    "dac~".into(),
                ],
                &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
            );
            let want = a.mul_add(b, c);
            if (a * b + c).to_bits() != want.to_bits() {
                discriminating += 1;
            }
            for (what, pd) in [("two-signal", &two_sig), ("scalar", &scalar)] {
                let patch = pdparse::parse_patch(pd).unwrap();
                let m = build_module_from_graph(&ctx, "fma", &patch).unwrap();
                let ir = m.print_to_string().to_string();
                assert_eq!(fma_calls(&ir), 1, "{} #{}: one fused op\n{}", what, i, ir);
                assert!(
                    !ir.contains("fmul float"),
                    "{} #{}: no fmul left\n{}",
                    what,
                    i,
                    ir
                );
                assert!(
                    !has_non_dac_fadd(&ir),
                    "{} #{}: no fadd left (but the dac~ accumulation)\n{}",
                    what,
                    i,
                    ir
                );
                assert_no_fast_math(&ir, what);
                let cm = build_ctx_module_from_graph_seeded(&ctx, "fmac", &patch, None).unwrap();
                let cir = cm.print_to_string().to_string();
                assert_eq!(fma_calls(&cir), 1, "ctx {} #{}", what, i);
                assert_no_fast_math(&cir, "ctx");
                let out = jit_render(&m, 4);
                for (k, x) in out.iter().take(4).enumerate() {
                    assert_eq!(
                        x.to_bits(),
                        want.to_bits(),
                        "{} #{} sample {}: fma({:?},{:?},{:?}) = {:?}, got {:?}",
                        what,
                        i,
                        k,
                        a,
                        b,
                        c,
                        want,
                        x
                    );
                }
            }
        }
        assert!(
            discriminating * 2 >= triples.len(),
            "hard triples must separate fused from unfused ({} of {})",
            discriminating,
            triples.len()
        );
    }

    /// Non-fusing shapes keep plain fmul + fadd/fsub (hvcc builds no `__fma~f`):
    /// `*~` fan-out 2, `*~` into the `-~` RIGHT inlet, `*~ -1` (`__neg~f`), a
    /// `*~` straight into dac~, and `*~` into the `-~` LEFT inlet (`__fms~f`,
    /// HV_SIMD_NONE `(a*b)-c`, two roundings = fmul + fsub).
    #[test]
    fn fma_non_fusing_shapes_keep_fmul() {
        let ctx = Context::create();
        let s = |x: &str| x.to_string();
        let cases: Vec<(&str, String, &str)> = vec![
            (
                "fan-out",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ 0.3"),
                        s("sig~ 0.7"),
                        s("+~"),
                        s("dac~"),
                    ],
                    &[
                        (0, 0, 1, 0),
                        (1, 0, 3, 0),
                        (2, 0, 3, 1),
                        (3, 0, 4, 0),
                        (1, 0, 4, 1),
                    ],
                ),
                "fadd float",
            ),
            (
                "sub-right",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ 0.3"),
                        s("sig~ 0.7"),
                        s("-~"),
                        s("dac~"),
                    ],
                    &[(0, 0, 1, 0), (1, 0, 3, 1), (2, 0, 3, 0), (3, 0, 4, 0)],
                ),
                "fsub float",
            ),
            (
                "sub-left-fms",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ 0.3"),
                        s("sig~ 0.7"),
                        s("-~"),
                        s("dac~"),
                    ],
                    &[(0, 0, 1, 0), (1, 0, 3, 0), (2, 0, 3, 1), (3, 0, 4, 0)],
                ),
                "fsub float",
            ),
            (
                "neg1",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ -1"),
                        s("sig~ 0.7"),
                        s("+~"),
                        s("dac~"),
                    ],
                    &[(0, 0, 1, 0), (1, 0, 3, 0), (2, 0, 3, 1), (3, 0, 4, 0)],
                ),
                "fadd float",
            ),
            (
                "into-dac",
                fma_pd(
                    &[s("phasor~ 220"), s("*~ 0.3"), s("dac~")],
                    &[(0, 0, 1, 0), (1, 0, 2, 0), (1, 0, 2, 1)],
                ),
                "fmul float",
            ),
        ];
        for (what, pd, op) in &cases {
            let patch = pdparse::parse_patch(pd).unwrap();
            let ir = build_module_from_graph(&ctx, "nf", &patch)
                .unwrap()
                .print_to_string()
                .to_string();
            assert_eq!(fma_calls(&ir), 0, "{}: must not fuse\n{}", what, ir);
            assert!(ir.contains("fmul float"), "{}: fmul kept\n{}", what, ir);
            assert!(ir.contains(op), "{}: `{}` kept\n{}", what, op, ir);
            assert_no_fast_math(&ir, what);
        }
        // The fms value really is the two-rounding (a*b)-c (hvcc HV_SIMD_NONE).
        let (a, b, c) = hard_triples()[0];
        let pd = fma_pd(
            &[
                format!("sig~ {:?}", a),
                format!("*~ {:?}", b),
                format!("-~ {:?}", -c),
                "dac~".into(),
            ],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
        );
        let m = build_module_from_graph(&ctx, "fms", &pdparse::parse_patch(&pd).unwrap()).unwrap();
        let out = jit_render(&m, 2);
        assert_eq!(out[0].to_bits(), (a * b - (-c)).to_bits());
        assert_ne!(
            out[0].to_bits(),
            a.mul_add(b, c).to_bits(),
            "fms is NOT fused"
        );
    }

    /// Two fusable `*~` into ONE `+~`: hvcc fuses the lower node index (object
    /// dict = file order) and the other stays an fmul feeding the fma's third
    /// input — for the mul on either inlet.
    #[test]
    fn fma_two_candidates_lower_index_wins() {
        let ctx = Context::create();
        let (a1, b1, _) = hard_triples()[0];
        let (a2, b2) = (f32::from_bits(0x3F80_0800), -f32::from_bits(0x3F80_1000));
        let want = a1.mul_add(b1, a2 * b2);
        let other = a2.mul_add(b2, a1 * b1);
        assert_ne!(
            want.to_bits(),
            other.to_bits(),
            "test values must discriminate"
        );
        for lo_inlet in [0usize, 1] {
            let pd = fma_pd(
                &[
                    format!("sig~ {:?}", a1),
                    format!("*~ {:?}", b1),
                    format!("sig~ {:?}", a2),
                    format!("*~ {:?}", b2),
                    "+~".into(),
                    "dac~".into(),
                ],
                &[
                    (0, 0, 1, 0),
                    (2, 0, 3, 0),
                    (1, 0, 4, lo_inlet),
                    (3, 0, 4, 1 - lo_inlet),
                    (4, 0, 5, 0),
                ],
            );
            let m =
                build_module_from_graph(&ctx, "two", &pdparse::parse_patch(&pd).unwrap()).unwrap();
            let ir = m.print_to_string().to_string();
            assert_eq!(fma_calls(&ir), 1, "{}", ir);
            assert_eq!(
                jit_render(&m, 2)[0].to_bits(),
                want.to_bits(),
                "inlet {}",
                lo_inlet
            );
        }
    }

    /// A `*~` into a 3-edge dac~ fan-in fuses into its cascade `__add~f`, and a
    /// chain fuses each stage (an fma feeding a later fusable add, and a `*~`
    /// fed by an fma).
    #[test]
    fn fma_fanin_and_chain() {
        let ctx = Context::create();
        let s = |x: &str| x.to_string();
        let fanin = fma_pd(
            &[
                s("sig~ 0.1"),
                s("*~ 0.3"),
                s("sig~ 0.7"),
                s("sig~ 0.125"),
                s("dac~"),
            ],
            &[(0, 0, 1, 0), (1, 0, 4, 0), (2, 0, 4, 0), (3, 0, 4, 0)],
        );
        let ir = build_from_text(&ctx, "fi", &fanin)
            .print_to_string()
            .to_string();
        assert_eq!(fma_calls(&ir), 1, "{}", ir);
        let chain = fma_pd(
            &[
                s("sig~ 0.1"),
                s("*~ 0.3"),
                s("sig~ 0.7"),
                s("+~"),
                s("*~ 0.9"),
                s("+~ 0.05"),
                s("dac~"),
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 3, 0),
                (2, 0, 3, 1),
                (3, 0, 4, 0),
                (4, 0, 5, 0),
                (5, 0, 6, 0),
            ],
        );
        let m = build_from_text(&ctx, "ch", &chain);
        let ir = m.print_to_string().to_string();
        assert_eq!(fma_calls(&ir), 2, "{}", ir);
        assert!(
            !ir.contains("fmul float") && !has_non_dac_fadd(&ir),
            "{}",
            ir
        );
        let first = 0.1f32.mul_add(0.3, 0.7);
        assert_eq!(
            jit_render(&m, 2)[0].to_bits(),
            first.mul_add(0.9, 0.05).to_bits()
        );
    }

    /// Shapes whose hvcc rewrite was NOT verified are hard errors (C6): a `*~`
    /// into an identity pass-through `+~ 0` (hvcc re-routes the connection
    /// before fma_replacement).
    #[test]
    fn fma_unverified_shape_is_error() {
        let ctx = Context::create();
        let s = |x: &str| x.to_string();
        let pd = fma_pd(
            &[
                s("sig~ 0.1"),
                s("*~ 0.3"),
                s("+~ 0"),
                s("sig~ 0.7"),
                s("+~"),
                s("dac~"),
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 2, 0),
                (2, 0, 4, 0),
                (3, 0, 4, 1),
                (4, 0, 5, 0),
            ],
        );
        let err = build_module_from_graph(&ctx, "e", &pdparse::parse_patch(&pd).unwrap())
            .expect_err("must be a hard error");
        assert!(err.contains("pass-through"), "{}", err);
    }

    // ============ cycle 27: abs~ / exp~ / q8_sqrt~ + cos~ composite ============

    /// `<src> -> <obj> -> dac~` (both inlets).
    /// The parsed `sig~ k` constant is `k` itself, sign of zero included (read
    /// from the PARSE, since the dac~ accumulation (R27) stores `-0.0` as
    /// `+0.0`), and the `sig~ k -> *~ 1 -> dac~` render `id` is hvcc's `k + 0.0f`.
    fn assert_sig_round_trip(id: &[f32], k: f32) {
        let p = pdparse::parse_patch(&unop_pd(&format!("sig~ {:e}", k), "*~ 1")).unwrap();
        let a = p
            .nodes
            .iter()
            .find(|n| n.name == "sig~")
            .and_then(|n| n.args.first())
            .and_then(|a| a.as_num())
            .expect("sig~ arg");
        assert_eq!((a as f32).to_bits(), k.to_bits(), "sig~ {:e} parse", k);
        assert_eq!(
            id[0].to_bits(),
            (std::hint::black_box(k) + 0.0).to_bits(),
            "sig~ {:e} round-trip (k + 0.0f)",
            k
        );
    }

    /// Cycle 57 (w1-cyclone2, D-OP1): every cyclone transcendental op is ONE `nobuiltin` call to
    /// the libm float function hvcc's HV_SIMD_NONE C calls (HvUtils.h:238-250), never an LLVM
    /// math intrinsic and never vanilla cos~'s polynomial; asin~ / acos~ / acosh~ / atanh~ add
    /// `__bitsafe~f` as `fabs(x) < inf ? x : 0` (fcmp olt + select, no call).
    #[test]
    fn cyclone_trig_libm_calls_ir_shape() {
        for (obj, f, safe) in [
            ("cyclone/sinx~", "sinf", false),
            ("cosx~", "cosf", false),
            ("cyclone/tanx~", "tanf", false),
            ("cyclone/asin~", "asinf", true),
            ("acos~", "acosf", true),
            ("cyclone/atan~", "atanf", false),
            ("sinh~", "sinhf", false),
            ("cyclone/cosh~", "coshf", false),
            ("tanh~", "tanhf", false),
            ("cyclone/asinh~", "asinhf", false),
            ("cyclone/acosh~", "acoshf", true),
            ("atanh~", "atanhf", true),
        ] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "tr", &unop_pd("sig~ 0.25", obj));
            assert!(m.verify().is_ok(), "{obj}: {:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert!(
                ir.contains(&format!("declare float @{f}(float)")),
                "{obj}\n{ir}"
            );
            let calls: Vec<&str> = ir
                .lines()
                .filter(|l| l.contains(&format!("= call float @{f}(")))
                .collect();
            assert_eq!(calls.len(), 1, "{obj}\n{ir}");
            let attr = calls[0].rsplit(' ').next().unwrap();
            assert!(
                ir.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                "{obj}\n{ir}"
            );
            assert!(
                !ir.contains("@llvm.sin") && !ir.contains("@llvm.cos"),
                "{obj}\n{ir}"
            );
            assert_eq!(ir.contains("fcmp olt float"), safe, "{obj} bitsafe\n{ir}");
            // no polynomial: no fma at all (sig~ -> op -> dac~)
            assert!(!ir.contains("call float @llvm.fma.f32("), "{obj}\n{ir}");
        }
    }

    /// Cycle 57: `atan2~` = ONE `atan2f(inlet 0, inlet 1)`; `cartopol~` = hvcc's generated C
    /// `im*im`, `fmaf(re, re, t)` (one llvm.fma.f32), `sqrt`, `atan2f(im, re)`; `poltocar~` =
    /// `a * cosf(p)`, `a * sinf(p)` (no fma).
    #[test]
    fn cyclone_atan2_cartopol_poltocar_ir_shape() {
        let two = |obj: &str| {
            format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ -3;\n#X obj 0 0 sig~ 4;\n#X obj 0 0 {obj};\n\
                 #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
                 #X connect 2 {} 3 1;\n",
                if obj.contains("atan2") { 0 } else { 1 }
            )
        };
        for (obj, want) in [
            (
                "cyclone/atan2~",
                &[("@atan2f(", 1), ("@llvm.fma.f32(", 0)][..],
            ),
            (
                "cyclone/cartopol~",
                &[
                    ("@atan2f(", 1),
                    ("@llvm.fma.f32(", 1),
                    ("@llvm.sqrt.f32(", 1),
                ][..],
            ),
            (
                "cyclone/poltocar~",
                &[("@cosf(", 1), ("@sinf(", 1), ("@llvm.fma.f32(", 0)][..],
            ),
        ] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "tr2", &two(obj));
            assert!(m.verify().is_ok(), "{obj}: {:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for (pat, n) in want {
                assert_eq!(
                    ir.matches(&format!("call float {pat}")).count(),
                    *n,
                    "{obj} {pat}\n{ir}"
                );
            }
        }
    }

    /// Cycle 57: the shapes pdlang refuses for the transcendental classes, each positioned and
    /// naming its cause (r57_01, r57_02; hvcc accepts both).
    #[test]
    fn cyclone_trig_refusals() {
        let err = |pd: &str| {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).unwrap();
            let r = build_module_from_graph(&ctx, "e", &patch).map(|_| ());
            match r {
                Ok(()) => panic!("must be refused"),
                Err(e) => e,
            }
        };
        let e = err(&unop_pd("sig~ 1", "cyclone/sinx~ 3"));
        assert!(
            e.contains("`cyclone/sinx~` (node 1) has creation args"),
            "{e}"
        );
        let e = err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 atan2~;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert!(
            e.contains("`atan2~` (node 1) has no signal into inlet 1"),
            "{e}"
        );
        let e = err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 sinx~;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        );
        assert!(e.contains("`sinx~` (node 1) inlet 1 is connected"), "{e}");
        let e = err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 cyclone/atan~;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n",
        );
        assert!(
            e.contains("`cyclone/atan~` (node 1) outlet 1 is connected"),
            "{e}"
        );
    }

    fn unop_pd(src: &str, obj: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 {};\n\
             #X obj 23 51 {};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            src, obj
        )
    }

    /// hvcc's cos~.pd body op-for-op (generated C, evidence section 1), with
    /// `mul_add` exactly where hvcc's `fma_replacement` fuses (x5 and x9 terms).
    #[allow(clippy::approx_constant)]
    fn hvcc_cos_ref(input: f32, c5: f32) -> f32 {
        let w = input - input.floor();
        let x = ((w - 0.5).abs() - 0.25) * 6.28319_f32;
        let x2 = x * x;
        let x3 = x * x2;
        let x5 = x3 * x2;
        let x7 = x5 * x2;
        let x9 = x7 * x2;
        let s1 = x - x3 * 0.166667_f32;
        let s2 = x5.mul_add(c5, s1);
        let s3 = s2 - x7 * 0.000198413_f32;
        x9.mul_add(2.75573e-06_f32, s3)
    }

    /// Each new object emits its intrinsic (= hvcc's HV_SIMD_NONE libm call) and
    /// NO fast-math flag (C2); cos~ of a constant has exactly hvcc's 2 fmas.
    #[test]
    fn unops_emit_intrinsic_no_fast_math() {
        for (obj, intr) in [
            ("abs~", "@llvm.fabs.f32("),
            ("exp~", "@llvm.exp.f32("),
            ("q8_sqrt~", "@llvm.sqrt.f32("),
            ("cos~", "@llvm.floor.f32("),
        ] {
            let ctx = Context::create();
            let ir = build_from_text(&ctx, "u", &unop_pd("sig~ 0.3", obj))
                .print_to_string()
                .to_string();
            assert!(
                ir.lines()
                    .any(|l| l.contains("= call float") && l.contains(intr)),
                "{} must call {}:\n{}",
                obj,
                intr,
                ir
            );
            for flag in [
                " fast ",
                " reassoc ",
                " nnan ",
                " ninf ",
                " nsz ",
                " arcp ",
                " contract ",
                " afn ",
            ] {
                assert!(
                    !ir.contains(flag),
                    "{}: fast-math flag `{}`:\n{}",
                    obj,
                    flag,
                    ir
                );
            }
            let fmas = ir.matches("call float @llvm.fma.f32(").count();
            let want = if obj == "cos~" { 2 } else { 0 };
            assert_eq!(fmas, want, "{}: fma count (hvcc __hv_fma_f)\n{}", obj, ir);
            if obj == "cos~" {
                assert_eq!(
                    ir.matches("call float @llvm.fabs.f32(").count(),
                    1,
                    "{}",
                    ir
                );
            }
        }
    }

    /// JIT values bit-exact vs Rust's `f32::abs` / `f32::sqrt` / libm `expf`
    /// (`f32::exp`) on edge inputs, incl. -0.0, a denormal, overflow/underflow,
    /// and sqrt of a negative -> the same NaN bits hvcc's `sqrtf` gives.
    #[test]
    fn unops_jit_bit_exact_on_edges() {
        let ks: [f32; 14] = [
            0.0, -0.0, 1.0e-40, -1.0e-40, 0.5, -0.5, 1.0, -2.0, 3.75, -7.25, 88.0, 89.0, -104.0,
            1.0e30,
        ];
        for k in ks {
            for (obj, want) in [
                ("abs~", k.abs()),
                ("exp~", std::hint::black_box(k).exp()),
                ("q8_sqrt~", std::hint::black_box(k).sqrt()),
            ] {
                let ctx = Context::create();
                let m = build_from_text(&ctx, "e", &unop_pd(&format!("sig~ {:e}", k), obj));
                let out = jit_render(&m, 4);
                // the parsed constant must be k itself (else the test is vacuous)
                let ctx2 = Context::create();
                let id = jit_render(
                    &build_from_text(&ctx2, "i", &unop_pd(&format!("sig~ {:e}", k), "*~ 1")),
                    1,
                );
                assert_sig_round_trip(&id, k);
                // hvcc's dac~ stores `y + 0.0f` (R27): -0.0 -> +0.0.
                let want = std::hint::black_box(want) + 0.0;
                for v in &out {
                    assert_eq!(
                        v.to_bits(),
                        want.to_bits(),
                        "{} of {:e}: {} vs {}",
                        obj,
                        k,
                        v,
                        want
                    );
                }
            }
        }
        // the named NaN case
        let ctx = Context::create();
        let v = jit_render(
            &build_from_text(&ctx, "n", &unop_pd("sig~ -2", "q8_sqrt~")),
            1,
        )[0];
        assert!(v.is_nan());
    }

    /// cos~ JIT == the op-for-op hvcc reference on a phasor~ ramp AND on
    /// out-of-[0,1) constants (wrap~ inside), bit-exact; perturbing the x5
    /// constant by 1 ulp in the reference is detected (the test discriminates).
    #[test]
    fn cos_jit_matches_hvcc_body() {
        let (bs, nblk) = (64, 8);
        let ctx = Context::create();
        let ramp = jit_render_blocks(
            &build_from_text(&ctx, "p", &unop_pd("phasor~ 441", "*~ 1")),
            bs,
            nblk,
        );
        let ctx = Context::create();
        let cos = jit_render_blocks(
            &build_from_text(&ctx, "c", &unop_pd("phasor~ 441", "cos~")),
            bs,
            nblk,
        );
        assert_eq!(ramp.len(), cos.len());
        let c5 = 0.00833333_f32;
        let c5_bad = f32::from_bits(c5.to_bits() + 1);
        let mut differs = 0;
        for (i, (&p, &c)) in ramp.iter().zip(cos.iter()).enumerate() {
            assert_eq!(
                c.to_bits(),
                hvcc_cos_ref(p, c5).to_bits(),
                "sample {} in {}",
                i,
                p
            );
            if hvcc_cos_ref(p, c5_bad).to_bits() != c.to_bits() {
                differs += 1;
            }
        }
        assert!(
            differs > 0,
            "1-ulp perturbed reference must differ somewhere"
        );
        for k in [
            -3.3_f32, -0.25, 0.0, 0.125, 0.5, 0.75, 1.9, 1234.567, -1.0e6,
        ] {
            let ctx = Context::create();
            let v = jit_render(
                &build_from_text(&ctx, "k", &unop_pd(&format!("sig~ {:e}", k), "cos~")),
                2,
            );
            assert_eq!(
                v[0].to_bits(),
                hvcc_cos_ref(k, c5).to_bits(),
                "cos~ of {}",
                k
            );
            if k.abs() < 10.0 {
                // sanity only (f32 2*pi*k is meaningless for huge |k|)
                assert!(
                    (v[0] - (2.0 * std::f32::consts::PI * k).cos()).abs() < 1.0e-3,
                    "{}",
                    k
                );
            }
        }
    }

    /// Fan-in into the new inlets (cycle 25 cascade) works: abs~ of two sig~
    /// sums |a + b|; a `*~` in a cos~ inlet fan-in fuses into the cascade add
    /// exactly as hvcc does (generated C: 2 + 1 `__hv_fma_f`).
    #[test]
    fn unops_fanin() {
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 23 21 sig~ 0.3;\n\
                  #X obj 90 21 sig~ -1.1;\n\
                  #X obj 23 51 abs~;\n\
                  #X obj 23 81 dac~;\n\
                  #X connect 0 0 2 0;\n\
                  #X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n\
                  #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let v = jit_render(&build_from_text(&ctx, "f", pd), 2)[0];
        assert_eq!(v.to_bits(), (0.3_f32 + -1.1_f32).abs().to_bits());
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 23 21 sig~ 0.3;\n\
                  #X obj 90 21 sig~ 0.7;\n\
                  #X obj 90 41 *~ 0.3;\n\
                  #X obj 23 51 cos~;\n\
                  #X obj 23 81 dac~;\n\
                  #X connect 0 0 3 0;\n\
                  #X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n\
                  #X connect 3 0 4 0;\n\
                  #X connect 3 0 4 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "g", pd);
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 3, "{}", ir);
        let v = jit_render(&m, 2)[0];
        let input = 0.7_f32.mul_add(0.3, 0.3);
        assert_eq!(v.to_bits(), hvcc_cos_ref(input, 0.00833333).to_bits());
    }

    /// Unverified shapes are hard errors (C6): an edge into a non-existent
    /// inlet, and no input at all. Creation args are ignored (hvcc parity,
    /// measured: `abs~ 5` / `cos~ 3` render identically to the bare object).
    #[test]
    fn unops_hard_errors_and_args_ignored() {
        for obj in ["abs~", "exp~", "q8_sqrt~", "cos~"] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X obj 120 21 sig~ 0.1;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 3 0 1 1;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                obj
            );
            let ctx = Context::create();
            let err = build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&pd).unwrap())
                .expect_err("edge into inlet 1 must be a hard error");
            assert!(err.contains(obj) && err.contains("inlet 1"), "{}", err);
            let none = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 0 0 1 1;\n",
                obj
            );
            assert!(
                build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&none).unwrap()).is_err()
            );
            let plain = build_from_text(&ctx, "a", &unop_pd("sig~ 0.3", obj))
                .print_to_string()
                .to_string();
            let with = build_from_text(&ctx, "a", &unop_pd("sig~ 0.3", &format!("{} 5", obj)))
                .print_to_string()
                .to_string();
            assert_eq!(plain, with, "{} 5 must lower like {}", obj, obj);
        }
    }

    // ============ cycle 28: sqrt~ + rpole~ / rzero~ / rzero_rev~ ============

    /// hvcc's sqrt~ HV_SIMD_NONE op-for-op: `__hv_gt_f(x, 0)` (1.0 / 0.0),
    /// `__hv_sqrt_f` (sqrtf), `__hv_and_f` (`gt == 0 || s == 0 ? 0 : gt == 1 ? s`).
    fn hvcc_sqrt_ref(x: f32) -> f32 {
        let gt = if x > 0.0 { 1.0_f32 } else { 0.0 };
        let s = std::hint::black_box(x).sqrt();
        if gt == 0.0 || s == 0.0 {
            0.0
        } else {
            assert_eq!(gt, 1.0);
            s
        }
    }

    /// `osc~ 440 -> <obj> (inlet 1 = osc~ 3 -> *~ 0.4 -> +~ 0.5) -> dac~`, or no coef.
    fn rfilt_pd(obj: &str, with_coef: bool) -> String {
        let mut s = String::from("#N canvas 0 0 300 200 10;\n#X obj 23 21 osc~ 440;\n");
        s += &format!("#X obj 23 51 {};\n#X obj 23 81 dac~;\n", obj);
        if with_coef {
            s += "#X obj 120 21 osc~ 3;\n#X obj 120 41 *~ 0.4;\n#X obj 120 61 +~ 0.5;\n";
            s += "#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
            s += "#X connect 5 0 1 1;\n";
        } else {
            s += "#X connect 0 0 1 0;\n";
        }
        s += "#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        s
    }

    /// The IR of each new object has hvcc's ops and no fast-math flag (C2):
    /// sqrt~ = fcmp ogt + llvm.sqrt.f32 + select (no fma, not a bitwise and);
    /// rpole~ = fmul by -1 (`__hv_neg_f`) + fmul + fsub on its own cell;
    /// rzero~ / rzero_rev~ = delay cell + fmul + fsub.
    #[test]
    fn sqrt_rfilt_emit_expected_ops_no_fast_math() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "s", &unop_pd("osc~ 440", "sqrt~"))
            .print_to_string()
            .to_string();
        assert!(ir.contains("fcmp ogt float"), "{}", ir);
        assert!(ir.contains("call float @llvm.sqrt.f32("), "{}", ir);
        assert!(ir.contains("select i1 %sqrt_keep"), "{}", ir);
        assert!(
            !ir.contains("bitcast float"),
            "NONE path is a select: {}",
            ir
        );
        // osc~ 440 alone carries hvcc's 2 fmas; sqrt~ adds none.
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 2, "{}", ir);
        assert_no_fast_math(&ir, "sqrt~");
        for obj in ["rpole~", "rzero~", "rzero_rev~"] {
            let ctx = Context::create();
            let ir = build_from_text(&ctx, "f", &rfilt_pd(obj, true))
                .print_to_string()
                .to_string();
            if obj == "rpole~" {
                assert!(ir.contains("%rpole_b = fmul float"), "{}", ir);
                assert!(ir.contains("-1.000000e+00"), "rpole~ neg: {}", ir);
                assert!(ir.contains("%rpole_y = fsub float"), "{}", ir);
            } else {
                assert!(ir.contains("%rzero_p = fmul float"), "{}", ir);
                assert!(ir.contains("%rzero_z = fsub float"), "{}", ir);
            }
            // 2 per osc~ (x2) + the coefficient's *~ 0.4 -> +~ 0.5 = 5, as hvcc.
            assert_eq!(
                ir.matches("call float @llvm.fma.f32(").count(),
                5,
                "{}: {}",
                obj,
                ir
            );
            assert_no_fast_math(&ir, obj);
        }
    }

    /// sqrt~ JIT is bit-exact vs the op-for-op hvcc reference on -1, -0.0, 0.0,
    /// +-denormal, 4, 1e30, +inf (sig~ 1e39 overflows f32) and NaN (from
    /// `q8_sqrt~` of -2): every input <= 0 or NaN gives +0.0, never NaN.
    #[test]
    fn sqrt_masked_jit_bit_exact_on_edges() {
        let ks: [f32; 9] = [-1.0, -0.0, 0.0, 1.0e-40, -1.0e-40, 4.0, 2.0, 1.0e30, 0.25];
        for k in ks {
            let ctx = Context::create();
            let v = jit_render(
                &build_from_text(&ctx, "q", &unop_pd(&format!("sig~ {:e}", k), "sqrt~")),
                2,
            );
            let ctx2 = Context::create();
            let id = jit_render(
                &build_from_text(&ctx2, "i", &unop_pd(&format!("sig~ {:e}", k), "*~ 1")),
                1,
            );
            assert_sig_round_trip(&id, k);
            for x in &v {
                assert_eq!(x.to_bits(), hvcc_sqrt_ref(k).to_bits(), "sqrt~ of {:e}", k);
            }
        }
        assert_eq!(hvcc_sqrt_ref(-0.0).to_bits(), 0.0_f32.to_bits());
        let ctx = Context::create();
        let v = jit_render(
            &build_from_text(&ctx, "i", &unop_pd("sig~ 1e39", "sqrt~")),
            1,
        )[0];
        assert_eq!(v.to_bits(), f32::INFINITY.to_bits());
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 23 21 sig~ -2;\n\
                  #X obj 23 41 q8_sqrt~;\n\
                  #X obj 23 61 sqrt~;\n\
                  #X obj 23 81 dac~;\n\
                  #X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n\
                  #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let v = jit_render(&build_from_text(&ctx, "n", pd), 1)[0];
        assert_eq!(v.to_bits(), 0.0_f32.to_bits());
        assert_eq!(hvcc_sqrt_ref(f32::NAN).to_bits(), 0.0_f32.to_bits());
    }

    /// The three filters with a time-varying coefficient over 4 blocks (state
    /// carries across blocks) are bit-exact vs a Rust op-for-op mirror of hvcc,
    /// render AND ctx (irregular partition); a per-block state reset is
    /// detected (the test discriminates). Unconnected coefficient = hvcc's
    /// generated C: rpole~ = x - 0*ym, rzero~ = x, rzero_rev~ = x delayed.
    // `ai * -1.0` deliberately mirrors hvcc's `__hv_neg_f` (`bIn * -1.0f`).
    #[allow(clippy::neg_multiply)]
    #[test]
    fn rfilt_jit_match_hvcc_across_blocks() {
        let (bs, nblk) = (64, 4);
        let left = |v: &[f32]| -> Vec<f32> {
            (0..nblk)
                .flat_map(|b| v[2 * b * bs..2 * b * bs + bs].to_vec())
                .collect()
        };
        let ctx = Context::create();
        let x = left(&jit_render_blocks(
            &build_from_text(&ctx, "x", &unop_pd("osc~ 440", "*~ 1")),
            bs,
            nblk,
        ));
        let coef_pd = "#N canvas 0 0 300 200 10;\n\
                       #X obj 120 21 osc~ 3;\n\
                       #X obj 120 41 *~ 0.4;\n\
                       #X obj 120 61 +~ 0.5;\n\
                       #X obj 23 81 dac~;\n\
                       #X connect 0 0 1 0;\n\
                       #X connect 1 0 2 0;\n\
                       #X connect 2 0 3 0;\n\
                       #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let a = left(&jit_render_blocks(
            &build_from_text(&ctx, "a", coef_pd),
            bs,
            nblk,
        ));
        assert!(a.iter().any(|v| *v != a[0]), "coefficient must vary");
        let refs = |obj: &str, reset: bool| -> Vec<f32> {
            let mut st = 0.0_f32;
            (0..x.len())
                .map(|i| {
                    if reset && i % bs == 0 {
                        st = 0.0;
                    }
                    let (xi, ai) = (x[i], a[i]);
                    match obj {
                        "rpole~" => {
                            let b = ai * -1.0;
                            let y = xi - b * st;
                            st = y;
                            y
                        }
                        "rzero~" => {
                            let d = st;
                            st = xi;
                            xi - d * ai
                        }
                        _ => {
                            let d = st;
                            st = xi;
                            d - xi * ai
                        }
                    }
                })
                .collect()
        };
        for obj in ["rpole~", "rzero~", "rzero_rev~"] {
            let pd = rfilt_pd(obj, true);
            let ctx = Context::create();
            let r = jit_render_blocks(&build_from_text(&ctx, "r", &pd), bs, nblk);
            let ctx = Context::create();
            let c = jit_ctx_render(
                &build_ctx_from_text(&ctx, &pd, &[]),
                bs,
                nblk,
                &[1, 7, 64, 13],
            );
            let (want, bad) = (refs(obj, false), refs(obj, true));
            let got = left(&r);
            for i in 0..got.len() {
                assert_eq!(got[i].to_bits(), want[i].to_bits(), "{} sample {}", obj, i);
            }
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                c.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "{}: ctx (partition 1,7,64,13) != render",
                obj
            );
            assert!(
                got.iter()
                    .zip(&bad)
                    .any(|(g, b)| g.to_bits() != b.to_bits()),
                "{}: per-block reset must be detected",
                obj
            );
        }
        for obj in ["rpole~", "rzero~", "rzero_rev~"] {
            let ctx = Context::create();
            let got = left(&jit_render_blocks(
                &build_from_text(&ctx, "u", &rfilt_pd(obj, false)),
                bs,
                nblk,
            ));
            for i in 0..got.len() {
                let want = match (obj, i) {
                    ("rzero_rev~", 0) => 0.0,
                    ("rzero_rev~", _) => x[i - 1],
                    _ => x[i],
                };
                assert_eq!(
                    got[i].to_bits(),
                    want.to_bits(),
                    "{} (no coef) sample {}",
                    obj,
                    i
                );
            }
        }
    }

    /// Unverified shapes are hard errors (C6): sqrt~ inlet 1, a filter's inlet
    /// 2, no input. Creation args are ignored (hvcc measured: `rpole~ 0.9` with
    /// nothing on inlet 1 renders like `rpole~`).
    #[test]
    fn sqrt_rfilt_hard_errors_and_args_ignored() {
        for (obj, bad_inlet) in [
            ("sqrt~", 1),
            ("rpole~", 2),
            ("rzero~", 2),
            ("rzero_rev~", 2),
        ] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X obj 120 21 sig~ 0.1;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 3 0 1 {};\n\
                 #X connect 1 0 2 0;\n",
                obj, bad_inlet
            );
            let ctx = Context::create();
            let err = build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&pd).unwrap())
                .expect_err("edge into an out-of-range inlet must be a hard error");
            assert!(
                err.contains(obj) && err.contains(&format!("inlet {}", bad_inlet)),
                "{}",
                err
            );
            let none = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n",
                obj
            );
            assert!(
                build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&none).unwrap()).is_err()
            );
            let plain = build_from_text(&ctx, "a", &rfilt_pd(obj, false))
                .print_to_string()
                .to_string();
            let with = build_from_text(&ctx, "a", &rfilt_pd(&format!("{} 0.9", obj), false))
                .print_to_string()
                .to_string();
            assert_eq!(plain, with, "{} 0.9 must lower like {}", obj, obj);
        }
    }

    // ===== cycle 31: biquad~ + cpole~ / czero~ / czero_rev~ (signal-only) =====

    /// Left channel of a block-major render, as one stream.
    fn left_of(v: &[f32], bs: usize, nblk: usize) -> Vec<f32> {
        (0..nblk)
            .flat_map(|b| v[2 * b * bs..2 * b * bs + bs].to_vec())
            .collect()
    }

    /// Right channel of a block-major render, as one stream.
    fn right_of(v: &[f32], bs: usize, nblk: usize) -> Vec<f32> {
        (0..nblk)
            .flat_map(|b| v[2 * b * bs + bs..2 * b * bs + 2 * bs].to_vec())
            .collect()
    }

    /// The per-sample stream of `src` (one object line) as pdlang renders it
    /// through `*~ 1` (an exact identity).
    fn stream(src: &str, bs: usize, nblk: usize) -> Vec<f32> {
        let ctx = Context::create();
        let v = jit_render_blocks(&build_from_text(&ctx, "s", &unop_pd(src, "*~ 1")), bs, nblk);
        left_of(&v, bs, nblk)
    }

    /// `osc~ 440 -> biquad~<args> -> dac~ L+R`.
    fn biquad_pd(args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 osc~ 440;\n\
             #X obj 23 51 biquad~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            args
        )
    }

    /// The creation-arg mapping read from hvcc's generated C (`sBiquad_k_init`
    /// args + the loadbang `* -1`): defaults b0 = 1, a1 = 0 * -1 = -0.0.
    #[test]
    fn biquad_args_map_like_hvcc() {
        let p = pdparse::parse_patch(&biquad_pd(" 1.2 -0.5 0.3 0.2 0.1")).unwrap();
        let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
        assert_eq!(
            biquad_args(n).unwrap(),
            (0.3f32, 0.2f32, 0.1f32, -1.2f32, 0.5f32)
        );
        let p = pdparse::parse_patch(&biquad_pd("")).unwrap();
        let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
        let (b0, b1, b2, a1, a2) = biquad_args(n).unwrap();
        assert_eq!((b0, b1, b2), (1.0, 0.0, 0.0));
        assert_eq!(a1.to_bits(), (-0.0f32).to_bits(), "0 * -1 = -0.0");
        assert_eq!(a2.to_bits(), (-0.0f32).to_bits());
        let p = pdparse::parse_patch(&biquad_pd(" 1.2 -0.5")).unwrap();
        let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
        assert_eq!(
            biquad_args(n).unwrap().0,
            1.0,
            "missing $3 -> @hv_arg default 1"
        );
    }

    /// biquad~ JIT (render AND ctx, irregular partition) is bit-exact vs a Rust
    /// op-for-op mirror of `__hv_biquad_k_f` with the folded coefficients, over
    /// 4 blocks; a per-block state reset is detected. The IR has the bp~
    /// recurrence ops, no extra fma (osc~'s 2 only) and no fast-math flag.
    #[test]
    fn biquad_jit_match_hvcc_across_blocks() {
        let (bs, nblk) = (64, 4);
        let x = stream("osc~ 440", bs, nblk);
        for args in [" 1.8 -0.9 0.05 0 -0.05", "", " 1.2 -0.5 0.3"] {
            let pd = biquad_pd(args);
            let p = pdparse::parse_patch(&pd).unwrap();
            let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
            let (b0, b1, b2, a1, a2) = biquad_args(n).unwrap();
            let refs = |reset: bool| -> Vec<f32> {
                let (mut xm1, mut xm2, mut ym1, mut ym2) = (0f32, 0f32, 0f32, 0f32);
                (0..x.len())
                    .map(|i| {
                        if reset && i % bs == 0 {
                            (xm1, xm2, ym1, ym2) = (0.0, 0.0, 0.0, 0.0);
                        }
                        let y = b0 * x[i] + b1 * xm1 + b2 * xm2 - a1 * ym1 - a2 * ym2;
                        (xm2, xm1, ym2, ym1) = (xm1, x[i], ym1, y);
                        y
                    })
                    .collect()
            };
            let ctx = Context::create();
            let m = build_from_text(&ctx, "b", &pd);
            let ir = m.print_to_string().to_string();
            assert!(ir.contains("%bq_y = fsub float"), "{}", ir);
            assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 2, "{}", ir);
            assert_no_fast_math(&ir, "biquad~");
            let r = jit_render_blocks(&m, bs, nblk);
            let ctx = Context::create();
            let c = jit_ctx_render(
                &build_ctx_from_text(&ctx, &pd, &[]),
                bs,
                nblk,
                &[1, 7, 64, 13],
            );
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                c.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "biquad~{}: ctx != render",
                args
            );
            let got = left_of(&r, bs, nblk);
            let (want, bad) = (refs(false), refs(true));
            for i in 0..got.len() {
                assert_eq!(
                    got[i].to_bits(),
                    want[i].to_bits(),
                    "biquad~{} sample {}",
                    args,
                    i
                );
            }
            if !args.is_empty() {
                assert!(
                    got.iter()
                        .zip(&bad)
                        .any(|(g, b)| g.to_bits() != b.to_bits()),
                    "biquad~{}: per-block reset must be detected",
                    args
                );
            }
        }
    }

    /// `osc~ 300 / osc~ 500 / <c> / <d> -> <obj> -> dac~ (outlet 0 L, 1 R)`;
    /// `skip` lists inlets left unconnected.
    fn cfilt_pd(obj: &str, c: &str, d: &str, skip: &[usize]) -> String {
        let mut s = format!(
            "#N canvas 0 0 400 200 10;\n\
             #X obj 20 20 osc~ 300;\n\
             #X obj 80 20 osc~ 500;\n\
             #X obj 140 20 {};\n\
             #X obj 200 20 {};\n\
             #X obj 20 60 {};\n\
             #X obj 20 100 dac~;\n",
            c, d, obj
        );
        for k in 0..4 {
            if !skip.contains(&k) {
                s += &format!("#X connect {} 0 4 {};\n", k, k);
            }
        }
        s += "#X connect 4 0 5 0;\n#X connect 4 1 5 1;\n";
        s
    }

    /// Rust op-for-op mirrors of hvcc's generated C (HV_SIMD_NONE) for the three
    /// complex filters: inputs (a, b, c, d) per sample -> (re, im). `None` =
    /// unconnected cpole~ inlet (hvcc's ZERO buffer, no neg).
    // `v * -1.0` deliberately mirrors hvcc's `__hv_neg_f` (`bIn * -1.0f`).
    #[allow(clippy::neg_multiply)]
    fn cfilt_ref(
        obj: &str,
        ins: &[Option<Vec<f32>>; 4],
        n: usize,
        bs: usize,
        reset: bool,
    ) -> (Vec<f32>, Vec<f32>) {
        let at = |k: usize, i: usize| ins[k].as_ref().map(|v| v[i]);
        let (mut s0, mut s1) = (0f32, 0f32);
        let (mut re, mut im) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            if reset && i % bs == 0 {
                (s0, s1) = (0.0, 0.0);
            }
            let (r, j) = match obj {
                "cpole~" => {
                    let xr = at(0, i).unwrap();
                    let xi = at(1, i).unwrap_or(0.0);
                    let b2 = at(2, i).map(|v| v * -1.0).unwrap_or(0.0);
                    let b3 = at(3, i).map(|v| v * -1.0).unwrap_or(0.0);
                    let yr = xr - (b2 * s0 - b3 * s1);
                    let yi = xi - (b2 * s1 + b3 * s0);
                    (s0, s1) = (yr, yi);
                    (yr, yi)
                }
                _ => {
                    let (a, b, c, d) = (
                        at(0, i).unwrap(),
                        at(1, i).unwrap(),
                        at(2, i).unwrap(),
                        at(3, i).unwrap(),
                    );
                    let (ea, eb) = (s0, s1);
                    (s0, s1) = (a, b);
                    if obj == "czero~" {
                        (a + (d * eb - ea * c), b - eb.mul_add(c, ea * d))
                    } else {
                        (ea - (a * c - b * d), eb - a.mul_add(d, b * c))
                    }
                }
            };
            re.push(r);
            im.push(j);
        }
        (re, im)
    }

    /// cpole~ / czero~ / czero_rev~ JIT (render AND ctx, irregular partition)
    /// bit-exact vs the hvcc mirrors on BOTH outlets over 4 blocks, with a
    /// time-varying coefficient (osc~ 3 -> *~ 0.4); a per-block reset is
    /// detected; czero~ / czero_rev~ carry exactly hvcc's ONE extra fma; and
    /// cpole~ with unconnected inlets 1 / 3 follows hvcc's ZERO-buffer rule.
    #[test]
    fn cfilt_jit_match_hvcc_across_blocks() {
        let (bs, nblk) = (64, 4);
        let n = bs * nblk;
        let xa = stream("osc~ 300", bs, nblk);
        let xb = stream("osc~ 500", bs, nblk);
        let ctx = Context::create();
        let cvar = left_of(
            &jit_render_blocks(
                &build_from_text(
                    &ctx,
                    "c",
                    "#N canvas 0 0 300 200 10;\n#X obj 1 1 osc~ 3;\n#X obj 1 2 *~ 0.4;\n\
                     #X obj 1 3 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                ),
                bs,
                nblk,
            ),
            bs,
            nblk,
        );
        assert!(cvar.iter().any(|v| *v != cvar[0]), "coefficient must vary");
        let k = |v: f32| vec![v; n];
        for (obj, skip, fma_extra) in [
            ("cpole~", vec![], 0usize),
            ("cpole~", vec![1usize, 3], 0),
            ("czero~", vec![], 1),
            ("czero_rev~", vec![], 1),
        ] {
            // inlet 2 = sig~ 0.6, inlet 3 = osc~ 3 -> *~ 0.4 (a varying coefficient)
            let mut pd = format!(
                "#N canvas 0 0 400 200 10;\n#X obj 1 1 osc~ 300;\n#X obj 1 2 osc~ 500;\n\
                 #X obj 1 3 sig~ 0.6;\n#X obj 1 4 osc~ 3;\n#X obj 1 5 *~ 0.4;\n\
                 #X obj 1 6 {};\n#X obj 1 7 dac~;\n#X connect 3 0 4 0;\n",
                obj
            );
            for (k, src) in [(0usize, 0usize), (1, 1), (2, 2), (3, 4)] {
                if !skip.contains(&k) {
                    pd += &format!("#X connect {} 0 5 {};\n", src, k);
                }
            }
            pd += "#X connect 5 0 6 0;\n#X connect 5 1 6 1;\n";
            let ins: [Option<Vec<f32>>; 4] = [
                (!skip.contains(&0)).then(|| xa.clone()),
                (!skip.contains(&1)).then(|| xb.clone()),
                (!skip.contains(&2)).then(|| k(0.6)),
                (!skip.contains(&3)).then(|| cvar.clone()),
            ];
            let ctx = Context::create();
            let m = build_from_text(&ctx, "f", &pd);
            let ir = m.print_to_string().to_string();
            // 2 per osc~ (osc~ 300, osc~ 500 when connected, osc~ 3) + the filter's own.
            let oscs = 3 - usize::from(skip.contains(&1)) - usize::from(skip.contains(&3));
            assert_eq!(
                ir.matches("call float @llvm.fma.f32(").count(),
                2 * oscs + fma_extra,
                "{} {:?}: {}",
                obj,
                skip,
                ir
            );
            assert_no_fast_math(&ir, obj);
            let r = jit_render_blocks(&m, bs, nblk);
            let ctx = Context::create();
            let c = jit_ctx_render(
                &build_ctx_from_text(&ctx, &pd, &[]),
                bs,
                nblk,
                &[1, 7, 64, 13],
            );
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                c.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "{} {:?}: ctx != render",
                obj,
                skip
            );
            let (wr, wi) = cfilt_ref(obj, &ins, n, bs, false);
            let (br, bi) = cfilt_ref(obj, &ins, n, bs, true);
            let (gr, gi) = (left_of(&r, bs, nblk), right_of(&r, bs, nblk));
            for i in 0..n {
                assert_eq!(
                    gr[i].to_bits(),
                    wr[i].to_bits(),
                    "{} {:?} re sample {}",
                    obj,
                    skip,
                    i
                );
                assert_eq!(
                    gi[i].to_bits(),
                    wi[i].to_bits(),
                    "{} {:?} im sample {}",
                    obj,
                    skip,
                    i
                );
            }
            assert!(
                gr.iter()
                    .zip(&br)
                    .chain(gi.iter().zip(&bi))
                    .any(|(g, b)| g.to_bits() != b.to_bits()),
                "{} {:?}: per-block reset must be detected",
                obj,
                skip
            );
        }
    }

    /// A fanned-out complex outlet is computed once per sample (memo): two
    /// consumers of cpole~ outlet 1 emit ONE state update.
    #[test]
    fn cfilt_outlets_share_one_state_update() {
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 1 1 osc~ 300;\n\
                  #X obj 1 2 sig~ 0.5;\n\
                  #X obj 1 3 cpole~;\n\
                  #X obj 1 4 +~;\n\
                  #X obj 1 5 dac~;\n\
                  #X connect 0 0 2 0;\n\
                  #X connect 1 0 2 2;\n\
                  #X connect 2 1 3 0;\n\
                  #X connect 2 0 3 1;\n\
                  #X connect 2 1 4 1;\n\
                  #X connect 3 0 4 0;\n";
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "f", pd).print_to_string().to_string();
        assert_eq!(ir.matches("%cpole_yr = fsub").count(), 1, "{}", ir);
        assert_eq!(
            ir.matches("store float %cpole_yi, ptr %cpole0_ymi").count(),
            1,
            "{}",
            ir
        );
        assert_eq!(
            ir.matches("load float, ptr %cpole0_ymi").count(),
            1,
            "{}",
            ir
        );
    }

    /// Unverified shapes / control messages are hard errors (C6); cpole~ /
    /// czero~ creation args are ignored (hvcc: no @hv_arg / $N, same C).
    #[test]
    fn cfilt_biquad_hard_errors_and_args_ignored() {
        let ctx = Context::create();
        let lower =
            |pd: &str| build_module_from_graph(&ctx, "m", &pdparse::parse_patch(pd).unwrap());
        // biquad~: edge into inlet 1, outlet 1, non-numeric / too many args, a
        // message box (control list) into inlet 0, no input.
        let in1 = biquad_pd(" 1 0 1").replace(
            "#X connect 0 0 1 0;\n",
            "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
        );
        let e = lower(&in1).unwrap_err();
        assert!(e.contains("biquad~") && e.contains("inlet 1"), "{}", e);
        let out1 = biquad_pd(" 1 0 1").replace("#X connect 1 0 2 1;\n", "#X connect 1 1 2 1;\n");
        let e = lower(&out1).unwrap_err();
        assert!(e.contains("biquad~") && e.contains("outlet 1"), "{}", e);
        let e = lower(&biquad_pd(" 1 foo 1")).unwrap_err();
        assert!(e.contains("biquad~") && e.contains("not a number"), "{}", e);
        let e = lower(&biquad_pd(" 1 0 1 0 0 7")).unwrap_err();
        assert!(
            e.contains("biquad~") && e.contains("6 creation args"),
            "{}",
            e
        );
        let msg = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 biquad~ 1 0 1;\n\
                   #X obj 23 81 dac~;\n\
                   #X msg 120 21 0.5 0 1 0 0;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 0;\n\
                   #X connect 1 0 2 0;\n";
        let e = lower(msg).unwrap_err();
        assert!(e.contains("msg"), "{}", e);
        let none = "#N canvas 0 0 300 200 10;\n#X obj 1 1 biquad~;\n#X obj 1 2 dac~;\n\
                    #X connect 0 0 1 0;\n";
        assert!(lower(none).is_err());
        // complex filters: inlet 4, outlet 2, cpole~ inlet 0 / czero~ inlet k unconnected.
        for obj in ["cpole~", "czero~", "czero_rev~"] {
            let in4 = cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[]) + "#X connect 0 0 4 4;\n";
            let e = lower(&in4).unwrap_err();
            assert!(e.contains(obj) && e.contains("inlet 4"), "{}", e);
            let out2 = cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[])
                .replace("#X connect 4 1 5 1;\n", "#X connect 4 2 5 1;\n");
            let e = lower(&out2).unwrap_err();
            assert!(e.contains(obj) && e.contains("outlet 2"), "{}", e);
            let e = lower(&cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[0])).unwrap_err();
            assert!(
                e.contains(obj) && e.contains("inlet 0 is unconnected"),
                "{}",
                e
            );
            let base = cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[]);
            let plain = build_from_text(&ctx, "a", &base)
                .print_to_string()
                .to_string();
            let with = build_from_text(
                &ctx,
                "a",
                &base.replace(&format!("{};", obj), &format!("{} 0.5 0.3;", obj)),
            )
            .print_to_string()
            .to_string();
            assert_eq!(plain, with, "{} 0.5 0.3 must lower like {}", obj, obj);
        }
        for obj in ["czero~", "czero_rev~"] {
            for k in 1..4 {
                let e = lower(&cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[k])).unwrap_err();
                assert!(e.contains(&format!("inlet {} is unconnected", k)), "{}", e);
            }
        }
        // cpole~ inlets 1..3 may be unconnected (hvcc ZERO buffer).
        assert!(lower(&cfilt_pd("cpole~", "sig~ 0.6", "sig~ 0.3", &[1, 2, 3])).is_ok());
    }

    /// The new objects leave every anchor without them untouched: no biquad /
    /// cpole / czero code in a patch that does not use them.
    #[test]
    fn cfilt_absent_from_unrelated_anchors() {
        let ctx = Context::create();
        for pd in [TEST_OSC_PD, TEST_HIP_BANDPASS_PD, TEST_WRAP_PD] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            for t in ["biquad", "cpole", "czero", "czrev"] {
                assert!(!ir.contains(t), "{} in an anchor without it", t);
            }
        }
    }

    // ---- cycle 32: delwrite~ / delread~ (fixed delay), ctx ABI Option A ----

    /// hvcc's verbatim tests/pd/signal/test-delwrite.pd (byte-faithful).
    const DELAY_VERBATIM_PD: &str = "#N canvas 54 274 254 151 10;\n\
        #X obj 29 25 noise~;\n\
        #X obj 29 108 dac~;\n\
        #X obj 29 53 delwrite~ table 58.6435;\n\
        #X obj 29 79 delread~ table 58.6435;\n\
        #X connect 0 0 2 0;\n\
        #X connect 3 0 1 0;\n\
        #X connect 3 0 1 1;\n";

    /// sig~ 0.5 -> delwrite~ a 1 ; delread~ a <rd> -> dac~ L ; sig~ -> dac~ R.
    fn delay_sig_pd(rd: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 1;\n\
             #X obj 10 70 delread~ a {};\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 3 0;\n#X connect 0 0 3 1;\n",
            rd
        )
    }

    /// Feedback: sig~ 0.5 -> +~ -> delwrite~ fb 1 ; delread~ fb 1 -> *~ 0.5 -> +~ R.
    const DELAY_FEEDBACK_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 10 10 sig~ 0.5;\n\
        #X obj 10 40 +~;\n\
        #X obj 10 70 delwrite~ fb 1;\n\
        #X obj 110 10 delread~ fb 1;\n\
        #X obj 110 40 *~ 0.5;\n\
        #X obj 10 100 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 3 0 4 0;\n\
        #X connect 4 0 1 1;\n\
        #X connect 3 0 5 0;\n\
        #X connect 1 0 5 1;\n";

    fn delay_build(
        text: &str,
        seeds: &[i64],
        ctx_abi: bool,
        max_sr: u32,
    ) -> Result<String, String> {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(text).map_err(|e| e.to_string())?;
        let s = if seeds.is_empty() { None } else { Some(seeds) };
        let m = if ctx_abi {
            build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &patch, s, max_sr)?
        } else {
            build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, s, max_sr)?
        };
        m.verify().map_err(|e| e.to_string())?;
        Ok(m.print_to_string().to_string())
    }

    /// JIT pdlang_render at `sr`.
    fn delay_jit_render(m: &Module, sr: f64, bs: usize, nblk: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * bs * nblk];
        unsafe { f.call(out.as_mut_ptr(), sr, bs as i32, nblk as i32) };
        out
    }

    /// JIT the ctx module on a guarded ctx: init at `sr`, process `total` frames
    /// in chunks cycling through `parts`. Returns (L, R, ctx_size, max_sr) and
    /// asserts the 256 guard bytes after `pdlang_ctx_size()` are untouched.
    fn delay_jit_ctx(
        m: &Module,
        sr: f64,
        total: usize,
        parts: &[usize],
    ) -> (Vec<f32>, Vec<f32>, usize, i32) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
        let msr = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_max_sr") }.expect("max_sr");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
        let pr = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.expect("process");
        let sz = unsafe { size.call() } as usize;
        assert!(sz > 0 && sz.is_multiple_of(16));
        let guard = 256usize;
        let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; (sz + guard) / 16];
        let cp = buf.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, sr) };
        let (mut l, mut r) = (Vec::new(), Vec::new());
        let mut done = 0;
        let mut pi = 0;
        while done < total {
            let n = parts[pi % parts.len()].min(total - done);
            pi += 1;
            let mut blk = vec![f32::NAN; 2 * n];
            unsafe { pr.call(cp, blk.as_mut_ptr(), n as i32) };
            l.extend_from_slice(&blk[..n]);
            r.extend_from_slice(&blk[n..]);
            done += n;
        }
        let bytes = unsafe { std::slice::from_raw_parts(cp.add(sz), guard) };
        assert!(
            bytes.iter().all(|b| *b == 0xA5),
            "pdlang wrote past pdlang_ctx_size() (sr {})",
            sr
        );
        (l, r, sz, unsafe { msr.call() })
    }

    fn delay_module<'c>(
        ctx: &'c Context,
        text: &str,
        seeds: &[i64],
        ctx_abi: bool,
        max_sr: u32,
    ) -> Module<'c> {
        let patch = pdparse::parse_patch(text).expect("parse");
        let s = if seeds.is_empty() { None } else { Some(seeds) };
        let m = if ctx_abi {
            build_ctx_module_from_graph_opts(ctx, "d", &patch, s, max_sr)
        } else {
            build_module_from_graph_opts(ctx, "d", &patch, s, max_sr)
        }
        .expect("lower");
        m.verify().expect("verify");
        m
    }

    /// Reference: hvcc's closed form (DESIGN-delay §1) for a constant input c:
    /// size = ceil(f32(f32(sr)/1000)*wms), D = max(f32(f32(sr)/1000)*rms, 1),
    /// k = trunc(D) mod size, write-then-read: y[t] = c for t >= k else 0.
    fn delay_ref_k(sr: f32, wms: f32, rms: f32) -> (usize, usize) {
        let sr1k = sr / 1000.0f32;
        let size = (sr1k * wms).ceil() as usize;
        let d = (sr1k * rms).max(1.0f32);
        (size, (d as usize) % size)
    }

    #[test]
    fn delay_parse_args_and_plan() {
        let p = pdparse::parse_patch(DELAY_VERBATIM_PD).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert_eq!(plan.tables.len(), 1);
        assert_eq!(plan.tables[0].name, "table");
        assert_eq!(plan.tables[0].wms.to_bits(), 58.6435f32.to_bits());
        assert_eq!(plan.readers.len(), 1);
        assert!(!plan.readers[0].read_first);
        let p = pdparse::parse_patch(DELAY_FEEDBACK_PD).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert!(
            plan.readers[0].read_first,
            "feedback reader reads before the write"
        );
        // hvcc's f32 size chain at 48 kHz / 44.1 kHz (DESIGN-delay §3: 2815 / 2587).
        assert_eq!(delay_size_at(48000, 58.6435), 2815);
        assert_eq!(delay_size_at(44100, 58.6435), 2587);
        assert_eq!(delay_size_at(96000, 58.6435), 5630);
        assert_eq!(delay_size_at(48000, 0.01), 1);
    }

    #[test]
    fn delay_hard_errors() {
        let err = |text: &str| -> String {
            match delay_build(text, &[], false, DEFAULT_MAX_SR) {
                Ok(_) => panic!("expected a hard error for:\n{}", text),
                Err(e) => e,
            }
        };
        let base = |w: &str, r: &str, extra: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 {};\n\
                 #X obj 10 70 {};\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 2 0 3 0;\n{}",
                w, r, extra
            )
        };
        // Cycle 72 (w1-fm8): a SIGNAL edge into delread~ inlet 0 (`sig~` -> `delread~`) is dropped as hvcc drops it
        // (quotes fm8-cycle72 [D2]-[D7]): it lowers now; every other edge into delread~ keeps "incoming edge"
        // (fm8_cycle72_tests::delread_other_edges_keep_refusal).
        assert!(delay_build(
            &base("delwrite~ a 10", "delread~ a 5", "#X connect 0 0 2 0;\n"),
            &[],
            false,
            DEFAULT_MAX_SR
        )
        .is_ok());
        // read ms > write ms
        assert!(err(&base("delwrite~ a 10", "delread~ a 10.5", "")).contains("longer than"));
        // delread~ without delwrite~
        assert!(err(&base("delwrite~ a 10", "delread~ b 5", "")).contains("no delwrite~"));
        // two delwrite~ with one name
        let two =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X obj 10 70 delread~ a 5;\n#X obj 10 100 dac~;\n#X obj 10 130 delwrite~ a 20;\n\
                   #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n";
        assert!(err(two).contains("already written"));
        // non-numeric / missing / non-positive ms
        assert!(err(&base("delwrite~ a x", "delread~ a 5", "")).contains("not a number"));
        assert!(err(&base("delwrite~ a 10", "delread~ a", "")).contains("no delay time"));
        assert!(err(&base("delwrite~ a 0", "delread~ a 5", "")).contains("positive"));
        assert!(err(&base("delwrite~ a 10", "delread~ a -1", "")).contains("positive"));
        // $N names
        assert!(err(&base("delwrite~ \\$1 10", "delread~ \\$1 5", "")).contains("`$`"));
        // numeric name, extra args, no name
        assert!(err(&base("delwrite~ 3 10", "delread~ 3 5", "")).contains("numeric table name"));
        assert!(err(&base("delwrite~ a 10 1", "delread~ a 5", "")).contains("exactly two"));
        assert!(err(&base("delwrite~", "delread~ a 5", "")).contains("no table name"));
        // vd~ / delread4~ with an unconnected delay-time inlet (cycle 33)
        assert!(err(&base("delwrite~ a 10", "vd~ a", "")).contains("unconnected"));
        assert!(err(&base("delwrite~ a 10", "delread4~ a", "")).contains("unconnected"));
        // delwrite~ unconnected / fan-in / outlet edge
        let unconn =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                      #X obj 10 70 delread~ a 5;\n#X obj 10 100 dac~;\n#X connect 2 0 3 0;\n\
                      #X connect 0 0 3 1;\n";
        assert!(err(unconn).contains("exactly one"));
        assert!(err(&base(
            "delwrite~ a 10",
            "delread~ a 5",
            "#X connect 0 0 1 0;\n"
        ))
        .contains("exactly one"));
        assert!(err(&base(
            "delwrite~ a 10",
            "delread~ a 5",
            "#X connect 1 0 3 1;\n"
        ))
        .contains("no outlet"));
        // delwrite~ with no reader
        let lone =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                    #X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        assert!(err(lone).contains("has no delread~"));
        // cascaded delay lines (order unverified)
        let casc =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                    #X obj 10 70 delread~ a 5;\n#X obj 10 100 delwrite~ b 10;\n\
                    #X obj 10 130 delread~ b 5;\n#X obj 10 160 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
        assert!(err(casc).contains("cascaded"));
        // mixed with s~ / r~
        let sr =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                  #X obj 10 70 delread~ a 5;\n#X obj 10 100 dac~;\n#X obj 10 130 s~ x;\n\
                  #X obj 10 160 r~ x;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                  #X connect 0 0 4 0;\n#X connect 5 0 3 1;\n";
        assert!(err(sr).contains("__varwrite~f"));
    }

    #[test]
    fn delay_offset_quirk_and_feedback_match_hvcc_closed_form() {
        let ctx = Context::create();
        for (sr, rd) in [
            (48000.0f64, "0.5"),
            (48000.0, "1"),
            (44100.0, "0.7"),
            (96000.0, "0.01"),
        ] {
            let text = delay_sig_pd(rd);
            let m = delay_module(&ctx, &text, &[], false, DEFAULT_MAX_SR);
            let out = delay_jit_render(&m, sr, 64, 4);
            let (size, k) = delay_ref_k(sr as f32, 1.0, rd.parse::<f32>().unwrap());
            for (t, chunk) in out.chunks(128).enumerate() {
                for i in 0..64 {
                    let n = t * 64 + i;
                    let want = if n >= k { 0.5f32 } else { 0.0 };
                    assert_eq!(
                        chunk[i].to_bits(),
                        want.to_bits(),
                        "sr {} rd {} n {} size {} k {}",
                        sr,
                        rd,
                        n,
                        size,
                        k
                    );
                    assert_eq!(chunk[64 + i].to_bits(), 0.5f32.to_bits());
                }
            }
        }
        // Feedback at the quirk (write 1 ms == read 1 ms, k = 0, reader FIRST):
        // y reads the previous lap, so y[n] = 0 for n < size, then x[n - size],
        // with x = fma(y, 0.5, 0.5).
        let m = delay_module(&ctx, DELAY_FEEDBACK_PD, &[], false, DEFAULT_MAX_SR);
        let out = delay_jit_render(&m, 48000.0, 48, 4);
        let mut x: Vec<f32> = Vec::new();
        for (b, chunk) in out.chunks(96).enumerate() {
            for i in 0..48 {
                let n = b * 48 + i;
                let y = if n >= 48 { x[n - 48] } else { 0.0 };
                x.push(y.mul_add(0.5, 0.5));
                assert_eq!(chunk[i].to_bits(), y.to_bits(), "feedback L n {}", n);
                assert_eq!(
                    chunk[48 + i].to_bits(),
                    x[n].to_bits(),
                    "feedback R n {}",
                    n
                );
            }
        }
    }

    #[test]
    fn delay_ctx_matches_render_any_partition_and_sizes() {
        let ctx = Context::create();
        for (text, seeds) in [
            (DELAY_VERBATIM_PD.to_string(), &[12345i64][..]),
            (delay_sig_pd("0.3"), &[][..]),
            (DELAY_FEEDBACK_PD.to_string(), &[][..]),
        ] {
            for sr in [48000.0f64, 44100.0, 96000.0] {
                let mr = delay_module(&ctx, &text, seeds, false, DEFAULT_MAX_SR);
                let (bs, nblk) = (480usize, 30usize);
                let rend = delay_jit_render(&mr, sr, bs, nblk);
                for parts in [&[480usize][..], &[1, 7, 64, 480, 13][..]] {
                    let mc = delay_module(&ctx, &text, seeds, true, DEFAULT_MAX_SR);
                    let (l, r, _, msr) = delay_jit_ctx(&mc, sr, bs * nblk, parts);
                    assert_eq!(msr, DEFAULT_MAX_SR as i32);
                    for b in 0..nblk {
                        for i in 0..bs {
                            let n = b * bs + i;
                            assert_eq!(rend[b * 2 * bs + i].to_bits(), l[n].to_bits());
                            assert_eq!(rend[b * 2 * bs + bs + i].to_bits(), r[n].to_bits());
                        }
                    }
                }
            }
        }
        // ctx size: verbatim at 96 kHz = noise + w + r + size (4 words) + 5630 + 1 buffer.
        let mc = delay_module(&ctx, DELAY_VERBATIM_PD, &[1], true, DEFAULT_MAX_SR);
        let (_, _, sz, _) = delay_jit_ctx(&mc, 48000.0, 10, &[10]);
        assert_eq!(sz, (4 * (5630 + 1) + 4 * 4usize).div_ceil(16) * 16);
        let mc = delay_module(&ctx, DELAY_VERBATIM_PD, &[1], true, 48000);
        let (_, _, sz, msr) = delay_jit_ctx(&mc, 48000.0, 10, &[10]);
        assert_eq!(msr, 48000);
        assert_eq!(sz, (4 * (2815 + 1) + 4 * 4usize).div_ceil(16) * 16);
    }

    /// `sr > pdlang_ctx_max_sr()` (and degenerate sr) never writes outside the
    /// ctx: the table is clamped to its capacity (docs/STATE-ABI.md).
    #[test]
    fn delay_sr_above_max_is_clamped_in_bounds() {
        let ctx = Context::create();
        let text = delay_sig_pd("0.75");
        let mc = || delay_module(&ctx, &text, &[], true, 48000);
        // At max sr: exact. size 48, k = 36.
        let (l, _, _, _) = delay_jit_ctx(&mc(), 48000.0, 200, &[17]);
        assert!(l[..36].iter().all(|v| *v == 0.0) && l[36..].iter().all(|v| *v == 0.5));
        // Above max: size clamps to cap 48, D = 72 > 48 -> h = 48 -> k = 0.
        let (l, _, _, _) = delay_jit_ctx(&mc(), 96000.0, 200, &[17]);
        assert!(l.iter().all(|v| *v == 0.5), "clamped table: delay 0");
        for sr in [1.0e9f64, f64::INFINITY, f64::NAN, 0.0, -48000.0, 1.0] {
            let (l, r, _, _) = delay_jit_ctx(&mc(), sr, 300, &[7, 64]);
            assert!(
                l.iter().chain(r.iter()).all(|v| *v == 0.0 || *v == 0.5),
                "sr {}",
                sr
            );
        }
        // Render ABI: same guards (the buffer is a global of cap + 1 floats).
        let mr = delay_module(&ctx, &text, &[], false, 48000);
        let out = delay_jit_render(&mr, 96000.0, 50, 2);
        assert!(out.iter().all(|v| *v == 0.5));
    }

    /// Patches without delay lines: no new symbol, slot or global, and the
    /// max-sr option changes nothing.
    #[test]
    fn delay_absent_leaves_other_patches_unchanged() {
        for pd in [TEST_OSC_PD, TEST_CTX_ALLKINDS_PD] {
            let seeds: &[i64] = if pd.contains("noise~") { &[7] } else { &[] };
            for abi in [false, true] {
                let a = delay_build(pd, seeds, abi, DEFAULT_MAX_SR).unwrap();
                let b = delay_build(pd, seeds, abi, 48000).unwrap();
                assert_eq!(a, b);
                assert!(
                    !a.contains("pdlang_ctx_max_sr")
                        && !a.contains("del0")
                        && !a.contains("memset")
                );
            }
        }
        let ctx = Context::create();
        let a = build_ctx_from_text(&ctx, TEST_OSC_PD, &[])
            .print_to_string()
            .to_string();
        assert_eq!(a, delay_build(TEST_OSC_PD, &[], true, 12345).unwrap());
    }

    /// The render buffer is a module global (no per-block / per-call stack
    /// array, R23), and the ctx buffer lives in ctx.
    #[test]
    fn delay_buffer_not_an_alloca() {
        let r = delay_build(DELAY_VERBATIM_PD, &[1], false, DEFAULT_MAX_SR).unwrap();
        assert!(r.contains("@pdlang_del0_buf = internal global [5631 x float] zeroinitializer"));
        assert!(!r.contains("alloca ["), "no array alloca");
        let c = delay_build(DELAY_VERBATIM_PD, &[1], true, DEFAULT_MAX_SR).unwrap();
        assert!(!c.contains("@pdlang_del0_buf") && c.contains("define i32 @pdlang_ctx_max_sr()"));
    }

    // ---- cycle 33: vd~ / delread4~ (variable delay, B14) ----

    /// sig~ 0.5 -> delwrite~ a <wms> ; sig~ <ms> -> <obj> a -> dac~ L ; sig~ -> dac~ R.
    fn vd_sig_pd(obj: &str, wms: &str, ms: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a {};\n\
             #X obj 110 10 sig~ {};\n#X obj 110 40 {} a;\n#X obj 10 100 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 4 1;\n",
            wms, ms, obj
        )
    }

    #[test]
    fn vd_plan_and_constant_delays() {
        let p = pdparse::parse_patch(&vd_sig_pd("vd~", "10", "2")).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert_eq!(plan.tables.len(), 1);
        assert_eq!(plan.vds.len(), 1);
        assert_eq!(plan.vds[0].table, 0);
        assert!(plan.readers.is_empty());
        let ctx = Context::create();
        // 2 ms @ 48 kHz = 96 samples (integer): 0 before, 0.5 from t = 96.
        for obj in ["vd~", "delread4~"] {
            let m = delay_module(&ctx, &vd_sig_pd(obj, "10", "2"), &[], false, 48000);
            let out = delay_jit_render(&m, 48000.0, 64, 20);
            let mut lft = Vec::new();
            for b in 0..20 {
                lft.extend_from_slice(&out[b * 128..b * 128 + 64]);
            }
            assert!(lft[..96].iter().all(|v| *v == 0.0), "{}", obj);
            assert!(lft[96..].iter().all(|v| *v == 0.5), "{}", obj);
        }
        // 2.01 ms = 96.48 samples: interpolates the unwritten (0) slot and the
        // first-lap mirror (0) at t = 96, so the onset is t = 97.
        let m = delay_module(&ctx, &vd_sig_pd("vd~", "10", "2.01"), &[], true, 48000);
        let (l, r, _, _) = delay_jit_ctx(&m, 48000.0, 1200, &[13, 1, 480]);
        assert!(l[..97].iter().all(|v| *v == 0.0) && l[97..].iter().all(|v| *v == 0.5));
        assert!(r.iter().all(|v| *v == 0.5));
    }

    /// Render ABI == ctx ABI under uneven block partitions, and sr > max / NaN /
    /// inf / 0 / negative never write outside the ctx (guard bytes checked by
    /// `delay_jit_ctx`) and stay finite.
    #[test]
    fn vd_ctx_partition_and_sr_guards() {
        let ctx = Context::create();
        let pd = "#N canvas 0 0 300 200 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 delwrite~ m 5;\n\
                  #X obj 110 10 osc~ 3;\n#X obj 110 30 *~ 8;\n#X obj 110 50 +~ 3;\n\
                  #X obj 110 70 vd~ m;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                  #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
                  #X connect 5 0 6 0;\n#X connect 0 0 6 1;\n";
        let mr = delay_module(&ctx, pd, &[], false, 48000);
        let out = delay_jit_render(&mr, 48000.0, 100, 30);
        let (mut rl, mut rr) = (Vec::new(), Vec::new());
        for b in 0..30 {
            rl.extend_from_slice(&out[b * 200..b * 200 + 100]);
            rr.extend_from_slice(&out[b * 200 + 100..b * 200 + 200]);
        }
        let mc = || delay_module(&ctx, pd, &[], true, 48000);
        for parts in [&[1usize][..], &[7, 64, 480, 13], &[3000]] {
            let (l, r, _, _) = delay_jit_ctx(&mc(), 48000.0, 3000, parts);
            assert!(
                l.iter().zip(&rl).all(|(a, b)| a.to_bits() == b.to_bits()),
                "{:?}",
                parts
            );
            assert!(r.iter().zip(&rr).all(|(a, b)| a.to_bits() == b.to_bits()));
        }
        assert!(rl.iter().any(|v| *v != 0.0), "non-silent");
        for sr in [
            96000.0f64,
            1.0e9,
            f64::INFINITY,
            f64::NAN,
            0.0,
            -48000.0,
            1.0,
        ] {
            let (l, _, _, _) = delay_jit_ctx(&mc(), sr, 900, &[7, 64]);
            assert!(l.iter().all(|v| v.is_finite()), "sr {}", sr);
        }
        let o = delay_jit_render(&delay_module(&ctx, pd, &[], false, 48000), 1.0e9, 50, 4);
        assert!(o.iter().all(|v| v.is_finite()));
    }

    /// hvcc's verbatim tests/pd/signal/test-vd.pd: a vd~ on a bare
    /// `table del-name 1024` (no delwrite~) — lowered (never-written zero
    /// table), renders silence like hvcc.
    #[test]
    fn vd_bare_table_verbatim_is_silent() {
        let pd = "#N canvas 212 173 255 123 10;\n#X obj 13 11 sig~ 1;\n#X obj 13 34 vd~ name;\n\
                  #X obj 13 58 dac~;\n#X obj 71 34 table del-name 1024;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        let p = pdparse::parse_patch(pd).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert_eq!(plan.tables[0].bare, Some(1024));
        let ctx = Context::create();
        let m = delay_module(&ctx, pd, &[], false, 48000);
        let out = delay_jit_render(&m, 48000.0, 64, 40);
        assert!(out.iter().all(|v| v.to_bits() == 0), "+0.0 everywhere");
        let mc = delay_module(&ctx, pd, &[], true, 48000);
        let (l, r, _, _) = delay_jit_ctx(&mc, 44100.0, 2000, &[5, 64]);
        assert!(l.iter().chain(r.iter()).all(|v| v.to_bits() == 0));
    }

    #[test]
    fn vd_hard_errors() {
        let err = |text: &str| -> String {
            match delay_build(text, &[], false, DEFAULT_MAX_SR) {
                Ok(_) => panic!("expected a hard error for:\n{}", text),
                Err(e) => e,
            }
        };
        let hdr =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X obj 110 10 sig~ 2;\n";
        let mk = |vd: &str, extra: &str| {
            format!(
                "{}#X obj 110 40 {};\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 3 0 4 0;\n{}",
                hdr, vd, extra
            )
        };
        let wired = |vd: &str, extra: &str| mk(vd, &format!("#X connect 2 0 3 0;\n{}", extra));
        // unconnected delay-time inlet
        assert!(err(&mk("vd~ a", "")).contains("unconnected"));
        // no delwrite~ of that name (and no table)
        assert!(err(&wired("vd~ b", "")).contains("no delwrite~"));
        // $N / numeric / missing name args
        assert!(err(&wired("vd~ \\$1", "")).contains("`$`"));
        assert!(err(&wired("vd~ 3", "")).contains("numeric table name"));
        assert!(err(&wired("vd~", "")).contains("no table name"));
        // Cycle 69 (w1-fm5): an arg after the name is ignored, as hvcc's vd~.pd reads only $1 (quotes
        // fm5-cycle69 [VD1]); it used to be the "exactly one arg" hard error.
        assert!(delay_build(&wired("vd~ a 5", ""), &[], false, DEFAULT_MAX_SR).is_ok());
        // fan-in into the delay-time inlet
        assert!(err(&wired("vd~ a", "#X connect 0 0 3 0;\n")).contains("fan-in"));
        // a message box into vd~ (message edge)
        let msg = "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X msg 110 10 2;\n#X obj 110 40 vd~ a;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                   #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        assert!(err(msg).contains("`msg`"), "{}", err(msg));
        // vd~ feeding ANOTHER table's writer (cascade)
        let casc =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                    #X obj 110 10 sig~ 2;\n#X obj 110 40 vd~ a;\n#X obj 110 70 delwrite~ b 10;\n\
                    #X obj 210 10 sig~ 1;\n#X obj 210 40 vd~ b;\n#X obj 10 100 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                    #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 3 0 7 1;\n";
        assert!(err(casc).contains("not its own"), "{}", err(casc));
        // delay time computed from a delay-line read
        let dep =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X obj 110 10 delread~ a 1;\n#X obj 110 40 vd~ a;\n#X obj 10 100 dac~;\n\
                   #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        assert!(
            err(dep).contains("depends on the delay-line read"),
            "{}",
            err(dep)
        );
        // inlet 1 / outlet 1
        assert!(err(&wired("vd~ a", "#X connect 0 0 3 1;\n")).contains("inlet 1"));
        assert!(err(&wired("vd~ a", "#X connect 3 1 4 1;\n")).contains("outlet 1"));
        // bare table: name clash with a delwrite~, non-integer size, connected
        assert!(err(&wired("vd~ a", "#X obj 300 10 table del-a 100;\n"))
            .contains("two tables with one name"));
        let bare = |tbl: &str, extra: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 1;\n#X obj 10 40 vd~ n;\n\
                 #X obj 10 70 dac~;\n#X obj 100 40 {};\n#X obj 200 10 bang;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
                tbl, extra
            )
        };
        assert!(err(&bare("table del-n 10.5", "")).contains("integer size"));
        assert!(err(&bare("table del-n", "")).contains("integer size"));
        assert!(err(&bare("table del-n 10", "#X connect 4 0 3 0;\n")).contains("is connected"));
        // vd~ + signal s~/r~ in one patch (unverified relative order, cycle 32 rule)
        let sr = wired(
            "vd~ a",
            "#X obj 300 10 s~ q;\n#X obj 300 40 r~ q;\n#X connect 0 0 5 0;\n",
        );
        assert!(err(&sr).contains("relative schedule order"), "{}", err(&sr));
        // cycle-32 errors still hold with a vd~ present: read > write
        let rw = wired(
            "vd~ a",
            "#X obj 300 40 delread~ a 20;\n#X connect 5 0 4 1;\n",
        );
        assert!(err(&rw).contains("longer than"), "{}", err(&rw));
    }

    /// Patches without vd~ are unchanged by the vd~ machinery (no head cell,
    /// no mirror code, no new constants).
    #[test]
    fn vd_absent_leaves_delay_patches_unchanged() {
        for abi in [false, true] {
            let a = delay_build(DELAY_VERBATIM_PD, &[1], abi, DEFAULT_MAX_SR).unwrap();
            assert!(!a.contains("_th") && !a.contains("vdm") && !a.contains("vd_s1k"));
        }
        let b = delay_build(&vd_sig_pd("vd~", "10", "2"), &[], true, DEFAULT_MAX_SR).unwrap();
        assert!(b.contains("del0_th") && b.contains("vdm0_nv") && b.contains("vd_s1k"));
    }

    // ---------------------------------------------------------------------
    // Cycle 35 (R26): the static loadbang event schedule (`crate::control`).
    // ---------------------------------------------------------------------

    /// hvcc's verbatim `tests/pd/signal/test-line.pd` (not a `TEST_*_PD` anchor:
    /// `dac~ 1` is a 1-channel hvcc render, outside the sweep's 2-channel rows).
    const CTL_TEST_LINE: &str = "#N canvas 446 209 231 190 10;\n\
        #X obj 14 9 loadbang;\n#X obj 14 129 line~;\n#X obj 14 152 dac~ 1;\n\
        #X obj 93 73 del 500;\n#X msg 14 73 1 2000;\n#X obj 14 33 t a a a a;\n\
        #X msg 63 73 0;\n#X obj 147 73 del 750;\n#X msg 93 95 1 500;\n#X msg 147 95 1;\n\
        #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 3 0 8 0;\n#X connect 4 0 1 0;\n\
        #X connect 5 0 4 0;\n#X connect 5 1 6 0;\n#X connect 5 2 3 0;\n#X connect 5 3 7 0;\n\
        #X connect 6 0 1 0;\n#X connect 7 0 9 0;\n#X connect 8 0 1 0;\n#X connect 9 0 1 0;\n";

    /// hvcc's line~ (HV_SIMD_NONE) driven by test-line's event list at 48 kHz,
    /// in Rust f32 — an independent reference of the kernel and the ramp op.
    fn ref_test_line(total: usize) -> Vec<f32> {
        struct L {
            n: i32,
            x: f32,
            m: f32,
            t: f32,
        }
        fn ramp(o: &mut L, v: f32, ms: f32) {
            let nn = (ms as f64 * 48000.0 / 1000.0) as u32 as i32;
            o.x = if o.n > 0 { o.x + o.m } else { o.t };
            o.n = nn;
            o.m = (v - o.x) / (nn as f32);
            o.t = v;
        }
        // ts 0: [0( jump (a no-op from the zeroed state), then [1 2000( ramp.
        let mut o = L {
            n: 0,
            x: 0.0,
            m: 0.0,
            t: 0.0,
        };
        ramp(&mut o, 1.0, 2000.0);
        let mut out = Vec::with_capacity(total);
        for s in 0..total {
            if s == 24000 {
                ramp(&mut o, 1.0, 500.0);
            }
            if s == 36000 {
                o = L {
                    n: 0,
                    x: 1.0,
                    m: 0.0,
                    t: 1.0,
                };
            }
            out.push(if o.n < 0 { o.t } else { o.x } + 0.0);
            o.n -= 1;
            o.x += o.m;
        }
        out
    }

    /// test-line.pd lowers in both ABIs; the render path equals an independent
    /// f32 reference of hvcc's line~ + event list BIT-EXACTLY on L, R is +0.0,
    /// and the ctx path equals the render for an odd block partition.
    #[test]
    fn ctl_test_line_render_and_ctx_exact() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(CTL_TEST_LINE).unwrap();
        let m = build_module_from_graph(&ctx, "m", &patch).expect("test-line lowers");
        m.verify().expect("verifies");
        let (bs, nblk) = (480usize, 100usize);
        let out = jit_render_blocks(&m, bs, nblk);
        let refv = ref_test_line(bs * nblk);
        let mut l = Vec::new();
        for b in 0..nblk {
            l.extend_from_slice(&out[2 * b * bs..2 * b * bs + bs]);
            assert!(out[2 * b * bs + bs..2 * (b + 1) * bs]
                .iter()
                .all(|v| v.to_bits() == 0));
        }
        let ndiff = l
            .iter()
            .zip(&refv)
            .filter(|(a, b)| a.to_bits() != b.to_bits())
            .count();
        assert_eq!(ndiff, 0, "test-line L vs f32 reference");
        assert_eq!(l[47999], 1.0);
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx lowers");
        c.verify().expect("ctx verifies");
        let co = jit_ctx_render(&c, bs, nblk, &[1, 7, 64, 480, 13]);
        assert_eq!(
            out.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            co.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "ctx (partitioned) == render"
        );
    }

    /// B3: a control patch's render IR keeps every alloca in `entry`; the
    /// per-sample loop has no `double` op (f64 only at init); 0 fast-math.
    #[test]
    fn ctl_allocas_in_entry_and_no_f64_in_loop() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(CTL_TEST_LINE).unwrap();
        let ir = build_module_from_graph(&ctx, "m", &patch)
            .unwrap()
            .print_to_string()
            .to_string();
        let mut block = String::from("entry");
        for line in ir.lines() {
            let s = line.trim();
            let is_label = !line.starts_with(' ')
                && !s.is_empty()
                && !s.starts_with(';')
                && !s.starts_with("define")
                && !s.starts_with("declare")
                && !s.starts_with('}')
                && !s.starts_with('!')
                && !s.starts_with("attributes")
                && !s.starts_with("source_filename")
                && !s.starts_with("target")
                && s.contains(':');
            if is_label {
                block = s.split(':').next().unwrap().to_string();
                continue;
            }
            if s.starts_with("define") {
                block = String::from("entry");
            }
            if block != "entry" {
                assert!(
                    !s.contains("alloca"),
                    "alloca outside entry ({}): {}",
                    block,
                    s
                );
                assert!(
                    !s.contains("double"),
                    "f64 outside entry ({}): {}",
                    block,
                    s
                );
            }
            for f in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "arcp", "nsz",
            ] {
                assert!(!s.contains(&format!(" {} ", f)), "fast-math `{}`: {}", f, s);
            }
        }
        assert!(
            ir.contains("ev.check") && ir.contains("ctlsel1_bi"),
            "{}",
            ir
        );
    }

    /// Section-5 shapes are hard errors through the lowering entry (rc 15 path).
    #[test]
    fn ctl_hard_errors_through_lowering() {
        let ctx = Context::create();
        let lower =
            |pd: &str| build_module_from_graph(&ctx, "m", &pdparse::parse_patch(pd).unwrap());
        let metro = CTL_TEST_LINE.replace("del 500", "metro 500");
        // Cycle 63 (B70): line~ is a run-time queue target, so a metro into it lowers (= retired row
        // herr35_h01_metro, this very shape, MATCH hvcc native + emcc).
        assert!(lower(&metro).is_ok());
        // Cycle 40: control fan-out is lowered (hvcc's #X connect order), so this
        // shape (t outlet 0 -> msg AND line~) now compiles.
        let fanout = format!("{}#X connect 5 0 1 0;\n", CTL_TEST_LINE);
        assert!(lower(&fanout).is_ok());
        let sym = CTL_TEST_LINE.replace("#X msg 147 95 1;", "#X msg 147 95 set 1;");
        // Cycle 63 (B70): `set 1` into a queue-driven line~ is ignored as by sLine_onMessage (= retired row
        // herr35_h07_symbol, this shape, MATCH hvcc).
        assert!(lower(&sym).is_ok());
        let into_dac = CTL_TEST_LINE.replace("#X connect 9 0 1 0;", "#X connect 9 0 2 0;");
        let e = lower(&into_dac).unwrap_err();
        assert!(e.contains("signal-only") && e.contains("dac~"), "{}", e);
    }

    /// Message-driven phasor~ (test-phasor-control.pd shape) and a signal-rate
    /// phasor~ with a phase reset (probe p6 shape) lower in both ABIs; the
    /// partitioned ctx equals the render bit for bit.
    #[test]
    fn ctl_phasor_shapes_ctx_equals_render() {
        let pc = "#N canvas 457 266 247 281 10;\n#X obj 92 151 phasor~;\n#X obj 60 62 t b b b;\n\
            #X obj 42 92 del 750;\n#X obj 60 30 loadbang;\n\
            #X obj 140 30 bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1\n-1;\n\
            #X obj 92 179 dac~ 1;\n#X msg 147 115 220;\n#X obj 96 91 del 250;\n#X msg 92 113 -440;\n\
            #X msg 42 115 880;\n#X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 1 1 7 0;\n\
            #X connect 1 2 6 0;\n#X connect 2 0 9 0;\n#X connect 3 0 1 0;\n#X connect 4 0 1 0;\n\
            #X connect 6 0 0 0;\n#X connect 7 0 8 0;\n#X connect 8 0 0 0;\n#X connect 9 0 0 0;\n";
        let p6 = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b b b;\n\
            #X msg 10 80 300;\n#X msg 60 80 1500 333.3;\n#X obj 120 80 del 211.7;\n\
            #X msg 120 110 0.25;\n#X obj 60 150 line~;\n#X obj 60 180 phasor~;\n\
            #X obj 60 210 dac~ 1 2;\n#X obj 180 80 del 400;\n#X msg 180 110 -700 100;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n#X connect 1 2 4 0;\n\
            #X connect 1 3 9 0;\n#X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 4 0 5 0;\n\
            #X connect 5 0 7 1;\n#X connect 6 0 7 0;\n#X connect 7 0 8 1;\n#X connect 6 0 8 0;\n\
            #X connect 9 0 10 0;\n#X connect 10 0 6 0;\n";
        for pd in [pc, p6] {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).unwrap();
            let m = build_module_from_graph(&ctx, "m", &patch).expect("lowers");
            m.verify().expect("verifies");
            let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx");
            c.verify().expect("ctx verifies");
            let (bs, nblk) = (64usize, 600usize);
            let r = jit_render_blocks(&m, bs, nblk);
            let k = jit_ctx_render(&c, bs, nblk, &[1, 7, 64, 480, 13]);
            assert!(r.iter().any(|v| *v != 0.0));
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                k.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
        }
    }

    // ---- cycle 36 (w1-dacargs): dac~ channel args (B24) + sig~/osc~ messages ----

    fn pd36(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
        let mut s = String::from("#N canvas 0 0 400 400 10;\n");
        for (i, o) in objs.iter().enumerate() {
            match o.strip_prefix("msg ") {
                Some(b) => s += &format!("#X msg 10 {} {};\n", 20 + 20 * i, b),
                None => s += &format!("#X obj 10 {} {};\n", 20 + 20 * i, o),
            }
        }
        for (a, b, c, d) in conns {
            s += &format!("#X connect {} {} {} {};\n", a, b, c, d);
        }
        s
    }

    /// Render + partitioned ctx of `pd`; asserts they are bit-identical.
    fn render36(pd: &str, bs: usize, nblk: usize) -> Vec<u32> {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_module_from_graph(&ctx, "m", &patch).expect("lowers");
        m.verify().expect("verifies");
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx");
        c.verify().expect("ctx verifies");
        let r: Vec<u32> = jit_render_blocks(&m, bs, nblk)
            .iter()
            .map(|v| v.to_bits())
            .collect();
        let k: Vec<u32> = jit_ctx_render(&c, bs, nblk, &[1, 7, 64, 480, 13])
            .iter()
            .map(|v| v.to_bits())
            .collect();
        assert_eq!(r, k, "ctx (partitioned) must equal render bit for bit");
        r
    }

    /// Block-major [bs L][bs R] -> (L, R).
    fn split36(v: &[u32], bs: usize) -> (Vec<u32>, Vec<u32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for b in v.chunks(2 * bs) {
            l.extend_from_slice(&b[..bs]);
            r.extend_from_slice(&b[bs..]);
        }
        (l, r)
    }

    /// hvcc HLangDac.py:46-50: inlet i -> channel args[i] - 1. `dac~ 2` puts
    /// inlet 0 on R and leaves L +0.0; `dac~ 2 1` swaps; the identity maps
    /// (`dac~ 1 2`, `dac~ 1`) keep the IR byte-identical to the no-arg form.
    #[test]
    fn dac_args_route_channels() {
        let (bs, nb) = (64, 40);
        let id = render36(&pd36(&["osc~ 440", "dac~"], &[(0, 0, 1, 0)]), bs, nb);
        let d2 = render36(&pd36(&["osc~ 440", "dac~ 2"], &[(0, 0, 1, 0)]), bs, nb);
        let (idl, idr) = split36(&id, bs);
        let (d2l, d2r) = split36(&d2, bs);
        assert!(idr.iter().all(|b| *b == 0), "identity R unconnected = +0.0");
        assert!(d2l.iter().all(|b| *b == 0), "dac~ 2: L is +0.0 bits");
        assert_eq!(d2r, idl, "dac~ 2: inlet 0 lands on R");
        let two = |dac: &str, a: usize, b: usize| {
            pd36(
                &["osc~ 440", "phasor~ 330", dac],
                &[(0, 0, 2, a), (1, 0, 2, b)],
            )
        };
        let sw = render36(&two("dac~ 2 1", 0, 1), bs, nb);
        let crossed = render36(&two("dac~", 1, 0), bs, nb);
        assert_eq!(sw, crossed, "dac~ 2 1 == crossed edges into dac~");
        let ir = |pd: &str| {
            let ctx = Context::create();
            let m = build_module_from_graph(&ctx, "m", &pdparse::parse_patch(pd).unwrap()).unwrap();
            m.print_to_string().to_string()
        };
        assert_eq!(ir(&two("dac~ 1 2", 0, 1)), ir(&two("dac~", 0, 1)));
        assert_eq!(
            ir(&pd36(&["osc~ 440", "dac~ 1"], &[(0, 0, 1, 0)])),
            ir(&pd36(&["osc~ 440", "dac~"], &[(0, 0, 1, 0)]))
        );
    }

    /// Every new dac~ refusal (rc 15 path): out of range, non-integer (hvcc's
    /// `int()`), two inlets on one channel, an edge into an inlet the args lack.
    #[test]
    fn dac_args_hard_errors() {
        let one = |dac: &str| pd36(&["osc~ 440", dac], &[(0, 0, 1, 0)]);
        let e = lower_err(&one("dac~ 3"));
        assert!(e.contains("channel 3 is outside 1..2"), "{}", e);
        let e = lower_err(&one("dac~ 0 2"));
        assert!(e.contains("channel 0 is outside 1..2"), "{}", e);
        let e = lower_err(&one("dac~ 2.0"));
        assert!(e.contains("`2.0` is not an integer"), "{}", e);
        let e = lower_err(&one("dac~ left"));
        assert!(e.contains("`left` is not an integer"), "{}", e);
        let both = |dac: &str| {
            pd36(
                &["osc~ 440", "osc~ 220", dac],
                &[(0, 0, 2, 0), (1, 0, 2, 1)],
            )
        };
        let e = lower_err(&both("dac~ 1 1"));
        assert!(e.contains("inlets 0 and 1 both write channel 1"), "{}", e);
        let e = lower_err(&both("dac~ 2"));
        assert!(
            e.contains("has 1 inlet(s) but node 1 connects to inlet 1"),
            "{}",
            e
        );
    }

    /// sig~ set at the loadbang instant and after `del 7.3` (sVarf_onMessage):
    /// L = sig~ = 0.3f from sample 0, -0.6f from sample 350 (48 kHz:
    /// (u32)(7.3f * 48000 / 1000) = 350); R = osc~ * sig~. Render == ctx.
    #[test]
    fn ctl_sig_message_values() {
        let pd = pd36(
            &[
                "loadbang", "t b b", "msg 0.3", "del 7.3", "msg -0.6", "sig~ 0.7", "osc~ 440",
                "*~", "dac~",
            ],
            &[
                (0, 0, 1, 0),
                (1, 1, 2, 0),
                (1, 0, 3, 0),
                (2, 0, 5, 0),
                (3, 0, 4, 0),
                (4, 0, 5, 0),
                (6, 0, 7, 0),
                (5, 0, 7, 1),
                (5, 0, 8, 0),
                (7, 0, 8, 1),
            ],
        );
        let (l, r) = split36(&render36(&pd, 64, 10), 64);
        assert!(l[..350].iter().all(|b| *b == 0.3f32.to_bits()));
        assert!(l[350..].iter().all(|b| *b == (-0.6f32).to_bits()));
        assert!(r.iter().any(|b| *b != 0));
    }

    /// osc~ frequency / phase messages (osc~.pd's `__phasor_k~f`): a frequency
    /// change after `del 2` (96 samples at 48 kHz) leaves the first 96 samples
    /// equal to the constant osc~ and changes the rest; a loadbang phase reset
    /// changes sample 0.
    #[test]
    fn ctl_osc_messages_lower() {
        let base = pd36(&["osc~ 330", "dac~"], &[(0, 0, 1, 0)]);
        let fq = pd36(
            &["loadbang", "del 2", "msg 660", "osc~ 330", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
        );
        let (b, _) = split36(&render36(&base, 64, 10), 64);
        let (f, _) = split36(&render36(&fq, 64, 10), 64);
        assert_eq!(b[..96], f[..96]);
        assert_ne!(b[96..], f[96..]);
        let ph = pd36(
            &["loadbang", "msg 0.25", "osc~ 330", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0)],
        );
        let (p, _) = split36(&render36(&ph, 64, 2), 64);
        assert_ne!(p[0], b[0], "phase reset applied before sample 0");
    }

    /// Cycle 42 (B38) reference model of a signal-frequency osc~ (hvcc
    /// `__hv_phasor_f` + the osc~.pd cosine stage, HV_SIMD_NONE), one channel:
    /// constant input `f` (a `sig~`), initial phase bits `ph0`, sr 48000.
    fn osc_sig_model(f: f32, ph0: u32, n: usize) -> Vec<u32> {
        let f2sc = (4294967296.0f64 / 48000.0) as f32;
        let mut phase = ph0;
        (0..n)
            .map(|_| {
                let p = f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0;
                phase = phase.wrapping_add((f * f2sc) as i32 as u32);
                let x = ((p - 0.5).abs() - 0.25) * (TWO_PI as f32);
                let x2 = x * x;
                let x3 = x * x2;
                let x5 = x3 * x2;
                let s = x3.mul_add(C3 as f32, x);
                (x5.mul_add(C5 as f32, s) + 0.0).to_bits()
            })
            .collect()
    }

    /// `sig~ 1000 -> osc~ -> dac~` and `sig~ -440 -> osc~` (render + ctx ABIs,
    /// partitioned ctx) are bit-exact to the hvcc model; the creation arg is
    /// unused (sPhasor_init) and a bare `osc~` is accepted.
    #[test]
    fn osc_signal_freq_jit_bit_exact() {
        for (f, arg) in [(1000.0f32, "osc~ 220"), (-440.0, "osc~")] {
            let sig = format!("sig~ {}", f);
            let pd = pd36(
                &[&sig, arg, "dac~"],
                &[(0, 0, 1, 0), (1, 0, 2, 0), (1, 0, 2, 1)],
            );
            let (l, r) = split36(&render36(&pd, 64, 10), 64);
            let want = osc_sig_model(f, 0, 640);
            assert_eq!(l, want, "{}", f);
            assert_eq!(r, want, "{}", f);
        }
    }

    /// A loadbang phase message into a signal-frequency osc~ sets the
    /// `__phasor~f` phase before sample 0 (`sPhasor_onMessage` letIn 1).
    #[test]
    fn osc_signal_freq_phase_message() {
        let pd = pd36(
            &["loadbang", "msg 0.25", "sig~ 500", "osc~ 440", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 3, 1), (2, 0, 3, 0), (3, 0, 4, 0)],
        );
        let (l, _) = split36(&render36(&pd, 64, 4), 64);
        assert_eq!(l, osc_sig_model(500.0, 0x4000_0000, 256));
    }

    /// IR shape: the signal osc~ emits its own `oss_` values, exactly 2
    /// llvm.fma.f32 (= hvcc's 2 __hv_fma_f), the f2sc init, 0 fast-math.
    #[test]
    fn osc_signal_freq_ir_shape() {
        let ctx = Context::create();
        let pd = pd36(
            &["sig~ 1000", "osc~", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        );
        let m = build_module_from_text(&ctx, "m", &pd);
        let ll = m.print_to_string().to_string();
        assert!(
            ll.contains("%oss_stepf") && ll.contains("%oss_s2") && ll.contains("phs_f2sc"),
            "{}",
            ll
        );
        assert_eq!(ll.matches("call float @llvm.fma.f32").count(), 2, "{}", ll);
        for flag in [" fast ", " reassoc ", " contract ", " afn "] {
            assert!(!ll.contains(flag), "{}", ll);
        }
    }

    /// Every new sig~ / osc~ refusal through the lowering entry (rc 15 path).
    /// Cycle 42 (B38): `sig~ -> osc~` and a signal freq + a loadbang phase now
    /// LOWER (`osc_signal_freq_*` tests); the two signal-osc~ shapes that stay
    /// refused replace them (herr42_e01 / herr42_e02).
    #[test]
    fn ctl_sig_osc_hard_errors() {
        let e = lower_err(&pd36(
            &["loadbang", "msg 220", "sig~ 440", "osc~ 0", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 3, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
        ));
        assert!(
            e.contains(
                "osc~ (node 3) has a signal on its frequency inlet 0 and also a message edge \
                 into inlet 0 (from node 1)"
            ),
            "{}",
            e
        );
        let e = lower_err(&pd36(
            &["phasor~ 2", "sig~ 440", "osc~", "dac~"],
            &[(1, 0, 2, 0), (0, 0, 2, 1), (2, 0, 3, 0)],
        ));
        assert!(
            e.contains("osc~ (node 2) inlet 1 is connected (from node 0)"),
            "{}",
            e
        );
        let e = lower_err(&pd36(
            &["loadbang", "msg 0.5", "sig~", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0)],
        ));
        assert!(e.contains("sig~ has 1 inlet(s) in hvcc"), "{}", e);
        let e = lower_err(&pd36(
            &["loadbang", "msg 0.5", "osc~ 100", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 2), (2, 0, 3, 0)],
        ));
        assert!(e.contains("osc~ has 2 inlet(s) in hvcc"), "{}", e);
        let e = lower_err(&pd36(
            &["loadbang", "msg 0.5", "sig~ foo", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
        ));
        assert!(
            e.contains("a message-driven sig~ needs no creation arg or one number"),
            "{}",
            e
        );
        let e = lower_err(&pd36(
            &["loadbang", "msg 2", "osc~ 100", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0)],
        ));
        assert!(e.contains("osc~ phase 2 wraps"), "{}", e);
    }

    // ---- cycle 37 (B27, docs/DESIGN-args.md): creation args as hvcc's C literal ----

    /// `1 + 2^-24` is an exact binary32 MIDPOINT. Its shortest f64 repr
    /// `1.0000000596046448` is ABOVE the midpoint, so hvcc's C literal
    /// `1.0000000596046448f` rounds UP to `1 + 2^-23`, while `f64 as f32`
    /// ties-to-even DOWN to 1.0. `arg_f32` must be the C literal.
    #[test]
    fn arg_f32_is_the_c_literal_not_a_double_rounding() {
        let mid = 1.0000000596046448f64;
        assert_eq!(mid, 1.0 + 2f64.powi(-24));
        assert_eq!((mid as f32).to_bits(), 0x3F80_0000, "f64->f32 ties to even");
        assert_eq!(
            arg_f32(mid).to_bits(),
            0x3F80_0001,
            "C literal rounds the decimal"
        );
        assert_eq!(arg_f32(440.1), 440.1f32);
        assert_eq!(arg_f32(1000.3), 1000.3f32);
        assert_eq!(arg_f32(1e-7), 1e-7f32);
        assert_eq!(arg_f32(-0.3), -0.3f32);
        assert_eq!(arg_f32(440.0), 440.0f32);
    }

    /// Patch text with `{}` replaced by the arg.
    fn args_ir(tmpl: &str, arg: &str) -> String {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "argx", &tmpl.replace("{}", arg));
        let ir: String = m.print_to_string().to_string();
        drop(m);
        ir
    }

    /// One template per arg-consuming object (DESIGN-args rows). Each must lower a
    /// non-f32-exact decimal EXACTLY as the f32 hvcc's C literal denotes (the same
    /// IR as the patch written with that f32's exact decimal).
    const ARGX_TEMPLATES: &[(&str, &str)] = &[
        ("osc~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"),
        ("phasor~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"),
        ("sig~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"),
        ("*~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 *~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("+~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 +~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("clip~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 clip~ -0.5 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("lop~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 lop~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("hip~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 hip~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("bp~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 bp~ 1000 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("biquad~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 biquad~ 0 0 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
    ];

    #[test]
    fn creation_args_lower_as_hvcc_c_float_literals() {
        // (decimal in the patch, exact decimal of hvcc's f32 literal)
        let cases = [
            ("1.0000000596046448", "1.00000011920928955078125"),
            ("440.1", "440.100006103515625"),
        ];
        for (obj, tmpl) in ARGX_TEMPLATES {
            for (dec, exact) in cases {
                assert_eq!(
                    args_ir(tmpl, dec),
                    args_ir(tmpl, exact),
                    "{} {}: must lower as hvcc's f32 literal {}",
                    obj,
                    dec,
                    exact
                );
            }
        }
    }

    /// Discrimination: the midpoint arg is NOT lowered as 1.0 (what `as f32`
    /// gave), for every object whose IR carries the value directly.
    #[test]
    fn midpoint_arg_is_not_ties_to_even() {
        for (obj, tmpl) in ARGX_TEMPLATES {
            assert_ne!(
                args_ir(tmpl, "1.0000000596046448"),
                args_ir(tmpl, "1"),
                "{}: 1.0000000596046448 must not lower as 1.0",
                obj
            );
        }
    }

    /// `osc~ 440.1`: the phase increment is `(i32)((double)440.1f * (2^32/sr))`
    /// (hvcc `sPhasor_k_updateFrequency`), NOT from the f64 440.1 (cycle-36 f1).
    #[test]
    fn osc_frac_freq_increment_from_f32_literal() {
        let t = ARGX_TEMPLATES[0].1;
        let ir = args_ir(t, "440.1");
        let want = format!("{:?}", 440.1f32 as f64); // 440.1000061035156
        assert!(
            ir.contains("0x407B8199A0000000"),
            "osc~ 440.1 must carry the f32-exact double {} (0x407B8199A0000000):\n{}",
            want,
            ir
        );
        // The cycle-36 defect: the raw f64 440.1 (0x407B81999999999A) as the factor.
        assert!(
            !ir.contains("0x407B81999999999A"),
            "f64 440.1 must not reach the IR"
        );
    }

    /// delwrite~ / delread~ ms and `del` times go through the same literal.
    #[test]
    fn delay_ms_args_lower_as_c_float_literals() {
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 delwrite~ q 100;\n\
                 #X obj 0 0 delread~ q {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        assert_eq!(args_ir(t, "10.7"), args_ir(t, "10.69999980926513671875"));
        assert_eq!(
            args_ir(t, "1.0000000596046448"),
            args_ir(t, "1.00000011920928955078125")
        );
        let (_, ms) = delay_args(
            &pdparse::parse_patch(&t.replace("{}", "1.0000000596046448"))
                .unwrap()
                .nodes[2],
        )
        .unwrap();
        assert_eq!(ms.to_bits(), 0x3F80_0001);
    }

    // ---- cycle 38 (w1-sigbr): throw~/catch~, samphold~, the mtof~ family ----

    /// A 1-throw `throw~ a`/`catch~ a` patch lowers to the SAME IR as the
    /// `s~ a`/`r~ a` spelling (hvcc: same send/receive objects, other prefix).
    #[test]
    fn throwcatch_single_is_sendrecv_alias() {
        let tc = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440.1;\n#X obj 0 0 *~ 0.3;\n\
                  #X obj 0 0 throw~ a;\n#X obj 0 0 catch~ a;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";
        let sr = tc.replace("throw~ a", "s~ a").replace("catch~ a", "r~ a");
        let ctx = Context::create();
        let a = build_from_text(&ctx, "tc", tc);
        assert!(a.verify().is_ok(), "{:?}", a.verify().err());
        let b = build_from_text(&ctx, "tc", &sr);
        assert_eq!(ir_body(&a), ir_body(&b));
        assert!(!ir_body(&a).contains("srvar"));
    }

    /// `throw~ a` and `s~ a` are DIFFERENT names (`thrwctch_sig_a` vs
    /// `sndrcv_sig_a`): catch~ a hears only the throw, r~ a only the send.
    #[test]
    fn throwcatch_namespace_is_distinct_from_sendrecv() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0.25;\n#X obj 0 0 throw~ a;\n\
                  #X obj 0 0 sig~ -0.75;\n#X obj 0 0 s~ a;\n#X obj 0 0 catch~ a;\n#X obj 0 0 r~ a;\n\
                  #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 6 0;\n\
                  #X connect 5 0 6 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ns", pd);
        let (l, r) = split_lr(&jit_render(&m, 16), 16);
        assert!(
            l.iter().all(|x| x.to_bits() == 0.25f32.to_bits()),
            "{:?}",
            l
        );
        assert!(
            r.iter().all(|x| x.to_bits() == (-0.75f32).to_bits()),
            "{:?}",
            r
        );
    }

    /// 3 throws into one catch~: hvcc's `r0 + (r1 + r2)` (generated C, evidence
    /// tc3/tc14), NOT the left fold. 1e8 + (-1e8 + 20.5) = 16 in f32, while the
    /// left fold gives 20.5: the IR must produce 16 bit-exactly. 4 throws:
    /// `r0 + ((r1 + r2) + r3)`.
    #[test]
    fn throwcatch_sum_order_is_hvcc_cascade() {
        let h = "#N canvas 0 0 1 1 10;\n";
        let three = format!(
            "{h}#X obj 0 0 sig~ 1e+08;\n#X obj 0 0 throw~ b;\n#X obj 0 0 sig~ -1e+08;\n\
             #X obj 0 0 throw~ b;\n#X obj 0 0 sig~ 20.5;\n#X obj 0 0 throw~ b;\n#X obj 0 0 catch~ b;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
             #X connect 6 0 7 0;\n"
        );
        let (a, b, c) = (1e8f32, -1e8f32, 20.5f32);
        assert_ne!((a + (b + c)).to_bits(), ((a + b) + c).to_bits());
        let ctx = Context::create();
        let m = build_from_text(&ctx, "t3", &three);
        let (l, _) = split_lr(&jit_render(&m, 8), 8);
        assert!(
            l.iter().all(|x| x.to_bits() == (a + (b + c)).to_bits()),
            "{:?}",
            l
        );
        let four = three.replace(
            "#X obj 0 0 catch~ b;\n#X obj 0 0 dac~;\n",
            "#X obj 0 0 catch~ b;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 3e+07;\n#X obj 0 0 throw~ b;\n",
        ) + "#X connect 8 0 9 0;\n";
        let d = 3e7f32;
        let m = build_from_text(&ctx, "t4", &four);
        let (l, _) = split_lr(&jit_render(&m, 8), 8);
        let want = a + ((b + c) + d);
        assert_ne!(want.to_bits(), (a + (b + (c + d))).to_bits());
        assert!(l.iter().all(|x| x.to_bits() == want.to_bits()), "{:?}", l);
    }

    /// Feedback with 2 throws (tc5 shape without lop~): throw 0 = phasor~ (its
    /// write precedes the catch~'s chain -> CURRENT), throw 1 = catch~ * 0.45
    /// (its own chain -> PREVIOUS sample): y[n] = ph[n] + 0.45 * y[n-1]. JIT
    /// bit-exact over 3 blocks; one var slot (only the delayed throw).
    #[test]
    fn throwcatch_feedback_mixes_current_and_delayed() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 throw~ a;\n\
                  #X obj 0 0 catch~ a;\n#X obj 0 0 dac~;\n#X obj 0 0 *~ 0.45;\n#X obj 0 0 throw~ a;\n\
                  #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";
        let bs = 40;
        let n = 3 * bs;
        let ph = hvcc_phasor_ref(100.0, n);
        let ctx = Context::create();
        let m = build_from_text(&ctx, "fb", pd);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("%srvar0 = alloca float").count(), 1, "{}", ir);
        assert!(!ir.contains("%srvar1 = alloca"), "{}", ir);
        let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let mut y = 0.0f32;
        for i in 0..n {
            y = ph[i] + y * 0.45f32;
            assert_eq!(l[i].to_bits(), y.to_bits(), "i={}", i);
            assert_eq!(r[i].to_bits(), 0);
        }
    }

    /// throw~/catch~ shapes hvcc rejects or pdlang does not reproduce are hard
    /// errors with NEW messages; s~/r~ refusals (3 sends) are unchanged.
    #[test]
    fn throwcatch_out_of_scope_is_error() {
        let h = "#N canvas 0 0 1 1 10;\n";
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 220;\n#X obj 0 0 throw~ a;\n#X obj 0 0 catch~ a;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 osc~ 3;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 2 0;\n"
        ));
        assert!(
            e.contains("catch~ (node 2) has an incoming edge (from node 4)"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 220;\n#X obj 0 0 throw~ a;\n#X obj 0 0 catch~ b;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
        ));
        assert!(
            e.contains("catch~ (node 2) `b` has no connected throw~"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n\
             #X obj 0 0 r~ m;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
             #X connect 0 0 3 0;\n#X connect 4 0 5 0;\n"
        ));
        assert!(
            e.contains("r~ (node 4) `m` has 3 connected s~: only 1 or 2"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 r~ none;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n"
        ));
        assert!(
            e.contains("r~ (node 0) `none` has no connected s~"),
            "{}",
            e
        );
    }

    /// samphold~ = hvcc `__del1~f` + `__lt~f` + `__samphold~f` (HV_SIMD_NONE):
    /// d = c[n-1] (c[-1] = 0); if c[n] < d { s = x[n] }; out = s (s starts 0).
    /// x = phasor~ 230 * 3 (so it varies), c = phasor~ 1700 (wraps often). JIT
    /// bit-exact over 3 blocks; two zeroed cells, one `fcmp olt`, no fma.
    #[test]
    fn samphold_jit_bit_exact_vs_hvcc_kernel() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 230;\n#X obj 0 0 *~ 3;\n\
                  #X obj 0 0 phasor~ 1700;\n#X obj 0 0 samphold~;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n";
        let bs = 37;
        let n = 3 * bs;
        let x: Vec<f32> = hvcc_phasor_ref(230.0, n)
            .iter()
            .map(|v| v * 3.0f32)
            .collect();
        let c = hvcc_phasor_ref(1700.0, n);
        let ctx = Context::create();
        let m = build_from_text(&ctx, "sh", pd);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%samphold0_x1 = alloca float"), "{}", ir);
        assert!(ir.contains("%samphold0_s = alloca float"), "{}", ir);
        assert_eq!(ir.matches("fcmp olt").count(), 1, "{}", ir);
        assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
        let (l, _) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let (mut d, mut s) = (0.0f32, 0.0f32);
        let mut held = 0;
        for i in 0..n {
            let lt = c[i] < d;
            d = c[i];
            if lt {
                s = x[i];
                held += 1;
            }
            assert_eq!(l[i].to_bits(), s.to_bits(), "i={}", i);
        }
        assert!(held > 2, "the control must wrap several times");
    }

    /// samphold~ shapes outside the proven scope are hard errors (new messages).
    #[test]
    fn samphold_out_of_scope_is_error() {
        let h = "#N canvas 0 0 1 1 10;\n";
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 1234;\n#X obj 0 0 samphold~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        ));
        assert!(
            e.contains("samphold~ (node 1) inlet 1 is unconnected"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 1234;\n#X obj 0 0 phasor~ 9;\n#X obj 0 0 samphold~ 1;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n"
        ));
        assert!(
            e.contains("samphold~ (node 2) has creation arguments"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 1234;\n#X obj 0 0 phasor~ 9;\n#X obj 0 0 samphold~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 1 0 2 2;\n\
             #X connect 2 0 3 0;\n"
        ));
        assert!(
            e.contains("samphold~ (node 2) inlet 2 is connected"),
            "{}",
            e
        );
    }

    /// mtof~ / dbtopow~ / dbtorms~ = hvcc's libs/pd bodies over `*~ k`, `-~ k`,
    /// `exp~` (= `expf`), constants as C float literals: JIT bit-exact vs the
    /// same f32 op chain in Rust (`f32::exp` = libm `expf`, like the JIT's
    /// `llvm.exp.f32`); no fma, one `llvm.exp.f32` per object.
    // The constants are hvcc's C float literals verbatim (rounded once to f32).
    #[allow(clippy::excessive_precision)]
    #[test]
    fn mtof_family_jit_bit_exact() {
        for (obj, x) in [
            ("mtof~", 69.37f32),
            ("mtof~", 12.25),
            ("dbtopow~", 77.75),
            ("dbtorms~", 93.5),
            ("dbtorms~", 101.125),
        ] {
            let pd = format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            );
            let want = match obj {
                "mtof~" => (x * 0.057762265046662f32).exp() * 8.175798915643707f32,
                "dbtopow~" => ((x - 100.0f32) * 0.230258509299405f32).exp(),
                _ => ((x - 100.0f32) * 0.115129254649702f32).exp(),
            };
            let ctx = Context::create();
            let m = build_from_text(&ctx, "mt", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.matches("call float @llvm.exp.f32").count(), 1, "{}", ir);
            assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
            let (l, _) = split_lr(&jit_render(&m, 8), 8);
            assert!(
                l.iter().all(|v| v.to_bits() == want.to_bits()),
                "{} {:?} {}",
                obj,
                l,
                want
            );
        }
    }

    /// Cycle 41 (B33): hvcc's `__log2~f` = `1.442695040888963f * logf(x)` is ONE
    /// `nobuiltin` call to the external libm `logf` (not `llvm.log*`, not
    /// `log2f`) then ONE `fmul` by the binary32 0x3FB8AA3B; no fast-math flag.
    /// ftom~ has 0 fma, powtodb~ / rmstodb~ 1 each (hvcc's fused `*~ k -> +~ 100`).
    #[test]
    fn log2_family_ir_shape() {
        assert_eq!(
            "1.442695040888963".parse::<f32>().unwrap().to_bits(),
            0x3FB8_AA3B
        );
        assert_eq!(LOG2_K.to_bits(), 0x3FB8_AA3B);
        for (obj, nfma) in [("ftom~", 0), ("powtodb~", 1), ("rmstodb~", 1)] {
            let pd = format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            );
            let ctx = Context::create();
            let m = build_from_text(&ctx, "l2", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert!(ir.contains("declare float @logf(float)"), "{}", ir);
            assert_eq!(ir.matches("= call float @logf(float ").count(), 1, "{}", ir);
            let call = ir
                .lines()
                .find(|l| l.contains("= call float @logf("))
                .unwrap();
            let attr = call.rsplit(' ').next().unwrap();
            assert!(attr.starts_with('#'), "{}", call);
            assert!(
                ir.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                "{}",
                ir
            );
            let lv = call.split('=').next().unwrap().trim();
            assert!(
                ir.contains(&format!("= fmul float f0x3FB8AA3B, {lv}\n")),
                "{}",
                ir
            );
            assert!(!ir.contains("@llvm.log"), "{}", ir);
            assert!(!ir.contains("log2f"), "{}", ir);
            assert_eq!(
                ir.matches("call float @llvm.fma.f32(").count(),
                nfma + 2, // osc~'s own two fmas
                "{}",
                ir
            );
            assert!(
                !ir.lines().any(|l| l.contains(" fmul ")
                    && (l.contains(" fast ") || l.contains(" afn ") || l.contains(" contract "))),
                "{}",
                ir
            );
        }
    }

    /// ftom~ / powtodb~ / rmstodb~ JIT values are bit-exact vs the same f32 op
    /// chain in Rust over libm `logf` (`f32::ln`, black-boxed so rustc cannot
    /// fold it), incl. inputs <= 0 (ftom~ -inf; powtodb~ / rmstodb~ 0) and +inf.
    #[allow(clippy::excessive_precision)]
    #[test]
    fn log2_family_jit_bit_exact() {
        let log2 = |v: f32| LOG2_K * std::hint::black_box(v).ln();
        for obj in ["ftom~", "powtodb~", "rmstodb~"] {
            for x in [440.0f32, 1.0, 0.03125, 1e-3, 0.0, -2.5, 1e-40, 3e38] {
                let pd = format!(
                    "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x:e};\n#X obj 0 0 {obj};\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
                );
                let m0 = x.max(0.0);
                let want = match obj {
                    "ftom~" => log2(m0 * 0.122312205855086f32) * 12.0f32,
                    "powtodb~" => log2(m0).mul_add(3.010299956639812f32, 100.0).max(0.0),
                    _ => log2(m0).mul_add(6.020599913279624f32, 100.0).max(0.0),
                };
                let ctx = Context::create();
                let m = build_from_text(&ctx, "l2j", &pd);
                assert!(m.verify().is_ok(), "{:?}", m.verify().err());
                let (l, _) = split_lr(&jit_render(&m, 8), 8);
                assert!(
                    l.iter().all(|v| v.to_bits() == want.to_bits()),
                    "{} x={} {:?} want {}",
                    obj,
                    x,
                    l,
                    want
                );
            }
        }
    }

    /// Cycle 41: the ftom~ / powtodb~ / rmstodb~ shapes pdlang still refuses
    /// (`log2_family_checks`: a creation arg, an inlet-1 edge, no inlet-0
    /// signal); a mtof~ creation arg or a second inlet edge too.
    #[test]
    fn mtof_family_out_of_scope_is_error() {
        let h = "#N canvas 0 0 1 1 10;\n";
        for obj in ["ftom~", "powtodb~", "rmstodb~"] {
            let e = lower_err(&format!(
                "{h}#X obj 0 0 sig~ 440;\n#X obj 0 0 {obj} 3;\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ));
            assert!(
                e.contains(&format!(
                    "{obj} (node 1) has 1 creation argument(s): hvcc's libs/pd/{obj}.pd reads no"
                )),
                "{}",
                e
            );
            let e = lower_err(&format!(
                "{h}#X obj 0 0 sig~ 440;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n"
            ));
            assert!(
                e.contains(&format!(
                    "{obj} (node 1) inlet 1 is connected (from node 0): hvcc's"
                )),
                "{}",
                e
            );
            let e = lower_err(&format!(
                "{h}#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n"
            ));
            assert!(
                e.contains(&format!("{obj} (node 0) has no signal into inlet 0")),
                "{}",
                e
            );
        }
        let e = lower_err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 60;\n#X obj 0 0 mtof~ 3;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert!(e.contains("mtof~ (node 1) has creation arguments"), "{}", e);
        let e = lower_err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 60;\n#X obj 0 0 dbtopow~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        );
        assert!(
            e.contains("dbtopow~ (node 1) inlet 1 is connected"),
            "{}",
            e
        );
    }

    /// Cycle 39 (task 39.1): hvcc's test-print.pd (no dac~): the ctx module
    /// imports `pdlang_host_print`, calls it 8 times from `pdlang_init` with the
    /// ctx pointer and ts 0, renders silence; the render ABI passes NULL. A
    /// patch without `print` has no import, and a dac~-less patch without
    /// `print` keeps the historical error.
    #[test]
    fn print_host_import_only_with_print() {
        let pd = "#N canvas 231 101 279 228 10;\n#X obj 33 124 t;\n#X obj 61 124 t b b;\n\
            #X obj 33 32 loadbang;\n#X obj 182 179 print B;\n#X obj 33 178 print A;\n\
            #X obj 106 125 t a a;\n#X msg 155 93 0.5;\n#X obj 155 124 t f f;\n\
            #X msg 76 94 symbol dog;\n#X obj 33 54 t b b b b;\n#X connect 0 0 4 0;\n\
            #X connect 0 1 3 0;\n#X connect 1 0 4 0;\n#X connect 1 1 3 0;\n#X connect 2 0 9 0;\n\
            #X connect 5 0 4 0;\n#X connect 5 1 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 4 0;\n\
            #X connect 7 1 3 0;\n#X connect 8 0 5 0;\n#X connect 9 0 0 0;\n#X connect 9 1 1 0;\n\
            #X connect 9 2 8 0;\n#X connect 9 3 6 0;\n";
        let patch = pdparse::parse_patch(pd).unwrap();
        let ctx = Context::create();
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx lowers");
        assert!(c.verify().is_ok());
        let ir = c.print_to_string().to_string();
        assert!(ir.contains("declare void @pdlang_host_print(ptr, ptr, i32, ptr, i32)"));
        assert_eq!(
            ir.matches("call void @pdlang_host_print(ptr %ctx, ")
                .count(),
            8,
            "{}",
            ir
        );
        assert_eq!(ir.matches(", i32 0, ptr @pdlang_print_atoms").count(), 8);
        let r = build_module_from_graph(&ctx, "r", &patch).expect("render lowers");
        assert!(r.verify().is_ok());
        let ir = r.print_to_string().to_string();
        assert_eq!(
            ir.matches("call void @pdlang_host_print(ptr null, ")
                .count(),
            8
        );
        // no print -> no import (test-osc.pd through the graph walk and a control patch)
        let osc = build_from_text(&ctx, "o", TEST_OSC_PD)
            .print_to_string()
            .to_string();
        assert!(!osc.contains("pdlang_host_print"));
        let line = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1 20;\n\
            #X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
        let lp = pdparse::parse_patch(line).unwrap();
        let li = build_ctx_module_from_graph_seeded(&ctx, "l", &lp, None)
            .unwrap()
            .print_to_string()
            .to_string();
        assert!(!li.contains("pdlang_host_print") && !li.contains("pdlang_print_"));
        // dac~-less, print-less: the historical error, not a control error
        let nodac =
            pdparse::parse_patch(&line.replace("#X obj 0 0 dac~;\n", "#X obj 0 0 f;\n")).unwrap();
        let e = build_module_from_graph(&ctx, "n", &nodac).unwrap_err();
        assert_eq!(e, "patch has no dac~ node");
    }
