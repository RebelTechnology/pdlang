//! Under `-fcompat=libpd` / `pdlang` an `r~` / `catch~` that Pd's DSP
//! sort reaches before its `s~` / `throw~` reads the writer's PREVIOUS 64-sample block (`ReadKind::Block`); hvcc mode
//! keeps hvcc's rules.

use super::*;
use inkwell::context::Context;
use pdlang_front::ids::NodeId;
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

fn reads(text: &str, mode: CompatMode) -> Vec<(NodeId, ReadKind)> {
    let srp = SendRecvPlan::build(&patch(text, mode)).expect("plans");
    let mut v: Vec<(NodeId, ReadKind)> = srp.reads.into_iter().collect();
    v.sort_by_key(|x| x.0);
    v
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

fn first_nonzero(v: &[f32]) -> usize {
    v.iter().position(|x| *x != 0.0).expect("a nonzero sample")
}

const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `sig~ 0.5 -> s~ a`, `r~ a -> dac~`, the r~ created after the sig~: Pd's list starts at the newest object, so the
/// r~ (a source) is walked before the sig~ chain that feeds the s~.
fn r_last() -> String {
    pd(
        &["sig~ 0.5", "s~ a", "r~ a", "dac~"],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (2, 0, 3, 1)],
    )
}

/// The same with the r~ created first: the sig~ chain (newer) runs first, so the r~ reads the current block.
fn r_first() -> String {
    pd(
        &["r~ a", "dac~", "sig~ 0.5", "s~ a"],
        &[(0, 0, 1, 0), (0, 0, 1, 1), (2, 0, 3, 0)],
    )
}

#[test]
fn pd_modes_plan_a_block_read_when_the_receive_sorts_first() {
    for m in PD {
        assert_eq!(
            reads(&r_last(), m),
            vec![(NodeId::new(2), ReadKind::Block(NodeId::new(1)))],
            "{:?}",
            m
        );
        assert_eq!(
            reads(&r_first(), m),
            vec![(NodeId::new(0), ReadKind::Alias(NodeId::new(3)))],
            "{:?}",
            m
        );
    }
    assert_eq!(
        reads(&r_last(), CompatMode::Hvcc),
        vec![(NodeId::new(2), ReadKind::Alias(NodeId::new(1)))]
    );
    assert_eq!(
        reads(&r_first(), CompatMode::Hvcc),
        vec![(NodeId::new(0), ReadKind::Alias(NodeId::new(3)))]
    );
}

#[test]
fn pd_modes_receive_sorted_first_is_one_block_late() {
    for m in PD {
        let v = left(&r_last(), m);
        assert_eq!(first_nonzero(&v), 64, "{:?}: {:?}", m, &v[..70]);
        assert!(v[64..].iter().all(|x| *x == 0.5), "{:?}", m);
        ctx_builds(&r_last(), m);
    }
}

#[test]
fn hvcc_mode_has_no_block_delay() {
    let v = left(&r_last(), CompatMode::Hvcc);
    assert_eq!(first_nonzero(&v), 0, "{:?}", &v[..8]);
}

#[test]
fn pd_modes_send_sorted_first_reads_the_current_block() {
    for m in PD {
        let v = left(&r_first(), m);
        assert_eq!(first_nonzero(&v), 0, "{:?}", m);
    }
}

/// A feedback loop `r~ a -> *~ 0.5 -> +~ -> s~ a` with `sig~ 1` into the `+~`: Pd runs it once per block, so the
/// loop's value steps once per 64 samples (1, 1.5, 1.75, ..); hvcc's var is one sample late instead.
#[test]
fn pd_modes_feedback_steps_once_per_block() {
    let t = pd(
        &["sig~ 1", "+~", "s~ a", "r~ a", "*~ 0.5", "dac~"],
        &[
            (0, 0, 1, 0),
            (1, 0, 2, 0),
            (3, 0, 4, 0),
            (4, 0, 1, 1),
            (3, 0, 5, 0),
            (3, 0, 5, 1),
        ],
    );
    for m in PD {
        assert_eq!(
            reads(&t, m),
            vec![(NodeId::new(3), ReadKind::Block(NodeId::new(2)))],
            "{:?}",
            m
        );
        let v = left(&t, m);
        assert!(v[..64].iter().all(|x| *x == 0.0), "{:?}", m);
        assert!(v[64..128].iter().all(|x| *x == 1.0), "{:?}", m);
        assert!(v[128..192].iter().all(|x| *x == 1.5), "{:?}", m);
        assert!(v[192..].iter().all(|x| *x == 1.75), "{:?}", m);
    }
    assert_eq!(
        reads(&t, CompatMode::Hvcc),
        vec![(NodeId::new(3), ReadKind::Delayed(NodeId::new(2)))]
    );
}

/// throw~ / catch~: one throw sorted after the catch~ arrives one block late; with two throws the catch~ buffer sums
/// the late one (previous block) then the early one (current block).
#[test]
fn pd_modes_catch_follows_the_sort() {
    let one = pd(
        &["sig~ 0.5", "throw~ x", "catch~ x", "dac~"],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (2, 0, 3, 1)],
    );
    let two = pd(
        &[
            "sig~ 0.25",
            "throw~ x",
            "catch~ x",
            "dac~",
            "sig~ 0.5",
            "throw~ x",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (2, 0, 3, 1), (4, 0, 5, 0)],
    );
    for m in PD {
        assert_eq!(
            reads(&one, m),
            vec![(NodeId::new(2), ReadKind::Block(NodeId::new(1)))],
            "{:?}",
            m
        );
        assert_eq!(first_nonzero(&left(&one, m)), 64, "{:?}", m);
        assert_eq!(
            reads(&two, m),
            vec![(
                NodeId::new(2),
                ReadKind::PdSum(vec![(NodeId::new(1), true), (NodeId::new(5), false)])
            )],
            "{:?}",
            m
        );
        let v = left(&two, m);
        assert!(v[..64].iter().all(|x| *x == 0.5), "{:?}", m);
        assert!(v[64..].iter().all(|x| *x == 0.75), "{:?}", m);
        ctx_builds(&two, m);
    }
    assert_eq!(
        reads(&one, CompatMode::Hvcc),
        vec![(NodeId::new(2), ReadKind::Alias(NodeId::new(1)))]
    );
}

/// Pd's `sigsend_perform` stores `PD_BIGORSMALL(f) ? 0 : f`: a value below about 2^-63 crosses the block as 0.
#[test]
fn pd_modes_block_read_flushes_tiny_values() {
    let t = pd(
        &["sig~ 1e-30", "s~ a", "r~ a", "dac~"],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (2, 0, 3, 1)],
    );
    for m in PD {
        assert!(left(&t, m).iter().all(|x| *x == 0.0), "{:?}", m);
    }
}
