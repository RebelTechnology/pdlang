//! Cycle 120 (w1-pdvcf, D2): `vcf~` under -fcompat=libpd / pdlang is Pd 0.56-5's `sigvcf_perform` (d_osc.h:131-192)
//! as the reference libpd.a computes it (gcc -O3 -ffast-math: `(in1 * ampcorrect) * oneminusr`, maxss clamps, a
//! separate q <= 0 loop; 35ea9b65:harness/evidence/pdvcf-cycle120/RESULTS.md), bit for bit: a Rust model of that code
//! against the JIT of the ctx module, every mode that follows Pd, two sample rates and two host partitions.
use super::*;

pub(super) const MODES: [pdparse::CompatMode; 2] =
    [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const PARTS: [usize; 2] = [64, 37];
const N: usize = 64 * 40;

/// Both dac~ channels of `pd` in `mode` at `sr` over `N` samples, `pdlang_process` called with `part` samples.
pub(super) fn run(
    pd: &str,
    mode: pdparse::CompatMode,
    sr: f64,
    part: usize,
) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    unsafe { init.call(cp, sr) };
    while l.len() < N {
        let c = part.min(N - l.len());
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c]);
        r.extend_from_slice(&out[c..2 * c]);
    }
    (l, r)
}

/// `PD_BIGORSMALL` (m_pd.h:940-945).
fn bigorsmall(f: f32) -> bool {
    let b = f.to_bits();
    (b & 0x2000_0000) == ((b >> 1) & 0x2000_0000)
}

/// The reference's sigvcf_perform, per 64-sample block with `q(block)` (Pd's `c_q`), `flush` = the block-end
/// PD_BIGORSMALL state flush.
pub(super) fn model(
    in1: &[f32],
    in2: &[f32],
    q: impl Fn(usize) -> f32,
    sr: f32,
    flush: bool,
) -> (Vec<f32>, Vec<f32>) {
    const U: f64 = 1572864.0;
    let tab = pd_cos_table_values();
    let normhi = U.to_bits() & 0xffff_ffff_0000_0000;
    let isr = PD_VCF_TWOPI / sr;
    let kidx = 2048f32 / PD_VCF_TWOPI;
    let (mut re, mut im) = (0f32, 0f32);
    let (mut o1, mut o2) = (Vec::new(), Vec::new());
    for (b, (x, c)) in in1.chunks(64).zip(in2.chunks(64)).enumerate() {
        let qb = q(b);
        let amp = (2.0 - 2.0 / (qb as f64 + 2.0)) as f32;
        for (x, c) in x.iter().zip(c) {
            if qb > 0.0 {
                let qinv = 1.0f32 / qb;
                let cf0 = c * isr;
                let cf = if cf0 > 0.0 { cf0 } else { 0.0 };
                let r1 = 1.0f32 - cf * qinv;
                let r = if r1 > 0.0 { r1 } else { 0.0 };
                let bits = ((cf * kidx) as f64 + U).to_bits();
                let idx = ((bits >> 32) as usize) & 2047;
                let frac = (f64::from_bits(normhi | (bits & 0xffff_ffff)) - U) as f32;
                let lerp = |i: usize| tab[i] + frac * (tab[i + 1] - tab[i]);
                let coefr = lerp(idx) * r;
                let coefi = lerp((idx + 1536) & 2047) * r;
                let re2 = re;
                re = ((x * amp) * (1.0f32 - r) + coefr * re2) - coefi * im;
                im = coefi * re2 + coefr * im;
            } else {
                re = x * amp;
                im = 0.0;
            }
            o1.push(re);
            o2.push(im);
        }
        if flush && bigorsmall(re) {
            re = 0.0;
        }
        if flush && bigorsmall(im) {
            im = 0.0;
        }
    }
    (o1, o2)
}

/// Bitwise equality (NaN-safe), with the first difference in the message.
pub(super) fn same(a: &[f32], b: &[f32], what: &str) {
    assert_eq!(a.len(), b.len(), "{}: length", what);
    if let Some(i) = (0..a.len()).find(|i| a[*i].to_bits() != b[*i].to_bits()) {
        panic!("{}: sample {} jit {:e} model {:e}", what, i, a[i], b[i]);
    }
}

pub(super) const HEAD: &str =
    "#N canvas 0 0 100 100 10;\n#X obj 0 0 phasor~ 300;\n#X obj 0 0 *~ 0.2;\n\
                    #X obj 0 0 phasor~ 0.7;\n#X obj 0 0 -~ 0.5;\n#X obj 0 0 *~ 60000;\n\
                    #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";

/// The vcf~ inputs: in1 = phasor~ 300 * 0.2 (left), in2 = (phasor~ 0.7 - 0.5) * 60000 Hz (right: negative
/// centres and centres above sr).
fn inputs(mode: pdparse::CompatMode, sr: f64) -> (Vec<f32>, Vec<f32>) {
    let pd = format!(
        "{}#X obj 0 0 dac~;\n#X connect 1 0 5 0;\n#X connect 4 0 5 1;\n",
        HEAD
    );
    run(&pd, mode, sr, 64)
}

