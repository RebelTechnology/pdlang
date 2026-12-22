//! The public driver: `pdlang [options] <file.pd>` (docs/CLI.md).
//!
//! clang's conventions: `-c` (default) / `-S` / `-emit-llvm`, `-o`, `--target=`, `-march=`, `-O0..-O3`,
//! `-g`, `-MD` / `-MF`, `--help`, `--version`, errors as `file:line:col: error: message` on
//! standard error with exit 1, nothing printed on success, and no output file after a failure.
//!
//! The harness keeps its own commands (`render-emit-*`, `dev ...`, `main.rs`): they print the
//! parse dump and the IR, return rc 13 / 14 / 15 and are byte-stable on purpose. This module sits
//! beside them and shares the load -> build -> verify sequence and the object emit with them
//! (`pdlang_codegen::compile`).

#[cfg(test)]
mod allerrs_tests;
#[cfg(test)]
mod bangrx_tests;
pub(crate) mod codes;
#[cfg(test)]
mod codes_tests;
#[cfg(test)]
mod devroute_tests;
pub(crate) mod diag;
#[cfg(test)]
mod elsemsg_tests;
#[cfg(test)]
mod extrt_flag_tests;
mod header;
mod help;
#[cfg(test)]
mod help_tests;
#[cfg(test)]
mod irpipe_tests;
#[cfg(test)]
mod mllvm_tests;
#[cfg(test)]
mod msgdepth_tests;
pub(crate) mod opts;
#[cfg(test)]
mod rpass_tests;
pub(crate) mod soundfile;
#[cfg(test)]
pub(crate) mod tests;

use diag::{render_json, render_plain, render_text, Diagnostic, Where};
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, FileType, RelocMode, Target as LlvmTarget, TargetMachine, TargetTriple,
};
use inkwell::OptimizationLevel;
use opts::{Action, Options, Parsed, Target, WarnLevel};
use pdlang_codegen::compile::{self, Failure};
use pdlang_codegen::lower::{DEFAULT_MAX_SR, DEFAULT_MAX_SR_ARM};
use pdlang_codegen::{init_all_targets, midend};
use pdlang_control::control::warn::{self, Warning};
use pdlang_front::compat::{ClassModel, HostRules, RefusalText};
use pdlang_front::diag::{Diag, Severity};
use pdlang_front::ids::NodeId;
use pdlang_front::pdtree::{self, LoadError, LoadInfo, PdFile, Place};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Exit status of every failure of the driver (clang's).
pub(crate) const EXIT_ERROR: u8 = 1;

/// Run the driver on `args` (argv without the program name); returns the exit status.
pub(crate) fn run(args: &[String]) -> u8 {
    let so = std::io::stdout();
    let se = std::io::stderr();
    // Diagnostics wrap only on a terminal; a pipe or a file gets each message whole on its line.
    diag::set_wrap_width(diag::terminal_width(
        std::io::IsTerminal::is_terminal(&se),
        std::env::var("COLUMNS").ok().as_deref(),
    ));
    run_io(args, &mut so.lock(), &mut se.lock())
}

/// [`run`] with the two streams given (the unit tests read them).
pub(crate) fn run_io(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    run_io_as(args, out, err, false)
}

/// [`run_io`]; `child`: this process is the `-mllvm` compile's child ([`run_child`]), which sets the options.
fn run_io_as(args: &[String], out: &mut dyn Write, err: &mut dyn Write, child: bool) -> u8 {
    init_all_targets();
    let host = TargetMachine::get_default_triple()
        .as_str()
        .to_string_lossy()
        .to_string();
    match opts::parse(args, &host) {
        Ok(Parsed::Help) => {
            let _ = out.write_all(opts::HELP.as_bytes());
            0
        }
        Ok(Parsed::HelpAll) => {
            let _ = out.write_all(opts::HELP_ALL.as_bytes());
            0
        }
        Ok(Parsed::Version) => {
            let _ = writeln!(out, "{}", version_line());
            0
        }
        Ok(Parsed::PrintPipeline(level)) => {
            // `0` runs no pipeline: an empty line.
            let _ = writeln!(out, "{}", midend::pipeline(level).unwrap_or(""));
            0
        }
        Ok(Parsed::Compile(o)) if !o.llvm_options().is_empty() && !child => {
            compile_in_child(args, &o, out, err)
        }
        // The libraries of the `--ext-path` descriptors decide whether a bare `args` or `default` box is ELSE's (the
        // loader's `pdtree::elseargs`, `pdtree::elsedefault`).
        Ok(Parsed::Compile(o)) => {
            if child {
                if let Err(e) = compile::set_llvm_options(&o.llvm_options()) {
                    plain_error(err, &e);
                    return EXIT_ERROR;
                }
            }
            pdtree::elseargs::with_ext_libraries(
                pdtree::elseargs::ext_libraries(&o.ext_path),
                || compile(&o, &host, out, err),
            )
        }
        Err(e) => usage_error(err, &e),
    }
}

/// Print a command-line error and its notes; returns [`EXIT_ERROR`].
fn usage_error(err: &mut dyn Write, e: &opts::UsageError) -> u8 {
    plain_error(err, &e.message);
    for n in &e.notes {
        for l in render_plain("note", n) {
            let _ = writeln!(err, "{}", l);
        }
    }
    EXIT_ERROR
}

/// Written on standard error by [`llvm_options_child`] after it parsed each option of [`llvm_groups`], so the
/// text LLVM wrote about each is known.
const LLVM_PARSED_MARK: &str = "\u{1e}pdlang: llvm option parsed";

/// Written on standard output by [`llvm_options_child`] before LLVM's list of its options.
const LLVM_LIST_MARK: &str = "\u{1e}pdlang: llvm options";

/// A compile with LLVM options (`o`'s [`Options::llvm_options`], of the driver's `args`: the `-mllvm` values and
/// the `-Rpass*` flags' options): LLVM keeps an option it parsed for the rest of the process and has no way to set
/// one back to its default, so the compile runs in a child process of the running `pdlang` ([`run_child`]) and this
/// process's LLVM is left as it was. The options are first checked in another child ([`llvm_options_child`],
/// [`check_llvm_options`]): LLVM's option parser (as the C API calls it) ignores an option it does not know without
/// a word, so pdlang checks each name against LLVM's own list, and refuses one LLVM wrote an error about (a bad
/// value); a `-Rpass*` regex LLVM cannot compile is refused as clang refuses it ([`remark_pattern_error`]). The
/// children's standard output and error are passed on whole once each ends, the compile's exit status returned.
fn compile_in_child(args: &[String], o: &Options, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let llvm = o.llvm_options();
    let mut check = vec!["dev".to_string(), "llvm-options".to_string()];
    check.extend(llvm.iter().cloned());
    let r = match child_output(&check) {
        Ok(r) => r,
        Err(e) => {
            plain_error(err, &format!("cannot run pdlang's child process: {}", e));
            return EXIT_ERROR;
        }
    };
    if let Some(e) = remark_pattern_error(o, &r) {
        return usage_error(err, &e);
    }
    match check_llvm_options(&llvm, &r) {
        LlvmCheck::Pass => {}
        LlvmCheck::Exited => {
            // `-mllvm -help`, `-mllvm -version`: LLVM printed and ended the process, as in clang.
            let _ = out.write_all(&r.stdout);
            let e =
                String::from_utf8_lossy(&r.stderr).replace(&format!("{}\n", LLVM_PARSED_MARK), "");
            let _ = err.write_all(e.as_bytes());
            return r.status.code().map_or(EXIT_ERROR, |c| c as u8);
        }
        LlvmCheck::Refused(e) => return usage_error(err, &e),
    }
    let width = diag::terminal_width(
        std::io::IsTerminal::is_terminal(&std::io::stderr()),
        std::env::var("COLUMNS").ok().as_deref(),
    );
    let mut a = vec![
        "dev".to_string(),
        "mllvm-compile".to_string(),
        width.unwrap_or(0).to_string(),
    ];
    a.extend(args.iter().cloned());
    let r = match child_output(&a) {
        Ok(r) => r,
        Err(e) => {
            plain_error(err, &format!("cannot run pdlang's child process: {}", e));
            return EXIT_ERROR;
        }
    };
    let _ = out.write_all(&r.stdout);
    let _ = err.write_all(&r.stderr);
    match r.status.code() {
        Some(c) => c as u8,
        None => {
            plain_error(err, "the compile's child process was killed by a signal");
            EXIT_ERROR
        }
    }
}

/// Run the running executable (`pdlang`) on `args`, its standard input empty: its exit status and what it wrote.
#[cfg(not(test))]
fn child_output(args: &[String]) -> std::io::Result<std::process::Output> {
    std::process::Command::new(std::env::current_exe()?)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
}

#[cfg(test)]
use mllvm_tests::child_output;

/// `pdlang dev mllvm-compile <width> <args>...`: the driver on `args` in the child process of a compile with
/// `-mllvm` options ([`compile_in_child`]), which sets them; `<width>` the parent's diagnostic wrap width (0: none).
pub(crate) fn run_child(args: &[String]) -> u8 {
    let Some((width, args)) = args.split_first() else {
        return EXIT_ERROR;
    };
    diag::set_wrap_width(width.parse::<usize>().ok().filter(|&w| w > 0));
    let so = std::io::stdout();
    let se = std::io::stderr();
    run_io_as(args, &mut so.lock(), &mut se.lock(), true)
}

/// `-mllvm` values (`args`) as LLVM reads them: each option with the words after it that do not start with `-`,
/// its value given apart (`-mllvm -unroll-count -mllvm 2`); a first word that does not start with `-` is alone.
fn llvm_groups(args: &[String]) -> Vec<&[String]> {
    let mut g = Vec::new();
    let mut start = 0;
    for i in 1..=args.len() {
        if i == args.len() || args[i].starts_with('-') {
            g.push(&args[start..i]);
            start = i;
        }
    }
    g
}

/// `pdlang dev llvm-options <option>...`: parse each of [`llvm_groups`] with LLVM's option parser, each followed by
/// [`LLVM_PARSED_MARK`] on standard error, then print [`LLVM_LIST_MARK`] and LLVM's list of every option it takes
/// (`-help-list-hidden`, which ends the process with status 0). An option that ends the process itself (`-help`)
/// leaves the mark and the list unwritten.
pub(crate) fn llvm_options_child(args: &[String]) -> u8 {
    let parse = |g: &[String]| -> bool {
        if compile::set_llvm_options(g).is_err() {
            return false;
        }
        compile::codegen_scope(true, || ());
        true
    };
    for g in llvm_groups(args) {
        if !parse(g) {
            return EXIT_ERROR;
        }
        let mut se = std::io::stderr();
        let _ = writeln!(se, "{}", LLVM_PARSED_MARK).and_then(|_| se.flush());
    }
    let mut so = std::io::stdout();
    let _ = writeln!(so, "{}", LLVM_LIST_MARK).and_then(|_| so.flush());
    parse(&["-help-list-hidden".to_string()]);
    0
}

/// What [`check_llvm_options`] found.
#[derive(Debug)]
enum LlvmCheck {
    /// Every option is LLVM's and was parsed without an error.
    Pass,
    /// An option ended the check's process before LLVM's list (`-help`, `-version`): its output is the answer.
    Exited,
    Refused(opts::UsageError),
}

/// Check the `-mllvm` values `args` against the output of [`llvm_options_child`] on them: each group of
/// [`llvm_groups`] is an option LLVM lists (`-name` or `--name`, `=value` or one value word after it when the
/// option takes a value), about which LLVM wrote nothing on standard error.
fn check_llvm_options(args: &[String], r: &std::process::Output) -> LlvmCheck {
    let stdout = String::from_utf8_lossy(&r.stdout);
    let stderr = String::from_utf8_lossy(&r.stderr);
    let list = stdout
        .split_once(&format!("{}\n", LLVM_LIST_MARK))
        .map(|(_, l)| l);
    let list = match (list, r.status.success()) {
        (Some(l), true) => l,
        (None, true) => return LlvmCheck::Exited,
        (_, false) => {
            return LlvmCheck::Refused(opts::UsageError {
                message: format!("cannot check the LLVM options '{}'", mllvm_text(args)),
                notes: stderr
                    .lines()
                    .filter(|l| *l != LLVM_PARSED_MARK && !l.trim().is_empty())
                    .map(str::to_string)
                    .collect(),
            })
        }
    };
    // Each listed option's name and whether it takes a value (`  --name=<uint>  - ...`); a choice of a value is
    // indented further (`    =name  - ...`).
    let mut names: BTreeMap<&str, bool> = BTreeMap::new();
    for l in list.lines() {
        if !l.starts_with("  -") {
            continue;
        }
        let tok = l
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_start_matches('-');
        match tok.find(['=', '<']) {
            Some(i) => names.insert(&tok[..i], true),
            None => names.insert(tok, false),
        };
    }
    let said: Vec<&str> = stderr.split(&format!("{}\n", LLVM_PARSED_MARK)).collect();
    let unknown = |v: &str, note: String| {
        LlvmCheck::Refused(opts::UsageError {
            message: format!("unknown argument: '-mllvm {}'", v),
            notes: vec![note],
        })
    };
    for (i, g) in llvm_groups(args).into_iter().enumerate() {
        let opt = &g[0];
        if !opt.starts_with('-') {
            return unknown(
                opt,
                format!("'{}' is not an LLVM option, which starts with '-'", opt),
            );
        }
        let (name, eq) = match opt.trim_start_matches('-').split_once('=') {
            Some((n, _)) => (n, true),
            None => (opt.trim_start_matches('-'), false),
        };
        let Some(&takes) = names.get(name) else {
            return unknown(
                opt,
                format!(
                    "LLVM has no option '-{}' ('-mllvm -help-list-hidden' lists the options it takes)",
                    name
                ),
            );
        };
        if g.len() > 1 && (eq || !takes || g.len() > 2) {
            let n = if eq || !takes { 1 } else { 2 };
            return unknown(
                &g[n],
                format!("'-mllvm {}' takes no further value", mllvm_text(&g[..n])),
            );
        }
        let text: Vec<String> = said
            .get(i)
            .copied()
            .unwrap_or("")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| format!("LLVM: {}", l.strip_prefix("pdlang: ").unwrap_or(l)))
            .collect();
        if !text.is_empty() {
            return LlvmCheck::Refused(opts::UsageError {
                message: format!("invalid LLVM option: '-mllvm {}'", mllvm_text(g)),
                notes: text,
            });
        }
    }
    LlvmCheck::Pass
}

