//! A patch the static route refuses for a run-time input it reached the queue through, and the run-time queue
//! refuses too: the error is the queue's cause, at the box the cause names (root canvas, sub-patch, abstraction
//! instance), and a last note names the box that put the patch on the queue, its place and the static text. A
//! lowering text that joins both (`<static>; the run-time control queue refuses it: <cause>`) is split the same way.
//! A refusal the queue gives no cause for (it builds the patch) keeps the static diagnostic.

use super::super::{run_io, tests::without_summary, tests::CWD, EXIT_ERROR};
use super::{field_mismatch, from_lowering, from_lowering_queue, wants_queue_cause, Where};
use pdlang_front::diag::{Code, Diag, Severity};
use pdlang_front::expr::Loc;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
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
         \"notes\":[],\"box\":{{\"object\":3,\"class\":\"r\",\"text\":\"r jf c\",\"x\":20,\"y\":110,\"canvas\":[],\
         \"instances\":[]}}}},{{\"file\":\"pq_root.pd\",\"line\":4,\"column\":14,\"severity\":\"error\",\"code\":\"send-receive\",\
         \"message\":\"`s` (object 2): {SEND_ARG}\",\"notes\":[\"object 2 is [s jf 3 @hv_event] at canvas position (20, 80)\",\
         \"reached through `r` (object 3) at pq_root.pd:5:15: runtime / host input is outside the static loadbang \
         schedule\"],\"box\":{{\"object\":2,\"class\":\"s\",\"text\":\"s jf 3 @hv_event\",\"x\":20,\"y\":80,\
         \"canvas\":[],\"instances\":[]}}}}]"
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
         \"notes\":[\"object 0 is [r jf c] at canvas position (20, 20) in the sub-patch [pd inner]\"],\"box\":{{\
         \"object\":0,\"class\":\"r\",\"text\":\"r jf c\",\"x\":20,\"y\":20,\"canvas\":[\"pd inner\"],\"instances\":[]}}}},\
         {{\"file\":\"pq_sub.pd\",\"line\":4,\"column\":14,\"severity\":\"error\",\"code\":\"send-receive\",\
         \"message\":\"`s` (object 1): {SEND_ARG}\",\"notes\":[\"object 1 is [s jf 3 @hv_event] at canvas position (20, 50) in \
         the sub-patch [pd inner]\",\"reached through `r` (object 0) at pq_sub.pd:3:14 in the sub-patch [pd inner]: \
         runtime / host input is outside the static loadbang schedule\"],\"box\":{{\"object\":1,\"class\":\"s\",\
         \"text\":\"s jf 3 @hv_event\",\"x\":20,\"y\":50,\"canvas\":[\"pd inner\"],\"instances\":[]}}}}]"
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
    let at =
        "{\"file\":\"pq_abs.pd\",\"line\":3,\"column\":14,\"text\":\"pqsendarg\",\"canvas\":[]}";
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
         \"notes\":[\"object 3 is [r jf c] at canvas position (20, 110)\",\"{inst}\"],\"box\":{{\"object\":3,\
         \"class\":\"r\",\"text\":\"r jf c\",\"x\":20,\"y\":110,\"canvas\":[],\"instances\":[{at}]}}}},\
         {{\"file\":\"pqsendarg.pd\",\"line\":4,\"column\":14,\"severity\":\"error\",\"code\":\"send-receive\",\
         \"message\":\"`s` (object 2): {SEND_ARG}\",\"notes\":[\"object 2 is [s jf 3 @hv_event] at canvas position (20, 80)\",\
         \"{inst}\",\"reached through `r` (object 3) at pqsendarg.pd:5:15: runtime / host input is outside the static \
         loadbang schedule\"],\"box\":{{\"object\":2,\"class\":\"s\",\"text\":\"s jf 3 @hv_event\",\"x\":20,\"y\":80,\
         \"canvas\":[],\"instances\":[{at}]}}}}]"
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
         \"message\":\"{cause}\",\"notes\":[\"object 4 is [phasor~] at canvas position (200, 150)\",\"{via}\"],\
         \"box\":{{\"object\":4,\"class\":\"phasor~\",\"text\":\"phasor~\",\"x\":200,\"y\":150,\"canvas\":[],\
         \"instances\":[]}}}}]"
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
                \"box\":{\"object\":1,\"class\":\"tabread\",\"text\":\"tabread t7\",\"x\":20,\"y\":60,\"canvas\":[],\
                \"instances\":[]},\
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
    let sep = "; the run-time control queue refuses it: ";
    let at_r = |t: &str| Diag::from(t).at_node(NodeId::new(3), "r");
    let at_s = || Diag::from("control: `s` (node 2): it has a word").at_node(NodeId::new(2), "s");
    let d = from_lowering_queue(&at_r(stat).joined(sep, at_s()), None, &w);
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
    let q = from_lowering_queue(&at_r(stat), Some(&at_s()), &w);
    assert_eq!(q, d);
    // A cause whose fields place no box, its text naming one: not put first.
    let unplaced = "control: `s` (node 2): it has a word";
    let d = from_lowering_queue(&at_r(stat).joined(sep, unplaced.into()), None, &w);
    assert!(d.trigger.is_none(), "{d:?}");
    assert!(from_lowering_queue(&at_r(stat), Some(&unplaced.into()), &w)
        .trigger
        .is_none());
    // A cause on the static refusal's box, or on no box: the static diagnostic, with the code set on it.
    let coded = |t: &str| at_r(t).code(Code::StaticSchedule);
    for cause in [
        Diag::from("`r` (node 3): not on the queue").at_node(NodeId::new(3), "r"),
        "a MIDI object decouples the patch".into(),
    ] {
        let msg = coded(stat).joined(sep, cause);
        assert_eq!(from_lowering_queue(&msg, None, &w), from_lowering(&msg, &w));
    }
    // A joined text with no `cause` set is not split.
    let unset = Diag::from(format!("{stat}{sep}control: `s` (node 2): it has a word").as_str())
        .at_node(NodeId::new(3), "r");
    assert_eq!(
        from_lowering_queue(&unset, None, &w),
        from_lowering(&unset, &w)
    );
    assert_eq!(
        from_lowering_queue(
            &coded(stat),
            Some(&"`r` (node 3): not on the queue".into()),
            &w
        ),
        from_lowering(&coded(stat), &w)
    );
    // The queue is asked where the refusal sets `asks_queue`, whatever its text says.
    assert!(wants_queue_cause(&at_r(stat).asks_queue()));
    assert!(!wants_queue_cause(&stat.into()));
    assert!(wants_queue_cause(
        &Diag::from("lop~ (node 1) cutoff arg is not a number").asks_queue()
    ));
    // The join with its `cause` set: no queue asked.
    let joined = at_r(stat).joined(sep, "control: `s` (node 2): it has a word".into());
    assert!(!wants_queue_cause(&joined));
    let mut asked = joined.clone();
    asked.asks_queue = true;
    assert!(!wants_queue_cause(&asked));
    // The cause is the field's text, not the text after the separator.
    let field = super::queue_at(
        joined.text(),
        Some(("control: `s` (node 2): from the field", None)),
        None,
        super::Fields {
            head: Some((NodeId::new(3), "r")),
            cause: super::CauseFields {
                head: Some((NodeId::new(2), "s")),
                ..Default::default()
            },
            ..Default::default()
        },
        &w,
    );
    assert_eq!(field.message, "`s` (object 2): from the field");
    assert_eq!(field.trigger, Some(NodeId::new(3)));
}

