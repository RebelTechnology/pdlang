//! Tests of the public driver, in process: the exact standard output / standard error text, the
//! exit status and the files left behind. `render-emit-ctx*` (`main.rs`) is the byte reference for
//! the objects.

use super::*;
use std::sync::Mutex;

#[path = "extpath_tests.rs"]
mod extpath_tests;

/// `std::env::set_current_dir` is process-wide: a test that depends on the working directory
/// holds this (also `main.rs`' usage test).
pub(crate) static CWD: Mutex<()> = Mutex::new(());

const HELLO: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Run the driver on `a`: (status, stdout, stderr).
fn drive(a: &[&str]) -> (u8, String, String) {
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&argv(a), &mut o, &mut e);
    (
        rc,
        String::from_utf8_lossy(&o).to_string(),
        String::from_utf8_lossy(&e).to_string(),
    )
}

/// The diagnostics of `err`, one string each: a `warning:` / `error:` line with its `note:` lines joined on (a
/// long message continues in them), the echoed source line and caret skipped.
fn joined(err: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in err.lines() {
        if l.contains(": warning: ") || l.contains(": error: ") {
            out.push(l.to_string());
        } else if let (Some((_, rest)), Some(last)) = (l.split_once(": note: "), out.last_mut()) {
            last.push(' ');
            last.push_str(rest);
        }
    }
    out
}

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_driver_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn p(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }

    fn write(&self, name: &str, text: &str) -> String {
        std::fs::write(self.0.join(name), text).unwrap();
        self.p(name)
    }

    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        v.sort();
        v
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Puts the working directory back when dropped (also when the test panics).
struct Cwd(PathBuf);

