//! The block-unit seam (`lower/unit.rs`) with the identity unit `block_unit_copy~`: the cut renders what the uncut
//! patch renders, a patch without a unit lowers to the IR it always did, and a signal loop is refused by name.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

pub(super) const SR: f64 = 48000.0;
const UNIT: &str = "block_unit_copy~";

/// `text` parsed by the flat parser, in `mode`.
fn flat(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

/// `text` parsed by pdtree's parser, which takes sub-patches (`#N canvas` ... `#X restore`), in `mode`. A `block~` in
/// the root canvas lowers otherwise through it (a root `block~ 32` is refused as a canvas below one tick, not as a
/// reblock), so the patches written for the flat helpers keep them.
pub(super) fn parsed(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn ctx_module<'c>(ctx: &'c Context, patch: &Patch) -> Result<Module<'c>, Diag> {
    build_ctx_module_from_graph_opts(ctx, "t", patch, None, DEFAULT_MAX_SR)
}

pub(super) fn module<'c>(
    ctx: &'c Context,
    text: &str,
    mode: CompatMode,
) -> Result<Module<'c>, Diag> {
    ctx_module(ctx, &flat(text, mode))
}

/// `module` of a patch text holding sub-patches (`parsed`).
pub(super) fn tree_module<'c>(
    ctx: &'c Context,
    text: &str,
    mode: CompatMode,
) -> Result<Module<'c>, Diag> {
    ctx_module(ctx, &parsed(text, mode))
}

/// The module text without its global definitions (the constant tables), as the committed goldens are.
fn strip(s: &str) -> String {
    let mut v: Vec<&str> = s.lines().filter(|l| !l.starts_with('@')).collect();
    v.push("");
    v.join("\n")
}

/// The ctx module's text of `text` in `mode`.
pub(super) fn ir_text(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = module(&ctx, text, mode).expect("builds");
    strip(&m.print_to_string().to_string())
}

/// The render ABI module's text of `text` in `mode`.
fn render_text(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_module_from_graph_opts(&ctx, "t", &flat(text, mode), None, DEFAULT_MAX_SR)
        .expect("builds");
    strip(&m.print_to_string().to_string())
}

/// JIT the ctx module and call `pdlang_process` once per entry of `parts`; returns each call's `(left, right)`.
pub(super) fn render(text: &str, mode: CompatMode, parts: &[usize]) -> Vec<(Vec<f32>, Vec<f32>)> {
    render_patch(&flat(text, mode), parts)
}

/// `render` of a patch text holding sub-patches (`parsed`).
pub(super) fn render_tree(
    text: &str,
    mode: CompatMode,
    parts: &[usize],
) -> Vec<(Vec<f32>, Vec<f32>)> {
    render_patch(&parsed(text, mode), parts)
}

/// `render_tree` of `n` frames in one call: `(left, right)`.
pub(super) fn render_tree_frames(text: &str, mode: CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
    render_tree(text, mode, &[n]).remove(0)
}

fn render_patch(patch: &Patch, parts: &[usize]) -> Vec<(Vec<f32>, Vec<f32>)> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = ctx_module(&ctx, patch).expect("builds");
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
    // Garbage in the ctx: `pdlang_init` must zero every unit buffer and tap.
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    parts
        .iter()
        .map(|&n| {
            let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * n];
            unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
            (out[..n].to_vec(), out[n..].to_vec())
        })
        .collect()
}

pub(super) fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

pub(super) const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
pub(super) const HEAD: &str = "#N canvas 0 0 450 300 12;\n";

/// `osc~ 440 -> [unit]* -> dac~ inlet 0`, with `fan` also `osc~ -> dac~ inlet 1`.
fn osc_chain(units: usize, fan: bool) -> String {
    let mut s = format!("{}#X obj 10 10 osc~ 440;\n", HEAD);
    for _ in 0..units {
        s.push_str(&format!("#X obj 10 50 {};\n", UNIT));
    }
    s.push_str("#X obj 10 90 dac~;\n");
    let dac = units + 1;
    for i in 0..units {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    s.push_str(&format!("#X connect {} 0 {} 0;\n", units, dac));
    if fan {
        s.push_str(&format!("#X connect 0 0 {} 1;\n", dac));
    }
    s
}

/// The same patch without its units: the reference.
fn osc_ref(fan: bool) -> String {
    let mut s = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n",
        HEAD
    );
    if fan {
        s.push_str("#X connect 0 0 1 1;\n");
    }
    s
}

