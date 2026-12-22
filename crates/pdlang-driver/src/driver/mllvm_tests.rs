//! `-mllvm <option>` (docs/CLI.md): an LLVM option reaches the compile's mid-end and code generator, an option
//! LLVM does not take is a usage error that writes nothing, and a compile with options leaves this process's LLVM
//! as it was (the compile runs in a child process, `super::compile_in_child`).
//!
//! The child is this test binary, run on [`child_process_entry`] alone with the driver's arguments in
//! [`CHILD_ARGS`]: that test runs the internal commands' dispatch on them (as `pdlang` would) and exits with its
//! status.

use super::*;

/// The environment variable holding a child's arguments, separated by [`SEP`].
const CHILD_ARGS: &str = "PDLANG_MLLVM_TEST_CHILD_ARGS";
const SEP: char = '\u{1f}';

/// What libtest prints on standard output before the one test it runs.
const LIBTEST_HEAD: &str = "\nrunning 1 test\n";

/// The test-build form of the driver's `child_output`: this test binary on [`child_process_entry`].
pub(super) fn child_output(args: &[String]) -> std::io::Result<std::process::Output> {
    assert!(args.iter().all(|a| !a.contains(SEP)), "{:?}", args);
    let mut r = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "driver::mllvm_tests::child_process_entry",
            "--nocapture",
            "--test-threads=1",
            "-q",
        ])
        .env(CHILD_ARGS, args.join(&SEP.to_string()))
        .stdin(std::process::Stdio::null())
        .output()?;
    if let Some(rest) = r.stdout.strip_prefix(LIBTEST_HEAD.as_bytes()) {
        r.stdout = rest.to_vec();
    }
    Ok(r)
}

/// In a child ([`child_output`]): run the commands' dispatch on [`CHILD_ARGS`] and exit with its status. Run as a
/// test of its own (no [`CHILD_ARGS`]), it does nothing.
#[test]
fn child_process_entry() {
    let Ok(a) = std::env::var(CHILD_ARGS) else {
        return;
    };
    let argv: Vec<String> = std::iter::once("pdlang".to_string())
        .chain(a.split(SEP).map(str::to_string))
        .collect();
    let code = crate::run(&argv);
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    std::process::exit(code as i32);
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Run the driver in this process on `a`: (status, stdout, stderr).
fn drive(a: &[&str]) -> (u8, String, String) {
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&argv(a), &mut o, &mut e);
    (
        rc,
        String::from_utf8_lossy(&o).to_string(),
        String::from_utf8_lossy(&e).to_string(),
    )
}

/// A compliance-suite patch, `tests/patches/<rel>`.
fn suite(rel: &str) -> String {
    format!("{}/../../tests/patches/{}", env!("CARGO_MANIFEST_DIR"), rel)
}

/// A fresh empty directory under the system's temporary one.
fn fresh_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdlang_mllvm_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// hvcc's `tests/pd/signal/test-line.pd` (its copy in the suite): LLVM's loop unroller changes its -O2 IR, and
/// its IR holds switches of two cases, lowered to compares under the default `-min-jump-table-entries` (4).
fn line() -> String {
    suite("hvsignal/hvsignal-test-line.pd")
}

/// `-S` (`-emit-llvm` when `ir`) of [`line`] to standard output, at -O2, with `-mllvm` before each of `llvm`.
fn line_out(ir: bool, llvm: &[&str]) -> (u8, String, String) {
    let p = line();
    let mut a = vec!["-O2", "-S", "-o", "-", p.as_str()];
    if ir {
        a.insert(2, "-emit-llvm");
    }
    for v in llvm {
        a.extend(["-mllvm", v]);
    }
    drive(&a)
}

#[test]
fn an_option_reaches_the_mid_end_and_the_code_generator() {
    let (rc, ir, e) = line_out(true, &[]);
    assert_eq!((rc, e.as_str()), (0, ""));
    let (_, asm, _) = line_out(false, &[]);
    // A mid-end option: no unrolling.
    let (rc, no_unroll, e) = line_out(true, &["-unroll-threshold=0"]);
    assert_eq!((rc, e.as_str()), (0, ""));
    assert!(!no_unroll.is_empty() && no_unroll != ir);
    // Its value given apart, as LLVM reads `-unroll-threshold 0`.
    assert_eq!(line_out(true, &["-unroll-threshold", "0"]).1, no_unroll);
    assert_eq!(line_out(true, &["--unroll-threshold=0"]).1, no_unroll);
    // A code-generator option: the switch becomes a jump table. It is set after the default each code-generation
    // scope sets (`compile::codegen_scope`), so it holds; the IR before the code generator does not move.
    let (rc, jt, e) = line_out(false, &["-min-jump-table-entries=2"]);
    assert_eq!((rc, e.as_str()), (0, ""));
    assert!(!jt.is_empty() && jt != asm);
    assert_eq!(line_out(true, &["-min-jump-table-entries=2"]).1, ir);
}

