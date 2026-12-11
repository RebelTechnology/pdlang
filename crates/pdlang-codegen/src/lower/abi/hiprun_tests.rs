//! The pd modes' `hip~` tested once per run (`emit_block_loop`'s `hip_dup`), as Pd's `sighip_perform` tests
//! `coef < 1` once per block (d_filter.c:61-79): the run's `i.pick` computes every stepped `hip~`'s coefficient from
//! what the header read and takes a run in which all are below 1 to a copy of the body (`i.body.hip`) that steps each
//! as the filter alone; every other run takes the body that tests per sample, as before. In the sample loop and the
//! block loop, with and without a `tabwrite~` copy, and in output: bit for bit Pd's per-block choice, over host calls
//! of several lengths and cutoffs that cross 1 inside a render.
use super::noalias_tests::ctx_module;
use super::tabwrun_tests::func_cfg;
use super::test_proc::PlanarProcIn;
use crate::lower::delay::DEFAULT_MAX_SR;
use crate::lower::test_send::HostSend;
use pdlang_front::pdparse::CompatMode;
use std::collections::{BTreeMap, BTreeSet};

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f32 = 48000.0;

/// `[adc~] -> [hip~ <l>] -> dac~` left and `[adc~] -> [hip~ <r>] -> dac~` right; with `pin`, `[r pin]` (a host
/// receive: the block loop) into the left `hip~`'s cutoff.
fn patch(l: &str, r: &str, pin: bool) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r pin;\n\
         #X obj 20 110 hip~ {l};\n#X obj 120 110 hip~ {r};\n#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n\
         #X connect 3 0 1 0;\n#X connect 4 0 1 1;\n"
    );
    if pin {
        s.push_str("#X connect 2 0 3 1;\n");
    }
    s
}

/// The loop census's `plc_tabwrite.pd` (`pdlang-tools/harness/testdata/loop-census/`; `adc~ -> tabwrite~ plct`, `[r pin] -> [t b]` into it) with `adc~ -> [hip~ 500] -> dac~`.
const PTABHIP: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #N canvas 0 0 450 300 (subpatch) 0;\n#X array plct 1024 float 1;\n#A 0 0.5 -0.25 0.75 1 0.125;\n\
    #X coords 0 1 1024 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n#X obj 20 110 r pin;\n#X obj 20 140 t b;\n\
    #X obj 20 170 tabwrite~ plct;\n#X obj 20 200 hip~ 500;\n#X connect 0 0 5 0;\n#X connect 3 0 4 0;\n\
    #X connect 4 0 5 0;\n#X connect 0 0 6 0;\n#X connect 6 0 1 0;\n#X connect 6 0 1 1;\n";

fn with_pin<R>(f: impl FnOnce() -> R) -> R {
    pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), f)
}

/// `text`'s unoptimised ctx module in `mode`, as text.
fn ir_of(text: &str, mode: CompatMode) -> String {
    let c = inkwell::context::Context::create();
    let m = with_pin(|| ctx_module(&c, text, mode, DEFAULT_MAX_SR));
    m.verify().expect("verifies");
    m.print_to_string().to_string()
}

/// The lines of the copy that starts at block `first`: every block it reaches before its latch `latch`.
pub(super) fn copy_lines(
    cfg: &BTreeMap<String, (Vec<String>, Vec<String>)>,
    first: &str,
    latch: &str,
) -> (BTreeSet<String>, Vec<String>) {
    let mut seen = BTreeSet::new();
    let mut lines = Vec::new();
    let mut todo = vec![first.to_string()];
    while let Some(b) = todo.pop() {
        if b == latch || !seen.insert(b.clone()) {
            continue;
        }
        let (ls, succ) = cfg.get(&b).unwrap_or_else(|| panic!("no block {}", b));
        lines.extend(ls.iter().cloned());
        todo.extend(succ.iter().cloned());
    }
    (seen, lines)
}

/// How many lines define a value whose name starts `%<stem>`.
fn defs(lines: &[String], stem: &str) -> usize {
    lines
        .iter()
        .filter(|l| l.starts_with(&format!("%{}", stem)) && l.contains(" = "))
        .count()
}

