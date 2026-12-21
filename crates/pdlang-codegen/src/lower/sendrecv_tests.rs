//! A signal read no connected writer feeds (`r~` / `receive~` with no `s~` of its name or none with a connected input,
//! `catch~` with no `throw~` of its name or none with a connected input), at the root and inside a signal sub-patch:
//! in libpd / pdlang mode it reads zero, as Pd runs it (d_global.c `sigreceive_perform` with no sender, `catch~`'s
//! buffer with nothing added), with one `unsent-receive` warning at the box; hvcc mode refuses it with hvcc's reason.

use super::super::*;
use inkwell::context::Context;
use pdlang_control::control::warn;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `READ -> [+~ 0.25] -> dac~` left at the root, an `osc~ 300` on the right; `extra` boxes after them.
fn root(read: &str, extra: &[&str]) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 150 20 {};\n#X obj 150 60 +~ 0.25;\n\
         #X obj 280 100 dac~;\n"
    , read);
    for e in extra {
        s.push_str(&format!("#X obj 400 20 {};\n", e));
    }
    s.push_str("#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 3 1;\n");
    s
}

/// The same chain inside `[pd sub]`: `READ -> [+~ 0.25] -> outlet~`, the sub-patch into dac~ left.
fn sub(read: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#N canvas 0 22 450 300 sub 0;\n#X obj 20 20 {};\n\
         #X obj 20 60 +~ 0.25;\n#X obj 20 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 150 20 pd sub;\n#X obj 280 100 dac~;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n",
        read
    )
}

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// JIT `pdlang_render` at 48 kHz, 4 blocks of 64 frames: the left channel and the warnings the build emitted.
fn render(text: &str, mode: CompatMode) -> (Result<Vec<f32>, String>, Vec<warn::Warning>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    warn::collect(|| {
        let ctx = Context::create();
        let p = patch(text, mode);
        let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)?;
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * 64 * 4];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, 4) };
        Ok((0..4)
            .flat_map(|b| out[b * 128..b * 128 + 64].to_vec())
            .collect())
    })
}

/// Every case: (patch, the read's node, the warning's text, hvcc mode's refusal).
fn cases() -> Vec<(String, usize, &'static str, &'static str)> {
    let s1 = pdparse::SUB_BASE;
    vec![
        (
            root("r~ zz", &[]),
            1,
            "`r~` (node 1): no s~ is named `zz`: it reads zero, as in Pd (which posts \"receive~ zz: no matching send\")",
            "r~ (node 1) `zz` has no connected s~ with that name: hvcc drops it",
        ),
        (
            root("receive~ zz", &[]),
            1,
            "`receive~` (node 1): no s~ is named `zz`: it reads zero",
            "r~ (node 1) `zz` has no connected s~ with that name: hvcc drops it",
        ),
        (
            root("catch~ zz", &[]),
            1,
            "`catch~` (node 1): no throw~ is named `zz`: it outputs zero, as in Pd",
            "catch~ (node 1) `zz` has no connected throw~ with that name: hvcc drops it",
        ),
        (
            root("r~ zz", &["s~ zz"]),
            1,
            "`r~` (node 1): no s~ named `zz` has a connected input: it reads zero, as in Pd",
            "r~ (node 1) `zz` has no connected s~ with that name: hvcc drops it",
        ),
        (
            root("catch~ zz", &["throw~ zz"]),
            1,
            "`catch~` (node 1): no throw~ named `zz` has a connected input: it outputs zero, as in Pd",
            "catch~ (node 1) `zz` has no connected throw~ with that name: hvcc drops it",
        ),
        (
            sub("r~ zz"),
            s1,
            "no s~ is named `zz`: it reads zero",
            "has no connected s~ with that name: hvcc drops it",
        ),
        (
            sub("catch~ zz"),
            s1,
            "no throw~ is named `zz`: it outputs zero",
            "catch~ (node 1048576) `zz` has no connected throw~ with that name: hvcc drops it",
        ),
    ]
}

/// The pd modes read zero (the left channel is the `+~ 0.25` alone) with one `unsent-receive` warning at the read.
#[test]
fn an_unmatched_signal_read_is_zero_with_one_warning_in_the_pd_modes() {
    for (text, node, want, _) in cases() {
        for m in PD_MODES {
            let plan = SendRecvPlan::build(&patch(&text, m)).expect("plans");
            assert_eq!(
                plan.reads.get(&NodeId::new(node)),
                Some(&ReadKind::Zero),
                "{:?}\n{}",
                m,
                text
            );
            let (left, w) = render(&text, m);
            let left = left.unwrap_or_else(|e| panic!("{:?} refused: {}\n{}", m, e, text));
            assert!(
                left.iter().all(|x| *x == 0.25),
                "{:?} {:?}\n{}",
                m,
                &left[..8],
                text
            );
            let ours: Vec<&warn::Warning> = w
                .iter()
                .filter(|x| x.name == warn::UNSENT_RECEIVE)
                .collect();
            assert_eq!(ours.len(), 1, "{:?} {:?}\n{}", m, w, text);
            assert_eq!(ours[0].node, Some(NodeId::new(node)), "{:?}", m);
            assert!(ours[0].text.contains(want), "{:?} {:?}", m, ours[0].text);
        }
    }
}

/// hvcc mode keeps its refusal (hvcc drops the box and its connections) and emits no `unsent-receive` warning.
#[test]
fn an_unmatched_signal_read_stays_refused_in_hvcc_mode() {
    for (text, _, _, refusal) in cases() {
        let (r, w) = render(&text, CompatMode::Hvcc);
        match r {
            Ok(_) => panic!("hvcc mode compiled:\n{}", text),
            Err(e) => assert!(e.contains(refusal), "{}\n{}", e, text),
        }
        assert!(!w.iter().any(|x| x.name == warn::UNSENT_RECEIVE), "{:?}", w);
    }
}

/// A read with a connected writer keeps its plan and warns nothing: `osc~ -> s~ zz` beside the `r~ zz` chain.
#[test]
fn a_matched_signal_read_does_not_warn() {
    let text = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 150 20 r~ zz;\n#X obj 150 60 +~ 0.25;\n\
                #X obj 280 100 dac~;\n#X obj 20 60 s~ zz;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 0 0 3 1;\n#X connect 0 0 4 0;\n";
    for m in PD_MODES {
        let (r, w) = render(text, m);
        assert!(r.is_ok(), "{:?}", r);
        assert!(!w.iter().any(|x| x.name == warn::UNSENT_RECEIVE), "{:?}", w);
    }
}

/// An unmatched read whose outlet feeds nothing has no effect: it reads zero and warns nothing, in every mode.
#[test]
fn an_unmatched_signal_read_with_no_outgoing_connection_does_not_warn() {
    let text = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 150 20 r~ zz;\n#X obj 280 20 catch~ yy;\n\
                #X obj 280 100 dac~;\n#X connect 0 0 3 0;\n";
    for m in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let (r, w) = render(text, m);
        assert!(r.is_ok(), "{:?} {:?}", m, r);
        assert!(
            !w.iter().any(|x| x.name == warn::UNSENT_RECEIVE),
            "{:?} {:?}",
            m,
            w
        );
    }
    for m in PD_MODES {
        let plan = SendRecvPlan::build(&patch(text, m)).expect("plans");
        assert_eq!(
            plan.reads.get(&NodeId::new(1)),
            Some(&ReadKind::Zero),
            "{:?}",
            m
        );
        assert_eq!(
            plan.reads.get(&NodeId::new(2)),
            Some(&ReadKind::Zero),
            "{:?}",
            m
        );
    }
}
