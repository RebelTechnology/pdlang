//! Cycle 147 (w2-tabwrite, D5 step 2b): the pd-mode `tabwrite~` through the JIT of the ctx module in both pd modes
//! against the scalar model `tabw_ref_tick` (d_array.c's perform, a block at a time) with the readers run before the
//! writer in each tick; wrong variants (no per-tick staging, the onset off by one) that must differ; the queue's
//! commands; the refusals; hvcc mode unchanged.
use super::tabsig::*;
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// The table's size and the ticks each run renders.
const N: usize = 200;
const TICKS: usize = 6;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Both dac~ channels of `text` in `mode` over `TICKS` ticks, one 64-sample process call each (48 kHz).
fn run(text: &str, mode: pdparse::CompatMode) -> (Vec<f32>, Vec<f32>) {
    run_calls(text, mode, &[64; TICKS])
}

/// Both dac~ channels of `text` in `mode`, one process call per entry of `calls` (its length in samples, 48 kHz).
fn run_calls(text: &str, mode: pdparse::CompatMode, calls: &[usize]) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, mode);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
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
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for &n in calls {
        let mut out = vec![0f32; 2 * n];
        unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
        l.extend_from_slice(&out[..n]);
        r.extend_from_slice(&out[n..]);
    }
    (l, r)
}

/// `[loadbang]` -> `[<msg>(` -> `tabwrite~ t` recording `phasor~ 700`, which also goes to dac~ right (the recorded
/// input); `tabread~ t` at the constant index `[sig~ <idx>]` to dac~ left. The reader's source is created last, so
/// Pd runs the reader before the writer.
fn patch(msg: &str, idx: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 {msg};\n#X obj 0 0 phasor~ 700;\n\
         #X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t {N};\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 sig~ {idx};\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 6 1;\n#X connect 7 0 5 0;\n#X connect 5 0 6 0;\n"
    )
}

