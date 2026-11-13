//! Cycle 159 (w1-mtabrange, D5 / B-OP10 step 3 second half part 2, B88): `array sum` / `get` / `max` / `min`
//! (pure-data f009fd8d src/x_array.c:553-650, :778-840) over a table that a control `tabwrite` / `array set` writes
//! at run time in libpd / pdlang mode: read from the table's queue cells (`QE::CellRange` loops, `QE::CellAt` for
//! `get`; qsim.rs `QSim::pd_array_cells_q`). Run here through `desugar_gui` and `ControlPlan::build` on the queue's
//! reference machine and through the JIT of the ctx module (reference == JIT sample for sample). libpd.a's summation
//! order: harness/evidence/mtabrange-cycle159/x_array.dis. The renders against libpd:
//! harness/evidence/mtabrange-cycle159/RESULTS.md.
use super::*;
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

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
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

/// `body` with every `print` box replaced by `t f` (the JIT has no host print hook, `pdlang_host_print`) and the
/// `sig~` at `sig` fed from `src` outlet `outlet` (the line `#X connect SRC OUTLET SIG 0;` replaces the first one into
/// it).
fn jit_variant(body: &str, sig: usize, src: usize, outlet: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut done = false;
    let tail = format!(" {} 0;", sig);
    for l in body.lines() {
        if !done && l.starts_with("#X connect ") && l.ends_with(&tail) {
            lines.push(format!("#X connect {} {} {} 0;", src, outlet, sig));
            done = true;
        } else if l.starts_with("#X obj 0 0 print ") {
            lines.push("#X obj 0 0 t f;".to_string());
        } else {
            lines.push(l.to_string());
        }
    }
    assert!(done, "no connection into the sig~");
    lines.join("\n") + "\n"
}

/// Reference == JIT sample for sample for each (src, outlet) feeding the `sig~` at `sig` (one sample of delay is on
/// both sides: dac~ after sig~).
fn jit_matches(body: &str, sig: usize, srcs: &[(usize, usize)], m: CompatMode, n: usize) {
    for (src, outlet) in srcs {
        let b = jit_variant(body, sig, *src, *outlet);
        let r = ref_sig(&pt(&b, m), sig, n);
        let j = jit(&pt(&b, m), n);
        let rb: Vec<u32> = r.iter().map(|v| v.to_bits()).collect();
        let jb: Vec<u32> = j.iter().map(|v| v.to_bits()).collect();
        assert_eq!(jb, rb, "{:?}: sig~ from node {} outlet {}", m, src, outlet);
        assert!(r.iter().any(|v| *v != 0.0), "{:?}: silent", m);
    }
}

/// A metro counter `c` (10 ms): `tabwrite tt` stores `-1.5 c + 4` at point `c mod 8` (index inlet first), then
/// `array sum tt`, `array max tt 1 5` and `array min tt 2` run (right to left: min, max, sum). The sum feeds `sig~`
/// (node 18) -> `dac~`.
const METRO_RANGE: &str = "#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
    #X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n#X obj 0 0 mod 8;\n#X obj 0 0 * -1.5;\n#X obj 0 0 + 4;\n\
    #X obj 0 0 tabwrite tt;\n#X obj 0 0 t b b b;\n#X obj 0 0 array sum tt;\n#X obj 0 0 array max tt 1 5;\n\
    #X obj 0 0 array min tt 2;\n#X obj 0 0 print s;\n#X obj 0 0 print mx;\n#X obj 0 0 print mn;\n#X obj 0 0 r pin;\n\
    #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
    #X connect 5 2 6 0;\n#X connect 6 0 9 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
    #X connect 5 0 10 0;\n#X connect 10 2 11 0;\n#X connect 10 1 12 0;\n#X connect 10 0 13 0;\n\
    #X connect 11 0 14 0;\n#X connect 12 1 15 0;\n#X connect 12 0 15 0;\n#X connect 13 1 16 0;\n\
    #X connect 13 0 16 0;\n#X connect 11 0 18 0;\n#X connect 18 0 19 0;\n";

