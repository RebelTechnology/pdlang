//! Under `-fcompat=libpd` / `pdlang`, the signal fan-in into a queue-lowered
//! `snapshot~` / `threshold~` / `env~` is summed in Pd's DSP chain order (`resolve::pd_fanin_order`), and Pd's chain
//! order is known for nested patches too (`delay::pd_dsp_order`: each canvas sorted on its own, a sub-canvas's chain
//! added where its box is scheduled). hvcc mode keeps hvcc's rules. Probes and Pd's values:
//! `crates/pdlang-codegen/testdata/pdsnapfanin/` (each probe's sum cancels exactly: 0 in one order, 0.5 in the other).
use super::*;
use inkwell::context::Context;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn probe(rel: &str) -> String {
    format!("{}/{}", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."), rel)
}

fn load(rel: &str, mode: CompatMode) -> Patch {
    let path = probe(rel);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

/// The ctx module of `p` at 48 kHz, `blocks` calls of 64 frames; returns the output of the last call.
fn last_block(p: &Patch, blocks: usize) -> Result<Vec<f32>, String> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None)?;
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
    for _ in 0..blocks {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    }
    Ok(out)
}

/// Every output sample of the last of `blocks` blocks is `want` (both channels carry the same signal).
fn assert_out(rel: &str, mode: CompatMode, blocks: usize, want: f32) {
    let out = last_block(&load(rel, mode), blocks).expect("builds");
    assert!(
        out.iter().all(|x| (x - want).abs() < 1e-3),
        "{} {:?}: want {} got {:?}",
        rel,
        mode,
        want,
        &out[..4]
    );
}

const A: &str = "crates/pdlang-codegen/testdata/pdsnapfanin/probes";

#[test]
fn pd_modes_sum_a_snapshot_fanin_in_chain_order() {
    let l1 = "crates/pdlang-codegen/testdata/pdsigdup/probes/l1_snapshot_fanin.pd";
    let a2 = format!("{}/a2_snapshot_fanin_swap.pd", A);
    for m in PD {
        assert_out(l1, m, 20, 0.0);
        assert_out(&a2, m, 20, 0.5);
    }
    // hvcc mode keeps InletOrder (connection order): the other result of each.
    assert_out(l1, CompatMode::Hvcc, 20, 0.5);
    assert_out(&a2, CompatMode::Hvcc, 20, 0.0);
}

#[test]
fn pd_modes_sum_a_threshold_fanin_in_chain_order() {
    // threshold~ 0.25: Pd's sum 0 never triggers (a3), 0.5 triggers (a4: the message 1 reaches the dac~).
    for m in PD {
        assert_out(&format!("{}/a3_threshold_fanin.pd", A), m, 20, 0.0);
        assert_out(&format!("{}/a4_threshold_fanin_swap.pd", A), m, 20, 1.0);
    }
}

#[test]
fn pd_modes_accept_an_env_fanin_and_hvcc_mode_refuses_it() {
    let a5 = format!("{}/a5_env_fanin.pd", A);
    for m in PD {
        assert_out(&a5, m, 40, 0.0);
    }
    let e = last_block(&load(&a5, CompatMode::Hvcc), 1).expect_err("hvcc mode refuses");
    assert!(
        e.contains("signal fan-in into a signal -> control object"),
        "{}",
        e
    );
}

/// Pd's value of each nested probe (the vanilla Pd render, `logs/probes-*-n.txt`).
const NESTED: [(&str, f32); 8] = [
    ("n1_sub_inner", 0.0),
    ("n2_sub_outlet_mid", 0.0),
    ("n3_sub_outlet_last", 0.5),
    ("n4_sub_inlet", 0.5),
    ("n5_sub_group", 0.5),
    ("n6_sub_nested2", 0.0),
    ("n7_abs_outlet_mid", 0.0),
    ("n8_abs_inlet", 0.5),
];

#[test]
fn pd_modes_sum_a_nested_fanin_in_chain_order() {
    for (name, want) in NESTED {
        let rel = format!("{}/{}.pd", A, name);
        for m in PD {
            assert!(
                super::delay::pd_dsp_order(&load(&rel, m)).is_some(),
                "{}: an order",
                name
            );
            assert_out(&rel, m, 4, want);
        }
    }
}

#[test]
fn nested_chain_order_adds_a_sub_canvas_where_its_box_is_scheduled() {
    // n2: root sig~ -1e8 (0), [pd sub] (1: sig~ 1e8 -> outlet~), sig~ 0.5 (2), dac~ (3). Newest first: sig~ 0.5,
    // then the box (its sig~ then its outlet~), then sig~ -1e8, then dac~.
    let p = load(&format!("{}/n2_sub_outlet_mid.pd", A), CompatMode::Libpd);
    let ord = super::delay::pd_dsp_order(&p).expect("an order");
    let name = |i: usize| {
        p.node(NodeId::new(i))
            .map(|n| n.name.clone())
            .unwrap_or_default()
    };
    let names: Vec<String> = ord.iter().map(|&i| name(i.index())).collect();
    assert_eq!(
        names,
        vec!["sig~", "sig~", pdparse::SIG_LET_OUT, "sig~", "dac~"],
        "{:?}",
        ord
    );
    assert_eq!(ord[0], NodeId::new(2));
    assert_eq!(ord[3], NodeId::new(0));
}
