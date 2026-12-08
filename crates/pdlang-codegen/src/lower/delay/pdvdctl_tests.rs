//! A pd-mode `vd~` / `delread4~` whose delay comes from a control float, with no signal into its inlet: Pd keeps the
//! float as the inlet's scalar, so the reader is a source of the DSP sort at its own place (created before the chain
//! that feeds its `delwrite~`, it is reached after the writer). The `sig~` the control rewrite puts in front of the
//! inlet is no Pd object (`Patch::tabosc_scalar_sigs`), so it does not move the reader in the sort. The lag behind the
//! writer's input is then `clamp(delay, 1, c_n - N)` with the writer first and `clamp(delay, N + 1, c_n)` with the
//! reader first, on the root canvas (N = 64) and in a `block~ N` canvas (`docs/DESIGN-block-unit.md` "BT5b4d"; the suite
//! rows `tests/cases/vdwf.mk`).

use super::pdvd_tests::{jit, tree};
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The root canvas: `phasor~ 0.5` (a ramp of 1 / 96000 a frame at 48 kHz) into `delwrite~ d 100`, `[loadbang] -> [ms(`
/// into `class d`, the reader to the left channel and the ramp to the right; the reader and its message created before
/// the writer's chain (`reader_first` false) or after it.
fn root(class: &str, ms: &str, reader_first: bool) -> String {
    let rd = [
        format!("#X obj 200 200 {} d;", class),
        format!("#X msg 200 100 {};", ms),
        "#X obj 200 20 loadbang;".to_string(),
    ];
    let wr = [
        "#X obj 10 10 phasor~ 0.5;".to_string(),
        "#X obj 20 200 delwrite~ d 100;".to_string(),
    ];
    // (reader, message, loadbang, phasor~, delwrite~); dac~ is node 5
    let (objs, ix) = if reader_first {
        ([&wr[..], &rd[..]].concat(), [2usize, 3, 4, 0, 1])
    } else {
        ([&rd[..], &wr[..]].concat(), [0usize, 1, 2, 3, 4])
    };
    let [r, m, lb, ph, dw] = ix;
    format!(
        "#N canvas 0 0 450 300 12;\n{}\n#X obj 370 300 dac~;\n#X connect {lb} 0 {m} 0;\n#X connect {m} 0 {r} 0;\n\
         #X connect {ph} 0 {dw} 0;\n#X connect {r} 0 5 0;\n#X connect {ph} 0 5 1;\n",
        objs.join("\n")
    )
}

/// `phasor~ 0.5` into `pd c` (`inlet~ -> delwrite~ d 100`, `block~ n`, a control `inlet` into `vd~ d`, `vd~ -> outlet~`,
/// the `vd~` created first, so Pd sorts it after the writer), the delay `[loadbang] -> [ms(` into the control inlet; the
/// canvas to the left channel, the ramp to the right.
fn sub(n: usize, ms: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 phasor~ 0.5;\n#X msg 130 40 {ms};\n#N canvas 0 0 450 300 c 0;\n\
         #X obj 200 200 vd~ d;\n#X obj 20 20 inlet~;\n#X obj 300 300 outlet~;\n#X obj 20 60 block~ {n};\n\
         #X obj 200 20 inlet;\n#X obj 20 200 delwrite~ d 100;\n#X connect 1 0 5 0;\n#X connect 4 0 0 0;\n\
         #X connect 0 0 2 0;\n#X restore 250 10 pd c;\n#X obj 370 10 dac~;\n#X obj 130 10 loadbang;\n\
         #X connect 4 0 1 0;\n#X connect 1 0 2 1;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 3 1;\n"
    )
}

/// The left channel's lag behind the ramp on the right at frame `at`, in samples.
fn lag(text: &str, mode: CompatMode, at: usize) -> f32 {
    let (l, r) = jit(&tree(text, mode), 48000.0, at / 64 + 1);
    (r[at] - l[at]) * 96000.0
}

fn close(got: f32, want: f32, what: &str) {
    assert!(
        (got - want).abs() < 0.02,
        "{}: lag {} want {}",
        what,
        got,
        want
    );
}

#[test]
fn a_float_fed_reader_created_first_follows_its_writer_on_the_root_canvas() {
    // 0 ms, 3 samples (0.0625 ms) and 24 (0.5 ms): writer first `max(delay, 1)`, reader first `max(delay, 65)`.
    for mode in MODES {
        for class in ["vd~", "delread4~"] {
            for (ms, d) in [("0", 0.0f32), ("0.0625", 3.0), ("0.5", 24.0)] {
                for rf in [false, true] {
                    let want = if rf { d.max(65.0) } else { d.max(1.0) };
                    let what = format!("{:?} {} {} ms reader_first {}", mode, class, ms, rf);
                    close(lag(&root(class, ms, rf), mode, 3000), want, &what);
                }
            }
        }
    }
}

#[test]
fn a_float_fed_reader_created_first_follows_its_writer_in_a_block_canvas() {
    for mode in MODES {
        for n in [1usize, 8, 32, 64] {
            for (ms, d) in [("0", 0.0f32), ("0.0625", 3.0), ("0.5", 24.0)] {
                let what = format!("{:?} block~ {} {} ms", mode, n, ms);
                close(lag(&sub(n, ms), mode, 3000), d.max(1.0), &what);
            }
        }
    }
}
