//! Cycle 144 (w2-fexprhist): a pd-mode `fexpr~` whose inlet 1 ends typed by a bare `$y` (Pd's ET_YO). Pd never
//! saves inlet 1's block then (x_vexp_if.c:540-542), so a `$x1[-m]` that reaches before the block start reads the
//! calloc'ed buffer, 0; a read inside the block, and every box whose inlet 1 stays ET_XI, keep the true history
//! (35ea9b65:harness/evidence/fexprhist-cycle144/RESULTS.md). Checked in the JIT over several 64-sample blocks, in the render
//! and the ctx ABI.

use super::*;
use crate::lower::*;
use pdlang_front::pdparse::CompatMode;

fn from_text(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads"),
    );
    p.compat = mode;
    p
}

/// `fexpr~ $y1 + 1` (a counter: 1, 2, 3, ...) into inlet 0 of `fexpr~ <body>`, outlet 0 into `dac~` left.
fn patch(body: &str, mode: CompatMode) -> Patch {
    let mut t = String::from("#N canvas 0 0 900 700 10;\n");
    t.push_str("#X obj 20 20 fexpr~ \\$y1 + 1;\n");
    t.push_str(&format!("#X obj 20 100 fexpr~ {};\n", body));
    t.push_str("#X obj 20 200 dac~;\n");
    t.push_str("#X connect 0 0 1 0;\n");
    t.push_str("#X connect 1 0 2 0;\n");
    from_text(&t, mode)
}

const NBLK: usize = 4;
const BS: usize = 64;

/// `NBLK` 64-sample blocks of the render ABI, the left channel.
fn render(p: &Patch) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * BS * NBLK];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, BS as i32, NBLK as i32) };
    let mut l = Vec::new();
    for b in 0..NBLK {
        l.extend_from_slice(&out[2 * BS * b..2 * BS * b + BS]);
    }
    l
}

/// The left channel in both pd modes (they must agree bit for bit).
fn left(body: &str) -> Vec<f32> {
    let a = render(&patch(body, CompatMode::Libpd));
    let b = render(&patch(body, CompatMode::Pdlang));
    let ab: Vec<u32> = a.iter().map(|x| x.to_bits()).collect();
    let bb: Vec<u32> = b.iter().map(|x| x.to_bits()).collect();
    assert_eq!(ab, bb, "{}: libpd vs pdlang", body);
    a
}

/// The counter's value at sample n: n + 1.
fn c(n: usize) -> f32 {
    n as f32 + 1.0
}

/// `$x1[-k]` as Pd reads it: the true input inside the block (or always, `saved`), else 0.
fn x1(n: usize, k: usize, saved: bool) -> f32 {
    if n % BS >= k || (saved && n >= k) {
        c(n - k)
    } else {
        0.0
    }
}

#[test]
fn x1_history_before_the_block_reads_0_when_inlet_1_ends_typed_by_a_bare_y() {
    // `0 * $y` (a bare `$y`, `$y1[-1]`) types inlet 1 ET_YO; the outputs are finite, so it adds +0.
    for k in [1usize, 3, 63, 64] {
        for body in [
            format!("\\$x1[-{}] + 0 * \\$y", k),
            // A bare `$x` before the bare `$y` is inlet 1 too, and the bare `$y` still types it last.
            format!("\\$x[-{}] + 0 * \\$y[-1]", k),
        ] {
            let got = left(&body);
            for (n, g) in got.iter().enumerate() {
                assert_eq!(
                    g.to_bits(),
                    x1(n, k, false).to_bits(),
                    "{} sample {}",
                    body,
                    n
                );
            }
        }
    }
    // p143j's box: the `$y` feedback carries the 0 read on through the block.
    let got = left("\\$x1[-1] * 0.5 + \\$y[-1] * 0.5");
    let mut y = 0f32;
    for (n, g) in got.iter().enumerate() {
        y = x1(n, 1, false) * 0.5 + y * 0.5;
        assert_eq!(g.to_bits(), y.to_bits(), "p143j sample {}", n);
    }
    // `$x1` itself (no history) is the current input in every block (p143d).
    let got = left("\\$x1 * 0.5 + \\$y[-3] * 0.0");
    for (n, g) in got.iter().enumerate() {
        assert_eq!(*g, c(n) * 0.5, "p143d sample {}", n);
    }
}

#[test]
fn an_et_xi_inlet_1_keeps_its_history_across_blocks() {
    for body in [
        // A bare `$x` after the bare `$y` resets inlet 1 to ET_XI (p143g).
        "0 * \\$y + \\$x[-1]",
        // `$y1` (numbered) records no inlet type (p143b).
        "\\$x1[-1] + 0 * \\$y1",
        "\\$x[-1] + 0 * \\$y1[-1]",
        // No `$y` at all.
        "\\$x1[-1]",
    ] {
        let got = left(body);
        for (n, g) in got.iter().enumerate() {
            assert_eq!(
                g.to_bits(),
                x1(n, 1, true).to_bits(),
                "{} sample {}",
                body,
                n
            );
        }
    }
}

#[test]
fn only_a_box_that_reads_x1_back_with_inlet_1_typed_by_y_gets_the_block_word() {
    let w = |body: &str| {
        let p = patch(body, CompatMode::Libpd);
        let n = p.nodes.iter().find(|n| n.index == 1).expect("node 1");
        let b = pd_fexpr_box(n).unwrap_or_else(|e| panic!("{}: {}", body, e));
        (b.x1_zero, b.words())
    };
    // 1 + depth 1 * (x1 ring + y1 ring) + the block position.
    assert_eq!(w("\\$x1[-1] * 0.5 + \\$y[-1] * 0.5"), (true, 4));
    assert_eq!(w("\\$x1[-1] * 0.5 + \\$y1[-1] * 0.5"), (false, 3));
    // `$x1` read only at 0: no ring for it, nothing to zero.
    assert_eq!(w("\\$x1 * 0.5 + \\$y[-3] * 0.2"), (false, 4));
}

#[test]
fn the_ctx_abi_keeps_the_block_position_between_process_calls() {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = patch("\\$x1[-64] + \\$x1[-3] + 0.5 * \\$y", mode);
        let want = render(&p);
        let ctx = Context::create();
        let m = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "m", &p, None)
            .unwrap_or_else(|e| panic!("ctx lowers: {}", e));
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
        // Garbage in the ctx: pdlang_init must zero the block position too.
        let mut cbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = cbuf.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, 48000.0) };
        let mut got = Vec::new();
        let mut out = vec![0f32; 2 * 37];
        while got.len() < want.len() {
            let n = 37.min(want.len() - got.len());
            unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
            got.extend_from_slice(&out[..n]);
        }
        let gb: Vec<u32> = got.iter().map(|x| x.to_bits()).collect();
        let wb: Vec<u32> = want.iter().map(|x| x.to_bits()).collect();
        assert_eq!(gb, wb, "{:?}: ctx (37-sample calls) vs render", mode);
        // And the render is Pd's: the 0 read before each block start.
        let mut y = 0f32;
        for (n, g) in want.iter().enumerate() {
            y = x1(n, 64, false) + x1(n, 3, false) + 0.5 * y;
            assert_eq!(g.to_bits(), y.to_bits(), "{:?} sample {}", mode, n);
        }
    }
}