const STATIC_TEXT: &str =
    "control: `r` (node 3): runtime / host input is outside the static loadbang schedule";
const CAUSE_TEXT: &str = "control: `s` (node 2): it has a word";

/// A lowering refusal joining [`STATIC_TEXT`] and [`CAUSE_TEXT`], every field set to what its text says, its code
/// its cause's.
fn agreeing() -> Diag {
    let text = format!("{STATIC_TEXT}; the run-time control queue refuses it: {CAUSE_TEXT}");
    let mut cause = Diag::from(CAUSE_TEXT).code(Code::Refused);
    cause.node = Some(NodeId::new(2));
    cause.class = Some("s".into());
    let mut d = Diag::from(text.as_str()).code(Code::Refused).id("A_TEXT");
    d.node = Some(NodeId::new(3));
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
    e.node = Some(NodeId::new(4));
    e.class = Some("expr".into());
    assert_eq!(field_mismatch(&e), None);
}

#[test]
fn each_field_that_disagrees_with_the_text_is_named() {
    let cases: Vec<(&str, Diag)> = vec![
        ("expr_at: ", {
            let mut d = agreeing();
            d.expr_at = Some(Loc { atom: 0, off: 0 });
            d
        }),
        ("cause: expr_at: ", {
            let mut d = agreeing();
            d.cause.as_mut().unwrap().expr_at = Some(Loc { atom: 0, off: 0 });
            d
        }),
        (
            "expr_at: set None, the text says Some(",
            Diag::from("control: `expr` (node 4): a syntax error [expr-at 2:1]"),
        ),
        ("severity: ", {
            let mut d = Diag::from(STATIC_TEXT);
            d.severity = Severity::Warning;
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
#[should_panic(expected = "a lowering refusal's field disagrees with its text: expr_at: set")]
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
    d.expr_at = Some(Loc { atom: 7, off: 0 });
    from_lowering_queue(&d, None, &w);
}

/// The queue's own refusal is checked as the lowering's is.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "disagrees with its text: expr_at: ")]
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
    q.expr_at = Some(Loc { atom: 1, off: 0 });
    from_lowering_queue(&Diag::from(STATIC_TEXT), Some(&q), &w);
}

/// The driver takes the code set on the refusal the error's message is read from: the queue's when its cause is
/// the error, the lowering's own otherwise (a queue code is not taken for a message the queue's text is not), the
/// fallback when no code is set.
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
    let stat = Diag::from(STATIC_TEXT)
        .at_node(NodeId::new(3), "r")
        .code(Code::StaticSchedule);
    let cause = "control: `s` (node 2): takes exactly one name argument, got 2";
    let coded = Diag::from(cause)
        .code(Code::SignalBus)
        .at_node(NodeId::new(2), "s");
    let d = from_lowering_queue(&stat, Some(&coded), &w);
    assert_eq!(d.code, "signal-bus");
    // A queue refusal on the static refusal's box: the message is the lowering's.
    let same_box = Diag::from("`r` (node 3): takes exactly one name argument, got 2")
        .code(Code::SignalBus)
        .at_node(NodeId::new(3), "r");
    let d = from_lowering_queue(&stat, Some(&same_box), &w);
    assert_eq!(d, from_lowering_queue(&stat, None, &w));
    assert_eq!(d.code, "static-schedule");
    let own = "control: `osc~` (node 4): reblocks its canvas";
    let d = from_lowering_queue(&Diag::from(own).code(Code::Reblock), None, &w);
    assert_eq!(d.code, "reblock");
    // No code set: the fallback, whatever the text.
    let d = from_lowering_queue(&Diag::from(own), None, &w);
    assert_eq!(d.code, super::super::codes::FALLBACK);
}

/// A refusal whose driving class is set with no box is `unsupported-class`, whatever code is set on it; the same
/// text with no class set is not.
#[test]
fn a_driving_class_set_is_unsupported_class_whatever_its_code() {
    let tree = pdlang_front::pdtree::PdFile::parse("p.pd", "#N canvas 0 0 450 300 12;\n");
    let places = std::collections::BTreeMap::new();
    let w = Where {
        file: "p.pd",
        tree: &tree,
        flat: true,
        places: &places,
    };
    let text = "node 2 inlet 0 is driven by `pd~`, expected osc~/phasor~ (osc~/phasor~/dac~ scope)";
    let e = Diag::from(text)
        .code(Code::UnsupportedClass)
        .about_class("pd~");
    assert_eq!(field_mismatch(&e), None);
    assert_eq!(from_lowering_queue(&e, None, &w).code, "unsupported-class");
    let other = Diag::from(text).code(Code::Refused).about_class("pd~");
    assert_eq!(
        from_lowering_queue(&other, None, &w).code,
        "unsupported-class"
    );
    let unset = Diag::from(text).code(Code::Refused);
    assert_eq!(from_lowering_queue(&unset, None, &w).code, "refused");
}

/// The flat patch of [`a_set_code_is_taken_from_the_refusal_the_message_is_read_from`]: `loadbang` (node 0), a
/// message (1), `s jf 3 @hv_event` (2), `r jf c` (3), `osc~` (4), `dac~` (5), `osc~`'s wire into `dac~` on line 11.
const FIELDS_PATCH: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n\
                            #X obj 20 80 s jf 3 @hv_event;\n#X obj 20 110 r jf c;\n#X obj 20 140 osc~;\n\
                            #X obj 20 170 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
                            #X connect 4 0 5 0;\n";

/// `f` called with the [`Where`] of [`FIELDS_PATCH`] loaded in libpd mode.
fn with_fields_patch<R>(f: impl FnOnce(&Where) -> R) -> R {
    let path = "pq_fields.pd";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        FIELDS_PATCH,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, FIELDS_PATCH);
    f(&Where {
        file: path,
        tree: &tree,
        flat: true,
        places: &info.places,
    })
}