fn assert_same(unit: &str, plain: &str, mode: CompatMode, n: usize) {
    let u = render(unit, mode, &[n]);
    let p = render(plain, mode, &[n]);
    assert_eq!(bits(&u[0].0), bits(&p[0].0), "{:?} n {}: left", mode, n);
    assert_eq!(bits(&u[0].1), bits(&p[0].1), "{:?} n {}: right", mode, n);
}

#[test]
fn identity_unit_renders_the_osc() {
    for mode in MODES {
        for n in [64, 512] {
            assert_same(&osc_chain(1, false), &osc_ref(false), mode, n);
            // the oscillator is not silent: the comparison means something
            assert!(render(&osc_chain(1, false), mode, &[n])[0]
                .0
                .iter()
                .any(|x| *x != 0.0));
        }
    }
}

#[test]
fn the_cut_names_its_slots() {
    // One level-0 unit, a fan-out: its input and output vectors, one tap (the osc~'s value), a tick loop and its
    // staging.
    for mode in MODES {
        let t = ir_text(&osc_chain(1, true), mode);
        for want in [
            "unit0_in0",
            "unit0_out0",
            "tap0",
            "unit.t.body",
            "unit_stage_l",
            "unit_stage_r",
            "unit_stage_n",
        ] {
            assert!(t.contains(want), "{:?}: no {}", mode, want);
        }
        assert!(!t.contains("tap1"), "{:?}: one tap", mode);
        // no fan-out, no tap
        assert!(
            !ir_text(&osc_chain(1, false), mode).contains("tap0"),
            "{:?}",
            mode
        );
        // a patch without a unit has no tick loop
        assert!(
            !ir_text(&osc_ref(true), mode).contains("unit.t.body"),
            "{:?}",
            mode
        );
    }
}

#[test]
fn fan_out_advances_the_osc_once_per_sample() {
    for mode in MODES {
        for n in [64, 512] {
            // the tap: L through the unit, R straight from the osc~ (one phase advance per sample)
            assert_same(&osc_chain(1, true), &osc_ref(true), mode, n);
        }
    }
}

#[test]
fn two_units_in_series_are_two_levels() {
    for mode in MODES {
        for n in [64, 512] {
            assert_same(&osc_chain(2, false), &osc_ref(false), mode, n);
            assert_same(&osc_chain(2, true), &osc_ref(true), mode, n);
        }
    }
}

#[test]
fn state_carries_across_calls() {
    // Two 64-sample calls continue the oscillator, as one 128-sample call does.
    for mode in MODES {
        let two = render(&osc_chain(1, true), mode, &[64, 64]);
        let one = render(&osc_ref(true), mode, &[128]);
        let l: Vec<f32> = two.iter().flat_map(|c| c.0.clone()).collect();
        assert_eq!(bits(&l), bits(&one[0].0), "{:?}", mode);
    }
}

/// The unit inside a feedback through `delwrite~` / `delread~` (128 samples), or the same patch without it.
fn delay_loop(unit: bool) -> String {
    let w = if unit { 3 } else { 2 };
    let mut s = format!("{}#X obj 10 10 osc~ 440;\n#X obj 10 50 +~;\n", HEAD);
    if unit {
        s.push_str(&format!("#X obj 10 70 {};\n", UNIT));
    }
    s.push_str(
        "#X obj 10 90 delwrite~ d 100;\n#X obj 80 90 delread~ d 2.6666667;\n#X obj 80 130 *~ 0.5;\n#X obj 10 170 dac~;\n",
    );
    // nodes: 0 osc, 1 +~, [2 unit,] w delwrite~, w+1 delread~, w+2 *~, w+3 dac~
    s.push_str("#X connect 0 0 1 0;\n");
    if unit {
        s.push_str("#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n");
    } else {
        s.push_str("#X connect 1 0 2 0;\n");
    }
    s.push_str(&format!(
        "#X connect {} 0 {} 0;\n#X connect {} 0 1 1;\n#X connect 1 0 {} 0;\n",
        w + 1,
        w + 2,
        w + 2,
        w + 3
    ));
    s
}

