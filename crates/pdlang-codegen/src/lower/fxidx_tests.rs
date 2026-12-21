//! pd-mode `fexpr~` history indices that are fractional or computed at every sample (sigexpr.rs `pd_fexpr_run`,
//! `pd_fexpr_blend`), checked in the JIT over several 64-sample blocks against Pd's `eval_sigidx` / `cal_sigidx`
//! (x_vexp.c:1668-1822 at f009fd8d) written out below over Pd's own current / previous block buffers.

use crate::lower::*;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const NBLK: usize = 4;
const VS: usize = 64;

/// `fexpr~ $y1 + 1` (a counter: 1, 2, 3, ...) into inlet 0 of `fexpr~ <body>` and, when the body reads `$x2`,
/// `sig~ <v>` into its inlet 1; outlet 0 into `dac~` left.
fn patch(body: &str, v: f32, mode: CompatMode) -> Patch {
    let x2 = if body.contains("x2") {
        "#X connect 1 0 2 1;\n"
    } else {
        ""
    };
    let t = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 fexpr~ \\$y1 + 1;\n#X obj 120 20 sig~ {};\n\
         #X obj 20 100 fexpr~ {};\n#X obj 20 200 dac~;\n#X connect 0 0 2 0;\n{}#X connect 2 0 3 0;\n",
        v, body, x2
    );
    let mut p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", &t).expect("loads"),
    );
    p.compat = mode;
    p
}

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
    let mut out = vec![f32::NAN; 2 * VS * NBLK];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, VS as i32, NBLK as i32) };
    (0..NBLK)
        .flat_map(|b| out[2 * VS * b..2 * VS * b + VS].to_vec())
        .collect()
}

/// The left channel in both pd modes, which must agree bit for bit.
fn left(body: &str, v: f32) -> Vec<f32> {
    let a = render(&patch(body, v, CompatMode::Libpd));
    let b = render(&patch(body, v, CompatMode::Pdlang));
    let (ab, bb): (Vec<u32>, Vec<u32>) = (
        a.iter().map(|x| x.to_bits()).collect(),
        b.iter().map(|x| x.to_bits()).collect(),
    );
    assert_eq!(ab, bb, "{} ({}): libpd vs pdlang", body, v);
    a
}

/// The counter's value at sample n.
fn c(n: usize) -> f32 {
    n as f32 + 1.0
}

/// Pd's `eval_sigidx` split and clamp of an index value (x_vexp.c:1680-1740): `i = (int) fi`, `rem_i = fi - i`;
/// an `$x` index above 0 is index 0, an `$y` index of 0 or above is index -1 with `rem_i` kept.
fn split(fi: f32, y: bool) -> (i32, f32) {
    let i = fi as i32;
    let rem = fi - i as f32;
    if !y && fi > 0.0 {
        (0, 0.0)
    } else if y && fi >= 0.0 {
        (-1, rem)
    } else {
        (i, rem)
    }
}

/// Pd's `cal_sigidx` (x_vexp.c:1772-1822), as written there.
fn cal_sigidx(i: i32, rem: f32, idx: i32, cur: &[f32], prev: &[f32]) -> f32 {
    let vsize = VS as i32;
    let mut n = i + idx;
    if n > 0 {
        let n = n as usize;
        return if rem != 0.0 {
            cur[n] + rem * (cur[n] - cur[n - 1])
        } else {
            cur[n]
        };
    }
    if n == 0 {
        return if rem != 0.0 {
            cur[0] + rem * (cur[0] - prev[VS - 1])
        } else {
            cur[0]
        };
    }
    n += vsize;
    if n > 0 {
        let n = n as usize;
        return if rem != 0.0 {
            prev[n] + rem * (prev[n] - prev[n - 1])
        } else {
            prev[n]
        };
    }
    prev[0]
}

/// Pd's `$x1[fi]` over the counter, block by block (`exp_var` the current block, `exp_p_var` the previous one;
/// `save` false: Pd never saves inlet 1's block, ET_YO).
fn pd_x(fi: f32, save: bool) -> Vec<f32> {
    let (i, rem) = split(fi, false);
    let mut prev = vec![0f32; VS];
    let mut out = Vec::new();
    for b in 0..NBLK {
        let cur: Vec<f32> = (0..VS).map(|k| c(b * VS + k)).collect();
        for idx in 0..VS {
            out.push(cal_sigidx(i, rem, idx as i32, &cur, &prev));
        }
        if save {
            prev = cur;
        }
    }
    out
}

