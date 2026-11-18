//! A run-time `set $k` table name into the signal readers `tabread~` / `tabread4~` and the writer `tabwrite~` in
//! libpd / pdlang mode (qsim.rs `send_sig_tabsel` / symvals.rs `pd_sig_tab_set_rt`; docs/DESIGN-control-runtime.md
//! section 71). The queue side: the box is a `q_tabsel_target`, its candidate list is deterministic
//! (`pd_tab_set_names_rt` with every table, narrowed to the id analysis's range by `pd_sig_tab_names` since cycle
//! 210 (w1-tabset-narrow) and carried to codegen on `QueuePlan::tabsel_names`), the `set $k` switch stores the
//! candidate's index in the selector cell,
//! and an id no declared table binds posts `error: NAME: no such array` once at the `set` (not per sample, unlike
//! the control reader) and then the object reads 0. The refusals that stay: an open id range
//! (`PD_TAB_NAME_OPEN_REFUSAL`) and `pd_tab_set_names`' own `set $k` refusal (the non-run-time helper). The
//! per-sample read and its 0-for-unknown are the `vanobj-pd` leg's p208 probes
//! (harness/testdata/tabsigname-cycle208/probes), the writer's per-sample write the p209 probes
//! (harness/testdata/tabwsetrt-cycle209/probes); the writer's full-graph lowering is tested in
//! src/control_lowering_cycle184_tests.rs (`tabwsetrt`), which links the codegen.
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A `#X array` graph of 3 points holding `vals`.
fn table(name: &str, vals: [u32; 3]) -> String {
    format!(
        "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {} 3 float 1;\n#A 0 {} {} {};\n\
         #X coords 0 1 3 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
        name, vals[0], vals[1], vals[2]
    )
}

/// A metro counter `0 .. k - 1`: its value names (`makefilename pn%d`) the table a `set $1` gives a signal reader
/// `cls pn`, whose index signal comes from a `phasor~` so the queue builds the selector cell. Tables pn0 .. pn2.
fn patch(cls: &str, k: u32, mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod {};\n\
         #X obj 0 0 t f f;\n#X obj 0 0 makefilename pn%d;\n#X msg 0 0 set \\$1;\n#X obj 0 0 phasor~ 30;\n\
         #X obj 0 0 *~ 2;\n#X obj 0 0 {} pn;\n#X obj 0 0 *~ 0.01;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
         #X connect 7 0 10 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
         #X connect 11 0 12 0;\n#X connect 11 0 12 1;\n",
        k, cls
    );
    for i in 0..3u32 {
        body += &table(&format!("pn{}", i), [10 + 10 * i, 11 + 10 * i, 12 + 10 * i]);
    }
    body += &table("pn", [1, 2, 3]);
    pt(&body, mode)
}

#[test]
fn a_signal_reader_accepts_a_run_time_set() {
    for cls in ["tabread~", "tabread4~"] {
        for m in PD_MODES {
            // The queue builds (the box is a selector target); its selector cell lives with the tabosc~ phase cells.
            let q = queue(&patch(cls, 3, m));
            assert!(!q.tabo_cells.is_empty(), "{} {:?}: a selector cell", cls, m);
        }
    }
}

#[test]
fn the_reader_is_a_selector_target() {
    for cls in ["tabread~", "tabread4~"] {
        let p = patch(cls, 3, CompatMode::Libpd);
        let n = p.nodes.iter().find(|n| n.name == cls).expect("box");
        assert!(q_tabsel_target(&p, n), "{}", cls);
    }
}

#[test]
fn the_candidates_are_the_declared_tables_own_first() {
    let p = patch("tabread~", 3, CompatMode::Libpd);
    let n = p.nodes.iter().find(|n| n.name == "tabread~").expect("box");
    let all = pd_tab_set_names_rt(&p, n, &|_| true, true).expect("candidates");
    assert_eq!(
        all,
        (
            vec!["pn".into(), "pn0".into(), "pn1".into(), "pn2".into()],
            true
        )
    );
}

