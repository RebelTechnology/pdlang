//! Cycle 117 (w1-pdvd, D2): under `-fcompat=libpd` / `pdlang` (1) Pd's DSP sort order of a delay reader against its
//! `delwrite~` in ONE canvas at any depth (`pd_writer_first`, d_ugen.c `ugen_done_graph`, g_canvas.c
//! `canvas_dodsp`), and (2) Pd 0.56-5's `vd~` / `delread4~` (`sigvd_perform`, d_delay.c:342-391, `pd_vd_ir`),
//! checked bit for bit against a port of Pd's own block code (`pd_ref`). Measured vs libpd:
//! `35ea9b65:harness/evidence/pdvd-cycle117/RESULTS.md`.

use super::*;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

/// A flat patch of `objs` (index = position) and `conns` `(src, outlet, dst, inlet)`.
pub(super) fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 130 * i, o));
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

/// The binary's front end (the S5 sub-canvas flattening fills `Patch::canvases`).
pub(super) fn tree(text: &str, compat: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = compat;
    p
}

fn node_named(p: &Patch, name: &str, nth: usize) -> usize {
    let mut v: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| n.name == name)
        .map(|n| n.index)
        .collect();
    v.sort_unstable();
    v[nth]
}

/// `pdlang_render` JIT at `sr`, `nblk` blocks of 64: (left, right).
pub(super) fn jit(p: &Patch, sr: f64, nblk: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * nblk];
    unsafe { f.call(out.as_mut_ptr(), sr, 64, nblk as i32) };
    let l = out.chunks(128).flat_map(|b| b[..64].to_vec()).collect();
    let r = out.chunks(128).flat_map(|b| b[64..].to_vec()).collect();
    (l, r)
}

/// A port of Pd 0.56-5's `sigdelwrite_perform` + `sigvd_perform` (one channel, block 64): the line `x` written by a
/// `delwrite~ <wms>`, read by a vd~ with delay `dms` (ms per sample) that Pd runs after (`writer_first`) or before
/// the writer in each block.
pub(super) fn pd_ref(x: &[f32], dms: &[f32], sr: f32, wms: f32, writer_first: bool) -> Vec<f32> {
    pd_ref_in(x, dms, sr, wms, writer_first, CompatMode::Libpd)
}

/// Cycle 139 (w2-vdfloat): one sample of the interpolation, Pd's (double, libpd's GCC order), or in binary32 under
/// the pdlang-mode deviation `vd-float` (the same terms in the same order).
pub(super) fn pd_interp(a: f32, b: f32, c: f32, d: f32, frac: f32, float: bool) -> f32 {
    let cminusb = c - b;
    let nh = ((cminusb * 3.0f32 + (a - d)) * frac - (a + a)) + (b * 3.0f32 - d);
    if float {
        let k = (1.0f32 - frac) * 0.1666667f32;
        return b + frac * (nh * k + cminusb);
    }
    let k = (1.0 - frac as f64) * 0.1666667f32 as f64;
    (b as f64 + frac as f64 * (nh as f64 * k + cminusb as f64)) as f32
}

