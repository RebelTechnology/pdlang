//! The libpd / pdlang-mode reasons of refusals whose hvcc-mode texts name hvcc's own reading: each pd-mode text
//! states what vanilla Pd does with the form (`src/<file>.c` at pure-data f009fd8d) and names no hvcc, libs/,
//! Python or hv2ir; hvcc mode keeps its text.

use super::super::*;
use crate::pdparse::CompatMode;

const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `body` (records after the canvas line) as a patch of `mode`, read as the driver reads a file.
fn pt(body: &str, mode: CompatMode) -> Patch {
    let text = format!("#N canvas 0 0 400 300 10;\n{}", body);
    let (mut p, _) = crate::pdtree::load_patch_file_mode("t.pd", &text, mode).expect("loads");
    p.compat = mode;
    insert_binop_vars(&desugar_gui(&p))
}

/// The control plan's refusal of `body` in `mode`.
fn plan_err(body: &str, mode: CompatMode) -> String {
    match ControlPlan::build(&pt(body, mode)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("{:?}: builds:\n{}", mode, body),
    }
}

/// A pd-mode text names none of hvcc's readings.
fn no_hvcc(e: &str) {
    for w in ["hvcc", "libs/", "Python", "hv2ir"] {
        assert!(!e.contains(w), "`{}` in {}", w, e);
    }
}

/// Each pd mode gives `pd` (and no hvcc word), hvcc mode `hv`, both from `err`.
fn check(err: impl Fn(CompatMode) -> String, pd: &str, hv: &str) {
    for m in PD {
        let e = err(m);
        assert!(e.contains(pd), "{:?}: {}", m, e);
        no_hvcc(&e);
    }
    let e = err(CompatMode::Hvcc);
    assert!(e.contains(hv) && !e.contains(pd), "hvcc: {}", e);
}

/// `[r foo @hv_param 0 inf 0.5]`: Pd's `receive` reads only its name (a plain receive, `src/x_connective.c`). hvcc
/// mode's loader reads `inf` as Python does, a number, and refuses it as not finite.
#[test]
fn host_param_word_states_pds_receive() {
    let body =
        "#X obj 10 10 r foo @hv_param 0 inf 0.5;\n#X obj 10 40 print out;\n#X connect 0 0 1 0;\n";
    let host = |m| {
        host_params(&pt(body, m))
            .err()
            .unwrap_or_else(|| panic!("{:?}: no refusal", m))
            .into_text()
    };
    let hv = "a non-finite min / max / default `inf` (hvcc's generated C writes it as `inff`";
    check(host, PARAM_PY_FLOAT_PD_WHY, hv);
    check(|m| plan_err(body, m), PARAM_PY_FLOAT_PD_WHY, hv);
    // The declaration read by node alone takes the words its caller asks for.
    let n = &pt(body, CompatMode::Libpd).nodes[0];
    let hv = extern_decl(n).unwrap_err().into_text();
    assert!(
        hv.ends_with("`inf` (Python's float() may read it as a number)"),
        "{}",
        hv
    );
    assert!(extern_decl_in(n, true)
        .unwrap_err()
        .into_text()
        .ends_with(PARAM_PY_FLOAT_PD_WHY));
    for m in PD {
        assert!(host(m)
            .contains("this host parameter declaration is not lowered: `inf` is not a number"));
    }
}

/// `[pipe 0 0 100]` on the run-time queue: Pd's `pipe` of two float slots (`src/x_time.c` `pipe_new`).
#[test]
fn queue_pipe_of_slots_states_pds_pipe() {
    let body = "#X obj 10 10 loadbang;\n#X obj 10 25 metro 10;\n#X msg 10 40 2;\n#X obj 10 70 pipe 0 0 100;\n\
                #X obj 10 100 sig~;\n#X obj 100 100 print o;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
                #X connect 4 0 6 0;\n";
    check(
        |m| plan_err(body, m),
        QUEUE_PIPE_ARGS_PD_REFUSAL,
        "`pipe` takes at most 1 creation arg(s) in hvcc's libs/pd/pipe.pd",
    );
    for m in PD {
        let e = ControlPlan::build(&pt(body, m)).unwrap_err();
        assert!(is_new_queue_refusal(&e), "{:?}: {}", m, e);
    }
}

/// `[pipe 0 5]` on the timed schedule: Pd's one-slot pipe of delay 5.
#[test]
fn timed_pipe_of_slots_states_pds_pipe() {
    let body =
        "#X obj 10 10 loadbang;\n#X msg 10 40 7;\n#X obj 10 70 pipe 0 5;\n#X obj 10 100 print;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    check(|m| plan_err(body, m), TIMED_PIPE_ARGS_PD, TIMED_PIPE_ARGS);
}