/// The `hip~` copy holds the two filters with no `coef < 1` test and no select; the other copy is the per-sample
/// test's (a compare and two selects per `hip~`); `i.pick` tests both coefficients, made from the carrier where the
/// cutoff is message-driven. In the sample loop (constant cutoffs) and in the block loop.
#[test]
fn the_hip_copy_steps_the_filter_alone() {
    for mode in PD_MODES {
        for pin in [false, true] {
            let ir = ir_of(&patch("500", "40", pin), mode);
            let cfg = func_cfg(&ir, "pdlang_process_in");
            let what = format!("{mode:?} pin {pin}");
            let (pick, _) = cfg
                .get("i.pick")
                .unwrap_or_else(|| panic!("{what}: no i.pick\n{ir}"));
            let tests = pick
                .iter()
                .filter(|l| l.contains("_rlt1 = fcmp olt float"))
                .count();
            assert_eq!(tests, 2, "{what}: i.pick's tests\n{ir}");
            assert_eq!(
                pick.iter().any(|l| l.contains("_rcoef")),
                pin,
                "{what}: the run's coefficient from the carrier\n{ir}"
            );
            let (fast_bbs, fast) = copy_lines(&cfg, "i.body.hip", "i.inc.hip");
            assert!(!fast_bbs.contains("i.body"), "{what}: the copies meet");
            assert_eq!(defs(&fast, "pdhip_new"), 2, "{what}: the filters\n{ir}");
            for v in ["pdhip_lt1", "pdhip_out", "pdhip_next"] {
                assert_eq!(defs(&fast, v), 0, "{what}: `%{v}` in the hip~ copy\n{ir}");
            }
            assert!(
                !fast.iter().any(|l| l.contains(" select ")),
                "{what}: a select in the hip~ copy\n{ir}"
            );
            let (slow_bbs, slow) = copy_lines(&cfg, "i.body", "i.inc");
            assert!(!slow_bbs.contains("i.body.hip"), "{what}: the copies meet");
            for v in ["pdhip_lt1", "pdhip_out", "pdhip_next"] {
                assert_eq!(defs(&slow, v), 2, "{what}: `%{v}` in the tested copy\n{ir}");
            }
        }
    }
}

/// With a `tabwrite~` stepped in runs, each of its two copies has a `hip~` copy: four bodies, each on a latch of
/// its own, the `hip~` test first.
#[test]
fn a_tabwrite_run_has_four_copies() {
    for mode in PD_MODES {
        let ir = ir_of(PTABHIP, mode);
        let cfg = func_cfg(&ir, "pdlang_process_in");
        for b in [
            "i.pick",
            "i.pick.hip",
            "i.pick.test",
            "i.body",
            "i.body.idle",
            "i.body.hip",
            "i.body.idle.hip",
        ] {
            assert!(cfg.contains_key(b), "{mode:?}: no {b}\n{ir}");
        }
        let (_, idle_hip) = copy_lines(&cfg, "i.body.idle.hip", "i.inc.idle.hip");
        assert_eq!(defs(&idle_hip, "pdhip_new"), 1, "{mode:?}\n{ir}");
        assert_eq!(defs(&idle_hip, "pdhip_lt1"), 0, "{mode:?}\n{ir}");
        assert_eq!(defs(&idle_hip, "tabw0_v"), 0, "{mode:?}: writer code\n{ir}");
        let (_, rec_hip) = copy_lines(&cfg, "i.body.hip", "i.inc.hip");
        assert_eq!(defs(&rec_hip, "pdhip_lt1"), 0, "{mode:?}\n{ir}");
        assert!(defs(&rec_hip, "tabw0_v") > 0, "{mode:?}: no write\n{ir}");
    }
}

/// sighip_ft1's coefficient (d_filter.c:41-50, its `2 * 3.14159` the lowering's `PD_FILT_TWOPI`) at [`SR`], as the
/// reference computes it.
fn coef(hz: f32) -> f32 {
    let f = if hz > 0.0 { hz } else { 0.0 };
    let c = (1.0 - (f as f64 * crate::lower::eval::PD_FILT_TWOPI) / SR as f64) as f32;
    let c = if c < 1.0 { c } else { 1.0 };
    if c > 0.0 {
        c
    } else {
        0.0
    }
}

/// Pd's hip~ over `input`, its cutoff `hz[s]` at sample `s`: `sighip_perform` (d_filter.c:52-81) with its block's
/// coefficient, `last` flushed (`PD_BIGORSMALL`) at each tick's end.
fn model(input: &[f32], hz: &[f32]) -> Vec<f32> {
    let mut last = 0f32;
    let mut out = Vec::with_capacity(input.len());
    for (s, &x) in input.iter().enumerate() {
        let c = coef(hz[s]);
        if c < 1.0 {
            let normal = (1.0 + c) * 0.5;
            let new = c * last + x;
            out.push((new - last) * normal);
            last = new;
        } else {
            out.push(x);
            last = 0.0;
        }
        let u = last.to_bits();
        if s % 64 == 63 && (u & 0x2000_0000) == ((u >> 1) & 0x2000_0000) {
            last = 0.0;
        }
    }
    out
}

