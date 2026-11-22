//! Cycle 149 (w1-tabplay, D5 step 2b): the pd-mode `tabplay~` through the JIT of the ctx module in both pd modes
//! against a scalar model of d_array.c's `tabplay_tilde_list` / `_stop` / `_perform` as libpd.a computes them
//! (harness/testdata/tabplay-cycle149/perform.dis); wrong variants (the onset rounded, the limit off by one) that must
//! differ; a table a message-driven tabwrite~ writes (readers first); the refusals; hvcc mode unchanged.
//!
//! Part 1 (up to `---- part 2`) uses only items the parent commit has, so it is the test-side diff checked to fail on
//! 69abda39 (harness/testdata/tabplay-cycle149/parent-tests.diff).
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// The table's size and the ticks each run renders.
const N: usize = 300;
const TICKS: usize = 8;
const STOPPED: i32 = 0x7fff_ffff;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Both dac~ channels of `text` in `mode` over `TICKS` ticks, one 64-sample process call each (48 kHz).
fn run(text: &str, mode: pdparse::CompatMode) -> (Vec<f32>, Vec<f32>) {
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
    for _ in 0..TICKS {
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

/// `[loadbang]` -> `[<msg>(` -> `tabplay~ t` -> both dac~ channels, over an `#X array t` of the points [`table`].
fn patch(msg: &str) -> String {
    let vals: Vec<String> = table().iter().map(|v| format!("{}", v)).collect();
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 {msg};\n#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n\
         #N canvas 0 0 1 1 (subpatch) 0;\n#X array t {N} float 0;\n#A 0 {};\n#X restore 0 0 graph;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
        vals.join(" ")
    )
}

/// Pd's 64-bit `cvttss2si` (NaN and |v| >= 2^63: INT64_MIN).
fn cvt(v: f32) -> i64 {
    if (-9223372036854775808.0..9223372036854775808.0).contains(&v) {
        v as i64
    } else {
        i64::MIN
    }
}

/// `tabplay_tilde_list` (`None`: `stop`) on Pd's `d_phase` / `x_limit`; `round` / `lim1` are the wrong variants (the
/// onset rounded to nearest, the limit one past Pd's).
fn ref_msg(ph: &mut i32, lim: &mut i32, list: Option<(f32, f32)>, round: bool, lim1: bool) {
    match list {
        None => *ph = STOPPED,
        Some((s, l)) => {
            let start = if round { cvt(s.round()) } else { cvt(s) }.max(0);
            let length = cvt(l);
            *lim = if length > 0 {
                start.wrapping_add(length) as i32 + lim1 as i32
            } else {
                STOPPED
            };
            *ph = start as i32;
        }
    }
}

/// One tick of `tabplay_tilde_perform` over `data`.
fn ref_tick(data: &[f32], ph: &mut i32, lim: i32) -> [f32; 64] {
    let mut out = [0.0f32; 64];
    let np = data.len() as i32;
    if np <= *ph {
        return out;
    }
    let end = if np > lim { lim } else { np };
    let nx = (end - *ph).min(64);
    for k in 0..nx.max(0) {
        out[k as usize] = data[(*ph + k) as usize];
    }
    if *ph + nx < end {
        *ph += nx;
    } else {
        *ph = STOPPED;
    }
    out
}

/// The model's output over `TICKS` ticks for the loadbang messages `msgs` (applied in order before tick 0).
fn model(msgs: &[Option<(f32, f32)>], round: bool, lim1: bool) -> Vec<f32> {
    let data = table();
    let (mut ph, mut lim) = (STOPPED, 0);
    for m in msgs {
        ref_msg(&mut ph, &mut lim, *m, round, lim1);
    }
    let mut out = Vec::new();
    for _ in 0..TICKS {
        out.extend_from_slice(&ref_tick(&data, &mut ph, lim));
    }
    out
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// A loadbang message box's text and the messages it sends (`None`: `stop`).
type Case = (&'static str, Vec<Option<(f32, f32)>>);

/// The JIT equals the model bit for bit for `bang`, floats (fractional, negative, past the end, >= 2^63) and lists
/// (a fractional onset and length, a length <= 0, past the table's end), and messages sent one after the other
/// (the last wins; `stop` after a play); the rounded-onset and limit + 1 variants must differ somewhere.
#[test]
fn tabplay_jit_equals_pd_model() {
    let cases: Vec<Case> = vec![
        ("bang", vec![Some((0.0, 0.0))]),
        ("37.9", vec![Some((37.9, 0.0))]),
        ("-5.5", vec![Some((-5.5, 0.0))]),
        ("250", vec![Some((250.0, 0.0))]),
        ("299", vec![Some((299.0, 0.0))]),
        ("300", vec![Some((300.0, 0.0))]),
        ("1e+20", vec![Some((1e20, 0.0))]),
        ("37.9 211.7", vec![Some((37.9, 211.7))]),
        ("100 0", vec![Some((100.0, 0.0))]),
        ("100 -3", vec![Some((100.0, -3.0))]),
        ("280 50", vec![Some((280.0, 50.0))]),
        ("10 64", vec![Some((10.0, 64.0))]),
        ("10 65", vec![Some((10.0, 65.0))]),
        ("0.6 1.6", vec![Some((0.6, 1.6))]),
        (
            "100 50 \\, 10",
            vec![Some((100.0, 50.0)), Some((10.0, 0.0))],
        ),
        ("bang \\, stop", vec![Some((0.0, 0.0)), None]),
        ("stop \\, 20 30", vec![None, Some((20.0, 30.0))]),
        ("stop", vec![None]),
    ];
    let mut wrong_seen = [false; 2];
    for mode in MODES {
        for (msg, msgs) in &cases {
            let (l, r) = run(&patch(msg), mode);
            let want = model(msgs, false, false);
            assert_eq!(bits(&l), bits(&want), "{mode:?} `{msg}` left");
            assert_eq!(bits(&r), bits(&want), "{mode:?} `{msg}` right");
            if bits(&model(msgs, true, false)) != bits(&l) {
                wrong_seen[0] = true;
            }
            if bits(&model(msgs, false, true)) != bits(&l) {
                wrong_seen[1] = true;
            }
        }
    }
    assert!(
        wrong_seen[0],
        "the rounded-onset variant is never distinguished"
    );
    assert!(
        wrong_seen[1],
        "the limit + 1 variant is never distinguished"
    );
}

/// A table a loadbang-started tabwrite~ records while a tabplay~ (created last: Pd runs it first in the tick) plays it
/// from the same tick: every point the player reads is written in that same tick, after the player ran, so it plays
/// zeros (Pd: the table as loaded) while the recorded phasor~ is audible on the right channel.
#[test]
fn tabplay_reads_before_the_tabwrite_of_its_tick() {
    let text = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 700;\n#X obj 0 0 tabwrite~ w;\n\
                #X obj 0 0 table w 300;\n#X obj 0 0 dac~;\n#X obj 0 0 tabplay~ w;\n#X connect 0 0 2 0;\n\
                #X connect 1 0 2 0;\n#X connect 1 0 4 1;\n#X connect 0 0 5 0;\n#X connect 5 0 4 0;\n";
    for mode in MODES {
        let (l, r) = run(text, mode);
        assert!(
            l.iter().all(|v| v.to_bits() == 0),
            "{mode:?}: the player plays zeros"
        );
        assert!(
            r.iter().any(|v| *v != 0.0),
            "{mode:?}: the recorded phasor~ is audible"
        );
    }
}

/// A table written in the tick before the player reads it: at load the writer gets `bang` then `start 64` (the last
/// message wins: it records points 64 .. 299 over ticks 0 - 3) and the player `bang` (plays from 0). Readers first,
/// the player's tick k (1 .. 3) plays points 64 k .. written in tick k - 1, i.e. the phasor~'s tick k - 1; tick 0 plays
/// never-written zeros, tick 4 the last 44 points, then zeros.
#[test]
fn tabplay_plays_the_previous_ticks_writes() {
    let text = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 700;\n#X obj 0 0 tabwrite~ w;\n\
                #X obj 0 0 table w 300;\n#X obj 0 0 dac~;\n#X msg 0 0 start 64;\n#X obj 0 0 tabplay~ w;\n\
                #X connect 0 0 2 0;\n#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n#X connect 1 0 2 0;\n\
                #X connect 1 0 4 1;\n#X connect 0 0 6 0;\n#X connect 6 0 4 0;\n";
    for mode in MODES {
        let (l, r) = run(text, mode);
        for k in 0..TICKS {
            let got = &l[k * 64..(k + 1) * 64];
            if (1..=3).contains(&k) {
                assert_eq!(
                    bits(got),
                    bits(&r[(k - 1) * 64..k * 64]),
                    "{mode:?} tick {k}"
                );
            } else if k == 4 {
                let n = 300 - 256;
                assert_eq!(bits(&got[..n]), bits(&r[192..192 + n]), "{mode:?} tick 4");
                assert!(
                    got[n..].iter().all(|v| v.to_bits() == 0),
                    "{mode:?} tick 4 end"
                );
            } else {
                assert!(got.iter().all(|v| v.to_bits() == 0), "{mode:?} tick {k}");
            }
        }
    }
}

// ---- part 2: the refusals and hvcc mode (items this change adds).

fn lower_err(text: &str, mode: pdparse::CompatMode) -> String {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, mode);
    let plan = pdlang_control::control::ControlPlan::build(&patch);
    if let Err(e) = plan {
        return e;
    }
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).err();
    r.unwrap_or_default()
}

fn arr(name: &str) -> String {
    format!("#N canvas 0 0 1 1 (subpatch) 0;\n#X array {name} 10 float 0;\n#X restore 0 0 graph;\n")
}

/// Each unmodelled shape is refused with its named reason in both pd modes.
#[test]
fn tabplay_refusals_are_named() {
    let head = "#N canvas 0 0 1 1 10;\n";
    let cases: Vec<(String, &str)> = vec![
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n#X obj 0 0 print d;\n{}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 2 3 0;\n",
                arr("a")
            ),
            // Cycle 150 (w1-tabplaydone): the right outlet is lowered; an outlet past it stays refused.
            "out of its range (Pd's tabplay~ has two outlets)",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 set a;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                arr("a")
            ),
            pdlang_control::control::PD_TABPLAY_SET_REFUSAL,
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 start 5;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                arr("a")
            ),
            pdlang_control::control::PD_TABPLAY_MSG_REFUSAL,
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X obj 0 0 tabplay~;\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ),
            "it names no table",
        ),
        (
            format!(
                "{head}#X obj 0 0 osc~ 3;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                arr("a")
            ),
            "has no signal inlet",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X obj 0 0 tabplay~ a b;\n#X obj 0 0 dac~;\n{}{}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                arr("a"),
                arr("b")
            ),
            "a multichannel tabplay~",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n#X obj 0 0 table a 10;\n\
                 #X obj 0 0 table a 20;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ),
            "2 tables are named `a`",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X obj 0 0 metro 30;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n\
                 #X obj 0 0 table a 300;\n#X obj 0 0 metro 30;\n#X obj 0 0 tabwrite~ a;\n#X obj 0 0 phasor~ 5;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 5 0;\n\
                 #X connect 5 0 6 0;\n#X connect 7 0 6 0;\n"
            ),
            "Pd runs the writer before its reader",
        ),
    ];
    for mode in MODES {
        for (text, want) in &cases {
            let e = lower_err(text, mode);
            assert!(e.contains(want), "{mode:?}: want `{want}` in `{e}`");
        }
    }
}

