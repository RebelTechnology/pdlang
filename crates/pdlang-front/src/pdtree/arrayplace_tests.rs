//! An `#X array`'s place among the boxes ([`array_decls`]): the number of box records before its record, in the
//! numbering `Patch::nesting` keeps for boxes, whatever canvas holds it and in every mode.

use super::*;
use crate::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A graph holding an array of each name.
fn graph(names: &[&str]) -> String {
    let mut s = String::from("#N canvas 0 0 450 300 (subpatch) 0;\n");
    for n in names {
        s.push_str(&format!("#X array {} 2 float 3;\n#A 0 1 2;\n", n));
    }
    s + "#X coords 0 1 2 -1 200 140 1 0 0;\n#X restore 10 10 graph;\n"
}

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_arrayplace_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

fn load(tag: &str, root: &str, abs: &[(&str, &str)], m: CompatMode) -> Patch {
    let mut files = vec![("root.pd", root)];
    files.extend_from_slice(abs);
    let d = dir(&format!("{}_{:?}", tag, m), &files);
    let p = d.join("root.pd");
    let r = load_patch_file_mode(p.to_str().unwrap(), root, m);
    let _ = std::fs::remove_dir_all(&d);
    match r {
        Ok((p, _)) => p,
        Err(e) => panic!("{} {:?}: expected a patch, got {:?}", tag, m, e),
    }
}

/// The record serial of each `f <k>` box, in node order: `Patch::nesting`'s, a flat patch's index.
fn places(p: &Patch, k: f64) -> Vec<usize> {
    p.nodes
        .iter()
        .filter(|n| n.name == "f" && matches!(n.args.first(), Some(Arg::Num(x)) if *x == k))
        .map(|n| match p.nesting.get(&n.index) {
            Some(&(_, s)) => s,
            None => {
                assert!(p.nesting.is_empty(), "a box without its serial: {:?}", n);
                n.index.untyped()
            }
        })
        .collect()
}

fn serials(p: &Patch) -> Vec<usize> {
    p.arrays.iter().map(|a| a.serial).collect()
}

#[test]
fn the_arrays_of_one_graph_share_its_place() {
    let root = format!(
        "{}#X obj 0 0 f 0;\n{}#X obj 0 60 f 1;\n",
        C,
        graph(&["pa", "pb"])
    );
    for m in MODES {
        let p = load("two", &root, &[], m);
        // f 0, then the arrays, then the graph's restore and f 1
        assert_eq!(serials(&p), vec![1, 1], "{:?}", m);
        assert_eq!(places(&p, 0.0), vec![0], "{:?}", m);
        assert_eq!(places(&p, 1.0), vec![2], "{:?}", m);
    }
}

#[test]
fn an_empty_sub_patch_before_the_graph_counts_as_its_box() {
    let root = format!(
        "{}#X obj 0 0 f 0;\n#N canvas 0 0 100 100 e 0;\n#X restore 0 30 pd e;\n{}#X obj 0 90 f 1;\n",
        C,
        graph(&["pa"])
    );
    for m in MODES {
        let p = load("empty", &root, &[], m);
        assert_eq!(serials(&p), vec![2], "{:?}", m);
        assert_eq!(places(&p, 0.0), vec![0], "{:?}", m);
        assert_eq!(places(&p, 1.0), vec![3], "{:?}", m);
    }
}

#[test]
fn a_graph_two_canvases_deep_is_placed_where_it_stands() {
    let root = format!(
        "{}#X obj 0 0 f 0;\n#N canvas 0 0 100 100 o 0;\n#N canvas 0 0 100 100 i 0;\n{}\
         #X restore 0 0 pd i;\n#X obj 0 30 f 1;\n#X restore 0 30 pd o;\n#X obj 0 60 f 2;\n",
        C,
        graph(&["pc"])
    );
    for m in MODES {
        let p = load("nested", &root, &[], m);
        // f 0, the array, the graph's and `[pd i]`'s restores, f 1, `[pd o]`'s restore, f 2
        assert_eq!(serials(&p), vec![1], "{:?}", m);
        assert_eq!(places(&p, 1.0), vec![3], "{:?}", m);
        assert_eq!(places(&p, 2.0), vec![5], "{:?}", m);
    }
}

#[test]
fn a_graph_in_a_sub_patch_of_each_abstraction_instance_is_placed_in_its_instance() {
    let abs = format!(
        "{}#X obj 0 0 f 5;\n#N canvas 0 0 100 100 s 0;\n{}#X restore 0 30 pd s;\n#X obj 0 60 f 6;\n",
        C,
        graph(&["\\$0-z"])
    );
    let root = format!(
        "{}#X obj 0 0 f 0;\n#X obj 0 30 parr_t;\n#X obj 0 60 parr_t;\n#X obj 0 90 f 9;\n",
        C
    );
    for m in MODES {
        let p = load("abs", &root, &[("parr_t.pd", &abs)], m);
        // per instance: f 5, the array, the graph's and `[pd s]`'s restores, f 6, the instance's restore
        assert_eq!(serials(&p), vec![2, 7], "{:?}", m);
        assert_eq!(places(&p, 5.0), vec![1, 6], "{:?}", m);
        assert_eq!(places(&p, 6.0), vec![4, 9], "{:?}", m);
        assert_eq!(places(&p, 9.0), vec![11], "{:?}", m);
    }
}

#[test]
fn a_flat_patchs_array_falls_between_the_box_indices() {
    let root = format!(
        "{}#X obj 0 0 f 0;\n#X array pd_flat 2 float 3;\n#A 0 1 2;\n#X obj 0 30 f 1;\n",
        C
    );
    for m in MODES {
        let p = load("flat", &root, &[], m);
        assert!(p.nesting.is_empty(), "{:?}", m);
        assert_eq!(serials(&p), vec![1], "{:?}", m);
        assert_eq!(places(&p, 1.0), vec![1], "{:?}", m);
    }
}
