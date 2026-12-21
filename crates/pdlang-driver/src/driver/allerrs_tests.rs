//! Every refusal of a patch in one compile, the `-fcompat` help line and clang's count at the end (docs/CLI.md,
//! "Diagnostics"): a refused box is neutralised and the patch built again, so each independent refusal (root canvas,
//! sub-patch, abstraction instance) is reported, a refusal that may be an artefact of the neutralised boxes is not,
//! `-ferror-limit=` stops with clang's fatal error, a patch another mode builds says so on its first error, and the
//! text output ends with `<k> warnings and <m> errors generated.` and the count per warning name.

use super::{run_io, tests::CWD, EXIT_ERROR};
use pdlang_codegen::compile::{self, Failure};
use pdlang_front::ids::NodeId;
use std::path::PathBuf;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_allerrs_{}_{}", tag, std::process::id()));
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

/// Compile `file` of `d` with `flags`, from inside `d` (short file names in the diagnostics): the exit code and the
/// whole standard error, the count at its end included.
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
    (rc, String::from_utf8_lossy(&e).to_string())
}

/// The pd modes, which refuse a fed `[lop~ foo]`; hvcc mode builds it, as hvcc does.
const MODES: [&str; 2] = ["-fcompat=libpd", "-fcompat=pdlang"];

/// The help line a pd mode's first error of a fed `[lop~ foo]` patch carries: hvcc mode builds it.
const HELP: &str = "this patch builds with -fcompat=hvcc";

/// `diag` (a text diagnostic placed at `at`) followed by the [`HELP`] line.
fn with_help(diag: &str, at: &str) -> String {
    format!("{}{}: help: {}\n", diag, at, HELP)
}

/// A JSON diagnostic object with the [`HELP`] array.
fn with_help_json(diag: &str) -> String {
    format!(
        "{},\"help\":[\"{}\"]}}",
        diag.strip_suffix('}').unwrap_or(diag),
        HELP
    )
}

/// A root-canvas refusal, a sub-patch refusal and an abstraction-instance refusal, independent of each other: each
/// `lop~` has a cutoff that is not a number.
const THREE: &str = "#N canvas 0 0 600 400 12;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 lop~ foo;\n#X obj 20 100 dac~;\n\
                     #N canvas 0 0 450 300 inner 0;\n#X obj 20 20 osc~ 220;\n#X obj 20 60 lop~ bar;\n\
                     #X obj 20 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 200 20 pd inner;\n\
                     #X obj 200 60 pall_abs;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
const ABS: &str = "#N canvas 0 0 450 300 12;\n#X obj 20 20 osc~ 110;\n#X obj 20 60 lop~ baz;\n#X obj 20 100 dac~;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// The three diagnostics of [`THREE`] (a pd-mode build meets them as [`THREE_ABS`], [`THREE_ROOT`], [`THREE_SUB`]).
const THREE_SUB: &str = "pall_three.pd:7:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
                         #X obj 20 60 lop~ bar;\n             ^\n\
                         pall_three.pd:7:14: note: 'bar' is not a number; this argument must be a number\n\
                         pall_three.pd:7:14: note: object 1 is [lop~ bar] at canvas position (20, 60) in the sub-patch [pd inner]\n";
const THREE_ROOT: &str = "pall_three.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
                          #X obj 20 60 lop~ foo;\n             ^\n\
                          pall_three.pd:3:14: note: 'foo' is not a number; this argument must be a number\n\
                          pall_three.pd:3:14: note: object 1 is [lop~ foo] at canvas position (20, 60)\n";
const THREE_ABS: &str = "pall_abs.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
                         #X obj 20 60 lop~ baz;\n             ^\n\
                         pall_abs.pd:3:14: note: 'baz' is not a number; this argument must be a number\n\
                         pall_abs.pd:3:14: note: object 1 is [lop~ baz] at canvas position (20, 60)\n\
                         pall_abs.pd:3:14: note: in the abstraction instance [pall_abs] at pall_three.pd:12:15\n";

const THREE_SUB_JSON: &str = "{\"file\":\"pall_three.pd\",\"line\":7,\"column\":14,\"severity\":\"error\",\
                              \"code\":\"bad-argument\",\"message\":\"lop~ (object 1) cutoff arg is not a number\",\
                              \"notes\":[\"'bar' is not a number; this argument must be a number\",\
                              \"object 1 is [lop~ bar] at canvas position (20, 60) in the sub-patch [pd inner]\"],\
                              \"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ bar\",\"x\":20,\"y\":60,\
                              \"canvas\":[\"pd inner\"],\"instances\":[]}}";
const THREE_ROOT_JSON: &str = "{\"file\":\"pall_three.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\
                               \"code\":\"bad-argument\",\"message\":\"lop~ (object 1) cutoff arg is not a number\",\
                               \"notes\":[\"'foo' is not a number; this argument must be a number\",\
                               \"object 1 is [lop~ foo] at canvas position (20, 60)\"],\
                               \"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ foo\",\"x\":20,\"y\":60,\
                               \"canvas\":[],\"instances\":[]}}";
