//! Cycle 162 (w1-ctltr4, D5 / B-OP10 step 3, B88): Pd 0.56-5's control `tabread4 NAME` in libpd / pdlang mode
//! (pure-data f009fd8d src/d_array.c:855-889 `tabread4_float`, in the order of the `-ffast-math` libpd.a:
//! harness/evidence/ctltr4-cycle162/tabread4_float.dis), over a table nothing writes and over one a control `tabwrite`
//! / `array set` writes at run time (the queue cells of cycle 158). [`pd_tabread4`] is the scalar model; the reference
//! machine and the JIT of the ctx module are checked against it. hvcc mode keeps its refusal. The renders against
//! libpd: harness/evidence/ctltr4-cycle162/RESULTS.md.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
fn jit(p: &Patch, n: usize) -> Vec<f32> {
    use inkwell::context::Context;
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = crate::slice0::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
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
    let mut out = vec![0f32; 2 * 64];
    let mut l = Vec::with_capacity(n);
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
    }
    l.truncate(n);
    l
}

/// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
fn ref_sig(p: &Patch, node: usize, n: usize) -> Vec<f32> {
    let q = queue(p);
    let c = q
        .sig_cells
        .iter()
        .find(|(m, _)| *m == node)
        .map(|(_, c)| *c)
        .expect("a queue-driven sig~");
    q.run_cell(48000.0, n as u64, c).0
}

/// The C of `tabread4_float` as written, with no fast-math (the minus outside, `1.` double): the order the
/// libpd.a build does NOT use (a check that the order matters).
fn c_as_written(d: &[f32], f: f32) -> f32 {
    let n = f as i32;
    let i = n as usize;
    let frac = f - n as f32;
    let (a, b, c, dd) = (d[i - 1], d[i], d[i + 1], d[i + 2]);
    let cmb = c - b;
    let inner = ((dd - a - 3.0 * cmb) * frac + (dd + 2.0 * a - 3.0 * b)) as f64;
    (b as f64 + frac as f64 * (cmb as f64 - 0.1666667f32 as f64 * (1.0 - frac as f64) * inner))
        as f32
}

const T8: [f32; 8] = [0.5, -0.25, 1.75, 3.1, -2.2, 0.9, 4.25, -1.1];

/// DoD 2: the clamps: under 4 points 0; `f <= 1` point 1 (`-0`, `-inf`, a negative); `f >= n - 2` point `n - 2`
/// (exactly `n - 2`, `+inf`, 1e10); just inside each clamp the formula; NaN is NaN (Pd reads outside the array).
#[test]
fn the_clamps_are_pds() {
    for n in 0..4 {
        let d: Vec<f32> = (0..n).map(|i| i as f32 + 1.0).collect();
        for f in [-1.0, 0.0, 1.0, 1.5, 2.0, 100.0] {
            assert_eq!(
                pd_tabread4(&d, f).to_bits(),
                0f32.to_bits(),
                "{n} points at {f}"
            );
        }
    }
    for f in [1.0, 0.999, 0.0, -0.0, -3.0, -1e10, f32::NEG_INFINITY] {
        assert_eq!(pd_tabread4(&T8, f), T8[1], "at {f}");
    }
    // NaN passes both of Pd's clamps (unordered compares); Pd then reads `vec[INT_MIN]` (outside the array). Here the
    // point is clamped into the table and `frac` is NaN: the value is NaN.
    assert!(pd_tabread4(&T8, f32::NAN).is_nan());
    for f in [6.0, 6.5, 7.0, 100.0, 1e10, f32::INFINITY] {
        assert_eq!(pd_tabread4(&T8, f), T8[6], "at {f}");
    }
    // A point index: the formula at frac 0 is point i exactly.
    for (i, v) in T8.iter().enumerate().take(6).skip(2) {
        assert_eq!(pd_tabread4(&T8, i as f32), *v, "at {i}");
    }
    // Just inside: 1 + 2^-23 uses a b c d = points 0..3; 6 - 2^-21 uses points 4..7.
    let lo = f32::from_bits(1f32.to_bits() + 1);
    assert_ne!(pd_tabread4(&T8, lo), T8[1]);
    assert!((pd_tabread4(&T8, lo) - T8[1]).abs() < 1e-5);
    let hi = f32::from_bits(6f32.to_bits() - 1);
    assert!((pd_tabread4(&T8, hi) - T8[6]).abs() < 1e-4);
    // 4 points: only (1, 2) interpolates (points 0..3).
    let d4 = [1.0, 2.0, 4.0, 8.0];
    assert_eq!(pd_tabread4(&d4, 2.0), 4.0);
    assert_eq!(pd_tabread4(&d4, 1.5).to_bits(), 2.8125f32.to_bits());
}

