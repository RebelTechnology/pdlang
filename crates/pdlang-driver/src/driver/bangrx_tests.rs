//! hvcc mode's `bang~` under both host-receive rules. The compliance suite and the irdiff build every `-hvcc` row
//! with `--host-receive-all`, as every hvcc parity run builds, so a refusal only the public driver's default receive rule shows is
//! invisible to them. Each suite root patch holding a `bang~` box that a `-hvcc` row of `tests/cases/*.mk` names is
//! compiled here twice in hvcc mode, as `tests/tools/render.sh` builds a `-hvcc` row (`-fcompat=hvcc
//! --host-receive-all -c`) and with the default rule (no receive flag): both give the same exit code and, when the
//! default build warns of no unexposed receive (`-Wunexposed-receive`), the same object bytes.
//!
//! The patches are found from the row files at test time, so a new `-hvcc` row of a `bang~` patch is covered without
//! an edit here. Each is compiled as committed, under both rules alike (the suite renders a dac~-less patch from a
//! copy `tests/tools/tap.py` gives a `dac~`).

use super::run_io;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The repository root (`crates/pdlang-driver/../..`).
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The patch names of every `<patch>-hvcc` row a rule's target list of `tests/cases/*.mk` names (the words before a
/// rule's `:` on a line that is not a comment, a recipe or a variable assignment).
fn hvcc_row_patches() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let dir = root().join("tests/cases");
    for e in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {}", dir.display(), e)) {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "mk") {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap();
        for line in text.lines() {
            if line.starts_with('#')
                || line.starts_with('\t')
                || line.contains(":=")
                || line.contains("?=")
            {
                continue;
            }
            let Some((targets, _)) = line.split_once(':') else {
                continue;
            };
            for w in targets.split_whitespace() {
                if let Some(patch) = w.strip_suffix("-hvcc") {
                    out.insert(patch.to_string());
                }
            }
        }
    }
    out
}

/// Does `text` (a `.pd` file) hold a `#X obj X Y bang~` box, with or without arguments?
fn holds_bang_tilde(text: &str) -> bool {
    text.split(";\n").any(|rec| {
        let w: Vec<&str> = rec.split_whitespace().collect();
        w.len() >= 5
            && w[0] == "#X"
            && w[1] == "obj"
            && w[2].parse::<i64>().is_ok()
            && w[3].parse::<i64>().is_ok()
            && w[4].trim_end_matches(';') == "bang~"
    })
}

/// `tests/patches/<family>/<patch>.pd` for each `-hvcc` row's patch that holds a `bang~` box, sorted.
fn bang_patches() -> Vec<PathBuf> {
    let names = hvcc_row_patches();
    let pdir = root().join("tests/patches");
    let mut out = Vec::new();
    for fam in std::fs::read_dir(&pdir).unwrap() {
        let fam = fam.unwrap().path();
        if !fam.is_dir() {
            continue;
        }
        for f in std::fs::read_dir(&fam).unwrap() {
            let f = f.unwrap().path();
            let Some(stem) = f.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if f.extension().is_some_and(|x| x == "pd")
                && names.contains(stem)
                && holds_bang_tilde(&std::fs::read_to_string(&f).unwrap())
            {
                out.push(f);
            }
        }
    }
    out.sort();
    out
}

