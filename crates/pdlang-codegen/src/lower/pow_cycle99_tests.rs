//! Cycle 99 (w1-pow, BACKLOG B-OP7): `pow~`, the last vanilla signal binop, is lowered as hvcc lowers it (quotes
//! `35ea9b65:harness/evidence/pow-cycle99/hvcc_quotes99.txt` PW01-PW18, hvcc's generated C for every probe in
//! `35ea9b65:harness/evidence/pow-cycle99/hvcc_c99.txt`): the base on inlet 0, the exponent a creation argument or a signal on inlet 1,
//! `llvm.pow.f32` (= libm `powf`, no guard on either operand), pd2hv's `var 0` for an unconnected left inlet, k = 0 for a
//! missing / non-number argument (with hvcc's warning), a control message into either inlet through the message-driven
//! `sig~`, a dead `pow~` removed by hv2ir, and a connection into a let `pow~` does not have refused.
//! Probes: `crates/pdlang-codegen/testdata/pow-cycle99/probes/pw*.pd`, the refused ones (pw27, pw30-pw33) the compliance suite's
//! `tests/patches/hvrefused/`; each expected signal was also measured against hvcc native and emcc by the sweep rows
//! `7b0a12d8:harness/forms/sweep-rows-pow99.txt` (harness/sweep.py), this module checks the lowering itself in the JIT.

use super::*;
use pdlang_front::pdparse::CompatMode;

fn load(rel: &str) -> Patch {
    load_in("crates/pdlang-codegen/testdata/pow-cycle99/probes", rel)
}

/// The compliance suite's hvcc-mode refusal patch `rel` (`tests/patches/hvrefused/`, also its `refused` rows).
fn hvrefused(rel: &str) -> Patch {
    load_in("tests/patches/hvrefused", rel)
}

/// The probe `rel` in `dir` (relative to the repository root), loaded in hvcc mode.
fn load_in(dir: &str, rel: &str) -> Patch {
    let path = format!(
        "{}/{}/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        dir,
        rel
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    )
}

fn from_text(text: &str) -> Patch {
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads"),
    )
}

/// `pdlang_render` of `blocks` blocks of `bs` samples (block-major `[bs L][bs R]`), JIT-executed, split to (L, R).
fn render(p: &Patch, bs: usize, blocks: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * bs * blocks];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, blocks as i32) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..blocks {
        l.extend_from_slice(&out[2 * b * bs..2 * b * bs + bs]);
        r.extend_from_slice(&out[2 * b * bs + bs..2 * b * bs + 2 * bs]);
    }
    (l, r)
}

/// The LLVM IR text of the pdlang_render module of `p`.
fn ir_of(p: &Patch) -> String {
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.print_to_string().to_string()
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

const BS: usize = 480;
const BLOCKS: usize = 12;

/// The refusal text of `build_module_from_graph` on the refusal patch `rel` (`tests/patches/hvrefused/`).
fn refusal(rel: &str) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", &hvrefused(rel));
    match r {
        Ok(_) => panic!("{}: lowers, expected a refusal", rel),
        Err(e) => e,
    }
}

/// A one-chain reference patch `<objs...> -> dac~ (left)`: each line is one object, connected in order.
fn chain_ref(objs: &[&str]) -> Patch {
    let mut t = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        t.push_str(&format!("#X obj 20 {} {};\n", 20 + 40 * i, o));
    }
    t.push_str(&format!("#X obj 20 {} dac~;\n", 20 + 40 * objs.len()));
    for i in 0..objs.len() {
        t.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    from_text(&t)
}

/// Two floats are the same powf result: equal bits, or both NaN, or within 1 ulp (the JIT's `powf` is the process's libm, the
/// reference's is Rust's `f32::powf` = the same libm, so equal bits is the expected case).
fn same_pow(a: f32, b: f32) -> bool {
    if a.is_nan() || b.is_nan() {
        return a.is_nan() && b.is_nan();
    }
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    (a.to_bits() as i64 - b.to_bits() as i64).abs() <= 1
}

/// pw01: a signal base AND a signal exponent. Expected: `powf(base, exp) * 0.2` per sample, where `base` / `exp` are the two
/// chains rendered alone (the same fused `*~ -> +~` shape on the base chain).
#[test]
fn signal_base_and_signal_exponent() {
    let (l, r) = render(&load("pw01_sig_sig.pd"), BS, BLOCKS);
    let (base, _) = render(&chain_ref(&["osc~ 110", "*~ 0.4", "+~ 1"]), BS, BLOCKS);
    let (exp, _) = render(&chain_ref(&["osc~ 55", "*~ 3"]), BS, BLOCKS);
    assert!(l.iter().any(|v| *v != 0.0), "not silent");
    for i in 0..l.len() {
        let want = base[i].powf(exp[i]) * 0.2;
        assert!(same_pow(l[i], want), "sample {}: {} != {}", i, l[i], want);
    }
    assert!(
        r.iter().all(|x| x.to_bits() == 0),
        "the right channel is +0"
    );
}

