//! Cycle 150 (w1-tabplaydone, D5 step 2b): the pd-mode `tabplay~` right (done) outlet through the JIT of the ctx
//! module in both pd modes against a scalar model of d_array.c's `tabplay_tilde_perform` / `_tick` as libpd.a
//! computes them (35ea9b65:harness/evidence/tabplaydone-cycle150/RESULTS.md section 1): the tick in which a play reaches its
//! end sets the clock, whose bang leaves the right outlet at the next tick start. Each patch counts the bangs
//! (`f` / `+ 1` -> `sig~` -> the right dac~ channel). Wrong variants the tests must catch: the bang in the same tick,
//! and a bang after `stop`. Also: the delread~ order model with a table reader as a source (judge 148's j148a /
//! j148b), the outlet >= 2 refusal and hvcc mode's refusal unchanged.
//!
//! Every test here fails on the parent 71c54785: a connected right outlet was refused there, and the j148 patches
//! were refused by the delread~ order model (harness/testdata/tabplaydone-cycle150/parent-tests.txt).
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// The table's size: a play from 0 ends mid-tick (300 = 4 * 64 + 44).
const N: usize = 300;
const STOPPED: i32 = 0x7fff_ffff;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Both dac~ channels of `text` in `mode` over `ticks` ticks, one 64-sample process call each (48 kHz).
fn run(text: &str, mode: pdparse::CompatMode, ticks: usize) -> (Vec<f32>, Vec<f32>) {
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
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for _ in 0..ticks {
        let mut out = vec![0f32; 2 * 64];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

/// The table's points: 1 .. N (exact in f32, each distinct).
fn table() -> Vec<f32> {
    (1..=N).map(|i| i as f32).collect()
}

fn arr() -> String {
    let vals: Vec<String> = table().iter().map(|v| format!("{}", v)).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array t {N} float 0;\n#A 0 {};\n#X restore 0 0 graph;\n",
        vals.join(" ")
    )
}

/// The shapes the tests drive.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// `[loadbang]` -> `[<msg>(` -> `tabplay~ t`.
    Once,
    /// Once, and the done outlet back into the player's own inlet.
    Loop,
    /// `[loadbang]` -> `[bang(` and `[delay 2]` -> `[stop(` into the player (`stop` at tick 1's start).
    Stop,
    /// A message box no one sends into the player (queue-driven, never started).
    Unstarted,
    /// No connection into the player at all (not on the queue: it never plays).
    NoInput,
}

/// The player into the left dac~ channel; its done bangs counted (`f` / `+ 1` -> `sig~`) into the right one.
/// `NoInput`: the done outlet into a `print` (the static schedule, which has no counter loop), the right channel 0.
fn patch(shape: Shape, msg: &str) -> String {
    let head = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n";
    if shape == Shape::NoInput {
        return format!(
            "{head}#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 print d;\n{}#X connect 1 0 2 0;\n\
             #X connect 1 1 3 0;\n",
            arr()
        );
    }
    let common = format!(
        "#X msg 0 0 {msg};\n#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
         #X obj 0 0 sig~;\n"
    );
    let mut s = format!("{head}{common}");
    if shape == Shape::Stop {
        s += "#X obj 0 0 delay 2;\n#X msg 0 0 stop;\n";
    }
    s += &arr();
    let mut c = vec![
        (2, 0, 3, 0),
        (2, 1, 4, 0),
        (4, 0, 5, 0),
        (5, 0, 4, 1),
        (5, 0, 6, 0),
        (6, 0, 3, 1),
    ];
    match shape {
        Shape::Once | Shape::Loop | Shape::Stop => c.extend([(0, 0, 1, 0), (1, 0, 2, 0)]),
        Shape::Unstarted => c.push((1, 0, 2, 0)),
        Shape::NoInput => {}
    }
    if shape == Shape::Loop {
        c.push((2, 1, 2, 0));
    }
    if shape == Shape::Stop {
        c.extend([(0, 0, 7, 0), (7, 0, 8, 0), (8, 0, 2, 0)]);
    }
    for (a, b, d, e) in c {
        s += &format!("#X connect {a} {b} {d} {e};\n");
    }
    s
}

/// Which wrong variant the model computes.
#[derive(Clone, Copy, PartialEq)]
enum Variant {
    Pd,
    /// The bang counted in the tick that ends the play (no clock delay).
    SameTick,
    /// `stop` mid-play sends a bang too.
    StopBangs,
}

