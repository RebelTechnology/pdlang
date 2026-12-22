//! A constant `set` that leaves a signal reader `tabread~` / `tabread4~` with no array, in libpd / pdlang mode: a `set`
//! naming no table of the patch, a `set` with no argument and a `set` with a float argument. Pd's `arrayvec_set`
//! (src/d_array.c at f009fd8d) runs each: the first posts "NAME: no such array" at the `set` (`arrayvec_testvec`), the
//! float posts "expected symbolic array name, got number instead", the bare `set` posts nothing, and the reader then
//! reads 0 (`tabread_tilde_perform`) until a later `set` names a table. `pd_tab_names_impl` (prims.rs) puts the empty
//! name `""` among the reader's candidates; the queue's `set` arms (qsim.rs `send_sig_tabsel`) store its index in the
//! selector cell and post; codegen gives that candidate no points (lower/eval/tabsig.rs `pd_table_w`). The control
//! readers and `tabwrite~` keep their refusals of the same `set`s, and hvcc mode is unchanged. The audio and traces vs
//! libpd are the rows of tests/cases/tabset.mk, whose patches these bodies copy.
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Tables `tsa` (8 points) and `tsb` (16) (nodes 0, 1), `phasor~ 110` (2) -> `*~ 8` (3) -> the reader (6) -> `*~ 0.1`
/// (4) -> `dac~` (5), then `tail` from node 7 on and `edges` after the signal chain's.
fn patch(reader: &str, tail: &str, edges: &str, mode: CompatMode) -> Patch {
    let text = format!(
        "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array tsa 8 float 1;\n\
         #A 0 0.1 0.2 0.3 0.4 0.5 0.6 0.7 0.8;\n#X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 20 20 graph;\n\
         #N canvas 0 0 450 300 (subpatch) 0;\n#X array tsb 16 float 1;\n\
         #A 0 0.9 0.8 0.7 0.6 0.5 0.4 0.3 0.2 0.1 0 -0.1 -0.2 -0.3 -0.4 -0.5 -0.6;\n\
         #X coords 0 1 16 -1 200 140 1 0 0;\n#X restore 20 50 graph;\n#X obj 20 80 phasor~ 110;\n\
         #X obj 20 110 *~ 8;\n#X obj 20 140 *~ 0.1;\n#X obj 20 170 dac~;\n#X obj 20 200 {reader} tsa;\n{tail}\
         #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n#X connect 3 0 6 0;\n#X connect 6 0 4 0;\n\
         {edges}"
    );
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

/// The loadbang shape (a selector target builds on the queue):`loadbang` (7) -> `[msg(` (8) -> the reader; an idle `r pin` (9).
fn static_patch(reader: &str, msg: &str, mode: CompatMode) -> Patch {
    patch(
        reader,
        &format!("#X obj 20 230 loadbang;\n#X msg 20 260 {msg};\n#X obj 20 290 r pin;\n"),
        "#X connect 7 0 8 0;\n#X connect 8 0 6 0;\n",
        mode,
    )
}

/// The queue shape: `r pin` (7) -> `delay 10` (8) -> `[msg(` (9) -> the reader.
fn queue_patch(reader: &str, msg: &str, mode: CompatMode) -> Patch {
    patch(
        reader,
        &format!("#X obj 20 230 r pin;\n#X obj 20 260 delay 10;\n#X msg 20 290 {msg};\n"),
        "#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 6 0;\n",
        mode,
    )
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// A print `label: atoms`, the atoms joined by one space as Pd's console writes them.
fn line(label: &str, atoms: &[TVal]) -> String {
    format!(
        "{}: {}",
        label,
        atoms.iter().map(tval_text).collect::<Vec<_>>().join(" ")
    )
}

/// The host events of the queue rows: `pin` at samples 1536 and 20992, 48128 samples in all (the suite's render).
fn pin_events() -> Vec<HostEvent> {
    let pin = hv_hash_str("pin");
    vec![
        Err(1536),
        Ok((pin, 0.0, Vec::new())),
        Err(20992 - 1536),
        Ok((pin, 0.0, Vec::new())),
        Err(48128 - 20992),
    ]
}

/// The queue run of `p` on [`pin_events`]: each print as `sample: label: atoms`, and the reader's selector cell after
/// each sample.
fn queue_run(p: &Patch) -> (Vec<String>, Vec<f32>) {
    let q = build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    let (_, c) = *q
        .tabo_cells
        .iter()
        .find(|(node, _)| *node == NodeId::new(6))
        .expect("the reader has a selector cell");
    let prints = q
        .run_host(48000.0, &pin_events())
        .0
        .into_iter()
        .map(|(t, l, v)| format!("{}: {}", t, line(&l, &v)))
        .collect();
    (prints, q.run_host_cell(48000.0, &pin_events(), c).0)
}

const NO_ZZZ: &str = "error: zzz: no such array";
const NUM: &str = "error: expected symbolic array name, got number instead";

#[test]
fn each_shape_puts_the_empty_name_among_the_candidates() {
    for m in PD_MODES {
        for cls in ["tabread~", "tabread4~"] {
            for msg in ["set zzz", "set", "set 3"] {
                let p = static_patch(cls, msg, m);
                let n = p.node(NodeId::new(6)).expect("the reader");
                assert_eq!(
                    pd_tab_set_names_rt(&p, n, &|_| true, true),
                    Ok((vec!["tsa".to_string(), String::new()], false)),
                    "{m:?} {cls} `{msg}`"
                );
                assert!(q_tabsel_target(&p, n), "{m:?} {cls} `{msg}`");
            }
            // In order, once: `set zzz, set tsb` holds the empty name, then `tsb`.
            let p = queue_patch(cls, "set zzz \\, set tsb", m);
            let n = p.node(NodeId::new(6)).expect("the reader");
            assert_eq!(
                pd_tab_set_names_rt(&p, n, &|_| true, true),
                Ok((vec!["tsa".into(), String::new(), "tsb".into()], false)),
                "{m:?} {cls}"
            );
        }
    }
}

#[test]
fn the_loadbang_shapes_post_at_load_and_read_zero_from_the_start() {
    // A selector target builds on the queue, the loadbang's `set` at sample 0 (the libpd traces' `0.000`).
    for m in PD_MODES {
        for cls in ["tabread~", "tabread4~"] {
            for (msg, want) in [
                ("set zzz", vec![NO_ZZZ]),
                ("set", vec![]),
                ("set 3", vec![NUM]),
            ] {
                let (prints, cell) = queue_run(&static_patch(cls, msg, m));
                let want: Vec<String> = want.iter().map(|p| format!("0: {p}")).collect();
                assert_eq!(prints, want, "{m:?} {cls} `{msg}`");
                assert!(cell.iter().all(|v| *v == 1.0), "{m:?} {cls} `{msg}`");
            }
        }
    }
}

#[test]
fn the_queue_shapes_post_at_each_set_and_select_the_empty_name() {
    // The libpd traces: the `set` 10 ms after each `pin` (samples 2016 and 21472: 42 ms and 447.333 ms).
    for m in PD_MODES {
        for cls in ["tabread~", "tabread4~"] {
            for (msg, posts, last) in [
                ("set zzz", vec![NO_ZZZ, NO_ZZZ], 1.0),
                ("set", vec![], 1.0),
                ("set zzz \\, set tsb", vec![NO_ZZZ, NO_ZZZ], 2.0),
            ] {
                let (prints, cell) = queue_run(&queue_patch(cls, msg, m));
                let want: Vec<String> = posts
                    .iter()
                    .zip([2016, 21472])
                    .map(|(p, t)| format!("{t}: {p}"))
                    .collect();
                assert_eq!(prints, want, "{m:?} {cls} `{msg}`");
                // Its own table until the 64-sample tick holding the first `set` (Pd runs a tick's clocks before
                // its DSP: samples 1984 ..= 2047), then the empty name (index 1) or, after `set tsb`, tsb (2).
                let first = cell.iter().position(|v| *v != 0.0);
                assert_eq!(first, Some(1984), "{m:?} {cls} `{msg}`");
                assert!(
                    cell[1984..].iter().all(|v| *v == last),
                    "{m:?} {cls} `{msg}`"
                );
            }
        }
    }
}

#[test]
fn a_float_set_from_the_queue_posts_and_reads_zero() {
    for m in PD_MODES {
        let (prints, cell) = queue_run(&queue_patch("tabread4~", "set 3", m));
        assert_eq!(
            prints,
            [format!("2016: {NUM}"), format!("21472: {NUM}")],
            "{m:?}"
        );
        assert_eq!(cell.iter().position(|v| *v != 0.0), Some(1984), "{m:?}");
        assert!(cell[1984..].iter().all(|v| *v == 1.0), "{m:?}");
    }
}

#[test]
fn the_control_readers_and_the_writer_keep_their_refusals() {
    for m in PD_MODES {
        for (msg, want) in [
            (
                "set zzz",
                "with a `set` naming `zzz`, no table of the patch (message box node 8",
            ),
            ("set", "with a `set` with no argument (message box node 8"),
            (
                "set 3",
                "with a `set` whose argument is not one constant plain symbol (message box node 8)",
            ),
        ] {
            // A control `tabread` / `tabread4` fed the `set`, then a float from a second message box.
            for cls in ["tabread", "tabread4"] {
                let p = patch(
                    "tabread~",
                    &format!(
                        "#X obj 20 230 loadbang;\n#X msg 20 260 {msg};\n#X obj 20 290 {cls} tsb;\n\
                         #X msg 20 320 1;\n#X obj 20 350 print r;\n"
                    ),
                    "#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 7 0 10 0;\n#X connect 10 0 9 0;\n\
                     #X connect 9 0 11 0;\n",
                    m,
                );
                let e = refusal(&p);
                assert!(
                    e.contains(&format!("`{cls}` {want}")),
                    "{m:?} {cls} `{msg}`: {e}"
                );
            }
            // A `tabwrite~` recording the phasor, re-targeted by the `set`.
            let p = patch(
                "tabread~",
                &format!(
                    "#X obj 20 230 loadbang;\n#X msg 20 260 {msg};\n#X obj 20 290 tabwrite~ tsb;\n"
                ),
                "#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 2 0 9 0;\n",
                m,
            );
            let w = p.node(NodeId::new(9)).expect("the writer");
            let e = pd_tab_set_names_rt(&p, w, &|_| true, false).unwrap_err();
            assert!(
                e.text().contains(&format!("`tabwrite~` {want}")),
                "{m:?} `{msg}`: {e}"
            );
        }
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    // hvcc mode never makes the reader a `set` target, and the shared helper keeps its refusal there.
    for msg in ["set zzz", "set", "set 3"] {
        let p = static_patch("tabread~", msg, CompatMode::Hvcc);
        let n = p.node(NodeId::new(6)).expect("the reader");
        assert!(!q_tabsel_target(&p, n), "`{msg}`");
        assert!(
            pd_tab_set_names_rt(&p, n, &|_| true, true).is_err(),
            "`{msg}`"
        );
    }
}
