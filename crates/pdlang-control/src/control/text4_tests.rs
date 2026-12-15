//! Written `text` from patch files and its run-time readers on the pd-mode queue (text.rs, "Written texts"): a
//! message box's symbol atom `;` / `,` (`\\\;` / `\\\,` in the file) is one atom of its message in the pd modes, so
//! `text define`'s `set` / `addline` from a box writes lines; `text search` over the cells; `text get` with its field
//! number and count from its inlets. The renders against libpd are the p200 rows of the
//! compliance test suite (tests/cases/vanobj.mk).
use super::super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The plan's prints as `label: atoms` on its reference machine (48 kHz, `samples`), without times.
fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// A metro (10 ms) counting 0, 1, .. (object 2, `[f]`) from a loadbang, then `rest` (objects from 4, wires
/// included) and an idle `[r pin]`.
fn ticks(rest: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n{}#X obj 0 0 r pin;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n",
        rest
    )
}

/// The prints of the first `k` ticks.
fn run_ticks(body: &str, mode: CompatMode, k: u64) -> Vec<String> {
    prints(&queue(&pt(body, mode)), 480 * (k - 1) + 240)
}

fn v(x: &[&str]) -> Vec<String> {
    x.iter().map(|s| s.to_string()).collect()
}

fn tokens(x: &[&str]) -> Vec<String> {
    v(x)
}

/// The box `#X msg 0 0 <body>;` of a one-box patch.
fn msg_node(body: &str) -> Node {
    let p = pt(&format!("#X msg 0 0 {};\n", body), CompatMode::Libpd);
    p.nodes[0].clone()
}

#[test]
fn a_symbol_separator_token_is_one_atom_in_the_pd_modes_only() {
    let n = msg_node("set 9 9 9 \\\\\\; 1 2 3 \\\\\\;");
    for mode in PD_MODES {
        let sp = crate::control::msg::split_msg_in(mode, &n).expect("splits");
        assert_eq!(
            sp.local,
            vec![tokens(&[
                "set", "9", "9", "9", "\\\\\\;", "1", "2", "3", "\\\\\\;"
            ])]
        );
        assert!(sp.remote.is_empty());
    }
    // hvcc mode splits the raw text as hvcc does: a `\\` then a `;` remote send to `1`.
    let h = crate::control::msg::split_msg_in(CompatMode::Hvcc, &n).expect("splits");
    assert_eq!(h, split_msg(&n).expect("splits"));
    assert_eq!(h.local, vec![tokens(&["set", "9", "9", "9", "\\\\"])]);
    assert_eq!(
        h.remote,
        vec![("1".to_string(), tokens(&["2", "3", "\\\\"]))]
    );
}

#[test]
fn separators_around_symbol_atoms_keep_their_meaning() {
    // `\,` between two messages, `\;` before a remote part, the symbols `;` / `,` inside each.
    let n = msg_node("a \\\\\\, \\, b \\\\\\; \\; r c \\\\\\,");
    let sp = crate::control::msg::split_msg_in(CompatMode::Libpd, &n).expect("splits");
    assert_eq!(
        sp.local,
        vec![tokens(&["a", "\\\\\\,"]), tokens(&["b", "\\\\\\;"])]
    );
    assert_eq!(
        sp.remote,
        vec![("r".to_string(), tokens(&["c", "\\\\\\,"]))]
    );
    // A receiver name that is the symbol `;` has no Pd meaning here: refused.
    let r = msg_node("1 \\; \\\\\\; 2");
    let e = crate::control::msg::split_msg_in(CompatMode::Libpd, &r).expect_err("refused");
    assert!(e.text().contains("receiver name is the symbol"), "{}", e);
}

#[test]
fn only_the_whole_escaped_forms_are_symbol_separators() {
    use crate::control::msg::pd_sep_symbol;
    assert_eq!(pd_sep_symbol("\\\\\\;"), Some(";"));
    assert_eq!(pd_sep_symbol("\\\\\\,"), Some(","));
    for t in ["\\;", "\\,", ";", "a\\\\\\;", "\\\\", "\\\\\\$1", "x"] {
        assert_eq!(pd_sep_symbol(t), None, "{}", t);
    }
}

/// Each tick `[t b b]` writes with box `write` into `text define $0-t`, then the counter's line is read: `[print
/// g]` its atoms, `[print t]` its terminator.
fn write_then_get(write: &str) -> String {
    ticks(&format!(
        "#X obj 0 0 t b b;\n#X msg 0 0 {};\n#X obj 0 0 text define \\$0-t;\n#X obj 0 0 text get \\$0-t;\n\
         #X obj 0 0 print g;\n#X obj 0 0 print t;\n#X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 2 0 7 0;\n#X connect 7 0 8 0;\n#X connect 7 1 9 0;\n",
        write
    ))
}

