//! pdlang command-line driver.
//!
//! The public interface is the clang-style driver in [`driver`]:
//!
//! ```text
//! pdlang [options] <file.pd>        # -c | -S | -emit-llvm, -o, --target=, -O<n>, -g, -MD, ...
//! pdlang --help | --version
//! ```
//!
//! Beside it stay the internal commands the test harness drives. They print the parse dump and
//! the whole IR on stdout, use their own exit codes (13 unreadable, 14 parse error, 15 refused,
//! 2 usage) and their output is byte-stable on purpose:
//!
//! ```text
//! pdlang render-emit-mul[-wasm|-arm] <file.pd> <out.o> [out.ll] [options]
//! pdlang render-emit-ctx[-wasm|-arm] <file.pd> <out.o> [out.ll] [options]
//! pdlang dev <command> ...
//! ```
//!
//! `render-emit-mul*` emits the `pdlang_render` module (the whole render in one
//! call); `render-emit-ctx*` emits the persistent-state ABI (`pdlang_ctx_size` /
//! `pdlang_init` / `pdlang_process`, docs/STATE-ABI.md) for the same graphs and
//! the same hard errors. The suffix selects the target: none = host (native),
//! `-wasm` = wasm32-unknown-unknown, `-arm` = thumbv7em-none-eabihf (Cortex-M4F,
//! hard-float CC). Options, anywhere after the command:
//! `--noise-seed s1[,s2..]` (the seeds hvcc baked into its `cRandom_init` calls,
//! one per `noise~` in file order) and `--max-sample-rate[=]<hz>` (the compile-time
//! capacity of every `delwrite~` table; default 96000, 48000 on ARM), and the public driver's
//! `-fcompat=`, `-O<n>`, `-I`, `-march=<cpu>` (the native commands only: the object's CPU) and
//! `-mcpu=<cpu>` (the `-arm` commands only: cortex-m4, the default, or cortex-m7).
//!
//! Any first argument that is not one of those commands goes to the driver, which handles
//! `--help` (stdout, exit 0), no arguments (an error, exit 1) and an unknown command (an
//! unknown option or a second input file: an error, exit 1), writing no file.

mod driver;

use inkwell::context::Context;
use pdlang_codegen::compile::{self, Abi, Failure, Target};
use pdlang_codegen::lower::{DEFAULT_MAX_SR, DEFAULT_MAX_SR_ARM};
use pdlang_codegen::{init_all_targets, midend};
use pdlang_front::compat::ClassModel;
use pdlang_front::{pdparse, pdtree};
use std::convert::Infallible;
use std::path::PathBuf;
use std::process::ExitCode;

/// Exit status for a usage error (no / unknown command, missing argument).
const EXIT_USAGE: u8 = 2;

/// The stack of the thread a command runs on. The front end and the lowering recurse once per canvas nesting level
/// and per signal-chain level up to their limits (`pdparse::MAX_CANVAS_DEPTH`, the resolver's `MAX_SIGNAL_DEPTH`):
/// about 2.5 KB a level in a release build and 20 KB in a debug build (docs/DESIGN-parser.md "Depth limits"), more
/// than the 8 MB main thread holds in a debug build. Only the pages a compile touches are committed.
const MAIN_STACK_BYTES: usize = 256 << 20;

/// The `pdlang` binary's entry point: the whole CLI
/// lives in this crate; the root crate's `src/main.rs` only forwards here. The command runs on a thread of
/// [`MAIN_STACK_BYTES`] (a panic there is re-raised here, so the exit status is the main thread's).
pub fn main_entry() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let code = std::thread::Builder::new()
        .name("main".to_string())
        .stack_size(MAIN_STACK_BYTES)
        .spawn(move || run(&args))
        .expect("spawns the command thread")
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e));
    ExitCode::from(code)
}

/// The usage text of the internal commands (printed to stderr on a usage error of `dev` or of a
/// `render-emit-*` command; the public `--help` is `driver::opts::HELP`, `--help-all` `driver::opts::HELP_ALL`).
fn usage() -> String {
    "usage: pdlang <command> <file.pd> <out.o> [out.ll] [--noise-seed s1[,s2..]] \
     [--max-sample-rate <hz>] [--text-line-cap=<n>] [--max-pending-messages=<n>] \
     [--host-block-multiple=<K>] \
     [--host-atoms=float|all] [--max-host-pending=<K>] [--max-host-atoms=<N>] \
     [--host-send=<name>[,<name>...]]... [-fhost-gui] \
     [--host-receive=<name>[,<name>...]]... [--host-receive-all] \
     [-fcompat=hvcc|libpd|pdlang] [-I <dir>]... \
     [--ext-path=<dir>]... [-march=<cpu>] [-mcpu=<cpu>]\n\
     \x20      pdlang --version\n\
     commands:\n\
     \x20 render-emit-mul        pdlang_render module, native object\n\
     \x20 render-emit-mul-wasm   pdlang_render module, wasm32 object\n\
     \x20 render-emit-mul-arm    pdlang_render module, thumbv7em (Cortex-M4F) object\n\
     \x20 render-emit-ctx        persistent-state ABI module, native object\n\
     \x20 render-emit-ctx-wasm   persistent-state ABI module, wasm32 object\n\
     \x20 render-emit-ctx-arm    persistent-state ABI module, thumbv7em object\n\
     \x20 dev param-info <file.pd>    the host-parameter descriptor of the ctx module\n\
     \x20 dev queue-diag <file.pd>    the run-time queue's own verdict (`queue: OK ...` or its refusal)\n\
     \x20 dev route <file.pd>         the control plan's route (`route: static|timed|queue|none` or its refusal;\n\
     \x20                             after `route: queue`, `static: static|none` or `static: refused: <text>`;\n\
     \x20                             last, the lifted-class build's `lift: <route>` or `lift: refused: <text>`)\n\
     \x20 dev llvm-options <opt>...   parse LLVM options, then list LLVM's (the -mllvm check)\n\
     \x20 dev mllvm-compile <width> <args>...  the driver in the child process of an -mllvm compile\n"
        .to_string()
}

/// Dispatch `args` (argv, `args[0]` = program name); returns the exit status.
fn run(args: &[String]) -> u8 {
    // The libraries of the `--ext-path` descriptors decide whether a bare `args` or `default` box is ELSE's (the
    // loader's `pdtree::elseargs`, `pdtree::elsedefault`), in the internal commands as in the public driver.
    let ext = split_ext_path(args).map(|(_, d)| d).unwrap_or_default();
    pdtree::elseargs::with_ext_libraries(pdtree::elseargs::ext_libraries(&ext), || run_cmd(args))
}

fn run_cmd(args: &[String]) -> u8 {
    match args.get(1).map(|s| s.as_str()) {
        Some("render-emit-mul") => render_emit_mul(args, Target::Native, false),
        Some("render-emit-mul-wasm") => render_emit_mul(args, Target::Wasm, false),
        Some("render-emit-mul-arm") => render_emit_mul(args, Target::Arm, false),
        Some("render-emit-ctx") => render_emit_mul(args, Target::Native, true),
        Some("render-emit-ctx-wasm") => render_emit_mul(args, Target::Wasm, true),
        Some("render-emit-ctx-arm") => render_emit_mul(args, Target::Arm, true),
        // The driver's own children for a compile with `-mllvm` options (`driver::compile_in_child`).
        Some("dev") if args.get(2).is_some_and(|a| a == "mllvm-compile") => {
            driver::run_child(&args[3..])
        }
        Some("dev") if args.get(2).is_some_and(|a| a == "llvm-options") => {
            driver::llvm_options_child(&args[3..])
        }
        Some("dev") => dev(args),
        _ => driver::run(args.get(1..).unwrap_or(&[])),
    }
}