const THREE_ABS_JSON: &str = "{\"file\":\"pall_abs.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\
                              \"code\":\"bad-argument\",\"message\":\"lop~ (object 1) cutoff arg is not a number\",\
                              \"notes\":[\"'baz' is not a number; this argument must be a number\",\
                              \"object 1 is [lop~ baz] at canvas position (20, 60)\",\
                              \"in the abstraction instance [pall_abs] at pall_three.pd:12:15\"],\
                              \"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ baz\",\"x\":20,\"y\":60,\
                              \"canvas\":[],\"instances\":[{\"file\":\"pall_three.pd\",\"line\":12,\"column\":15,\
                              \"text\":\"pall_abs\",\"canvas\":[]}]}}";

/// [`THREE`] and its abstraction in a directory of their own (`tag`: one per test, as the tests run in parallel).
fn three(tag: &str) -> Dir {
    let d = Dir::new(tag);
    d.write("pall_three.pd", THREE);
    d.write("pall_abs.pd", ABS);
    d
}

/// Three independent refusals, of a root-canvas box, a sub-patch box and an abstraction instance's box, are all
/// reported, in each pd mode, each placed as a first refusal is, and the text ends with `3 errors generated.`; the
/// JSON array holds the three and no count. hvcc mode builds the patch: the first error carries the help line.
#[test]
fn three_independent_refusals_are_all_reported_with_clangs_count() {
    let d = three("three");
    for mode in MODES {
        // The three `dac~`s add into one channel: the build meets their inputs in Pd's DSP order (the
        // abstraction's `dac~` first).
        let (text, json) = (
            format!(
                "{}{}{}3 errors generated.\n",
                with_help(THREE_ABS, "pall_abs.pd:3:14"),
                THREE_ROOT,
                THREE_SUB
            ),
            format!(
                "[{},{},{}]",
                with_help_json(THREE_ABS_JSON),
                THREE_ROOT_JSON,
                THREE_SUB_JSON
            ),
        );
        let (rc, err) = compile(&d, &[mode], "pall_three.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert_eq!(err, text, "{}", mode);
        let (rc, err) = compile(&d, &[mode, "-fdiagnostics-format=json"], "pall_three.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert_eq!(err.trim_end(), json, "{}", mode);
        assert!(!d.0.join("o.o").exists(), "{}", mode);
    }
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "pall_three.pd");
    assert_eq!(rc, 0, "-fcompat=hvcc: {}", err);
}

/// `-ferror-limit=2` reports two refusals, then clang's fatal error (not counted), and stops; in JSON the fatal error
/// is an object of no file with severity `fatal`. `-ferror-limit=0` is no limit, `-ferror-limit=1` stops after one.
/// In libpd mode, whose order of the three refusals is [`THREE_ABS`] (with the [`HELP`] line), [`THREE_ROOT`],
/// [`THREE_SUB`].
#[test]
fn the_error_limit_stops_with_clangs_fatal_error() {
    let d = three("limit");
    let fatal = "fatal error: too many errors emitted, stopping now [-ferror-limit=]\n";
    let first = with_help(THREE_ABS, "pall_abs.pd:3:14");
    let (rc, err) = compile(&d, &["-fcompat=libpd", "-ferror-limit=2"], "pall_three.pd");
    assert_eq!(rc, EXIT_ERROR);
    assert_eq!(
        err,
        format!("{}{}{}2 errors generated.\n", first, THREE_ROOT, fatal)
    );
    let (_, err) = compile(
        &d,
        &[
            "-fcompat=libpd",
            "-ferror-limit=2",
            "-fdiagnostics-format=json",
        ],
        "pall_three.pd",
    );
    assert_eq!(
        err.trim_end(),
        format!(
            "[{},{},{{\"file\":null,\"line\":null,\"column\":null,\"severity\":\"fatal\",\"code\":\"error-limit\",\
             \"message\":\"too many errors emitted, stopping now\",\"notes\":[]}}]",
            with_help_json(THREE_ABS_JSON),
            THREE_ROOT_JSON
        )
    );
    let (_, err) = compile(&d, &["-fcompat=libpd", "-ferror-limit=1"], "pall_three.pd");
    assert_eq!(err, format!("{}{}1 error generated.\n", first, fatal));
    let (_, err) = compile(&d, &["-fcompat=libpd", "-ferror-limit=0"], "pall_three.pd");
    assert_eq!(
        err,
        format!("{}{}{}3 errors generated.\n", first, THREE_ROOT, THREE_SUB)
    );
    // The limit is three: the three refusals and no fatal error (there is no fourth).
    let (_, err) = compile(&d, &["-fcompat=libpd", "-ferror-limit=3"], "pall_three.pd");
    assert!(!err.contains("fatal error"), "{}", err);
}

/// A value that is not a non-negative integer is clang's usage error.
#[test]
fn a_bad_error_limit_is_clangs_usage_error() {
    let d = three("badlimit");
    for v in ["x", "-1", ""] {
        let (rc, err) = compile(&d, &[&format!("-ferror-limit={}", v)], "pall_three.pd");
        assert_eq!(rc, EXIT_ERROR);
        assert_eq!(
            err,
            format!(
                "pdlang: error: invalid integral value '{}' in '-ferror-limit={}'\n",
                v, v
            )
        );
    }
}

/// The only `dac~` is fed by the refused `lop~` alone: once the `lop~` is neutralised the build refuses the `dac~`
/// (`no connected inlet`), an artefact of the neutralised box (it has an input edge from it), which is not reported.
#[test]
fn a_box_fed_only_by_a_refused_box_is_an_artefact_and_not_reported() {
    let d = Dir::new("art");
    let patch = "#N canvas 0 0 450 300 12;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 lop~ foo;\n#X obj 20 100 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    d.write("pall_art.pd", patch);
    // The build with the `lop~` (node 1) neutralised refuses the `dac~`: the refusal the rule hides.
    let ctx = inkwell::context::Context::create();
    let path = d.0.join("pall_art.pd").to_string_lossy().to_string();
    let o = match super::opts::parse(&[path.clone(), "-fcompat=libpd".to_string()], "x86_64") {
        Ok(super::opts::Parsed::Compile(o)) => o,
        _ => panic!("the options are refused"),
    };
    let req = super::request(&o, patch, o.compat);
    let lowering_text = compile::with_neutralised(&[NodeId::new(1)], || {
        match compile::build(&ctx, &req, |_, _| Ok::<(), ()>(())) {
            Err(Failure::Lower(e, _)) => Some(e),
            _ => None,
        }
    });
    let e = lowering_text.expect("the build without the lop~ is refused in the lowering");
    assert!(e.text().contains("no connected inlet"), "{}", e);
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_art.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert_eq!(
            err,
            "pall_art.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
             #X obj 20 60 lop~ foo;\n             ^\n\
             pall_art.pd:3:14: note: 'foo' is not a number; this argument must be a number\n\
             pall_art.pd:3:14: note: object 1 is [lop~ foo] at canvas position (20, 60)\n\
             pall_art.pd:3:14: help: this patch builds with -fcompat=hvcc\n\
             1 error generated.\n",
            "{}",
            mode
        );
    }
}