/// Pd's `$x1 + g * $y1[fi]` over the counter: `exp_tmpres` holds this block's results up to the sample and the
/// previous block's after it, `exp_p_res` the previous block's.
fn pd_y(fi: f32, g: f32) -> Vec<f32> {
    let (i, rem) = split(fi, true);
    let (mut tmp, mut pres) = (vec![0f32; VS], vec![0f32; VS]);
    let mut out = Vec::new();
    for b in 0..NBLK {
        for idx in 0..VS {
            let v = c(b * VS + idx) + g * cal_sigidx(i, rem, idx as i32, &tmp, &pres);
            tmp[idx] = v;
            out.push(v);
        }
        pres.clone_from(&tmp);
    }
    out
}

fn same(got: &[f32], want: &[f32], what: &str) {
    for (n, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            g.to_bits(),
            w.to_bits(),
            "{} sample {} (block position {})",
            what,
            n,
            n % VS
        );
    }
}

#[test]
fn a_fractional_constant_index_blends_two_samples() {
    // `$x1[-1.5]`: i = -1, rem = -0.5; `$x1[-0.25]`: i = 0, the current sample and the one before;
    // `$x1[-63.5]`: across the block boundary.
    for k in [1.5f32, 0.25, 63.5] {
        let got = left(&format!("\\$x1[-{}]", k), 0.0);
        same(&got, &pd_x(-k, true), &format!("$x1[-{}]", k));
    }
    let h = |n: usize, m: usize| if n >= m { c(n - m) } else { 0.0 };
    let got = left("\\$x1[-1.5]", 0.0);
    for n in [128usize, 129, 191] {
        let (a, z) = (h(n, 1), h(n, 2));
        assert_eq!(got[n], a + -0.5 * (a - z), "sample {}", n);
    }
    let got = left("\\$x1 - 0.5 * \\$y1[-1.5]", 0.0);
    same(&got, &pd_y(-1.5, -0.5), "$x1 - 0.5 * $y1[-1.5]");
}

#[test]
fn a_run_time_index_reads_pds_samples_at_each_block_position() {
    // `$x1[-$x2]` with $x2 a signal: in range (1.5, 63.5), the block-position-dependent ranges past -64 (64.5,
    // 100), an integral one (2) and one above 0 (-3: Pd reads index 0).
    for v in [1.5f32, 0.25, 2.0, 63.5, 64.5, 100.0, -3.0] {
        let got = left("\\$x1[-\\$x2]", v);
        same(&got, &pd_x(-v, true), &format!("$x1[-{}]", v));
    }
    // Pd's rule at block positions 0, 1 and 63 of the third block (samples 128, 129, 191), by hand.
    let h = |n: usize, m: usize| if n >= m { c(n - m) } else { 0.0 };
    let got = left("\\$x1[-\\$x2]", 1.5);
    for n in [128usize, 129, 191] {
        let (a, z) = (h(n, 1), h(n, 2));
        assert_eq!(got[n], a + -0.5 * (a - z), "-1.5 sample {}", n);
    }
    // -64.5: i = -64; at position 0 `i + idx` = -64 is out of bound (the previous block's first sample, 64 back,
    // unblended), at 1 and 63 the blend of 64 and 65 back.
    let got = left("\\$x1[-\\$x2]", 64.5);
    assert_eq!(got[128], h(128, 64));
    for n in [129usize, 191] {
        let (a, z) = (h(n, 64), h(n, 65));
        assert_eq!(got[n], a + -0.5 * (a - z), "-64.5 sample {}", n);
    }
    // -100: out of bound up to position 36 (prev[0]: idx + 64 back), then 100 back.
    let got = left("\\$x1[-\\$x2]", 100.0);
    assert_eq!(got[128], h(128, 64));
    assert_eq!(got[129], h(129, 65));
    assert_eq!(got[128 + 36], h(128 + 36, 100));
    assert_eq!(got[128 + 37], h(128 + 37, 100));
    assert_eq!(got[191], h(191, 100));
    // 3 (above 0): the current sample at every position.
    let got = left("\\$x1[-\\$x2]", -3.0);
    for n in [128usize, 129, 191] {
        assert_eq!(got[n], c(n), "clamp sample {}", n);
    }
}

#[test]
fn a_run_time_y_index_reads_pds_result_buffers() {
    // `$y1[-$x2]`: in range, past -64, integral; -0.5 (i = 0: the current slot of exp_tmpres, still the result
    // of 64 back, blended with the previous result); 0.25 and 2.25 (0 or above: index -1, rem_i 0.25 kept).
    for v in [1.5f32, 1.0, 64.5, 100.0, 0.5, -0.25, -2.25] {
        let got = left("\\$x1 + 0.5 * \\$y1[-\\$x2]", v);
        same(&got, &pd_y(-v, 0.5), &format!("$y1[-{}]", v));
    }
}