/// DoD 2: the 4-point formula in libpd.a's order, pinned as bits: the values `tabread4 p162tb` outputs at each
/// metro tick of the p162b_rometro probe (index `(c % 31) * 0.37 - 1.3`), which render inf dB against libpd's
/// (harness/evidence/ctltr4-cycle162/RESULTS.md). The C as written (no fast-math) differs on some of them.
#[test]
fn the_formula_is_libpds_order() {
    const TB: [f32; 10] = [1.5, -0.75, 2.25, 0.125, -3.5, 2.9, 0.3, -1.25, 4.75, 0.6];
    let got: Vec<u32> = (0..31u32)
        .map(|c| pd_tabread4(&TB, idx(c, 31.0, 0.37, 1.3)).to_bits())
        .collect();
    assert_eq!(got, P162B_BITS.to_vec(), "{got:#x?}");
    // The order matters: over a sweep, the C as written differs from libpd.a's order somewhere.
    let differ = (0..5000)
        .map(|k| 1.0 + k as f32 * 0.001)
        .filter(|f| *f < 6.0)
        .filter(|f| pd_tabread4(&T8, *f).to_bits() != c_as_written(&T8, *f).to_bits())
        .count();
    assert!(
        differ > 0,
        "the C as written agrees everywhere: the pin does not test the order"
    );
}

const P162B_BITS: [u32; 31] = [
    0xbf400000, 0xbf400000, 0xbf400000, 0xbf400000, 0xbf400000, 0xbf400000, 0xbf400000, 0x3d1eeb80,
    0x3fa47d3c, 0x400f8890, 0x3fe7ef9d, 0x3f60d086, 0xbf0e4bf4, 0xc010b6ad, 0xc0577f38, 0xc0063000,
    0x3efe9a83, 0x40365375, 0x401e75f6, 0x3fa8adba, 0xbc1baad3, 0xbf74ba71, 0xbfab9453, 0xbcc55d09,
    0x401c8877, 0x409167e1, 0x40980000, 0x40980000, 0x40980000, 0x40980000, 0x40980000,
];

/// A metro counter `c` (10 ms) -> `% M` -> `* K` -> `- O` -> `tabread4 tt` (node 8) -> `sig~` (node 9) -> dac~; with
/// `write`, the counter first writes `c * 0.75 - 1.5` at point `c % 8` (`tabwrite tt`, node 14).
fn metro_r4(table: &str, write: bool, m: f32, k: f32, o: f32) -> String {
    let w = if write {
        "#X obj 0 0 % 8;\n#X obj 0 0 * 0.75;\n#X obj 0 0 - 1.5;\n#X obj 0 0 tabwrite tt;\n\
         #X connect 4 2 11 0;\n#X connect 11 0 14 1;\n#X connect 4 1 12 0;\n#X connect 12 0 13 0;\n\
         #X connect 13 0 14 0;\n"
    } else {
        ""
    };
    format!(
        "{table}\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 t f f f;\n\
         #X obj 0 0 % {m};\n#X obj 0 0 * {k};\n#X obj 0 0 - {o};\n#X obj 0 0 tabread4 tt;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n{w}#X obj 0 0 + 1;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n\
         #X connect 3 0 {pl} 0;\n#X connect {pl} 0 3 1;\n",
        pl = if write { 15 } else { 11 }
    )
}