impl Drop for Cwd {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

/// Run the driver from inside `d`, with `a` naming its files relative to `d`. A diagnostic then
/// starts with the short name (`c01.pd:5:1: error: ...`) whatever the scratch path, so a test can
/// compare whole lines: a long absolute path would push the message past the printer's
/// 200-character limit and split it across `error:` and `note:` lines (B8 (f)).
fn drive_in(d: &Dir, a: &[&str]) -> (u8, String, String) {
    let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
    let _back = Cwd(std::env::current_dir().unwrap());
    std::env::set_current_dir(&d.0).unwrap();
    drive(a)
}

#[test]
fn help_goes_to_stdout_and_exits_0() {
    for flag in ["--help", "-h"] {
        let (rc, out, err) = drive(&[flag]);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(out, opts::HELP);
    }
    let (rc, out, err) = drive(&["--version"]);
    assert_eq!(rc, 0);
    assert_eq!(
        out,
        format!("pdlang version {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(err.is_empty());
}

#[test]
fn success_prints_nothing_and_matches_render_emit_ctx_byte_for_byte() {
    let d = Dir::new("bytes");
    let pd = d.write("hello.pd", HELLO);
    for (target, legacy) in [
        (None, "render-emit-ctx"),
        (Some("wasm32"), "render-emit-ctx-wasm"),
        (Some("thumbv7em-none-eabihf"), "render-emit-ctx-arm"),
    ] {
        let mine = d.p(&format!("mine_{}.o", legacy));
        let theirs = d.p(&format!("theirs_{}.o", legacy));
        let tflag = target.map(|t| format!("--target={}", t));
        let mut a = vec![pd.as_str(), "-o", mine.as_str()];
        if let Some(t) = &tflag {
            a.push(t);
        }
        let (rc, out, err) = drive(&a);
        assert_eq!(rc, 0, "{}: {}", legacy, err);
        assert!(out.is_empty() && err.is_empty(), "{}: not silent", legacy);
        assert_eq!(crate::run(&argv(&["pdlang", legacy, &pd, &theirs])), 0);
        assert_eq!(
            std::fs::read(&mine).unwrap(),
            std::fs::read(&theirs).unwrap(),
            "{}: object differs",
            legacy
        );
    }
    // Nothing else was left in the directory.
    assert!(d.files().iter().all(|f| !f.contains("pdlang-tmp")));
}

#[test]
fn llvm_ir_matches_render_emit_ctx_for_wasm_and_arm() {
    let d = Dir::new("ll");
    let pd = d.write("hello.pd", HELLO);
    for (target, legacy) in [
        ("wasm32", "render-emit-ctx-wasm"),
        ("thumbv7em-none-eabihf", "render-emit-ctx-arm"),
    ] {
        let mine = d.p(&format!("mine_{}.ll", legacy));
        let obj = d.p(&format!("x_{}.o", legacy));
        let theirs = d.p(&format!("theirs_{}.ll", legacy));
        let t = format!("--target={}", target);
        let (rc, _, err) = drive(&["-S", "-emit-llvm", &t, "-o", &mine, &pd]);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(
            crate::run(&argv(&["pdlang", legacy, &pd, &obj, &theirs])),
            0
        );
        assert_eq!(
            std::fs::read_to_string(&mine).unwrap(),
            std::fs::read_to_string(&theirs).unwrap(),
            "{}: IR differs",
            legacy
        );
    }
}

#[test]
fn assembly_and_bitcode_have_the_right_content() {
    let d = Dir::new("asm");
    let pd = d.write("hello.pd", HELLO);
    let s = d.p("h.s");
    let (rc, _, err) = drive(&["-S", &pd, "-o", &s]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let asm = std::fs::read_to_string(&s).unwrap();
    assert!(
        asm.contains("pdlang_process"),
        "no entry point in the assembly"
    );
    assert!(!asm.contains("\0"));

    let bc = d.p("h.bc");
    let (rc, _, err) = drive(&["-c", "-emit-llvm", &pd, "-o", &bc]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert_eq!(&std::fs::read(&bc).unwrap()[..4], b"BC\xC0\xDE");

    let ll = d.p("h.ll");
    let (rc, _, err) = drive(&["-S", "-emit-llvm", "--target=wasm32", &pd, "-o", &ll]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let text = std::fs::read_to_string(&ll).unwrap();
    assert!(text.contains("target triple = \"wasm32-unknown-unknown\""));
    assert!(text.contains("define void @pdlang_process"));

    let wasm = d.p("h.wasm.o");
    let (rc, _, _) = drive(&["--target=wasm32", &pd, "-o", &wasm]);
    assert_eq!(rc, 0);
    assert_eq!(&std::fs::read(&wasm).unwrap()[..4], b"\0asm");
    let arm = d.p("h.arm.o");
    let (rc, _, _) = drive(&["--target=thumbv7em-none-eabihf", &pd, "-o", &arm]);
    assert_eq!(rc, 0);
    let e = std::fs::read(&arm).unwrap();
    assert_eq!(&e[..4], b"\x7fELF");
    assert_eq!(u16::from_le_bytes([e[18], e[19]]), 40, "not an ARM object");
}

#[test]
fn standard_output_with_dash_o() {
    let d = Dir::new("stdout");
    let pd = d.write("hello.pd", HELLO);
    let (rc, out, err) = drive(&["-S", "-emit-llvm", "--target=wasm32", "-o", "-", &pd]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(out.contains("define void @pdlang_process"));
    let (rc, out, err) = drive(&["-S", "-o", "-", &pd]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(out.contains("pdlang_process"));
    assert_eq!(d.files(), vec!["hello.pd"]);
    let (rc, out, err) = drive(&["-o", "-", &pd]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert!(err.starts_with("pdlang: error: cannot write an object or bitcode file"));
}

#[test]
fn default_output_is_named_after_the_input_in_the_current_directory() {
    let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dir::new("cwd");
    let pd = d.write("hello.pd", HELLO);
    let old = std::env::current_dir().unwrap();
    std::env::set_current_dir(&d.0).unwrap();
    let mut codes = Vec::new();
    for a in [
        vec![pd.as_str()],
        vec!["-c", pd.as_str()],
        vec!["-S", pd.as_str()],
        vec!["-S", "-emit-llvm", pd.as_str()],
        vec!["-c", "-emit-llvm", pd.as_str()],
    ] {
        codes.push(drive(&a).0);
    }
    let files = d.files();
    std::env::set_current_dir(&old).unwrap();
    assert_eq!(codes, vec![0; 5]);
    assert_eq!(
        files,
        vec!["hello.bc", "hello.ll", "hello.o", "hello.pd", "hello.s"]
    );
}

/// Every -O level and -g is accepted silently. Without -O the driver optimises at -O2 (cycle 113,
/// docs/CLI.md); -g changes nothing.
#[test]
fn flags_are_accepted_silently() {
    let d = Dir::new("flags");
    let pd = d.write("hello.pd", HELLO);
    let base = d.p("base.o");
    assert_eq!(drive(&[&pd, "-o", &base]).0, 0);
    let want = std::fs::read(&base).unwrap();
    let sets: [(&[&str], bool); 6] = [
        (&["-O0"], false),
        (&["-O1"], false),
        (&["-O2"], true),
        (&["-O3"], false),
        (&["-g"], true),
        (&["-O2", "-g"], true),
    ];
    for (i, (extra, same)) in sets.iter().enumerate() {
        let o = d.p(&format!("f{}.o", i));
        let mut a = vec![pd.as_str(), "-o", o.as_str()];
        a.extend(extra.iter().copied());
        let (rc, out, err) = drive(&a);
        assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""), "{:?}", extra);
        if *same {
            assert_eq!(
                std::fs::read(&o).unwrap(),
                want,
                "{:?} changed the object",
                extra
            );
        }
    }
}

/// -O0 runs no mid-end: the printed IR still has the lowering's allocas; -O2's has none.
#[test]
fn o0_ir_keeps_allocas_and_o2_ir_has_none() {
    let d = Dir::new("olevels");
    let pd = d.write("hello.pd", HELLO);
    let (rc0, ir0, _) = drive(&["-S", "-emit-llvm", "-O0", "-o", "-", &pd]);
    let (rc2, ir2, _) = drive(&["-S", "-emit-llvm", "-O2", "-o", "-", &pd]);
    assert_eq!((rc0, rc2), (0, 0));
    assert!(ir0.contains(" = alloca "), "-O0 IR has allocas");
    assert!(!ir2.contains(" = alloca "), "-O2 IR has no allocas");
}

#[test]
fn verbose_prints_the_version_and_target_on_stderr() {
    let d = Dir::new("verbose");
    let pd = d.write("hello.pd", HELLO);
    let o = d.p("v.o");
    let (rc, out, err) = drive(&["-v", "--target=wasm32", &pd, "-o", &o]);
    assert_eq!(rc, 0);
    assert!(out.is_empty());
    assert_eq!(
        err,
        format!(
            "pdlang version {}\nTarget: wasm32-unknown-unknown\n",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn command_line_errors_name_the_problem_and_write_nothing() {
    let d = Dir::new("cmdline");
    let pd = d.write("hello.pd", HELLO);
    let other = d.write("other.pd", HELLO);
    let before = d.files();
    let p = pd.as_str();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec![], "pdlang: error: no input file\n"),
        (vec!["-c"], "pdlang: error: no input file\n"),
        (
            vec!["--sample-rate", "48000", p],
            "pdlang: error: unknown argument: '--sample-rate'\npdlang: note: did you mean '--max-sample-rate'?\n",
        ),
        (
            vec!["--block-size", "64", p],
            "pdlang: error: unknown argument: '--block-size'\n",
        ),
        (
            vec![p, "-o"],
            "pdlang: error: argument to '-o' is missing (expected 1 value)\n",
        ),
        (
            vec!["--target=mips", p],
            "pdlang: error: unknown target triple 'mips'\n",
        ),
    ];
    for (a, want) in &cases {
        let (rc, out, err) = drive(a);
        assert_eq!(rc, 1, "{:?}", a);
        assert!(out.is_empty(), "{:?}", a);
        assert!(err.starts_with(want), "{:?}: {}", a, err);
    }
    let (rc, _, err) = drive(&[&pd, &other]);
    assert_eq!(rc, 1);
    assert!(err.starts_with("pdlang: error: more than one input file: "));
    let (rc, _, err) = drive(&["render-emit-nope", &pd, "x.o"]);
    assert_eq!(rc, 1);
    assert!(err.contains("more than one input file"));
    let (rc, _, err) = drive(&["/nonexistent/dir/missing.pd"]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        "pdlang: error: no such file or directory: '/nonexistent/dir/missing.pd'\n"
    );
    assert_eq!(d.files(), before, "a command-line error wrote a file");
}

#[test]
fn a_long_command_line_error_continues_in_note_lines() {
    // Judge 97: "more than one input file" with several long names was a single 287-character line.
    let names: Vec<String> = (0..6)
        .map(|i| format!("{}{}.pd", "patch_with_a_long_name_".repeat(2), i))
        .collect();
    let args: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let (rc, out, err) = drive(&args);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let lines: Vec<&str> = err.lines().collect();
    assert!(
        lines.iter().all(|l| l.len() <= diag::MAX_LINE),
        "a line is longer than {}: {:?}",
        diag::MAX_LINE,
        lines
    );
    assert!(lines.len() >= 3, "{:?}", lines);
    assert!(
        lines[0].starts_with("pdlang: error: more than one input file: '"),
        "{}",
        lines[0]
    );
    // The continuation is `note:` lines, and nothing of the message is lost.
    assert!(lines[1].starts_with("pdlang: note: "), "{}", lines[1]);
    for n in &names {
        assert!(err.contains(n.as_str()), "{} is missing from {}", n, err);
    }
    assert_eq!(
        lines.last().copied(),
        Some("pdlang: note: pdlang compiles one patch at a time")
    );
    // A message that fits stays one line.
    let (_, _, short) = drive(&["a.pd", "b.pd"]);
    assert_eq!(
        short,
        "pdlang: error: more than one input file: 'a.pd', 'b.pd'\npdlang: note: pdlang compiles one patch at a time\n"
    );
}

#[test]
fn a_long_missing_file_name_is_cut_into_note_lines() {
    let path = format!("/nonexistent/{}/missing.pd", "d".repeat(260));
    let (rc, out, err) = drive(&[&path]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert!(err.lines().all(|l| l.len() <= diag::MAX_LINE), "{}", err);
    assert!(err.starts_with("pdlang: error: no such file or directory: '/nonexistent/"));
    // Every character of the name is printed (a name with no space is cut at the limit).
    let rebuilt: String = err
        .lines()
        .map(|l| {
            l.strip_prefix("pdlang: error: ")
                .or_else(|| l.strip_prefix("pdlang: note: "))
                .unwrap()
        })
        .collect();
    assert!(rebuilt.contains(&path), "{}", rebuilt);
}

#[test]
fn an_output_in_a_missing_directory_and_two_outputs_with_one_name_are_refused_before_writing() {
    // Short relative names keep every message on one line (a long absolute path would be cut).
    let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dir::new("destinations");
    d.write("hello.pd", HELLO);
    let old = std::env::current_dir().unwrap();
    std::env::set_current_dir(&d.0).unwrap();
    let before = d.files();

    let (rc, out, err) = drive(&["hello.pd", "-o", "no_such_dir/hello.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert_eq!(
        err,
        "hello.pd: error: cannot write 'no_such_dir/hello.o': the directory 'no_such_dir' does not exist\n"
    );
    // The header and the dependency file are checked too.
    let (rc, _, err) = drive(&["hello.pd", "-o", "a.o", "-emit-header=nope/a.h"]);
    assert_eq!(rc, 1);
    assert!(
        err.contains("'nope/a.h': the directory 'nope' does not exist"),
        "{}",
        err
    );
    let (rc, _, err) = drive(&["hello.pd", "-o", "a.o", "-MD", "-MF", "nope/a.d"]);
    assert_eq!(rc, 1);
    assert!(
        err.contains("'nope/a.d': the directory 'nope' does not exist"),
        "{}",
        err
    );
    // Two outputs with one name: the second would silently replace the first.
    let (rc, out, err) = drive(&["hello.pd", "-o", "same.o", "-emit-header=same.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert_eq!(
        err,
        "hello.pd: error: the output and the header would both be written to 'same.o'\n"
    );
    let (rc, _, err) = drive(&["hello.pd", "-o", "same.o", "-MD", "-MF", "same.o"]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        "hello.pd: error: the output and the dependency file would both be written to 'same.o'\n"
    );
    let after = d.files();
    std::env::set_current_dir(old).unwrap();
    assert_eq!(after, before, "a refused compile wrote a file");
}

/// A table a metro writes at run time, with 1024 points (its own blocks: the run-time points and the
/// table's init image), read by `tabread~`.
const RT_TABLE_1024: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 table t 1024;\n\
#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 % 1024;\n\
#X obj 0 0 tabwrite t;\n#X obj 0 0 sig~ 5;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 8 0 9 1;\n";

#[test]
fn emit_header_defines_the_block_table_for_a_ctx_module_only() {
    // A ctx module with a 1024-point run-time table: the hot block and the table's block.
    let d = Dir::new("header_blocks");
    let pd = d.write("blocks.pd", RT_TABLE_1024);
    let o = d.p("blocks.o");
    let (rc, _, err) = drive(&["-emit-header", &pd, "-o", &o]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("blocks.h")).unwrap();
    assert!(h.contains("#define PDLANG_BLOCKS_ABI 1\n"), "{}", h);
    assert!(h.contains("#define PDLANG_NUM_BLOCKS 3\n"), "{}", h);
    let size = |i: usize| -> u64 {
        let key = format!("#define PDLANG_BLOCK_{}_SIZE ", i);
        let at = h.find(&key).unwrap_or_else(|| panic!("no {}", key));
        h[at + key.len()..]
            .lines()
            .next()
            .unwrap()
            .parse()
            .expect("a byte count")
    };
    assert_eq!(size(0) % 16, 0);
    assert!(size(0) > 0);
    assert_eq!(size(1), 4096, "the table's 1024 float points");
    assert_eq!(size(2), 4096, "the table's init copy");
    assert!(!h.contains("PDLANG_BLOCK_3_SIZE"));
    // The defines come before the declarations that use the block table.
    assert!(h.find("PDLANG_NUM_BLOCKS").unwrap() < h.find("pdlang_block_info(").unwrap());

    // The render ABI has no block table, so none of the defines.
    let ctx = inkwell::context::Context::create();
    let m = ctx.create_module("render");
    let h = header::generate(&m, "x86_64-unknown-linux-gnu", "r.pd", "r", "").unwrap();
    for absent in [
        "PDLANG_BLOCKS_ABI",
        "PDLANG_NUM_BLOCKS",
        "PDLANG_BLOCK_0_SIZE",
    ] {
        assert!(!h.contains(absent), "{} in a render-ABI header", absent);
    }
}

/// A patch with `[print]` so the object imports the host hook `pdlang_host_print`.
const PRINTS_PATCH: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 60 1;\n\
#X obj 30 90 print hello;\n#X obj 30 120 osc~ 440;\n#X obj 30 150 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";

/// `--symbol-prefix=foo_`: the emitted header declares the prefixed entry points (`foo_pdlang_init`,
/// ...) and keeps the host hook `pdlang_host_print` unprefixed, consistent with the object.
#[test]
fn symbol_prefix_header_declares_prefixed_exports_and_unprefixed_hooks() {
    let d = Dir::new("symprefix_header");
    let pd = d.write("p.pd", PRINTS_PATCH);
    let (rc, _, err) = drive(&[
        "--symbol-prefix=foo_",
        "-emit-header",
        &pd,
        "-o",
        &d.p("p.o"),
    ]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    // The C declarations (not the /* comments */, which mention base names in prose).
    let decls: Vec<&str> = h
        .lines()
        .filter(|l| l.ends_with(");") && !l.trim_start().starts_with("/*"))
        .collect();
    for base in [
        "pdlang_ctx_size",
        "pdlang_init",
        "pdlang_init_blocks",
        "pdlang_process",
        "pdlang_block_info",
    ] {
        assert!(
            decls.iter().any(|l| l.contains(&format!("foo_{}(", base))),
            "no declaration of foo_{}\n{}",
            base,
            h
        );
        // No declaration uses the base name as the function name (only inside `foo_<base>`).
        assert!(
            decls
                .iter()
                .all(|l| !l.contains(&format!(" {}(", base)) && !l.contains(&format!("*{}(", base))),
            "a declaration still uses the base {}\n{}",
            base,
            h
        );
    }
    // The host hook is declared, unprefixed.
    assert!(
        decls.iter().any(|l| l.contains("pdlang_host_print(")),
        "{}",
        h
    );
    assert!(!h.contains("foo_pdlang_host_print"), "{}", h);
}

/// The default (no `--symbol-prefix`): the header declares the base names, bit-identical to today.
#[test]
fn no_symbol_prefix_header_uses_base_names() {
    let d = Dir::new("symprefix_default");
    let pd = d.write("p.pd", PRINTS_PATCH);
    let (rc, _, err) = drive(&["-emit-header", &pd, "-o", &d.p("p.o")]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    assert!(h.contains("pdlang_init("), "{}", h);
    assert!(h.contains("pdlang_process("), "{}", h);
    assert!(h.contains("pdlang_host_print("), "{}", h);
    assert!(!h.contains("foo_pdlang"), "a prefix leaked in\n{}", h);
}

/// An invalid `--symbol-prefix` value is a usage error (exit 1), naming the flag; nothing is written.
#[test]
fn invalid_symbol_prefix_is_a_usage_error() {
    let d = Dir::new("symprefix_bad");
    let pd = d.write("p.pd", PRINTS_PATCH);
    for bad in ["1foo", "a-b", "a b", "a.b"] {
        let (rc, out, err) = drive(&[&format!("--symbol-prefix={}", bad), &pd, "-o", &d.p("p.o")]);
        assert_eq!(rc, 1, "value '{}' should be rejected", bad);
        assert!(out.is_empty());
        assert!(
            err.contains(&format!(
                "invalid value '{}' in '--symbol-prefix={}'",
                bad, bad
            )),
            "value '{}': {}",
            bad,
            err
        );
    }
}

/// The source of a patch with one object and a dac~.
fn patch_with(obj: &str) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 {};\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n",
        obj
    )
}

#[test]
fn an_unknown_class_is_refused_with_file_line_col_before_lowering() {
    let d = Dir::new("unknown");
    d.write("c02_typo.pd", &patch_with("oscc~ 440"));
    let pd = "c02_typo.pd";
    let (rc, out, err) = drive_in(&d, &[pd, "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        format!("{}:2:14: error: unknown object class 'oscc~'", pd)
    );
    assert_eq!(lines[1], "#X obj 30 30 oscc~ 440;");
    assert_eq!(lines[2], format!("{}^", " ".repeat(13)));
    assert_eq!(lines[3], format!("{}:2:14: note: did you mean 'osc~'?", pd));
    assert_eq!(
        lines[4],
        format!("{}:2:14: note: object 0 at canvas position (30, 30)", pd)
    );
    assert_eq!(lines.len(), 5);
    assert_eq!(d.files(), vec!["c02_typo.pd"], "a refusal left a file");
}

#[test]
fn every_unknown_class_is_reported_and_known_ones_are_not() {
    let d = Dir::new("unknown2");
    // Each unknown box has a connection (an unconnected one is dropped with a warning instead).
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 oscc~ 440;\n#X obj 30 60 frobnicate;\n#X obj 30 80 tabread4~ t;\n#X obj 30 100 expr~ $v1;\n#X obj 30 120 snapshot~;\n#X obj 30 140 dac~;\n#X connect 0 0 5 0;\n#X connect 1 0 5 1;\n";
    let pd = d.write("p.pd", src);
    let (rc, _, err) = drive(&[&pd, "-o", &d.p("p.o")]);
    assert_eq!(rc, 1);
    assert!(err.contains("p.pd:2:14: error: unknown object class 'oscc~'"));
    assert!(err.contains("p.pd:3:14: error: unknown object class 'frobnicate'"));
    // vanilla / hvcc classes pdlang may not lower are not "unknown".
    for known in ["tabread4~", "expr~", "snapshot~", "dac~"] {
        assert!(
            !err.contains(&format!("unknown object class '{}'", known)),
            "{} is a known class",
            known
        );
    }
}

#[test]
fn a_known_class_that_is_not_lowered_says_unsupported() {
    let d = Dir::new("unsupported");
    // `bonk~` is a class pdlang knows and does not lower, in every mode. (Not `loop~`: the descriptor-path tests load
    // a `loop~` descriptor, and the loaded classes are the process's.)
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 bonk~;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("c03_expr.pd", src);
    let pd = "c03_expr.pd";
    let (rc, out, err) = drive_in(&d, &[pd, "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "{}:3:14: error: unsupported object class 'bonk~': pdlang does not lower it yet",
            pd
        )
    );
    assert!(err.contains("object 1 at canvas position (30, 70)"));
    for bad in [
        "unknown",
        "invalid",
        "GRAPH LOWERING",
        "FAILED",
        "expected osc~",
    ] {
        assert!(!err.contains(bad), "{} in {}", bad, err);
    }
    assert_eq!(d.files(), vec!["c03_expr.pd"]);
}

/// `lrshift~` and `bob~` are C externals the pd modes lower as signal units (`lower/unit/ext.rs`); hvcc mode has no
/// external classes and keeps the refusal text it always had.
#[test]
fn the_lowered_externals_compile_in_the_pd_modes_and_are_refused_in_hvcc_mode_as_before() {
    for class in ["lrshift~", "bob~"] {
        let d = Dir::new("ext_unsupported");
        let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n", class);
        d.write("l.pd", &src);
        for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
            let mut args = vec!["l.pd", "-o", "x.o"];
            if let Some(m) = mode {
                args.push(m);
            }
            let (rc, _, err) = drive_in(&d, &args);
            assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", class, mode);
        }
        let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
        assert_eq!(rc, 1);
        assert!(out.is_empty());
        assert_eq!(
            err.lines().next().unwrap(),
            format!(
                "l.pd:3:14: error: unsupported object class '{}': pdlang does not lower it yet",
                class
            )
        );
        assert!(err.contains("object 1 at canvas position (30, 70)"));
        assert!(!d.files().contains(&"y.o".to_string()));
    }
}

/// The five cyclone classes of the signal batch are not Pd's: the pd modes lower each as a signal unit, and hvcc mode
/// has no such class, so it refuses it as an unknown one (the text it had before the pd modes lowered them).
#[test]
fn the_cyclone_signal_batch_compiles_in_the_pd_modes_and_is_unknown_in_hvcc_mode() {
    for class in ["atodb~", "dbtoa~", "delta~", "phasewrap~", "trunc~"] {
        let d = Dir::new("ext_cyclone");
        let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n", class);
        d.write("l.pd", &src);
        for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
            let mut args = vec!["l.pd", "-o", "x.o"];
            if let Some(m) = mode {
                args.push(m);
            }
            let (rc, _, err) = drive_in(&d, &args);
            assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", class, mode);
        }
        let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
        assert_eq!(rc, 1, "{}", class);
        assert!(out.is_empty());
        assert_eq!(
            err.lines().next().unwrap(),
            format!("l.pd:3:14: error: unknown object class '{}'", class)
        );
        assert!(err.contains("object 1 at canvas position (30, 70)"));
        assert!(!err.contains("does not lower"), "{}", err);
        assert!(!d.files().contains(&"y.o".to_string()));
    }
    // the full text, as the base build printed it
    let d = Dir::new("ext_cyclone_text");
    d.write("l.pd", "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 trunc~;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n");
    let (_, _, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
    assert_eq!(
        err,
        "l.pd:3:14: error: unknown object class 'trunc~'\n#X obj 30 70 trunc~;\n             ^\nl.pd:3:14: note: object 1 at canvas position (30, 70)\n"
    );
}

/// The cyclone classes whose constructor gives a signal inlet a scalar from a creation argument (`maximum~ 5`): the pd
/// modes lower each box, with its arguments or with none, and hvcc mode has no such class, so it refuses it as an
/// unknown one, as before.
#[test]
fn the_inlet_scalar_classes_compile_in_the_pd_modes_and_are_unknown_in_hvcc_mode() {
    for (class, boxes) in [
        ("maximum~", ["maximum~", "maximum~ 5"]),
        ("minimum~", ["minimum~", "minimum~ -0.5"]),
        ("rdiv~", ["rdiv~", "rdiv~ 2"]),
        ("rminus~", ["rminus~", "rminus~ 1.5"]),
        ("modulo~", ["modulo~", "modulo~ 3"]),
        ("Pow~", ["Pow~", "Pow~ 2"]),
        ("downsamp~", ["downsamp~", "downsamp~ 4"]),
        ("Clip~", ["Clip~", "Clip~ -1 1"]),
        ("thresh~", ["thresh~", "thresh~ 0.25 0.75"]),
        ("degrade~", ["degrade~", "degrade~ 0.5 8"]),
    ] {
        for text in boxes {
            let d = Dir::new("ext_scalar");
            let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n", text);
            d.write("l.pd", &src);
            for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
                let mut args = vec!["l.pd", "-o", "x.o"];
                if let Some(m) = mode {
                    args.push(m);
                }
                let (rc, _, err) = drive_in(&d, &args);
                assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", text, mode);
            }
            let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
            assert_eq!(rc, 1, "{}", text);
            assert!(out.is_empty());
            // the text the class had before the pd modes lowered it (a spelling suggestion may sit between the lines)
            assert!(
                err.starts_with(&format!(
                    "l.pd:3:14: error: unknown object class '{}'\n#X obj 30 70 {};\n             ^\n",
                    class, text
                )),
                "{}",
                err
            );
            assert!(err.contains("note: object 1 at canvas position (30, 70)"));
            assert!(!err.contains("does not lower"), "{}", err);
            assert!(!d.files().contains(&"y.o".to_string()));
        }
    }
}

/// `zerox~`, the first class with two signal outlets: the pd modes lower it (each outlet into one `dac~` inlet), with
/// its volume argument or without, and hvcc mode has no such class, so it refuses it as an unknown one.
#[test]
fn zerox_compiles_in_the_pd_modes_and_is_unknown_in_hvcc_mode() {
    for text in ["zerox~", "zerox~ 0.5", "zerox~ -2", "zerox~ 0"] {
        let d = Dir::new("ext_zerox");
        let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n", text);
        d.write("l.pd", &src);
        for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
            let mut args = vec!["l.pd", "-o", "x.o"];
            if let Some(m) = mode {
                args.push(m);
            }
            let (rc, _, err) = drive_in(&d, &args);
            assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", text, mode);
        }
        let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
        assert_eq!(rc, 1, "{}", text);
        assert!(out.is_empty());
        assert!(
            err.starts_with(&format!(
                "l.pd:3:14: error: unknown object class 'zerox~'\n#X obj 30 70 {};\n             ^\n",
                text
            )),
            "{}",
            err
        );
        assert!(err.contains("note: object 1 at canvas position (30, 70)"));
        assert!(!err.contains("does not lower"), "{}", err);
        assert!(!d.files().contains(&"y.o".to_string()));
        if text == "zerox~" {
            // the full text, as the base build printed it
            assert_eq!(
                err,
                "l.pd:3:14: error: unknown object class 'zerox~'\n#X obj 30 70 zerox~;\n             ^\nl.pd:3:14: note: did you mean 'czero~'?\nl.pd:3:14: note: object 1 at canvas position (30, 70)\n"
            );
        }
    }
}

/// The eight cyclone audio classes whose creation arguments set the inlets after the main one (`onepole~ 100`): the pd
/// modes lower each box, with its arguments or with none (`cross~` with each outlet into one `dac~` inlet), and hvcc
/// mode has no such class, so it refuses it as an unknown one, as before.
#[test]
fn the_cyclone_audio_batch_compiles_in_the_pd_modes_and_is_unknown_in_hvcc_mode() {
    for (class, boxes) in [
        ("onepole~", ["onepole~", "onepole~ 100"]),
        ("lores~", ["lores~", "lores~ 1000 0.5"]),
        ("reson~", ["reson~", "reson~ 1 500 4"]),
        ("phaseshift~", ["phaseshift~", "phaseshift~ 200 0.5"]),
        ("deltaclip~", ["deltaclip~", "deltaclip~ -0.1 0.1"]),
        ("round~", ["round~", "round~ 0.25"]),
        ("cross~", ["cross~", "cross~ 1000"]),
        ("triangle~", ["triangle~", "triangle~ 0.25"]),
    ] {
        for text in boxes {
            let d = Dir::new("ext_audio_batch");
            let second = if class == "cross~" { 1 } else { 0 };
            let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 {} 2 1;\n", text, second);
            d.write("l.pd", &src);
            for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
                let mut args = vec!["l.pd", "-o", "x.o"];
                if let Some(m) = mode {
                    args.push(m);
                }
                let (rc, _, err) = drive_in(&d, &args);
                assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", text, mode);
            }
            let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
            assert_eq!(rc, 1, "{}", text);
            assert!(out.is_empty());
            // the text the class had before the pd modes lowered it (a spelling suggestion may sit between the lines)
            assert!(
                err.starts_with(&format!(
                    "l.pd:3:14: error: unknown object class '{}'\n#X obj 30 70 {};\n             ^\n",
                    class, text
                )),
                "{}",
                err
            );
            assert!(err.contains("note: object 1 at canvas position (30, 70)"));
            assert!(!err.contains("does not lower"), "{}", err);
            assert!(!d.files().contains(&"y.o".to_string()));
        }
    }
}

/// `svf~` (three signal inlets, four signal outlets), `scale~` (six inlets) and `trapezoid~` (three inlets): the pd modes
/// lower each box, with its arguments or with none, every outlet read (`svf~`'s last two through a `+~`), and hvcc mode has no such class, so
/// it refuses it as an unknown one.
#[test]
fn ext_svf_scale_trapezoid_compile_in_the_pd_modes_and_are_unknown_in_hvcc_mode() {
    for (class, boxes, outlets) in [
        ("svf~", ["svf~", "svf~ 100 0.5"], 4),
        ("scale~", ["scale~", "scale~ 0 127 0 1 2"], 1),
        ("trapezoid~", ["trapezoid~", "trapezoid~ 0.2 0.8"], 1),
    ] {
        for text in boxes {
            let d = Dir::new("ext_svf_scale_trapezoid");
            let mut src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n", text);
            // the outlets past the second go through a `+~` into the first `dac~` inlet
            if outlets > 2 {
                src.push_str("#X obj 130 90 +~;\n");
            }
            src.push_str("#X connect 0 0 1 0;\n");
            if outlets > 2 {
                src.push_str("#X connect 3 0 2 0;\n");
            }
            for o in 0..outlets {
                if o < 2 {
                    src.push_str(&format!("#X connect 1 {} 2 {};\n", o, o));
                } else {
                    src.push_str(&format!("#X connect 1 {} 3 {};\n", o, o - 2));
                }
            }
            d.write("l.pd", &src);
            for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
                let mut args = vec!["l.pd", "-o", "x.o"];
                if let Some(m) = mode {
                    args.push(m);
                }
                let (rc, _, err) = drive_in(&d, &args);
                assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", text, mode);
            }
            let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
            assert_eq!(rc, 1, "{}", text);
            assert!(out.is_empty());
            // the text the class had before the pd modes lowered it (a spelling suggestion may sit between the lines)
            assert!(
                err.starts_with(&format!(
                    "l.pd:3:14: error: unknown object class '{}'\n#X obj 30 70 {};\n             ^\n",
                    class, text
                )),
                "{}",
                err
            );
            assert!(err.contains("note: object 1 at canvas position (30, 70)"));
            assert!(!err.contains("does not lower"), "{}", err);
            assert!(!d.files().contains(&"y.o".to_string()));
        }
    }
}

/// `change~`, `overdrive~`, `mstosamps~` and `sampstoms~` (a float method on the main inlet; the converters also have a
/// control outlet): the pd modes lower each box for its signal path, with its argument or with none, and hvcc mode has
/// no such class, so it refuses it as an unknown one.
#[test]
fn ext_float_method_audio_classes_compile_in_the_pd_modes_and_are_unknown_in_hvcc_mode() {
    for (class, boxes) in [
        ("change~", ["change~", "change~"]),
        ("overdrive~", ["overdrive~", "overdrive~ 3"]),
        ("mstosamps~", ["mstosamps~", "mstosamps~"]),
        ("sampstoms~", ["sampstoms~", "sampstoms~"]),
    ] {
        for text in boxes {
            let d = Dir::new("ext_float_method_audio");
            let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n", text);
            d.write("l.pd", &src);
            for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
                let mut args = vec!["l.pd", "-o", "x.o"];
                if let Some(m) = mode {
                    args.push(m);
                }
                let (rc, _, err) = drive_in(&d, &args);
                assert_eq!((rc, err.as_str()), (0, ""), "{} mode {:?}", text, mode);
            }
            let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
            assert_eq!(rc, 1, "{}", text);
            assert!(out.is_empty());
            assert!(
                err.starts_with(&format!(
                    "l.pd:3:14: error: unknown object class '{}'\n#X obj 30 70 {};\n             ^\n",
                    class, text
                )),
                "{}",
                err
            );
            assert!(!err.contains("does not lower"), "{}", err);
            assert!(!d.files().contains(&"y.o".to_string()));
        }
    }
}

/// A float into the main inlet of one of those classes would call its float method, which is not lowered: the driver
/// refuses the connection in the pd modes naming the class, as it does for an edge out of a converter's control outlet.
#[test]
fn a_message_into_the_main_inlet_of_a_float_method_class_is_refused_with_the_class_named() {
    for class in ["change~", "overdrive~", "mstosamps~", "sampstoms~"] {
        let d = Dir::new("ext_float_method_msg");
        let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X msg 30 50 0.5;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 0 0 3 1;\n", class);
        d.write("m.pd", &src);
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, out, err) = drive_in(&d, &["m.pd", "-o", "x.o", mode]);
            assert_eq!(rc, 1, "{} {}", class, mode);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!("into `{}` (node 2) inlet 0", class)),
                "{}",
                err
            );
            assert!(err.contains("float method"), "{}", err);
            assert!(err.contains("lowered yet"), "{}", err);
            assert!(!d.files().contains(&"x.o".to_string()));
        }
    }
}

/// A message into an inlet of a lowered external that is not a float is a method call, refused naming the class and
/// pointing at the message box's connection.
#[test]
fn a_method_message_into_a_lowered_external_is_refused_with_the_class_named() {
    let d = Dir::new("ext_method");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 noise~;\n#X msg 30 50 saturation 3;\n#X obj 30 70 bob~;\n#X obj 30 110 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    d.write("m.pd", src);
    let (rc, out, err) = drive_in(&d, &["m.pd", "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    // the driver wraps a long message onto a note line
    assert!(err.contains("into `bob~` (node 2) inlet 0"), "{}", err);
    assert!(err.contains("methods of C externals are not"), "{}", err);
    assert!(err.contains("lowered yet"), "{}", err);
    assert!(!d.files().contains(&"x.o".to_string()));
}

/// Cycle 137 (w2-sigexpr): `expr~` in hvcc mode. Cycle 141 (w1-pdsigexpr, D4 step 4b): the default (pdlang) mode and
/// libpd mode lower it too (vanilla Pd's x_vexp semantics), and refuse a `$f` control inlet of it by name.
#[test]
fn expr_tilde_lowers_in_the_pd_modes_and_refuses_a_control_inlet_by_name() {
    let d = Dir::new("sigexpr137");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 expr~ \\$v1*2;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("e.pd", src);
    let ctl = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 expr~ \\$v1*\\$f2;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("f.pd", ctl);
    for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
        let mut args = vec!["e.pd", "-o", "x.o"];
        if let Some(m) = mode {
            args.push(m);
        }
        let (rc, _, err) = drive_in(&d, &args);
        assert_eq!(rc, 0, "{:?}: {}", mode, err);
        args[0] = "f.pd";
        let (rc, _, err) = drive_in(&d, &args);
        assert_eq!(rc, 1, "{:?}", mode);
        assert!(
            err.contains("a `$f` / `$i` (control) inlet of an `expr~` is not built in libpd / pdlang mode yet"),
            "{:?}: {}",
            mode,
            err
        );
        assert!(!err.contains("unsupported object class"), "{}", err);
    }
    let (rc, _, err) = drive_in(&d, &["e.pd", "-o", "x.o", "-fcompat=hvcc"]);
    assert_eq!(rc, 0, "{}", err);
}

#[test]
fn a_signal_outlet_into_print_is_refused_and_a_message_into_a_signal_inlet_is_not() {
    let d = Dir::new("sigctl");
    let bad = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 print c06;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 2 1;\n";
    d.write("c06_sig2ctl.pd", bad);
    let (rc, out, err) = drive_in(&d, &["c06_sig2ctl.pd", "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        "c06_sig2ctl.pd:5:1: error: signal outlet 0 of [osc~] (object 0) is connected to a control inlet of [print c06] (object 1)"
    );
    assert_eq!(lines[1], "#X connect 0 0 1 0;");
    assert!(err.contains(
        "note: [print c06] takes messages, not signals: object 1 at canvas position (30, 70)"
    ));
    assert!(err.contains("convert the signal with [snapshot~]"));
    assert_eq!(err.matches("rror").count(), 1, "one headline: {}", err);
    assert_eq!(d.files(), vec!["c06_sig2ctl.pd"]);

    let ok = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X msg 120 30 0.5;\n#X obj 30 70 *~;\n#X obj 30 110 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
    let pd = d.write("c06_ctl2sig.pd", ok);
    let (rc, out, err) = drive(&[&pd, "-o", &d.p("y.o")]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
}

#[test]
fn a_bad_connection_points_at_its_connect_record() {
    // Cycle 166 (B57): in hvcc mode a refusal the lowering gave before is unchanged (the pd modes drop this connect
    // with a warning: `a_bad_connection_is_dropped_with_a_warning...`); a bad connect nothing refused before (hvcc
    // fails on it: harness/testdata/badconn-cycle166) is refused, pointing at its connect record.
    let d = Dir::new("conn");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 5;\n";
    d.write("c05_badinlet.pd", src);
    let pd = "c05_badinlet.pd";
    let (rc, _, err) = drive_in(&d, &[pd, "-fcompat=hvcc", "-o", "x.o"]);
    assert_eq!(rc, 1);
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "{}:4:1: error: dac~ (object 1) has 2 inlet(s) but object 0 connects to inlet 5",
            pd
        )
    );
    assert_eq!(lines[1], "#X connect 0 0 1 5;");
    assert!(err.contains("object 1 is at canvas position (30, 70)"));
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n\
               #X connect 0 3 1 1;\n";
    d.write("c05_badoutlet.pd", src);
    let pd = "c05_badoutlet.pd";
    let (rc, _, err) = drive_in(&d, &[pd, "-fcompat=hvcc", "-o", "x.o"]);
    assert_eq!(rc, 1);
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "{}:5:1: error: `#X connect 0 3 1 1`: [osc~] (object 0) has no outlet 3 (it has 1): hvcc refuses the \
             patch",
            pd
        )
    );
    assert_eq!(lines[1], "#X connect 0 3 1 1;");
    assert!(d.files().iter().all(|f| f != "x.o"));
}

/// Cycle 166 (B57): in the pd modes (the default `pdlang` included) a `#X connect` to a missing box, outlet or
/// inlet is dropped, as vanilla Pd drops it, with one `pdlang: warning:` line each naming the file, the record
/// and what is missing; the object is the one of the patch without those connects.
#[test]
fn a_bad_connection_is_dropped_with_a_warning_in_the_pd_modes() {
    let d = Dir::new("connwarn");
    let good = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n";
    let bad = format!(
        "{}#X connect 0 0 6 0;\n#X connect 0 3 1 1;\n#X connect 0 0 1 5;\n",
        good
    );
    d.write("c06_good.pd", good);
    d.write("c06_bad.pd", &bad);
    for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
        let with = |pd: &str, o: &str| -> Vec<String> {
            let mut a = vec![pd.to_string(), "-o".to_string(), o.to_string()];
            a.extend(mode.map(str::to_string));
            a
        };
        let a: Vec<String> = with("c06_bad.pd", "bad.o");
        let (rc, out, err) = drive_in(&d, &a.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((rc, out.as_str()), (0, ""), "{:?}: {}", mode, err);
        assert_eq!(
            joined(&err),
            vec![
                "c06_bad.pd:5:1: warning: `#X connect 0 0 6 0`: destination object 6 does not exist (the \
                 patch has 2 object(s)); the connection is dropped, as vanilla Pd drops it (\"connection failed\") \
                 [-Wdropped-connection]",
                "c06_bad.pd:6:1: warning: `#X connect 0 3 1 1`: [osc~] (object 0) has no outlet 3 (it has \
                 1); the connection is dropped, as vanilla Pd drops it (\"connection failed\") [-Wdropped-connection]",
                "c06_bad.pd:7:1: warning: `#X connect 0 0 1 5`: [dac~] (object 1) has no inlet 5 (it has \
                 2); the connection is dropped, as vanilla Pd drops it (\"connection failed\") [-Wdropped-connection]",
            ],
            "{:?}",
            mode
        );
        // Each is at its record, echoed with a caret; no line is over the limit.
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(&lines[1..3], &["#X connect 0 0 6 0;", "^"], "{}", err);
        assert!(lines.iter().all(|l| l.len() <= diag::MAX_LINE), "{}", err);
        let g = with("c06_good.pd", "good.o");
        let (rc, _, err) = drive_in(&d, &g.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((rc, err.as_str()), (0, ""));
        let rd = |n: &str| std::fs::read(d.0.join(n)).unwrap();
        assert_eq!(rd("bad.o"), rd("good.o"), "{:?}: same object", mode);
    }
}

/// Cycle 167 (B57): in the pd modes a `#X connect` repeating an earlier one is dropped, as vanilla Pd drops it,
/// with one `pdlang: warning:` line naming the file, the record and the first record; the object is the one of
/// the patch with one connect. hvcc mode keeps both (hvcc does), silently.
#[test]
fn a_repeated_connection_is_dropped_with_a_warning_in_the_pd_modes() {
    let d = Dir::new("dupwarn");
    let one = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n";
    let two = format!("{}#X connect 0 0 1 0;\n", one);
    d.write("c07_one.pd", one);
    d.write("c07_two.pd", &two);
    let run = |pd: &str, o: &str, mode: Option<&str>| {
        let mut a = vec![pd, "-o", o];
        a.extend(mode);
        drive_in(&d, &a)
    };
    let rd = |n: &str| std::fs::read(d.0.join(n)).unwrap();
    for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
        let (rc, out, err) = run("c07_two.pd", "two.o", mode);
        assert_eq!((rc, out.as_str()), (0, ""), "{:?}: {}", mode, err);
        assert_eq!(
            joined(&err),
            vec![
                "c07_two.pd:5:1: warning: `#X connect 0 0 1 0` repeats the connection made at line 4 (\"io \
                 pair already connected\"); the repeat is dropped, as vanilla Pd drops it (\"connection failed\") \
                 [-Wrepeated-connection]"
            ],
            "{:?}",
            mode
        );
        let (rc, _, err) = run("c07_one.pd", "one.o", mode);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(rd("two.o"), rd("one.o"), "{:?}: same object", mode);
    }
    let (rc, _, err) = run("c07_two.pd", "two.o", Some("-fcompat=hvcc"));
    assert_eq!((rc, err.as_str()), (0, ""), "hvcc mode: no warning");
    let (rc, _, _) = run("c07_one.pd", "one.o", Some("-fcompat=hvcc"));
    assert_eq!(rc, 0);
    assert_ne!(rd("two.o"), rd("one.o"), "hvcc mode keeps both connects");
}

#[test]
fn a_bad_argument_points_at_its_box() {
    let d = Dir::new("arg");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 lop~ abc;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("c04.pd", src);
    let pd = "c04.pd";
    let (rc, _, err) = drive_in(&d, &[pd, "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(
        err.starts_with(&format!(
            "{}:3:14: error: lop~ (object 1) cutoff arg is not a number\n",
            pd
        )),
        "{}",
        err
    );
    assert!(err.contains("[lop~ abc] at canvas position (30, 70)"));
    assert!(err.contains("'abc' is not a number; this argument must be a number"));
}

#[test]
fn a_truncated_record_is_located_and_explained() {
    let d = Dir::new("trunc");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1";
    d.write("c01_trunc.pd", src);
    let pd = "c01_trunc.pd";
    let (rc, out, err) = drive_in(&d, &[pd, "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "{}:5:1: error: record 5 is cut off: it is not terminated by ';' and `#X connect` needs 4 integer fields",
            pd
        )
    );
    assert_eq!(lines[1], "#X connect 0 0 1");
    assert!(err.contains("note: add the missing fields and the closing ';'"));
    assert!(!err.contains("PARSE FAILED"));
    assert_eq!(d.files(), vec!["c01_trunc.pd"]);
}

#[test]
fn no_diagnostic_line_is_longer_than_200_characters() {
    let d = Dir::new("long");
    let class = "q".repeat(450);
    // A short file name: the prefix of a patch path longer than ~160 characters is itself past
    // the limit, which no wrapping of the message can help.
    d.write("long.pd", &patch_with(&class));
    let (rc, _, err) = drive_in(&d, &["long.pd", "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(err.lines().count() >= 4);
    for l in err.lines() {
        assert!(l.len() <= 200, "{} chars: {}", l.len(), l);
    }
    assert!(err.contains("error: unknown object class 'qqq"));
}

#[test]
fn json_diagnostics_are_one_line_on_stderr() {
    let d = Dir::new("json");
    let pd = d.write("c02.pd", &patch_with("oscc~ 440"));
    let (rc, out, err) = drive(&["-fdiagnostics-format=json", &pd, "-o", &d.p("x.o")]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert_eq!(err.lines().count(), 1);
    assert!(err.starts_with("[{\"file\":"));
    assert!(
        err.contains("\"line\":2,\"column\":14,\"severity\":\"error\",\"code\":\"unknown-class\"")
    );
    assert!(err.contains("\"message\":\"unknown object class 'oscc~'\""));
    assert!(err.contains("did you mean 'osc~'?"));
}

#[test]
fn a_failed_compile_keeps_an_existing_output_and_leaves_no_temporary_file() {
    let d = Dir::new("keep");
    let bad = d.write("bad.pd", &patch_with("oscc~ 440"));
    let out = d.write("a.o", "previous contents");
    let (rc, _, _) = drive(&[&bad, "-o", &out]);
    assert_eq!(rc, 1);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "previous contents");
    assert_eq!(d.files(), vec!["a.o", "bad.pd"]);
    // An output that cannot be written is an error with nothing left behind.
    let good = d.write("good.pd", HELLO);
    let (rc, _, err) = drive(&[&good, "-o", &d.p("no/such/dir/x.o")]);
    assert_eq!(rc, 1);
    assert!(err.contains("error:"), "{}", err);
    assert_eq!(d.files(), vec!["a.o", "bad.pd", "good.pd"]);
}

#[test]
fn an_abstraction_in_a_subdirectory_is_not_an_unknown_class() {
    // hvcc's tests/pd/control/test-local-search.pd writes `[abs/load_another]`.
    let d = Dir::new("subdir");
    std::fs::create_dir_all(d.0.join("abs")).unwrap();
    d.write(
        "abs/voice.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 outlet~;\n#X connect 0 0 1 0;\n",
    );
    let pd = d.write(
        "main.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 abs/voice;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n",
    );
    let (rc, out, err) = drive(&[&pd, "-o", &d.p("m.o")]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    assert!(std::path::Path::new(&d.p("m.o")).exists());
    // The bare name of the same file is the class that `[voice]` would load from abs/ only with a
    // path; without the directory it stays unknown, as in Pd.
    let bare = d.write(
        "bare.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 voice;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n",
    );
    let (rc, _, err) = drive(&[&bare, "-o", &d.p("b.o")]);
    assert_eq!(rc, 1);
    assert!(err.contains("unknown object class 'voice'"), "{}", err);
}

#[test]
fn dependency_file_is_a_make_rule_for_the_output() {
    let d = Dir::new("dep");
    let pd = d.write("main.pd", HELLO);
    let o = d.p("m.o");
    let dep = d.p("x.d");
    let (rc, out, err) = drive(&["-MD", "-MF", &dep, &pd, "-o", &o]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    assert_eq!(
        std::fs::read_to_string(&dep).unwrap(),
        format!("{}: {}\n", o, pd)
    );
    // -MD alone writes <output>.d next to the output.
    let (rc, _, _) = drive(&["-MD", &pd, "-o", &o]);
    assert_eq!(rc, 0);
    assert!(std::path::Path::new(&d.p("m.d")).exists());
    // The abstractions the loader read follow the patch; spaces are escaped.
    assert_eq!(
        depfile_text("a b.o", "p.pd", &["p.pd".into(), "dir/v 1.pd".into()]),
        "a\\ b.o: p.pd dir/v\\ 1.pd\n"
    );
}

#[test]
fn emit_header_declares_exactly_what_the_object_defines() {
    let d = Dir::new("header");
    let pd = d.write("a02_voice.pd", HELLO);
    let o = d.p("native.o");
    let (rc, out, err) = drive(&["-emit-header", &pd, "-o", &o]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    let h = std::fs::read_to_string(d.p("native.h")).unwrap();
    assert!(h.contains("#ifndef PDLANG_A02_VOICE_H"));
    assert!(h.contains("int32_t pdlang_ctx_size(void);"));
    assert!(h.contains("void pdlang_init(void *ctx, double sr);"));
    assert!(h.contains("void pdlang_process(void *ctx, float *out, int32_t n);"));
    // The host-placed-block API is in every ctx module (DESIGN-memory.md B2, operator Q1a).
    assert!(h.contains("void pdlang_init_blocks(void *const *blocks, double sr);"));
    assert!(h.contains("int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);"));
    assert!(h.contains("pdlang_block_info_t"));
    for absent in [
        "pdlang_send_message",
        "pdlang_param_info",
        "pdlang_host_print",
        "pdlang_process_in",
        "pdlang_ctx_max_sr",
    ] {
        assert!(
            !h.contains(absent),
            "{} is not defined by this object",
            absent
        );
    }
    // A named header, next to an assembly output.
    let hh = d.p("api.h");
    let (rc, _, _) = drive(&[
        "-S",
        &format!("-emit-header={}", hh),
        &pd,
        "-o",
        &d.p("n.s"),
    ]);
    assert_eq!(rc, 0);
    assert_eq!(std::fs::read_to_string(&hh).unwrap(), h);
}

/// The lines of `h` from the target check's `#ifndef` to its last `#endif`, with balanced
/// conditionals.
fn target_check_lines(h: &str) -> Vec<&str> {
    let lines: Vec<&str> = h.lines().collect();
    let start = lines
        .iter()
        .position(|l| *l == "#ifndef PDLANG_NO_TARGET_CHECK")
        .expect("a target check");
    let mut depth = 0;
    for (i, l) in lines.iter().enumerate().skip(start) {
        if l.starts_with("#if") {
            depth += 1;
        } else if l.starts_with("#endif") {
            depth -= 1;
            if depth == 0 {
                return lines[start..=i].to_vec();
            }
        }
    }
    panic!("unbalanced target check:\n{}", h)
}

/// The header of an empty module for the target triple `triple`.
fn header_for(triple: &str) -> String {
    let ctx = inkwell::context::Context::create();
    let m = ctx.create_module("m");
    header::generate(&m, triple, "p.pd", "p", "").unwrap()
}

/// The header for a triple defines `PDLANG_TARGET_TRIPLE` and, for an architecture it knows,
/// checks it before the declarations: the object's condition, then one `#error` per other
/// architecture naming the object's triple and the compile's architecture, then "another
/// architecture"; a triple of an architecture the table does not know gets the macro only.
#[test]
fn header_target_check_of_each_triple() {
    let arm = "thumbv7em-unknown-none-eabihf";
    let h = header_for(arm);
    assert!(h.contains(&format!("#define PDLANG_TARGET_TRIPLE \"{}\"", arm)));
    assert!(h.find("PDLANG_NO_TARGET_CHECK") < h.find("#ifdef __cplusplus"));
    let check = target_check_lines(&h);
    assert_eq!(
        check[..4],
        [
            "#ifndef PDLANG_NO_TARGET_CHECK",
            "#if !(defined(__ARM_ARCH_7EM__) && defined(__ARM_PCS_VFP))",
            "#if defined(__x86_64__)",
            "#error \"pdlang: the object of this header was compiled for thumbv7em-unknown-none-eabihf, but this C compile is for x86_64\"",
        ]
    );
    let errors: Vec<&str> = check
        .iter()
        .filter_map(|l| l.strip_prefix("#error \"pdlang: the object of this header was compiled for thumbv7em-unknown-none-eabihf, but this C compile is for "))
        .collect();
    assert_eq!(
        errors,
        [
            "x86_64\"",
            "aarch64\"",
            "wasm32\"",
            "thumbv7em with the soft-float calling convention (no __ARM_PCS_VFP)\"",
            "32-bit ARM\"",
            "another architecture\"",
        ]
    );
    for (triple, cond) in [
        ("x86_64-unknown-linux-gnu", "defined(__x86_64__)"),
        ("aarch64-unknown-linux-gnu", "defined(__aarch64__)"),
        ("arm64-apple-macosx14.0.0", "defined(__aarch64__)"),
        ("wasm32-unknown-unknown", "defined(__wasm32__)"),
    ] {
        let h = header_for(triple);
        let check = target_check_lines(&h);
        assert_eq!(check[1], format!("#if !({})", cond), "{}", triple);
        assert_eq!(
            check.iter().filter(|l| l.contains(cond)).count(),
            1,
            "{}: its own architecture is not an #error case",
            triple
        );
        assert_eq!(check.iter().filter(|l| l.starts_with("#error")).count(), 6);
    }
    let h = header_for("riscv64-unknown-linux-gnu");
    assert!(h.contains("#define PDLANG_TARGET_TRIPLE \"riscv64-unknown-linux-gnu\""));
    assert!(!h.contains("PDLANG_NO_TARGET_CHECK"), "{}", h);
}

/// `-emit-header` writes the triple of the compile's target (the host's with no `--target`),
/// for an object and for assembly alike, with its check.
#[test]
fn emit_header_names_the_target_of_the_compile() {
    let d = Dir::new("header_target");
    let pd = d.write("ptarget.pd", HELLO);
    let host = TargetMachine::get_default_triple()
        .as_str()
        .to_string_lossy()
        .to_string();
    for (target, triple) in [
        (None, host.as_str()),
        (
            Some("--target=thumbv7em-none-eabihf"),
            "thumbv7em-unknown-none-eabihf",
        ),
        (Some("--target=wasm32"), "wasm32-unknown-unknown"),
    ] {
        for kind in ["-c", "-S"] {
            let hh = d.p("ptarget.h");
            let header = format!("-emit-header={}", hh);
            let out_file = d.p("ptarget.out");
            let mut args = vec![kind, header.as_str(), pd.as_str(), "-o", out_file.as_str()];
            args.extend(target);
            let (rc, out, err) = drive(&args);
            assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""), "{:?}", args);
            let h = std::fs::read_to_string(&hh).unwrap();
            assert!(
                h.contains(&format!("\n#define PDLANG_TARGET_TRIPLE \"{}\"\n", triple)),
                "{:?}:\n{}",
                args,
                h
            );
            // The whole target section of the triple, as the table writes it.
            let want = header_for(triple);
            let at = want.find("/* The target the object").unwrap();
            let section = &want[at..want.find("#ifdef __cplusplus").unwrap()];
            assert!(h.contains(section), "{:?}:\n{}", args, h);
        }
    }
}

/// Cycle 165 (B132): an `[osc~ <hz>] -> [outlet~]` abstraction at `<d>/<sub>/pinc_v.pd`; its path.
fn incpath_voice(d: &Dir, sub: &str, hz: u32) -> String {
    std::fs::create_dir_all(d.0.join(sub)).unwrap();
    d.write(
        &format!("{}/pinc_v.pd", sub),
        &format!(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ {};\n#X obj 30 80 outlet~;\n#X connect 0 0 1 0;\n",
            hz
        ),
    )
}

/// Cycle 165 (B132): `-I <dir>` and `-I<dir>` add abstraction folders; `-MD` lists the file found through
/// them; a missing dir is ignored; with two dirs holding the same name hvcc mode takes the last, the pd modes
/// the first (35ea9b65:harness/evidence/incpath-cycle165/RESULTS.md).
#[test]
fn include_dirs_find_abstractions_and_the_depfile_lists_them() {
    let d = Dir::new("incpath");
    std::fs::create_dir_all(d.0.join("r")).unwrap();
    let pd = d.write(
        "r/main.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 pinc_v;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n",
    );
    let v1 = incpath_voice(&d, "i1", 440);
    let v2 = incpath_voice(&d, "i2", 220);
    let (i1, i2, o, dep) = (d.p("i1"), d.p("i2"), d.p("m.o"), d.p("m.d"));
    // Without -I the class is unknown.
    let (rc, _, err) = drive(&[&pd, "-o", &o]);
    assert_eq!(rc, 1);
    assert!(err.contains("unknown object class 'pinc_v'"), "{}", err);
    // Separate and joined spellings, a missing dir first; each mode's pick in the depfile.
    let missing = d.p("nope");
    let joined = format!("-I{}", i2);
    for (mode, want) in [("hvcc", &v2), ("libpd", &v1), ("pdlang", &v1)] {
        let compat = format!("-fcompat={}", mode);
        let (rc, out, err) = drive(&[
            &compat, "-I", &missing, "-I", &i1, &joined, "-MD", &pd, "-o", &o,
        ]);
        assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""), "{}", mode);
        assert_eq!(
            std::fs::read_to_string(&dep).unwrap(),
            format!("{}: {} {}\n", o, pd, want),
            "{}",
            mode
        );
    }
    // -I with no value is a usage error.
    let (rc, _, err) = drive(&[&pd, "-o", &o, "-I"]);
    assert_eq!(rc, 1);
    assert!(
        err.contains("argument to '-I' is missing (expected 1 value)"),
        "{}",
        err
    );
}

/// Cycle 165 (B132): `-I` parses in both spellings, repeatable, in order; `--help` lists it.
#[test]
fn include_option_parses_and_is_in_help() {
    let v = argv(&["-I", "a", "-Ib", "x.pd", "-I", "c d"]);
    match opts::parse(&v, "x86_64-pc-linux-gnu").expect("parses") {
        opts::Parsed::Compile(o) => assert_eq!(o.include, vec!["a", "b", "c d"]),
        other => panic!("{:?}", other),
    }
    assert!(opts::HELP.contains("  -I <dir>  "), "{}", opts::HELP);
}

/// `max~`, `min~` and `clip~` on an `osc~` (maxnum / minnum calls in hvcc mode).
const MINMAX: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 max~ 0.2;\n\
                      #X obj 130 60 min~ 0.3;\n#X obj 230 60 clip~ -0.5 0.5;\n#X obj 30 100 dac~;\n\
                      #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n\
                      #X connect 1 0 4 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n";

/// `-ffast-math` / `-ffinite-math-only` with `-fcompat=hvcc`: `nnan` on every maxnum / minnum call of the
/// optimised IR and the same IR otherwise; `-fno-fast-math` after it gives the default IR.
#[test]
fn fast_math_marks_minmax_nnan_in_hvcc_mode() {
    let d = Dir::new("fastmath");
    let pd = d.write("p_fm.pd", MINMAX);
    let ir = |extra: &[&str]| {
        let mut a = vec!["-S", "-emit-llvm", "-fcompat=hvcc", "-o", "-", pd.as_str()];
        a.extend_from_slice(extra);
        let (rc, out, err) = drive(&a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", extra);
        out
    };
    let off = ir(&[]);
    let calls = |t: &str, pat: &str| t.lines().filter(|l| l.contains(pat)).count();
    assert_eq!(calls(&off, "nnan"), 0, "{}", off);
    let minmax =
        calls(&off, "call float @llvm.maxnum.f32(") + calls(&off, "call float @llvm.minnum.f32(");
    assert!(minmax >= 4, "max~, min~, clip~: {} calls\n{}", minmax, off);
    for flag in ["-ffast-math", "-ffinite-math-only"] {
        let on = ir(&[flag]);
        assert_eq!(
            calls(&on, "call nnan float @llvm.m"),
            minmax,
            "{}: {}",
            flag,
            on
        );
        assert_eq!(on.replace("call nnan float", "call float"), off, "{}", flag);
    }
    assert_eq!(ir(&["-ffast-math", "-fno-fast-math"]), off);
    assert_eq!(ir(&["-ffinite-math-only", "-fno-finite-math-only"]), off);
}

/// In the pd modes (the default `pdlang` included) the flags change nothing and the driver says the
/// flag given is unused, as clang words it, with a note naming the modes it acts in.
#[test]
fn fast_math_is_unused_in_the_pd_modes() {
    let d = Dir::new("fastmathpd");
    let pd = d.write("p_fmpd.pd", MINMAX);
    for mode in [None, Some("-fcompat=libpd"), Some("-fcompat=pdlang")] {
        let run = |flag: Option<&str>| {
            let mut a = vec!["-S", "-emit-llvm", "-o", "-", pd.as_str()];
            a.extend(mode);
            a.extend(flag);
            drive(&a)
        };
        let (rc, off, err) = run(None);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", mode);
        for flag in ["-ffast-math", "-ffinite-math-only"] {
            let (rc, on, err) = run(Some(flag));
            assert_eq!(rc, 0, "{:?} {}: {}", mode, flag, err);
            assert_eq!(on, off, "{:?} {}: same IR", mode, flag);
            assert_eq!(
                err.lines().collect::<Vec<_>>(),
                vec![
                    format!(
                        "pdlang: warning: argument unused during compilation: '{}' \
                         [-Wunused-command-line-argument]",
                        flag
                    ),
                    format!(
                        "pdlang: note: '{}' has an effect only with '-fcompat=hvcc'",
                        flag
                    ),
                ],
                "{:?}",
                mode
            );
        }
        let (rc, _, err) = run(Some("-fno-fast-math"));
        assert_eq!(
            (rc, err.as_str()),
            (0, ""),
            "{:?}: an off flag is no warning",
            mode
        );
    }
}

/// An `expr~` with pow, sin and atan2 on an `osc~`, and a `mtof~` (hvcc mode: powf, sinf, atan2f,
/// expf; the pd modes: pow, sinf, atan2, exp).
const HOSTMATH: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n\
                        #X obj 30 60 expr~ pow($v1 \\, 1.5) + sin($v1) + atan2($v1 \\, 2);\n\
                        #X obj 230 60 mtof~;\n#X obj 30 100 dac~;\n\
                        #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n";

/// `-fmath=host`: the optimised IR calls the `pdlang_*` imports and no transcendental libm
/// function or intrinsic, the header declares each import with libm's prototype after the hooks;
/// `-fmath=libm` is the default IR and header; a bad value is a usage error; hvcc mode takes it.
#[test]
fn fmath_host_calls_the_imports_and_the_header_declares_them() {
    let d = Dir::new("hostmath");
    let pd = d.write("p_hm.pd", HOSTMATH);
    let ir = |args: &[&str]| {
        let mut a = vec!["-S", "-emit-llvm", "-o", "-", pd.as_str()];
        a.extend_from_slice(args);
        let (rc, out, err) = drive(&a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", args);
        out
    };
    let header = |args: &[&str]| {
        let h = d.p("p_hm.h");
        let e = format!("-emit-header={}", h);
        let mut a = vec!["-c", e.as_str(), "-o", "p_hm.o", pd.as_str()];
        let o = d.p("p_hm.o");
        a[3] = o.as_str();
        a.extend_from_slice(args);
        let (rc, out, err) = drive(&a);
        assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""), "{:?}", args);
        std::fs::read_to_string(&h).unwrap()
    };
    let libm = [
        "@powf(",
        "@sinf(",
        "@atan2f(",
        "@expf(",
        "@pow(",
        "@atan2(",
        "@exp(",
        "@llvm.pow.",
        "@llvm.exp.",
        "@llvm.sin.",
    ];
    for (mode, imports) in [
        (
            "-fcompat=hvcc",
            &[
                "float pdlang_atan2f(float, float);",
                "float pdlang_expf(float);",
                "float pdlang_powf(float, float);",
                "float pdlang_sinf(float);",
            ][..],
        ),
        (
            "-fcompat=pdlang",
            &[
                "double pdlang_atan2(double, double);",
                "double pdlang_exp(double);",
                "double pdlang_pow(double, double);",
                "float pdlang_sinf(float);",
            ][..],
        ),
    ] {
        let off = ir(&[mode]);
        assert_eq!(ir(&[mode, "-fmath=libm"]), off, "{}", mode);
        assert_eq!(ir(&[mode, "-fmath=host", "-fmath=libm"]), off, "{}", mode);
        assert!(libm.iter().any(|n| off.contains(n)), "{}: {}", mode, off);
        let on = ir(&[mode, "-fmath=host"]);
        for n in libm {
            assert!(!on.contains(n), "{}: {} left\n{}", mode, n, on);
        }
        for p in imports {
            let name = p.split(['(', ' ']).nth(1).unwrap();
            assert!(
                on.contains(&format!("@{}(", name)),
                "{}: {}\n{}",
                mode,
                name,
                on
            );
        }
        let h_off = header(&[mode]);
        assert!(!h_off.contains("-fmath=host"), "{}", h_off);
        let h = header(&[mode, "-fmath=host"]);
        let at = h
            .find("/* -fmath=host: the host must define these maths functions")
            .unwrap_or_else(|| panic!("{}", h));
        assert!(h.find("void pdlang_process(").unwrap() < at, "{}", h);
        let block: Vec<&str> = h[at..]
            .lines()
            .skip_while(|l| !l.is_empty())
            .skip(1)
            .take_while(|l| !l.is_empty())
            .collect();
        assert_eq!(block, imports, "{}: {}", mode, h);
    }
    let (rc, _, err) = drive(&["-fmath=fastest", &pd, "-o", &d.p("x.o")]);
    assert_eq!(rc, 1);
    assert_eq!(
        err.lines().collect::<Vec<_>>(),
        vec![
            "pdlang: error: invalid value 'fastest' in '-fmath=fastest'",
            "pdlang: note: the values are: libm (the default) and host",
        ]
    );
    assert!(!std::path::Path::new(&d.p("x.o")).exists());
    // hvcc mode takes `-fmath=host` as every mode does.
    let (rc, out, err) = drive(&["-fcompat=hvcc", "-fmath=host", &pd, "-o", &d.p("x.o")]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    assert!(std::path::Path::new(&d.p("x.o")).exists());
}

/// `-fcompat=owl` is a usage error (exit 1, nothing written) whose note names the OWL build's
/// flags, in either order with the input and with the device flags given.
#[test]
fn fcompat_owl_is_refused_with_the_owl_build() {
    let d = Dir::new("owlrefused");
    let pd = d.write("p_owl.pd", MINMAX);
    let o = d.p("x.o");
    for args in [
        vec!["-fcompat=owl", pd.as_str(), "-o", o.as_str()],
        vec![pd.as_str(), "-o", o.as_str(), "-fcompat=owl"],
        vec![
            "-fcompat=owl",
            "--target=thumbv7em-none-eabihf",
            "-fmath=host",
            "-fprecision=single",
            "-ffast-math",
            pd.as_str(),
            "-o",
            o.as_str(),
        ],
    ] {
        let (rc, out, err) = drive(&args);
        assert_eq!(
            (rc, out.as_str(), err.as_str()),
            (
                1,
                "",
                "pdlang: error: invalid value 'owl' in '-fcompat=owl'\n\
                 pdlang: note: the OWL build is -fcompat=pdlang or -fcompat=hvcc with \
                 --target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math\n"
            ),
            "{:?}",
            args
        );
        assert!(!std::path::Path::new(&o).exists());
    }
}

/// `-fprecision=`: in hvcc mode `single` is the default IR (hvcc mode is single precision) and
/// `double` a usage error that writes nothing; in the pd modes `double` is the default IR, and `single` moves
/// the signal mtof~'s double `exp` to the float `expf` (with `-fmath=host`: `pdlang_expf`, no `pdlang_exp`);
/// a bad value is clang's "invalid value" with the values in a note.
#[test]
fn fprecision_single_is_hvcc_modes_ir_and_moves_the_pd_modes_mtof() {
    let d = Dir::new("precision");
    let pd = d.write("p_prec.pd", HOSTMATH);
    let ir = |args: &[&str]| {
        let mut a = vec!["-S", "-emit-llvm", "-o", "-", pd.as_str()];
        a.extend_from_slice(args);
        let (rc, out, err) = drive(&a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", args);
        out
    };
    {
        let mode = "-fcompat=hvcc";
        let off = ir(&[mode]);
        assert_eq!(ir(&[mode, "-fprecision=single"]), off, "{}", mode);
        assert_eq!(
            ir(&[mode, "-fprecision=double", "-fprecision=single"]),
            off,
            "{}",
            mode
        );
        let o = d.p("x.o");
        let (rc, out, err) = drive(&[mode, "-fprecision=double", &pd, "-o", &o]);
        let m = &mode["-fcompat=".len()..];
        assert_eq!(
            (rc, out.as_str(), err.as_str()),
            (
                1,
                "",
                format!(
                    "pdlang: error: '-fprecision=double' is not supported with '-fcompat={m}': {m} mode is \
                     single precision\n"
                )
                .as_str()
            )
        );
        assert!(!std::path::Path::new(&o).exists());
    }
    assert_eq!(
        ir(&["-fcompat=hvcc", "-fprecision=single", "-fmath=host"]),
        ir(&["-fcompat=hvcc", "-fmath=host"])
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let off = ir(&[mode]);
        assert_eq!(ir(&[mode, "-fprecision=double"]), off, "{}", mode);
        assert_eq!(
            ir(&[mode, "-fprecision=single", "-fprecision=double"]),
            off,
            "{}",
            mode
        );
        assert!(off.contains("@exp(double"), "{}: {}", mode, off);
        let on = ir(&[mode, "-fprecision=single"]);
        assert!(
            !on.contains("@exp(double") && on.contains("@expf(float"),
            "{}: {}",
            mode,
            on
        );
        let host = ir(&[mode, "-fprecision=single", "-fmath=host"]);
        assert!(
            host.contains("@pdlang_expf(float") && !host.contains("@pdlang_exp("),
            "{}: {}",
            mode,
            host
        );
    }
    let (rc, _, err) = drive(&["-fprecision=half", &pd, "-o", &d.p("x.o")]);
    assert_eq!(rc, 1);
    assert_eq!(
        err.lines().collect::<Vec<_>>(),
        vec![
            "pdlang: error: invalid value 'half' in '-fprecision=half'",
            "pdlang: note: the values are: double (the default) and single",
        ]
    );
}

/// `osc~ 440` into `<obj>` into a `print`, with a `dac~` on the oscillator: the box is the only refusal.
fn ext_patch(obj: &str) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 print;\n#X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n",
        obj
    )
}

/// Every class with an embedded descriptor lowers, so a described class that is not embedded (`click~`: its descriptor
/// file is not in the compiler's table) is an unknown class like any other, in every mode.
#[test]
fn a_described_class_that_is_not_embedded_is_an_unknown_class() {
    let d = Dir::new("ext_pd");
    let pd = d.write("p.pd", &ext_patch("click~"));
    for mode in ["libpd", "pdlang", "hvcc"] {
        let (rc, out, err) = drive(&[
            &format!("-fcompat={}", mode),
            "-fdiagnostics-format=json",
            &pd,
            "-o",
            &d.p("x.o"),
        ]);
        assert_eq!(rc, 1, "{}", mode);
        assert!(out.is_empty());
        assert!(err.contains("unknown object class 'click~'"), "{}", err);
        assert!(!err.contains("externals"), "{}", err);
    }
}

/// `avg~` (a unit with no signal outlet whose `bang` the queue calls) and `peakamp~` (the same, with a clock the queue
/// runs) compile in the pd modes.
#[test]
fn avg_and_peakamp_compile_in_the_pd_modes() {
    let d = Dir::new("ext_avg");
    for obj in ["avg~", "peakamp~ 10", "peakamp~", "peakamp~ 1 2"] {
        let pd = d.write("p.pd", &ext_patch(obj));
        for mode in ["libpd", "pdlang"] {
            let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
            assert!(out.is_empty(), "{}", out);
        }
    }
}

#[test]
fn an_external_with_a_creation_argument_pd_refuses_names_the_arguments() {
    let d = Dir::new("ext_args");
    let pd = d.write("p.pd", &ext_patch("peakamp~ foo"));
    let (rc, _, err) = drive(&[
        "-fcompat=libpd",
        "-fdiagnostics-format=json",
        &pd,
        "-o",
        &d.p("x.o"),
    ]);
    assert_eq!(rc, 1);
    assert!(
        err.contains(
            "bad arguments for object `peakamp~ foo`: argument 0 (`foo`) is a symbol, A_DEFFLOAT takes a float; the \
             creation types are (A_DEFFLOAT)"
        ),
        "{}",
        err
    );
    // Arguments past the last type are dropped by Pd: the box is created (`avg_and_peakamp_compile_in_the_pd_modes`).
}

#[test]
fn an_external_class_is_still_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_hvcc");
    for (obj, class) in [("avg~", "avg~"), ("peakamp~ 10", "peakamp~")] {
        let pd = d.write("p.pd", &ext_patch(obj));
        let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1);
        assert!(out.is_empty());
        assert!(
            err.contains(&format!(
                "p.pd:3:14: error: unknown object class '{}'",
                class
            )),
            "{}",
            err
        );
        assert!(!err.contains("externals"), "{}", err);
    }
}

/// `[loadbang] -> [1.5( -> [obj] -> [print out]` beside an audible `[osc~ 440] -> [dac~]`.
fn control_ext_patch(obj: &str) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X obj 30 110 loadbang;\n#X msg 30 150 1.5;\n\
         #X obj 30 190 {};\n#X obj 30 230 print out;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        obj
    )
}

