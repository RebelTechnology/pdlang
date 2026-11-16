//! Cycle 167 (B57): a `#X connect` record repeating an earlier one of its canvas ([`dup_connects`]). Vanilla Pd
//! 0.56-5 refuses the repeat at load (`src/g_editor.c` `canvas_connect`: `canvas_isconnected`, "io pair already
//! connected", then "connection failed") and keeps one connection; hvcc keeps both
//! (35ea9b65:harness/evidence/dupconn-cycle167/runs/hvcc_c.txt). `libpd` / `pdlang` mode drop the repeat with a
//! `pdlang: warning:`; hvcc mode keeps both, with no warning.

use super::*;
use crate::pdparse::CompatMode;

const C: &str = "#N canvas 0 0 450 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// j166d (judge 166): `osc~ 220 -> *~ 0.2` connected twice, then `*~` to both `dac~` channels; `extra` follows.
fn j166d(twice: bool, extra: &str) -> String {
    format!(
        "{}#X obj 20 20 osc~ 220;\n#X obj 20 20 *~ 0.2;\n#X obj 20 20 dac~;\n#X connect 0 0 1 0;\n{}\
         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n{}",
        C,
        if twice { "#X connect 0 0 1 0;\n" } else { "" },
        extra
    )
}

/// No class is a user abstraction.
fn none(_: &str) -> Option<Option<(usize, usize)>> {
    None
}

fn dups(s: &str) -> Vec<DupConnect> {
    let f = PdFile::parse("t.pd", s);
    let b = bad_connects(&f, &none);
    dup_connects(&f, &b)
}

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("KIROCREW_SCRATCH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_dupconn_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, root: &str, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join(root);
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

#[test]
fn j166d_has_one_repeat() {
    let d = dups(&j166d(true, ""));
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].pos.line, d[0].pos.col), (6, 1));
    assert_eq!(d[0].first.line, 5);
    assert_eq!(d[0].canvas, 0);
    assert_eq!(
        d[0].describe(),
        "`#X connect 0 0 1 0` repeats the connection made at line 5 (\"io pair already connected\")"
    );
    assert_eq!(dups(&j166d(false, "")), vec![]);
}

/// Each further copy is a repeat of the first; a different outlet, inlet, source or sink is not a repeat.
#[test]
fn only_identical_records_repeat() {
    let s = j166d(
        true,
        "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n#X obj 20 20 osc~ 1;\n\
         #X connect 3 0 1 0;\n",
    );
    let d = dups(&s);
    let got: Vec<(u32, u32)> = d.iter().map(|d| (d.pos.line, d.first.line)).collect();
    assert_eq!(got, vec![(6, 5), (9, 5), (11, 7)]);
}

/// A repeat is per canvas: the same numbers in a sub-patch and in the root are two connections, and a repeat
/// inside the sub-patch is found there.
#[test]
fn repeats_are_per_canvas() {
    let s = format!(
        "{}#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 1 0;\n#X restore 10 40 pd sub;\n#X obj 10 70 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        C
    );
    let d = dups(&s);
    assert_eq!(d.len(), 1, "{:?}", d);
    assert_eq!((d[0].canvas, d[0].pos.line, d[0].first.line), (1, 7, 6));
}

/// A repeat of a refused connect (a missing box or let) is refused by Pd as bad (nothing was connected), so it
/// is a bad connect, never a repeat.
#[test]
fn a_repeated_bad_connect_is_only_bad() {
    let s = j166d(
        false,
        "#X connect 0 0 6 0;\n#X connect 0 0 6 0;\n#X connect 0 3 1 0;\n#X connect 0 3 1 0;\n",
    );
    let f = PdFile::parse("t.pd", &s);
    let b = bad_connects(&f, &none);
    assert_eq!(b.len(), 4);
    assert_eq!(dup_connects(&f, &b), vec![]);
}