/// Compile `pd` in hvcc mode with `extra` flags into `obj`: (exit code, stderr, the object's bytes or none).
fn compile(pd: &Path, obj: &Path, extra: &[&str]) -> (u8, String, Option<Vec<u8>>) {
    let _ = std::fs::remove_file(obj);
    let mut args: Vec<String> = vec![
        pd.to_string_lossy().to_string(),
        "-fcompat=hvcc".to_string(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    args.extend([
        "-c".to_string(),
        "-o".to_string(),
        obj.to_string_lossy().to_string(),
    ]);
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    (
        rc,
        String::from_utf8_lossy(&e).to_string(),
        std::fs::read(obj).ok(),
    )
}

/// The suite's hvcc-mode `bang~` patches build the same under the default receive rule as under
/// `--host-receive-all`: one exit code, and one object when no receive is left unexposed.
#[test]
fn bangrx_hvcc_rows_build_alike_under_both_receive_rules() {
    let patches = bang_patches();
    // The row files named 12 such patches when this was written (dacless, fbat, hvbangn, hvctl, hvscope, jtop,
    // vanilla): fewer means the row-file reading broke, not that rows went away.
    assert!(patches.len() >= 12, "{:?}", patches);
    let base = std::env::var_os("SCRATCH_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pdlang_driver_bangrx_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut bad = Vec::new();
    for pd in &patches {
        let (rc_all, err_all, obj_all) = compile(pd, &dir.join("all.o"), &["--host-receive-all"]);
        let (rc_def, err_def, obj_def) = compile(pd, &dir.join("def.o"), &[]);
        if rc_all != rc_def {
            bad.push(format!(
                "{}: exit {} under --host-receive-all, {} under the default rule\n--- all:\n{}--- default:\n{}",
                pd.display(),
                rc_all,
                rc_def,
                err_all,
                err_def
            ));
        } else if !err_def.contains("[-Wunexposed-receive]") && obj_all != obj_def {
            bad.push(format!(
                "{}: the objects differ (no unexposed receive)\n--- default:\n{}",
                pd.display(),
                err_def
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The row-file reading: a `-hvcc` target among others, a recipe, a comment and an assignment.
#[test]
fn bangrx_finds_the_hvcc_rows_of_bang_patches() {
    let names = hvcc_row_patches();
    for p in [
        "phvbn_bg09_dac",
        "fbat-f85_bg09",
        "pdac_a_bangt",
        "hvctl-pbang_print",
    ] {
        assert!(names.contains(p), "{}", p);
    }
    // vanobj's p247 rows are pd-mode rows only.
    assert!(!names.contains("p247a_first"));
    assert!(holds_bang_tilde(
        "#N canvas 0 0 1 1 10;\n#X obj 20 20 bang~ 5;\n"
    ));
    assert!(holds_bang_tilde(
        "#N canvas 0 0 1 1 10;\n#X obj -3 20 bang~;\n"
    ));
    assert!(!holds_bang_tilde(
        "#N canvas 0 0 1 1 10;\n#X obj 20 20 bang;\n#X msg 0 0 bang~;\n"
    ));
}

/// A dac~-less hvcc-mode `bang~` patch holding a box pdlang does not lower in hvcc mode reports the class check's
/// text and code for that box (the root cause), not the run-time queue's `queue-class` refusal: `[bang~] -> [v foo]`
/// (a class hvcc rejects too; the `help:` line naming the pd modes stays) and `[bang~] -> [f] ... -> [outlet]` at the
/// root (a class hvcc knows).
#[test]
fn bangrx_dacless_hvcc_refusal_is_the_class_checks() {
    let cases: [(&str, &str, &[&str]); 2] = [
        (
            "pbangrx_vconn.pd",
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 bang~;\n#X obj 20 50 v foo;\n#X obj 20 80 print x;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
            &[
                ":3:14: error: `v` (object 1): class `v` is not lowered by pdlang; hvcc rejects it too \
                 (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"v\") [hvcc-unknown-class]",
                ":3:14: help: this patch builds with -fcompat=libpd or -fcompat=pdlang",
            ],
        ),
        (
            "pbangrx_outlet.pd",
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 bang~;\n#X obj 20 50 f;\n#X obj 20 80 + 1;\n\
             #X obj 20 110 print \\$1;\n#X obj 20 140 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 1 1;\n#X connect 1 0 3 0;\n#X connect 1 0 4 0;\n",
            &[
                ":6:15: error: `outlet` (object 4): class `outlet` is not lowered by pdlang; hvcc knows the class \
                 (PdParser.__PD_CLASSES / PdBinopObject), pdlang does not lower it yet [class-not-lowered]",
            ],
        ),
    ];
    let base = std::env::var_os("SCRATCH_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pdlang_driver_bangrx_cls_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut bad = Vec::new();
    for (name, text, want) in cases {
        let pd = dir.join(name);
        std::fs::write(&pd, text).unwrap();
        for extra in [&[][..], &["--host-receive-all"][..]] {
            let (rc, err, obj) = compile(&pd, &dir.join("x.o"), extra);
            let missing: Vec<&&str> = want.iter().filter(|w| !err.contains(**w)).collect();
            if rc != 1 || obj.is_some() || !missing.is_empty() || err.contains("[queue-class]") {
                bad.push(format!(
                    "{} {:?}: exit {}, object {}, missing {:?}\n{}",
                    name,
                    extra,
                    rc,
                    obj.is_some(),
                    missing,
                    err
                ));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
