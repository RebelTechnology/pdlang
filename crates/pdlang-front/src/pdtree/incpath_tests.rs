//! The command line's `-I <dir>` abstraction folders ([`load_patch_file_include`]). hvcc mode
//! follows hvcc's `-p` (the dirs searched after the root dir, LAST FIRST); `libpd` / `pdlang` mode follows Pd's
//! global search path (after every lookup of today, IN ORDER; a root `declare -path D` that is not a folder of the
//! root dir is the first `-I` dir holding `D`). Measured on the same tree with the pinned hvcc and libpd.

use super::*;
use crate::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, String)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_incpath_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

/// `[inlet] -> [print <tag>]`: the tag names the file that was loaded.
fn abs(tag: &str) -> String {
    format!(
        "{}#X obj 0 0 inlet;\n#X obj 0 30 print {};\n#X connect 0 0 1 0;\n",
        C, tag
    )
}

/// A root patch: an optional `declare -path`, then `loadbang` banging each class.
fn root(decl: Option<&str>, classes: &[&str]) -> String {
    let mut s = C.to_string();
    if let Some(d) = decl {
        s.push_str(&format!("#X declare -path {};\n", d));
    }
    s.push_str("#X obj 0 0 loadbang;\n");
    for (i, c) in classes.iter().enumerate() {
        s.push_str(&format!("#X obj {} 30 {};\n", 60 * i, c));
    }
    for i in 0..classes.len() {
        s.push_str(&format!("#X connect 0 0 {} 0;\n", i + 1));
    }
    s
}

fn load(
    d: &std::path::Path,
    file: &str,
    m: CompatMode,
    inc: &[&str],
) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join(file);
    let text = std::fs::read_to_string(&p).unwrap();
    let inc: Vec<String> = inc
        .iter()
        .map(|i| d.join(i).to_string_lossy().to_string())
        .collect();
    load_patch_file_include(p.to_str().unwrap(), &text, m, &inc)
}