/// `pdlang render-emit-{mul,ctx}[-wasm|-arm] <file.pd> <out.o> [out.ll] [options]`
/// Internal test commands (`pdlang dev ...`: they are not the
/// public interface). `dev param-info <file.pd>`: the host-parameter descriptor the ctx module
/// exports (`pdlang_param_info`, docs/STATE-ABI.md "Host parameters"), computed from the front
/// end alone, one line per entry; floats as their IEEE-754 bits. Exit 0 (also with no
/// parameter: one `#` line), 13 unreadable, 14 parse error, 15 refused (the diagnostic on stderr).
fn dev(raw_args: &[String]) -> u8 {
    // `-I <dir>` / `-I<dir>`, anywhere in the argv, as the public driver.
    let (args, include) = match split_include(raw_args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    let args = &args[..];
    match args.get(2).map(|s| s.as_str()) {
        Some("param-info") => {
            let Some(pd) = args.get(3) else {
                eprintln!("usage: pdlang dev param-info <file.pd>");
                return EXIT_USAGE;
            };
            let text = match std::fs::read_to_string(pd) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("could not read patch {}: {}", pd, e);
                    return 13;
                }
            };
            let patch = match pdtree::load_patch_file_include(
                pd,
                &text,
                pdparse::CompatMode::Hvcc,
                &include,
            )
            .map(|(p, _)| p)
            {
                Ok(p) => p,
                Err(pdtree::LoadError::Parse(e)) => {
                    eprintln!("PARSE FAILED: {}", e);
                    return 14;
                }
                Err(pdtree::LoadError::Refused(ds)) => {
                    for d in &ds {
                        eprintln!("{}", d);
                    }
                    return 15;
                }
            };
            // A patch with an `adc~` first prints hvcc's input channel count
            // (getNumInputChannels; param_hv_main.c / pdlang_param_shim.c `info` print the same line).
            match pdlang_codegen::lower::adc_num_inputs(&patch) {
                Ok(0) => {}
                Ok(n) => println!("# inputs {}", n),
                Err(e) => {
                    eprintln!("{}", e);
                    return 15;
                }
            }
            match pdlang_control::control::host_params(&patch) {
                Ok(None) => {
                    println!("# no host parameters");
                    0
                }
                Ok(Some((desc, _, _))) => {
                    for line in pdlang_control::control::param_info_lines(&desc) {
                        println!("{}", line);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("{}", e);
                    15
                }
            }
        }
        Some("queue-diag") => {
            let (code, lines) = dev_queue_diag(args, &include);
            for l in lines {
                println!("{}", l);
            }
            code
        }
        Some("route") => {
            let (code, line) = dev_route(args, &include);
            if let Some(l) = line {
                println!("{}", l);
            }
            code
        }
        _ => {
            eprintln!("pdlang: error: unknown dev command");
            eprint!("{}", usage());
            EXIT_USAGE
        }
    }
}

/// The options `dev queue-diag` and `dev route` take, stripped from the argv; `rest` keeps the others (`rest[3]` the
/// patch).
struct DiagOpts {
    rest: Vec<String>,
    seeds: Option<Vec<i64>>,
    compat: pdparse::CompatMode,
    text_line_cap: usize,
    pool_cap: u32,
    host_atoms: pdlang_control::control::HostAtoms,
    host_opts: pdlang_control::control::HostOpts,
    exposed: Option<Vec<String>>,
    embed: Option<compile::Embed>,
    /// The `--ext-path` dirs, in order, each an existing directory.
    ext_path: Vec<String>,
}

/// Parse the options of `dev <cmd>` (`queue-diag`, `route`; `extra`: the command's own flags in its usage line). A
/// usage error, or no patch, prints its text and gives [`EXIT_USAGE`].
fn diag_opts(args: &[String], cmd: &str, extra: &str) -> Result<DiagOpts, u8> {
    let usage_err = |e: String| {
        eprintln!("{}", e);
        EXIT_USAGE
    };
    let (rest, seeds) = split_seed_flag(args, "--random-seed")
        .map_err(|e| usage_err(format!("pdlang: error: {}", e)))?;
    // `-fcompat=` as the render commands (default pdlang), so a caller that explains an
    // hvcc-mode emit (tests/tools/plib/plib_report.py) asks in hvcc mode.
    let (rest, compat) = split_compat(&rest).map_err(usage_err)?;
    let (rest, text_line_cap) = split_text_line_cap(&rest).map_err(usage_err)?;
    let (rest, pool_cap) = split_max_pending_messages(&rest).map_err(usage_err)?;
    let (rest, host_atoms) = split_host_atoms(&rest).map_err(usage_err)?;
    let (rest, host_opts) = split_host_opts(&rest).map_err(usage_err)?;
    host_gui_mode_check(&host_opts, compat).map_err(usage_err)?;
    // The receives exposed to the host: the public driver's rule (`--host-receive`, `--host-receive-all`).
    let (rest, host_recv) = split_host_receive(&rest).map_err(usage_err)?;
    // `--embed-file=<file>`, `-fembed-files` / `-fno-embed-files`, as the render commands.
    let (rest, embed) = split_embed(&rest).map_err(usage_err)?;
    // `--ext-path=<dir>` / `--ext-path <dir>`, as the render commands; a dir that does not exist is a usage error here
    // (the compile refuses it before it loads a class, whatever the mode).
    let (rest, ext_path) = split_ext_path(&rest).map_err(usage_err)?;
    if let Some(d) = ext_path.iter().find(|d| !std::path::Path::new(d).is_dir()) {
        return Err(usage_err(format!(
            "pdlang: error: the --ext-path directory '{}' does not exist or is not a directory",
            d
        )));
    }
    if rest.get(3).is_none() {
        return Err(usage_err(format!(
            "usage: pdlang dev {} <file.pd> [--random-seed s1,..] [-fcompat=<mode>] [--text-line-cap=<n>] \
             [--max-pending-messages=<n>] [--host-atoms=float|all] [--max-host-pending=<K>] \
             [--max-host-atoms=<N>] [--host-send=<name>[,<name>...]] [--host-receive=<name>[,<name>...]] \
             [--host-receive-all] [-fhost-gui] [--embed-file=<file>]... [-fembed-files] [-fno-embed-files] \
             [--ext-path=<dir>]... [-I <dir>]...{}",
            cmd, extra
        )));
    }
    Ok(DiagOpts {
        rest,
        seeds,
        compat,
        text_line_cap,
        pool_cap,
        host_atoms,
        host_opts,
        exposed: host_recv.public(),
        embed,
        ext_path,
    })
}

