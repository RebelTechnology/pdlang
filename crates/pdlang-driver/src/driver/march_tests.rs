//! `-march=<cpu>`: the parse (the last flag wins, in any position), `native`, an unknown CPU (clang's
//! wording), a non-host target, the `render-emit-*` commands' copy, and the CPU reaching the code
//! generator (a fused `*~` -> `+~` in hvcc mode is one `vfmadd` with an FMA CPU, an `fmaf` call on x86-64).

use super::*;
use crate::driver::run_io;

const HOST: &str = "x86_64-pc-linux-gnu";

fn p(a: &[&str], host: &str) -> Result<Parsed, UsageError> {
    let v: Vec<String> = a.iter().map(|s| s.to_string()).collect();
    parse(&v, host)
}

fn cpu(a: &[&str]) -> Option<String> {
    match p(a, HOST).expect("parses") {
        Parsed::Compile(o) => o.cpu,
        other => panic!("not a compile: {:?}", other),
    }
}

fn error(a: &[&str], host: &str) -> UsageError {
    p(a, host).expect_err("is an error")
}

#[test]
fn march_names_the_native_cpu_and_the_last_one_wins() {
    assert_eq!(cpu(&["x.pd"]), None);
    assert_eq!(cpu(&["-march=x86-64", "x.pd"]), Some("x86-64".to_string()));
    assert_eq!(
        cpu(&["x.pd", "-march=haswell"]),
        Some("haswell".to_string())
    );
    assert_eq!(
        cpu(&["-march=haswell", "-march=x86-64-v2", "x.pd"]),
        Some("x86-64-v2".to_string())
    );
    // The host triple named as the target is the native target.
    assert_eq!(
        cpu(&["-march=znver4", "--target", HOST, "x.pd"]),
        Some("znver4".to_string())
    );
    // Every CPU of the list is accepted.
    for c in pdlang_codegen::X86_64_CPUS {
        assert_eq!(
            cpu(&[&format!("-march={}", c), "x.pd"]),
            Some(c.to_string())
        );
    }
}

#[test]
fn march_native_is_the_host_cpu() {
    assert_eq!(cpu(&["-march=native", "x.pd"]), None);
    assert_eq!(cpu(&["-march=x86-64", "-march=native", "x.pd"]), None);
    // On any host, also one whose CPU names pdlang does not list.
    match p(&["-march=native", "x.pd"], "aarch64-unknown-linux-gnu").expect("parses") {
        Parsed::Compile(o) => assert_eq!(o.cpu, None),
        other => panic!("not a compile: {:?}", other),
    }
}

#[test]
fn an_unknown_cpu_is_refused_in_clangs_words() {
    let e = error(&["-march=foo", "x.pd"], HOST);
    assert_eq!(e.message, "unknown target CPU 'foo'");
    assert_eq!(e.notes.len(), 1);
    assert!(
        e.notes[0].starts_with("valid target CPU values are: nocona, core2, penryn, "),
        "{}",
        e.notes[0]
    );
    assert!(e.notes[0].ends_with(", x86-64, x86-64-v2, x86-64-v3, x86-64-v4"));
    // LLVM's own names outside clang's x86_64 list (32-bit CPUs, `generic`, the `_` spellings).
    for c in ["i686", "generic", "goldmont_plus", "Haswell", ""] {
        assert_eq!(
            error(&[&format!("-march={}", c), "x.pd"], HOST).message,
            format!("unknown target CPU '{}'", c)
        );
    }
    // A host that is not x86_64: only native.
    let e = error(&["-march=x86-64", "x.pd"], "aarch64-unknown-linux-gnu");
    assert_eq!(e.message, "unknown target CPU 'x86-64'");
    assert_eq!(
        e.notes,
        vec![
            "pdlang knows the CPU names of x86_64 hosts only; on this host \
              (aarch64-unknown-linux-gnu) the value is native"
                .to_string()
        ]
    );
    // clang's `-march` is joined only.
    assert_eq!(
        error(&["-march", "x86-64", "x.pd"], HOST).message,
        "unknown argument: '-march'"
    );
}