/// The model: the reader's output at each sample for a writer started at `onset` (`start` semantics), the table read
/// at `idx` before the tick's write; `stage` false is the wrong variant that writes at once (readers see the current
/// tick's earlier samples), `shift` moves the onset.
fn model(input: &[f32], onset: i64, idx: usize, stage: bool, shift: i64) -> Vec<f32> {
    let mut t = vec![0f32; N];
    let mut ph = Some(onset + shift);
    let mut out = Vec::new();
    for k in 0..TICKS {
        let blk: [f32; 64] = input[k * 64..(k + 1) * 64].try_into().unwrap();
        if stage {
            for _ in 0..64 {
                out.push(t[idx]);
            }
            tabw_ref_tick(&mut t, &mut ph, &blk);
        } else {
            for b in blk {
                if let Some(p) = ph {
                    if p < N as i64 {
                        t[p as usize] = b;
                        ph = if p + 1 >= N as i64 { None } else { Some(p + 1) };
                    }
                }
                out.push(t[idx]);
            }
        }
    }
    out
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// The JIT equals the model bit for bit at indices across the tick edges and the table's end, for `bang`, `start`
/// with a fractional onset, a negative onset (0) and an onset past the end (no write); the wrong variants differ.
#[test]
fn tabwrite_jit_equals_pd_model() {
    let cases: [(&str, i64); 4] = [
        ("bang", 0),
        ("start 37.9", 37),
        ("start -5", 0),
        ("start 250", 250),
    ];
    let idxs = [0usize, 5, 36, 37, 63, 64, 70, 101, 127, 128, 199];
    let mut wrong_seen = [false; 2];
    for mode in MODES {
        for (msg, onset) in cases {
            for idx in idxs {
                let (l, r) = run(&patch(msg, idx), mode);
                let want = model(&r, onset, idx, true, 0);
                assert_eq!(bits(&l), bits(&want), "{mode:?} `{msg}` idx {idx}");
                if bits(&model(&r, onset, idx, false, 0)) != bits(&l) {
                    wrong_seen[0] = true;
                }
                if bits(&model(&r, onset, idx, true, 1)) != bits(&l) {
                    wrong_seen[1] = true;
                }
            }
        }
    }
    assert!(
        wrong_seen[0],
        "the unstaged (writer-first) variant is never distinguished"
    );
    assert!(
        wrong_seen[1],
        "the onset + 1 variant is never distinguished"
    );
}

/// Process calls that start and end inside a tick give the 64-sample calls' output bit for bit: the block loop's
/// runs then end mid-tick, and a tick's staged writes commit only after the run that ends it.
#[test]
fn tabwrite_uneven_calls_equal_tick_calls() {
    let calls = [37usize, 91, 64, 5, 100, 1, 86];
    assert_eq!(calls.iter().sum::<usize>(), 64 * TICKS);
    for mode in MODES {
        for (msg, onset, idx) in [
            ("bang", 0i64, 36usize),
            ("start 37.9", 37, 70),
            ("start 3", 3, 127),
        ] {
            let text = patch(msg, idx);
            let (l, r) = run(&text, mode);
            let (lu, ru) = run_calls(&text, mode, &calls);
            assert_eq!(bits(&lu), bits(&l), "{mode:?} `{msg}` idx {idx}");
            assert_eq!(bits(&ru), bits(&r), "{mode:?} `{msg}` input");
            let want = model(&r, onset, idx, true, 0);
            assert_eq!(bits(&l), bits(&want), "{mode:?} `{msg}` model");
        }
    }
}

/// The model's own edges: a recording stops at the table's end (MAX_PHASE), a phase at or past the end writes
/// nothing, `PD_BIGORSMALL` values are written as 0.
#[test]
fn pd_model_hand_values() {
    let mut t = vec![9f32; 70];
    let mut ph = Some(10);
    let mut blk = [1f32; 64];
    blk[0] = f32::from_bits(1); // a denormal
    blk[1] = 1e30; // exponent outside (-64, 64)
    blk[2] = f32::NAN;
    tabw_ref_tick(&mut t, &mut ph, &blk);
    assert_eq!(ph, None);
    assert_eq!(&t[..10], &[9f32; 10]);
    assert_eq!(&t[10..13], &[0f32, 0.0, 0.0]);
    assert!(t[13..].iter().all(|v| *v == 1.0));
    let mut ph = Some(70);
    let before = t.clone();
    tabw_ref_tick(&mut t, &mut ph, &blk);
    assert_eq!(ph, None);
    assert_eq!(t, before);
}

/// The queue's two cells per writer and its refusals of the messages it does not lower.
#[test]
fn queue_commands_and_refusals() {
    let p = pp(&patch("bang", 3), pdparse::CompatMode::Libpd);
    let cp = pdlang_control::control::ControlPlan::build(&p)
        .unwrap()
        .expect("a plan");
    let q = cp.queue.expect("the run-time queue");
    assert_eq!(q.tabw_cells.len(), 1);
    assert_eq!(q.tabw_cells[0].0, 3);
    for (msg, want) in [
        ("set u", "a `set` message into `tabwrite~`"),
        ("0.5", "a float into `tabwrite~`'s signal inlet"),
        (
            "foo",
            "`tabwrite~` takes `bang`, `start [ONSET]` and `stop`",
        ),
    ] {
        let p = pp(&patch(msg, 3), pdparse::CompatMode::Pdlang);
        let e = pdlang_control::control::ControlPlan::build(&p).unwrap_err();
        assert!(e.contains(want), "{msg}: {e}");
    }
}

/// Cycle 165 (w1-hvtabwrite): hvcc mode lowers this patch now (hvcc's libs/pd/tabwrite~.pd; `hvtabwrite_cycle165_tests`),
/// with hvcc's head, not Pd's: it no longer gives the signal-table refusal.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let ctx = Context::create();
    let p = pp(&patch("bang", 3), pdparse::CompatMode::Hvcc);
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).map(|_| ());
    if let Err(e) = r {
        panic!("hvcc mode refused the tabwrite~: {e}");
    }
}