/// Load the patch of `dev queue-diag` / `dev route` as a build sees it before its lowering: the `--ext-path`
/// descriptors of its classes loaded (pd modes), the seeds and mode set, each `soundfiler read` the embedding options select embedded and the others host-loaded (`compile::build`'s
/// order), and the receives that are not exposed and have no sender removed (their warnings on standard error, as the
/// compile lowers them). The exit status of a failure (13 unreadable, 14 parse error, 15 refused), its text printed.
fn diag_patch(o: &DiagOpts, include: &[String]) -> Result<pdparse::Patch, u8> {
    let pd = &o.rest[3];
    let text = std::fs::read_to_string(pd).map_err(|e| {
        eprintln!("could not read patch {}: {}", pd, e);
        13u8
    })?;
    let mut patch = match pdtree::load_patch_file_include(pd, &text, o.compat, include) {
        Ok((p, _)) => p,
        Err(pdtree::LoadError::Parse(e)) => {
            eprintln!("PARSE FAILED: {}", e);
            return Err(14);
        }
        Err(pdtree::LoadError::Refused(ds)) => {
            for d in &ds {
                eprintln!("{}", d);
            }
            return Err(15);
        }
    };
    let refused = |why: pdlang_front::diag::Diag| {
        eprintln!("{}", why);
        15u8
    };
    // `--ext-path`: the descriptors of the classes the patch names, as the compile loads them before its checks (pd
    // modes; hvcc mode reads none). The compile sees only its own loads (none without it), whatever an earlier
    // compile on this thread or another one loaded.
    pdlang_control::control::start_ext_registry();
    if !o.ext_path.is_empty() {
        let names: Vec<&str> = if o.compat.rules().class_model() == ClassModel::Pd {
            patch
                .nodes
                .iter()
                .filter(|n| n.kind == pdparse::NodeKind::Object)
                .map(|n| n.name.as_str())
                .collect()
        } else {
            eprintln!(
                "pdlang: note: --ext-path is read in libpd and pdlang mode only: hvcc mode lowers no C external"
            );
            Vec::new()
        };
        pdlang_control::control::ExtClass::load_ext_path(&o.ext_path, &names)
            .map_err(refused)?
            .into_iter()
            .for_each(pdlang_control::control::warn::emit);
    }
    patch.random_seeds = o.seeds.clone();
    patch.compat = o.compat;
    if let Some(e) = &o.embed {
        pdlang_control::control::soundfiler::embed_reads(&mut patch, pd, &text, include, e)
            .map_err(refused)?;
    }
    pdlang_control::control::soundfiler::host_reads(&mut patch, &text).map_err(refused)?;
    let (patch, unexposed) = pdlang_control::control::with_host_receives(o.exposed.clone(), || {
        pdlang_control::control::without_unexposed_recvs(&patch)
    });
    unexposed
        .into_iter()
        .for_each(pdlang_control::control::warn::emit);
    Ok(patch)
}

/// Run `f`, then print each warning it emitted once, in the order raised: a `dev` command's load and verdict run
/// the front-end passes more than once (the receive check's, the verdict's, a plan's lifted build), and each run
/// raises its warnings again, as the public build's one collection does not.
fn each_warning_once<R>(f: impl FnOnce() -> R) -> R {
    let (r, ws) = pdlang_control::control::warn::collect(f);
    ws.into_iter().for_each(pdlang_control::control::warn::emit);
    r
}

/// `pdlang dev queue-diag <file.pd> [options] [--all]` (measurement only): the run-time queue's OWN verdict on a
/// patch (`control::build_queue` after lower's front-end rewrites), whichever route the patch takes: the exit status
/// and the lines for standard output, `queue: OK <sizes>` (0) or `queue: <refusal>` (15), or with `--all` every
/// refusal of the queue path, one per line (a census, 0); none after a usage error or a patch that does not load.
/// Each warning is printed once on standard error.
fn dev_queue_diag(args: &[String], include: &[String]) -> (u8, Vec<String>) {
    let o = match diag_opts(args, "queue-diag", " [--all]") {
        Ok(o) => o,
        Err(code) => return (code, Vec::new()),
    };
    each_warning_once(|| {
        let patch = match diag_patch(&o, include) {
            Ok(p) => p,
            Err(code) => return (code, Vec::new()),
        };
        let DiagOpts {
            rest,
            exposed,
            text_line_cap,
            pool_cap,
            host_atoms,
            host_opts,
            ..
        } = o;
        if rest.iter().skip(4).any(|a| a == "--all") {
            let census = pdlang_control::control::with_text_line_cap(text_line_cap, || {
                pdlang_control::control::with_max_pending_messages(pool_cap, || {
                    pdlang_control::control::with_host_atoms(host_atoms, || {
                        pdlang_control::control::with_host_opts(host_opts, || {
                            pdlang_control::control::with_host_receives(exposed, || {
                                pdlang_codegen::lower::queue_refusal_census(&patch)
                            })
                        })
                    })
                })
            });
            return (0, census);
        }
        match queue_verdict(
            &patch,
            exposed,
            text_line_cap,
            pool_cap,
            host_atoms,
            host_opts,
        ) {
            Ok(s) => (0, vec![format!("queue: OK {}", s)]),
            Err(e) => (15, vec![format!("queue: {}", e)]),
        }
    })
}

/// `pdlang dev route <file.pd> [options]` (measurement only): which route the control plan takes, from
/// `ControlPlan::build` after lower's front-end rewrites (`lower::route_diag`), so a caller need not grep a build's IR
/// for the run-time queue's functions. The exit status and the line printed on standard output: `route: static`,
/// `route: timed`, `route: queue` or `route: none` (exit 0), or `route: refused: <the plan's refusal>` (exit 15); no
/// line after a usage error (2) or a patch that does not load (13, 14, 15), whose text is on standard error. After
/// `route: queue` a second line gives the static schedule's own verdict (`lower::static_route_diag`), which the
/// public build does not report once the queue takes the patch: `static: refused: <its refusal>`, or, for a patch
/// the queue takes before the static schedule is tried, `static: static` (it builds a plan too) or `static: none`
/// (it builds the patch with no plan, e.g. with an exposed receive nothing sends to kept inert).
/// Last, when the plan's first build refused the patch and its second build, the one modelling the lifted value
/// classes, ran (`lower::route_diag`'s second value), a line with that build's verdict where it says more than the
/// lines before: `lift: <route>` when it built the patch (the route above is its plan's), or `lift: refused: <its
/// refusal>` when its text is not the refusal printed above (the refusal reported is the first build's). Its exit
/// status is that of the lines before it. Each warning is printed once on standard error.
fn dev_route(args: &[String], include: &[String]) -> (u8, Option<String>) {
    let o = match diag_opts(args, "route", "") {
        Ok(o) => o,
        Err(code) => return (code, None),
    };
    each_warning_once(|| route_lines(o, include))
}

/// [`dev_route`]'s work once its options are read.
fn route_lines(o: DiagOpts, include: &[String]) -> (u8, Option<String>) {
    let patch = match diag_patch(&o, include) {
        Ok(p) => p,
        Err(code) => return (code, None),
    };
    let (route, lift, stat) = pdlang_control::control::with_text_line_cap(o.text_line_cap, || {
        pdlang_control::control::with_max_pending_messages(o.pool_cap, || {
            pdlang_control::control::with_host_atoms(o.host_atoms, || {
                pdlang_control::control::with_host_opts(o.host_opts, || {
                    pdlang_control::control::with_host_receives(o.exposed, || {
                        let (route, lift) = pdlang_codegen::lower::route_diag(&patch);
                        let stat = matches!(route, Ok("queue"))
                            .then(|| pdlang_codegen::lower::static_route_diag(&patch));
                        (route, lift, stat)
                    })
                })
            })
        })
    });
    let lift_line = match (&route, lift) {
        (Ok(r), Some(Ok(()))) => Some(format!("\nlift: {}", r)),
        (Err(e), Some(Err(le))) if le != *e => Some(format!("\nlift: refused: {}", le)),
        _ => None,
    }
    .unwrap_or_default();
    let (code, text) = match (route, stat) {
        (Ok(r), Some(Err(e))) => (0, format!("route: {}\nstatic: refused: {}", r, e)),
        (Ok(r), Some(Ok(s))) => (0, format!("route: {}\nstatic: {}", r, s)),
        (Ok(r), None) => (0, format!("route: {}", r)),
        (Err(e), _) => (15, format!("route: refused: {}", e)),
    };
    (code, Some(text + &lift_line))
}

