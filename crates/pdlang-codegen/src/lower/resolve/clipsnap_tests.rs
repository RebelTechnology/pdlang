//! libpd / pdlang mode: a `snapshot~` on the run-time queue (banged by a `metro`) reading a `clip~` whose bound a
//! message sets. The bound's message-driven `sig~` (`expand_clip_controls`) is in the queue plan's `sigs`, so
//! `resolve_sig` reads it from its queue cell instead of refusing a connected `sig~`; hvcc mode keeps its refusal
//! text. The control side: `crates/pdlang-control/src/control/clipsnap_tests.rs`; the gated rows against libpd:
//! `tests/cases/clipsnap.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

/// `loadbang -> metro 50 -> [t b b]`, its right outlet banging `snapshot~ -> print X`; `osc~ 330 -> clip~ 0 ->
/// <mid> snapshot~` and `-> *~ 0.1 -> dac~`; the metro also sends `[1(` to the `clip~`'s upper bound (inlet 2).
/// `mid` true puts a `*~ 1` between the `clip~` and the `snapshot~`.
fn patch(mid: bool) -> String {
    let mut s = String::from(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 t b b;\n\
         #X obj 20 110 snapshot~;\n#X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#X obj 20 200 clip~ 0;\n\
         #X msg 20 230 1;\n#X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 1 0 7 0;\n\
         #X connect 7 0 6 2;\n#X connect 6 0 8 0;\n#X connect 8 0 9 1;\n",
    );
    if mid {
        s.push_str("#X obj 120 200 *~ 1;\n#X connect 6 0 10 0;\n#X connect 10 0 3 0;\n");
    } else {
        s.push_str("#X connect 6 0 3 0;\n");
    }
    s
}

fn build(text: &str, compat: CompatMode) -> Result<String, Diag> {
    let ctx = Context::create();
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = compat;
    build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        .map(|m| m.print_to_string().to_string())
}

#[test]
fn a_queue_snapshot_of_a_message_bounded_clip_builds_in_the_pd_modes() {
    for mid in [false, true] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir =
                build(&patch(mid), mode).unwrap_or_else(|e| panic!("{:?} {}: {}", mode, mid, e));
            assert!(ir.contains("define"), "{:?} {}", mode, mid);
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    for (mid, nodes) in [(false, "min~ (node 10)"), (true, "min~ (node 11)")] {
        let e = build(&patch(mid), CompatMode::Hvcc).expect_err("hvcc mode refuses it");
        assert!(
            e.text().starts_with(&format!(
                "{} has no scalar arg and no signal on inlet 1: sig~ ",
                nodes
            )),
            "{}",
            e
        );
        assert!(
            e.text()
                .contains("sig~ has only a control inlet (runtime value)"),
            "{}",
            e
        );
    }
}