/// hvcc mode refuses a `tabread` on the static loadbang schedule, which both pd modes build: the error carries a
/// `help:` line naming both, in text and as the JSON object's `help` array. The pd modes build it, so they print
/// nothing.
#[test]
fn a_patch_another_mode_builds_says_so_in_a_help_line() {
    let d = Dir::new("help");
    d.write(
        "pall_tbl.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 loadbang;\n#X obj 20 60 tabread t7;\n#X obj 20 100 osc~;\n\
         #X obj 20 140 dac~;\n#X obj 200 20 table t7 8;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n",
    );
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "pall_tbl.pd");
    assert_eq!(rc, EXIT_ERROR);
    assert_eq!(
        err,
        "pall_tbl.pd:3:14: error: `tabread` (object 1): tables are outside the static loadbang schedule \
         [static-schedule]\n\
         #X obj 20 60 tabread t7;\n             ^\n\
         pall_tbl.pd:3:14: note: object 1 is [tabread t7] at canvas position (20, 60)\n\
         pall_tbl.pd:3:14: help: this patch builds with -fcompat=libpd or -fcompat=pdlang\n\
         1 error generated.\n"
    );
    let (_, err) = compile(
        &d,
        &["-fcompat=hvcc", "-fdiagnostics-format=json"],
        "pall_tbl.pd",
    );
    assert_eq!(
        err.trim_end(),
        "[{\"file\":\"pall_tbl.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"static-schedule\",\
         \"message\":\"`tabread` (object 1): tables are outside the static loadbang schedule\",\
         \"notes\":[\"object 1 is [tabread t7] at canvas position (20, 60)\"],\
         \"box\":{\"object\":1,\"class\":\"tabread\",\"text\":\"tabread t7\",\"x\":20,\"y\":60,\"canvas\":[],\
         \"instances\":[]},\
         \"help\":[\"this patch builds with -fcompat=libpd or -fcompat=pdlang\"]}]"
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            compile(&d, &[mode], "pall_tbl.pd"),
            (0, String::new()),
            "{}",
            mode
        );
    }
    // `-fprecision=double` is refused in hvcc mode, so hvcc mode is not tried for a pd-mode refusal with it; the
    // refusal of a patch no mode builds (the `lop~` patches above) carries no help line.
}