fn edge(src: usize, outlet: OutletIdx, dst: usize, inlet: InletIdx) -> pdlang_front::diag::Edge {
    pdlang_front::diag::Edge {
        src: NodeId::new(src),
        outlet,
        dst: NodeId::new(dst),
        inlet,
    }
}

#[test]
fn node_class_and_edge_set_as_the_text_says_pass_the_field_check() {
    let cases = [
        Diag::from("control: `osc~` (node 4): a word").at_node(NodeId::new(4), "osc~"),
        Diag::from("lop~ (node 1) cutoff arg is not a number").at_node(NodeId::new(1), "lop~"),
        Diag::from("`tabread~` (node 3): a word").at_node(NodeId::new(3), "tabread~"),
        // A class of several words, backticked: read whole.
        Diag::from("control: `@hv __var` (node 6): a word").at_node(NodeId::new(6), "@hv __var"),
        Diag::from("control: `(empty)` (node 2): a word").at_node(NodeId::new(2), "(empty)"),
        Diag::from("dac~ (node 5) has 2 inlet(s) but node 4 connects to inlet 7")
            .at_node(NodeId::new(5), "dac~")
            .at_edge(edge(4, OutletIdx::new(0), 5, InletIdx::new(7))),
        Diag::from("dac~ (node 5) has 2 inlet(s) but node 4 connects to inlet 7").at_edge(edge(
            4,
            OutletIdx::new(3),
            5,
            InletIdx::new(7),
        )),
        // A refusal of what a connection carries: its source, destination and inlet.
        Diag::from(
            "control: message edge from `msg` (node 3) into `vcf~` (node 1048578) inlet 2: q",
        )
        .at_edge(edge(3, OutletIdx::new(0), 1048578, InletIdx::new(2))),
        Diag::from("control: signal edge from `sig~` (node 2) into `line~` (node 7) inlet 1: no")
            .at_edge(edge(2, OutletIdx::new(0), 7, InletIdx::new(1))),
        // The class that drives a signal inlet, no box set.
        Diag::from("node 2 inlet 0 is driven by `pd~`, expected osc~ (osc~/dac~ scope)")
            .about_class("pd~"),
    ];
    for d in cases {
        assert_eq!(field_mismatch(&d), None, "{}", d.text());
    }
}