/// The run-time queue's own verdict on `patch` (its unexposed receives already removed): `queue_diag` with the
/// build's text-line cap, pending-message capacity and exposed receives (`None`: every receive). `dev queue-diag`
/// prints it; the public driver names its refusal as the cause of a static-route refusal of a run-time input.
pub(crate) fn queue_verdict(
    patch: &pdparse::Patch,
    exposed: Option<Vec<String>>,
    text_line_cap: usize,
    pool_cap: u32,
    host_atoms: pdlang_control::control::HostAtoms,
    host_opts: pdlang_control::control::HostOpts,
) -> Result<String, String> {
    driver::queue_verdict_diag(
        patch,
        exposed,
        text_line_cap,
        pool_cap,
        host_atoms,
        host_opts,
    )
    .map_err(pdlang_front::diag::Diag::into_text)
}

/// Remove every `-O0..-O3` from `args`; the last one is the mid-end level, else
/// [`midend::DEFAULT_LEVEL`].
fn split_opt_level(args: &[String]) -> (Vec<String>, u8) {
    let mut level = midend::DEFAULT_LEVEL;
    let mut rest = Vec::with_capacity(args.len());
    for a in args {
        match a.as_str() {
            "-O0" | "-O1" | "-O2" | "-O3" => level = a.as_bytes()[2] - b'0',
            _ => rest.push(a.clone()),
        }
    }
    (rest, level)
}