/// j166d in the pd modes: the repeat is dropped (the patch equals the one-connect patch) with one warning; hvcc
/// mode keeps both connects (hvcc's C adds the input twice) and warns nothing.
#[test]
fn pd_modes_drop_the_repeat_with_a_warning_and_hvcc_mode_keeps_both() {
    let one = j166d(false, "");
    let two = j166d(true, "");
    let d = dir("load", &[("pdc_one.pd", &one), ("pdc_two.pd", &two)]);
    let p = d.join("pdc_two.pd");
    for m in PD_MODES {
        let (p1, i1) = load(&d, "pdc_one.pd", m).expect("one loads");
        let (p2, i2) = load(&d, "pdc_two.pd", m).expect("two loads");
        assert_eq!(p2, p1, "{:?}: the repeat is dropped", m);
        assert!(i1.warnings.is_empty());
        assert_eq!(
            i2.warnings,
            vec![format!(
                "pdlang: warning: {}:6:1: `#X connect 0 0 1 0` repeats the connection made at line 5 (\"io pair \
                 already connected\"); the repeat is dropped, as vanilla Pd drops it (\"connection failed\")",
                p.display()
            )],
            "{:?}",
            m
        );
    }
    let (p1, _) = load(&d, "pdc_one.pd", CompatMode::Hvcc).expect("one loads");
    let (p2, i2) = load(&d, "pdc_two.pd", CompatMode::Hvcc).expect("two loads");
    assert_eq!(p2.edges.len(), p1.edges.len() + 1, "hvcc mode keeps both");
    assert!(i2.warnings.is_empty() && i2.hvcc_refusals.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

/// The pd modes' warnings of one file come in parse order, bad and repeated connects mixed.
#[test]
fn bad_and_repeated_warnings_are_in_parse_order() {
    let s = j166d(true, "#X connect 0 0 6 0;\n#X connect 1 0 2 0;\n");
    let d = dir("order", &[("pdc_order.pd", &s)]);
    for m in PD_MODES {
        let (_, i) = load(&d, "pdc_order.pd", m).expect("loads");
        assert_eq!(i.warnings.len(), 3, "{:?}", i.warnings);
        assert!(i.warnings[0]
            .contains(":6:1: `#X connect 0 0 1 0` repeats the connection made at line 5"));
        assert!(i.warnings[1]
            .contains(":9:1: `#X connect 0 0 6 0`: destination object 6 does not exist"));
        assert!(i.warnings[2]
            .contains(":10:1: `#X connect 1 0 2 0` repeats the connection made at line 7"));
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A repeat inside an abstraction file is dropped in each instance, named by the abstraction's path; the
/// abstraction's two instances are each one connection, as in Pd.
#[test]
fn a_repeat_in_an_abstraction_is_dropped_in_the_pd_modes() {
    let abs1 = format!(
        "{}#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        C
    );
    let abs2 = format!("{}#X connect 0 0 1 0;\n", abs1);
    let root = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 40 pdcabs;\n#X obj 10 70 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        C
    );
    let good = dir("abs_good", &[("pdc_abs.pd", &root), ("pdcabs.pd", &abs1)]);
    let bad = dir("abs_dup", &[("pdc_abs.pd", &root), ("pdcabs.pd", &abs2)]);
    for m in PD_MODES {
        let (pg, _) = load(&good, "pdc_abs.pd", m).expect("good loads");
        let (pb, ib) = load(&bad, "pdc_abs.pd", m).expect("repeat loads");
        assert_eq!(pb.edges.len(), pg.edges.len(), "{:?}", m);
        assert_eq!(ib.warnings.len(), 1, "{:?}", ib.warnings);
        assert!(ib.warnings[0].contains("pdcabs.pd:7:1: `#X connect 0 0 1 0` repeats"));
    }
    let (pg, _) = load(&good, "pdc_abs.pd", CompatMode::Hvcc).expect("good loads");
    let (pb, ib) = load(&bad, "pdc_abs.pd", CompatMode::Hvcc).expect("repeat loads");
    assert_eq!(pb.edges.len(), pg.edges.len() + 1);
    assert!(ib.warnings.is_empty());
    let _ = std::fs::remove_dir_all(&good);
    let _ = std::fs::remove_dir_all(&bad);
}
