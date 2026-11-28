//! Cycle 165 (w1-hvtabwrite, D7 step 3): hvcc-mode `tabwrite~` (libs/pd/tabwrite~.pd: its control part on the
//! run-time queue, `__tabwrite_stoppable~f` in the signal loop) through the JIT of the ctx module, against the scalar
//! models `hv_tabw_ref` / `hv_tabw_len`: the head rules (a bang, a float onset, `start N`, a negative onset, `stop`, the
//! end-of-table stop sample hvcc's float maths gives); a reader before the writer in hvcc's order; each new hvcc-mode
//! refusal by its text.
use super::tabsig::*;
use crate::lower::*;

fn pp(text: &str) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = pdparse::CompatMode::Hvcc;
    p
}

fn refusal(text: &str) -> String {
    let ctx = Context::create();
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text), None).map(|_| ());
    match r {
        Ok(_) => panic!("hvcc mode lowered: {text}"),
        Err(e) => e,
    }
}

/// dac~ left of `text` in hvcc mode over `n` samples (48 kHz, one call).
fn run(text: &str, n: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text), None).expect("lowers");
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
    let mut out = vec![0f32; 2 * n];
    unsafe { init.call(cp, 48000.0) };
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out[..n].to_vec()
}

/// A counter `c = 1, 2, 3, ...` (`sig~ 1` -> `rpole~` with coefficient `sig~ 1`) recorded by `tabwrite~ t` into `table t SIZE`, read back by
/// `tabread~ t` at index `c - 1` (sample `i` reads point `i`, after this sample's write: hvcc runs the writer, a kept
/// leaf, before the reader, which only the replaced dac~ reaches). `ctl` are the control objects and their
/// connections (`W` = the writer's node number, 4).
fn patch(size: usize, ctl: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 rpole~ 1;\n#X obj 0 0 -~ 1;\n#X obj 0 0 tabread~ t;\n\
         #X obj 0 0 tabwrite~ t;\n#X obj 0 0 dac~;\n",
    );
    for c in ctl {
        if let Some(m) = c.strip_prefix("msg ") {
            s.push_str(&format!("#X msg 0 0 {m};\n"));
        } else {
            s.push_str(&format!("#X obj 0 0 {c};\n"));
        }
    }
    s.push_str(&format!("#X obj 0 0 table t {size};\n"));
    for (a, b, c, d) in [
        (0, 0, 1, 0),
        (0, 0, 1, 1),
        (1, 0, 2, 0),
        (1, 0, 4, 0),
        (2, 0, 3, 0),
        (3, 0, 5, 0),
    ]
    .iter()
    .chain(conns.iter())
    {
        s.push_str(&format!("#X connect {a} {b} {c} {d};\n"));
    }
    s
}

const W: usize = 4;
const C0: usize = 6;

/// The model of [`patch`]'s output: the onset value at sample 0 (`None`: a stop; hvcc's float rule), the stop the
/// `__delay` schedules `hv_tabw_len` samples later, and an extra stop at `stop_at`.
fn model(size: usize, onset: Option<f32>, stop_at: Option<usize>, n: usize) -> Vec<f32> {
    let mut t = vec![0f32; size];
    let mut head = None;
    let d = onset.map(|f| hv_tabw_len(size as f32, f, 48000.0) as usize);
    let mut out = Vec::new();
    for i in 0..n {
        let cmd = if i == 0 {
            Some(onset)
        } else if Some(i) == d || Some(i) == stop_at {
            Some(None)
        } else {
            None
        };
        hv_tabw_ref(&mut t, &mut head, cmd, (i + 1) as f32);
        out.push(t[i.min(size - 1)]);
    }
    out
}

/// A loadbang bang: the head starts at 0 at sample 0 and writes `hv_tabw_len(16, 0)` = 16 points.
#[test]
fn hv_tabw_bang_starts_at_zero() {
    let got = run(&patch(16, &["loadbang"], &[(C0, 0, W, 0)]), 40);
    assert_eq!(hv_tabw_len(16.0, 0.0, 48000.0), 16);
    assert_eq!(got, model(16, Some(0.0), None, 40));
    assert_eq!(got[15], 16.0);
}

/// A float into the writer is hvcc's default case (`[0(`): the head restarts at 0, whatever the float.
#[test]
fn hv_tabw_float_onset_is_zero() {
    let got = run(
        &patch(
            16,
            &["loadbang", "msg 7"],
            &[(C0, 0, C0 + 1, 0), (C0 + 1, 0, W, 0)],
        ),
        40,
    );
    assert_eq!(got, model(16, Some(0.0), None, 40));
}

/// `start 3`: the head starts at point 3, the delay stops it after `(16 - 3) / 48` ms.
#[test]
fn hv_tabw_start_onset() {
    let got = run(
        &patch(
            16,
            &["loadbang", "msg start 3"],
            &[(C0, 0, C0 + 1, 0), (C0 + 1, 0, W, 0)],
        ),
        40,
    );
    assert_eq!(got, model(16, Some(3.0), None, 40));
    assert_eq!(got[3], 1.0);
    assert_eq!(got[0], 0.0);
}

/// A negative onset stops the head: nothing is written.
#[test]
fn hv_tabw_negative_onset_stops() {
    let got = run(
        &patch(
            16,
            &["loadbang", "msg start -2"],
            &[(C0, 0, C0 + 1, 0), (C0 + 1, 0, W, 0)],
        ),
        40,
    );
    assert_eq!(got, vec![0.0; 40]);
}

