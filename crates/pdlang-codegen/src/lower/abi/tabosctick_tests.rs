//! The pd modes' `tabosc4~` in tick runs (`eval::PD_TABOSC_RUN_KEY`): on the root canvas, over a fixed-length table,
//! its samples only step `dphase`; the run that starts a tick computes it from `x_phase` and the run that ends a
//! tick renormalises `x_phase` (`tabsig::tabosc_run_start`, `tabosc_run_end`). A cut tick (a `block~ 128`
//! sub-patch) and a table `array size` resizes keep the per-sample tick test; a `block~ 32` sub-patch does not cut
//! the tick, so the root `tabosc4~` beside it steps in runs. The output is Pd's bit for bit (the scalar models
//! below, the ones the per-sample kernel matched: `tabsig::tabosc_ref_tick` in double, d_osc.c in binary32 under
//! `-fprecision=single`) in both pd modes, both precisions, both loops (the sample loop's own tick-run header, and
//! the block loop of a patch with a control plan), every split of the samples into host calls, beside a `lop~` and
//! alone, and with phase messages at a tick start and, in pdlang mode, inside a tick.
//!
//! A mutant that drops the run start's tick test (recomputing `dphase` from `x_phase` at every run start) fails
//! `the_tabosc_is_pds_for_any_call_sizes` on a split with calls that end mid-tick, and one that drops the run
//! start's phase message fails `phase_messages_are_pds_at_the_next_tick_start`. Renormalising `x_phase` at every run
//! end is no mutant: nothing reads `x_phase` before the tick's last run end rewrites it.
use super::super::eval::tabsig::tabosc_ref_tick;
use super::super::pdosc_cycle105_tests::assert_bits;
use super::super::*;
use super::hdrtick_tests::sites_where;
use super::noalias_tests::{ctx_module, m7_o2};
use super::test_proc::{PlanarProc, PlanarProcIn};
use crate::compile::{with_lowering_precision, Precision};
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PRECISIONS: [Precision; 2] = [Precision::Double, Precision::Single];

/// The table's points: `#X array t 35 float 3` (32 + 3 points, a size Pd accepts).
fn vals(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (i as f32 * 0.37).sin() * 0.8 + (i as f32 * 1.3).cos() * 0.15)
        .collect()
}

/// The graph holding `t`, a sub-canvas of the patch (it takes the next object index).
fn array(n: usize) -> String {
    let v: Vec<String> = vals(n).iter().map(|f| format!("{}", f)).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array t {n} float 3;\n#A 0 {};\n#X coords 0 1 {n} -1 1 1 1 0 0;\n\
         #X restore 0 0 graph;\n",
        v.join(" ")
    )
}

/// What sits beside the `tabosc4~` (its output is dac~ left; dac~ right takes the neighbour's).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Beside {
    Alone,
    /// `[adc~] -> [lop~ 500] -> dac~ right`: a pd filter, whose block count says where the run starts.
    Lop,
    /// `[pd c]` holding an `osc~ 100` and a `block~ 128` -> dac~ right: a cut tick (a `block~` region). A patch with
    /// a block unit builds no `adc~`: the `tabosc4~`'s frequency is `[sig~ 1000]` ([`CUT_FREQ`]).
    Cut,
    /// The same sub-patch with a `block~ 32`: no cut (its `*~` is fused into the tick's loop), so the root
    /// `tabosc4~` still steps in tick runs.
    Sub32,
}

/// The `tabosc4~`'s frequency beside a cut tick ([`Beside::Cut`]).
const CUT_FREQ: f32 = 1000.0;

