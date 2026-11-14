//! Cycle 138 (w3-vcfamp, B123): `vcf~`'s qinv / ampcorrect under -fcompat=libpd / pdlang are cached on q's bits in
//! the slot ([`super::pd_vcf_qcoefs`], words 3-5 of [`super::PD_VCF_WORDS`]) instead of computed per sample. Every
//! test renders a whole patch with the cached kernel and with master's per-sample kernel
//! ([`super::PD_VCF_Q_PER_SAMPLE`]) and requires every output bit equal, in both pd modes and two host partitions.
use crate::slice0::pdvcf_cycle120_tests as c120;
use crate::slice0::*;

const PARTS: [usize; 2] = [64, 37];

/// in1 = phasor~ 300 * 0.2 (node 1), in2 = phasor~ 5 * 4000 + 100 (node 4): a positive centre (100 to 4100 Hz), so
/// qinv reaches the output (cycle 120's centre is negative over these renders: cf = 0 hides qinv).
const HEAD: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 phasor~ 300;\n#X obj 0 0 *~ 0.2;\n\
                    #X obj 0 0 phasor~ 5;\n#X obj 0 0 *~ 4000;\n#X obj 0 0 +~ 100;\n\
                    #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";

/// `vcf~ <q>` on [`HEAD`]'s inputs (node 5 is vcf~, 6 dac~), then `extra` objects from 7.
fn vcf_patch(q: &str, extra: &str) -> String {
    format!(
        "{}#X obj 0 0 vcf~ {};\n#X obj 0 0 dac~;\n{}#X connect 1 0 5 0;\n#X connect 4 0 5 1;\n\
         #X connect 5 0 6 0;\n#X connect 5 1 6 1;\n",
        HEAD, q, extra
    )
}

/// Renders `pd` in `mode` with the cached kernel and with master's, asserts every bit equal; returns the cached
/// render's (out1, out2).
fn same_as_master(
    pd: &str,
    mode: pdparse::CompatMode,
    part: usize,
    w: &str,
) -> (Vec<f32>, Vec<f32>) {
    let (l, r) = c120::run(pd, mode, 48000.0, part);
    super::PD_VCF_Q_PER_SAMPLE.with(|f| f.set(true));
    let (ml, mr) = c120::run(pd, mode, 48000.0, part);
    super::PD_VCF_Q_PER_SAMPLE.with(|f| f.set(false));
    c120::same(&l, &ml, &format!("{} out1 vs master's kernel", w));
    c120::same(&r, &mr, &format!("{} out2 vs master's kernel", w));
    (l, r)
}

/// q changed every millisecond (metro 1 -> counter -> * 0.37, so 0.37, 0.74, ...; 48 samples, not a block
/// multiple): every change recomputes, every other sample reuses the cache.
#[test]
fn pd_vcf_q_changed_mid_render() {
    let extra = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                 #X obj 0 0 * 0.37;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n\
                 #X connect 10 0 9 1;\n#X connect 9 0 11 0;\n#X connect 11 0 5 2;\n";
    for mode in c120::MODES {
        for part in PARTS {
            let w = format!("{:?} metro q part {}", mode, part);
            let (l, _) = same_as_master(&vcf_patch("2", extra), mode, part, &w);
            assert!(l.iter().all(|x| x.is_finite()), "{}: finite", w);
        }
    }
}

/// The first sample: a creation q (folded, never cached), a q message at load equal to the cache's start value
/// (`-3` is clamped to +0 by sigvcf_ft1: the cache is hit on sample 0 without a recompute), -0 (ft1 keeps it:
/// different bits, the same qinv / ampcorrect), and a positive q at load (recomputed on sample 0).
#[test]
fn pd_vcf_q_first_sample() {
    for mode in c120::MODES {
        for part in PARTS {
            for q in ["0", "0.5", "-1"] {
                same_as_master(
                    &vcf_patch(q, ""),
                    mode,
                    part,
                    &format!("{:?} creation q {}", mode, q),
                );
            }
            for msg in ["-3", "-0", "0.5", "1e+30"] {
                let extra = format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X connect 7 0 8 0;\n#X connect 8 0 5 2;\n",
                    msg
                );
                let w = format!("{:?} load q {} part {}", mode, msg, part);
                same_as_master(&vcf_patch("2", &extra), mode, part, &w);
            }
        }
    }
}

