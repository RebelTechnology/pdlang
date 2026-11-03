//! Cycle 95 (w2-delfan, B-OP7 (i)): signal fan-in into `delwrite~` (hvcc quotes `harness/evidence/delfan-cycle95/hvcc_quotes95d.txt`
//! DF01-DF12; own sweep rows `harness/forms/sweep-rows-delfan.txt`).

use super::*;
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

fn plan_of(text: &str) -> Result<DelayPlan, String> {
    let p = pdparse::parse_patch(text).map_err(|e| e.to_string())?;
    DelayPlan::build(&p)
}

/// Both ABIs build and verify.
fn build_both(text: &str) -> Result<(), String> {
    let ctx = Context::create();
    let patch = pdparse::parse_patch(text).map_err(|e| e.to_string())?;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)?;
    m.verify().map_err(|e| e.to_string())?;
    let m = build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)?;
    m.verify().map_err(|e| e.to_string())?;
    Ok(())
}

/// JIT `pdlang_render` at 48 kHz: 4 blocks of 64 frames, `2 * 64 * 4` floats.
fn jit_render(text: &str) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch(text).expect("parses");
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * 4];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, 4) };
    out
}

/// 2..=6 sources, each its own `sig~ k`, into one `delwrite~`; `delread~` of the line to both `dac~` inlets.
fn n_sources(n: usize) -> String {
    let consts: Vec<String> = (0..n).map(|i| format!("sig~ {}", i + 1)).collect();
    let mut objs: Vec<&str> = consts.iter().map(|s| s.as_str()).collect();
    objs.extend(["delwrite~ a 10", "delread~ a 1", "dac~"]);
    let w = n;
    let mut conns: Vec<(usize, usize, usize, usize)> = (0..n).map(|i| (i, 0, w, 0)).collect();
    conns.push((w + 1, 0, w + 2, 0));
    conns.push((w + 1, 0, w + 2, 1));
    pd(&objs, &conns)
}

#[test]
fn fanin_two_to_six_sources_lower_in_both_abis() {
    for n in 2..=6 {
        let t = n_sources(n);
        let plan = plan_of(&t).unwrap_or_else(|e| panic!("{} sources: {}", n, e));
        assert_eq!(plan.tables.len(), 1, "{} sources", n);
        assert!(
            plan.hv_seq.is_none(),
            "top-level writer takes the historical path"
        );
        build_both(&t).unwrap_or_else(|e| panic!("{} sources: {}", n, e));
        // the sum 1 + 2 + .. + n is exact in f32 and reaches the output after the 1 ms delay
        let want = (n * (n + 1) / 2) as f32;
        let out = jit_render(&t);
        assert!(
            out[out.len() - 100..].iter().all(|x| *x == want),
            "{} sources: tail {:?} want {}",
            n,
            &out[out.len() - 4..],
            want
        );
    }
}

/// The sum ORDER: the goldens are hvcc's own renders (native and emcc), checked before this test existed
/// (`harness/evidence/delfan-cycle95/golden_check.py`): f32 spacing at 1e8 is 8, so `1e8 + 1 == 1e8`.
#[test]
fn fanin_sum_order_is_hvccs_cascade_order() {
    let big = ["sig~ 100000000", "sig~ 1", "sig~ -100000000"];
    let tail = |objs: &[&str], conns: &[(usize, usize, usize, usize)]| -> f32 {
        let out = jit_render(&pd(objs, conns));
        let t = &out[out.len() - 100..];
        assert!(t.iter().all(|x| *x == t[0]), "constant tail: {:?}", &t[..4]);
        t[0]
    };
    let mut o: Vec<&str> = big.to_vec();
    o.extend(["delwrite~ a 10", "delread~ a 1", "dac~"]);
    let out = [(4usize, 0usize, 5usize, 0usize), (4, 0, 5, 1)];
    // df03: connect order 1e8, 1, -1e8 -> (1e8 + 1) + -1e8 = 0
    let mut c = vec![(0, 0, 3, 0), (1, 0, 3, 0), (2, 0, 3, 0)];
    c.extend(out);
    assert_eq!(tail(&o, &c), 0.0);
    // df04: connect order 1e8, -1e8, 1 -> (1e8 + -1e8) + 1 = 1
    let mut c = vec![(0, 0, 3, 0), (2, 0, 3, 0), (1, 0, 3, 0)];
    c.extend(out);
    assert_eq!(tail(&o, &c), 1.0);
    // df05: `sig~ 1 -> *~ 3` connected FIRST; reduce replaces the `*~` and its outlet connection goes to the END of the
    // inlet's list: 1e8, -1e8, then 3 -> (1e8 + -1e8) + 3 = 3 (unpermuted: (3 + 1e8) + -1e8 = 0)
    let o5 = [
        "sig~ 100000000",
        "sig~ 1",
        "*~ 3",
        "sig~ -100000000",
        "delwrite~ a 10",
        "delread~ a 1",
        "dac~",
    ];
    let c5 = [
        (1, 0, 2, 0),
        (2, 0, 4, 0),
        (0, 0, 4, 0),
        (3, 0, 4, 0),
        (5, 0, 6, 0),
        (5, 0, 6, 1),
    ];
    assert_eq!(tail(&o5, &c5), 3.0);
}

