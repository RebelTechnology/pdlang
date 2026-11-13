//! Cycle 163 (w1-arrq, D5 / B-OP10 step 3): Pd 0.56-5's `array quantile NAME` and `array random NAME` in libpd /
//! pdlang mode (pure-data f009fd8d src/x_array.c:687-756; libpd.a's x_array.o in the same order as the C:
//! harness/evidence/arrq-cycle163/x_array.dis), over a table nothing writes (a copy in queue cells) and over one a
//! control `tabwrite` / `array set` writes at run time (the queue cells of cycle 158). [`pd_array_quantile`] and
//! [`pd_array_random_step`] are the scalar models; the reference machine and the JIT of the ctx module are checked
//! against them and against libpd's own traces (pinned below from the p163 probes,
//! harness/evidence/arrq-cycle163/RESULTS.md). hvcc mode keeps its refusal.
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

/// The values the queue plan prints on its reference machine (48 kHz, `samples`), as `label: atoms`.
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    queue(p)
        .run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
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

const TA: [f32; 10] = [1.0, 0.0, -2.0, 3.0, 0.5, 0.0, 4.0, -1.0, 2.0, 1.0];

fn arr(name: &str, d: &[f32]) -> String {
    let v: Vec<String> = d.iter().map(|x| format!("{}", x)).collect();
    format!(
        "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {name} {n} float 1;\n#A 0 {v};\n\
         #X coords 0 1 {n} -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
        n = d.len(),
        v = v.join(" ")
    )
}

/// DoD 2: the quantile walk: the sum of the positive points (NaN is not positive), times f; the first `k - 1` points
/// walked, a positive one subtracted, stopping at a sum below 0; the index relative to the onset.
#[test]
fn the_quantile_walk_is_pds() {
    // Positive points sum to 11.5.
    let q = |f: f32| pd_array_quantile(&TA, 0, 10, f);
    assert_eq!(q(0.0), 0.0, "point 0 is positive: 0 - 1 < 0");
    assert_eq!(q(-0.5), 0.0, "a negative f stops at once");
    assert_eq!(q(0.5), 6.0, "5.75 - 1 - 3 - 0.5 = 1.25, - 4 < 0 at point 6");
    assert_eq!(q(1.0), 9.0, "the walk never goes below 0: k - 1");
    assert_eq!(q(2.0), 9.0);
    assert_eq!(q(1e30), 9.0);
    assert_eq!(q(f32::NAN), 9.0, "a NaN sum is never below 0");
    // Point 0 of the table is 0: f = 0 walks past it and stops at point 1 (p163b_qedges in Pd: 1).
    let tb = [0.0, 2.0, 0.0, 1.0, 3.0, 0.0, 0.25, 1.5];
    assert_eq!(pd_array_quantile(&tb, 0, 8, 0.0), 1.0);
    // Onset 2, count 5 (-2 3 0.5 0 4): sum 7.5; f 0.5 -> 3.75 - 3 - 0.5 = 0.25, at point 6 (index 4 of the range)
    // the walk ends (k - 1 = 4).
    assert_eq!(pd_array_quantile(&TA, 2, 5, 0.5), 4.0);
    assert_eq!(pd_array_quantile(&TA, 2, 5, 0.3), 1.0);
    // All zero / all negative: the sum is 0 (or -0 for a negative f): k - 1.
    assert_eq!(pd_array_quantile(&[0.0; 6], 0, 6, 0.5), 5.0);
    assert_eq!(
        pd_array_quantile(&[-1.0, -2.0, -0.5, -3.0], 0, 4, -1.0),
        3.0
    );
    // k <= 1: 0.
    assert_eq!(pd_array_quantile(&TA, 3, 1, 0.5), 0.0);
    assert_eq!(pd_array_quantile(&TA, 10, 0, 0.5), 0.0);
    // The sum is in double: 2^24 + 1 positive points of 1 are exact there (a float sum would stick at 2^24).
    let big = vec![1.0f32; (1 << 24) + 2];
    let f = (((1u32 << 24) + 1) as f64 / big.len() as f64) as f32;
    assert_eq!(pd_array_quantile(&big, 0, big.len(), f), (1 << 24) as f32);
}

/// The inverse of `a` modulo 2^32 (odd `a`), by Newton's iteration.
fn inv32(a: u32) -> u32 {
    let mut x = a;
    for _ in 0..5 {
        x = x.wrapping_mul(2u32.wrapping_sub(a.wrapping_mul(x)));
    }
    x
}

