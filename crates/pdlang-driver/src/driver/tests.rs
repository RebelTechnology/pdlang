//! Tests of the public driver, in process: the exact standard output / standard error text, the
//! exit status and the files left behind. `render-emit-ctx*` (`main.rs`) is the byte reference for
//! the objects.

use super::*;
use std::sync::Mutex;

#[path = "extpath_tests.rs"]
mod extpath_tests;

#[path = "cli_hygiene_tests.rs"]
mod cli_hygiene_tests;

/// `std::env::set_current_dir` is process-wide: a test that depends on the working directory
/// holds this (also `main.rs`' usage test).
pub(crate) static CWD: Mutex<()> = Mutex::new(());

const HELLO: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Run the driver on `a`: (status, stdout, stderr), the count at the end of the text diagnostics dropped
/// ([`without_summary`]).
fn drive(a: &[&str]) -> (u8, String, String) {
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&argv(a), &mut o, &mut e);
    (
        rc,
        String::from_utf8_lossy(&o).to_string(),
        without_summary(&String::from_utf8_lossy(&e)),
    )
}

/// Is `l` the first line of clang's count after the diagnostics (`1 warning generated.`, `2 errors generated.`, `1
/// warning and 1 error generated.`)?
pub(crate) fn is_summary_line(l: &str) -> bool {
    let Some(head) = l.strip_suffix(" generated.") else {
        return false;
    };
    let part = |p: &str| {
        let mut w = p.split(' ');
        let n = w.next().is_some_and(|n| n.parse::<usize>().is_ok());
        let word = w.next();
        n && w.next().is_none() && matches!(word, Some("warning" | "warnings" | "error" | "errors"))
    };
    head.split(" and ").all(part)
}

/// `err` without the count [`super::diag::summary`] prints at its end (the count line and its `note: <n> -W<name>`
/// line), so a test of the diagnostics themselves compares them alone; `allerrs_tests` pins the count. Anything else
/// is left as it is.
pub(crate) fn without_summary(err: &str) -> String {
    let lines: Vec<&str> = err.lines().collect();
    let mut end = lines.len();
    if end > 0 && lines[end - 1].starts_with("note: ") && lines[end - 1].contains(" -W") {
        if end > 1 && is_summary_line(lines[end - 2]) {
            end -= 2;
        }
    } else if end > 0 && is_summary_line(lines[end - 1]) {
        end -= 1;
    }
    if end == lines.len() {
        return err.to_string();
    }
    let mut out: String = lines[..end].iter().map(|l| format!("{}\n", l)).collect();
    if end == 0 {
        out.clear();
    }
    out
}

/// The diagnostics of `err`, one string each: a `warning:` / `error:` line with its `note:` lines joined on,
/// the echoed source line and caret skipped.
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
/// compare whole lines.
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
    assert_eq!(out, format!("{}\n", super::version_line()));
    assert!(out.starts_with(&format!("pdlang version {} (", env!("CARGO_PKG_VERSION"))));
    assert!(err.is_empty());
}

/// The build script's own logic, for the commit text `--version` prints.
#[allow(dead_code)]
#[path = "../../build.rs"]
mod build_script;

