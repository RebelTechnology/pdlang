//! The descriptor path through the public driver: `--ext-path=<dir>` / `--ext-path <dir>` lowers a class from a loaded
//! descriptor (`byogain~`, a test external of this repository with no built-in descriptor), `-emit-header` names its setup symbol and
//! its descriptor's library line, and the errors: a directory that does not exist, a descriptor that fails validation, a
//! class the directories have no descriptor for, hvcc mode. The classes a compile loads are that compile's
//! (`pdlang_control::control::start_ext_registry`), whatever another test of this binary compiles at the same time.

use super::*;

/// `crates/pdlang-control/testdata/extpath/descriptors`, the dir holding `byogain~.desc`.
fn descriptors() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/pdlang-control/testdata/extpath/descriptors")
        .to_string_lossy()
        .to_string()
}

const BYO: &str =
    "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 3;\n#X obj 30 70 byogain~;\n#X obj 30 110 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

#[test]
fn a_loaded_descriptor_lowers_its_class_and_the_header_names_its_setup_and_library() {
    let d = Dir::new("extpath_loop");
    d.write("l.pd", BYO);
    let dir = descriptors();
    let joined = format!("--ext-path={}", dir);
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        for form in [vec![joined.as_str()], vec!["--ext-path", dir.as_str()]] {
            let mut args = vec!["l.pd", "-o", "x.o", mode, "-emit-header=x.h"];
            args.extend(form.iter().copied());
            let (rc, out, err) = drive_in(&d, &args);
            assert_eq!(
                (rc, out.as_str(), err.as_str()),
                (0, "", ""),
                "{} {:?}",
                mode,
                form
            );
            let h = std::fs::read_to_string(d.p("x.h")).expect("a header");
            assert!(h.contains("void byogain_tilde_setup(void);"), "{}", h);
            // The externals block is per patch, after the shared header and inside the header's one extern "C".
            let at = |s: &str| h.find(s).unwrap_or_else(|| panic!("no {}\n{}", s, h));
            assert!(at("#include \"pdlang.h\"") < at("extern \"C\" {"), "{}", h);
            assert!(
                at("extern \"C\" {") < at("void byogain_tilde_setup(void);"),
                "{}",
                h
            );
            assert!(at("void byogain_tilde_setup(void);") < at("\n}\n"), "{}", h);
            assert_eq!(h.matches("extern \"C\" {").count(), 1, "{}", h);
            assert!(
                h.contains(" *   byogain~  (setup symbol byogain_tilde_setup; loaded from --ext-path, library byo byogain~.c  sha256 "),
                "{}",
                h
            );
            assert!(
                h.contains(
                    "A class loaded from --ext-path is not in libpdlang_ext.a: link its own C too"
                ),
                "{}",
                h
            );
            assert!(
                h.contains("/* The setup functions of the classes loaded from --ext-path (their own C). */"),
                "{}",
                h
            );
            assert!(
                !h.contains("The setup functions of the classes above (libpdlang_ext.a)"),
                "{}",
                h
            );
        }
    }
}

/// hvcc mode reads no descriptor: the loaded class is unknown there, and a vanilla class the pd modes lower as a C
/// external (`loop~`) keeps its refusal, with a note on `--ext-path`.
#[test]
fn hvcc_mode_still_refuses_a_loaded_class() {
    let d = Dir::new("extpath_hvcc");
    d.write("l.pd", BYO);
    d.write("v.pd", &BYO.replace("byogain~", "loop~"));
    let dir = descriptors();
    let (rc, _, err) = drive_in(
        &d,
        &["l.pd", "-o", "x.o", "-fcompat=hvcc", "--ext-path", &dir],
    );
    assert_eq!(rc, 1);
    assert_eq!(
        err.lines().next().unwrap(),
        "l.pd:3:14: error: unknown object class 'byogain~' [unknown-class]"
    );
    assert!(!d.files().contains(&"x.o".to_string()));
    let (rc, _, err) = drive_in(
        &d,
        &["v.pd", "-o", "y.o", "-fcompat=hvcc", "--ext-path", &dir],
    );
    assert_eq!(rc, 1);
    assert_eq!(
        err.lines().next().unwrap(),
        "v.pd:3:14: error: unsupported object class 'loop~': pdlang does not lower it yet [unsupported-class]"
    );
    assert!(err.contains("note: --ext-path is read in libpd and pdlang mode only: hvcc mode lowers no C external"), "{}", err);
    assert!(!d.files().contains(&"y.o".to_string()));
}

