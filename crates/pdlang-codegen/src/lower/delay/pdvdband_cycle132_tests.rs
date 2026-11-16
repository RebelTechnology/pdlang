//! Cycle 132 (w4-pdvdband, D2, pdref cause A): Pd 0.56-5's `sigvd_perform` at the last sample below its clamp. With
//! `delsamps` in `[limit - 1, limit]` at tick 0, Pd's 4-point window reaches past its `c_n`-sample ring and reads the
//! slot's newer sample. Checked bit for bit against cycle 117's port of Pd's block code (`pd_ref`). Measured vs
//! libpd: `35ea9b65:harness/evidence/pdvdband-cycle132/RESULTS.md`.

use super::pdvd_cycle117_tests::{bits, jit, pd, pd_ref, pd_ref_in, tree, vd_patch};
use super::*;
use pdlang_front::pdparse::CompatMode;

/// The vd~ output (`vd_patch` right channel) and Pd's block code on the same input and delay signal.
fn run(
    wms: f32,
    delay: &[&str],
    wf: bool,
    sr: f32,
    compat: CompatMode,
    nblk: usize,
) -> (Vec<f32>, Vec<f32>) {
    let p = tree(&vd_patch(wms, delay, wf, false), compat);
    let (x, y) = jit(&p, sr as f64, nblk);
    let q = tree(&vd_patch(wms, delay, wf, true), compat);
    let (x2, dms) = jit(&q, sr as f64, nblk);
    assert_eq!(bits(&x), bits(&x2), "the same input");
    (y, pd_ref_in(&x, &dms, sr, wms, wf, compat))
}

/// The first 8 sample indices where `y` and `want` differ in bits, with both values.
fn diffs(y: &[f32], want: &[f32]) -> Vec<(usize, f32, f32)> {
    (0..y.len())
        .filter(|&i| y[i].to_bits() != want[i].to_bits())
        .take(8)
        .map(|i| (i, y[i], want[i]))
        .collect()
}

#[test]
fn reader_first_band_fixed_delays_match_pd() {
    // delwrite~ 20 ms at 48 k: c_n 1024, limit 960; the reader first: delsamps = 48 * ms - 64. 21.32 .. 21.3333 ms
    // is delsamps 959.36 .. 959.998 (the band), 21.33333 and 22 the clamp itself, 21.3 just below the band
    for d in [
        "21.3", "21.32", "21.325", "21.33", "21.3333", "21.33333", "22",
    ] {
        let (y, want) = run(
            20.0,
            &[&format!("sig~ {}", d)],
            false,
            48000.0,
            CompatMode::Libpd,
            40,
        );
        assert_eq!(diffs(&y, &want), vec![], "vd~ {} ms, reader first", d);
    }
}

#[test]
fn reader_first_sweep_through_the_clamp_matches_pd() {
    // a moving delay across the clamp (delsamps about 940 .. 970 at 48 k, 870 .. 900 at 44.1 k), both pd modes
    for (sr, compat, base) in [
        (48000.0f32, CompatMode::Libpd, "+~ 21.3"),
        (44100.0, CompatMode::Libpd, "+~ 21.5"),
        (48000.0, CompatMode::Pdlang, "+~ 21.3"),
    ] {
        let delay = ["osc~ 2", "*~ 0.3", base];
        let (y, want) = run(20.0, &delay, false, sr, compat, 120);
        assert_eq!(diffs(&y, &want), vec![], "sr {} {:?}", sr, compat);
    }
}

#[test]
fn reader_first_band_in_its_own_feedback_loop_matches_pd() {
    // pdlang evaluates the vd~ before this sample's write (`written` false): the band's newer slot is x[t - 1]
    let objs = [
        "osc~ 220",
        "+~",
        "delwrite~ a 20",
        "sig~ 21.33",
        "vd~ a",
        "*~ 0.5",
        "dac~",
    ];
    let t = pd(
        &objs,
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (3, 0, 4, 0),
            (4, 0, 5, 0),
            (5, 0, 1, 1),
            (1, 0, 6, 0),
            (4, 0, 6, 1),
        ],
    );
    let p = tree(&t, CompatMode::Libpd);
    let plan = DelayPlan::build(&p).expect("plans");
    assert_eq!(
        plan.vds[0].pd,
        Some(PdVd {
            writer_first: false,
            written: false,
            float: false
        })
    );
    let (sum, y) = jit(&p, 48000.0, 60);
    let want = pd_ref(&sum, &vec![21.33f32; sum.len()], 48000.0, 20.0, false);
    assert_eq!(bits(&y), bits(&want));
}

#[test]
fn writer_first_band_differs_only_at_tick_zero() {
    // the writer first: Pd's newer slot is x[t + 63], not computed yet by a per-sample body. pdlang keeps the
    // in-time sample, so it differs from Pd at tick 0 of a block and nowhere else (delsamps 959.04 and 959.52)
    for d in ["19.98", "19.99"] {
        let (y, want) = run(
            20.0,
            &[&format!("sig~ {}", d)],
            true,
            48000.0,
            CompatMode::Libpd,
            40,
        );
        let diff: Vec<usize> = (0..y.len())
            .filter(|&i| y[i].to_bits() != want[i].to_bits())
            .collect();
        assert!(!diff.is_empty(), "vd~ {} ms: the band is reached", d);
        assert!(
            diff.iter().all(|i| i % 64 == 0),
            "vd~ {} ms: {:?}",
            d,
            &diff[..diff.len().min(8)]
        );
    }
    // just below the band it matches
    let (y, want) = run(20.0, &["sig~ 19.97"], true, 48000.0, CompatMode::Libpd, 40);
    assert_eq!(bits(&y), bits(&want));
}
