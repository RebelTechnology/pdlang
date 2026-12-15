//! libpd / pdlang mode's refusal and warning texts (`pdtree::pd_mode_text` at `build_graph_module` and
//! `front_end_passes`, the class check's, and the warnings and loader texts that know their mode): each names what
//! vanilla Pd does with the box or the pdlang rule that refuses it, never hvcc, its sources, Python or an hvcc error
//! code, while hvcc mode keeps its own text. One probe per text, compiled in every mode.
use super::*;
use pdlang_control::control::warn;
use pdlang_front::pdparse::CompatMode;
use pdlang_front::pdtree::{load_patch_file_mode, LoadError, PD_DEFERRED, PD_EXCLUDED};

const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The refusal of `text` (a whole patch) in `mode`, on the ctx ABI the driver's `-c` builds.
fn refusal(text: &str, mode: CompatMode) -> String {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    let ctx = Context::create();
    let r = build_ctx_module_from_graph_seeded(&ctx, "m", &p, None).map(|_| ());
    match r {
        Ok(()) => panic!("{:?}: built\n{}", mode, text),
        Err(e) => e.into_text(),
    }
}

/// The warnings `text` compiles with in `mode`, one line each.
fn warnings(text: &str, mode: CompatMode) -> Vec<String> {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    let ctx = Context::create();
    let (_, w) =
        warn::collect(|| build_ctx_module_from_graph_seeded(&ctx, "m", &p, None).map(|_| ()));
    w.iter().map(|w| w.line()).collect()
}

/// No pd-mode text cites hvcc, its Python, its error codes or its sources.
fn assert_no_hvcc(e: &str) {
    for w in ["hvcc", "Python", "ERROR_", "libs/", "PdParser", "HvControl"] {
        assert!(!e.contains(w), "`{}` in: {}", w, e);
    }
}

/// `text` is refused in both pd modes with `pd` (and no hvcc reference) and in hvcc mode with `hv` (when given).
fn check(text: &str, pd: &str, hv: Option<&str>) {
    for m in PD {
        let e = refusal(text, m);
        assert!(e.contains(pd), "{:?}: want `{}` in: {}", m, pd, e);
        assert_no_hvcc(&e);
    }
    if let Some(hv) = hv {
        let e = refusal(text, CompatMode::Hvcc);
        assert!(e.contains(hv), "hvcc: want `{}` in: {}", hv, e);
    }
}

const HEAD: &str = "#N canvas 0 0 600 400 10;\n";

#[test]
fn a_flush_that_feeds_its_own_pipe_says_what_pds_flush_does() {
    let t = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X obj 10 40 metro 100;\n#X msg 10 70 flush;\n#X obj 10 100 pipe 10;\n\
         #X obj 10 130 + 1;\n#X obj 10 160 print out;\n#X msg 100 70 5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 0;\n#X connect 4 0 5 0;\n#X connect 0 0 6 0;\n\
         #X connect 6 0 3 0;\n"
    );
    check(
        &t,
        "Pd's flush outputs pending messages until none is left (src/x_time.c `pipe_flush`)",
        Some("(hvcc then drops the messages it scheduled during the flush)"),
    );
}

#[test]
fn numeric_send_and_receive_names_say_pd_does_not_create_them() {
    let ctl = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X msg 10 40 3;\n#X obj 10 70 s 5;\n#X obj 100 10 r 5;\n\
         #X obj 100 40 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n"
    );
    check(
        &ctl,
        "vanilla Pd does not create a `send` / `receive` whose name is a nonzero number",
        Some("(hvcc renames it)"),
    );
    let sig = format!(
        "{HEAD}#X obj 10 10 osc~ 440;\n#X obj 10 40 s~ 5;\n#X obj 10 70 r~ 5;\n#X obj 10 100 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n"
    );
    check(
        &sig,
        "vanilla Pd does not create a signal send / receive whose name is a nonzero number",
        Some("(hvcc's handling of numeric names is unverified)"),
    );
    let table = format!(
        "{HEAD}#X obj 400 300 osc~ 440;\n#X obj 400 340 dac~;\n#X obj 300 10 table 5 4;\n#X obj 10 10 loadbang;\n\
         #X msg 10 40 1;\n#X obj 10 70 tabread 5;\n#X obj 10 100 print r;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
    );
    check(
        &table,
        "vanilla Pd does not create a `table` whose name is a nonzero number",
        Some("(hvcc's reading not verified)"),
    );
}

