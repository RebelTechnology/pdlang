//! ELSE's `format` spelt at expansion ([`elseformat`]): in the pd modes a bare `format` becomes `else/format` only
//! with an ELSE descriptor loaded; its format is the creation argument Pd's load expands, `$k` against each
//! instance's arguments; hvcc mode is unchanged.

use super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_elseformat_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

/// Every node's class and arguments, `class arg ...`, of `root.pd` in `d` loaded in mode `m`.
fn boxes(d: &std::path::Path, m: CompatMode) -> Vec<String> {
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    let (p, _) = load_patch_file_mode(p.to_str().unwrap(), &text, m)
        .unwrap_or_else(|e| panic!("{:?}: expected a patch, got {:?}", m, e));
    p.nodes
        .iter()
        .filter(|n| n.name.ends_with("format"))
        .map(|n| {
            let mut s = n.name.clone();
            for a in &n.args {
                s.push(' ');
                match a {
                    Arg::Num(x) => s.push_str(&format!("{}", x)),
                    Arg::Sym(x) => s.push_str(x),
                }
            }
            s
        })
        .collect()
}

#[test]
fn the_bare_class_is_elses_only_with_its_descriptors_loaded() {
    let root = format!("{C}#X obj 0 0 format rcv-%s;\n#X obj 0 30 else/format %s%d;\n");
    let d = dir("bare", &[("root.pd", &root)]);
    for m in PD_MODES {
        assert_eq!(
            boxes(&d, m),
            ["format rcv-%s", "else/format %s%d"],
            "{:?}",
            m
        );
        let loaded = elseargs::with_ext_libraries(vec!["else".into()], || boxes(&d, m));
        assert_eq!(
            loaded,
            ["else/format rcv-%s", "else/format %s%d"],
            "{:?}",
            m
        );
    }
    let hv = elseargs::with_ext_libraries(vec!["else".into()], || boxes(&d, CompatMode::Hvcc));
    assert_eq!(hv, ["format rcv-%s", "else/format %s%d"]);
}

#[test]
fn each_instance_formats_with_its_own_arguments() {
    let root = format!("{C}#X obj 0 0 pfa a;\n#X obj 0 30 pfa b;\n");
    let abs = format!("{C}#X obj 0 0 else/format \\$1-%s;\n");
    let d = dir("abs", &[("root.pd", &root), ("pfa.pd", &abs)]);
    for m in PD_MODES {
        assert_eq!(
            boxes(&d, m),
            ["else/format a-%s", "else/format b-%s"],
            "{:?}",
            m
        );
    }
}