/// The `print` tags of the loaded patch, in node order.
fn tags(r: Result<(Patch, LoadInfo), LoadError>, m: CompatMode) -> Vec<String> {
    match r {
        Ok((p, _)) => p
            .nodes
            .iter()
            .filter(|n| n.name == "print")
            .map(|n| match n.args.first() {
                Some(Arg::Sym(s)) => s.clone(),
                other => panic!("{:?}: print arg {:?}", m, other),
            })
            .collect(),
        Err(e) => panic!("{:?}: expected a patch, got {:?}", m, e),
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// A class found only through `-I` is inlined in every mode; without `-I` it is not (an unknown box).
#[test]
fn class_found_only_through_include() {
    let d = dir(
        "only",
        &[
            ("r/root.pd", root(None, &["pinc_b"])),
            ("i1/pinc_b.pd", abs("b_i1")),
        ],
    );
    for m in MODES {
        assert_eq!(
            tags(load(&d, "r/root.pd", m, &["i1"]), m),
            s(&["b_i1"]),
            "{:?}",
            m
        );
        let (p, i) = load(&d, "r/root.pd", m, &[]).expect("loads");
        assert_eq!(i.instances, 0, "{:?}", m);
        assert!(p.nodes.iter().any(|n| n.name == "pinc_b"), "{:?}", m);
        let (_, i) = load(&d, "r/root.pd", m, &["i1"]).expect("loads");
        assert_eq!(
            i.files,
            vec![d.join("i1/pinc_b.pd").to_string_lossy().to_string()]
        );
    }
}

/// Two `-I` dirs with the same name: hvcc searches its `-p` dirs last first (the LAST `-I` wins), Pd its global
/// path in order (the FIRST wins). Measured: logs/orders.txt `main` / `main_rev`.
#[test]
fn two_include_dirs_hvcc_last_wins_pd_modes_first_wins() {
    let d = dir(
        "two",
        &[
            ("r/root.pd", root(None, &["pinc_a"])),
            ("i1/pinc_a.pd", abs("a_i1")),
            ("i2/pinc_a.pd", abs("a_i2")),
        ],
    );
    for m in MODES {
        let fwd = tags(load(&d, "r/root.pd", m, &["i1", "i2"]), m);
        let rev = tags(load(&d, "r/root.pd", m, &["i2", "i1"]), m);
        if m == CompatMode::Hvcc {
            assert_eq!((fwd, rev), (s(&["a_i2"]), s(&["a_i1"])), "{:?}", m);
        } else {
            assert_eq!((fwd, rev), (s(&["a_i1"]), s(&["a_i2"])), "{:?}", m);
        }
    }
}

/// `-I` against a root `declare -path` folder and against the patch's own dir: both beat `-I` in every mode.
#[test]
fn declare_path_and_own_dir_beat_include() {
    let d = dir(
        "decl",
        &[
            ("r/root.pd", root(Some("decl"), &["pinc_c", "pinc_d"])),
            ("r/decl/pinc_c.pd", abs("c_decl")),
            ("i1/pinc_c.pd", abs("c_i1")),
            ("r/pinc_d.pd", abs("d_root")),
            ("i1/pinc_d.pd", abs("d_i1")),
        ],
    );
    for m in MODES {
        assert_eq!(
            tags(load(&d, "r/root.pd", m, &["i1"]), m),
            s(&["c_decl", "d_root"]),
            "{:?}",
            m
        );
    }
}

/// An abstraction found through `-I` looks its own boxes up through `-I` too (its own dir first).
#[test]
fn nested_lookup_through_include() {
    let d = dir(
        "nest",
        &[
            ("r/root.pd", root(None, &["pinc_e"])),
            (
                "i1/pinc_e.pd",
                format!(
                    "{}#X obj 0 0 inlet;\n#X obj 0 30 pinc_f;\n#X connect 0 0 1 0;\n",
                    C
                ),
            ),
            ("i2/pinc_f.pd", abs("f_i2")),
        ],
    );
    for m in MODES {
        assert_eq!(
            tags(load(&d, "r/root.pd", m, &["i1", "i2"]), m),
            s(&["f_i2"]),
            "{:?}",
            m
        );
    }
}

/// A `-I` dir that does not exist is ignored (clang; hvcc's `add_absolute_search_directory`; Pd's failed open).
#[test]
fn missing_include_dir_is_ignored() {
    let d = dir(
        "miss",
        &[
            ("r/root.pd", root(None, &["pinc_a"])),
            ("i1/pinc_a.pd", abs("a_i1")),
            ("i2/pinc_a.pd", abs("a_i2")),
        ],
    );
    for m in MODES {
        assert_eq!(
            tags(
                load(&d, "r/root.pd", m, &["nope", "i1", "nope2", "i2", "nope3"]),
                m
            ),
            tags(load(&d, "r/root.pd", m, &["i1", "i2"]), m),
            "{:?}",
            m
        );
    }
}

/// A root `declare -path D` with no `D` beside the root: Pd's `canvas_path` takes the first global path holding
/// `D`; hvcc joins `D` to the root's dir only and ignores it (measured: logs/orders.txt `decl`).
#[test]
fn declare_path_relative_to_include_in_pd_modes_only() {
    let d = dir(
        "declrel",
        &[
            ("r/root.pd", root(Some("dI"), &["pinc_g"])),
            ("i1/dI/pinc_g.pd", abs("g_i1dI")),
        ],
    );
    for m in MODES {
        let (p, i) = load(&d, "r/root.pd", m, &["i1"]).expect("loads");
        if m == CompatMode::Hvcc {
            assert_eq!(i.instances, 0, "{:?}", m);
            assert!(p.nodes.iter().any(|n| n.name == "pinc_g"), "{:?}", m);
        } else {
            assert_eq!(tags(Ok((p, i)), m), s(&["g_i1dI"]), "{:?}", m);
        }
    }
}

/// hvcc's library abstraction `abs` looks `inlet` up in the user's search paths first: an `inlet.pd` in a `-I`
/// dir is refused in hvcc mode like one beside the patch; a pd mode takes the built-in.
#[test]
fn library_fallthrough_sees_include_dirs() {
    let d = dir(
        "fall",
        &[
            (
                "r/root.pd",
                format!(
                    "{}#X obj 0 0 loadbang;\n#X obj 0 30 abs;\n#X obj 0 60 print x;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    C
                ),
            ),
            ("i1/inlet.pd", format!("{}#X obj 0 0 outlet;\n", C)),
        ],
    );
    for m in MODES {
        let r = load(&d, "r/root.pd", m, &["i1"]);
        if m == CompatMode::Hvcc {
            match r {
                Err(LoadError::Refused(e)) => assert!(
                    e.iter().any(|x| x
                        .to_string()
                        .contains("library abstraction `abs` looks up `inlet`")),
                    "{:?}",
                    e
                ),
                other => panic!("hvcc: expected the refusal, got {:?}", other.map(|x| x.1)),
            }
            assert!(load(&d, "r/root.pd", m, &[]).is_ok());
        } else {
            assert!(r.is_ok(), "{:?}", m);
        }
    }
}

/// hvcc's `libs/pd/poly.pd` looks `x` up in the user's search paths first: an `x.pd` in a `-I` dir is refused in
/// hvcc mode; a pd mode's `poly` is Pd's C class, which no file in a `-I` dir changes.
#[test]
fn poly_fallthrough_sees_include_dirs_in_hvcc_mode_only() {
    let d = dir(
        "polyx",
        &[
            (
                "r/root.pd",
                format!(
                    "{}#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 poly 2;\n#X obj 0 90 print;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    C
                ),
            ),
            (
                "i1/x.pd",
                format!("{}#X obj 0 0 inlet;\n#X obj 0 30 outlet;\n#X connect 0 0 1 0;\n", C),
            ),
        ],
    );
    for m in MODES {
        let r = load(&d, "r/root.pd", m, &["i1"]);
        if m == CompatMode::Hvcc {
            match r {
                Err(LoadError::Refused(e)) => assert!(
                    e.iter().any(|x| x
                        .to_string()
                        .contains("library abstraction `poly` looks up `x`")),
                    "{:?}",
                    e
                ),
                other => panic!("hvcc: expected the refusal, got {:?}", other.map(|x| x.1)),
            }
            assert!(load(&d, "r/root.pd", m, &[]).is_ok());
        } else {
            assert!(r.is_ok(), "{:?}", m);
        }
    }
}

/// With no `-I` the loader is exactly [`load_patch_file_mode`] (and hvcc mode [`load_patch_file_info`]).
#[test]
fn no_include_is_todays_lookup() {
    let d = dir(
        "none",
        &[
            ("r/root.pd", root(Some("decl"), &["pinc_c", "pinc_d"])),
            ("r/decl/pinc_c.pd", abs("c_decl")),
            ("r/pinc_d.pd", abs("d_root")),
        ],
    );
    let p = d.join("r/root.pd");
    let path = p.to_str().unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    for m in MODES {
        let (a, ai) = load_patch_file_include(path, &text, m, &[]).expect("loads");
        let (b, bi) = load_patch_file_mode(path, &text, m).expect("loads");
        assert_eq!(pdparse::dump(&a), pdparse::dump(&b), "{:?}", m);
        assert_eq!(
            (ai.files, ai.dollar_zeros),
            (bi.files, bi.dollar_zeros),
            "{:?}",
            m
        );
    }
    let (a, _) = load_patch_file_include(path, &text, CompatMode::Hvcc, &[]).expect("loads");
    let (b, _) = load_patch_file_info(path, &text).expect("loads");
    assert_eq!(pdparse::dump(&a), pdparse::dump(&b));
}
