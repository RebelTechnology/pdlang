//! Cycle 107 (w1-linel, B105 step 3 part 3; docs/DESIGN-pd-ticks.md "Step 3 as built"): `line~` rule L
//! under `-fcompat=libpd`. The Rust model `control::PdLine` against the C copies of Pd's `d_ctl.c`
//! (`35ea9b65:harness/evidence/pdline-cycle107/pdline_model.c`, and cycle 103's `line_model.c` for one ramp from 0),
//! bit for bit; then the emitted kernel against the model on the static schedule and the run-time queue.

use super::*;
use inkwell::context::Context;
use pdlang_control::control::{pd_bigorsmall, pd_line_nticks, PdLine};
use pdlang_front::pdparse::CompatMode;

/// One scripted message at a tick start (the events of `gen_dumps.sh`).
#[derive(Clone, Copy)]
enum Ev {
    Ramp(u32, f32, f32),
    Jump(u32, f32),
    Stop(u32),
}

/// The model driven by `evs` (each applied before its tick's first sample, in order).
fn model(sr: f64, n: usize, init: f32, evs: &[Ev]) -> Vec<f32> {
    let mut l = PdLine {
        value: init,
        target: init,
        ..PdLine::default()
    };
    (0..n as u32)
        .map(|now| {
            if now & 63 == 0 {
                for e in evs {
                    match *e {
                        Ev::Ramp(k, v, ms) if k == now / 64 => l.msg(v, Some(ms), sr),
                        Ev::Jump(k, v) if k == now / 64 => l.msg(v, None, sr),
                        Ev::Stop(k) if k == now / 64 => l.stop(),
                        _ => {}
                    }
                }
            }
            l.sample(now)
        })
        .collect()
}

