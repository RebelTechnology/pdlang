//! The public driver on the chains that never send on a headless device and the display chains: in libpd / pdlang
//! mode a chain holding a box pdlang does not lower is dropped with its `never-fires` / `display-chain` warning, which
//! `-Werror=<name>` makes an error and `-Wno-<name>` silences; hvcc mode refuses the patch as it always did.

use super::super::{run_io, EXIT_ERROR};
use std::path::PathBuf;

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

    fn write(&self, name: &str, text: &str) -> String {
        let p = self.0.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().to_string()
    }

    fn p(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn drive(a: &[&str]) -> (u8, String) {
    let args: Vec<String> = a.iter().map(|s| s.to_string()).collect();
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    (rc, String::from_utf8_lossy(&e).to_string())
}

/// A tone beside the chain: `osc~ 440` -> `*~ 0.1` -> both `dac~` channels (nodes 0-2).
const TONE: &str = "#N canvas 0 50 450 300 12;\n#X obj 150 20 osc~ 440;\n#X obj 150 60 *~ 0.1;\n\
                    #X obj 150 100 dac~;\n";
const TONE_EDGES: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

#[test]
fn never_fires_and_display_chain_take_the_w_options() {
    let d = Dir::new("neverfire");
    let hsl = d.write(
        "h.pd",
        &format!(
            "{}#X obj 20 20 hsl 128 15 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;\n\
             #X obj 20 60 int;\n#X listbox 20 100 20 0 0 0 - - - 0;\n{}#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            TONE, TONE_EDGES
        ),
    );
    let env = d.write(
        "e.pd",
        &format!(
            "{}#X obj 20 20 env~;\n#X floatatom 20 60 5 0 0 0 - - - 0;\n{}#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n",
            TONE, TONE_EDGES
        ),
    );
    // A `symbolatom` display (no send name, outlet unconnected) a `loadbang` sets through `[symbol ionian(`.
    let atom = d.write(
        "a.pd",
        &format!(
            "{}#X obj 20 20 loadbang;\n#X msg 20 60 symbol ionian;\n#X symbolatom 20 100 7 0 0 0 - - - 0;\n{}\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            TONE, TONE_EDGES
        ),
    );
    let o = d.p("x.o");
    for (pd, name, text) in [
        (&hsl, "never-fires", "the chain of 3 boxes is dropped"),
        (&env, "display-chain", "the box is dropped"),
        (&atom, "display-chain", "the chain of 2 boxes is dropped"),
    ] {
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, err) = drive(&[mode, "-c", pd, "-o", &o]);
            assert_eq!(rc, 0, "{} {}: {}", mode, name, err);
            assert!(
                err.contains(&format!("[-W{}]", name))
                    && err.replace("\n", " ").contains("warning: `"),
                "{} {}: {}",
                mode,
                name,
                err
            );
            // A long path splits the text over `note:` lines: the box count is in one of them.
            let words: String = err
                .lines()
                .filter_map(|l| {
                    l.split_once("note: ")
                        .or_else(|| l.split_once("warning: "))
                        .map(|(_, t)| t)
                })
                .collect::<Vec<_>>()
                .join(" ");
            assert!(words.contains(text), "{} {}: {}", mode, name, err);
            std::fs::remove_file(&o).unwrap();
            let (rc, err) = drive(&[mode, "-c", pd, "-o", &o, &format!("-Werror={}", name)]);
            assert_eq!(rc, EXIT_ERROR, "{} {}: {}", mode, name, err);
            assert!(
                err.contains(&format!("[-Werror,-W{}]", name)),
                "{} {}: {}",
                mode,
                name,
                err
            );
            assert!(!std::path::Path::new(&o).exists(), "{}", mode);
            let (rc, err) = drive(&[mode, "-c", pd, "-o", &o, &format!("-Wno-{}", name)]);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {}", mode, name);
            std::fs::remove_file(&o).unwrap();
        }
        // hvcc mode: refused as before, no such warning.
        let (rc, err) = drive(&["-fcompat=hvcc", "-c", pd, "-o", &o]);
        assert_eq!(rc, EXIT_ERROR, "hvcc {}: {}", name, err);
        assert!(
            !err.contains(&format!("-W{}", name)),
            "hvcc {}: {}",
            name,
            err
        );
    }
}

/// I04's recorder: a root `bng` with no receive name into the record inlet of `pd rec`, whose `tabwrite~ tt` records
/// `adc~ 1` and whose `samplerate~` chain resizes `tt` through `[s tt]`; the root reads `tt` with `tabread4~`. In
/// libpd / pdlang mode the chain never fires and goes with one `never-fires` warning naming the `tabwrite~`, and the
/// patch compiles; with a `loadbang` into the inlet the writer is live and the table model refuses the patch, as it
/// does in hvcc mode.
#[test]
fn a_recorder_no_message_starts_is_dropped_and_the_patch_compiles() {
    let d = Dir::new("neverfire_rec");
    let patch = |src: &str| {
        format!(
            "#N canvas 0 50 450 300 12;\n#X obj 20 20 phasor~ 100;\n#X obj 20 50 *~ 64;\n#X obj 20 80 tabread4~ tt;\n\
             #X obj 20 110 dac~;\n{src}\n#N canvas 0 0 450 300 rec 0;\n#X obj 10 10 inlet;\n#X obj 10 40 adc~ 1;\n\
             #X obj 10 70 tabwrite~ tt;\n#X obj 100 40 samplerate~;\n#X obj 100 70 * 2;\n#X msg 100 100 resize \\$1;\n\
             #X obj 100 130 s tt;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X restore 200 60 pd rec;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
             #X array tt 64 float 1;\n#A 0 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 \
             29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63;\n\
             #X restore 300 20 graph;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 2 0 3 1;\n#X connect 4 0 5 0;\n"
        )
    };
    let dead = d.write(
        "dead.pd",
        &patch(
            "#X obj 200 20 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;",
        ),
    );
    let live = d.write("live.pd", &patch("#X obj 200 20 loadbang;"));
    let o = d.p("o.o");
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, err) = drive(&[mode, "-c", &dead, "-o", &o]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert_eq!(
            err.matches("[-Wnever-fires]").count(),
            1,
            "{}: {}",
            mode,
            err
        );
        let flat = err.replace("\n", " ");
        assert!(
            flat.contains("dead.pd:6:15: warning: `bng` (object 4)")
                && flat.contains("`tabwrite~`"),
            "{}: {}",
            mode,
            err
        );
        std::fs::remove_file(&o).unwrap();
        let (rc, err) = drive(&[mode, "-c", &live, "-o", &o]);
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        assert!(!err.contains("never-fires"), "{}: {}", mode, err);
    }
    let (rc, err) = drive(&["-fcompat=hvcc", "-c", &dead, "-o", &o]);
    assert_eq!(rc, EXIT_ERROR, "hvcc: {}", err);
    assert!(!err.contains("never-fires"), "hvcc: {}", err);
}

