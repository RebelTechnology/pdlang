//! A patch the static route refuses for a run-time input it reached the queue through, and the run-time queue
//! refuses too: the error is the queue's cause, at the box the cause names (root canvas, sub-patch, abstraction
//! instance), and a last note names the box that put the patch on the queue, its place and the static text. A
//! lowering text that joins both (`<static>; the run-time control queue refuses it: <cause>`) is split the same way.
//! A refusal the queue gives no cause for (it builds the patch) keeps the static diagnostic.

use super::super::{run_io, tests::without_summary, tests::CWD, EXIT_ERROR};
use super::{field_mismatch, from_lowering, from_lowering_queue, wants_queue_cause, Where};
use pdlang_front::diag::{Code, Diag, Severity};
use pdlang_front::expr::Loc;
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

/// Compile `file` of `d` with `flags`, from inside `d` (short file names in the diagnostics): the exit code and
/// standard error.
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
    // The count at the end is `allerrs_tests`'.
    (rc, without_summary(&String::from_utf8_lossy(&e)))
}

/// Each of `modes` (with `flags`) refuses `file` with standard error `text`; with JSON diagnostics, `json`.
fn refused_with(d: &Dir, modes: &[&str], flags: &[&str], file: &str, text: &str, json: &str) {
    for mode in modes {
        let mut f = vec![*mode];
        f.extend(flags);
        let (rc, err) = compile(d, &f, file);
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        assert_eq!(err, text, "{}", mode);
        f.push("-fdiagnostics-format=json");
        let (rc, err) = compile(d, &f, file);
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        assert_eq!(err.trim_end(), json, "{}", mode);
    }
}

const PD_MODES: [&str; 2] = ["-fcompat=libpd", "-fcompat=pdlang"];

/// The text of a send with a word and a host annotation after its name (`[s jf 3 @hv_event]`, kept as it is in
/// every mode), which the queue refuses; no help names an edit (the words are hvcc's).
const SEND_ARG: &str =
    "a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a receiver \
                        priority) is not supported";

/// The warning on `[r jf c]`'s extra word, at `place` (`file:line:col`).
fn extra_word(place: &str, ordinal: usize) -> String {
    format!(
        "{place}: warning: `r` (object {ordinal}): the word `c` after the name `jf` is ignored (Pd's `r` reads only \
         its name) [-Wextra-arguments]\n"
    )
}

#[test]
fn a_root_receive_the_static_route_refuses_shows_the_queues_cause_at_the_send() {
    let d = Dir::new("qcause_root");
    d.write(
        "pq_root.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n#X obj 20 80 s jf 3 @hv_event;\n\
         #X obj 20 110 r jf c;\n#X obj 20 140 osc~;\n#X obj 20 170 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    let text = format!(
        "{}#X obj 20 110 r jf c;\n              ^\n\
         pq_root.pd:4:14: error: `s` (object 2): {SEND_ARG} [send-receive]\n#X obj 20 80 s jf 3 @hv_event;\n             ^\n\
         pq_root.pd:4:14: note: object 2 is [s jf 3 @hv_event] at canvas position (20, 80)\n\
         pq_root.pd:4:14: note: reached through `r` (object 3) at pq_root.pd:5:15: runtime / host input is outside \
         the static loadbang schedule\n",
        extra_word("pq_root.pd:5:15", 3)
    );
    let json = format!(
        "[{{\"file\":\"pq_root.pd\",\"line\":5,\"column\":15,\"severity\":\"warning\",\"code\":\"extra-arguments\",\
         \"message\":\"`r` (object 3): the word `c` after the name `jf` is ignored (Pd's `r` reads only its name)\",\
         \"notes\":[]}},{{\"file\":\"pq_root.pd\",\"line\":4,\"column\":14,\"severity\":\"error\",\"code\":\"send-receive\",\
         \"message\":\"`s` (object 2): {SEND_ARG}\",\"notes\":[\"object 2 is [s jf 3 @hv_event] at canvas position (20, 80)\",\
         \"reached through `r` (object 3) at pq_root.pd:5:15: runtime / host input is outside the static loadbang \
         schedule\"]}}]"
    );
    refused_with(&d, &PD_MODES, &[], "pq_root.pd", &text, &json);
}

