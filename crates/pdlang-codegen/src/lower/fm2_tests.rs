use super::*;

const SUB_READ_FIRST: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n\
        #N canvas 0 0 300 200 dly 0;\n#X obj 10 10 inlet~;\n#X obj 100 60 vd~ t;\n#X obj 100 100 outlet~;\n\
        #X obj 10 60 delwrite~ t 100;\n#X obj 100 10 sig~ 0;\n#X connect 0 0 3 0;\n#X connect 4 0 1 0;\n\
        #X connect 1 0 2 0;\n#X restore 10 50 pd dly;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
const WRITER_IN_SUB: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n#X obj 150 10 sig~ 0;\n\
        #X obj 150 50 vd~ t;\n#X obj 150 90 dac~;\n#N canvas 0 0 300 200 wr 0;\n#X obj 10 10 inlet~;\n\
        #X obj 10 60 delwrite~ t 100;\n#X connect 0 0 1 0;\n#X restore 10 50 pd wr;\n#X connect 0 0 4 0;\n\
        #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
const PINGPONG_SUB: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n\
        #N canvas 0 0 400 300 pp 0;\n#X obj 10 10 inlet~;\n#X obj 200 200 outlet~;\n\
        #X obj 10 120 delwrite~ a 100;\n#X obj 200 120 delwrite~ b 100;\n#X obj 10 160 vd~ a;\n\
        #X obj 200 160 vd~ b;\n#X obj 300 10 sig~ 0;\n#X obj 200 60 *~ 0.5;\n#X connect 0 0 2 0;\n\
        #X connect 5 0 2 0;\n#X connect 4 0 7 0;\n#X connect 7 0 3 0;\n#X connect 4 0 1 0;\n\
        #X connect 6 0 4 0;\n#X connect 6 0 5 0;\n#X restore 10 50 pd pp;\n#X obj 10 90 dac~;\n\
        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// hvcc's per-graph order and hvcc goldens: pinned to -fcompat=hvcc (the pd modes take Pd's vd~).
fn parse(pd: &str) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", pd).expect("parses");
    p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
    p
}

/// The S5 flattening records the canvas tree: `pd dly` is canvas 1, ordinal 1 of the root.
#[test]
fn canvases_recorded_by_the_s5_flattening() {
    let p = parse(SUB_READ_FIRST);
    assert_eq!(p.canvases.get(&1), Some(&(0, 1)));
    assert_eq!(p.canvases.len(), 1);
    // A flat patch records none.
    let flat = parse(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
    );
    assert!(flat.canvases.is_empty());
}

/// Inside a sub-patch the outlet~ leaf (ordinal 2) is taken before the
/// delwrite~ leaf (ordinal 3): the vd~ reads first. At the root a sub-patch writer (a kept leaf)
/// runs before dac~ (replaced, last): the vd~ reads after.
#[test]
fn hv_order_per_graph() {
    let p = parse(SUB_READ_FIRST);
    let plan = DelayPlan::build(&p).expect("plans");
    let seq = plan.hv_seq.clone().expect("hv mode");
    assert_eq!(
        seq,
        vec![DelOp::Read(plan.vds[0].node.untyped()), DelOp::Write(0)]
    );
    let p = parse(WRITER_IN_SUB);
    let plan = DelayPlan::build(&p).expect("plans");
    assert_eq!(
        plan.hv_seq.clone().expect("hv mode"),
        vec![DelOp::Write(0), DelOp::Read(plan.vds[0].node.untyped())]
    );
}

/// Cross-coupled lines (the pingpong2vd~ shape): both vd~ before both writes.
#[test]
fn hv_order_cross_coupled() {
    let p = parse(PINGPONG_SUB);
    let plan = DelayPlan::build(&p).expect("plans (a cascade is no longer refused in hv mode)");
    let seq = plan.hv_seq.clone().expect("hv mode");
    assert_eq!(seq.len(), 4);
    assert!(matches!(seq[0], DelOp::Read(_)) && matches!(seq[1], DelOp::Read(_)));
    assert!(matches!(seq[2], DelOp::Write(_)) && matches!(seq[3], DelOp::Write(_)));
}

/// A delay line in a sub-patch AND a signal send in the patch: an unconnected `s~` builds (it shares no signal path
/// with the delay line), so does a signal table writer; a `tabosc4~` is refused ("a delay line inside a signal
/// sub-patch AND ..."). The S5 check (`check_sig_subpatch`) passes a delay line inside a sub-patch.
#[test]
fn hv_mode_refusals() {
    let mixed = SUB_READ_FIRST.replace(
        "#X obj 10 90 dac~;\n",
        "#X obj 10 90 dac~;\n#X obj 200 10 s~ q;\n",
    );
    assert!(DelayPlan::build(&parse(&mixed)).is_ok());
    let table = SUB_READ_FIRST.replace(
        "#X obj 10 90 dac~;\n",
        "#X obj 10 90 dac~;\n#X obj 200 10 tabwrite~ q;\n",
    );
    assert!(DelayPlan::build(&parse(&table)).is_ok());
    let osc = SUB_READ_FIRST.replace(
        "#X obj 10 90 dac~;\n",
        "#X obj 10 90 dac~;\n#X obj 200 10 tabosc4~ q;\n",
    );
    let e = DelayPlan::build(&parse(&osc)).expect_err("refused");
    assert!(
        e.text()
            .contains("a delay line inside a signal sub-patch AND")
            && e.text().contains("tabosc4~"),
        "{}",
        e
    );
    assert!(pdlang_control::control::check_sig_subpatch(&parse(SUB_READ_FIRST)).is_ok());
    // `s~` and `throw~` inside a sub-patch pass the S5 check in hvcc mode (SendRecvPlan orders them, hvcc's `throw~`
    // being its signal send under another name prefix); a `tabplay~` keeps the order-class refusal.
    let s_in_sub = SUB_READ_FIRST.replace("delwrite~ t 100", "s~ t");
    assert!(pdlang_control::control::check_sig_subpatch(&parse(&s_in_sub)).is_ok());
    let t_in_sub = SUB_READ_FIRST.replace("delwrite~ t 100", "throw~ t");
    assert!(pdlang_control::control::check_sig_subpatch(&parse(&t_in_sub)).is_ok());
    let p_in_sub = SUB_READ_FIRST.replace("delwrite~ t 100", "tabplay~ t");
    let e = pdlang_control::control::check_sig_subpatch(&parse(&p_in_sub)).expect_err("refused");
    assert!(e.text().contains("order-dependent class"), "{}", e);
}

/// JIT the cross-coupled patch: the hand-written golden of probe p66e (hvcc native = it, measured).
#[test]
fn jit_cross_coupled_matches_hvcc_golden() {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = parse(PINGPONG_SUB);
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
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0f32; 2 * 8];
    unsafe { proc_.call(cp, out.as_mut_ptr(), 8) };
    assert_eq!(&out[..7], &[0.0, 1.0, 1.0, 1.5, 1.5, 1.75, 1.75]);
    assert_eq!(&out[8..15], &[0.0, 1.0, 1.0, 1.5, 1.5, 1.75, 1.75]);
}