const CYCLONE_CONTROL_BATCH: [(&str, [&str; 2]); 9] = [
    ("acos", ["acos", "acos 0.5"]),
    ("asin", ["asin", "asin 0.5"]),
    ("acosh", ["acosh", "acosh 2"]),
    ("asinh", ["asinh", "asinh 2"]),
    ("atanh", ["atanh", "atanh 0.5"]),
    ("cosh", ["cosh", "cosh 1"]),
    ("sinh", ["sinh", "sinh 1"]),
    ("rdiv", ["rdiv", "rdiv 2"]),
    ("rminus", ["rminus", "rminus 1.5"]),
];

/// The nine cyclone control classes (`acos` `asin` `acosh` `asinh` `atanh` `cosh` `sinh` `rdiv` `rminus`): the pd modes
/// lower each box, with its argument or without, through the run-time queue.
#[test]
fn the_cyclone_control_batch_compiles_in_the_pd_modes() {
    let d = Dir::new("ext_control_batch");
    for (_, boxes) in CYCLONE_CONTROL_BATCH {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for mode in ["libpd", "pdlang"] {
                let (rc, out, err) =
                    drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
                assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
                assert!(out.is_empty(), "{}", out);
            }
        }
    }
}

/// hvcc mode has no C externals: each of the nine is an unknown class there, as it was before the batch.
#[test]
fn the_cyclone_control_batch_is_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_control_batch_hvcc");
    for (class, boxes) in CYCLONE_CONTROL_BATCH {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 1, "{}", obj);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!(
                    "p.pd:6:15: error: unknown object class '{}'",
                    class
                )),
                "{}",
                err
            );
            assert!(!err.contains("externals"), "{}", err);
        }
    }
}

