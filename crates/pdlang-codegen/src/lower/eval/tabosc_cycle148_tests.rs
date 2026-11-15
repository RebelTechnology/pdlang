//! Cycle 148 (w1-tabosc, D5 step 2b): the pd-mode `tabosc4~` through the JIT of the ctx module in both pd modes
//! against the scalar model `tabosc_ref_tick` (d_osc.c's perform as libpd.a computes it, a tick at a time); wrong
//! variants (the interpolation's outer stage in f32, no tick-end renormalisation) that must differ; Pd's table-size
//! rule; the float frequency inlet; the refusals; hvcc mode unchanged.
use super::tabsig::*;
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const TICKS: usize = 8;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(text: &str, mode: pdparse::CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).map(|_| ())
}

/// Both dac~ channels of `text` in `mode` over `TICKS` ticks, one 64-sample process call each (48 kHz).
fn run(text: &str, mode: pdparse::CompatMode) -> (Vec<f32>, Vec<f32>) {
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
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for _ in 0..TICKS {
        let mut out = vec![0f32; 2 * 64];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

/// An `#X array t <n>` holding `vals`.
fn array(n: usize, vals: &[f32]) -> String {
    let v: Vec<String> = vals.iter().map(|f| format!("{}", f)).collect();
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

/// `tabosc4~ t` (dac~ left) at the frequency `phasor~ 3 -> *~ <span> -> -~ <off>` (also dac~ right).
fn swept(n: usize, span: f32, off: f32) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 *~ {span};\n#X obj 0 0 -~ {off};\n\
         #X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 4 1;\n",
        array(n, &vals(n))
    )
}

/// The model over `TICKS` ticks of the frequency `input`; `f32_outer` / `no_wrap` are the wrong variants.
fn model(data: &[f32], input: &[f32], f32_outer: bool, no_wrap: bool) -> Vec<f32> {
    let xconv = 1.0f32 / 48000.0f32;
    let mut out = Vec::new();
    if f32_outer || no_wrap {
        // The wrong variants, sample by sample.
        let np = tabosc_npoints(data.len()).expect("a valid table") as f32;
        let mut dphase = 1572864.0f64;
        let conv = np * xconv;
        for &f in input {
            let bits = dphase.to_bits();
            let idx = ((bits >> 32) as i32 & (np as i32 - 1)) as usize;
            let frac =
                (f64::from_bits((bits & 0xffff_ffff) | 0x4138_0000_0000_0000) - 1572864.0) as f32;
            dphase += (f * conv) as f64;
            let (a, b, c, d) = (data[idx], data[idx + 1], data[idx + 2], data[idx + 3]);
            let cmb = c - b;
            let t = ((a - d) + cmb * 3.0) * frac - (a + a) + (b * 3.0 - d);
            out.push(if f32_outer {
                (t * ((1.0 - frac) * f32::from_bits(0x3e2a_aaab)) + cmb) * frac + b
            } else {
                let kk = (1.0 - frac as f64) * f64::from_bits(0x3fc5_5555_a000_0000);
                (((t as f64) * kk + cmb as f64) * frac as f64 + b as f64) as f32
            });
        }
        return out;
    }
    let mut xph = 0.0f64;
    for k in 0..TICKS {
        let blk: [f32; 64] = input[k * 64..(k + 1) * 64].try_into().unwrap();
        out.extend_from_slice(&tabosc_ref_tick(data, xconv, &mut xph, &blk));
    }
    out
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// The JIT equals the model bit for bit over 2^k + 3 tables at swept frequencies (negative, above Nyquist and fast
/// enough that only Pd's tick-end renormalisation keeps the phase in range); the wrong variants differ.
#[test]
fn tabosc_jit_equals_pd_model() {
    let cases: [(usize, f32, f32); 4] = [
        (35, 60000.0, 25000.0),
        (67, 3000.0, -200.0),
        (4, 9000.0, 4000.0),
        (1027, 4.0e6, 2.0e6),
    ];
    let mut wrong = [false; 2];
    for mode in MODES {
        for (n, span, off) in cases {
            let (l, r) = run(&swept(n, span, off), mode);
            let data = vals(n);
            assert_eq!(
                bits(&l),
                bits(&model(&data, &r, false, false)),
                "{mode:?} n {n} span {span}"
            );
            assert!(l.iter().any(|v| *v != 0.0), "{mode:?} n {n}: silent");
            wrong[0] |= bits(&model(&data, &r, true, false)) != bits(&l);
            wrong[1] |= bits(&model(&data, &r, false, true)) != bits(&l);
        }
    }
    assert!(wrong[0], "the f32 outer stage is never distinguished");
    assert!(
        wrong[1],
        "the missing renormalisation is never distinguished"
    );
}

/// Pd's size rule (tabosc4_tilde_set with d_ugen.c's ilog2): `p - 3` must be a power of two; else the output is zero.
#[test]
fn tabosc_size_rule() {
    let want: [(usize, Option<u32>); 11] = [
        (0, None),
        (2, None),
        (3, None),
        (4, Some(1)),
        (5, Some(2)),
        (6, None),
        (7, Some(4)),
        (11, Some(8)),
        (35, Some(32)),
        (100, None),
        (1048579, Some(1 << 20)),
    ];
    for (p, np) in want {
        assert_eq!(tabosc_npoints(p), np, "{p} points");
    }
    for mode in MODES {
        for n in [3usize, 6, 100] {
            let (l, _) = run(&swept(n, 3000.0, 0.0), mode);
            assert!(
                l.iter().all(|v| v.to_bits() == 0),
                "{mode:?} {n} points must be zeros"
            );
        }
    }
}

/// A float into inlet 0 (a loadbang message) is Pd's scalar frequency: the same output as that constant signal.
#[test]
fn tabosc_float_frequency_is_the_scalar() {
    let n = 19;
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1234.5;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
         {}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        array(n, &vals(n))
    );
    for mode in MODES {
        let (l, _) = run(&text, mode);
        let input = vec![1234.5f32; TICKS * 64];
        assert_eq!(
            bits(&l),
            bits(&model(&vals(n), &input, false, false)),
            "{mode:?}"
        );
    }
    // Unconnected: frequency 0, the phase stays at 0: b + 0 = tab[1].
    let bare = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n",
        array(n, &vals(n))
    );
    for mode in MODES {
        let (l, _) = run(&bare, mode);
        assert!(
            l.iter().all(|v| v.to_bits() == vals(n)[1].to_bits()),
            "{mode:?}"
        );
    }
}

