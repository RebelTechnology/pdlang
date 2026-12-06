//! A pd-mode `vd~` / `delread4~` over its guarded ring (`PD_VD_GUARD`, `pd_ring_base`, `pd_mirror_index`, `pd_vd_ir`)
//! at the ring's edges: short lines (rings of 114 and 210 samples, not multiples of 64, so the write head and the
//! 4-point window cross the ring's end at every place in the tick) under delays that sweep the whole range, through
//! both of Pd's clamps and the cause-A band, with the writer first and last, a `vd~` in its own writer's chain
//! (evaluated before the sample's write), a `block~ 32` canvas and a cut tick. Each is checked bit for bit against a
//! port of Pd 0.56-5's `sigdelwrite_perform` + `sigvd_perform` (`src/d_delay.c` at f009fd8d, lines 125-170 and
//! 342-391) at the canvas's block length, through the ctx ABI at host blocks of 64, 512 and 37 samples.

use super::pdvd_cycle117_tests::{bits, pd_interp, tree, vd_patch};
use super::*;
use crate::lower::*;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const CALLS: [usize; 3] = [64, 512, 37];

/// The ctx ABI: `pdlang_init` at `sr`, then `pdlang_process` on host blocks of `call` samples until `n` frames:
/// (left, right).
fn render(text: &str, mode: CompatMode, sr: f64, n: usize, call: usize) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &tree(text, mode), None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, sr) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    while l.len() < n {
        let k = call.min(n - l.len());
        let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * k];
        unsafe { proc_.call(cp, out.as_mut_ptr(), k as i32) };
        l.extend_from_slice(&out[..k]);
        r.extend_from_slice(&out[k..]);
    }
    (l, r)
}

/// Pd's `sigdelwrite_perform` + `sigvd_perform` at block length `n` (`x_vecsize`, the canvas's block): the line `x`
/// written by a `delwrite~ <wms>` (`c_n = pd_cn_bs`, 4 guard samples before the ring), read by a vd~ with delay
/// `dms` (ms per sample) that Pd runs after (`writer_first`) or before the writer in each block. At `n` = 64 this
/// is `pdvd_cycle117_tests::pd_ref_in`.
pub(super) fn pd_ref_n(
    x: &[f32],
    dms: &[f32],
    sr: f32,
    wms: f32,
    writer_first: bool,
    compat: CompatMode,
    n: usize,
) -> Vec<f32> {
    let float = compat.deviates("vd-float");
    let nsamps = pd_cn_bs(sr, wms, n as u32) as usize;
    let mut buf = vec![0f32; nsamps + 4];
    let mut phase = 4usize;
    let srv = (sr as f64 * 0.001) as f32;
    let zerodel: f32 = if writer_first { 0.0 } else { n as f32 };
    let limit = (nsamps - n) as f32;
    let mut out = vec![0f32; x.len()];
    let write = |buf: &mut Vec<f32>, phase: &mut usize, blk: &[f32]| {
        for &f in blk {
            buf[*phase] = if pdlang_control::control::pd_bigorsmall(f) {
                0.0
            } else {
                f
            };
            *phase += 1;
            if *phase == nsamps + 4 {
                for j in 0..4 {
                    buf[j] = buf[nsamps + j];
                }
                *phase = 4;
            }
        }
    };
    for t0 in (0..x.len() - x.len() % n).step_by(n) {
        if writer_first {
            write(&mut buf, &mut phase, &x[t0..t0 + n]);
        }
        let wp = phase as i64;
        let mut fnv = (n - 1) as f32;
        for i in 0..n {
            let mut del = srv * dms[t0 + i] - zerodel;
            if del.is_nan() || del < 1.00001f32 {
                del = 1.00001f32;
            }
            if del > limit {
                del = limit;
            }
            del += fnv;
            fnv -= 1.0;
            let idel = del as i32;
            let frac = del - idel as f32;
            let mut bp = wp - idel as i64;
            if bp < 4 {
                bp += nsamps as i64;
            }
            let bp = bp as usize;
            let (d, c, b, a) = (buf[bp - 3], buf[bp - 2], buf[bp - 1], buf[bp]);
            out[t0 + i] = pd_interp(a, b, c, d, frac, float);
        }
        if !writer_first {
            write(&mut buf, &mut phase, &x[t0..t0 + n]);
        }
    }
    out
}

/// The first 8 sample indices where `y` and `want` differ in bits, with both values.
pub(super) fn diffs(y: &[f32], want: &[f32]) -> Vec<(usize, f32, f32)> {
    (0..y.len())
        .filter(|&i| y[i].to_bits() != want[i].to_bits())
        .take(8)
        .map(|i| (i, y[i], want[i]))
        .collect()
}

/// A slow sweep of the delay in ms: `osc~ <hz> -> *~ <amp> -> +~ <mid>`.
fn sweep(hz: &str, amp: f32, mid: f32) -> [String; 3] {
    [
        format!("osc~ {}", hz),
        format!("*~ {}", amp),
        format!("+~ {}", mid),
    ]
}

