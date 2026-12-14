//! libpd / pdlang-mode `bang~` (Pd's per-tick clock on the run-time queue): what it is not built with is refused by a
//! text that names it, in both modes. The lowering itself is checked against libpd by the compliance suite's `p247`
//! rows (`tests/cases/vanobj.mk`, patches in `tests/patches/vanobj`).
use super::*;
use pdlang_front::pdparse::CompatMode;

const HEAD: &str = "#N canvas 0 0 450 300 12;\n";
const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The refusal of `text` in `mode` (the ctx module's build).
fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR)
        .expect_err("refused")
        .into_text()
}

/// Whether `text` builds in `mode`.
fn builds(text: &str, mode: CompatMode) -> bool {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let ok = build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR).is_ok();
    ok
}

/// `osc~ -> [unit] -> dac~`, with a `bang~ -> print` beside it when `bang` is set.
fn unit_patch(bang: bool) -> String {
    let mut s = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n#X obj 10 90 dac~;\n",
        HEAD
    );
    if bang {
        s.push_str("#X obj 100 10 bang~;\n#X obj 100 50 print B;\n");
    }
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n");
    if bang {
        s.push_str("#X connect 3 0 4 0;\n");
    }
    s
}

/// A `bang~ -> print` in a sub-patch that holds `inner` (`block~ 256`, `switch~`), beside `osc~ -> dac~`.
fn in_sub(inner: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 {};\n\
         #X obj 10 50 bang~;\n#X obj 10 90 print B;\n#X connect 1 0 2 0;\n#X restore 100 10 pd sub;\n\
         #X connect 0 0 1 0;\n",
        HEAD, inner
    )
}

/// `bang~ -> print` and a `loadbang` into `sender`, beside `osc~ -> dac~`.
fn with_sender(sender: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n#X obj 100 10 bang~;\n#X obj 100 50 print B;\n\
         #X obj 200 10 loadbang;\n{}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
        HEAD, sender
    )
}

#[test]
fn a_bang_tilde_beside_a_block_unit_builds() {
    // A cut tick calls the clock kernels in its last segment, after the tick's units, at the tick's last sample.
    for mode in MODES {
        assert!(builds(&unit_patch(true), mode), "{:?}", mode);
        assert!(builds(&unit_patch(false), mode), "{:?}", mode);
    }
}

#[test]
fn a_bang_tilde_in_a_reblocked_or_switched_canvas_is_refused_by_name() {
    for mode in MODES {
        // `block~ 256` is refused first, by the `block~` text (it names the first signal object it would reblock),
        // before `bang~`'s own. (`pdparse::parse_patch` keeps the sub-patch's boxes on the root canvas, so this
        // `block~` is the root's; a `bang~` in a region builds: `lower/unit/regionctl_tests.rs`.)
        let e = refusal(&in_sub("block~ 256"), mode);
        assert!(
            e.contains("`block~`")
                && e.contains("reblocks its canvas")
                && e.contains("it would reblock the signal object")
                && !e.contains("`bang~` inside"),
            "{:?}: {}",
            mode,
            e
        );
        // `switch~` is refused by the `bang~`'s own text
        let e = refusal(&in_sub("switch~"), mode);
        assert!(
            e.contains("`bang~` inside a `switch~` canvas is not built"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_bang_tilde_beside_a_dsp_message_is_refused_by_name() {
    for mode in MODES {
        // `; pd dsp 0` (and `dsp 0.5`, which Pd's `glob_dsp` reads as the integer 0, and `dsp $1`) in a message box;
        // no earlier text refuses it, the control crate handles no `dsp` message that can stop the computation
        for m in ["dsp 0", "dsp 0.5", "dsp \\$1", "dsp 1 \\; pd dsp 0"] {
            let e = refusal(
                &with_sender(&format!("#X msg 200 50 \\; pd {};\n", m)),
                mode,
            );
            assert!(
                e.contains("`bang~` in a patch with a message to Pd's `pd` receiver")
                    && e.contains("pdlang handles no `dsp` message"),
                "{:?} {}: {}",
                mode,
                m,
                e
            );
        }
        // `; pd dsp 1` starts the computation only when it is off, and a compiled patch's is on from its first block:
        // the patch builds as the one with a plain send
        assert!(
            builds(&with_sender("#X msg 200 50 \\; pd dsp 1;\n"), mode),
            "{:?} dsp 1",
            mode
        );
        // `[s pd]` too
        let e = refusal(&with_sender("#X obj 200 50 s pd;\n"), mode);
        assert!(
            e.contains("`bang~` in a patch with a message to Pd's `pd` receiver"),
            "{:?}: {}",
            mode,
            e
        );
        // and the same patch with a plain send builds
        assert!(
            builds(&with_sender("#X obj 200 50 s other;\n"), mode),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_connection_into_bang_tilde_is_refused_by_name() {
    for mode in MODES {
        let text = format!(
            "{}#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n#X obj 100 10 bang~;\n#X obj 100 50 print B;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n",
            HEAD
        );
        let e = refusal(&text, mode);
        assert!(
            e.contains("`bang~`")
                && e.contains("a connection into `bang~`'s inlet is not supported"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