/// pw02 pw03 pw04: a creation argument is the exponent (2 of a NEGATIVE base is a real square, 0.5 and -1 of a positive base).
#[test]
fn creation_argument_is_the_exponent() {
    let cases: [(&str, &[&str], f32, f32); 3] = [
        ("pw02_k_int.pd", &["osc~ 110"], 2.0, 0.5),
        ("pw03_k_frac.pd", &["osc~ 110", "+~ 1.2"], 0.5, 0.5),
        ("pw04_k_neg.pd", &["osc~ 110", "+~ 1.2"], -1.0, 0.5),
    ];
    for (rel, base_chain, k, gain) in cases {
        let (l, _) = render(&load(rel), BS, BLOCKS);
        let (base, _) = render(&chain_ref(base_chain), BS, BLOCKS);
        for i in 0..l.len() {
            let want = base[i].powf(k) * gain;
            assert!(
                same_pow(l[i], want),
                "{} sample {}: {} != {}",
                rel,
                i,
                l[i],
                want
            );
        }
    }
}

/// pw05 pw06 pw07: k = 0 (`pow~ 0`, a bare `pow~`, `pow~ foo`): x ^ 0 = 1 for every x, so the output is the constant 0.5.
#[test]
fn zero_exponent_forms_are_one() {
    for rel in ["pw05_k_zero.pd", "pw06_noarg.pd", "pw07_symarg.pd"] {
        let (l, r) = render(&load(rel), BS, BLOCKS);
        assert!(
            l.iter().all(|x| *x == 0.5),
            "{}: left not the constant 0.5",
            rel
        );
        assert!(r.iter().all(|x| x.to_bits() == 0), "{}: right not +0", rel);
    }
}

/// pw07: hvcc's warning for the non-number argument is printed once (pd2hv, quotes99 PW02 (c)); `pow~ 0` / a bare `pow~` print none.
#[test]
fn symbol_argument_warns_like_pd2hv() {
    let w = pdlang_control::control::binop_arg_warnings(&load("pw07_symarg.pd"));
    assert_eq!(w.len(), 1, "{:?}", w);
    assert!(
        w[0].contains("\"foo\" cannot be resolved to a number. Defaulting to zero."),
        "{}",
        w[0]
    );
    assert!(pdlang_control::control::binop_arg_warnings(&load("pw06_noarg.pd")).is_empty());
    assert!(pdlang_control::control::binop_arg_warnings(&load("pw05_k_zero.pd")).is_empty());
}

/// pw08: a negative base with a fractional exponent is NaN, with no guard (quotes99 PW11 PW14): the samples where osc~ is
/// negative are NaN, the others are `powf(x, 0.5) * 0.5`.
#[test]
fn negative_base_fractional_exponent_is_nan() {
    let (l, _) = render(&load("pw08_neg_base.pd"), BS, BLOCKS);
    let (base, _) = render(&chain_ref(&["osc~ 110"]), BS, BLOCKS);
    let mut nan = 0;
    for i in 0..l.len() {
        if base[i] < 0.0 {
            assert!(
                l[i].is_nan(),
                "sample {}: {} for the base {}",
                i,
                l[i],
                base[i]
            );
            nan += 1;
        } else {
            assert!(same_pow(l[i], base[i].powf(0.5) * 0.5), "sample {}", i);
        }
    }
    assert!(
        nan > 100,
        "the cosine is negative for half the samples ({})",
        nan
    );
}

/// pw09: base 0 (`sig~ 0`) with a signal exponent: 0 ^ negative is +inf, 0 ^ 0 is 1, 0 ^ positive is 0 (powf's own cases).
#[test]
fn zero_base_follows_powf() {
    let (l, _) = render(&load("pw09_zero_base.pd"), BS, BLOCKS);
    let (exp, _) = render(&chain_ref(&["osc~ 55", "*~ 2"]), BS, BLOCKS);
    let (mut inf, mut zero, mut other) = (0, 0, 0);
    for i in 0..l.len() {
        let want = 0f32.powf(exp[i]) * 0.1;
        assert!(
            same_pow(l[i], want),
            "sample {}: {} != {} (exponent {})",
            i,
            l[i],
            want,
            exp[i]
        );
        if l[i].is_infinite() {
            inf += 1;
        } else if l[i] == 0.0 {
            zero += 1;
        } else {
            other += 1;
        }
    }
    assert!(
        inf > 100 && zero > 100,
        "inf {} zero {} other {}",
        inf,
        zero,
        other
    );
}

