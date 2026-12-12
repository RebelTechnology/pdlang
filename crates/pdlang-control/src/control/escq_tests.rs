//! Escaped texts read as Pd's `binbuf_text` + `binbuf_restore` read them, in the pd modes: a `[symbol]` box's
//! argument holding an escaped `,` (`x\\\,y` in the file is the symbol `x,y`), and the timed route's `print`, which
//! writes each symbol after the selector with `atom_string` as Pd's print does (a message box's `\\\$0-c` is the
//! symbol `$0-c`, printed `\$0-c`). The renders against libpd are the `pesq_*` rows (tests/cases/escq.mk).
use super::super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let text = format!(
        "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n{}\
         #X obj 0 0 print a;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        body
    );
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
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

/// The run-time queue's prints (48 kHz, 0.5 s).
fn queued(p: &Patch) -> Vec<String> {
    let c = plan(p);
    let q = c.queue.as_ref().expect("a run-time queue plan");
    q.run(48000.0, 24000)
        .iter()
        .map(|(_, l, a)| text(l, a))
        .collect()
}

#[test]
fn a_symbol_box_argument_is_read_without_its_escapes() {
    for m in PD_MODES {
        let p = pt("#X obj 0 0 del 2;\n#X obj 0 0 symbol x\\\\\\,y;\n", m);
        assert_eq!(timed(&p), vec!["a: symbol x\\,y"], "{:?}", m);
        let p = pt("#X obj 0 0 metro 400;\n#X obj 0 0 symbol x\\\\\\,y;\n", m);
        assert_eq!(queued(&p), vec!["a: symbol x\\,y"; 2], "{:?}", m);
        // An escaped space beside the escaped `,`.
        let p = pt("#X obj 0 0 del 2;\n#X obj 0 0 symbol x\\ y\\\\\\,z;\n", m);
        assert_eq!(timed(&p), vec!["a: symbol x\\ y\\,z"], "{:?}", m);
    }
}

#[test]
fn the_timed_print_quotes_a_symbol_as_atom_string_writes_it() {
    for m in PD_MODES {
        let p = pt("#X obj 0 0 del 2;\n#X msg 0 0 symbol \\\\\\$0-c;\n", m);
        assert_eq!(timed(&p), vec!["a: symbol \\$0-c"], "{:?}", m);
        let p = pt("#X obj 0 0 metro 400;\n#X msg 0 0 symbol \\\\\\$0-c;\n", m);
        assert_eq!(queued(&p), vec!["a: symbol \\$0-c"; 2], "{:?}", m);
    }
}