/// `[adc~] -> [tabosc4~ t] -> [dac~]`, with `phase` an `[r <phase>]` into the tabosc4~'s phase inlet (built with it
/// a host receive: a control plan, the block loop), and `beside` next to it.
fn tabosc_patch(phase: Option<&str>, beside: Beside) -> String {
    let src = if beside == Beside::Cut {
        format!("sig~ {}", CUT_FREQ)
    } else {
        "adc~".to_string()
    };
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 {};\n#X obj 20 50 tabosc4~ t;\n#X obj 20 80 dac~;\n\
         #X obj 20 110 r {};\n",
        src,
        phase.unwrap_or("idle")
    );
    match beside {
        Beside::Alone => s.push_str("#X obj 200 20 r idle2;\n"),
        Beside::Lop => s.push_str("#X obj 200 20 lop~ 500;\n"),
        Beside::Sub32 => s.push_str(
            "#N canvas 0 0 450 300 c 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n\
             #X obj 100 10 block~ 32;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 200 20 pd c;\n",
        ),
        Beside::Cut => s.push_str(
            "#N canvas 0 0 450 300 c 0;\n#X obj 10 10 osc~ 100;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n\
             #X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 200 20 pd c;\n",
        ),
    }
    s.push_str(&array(35));
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    match beside {
        Beside::Alone => {}
        Beside::Cut => s.push_str("#X connect 4 0 2 1;\n"),
        _ => s.push_str("#X connect 0 0 4 0;\n#X connect 4 0 2 1;\n"),
    }
    if phase.is_some() {
        s.push_str("#X connect 3 0 1 1;\n");
    }
    s
}

/// `f` with `[r <name>]` a host receive (`None`: the unconnected `[r idle]`).
fn with_recv<R>(name: Option<&str>, f: impl FnOnce() -> R) -> R {
    let n = name.unwrap_or("idle").to_string();
    pdlang_control::control::with_host_receives(Some(vec![n]), f)
}

/// A test of a place in the tick, as the census counts one: `icmp eq|ne i32 %x, 0|63|64` or `and i32 %x, 63`.
fn tick_test(l: &str) -> bool {
    let cmp = l.contains("icmp eq i32 ") || l.contains("icmp ne i32 ");
    (cmp && (l.ends_with(", 64") || l.ends_with(", 63") || l.ends_with(", 0")))
        || (l.contains("and i32 ") && l.ends_with(", 63"))
}

/// The unoptimised IR text of `text`'s ctx module. (The binding drops the module's temporaries before `c`: a tail
/// expression would outlive it.)
#[allow(clippy::let_and_return)]
fn ctx_text(text: &str, mode: CompatMode, p: Precision) -> String {
    let c = Context::create();
    let m = with_lowering_precision(p, || ctx_module(&c, text, mode, DEFAULT_MAX_SR));
    let s = m.print_to_string().to_string();
    s
}

/// The root `tabosc4~`'s sample loop holds no test of its place in the tick (alone: nothing else in the patch has
/// one), in the sample loop and the block loop.
#[test]
fn the_root_tabosc_tests_no_tick_place_per_sample() {
    for phase in [None, Some("pin")] {
        for mode in PD_MODES {
            for p in PRECISIONS {
                let ir = with_lowering_precision(p, || {
                    with_recv(phase, || m7_o2(&tabosc_patch(phase, Beside::Alone), mode))
                });
                let what = format!("phase {:?} {:?} {:?}", phase, mode, p);
                assert_eq!(ir.contains("blk."), phase.is_some(), "{}\n{}", what, ir);
                let (inside, outside) = sites_where(&ir, tick_test);
                assert!(
                    inside.is_empty(),
                    "{}: a tick test in the sample loop: {:?}\n{}",
                    what,
                    inside,
                    ir
                );
                assert!(outside > 0, "{}: no tick-end test\n{}", what, ir);
            }
        }
    }
}