/// pw14: an unconnected LEFT inlet is pd2hv's `var 0` (PW02 (a)): 0 ^ x.
#[test]
fn unconnected_left_inlet_is_a_zero_base() {
    let (l, _) = render(&load("pw14_unconn_left.pd"), BS, BLOCKS);
    let (exp, _) = render(&chain_ref(&["osc~ 55", "*~ 2"]), BS, BLOCKS);
    for i in 0..l.len() {
        assert!(same_pow(l[i], 0f32.powf(exp[i]) * 0.5), "sample {}", i);
    }
}

/// pw11 pw12 pw13: fan-in on the left, the right and both inlets is the SUM of the connections (hvcc's cascade add).
#[test]
fn fan_in_sums_each_inlet() {
    // pw11: (osc~ 110 + osc~ 77) ^ 2 * 0.2 ; the exponent is the signal `sig~ 2`.
    let (l, _) = render(&load("pw11_fanin_left.pd"), BS, BLOCKS);
    let (a, _) = render(&chain_ref(&["osc~ 110"]), BS, BLOCKS);
    let (b, _) = render(&chain_ref(&["osc~ 77"]), BS, BLOCKS);
    for i in 0..l.len() {
        assert!(
            same_pow(l[i], (a[i] + b[i]).powf(2.0) * 0.2),
            "pw11 sample {}",
            i
        );
    }
    // pw12: 1.5 ^ (osc~ 55 + osc~ 33) * 0.2.
    let (l, _) = render(&load("pw12_fanin_right.pd"), BS, BLOCKS);
    let (c, _) = render(&chain_ref(&["osc~ 55"]), BS, BLOCKS);
    let (d, _) = render(&chain_ref(&["osc~ 33"]), BS, BLOCKS);
    for i in 0..l.len() {
        assert!(
            same_pow(l[i], 1.5f32.powf(c[i] + d[i]) * 0.2),
            "pw12 sample {}",
            i
        );
    }
    // pw13: (1.5 + osc~ 110) ^ (osc~ 55 + osc~ 33) * 0.2.
    let (l, _) = render(&load("pw13_fanin_both.pd"), BS, BLOCKS);
    for i in 0..l.len() {
        assert!(
            same_pow(l[i], (1.5f32 + a[i]).powf(c[i] + d[i]) * 0.2),
            "pw13 sample {}",
            i
        );
    }
}

/// pw16 pw19: a control message into the right inlet (a `msg 2.5` at load) is the same exponent as `pow~ 2.5`, bit for bit; a
/// control message into the LEFT inlet (`msg 3`, the right inlet a signal) is a constant base 3.
#[test]
fn control_messages_drive_the_inlets() {
    let (l, _) = render(&load("pw16_ctl_right.pd"), BS, BLOCKS);
    let (want, _) = render(
        &chain_ref(&["osc~ 110", "+~ 1.2", "pow~ 2.5", "*~ 0.2"]),
        BS,
        BLOCKS,
    );
    assert!(l.iter().any(|v| *v != 0.0));
    assert_eq!(bits(&l), bits(&want));
    let (l, _) = render(&load("pw19_ctl_left.pd"), BS, BLOCKS);
    let (e, _) = render(&chain_ref(&["osc~ 55", "*~ 0.5"]), BS, BLOCKS);
    for i in 0..l.len() {
        assert!(same_pow(l[i], 3f32.powf(e[i]) * 0.2), "pw19 sample {}", i);
    }
}

/// pw20: a `symbol x` message into the right inlet's var is ignored (PW16): the exponent stays at the creation argument 2.
#[test]
fn symbol_message_leaves_the_var() {
    let (l, _) = render(&load("pw20_ctl_symbol.pd"), BS, BLOCKS);
    let (want, _) = render(
        &chain_ref(&["osc~ 110", "+~ 1.2", "pow~ 2", "*~ 0.2"]),
        BS,
        BLOCKS,
    );
    assert!(l.iter().any(|v| *v != 0.0));
    assert_eq!(bits(&l), bits(&want));
}

/// pw26: a deleted `*~` (k 0, nothing on its right inlet) feeding the RIGHT inlet leaves the zero buffer as the exponent (hvcc's
/// C is `__hv_zero_f`): 2 ^ 0 = 1, times 0.3. Feeding the LEFT inlet (pw27) removes the pow~ in turn: refused, not modelled.
#[test]
fn deleted_mul_into_the_exponent_is_zero() {
    let (l, _) = render(&load("pw26_deleted_mul_right.pd"), BS, BLOCKS);
    assert!(l.iter().all(|x| *x == 0.3f32), "x ^ +0 = 1, times 0.3");
    let e = refusal("pw27_deleted_mul_left.pd");
    assert!(
        e.contains("is deleted by hvcc with its connections") && e.contains("pow~"),
        "{}",
        e
    );
}

