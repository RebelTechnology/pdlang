//! The `help:` lines that name an edit to the patch (`help.rs`, docs/CLI.md "Diagnostics"): each refused patch
//! prints its help in text and JSON, and the patch edited as the help says compiles in that mode.

use super::{run_io, tests::CWD, EXIT_ERROR};
use std::path::PathBuf;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_help_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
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

/// Compile `file` of `d` with `flags` and `--host-receive-all`, from inside `d`: the exit code and standard error.
fn compile(d: &Dir, flags: &[&str], file: &str) -> (u8, String) {
    let mut all = flags.to_vec();
    all.push("--host-receive-all");
    compile_as(d, &all, file)
}

/// Compile `file` of `d` with `flags` only (the default receive rule), from inside `d`: the exit code and standard
/// error.
fn compile_as(d: &Dir, flags: &[&str], file: &str) -> (u8, String) {
    let mut args: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
    args.extend(["-c", file, "-o", "o.o"].map(str::to_string));
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = {
        let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
        let _back = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&d.0).unwrap();
        run_io(&args, &mut o, &mut e)
    };
    (rc, String::from_utf8_lossy(&e).to_string())
}

/// The `help:` lines of a text report.
fn helps(err: &str) -> Vec<&str> {
    err.lines().filter(|l| l.contains(": help: ")).collect()
}

/// The `help` array of a one-diagnostic JSON report, as written (the object's last field: it ends at `]}`).
fn json_help(err: &str) -> &str {
    let i = err.find(",\"help\":[").expect("a help array") + ",\"help\":".len();
    &err[i..=i + err[i..].rfind("]}").unwrap()]
}

/// A host parameter (`@owl`) sends to a `[s time x2]`, which hvcc mode refuses; `[r time]` prints it.
fn bus_patch(send: &str, recv: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 r knob @owl A;\n#X obj 10 40 / 2;\n#X obj 10 70 {};\n\
         #X obj 100 10 {};\n#X obj 100 40 print t;\n#X obj 200 10 osc~ 440;\n#X obj 200 40 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n",
        send, recv
    )
}

/// hvcc mode: a send / receive with a word after its name that hvcc ignores (`s`, `send`, `r`) builds, with a
/// `-Wextra-arguments` warning and no help, as in the libpd and pdlang modes. What stays refused in hvcc mode is a
/// word hvcc reads: a receiver priority (`[r time 5]`), whose help says to drop it, and an `@` flag
/// (`[s x @hv_param x2]`), whose help names no edit.
#[test]
fn bus_extra_words_help() {
    let d = Dir::new("bus");
    for (send, recv) in [
        ("s time x2", "r time"),
        ("send time x2", "r time"),
        ("s time", "r time x2 y"),
        ("s time", "r time 2.5"),
    ] {
        d.write("pbus.pd", &bus_patch(send, recv));
        for mode in ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, err) = compile(&d, &[mode], "pbus.pd");
            assert_eq!(rc, 0, "{} {} / {}: {}", mode, send, recv, err);
            assert!(helps(&err).is_empty(), "{}", err);
            assert!(err.contains("[-Wextra-arguments]"), "{} {}", mode, err);
        }
    }
    // A receiver priority: the pd modes drop it as Pd does (`bus_number_words_build_in_the_pd_modes`); hvcc mode
    // refuses it, and the help says to drop it (Pd's `r` ignores it) and that the pd modes build the patch as it is;
    // the box as the help writes it builds.
    d.write("pbus.pd", &bus_patch("s time", "r time 5"));
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, err) = compile(&d, &[mode], "pbus.pd");
        assert_eq!(rc, 0, "{} r time 5: {}", mode, err);
        assert!(helps(&err).is_empty(), "{}", err);
        assert!(err.contains("[-Wextra-arguments]"), "{} {}", mode, err);
    }
    let help = "write [r time] here: Pd's `r` reads only its name and ignores `5`";
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "pbus.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    let mode_help = "this patch builds with -fcompat=libpd or -fcompat=pdlang";
    assert_eq!(
        helps(&err),
        [
            format!("pbus.pd:5:15: help: {}", help),
            format!("pbus.pd:5:15: help: {}", mode_help)
        ],
        "{}",
        err
    );
    let (_, json) = compile(
        &d,
        &["-fcompat=hvcc", "-fdiagnostics-format=json"],
        "pbus.pd",
    );
    assert_eq!(
        json_help(&json),
        format!("[\"{}\",\"{}\"]", help, mode_help),
        "{}",
        json
    );
    d.write("pbus_e.pd", &bus_patch("s time", "r time"));
    assert_eq!(
        compile(&d, &["-fcompat=hvcc"], "pbus_e.pd"),
        (0, String::new())
    );
    // A word that is an `@` flag is hvcc's own (`[s x @hv_param x2]`): no help names an edit.
    d.write("pbus.pd", &bus_patch("s time @hv_param x2", "r time"));
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "pbus.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(!err.contains("write ["), "{}", err);
}

