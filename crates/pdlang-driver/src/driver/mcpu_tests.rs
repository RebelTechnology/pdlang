//! `-mcpu=<cpu>`: each thumbv7em CPU of `pdlang_codegen::ARM_CPUS`, the last flag winning (in any
//! position), an unknown CPU (the valid values in a note), the native and wasm32 targets refusing it,
//! the `render-emit-*` commands' splitter, and the CPU reaching the code generator (`max~` / `min~` /
//! `wrap~` are `vmaxnm` / `vminnm` / `vrintm` on the M7, newlib calls on the M4F).

use super::*;
use crate::driver::run_io;

const HOST: &str = "x86_64-pc-linux-gnu";
const ARM: &str = "--target=thumbv7em-none-eabihf";

fn p(a: &[&str]) -> Result<Parsed, UsageError> {
    let v: Vec<String> = a.iter().map(|s| s.to_string()).collect();
    parse(&v, HOST)
}

fn cpu(a: &[&str]) -> Option<String> {
    match p(a).expect("parses") {
        Parsed::Compile(o) => o.cpu,
        other => panic!("not a compile: {:?}", other),
    }
}

fn error(a: &[&str]) -> UsageError {
    p(a).expect_err("is an error")
}

#[test]
fn every_arm_cpu_is_accepted() {
    let names: Vec<&str> = pdlang_codegen::ARM_CPUS.iter().map(|(c, _)| *c).collect();
    assert_eq!(names, ["cortex-m4", "cortex-m7"]);
    for c in &names {
        assert_eq!(
            cpu(&[ARM, &format!("-mcpu={}", c), "x.pd"]),
            Some(c.to_string())
        );
    }
    // No flag: no CPU, the codegen's default (cortex-m4).
    assert_eq!(cpu(&[ARM, "x.pd"]), None);
    // The target's other spellings and the separate form.
    assert_eq!(
        cpu(&[
            "-mcpu=cortex-m7",
            "--target",
            "thumbv7em-none-unknown-eabihf",
            "x.pd"
        ]),
        Some("cortex-m7".to_string())
    );
}

#[test]
fn the_arm_cpus_features() {
    assert_eq!(
        pdlang_codegen::arm_cpu_features(None),
        Some(("cortex-m4", "+vfp4d16sp"))
    );
    assert_eq!(
        pdlang_codegen::arm_cpu_features(Some("cortex-m4")),
        Some((pdlang_codegen::ARM_CPU, pdlang_codegen::ARM_FEATURES))
    );
    assert_eq!(
        pdlang_codegen::arm_cpu_features(Some("cortex-m7")),
        Some(("cortex-m7", "+fp-armv8d16"))
    );
    assert_eq!(pdlang_codegen::arm_cpu_features(Some("cortex-m33")), None);
}

#[test]
fn the_last_mcpu_wins() {
    assert_eq!(
        cpu(&[ARM, "-mcpu=cortex-m4", "-mcpu=cortex-m7", "x.pd"]),
        Some("cortex-m7".to_string())
    );
    assert_eq!(
        cpu(&["-mcpu=cortex-m7", "x.pd", ARM, "-mcpu=cortex-m4"]),
        Some("cortex-m4".to_string())
    );
    // Only the last one is checked: an earlier unknown name is overridden.
    assert_eq!(
        cpu(&[ARM, "-mcpu=foo", "-mcpu=cortex-m7", "x.pd"]),
        Some("cortex-m7".to_string())
    );
}

#[test]
fn an_unknown_cpu_names_the_valid_ones() {
    for c in [
        "foo",
        "cortex-m33",
        "Cortex-M7",
        "cortex-m4f",
        "generic",
        "",
    ] {
        let e = error(&[ARM, &format!("-mcpu={}", c), "x.pd"]);
        assert_eq!(e.message, format!("unknown target CPU '{}'", c));
        assert_eq!(
            e.notes,
            vec!["valid target CPU values are: cortex-m4, cortex-m7".to_string()]
        );
    }
    // clang's `-mcpu` is joined only.
    assert_eq!(
        error(&[ARM, "-mcpu", "cortex-m7", "x.pd"]).message,
        "unknown argument: '-mcpu'"
    );
}