const CYCLONE_CONTROL_BATCH_3: [(&str, &[&str]); 4] = [
    ("mean", &["mean", "mean 5"]),
    ("accum", &["accum", "accum 1"]),
    ("peak", &["peak", "peak 5", "peak -3", "peak 3 4"]),
    ("trough", &["trough", "trough 5", "trough -3", "trough 3 4"]),
];

/// The four cyclone control classes `mean` `accum` `peak` `trough` (the last two with three outlets, only one of them
/// wired here): the pd modes lower each box, with its arguments or without, through the run-time queue.
#[test]
fn the_third_cyclone_control_batch_compiles_in_the_pd_modes() {
    let d = Dir::new("ext_control_batch_3");
    for (_, boxes) in CYCLONE_CONTROL_BATCH_3 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for mode in ["libpd", "pdlang"] {
                let (rc, out, err) =
                    drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
                assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
                assert!(out.is_empty(), "{}", out);
            }
        }
    }
}

/// hvcc mode has no C externals: each of the four is an unknown class there.
#[test]
fn the_third_cyclone_control_batch_is_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_control_batch_3_hvcc");
    for (class, boxes) in CYCLONE_CONTROL_BATCH_3 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 1, "{}", obj);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!(
                    "p.pd:6:15: error: unknown object class '{}'",
                    class
                )),
                "{}",
                err
            );
            assert!(!err.contains("externals"), "{}", err);
        }
    }
}

