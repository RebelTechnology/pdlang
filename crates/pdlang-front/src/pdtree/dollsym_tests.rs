//! The pd modes' load-time `$` expansion of a box argument holding several dollars ([`resolve_raw_pd`], Pd's
//! `binbuf_realizedollsym`, src/m_binbuf.c): each `$` takes the longest number after it, a number past the
//! arguments stays as written, except as an atom's only dollar ([`resolve_raw`]'s `0`). hvcc mode refuses an atom where one `$N` is a prefix of another (`$1` / `$10`).

use super::*;
use crate::pdparse::CompatMode;

const C: &str = "#N canvas 0 0 100 100 10;\n";

/// `$0` and eleven arguments `a` .. `k`.
fn args11() -> Vec<String> {
    std::iter::once("1001".to_string())
        .chain("abcdefghijk".chars().map(|c| c.to_string()))
        .collect()
}

fn pd(raw: &str, vals: &[String]) -> Option<String> {
    resolve_raw_pd(raw, vals, HvArg::No, true).expect("resolves")
}

#[test]
fn each_dollar_takes_the_longest_number() {
    let v = args11();
    assert_eq!(pd("\\$1-\\$10", &v).as_deref(), Some("a-j"));
    assert_eq!(pd("\\$10\\$1", &v).as_deref(), Some("ja"));
    assert_eq!(pd("\\$11x\\$1", &v).as_deref(), Some("kxa"));
    assert_eq!(pd("\\$0-\\$1", &v).as_deref(), Some("1001-a"));
    // in an atom that holds a `$<digit>`, strtol reads a sign: `$+1` is argument 1, `$-1` is out of range
    assert_eq!(pd("\\$1\\$+1-\\$-1", &v).as_deref(), Some("aa-\\$-1"));
    // a `$` with no number after it stays
    assert_eq!(pd("\\$x-\\$1", &v).as_deref(), Some("\\$x-a"));
}

#[test]
fn a_number_past_the_arguments_stays_as_written() {
    let v = args11();
    assert_eq!(pd("\\$100-\\$2", &v).as_deref(), Some("\\$100-b"));
    // nothing changes: no replacement
    let root = vec!["1001".to_string()];
    assert_eq!(pd("\\$1-\\$10", &root), None);
    // Pd prints the number it read: `$007` past the arguments is `$7`
    assert_eq!(pd("\\$007-x-\\$1", &root).as_deref(), Some("\\$7-x-\\$1"));
}

#[test]
fn a_single_dollar_past_the_arguments_is_resolve_raws() {
    // a root `[s \$1-stop]` / `[delwrite~ \$1-d]` keeps a plain name: hvcc's `0`, not Pd's `$1-stop`
    let root = vec!["1001".to_string()];
    for raw in ["\\$1-foo", "\\$007-x", "a\\$12"] {
        assert_eq!(
            resolve_raw_pd(raw, &root, HvArg::No, true),
            resolve_raw(raw, &root, HvArg::No, true),
            "{}",
            raw
        );
    }
    assert_eq!(pd("\\$1-foo", &root).as_deref(), Some("0-foo"));
    // in range, the single dollar is the argument's text either way
    assert_eq!(pd("\\$2-x", &args11()).as_deref(), Some("b-x"));
    // a restore record's missing argument stays refused
    let e = resolve_raw_pd("\\$1-\\$10", &root, HvArg::No, false).unwrap_err();
    assert!(e.ends_with(HV_OBJ_RESTORE_MISSING_ARG), "{}", e);
}

#[test]
fn a_whole_dollar_atom_is_resolve_raws() {
    let root = vec!["1001".to_string()];
    for raw in ["\\$1", "\\$0", "\\$12"] {
        assert_eq!(
            resolve_raw_pd(raw, &root, HvArg::No, true),
            resolve_raw(raw, &root, HvArg::No, true),
            "{}",
            raw
        );
    }
    // a symbol with no `$<digit>` is no dollar atom
    assert_eq!(pd("\\$+1", &args11()), None);
    assert_eq!(pd("foo", &args11()), None);
}

fn dir(tag: &str, files: &[(&str, String)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_dollsym_{}_{}", tag, std::process::id()));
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

/// The `symbol` boxes' arguments, in node order.
fn symbols(p: &Patch) -> Vec<String> {
    p.nodes
        .iter()
        .filter(|n| n.name == "symbol")
        .map(|n| match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            other => format!("{:?}", other),
        })
        .collect()
}

/// In an abstraction with eleven arguments and in the root (none), the pd modes load the box as Pd does; hvcc mode
/// refuses both with hvcc's prefix text.
#[test]
fn pd_modes_expand_dollar_one_dollar_ten_hvcc_refuses() {
    let d = dir(
        "abs",
        &[
            (
                "root.pd",
                format!(
                    "{}#X obj 0 0 loadbang;\n#X obj 0 30 pdsx a b c d e f g h i j k;\n#X obj 0 60 symbol \\$1-\\$10;\n\
                     #X obj 0 90 print;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 0 0 2 0;\n\
                     #X connect 2 0 3 0;\n",
                    C
                ),
            ),
            (
                "pdsx.pd",
                format!(
                    "{}#X obj 0 0 inlet;\n#X obj 0 30 symbol \\$1-\\$10;\n#X obj 0 60 outlet;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    C
                ),
            ),
        ],
    );
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{:?}: {:?}", m, e));
        let mut s = symbols(&p);
        s.sort();
        // the root's box keeps its text (the parser's spelling of a symbol holding a `$`)
        assert_eq!(
            s,
            vec!["\\$1-\\$10".to_string(), "a-j".to_string()],
            "{:?}",
            m
        );
    }
    match load(&d, CompatMode::Hvcc) {
        Err(LoadError::Refused(e)) => assert!(
            e.iter().any(|x| x.contains(
                "holds both `$1` and `$10`: hvcc's textual replacement of one is a prefix of the other"
            )),
            "{:?}",
            e
        ),
        other => panic!("hvcc: expected the refusal, got {:?}", other.map(|x| x.1)),
    }
    let _ = std::fs::remove_dir_all(&d);
}