/// `vcf~ <q>` on the inputs; node 5 is vcf~, 6 dac~, then `extra` objects from 7.
fn vcf_patch(q: &str, extra: &str) -> String {
    format!(
        "{}#X obj 0 0 vcf~ {};\n#X obj 0 0 dac~;\n{}#X connect 1 0 5 0;\n#X connect 4 0 5 1;\n\
         #X connect 5 0 6 0;\n#X connect 5 1 6 1;\n",
        HEAD, q, extra
    )
}

/// A creation q (no message): Pd keeps it unclamped (d_osc.c:308-321); q <= 0 takes the q <= 0 loop.
#[test]
fn pd_vcf_static_q_matches_reference() {
    for mode in MODES {
        for sr in [48000.0, 44100.0] {
            let (x, c) = inputs(mode, sr);
            for q in ["0", "5e-06", "0.1", "1", "10", "-1"] {
                let qf: f32 = q.parse().unwrap();
                let (ml, mr) = model(&x, &c, |_| qf, sr as f32, true);
                for part in PARTS {
                    let (l, r) = run(&vcf_patch(q, ""), mode, sr, part);
                    let w = format!("{:?} sr {} q {} part {}", mode, sr, q, part);
                    same(&l, &ml, &format!("{} out1", w));
                    same(&r, &mr, &format!("{} out2", w));
                }
            }
        }
    }
}

/// A q message at load (the run-time queue): sigvcf_ft1 clamps it to [0, 1e19] (d_osc.c:323-328); a list's
/// float element 0 is the q.
#[test]
fn pd_vcf_queue_q_is_clamped_by_ft1() {
    for mode in MODES {
        let (x, c) = inputs(mode, 48000.0);
        for (msg, q) in [
            ("-3", 0.0f32),
            ("1e+30", 1.0e19),
            ("0.5", 0.5),
            ("0.5 7", 0.5),
        ] {
            let extra = format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X connect 7 0 8 0;\n#X connect 8 0 5 2;\n",
                msg
            );
            let (ml, mr) = model(&x, &c, |_| q, 48000.0, true);
            for part in PARTS {
                let (l, r) = run(&vcf_patch("2", &extra), mode, 48000.0, part);
                let w = format!("{:?} msg {} part {}", mode, msg, part);
                same(&l, &ml, &format!("{} out1", w));
                same(&r, &mr, &format!("{} out2", w));
            }
        }
    }
}

/// A q set at run time (a `del` 21 ms after load: 1008 samples at 48 kHz, inside block 15; Pd rule T: due at the
/// start of the tick holding Pd time 21 ms): that block and every later one use the new q.
#[test]
fn pd_vcf_run_time_q_from_its_block() {
    for mode in MODES {
        let (x, c) = inputs(mode, 48000.0);
        let extra = "#X obj 0 0 loadbang;\n#X obj 0 0 del 21;\n#X msg 0 0 7;\n\
                     #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 5 2;\n";
        // 21 ms = 1008 samples, in block 15 (960..1023)
        let (ml, mr) = model(&x, &c, |b| if b >= 15 { 7.0 } else { 0.25 }, 48000.0, true);
        for part in PARTS {
            let (l, r) = run(&vcf_patch("0.25", extra), mode, 48000.0, part);
            let w = format!("{:?} part {}", mode, part);
            same(&l, &ml, &format!("{} out1", w));
            same(&r, &mr, &format!("{} out2", w));
        }
    }
}

/// The once-per-block PD_BIGORSMALL flush: a 1e-20 input keeps the state below 2^-64, so the stored state is
/// zeroed after each block's last sample (not per sample), and that changes the output.
#[test]
fn pd_vcf_flushes_state_once_per_block() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1e-20;\n#X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 1;\n\
              #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n";
    let x = vec![1e-20f32; N];
    let c = vec![1000f32; N];
    let (ml, mr) = model(&x, &c, |_| 1.0, 48000.0, true);
    let (nl, _) = model(&x, &c, |_| 1.0, 48000.0, false);
    assert!(
        (0..N).any(|i| ml[i].to_bits() != nl[i].to_bits()),
        "the flush matters for this input"
    );
    for mode in MODES {
        for part in PARTS {
            let (l, r) = run(pd, mode, 48000.0, part);
            same(&l, &ml, &format!("{:?} part {} out1", mode, part));
            same(&r, &mr, &format!("{:?} part {} out2", mode, part));
        }
    }
}

/// hvcc mode keeps hvcc's vcf~.pd graph (C3): its IR has no Pd vcf~ kernel and no Pd cosine table; libpd's has both.
#[test]
#[allow(clippy::let_and_return)]
fn pd_vcf_only_in_pd_modes() {
    let ir = |mode: pdparse::CompatMode| {
        let ctx = Context::create();
        let mut patch = pdparse::parse_patch(&vcf_patch("1", "")).expect("parses");
        patch.compat = mode;
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        let s = m.print_to_string().to_string();
        s
    };
    let h = ir(pdparse::CompatMode::Hvcc);
    assert!(
        !h.contains("pdvcf_") && !h.contains(PD_COSTAB),
        "hvcc mode is unchanged"
    );
    for mode in MODES {
        let p = ir(mode);
        assert!(
            p.contains("pdvcf_coefr") && p.contains(PD_COSTAB),
            "{:?}",
            mode
        );
    }
}