const ARR8: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 8 float 1;\n\
                    #A 0 0.5 -0.25 1.75 3.1 -2.2 0.9 4.25 -1.1;\n#X coords 0 1 8 -1 200 140 1 0 0;\n\
                    #X restore 0 0 graph;";

/// The counter's index at tick `c`, as the patch's f32 binops compute it.
fn idx(c: u32, m: f32, k: f32, o: f32) -> f32 {
    (c as f32 % m) * k - o
}

/// DoD 1-2: a read-only table at a run-time index: the reference machine and the JIT both hold Pd's value
/// ([`pd_tabread4`]) after every metro tick, indices below 1, inside and past `n - 2`.
#[test]
fn a_read_only_table_at_a_run_time_index() {
    let (m, k, o) = (23.0, 0.37, 1.3);
    for mode in PD_MODES {
        let p = pt(&metro_r4(ARR8, false, m, k, o), mode);
        let n = 480 * 22 + 1;
        let r = ref_sig(&p, 9, n);
        let j = jit(&p, n);
        for c in 0..22u32 {
            let s = (c * 480) as usize + 240;
            let want = pd_tabread4(&T8, idx(c, m, k, o));
            assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
            assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
        }
    }
}

/// DoD 1-2: a table a control `tabwrite` writes at run time (its queue cells): after each write the reader sees the
/// new points, in the reference machine and the JIT.
#[test]
fn a_written_table_at_a_run_time_index() {
    let (m, k, o) = (17.0, 0.43, 0.7);
    for mode in PD_MODES {
        let p = pt(&metro_r4(ARR8, true, m, k, o), mode);
        let n = 480 * 20 + 1;
        let r = ref_sig(&p, 9, n);
        let j = jit(&p, n);
        let mut d = T8;
        for c in 0..20u32 {
            // `t f f f`: the right outlet first (the index), then the value, then the reader.
            d[(c % 8) as usize] = c as f32 * 0.75 - 1.5;
            let s = (c * 480) as usize + 240;
            let want = pd_tabread4(&d, idx(c, m, k, o));
            assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
            assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
        }
    }
}

/// DoD 2: a table under 4 points outputs 0, read-only or written; a reader of a 3-point `table` builds.
#[test]
fn a_table_under_four_points_outputs_zero() {
    let t3 = "#X obj 0 0 table tt 3;";
    for mode in PD_MODES {
        for write in [false, true] {
            let p = pt(&metro_r4(t3, write, 5.0, 0.7, 0.2), mode);
            let j = jit(&p, 480 * 6);
            assert!(j.iter().all(|v| v.to_bits() == 0), "{mode:?} write={write}");
        }
    }
}

/// DoD 2: hvcc mode keeps its refusal of the control `tabread4` (hvcc has none), with its old text (the same on
/// master b63cd4d7: harness/evidence/ctltr4-cycle162/logs/parent-tests.log): a metro-driven reader and a
/// loadbang-only one.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let lb = "#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X msg 0 0 2.5;\n#X obj 0 0 tabread4 tt;\n\
              #X obj 0 0 print rd;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let got: Vec<String> = [metro_r4(ARR8, false, 23.0, 0.37, 1.3), lb.to_string()]
        .iter()
        .map(|b| match build(&pt(b, CompatMode::Hvcc)) {
            Err(e) => e,
            Ok(_) => "lowers".to_string(),
        })
        .collect();
    assert_eq!(got, HVCC_TEXTS.to_vec(), "{got:#?}");
}

const HVCC_TEXTS: [&str; 2] = [
    "control: `metro` (node 2): a periodic / runtime-timed control object is outside the static loadbang schedule; \
     the run-time control queue refuses it: control: `tabread4` (node 8): is not lowered by the run-time control \
     queue (cycle 46)",
    "control: `tabread4` (node 3): is not a supported control target",
];
