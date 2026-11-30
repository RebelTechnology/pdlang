//! The pd modes' `vcf~` in tick runs (`eval::PD_TICK_RUN_KEY`): on the root canvas its samples store the unflushed
//! state and take no block count (`kernels::pd_vcf_step`'s `run`), and the run that ends a tick flushes the stored
//! re / im (`PD_BIGORSMALL`, d_osc.h:185-188), as for a pd `cpole~`; a cut tick keeps the per-sample count (a
//! `vcf~` in a `switch~` canvas is refused, so none runs switched). The output is Pd's bit for bit (`pdvcf_cycle120_tests::model`) in the block loop of a patch with
//! a control plan, for every split of the samples into host calls (the sample loop's own tick-run header is
//! `pdvcf_cycle120_tests::pd_vcf_flushes_state_once_per_block`).
use super::super::pdvcf_cycle120_tests::{model, run, same, MODES};
use super::super::*;
use super::noalias_tests::ctx_module;
use pdlang_front::pdparse::CompatMode;

/// The ctx module's IR (the module borrows the context, so its text is taken before the context drops).
#[allow(clippy::let_and_return)]
fn ctx_text(text: &str, mode: CompatMode) -> String {
    let c = Context::create();
    let m = pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), || {
        ctx_module(&c, text, mode, DEFAULT_MAX_SR)
    });
    let s = m.print_to_string().to_string();
    s
}

/// The root canvas's vcf~ flushes at the run end (`tr.flush`) and counts nothing per sample (`pdvcf_end`), in the
/// sample loop and the block loop; the root's vcf~ of a patch whose tick is cut by a `block~` unit counts and flushes
/// per sample.
#[test]
fn only_the_root_tick_run_moves_the_vcf_flush() {
    let root = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 10;\n#X obj 10 40 vcf~ 2;\n#X obj 10 70 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n";
    let blk = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 10;\n#X obj 10 40 vcf~ 2;\n#X obj 10 70 dac~;\n\
               #X obj 100 10 r pin;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n\
               #X connect 3 0 1 2;\n";
    let cut = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 10;\n#N canvas 0 0 450 300 r 0;\n\
               #X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 128;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n\
               #X obj 100 10 vcf~ 2;\n#X connect 0 0 3 0;\n#X connect 0 0 3 1;\n#X connect 3 0 1 0;\n\
               #X connect 1 0 2 0;\n#X connect 3 0 2 1;\n";
    for mode in MODES {
        for (what, text, loop_hdr) in [("root", root, "tr.hdr:"), ("blk", blk, "blk.hdr:")] {
            let s = ctx_text(text, mode);
            assert!(
                s.contains("pdvcf_re")
                    && s.contains(loop_hdr)
                    && s.contains("tr.flush:")
                    && !s.contains("pdvcf_end"),
                "{} {:?}\n{}",
                what,
                mode,
                s
            );
        }
        let s = ctx_text(cut, mode);
        assert!(
            s.contains("pdvcf_re") && s.contains("pdvcf_end"),
            "cut {:?}\n{}",
            mode,
            s
        );
    }
}

/// The once-per-tick flush in the block loop (an `[r pin]` host receive into q, never sent): a 1e-20 input keeps the
/// state below 2^-64, so the flush after each tick's last sample changes the output; Pd's output bit for bit for
/// host calls of a tick, of less than one, across tick ends and of one frame.
#[test]
fn the_block_loop_vcf_flushes_at_each_ticks_end() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1e-20;\n#X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 1;\n\
              #X obj 0 0 dac~;\n#X obj 0 0 r pin;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
              #X connect 2 1 3 1;\n#X connect 4 0 2 2;\n";
    let n = 64 * 40;
    let x = vec![1e-20f32; n];
    let c = vec![1000f32; n];
    let (ml, mr) = model(&x, &c, |_| 1.0, 48000.0, true);
    let (nl, _) = model(&x, &c, |_| 1.0, 48000.0, false);
    assert!(
        (0..n).any(|i| ml[i].to_bits() != nl[i].to_bits()),
        "the flush matters for this input"
    );
    for mode in MODES {
        assert!(
            ctx_text(pd, mode).contains("blk.hdr:"),
            "{:?}: block loop",
            mode
        );
        for part in [64, 48, 100, 37, 1] {
            let (l, r) =
                pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), || {
                    run(pd, mode, 48000.0, part)
                });
            same(&l, &ml, &format!("{:?} part {} out1", mode, part));
            same(&r, &mr, &format!("{:?} part {} out2", mode, part));
        }
    }
}