/// A compile with warnings only ends with `3 warnings generated.` and the count per warning name, the most frequent
/// first; a command-line warning is counted with them; JSON has no count.
#[test]
fn a_warning_only_compile_ends_with_the_count_per_warning_name() {
    let d = Dir::new("warn");
    d.write(
        "pall_warn.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 loadbang;\n#X msg 20 50 440;\n#X obj 20 80 s freq x2;\n\
         #X obj 200 20 r freq y3;\n#X obj 200 60 osc~;\n#X obj 200 100 dac~;\n#X obj 300 200 qqqnothing;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    let warnings = "pall_warn.pd:8:16: warning: unknown object class 'qqqnothing': the box has no connection and is \
                    dropped [-Wdropped-unknown-class]\n#X obj 300 200 qqqnothing;\n               ^\n\
                    pall_warn.pd:8:16: note: object 6 at canvas position (300, 200)\n\
                    pall_warn.pd:4:14: warning: `s` (object 2): the word `x2` after the name `freq` is ignored \
                    (Pd's `s` reads only its name) [-Wextra-arguments]\n#X obj 20 80 s freq x2;\n             ^\n\
                    pall_warn.pd:5:15: warning: `r` (object 3): the word `y3` after the name `freq` is ignored \
                    (Pd's `r` reads only its name) [-Wextra-arguments]\n#X obj 200 20 r freq y3;\n              ^\n";
    let (rc, err) = compile(&d, &["-fcompat=libpd"], "pall_warn.pd");
    assert_eq!(rc, 0);
    assert_eq!(
        err,
        format!(
            "{}3 warnings generated.\nnote: 2 -Wextra-arguments, 1 -Wdropped-unknown-class\n",
            warnings
        )
    );
    // A command-line warning is one more.
    let (_, err) = compile(&d, &["-fcompat=libpd", "-Wfrobnicate"], "pall_warn.pd");
    assert!(
        err.ends_with(
            "4 warnings generated.\nnote: 2 -Wextra-arguments, 1 -Wunknown-warning-option, 1 -Wdropped-unknown-class\n"
        ),
        "{}",
        err
    );
    // `-Werror=extra-arguments`: two errors and a warning, the compile fails; the per-name note counts the warning.
    let (rc, err) = compile(
        &d,
        &["-fcompat=libpd", "-Werror=extra-arguments"],
        "pall_warn.pd",
    );
    assert_eq!(rc, EXIT_ERROR);
    assert!(
        err.ends_with("1 warning and 2 errors generated.\nnote: 1 -Wdropped-unknown-class\n"),
        "{}",
        err
    );
    let (_, err) = compile(
        &d,
        &["-fcompat=libpd", "-fdiagnostics-format=json"],
        "pall_warn.pd",
    );
    assert!(!err.contains("generated"), "{}", err);
    // No diagnostic: nothing at all.
    d.write(
        "pall_ok.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 dac~;\n#X connect 0 0 1 0;\n",
    );
    assert_eq!(compile(&d, &[], "pall_ok.pd"), (0, String::new()));
}

/// clang's words for the count: singular and plural, warnings before errors.
#[test]
fn the_count_is_worded_as_clang_words_it() {
    use super::diag::summary;
    assert!(summary(&[]).is_empty());
    assert_eq!(summary(&[("error", "x")]), vec!["1 error generated."]);
    assert_eq!(
        summary(&[
            ("error", "x"),
            ("error", "y"),
            (super::diag::FATAL, "error-limit")
        ]),
        vec!["2 errors generated."]
    );
    assert_eq!(
        summary(&[("warning", "a")]),
        vec!["1 warning generated.", "note: 1 -Wa"]
    );
    assert_eq!(
        summary(&[("warning", "a"), ("error", "x")]),
        vec!["1 warning and 1 error generated.", "note: 1 -Wa"]
    );
    assert_eq!(
        summary(&[
            ("warning", "b"),
            ("warning", "a"),
            ("warning", "a"),
            ("warning", "c")
        ]),
        vec!["4 warnings generated.", "note: 2 -Wa, 1 -Wb, 1 -Wc"]
    );
}

/// A `delwrite~` read by three `delread~`s (one in a sub-patch), each refused in hvcc mode for its delay time.
const DG_THREE: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 200;\n#X obj 20 50 delwrite~ pdga 30;\n\
                        #X obj 20 80 delread~ pdga 0;\n#X obj 120 80 delread~ pdga -3;\n\
                        #N canvas 0 0 450 300 pdgsub 0;\n#X obj 20 20 delread~ pdga 0;\n#X obj 20 60 outlet~;\n\
                        #X connect 0 0 1 0;\n#X restore 220 80 pd pdgsub;\n#X obj 20 120 dac~;\n\
                        #X connect 0 0 1 0;\n#X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 1;\n";

/// Once every reader of a delay line is refused, the build with them neutralised refuses the `delwrite~` for having
/// no reader: an artefact of the neutralised readers, not reported. The three reader refusals are.
#[test]
fn a_delwrite_whose_readers_were_all_refused_is_an_artefact_and_not_reported() {
    let d = Dir::new("dgthree");
    d.write("pall_dg.pd", DG_THREE);
    let (rc, err) = compile(&d, &["-fcompat=hvcc", "-ferror-limit=0"], "pall_dg.pd");
    assert_eq!(rc, EXIT_ERROR);
    assert_eq!(
        err,
        "pall_dg.pd:4:14: error: delread~ (object 2) delay time 0 ms must be a positive finite number \
         (unverified otherwise) [delay-line]\n\
         #X obj 20 80 delread~ pdga 0;\n             ^\n\
         pall_dg.pd:4:14: note: object 2 is [delread~ pdga 0] at canvas position (20, 80)\n\
         pall_dg.pd:4:14: help: this patch builds with -fcompat=libpd or -fcompat=pdlang\n\
         pall_dg.pd:5:15: error: delread~ (object 3) delay time -3 ms must be a positive finite number \
         (unverified otherwise) [delay-line]\n\
         #X obj 120 80 delread~ pdga -3;\n              ^\n\
         pall_dg.pd:5:15: note: object 3 is [delread~ pdga -3] at canvas position (120, 80)\n\
         pall_dg.pd:7:14: error: delread~ (object 0) delay time 0 ms must be a positive finite number \
         (unverified otherwise) [delay-line]\n\
         #X obj 20 20 delread~ pdga 0;\n             ^\n\
         pall_dg.pd:7:14: note: object 0 is [delread~ pdga 0] at canvas position (20, 20) in the sub-patch \
         [pd pdgsub]\n\
         3 errors generated.\n"
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            compile(&d, &[mode], "pall_dg.pd"),
            (0, String::new()),
            "{}",
            mode
        );
    }
}

