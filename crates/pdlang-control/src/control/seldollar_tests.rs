//! A message box's `$k` in the pd modes names the incoming message's atoms without its selector, as Pd's
//! `message_symbol` / `message_list` / `message_anything` (src/g_text.c at f009fd8d) hand them to `binbuf_eval`: on
//! the timed path (a `[del 2]` after the `loadbang`) and on the run-time queue (a `[metro 500]`), for a `symbol`,
//! `list` and any other selector, constant or counted at run time. hvcc mode keeps hvcc's indexing, the selector as
//! `$1`. The renders against libpd are the `psdl_*` rows (tests/cases/seldollar.mk).
use super::super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// An `osc~ 440` into the `dac~` (boxes 0, 1) and a `[loadbang]` (box 2) wired to box 3, then `body`.
fn parse(body: &str, mode: CompatMode) -> Patch {
    let text = format!(
        "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n{}\
         #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n",
        body
    );
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

/// `[loadbang] -> [TIMER] -> SRC... -> [list \$1 b( -> [print o]`: `src` holds the source boxes, each feeding the
/// next from outlet 0.
fn pt(timer: &str, src: &[&str], mode: CompatMode) -> Patch {
    let mut body = format!("#X obj 0 0 {};\n", timer);
    for s in src {
        body.push_str(s);
        body.push('\n');
    }
    body.push_str("#X msg 0 0 list \\$1 b;\n#X obj 0 0 print o;\n");
    // the timer (box 3), each source in turn, the `list` box, the print
    for i in 3..4 + src.len() + 1 {
        body.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    parse(&body, mode)
}

fn plan(p: &Patch) -> ControlPlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
}

fn text(label: &str, atoms: &[TVal]) -> String {
    let v: Vec<String> = atoms
        .iter()
        .map(|a| match a {
            TVal::F(f) => format!("{}", f),
            TVal::S(s) => s.clone(),
            TVal::Bang => "bang".to_string(),
        })
        .collect();
    format!("{}: {}", label, v.join(" "))
}

/// The timed route's prints (48 kHz, 1 s).
fn timed(p: &Patch) -> Vec<String> {
    let c = plan(p);
    let t = c.timed.as_ref().expect("a timed plan");
    t.trace_at(48000.0, 48000)
        .iter()
        .map(|(_, l, a)| text(l, a))
        .collect()
}

/// The run-time queue's prints (48 kHz, 1.1 s: the ticks at 0, 500 and 1000 ms).
fn queued(p: &Patch) -> Vec<String> {
    let c = plan(p);
    let q = c.queue.as_ref().expect("a run-time queue plan");
    q.run(48000.0, 52800)
        .iter()
        .map(|(_, l, a)| text(l, a))
        .collect()
}

const DEL: &str = "del 2";
const METRO: &str = "metro 500";

#[test]
fn timed_dollar_one_of_a_symbol_message_is_its_argument() {
    for m in PD_MODES {
        let p = pt(DEL, &["#X msg 0 0 symbol foo;"], m);
        assert_eq!(timed(&p), ["o: list foo b"], "{:?}", m);
        let p = pt(DEL, &["#X obj 0 0 symbol foo;"], m);
        assert_eq!(timed(&p), ["o: list foo b"], "{:?}", m);
    }
}

#[test]
fn timed_dollar_one_of_a_list_message_is_its_first_atom() {
    for m in PD_MODES {
        let p = pt(DEL, &["#X msg 0 0 list foo;"], m);
        assert_eq!(timed(&p), ["o: list foo b"], "{:?}", m);
    }
}

#[test]
fn timed_dollar_one_of_another_selector_is_its_first_argument() {
    for m in PD_MODES {
        let p = pt(DEL, &["#X msg 0 0 foo 7;"], m);
        assert_eq!(timed(&p), ["o: 7 b"], "{:?}", m);
        // `foo 7` through `[t a]` and out of `[list trim]` is the same message
        let p = pt(DEL, &["#X msg 0 0 foo 7;", "#X obj 0 0 t a;"], m);
        assert_eq!(timed(&p), ["o: 7 b"], "{:?}", m);
        let p = pt(DEL, &["#X msg 0 0 list foo 7;", "#X obj 0 0 list trim;"], m);
        assert_eq!(timed(&p), ["o: 7 b"], "{:?}", m);
        // `list foo 7` through `[t a]` keeps its `list` selector
        let p = pt(DEL, &["#X msg 0 0 list foo 7;", "#X obj 0 0 t a;"], m);
        assert_eq!(timed(&p), ["o: list foo b"], "{:?}", m);
    }
}

#[test]
fn timed_dollar_one_of_a_symbol_into_a_box_holding_an_escaped_semicolon() {
    for m in PD_MODES {
        let p = parse(
            "#X obj 0 0 del 2;\n#X obj 0 0 symbol foo;\n#X msg 0 0 list \\$1 a\\\\\\;b;\n#X obj 0 0 print o;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            m,
        );
        // the print writes the symbol `a;b` as `atom_string` does
        assert_eq!(timed(&p), ["o: list foo a\\;b"], "{:?}", m);
    }
}

#[test]
fn queue_dollar_one_of_another_selector_is_its_first_argument() {
    for m in PD_MODES {
        let p = pt(METRO, &["#X msg 0 0 foo 7;"], m);
        assert_eq!(queued(&p), ["o: 7 b"; 3], "{:?}", m);
        let p = pt(
            METRO,
            &["#X msg 0 0 list foo 7;", "#X obj 0 0 list trim;"],
            m,
        );
        assert_eq!(queued(&p), ["o: 7 b"; 3], "{:?}", m);
        // `foo 7` out of `[route x]`'s reject outlet
        let p = parse(
            "#X obj 0 0 metro 500;\n#X msg 0 0 foo 7;\n#X obj 0 0 route x;\n#X msg 0 0 list \\$1 b;\n\
             #X obj 0 0 print o;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n\
             #X connect 6 0 7 0;\n",
            m,
        );
        assert_eq!(queued(&p), ["o: 7 b"; 3], "{:?}", m);
    }
}

#[test]
fn queue_dollar_one_of_a_counted_selector_message_is_the_count() {
    for m in PD_MODES {
        let p = parse(
            "#X obj 0 0 metro 500;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X msg 0 0 foo \\$1;\n\
             #X msg 0 0 list \\$1 b;\n#X obj 0 0 print o;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
             #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n",
            m,
        );
        assert_eq!(queued(&p), ["o: 0 b", "o: 1 b", "o: 2 b"], "{:?}", m);
    }
}

#[test]
fn queue_dollar_one_of_symbol_and_list_messages_and_symbol_led_lists() {
    for m in PD_MODES {
        let p = pt(METRO, &["#X obj 0 0 symbol foo;"], m);
        assert_eq!(queued(&p), ["o: list foo b"; 3], "{:?}", m);
        let p = pt(METRO, &["#X msg 0 0 list foo;"], m);
        assert_eq!(queued(&p), ["o: list foo b"; 3], "{:?}", m);
        // a symbol-led list out of `list append` and `t a` keeps its first symbol as `$1`
        let p = pt(
            METRO,
            &["#X msg 0 0 symbol foo;", "#X obj 0 0 list append bar;"],
            m,
        );
        assert_eq!(queued(&p), ["o: list foo b"; 3], "{:?}", m);
        let p = pt(METRO, &["#X msg 0 0 list foo 7;", "#X obj 0 0 t a;"], m);
        assert_eq!(queued(&p), ["o: list foo b"; 3], "{:?}", m);
    }
}

#[test]
fn hvcc_mode_keeps_the_selector_as_dollar_one() {
    let p = pt(METRO, &["#X msg 0 0 foo 7;"], CompatMode::Hvcc);
    assert_eq!(queued(&p), ["o: list foo b"; 3]);
}