/// The error of a `-Rpass*` flag of `o` whose regex LLVM could not compile, from the output of
/// [`llvm_options_child`] on [`Options::llvm_options`]: LLVM ends the process at the option (`LLVM ERROR: Invalid
/// regular expression '<regex>' in -pass-remarks: <why>`), after the marks of the options before it. The text is
/// clang's: `in pattern '-Rpass=<regex>': <why>`. `None` when the check failed at no `-Rpass*` flag's option.
fn remark_pattern_error(o: &Options, r: &std::process::Output) -> Option<opts::UsageError> {
    if r.status.success() {
        return None;
    }
    let stderr = String::from_utf8_lossy(&r.stderr);
    let parsed = stderr.lines().filter(|l| *l == LLVM_PARSED_MARK).count();
    let k = parsed.checked_sub(llvm_groups(&o.llvm_args).len())?;
    let (flag, _) = o.remark_options().into_iter().nth(k)?;
    let why = stderr.lines().find_map(|l| {
        let rest = l.strip_prefix("LLVM ERROR: Invalid regular expression '")?;
        let i = rest.rfind("' in -pass-remarks")?;
        rest[i..].split_once(": ").map(|(_, w)| w.to_string())
    })?;
    Some(opts::UsageError {
        message: format!("in pattern '{}': {}", flag, why),
        notes: Vec::new(),
    })
}

/// `args` as given on the command line, each after its `-mllvm` but the first.
fn mllvm_text(args: &[String]) -> String {
    args.join(" -mllvm ")
}

/// The `--version` line: `pdlang version <version> (<commit>)`, the commit's first 12 hex digits and `, dirty`
/// when the tree had uncommitted changes, or `(unknown commit)` when the build knew none (build.rs).
pub(crate) fn version_line() -> String {
    version_text(env!("CARGO_PKG_VERSION"), env!("PDLANG_BUILD_COMMIT"))
}

/// [`version_line`] for a version and a commit text (empty: no commit known).
pub(crate) fn version_text(version: &str, commit: &str) -> String {
    if commit.is_empty() {
        format!("pdlang version {} (unknown commit)", version)
    } else {
        format!("pdlang version {} ({})", version, commit)
    }
}

/// Print a command-line level error (`pdlang: error: ...`), one line (wrapped on a terminal).
fn plain_error(err: &mut dyn Write, message: &str) {
    for l in render_plain("error", message) {
        let _ = writeln!(err, "{}", l);
    }
}

/// The extension of the default output.
fn default_ext(o: &Options) -> &'static str {
    match (o.action, o.emit_llvm) {
        (Action::Object, false) => "o",
        (Action::Object, true) => "bc",
        (Action::Assembly, false) => "s",
        (Action::Assembly, true) => "ll",
    }
}

/// The input's name without directory and `.pd`.
fn input_stem(input: &str) -> String {
    Path::new(input)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "a".to_string())
}

