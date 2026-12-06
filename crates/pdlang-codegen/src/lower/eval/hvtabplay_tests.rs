//! hvcc mode's `tabplay~` (Pd's class, a vanilla row of docs/DESIGN-compat.md) over a table control `tabwrite` boxes
//! write: it plays the hvcc run-time queue's cells of the table (`QueuePlan::mtabs`, `tabsig::mtab_buf`), so a write
//! delivered before a tick is played from that tick on, as in libpd mode, through the JIT of the ctx module.
use crate::lower::*;

/// The ticks each run renders (64 samples each, 48 kHz).
const TICKS: usize = 8;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The left dac~ channel of `text` in `mode` over `TICKS` ticks, one 64-sample process call each.
fn run(text: &str, mode: pdparse::CompatMode) -> Vec<f32> {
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
    let mut l = Vec::new();
    for _ in 0..TICKS {
        let mut out = vec![0f32; 2 * 64];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
    }
    l
}

/// The table's load points: 1 .. 8.
const TAB: [f32; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];

fn arr() -> String {
    let v: Vec<String> = TAB.iter().map(|x| format!("{x}")).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array t 8 float 1;\n#A 0 {};\n#X restore 0 0 graph;\n",
        v.join(" ")
    )
}

/// The left channel a play of the table started at each sample of `starts` gives, point 0 replaced by `p0[k]` for the
/// k-th play: the 8 points from the start, then zeros.
fn model(starts: &[usize], p0: &[f32]) -> Vec<f32> {
    let mut out = vec![0f32; TICKS * 64];
    for (k, &s) in starts.iter().enumerate() {
        for (i, v) in TAB.iter().enumerate() {
            out[s + i] = if i == 0 { p0[k] } else { *v };
        }
    }
    out
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            g.to_bits(),
            w.to_bits(),
            "{what} sample {i}: got {g} want {w}"
        );
    }
}

/// A `[metro 4]` (192 samples, three ticks) `[t b b]` writes `0.25 c` (a counter `c`) at point 0, then restarts
/// `[tabplay~ t]`: each play from a tick boundary reads the point its own tick's write stored, never the load value
/// 1. The same in libpd mode (Pd's array).
#[test]
fn hv_tabplay_plays_the_cells_a_control_tabwrite_writes() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 4;\n#X obj 0 0 t b b;\n#X obj 0 0 f;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 * 0.25;\n#X obj 0 0 tabwrite t;\n#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
         #X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n",
        arr()
    );
    let want = model(&[0, 192, 384], &[0.0, 0.25, 0.5]);
    assert_bits(&run(&text, pdparse::CompatMode::Hvcc), &want, "hvcc");
    assert_bits(&run(&text, pdparse::CompatMode::Libpd), &want, "libpd");
}

/// Only `loadbang` writes and plays: `[t b b]` writes 0.7 at point 0 at load, then bangs `[tabplay~ t]`, which plays
/// 0.7 from the first sample (rows tests/cases/hvtabo.mk `hvtabo_playlb`, `hvtabo_playdel` vs libpd).
#[test]
fn hv_tabplay_plays_a_loadbang_tabwrite() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 0.7;\n#X obj 0 0 tabwrite t;\n\
         #X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n",
        arr()
    );
    let want = model(&[0], &[0.7]);
    assert_bits(&run(&text, pdparse::CompatMode::Hvcc), &want, "hvcc");
    assert_bits(&run(&text, pdparse::CompatMode::Libpd), &want, "libpd");
}