#[test]
fn an_ext_path_dir_that_does_not_exist_is_an_error() {
    let d = Dir::new("extpath_missing");
    d.write("l.pd", HELLO);
    for mode in ["-fcompat=pdlang", "-fcompat=hvcc"] {
        let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", mode, "--ext-path=no_such_dir"]);
        assert_eq!(rc, 1);
        assert_eq!(
            err,
            "l.pd: error: the --ext-path directory 'no_such_dir' does not exist or is not a directory \
             [ext-descriptor]\n",
            "{}",
            mode
        );
        assert!(!d.files().contains(&"x.o".to_string()));
    }
    let (rc, _, err) = drive_in(&d, &["l.pd", "--ext-path"]);
    assert_eq!(rc, 1);
    assert!(
        err.contains("argument to '--ext-path' is missing (expected 1 value)"),
        "{}",
        err
    );
}

#[test]
fn a_descriptor_that_fails_validation_is_an_error_naming_the_file_the_class_and_the_key() {
    let d = Dir::new("extpath_invalid");
    std::fs::create_dir_all(d.0.join("desc")).unwrap();
    let text = std::fs::read_to_string(Path::new(&descriptors()).join("byogain~.desc")).unwrap();
    let bad = text
        .replace("class              byogain~", "class              p287bad~")
        .replace("alloc_in_perform   no", "alloc_in_perform   maybe");
    d.write("desc/p287bad~.desc", &bad);
    d.write("l.pd", &BYO.replace("byogain~", "p287bad~"));
    let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", "--ext-path=desc"]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        "l.pd: error: desc/p287bad~.desc: descriptor of `p287bad~`: key `alloc_in_perform`: `maybe` is neither `yes` \
         nor `no` [ext-descriptor]\n"
    );
}

#[test]
fn a_class_with_no_descriptor_in_the_path_keeps_its_error_with_a_note() {
    let d = Dir::new("extpath_absent");
    std::fs::create_dir_all(d.0.join("empty")).unwrap();
    d.write("l.pd", &BYO.replace("byogain~", "pd~"));
    let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", "--ext-path=empty"]);
    assert_eq!(rc, 1);
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(
        lines[0],
        "l.pd:3:14: error: unsupported object class 'pd~': pdlang does not lower it yet [unsupported-class]"
    );
    assert!(
        err.contains("note: no 'pd~.desc' in the --ext-path directories (empty)"),
        "{}",
        err
    );
}

