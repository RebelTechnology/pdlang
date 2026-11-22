//! Unit tests of the `poly` box. hvcc mode builds it from hvcc's libs/pd/poly.pd, which the loader supplies (the
//! embedded text) when no `poly.pd` is found, so the control layer sees the body and never a `poly` box; a
//! `poly.pd` on `-I` wins, as in hvcc. libpd and pdlang mode keep their refusal of the box.
use super::*;
use crate::control::ControlPlan;
use crate::pdparse::CompatMode;
use crate::pdtree::{load_patch_file_include, LoadError};

/// hvcc's tests/pd/control/test-poly.pd, cut down: a loadbang drives two notes into `poly 8 1`, whose three outlets go
/// to a `pack 0 0 0` and a `print`.
const POLY: &str = "#N canvas 0 0 400 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 60 64;\n\
#X obj 10 70 poly 8 1;\n#X obj 10 100 pack 0 0 0;\n#X obj 10 130 print;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 2 2 3 2;\n\
#X connect 3 0 4 0;\n";

/// A fresh directory for one test (no `poly.pd` in it unless the test writes one).
fn scratch_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pdlang_poly_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("creates the dir");
    d
}

fn load(
    dir: &std::path::Path,
    text: &str,
    mode: CompatMode,
    include: &[String],
) -> Result<Patch, LoadError> {
    let path = dir.join("p.pd").display().to_string();
    load_patch_file_include(&path, text, mode, include).map(|(p, _)| p)
}

fn names(p: &Patch) -> Vec<&str> {
    p.nodes.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn hvcc_mode_lowers_the_poly_box_from_the_embedded_body() {
    let dir = scratch_dir("embedded");
    let p = load(&dir, POLY, CompatMode::Hvcc, &[]).expect("loads");
    // The box is the body of hvcc's poly.pd now: its voice tables are in the patch, the `poly` class is not.
    assert!(!names(&p).contains(&"poly"), "{:?}", names(&p));
    assert_eq!(names(&p).iter().filter(|n| **n == "table").count(), 3);
    assert!(
        matches!(ControlPlan::build(&p), Ok(Some(_))),
        "no plan for the lowered poly"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The voice count of the first `table` of `p`: `table $0-pitches $1`, `$1` the box's first argument.
fn voices(p: &Patch) -> f64 {
    let t = p.nodes.iter().find(|n| n.name == "table").expect("a table");
    t.args[1].as_num().expect("a size")
}

/// hvcc resolves a missing `$N` of poly.pd's top canvas to its `@hv_arg` default (`NumVoices` 1, `VoiceStealing` 0),
/// and a missing `$N` in one of its sub-patches, which hold no `@hv_arg`, to `0`.
#[test]
fn a_poly_with_fewer_arguments_takes_the_hv_arg_defaults_in_its_top_canvas() {
    let dir = scratch_dir("defaults");
    for (args, n) in [("", 1.0), (" 4", 4.0), (" 4 1", 4.0), (" 64 1", 64.0)] {
        let text = format!(
            "#N canvas 0 0 400 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 print;\n\
#X obj 100 70 poly{};\n#X connect 0 0 1 0;\n",
            args
        );
        let p = load(&dir, &text, CompatMode::Hvcc, &[]).expect("loads");
        assert!(!names(&p).contains(&"poly"), "{:?}", names(&p));
        assert_eq!(voices(&p), n, "poly{}", args);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_poly_pd_in_the_files_dir_or_on_the_include_path_wins_over_the_embedded_text() {
    let own = "#N canvas 0 0 200 200 10;\n#X obj 10 10 inlet;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n";
    // beside the patch
    let dir = scratch_dir("beside");
    std::fs::write(dir.join("poly.pd"), own).expect("writes");
    let p = load(&dir, POLY, CompatMode::Hvcc, &[]).expect("loads");
    assert!(!names(&p).contains(&"table"), "{:?}", names(&p));
    // on -I
    let inc = scratch_dir("inc");
    std::fs::write(inc.join("poly.pd"), own).expect("writes");
    let dir2 = scratch_dir("root");
    let p = load(&dir2, POLY, CompatMode::Hvcc, &[inc.display().to_string()]).expect("loads");
    assert!(!names(&p).contains(&"table"), "{:?}", names(&p));
    for d in [dir, inc, dir2] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// hvcc numbers `$0` per library instance: a `poly` takes 76 of them (the embedded body's own instances included),
/// so the user abstraction after it gets 1002 + 76, as when the box was a counted library class.
#[test]
fn a_poly_box_costs_the_dollar_zero_count_hvcc_measured() {
    let dir = scratch_dir("dollar0");
    std::fs::write(
        dir.join("lab.pd"),
        "#N canvas 0 0 200 200 10;\n#X obj 10 10 print \\$0-x;\n",
    )
    .expect("writes");
    let text = "#N canvas 0 0 400 400 10;\n#X obj 10 10 poly 4 1;\n#X obj 10 40 lab;\n";
    let p = load(&dir, text, CompatMode::Hvcc, &[]).expect("loads");
    let print = p.nodes.iter().find(|n| n.name == "print").expect("print");
    assert_eq!(print.args, vec![Arg::Sym("1078-x".to_string())]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pd_modes_keep_refusing_the_poly_box() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let dir = scratch_dir("pdmode");
        let p = load(&dir, POLY, mode, &[]).expect("loads");
        assert!(names(&p).contains(&"poly"), "{:?}: {:?}", mode, names(&p));
        let Err(e) = ControlPlan::build(&p) else {
            panic!("{:?} built a plan for `poly`", mode);
        };
        assert!(
            e.contains("`poly` (node 2)") && e.contains("is not a supported control"),
            "{:?}: {}",
            mode,
            e
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