/// A list of two floats into `accum` (three inlets, no list method) is refused by name; into `mean` (a list method) a
/// list of three floats compiles.
#[test]
fn a_list_of_two_floats_into_accum_is_refused_by_name_and_a_list_of_three_into_mean_compiles() {
    let d = Dir::new("ext_control_batch_3_list");
    let patch = |obj: &str, msg: &str| {
        control_ext_patch(obj).replace("#X msg 30 150 1.5;", &format!("#X msg 30 150 {};", msg))
    };
    let pd = d.write("p.pd", &patch("accum", "1 2"));
    for mode in ["libpd", "pdlang"] {
        let (rc, _, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1, "{}", mode);
        assert!(err.contains("`accum`"), "{}: {}", mode, err);
    }
    let pd = d.write("p.pd", &patch("mean", "1 2 3"));
    for mode in ["libpd", "pdlang"] {
        let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(out.is_empty(), "{}", out);
    }
}

const CYCLONE_CONTROL_BATCH_4: [(&str, &[&str]); 3] = [
    ("poltocar", &["poltocar"]),
    ("cartopol", &["cartopol"]),
    ("split", &["split", "split 5", "split 2 5", "split 5 2"]),
];

/// The three cyclone control classes `poltocar` `cartopol` `split` (two outlets, one wired here; the right inlets are
/// writes into the object): the pd modes lower each box, with its arguments or without, through the run-time queue.
#[test]
fn the_fourth_cyclone_control_batch_compiles_in_the_pd_modes() {
    let d = Dir::new("ext_control_batch_4");
    for (_, boxes) in CYCLONE_CONTROL_BATCH_4 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for mode in ["libpd", "pdlang"] {
                let (rc, out, err) =
                    drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
                assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
                assert!(out.is_empty(), "{}", out);
            }
        }
    }
}