/// `path` with its extension replaced by `ext` (appended when it has none).
fn with_ext(path: &str, ext: &str) -> String {
    Path::new(path)
        .with_extension(ext)
        .to_string_lossy()
        .to_string()
}

/// Where the outputs go.
struct Paths {
    /// `None` = standard output.
    main: Option<String>,
    depfile: Option<String>,
    header: Option<String>,
}

fn paths(o: &Options) -> Paths {
    let default_main = format!("{}.{}", input_stem(&o.input), default_ext(o));
    let main = match o.output.as_deref() {
        Some("-") => None,
        Some(p) => Some(p.to_string()),
        None => Some(default_main.clone()),
    };
    let base = main.clone().unwrap_or(default_main);
    Paths {
        depfile: o.depfile.then(|| {
            o.depfile_path
                .clone()
                .unwrap_or_else(|| with_ext(&base, "d"))
        }),
        header: o
            .emit_header
            .as_ref()
            .map(|h| h.clone().unwrap_or_else(|| with_ext(&base, "h"))),
        main,
    }
}

/// An output written next to its destination and renamed into place only when every output of the
/// compile succeeded, so a failure leaves nothing behind (and an old output stays as it was).
struct Staged {
    tmp: PathBuf,
    dest: PathBuf,
}

fn stage(dest: &str, role: &str) -> Staged {
    let d = PathBuf::from(dest);
    let name = d
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "out".to_string());
    let tmp = d.with_file_name(format!(
        ".{}.{}.pdlang-tmp-{}",
        name,
        role,
        std::process::id()
    ));
    Staged { tmp, dest: d }
}

fn discard(staged: &[Staged]) {
    for s in staged {
        let _ = std::fs::remove_file(&s.tmp);
    }
}

fn commit(staged: &[Staged]) -> Result<(), String> {
    for s in staged {
        std::fs::rename(&s.tmp, &s.dest)
            .map_err(|e| format!("cannot write '{}': {}", s.dest.display(), e))?;
    }
    Ok(())
}

/// Print the diagnostics (text or JSON) on `err`; in text, then clang's count of them and of the command-line
/// warnings `cl` already printed (severity, name), [`diag::summary`].
fn report(ds: &[Diagnostic], cl: &[(&str, &str)], json: bool, err: &mut dyn Write) {
    if json {
        let _ = writeln!(err, "{}", render_json(ds));
    } else {
        for d in ds {
            for l in render_text(d) {
                let _ = writeln!(err, "{}", l);
            }
        }
        let mut counts: Vec<(&str, &str)> = cl.to_vec();
        counts.extend(ds.iter().map(|d| (d.severity, d.code)));
        for l in diag::summary(&counts) {
            let _ = writeln!(err, "{}", l);
        }
    }
}

/// The compile of `text` that `o` asks for, in mode `compat`.
fn request<'a>(
    o: &'a Options,
    text: &'a str,
    compat: pdlang_front::pdparse::CompatMode,
) -> compile::Request<'a> {
    compile::Request {
        path: &o.input,
        text,
        compat,
        random_seeds: o.random_seeds.clone(),
        noise_seeds: o.noise_seeds.as_deref(),
        max_sr: o.max_sample_rate.unwrap_or(match o.target {
            Target::Arm => DEFAULT_MAX_SR_ARM,
            _ => DEFAULT_MAX_SR,
        }),
        abi: compile::Abi::Ctx,
        include: &o.include,
        finite_math_only: o.finite_math_only(),
        math_host: o.math_host,
        precision: o.precision(),
        sym_prefix: &o.sym_prefix,
        text_line_cap: o.text_line_cap,
        max_pending_messages: o.max_pending_messages,
        host_atoms: o.host_atoms,
        // The public driver exposes only the receives the user names (`--host-receive`), all with `--host-receive-all`.
        host_receives: (!o.host_receive_all).then_some(o.host_receives.as_slice()),
        host_block_multiple: o.host_block_multiple,
    }
}

/// What one build of the patch gave: its result, the warnings of the load and the lowering, and what the loader read
/// to place a diagnostic.
struct Attempt<'ctx> {
    #[allow(clippy::type_complexity)]
    built: Result<(Module<'ctx>, LoadInfo), Failure<Vec<Diagnostic>>>,
    lowering_warnings: Vec<Warning>,
    /// The load's warnings (a dropped `#X connect`).
    load_warnings: Vec<Warning>,
    /// The `dropped-unknown-class` warnings of the check (an unconnected box of an unknown class), each with that
    /// class.
    dropped_unknown: Vec<(String, Diagnostic)>,
    /// The abstraction instances the loader expanded (none: the lowering's node numbers may be root ordinals).
    instances: usize,
    /// The box of each node, wherever it is (sub-patches, abstractions).
    places: BTreeMap<NodeId, Place>,
}

/// Build `req` (its mode `req.compat`) with the nodes `gone` neutralised ([`compile::with_neutralised`]): load, the
/// check between the load and the lowering (unknown classes, signals into control inlets), the lowering and the verify;
/// nothing is emitted.
fn attempt<'ctx>(
    ctx: &'ctx Context,
    o: &Options,
    req: &compile::Request,
    tree: &PdFile,
    embed: &Option<compile::Embed>,
    gone: &[NodeId],
) -> Attempt<'ctx> {
    let mut load_warnings: Vec<Warning> = Vec::new();
    let mut instances = 0;
    let mut places = BTreeMap::new();
    let mut dropped_unknown: Vec<(String, Diagnostic)> = Vec::new();
    let pd = req.compat.rules().class_model() == ClassModel::Pd;
    let check = |_: &pdlang_front::pdparse::Patch, info: &LoadInfo| {
        load_warnings = info.warnings.clone();
        instances = info.instances;
        places = info.places.clone();
        let user = user_classes(info);
        let ext = if pd {
            pdlang_control::control::ext_class_names()
        } else {
            Vec::new()
        };
        let (dropped, refused): (Vec<_>, Vec<_>) =
            class_diagnostics(&o.input, tree, &user, &ext, pd)
                .into_iter()
                .partition(|(_, d)| d.severity == "warning");
        dropped_unknown = dropped;
        let mut refused: Vec<Diagnostic> = refused.into_iter().map(|(_, d)| d).collect();
        refused.extend(signal_diagnostics(&o.input, tree, &user));
        if refused.is_empty() {
            Ok(())
        } else {
            Err(refused)
        }
    };
    // The object's target and CPU (`--target`, `-mcpu=`) decide the forms that pay only with a float min / max
    // instruction (`compile::has_float_min_max`).
    let min_max = compile::has_float_min_max(compile_target(o.target), o.cpu.as_deref());
    // And the pd modes' phase step with a double add (`compile::has_double_fpu`).
    let double = compile::has_double_fpu(compile_target(o.target), o.cpu.as_deref());
    // `build`'s own `result_large_err` allowance, for the closures that forward its result.
    #[allow(clippy::result_large_err)]
    let (built, lowering_warnings) = compile::with_neutralised(gone, || {
        compile::with_float_min_max(min_max, || {
            compile::with_double_fpu(double, || {
                compile::with_embed(embed.clone(), || {
                    compile::with_ext_path(&o.ext_path, || {
                        // The host ABI's sizes (`--max-host-pending`, ...) are the build's thread setting, as `--host-atoms`
                        // is.
                        pdlang_control::control::with_host_opts(o.host_opts.clone(), || {
                            // So is the pd modes' limit on nested outlet calls (`--max-message-depth`, its default
                            // by the target). The module is lowered with the target's data layout
                            // (`compile::with_target`).
                            pdlang_control::control::with_max_message_depth(
                                o.max_message_depth(),
                                || {
                                    compile::with_target(compile_target(o.target), || {
                                        compile::build_warned(ctx, req, check)
                                    })
                                },
                            )
                        })
                    })
                })
            })
        })
    });
    Attempt {
        built,
        lowering_warnings,
        load_warnings,
        dropped_unknown,
        instances,
        places,
    }
}

