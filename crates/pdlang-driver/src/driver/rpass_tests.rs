//! `-Rpass=<regex>`, `-Rpass-missed=<regex>`, `-Rpass-analysis=<regex>` (docs/CLI.md, their rows):
//! LLVM's remarks of the matching passes on standard error, the output unchanged, a regex LLVM cannot compile a
//! usage error that writes nothing, and nothing left behind in this process (the compile runs in the `-mllvm`
//! child, `super::compile_in_child`).

use super::*;

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// A fresh empty directory under the system's temporary one.
fn fresh_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdlang_rpass_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// hvcc's `tests/pd/signal/test-line.pd` (its copy in the suite): its -O2 compile has remarks of each kind.
fn line() -> String {
    format!(
        "{}/../../tests/patches/hvsignal/hvsignal-test-line.pd",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// What one compile of [`line`] gave: its status, standard output and error, and the object it wrote.
struct Run {
    rc: u8,
    out: String,
    err: String,
    object: Option<Vec<u8>>,
}

/// Compile [`line`] in this process to an object in `d` (removed first), with `flags` before the input.
fn compile_line(d: &Path, flags: &[&str]) -> Run {
    let o = d.join("line.o");
    let _ = std::fs::remove_file(&o);
    let p = line();
    let mut a = argv(flags);
    a.extend(argv(&["-c", "-o", o.to_str().unwrap(), &p]));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let rc = run_io(&a, &mut out, &mut err);
    Run {
        rc,
        out: String::from_utf8_lossy(&out).to_string(),
        err: String::from_utf8_lossy(&err).to_string(),
        object: std::fs::read(&o).ok(),
    }
}

/// `r` compiled, wrote nothing on standard output and the object `plain`, and its standard error is remarks only,
/// at least one: LLVM's default printer's form (no debug information, so no location), a message of several lines
/// (the asm printer's instruction counts) going on in lines of its own.
fn assert_remarks(r: &Run, plain: &[u8], what: &str) {
    assert_eq!((r.rc, r.out.as_str()), (0, ""), "{}: {}", what, r.err);
    assert!(!r.err.is_empty(), "{}: no remark", what);
    if let Some(l) = r.err.lines().next() {
        assert!(
            l.starts_with("remark: <unknown>:0:0: "),
            "{}: {:?}",
            what,
            l
        );
    }
    assert!(
        r.object.as_deref() == Some(plain),
        "{}: the object moved",
        what
    );
}

#[test]
fn rpass_prints_the_remarks_of_the_passes_it_names_and_the_same_object() {
    let d = fresh_dir("passed");
    let plain = compile_line(&d, &["-O2"]);
    assert_eq!((plain.rc, plain.err.as_str()), (0, ""));
    let plain = plain.object.unwrap();
    let licm = compile_line(&d, &["-O2", "-Rpass=licm"]);
    assert_remarks(&licm, &plain, "-Rpass=licm");
    // The flag is LLVM's `-pass-remarks`, the lines LLVM's own.
    let mllvm = compile_line(&d, &["-O2", "-mllvm", "-pass-remarks=licm"]);
    assert_eq!(mllvm.err, licm.err);
    // A regex over pass names: every pass's remarks include licm's.
    let all = compile_line(&d, &["-O2", "-Rpass=.*"]);
    assert_remarks(&all, &plain, "-Rpass=.*");
    assert!(all.err.lines().count() > licm.err.lines().count());
    for l in licm.err.lines() {
        assert!(all.err.lines().any(|a| a == l), "{:?}", l);
    }
    // The last of each flag wins, over an `-mllvm -pass-remarks` too.
    assert_eq!(
        compile_line(&d, &["-O2", "-Rpass=pdlang-no-pass", "-Rpass=licm"]).err,
        licm.err
    );
    assert_eq!(
        compile_line(&d, &["-O2", "-mllvm", "-pass-remarks=.*", "-Rpass=licm"]).err,
        licm.err
    );
    let none = compile_line(&d, &["-O2", "-Rpass=licm", "-Rpass=pdlang-no-pass"]);
    assert_eq!((none.rc, none.err.as_str()), (0, ""));
    // -O0 runs no pass.
    let o0 = compile_line(&d, &["-O0", "-Rpass=.*"]);
    assert_eq!((o0.rc, o0.err.as_str()), (0, ""));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rpass_missed_and_rpass_analysis_print_theirs() {
    let d = fresh_dir("kinds");
    let plain = compile_line(&d, &["-O2"]).object.unwrap();
    let passed = compile_line(&d, &["-O2", "-Rpass=.*"]);
    let missed = compile_line(&d, &["-O2", "-Rpass-missed=.*"]);
    let analysis = compile_line(&d, &["-O2", "-Rpass-analysis=.*"]);
    assert_remarks(&missed, &plain, "-Rpass-missed=.*");
    assert_remarks(&analysis, &plain, "-Rpass-analysis=.*");
    assert_ne!(missed.err, passed.err);
    assert_ne!(analysis.err, passed.err);
    assert_ne!(analysis.err, missed.err);
    for (flag, llvm, r) in [
        ("-Rpass-missed=.*", "-pass-remarks-missed=.*", &missed),
        ("-Rpass-analysis=.*", "-pass-remarks-analysis=.*", &analysis),
    ] {
        let m = compile_line(&d, &["-O2", "-mllvm", llvm]);
        assert_eq!(m.err, r.err, "{}", flag);
    }
    // Together, each kind's lines are printed.
    let both = compile_line(&d, &["-O2", "-Rpass-missed=licm", "-Rpass=licm"]);
    assert_remarks(&both, &plain, "-Rpass-missed=licm -Rpass=licm");
    let licm = compile_line(&d, &["-O2", "-Rpass=licm"]).err;
    assert!(both.err.lines().count() > licm.lines().count());
    // A remark is no warning: -Werror leaves it a remark and the compile as it was.
    let werror = compile_line(&d, &["-O2", "-Werror", "-Rpass-missed=.*"]);
    assert_remarks(&werror, &plain, "-Werror -Rpass-missed=.*");
    assert_eq!(werror.err, missed.err);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_invalid_regex_is_a_usage_error_that_writes_nothing() {
    let d = fresh_dir("refused");
    let cases: &[(&[&str], &str)] = &[
        (
            &["-Rpass=["],
            "in pattern '-Rpass=[': brackets ([ ]) not balanced",
        ),
        (
            &["-Rpass-missed=*"],
            "in pattern '-Rpass-missed=*': repetition-operator operand invalid",
        ),
        (
            &["-Rpass=licm", "-Rpass-analysis=a("],
            "in pattern '-Rpass-analysis=a(': parentheses not balanced",
        ),
        (
            &[
                "-mllvm",
                "-unroll-count=2",
                "-Rpass-missed=licm(",
                "-Rpass=licm",
            ],
            "in pattern '-Rpass-missed=licm(': parentheses not balanced",
        ),
        // The regex is joined, and not empty.
        (&["-Rpass="], "argument to '-Rpass' is missing"),
        (
            &["-Rpass-analysis"],
            "argument to '-Rpass-analysis' is missing",
        ),
        (
            &["-Rpass-missed", "licm"],
            "argument to '-Rpass-missed' is missing",
        ),
    ];
    for (flags, message) in cases {
        let r = compile_line(&d, flags);
        assert_eq!(
            (r.rc, r.out.as_str(), r.err.as_str()),
            (
                EXIT_ERROR,
                "",
                format!("pdlang: error: {}\n", message).as_str()
            ),
            "{:?}",
            flags
        );
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            0,
            "{:?} wrote a file",
            flags
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_compile_after_one_with_rpass_is_as_in_a_fresh_process() {
    let d = fresh_dir("after");
    let with = compile_line(&d, &["-O2", "-Rpass=licm", "-Rpass-analysis=licm"]);
    assert!(with.rc == 0 && !with.err.is_empty(), "{}", with.err);
    let after = compile_line(&d, &["-O2"]);
    assert_eq!(
        (after.rc, after.out.as_str(), after.err.as_str()),
        (0, "", "")
    );
    assert!(after.object.as_deref() == with.object.as_deref());
    // A fresh process gives the same object and no remark.
    let o = d.join("fresh.o");
    let p = line();
    let fresh =
        mllvm_tests::child_output(&argv(&["-O2", "-c", "-o", o.to_str().unwrap(), &p])).unwrap();
    assert!(fresh.status.success());
    assert!(
        fresh.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&fresh.stderr)
    );
    assert!(std::fs::read(&o).ok().as_deref() == after.object.as_deref());
    let _ = std::fs::remove_dir_all(&d);
}
