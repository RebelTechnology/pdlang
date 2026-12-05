//! Cycle 132 (w2-pdsigdup, D2, pdref causes B and C): under `-fcompat=libpd` / `pdlang`, a duplicate `s~` / `catch~`
//! name binds the first-created object (`ReadKind::Zero` for the reads left with nothing), and a signal fan-in is
//! summed in Pd's DSP chain order (newest-created source first). hvcc mode keeps hvcc's rules. Probes:
//! `35ea9b65:harness/evidence/pdreflow-cycle131/probes/b*.pd`, `c*.pd`; results `crates/pdlang-codegen/testdata/pdsigdup-cycle132/`.

use super::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

/// A patch of `objs` (one per line, index = creation order) and `conns` as `(src, outlet, dst, inlet)`.
fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 130 * i, o));
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

fn read_of(text: &str, mode: CompatMode, node: usize) -> ReadKind {
    let srp = SendRecvPlan::build(&patch(text, mode)).expect("plans");
    srp.reads.get(&node).cloned().expect("the read is planned")
}

/// JIT `pdlang_render` at 48 kHz: 4 blocks of 64 frames; returns the left channel (256 samples).
fn left(text: &str, mode: CompatMode) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let p = patch(text, mode);
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * 4];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, 4) };
    let mut l = Vec::new();
    for b in 0..4 {
        l.extend_from_slice(&out[b * 128..b * 128 + 64]);
    }
    l
}

fn ctx_builds(text: &str, mode: CompatMode) {
    let ctx = Context::create();
    let p = patch(text, mode);
    let m = build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        .expect("ctx builds");
    m.verify().expect("ctx verifies");
}

const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Two `catch~ a` (nodes 2 and 3) and one `throw~ a`; `left_catch` is wired to the left channel, the other to the right.
fn dup_catch(left_catch: usize) -> String {
    let right = 5 - left_catch;
    pd(
        &["sig~ 0.5", "throw~ a", "catch~ a", "catch~ a", "dac~"],
        &[(0, 0, 1, 0), (left_catch, 0, 4, 0), (right, 0, 4, 1)],
    )
}

#[test]
fn pd_modes_bind_the_first_created_catch() {
    for m in PD {
        assert_eq!(read_of(&dup_catch(2), m, 3), ReadKind::Zero, "{:?}", m);
        assert_ne!(read_of(&dup_catch(2), m, 2), ReadKind::Zero, "{:?}", m);
        let v = left(&dup_catch(2), m);
        assert_eq!(v[255], 0.5, "{:?}", m);
        let v = left(&dup_catch(3), m);
        assert!(v.iter().all(|x| *x == 0.0), "{:?}", m);
        ctx_builds(&dup_catch(2), m);
        ctx_builds(&dup_catch(3), m);
    }
    // hvcc mode: every catch~ sums every throw~, unchanged.
    assert_eq!(
        read_of(&dup_catch(2), CompatMode::Hvcc, 3),
        ReadKind::Alias(1)
    );
    assert_eq!(left(&dup_catch(3), CompatMode::Hvcc)[255], 0.5);
}

/// Two `s~ m` (nodes 1 and 3, fed `a` and `b`) and one `r~ m` (node 4) on both channels.
fn dup_send(a: &str, b: &str) -> String {
    pd(
        &[
            &format!("sig~ {}", a),
            "s~ m",
            &format!("sig~ {}", b),
            "s~ m",
            "r~ m",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (4, 0, 5, 1)],
    )
}