/// The root `tabosc4~` (alone, beside a `lop~`, with a phase receive) does its tick start and end at the run's; with
/// a cut tick, or over a table `array size` resizes, it tests its place in each sample. (A `tabosc4~` inside a
/// `switch~` canvas is refused.)
#[test]
fn only_the_root_fixed_table_moves_the_tick_work() {
    for mode in PD_MODES {
        for p in PRECISIONS {
            for (phase, beside) in [
                (None, Beside::Alone),
                (None, Beside::Lop),
                (Some("pin"), Beside::Alone),
                (Some("pin"), Beside::Lop),
                (None, Beside::Sub32),
            ] {
                let s = with_recv(phase, || ctx_text(&tabosc_patch(phase, beside), mode, p));
                assert!(
                    s.contains("%tos_dph") && s.contains("%toe_dph") && !s.contains("%to_tick2"),
                    "{:?} {:?} {:?} {:?}\n{}",
                    phase,
                    beside,
                    mode,
                    p,
                    s
                );
            }
            let s = ctx_text(&tabosc_patch(None, Beside::Cut), mode, p);
            assert!(
                s.contains("%to_tick2") && !s.contains("%tos_dph") && !s.contains("%toe_dph"),
                "cut {:?} {:?}\n{}",
                mode,
                p,
                s
            );
            let s = ctx_text(&resize_patch(), mode, p);
            assert!(
                s.contains("%to_tick2") && !s.contains("%tos_dph") && !s.contains("%toe_dph"),
                "resized {:?} {:?}\n{}",
                mode,
                p,
                s
            );
        }
    }
}

const TOTAL: usize = 64 * 12;

/// Splits of [`TOTAL`] frames into host calls: one call, ticks, calls that end mid-tick, single frames.
fn splits() -> Vec<Vec<usize>> {
    let mut v = vec![vec![TOTAL], vec![64; 12], vec![48; 16]];
    v.push(vec![100, 28, 64, 576]);
    v.push(vec![1, 63, 1, 65, 62, 576]);
    let mut s37 = vec![37; 20];
    s37.push(TOTAL - 37 * 20);
    v.push(s37);
    v
}

/// Host steps: `Ok(n)` renders `n` frames, `Err((k, v))` sends `[v(` to `host` due `k` samples after the current time.
type Step = Result<usize, (usize, f32)>;

/// A ctx module built once at precision `p`, run from a fresh `init` at `sr` for each of `runs`: its steps in host
/// calls of its split, `input` (when not empty) as adc~ channel 0; returns each run's dac~ channel 0.
#[allow(clippy::too_many_arguments)]
fn render(
    text: &str,
    mode: CompatMode,
    p: Precision,
    recv: Option<&str>,
    sr: f64,
    input: &[f32],
    runs: &[(&[Step], &[usize])],
) -> Vec<Vec<f32>> {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    let c = Context::create();
    let m = with_lowering_precision(p, || {
        with_recv(recv, || ctx_module(&c, text, mode, DEFAULT_MAX_SR))
    });
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(inkwell::OptimizationLevel::None)
        .expect("jit");
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr_in = PlanarProcIn::get(&ee).ok();
    let pr = PlanarProc::get(&ee).ok();
    let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
    let sz = unsafe { size.call() } as usize;
    let mut outs = Vec::new();
    for (steps, split) in runs {
        let mut st = vec![0u128; sz / 16 + 1];
        let cp = st.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, sr) };
        let mut out = Vec::new();
        let mut calls = split.iter().copied();
        let mut pending = 0usize;
        for step in steps.iter() {
            match step {
                Ok(n) => {
                    let mut left = *n;
                    while left > 0 {
                        if pending == 0 {
                            pending = calls.next().expect("the split covers the render");
                        }
                        let k = left.min(pending);
                        let at = out.len();
                        let mut o = vec![0f32; 2 * k];
                        if input.is_empty() {
                            let pr = pr.as_ref().expect("pdlang_process");
                            unsafe { pr.call(cp, o.as_mut_ptr(), k as i32) };
                        } else {
                            let inp = &input[at..at + k];
                            let pi = pr_in.as_ref().expect("pdlang_process_in");
                            unsafe { pi.call(cp, inp.as_ptr(), 1, o.as_mut_ptr(), k as i32) };
                        }
                        out.extend_from_slice(&o[..k]);
                        left -= k;
                        pending -= k;
                    }
                }
                Err((k, v)) => {
                    let s = sendf.as_ref().expect("pdlang_send_message");
                    let h = pdlang_control::control::hv_hash_str("host");
                    let ms = *k as f64 * 1000.0 / sr;
                    let rc = unsafe { s.call(cp, h, ms, [*v].as_ptr(), 1) };
                    assert_eq!(rc, 1, "pdlang_send_message: queued");
                }
            }
        }
        outs.push(out);
    }
    outs
}

