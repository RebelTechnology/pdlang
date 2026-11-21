//! Cycle 123 (w3-adcorder, R1): under `-fcompat=libpd` / `pdlang` an `adc~` in Pd's DSP sort order of a delay
//! reader against its `delwrite~` (`pd_writer_first`). In Pd `adc~` is a DSP object with no signal inlet
//! (d_dac.c `adc_new`), so it is a source that starts a depth-first walk at its place in its canvas's list (newest
//! created first, g_canvas.c `canvas_dodsp`, d_ugen.c `ugen_done_graph`). Measured vs libpd:
//! `35ea9b65:harness/evidence/adcorder-cycle123/RESULTS.md`.

use super::*;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

/// A flat patch of `objs` (index = position) and `conns` `(src, outlet, dst, inlet)`.
fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 130 * i, o));
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

fn tree(text: &str, compat: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = compat;
    p
}

fn node_named(p: &Patch, name: &str, nth: usize) -> usize {
    let mut v: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| n.name == name)
        .map(|n| n.index)
        .collect();
    v.sort_unstable();
    v[nth]
}

fn order(p: &Patch, reader: &str) -> Result<bool, String> {
    pd_writer_first(p, node_named(p, "delwrite~", 0), node_named(p, reader, 0))
}

/// The ctx ABI (the one with audio input: the render ABI refuses an adc~) builds and verifies.
fn builds(p: &Patch) {
    let ctx = Context::create();
    build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)
        .expect("ctx")
        .verify()
        .expect("verifies");
}

/// `adc~ -> delwrite~ a 20` and `sig~ 1 -> vd~ a -> dac~`, the adc~ pair created before (`adc_first`) or after the
/// vd~ chain.
fn adc_vd(adc_first: bool) -> String {
    let (w, r) = (["adc~", "delwrite~ a 20"], ["sig~ 1", "vd~ a", "dac~"]);
    if adc_first {
        pd(
            &[w[0], w[1], r[0], r[1], r[2]],
            &[(0, 0, 1, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
        )
    } else {
        pd(
            &[r[0], r[1], r[2], w[0], w[1]],
            &[(3, 0, 4, 0), (0, 0, 1, 0), (1, 0, 2, 0)],
        )
    }
}

#[test]
fn adc_is_a_source_at_the_root() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // the list runs from the newest: the adc~ created last starts the first walk, so the writer runs first
        let p = tree(&adc_vd(false), mode);
        assert_eq!(order(&p, "vd~"), Ok(true));
        let plan = DelayPlan::build(&p).expect("plans");
        assert_eq!(
            plan.vds[0].pd,
            Some(PdVd {
                writer_first: true,
                written: true,
                float: mode.deviates("vd-float")
            })
        );
        builds(&p);
        // created first: the sig~ -> vd~ walk comes first, so the reader runs first
        let p = tree(&adc_vd(true), mode);
        assert_eq!(order(&p, "vd~"), Ok(false));
        let plan = DelayPlan::build(&p).expect("plans");
        assert_eq!(plan.vds[0].pd.map(|v| v.writer_first), Some(false));
        builds(&p);
    }
}

#[test]
fn adc_into_a_delwrite_with_delread() {
    // delread~ has no signal inlet: a source too. adc~ created after it walks first (writer first) and before it
    // walks after it (reader first).
    let p = tree(
        &pd(
            &["delread~ a 1", "dac~", "adc~ 1 2", "delwrite~ a 20"],
            &[(0, 0, 1, 0), (2, 1, 3, 0)],
        ),
        CompatMode::Libpd,
    );
    assert_eq!(order(&p, "delread~"), Ok(true));
    builds(&p);
    let p = tree(
        &pd(
            &["adc~ 1 2", "delwrite~ a 20", "delread~ a 1", "dac~"],
            &[(0, 1, 1, 0), (2, 0, 3, 0)],
        ),
        CompatMode::Libpd,
    );
    assert_eq!(order(&p, "delread~"), Ok(false));
    builds(&p);
}

