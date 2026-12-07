//! A pd-mode `line~` idle at a block-loop run's start (`rt::PdLineRun`: no ticks left once the run's tick start has
//! consumed a pending retarget) takes the run start's `.idle` block, which computes no `biginc` and no tick-start
//! step, and its run end writes no cell. Rendered bit for bit as the model (`control::PdLine`, Pd's `d_ctl.c`) in
//! both pd modes: on the run-time queue, a host's ramps, jumps and retargets landing at run boundaries, at tick
//! starts and inside a run (pdlang mode's mid-tick message), beside a `del` ramp that idles while the other ramps;
//! on the static schedule, two lines ramping and idling in turn; over host calls of 1, 32, 64 and 100 frames and
//! mixed lengths, across tick ends.
use super::super::*;
use super::test_proc::PlanarProc;
use crate::lower::delay::DEFAULT_MAX_SR;
use crate::lower::test_send::HostSend;
use inkwell::context::Context;
use pdlang_control::control::{pd_effect, pd_time, PdLine};
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f64 = 48000.0;
const TOTAL: usize = 64 * 24;

/// `[r pin] -> [line~]` to the left channel (the host's line), `[loadbang] -> [del 3] -> [0.1 4( -> [line~]` and
/// `[loadbang] -> [del 20] -> [0 1( ->` that `line~` to the right one.
const QPATCH: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 r pin;\n#X obj 20 50 line~;\n\
    #X obj 20 80 dac~;\n#X obj 200 20 loadbang;\n#X obj 200 50 del 3;\n#X msg 200 80 0.1 4;\n\
    #X obj 200 110 line~;\n#X obj 300 50 del 20;\n#X msg 300 80 0 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
    #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 2 1;\n#X connect 3 0 7 0;\n\
    #X connect 7 0 8 0;\n#X connect 8 0 6 0;\n";

/// The static schedule's two lines: `[loadbang] -> [del 5] -> [0.1 4(` (three `biginc` steps that miss 0.1) and
/// `-> [del 15] -> [-0.5 2(` into the left `line~`, `[loadbang] -> [0.25 10(` into the right one (ramping from the
/// first tick while the left idles).
const SPATCH: &str = "#N canvas 0 0 900 700 10;\n#X obj 30 30 loadbang;\n#X obj 30 60 del 5;\n\
    #X msg 30 90 0.1 4;\n#X obj 30 120 line~;\n#X obj 30 150 dac~;\n#X obj 130 60 del 15;\n#X msg 130 90 -0.5 2;\n\
    #X msg 230 90 0.25 10;\n#X obj 230 120 line~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
    #X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 3 0;\n#X connect 0 0 7 0;\n\
    #X connect 7 0 8 0;\n#X connect 8 0 4 1;\n";

/// The host's messages to `pin`: (sample, value, ramp ms or a jump). A ramp whose three `biginc` steps miss its
/// target (an idle tick start then sets `value = target`) idles out; a ramp at a tick start from that value,
/// retargeted mid-tick while it ramps; a jump mid-tick; a ramp, a jump into it, a last ramp, then idle to the end.
const HOST: [(usize, f32, Option<f32>); 7] = [
    (0, 0.1, Some(4.0)),
    (384, -1.0, Some(3.0)),
    (450, 0.25, Some(1.0)),
    (600, 0.5, None),
    (700, 2.0, Some(5.0)),
    (777, 0.75, None),
    (1000, -0.5, Some(1.5)),
];

/// The host calls' lengths: runs of 1, 32, 64 and 100 frames and a mix (each sums to [`TOTAL`]).
fn splits() -> Vec<Vec<usize>> {
    let fill = |pat: &[usize]| {
        let mut v = Vec::new();
        let mut left = TOTAL;
        for &k in pat.iter().cycle() {
            if left == 0 {
                break;
            }
            let k = k.min(left);
            v.push(k);
            left -= k;
        }
        v
    };
    vec![
        fill(&[1]),
        fill(&[32]),
        fill(&[64]),
        fill(&[100]),
        fill(&[1, 32, 64, 100, 37]),
    ]
}

fn with_pin<R>(f: impl FnOnce() -> R) -> R {
    pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), f)
}

/// The tick start (a sample) at which a `del <ms>` from the loadbang instant takes effect.
fn del_at(ms: f32) -> usize {
    pd_effect(pd_time(0.0, ms), SR) as usize
}

/// The model of one `line~` over [`TOTAL`] samples, `msgs` (sample, value, ramp ms or a jump) each taken before its
/// sample: at a tick start as Pd's message, mid-tick as pdlang mode's (`PdLine::msg_mid`).
fn model(msgs: &[(usize, f32, Option<f32>)]) -> Vec<f32> {
    let mut l = PdLine::default();
    (0..TOTAL)
        .map(|s| {
            for &(_, v, ms) in msgs.iter().filter(|m| m.0 == s) {
                let o = (s & 63) as u32;
                if o == 0 {
                    l.msg(v, ms, SR);
                } else {
                    l.msg_mid(v, ms, SR, o);
                }
            }
            l.sample(s as u32)
        })
        .collect()
}

fn first_diff(got: &[f32], want: &[f32]) -> Option<(usize, f32, f32)> {
    assert_eq!(got.len(), want.len());
    (0..got.len())
        .find(|&i| got[i].to_bits() != want[i].to_bits())
        .map(|i| (i, got[i], want[i]))
}

