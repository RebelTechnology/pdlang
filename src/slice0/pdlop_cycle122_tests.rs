//! Cycle 122 (w2-pdlop, D2): `lop~` and `hip~` under -fcompat=libpd / pdlang are Pd 0.56-5's `siglop_perf_scalar`
//! and `sighip_ft1` / `sighip_perform` (d_filter.c:38-196) as the reference libpd.a computes them (gcc -O3
//! -ffast-math: maxss / minss clamps, `last * (1 - coef) + in * coef`, hip~'s coefficient in double and its normal in
//! f32; harness/evidence/pdlop-cycle122/RESULTS.md), bit for bit: a Rust model of that code against the JIT of the
//! ctx module, every mode that follows Pd, two sample rates and two host partitions.
use super::*;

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

/// The reference's `maxss` / `minss` (`a > b ? a : b`, `a < b ? a : b`).
fn maxss(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}
fn minss(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// siglop_dsp's x_conversion, then siglop_perf_scalar's clamped coef.
fn lop_coef(hz: f32, sr: f32) -> f32 {
    let conv = (PD_FILT_TWOPI / sr as f64) as f32;
    minss(maxss(hz * conv, 0.0), 1.0)
}

/// sighip_ft1's coef.
fn hip_coef(hz: f32, sr: f32) -> f32 {
    let f = maxss(hz, 0.0);
    let c = (1.0 - (f as f64 * PD_FILT_TWOPI) / sr as f64) as f32;
    maxss(minss(c, 1.0), 0.0)
}

/// siglop_perf_scalar per 64-sample block with the cutoff `hz(sample)` (cycle 124: asked per sample, see `hip_model`);
/// `flush` = the block-end flush.
fn lop_model(x: &[f32], hz: impl Fn(usize) -> f32, sr: f32, flush: bool) -> Vec<f32> {
    let mut last = 0f32;
    let mut o = Vec::new();
    for (b, blk) in x.chunks(64).enumerate() {
        for (j, v) in blk.iter().enumerate() {
            // Cycle 124: per sample (see `hip_model`).
            let coef = lop_coef(hz(64 * b + j), sr);
            let fb = 1.0f32 - coef;
            last = last * fb + v * coef;
            o.push(last);
        }
        if flush && blk.len() == 64 && bigorsmall(last) {
            last = 0.0;
        }
    }
    o
}

/// sighip_perform per 64-sample block with the cutoff `hz(sample)`.
/// Cycle 124 (B115 part 2b-ii): `hz` is asked per sample (`hz(sample)`), so a cutoff can change inside a block (pdlang
/// mode's `sample-clock` delivers at the sample); a per-block cutoff is `|i| f(i / 64)`.
fn hip_model(x: &[f32], hz: impl Fn(usize) -> f32, sr: f32, flush: bool) -> Vec<f32> {
    let mut last = 0f32;
    let mut o = Vec::new();
    for (b, blk) in x.chunks(64).enumerate() {
        for (j, v) in blk.iter().enumerate() {
            let coef = hip_coef(hz(64 * b + j), sr);
            if coef < 1.0 {
                let normal = (1.0f32 + coef) * 0.5f32;
                let new = coef * last + v;
                o.push((new - last) * normal);
                last = new;
            } else {
                o.push(*v);
                last = 0.0;
            }
        }
        if flush && blk.len() == 64 && bigorsmall(last) {
            last = 0.0;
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

/// A constant cutoff: lop~'s clamp at both ends and its default 0 (A_DEFFLOAT), hip~'s pass-through at 0.
#[test]
fn pd_lop_hip_constant_cutoff_match_reference() {
    for mode in MODES {
        for sr in [48000.0, 44100.0] {
            for (filt, hz) in [
                ("lop~ 1000", 1000.0f32),
                ("lop~ 0.2", 0.2),
                ("lop~", 0.0),
                ("lop~ -5", -5.0),
                ("lop~ 20000", 20000.0),
                ("hip~ 120", 120.0),
                ("hip~ 0.5", 0.5),
                ("hip~", 0.0),
                ("hip~ -3", -3.0),
                ("hip~ 30000", 30000.0),
            ] {
                for part in PARTS {
                    let (x, y) = run(&patch(filt, ""), mode, sr, part);
                    let m = if filt.starts_with("lop~") {
                        lop_model(&x, |_| hz, sr as f32, true)
                    } else {
                        hip_model(&x, |_| hz, sr as f32, true)
                    };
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

/// A cutoff from the run-time queue: one at load, then a `del` 101 ms later (4848 samples at 48 kHz, in block 75;
/// 4454.1 at 44.1 kHz, in block 69; Pd rule T: due at the start of the tick holding it) from that block on.
#[test]
fn pd_lop_hip_queue_cutoff_from_its_block() {
    for mode in MODES {
        for (sr, blk) in [(48000.0, 75usize), (44100.0, 69)] {
            for (obj, a, b) in [
                ("lop~ 1000", 300.0f32, 7.0f32),
                ("lop~", 2.5, -1.0),
                ("lop~ 5", 0.3, 9000.0),
                ("hip~ 120", 300.0, 0.0),
                ("hip~ 2", -4.0, 9000.0),
                ("hip~", 0.0, 40.0),
            ] {
                let extra = format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 del 101;\n#X msg 0 0 {};\n\
                     #X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 1 1;\n\
                     #X connect 5 0 6 0;\n#X connect 6 0 1 1;\n",
                    a, b
                );
                // Cycle 124 (B115 part 2b-ii, `sample-clock`, a listed move): pdlang mode delivers the del at its own
                // sample (4848; 4454.1 -> 4454), libpd mode at the start of the tick holding it.
                let at = if mode == pdparse::CompatMode::Pdlang {
                    if sr == 48000.0 {
                        4848
                    } else {
                        4454
                    }
                } else {
                    64 * blk
                };
                let hz = |i: usize| if i >= at { b } else { a };
                for part in PARTS {
                    let (x, y) = run(&patch(obj, &extra), mode, sr, part);
                    let m = if obj.starts_with("lop~") {
                        lop_model(&x, hz, sr as f32, true)
                    } else {
                        hip_model(&x, hz, sr as f32, true)
                    };
                    same(
                        &y,
                        &m,
                        &format!("{:?} sr {} {} {} -> {} part {}", mode, sr, obj, a, b, part),
                    );
                }
            }
        }
    }
}

/// The once-per-block PD_BIGORSMALL flush: a 1e-20 input keeps `last` below 2^-64, so it is zeroed after each
/// block's last sample (not per sample), and that changes the output.
#[test]
fn pd_lop_hip_flush_state_once_per_block() {
    for filt in ["lop~ 3000", "hip~ 3000"] {
        let pd = format!(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1e-20;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
            filt
        );
        let x = vec![1e-20f32; N];
        let lop = filt.starts_with("lop~");
        let m = |flush| {
            if lop {
                lop_model(&x, |_| 3000.0, 48000.0, flush)
            } else {
                hip_model(&x, |_| 3000.0, 48000.0, flush)
            }
        };
        let (mf, mn) = (m(true), m(false));
        assert!(
            (0..N).any(|i| mf[i].to_bits() != mn[i].to_bits()),
            "{}: the flush matters for this input",
            filt
        );
        for mode in MODES {
            for part in PARTS {
                let (l, _) = run(&pd, mode, 48000.0, part);
                same(&l, &mf, &format!("{:?} {} part {}", mode, filt, part));
            }
        }
    }
}

/// hvcc mode keeps hvcc's lop~.pd / hip~.pd arithmetic (C3): its IR has no Pd lop~ / hip~ kernel; libpd's has.
#[test]
#[allow(clippy::let_and_return)]
fn pd_lop_hip_only_in_pd_modes() {
    for (filt, tag) in [("lop~ 300", "pdlop_"), ("hip~ 300", "pdhip_")] {
        let ir = |mode: pdparse::CompatMode| {
            let ctx = Context::create();
            // osc~, not noise~: hvcc mode needs a noise~ seed.
            let pd = patch(filt, "").replace("noise~", "osc~ 100");
            let mut patch = pdparse::parse_patch(&pd).expect("parses");
            patch.compat = mode;
            let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
            let s = m.print_to_string().to_string();
            s
        };
        assert!(
            !ir(pdparse::CompatMode::Hvcc).contains(tag),
            "hvcc mode is unchanged"
        );
        for mode in MODES {
            assert!(ir(mode).contains(tag), "{:?} {}", mode, filt);
        }
    }
}