/// A float into the right inlet of `rdiv` and `poltocar` and into both of `split`'s compiles in the pd modes (a write
/// into the object) and is an unknown class in hvcc mode, which refuses the box.
#[test]
fn a_float_into_a_right_inlet_compiles_in_the_pd_modes_and_hvcc_mode_refuses_the_box() {
    let d = Dir::new("ext_control_right_inlet");
    for (obj, inlet) in [
        ("rdiv 2", 1),
        ("poltocar", 1),
        ("split 1 5", 1),
        ("split 1 5", 2),
    ] {
        let patch = control_ext_patch(obj).replace(
            "#X connect 3 0 4 0;",
            &format!("#X connect 3 0 4 {};", inlet),
        );
        let pd = d.write("p.pd", &patch);
        for mode in ["libpd", "pdlang"] {
            let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 0, "{} {} {}: {}", mode, obj, inlet, err);
            assert!(out.is_empty(), "{}", out);
        }
        let (rc, _, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1, "{}", obj);
        assert!(err.contains("unknown object class"), "{}", err);
    }
}

/// hvcc mode has no C externals: each of the three is an unknown class there.
#[test]
fn the_fourth_cyclone_control_batch_is_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_control_batch_4_hvcc");
    for (class, boxes) in CYCLONE_CONTROL_BATCH_4 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 1, "{}", obj);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!(
                    "p.pd:6:15: error: unknown object class '{}'",
                    class
                )),
                "{}",
                err
            );
            assert!(!err.contains("externals"), "{}", err);
        }
    }
}

const CYCLONE_CONTROL_BATCH_5: [(&str, &[&str]); 2] = [
    ("maximum", &["maximum", "maximum 3", "maximum -2"]),
    ("minimum", &["minimum", "minimum 3", "minimum -2"]),
];

/// The two cyclone control classes `maximum` `minimum` (two outlets, one wired here; a `list` method; the right inlet is a
/// write into the object): the pd modes lower each box, with its argument or without, through the run-time queue.
#[test]
fn the_fifth_cyclone_control_batch_compiles_in_the_pd_modes() {
    let d = Dir::new("ext_control_batch_5");
    for (_, boxes) in CYCLONE_CONTROL_BATCH_5 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for mode in ["libpd", "pdlang"] {
                let (rc, out, err) =
                    drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
                assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
                assert!(out.is_empty(), "{}", out);
            }
        }
    }
}

/// hvcc mode has no C externals: each of the two is an unknown class there.
#[test]
fn the_fifth_cyclone_control_batch_is_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_control_batch_5_hvcc");
    for (class, boxes) in CYCLONE_CONTROL_BATCH_5 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 1, "{}", obj);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!(
                    "p.pd:6:15: error: unknown object class '{}'",
                    class
                )),
                "{}",
                err
            );
            assert!(!err.contains("externals"), "{}", err);
        }
    }
}

const CYCLONE_CONTROL_BATCH_6: [(&str, &[&str]); 1] = [(
    "linedrive",
    &["linedrive", "linedrive 10 20", "linedrive 10 20 1.5 5"],
)];

/// The cyclone control class `linedrive` (its one outlet sends a list of two floats, which the queue lowers as an arm of
/// two floats; the right inlet is a write into the object): the pd modes lower each box, with its arguments or without,
/// through the run-time queue.
#[test]
fn the_sixth_cyclone_control_batch_compiles_in_the_pd_modes() {
    let d = Dir::new("ext_control_batch_6");
    for (_, boxes) in CYCLONE_CONTROL_BATCH_6 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for mode in ["libpd", "pdlang"] {
                let (rc, out, err) =
                    drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
                assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
                assert!(out.is_empty(), "{}", out);
            }
        }
    }
}

/// hvcc mode has no C externals: `linedrive` is an unknown class there.
#[test]
fn the_sixth_cyclone_control_batch_is_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_control_batch_6_hvcc");
    for (class, boxes) in CYCLONE_CONTROL_BATCH_6 {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 1, "{}", obj);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!(
                    "p.pd:6:15: error: unknown object class '{}'",
                    class
                )),
                "{}",
                err
            );
            assert!(!err.contains("externals"), "{}", err);
        }
    }
}