/// A host input with small values Pd flushes among ordinary ones.
fn input(total: usize) -> Vec<f32> {
    let mut x = 0x2545_f491u32;
    (0..total)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            if i % 37 == 5 {
                1e-30
            } else {
                (x as f32 / u32::MAX as f32) * 2.0 - 1.0
            }
        })
        .collect()
}

/// Where a host message sent before the call starting at `start`, due at sample `t`, lands: pdlang mode at its own
/// sample; libpd mode at the start of the tick that holds it, or the next one when that has already begun.
fn host_lands(mode: CompatMode, start: usize, t: usize) -> usize {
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

/// Two `hip~`s, one with `coef < 1` and one at 1 (the tested copy in every run), both below 1 (the `hip~` copy in
/// every run), and a left cutoff the host moves across 1 and back (`0`: coefficient 1; `1e6`: clamped to 0; `-3`:
/// cutoff 0), in both loops and both pd modes, over host calls of several lengths: each channel is Pd's, bit for
/// bit.
#[test]
fn a_run_copy_renders_as_pd() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(renders)
        .expect("thread")
        .join()
        .expect("joins");
}

fn renders() {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    const TOTAL: usize = 64 * 10;
    let mut s37 = vec![37usize; 17];
    s37.push(TOTAL - 37 * 17);
    let splits: [&[usize]; 4] = [&[TOTAL], &[64; 10], &s37, &[1, 63, 100, 28, 5, 443]];
    let ev: [(usize, f32); 4] = [(100, 0.0), (230, 1e6), (300, -3.0), (520, 300.0)];
    let cases: [(&str, &str, bool); 4] = [
        ("500", "0", false),
        ("500", "40", false),
        ("500", "40", true),
        ("500", "0", true),
    ];
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    let inp = input(TOTAL);
    for mode in PD_MODES {
        for (l, r, pin) in cases {
            let c = inkwell::context::Context::create();
            let m = with_pin(|| ctx_module(&c, &patch(l, r, pin), mode, DEFAULT_MAX_SR));
            m.verify().expect("verifies");
            let ee = m
                .create_jit_execution_engine(inkwell::OptimizationLevel::None)
                .expect("jit");
            let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
            let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
            let pr = PlanarProcIn::get(&ee).expect("pdlang_process_in");
            let send = pin.then(|| HostSend::get(&ee).expect("pdlang_send"));
            let sz = unsafe { size.call() } as usize;
            for split in splits {
                assert_eq!(split.iter().sum::<usize>(), TOTAL);
                let mut st = vec![0u128; sz / 16 + 1];
                let cp = st.as_mut_ptr() as *mut u8;
                unsafe { init.call(cp, SR as f64) };
                let (mut lo, mut ro) = (Vec::new(), Vec::new());
                let mut landed: Vec<(usize, f32)> = Vec::new();
                let mut now = 0usize;
                for &k in split {
                    if let Some(send) = &send {
                        for (at, v) in ev.iter().filter(|(at, _)| *at >= now && *at < now + k) {
                            let at = if mode == CompatMode::Pdlang { *at } else { now };
                            let ms = (at - now) as f64 * 1000.0 / SR as f64;
                            let rc = unsafe { send.send_name(cp, "pin", ms, &[*v]) };
                            assert_eq!(rc, 1, "pdlang_send: queued");
                            landed.push((host_lands(mode, now, at), *v));
                        }
                    }
                    let mut o = vec![0f32; 2 * k];
                    unsafe { pr.call(cp, inp[now..now + k].as_ptr(), 1, o.as_mut_ptr(), k as i32) };
                    lo.extend_from_slice(&o[..k]);
                    ro.extend_from_slice(&o[k..]);
                    now += k;
                }
                let mut hz_l = vec![l.parse::<f32>().unwrap(); TOTAL];
                for (at, v) in &landed {
                    for h in hz_l[*at..].iter_mut() {
                        *h = *v;
                    }
                }
                let hz_r = vec![r.parse::<f32>().unwrap(); TOTAL];
                for (ch, got, hz) in [("L", &lo, &hz_l), ("R", &ro, &hz_r)] {
                    let want = model(&inp, hz);
                    let first = (0..TOTAL).find(|&s| got[s].to_bits() != want[s].to_bits());
                    assert_eq!(
                        first, None,
                        "{mode:?} hip~ {l} / {r} pin {pin} split {split:?} {ch}: first differing frame, \
                         landed {landed:?}"
                    );
                }
            }
        }
    }
}
