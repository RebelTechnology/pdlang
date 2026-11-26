//! A bare `osc~` (no creation argument) in every mode: frequency 0 and phase 0 until a float sets it
//! (Pd's `osc_new` takes an `A_DEFFLOAT`, `src/d_osc.c`; hvcc's C initialises the phasor with
//! `sPhasor_k_init(&.., 0.0f, ..)`), so it renders bit for bit as `osc~ 0` in the same patch.
//! Unconnected, it is DC 1 (cos 0) in the pd modes. In pdlang mode a bare `osc~` runs the exact kernel
//! (`osc-1word` needs a constant |f| >= max_sr/512 with an empty left inlet).

use crate::lower::pdosc_cycle105_tests::{ir, jit, left};
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc];

/// A patch of `boxes` (`msg X` is a message box, anything else an object; index = position) and
/// `conns` as `(src, outlet, dst, inlet)`.
fn patch(boxes: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, b) in boxes.iter().enumerate() {
        let x = 20 + 120 * i;
        match b.strip_prefix("msg ") {
            Some(m) => s.push_str(&format!("#X msg {} 20 {};\n", x, m)),
            None => s.push_str(&format!("#X obj {} 20 {};\n", x, b)),
        }
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

/// The same patch with its bare `osc~` box written `osc~ 0`.
fn with_zero_arg(text: &str) -> String {
    text.replace(" osc~;\n", " osc~ 0;\n")
}

/// Every rendered sample of `text` (40 blocks of 64 frames at 48 kHz, both channels) equals the
/// `osc~ 0` form's, bit for bit, in `mode`.
fn assert_as_zero_arg(text: &str, mode: CompatMode, what: &str) {
    let zero = with_zero_arg(text);
    assert_ne!(zero, *text, "{}: no bare osc~ in the patch", what);
    let got = jit(text, mode, 48000.0, 40);
    let want = jit(&zero, mode, 48000.0, 40);
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(
            g.to_bits(),
            w.to_bits(),
            "{} ({:?}) sample {}: got {} want {}",
            what,
            mode,
            i,
            g,
            w
        );
    }
}

/// `[osc~]` alone into both dac~ channels.
fn unconnected() -> String {
    patch(&["osc~", "dac~"], &[(0, 0, 1, 0), (0, 0, 1, 1)])
}

/// `loadbang -> [440( -> [osc~] -> dac~`.
fn set_at_load() -> String {
    patch(
        &["loadbang", "msg 440", "osc~", "dac~"],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0), (2, 0, 3, 1)],
    )
}

#[test]
fn an_unconnected_bare_osc_builds_in_every_mode_as_osc_0() {
    for mode in MODES {
        assert_as_zero_arg(&unconnected(), mode, "unconnected");
    }
}

#[test]
fn an_unconnected_bare_osc_is_dc_1_in_the_pd_modes() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let l = left(&jit(&unconnected(), mode, 48000.0, 10));
        assert!(
            l.iter().all(|v| v.to_bits() == 1.0f32.to_bits()),
            "{:?}: {:?}",
            mode,
            &l[..8]
        );
    }
}

#[test]
fn a_bare_osc_set_at_load_builds_in_every_mode_as_osc_0() {
    for mode in MODES {
        assert_as_zero_arg(&set_at_load(), mode, "set at load");
    }
    // The frequency the message sets is what sounds: not DC.
    let l = left(&jit(&set_at_load(), CompatMode::Libpd, 48000.0, 10));
    assert!(l.iter().any(|v| *v < 0.0), "{:?}", &l[..8]);
}

#[test]
fn a_bare_osc_set_through_unpack_and_its_phase_set_at_load_build_as_osc_0() {
    // `loadbang -> [220 0.5( -> [unpack 0 0] -> [osc~]` (frequency) and the phase inlet from `[0.25(`.
    let text = patch(
        &[
            "loadbang",
            "msg 220 0.5",
            "unpack 0 0",
            "msg 0.25",
            "osc~",
            "dac~",
        ],
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (2, 0, 4, 0),
            (0, 0, 3, 0),
            (3, 0, 4, 1),
            (4, 0, 5, 0),
            (4, 0, 5, 1),
        ],
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_as_zero_arg(&text, mode, "unpack + phase");
    }
    // Only the phase set: a DC level of cos(2 pi 0.125) in hvcc mode as well.
    let phase_only = patch(
        &["loadbang", "msg 0.125", "osc~", "dac~"],
        &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0), (2, 0, 3, 1)],
    );
    for mode in MODES {
        assert_as_zero_arg(&phase_only, mode, "phase only");
    }
}

#[test]
fn a_signal_driven_bare_osc_builds_in_every_mode_as_osc_0() {
    let text = patch(
        &["sig~ 440", "osc~", "dac~"],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (1, 0, 2, 1)],
    );
    for mode in MODES {
        assert_as_zero_arg(&text, mode, "signal-driven");
    }
}

#[test]
fn a_bare_osc_takes_the_exact_kernel_in_pdlang_mode() {
    for text in [set_at_load(), unconnected()] {
        let pl = ir(&text, CompatMode::Pdlang);
        assert!(!pl.contains(kernels::PD_OSC1_MD), "{}", pl);
        assert!(
            !pl.contains("pdosc1_") && pl.contains("pdosc_cnt1"),
            "{}",
            pl
        );
    }
}

#[test]
fn a_symbol_argument_is_still_refused() {
    let text = patch(&["osc~ foo", "dac~"], &[(0, 0, 1, 0), (0, 0, 1, 1)]);
    for mode in MODES {
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(&text).expect("parses");
        p.compat = mode;
        let err = match build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        {
            Ok(_) => panic!("{:?}: `osc~ foo` builds", mode),
            Err(e) => e,
        };
        assert!(
            err.contains("has no numeric freq arg"),
            "{:?}: {}",
            mode,
            err
        );
    }
}