#[test]
fn sum_max_min_read_the_cells_a_metro_writes() {
    // The model: Pd's table after each tick, then libpd's sum and Pd's search (pd_array_sum / pd_array_extreme).
    let mut t = vec![0f32; 8];
    let mut want = Vec::new();
    for c in 0..20u32 {
        t[(c % 8) as usize] = c as f32 * -1.5 + 4.0;
        want.push(format!("s: {}", pd_array_sum(&t, 0, 8)));
        let (v, i) = pd_array_extreme(&t, 1, 5, true);
        want.push(format!("mx: {}", i));
        want.push(format!("mx: {}", v));
        let (v, i) = pd_array_extreme(&t, 2, 6, false);
        want.push(format!("mn: {}", i));
        want.push(format!("mn: {}", v));
    }
    for m in PD_MODES {
        let p = pt(METRO_RANGE, m);
        let got = qprints(&p, 9100);
        assert_eq!(got, want, "{:?}", m);
        let q = queue(&p);
        assert_eq!(q.mtabs.len(), 1, "{:?}", m);
        jit_matches(
            METRO_RANGE,
            18,
            &[(11, 0), (12, 0), (12, 1), (13, 0), (13, 1)],
            m,
            9600,
        );
    }
}

/// A metro counter `c`: `tabwrite tt` stores `0.75 c - 2` at point `c mod 12`; `c - 4` is the run-time onset of
/// `array max tt 0 5` (inlet 0, a float) and the run-time count of `array sum tt 2` (inlet 1, then a bang).
const RT_RANGE: &str = "#X obj 0 0 table tt 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
    #X obj 0 0 + 1;\n#X obj 0 0 t f f f;\n#X obj 0 0 mod 12;\n#X obj 0 0 * 0.75;\n#X obj 0 0 - 2;\n\
    #X obj 0 0 tabwrite tt;\n#X obj 0 0 - 4;\n#X obj 0 0 t b f f;\n#X obj 0 0 array max tt 0 5;\n\
    #X obj 0 0 array sum tt 2;\n#X obj 0 0 print mx;\n#X obj 0 0 print s;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n\
    #X obj 0 0 dac~;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
    #X connect 5 2 6 0;\n#X connect 6 0 9 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
    #X connect 5 0 10 0;\n#X connect 10 0 11 0;\n#X connect 11 2 12 0;\n#X connect 11 1 13 1;\n\
    #X connect 11 0 13 0;\n#X connect 12 1 14 0;\n#X connect 12 0 14 0;\n#X connect 13 0 15 0;\n\
    #X connect 13 0 17 0;\n#X connect 17 0 18 0;\n";

#[test]
fn a_run_time_onset_and_count_follow_array_rangeop_getrange() {
    // c - 4 runs from -4 (a negative onset: 0; a negative count: the rest) past the end (onset 12: no point, index
    // -1, value -1e30; a count cut at the end).
    let mut t = vec![0f32; 12];
    let mut want = Vec::new();
    for c in 0..20u32 {
        t[(c % 12) as usize] = c as f32 * 0.75 - 2.0;
        let x = c as f32 - 4.0;
        let (o, k) = pd_array_range(12, x, 5.0);
        let (v, i) = pd_array_extreme(&t, o, k, true);
        want.push(format!("mx: {}", i));
        want.push(format!("mx: {}", v));
        let (o, k) = pd_array_range(12, 2.0, x);
        want.push(format!("s: {}", pd_array_sum(&t, o, k)));
    }
    for m in PD_MODES {
        let p = pt(RT_RANGE, m);
        assert_eq!(qprints(&p, 9100), want, "{:?}", m);
        jit_matches(RT_RANGE, 17, &[(13, 0), (12, 0), (12, 1)], m, 9600);
    }
}

/// `array set tt` at load writes `VALS`; a metro counter `c mod 17` is the run-time count of `array sum tt 0` (inlet
/// 1, then a bang). The sum feeds `sig~` (node 12).
fn order_patch(vals: &str) -> String {
    format!(
        "#X obj 0 0 table tt 16;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 array set tt;\n\
         #X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 17;\n#X obj 0 0 t b f;\n\
         #X obj 0 0 array sum tt 0;\n#X obj 0 0 print s;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 5 1;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 1 9 1;\n#X connect 8 0 9 0;\n\
         #X connect 9 0 10 0;\n#X connect 9 0 12 0;\n#X connect 12 0 13 0;\n",
        vals
    )
}

#[test]
fn the_sum_keeps_libpds_vector_order() {
    // 2^60-sized points cancel in lane 0 (points 0 + 2), so lane 1 keeps the small points: k = 7 sums to 2.875, where
    // the sequential sum loses the 1 next to 2^60 (1.875). k <= 6 is in order from 0.0 (the small path).
    let vals = "1.15292e+18 1 -1.15292e+18 0.5 0.25 0.125 1 1.15292e+18 3 -1.15292e+18 5 7 0.0625 2 -4 0.5";
    let t: Vec<f32> = vals.split(' ').map(|s| s.parse::<f32>().unwrap()).collect();
    assert_eq!(pd_array_sum(&t, 0, 7), 2.875);
    let mut seq = 0f64;
    for v in &t[..7] {
        seq += *v as f64;
    }
    assert_eq!(seq as f32, 1.875, "the order changes the f32 result");
    let want: Vec<String> = (0..20usize)
        .map(|c| format!("s: {}", pd_array_sum(&t, 0, (c % 17).min(16))))
        .collect();
    for m in PD_MODES {
        let body = order_patch(vals);
        let got = qprints(&pt(&body, m), 9100);
        assert_eq!(got, want, "{:?}", m);
        assert_eq!(got[7], "s: 2.875", "{:?}", m);
        jit_matches(&body, 12, &[(9, 0)], m, 9600);
    }
}