#[test]
fn an_unbound_id_posts_no_such_array_once_at_the_set() {
    for m in PD_MODES {
        // `mod 4`: the counter reaches id 3 (pn3), which no table binds. The signal reader posts "no such array"
        // at each such `set` (Pd's arrayvec_set -> arrayvec_testvec), once, then reads 0 — unlike the control
        // reader, which posts on each float. Over 50 ms the counter is 1, 2, 3, 0, 1: one pn3 post.
        let q = queue(&patch("tabread~", 4, m));
        assert_eq!(prints(&q, 2500), ["error: pn3: no such array"], "{:?}", m);
    }
}

#[test]
fn the_non_run_time_helper_still_refuses_a_run_time_set() {
    // `pd_tab_set_names` (the non-rt helper) keeps its refusal of a `set $k`; the run-time paths, the signal readers
    // and writer included, call `pd_tab_set_names_rt`.
    let body =
        "#X obj 0 0 loadbang;\n#X msg 0 0 set \\$1;\n#X obj 0 0 tabread~ pn;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
            .to_string()
            + &table("pn", [1, 2, 3]);
    let p = pt(&body, CompatMode::Libpd);
    let n = p.nodes.iter().find(|n| n.name == "tabread~").expect("box");
    let e = pd_tab_set_names(&p, n).unwrap_err();
    assert!(
        e.contains("with a `set` whose argument is not one constant plain symbol"),
        "{}",
        e
    );
}

#[test]
fn an_id_from_an_open_set_is_refused() {
    for m in PD_MODES {
        // Two `makefilename` sources (`x%d` and `y%d`) merged into one `symbol` box: the `set $1` id range spans
        // both families, more than 4096 ids, so the signal reader's `set` refuses it (`PD_TAB_NAME_OPEN_REFUSAL`),
        // as the control reader does (tabname_tests). The reader's index comes from a `phasor~`.
        let mut body =
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4096;\n\
             #X obj 0 0 t f f;\n#X obj 0 0 makefilename x%d;\n#X obj 0 0 symbol;\n#X msg 0 0 set \\$1;\n\
             #X obj 0 0 phasor~ 30;\n#X obj 0 0 *~ 2;\n#X obj 0 0 tabread~ pn;\n#X obj 0 0 *~ 0.01;\n\
             #X obj 0 0 dac~;\n#X obj 0 0 makefilename y%d;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
             #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
             #X connect 7 0 8 0;\n#X connect 8 0 11 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
             #X connect 11 0 12 0;\n#X connect 12 0 13 0;\n#X connect 12 0 13 1;\n\
             #X connect 4 0 14 0;\n#X connect 14 0 7 0;\n"
                .to_string();
        body += &table("pn", [1, 2, 3]);
        let e = refusal(&pt(&body, m));
        assert!(e.contains(PD_TAB_NAME_OPEN_REFUSAL), "{:?}: {}", m, e);
    }
}

/// The signal writer: a metro counter `0 .. k - 1` (`t b f`: the `set $1` from `makefilename pn%d` first, then a
/// `bang`) re-targets `tabwrite~ pn`, which records a `phasor~`. Tables pn0 .. pn2 and pn. Node 10 is the writer.
fn writer_patch(k: u32, mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod {};\n\
         #X obj 0 0 t b f;\n#X obj 0 0 makefilename pn%d;\n#X msg 0 0 set \\$1;\n#X msg 0 0 bang;\n\
         #X obj 0 0 phasor~ 30;\n#X obj 0 0 tabwrite~ pn;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
         #X connect 7 0 10 0;\n#X connect 5 0 8 0;\n#X connect 8 0 10 0;\n#X connect 9 0 10 0;\n",
        k
    );
    for i in 0..3u32 {
        body += &table(&format!("pn{}", i), [10 + 10 * i, 11 + 10 * i, 12 + 10 * i]);
    }
    body += &table("pn", [1, 2, 3]);
    pt(&body, mode)
}

