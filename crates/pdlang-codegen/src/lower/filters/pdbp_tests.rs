//! `bp~` under -fcompat=libpd / pdlang is Pd 0.56-5's `sigbp` (`src/d_filter.c`) as the reference libpd.a computes it
//! (gcc -O3 -ffast-math: `sigbp_ft1` / `sigbp_dsp` fold `sigbp_docoef` with qcos's f32 polynomial factored and its last
//! two steps in double; `sigbp_perform` in the source's order with the block-end `PD_BIGORSMALL` flush), bit for bit:
//! a Rust model of that code against the JIT of the ctx module, both pd modes, two sample rates and two host
//! partitions. hvcc mode keeps hvcc's bp~.pd chain (its own tests in `lower/tests.rs`).
use super::super::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const PARTS: [usize; 2] = [64, 37];
const N: usize = 64 * 120;

/// Both dac~ channels of `pd` in `mode` at `sr` over `N` samples, `pdlang_process` called with `part` samples.
fn run(pd: &str, mode: pdparse::CompatMode, sr: f64, part: usize) -> (Vec<f32>, Vec<f32>) {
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

fn same(a: &[f32], b: &[f32], what: &str) {
    assert_eq!(a.len(), b.len(), "{}: length", what);
    if let Some(i) = (0..a.len()).find(|i| a[*i].to_bits() != b[*i].to_bits()) {
        panic!("{}: sample {} jit {:e} model {:e}", what, i, a[i], b[i]);
    }
}

/// `PD_BIGORSMALL` (m_pd.h:940-945).
fn bigorsmall(f: f32) -> bool {
    let b = f.to_bits();
    (b & 0x2000_0000) == ((b >> 1) & 0x2000_0000)
}

/// The reference's sigbp_docoef (sigbp_ft1 / sigbp_dsp in libpd.a d_filter.o): (gain, coef1, coef2).
fn coefs(fc: f32, q: f32, sr: f32) -> (f32, f32, f32) {
    let twopi = f32::from_bits(PD_BP_TWOPI_BITS);
    let f = if (fc as f64) < 0.001 { 10.0 } else { fc };
    // maxss: q > 0 ? q : 0.
    let q = if q > 0.0 { q } else { 0.0 };
    let omega = (f * twopi) / sr;
    let (gain, r2, coef2) = if (q as f64) < 0.001 {
        (2.0f32, 0.0f32, 0.0f32)
    } else {
        let od = omega / q;
        let om = if od < 1.0 { od } else { 1.0 };
        let r = 1.0 - om;
        ((omega * r + om) * (om + om), r + r, (om - 1.0) * r)
    };
    let bound = f32::from_bits(PD_BP_QCOS_BOUND_BITS);
    let coef1 = if omega >= -bound && omega <= bound {
        let g = omega * omega;
        let p = (g * f32::from_bits(PD_BP_C720_BITS) + f32::from_bits(PD_BP_C24_BITS)) * (g * g);
        let qc = (p as f64 + (1.0 - g as f64 * 0.5)) as f32;
        qc * r2
    } else {
        0.0
    };
    (gain, coef1, coef2)
}

/// sigbp_perform per 64-sample block with the centre frequency `hz(sample)`; `flush` = the block-end flush.
fn model(x: &[f32], hz: impl Fn(usize) -> f32, q: f32, sr: f32, flush: bool) -> Vec<f32> {
    let (mut last, mut prev) = (0f32, 0f32);
    let mut o = Vec::new();
    for (b, blk) in x.chunks(64).enumerate() {
        for (j, v) in blk.iter().enumerate() {
            let (gain, c1, c2) = coefs(hz(64 * b + j), q, sr);
            let output = (v + c1 * last) + c2 * prev;
            o.push(gain * output);
            prev = last;
            last = output;
        }
        if flush && blk.len() == 64 {
            if bigorsmall(last) {
                last = 0.0;
            }
            if bigorsmall(prev) {
                prev = 0.0;
            }
        }
    }
    o
}

/// `noise~` (node 0) to dac~ (node 2) inlet 0 and through `filt` (node 1) to inlet 1; `extra` objects from node 3.
fn patch(filt: &str, extra: &str) -> String {
    format!(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 noise~;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 2 0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n",
        filt, extra
    )
}

/// The reference's literals are the source's f32 expressions, and its folded `10 * (2.0f * 3.14159f)` (the fc < 0.001
/// branch, `.LC26` = 0x427b53c4) is the f32 product the lowering forms at run time.
#[test]
// `3.14159f` is Pd's literal, not PI.
#[allow(clippy::approx_constant)]
fn pd_bp_literals_are_the_sources() {
    assert_eq!((2.0f32 * 3.14159f32).to_bits(), PD_BP_TWOPI_BITS);
    assert_eq!((0.5f32 * 3.14159f32).to_bits(), PD_BP_QCOS_BOUND_BITS);
    assert_eq!((-1.0f32 / 720.0f32).to_bits(), PD_BP_C720_BITS);
    assert_eq!((1.0f32 / 24.0f32).to_bits(), PD_BP_C24_BITS);
    assert_eq!(
        (10.0f32 * f32::from_bits(PD_BP_TWOPI_BITS)).to_bits(),
        0x427b_53c4
    );
}

/// A constant bp~: Planner 298's sweep points, no arguments (fc 0 -> 10 Hz, q 0), q 0, q < 0, an fc below 0.001, and
/// an fc above sr / 4 (qcos 0).
#[test]
fn pd_bp_constant_matches_reference() {
    for mode in MODES {
        for sr in [48000.0, 44100.0] {
            for (filt, hz, q) in [
                ("bp~ 100 3", 100.0f32, 3.0f32),
                ("bp~ 1000 3", 1000.0, 3.0),
                ("bp~ 6000 3", 6000.0, 3.0),
                ("bp~ 10000 30", 10000.0, 30.0),
                ("bp~ 15000 3", 15000.0, 3.0),
                ("bp~", 0.0, 0.0),
                ("bp~ 700", 700.0, 0.0),
                ("bp~ 1000 0", 1000.0, 0.0),
                ("bp~ 2000 -1", 2000.0, -1.0),
                ("bp~ 0.0005 2", 0.0005, 2.0),
                ("bp~ 3000 0.0005", 3000.0, 0.0005),
                ("bp~ 20 0.01", 20.0, 0.01),
            ] {
                for part in PARTS {
                    let (x, y) = run(&patch(filt, ""), mode, sr, part);
                    let m = model(&x, |_| hz, q, sr as f32, true);
                    same(
                        &y,
                        &m,
                        &format!("{:?} sr {} {} part {}", mode, sr, filt, part),
                    );
                }
            }
        }
    }
}

/// A centre frequency from the run-time queue: one at load, then a `del` 101 ms later (Pd rule T: due at the start of
/// the tick holding it, block 75 at 48 kHz, 69 at 44.1 kHz) from that block on, recomputed at the DSP rate.
#[test]
fn pd_bp_queue_fc_from_its_block() {
    for mode in MODES {
        for (sr, blk) in [(48000.0, 75usize), (44100.0, 69)] {
            for (obj, q, a, b) in [
                ("bp~ 1000 4", 4.0f32, 300.0f32, 7000.0f32),
                ("bp~", 0.0, 2500.0, 0.0),
                ("bp~ 500 2", 2.0, 0.0002, 16000.0),
            ] {
                let extra = format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 del 101;\n#X msg 0 0 {};\n\
                     #X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 1 1;\n\
                     #X connect 5 0 6 0;\n#X connect 6 0 1 1;\n",
                    a, b
                );
                let at = 64 * blk;
                let hz = |i: usize| if i >= at { b } else { a };
                for part in PARTS {
                    let (x, y) = run(&patch(obj, &extra), mode, sr, part);
                    same(
                        &y,
                        &model(&x, hz, q, sr as f32, true),
                        &format!("{:?} sr {} {} {} -> {} part {}", mode, sr, obj, a, b, part),
                    );
                }
            }
        }
    }
}