/// `bob~`'s descriptor with another `library` line replaces the built-in one, with a warning. The built-in descriptor
/// itself, from a copy of `externals/descriptors/`, leaves the class built in, with no warning.
#[test]
fn a_loaded_built_in_class_warns_and_wins() {
    let d = Dir::new("extpath_builtin");
    std::fs::create_dir_all(d.0.join("mine")).unwrap();
    std::fs::create_dir_all(d.0.join("same")).unwrap();
    let desc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../externals/descriptors/bob~.desc");
    let text = std::fs::read_to_string(desc).unwrap();
    let lib = text.lines().find(|l| l.starts_with("library")).unwrap();
    d.write("same/bob~.desc", &text);
    d.write(
        "mine/bob~.desc",
        &text.replace(lib, "library            my own bob~.c"),
    );
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 noise~;\n#X obj 30 70 bob~;\n#X obj 30 110 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    d.write("a.pd", src);
    let (rc, _, err) = drive_in(
        &d,
        &["a.pd", "-o", "s.o", "--ext-path=same", "-emit-header=s.h"],
    );
    assert_eq!((rc, err.as_str()), (0, ""));
    let h = std::fs::read_to_string(d.p("s.h")).unwrap();
    assert!(
        h.contains(" *   bob~  (setup symbol bob_tilde_setup)\n"),
        "{}",
        h
    );
    let (rc, _, err) = drive_in(
        &d,
        &["a.pd", "-o", "x.o", "--ext-path=mine", "-emit-header=x.h"],
    );
    assert_eq!(rc, 0, "{}", err);
    assert_eq!(
        err,
        "a.pd: warning: the descriptor 'mine/bob~.desc' replaces the built-in descriptor of the class 'bob~' \
         (externals/descriptors/bob~.desc) [-Wext-descriptor-override]\n"
    );
    let (rc, _, err) = drive_in(
        &d,
        &[
            "a.pd",
            "-o",
            "y.o",
            "--ext-path=mine",
            "-Wno-ext-descriptor-override",
        ],
    );
    assert_eq!((rc, err.as_str()), (0, ""));
    let h = std::fs::read_to_string(d.p("x.h")).unwrap();
    assert!(
        h.contains(
            "bob~  (setup symbol bob_tilde_setup; loaded from --ext-path, library my own bob~.c)"
        ),
        "{}",
        h
    );
}

#[test]
fn the_render_command_takes_ext_path_too() {
    let d = Dir::new("extpath_render");
    let pd = d.write("l.pd", BYO);
    let o = d.p("l.o");
    let dir = descriptors();
    let args = argv(&[
        "pdlang",
        "render-emit-ctx",
        &pd,
        &o,
        "-fcompat=libpd",
        &format!("--ext-path={}", dir),
    ]);
    assert_eq!(crate::run(&args), 0);
    assert!(Path::new(&o).is_file());
    let missing = argv(&["pdlang", "render-emit-ctx", &pd, &o, "--ext-path"]);
    assert_eq!(crate::run(&missing), crate::EXIT_USAGE);
}

/// The descriptors a compile loads are its own: a compile loading `bob~`'s descriptor of another `library` line and
/// one with no `--ext-path` each write the header and object they write alone, one after the other either way and at
/// once on several threads.
#[test]
fn two_compiles_of_one_process_each_see_only_their_own_loads() {
    let d = Dir::new("extpath_scope");
    std::fs::create_dir_all(d.0.join("mine")).unwrap();
    let desc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../externals/descriptors/bob~.desc");
    let text = std::fs::read_to_string(desc).unwrap();
    let lib = text.lines().find(|l| l.starts_with("library")).unwrap();
    d.write(
        "mine/bob~.desc",
        &text.replace(lib, "library            scoped bob~.c"),
    );
    let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 noise~;\n#X obj 30 70 bob~;\n#X obj 30 110 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    let pd = d.write("a.pd", src);
    let ext = format!("--ext-path={}", d.p("mine"));
    // compile `k` (a directory of its own): its header and object
    let compile = |k: usize, load: bool| -> (String, Vec<u8>) {
        let out = d.0.join(format!("run{}", k));
        std::fs::create_dir_all(&out).unwrap();
        let (h, o) = (out.join("a.h"), out.join("a.o"));
        let (h, o) = (h.to_string_lossy(), o.to_string_lossy());
        let hdr = format!("-emit-header={}", h);
        let mut args = vec![
            pd.as_str(),
            "-o",
            &o,
            &hdr,
            "-fcompat=libpd",
            "-Wno-ext-descriptor-override",
        ];
        if load {
            args.push(&ext);
        }
        let (rc, out, err) = drive(&args);
        assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""), "{}", k);
        (
            std::fs::read_to_string(h.as_ref()).unwrap(),
            std::fs::read(o.as_ref()).unwrap(),
        )
    };
    let plain = compile(0, false);
    assert!(
        plain
            .0
            .contains(" *   bob~  (setup symbol bob_tilde_setup)\n"),
        "{}",
        plain.0
    );
    let loaded = compile(1, true);
    assert!(
        loaded.0.contains(
            "bob~  (setup symbol bob_tilde_setup; loaded from --ext-path, library scoped bob~.c)"
        ),
        "{}",
        loaded.0
    );
    assert!(compile(2, false) == plain, "a compile after a load");
    assert!(compile(3, true) == loaded, "a load after a compile");
    let next = std::sync::atomic::AtomicUsize::new(4);
    std::thread::scope(|s| {
        for t in 0..4 {
            let (compile, next, want) =
                (&compile, &next, if t % 2 == 0 { &plain } else { &loaded });
            std::thread::Builder::new()
                .stack_size(crate::MAIN_STACK_BYTES)
                .spawn_scoped(s, move || {
                    for _ in 0..4 {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        assert!(
                            compile(k, t % 2 == 1) == *want,
                            "compile {} on thread {}",
                            k,
                            t
                        );
                    }
                })
                .expect("spawns");
        }
    });
}