/// An extern declaration (`[r <decl>] -> [print]`).
fn decl(d: &str) -> String {
    format!("{HEAD}#X obj 10 10 r {d};\n#X obj 10 40 print out;\n#X connect 0 0 1 0;\n")
}

#[test]
fn host_parameter_declarations_name_pdlangs_rule_and_pds_plain_receive() {
    const PLAIN: &str =
        "in Pd the box is a plain `receive` / `send` that ignores its further arguments";
    for (d, pd, hv) in [
        (
            "5 @hv_param",
            "a numeric name (vanilla Pd does not create",
            "a numeric extern name (hvcc prefixes `_`)",
        ),
        (
            "foo @hv_param 0 1 0.5 7",
            "pdlang's host parameter type is a symbol",
            "(hvcc keeps the token's text)",
        ),
        (
            "foo @hv_param 0 inf 0.5",
            "pdlang's host parameter table holds finite numbers only",
            "is not a C float literal",
        ),
        (
            "foo @raw 5",
            "pdlang's `@raw` / `@owl` value is the parameter's name",
            "(hvcc keeps the token's text)",
        ),
        (
            "foo @raw a @raw_param b",
            "pdlang does not choose between two values",
            "Python's set iteration order",
        ),
        (
            "X @owl A 0 1 0.5 @owl_min 0.2",
            "pdlang does not choose between two values",
            "Python's set iteration order",
        ),
        (
            "X @hv_param lo 1 0.5",
            "pdlang reads a host parameter's min / max / default as numbers only",
            "must be numbers",
        ),
    ] {
        check(&decl(d), pd, Some(hv));
        if !d.starts_with('5') {
            check(&decl(d), PLAIN, None);
        }
    }
    let two = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X msg 10 40 0.3;\n#X obj 10 70 s foo @hv_param 0 1 0.5;\n\
         #X obj 100 70 s foo @hv_param 0 2 0.5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n"
    );
    check(
        &two,
        "pdlang's host parameter table holds one entry per send name; in Pd both boxes are plain `send`s",
        Some("(hvcc's metadata keeps one of them; pdlang does not model which)"),
    );
}

#[test]
fn host_sends_pdlang_cannot_pass_name_pdlangs_host_output() {
    let param = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X msg 10 40 foo;\n#X obj 10 70 s P @hv_param;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n"
    );
    check(
        &param,
        "(pdlang's host output, `pdlang_host_send`, passes floats only; in Pd the box is a plain `send`",
        Some("hvcc's send hook gets any message"),
    );
    let midi = format!(
        "{HEAD}#X obj 20 20 s __hv_noteout @hv_param;\n#X obj 150 20 loadbang;\n#X msg 280 20 60;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 0 0;\n"
    );
    check(
        &midi,
        "(pdlang's host output, `pdlang_host_send`, passes the host the MIDI message's floats only",
        Some("hvcc's send hook reads the floats at fixed places"),
    );
}

#[test]
fn a_symbol_creation_argument_says_pd_does_not_create_the_box() {
    let t = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X msg 10 40 1;\n#X obj 10 70 int foo;\n#X obj 10 100 print;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    );
    check(
        &t,
        "`int` creation arg 1 is not a number: vanilla Pd does not create the box",
        Some("(hvcc's `@hv_arg` is a float)"),
    );
}

#[test]
fn a_list_function_pd_lacks_is_pds_own_unknown_function() {
    for (f, hv) in [
        ("APPEND", "hvcc upper-cases the list type"),
        ("foo", "hvcc's `__list` has no type `foo`"),
    ] {
        let t = format!(
            "{HEAD}#X obj 10 10 loadbang;\n#X obj 10 40 list {f};\n#X obj 10 70 print;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n"
        );
        check(
            &t,
            &format!("it posts \"list {f}: unknown function\" and creates no box"),
            Some(hv),
        );
    }
}

/// A box of class `c` fed by a loadbang into a print (the vanilla inventory's box probe shape).
fn class_box(c: &str) -> String {
    format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X obj 10 40 {c};\n#X obj 10 70 print;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n"
    )
}

/// The class check's refusal of `text` in `mode` (the refusal a patch reaches once every other check passed).
fn class_refusal(text: &str, mode: CompatMode) -> String {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    pdlang_control::control::check_lowered_classes_env(&p, true, true)
        .unwrap_err()
        .into_text()
}