/// The libpd and pdlang modes: a loadbang-fed `[s jf 3]` that a `[r jf c]` hears (the patches of
/// `queue_cause_tests.rs`, root canvas, sub-patch and abstraction) builds as `[s jf]` does, Pd's `s` ignoring the
/// `3`, with a `-Wextra-arguments` warning and no help (the `[r jf c]` keeps its own warning).
#[test]
fn bus_number_words_build_in_the_pd_modes() {
    let d = Dir::new("buspd");
    let root = |send: &str| {
        format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n#X obj 20 80 {};\n\
             #X obj 20 110 r jf c;\n#X obj 20 140 osc~;\n#X obj 20 170 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            send
        )
    };
    let sub = |send: &str| {
        format!(
            "#N canvas 0 0 900 700 10;\n#N canvas 0 22 450 300 inner 0;\n#X obj 20 20 r jf c;\n#X obj 20 50 {};\n\
             #X obj 20 80 loadbang;\n#X msg 20 110 440;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n\
             #X restore 20 20 pd inner;\n#X obj 20 50 osc~ 220;\n#X obj 20 80 dac~;\n#X connect 1 0 2 0;\n",
            send
        )
    };
    d.write(
        "pb_abs.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 osc~ 220;\n#X obj 20 60 pbsendarg;\n#X obj 20 100 dac~;\n\
         #X connect 0 0 2 0;\n",
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        for (file, text, edited) in [
            ("pb_root.pd", root("s jf 3"), root("s jf")),
            ("pb_sub.pd", sub("s jf 3"), sub("s jf")),
            (
                "pb_abs.pd",
                root("s jf 3").replace("dac~", "outlet~"),
                root("s jf").replace("dac~", "outlet~"),
            ),
        ] {
            let target = if file == "pb_abs.pd" {
                "pbsendarg.pd"
            } else {
                file
            };
            // The `3` is dropped as Pd drops it: one warning each for the send and the receive, no help.
            d.write(target, &text);
            let (rc, err) = compile(&d, &[mode], file);
            assert_eq!(rc, 0, "{} {}: {}", mode, file, err);
            assert!(helps(&err).is_empty(), "{} {}", mode, err);
            assert!(
                err.contains(
                    "the word `3` after the name `jf` is ignored (Pd's `s` reads only its name)"
                ),
                "{} {}",
                mode,
                err
            );
            assert_eq!(err.matches("[-Wextra-arguments]").count(), 2, "{}", err);
            d.write(target, &edited);
            let (rc, err) = compile(&d, &[mode], file);
            assert_eq!(rc, 0, "{} {}: {}", mode, file, err);
            assert_eq!(err.matches("[-Wextra-arguments]").count(), 1, "{}", err);
        }
    }
}