#[test]
fn mcpu_with_another_target_is_refused() {
    for (a, triple) in [
        (&["-mcpu=cortex-m7", "x.pd"][..], HOST),
        (&["-mcpu=haswell", "--target", HOST, "x.pd"][..], HOST),
        (
            &["--target=wasm32", "-mcpu=generic", "x.pd"][..],
            "wasm32-unknown-unknown",
        ),
        (
            &["-mcpu=cortex-m4", "--target=wasm32", "x.pd"][..],
            "wasm32-unknown-unknown",
        ),
    ] {
        let e = error(a);
        assert_eq!(
            e.message,
            format!("unsupported option '-mcpu=' for target '{}'", triple)
        );
        assert!(e.notes.is_empty());
    }
    // `-march=` stays refused on thumbv7em, with or without `-mcpu=`.
    let e = error(&[ARM, "-mcpu=cortex-m7", "-march=cortex-m7", "x.pd"]);
    assert_eq!(
        e.message,
        "unsupported option '-march=' for target 'thumbv7em-none-eabihf'"
    );
    // `-march=` still names the native CPU.
    assert_eq!(
        cpu(&["-march=haswell", "x.pd"]),
        Some("haswell".to_string())
    );
}

#[test]
fn help_names_mcpu() {
    // A reference flag: in `--help-all`, not in the short `--help`.
    assert!(HELP_ALL.contains("-mcpu=<cpu>"));
    assert!(!HELP.contains("-mcpu"));
    assert!(HELP_ALL.lines().all(|l| l.len() <= 100));
}

#[test]
fn render_emit_commands_take_mcpu() {
    let v = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };
    let split = |a: &[&str], t: Target| split_cpu_flags(&v(a), t, HOST);
    let (rest, c) =
        split(&["pdlang", "x.pd", "-mcpu=cortex-m7", "x.o"], Target::Arm).expect("parses");
    assert_eq!(rest, v(&["pdlang", "x.pd", "x.o"]));
    assert_eq!(c.as_deref(), Some("cortex-m7"));
    let (_, c) = split(&["-mcpu=cortex-m7", "-mcpu=cortex-m4"], Target::Arm).expect("parses");
    assert_eq!(c.as_deref(), Some("cortex-m4"));
    let (rest, c) = split(&["x.pd"], Target::Arm).expect("no flag");
    assert_eq!((rest, c), (v(&["x.pd"]), None));
    // `-march=` as before.
    let (rest, c) = split(&["x.pd", "-march=x86-64"], Target::Native).expect("parses");
    assert_eq!((rest, c.as_deref()), (v(&["x.pd"]), Some("x86-64")));
    assert_eq!(
        split(&["-mcpu=foo"], Target::Arm).unwrap_err(),
        "pdlang: error: unknown target CPU 'foo'\n\
         pdlang: note: valid target CPU values are: cortex-m4, cortex-m7"
    );
    assert_eq!(
        split(&["-mcpu=cortex-m7"], Target::Wasm).unwrap_err(),
        "pdlang: error: unsupported option '-mcpu=' for target 'wasm32-unknown-unknown'"
    );
    assert_eq!(
        split(&["-mcpu=cortex-m7"], Target::Native).unwrap_err(),
        format!(
            "pdlang: error: unsupported option '-mcpu=' for target '{}'",
            HOST
        )
    );
    assert_eq!(
        split(&["-march=cortex-m7"], Target::Arm).unwrap_err(),
        "pdlang: error: unsupported option '-march=' for target 'thumbv7em-none-eabihf'"
    );
}

/// `osc~ -> max~ 0.2 / min~ 0.3 / wrap~ -> dac~`: an `llvm.maxnum.f32`, an `llvm.minnum.f32` and
/// an `llvm.floor.f32` in hvcc mode.
const MINMAX_WRAP: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n\
     #X obj 30 60 max~ 0.2;\n#X obj 130 60 min~ 0.3;\n#X obj 230 60 wrap~;\n#X obj 30 100 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 1 0 4 0;\n\
     #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n";

/// The thumbv7em assembly `pdlang -S -o - -fcompat=hvcc <flags>` writes for [`MINMAX_WRAP`].
fn arm_asm(tag: &str, flags: &[&str]) -> String {
    arm_asm_of(tag, "hvcc", MINMAX_WRAP, flags)
}

/// The thumbv7em assembly `pdlang -S -o - -fcompat=<mode> <flags>` writes for the patch `text`.
fn arm_asm_of(tag: &str, mode: &str, text: &str, flags: &[&str]) -> String {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pdlang_driver_mcpu_{}_{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pd = dir.join("pmcpu_minmax.pd");
    std::fs::write(&pd, text).unwrap();
    let pd = pd.to_string_lossy().to_string();
    let compat = format!("-fcompat={}", mode);
    let mut args: Vec<String> = ["-S", "-o", "-", compat.as_str(), ARM]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(flags.iter().map(|s| s.to_string()));
    args.push(pd);
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&e));
    String::from_utf8_lossy(&o).to_string()
}

