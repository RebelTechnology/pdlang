//! ELSE's `message` and `click` in the root file through the public driver: known in the pd modes as
//! `else/<class>` (the desugaring makes a `message` a message box and drops a `click`, neither with a descriptor),
//! an unknown class in hvcc mode, and the bare names unknown without an ELSE descriptor loaded.

use super::{run_io, tests::CWD};
use std::path::PathBuf;

/// A fresh directory under `SCRATCH_DIR` (the temp dir without it) holding `l.pd` with `text`.
fn dir_with(tag: &str, text: &str) -> PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!(
        "pdlang_driver_elsemsg_{}_{}",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("l.pd"), text).unwrap();
    d
}

/// `pdlang l.pd -o x.o <mode>` run in `d`: the exit code and standard error.
fn compile_in(d: &PathBuf, mode: &str) -> (u8, String) {
    let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
    let back = std::env::current_dir().unwrap();
    std::env::set_current_dir(d).unwrap();
    let args: Vec<String> = ["l.pd", "-o", "x.o", mode]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    std::env::set_current_dir(back).unwrap();
    (rc, String::from_utf8_lossy(&e).to_string())
}

const MESSAGE: &str =
    "#N canvas 0 0 400 300 10;\n#X obj 30 10 loadbang;\n#X obj 30 40 else/message foo 1 \\, 2;\n\
                       #X obj 30 70 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
const CLICK: &str = "#N canvas 0 0 400 300 10;\n#X obj 30 40 else/click;\n#X obj 30 70 print c;\n\
                     #X obj 130 40 loadbang;\n#X obj 130 70 print lb;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";

#[test]
fn else_message_and_click_in_the_root_file_are_known_in_the_pd_modes_only() {
    for (tag, text, warning) in [
        ("message", MESSAGE, None),
        ("click", CLICK, Some("[-Wnever-fires]")),
    ] {
        let d = dir_with(tag, text);
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, err) = compile_in(&d, mode);
            assert_eq!(rc, 0, "{} {}: {}", tag, mode, err);
            assert!(!err.contains("unknown-class"), "{} {}: {}", tag, mode, err);
            match warning {
                Some(w) => assert!(
                    err.contains(w) && err.contains("`else/click`"),
                    "{}: {}",
                    mode,
                    err
                ),
                None => assert_eq!(err, "", "{} {}", tag, mode),
            }
        }
        let (rc, err) = compile_in(&d, "-fcompat=hvcc");
        assert_eq!(rc, 1, "{}", tag);
        assert!(
            err.contains(&format!(
                "unknown object class 'else/{}' [unknown-class]",
                tag
            )),
            "{}",
            err
        );
    }
}

#[test]
fn bare_message_and_click_without_an_else_descriptor_are_unknown() {
    for (tag, text) in [
        ("bare_message", MESSAGE.replace("else/message", "message")),
        ("bare_click", CLICK.replace("else/click", "click")),
    ] {
        let d = dir_with(tag, &text);
        let (rc, err) = compile_in(&d, "-fcompat=libpd");
        assert_eq!(rc, 1, "{}", tag);
        assert!(err.contains("[unknown-class]"), "{}", err);
    }
}