/// A frequency that moves inside ticks: positive and negative, slow (0.5 Hz: steps far below a point), zero, and
/// fast (several points a sample).
fn freq_input(n: usize) -> Vec<f32> {
    let fs = [
        440.0f32, 1234.567, -300.0, 3.0, 0.5, -7.25, 0.0, 30000.0, -50000.0, 24000.0, 5000.0,
    ];
    (0..n).map(|i| fs[(i / 50) % fs.len()]).collect()
}

/// `floor(x)` as the binary32 kernel takes it (a truncation stepped down where it lies above `x`).
fn floor_i32(x: f32) -> i32 {
    let t = if x > -2147483648.0f32 && x < 2147483648.0f32 {
        x.trunc() as i32
    } else {
        i32::MIN
    };
    if x < t as f32 {
        t.wrapping_sub(1)
    } else {
        t
    }
}

/// d_osc.c's `tabosc4_tilde_perform` in binary32 (`-fprecision=single`): one tick of 64 frequency samples over
/// `data`, `x_conv` = `xconv`, the phase `xph` (updated).
fn tabosc_single_tick(data: &[f32], xconv: f32, xph: &mut f32, input: &[f32]) -> Vec<f32> {
    let np = data.len() as i32 - 3;
    let fnp = np as f32;
    let mask = np - 1;
    let conv = fnp * xconv;
    let mut dph = fnp * *xph;
    let mut out = Vec::with_capacity(64);
    for f in input {
        let ip = floor_i32(dph);
        let frac = dph - ip as f32;
        let idx = (ip & mask) as usize;
        dph += f * conv;
        let (a, b, c, d) = (data[idx], data[idx + 1], data[idx + 2], data[idx + 3]);
        let cmb = c - b;
        let t = ((a - d) + cmb * 3.0) * frac - (a + a) + (b * 3.0 - d);
        let k = (1.0f32 - frac) * 0.1666667f32;
        out.push((t * k + cmb) * frac + b);
    }
    let jp = floor_i32(dph);
    let turns = jp.wrapping_sub(jp & mask) as f32;
    *xph = (dph - turns) * (1.0f32 / fnp);
    out
}

/// Pd's output over `freq` (whole ticks) at `sr` in precision `p`: tick k reads `table(k)`, and Pd's `x_phase` is
/// set to `sets[j].1` before tick `sets[j].0` (the last one of a tick wins).
fn model(
    p: Precision,
    table: &dyn Fn(usize) -> Vec<f32>,
    sr: f64,
    freq: &[f32],
    sets: &[(usize, f32)],
) -> Vec<f32> {
    let xconv = 1.0f32 / sr as f32;
    let (mut xd, mut xs) = (0.0f64, 0.0f32);
    let mut out = Vec::new();
    for (k, blk) in freq.chunks(64).enumerate() {
        if let Some((_, v)) = sets.iter().rev().find(|(t, _)| *t == k) {
            xd = *v as f64;
            xs = *v;
        }
        let data = table(k);
        match p {
            Precision::Double => {
                let inp: [f32; 64] = blk.try_into().expect("whole ticks");
                out.extend_from_slice(&tabosc_ref_tick(&data, xconv, &mut xd, &inp));
            }
            Precision::Single => out.extend(tabosc_single_tick(&data, xconv, &mut xs, blk)),
        }
    }
    out
}