/// `[output~]` (an abstraction of Pd's `extra` folder): every mode says to replace it with `[dac~]`, the pd modes
/// also to pass `-I` with the folder holding it; `[dac~]` builds in each mode, and in the pd modes so does `-I` with
/// a folder holding an `output~.pd` (here a stand-in with Pd's two signal inlets; Pd's own
/// `extra/output~.pd` builds the same way in the pd modes and is refused in hvcc mode, probed by hand).
#[test]
fn output_tilde_help() {
    let d = Dir::new("out");
    let patch = |class: &str| {
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 {};\n#X connect 0 0 1 0;\n\
             #X connect 0 0 1 1;\n",
            class
        )
    };
    d.write("pout.pd", &patch("output~"));
    d.write("pout_e.pd", &patch("dac~"));
    std::fs::create_dir_all(d.0.join("extra")).unwrap();
    d.write(
        "extra/output~.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 inlet~;\n#X obj 60 10 inlet~;\n#X obj 10 40 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n",
    );
    let pd = "[output~] is an abstraction of Pd's `extra` folder (a volume control in front of [dac~]): replace it \
              with [dac~], or pass -I with the folder holding Pd's `extra/output~.pd`";
    let hv = "[output~] is an abstraction of Pd's `extra` folder (a volume control in front of [dac~]) that hvcc mode \
              does not build: replace it with [dac~]";
    for (mode, help) in [
        ("-fcompat=libpd", pd),
        ("-fcompat=pdlang", pd),
        ("-fcompat=hvcc", hv),
    ] {
        let (rc, err) = compile(&d, &[mode], "pout.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", err);
        assert_eq!(
            helps(&err),
            [format!("pout.pd:3:14: help: {}", help)],
            "{} {}",
            mode,
            err
        );
        // The note naming the nearest class stays.
        assert!(err.contains("note: did you mean 'outlet~'?"), "{}", err);
        let (_, json) = compile(&d, &[mode, "-fdiagnostics-format=json"], "pout.pd");
        assert_eq!(json_help(&json), format!("[\"{}\"]", help), "{}", json);
        assert_eq!(
            compile(&d, &[mode], "pout_e.pd"),
            (0, String::new()),
            "{}",
            mode
        );
    }
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            compile(&d, &[mode, "-I", "extra"], "pout.pd"),
            (0, String::new()),
            "{}",
            mode
        );
    }
}

/// A host parameter's control value into `tabread~` / `tabread4~`'s left inlet: hvcc ignores the float (the reader
/// reads table point 0), so hvcc mode builds the patch with an `ignored-signal-message` warning and no help, with or
/// without a signal wire into that inlet too; with a `[sig~]` between the boxes it builds with no warning.
#[test]
fn sig_before_tabread_help() {
    let d = Dir::new("sig");
    let patch = |reader: &str, sig: bool, noise: bool| {
        let mut p = format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 r knob @owl A;\n#X obj 10 40 % 1;\n#X obj 10 70 {};\n\
             #X obj 10 100 dac~;\n#X obj 200 10 table t1 8;\n#X obj 10 55 sig~;\n#X obj 100 40 noise~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
            reader
        );
        p.push_str(if sig {
            "#X connect 1 0 5 0;\n#X connect 5 0 2 0;\n"
        } else {
            "#X connect 1 0 2 0;\n"
        });
        if noise {
            p.push_str("#X connect 6 0 2 0;\n");
        }
        p
    };
    for class in ["tabread~", "tabread4~"] {
        let reader = format!("{} t1", class);
        let warning = format!(
            "a float into the index inlet of `{}` is ignored, as hvcc ignores it: the reader reads the inlet's \
             signal, so with no signal connected it reads table point 0 [-Wignored-signal-message]",
            class
        );
        for (file, noise) in [("psig.pd", false), ("psig_n.pd", true)] {
            d.write(file, &patch(&reader, false, noise));
            let (rc, err) = compile(&d, &["-fcompat=hvcc"], file);
            assert_eq!(rc, 0, "{} {}", file, err);
            let warns: Vec<&str> = err.lines().filter(|l| l.contains(": warning: ")).collect();
            assert_eq!(warns.len(), 1, "{} {}", file, err);
            assert!(warns[0].ends_with(&warning), "{} {}", file, err);
            assert!(helps(&err).is_empty(), "{} {}", file, err);
        }
        d.write("psig_e.pd", &patch(&reader, true, false));
        assert_eq!(
            compile(&d, &["-fcompat=hvcc"], "psig_e.pd"),
            (0, String::new()),
            "{}",
            class
        );
    }
}