/// Fan-in AND a cascade (a source from another line's reader): the historical rules refuse it, hvcc's per-graph order
/// (`hv_delay_seq`) lowers it -- probe dc04 and library patch messydelay MATCH hvcc (`rows-cascade.txt`, `plib-cascade/`).
#[test]
fn fanin_with_a_cascade_lowers_in_hvccs_per_graph_order() {
    let t = pd(
        &[
            "osc~ 300",
            "osc~ 77",
            "delwrite~ a 10",
            "delread~ a 5",
            "phasor~ 100",
            "delwrite~ b 12",
            "delread~ b 4",
            "dac~",
        ],
        &[
            (0, 0, 2, 0),
            (1, 0, 2, 0),
            (3, 0, 5, 0),
            (4, 0, 5, 0),
            (6, 0, 7, 0),
            (3, 0, 7, 1),
        ],
    );
    let plan = plan_of(&t).expect("plans");
    assert!(plan.hv_seq.is_some(), "the per-graph order was used");
    build_both(&t).expect("both ABIs");
    // and the same cascade without any fan-in keeps the historical refusal (pinned by tests::delay_hard_errors)
    let plain = pd(
        &[
            "sig~ 0.5",
            "delwrite~ a 10",
            "delread~ a 5",
            "delwrite~ b 10",
            "delread~ b 5",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0)],
    );
    assert!(plan_of(&plain).is_err());
}

#[test]
fn fanin_feedback_reader_is_read_first() {
    // osc~ and `delread~ a 5 -> *~ 0.5` both into the writer of `a`: the read is in the writer's input chain
    let t = pd(
        &[
            "osc~ 300",
            "delwrite~ a 10",
            "delread~ a 5",
            "*~ 0.5",
            "dac~",
        ],
        &[
            (0, 0, 1, 0),
            (3, 0, 1, 0),
            (2, 0, 3, 0),
            (2, 0, 4, 0),
            (2, 0, 4, 1),
        ],
    );
    let plan = plan_of(&t).expect("plans");
    assert_eq!(plan.readers.len(), 1);
    assert!(plan.readers[0].read_first);
    build_both(&t).expect("both ABIs");
    // the same fan-in with a reader NOT in the chain: write first, then read
    let t = pd(
        &[
            "osc~ 300",
            "phasor~ 100",
            "delwrite~ a 10",
            "delread~ a 5",
            "dac~",
        ],
        &[(0, 0, 2, 0), (1, 0, 2, 0), (3, 0, 4, 0), (3, 0, 4, 1)],
    );
    let plan = plan_of(&t).expect("plans");
    assert!(!plan.readers[0].read_first);
}

#[test]
fn fanin_refusals_that_remain() {
    let err = |t: String| {
        plan_of(&t)
            .err()
            .unwrap_or_else(|| panic!("expected an error"))
    };
    // no connection at all
    let e = err(pd(
        &["osc~ 300", "delwrite~ a 10", "delread~ a 5", "dac~"],
        &[(2, 0, 3, 0)],
    ));
    assert!(
        e.contains("0 connections") && e.contains("exactly one"),
        "{}",
        e
    );
    // a repeated connection from one source outlet
    let e = err(pd(
        &["osc~ 300", "delwrite~ a 10", "delread~ a 5", "dac~"],
        &[(0, 0, 1, 0), (0, 0, 1, 0), (2, 0, 3, 0)],
    ));
    assert!(e.contains("repeated") && e.contains("exactly one"), "{}", e);
    // two outlets of one object are two sources, not a repeat (an object with two signal outlets: adc~)
    // a source from ANOTHER table's reader (cascaded delay lines) with NO fan-in anywhere stays refused outside a sub-patch
    // (`tests::delay_hard_errors` pins it; the gate in `DelayPlan::build` is lifted with that test, cascade_fallback_tests.patch)
    let e = err(pd(
        &[
            "sig~ 0.5",
            "delwrite~ a 10",
            "delread~ a 5",
            "delwrite~ b 10",
            "delread~ b 5",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0)],
    ));
    assert!(e.contains("cascaded delay lines"), "{}", e);
    // an edge into any other inlet of delwrite~ stays refused
    let e = err(pd(
        &["osc~ 300", "delwrite~ a 10", "delread~ a 5", "dac~"],
        &[(0, 0, 1, 0), (0, 0, 1, 1), (2, 0, 3, 0)],
    ));
    assert!(e.contains("inlet 1 is connected"), "{}", e);
}

/// hvcc sums a REPEATED connection twice (`dup_check.log`); the hv-mode path (a delay line inside a sub-patch) has always lowered
/// it, and keeps doing so (only the top-level path refuses a repeat, see `fanin_refusals_that_remain`).
#[test]
fn repeated_connection_inside_a_sub_patch_still_lowers() {
    let text = "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 dl 0;\n#X obj 20 20 osc~ 300;\n#X obj 150 20 delwrite~ b 10;\n\
                #X obj 280 20 delread~ b 5;\n#X obj 410 20 outlet~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 0;\n\
                #X connect 2 0 3 0;\n#X restore 20 20 pd dl;\n#X obj 20 100 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
    let path = format!(
        "{}/../harness/evidence/delfan-cycle95/probes/inline.pd",
        env!("CARGO_MANIFEST_DIR")
    );
    let p = crate::pdtree::load_patch_file(&path, text).expect("loads");
    let plan = DelayPlan::build(&p).expect("plans");
    assert!(plan.hv_seq.is_some());
}

#[test]
fn fanin_inside_a_sub_patch_is_unchanged() {
    // the hv-mode path (a delay line inside a signal sub-patch) took fan-in before cycle 95: it still does, with an hv_seq
    for rel in ["df12_sub_writer.pd", "df15_sub_feedback.pd"] {
        let path = format!(
            "{}/../harness/evidence/delfan-cycle95/probes/{}",
            env!("CARGO_MANIFEST_DIR"),
            rel
        );
        let text = std::fs::read_to_string(&path).expect("probe");
        let p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
        let plan = DelayPlan::build(&p).unwrap_or_else(|e| panic!("{}: {}", rel, e));
        assert!(plan.hv_seq.is_some(), "{}", rel);
    }
}
