//! The pd modes' class check names the cause it knows for a box the desugaring left as it is: a placeholder
//! `symbolatom` ([`PD_SYMBOLATOM_REFUSAL`]) and a refused ELSE `message`, `sr~` / `nyquist~` or `click` (its
//! `ext_q` reason), so the run-time queue's diagnosis (`dev queue-diag`) says what the public compile says.
//! hvcc mode keeps its texts.

use crate::control::symvals::PD_SYMBOLATOM_REFUSAL;
use crate::control::{check_lowered_classes_env, desugar_gui, queue_census, Patch};
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 900 700 10;\n";

/// `pd` parsed in `mode` and desugared.
fn in_mode(pd: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    desugar_gui(&p)
}

/// The class check's refusal of `pd` in `mode` (the `env~`-admitting form the queue's diagnosis runs).
fn class_err(pd: &str, mode: CompatMode) -> String {
    check_lowered_classes_env(&in_mode(pd, mode), true, true)
        .expect_err("refused")
        .into_text()
}

/// A symbolatom whose send and receive names are both `symq`, fed `[symbol a(` through `[s symq]` at load.
fn same_name_symbolatom() -> String {
    format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 50 symbol a;\n#X obj 20 80 s symq;\n\
         #X symbolatom 20 110 10 0 0 0 - symq symq 0;\n#X obj 20 140 r symq;\n#X obj 20 170 print out1;\n\
         #X obj 20 200 osc~ 440;\n#X obj 20 230 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n"
    )
}

/// `[loadbang] -> [1( -> [else/message 5]`'s right inlet, the loadbang also into its left one, into `[print b]`.
fn message_right_inlet() -> String {
    format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 50 1;\n#X obj 20 80 else/message 5;\n#X obj 20 110 print b;\n\
         #X obj 20 140 osc~ 440;\n#X obj 20 170 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n\
         #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n"
    )
}

const MESSAGE_RIGHT_INLET: &str =
    "control: `else/message` (node 2): a connection into the right inlet of ELSE's \
     `message` from `msg` (node 1): it replaces the stored message, which is not modelled";

#[test]
fn pd_modes_queue_diagnosis_names_a_placeholder_symbolatoms_cause() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = in_mode(&same_name_symbolatom(), mode);
        let rows = queue_census(&p);
        assert_eq!(
            rows.first().map(String::as_str),
            Some(
                format!(
                    "refusal: control: `symbolatom` (node 3): {}",
                    PD_SYMBOLATOM_REFUSAL
                )
                .as_str()
            ),
            "{:?}: {:?}",
            mode,
            rows
        );
    }
}

#[test]
fn pd_modes_queue_diagnosis_names_a_refused_else_messages_cause() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let rows = queue_census(&in_mode(&message_right_inlet(), mode));
        assert_eq!(
            rows,
            vec![
                format!("refusal: {}", MESSAGE_RIGHT_INLET),
                "queue: OK after the removals above".to_string()
            ],
            "{:?}",
            mode
        );
    }
}

/// ELSE's `sr~` fed `[1(`, `nyquist~` with a `[value]` name and `click` beside a send to a canvas name: each class
/// check refusal is the box's own reason.
#[test]
fn pd_modes_class_check_names_else_sr_nyquist_and_click_causes() {
    let sr = format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 50 1;\n#X obj 20 80 else/sr~;\n#X obj 20 110 print out1;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    );
    let ny = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 20 50 else/nyquist~ vv;\n#X obj 20 80 print out1;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    let click = format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 50 click;\n#X obj 20 80 s pd-t.pd;\n#X obj 20 110 else/click;\n\
         #X obj 20 140 print out1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n"
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            class_err(&sr, mode),
            "control: `else/sr~` (node 2): a message into ELSE's `sr~` from `msg` (node 1), which may send \
             something other than a bang: its other methods (`hz`, `khz`, `ms`, `sec`, `click`) and Pd's \"no \
             method\" post for any other message are not modelled",
            "{:?}",
            mode
        );
        assert_eq!(
            class_err(&ny, mode),
            "control: `else/nyquist~` (node 1): the symbol argument `vv` of ELSE's `nyquist~` names a `[value]` the \
             box writes on each output (`value_setfloat`), which is not lowered",
            "{:?}",
            mode
        );
        assert_eq!(
            class_err(&click, mode),
            "control: `else/click` (node 3): ELSE's `click` in a patch that sends to the canvas name `pd-t.pd` \
             (`s`, node 2): a `click` message to a canvas bangs its `click` boxes, which is not modelled",
            "{:?}",
            mode
        );
    }
}

/// A `listbox` whose send and receive names are both `abnx`, beside `[loadbang] -> [1 2( -> [s abnx]` and
/// `[r abnx] -> [print out1]`: the pd modes' static schedule refuses it with the class check's
/// [`PD_LISTBOX_REFUSAL`](crate::control::host::PD_LISTBOX_REFUSAL); hvcc mode keeps its static text.
#[test]
fn the_static_schedule_names_a_placeholder_listboxs_cause_in_the_pd_modes() {
    let pd = format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 50 1 2;\n#X obj 20 80 s abnx;\n\
         #X listbox 20 110 10 0 0 0 - abnx abnx 0;\n#X obj 20 140 r abnx;\n#X obj 20 170 print out1;\n\
         #X obj 20 200 osc~ 440;\n#X obj 20 230 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n"
    );
    // Built with no plain receive exposed to the host, so `[r abnx]` is an internal bus, not a host entry.
    let plan_err = |mode| {
        crate::control::with_host_receives(Some(Vec::new()), || {
            crate::control::ControlPlan::build(&in_mode(&pd, mode)).expect_err("refused")
        })
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = plan_err(mode);
        assert_eq!(
            e.text(),
            format!(
                "control: `listbox` (node 3): {}",
                crate::control::host::PD_LISTBOX_REFUSAL
            ),
            "{:?}",
            mode
        );
    }
    assert_eq!(
        plan_err(CompatMode::Hvcc).text(),
        "control: `listbox` (node 3): not part of the static loadbang schedule"
    );
}

/// hvcc mode knows no ELSE class: its class check keeps hvcc's verdict.
#[test]
fn hvcc_mode_class_check_keeps_its_unknown_class_text() {
    assert_eq!(
        class_err(&message_right_inlet(), CompatMode::Hvcc),
        "control: `else/message` (node 2): class `else/message` is not lowered by pdlang; hvcc rejects it too \
         (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"else/message\")"
    );
}