#[test]
fn a_class_pdlang_does_not_lower_names_its_vanilla_scope() {
    for (c, pd) in [
        (
            "netsend",
            "class `netsend` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it \
             is outside pdlang's scope (docs/VANILLA-SCOPE.md, \"Excluded\")",
        ),
        (
            "sigmund~",
            "class `sigmund~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd",
        ),
        ("sysexin", "class `sysexin` is not lowered by pdlang yet (a vanilla Pd class)"),
    ] {
        for m in PD {
            let e = class_refusal(&class_box(c), m);
            assert!(e.contains(pd), "{:?}: want `{}` in: {}", m, pd, e);
            assert_no_hvcc(&e);
        }
        let e = class_refusal(&class_box(c), CompatMode::Hvcc);
        assert!(e.contains("hvcc rejects it too (ERROR_UNKNOWN_OBJECT"), "{}", e);
    }
    // An unconnected-only class, a `$` in a class name.
    for (t, pd, hv) in [
        (
            format!("{HEAD}#X obj 10 10 loadbang;\n#X obj 10 40 block~ 64;\n#X connect 0 0 1 0;\n"),
            "class `block~` is not lowered by pdlang except as an unconnected box",
            " (output-neutral in hvcc)",
        ),
        (
            class_box("x$1"),
            "pdlang does not resolve a `$` in a class name (Pd expands it when it creates the box)",
            "resolved by hvcc",
        ),
    ] {
        for m in PD {
            let e = class_refusal(&t, m);
            assert!(e.contains(pd), "{:?}: want `{}` in: {}", m, pd, e);
            assert_no_hvcc(&e);
        }
        assert!(class_refusal(&t, CompatMode::Hvcc).contains(hv));
    }
    // A class of hvcc's ELSE library, not Pd's: Pd's own "couldn't create".
    let t = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X msg 10 40 3;\n#X obj 10 70 popmenu 128 16 12 #ffffff #000000 0 empty empty;\n\
         #X obj 10 100 print P;\n#X obj 200 40 osc~ 440;\n#X obj 200 100 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n"
    );
    for m in PD {
        let mut p = pdparse::parse_patch(&t).expect("parses");
        p.compat = m;
        let e = crate::lower::queue_diag(&p).unwrap_err();
        assert!(
            e.text().contains(
                "class `popmenu` is not lowered by pdlang: it is not a vanilla Pd class (vanilla Pd without the \
                 library that defines it posts \"popmenu ... couldn't create\""
            ),
            "{:?}: {}",
            m,
            e
        );
        assert_no_hvcc(e.text());
    }
}

#[test]
fn top_level_signal_lets_and_a_message_into_adc_say_what_pd_does() {
    let lets = format!(
        "{HEAD}#X obj 10 10 inlet~;\n#X obj 10 40 osc~ 440;\n#X obj 10 70 dac~;\n#X connect 1 0 2 0;\n"
    );
    check(
        &lets,
        "an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds",
        Some("(ERROR_NO_TOPLEVEL_SIGNAL_LETS)"),
    );
    let adc = format!(
        "{HEAD}#X obj 10 10 osc~ 440;\n#X obj 10 70 adc~;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n"
    );
    check(
        &adc,
        "Pd's `adc~` takes `set` to choose its input channels",
        Some("hvcc's adc has no inlet"),
    );
}

#[test]
fn a_float_into_env_is_its_scalar_in_the_pd_modes() {
    let t = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X msg 10 40 1;\n#X obj 10 70 env~;\n#X obj 10 100 print out;\n\
         #X obj 100 10 osc~ 440;\n#X obj 100 40 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n"
    );
    let has = |m: CompatMode, s: &str| warnings(&t, m).iter().any(|w| w.contains(s));
    // The pd modes keep the float as the inlet's scalar (a message-driven `sig~`): nothing is ignored or warned.
    for m in PD {
        assert!(!has(m, "env~"), "{:?}: {:?}", m, warnings(&t, m));
        assert!(!has(m, "hvcc"), "{:?}: {:?}", m, warnings(&t, m));
    }
    assert!(
        has(CompatMode::Hvcc, "(hvcc: the inlet is a plain [inlet~]"),
        "{:?}",
        warnings(&t, CompatMode::Hvcc)
    );
}

