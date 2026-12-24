//! docs/DESIGN-compat.md "Step 5": `noise~` on Pd 0.56-5's
//! generator and seeding under `-fcompat=libpd`, against the first samples of the C model compiled
//! from Pd's `d_osc.c` (its outputs model_3x6.txt and model_seed12345.txt), and hvcc mode unchanged.

use super::*;
use inkwell::context::Context;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

/// From model_3x6.txt: per object k (Pd creation order), its initial `x_val` and first 6 samples (f32 bits).
const MODEL: [(i32, [u32; 6]); 3] = [
    (
        404933,
        [
            0xbf7fe749, 0x3f37b1f9, 0xbf17d82a, 0xbf1252bd, 0x3ebf91d7, 0xbef24972,
        ],
    ),
    (
        534106627,
        [
            0xbf00a8b8, 0x3f070d34, 0x3e62a537, 0x3e12f62e, 0x3ea80603, 0x3e3ef293,
        ],
    ),
    (
        112004469,
        [
            0xbf654bca, 0xbdcf377c, 0x3f03b7d9, 0xbf265e0a, 0xbea96b9c, 0x3ea1cdac,
        ],
    ),
];
/// From model_seed12345.txt: one noise~ after `seed 12345`.
const MODEL_SEED12345: [u32; 6] = [
    0xbf7fff3f, 0x3f74b7d6, 0x3f470407, 0xbe9d769e, 0xbe80c0da, 0xbf0d778a,
];

const ONE: &str = "#N canvas 0 0 300 200 10;\n#X obj 23 10 noise~;\n#X obj 23 40 dac~;\n\
                   #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
/// Two noise~: the first (node 0) to the left channel, the second (node 1) to the right.
const TWO: &str = "#N canvas 0 0 300 200 10;\n#X obj 23 10 noise~;\n#X obj 90 10 noise~;\n\
                   #X obj 23 40 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n";

fn jit(text: &str, compat: CompatMode, seeds: Option<&[i64]>, nblk: usize) -> Vec<f32> {
    let patch = pdparse::parse_patch(text).expect("parses");
    jit_patch(patch, compat, seeds, nblk)
}

fn jit_patch(mut patch: Patch, compat: CompatMode, seeds: Option<&[i64]>, nblk: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, seeds, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * nblk];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, nblk as i32) };
    out
}

#[allow(clippy::let_and_return)]
fn ir(text: &str, compat: CompatMode, seeds: Option<&[i64]>) -> Result<String, Diag> {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let s = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, seeds, DEFAULT_MAX_SR)
        .map(|m| m.print_to_string().to_string());
    s
}

