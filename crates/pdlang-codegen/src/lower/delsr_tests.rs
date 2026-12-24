//! Signal `s~` / `r~` / `throw~` / `catch~` in a patch with delay lines, and cascaded delay lines
//! with them (suite rows `hvfsig-ds*` of `tests/cases/hvfsig.mk`, probes under `crates/pdlang-codegen/testdata/delsr/probes/`).

use super::*;
use inkwell::context::Context;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

/// A patch of `objs` (one per line, index = line number) and `conns` as `(src, outlet, dst, inlet)`.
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

fn load(rel: &str) -> Patch {
    let path = format!(
        "{}/crates/pdlang-codegen/testdata/delsr/probes/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        rel
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    // hvcc mode: these tests pin hvcc's rules (libpd / pdlang mode take Pd's block order, pdsendrecv tests).
    pdparse::hvcc_mode(pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"))
}

fn srp_of(text: &str) -> Result<SendRecvPlan, Diag> {
    let p = pdparse::hvcc_mode(pdparse::parse_patch(text).map_err(|e| e.to_string())?);
    SendRecvPlan::build(&p)
}

fn reads(text: &str) -> Vec<(NodeId, ReadKind)> {
    let srp = srp_of(text).expect("plans");
    let mut v: Vec<(NodeId, ReadKind)> = srp.reads.into_iter().collect();
    v.sort_by_key(|x| x.0);
    v
}

/// Both ABIs build and verify.
fn build_both(text: &str) -> Result<(), String> {
    let ctx = Context::create();
    let patch = pdparse::hvcc_mode(pdparse::parse_patch(text).map_err(|e| e.to_string())?);
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)?;
    m.verify().map_err(|e| e.to_string())?;
    let m = build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)?;
    m.verify().map_err(|e| e.to_string())?;
    Ok(())
}

/// JIT `pdlang_render` at 48 kHz: 4 blocks of 64 frames, `2 * 64 * 4` floats (left then right per block).
fn jit_render(text: &str) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::hvcc_mode(pdparse::parse_patch(text).expect("parses"));
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * 4];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, 4) };
    out
}

/// The left channel of a [`jit_render`] result.
fn left(out: &[f32]) -> Vec<f32> {
    let mut l = Vec::new();
    for b in 0..4 {
        l.extend_from_slice(&out[b * 128..b * 128 + 64]);
    }
    l
}

fn first_nonzero(v: &[f32]) -> usize {
    v.iter().position(|x| *x != 0.0).expect("an output sample")
}

/// An `r~` that a delay-line writer's input chain reaches is the PREVIOUS sample (the writer is a kept leaf, before every
/// var write, VS06 VS07 VS08); one that only the dac~ reaches is the CURRENT sample. Both orders of the s~ / delwrite~ objects
/// give the same plan (a var object does not follow its s~ in the dict).
#[test]
fn read_kinds_follow_the_leaf_classes() {
    // ds03: osc -> s~ a; r~ a -> delwrite~ and -> dac R
    let t = pd(
        &[
            "sig~ 0.5",
            "s~ a",
            "r~ a",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (2, 0, 5, 1)],
    );
    assert_eq!(
        reads(&t),
        vec![(NodeId::new(2), ReadKind::Delayed(NodeId::new(1)))]
    );
    // ds01 / ds02: nothing but the dac~ reaches the r~: the current sample, whichever object comes first
    let a = pd(
        &[
            "sig~ 0.5",
            "s~ a",
            "delwrite~ d 1",
            "delread~ d 1",
            "r~ a",
            "dac~",
        ],
        &[(0, 0, 1, 0), (0, 0, 2, 0), (3, 0, 5, 0), (4, 0, 5, 1)],
    );
    assert_eq!(
        reads(&a),
        vec![(NodeId::new(4), ReadKind::Alias(NodeId::new(1)))]
    );
    let b = pd(
        &[
            "sig~ 0.5",
            "delwrite~ d 1",
            "delread~ d 1",
            "r~ a",
            "s~ a",
            "dac~",
        ],
        &[(0, 0, 1, 0), (0, 0, 4, 0), (2, 0, 5, 0), (3, 0, 5, 1)],
    );
    assert_eq!(
        reads(&b),
        vec![(NodeId::new(3), ReadKind::Alias(NodeId::new(4)))]
    );
    // ds05: a delread~ feeding the s~ (PD_Phaser, Cloud_Delay): the r~ is still the current sample
    let c = pd(
        &[
            "sig~ 0.5",
            "delwrite~ d 1",
            "delread~ d 1",
            "s~ a",
            "r~ a",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (2, 0, 5, 1)],
    );
    assert_eq!(
        reads(&c),
        vec![(NodeId::new(4), ReadKind::Alias(NodeId::new(3)))]
    );
    assert!(build_both(&c).is_ok());
}