#[test]
fn version_names_the_commit_and_a_build_without_git_still_has_a_version() {
    use build_script::describe;
    let sha = "0123456789abcdef0123456789abcdef01234567";
    // The environment's commit (ci/container.sh's), dirty only when it says so; git's otherwise.
    assert_eq!(describe(Some(sha), None, None), "0123456789ab");
    assert_eq!(describe(Some(sha), Some("1"), None), "0123456789ab, dirty");
    assert_eq!(
        describe(None, None, Some((sha.to_string(), true))),
        "0123456789ab, dirty"
    );
    assert_eq!(
        describe(Some(""), None, Some((sha.to_string(), false))),
        "0123456789ab"
    );
    // No git and no environment: no commit, and the line says so.
    assert_eq!(describe(None, None, None), "");
    assert_eq!(
        super::version_text("0.0.1", ""),
        "pdlang version 0.0.1 (unknown commit)"
    );
    assert_eq!(
        super::version_text("0.0.1", "0123456789ab, dirty"),
        "pdlang version 0.0.1 (0123456789ab, dirty)"
    );
    // This build's line is one of the two forms (an unknown commit in a build without git).
    let line = super::version_line();
    let inner = line
        .strip_prefix(&format!("pdlang version {} (", env!("CARGO_PKG_VERSION")))
        .and_then(|r| r.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{}", line));
    let hex = inner.strip_suffix(", dirty").unwrap_or(inner);
    assert!(
        inner == "unknown commit"
            || (hex.len() == 12 && hex.chars().all(|c| c.is_ascii_hexdigit())),
        "{}",
        line
    );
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

/// `-fsample-unroll=`: the four values give four thumbv7em objects (`-mcpu=cortex-m4` and
/// `cortex-m7`), no flag (and `-O1`, `-O3`) 4's, byte for byte; the IR of 2 carries the loop's
/// `llvm.loop.unroll.count 2`; native and wasm32 objects are the same for every value.
#[test]
fn fsample_unroll_moves_the_thumbv7em_object_only() {
    let d = Dir::new("unroll");
    let pd = d.write("hello.pd", HELLO);
    let build = |name: &str, extra: &[&str]| -> Vec<u8> {
        let out = d.p(name);
        let mut a = vec![pd.as_str(), "-c", "-o", out.as_str()];
        a.extend_from_slice(extra);
        let (rc, _, err) = drive(&a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", extra);
        std::fs::read(&out).unwrap()
    };
    let arm = "--target=thumbv7em-none-eabihf";
    let values = ["1", "2", "4", "8"];
    assert_eq!(midend::DEFAULT_SAMPLE_UNROLL, 4);
    for cpu in ["-mcpu=cortex-m4", "-mcpu=cortex-m7"] {
        let objs: Vec<Vec<u8>> = values
            .iter()
            .map(|n| {
                let f = format!("-fsample-unroll={}", n);
                build(&format!("arm{}.o", n), &[arm, cpu, &f])
            })
            .collect();
        for i in 0..objs.len() {
            for j in i + 1..objs.len() {
                assert_ne!(objs[i], objs[j], "{} {} {}", cpu, values[i], values[j]);
            }
        }
        assert_eq!(build("armdef.o", &[arm, cpu]), objs[2], "{}", cpu);
        for o in ["-O1", "-O3"] {
            assert_eq!(
                build("armo.o", &[arm, cpu, o]),
                build("armo4.o", &[arm, cpu, o, "-fsample-unroll=4"]),
                "{} {}",
                cpu,
                o
            );
        }
    }
    let ll = d.p("arm2.ll");
    let (rc, _, err) = drive(&["-S", "-emit-llvm", arm, "-fsample-unroll=2", "-o", &ll, &pd]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let text = std::fs::read_to_string(&ll).unwrap();
    assert!(
        text.contains("!{!\"llvm.loop.unroll.count\", i32 2}"),
        "{}",
        text
    );
    for t in [None, Some("--target=wasm32")] {
        let objs: Vec<Vec<u8>> = values
            .iter()
            .map(|n| {
                let f = format!("-fsample-unroll={}", n);
                let mut a = vec![f.as_str()];
                a.extend(t);
                build(&format!("o{}.o", n), &a)
            })
            .collect();
        for (n, o) in values.iter().zip(&objs) {
            assert_eq!(&objs[0], o, "{:?} {}", t, n);
        }
    }
}

/// `-Os` compiles on every target (native, wasm32, thumbv7em) in every mode; its IR marks the
/// functions `optsize`; on thumbv7em its object is `-Os -fsample-unroll=1`'s, and an explicit
/// `-fsample-unroll=2` keeps its 2 (the parsed limit the mid-end gets), wherever it is.
#[test]
fn os_compiles_on_every_target_in_every_mode() {
    let d = Dir::new("os");
    let pd = d.write("hello.pd", HELLO);
    let arm = "--target=thumbv7em-none-eabihf";
    let build = |name: &str, extra: &[&str]| -> Vec<u8> {
        let out = d.p(name);
        let mut a = vec![pd.as_str(), "-Os", "-o", out.as_str()];
        a.extend_from_slice(extra);
        let (rc, _, err) = drive(&a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", extra);
        std::fs::read(&out).unwrap()
    };
    for mode in ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"] {
        for t in [None, Some("--target=wasm32"), Some(arm)] {
            let mut a = vec![mode, "-c"];
            a.extend(t);
            assert!(!build("x.o", &a).is_empty(), "{} {:?}", mode, t);
            a[1] = "-S";
            a.push("-emit-llvm");
            let ir = String::from_utf8(build("x.ll", &a)).unwrap();
            assert!(ir.contains(" optsize "), "{} {:?}\n{}", mode, t, ir);
        }
        let os = build("a.o", &[mode, "-c", arm]);
        assert_eq!(
            os,
            build("a1.o", &[mode, "-c", arm, "-fsample-unroll=1"]),
            "{}",
            mode
        );
    }
    for a in [
        &["-Os", arm, "-fsample-unroll=2", "x.pd"][..],
        &["-fsample-unroll=2", arm, "-Os", "x.pd"][..],
    ] {
        match opts::parse(&argv(a), "x86_64-pc-linux-gnu").unwrap() {
            opts::Parsed::Compile(o) => assert_eq!(o.sample_unroll(), 2, "{:?}", a),
            other => panic!("not a compile: {:?}", other),
        }
    }
}

/// The driver's `-c` builds the object `render-emit-ctx-wasm` / `-arm` write, byte for byte. Their
/// `.ll` is the module after the code generator ran on it, so it is not `-S -emit-llvm`'s text,
/// which is the mid-end's output (`irpipe_tests.rs` pins that text against the printed pipeline).
#[test]
fn objects_match_render_emit_ctx_for_wasm_and_arm() {
    let d = Dir::new("ll");
    let pd = d.write("hello.pd", HELLO);
    for (target, legacy) in [
        ("wasm32", "render-emit-ctx-wasm"),
        ("thumbv7em-none-eabihf", "render-emit-ctx-arm"),
    ] {
        let mine = d.p(&format!("mine_{}.o", legacy));
        let theirs = d.p(&format!("theirs_{}.o", legacy));
        let theirs_ll = d.p(&format!("theirs_{}.ll", legacy));
        let t = format!("--target={}", target);
        let (rc, _, err) = drive(&["-c", &t, "-o", &mine, &pd]);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(
            crate::run(&argv(&["pdlang", legacy, &pd, &theirs, &theirs_ll])),
            0
        );
        assert!(
            std::fs::read(&mine).unwrap() == std::fs::read(&theirs).unwrap(),
            "{}: object differs",
            legacy
        );
    }
}

/// `--host-block-multiple=<K>`: 1 gives the object of no flag on every target, byte for byte; 4 masks the frame
/// count (`and i32 %n, -4` in the module the pipeline receives) and moves the thumbv7em object; the render
/// commands take the flag anywhere in their argv and write the driver's object for it; a value outside 1..64's
/// powers of two is a usage error in both.
#[test]
fn host_block_multiple_masks_the_frame_count() {
    let d = Dir::new("hostmult");
    let pd = d.write("hello.pd", HELLO);
    let build = |name: &str, extra: &[&str]| -> Vec<u8> {
        let out = d.p(name);
        let mut a = vec![pd.as_str(), "-c", "-o", out.as_str()];
        a.extend_from_slice(extra);
        let (rc, _, err) = drive(&a);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", extra);
        std::fs::read(&out).unwrap()
    };
    let arm = "--target=thumbv7em-none-eabihf";
    for t in [None, Some("--target=wasm32"), Some(arm)] {
        let mut a: Vec<&str> = t.into_iter().collect();
        let plain = build("p.o", &a);
        a.push("--host-block-multiple=1");
        assert_eq!(build("k1.o", &a), plain, "{:?}", t);
    }
    assert_ne!(
        build("k4.o", &[arm, "--host-block-multiple=4"]),
        build("k1.o", &[arm])
    );
    let ll = d.p("k4.ll");
    let (rc, _, err) = drive(&[
        "-S",
        "-emit-llvm",
        "-Xclang",
        "-disable-llvm-passes",
        "--host-block-multiple=4",
        "-o",
        &ll,
        &pd,
    ]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let text = std::fs::read_to_string(&ll).unwrap();
    assert!(text.contains("%n.k = and i32 %n, -4"), "{}", text);
    let mine = build("mine.o", &[arm, "--host-block-multiple=8"]);
    let (theirs, theirs_ll) = (d.p("theirs.o"), d.p("theirs.ll"));
    assert_eq!(
        crate::run(&argv(&[
            "pdlang",
            "render-emit-ctx-arm",
            "--host-block-multiple=8",
            &pd,
            &theirs,
            &theirs_ll
        ])),
        0
    );
    assert!(mine == std::fs::read(&theirs).unwrap(), "object differs");
    for bad in ["3", "0", "128", "", "x"] {
        let f = format!("--host-block-multiple={}", bad);
        let (rc, _, err) = drive(&[&pd, "-c", "-o", &d.p("bad.o"), &f]);
        assert_ne!(rc, 0, "{}", f);
        assert!(
            err.contains(&format!("invalid value '{}' in '{}'", bad, f)),
            "{}",
            err
        );
        assert_ne!(
            crate::run(&argv(&["pdlang", "render-emit-ctx", &pd, &theirs, &f])),
            0,
            "{}",
            f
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
    // Declared after `d`, so dropped first: the directory is put back before `d` is removed, also on a panic.
    let _back = Cwd(std::env::current_dir().unwrap());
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
    assert_eq!(codes, vec![0; 5]);
    assert_eq!(
        files,
        vec!["hello.bc", "hello.ll", "hello.o", "hello.pd", "hello.s"]
    );
}

/// Every -O level and -g is accepted silently. Without -O the driver optimises at -O2
/// (docs/CLI.md); -g changes nothing.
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

/// -O0 runs no mid-end: the printed IR still has the lowering's allocas; -O2's has only `pdlang_init`'s `blocks`
/// array, which it passes to `pdlang_init_blocks` (a call it never inlines).
#[test]
fn o0_ir_keeps_allocas_and_o2_ir_has_none() {
    let d = Dir::new("olevels");
    let pd = d.write("hello.pd", HELLO);
    let (rc0, ir0, _) = drive(&["-S", "-emit-llvm", "-O0", "-o", "-", &pd]);
    let (rc2, ir2, _) = drive(&["-S", "-emit-llvm", "-O2", "-o", "-", &pd]);
    assert_eq!((rc0, rc2), (0, 0));
    assert!(ir0.contains(" = alloca "), "-O0 IR has allocas");
    let allocas: Vec<&str> = ir2
        .lines()
        .map(str::trim)
        .filter(|l| l.contains(" = alloca "))
        .collect();
    assert_eq!(allocas.len(), 1, "-O2 IR: {:?}", allocas);
    assert!(allocas[0].starts_with("%blocks = alloca "), "{:?}", allocas);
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
            "{}\nTarget: wasm32-unknown-unknown\n",
            super::version_line()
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
fn a_long_command_line_error_is_one_line_and_its_note_a_separate_fact() {
    // "more than one input file" with several long names: the whole message on its line (standard error is
    // not a terminal here), then the note, which says a fact of its own.
    let names: Vec<String> = (0..6)
        .map(|i| format!("{}{}.pd", "patch_with_a_long_name_".repeat(2), i))
        .collect();
    let args: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let (rc, out, err) = drive(&args);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let quoted: Vec<String> = names.iter().map(|n| format!("'{}'", n)).collect();
    assert_eq!(
        err,
        format!(
            "pdlang: error: more than one input file: {}\npdlang: note: pdlang compiles one patch at a time\n",
            quoted.join(", ")
        )
    );
    // A long name with no space is not cut either.
    let path = format!("/nonexistent/{}/missing.pd", "d".repeat(260));
    let (rc, _, err) = drive(&[&path]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        format!("pdlang: error: no such file or directory: '{}'\n", path)
    );
}

#[test]
fn an_unknown_flag_names_the_closest_known_flag() {
    let near = [
        ("--host-recieve=x", Some("--host-receive=")),
        ("--host-recieve", Some("--host-receive=")),
        ("-ffast-mat", Some("-ffast-math")),
        ("--noise-sed", Some("--noise-seed")),
        ("-fcompatt=hvcc", Some("-fcompat=")),
        ("--sample-rate", Some("--max-sample-rate")),
        ("--Version", Some("--version")),
        // Far from every flag: no guess.
        ("--block-size", None),
        ("--frobnicate", None),
        ("-xyz", None),
    ];
    for (typed, want) in near {
        assert_eq!(opts::suggestion(typed), want, "{}", typed);
    }
    let (rc, _, err) = drive(&["--host-recieve", "x", "a.pd"]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        "pdlang: error: unknown argument: '--host-recieve'\npdlang: note: did you mean '--host-receive'?\n"
    );
}

#[test]
fn an_output_in_a_missing_directory_and_two_outputs_with_one_name_are_refused_before_writing() {
    // Short relative names keep every message on one line (a long absolute path would be cut).
    let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dir::new("destinations");
    d.write("hello.pd", HELLO);
    // Declared after `d`, so dropped first: the directory is put back before `d` is removed, also when an assertion
    // below fails (a test left in a removed directory fails every later test that reads the working directory).
    let _back = Cwd(std::env::current_dir().unwrap());
    std::env::set_current_dir(&d.0).unwrap();
    let before = d.files();

    let (rc, out, err) = drive(&["hello.pd", "-o", "no_such_dir/hello.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert_eq!(
        err,
        "hello.pd: error: cannot write 'no_such_dir/hello.o': the directory 'no_such_dir' does not exist \
         [emit]\n"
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
        "hello.pd: error: the output and the header would both be written to 'same.o' [emit]\n"
    );
    let (rc, _, err) = drive(&["hello.pd", "-o", "same.o", "-MD", "-MF", "same.o"]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        "hello.pd: error: the output and the dependency file would both be written to 'same.o' [emit]\n"
    );
    let after = d.files();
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
    assert!(h.contains("#define PDLANG_BLOCKS_ABI 2\n"), "{}", h);
    assert!(h.contains("#define PDLANG_NUM_BLOCKS 3\n"), "{}", h);
    // no C externals: a heap of 0
    assert!(h.contains("#define PDLANG_HEAP_SIZE 0\n"), "{}", h);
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
    // The defines come after the shared header, which declares the block table's type and calls.
    assert!(h.find("#include \"pdlang.h\"").unwrap() < h.find("PDLANG_BLOCKS_ABI").unwrap());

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
        "pdlang_heap_size",
        "pdlang_heap_stats",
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
    // The prefixed entry points are listed under their names; the host hook is listed, unprefixed, and declared by
    // pdlang.h only.
    assert!(listed(&h, "foo_pdlang_process"), "{}", h);
    assert!(listed(&h, "pdlang_host_print"), "{}", h);
    assert!(
        decls.iter().all(|l| !l.contains("pdlang_host_print(")),
        "{}",
        h
    );
    assert!(!h.contains("foo_pdlang_host_print"), "{}", h);
    // The declarations are C's, in one extern "C" block.
    assert_eq!(h.matches("extern \"C\" {").count(), 1, "{}", h);
}

/// Whether the per-patch header `h` lists `name` in one of its name lists (the entry points the object
/// defines, the hooks and maths functions the host must define).
fn listed(h: &str, name: &str) -> bool {
    h.contains(&format!("\n *   {}\n", name))
}

/// The default (no `--symbol-prefix`): the header lists the base names and declares nothing itself (pdlang.h
/// declares them).
#[test]
fn no_symbol_prefix_header_uses_base_names() {
    let d = Dir::new("symprefix_default");
    let pd = d.write("p.pd", PRINTS_PATCH);
    let (rc, _, err) = drive(&["-emit-header", &pd, "-o", &d.p("p.o")]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    assert!(listed(&h, "pdlang_init"), "{}", h);
    assert!(listed(&h, "pdlang_process"), "{}", h);
    assert!(listed(&h, "pdlang_host_print"), "{}", h);
    assert!(!h.contains(");"), "a declaration\n{}", h);
    assert!(!h.contains("extern \"C\""), "{}", h);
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
        format!(
            "{}:2:14: error: unknown object class 'oscc~' [unknown-class]",
            pd
        )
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
    // `pd~` is a class pdlang knows and does not lower, in every mode.
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 pd~;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("c03_expr.pd", src);
    let pd = "c03_expr.pd";
    let (rc, out, err) = drive_in(&d, &[pd, "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "{}:3:14: error: unsupported object class 'pd~': pdlang does not lower it yet \
             [unsupported-class]",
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
                "l.pd:3:14: error: unsupported object class '{}': pdlang does not lower it yet \
                 [unsupported-class]",
                class
            )
        );
        assert!(err.contains("object 1 at canvas position (30, 70)"));
        assert!(!d.files().contains(&"y.o".to_string()));
    }
}

/// `crates/pdlang-control/testdata/extpath/fixtures`: descriptors of classes no library defines (`pfx<shape>`), one per
/// shape of class the lowering builds. The loaded classes are the process's: no test of this binary relies on a `pfx`
/// class being unknown in the pd modes.
fn fixtures() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/pdlang-control/testdata/extpath/fixtures")
        .to_string_lossy()
        .to_string()
}

/// `--ext-path=<fixtures>`.
fn fixture_path() -> String {
    format!("--ext-path={}", fixtures())
}

/// `osc~ 440` into `<text>`, its outlet 0 into the left `dac~` inlet and outlet `second` into the right one.
fn sig_ext_patch(text: &str, second: usize) -> String {
    format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 {} 2 1;\n", text, second)
}

/// A class loaded from `--ext-path` with a signal let is a unit in the pd modes, with its creation arguments or with
/// none: plain signal lets (`pfxdelta~`), an `A_GIMME` constructor (`pfxwrap~`), two signal outlets (`pfxzerox~`, one
/// into each `dac~` inlet), inlet scalars from the creation arguments (`pfxmax~`, `pfxclip~`, `pfxdown~` with its lower
/// bound), a float method on the main inlet (`pfxdrive~`, which also has an inlet scalar) and a converter's control
/// outlet nothing reads (`pfxms~`). hvcc mode has no C externals: the class is unknown there, with the text an unknown
/// class always had.
#[test]
fn a_loaded_signal_unit_compiles_in_the_pd_modes_and_is_unknown_in_hvcc_mode() {
    let ext = fixture_path();
    for (class, boxes, second) in [
        ("pfxdelta~", &["pfxdelta~", "pfxdelta~ 3"][..], 0),
        ("pfxwrap~", &["pfxwrap~", "pfxwrap~ 5 2 0"][..], 0),
        (
            "pfxzerox~",
            &["pfxzerox~", "pfxzerox~ 0.5", "pfxzerox~ -2"][..],
            1,
        ),
        ("pfxmax~", &["pfxmax~", "pfxmax~ 5"][..], 0),
        ("pfxclip~", &["pfxclip~", "pfxclip~ -1 1"][..], 0),
        ("pfxdown~", &["pfxdown~", "pfxdown~ 4", "pfxdown~ 0"][..], 0),
        ("pfxdrive~", &["pfxdrive~", "pfxdrive~ 3"][..], 0),
        ("pfxms~", &["pfxms~"][..], 0),
    ] {
        for text in boxes {
            let d = Dir::new("ext_loaded_unit");
            d.write("l.pd", &sig_ext_patch(text, second));
            for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
                let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", mode, &ext]);
                assert_eq!((rc, err.as_str()), (0, ""), "{} mode {}", text, mode);
            }
            let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc", &ext]);
            assert_eq!(rc, 1, "{}", text);
            assert!(out.is_empty());
            assert!(
                err.starts_with(&format!(
                    "l.pd:3:14: error: unknown object class '{}' [unknown-class]\n#X obj 30 70 {};\n             ^\n",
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
    // the full text in hvcc mode, which reads no descriptor
    let d = Dir::new("ext_loaded_unit_text");
    d.write("l.pd", &sig_ext_patch("pfxdelta~", 0));
    let (_, _, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
    assert_eq!(
        err,
        "l.pd:3:14: error: unknown object class 'pfxdelta~' [unknown-class]\n#X obj 30 70 pfxdelta~;\n             ^\nl.pd:3:14: note: object 1 at canvas position (30, 70)\n"
    );
}

/// A loaded unit wider than two lets compiles in the pd modes with every let connected: four signal inlets
/// (`pfxcres~`, `osc~` into each) and four signal outlets (`pfxcsvf~`: outlets 0 and 1 into the `dac~`, 2 and 3 through
/// a `+~` into its left inlet). hvcc mode has no C externals: the class is unknown there.
#[test]
fn a_loaded_unit_of_four_signal_inlets_or_outlets_compiles_in_the_pd_modes_with_every_let_wired() {
    let ext = fixture_path();
    let head = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n";
    let res = |text: &str| {
        format!(
            "{}#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n\
             #X connect 0 0 1 2;\n#X connect 0 0 1 3;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
            head, text
        )
    };
    let svf = |text: &str| {
        format!(
            "{}#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X obj 130 90 +~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 1 1 2 1;\n#X connect 1 2 3 0;\n#X connect 1 3 3 1;\n#X connect 3 0 2 0;\n",
            head, text
        )
    };
    for (class, src) in [
        ("pfxcres~", res("pfxcres~")),
        ("pfxcres~", res("pfxcres~ 1 100 0.5")),
        ("pfxcsvf~", svf("pfxcsvf~")),
        ("pfxcsvf~", svf("pfxcsvf~ 100 0.5")),
    ] {
        let d = Dir::new("ext_loaded_wide_unit");
        d.write("l.pd", &src);
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", mode, &ext]);
            assert_eq!((rc, err.as_str()), (0, ""), "{} mode {}", src, mode);
            assert!(d.files().contains(&"x.o".to_string()));
        }
        let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc", &ext]);
        assert_eq!(rc, 1, "{}", src);
        assert!(
            err.starts_with(&format!(
                "l.pd:3:14: error: unknown object class '{}'",
                class
            )),
            "{}",
            err
        );
    }
}

/// A float into the main inlet of a unit with a float method (`pfxdrive~`, `pfxms~`) would call that method, which is not
/// lowered: the driver refuses the connection in the pd modes naming the class, as it does for an edge out of a
/// converter's control outlet.
#[test]
fn a_message_into_the_main_inlet_of_a_float_method_class_is_refused_with_the_class_named() {
    let ext = fixture_path();
    for class in ["pfxdrive~", "pfxms~"] {
        let d = Dir::new("ext_float_method_msg");
        let src = format!("#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X msg 30 50 0.5;\n#X obj 30 70 {};\n#X obj 30 110 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 0 0 3 1;\n", class);
        d.write("m.pd", &src);
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, out, err) = drive_in(&d, &["m.pd", "-o", "x.o", mode, &ext]);
            assert_eq!(rc, 1, "{} {}", class, mode);
            assert!(out.is_empty());
            assert!(
                err.contains(&format!("into `{}` (object 2) inlet 0", class)),
                "{}",
                err
            );
            assert!(err.contains("float method"), "{}", err);
            assert!(err.contains("lowered yet"), "{}", err);
            assert!(!d.files().contains(&"x.o".to_string()));
        }
    }
}

/// A message that is not a float into a signal inlet of a lowered external past the first (a method call goes to the
/// main inlet) is refused naming the class and pointing at the message box's connection.
#[test]
fn a_method_message_into_a_lowered_external_is_refused_with_the_class_named() {
    let d = Dir::new("ext_method");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 noise~;\n#X msg 30 50 saturation 3;\n#X obj 30 70 bob~;\n#X obj 30 110 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
    d.write("m.pd", src);
    let (rc, out, err) = drive_in(&d, &["m.pd", "-o", "x.o"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    // the driver wraps a long message onto a note line
    assert!(err.contains("into `bob~` (object 2) inlet 1"), "{}", err);
    assert!(
        err.contains("a signal inlet of a C external past"),
        "{}",
        err
    );
    assert!(err.contains("[external-method]"), "{}", err);
    assert!(!d.files().contains(&"x.o".to_string()));
}

/// `expr~` in hvcc mode. The default (pdlang) mode and
/// libpd mode lower it too (vanilla Pd's x_vexp semantics), and refuse a `$f1` control inlet of it (Pd does not create
/// the box) by name.
#[test]
fn expr_tilde_lowers_in_the_pd_modes_and_refuses_a_control_inlet_by_name() {
    let d = Dir::new("sigexpr137");
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 expr~ \\$v1*2;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("e.pd", src);
    let ctl = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 expr~ \\$f1*\\$v2;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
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
            err.contains("`$f1` / `$i1` in an `expr~` is refused: vanilla Pd posts"),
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
        "c06_sig2ctl.pd:5:1: error: signal outlet 0 of [osc~] (object 0) is connected to a control inlet of [print c06] (object 1) \
         [signal-into-control]"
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
    // In hvcc mode a refusal the lowering gave before is unchanged (the pd modes drop this connect
    // with a warning: `a_bad_connection_is_dropped_with_a_warning...`); a bad connect nothing refused before (hvcc
    // fails on it: crates/pdlang-front/testdata/badconn) is refused, pointing at its connect record.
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
            "{}:4:1: error: dac~ (object 1) has 2 inlet(s) but object 0 connects to inlet 5 [bad-connection]",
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
             patch [bad-connection]",
            pd
        )
    );
    assert_eq!(lines[1], "#X connect 0 3 1 1;");
    assert!(d.files().iter().all(|f| f != "x.o"));
}

/// In the pd modes (the default `pdlang` included) a `#X connect` to a missing box, outlet or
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
        // Each is at its record, echoed with a caret.
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(&lines[1..3], &["#X connect 0 0 6 0;", "^"], "{}", err);
        // The whole message on its line: no `note:` continues it.
        assert!(!err.contains(": note: "), "{}", err);
        let g = with("c06_good.pd", "good.o");
        let (rc, _, err) = drive_in(&d, &g.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((rc, err.as_str()), (0, ""));
        let rd = |n: &str| std::fs::read(d.0.join(n)).unwrap();
        assert_eq!(rd("bad.o"), rd("good.o"), "{:?}: same object", mode);
    }
}

/// In the pd modes a `#X connect` repeating an earlier one is dropped, as vanilla Pd drops it,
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
            "{}:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n",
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
            "{}:5:1: error: record 5 is cut off: it is not terminated by ';' and `#X connect` needs 4 integer fields \
             [unterminated-record]",
            pd
        )
    );
    assert_eq!(lines[1], "#X connect 0 0 1");
    assert!(err.contains("note: add the missing fields and the closing ';'"));
    assert!(!err.contains("PARSE FAILED"));
    assert_eq!(d.files(), vec!["c01_trunc.pd"]);
}

#[test]
fn a_long_diagnostic_is_one_line_and_each_note_a_separate_fact() {
    let d = Dir::new("long");
    let class = "q".repeat(450);
    d.write("long.pd", &patch_with(&class));
    let (rc, _, err) = drive_in(&d, &["long.pd", "-o", "x.o"]);
    assert_eq!(rc, 1);
    let lines: Vec<&str> = err.lines().collect();
    // The whole message on its line, then the echoed source line (cut) and its caret.
    assert!(
        lines[0].starts_with(&format!(
            "long.pd:2:14: error: unknown object class '{}'",
            class
        )),
        "{}",
        err
    );
    assert_eq!(lines[2], format!("{}^", " ".repeat(13)));
    // Every later line is a note that starts a fact of its own: none starts mid-sentence (lower case after a cut
    // message, or a `q` run of the class name).
    for l in &lines[3..] {
        let (_, text) = l
            .split_once(": note: ")
            .unwrap_or_else(|| panic!("{}", err));
        assert!(!text.starts_with('q'), "{}", err);
    }
    // The text and JSON forms hold the same message (the text's ends with the code).
    let (_, _, json) = drive_in(&d, &["long.pd", "-o", "x.o", "-fdiagnostics-format=json"]);
    let msg = lines[0].split_once(": error: ").unwrap().1;
    let msg = msg.strip_suffix(" [unknown-class]").unwrap_or(msg);
    assert!(
        json.contains(&format!("\"message\":\"{}\"", msg)),
        "{}",
        json
    );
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

/// A patch with an `adc~` defines `pdlang_process_in` and `pdlang_num_inputs`, and `pdlang_process` too (on
/// silence); pdlang.h declares `pdlang_process_in` with its input and output channel-pointer arrays.
#[test]
fn emit_header_declares_the_channel_pointer_process_in() {
    let d = Dir::new("header_in");
    let pd = d.write(
        "thru.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 adc~;\n#X obj 10 50 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n",
    );
    let o = d.p("thru.o");
    let (rc, out, err) = drive(&["-emit-header", &pd, "-o", &o]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    let h = std::fs::read_to_string(d.p("thru.h")).unwrap();
    assert!(listed(&h, "pdlang_process_in"), "{}", h);
    assert!(listed(&h, "pdlang_num_inputs"), "{}", h);
    assert!(listed(&h, "pdlang_process"), "{}", h);
    assert!(header::shared().contains(
        "void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);"
    ));
    assert!(header::shared().contains("int32_t pdlang_num_inputs(void);"));
}

/// `-fhost-gui`: the object defines `pdlang_box_count` and `pdlang_box_info` and its header lists them (declared
/// under `--symbol-prefix`); without the flag neither is listed. `-fhost-gui -fcompat=hvcc` (either order) is
/// refused with docs/DESIGN-host-gui.md section 1's text, exit 1, and writes no file.
#[test]
fn host_gui_defines_the_box_table_entry_points() {
    let d = Dir::new("host_gui");
    let pd = d.write(
        "phg_hdr.pd",
        "#N canvas 0 0 450 300 12;\n#X floatatom 10 10 5 0 0 0 - - - 0;\n#X msg 10 40 1;\n#X obj 100 10 osc~ 440;\n#X obj 100 40 dac~;\n#X connect 2 0 3 0;\n",
    );
    let o = d.p("gui.o");
    let (rc, out, err) = drive(&["-fhost-gui", "-emit-header", &pd, "-o", &o]);
    assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""));
    let h = std::fs::read_to_string(d.p("gui.h")).unwrap();
    assert!(
        listed(&h, "pdlang_box_count") && listed(&h, "pdlang_box_info"),
        "{}",
        h
    );
    let o = d.p("pre.o");
    let (rc, _, err) = drive(&[
        "-fhost-gui",
        "--symbol-prefix=foo_",
        "-emit-header",
        &pd,
        "-o",
        &o,
    ]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let h = std::fs::read_to_string(d.p("pre.h")).unwrap();
    assert!(
        h.contains("int32_t foo_pdlang_box_info(int32_t index, pdlang_box_info_t *info);"),
        "{}",
        h
    );
    let o = d.p("plain.o");
    let (rc, _, _) = drive(&["-emit-header", &pd, "-o", &o]);
    assert_eq!(rc, 0);
    let h = std::fs::read_to_string(d.p("plain.h")).unwrap();
    assert!(!h.contains("pdlang_box_"), "{}", h);
    let want = "pdlang: error: '-fhost-gui' is not supported with '-fcompat=hvcc': hvcc mode builds its GUIs \
                from libs/pd abstractions and has no click model\n";
    for (i, a) in [
        ["-fhost-gui", "-fcompat=hvcc"],
        ["-fcompat=hvcc", "-fhost-gui"],
    ]
    .iter()
    .enumerate()
    {
        let o = d.p(&format!("hv{}.o", i));
        let (rc, out, err) = drive(&[a[0], a[1], "-emit-header", &pd, "-o", &o]);
        assert_eq!((rc, out.as_str(), err.as_str()), (1, "", want));
        assert!(!std::path::Path::new(&o).exists());
        assert!(!std::path::Path::new(&d.p(&format!("hv{}.h", i))).exists());
    }
}

/// `-fhost-gui`: a listed box the build does not lower (a symbolatom with a send and a receive name) is a
/// `host-gui-box` warning naming its id, in libpd and pdlang mode, beside a floatatom that works (no warning);
/// `-Werror=host-gui-box` makes it an error (exit 1, no output file). Without the flag no such warning.
#[test]
fn host_gui_warns_of_a_listed_box_it_does_not_lower() {
    let d = Dir::new("host_gui_dead");
    d.write(
        "phg_dead.pd",
        "#N canvas 0 0 900 700 10;\n#X symbolatom 20 20 10 0 0 0 - symr syms 0;\n\
         #X floatatom 200 20 5 0 0 0 - - - 0;\n#X obj 200 50 print F;\n#X connect 1 0 2 0;\n",
    );
    let want = "phg_dead.pd: warning: `symbolatom` (object 0): listed box 0 (id `0`) takes no user action from the \
                host (`pdlang_gui_input` on it answers 0) and never reports its displayed value (`pdlang_host_gui` \
                is never called for it): pdlang does not lower this form of the box in this build \
                [-Whost-gui-box]";
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "-fhost-gui", "phg_dead.pd", "-o", "w.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        let named: Vec<String> = joined(&err)
            .into_iter()
            .filter(|l| l.contains("host-gui-box"))
            .collect();
        assert_eq!(named, vec![want.to_string()], "{}", mode);
        let (rc, _, err) = drive_in(
            &d,
            &[
                mode,
                "-fhost-gui",
                "-Werror=host-gui-box",
                "phg_dead.pd",
                "-o",
                "e.o",
            ],
        );
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        let as_error = want
            .replace(": warning: ", ": error: ")
            .replace("[-Whost-gui-box]", "[-Werror,-Whost-gui-box]");
        assert!(joined(&err).contains(&as_error), "{}: {}", mode, err);
        assert!(!d.0.join("e.o").exists(), "{}", mode);
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "-Werror=host-gui-box", "phg_dead.pd", "-o", "p.o"],
        );
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(!err.contains("host-gui-box"), "{}: {}", mode, err);
    }
}

/// A canvas GUI method sent to a sub-patch's name (`; pd-sub vis 0`) is the `canvas-gui-method` warning at the
/// message box, in libpd and pdlang mode; `-Wno-canvas-gui-method` hides it and `-Werror=canvas-gui-method` makes it
/// an error (exit 1, no output file). hvcc mode reads no canvas name: no warning.
#[test]
fn a_canvas_gui_method_is_a_named_warning() {
    let d = Dir::new("canvas_gui");
    d.write(
        "pcg_vis.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-sub vis 0;\n\
         #N canvas 0 22 450 300 sub 0;\n#X obj 20 20 f 1;\n#X restore 20 80 pd sub;\n#X obj 20 110 osc~ 440;\n\
         #X obj 20 140 dac~;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n",
    );
    let want = "pcg_vis.pd:3:14: warning: `msg` (object 1): `vis` to the canvas name `pd-sub` dropped: a canvas's GUI \
                method, which changes only the canvas's window or saved state, and a headless device has no window \
                [-Wcanvas-gui-method]";
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "pcg_vis.pd", "-o", "w.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        let named: Vec<String> = joined(&err)
            .into_iter()
            .filter(|l| l.contains("canvas-gui-method"))
            .collect();
        assert_eq!(named, vec![want.to_string()], "{}", mode);
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "-Wno-canvas-gui-method", "pcg_vis.pd", "-o", "n.o"],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "-Werror=canvas-gui-method", "pcg_vis.pd", "-o", "e.o"],
        );
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        let as_error = want
            .replace(": warning: ", ": error: ")
            .replace("[-Wcanvas-gui-method]", "[-Werror,-Wcanvas-gui-method]");
        assert!(joined(&err).contains(&as_error), "{}: {}", mode, err);
        assert!(!d.0.join("e.o").exists(), "{}", mode);
    }
    let (rc, _, err) = drive_in(&d, &["-fcompat=hvcc", "pcg_vis.pd", "-o", "h.o"]);
    assert_eq!(rc, 0, "{}", err);
    assert!(!err.contains("canvas-gui-method"), "{}", err);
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
    assert!(h.contains("\n#include \"pdlang.h\"\n"));
    // Every ctx module defines every entry point of pdlang.h, a patch without messages, parameters, input or
    // delay lines too (its stubs), in the shared header's order.
    let always = [
        "pdlang_ctx_size",
        "pdlang_ctx_max_sr",
        "pdlang_init",
        "pdlang_init_blocks",
        "pdlang_heap_size",
        "pdlang_heap_stats",
        "pdlang_process",
        "pdlang_num_inputs",
        "pdlang_process_in",
        "pdlang_send",
        "pdlang_param_info",
        "pdlang_block_info",
    ];
    let list = format!(
        "/* The object defines these entry points of pdlang.h: the host calls them.\n{} */\n",
        always.map(|n| format!(" *   {}\n", n)).concat()
    );
    assert!(h.contains(&list), "{}", h);
    assert_eq!(header::always_defined(), always);
    for absent in ["pdlang_send_message", "pdlang_host_print"] {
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
    assert!(h.find("#include \"pdlang.h\"") < h.find("PDLANG_NO_TARGET_CHECK"));
    assert!(h.find("PDLANG_NO_TARGET_CHECK") < h.find("#endif /* PDLANG_P_H */"));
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
            assert!(
                h.contains(&header::target_check(triple)),
                "{:?}:\n{}",
                args,
                h
            );
        }
    }
}