/// Parse the patch, print the parse dump, lower it through the graph walk
/// (`ctx_abi`: the persistent-state ABI module instead of `pdlang_render`),
/// verify, emit the object for `target`, then print the `.ll` (after emission, so
/// it carries the target triple + data layout) and optionally write it.
fn render_emit_mul(raw_args: &[String], target: Target, ctx_abi: bool) -> u8 {
    let (args, noise_seeds) = match split_noise_seed(raw_args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // The build's `random` seeds (internal option, beside --noise-seed).
    let (args, random_seeds) = match split_seed_flag(&args, "--random-seed") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `-fcompat=libpd|hvcc`, anywhere in the argv, as the public driver.
    let (args, compat) = match split_compat(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `-O0..-O3`, anywhere in the argv, as the public driver; default -O2.
    let (args, opt) = split_opt_level(&args);
    // `-I <dir>` / `-I<dir>`, anywhere in the argv, as the public driver.
    let (args, include) = match split_include(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `-march=<cpu>` / `-mcpu=<cpu>`, anywhere in the argv, as the public driver: the native /
    // thumbv7em object's CPU.
    let (args, cpu) = match split_march(&args, target) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    let default_sr = match target {
        Target::Arm => DEFAULT_MAX_SR_ARM,
        _ => DEFAULT_MAX_SR,
    };
    let (args, max_sr) = match split_max_sample_rate(&args, default_sr) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `--text-line-cap=<n>`, anywhere in the argv, as the public driver.
    let (args, text_line_cap) = match split_text_line_cap(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `--max-pending-messages=<n>`, anywhere in the argv, as the public driver.
    let (args, max_pending_messages) = match split_max_pending_messages(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `--host-block-multiple=<K>`, anywhere in the argv, as the public driver.
    let (args, host_block_multiple) = match split_host_block_multiple(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `--host-atoms=float|all`, anywhere in the argv, as the public driver.
    let (args, host_atoms) = match split_host_atoms(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `--max-host-pending=<K>`, `--max-host-atoms=<N>`, `--host-send`, anywhere in the argv, as the public driver.
    let (args, host_opts) = match split_host_opts(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    if let Err(e) = host_gui_mode_check(&host_opts, compat) {
        eprintln!("{}", e);
        return EXIT_USAGE;
    }
    // `--host-receive=<names>` / `--host-receive-all`, anywhere in the argv, with the public driver's rule: a receive is
    // exposed only if it is one by itself (an attribute, a MIDI name, an unsent value GUI) or is named; every receive with
    // `--host-receive-all`.
    let (args, host_recv) = match split_host_receive(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    let host_receives = host_recv.public();
    // `--ext-path=<dir>` / `--ext-path <dir>`, anywhere in the argv, as the public driver.
    let (args, ext_path) = match split_ext_path(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    // `--embed-file=<file>`, `-fembed-files` / `-fno-embed-files`, anywhere in the argv, as the public driver.
    let (args, embed) = match split_embed(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_USAGE;
        }
    };
    let args = &args[..];
    let pd = match args.get(2) {
        Some(p) => p.clone(),
        None => {
            eprintln!("usage: pdlang render-emit-mul[-wasm] <file.pd> <out.o> [out.ll]");
            return EXIT_USAGE;
        }
    };
    let obj = match args.get(3) {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("usage: pdlang render-emit-mul[-wasm] <file.pd> <out.o> [out.ll]");
            return EXIT_USAGE;
        }
    };

    let text = match std::fs::read_to_string(&pd) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not read patch {}: {}", pd, e);
            return 13;
        }
    };
    // User abstractions inlined, `$0` / `$N` resolved as hvcc does;
    // a patch without either takes exactly `pdtree::parse_patch_file`'s path.
    // load -> build -> verify is `pdlang_codegen::compile::build`, shared with the driver.
    let req = compile::Request {
        path: &pd,
        text: &text,
        compat,
        random_seeds,
        noise_seeds: noise_seeds.as_deref(),
        max_sr,
        abi: if ctx_abi { Abi::Ctx } else { Abi::Render },
        include: &include,
        // No fast-math flag here: off, the driver's default.
        finite_math_only: false,
        // The render commands always take libm's maths (the public driver's `-fmath=host` is not theirs).
        math_host: false,
        // And Pd's double where Pd computes in double (the driver's `-fprecision=` is not theirs either).
        precision: compile::Precision::Double,
        // The render commands never prefix the entry points (the public driver's `--symbol-prefix` is not theirs).
        sym_prefix: "",
        // The cap of a written `text`: the render commands take `--text-line-cap` too (`split_text_line_cap`).
        text_line_cap,
        // The pd-mode delay pool cap: `--max-pending-messages` (`split_max_pending_messages`).
        max_pending_messages,
        // The host message kinds of a pd-mode receiver: `--host-atoms` (`split_host_atoms`).
        host_atoms,
        host_receives: host_receives.as_deref(),
        // The frame-count multiple the host promises: `--host-block-multiple` (`split_host_block_multiple`).
        host_block_multiple,
    };
    let ctx = Context::create();
    // Between the load and the build: the load's warnings (a dropped bad or repeated
    // `#X connect`, on stderr as the driver prints them), then the parse dump.
    let dump = |patch: &pdparse::Patch, info: &pdtree::LoadInfo| -> Result<(), Infallible> {
        for w in &info.warnings {
            eprintln!("{}", w);
        }
        println!("== parsed {} ==", pd);
        print!("{}", pdparse::dump(patch));
        init_all_targets();
        Ok(())
    };
    // The object's target and CPU decide the forms that pay only with a float min / max instruction.
    let min_max = compile::has_float_min_max(target, cpu.as_deref());
    // And the pd modes' phase step with a double add.
    let double = compile::has_double_fpu(target, cpu.as_deref());
    // `build`'s own `result_large_err` allowance, for the closures that forward its result.
    #[allow(clippy::result_large_err)]
    let built = compile::with_float_min_max(min_max, || {
        compile::with_double_fpu(double, || {
            compile::with_embed(embed, || {
                compile::with_ext_path(&ext_path, || {
                    pdlang_control::control::with_host_opts(host_opts, || {
                        // Lowered with the target's data layout.
                        compile::with_target(target, || compile::build(&ctx, &req, dump))
                    })
                })
            })
        })
    });
    let module = match built {
        Ok((m, _)) => m,
        Err(Failure::Load(pdtree::LoadError::Parse(e))) => {
            eprintln!("PARSE FAILED: {}", e);
            return 14;
        }
        Err(Failure::Load(pdtree::LoadError::Refused(ds))) => {
            for d in &ds {
                eprintln!("{}", d);
            }
            return 15;
        }
        Err(Failure::Check(never)) => match never {},
        Err(Failure::Lower(e, _)) => {
            eprintln!("GRAPH LOWERING FAILED: {}", e);
            return 15;
        }
        Err(Failure::Verify(e)) => {
            eprintln!("MODULE VERIFY FAILED:\n{}", e);
            return 10;
        }
    };
    println!("== graph-walk module verified OK ==");

    match compile::emit_object(&module, target, &obj, opt, cpu.as_deref()) {
        Ok(triple) => println!(
            "== emitted {} object: {} (triple {}) ==",
            match target {
                Target::Native => "native",
                Target::Wasm => "wasm32",
                Target::Arm => "thumbv7em",
            },
            obj.display(),
            triple
        ),
        Err(e) => {
            eprintln!("EMIT FAILED: {}", e);
            return 11;
        }
    }

    let ll = module.print_to_string().to_string();
    if ctx_abi {
        println!("== pdlang ctx-ABI .ll (pdlang_ctx_size/init/process, FROM THE PARSE) ==");
    } else {
        println!("== pdlang_render .ll (graph-walk lowering, built FROM THE PARSE) ==");
    }
    print!("{}", ll);
    if let Some(llpath) = args.get(4) {
        if let Err(e) = std::fs::write(llpath, &ll) {
            eprintln!("could not write .ll to {}: {}", llpath, e);
            return 12;
        }
        println!("== wrote .ll to {} ==", llpath);
    }

    0
}

/// Strip `--text-line-cap=<n>` from the argv (the last one wins); `TEXT_LINE_CAP` when absent.
fn split_text_line_cap(args: &[String]) -> Result<(Vec<String>, usize), String> {
    let mut out = Vec::new();
    let mut cap = pdlang_control::control::TEXT_LINE_CAP;
    for a in args {
        match a.strip_prefix("--text-line-cap=") {
            Some(v) => {
                cap = driver::opts::text_line_cap_value(v)
                    .map_err(|why| format!("invalid value '{}' in '--text-line-cap': {}", v, why))?
            }
            None => out.push(a.clone()),
        }
    }
    Ok((out, cap))
}

/// Strip `--max-pending-messages=<n>` from the argv (the last one wins); `PD_DELAY_SLOTS_MAX` when absent.
fn split_max_pending_messages(args: &[String]) -> Result<(Vec<String>, u32), String> {
    let mut out = Vec::new();
    let mut cap = pdlang_control::control::PD_DELAY_SLOTS_MAX;
    for a in args {
        match a.strip_prefix("--max-pending-messages=") {
            Some(v) => {
                cap = driver::opts::max_pending_messages_value(v).map_err(|why| {
                    format!("invalid value '{}' in '--max-pending-messages': {}", v, why)
                })?
            }
            None => out.push(a.clone()),
        }
    }
    Ok((out, cap))
}

/// Strip `--host-block-multiple=<K>` from the argv (the last one wins); 1 when absent.
fn split_host_block_multiple(args: &[String]) -> Result<(Vec<String>, u32), String> {
    let mut out = Vec::new();
    let mut k = 1;
    for a in args {
        match a.strip_prefix("--host-block-multiple=") {
            Some(v) => {
                k = driver::opts::host_block_multiple_value(v).map_err(|why| {
                    format!("invalid value '{}' in '--host-block-multiple': {}", v, why)
                })?
            }
            None => out.push(a.clone()),
        }
    }
    Ok((out, k))
}

/// Strip `--host-atoms=float|all` from the argv (the last one wins); `all` when absent.
fn split_host_atoms(
    args: &[String],
) -> Result<(Vec<String>, pdlang_control::control::HostAtoms), String> {
    let mut out = Vec::new();
    let mut atoms = pdlang_control::control::HostAtoms::All;
    for a in args {
        match a.strip_prefix("--host-atoms=") {
            Some(v) => atoms = driver::opts::host_atoms_value(v)?,
            None => out.push(a.clone()),
        }
    }
    Ok((out, atoms))
}

/// Strip the host ABI's options from the argv: `--max-host-pending=<K>` and `--max-host-atoms=<N>` (the last one
/// wins) and every `--host-send=<names>` (the names add up); the defaults
/// ([`pdlang_control::control::HostOpts::default`]) for each one absent.
fn split_host_opts(
    args: &[String],
) -> Result<(Vec<String>, pdlang_control::control::HostOpts), String> {
    let mut out = Vec::new();
    let mut o = pdlang_control::control::HostOpts::default();
    for a in args {
        if let Some(v) = a.strip_prefix("--max-host-pending=") {
            o.max_pending = driver::opts::max_host_pending_value(v)?;
        } else if let Some(v) = a.strip_prefix("--max-host-atoms=") {
            o.max_atoms = driver::opts::max_host_atoms_value(v)?;
        } else if let Some(v) = a.strip_prefix("--host-send=") {
            o.sends.extend(driver::opts::host_send_names(v)?);
        } else if a == "-fhost-gui" {
            o.host_gui = true;
        } else {
            out.push(a.clone());
        }
    }
    Ok((out, o))
}

/// `-fhost-gui` with `-fcompat=hvcc` is a usage error, as in the public driver (checked before the patch is read).
fn host_gui_mode_check(
    o: &pdlang_control::control::HostOpts,
    compat: pdparse::CompatMode,
) -> Result<(), String> {
    if o.host_gui && compat.rules().host_rules() == pdlang_front::compat::HostRules::Hvcc {
        return Err(format!(
            "pdlang: error: {}",
            driver::opts::HOST_GUI_HVCC_ERROR
        ));
    }
    Ok(())
}

/// The host-receive options of a `render-emit-*` / `dev` argv: the `--host-receive=<name>[,<name>...]` names in order and
/// whether `--host-receive-all` was given.
struct HostRecvArgs {
    names: Vec<String>,
    all: bool,
}

impl HostRecvArgs {
    /// The exposure the public driver's rule gives (the render commands and `dev queue-diag`): the receives exposed by
    /// themselves plus the names given; every receive (`None`) with `--host-receive-all`.
    fn public(&self) -> Option<Vec<String>> {
        (!self.all).then(|| self.names.clone())
    }
}

/// Strip every `--host-receive=<names>` and `--host-receive-all` from the argv. An empty name is a usage error.
fn split_host_receive(args: &[String]) -> Result<(Vec<String>, HostRecvArgs), String> {
    let mut out = Vec::new();
    let mut h = HostRecvArgs {
        names: Vec::new(),
        all: false,
    };
    for a in args {
        if a == "--host-receive-all" {
            h.all = true;
        } else if let Some(v) = a.strip_prefix("--host-receive=") {
            h.names.extend(driver::opts::host_receive_names(v)?);
        } else {
            out.push(a.clone());
        }
    }
    Ok((out, h))
}

/// Strip every `--embed-file=<file>`, `-fembed-files` and `-fno-embed-files` from the argv (the last of the two flags
/// wins); the embedding options they give, `None` without any. A missing `--embed-file` is a usage error.
#[allow(clippy::type_complexity)]
fn split_embed(
    args: &[String],
) -> Result<(Vec<String>, Option<pdlang_codegen::compile::Embed>), String> {
    let mut rest = Vec::with_capacity(args.len());
    let (mut all, mut files) = (false, Vec::new());
    for a in args {
        match a.as_str() {
            "-fembed-files" => all = true,
            "-fno-embed-files" => all = false,
            _ => match a.strip_prefix("--embed-file=") {
                Some(f) => files.push(f.to_string()),
                None => rest.push(a.clone()),
            },
        }
    }
    let e = driver::opts::embed_of(all, &files).map_err(|why| format!("pdlang: error: {}", why))?;
    Ok((rest, e))
}

/// Strip every `--ext-path=<dir>` / `--ext-path <dir>` from the argv; the dirs in order. One with no value is a usage
/// error.
fn split_ext_path(args: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut rest = Vec::with_capacity(args.len());
    let mut dirs = Vec::new();
    let missing =
        || "pdlang: error: argument to '--ext-path' is missing (expected 1 value)".to_string();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--ext-path" {
            i += 1;
            dirs.push(args.get(i).ok_or_else(missing)?.clone());
        } else if let Some(d) = a.strip_prefix("--ext-path=") {
            if d.is_empty() {
                return Err(missing());
            }
            dirs.push(d.to_string());
        } else {
            rest.push(a.clone());
        }
        i += 1;
    }
    Ok((rest, dirs))
}

/// Strip `--max-sample-rate <hz>` / `--max-sample-rate=<hz>` from the argv;
/// `default` when absent. A positive integer number of Hz.
fn split_max_sample_rate(args: &[String], default: u32) -> Result<(Vec<String>, u32), String> {
    let mut out = Vec::new();
    let mut sr: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let val = if a == "--max-sample-rate" {
            i += 1;
            Some(
                args.get(i)
                    .ok_or_else(|| "--max-sample-rate needs a value (Hz)".to_string())?
                    .clone(),
            )
        } else {
            a.strip_prefix("--max-sample-rate=").map(|v| v.to_string())
        };
        match val {
            Some(v) => {
                if sr.is_some() {
                    return Err("--max-sample-rate given more than once".to_string());
                }
                let hz: u32 = v
                    .trim()
                    .parse()
                    .map_err(|e| format!("bad --max-sample-rate '{}': {}", v, e))?;
                if hz == 0 || hz > i32::MAX as u32 {
                    return Err(format!("bad --max-sample-rate '{}': must be 1..2^31-1", v));
                }
                sr = Some(hz);
            }
            None => out.push(a.clone()),
        }
        i += 1;
    }
    Ok((out, sr.unwrap_or(default)))
}

/// Strip every `-I <dir>` / `-I<dir>` from the argv (the public driver's spelling, clang's);
/// the dirs in order. A `-I` with no value is a usage error.
fn split_include(args: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut rest = Vec::with_capacity(args.len());
    let mut dirs = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "-I" {
            i += 1;
            dirs.push(
                args.get(i)
                    .ok_or_else(|| {
                        "pdlang: error: argument to '-I' is missing (expected 1 value)".to_string()
                    })?
                    .clone(),
            );
        } else if let Some(d) = a.strip_prefix("-I").filter(|d| !d.is_empty()) {
            dirs.push(d.to_string());
        } else {
            rest.push(a.clone());
        }
        i += 1;
    }
    Ok((rest, dirs))
}

/// Strip `-fcompat=<hvcc|libpd|pdlang>` from the argv (the public driver's spelling;
/// given at most once). Absent: `pdlang`. A bad value or a repeat is a usage error naming it.
fn split_compat(args: &[String]) -> Result<(Vec<String>, pdparse::CompatMode), String> {
    let mut rest = Vec::with_capacity(args.len());
    let mut compat: Option<pdparse::CompatMode> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-fcompat=") {
            if compat.is_some() {
                return Err("pdlang: error: '-fcompat=' given more than once".to_string());
            }
            compat = Some(pdparse::CompatMode::parse(v).ok_or_else(|| {
                format!(
                    "pdlang: error: {}\npdlang: note: {}",
                    driver::opts::compat_error(v),
                    driver::opts::compat_note(v)
                )
            })?);
        } else {
            rest.push(a.clone());
        }
    }
    Ok((rest, compat.unwrap_or_default()))
}