#[test]
fn signed_zero_sums_follow_the_lane_start() {
    // All points -0: from -0.0 when the group count is 3 mod 4 (k = 12 .. 15: -0), else from 0.0 (+0).
    let vals = "-0 -0 -0 -0 -0 -0 -0 -0 -0 -0 -0 -0 -0 -0 -0 -0";
    let t = vec![-0.0f32; 16];
    for k in 0..=16usize {
        let s = pd_array_sum(&t, 0, k);
        let neg = (12..=15).contains(&k);
        assert_eq!(s.to_bits(), if neg { 0x8000_0000 } else { 0 }, "k = {}", k);
    }
    // The queue's reference machine prints the sign (`dac~` adds the signal to 0.0, so the JIT's output cannot show
    // it; the IR's lane start is the same select, `cell_range` in queue_gen.rs).
    let want: Vec<String> = (0..20usize)
        .map(|c| format!("s: {}", pd_array_sum(&t, 0, (c % 17).min(16))))
        .collect();
    assert_eq!(want[12], "s: -0");
    for m in PD_MODES {
        assert_eq!(qprints(&pt(&order_patch(vals), m), 9100), want, "{:?}", m);
    }
}

/// A metro counter `c`: `tabwrite tt` stores `2 c` at point `c mod 6`, then `array get tt 1 3` lists points 1 .. 3
/// (`unpack` -> `sig~` node 13).
const GET: &str = "#X obj 0 0 table tt 6;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
    #X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n#X obj 0 0 mod 6;\n#X obj 0 0 * 2;\n#X obj 0 0 tabwrite tt;\n\
    #X obj 0 0 array get tt 1 3;\n#X obj 0 0 print g;\n#X obj 0 0 r pin;\n#X obj 0 0 unpack f f f;\n#X obj 0 0 sig~;\n\
    #X obj 0 0 dac~;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
    #X connect 5 2 6 0;\n#X connect 6 0 8 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 5 0 9 0;\n\
    #X connect 9 0 10 0;\n#X connect 9 0 12 0;\n#X connect 12 2 13 0;\n#X connect 13 0 14 0;\n";

#[test]
fn array_get_lists_the_current_points() {
    let mut t = [0f32; 6];
    let mut want = Vec::new();
    for c in 0..20u32 {
        t[(c % 6) as usize] = c as f32 * 2.0;
        want.push(format!("g: {} {} {}", t[1], t[2], t[3]));
    }
    for m in PD_MODES {
        assert_eq!(qprints(&pt(GET, m), 9100), want, "{:?}", m);
        jit_matches(GET, 13, &[(12, 0), (12, 1), (12, 2)], m, 9600);
    }
}

#[test]
fn ties_keep_the_first_index() {
    // Points written (c mod 2) * 4 = 0, 4, 0, 4, ...: max finds index 1 (from onset 0), min from onset 1 finds 2.
    let body = METRO_RANGE
        .replace(
            "#X obj 0 0 * -1.5;\n#X obj 0 0 + 4;",
            "#X obj 0 0 mod 2;\n#X obj 0 0 * 4;",
        )
        .replace("array max tt 1 5", "array max tt")
        .replace("array min tt 2", "array min tt 1");
    for m in PD_MODES {
        let got = qprints(&pt(&body, m), 9100);
        // After tick 7 (all 8 points written): 0 4 0 4 ...: max 4 at index 1, min 0 at index 2.
        assert_eq!(
            &got[35..40],
            ["s: 16", "mx: 1", "mx: 4", "mn: 2", "mn: 0"],
            "{:?}: {:?}",
            m,
            got
        );
    }
}

/// A table `tt` a metro `tabwrite`s, with `more` boxes (from node 6) and `edges`.
fn written(more: &str, edges: &str) -> String {
    format!(
        "#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
         #X obj 0 0 tabwrite tt;\n#X obj 0 0 r pin;\n#X obj 0 0 print p;\n{}\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n{}",
        more, edges
    )
}