#[test]
fn unit_inside_a_delay_feedback_renders_the_same() {
    for mode in MODES {
        for n in [64, 512, 1024] {
            assert_same(&delay_loop(true), &delay_loop(false), mode, n);
        }
        let out = render(&delay_loop(true), mode, &[1024]);
        assert!(
            out[0].0[300..].iter().any(|x| *x != 0.0),
            "the loop is audible"
        );
    }
}

/// `osc~ -> +~ -> *~ 0.5 -> +~ right inlet` (a true signal loop), the unit in it or not.
fn true_cycle(unit: bool) -> String {
    let mut s = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 50 +~;\n#X obj 10 90 *~ 0.5;\n#X obj 10 130 dac~;\n",
        HEAD
    );
    if unit {
        s.push_str(&format!("#X obj 10 110 {};\n", UNIT));
        s.push_str(
            "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 0 1 1;\n#X connect 2 0 3 0;\n",
        );
    } else {
        s.push_str(
            "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 1 1;\n#X connect 2 0 3 0;\n",
        );
    }
    s
}

#[test]
fn a_signal_loop_is_refused_by_name() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let e = module(&ctx, &true_cycle(false), mode).expect_err("refused");
        assert!(
            e.text()
                .contains("is in a signal loop: Pd does not schedule it (DSP loop)")
                && (e.text().starts_with("+~ (node 1)") || e.text().starts_with("*~ (node 2)")),
            "{:?}: {}",
            mode,
            e
        );
        let e = ir_refusal_render(&true_cycle(false), mode);
        assert!(e.contains("(DSP loop)"), "render ABI, {:?}: {}", mode, e);
    }
    for mode in MODES {
        let ctx = Context::create();
        let e = module(&ctx, &true_cycle(true), mode).expect_err("refused");
        assert_eq!(
            e.text(),
            format!(
                "{} (node 4) is in a signal loop: Pd does not schedule it (DSP loop)",
                UNIT
            ),
            "{:?}",
            mode
        );
    }
}

fn ir_refusal_render(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    build_module_from_graph_opts(&ctx, "t", &flat(text, mode), None, DEFAULT_MAX_SR)
        .expect_err("refused")
        .into_text()
}

#[test]
fn feedback_through_a_delay_or_a_send_is_no_loop() {
    // delwrite~ / delread~ and s~ / r~ have no signal edge between their halves: accepted in every mode.
    let sr = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 50 s~ a;\n#X obj 10 90 r~ a;\n#X obj 10 130 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        HEAD
    );
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        module(&ctx, &sr, mode).expect("s~ / r~ builds");
    }
    for mode in MODES {
        let ctx = Context::create();
        module(&ctx, &delay_loop(false), mode).expect("delay feedback builds");
    }
}

/// `loadbang -> del 10 -> [1 5( -> line~ -> [unit] -> dac~ L`, `line~ -> dac~ R`.
fn line_patch(unit: bool) -> String {
    let mut s = format!(
        "{}#X obj 30 30 loadbang;\n#X obj 30 60 del 10;\n#X msg 30 90 1 5;\n#X obj 30 120 line~;\n",
        HEAD
    );
    if unit {
        s.push_str(&format!("#X obj 30 140 {};\n", UNIT));
    }
    s.push_str(
        "#X obj 30 160 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    if unit {
        s.push_str("#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 3 0 5 1;\n");
    } else {
        s.push_str("#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n");
    }
    s
}

#[test]
fn a_message_at_a_tick_start_is_seen_by_both_segments() {
    for mode in MODES {
        for n in [64, 1536] {
            assert_same(&line_patch(true), &line_patch(false), mode, n);
        }
        // the ramp is there: 10 ms = tick 7, then 5 ms up to 1
        let out = render(&line_patch(true), mode, &[1536]);
        assert!(out[0].0.iter().any(|x| *x > 0.5), "{:?}", mode);
        assert_eq!(
            bits(&out[0].0),
            bits(&out[0].1),
            "{:?}: both segments see the tick's value",
            mode
        );
    }
}

#[test]
fn a_call_that_is_not_a_whole_tick_renders_the_whole_ticks_samples() {
    // Calls of 100 and 28 frames are two ticks: the same samples as two calls of 64 (`hostblock_tests.rs` covers the
    // call patterns).
    for mode in MODES {
        let odd = render(&osc_chain(1, true), mode, &[100, 28]);
        let whole = render(&osc_chain(1, true), mode, &[64, 64]);
        let cat = |v: &[(Vec<f32>, Vec<f32>)]| -> Vec<u32> {
            v.iter().flat_map(|(l, _)| bits(l)).collect()
        };
        assert_eq!(cat(&odd), cat(&whole), "{:?}", mode);
        assert!(whole[1].0.iter().any(|x| *x != 0.0), "{:?}: audible", mode);
    }
}

