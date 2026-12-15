//! The error codes (docs/DIAGNOSTICS.md): each rule's sample refusal is named by its code, the page lists exactly the
//! codes the driver gives, the codes are unique kebab-case names apart from the warnings', and a refused compile
//! prints its code at the end of the error's text and as its JSON `code`, warnings and command-line errors as before.

use super::codes::{self, classify, DRIVER_CODES, FALLBACK, RULES};
use super::{run_io, tests::CWD};
use std::collections::BTreeSet;
use std::path::PathBuf;

const PAGE: &str = include_str!("../../../../docs/DIAGNOSTICS.md");
const CLI: &str = include_str!("../../../../docs/CLI.md");

/// One refusal text per code, as the compliance suite's refused rows and the PatchLibrary compiles print it (the
/// `` `object N` `` names are the driver's, as printed).
const SAMPLES: &[(&str, &str)] = &[
    ("message-loop", "`metro` (object 1): its output reaches it again through `msg` (object 9) before it has finished, and pdlang cannot bound how often (a synchronous message loop): the run-time control queue's message chain is nested more than 256 boxes deep here"),
    ("message-loop", "`+` (object 3): its output reaches it again through `f` (object 2) before it has finished, a synchronous message loop the run-time control queue cannot build (it re-enters this box before its last step, or re-enters an enclosing loop)"),
    ("message-loop", "a counted loop's body sends into a box whose pending messages (a `pipe`, `delay` or `metro`) or state pdlang cannot bound in a loop: it bounds how many messages each `delay`, `pipe` or `metro` keeps pending only outside a loop"),
    ("message-loop", "`until` (object 1): a bang starts a loop that nothing in the patch stops (no path reaches its right inlet); Pd runs it about 4 billion times, which stops the audio; send it a count, or connect a stop to its right inlet"),
    ("message-loop", "`+` (object 2): control message recursion (a message loop) is not supported"),
    ("undriven-signal-edge", "a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `hip~` (object 1) inlet 0"),
    ("garray-method", "`msg` (object 52): a `sinesum` message sent to table `waveform1` (Pd's garray method changes the table's points at message time) is not lowered in libpd / pdlang mode (a list and `const` are)"),
    ("garray-method", "`msg` (object 2): a `sinesum` message sent to table `tab1` (Pd's garray method changes the table's points at message time) is not lowered in libpd / pdlang mode: its size 6 is no power of two, so Pd rounds it to 4 points and posts \"rounding to 4 points\" to the console"),
    ("garray-method", "`s` (object 8): a `normalize` message sent to table `tl` (Pd's garray method changes the table's points at message time) with a factor other than one constant float (a run-time value, a symbol, a second atom) is not lowered in libpd / pdlang mode"),
    ("hvcc-ir-object", "`pd @hv_obj var`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc's internal IR (a `pd @hv_obj` box is supported only as hvcc's `log2` / `log10`)"),
    ("ext-descriptor", "desc/p287bad~.desc: descriptor of `p287bad~`: key `alloc_in_perform`: `maybe` is neither `yes` nor `no`"),
    ("ext-descriptor", "the --ext-path directory 'no_such_dir' does not exist or is not a directory"),
    ("old-dial", "`hdl` (object 2): is vanilla Pd's old dial (`dial_new`, src/g_radio.c: a radio with `x_compat` set, which sends an (index, 1) list, after an (old index, 0) list when the index changes, where `hradio` / `vradio` send a float); pdlang does not lower it"),
    ("external-method", "message edge from `msg` (object 2) into `bob~` (object 3) inlet 1: the message `clear` is not a float, and a signal inlet of a C external past the first takes only a float or a signal (Pd posts `inlet: expected 'signal'`), which is not lowered in libpd / pdlang mode"),
    ("external-method", "`bob~` (object 3): a float or a list of floats into the main signal inlet of a C external that reaches it beside a signal connection, or from a message box that also calls one of its methods (Pd sets the inlet's scalar), is not lowered in libpd / pdlang mode"),
    ("toplevel-lets", "`inlet~` (object 4): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)"),
    ("toplevel-lets", "`inlet~` (object 0): an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or reads it (the patch's audio goes through `adc~` and `dac~`)"),
    ("host-parameter", "`r` (object 1): conflicting min/max/default values for parameter `X`: hvcc rejects it too"),
    ("hvcc-undefined", "`%` (object 2): `-2147483648 % -1` overflows int in C"),
    ("soundfiler", "`soundfiler` (object 4): a `soundfiler read` at run time is not built (only a read the load cascade sends is loaded through the host, during `pdlang_init`)"),
    ("bad-connection", "dac~ (object 2) has 1 inlet(s) but object 1 connects to inlet 1"),
    ("bad-connection", "`pfxscale` (object 1): a message into inlet 6 of `pfxscale`, past the 6 inlet(s) of the C external"),
    ("bad-argument", "`pfxpak` (object 1): creation arguments (1) are not covered by the descriptor of `pfxpak`: its `variadic` table has rows of 0, 2, 3 argument(s), and an instance no row matches is not lowered in libpd / pdlang mode"),
    ("bad-argument", "`pfxpak` (object 1): creation arguments (3) give `pfxpak 1 2 3` the lets `in c c c out c:list` (a row of its descriptor's `variadic` table): a C external with lets other than its `inlets` / `outlets` lines (`in c c out c:list2`) is not lowered in libpd / pdlang mode"),
    ("list-function", "`list` (object 2): `list 3`: hvcc's `__list` has no type `3` (its types: append prepend split store trim length), so it is not supported"),
    ("no-table-name", "vd~ (object 4) has no table name: `vd~ <name>` is required"),
    ("table-access", "`array` (object 4): a connection from `array define`'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode"),
    ("delay-line", "delread~ (object 2) delay time `foo` is not a number"),
    ("signal-bus", "r~ (object 2) takes exactly one name argument, got 2"),
    ("mixed-inlet", "`*~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: \"A binary operator cannot have both a signal and control connection to the same inlet\")"),
    ("hvcc-port", "`tgl` (object 0): has no inlet 1 in hvcc"),
    ("hvcc-port", "adc~ (object 4) has an incoming connection (from object 0, inlet 0): hvcc's adc has no inlet"),
    ("message-into-signal", "message edge from `msg` (object 6) into the signal-only object `abs~` (object 0) inlet 0: a message edge into a signal-only object is not supported"),
    ("signal-into-control", "a signal -> control edge: `pd~` (object 4) outlet 0 -> `print` (object 5) inlet 0"),
    ("io-channel", "adc~ (object 0) channel 0 is outside 1..64"),
    ("io-channel", "dac~ (object 2) channel 3 is outside 1..2: pdlang renders stereo only"),
    ("io-channel", "dac~ (object 1) channel argument `2.0` is not an integer (hvcc parses it with int())"),
    ("io-channel", "adc~ (object 0) channel argument `-m` (Pd's multichannel adc~) is not lowered"),
    ("no-output", "dac~ (object 3) has no connected inlet"),
    ("no-output", "no `dac~` of the patch (objects 0, 1) has a connected inlet"),
    ("runtime-value", "`threshold~` (object 1): a `threshold~` output that reaches anything but `print` (directly or through a `bng`): its bangs are run-time signal events"),
    ("hvcc-graph", "rmstodb~ (object 0) has no signal into inlet 0: hvcc's zero-buffer input to its `__log2~f` chain (logf(+0) = -inf) is not verified in pdlang"),
    ("symbol-value", "`pack` (object 0): a symbol message into `pack` is not modelled by the static loadbang schedule"),
    ("runtime-symbol", "`stripnote` (object 0): a message whose selector is a run-time symbol into a `trigger` with an outlet other than `a` or `b` (vanilla Pd posts \"generic messages can only be converted to 'b' or 'a'\") is not lowered"),
    ("no-method", "`soundfiler` (object 4): `soundfiler` has no method for `bang` (Pd: \"no method\"; only `read` is built)"),
    ("send-receive", "`msg` (object 2): a `;` remote send on the run-time control queue path is not lowered"),
    ("send-receive", "`s` (object 2): a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a receiver priority) is not supported"),
    ("time-unit", "`del` (object 3): del with more than one arg (time units) is not supported"),
    ("static-schedule", "`tabread` (object 1): tables are outside the static loadbang schedule"),
    ("static-schedule", "`floatatom` (object 2): a GUI atom is runtime / host input"),
    ("bad-argument", "osc~ (object 0) has no numeric freq arg"),
    ("bad-argument", "lop~ (object 1) cutoff arg is not a number"),
    ("bad-argument", "`phasor~` (object 4): `phasor~` creation arg 1 is not a number: hvcc's pd2hv fails the box (Heavy phasor cannot convert argument \"frequency\" with value \"foo\" to type float); hvcc rejects it too"),
    ("reblock", "`block~` (object 7): reblocks its canvas (a block size other than 64, an overlap other than 1, resampling or an offset: Pd then delays its signal output by N - 64 samples), which is not built"),
    ("outside-scope", "`file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, \"Excluded\")"),
    ("hvcc-unknown-class", "`v` (object 4): class `v` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"v\")"),
    ("control-source", "`text` (object 4): is not a supported control source (loadbang, msg, t, del, bng)"),
    ("control-target", "`vu` (object 4): is not a supported control target"),
    ("queue-class", "`vu` (object 4): is not lowered by the run-time control queue"),
    // The queue's cause names it, not the static refusal it is joined to (`static-schedule` alone).
    ("queue-class", "`array` (object 4): tables are outside the static loadbang schedule; the run-time control queue refuses it: control: `array` (object 4): is not lowered by the run-time control queue"),
    ("class-not-lowered", "`pd` (object 4): class `pd` is not lowered by pdlang yet (a vanilla Pd class)"),
    (FALLBACK, "`snapshot~` (object 2): has no such inlet on the timed path"),
];