/// A list of 256 floats (the shim's call buffer, cyclone's bound) from a message box into `maximum` / `minimum` compiles in
/// the pd modes; one of 257 is refused at build time naming the class and the cap, and a float into the right inlet of
/// either compiles (a write into the object). A cyclone control class's list never reaches the shim truncated.
#[test]
fn a_list_of_256_floats_into_a_cyclone_control_class_compiles_and_257_is_refused() {
    let d = Dir::new("ext_control_list_cap");
    let list = |n: usize| (1..=n).map(|k| k.to_string()).collect::<Vec<_>>().join(" ");
    for class in ["maximum", "minimum"] {
        for mode in ["libpd", "pdlang"] {
            let patch = |n: usize| {
                control_ext_patch(class)
                    .replace("msg 30 150 1.5", &format!("msg 30 150 {}", list(n)))
            };
            let pd = d.write("p.pd", &patch(256));
            let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 0, "{} {}: {}", mode, class, err);
            assert!(out.is_empty(), "{}", out);
            let pd = d.write("p.pd", &patch(257));
            let (rc, _, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 1, "{} {}", mode, class);
            assert!(
                err.contains(&format!("`{}`", class))
                    && err.contains("a message of more than 256 floats"),
                "{}",
                err
            );
        }
    }
}

/// A float into the right inlet of `maximum` and `minimum` compiles in the pd modes (a write into the object) and is an
/// unknown class in hvcc mode, which refuses the box.
#[test]
fn a_float_into_a_right_inlet_of_maximum_and_minimum_compiles_and_hvcc_mode_refuses_the_box() {
    let d = Dir::new("ext_control_right_inlet_5");
    for obj in ["maximum 3", "minimum 3"] {
        let patch = control_ext_patch(obj).replace("#X connect 3 0 4 0;", "#X connect 3 0 4 1;");
        let pd = d.write("p.pd", &patch);
        for mode in ["libpd", "pdlang"] {
            let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
            assert!(out.is_empty(), "{}", out);
        }
        let (rc, _, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1, "{}", obj);
        assert!(err.contains("unknown object class"), "{}", err);
    }
}

/// The shipped example's header for a target, as `-emit-header` writes it.
fn tone_header(d: &Dir, target: &str) -> String {
    let pd = d.write(
        "tone.pd",
        include_str!("../../../../examples/host-c/tone.pd"),
    );
    let h = d.p(&format!("tone.{}.h", target));
    let (rc, _, err) = drive(&[
        "-c",
        &format!("-emit-header={}", h),
        &format!("--target={}", target),
        &pd,
        "-o",
        &d.p(&format!("tone.{}.o", target)),
    ]);
    assert_eq!(rc, 0, "{}", err);
    std::fs::read_to_string(h).unwrap()
}

/// A patch without externals gets the header it got before the externals block existed, byte for byte: the
/// committed headers are `examples/host-c/tone.pd`'s as the build before the block wrote them.
#[test]
fn a_patch_without_externals_gets_the_header_it_always_did() {
    let d = Dir::new("header_tone");
    assert_eq!(
        tone_header(&d, "wasm32"),
        include_str!("../../../../harness/testdata/extlib-cycle258/tone.wasm32.h")
    );
    assert_eq!(
        tone_header(&d, "thumbv7em-none-eabihf"),
        include_str!("../../../../harness/testdata/extlib-cycle258/tone.thumbv7em-none-eabihf.h")
    );
    for absent in ["C externals", "pdlang_ext_", "libpdlang_ext"] {
        assert!(!tone_header(&d, "wasm32").contains(absent), "{}", absent);
    }
}

/// A patch with externals: the header names each class with its setup symbol and the library, and declares every
/// `pdlang_ext_*` import the object makes (`-emit-header` used to refuse the object for them).
#[test]
fn the_header_of_a_patch_with_externals_names_the_library_and_declares_the_imports() {
    let d = Dir::new("header_ext");
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 avg~;\n#X obj 30 110 lrshift~ 2;\n\
#X obj 30 150 dac~;\n#X obj 30 190 loadbang;\n#X obj 30 230 metro 25;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
#X connect 2 0 3 1;\n#X connect 0 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n";
    let pd = d.write("p.pd", text);
    for (target, build) in [
        ("wasm32", "externals/build.sh wasm32 <outdir>"),
        ("thumbv7em-none-eabihf", "externals/build.sh arm <outdir>"),
    ] {
        let o = d.p(&format!("p.{}.o", target));
        let (rc, _, err) = drive(&[
            "-c",
            "-emit-header",
            &format!("--target={}", target),
            &pd,
            "-o",
            &o,
        ]);
        assert_eq!(rc, 0, "{}", err);
        let h = std::fs::read_to_string(d.p(&format!("p.{}.h", target))).unwrap();
        assert!(
            h.contains("/* C externals. The patch uses these classes:"),
            "{}",
            h
        );
        assert!(h.contains("avg~  (setup symbol avg_tilde_setup)"), "{}", h);
        assert!(
            h.contains("lrshift~  (setup symbol lrshift_tilde_setup)"),
            "{}",
            h
        );
        assert!(h.contains("libpdlang_ext.a"), "{}", h);
        assert!(h.contains(build), "{}", h);
        // The imports of a patch with a unit and a mixed class: the setup of each, `start`, the boxes, the vectors, the
        // per-tick call and the message call; a patch with no control external has no `set_heap`.
        for decl in [
            "void pdlang_ext_start(double sr);",
            "int pdlang_ext_setup(void (*setup)(void));",
            "int pdlang_ext_new_floats(const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);",
            "int pdlang_ext_dsp(int inst, float *const *vecs, int nvecs);",
            "void pdlang_ext_perform(int inst);",
            "int pdlang_ext_call_f(",
            "void avg_tilde_setup(void);",
            "void lrshift_tilde_setup(void);",
        ] {
            assert!(h.contains(decl), "no `{}`\n{}", decl, h);
        }
        assert!(!h.contains("pdlang_ext_set_heap"), "{}", h);
    }
}

/// Every `pdlang_ext_*` import of a patch with every lowered class is declared, so `-emit-header` accepts it.
#[test]
fn the_header_declares_the_imports_of_every_lowered_external() {
    let d = Dir::new("header_ext_all");
    // `choice` adds `set_heap`, `peakamp~` the clock entries.
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 peakamp~ 10;\n#X obj 30 110 choice;\n\
#X obj 30 150 dac~;\n#X obj 30 190 loadbang;\n#X obj 30 230 metro 25;\n#X obj 30 270 print;\n#X connect 0 0 1 0;\n\
#X connect 0 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n#X connect 5 0 2 0;\n#X connect 2 0 6 0;\n";
    let pd = d.write("p.pd", text);
    let (rc, _, err) = drive(&["-c", "-emit-header", &pd, "-o", &d.p("p.o")]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    for name in [
        "pdlang_ext_start",
        "pdlang_ext_set_heap",
        "pdlang_ext_setup",
        "pdlang_ext_new_floats",
        "pdlang_ext_dsp",
        "pdlang_ext_perform",
        "pdlang_ext_call_f",
        "pdlang_ext_set_systime",
        "pdlang_ext_clock_take",
        "pdlang_ext_clock_fire_f",
        "peakamp_tilde_setup",
        "choice_setup",
    ] {
        assert!(h.contains(&format!("{}(", name)), "no `{}`\n{}", name, h);
    }
    assert!(h.contains("externals/build.sh native <outdir>"), "{}", h);
}

/// `phasor~ -> [<scale>] -> *~ 0.1 -> dac~`, the box spelled as `scale`.
fn scale_patch(scale: &str) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 {};\n#X obj 30 110 *~ 0.1;\n\
         #X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
        scale
    )
}

