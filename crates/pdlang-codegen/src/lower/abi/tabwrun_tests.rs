//! `tabwrite~`'s per-message and per-tick work kept off the sample loop's every-iteration path (thumbv7em -O2, the
//! OWL build), on `harness/testdata/loop-census/plc_tabwrite.pd`: hvcc mode decodes a command (its `llvm.trunc`, a
//! `truncf` call on the Cortex-M4) where the queue stores it, so the loop only tests the pending flag, and writes and
//! steps the head behind the `head < n` branch; the pd modes apply a command in the block loop's run header, take a
//! sample's place in the tick from the run (no tick counter in the slot) and commit a tick's writes at the run's end.
use super::hdrtick_tests::sites_where;
use super::noalias_tests::m7_o2;
use pdlang_front::pdparse::CompatMode;

/// `adc~ -> tabwrite~ plct` (1024 points), `[r pin] -> [t b]` into it (`plc_tabwrite.pd`).
const PTABWRITE: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #N canvas 0 0 450 300 (subpatch) 0;\n#X array plct 1024 float 1;\n#A 0 0.5 -0.25 0.75 1 0.125;\n\
    #X coords 0 1 1024 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n#X obj 20 110 r pin;\n#X obj 20 140 t b;\n\
    #X obj 20 170 tabwrite~ plct;\n#X connect 0 0 5 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
    #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

/// [`PTABWRITE`] with `[f] -> [start $1(` in place of the `[t b]`: an onset known only at run time (a bang's is the
/// constant 0, whose decode folds away).
fn ptabwrite_on() -> String {
    "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #N canvas 0 0 450 300 (subpatch) 0;\n#X array plct 1024 float 1;\n#A 0 0.5 -0.25 0.75 1 0.125;\n\
    #X coords 0 1 1024 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n#X obj 20 110 r pin;\n#X obj 20 140 f;\n\
    #X msg 20 155 start \\$1;\n#X obj 20 170 tabwrite~ plct;\n#X connect 0 0 6 0;\n#X connect 3 0 4 0;\n\
    #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"
        .to_string()
}

/// Whether an IR line defines or stores the value named `%<name>` (a value LLVM renames keeps its stem).
fn defines(l: &str, name: &str) -> bool {
    l.starts_with(&format!("%{} =", name)) || l.starts_with(&format!("%{}.", name))
}

/// hvcc mode: no decode in a block on every iteration (the trunc is the queue's, at delivery); the flag's test and the
/// head's `head < n` test are, and the write, the step and the head store sit behind them.
#[test]
fn hvcc_tabwrite_decode_and_idle_are_off_the_every_iteration_path() {
    for (text, runtime_onset) in [(PTABWRITE.to_string(), false), (ptabwrite_on(), true)] {
        let ir = m7_o2(&text, CompatMode::Hvcc);
        assert!(
            ir.contains("hvtabw0_"),
            "not the hvcc tabwrite~ path\n{}",
            ir
        );
        // The decode is in the queue's dispatch (a function of its own unless inlined into the delivery).
        let (tr, tr_out) = sites_where(&ir, |l| l.contains("@llvm.trunc.f32("));
        if runtime_onset {
            assert!(ir.contains("@llvm.trunc.f32("), "no decode\n{}", ir);
        }
        assert!(
            tr.iter().all(|(_, every)| !every),
            "a decode on every iteration: {:?} ({} outside)\n{}",
            tr,
            tr_out,
            ir
        );
        let every = |name: &str| {
            let (s, _) = sites_where(&ir, |l| defines(l, name));
            assert!(!s.is_empty(), "no `%{}` in the sample loop\n{}", name, ir);
            s.iter().all(|(_, e)| *e)
        };
        assert!(every("hvtabw0_pend"), "the pending test is per sample");
        assert!(every("hvtabw0_rec"), "the head test is per sample");
        assert!(!every("hvtabw0_hd"), "the head's reload is behind the flag");
        assert!(!every("hvtabw0_h2"), "the head's step is behind `head < n`");
        for v in ["hvtabw0_st", "hvtabw0_sp", "hvtabw0_safe", "hvtabw0_wi"] {
            let (s, _) = sites_where(&ir, |l| defines(l, v));
            assert!(s.is_empty(), "`%{}` in the sample loop: {:?}", v, s);
        }
    }
}

/// libpd and pdlang mode: no decode, tick counter or tick-end test inside the sample loop; the run header decodes
/// and the run end commits.
#[test]
fn pd_tabwrite_decode_and_tick_are_outside_the_sample_loop() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // A bang's onset is the constant 0, so only the run-time onset leaves a `trunc` to find.
        let ir = m7_o2(&ptabwrite_on(), mode);
        let plain = m7_o2(PTABWRITE, mode);
        assert!(
            ir.contains("tabw0_"),
            "{:?}: not the pd tabwrite~ path\n{}",
            mode,
            ir
        );
        let (tr, tr_out) = sites_where(&ir, |l| l.contains("@llvm.trunc.f32("));
        assert!(
            tr.is_empty(),
            "{:?}: a decode in the sample loop: {:?}",
            mode,
            tr
        );
        assert!(
            tr_out > 0,
            "{:?}: no decode in the run header\n{}",
            mode,
            ir
        );
        for ir in [&ir, &plain] {
            for v in [
                "tabw0_flag",
                "tabw0_on",
                "tabw0_k1",
                "tabw0_k2",
                "tabw0_last",
                "tabw0_csi",
            ] {
                let (s, _) = sites_where(ir, |l| defines(l, v));
                assert!(
                    s.is_empty(),
                    "{:?}: `%{}` in the sample loop: {:?}",
                    mode,
                    v,
                    s
                );
            }
            let (ticks, _) = sites_where(ir, |l| {
                l.contains(", 63") && (l.contains(" and i32 ") || l.contains("icmp eq i32"))
            });
            assert!(
                ticks.is_empty(),
                "{:?}: a tick test in the sample loop: {:?}",
                mode,
                ticks
            );
            let (staged, _) = sites_where(ir, |l| l.starts_with("store float %tabw0_v,"));
            assert!(
                !staged.is_empty() && staged.iter().all(|(_, e)| *e),
                "{:?}: the staged write is not per sample: {:?}",
                mode,
                staged
            );
            // The commit's loop (its staged index's load) is outside the sample loop.
            assert!(ir.contains("%tabw0_csi"), "{:?}: no commit\n{}", mode, ir);
        }
    }
}
