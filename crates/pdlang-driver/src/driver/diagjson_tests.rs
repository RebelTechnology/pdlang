//! `-fdiagnostics-format=json`'s `box` object (docs/CLI.md "Diagnostics"): a diagnostic placed at a box has the box
//! as data (its ordinal, class, text, canvas position, sub-patch path and the abstraction instances it is inside,
//! each with its own sub-patch path), in a pd mode and in hvcc mode; a diagnostic placed at another record or at no
//! position has no `box` key. The notes, the text form and the exit code are those of the same compile without JSON.

use super::super::{run_io, tests::CWD, EXIT_ERROR};
use std::path::PathBuf;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_diagjson_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn write(&self, name: &str, text: &str) {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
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

/// Compile `file` of `d` with `flags`, from inside `d`: the exit code and standard error.
fn compile(d: &Dir, flags: &[&str], file: &str) -> (u8, String) {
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

/// A pd mode and hvcc mode.
const MODES: [&str; 2] = ["-fcompat=libpd", "-fcompat=hvcc"];

/// In `mode`, `file` compiles with exit code `rc`; its JSON report is `json` (one line), with the same exit code;
/// the text report holds no `box`.
fn json_is(d: &Dir, mode: &str, file: &str, rc: u8, json: &str) {
    let (trc, text) = compile(d, &[mode], file);
    assert_eq!(trc, rc, "{} {}", mode, text);
    assert!(!text.contains("\"box\""), "{} {}", mode, text);
    let (jrc, err) = compile(d, &[mode, "-fdiagnostics-format=json"], file);
    assert_eq!(jrc, rc, "{} {}", mode, err);
    assert_eq!(err, format!("{}\n", json), "{}", mode);
}

/// The `box` object of box `object` (`class`, `text`, at (`x`, `y`)) in the sub-patch path `canvas`, inside the
/// instances `instances` (their JSON objects, joined).
fn bx(
    object: usize,
    class: &str,
    text: &str,
    x: u32,
    y: u32,
    canvas: &[&str],
    instances: &str,
) -> String {
    let canvas: Vec<String> = canvas.iter().map(|c| format!("\"{}\"", c)).collect();
    format!(
        "\"box\":{{\"object\":{object},\"class\":\"{class}\",\"text\":\"{text}\",\"x\":{x},\"y\":{y},\
         \"canvas\":[{}],\"instances\":[{instances}]}}",
        canvas.join(",")
    )
}

/// An unexposed receive's warning on `[r jfreq]` at `file:line:col`, with `notes` and the box `place`.
fn unexposed(file: &str, line: u32, col: u32, notes: &str, place: &str) -> String {
    format!(
        "[{{\"file\":\"{file}\",\"line\":{line},\"column\":{col},\"severity\":\"warning\",\
         \"code\":\"unexposed-receive\",\"message\":\"`r` (object 0): receive 'jfreq' has no sender and is not \
         exposed to the host; it never fires (--host-receive=jfreq to expose it)\",\"notes\":[{notes}],{place}}}]"
    )
}

/// A box of the root canvas: an unknown class (the check before the lowering) and a receive the lowering warns
/// about, each in both modes.
#[test]
fn a_root_canvas_box_is_a_box_object() {
    let d = Dir::new("root");
    d.write(
        "pj_unk.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 pjnosuch 3;\n#X obj 30 110 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    d.write(
        "pj_r.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 10 10 r jfreq;\n#X obj 10 40 print got;\n#X obj 150 70 osc~ 440;\n\
         #X obj 150 110 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    for mode in MODES {
        json_is(
            &d,
            mode,
            "pj_unk.pd",
            EXIT_ERROR,
            &format!(
                "[{{\"file\":\"pj_unk.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"unknown-class\",\
                 \"message\":\"unknown object class 'pjnosuch'\",\"notes\":[\"object 1 at canvas position (30, 70)\"],\
                 {}}}]",
                bx(1, "pjnosuch", "pjnosuch 3", 30, 70, &[], "")
            ),
        );
        json_is(
            &d,
            mode,
            "pj_r.pd",
            0,
            &unexposed(
                "pj_r.pd",
                2,
                14,
                "",
                &bx(0, "r", "r jfreq", 10, 10, &[], ""),
            ),
        );
    }
    // A lowering refusal of a box of a flat root canvas (the pd modes refuse the cutoff; hvcc mode builds it).
    d.write(
        "pj_lop.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 noise~;\n#X obj 30 70 lop~ foo;\n#X obj 30 110 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    json_is(
        &d,
        "-fcompat=libpd",
        "pj_lop.pd",
        EXIT_ERROR,
        &format!(
            "[{{\"file\":\"pj_lop.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"bad-argument\",\
             \"message\":\"lop~ (object 1) cutoff arg is not a number\",\"notes\":[\"'foo' is not a number; this \
             argument must be a number\",\"object 1 is [lop~ foo] at canvas position (30, 70)\"],{},\
             \"help\":[\"this patch builds with -fcompat=hvcc\"]}}]",
            bx(1, "lop~", "lop~ foo", 30, 70, &[], "")
        ),
    );
    assert_eq!(
        compile(
            &d,
            &["-fcompat=hvcc", "-fdiagnostics-format=json"],
            "pj_lop.pd"
        ),
        (0, String::new())
    );
}

/// A box of a sub-patch: an unknown class and a receive, each with the sub-patch path, in both modes.
#[test]
fn a_sub_patch_box_has_its_canvas_path() {
    let d = Dir::new("sub");
    d.write(
        "pj_sunk.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#N canvas 0 0 450 300 inner 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 pjnosuch;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 30 70 pd inner;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    d.write(
        "pj_sr.pd",
        "#N canvas 0 50 450 300 12;\n#N canvas 0 0 450 300 inner 0;\n#X obj 10 10 r jfreq;\n#X obj 10 40 print got;\n\
         #X connect 0 0 1 0;\n#X restore 20 20 pd inner;\n#X obj 150 70 osc~ 440;\n#X obj 150 110 dac~;\n\
         #X connect 1 0 2 0;\n",
    );
    for mode in MODES {
        json_is(
            &d,
            mode,
            "pj_sunk.pd",
            EXIT_ERROR,
            &format!(
                "[{{\"file\":\"pj_sunk.pd\",\"line\":5,\"column\":14,\"severity\":\"error\",\"code\":\"unknown-class\",\
                 \"message\":\"unknown object class 'pjnosuch'\",\"notes\":[\"object 1 at canvas position (10, 40) \
                 in the sub-patch [pd inner]\"],{}}}]",
                bx(1, "pjnosuch", "pjnosuch", 10, 40, &["pd inner"], "")
            ),
        );
        json_is(
            &d,
            mode,
            "pj_sr.pd",
            0,
            &unexposed(
                "pj_sr.pd",
                3,
                14,
                "\"object 0 is [r jfreq] at canvas position (10, 10) in the sub-patch [pd inner]\"",
                &bx(0, "r", "r jfreq", 10, 10, &["pd inner"], ""),
            ),
        );
    }
}

/// A box inside an abstraction inside another, whose instance box is in a sub-patch of the outer abstraction: the
/// chain of two instances from the root file down, each with its file, position, text and sub-patch path.
#[test]
fn a_box_two_abstractions_deep_has_the_instance_chain() {
    let d = Dir::new("nest");
    d.write(
        "n/main.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 pdj_b;\n#X obj 150 70 osc~ 440;\n#X obj 150 110 dac~;\n\
         #X connect 1 0 2 0;\n",
    );
    d.write(
        "n/pdj_b.pd",
        "#N canvas 0 50 450 300 12;\n#N canvas 0 0 450 300 deep 0;\n#X obj 20 20 pdj_c 7;\n#X restore 40 50 pd deep;\n",
    );
    d.write(
        "n/pdj_c.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 10 10 r jfreq;\n#X obj 10 40 print got;\n#X connect 0 0 1 0;\n",
    );
    let chain = "{\"file\":\"n/main.pd\",\"line\":2,\"column\":14,\"text\":\"pdj_b\",\"canvas\":[]},\
                 {\"file\":\"n/pdj_b.pd\",\"line\":3,\"column\":14,\"text\":\"pdj_c 7\",\"canvas\":[\"pd deep\"]}";
    for mode in MODES {
        json_is(
            &d,
            mode,
            "n/main.pd",
            0,
            &unexposed(
                "n/pdj_c.pd",
                2,
                14,
                "\"object 0 is [r jfreq] at canvas position (10, 10)\",\"in the abstraction instances [pdj_b] at \
                 n/main.pd:2:14 / [pdj_c 7] at n/pdj_b.pd:3:14 in the sub-patch [pd deep]\"",
                &bx(0, "r", "r jfreq", 10, 10, &[], chain),
            ),
        );
    }
}

/// An atom box is placed at its record: its class the record's selector, its text the record's atoms after the
/// position (width, limits, label, receive and send names).
#[test]
fn an_atom_box_is_a_box_object_of_its_record() {
    let d = Dir::new("atom");
    d.write(
        "pj_atom.pd",
        "#N canvas 0 50 450 300 12;\n#N canvas 0 0 450 300 gui 0;\n#X symbolatom 50 30 10 0 0 0 - name - 0;\n\
         #X obj 50 60 print got;\n#X connect 0 0 1 0;\n#X restore 20 20 pd gui;\n#X obj 150 70 osc~ 440;\n\
         #X obj 150 110 *~ 0.1;\n#X obj 150 150 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
    );
    for mode in MODES {
        json_is(
            &d,
            mode,
            "pj_atom.pd",
            0,
            &format!(
                "[{{\"file\":\"pj_atom.pd\",\"line\":3,\"column\":21,\"severity\":\"warning\",\
                 \"code\":\"host-symbol-receive\",\"message\":\"`symbolatom` (object 0): the receive name `name` of a \
                 symbol box never fires: nothing in the patch sends to it and the host sends floats and bangs only, so \
                 the box never outputs\",\"notes\":[\"object 0 is a `symbolatom` box at canvas position (50, 30) in \
                 the sub-patch [pd gui]\"],{}}}]",
                bx(0, "symbolatom", "10 0 0 0 - name - 0", 50, 30, &["pd gui"], "")
            ),
        );
    }
}

/// A diagnostic at a record that is no box (a dropped `#X connect`) or at no position (an unused `--host-receive`)
/// keeps the object it had: no `box` key.
#[test]
fn a_diagnostic_with_no_box_has_no_box_key() {
    let d = Dir::new("none");
    d.write(
        "pj_drop.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 0 0 6 0;\n",
    );
    let gone =
        "`#X connect 0 0 6 0`: destination object 6 does not exist (the patch has 2 object(s))";
    // A pd mode drops the connection as Pd does, with a warning; hvcc mode refuses the patch.
    json_is(
        &d,
        "-fcompat=libpd",
        "pj_drop.pd",
        0,
        &format!(
            "[{{\"file\":\"pj_drop.pd\",\"line\":5,\"column\":1,\"severity\":\"warning\",\
             \"code\":\"dropped-connection\",\"message\":\"{gone}; the connection is dropped, as vanilla Pd drops it \
             (\\\"connection failed\\\")\",\"notes\":[]}}]"
        ),
    );
    json_is(
        &d,
        "-fcompat=hvcc",
        "pj_drop.pd",
        EXIT_ERROR,
        &format!(
            "[{{\"file\":\"pj_drop.pd\",\"line\":5,\"column\":1,\"severity\":\"error\",\"code\":\"bad-connection\",\
             \"message\":\"{gone}: hvcc refuses the patch\",\"notes\":[],\
             \"help\":[\"this patch builds with -fcompat=libpd or -fcompat=pdlang\"]}}]"
        ),
    );
    d.write(
        "pj_none.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n",
    );
    for mode in MODES {
        let (rc, err) = compile(
            &d,
            &[mode, "--host-receive=nosuch", "-fdiagnostics-format=json"],
            "pj_none.pd",
        );
        assert_eq!(rc, 0, "{} {}", mode, err);
        assert!(
            err.contains(
                "{\"file\":\"pj_none.pd\",\"line\":null,\"column\":null,\"severity\":\"warning\",\
                 \"code\":\"unused-host-receive\",\"message\":\"--host-receive 'nosuch' is not used: no receive of \
                 the patch has this name\",\"notes\":[]}"
            ),
            "{} {}",
            mode,
            err
        );
        assert!(!err.contains("\"box\""), "{} {}", mode, err);
    }
}
