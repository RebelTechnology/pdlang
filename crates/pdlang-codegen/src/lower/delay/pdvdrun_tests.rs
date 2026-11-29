//! A pd-mode `vd~`'s place in the tick from the sample loop's own `fn` counter (`abi.rs` `emit_block_loop`,
//! `vd_slot`) in runs that start mid-tick: a host message into the delay time (`r host -> sig~ -> +~`) at samples 1,
//! 31, 63 and 64 of a tick, which splits pdlang mode's block loop at its sample (libpd mode delivers it at its tick's
//! start), under delay sweeps on a 1 ms line (the ring's edges and both clamps) and a 10 ms line (delays across many
//! ticks), the reader first and the writer first, on the root canvas and in `block~ 32` and `block~ 16` canvases,
//! through host buffers of 64, 37 and 1 samples. Each is checked bit for bit against the port of Pd's block code
//! (`pdvdguard_tests::pd_ref_n`) on the same input and delay signal.

use super::pdvd_cycle117_tests::tree;
use super::pdvdguard_tests::{diffs, pd_ref_n};
use super::*;
use crate::lower::*;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

type Ev = pdlang_control::control::HostEvent;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PARTS: [usize; 3] = [64, 37, 1];
const SR: f64 = 48000.0;
const TICKS: u32 = 60;

/// The ctx module's IR before optimisation. (The binding drops the module's temporaries before `ctx`: a tail
/// expression would outlive it.)
#[allow(clippy::let_and_return)]
fn ctx_ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &tree(text, mode), None).expect("builds");
    let s = m.print_to_string().to_string();
    s
}

/// The ctx ABI at `SR` driven by `ev` (`Err(n)`: n samples in host buffers of up to `part`; `Ok`:
/// `pdlang_send_message`): (left, right).
fn render(text: &str, mode: CompatMode, ev: &[Ev], part: usize) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &tree(text, mode), None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                let rc = unsafe { sendf.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) };
                assert_eq!(rc, 1, "the host message is taken");
            }
            Err(n) => {
                let mut left = *n as usize;
                while left > 0 {
                    let k = part.min(left);
                    let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * k];
                    unsafe { proc_.call(cp, out.as_mut_ptr(), k as i32) };
                    l.extend_from_slice(&out[..k]);
                    r.extend_from_slice(&out[k..]);
                    left -= k;
                }
            }
        }
    }
    (l, r)
}

/// A tick of samples, then a host message into `r host` due at sample 1, 31, 63 or 64 of the next tick (in turn),
/// `TICKS` times: delay offsets in ms of -0.1 .. 0.1.
fn events() -> Vec<Ev> {
    let h = pdlang_control::control::hv_hash_str("host");
    (0..TICKS)
        .flat_map(|j| {
            let k = [1.0, 31.0, 63.0, 64.0][j as usize % 4];
            let v = 0.05 * ((j * 3) % 5) as f32 - 0.1;
            [Err(64), Ok((h, k * 1000.0 / SR, vec![v]))]
        })
        .collect()
}

/// Root canvas: `osc~ 220 -> delwrite~ a <wms>` (left) and `<sweep> + (r host -> sig~) -> vd~ a` (right), the writer
/// first in Pd's order when `wf` (its chain created after the reader's). `tap`: the right channel is the delay signal.
fn root(wms: f32, sweep: &[&str; 3], wf: bool, tap: bool) -> String {
    let chain = [
        sweep[0], sweep[1], sweep[2], "r host", "sig~", "+~", "vd~ a",
    ];
    let wms = format!("delwrite~ a {}", wms);
    let wr = ["osc~ 220", wms.as_str()];
    let (c, w) = if wf { (0, chain.len()) } else { (wr.len(), 0) };
    let objs: Vec<&str> = if wf {
        chain.iter().chain(wr.iter()).copied().collect()
    } else {
        wr.iter().chain(chain.iter()).copied().collect()
    };
    let dac = objs.len();
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s += &format!("#X obj 20 {} {};\n", 20 + 30 * i, o);
    }
    s += &format!("#X obj 20 {} dac~;\n", 20 + 30 * dac);
    let out = if tap { c + 5 } else { c + 6 };
    for (a, ao, b, bi) in [
        (c, 0, c + 1, 0),
        (c + 1, 0, c + 2, 0),
        (c + 2, 0, c + 5, 0),
        (c + 3, 0, c + 4, 0),
        (c + 4, 0, c + 5, 1),
        (c + 5, 0, c + 6, 0),
        (w, 0, w + 1, 0),
        (w, 0, dac, 0),
        (out, 0, dac, 1),
    ] {
        s += &format!("#X connect {} {} {} {};\n", a, ao, b, bi);
    }
    s
}

/// `osc~ 220` (left) and the delay signal `<sweep> + (r host -> sig~)` into `pd r`, a `block~ <n>` canvas: `inlet~ ->
/// delwrite~ d <wms>`, `inlet~ -> vd~ d -> outlet~` (right), the vd~ first in Pd's order. `tap`: the canvas's outlet
/// is the delay signal.
fn blocked(n: u32, wms: f32, sweep: &[&str; 3], tap: bool) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 220;\n#X obj 200 20 {};\n#X obj 200 50 {};\n#X obj 200 80 {};\n\
         #X obj 300 20 r host;\n#X obj 300 50 sig~;\n#X obj 200 110 +~;\n\
         #N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 delwrite~ d {};\n#X obj 150 10 inlet~;\n\
         #X obj 150 40 vd~ d;\n#X obj 150 70 outlet~;\n#X obj 300 10 block~ {};\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X connect {} 0 4 0;\n#X restore 20 140 pd r;\n#X obj 20 170 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 6 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 1;\n\
         #X connect 0 0 7 0;\n#X connect 6 0 7 1;\n#X connect 0 0 8 0;\n#X connect 7 0 8 1;\n",
        sweep[0],
        sweep[1],
        sweep[2],
        wms,
        n,
        if tap { 2 } else { 3 }
    )
}