#[test]
fn a_signal_writer_accepts_a_run_time_set() {
    for m in PD_MODES {
        let p = writer_patch(3, m);
        let n = p.node(10).expect("the writer");
        assert_eq!(n.name, "tabwrite~");
        assert!(q_tabsel_target(&p, n), "{:?}", m);
        // Its candidates are the declared tables, own first: the order the codegen's `tabw_alts` builds its slots in.
        assert_eq!(
            pd_tab_set_names_rt(&p, n, &|_| true, true).expect("candidates"),
            (
                vec!["pn".into(), "pn0".into(), "pn1".into(), "pn2".into()],
                true
            )
        );
        let q = queue(&p);
        assert!(!q.tabo_cells.is_empty(), "{:?}: a selector cell", m);
        assert!(prints(&q, 2500).is_empty(), "{:?}", m);
    }
}

#[test]
fn an_unbound_id_into_the_writer_posts_no_such_array_once_at_the_set() {
    for m in PD_MODES {
        // `mod 4`: id 3 (pn3) names no table: Pd's `arrayvec_set` posts once at the `set`, and the writer, holding
        // no array, records nothing (the empty sentinel, eval/tabsig.rs `tabw_sample_sel`).
        let q = queue(&writer_patch(4, m));
        assert_eq!(prints(&q, 2500), ["error: pn3: no such array"], "{:?}", m);
    }
}

// Cycle 210 (w1-tabset-narrow): the narrowed candidate list. A `set $k` box fed an id of a bounded range names only
// the declared tables that range reaches; a declared table outside it (here one a control `tabwrite` writes) is not
// a candidate, so the box no longer refuses for it. The narrowed list is `QueuePlan::tabsel_names`, the single
// source of truth the queue's selector indices and codegen's `alts` both read.

/// The narrowed candidate list the plan carries for box `node`.
fn tabsel(q: &QueuePlan, node: usize) -> Vec<String> {
    q.tabsel_names
        .iter()
        .find(|(n, _)| *n == node)
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| panic!("no tabsel_names entry for node {}", node))
}

/// [`writer_patch`] plus an out-of-range declared table `pnx` that a control `tabwrite pnx` writes (an id the
/// `mod 3` counter never reaches). Before cycle 210 its presence refused the writer.
fn writer_patch_oor(mode: CompatMode) -> Patch {
    let mut body =
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 3;\n\
         #X obj 0 0 t b f;\n#X obj 0 0 makefilename pn%d;\n#X msg 0 0 set \\$1;\n#X msg 0 0 bang;\n\
         #X obj 0 0 phasor~ 30;\n#X obj 0 0 tabwrite~ pn;\n#X obj 0 0 tabwrite pnx;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
         #X connect 7 0 10 0;\n#X connect 5 0 8 0;\n#X connect 8 0 10 0;\n#X connect 9 0 10 0;\n"
            .to_string();
    for i in 0..3u32 {
        body += &table(&format!("pn{}", i), [10 + 10 * i, 11 + 10 * i, 12 + 10 * i]);
    }
    body += &table("pn", [1, 2, 3]);
    body += &table("pnx", [7, 8, 9]);
    pt(&body, mode)
}

#[test]
fn the_narrowed_writer_list_drops_an_out_of_range_table() {
    for m in PD_MODES {
        let p = writer_patch_oor(m);
        let n = p.node(10).expect("the writer");
        assert_eq!(n.name, "tabwrite~");
        // The plan lowers (before cycle 210 `pnx` refused it) and its candidate list is own + the id range's
        // tables, `pnx` excluded: the same order codegen's `tabw_alts` enumerates its slots in.
        let q = queue(&p);
        assert_eq!(
            tabsel(&q, 10),
            vec!["pn".to_string(), "pn0".into(), "pn1".into(), "pn2".into()],
            "{:?}",
            m
        );
    }
}