#[test]
fn set_and_addline_from_a_message_box_write_lines() {
    for mode in PD_MODES {
        assert_eq!(
            run_ticks(&write_then_get("set x 1 \\\\\\, 2 \\\\\\;"), mode, 3),
            v(&["t: 1", "g: list x 1", "t: 0", "g: 2", "t: 2", "g: bang"])
        );
        // `addline` appends one line a tick: line k is the k-th tick's.
        assert_eq!(
            run_ticks(&write_then_get("addline 5 \\\\\\;"), mode, 3),
            v(&["t: 0", "g: 5", "t: 0", "g: 5", "t: 0", "g: 5"])
        );
    }
}

#[test]
fn a_printed_symbol_separator_is_escaped_as_pd_prints_it() {
    let body = ticks(
        "#X msg 0 0 a \\\\\\; b \\\\\\, c;\n#X obj 0 0 print p;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    for mode in PD_MODES {
        assert_eq!(run_ticks(&body, mode, 1), v(&["p: a \\; b \\, c"]));
    }
}

/// Each tick `[t b b]` sets three lines, then `reader` (object 7) gets the counter and prints (`[print s]`).
fn set_then_search(reader: &str) -> String {
    ticks(&format!(
        "#X obj 0 0 t b b;\n#X msg 0 0 set 1 a \\\\\\; 3 b \\\\\\; 3 c \\\\\\;;\n#X obj 0 0 text define \\$0-t;\n\
         #X obj 0 0 {};\n#X obj 0 0 print s;\n#X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 2 0 7 0;\n#X connect 7 0 8 0;\n",
        reader
    ))
}

#[test]
fn text_search_over_a_written_text() {
    for mode in PD_MODES {
        // `=` on field 0: the first of equal lines wins.
        assert_eq!(
            run_ticks(&set_then_search("text search \\$0-t"), mode, 4),
            v(&["s: -1", "s: 0", "s: -1", "s: 1"])
        );
        // `>`: the line with the least field above the input.
        assert_eq!(
            run_ticks(&set_then_search("text search \\$0-t > 0"), mode, 4),
            v(&["s: 0", "s: 1", "s: 1", "s: -1"])
        );
    }
}

#[test]
fn text_search_of_a_symbol_key_over_a_written_text() {
    let body = ticks(
        "#X obj 0 0 t b b;\n#X msg 0 0 set 1 a \\\\\\; 3 b \\\\\\; 3 c \\\\\\;;\n#X obj 0 0 text define \\$0-t;\n\
         #X msg 0 0 symbol c;\n#X obj 0 0 text search \\$0-t 1;\n#X obj 0 0 print s;\n#X connect 2 0 4 0;\n\
         #X connect 4 1 5 0;\n#X connect 5 0 6 0;\n#X connect 4 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n",
    );
    for mode in PD_MODES {
        assert_eq!(run_ticks(&body, mode, 1), v(&["s: 2"]));
    }
}

#[test]
fn text_get_with_its_field_number_from_an_inlet() {
    // The counter sets the field number (inlet 1) before `[0(` reads line 0 `1 a 2`; field 3 is past its end
    // (Pd posts; nothing is sent).
    let body = ticks(
        "#X obj 0 0 t b b;\n#X msg 0 0 set 1 a 2 \\\\\\; 7 8 \\\\\\,;\n#X obj 0 0 text define \\$0-t;\n\
         #X obj 0 0 text get \\$0-t 0 1;\n#X obj 0 0 print g;\n#X msg 0 0 0;\n#X connect 2 0 7 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 0;\n#X connect 4 0 9 0;\n#X connect 9 0 7 0;\n\
         #X connect 7 0 8 0;\n",
    );
    for mode in PD_MODES {
        assert_eq!(
            run_ticks(&body, mode, 4),
            v(&["g: 1", "g: symbol a", "g: 2"])
        );
    }
}

#[test]
fn text_get_with_its_count_from_an_inlet_and_a_whole_line_field() {
    // Field 0, the count from the counter mod 3 (0 an empty list); then field -1 from the right: the whole line.
    let body = ticks(
        "#X obj 0 0 t b b;\n#X msg 0 0 set 1 a 2 \\\\\\; 7 8 \\\\\\,;\n#X obj 0 0 text define \\$0-t;\n\
         #X obj 0 0 text get \\$0-t 0 0;\n#X obj 0 0 print g;\n#X msg 0 0 0;\n#X obj 0 0 mod 3;\n#X msg 0 0 -1;\n\
         #X obj 0 0 sel 2;\n#X obj 0 0 print t;\n\
         #X connect 2 0 10 0;\n#X connect 10 0 7 2;\n#X connect 10 0 12 0;\n#X connect 12 0 11 0;\n\
         #X connect 11 0 7 1;\n#X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 0;\n#X connect 4 0 9 0;\n\
         #X connect 9 0 7 0;\n#X connect 7 0 8 0;\n#X connect 7 1 13 0;\n",
    );
    for mode in PD_MODES {
        assert_eq!(
            run_ticks(&body, mode, 4),
            v(&["g: bang", "g: 1", "t: 0", "g: 1 a 2", "t: 0", "g: 1 a 2"])
        );
    }
}
