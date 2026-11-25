//! Which `set` message boxes the pd-mode table checks count as able to re-target a table object
//! ([`set_box_may_retarget`] in `writer_of_fill`): a box whose messages reach a table object along its wires, its
//! `s` / `send` and `;` names, or a path not known at compile time, counts; a box whose every path ends at a box that
//! outputs nothing of a `set` (a `floatatom`, a binop, ...) or at a `print` does not. The renders against libpd are
//! the `vanobj-pd` leg's p313g / p313i probes (harness/testdata/delreadtime-cycle286/probes).
use super::tabreceive_cycle239_tests::{array, pp, refusal, MODES};
use super::*;
use crate::lower::*;

const H: &str = "#N canvas 0 0 1 1 10;\n";

/// Whether a `set` message box of `body` counts (the patch parsed in libpd mode and run through `desugar_gui`, as the
/// lowering sees it: a `;` part of a box is then a box of its own into a new `[s NAME]`).
fn counts(body: &str) -> bool {
    let p = pdlang_control::control::desugar_gui(&pp(
        &format!("{H}{body}"),
        pdparse::CompatMode::Libpd,
    ));
    let sets: Vec<_> = p
        .nodes
        .iter()
        .filter(|n| n.name == "msg" && n.body.first().map(|t| t.as_str()) == Some("set"))
        .collect();
    assert!(!sets.is_empty(), "a set box: {body}");
    sets.iter().any(|m| set_box_may_retarget(&p, m))
}

#[test]
fn a_set_box_counts_only_where_its_messages_may_reach_a_table_object() {
    // (body, counts): node 0 is the `set` box.
    let cases: [(&str, bool); 17] = [
        // nothing wired: the box never sends
        ("#X msg 0 0 set t2;\n#X obj 0 0 tabwrite~ w;\n", false),
        // straight into a writer, a reader, an `array` box
        ("#X msg 0 0 set t2;\n#X obj 0 0 tabwrite~ w;\n#X connect 0 0 1 0;\n", true),
        ("#X msg 0 0 set t2;\n#X obj 0 0 tabread4~ w;\n#X connect 0 0 1 0;\n", true),
        ("#X msg 0 0 set t2;\n#X obj 0 0 array get w;\n#X connect 0 0 1 0;\n", true),
        // through a box that passes messages on (a trigger, a route) into a writer
        (
            "#X msg 0 0 set t2;\n#X obj 0 0 t a;\n#X obj 0 0 tabwrite~ w;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            true,
        ),
        // through `s` -> `r` into a writer
        (
            "#X msg 0 0 set t2;\n#X obj 0 0 s x;\n#X obj 0 0 r x;\n#X obj 0 0 tabwrite~ w;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 3 0;\n",
            true,
        ),
        // through `s` -> `r` -> `route set` into a print only
        (
            "#X msg 0 0 set t2;\n#X obj 0 0 s x;\n#X obj 0 0 r x;\n#X obj 0 0 route set;\n#X obj 0 0 print S;\n\
             #X obj 0 0 tabwrite~ w;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            false,
        ),
        // into a floatatom by its receive name (it stores the value, outputs nothing): output~'s set-gain
        (
            "#X msg 0 0 set \\$1;\n#X obj 0 0 s n-set;\n#X floatatom 0 0 5 0 0 0 - n-set n 0;\n#X obj 0 0 r n;\n\
             #X obj 0 0 tabwrite~ w;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n",
            false,
        ),
        // into a binop (Pd: no method for `set`), its output into a writer
        (
            "#X msg 0 0 set 2;\n#X obj 0 0 pow 4;\n#X obj 0 0 tabwrite~ w;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            false,
        ),
        // a send named at run time (no name; its right inlet connected)
        ("#X msg 0 0 set t2;\n#X obj 0 0 s;\n#X connect 0 0 1 0;\n", true),
        (
            "#X msg 0 0 set t2;\n#X obj 0 0 s x;\n#X msg 0 0 symbol y;\n#X connect 0 0 1 0;\n#X connect 2 0 1 1;\n",
            true,
        ),
        // a send to a name another box binds (a table, a `value`)
        (
            "#X msg 0 0 set t2;\n#X obj 0 0 s x;\n#X obj 0 0 table x;\n#X connect 0 0 1 0;\n",
            true,
        ),
        ("#X msg 0 0 set t2;\n#X obj 0 0 s x;\n#X obj 0 0 v x;\n#X connect 0 0 1 0;\n", true),
        // a `;` part of the box: a constant name to a receive into a writer or a print, a run-time name
        (
            "#X msg 0 0 set t2 \\; x set t3;\n#X obj 0 0 r x;\n#X obj 0 0 tabwrite~ w;\n#X obj 0 0 loadbang;\n\
             #X connect 1 0 2 0;\n#X connect 3 0 0 0;\n",
            true,
        ),
        (
            "#X msg 0 0 set t2 \\; x set t3;\n#X obj 0 0 r x;\n#X obj 0 0 print P;\n#X obj 0 0 loadbang;\n\
             #X obj 0 0 tabwrite~ w;\n#X connect 1 0 2 0;\n#X connect 3 0 0 0;\n",
            false,
        ),
        (
            "#X msg 0 0 set t2 \\; \\$1 set t3;\n#X obj 0 0 loadbang;\n#X connect 1 0 0 0;\n",
            true,
        ),
        // a class that sends to names at run time
        (
            "#X msg 0 0 set t2;\n#X obj 0 0 qlist;\n#X connect 0 0 1 0;\n",
            true,
        ),
    ];
    for (body, want) in cases {
        assert_eq!(counts(body), want, "{body}");
    }
}

