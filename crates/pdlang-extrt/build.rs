//! Compiles the C externals runtime, `externals/extrt/extrt.c`, to LLVM bitcode for the native target (the triple
//! pdlang is built for), wasm32-wasip1 and thumbv7em-none-eabihf, with the clang of the LLVM pdlang links
//! (`$LLVM_SYS_231_PREFIX/bin/clang`, or `PDLANG_EXTRT_CLANG`), and writes `$OUT_DIR/extrt_consts.inc`, which `src/lib.rs`
//! includes: each target's bitcode, or `None` where it could not be built. With no clang there is no runtime at all,
//! and pdlang emits a patch object without one.
//!
//! Unset, the tools are found as the user's own build would find them: clang from `llvm-config --bindir` (the
//! `llvm-config` on the PATH, else Homebrew's `llvm`), newlib from the sysroot of the `arm-none-eabi-gcc` in
//! `ARM_GNU_BIN` or on the PATH, and wasi-sdk at `/opt/wasi-sdk`.
//!
//! The flags are `externals/build.sh`'s for each target, so the runtime behaves as that script's library does:
//! wasm32 with wasi-sdk's sysroot and `-mexception-handling` (the runtime leaves a refused allocation by `longjmp`);
//! thumbv7em with newlib's headers and the `extrtflags` words of build.sh's `arm)` case (read from the script), at
//! `-Os -fshort-enums`: gcc's arm-none-eabi enums, which the class libraries are built with, are as small as their
//! values, and `-Wno-varargs`, because `-Werror` would then refuse `class_new`'s `va_start` after a `t_atomtype`.
//! The native build is position-independent, as pdlang's native objects are.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The output of a command that succeeds, trimmed; `None` when it cannot run or fails.
fn output_of(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// The bin directory of the LLVM on the PATH (`llvm-config`), else of Homebrew's keg-only `llvm`.
fn llvm_bindir() -> Option<PathBuf> {
    if let Some(d) = output_of("llvm-config", &["--bindir"]) {
        return Some(PathBuf::from(d));
    }
    let prefix = output_of("brew", &["--prefix", "llvm"])?;
    let config = Path::new(&prefix).join("bin/llvm-config");
    output_of(config.to_str()?, &["--bindir"]).map(PathBuf::from)
}

/// The sysroot (newlib) of the `arm-none-eabi-gcc` in `ARM_GNU_BIN`, as `externals/build.sh` runs it, or on the PATH.
fn arm_gnu_sysroot() -> Option<PathBuf> {
    let gcc = match env::var("ARM_GNU_BIN") {
        Ok(d) => Path::new(&d)
            .join("arm-none-eabi-gcc")
            .display()
            .to_string(),
        Err(_) => "arm-none-eabi-gcc".into(),
    };
    output_of(&gcc, &["-print-sysroot"]).map(PathBuf::from)
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ext = manifest.join("../../externals");
    let src = ext.join("extrt/extrt.c");
    let inc = ext.join("include");
    let build_sh = ext.join("build.sh");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    for p in [&src, &inc, &build_sh] {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    for v in [
        "PDLANG_EXTRT_CLANG",
        "LLVM_SYS_231_PREFIX",
        "WASI_SDK",
        "ARM_GNU",
        "ARM_GNU_BIN",
        "PATH",
    ] {
        println!("cargo:rerun-if-env-changed={}", v);
    }

    let source = fs::read_to_string(&src).expect("externals/extrt/extrt.c");
    let abi = abi_of(&source);
    let arm_words = arm_runtime_flags(&fs::read_to_string(&build_sh).expect("externals/build.sh"));

    let clang = match env::var("PDLANG_EXTRT_CLANG") {
        Ok(c) => Some(PathBuf::from(c)),
        Err(_) => match env::var("LLVM_SYS_231_PREFIX") {
            Ok(p) => Some(Path::new(&p).join("bin/clang")),
            Err(_) => llvm_bindir().map(|d| d.join("clang")),
        },
    };
    let clang = clang.filter(|c| c.is_file());
    if clang.is_none() {
        println!(
            "cargo:warning=pdlang-extrt: no clang at $PDLANG_EXTRT_CLANG, $LLVM_SYS_231_PREFIX/bin/clang or \
             `llvm-config --bindir`: pdlang is built without the externals runtime"
        );
    }

    let native_triple = env::var("TARGET").expect("TARGET");
    let wasi = PathBuf::from(env::var("WASI_SDK").unwrap_or_else(|_| "/opt/wasi-sdk".into()));
    let sysroot = wasi.join("share/wasi-sysroot");
    let newlib = match env::var("ARM_GNU") {
        Ok(p) => Path::new(&p).join("arm-none-eabi/include"),
        Err(_) => arm_gnu_sysroot()
            .map(|r| r.join("include"))
            .unwrap_or_else(|| PathBuf::from("/opt/arm-gnu/arm-none-eabi/include")),
    };

    let native_flags = vec![
        format!("--target={}", native_triple),
        "-O2".into(),
        "-fPIC".into(),
    ];
    let wasm_flags = vec![
        "--target=wasm32-wasip1".into(),
        format!("--sysroot={}", sysroot.display()),
        "-mexception-handling".into(),
        "-O2".into(),
    ];
    let mut arm_flags: Vec<String> = [
        "--target=thumbv7em-none-eabihf",
        "-mcpu=cortex-m4",
        "-mfpu=fpv4-sp-d16",
        "-mfloat-abi=hard",
        "-Os",
        "-fshort-enums",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    arm_flags.push("-isystem".into());
    arm_flags.push(newlib.display().to_string());
    arm_flags.extend(arm_words.iter().cloned());
    // after build.sh's -Werror, which would refuse the varargs warning -fshort-enums brings
    arm_flags.push("-Wno-varargs".into());

    let mut consts = Vec::new();
    // (the constant, its flags, whether the target takes a runtime, the directory its build needs)
    let targets = [
        // a Mach-O object cannot carry the runtime's COMDAT groups
        (
            "NATIVE",
            native_flags,
            !native_triple.contains("apple"),
            None,
        ),
        ("WASM32", wasm_flags, true, Some(sysroot.clone())),
        ("THUMBV7EM", arm_flags, true, Some(newlib.clone())),
    ];
    for (name, flags, takes, needs) in targets {
        let bc = out.join(format!("extrt-{}.bc", name.to_lowercase()));
        let built = match (&clang, needs) {
            (None, _) => false,
            _ if !takes => false,
            (Some(_), Some(dir)) if !dir.is_dir() => {
                println!(
                    "cargo:warning=pdlang-extrt: {} missing: pdlang is built without the {} externals runtime",
                    dir.display(),
                    name.to_lowercase()
                );
                false
            }
            (Some(cc), _) => {
                compile(cc, &flags, &inc, &src, &bc);
                true
            }
        };
        consts.push(if built {
            format!(
                "pub(crate) const {}: Option<&[u8]> = Some(include_bytes!({:?}));\n",
                name,
                bc.display().to_string()
            )
        } else {
            format!("pub(crate) const {}: Option<&[u8]> = None;\n", name)
        });
    }

    let mut rs = String::new();
    rs.push_str(&format!("pub(crate) const ABI: u32 = {};\n", abi));
    rs.push_str(&format!(
        "pub(crate) const NATIVE_TRIPLE: &str = {:?};\n",
        native_triple
    ));
    rs.push_str(&format!(
        "pub(crate) const THUMBV7EM_DEVICE_FLAGS: &[&str] = &{:?};\n",
        arm_words
    ));
    for c in consts {
        rs.push_str(&c);
    }
    fs::write(out.join("extrt_consts.inc"), rs)
        .expect("the runtime's constants written to OUT_DIR");
}

/// The value of `#define EXTRT_ABI <n>` in extrt.c.
fn abi_of(source: &str) -> u32 {
    source
        .lines()
        .find_map(|l| l.trim().strip_prefix("#define EXTRT_ABI "))
        .and_then(|v| v.trim().parse().ok())
        .expect("extrt.c defines EXTRT_ABI as a number")
}

/// The `-D` / `-W` words of the `extrtflags=` lines of build.sh's `arm)` case, in order.
fn arm_runtime_flags(script: &str) -> Vec<String> {
    let case = script
        .split("\narm)\n")
        .nth(1)
        .and_then(|rest| rest.split(";;").next())
        .expect("externals/build.sh has an `arm)` case");
    let words: Vec<String> = case
        .lines()
        .filter_map(|l| l.trim().strip_prefix("extrtflags=\""))
        .flat_map(|l| l.trim_end_matches('"').split_whitespace())
        .filter(|w| w.starts_with("-D") || w.starts_with("-W"))
        .map(|w| w.to_string())
        .collect();
    assert!(
        words.iter().any(|w| w == "-DEXTRT_NO_STDIO"),
        "externals/build.sh's arm case sets no -DEXTRT_NO_STDIO in extrtflags: {:?}",
        words
    );
    words
}

fn compile(clang: &Path, flags: &[String], inc: &Path, src: &Path, bc: &Path) {
    let o = Command::new(clang)
        .args(flags)
        .arg("-std=c99")
        .arg("-I")
        .arg(inc)
        .args(["-emit-llvm", "-c"])
        .arg(src)
        .arg("-o")
        .arg(bc)
        .output()
        .unwrap_or_else(|e| panic!("{}: {}", clang.display(), e));
    if !o.status.success() {
        panic!(
            "{} {:?}: the externals runtime does not compile:\n{}",
            clang.display(),
            flags,
            String::from_utf8_lossy(&o.stderr)
        );
    }
}