#[test]
fn the_tabosc_is_pds_for_any_call_sizes() {
    let data = vals(35);
    for sr in [48000.0, 44100.0] {
        let input = freq_input(TOTAL);
        let cut_input = vec![CUT_FREQ; TOTAL];
        for p in PRECISIONS {
            for beside in [Beside::Alone, Beside::Lop, Beside::Cut, Beside::Sub32] {
                let (freq, input) = match beside {
                    Beside::Cut => (&cut_input[..], &[][..]),
                    _ => (&input[..], &input[..]),
                };
                let want = model(p, &|_| data.clone(), sr, freq, &[]);
                for phase in [None, Some("pin")] {
                    let text = tabosc_patch(phase, beside);
                    // A patch with a block unit processes whole ticks: a call of another length is staged, with a
                    // host block's latency (docs/DESIGN-block-unit.md section 2.3), so it gets the splits of ticks.
                    let sp: Vec<Vec<usize>> = splits()
                        .into_iter()
                        .filter(|s| beside != Beside::Cut || s.iter().all(|n| n % 64 == 0))
                        .collect();
                    let steps: [Step; 1] = [Ok(TOTAL)];
                    let runs: Vec<(&[Step], &[usize])> =
                        sp.iter().map(|s| (&steps[..], &s[..])).collect();
                    for mode in PD_MODES {
                        let got = render(&text, mode, p, phase, sr, input, &runs);
                        for (g, split) in got.iter().zip(&sp) {
                            let what = format!(
                                "{:?} phase {:?} {:?} {:?} sr {} split {:?}",
                                beside, phase, mode, p, sr, split
                            );
                            assert_bits(g, &want, &what);
                        }
                    }
                }
            }
        }
    }
}

/// Where a host message sent with `k` samples' delay after `start` lands: pdlang mode at its own sample; libpd mode at
/// a tick start, Pd's scheduler delivering at the start of the tick that holds it, or the next one when that has
/// already begun.
fn lands(mode: CompatMode, start: usize, k: usize) -> usize {
    let t = start + k;
    match mode {
        CompatMode::Pdlang => t,
        _ => {
            let s = t / 64 * 64;
            if s >= start {
                s
            } else {
                s + 64
            }
        }
    }
}

