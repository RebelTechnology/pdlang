//! Cycle 124 (w3-pdcpole, D2): under -fcompat=libpd / pdlang, `cpole~` / `czero~` / `czero_rev~` / `rpole~` are
//! Pd 0.56-5's `sigcpole_perform` / `sigczero_perform` / `sigczero_rev_perform` / `sigrpole_perform` (d_filter.c) as
//! the -ffast-math libpd.a computes them (its `mulss` / `addss` / `subss` order, f32, no fma; the `PD_BIGORSMALL`
//! state flush after each 64-sample block for cpole~ and rpole~; 35ea9b65:harness/evidence/pdcpole-cycle124/RESULTS.md), bit
//! for bit: a Rust model against the JIT of the ctx module, in both pd modes and two host partitions. hvcc mode keeps
//! hvcc's kernels (`__hv_cpole_f` with `*~ -1` coefficients; czero~ / czero_rev~ with their fused multiply-add, C3).
//! Every filter input is noise~ (the left dac~ channel) times a constant through one `*~`, so the model rebuilds it.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PARTS: [usize; 2] = [64, 37];
const N: usize = 64 * 120;

/// Both dac~ channels of `pd` in `mode` over `N` samples, `pdlang_process` called with `part` samples.
fn run(pd: &str, mode: CompatMode, part: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).expect("parses");
    patch.compat = mode;
    // hvcc mode needs its noise~ seed (any; the model reads noise~ from the left channel).
    let seeds: &[i64] = &[12345];
    let seed = (mode == CompatMode::Hvcc).then_some(seeds);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, seed).expect("lowers");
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
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    unsafe { init.call(cp, 48000.0) };
    while l.len() < N {
        let c = part.min(N - l.len());
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c]);
        r.extend_from_slice(&out[c..2 * c]);
    }
    (l, r)
}

fn same(a: &[f32], b: &[f32], what: &str) {
    assert_eq!(a.len(), b.len(), "{}: length", what);
    if let Some(i) = (0..a.len()).find(|i| a[*i].to_bits() != b[*i].to_bits()) {
        panic!("{}: sample {} jit {:e} model {:e}", what, i, a[i], b[i]);
    }
}

/// `PD_BIGORSMALL` (m_pd.h:940-945).
fn bigorsmall(f: f32) -> bool {
    let b = f.to_bits();
    (b & 0x2000_0000) == ((b >> 1) & 0x2000_0000)
}

/// The filter's four inputs: noise~ `x` times `s[j]` (`*~ s[j]`), or the creation-arg scalar `a[j]` (j = 2, 3)
/// when the coefficients are arguments.
#[derive(Clone, Copy)]
struct Ins {
    s: [f32; 4],
    args: Option<[f32; 2]>,
}

impl Ins {
    fn at(&self, x: f32, j: usize) -> f32 {
        match self.args {
            Some(a) if j >= 2 => a[j - 2],
            _ => x * self.s[j],
        }
    }
}

/// noise~ -> dac~ left; noise~ -> `*~ s[j]` -> inlet j of `filt` (inlets 2 / 3 only when `args` is None);
/// `filt` outlet `out` -> dac~ right.
fn cpatch(name: &str, ins: Ins, out: usize) -> String {
    let filt = match ins.args {
        Some([a, b]) => format!("{} {} {}", name, a, b),
        None => name.to_string(),
    };
    let mut s = format!(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 noise~;\n#X obj 0 0 dac~;\n#X obj 0 0 {};\n\
         #X connect 0 0 1 0;\n#X connect 2 {} 1 1;\n",
        filt, out
    );
    let n = if ins.args.is_some() { 2 } else { 4 };
    for j in 0..n {
        s.push_str(&format!(
            "#X obj 0 0 *~ {};\n#X connect 0 0 {} 0;\n#X connect {} 0 2 {};\n",
            ins.s[j],
            3 + j,
            3 + j,
            j
        ));
    }
    s
}