/// `stop` after `del 0.1` (4.8 samples, 4 in hvcc's `hv_millisecondsToSamples`): points 0..3 are written.
#[test]
fn hv_tabw_stop() {
    let got = run(
        &patch(
            16,
            &["loadbang", "del 0.1", "msg stop"],
            &[
                (C0, 0, W, 0),
                (C0, 0, C0 + 1, 0),
                (C0 + 1, 0, C0 + 2, 0),
                (C0 + 2, 0, W, 0),
            ],
        ),
        40,
    );
    assert_eq!(got, model(16, Some(0.0), Some(4), 40));
    assert_eq!(&got[..6], &[1.0, 2.0, 3.0, 4.0, 0.0, 0.0]);
}

/// Two commands in one sample (one message box, delivered at sample 0): the last sets the head, as the queue decodes
/// each command when it stores it (`hv_tabw_decode`): `stop` then `start 3` starts at 3, `start 3` then `stop`
/// writes nothing, `start 5` then `start 2` starts at 2.
#[test]
fn hv_tabw_last_command_of_a_sample_wins() {
    for (m, onset) in [
        ("stop \\, start 3", Some(3.0)),
        ("start 3 \\, stop", None),
        ("start 5 \\, start 2", Some(2.0)),
    ] {
        let got = run(
            &patch(
                16,
                &["loadbang", &format!("msg {m}")],
                &[(C0, 0, C0 + 1, 0), (C0 + 1, 0, W, 0)],
            ),
            40,
        );
        assert_eq!(got, model(16, onset, None, 40), "`{m}`");
    }
}

/// The end-of-table stop sample: at 48 kHz, `(20 / 48) * 48` in hvcc's float maths truncates to 19 samples, so the
/// last point of a 20-point table is never written (a writer that stopped at the table's end would write it).
#[test]
fn hv_tabw_end_stop_sample() {
    assert_eq!(hv_tabw_len(20.0, 0.0, 48000.0), 19);
    let got = run(&patch(20, &["loadbang"], &[(C0, 0, W, 0)]), 30);
    assert_eq!(got, model(20, Some(0.0), None, 30));
    assert_eq!(got[18], 19.0);
    assert_eq!(got[19], 0.0);
}

/// A reader BEFORE the writer in hvcc's order (its output is the writer's input): it reads the previous samples'
/// writes, `t[i]` before this sample's write.
#[test]
fn hv_tabw_reader_before_writer() {
    // sig~ 1 -> rpole~ 1 -> -~ 1 = i -> tabread~ t -> +~ 1 (reads t[i] + 1) -> tabwrite~ t and the dac~ left
    let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 rpole~ 1;\n#X obj 0 0 -~ 1;\n\
              #X obj 0 0 tabread~ t;\n#X obj 0 0 +~ 1;\n#X obj 0 0 tabwrite~ t;\n#X obj 0 0 dac~;\n\
              #X obj 0 0 loadbang;\n#X obj 0 0 table t 8;\n\
              #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
              #X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 7 0 5 0;\n";
    let got = run(pd, 12);
    // point i holds 0 when read at sample i (written at sample i, after the read): out = 1 while the head writes
    // in step; past the end the clamp reads t[7] = 1 (written at sample 7), so out = 2.
    let mut want = vec![1.0f32; 8];
    want.extend([2.0f32; 4]);
    assert_eq!(got, want);
}

/// Each hvcc-mode refusal by its text.
#[test]
fn hv_tabw_refusals_name_their_cause() {
    let base = patch(16, &["loadbang"], &[(C0, 0, W, 0)]);
    let cases: Vec<(String, &str)> = vec![
        (
            patch(
                16,
                &["loadbang", "msg set u"],
                &[(C0, 0, C0 + 1, 0), (C0 + 1, 0, W, 0)],
            ),
            pdlang_control::control::HV_TABW_SET_REFUSAL,
        ),
        (
            patch(
                16,
                &["loadbang", "msg start foo"],
                &[(C0, 0, C0 + 1, 0), (C0 + 1, 0, W, 0)],
            ),
            pdlang_control::control::HV_TABW_START_REFUSAL,
        ),
        (
            base.replace(
                "#X obj 0 0 table t 16;",
                "#X obj 0 0 table t 16;\n#X obj 0 0 tabwrite~ t;\n#X connect 1 0 8 0;",
            ),
            "has a second writer",
        ),
        (
            base.replace("tabwrite~ t;", "tabwrite~ t u;"),
            "more than one argument",
        ),
        (
            base.replace("table t 16", "table u 16"),
            "no `#X array` or `table` named `t`",
        ),
        (
            base.replace(
                "#X obj 0 0 table t 16;",
                "#X obj 0 0 table t 16;\n#X obj 0 0 tabread t;",
            ),
            "also read by a control `tabread`",
        ),
        (
            base.replace("#X obj 0 0 table t 16;", "#X obj 0 0 table t 16 @hv_table;"),
            "is an `@hv_table`",
        ),
    ];
    for (pd, want) in cases {
        let e = refusal(&pd);
        assert!(e.contains(want), "{want}: {e}");
    }
    // readers on both sides of the writer: one feeds it (before), one only the dac~ (after)
    let mixed = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 50;\n#X obj 0 0 *~ 8;\n#X obj 0 0 tabread~ t;\n\
                 #X obj 0 0 tabwrite~ t;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
                 #X obj 0 0 table t 8;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X connect 1 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 3 0;\n";
    let e = refusal(mixed);
    assert!(e.contains(HV_TABW_REFUSAL), "{e}");
    assert!(e.contains("one order per table is lowered"), "{e}");
}