/// The reworded TABSIG_REFUSAL names every pd-mode table reader and no longer says read-only only.
#[test]
fn tabsig_refusal_names_every_reader() {
    for r in ["`tabread~`", "`tabread4~`", "`tabosc4~`", "`tabplay~`"] {
        assert!(super::tabsig::TABSIG_REFUSAL.contains(r), "{r}");
    }
    assert!(!super::tabsig::TABSIG_REFUSAL.contains("only over a read-only table"));
}

/// hvcc mode lowers Pd's `tabplay~` (a vanilla row of `docs/DESIGN-compat.md`): one no message drives lowers, and a
/// signal into its inlet is refused with Pd's reason, as in the pd modes.
#[test]
fn tabplay_hvcc_mode_follows_pd() {
    let undriven = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}\
         #X connect 1 0 2 0;\n",
        arr("a")
    );
    let e = lower_err(&undriven, pdparse::CompatMode::Hvcc);
    assert!(e.is_empty(), "{e}");
    let signal = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        arr("a")
    );
    let e = lower_err(&signal, pdparse::CompatMode::Hvcc);
    assert!(e.contains("has no signal inlet"), "{e}");
}

/// The queue gives a message-driven tabplay~ three cells (onset, length, command), zero at init, in every compat
/// mode, and none to an unconnected one.
#[test]
fn tabplay_queue_cells() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 r go;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        arr("a")
    );
    let p = pp(&text, pdparse::CompatMode::Libpd);
    let q = pdlang_control::control::build_queue(&p).expect("queue");
    assert_eq!(q.tabp_cells.len(), 1);
    assert_eq!(q.tabp_cells[0].0, 1);
    // hvcc mode lowers Pd's class too: its queue holds the same cells.
    let ph = pp(&text, pdparse::CompatMode::Hvcc);
    assert!(pdlang_control::control::q_tabplay_target(
        &ph,
        &ph.nodes[1]
    ));
    let q = pdlang_control::control::build_queue(&ph).expect("hvcc queue");
    assert_eq!(q.tabp_cells.len(), 1);
    assert_eq!(q.tabp_cells[0].0, 1);
    // Nothing drives an unconnected one.
    let un = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabplay~ a;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n",
        arr("a")
    );
    for mode in [
        pdparse::CompatMode::Libpd,
        pdparse::CompatMode::Pdlang,
        pdparse::CompatMode::Hvcc,
    ] {
        let p = pp(&un, mode);
        assert!(!pdlang_control::control::q_tabplay_target(&p, &p.nodes[0]));
    }
}