/// Strip every `-march=<cpu>` and `-mcpu=<cpu>` from the argv (the public driver's spellings,
/// clang's; the last of each wins). The CPU of the native object (`-march=`: `None` = the host's,
/// also for `-march=native`) or of the `-arm` object (`-mcpu=`: `None` = cortex-m4); an unknown
/// CPU, or a flag the command's target does not take, is a usage error in the driver's words
/// (`driver::opts::split_cpu_flags`).
fn split_march(args: &[String], target: Target) -> Result<(Vec<String>, Option<String>), String> {
    let host = inkwell::targets::TargetMachine::get_default_triple()
        .as_str()
        .to_string_lossy()
        .to_string();
    let target = match target {
        Target::Native => driver::opts::Target::Native,
        Target::Wasm => driver::opts::Target::Wasm,
        Target::Arm => driver::opts::Target::Arm,
    };
    driver::opts::split_cpu_flags(args, target, &host)
}

/// Strip `--noise-seed <s1[,s2..]>` (or `--noise-seed=<..>`) from the argv.
/// Returns the remaining args and the parsed seeds: the integers hvcc wrote into
/// its generated C (`cRandom_init(.., seed)`, printed by
/// `harness.py --hvcc-seed S --print-hvcc-seeds`), one per `noise~` in file
/// order. pdlang never re-derives them.
fn split_noise_seed(args: &[String]) -> Result<(Vec<String>, Option<Vec<i64>>), String> {
    split_seed_flag(args, "--noise-seed")
}