/// A lowering refusal `e` of `req` as the diagnostic the driver prints: the run-time queue's cause first when the
/// static route's refusal names none ([`diag::from_lowering_queue`]), and where an unknown descriptor was looked for.
/// Call it in the [`compile::with_neutralised`] scope of the build that refused, so the queue's verdict is of the
/// same patch.
fn lowering_diagnostic(o: &Options, req: &compile::Request, e: &Diag, w: &Where) -> Diagnostic {
    // A static-route refusal of a run-time input that names no cause of the queue's: ask the queue (only after a
    // refusal, so a compile that succeeds never pays for it).
    let cause = if diag::wants_queue_cause(e) {
        queue_refusal(req, &o.host_opts)
    } else {
        None
    };
    let mut d = diag::from_lowering_queue(e, cause.as_ref(), w);
    // An edit to the patch that removes the refusal, where there is an obvious one.
    let refusals: Vec<&Diag> = std::iter::once(e).chain(cause.as_ref()).collect();
    // The helps are for object boxes (a message or atom box's place only names it in the text).
    let objs = diag::object_places(w);
    let wo = Where {
        places: &objs,
        ..*w
    };
    let more = help::lowering_help(&refusals, &d, &wo, || {
        pdtree::load_patch_file_include(req.path, req.text, req.compat, req.include)
            .ok()
            .map(|(p, _)| p)
    });
    d.help.extend(more);
    // A class with no descriptor: say where the descriptors were looked for.
    if d.code == "unsupported-class" && !o.ext_path.is_empty() {
        let cls = d.message.split('\'').nth(1).unwrap_or_default().to_string();
        d = d.note(
            if req.compat.rules().refusal_text() == RefusalText::PdMode {
                format!(
                    "no '{}.desc' in the --ext-path directories ({})",
                    cls,
                    o.ext_path.join(", ")
                )
            } else {
                "--ext-path is read in libpd and pdlang mode only: hvcc mode lowers no C external"
                    .to_string()
            },
        );
    }
    d
}

/// The `id`s of the refusals that say a box has no input (`lower/build.rs`' `dac~`, `lower/filters.rs`' binop): after
/// a box was neutralised, its wire may be the one missing (`harness/blockers.py`'s `art?:no-input`).
const NO_INPUT: [&str; 2] = ["DAC_NO_INLET", "NO_SIGNAL_ON_INLET"];

/// The `id` of the refusal that says a `delwrite~`'s table has no reader (`lower/delay.rs` `build_unread`), and the
/// classes that read a delay line by its first argument: once every reader of the table was neutralised, the writer
/// is refused for their absence alone.
const UNREAD: &str = "DELWRITE_UNREAD";
const DELAY_READERS: [&str; 3] = ["delread~", "delread4~", "vd~"];

/// Whether `e` says a `delwrite~`'s table has no reader ([`UNREAD`]) and one of the boxes `gone` read that table
/// ([`Diag::table`]).
fn readers_gone(e: &Diag, gone: &[NodeId], patch: &pdlang_front::pdparse::Patch) -> bool {
    let Some(table) = e.table().filter(|_| e.is(UNREAD)) else {
        return false;
    };
    patch.nodes.iter().any(|b| {
        gone.contains(&b.index)
            && DELAY_READERS.contains(&b.name.as_str())
            && matches!(b.args.first(), Some(pdlang_front::pdparse::Arg::Sym(s)) if s == table)
    })
}

/// The classes that set the block size of their canvas: neutralising one runs its region at the parent's block size.
const REBLOCK: [&str; 2] = ["block~", "switch~"];

/// The node to neutralise for the refusal `d` (`e` its lowering refusal) once it is reported: the box it is placed at,
/// or, when that is a `block~` / `switch~`, the first placed object box not yet neutralised of the refusal's own box
/// (a static refusal reported as its queue cause, the queue's refusal of the `switch~`) and the other boxes it names
/// ([`Diag::names`]):
/// the cause, as neutralising the `block~` would turn its region into a plain canvas (`harness/blockers.py`'s
/// `cause_first`). `None` when the refusal is placed at no box.
fn neutralise_target(d: &Diagnostic, e: &Diag, w: &Where, gone: &[NodeId]) -> Option<usize> {
    let n = d.node?;
    let class = w
        .places
        .get(&NodeId::from_untyped(n))
        .map(|p| p.class.as_str());
    if class.is_some_and(|c| REBLOCK.contains(&c)) {
        if let Some(m) = e
            .node
            .into_iter()
            .chain(e.names().iter().copied())
            .find(|&m| {
                m != NodeId::from_untyped(n)
                    && !gone.contains(&m)
                    && diag::is_object_box(w, m.untyped())
            })
        {
            return Some(m.untyped());
        }
    }
    Some(n)
}

/// The canvas of node `n` (its index / `SUB_BASE`) and the canvases above it that `patch`'s canvas trees record.
fn canvas_chain(patch: &pdlang_front::pdparse::Patch, n: NodeId) -> Vec<usize> {
    let mut c = n.canvas();
    let mut out = vec![c];
    while let Some(&(parent, _)) = patch.canvases.get(&c).or_else(|| patch.hv_tree.get(&c)) {
        if parent == c || out.contains(&parent) {
            break;
        }
        out.push(parent);
        c = parent;
    }
    out
}

/// Whether box `n` is in or below the canvas of box `g`: `g`'s canvas is on `n`'s chain ([`canvas_chain`]), or both
/// are boxes of one file and abstraction instance and `g`'s sub-patch path starts `n`'s (two sub-patches of one name
/// are not told apart: the answer may be yes for a box of the other one).
fn below(patch: &pdlang_front::pdparse::Patch, w: &Where, n: usize, g: NodeId) -> bool {
    if canvas_chain(patch, NodeId::from_untyped(n)).contains(&g.canvas()) {
        return true;
    }
    match (w.places.get(&NodeId::from_untyped(n)), w.places.get(&g)) {
        (Some(pn), Some(pg)) => {
            pn.file == pg.file
                && pn.instances == pg.instances
                && pn.canvas_path.starts_with(&pg.canvas_path)
        }
        _ => false,
    }
}

/// Whether the later refusal `e` of box `n` may be an artefact of the boxes `gone` already neutralised in the
/// loaded `patch` (`harness/blockers.py`'s `art?` labels): the box has an input edge from a neutralised box, the text
/// says the box has no input, the box is in or below a canvas whose `block~` / `switch~` was neutralised, or the text
/// says a `delwrite~`'s table has no reader and a neutralised box read it ([`readers_gone`]). The rule may hide a real
/// refusal, never invent one. The node numbers of the text are not read: a neutralised box is dropped before the
/// lowering, so a later text names its number only when a box the desugaring made took it (made boxes are numbered
/// from the highest left), not the neutralised box.
fn artefact(
    e: &Diag,
    n: usize,
    gone: &[NodeId],
    patch: &pdlang_front::pdparse::Patch,
    w: &Where,
) -> bool {
    let fed = patch
        .edges
        .iter()
        .any(|e| e.dst_node == NodeId::from_untyped(n) && gone.contains(&e.src_node));
    let no_input = e.is_any(&NO_INPUT);
    let blk_off = gone.iter().any(|&g| {
        w.places
            .get(&g)
            .is_some_and(|p| REBLOCK.contains(&p.class.as_str()))
            && below(patch, w, n, g)
    });
    fed || no_input || blk_off || readers_gone(e, gone, patch)
}

/// The refusals after the first lowering refusal in `ds`: build the patch again with every refused box neutralised
/// ([`compile::with_neutralised`]) and add each later lowering refusal that is placed at a box, until the build gets
/// past the lowering, a refusal is placed at no box or at a box already neutralised, or a refusal of another stage
/// (the load, the check, the verify). A refusal that may be an artefact of the neutralised boxes ([`artefact`]), or
/// that is of the box a reported queue cause names as the static refusal it reached the queue through
/// ([`Diagnostic::trigger`]), is neutralised too and not reported. At `-ferror-limit=<n>` errors one more refusal is
/// not reported: clang's fatal error ([`diag::too_many_errors`]) is, and the builds stop. `first` is the lowering
/// refusal of the last diagnostic of `ds`, the first refusal.
fn more_refusals(
    o: &Options,
    req: &compile::Request,
    tree: &PdFile,
    embed: &Option<compile::Embed>,
    w: &Where,
    first: &Diag,
    ds: &mut Vec<Diagnostic>,
) {
    let Some(n) = ds.last().and_then(|d| neutralise_target(d, first, w, &[])) else {
        return;
    };
    let mut gone: Vec<NodeId> = vec![NodeId::from_untyped(n)];
    // The boxes of the static refusals a reported queue cause names in its note: a later refusal of one of them is
    // that note's again (its queue cause is gone), an artefact.
    let mut triggers: Vec<usize> = ds.last().and_then(|d| d.trigger).into_iter().collect();
    let Ok((patch, _)) =
        pdtree::load_patch_file_include(req.path, req.text, req.compat, req.include)
    else {
        return;
    };
    let mut errors = ds.iter().filter(|d| d.severity == "error").count();
    loop {
        let ctx = Context::create();
        let a = attempt(&ctx, o, req, tree, embed, &gone);
        let e = match a.built {
            Err(Failure::Lower(e, _)) => e,
            _ => return,
        };
        let d = compile::with_neutralised(&gone, || lowering_diagnostic(o, req, &e, w));
        let Some(n) = neutralise_target(&d, &e, w, &gone) else {
            return;
        };
        if gone.contains(&NodeId::from_untyped(n))
            || d.node
                .is_some_and(|m| gone.contains(&NodeId::from_untyped(m)))
        {
            return;
        }
        let placed = d.node.unwrap_or(n);
        let art = triggers.contains(&placed) || artefact(&e, placed, &gone, &patch, w);
        gone.push(NodeId::from_untyped(n));
        triggers.extend(d.trigger);
        if art {
            continue;
        }
        if o.error_limit > 0 && errors >= o.error_limit {
            ds.push(diag::too_many_errors());
            return;
        }
        ds.push(d);
        errors += 1;
    }
}