/// The box a refusal is placed at is its `node` and `class` when set, whatever its text: a text naming no box is
/// placed at the set box, and not when the set class is not the box's.
#[test]
fn lowering_at_takes_a_set_node_and_class() {
    with_fields_patch(|w| {
        let text = "a refusal whose text names no box";
        let unset = super::lowering_at(text, super::Fields::default(), w);
        assert_eq!((unset.node, unset.pos), (None, None));
        let set = super::Fields {
            head: Some((NodeId::new(4), "osc~")),
            ..Default::default()
        };
        let d = super::lowering_at(text, set, w);
        assert_eq!((d.node, d.pos), (Some(NodeId::new(4)), Some((6, 15))));
        let other = super::Fields {
            head: Some((NodeId::new(4), "lop~")),
            ..Default::default()
        };
        assert_eq!(super::lowering_at(text, other, w).node, None);
    });
}

/// A flat patch's refusal of a connection is at its `#X connect` record when `edge` is set, whatever its text.
#[test]
fn lowering_at_takes_a_set_edge() {
    with_fields_patch(|w| {
        let text = "a refusal whose text names no connection";
        let unset = super::lowering_at(text, super::Fields::default(), w);
        assert_ne!(unset.code, "bad-connection");
        let set = super::Fields {
            edge: Some((NodeId::new(4), NodeId::new(5), 0)),
            ..Default::default()
        };
        let d = super::lowering_at(text, set, w);
        assert_eq!((d.code, d.pos), ("bad-connection", Some((11, 1))));
        assert_eq!(d.notes.len(), 1, "{:?}", d.notes);
        let none = super::Fields {
            edge: Some((NodeId::new(4), NodeId::new(5), 1)),
            ..Default::default()
        };
        assert_ne!(super::lowering_at(text, none, w).code, "bad-connection");
    });
}

/// A refusal of what a connection carries (`message edge from ...`, its `edge` set, any code but
/// `bad-connection`, no `node`) is printed at no box, as its text reads, also when the connection is in the flat
/// patch; `bad-connection` with the same edge is at its `#X connect` record.
#[test]
fn a_refusal_of_what_a_connection_carries_is_at_no_box() {
    with_fields_patch(|w| {
        let text = "control: message edge from `osc~` (node 4) into the signal-only object `dac~` (node 5) \
                    inlet 0: a message edge into a signal-only object is not supported";
        let carried = Diag::from(text).code(Code::MessageIntoSignal).at_edge(edge(
            4,
            OutletIdx::new(0),
            5,
            InletIdx::new(0),
        ));
        assert_eq!(field_mismatch(&carried), None);
        let d = from_lowering_queue(&carried, None, w);
        assert_eq!((d.node, d.pos, d.code), (None, None, "message-into-signal"));
        let plain = Diag::from(text).code(Code::MessageIntoSignal);
        assert_eq!(d, from_lowering_queue(&plain, None, w));
        assert_eq!(from_lowering(&carried, w), from_lowering(&plain, w));
        let f = super::Fields::of(&carried);
        assert!(f.edge_src == Some(NodeId::new(4)) && f.edge.is_none() && f.head.is_none());
        let bad = Diag::from(text).code(Code::BadConnection).at_edge(edge(
            4,
            OutletIdx::new(0),
            5,
            InletIdx::new(0),
        ));
        assert_eq!(
            super::Fields::of(&bad).edge,
            Some((NodeId::new(4), NodeId::new(5), 0))
        );
        assert_eq!(super::Fields::of(&bad).edge_src, None);
    });
}

/// The class an `is driven by` refusal names is its `class` with no `node` when set, whatever its text: the error
/// is at the class's first box.
#[test]
fn a_driven_by_class_set_with_no_node_is_taken() {
    with_fields_patch(|w| {
        let text = "node 5 inlet 0 is driven by `osc~`, expected sig~ (sig~/dac~ scope)";
        let set = Diag::from(text)
            .code(Code::UnsupportedClass)
            .about_class("osc~");
        assert_eq!(field_mismatch(&set), None);
        let d = from_lowering_queue(&set, None, w);
        assert_eq!(
            (d.code, d.node, d.pos),
            ("unsupported-class", Some(NodeId::new(4)), Some((6, 15)))
        );
        assert_eq!(super::Fields::of(&set).driven, Some("osc~"));
        let f = super::Fields {
            driven: Some("osc~"),
            ..Default::default()
        };
        let d = super::lowering_at("a refusal whose text names no class", f, w);
        assert_eq!(
            (d.code, d.node),
            ("unsupported-class", Some(NodeId::new(4)))
        );
    });
}