/// `[symbol foo]` -> `[append $1(` -> `[list store]`: Pd's `symbol` outputs the word (`src/x_connective.c`).
#[test]
fn symbol_word_into_list_store_states_pds_symbol() {
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X obj 10 70 symbol foo;\n#X msg 10 100 append \\$1;\n\
                #X obj 10 130 list store;\n#X obj 10 160 print L;\n#X msg 100 70 bang;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 6 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                #X connect 6 0 4 0;\n#X connect 4 0 5 0;\n";
    check(
        |m| plan_err(body, m),
        SYMBOL_HASH_ARG_REFUSAL_PD,
        SYMBOL_HASH_ARG_REFUSAL,
    );
}

/// A root and a sub-patch `snapshot~`: Pd answers each bang at once (`src/d_ctl.c` `snapshot_tilde_bang`).
#[test]
fn nested_snapshots_state_pds_order() {
    let body = "#X obj 20 20 loadbang;\n#X obj 120 20 phasor~ 375;\n#X obj 20 100 snapshot~;\n#X obj 20 140 print A;\n\
                #N canvas 0 0 300 300 sub 0;\n#X obj 20 20 inlet;\n#X obj 120 20 sig~ 1;\n#X obj 20 60 snapshot~;\n\
                #X obj 20 100 print B;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X restore 200 100 pd sub;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 0 0 4 0;\n";
    check(
        |m| plan_err(body, m),
        SIGCTL_MANY_REFUSAL_PD,
        SIGCTL_MANY_REFUSAL,
    );
}

/// A message into a sub-patch `inlet~` with no signal in: Pd passes it out of the right outlet (`src/g_io.c`).
#[test]
fn inlet_tilde_message_states_pds_forward() {
    let body = "#X obj 20 20 loadbang;\n#X msg 20 50 hi;\n#N canvas 0 50 300 300 sub 0;\n#X obj 20 20 inlet~;\n\
                #X obj 20 100 print A;\n#X obj 120 100 print B;\n#X connect 0 1 2 0;\n#X connect 0 0 1 0;\n\
                #X restore 20 100 pd sub;\n#X obj 200 50 snapshot~;\n#X obj 200 80 print Z;\n#X connect 0 0 1 0;\n\
                #X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    check(
        |m| plan_err(body, m),
        SIGCTL_LET_ORDER_REFUSAL_PD,
        SIGCTL_LET_ORDER_REFUSAL,
    );
}

/// `pow~`'s right inlet fed by an `osc~` and a float: Pd ignores the float while the signal is connected.
#[test]
fn mixed_binop_inlet_states_pds_scalar() {
    let body = "#X obj 20 20 osc~ 110;\n#X obj 120 20 osc~ 55;\n#X obj 20 100 pow~;\n#X obj 20 140 dac~;\n\
                #X obj 220 20 loadbang;\n#X msg 220 60 2;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
                #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 1;\n";
    check(
        |m| plan_err(body, m),
        MIXED_INLET_REFUSAL_PD,
        MIXED_INLET_REFUSAL,
    );
}

/// `#A 0 1 inf 2`, `[table tf 2.5]` and `[table tf x]`: Pd stores 0 for the word, truncates the size and does not
/// create a `table` whose size is a symbol (`src/g_array.c`, `src/x_array.c`).
#[test]
fn table_values_and_sizes_state_pds_reading() {
    let arr = "#X obj 400 300 osc~ 440;\n#X obj 400 340 dac~;\n#N canvas 0 22 450 278 (subpatch) 0;\n\
               #X array ai 3 float 3;\n#A 0 1 inf 2;\n#X coords 0 1 3 -1 200 140 1;\n#X restore 300 10 graph;\n\
               #X obj 10 10 loadbang;\n#X msg 10 40 1;\n#X obj 10 70 tabread ai;\n#X obj 10 100 print r;\n\
               #X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    let defs = |b: &str, m| {
        table_defs(&pt(b, m))
            .err()
            .unwrap_or_else(|| panic!("{:?}: no refusal", m))
            .into_text()
    };
    check(
        |m| defs(arr, m),
        "the `#A` value `inf` is not a finite number: vanilla Pd stores 0 for a word",
        "(hvcc writes `{float(v)}f` into its C, which does not compile)",
    );
    let tab = "#X obj 400 300 osc~ 440;\n#X obj 400 340 dac~;\n#X obj 300 10 table tf 2.5;\n#X obj 10 10 loadbang;\n\
               #X msg 10 40 1;\n#X obj 10 70 tabread tf;\n#X obj 10 100 print r;\n#X connect 0 0 1 0;\n\
               #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in PD {
        let d = table_defs(&pt(tab, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e.into_text()));
        assert_eq!(d[0].len, 2, "{:?}: Pd truncates 2.5", m);
    }
    assert!(defs(tab, CompatMode::Hvcc).contains("(hvcc's `int()` reading not verified)"));
    check(
        |m| defs(&tab.replace("table tf 2.5", "table tf x"), m),
        "a `table` size that is not a number is not supported in libpd / pdlang mode (vanilla Pd does not create \
         the box)",
        "(hvcc's `int()` reading not verified)",
    );
}