#[test]
fn each_rules_sample_refusal_is_named_by_its_code() {
    for (code, msg) in SAMPLES {
        assert_eq!(classify(msg), *code, "{}", msg);
    }
    let sampled: BTreeSet<&str> = SAMPLES.iter().map(|(c, _)| *c).collect();
    for r in RULES {
        assert!(sampled.contains(r.code), "no sample of `{}`", r.code);
    }
}

/// Every code the driver gives: the rules', the driver's own and the fallback.
fn all_codes() -> BTreeSet<&'static str> {
    RULES
        .iter()
        .map(|r| r.code)
        .chain(DRIVER_CODES.iter().copied())
        .chain(std::iter::once(FALLBACK))
        .collect()
}

/// The first cell of each table row of `page` whose cell is one code in backticks, under the heading `under` (to
/// the next heading of its level or above); the whole page when `under` is empty.
fn row_codes(page: &str, under: &str) -> Vec<String> {
    let mut on = under.is_empty();
    let level = under.chars().take_while(|&c| c == '#').count();
    let mut out = Vec::new();
    for l in page.lines() {
        if !under.is_empty() && l.starts_with('#') {
            let h = l.chars().take_while(|&c| c == '#').count();
            if l == under {
                on = true;
                continue;
            }
            if on && h <= level {
                break;
            }
        }
        if !on {
            continue;
        }
        if let Some(cell) = l.strip_prefix("| `").and_then(|r| r.split_once("` |")) {
            out.push(cell.0.to_string());
        }
    }
    out
}