/// Channel `ch` (0 = L, 1 = R) of a [`jit`] result.
fn chan(out: &[f32], ch: usize) -> Vec<f32> {
    out.chunks(128)
        .flat_map(|b| b[ch * 64..ch * 64 + 64].to_vec())
        .collect()
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// The Rust model (`pd_noise_init_state` / `pd_noise_step`) reproduces the C model.
#[test]
fn rust_model_matches_c_model() {
    for (k, (init, samples)) in MODEL.iter().enumerate() {
        assert_eq!(pd_noise_init_state(k), *init, "object {k} seed");
        let mut v = *init;
        for (i, want) in samples.iter().enumerate() {
            let (o, n) = pd_noise_step(v);
            assert_eq!(o.to_bits(), *want, "object {k} sample {i}");
            v = n;
        }
    }
}

#[test]
fn one_noise_first_samples_match_pd() {
    let out = jit(ONE, CompatMode::Libpd, None, 3);
    let l = chan(&out, 0);
    assert_eq!(bits(&l[..6]), MODEL[0].1.to_vec());
    assert_eq!(
        bits(&l),
        bits(&chan(&out, 1)),
        "one noise~ fans out to both channels"
    );
    // The whole 192 samples follow the recurrence (the state persists across blocks).
    let mut v = MODEL[0].0;
    for (i, x) in l.iter().enumerate() {
        let (o, n) = pd_noise_step(v);
        assert_eq!(x.to_bits(), o.to_bits(), "sample {i}");
        v = n;
    }
}

#[test]
fn two_noises_seed_in_creation_order() {
    let out = jit(TWO, CompatMode::Libpd, None, 2);
    assert_eq!(bits(&chan(&out, 0)[..6]), MODEL[0].1.to_vec());
    assert_eq!(bits(&chan(&out, 1)[..6]), MODEL[1].1.to_vec());
}

/// Under -fcompat=libpd a supplied seed is the raw state, as Pd's `seed <n>` message sets it.
#[test]
fn pd_mode_seed_is_raw_state() {
    let out = jit(ONE, CompatMode::Libpd, Some(&[12345]), 1);
    assert_eq!(bits(&chan(&out, 0)[..6]), MODEL_SEED12345.to_vec());
}

/// A shorter seed list sets the first noise~ objects; the rest keep Pd's creation-order state.
#[test]
fn pd_mode_shorter_seed_list_defaults_the_rest() {
    let out = jit(TWO, CompatMode::Libpd, Some(&[12345]), 1);
    assert_eq!(bits(&chan(&out, 0)[..6]), MODEL_SEED12345.to_vec());
    assert_eq!(bits(&chan(&out, 1)[..6]), MODEL[1].1.to_vec());
    let e = ir(TWO, CompatMode::Libpd, Some(&[1, 2, 3])).expect_err("longer list");
    assert!(
        e.text()
            .contains("patch has 2 noise~ object(s) but 3 noise seed(s) were supplied"),
        "{e}"
    );
}

/// hvcc mode keeps hvcc's generator and has no pd marker; without a seed it takes the default
/// `pd_noise_init_state(0)` through `cRandom_init`, the IR of the explicit default list.
#[test]
fn hvcc_mode_unchanged() {
    let d = ir(ONE, CompatMode::Hvcc, None).expect("hvcc mode defaults the seed");
    let dflt = [i64::from(pd_noise_init_state(0))];
    assert_eq!(d, ir(ONE, CompatMode::Hvcc, Some(&dflt)).expect("builds"));
    let h = ir(ONE, CompatMode::Hvcc, Some(&[7])).expect("builds");
    assert!(
        !h.contains("pdnoise") && !h.contains(PD_NOISE_MD),
        "hvcc IR has no pd noise~"
    );
    assert!(h.contains("mul i32 %noise_s, 16807"), "hvcc's LCG");
    let p = ir(ONE, CompatMode::Libpd, None).expect("pd mode builds without a seed");
    assert!(p.contains("pdnoise_next") && p.contains(PD_NOISE_MD));
    // The hvcc-mode render with a seed is the old hvcc stream: first sample from hv_noise_init_state.
    let out = jit(ONE, CompatMode::Hvcc, Some(&[7]), 1);
    let s2 = hv_noise_init_state(7).wrapping_mul(16807);
    assert_eq!(
        chan(&out, 0)[0].to_bits(),
        ((s2 as f32) * HV_NOISE_OUT_SCALE).to_bits()
    );
}

/// hvcc mode ranks a sub-patch's noise~ where the sub-patch appears, before a later one of the root canvas, as
/// hvcc's constructor orders its `cRandom_init` calls; listed seeds follow the same order.
#[test]
fn hvcc_mode_ranks_nested_noise_in_file_order() {
    let nested = "#N canvas 0 0 300 200 10;\n#N canvas 0 0 300 200 sub 0;\n#X obj 23 10 noise~;\n\
                  #X obj 23 40 outlet~;\n#X connect 0 0 1 0;\n#X restore 23 10 pd sub;\n\
                  #X obj 90 10 noise~;\n#X obj 23 40 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n";
    let first = |seed: i64| {
        let s = hv_noise_init_state(seed).wrapping_mul(16807);
        ((s as f32) * HV_NOISE_OUT_SCALE).to_bits()
    };
    let default = [0, 1].map(|k| i64::from(pd_noise_init_state(k)));
    for (seeds, want) in [(None, default), (Some(&[7, 11][..]), [7, 11])] {
        let patch = pdlang_front::pdtree::load_patch_file("t.pd", nested).expect("loads");
        let out = jit_patch(patch, CompatMode::Hvcc, seeds, 1);
        for (ch, seed) in want.into_iter().enumerate() {
            assert_eq!(
                chan(&out, ch)[0].to_bits(),
                first(seed),
                "channel {ch}, seeds {seeds:?}"
            );
        }
    }
}

/// A noise-free patch is not marked in pd mode.
#[test]
fn pd_mode_without_noise_has_no_marker() {
    let osc = "#N canvas 0 0 300 200 10;\n#X obj 23 10 osc~ 440;\n#X obj 23 40 dac~;\n\
               #X connect 0 0 1 0;\n";
    assert!(!ir(osc, CompatMode::Libpd, None)
        .expect("builds")
        .contains(PD_NOISE_MD));
}