#[test]
fn a_unit_is_refused_in_hvcc_mode_and_the_render_abi() {
    let ctx = Context::create();
    let e = module(&ctx, &osc_chain(1, false), CompatMode::Hvcc).expect_err("refused");
    assert!(e.text().contains(UNIT), "{}", e);
    let e = ir_refusal_render(&osc_chain(1, false), CompatMode::Libpd);
    assert!(
        e.contains("render ABI") && e.contains("block unit"),
        "{}",
        e
    );
}

/// The patches whose IR the cut must not move, as `(name, text)`.
fn unit_free_patches() -> Vec<(&'static str, String)> {
    vec![
        (
            "osc_mul_dac",
            format!(
                "{}#X obj 10 10 osc~ 440;\n#X obj 10 50 *~ 0.5;\n#X obj 10 90 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
                HEAD
            ),
        ),
        ("delay", delay_loop(false)),
        (
            "send_recv",
            format!(
                "{}#X obj 10 10 osc~ 440;\n#X obj 10 50 s~ a;\n#X obj 10 90 r~ a;\n#X obj 10 130 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
                HEAD
            ),
        ),
    ]
}

/// The golden text, captured by the same `module` / `render_text` calls on a build whose lowering of these
/// unit-free patches matches the one without the cut (written to files by a one-off test, then copied here).
fn golden(name: &str, abi: &str, mode: CompatMode) -> &'static str {
    let m = match mode {
        CompatMode::Hvcc => "hvcc",
        CompatMode::Libpd => "libpd",
        CompatMode::Pdlang => "pdlang",
    };
    macro_rules! g {
        ($($n:literal $a:literal $m:literal),* $(,)?) => {
            match (name, abi, m) {
                $(($n, $a, $m) => include_str!(concat!("golden/", $n, ".", $a, ".", $m, ".ll")),)*
                _ => panic!("no golden text for {} {} {}", name, abi, m),
            }
        };
    }
    g!(
        "osc_mul_dac" "ctx" "hvcc", "osc_mul_dac" "ctx" "libpd", "osc_mul_dac" "ctx" "pdlang",
        "osc_mul_dac" "render" "hvcc", "osc_mul_dac" "render" "libpd", "osc_mul_dac" "render" "pdlang",
        "delay" "ctx" "hvcc", "delay" "ctx" "libpd", "delay" "ctx" "pdlang",
        "delay" "render" "hvcc", "delay" "render" "libpd", "delay" "render" "pdlang",
        "send_recv" "ctx" "hvcc", "send_recv" "ctx" "libpd", "send_recv" "ctx" "pdlang",
        "send_recv" "render" "hvcc", "send_recv" "render" "libpd", "send_recv" "render" "pdlang",
    )
}

/// With `PDLANG_UNIT_GOLDEN_DIR=<dir>` set, writes every golden text this build produces to
/// `<dir>/<name>.<abi>.<mode>.ll` (a change that moves these modules on purpose copies them over `golden/`,
/// then reads the diff); without it, does nothing.
#[test]
fn write_unit_goldens_on_request() {
    let Some(dir) = std::env::var_os("PDLANG_UNIT_GOLDEN_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, text) in unit_free_patches() {
        for (mode, m) in [
            (CompatMode::Hvcc, "hvcc"),
            (CompatMode::Libpd, "libpd"),
            (CompatMode::Pdlang, "pdlang"),
        ] {
            for (abi, t) in [
                ("ctx", ir_text(&text, mode)),
                ("render", render_text(&text, mode)),
            ] {
                std::fs::write(dir.join(format!("{}.{}.{}.ll", name, abi, m)), t).unwrap();
            }
        }
    }
}

#[test]
fn a_patch_without_a_unit_lowers_as_before() {
    for (name, text) in unit_free_patches() {
        for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(
                ir_text(&text, mode) == golden(name, "ctx", mode),
                "{} {:?}: the ctx module moved",
                name,
                mode
            );
            assert!(
                render_text(&text, mode) == golden(name, "render", mode),
                "{} {:?}: the render module moved",
                name,
                mode
            );
        }
    }
}