#[test]
fn the_page_lists_every_code_once_and_no_other() {
    let rows = row_codes(PAGE, "");
    let listed: BTreeSet<String> = rows.iter().cloned().collect();
    assert_eq!(listed.len(), rows.len(), "a code listed twice: {:?}", rows);
    let want: BTreeSet<String> = all_codes().iter().map(|c| c.to_string()).collect();
    assert_eq!(listed, want);
}

#[test]
fn the_codes_are_unique_kebab_case_names_apart_from_the_warnings() {
    let rules: Vec<&str> = RULES.iter().map(|r| r.code).collect();
    let set: BTreeSet<&str> = rules.iter().copied().collect();
    assert_eq!(set.len(), rules.len(), "a rule's code twice: {:?}", rules);
    let warnings = row_codes(CLI, "### Warnings");
    assert!(warnings.len() > 20, "{:?}", warnings);
    for c in all_codes() {
        let kebab = !c.is_empty()
            && !c.starts_with('-')
            && !c.ends_with('-')
            && !c.contains("--")
            && c.chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-');
        assert!(kebab, "`{}` is not kebab-case", c);
        assert!(
            !warnings.iter().any(|w| w == c),
            "`{}` is a warning's name",
            c
        );
    }
    // No fragment is empty: an empty one would name every text.
    for r in RULES {
        assert!(r.texts.iter().all(|t| !t.is_empty()), "{}", r.code);
    }
}

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_codes_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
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

