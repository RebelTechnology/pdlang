//! The pd modes' `outlet~` of a canvas Pd reblocks below one tick (`resolve_sig_let`, `unit::nest::reblocks_below_tick`):
//! Pd's `voutlet_perform` adds the input into a buffer `voutlet_doepilog` zeroes (`src/g_io.c`), so the parent reads
//! `+0 + x` and a -0 leaves as +0; a borrowed `outlet~` passes the -0 on. The rows against libpd are
//! `tests/cases/voutadd.mk`.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::{CompatMode, SIG_LET_OUT, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `[pd r]` holding `own` (a `block~` / `switch~` box, or none for "") and `sig~ 0 -> *~ -1 -> outlet~`, into an
/// `expr~ copysign(1, $v1)` at the root (the `dac~` adds into a zeroed buffer too, so the sign shows only as -1 / 1).
fn negzero(own: &str) -> String {
    let own = if own.is_empty() {
        String::new()
    } else {
        format!("#X obj 100 10 {};\n", own)
    };
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 sig~ 0;\n#X obj 10 40 *~ -1;\n\
         #X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}#X restore 10 50 pd r;\n\
         #X obj 10 90 expr~ copysign(1 \\, $v1);\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n",
        own
    )
}

/// `[pd a]` (its own box `outer`) holding `[pd b]` (its own box `inner`), each a passing `outlet~`; `b` makes the -0.
fn two(outer: &str, inner: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 a 0;\n#N canvas 0 0 450 300 b 0;\n#X obj 10 10 sig~ 0;\n\
         #X obj 10 40 *~ -1;\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 10 pd b;\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n\
         #X restore 10 50 pd a;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n",
        inner, outer
    )
}

/// The canvases of the patch's `outlet~`s, outermost first.
fn let_canvases(p: &pdlang_front::pdparse::Patch) -> Vec<usize> {
    let mut v: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| n.name == SIG_LET_OUT)
        .map(|n| n.index.untyped() / SUB_BASE)
        .collect();
    v.sort_unstable();
    v
}

/// The left channel's first `n` samples of the ctx module, JIT-run.
fn render(text: &str, mode: CompatMode, n: usize) -> Vec<f32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("builds");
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
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out[..n].to_vec()
}

#[test]
fn a_reblocked_outlet_below_one_tick_gives_plus_zero() {
    for mode in MODES {
        // The sign of what leaves the canvas.
        for (own, sign) in [
            ("block~ 1", 1.0f32),
            ("block~ 4", 1.0),
            ("block~ 32", 1.0),
            ("", -1.0),
            ("block~ 64", -1.0),
        ] {
            let l = render(&negzero(own), mode, 128);
            assert!(
                l.iter().all(|x| *x == sign),
                "{:?} `{}`: {} want {}",
                mode,
                own,
                l[0],
                sign
            );
        }
    }
}

#[test]
fn which_canvases_pd_reblocks_below_one_tick() {
    // (outer box, inner box, the outer canvas reblocks, the inner one does)
    for mode in MODES {
        for (outer, inner, o, i) in [
            ("block~ 4", "block~ 8", true, true),
            ("block~ 4", "block~ 2", true, true),
            ("block~ 4", "block~ 4", true, false),
            ("block~ 16", "block~ 64", true, true),
            ("block~ 64", "block~ 4", false, true),
            ("block~ 64", "block~ 64", false, false),
            ("block~ 4", "print x", true, false),
            ("print x", "print x", false, false),
            ("print x", "block~ 8", false, true),
            ("print x", "switch~", false, false),
            ("block~ 128", "print x", false, false),
        ] {
            let p = parsed(&two(outer, inner), mode);
            let cs = let_canvases(&p);
            assert_eq!(cs.len(), 2, "{:?} {} / {}", mode, outer, inner);
            assert_eq!(
                (
                    super::super::unit::nest::reblocks_below_tick(&p, cs[0]),
                    super::super::unit::nest::reblocks_below_tick(&p, cs[1])
                ),
                (o, i),
                "{:?} `{}` holding `{}`",
                mode,
                outer,
                inner
            );
        }
    }
}

#[test]
fn hvcc_mode_passes_the_minus_zero_on() {
    let l = render(&negzero(""), CompatMode::Hvcc, 64);
    assert!(l.iter().all(|x| *x == -1.0), "{}", l[0]);
}