/// pw27 in the pd modes: vanilla Pd keeps the `*~`, so the base is `x * 0` (+0 or -0) and `(+-0) ^ 2 * 0.3` is +0: the
/// left channel is the other chain, `osc~ 220` times 0.2, alone (pw26's right-inlet form keeps its 1 there too).
#[test]
fn pd_modes_mul_into_the_base_is_x_times_0() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = hvrefused("pw27_deleted_mul_left.pd");
        p.compat = mode;
        let (l, _) = render(&p, BS, BLOCKS);
        let mut want = chain_ref(&["osc~ 220", "*~ 0.2"]);
        want.compat = mode;
        let (w, _) = render(&want, BS, BLOCKS);
        assert!(w.iter().any(|v| *v != 0.0));
        assert_eq!(bits(&l), bits(&w), "{:?}", mode);
        let mut p = load("pw26_deleted_mul_right.pd");
        p.compat = mode;
        let (l, _) = render(&p, BS, BLOCKS);
        assert!(
            l.iter().all(|x| *x == 0.3f32),
            "{:?}: x ^ +0 = 1, times 0.3",
            mode
        );
    }
}

/// pw22: a `pow~` with no outlet connection is removed by hv2ir (quotes99 PW06); the `*~ 0.5` that fed it keeps its other consumer
/// and fuses into the `+~ 0.25` it reaches, so the module has no `llvm.pow.f32` and exactly the oscillators' and that one fma.
#[test]
fn dead_pow_is_removed() {
    let ir = ir_of(&load("pw22_dead_pow.pd"));
    assert!(!ir.contains("llvm.pow.f32"), "a dead pow~ is not lowered");
    let live = ir_of(&load("pw21_fma_after.pd"));
    assert!(
        live.contains("llvm.pow.f32"),
        "a live pow~ calls the pow intrinsic"
    );
    // pw15: a lone pow~ (nothing connected) is removed and the patch lowers.
    assert!(!ir_of(&load("pw15_alone.pd")).contains("llvm.pow.f32"));
}

/// pw21: the `*~ 0.1 -> +~ 0.2` after a `pow~` is one fma (hvcc's C: fma=1 pow=1 beside the collapsed `osc~`, `hvcc_c99.txt`); the
/// `osc~`'s own cosine polynomial holds two more, so the module has three.
#[test]
fn fma_after_pow() {
    let ir = ir_of(&load("pw21_fma_after.pd"));
    assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 3, "{}", ir);
    assert!(
        ir.contains("call float @llvm.fma.f32(float %pow, float 1.000000e-01, float 2.000000e-01)"),
        "{}",
        ir
    );
    assert_eq!(ir.matches("call float @llvm.pow.f32(").count(), 1);
}

/// pw23 pw24 pw25: pow~ -> pow~, the OWL library shape (`sig~ 2` base, a scaled chain as the exponent), and a pow~ in a sub-patch.
#[test]
fn chains_library_shape_and_sub_patch_lower() {
    for rel in ["pw23_chain.pd", "pw24_library_shape.pd", "pw25_subpatch.pd"] {
        let ir = ir_of(&load(rel));
        assert!(ir.contains("llvm.pow.f32"), "{}", rel);
    }
    assert_eq!(
        ir_of(&load("pw23_chain.pd"))
            .matches("call float @llvm.pow.f32(")
            .count(),
        2
    );
    let (l, _) = render(&load("pw24_library_shape.pd"), BS, BLOCKS);
    let (e, _) = render(&chain_ref(&["osc~ 3", "+~ 0.0585", "*~ -4.4"]), BS, BLOCKS);
    for i in 0..l.len() {
        assert!(same_pow(l[i], 2f32.powf(e[i]) * 0.2), "pw24 sample {}", i);
    }
}

/// The refusals hvcc's own errors explain (quotes99 PW02 (b), PW08, PW15): an argument AND a signal on the right inlet, a mixed
/// signal + control inlet (both sides), and a connection into an inlet `pow~` does not have.
#[test]
fn refusals_carry_hvccs_reasons() {
    let e = refusal("pw30_arg_plus_sig.pd");
    assert!(
        e.contains("signal outlet connected to nonsignal inlet"),
        "{}",
        e
    );
    for rel in ["pw31_mixed_right.pd", "pw32_mixed_left.pd"] {
        let e = refusal(rel);
        assert!(e.contains("A binary operator cannot have both a signal and control connection to the same inlet"), "{}", e);
    }
    let e = refusal("pw33_inlet2.pd");
    assert!(
        e.contains("`pow~` (node 2) has no inlet 2") && e.contains("out-of-range let"),
        "{}",
        e
    );
}