/// The unoptimised module's blocks named `<nm>.idle` / `<nm>.ramp` (a value LLVM renames keeps its stem): the line's
/// run start is the branching one.
fn idle_blocks(ir: &str) -> usize {
    ir.lines()
        .filter(|l| {
            l.split(':').next().is_some_and(|b| {
                (b.starts_with("qpdln.idle") || b.starts_with("pdline")) && b.contains(".idle")
            })
        })
        .count()
}

/// The queue's two lines in the block loop: the host's line (ramps, jumps and retargets at run boundaries and inside
/// runs) and the `del` line (one ramp each way, idle while the host's ramps), each channel the model's.
#[test]
fn an_idle_queue_line_renders_as_the_model() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(queue_renders)
        .expect("thread")
        .join()
        .expect("joins");
}

fn queue_renders() {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    let want_r = model(&[
        (del_at(3.0), 0.1, Some(4.0)),
        (del_at(20.0), 0.0, Some(1.0)),
    ]);
    for mode in MODES {
        let c = Context::create();
        let m = with_pin(|| super::noalias_tests::ctx_module(&c, QPATCH, mode, DEFAULT_MAX_SR));
        m.verify().expect("verifies");
        let ir = m.print_to_string().to_string();
        assert!(
            idle_blocks(&ir) >= 2,
            "{mode:?}: not the idle-branching run start for both lines\n{ir}"
        );
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = PlanarProc::get(&ee).expect("pdlang_process");
        let send = HostSend::get(&ee).expect("pdlang_send");
        let sz = unsafe { size.call() } as usize;
        for split in splits() {
            let mut st = vec![0u128; sz / 16 + 1];
            let cp = st.as_mut_ptr() as *mut u8;
            unsafe { init.call(cp, SR) };
            let (mut lo, mut ro) = (Vec::new(), Vec::new());
            let mut landed: Vec<(usize, f32, Option<f32>)> = Vec::new();
            let mut now = 0usize;
            for &k in &split {
                for &(at, v, ms) in HOST.iter().filter(|e| e.0 >= now && e.0 < now + k) {
                    // pdlang mode: due at its own sample; libpd mode: sent for the call's start, it lands at the
                    // start of the tick that holds it, or the next one when that has already begun.
                    let (send_at, lands) = match mode {
                        CompatMode::Pdlang => (at, at),
                        _ => {
                            let s = now / 64 * 64;
                            (now, if s >= now { s } else { s + 64 })
                        }
                    };
                    let dms = (send_at - now) as f64 * 1000.0 / SR;
                    let atoms: Vec<f32> = std::iter::once(v).chain(ms).collect();
                    let rc = unsafe { send.send_name(cp, "pin", dms, &atoms) };
                    assert_eq!(rc, 1, "pdlang_send: queued");
                    landed.push((lands, v, ms));
                }
                let mut o = vec![0f32; 2 * k];
                unsafe { pr.call(cp, o.as_mut_ptr(), k as i32) };
                lo.extend_from_slice(&o[..k]);
                ro.extend_from_slice(&o[k..]);
                now += k;
            }
            let want_l = model(&landed);
            for (ch, got, want) in [("L", &lo, &want_l), ("R", &ro, &want_r)] {
                assert_eq!(
                    first_diff(got, want),
                    None,
                    "{mode:?} split {:?} {ch}: (frame, got, want), landed {landed:?}",
                    &split[..split.len().min(8)]
                );
            }
        }
    }
}

/// JIT `pdlang_render` of `text` in `mode` over [`TOTAL`] frames in host blocks of `bs` (block-major L, R), with the
/// unoptimised module's text.
fn render(text: &str, mode: CompatMode, bs: usize) -> (Vec<f32>, Vec<f32>, String) {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ir = m.print_to_string().to_string();
    let ee = m
        .create_jit_execution_engine(inkwell::OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let nblk = TOTAL.div_ceil(bs);
    let mut out = vec![f32::NAN; 2 * bs * nblk];
    unsafe { f.call(out.as_mut_ptr(), SR, bs as i32, nblk as i32) };
    let mut l: Vec<f32> = out.chunks(2 * bs).flat_map(|b| b[..bs].to_vec()).collect();
    let mut r: Vec<f32> = out.chunks(2 * bs).flat_map(|b| b[bs..].to_vec()).collect();
    l.truncate(TOTAL);
    r.truncate(TOTAL);
    (l, r, ir)
}

/// The static schedule's two lines in the block loop, one ramping while the other idles, in host blocks of 1, 32,
/// 64 and 100 frames: each channel the model's.
#[test]
fn an_idle_static_line_renders_as_the_model() {
    let want_l = model(&[
        (del_at(5.0), 0.1, Some(4.0)),
        (del_at(15.0), -0.5, Some(2.0)),
    ]);
    let want_r = model(&[(0, 0.25, Some(10.0))]);
    for mode in MODES {
        for bs in [1usize, 32, 64, 100] {
            let (l, r, ir) = render(SPATCH, mode, bs);
            assert!(
                ir.contains("pdline0.idle") && ir.contains("pdline1.idle"),
                "{mode:?}: not the static schedule's idle-branching run start\n{ir}"
            );
            for (ch, got, want) in [("L", &l, &want_l), ("R", &r, &want_r)] {
                assert_eq!(
                    first_diff(got, want),
                    None,
                    "{mode:?} bs {bs} {ch}: (frame, got, want)"
                );
            }
        }
    }
}