/// throw~ / catch~: the one-throw catch~ is the r~ rule; two throws feeding a writer are both read before their writes.
#[test]
fn throw_catch_beside_delay_lines() {
    let one = pd(
        &[
            "sig~ 0.5",
            "throw~ t",
            "catch~ t",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (2, 0, 5, 1)],
    );
    assert_eq!(
        reads(&one),
        vec![(NodeId::new(2), ReadKind::Delayed(NodeId::new(1)))]
    );
    let two = pd(
        &[
            "sig~ 0.5",
            "sig~ 0.25",
            "throw~ t",
            "throw~ t",
            "catch~ t",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
        ],
        &[(0, 0, 2, 0), (1, 0, 3, 0), (4, 0, 5, 0), (6, 0, 7, 0)],
    );
    assert_eq!(
        reads(&two),
        vec![(
            NodeId::new(4),
            ReadKind::Mix(vec![(NodeId::new(2), true), (NodeId::new(3), true)])
        )]
    );
    assert!(build_both(&one).is_ok() && build_both(&two).is_ok());
}

/// Two sends of one name read by an `r~` that only the dac~ reaches: the sum (hvcc's `__add~f` of two var reads); the same r~
/// inside a delay-line writer's chain is refused with its cause.
#[test]
fn two_sends_beside_delay_lines() {
    let sum = pd(
        &[
            "sig~ 0.5",
            "sig~ 0.25",
            "s~ a",
            "s~ a",
            "r~ a",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
        ],
        &[
            (0, 0, 2, 0),
            (1, 0, 3, 0),
            (0, 0, 5, 0),
            (4, 0, 7, 0),
            (6, 0, 7, 1),
        ],
    );
    assert_eq!(
        reads(&sum),
        vec![(
            NodeId::new(4),
            ReadKind::Sum2(NodeId::new(2), NodeId::new(3))
        )]
    );
    assert!(build_both(&sum).is_ok());
    let in_writer = pd(
        &[
            "sig~ 0.5",
            "sig~ 0.25",
            "s~ a",
            "s~ a",
            "r~ a",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
        ],
        &[(0, 0, 2, 0), (1, 0, 3, 0), (4, 0, 5, 0), (6, 0, 7, 0)],
    );
    match reads(&in_writer).as_slice() {
        [(n, ReadKind::Error(e))] if *n == NodeId::new(4) => {
            assert!(
                e.text().contains("input chain of a delay-line writer"),
                "{}",
                e
            )
        }
        v => panic!("{:?}", v),
    }
    assert!(build_both(&in_writer)
        .unwrap_err()
        .contains("delay-line writer"));
}

/// The sample after which the delayed var value reaches the output: a writer fed by `r~ a` stores the PREVIOUS sample's
/// `s~ a` value, so a constant arrives one sample later than the same line fed by the constant itself.
#[test]
fn r_into_writer_is_one_sample_late() {
    let via_var = pd(
        &[
            "sig~ 0.5",
            "s~ a",
            "r~ a",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (4, 0, 5, 1)],
    );
    let direct = pd(
        &["sig~ 0.5", "delwrite~ d 1", "delread~ d 1", "dac~"],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (2, 0, 3, 1)],
    );
    let (v, d) = (left(&jit_render(&via_var)), left(&jit_render(&direct)));
    assert_eq!(
        first_nonzero(&v),
        first_nonzero(&d) + 1,
        "{:?} {:?}",
        &v[..60],
        &d[..60]
    );
    assert_eq!(v[first_nonzero(&v)], 0.5);
}

/// The current-sample read of a send fed by a delay-line read: the value is the line's output of the SAME sample.
#[test]
fn alias_of_a_delay_read_is_the_same_sample() {
    let t = pd(
        &[
            "sig~ 0.5",
            "delwrite~ d 1",
            "delread~ d 1",
            "s~ a",
            "r~ a",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (2, 0, 5, 1)],
    );
    // left = r~ a (= the delread~ through the var), right = the delread~ itself
    let all = jit_render(&t);
    let l = left(&all);
    let mut right = Vec::new();
    for b in 0..4 {
        right.extend_from_slice(&all[b * 128 + 64..b * 128 + 128]);
    }
    assert_eq!(l, right);
    assert!(l.contains(&0.5));
}