#[test]
fn march_with_a_non_host_target_is_refused() {
    for (a, triple) in [
        (
            &["--target=wasm32", "-march=x86-64", "x.pd"][..],
            "wasm32-unknown-unknown",
        ),
        (
            &["-march=native", "--target=wasm32", "x.pd"][..],
            "wasm32-unknown-unknown",
        ),
        (
            &[
                "-march=cortex-m4",
                "--target",
                "thumbv7em-none-eabihf",
                "x.pd",
            ][..],
            "thumbv7em-none-eabihf",
        ),
    ] {
        let e = error(a, HOST);
        assert_eq!(
            e.message,
            format!("unsupported option '-march=' for target '{}'", triple)
        );
        assert!(e.notes.is_empty());
    }
}

#[test]
fn help_names_march() {
    // A reference flag: in `--help-all`, not in the short `--help`.
    assert!(HELP_ALL.contains("-march=<cpu>"));
    assert!(!HELP.contains("-march"));
    assert!(HELP_ALL.lines().all(|l| l.len() <= 100));
}

#[test]
fn render_emit_commands_take_march() {
    use pdlang_codegen::compile::Target as T;
    let v = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };
    let (rest, c) = crate::split_march(&v(&["pdlang", "x.pd", "-march=x86-64", "x.o"]), T::Native)
        .expect("parses");
    assert_eq!(rest, v(&["pdlang", "x.pd", "x.o"]));
    assert_eq!(c.as_deref(), Some("x86-64"));
    let (_, c) = crate::split_march(&v(&["-march=native"]), T::Native).expect("parses");
    assert_eq!(c, None);
    let (rest, c) = crate::split_march(&v(&["x.pd"]), T::Arm).expect("no flag");
    assert_eq!((rest, c), (v(&["x.pd"]), None));
    let e = crate::split_march(&v(&["-march=x86-64"]), T::Wasm).unwrap_err();
    assert_eq!(
        e,
        "pdlang: error: unsupported option '-march=' for target 'wasm32-unknown-unknown'"
    );
    let e = crate::split_march(&v(&["-march=foo"]), T::Native).unwrap_err();
    if HOST_IS_X86_64 {
        assert!(e.starts_with(
            "pdlang: error: unknown target CPU 'foo'\npdlang: note: valid target CPU values are: "
        ));
    }
}

const HOST_IS_X86_64: bool = cfg!(target_arch = "x86_64");

/// `phasor~ -> *~ 0.5 -> +~ 0.25`: one `llvm.fma.f32` in hvcc mode (hvcc's `__hv_fma_f`).
const FUSED: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 phasor~ 100;\n\
     #X obj 30 60 *~ 0.5;\n#X obj 30 90 +~ 0.25;\n#X obj 30 120 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// The assembly `pdlang -S -o - -fcompat=hvcc <march>` writes for [`FUSED`].
fn hvcc_asm(march: &str) -> String {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!(
        "pdlang_driver_march_{}_{}",
        march.trim_start_matches("-march="),
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let pd = dir.join("pmarch_fused.pd");
    std::fs::write(&pd, FUSED).unwrap();
    let pd = pd.to_string_lossy().to_string();
    let args: Vec<String> = ["-S", "-o", "-", "-fcompat=hvcc", march, &pd]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&e));
    String::from_utf8_lossy(&o).to_string()
}

/// The CPU reaches the code generator: with FMA (haswell) the `llvm.fma.f32` is a `vfmadd`, on
/// the x86-64 baseline (no FMA unit) it is a call to libm's `fmaf`.
#[test]
fn march_selects_the_cpu_the_code_is_generated_for() {
    if !HOST_IS_X86_64 {
        return;
    }
    let fused = hvcc_asm("-march=haswell");
    assert!(fused.contains("vfmadd"), "haswell: no vfmadd\n{}", fused);
    assert!(!fused.contains("fmaf"), "haswell: an fmaf call\n{}", fused);
    let baseline = hvcc_asm("-march=x86-64");
    assert!(
        !baseline.contains("vfmadd") && !baseline.contains("vfmsub"),
        "x86-64: an FMA instruction\n{}",
        baseline
    );
    assert!(
        baseline.contains("fmaf"),
        "x86-64: no fmaf call\n{}",
        baseline
    );
}