/// Compile `text` as `p.pd` from inside a scratch directory with `flags`: (status, stderr).
fn compile(tag: &str, text: &str, flags: &[&str]) -> (u8, String) {
    let d = Dir::new(tag);
    std::fs::write(d.0.join("p.pd"), text).unwrap();
    let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
    let _back = Cwd(std::env::current_dir().unwrap());
    std::env::set_current_dir(&d.0).unwrap();
    let mut args: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
    args.extend(["-c".to_string(), "p.pd".to_string()]);
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    (rc, String::from_utf8_lossy(&e).to_string())
}

/// `lop~ bar`: a lowering refusal (`bad-argument`).
const LOP_BAR: &str =
    "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 lop~ bar;\n\
                       #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

#[test]
fn a_refused_compile_ends_its_error_with_the_code_and_json_has_the_same_code() {
    let (rc, err) = compile("text", LOP_BAR, &[]);
    assert_eq!(rc, 1, "{}", err);
    let first = err.lines().next().unwrap_or("");
    assert_eq!(
        first,
        "p.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]"
    );
    // Notes, the echo and the count carry no code.
    for l in err.lines().skip(1) {
        assert!(!l.ends_with("[bad-argument]"), "{}", l);
    }
    let (rc, json) = compile("json", LOP_BAR, &["-fdiagnostics-format=json"]);
    assert_eq!(rc, 1, "{}", json);
    assert!(
        json.contains("\"severity\":\"error\",\"code\":\"bad-argument\",\"message\":\"lop~ (object 1) cutoff arg is not a number\""),
        "{}",
        json
    );
    assert!(!json.contains("\"code\":\"lowering\""), "{}", json);
}

#[test]
fn an_unknown_class_error_ends_with_its_own_code() {
    let pd = "#N canvas 0 50 450 300 12;\n#X obj 30 30 oscc~ 440;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n";
    let (rc, err) = compile("unknown", pd, &[]);
    assert_eq!(rc, 1, "{}", err);
    assert!(
        err.starts_with("p.pd:2:14: error: unknown object class 'oscc~' [unknown-class]\n"),
        "{}",
        err
    );
}

#[test]
fn warnings_and_command_line_errors_print_as_before() {
    // A warning ends with its option, never a code; `-Werror` makes it `[-Werror,-W<name>]`.
    let pd = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 80 dac~;\n#X obj 200 30 oscc~;\n\
              #X connect 0 0 1 0;\n";
    let (rc, err) = compile("warn", pd, &[]);
    assert_eq!(rc, 0, "{}", err);
    assert!(
        err.starts_with(
            "p.pd:4:15: warning: unknown object class 'oscc~': the box has no connection and is dropped \
             [-Wdropped-unknown-class]\n"
        ),
        "{}",
        err
    );
    let (rc, err) = compile("werror", pd, &["-Werror"]);
    assert_eq!(rc, 1, "{}", err);
    assert!(
        err.starts_with(
            "p.pd:4:15: error: unknown object class 'oscc~': the box has no connection and is dropped \
             [-Werror,-Wdropped-unknown-class]\n"
        ),
        "{}",
        err
    );
    let (rc, err) = compile("cl", pd, &["--frobnicate"]);
    assert_eq!(rc, 1);
    assert_eq!(err, "pdlang: error: unknown argument: '--frobnicate'\n");
}