/// [`pd_ref`] with the interpolation `compat` uses (cycle 139: `vd-float` in pdlang mode).
pub(super) fn pd_ref_in(
    x: &[f32],
    dms: &[f32],
    sr: f32,
    wms: f32,
    writer_first: bool,
    compat: CompatMode,
) -> Vec<f32> {
    let float = compat.deviates("vd-float");
    let n = 64usize;
    let nsamps = pd_cn_at(sr, wms) as usize;
    let mut buf = vec![0f32; nsamps + 4];
    let mut phase = 4usize;
    let srv = (sr as f64 * 0.001) as f32;
    let zerodel: f32 = if writer_first { 0.0 } else { 64.0 };
    let limit = (nsamps - n) as f32;
    let mut out = vec![0f32; x.len()];
    let write = |buf: &mut Vec<f32>, phase: &mut usize, blk: &[f32]| {
        for &f in blk {
            buf[*phase] = if pdlang_control::control::pd_bigorsmall(f) {
                0.0
            } else {
                f
            };
            *phase += 1;
            if *phase == nsamps + 4 {
                for j in 0..4 {
                    buf[j] = buf[nsamps + j];
                }
                *phase = 4;
            }
        }
    };
    for t0 in (0..x.len()).step_by(n) {
        if writer_first {
            write(&mut buf, &mut phase, &x[t0..t0 + n]);
        }
        let wp = phase as i64;
        let mut fnv = (n - 1) as f32;
        for i in 0..n {
            let mut del = srv * dms[t0 + i] - zerodel;
            // `if (!(delsamps >= 1.00001f))`: too small or NaN
            if del.is_nan() || del < 1.00001f32 {
                del = 1.00001f32;
            }
            if del > limit {
                del = limit;
            }
            del += fnv;
            fnv -= 1.0;
            let idel = del as i32;
            let frac = del - idel as f32;
            let mut bp = wp - idel as i64;
            if bp < 4 {
                bp += nsamps as i64;
            }
            let bp = bp as usize;
            let (d, c, b, a) = (buf[bp - 3], buf[bp - 2], buf[bp - 1], buf[bp]);
            // the interpolation as libpd's GCC -O3 -ffast-math build computes it (libpd-sigvd_perform.objdump.txt)
            out[t0 + i] = pd_interp(a, b, c, d, frac, float);
        }
        if !writer_first {
            write(&mut buf, &mut phase, &x[t0..t0 + n]);
        }
    }
    out
}

/// `osc~ 220` into `delwrite~ a <wms>` and `<delay source>` into `vd~ a`; dac~ left = the osc~, right = the vd~ (or,
/// with `tap_delay`, the delay signal itself). `writer_first`: the delay source and vd~ are created before the osc~
/// and writer (Pd then runs the writer first), else after them.
pub(super) fn vd_patch(wms: f32, delay: &[&str], writer_first: bool, tap_delay: bool) -> String {
    let wr = format!("delwrite~ a {}", wms);
    let mut objs: Vec<String> = Vec::new();
    let mut conns: Vec<(usize, usize, usize, usize)> = Vec::new();
    let place = |objs: &mut Vec<String>, conns: &mut Vec<(usize, usize, usize, usize)>| -> usize {
        // the delay chain, each into the next, then vd~; returns the chain's last object
        let base = objs.len();
        for (k, d) in delay.iter().enumerate() {
            objs.push(d.to_string());
            if k > 0 {
                conns.push((base + k - 1, 0, base + k, 0));
            }
        }
        base + delay.len() - 1
    };
    let (osc, vd, dl);
    if writer_first {
        dl = place(&mut objs, &mut conns);
        vd = objs.len();
        objs.push("vd~ a".into());
        osc = objs.len();
        objs.push("osc~ 220".into());
        objs.push(wr);
    } else {
        osc = 0;
        objs.push("osc~ 220".into());
        objs.push(wr);
        dl = place(&mut objs, &mut conns);
        vd = objs.len();
        objs.push("vd~ a".into());
    }
    let dac = objs.len();
    objs.push("dac~".into());
    conns.push((osc, 0, osc + 1, 0));
    conns.push((dl, 0, vd, 0));
    conns.push((osc, 0, dac, 0));
    conns.push((if tap_delay { dl } else { vd }, 0, dac, 1));
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    pd(&refs, &conns)
}

pub(super) fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|f| f.to_bits()).collect()
}

#[test]
fn order_model_root_and_box() {
    // the vd~ patches: writer first iff the delay chain and vd~ are created first
    for wf in [false, true] {
        let p = tree(&vd_patch(20.0, &["sig~ 3"], wf, false), CompatMode::Libpd);
        let w = node_named(&p, "delwrite~", 0);
        let r = node_named(&p, "vd~", 0);
        assert_eq!(pd_writer_first(&p, w, r), Ok(wf));
        let plan = DelayPlan::build(&p).expect("plans");
        assert_eq!(
            plan.vds[0].pd,
            Some(PdVd {
                writer_first: wf,
                written: true,
                float: false
            })
        );
    }
}

