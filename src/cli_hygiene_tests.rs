//! Command-line hygiene of the real `pdlang` binary (docs/CLI.md), run from a fresh empty directory, in order:
//!
//! * `--help` / `-h`: exit 0, the usage on stdout, nothing on stderr, no file;
//! * a command-line error (no args, a missing option value, a missing input file, an unknown option, an unknown
//!   target, two inputs, an unknown or deleted command name): exit 1, nothing on stdout, a `pdlang: error: ` line on
//!   stderr, no file;
//! * the internal commands used wrongly (`render-emit-mul*`, `render-emit-ctx*`, `dev`): exit 2, their usage on
//!   stderr, no file;
//! * `--version`: exit 0, no file;
//! * a refused patch: exit 1, nothing on stdout, `<file>:<line>:<col>: error: unknown object class ...` first on
//!   stderr, no output file;
//! * a good patch: exit 0, nothing printed, exactly one new file, `<stem>.o`.
//!
//! The exit status is the process's (`main_entry`), and a stray `println!` / `eprintln!` shows: the in-process tests
//! of the driver (`crates/pdlang-driver/src/driver/cli_hygiene_tests.rs`) read only the streams `run_io` is given.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdlang");

/// A fresh empty directory under `$SCRATCH_DIR` (else the system temp dir), removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_cli_hygiene_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        v.sort();
        v
    }

    /// Run the binary in this directory: (status, stdout, stderr).
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let o = Command::new(BIN)
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap_or_else(|e| panic!("{}: {}", BIN, e));
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).to_string(),
            String::from_utf8_lossy(&o.stderr).to_string(),
        )
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cli_hygiene() {
    let d = Dir::new();
    let none: Vec<String> = Vec::new();

    for a in ["--help", "-h", "--help-all"] {
        let (rc, out, err) = d.run(&[a]);
        assert_eq!(rc, 0, "pdlang {}: exit", a);
        assert!(
            out.lines().any(|l| l.starts_with("USAGE: pdlang")),
            "pdlang {}: no usage on stdout",
            a
        );
        assert_eq!(err, "", "pdlang {}: stderr", a);
        assert_eq!(d.files(), none, "pdlang {} wrote a file", a);
    }

    let errors: &[&[&str]] = &[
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
    ];
    for a in errors {
        let (rc, out, err) = d.run(a);
        assert_eq!(rc, 1, "pdlang {:?}: exit; stderr {}", a, err);
        assert_eq!(out, "", "pdlang {:?}: stdout", a);
        assert!(
            err.lines().any(|l| l.starts_with("pdlang: error: ")),
            "pdlang {:?}: no 'pdlang: error: ' line on stderr: {}",
            a,
            err
        );
        assert_eq!(d.files(), none, "pdlang {:?} wrote a file", a);
    }

    let internal: &[&[&str]] = &[
        &["render-emit-mul"],
        &["render-emit-mul-wasm"],
        &["render-emit-ctx-arm", "x.pd"],
        &["dev"],
    ];
    for a in internal {
        let (rc, _, err) = d.run(a);
        assert_eq!(rc, 2, "internal pdlang {:?}: exit; stderr {}", a, err);
        assert!(
            err.lines().any(|l| l.starts_with("usage: pdlang")),
            "internal pdlang {:?}: no usage on stderr: {}",
            a,
            err
        );
        assert_eq!(d.files(), none, "internal pdlang {:?} wrote a file", a);
    }

    let (rc, _, err) = d.run(&["--version"]);
    assert_eq!(rc, 0, "pdlang --version: exit; stderr {}", err);
    assert_eq!(d.files(), none, "pdlang --version wrote a file");

    // Connected: an unconnected box of an unknown class is dropped with a warning.
    std::fs::write(
        d.0.join("bad.pd"),
        "#N canvas 0 0 450 300 12;\n#X obj 30 30 oscc~ 440;\n#X obj 30 60 dac~;\n#X connect 0 0 1 0;\n",
    )
    .unwrap();
    let (rc, out, err) = d.run(&["bad.pd"]);
    assert_eq!(rc, 1, "pdlang bad.pd: exit; stderr {}", err);
    assert_eq!(out, "", "pdlang bad.pd: stdout");
    let first = err.lines().next().unwrap_or("");
    assert!(
        first.starts_with("bad.pd:2:14: error: unknown object class 'oscc~'"),
        "pdlang bad.pd: first stderr line: {}",
        first
    );
    assert_eq!(d.files(), ["bad.pd"], "pdlang bad.pd left a file");

    // hvcc's tests/pd/signal/test-osc.pd, through its verbatim copy in the compliance suite.
    let osc =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/patches/hvsignal/hvsignal-test-osc.pd");
    std::fs::copy(&osc, d.0.join("test-osc.pd"))
        .unwrap_or_else(|e| panic!("{}: {}", osc.display(), e));
    let (rc, out, err) = d.run(&["test-osc.pd"]);
    assert_eq!(rc, 0, "pdlang test-osc.pd: exit; stderr {}", err);
    assert_eq!(
        (out.as_str(), err.as_str()),
        ("", ""),
        "pdlang test-osc.pd printed"
    );
    assert_eq!(
        d.files(),
        ["bad.pd", "test-osc.o", "test-osc.pd"],
        "pdlang test-osc.pd left"
    );
}
