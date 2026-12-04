//! Cycle 126 (w1-pdoscmsg, D2, library cause 3): a message-driven `osc~` frequency on the run-time
//! queue sets Pd's whole step in libpd mode, its low 11 bits included (`QueuePlan::pd_osc_lo`: a
//! second queue cell after the increment cell). Before, the queue wrote only the bits above them and
//! the low 11 stayed the init frequency's, so a float into `osc~` drifted from Pd (probe
//! `844c83ab:harness/testdata/plibpd-cycle121/probes/p10_osc_float.pd`, 90.94 dB). pdlang mode (`osc-1word`)
//! and hvcc mode keep one cell.

use super::pdosc_cycle105_tests::{assert_bits, jit, left, pd_osc_ref};
use pdlang_control::control::{ControlPlan, QueuePlan};
use pdlang_front::pdparse::{parse_patch, CompatMode};

/// `loadbang -> metro 1000 -> [<f0>( -> osc~ 0 -> dac~` (the metro puts the message on the run-time
/// queue) and, when `later` is set, `loadbang -> delay <ms> -> [<f1>( -> osc~` too.
fn patch(f0: f32, later: Option<(f32, f32)>) -> String {
    let mut s = String::from(
        "#N canvas 0 0 300 200 10;\n#X obj 10 10 loadbang;\n#X obj 10 25 metro 1000;\n\
         #X msg 10 40 F0;\n#X obj 10 70 osc~ 0;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n",
    )
    .replace("F0", &format!("{}", f0));
    if let Some((ms, f1)) = later {
        s.push_str(&format!(
            "#X obj 100 40 delay {};\n#X msg 100 60 {};\n#X connect 0 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 3 0;\n",
            ms, f1
        ));
    }
    s
}

/// The run-time queue plan of `text` in `compat` mode.
fn queue(text: &str, compat: CompatMode) -> QueuePlan {
    let mut p = parse_patch(text).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// Frequencies whose Pd step has nonzero low 11 bits at 48 kHz (10 Hz: 1792, 20 Hz: 1536, 30 and
/// 40 Hz: 1024; 35ea9b65:harness/evidence/pdoscmsg-cycle126/osc1word_model.txt) and two more.
const FREQS: &[f32] = &[10.0, 20.0, 30.0, 40.0, 1234.567, -40.5];

/// A float into an `osc~ 0` (an init step with no low bits) on the queue gives Pd's bits from
/// sample 0. Fails on master 86bfa228 (the low 11 bits stayed 0).
#[test]
fn libpd_queue_osc_float_is_pds_bits() {
    let sr = 48000.0;
    let n = 64 * 752;
    for &f in FREQS {
        let text = patch(f, None);
        assert_eq!(
            queue(&text, CompatMode::Libpd).osc_cells.len(),
            1,
            "not on the queue"
        );
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let want = pd_osc_ref(&|_| f, sr, n);
        assert_bits(&got, &want, &format!("[{}( -> osc~", f));
    }
}

/// A frequency change mid-run (`delay 99`: Pd's clock fires at the start of the tick whose end
/// passes 99 ms = 4752 samples, i.e. the tick at sample 4736) takes Pd's whole new step.
#[test]
fn libpd_queue_osc_change_is_pds_bits() {
    let sr = 48000.0;
    let n = 64 * 300;
    for &(f0, f1) in &[(10.0f32, 1234.5f32), (300.0, 30.0), (20.0, 0.37)] {
        let text = patch(f0, Some((99.0, f1)));
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let want = pd_osc_ref(&|i| if i < 4736 { f0 } else { f1 }, sr, n);
        assert_bits(&got, &want, &format!("[{}( then [{}( -> osc~", f0, f1));
    }
}

/// Cycle 135 (K6): a queue-driven osc~ is exact in both pd modes, so libpd and pdlang mode both have
/// the second cell (hvcc mode: irdiff_mode.sh hvcc, 35ea9b65:harness/evidence/pdoscmsg-cycle126/RESULTS.md).
#[test]
fn low_bit_cell_in_both_pd_modes() {
    let text = patch(10.0, None);
    let (l, p) = (
        queue(&text, CompatMode::Libpd),
        queue(&text, CompatMode::Pdlang),
    );
    // (No field read here, so the file also compiles on master, where this assertion fails.)
    assert_eq!(l.cells.len(), p.cells.len());
    let c = l.osc_cells[0].1 as usize;
    assert_eq!(p.osc_cells[0].1 as usize, c);
}

/// Cycle 135 (K6): a queue-driven osc~ in pdlang mode takes Pd's whole step, as in libpd mode
/// (cycles 113-134: the 1-word step drifted below sr/512).
#[test]
fn pdlang_queue_osc_is_pds_bits() {
    let sr = 48000.0;
    let n = 64 * 300;
    for &(f0, f1) in &[(10.0f32, 1234.5f32), (300.0, 30.0), (20.0, 0.37)] {
        let text = patch(f0, Some((99.0, f1)));
        let got = left(&jit(&text, CompatMode::Pdlang, sr, n / 64));
        let want = pd_osc_ref(&|i| if i < 4736 { f0 } else { f1 }, sr, n);
        assert_bits(
            &got,
            &want,
            &format!("pdlang [{}( then [{}( -> osc~", f0, f1),
        );
    }
}