/// The modes other than `o`'s that build the patch `text` as it is (nothing neutralised; lowering and verify, no
/// emit), in `-fcompat=` order; a mode an option of `o` is refused with (`-fhost-gui`, `-fprecision=double` in hvcc
/// mode) is not tried.
fn modes_that_build(
    o: &Options,
    text: &str,
    tree: &PdFile,
    embed: &Option<compile::Embed>,
) -> Vec<&'static str> {
    use pdlang_front::pdparse::{CompatMode, Precision};
    let modes = [
        (CompatMode::Hvcc, "hvcc"),
        (CompatMode::Libpd, "libpd"),
        (CompatMode::Pdlang, "pdlang"),
    ];
    let tried: Vec<(CompatMode, &'static str)> = modes
        .into_iter()
        .filter(|(m, _)| *m != o.compat)
        .filter(|(m, _)| {
            !(m.rules().host_rules() == HostRules::Hvcc
                && (o.host_opts.host_gui || o.precision_flag == Some(Precision::Double)))
        })
        .collect();
    // Does mode `m` build the patch? (The module borrows `ctx`: the result is read before `ctx` goes.)
    let builds = |m: CompatMode| {
        let ctx = Context::create();
        let ok = pdtree::elseargs::with_ext_libraries(
            pdtree::elseargs::ext_libraries(&o.ext_path),
            || {
                attempt(&ctx, o, &request(o, text, m), tree, embed, &[])
                    .built
                    .is_ok()
            },
        );
        ok
    };
    // The modes build at once, each on a thread of the command thread's stack (a large patch's pd-mode build takes
    // seconds); every setting of the compile is the thread's own, set again by `attempt`. A thread that cannot be
    // made builds on this one.
    let ok: Vec<bool> = std::thread::scope(|s| {
        let handles: Vec<_> = tried
            .iter()
            .map(|&(m, _)| {
                std::thread::Builder::new()
                    .stack_size(crate::MAIN_STACK_BYTES)
                    .spawn_scoped(s, move || builds(m))
                    .map_err(|_| m)
            })
            .collect();
        handles
            .into_iter()
            .map(|h| match h {
                Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                Err(m) => builds(m),
            })
            .collect()
    });
    tried
        .into_iter()
        .zip(ok)
        .filter(|(_, ok)| *ok)
        .map(|((_, name), _)| name)
        .collect()
}

/// Report a refused compile: the diagnostics `ds` (the refusals from `from` on) cut at `-ferror-limit=` with clang's
/// fatal error, the `help:` lines naming an edit to the patch on the check's refusals ([`help::check_help`]; a lowering
/// refusal's are added where it is made, [`lowering_diagnostic`]), and on the first error a `help:` line naming the
/// other modes that build the patch and one when `--host-receive-all` builds it ([`help::host_receive_help`]).
#[allow(clippy::too_many_arguments)]
fn refused_report(
    o: &Options,
    text: &str,
    tree: &PdFile,
    embed: &Option<compile::Embed>,
    mut ds: Vec<Diagnostic>,
    from: usize,
    cl: &[(&str, &str)],
    err: &mut dyn Write,
) {
    if o.error_limit > 0 {
        let mut errors = ds[..from].iter().filter(|d| d.severity == "error").count();
        let mut cut = None;
        for (i, d) in ds.iter().enumerate().skip(from) {
            if d.severity == "error" {
                if errors >= o.error_limit {
                    cut = Some(i);
                    break;
                }
                errors += 1;
            }
        }
        if let Some(i) = cut {
            ds.truncate(i);
            ds.push(diag::too_many_errors());
        }
    }
    for d in ds.iter_mut().skip(from) {
        let more = help::check_help(d, o.compat);
        d.help.extend(more);
    }
    let modes = modes_that_build(o, text, tree, embed);
    if !modes.is_empty() {
        let names: Vec<String> = modes.iter().map(|m| format!("-fcompat={}", m)).collect();
        if let Some(d) = ds.iter_mut().find(|d| d.severity == "error") {
            d.help
                .push(format!("this patch builds with {}", names.join(" or ")));
        }
    }
    // The same mode with every plain receive a host entry (`--host-receive-all`).
    let all = help::host_receive_help(&ds, o.host_receive_all, || {
        let mut oa = o.clone();
        oa.host_receive_all = true;
        let ctx = Context::create();
        let ok = attempt(&ctx, &oa, &request(&oa, text, oa.compat), tree, embed, &[])
            .built
            .is_ok();
        ok
    });
    if let Some(h) = all {
        if let Some(d) = ds.iter_mut().find(|d| d.severity == "error") {
            d.help.push(h);
        }
    }
    report(&ds, cl, o.diag_json, err);
}

/// The normalized triple of `target`: the host's for the native target.
fn triple_of(target: Target) -> TargetTriple {
    match target {
        Target::Native => TargetMachine::get_default_triple(),
        Target::Wasm => {
            TargetMachine::normalize_triple(&TargetTriple::create("wasm32-unknown-unknown"))
        }
        Target::Arm => {
            TargetMachine::normalize_triple(&TargetTriple::create(pdlang_codegen::ARM_TRIPLE))
        }
    }
}

/// The TargetMachine `emit_*_object` use for `target`, with the module stamped for it and the
/// mid-end run at `opt` and the sample-loop unroll `unroll` (`-fsample-unroll=`,
/// [`midend::run_unroll`]; for the outputs `lib.rs` has no function for: assembly, bitcode, textual
/// IR, and the thumbv7em object). `cpu` is the native target's `-march=<cpu>` or the thumbv7em
/// target's `-mcpu=<cpu>` ([`Options::cpu`]). Call it once per module:
/// the pipeline changes the module.
fn stamp(
    module: &Module,
    target: Target,
    cpu: Option<&str>,
    opt: u8,
    unroll: u8,
) -> Result<TargetMachine, String> {
    let tm = target_machine(module, target, cpu)?;
    midend::run_unroll(module, &tm, opt, unroll)?;
    Ok(tm)
}

/// The TargetMachine [`stamp`] uses for `target` and `cpu`, with `module` stamped for it (its
/// triple and data layout); nothing else changes the module.
fn target_machine(
    module: &Module,
    target: Target,
    cpu: Option<&str>,
) -> Result<TargetMachine, String> {
    let triple = triple_of(target);
    let (cpu, features, level, reloc) = match target {
        Target::Native => {
            let (cpu, features) = pdlang_codegen::native_cpu_features(cpu);
            (cpu, features, OptimizationLevel::Aggressive, RelocMode::PIC)
        }
        Target::Wasm => (
            "generic".to_string(),
            String::new(),
            OptimizationLevel::Default,
            RelocMode::Static,
        ),
        Target::Arm => {
            let (cpu, features) = pdlang_codegen::arm_cpu_features(cpu)
                .ok_or_else(|| format!("unknown target CPU '{}'", cpu.unwrap_or_default()))?;
            (
                cpu.to_string(),
                features.to_string(),
                OptimizationLevel::Default,
                RelocMode::Static,
            )
        }
    };
    let t = LlvmTarget::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = t
        .create_target_machine(&triple, &cpu, &features, level, reloc, CodeModel::Default)
        .ok_or_else(|| "could not create the target machine".to_string())?;
    module.set_triple(&triple);
    module.set_data_layout(&tm.get_target_data().get_data_layout());
    Ok(tm)
}

/// The module `-emit-llvm` writes, as clang writes it: stamped for the target and run through the
/// mid-end pipeline at the `-O` level and `-fsample-unroll=` ([`stamp`]), and no code generator run,
/// so the text is the pipeline's output (the code generator's own IR passes, x86-64 loop strength
/// reduction and CodeGenPrepare among them, would rewrite the module in place). With `-Xclang
/// -disable-llvm-passes` it is the module as the pipeline receives it ([`midend::prepare`]), no
/// pipeline run. `opt -passes='<-print-pipeline-passes>'` on the second reproduces the first
/// (docs/CLI.md, "Reproducing the mid-end with opt").
fn ir_for_output(o: &Options, module: &Module) -> Result<(), String> {
    let (cpu, opt, unroll) = (o.cpu.as_deref(), o.opt_level(), o.sample_unroll());
    if o.disable_llvm_passes {
        let tm = target_machine(module, o.target, cpu)?;
        midend::prepare(module, &tm, opt, unroll).map(|_| ())
    } else {
        stamp(module, o.target, cpu, opt, unroll).map(|_| ())
    }
}

