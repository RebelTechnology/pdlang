//! `env~` / `threshold~` -> control under -fcompat=libpd / pdlang, Pd 0.56-5's rule S
//! (`docs/RESEARCH-pd-host-timing.md` section 1 'S'): the message leaves at the next tick start (a 0-delay clock set
//! during `dsp_tick`), `env~` runs Pd's `env_tilde_perform` (window < 1 -> 1024 / 512, the warm-up outputs from the
//! first tick), `threshold~`'s dead time counts whole ticks, and the tick's clocks run in Pd's DSP order. Expected
//! values are libpd's (crates/pdlang-codegen/testdata/pdenvthr/results.txt). JIT of the ctx module, every host partition.
use super::*;
use pdlang_front::ids::NodeId;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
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

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const PARTS: [&[usize]; 4] = [&[64], &[512], &[32], &[37]];

/// The prints of `pd` in `mode` at 48 kHz over `total` samples, `pdlang_process` called with `parts` (cycled).
pub(super) fn run(
    pd: &str,
    mode: pdparse::CompatMode,
    total: usize,
    parts: &[usize],
) -> Vec<(u32, String, String)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).unwrap();
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    assert!(m.get_function("pdlang_q_run").is_some(), "a queue plan");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m.get_function("pdlang_host_print").expect("print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let (mut pos, mut k) = (0usize, 0usize);
    while pos < total {
        let c = parts[k % parts.len()].min(total - pos);
        k += 1;
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        pos += c;
    }
    SEEN.with(|s| s.borrow().clone())
}

/// Every mode and host partition gives `want` (checked by `check`).
fn each(pd: &str, total: usize, check: impl Fn(&[(u32, String, String)], &str)) {
    for mode in MODES {
        for parts in PARTS {
            let got = run(pd, mode, total, parts);
            check(&got, &format!("{:?} parts {:?}", mode, parts));
        }
    }
}

fn val(s: &str) -> f32 {
    s.parse::<f32>().unwrap()
}

/// A `del 10` step (rule T: the del runs at the start of tick 448, the tick holding Pd time 10 ms).
const STEP: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 1;\n#X obj 0 0 sig~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

/// Rule S for env~: `env~ 64 64`'s output for tick 448 (the step) leaves at 512 into ANY control object, here
/// `[t f f]` -> `[+ 1]` -> print P (right outlet first) and print E. Before the step each tick prints 0.
#[test]
fn pd_env_into_control_next_tick() {
    let pd = format!(
        "#N canvas 0 0 100 100 10;\n{}#X obj 0 0 env~ 64 64;\n#X obj 0 0 t f f;\n#X obj 0 0 print E;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 print P;\n#X obj 0 0 dac~;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 3 0 9 0;\n",
        STEP
    );
    each(&pd, 1024, |got, ctx| {
        // one output per tick from tick 1 (the warm-up: the first tick's window is output at 64)
        let es: Vec<(u32, f32)> = got
            .iter()
            .filter(|p| p.1 == "E")
            .map(|p| (p.0, val(&p.2)))
            .collect();
        assert_eq!(es.len(), 15, "{}: {:?}", ctx, es);
        for (k, (ts, v)) in es.iter().enumerate() {
            assert_eq!(*ts, 64 * (k as u32 + 1), "{}", ctx);
            // libpd prints 100 (`%g`); the binary32 sum of the 64 Hann weights is 100.00001 dB here
            // libpd's values in pdlang mode too (the del's step at its tick start 448).
            let want = if *ts < 512 { 0.0 } else { 100.0 };
            assert!((*v - want).abs() < 1e-4, "{} at {}: {}", ctx, ts, v);
        }
        let at512: Vec<&(u32, String, String)> = got.iter().filter(|p| p.0 == 512).collect();
        assert_eq!(at512[0].1, "P", "{}", ctx);
        assert!(
            (val(&at512[0].2) - 101.0).abs() < 1e-4,
            "{}: {:?}",
            ctx,
            at512[0]
        );
        assert_eq!(at512[1].1, "E", "{}", ctx);
    });
}

/// env~ window below 1 (env~ 0, env~ -5): Pd's 1024 / period 512. libpd: 65.9025 at 64 (the warm-up, one tick of
/// the window), 91.9206 at 576, then 93.9794 every 512 samples (sig~ 0.5).
#[test]
fn pd_env_window_below_one() {
    for a in ["0", "-5"] {
        let pd = format!(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~ {};\n#X obj 0 0 print o0;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            a
        );
        each(&pd, 4096, |got, ctx| {
            let ts: Vec<u32> = got.iter().map(|p| p.0).collect();
            assert_eq!(
                ts,
                vec![64, 576, 1088, 1600, 2112, 2624, 3136, 3648],
                "{} {}",
                a,
                ctx
            );
            for (k, want) in [65.9025f32, 91.9206, 93.9794].iter().enumerate() {
                assert!(
                    (val(&got[k].2) - want).abs() < 5e-4,
                    "{} {}: {:?}",
                    a,
                    ctx,
                    got[k]
                );
            }
        });
    }
}