#[test]
fn a_sub_patch_receive_shows_the_queues_cause_at_the_send_in_the_sub_patch() {
    let d = Dir::new("qcause_sub");
    d.write(
        "pq_sub.pd",
        "#N canvas 0 0 900 700 10;\n#N canvas 0 22 450 300 inner 0;\n#X obj 20 20 r jf c;\n#X obj 20 50 s jf 3 @hv_event;\n\
         #X obj 20 80 loadbang;\n#X msg 20 110 440;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n\
         #X restore 20 20 pd inner;\n#X obj 20 50 osc~ 220;\n#X obj 20 80 dac~;\n#X connect 1 0 2 0;\n",
    );
    let text = format!(
        "{}#X obj 20 20 r jf c;\n             ^\n\
         pq_sub.pd:3:14: note: object 0 is [r jf c] at canvas position (20, 20) in the sub-patch [pd inner]\n\
         pq_sub.pd:4:14: error: `s` (object 1): {SEND_ARG} [send-receive]\n#X obj 20 50 s jf 3 @hv_event;\n             ^\n\
         pq_sub.pd:4:14: note: object 1 is [s jf 3 @hv_event] at canvas position (20, 50) in the sub-patch [pd inner]\n\
         pq_sub.pd:4:14: note: reached through `r` (object 0) at pq_sub.pd:3:14 in the sub-patch [pd inner]: runtime \
         / host input is outside the static loadbang schedule\n",
        extra_word("pq_sub.pd:3:14", 0)
    );
    let json = format!(
        "[{{\"file\":\"pq_sub.pd\",\"line\":3,\"column\":14,\"severity\":\"warning\",\"code\":\"extra-arguments\",\
         \"message\":\"`r` (object 0): the word `c` after the name `jf` is ignored (Pd's `r` reads only its name)\",\
         \"notes\":[\"object 0 is [r jf c] at canvas position (20, 20) in the sub-patch [pd inner]\"]}},\
         {{\"file\":\"pq_sub.pd\",\"line\":4,\"column\":14,\"severity\":\"error\",\"code\":\"send-receive\",\
         \"message\":\"`s` (object 1): {SEND_ARG}\",\"notes\":[\"object 1 is [s jf 3 @hv_event] at canvas position (20, 50) in \
         the sub-patch [pd inner]\",\"reached through `r` (object 0) at pq_sub.pd:3:14 in the sub-patch [pd inner]: \
         runtime / host input is outside the static loadbang schedule\"]}}]"
    );
    refused_with(&d, &PD_MODES, &[], "pq_sub.pd", &text, &json);
}