/// A make rule: `target: input deps...`, spaces escaped.
fn depfile_text(target: &str, input: &str, deps: &[String]) -> String {
    let esc = |s: &str| s.replace(' ', "\\ ");
    let mut line = format!("{}: {}", esc(target), esc(input));
    for d in deps {
        if d != input {
            line.push(' ');
            line.push_str(&esc(d));
        }
    }
    line.push('\n');
    line
}

/// A failed load (`compile::build`'s `Failure::Load`) as positioned diagnostics; `tree` gives the
/// positions.
fn load_failure(o: &Options, tree: &PdFile, e: LoadError) -> Vec<Diagnostic> {
    match e {
        LoadError::Parse(e) => vec![parse_failure(&o.input, tree, e.record, &e.reason)],
        LoadError::Refused(ds) => ds.iter().map(|d| refusal(&o.input, tree, d)).collect(),
    }
}

/// The library's target for the driver's `--target`.
fn compile_target(t: Target) -> compile::Target {
    match t {
        Target::Native => compile::Target::Native,
        Target::Wasm => compile::Target::Wasm,
        Target::Arm => compile::Target::Arm,
    }
}

/// A `ParseError` (record number, reason) as a positioned diagnostic.
fn parse_failure(file: &str, tree: &PdFile, record: usize, reason: &str) -> Diagnostic {
    let rec = record.checked_sub(1).and_then(|i| tree.records.get(i));
    // The lexer already says what is wrong with a record that is not closed.
    let unterminated = rec.is_some_and(|r| {
        tree.diags.iter().any(|d| {
            d.id == Some("unterminated-record") && d.pos().map(|p| p.offset) == Some(r.start.offset)
        })
    });
    match rec {
        Some(r) if unterminated => Diagnostic::error(
            file,
            "unterminated-record",
            format!(
                "record {} is cut off: it is not terminated by ';' and {}",
                record, reason
            ),
        )
        .at(tree, r.start.line, r.start.col)
        .note("add the missing fields and the closing ';' to this record, or delete it"),
        Some(r) => Diagnostic::error(file, "parse", format!("record {}: {}", record, reason)).at(
            tree,
            r.start.line,
            r.start.col,
        ),
        None => Diagnostic::error(file, "parse", format!("record {}: {}", record, reason)),
    }
}

/// A loader refusal (placed in its file, the root's or an abstraction's) as a diagnostic with its source line and,
/// for a record of a sub-patch, a note naming its sub-patch path; its code the one set where it was raised
/// ([`codes::assign`]).
fn refusal(file: &str, tree: &PdFile, r: &Diag) -> Diagnostic {
    codes::assign(loader_refusal(file, tree, r), r.code)
}

/// [`refusal`] before its code is assigned. A refusal with no position (an `--ext-path` descriptor's) is the input
/// file's, its text whole.
fn loader_refusal(file: &str, tree: &PdFile, r: &Diag) -> Diagnostic {
    match (r.file(), r.pos()) {
        (Some(p), Some(pos)) if r.severity == Severity::Error => {
            let (l, c) = (pos.line, pos.col);
            let mut d = Diagnostic::error(p, "refused", r.text());
            d.pos = Some((l, c));
            d.source_line = if p == file {
                tree.source_line(l).map(|x| x.to_string())
            } else {
                diag::file_source_line(p, l)
            };
            match diag::record_canvas_note(p, file, tree, l) {
                Some(n) => d.note(n),
                None => d,
            }
        }
        _ => Diagnostic::error(file, "refused", r.to_string()),
    }
}

/// The run-time queue's refusal of the patch of `req` (`dev queue-diag`'s verdict on it, loaded again with the
/// build's seeds, mode, exposed receives and host ABI sizes `host`; its warnings dropped, the compile has reported its
/// own); `None` when the queue builds the patch or the patch does not load.
fn queue_refusal(req: &compile::Request, host: &pdlang_control::control::HostOpts) -> Option<Diag> {
    let (mut patch, _) =
        pdtree::load_patch_file_include(req.path, req.text, req.compat, req.include).ok()?;
    // The boxes the driver has already reported as refused (`compile::with_neutralised`), as the build dropped them.
    compile::drop_neutralised(&mut patch);
    patch.random_seeds = req.random_seeds.clone();
    patch.compat = req.compat;
    patch.precision = req.precision;
    let exposed = req.host_receives.map(<[String]>::to_vec);
    let (verdict, _) = warn::collect(|| {
        let (patch, _) = pdlang_control::control::with_host_receives(exposed.clone(), || {
            pdlang_control::control::without_unexposed_recvs(&patch)
        });
        queue_verdict_diag(
            &patch,
            exposed,
            req.text_line_cap,
            req.max_pending_messages,
            req.host_atoms,
            host.clone(),
        )
    });
    verdict.err()
}

/// `dev queue-diag`'s verdict on `patch`, the queue's refusal as it was raised, its code kept.
pub(crate) fn queue_verdict_diag(
    patch: &pdlang_front::pdparse::Patch,
    exposed: Option<Vec<String>>,
    text_line_cap: usize,
    pool_cap: u32,
    host_atoms: pdlang_control::control::HostAtoms,
    host_opts: pdlang_control::control::HostOpts,
) -> Result<String, Diag> {
    use pdlang_control::control as c;
    c::with_text_line_cap(text_line_cap, || {
        c::with_max_pending_messages(pool_cap, || {
            c::with_host_atoms(host_atoms, || {
                c::with_host_opts(host_opts, || {
                    c::with_host_receives(exposed, || pdlang_codegen::lower::queue_diag(patch))
                })
            })
        })
    })
}

/// The stems of the abstraction files the loader read (they shadow the built-in classes).
fn user_classes(info: &LoadInfo) -> Vec<String> {
    let mut out = Vec::new();
    for f in &info.files {
        // `[load_another]` and `[abs/load_another]` both name `<dir>/abs/load_another.pd`: every
        // suffix of the path, without the extension, at a directory boundary.
        let p = Path::new(f).with_extension("");
        let parts: Vec<String> = p
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        for i in 0..parts.len() {
            out.push(parts[i..].join("/"));
        }
    }
    out
}

/// Where a box of canvas `canvas` of `tree` is, for a note: `object N at canvas position (x, y)`, then its sub-patch
/// path for a box of a sub-patch (` in the sub-patch [pd a] / [pd b]`).
fn box_at(tree: &PdFile, ordinal: usize, canvas: usize, x: Option<f64>, y: Option<f64>) -> String {
    format!(
        "object {} at canvas position ({}, {}){}",
        ordinal,
        x.unwrap_or(0.0),
        y.unwrap_or(0.0),
        diag::in_path(&diag::canvas_path_of(tree, canvas))
    )
}