/// `byogain~`'s descriptor in `desc/`, beside `pfmtodd~.desc`: `byogain~`'s text renamed, with `extra` appended.
fn with_odd_descriptor(name: &str, extra: &str) -> Dir {
    let d = Dir::new(name);
    std::fs::create_dir_all(d.0.join("desc")).unwrap();
    let text = std::fs::read_to_string(Path::new(&descriptors()).join("byogain~.desc")).unwrap();
    d.write("desc/byogain~.desc", &text);
    let odd = text.replace("class              byogain~", "class              pfmtodd~");
    d.write("desc/pfmtodd~.desc", &format!("{}{}", odd, extra));
    d
}

/// Only the descriptor of a class a box names is read: one that fails validation fails only a patch that uses it.
#[test]
fn a_descriptor_the_patch_does_not_use_never_fails_its_compile() {
    let d = with_odd_descriptor("extpath_unused", "frobnicate 1\n");
    d.write("l.pd", BYO);
    d.write("odd.pd", &BYO.replace("byogain~", "pfmtodd~"));
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, out, err) = drive_in(&d, &["l.pd", "-o", "x.o", mode, "--ext-path=desc"]);
        assert_eq!((rc, out.as_str(), err.as_str()), (0, "", ""), "{}", mode);
        let (rc, _, err) = drive_in(&d, &["odd.pd", "-o", "y.o", mode, "--ext-path=desc"]);
        assert_eq!(rc, 1, "{}", mode);
        assert_eq!(
            err,
            "odd.pd: error: desc/pfmtodd~.desc: descriptor of `pfmtodd~`: key `frobnicate`: unknown key \
             [ext-descriptor]\n",
            "{}",
            mode
        );
        assert!(!d.files().contains(&"y.o".to_string()), "{}", mode);
    }
}

