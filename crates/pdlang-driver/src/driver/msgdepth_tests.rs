//! `--max-message-depth=<n>` through the public driver: the pd modes' limit on an event's nested outlet calls in a
//! message loop is the constant of each test of the limit the run-time queue emits (an `fcmp` against it), Pd's 1000
//! by default and 128 for the thumbv7em target. msgloop-deep (the suite's row: a counter loop past Pd's limit) holds 8
//! such tests in libpd and pdlang mode; hvcc mode counts nothing and holds none.

use super::run_io;
use std::path::{Path, PathBuf};

/// The suite's msgloop-deep patch.
fn deep() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/patches/msgloop/msgloop-deep.pd")
}

/// The IR `pdlang <deep> --host-receive-all <extra> -S -emit-llvm` writes (as the suite and irdiff build the row); the
/// build must succeed.
fn ir(name: &str, extra: &[&str]) -> String {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pdlang_driver_msgdepth_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ll = dir.join(format!("{}.ll", name));
    let _ = std::fs::remove_file(&ll);
    let mut args: Vec<String> = vec![
        deep().to_string_lossy().to_string(),
        "--host-receive-all".to_string(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    args.extend([
        "-S".to_string(),
        "-emit-llvm".to_string(),
        "-o".to_string(),
        ll.to_string_lossy().to_string(),
    ]);
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    assert_eq!(rc, 0, "{:?}: {}", extra, String::from_utf8_lossy(&e));
    let text = std::fs::read_to_string(&ll).unwrap();
    let _ = std::fs::remove_file(&ll);
    text
}

/// The `fcmp` instructions of `ir` against the float constant `k` (LLVM's `%e` form, `1.000000e+03`).
fn tests_of(ir: &str, k: &str) -> usize {
    ir.lines()
        .filter(|l| l.contains("fcmp") && l.contains(k))
        .count()
}

const PD: &str = "1.000000e+03";
const ARM: &str = "1.280000e+02";
const ARM_TARGET: &str = "--target=thumbv7em-none-eabihf";

/// In libpd and pdlang mode the thumbv7em build tests the limit at 128 where the native build tests it at Pd's 1000,
/// at the same 8 places; `--max-message-depth=` sets it on either target, and `=1000` makes the thumbv7em IR's
/// tests the native default's.
#[test]
fn max_message_depth_sets_the_limit_of_the_loop_tests() {
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let native = ir("native", &[mode]);
        assert_eq!(tests_of(&native, PD), 8, "{}: native", mode);
        assert_eq!(tests_of(&native, ARM), 0, "{}: native", mode);
        let arm = ir("arm", &[mode, ARM_TARGET]);
        assert_eq!(tests_of(&arm, ARM), 8, "{}: thumbv7em", mode);
        assert_eq!(tests_of(&arm, PD), 0, "{}: thumbv7em", mode);
        let arm1000 = ir("arm1000", &[mode, ARM_TARGET, "--max-message-depth=1000"]);
        assert_eq!(tests_of(&arm1000, PD), 8, "{}: thumbv7em at 1000", mode);
        assert_eq!(tests_of(&arm1000, ARM), 0, "{}: thumbv7em at 1000", mode);
        let native128 = ir("native128", &[mode, "--max-message-depth=128"]);
        assert_eq!(tests_of(&native128, ARM), 8, "{}: native at 128", mode);
        assert_eq!(tests_of(&native128, PD), 0, "{}: native at 128", mode);
        let native64 = ir("native64", &[mode, "--max-message-depth=64"]);
        assert_eq!(
            tests_of(&native64, "6.400000e+01"),
            8,
            "{}: native at 64",
            mode
        );
        // The flag changes only the limit's constant, not the code around it.
        assert_eq!(native64.lines().count(), native.lines().count(), "{}", mode);
    }
}

/// hvcc mode accepts the flag and counts nothing: no test of a limit on either target or under the flag.
#[test]
fn hvcc_mode_ignores_max_message_depth() {
    let plain = ir("hvcc", &["-fcompat=hvcc"]);
    for extra in [
        vec!["-fcompat=hvcc", "--max-message-depth=128"],
        vec!["-fcompat=hvcc", "--max-message-depth=1000"],
    ] {
        let flagged = ir("hvcc_flag", &extra);
        assert_eq!(
            flagged.lines().count(),
            plain.lines().count(),
            "{:?}",
            extra
        );
        assert_eq!(tests_of(&flagged, ARM), 0, "{:?}", extra);
    }
    let arm = ir("hvcc_arm", &["-fcompat=hvcc", ARM_TARGET]);
    for k in [PD, ARM] {
        assert_eq!(tests_of(&plain, k), 0, "native {}", k);
        assert_eq!(tests_of(&arm, k), 0, "thumbv7em {}", k);
    }
}
