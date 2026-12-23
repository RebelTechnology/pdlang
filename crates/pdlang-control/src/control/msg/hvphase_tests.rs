//! hvcc mode's phase-inlet conversion (`phasor_phase_bits`): the closed form against hvcc's own loops, the rule where
//! hvcc's C is undefined, and the pd modes' static refusal that stays.

use super::{phasor_phase_bits, phasor_phase_defined};
use crate::control::ControlPlan;
use crate::pdparse::{parse_patch_hvcc, CompatMode};
use pdlang_front::ids::NodeId;

/// hvcc's `sPhasor_k_onMessage` inlet 1 (HvSignalPhasor.c) step by step in f32, for a phase whose loops end:
/// `None` where `(hv_uint32_t)(p * 4294967296.0)` is out of range (a wrap that ends at 1.0).
fn hvcc_loops(p: f32) -> Option<u32> {
    let mut p = p;
    while p < 0.0 {
        p += 1.0;
    }
    while p > 1.0 {
        p -= 1.0;
    }
    let u = p as f64 * 4294967296.0;
    (u < 4294967296.0).then_some(u as u32)
}

/// The f32 values the sweep checks: for every binary exponent, the smallest, a middle and the largest mantissa and
/// two odd ones, both signs; the integers near 0; the values next to 2^23 and 2^24 and the tiny negatives whose
/// wrap rounds to 1.0.
fn sweep() -> Vec<f32> {
    let mut v = Vec::new();
    for e in 0u32..=150 {
        for m in [0u32, 1, 0x40_0000, 0x7f_ffff, 0x12_3457, 0x6d_b6db] {
            let bits = (e << 23) | m;
            let x = f32::from_bits(bits);
            if x.abs() < 16_777_216.0 {
                v.push(x);
                v.push(-x);
            }
        }
    }
    for i in -20i32..=20 {
        v.push(i as f32);
        v.push(i as f32 + 0.5);
        v.push(i as f32 - 1e-7);
    }
    for x in [
        8_388_607.5f32,
        8_388_608.0,
        8_388_609.0,
        16_777_215.0,
        -16_777_215.0,
        -8_388_607.5,
        -1e-9,
        -1e-8,
        -f32::MIN_POSITIVE,
        -0.0,
        0.999_999_94,
        1.000_000_1,
        -0.999_999_94,
    ] {
        v.push(x);
    }
    v
}

/// For every finite |p| < 2^24 the closed form equals hvcc's loops bit for bit, and is 0 where hvcc's conversion is
/// out of range (its wrap ends at exactly 1.0).
#[test]
fn the_closed_form_is_hvccs_loops() {
    for p in sweep() {
        let want = hvcc_loops(p).unwrap_or(0);
        assert_eq!(
            phasor_phase_bits(p),
            want,
            "p = {:e} ({:#010x})",
            p,
            p.to_bits()
        );
        assert_eq!(
            phasor_phase_defined(p),
            hvcc_loops(p).is_some(),
            "p = {:e}",
            p
        );
    }
}

/// Where hvcc's C is undefined or never ends the phase is 0: 1.0 and every integer > 0, a NaN, the infinities,
/// |p| >= 2^24.
#[test]
fn undefined_phases_are_phase_zero() {
    for p in [
        1.0f32,
        2.0,
        7.0,
        -1e-9,
        f32::NAN,
        -f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        16_777_216.0,
        16_777_220.0,
        -16_777_220.0,
        1e30,
        -1e30,
        f32::MAX,
        f32::MIN,
    ] {
        assert_eq!(phasor_phase_bits(p), 0, "p = {:e}", p);
    }
    for p in [1.0f32, f32::NAN, f32::INFINITY, 16_777_216.0, 1e30] {
        assert!(!phasor_phase_defined(p), "p = {:e}", p);
    }
    // a negative |p| >= 2^24 whose loops end reaches 0: defined (the pd modes lowered it before)
    assert!(phasor_phase_defined(-16_777_216.0));
    // ordinary phases
    assert_eq!(phasor_phase_bits(0.5), 0x8000_0000);
    assert_eq!(phasor_phase_bits(1.25), 0x4000_0000);
    assert_eq!(phasor_phase_bits(-2.75), 0x4000_0000);
    assert_eq!(phasor_phase_bits(-0.0), 0);
}

/// The pd modes' static schedule keeps its refusal of a phase that wraps to 1.0 (Pd's own phase path is another
/// task's); hvcc mode lowers it.
#[test]
fn the_pd_modes_keep_the_static_refusal() {
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 phasor~ 5;\n\
              #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = parse_patch_hvcc(pd).unwrap();
        p.compat = mode;
        let e = ControlPlan::build_mode(&p, false).unwrap_err();
        assert!(
            e.text()
                .contains("undefined in C (non-finite or exactly 1.0)"),
            "{:?}: {}",
            mode,
            e
        );
    }
    let p = ControlPlan::build_mode(&parse_patch_hvcc(pd).unwrap(), false)
        .unwrap()
        .unwrap();
    assert!(p.root_ops.contains(&crate::control::CtlOp::PhasorPhase {
        node: NodeId::new(2),
        phase: 0
    }));
}