fn dump(b: &[u8]) -> Vec<f32> {
    b.chunks(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{}: length", what);
    if let Some(i) = (0..got.len()).find(|&i| got[i].to_bits() != want[i].to_bits()) {
        panic!(
            "{}: first difference at sample {}: got {:e}, want {:e}",
            what, i, got[i], want[i]
        );
    }
}

macro_rules! d {
    ($f:literal) => {
        dump(include_bytes!(concat!(
            "../../../../crates/pdlang-codegen/testdata/pdline-cycle107/dumps/",
            $f,
            ".f32"
        )))
    };
}

#[test]
fn nticks_is_pd_f32_product() {
    // d_ctl.c:101-102 with x_dspticktomsec = sr / 64000 in f32.
    assert_eq!(pd_line_nticks(100.0, 48000.0), 75);
    assert_eq!(pd_line_nticks(100.0, 44100.0), 68);
    assert_eq!(pd_line_nticks(10.0, 48000.0), 7);
    assert_eq!(pd_line_nticks(10.5, 48000.0), 7);
    assert_eq!(pd_line_nticks(1.0, 32000.0), 1);
    assert_eq!(pd_line_nticks(0.001, 48000.0), 1);
    assert_eq!(pd_line_nticks(2000.0, 44100.0), 1378);
    assert_eq!(pd_line_nticks(2000.0, 48000.0), 1500);
}

#[test]
fn bigorsmall_matches_m_pd_h() {
    assert!(pd_bigorsmall(0.0));
    assert!(pd_bigorsmall(1e-30));
    assert!(pd_bigorsmall(-1e-25));
    assert!(pd_bigorsmall(1e30));
    assert!(!pd_bigorsmall(1.0));
    assert!(!pd_bigorsmall(-0.5));
    assert!(!pd_bigorsmall(1e-10));
}

#[test]
fn model_matches_cycle103_line_model() {
    let r = |ms: f32, sr: f64, n: usize| model(sr, n, 0.0, &[Ev::Ramp(0, 1.0, ms)]);
    assert_bits(&r(100.0, 48000.0, 6400), &d!("c103_r100_48"), "100 ms @48k");
    assert_bits(
        &r(100.0, 44100.0, 6400),
        &d!("c103_r100_44"),
        "100 ms @44.1k",
    );
    assert_bits(
        &r(10.5, 48000.0, 1024),
        &d!("c103_r10_5_48"),
        "10.5 ms @48k",
    );
}

#[test]
fn model_matches_pd_copy() {
    use Ev::*;
    // (name, sr, samples, initial value, script, the C model's dump)
    type Case = (&'static str, f64, usize, f32, Vec<Ev>, Vec<f32>);
    let cases: Vec<Case> = vec![
        (
            "r100_48",
            48000.0,
            6400,
            0.0,
            vec![Ramp(0, 1.0, 100.0)],
            d!("r100_48"),
        ),
        (
            "r100_44",
            44100.0,
            6400,
            0.0,
            vec![Ramp(0, 1.0, 100.0)],
            d!("r100_44"),
        ),
        (
            "r10_5_48",
            48000.0,
            1024,
            0.0,
            vec![Ramp(0, 1.0, 10.5)],
            d!("r10_5_48"),
        ),
        (
            "two_ramps",
            48000.0,
            2048,
            0.0,
            vec![Ramp(2, 1.0, 100.0), Ramp(2, 0.5, 20.0)],
            d!("two_ramps"),
        ),
        (
            "jump",
            48000.0,
            2048,
            0.0,
            vec![Ramp(0, 1.0, 50.0), Jump(10, 0.25), Ramp(12, -1.0, 3.0)],
            d!("jump"),
        ),
        (
            "stop",
            48000.0,
            4096,
            0.0,
            vec![
                Ramp(0, 1.0, 50.0),
                Stop(20),
                Ramp(30, -1.0, 5.0),
                Ramp(40, 2.0, 0.0),
            ],
            d!("stop"),
        ),
        (
            "denormal",
            48000.0,
            1024,
            1e-30,
            vec![Ramp(3, 1.0, 10.0)],
            d!("denormal"),
        ),
        (
            "to_tiny",
            48000.0,
            1024,
            0.0,
            vec![Ramp(0, 1.0, 1.0), Ramp(4, 1e-25, 2.0)],
            d!("to_tiny"),
        ),
        (
            "r1_32",
            32000.0,
            512,
            0.0,
            vec![Ramp(1, 1.0, 1.0)],
            d!("r1_32"),
        ),
        (
            "retarget7",
            44100.0,
            4096,
            0.0,
            vec![
                Ramp(0, 1.0, 7.0),
                Ramp(2, 0.0, 7.0),
                Ramp(5, 1.0, 7.0),
                Ramp(7, 0.3, 7.0),
                Stop(9),
            ],
            d!("retarget7"),
        ),
    ];
    for (name, sr, n, init, evs, want) in cases {
        assert_bits(&model(sr, n, init, &evs), &want, name);
    }
}

/// JIT `pdlang_render` in `compat` mode at `sr`: `nblk` host blocks of `bs` frames (block-major L, R),
/// returned as the left channel.
fn jit_left(text: &str, compat: CompatMode, sr: f64, bs: usize, n: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let nblk = n.div_ceil(bs);
    let mut out = vec![f32::NAN; 2 * bs * nblk];
    unsafe { f.call(out.as_mut_ptr(), sr, bs as i32, nblk as i32) };
    let mut l: Vec<f32> = out.chunks(2 * bs).flat_map(|b| b[..bs].to_vec()).collect();
    l.truncate(n);
    l
}

#[allow(clippy::let_and_return)]
fn ir(text: &str, compat: CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    let s = m.print_to_string().to_string();
    s
}

/// `loadbang [-> del D] -> [msg( -> line~ -> dac~` (t07 / t08 / t09 / t16 / t18's shape).
fn static_line(del: Option<f32>, msg: &str) -> String {
    let mut s = String::from("#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n");
    let mut i = 1;
    if let Some(d) = del {
        s.push_str(&format!("#X obj 30 60 del {};\n", d));
        s.push_str("#X connect 0 0 1 0;\n");
        i = 2;
    }
    s.push_str(&format!(
        "#X msg 30 90 {};\n#X obj 30 120 line~;\n#X obj 30 150 dac~;\n",
        msg
    ));
    s.push_str(&format!("#X connect {} 0 {} 0;\n", i - 1, i));
    s.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    s.push_str(&format!(
        "#X connect {} 0 {} 0;\n#X connect {} 0 {} 1;\n",
        i + 1,
        i + 2,
        i + 1,
        i + 2
    ));
    s
}

/// The model's output for one message at Pd time `s` (rule T: its tick).
fn model_at(sr: f64, n: usize, s: f64, v: f32, ms: Option<f32>) -> Vec<f32> {
    let k = pdlang_control::control::pd_effect(s, sr) / 64;
    model(
        sr,
        n,
        0.0,
        &[match ms {
            Some(ms) => Ev::Ramp(k, v, ms),
            None => Ev::Jump(k, v),
        }],
    )
}

#[test]
fn pd_mode_static_line_matches_model() {
    // (del ms, value, ramp ms, sr, host block)
    type Case = (Option<f32>, f32, Option<f32>, f64, usize);
    let cases: &[Case] = &[
        (Some(10.0), 1.0, Some(100.0), 48000.0, 480), // t07
        (Some(10.0), 1.0, Some(100.0), 48000.0, 37),  // t07 @37
        (Some(10.0), 1.0, Some(100.0), 44100.0, 480), // t08
        (None, 1.0, Some(10.0), 48000.0, 480),        // t09
        (Some(10.0), 1.0, Some(10.5), 48000.0, 480),  // t16
        (Some(10.0), 1.0, None, 48000.0, 480),        // t18
        (Some(0.3), -2.5, Some(1.0), 32000.0, 64),    // 1 ms @32k
    ];
    for &(del, v, ms, sr, bs) in cases {
        let msg = match ms {
            Some(ms) => format!("{} {}", v, ms),
            None => format!("{}", v),
        };
        let text = static_line(del, &msg);
        let n = 64 * 120;
        let got = jit_left(&text, CompatMode::Libpd, sr, bs, n);
        let s = del.map_or(0.0, |d| pdlang_control::control::pd_time(0.0, d));
        let want = model_at(sr, n, s, v, ms);
        assert_bits(
            &got,
            &want,
            &format!("{:?} [{}( @{} bs {}", del, msg, sr, bs),
        );
    }
}

/// Several messages in one tick: the last ramp wins from the same block-border value; a stop mid-ramp
/// holds the block-border value; a jump; all on the static schedule.
#[test]
fn pd_mode_static_line_sequences_match_model() {
    // loadbang -> [1 100( ; del 5 -> [0.5 20( and [0.25 3( (same tick at 48k: 240 and 240 -> tick 3);
    // del 30 -> stop; del 40 -> [-1( jump.
    let text = "#N canvas 0 0 600 400 12;\n\
        #X obj 30 30 loadbang;\n\
        #X msg 30 60 1 100;\n\
        #X obj 30 90 del 5;\n\
        #X msg 30 120 0.5 20;\n\
        #X msg 130 120 0.25 3;\n\
        #X obj 30 150 del 30;\n\
        #X msg 30 180 stop;\n\
        #X obj 230 150 del 40;\n\
        #X msg 230 180 -1;\n\
        #X obj 30 210 line~;\n\
        #X obj 30 240 dac~;\n\
        #X obj 330 60 t b b b b;\n\
        #X connect 0 0 11 0;\n\
        #X connect 11 3 1 0;\n\
        #X connect 11 2 2 0;\n\
        #X connect 11 1 5 0;\n\
        #X connect 11 0 7 0;\n\
        #X connect 1 0 9 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 4 0;\n\
        #X connect 3 0 9 0;\n\
        #X connect 4 0 9 0;\n\
        #X connect 5 0 6 0;\n\
        #X connect 6 0 9 0;\n\
        #X connect 7 0 8 0;\n\
        #X connect 8 0 9 0;\n\
        #X connect 9 0 10 0;\n\
        #X connect 9 0 10 1;\n";
    for &sr in &[48000.0, 44100.0] {
        let n = 64 * 60;
        let got = jit_left(text, CompatMode::Libpd, sr, 64, n);
        let tk = |ms: f32| {
            pdlang_control::control::pd_effect(pdlang_control::control::pd_time(0.0, ms), sr) / 64
        };
        // del 5's two messages: fan-out order of [del 5]'s outlet is the connect order reversed in
        // Pd? Both orders end at the LAST message sent; read which one from hvcc's own plan is not
        // needed: check both orders and require one of them to match.
        let a = model(
            sr,
            n,
            0.0,
            &[
                Ev::Ramp(0, 1.0, 100.0),
                Ev::Ramp(tk(5.0), 0.5, 20.0),
                Ev::Ramp(tk(5.0), 0.25, 3.0),
                Ev::Stop(tk(30.0)),
                Ev::Jump(tk(40.0), -1.0),
            ],
        );
        let b = model(
            sr,
            n,
            0.0,
            &[
                Ev::Ramp(0, 1.0, 100.0),
                Ev::Ramp(tk(5.0), 0.25, 3.0),
                Ev::Ramp(tk(5.0), 0.5, 20.0),
                Ev::Stop(tk(30.0)),
                Ev::Jump(tk(40.0), -1.0),
            ],
        );
        let ok = |w: &[f32]| (0..n).all(|i| got[i].to_bits() == w[i].to_bits());
        assert!(
            ok(&a) || ok(&b),
            "sequence @{}: matches neither fan-out order",
            sr
        );
        assert!(
            a != b,
            "the two orders must differ for the test to mean anything"
        );
    }
}

#[test]
fn hvcc_mode_line_ir_has_no_pd_cells() {
    let text = static_line(Some(10.0), "1 100");
    let h = ir(&text, CompatMode::Hvcc);
    assert!(!h.contains("pdline") && !h.contains("_pdrt") && !h.contains("pddtm"));
    let p = ir(&text, CompatMode::Libpd);
    assert!(p.contains("pdline0_") && p.contains("line0_pdrt") && p.contains("pddtm"));
}

/// The run-time queue: `metro 7 -> [f]x[+ 1] -> [mod 2] -> [$1 5( -> line~` retargets the ramp every
/// 7 ms (rule X: metro re-arms from its exact Pd time), plus a `stop` and a jump through `[sel]`.
#[test]
fn pd_mode_queue_line_matches_model() {
    let text = "#N canvas 0 0 600 400 12;\n\
        #X obj 30 30 loadbang;\n\
        #X obj 30 60 metro 7;\n\
        #X obj 30 90 f;\n\
        #X obj 80 90 + 1;\n\
        #X obj 30 120 mod 2;\n\
        #X msg 30 150 \\$1 5;\n\
        #X obj 30 180 line~;\n\
        #X obj 30 210 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 3 0 2 1;\n\
        #X connect 2 0 4 0;\n\
        #X connect 4 0 5 0;\n\
        #X connect 5 0 6 0;\n\
        #X connect 6 0 7 0;\n\
        #X connect 6 0 7 1;\n";
    let i = ir(text, CompatMode::Libpd);
    assert!(
        i.contains("pdlang_q_run") && i.contains("qpdln"),
        "not the pd queue path"
    );
    for &(sr, bs) in &[(48000.0, 64usize), (44100.0, 37), (32000.0, 480)] {
        let n = 64 * 200;
        let got = jit_left(text, CompatMode::Libpd, sr, bs, n);
        let mut evs = Vec::new();
        let mut s = 0.0f64;
        for j in 0.. {
            let k = pdlang_control::control::pd_effect(s, sr) / 64;
            if k as usize * 64 >= n {
                break;
            }
            evs.push(Ev::Ramp(k, (j % 2) as f32, 5.0));
            s = pdlang_control::control::pd_time(s, 7.0);
        }
        let want = model(sr, n, 0.0, &evs);
        assert_bits(&got, &want, &format!("queue metro 7 @{} bs {}", sr, bs));
    }
}

/// The queue's jump and stop: `metro 11 -> [f]x[+ 1] -> [sel 1 2] ->` `[1 30(`, `[stop(`, others
/// `[-0.5(` (a jump).
#[test]
fn pd_mode_queue_line_stop_and_jump_match_model() {
    let text = "#N canvas 0 0 600 400 12;\n\
        #X obj 30 30 loadbang;\n\
        #X obj 30 60 metro 11;\n\
        #X obj 30 90 f;\n\
        #X obj 80 90 + 1;\n\
        #X obj 30 120 sel 1 2;\n\
        #X msg 30 150 1 30;\n\
        #X msg 90 150 stop;\n\
        #X msg 150 150 -0.5;\n\
        #X obj 30 180 line~;\n\
        #X obj 30 210 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 3 0 2 1;\n\
        #X connect 2 0 4 0;\n\
        #X connect 4 0 5 0;\n\
        #X connect 4 1 6 0;\n\
        #X connect 4 2 7 0;\n\
        #X connect 5 0 8 0;\n\
        #X connect 6 0 8 0;\n\
        #X connect 7 0 8 0;\n\
        #X connect 8 0 9 0;\n\
        #X connect 8 0 9 1;\n";
    for &sr in &[48000.0, 44100.0] {
        let n = 64 * 120;
        let got = jit_left(text, CompatMode::Libpd, sr, 64, n);
        let mut evs = Vec::new();
        let mut s = 0.0f64;
        for j in 0..6 {
            let k = pdlang_control::control::pd_effect(s, sr) / 64;
            evs.push(match j {
                1 => Ev::Ramp(k, 1.0, 30.0),
                2 => Ev::Stop(k),
                _ => Ev::Jump(k, -0.5),
            });
            s = pdlang_control::control::pd_time(s, 11.0);
        }
        let want = model(sr, n, 0.0, &evs);
        assert_bits(&got, &want, &format!("queue stop/jump @{}", sr));
    }
}
