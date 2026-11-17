//! Cycle 151 (w1-taboscphase, D5 step 2b): `tabosc4~`'s phase inlet (Pd 0.56-5's `tabosc4_tilde_ft1`, `x_phase = f`)
//! in both pd modes, through the JIT of the ctx module against the scalar model `tabosc_ref_tick` with the phase set
//! at a tick start: at load, out of [0, 1), the last of several in one gap, a pdlang-mode host message mid-tick (the
//! next tick start), its queue cells; the refusals that stay; hvcc mode unchanged.
use super::tabsig::*;
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const TICKS: usize = 10;
const XCONV: f32 = 1.0 / 48000.0;

type Ev = pdlang_control::control::HostEvent;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(text: &str, mode: pdparse::CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).map(|_| ())
}

/// dac~ channel 0 of `text` in `mode` at 48 kHz, driven by `ev` (`Err(n)`: process n samples in host blocks of
/// `part`; `Ok`: `pdlang_send_message`).
fn jit(text: &str, mode: pdparse::CompatMode, ev: &[Ev], part: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let mut l = Vec::new();
    unsafe { init.call(cp, 48000.0) };
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                let s = sendf.as_ref().expect("pdlang_send_message");
                assert_eq!(
                    unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) },
                    1
                );
            }
            Err(n) => {
                let mut left = *n as usize;
                while left > 0 {
                    let c = left.min(part);
                    unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                    l.extend_from_slice(&out[..c]);
                    left -= c;
                }
            }
        }
    }
    l
}

fn run(text: &str, mode: pdparse::CompatMode) -> Vec<f32> {
    jit(text, mode, &[Err((TICKS * 64) as u32)], 64)
}

/// An `#X array t <n>` holding `vals`.
fn array(n: usize) -> String {
    let v: Vec<String> = vals(n).iter().map(|f| format!("{}", f)).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array t {n} float 3;\n#A 0 {};\n#X coords 0 1 {n} -1 1 1 1 0 0;\n\
         #X restore 0 0 graph;\n",
        v.join(" ")
    )
}

fn vals(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (i as f32 * 0.37).sin() * 0.8 + (i as f32 * 1.3).cos() * 0.15)
        .collect()
}

/// `src` (node 0) -> `msg` (node 1) -> tabosc4~ t inlet 1 (node 2), `sig~ 100` (node 4) into inlet 0, dac~ (3).
fn phase_patch(src: &str, msg: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 {src};\n#X msg 0 0 {msg};\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 sig~ 100;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 4 0 2 0;\n\
         #X connect 2 0 3 0;\n",
        array(35)
    )
}

/// `r pin` (node 0) -> tabosc4~ t inlet 1 (node 1), `sig~ 100` (node 3) into inlet 0, dac~ (2).
fn host_patch() -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 r pin;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 100;\n\
         {}#X connect 0 0 1 1;\n#X connect 3 0 1 0;\n#X connect 1 0 2 0;\n",
        array(35)
    )
}