/// A NaN q (inf - inf: 1e30 * 1e30 overflows f32; sigvcf_ft1's clamps pass a NaN): the q <= 0 path with
/// ampcorrect NaN; a NaN's bits compare equal, so it is cached too. Then q = 3 after 10 ms and NaN again after 20 ms.
#[test]
fn pd_vcf_q_nan() {
    let extra = "#X obj 0 0 loadbang;\n#X msg 0 0 1e+30;\n#X obj 0 0 * 1e+30;\n#X obj 0 0 t f f;\n\
                 #X obj 0 0 - ;\n#X obj 0 0 del 10;\n#X msg 0 0 3;\n#X obj 0 0 del 20;\n\
                 #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 1 11 1;\n\
                 #X connect 10 0 11 0;\n#X connect 11 0 5 2;\n#X connect 7 0 12 0;\n#X connect 12 0 13 0;\n\
                 #X connect 13 0 5 2;\n#X connect 7 0 14 0;\n#X connect 14 0 8 0;\n";
    for mode in c120::MODES {
        for part in PARTS {
            let w = format!("{:?} NaN q part {}", mode, part);
            let (l, r) = same_as_master(&vcf_patch("2", extra), mode, part, &w);
            // the NaN reached c_q: out1 = in1 * NaN, out2 = +0 in the first block; finite once q = 3
            assert!(
                l[0].is_nan() && r[0].to_bits() == 0,
                "{}: NaN q at sample 0",
                w
            );
            assert!(
                l[600..900].iter().all(|x| x.is_finite()),
                "{}: q = 3 after 10 ms",
                w
            );
            assert!(
                l[1100..].iter().all(|x| x.is_nan()),
                "{}: NaN again after 20 ms",
                w
            );
        }
    }
}

/// q <= 0 at run time: q = 4, then -2 (clamped to +0) after 10 ms, then 0.25 after 20 ms. The q <= 0 path keeps its
/// result (out1 = in1 * ampcorrect, out2 = +0), and its ampcorrect is cached.
#[test]
fn pd_vcf_q_nonpositive() {
    let extra = "#X obj 0 0 loadbang;\n#X msg 0 0 4;\n#X obj 0 0 del 10;\n#X msg 0 0 -2;\n\
                 #X obj 0 0 del 20;\n#X msg 0 0 0.25;\n#X connect 7 0 8 0;\n#X connect 8 0 5 2;\n\
                 #X connect 7 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 5 2;\n#X connect 7 0 11 0;\n\
                 #X connect 11 0 12 0;\n#X connect 12 0 5 2;\n";
    // the vcf~ inputs alone (in1 = node 1 to the left channel)
    let inp = format!("{}#X obj 0 0 dac~;\n#X connect 1 0 5 0;\n", HEAD);
    for mode in c120::MODES {
        let (x, _) = c120::run(&inp, mode, 48000.0, 64);
        for part in PARTS {
            let w = format!("{:?} q <= 0 part {}", mode, part);
            let (l, r) = same_as_master(&vcf_patch("1", extra), mode, part, &w);
            // q = +0: ampcorrect = 1, so out1 = in1 exactly and out2 = +0 (blocks 7..14)
            assert!(
                r[448..960].iter().all(|v| v.to_bits() == 0),
                "{}: out2 = +0 while q = 0",
                w
            );
            c120::same(
                &l[448..960],
                &x[448..960],
                &format!("{} out1 = in1 while q = 0", w),
            );
            assert!(
                l[960..].iter().zip(&x[960..]).any(|(a, b)| a != b),
                "{}: filtering again",
                w
            );
        }
    }
}

/// The cached kernel has no double op outside the recompute block (`pdvcf.q_new`), and a creation q keeps none at
/// all (folded): the per-sample path is float and integer only.
#[test]
fn pd_vcf_q_double_only_in_recompute_block() {
    for mode in c120::MODES {
        let ir = |pd: &str| {
            let ctx = Context::create();
            let mut patch = pdparse::parse_patch(pd).expect("parses");
            patch.compat = mode;
            let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
            m.verify().expect("verifies");
            m.print_to_string().to_string()
        };
        let extra =
            "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X connect 7 0 8 0;\n#X connect 8 0 5 2;\n";
        let s = ir(&vcf_patch("2", extra));
        assert!(
            s.contains("pdvcf.q_new"),
            "{:?}: a message q is cached",
            mode
        );
        // every `double` op of the kernel sits in a pdvcf.q_new block
        let mut blk = String::new();
        for line in s.lines() {
            let head = line.split_whitespace().next().unwrap_or("");
            if !line.starts_with(' ') && head.ends_with(':') {
                blk = head.to_string();
            }
            if line.contains("%pdvcf_") && line.contains("double") {
                assert!(
                    blk.starts_with("pdvcf.q_new"),
                    "{:?}: {} in block {}",
                    mode,
                    line,
                    blk
                );
            }
        }
        let s = ir(&vcf_patch("2", ""));
        assert!(
            !s.contains("pdvcf.q_new"),
            "{:?}: a creation q is folded",
            mode
        );
    }
}