/// A period longer than one tick: `env~ 256 100` runs every 128 samples (the period rounded up to a multiple of the
/// 64-sample block, `env_tilde_dsp`), from the first tick: 64, 192, 320, ... (libpd: 77.4478, 87.5358, 87.9588,
/// 87.9588, 91.9178, 93.9794 for a step from 0.25 to 0.5 at tick 448).
#[test]
fn pd_env_period_longer_than_a_tick() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 0.5;\n\
              #X obj 0 0 sig~ 0.25;\n#X obj 0 0 env~ 256 100;\n#X obj 0 0 print e;\n#X connect 0 0 1 0;\n\
              #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    each(pd, 768, |got, ctx| {
        let ts: Vec<u32> = got.iter().map(|p| p.0).collect();
        assert_eq!(ts, vec![64, 192, 320, 448, 576, 704], "{}", ctx);
        // libpd's values in pdlang mode too (the step at its tick start 448).
        let want = [77.4478f32, 87.5358, 87.9588, 87.9588, 91.9178, 93.9794];
        for (p, want) in got.iter().zip(want) {
            assert!(
                (val(&p.2) - want).abs() < 5e-4,
                "{}: {:?} all {:?}",
                ctx,
                p,
                got
            );
        }
    });
}

/// threshold~'s dead time counts whole ticks (`x_deadwait -= x_msecpertick` once per tick): `osc~ 300` into
/// `threshold~ 0.5 5 -0.5 3` gives libpd's 13 bangs, hi / lo alternating, each at a tick start.
#[test]
fn pd_threshold_dead_time_whole_ticks() {
    let pd =
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 threshold~ 0.5 5 -0.5 3;\n\
              #X obj 0 0 print hi;\n#X obj 0 0 print lo;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
              #X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 0 0 4 0;\n";
    let want: Vec<u32> = vec![
        64, 384, 640, 960, 1280, 1600, 1920, 2240, 2560, 2880, 3200, 3520, 3840,
    ];
    each(pd, 4096, |got, ctx| {
        let ts: Vec<u32> = got.iter().map(|p| p.0).collect();
        assert_eq!(ts, want, "{}", ctx);
        for (k, p) in got.iter().enumerate() {
            assert_eq!(p.1, if k % 2 == 0 { "hi" } else { "lo" }, "{}", ctx);
            assert_eq!(p.2, "bang", "{}", ctx);
        }
    });
}

/// Rule S for threshold~ (probe h08): the crossing in tick 448 bangs `del 0` at 512, which runs in the same tick.
#[test]
fn pd_threshold_into_del_next_tick() {
    let pd = format!(
        "#N canvas 0 0 100 100 10;\n{}#X obj 0 0 threshold~ 0.5 0 0.25 0;\n#X obj 0 0 del 0;\n\
         #X obj 0 0 print D;\n#X obj 0 0 dac~;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 3 0 7 0;\n",
        STEP
    );
    each(&pd, 1024, |got, ctx| {
        assert_eq!(
            got,
            &[(512, "D".to_string(), "bang".to_string())],
            "{}",
            ctx
        );
    });
}

/// The right inlet (`ft1`) sets the state: a loadbang `1` makes it high, so `sig~ 0` crosses low (0 < 0.25) in
/// tick 0 and the low outlet bangs at 64; without the message nothing is printed.
#[test]
fn pd_threshold_state_inlet() {
    let base =
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 threshold~ 0.5 0 0.25 0;\n\
                #X obj 0 0 print H;\n#X obj 0 0 print L;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 0 0 4 0;\n";
    let with = format!(
        "{}#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X connect 5 0 6 0;\n#X connect 6 0 1 1;\n",
        base
    );
    each(&with, 512, |got, ctx| {
        assert_eq!(got, &[(64, "L".to_string(), "bang".to_string())], "{}", ctx);
    });
    each(base, 512, |got, ctx| {
        assert!(got.is_empty(), "{}: {:?}", ctx, got)
    });
}

/// The tick's clocks run in Pd's DSP order (probe e5): sig~'s connections are walked newest first, so the
/// threshold~ U (connected last), then env~ E, then threshold~ T (connected first) print at 512.
#[test]
fn pd_env_threshold_dsp_order() {
    let pd = std::fs::read_to_string(concat!(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        "/crates/pdlang-codegen/testdata/pdenvthr/probes/e5_thr_env_order.pd"
    ))
    .unwrap();
    each(&pd, 1024, |got, ctx| {
        let at: Vec<&str> = got
            .iter()
            .filter(|p| p.0 == 512)
            .map(|p| p.1.as_str())
            .collect();
        assert_eq!(at, vec!["U", "E", "T"], "{}", ctx);
    });
    let patch = pdparse::parse_patch(&pd).unwrap();
    assert_eq!(
        super::delay::pd_dsp_order(&patch),
        Some(vec![
            NodeId::new(3),
            NodeId::new(9),
            NodeId::new(8),
            NodeId::new(6),
            NodeId::new(4)
        ])
    );
}

