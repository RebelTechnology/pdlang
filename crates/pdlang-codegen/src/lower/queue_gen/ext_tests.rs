//! The outlet hook's fall-through (`ext_out_fn`, docs/DESIGN-compat.md `ext-outlet-shape`): a message from an outlet
//! with an arm that matches none of its arms calls the runtime's post, `pdlang_ext_shape_drop(block, inst, outlet)`,
//! which posts once per instance (externals/test_extrt_shape.c); a message from an outlet with no arm (nothing
//! connected to it) goes nowhere, with no post, as in Pd. Both pd modes, on the IR of the ctx module.

use inkwell::context::Context;
use pdlang_control::control::ExtClass;
use pdlang_front::pdparse::{self, CompatMode};

/// `pfxsplit`: a control class of two float outlets (`harness/testdata/extpath/fixtures/`).
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../harness/testdata/extpath/fixtures"
);

/// A `metro` sending a float into `pfxsplit` (box 3), its outlets `outs` each into a `print` of their own.
fn patch(outs: &[usize]) -> String {
    let mut s = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X obj 0 30 metro 25;\n#X obj 0 60 f 3;\n\
#X obj 0 90 pfxsplit;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        .to_string();
    for (k, o) in outs.iter().enumerate() {
        s.push_str(&format!(
            "#X obj 0 {} print o{};\n#X connect 3 {} {} 0;\n",
            120 + 30 * k,
            o,
            o,
            4 + k
        ));
    }
    s
}

/// The ctx module's IR of `text` in `mode`.
fn ir(text: &str, mode: CompatMode) -> String {
    ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxsplit"]).expect("the fixture loads");
    let ctx = Context::create();
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    let m = crate::lower::build_ctx_module_from_graph_opts(
        &ctx,
        "t",
        &p,
        None,
        crate::lower::DEFAULT_MAX_SR,
    )
    .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    let s = m.print_to_string().to_string();
    // the module borrows the context: dropped first
    drop(m);
    s
}

/// The body of the function `name` in `ir`.
fn body<'a>(ir: &'a str, name: &str) -> &'a str {
    let at = ir
        .find(&format!("define internal void @{}(", name))
        .unwrap_or_else(|| panic!("no {}\n{}", name, ir));
    let end = ir[at..].find("\n}\n").expect("the function's end");
    &ir[at..at + end]
}

/// The outlet numbers the hook's fall-through compares with before it posts.
fn drop_outlets(f: &str) -> Vec<String> {
    f.lines()
        .filter(|l| l.contains("%xo.d") && l.contains("icmp eq i32"))
        .map(|l| l.rsplit(", ").next().unwrap_or("").trim().to_string())
        .collect()
}

/// A connected outlet's message of a count no arm has reaches the runtime's post, called once in the hook, past every
/// arm, for that outlet alone: the unconnected outlet 0 has no arm and no post.
#[test]
fn a_message_no_arm_of_its_outlet_takes_calls_the_runtimes_post() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[1]), mode);
        let f = body(&ir, "pdlang_q_xo0");
        assert_eq!(
            f.matches("call void @pdlang_ext_shape_drop(").count(),
            1,
            "{:?}\n{}",
            mode,
            f
        );
        assert_eq!(drop_outlets(f), vec!["1"], "{:?}\n{}", mode, f);
        // the post comes after the arm, on the fall-through of its match
        let arm = f.find("\narm:").expect("an arm");
        let post = f.find("\ndrop:").expect("the drop block");
        assert!(arm < post, "{:?}\n{}", mode, f);
        assert!(
            ir.contains("declare void @pdlang_ext_shape_drop(ptr, i32, i32)"),
            "{:?}",
            mode
        );
    }
}

/// Both outlets connected: the fall-through posts for a message from either; one call of the post still.
#[test]
fn every_outlet_with_an_arm_reaches_the_post() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[0, 1]), mode);
        let f = body(&ir, "pdlang_q_xo0");
        assert_eq!(drop_outlets(f), vec!["0", "1"], "{:?}\n{}", mode, f);
        assert_eq!(
            f.matches("call void @pdlang_ext_shape_drop(").count(),
            1,
            "{:?}",
            mode
        );
    }
}

/// No outlet connected: the hook has no arm, so every message goes nowhere with no post, and the module does not
/// import the post.
#[test]
fn a_hook_with_no_arm_never_posts() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[]), mode);
        let f = body(&ir, "pdlang_q_xo0");
        assert!(!f.contains("pdlang_ext_shape_drop"), "{:?}\n{}", mode, f);
        assert!(!ir.contains("@pdlang_ext_shape_drop("), "{:?}", mode);
    }
}