/// `vd_patch`'s vd~ output and Pd's block code on the same input and delay signal, rendered through the ctx ABI.
fn check_root(wms: f32, delay: &[String], wf: bool, sr: f32, mode: CompatMode, n: usize) {
    let d: Vec<&str> = delay.iter().map(String::as_str).collect();
    for call in CALLS {
        let (x, y) = render(&vd_patch(wms, &d, wf, false), mode, sr as f64, n, call);
        let (x2, dms) = render(&vd_patch(wms, &d, wf, true), mode, sr as f64, n, call);
        assert_eq!(bits(&x), bits(&x2), "the same input");
        assert!(y.iter().any(|v| *v != 0.0), "audible");
        let want = pd_ref_n(&x, &dms, sr, wms, wf, mode, 64);
        assert_eq!(
            diffs(&y, &want),
            vec![],
            "delwrite~ {} ms, delay {:?}, writer first {}, sr {}, {:?}, host block {}",
            wms,
            delay,
            wf,
            sr,
            mode,
            call
        );
    }
}

#[test]
fn the_reference_at_block_64_is_cycle_117s() {
    let x: Vec<f32> = (0..64 * 30)
        .map(|i| ((i * 37 % 101) as f32) * 0.01 - 0.5)
        .collect();
    let dms: Vec<f32> = (0..x.len()).map(|i| 0.2 + (i % 97) as f32 * 0.03).collect();
    for wf in [false, true] {
        for compat in MODES {
            let a = pd_ref_n(&x, &dms, 48000.0, 1.0, wf, compat, 64);
            let b = super::pdvd_cycle117_tests::pd_ref_in(&x, &dms, 48000.0, 1.0, wf, compat);
            assert_eq!(bits(&a), bits(&b));
        }
    }
}

#[test]
fn reader_first_window_across_the_ring_end_matches_pd() {
    // delwrite~ 1 ms at 48 k: c_n 112, the ring S = 114, Pd's limit 48; the reader first: delsamps = 48 * ms - 64, the
    // low clamp below 1.354 ms, the band (delsamps in [47, 48]) and the high clamp from 2.312 ms. The sweep spans
    // 1.2 .. 2.5 ms; 44.1 k: c_n 108, limit 44, the clamps at 1.474 and 2.449 ms, the sweep 1.3 .. 2.6 ms
    for mode in MODES {
        check_root(1.0, &sweep("7", 0.65, 1.85), false, 48000.0, mode, 64 * 120);
        check_root(1.0, &sweep("5", 0.65, 1.95), false, 44100.0, mode, 64 * 120);
        // a 3 ms line (c_n 208, S 210) and fixed delays on the band and the clamps
        check_root(3.0, &sweep("3", 2.2, 3.3), false, 48000.0, mode, 64 * 120);
        for ms in ["0", "1.354", "2.3", "2.311", "2.3125", "2.333", "9"] {
            check_root(
                1.0,
                &[format!("sig~ {}", ms)],
                false,
                48000.0,
                mode,
                64 * 40,
            );
        }
    }
}

#[test]
fn writer_first_window_across_the_ring_end_matches_pd() {
    // the writer first: delsamps = 48 * ms, limit 48 (1 ms); the sweep stays below the band (delsamps < 47: Pd's newer
    // slot there is x[t + 63], `pdvdband_cycle132_tests` `writer_first_band_differs_only_at_tick_zero`)
    for mode in MODES {
        check_root(1.0, &sweep("7", 0.48, 0.49), true, 48000.0, mode, 64 * 120);
        // 44.1 k: limit 44 (0.998 ms), the band from 0.975 ms
        check_root(1.0, &sweep("5", 0.47, 0.47), true, 44100.0, mode, 64 * 120);
        check_root(3.0, &sweep("3", 1.4, 1.5), true, 48000.0, mode, 64 * 120);
        for ms in ["0", "0.01", "0.5", "0.95", "0.97"] {
            check_root(1.0, &[format!("sig~ {}", ms)], true, 48000.0, mode, 64 * 40);
        }
    }
}

#[test]
fn a_vd_in_its_own_writers_chain_across_the_ring_end_matches_pd() {
    // osc~ + 0.5 * vd~ into the writer: Pd runs the vd~ first and pdlang evaluates it before the sample's write
    // (`written` false); right channel the vd~, left the writer's input, the delay a sweep through the band
    let t = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 220;\n#X obj 20 50 +~;\n#X obj 20 80 delwrite~ a 1;\n\
             #X obj 200 20 osc~ 7;\n#X obj 200 50 *~ 0.65;\n#X obj 200 80 +~ 1.85;\n#X obj 200 110 vd~ a;\n\
             #X obj 200 140 *~ 0.5;\n#X obj 20 170 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
             #X connect 7 0 1 1;\n#X connect 1 0 8 0;\n#X connect 6 0 8 1;\n";
    let p = tree(t, CompatMode::Libpd);
    let plan = DelayPlan::build(&p).expect("plans");
    assert!(plan.vds[0]
        .pd
        .is_some_and(|v| !v.writer_first && !v.written));
    let tap = t.replace("#X connect 6 0 8 1;", "#X connect 5 0 8 1;");
    for mode in MODES {
        for call in CALLS {
            let (sum, y) = render(t, mode, 48000.0, 64 * 120, call);
            let (sum2, dms) = render(&tap, mode, 48000.0, 64 * 120, call);
            assert_eq!(bits(&sum), bits(&sum2), "the same input");
            let want = pd_ref_n(&sum, &dms, 48000.0, 1.0, false, mode, 64);
            assert_eq!(diffs(&y, &want), vec![], "{:?} host block {}", mode, call);
        }
    }
}