#[test]
fn loader_texts_say_what_pd_does() {
    // A restore's `$3` with no argument.
    let t = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#N canvas 0 22 450 300 @hv_obj 0;\n\
             #X obj 64 53 inlet;\n#X obj 64 75 outlet;\n#X connect 0 0 1 0;\n#X restore 10 40 pd @hv_obj log2 \\$3;\n\
             #X obj 10 70 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let refused = |m| match load_patch_file_mode("p230.pd", t, m) {
        Err(LoadError::Refused(v)) => v
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => panic!("{:?}: loads", m),
    };
    for m in PD {
        let e = refused(m);
        assert!(
            e.contains("(Pd posts \"$3: argument number out of range\" and uses 0)"),
            "{:?}: {}",
            m,
            e
        );
        assert_no_hvcc(&e);
    }
    assert!(refused(CompatMode::Hvcc).contains("hvcc then passes `None`"));
    // An abstraction that holds itself.
    let dir = std::env::temp_dir().join(format!("pdlang_pdtexts_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(
        dir.join("ptxrec.pd"),
        "#N canvas 0 0 300 300 10;\n#X obj 10 10 ptxrec;\n",
    )
    .expect("writes");
    let root = dir.join("ptxroot.pd");
    let text = "#N canvas 0 0 300 300 10;\n#X obj 10 10 ptxrec;\n";
    std::fs::write(&root, text).expect("writes");
    let rec = |m| match load_patch_file_mode(&root.display().to_string(), text, m) {
        Err(LoadError::Refused(v)) => v
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => panic!("{:?}: loads", m),
    };
    for m in PD {
        let e = rec(m);
        assert!(
            e.contains("\"maximum object loading depth 1000 reached\""),
            "{:?}: {}",
            m,
            e
        );
        assert_no_hvcc(&e);
    }
    assert!(rec(CompatMode::Hvcc).contains("Python's recursion limit"));
    std::fs::remove_dir_all(&dir).ok();
}

/// The class lists [`pd_mode_text`](pdlang_front::pdtree::pd_mode_text) names a scope by are docs/VANILLA-SCOPE.md's
/// "Excluded" and "Deferred" tables (each row's first word).
#[test]
fn the_scope_lists_are_vanilla_scopes() {
    let doc = include_str!("../../../../../docs/VANILLA-SCOPE.md");
    let table = |head: &str| -> std::collections::BTreeSet<String> {
        let at = doc.find(head).expect("heading");
        doc[at..]
            .lines()
            .skip_while(|l| !l.starts_with('|'))
            .take_while(|l| l.starts_with('|'))
            .skip(2)
            .flat_map(|l| {
                let rows = l.split('|').nth(3).unwrap_or_default().to_string();
                rows.split('`')
                    .skip(1)
                    .step_by(2)
                    .map(|r| r.split(' ').next().unwrap_or_default().to_string())
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let excluded: std::collections::BTreeSet<String> = PD_EXCLUDED
        .iter()
        .flat_map(|(_, cs)| cs.iter().map(|c| c.to_string()))
        .collect();
    assert_eq!(excluded, table("## Excluded ("));
    let deferred: std::collections::BTreeSet<String> =
        PD_DEFERRED.iter().map(|c| c.to_string()).collect();
    assert_eq!(deferred, table("## Deferred ("));
}

/// A `savestate` whose bang outlet is wired builds in the pd modes with a `never-fires` warning that says when Pd
/// fires that outlet; hvcc mode keeps refusing the class as hvcc does.
#[test]
fn a_savestate_bang_outlet_says_pd_fires_it_only_while_saving() {
    let t = format!(
        "{HEAD}#X obj 10 10 loadbang;\n#X obj 10 40 savestate;\n#X obj 10 70 print S;\n#X obj 100 70 print B;\n\
         #X obj 200 10 osc~ 220;\n#X obj 200 40 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 3 0;\n#X connect 4 0 5 0;\n"
    );
    for m in PD {
        let w = warnings(&t, m).join("\n");
        assert!(
            w.contains(
                "`savestate` (node 1): the right outlet bangs only while the parent patch is saved"
            ),
            "{m:?}: {w}"
        );
        assert_no_hvcc(&w);
    }
    let e = refusal(&t, CompatMode::Hvcc);
    assert!(
        e.contains("`savestate` (node 1): is not a supported control target"),
        "{e}"
    );
}
