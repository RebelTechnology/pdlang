//! The class lookup per mode ([`load_patch_file_mode`]). In `libpd` / `pdlang` mode a box name vanilla Pd
//! creates is the built-in class even with a `NAME.pd` beside the patch (measured in libpd); hvcc mode keeps hvcc's
//! abstraction-first rule; a name Pd does not create still inlines its file in every mode.

use super::*;
use crate::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
const C: &str = "#N canvas 0 0 100 100 10;\n";

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_abslookup_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, root: &str, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join(root);
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

/// Every node as `name args...`.
fn names(p: &Patch) -> Vec<String> {
    p.nodes
        .iter()
        .map(|n| {
            let mut s = n.name.clone();
            for a in &n.args {
                s.push(' ');
                s.push_str(&match a {
                    Arg::Num(x) => format!("{}", x),
                    Arg::Sym(x) => x.clone(),
                });
            }
            s
        })
        .collect()
}

fn ok(r: Result<(Patch, LoadInfo), LoadError>, m: CompatMode) -> (Vec<String>, LoadInfo) {
    match r {
        Ok((p, i)) => (names(&p), i),
        Err(e) => panic!("{:?}: expected a patch, got {:?}", m, e),
    }
}

const SHADOW_MTOF: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 inlet;\n#X obj 0 30 + 1000;\n\
                           #X obj 0 60 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

fn ctl_root(decl: &str) -> String {
    format!(
        "{}{}#X obj 0 0 loadbang;\n#X msg 0 30 69;\n#X obj 0 60 mtof;\n#X obj 0 90 print x;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        C, decl
    )
}

/// A control class (`mtof`) with `mtof.pd` beside the patch, and in a `declare -path` folder.
#[test]
fn pd_modes_take_the_builtin_control_class_hvcc_the_file() {
    let d = dir(
        "ctl",
        &[
            ("local/root.pd", &ctl_root("")),
            ("local/mtof.pd", SHADOW_MTOF),
            ("decl/root.pd", &ctl_root("#X declare -path lib;\n")),
            ("decl/lib/mtof.pd", SHADOW_MTOF),
        ],
    );
    for root in ["local/root.pd", "decl/root.pd"] {
        for m in MODES {
            let (n, i) = ok(load(&d, root, m), m);
            if m == CompatMode::Hvcc {
                assert!(
                    n.contains(&"+ 1000".to_string()) && !n.contains(&"mtof".to_string()),
                    "{} {:?}: {:?}",
                    root,
                    m,
                    n
                );
                assert_eq!(i.instances, 1, "{} {:?}", root, m);
            } else {
                assert!(
                    n.contains(&"mtof".to_string()) && !n.contains(&"+ 1000".to_string()),
                    "{} {:?}: {:?}",
                    root,
                    m,
                    n
                );
                assert_eq!(i.instances, 0, "{} {:?}", root, m);
            }
        }
    }
}

/// Signal classes (`osc~`, `lop~`) with `osc~.pd` / `lop~.pd` beside the patch.
#[test]
fn pd_modes_take_the_builtin_signal_classes_hvcc_the_files() {
    let d = dir(
        "sig",
        &[
            (
                "root.pd",
                &format!(
                    "{}#X obj 0 0 osc~ 440;\n#X obj 0 30 lop~ 100;\n#X obj 0 60 dac~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
                    C
                ),
            ),
            (
                "osc~.pd",
                &format!("{}#X obj 0 0 inlet;\n#X obj 0 30 phasor~ 1;\n#X obj 0 60 outlet~;\n#X connect 1 0 2 0;\n", C),
            ),
            (
                "lop~.pd",
                &format!(
                    "{}#X obj 0 0 inlet~;\n#X obj 50 0 inlet;\n#X obj 0 30 *~ -1;\n#X obj 0 60 outlet~;\n\
                     #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n",
                    C
                ),
            ),
        ],
    );
    for m in MODES {
        let (n, i) = ok(load(&d, "root.pd", m), m);
        let builtin = n.contains(&"osc~ 440".to_string()) && n.contains(&"lop~ 100".to_string());
        let files = n.contains(&"phasor~ 1".to_string()) && n.contains(&"*~ -1".to_string());
        if m == CompatMode::Hvcc {
            assert!(files && !builtin, "{:?}: {:?}", m, n);
            assert_eq!(i.instances, 2, "{:?}", m);
        } else {
            assert!(builtin && !files, "{:?}: {:?}", m, n);
            assert_eq!(i.instances, 0, "{:?}", m);
        }
    }
}

/// A `print.pd` wrapper holding `[print]`, used as `[print]`: Pd's built-in wins, so no recursion in the pd
/// modes; hvcc mode refuses it as recursion (the pinned hvcc fails at Python's limit, recursion_check.py).
#[test]
fn print_wrapper_is_the_builtin_in_pd_modes_recursion_in_hvcc() {
    let d = dir(
        "print",
        &[
            (
                "root.pd",
                &format!("{}#X obj 0 0 loadbang;\n#X msg 0 30 7;\n#X obj 0 60 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", C),
            ),
            (
                "print.pd",
                &format!(
                    "{}#X obj 0 0 inlet;\n#X obj 0 30 + 100;\n#X obj 0 60 print wrapped;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    C
                ),
            ),
        ],
    );
    for m in MODES {
        let r = load(&d, "root.pd", m);
        if m == CompatMode::Hvcc {
            match r {
                Err(LoadError::Refused(e)) => {
                    assert!(
                        e.iter().any(|x| x
                            .to_string()
                            .contains("object class `print` is the abstraction")),
                        "{:?}",
                        e
                    )
                }
                other => panic!(
                    "hvcc: expected the recursion refusal, got {:?}",
                    other.map(|x| x.1)
                ),
            }
        } else {
            let (n, i) = ok(r, m);
            assert!(
                n.contains(&"print p".to_string()) && !n.contains(&"+ 100".to_string()),
                "{:?}: {:?}",
                m,
                n
            );
            assert_eq!(i.instances, 0, "{:?}", m);
        }
    }
}