/// A root with `pd sub` holding `inlet~ -> delwrite~ a` and `sig~ 0 -> vd~ a -> outlet~`, in the creation order
/// `inner` (indices into the five objects below); the root feeds `osc~` into the box and its outlet to dac~.
fn sub_patch(inner: [usize; 5]) -> String {
    let objs = ["inlet~", "delwrite~ a 20", "sig~ 0", "vd~ a", "outlet~"];
    // position of object k in the sub-canvas
    let pos = |k: usize| inner.iter().position(|x| *x == k).unwrap();
    let mut s = String::from("#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 220;\n");
    s.push_str("#N canvas 0 0 600 400 sub 0;\n");
    for (j, k) in inner.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 100 * j, objs[*k]));
    }
    for (a, b) in [(0, 1), (2, 3), (3, 4)] {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", pos(a), pos(b)));
    }
    s.push_str("#X restore 20 60 pd sub;\n#X obj 20 100 dac~;\n");
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    s
}

#[test]
fn order_model_in_a_sub_patch() {
    // created inlet~, delwrite~, sig~, vd~, outlet~: the list runs from outlet~; sig~ is visited before inlet~,
    // so the vd~ runs first
    let p = tree(&sub_patch([0, 1, 2, 3, 4]), CompatMode::Libpd);
    assert!(!p.canvases.is_empty(), "S5 flattening");
    let (w, r) = (node_named(&p, "delwrite~", 0), node_named(&p, "vd~", 0));
    assert!(w >= pdparse::SUB_BASE && r >= pdparse::SUB_BASE);
    assert_eq!(pd_writer_first(&p, w, r), Ok(false));
    // created sig~, vd~, outlet~, inlet~, delwrite~: inlet~ is visited first, so the writer runs first
    let p = tree(&sub_patch([2, 3, 4, 0, 1]), CompatMode::Libpd);
    let (w, r) = (node_named(&p, "delwrite~", 0), node_named(&p, "vd~", 0));
    assert_eq!(pd_writer_first(&p, w, r), Ok(true));
    let plan = DelayPlan::build(&p).expect("plans");
    assert_eq!(
        plan.vds[0].pd,
        Some(PdVd {
            writer_first: true,
            written: true,
            float: false
        }),
        "sequenced in Pd's order: the write before the read"
    );
    // 0 ms with the writer first: Pd's 1.00001-sample minimum, against Pd's block code on the osc~
    let (y, _) = jit(&p, 48000.0, 20);
    let (x, _) = jit(
        &tree(
            &pd(&["osc~ 220", "dac~"], &[(0, 0, 1, 0)]),
            CompatMode::Libpd,
        ),
        48000.0,
        20,
    );
    let want = pd_ref(&x, &vec![0.0; x.len()], 48000.0, 20.0, true);
    assert_eq!(bits(&y), bits(&want));
    // the reader-first order in the same sub-patch: Pd's 65.00001 samples
    let q = tree(&sub_patch([0, 1, 2, 3, 4]), CompatMode::Libpd);
    let (y, _) = jit(&q, 48000.0, 20);
    let want = pd_ref(&x, &vec![0.0; x.len()], 48000.0, 20.0, false);
    assert_eq!(bits(&y), bits(&want));
    // and the patch builds on both ABIs
    let ctx = Context::create();
    build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        .expect("render")
        .verify()
        .expect("verifies");
    build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        .expect("ctx")
        .verify()
        .expect("verifies");
}

