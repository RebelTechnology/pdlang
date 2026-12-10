//! The pd modes' atom box names with a dollar: a `floatatom`, `symbolatom` or `listbox` reads its label, receive and
//! send fields as Pd 0.56-5's `gatom_unescapit` reads them (src/g_text.c:627-631 at f009fd8d: a field with a leading
//! `-` loses it and keeps its `#`; any other field has each `#` bashed to `$`), then realises each `$0` / `$N` against
//! its canvas as `canvas_realizedollar` does (src/g_canvas.c:290-302): the root's `$0` 1001, a sub-patch its owner's,
//! an abstraction instance its own and its arguments. hvcc mode keeps the fields as written, as pd2hv reads them.

use super::*;
use crate::pdparse::CompatMode;

const C: &str = "#N canvas 0 0 450 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_atomhash_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, root: &str, m: CompatMode) -> Patch {
    let p = d.join(root);
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
        .expect("loads")
        .0
}

fn load_text(body: &str, m: CompatMode) -> Patch {
    load_patch_file_mode("t.pd", &format!("{}{}", C, body), m)
        .expect("loads")
        .0
}

/// The label, receive and send fields of each atom box of `p`, in node order.
fn names(p: &Patch) -> Vec<Vec<String>> {
    p.nodes
        .iter()
        .filter(|n| matches!(n.name.as_str(), "floatatom" | "symbolatom" | "listbox"))
        .map(|n| n.body[4..7].to_vec())
        .collect()
}

#[test]
fn a_hash_zero_name_at_the_root_is_the_roots_dollar_zero() {
    let text = "#X floatatom 20 20 5 0 0 0 #0-lab #0-fr #0-fs 0;\n\
                #X symbolatom 20 50 10 0 0 0 - #0-sr - 0;\n\
                #X listbox 20 80 20 0 0 0 - - x#0-ls 0;\n";
    for m in PD_MODES {
        assert_eq!(
            names(&load_text(text, m)),
            [
                vec!["1001-lab", "1001-fr", "1001-fs"],
                vec!["-", "1001-sr", "-"],
                vec!["-", "-", "x1001-ls"]
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_sub_patchs_hash_zero_is_its_owners() {
    let text = "#N canvas 0 0 300 200 inner 0;\n#X floatatom 20 20 5 0 0 0 - - #0-kx 0;\n\
                #X restore 20 20 pd inner;\n";
    for m in PD_MODES {
        assert_eq!(
            names(&load_text(text, m)),
            [vec!["-", "-", "1001-kx"]],
            "{:?}",
            m
        );
    }
}

#[test]
fn hash_one_and_hash_zero_in_an_abstraction_are_the_instances() {
    let abs = format!(
        "{}#X floatatom 20 20 5 0 0 0 - - #1-fa 0;\n#X floatatom 20 50 5 0 0 0 - - #0-fz 0;\n\
         #X floatatom 20 80 5 0 0 0 - - \\$0-fz 0;\n",
        C
    );
    let root = format!(
        "{}#X obj 20 20 pah_abs one 1;\n#X obj 20 50 pah_abs two 2;\n",
        C
    );
    let d = dir("abs", &[("pah_abs.pd", &abs), ("pah_root.pd", &root)]);
    for m in PD_MODES {
        let n = names(&load(&d, "pah_root.pd", m));
        assert_eq!(n.len(), 6, "{:?}: {:?}", m, n);
        assert_eq!(n[0][2], "one-fa", "{:?}", m);
        assert_eq!(n[3][2], "two-fa", "{:?}", m);
        // `#0` is the instance's `$0`, as the same box written `\$0` reads it: one per instance, not the root's
        for i in [1, 4] {
            assert_eq!(n[i][2], n[i + 1][2], "{:?}", m);
            assert!(n[i][2].ends_with("-fz"), "{:?}: {}", m, n[i][2]);
            assert!(!n[i][2].contains(['$', '#', '\\']), "{:?}: {}", m, n[i][2]);
            assert_ne!(n[i][2], "1001-fz", "{:?}", m);
        }
        assert_ne!(n[1][2], n[4][2], "{:?}", m);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A list box's `\$0` name (how Pd 0.52 and later saves a `$`) is realised as a floatatom's.
#[test]
fn a_dollar_zero_listbox_name_is_realised() {
    let text = "#X listbox 20 20 20 0 0 0 \\$0-lab \\$0-lr \\$0-ly 0;\n";
    for m in PD_MODES {
        assert_eq!(
            names(&load_text(text, m)),
            [vec!["1001-lab", "1001-lr", "1001-ly"]],
            "{:?}",
            m
        );
    }
}

/// A field with a leading `-` loses the `-` and nothing else: `-#0-x` is the name `#0-x`.
#[test]
fn a_dash_hash_name_keeps_its_hash() {
    let text = "#X floatatom 20 20 5 0 0 0 -#0-lab -#0-r -#0-x 0;\n\
                #X listbox 20 50 20 0 0 0 - - -#1 0;\n";
    for m in PD_MODES {
        assert_eq!(
            names(&load_text(text, m)),
            [vec!["#0-lab", "#0-r", "#0-x"], vec!["-", "-", "#1"]],
            "{:?}",
            m
        );
    }
}

/// A bashed `#` with no number after it is Pd's `$`, which no reader takes as a plain name.
#[test]
fn a_hash_without_a_number_is_a_dollar() {
    let n = names(&load_text(
        "#X floatatom 20 20 5 0 0 0 - - a#b 0;\n",
        CompatMode::Libpd,
    ));
    assert!(n[0][2].contains('$'), "{:?}", n);
}

/// hvcc mode keeps the fields as written (pd2hv's floatatom / symbolatom branch; hvcc does not read `#X listbox`).
#[test]
fn hvcc_mode_keeps_the_fields_verbatim() {
    let text = "#X floatatom 20 20 5 0 0 0 #0-lab #0-fr #0-fs 0;\n\
                #X symbolatom 20 50 10 0 0 0 - - -#0-x 0;\n";
    assert_eq!(
        names(&load_text(text, CompatMode::Hvcc)),
        [vec!["#0-lab", "#0-fr", "#0-fs"], vec!["-", "-", "-#0-x"]]
    );
}
