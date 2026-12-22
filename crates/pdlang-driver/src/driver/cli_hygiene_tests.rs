//! The public driver's command-line hygiene (docs/CLI.md), in process from an empty directory: `--help` / `-h` /
//! `--version` write no file; a command-line error prints a `pdlang: error: ` line on stderr, nothing on stdout,
//! exits 1 and writes no file; a refused patch prints its `<file>:<line>:<col>: error:` first and leaves no output;
//! a good patch is silent and leaves exactly `<stem>.o`. The same checks through the real binary, with the internal
//! commands' usage (printed by `eprintln!`, which a test cannot capture in process), are the root package's
//! `cli_hygiene` integration test (`src/cli_hygiene_tests.rs`).

use super::*;

/// The patch with an unknown class, connected (an unconnected box of an unknown class is dropped with a warning).
const BAD: &str =
    "#N canvas 0 0 450 300 12;\n#X obj 30 30 oscc~ 440;\n#X obj 30 60 dac~;\n#X connect 0 0 1 0;\n";

/// hvcc's `tests/pd/signal/test-osc.pd`, through its verbatim copy in the compliance suite.
fn test_osc() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/patches/hvsignal/hvsignal-test-osc.pd");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

#[test]
fn help_and_version_write_no_file() {
    let d = Dir::new("hyg_help");
    for flag in ["--help", "-h", "--version"] {
        let (rc, _, err) = drive_in(&d, &[flag]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", flag);
        assert!(d.files().is_empty(), "{} wrote {:?}", flag, d.files());
    }
}

#[test]
fn command_line_errors_exit_1_on_stderr_and_write_no_file() {
    let d = Dir::new("hyg_err");
    let cases: &[&[&str]] = &[
        &[],
        &["-o"],
        &["-o", "out.o"],
        &["out.o"],
        &["--no-such-option", "x.pd"],
        &["--target=mips", "x.pd"],
        &["-c", "a.pd", "b.pd"],
        &["frobnicate", "x.pd", "y.o"],
        &["render-emit", "a.o", "a.ll"],
        &["render-emit-patch", "x.pd", "a.o"],
        &["-mllvm", "-pdlang-no-such-llvm-option", "x.pd"],
        &["-Xclang", "-ast-dump", "x.pd"],
        &["-S", "-Xclang", "-disable-llvm-passes", "x.pd"],
    ];
    for a in cases {
        let (rc, out, err) = drive_in(&d, a);
        assert_eq!(rc, EXIT_ERROR, "argv {:?}: {}", a, err);
        assert_eq!(out, "", "argv {:?} printed on stdout", a);
        assert!(
            err.lines().any(|l| l.starts_with("pdlang: error: ")),
            "argv {:?}: no 'pdlang: error: ' line on stderr: {}",
            a,
            err
        );
        assert!(d.files().is_empty(), "argv {:?} wrote {:?}", a, d.files());
    }
}

#[test]
fn refused_patch_names_the_box_and_leaves_no_output() {
    let d = Dir::new("hyg_bad");
    d.write("bad.pd", BAD);
    let (rc, out, err) = drive_in(&d, &["bad.pd"]);
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert_eq!(out, "");
    let first = err.lines().next().unwrap_or("");
    assert!(
        first.starts_with("bad.pd:2:14: error: unknown object class 'oscc~'"),
        "first stderr line: {}",
        first
    );
    assert_eq!(d.files(), ["bad.pd"]);
}

#[test]
fn good_patch_is_silent_and_writes_only_its_object() {
    let d = Dir::new("hyg_good");
    d.write("test-osc.pd", &test_osc());
    let (rc, out, err) = drive_in(&d, &["test-osc.pd"]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    assert_eq!(d.files(), ["test-osc.o", "test-osc.pd"]);
}

#[test]
fn print_pipeline_passes_prints_and_writes_no_file() {
    let d = Dir::new("hyg_pipe");
    d.write("test-osc.pd", &test_osc());
    for a in [
        &["-print-pipeline-passes", "test-osc.pd"][..],
        &[
            "-O3",
            "-c",
            "-print-pipeline-passes",
            "test-osc.pd",
            "-o",
            "x.o",
        ][..],
    ] {
        let (rc, out, err) = drive_in(&d, a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", a);
        assert!(
            out.starts_with("memprof-remove-attributes,"),
            "{:?}: {}",
            a,
            out
        );
        assert_eq!(d.files(), ["test-osc.pd"], "{:?}", a);
    }
}