#[test]
fn a_run_time_y_index_reads_an_earlier_expressions_current_result() {
    // Expression 2 reads `$y1` at i = 0 (index -0.5): this sample's result of expression 1, blended with its
    // previous one; expression 1 reads `$y2` at i = 0: the slot of 64 back.
    let t = "#N canvas 0 0 900 700 10;\n#X obj 20 20 fexpr~ \\$y1 + 1;\n#X obj 120 20 sig~ 0.5;\n\
             #X obj 20 100 fexpr~ \\$x1 + 0.25 * \\$y2[-\\$x2] \\; \\$y1[-\\$x2] * 2;\n#X obj 20 200 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n";
    let (i, rem) = split(-0.5, true);
    let (mut tmp, mut pres) = (
        [vec![0f32; VS], vec![0f32; VS]],
        [vec![0f32; VS], vec![0f32; VS]],
    );
    let (mut w0, mut w1) = (Vec::new(), Vec::new());
    for b in 0..NBLK {
        for idx in 0..VS {
            let v0 = c(b * VS + idx) + 0.25 * cal_sigidx(i, rem, idx as i32, &tmp[1], &pres[1]);
            tmp[0][idx] = v0;
            let v1 = cal_sigidx(i, rem, idx as i32, &tmp[0], &pres[0]) * 2.0;
            tmp[1][idx] = v1;
            w0.push(v0);
            w1.push(v1);
        }
        pres.clone_from(&tmp);
    }
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = pdlang_front::pdparse::hvcc_mode(
            pdlang_front::pdtree::load_patch_file("reference.pd", t).expect("loads"),
        );
        p.compat = mode;
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        let ctx = Context::create();
        let m = build_module_from_graph(&ctx, "m", &p).unwrap_or_else(|e| panic!("lowers: {}", e));
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * VS * NBLK];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, VS as i32, NBLK as i32) };
        let l: Vec<f32> = (0..NBLK)
            .flat_map(|b| out[2 * VS * b..2 * VS * b + VS].to_vec())
            .collect();
        let r: Vec<f32> = (0..NBLK)
            .flat_map(|b| out[2 * VS * b + VS..2 * VS * (b + 1)].to_vec())
            .collect();
        same(&l, &w0, "expression 1");
        same(&r, &w1, "expression 2");
    }
}

#[test]
fn inlet_1_typed_by_a_bare_y_reads_zero_before_the_block() {
    // A bare `$y` types inlet 1 ET_YO: Pd never saves its block, so a run-time index into the previous block
    // (and the out-of-bound read) gives 0.
    for v in [10.5f32, 40.0, 100.0] {
        let got = left("\\$x1[-\\$x2] + 0 * \\$y", v);
        same(&got, &pd_x(-v, false), &format!("$x1[-{}] (ET_YO)", v));
    }
}

#[test]
fn the_slot_keeps_two_blocks_and_the_position_only_for_a_run_time_index() {
    let w = |body: &str| {
        let p = patch(body, 1.0, CompatMode::Libpd);
        let n = p
            .nodes
            .iter()
            .find(|n| n.index == NodeId::new(2))
            .expect("node 2");
        let b =
            crate::lower::sigexpr::pd_fexpr_box(n).unwrap_or_else(|e| panic!("{}: {}", body, e));
        (b.has_run(), b.depth, b.words())
    };
    // A constant fractional index: rings of 2 words (m = 1, 2), no position.
    assert_eq!(w("\\$x1[-1.5]"), (false, 2, 3));
    // A run-time index: a 128-word ring for what it reads back (`$x2`, its index, is only read now), then the
    // block position.
    assert_eq!(w("\\$x1[-\\$x2]"), (true, 128, 1 + 128 + 1));
    assert_eq!(w("\\$x1 + \\$y1[-\\$x2]"), (true, 128, 1 + 128 + 1));
}

#[test]
fn a_run_time_index_warns_once_per_box() {
    use pdlang_control::control::warn;
    let (r, ws) = warn::collect(|| {
        let ctx = Context::create();
        build_module_from_graph(&ctx, "m", &patch("\\$x1[-\\$x2]", 2.0, CompatMode::Pdlang))
            .map(|_| ())
    });
    r.expect("lowers");
    let got: Vec<_> = ws
        .iter()
        .filter(|w| w.name == warn::FEXPR_RUN_TIME_INDEX)
        .collect();
    assert_eq!(got.len(), 1, "{:?}", ws);
    assert_eq!(got[0].node, Some(NodeId::new(2)));
    assert!(got[0]
        .text
        .starts_with("`fexpr~` (node 2): a history index computed at every sample"));
    let (r, ws) = warn::collect(|| {
        let ctx = Context::create();
        build_module_from_graph(
            &ctx,
            "m",
            &patch("\\$x1[-1.5] + \\$x2", 2.0, CompatMode::Pdlang),
        )
        .map(|_| ())
    });
    r.expect("lowers");
    assert!(
        ws.iter().all(|w| w.name != warn::FEXPR_RUN_TIME_INDEX),
        "{:?}",
        ws
    );
}