/// A box spelled `cyclone/<class>` of a lowered external is the class in the pd modes: the prefixed signal patch compiles
/// to the object the plain one does.
#[test]
fn a_cyclone_prefixed_signal_external_compiles_in_the_pd_modes() {
    let d = Dir::new("cyclone_prefix_sig");
    let prefixed = d.write("a.pd", &scale_patch("cyclone/scale~ 0 1 -1 1"));
    let plain = d.write("b.pd", &scale_patch("scale~ 0 1 -1 1"));
    for mode in ["libpd", "pdlang"] {
        let fc = format!("-fcompat={}", mode);
        let (rc, out, err) = drive(&[&fc, &prefixed, "-o", &d.p("a.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(out.is_empty() && err.is_empty(), "{} {}", out, err);
        let ir = |p: &str| drive(&[&fc, "-S", "-emit-llvm", "-o", "-", p]);
        let (rc_a, ir_a, _) = ir(&prefixed);
        let (rc_b, ir_b, _) = ir(&plain);
        assert_eq!((rc_a, rc_b), (0, 0), "{}", mode);
        assert_eq!(ir_a, ir_b, "{}", mode);
        assert!(ir_a.contains("scale~"), "{}", ir_a);
    }
}

/// hvcc mode has no C externals and no rename: the prefixed name is unknown there as written.
#[test]
fn a_cyclone_prefixed_signal_external_is_unknown_in_hvcc_mode() {
    let d = Dir::new("cyclone_prefix_sig_hvcc");
    let pd = d.write("a.pd", &scale_patch("cyclone/scale~ 0 1 -1 1"));
    let (rc, out, err) = drive(&["-fcompat=hvcc", &pd, "-o", &d.p("a.o")]);
    assert_eq!(rc, 1, "{}", err);
    assert!(out.is_empty());
    assert!(
        err.contains("a.pd:3:14: error: unknown object class 'cyclone/scale~'"),
        "{}",
        err
    );
}

/// The control class `cosh`, spelled `cyclone/cosh`, is the class in the pd modes and unknown as written in hvcc mode.
#[test]
fn a_cyclone_prefixed_control_external_compiles_in_the_pd_modes_only() {
    let d = Dir::new("cyclone_prefix_ctl");
    let prefixed = d.write("a.pd", &control_ext_patch("cyclone/cosh"));
    let plain = d.write("b.pd", &control_ext_patch("cosh"));
    for mode in ["libpd", "pdlang"] {
        let fc = format!("-fcompat={}", mode);
        let (rc, _, err) = drive(&[&fc, &prefixed, "-o", &d.p("a.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        let ir = |p: &str| drive(&[&fc, "-S", "-emit-llvm", "-o", "-", p]).1;
        assert_eq!(ir(&prefixed), ir(&plain), "{}", mode);
    }
    let (rc, _, err) = drive(&["-fcompat=hvcc", &prefixed, "-o", &d.p("a.o")]);
    assert_eq!(rc, 1);
    assert!(
        err.contains("a.pd:6:15: error: unknown object class 'cyclone/cosh'"),
        "{}",
        err
    );
}

/// A `cyclone/<x>` that is no lowered external keeps today's text in every mode, naming the box as written.
#[test]
fn a_cyclone_prefixed_name_that_is_not_lowered_keeps_its_text() {
    let d = Dir::new("cyclone_prefix_other");
    for class in ["cyclone/zl", "cyclone/flush"] {
        let pd = d.write("a.pd", &control_ext_patch(class));
        for mode in ["hvcc", "libpd", "pdlang"] {
            let (rc, _, err) = drive(&[&format!("-fcompat={}", mode), &pd, "-o", &d.p("a.o")]);
            assert_eq!(rc, 1, "{} {}", mode, class);
            assert!(
                err.contains(&format!(
                    "a.pd:6:15: error: unknown object class '{}'",
                    class
                )),
                "{} {}: {}",
                mode,
                class,
                err
            );
        }
    }
}

/// Three producers of a named warning: the load (a connection to a missing box), the front-end passes (a signal
/// binop's argument) and the run-time queue (a host-fed `pipe`), each with its mode, file, the clang form of its
/// warning (joined over its note lines) and its name.
const W_BINOP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 -~ foo;\n\
                       #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
const W_DROP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n\
                      #X connect 0 0 1 0;\n#X connect 0 0 6 0;\n";
const W_CAP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 r x;\n#X obj 30 60 pipe 500;\n#X obj 30 90 print p;\n\
                     #X obj 200 30 osc~ 440;\n#X obj 200 80 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                     #X connect 3 0 4 0;\n";

fn warning_cases() -> Vec<(
    &'static str,
    &'static str,
    &'static str,
    String,
    &'static str,
)> {
    vec![
        (
            "-fcompat=hvcc",
            "w_binop.pd",
            W_BINOP,
            "w_binop.pd:3:14: warning: `-~` (object 1): \"foo\" cannot be resolved to a number. Defaulting to zero."
                .to_string(),
            "binop-argument",
        ),
        (
            "-fcompat=libpd",
            "w_drop.pd",
            W_DROP,
            "w_drop.pd:5:1: warning: `#X connect 0 0 6 0`: destination object 6 does not exist (the patch has 2 \
             object(s)); the connection is dropped, as vanilla Pd drops it (\"connection failed\")"
                .to_string(),
            "dropped-connection",
        ),
        (
            "-fcompat=pdlang",
            "w_cap.pd",
            W_CAP,
            "w_cap.pd:3:14: warning: `pipe` (object 1): no rule bounds its pending messages, so it keeps at most 64 \
             (a schedule into a full pool is dropped and posts `pipe: pending capacity 64 full: message dropped` once)"
                .to_string(),
            "delay-pool-cap",
        ),
    ]
}

/// Each named warning prints as clang prints one: `file:line:col: warning: <text> [-W<name>]`, the source line and
/// a caret; the compile succeeds and writes its object.
#[test]
fn a_named_warning_prints_in_clang_form_with_its_flag() {
    let d = Dir::new("namedwarn");
    for (mode, file, text, want, name) in warning_cases() {
        d.write(file, text);
        let (rc, out, err) = drive_in(&d, &[mode, file, "-o", "w.o"]);
        assert_eq!((rc, out.as_str()), (0, ""), "{}: {}", file, err);
        assert_eq!(
            joined(&err),
            vec![format!("{} [-W{}]", want, name)],
            "{}",
            file
        );
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(lines[2].trim(), "^", "{}: {}", file, err);
        assert!(lines.iter().all(|l| l.len() <= diag::MAX_LINE), "{}", err);
        assert!(d.0.join("w.o").exists(), "{}", file);
        std::fs::remove_file(d.0.join("w.o")).unwrap();
    }
}

/// `-fdiagnostics-format=json`: a warning is an object with `"severity":"warning"` and its name as `"code"`, before
/// the error of a failed compile, in one array.
#[test]
fn a_named_warning_in_json_has_its_severity_and_code() {
    let d = Dir::new("namedwarnjson");
    for (mode, file, text, want, name) in warning_cases() {
        d.write(file, text);
        let (rc, _, err) = drive_in(&d, &[mode, file, "-o", "w.o", "-fdiagnostics-format=json"]);
        assert_eq!(rc, 0, "{}: {}", file, err);
        let (pos, msg) = want.split_once(": warning: ").unwrap();
        let mut p = pos.split(':').skip(1);
        let (line, col) = (p.next().unwrap(), p.next().unwrap());
        assert_eq!(
            err,
            format!(
                "[{{\"file\":\"{}\",\"line\":{},\"column\":{},\"severity\":\"warning\",\"code\":\"{}\",\"message\":{},\
                 \"notes\":[]}}]\n",
                file,
                line,
                col,
                name,
                format!("{:?}", msg).replace("\\'", "'")
            ),
            "{}",
            file
        );
    }
    // A warning and an error (a connected unknown class): the warning first.
    let bad = format!("{}#X obj 30 120 oscc~;\n#X connect 2 0 1 1;\n", W_DROP);
    d.write("w_both.pd", &bad);
    let (rc, _, err) = drive_in(
        &d,
        &[
            "-fcompat=libpd",
            "w_both.pd",
            "-o",
            "w.o",
            "-fdiagnostics-format=json",
        ],
    );
    assert_eq!(rc, 1);
    let w = err.find("\"severity\":\"warning\"").expect("a warning");
    let e = err.find("\"severity\":\"error\"").expect("an error");
    assert!(
        w < e && err.starts_with('[') && err.lines().count() == 1,
        "{}",
        err
    );
}

/// `-Wno-<name>` silences the warning; another name's `-Wno-` does not; the last flag for a name wins.
#[test]
fn wno_name_silences_its_warning_and_the_last_flag_wins() {
    let d = Dir::new("namedwarnno");
    for (mode, file, text, _, name) in warning_cases() {
        d.write(file, text);
        let off = format!("-Wno-{}", name);
        let on = format!("-W{}", name);
        let (rc, _, err) = drive_in(&d, &[mode, file, "-o", "w.o", &off]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", file);
        assert!(d.0.join("w.o").exists());
        let (rc, _, err) = drive_in(&d, &[mode, file, "-o", "w.o", &off, &on]);
        assert_eq!(rc, 0);
        assert!(err.contains(&format!("[-W{}]", name)), "{}: {}", file, err);
        let (rc, _, err) = drive_in(&d, &[mode, file, "-o", "w.o", "-Wno-unsent-receive"]);
        assert_eq!(rc, 0);
        assert!(err.contains(&format!("[-W{}]", name)), "{}: {}", file, err);
        // `-Werror=<name>` then `-Wno-<name>`: off.
        let (rc, _, err) = drive_in(
            &d,
            &[mode, file, "-o", "w.o", &format!("-Werror={}", name), &off],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", file);
    }
}

/// `-Werror` and `-Werror=<name>` make the warning an error, `error: <text> [-Werror,-W<name>]`: the compile fails
/// with exit 1 and writes no output file. `-Wno-error=<name>` after `-Werror` keeps it a warning; `-Werror=` of
/// another name leaves it one.
#[test]
fn werror_fails_the_compile_and_wno_error_keeps_a_warning() {
    let d = Dir::new("namedwerror");
    for (mode, file, text, want, name) in warning_cases() {
        d.write(file, text);
        let as_error = format!(
            "{} [-Werror,-W{}]",
            want.replace(": warning: ", ": error: "),
            name
        );
        for flags in [
            vec!["-Werror".to_string()],
            vec![format!("-Werror={}", name)],
            vec!["-Wno-error".to_string(), format!("-Werror={}", name)],
        ] {
            let mut a = vec![mode, file, "-o", "e.o", "-MD", "-emit-header"];
            a.extend(flags.iter().map(String::as_str));
            let (rc, _, err) = drive_in(&d, &a);
            assert_eq!(rc, EXIT_ERROR, "{} {:?}: {}", file, flags, err);
            assert_eq!(joined(&err), vec![as_error.clone()], "{} {:?}", file, flags);
            assert!(
                !d.files().iter().any(|f| f.starts_with("e.")),
                "{} {:?}: no output: {:?}",
                file,
                flags,
                d.files()
            );
        }
        for flags in [
            vec!["-Werror".to_string(), format!("-Wno-error={}", name)],
            vec![format!("-Wno-error={}", name), "-Werror".to_string()],
            vec!["-Werror=unsent-receive".to_string()],
            vec!["-Werror".to_string(), "-Wno-error".to_string()],
        ] {
            let mut a = vec![mode, file, "-o", "k.o"];
            a.extend(flags.iter().map(String::as_str));
            let (rc, _, err) = drive_in(&d, &a);
            assert_eq!(rc, 0, "{} {:?}: {}", file, flags, err);
            assert_eq!(
                joined(&err),
                vec![format!("{} [-W{}]", want, name)],
                "{} {:?}",
                file,
                flags
            );
            assert!(d.0.join("k.o").exists());
        }
    }
}

/// A `-W` option that names no warning is clang's `unknown-warning-option` warning (an error under `-Werror`,
/// silenced by `-Wno-unknown-warning-option`); the compile goes on. `-Wall` / `-Wextra` are accepted.
#[test]
fn an_unknown_warning_option_is_warned_about() {
    let d = Dir::new("unknownwarn");
    d.write("hello.pd", HELLO);
    for bad in ["-Wbogus", "-Wno-bogus", "-Werror=bogus", "-Wno-error=bogus"] {
        let (rc, _, err) = drive_in(&d, &["hello.pd", "-o", "h.o", bad]);
        assert_eq!(rc, 0, "{}", bad);
        assert_eq!(
            err,
            format!(
                "pdlang: warning: unknown warning option '{}' [-Wunknown-warning-option]\n",
                bad
            )
        );
        let (rc, _, err) = drive_in(&d, &["hello.pd", "-o", "h2.o", bad, "-Werror"]);
        assert_eq!(rc, EXIT_ERROR, "{}", bad);
        assert_eq!(
            err,
            format!(
                "pdlang: error: unknown warning option '{}' [-Werror,-Wunknown-warning-option]\n",
                bad
            )
        );
        assert!(!d.0.join("h2.o").exists());
        let (rc, _, err) = drive_in(
            &d,
            &["hello.pd", "-o", "h.o", bad, "-Wno-unknown-warning-option"],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", bad);
    }
    let (rc, _, err) = drive_in(
        &d,
        &["hello.pd", "-o", "h.o", "-Wall", "-Wextra", "-Werror"],
    );
    assert_eq!((rc, err.as_str()), (0, ""));
}

/// The pd modes' unused `-ffast-math` is the `unused-command-line-argument` warning: `-Wno-` silences it with its
/// note, `-Werror` fails the compile.
#[test]
fn the_unused_fast_math_warning_is_named() {
    let d = Dir::new("unusedarg");
    d.write("hello.pd", HELLO);
    let (rc, _, err) = drive_in(
        &d,
        &[
            "hello.pd",
            "-o",
            "h.o",
            "-ffast-math",
            "-Wno-unused-command-line-argument",
        ],
    );
    assert_eq!((rc, err.as_str()), (0, ""));
    let (rc, _, err) = drive_in(&d, &["hello.pd", "-o", "h2.o", "-ffast-math", "-Werror"]);
    assert_eq!(rc, EXIT_ERROR);
    assert_eq!(
        err.lines().collect::<Vec<_>>(),
        vec![
            "pdlang: error: argument unused during compilation: '-ffast-math' \
             [-Werror,-Wunused-command-line-argument]",
            "pdlang: note: '-ffast-math' has an effect only with '-fcompat=hvcc'",
        ]
    );
    assert!(!d.0.join("h2.o").exists());
}

/// The `-W` options as the parser reads them (clang's rules): every warning on by default; a name's own last flag
/// wins; its own error setting beats `-Werror`.
#[test]
fn warn_options_resolve_as_clang_does() {
    let lv = |a: &[&str], name: &str| {
        let mut args: Vec<&str> = a.to_vec();
        args.push("x.pd");
        match opts::parse(&argv(&args), "x86_64-unknown-linux-gnu").unwrap() {
            Parsed::Compile(o) => o.warn.level(name),
            p => panic!("{:?}", p),
        }
    };
    use opts::WarnLevel::{Error, Ignored, Warning};
    let n = "delay-pool-cap";
    assert_eq!(lv(&[], n), Warning);
    assert_eq!(lv(&["-Wno-delay-pool-cap"], n), Ignored);
    assert_eq!(lv(&["-Wno-delay-pool-cap", "-Wdelay-pool-cap"], n), Warning);
    assert_eq!(lv(&["-Werror"], n), Error);
    assert_eq!(lv(&["-Werror", "-Wno-delay-pool-cap"], n), Ignored);
    assert_eq!(lv(&["-Werror=delay-pool-cap"], n), Error);
    assert_eq!(
        lv(&["-Wno-delay-pool-cap", "-Werror=delay-pool-cap"], n),
        Error
    );
    assert_eq!(
        lv(&["-Werror=delay-pool-cap", "-Wno-error=delay-pool-cap"], n),
        Warning
    );
    assert_eq!(lv(&["-Wno-error=delay-pool-cap", "-Werror"], n), Warning);
    assert_eq!(lv(&["-Werror=unsent-receive"], n), Warning);
    assert_eq!(lv(&["-Wno-delay-pool-cap", "-Wall"], n), Warning);
}

/// `[s freq x2]` (PatchLibrary's `[s time x2]` shape): the pd modes compile it with an `extra-arguments` warning at
/// the box, once; hvcc mode keeps its refusal.
#[test]
fn an_extra_word_on_a_send_is_warned_about_and_dropped_in_the_pd_modes() {
    let d = Dir::new("sextra");
    d.write(
        "qa_sextra.pd",
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 330;\n#X obj 10 70 s freq x2;\n\
         #X obj 100 10 r freq;\n#X obj 100 70 osc~;\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "qa_sextra.pd", "-o", "q.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            err.lines().collect::<Vec<_>>(),
            vec![
                "qa_sextra.pd:4:14: warning: `s` (object 2): the word `x2` after the name `freq` is ignored (Pd's \
                 `s` reads only its name) [-Wextra-arguments]",
                "#X obj 10 70 s freq x2;",
                "             ^",
            ],
            "{}",
            mode
        );
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "qa_sextra.pd", "-o", "e.o", "-Werror=extra-arguments"],
        );
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            err.contains("error: `s` (object 2)") && err.contains("[-Werror,-Wextra-arguments]")
        );
        assert!(!d.0.join("e.o").exists());
    }
    let (rc, _, err) = drive_in(&d, &["-fcompat=hvcc", "qa_sextra.pd", "-o", "h.o"]);
    assert_eq!(rc, EXIT_ERROR);
    assert!(
        err.starts_with(
            "qa_sextra.pd:5:15: error: `r` (object 3): runtime / host input is outside the static loadbang schedule"
        ),
        "{}",
        err
    );
    assert!(!err.contains("warning"), "{}", err);
}

/// An audible `osc~` -> `dac~` beside one more box, `extra` (object 2, line 4, its class at column 14).
fn beside_a_tone(extra: &str) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 60 dac~;\n#X obj 30 30 {};\n\
         #X connect 0 0 1 0;\n",
        extra
    )
}

const MODES3: [&str; 3] = ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"];

/// An unconnected box of an unknown class (a typo, a missing abstraction) is dropped in every mode with a
/// `dropped-unknown-class` warning that keeps the did-you-mean note; `-Werror=dropped-unknown-class` makes it an error
/// again, `-Wno-dropped-unknown-class` silences it, and the lowering's `dropped-box` for the same box is not printed.
#[test]
fn an_unconnected_unknown_class_is_dropped_with_its_own_warning() {
    let d = Dir::new("dropunknown");
    d.write("u.pd", &beside_a_tone("oscc~ 440"));
    for mode in MODES3 {
        let (rc, _, err) = drive_in(&d, &[mode, "u.pd", "-o", "u.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(d.0.join("u.o").exists(), "{}", mode);
        std::fs::remove_file(d.0.join("u.o")).unwrap();
        assert_eq!(
            err.lines().collect::<Vec<_>>(),
            vec![
                "u.pd:4:14: warning: unknown object class 'oscc~': the box has no connection and is dropped \
                 [-Wdropped-unknown-class]",
                "#X obj 30 30 oscc~ 440;",
                "             ^",
                "u.pd:4:14: note: did you mean 'osc~'?",
                "u.pd:4:14: note: object 2 at canvas position (30, 30)",
            ],
            "{}",
            mode
        );
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "u.pd", "-o", "u.o", "-Werror=dropped-unknown-class"],
        );
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            err.starts_with(
                "u.pd:4:14: error: unknown object class 'oscc~': the box has no connection and is dropped \
                 [-Werror,-Wdropped-unknown-class]"
            ),
            "{}: {}",
            mode,
            err
        );
        assert!(err.contains("note: did you mean 'osc~'?"), "{}", err);
        assert!(!d.0.join("u.o").exists(), "{}", mode);
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "u.pd", "-o", "u.o", "-Wno-dropped-unknown-class"],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        // `-Werror=dropped-box` does not reach it: the driver's warning names the box, the lowering's is left out.
        let (rc, _, err) = drive_in(&d, &[mode, "u.pd", "-o", "u.o", "-Werror=dropped-box"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(!err.contains("dropped-box"), "{}", err);
    }
    // Connected, it is the error it was.
    d.write(
        "c.pd",
        &format!("{}#X connect 2 0 1 1;\n", beside_a_tone("oscc~ 440")),
    );
    let (rc, _, err) = drive_in(&d, &["c.pd", "-o", "c.o"]);
    assert_eq!(rc, EXIT_ERROR);
    assert!(
        err.starts_with("c.pd:4:14: error: unknown object class 'oscc~'\n"),
        "{}",
        err
    );
}

/// An unconnected, unnamed box of a class pdlang does not lower and that has no effect without input is dropped in
/// every mode with a `dropped-box` warning at the box; `-Werror` / `-Werror=dropped-box` make it a refusal that names
/// the box, `-Wno-dropped-box` silences it.
#[test]
fn an_unconnected_inert_box_is_dropped_with_a_warning() {
    let d = Dir::new("dropbox");
    d.write("o.pd", &beside_a_tone("openpanel"));
    for mode in MODES3 {
        let (rc, _, err) = drive_in(&d, &[mode, "o.pd", "-o", "o.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            err.lines().collect::<Vec<_>>(),
            vec![
                "o.pd:4:14: warning: `openpanel` (object 2): an unconnected, unnamed `openpanel` box has no effect \
                 without input: dropped [-Wdropped-box]",
                "#X obj 30 30 openpanel;",
                "             ^",
            ],
            "{}",
            mode
        );
        for flag in ["-Werror", "-Werror=dropped-box"] {
            let (rc, _, err) = drive_in(&d, &[mode, "o.pd", "-o", "e.o", flag]);
            assert_eq!(rc, EXIT_ERROR, "{} {}", mode, flag);
            assert!(
                err.starts_with("o.pd:4:14: error: `openpanel` (object 2): ")
                    && err.contains("[-Werror,-Wdropped-box]"),
                "{} {}: {}",
                mode,
                flag,
                err
            );
            assert!(!d.0.join("e.o").exists());
        }
        let (rc, _, err) = drive_in(&d, &[mode, "o.pd", "-o", "o.o", "-Wno-dropped-box"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
    }
}