/// The static refusal's box the queue's cause is reached through is the refusal's `node` and `class` when set,
/// else the source box of the connection it is about; with neither, none.
#[test]
fn queue_cause_first_takes_a_set_node_and_class() {
    with_fields_patch(|w| {
        let trigger = "runtime / host input is outside the static loadbang schedule";
        let at = |head, edge_src| super::Fields {
            head,
            edge_src,
            cause: super::CauseFields {
                head: Some((NodeId::new(2), "s")),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(super::queue_cause_first(trigger, CAUSE_TEXT, at(None, None), w).is_none());
        let d = super::queue_cause_first(
            trigger,
            CAUSE_TEXT,
            at(Some((NodeId::new(3), "r")), None),
            w,
        )
        .unwrap();
        assert_eq!(
            (d.node, d.trigger),
            (Some(NodeId::new(2)), Some(NodeId::new(3)))
        );
        assert!(super::queue_cause_first(
            trigger,
            CAUSE_TEXT,
            at(Some((NodeId::new(3), "s")), None),
            w
        )
        .is_none());
        let d = super::queue_cause_first(trigger, CAUSE_TEXT, at(None, Some(NodeId::new(4))), w)
            .unwrap();
        assert_eq!(
            (d.node, d.trigger),
            (Some(NodeId::new(2)), Some(NodeId::new(4)))
        );
        // The cause's fields unset: no cause put first, whatever box its text names.
        let unset = super::Fields {
            cause: Default::default(),
            ..at(Some((NodeId::new(3), "r")), None)
        };
        assert!(super::queue_cause_first(trigger, CAUSE_TEXT, unset, w).is_none());
    });
}

/// The queue cause's box is read from its fields, never its text: a node of a library expansion is the user's box
/// it replaced (`inside`) when the texts are made boxes of the user's files, a box of another class that took the
/// node's number the same, a cause with no box the first box of its connection other than the trigger's, and a
/// cause on a placed box that box. Unset, each places nothing; the trigger's box is never the cause's.
#[test]
fn the_queue_causes_box_is_its_fields() {
    with_fields_patch(|w| {
        let cause = |head, inside, edge, user| super::CauseFields {
            head,
            inside,
            edge,
            user,
        };
        let place = |c: super::CauseFields, t| c.place(t, w).map(|(n, p)| (n, p.class.clone()));
        let var = Some((NodeId::new(40), "@hv __var"));
        // (a) A node of a library expansion: the user's box, only when read as the user's.
        let inside = Some((NodeId::new(4), "osc~"));
        assert_eq!(
            place(cause(var, inside, None, true), NodeId::new(3)),
            Some((NodeId::new(4), "osc~".into()))
        );
        assert_eq!(place(cause(var, inside, None, false), NodeId::new(3)), None);
        assert_eq!(place(cause(var, None, None, true), NodeId::new(3)), None);
        // A `(inside ...)` box of another class than the placed one's places nothing.
        assert_eq!(
            place(
                cause(var, Some((NodeId::new(4), "s")), None, true),
                NodeId::new(3)
            ),
            None
        );
        // A node of an expansion that took the user box's number: that box, read as the user's.
        let took = Some((NodeId::new(4), "@hv __var"));
        assert_eq!(
            place(cause(took, None, None, true), NodeId::new(3)),
            Some((NodeId::new(4), "osc~".into()))
        );
        assert_eq!(place(cause(took, None, None, false), NodeId::new(3)), None);
        // (b) A coupling: its source, else its destination when the source is the trigger's or not placed.
        let e = Some((NodeId::new(4), NodeId::new(5)));
        assert_eq!(
            place(cause(None, None, e, false), NodeId::new(3)),
            Some((NodeId::new(4), "osc~".into()))
        );
        assert_eq!(
            place(cause(None, None, e, true), NodeId::new(4)),
            Some((NodeId::new(5), "dac~".into()))
        );
        assert_eq!(
            place(
                cause(None, None, Some((NodeId::new(40), NodeId::new(5))), false),
                NodeId::new(3)
            ),
            Some((NodeId::new(5), "dac~".into()))
        );
        assert_eq!(
            place(
                cause(None, None, Some((NodeId::new(4), NodeId::new(4))), false),
                NodeId::new(4)
            ),
            None
        );
        assert_eq!(place(cause(None, None, None, false), NodeId::new(3)), None);
        // (c) A cause on a placed box of its class (a message box): that box, read either way.
        for user in [false, true] {
            let msg = cause(Some((NodeId::new(1), "msg")), None, None, user);
            assert_eq!(
                place(msg, NodeId::new(3)),
                Some((NodeId::new(1), "msg".into()))
            );
            assert_eq!(place(msg, NodeId::new(1)), None);
        }
        // Another class than the placed box's: nothing, unless read as the user's box.
        assert_eq!(
            place(
                cause(Some((NodeId::new(1), "listbox")), None, None, false),
                NodeId::new(3)
            ),
            None
        );
        assert_eq!(
            place(
                cause(Some((NodeId::new(1), "listbox")), None, None, true),
                NodeId::new(3)
            ),
            Some((NodeId::new(1), "msg".into()))
        );
        assert_eq!(
            place(
                cause(Some((NodeId::new(1), "listbox x")), None, None, true),
                NodeId::new(3)
            ),
            Some((NodeId::new(1), "msg".into()))
        );
        assert_eq!(
            place(
                cause(Some((NodeId::new(1), "msg 3")), None, None, true),
                NodeId::new(3)
            ),
            None
        );
    });
}

/// Each kind of queue cause through the driver: set, put first at its box; unset, the static diagnostic.
#[test]
fn a_queue_cause_is_put_first_by_its_fields() {
    with_fields_patch(|w| {
        let stat = Diag::from(STATIC_TEXT).at_node(NodeId::new(3), "r");
        let kinds = [
            (
                Diag::from("control: `@hv __var` (node 40): a word")
                    .at_node(NodeId::new(40), "@hv __var")
                    .inside_of(NodeId::new(4), "osc~"),
                Diag::from("control: `@hv __var` (node 40): a word (inside `osc~`, node 4)"),
                4,
            ),
            (
                Diag::from(
                    "a signal -> control edge: `osc~` (node 4) outlet 0 -> `dac~` (node 5) inlet 0",
                )
                .at_edge(edge(4, OutletIdx::new(0), 5, InletIdx::new(0))),
                Diag::from(
                    "a signal -> control edge: `osc~` (node 4) outlet 0 -> `dac~` (node 5) inlet 0",
                ),
                4,
            ),
            (
                Diag::from("control: `msg` (node 1): a word").at_node(NodeId::new(1), "msg"),
                Diag::from("control: `msg` (node 1): a word"),
                1,
            ),
        ];
        for (set, unset, n) in kinds {
            assert_eq!(set.text(), unset.text());
            assert_eq!(field_mismatch(&set), None, "{}", set.text());
            let d = from_lowering_queue(&stat, Some(&set), w);
            let p = &w.places[&NodeId::new(n)];
            assert_eq!(d.pos, Some((p.line, p.col)), "{}", set.text());
            assert!(
                d.notes
                    .last()
                    .is_some_and(|m| m.message.starts_with("reached through `r` (object 3)")),
                "{d:?}"
            );
            let d = from_lowering_queue(&stat, Some(&unset), w);
            assert_eq!(d, from_lowering(&stat, w), "{}", unset.text());
        }
    });
}

/// `inside` set with no `(inside ...)` note of its box in the text is named.
#[test]
fn an_inside_box_the_text_does_not_note_is_named() {
    let mut d = Diag::from("control: `@hv __var` (node 40): a word (inside `osc~`, node 4)");
    d.links = Some(Box::new(pdlang_front::diag::Links {
        edge: None,
        inside: Some((NodeId::new(5), "osc~".into())),
    }));
    let m = field_mismatch(&d);
    assert!(
        m.as_deref()
            .is_some_and(|m| m.starts_with("inside: set (5, ")),
        "{m:?}"
    );
    let ok = Diag::from("control: `@hv __var` (node 40): a word").inside_of(NodeId::new(4), "osc~");
    assert_eq!(field_mismatch(&ok), None);
}

/// A text with no field set is placed at no box, whatever box or connection it names; its fields place it: a box
/// the text starts with, the box a library expansion's node is made (`(inside ...)`), a joined queue cause and a
/// connection.
#[test]
fn a_text_is_placed_by_its_fields_alone() {
    with_fields_patch(|w| {
        let dac = "dac~ (node 5) has 2 inlet(s) but node 4 connects to inlet 0";
        let sep = "; the run-time control queue refuses it: ";
        let cases = [
            Diag::from("control: `osc~` (node 4): a word").at_node(NodeId::new(4), "osc~"),
            inside_set(
                Diag::from("control: `@hv __var` (node 40): a word (inside `osc~`, node 4)")
                    .at_node(NodeId::new(40), "@hv __var"),
                4,
                "osc~",
            ),
            Diag::from(STATIC_TEXT)
                .at_node(NodeId::new(3), "r")
                .joined(sep, Diag::from(CAUSE_TEXT).at_node(NodeId::new(2), "s")),
            Diag::from(dac)
                .at_node(NodeId::new(5), "dac~")
                .at_edge(edge(4, OutletIdx::new(0), 5, InletIdx::new(0)))
                .code(Code::BadConnection),
        ];
        for d in cases {
            let set = from_lowering_queue(&d, None, w);
            assert!(set.pos.is_some(), "{}: {:?}", d.text(), set);
            let plain = Diag::from(d.text());
            let unset = from_lowering_queue(&plain, None, w);
            assert_eq!((unset.pos, unset.node), (None, None), "{}", d.text());
            assert_eq!(unset, from_lowering(&plain, w), "{}", d.text());
        }
    });
}

/// `d` with `inside` set to box `m` of class `x` and its text kept (a text that already holds the note).
fn inside_set(mut d: Diag, m: usize, x: &str) -> Diag {
    d.links.get_or_insert_with(Default::default).inside = Some((NodeId::new(m), x.into()));
    d
}

/// A flat libpd-mode patch with a message box (node 1) whose `;` part sends to `tbl`, and a `tabwrite tbl` (2).
const SEND_PART_PATCH: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n\
                               #X msg 20 50 1 \\; tbl sinesum 8 1;\n#X obj 20 80 tabwrite tbl;\n\
                               #X connect 0 0 1 0;\n";

/// `f` called with the [`Where`] of `text` loaded in libpd mode.
fn with_patch<R>(text: &str, f: impl FnOnce(&Where) -> R) -> R {
    let path = "pq_lead.pd";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        text,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, text);
    f(&Where {
        file: path,
        tree: &tree,
        flat: true,
        places: &info.places,
    })
}

/// A refusal of a library expansion's node is made the user's box the expansion replaced by its `inside` field:
/// the note dropped from the text, the box the field names the text's leading box; unset, the text is kept.
#[test]
fn the_inside_field_makes_the_leading_box_the_user_box() {
    with_fields_patch(|w| {
        let text = "control: `@hv __var` (node 40): a word (inside `osc~`, node 4)";
        let set = inside_set(
            Diag::from(text).at_node(NodeId::new(40), "@hv __var"),
            4,
            "osc~",
        );
        let (t, h) = super::user_nodes_head(text, Some(&set), w);
        assert_eq!(t, "control: `osc~` (node 4): a word");
        assert_eq!(h, Some((NodeId::new(4), "osc~".to_string())));
        // The fields alone: no `inside`, no rewrite whatever the text says.
        let unset = Diag::from(text).at_node(NodeId::new(40), "@hv __var");
        assert_eq!(
            super::user_nodes_head(text, Some(&unset), w),
            (text.to_string(), None)
        );
        // An `inside` box with no place is no user box.
        let gone = inside_set(
            Diag::from(text).at_node(NodeId::new(40), "@hv __var"),
            9,
            "osc~",
        );
        assert_eq!(super::user_nodes_head(text, Some(&gone), w).1, None);
    });
}

/// A library expansion's node that took the user box's number is named under the box's own class when its `class`
/// field is not the box's; its text's class is not read.
#[test]
fn the_class_field_makes_a_numbered_box_its_own_class() {
    with_fields_patch(|w| {
        let text = "control: `@hv __phasor` (node 4): a word";
        let set = Diag::from(text).at_node(NodeId::new(4), "@hv __phasor");
        let (t, h) = super::user_nodes_head(text, Some(&set), w);
        assert_eq!(t, "control: `osc~` (node 4): a word");
        assert_eq!(h, Some((NodeId::new(4), "osc~".to_string())));
        // The box's own class set: kept, whatever the text names it.
        let own = Diag::from(text).at_node(NodeId::new(4), "osc~");
        assert_eq!(
            super::user_nodes_head(text, Some(&own), w),
            (text.to_string(), None)
        );
        // No field set: kept.
        assert_eq!(
            super::user_nodes_head(text, Some(&Diag::from(text)), w),
            (text.to_string(), None)
        );
    });
}

/// A send made from a message box's `;` part, the leading box of a refusal set to it and listed with its message
/// box (`send_parts`), is that message box; with no field set it is kept. So is a later `` `s` `` with no box.
#[test]
fn a_send_made_from_a_message_box_part_is_made_the_message_box() {
    with_patch(SEND_PART_PATCH, |w| {
        let text = "`s` (node 9): a `sinesum` message sent to table `tbl` is not lowered";
        let set = Diag::from(text)
            .at_node(NodeId::new(9), "s")
            .send_part_of(NodeId::new(9), NodeId::new(1));
        let (t, h) = super::user_nodes_head(text, Some(&set), w);
        assert_eq!(
            t,
            "`msg` (node 1): a `sinesum` message sent to table `tbl` is not lowered"
        );
        assert_eq!(h, Some((NodeId::new(1), "msg".to_string())));
        assert_eq!(
            super::user_nodes_head(text, Some(&Diag::from(text)), w),
            (text.to_string(), None)
        );
        let later = "`tabwrite` (node 2): over table `tbl`: `s` (node 9) may write it";
        let want = "`tabwrite` (node 2): over table `tbl`: `msg` (node 1) may write it";
        let set = Diag::from(later)
            .at_node(NodeId::new(2), "tabwrite")
            .send_part_of(NodeId::new(9), NodeId::new(1));
        assert_eq!(super::user_nodes_head(later, Some(&set), w).0, want);
        assert_eq!(
            super::user_nodes_head(
                later,
                Some(&Diag::from(later).at_node(NodeId::new(2), "tabwrite")),
                w
            )
            .0,
            later
        );
    });
}

/// A later `` `s` `` of the refusal a warning quotes ([`Warning::quoting`]), a send made from a message box's `;`
/// part listed with its message box (`send_parts`), is that message box; with no part listed it keeps its words.
#[test]
fn a_quoted_refusals_send_part_is_made_the_message_box() {
    use pdlang_control::control::warn::{Warning, UNSENT_RECEIVE};
    with_patch(SEND_PART_PATCH, |w| {
        let later = "control: `tabwrite` (node 2): over table `tbl`: `s` (node 9) may write it";
        let text = format!("`loadbang` (node 0): no host input: {}", later);
        let text = text.as_str();
        let quoted = |cause: Diag| {
            Warning::new(UNSENT_RECEIVE, Some(NodeId::new(0)), text)
                .about("loadbang")
                .quoting(cause)
        };
        let set = Diag::from(later)
            .at_node(NodeId::new(2), "tabwrite")
            .send_part_of(NodeId::new(9), NodeId::new(1));
        assert_eq!(
            super::warning_nodes(text, &quoted(set), w).0,
            "`loadbang` (node 0): no host input: control: `tabwrite` (node 2): over table `tbl`: \
             `msg` (node 1) may write it"
        );
        let unlisted = Diag::from(later).at_node(NodeId::new(2), "tabwrite");
        assert_eq!(super::warning_nodes(text, &quoted(unlisted), w).0, text);
    });
}

/// A joined cause's segment is made the user's by the cause's own fields, the static text's by the refusal's.
#[test]
fn a_joined_cause_is_made_the_users_by_its_own_fields() {
    with_fields_patch(|w| {
        let sep = "; the run-time control queue refuses it: ";
        let cause = Diag::from("control: `@hv __var` (node 40): a word")
            .at_node(NodeId::new(40), "@hv __var")
            .inside_of(NodeId::new(4), "osc~");
        let d = Diag::from(STATIC_TEXT)
            .at_node(NodeId::new(3), "r")
            .joined(sep, cause);
        let (t, h) = super::user_nodes_head(d.text(), Some(&d), w);
        assert_eq!(
            t,
            format!("{}{}control: `osc~` (node 4): a word", STATIC_TEXT, sep)
        );
        assert_eq!(h, None);
        // The same text with no cause set: the cause's segment is kept.
        let plain = Diag::from(d.text()).at_node(NodeId::new(3), "r");
        assert_eq!(
            super::user_nodes_head(d.text(), Some(&plain), w).0,
            d.text()
        );
    });
}

/// A warning's first segment is made the user's from its fields, a later one from the fields of the refusal the
/// warning quotes ([`Warning::quoting`]); with none quoted, the later segment is kept as it reads.
#[test]
fn a_warnings_text_is_made_the_users_from_its_fields() {
    use pdlang_control::control::warn::{Warning, UNSENT_RECEIVE};
    with_fields_patch(|w| {
        let cause = Diag::from("control: `@hv __var` (node 40): a word")
            .at_node(NodeId::new(40), "@hv __var")
            .inside_of(NodeId::new(4), "osc~");
        let text = format!("`r` (node 3) `jf`: no host input: {}", cause);
        let text = text.as_str();
        let recv = Warning::new(UNSENT_RECEIVE, Some(NodeId::new(3)), text)
            .about("r")
            .quoting(cause.clone());
        assert_eq!(
            super::warning_nodes(text, &recv, w).0,
            "`r` (node 3) `jf`: no host input: control: `osc~` (node 4): a word"
        );
        let words = Warning::new(UNSENT_RECEIVE, Some(NodeId::new(3)), text).about("r");
        assert_eq!(super::warning_nodes(text, &words, w).0, text);
        // A quoted refusal of no box (the host cap's reason): nothing is made of its words.
        let capped = Diag::from("control: `@hv __var` (node 40): a word (inside `osc~`, node 4)");
        let text = format!("`r` (node 3) `jf`: no host input: {}", capped);
        let reason = Warning::new(UNSENT_RECEIVE, Some(NodeId::new(3)), text.as_str())
            .about("r")
            .quoting(capped);
        assert_eq!(super::warning_nodes(&text, &reason, w).0, text);
        let other = "`@hv __phasor` (node 4): a word";
        let set = Warning::new(UNSENT_RECEIVE, Some(NodeId::new(4)), other).about("@hv __phasor");
        assert_eq!(
            super::warning_nodes(other, &set, w).0,
            "`osc~` (node 4): a word"
        );
        let unset = Warning::new(UNSENT_RECEIVE, Some(NodeId::new(4)), other);
        assert_eq!(super::warning_nodes(other, &unset, w).0, other);
    });
}