/// A list into the centre-frequency inlet sets the list's first float (Pd's `inlet_list` -> `typedmess` -> ft1, the
/// rest dropped), not hvcc's element-1 multiplier; a bang changes nothing (Pd's `inlet_wrong`).
#[test]
fn pd_bp_queue_list_and_bang() {
    let extra = "#X obj 0 0 loadbang;\n#X msg 0 0 3000 7;\n#X obj 0 0 del 101;\n#X msg 0 0 bang;\n\
                 #X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 1 1;\n\
                 #X connect 5 0 6 0;\n#X connect 6 0 1 1;\n";
    for mode in MODES {
        for part in PARTS {
            let (x, y) = run(&patch("bp~ 1000 3", extra), mode, 48000.0, part);
            same(
                &y,
                &model(&x, |_| 3000.0, 3.0, 48000.0, true),
                &format!("{:?} list then bang, part {}", mode, part),
            );
        }
    }
}

/// The once-per-block PD_BIGORSMALL flush: a 1e-20 input keeps the state below 2^-64, so last and prev are zeroed
/// after each block's last sample (not per sample), and that changes the output.
#[test]
fn pd_bp_flushes_state_once_per_block() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1e-20;\n#X obj 0 0 bp~ 3000 2;\n#X obj 0 0 dac~;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    let x = vec![1e-20f32; N];
    let (mf, mn) = (
        model(&x, |_| 3000.0, 2.0, 48000.0, true),
        model(&x, |_| 3000.0, 2.0, 48000.0, false),
    );
    assert!(
        (0..N).any(|i| mf[i].to_bits() != mn[i].to_bits()),
        "the flush matters for this input"
    );
    for mode in MODES {
        for part in PARTS {
            let (l, _) = run(pd, mode, 48000.0, part);
            same(&l, &mf, &format!("{:?} part {}", mode, part));
        }
    }
}

/// hvcc mode keeps hvcc's bp~.pd chain (C3): its IR has no Pd bp~ kernel; the pd modes' has.
#[test]
#[allow(clippy::let_and_return)]
fn pd_bp_only_in_pd_modes() {
    let ir = |mode: pdparse::CompatMode| {
        let ctx = Context::create();
        // osc~, not noise~: hvcc mode needs a noise~ seed.
        let pd = patch("bp~ 1000 3", "").replace("noise~", "osc~ 100");
        let mut patch = pdparse::parse_patch(&pd).expect("parses");
        patch.compat = mode;
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        let s = m.print_to_string().to_string();
        s
    };
    assert!(
        !ir(pdparse::CompatMode::Hvcc).contains("pdbp"),
        "hvcc mode is unchanged"
    );
    for mode in MODES {
        assert!(ir(mode).contains("pdbp_"), "{:?}", mode);
    }
}
