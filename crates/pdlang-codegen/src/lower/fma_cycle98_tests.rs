//! Cycle 98 (w2-fma, B-OP7): `FmaPlan` replays hvcc's `reduce` before it counts a `*~`'s outlet connections (quotes
//! `35ea9b65:harness/evidence/fma-cycle98/hvcc_quotes98.txt` FM01-FM10; the C hvcc generates for each probe is measured in
//! `hvcc_c98.txt`, probes in `crates/pdlang-codegen/testdata/fma-cycle98/probes/`):
//!
//! * a binop with no outlet connection when its reduce comes is removed with its connections, so a dead `*~` leaf beside a
//!   live `+~` does not stop the fusion, a dead chain keeps the members reduced before their consumer was removed, and a
//!   `snapshot~` (kept, scheduled) keeps its connection;
//! * an identity binop (`+~ 0`, bare `+~`, `-~ 0`, `*~ 1`, `/~ 1`, one left connection) is replaced by a copy of the
//!   feeder's connection per outlet connection of the identity.
//!
//! The expected `llvm.fma.f32` counts are hvcc's `__hv_fma_f` counts for the same probe (each `osc~` holds 2) minus the ones
//! of oscillators pdlang does not emit because nothing reads them.

use super::*;

fn load(rel: &str) -> Patch {
    let path = format!("{}/{}", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."), rel);
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    )
}

fn probe(name: &str) -> Patch {
    load(&format!(
        "crates/pdlang-codegen/testdata/fma-cycle98/probes/{}.pd",
        name
    ))
}

fn ir_of(p: &Patch) -> String {
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    let ir = m.print_to_string().to_string();
    drop(m);
    ir
}

fn fma_calls(ir: &str) -> usize {
    ir.matches("call float @llvm.fma.f32").count()
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", p);
    let e = match r {
        Ok(_) => panic!("lowers, expected a refusal"),
        Err(e) => e,
    };
    e
}

fn from_text(text: &str) -> Patch {
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads"),
    )
}

fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> Patch {
    let mut s = String::from("#N canvas 0 0 300 300 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj 10 {} {};\n", 10 + 30 * i, o));
    }
    for (a, b, c, d) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, b, c, d));
    }
    from_text(&s)
}

/// (probe, `llvm.fma.f32` calls in the IR): the counts of `hvcc_c98.txt` (patch ops + 2 per emitted `osc~`).
const COUNTS: &[(&str, usize)] = &[
    // a dead `snapshot~` keeps its connection: the mul has two outlets, no fusion (FM04-FM06)
    ("fa01_snap_dead_fanout", 4),
    ("fa02_snap_dead_twice", 4),
    ("fa03_snap_read", 4),
    ("fa04_snap_dead_only", 4),
    ("fa05_snap_into_vsl", 4),
    ("fa06_snap_chain_dead_mul", 4),
    // dead binops: removed (FM01-FM03), the order of a dead chain decides
    ("fb01_dead_mul", 5),
    ("fb02_dead_chain2", 4),
    ("fb03_dead_mul_two_feeders", 5),
    ("fb04_dead_mul_only", 2),
    ("fb05_dead_add", 2),
    ("fb06_dead_chain_reversed", 5),
    ("fb07_dead_chain_mixed", 4),
    ("fb08_dead_late_feeder", 5),
    ("fb09_dead_dst_ident_then_dead", 5),
    ("fb10_add_then_dead", 2),
    ("fb11_dead_other_binops", 5),
    // identity binops (FM07 FM08)
    ("fc01_ident_const0", 5),
    ("fc02_ident_unconnected", 5),
    ("fc03_ident_into_dac", 2),
    ("fc04_ident_into_mul", 5),
    ("fc05_ident_into_snapshot", 4),
    ("fc06_ident_fanout", 4),
    ("fc07_ident_chain2", 5),
    ("fc08_signal_zero", 5),
    ("fc09_ident_dead", 2),
    ("fc10_ident_sub0", 5),
    ("fc11_ident_mul1", 5),
    ("fc12_ident_div1", 5),
    ("fc13_ident_into_sub_in0", 4),
    ("fc14_ident_into_sub_in1", 4),
    // graph boundaries and fan-in
    ("fd01_sub_outlet_mul", 4),
    ("fd02_sub_outlet_mul_snapfile", 6),
    ("fe01_three_mul_fanin_snapshot", 12),
    // the shapes of the five library patches
    ("fg01_granular_like", 9),
    ("fh01_margot_like_sub", 7),
    ("fh02_flynn_like_sub", 4),
    ("fh03_lfo_gater_like", 6),
];

#[test]
fn probe_fma_counts_equal_hvccs() {
    for (name, want) in COUNTS {
        let got = fma_calls(&ir_of(&probe(name)));
        assert_eq!(got, *want, "{}: llvm.fma.f32 calls", name);
    }
}