/// DoD 2: the draw: `array random`'s own seed sequence (not `random`'s), the state step, the f rounded to f32 (1.0
/// for a state near 2^32), and the `seed` conversion.
#[test]
fn the_random_step_is_pds() {
    let s0 = 584_926_371u32
        .wrapping_mul(435_898_247)
        .wrapping_add(938_284_287);
    assert_eq!(pd_array_random_init_state(0), s0);
    assert_eq!(
        pd_array_random_init_state(1),
        s0.wrapping_mul(435_898_247).wrapping_add(938_284_287)
    );
    assert_ne!(pd_array_random_init_state(0), pd_random_init_state(0));
    // No 0x7fffffff mask (`random`'s makeseed has one).
    assert!((0..8).any(|k| pd_array_random_init_state(k) > 0x7fff_ffff));
    let (s, f) = pd_array_random_step(7);
    assert_eq!(s, 7u32.wrapping_mul(472_940_017).wrapping_add(832_416_023));
    assert_eq!(f, (s as f64 / 4_294_967_296.0) as f32);
    // The state before 0xffffffff: f rounds up to 1.0 (as libpd's cvtsd2ss).
    let pre = (0xffff_ffffu32.wrapping_sub(832_416_023)).wrapping_mul(inv32(472_940_017));
    let (s, f) = pd_array_random_step(pre);
    assert_eq!(s, 0xffff_ffff);
    assert_eq!(f, 1.0);
    // `seed -3` keeps the low 32 bits.
    assert_eq!(pd_random_seed_of(-3.0), 4_294_967_293);
}

/// p163b_qedges: eight constant fs into one quantile at load, right to left; libpd's trace.
fn qedges() -> String {
    format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b b b b;\n#X msg 0 0 0;\n#X msg 0 0 1;\n#X msg 0 0 -0.5;\n\
         #X msg 0 0 1.5;\n#X msg 0 0 0.5;\n#X msg 0 0 0.999;\n#X msg 0 0 1e+30;\n#X msg 0 0 0.0001;\n\
         #X obj 0 0 array quantile tb;\n#X obj 0 0 print qe;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 4 0;\n#X connect 2 2 5 0;\n#X connect 2 3 6 0;\n#X connect 2 4 7 0;\n#X connect 2 5 8 0;\n\
         #X connect 2 6 9 0;\n#X connect 2 7 10 0;\n#X connect 3 0 11 0;\n#X connect 4 0 11 0;\n\
         #X connect 5 0 11 0;\n#X connect 6 0 11 0;\n#X connect 7 0 11 0;\n#X connect 8 0 11 0;\n\
         #X connect 9 0 11 0;\n#X connect 10 0 11 0;\n#X connect 11 0 12 0;\n",
        arr("tb", &[0.0, 2.0, 0.0, 1.0, 3.0, 0.0, 0.25, 1.5])
    )
}

/// DoD 1-2: `array quantile` at constant fs prints what libpd prints (p163b_qedges' trace).
#[test]
fn a_quantile_prints_libpds_values() {
    for mode in PD_MODES {
        let got = qprints(&pt(&qedges(), mode), 64);
        let want = [
            "qe: 1", "qe: 7", "qe: 7", "qe: 4", "qe: 7", "qe: 0", "qe: 7", "qe: 1",
        ];
        assert_eq!(got, want, "{mode:?}");
    }
}

/// p163g_rtwo: a metro bangs two `array random` boxes and a `random` between them (file order: array random rank 0,
/// random rank 0, array random rank 1 with onset 1 count 4).
fn rtwo() -> String {
    format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 t b b b;\n#X obj 0 0 array random tg;\n\
         #X obj 0 0 random 1000;\n#X obj 0 0 array random tg 1 4;\n#X obj 0 0 print rA;\n#X obj 0 0 print rr;\n\
         #X obj 0 0 print rB;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 2 6 0;\n#X connect 3 1 5 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 7 0;\n#X connect 5 0 8 0;\n#X connect 6 0 9 0;\n",
        arr("tg", &[2.0, 0.5, 1.0, 3.0, 0.25, 1.0])
    )
}

/// DoD 1-2: two `array random` boxes draw from their own creation-order seeds, apart from `random`'s: the first
/// four ticks of libpd's p163g_rtwo trace.
#[test]
fn two_array_randoms_draw_libpds_sequence() {
    for mode in PD_MODES {
        let got = qprints(&pt(&rtwo(), mode), 480 * 3 + 1);
        let want = [
            "rB: 1", "rr: 743", "rA: 3", "rB: 0", "rr: 560", "rA: 3", "rB: 2", "rr: 761", "rA: 4",
            "rB: 2", "rr: 481", "rA: 3",
        ];
        assert_eq!(got, want, "{mode:?}");
    }
}

