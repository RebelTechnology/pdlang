//! The pd modes' `dollar-zero-value` reading of a `$0` inside a name: ELSE's `canvas.setname` name
//! ([`DOLLAR_ZERO_NAMES`]), and an abstraction box argument written with a bare `$0`, which Pd's load expands as
//! the escaped one ([`pd_load_dollars`]).

use super::*;
use crate::pdparse::CompatMode;

const C: &str = "#N canvas 0 0 450 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const TEXT: &str = "uses a `$0` number as a value";

fn dir(tag: &str, files: &[(&str, String)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_dzero_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

/// The `dollar-zero-value` lines of loading `root.pd` of `d` in mode `m`, each with `d`'s path cut off.
fn warned_in(d: &std::path::Path, m: CompatMode) -> Vec<String> {
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    let (_, i) = load_patch_file_mode(p.to_str().unwrap(), &text, m)
        .unwrap_or_else(|e| panic!("{:?}: {:?}", m, e));
    let at = format!("{}/", d.display());
    i.warnings
        .into_iter()
        .filter(|w| w.contains(TEXT))
        .map(|w| w.line().replace(&at, ""))
        .collect()
}

/// The `dollar-zero-value` lines of a patch of the one box `#X obj 10 10 <obj>;` (a file of `t.pd`).
fn warned(obj: &str, m: CompatMode) -> Vec<String> {
    let text = format!("{}#X obj 10 10 {};\n", C, obj);
    let (_, i) = load_patch_file_mode("t.pd", &text, m).expect("loads");
    i.warnings
        .into_iter()
        .filter(|w| w.contains(TEXT))
        .map(|w| w.line())
        .collect()
}

fn with_else<R>(f: impl FnOnce() -> R) -> R {
    elseargs::with_ext_libraries(vec!["else".into()], f)
}

/// `canvas.setname`'s first argument is the name it binds the canvas to: a `$0` in it is no value, with the
/// `else/` prefix and, where the compile loads ELSE, without it; its depth and mode arguments are values.
#[test]
fn a_canvas_setname_name_is_no_value() {
    for m in PD_MODES {
        for obj in ["else/canvas.setname \\$0-x", "else/canvas.setname \\$0-x 1"] {
            assert_eq!(warned(obj, m), Vec::<String>::new(), "{} {:?}", obj, m);
        }
        assert_eq!(
            with_else(|| warned("canvas.setname \\$0-x", m)),
            Vec::<String>::new(),
            "{:?}",
            m
        );
        // no ELSE loaded: an unknown class, whose every argument is a value
        assert_eq!(warned("canvas.setname \\$0-x", m).len(), 1, "{:?}", m);
        assert_eq!(
            warned("else/canvas.setname cnv \\$0", m),
            vec![format!(
                "pdlang: warning: t.pd:2:1: `else/canvas.setname cnv $0` {} (`else/canvas.setname cnv 1001` \
                 here): pdlang counts `$0` from 1001, Pd from the canvases made before the patch",
                TEXT
            )],
            "{:?}",
            m
        );
        assert_eq!(
            with_else(|| warned("canvas.setname cnv 0 \\$0", m)).len(),
            1,
            "{:?}",
            m
        );
    }
    // hvcc mode gives the warning nowhere
    assert_eq!(
        warned("else/canvas.setname cnv \\$0", CompatMode::Hvcc),
        Vec::<String>::new()
    );
}

/// The abstraction the instance-argument tests load: its `$1` and `$2` used as values.
fn abs_values() -> String {
    format!(
        "{}#X obj 20 20 loadbang;\n#X obj 20 50 f \\$1;\n#X obj 20 80 print v;\n#X obj 120 50 symbol \\$2;\n\
         #X obj 120 80 print s;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n",
        C
    )
}

/// A root box `[pzab $0 $0-x]` written with bare dollars marks the instance's `$1` and `$2` as carrying the
/// `$0` number as the escaped box does: the same two warnings at the abstraction's boxes.
#[test]
fn a_bare_dollar_zero_argument_carries_the_number_as_the_escaped_one() {
    let mut seen = Vec::new();
    for (tag, args) in [("esc", "\\$0 \\$0-x"), ("bare", "$0 $0-x")] {
        let d = dir(
            tag,
            &[
                ("root.pd", format!("{}#X obj 20 20 pzab {};\n", C, args)),
                ("pzab.pd", abs_values()),
            ],
        );
        for m in PD_MODES {
            let w = warned_in(&d, m);
            assert_eq!(
                w,
                vec![
                    format!(
                        "pdlang: warning: pzab.pd:3:1: `f $1` {} (`f 1001` here): pdlang counts `$0` from 1001, \
                         Pd from the canvases made before the patch",
                        TEXT
                    ),
                    format!(
                        "pdlang: warning: pzab.pd:5:1: `symbol $2` {} (`symbol 1001-x` here): pdlang counts `$0` \
                         from 1001, Pd from the canvases made before the patch",
                        TEXT
                    ),
                ],
                "{} {:?}",
                tag,
                m
            );
            seen.push(w);
        }
        // hvcc mode gives no warning, and refuses the bare argument
        if tag == "esc" {
            assert_eq!(warned_in(&d, CompatMode::Hvcc), Vec::<String>::new());
        } else {
            let p = d.join("root.pd");
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(load_patch_file_mode(p.to_str().unwrap(), &text, CompatMode::Hvcc).is_err());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]));
}

/// One level down, a bare `$1-y` argument carries what the parent's `$1` carries; a whole bare `$1` is Pd's
/// load-time 0 and carries nothing; a bare `$0` carries the inner canvas's own number.
#[test]
fn a_nested_bare_argument_carries_its_dollars_numbers() {
    for (tag, inner, want) in [
        ("sym", "$1-y $1", vec!["`symbol $1` uses"]),
        ("whole", "$1 x", vec![]),
        ("own", "x $0", vec!["`f $2` uses"]),
    ] {
        let mid = format!("{}#X obj 20 20 pzin {};\n", C, inner);
        let leaf = format!("{}#X obj 20 20 symbol \\$1;\n#X obj 20 50 f \\$2;\n", C);
        let d = dir(
            tag,
            &[
                ("root.pd", format!("{}#X obj 20 20 pzmid \\$0;\n", C)),
                ("pzmid.pd", mid),
                ("pzin.pd", leaf),
            ],
        );
        for m in PD_MODES {
            let w = warned_in(&d, m);
            assert_eq!(w.len(), want.len(), "{} {:?}: {:?}", tag, m, w);
            for (got, part) in w.iter().zip(&want) {
                assert!(got.contains(part), "{} {:?}: {:?}", tag, m, w);
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// A vanilla box's bare `$0` value argument is warned about as the escaped one is (Pd's load expands it so);
/// a bare `$0` inside a name is not; hvcc mode gives no warning.
#[test]
fn a_bare_dollar_zero_value_in_a_vanilla_box_warns_as_the_escaped_one() {
    for m in PD_MODES {
        for (bare, esc) in [
            ("f $0", "f \\$0"),
            ("symbol $0-x", "symbol \\$0-x"),
            ("symbol $0-\\$0", "symbol \\$0-\\$0"),
        ] {
            let w = warned(bare, m);
            assert_eq!(w, warned(esc, m), "{} {:?}", bare, m);
            assert_eq!(w.len(), 1, "{} {:?}", bare, m);
        }
        assert_eq!(
            warned("f $0", m),
            vec![format!(
                "pdlang: warning: t.pd:2:1: `f $0` {} (`f 1001` here): pdlang counts `$0` from 1001, Pd from the \
                 canvases made before the patch",
                TEXT
            )],
            "{:?}",
            m
        );
        for name in ["s $0-a", "r $0-a"] {
            assert_eq!(warned(name, m), Vec::<String>::new(), "{} {:?}", name, m);
        }
    }
    assert_eq!(warned("f \\$0", CompatMode::Hvcc), Vec::<String>::new());
}

/// A patch of a bare `[f $0]` beside a bare `[symbol $0-x]` and a bare `[s $0-a]`: one warning for each value
/// box, none for the name.
#[test]
fn bare_value_boxes_beside_a_bare_name_warn_each() {
    let d = dir(
        "mixed",
        &[(
            "root.pd",
            format!(
                "{}#X obj 20 20 f $0;\n#X obj 20 50 symbol $0-x;\n#X obj 20 80 s $0-a;\n",
                C
            ),
        )],
    );
    for m in PD_MODES {
        let w = warned_in(&d, m);
        assert_eq!(w.len(), 2, "{:?}: {:?}", m, w);
        assert!(w[0].contains("`f $0` uses"), "{:?}: {:?}", m, w);
        assert!(
            w[1].contains("`symbol $0-x` uses") && w[1].contains("(`symbol 1001-x` here)"),
            "{:?}: {:?}",
            m,
            w
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// An abstraction holding a bare `[f $0]`, loaded twice: one warning, at its box.
#[test]
fn a_bare_dollar_zero_box_in_an_abstraction_loaded_twice_warns_once() {
    let d = dir(
        "twice",
        &[
            (
                "root.pd",
                format!("{}#X obj 20 20 pztw;\n#X obj 20 50 pztw;\n", C),
            ),
            ("pztw.pd", format!("{}#X obj 20 20 f $0;\n", C)),
        ],
    );
    for m in PD_MODES {
        let w = warned_in(&d, m);
        assert_eq!(w.len(), 1, "{:?}: {:?}", m, w);
        assert!(
            w[0].starts_with("pdlang: warning: pztw.pd:2:1: `f $0` uses"),
            "{:?}: {:?}",
            m,
            w
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn pd_load_dollars_reads_what_the_creation_expands() {
    assert_eq!(pd_load_dollars("$0-x"), vec![0]);
    assert_eq!(pd_load_dollars("$0"), vec![0]);
    assert_eq!(pd_load_dollars("$00"), vec![0]);
    assert_eq!(pd_load_dollars("$1"), Vec::<usize>::new());
    assert_eq!(pd_load_dollars("$1-\\$2"), vec![1, 2]);
    assert_eq!(pd_load_dollars("\\$0-x"), vec![0]);
    assert_eq!(pd_load_dollars("x"), Vec::<usize>::new());
    // another backslash: left as written, only the escaped dollars read
    assert_eq!(pd_load_dollars("$0\\,\\$1"), vec![1]);
}