/// Every count row is a probe file and every probe file has a count row.
#[test]
fn every_probe_has_a_count() {
    let dir = format!("{}/testdata/fma-cycle98/probes", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| {
            e.file_name()
                .to_string_lossy()
                .trim_end_matches(".pd")
                .to_string()
        })
        .collect();
    files.sort();
    let mut names: Vec<String> = COUNTS.iter().map(|c| c.0.to_string()).collect();
    names.sort();
    assert_eq!(files, names);
}

/// JIT render of `sig~ a -> *~ <- sig~ b` through `tail` into a `dac~`: the value of sample 0.
fn value_of(
    a: f32,
    b: f32,
    c: f32,
    mid: &[&str],
    edges: &[(usize, usize, usize, usize)],
) -> (String, f32) {
    // objects: 0 sig~ a, 1 sig~ b, 2 *~, 3 sig~ c, 4 +~, then `mid`, then dac~ last
    let mut objs: Vec<String> = vec![
        format!("sig~ {:?}", a),
        format!("sig~ {:?}", b),
        "*~".into(),
        format!("sig~ {:?}", c),
        "+~".into(),
    ];
    objs.extend(mid.iter().map(|s| s.to_string()));
    objs.push("dac~".into());
    let dac = objs.len() - 1;
    let _ = dac;
    let mut conns = vec![(0, 0, 2, 0), (1, 0, 2, 1), (3, 0, 4, 1)];
    conns.extend_from_slice(edges);
    let refs: Vec<&str> = objs.iter().map(|s| s.as_str()).collect();
    let p = pd(&refs, &conns);
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", &p).unwrap_or_else(|e| panic!("lowers: {}", e));
    let ir = m.print_to_string().to_string();
    (ir, jit_first(&m))
}

/// The first left-channel sample of `pdlang_render` (2-sample block), JIT-executed.
fn jit_first(m: &Module) -> f32 {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 4];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 2, 1) };
    out[0]
}

/// `*~` -> `+~ 0` -> `+~` <- `sig~ c` -> dac~: hvcc passes the connection through the identity, so the pair fuses and the
/// output is `fma(a, b, c)`, one rounding, bit for bit (hard triples: the two-rounding `a*b+c` differs on them).
#[test]
fn identity_passthrough_is_bit_exact_fma() {
    let mut discriminating = 0;
    for &(a, b, c) in &[
        (
            f32::from_bits(0x3F80_0800),
            f32::from_bits(0x3F80_0800),
            -f32::from_bits(0x3F80_1000),
        ),
        (0.1f32, 10.0, -1.0),
        (1.0 / 3.0, 3.0, -1.0),
        (0.3, 220.0 / 48000.0, 0.7),
    ] {
        // 5 `+~ 0`, 6 dac~ ; 2 -> 5 -> 4 ; 4 -> 6
        let (ir, v) = value_of(
            a,
            b,
            c,
            &["+~ 0"],
            &[(2, 0, 5, 0), (5, 0, 4, 0), (4, 0, 6, 0)],
        );
        assert_eq!(fma_calls(&ir), 1, "{}", ir);
        assert!(!ir.contains("fmul float"), "{}", ir);
        assert_eq!(
            v.to_bits(),
            a.mul_add(b, c).to_bits(),
            "fma({}, {}, {})",
            a,
            b,
            c
        );
        if (a * b + c).to_bits() != a.mul_add(b, c).to_bits() {
            discriminating += 1;
        }
    }
    assert!(
        discriminating >= 2,
        "the triples must discriminate fused from unfused"
    );
}

/// The same output through each identity spelling hvcc removes (`+~ 0`, `-~ 0`, `*~ 1`, `/~ 1`) and through two in a row.
#[test]
fn every_identity_spelling_and_a_chain_fuse() {
    let (a, b, c) = (0.1f32, 10.0f32, -1.0f32);
    for mid in [
        vec!["-~ 0"],
        vec!["*~ 1"],
        vec!["/~ 1"],
        vec!["+~ 0", "+~ 0"],
    ] {
        let n = mid.len();
        // objects 5.. are the identities, dac~ last
        let mut edges = vec![(2, 0, 5, 0)];
        for k in 0..n - 1 {
            edges.push((5 + k, 0, 6 + k, 0));
        }
        edges.push((5 + n - 1, 0, 4, 0));
        edges.push((4, 0, 5 + n, 0));
        let (ir, v) = value_of(a, b, c, &mid, &edges);
        assert_eq!(fma_calls(&ir), 1, "{:?}\n{}", mid, ir);
        assert_eq!(v.to_bits(), a.mul_add(b, c).to_bits(), "{:?}", mid);
    }
}