/// A `delwrite~` that no box reads is refused for it, the first refusal; and a later one stays reported when the
/// refused reader read another table.
#[test]
fn a_delwrite_with_no_reader_keeps_its_error() {
    let d = Dir::new("dgnone");
    d.write(
        "pall_dgnone.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 osc~ 200;\n#X obj 20 50 delwrite~ pdgn 30;\n#X obj 20 90 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
    );
    let writer =
        "pall_dgnone.pd:3:14: error: delwrite~ (object 1) table `pdgn` has no delread~ / vd~: not \
                  supported (unverified) [delay-line]\n";
    let (rc, err) = compile(&d, &["-fcompat=hvcc", "-ferror-limit=0"], "pall_dgnone.pd");
    assert_eq!(rc, EXIT_ERROR);
    assert!(err.starts_with(writer), "{}", err);
    assert!(err.ends_with("1 error generated.\n"), "{}", err);
    // `pdgo`'s only reader is refused; `pdgn` never had one: its writer's refusal is a second cause.
    d.write(
        "pall_dgtwo.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 osc~ 200;\n#X obj 20 50 delwrite~ pdgn 30;\n\
         #X obj 120 50 delwrite~ pdgo 30;\n#X obj 120 90 delread~ pdgo 0;\n#X obj 20 130 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n",
    );
    let (rc, err) = compile(&d, &["-fcompat=hvcc", "-ferror-limit=0"], "pall_dgtwo.pd");
    assert_eq!(rc, EXIT_ERROR);
    assert!(
        err.contains("delread~ (object 3) delay time 0 ms")
            && err.contains("delwrite~ (object 1) table `pdgn` has no"),
        "{}",
        err
    );
    assert!(!err.contains("table `pdgo` has no"), "{}", err);
    assert!(err.ends_with("2 errors generated.\n"), "{}", err);
}

/// The table whose readers were all refused is the one the plan named, not a part of the text: a name holding a
/// backquote, which ends the quoted name in the text early, still makes its writer's refusal an artefact.
#[test]
fn a_delwrite_of_a_backquoted_name_whose_readers_were_all_refused_is_an_artefact() {
    let d = Dir::new("dgquote");
    d.write(
        "pall_dgq.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 osc~ 200;\n#X obj 20 50 delwrite~ pdg`q 30;\n\
         #X obj 20 90 delread~ pdg`q 0;\n#X obj 20 130 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    let (rc, err) = compile(&d, &["-fcompat=hvcc", "-ferror-limit=0"], "pall_dgq.pd");
    assert_eq!(rc, EXIT_ERROR);
    assert!(
        err.contains("delread~ (object 2) delay time 0 ms"),
        "{}",
        err
    );
    assert!(!err.contains("has no delread~"), "{}", err);
    assert!(err.ends_with("1 error generated.\n"), "{}", err);
}

/// An ELSE `message` fed into its right inlet inside an abstraction, listed after a first refusal elsewhere (the root
/// canvas's fed `[lop~ foo]`), is refused with its own reason, as at the root, not as a class vanilla Pd lacks. The
/// abstraction's `value` box takes its patch to the run-time queue, whose class check finds the `message`.
#[test]
fn a_refused_else_message_in_an_abstraction_keeps_its_reason_after_a_first_error() {
    let d = Dir::new("elsemsg");
    d.write(
        "pall_em.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 50 lop~ foo;\n#X obj 20 80 dac~;\n\
         #X obj 200 20 pall_emabs;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    d.write(
        "pall_emabs.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 1;\n#X obj 20 80 else/message 5;\n\
         #X obj 20 110 v pall_emv;\n#X obj 20 140 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n\
         #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode, "-ferror-limit=0"], "pall_em.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            err.starts_with(
                "pall_em.pd:3:14: error: `lop~` (object 1): `lop~` creation arg 1 is not a number"
            ),
            "{}: {}",
            mode,
            err
        );
        assert!(
            err.contains(
                "pall_emabs.pd:4:14: error: `else/message` (object 2): a connection into the right inlet of ELSE's \
                 `message` from `msg` (object 1): it replaces the stored message, which is not modelled [refused]\n"
            ),
            "{}: {}",
            mode,
            err
        );
        assert!(
            !err.contains("is not a vanilla Pd class"),
            "{}: {}",
            mode,
            err
        );
        assert!(err.ends_with("2 errors generated.\n"), "{}: {}", mode, err);
    }
}