/// Strip `<flag> <s1[,s2..]>` (or `<flag>=<..>`) from the argv (`--noise-seed`,
/// `--random-seed`). `--random-seed` takes the seeds hvcc's generated C passes to `cRandom_init` for
/// each user `random` box, in file order (the harness reads them from hvcc's own C, never derives them).
fn split_seed_flag(args: &[String], flag: &str) -> Result<(Vec<String>, Option<Vec<i64>>), String> {
    let mut out = Vec::new();
    let mut seeds: Option<Vec<i64>> = None;
    let mut i = 0;
    let eq = format!("{}=", flag);
    while i < args.len() {
        let a = &args[i];
        let val = if a == flag {
            i += 1;
            Some(
                args.get(i)
                    .ok_or_else(|| format!("{} needs a value (s1[,s2..])", flag))?
                    .clone(),
            )
        } else {
            a.strip_prefix(eq.as_str()).map(|v| v.to_string())
        };
        match val {
            Some(v) => {
                if seeds.is_some() {
                    return Err(format!("{} given more than once", flag));
                }
                let parsed: Result<Vec<i64>, _> =
                    v.split(',').map(|t| t.trim().parse::<i64>()).collect();
                seeds = Some(parsed.map_err(|e| format!("bad {} '{}': {}", flag, v, e))?);
            }
            None => out.push(a.clone()),
        }
        i += 1;
    }
    Ok((out, seeds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(a: &[&str]) -> Vec<String> {
        std::iter::once("pdlang")
            .chain(a.iter().copied())
            .map(String::from)
            .collect()
    }

    /// The internal commands used wrongly (a missing argument, an unknown
    /// `dev` command) exit 2; the driver's command-line errors (no input, an option it does not
    /// know, a second input file, a deleted command name) exit 1; `--help` / `-h` / `--help-all` exit 0. None
    /// writes a file. Run in-process from a fresh, empty working directory (one test: the cwd is
    /// process-global), so any relative output path a regressed command took (as `--help` / `-o`
    /// once were) would land in that directory.
    #[test]
    fn usage_paths_exit_codes_and_write_nothing() {
        let _g = crate::driver::tests::CWD
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdlang_cli_usage_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        /// Puts the working directory back when dropped, also when `run` panics.
        struct Back(PathBuf);
        impl Drop for Back {
            fn drop(&mut self) {
                let _ = std::env::set_current_dir(&self.0);
            }
        }
        let back = Back(std::env::current_dir().unwrap());
        std::env::set_current_dir(&dir).unwrap();
        let cases: &[(&[&str], u8)] = &[
            (&[], 1),
            (&["--help"], 0),
            (&["-h"], 0),
            (&["--help-all"], 0),
            (&["-o"], 1),
            (&["out.o"], 1),
            (&["frobnicate", "x.pd", "y.o"], 1),
            (&["render-emit", "a.o", "a.ll"], 1),
            (&["render-emit-wasm", "a.o", "a.ll"], 1),
            (&["render-emit-arm", "a.o", "a.ll"], 1),
            (&["render-emit-patch", "x.pd", "a.o", "a.ll"], 1),
            (&["render-emit-mul"], EXIT_USAGE),
            (&["render-emit-ctx-arm", "x.pd"], EXIT_USAGE),
            (&["dev"], EXIT_USAGE),
            // `-fhost-gui` in hvcc mode is refused before the (missing) patch is read: a usage error, not 13.
            (&["-fhost-gui", "-fcompat=hvcc", "x.pd", "-o", "y.o"], 1),
            (&["-fcompat=hvcc", "-fhost-gui", "x.pd", "-o", "y.o"], 1),
            (
                &[
                    "render-emit-ctx",
                    "x.pd",
                    "y.o",
                    "-fhost-gui",
                    "-fcompat=hvcc",
                ],
                EXIT_USAGE,
            ),
            (
                &[
                    "render-emit-ctx",
                    "x.pd",
                    "y.o",
                    "-fcompat=hvcc",
                    "-fhost-gui",
                ],
                EXIT_USAGE,
            ),
            (
                &["dev", "queue-diag", "x.pd", "-fhost-gui", "-fcompat=hvcc"],
                EXIT_USAGE,
            ),
        ];
        let codes: Vec<u8> = cases.iter().map(|(c, _)| run(&argv(c))).collect();
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        drop(back);
        let _ = std::fs::remove_dir_all(&dir);
        for ((c, want), code) in cases.iter().zip(&codes) {
            assert_eq!(code, want, "argv {:?}", c);
        }
        assert!(left.is_empty(), "usage paths wrote files: {:?}", left);
    }

    /// The render commands take `-fcompat=` anywhere, default pdlang,
    /// a bad value or a repeat is a usage error (exit 2).
    #[test]
    fn fcompat_is_stripped_from_render_argv() {
        let a = argv(&["render-emit-mul", "x.pd", "-fcompat=libpd", "y.o"]);
        let (rest, c) = split_compat(&a).unwrap();
        assert_eq!(rest, argv(&["render-emit-mul", "x.pd", "y.o"]));
        assert_eq!(c, pdparse::CompatMode::Libpd);
        // pdlang, on both render commands.
        for cmd in ["render-emit-mul", "render-emit-ctx"] {
            let (rest, c) = split_compat(&argv(&[cmd, "-fcompat=pdlang", "x.pd", "y.o"])).unwrap();
            assert_eq!(rest, argv(&[cmd, "x.pd", "y.o"]));
            assert_eq!(c, pdparse::CompatMode::Pdlang);
        }
        let (_, c) = split_compat(&argv(&["render-emit-mul", "x.pd", "y.o"])).unwrap();
        assert_eq!(c, pdparse::CompatMode::Pdlang); // the default
        let e = split_compat(&argv(&["render-emit-mul", "-fcompat=pdx"])).unwrap_err();
        assert!(e.contains("invalid value 'pdx' in '-fcompat=pdx'"), "{}", e);
        let e = split_compat(&argv(&["-fcompat=libpd", "-fcompat=hvcc"])).unwrap_err();
        assert!(e.contains("given more than once"), "{}", e);
        // The old spelling `pd` is refused and names `libpd`.
        let e = split_compat(&argv(&["render-emit-mul", "x.pd", "-fcompat=pd"])).unwrap_err();
        assert!(e.contains("it was renamed 'libpd'"), "{}", e);
        assert!(e.contains(driver::opts::COMPAT_VALUES_NOTE), "{}", e);
        // `owl` is refused with the note that names the OWL build's flags.
        for cmd in ["render-emit-mul", "render-emit-ctx"] {
            let e = split_compat(&argv(&[cmd, "x.pd", "y.o", "-fcompat=owl"])).unwrap_err();
            assert_eq!(
                e,
                "pdlang: error: invalid value 'owl' in '-fcompat=owl'\npdlang: note: the OWL build \
                 is -fcompat=pdlang or -fcompat=hvcc with --target=thumbv7em-none-eabihf \
                 -fmath=host -fprecision=single -ffast-math"
            );
            assert_eq!(
                run(&argv(&[cmd, "x.pd", "y.o", "-fcompat=owl"])),
                EXIT_USAGE
            );
        }
        assert_eq!(
            run(&argv(&["render-emit-mul", "x.pd", "y.o", "-fcompat=bad"])),
            EXIT_USAGE
        );
    }

    /// `--version` exits 0.
    #[test]
    fn version_exits_0() {
        assert_eq!(run(&argv(&["--version"])), 0);
    }

    /// `--random-seed` is stripped like `--noise-seed` (both forms), signed C ints, given once.
    #[test]
    fn random_seed_flag_is_parsed_like_noise_seed() {
        let a = argv(&[
            "render-emit-ctx",
            "x.pd",
            "--random-seed",
            "1,-2",
            "y.o",
            "--noise-seed=3",
        ]);
        let (rest, n) = split_noise_seed(&a).unwrap();
        let (rest, r) = split_seed_flag(&rest, "--random-seed").unwrap();
        assert_eq!(rest, argv(&["render-emit-ctx", "x.pd", "y.o"]));
        assert_eq!(n, Some(vec![3]));
        assert_eq!(r, Some(vec![1, -2]));
        let twice = argv(&["--random-seed=1", "--random-seed=2"]);
        assert!(split_seed_flag(&twice, "--random-seed")
            .unwrap_err()
            .contains("more than once"));
        assert!(split_seed_flag(&argv(&["--random-seed"]), "--random-seed").is_err());
    }

    /// The usage text lists every command `run` dispatches.
    #[test]
    fn usage_lists_every_command() {
        let u = usage();
        for c in [
            "render-emit-mul ",
            "render-emit-mul-wasm",
            "render-emit-mul-arm",
            "render-emit-ctx ",
            "render-emit-ctx-wasm",
            "render-emit-ctx-arm",
            "--version",
        ] {
            assert!(u.contains(c), "usage lacks `{}`:\n{}", c, u);
        }
    }

    /// A missing patch file is a read error (13), not a usage error, and still
    /// writes no output.
    #[test]
    fn missing_patch_is_rc_13() {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdlang_cli_missing_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let o = dir.join("x.o");
        let rc = run(&argv(&[
            "render-emit-mul",
            dir.join("nope.pd").to_str().unwrap(),
            o.to_str().unwrap(),
        ]));
        let exists = o.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(rc, 13);
        assert!(!exists);
    }

    /// S3: a patch the front end rejects is still rc 14 (`PARSE FAILED`) and writes no output.
    #[test]
    fn rejected_patch_is_rc_14() {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdlang_cli_reject_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pd = dir.join("bad.pd");
        std::fs::write(&pd, "#N canvas 0 0 1 1 10;\n#X connect 0 x 0 0;\n").unwrap();
        let o = dir.join("x.o");
        let rc = run(&argv(&[
            "render-emit-mul",
            pd.to_str().unwrap(),
            o.to_str().unwrap(),
        ]));
        let exists = o.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(rc, 14);
        assert!(!exists);
    }

    /// `--host-receive=<names>` (repeatable, comma lists) and `--host-receive-all` are stripped anywhere; an empty name is
    /// a usage error. The render commands and `dev queue-diag` take the public driver's rule: only the names listed (beside
    /// the receives exposed by themselves), every receive with `--host-receive-all`.
    #[test]
    fn host_receive_flags_are_stripped_from_render_argv() {
        let a = argv(&[
            "render-emit-ctx",
            "--host-receive=a,b",
            "x.pd",
            "y.o",
            "--host-receive=c",
        ]);
        let (rest, h) = split_host_receive(&a).unwrap();
        assert_eq!(rest, argv(&["render-emit-ctx", "x.pd", "y.o"]));
        assert_eq!(h.names, vec!["a", "b", "c"]);
        assert_eq!(h.public(), Some(vec!["a".into(), "b".into(), "c".into()]));
        let (_, h) =
            split_host_receive(&argv(&["--host-receive=a", "--host-receive-all"])).unwrap();
        assert_eq!(h.public(), None);
        let (_, h) = split_host_receive(&argv(&["render-emit-ctx", "x.pd"])).unwrap();
        assert_eq!(h.public(), Some(Vec::new()));
        for bad in [
            "--host-receive=",
            "--host-receive=a,,b",
            "--host-receive=a,",
        ] {
            assert!(split_host_receive(&argv(&[bad])).is_err(), "{}", bad);
            assert_eq!(
                run(&argv(&["render-emit-ctx", "x.pd", "y.o", bad])),
                EXIT_USAGE,
                "{}",
                bad
            );
        }
    }

    /// The render commands take the public driver's receive rule: a plain `[r pin]` nothing sends to is not a
    /// `pdlang_send` target with no flag nor with a `--host-receive` that names another receive; it is one with
    /// `--host-receive-all` and with `--host-receive=pin`.
    #[test]
    fn render_emit_takes_the_public_receive_rule() {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdlang_cli_hostrecv_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pd = dir.join("p.pd");
        std::fs::write(
            &pd,
            "#N canvas 0 0 450 300 12;\n#X obj 30 30 r pin;\n#X obj 30 60 print got;\n#X obj 200 30 osc~ 440;\n\
             #X obj 200 80 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        )
        .unwrap();
        let ll = |flags: &[&str]| -> String {
            let o = dir.join("x.o");
            let l = dir.join("x.ll");
            let mut a = vec![
                "render-emit-ctx",
                pd.to_str().unwrap(),
                o.to_str().unwrap(),
                l.to_str().unwrap(),
            ];
            a.extend_from_slice(flags);
            assert_eq!(run(&argv(&a)), 0, "{:?}", flags);
            std::fs::read_to_string(&l).unwrap()
        };
        // `pin`'s descriptor entry (a type-4 receive in), the index `pdlang_send` addresses it by
        let entry = |ir: &str| {
            ir.lines()
                .any(|l| l.starts_with("@pi.") && l.contains("c\"pin\\00\""))
        };
        // Every ctx object defines `pdlang_send`; without a host receiver it is the stub, one `ret i32 0`.
        let send_stub = |ir: &str| -> bool {
            let mut body = ir
                .lines()
                .skip_while(|l| !(l.starts_with("define ") && l.contains("@pdlang_send(")))
                .skip(1)
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.ends_with(':'));
            assert!(ir.contains("@pdlang_send("), "pdlang_send defined");
            body.next() == Some("ret i32 0") && body.next() == Some("}")
        };
        let plain = ll(&[]);
        let all = ll(&["--host-receive-all"]);
        let named = ll(&["--host-receive=pin"]);
        let other = ll(&["--host-receive=other"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!entry(&plain) && send_stub(&plain));
        assert!(!entry(&other) && send_stub(&other));
        assert!(!send_stub(&all) && entry(&all));
        assert!(!all.contains("@pdlang_send_message("));
        assert!(!send_stub(&named) && entry(&named));
    }

    /// `split_opt_level` removes every `-O0..-O3` wherever it stands and keeps the last one's level (`-O0` too);
    /// without one the level is the mid-end's default, and any other `-O` word stays in the argv.
    #[test]
    fn split_opt_level_takes_the_last_level() {
        let (rest, o) = split_opt_level(&argv(&["render-emit-ctx", "x.pd", "-O0", "y.o"]));
        assert_eq!(rest, argv(&["render-emit-ctx", "x.pd", "y.o"]));
        assert_eq!(o, 0);
        let (rest, o) = split_opt_level(&argv(&["-O3", "render-emit-ctx", "x.pd", "y.o", "-O0"]));
        assert_eq!(rest, argv(&["render-emit-ctx", "x.pd", "y.o"]));
        assert_eq!(o, 0, "the last -O wins");
        let (_, o) = split_opt_level(&argv(&["render-emit-ctx", "-O0", "x.pd", "-O1", "y.o"]));
        assert_eq!(o, 1, "the last -O wins");
        let (rest, o) = split_opt_level(&argv(&["render-emit-ctx", "x.pd", "y.o"]));
        assert_eq!(rest, argv(&["render-emit-ctx", "x.pd", "y.o"]));
        assert_eq!(o, midend::DEFAULT_LEVEL);
        let (rest, o) = split_opt_level(&argv(&["render-emit-ctx", "x.pd", "-O4", "-Os", "y.o"]));
        assert_eq!(
            rest,
            argv(&["render-emit-ctx", "x.pd", "-O4", "-Os", "y.o"])
        );
        assert_eq!(o, midend::DEFAULT_LEVEL);
    }

    /// `render-emit-ctx ... -O0` writes the lowering's IR unoptimised: its scalar `alloca`s stay, where the default
    /// `-O2` promotes them (and a later `-O0` overrides an earlier `-O2`).
    #[test]
    fn split_opt_level_o0_render_keeps_the_allocas() {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdlang_cli_opt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pd = dir.join("p.pd");
        std::fs::write(
            &pd,
            "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 lop~ 900;\n#X obj 30 90 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        )
        .unwrap();
        let ll = |flags: &[&str]| -> String {
            let o = dir.join("x.o");
            let l = dir.join("x.ll");
            let mut a = vec![
                "render-emit-ctx",
                pd.to_str().unwrap(),
                o.to_str().unwrap(),
                l.to_str().unwrap(),
            ];
            a.extend_from_slice(flags);
            assert_eq!(run(&argv(&a)), 0, "{:?}", flags);
            std::fs::read_to_string(&l).unwrap()
        };
        // Scalar allocas (a loop counter): an array alloca (the block pointers `pdlang_process` passes) stays at -O2.
        let allocas = |ir: &str| {
            ir.lines()
                .filter(|l| l.contains(" = alloca ") && !l.contains(" = alloca ["))
                .count()
        };
        let o0 = ll(&["-O0"]);
        let o2_then_o0 = ll(&["-O2", "-O0"]);
        let o2 = ll(&["-O2"]);
        let default = ll(&[]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(allocas(&o0) > 0, "-O0 keeps the allocas:\n{o0}");
        assert_eq!(allocas(&o2_then_o0), allocas(&o0));
        assert_eq!(allocas(&o2), 0, "-O2 promotes the allocas:\n{o2}");
        assert_eq!(allocas(&default), 0, "the default is -O2:\n{default}");
    }
}