#[test]
fn an_option_llvm_does_not_take_is_a_usage_error_that_writes_nothing() {
    let d = fresh_dir("refused");
    let o = d.join("x.o");
    let o = o.to_str().unwrap();
    let p = line();
    let cases: &[(&[&str], &str, &str)] = &[
        (
            &["-pdlang-no-such-option"],
            "unknown argument: '-mllvm -pdlang-no-such-option'",
            "LLVM has no option '-pdlang-no-such-option' ('-mllvm -help-list-hidden' lists the options it takes)",
        ),
        (
            &["-unroll-threshold=0", "--pdlang-no-such-option=1"],
            "unknown argument: '-mllvm --pdlang-no-such-option=1'",
            "LLVM has no option '-pdlang-no-such-option' ('-mllvm -help-list-hidden' lists the options it takes)",
        ),
        (
            &["-unroll-count=abc"],
            "invalid LLVM option: '-mllvm -unroll-count=abc'",
            "LLVM: for the --unroll-count option: 'abc' value invalid for uint argument!",
        ),
        (
            &["-unroll-count", "2", "3"],
            "unknown argument: '-mllvm 3'",
            "'-mllvm -unroll-count -mllvm 2' takes no further value",
        ),
        (
            &["-unroll-count=2", "3"],
            "unknown argument: '-mllvm 3'",
            "'-mllvm -unroll-count=2' takes no further value",
        ),
        (
            &["2"],
            "unknown argument: '-mllvm 2'",
            "'2' is not an LLVM option, which starts with '-'",
        ),
    ];
    for (llvm, message, note) in cases {
        let mut a = vec!["-c", "-o", o, p.as_str()];
        for v in *llvm {
            a.extend(["-mllvm", v]);
        }
        let (rc, out, err) = drive(&a);
        assert_eq!(
            (rc, out.as_str(), err.as_str()),
            (
                EXIT_ERROR,
                "",
                format!("pdlang: error: {}\npdlang: note: {}\n", message, note).as_str()
            ),
            "{:?}",
            llvm
        );
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            0,
            "{:?} wrote a file",
            llvm
        );
    }
    // The same options compile.
    let (rc, _, err) = drive(&["-c", "-o", o, &p, "-mllvm", "-unroll-count=2"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(Path::new(o).is_file());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_compile_with_options_leaves_this_process_as_it_was() {
    let (_, plain, _) = line_out(false, &[]);
    let (rc, with, e) = line_out(false, &["-min-jump-table-entries=2", "-unroll-threshold=0"]);
    assert_eq!((rc, e.as_str()), (0, ""));
    assert_ne!(with, plain);
    let (rc, after, e) = line_out(false, &[]);
    assert_eq!((rc, e.as_str()), (0, ""));
    assert_eq!(after, plain);
    // A fresh process gives the same.
    let p = line();
    let fresh = child_output(&argv(&["-O2", "-S", "-o", "-", &p])).unwrap();
    assert!(fresh.status.success());
    assert_eq!(String::from_utf8_lossy(&fresh.stdout), plain);
}

#[test]
fn an_option_that_ends_llvms_parse_prints_and_compiles_nothing() {
    let d = fresh_dir("version");
    let o = d.join("x.o");
    let p = line();
    let (rc, out, err) = drive(&["-o", o.to_str().unwrap(), &p, "-mllvm", "-version"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(out.contains("LLVM version "), "{}", out);
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn llvm_groups_take_a_separate_value_with_its_option() {
    let a = argv(&["-a", "-b", "2", "3", "x", "-c=1"]);
    let g: Vec<Vec<String>> = llvm_groups(&a).into_iter().map(|g| g.to_vec()).collect();
    assert_eq!(
        g,
        vec![argv(&["-a"]), argv(&["-b", "2", "3", "x"]), argv(&["-c=1"])]
    );
    assert_eq!(
        llvm_groups(&argv(&["x", "-a"])).len(),
        2,
        "a first word without '-' is alone"
    );
}