/// Cascaded delay lines with an s~ / r~ pair: lowered when no delay-line object
/// is in an s~ chain; refused with a cause (not the cascade text) when one is.
#[test]
fn cascade_with_sends() {
    // ds13: r~ into the first writer, the first line into the second writer
    let ok = pd(
        &[
            "sig~ 0.5",
            "s~ a",
            "r~ a",
            "delwrite~ d1 1",
            "delread~ d1 1",
            "delwrite~ d2 1",
            "delread~ d2 1",
            "dac~",
        ],
        &[
            (0, 0, 1, 0),
            (2, 0, 3, 0),
            (4, 0, 5, 0),
            (6, 0, 7, 0),
            (4, 0, 7, 1),
        ],
    );
    let srp = srp_of(&ok).expect("plans");
    assert!(srp.delay.hv_seq.is_some(), "the per-graph order was used");
    assert_eq!(
        srp.reads.get(&NodeId::new(2)),
        Some(&ReadKind::Delayed(NodeId::new(1)))
    );
    assert!(build_both(&ok).is_ok());
    // ds14: the first line's read also feeds the s~
    let bad = pd(
        &[
            "sig~ 0.5",
            "delwrite~ d1 1",
            "delread~ d1 1",
            "delwrite~ d2 1",
            "delread~ d2 1",
            "s~ a",
            "r~ a",
            "dac~",
        ],
        &[
            (0, 0, 1, 0),
            (2, 0, 3, 0),
            (2, 0, 5, 0),
            (4, 0, 7, 0),
            (6, 0, 7, 1),
        ],
    );
    let e = match srp_of(&bad) {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => e,
    };
    assert!(
        e.text()
            .contains("its input chain holds the delay-line object")
            && e.text().ends_with(
                "the order of that read against the signal send's var read is not modelled"
            ),
        "{}",
        e
    );
}

/// An `r~` that reaches a leaf of an unmodelled class beside delay lines is that read's own error: the plan builds, the
/// module does not.
#[test]
fn unmodelled_leaf_is_refused_with_its_cause() {
    let t = pd(
        &[
            "sig~ 0.5",
            "s~ a",
            "r~ a",
            "delwrite~ d 1",
            "delread~ d 1",
            "dac~",
            "env~",
            "print",
        ],
        &[
            (0, 0, 1, 0),
            (0, 0, 3, 0),
            (4, 0, 5, 0),
            (2, 0, 6, 0),
            (6, 0, 7, 0),
        ],
    );
    let srp = srp_of(&t).expect("plans");
    match srp.reads.get(&NodeId::new(2)) {
        Some(ReadKind::Error(e)) => {
            assert!(
                e.text().contains("ends a path from a signal receive"),
                "{}",
                e
            );
        }
        k => panic!("{:?}", k),
    }
}

/// The probes under `crates/pdlang-codegen/testdata/delsr/probes/` plan as their rows expect.
#[test]
fn probe_plans() {
    let k = |f: &str| -> Vec<(NodeId, ReadKind)> {
        let srp = SendRecvPlan::build(&load(f)).expect("plans");
        let mut v: Vec<_> = srp.reads.into_iter().collect();
        v.sort_by_key(|x| x.0);
        v
    };
    assert_eq!(
        k("ds03_r_into_w.pd"),
        vec![(NodeId::new(2), ReadKind::Delayed(NodeId::new(1)))]
    );
    assert_eq!(
        k("ds01_s_before_w.pd"),
        vec![(NodeId::new(4), ReadKind::Alias(NodeId::new(1)))]
    );
    assert_eq!(
        k("ds02_s_after_w.pd"),
        vec![(NodeId::new(3), ReadKind::Alias(NodeId::new(4)))]
    );
    assert_eq!(
        k("ds05_delread_into_s.pd"),
        vec![(NodeId::new(4), ReadKind::Alias(NodeId::new(3)))]
    );
    assert_eq!(
        k("ds08_r_into_vd_time.pd"),
        vec![(NodeId::new(5), ReadKind::Alias(NodeId::new(4)))]
    );
    assert_eq!(
        k("ds09_two_names_chain.pd"),
        vec![
            (NodeId::new(2), ReadKind::Delayed(NodeId::new(1))),
            (NodeId::new(6), ReadKind::Alias(NodeId::new(5)))
        ]
    );
    assert_eq!(
        k("ds16_phaser_like.pd"),
        vec![
            (NodeId::new(13), ReadKind::Alias(NodeId::new(11))),
            (NodeId::new(14), ReadKind::Alias(NodeId::new(12)))
        ]
    );
    assert_eq!(
        k("ds15_cloud_like.pd"),
        vec![(NodeId::new(2), ReadKind::Alias(NodeId::new(1)))]
    );
    assert_eq!(
        k("ds17_two_sends.pd"),
        vec![(
            NodeId::new(4),
            ReadKind::Sum2(NodeId::new(2), NodeId::new(3))
        )]
    );
}
