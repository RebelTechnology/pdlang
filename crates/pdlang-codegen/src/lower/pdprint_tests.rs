//! Rule P (docs/DESIGN-pd-ticks.md "`print` time as built"): under `-fcompat=libpd`
//! a `print` reports Pd's logical time `s` (`control::pd_print_ts`), on the run-time queue, the timed path (its
//! deferred `list store` sends included) and `threshold~`'s bangs, while the delivery sample is unchanged. Each
//! test runs the lowered module (JIT, ctx ABI) and checks it against the reference model and against values worked
//! out from Pd's own arithmetic (`pd_time`: `parent + 14112 * (double) ms`); hvcc mode keeps hvcc's stamps.

use super::*;
use pdlang_control::control::{pd_print_ts, pd_time, ControlPlan, TVal};
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

type Seen = (u32, String, String);

thread_local! {
    static SEEN: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    a: *const Atom,
    n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    let t: Vec<String> = atoms
        .iter()
        .map(|x| match x.ty {
            0 => "bang".to_string(),
            1 => format!("{:?}", x.f),
            _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect();
    SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
}

fn patch(pd: &str, mode: CompatMode) -> pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    p
}

/// The lowered module's prints over `total` samples in blocks `parts` (cycled), through the ctx ABI.
fn run(pd: &str, mode: CompatMode, sr: f64, total: usize, parts: &[usize]) -> (Vec<Seen>, String) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let p = patch(pd, mode);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
    m.verify().expect("verifies");
    let ir = m.print_to_string().to_string();
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_print")
        .expect("imports the print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, sr) };
    let (mut pos, mut k) = (0usize, 0usize);
    while pos < total {
        let c = parts[k % parts.len()].min(total - pos);
        k += 1;
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        pos += c;
    }
    (SEEN.with(|s| s.borrow().clone()), ir)
}

fn vals(v: &[TVal]) -> String {
    v.iter()
        .map(|x| match x {
            TVal::Bang => "bang".to_string(),
            TVal::F(f) => format!("{:?}", f),
            TVal::S(s) => s.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The reference model's prints: the queue machine or the timed plan's trace.
fn reference(pd: &str, mode: CompatMode, sr: f64, total: u64) -> Vec<Seen> {
    let cp = ControlPlan::build(&patch(pd, mode))
        .expect("plans")
        .expect("a control plan");
    let tr = if let Some(q) = cp.queue.as_ref() {
        q.run(sr, total)
    } else {
        cp.timed.as_ref().expect("a timed plan").trace_at(sr, total)
    };
    tr.into_iter().map(|(t, l, v)| (t, l, vals(&v))).collect()
}

/// `$PDLANG_HVCC_SRC/<sub>` in the hvcc checkout (`ci/container.sh` sets the variable); panics naming the variable
/// when it is unset or its checkout lacks `sub`.
fn hvcc_path(sub: &str) -> String {
    let root =
        std::env::var("PDLANG_HVCC_SRC").expect("PDLANG_HVCC_SRC (the hvcc checkout) is not set");
    let p = format!("{root}/{sub}");
    assert!(
        std::path::Path::new(&p).exists(),
        "{p} does not exist: PDLANG_HVCC_SRC={root} is not an hvcc checkout"
    );
    p
}

/// `(int) (Pd time of k accumulated `ms` delays)` as a sample, Pd's own sum (`metro_tick` re-arms from its time).
fn chain(ms: f32, k: usize, sr: f64) -> u32 {
    let mut s = 0.0f64;
    for _ in 0..k {
        s = pd_time(s, ms);
    }
    pd_print_ts(s, sr)
}

const METRO: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro 7.7;\n\
#X obj 30 90 print m;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

const DELFRAC: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 del 10.3;\n\
#X msg 30 90 1;\n#X obj 30 120 print frac;\n#X obj 30 150 del 7.45;\n#X msg 30 180 2;\n#X obj 30 210 print frac2;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n\
#X connect 5 0 6 0;\n";

#[test]
fn pdprint_reference_rule() {
    // A tick start reports 64 k (the slack absorbs A's f64 accumulation and the binary32 tick), at every rate of
    // Pd's tpt table; 10 ms is 480 at 48 kHz (research h12 `del 10`), 10.3 ms is floor(494.4...).
    for sr in [
        8000.0, 11025.0, 16000.0, 22050.0, 32000.0, 44100.0, 48000.0, 88200.0, 96000.0, 192000.0,
    ] {
        let tpt = pdlang_control::control::pd_tpt(sr);
        let mut a = 0.0f64;
        for k in 0..20000u32 {
            assert_eq!(pd_print_ts(a, sr), 64 * k, "tick {} at {}", k, sr);
            a += tpt;
        }
    }
    assert_eq!(pd_print_ts(pd_time(0.0, 10.0), 48000.0), 480);
    assert_eq!(pd_print_ts(pd_time(0.0, 10.3), 48000.0), 494);
    assert_eq!(pd_print_ts(pd_time(0.0, 10.3), 44100.0), 454);
    assert_eq!(pd_print_ts(pd_time(0.0, 10.0), 32000.0), 320);
    assert_eq!(pd_print_ts(f64::NAN, 48000.0), 0);
    assert_eq!(pd_print_ts(0.0, 48000.0), 0);
    // `metro 7.7`: Pd's exact sum (369.6 per tick at 48 kHz), not hvcc's sum of truncated 369s.
    assert_eq!(chain(7.7, 5, 48000.0), 1848);
    assert_eq!(chain(7.7, 1, 48000.0), 369);
}

#[test]
fn pdprint_queue_metro() {
    // `metro 7.7` (a loadbang metro is a queue plan): JIT == reference, ts = Pd's accumulated time; delivery is
    // unchanged (the k-th print still runs at the tick start of its time: the horizon cuts the same prints).
    let cp = ControlPlan::build(&patch(METRO, CompatMode::Libpd))
        .unwrap()
        .unwrap();
    assert!(cp.queue.is_some(), "metro takes the run-time queue");
    for sr in [48000.0, 44100.0] {
        for parts in [&[64usize][..], &[1024][..], &[7, 480, 13][..]] {
            let (got, ir) = run(METRO, CompatMode::Libpd, sr, 4800, parts);
            assert!(ir.contains("llvm.fptoui.sat.i32.f64"));
            assert_eq!(
                got,
                reference(METRO, CompatMode::Libpd, sr, 4800),
                "sr {} parts {:?}",
                sr,
                parts
            );
            let want: Vec<u32> = (0..got.len()).map(|k| chain(7.7, k, sr)).collect();
            let ts: Vec<u32> = got.iter().map(|g| g.0).collect();
            assert_eq!(ts, want);
            // Delivered at the tick start of each time: exactly the prints whose tick starts before 4800.
            let n = (0..)
                .take_while(|k| {
                    let mut s = 0.0;
                    for _ in 0..*k {
                        s = pd_time(s, 7.7);
                    }
                    pdlang_control::control::pd_effect(s, sr) < 4800
                })
                .count();
            assert_eq!(got.len(), n);
        }
        // hvcc mode: hvcc's truncated sums, no pd conversion in the IR.
        let (h, ir) = run(METRO, CompatMode::Hvcc, sr, 4800, &[64]);
        assert!(!ir.contains("fptoui.sat.i32.f64"));
        let step = (7.7f32 as f64 * sr / 1000.0) as u32;
        assert_eq!(h[3].0, 3 * step);
    }
}

#[test]
fn pdprint_timed_fractional_delays() {
    // A loadbang -> del chain (the timed path): Pd's exact times 10.3 ms and 10.3 + 7.45 ms.
    let cp = ControlPlan::build(&patch(DELFRAC, CompatMode::Libpd))
        .unwrap()
        .unwrap();
    assert!(cp.timed.is_some() && cp.queue.is_none(), "a timed plan");
    for sr in [48000.0, 44100.0] {
        let t1 = pd_print_ts(pd_time(0.0, 10.3), sr);
        let t2 = pd_print_ts(pd_time(pd_time(0.0, 10.3), 7.45), sr);
        for parts in [&[64usize][..], &[7, 1500][..]] {
            let (got, ir) = run(DELFRAC, CompatMode::Libpd, sr, 2048, parts);
            assert!(ir.contains("tev_pts"));
            assert_eq!(got, reference(DELFRAC, CompatMode::Libpd, sr, 2048));
            assert_eq!(
                got,
                vec![
                    (t1, "frac".into(), "1.0".into()),
                    (t2, "frac2".into(), "2.0".into())
                ]
            );
        }
        // hvcc mode: the sum of truncated terms (hvcc's ts).
        let h1 = (10.3f32 as f64 * sr / 1000.0) as u32;
        let h2 = h1 + (7.45f32 as f64 * sr / 1000.0) as u32;
        let (h, ir) = run(DELFRAC, CompatMode::Hvcc, sr, 2048, &[64]);
        assert!(!ir.contains("tev_pts"));
        assert_eq!(h.iter().map(|x| x.0).collect::<Vec<_>>(), vec![h1, h2]);
    }
    // 48 kHz: Pd 494.4 + 357.6 = 852.0 -> 852; hvcc 494 + 357 = 851.
    assert_eq!(pd_print_ts(pd_time(pd_time(0.0, 10.3), 7.45), 48000.0), 852);
    assert_eq!(
        (10.3f32 as f64 * 48.0) as u32 + (7.45f32 as f64 * 48.0) as u32,
        851
    );
}

#[test]
fn pdprint_timed_metro_delivery_kept() {
    // Delivery stays hvcc's on the timed path: an event whose Pd time is past hvcc's ts is still printed at hvcc's
    // sample (block 64: printed in the block holding hvcc's ts), only its stamp changes. 4 ms chained 3 times at
    // 44.1 kHz: hvcc 176 * 3 = 528; Pd 529.2 -> 529.
    let pd = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 del 4;\n#X obj 30 90 del 4;\n\
#X obj 30 120 del 4;\n#X obj 30 150 print c;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n";
    let (got, _) = run(pd, CompatMode::Libpd, 44100.0, 529, &[1]);
    assert_eq!(got, vec![(529, "c".into(), "bang".into())]);
    let (h, _) = run(pd, CompatMode::Hvcc, 44100.0, 529, &[1]);
    assert_eq!(h, vec![(528, "c".into(), "bang".into())]);
}

#[test]
fn pdprint_deferred_list_store_send() {
    // The p52c probe. In pd mode the `list store` sends are not deferred (Pd's
    // send is synchronous): each prints in its own instant, depth-first (F before P), with no deferred-event table.
    let pd = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/hostrecv/probes/p52c_list_store_send_next_block.pd"
    ))
    .unwrap();
    let r = |t: u32, l: &str, a: &str| (t, l.to_string(), a.to_string());
    let (got, ir) = run(&pd, CompatMode::Libpd, 48000.0, 3000, &[1000]);
    assert!(!ir.contains("tdv_pts"));
    assert_eq!(
        got,
        vec![
            r(0, "F", "7.0 8.0"),
            r(0, "P", "9.0"),
            r(1440, "F", "5.0 8.0"),
            r(1440, "P", "after"),
        ]
    );
    // Two 1000-sample blocks already print all four (nothing waits for a third block).
    let (two, _) = run(&pd, CompatMode::Libpd, 48000.0, 2000, &[1000]);
    assert_eq!(two.len(), 4);
    let (h, _) = run(&pd, CompatMode::Hvcc, 48000.0, 3000, &[1000]);
    assert_eq!(h[3], r(1000, "F", "5.0 8.0"));
}

#[test]
fn pdprint_threshold_tick_end() {
    // test-threshold: hvcc stamps the crossing sample; pd mode Pd's time, the end of the crossing's tick (the
    // 0-delay clock set during dsp_tick runs at A_(k+1), research rule S).
    let pd = std::fs::read_to_string(hvcc_path("tests/pd/control/test-threshold.pd")).unwrap();
    let (h, _) = run(&pd, CompatMode::Hvcc, 48000.0, 30 * 1024, &[1024]);
    let (p, _) = run(&pd, CompatMode::Libpd, 48000.0, 30 * 1024, &[1024]);
    // The timed plan delivers at the tick start in pd mode, so the `del 500` -> 1 and
    // its `del 1` -> 0 into `sig~` (samples 24000 and 24048, one tick) run at the same tick start and the signal never
    // crosses: only hvcc's first print (the 100 ms one) is Pd's (vanilla Pd prints `rest: bang` at 101.333 ms here,
    // line-exact).
    assert_eq!(h.len(), 3);
    assert_eq!(p.len(), 1);
    assert!(!h.is_empty());
    for (a, b) in h.iter().zip(&p) {
        assert_eq!((&a.1, &a.2), (&b.1, &b.2));
        assert_eq!(b.0, (a.0 & !63) + 64, "{:?} vs {:?}", a, b);
    }
}

#[test]
fn pdprint_static_schedule_loadbang() {
    // The static schedule prints only at the loadbang instant (sim.rs refuses a print after a del), Pd time 0:
    // ts 0 in both modes, with pd mode's tick table present (a del 10.3 -> sig~ dispatch).
    let pd = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 t b b;\n#X obj 30 90 print l;\n\
#X obj 150 90 del 10.3;\n#X msg 150 120 0.5;\n#X obj 150 150 sig~;\n#X obj 150 180 dac~;\n#X connect 0 0 1 0;\n\
#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    let cp = ControlPlan::build(&patch(pd, CompatMode::Libpd))
        .unwrap()
        .unwrap();
    assert!(cp.pd_ticks.is_some() && cp.timed.is_none() && cp.queue.is_none());
    for mode in [CompatMode::Libpd, CompatMode::Hvcc] {
        let (got, _) = run(pd, mode, 48000.0, 1024, &[64]);
        assert_eq!(got, vec![(0, "l".to_string(), "bang".to_string())]);
    }
}