#[test]
fn order_model_two_levels_deep() {
    // the sub-patch of `sub_patch` one canvas further down: `pd outer` holds `inlet~ -> pd sub -> outlet~`
    let inner = sub_patch([2, 3, 4, 0, 1]);
    let body: Vec<&str> = inner.lines().collect();
    // body[2..11] = `#N canvas .. sub`, its five objects and its three connects (the restore is added below)
    let mut s = String::from("#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 220;\n");
    s.push_str("#N canvas 0 0 700 500 outer 0;\n#X obj 20 20 inlet~;\n");
    for l in &body[2..body.len() - 4] {
        s.push_str(l);
        s.push('\n');
    }
    s.push_str("#X restore 20 60 pd sub;\n#X obj 20 100 outlet~;\n");
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 20 60 pd outer;\n");
    s.push_str("#X obj 20 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    let p = tree(&s, CompatMode::Libpd);
    let (w, r) = (node_named(&p, "delwrite~", 0), node_named(&p, "vd~", 0));
    assert_eq!(w / pdparse::SUB_BASE, r / pdparse::SUB_BASE);
    assert_eq!(p.canvases.len(), 2, "two sub-canvases: {:?}", p.canvases);
    assert_eq!(pd_writer_first(&p, w, r), Ok(true));
}

#[test]
fn order_model_across_canvases_and_refusals() {
    // reader in the root, writer in a sub-patch: different canvases, ordered by their common canvas (the root)
    let s = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 220;\n#N canvas 0 0 600 400 sub 0;\n\
             #X obj 20 20 inlet~;\n#X obj 20 60 delwrite~ a 20;\n#X connect 0 0 1 0;\n#X restore 20 60 pd sub;\n\
             #X obj 200 20 sig~ 1;\n#X obj 200 60 vd~ a;\n#X obj 200 100 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    // is ordered by the root's sort: the box (fed by osc~, created first) after the sig~ -> vd~ walk
    let p = tree(s, CompatMode::Libpd);
    let (w, r) = (node_named(&p, "delwrite~", 0), node_named(&p, "vd~", 0));
    assert!(w >= pdparse::SUB_BASE && r < pdparse::SUB_BASE);
    assert_eq!(pd_writer_first(&p, w, r), Ok(false));
    let plan = DelayPlan::build(&p).expect("plans");
    assert_eq!(plan.vds[0].pd.map(|v| v.writer_first), Some(false));
    // vd~ 1 ms read before the box's write: 48 + 64 samples, against Pd's block code
    let (y, _) = jit(&p, 48000.0, 20);
    let (x, _) = jit(
        &tree(
            &pd(&["osc~ 220", "dac~"], &[(0, 0, 1, 0)]),
            CompatMode::Libpd,
        ),
        48000.0,
        20,
    );
    assert_eq!(
        bits(&y),
        bits(&pd_ref(&x, &vec![1.0; x.len()], 48000.0, 20.0, false))
    );
    // a box with two signal outlets, one into the writer, one into the vd~'s delay: the order depends on the
    // walk order of the box's outlets, outlet order (`Patch::outlet_ranks`): outlet 0 (x 20) feeds the writer
    let s = "#N canvas 0 0 900 700 10;\n#N canvas 0 0 600 400 two 0;\n\
             #X obj 20 20 osc~ 220;\n#X obj 20 60 outlet~;\n#X obj 120 20 sig~ 3;\n#X obj 120 60 outlet~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X restore 20 20 pd two;\n\
             #X obj 20 60 delwrite~ a 20;\n#X obj 120 60 vd~ a;\n#X obj 120 100 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 0 1 2 0;\n#X connect 2 0 3 0;\n";
    let mut p = tree(s, CompatMode::Libpd);
    let (w, r) = (node_named(&p, "delwrite~", 0), node_named(&p, "vd~", 0));
    assert_eq!(pd_writer_first(&p, w, r), Ok(true));
    // without the ranks every order is tried, and these two disagree
    p.outlet_ranks.clear();
    let e = pd_writer_first(&p, w, r).expect_err("ambiguous");
    assert!(
        e.contains("outlets") && e.contains("pdlang does not know their order"),
        "{}",
        e
    );
}

#[test]
fn pd_vd_matches_pd_block_code_fixed_delays() {
    // writer after (Pd's 0 ms = 65.00001 samples) and writer first; delays from the clamp to well inside the line
    let sr = 48000.0f32;
    let nblk = 80;
    for wf in [false, true] {
        for d in [
            "0", "0.01", "0.02", "1.3337", "1.33333", "10", "33.3", "48.9",
        ] {
            let delay = [format!("sig~ {}", d)];
            let dref: Vec<&str> = delay.iter().map(String::as_str).collect();
            let p = tree(&vd_patch(50.0, &dref, wf, false), CompatMode::Libpd);
            let (x, y) = jit(&p, sr as f64, nblk);
            let q = tree(&vd_patch(50.0, &dref, wf, true), CompatMode::Libpd);
            let (x2, dms) = jit(&q, sr as f64, nblk);
            assert_eq!(bits(&x), bits(&x2), "the same input");
            let want = pd_ref(&x, &dms, sr, 50.0, wf);
            assert_eq!(bits(&y), bits(&want), "vd~ {} ms, writer first {}", d, wf);
        }
    }
}

#[test]
fn pd_vd_matches_pd_block_code_moving_delay() {
    // a moving delay (2..12 ms at 3 Hz) at 48 k and 44.1 k, and the pdlang mode
    for (sr, compat) in [
        (48000.0f32, CompatMode::Libpd),
        (44100.0, CompatMode::Libpd),
        (48000.0, CompatMode::Pdlang),
    ] {
        for wf in [false, true] {
            let delay = ["osc~ 3", "*~ 5", "+~ 7"];
            let p = tree(&vd_patch(30.0, &delay, wf, false), compat);
            let (x, y) = jit(&p, sr as f64, 120);
            let q = tree(&vd_patch(30.0, &delay, wf, true), compat);
            let (_, dms) = jit(&q, sr as f64, 120);
            let want = pd_ref_in(&x, &dms, sr, 30.0, wf, compat);
            assert_eq!(bits(&y), bits(&want), "sr {} writer first {}", sr, wf);
        }
    }
}

#[test]
fn pd_vd_in_its_own_feedback_loop() {
    // osc~ + 0.5 * vd~(5 ms) into the writer: the vd~ is in its writer's chain, Pd runs it first (x_zerodel 64)
    let objs = [
        "osc~ 220",
        "+~",
        "delwrite~ a 20",
        "sig~ 5",
        "vd~ a",
        "*~ 0.5",
        "dac~",
    ];
    let t = pd(
        &objs,
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (3, 0, 4, 0),
            (4, 0, 5, 0),
            (5, 0, 1, 1),
            (1, 0, 6, 0),
            (4, 0, 6, 1),
        ],
    );
    let p = tree(&t, CompatMode::Libpd);
    let plan = DelayPlan::build(&p).expect("plans");
    assert_eq!(
        plan.vds[0].pd,
        Some(PdVd {
            writer_first: false,
            written: false,
            float: false
        })
    );
    let (sum, y) = jit(&p, 48000.0, 60);
    // the line is the +~ output (left): Pd's vd~ on it must give the right channel
    let dms = vec![5.0f32; sum.len()];
    let want = pd_ref(&sum, &dms, 48000.0, 20.0, false);
    assert_eq!(bits(&y), bits(&want));
}

#[test]
fn hvcc_mode_vd_unchanged() {
    // hvcc mode plans no pd data for a vd~, and 0 ms is still a pass-through (hvcc's rule, inletzero_cycle86_tests)
    let p = tree(&vd_patch(50.0, &["sig~ 0"], false, false), CompatMode::Hvcc);
    let plan = DelayPlan::build(&p).expect("plans");
    assert!(plan.vds[0].pd.is_none() && !plan.tables[0].pd);
    let (x, y) = jit(&p, 48000.0, 4);
    assert_eq!(bits(&x), bits(&y));
}
