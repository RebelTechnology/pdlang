//! The error codes (docs/DIAGNOSTICS.md): the page lists exactly the codes the driver gives, the codes are unique
//! kebab-case names apart from the warnings', and a refused compile prints its code at the end of the error's text
//! and as its JSON `code`, warnings and command-line errors as before.

use super::codes::{self, DRIVER_CODES, FALLBACK};
use super::{run_io, tests::CWD};
use pdlang_front::diag::Code;
use std::collections::BTreeSet;
use std::path::PathBuf;

const PAGE: &str = include_str!("../../../../docs/DIAGNOSTICS.md");
const CLI: &str = include_str!("../../../../docs/CLI.md");

/// Every code the driver gives: a raise's ([`Code::ALL`], the fallback among them) and the driver's own.
fn all_codes() -> BTreeSet<&'static str> {
    Code::ALL
        .iter()
        .map(|c| c.name())
        .chain(DRIVER_CODES.iter().copied())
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
    let names: Vec<&str> = Code::ALL.iter().map(|c| c.name()).collect();
    let set: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(set.len(), names.len(), "a code twice: {:?}", names);
    assert!(set.contains(FALLBACK) && set.contains(codes::UNSUPPORTED_CLASS));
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
    let error = super::diag::Diagnostic::error;
    let d = error("p.pd", "unknown-class", "unknown object class 'oscc~'");
    assert_eq!(codes::assign(d, Some(Code::NoOutput)).code, "unknown-class");
    // A refusal's code is the one set where it was raised, whatever its text; the fallback when none was.
    let d = error("p.pd", "lowering", "dac~ (node 3) has no connected inlet");
    assert_eq!(codes::assign(d.clone(), None).code, FALLBACK);
    assert_eq!(codes::assign(d, Some(Code::Reblock)).code, "reblock");
    let d = error("p.pd", "refused", "something no code was set on");
    assert_eq!(codes::assign(d, None).code, FALLBACK);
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
                "{H}{TONE}#X obj 300 10 table tf x;\n#X obj 10 10 loadbang;\n#X msg 10 40 1;\n\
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
        "/../../crates/pdlang-control/testdata/extpath/fixtures"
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