/// hvcc mode refuses a `[select]` / `[sel]` with no argument: the help says to write `[select 0]` (Pd's reading of
/// the box), which builds in hvcc mode; the pd modes build the box as it is. A `select` with an argument refused for
/// another reason (two equal cases) gets no such help.
#[test]
fn select_no_argument_help() {
    let d = Dir::new("sel");
    let patch = |sel: &str| {
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 r knob @owl A;\n#X obj 10 40 {};\n#X obj 10 70 print t;\n\
             #X obj 200 10 osc~ 440;\n#X obj 200 40 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n",
            sel
        )
    };
    for class in ["select", "sel"] {
        d.write("psel.pd", &patch(class));
        let help = format!(
            "write [{} 0] here: Pd's `{}` with no argument matches 0",
            class, class
        );
        let (rc, err) = compile(&d, &["-fcompat=hvcc"], "psel.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", err);
        assert!(err.contains("[bad-argument]"), "{}", err);
        assert_eq!(
            helps(&err),
            [
                format!("psel.pd:3:14: help: {}", help),
                "psel.pd:3:14: help: this patch builds with -fcompat=libpd or -fcompat=pdlang"
                    .to_string()
            ],
            "{}",
            err
        );
        let (_, json) = compile(
            &d,
            &["-fcompat=hvcc", "-fdiagnostics-format=json"],
            "psel.pd",
        );
        assert_eq!(
            json_help(&json),
            format!(
                "[\"{}\",\"this patch builds with -fcompat=libpd or -fcompat=pdlang\"]",
                help
            ),
            "{}",
            json
        );
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            assert_eq!(
                compile(&d, &[mode], "psel.pd"),
                (0, String::new()),
                "{}",
                mode
            );
        }
        d.write("psel_e.pd", &patch(&format!("{} 0", class)));
        assert_eq!(
            compile(&d, &["-fcompat=hvcc"], "psel_e.pd"),
            (0, String::new()),
            "{}",
            class
        );
    }
    d.write("psel.pd", &patch("select 1 1"));
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "psel.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(!err.contains("write ["), "{}", err);
}

/// A patch whose receive has no sender (an OWL patch's `[r Channel-A]`, a host parameter by its name) and that is
/// refused with the default receive rule, its receive left unexposed: the first error says it builds with
/// `--host-receive-all`, in each mode, and with the flag it builds. A refused patch that the flag does not build (a
/// second refusal), a compile with the warnings off and a compile that had the flag get no such help.
#[test]
fn host_receive_all_help() {
    let d = Dir::new("hra");
    let patch = |gui: &str, sink: &str| {
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 r Channel-A;\n#X obj 10 40 {};\n#X obj 10 70 * 400;\n\
             #X obj 10 100 osc~;\n#X obj 10 130 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            gui, sink
        )
    };
    let hsl = "hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 -262144 -1 -1 0 1";
    let tgl = "tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1";
    let help = "this patch builds with --host-receive-all, which makes every plain receive a host input (the \
                receives the -Wunexposed-receive warnings name never fire without it)";
    for gui in [hsl, tgl] {
        d.write("phr.pd", &patch(gui, "dac~"));
        for mode in ["-fcompat=libpd", "-fcompat=pdlang", "-fcompat=hvcc"] {
            let (rc, err) = compile_as(&d, &[mode], "phr.pd");
            assert_eq!(rc, EXIT_ERROR, "{} {}", mode, err);
            assert!(err.contains("[-Wunexposed-receive]"), "{} {}", mode, err);
            assert_eq!(
                helps(&err),
                [format!("phr.pd:5:15: help: {}", help)],
                "{} {}",
                mode,
                err
            );
            let (_, json) = compile_as(&d, &[mode, "-fdiagnostics-format=json"], "phr.pd");
            assert_eq!(
                json_help(&json),
                format!("[\"{}\"]", help),
                "{} {}",
                mode,
                json
            );
            // The compile the help names.
            assert_eq!(
                compile(&d, &[mode], "phr.pd"),
                (0, String::new()),
                "{}",
                mode
            );
        }
    }
    // The flag does not build a patch with another refusal: hvcc mode's `delwrite~` with no reader.
    d.write(
        "phr_u.pd",
        &format!(
            "{}#X obj 100 130 delwrite~ dl 100;\n#X connect 3 0 5 0;\n",
            patch(hsl, "dac~")
        ),
    );
    let (rc, err) = compile_as(&d, &["-fcompat=hvcc"], "phr_u.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(err.contains("[-Wunexposed-receive]"), "{}", err);
    assert!(err.contains("[delay-line]"), "{}", err);
    assert!(!err.contains("--host-receive-all"), "{}", err);
    // A compile that has the flag already is refused with no such help.
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "phr_u.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(!err.contains("--host-receive-all"), "{}", err);
    // The help points at the warnings: with them off (`-Wno-unexposed-receive`) it is not given.
    let (rc, err) = compile_as(&d, &["-fcompat=libpd", "-Wno-unexposed-receive"], "phr.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(!err.contains("--host-receive-all"), "{}", err);
}