/// A descriptor of a newer format than this compiler reads is refused by its format, naming the file and both formats,
/// and only when a box names its class.
#[test]
fn a_used_descriptor_of_a_newer_format_is_refused_naming_both_formats() {
    let d = with_odd_descriptor("extpath_newer", "format             25\n");
    d.write("l.pd", BYO);
    d.write("odd.pd", &BYO.replace("byogain~", "pfmtodd~"));
    let (rc, _, err) = drive_in(&d, &["l.pd", "-o", "x.o", "--ext-path=desc"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let (rc, _, err) = drive_in(&d, &["odd.pd", "-o", "y.o", "--ext-path=desc"]);
    assert_eq!(rc, 1);
    assert_eq!(
        err,
        "odd.pd: error: desc/pfmtodd~.desc: descriptor of `pfmtodd~`: key `format`: format 25 is newer than this \
         pdlang reads (24): a newer pdlang reads it [ext-descriptor]\n"
    );
    assert!(!d.files().contains(&"y.o".to_string()));
}

/// `format 1` is the format a descriptor with no `format` line is in: both build the same object.
#[test]
fn format_1_and_no_format_line_build_the_same_object() {
    let d = with_odd_descriptor("extpath_format1", "");
    d.write("odd.pd", &BYO.replace("byogain~", "pfmtodd~"));
    let text = std::fs::read_to_string(d.p("desc/pfmtodd~.desc")).unwrap();
    let (rc, _, err) = drive_in(&d, &["odd.pd", "-o", "x.o", "--ext-path=desc"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let plain = std::fs::read(d.p("x.o")).expect("an object");
    d.write(
        "desc/pfmtodd~.desc",
        &format!("format             1\n{}", text),
    );
    let (rc, _, err) = drive_in(&d, &["odd.pd", "-o", "y.o", "--ext-path=desc"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    let versioned = std::fs::read(d.p("y.o")).expect("an object");
    assert!(!plain.is_empty());
    assert!(plain == versioned, "the objects differ");
}

/// A built-in class refused on one target: `fiddle~` (and its creator `[fiddle]`) compiles natively and for wasm32,
/// and is refused for thumbv7em, its analysis's stack frame past a Cortex-M device's stack; no object is written.
#[test]
fn fiddle_is_refused_for_thumbv7em_only() {
    let d = Dir::new("extpath_fiddle_arm");
    let patch = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 fiddle~;\n\
                 #X obj 30 110 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    d.write("f.pd", patch);
    d.write("a.pd", &patch.replace("fiddle~;", "fiddle;"));
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        for (i, target) in ["", "--target=wasm32-unknown-unknown"].iter().enumerate() {
            let out = format!("ok{}.o", i);
            let mut args = vec!["f.pd", "-o", out.as_str(), mode];
            if !target.is_empty() {
                args.push(target);
            }
            let (rc, _, err) = drive_in(&d, &args);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {}", mode, target);
        }
        for p in ["f.pd", "a.pd"] {
            let (rc, _, err) = drive_in(
                &d,
                &[p, "-o", "arm.o", mode, "--target=thumbv7em-none-eabihf"],
            );
            assert_eq!(rc, 1, "{} {}: {}", mode, p, err);
            assert!(
                err.contains(
                    "`fiddle~`: its analysis (`sigfiddle_doit`) keeps its spectra on the stack"
                ) && err.contains("not lowered for thumbv7em"),
                "{} {}: {}",
                mode,
                p,
                err
            );
            assert!(!d.files().contains(&"arm.o".to_string()));
        }
    }
}

/// `sigmund~ -npts 4096` is refused for thumbv7em in both pd modes, naming the class, its analysis size and the
/// stack; `-npts 2048` builds there, and 4096 builds natively.
#[test]
fn sigmund_npts_4096_is_refused_for_thumbv7em_only() {
    let d = Dir::new("extpath_sigmund_arm");
    let patch = |npts: u32| {
        format!(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 sigmund~ -npts {};\n\
             #X obj 30 110 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            npts
        )
    };
    d.write("s2048.pd", &patch(2048));
    d.write("s4096.pd", &patch(4096));
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        for (p, target) in [
            ("s2048.pd", "--target=thumbv7em-none-eabihf"),
            ("s4096.pd", ""),
        ] {
            let mut args = vec![p, "-o", "ok.o", mode];
            if !target.is_empty() {
                args.push(target);
            }
            let (rc, _, err) = drive_in(&d, &args);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {} {}", mode, p, target);
        }
        let (rc, _, err) = drive_in(
            &d,
            &[
                "s4096.pd",
                "-o",
                "arm.o",
                mode,
                "--target=thumbv7em-none-eabihf",
            ],
        );
        assert_eq!(rc, 1, "{}: {}", mode, err);
        assert!(
            err.contains(
                "`sigmund~ -npts 4096`: an analysis of 4096 points takes a buffer of 98336 bytes on the stack"
            ) && err.contains("not lowered for thumbv7em"),
            "{}: {}",
            mode,
            err
        );
        assert!(!d.files().contains(&"arm.o".to_string()));
    }
}