/// An `[osc~ <hz>] -> [outlet~]` abstraction at `<d>/<sub>/pinc_v.pd`; its path.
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

/// `-I <dir>` and `-I<dir>` add abstraction folders; `-MD` lists the file found through
/// them; a missing dir is ignored; with two dirs holding the same name hvcc mode takes the last, the pd modes
/// the first (measured with the pinned hvcc and libpd).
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

/// `-I` parses in both spellings, repeatable, in order; `--help` lists it.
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
/// optimised IR (scalar or vector: the host's sample loop vectorises), and, as lowered (`-O0`), the same IR
/// otherwise (optimised, `nnan` may change the vectoriser's and unroller's choices); `-fno-fast-math` after it
/// gives the default IR.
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
    let minmax = |t: &str| calls(t, " @llvm.maxnum.") + calls(t, " @llvm.minnum.");
    let minmax_calls = |t: &str| {
        t.lines()
            .filter(|l| {
                l.contains("call ") && (l.contains("@llvm.maxnum.") || l.contains("@llvm.minnum."))
            })
            .count()
    };
    assert_eq!(calls(&off, "nnan"), 0, "{}", off);
    assert!(
        minmax(&off) >= 4,
        "max~, min~, clip~: {} calls\n{}",
        minmax(&off),
        off
    );
    let off0 = ir(&["-O0"]);
    for flag in ["-ffast-math", "-ffinite-math-only"] {
        let on = ir(&[flag]);
        assert!(minmax_calls(&on) >= 4, "{}: {}", flag, on);
        assert_eq!(
            calls(&on, "call nnan "),
            minmax_calls(&on),
            "{}: {}",
            flag,
            on
        );
        let on0 = ir(&["-O0", flag]);
        assert_eq!(
            calls(&on0, "call nnan float @llvm.m"),
            minmax_calls(&on0),
            "{}: {}",
            flag,
            on0
        );
        assert_eq!(
            on0.replace("call nnan float", "call float"),
            off0,
            "{}",
            flag
        );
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
        assert!(h.find(" *   pdlang_process\n").unwrap() < at, "{}", h);
        let block: Vec<&str> = h[at..]
            .lines()
            .skip(1)
            .take_while(|l| *l != " */")
            .collect();
        let names: Vec<String> = imports
            .iter()
            .map(|p| format!(" *   {}", p.split(['(', ' ']).nth(1).unwrap()))
            .collect();
        assert_eq!(block, names, "{}: {}", mode, h);
        // pdlang.h declares each with its libm prototype.
        for p in imports {
            assert!(header::shared().contains(&format!("\n{}\n", p)), "{}", p);
        }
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

/// A mixed class loaded from `--ext-path`, a unit with no signal outlet whose `bang` the queue calls (`pfxavg~`), and
/// one with a clock the queue runs (`pfxpeakamp~`), compile in the pd modes.
#[test]
fn a_loaded_mixed_class_with_and_without_a_clock_compiles_in_the_pd_modes() {
    let d = Dir::new("ext_avg");
    let ext = fixture_path();
    for obj in [
        "pfxavg~",
        "pfxpeakamp~ 10",
        "pfxpeakamp~",
        "pfxpeakamp~ 1 2",
    ] {
        let pd = d.write("p.pd", &ext_patch(obj));
        for mode in ["libpd", "pdlang"] {
            let (rc, out, err) =
                drive(&[&format!("-fcompat={}", mode), &ext, &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
            assert!(out.is_empty(), "{}", out);
        }
    }
}

#[test]
fn an_external_with_a_creation_argument_pd_refuses_names_the_arguments() {
    let d = Dir::new("ext_args");
    let pd = d.write("p.pd", &ext_patch("pfxpeakamp~ foo"));
    let (rc, _, err) = drive(&[
        "-fcompat=libpd",
        "-fdiagnostics-format=json",
        &fixture_path(),
        &pd,
        "-o",
        &d.p("x.o"),
    ]);
    assert_eq!(rc, 1);
    assert!(
        err.contains(
            "bad arguments for object `pfxpeakamp~ foo`: argument 0 (`foo`) is a symbol, A_DEFFLOAT takes a float; the \
             creation types are (A_DEFFLOAT)"
        ),
        "{}",
        err
    );
    // Arguments past the last type are dropped by Pd: the box is created
    // (`a_loaded_mixed_class_with_and_without_a_clock_compiles_in_the_pd_modes`).
}

#[test]
fn an_external_class_is_still_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_hvcc");
    let ext = fixture_path();
    for (obj, class) in [("pfxavg~", "pfxavg~"), ("pfxpeakamp~ 10", "pfxpeakamp~")] {
        let pd = d.write("p.pd", &ext_patch(obj));
        let (rc, out, err) = drive(&["-fcompat=hvcc", &ext, &pd, "-o", &d.p("x.o")]);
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

/// The control classes loaded from `--ext-path`, each box with its creation arguments or with none: a float method
/// (`pfxacos`), a list method and two outlets (`pfxmean`, `pfxmaximum`), forwarding inlets (`pfxaccum`), an `A_GIMME`
/// constructor and three outlets (`pfxpeak`), float inlets that are writes into the object (`pfxsplit`), an outlet of
/// a list of two floats (`pfxline`) and an untyped one of one atom with a heap (`pfxscale`).
const LOADED_CONTROL_CLASSES: [(&str, &[&str]); 8] = [
    ("pfxacos", &["pfxacos", "pfxacos 0.5"]),
    ("pfxmean", &["pfxmean", "pfxmean 5"]),
    (
        "pfxmaximum",
        &["pfxmaximum", "pfxmaximum 3", "pfxmaximum -2"],
    ),
    ("pfxaccum", &["pfxaccum", "pfxaccum 1"]),
    (
        "pfxpeak",
        &["pfxpeak", "pfxpeak 5", "pfxpeak -3", "pfxpeak 3 4"],
    ),
    (
        "pfxsplit",
        &["pfxsplit", "pfxsplit 5", "pfxsplit 2 5", "pfxsplit 5 2"],
    ),
    (
        "pfxline",
        &["pfxline", "pfxline 10 20", "pfxline 10 20 1.5 5"],
    ),
    ("pfxscale", &["pfxscale", "pfxscale 0 1 0 10"]),
];

/// The pd modes lower each loaded control class (its outlet 0 wired) through the run-time queue.
#[test]
fn the_loaded_control_classes_compile_in_the_pd_modes() {
    let d = Dir::new("ext_control_loaded");
    let ext = fixture_path();
    for (_, boxes) in LOADED_CONTROL_CLASSES {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for mode in ["libpd", "pdlang"] {
                let (rc, out, err) =
                    drive(&[&format!("-fcompat={}", mode), &ext, &pd, "-o", &d.p("x.o")]);
                assert_eq!(rc, 0, "{} {}: {}", mode, obj, err);
                assert!(out.is_empty(), "{}", out);
            }
        }
    }
}

/// hvcc mode has no C externals: each loaded control class is an unknown class there, `--ext-path` or not.
#[test]
fn the_loaded_control_classes_are_unknown_in_hvcc_mode() {
    let d = Dir::new("ext_control_loaded_hvcc");
    let ext = fixture_path();
    for (class, boxes) in LOADED_CONTROL_CLASSES {
        for obj in boxes {
            let pd = d.write("p.pd", &control_ext_patch(obj));
            for args in [vec!["-fcompat=hvcc", ext.as_str()], vec!["-fcompat=hvcc"]] {
                let mut a = args.clone();
                let o = d.p("x.o");
                a.extend([pd.as_str(), "-o", o.as_str()]);
                let (rc, out, err) = drive(&a);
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
}

/// A list of two floats into `pfxaccum` (forwarding inlets, a float method, no list method) is refused by name; into
/// `pfxmean` (a list method) a list of three floats compiles.
#[test]
fn a_list_of_two_floats_into_a_float_method_class_is_refused_by_name_and_a_list_of_three_into_a_list_method_compiles(
) {
    let d = Dir::new("ext_control_list");
    let ext = fixture_path();
    let patch = |obj: &str, msg: &str| {
        control_ext_patch(obj).replace("#X msg 30 150 1.5;", &format!("#X msg 30 150 {};", msg))
    };
    let pd = d.write("p.pd", &patch("pfxaccum", "1 2"));
    for mode in ["libpd", "pdlang"] {
        let (rc, _, err) = drive(&[&format!("-fcompat={}", mode), &ext, &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1, "{}", mode);
        assert!(err.contains("`pfxaccum`"), "{}: {}", mode, err);
    }
    let pd = d.write("p.pd", &patch("pfxmean", "1 2 3"));
    for mode in ["libpd", "pdlang"] {
        let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &ext, &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(out.is_empty(), "{}", out);
    }
}

/// A float into a right inlet compiles in the pd modes: a float inlet of a control class (`pfxmaximum`'s, both of
/// `pfxsplit`'s: a write into the object), a forwarding inlet (`pfxaccum`'s `ft1` and `ft2`) and a signal inlet of a unit
/// (`pfxdrive~`'s drive, its constant signal). hvcc mode refuses the box as an unknown class.
#[test]
fn a_float_into_a_right_inlet_compiles_in_the_pd_modes_and_hvcc_mode_refuses_the_box() {
    let d = Dir::new("ext_control_right_inlet");
    let ext = fixture_path();
    for (obj, inlet) in [
        ("pfxmaximum 3", 1),
        ("pfxsplit 1 5", 1),
        ("pfxsplit 1 5", 2),
        ("pfxaccum", 1),
        ("pfxaccum", 2),
    ] {
        let patch = control_ext_patch(obj).replace(
            "#X connect 3 0 4 0;",
            &format!("#X connect 3 0 4 {};", inlet),
        );
        let pd = d.write("p.pd", &patch);
        for mode in ["libpd", "pdlang"] {
            let (rc, out, err) =
                drive(&[&format!("-fcompat={}", mode), &ext, &pd, "-o", &d.p("x.o")]);
            assert_eq!(rc, 0, "{} {} {}: {}", mode, obj, inlet, err);
            assert!(out.is_empty(), "{}", out);
        }
        let (rc, _, err) = drive(&["-fcompat=hvcc", &ext, &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1, "{}", obj);
        assert!(err.contains("unknown object class"), "{}", err);
    }
    // `osc~ -> [pfxdrive~ 2] -> dac~` with `[loadbang] -> [0.5(` into the drive inlet
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 pfxdrive~ 2;\n#X obj 30 110 dac~;\n\
               #X obj 130 10 loadbang;\n#X msg 130 40 0.5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n\
               #X connect 3 0 4 0;\n#X connect 4 0 1 1;\n";
    let pd = d.write("s.pd", src);
    for mode in ["libpd", "pdlang"] {
        let (rc, out, err) = drive(&[&format!("-fcompat={}", mode), &ext, &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(out.is_empty(), "{}", out);
    }
    let (rc, _, err) = drive(&["-fcompat=hvcc", &ext, &pd, "-o", &d.p("x.o")]);
    assert_eq!(rc, 1);
    assert!(err.contains("unknown object class 'pfxdrive~'"), "{}", err);
}

/// A list of 256 floats (the externals runtime's call buffer) from a message box into a loaded control class with a list method
/// (`pfxmaximum`) compiles in the pd modes; one of 257 is refused at build time naming the class and the cap: a
/// control class's list never reaches the runtime truncated.
#[test]
fn a_list_of_256_floats_into_a_loaded_control_class_compiles_and_257_is_refused() {
    let d = Dir::new("ext_control_list_cap");
    let ext = fixture_path();
    let list = |n: usize| (1..=n).map(|k| k.to_string()).collect::<Vec<_>>().join(" ");
    let class = "pfxmaximum";
    for mode in ["libpd", "pdlang"] {
        let patch = |n: usize| {
            control_ext_patch(class).replace("msg 30 150 1.5", &format!("msg 30 150 {}", list(n)))
        };
        let fc = format!("-fcompat={}", mode);
        let pd = d.write("p.pd", &patch(256));
        let (rc, out, err) = drive(&[&fc, &ext, &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 0, "{} {}: {}", mode, class, err);
        assert!(out.is_empty(), "{}", out);
        let pd = d.write("p.pd", &patch(257));
        let (rc, _, err) = drive(&[&fc, &ext, &pd, "-o", &d.p("x.o")]);
        assert_eq!(rc, 1, "{} {}", mode, class);
        assert!(
            err.contains(&format!("`{}`", class))
                && err.contains("a message of more than 256 floats"),
            "{}",
            err
        );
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

/// The whole per-patch header of `examples/host-c/tone.pd` but its target check: it includes pdlang.h, has the
/// block-size macros and lists what the object defines and calls, and declares nothing itself.
const TONE_HEADER: [&str; 2] = [
    "/* C interface of the object compiled from tone.pd.
 * Generated by pdlang VERSION; the contract is docs/STATE-ABI.md. Do not edit. */
#ifndef PDLANG_TONE_H
#define PDLANG_TONE_H

/* The ctx ABI every object shares: its types, entry points and host hooks, and PDLANG_CTX_ABI
 * (compile with -I <pdlang>/include). */
#include \"pdlang.h\"

",
    "/* The block table at compile time, for a host that places the blocks statically: PDLANG_NUM_BLOCKS
 * blocks, block i PDLANG_BLOCK_<i>_SIZE bytes (the sizes pdlang_block_info returns), and PDLANG_HEAP_SIZE
 * bytes, the least heap pdlang_init_blocks takes (the value of pdlang_heap_size, 0 for a patch whose
 * boxes allocate nothing). PDLANG_BLOCKS_ABI is the version of these macros and of pdlang_init_blocks, raised when
 * either changes. */
#define PDLANG_BLOCKS_ABI 2
#define PDLANG_NUM_BLOCKS 1
#define PDLANG_BLOCK_0_SIZE 9376
#define PDLANG_HEAP_SIZE 0

/* The object defines these entry points of pdlang.h: the host calls them.
 *   pdlang_ctx_size
 *   pdlang_ctx_max_sr
 *   pdlang_init
 *   pdlang_init_blocks
 *   pdlang_heap_size
 *   pdlang_heap_stats
 *   pdlang_process
 *   pdlang_num_inputs
 *   pdlang_process_in
 *   pdlang_send
 *   pdlang_param_info
 *   pdlang_block_info
 */

/* The host must define these hooks of pdlang.h: the object calls them.
 *   pdlang_host_print
 */

#endif /* PDLANG_TONE_H */
",
];

/// A patch without externals gets a header without the externals block: `examples/host-c/tone.pd`'s, byte for byte,
/// for two targets.
#[test]
fn a_patch_without_externals_gets_no_externals_block() {
    let d = Dir::new("header_tone");
    for (target, triple) in [
        ("wasm32", "wasm32-unknown-unknown"),
        ("thumbv7em-none-eabihf", "thumbv7em-unknown-none-eabihf"),
    ] {
        let want = format!(
            "{}{}{}",
            TONE_HEADER[0].replace("VERSION", env!("CARGO_PKG_VERSION")),
            header::target_check(triple),
            TONE_HEADER[1]
        );
        assert_eq!(tone_header(&d, target), want, "{}", target);
    }
    for absent in ["C externals", "pdlang_ext_", "libpdlang_ext"] {
        assert!(!tone_header(&d, "wasm32").contains(absent), "{}", absent);
    }
}

/// A per-patch header named `pdlang.h` (by `-o pdlang.o` or `-emit-header=`) would include itself instead of the
/// shared header: the compile is refused (exit 1) and writes nothing.
#[test]
fn a_header_named_pdlang_h_is_refused() {
    let d = Dir::new("header_shadow");
    d.write("p.pd", PRINTS_PATCH);
    for args in [
        vec!["-emit-header", "p.pd", "-o", "pdlang.o"],
        vec!["-emit-header=pdlang.h", "p.pd", "-o", "p.o"],
    ] {
        let (rc, out, err) = drive_in(&d, &args);
        assert_eq!((rc, out.as_str()), (EXIT_ERROR, ""), "{:?}", args);
        assert!(
            err.contains("pdlang.h': it has the name of the shared header it includes; name it with '-emit-header=<file>'"),
            "{}",
            err
        );
        let mut left = d.files();
        left.retain(|f| f != "p.pd");
        assert!(left.is_empty(), "{:?}: {:?}", args, left);
    }
}

/// A patch with externals: the header names each class with its setup symbol and the library, and declares every
/// `pdlang_ext_*` import the object makes.
#[test]
fn the_header_of_a_patch_with_externals_names_the_library_and_declares_the_imports() {
    let d = Dir::new("header_ext");
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 pfxavg~;\n#X obj 30 110 lrshift~ 2;\n\
#X obj 30 150 dac~;\n#X obj 30 190 loadbang;\n#X obj 30 230 metro 25;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
#X connect 2 0 3 1;\n#X connect 0 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n";
    let pd = d.write("p.pd", text);
    let ext = fixture_path();
    for (target, build) in [
        ("wasm32", "externals/build.sh wasm32 <outdir>"),
        ("thumbv7em-none-eabihf", "externals/build.sh arm <outdir>"),
    ] {
        let o = d.p(&format!("p.{}.o", target));
        let (rc, _, err) = drive(&[
            "-c",
            "-emit-header",
            &format!("--target={}", target),
            &ext,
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
        // a loaded class names its descriptor's library; a built-in one is in libpdlang_ext.a
        assert!(
            h.contains(
                "pfxavg~  (setup symbol pfxavg_tilde_setup; loaded from --ext-path, library fixture  pdlang unit \
                 tests, no C source)"
            ),
            "{}",
            h
        );
        assert!(
            h.contains("lrshift~  (setup symbol lrshift_tilde_setup)"),
            "{}",
            h
        );
        assert!(h.contains("libpdlang_ext.a"), "{}", h);
        assert!(h.contains(build), "{}", h);
        // the object carries the runtime: the runtime library only for an object built with -fextrt=external
        assert!(
            h.contains("The object carries the externals runtime but not the classes"),
            "{}",
            h
        );
        assert!(
            h.contains(&format!(
                "An object built with -fextrt=external imports the runtime instead: link libpdlang_extrt.a after the\n * class libraries too (`sh {} --extrt-only`)",
                build
            )),
            "{}",
            h
        );
        assert!(!h.contains("libpdlang_ext.a defines these"), "{}", h);
        assert!(
            h.contains(
                "A class loaded from --ext-path is not in libpdlang_ext.a: link its own C too"
            ),
            "{}",
            h
        );
        assert!(
            h.contains("/* The setup functions of the classes above (libpdlang_ext.a). */\n\nvoid lrshift_tilde_setup(void);\n"),
            "{}",
            h
        );
        assert!(
            h.contains(
                "/* The setup functions of the classes loaded from --ext-path (their own C). */\n\nvoid \
                 pfxavg_tilde_setup(void);\n"
            ),
            "{}",
            h
        );
        // The imports of a patch with a unit and a mixed class: the setup of each, `start`, the boxes, the vectors, the
        // per-tick call and the message call; no heap block, the heap is the host's.
        for decl in [
            "void pdlang_extrt_abi_4(void);",
            "struct pdlang_ext_counts { unsigned heap_bytes, obj_bytes, classes, methods, inst, lets, sig, clocks, syms, sym_chars, chain_words; };",
            "int pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *n, double sr, const void *ctx, void *heap, size_t heap_bytes);",
            "#include <stddef.h>",
            "int pdlang_ext_setup(void *block, void (*setup)(void));",
            "int pdlang_ext_new_floats(void *block, const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);",
            "int pdlang_ext_dsp(void *block, int inst, float *const *vecs, int nvecs);",
            "void pdlang_ext_perform(void *block, int inst);",
            "int pdlang_ext_call_f(void *block, ",
            "void pfxavg_tilde_setup(void);",
            "void lrshift_tilde_setup(void);",
        ] {
            assert!(h.contains(decl), "no `{}`\n{}", decl, h);
        }
        // two patches' headers in one source define the shared runtime's counts struct once
        assert!(
            h.contains("#ifndef PDLANG_EXT_COUNTS_DEFINED\n#define PDLANG_EXT_COUNTS_DEFINED\nstruct pdlang_ext_counts {"),
            "{}",
            h
        );
        assert!(
            !h.contains("pdlang_ext_set_heap")
                && !h.contains("pdlang_ext_heap")
                && !h.contains("PDLANG_EXT_HEAP_BLOCKS"),
            "{}",
            h
        );
        // the object starts the runtime on its block, never in the runtime's own storage
        assert!(!h.contains("void pdlang_ext_start(double sr);"), "{}", h);
        // the host's side, each taking the ctx: the print hook of pdlang_init's posts, set before it, and the failure
        // tests after it; the object defines them over the runtime's entries on the ctx's block
        for decl in [
            "int pdlang_ext_set_print(void *ctx, void (*print)(void *ud, int level, const char *line), void *ud);",
            "int pdlang_ext_failed(void *ctx);",
            "int pdlang_ext_inert(void *ctx, int inst);",
            "int pdlang_extrt_set_print(const void *ctx, ",
            "int pdlang_extrt_failed(void *block);",
            "int pdlang_extrt_inert(void *block, int inst);",
        ] {
            assert!(h.contains(decl), "no `{}`\n{}", decl, h);
        }
        assert!(h.contains("call\n * it before pdlang_init"), "{}", h);
    }
}

/// Every `pdlang_ext_*` import of a patch with every kind of lowered class (a built-in unit and control class, a
/// loaded mixed class with a clock) is declared, so `-emit-header` accepts it.
#[test]
fn the_header_declares_the_imports_of_every_lowered_external() {
    let d = Dir::new("header_ext_all");
    // `choice` adds a heap, `pfxpeakamp~` the clock entries.
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 pfxpeakamp~ 10;\n#X obj 30 110 choice;\n\
#X obj 30 150 dac~;\n#X obj 30 190 loadbang;\n#X obj 30 230 metro 25;\n#X obj 30 270 print;\n#X connect 0 0 1 0;\n\
#X connect 0 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n#X connect 5 0 2 0;\n#X connect 2 0 6 0;\n";
    let pd = d.write("p.pd", text);
    let (rc, _, err) = drive(&[
        "-c",
        "-emit-header",
        &fixture_path(),
        &pd,
        "-o",
        &d.p("p.o"),
    ]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    for name in [
        "pdlang_extrt_abi_4",
        "pdlang_ext_start_block",
        "pdlang_ext_setup",
        "pdlang_ext_new_floats",
        "pdlang_ext_dsp",
        "pdlang_ext_perform",
        "pdlang_ext_call_f",
        "pdlang_ext_set_systime",
        "pdlang_ext_clock_take",
        "pdlang_ext_clock_fire_f",
        "pfxpeakamp_tilde_setup",
        "choice_setup",
    ] {
        assert!(h.contains(&format!("{}(", name)), "no `{}`\n{}", name, h);
    }
    assert!(h.contains("externals/build.sh native <outdir>"), "{}", h);
    assert!(!h.contains("pdlang_ext_new_atoms"), "{}", h);
    // no class here sends from `perform`, so the module imports no `pdlang_ext_perform_f`; no call carries a symbol
    assert!(!h.contains("pdlang_ext_perform_f"), "{}", h);
    assert!(!h.contains("pdlang_ext_call_fs"), "{}", h);
    // no outlet has an `outshapes` line, so no call runs on the atom hook
    assert!(!h.contains("pdlang_ext_call_a"), "{}", h);
}

/// A call of `float2bits`, whose outlet's `outshapes` line gives messages under its own selectors, runs on the atom
/// hook through `pdlang_ext_call_a`, which the header declares with the runtime's prototype; the patch has no other
/// call, so it imports neither `pdlang_ext_call_f` nor `pdlang_ext_call_fs`.
#[test]
fn the_header_declares_the_call_entry_of_a_call_with_a_shape_arm() {
    let d = Dir::new("header_ext_callsel");
    d.write(
        "float2bits.desc",
        "format             16\nclass              float2bits\nsetup              float2bits_setup\n\
         library            test\npd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\n\
         inlets             c c:float\noutlets            c:anything\nmethods            bang float split() set(F)\n\
         size               80\nheap_ctor          const 0\nheap_msg           0\nclocks             0\n\
         alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
         sends              bang=0:1 float=0:1 split=0:3 set=none\n\
         outshapes          0=list:f32,mantissa:f23,exponent:f8,sign:f1\n",
    );
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 0.5 \\, split;\n#X obj 30 110 float2bits;\n\
#X obj 30 150 print f2b;\n#X obj 30 190 osc~ 440;\n#X obj 30 230 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    let pd = d.write("p.pd", text);
    let (rc, _, err) = drive(&[
        "-c",
        "-fcompat=libpd",
        "-emit-header",
        &format!("--ext-path={}", d.p("")),
        &pd,
        "-o",
        &d.p("p.o"),
    ]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    assert!(
        h.contains("int pdlang_ext_call_a(void *block, void *ud, void (*outa)(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float *argv, const char *const *syms), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv, const char *const *syms);"),
        "{}",
        h
    );
    assert!(!h.contains("pdlang_ext_call_f("), "{}", h);
    assert!(!h.contains("pdlang_ext_call_fs("), "{}", h);
    assert!(h.contains("float2bits_setup("), "{}", h);
}

/// The clock of a class that sends from it a message it kept (the `stored` line) fires through
/// `pdlang_ext_clock_fire_a` when a message of the box holds a name, and the header declares that entry with the
/// runtime's prototype; with messages of floats alone the clock keeps `pdlang_ext_clock_fire_f`.
#[test]
fn the_header_declares_the_clock_entry_of_a_kept_message_with_a_name() {
    let d = Dir::new("header_ext_clock_a");
    d.write(
        "limit.desc",
        "format             20\nclass              limit\nsetup              limit_setup\n\
         library            test\npd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT A_DEFFLOAT\n\
         inlets             c c:float\noutlets            c:anything\nmethods            bang float symbol list anything\n\
         size               128\nheap_ctor          const 528\nheap_msg           1024\nclocks             1\n\
         alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
         sends              bang=0:1 float=0:1 symbol=0:1 list=0:1 anything=0:1\n\
         symatoms           symbol=0 list=* anything=*\nstored             clock 0=0 bang\n",
    );
    let header = |msg: &str| {
        let text = format!(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 {};\n#X obj 30 110 limit 100;\n\
             #X obj 30 150 print l;\n#X obj 30 190 osc~ 440;\n#X obj 30 230 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
            msg
        );
        let pd = d.write("p.pd", &text);
        let (rc, _, err) = drive(&[
            "-c",
            "-fcompat=libpd",
            "-emit-header",
            &format!("--ext-path={}", d.p("")),
            &pd,
            "-o",
            &d.p("p.o"),
        ]);
        assert_eq!(rc, 0, "{}", err);
        std::fs::read_to_string(d.p("p.h")).unwrap()
    };
    let named = header("1 \\, foo 2");
    assert!(
        named.contains("int pdlang_ext_clock_fire_a(void *block, void *ud, void (*outa)(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float *argv, const char *const *syms), void (*post)(void *ud, int level, const char *line), int inst, int n);"),
        "{}",
        named
    );
    assert!(!named.contains("pdlang_ext_clock_fire_f("), "{}", named);
    let floats = header("1 \\, 2 3");
    assert!(floats.contains("pdlang_ext_clock_fire_f("), "{}", floats);
    assert!(!floats.contains("pdlang_ext_clock_fire_a"), "{}", floats);
}

/// A message with constant table names into `pique` is called through `pdlang_ext_call_fs`, which the header declares
/// with the runtime's prototype; the patch has no float-only call, so it imports no `pdlang_ext_call_f`.
#[test]
fn the_header_declares_the_call_entry_of_a_message_with_a_symbol_atom() {
    let d = Dir::new("header_ext_callsym");
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 64 pkre pkim 10;\n#X obj 30 110 pique;\n\
#X obj 30 150 print PK;\n#X obj 30 190 osc~ 440;\n#X obj 30 230 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    let pd = d.write("p.pd", text);
    let (rc, _, err) = drive(&[
        "-c",
        "-fcompat=libpd",
        "-emit-header",
        &pd,
        "-o",
        &d.p("p.o"),
    ]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    assert!(
        h.contains("int pdlang_ext_call_fs(void *block, void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv, const char *const *syms);"),
        "{}",
        h
    );
    assert!(!h.contains("pdlang_ext_call_f("), "{}", h);
    assert!(h.contains("pique_setup("), "{}", h);
}

/// A box with a symbol creation argument is created through `pdlang_ext_new_atoms`, which the header declares with the
/// runtime's prototype; a patch whose boxes all have float arguments imports only `pdlang_ext_new_floats`.
#[test]
fn the_header_declares_the_creation_entry_of_a_box_with_a_symbol_argument() {
    let d = Dir::new("header_ext_atoms");
    let pd = d.write("p.pd", &sig_ext_patch("pfxwrap~ -foo 2", 0));
    let (rc, _, err) = drive(&[
        "-c",
        "-emit-header",
        &fixture_path(),
        &pd,
        "-o",
        &d.p("p.o"),
    ]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("p.h")).unwrap();
    assert!(
        h.contains("int pdlang_ext_new_atoms(void *block, const char *cls, int n, const double *args, const char *const *syms, const char *in_lets, const char *out_lets);"),
        "{}",
        h
    );
    assert!(!h.contains("pdlang_ext_new_floats("), "{}", h);
}

/// The header of a patch with externals gives the counts of its externals block (`ExtClass::extrt_counts`) and the block's
/// index, and no pool line: the runtime library has no pools of its own to size. The `avg~` reproducer of the OWL2 stack
/// measurement (pdlang-cyclone `tests/lib/pextlib_a_avg_phasor.pd`, with the fixture `pfxavg~`, whose descriptor has
/// `avg~`'s pools): one class of 64 bytes, no heap. A patch of three classes in four boxes: sums of the structs and the
/// outlets, counts of the classes and boxes, the largest method table and signal count of one class, and the heap the
/// boxes need (`choice`'s 16 + 16384, in a block of its own, not in the externals block; none for the others).
#[test]
fn the_header_of_a_patch_with_externals_gives_its_block_counts_and_no_pool_lines() {
    let d = Dir::new("header_ext_pools");
    let avg = "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 dac~;\n#X obj 30 110 pfxavg~;\n\
#X obj 30 150 sig~;\n#X obj 30 190 loadbang;\n#X obj 30 230 metro 25;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 1 1;\n#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n";
    let four = "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 pfxavg~;\n#X obj 30 110 lrshift~ 2;\n\
#X obj 30 150 dac~;\n#X obj 30 190 loadbang;\n#X obj 30 230 metro 25;\n#X obj 30 270 lrshift~ -1;\n#X obj 30 310 choice 3;\n\
#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 7 0;\n#X connect 7 0 3 1;\n\
#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n";
    // one `bob~` (176 B, six table methods, three signal inlets, two of them `inlet_new`'s, and a signal outlet): the
    // counts `externals/test_extrt_init.c` starts the runtime with
    let bob = sig_box_patch("bob~");
    for (stem, text, want) in [
        ("avg", avg, [0, 64, 1, 2, 1, 1, 1, 1]),
        ("four", four, [16400, 256, 3, 3, 4, 4, 2, 1]),
        ("bob", bob.as_str(), [0, 176, 1, 6, 1, 2, 4, 1]),
    ] {
        let pd = d.write(&format!("{}.pd", stem), text);
        for (target, build) in [
            ("thumbv7em-none-eabihf", "arm"),
            ("x86_64-unknown-linux-gnu", "native"),
        ] {
            let o = d.p(&format!("{}.{}.o", stem, build));
            let (rc, _, err) = drive(&[
                "-c",
                "-emit-header",
                &format!("--target={}", target),
                &fixture_path(),
                &pd,
                "-o",
                &o,
            ]);
            assert_eq!(rc, 0, "{}", err);
            let h = std::fs::read_to_string(d.p(&format!("{}.{}.h", stem, build))).unwrap();
            assert!(
                !h.contains("PDLANG_EXT_POOL") && !h.contains("--pools-from"),
                "{}",
                h
            );
            // the externals block: its index in the block table, and the counts pdlang_init starts the runtime with,
            // the descriptors' eight then the target library's symbol, character and chain counts
            let tail = if build == "arm" {
                [128, 1024, 24]
            } else {
                [256, 4096, 160]
            };
            let counts: Vec<String> = want
                .iter()
                .chain(tail.iter())
                .map(|v| v.to_string())
                .collect();
            assert!(
                h.contains(&format!(
                    "#define PDLANG_EXT_COUNTS {{{}}}\n",
                    counts.join(", ")
                )),
                "{} {}:\n{}",
                stem,
                target,
                h
            );
            let index = h
                .lines()
                .find_map(|l| l.strip_prefix("#define PDLANG_EXT_BLOCK "))
                .unwrap_or_else(|| panic!("no PDLANG_EXT_BLOCK\n{}", h));
            assert!(
                h.contains(&format!("#define PDLANG_BLOCK_{}_SIZE ", index)) && index != "0",
                "{}",
                h
            );
        }
    }
    // a patch without externals has none
    let plain = d.write("plain.pd", "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n");
    let (rc, _, err) = drive(&["-c", "-emit-header", &plain, "-o", &d.p("plain.o")]);
    assert_eq!(rc, 0, "{}", err);
    let plain_h = std::fs::read_to_string(d.p("plain.h")).unwrap();
    assert!(!plain_h.contains("PDLANG_EXT_POOL") && !plain_h.contains("PDLANG_EXT_BLOCK"));
}

/// The ctx's one externals heap is the host's, which the header sizes: two `choice` boxes (16 + 16384 B each) give a
/// block table of two (the hot block and `externals`) and `PDLANG_HEAP_SIZE` 32,800, the first of the counts; the
/// header declares `pdlang_heap_size` and `pdlang_heap_stats` among the object's entries and the runtime's
/// `pdlang_extrt_heap_stats`, and no heap block or per-box heap call. A patch whose boxes have no heap has a heap of 0.
#[test]
fn the_header_gives_the_externals_heap_size() {
    let d = Dir::new("header_ext_heap");
    let text = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 1 0 0;\n#X obj 30 110 choice;\n\
#X obj 30 150 choice;\n#X obj 30 190 print a;\n#X obj 30 230 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n";
    let pd = d.write("two.pd", text);
    for target in ["thumbv7em-none-eabihf", "x86_64-unknown-linux-gnu"] {
        let (rc, _, err) = drive(&[
            "-c",
            "-emit-header",
            &format!("--target={}", target),
            &pd,
            "-o",
            &d.p("two.o"),
        ]);
        assert_eq!(rc, 0, "{}", err);
        let h = std::fs::read_to_string(d.p("two.h")).unwrap();
        assert!(h.contains("#define PDLANG_NUM_BLOCKS 2\n"), "{}", h);
        assert!(h.contains("#define PDLANG_HEAP_SIZE 32800\n"), "{}", h);
        assert!(h.contains("#define PDLANG_EXT_COUNTS {32800, "), "{}", h);
        assert!(!h.contains("pdlang_ext_heap("), "{}", h);
        assert!(
            !h.contains("externals heap") && !h.contains("PDLANG_EXT_HEAP_BLOCKS"),
            "{}",
            h
        );
        assert!(
            h.contains(" *   pdlang_heap_size\n *   pdlang_heap_stats\n"),
            "{}",
            h
        );
        assert!(
            h.contains("int pdlang_extrt_heap_stats(void *block, pdlang_heap_stats_t *stats);"),
            "{}",
            h
        );
    }
    let bob = d.write("bob.pd", &sig_box_patch("bob~"));
    let (rc, _, err) = drive(&["-c", "-emit-header", &bob, "-o", &d.p("bob.o")]);
    assert_eq!(rc, 0, "{}", err);
    let h = std::fs::read_to_string(d.p("bob.h")).unwrap();
    assert!(h.contains("#define PDLANG_HEAP_SIZE 0\n"), "{}", h);
    assert!(
        !h.contains("PDLANG_EXT_HEAP_BLOCKS") && !h.contains("pdlang_ext_heap"),
        "{}",
        h
    );
}

/// A box's heap grows with the constant messages its growing method gets (the descriptor's `msgheap` rules), and the
/// header's counts are the module's: `pfxgpeak~` (`pfxzerox~` whose `set n` takes 8 n + 64 bytes in all, past its
/// constructor's 864) given `set 50` keeps a heap of 864 bytes and given `set 101` takes 880; `pfxglist` (`limit`'s
/// `list` rule and heaps, 528 and 1024) given a 40-atom list has a heap of 1680. Each is `PDLANG_HEAP_SIZE`.
#[test]
fn the_headers_heap_count_is_the_box_heaps_its_constant_messages_grow() {
    let d = Dir::new("header_ext_msgheap");
    let set = |text: &str, key: &str, line: &str| -> String {
        text.lines()
            .map(|l| {
                if l.split_whitespace().next() == Some(key) {
                    format!("{}\n", line)
                } else {
                    format!("{}\n", l)
                }
            })
            .collect()
    };
    let read = |c: &str| std::fs::read_to_string(format!("{}/{}.desc", fixtures(), c)).unwrap();
    let mut t = set(&read("pfxzerox~"), "class", "class              pfxgpeak~");
    t = set(&t, "setup", "setup              pfxgpeak_tilde_setup");
    t = set(&t, "heap_ctor", "heap_ctor          const 864");
    t.push_str("msgheap            set arg0 * 8 + 64 peak\n");
    d.write("pfxgpeak~.desc", &t);
    let mut t = set(&read("pfxmaximum"), "class", "class              pfxglist");
    t = set(&t, "setup", "setup              pfxglist_setup");
    t = set(&t, "heap_ctor", "heap_ctor          const 528");
    t = set(&t, "heap_msg", "heap_msg           1024");
    t.push_str("msgheap            list count * 16 + 16 peak\n");
    d.write("pfxglist.desc", &t);
    let unit = |msg: &str| {
        format!(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 100;\n#X msg 30 70 {};\n#X obj 30 110 pfxgpeak~;\n\
             #X obj 30 150 dac~;\n#X obj 30 190 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 4 0 1 0;\n",
            msg
        )
    };
    let list = format!(
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 {};\n#X obj 30 110 pfxglist;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        vec!["1"; 40].join(" ")
    );
    for (stem, text, table) in [
        ("small", unit("set 50"), 864),
        ("grown", unit("set 101"), 880),
        ("list", list, 1680),
    ] {
        let pd = d.write(&format!("{}.pd", stem), &text);
        for target in ["thumbv7em-none-eabihf", "x86_64-unknown-linux-gnu"] {
            let o = d.p(&format!("{}.o", stem));
            let (rc, _, err) = drive(&[
                "-c",
                "-emit-header",
                &format!("--target={}", target),
                &format!("--ext-path={}", d.p("")),
                &pd,
                "-o",
                &o,
            ]);
            assert_eq!(rc, 0, "{}", err);
            let h = std::fs::read_to_string(d.p(&format!("{}.h", stem))).unwrap();
            assert!(
                h.contains(&format!("#define PDLANG_EXT_COUNTS {{{}, ", table)),
                "{} {}:\n{}",
                stem,
                target,
                h
            );
            assert!(
                h.contains(&format!("#define PDLANG_HEAP_SIZE {}\n", table)),
                "{} {}:\n{}",
                stem,
                target,
                h
            );
        }
    }
}

/// `phasor~ -> [<obj>] -> *~ 0.1 -> dac~`.
fn sig_box_patch(obj: &str) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 phasor~ 220;\n#X obj 30 70 {};\n#X obj 30 110 *~ 0.1;\n\
         #X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
        obj
    )
}

/// A box spelled `cyclone/<class>` of a class loaded from `--ext-path` is the class in the pd modes: the load searches
/// for `<class>.desc`, and the patch whose only external box is prefixed compiles to the object the plain one does.
#[test]
fn a_cyclone_prefixed_signal_external_compiles_in_the_pd_modes() {
    let d = Dir::new("cyclone_prefix_sig");
    let ext = fixture_path();
    let prefixed = d.write("a.pd", &sig_box_patch("cyclone/pfxdrive~ 3"));
    let plain = d.write("b.pd", &sig_box_patch("pfxdrive~ 3"));
    for mode in ["libpd", "pdlang"] {
        let fc = format!("-fcompat={}", mode);
        let (rc, out, err) = drive(&[&fc, &ext, &prefixed, "-o", &d.p("a.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(out.is_empty() && err.is_empty(), "{} {}", out, err);
        let ir = |p: &str| drive(&[&fc, &ext, "-S", "-emit-llvm", "-o", "-", p]);
        let (rc_a, ir_a, _) = ir(&prefixed);
        let (rc_b, ir_b, _) = ir(&plain);
        assert_eq!((rc_a, rc_b), (0, 0), "{}", mode);
        assert_eq!(ir_a, ir_b, "{}", mode);
        assert!(ir_a.contains("pfxdrive_tilde_setup"), "{}", ir_a);
    }
}

/// hvcc mode has no C externals and no rename: the prefixed name is unknown there as written.
#[test]
fn a_cyclone_prefixed_signal_external_is_unknown_in_hvcc_mode() {
    let d = Dir::new("cyclone_prefix_sig_hvcc");
    let pd = d.write("a.pd", &sig_box_patch("cyclone/pfxdrive~ 3"));
    let (rc, out, err) = drive(&["-fcompat=hvcc", &fixture_path(), &pd, "-o", &d.p("a.o")]);
    assert_eq!(rc, 1, "{}", err);
    assert!(out.is_empty());
    assert!(
        err.contains("a.pd:3:14: error: unknown object class 'cyclone/pfxdrive~'"),
        "{}",
        err
    );
}

/// The loaded control class `pfxacos`, spelled `cyclone/pfxacos` as the patch's only external box, is the class in the
/// pd modes and unknown as written in hvcc mode.
#[test]
fn a_cyclone_prefixed_control_external_compiles_in_the_pd_modes_only() {
    let d = Dir::new("cyclone_prefix_ctl");
    let ext = fixture_path();
    let prefixed = d.write("a.pd", &control_ext_patch("cyclone/pfxacos"));
    let plain = d.write("b.pd", &control_ext_patch("pfxacos"));
    for mode in ["libpd", "pdlang"] {
        let fc = format!("-fcompat={}", mode);
        let (rc, _, err) = drive(&[&fc, &ext, &prefixed, "-o", &d.p("a.o")]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        let ir = |p: &str| drive(&[&fc, &ext, "-S", "-emit-llvm", "-o", "-", p]).1;
        let ir_a = ir(&prefixed);
        assert_eq!(ir_a, ir(&plain), "{}", mode);
        assert!(ir_a.contains("pfxacos_setup"), "{}", mode);
    }
    let (rc, _, err) = drive(&["-fcompat=hvcc", &ext, &prefixed, "-o", &d.p("a.o")]);
    assert_eq!(rc, 1);
    assert!(
        err.contains("a.pd:6:15: error: unknown object class 'cyclone/pfxacos'"),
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

/// Four producers of a named warning: the load (a connection to a missing box), the front-end passes (a signal
/// binop's argument), the run-time queue (a host-fed `pipe`, its receive an `@hv_event`, a host entry) and the host
/// exposure (a receive nothing sends to that no `--host-receive` names), each with its mode, file, the clang form of its
/// warning and its name.
const W_BINOP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 -~ foo;\n\
                       #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
const W_DROP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n\
                      #X connect 0 0 1 0;\n#X connect 0 0 6 0;\n";
const W_CAP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 r x @hv_event;\n#X obj 30 60 pipe 500;\n\
                     #X obj 30 90 print p;\n#X obj 200 30 osc~ 440;\n#X obj 200 80 dac~;\n#X connect 0 0 1 0;\n\
                     #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
const W_UNEXPOSED: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 r Channel-A;\n#X obj 30 60 print p;\n\
                           #X obj 200 30 osc~ 440;\n#X obj 200 80 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
const W_RECORD: &str =
    "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X bogus 1 2;\n#X obj 30 80 dac~;\n\
                        #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
const W_HVOBJ: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n\
                       #N canvas 0 22 200 120 @hv_obj 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 *~ 0.5;\n\
                       #X obj 20 80 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                       #X restore 30 60 pd @hv_obj __mul~f;\n#X obj 30 90 dac~;\n#X connect 0 0 1 0;\n\
                       #X connect 1 0 2 0;\n";
const W_NODW: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 sig~ 1;\n#X obj 30 60 vd~ name;\n\
                      #X obj 200 30 osc~ 440;\n#X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
                      #X connect 2 0 3 1;\n";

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
            "w_cap.pd:3:14: warning: `pipe` (object 1): no rule bounds its pending messages, so it keeps at most 256 \
             (a schedule into a full pool is dropped and posts `pipe: pending capacity 256 full: message dropped` once)"
                .to_string(),
            "delay-pool-cap",
        ),
        (
            "-fcompat=pdlang",
            "w_unexposed.pd",
            W_UNEXPOSED,
            "w_unexposed.pd:2:14: warning: `r` (object 0): receive 'Channel-A' has no sender and is not exposed to the \
             host; it never fires (--host-receive=Channel-A to expose it)"
                .to_string(),
            "unexposed-receive",
        ),
        (
            "-fcompat=pdlang",
            "w_record.pd",
            W_RECORD,
            "w_record.pd:3:1: warning: `#X bogus` is ignored, as Pd ignores it (Pd: \"canvas: no method for 'bogus'\", \
             no box)"
                .to_string(),
            "unknown-record",
        ),
        (
            "-fcompat=libpd",
            "w_hvobj.pd",
            W_HVOBJ,
            "w_hvobj.pd:9:18: warning: `pd @hv_obj __mul~f`: compiled as Pd compiles it, a sub-patch named \
             `@hv_obj` (src/g_canvas.c `canvas_restore`), from the boxes its canvas holds, not as the hvcc IR object \
             it names"
                .to_string(),
            "hv-obj-subpatch",
        ),
        (
            "-fcompat=libpd",
            "w_nodw.pd",
            W_NODW,
            "w_nodw.pd:3:14: warning: `vd~` (object 1): no `delwrite~` writes `name`, so it outputs zeros, as in Pd \
             (Pd posts `delread4~: name: no such delwrite~`)"
                .to_string(),
            "missing-delwrite",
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
        // The whole message on its line: no `note:` continues it.
        assert!(!err.contains(": note: "), "{}", err);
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
        // A warning at a box has it as `box`; one at another record has none.
        let place = match file {
            "w_binop.pd" => Some((1, "-~", "-~ foo", 30, 60)),
            "w_cap.pd" => Some((1, "pipe", "pipe 500", 30, 60)),
            "w_unexposed.pd" => Some((0, "r", "r Channel-A", 30, 30)),
            "w_nodw.pd" => Some((1, "vd~", "vd~ name", 30, 60)),
            _ => None,
        }
        .map(|(n, class, text, x, y)| {
            format!(
                ",\"box\":{{\"object\":{n},\"class\":\"{class}\",\"text\":\"{text}\",\"x\":{x},\"y\":{y},\
                 \"canvas\":[],\"instances\":[]}}"
            )
        })
        .unwrap_or_default();
        assert_eq!(
            err,
            format!(
                "[{{\"file\":\"{}\",\"line\":{},\"column\":{},\"severity\":\"warning\",\"code\":\"{}\",\"message\":{},\
                 \"notes\":[]{}}}]\n",
                file,
                line,
                col,
                name,
                format!("{:?}", msg).replace("\\'", "'"),
                place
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

/// hvcc mode: connected `s~` of two names in one sub-patch compile in the order pdlang assumes, with the
/// `unproven-signal-order` warning at the sub-patch's `s~` box (its line and column, the box's sub-patch path in a
/// note); `-Werror=` of it
/// refuses the patch, `-Wno-` of it silences it, and the pd modes do not warn.
#[test]
fn an_unproven_signal_order_is_a_named_warning_on_the_sub_patch_box() {
    const W_ORDER: &str = "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 sends 0;\n#X obj 10 10 osc~ 220;\n\
                           #X obj 10 40 s~ a;\n#X obj 100 10 phasor~ 330;\n#X obj 100 40 s~ b;\n#X obj 10 70 r~ a;\n\
                           #X obj 100 70 r~ b;\n#X obj 10 100 +~;\n#X obj 10 130 outlet~;\n#X connect 0 0 1 0;\n\
                           #X connect 2 0 3 0;\n#X connect 4 0 6 0;\n#X connect 5 0 6 1;\n#X connect 6 0 7 0;\n\
                           #X restore 10 10 pd sends;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n";
    let d = Dir::new("unprovenorder");
    d.write("w_order.pd", W_ORDER);
    let want = "w_order.pd:4:14: warning: s~ (object 1): a sub-patch holds connected signal sends of 2 names, whose \
                order in hvcc's schedule is not proven; pdlang assumes hvcc writes them in the order their names \
                first appear (`a` (object 1), then `b` (object 3)), so a signal receive's value may differ \
                from hvcc's by one block";
    let note = "object 1 is [s~ a] at canvas position (10, 40) in the sub-patch [pd sends]";
    let (rc, out, err) = drive_in(&d, &["-fcompat=hvcc", "w_order.pd", "-o", "w.o"]);
    assert_eq!((rc, out.as_str()), (0, ""), "{}", err);
    assert_eq!(
        joined(&err),
        vec![format!("{} [-Wunproven-signal-order] {}", want, note)]
    );
    // The box's line, a caret under its class.
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[1..3],
        ["#X obj 10 40 s~ a;", "             ^"],
        "{}",
        err
    );
    assert!(d.0.join("w.o").exists());
    let (rc, _, err) = drive_in(
        &d,
        &[
            "-fcompat=hvcc",
            "w_order.pd",
            "-o",
            "e.o",
            "-Werror=unproven-signal-order",
        ],
    );
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert_eq!(
        joined(&err),
        vec![format!(
            "{} [-Werror,-Wunproven-signal-order] {}",
            want.replace(": warning: ", ": error: "),
            note
        )]
    );
    assert!(!d.0.join("e.o").exists());
    let (rc, _, err) = drive_in(
        &d,
        &[
            "-fcompat=hvcc",
            "w_order.pd",
            "-o",
            "k.o",
            "-Wno-unproven-signal-order",
        ],
    );
    assert_eq!((rc, err.as_str()), (0, ""));
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "w_order.pd", "-o", "p.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(!err.contains("unproven-signal-order"), "{}: {}", mode, err);
    }
}

/// hvcc mode: a delay line inside a sub-patch feeding a root `throw~` compiles with the `unproven-signal-order` warning
/// at its `delwrite~` (in the sub-patch, so its boxes read as objects there); `-Werror=` refuses, `-Wno-` silences it,
/// and the pd modes do not warn.
#[test]
fn a_bus_beside_a_sub_patch_delay_line_is_warned_in_hvcc_mode() {
    const W_DELAY: &str = "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n#N canvas 0 0 450 300 line 0;\n\
                           #X obj 10 10 inlet~;\n#X obj 10 40 delwrite~ l 100;\n#X obj 10 70 delread~ l 15;\n\
                           #X obj 10 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                           #X restore 10 40 pd line;\n#X obj 10 70 throw~ t;\n#X obj 10 100 catch~ t;\n\
                           #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    let d = Dir::new("unprovendelay");
    d.write("w_delay.pd", W_DELAY);
    let want = "w_delay.pd:5:14: warning: delwrite~ (object 1): this delay line inside a signal sub-patch shares a \
                signal path with the signal send / receive object `throw~` (object 2 in the root canvas), whose \
                order against it in \
                hvcc's per-graph schedule is not proven; pdlang assumes the delay-line reads and writes run in their \
                graph's order (`delwrite~` (object 1), then `delread~` (object 2)) and each send / receive in its own \
                model's order, so a value may differ from hvcc's by one block";
    let note =
        "object 1 is [delwrite~ l 100] at canvas position (10, 40) in the sub-patch [pd line]";
    let (rc, out, err) = drive_in(&d, &["-fcompat=hvcc", "w_delay.pd", "-o", "w.o"]);
    assert_eq!((rc, out.as_str()), (0, ""), "{}", err);
    assert_eq!(
        joined(&err),
        vec![format!("{} [-Wunproven-signal-order] {}", want, note)]
    );
    assert!(d.0.join("w.o").exists());
    let (rc, _, err) = drive_in(
        &d,
        &[
            "-fcompat=hvcc",
            "w_delay.pd",
            "-o",
            "e.o",
            "-Werror=unproven-signal-order",
        ],
    );
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert_eq!(
        joined(&err),
        vec![format!(
            "{} [-Werror,-Wunproven-signal-order] {}",
            want.replace(": warning: ", ": error: "),
            note
        )]
    );
    assert!(!d.0.join("e.o").exists());
    let (rc, _, err) = drive_in(
        &d,
        &[
            "-fcompat=hvcc",
            "w_delay.pd",
            "-o",
            "k.o",
            "-Wno-unproven-signal-order",
        ],
    );
    assert_eq!((rc, err.as_str()), (0, ""));
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "w_delay.pd", "-o", "p.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(!err.contains("unproven-signal-order"), "{}: {}", mode, err);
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
/// the box, once, as does hvcc mode with hvcc's reason; hvcc mode keeps the refusal of a receiver priority.
#[test]
fn an_extra_word_on_a_send_is_warned_about_and_dropped() {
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
    // hvcc mode drops it too (pd2hv's send reads only an `@hv_param` / `@hv_event` second word), naming hvcc's rule.
    let (rc, _, err) = drive_in(&d, &["-fcompat=hvcc", "qa_sextra.pd", "-o", "h.o"]);
    assert_eq!(rc, 0, "{}", err);
    assert_eq!(
        err.lines().collect::<Vec<_>>(),
        vec![
            "qa_sextra.pd:4:14: warning: `s` (object 2): the word `x2` after the name `freq` is ignored (hvcc's \
             `s` reads only its name and a second word that is `@hv_param` or `@hv_event`) [-Wextra-arguments]",
            "#X obj 10 70 s freq x2;",
            "             ^",
        ],
        "{}",
        err
    );
    // A receiver priority hvcc reads keeps hvcc mode's refusal.
    d.write(
        "qa_rprio.pd",
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 330;\n#X obj 10 70 s freq;\n\
         #X obj 100 10 r freq 5;\n#X obj 100 70 osc~;\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    let (rc, _, err) = drive_in(&d, &["-fcompat=hvcc", "qa_rprio.pd", "-o", "p.o"]);
    assert_eq!(rc, EXIT_ERROR);
    assert!(
        err.contains("error: `r` (object 3): a control send / receive with more than one argument"),
        "{}",
        err
    );
    assert!(!err.contains("warning"), "{}", err);
}

/// A box that uses a `$0` number as a value (`[f $0]`, `[symbol $0-x]`, `[f $0]` in a sub-patch, each printed at
/// load beside a tone) gets one `dollar-zero-value` warning at each box in the pd modes; `-Werror=` refuses the
/// patch and writes no object, `-Wno-` silences it. hvcc mode numbers `$0` as hvcc and never warns.
#[test]
fn a_dollar_zero_value_is_warned_about_in_the_pd_modes() {
    let d = Dir::new("pzvf");
    d.write(
        "qa_pzvf.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 f \\$0;\n#X obj 20 80 print a;\n\
         #X obj 20 110 symbol \\$0-x;\n#X obj 20 140 print c;\n#N canvas 0 22 450 300 inner 0;\n\
         #X obj 20 20 inlet;\n#X obj 20 50 f \\$0;\n#X obj 20 80 print d;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X restore 20 170 pd inner;\n#X obj 20 200 osc~ 440;\n#X obj 20 230 *~ 0.1;\n\
         #X obj 20 260 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 7 0 8 1;\n",
    );
    let tail = "pdlang counts `$0` from 1001, Pd from the canvases made before the patch [-Wdollar-zero-value]";
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "qa_pzvf.pd", "-o", "q.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            err.lines().collect::<Vec<_>>(),
            vec![
                format!(
                    "qa_pzvf.pd:3:1: warning: `f $0` uses a `$0` number as a value (`f 1001` here): {}",
                    tail
                ),
                "#X obj 20 50 f \\$0;".to_string(),
                "^".to_string(),
                format!(
                    "qa_pzvf.pd:5:1: warning: `symbol $0-x` uses a `$0` number as a value (`symbol 1001-x` \
                     here): {}",
                    tail
                ),
                "#X obj 20 110 symbol \\$0-x;".to_string(),
                "^".to_string(),
                format!(
                    "qa_pzvf.pd:9:1: warning: `f $0` uses a `$0` number as a value (`f 1001` here): {}",
                    tail
                ),
                "#X obj 20 50 f \\$0;".to_string(),
                "^".to_string(),
                "qa_pzvf.pd:9:1: note: in the sub-patch [pd inner]".to_string(),
            ],
            "{}",
            mode
        );
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "qa_pzvf.pd", "-o", "e.o", "-Werror=dollar-zero-value"],
        );
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            err.contains("qa_pzvf.pd:3:1: error: `f $0` uses a `$0` number as a value")
                && err.contains("[-Werror,-Wdollar-zero-value]"),
            "{}",
            err
        );
        assert!(!d.0.join("e.o").exists());
        let (rc, _, err) = drive_in(
            &d,
            &[mode, "qa_pzvf.pd", "-o", "n.o", "-Wno-dollar-zero-value"],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
    }
    d.write("qa_pzvh.pd", &beside_a_tone("f \\$0"));
    let (rc, _, err) = drive_in(&d, &["-fcompat=hvcc", "qa_pzvh.pd", "-o", "h.o"]);
    assert_eq!(rc, 0, "{}", err);
    assert!(!err.contains("dollar-zero-value"), "{}", err);
    let (rc, _, err) = drive_in(&d, &["-fcompat=libpd", "qa_pzvh.pd", "-o", "l.o"]);
    assert_eq!(rc, 0, "{}", err);
    assert!(err.contains("[-Wdollar-zero-value]"), "{}", err);
}

/// A clone fed by an `[r cx]` (a loadbang `[resize 3(` sent to `cx`, beside a tone) gets one
/// `clone-run-time-source` warning at the clone box in the pd modes, naming the clone, the `[r]` and the methods
/// pdlang drops or reads unlike Pd; `-Werror=` refuses the patch and writes no object, `-Wno-` silences it. The same
/// clone fed only by a message box (`[1 7(`) builds with no such warning.
#[test]
fn a_clone_fed_by_a_receive_is_warned_about_in_the_pd_modes() {
    let d = Dir::new("pcrs");
    d.write(
        "pcrs_c.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 inlet;\n#X obj 20 60 list prepend \\$1;\n\
         #X obj 20 100 print C;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    d.write(
        "qa_pcrs.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 60 resize 3;\n#X obj 20 100 s cx;\n\
         #X obj 200 20 r cx;\n#X obj 200 60 clone pcrs_c 2;\n#X obj 300 20 osc~ 440;\n#X obj 300 100 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n",
    );
    let text = "`clone pcrs_c 2` takes messages known only at run time from `r cx` (line 5): pdlang drops `fwd` \
                and `resize`, and a `bang` or a bare `list` after `all`, `next` or `this` (vanilla Pd forwards, \
                resizes or sends the bang), and reads a bare `set` or `set symbol ...` as phase 0 (Pd keeps the \
                phase)";
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let quiet = "-Wno-queue-fallback";
        let (rc, _, err) = drive_in(&d, &[mode, quiet, "qa_pcrs.pd", "-o", "q.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            err.lines().collect::<Vec<_>>(),
            vec![
                format!(
                    "qa_pcrs.pd:6:15: warning: {} [-Wclone-run-time-source]",
                    text
                ),
                "#X obj 200 60 clone pcrs_c 2;".to_string(),
                "              ^".to_string(),
            ],
            "{}",
            mode
        );
        let (rc, _, err) = drive_in(
            &d,
            &[
                mode,
                quiet,
                "qa_pcrs.pd",
                "-o",
                "e.o",
                "-Werror=clone-run-time-source",
            ],
        );
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            err.contains(&format!(
                "qa_pcrs.pd:6:15: error: {} [-Werror,-Wclone-run-time-source]",
                text
            )),
            "{}",
            err
        );
        assert!(!d.0.join("e.o").exists());
        let (rc, _, err) = drive_in(
            &d,
            &[
                mode,
                quiet,
                "qa_pcrs.pd",
                "-o",
                "n.o",
                "-Wno-clone-run-time-source",
            ],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
    }
    d.write(
        "qa_pcrm.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 60 1 7;\n\
         #X obj 20 140 clone pcrs_c 2;\n#X obj 300 20 osc~ 440;\n#X obj 300 100 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, _, err) = drive_in(&d, &[mode, "qa_pcrm.pd", "-o", "m.o"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(!err.contains("clone-run-time-source"), "{}: {}", mode, err);
    }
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
        err.starts_with("c.pd:4:14: error: unknown object class 'oscc~' [unknown-class]\n"),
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

/// `tests/tools/gen_sounds.py`'s `m16.wav`: WAVE PCM, 1 channel, 16 bit, 44100 Hz, 1000
/// frames of `(i % 200 - 100) * 256`.
fn m16_wav() -> Vec<u8> {
    let data: Vec<u8> = (0..1000i32)
        .flat_map(|i| (((i % 200 - 100) * 256) as i16).to_le_bytes())
        .collect();
    let mut v = b"RIFF".to_vec();
    v.extend((36 + data.len() as u32).to_le_bytes());
    v.extend(b"WAVEfmt ");
    for x in [16u32, 1 | (1 << 16), 44100, 88200, 2 | (16 << 16)] {
        v.extend(x.to_le_bytes());
    }
    v.extend(b"data");
    v.extend((data.len() as u32).to_le_bytes());
    v.extend(data);
    v
}

/// The soundfiler-embed probe (`crates/pdlang-driver/testdata/soundfiler-embed/p317_play.pd`) laid out as `row/p317_play.pd`
/// beside `snd/m16.wav` in `d`.
fn soundfiler_row(d: &Dir) {
    let probe = format!(
        "{}/testdata/soundfiler-embed/p317_play.pd",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::create_dir_all(d.0.join("row")).unwrap();
    std::fs::create_dir_all(d.0.join("snd")).unwrap();
    std::fs::copy(&probe, d.0.join("row/p317_play.pd")).unwrap();
    std::fs::write(d.0.join("snd/m16.wav"), m16_wav()).unwrap();
}

/// `-fembed-files` (and `--embed-file=` naming the same file): the read's table becomes the file's 1000 frames, Pd's
/// floats, in the object's constant table; the compile warns `soundfile-embedded` at the soundfiler, which
/// `-Wno-` silences and `-Werror=` makes the error. In both pd modes.
#[test]
fn an_embedded_read_fills_the_table_from_the_file() {
    let d = Dir::new("sfembed");
    soundfiler_row(&d);
    // Pd's table after the read (each 16-bit value / 32768, exact).
    let want: Vec<u32> = (0..1000)
        .map(|i| (((i % 200) - 100) as f32 * 256.0 / 32768.0).to_bits())
        .collect();
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        for flag in ["-fembed-files", "--embed-file=snd/m16.wav"] {
            let (rc, _, err) = drive_in(
                &d,
                &[
                    mode,
                    flag,
                    "row/p317_play.pd",
                    "-S",
                    "-emit-llvm",
                    "-o",
                    "o.ll",
                ],
            );
            assert_eq!(rc, 0, "{} {}: {}", mode, flag, err);
            assert_eq!(
                joined(&err),
                vec![
                    "row/p317_play.pd:4:14: warning: `soundfiler` (object 2): embedding 'row/../snd/m16.wav' (1000 \
                     frames, 1 channels, 4000 bytes in the object) for table 't' [-Wsoundfile-embedded]"
                        .to_string()
                ],
                "{} {}",
                mode,
                flag
            );
            let ir = std::fs::read_to_string(d.0.join("o.ll")).unwrap();
            let line = ir
                .lines()
                .find(|l| l.starts_with("@pdlang_tabsig.t = private"))
                .unwrap_or_else(|| panic!("no table t\n{}", ir));
            assert!(line.contains("[1000 x float]"), "{}", line);
            // `[1000 x float] [float -7.812500e-01, float ..., float 7.734375e-01], align 4`.
            let body = line.split_once("] [").map(|(_, r)| r).unwrap();
            let body = body.split_once(']').map(|(b, _)| b).unwrap();
            let got: Vec<u32> = body
                .split(", ")
                .map(|v| {
                    // LLVM writes a float as a decimal, `0x<f64 bits>` or `f0x<f32 bits>`.
                    let t = v.trim_start_matches("float ");
                    if let Some(h) = t.strip_prefix("f0x") {
                        u32::from_str_radix(h, 16).unwrap()
                    } else if let Some(h) = t.strip_prefix("0x") {
                        (f64::from_bits(u64::from_str_radix(h, 16).unwrap()) as f32).to_bits()
                    } else {
                        (t.parse::<f64>().unwrap_or_else(|_| panic!("{}", t)) as f32).to_bits()
                    }
                })
                .collect();
            assert_eq!(got, want, "{} {}", mode, flag);
        }
        let (rc, _, err) = drive_in(
            &d,
            &[
                mode,
                "-fembed-files",
                "-Wno-soundfile-embedded",
                "row/p317_play.pd",
                "-o",
                "o.o",
            ],
        );
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        let (rc, _, err) = drive_in(
            &d,
            &[
                mode,
                "-fembed-files",
                "-Werror=soundfile-embedded",
                "row/p317_play.pd",
                "-o",
                "e.o",
            ],
        );
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(err.contains("[-Werror,-Wsoundfile-embedded]"), "{}", err);
        assert!(!d.0.join("e.o").exists());
    }
}

/// Without the options (or with `-fno-embed-files` last) the read goes to the host: the object imports
/// `pdlang_host_load` and embeds nothing. In hvcc mode, with or without them, the soundfiler keeps its refusal word
/// for word; an `--embed-file` that is no file is an error, one that no read uses a warning.
#[test]
fn without_embedding_the_read_goes_to_the_host() {
    let d = Dir::new("sfplain");
    soundfiler_row(&d);
    let plain = drive_in(&d, &["-fcompat=libpd", "row/p317_play.pd", "-o", "o.o"]);
    assert_eq!(plain.0, 0, "{}", plain.2);
    assert!(!plain.2.contains("embed"), "{}", plain.2);
    let obj = std::fs::read(d.0.join("o.o")).unwrap();
    assert!(
        obj.windows(16).any(|w| w == b"pdlang_host_load"),
        "the object imports the host hook"
    );
    std::fs::remove_file(d.0.join("o.o")).unwrap();
    let off = drive_in(
        &d,
        &[
            "-fcompat=libpd",
            "-fembed-files",
            "-fno-embed-files",
            "row/p317_play.pd",
            "-o",
            "o.o",
        ],
    );
    assert_eq!(off, plain);
    std::fs::remove_file(d.0.join("o.o")).unwrap();
    let hv = drive_in(&d, &["-fcompat=hvcc", "row/p317_play.pd", "-o", "o.o"]);
    assert_eq!(hv.0, EXIT_ERROR);
    let hv_embed = drive_in(
        &d,
        &[
            "-fcompat=hvcc",
            "-fembed-files",
            "row/p317_play.pd",
            "-o",
            "o.o",
        ],
    );
    assert_eq!(hv_embed, hv);
    assert!(!d.0.join("o.o").exists());
    let (rc, _, err) = drive_in(
        &d,
        &["--embed-file=snd/none.wav", "row/p317_play.pd", "-o", "o.o"],
    );
    assert_eq!(
        (rc, err.as_str()),
        (EXIT_ERROR, "pdlang: error: no such file: 'snd/none.wav'\n")
    );
    d.write("other.wav", "x");
    let (rc, _, err) = drive_in(
        &d,
        &[
            "-fembed-files",
            "--embed-file=other.wav",
            "row/p317_play.pd",
            "-o",
            "o.o",
        ],
    );
    assert_eq!(rc, 0, "{}", err);
    assert_eq!(
        joined(&err)[1],
        "row/p317_play.pd: warning: --embed-file 'other.wav' is not used: no load-time read names it \
         [-Wunused-embed-file]",
        "{}",
        err
    );
}

// ---- host receivers: which receives the public driver exposes to the host -------------------------------------------

/// A sounding tail (`osc~` -> `dac~`) after `boxes` (which hold `n` boxes and their connections), so the patch compiles.
fn hr_patch(boxes: &str, n: usize) -> String {
    format!(
        "#N canvas 0 50 450 300 12;\n{}#X obj 200 30 osc~ 440;\n#X obj 200 80 dac~;\n#X connect {} 0 {} 0;\n",
        boxes,
        n,
        n + 1
    )
}

/// `[r pin] -> [print]`, nothing sends to `pin` (the static route).
const HR_PIN: &str = "#X obj 30 30 r pin;\n#X obj 30 60 print got;\n#X connect 0 0 1 0;\n";
/// The same with a `metro` (the run-time queue).
const HR_PIN_Q: &str = "#X obj 30 30 r pin;\n#X obj 30 60 print got;\n#X obj 100 30 loadbang;\n\
                        #X obj 100 60 metro 100;\n#X obj 100 90 print tick;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                        #X connect 3 0 4 0;\n";
/// `[metro] -> [s x]`, `[r x] -> [print]`: a receive with an in-patch sender.
const HR_SENT: &str = "#X obj 30 30 loadbang;\n#X obj 30 60 metro 100;\n#X obj 30 90 s x;\n#X obj 100 30 r x;\n\
                       #X obj 100 60 print got;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";

/// Compile `text` (pdlang mode unless `flags` give one) to `-O0` LLVM IR with `flags`: (status, stderr, the IR). At
/// `-O0` `pdlang_send`'s index table stays a global, which [`hr_target`] reads.
fn hr_ir(d: &Dir, text: &str, flags: &[&str]) -> (u8, String, String) {
    d.write("hr.pd", text);
    let _ = std::fs::remove_file(d.0.join("hr.ll"));
    let mut a = vec!["-S", "-emit-llvm", "-O0", "hr.pd", "-o", "hr.ll"];
    a.extend_from_slice(flags);
    let (rc, _, err) = drive_in(d, &a);
    let ir = std::fs::read_to_string(d.0.join("hr.ll")).unwrap_or_default();
    (rc, err, ir)
}

/// Is `name` a `pdlang_send` target of `ir`: has its descriptor entry `@pi.<i>` a host target (a non-negative word
/// `i` of `pdlang_send`'s index table, `@pdlang_send.tab`)? Every ctx module defines `pdlang_send`; the stub of
/// a patch without a host receiver has no table, so it has no target.
fn hr_target(ir: &str, name: &str) -> bool {
    assert!(
        ir.is_empty() || ir.contains("@pdlang_send("),
        "pdlang_send defined"
    );
    let Some(i) = ir.lines().find_map(|l| {
        let rest = l.strip_prefix("@pi.")?;
        let (i, tail) = rest.split_once(".name ")?;
        tail.contains(&format!("c\"{}\\00\"", name))
            .then(|| i.parse::<usize>().ok())?
    }) else {
        return false;
    };
    let Some(tab) = ir.lines().find(|l| l.starts_with("@pdlang_send.tab = ")) else {
        return false;
    };
    let words: Vec<i64> = tab
        .rsplit_once('[')
        .map(|(_, w)| w.trim_end_matches(']'))
        .unwrap_or("")
        .split(',')
        .filter_map(|w| w.trim().strip_prefix("i32 ")?.parse().ok())
        .collect();
    words.get(i).is_some_and(|w| *w >= 0)
}

/// Has `ir` a `pdlang_param_info` entry named `name`?
fn hr_entry(ir: &str, name: &str) -> bool {
    ir.lines()
        .any(|l| l.starts_with("@pi.") && l.contains(&format!("c\"{}\\00\"", name)))
}

/// The receives the public driver exposes whatever the flags: an attributed receive, a MIDI input name and a value GUI's
/// receive nothing sends to. The plain ones (the GUI's) have a descriptor entry.
#[test]
fn attributed_midi_and_host_fed_gui_receives_are_host_entries() {
    let d = Dir::new("hr_always");
    let param = hr_patch(
        "#X obj 30 30 r vol @hv_param 0 1 0.5;\n#X obj 30 60 print got;\n#X connect 0 0 1 0;\n",
        2,
    );
    let (rc, err, ir) = hr_ir(&d, &param, &[]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(hr_target(&ir, "vol") && hr_entry(&ir, "vol"), "{}", ir);
    let midi = hr_patch(
        "#X obj 30 30 r __hv_notein;\n#X obj 30 60 print got;\n#X connect 0 0 1 0;\n",
        2,
    );
    let (rc, err, ir) = hr_ir(&d, &midi, &["-fcompat=hvcc"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(hr_target(&ir, "__hv_notein"));
    let gui = hr_patch(
        "#X floatatom 30 30 5 0 0 0 - freq - 0;\n#X obj 30 60 print got;\n#X connect 0 0 1 0;\n",
        2,
    );
    let (rc, err, ir) = hr_ir(&d, &gui, &[]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(hr_target(&ir, "freq") && hr_entry(&ir, "freq"));
    // The pd modes: an `hsl` whose send name is its receive name, or with no send name and no connection out, beside a
    // plain `[r vol]` (rjlib's pd/soundoutput.pd): the GUI's receive name makes `vol` a host entry, with no warning.
    for send in ["vol", "empty"] {
        let gui = hr_patch(
            &format!(
                "#X obj 30 0 hsl 50 15 0 1 0 0 {} vol empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
                 #X obj 30 30 r vol;\n#X obj 30 60 print got;\n#X connect 1 0 2 0;\n",
                send
            ),
            3,
        );
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, err, ir) = hr_ir(&d, &gui, &[mode]);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {}", send, mode);
            assert!(
                hr_target(&ir, "vol") && hr_entry(&ir, "vol"),
                "{} {}",
                send,
                mode
            );
        }
    }
}

/// A named receive (`--host-receive`, a comma list or repeated) and every receive with `--host-receive-all` are host entries
/// with a descriptor entry; a receive with an in-patch sender too when it is named.
#[test]
fn named_receives_and_host_receive_all_are_host_entries() {
    let d = Dir::new("hr_named");
    for (text, flags) in [
        (hr_patch(HR_PIN, 2), &["--host-receive=pin"][..]),
        (
            hr_patch(HR_PIN, 2),
            &["--host-receive=a,pin", "--host-receive=b"][..],
        ),
        (hr_patch(HR_PIN, 2), &["--host-receive-all"][..]),
        (hr_patch(HR_PIN_Q, 5), &["--host-receive=pin"][..]),
        (hr_patch(HR_PIN_Q, 5), &["--host-receive-all"][..]),
    ] {
        let (rc, err, ir) = hr_ir(&d, &text, flags);
        assert_eq!(rc, 0, "{:?}: {}", flags, err);
        assert!(!err.contains("unexposed-receive"), "{:?}: {}", flags, err);
        assert!(hr_target(&ir, "pin") && hr_entry(&ir, "pin"), "{:?}", flags);
    }
    for flags in [&["--host-receive=x"][..], &["--host-receive-all"][..]] {
        let (rc, err, ir) = hr_ir(&d, &hr_patch(HR_SENT, 5), flags);
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", flags);
        assert!(hr_target(&ir, "x") && hr_entry(&ir, "x"), "{:?}", flags);
    }
}

/// A receive nothing sends to that is not exposed builds, on the static route and on the run-time queue, with one
/// `unexposed-receive` warning, no refusal and no host entry; a receive with an in-patch sender that is not exposed has no
/// entry and no warning.
#[test]
fn an_unexposed_receive_never_fires_and_has_no_entry() {
    let d = Dir::new("hr_unexposed");
    for (text, at) in [(hr_patch(HR_PIN, 2), 2), (hr_patch(HR_PIN_Q, 5), 2)] {
        for flags in [&[][..], &["--host-receive=got"][..]] {
            let (rc, err, ir) = hr_ir(&d, &text, flags);
            assert_eq!(rc, 0, "{}", err);
            let w: Vec<String> = joined(&err)
                .into_iter()
                .filter(|l| !l.contains("unused-host-receive"))
                .collect();
            assert_eq!(
                w,
                vec![format!(
                    "hr.pd:{}:14: warning: `r` (object 0): receive 'pin' has no sender and is not exposed to the host; \
                     it never fires (--host-receive=pin to expose it) [-Wunexposed-receive]",
                    at
                )],
                "{:?}",
                flags
            );
            assert!(!hr_target(&ir, "pin") && !hr_entry(&ir, "pin"));
        }
    }
    // `[r freq] -> [osc~]`: the receive never fires, so the oscillator keeps its argument (the static route takes it).
    let freq = "#N canvas 0 50 450 300 12;\n#X obj 30 30 r freq;\n#X obj 30 60 osc~ 440;\n#X obj 30 90 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let (rc, err, ir) = hr_ir(&d, freq, &[]);
    assert_eq!(rc, 0, "{}", err);
    assert!(err.contains("[-Wunexposed-receive]") && !hr_target(&ir, "freq"));
    let (rc, err, ir) = hr_ir(&d, &hr_patch(HR_SENT, 5), &[]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(!hr_target(&ir, "x") && !hr_entry(&ir, "x"));
}

/// A receive written `[r $0-freq]` on the root canvas: its `unexposed-receive` suggestion names it as the patch writes it,
/// shell-quoted, and `--host-receive=$0-freq` (the argv word the shell passes for `'$0-freq'`) exposes it: no warning, and
/// a host target with a descriptor entry under the expanded name. Inside an abstraction instance `$0` is the instance's
/// own number: the suggestion keeps the number, a note says why, the `$0` name exposes nothing there and the number
/// does. In each mode.
#[test]
fn a_dollar_zero_receive_is_suggested_as_written_and_exposed_by_it() {
    let d = Dir::new("hr_dollar0");
    let root = "#N canvas 0 50 450 300 12;\n#X obj 20 20 r \\$0-freq;\n#X obj 20 60 osc~;\n#X obj 20 100 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write(
        "phr_osc.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 20 20 r \\$0-freq;\n#X obj 20 60 osc~;\n#X obj 20 100 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    let main = "#N canvas 0 50 450 300 12;\n#X obj 20 20 phr_osc;\n#X obj 20 60 dac~;\n#X connect 0 0 1 0;\n";
    for mode in ["-fcompat=pdlang", "-fcompat=libpd", "-fcompat=hvcc"] {
        let (rc, err, ir) = hr_ir(&d, root, &[mode]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            joined(&err),
            vec!["hr.pd:2:14: warning: `r` (object 0): receive '1001-freq' has no sender and is not exposed to the \
                  host; it never fires (--host-receive='$0-freq' to expose it) [-Wunexposed-receive]"
                .to_string()],
            "{}",
            mode
        );
        assert!(!hr_target(&ir, "1001-freq"), "{}", mode);
        let (rc, err, ir) = hr_ir(&d, root, &[mode, "--host-receive=$0-freq"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        assert!(
            hr_target(&ir, "1001-freq") && hr_entry(&ir, "1001-freq"),
            "{}",
            mode
        );
        // A sub-patch of the root file shares the root's `$0`.
        let sub = "#N canvas 0 50 450 300 12;\n#N canvas 0 50 450 300 sub 0;\n#X obj 20 20 r \\$0-freq;\n\
                   #X obj 20 60 osc~;\n#X obj 20 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                   #X restore 20 20 pd sub;\n#X obj 20 60 dac~;\n#X connect 0 0 1 0;\n";
        let (rc, err, _) = hr_ir(&d, sub, &[mode]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(
            err.contains("(--host-receive='$0-freq' to expose it)"),
            "{}: {}",
            mode,
            err
        );
        let (rc, err, ir) = hr_ir(&d, sub, &[mode, "--host-receive=$0-freq"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        assert!(hr_target(&ir, "1001-freq"), "{}", mode);
        let inside = "phr_osc.pd:2:14: warning: `r` (object 0): receive '1002-freq' has no sender and is not exposed \
                      to the host; it never fires (--host-receive=1002-freq to expose it) [-Wunexposed-receive] \
                      object 0 is [r $0-freq] at canvas position (20, 20) in the abstraction instance [phr_osc] at \
                      hr.pd:2:14 `$0` is 1002 in this abstraction instance (each instance has its own): \
                      --host-receive names this receive by its number; a `$0` name is the root canvas's";
        let (rc, err, _) = hr_ir(&d, main, &[mode]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(joined(&err), vec![inside.to_string()], "{}", mode);
        let (rc, err, _) = hr_ir(&d, main, &[mode, "--host-receive=$0-freq"]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            joined(&err),
            vec![
                inside.to_string(),
                "hr.pd: warning: --host-receive '$0-freq' is not used: no receive of the patch has this name \
                 [-Wunused-host-receive]"
                    .to_string()
            ],
            "{}",
            mode
        );
        let (rc, err, ir) = hr_ir(&d, main, &[mode, "--host-receive=1002-freq"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        assert!(
            hr_target(&ir, "1002-freq") && hr_entry(&ir, "1002-freq"),
            "{}",
            mode
        );
    }
}

/// A `--host-receive` name no receive of the patch uses warns once, in command-line order; `-Wno-` and `-Werror=` apply to
/// both host-receive warnings.
#[test]
fn an_unused_host_receive_name_warns_and_the_w_flags_apply() {
    let d = Dir::new("hr_unused");
    let text = hr_patch(HR_PIN, 2);
    let (rc, err, ir) = hr_ir(
        &d,
        &text,
        &["--host-receive=pin,nope", "--host-receive=nope"],
    );
    assert_eq!(rc, 0);
    assert_eq!(
        joined(&err),
        vec!["hr.pd: warning: --host-receive 'nope' is not used: no receive of the patch has this name \
              [-Wunused-host-receive]"
            .to_string()],
    );
    assert!(hr_target(&ir, "pin"));
    let (rc, err, _) = hr_ir(
        &d,
        &text,
        &["--host-receive=nope", "-Wno-unused-host-receive"],
    );
    assert_eq!(rc, 0);
    assert_eq!(joined(&err).len(), 1, "{}", err);
    assert!(err.contains("[-Wunexposed-receive]"), "{}", err);
    let (rc, err, _) = hr_ir(&d, &text, &["-Wno-unexposed-receive"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let (rc, err, _) = hr_ir(&d, &text, &["-Werror=unexposed-receive"]);
    assert_eq!(rc, EXIT_ERROR);
    assert!(err.contains("[-Werror,-Wunexposed-receive]"), "{}", err);
    assert!(!d.0.join("hr.ll").exists());
    let (rc, err, _) = hr_ir(
        &d,
        &text,
        &["--host-receive=pin,nope", "-Werror=unused-host-receive"],
    );
    assert_eq!(rc, EXIT_ERROR);
    assert!(err.contains("[-Werror,-Wunused-host-receive]"), "{}", err);
    // An empty name is a usage error.
    for bad in ["--host-receive=", "--host-receive=a,,b"] {
        let (rc, _, err) = drive_in(&d, &["hr.pd", "-o", "hr.o", bad]);
        assert_eq!(rc, EXIT_ERROR, "{}", bad);
        assert!(err.contains("--host-receive"), "{}", err);
    }
}

/// `--host-send`: a named plain send calls `pdlang_host_send` (the IR declares and calls it) and has a type-5
/// descriptor entry; a name no send of the patch uses warns once (`unused-host-send`), which `-Wno-` and `-Werror=`
/// apply to; an empty name is a usage error; and with no flag the object has no hook.
#[test]
fn host_send_names_a_plain_send_and_an_unused_name_warns() {
    let d = Dir::new("hs_flag");
    let text = hr_patch(HR_SENT, 5);
    let (rc, err, ir) = hr_ir(&d, &text, &[]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert!(
        !ir.contains("@pdlang_host_send("),
        "no hook without the flag"
    );
    let (rc, err, ir) = hr_ir(&d, &text, &["--host-send=x,nope", "--host-send=nope"]);
    assert_eq!(rc, 0);
    assert_eq!(
        joined(&err),
        vec![
            "hr.pd: warning: --host-send 'nope' is not used: no send of the patch has this name \
             [-Wunused-host-send]"
                .to_string()
        ],
    );
    assert!(ir.contains("call void @pdlang_host_send("), "{}", ir);
    assert!(ir.contains("c\"x\\00\""), "the entry's name");
    let (rc, err, _) = hr_ir(&d, &text, &["--host-send=nope", "-Wno-unused-host-send"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let (rc, err, _) = hr_ir(&d, &text, &["--host-send=nope", "-Werror=unused-host-send"]);
    assert_eq!(rc, EXIT_ERROR);
    assert!(err.contains("[-Werror,-Wunused-host-send]"), "{}", err);
    for bad in ["--host-send=", "--host-send=a,,b"] {
        let (rc, _, err) = drive_in(&d, &["hr.pd", "-o", "hr.o", bad]);
        assert_eq!(rc, EXIT_ERROR, "{}", bad);
        assert!(err.contains("--host-send"), "{}", err);
    }
}

/// `--host-send` and a send nothing feeds, in each mode: an unfed `[s x]` is no use of `x` (it never sends), so the
/// name warns `unused-host-send` once, saying no message reaches the sends of the name, and the IR equals the build
/// without the flag (no entry, hook or run-time queue); a `[loadbang] -> [s x]` calls the hook with no warning; a fed
/// and an unfed `[s x]` together use the name.
#[test]
fn host_send_an_unfed_send_is_no_use() {
    let d = Dir::new("hs_unfed");
    let unfed = hr_patch("#X obj 30 30 s x;\n", 1);
    let fed = hr_patch(
        "#X obj 30 30 loadbang;\n#X obj 30 60 s x;\n#X connect 0 0 1 0;\n",
        2,
    );
    let pair = hr_patch(
        "#X obj 30 30 loadbang;\n#X obj 30 60 s x;\n#X obj 100 60 s x;\n#X connect 0 0 1 0;\n",
        3,
    );
    let warn = "hr.pd: warning: --host-send 'x' is not used: no message reaches the patch's sends to this name \
                [-Wunused-host-send]"
        .to_string();
    for mode in ["-fcompat=pdlang", "-fcompat=libpd", "-fcompat=hvcc"] {
        let (rc, err, plain) = hr_ir(&d, &unfed, &[mode]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        let (rc, err, ir) = hr_ir(&d, &unfed, &[mode, "--host-send=x"]);
        assert_eq!(rc, 0, "{}", mode);
        assert_eq!(joined(&err), vec![warn.clone()], "{}", mode);
        assert_eq!(
            ir, plain,
            "{}: the unfed send's IR moved with the flag",
            mode
        );
        assert!(!ir.contains("@pdlang_host_send("), "{}", mode);
        for text in [&fed, &pair] {
            let (rc, err, ir) = hr_ir(&d, text, &[mode, "--host-send=x"]);
            assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
            assert!(
                ir.contains("call void @pdlang_host_send("),
                "{}: {}",
                mode,
                ir
            );
            assert!(ir.contains("c\"x\\00\""), "{}: the entry's name", mode);
        }
    }
}

/// `--host-send` and a message box nothing feeds, in each mode: its `;` part to `x` never sends, so the name warns
/// `unused-host-send` once, saying no message reaches the sends of the name, and the IR equals the build without the
/// flag; the same for an `[s x]` only such a box feeds (`[1( -> [s x]`). A box starting with `;` (`[; x 1(`) and one
/// with a local part (`[0 \; x 1(`) both: hvcc mode reads the first as a local message `x 1`, so only the second has
/// a `;` part there, and the first's warning says the patch has no send of the name. In libpd / pdlang mode under
/// `-fhost-gui` the host can click the box (`pdlang_box_click`), so its `;` part is a use and calls the hook. The fed
/// forms are uses.
#[test]
fn host_send_a_message_box_counts_only_when_it_can_send() {
    let d = Dir::new("hs_msgunfed");
    let semi = hr_patch("#X msg 30 30 \\; x 1;\n", 1);
    let local = hr_patch("#X msg 30 30 0 \\; x 1;\n", 1);
    let chain = hr_patch(
        "#X msg 30 30 1;\n#X obj 30 60 s x;\n#X connect 0 0 1 0;\n",
        2,
    );
    let warn = |why: &str| {
        format!(
            "hr.pd: warning: --host-send 'x' is not used: {} [-Wunused-host-send]",
            why
        )
    };
    let unreached = warn("no message reaches the patch's sends to this name");
    let none = warn("no send of the patch has this name");
    for mode in ["-fcompat=pdlang", "-fcompat=libpd", "-fcompat=hvcc"] {
        for text in [&semi, &local, &chain] {
            let (rc, err, plain) = hr_ir(&d, text, &[mode]);
            assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
            let (rc, err, ir) = hr_ir(&d, text, &[mode, "--host-send=x"]);
            assert_eq!(rc, 0, "{}", mode);
            let want = if mode == "-fcompat=hvcc" && text == &semi {
                &none
            } else {
                &unreached
            };
            assert_eq!(joined(&err), vec![want.clone()], "{}: {}", mode, text);
            assert_eq!(ir, plain, "{}: the IR moved with the flag: {}", mode, text);
        }
    }
    for mode in ["-fcompat=pdlang", "-fcompat=libpd"] {
        let (rc, err, ir) = hr_ir(&d, &semi, &[mode, "--host-send=x", "-fhost-gui"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        assert!(
            ir.contains("call void @pdlang_host_send("),
            "{}: {}",
            mode,
            ir
        );
        assert!(ir.contains("c\"x\\00\""), "{}: the entry's name", mode);
    }
    // A message box a connection enters: its `;` part to `x`, and an `[s x]` it feeds, are uses (the hook is called,
    // no warning): `[loadbang] -> [; x 1(` and `[loadbang] -> [1( -> [s x]` in every mode but the first in hvcc mode,
    // where hvcc reads `[; x 1(` as the local message `x 1` (its `PdMessageObject` drops the empty part before the
    // `;`), which sends to no name, so the name warns there.
    let semi = hr_patch(
        "#X obj 30 30 loadbang;\n#X msg 30 60 \\; x 1;\n#X connect 0 0 1 0;\n",
        2,
    );
    let chain = hr_patch(
        "#X obj 30 30 loadbang;\n#X msg 30 60 1;\n#X obj 30 90 s x;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        3,
    );
    for mode in ["-fcompat=pdlang", "-fcompat=libpd", "-fcompat=hvcc"] {
        for text in [&semi, &chain] {
            let (rc, err, ir) = hr_ir(&d, text, &[mode, "--host-send=x"]);
            if mode == "-fcompat=hvcc" && text == &semi {
                assert_eq!(rc, 0);
                assert_eq!(joined(&err), vec![none.clone()]);
                assert!(!ir.contains("@pdlang_host_send("));
                continue;
            }
            assert_eq!((rc, err.as_str()), (0, ""), "{}: {}", mode, text);
            assert!(
                ir.contains("call void @pdlang_host_send("),
                "{}: {}",
                mode,
                ir
            );
            assert!(ir.contains("c\"x\\00\""), "{}: the entry's name", mode);
        }
    }
}

/// `--host-send=x -fhost-gui` in libpd / pdlang mode and a message box nothing feeds with a local part and `;` parts
/// to `x` (`[0 \; x 1(`, `[0 \; x 1 \; x 2(`, and `[; x 1 \; x 2(` with two parts and no local one): the host's click
/// (`pdlang_box_click`) runs every part, as Pd's `message_click` does, so the name is used (no warning) and its hook
/// is called. The click's order and values are the suite's phab_hsgui row (tests/cases/hostabi.mk).
#[test]
fn host_send_a_clicked_box_sends_each_part() {
    let d = Dir::new("hs_msgclick");
    let boxes = ["0 \\; x 1", "0 \\; x 1 \\; x 2", "\\; x 1 \\; x 2"];
    for mode in ["-fcompat=pdlang", "-fcompat=libpd"] {
        for b in boxes {
            let text = hr_patch(&format!("#X msg 30 30 {};\n", b), 1);
            let (rc, err, ir) = hr_ir(&d, &text, &[mode, "--host-send=x", "-fhost-gui"]);
            assert_eq!((rc, err.as_str()), (0, ""), "{}: {}", mode, b);
            assert!(
                ir.contains("call void @pdlang_host_send("),
                "{}: {}: {}",
                mode,
                b,
                ir
            );
            assert!(
                ir.contains("c\"x\\00\""),
                "{}: {}: the entry's name",
                mode,
                b
            );
        }
    }
}

/// A patch on the host-parameter route only through `--host-send` (no extern box) whose control part meets the
/// signal graph in a way the queue does not lower is refused with the coupling's cause, not a compiler panic: in
/// hvcc mode, a control edge into the phase inlet of a signal-frequency `phasor~` (the pd modes' queue sets that
/// phase, so they build it).
#[test]
fn host_send_with_a_signal_coupling_the_queue_refuses_is_an_error() {
    let d = Dir::new("hs_couple");
    let text = "#N canvas 0 0 400 300 12;\n#X obj 10 10 loadbang;\n#X obj 10 40 s x;\n#X obj 120 10 r x;\n\
                #X obj 10 100 noise~;\n#X obj 10 140 phasor~ 1;\n#X obj 10 180 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let (rc, err, _) = hr_ir(&d, text, &["-fcompat=hvcc"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let (rc, err, _) = hr_ir(&d, text, &["--host-send=x"]);
    assert_eq!(rc, 0, "{}", err);
    let (rc, err, _) = hr_ir(&d, text, &["-fcompat=hvcc", "--host-send=x"]);
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(
        err.contains("error: ") && err.contains("`phasor~` (object 4) inlet 1"),
        "{}",
        err
    );
}

/// ELSE's `sr~` / `nyquist~` in the root file: known in the pd modes as `else/<class>` (the desugaring lowers them,
/// with no descriptor), an unknown class in hvcc mode.
#[test]
fn else_sr_in_the_root_file_is_known_in_the_pd_modes() {
    for class in ["else/sr~ -khz", "else/nyquist~"] {
        let d = Dir::new("else_sr_root");
        d.write(
            "l.pd",
            &format!(
                "#N canvas 0 0 400 300 10;\n#X obj 30 40 {};\n#X obj 30 70 print a;\n#X connect 0 0 1 0;\n",
                class
            ),
        );
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", mode]);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {}", class, mode);
        }
        let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "y.o", "-fcompat=hvcc"]);
        assert_eq!(rc, 1, "{}", class);
        assert!(err.contains("[unknown-class]"), "{}", err);
    }
}
