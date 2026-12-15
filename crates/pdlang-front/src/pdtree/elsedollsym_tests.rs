//! ELSE's `dollsym` rewritten at expansion ([`elsedollsym`]): in the pd modes an `else/dollsym` box (a bare `dollsym`
//! only with an ELSE descriptor loaded) becomes a box of the canvas environment its depth walks to (`$0`, the argument
//! count, the arguments) and its stored symbol realised against it; a stored symbol that is not one plain symbol once
//! realised is refused; hvcc mode is unchanged.

use super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_elsedollsym_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

/// The creation arguments of every `else/dollsym` node, in node order, each as its atoms' texts.
fn dollsyms(d: &std::path::Path, m: CompatMode) -> Vec<String> {
    let (p, _) = load(d, m).unwrap_or_else(|e| panic!("{:?}: expected a patch, got {:?}", m, e));
    p.nodes
        .iter()
        .filter(|n| n.name == elsedollsym::DOLLSYM_CLASS)
        .map(|n| {
            n.args
                .iter()
                .map(|a| match a {
                    Arg::Num(x) => format!("{}", x),
                    Arg::Sym(x) => x.clone(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn the_root_environment_and_the_stored_symbol() {
    let root = format!(
        "{C}#X obj 0 0 else/dollsym;\n#X obj 0 30 else/dollsym \\\\\\$0-a;\n#X obj 0 60 else/dollsym 3 \\\\\\$0-b;\n\
         #X obj 0 90 else/dollsym -2 x 9;\n"
    );
    let d = dir("root", &[("root.pd", &root)]);
    for m in PD_MODES {
        assert_eq!(
            dollsyms(&d, m),
            vec!["1001 0", "1001 0 1001-a", "1001 0 1001-b", "1001 0 x"],
            "{:?}",
            m
        );
    }
}

#[test]
fn depth_walks_the_instances() {
    let inner =
        format!("{C}#X obj 0 0 else/dollsym \\\\\\$1-i;\n#X obj 0 30 else/dollsym 1 \\\\\\$1-o;\n");
    let outer =
        format!("{C}#X obj 0 0 pdsym_inner 5;\n#X obj 0 30 else/dollsym \\\\\\$1-\\\\\\$2;\n");
    let root = format!("{C}#X obj 0 0 pdsym_outer 7 q;\n#X obj 0 30 pdsym_outer 8 r;\n");
    let d = dir(
        "depth",
        &[
            ("root.pd", &root),
            ("pdsym_outer.pd", &outer),
            ("pdsym_inner.pd", &inner),
        ],
    );
    for m in PD_MODES {
        assert_eq!(
            dollsyms(&d, m),
            vec![
                "1002 2 7 q 7-q",
                "1003 1 5 5-i",
                "1002 2 7 q 7-o",
                "1004 2 8 r 8-r",
                "1005 1 5 5-i",
                "1004 2 8 r 8-o"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_stored_symbol_that_keeps_a_dollar_is_refused() {
    let root = format!(
        "{C}#X obj 0 0 loadbang;\n#X obj 0 30 else/dollsym \\\\\\$3-x;\n#X connect 0 0 1 0;\n"
    );
    let d = dir("refused", &[("root.pd", &root)]);
    for m in PD_MODES {
        match load(&d, m) {
            Err(LoadError::Refused(es)) => {
                let e = es
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n");
                assert!(
                    e.contains("stores `$3-x` (realised `$3-x`), which is not one plain symbol"),
                    "{}",
                    e
                );
            }
            other => panic!("{:?}: expected a refusal, got {:?}", m, other.map(|_| ())),
        }
    }
}

#[test]
fn bare_dollsym_needs_else_and_hvcc_mode_is_unchanged() {
    let root = format!("{C}#X obj 0 0 dollsym \\\\\\$0-a;\n#X obj 0 30 else/dollsym;\n");
    let d = dir("bare", &[("root.pd", &root)]);
    for m in PD_MODES {
        let (p, _) = load(&d, m).expect("loads");
        assert_eq!(p.nodes[0].name, "dollsym", "{:?}", m);
        assert_eq!(p.nodes[1].args.len(), 2, "{:?}", m);
        let lib = elseargs::with_ext_libraries(vec!["else".to_string()], || load(&d, m));
        let (p, _) = lib.expect("loads");
        assert_eq!(p.nodes[0].name, elsedollsym::DOLLSYM_CLASS, "{:?}", m);
    }
    let (p, _) = load(&d, CompatMode::Hvcc).expect("loads");
    assert!(p.nodes[1].args.is_empty());
}

#[test]
fn which_atoms_the_box_can_carry() {
    assert!(elsedollsym::writable("7"));
    assert!(elsedollsym::writable("foo"));
    assert!(!elsedollsym::writable("a b"));
    assert!(!elsedollsym::writable("$1"));
    assert!(elsedollsym::stored_writable("1001"));
    assert!(!elsedollsym::stored_writable("01"));
    assert!(!elsedollsym::stored_writable("x;y"));
}
