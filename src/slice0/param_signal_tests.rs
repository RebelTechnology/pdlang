    //! Cycle 59 (w1-paramsig, B67): the run-time queue drives the signal graph through state cells
    //! (`harness/evidence/paramsig-cycle59/hvcc_quotes.txt` [S1]-[S4] [Q2]).
    use super::*;

    fn ir(pd: &str) -> String {
        let ctx = Context::create();
        let p = crate::pdparse::parse_patch(pd).expect("parses");
        let m = build_ctx_module_from_graph_opts(&ctx, "t", &p, None, 192_000).expect("lowers");
        let s = m.print_to_string().to_string();
        // The module borrows `ctx`: drop it before `ctx` goes (a tail expression would outlive it).
        drop(m);
        s
    }

    const HEAVYTEST_SHAPE: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r Osc1 @owl A;\n#X obj 0 0 *~ 2000;\n\
        #X obj 0 0 osc~;\n#X obj 0 0 r Osc3 @owl C;\n#X obj 0 0 osc~;\n#X obj 0 0 +~;\n#X obj 0 0 dac~;\n\
        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n\
        #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";

    #[test]
    fn queue_cells_are_read_in_the_sample_loop_and_written_by_the_dispatch() {
        let s = ir(HEAVYTEST_SHAPE);
        assert!(s.contains("pdlang_q_run"));
        assert!(
            s.contains("%qsig.v = load float"),
            "the var read per sample"
        );
        assert!(
            s.contains("%qosc_inc.v = load i32"),
            "the osc~ increment read per sample"
        );
        // the dispatch: f * (2^32 / sr) in double, fptosi to i32.
        assert!(s.contains("two32_over_sr") && s.contains("fptosi double"));
        // the osc~ init increment stored into its queue cell by init.
        assert!(s.contains("q.oscinc"));
    }

    #[test]
    fn mtof_on_a_parameter_calls_libm_powf_nobuiltin() {
        let pd =
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 r N @hv_param 0 127 60;\n#X obj 0 0 mtof;\n\
                  #X obj 0 0 osc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n";
        let s = ir(pd);
        assert!(
            s.contains("declare float @powf(float, float)"),
            "{}",
            &s[..400.min(s.len())]
        );
        assert!(s.contains("call float @powf(") && s.contains("nobuiltin"));
        assert!(
            !s.contains("llvm.pow"),
            "no LLVM pow intrinsic (D-OP1: the libm call)"
        );
    }

    #[test]
    fn a_patch_without_the_coupling_has_no_queue_signal_reads() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r A @hv_param;\n#X obj 0 0 print A;\n\
                  #X obj 0 0 osc~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
        let s = ir(pd);
        assert!(!s.contains("qsig.v") && !s.contains("qosc_inc.v") && !s.contains("q.oscinc"));
    }

    /// Cycle 60 (B69): a run-time `sin` / `exp` / `atan2` is ONE nobuiltin libm call each (D-OP1, no LLVM sin / exp
    /// intrinsic); the int ops convert with the defined `llvm.fptosi.sat` (never a bare `fptosi`, poison out of
    /// range), and the queue drives a `sig~` / `osc~` with NO host parameter in the patch (j44's shape).
    #[test]
    fn runtime_unops_call_libm_and_int_ops_use_fptosi_sat() {
        let dir = format!(
            "{}/../harness/evidence/queueops-cycle60/probes",
            env!("CARGO_MANIFEST_DIR")
        );
        let rd = |s: &str| std::fs::read_to_string(format!("{}/{}.pd", dir, s)).unwrap();
        let e = ir(&rd("p60e_witch_ramp_sin_into_sig"));
        assert!(e.contains("call float @sinf(") && e.contains("nobuiltin"));
        assert!(!e.contains("llvm.sin"), "no LLVM sin intrinsic");
        assert!(
            e.contains("qsig.v"),
            "the queue writes the sig~ cell (no host parameter)"
        );
        let c = ir(&rd("p60c_runtime_unops_domain_edges"));
        assert!(c.contains("call float @expf(") && c.contains("call float @logf("));
        assert!(!c.contains("llvm.exp") && !c.contains("llvm.log."));
        let b = ir(&rd("p60b_runtime_mod_div_negative"));
        assert!(b.contains("llvm.fptosi.sat.i32.f32"));
        assert!(!b.contains(" fptosi float"), "no bare fptosi");
        let d = ir(&rd("p60d_runtime_bitwise_logical_atan2"));
        assert!(d.contains("call float @atan2f(") && d.contains("ashr") && d.contains("shl i32"));
        let a = ir(&rd("j44_metro_counter_into_signal"));
        assert!(a.contains("qsig.v") && a.contains("q.oscinc"));
    }
