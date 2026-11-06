//! Cycle 107 (w1-linel, B105 step 3 part 3; docs/DESIGN-pd-ticks.md "Step 3 as built"): `line~` rule L
//! under `-fcompat=pd`. The Rust model `control::PdLine` against the C copies of Pd's `d_ctl.c`
//! (`harness/evidence/pdline-cycle107/pdline_model.c`, and cycle 103's `line_model.c` for one ramp from 0),
//! bit for bit; then the emitted kernel against the model on the static schedule and the run-time queue.

use super::*;
use crate::control::{pd_bigorsmall, pd_line_nticks, PdLine};
use crate::pdparse::CompatMode;
use inkwell::context::Context;

/// One scripted message at a tick start (the events of `gen_dumps.sh`).
#[derive(Clone, Copy)]
enum Ev {
    Ramp(u32, f32, f32),
    Jump(u32, f32),
    Stop(u32),
}

/// The model driven by `evs` (each applied before its tick's first sample, in order).
fn model(sr: f64, n: usize, init: f32, evs: &[Ev]) -> Vec<f32> {
    let mut l = PdLine {
        value: init,
        target: init,
        ..PdLine::default()
    };
    (0..n as u32)
        .map(|now| {
            if now & 63 == 0 {
                for e in evs {
                    match *e {
                        Ev::Ramp(k, v, ms) if k == now / 64 => l.msg(v, Some(ms), sr),
                        Ev::Jump(k, v) if k == now / 64 => l.msg(v, None, sr),
                        Ev::Stop(k) if k == now / 64 => l.stop(),
                        _ => {}
                    }
                }
            }
            l.sample(now)
        })
        .collect()
}

fn dump(b: &[u8]) -> Vec<f32> {
    b.chunks(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{}: length", what);
    if let Some(i) = (0..got.len()).find(|&i| got[i].to_bits() != want[i].to_bits()) {
        panic!(
            "{}: first difference at sample {}: got {:e}, want {:e}",
            what, i, got[i], want[i]
        );
    }
}

macro_rules! d {
    ($f:literal) => {
        dump(include_bytes!(concat!(
            "../../../harness/evidence/pdline-cycle107/dumps/",
            $f,
            ".f32"
        )))
    };
}

#[test]
fn nticks_is_pd_f32_product() {
    // d_ctl.c:101-102 with x_dspticktomsec = sr / 64000 in f32.
    assert_eq!(pd_line_nticks(100.0, 48000.0), 75);
    assert_eq!(pd_line_nticks(100.0, 44100.0), 68);
    assert_eq!(pd_line_nticks(10.0, 48000.0), 7);
    assert_eq!(pd_line_nticks(10.5, 48000.0), 7);
    assert_eq!(pd_line_nticks(1.0, 32000.0), 1);
    assert_eq!(pd_line_nticks(0.001, 48000.0), 1);
    assert_eq!(pd_line_nticks(2000.0, 44100.0), 1378);
    assert_eq!(pd_line_nticks(2000.0, 48000.0), 1500);
}

#[test]
fn bigorsmall_matches_m_pd_h() {
    assert!(pd_bigorsmall(0.0));
    assert!(pd_bigorsmall(1e-30));
    assert!(pd_bigorsmall(-1e-25));
    assert!(pd_bigorsmall(1e30));
    assert!(!pd_bigorsmall(1.0));
    assert!(!pd_bigorsmall(-0.5));
    assert!(!pd_bigorsmall(1e-10));
}

#[test]
fn model_matches_cycle103_line_model() {
    let r = |ms: f32, sr: f64, n: usize| model(sr, n, 0.0, &[Ev::Ramp(0, 1.0, ms)]);
    assert_bits(&r(100.0, 48000.0, 6400), &d!("c103_r100_48"), "100 ms @48k");
    assert_bits(&r(100.0, 44100.0, 6400), &d!("c103_r100_44"), "100 ms @44.1k");
    assert_bits(&r(10.5, 48000.0, 1024), &d!("c103_r10_5_48"), "10.5 ms @48k");
}

#[test]
fn model_matches_pd_copy() {
    use Ev::*;
    let cases: Vec<(&str, f64, usize, f32, Vec<Ev>, Vec<f32>)> = vec![
        ("r100_48", 48000.0, 6400, 0.0, vec![Ramp(0, 1.0, 100.0)], d!("r100_48")),
        ("r100_44", 44100.0, 6400, 0.0, vec![Ramp(0, 1.0, 100.0)], d!("r100_44")),
        ("r10_5_48", 48000.0, 1024, 0.0, vec![Ramp(0, 1.0, 10.5)], d!("r10_5_48")),
        (
            "two_ramps",
            48000.0,
            2048,
            0.0,
            vec![Ramp(2, 1.0, 100.0), Ramp(2, 0.5, 20.0)],
            d!("two_ramps"),
        ),
        (
            "jump",
            48000.0,
            2048,
            0.0,
            vec![Ramp(0, 1.0, 50.0), Jump(10, 0.25), Ramp(12, -1.0, 3.0)],
            d!("jump"),
        ),
        (
            "stop",
            48000.0,
            4096,
            0.0,
            vec![Ramp(0, 1.0, 50.0), Stop(20), Ramp(30, -1.0, 5.0), Ramp(40, 2.0, 0.0)],
            d!("stop"),
        ),
        ("denormal", 48000.0, 1024, 1e-30, vec![Ramp(3, 1.0, 10.0)], d!("denormal")),
        (
            "to_tiny",
            48000.0,
            1024,
            0.0,
            vec![Ramp(0, 1.0, 1.0), Ramp(4, 1e-25, 2.0)],
            d!("to_tiny"),
        ),
        ("r1_32", 32000.0, 512, 0.0, vec![Ramp(1, 1.0, 1.0)], d!("r1_32")),
        (
            "retarget7",
            44100.0,
            4096,
            0.0,
            vec![
                Ramp(0, 1.0, 7.0),
                Ramp(2, 0.0, 7.0),
                Ramp(5, 1.0, 7.0),
                Ramp(7, 0.3, 7.0),
                Stop(9),
            ],
            d!("retarget7"),
        ),
    ];
    for (name, sr, n, init, evs, want) in cases {
        assert_bits(&model(sr, n, init, &evs), &want, name);
    }
}