/// The unmodelled cases are refused with a named reason (TABSIG_REFUSAL's prefix); hvcc mode keeps its text.
#[test]
fn tabosc_refusals_and_hvcc() {
    let arr = array(35, &vals(35));
    let head = "#N canvas 0 0 1 1 10;\n";
    let cases: [(String, &str); 4] = [
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 set u;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
                 {arr}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
            ),
            "tabosc4_tilde_set",
        ),
        (
            format!("{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabosc4~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"),
            "names no table",
        ),
        (
            format!(
                "{head}#X obj 0 0 loadbang;\n#X msg 0 0 300;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
                 #X obj 0 0 metro 10;\n#X obj 0 0 phasor~ 5;\n#X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 35;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n\
                 #X connect 4 0 6 0;\n#X connect 5 0 6 0;\n"
            ),
            "Pd runs the writer before its reader",
        ),
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 table t 35;\n\
                 #X obj 0 0 table t 35;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ),
            "2 tables are named",
        ),
    ];
    for mode in MODES {
        // Cycle 151 (w1-taboscphase): a float into the phase inlet (Pd's tabosc4_tilde_ft1) now lowers in both pd
        // modes (eval/taboscphase_cycle151_tests.rs); it was refused here as "phase inlet".
        let phase = format!(
            "{head}#X obj 0 0 loadbang;\n#X msg 0 0 0.25;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 sig~ 100;\n{arr}#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 4 0 2 0;\n\
             #X connect 2 0 3 0;\n"
        );
        build(&phase, mode).unwrap_or_else(|e| panic!("{mode:?} phase inlet lowers: {e}"));
        for (text, why) in &cases {
            let e = build(text, mode).expect_err("refused");
            if *why == "tabosc4_tilde_set" {
                // The static schedule refuses the `set` symbol before lower sees it (its own text).
                assert!(
                    e.contains("symbol atom `set`") || e.contains(why),
                    "{mode:?}: {e}"
                );
                continue;
            }
            if *why == "Pd runs the writer before its reader" {
                // Cycle 152 (w1-taboscwritten): a float frequency over a written table now lowers readers first; this
                // patch is writer first in Pd's order (the tabosc4~ created before the writer's source), so the
                // writer names it (cycle 147's B112 (a) text; it was refused as "a table a `tabwrite~` writes").
                assert!(
                    e.contains(why) && e.contains("backlog B112 (a)"),
                    "{mode:?}: {e}"
                );
                continue;
            }
            assert!(
                e.contains(TABSIG_REFUSAL) && e.contains(why),
                "{mode:?} {why}: {e}"
            );
            assert!(e.contains("`tabosc4~`"), "{mode:?} {why}: {e}");
        }
        // On the run-time queue (a host receive drives it) the queue names the edge it does not drive.
        let q = format!(
            "{head}#X obj 0 0 r pin;\n#X msg 0 0 set u;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
             {arr}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        );
        let e = build(&q, mode).expect_err("refused");
        assert!(
            e.contains("a control edge into a signal object the queue does not drive")
                && e.contains("`tabosc4~`"),
            "{mode:?} queue set: {e}"
        );
    }
    // hvcc mode: still refused (the walk's text, unchanged from a09d6007: harness/evidence/tabosc-cycle148/compile.txt).
    let e = build(&swept(35, 100.0, 0.0), pdparse::CompatMode::Hvcc).expect_err("hvcc refuses");
    assert!(e.contains("driven by `tabosc4~`"), "{e}");
}

/// A `tabwrite~`-written table (readers first: the reader's source created last) is read from the run-time slot:
/// the reader sees the tick's writes from the next tick on.
#[test]
fn tabosc_reads_a_written_table() {
    // table t 35, recorded from `phasor~ 700` by a loadbang bang; tabosc4~ at `sig~ 900` (created last).
    let text = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 700;\n#X obj 0 0 tabwrite~ t;\n\
                #X obj 0 0 table t 35;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 900;\n\
                #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 1 0 5 1;\n#X connect 6 0 4 0;\n\
                #X connect 4 0 5 0;\n";
    for mode in MODES {
        let (l, r) = run(text, mode);
        // Tick 0 reads the empty table; the writer records 35 points in tick 0 (phasor~ 700's first 35 samples).
        let mut t = vec![0f32; 35];
        let mut ph = Some(0i64);
        let mut xph = 0.0f64;
        let mut want = Vec::new();
        for k in 0..TICKS {
            let blk: [f32; 64] = r[k * 64..(k + 1) * 64].try_into().unwrap();
            want.extend_from_slice(&tabosc_ref_tick(&t, 1.0 / 48000.0, &mut xph, &[900.0; 64]));
            tabw_ref_tick(&mut t, &mut ph, &blk);
        }
        assert_eq!(bits(&l), bits(&want), "{mode:?}");
        assert!(
            l[..64].iter().all(|v| *v == 0.0) && l[64..].iter().any(|v| *v != 0.0),
            "{mode:?}"
        );
    }
}
