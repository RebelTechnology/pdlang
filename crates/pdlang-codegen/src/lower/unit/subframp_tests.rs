//! `framp~` in a canvas below one tick (`block~ N`, `4 <= N < 64`; `UnitBody::Chunked`): Pd runs the canvas `64 / N`
//! times a tick, and `framp~` over each run's `N` points, so the output is Pd's loop over each of the tick's
//! consecutive `N`-sample chunks. Below 4 points Pd posts `framp: minimum 4 points` and runs nothing, which is refused
//! in its own words; the transforms' other refusals below one tick hold for it unchanged. The probes against libpd are
//! `tests/cases/subframp.mk`.
use super::fft_tests::framp_ref;
use super::subfft_tests::{canvas, inputs, refusal, transform, FRAMES};
use super::unit_tests::{render_tree_frames as render, MODES};
use pdlang_front::pdparse::SUB_BASE;

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

#[test]
fn framp_below_one_tick_is_pds_loop_over_each_chunk_bit_for_bit() {
    for mode in MODES {
        // `osc~ 1000` the real part, `osc~ 300` the imaginary part
        let (re, im) = inputs(mode, FRAMES);
        for n in [4usize, 8, 16, 32] {
            let (f, a) = render(&transform("framp~", n), mode, FRAMES);
            let (mut wf, mut wa) = (Vec::new(), Vec::new());
            for (x, y) in re.chunks(n).zip(im.chunks(n)) {
                let (p, q) = framp_ref(x, y);
                wf.extend(p);
                wa.extend(q);
            }
            let what = format!("{:?} block~ {}", mode, n);
            assert_eq!(bits(&f), bits(&wf), "{}: frequency outlet", what);
            assert_eq!(bits(&a), bits(&wa), "{}: amplitude outlet", what);
            if n > 4 {
                // the comparison means something: some bins have an amplitude and a frequency
                assert!(a.iter().any(|v| *v != 0.0), "{}", what);
                assert!(f.iter().any(|v| *v != 0.0), "{}", what);
            }
        }
    }
}

#[test]
fn framp_below_four_points_is_refused_with_what_pd_does() {
    for mode in MODES {
        for n in [1usize, 2] {
            let e = refusal(&transform("framp~", n), mode);
            assert!(
                e.contains(&format!("`block~` (node {})", SUB_BASE + 2))
                    && e.contains(&format!(
                        "a canvas below one tick (`block~ {}`) holds `framp~` (node {}), which Pd does not run below 4 \
                         points (it posts `framp: minimum 4 points` and writes neither outlet): not built",
                        n,
                        SUB_BASE + 3
                    )),
                "{:?} {}: {}",
                mode,
                n,
                e
            );
        }
    }
}

#[test]
fn framp_nested_below_one_tick_or_beside_a_delay_line_is_refused() {
    // `framp~` in `pd b` (`block~ 4`, or no `block~`) inside `pd s` (`block~ 16`).
    let nested = |inner_block: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n\
             #N canvas 0 0 450 300 b 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 framp~;\n#X obj 10 70 outlet~;\n{}\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 40 pd b;\n#X obj 10 70 outlet~;\n\
             #X obj 100 10 block~ 16;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 40 pd s;\n\
             #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            inner_block
        )
    };
    let beside = canvas(
        "block~ 8",
        &["framp~", "delwrite~ d 10"],
        "#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n#X connect 3 0 5 0;\n",
    );
    for mode in MODES {
        for inner in ["#X obj 100 10 block~ 4;\n", ""] {
            let e = refusal(&nested(inner), mode);
            assert!(
                e.contains("`framp~` (node")
                    && e.contains("a transform is built only in the `block~ N` canvas itself"),
                "{:?} {:?}: {}",
                mode,
                inner,
                e
            );
        }
        let e = refusal(&beside, mode);
        assert!(
            e.contains(&format!(
                "`delwrite~` (node {}) is a delay line beside `framp~` (node {}) in a canvas below one tick (`block~ 8`)",
                SUB_BASE + 4,
                SUB_BASE + 3
            )),
            "{:?}: {}",
            mode,
            e
        );
    }
}