/// Pd's kernels (pd = true) or hvcc's (pd = false) on noise `x`: (outre, outim).
fn cmodel(name: &str, x: &[f32], ins: Ins, pd: bool) -> (Vec<f32>, Vec<f32>) {
    let (mut lr, mut li) = (0f32, 0f32);
    let (mut ore, mut oim) = (Vec::new(), Vec::new());
    for (k, v) in x.iter().enumerate() {
        let (nr, ni, cr, ci) = (ins.at(*v, 0), ins.at(*v, 1), ins.at(*v, 2), ins.at(*v, 3));
        let (re, im) = match (name, pd) {
            ("cpole~", true) => {
                let re = (lr * cr + nr) - li * ci;
                let im = (lr * ci + li * cr) + ni;
                (lr, li) = (re, im);
                if k % 64 == 63 {
                    if bigorsmall(lr) {
                        lr = 0.0;
                    }
                    if bigorsmall(li) {
                        li = 0.0;
                    }
                }
                (re, im)
            }
            ("czero~", true) => {
                let re = (li * ci + nr) - lr * cr;
                let im = ni - (lr * ci + li * cr);
                (lr, li) = (nr, ni);
                (re, im)
            }
            ("czero_rev~", true) => {
                let re = lr - (nr * cr + ni * ci);
                let im = (ni * cr - nr * ci) + li;
                (lr, li) = (nr, ni);
                (re, im)
            }
            ("cpole~", false) => {
                // __hv_cpole_f with `*~ -1` (__hv_neg_f) on the coefficient inlets.
                let (b2, b3) = (-cr, -ci);
                let yr = nr - (b2 * lr - b3 * li);
                let yi = ni - (b2 * li + b3 * lr);
                (lr, li) = (yr, yi);
                (yr, yi)
            }
            ("czero~", false) => {
                let (ea, eb) = (lr, li);
                (lr, li) = (nr, ni);
                let im = ni - eb.mul_add(cr, ea * ci);
                let re = nr + ((ci * eb) - (ea * cr));
                (re, im)
            }
            ("czero_rev~", false) => {
                let (ea, eb) = (lr, li);
                (lr, li) = (nr, ni);
                let im = eb - nr.mul_add(ci, ni * cr);
                let re = ea - ((nr * cr) - (ni * ci));
                (re, im)
            }
            _ => unreachable!(),
        };
        ore.push(re);
        oim.push(im);
    }
    (ore, oim)
}

fn check_cfilt(name: &str, ins: Ins, modes: &[CompatMode], pd: bool) {
    for mode in modes {
        for out in 0..2 {
            for part in PARTS {
                let (x, y) = run(&cpatch(name, ins, out), *mode, part);
                let (re, im) = cmodel(name, &x, ins, pd);
                let m = if out == 0 { re } else { im };
                same(
                    &y,
                    &m,
                    &format!(
                        "{:?} {} {:?} {:?} outlet {} part {}",
                        mode, name, ins.s, ins.args, out, part
                    ),
                );
            }
        }
    }
}

const SIGNAL_COEFS: Ins = Ins {
    s: [1.0, 0.7, 0.45, -0.35],
    args: None,
};

#[test]
fn pd_complex_filters_with_signal_coefficients_match_the_reference() {
    for name in ["cpole~", "czero~", "czero_rev~"] {
        check_cfilt(name, SIGNAL_COEFS, &PD_MODES, true);
    }
}

#[test]
fn pd_complex_filters_with_argument_coefficients_match_the_reference() {
    for name in ["cpole~", "czero~", "czero_rev~"] {
        for args in [[0.5f32, 0.3], [-0.7, 0.2], [0.0, 0.0]] {
            let ins = Ins {
                s: [1.0, 0.7, 0.0, 0.0],
                args: Some(args),
            };
            check_cfilt(name, ins, &PD_MODES, true);
        }
    }
}