#[test]
fn a_diagnostic_with_another_code_keeps_it() {
    let d = super::diag::Diagnostic::error("p.pd", "unknown-class", "unknown object class 'oscc~'");
    assert_eq!(codes::assign(d).code, "unknown-class");
    let d =
        super::diag::Diagnostic::error("p.pd", "lowering", "dac~ (node 3) has no connected inlet");
    assert_eq!(codes::assign(d).code, "no-output");
    let d = super::diag::Diagnostic::error("p.pd", "refused", "something no rule names");
    assert_eq!(codes::assign(d).code, FALLBACK);
}

/// Refusals whose libpd / pdlang-mode text states vanilla Pd's outcome where hvcc mode names hvcc's reading: each
/// patch's first error carries the same code in every mode, and in the pd modes names no hvcc, libs/, Python or hv2ir.
#[test]
fn a_pd_mode_reason_keeps_the_hvcc_mode_code() {
    const H: &str = "#N canvas 0 0 600 400 10;\n";
    const TONE: &str = "#X obj 300 300 osc~ 440;\n#X obj 300 340 dac~;\n";
    let cases: [(&str, String); 9] = [
        (
            "host-parameter",
            format!("{H}#X obj 10 10 r foo @hv_param 0 inf 0.5;\n#X obj 10 40 print out;\n#X connect 0 0 1 0;\n"),
        ),
        (
            "bad-argument",
            format!(
                "{H}#X obj 10 10 loadbang;\n#X obj 10 25 metro 10;\n#X msg 10 40 2;\n#X obj 10 70 pipe 0 0 100;\n\
                 #X obj 10 100 sig~;\n#X obj 100 100 print o;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
                 #X connect 4 0 6 0;\n"
            ),
        ),
        (
            "bad-argument",
            format!(
                "{H}#X obj 10 10 loadbang;\n#X msg 10 40 7;\n#X obj 10 70 pipe 0 5;\n#X obj 10 100 print;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
            ),
        ),
        (
            "symbol-value",
            format!(
                "{H}#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X obj 10 70 symbol foo;\n#X msg 10 100 append \\$1;\n\
                 #X obj 10 130 list store;\n#X obj 10 160 print L;\n#X msg 100 70 bang;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 6 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                 #X connect 6 0 4 0;\n#X connect 4 0 5 0;\n"
            ),
        ),
        (
            "hvcc-graph",
            format!(
                "{H}#X obj 20 20 loadbang;\n#X obj 120 20 phasor~ 375;\n#X obj 20 100 snapshot~;\n#X obj 20 140 print A;\n\
                 #N canvas 0 0 300 300 sub 0;\n#X obj 20 20 inlet;\n#X obj 120 20 sig~ 1;\n#X obj 20 60 snapshot~;\n\
                 #X obj 20 100 print B;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X restore 200 100 pd sub;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X connect 0 0 4 0;\n"
            ),
        ),
        (
            "hvcc-graph",
            format!(
                "{H}#X obj 20 20 loadbang;\n#X msg 20 50 hi;\n#N canvas 0 50 300 300 sub 0;\n#X obj 20 20 inlet~;\n\
                 #X obj 20 100 print A;\n#X obj 120 100 print B;\n#X connect 0 1 2 0;\n#X connect 0 0 1 0;\n\
                 #X restore 20 100 pd sub;\n#X obj 200 50 snapshot~;\n#X obj 200 80 print Z;\n#X connect 0 0 1 0;\n\
                 #X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n"
            ),
        ),
        (
            "mixed-inlet",
            format!(
                "{H}#X obj 20 20 osc~ 110;\n#X obj 120 20 osc~ 55;\n#X obj 20 100 pow~;\n#X obj 20 140 dac~;\n\
                 #X obj 220 20 loadbang;\n#X msg 220 60 2;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
                 #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 1;\n"
            ),
        ),
        (
            "bad-argument",
            format!(
                "{H}{TONE}#N canvas 0 22 450 278 (subpatch) 0;\n#X array ai 3 float 3;\n#A 0 1 inf 2;\n\
                 #X coords 0 1 3 -1 200 140 1;\n#X restore 300 10 graph;\n#X obj 10 10 loadbang;\n#X msg 10 40 1;\n\
                 #X obj 10 70 tabread ai;\n#X obj 10 100 print r;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n\
                 #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
            ),
        ),
        (
            "bad-argument",
            format!(
                "{H}{TONE}#X obj 300 10 table tf 2.5;\n#X obj 10 10 loadbang;\n#X msg 10 40 1;\n\
                 #X obj 10 70 tabread tf;\n#X obj 10 100 print r;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n\
                 #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
            ),
        ),
    ];
    for (i, (code, text)) in cases.iter().enumerate() {
        for mode in ["libpd", "pdlang", "hvcc"] {
            let (rc, err) = compile(
                &format!("pdtext{i}{mode}"),
                text,
                &[&format!("-fcompat={mode}")],
            );
            assert_eq!(rc, 1, "{mode}: {err}");
            let first = err.lines().find(|l| l.contains("error:")).unwrap_or("");
            assert!(first.ends_with(&format!(" [{code}]")), "{mode}: {first}");
            // The message without its code (`hvcc-graph` is a code's stable name, not a reason).
            let msg = &first[..first.len() - code.len() - 3];
            if mode != "hvcc" {
                for w in ["hvcc", "libs/", "Python", "hv2ir"] {
                    assert!(!msg.contains(w), "{mode}: `{w}` in {first}");
                }
            }
        }
    }
}

