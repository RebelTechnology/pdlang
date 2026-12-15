//! An object box's `$<digit>` written with no backslash before it (`[s a$1]`, file text `a$1`: a hand-written file;
//! Pd saves `a\$1`). The pd modes read it as Pd reads it at load ([`resolve_obj_pd`]): Pd evaluates the file with no
//! arguments, so a whole `$N` is 0 (N > 0) and any other atom keeps its dollars for the box's creation, which expands
//! them as it expands `a\$1`; a lone `$N` past the arguments stays as written. hvcc mode keeps the text, as hvcc does,
//! and refuses a send / receive name or a `sel` case holding one ([`hv_bare_dollar_refusal`]). Pd's results (plibpd,
//! an abstraction `[pqw_ab 5 foo]`): `[f $1]` gives 0, `[symbol a$2]` `afoo`, `[symbol a$2-\$1]` `afoo-5`, each but
//! the escaped one with Pd's post "<atom>: argument number out of range". The renders against libpd are the
//! compliance test suite's `pdul_*` rows (`tests/cases/dolload.mk`).

use super::*;
use crate::pdparse::CompatMode;

const C: &str = "#N canvas 0 0 100 100 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn vals(args: &[&str]) -> Vec<String> {
    std::iter::once("1002")
        .chain(args.iter().copied())
        .map(String::from)
        .collect()
}

fn obj(raw: &str, v: &[String]) -> Option<String> {
    resolve_obj_pd(raw, v, HvArg::No, true).expect("resolves")
}

#[test]
fn an_unescaped_dollar_in_range_is_the_arguments_text() {
    let v = vals(&["5", "foo"]);
    assert_eq!(obj("a$1", &v).as_deref(), Some("a5"));
    assert_eq!(obj("a$2", &v).as_deref(), Some("afoo"));
    assert_eq!(obj("$0-x", &v).as_deref(), Some("1002-x"));
    assert_eq!(obj("$1-$2", &v).as_deref(), Some("5-foo"));
    // as its escaped spelling is
    for raw in ["a$1", "$0-x", "$1-$2", "x$2y"] {
        let esc = raw.replace('$', "\\$");
        assert_eq!(
            obj(raw, &v),
            resolve_raw_pd(&esc, &v, HvArg::No, true).unwrap(),
            "{}",
            raw
        );
    }
}

#[test]
fn an_unescaped_dollar_past_the_arguments_stays_as_written() {
    let root = vals(&[]);
    // Pd's name `a$1` (pdt_b: `[s a$1]` reaches `[r a$1]`), never `resolve_raw`'s `a0`
    assert_eq!(obj("a$1", &root).as_deref(), Some("a\\$1"));
    assert_eq!(obj("$1-$10", &root).as_deref(), Some("\\$1-\\$10"));
    assert_eq!(obj("$2-x", &vals(&["5"])).as_deref(), Some("\\$2-x"));
    // beside `$0`, `$0` expands and the other stays
    assert_eq!(obj("$0-$1", &root).as_deref(), Some("1002-\\$1"));
    // the escaped spelling keeps `resolve_raw`'s `0`
    assert_eq!(pd_escaped("a\\$1", &root).as_deref(), Some("a0"));
}

fn pd_escaped(raw: &str, v: &[String]) -> Option<String> {
    resolve_raw_pd(raw, v, HvArg::No, true).expect("resolves")
}

#[test]
fn a_mixed_escaped_and_unescaped_atom_expands_both() {
    let v = vals(&["5", "foo"]);
    assert_eq!(obj("a$2-\\$1", &v).as_deref(), Some("afoo-5"));
    assert_eq!(obj("\\$1$2", &v).as_deref(), Some("5foo"));
    assert_eq!(obj("a$1-\\$2", &vals(&[])).as_deref(), Some("a\\$1-\\$2"));
    // an atom with another backslash is left as written
    assert_eq!(obj("\\\\\\$0-$1", &v), None);
    assert_eq!(obj("a\\,$1", &v), None);
}

#[test]
fn a_whole_unescaped_dollar_is_zero_or_dollar_zero() {
    // Pd reads a whole `$1` with no arguments: the float 0, in an abstraction with arguments too
    let v = vals(&["5", "foo"]);
    for raw in ["$1", "$2", "$12", "$01"] {
        assert_eq!(obj(raw, &v).as_deref(), Some("0"), "{}", raw);
        assert_eq!(obj(raw, &vals(&[])).as_deref(), Some("0"), "{}", raw);
    }
    assert_eq!(obj("$0", &v).as_deref(), Some("1002"));
    assert_eq!(obj("$00", &v).as_deref(), Some("1002"));
    // the escaped whole `\$1` is the argument
    assert_eq!(pd_escaped("\\$1", &v).as_deref(), Some("5"));
    // no `$<digit>`: nothing to do
    assert_eq!(obj("a$b", &v), None);
    assert_eq!(obj("$", &v), None);
}