/// A name vanilla Pd does not create still inlines its file, in every mode.
#[test]
fn a_name_pd_does_not_create_inlines_in_every_mode() {
    let d = dir(
        "abs",
        &[
            (
                "root.pd",
                &format!(
                    "{}#X obj 0 0 loadbang;\n#X msg 0 30 3;\n#X obj 0 60 p145abs;\n#X obj 0 90 print x;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    C
                ),
            ),
            (
                "p145abs.pd",
                &format!("{}#X obj 0 0 inlet;\n#X obj 0 30 + 5;\n#X obj 0 60 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", C),
            ),
        ],
    );
    assert!(!crate::vanilla_classes::is_vanilla_class("p145abs"));
    for m in MODES {
        let (n, i) = ok(load(&d, "root.pd", m), m);
        assert!(n.contains(&"+ 5".to_string()), "{:?}: {:?}", m, n);
        assert_eq!(i.instances, 1, "{:?}", m);
    }
}

/// hvcc mode through [`load_patch_file_mode`] is exactly [`load_patch_file_info`] (hvcc's rule).
#[test]
fn hvcc_mode_is_the_hvcc_loader() {
    let d = dir(
        "same",
        &[("root.pd", &ctl_root("")), ("mtof.pd", SHADOW_MTOF)],
    );
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    let a = load_patch_file_info(p.to_str().unwrap(), &text).unwrap();
    let b = load_patch_file_mode(p.to_str().unwrap(), &text, CompatMode::Hvcc).unwrap();
    assert_eq!(format!("{:?}", a.0), format!("{:?}", b.0));
    assert_eq!(a.1.instances, b.1.instances);
}

/// hvcc's library abstraction `abs` looks `inlet` / `outlet` up in the user's search paths first, so a
/// user `inlet.pd` is refused in hvcc mode; in a pd mode `inlet` is Pd's built-in and nothing is refused.
#[test]
fn library_fallthrough_to_a_pd_class_is_refused_in_hvcc_mode_only() {
    let d = dir(
        "fall",
        &[
            (
                "root.pd",
                &format!("{}#X obj 0 0 loadbang;\n#X obj 0 30 abs;\n#X obj 0 60 print x;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", C),
            ),
            ("inlet.pd", &format!("{}#X obj 0 0 outlet;\n", C)),
        ],
    );
    for m in MODES {
        let r = load(&d, "root.pd", m);
        if m == CompatMode::Hvcc {
            match r {
                Err(LoadError::Refused(e)) => {
                    assert!(
                        e.iter().any(|x| x
                            .to_string()
                            .contains("library abstraction `abs` looks up `inlet`")),
                        "{:?}",
                        e
                    )
                }
                other => panic!(
                    "hvcc: expected the fall-through refusal, got {:?}",
                    other.map(|x| x.1)
                ),
            }
        } else {
            let (n, _) = ok(r, m);
            assert!(n.contains(&"abs".to_string()), "{:?}: {:?}", m, n);
        }
    }
}

/// hvcc's `libs/pd/poly.pd` looks `x` up in the user's search paths first, so an `x.pd` in a declared folder is
/// refused in hvcc mode; in a pd mode `poly` is Pd's C class (src/x_midi.c), which loads no file: the patch
/// loads, `poly` kept as the box, and `x.pd` is never read.
#[test]
fn library_fallthrough_of_a_pd_class_is_refused_in_hvcc_mode_only() {
    let d = dir(
        "polyx",
        &[
            (
                "root.pd",
                &format!(
                    "{}#X declare -path d;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 poly 2;\n\
                     #X obj 0 90 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    C
                ),
            ),
            (
                "d/x.pd",
                &format!("{}#X obj 0 0 inlet;\n#X obj 0 30 outlet;\n#X connect 0 0 1 0;\n", C),
            ),
        ],
    );
    for m in MODES {
        let r = load(&d, "root.pd", m);
        if m == CompatMode::Hvcc {
            match r {
                Err(LoadError::Refused(e)) => assert!(
                    e.iter().any(|x| x.to_string().contains(
                        "hvcc's library abstraction `poly` looks up `x` in the user's search paths"
                    )),
                    "{:?}",
                    e
                ),
                other => panic!(
                    "hvcc: expected the fall-through refusal, got {:?}",
                    other.map(|x| x.1)
                ),
            }
        } else {
            let (n, i) = ok(r, m);
            assert!(n.contains(&"poly 2".to_string()), "{:?}: {:?}", m, n);
            assert_eq!(i.instances, 0, "{:?}", m);
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
