//! Cycle 122 (w3-tablelist, D2 library cause 4): under libpd / pdlang a list sent to a `table` / `#X array` name is
//! Pd's `garray_list` (g_array.c, `class_addlist`): the first atom is the start index, the rest are written from
//! there, a negative start drops that many values, the end of the array clips. A list of constants in the loadbang
//! chain is folded into the table; a run-time form is refused (never a silent drop). hvcc mode is unchanged (hvcc's
//! `table` has no receiver). Renders against libpd: `35ea9b65:harness/evidence/pdtablelist-cycle122/RESULTS.md`.

use super::*;
use crate::pdparse::CompatMode;

/// The driver's parse (pdtree: sub-canvases, `#X array`, escapes) in `compat` mode, through `desugar_gui` as lower
/// runs it (in libpd / pdlang mode that lowers `;` parts to Pd's synchronous sends, `lower_pd_sends`).
fn patch(pd: &str, compat: CompatMode) -> crate::pdparse::Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", pd).expect("parses");
    p.compat = compat;
    desugar_gui(&p)
}

fn plan(pd: &str, compat: CompatMode) -> ControlPlan {
    ControlPlan::build(&patch(pd, compat))
        .expect("lowers")
        .expect("engaged")
}

fn queue_tables(pd: &str, compat: CompatMode) -> Vec<Vec<f32>> {
    plan(pd, compat)
        .queue
        .expect("a run-time queue plan")
        .tables
}