/// p313i's shape: a `tabreceive~` over a table no box names, beside a message-driven `tabwrite~` of another table;
/// node 6 is a `set 0.5` box, `extra` and `edges` its path. Lowers when the box reaches no table object, else keeps
/// the refusal naming the `set` box.
fn beside(extra: &str, edges: &str) -> String {
    format!(
        "{H}#X obj 0 0 loadbang;\n#X obj 0 0 osc~ 330;\n#X obj 0 0 tabwrite~ ww;\n#X obj 0 0 tabreceive~ tt;\n\
         #X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X msg 0 0 set 0.5;\n{extra}{}{}\
         #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 1 0 4 0;\n#X connect 3 0 4 1;\n#X connect 4 0 5 0;\n\
         #X connect 0 0 6 0;\n{edges}",
        array("tt", 64),
        array("ww", 64)
    )
}

#[test]
fn a_set_box_that_reaches_no_table_object_leaves_the_tabreceive_table_read_only() {
    // [set 0.5( -> [s x]; [r x] -> [route set] -> [print S]
    let quiet = beside(
        "#X obj 0 0 s x;\n#X obj 0 0 r x;\n#X obj 0 0 route set;\n#X obj 0 0 print S;\n",
        "#X connect 6 0 7 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n",
    );
    // the same with the route's output also into a control `tabwrite zz` (node 11) of a third table
    let loud = beside(
        &format!(
            "#X obj 0 0 s x;\n#X obj 0 0 r x;\n#X obj 0 0 route set;\n#X obj 0 0 print S;\n#X obj 0 0 tabwrite zz;\n{}",
            array("zz", 8)
        ),
        "#X connect 6 0 7 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 9 0 11 0;\n",
    );
    for m in MODES {
        let ctx = Context::create();
        let r = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(&quiet, m), None);
        assert!(r.is_ok(), "{:?}: {:?}", m, r.err());
        let e = refusal(&loud, m);
        assert!(
            e.contains(TABRECV_REFUSAL)
                && e.contains("a `set` message box may point `tabwrite~` at it"),
            "{:?}: {}",
            m,
            e
        );
    }
}