#[test]
fn each_unbuilt_shape_is_refused_by_name() {
    let cases: [(String, &str); 8] = [
        (
            written(
                "#X obj 0 0 array get tt;\n",
                "#X connect 3 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "`array get` with a run-time onset or count",
        ),
        (
            written(
                "#X obj 0 0 array get tt;\n#X msg 0 0 3;\n",
                "#X connect 1 0 8 0;\n#X connect 3 0 8 1;\n#X connect 8 0 7 0;\n",
            ),
            "`array get` with a run-time onset or count",
        ),
        (
            written(
                "#X obj 0 0 array get tt;\n",
                "#X connect 1 0 8 0;\n#X connect 8 0 7 0;\n",
            )
            .replace("table tt 8", "table tt 300"),
            "`array get` over table `tt`, written at run time, with a range of 300 points (more than the 255",
        ),
        (
            // Cycle 160 (w1-mtabsig): `tabread4~` over a written table is built. Cycle 161 (w1-mtabosc): `tabplay~`
            // too (slice0 eval/mtabosc_cycle161_tests.rs); a second writer `tabwrite~` keeps its refusal.
            written(
                "#X obj 0 0 tabwrite~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1;\n",
                "#X connect 10 0 8 0;\n",
            ),
            "`tabwrite~` (node 8) may write it (a second writer",
        ),
        (
            written(
                "#X obj 0 0 array size tt;\n#X msg 0 0 4;\n",
                "#X connect 1 0 9 0;\n#X connect 9 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "a float into `array size` (it resizes its table",
        ),
        (
            written(
                "#X obj 0 0 array sum tt;\n#X msg 0 0 symbol uu;\n",
                "#X connect 1 0 9 0;\n#X connect 9 0 8 2;\n#X connect 1 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "`array sum` with a connection into its table-name inlet 2",
        ),
        (
            written(
                "#X obj 0 0 array quantile tt;\n",
                "#X connect 1 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "`array quantile`",
        ),
        (
            written(
                "#X obj 0 0 array random tt;\n",
                "#X connect 1 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "`array random`",
        ),
    ];
    for m in PD_MODES {
        for (body, want) in &cases {
            let e = refusal(&pt(body, m));
            assert!(e.contains(want), "{:?}: want `{}` in `{}`", m, want, e);
        }
    }
}

#[test]
fn a_read_only_table_keeps_its_constant_results() {
    // Nothing writes `tt`: no queue cells for it and no loop (cycle 157's folded constants, section 49).
    let body = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 4 float 1;\n#A 0 1 2 3 4;\n\
                #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#X obj 0 0 loadbang;\n\
                #X obj 0 0 metro 10;\n#X obj 0 0 array sum tt;\n#X obj 0 0 print s;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    for m in PD_MODES {
        let p = pt(body, m);
        let q = queue(&p);
        assert!(q.mtabs.is_empty(), "{:?}", m);
        assert!(!format!("{:?}", q).contains("CellRange"), "{:?}", m);
        assert_eq!(qprints(&p, 1000)[0], "s: 10", "{:?}", m);
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    // hvcc has no `array`: the class stays refused there, over a written table (whose `tabwrite` hvcc's queue refuses
    // first, as on master) and over a read-only one.
    let e = refusal(&pt(METRO_RANGE, CompatMode::Hvcc));
    assert!(e.contains("`tabwrite` (node 9): is not lowered"), "{}", e);
    let body = "#X obj 0 0 table tt 4;\n#X obj 0 0 loadbang;\n#X obj 0 0 array sum tt;\n#X obj 0 0 print s;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let e = refusal(&pt(body, CompatMode::Hvcc));
    assert!(e.contains("`array`"), "{}", e);
}

#[test]
fn cell_range_value_clamps_as_the_ir() {
    let d = [1.0f32, 5.0, -2.0, 5.0];
    assert_eq!(cell_range_value(CellOp::Sum, &d, 1.0, 2.0), 3.0);
    // An onset past the end and a count past the rest are clamped (the IR's clamps).
    assert_eq!(cell_range_value(CellOp::Sum, &d, 9.0, 3.0), 0.0);
    assert_eq!(cell_range_value(CellOp::Sum, &d, 2.0, 9.0), 3.0);
    assert_eq!(cell_range_value(CellOp::MaxAt, &d, 0.0, 4.0), 1.0);
    assert_eq!(cell_range_value(CellOp::Max, &d, 0.0, 4.0), 5.0);
    assert_eq!(cell_range_value(CellOp::MinAt, &d, 0.0, 4.0), 2.0);
    assert_eq!(cell_range_value(CellOp::MinAt, &d, 4.0, 4.0), -1.0);
    assert_eq!(cell_range_value(CellOp::Min, &d, 4.0, 4.0), 1e30);
}