/// Pd's env~ window / period (`env_tilde_new`); hvcc mode keeps hvcc's.
#[test]
fn pd_env_args_rules() {
    let n = |a: &str| {
        let p = pdparse::parse_patch(&format!(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 env~ {};\n",
            a
        ))
        .unwrap();
        p.nodes[0].clone()
    };
    let pa = pdlang_control::control::pd_env_args;
    assert_eq!(pa(&n("")).unwrap(), (1024, 512));
    assert_eq!(pa(&n("0")).unwrap(), (1024, 512));
    assert_eq!(pa(&n("-5")).unwrap(), (1024, 512));
    assert_eq!(pa(&n("64 64")).unwrap(), (64, 64));
    assert_eq!(pa(&n("512 0")).unwrap(), (512, 256));
    assert_eq!(pa(&n("100.7")).unwrap(), (100, 50));
    assert_eq!(pa(&n("2000 10")).unwrap(), (2000, 63));
    assert_eq!(pa(&n("1024 2048")).unwrap(), (1024, 2048));
    assert_eq!(pdlang_control::control::env_args(&n("0")).unwrap(), (1, 1));
}

/// hvcc mode is unchanged: env~ -> sig~ (h07) keeps its refusal, threshold~ beyond print its text.
#[test]
fn hvcc_mode_keeps_refusals() {
    let h07 = format!(
        "#N canvas 0 0 100 100 10;\n{}#X obj 0 0 env~ 64 64;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
        STEP
    );
    let ctx = Context::create();
    let mut p = pdparse::parse_patch(&h07).unwrap();
    p.compat = pdparse::CompatMode::Hvcc;
    let Err(e) = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None) else {
        panic!("h07 lowers in hvcc mode")
    };
    assert!(
        e.text()
            .contains("control that reads a signal is outside the static loadbang schedule"),
        "{}",
        e
    );
    let h08 = format!(
        "#N canvas 0 0 100 100 10;\n{}#X obj 0 0 threshold~ 0.5 0 0.25 0;\n#X obj 0 0 del 0;\n\
         #X obj 0 0 print D;\n#X obj 0 0 dac~;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 3 0 7 0;\n",
        STEP
    );
    let mut p = pdparse::parse_patch(&h08).unwrap();
    p.compat = pdparse::CompatMode::Hvcc;
    let Err(e) = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None) else {
        panic!("h08 lowers in hvcc mode")
    };
    assert!(
        e.text()
            .contains(pdlang_control::control::SIGCTL_THR_OUT_REFUSAL),
        "{}",
        e
    );
}

/// Inside a `[pd]` sub-patch with control lets only (probe n1), the tick's clocks still run in Pd's DSP order:
/// the threshold~'s `phasor~ 3` is the canvas's newest source, so its threshold~ bangs before the env~ prints in
/// every tick where both fire (libpd's trace: 201.333 ms `hi` then `e`, 334.667 ms `lo` then `e`, ...).
#[test]
fn pd_env_threshold_dsp_order_in_subpatch() {
    let pd = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/pdenvthr/probes/n1_sub_env_thr.pd"
    ))
    .unwrap();
    let patch = pdparse::parse_patch(&pd).unwrap();
    let s = pdparse::SUB_BASE;
    assert_eq!(
        super::delay::pd_dsp_order(&patch),
        Some(vec![
            NodeId::new(7),
            NodeId::new(8),
            NodeId::new(s + 7),
            NodeId::new(s + 8),
            NodeId::new(s + 4),
            NodeId::new(s + 5),
            NodeId::new(s + 1),
            NodeId::new(s + 2)
        ])
    );
    each(&pd, 48128, |got, ctx| {
        let both: Vec<(u32, Vec<&str>)> = got
            .iter()
            .filter(|p| p.1 == "hi" || p.1 == "lo")
            .map(|p| {
                let at = got.iter().filter(|q| q.0 == p.0 && q.1 != "s");
                (p.0, at.map(|q| q.1.as_str()).collect())
            })
            .collect();
        assert_eq!(
            both,
            vec![
                (9664, vec!["hi", "e"]),
                (16064, vec!["lo", "e"]),
                (25664, vec!["hi", "e"]),
                (32064, vec!["lo", "e"]),
                (41664, vec!["hi", "e"]),
                (48064, vec!["lo", "e"]),
            ],
            "{}",
            ctx
        );
    });
}