/// The model at frequency `freq` over `TICKS` ticks: Pd's `x_phase` is set to `sets[k]` (f32 -> f64, ft1) before
/// tick k where given.
fn model(freq: f32, sets: &[(usize, f32)]) -> Vec<f32> {
    let data = vals(35);
    let mut xph = 0.0f64;
    let mut out = Vec::new();
    for k in 0..TICKS {
        if let Some((_, p)) = sets.iter().rev().find(|(t, _)| *t == k) {
            xph = *p as f64;
        }
        out.extend_from_slice(&tabosc_ref_tick(&data, XCONV, &mut xph, &[freq; 64]));
    }
    out
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// A loadbang phase (inside and outside [0, 1): Pd's tick-start formula and tick-end wrap take any value) is the phase
/// tick 0 starts from, bit for bit as the model; it moves the output (not the phase-0 model).
#[test]
fn loadbang_phase_is_the_first_ticks_phase() {
    let free = model(100.0, &[]);
    for p in [0.25f32, -0.3, 1.75, 1000.4, 0.0] {
        let text = phase_patch("loadbang", &format!("{}", p));
        let want = model(100.0, &[(0, p)]);
        for mode in MODES {
            let got = run(&text, mode);
            assert_eq!(bits(&got), bits(&want), "{mode:?} phase {p}");
            if p != 0.0 {
                assert_ne!(
                    bits(&got),
                    bits(&free),
                    "{mode:?} phase {p} moves the output"
                );
            }
        }
    }
}

/// Two phases before one tick start (a message box `0.5, 0.1`): the last one wins. A bang into the phase inlet
/// changes nothing (Pd's `inlet_wrong`: an error on the console, `x_phase` kept).
#[test]
fn last_phase_before_a_tick_wins() {
    let text = phase_patch("loadbang", "0.5 \\, 0.1");
    let want = model(100.0, &[(0, 0.1)]);
    for mode in MODES {
        assert_eq!(bits(&run(&text, mode)), bits(&want), "{mode:?}");
    }
    let text = phase_patch("loadbang", "bang");
    for mode in MODES {
        assert_eq!(
            bits(&run(&text, mode)),
            bits(&model(100.0, &[])),
            "{mode:?} bang"
        );
    }
}

/// A phase from a `metro` (its clock at a tick start in both pd modes) overrides the tick end's renormalised phase:
/// `metro 4` (192 samples: ticks 0, 3, 6, 9) sets 0.4 each time.
#[test]
fn metro_phase_overrides_the_renormalised_phase() {
    let text = phase_patch("metro 4", "0.4");
    let text = text.replace(
        "#X connect 0 0 1 0;\n",
        "#X obj 0 0 loadbang;\n#X connect 6 0 0 0;\n#X connect 0 0 1 0;\n",
    );
    let want = model(100.0, &[(0, 0.4), (3, 0.4), (6, 0.4), (9, 0.4)]);
    for mode in MODES {
        assert_eq!(bits(&run(&text, mode)), bits(&want), "{mode:?}");
    }
}

/// K4: a host message stamped at offset 10 of the second 256-sample buffer. pdlang mode delivers it at sample 266,
/// mid-tick, and the phase waits for the next tick start (320, tick 5: Pd's perform reads `x_phase` only there);
/// libpd mode delivers it at tick 256 (tick 4). With offset 0 both modes set it at tick 4. Every host block size.
#[test]
fn pdlang_mid_tick_host_phase_waits_for_the_tick_start() {
    let h = pdlang_control::control::hv_hash_str("pin");
    for (k, pd_tick) in [(10usize, 5usize), (0, 4), (63, 5), (64, 5)] {
        let ms = k as f64 * 1000.0 / 48000.0;
        let ev: Vec<Ev> = vec![
            Err(256),
            Ok((h, ms, vec![0.7])),
            Err((TICKS * 64 - 256) as u32),
        ];
        let lib_tick = if k < 64 { 4 } else { 5 };
        for part in [256usize, 64, 37, 1] {
            let got = jit(&host_patch(), pdparse::CompatMode::Pdlang, &ev, part);
            assert_eq!(
                bits(&got),
                bits(&model(100.0, &[(pd_tick, 0.7)])),
                "pdlang k {k} part {part}"
            );
            let got = jit(&host_patch(), pdparse::CompatMode::Libpd, &ev, part);
            assert_eq!(
                bits(&got),
                bits(&model(100.0, &[(lib_tick, 0.7)])),
                "libpd k {k} part {part}"
            );
        }
    }
}

/// The queue plan has one `tabosc4~` cell pair (phase, flag), both 0 at init, in both pd modes.
#[test]
fn queue_has_the_phase_cells() {
    for mode in MODES {
        let q = pdlang_control::control::ControlPlan::build(&pp(&host_patch(), mode))
            .unwrap()
            .unwrap()
            .queue
            .expect("a queue plan");
        assert_eq!(q.tabo_cells.len(), 1, "{mode:?}");
        assert_eq!(q.tabo_cells[0].0, 1, "{mode:?}");
        let c = q.tabo_cells[0].1 as usize;
        assert_eq!(&q.cells[c..c + 2], &[0.0, 0.0], "{mode:?}");
        assert!(
            q.tabp_cells.is_empty() && q.tabw_cells.is_empty(),
            "{mode:?}"
        );
    }
}

/// What stays refused, each with its own reason: a signal into inlet 1, a symbol message into it (Pd: bad arguments),
/// `set`, a float frequency over a table written first (B112 (a), cycle 152), several names, a sub-patch; hvcc mode
/// lowers a message-driven phase inlet as libs/pd/tabosc4~.pd (its phasor's phase inlet, `hvtabosc_tests`).
#[test]
fn phase_refusals_and_hvcc() {
    let arr = array(35);
    let head = "#N canvas 0 0 1 1 10;\n";
    let cases: [(String, &str); 6] = [
        (
            format!(
                "{head}#X obj 0 0 phasor~ 3;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 100;\n\
                 {arr}#X connect 0 0 1 1;\n#X connect 3 0 1 0;\n#X connect 1 0 2 0;\n"
            ),
            "a signal from node 0 reaches its phase inlet",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 foo;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
                 #X obj 0 0 sig~ 100;\n{arr}#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 4 0 2 0;\n\
                 #X connect 2 0 3 0;\n"
            ),
            pdlang_control::control::PD_TABO_MSG_REFUSAL,
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
                 #X msg 0 0 set u;\n{arr}#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 0 0 4 0;\n\
                 #X connect 4 0 2 0;\n#X connect 2 0 3 0;\n"
            ),
            "tabosc4_tilde_set",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 300;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
                 #X obj 0 0 metro 10;\n#X obj 0 0 phasor~ 5;\n#X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 35;\n\
                 #X msg 0 0 0.5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X connect 0 0 4 0;\n#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 0 0 8 0;\n\
                 #X connect 8 0 2 1;\n"
            ),
            // Cycle 152 (w1-taboscwritten): a float frequency over a written table lowers readers first now; this
            // patch is writer first in Pd's order (it was refused as "a table a `tabwrite~` writes").
            "Pd runs the writer before its reader (node 2) in the DSP chain",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
                 #X obj 0 0 sig~ 100;\n#X obj 0 0 table t 35;\n#X obj 0 0 table t 35;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 1;\n#X connect 4 0 2 0;\n#X connect 2 0 3 0;\n"
            ),
            "2 tables are named",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#N canvas 0 0 1 1 sub 0;\n#X obj 0 0 inlet;\n\
                 #X obj 0 0 tabosc4~ t;\n#X obj 0 0 outlet~;\n#X obj 0 0 sig~ 100;\n#X connect 0 0 1 1;\n\
                 #X connect 1 0 2 0;\n#X connect 3 0 1 0;\n#X restore 0 0 pd sub;\n#X obj 0 0 dac~;\n{arr}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
            ),
            "inside a sub-patch",
        ),
    ];
    for mode in MODES {
        for (text, why) in &cases {
            let e = build(text, mode).expect_err("refused");
            assert!(e.contains(why), "{mode:?} {why}: {e}");
            // Cycle 152: the writer-first refusal names the `tabwrite~` (its reader by node number).
            let who = if why.starts_with("Pd runs the writer") {
                "`tabwrite~`"
            } else {
                "`tabosc4~`"
            };
            assert!(e.contains(who), "{mode:?} {why}: {e}");
        }
    }
    // hvcc mode: hvcc's tabosc4~, the message into its phasor's phase.
    build(&phase_patch("loadbang", "0.25"), pdparse::CompatMode::Hvcc)
        .unwrap_or_else(|e| panic!("hvcc mode lowers: {e}"));
}