/// The model: `msgs` per tick start (`Some(list)` the list method, `None` stop; `loop_`: each bang restarts the play
/// with the empty list). Left: Pd's samples; right: the bang count each tick sees (`sig~` reads it from the tick's
/// first sample on).
fn model(
    msgs: &[(usize, Option<(i32, i32)>)],
    loop_: bool,
    ticks: usize,
    v: Variant,
) -> (Vec<f32>, Vec<f32>) {
    let data = table();
    let np = data.len() as i32;
    let (mut ph, mut lim) = (STOPPED, 0i32);
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let mut count = 0.0f32;
    let mut clock = false;
    for t in 0..ticks {
        // the tick start: the clock set in the last tick runs, then this tick's messages
        if clock {
            clock = false;
            count += 1.0;
            if loop_ {
                ph = 0;
                lim = STOPPED;
            }
        }
        for (mt, m) in msgs {
            if *mt != t {
                continue;
            }
            match m {
                None => {
                    if v == Variant::StopBangs && ph < np {
                        clock = true;
                    }
                    ph = STOPPED;
                }
                Some((s, len)) => {
                    let s = (*s).max(0);
                    lim = if *len > 0 { s + *len } else { STOPPED };
                    ph = s;
                }
            }
        }
        if v == Variant::StopBangs && clock {
            clock = false;
            count += 1.0;
        }
        let mut out = [0.0f32; 64];
        if np > ph {
            let end = lim.min(np);
            let nx = (end - ph).min(64);
            for k in 0..nx.max(0) {
                out[k as usize] = data[(ph + k) as usize];
            }
            if ph + nx < end {
                ph += nx;
            } else {
                ph = STOPPED;
                if v == Variant::SameTick {
                    count += 1.0;
                    if loop_ {
                        ph = 0;
                        lim = STOPPED;
                    }
                } else {
                    clock = true;
                }
            }
        }
        l.extend_from_slice(&out);
        r.extend(std::iter::repeat_n(count, 64));
    }
    (l, r)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// (shape, message, the model's messages, ticks).
type Case = (Shape, &'static str, Vec<(usize, Option<(i32, i32)>)>, usize);

/// The JIT equals the model bit for bit on both channels: a play ending mid-tick (`bang`: 300 points) and one ending
/// on a tick's last sample (`0 256`), a list ending mid-tick (`44 200`), no bang after `stop`, for an onset at or past
/// the end (`300`, `400`), for an unstarted or unconnected player, and a done -> same-player loop; the same-tick and
/// stop-bangs variants must differ somewhere.
#[test]
fn tabplay_done_jit_equals_pd_model() {
    let cases: Vec<Case> = vec![
        (Shape::Once, "bang", vec![(0, Some((0, 0)))], 10),
        (Shape::Once, "0 256", vec![(0, Some((0, 256)))], 8),
        (Shape::Once, "44 200", vec![(0, Some((44, 200)))], 8),
        (Shape::Once, "300", vec![(0, Some((300, 0)))], 8),
        (Shape::Once, "400", vec![(0, Some((400, 0)))], 8),
        (Shape::Stop, "bang", vec![(0, Some((0, 0))), (1, None)], 10),
        (Shape::Unstarted, "bang", vec![], 8),
        (Shape::NoInput, "bang", vec![], 8),
        (Shape::Loop, "bang", vec![(0, Some((0, 0)))], 24),
        (Shape::Loop, "0 128", vec![(0, Some((0, 128)))], 24),
    ];
    let mut caught = [false; 2];
    for mode in MODES {
        for (shape, msg, msgs, ticks) in &cases {
            let text = patch(*shape, msg);
            let (l, r) = run(&text, mode, *ticks);
            let lp = *shape == Shape::Loop;
            let (ml, mr) = model(msgs, lp, *ticks, Variant::Pd);
            assert_eq!(bits(&l), bits(&ml), "{:?} {:?} left", mode, msg);
            assert_eq!(
                bits(&r),
                bits(&mr),
                "{:?} {:?} right (bang count)",
                mode,
                msg
            );
            for (i, v) in [Variant::SameTick, Variant::StopBangs].iter().enumerate() {
                let (wl, wr) = model(msgs, lp, *ticks, *v);
                if bits(&wl) != bits(&l) || bits(&wr) != bits(&r) {
                    caught[i] = true;
                }
            }
        }
    }
    assert!(caught[0], "the same-tick variant is never caught");
    assert!(caught[1], "the stop-bangs variant is never caught");
}

/// The counts the model gives the main shapes, written out (the model itself checked): a play from 0 over 300 points
/// bangs at tick 5 (it ends in tick 4); `0 256` ends on tick 3's last sample and bangs at tick 4; `stop` at tick 1
/// never bangs; the loop over 300 points bangs at ticks 5, 10, 15 and 20.
#[test]
fn tabplay_done_model_ticks() {
    let first = |r: &[f32]| (0..r.len() / 64).find(|t| r[t * 64] > 0.0);
    let (_, r) = model(&[(0, Some((0, 0)))], false, 10, Variant::Pd);
    assert_eq!(first(&r), Some(5));
    let (_, r) = model(&[(0, Some((0, 256)))], false, 8, Variant::Pd);
    assert_eq!(first(&r), Some(4));
    let (_, r) = model(&[(0, Some((0, 0))), (1, None)], false, 10, Variant::Pd);
    assert_eq!(first(&r), None);
    let (_, r) = model(&[(0, Some((0, 0)))], true, 24, Variant::Pd);
    let steps: Vec<usize> = (1..24).filter(|t| r[t * 64] != r[(t - 1) * 64]).collect();
    assert_eq!(steps, vec![5, 10, 15, 20]);
    let (_, r) = model(&[(0, Some((0, 0)))], false, 10, Variant::SameTick);
    assert_eq!(first(&r), Some(4));
}

/// Judge 148's j148a / j148b (a `tabosc4~` at a float frequency into a `delwrite~`, the `delread~` created after /
/// before it) lower in both pd modes; the reader created after the writer in Pd's sort reads the writer's tick (the
/// minimum delay 0), the one created before reads a tick later (64 samples): here the first non-zero sample.
#[test]
fn delread_order_takes_table_readers() {
    let probe = |first: bool| {
        let r = "#X obj 200 130 delread~ d 0;\n";
        let body = "#X obj 20 20 loadbang;\n#X msg 20 50 733.7;\n#X obj 20 90 tabosc4~ a;\n\
                    #X obj 20 130 delwrite~ d 100;\n";
        let arr = "#N canvas 0 50 450 250 (subpatch) 0;\n#X array a 19 float 3;\n\
                   #A 0 0.1 0.9 -0.3 0.7 -0.8 0.2 0.6 -0.5 0.4 -0.9 0.3 0.8 -0.2 0.5 -0.7 0.1 0.9 -0.3 0.7;\n\
                   #X restore 20 400 graph;\n";
        if first {
            format!(
                "#N canvas 0 0 1 1 10;\n{r}{body}#X obj 200 170 dac~;\n{arr}#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 0 0 5 1;\n"
            )
        } else {
            format!(
                "#N canvas 0 0 1 1 10;\n{body}{r}#X obj 200 170 dac~;\n{arr}#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n"
            )
        }
    };
    for mode in MODES {
        // j148a: delread~ created last, so Pd sorts it first (a source): it reads one tick late.
        let (l, _) = run(&probe(false), mode, 4);
        let nz = l.iter().position(|v| *v != 0.0);
        assert_eq!(nz, Some(64), "{:?} j148a", mode);
        // j148b: delread~ created first, so the writer's chain (newer) runs first: no extra delay.
        let (l, _) = run(&probe(true), mode, 4);
        let nz = l.iter().position(|v| *v != 0.0);
        assert_eq!(nz, Some(0), "{:?} j148b", mode);
    }
}

/// A connection from an outlet past the right one is refused in both pd modes; hvcc mode keeps its refusal text.
#[test]
fn tabplay_done_refusals() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 print d;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 2 3 0;\n",
        arr()
    );
    for mode in MODES {
        let ctx = Context::create();
        let e = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(&text, mode), None)
            .expect_err("refused");
        assert!(
            e.contains("out of its range (Pd's tabplay~ has two outlets)"),
            "{:?}: {}",
            mode,
            e
        );
    }
    let ctx = Context::create();
    let e = build_ctx_module_from_graph_seeded(
        &ctx,
        "t",
        &pp(&patch(Shape::NoInput, "bang"), pdparse::CompatMode::Hvcc),
        None,
    )
    .expect_err("hvcc refuses");
    // hvcc mode reads the done edge as a signal-to-control dispatch (B97): cycle 233 sharpened the generic
    // "control that reads a signal" text to a `tabplay~`-specific one naming B97 (control/plan.rs
    // `HV_TABPLAY_DONE_REFUSAL`); the vanilla inventory's hvcc column is synced to it.
    assert!(
        e.contains("signal edge from `tabplay~` (node 1) outlet 1 into the control object `print` (node 3)"),
        "hvcc: {}",
        e
    );
    assert!(e.contains("B97"), "hvcc names B97: {}", e);
}