/// The patch (`text`, its delay tap `tap`) in both pd modes and every host buffer, against Pd's block code at block
/// length `n`; the patch keeps the loop's `fn` counter, and pdlang mode splits its block loop at a host message.
fn check(text: &str, tap: &str, wms: f32, wf: bool, n: usize) {
    let plan = DelayPlan::build(&tree(text, CompatMode::Libpd)).expect("plans");
    assert_eq!(
        plan.vds[0].pd.map(|v| v.writer_first),
        Some(wf),
        "Pd's order\n{}",
        text
    );
    let ev = events();
    for mode in MODES {
        let ir = ctx_ir(text, mode);
        assert!(
            ir.contains("%pdvd_fn.v"),
            "{:?}: the loop's fn counter",
            mode
        );
        assert_eq!(
            ir.contains("blk.hwait"),
            mode == CompatMode::Pdlang,
            "{:?}: the host split",
            mode
        );
        for part in PARTS {
            let (x, y) = render(text, mode, &ev, part);
            let (x2, dms) = render(tap, mode, &ev, part);
            assert_eq!(
                x.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                x2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "the same input"
            );
            assert!(y.iter().any(|v| *v != 0.0), "audible");
            let want = pd_ref_n(&x, &dms, SR as f32, wms, wf, mode, n);
            assert_eq!(
                diffs(&y, &want),
                vec![],
                "{:?} host buffer {} block {} writer first {}\n{}",
                mode,
                part,
                n,
                wf,
                text
            );
        }
    }
}

/// The delay signal moves at each message's own sample in pdlang mode, at the start of its tick in libpd mode.
#[test]
fn a_host_message_moves_the_delay_mid_tick_in_pdlang_mode() {
    let sw = ["sig~ 1", "*~ 1", "+~ 1"];
    let tap = root(10.0, &sw, false, true);
    let ev = events();
    // message j is sent after tick j, due at sample `64 (j + 1) + k`
    let due: Vec<usize> = (0..TICKS as usize)
        .map(|j| 64 * (j + 1) + [1, 31, 63, 64][j % 4])
        .collect();
    for mode in MODES {
        let (_, dms) = render(&tap, mode, &ev, 37);
        let moves: Vec<usize> = (1..dms.len())
            .filter(|&i| dms[i].to_bits() != dms[i - 1].to_bits())
            .collect();
        let want: Vec<usize> = match mode {
            CompatMode::Pdlang => due.clone(),
            _ => due.iter().map(|d| d / 64 * 64).collect(),
        };
        assert!(moves.len() >= 40, "{:?}: {} moves", mode, moves.len());
        for i in moves {
            assert!(want.contains(&i), "{:?}: a move at sample {}", mode, i);
        }
    }
    assert!(due.iter().any(|d| d % 64 != 0), "mid-tick messages");
}

#[test]
fn reader_first_with_mid_tick_runs_matches_pd() {
    // 1 ms at 48 k: c_n 112, limit 48, delsamps = 48 * ms - 64 (the low clamp below 1.354 ms, the high one from
    // 2.312 ms); 10 ms: c_n 544, limit 480, the sweep 1 .. 9 ms (delsamps -16 .. 368)
    for (wms, sw) in [
        (1.0f32, ["osc~ 7", "*~ 0.65", "+~ 1.85"]),
        (10.0, ["osc~ 3", "*~ 4", "+~ 5"]),
    ] {
        check(
            &root(wms, &sw, false, false),
            &root(wms, &sw, false, true),
            wms,
            false,
            64,
        );
    }
}

#[test]
fn writer_first_with_mid_tick_runs_matches_pd() {
    // the writer first: delsamps = 48 * ms, limit 48 (1 ms), the sweep below the band (`pdvdguard_tests`); 10 ms: the
    // sweep 0.5 .. 9.5 ms (delsamps 24 .. 456)
    for (wms, sw) in [
        (1.0f32, ["osc~ 7", "*~ 0.38", "+~ 0.5"]),
        (10.0, ["osc~ 3", "*~ 4.5", "+~ 5"]),
    ] {
        check(
            &root(wms, &sw, true, false),
            &root(wms, &sw, true, true),
            wms,
            true,
            64,
        );
    }
}

#[test]
fn block_32_and_16_canvases_with_mid_tick_runs_match_pd() {
    // block~ 32, 1 ms: c_n 80, limit 48, delsamps = 48 * ms - 32 (the clamps at 0.688 and 1.667 ms); block~ 16, 1 ms:
    // c_n 64, limit 48, delsamps = 48 * ms - 16 (0.354 and 1.333 ms); 10 ms lines swept 1 .. 9 ms
    for n in [32u32, 16] {
        for (wms, sw) in [
            (1.0f32, ["osc~ 7", "*~ 0.65", "+~ 1.0"]),
            (10.0, ["osc~ 3", "*~ 4", "+~ 5"]),
        ] {
            check(
                &blocked(n, wms, &sw, false),
                &blocked(n, wms, &sw, true),
                wms,
                false,
                n as usize,
            );
        }
    }
}
