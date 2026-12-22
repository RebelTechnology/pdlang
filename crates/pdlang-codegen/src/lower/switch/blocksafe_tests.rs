//! A `block~` that reblocks a canvas holding a signal object is refused in libpd / pdlang mode (vanilla Pd delays such
//! a canvas's output by N - 64 samples, `src/d_ugen.c` `block_prolog` / `block_epilog`, `src/g_io.c`
//! `vinlet_doprolog` / `voutlet_doepilog`); hvcc mode ignores `block~` as hvcc does. The probes are in
//! `crates/pdlang-codegen/testdata/blocksafe/`.
use crate::lower::switch::BLOCK_REBLOCK_REFUSAL;
use crate::lower::*;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const A: &str = include_str!("../../../testdata/blocksafe/p242a_block256.pd");
const B: &str = include_str!("../../../testdata/blocksafe/p242b_block256_root.pd");
const C: &str = include_str!("../../../testdata/blocksafe/p242c_overlap.pd");
const D: &str = include_str!("../../../testdata/blocksafe/p242d_resample.pd");
const E: &str = include_str!("../../../testdata/blocksafe/p242e_nested.pd");
const F: &str = include_str!("../../../testdata/blocksafe/p242f_control_only.pd");
const G: &str = include_str!("../../../testdata/blocksafe/p242g_keep64.pd");
const H: &str = include_str!("../../../testdata/blocksafe/p242h_switch256.pd");

fn patch(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &patch(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// The IR text of the patch's module (a refusal is an `Err`).
fn ir(text: &str, mode: CompatMode) -> Result<String, Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &patch(text, mode), None)
        .map(|m| m.print_to_string().to_string())
}

fn refusal(text: &str, mode: CompatMode) -> String {
    lower(text, mode).expect_err("refused").into_text()
}

/// A `block~` refusal names the box, says it reblocks and names one signal object.
fn assert_block_refusal(e: &str, node: usize, sig: &str, sig_node: usize) {
    assert!(
        e.contains(&format!("`block~` (node {})", node)),
        "box not named: {}",
        e
    );
    assert!(e.contains(BLOCK_REBLOCK_REFUSAL), "text: {}", e);
    assert!(
        e.contains(&format!("`{}` (node {})", sig, sig_node)),
        "signal object not named: {}",
        e
    );
}