#[test]
fn hvcc_mode_keeps_the_unescaped_text() {
    let v = vals(&["5"]);
    assert_eq!(resolve_raw("$1", &v, HvArg::No, true).unwrap(), None);
    assert_eq!(resolve_raw("a$1", &v, HvArg::No, true).unwrap(), None);
    // beside an escaped one, only the escaped one is replaced
    assert_eq!(
        resolve_raw("a$1-\\$1", &v, HvArg::No, true)
            .unwrap()
            .as_deref(),
        Some("a$1-5")
    );
}

fn dir(tag: &str, files: &[(&str, String)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_dolload_{}_{}", tag, std::process::id()));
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

/// The first argument of each `name` box, in node order.
fn first_args(p: &Patch, name: &str) -> Vec<String> {
    p.nodes
        .iter()
        .filter(|n| n.name == name)
        .map(|n| match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            Some(Arg::Num(x)) => format!("{}", x),
            None => String::new(),
        })
        .collect()
}

/// pdt_a's shape: `[loadbang] -> [pdab foo]`, whose `[s a$1]` and `[r b$1]` are `afoo` and `bfoo`; the root's
/// `[s a$1]` / `[r a$1]` are both Pd's `a$1`.
fn abs_dir(tag: &str) -> std::path::PathBuf {
    dir(
        tag,
        &[
            (
                "root.pd",
                format!(
                    "{}#X obj 0 0 loadbang;\n#X obj 0 30 pdab foo;\n#X obj 0 60 s a$1;\n#X obj 0 90 r a$1;\n\
                     #X obj 0 120 print x;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n",
                    C
                ),
            ),
            (
                "pdab.pd",
                format!(
                    "{}#X obj 0 0 inlet;\n#X obj 0 30 s a$1;\n#X obj 0 60 r b$1;\n#X obj 0 90 sel c$1;\n\
                     #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
                    C
                ),
            ),
        ],
    )
}

#[test]
fn pd_modes_expand_an_abstractions_unescaped_dollar() {
    let d = abs_dir("abs");
    for m in PD_MODES {
        let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{:?}: {:?}", m, e));
        let mut s = first_args(&p, "s");
        s.sort();
        assert_eq!(s, vec!["a\\$1".to_string(), "afoo".to_string()], "{:?}", m);
        let mut r = first_args(&p, "r");
        r.sort();
        assert_eq!(r, vec!["a\\$1".to_string(), "bfoo".to_string()], "{:?}", m);
        assert_eq!(first_args(&p, "sel"), vec!["cfoo".to_string()], "{:?}", m);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn hvcc_mode_refuses_an_unescaped_dollar_send_receive_or_sel_at_its_box() {
    let d = abs_dir("hv");
    match load(&d, CompatMode::Hvcc) {
        Err(LoadError::Refused(e)) => {
            for (name, line) in [
                ("a$1", "root.pd:4:"),
                ("a$1", "root.pd:5:"),
                ("b$1", "pdab.pd:4:"),
            ] {
                let text = format!(
                    "control send / receive name `{}` (a `$`, backslash or quote in the name) is not supported",
                    name
                );
                assert!(
                    e.iter()
                        .any(|x| x.to_string().contains(&text) && x.to_string().contains(line)),
                    "{} {}: {:?}",
                    name,
                    line,
                    e
                );
            }
            assert!(
                e.iter().any(|x| x
                    .to_string()
                    .contains("`sel` case `c$1` (a `$`, backslash or quote) is not supported")),
                "{:?}",
                e
            );
        }
        other => panic!("hvcc: expected the refusal, got {:?}", other.map(|x| x.1)),
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn hvcc_mode_admits_other_boxes_and_escaped_names() {
    let d = dir(
        "hvok",
        &[(
            "root.pd",
            format!(
                "{}#X obj 0 0 loadbang;\n#X obj 0 30 s a\\$1;\n#X obj 0 60 symbol a$1;\n#X obj 0 90 s~ $0-a;\n",
                C
            ),
        )],
    );
    let (p, _) = load(&d, CompatMode::Hvcc).unwrap_or_else(|e| panic!("{:?}", e));
    assert_eq!(first_args(&p, "s"), vec!["a0".to_string()]);
    assert_eq!(first_args(&p, "symbol"), vec!["a$1".to_string()]);
    let _ = std::fs::remove_dir_all(&d);
}

/// A message box's unescaped `$1` is not read at load: pdlang reads it as a message-time `$1` in every mode.
#[test]
fn a_message_box_is_unchanged() {
    let d = dir(
        "msg",
        &[(
            "root.pd",
            format!(
                "{}#X obj 0 0 loadbang;\n#X msg 0 30 a$1 $1 \\$1;\n#X obj 0 60 print;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                C
            ),
        )],
    );
    for m in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let (p, info) = load(&d, m).unwrap_or_else(|e| panic!("{:?}: {:?}", m, e));
        let msg = p.nodes.iter().find(|n| n.name == "msg").expect("msg");
        assert!(
            msg.body.join(" ").contains("a$1 $1 \\$1"),
            "{:?}: {:?}",
            m,
            msg.body
        );
        assert_eq!(info.resolved_atoms, 0, "{:?}", m);
    }
    let _ = std::fs::remove_dir_all(&d);
}