/// DoD 1-2: a `seed` message, then draws, then `seed -3` at tick 40: libpd's p163f_rseed trace around it.
#[test]
fn a_seed_message_sets_the_state() {
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 seed 12345;\n#X obj 0 0 metro 10;\n\
         #X obj 0 0 array random tf;\n#X obj 0 0 print r;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 sel 40;\n\
         #X msg 0 0 seed -3;\n#X obj 0 0 t b b;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 5 0;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 11 0;\n#X connect 11 1 7 0;\n#X connect 11 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 7 1;\n#X connect 7 0 9 0;\n\
         #X connect 9 0 10 0;\n#X connect 10 0 5 0;\n",
        arr("tf", &[1.0, 2.0, 3.0, 4.0, 0.0, -1.0, 5.0, 0.5])
    );
    for mode in PD_MODES {
        let got = qprints(&pt(&body, mode), 480 * 42 + 1);
        assert_eq!(&got[..3], ["r: 3", "r: 6", "r: 6"], "{mode:?}");
        assert_eq!(
            &got[38..43],
            ["r: 2", "r: 6", "r: 6", "r: 3", "r: 6"],
            "{mode:?}"
        );
    }
}

/// DoD 1-2: a metro-driven f (below 0, 0, inside, about 1, above) into a quantile over a read-only table: the
/// reference machine and the JIT both hold [`pd_array_quantile`]'s index after every tick.
#[test]
fn a_run_time_quantile_in_the_reference_machine_and_the_jit() {
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 % 16;\n\
         #X obj 0 0 / 10;\n#X obj 0 0 - 0.2;\n#X obj 0 0 array quantile ta;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n",
        arr("ta", &TA)
    );
    for mode in PD_MODES {
        let p = pt(&body, mode);
        let n = 480 * 18 + 1;
        let r = ref_sig(&p, 9, n);
        let j = jit(&p, n);
        for c in 0..18u32 {
            let s = (c * 480) as usize + 240;
            let f = (c % 16) as f32 / 10.0 - 0.2;
            let want = pd_array_quantile(&TA, 0, 10, f);
            assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
            assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
        }
    }
}

/// DoD 1-2: `array random` over a table a control `tabwrite` writes, with a float (the onset) into its left inlet
/// and a count into inlet 1, in the reference machine and the JIT: each tick the state steps once and the walk reads
/// the cells as written.
#[test]
fn a_random_over_a_written_table_in_the_reference_machine_and_the_jit() {
    // c: `t f f f f`: the write index (c % 6), the written value (c % 4 - 1), the count (c % 5 + 1), the onset
    // (c % 7 - 2) into `array random tw` (node 15) -> sig~ (16) -> dac~.
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f f f;\n\
         #X obj 0 0 % 6;\n#X obj 0 0 % 4;\n#X obj 0 0 - 1;\n#X obj 0 0 tabwrite tw;\n#X obj 0 0 % 5;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 % 7;\n#X obj 0 0 - 2;\n#X obj 0 0 print x;\n#X obj 0 0 array random tw;\n\
         #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 3 6 0;\n#X connect 6 0 9 1;\n#X connect 5 2 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 5 1 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 15 1;\n#X connect 5 0 12 0;\n\
         #X connect 12 0 13 0;\n#X connect 13 0 15 0;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n",
        arr("tw", &[1.0, 0.5, 2.0, 0.0, 3.0, 1.0])
    );
    for mode in PD_MODES {
        let p = pt(&body, mode);
        let n = 480 * 16 + 1;
        let r = ref_sig(&p, 16, n);
        let j = jit(&p, n);
        let mut d = [1.0f32, 0.5, 2.0, 0.0, 3.0, 1.0];
        let mut st = pd_array_random_init_state(0);
        for c in 0..16u32 {
            d[(c % 6) as usize] = (c % 4) as f32 - 1.0;
            let (o, k) = pd_array_range(6, (c % 7) as f32 - 2.0, (c % 5 + 1) as f32);
            let (s2, f) = pd_array_random_step(st);
            st = s2;
            let want = pd_array_quantile(&d, o, k, f);
            let s = (c * 480) as usize + 240;
            assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
            assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
        }
    }
}

/// DoD 2: hvcc mode keeps the `array` class refused.
#[test]
fn hvcc_mode_still_refuses() {
    for body in [qedges(), rtwo()] {
        let p = pt(&body, CompatMode::Hvcc);
        assert!(build(&p).is_err(), "hvcc mode lowered: {body}");
    }
}