/// [`patch`] (a `mod 3` reader `cls pn`) plus an out-of-range table `pnx` a control `tabwrite pnx` writes.
fn reader_patch_oor(cls: &str, mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 3;\n\
         #X obj 0 0 t f f;\n#X obj 0 0 makefilename pn%d;\n#X msg 0 0 set \\$1;\n#X obj 0 0 phasor~ 30;\n\
         #X obj 0 0 *~ 2;\n#X obj 0 0 {} pn;\n#X obj 0 0 *~ 0.01;\n#X obj 0 0 dac~;\n#X obj 0 0 tabwrite pnx;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
         #X connect 7 0 10 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
         #X connect 11 0 12 0;\n#X connect 11 0 12 1;\n",
        cls
    );
    for i in 0..3u32 {
        body += &table(&format!("pn{}", i), [10 + 10 * i, 11 + 10 * i, 12 + 10 * i]);
    }
    body += &table("pn", [1, 2, 3]);
    body += &table("pnx", [7, 8, 9]);
    pt(&body, mode)
}

#[test]
fn the_narrowed_reader_list_drops_an_out_of_range_table() {
    for cls in ["tabread~", "tabread4~"] {
        for m in PD_MODES {
            let p = reader_patch_oor(cls, m);
            let n = p.node(10).expect("the reader");
            assert_eq!(n.name, cls);
            let q = queue(&p);
            assert_eq!(
                tabsel(&q, 10),
                vec!["pn".to_string(), "pn0".into(), "pn1".into(), "pn2".into()],
                "{} {:?}",
                cls,
                m
            );
        }
    }
}

#[test]
fn a_box_with_only_constant_sets_keeps_every_declared_table() {
    // No run-time `set $k` box: the id analysis has no range to narrow by, so the narrowed list is still every
    // declared table (own first) — the pre-cycle-210 behaviour the constant-`set` path relies on.
    let body =
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X msg 0 0 set pn1;\n#X obj 0 0 phasor~ 30;\n\
         #X obj 0 0 *~ 2;\n#X obj 0 0 tabread~ pn;\n#X obj 0 0 *~ 0.01;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 5 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n"
            .to_string()
            + &table("pn0", [1, 2, 3])
            + &table("pn1", [4, 5, 6])
            + &table("pn", [7, 8, 9]);
    let p = pt(&body, CompatMode::Libpd);
    let n = p.nodes.iter().find(|n| n.name == "tabread~").expect("box");
    let q = queue(&p);
    // Own at 0, then the constant `set pn1`; no run-time `$k`, so no further declared table is pulled in.
    assert_eq!(tabsel(&q, n.index), vec!["pn".to_string(), "pn1".into()]);
}

#[test]
fn an_in_range_table_another_tabwrite_tilde_writes_stays_refused() {
    // A reader re-targeted over the id range where one in-range candidate (pn1) is written by ANOTHER `tabwrite~`:
    // two writers / a run-time-written candidate a reader's alts cannot resolve is still refused (only tables
    // OUTSIDE the id range stop mattering this cycle).
    for m in PD_MODES {
        let mut body =
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 3;\n\
             #X obj 0 0 t f f;\n#X obj 0 0 makefilename pn%d;\n#X msg 0 0 set \\$1;\n#X obj 0 0 phasor~ 30;\n\
             #X obj 0 0 *~ 2;\n#X obj 0 0 tabread~ pn;\n#X obj 0 0 *~ 0.01;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 phasor~ 40;\n#X obj 0 0 tabwrite~ pn1;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
             #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
             #X connect 7 0 10 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
             #X connect 11 0 12 0;\n#X connect 11 0 12 1;\n#X connect 13 0 14 0;\n"
                .to_string();
        for i in 0..3u32 {
            body += &table(&format!("pn{}", i), [10 + 10 * i, 11 + 10 * i, 12 + 10 * i]);
        }
        body += &table("pn", [1, 2, 3]);
        // The control plan lowers (the queue builds the selector); codegen's reader `alts` refuse the pn1 candidate
        // `tabwrite~` writes. The refusal lives in the codegen, tested full-graph in
        // src/control_lowering_cycle184_tests.rs; here the queue still plans the box with pn1 in its narrowed list.
        let p = pt(&body, m);
        let n = p.node(10).expect("the reader");
        let q = queue(&p);
        assert!(tabsel(&q, 10).contains(&"pn1".to_string()), "{:?}", m);
        assert_eq!(n.name, "tabread~");
    }
}