/// The CPU reaches the code generator: the M7's FPv5 has `vmaxnm` / `vminnm` / `vrintm`, the
/// M4F's FPv4-SP calls newlib's `fmaxf` / `fminf` / `floorf`; `-mcpu=cortex-m4` is the default.
#[test]
fn mcpu_selects_the_cpu_the_code_is_generated_for() {
    let m7 = arm_asm("m7", &["-mcpu=cortex-m7"]);
    for i in ["vmaxnm.f32", "vminnm.f32", "vrintm.f32", ".cpu\tcortex-m7"] {
        assert!(m7.contains(i), "cortex-m7: no {}\n{}", i, m7);
    }
    for f in ["fmaxf", "fminf", "floorf"] {
        assert!(!m7.contains(f), "cortex-m7: a {} call\n{}", f, m7);
    }
    let m4 = arm_asm("m4", &[]);
    for f in ["bl\tfmaxf", "bl\tfminf", "bl\tfloorf", ".cpu\tcortex-m4"] {
        assert!(m4.contains(f), "cortex-m4: no {}\n{}", f, m4);
    }
    for i in ["vmaxnm", "vminnm", "vrintm", ".f64"] {
        assert!(!m4.contains(i), "cortex-m4: a {}\n{}", i, m4);
    }
    assert_eq!(arm_asm("m4x", &["-mcpu=cortex-m4"]), m4);
}

/// `osc~ -> max~ 0.2 / min~ 0.3` (a scalar right operand) and `max~` / `min~` over two osc~s -> dac~.
const MINMAX_PD: &str =
    "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 130 30 osc~ 330;\n\
     #X obj 30 60 max~ 0.2;\n#X obj 130 60 min~ 0.3;\n#X obj 230 60 max~;\n#X obj 330 60 min~;\n\
     #X obj 30 100 dac~;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n\
     #X connect 1 0 4 1;\n#X connect 1 0 5 0;\n#X connect 0 0 5 1;\n#X connect 2 0 6 0;\n\
     #X connect 3 0 6 1;\n#X connect 4 0 6 0;\n#X connect 5 0 6 1;\n";

/// The pd modes lower `max~` / `min~` as libpd's compare and select, inline on the M4F (no `fmaxf` / `fminf` call,
/// which FPv4-SP needs for `llvm.maxnum` / `minnum`); hvcc mode keeps hvcc's `fmaxf` / `fminf`.
#[test]
fn pd_mode_minmax_has_no_libm_call_on_the_m4() {
    for mode in ["libpd", "pdlang"] {
        let m4 = arm_asm_of(
            &format!("pd-{}", mode),
            mode,
            MINMAX_PD,
            &["-mcpu=cortex-m4"],
        );
        assert!(
            m4.contains(".cpu\tcortex-m4"),
            "{}: not an M4 object\n{}",
            mode,
            m4
        );
        assert!(m4.contains("vcmp"), "{}: no vcmp\n{}", mode, m4);
        for f in ["fmaxf", "fminf"] {
            assert!(
                !m4.contains(f),
                "{} mode, cortex-m4: a {} call\n{}",
                mode,
                f,
                m4
            );
        }
    }
    let hv = arm_asm_of("pd-hvcc", "hvcc", MINMAX_PD, &["-mcpu=cortex-m4"]);
    for f in ["bl\tfmaxf", "bl\tfminf"] {
        assert!(hv.contains(f), "hvcc mode, cortex-m4: no {}\n{}", f, hv);
    }
}

/// `osc~ 440 -> clip~ -0.5 0.5 -> dac~`: a constant `clip~` with its bounds in order.
const CLIP_PD: &str =
    "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 clip~ -0.5 0.5;\n\
     #X obj 30 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// The pd modes lower a constant `clip~` as libpd's `clip_perform` compare and select, inline on the M4F; hvcc mode
/// keeps hvcc's `min~` / `max~` nest, a newlib `fminf` / `fmaxf` call each.
#[test]
fn pd_mode_constant_clip_has_no_libm_call_on_the_m4() {
    for mode in ["libpd", "pdlang"] {
        let m4 = arm_asm_of(
            &format!("clip-{}", mode),
            mode,
            CLIP_PD,
            &["-mcpu=cortex-m4"],
        );
        assert!(
            m4.contains(".cpu\tcortex-m4"),
            "{}: not an M4 object\n{}",
            mode,
            m4
        );
        assert!(m4.contains("vcmp"), "{}: no vcmp\n{}", mode, m4);
        for f in ["fmaxf", "fminf"] {
            assert!(
                !m4.contains(f),
                "{} mode, cortex-m4: a {} call\n{}",
                mode,
                f,
                m4
            );
        }
    }
    let hv = arm_asm_of("clip-hvcc", "hvcc", CLIP_PD, &["-mcpu=cortex-m4"]);
    for f in ["bl\tfmaxf", "bl\tfminf"] {
        assert!(hv.contains(f), "hvcc mode, cortex-m4: no {}\n{}", f, hv);
    }
}