#[test]
fn pd_cpole_flushes_a_big_or_small_state_at_the_block_end() {
    // Tiny: the state stays near 1e-30 (PD_BIGORSMALL), flushed after every block. Big: |coef| > 1 grows past 2^64
    // within two blocks and is flushed there (without the flush it overflows to inf).
    for (s, args) in [(1e-30f32, [0.5f32, 0.3]), (1e-2, [1.5, 0.5])] {
        let ins = Ins {
            s: [s, s * 0.5, 0.0, 0.0],
            args: Some(args),
        };
        check_cfilt("cpole~", ins, &PD_MODES, true);
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_complex_filter_kernels() {
    for name in ["cpole~", "czero~", "czero_rev~"] {
        check_cfilt(name, SIGNAL_COEFS, &[CompatMode::Hvcc], false);
    }
}

/// noise~ -> dac~ left; noise~ -> `*~ s` -> `filt` inlet 0; `coef` = Some(c): noise~ -> `*~ c` -> inlet 1;
/// `filt` -> dac~ right.
fn rpatch(filt: &str, s: f32, coef: Option<f32>) -> String {
    let mut p = format!(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 noise~;\n#X obj 0 0 dac~;\n#X obj 0 0 {};\n\
         #X obj 0 0 *~ {};\n#X connect 0 0 1 0;\n#X connect 2 0 1 1;\n#X connect 0 0 3 0;\n#X connect 3 0 2 0;\n",
        filt, s
    );
    if let Some(c) = coef {
        p.push_str(&format!(
            "#X obj 0 0 *~ {};\n#X connect 0 0 4 0;\n#X connect 4 0 2 1;\n",
            c
        ));
    }
    p
}

/// Pd's sigrpole_perform (`last = last * coef + in`, block-end flush), sigrzero_perform (`in - last * coef`) and
/// sigrzero_rev_perform (`last - coef * in`).
fn rmodel(name: &str, x: &[f32], s: f32, coef: impl Fn(f32) -> f32) -> Vec<f32> {
    let mut last = 0f32;
    let mut o = Vec::new();
    for (k, v) in x.iter().enumerate() {
        let n = v * s;
        let c = coef(*v);
        let y = match name {
            "rpole~" => {
                last = last * c + n;
                if k % 64 == 63 && bigorsmall(last) {
                    let y = last;
                    last = 0.0;
                    y
                } else {
                    last
                }
            }
            "rzero~" => {
                let y = n - last * c;
                last = n;
                y
            }
            _ => {
                let y = last - c * n;
                last = n;
                y
            }
        };
        o.push(y);
    }
    o
}

#[test]
fn pd_real_filters_match_the_reference() {
    for mode in PD_MODES {
        for part in PARTS {
            for (filt, name, s, arg, sig) in [
                ("rpole~ 0.9", "rpole~", 1e-30f32, 0.9f32, None),
                ("rpole~ 2", "rpole~", 1e-2, 2.0, None),
                ("rpole~ -0.5", "rpole~", 1.0, -0.5, None),
                ("rpole~", "rpole~", 1.0, 0.0, None),
                ("rpole~", "rpole~", 1.0, 0.0, Some(0.95f32)),
                ("rzero~ 0.7", "rzero~", 1.0, 0.7, None),
                ("rzero~", "rzero~", 1.0, 0.0, None),
                ("rzero~", "rzero~", 1.0, 0.0, Some(-0.6)),
                ("rzero_rev~ 0.7", "rzero_rev~", 1.0, 0.7, None),
                ("rzero_rev~", "rzero_rev~", 1.0, 0.0, None),
                ("rzero_rev~", "rzero_rev~", 1.0, 0.0, Some(0.6)),
            ] {
                let (x, y) = run(&rpatch(filt, s, sig), mode, part);
                let m = rmodel(name, &x, s, |v| match sig {
                    Some(c) => v * c,
                    None => arg,
                });
                same(
                    &y,
                    &m,
                    &format!("{:?} {} s {} sig {:?} part {}", mode, filt, s, sig, part),
                );
            }
        }
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_rpole_kernel() {
    // hvcc's __hv_rpole_f: `b = a * -1`, `y = x - b * ym`, no block-end flush (a tiny input is never reset).
    for part in PARTS {
        let (x, y) = run(&rpatch("rpole~", 1e-30, Some(0.9)), CompatMode::Hvcc, part);
        let mut ym = 0f32;
        let m: Vec<f32> = x
            .iter()
            .map(|v| {
                let b = -(v * 0.9);
                ym = v * 1e-30 - b * ym;
                ym
            })
            .collect();
        same(&y, &m, &format!("hvcc rpole~ part {}", part));
    }
}