/// `[loadbang] -> [metro 100 1 samp] -> [f] -> floatatom` beside the tone: the pd modes drop the display chain with
/// its warning at the `metro`, naming the sample unit's refusal; with a `print` in place of the atom box the patch
/// keeps the refusal; hvcc mode refuses the display chain as it always did.
#[test]
fn a_sample_unit_clock_display_chain_is_dropped() {
    let d = Dir::new("neverfire_samp");
    let patch = |sink: &str| {
        format!(
            "{TONE}#X obj 20 20 loadbang;\n#X obj 20 50 metro 100 1 samp;\n#X obj 20 80 f;\n{sink}\n{TONE_EDGES}\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
        )
    };
    let disp = d.write("disp.pd", &patch("#X floatatom 20 110 5 0 0 0 - - - 0;"));
    let printed = d.write("printed.pd", &patch("#X obj 20 110 print X;"));
    let o = d.p("o.o");
    let unit = "a creation tempo / time unit other than 1 millisecond";
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, err) = drive(&[mode, "-c", &disp, "-o", &o]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        let flat = err.replace("\n", " ");
        assert!(
            flat.contains("disp.pd:6:14: warning: `metro` (object 4): ")
                && flat.contains(unit)
                && flat.contains("the chain of 2 boxes is dropped [-Wdisplay-chain]"),
            "{}: {}",
            mode,
            err
        );
        std::fs::remove_file(&o).unwrap();
        let (rc, err) = drive(&[mode, "-c", &printed, "-o", &o]);
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        assert!(
            err.contains(unit) && !err.contains("display-chain"),
            "{}: {}",
            mode,
            err
        );
    }
    let (rc, err) = drive(&["-fcompat=hvcc", "-c", &disp, "-o", &o]);
    assert_eq!(rc, EXIT_ERROR, "hvcc: {}", err);
    assert!(!err.contains("display-chain"), "hvcc: {}", err);
}

/// A never-sending start (a `bng` with no arguments, a message box nothing is wired into) -> `[metro 100 1 samp]` /
/// `[del 5 1 samp]` -> `[f]` -> `[print x]` beside the tone: the pd modes drop the dead chain with one `never-fires`
/// warning at the start and compile the patch; a `loadbang` start keeps the sample unit's refusal, and hvcc mode
/// refuses every one as it always did.
#[test]
fn a_dead_chain_holding_a_sample_unit_clock_is_dropped() {
    let d = Dir::new("neverfire_deadclock");
    let o = d.p("o.o");
    let unit = "a creation tempo / time unit other than 1 millisecond";
    for clock in ["metro 100 1 samp", "del 5 1 samp"] {
        let patch = |start: &str| {
            format!(
                "{TONE}{start}\n#X obj 20 50 {clock};\n#X obj 20 80 f;\n#X obj 20 110 print x;\n{TONE_EDGES}\
                 #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
            )
        };
        let bng = d.write("bng.pd", &patch("#X obj 20 20 bng;"));
        let msg = d.write("msg.pd", &patch("#X msg 20 20 1;"));
        let live = d.write("live.pd", &patch("#X obj 20 20 loadbang;"));
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            for (pd, at) in [(&bng, "`bng` (object 3)"), (&msg, "`msg` (object 3)")] {
                let (rc, err) = drive(&[mode, "-c", pd, "-o", &o]);
                assert_eq!(rc, 0, "{mode} {clock} {pd}: {err}");
                assert_eq!(
                    err.matches("[-Wnever-fires]").count(),
                    1,
                    "{mode} {pd}: {err}"
                );
                let flat = err.replace("\n", " ");
                assert!(
                    flat.contains(&format!("warning: {at}: "))
                        && flat.contains("the chain of 4 boxes is dropped")
                        && !flat.contains(unit),
                    "{mode} {clock} {pd}: {err}"
                );
                std::fs::remove_file(&o).unwrap();
            }
            let (rc, err) = drive(&[mode, "-c", &live, "-o", &o]);
            assert_eq!(rc, EXIT_ERROR, "{mode} {clock}: {err}");
            assert!(
                err.contains(unit) && !err.contains("never-fires"),
                "{mode} {clock}: {err}"
            );
        }
        for pd in [&bng, &msg] {
            let (rc, err) = drive(&["-fcompat=hvcc", "-c", pd, "-o", &o]);
            assert_eq!(rc, EXIT_ERROR, "hvcc {clock} {pd}: {err}");
            assert!(!err.contains("never-fires"), "hvcc {clock}: {err}");
        }
    }
}