/// `osc~ 220` (left) and a delay sweep into `pd r`, a `block~ 32` canvas: `inlet~ -> delwrite~ d <wms>`, `inlet~ ->
/// vd~ d -> outlet~` (right). The delay's `inlet~` is created after the writer's chain, so Pd sorts the vd~ first.
/// `tap`: the canvas's outlet is the delay signal itself.
fn block32(wms: f32, delay: &[String], tap: bool) -> String {
    let out_src = if tap { 2 } else { 3 };
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 220;\n#X obj 200 20 {};\n#X obj 200 50 {};\n#X obj 200 80 {};\n\
         #N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 delwrite~ d {};\n#X obj 150 10 inlet~;\n\
         #X obj 150 40 vd~ d;\n#X obj 150 70 outlet~;\n#X obj 300 10 block~ 32;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X connect {} 0 4 0;\n#X restore 20 120 pd r;\n#X obj 20 160 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n#X connect 3 0 4 1;\n#X connect 0 0 5 0;\n\
         #X connect 4 0 5 1;\n",
        delay[0], delay[1], delay[2], wms, out_src
    )
}

#[test]
fn a_block_32_canvas_window_across_the_ring_end_matches_pd() {
    // block~ 32, delwrite~ 1 ms at 48 k: c_n 48 + 32 = 80 (S 82), limit 48; the vd~ first: delsamps = 48 * ms - 32,
    // the clamps at 0.688 and 1.667 ms, the sweep 0.5 .. 1.8 ms
    for (wms, delay) in [
        (1.0f32, sweep("7", 0.65, 1.15)),
        (3.0, sweep("3", 2.0, 2.4)),
    ] {
        for mode in MODES {
            for call in CALLS {
                let (x, y) = render(&block32(wms, &delay, false), mode, 48000.0, 64 * 120, call);
                let (x2, dms) = render(&block32(wms, &delay, true), mode, 48000.0, 64 * 120, call);
                assert_eq!(bits(&x), bits(&x2), "the same input");
                assert!(y.iter().any(|v| *v != 0.0), "audible");
                let want = pd_ref_n(&x, &dms, 48000.0, wms, false, mode, 32);
                assert_eq!(
                    diffs(&y, &want),
                    vec![],
                    "{} ms {:?} host block {}",
                    wms,
                    mode,
                    call
                );
            }
        }
    }
}

#[test]
fn a_cut_tick_window_across_the_ring_end_matches_pd() {
    // `vd_patch`'s writer-first shape with its vd~ into `block_unit_copy~` (a block unit: the tick is cut around it,
    // the vd~ read in the segment before it): the vd~'s bits are those of the same patch with `+~ 0` for the unit,
    // and Pd's
    let delay = sweep("7", 0.48, 0.49);
    let d: Vec<&str> = delay.iter().map(String::as_str).collect();
    let base = vd_patch(1.0, &d, true, false);
    let tap = vd_patch(1.0, &d, true, true);
    // the vd~ -> dac~ right wire through the unit, a box after the dac~ (vd_patch: the delay chain, vd~, osc~,
    // delwrite~, dac~)
    let dac = base.matches("#X obj ").count() - 1;
    let vd = dac - 3;
    let with = |u: &str| {
        base.replace(
            &format!("#X connect {} 0 {} 1;", vd, dac),
            &format!(
                "#X obj 20 200 {};\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 1;",
                u,
                vd,
                dac + 1,
                dac + 1,
                dac
            ),
        )
    };
    for mode in MODES {
        // two host call lengths of whole ticks (a unit patch renders the same at any call length: docs/STATE-ABI.md,
        // the unit staging)
        for call in [64, 512] {
            let (x, y) = render(&with("block_unit_copy~"), mode, 48000.0, 64 * 120, call);
            let (_, yp) = render(&with("+~ 0"), mode, 48000.0, 64 * 120, call);
            let (_, dms) = render(&tap, mode, 48000.0, 64 * 120, call);
            assert_eq!(
                bits(&y),
                bits(&yp),
                "{:?} host block {}: the cut tick",
                mode,
                call
            );
            let want = pd_ref_n(&x, &dms, 48000.0, 1.0, true, mode, 64);
            assert_eq!(diffs(&y, &want), vec![], "{:?} host block {}", mode, call);
        }
    }
}