#[test]
fn a_reblocking_subpatch_over_the_stateless_signal_classes_is_a_region() {
    // p242a (`inlet~ -> outlet~` under `block~ 256`) and p242c (`block~ 512 4`) are reblocked canvases of the classes a
    // region lowers (`unit/region.rs`): both lower.
    for mode in PD_MODES {
        lower(A, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        lower(C, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

#[test]
fn a_reblocking_subpatch_over_another_signal_class_names_it() {
    // The same canvas with a `print~` in it: the first signal object outside the region's classes is named.
    let base = pdlang_front::pdparse::SUB_BASE;
    let text = A.replace(
        "#X obj 10 60 outlet~;",
        "#X obj 10 60 outlet~;\n#X obj 10 30 print~ x;",
    );
    for mode in PD_MODES {
        assert_block_refusal(&refusal(&text, mode), base + 3, "print~", base + 2);
    }
}

#[test]
fn a_reblocking_block_at_the_root_is_refused() {
    for mode in PD_MODES {
        assert_block_refusal(&refusal(B, mode), 1, "osc~", 0);
    }
}

#[test]
fn a_resampling_block_over_an_oscillator_is_refused_by_name() {
    // `block~ 256 1 0.3` over an `osc~`: the oscillator is a region class, so the refusal is the resampling argument's
    // (down-sampling by 3, no power of two).
    let base = pdlang_front::pdparse::SUB_BASE;
    for mode in PD_MODES {
        let e = refusal(D, mode);
        assert!(
            e.contains(&format!("`block~` (node {})", base + 2)),
            "{}",
            e
        );
        assert!(e.contains("resamples"), "{}", e);
        assert!(
            e.contains("resamples down by 3, a factor that is not a power of two"),
            "{}",
            e
        );
        // Up-sampling, at one run every two ticks and at two runs a tick, and down-sampling by 2 at one run every
        // eight ticks, the same canvas lowers.
        for block in ["block~ 256 1 2", "block~ 64 1 2", "block~ 256 1 0.5"] {
            lower(&D.replace("block~ 256 1 0.3", block), mode)
                .unwrap_or_else(|e| panic!("{:?} {}: {}", mode, block, e));
        }
    }
}

#[test]
fn a_signal_object_two_canvases_below_is_checked_against_the_region_classes() {
    // The inner canvas's `osc~` and `outlet~` are region classes: the nested plain canvas lowers as part of the region.
    for mode in PD_MODES {
        lower(E, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let text = E.replace("osc~ 440;", "osc~ 440;\n#X obj 10 90 print~ x;");
        let e = refusal(&text, mode);
        assert!(e.contains("`block~` (node"), "{}", e);
        assert!(e.contains(BLOCK_REBLOCK_REFUSAL), "{}", e);
        assert!(e.contains("`print~` (node"), "{}", e);
        assert!(!e.contains("(node 0)"), "{}", e);
    }
}

#[test]
fn a_reblocking_block_over_control_objects_stays_lowered() {
    for mode in PD_MODES {
        lower(F, mode).expect("lowered");
    }
}

#[test]
fn signal_objects_outside_the_reblocked_canvas_do_not_count() {
    // The root's `osc~ -> dac~` is above and beside the sub-patch, not below its `block~ 128`.
    let text = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n\
                #N canvas 0 0 450 300 ctl 0;\n#X obj 10 10 inlet;\n#X obj 10 40 samplerate~;\n\
                #X obj 10 70 outlet;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X restore 10 50 pd ctl;\n#X obj 200 10 loadbang;\n#X obj 200 40 print R;\n\
                #X connect 0 0 1 0;\n#X connect 3 0 2 0;\n#X connect 2 0 4 0;\n";
    for mode in PD_MODES {
        lower(text, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        // The same box at the root, beside the same `osc~`, reblocks it.
        let root = text.replace(
            "#X obj 200 40 print R;",
            "#X obj 200 40 print R;\n#X obj 10 130 block~ 128;",
        );
        let e = refusal(&root, mode);
        assert!(e.contains(BLOCK_REBLOCK_REFUSAL), "{:?}: {}", mode, e);
    }
}

#[test]
fn a_block_that_keeps_64_stays_lowered_and_is_output_neutral() {
    for mode in PD_MODES {
        lower(G, mode).expect("lowered");
        // The same patch without the `block~` box (the box stays in place, only its text changes, so node numbers and
        // wires are the same) builds the same module.
        let plain = G.replace("block~ 64", "print neutral");
        assert_eq!(
            ir(G, mode).expect("lowered"),
            ir(&plain, mode).expect("lowered")
        );
    }
    // Every spelling of "does not reblock" is accepted over signals.
    for args in ["", " 64", " 0", " 64 1 1", " 0 0 0 0"] {
        let text = G.replace("block~ 64", &format!("block~{}", args));
        for mode in PD_MODES {
            lower(&text, mode).unwrap_or_else(|e| panic!("`block~{}`: {}", args, e));
        }
    }
    // Every spelling of "reblocks" is refused over signals at the root (the whole patch's tick).
    for args in [
        " 32",
        " 128",
        " 64 2",
        " 64 1 2",
        " 64 1 0.5",
        " 64 1 1 1",
        " 128 1 0 0",
        " foo",
    ] {
        let text = G.replace("block~ 64", &format!("block~{}", args));
        for mode in PD_MODES {
            let e = refusal(&text, mode);
            assert!(
                e.contains("`block~` (node 1)") && e.contains(BLOCK_REBLOCK_REFUSAL),
                "`block~{}`: {}",
                args,
                e
            );
        }
    }
}

#[test]
fn a_patch_that_trips_both_the_block_and_the_samplerate_refusal_gets_the_block_one() {
    // `block~ 64 1 3` (an up-sampling that is not a power of two) over a `samplerate~` AND an `osc~`: the `block~` refusal
    // runs first (the front-end rewrite chain, before the control layer's `samplerate~` lowering). Without a signal
    // object the `samplerate~` refusal is the one that fires.
    let text = |extra: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 print;\n\
             #X obj 0 0 block~ 64 1 3;\n{extra}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        )
    };
    for mode in PD_MODES {
        let e = refusal(&text("#X obj 0 0 osc~ 440;\n"), mode);
        assert!(e.contains(BLOCK_REBLOCK_REFUSAL), "{}", e);
        assert!(!e.contains("multiplies the sample rate"), "{}", e);
        let e = refusal(&text(""), mode);
        assert!(e.contains("multiplies the sample rate"), "{}", e);
    }
}

/// A sub-patch `switch~ 256` is a region with on / off; with no source into it, it stays off: its region never runs, so
/// the module reads no flag cell.
#[test]
fn a_reblocking_switch_with_no_source_builds_as_an_idle_region() {
    for mode in PD_MODES {
        let m = ir(H, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(m.contains("reg0_slot"), "{:?}: no region", mode);
        assert!(!m.contains("reg.sw.flag"), "{:?}: a flag is read", mode);
        lower(H, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

#[test]
fn hvcc_mode_ignores_block_as_before() {
    // hvcc ignores `block~` (`NEUTRAL_UNCONNECTED`): the probes the pd modes refuse build in hvcc mode, and no hvcc
    // result is the new refusal. (That the module is the one the code before this refusal built was checked by
    // compiling each probe with the base and the branch binary and comparing the emitted IR.)
    for (name, text) in [("a", A), ("b", B), ("c", C), ("d", D), ("e", E), ("h", H)] {
        match ir(text, CompatMode::Hvcc) {
            Ok(m) => assert!(!m.is_empty(), "{}", name),
            Err(e) => assert!(!e.text().contains(BLOCK_REBLOCK_REFUSAL), "{}: {}", name, e),
        }
    }
    for (name, text) in [("a", A), ("b", B)] {
        lower(text, CompatMode::Hvcc).unwrap_or_else(|e| panic!("{}: {}", name, e));
    }
}

#[test]
fn the_gated_probes_that_reblock_control_objects_are_not_refused() {
    // Every `samplerate~` patch of the compliance suite's p238 rows (with the `p238_srabs.pd` / `p238_srblk.pd`
    // abstractions) and every `switch~` / `route` patch of its p155 and p341 rows (`tests/cases/vanobj.mk`, with the
    // `p155gabs.pd` abstraction): none trips the new refusal.
    let root = env!("CARGO_MANIFEST_DIR");
    let mut files = Vec::new();
    let suite = format!("{}/../../tests/patches/vanobj", root);
    for f in std::fs::read_dir(&suite).expect("tests/patches/vanobj") {
        let f = f.expect("entry").path();
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("p238") || name.starts_with("p155") || name.starts_with("p341") {
            files.push(f);
        }
    }
    let mut seen = 0;
    for f in files {
        if f.extension().map(|e| e != "pd").unwrap_or(true) {
            continue;
        }
        let text = std::fs::read_to_string(&f).expect("reads");
        for mode in PD_MODES {
            if let Err(e) = lower(&text, mode) {
                assert!(
                    !e.text().contains(BLOCK_REBLOCK_REFUSAL),
                    "{} {:?}: {}",
                    f.display(),
                    mode,
                    e
                );
            }
        }
        seen += 1;
    }
    assert!(seen >= 20, "only {} probes read", seen);
}