/// compare-bin against master caught this while the module was written: a `*~` in the parent that feeds a sub-patch's `inlet~`
/// beside an `osc~` fuses into the cascade add that sums the fan-in (the add lives in the parent graph; master's corpus row
/// s62d_sub_filter matches hvcc's fma count with it), whatever canvas the `inlet~` node is in.
#[test]
fn mul_into_a_subpatch_inlet_fanin_still_fuses() {
    // s62d_sub_filter with `osc~ 3` for its `noise~` (a noise~ needs seeds): 3 osc~ would be 6 fmas, this one adds 1.
    let text = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 1000;\n#N canvas 0 0 300 200 filt 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 lop~ 500;\n#X obj 10 70 hip~ 50;\n#X obj 10 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X restore 10 50 pd filt;\n#X obj 120 10 osc~ 3;\n#X obj 120 40 *~ 0.1;\n#X obj 10 120 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n#X connect 1 0 4 0;\n#X connect 1 0 4 1;\n";
    let ir = ir_of(&from_text(text));
    assert_eq!(fma_calls(&ir), 5, "{}", ir);
}

/// A `*~` whose identity has TWO outlet connections gets two copies of its connection (FM08): no fusion (fc06).
#[test]
fn identity_with_two_consumers_does_not_fuse() {
    let (ir, v) = value_of(
        0.1,
        10.0,
        -1.0,
        &["+~ 0"],
        &[(2, 0, 5, 0), (5, 0, 4, 0), (5, 0, 6, 1), (4, 0, 6, 0)],
    );
    assert_eq!(fma_calls(&ir), 0, "{}", ir);
    // dac~ inlet 0 = a*b + c (two roundings), inlet 1 = a*b (identity pass-through)
    assert_eq!(v.to_bits(), (0.1f32 * 10.0 - 1.0).to_bits());
}

/// A dead `*~` behind the mul does not stop the fusion (FM01-FM03), a dead `*~` AHEAD of nothing keeps the mul plain only
/// when the dead chain keeps a member (fb02 / fb07 against fb06).
#[test]
fn dead_leaf_beside_a_live_add_still_fuses() {
    // 0 sig~ a, 1 sig~ b, 2 *~, 3 *~ 2 (dead), 4 sig~ c, 5 +~, 6 dac~
    let p = pd(
        &["sig~ 0.1", "sig~ 10", "*~", "*~ 2", "sig~ -1", "+~", "dac~"],
        &[
            (0, 0, 2, 0),
            (1, 0, 2, 1),
            (2, 0, 3, 0),
            (2, 0, 5, 0),
            (4, 0, 5, 1),
            (5, 0, 6, 0),
        ],
    );
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", &p).expect("lowers");
    assert_eq!(fma_calls(&m.print_to_string().to_string()), 1);
    assert_eq!(
        jit_first(&m).to_bits(),
        0.1f32.mul_add(10.0, -1.0).to_bits()
    );
}

/// Refused with a true text, never a wrong output: a `*~` re-routed through an identity into a signal fan-in when the
/// `*~` is reduced AFTER the identity (hvcc appends the connection twice, the sum order is not modelled).
#[test]
fn reroute_into_a_fanin_is_refused_when_the_order_is_unproven() {
    // 0 sig~, 1 +~ 0 (identity, lower index), 2 *~ (the mul), 3 sig~, 4 sig~, 5 dac~
    let p = pd(
        &["sig~ 0.5", "+~ 0", "*~", "sig~ 0.25", "sig~ 0.125", "dac~"],
        &[
            (0, 0, 2, 0),
            (3, 0, 2, 1),
            (2, 0, 1, 0),
            (1, 0, 5, 0),
            (4, 0, 5, 0),
        ],
    );
    let err = refusal(&p);
    assert!(
        err.contains("fan-in") && err.contains("identity"),
        "{}",
        err
    );
    // the same shape with the mul ahead of the identity in object order is proven (the modelled order) and lowers
    let ok = pd(
        &["sig~ 0.5", "*~", "+~ 0", "sig~ 0.25", "sig~ 0.125", "dac~"],
        &[
            (0, 0, 1, 0),
            (3, 0, 1, 1),
            (1, 0, 2, 0),
            (2, 0, 5, 0),
            (4, 0, 5, 0),
        ],
    );
    let ctx = Context::create();
    build_module_from_graph(&ctx, "m", &ok).expect("lowers");
}

/// Every other dead object is still unverified (only a `snapshot~` and a binop are): a `*~` feeding a dead `lop~` is refused.
#[test]
fn a_dead_object_other_than_snapshot_or_a_binop_is_still_refused() {
    // 0 sig~, 1 sig~, 2 *~, 3 lop~ 100 (dead), 4 sig~, 5 +~, 6 dac~
    let p = pd(
        &[
            "sig~ 0.5",
            "sig~ 0.25",
            "*~",
            "lop~ 100",
            "sig~ 0.125",
            "+~",
            "dac~",
        ],
        &[
            (0, 0, 2, 0),
            (1, 0, 2, 1),
            (2, 0, 3, 0),
            (2, 0, 5, 0),
            (4, 0, 5, 1),
            (5, 0, 6, 0),
        ],
    );
    let err = refusal(&p);
    assert!(
        err.contains("no outgoing edge") && err.contains("not verified"),
        "{}",
        err
    );
}
