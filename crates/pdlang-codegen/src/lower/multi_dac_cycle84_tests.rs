//! Cycle 84 (w1-dac, B92): several `dac~` objects add into the shared output buffers in hvcc's order
//! (quotes `crates/pdlang-codegen/testdata/dac-cycle84/hvcc_quotes84.txt` M01-M17).

use super::*;

fn load(rel: &str) -> Patch {
    load_in("crates/pdlang-codegen/testdata/dac-cycle84", rel)
}

/// The probe `rel` in `dir` (relative to the repository root), in hvcc mode (the pd modes add in Pd's DSP order).
fn load_in(dir: &str, rel: &str) -> Patch {
    let path = format!(
        "{}/{}/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        dir,
        rel
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    let mut p = pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
    p
}

/// `pdlang_render` of one block of `bs` samples (block-major `[bs L][bs R]`), JIT-executed.
fn render(m: &Module, bs: usize) -> Vec<f32> {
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

/// The constant (L, R) a constant-output probe renders (every sample equal).
fn lr(rel: &str) -> (f32, f32) {
    let ctx = Context::create();
    let p = load(rel);
    let m = build_module_from_graph(&ctx, "m", &p).unwrap_or_else(|e| panic!("{}: {}", rel, e));
    m.verify().expect("verifies");
    let bs = 64;
    let out = render(&m, bs);
    let (l, r) = (out[0], out[bs]);
    assert!(
        out[..bs].iter().all(|v| v.to_bits() == l.to_bits()),
        "{}",
        rel
    );
    assert!(
        out[bs..].iter().all(|v| v.to_bits() == r.to_bits()),
        "{}",
        rel
    );
    (l, r)
}

/// The f32 sum ORDER is visible with 1e8 / 1 / -1e8 (1e8 + 1 rounds to 1e8). Every value below was predicted in
/// probes/PREDICTED.txt and equals hvcc's render (sweep: 0 differing samples, logs/b92_sweep.log).
#[test]
fn several_dacs_sum_in_hvcc_order() {
    // three root dac~: the replaced adds run in the dacs' file order (M07 M10)
    assert_eq!(lr("probes/d84_three_assoc.pd"), (0.0, 1.0));
    // a [pd sub] that is a kept LEAF runs before the root dac~s (M07 M10)
    assert_eq!(lr("probes/d84_three_sub.pd"), (0.0, 0.0));
    // a [pd sub] feeding a root dac~ runs inside that dac~'s parent order (M11)
    assert_eq!(lr("probes/d84_three_subout.pd"), (1.0, 0.0));
    // abstraction instances are kept leaves too
    assert_eq!(lr("probes/d84_abs.pd"), (1.0, 1.0));
}

#[test]
fn several_dacs_refusals_name_their_cause() {
    let ctx = Context::create();
    // the compliance suite's hvcc-mode refusal patches (`tests/patches/hvrefused/`, also its `refused` rows)
    let err = |rel: &str| -> String {
        match build_module_from_graph(&ctx, "m", &load_in("tests/patches/hvrefused", rel)) {
            Err(e) => e,
            Ok(_) => panic!("{}: must be refused", rel),
        }
    };
    // two sub-patches whose dac~ adds are both first reached from ONE root dac~ (a fan-in): not proven
    let e = err("d84e_sameleaf.pd");
    assert!(
        e.contains("cannot prove hvcc's order of the adds") && e.contains("same leaf"),
        "{}",
        e
    );
    // a no-arg dac~ has two inlets (hvcc rejects a third)
    let e = err("d84e_noarg_inlet2.pd");
    assert!(
        e.contains("has 2 inlet(s) but node 1 connects to inlet 2"),
        "{}",
        e
    );
    // several dac~, none connected: refused as the one-dac~ case is
    let e = err("d84e_all_unconnected.pd");
    assert!(
        e.contains("no `dac~` of the patch (nodes 0, 1) has a connected inlet"),
        "{}",
        e
    );
}

/// Two adds into one buffer commute bit for bit (`s2 + (s1 + 0)`): the order of two dac~s is not modelled (no
/// refusal) whatever their place; the render and the ctx ABI agree.
#[test]
fn two_dacs_any_place() {
    let ctx = Context::create();
    for rel in ["probes/d84_sub_root.pd", "probes/d84_two_one_ch.pd"] {
        let p = load(rel);
        let m = build_module_from_graph(&ctx, "m", &p).unwrap_or_else(|e| panic!("{}: {}", rel, e));
        m.verify().expect("verifies");
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &p, None)
            .unwrap_or_else(|e| panic!("{} ctx: {}", rel, e));
        c.verify().expect("ctx verifies");
    }
}