fn refusal(pd: &str, compat: CompatMode) -> String {
    match ControlPlan::build(&patch(pd, compat)) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

fn prints(p: &ControlPlan) -> Vec<String> {
    p.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|x| match x {
                        MAtom::F(v) => format!("{}", v),
                        other => format!("{:?}", other),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// p13 (844c83ab:harness/testdata/plibpd-cycle121/probes/p13_table_list.pd), ACID_Groovebox's `pd major`: a loadbang list
/// written into a table a host-driven `tabread` reads at run time.
fn p13(msg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 {};\n#X obj 10 70 s tlist;\n\
         #X obj 200 10 table tlist 7;\n#X obj 200 60 r pin;\n#X obj 200 90 tabread tlist;\n\
         #X obj 200 120 print tab;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n",
        msg
    )
}

#[test]
fn garray_list_follows_pd() {
    let w = |first: f32, vals: &[f32]| {
        let mut t = vec![0.0f32; 7];
        pd_garray_list(&mut t, first, vals).expect("writes");
        t
    };
    assert_eq!(w(0.0, &[1.0, 2.0]), [1.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(w(3.0, &[1.0, 2.0]), [0.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0]);
    // the end of the array clips; a start at or past it writes nothing
    assert_eq!(
        w(5.0, &[1.0, 2.0, 3.0]),
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0]
    );
    assert_eq!(w(7.0, &[1.0]), [0.0; 7]);
    assert_eq!(w(9.0, &[1.0]), [0.0; 7]);
    // a negative start drops that many values (`argv -= firstindex`)
    assert_eq!(
        w(-2.0, &[1.0, 2.0, 3.0, 4.0]),
        [3.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0]
    );
    assert_eq!(w(-2.0, &[1.0, 2.0]), [0.0; 7]);
    // `(int)` truncates toward zero
    assert_eq!(w(4.7, &[8.0]), [0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0]);
    assert_eq!(w(-0.5, &[8.0]), [8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    for bad in [f32::NAN, f32::INFINITY, 3e9, -3e9] {
        let mut t = vec![0.0f32; 7];
        assert_eq!(
            pd_garray_list(&mut t, bad, &[1.0]),
            Err(PD_TABLIST_INDEX_REFUSAL)
        );
    }
}

#[test]
fn table_list_atoms_follow_pd() {
    use MAtom::*;
    assert_eq!(
        pd_table_list_atoms(&[F(1.0), F(2.0)]),
        Some((1.0, vec![2.0]))
    );
    assert_eq!(
        pd_table_list_atoms(&[Sym("list".into()), F(1.0), F(2.0)]),
        Some((1.0, vec![2.0]))
    );
    // a symbol element reads as 0 (`atom_getfloat`)
    assert_eq!(
        pd_table_list_atoms(&[F(0.0), Sym("a".into()), F(3.0)]),
        Some((0.0, vec![0.0, 3.0]))
    );
    // a bang, a single float or another selector writes nothing
    assert_eq!(pd_table_list_atoms(&[Bang]), None);
    assert_eq!(pd_table_list_atoms(&[F(1.0)]), None);
    assert_eq!(pd_table_list_atoms(&[Sym("const".into()), F(1.0)]), None);
}

#[test]
fn loadbang_list_writes_the_queue_table() {
    for m in PD_MODES {
        assert_eq!(
            queue_tables(&p13("0 0 2 4 5 7 9 11"), m),
            vec![vec![0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 11.0]],
            "{:?}",
            m
        );
        assert_eq!(
            queue_tables(&p13("5 1 2 3"), m),
            vec![vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0]]
        );
        assert_eq!(
            queue_tables(&p13("-1 9 8"), m),
            vec![vec![8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]]
        );
        // a single float writes nothing (`argc < 2`)
        assert_eq!(queue_tables(&p13("3"), m), vec![vec![0.0; 7]]);
    }
    // hvcc mode: the table has no receiver, the send reaches nothing (unchanged)
    assert_eq!(
        queue_tables(&p13("0 0 2 4 5 7 9 11"), CompatMode::Hvcc),
        vec![vec![0.0; 7]]
    );
}

#[test]
fn semicolon_and_array_forms_write() {
    let semi = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 \\; tlist 2 7 8;\n\
                #X obj 200 10 table tlist 4;\n#X obj 200 60 r pin;\n#X obj 200 90 tabread tlist;\n\
                #X obj 200 120 print tab;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let arr = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 1 0.5 -0.25;\n\
               #X obj 10 70 s tarr;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array tarr 4 float 0;\n\
               #X coords 0 1 4 -1 200 140 1;\n#X restore 200 150 graph;\n#X obj 200 10 r pin;\n\
               #X obj 200 40 tabread tarr;\n#X obj 200 70 print tab;\n#X connect 0 0 1 0;\n\
               #X connect 1 0 2 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in PD_MODES {
        assert_eq!(queue_tables(semi, m), vec![vec![0.0, 0.0, 7.0, 8.0]]);
        assert_eq!(queue_tables(arr, m), vec![vec![0.0, 0.5, -0.25, 0.0]]);
    }
    assert_eq!(queue_tables(semi, CompatMode::Hvcc), vec![vec![0.0; 4]]);
    assert_eq!(queue_tables(arr, CompatMode::Hvcc), vec![vec![0.0; 4]]);
}

/// The static path (no run-time input): a constant-index `tabread` after the write at load reads the new value.
#[test]
fn static_read_after_write() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 30 t b b;\n#X msg 60 50 0 5 6 7;\n\
              #X obj 60 80 s tlist;\n#X msg 10 70 1;\n#X obj 10 100 tabread tlist;\n#X obj 10 130 print tab;\n\
              #X obj 200 10 table tlist 3;\n#X connect 0 0 1 0;\n#X connect 1 0 4 0;\n#X connect 1 1 2 0;\n\
              #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in PD_MODES {
        assert_eq!(prints(&plan(pd, m)), ["tab: 6"]);
    }
    assert_eq!(prints(&plan(pd, CompatMode::Hvcc)), ["tab: 0"]);
}

/// A list sent at run time to the name of a table nothing else writes at run time is refused in libpd / pdlang mode
/// with a diagnostic that names it. A table name with an in-patch `receive` builds: the receive, created after the
/// table, gets the load-time list first (Pd's bind order, newest-bound first), so its `tabread` reads the point
/// before the write (tabbind_tests.rs has the other orders). hvcc mode still lowers both.
#[test]
fn runtime_and_bound_forms_are_refused() {
    let run = "#N canvas 0 0 450 300 10;\n#X obj 10 10 r pin;\n#X msg 10 40 0 \\$1;\n#X obj 10 70 s tlist;\n\
               #X obj 200 10 table tlist 7;\n#X obj 200 60 r pout;\n#X obj 200 90 tabread tlist;\n\
               #X obj 200 120 print tab;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 4 0 5 0;\n\
               #X connect 5 0 6 0;\n";
    let bound = format!(
        "{}#X obj 300 10 r tlist;\n#X obj 300 40 t b;\n#X msg 300 70 1;\n#X obj 300 100 tabread tlist;\n\
         #X obj 300 130 print rd;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n\
         #X connect 10 0 11 0;\n",
        p13("0 1 2")
    );
    for m in PD_MODES {
        let e = refusal(run, m);
        assert!(e.contains(PD_TABLIST_RUNTIME_REFUSAL), "{}", e);
        assert!(e.contains("`s`") || e.contains("node 2"), "{}", e);
        let q = plan(&bound, m).queue.expect("a run-time queue plan");
        let rd: Vec<String> = q
            .run(48000.0, 64)
            .into_iter()
            .map(|(_, l, a)| format!("{}: {:?}", l, a))
            .collect();
        assert_eq!(rd, ["rd: [F(0.0)]"], "{:?}", m);
    }
    plan(run, CompatMode::Hvcc);
    plan(&bound, CompatMode::Hvcc);
}
