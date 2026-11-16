//! Cycle 139 (w2-vdfloat, B125): the pdlang-mode deviation `vd-float`: a pdlang-mode `vd~` / `delread4~` runs
//! Pd's interpolation in binary32 (the same terms in the same order as libpd's GCC build), libpd mode keeps Pd's
//! double `1.-frac` term bit for bit. Measured vs libpd: `35ea9b65:harness/evidence/vdfloat-cycle139/RESULTS.md`.

use super::pdvd_cycle117_tests::{bits, jit, pd_interp, pd_ref_in, tree, vd_patch};
use super::*;
use pdlang_front::pdparse::CompatMode;

/// The moving-delay run of cycle 117's tests: (vd~ output, Pd's input line, the delay in ms per sample).
fn run(compat: CompatMode, sr: f32, wf: bool, delay: &[&str]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let p = tree(&vd_patch(30.0, delay, wf, false), compat);
    let (x, y) = jit(&p, sr as f64, 120);
    let q = tree(&vd_patch(30.0, delay, wf, true), compat);
    let (x2, dms) = jit(&q, sr as f64, 120);
    assert_eq!(bits(&x), bits(&x2), "the same input");
    (y, x, dms)
}

const MOVING: [&str; 3] = ["osc~ 3", "*~ 5", "+~ 7"];

#[test]
fn vd_float_is_a_pdlang_deviation_only() {
    assert!(CompatMode::Pdlang.deviates("vd-float"));
    assert!(!CompatMode::Libpd.deviates("vd-float"));
    assert!(!CompatMode::Hvcc.deviates("vd-float"));
}

#[test]
fn pdlang_vd_is_the_binary32_interpolation_bit_for_bit() {
    for sr in [48000.0f32, 44100.0] {
        for wf in [false, true] {
            let (y, x, dms) = run(CompatMode::Pdlang, sr, wf, &MOVING);
            let want = pd_ref_in(&x, &dms, sr, 30.0, wf, CompatMode::Pdlang);
            assert_eq!(bits(&y), bits(&want), "sr {} writer first {}", sr, wf);
            // and it is a deviation: Pd's double result differs on some samples of this run
            let pd = pd_ref_in(&x, &dms, sr, 30.0, wf, CompatMode::Libpd);
            assert_ne!(bits(&y), bits(&pd), "sr {} writer first {}", sr, wf);
        }
    }
}

#[test]
fn libpd_vd_keeps_pds_double_term() {
    for wf in [false, true] {
        let (y, x, dms) = run(CompatMode::Libpd, 48000.0, wf, &MOVING);
        let want = pd_ref_in(&x, &dms, 48000.0, 30.0, wf, CompatMode::Libpd);
        assert_eq!(bits(&y), bits(&want), "writer first {}", wf);
        let float = pd_ref_in(&x, &dms, 48000.0, 30.0, wf, CompatMode::Pdlang);
        assert_ne!(bits(&y), bits(&float), "writer first {}", wf);
    }
}

#[test]
fn hvcc_vd_has_no_pd_kernel() {
    let p = tree(&vd_patch(30.0, &MOVING, false, false), CompatMode::Hvcc);
    let plan = DelayPlan::build(&p).expect("plans");
    assert!(plan.vds[0].pd.is_none());
}

/// A float form in another order (the terms distributed: `b + (frac * (nh * k) + frac * cminusb)`), which the bit
/// tests above must tell apart from the listed one.
fn wrong_order(a: f32, b: f32, c: f32, d: f32, frac: f32) -> f32 {
    let cminusb = c - b;
    let nh = ((cminusb * 3.0f32 + (a - d)) * frac - (a + a)) + (b * 3.0f32 - d);
    let k = (1.0f32 - frac) * 0.1666667f32;
    b + (frac * (nh * k) + frac * cminusb)
}

#[test]
fn the_order_of_the_float_terms_is_observable() {
    // over a grid of window values and fractions, the listed order and a distributed one disagree somewhere, so
    // the bit-for-bit test above pins the order (`35ea9b65:harness/evidence/vdfloat-cycle139/wrong_variants.txt` runs the
    // kernel built with it)
    let vals = [0.73f32, -0.41, 0.0123, -0.998, 0.5, 1e-3];
    let mut differ = 0;
    for &a in &vals {
        for &b in &vals {
            for &c in &vals {
                for &d in &vals {
                    for j in 1..64 {
                        let frac = j as f32 / 64.0 + 1.0 / 4096.0;
                        if pd_interp(a, b, c, d, frac, true).to_bits()
                            != wrong_order(a, b, c, d, frac).to_bits()
                        {
                            differ += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(differ > 0);
}