/// The error a pd mode gives `[; pd-sub <method> ...(` at line `line` of `file` (object `n`): an editing method sent
/// to a canvas.
fn canvas_edit(file: &str, line: u32, n: usize, method: &str) -> String {
    format!(
        "{file}:{line}:14: error: `msg` (object {n}): `{method}` sent to the canvas name `pd-sub` (an editing \
         method: dynamic patching changes the canvas the compile has built) is not supported in libpd / pdlang mode \
         [refused]\n"
    )
}

/// `Some` when `err` holds each of `parts`, one after another; `None` when one is missing or out of order.
fn in_order(err: &str, parts: &[&str]) -> Option<()> {
    let mut at = 0;
    for p in parts {
        at += err[at..].find(p)? + p.len();
    }
    Some(())
}

/// Two message boxes, each refused (an editing method sent to a canvas): the first is neutralised as an object box
/// is, so the build that follows reports the second, and both are listed, in `dev queue-diag --all`'s order.
#[test]
fn every_refused_message_box_is_reported() {
    let d = Dir::new("msgs");
    d.write(
        "pall_msgs.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-sub obj 10 10 f 2;\n\
         #X msg 20 80 \\; pd-sub connect 0 0 1 0;\n#X obj 20 110 print done;\n#N canvas 0 22 450 300 sub 0;\n\
         #X obj 20 20 f 1;\n#X restore 20 140 pd sub;\n#X obj 20 170 osc~ 440;\n#X obj 20 200 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 5 0 6 0;\n",
    );
    let first = canvas_edit("pall_msgs.pd", 3, 1, "obj");
    let second = canvas_edit("pall_msgs.pd", 4, 2, "connect");
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_msgs.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(err.starts_with(&first), "{}: {}", mode, err);
        assert!(
            in_order(
                &err,
                &[
                    &first,
                    "pall_msgs.pd:3:14: note: object 1 is [; pd-sub obj 10 10 f 2] at canvas position (20, 50)\n",
                    &second,
                    "pall_msgs.pd:4:14: note: object 2 is [; pd-sub connect 0 0 1 0] at canvas position (20, 80)\n",
                    "2 errors generated.\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
        assert!(
            err.ends_with("\n2 errors generated.\n"),
            "{}: {}",
            mode,
            err
        );
    }
}

/// A refused message box, then a refused object box (an `[s pd-sub]` a message box sends an editing method through):
/// both are reported.
#[test]
fn an_object_box_refused_after_a_message_box_is_reported() {
    let d = Dir::new("msgobj");
    d.write(
        "pall_msgobj.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-sub obj 10 10 f 2;\n\
         #X msg 120 50 connect 0 0 1 0;\n#X obj 120 80 s pd-sub;\n#N canvas 0 22 450 300 sub 0;\n\
         #X restore 20 170 pd sub;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    let first = canvas_edit("pall_msgobj.pd", 3, 1, "obj");
    let second = "pall_msgobj.pd:5:15: error: `s` (object 3): `connect` from `msg` (object 2) sent to the canvas \
                  name `pd-sub` (an editing method: dynamic patching changes the canvas the compile has built) is \
                  not supported in libpd / pdlang mode [refused]\n";
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_msgobj.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(err.starts_with(&first), "{}: {}", mode, err);
        assert!(
            in_order(
                &err,
                &[
                    second,
                    "pall_msgobj.pd:5:15: note: object 3 is [s pd-sub] at canvas position (120, 80)\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
        assert!(
            err.ends_with("\n2 errors generated.\n"),
            "{}: {}",
            mode,
            err
        );
    }
}

/// The only `dac~` is fed by a refused message box alone: once the message box is neutralised the build refuses the
/// `dac~` (`no connected inlet`), an artefact of the neutralised box, which is not reported.
#[test]
fn a_box_fed_only_by_a_refused_message_box_is_an_artefact_and_not_reported() {
    let d = Dir::new("msgart");
    let patch = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 0.5 \\; pd-sub obj 10 10 f 2;\n\
                 #X obj 20 80 dac~;\n#N canvas 0 22 450 300 sub 0;\n#X restore 20 140 pd sub;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    d.write("pall_msgart.pd", patch);
    // The build with the message box (node 1) neutralised refuses the `dac~`: the refusal the rule hides.
    let ctx = inkwell::context::Context::create();
    let path = d.0.join("pall_msgart.pd").to_string_lossy().to_string();
    let o = match super::opts::parse(&[path.clone(), "-fcompat=libpd".to_string()], "x86_64") {
        Ok(super::opts::Parsed::Compile(o)) => o,
        _ => panic!("the options are refused"),
    };
    let req = super::request(&o, patch, o.compat);
    let lowering_text = compile::with_neutralised(&[NodeId::new(1)], || {
        match compile::build(&ctx, &req, |_, _| Ok::<(), ()>(())) {
            Err(Failure::Lower(e, _)) => Some(e),
            _ => None,
        }
    });
    let e = lowering_text.expect("the build without the message box is refused in the lowering");
    assert!(e.text().contains("no connected inlet"), "{}", e);
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_msgart.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert_eq!(
            err,
            format!(
                "{}#X msg 20 50 0.5 \\; pd-sub obj 10 10 f 2;\n             ^\n\
                 pall_msgart.pd:3:14: note: object 1 is [0.5 ; pd-sub obj 10 10 f 2] at canvas position (20, 50)\n\
                 1 error generated.\n",
                canvas_edit("pall_msgart.pd", 3, 1, "obj")
            ),
            "{}",
            mode
        );
    }
}

/// Two refused atom boxes (a `listbox` whose send name is no plain symbol, a receive feeding it): the first is
/// neutralised as an object box is, and both are reported.
#[test]
fn every_refused_atom_box_is_reported() {
    let d = Dir::new("atoms");
    d.write(
        "pall_atoms.pd",
        "#N canvas 0 0 400 300 12;\n#X obj 20 20 r pin;\n#X listbox 20 60 10 0 0 0 - - \\$1 0;\n\
         #X obj 220 20 osc~ 440;\n#X obj 220 60 dac~;\n#X obj 120 20 r pin2;\n\
         #X listbox 120 60 10 0 0 0 - - \\$1 0;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
    );
    let why = "a `listbox` whose send name is its receive name or is not a plain symbol, with a connection to a port \
               vanilla Pd does not give it (an outlet beside a send name, an inlet beside a receive name), or that \
               nothing feeds while its output is used, is not lowered by pdlang [class-not-lowered]\n";
    let first = format!("pall_atoms.pd:3:18: error: `listbox` (object 1): {why}");
    let second = format!("pall_atoms.pd:7:19: error: `listbox` (object 5): {why}");
    for mode in MODES {
        let (rc, err) = compile(
            &d,
            &[mode, "--host-receive=pin", "--host-receive=pin2"],
            "pall_atoms.pd",
        );
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            in_order(
                &err,
                &[
                    &first,
                    "pall_atoms.pd:3:18: note: object 1 is a `listbox` box at canvas position (20, 60)\n",
                    &second,
                    "pall_atoms.pd:7:19: note: object 5 is a `listbox` box at canvas position (120, 60)\n",
                    "2 warnings and 2 errors generated.\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
    }
}

/// Two sub-patches below one tick (`block~ 2`), each holding a transform Pd does not run below 4 points. Each refusal
/// is placed at its canvas's `block~` and names the transform: the listing neutralises the transform, not the
/// `block~` (which would turn the canvas into a plain one), so the first canvas's `block~` is not refused again and
/// the second canvas's refusal is the next one reported.
#[test]
fn a_block_refusal_neutralises_the_box_it_names_and_the_next_canvas_is_reported() {
    let d = Dir::new("blknames");
    d.write(
        "pall_blk.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#N canvas 0 22 450 300 sa 0;\n#X obj 20 20 inlet~;\n\
         #X obj 20 50 rfft~;\n#X obj 20 80 block~ 2;\n#X obj 20 110 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 3 0;\n#X restore 20 50 pd sa;\n#N canvas 0 22 450 300 sb 0;\n#X obj 20 20 inlet~;\n\
         #X obj 20 50 framp~;\n#X obj 20 80 block~ 2;\n#X obj 20 110 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 3 0;\n#X restore 20 80 pd sb;\n#X obj 20 110 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 3 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 1;\n",
    );
    let first = "pall_blk.pd:6:14: error: `block~` (object 2): a canvas below one tick (`block~ 2`) holds `rfft~` \
                 (object 1), which Pd does not run below 4 points (it posts `fft: minimum 4 points` and outputs \
                 zeros): not built [refused]\n";
    let second = "pall_blk.pd:14:14: error: `block~` (object 2): a canvas below one tick (`block~ 2`) holds `framp~` \
                  (object 1), which Pd does not run below 4 points (it posts `framp: minimum 4 points` and writes \
                  neither outlet): not built [refused]\n";
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_blk.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            in_order(
                &err,
                &[
                    first,
                    "pall_blk.pd:6:14: note: object 2 is [block~ 2] at canvas position (20, 80) in the sub-patch \
                     [pd sa]\n",
                    second,
                    "pall_blk.pd:14:14: note: object 2 is [block~ 2] at canvas position (20, 80) in the sub-patch \
                     [pd sb]\n",
                    "2 errors generated.\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
        assert_eq!(err.matches(": error: ").count(), 2, "{}: {}", mode, err);
    }
}

/// One sub-patch below one tick holding two transforms: the `block~` is refused for the first (`rfft~`), which is
/// neutralised, and then for the second (`framp~`), with the `block~` kept. Neutralising the `block~` would have
/// made the canvas a plain one, where both transforms build, and the second refusal would be lost.
#[test]
fn a_block_refused_for_two_boxes_is_reported_for_each() {
    let d = Dir::new("blktwo");
    d.write(
        "pall_blk2.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#N canvas 0 22 450 300 sa 0;\n#X obj 20 20 inlet~;\n\
         #X obj 20 50 rfft~;\n#X obj 20 80 block~ 2;\n#X obj 20 110 outlet~;\n#X obj 120 50 framp~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 0 0 4 0;\n#X connect 4 0 3 0;\n\
         #X restore 20 50 pd sa;\n#X obj 20 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_blk2.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            in_order(
                &err,
                &[
                    "pall_blk2.pd:6:14: error: `block~` (object 2): a canvas below one tick (`block~ 2`) holds \
                     `rfft~` (object 1), which",
                    "pall_blk2.pd:6:14: error: `block~` (object 2): a canvas below one tick (`block~ 2`) holds \
                     `framp~` (object 4), which",
                    "2 errors generated.\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
    }
}

/// The `makefilename` (the highest node, in a sub-patch after a `[f]`) is refused first and neutralised; the send the
/// desugaring makes of the message box's `;` part is numbered past the neutralised box's index, so the `array get`'s
/// refusal names its writer as the message box, as the build of the patch without the `makefilename` does. That
/// refusal is the `array get`'s own (nothing neutralised feeds the message box) and is reported.
#[test]
fn a_later_refusal_naming_a_made_box_of_a_neutralised_boxs_number_is_reported() {
    let d = Dir::new("reuse");
    d.write(
        "pall_reuse.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 30 20 loadbang;\n#X obj 30 60 array get tbl;\n#X msg 230 60 \\; tbl 0 5;\n\
         #X obj 230 20 table tbl 8;\n#X obj 30 100 print got;\n#X obj 300 20 osc~ 100;\n#X obj 300 100 dac~;\n\
         #N canvas 0 50 450 300 x 0;\n#X obj 30 20 f;\n#X obj 30 60 makefilename %s %s;\n#X restore 130 160 pd x;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 4 0;\n#X connect 5 0 6 0;\n#X connect 5 0 6 1;\n",
    );
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_reuse.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            in_order(
                &err,
                &[
                    "pall_reuse.pd:11:14: error: `makefilename` (object 1): a `makefilename` whose format argument",
                    "pall_reuse.pd:3:14: error: `array` (object 1): `array get` over table `tbl`: `msg` (object 2) \
                     may write it (a second writer, `tabwrite~` / `tabsend~` / `soundfiler` / a message or `send` \
                     to the table, of a table written at run time is not built yet) is not lowered in libpd / \
                     pdlang mode [table-access]\n",
                    "2 errors generated.\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
    }
}

/// The message box of the second `;` send (the highest node) is refused first and neutralised; the send the
/// desugaring makes of the other message box's `;` part is numbered past it, so its refusal is not read as the
/// neutralised box's and is reported too.
#[test]
fn a_refusal_after_a_neutralised_highest_box_is_reported() {
    let d = Dir::new("reusestop");
    d.write(
        "pall_reuse_stop.pd",
        "#N canvas 0 50 450 300 12;\n#X obj 200 20 phasor~ 100;\n#X obj 200 60 tabread4~ tab1;\n\
         #X obj 200 100 dac~;\n#N canvas 0 50 450 250 (subpatch) 0;\n#X array tab1 67 float 3;\n\
         #X coords 0 1 67 -1 200 140 1;\n#X restore 30 200 graph;\n#X obj 30 20 loadbang;\n#X obj 30 50 t b b;\n\
         #X msg 30 90 \\; tab1 sinesum 63 1 0.5;\n#X msg 130 90 \\; tab1 sinesum 31 1 0.5;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n",
    );
    for mode in MODES {
        let (rc, err) = compile(&d, &[mode], "pall_reuse_stop.pd");
        assert_eq!(rc, EXIT_ERROR, "{}", mode);
        assert!(
            in_order(
                &err,
                &[
                    "pall_reuse_stop.pd:12:15: error: `msg` (object 7): a `sinesum` message sent to table `tab1` ",
                    "its size 31 is no power of two",
                    "pall_reuse_stop.pd:11:14: error: `msg` (object 6): a `sinesum` message sent to table `tab1` \
                     (Pd's garray method changes the table's points at message time) is not lowered in libpd / \
                     pdlang mode: its size 63 is no power of two, so Pd rounds it to 32 points and posts \
                     \"rounding to 32 points\" to the console [garray-method]\n",
                    "pall_reuse_stop.pd:11:14: note: object 6 is [; tab1 sinesum 63 1 0.5] at canvas position \
                     (30, 90)\n",
                    "2 errors generated.\n",
                ]
            )
            .is_some(),
            "{}: {}",
            mode,
            err
        );
    }
}