/// Phase messages through `[r host]` into the tabosc4~'s phase inlet, sent at offsets 0, 1, 37 and 63 after a tick
/// start and after a place inside a tick, then a second one later: Pd's `x_phase` set at the first tick start at or
/// after the sample each mode delivers it (its perform reads `x_phase` only there), for every split.
#[test]
fn phase_messages_are_pds_at_the_next_tick_start() {
    let sr = 48000.0;
    let data = vals(35);
    let input = freq_input(TOTAL);
    for p in PRECISIONS {
        for beside in [Beside::Alone, Beside::Lop] {
            let text = tabosc_patch(Some("host"), beside);
            let sp = splits();
            let mut cases: Vec<(usize, usize, [Step; 5])> = Vec::new();
            for start in [256usize, 293] {
                for k in [0usize, 1, 37, 63] {
                    let steps = [
                        Ok(start),
                        Err((k, 0.25)),
                        Ok(600 - start),
                        Err((5, 1.6)),
                        Ok(TOTAL - 600),
                    ];
                    cases.push((start, k, steps));
                }
            }
            let mut runs: Vec<(&[Step], &[usize])> = Vec::new();
            for (_, _, steps) in &cases {
                for s in &sp {
                    runs.push((&steps[..], &s[..]));
                }
            }
            for mode in PD_MODES {
                let got = render(&text, mode, p, Some("host"), sr, &input, &runs);
                let mut got = got.iter();
                for (start, k, _) in &cases {
                    let a = lands(mode, *start, *k).div_ceil(64);
                    let b = lands(mode, 600, 5).div_ceil(64);
                    let sets = [(a, 0.25f32), (b, 1.6f32)];
                    let want = model(p, &|_| data.clone(), sr, &input, &sets);
                    for split in &sp {
                        let what = format!(
                            "{:?} {:?} {:?} start {} k {} split {:?}",
                            beside, mode, p, start, k, split
                        );
                        assert_bits(got.next().expect("a run"), &want, &what);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A table `array size` resizes (the per-sample kernel, at the table's current length)

const RTICKS: usize = 12;

/// Table `t` (node 0: 7 points), `sig~ 1000` (1) -> `tabosc4~ t` (2) -> dac~ (3), then a loadbang metro (2 ms)
/// counter whose step `k` sends the k-th of 11, 35, 7, 19, 11 into `array size t`.
fn resize_patch() -> String {
    let sizes = [11u32, 35, 7, 19, 11];
    let mut s = String::from(
        "#N canvas 0 0 1 1 10;\n#N canvas 0 0 450 250 (subpatch) 0;\n#X array t 7 float 3;\n\
         #A 0 0.11 -0.52 0.93 0.31 -0.74 0.27 0.66;\n#X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n\
         #X obj 0 0 sig~ 1000;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n",
    );
    s += "#X obj 0 0 loadbang;\n#X obj 0 0 metro 2;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 sel 0 1 2 3 4;\n\
          #X obj 0 0 array size t;\n";
    for z in sizes {
        s += &format!("#X msg 0 0 {};\n", z);
    }
    s += "#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let (lb, met, f, inc, sl, rs) = (4, 5, 6, 7, 8, 9);
    s += &format!(
        "#X connect {lb} 0 {met} 0;\n#X connect {met} 0 {f} 0;\n#X connect {f} 0 {inc} 0;\n\
         #X connect {inc} 0 {f} 1;\n#X connect {f} 0 {sl} 0;\n"
    );
    for k in 0..sizes.len() {
        s += &format!(
            "#X connect {sl} {k} {} 0;\n#X connect {} 0 {rs} 0;\n",
            rs + 1 + k,
            rs + 1 + k
        );
    }
    s
}

/// The table's points up to its current length at the start of each tick, as the queue's reference machine holds them.
fn tick_tables(text: &str, mode: CompatMode) -> Vec<Vec<f32>> {
    let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    patch.compat = mode;
    let n = (RTICKS * 64) as u64;
    let q =
        pdlang_control::control::ControlPlan::build(&pdlang_control::control::desugar_gui(&patch))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
    let (_, first, cap) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| t == "t")
        .cloned()
        .expect("t is resized at run time");
    let key = pdlang_control::control::pd_mtab_len_key("t");
    let (_, lc, _) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| *t == key)
        .cloned()
        .expect("its length cell");
    let cols: Vec<Vec<f32>> = (0..cap)
        .map(|i| q.run_cell(48000.0, n, first + i).0)
        .collect();
    let lens = q.run_cell(48000.0, n, lc).0;
    (0..RTICKS)
        .map(|t| {
            let s = t * 64;
            let len = lens[s] as usize;
            cols[..len].iter().map(|c| c[s]).collect()
        })
        .collect()
}

/// A table `array size` resizes at tick starts (every 96 samples: some inside a host call): Pd's output at the
/// table's length at each tick start, both pd modes, both precisions, every split.
#[test]
fn a_resized_table_is_pds() {
    let text = resize_patch();
    let total = RTICKS * 64;
    let freq = vec![1000.0f32; total];
    for mode in PD_MODES {
        let tabs = tick_tables(&text, mode);
        assert!(
            tabs.iter().any(|t| t.len() != tabs[0].len()),
            "{:?}: no resize",
            mode
        );
        let sp: Vec<Vec<usize>> = [vec![total], vec![64; RTICKS], vec![37; 20], vec![1; total]]
            .into_iter()
            .map(|mut s| {
                let used: usize = s.iter().sum();
                if used < total {
                    s.push(total - used);
                }
                s
            })
            .collect();
        let steps: [Step; 1] = [Ok(total)];
        let runs: Vec<(&[Step], &[usize])> = sp.iter().map(|s| (&steps[..], &s[..])).collect();
        for p in PRECISIONS {
            let want = model(p, &|k| tabs[k].clone(), 48000.0, &freq, &[]);
            let got = render(&text, mode, p, None, 48000.0, &[], &runs);
            for (g, split) in got.iter().zip(&sp) {
                assert_bits(g, &want, &format!("{:?} {:?} split {:?}", mode, p, split));
            }
        }
    }
}