#[test]
fn an_abstraction_receive_shows_the_queues_cause_at_the_send_in_the_instance() {
    let d = Dir::new("qcause_abs");
    d.write(
        "pq_abs.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 osc~ 220;\n#X obj 20 60 pqsendarg;\n#X obj 20 100 dac~;\n\
         #X connect 0 0 2 0;\n",
    );
    d.write(
        "pqsendarg.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n#X obj 20 80 s jf 3 @hv_event;\n\
         #X obj 20 110 r jf c;\n#X obj 20 140 osc~;\n#X obj 20 170 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    let inst = "in the abstraction instance [pqsendarg] at pq_abs.pd:3:14";
    let text = format!(
        "{}#X obj 20 110 r jf c;\n              ^\n\
         pqsendarg.pd:5:15: note: object 3 is [r jf c] at canvas position (20, 110)\n\
         pqsendarg.pd:5:15: note: {inst}\n\
         pqsendarg.pd:4:14: error: `s` (object 2): {SEND_ARG} [send-receive]\n#X obj 20 80 s jf 3 @hv_event;\n             ^\n\
         pqsendarg.pd:4:14: note: object 2 is [s jf 3 @hv_event] at canvas position (20, 80)\n\
         pqsendarg.pd:4:14: note: {inst}\n\
         pqsendarg.pd:4:14: note: reached through `r` (object 3) at pqsendarg.pd:5:15: runtime / host input is outside \
         the static loadbang schedule\n",
        extra_word("pqsendarg.pd:5:15", 3)
    );
    let json = format!(
        "[{{\"file\":\"pqsendarg.pd\",\"line\":5,\"column\":15,\"severity\":\"warning\",\"code\":\"extra-arguments\",\
         \"message\":\"`r` (object 3): the word `c` after the name `jf` is ignored (Pd's `r` reads only its name)\",\
         \"notes\":[\"object 3 is [r jf c] at canvas position (20, 110)\",\"{inst}\"]}},\
         {{\"file\":\"pqsendarg.pd\",\"line\":4,\"column\":14,\"severity\":\"error\",\"code\":\"send-receive\",\
         \"message\":\"`s` (object 2): {SEND_ARG}\",\"notes\":[\"object 2 is [s jf 3 @hv_event] at canvas position (20, 80)\",\
         \"{inst}\",\"reached through `r` (object 3) at pqsendarg.pd:5:15: runtime / host input is outside the static \
         loadbang schedule\"]}}]"
    );
    refused_with(&d, &PD_MODES, &[], "pq_abs.pd", &text, &json);
}

#[test]
fn a_joined_refusal_shows_the_queues_cause_at_the_signal_object() {
    // `[r pin]` into `phasor~`'s phase inlet, which also takes a signal (no queue target in any mode): the lowering's
    // text joins the static refusal and the queue's cause.
    let d = Dir::new("qcause_joined");
    d.write(
        "pq_pin.pd",
        "#N canvas 0 0 600 400 10;\n#X obj 10 10 r pin;\n#X obj 100 10 sig~ 1;\n#X obj 100 40 *~ 0;\n\
         #X obj 10 360 dac~;\n#X obj 200 150 phasor~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n\
         #X connect 1 0 4 0;\n#X connect 1 0 4 1;\n#X connect 0 0 4 1;\n#X connect 4 0 3 0;\n",
    );
    let cause = "a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `phasor~` \
                 (object 4) inlet 1";
    let via = "reached through `r` (object 0) at pq_pin.pd:2:14: runtime / host input is outside the static \
               loadbang schedule";
    let text = format!(
        "pq_pin.pd:6:16: error: {cause} [undriven-signal-edge]\n#X obj 200 150 phasor~;\n               ^\n\
         pq_pin.pd:6:16: note: object 4 is [phasor~] at canvas position (200, 150)\npq_pin.pd:6:16: note: {via}\n"
    );
    let json = format!(
        "[{{\"file\":\"pq_pin.pd\",\"line\":6,\"column\":16,\"severity\":\"error\",\"code\":\"undriven-signal-edge\",\
         \"message\":\"{cause}\",\"notes\":[\"object 4 is [phasor~] at canvas position (200, 150)\",\"{via}\"]}}]"
    );
    refused_with(
        &d,
        &["-fcompat=libpd", "-fcompat=pdlang", "-fcompat=hvcc"],
        &["--host-receive-all"],
        "pq_pin.pd",
        &text,
        &json,
    );
}

#[test]
fn a_refusal_the_queue_gives_no_cause_for_keeps_the_static_diagnostic() {
    // hvcc mode: the static route refuses the `tabread`, which the run-time queue builds (`dev queue-diag`: OK).
    let d = Dir::new("qcause_none");
    d.write(
        "pq_tbl.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 loadbang;\n#X obj 20 60 tabread t7;\n#X obj 20 100 osc~;\n\
         #X obj 20 140 dac~;\n#X obj 200 20 table t7 8;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n",
    );
    let text = "pq_tbl.pd:3:14: error: `tabread` (object 1): tables are outside the static loadbang schedule \
                [static-schedule]\n\
                #X obj 20 60 tabread t7;\n             ^\n\
                pq_tbl.pd:3:14: note: object 1 is [tabread t7] at canvas position (20, 60)\n\
                pq_tbl.pd:3:14: help: this patch builds with -fcompat=libpd or -fcompat=pdlang\n";
    let json = "[{\"file\":\"pq_tbl.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"static-schedule\",\
                \"message\":\"`tabread` (object 1): tables are outside the static loadbang schedule\",\
                \"notes\":[\"object 1 is [tabread t7] at canvas position (20, 60)\"],\
                \"help\":[\"this patch builds with -fcompat=libpd or -fcompat=pdlang\"]}]";
    refused_with(&d, &["-fcompat=hvcc"], &[], "pq_tbl.pd", text, json);
}

/// A joined text whose cause keeps the queue's `control: ` prefix loses it; a cause that names only the static
/// refusal's box, or no box, leaves the diagnostic [`from_lowering`]'s.
#[test]
fn a_joined_cause_loses_its_stage_prefix_and_a_cause_on_the_same_box_changes_nothing() {
    let path = "pq_unit.pd";
    let text = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n#X obj 20 80 s jf 3 @hv_event;\n\
                #X obj 20 110 r jf c;\n#X obj 20 140 osc~;\n#X obj 20 170 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        text,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, text);
    let w = Where {
        file: path,
        tree: &tree,
        flat: true,
        places: &info.places,
    };
    let stat =
        "control: `r` (node 3): runtime / host input is outside the static loadbang schedule";
    let d = from_lowering_queue(
        &format!(
            "{stat}; the run-time control queue refuses it: control: `s` (node 2): it has a word"
        )
        .into(),
        None,
        &w,
    );
    assert_eq!(d.message, "`s` (object 2): it has a word");
    assert_eq!(d.pos, Some((4, 14)));
    assert_eq!(
        d.notes.last().map(|n| n.message.as_str()),
        Some(
            "reached through `r` (object 3) at pq_unit.pd:5:15: runtime / host input is outside the static \
             loadbang schedule"
        )
    );
    // The queue's own refusal (asked for by the driver) is read the same way.
    let q = from_lowering_queue(
        &stat.into(),
        Some(&"control: `s` (node 2): it has a word".into()),
        &w,
    );
    assert_eq!(q, d);
    for msg in [
        format!("{stat}; the run-time control queue refuses it: `r` (node 3): not on the queue"),
        format!("{stat}; the run-time control queue refuses it: a MIDI object decouples the patch"),
    ] {
        let msg = Diag::from(msg);
        assert_eq!(from_lowering_queue(&msg, None, &w), from_lowering(&msg, &w));
    }
    assert_eq!(
        from_lowering_queue(
            &stat.into(),
            Some(&"`r` (node 3): not on the queue".into()),
            &w
        ),
        from_lowering(&stat.into(), &w)
    );
    assert!(wants_queue_cause(stat));
    assert!(!wants_queue_cause(&format!(
        "{stat}; the run-time control queue refuses it: x"
    )));
    assert!(!wants_queue_cause(
        "lop~ (node 1) cutoff arg is not a number"
    ));
}

const STATIC_TEXT: &str =
    "control: `r` (node 3): runtime / host input is outside the static loadbang schedule";
const CAUSE_TEXT: &str = "control: `s` (node 2): it has a word";

/// The code the driver reads from `text`.
fn code_read(text: &str) -> Code {
    let name = super::super::codes::classify(text);
    *Code::ALL.iter().find(|c| c.name() == name).unwrap()
}

/// A lowering refusal joining [`STATIC_TEXT`] and [`CAUSE_TEXT`], every field set to what its text says.
fn agreeing() -> Diag {
    let text = format!("{STATIC_TEXT}; the run-time control queue refuses it: {CAUSE_TEXT}");
    let mut cause = Diag::from(CAUSE_TEXT).code(code_read(CAUSE_TEXT));
    cause.node = Some(2);
    cause.class = Some("s".into());
    let mut d = Diag::from(text.as_str())
        .code(code_read(&text))
        .id("A_TEXT");
    d.node = Some(3);
    d.class = Some("r".into());
    d.cause = Some(Box::new(cause));
    d
}

#[test]
fn a_diag_with_no_field_set_or_its_fields_as_the_text_says_passes_the_field_check() {
    for t in [
        STATIC_TEXT,
        CAUSE_TEXT,
        "lop~ (node 1) cutoff arg is not a number",
        "control: a thing went wrong\nsecond line",
        "",
    ] {
        assert_eq!(field_mismatch(&Diag::from(t)), None, "{t}");
    }
    assert_eq!(field_mismatch(&agreeing()), None);
    let mut e = Diag::from("control: `expr` (node 4): a syntax error [expr-at 2:1]");
    e.expr_at = Some(Loc { atom: 2, off: 1 });
    e.node = Some(4);
    e.class = Some("expr".into());
    assert_eq!(field_mismatch(&e), None);
}

#[test]
fn each_field_that_disagrees_with_the_text_is_named() {
    let wrong_code = if code_read(STATIC_TEXT) == Code::NoMethod {
        Code::Reblock
    } else {
        Code::NoMethod
    };
    let cases: Vec<(&str, Diag)> = vec![
        ("code: ", agreeing().code(wrong_code)),
        ("node: ", {
            let mut d = agreeing();
            d.node = Some(2);
            d
        }),
        ("class: ", {
            let mut d = agreeing();
            d.class = Some("s".into());
            d
        }),
        ("expr_at: ", {
            let mut d = agreeing();
            d.expr_at = Some(Loc { atom: 0, off: 0 });
            d
        }),
        ("cause: set ", {
            let mut d = agreeing();
            d.cause = Some(Box::new(Diag::from("another cause")));
            d
        }),
        ("cause: node: ", {
            let mut d = agreeing();
            d.cause.as_mut().unwrap().node = Some(3);
            d
        }),
        ("severity: ", {
            let mut d = Diag::from(STATIC_TEXT);
            d.severity = Severity::Warning;
            d
        }),
        ("node: ", {
            let mut d = Diag::from("a text naming no box");
            d.node = Some(0);
            d
        }),
    ];
    for (field, d) in cases {
        let m = field_mismatch(&d);
        assert!(
            m.as_deref().is_some_and(|m| m.starts_with(field)),
            "{field}: {m:?}"
        );
    }
}

/// The driver's own path runs the check: in a debug build a field set to what its text does not say stops the
/// compile.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a lowering refusal's field disagrees with its text: node: set 7")]
fn a_disagreeing_field_fires_the_check_in_a_debug_build() {
    let tree = pdlang_front::pdtree::PdFile::parse("p.pd", "#N canvas 0 0 450 300 12;\n");
    let places = std::collections::BTreeMap::new();
    let w = Where {
        file: "p.pd",
        tree: &tree,
        flat: true,
        places: &places,
    };
    let mut d = Diag::from(STATIC_TEXT);
    d.node = Some(7);
    from_lowering_queue(&d, None, &w);
}

/// The queue's own refusal is checked as the lowering's is.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "disagrees with its text: class: ")]
fn a_disagreeing_field_of_the_queues_refusal_fires_the_check() {
    let tree = pdlang_front::pdtree::PdFile::parse("p.pd", "#N canvas 0 0 450 300 12;\n");
    let places = std::collections::BTreeMap::new();
    let w = Where {
        file: "p.pd",
        tree: &tree,
        flat: true,
        places: &places,
    };
    let mut q = Diag::from(CAUSE_TEXT);
    q.class = Some("r".into());
    from_lowering_queue(&Diag::from(STATIC_TEXT), Some(&q), &w);
}

/// The driver takes the code set on the refusal the error's message is read from: the queue's when its cause is
/// the error, the lowering's own otherwise (a queue code is not taken for a message the queue's text is not), each
/// what the text gives when no code is set.
#[test]
fn a_set_code_is_taken_from_the_refusal_the_message_is_read_from() {
    let path = "pq_code.pd";
    let text = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n#X obj 20 80 s jf 3 @hv_event;\n\
                #X obj 20 110 r jf c;\n#X obj 20 140 osc~;\n#X obj 20 170 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        text,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, text);
    let w = Where {
        file: path,
        tree: &tree,
        flat: true,
        places: &info.places,
    };
    let stat = Diag::from(STATIC_TEXT);
    let cause = "control: `s` (node 2): takes exactly one name argument, got 2";
    let coded = Diag::from(cause).code(Code::SignalBus);
    let d = from_lowering_queue(&stat, Some(&coded), &w);
    assert_eq!(d.code, "signal-bus");
    assert_eq!(d, from_lowering_queue(&stat, Some(&cause.into()), &w));
    // A queue refusal naming only the static refusal's box: the message is the lowering's.
    let same_box = "`r` (node 3): takes exactly one name argument, got 2";
    let d = from_lowering_queue(&stat, Some(&Diag::from(same_box).code(Code::SignalBus)), &w);
    assert_eq!(d, from_lowering_queue(&stat, None, &w));
    assert_ne!(d.code, "signal-bus");
    let own = "control: `osc~` (node 4): reblocks its canvas";
    let d = from_lowering_queue(&Diag::from(own).code(Code::Reblock), None, &w);
    assert_eq!(d.code, "reblock");
    assert_eq!(d, from_lowering_queue(&own.into(), None, &w));
}

/// A code its text gives only past the first line passes the field check, which reads the whole text, but not the
/// driver's take of it, which reads the message: in a debug build the compile stops.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a lowering refusal's code reblock is not its message's refused")]
fn a_set_code_the_message_reads_otherwise_fires_in_a_debug_build() {
    let tree = pdlang_front::pdtree::PdFile::parse("p.pd", "#N canvas 0 0 450 300 12;\n");
    let places = std::collections::BTreeMap::new();
    let w = Where {
        file: "p.pd",
        tree: &tree,
        flat: true,
        places: &places,
    };
    let e = Diag::from("control: `osc~` (node 4): a first line\nit reblocks its canvas")
        .code(Code::Reblock);
    assert_eq!(field_mismatch(&e), None);
    from_lowering_queue(&e, None, &w);
}

/// A text naming the class that drives a signal inlet is read as `unsupported-class`, not by the rules: that code
/// set on it passes the field check and is the diagnostic's, and the rules' reading of it is named as wrong.
#[test]
fn a_driven_by_text_reads_as_unsupported_class() {
    let tree = pdlang_front::pdtree::PdFile::parse("p.pd", "#N canvas 0 0 450 300 12;\n");
    let places = std::collections::BTreeMap::new();
    let w = Where {
        file: "p.pd",
        tree: &tree,
        flat: true,
        places: &places,
    };
    let text =
        "node 2 inlet 0 is driven by `loop~`, expected osc~/phasor~ (osc~/phasor~/dac~ scope)";
    let e = Diag::from(text).code(Code::UnsupportedClass);
    assert_eq!(field_mismatch(&e), None);
    assert_eq!(from_lowering_queue(&e, None, &w).code, "unsupported-class");
    let read = code_read(text);
    assert_ne!(read, Code::UnsupportedClass);
    let m = field_mismatch(&Diag::from(text).code(read)).unwrap_or_default();
    assert!(m.starts_with("code: "), "{m}");
}
