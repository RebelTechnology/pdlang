//! A pd-mode `line~` in the block loop (`emit_block_loop`'s `ln_run`, `rt::PdLineRun`): the run's header takes the
//! ramp's tick start where the run starts a tick and the run's end its tick end where the run ends one, so no sample
//! of the sample loop tests its place in the tick (`now & 63`, `== 0`, `== 63`), for the run-time queue's `line~` and
//! the static schedule's. A cut tick (a patch with a block unit) keeps the per-sample tests. The renders are the
//! model's (`control::PdLine`, Pd's `d_ctl.c`), bit for bit, in both pd modes and for any host block.
use super::super::*;
use super::hdrtick_tests::sites_where;
use super::noalias_tests::m7_o2;
use inkwell::context::Context;
use pdlang_control::control::PdLine;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `[loadbang] -> [0, 1 1000( -> [line~] -> [dac~]`, an `[r pin]` into the `line~`
/// (the loop census's `plc_lineramp.pd` probe, kept outside this repository): the queue's `line~`.
const QLINE: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #X obj 20 80 loadbang;\n#X msg 20 110 0 \\, 1 1000;\n#X obj 20 140 r pin;\n#X obj 20 170 line~;\n\
    #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n#X connect 5 0 1 1;\n";

/// `[loadbang] -> [del 5] -> [1 100( -> [line~] -> [dac~]`: the static schedule's `line~`.
const SLINE: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 del 5;\n\
    #X msg 30 90 1 100;\n#X obj 30 120 line~;\n#X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
    #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

/// A sub-patch with a `block~ 128` (its unit cuts the root's tick) into the root's `dac~` (box 1), appended to a
/// probe whose boxes number fewer than 10 after [`with`].
const CUT: &str = "#N canvas 0 0 450 300 r 0;\n#X obj 10 10 osc~ 100;\n#X obj 10 40 outlet~;\n\
                   #X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X restore 300 80 pd r;\n\
                   #X connect 10 0 1 0;\n";

/// `text` with boxes up to index 9 filled by idle `[f]`s, then `tail`, so the tail's indices hold.
fn with(text: &str, tail: &str) -> String {
    let n = text
        .lines()
        .filter(|l| l.starts_with("#X obj") || l.starts_with("#X msg"))
        .count();
    let mut s = text.to_string();
    for _ in n..10 {
        s.push_str("#X obj 400 400 f;\n");
    }
    s + tail
}

/// The sample-loop sites of `ir` that test the place in the tick of the `line~` named `nm` (`<nm>_lo`, `<nm>_at0`,
/// `<nm>_at63`), each with whether it runs on every iteration.
fn tick_tests(ir: &str, nm: &str) -> Vec<(String, bool)> {
    let pats = ["lo", "at0", "at63"].map(|s| format!("%{}_{} = ", nm, s));
    sites_where(ir, |l| pats.iter().any(|p| l.contains(p.as_str()))).0
}

/// The queue's and the static schedule's `line~` in the block loop, both pd modes (thumbv7em -O2, the OWL build):
/// no sample tests its place in the tick; with a cut tick the queue's `line~` tests it on every iteration.
#[test]
fn the_block_loop_line_tests_no_place_in_the_tick_per_sample() {
    for mode in MODES {
        for (text, nm) in [(QLINE, "qpdln"), (SLINE, "pdline0")] {
            let ir = m7_o2(text, mode);
            assert!(
                ir.contains(&format!("{}_", nm)),
                "{:?} {}: not this path\n{}",
                mode,
                nm,
                ir
            );
            let inside = tick_tests(&ir, nm);
            assert!(inside.is_empty(), "{:?} {}: {:?}\n{}", mode, nm, inside, ir);
        }
        let ir = m7_o2(&with(QLINE, CUT), mode);
        let inside = tick_tests(&ir, "qpdln");
        assert!(
            inside.iter().any(|(_, every)| *every),
            "cut {:?}: {:?}\n{}",
            mode,
            inside,
            ir
        );
    }
}

/// JIT `pdlang_render` in `mode` at `sr` over `n` frames in host blocks of `bs` (block-major L, R): the left channel.
fn render_left(text: &str, mode: CompatMode, sr: f64, bs: usize, n: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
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

/// The model over `n` samples, `msgs` (tick, value, ramp ms) each taken before its tick's first sample.
fn model(sr: f64, n: usize, msgs: &[(u32, f32, f32)]) -> Vec<f32> {
    let mut l = PdLine::default();
    (0..n as u32)
        .map(|now| {
            if now & 63 == 0 {
                for &(_, v, ms) in msgs.iter().filter(|m| m.0 == now / 64) {
                    l.msg(v, Some(ms), sr);
                }
            }
            l.sample(now)
        })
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

/// The block loop's `line~` renders the model's ramp in both pd modes, on the static schedule (`SLINE`) and on the
/// queue (a `metro 7` retargeting the ramp every 7 ms, the last ramps cut short), for host blocks that end runs
/// before, at and across tick ends.
#[test]
fn the_block_loop_line_renders_the_model() {
    let metro = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro 7;\n#X obj 30 90 f;\n\
        #X obj 80 90 + 1;\n#X obj 30 120 mod 2;\n#X msg 30 150 \\$1 5;\n#X obj 30 180 line~;\n\
        #X obj 30 210 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
        #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n";
    let sr = 48000.0;
    let n = 64 * 120;
    let k = pdlang_control::control::pd_effect(pdlang_control::control::pd_time(0.0, 5.0), sr) / 64;
    let want_s = model(sr, n, &[(k, 1.0, 100.0)]);
    let mut evs = Vec::new();
    let mut s = 0.0f64;
    for j in 0.. {
        let k = pdlang_control::control::pd_effect(s, sr) / 64;
        if k as usize * 64 >= n {
            break;
        }
        evs.push((k, (j % 2) as f32, 5.0));
        s = pdlang_control::control::pd_time(s, 7.0);
    }
    let want_q = model(sr, n, &evs);
    for mode in MODES {
        for bs in [64usize, 37, 1, 480, 100] {
            let got = render_left(SLINE, mode, sr, bs, n);
            assert_bits(&got, &want_s, &format!("static {:?} bs {}", mode, bs));
            let got = render_left(metro, mode, sr, bs, n);
            assert_bits(&got, &want_q, &format!("queue {:?} bs {}", mode, bs));
        }
    }
}