/// Unknown-class diagnostics for the root file. `ext` are the classes of the external descriptors, which the
/// caller passes only in a mode that follows vanilla Pd: they are known there (the lowering refuses what it does
/// not build yet) and unknown in hvcc mode. They are not passed to the front end's `user_classes`, which would
/// also switch off its signal-into-control check for them. In the same modes (`pd`) a `cyclone/<class>` of a lowered
/// external, and a `<lib>/<class>` of a lowered external of the library `<lib>` (`else/order`), is known too: the
/// lowering reads it as `<class>`. So are ELSE's `args`, `default`, `var`, `canvas.edit`, `receiver` and `sender`
/// (`else/args`, ..., or the bare name with an ELSE descriptor loaded), which the loader replaces with vanilla boxes
/// (`pdtree::elseargs`, `pdtree::elsedefault`, `pdtree::elsevar`, `pdtree::elsenames`), ELSE's `dollsym`, which
/// the loader rewrites with its canvas environment for the control layer (`pdtree::elsedollsym`), ELSE's `format`,
/// which the control layer lowers (`pdtree::elseformat`), ELSE's `canvas.setname`, whose name the control layer
/// reads as a canvas's (`pdtree::elsevar::is_canvas_setname_class`), and ELSE's `sr~`,
/// `nyquist~`, `message` and `click`, spelt the same way, which the desugaring replaces or drops
/// (`pdtree::elseargs::else_init_class`).
///
/// A box of an unknown class with no connection in or out of its canvas (it may be a missing abstraction; Pd
/// posts `... couldn't create` and goes on) is dropped: its diagnostic is a [`warn::DROPPED_UNKNOWN_CLASS`] warning
/// (`severity` `warning`), in every mode. Every other one is an error. Each diagnostic comes with its box's class.
fn class_diagnostics(
    file: &str,
    tree: &PdFile,
    user: &[String],
    ext: &[&str],
    pd: bool,
) -> Vec<(String, Diagnostic)> {
    let connected = |canvas: usize, ordinal: usize| {
        tree.canvases.get(canvas).is_some_and(|c| {
            c.connects
                .iter()
                .any(|k| k.src == ordinal || k.dst == ordinal)
        })
    };
    pdtree::unknown_classes(tree, user)
        .into_iter()
        .filter(|u| !ext.contains(&u.class.as_str()))
        .filter(|u| !(pd && pdlang_control::control::cyclone_prefixed_external(&u.class).is_some()))
        .filter(|u| {
            !(pd && (pdtree::elseargs::is_args_class(&u.class)
                || pdtree::elsedefault::is_default_class(&u.class)
                || pdtree::elsevar::is_var_class(&u.class)
                || pdtree::elsevar::is_canvas_edit_class(&u.class)
                || pdtree::elsevar::is_canvas_setname_class(&u.class)
                || pdtree::elsenames::is_receiver_class(&u.class)
                || pdtree::elsenames::is_sender_class(&u.class)
                || pdtree::elsedollsym::is_dollsym_class(&u.class)
                || pdtree::elseformat::is_format_class(&u.class)
                || pdtree::elseargs::else_init_class(&u.class).is_some()))
        })
        .map(|u| {
            let mut d = if connected(u.canvas, u.ordinal) {
                Diagnostic::error(
                    file,
                    "unknown-class",
                    format!("unknown object class '{}'", u.class),
                )
            } else {
                let mut w = Diagnostic::error(
                    file,
                    warn::DROPPED_UNKNOWN_CLASS,
                    format!(
                        "unknown object class '{}': the box has no connection and is dropped",
                        u.class
                    ),
                );
                w.severity = "warning";
                w.flag = Some(format!("-W{}", warn::DROPPED_UNKNOWN_CLASS));
                w
            }
            .at(tree, u.pos.line, u.pos.col);
            d.place = diag::BoxPlace::in_tree(tree, u.canvas, u.ordinal, &u.class);
            if let Some(s) = suggestion(&u.class, user) {
                d = d.note(format!("did you mean '{}'?", s));
            }
            (u.class, d.note(box_at(tree, u.ordinal, u.canvas, u.x, u.y)))
        })
        .collect()
}

/// The user classes the answers were worked out for, and each class's answer.
type Suggestions = (
    Vec<String>,
    std::collections::HashMap<String, Option<String>>,
);

thread_local! {
    /// [`pdtree::suggest_class`]'s answers for one set of user classes: the error recovery rebuilds the patch about
    /// once per reported error and reports the same unknown boxes each time, and every search scans all known classes.
    static SUGGESTIONS: std::cell::RefCell<Suggestions> = Default::default();
}

/// [`pdtree::suggest_class`] of `class`, worked out once per set of user classes.
fn suggestion(class: &str, user: &[String]) -> Option<String> {
    SUGGESTIONS.with(|m| {
        let mut m = m.borrow_mut();
        if m.0 != user {
            *m = (user.to_vec(), Default::default());
        }
        m.1.entry(class.to_string())
            .or_insert_with(|| pdtree::suggest_class(class, user))
            .clone()
    })
}

/// A signal outlet connected to an inlet that takes messages only.
fn signal_diagnostics(file: &str, tree: &PdFile, user: &[String]) -> Vec<Diagnostic> {
    pdtree::signal_into_control(tree, user)
        .into_iter()
        .map(|s| {
            Diagnostic::error(
                file,
                "signal-into-control",
                format!(
                    "signal outlet {} of [{}] (object {}) is connected to a control inlet of [{}] (object {})",
                    s.outlet, s.src_class, s.src, s.dst_text, s.dst
                ),
            )
            .at(tree, s.pos.line, s.pos.col)
            .note(format!(
                "[{}] takes messages, not signals: {}",
                s.dst_text,
                box_at(tree, s.dst, s.canvas, s.dst_x, s.dst_y)
            ))
            .note("convert the signal with [snapshot~] or [env~] first, or remove the connection")
        })
        .collect()
}

/// The whole compile. Returns the exit status.
fn compile(o: &Options, host: &str, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if o.verbose {
        let _ = writeln!(err, "{}", version_line());
        let _ = writeln!(
            err,
            "Target: {}",
            match o.target {
                Target::Native => host,
                Target::Wasm => "wasm32-unknown-unknown",
                Target::Arm => pdlang_codegen::ARM_TRIPLE,
            }
        );
    }
    // A warning turned into an error (`-Werror`) fails the compile; it goes on, so every diagnostic is printed.
    let mut promoted = false;
    // The command-line warnings printed (severity, name), for the count at the end.
    let mut cl: Vec<(&'static str, &'static str)> = Vec::new();
    for u in &o.warn.unknown {
        promoted |= command_line_warning(
            o,
            err,
            warn::UNKNOWN_WARNING_OPTION,
            &format!("unknown warning option '{}'", u),
            None,
            &mut cl,
        );
    }
    // `-ffast-math` / `-ffinite-math-only` act only in hvcc mode (the pd modes' kernels rely on
    // IEEE semantics); elsewhere the flag is reported unused, in clang's words.
    if let (Some(flag), false) = (
        &o.finite_math,
        o.compat.rules().host_rules() == HostRules::Hvcc,
    ) {
        promoted |= command_line_warning(
            o,
            err,
            warn::UNUSED_COMMAND_LINE_ARGUMENT,
            &format!("argument unused during compilation: '{}'", flag),
            Some(&format!(
                "'{}' has an effect only with '-fcompat=hvcc'",
                flag
            )),
            &mut cl,
        );
    }
    if o.input == "-" {
        plain_error(
            err,
            "reading the patch from standard input is not supported",
        );
        return EXIT_ERROR;
    }
    let text = match std::fs::read(&o.input) {
        Ok(b) => String::from_utf8_lossy(&b).to_string(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            plain_error(err, &format!("no such file or directory: '{}'", o.input));
            return EXIT_ERROR;
        }
        Err(e) => {
            plain_error(err, &format!("cannot read '{}': {}", o.input, e));
            return EXIT_ERROR;
        }
    };

    // The tree gives the diagnostics their positions.
    let tree = PdFile::parse(&o.input, &text);
    let req = request(o, &text, o.compat);
    // `--embed-file=<file>` / `-fembed-files`: the sound files the compile embeds (docs/DESIGN-soundfiler.md 6).
    let embed = match opts::embed_of(o.embed_all, &o.embed_files) {
        Ok(e) => e,
        Err(why) => {
            plain_error(err, &why);
            return EXIT_ERROR;
        }
    };
    let ctx = Context::create();
    let Attempt {
        built,
        lowering_warnings,
        load_warnings,
        dropped_unknown,
        instances,
        places,
    } = attempt(&ctx, o, &req, &tree, &embed, &[]);
    let w = Where {
        file: &o.input,
        tree: &tree,
        // A record hvcc does not read takes a node the tree (Pd's reading) may number otherwise.
        flat: tree.root_is_flat() && instances == 0 && !places.values().any(|p| p.unread),
        places: &places,
    };
    // Every warning first, in the order it was raised, then the error if there is one: one report.
    let mut ds: Vec<Diagnostic> = Vec::new();
    // Push `x` at its level; whether it is an error.
    let warned = |x: &Warning, ds: &mut Vec<Diagnostic>| {
        let level = o.warn.level(x.name);
        if level != WarnLevel::Ignored {
            ds.push(diag::from_warning(x, &w, level == WarnLevel::Error));
        }
        level == WarnLevel::Error
    };
    for x in &load_warnings {
        promoted |= warned(x, &mut ds);
    }
    // The unknown classes the check dropped. The lowering drops their boxes again as `dropped-box` (it does not
    // know which classes are unknown): those warnings are left out, the check's name the box already.
    let mut unknown: Vec<String> = Vec::new();
    for (class, mut d) in dropped_unknown {
        unknown.push(class);
        match o.warn.level(warn::DROPPED_UNKNOWN_CLASS) {
            WarnLevel::Ignored => {}
            WarnLevel::Warning => ds.push(d),
            WarnLevel::Error => {
                promoted = true;
                d.severity = "error";
                d.flag = Some(format!("-Werror,-W{}", warn::DROPPED_UNKNOWN_CLASS));
                ds.push(d);
            }
        }
    }
    for x in &lowering_warnings {
        if !(x.name == warn::DROPPED_BOX
            && unknown
                .iter()
                .any(|u| x.class.as_deref() == Some(u.as_str())))
        {
            promoted |= warned(x, &mut ds);
        }
    }
    // Where the warnings end: the refusals follow, and the error limit counts the errors from here.
    let refusals_from = ds.len();
    let (module, info) = match built {
        Ok(x) => x,
        Err(Failure::Load(e)) => {
            ds.extend(load_failure(o, &tree, e));
            refused_report(o, &text, &tree, &embed, ds, refusals_from, &cl, err);
            return EXIT_ERROR;
        }
        Err(Failure::Check(refused)) => {
            ds.extend(refused);
            refused_report(o, &text, &tree, &embed, ds, refusals_from, &cl, err);
            return EXIT_ERROR;
        }
        Err(Failure::Lower(e, _)) => {
            let d = lowering_diagnostic(o, &req, &e, &w);
            ds.push(d);
            more_refusals(o, &req, &tree, &embed, &w, &e, &mut ds);
            refused_report(o, &text, &tree, &embed, ds, refusals_from, &cl, err);
            return EXIT_ERROR;
        }
        Err(Failure::Verify(e)) => {
            let mut d = Diagnostic::error(
                &o.input,
                "internal",
                "internal compiler error: the generated code failed verification",
            );
            for l in e.lines().take(8) {
                d = d.note(l.trim());
            }
            ds.push(d);
            report(&ds, &cl, o.diag_json, err);
            return EXIT_ERROR;
        }
    };
    // A warning turned into an error: no output.
    if promoted {
        report(&ds, &cl, o.diag_json, err);
        return EXIT_ERROR;
    }

    let dest = paths(o);
    let mut staged: Vec<Staged> = Vec::new();
    let rc = match emit_all(o, &module, &dest, &info, &mut staged, out) {
        Ok(()) => match commit(&staged) {
            Ok(()) => 0,
            Err(e) => {
                discard(&staged);
                ds.push(Diagnostic::error(&o.input, "write", e));
                EXIT_ERROR
            }
        },
        Err(e) => {
            discard(&staged);
            ds.push(Diagnostic::error(&o.input, "emit", e));
            EXIT_ERROR
        }
    };
    if !ds.is_empty() || !cl.is_empty() {
        report(&ds, &cl, o.diag_json, err);
    }
    rc
}

