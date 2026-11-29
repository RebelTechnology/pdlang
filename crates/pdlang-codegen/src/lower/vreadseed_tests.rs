//! A delayed `r~` / `catch~` read (the previous sample's, or block's, value of its writer) whose var or block ring no
//! tree resolved before the signal -> control inputs and table writers is still resolved and seeded at the sample start,
//! and a resolved tree holding a read nothing seeds is refused at build time instead of failing at evaluation.
//! Probes: `harness/testdata/vreadseed/`.

use super::super::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Pdlang, CompatMode::Libpd, CompatMode::Hvcc];

/// A probe file loaded as the driver loads it (its arrays included).
fn probe(name: &str, mode: CompatMode) -> Patch {
    let path = format!(
        "{}/../../harness/testdata/vreadseed/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    let mut p = pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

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

/// The `pdlang_render` ABI's and the ctx ABI's outcome (built and verified); a panic is reported as the outcome, so a
/// test names the shape that raised it.
fn outcome(p: &Patch) -> (Result<(), String>, Result<(), String>) {
    let run = |ctx_abi: bool| {
        std::panic::catch_unwind(|| -> Result<(), String> {
            let ctx = Context::create();
            let m = if ctx_abi {
                build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)?
            } else {
                build_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)?
            };
            m.verify().map_err(|e| e.to_string())
        })
        .unwrap_or_else(|e| {
            Err(format!(
                "panic: {}",
                e.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default()
            ))
        })
    };
    (run(false), run(true))
}

/// A delayed `r~` of a feedback loop (its `s~`'s input chain holds the `r~`) whose only consumer is a signal -> control
/// object or a `tabwrite~`: no dac~ tree reaches it, so its var is interned after the feedback phase. The ctx ABI
/// lowers it in every mode; `pdlang_render` lowers it or refuses it with an error, never a panic.
#[test]
fn a_delayed_read_reached_only_by_a_sink_lowers() {
    for f in [
        "pvrs_fb_snap_only.pd",
        "pvrs_fb_snap.pd",
        "pvrs_fb_snap_g.pd",
        "pvrs_fb_env.pd",
        "pvrs_fb_thr.pd",
        "pvrs_fb_tabw.pd",
        "pvrs_fb_tabplay.pd",
        "pvrs_audible_tabw.pd",
        "pvrs_audible_tabw_g.pd",
    ] {
        for mode in MODES {
            let (render, ctx) = outcome(&probe(f, mode));
            assert_eq!(ctx, Ok(()), "{} in {:?}, ctx ABI", f, mode);
            if let Err(e) = render {
                assert!(!e.starts_with("panic"), "{} in {:?}: {}", f, mode, e);
            }
        }
    }
}

/// The same for a `delread~` / `vd~` whose only consumer is a signal -> control object or a `tabwrite~`: its delay table is
/// interned after the feedback phase, so the table needs its writer's input and its read must be seeded.
#[test]
fn a_delay_read_reached_only_by_a_sink_lowers() {
    for f in [
        "pvrs_delread_snap.pd",
        "pvrs_delread_env.pd",
        "pvrs_delread_tabw.pd",
        "pvrs_delread_tabw_audible.pd",
        "pvrs_vd_snap.pd",
    ] {
        for mode in MODES {
            let (render, ctx) = outcome(&probe(f, mode));
            if f == "pvrs_delread_tabw_audible.pd" && matches!(mode, CompatMode::Hvcc) {
                // hvcc mode lowers a `tabwrite~` that has readers only in the orders its own rule lists.
                let e = ctx.expect_err("refused");
                assert!(
                    e.starts_with(
                        "`tabwrite~` (node 3): pdlang lowers `tabwrite~` in hvcc mode only as the one writer"
                    ),
                    "{}",
                    e
                );
            } else {
                assert_eq!(ctx, Ok(()), "{} in {:?}, ctx ABI", f, mode);
            }
            if let Err(e) = render {
                assert!(!e.starts_with("panic"), "{} in {:?}: {}", f, mode, e);
            }
        }
    }
}

/// The loop's `r~` is node 0, its `s~` node 4: the read is delayed, so its tree is `VarRead(0, slot)`.
fn loop_patch() -> Patch {
    patch(
        &pd(
            &["r~ a", "*~ 0.5", "+~", "osc~ 440", "s~ a"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 2, 1), (2, 0, 4, 0)],
        ),
        CompatMode::Hvcc,
    )
}

/// A resolved tree whose delayed read has no seed is refused with its read named; the seeded one passes.
#[test]
fn an_unseeded_delayed_read_is_refused_at_build_time() {
    let p = loop_patch();
    let srp = SendRecvPlan::build(&p).expect("plans");
    assert_eq!(srp.reads.get(&0), Some(&ReadKind::Delayed(4)));
    let tree = Signal::Mul(
        node_key(1),
        std::rc::Rc::new(Signal::VarRead(node_key(0), 0)),
        BinRight::Scalar(0.5),
    );
    // The writer is in neither list: nothing seeds node 0.
    assert!(srp.seeded_reads(&[], &[]).is_empty());
    assert_eq!(
        srp.check_seeded(&p, &[], &[], [&tree]),
        Err(
            "r~ (node 0): a delayed read whose writer's var or block ring is not seeded at the \
             sample start (internal error: the signal's value would be unavailable)"
                .to_string()
        )
    );
    // Interned as var slot 0: node 0 is seeded from it.
    assert_eq!(srp.seeded_reads(&[4], &[]), vec![(node_key(0), false, 0)]);
    assert_eq!(srp.check_seeded(&p, &[4], &[], [&tree]), Ok(()));
    // A tree with no delayed read passes whatever is seeded.
    let plain = Signal::Sig(node_key(7), 1.0);
    assert_eq!(srp.check_seeded(&p, &[], &[], [&plain]), Ok(()));
}

/// A `catch~` sum's delayed per-throw read is seeded under its element key, from the var of its own `throw~`.
#[test]
fn a_catch_sum_element_is_seeded_under_its_element_key() {
    let p = patch(
        &pd(
            &[
                "catch~ c", "*~ 0.5", "+~", "osc~ 440", "throw~ c", "osc~ 220", "throw~ c",
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 2, 0),
                (3, 0, 2, 1),
                (2, 0, 4, 0),
                (5, 0, 6, 0),
            ],
        ),
        CompatMode::Hvcc,
    );
    let srp = SendRecvPlan::build(&p).expect("plans");
    let Some(ReadKind::Mix(elems)) = srp.reads.get(&0) else {
        panic!("a two-throw catch~ is a Mix: {:?}", srp.reads.get(&0));
    };
    let delayed: Vec<usize> = elems
        .iter()
        .enumerate()
        .filter(|(_, (_, d))| *d)
        .map(|(i, _)| i)
        .collect();
    assert!(!delayed.is_empty(), "one throw~ is read before its write");
    let sends: Vec<usize> = elems.iter().map(|(s, _)| *s).collect();
    let seeded = srp.seeded_reads(&sends, &[]);
    assert_eq!(
        seeded.iter().map(|(k, _, _)| *k).collect::<Vec<_>>(),
        delayed
            .iter()
            .map(|i| catch_elem_key(0, 2 * i))
            .collect::<Vec<_>>()
    );
    // Each element's tree is `VarRead(element key, slot)`: seeded with its throw~ listed, refused without.
    let tree = Signal::VarRead(catch_elem_key(0, 2 * delayed[0]), 0);
    assert_eq!(srp.check_seeded(&p, &sends, &[], [&tree]), Ok(()));
    assert!(srp.check_seeded(&p, &[], &[], [&tree]).is_err());
}