#[test]
fn pd_modes_receive_reads_the_first_created_send() {
    for m in PD {
        // The r~ is newer than both sig~ chains, so Pd's sort reaches it first: the previous block of s~ node 1.
        assert_eq!(
            read_of(&dup_send("0.25", "0.5"), m, 4),
            ReadKind::Block(1),
            "{:?}",
            m
        );
        assert_eq!(left(&dup_send("0.25", "0.5"), m)[255], 0.25, "{:?}", m);
        assert_eq!(left(&dup_send("0.5", "0.25"), m)[255], 0.5, "{:?}", m);
        ctx_builds(&dup_send("0.25", "0.5"), m);
    }
    assert_eq!(
        read_of(&dup_send("0.25", "0.5"), CompatMode::Hvcc, 4),
        ReadKind::Sum2(1, 3)
    );
    assert_eq!(left(&dup_send("0.25", "0.5"), CompatMode::Hvcc)[255], 0.75);
}

#[test]
fn pd_modes_receive_of_an_unconnected_first_send_is_zero() {
    let t = pd(
        &["s~ m", "sig~ 0.5", "s~ m", "r~ m", "dac~"],
        &[(1, 0, 2, 0), (3, 0, 4, 0), (3, 0, 4, 1)],
    );
    for m in PD {
        assert_eq!(read_of(&t, m, 3), ReadKind::Zero, "{:?}", m);
        assert!(left(&t, m).iter().all(|x| *x == 0.0), "{:?}", m);
        ctx_builds(&t, m);
    }
    assert_ne!(read_of(&t, CompatMode::Hvcc, 3), ReadKind::Zero);
}

/// Three `sig~` (created in the order `vals`) fanned into `dac~` inlet 0 in the connection order `conn`.
fn fanin(vals: [&str; 3], conn: [usize; 3], via_ident: bool) -> String {
    let sig: Vec<String> = vals.iter().map(|v| format!("sig~ {}", v)).collect();
    let mut objs: Vec<&str> = sig.iter().map(|s| s.as_str()).collect();
    let mut conns: Vec<(usize, usize, usize, usize)> = Vec::new();
    if via_ident {
        objs.push("+~ 0");
        objs.push("dac~");
        conns.extend(conn.iter().map(|c| (*c, 0, 3, 0)));
        conns.push((3, 0, 4, 0));
    } else {
        objs.push("dac~");
        conns.extend(conn.iter().map(|c| (*c, 0, 3, 0)));
    }
    pd(&objs, &conns)
}

#[test]
fn pd_modes_sum_a_fanin_newest_source_first() {
    let big = ["100000000", "-100000000", "0.5"];
    let small_first = ["0.5", "100000000", "-100000000"];
    for m in PD {
        // Pd adds 0.5 (newest) first: (0.5 + -1e8) + 1e8 = 0 whatever the connection order.
        assert_eq!(left(&fanin(big, [0, 1, 2], false), m)[0], 0.0, "{:?}", m);
        assert_eq!(left(&fanin(big, [2, 0, 1], false), m)[0], 0.0, "{:?}", m);
        // 0.5 created first is added last: (-1e8 + 1e8) + 0.5.
        assert_eq!(
            left(&fanin(small_first, [0, 1, 2], false), m)[0],
            0.5,
            "{:?}",
            m
        );
        ctx_builds(&fanin(big, [0, 1, 2], false), m);
    }
    // hvcc: the connection-order left fold.
    assert_eq!(
        left(&fanin(big, [0, 1, 2], false), CompatMode::Hvcc)[0],
        0.5
    );
    assert_eq!(
        left(&fanin(small_first, [0, 1, 2], false), CompatMode::Hvcc)[0],
        0.0
    );
}

#[test]
fn pd_modes_sum_an_identity_binop_fanin_in_chain_order() {
    let big = ["100000000", "-100000000", "0.5"];
    for m in PD {
        assert_eq!(left(&fanin(big, [2, 0, 1], true), m)[0], 0.0, "{:?}", m);
        ctx_builds(&fanin(big, [2, 0, 1], true), m);
    }
    // hvcc: `+~ 0` is c0 + fold(rest) = 0.5 + (1e8 + -1e8).
    assert_eq!(left(&fanin(big, [2, 0, 1], true), CompatMode::Hvcc)[0], 0.5);
}