/// Print a command-line warning `message` (with its `note`) as clang does, `pdlang: warning: <message> [-W<name>]`,
/// unless `-Wno-<name>`; as `pdlang: error: <message> [-Werror,-W<name>]` under `-Werror` / `-Werror=<name>`.
/// Returns whether it was turned into an error; `printed` gets its severity and name, for the count at the end.
fn command_line_warning(
    o: &Options,
    err: &mut dyn Write,
    name: &'static str,
    message: &str,
    note: Option<&str>,
    printed: &mut Vec<(&'static str, &'static str)>,
) -> bool {
    let level = o.warn.level(name);
    let (word, flag) = match level {
        WarnLevel::Ignored => return false,
        WarnLevel::Warning => ("warning", format!("-W{}", name)),
        WarnLevel::Error => ("error", format!("-Werror,-W{}", name)),
    };
    printed.push((word, name));
    for l in render_plain(word, &format!("{} [{}]", message, flag)) {
        let _ = writeln!(err, "{}", l);
    }
    if let Some(n) = note {
        for l in render_plain("note", n) {
            let _ = writeln!(err, "{}", l);
        }
    }
    level == WarnLevel::Error
}

/// Refuse, before anything is generated, what would fail or clobber later with a worse message: two
/// outputs with one name (the second rename would silently replace the first), and an output in a
/// directory that does not exist (the code generator reports only "No such file or directory").
fn check_destinations(dest: &Paths) -> Result<(), String> {
    let outs: Vec<(&str, &String)> = [
        ("the output", dest.main.as_ref()),
        ("the header", dest.header.as_ref()),
        ("the dependency file", dest.depfile.as_ref()),
    ]
    .into_iter()
    .filter_map(|(role, p)| p.map(|p| (role, p)))
    .collect();
    for (i, (ra, pa)) in outs.iter().enumerate() {
        if let Some((rb, _)) = outs[i + 1..].iter().find(|(_, pb)| pb == pa) {
            return Err(format!(
                "{} and {} would both be written to '{}'",
                ra, rb, pa
            ));
        }
    }
    for (_, p) in &outs {
        let parent = Path::new(p.as_str()).parent();
        if let Some(dir) = parent.filter(|d| !d.as_os_str().is_empty()) {
            if !dir.is_dir() {
                return Err(format!(
                    "cannot write '{}': the directory '{}' does not exist",
                    p,
                    dir.display()
                ));
            }
        }
    }
    Ok(())
}

/// Write every output of the compile into its staging file (standard output for `-o -`).
fn emit_all(
    o: &Options,
    module: &Module,
    dest: &Paths,
    info: &LoadInfo,
    staged: &mut Vec<Staged>,
    out: &mut dyn Write,
) -> Result<(), String> {
    // The header only reads the module.
    check_destinations(dest)?;
    let header_text = match &dest.header {
        Some(h) => Some(header::check_destination(h).and_then(|()| {
            header::generate(
                module,
                &triple_of(o.target).as_str().to_string_lossy(),
                &Path::new(&o.input)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| o.input.clone()),
                &input_stem(&o.input),
                &o.sym_prefix,
            )
        })?),
        None => None,
    };

    let opt = o.opt_level();
    let cpu = o.cpu.as_deref();
    let unroll = o.sample_unroll();
    // Every TargetMachine below runs in one code-generation scope (`compile::codegen_scope`: LLVM's jump-table option
    // is the process's)
    compile::codegen_scope(o.target == Target::Wasm, || -> Result<(), String> {
        match &dest.main {
            None => {
                // Standard output: `-S` only (the option parser checked it).
                let text = if o.emit_llvm {
                    ir_for_output(o, module)?;
                    module.print_to_string().to_string()
                } else {
                    let tm = stamp(module, o.target, cpu, opt, unroll)?;
                    let buf = tm
                        .write_to_memory_buffer(module, FileType::Assembly)
                        .map_err(|e| format!("could not generate assembly: {}", e))?;
                    String::from_utf8_lossy(buf.as_slice()).to_string()
                };
                out.write_all(text.as_bytes())
                    .and_then(|_| out.flush())
                    .map_err(|e| format!("cannot write to standard output: {}", e))?;
            }
            Some(path) => {
                if o.action == Action::Object
                    && !o.emit_llvm
                    && o.extrt == compile::ExtrtMode::Embed
                {
                    let triple = triple_of(o.target);
                    if let Some(why) =
                        compile::extrt_embed_refusal(module, &triple.as_str().to_string_lossy())
                    {
                        return Err(format!("-fextrt=embed: {}; use -fextrt=external", why));
                    }
                }
                let s = stage(path, "out");
                let tmp = s.tmp.clone();
                staged.push(s);
                match (o.action, o.emit_llvm) {
                    // A thumbv7em object takes `-fsample-unroll=` (the mid-end's sample-loop limit):
                    // `stamp` builds the TargetMachine `compile::emit_object_with` would, and
                    // `compile::write_object_with` carries the externals runtime as that does.
                    (Action::Object, false) if o.target == Target::Arm => {
                        let tm = stamp(module, o.target, cpu, opt, unroll)?;
                        compile::write_object_with(module, &tm, &tmp, o.extrt)
                            .map_err(|e| format!("could not generate code: {}", e))?
                    }
                    (Action::Object, false) => compile::emit_object_with(
                        module,
                        compile_target(o.target),
                        &tmp,
                        opt,
                        cpu,
                        o.extrt,
                    )
                    .map(|_| ())
                    .map_err(|e| format!("could not generate code: {}", e))?,
                    (Action::Object, true) => {
                        ir_for_output(o, module)?;
                        if !module.write_bitcode_to_path(&tmp) {
                            return Err(format!("cannot write bitcode to '{}'", path));
                        }
                    }
                    (Action::Assembly, false) => {
                        let tm = stamp(module, o.target, cpu, opt, unroll)?;
                        tm.write_to_file(module, FileType::Assembly, &tmp)
                            .map_err(|e| format!("could not generate assembly: {}", e))?;
                    }
                    (Action::Assembly, true) => {
                        ir_for_output(o, module)?;
                        std::fs::write(&tmp, module.print_to_string().to_string().as_bytes())
                            .map_err(|e| format!("cannot write '{}': {}", path, e))?;
                    }
                }
            }
        }
        Ok(())
    })?;

    if let (Some(path), Some(text)) = (&dest.header, header_text) {
        let s = stage(path, "header");
        std::fs::write(&s.tmp, text).map_err(|e| format!("cannot write '{}': {}", path, e))?;
        staged.push(s);
    }
    if let Some(path) = &dest.depfile {
        let target = dest
            .main
            .clone()
            .unwrap_or_else(|| format!("{}.{}", input_stem(&o.input), default_ext(o)));
        let s = stage(path, "dep");
        std::fs::write(&s.tmp, depfile_text(&target, &o.input, &info.files))
            .map_err(|e| format!("cannot write '{}': {}", path, e))?;
        staged.push(s);
    }
    Ok(())
}