#[test]
fn adc_feeding_both_writer_and_reader() {
    // adc~'s left outlet into delwrite~, its right outlet into the vd~'s delay: outlets are walked from outlet 0,
    // so the writer is scheduled first whatever the creation order
    for objs in [
        ["adc~", "delwrite~ a 20", "vd~ a", "dac~"],
        ["vd~ a", "dac~", "delwrite~ a 20", "adc~"],
    ] {
        let conns: &[(usize, usize, usize, usize)] = if objs[0] == "adc~" {
            &[(0, 0, 1, 0), (0, 1, 2, 0), (2, 0, 3, 0)]
        } else {
            &[(3, 0, 2, 0), (3, 1, 0, 0), (0, 0, 1, 0)]
        };
        let p = tree(&pd(&objs, conns), CompatMode::Libpd);
        assert_eq!(order(&p, "vd~"), Ok(true), "{:?}", objs);
        builds(&p);
    }
    // through outlet 0 for both: the newest connection is walked first. The writer connection made last: writer first.
    let p = tree(
        &pd(
            &["adc~", "vd~ a", "dac~", "delwrite~ a 20"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (0, 0, 3, 0)],
        ),
        CompatMode::Libpd,
    );
    assert_eq!(order(&p, "vd~"), Ok(true));
    // the reader connection made last: the vd~ runs first
    let p = tree(
        &pd(
            &["adc~", "vd~ a", "dac~", "delwrite~ a 20"],
            &[(0, 0, 3, 0), (0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        CompatMode::Libpd,
    );
    assert_eq!(order(&p, "vd~"), Ok(false));
}

/// A sub-patch holding `adc~ -> delwrite~ a 20` and `sig~ 1 -> vd~ a -> outlet~` in creation order `inner`
/// (indices into its five objects); the root sends its outlet to dac~.
fn adc_sub(inner: [usize; 5]) -> String {
    let objs = ["adc~", "delwrite~ a 20", "sig~ 1", "vd~ a", "outlet~"];
    let pos = |k: usize| inner.iter().position(|x| *x == k).unwrap();
    let mut s = String::from("#N canvas 0 0 900 700 10;\n#N canvas 0 0 600 400 sub 0;\n");
    for (j, k) in inner.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 100 * j, objs[*k]));
    }
    for (a, b) in [(0, 1), (2, 3), (3, 4)] {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", pos(a), pos(b)));
    }
    s.push_str("#X restore 20 60 pd sub;\n#X obj 20 100 dac~;\n#X connect 0 0 1 0;\n");
    s
}

#[test]
fn adc_is_a_source_in_a_sub_patch() {
    let p = tree(&adc_sub([2, 3, 4, 0, 1]), CompatMode::Libpd);
    assert!(!p.canvases.is_empty(), "S5 flattening");
    let (w, r) = (node_named(&p, "delwrite~", 0), node_named(&p, "vd~", 0));
    assert!(w >= pdparse::SUB_BASE && r >= pdparse::SUB_BASE);
    assert_eq!(pd_writer_first(&p, w, r), Ok(true));
    builds(&p);
    let p = tree(&adc_sub([0, 1, 2, 3, 4]), CompatMode::Libpd);
    assert_eq!(order(&p, "vd~"), Ok(false));
    builds(&p);
    // the adc~ at the root, the writer in a box it feeds: ordered by the root's sort
    let s = "#N canvas 0 0 900 700 10;\n#X obj 200 20 sig~ 1;\n#X obj 200 60 vd~ a;\n#X obj 200 100 dac~;\n\
             #X obj 20 20 adc~;\n#N canvas 0 0 600 400 sub 0;\n#X obj 20 20 inlet~;\n#X obj 20 60 delwrite~ a 20;\n\
             #X connect 0 0 1 0;\n#X restore 20 60 pd sub;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    let p = tree(s, CompatMode::Libpd);
    assert_eq!(order(&p, "vd~"), Ok(true));
    builds(&p);
}

#[test]
fn other_refusals_keep_their_text() {
    // a signal class the rule does not know still refuses, with the cycle-105 text (cycle 150: `tabosc4~` is a
    // known source of the delread~ model now, so an unlowered class stands in)
    let p = tree(
        &pd(
            &["loop~", "delwrite~ a 20", "sig~ 1", "vd~ a", "dac~"],
            &[(0, 0, 1, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
        ),
        CompatMode::Libpd,
    );
    let e = order(&p, "vd~").expect_err("refused");
    assert!(
        e.contains("the connection from loop~ (node 0) into node 1 is not modelled (B105 step 4, cycle 105)"),
        "{}",
        e
    );
}

#[test]
fn hvcc_mode_has_no_pd_order() {
    let p = tree(&adc_vd(true), CompatMode::Hvcc);
    let plan = DelayPlan::build(&p).expect("plans");
    assert_eq!(plan.vds[0].pd, None);
    builds(&p);
}