/// A message into an inlet past a C external's lets is a `bad-connection` in the pd modes, never `hvcc-port` (the
/// external is no hvcc object); hvcc mode's own `has no inlet` refusal keeps `hvcc-port`.
#[test]
fn a_pd_mode_inlet_past_an_externals_lets_has_no_hvcc_tag() {
    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../harness/testdata/extpath/fixtures"
    );
    let ext = format!("--ext-path={}", FIXTURES);
    let pd = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 pfxscale;\n#X obj 10 70 print o;\n\
              #X connect 0 0 1 6;\n#X connect 1 0 2 0;\n";
    for mode in ["libpd", "pdlang"] {
        let (rc, err) = compile(
            &format!("extinlet{mode}"),
            pd,
            &[&format!("-fcompat={mode}"), &ext],
        );
        assert_eq!(rc, 1, "{mode}: {err}");
        let first = err.lines().find(|l| l.contains("error:")).unwrap_or("");
        assert!(
            first.ends_with(
                "a message into inlet 6 of `pfxscale`, past the 6 inlet(s) of the C external [bad-connection]"
            ),
            "{mode}: {first}"
        );
        assert!(!err.contains("[hvcc-port]"), "{mode}: {err}");
    }
    let tgl = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 tgl 15 0 empty empty empty 17 7 0 10 \
               -262144 -1 -1 0 1;\n#X obj 10 70 print o;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n";
    let (rc, err) = compile("extinlethvcc", tgl, &["-fcompat=hvcc"]);
    assert_eq!(rc, 1, "{err}");
    let first = err.lines().find(|l| l.contains("error:")).unwrap_or("");
    assert!(
        first.ends_with("has no inlet 1 in hvcc [hvcc-port]"),
        "{first}"
    );
}

/// `Diag`'s codes are the rules' codes in rule order, then the code the driver reads from a text no rule names
/// (`unsupported-class`), then the fallback, each by the name the driver prints.
#[test]
fn the_diag_codes_are_the_rules_codes_and_the_fallback() {
    let codes: Vec<&str> = pdlang_front::diag::Code::ALL
        .iter()
        .map(|c| c.name())
        .collect();
    let rules: Vec<&str> = RULES
        .iter()
        .map(|r| r.code)
        .chain([codes::UNSUPPORTED_CLASS, FALLBACK])
        .collect();
    assert_eq!(codes, rules);
}
