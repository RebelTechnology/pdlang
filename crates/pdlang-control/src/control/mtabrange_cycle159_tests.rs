//! Cycle 159 (w1-mtabrange, D5 / B-OP10 step 3 second half part 2, B88): `array sum` / `get` / `max` / `min`
//! (pure-data f009fd8d src/x_array.c:553-650, :778-840) over a table that a control `tabwrite` / `array set` writes
//! at run time in libpd / pdlang mode: read from the table's queue cells (`QE::CellRange` loops, `QE::CellAt` for
//! `get`; qsim.rs `QSim::pd_array_cells_q`). Run here through `desugar_gui` and `ControlPlan::build` on the queue's
//! reference machine and through the JIT of the ctx module (reference == JIT sample for sample). libpd.a's summation
//! order: 35ea9b65:harness/evidence/mtabrange-cycle159/x_array.dis. The renders against libpd:
//! 35ea9b65:harness/evidence/mtabrange-cycle159/RESULTS.md.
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
    let cases: [(String, &str); 6] = [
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
            // too (lower eval/mtabosc_cycle161_tests.rs); a second writer `tabwrite~` keeps its refusal.
            written(
                "#X obj 0 0 tabwrite~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1;\n",
                "#X connect 10 0 8 0;\n",
            ),
            "`tabwrite~` (node 8) may write it (a second writer",
        ),
        (
            // Cycle 166 (w1-arrsize): a constant resize is lowered (arrsize_cycle166_tests.rs); a run-time one is not.
            written(
                "#X obj 0 0 array size tt;\n",
                "#X connect 6 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "a float into `array size` that may not be a finite compile-time constant",
        ),
        (
            written(
                "#X obj 0 0 array sum tt;\n#X msg 0 0 symbol uu;\n",
                "#X connect 1 0 9 0;\n#X connect 9 0 8 2;\n#X connect 1 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            // A constant `symbol` into the name inlet re-targets the box (arrname_tests.rs); one naming no table of
            // the patch is refused.
            "`array sum` with a `symbol` naming `uu`, no table of the patch, into its table-name inlet 2",
        ),
        // Cycle 163 (w1-arrq): `array quantile` / `array random` over a written table are lowered
        // (arrq_cycle163_tests.rs).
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
    // hvcc has no `array`: the class stays refused there, over a written table (the control `tabwrite` of which the
    // queue now lowers, so the `array` is the first refusal) and over a read-only one.
    let e = refusal(&pt(METRO_RANGE, CompatMode::Hvcc));
    assert!(e.contains("`array` (node 11): is not lowered"), "{}", e);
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
