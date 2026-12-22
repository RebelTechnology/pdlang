//! Command-line parsing of the public driver (`pdlang [options] <file.pd>`), clang's conventions.
//!
//! The grammar is small and strict: every argument is either an option listed in [`HELP_ALL`] or the
//! one input file. An unknown option, a missing option value, a second input file and a missing
//! input are errors (`pdlang: error: ...`, exit 1) before anything is read or written.

/// What the driver is asked to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// `-c` (the default): an object file, or with `-emit-llvm` bitcode.
    Object,
    /// `-S`: assembly, or with `-emit-llvm` textual LLVM IR.
    Assembly,
}

/// The `--target` of a compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// The host (the default).
    Native,
    /// `wasm32-unknown-unknown`.
    Wasm,
    /// `thumbv7em-none-eabihf` (Cortex-M4F, or the M7 with `-mcpu=cortex-m7`; hard-float calling
    /// convention).
    Arm,
}

/// A parsed compile request.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Options {
    pub(crate) input: String,
    /// `-o`; `None` = `<input stem>.<ext>` in the current directory.
    pub(crate) output: Option<String>,
    pub(crate) action: Action,
    pub(crate) emit_llvm: bool,
    /// `-Xclang -disable-llvm-passes` (or `-disable-llvm-optzns`), with `-emit-llvm` only: write the module
    /// as the mid-end pipeline receives it (`pdlang_codegen::midend::prepare`), before the pipeline and
    /// before code generation.
    pub(crate) disable_llvm_passes: bool,
    /// The `-mllvm <option>` values but `-print-pipeline-passes`, in order: LLVM's own options, which
    /// the compile sets in a child process (`super::compile_in_child`).
    pub(crate) llvm_args: Vec<String>,
    /// `-Rpass=<regex>`, `-Rpass-missed=<regex>`, `-Rpass-analysis=<regex>`, the last of each, in
    /// [`REMARK_FLAGS`] order: the passes whose optimisation remarks LLVM prints ([`Options::llvm_options`]).
    pub(crate) remarks: [Option<String>; 3],
    pub(crate) target: Target,
    /// The target's LLVM CPU. On the native target `-march=<cpu>` (the last one wins), with that
    /// CPU's default features; `None` = the host's CPU and features (no flag, or `-march=native`).
    /// On the thumbv7em target `-mcpu=<cpu>` (the last one wins), one of
    /// [`pdlang_codegen::ARM_CPUS`]; `None` = cortex-m4.
    pub(crate) cpu: Option<String>,
    /// `-O<n>` / `-Os` (`pdlang_codegen::midend::OS_LEVEL`), the last one: the mid-end level
    /// (`pdlang_codegen::midend`); `None` means -O2 (docs/CLI.md, [`Options::opt_level`]).
    pub(crate) opt_level: Option<u8>,
    /// `-g`: accepted and recorded; no debug information is emitted yet.
    pub(crate) debug: bool,
    pub(crate) verbose: bool,
    /// `-MD`.
    pub(crate) depfile: bool,
    /// `-MF <file>` (requires `-MD`).
    pub(crate) depfile_path: Option<String>,
    /// `-emit-header[=<file>]`: `Some(None)` = the default path.
    pub(crate) emit_header: Option<Option<String>>,
    /// `-fdiagnostics-format=json`.
    pub(crate) diag_json: bool,
    /// `--max-sample-rate`: the highest rate the build is sized for: every `delwrite~` table's
    /// capacity, each C external's heap and pdlang mode's `osc-1word` bound.
    pub(crate) max_sample_rate: Option<u32>,
    /// `--text-line-cap`: the most lines a `text` written at run time holds.
    pub(crate) text_line_cap: usize,
    /// `--max-pending-messages`: the largest pool of a run-time queue delay (libpd / pdlang mode).
    pub(crate) max_pending_messages: u32,
    /// `--max-message-depth`: the most nested outlet calls of one event in a message loop (libpd / pdlang mode);
    /// `None` = the target's default ([`Options::max_message_depth`]).
    pub(crate) max_message_depth_flag: Option<u32>,
    /// `--host-atoms=float|all`: the host messages a pd-mode host receiver takes (default `all`).
    pub(crate) host_atoms: pdlang_control::control::HostAtoms,
    /// The host ABI's settings: `--max-host-pending=K`, `--max-host-atoms=N`, the `--host-send` names.
    pub(crate) host_opts: pdlang_control::control::HostOpts,
    /// `--host-receive=<name>[,<name>...]`, every one in command-line order: the plain receives exposed to the host.
    pub(crate) host_receives: Vec<String>,
    /// `--host-receive-all`: expose every connected plain receive (hvcc's and libpd's rule).
    pub(crate) host_receive_all: bool,
    /// `--noise-seed` / `--random-seed`: the seeds hvcc's generated C passes to `cRandom_init`.
    pub(crate) noise_seeds: Option<Vec<i64>>,
    pub(crate) random_seeds: Option<Vec<i64>>,
    /// `-fcompat=hvcc|libpd|pdlang` (docs/DESIGN-compat.md); default `pdlang`.
    pub(crate) compat: pdlang_front::pdparse::CompatMode,
    /// `-I <dir>` / `-I<dir>`: abstraction folders, in command-line order.
    pub(crate) include: Vec<String>,
    /// `--ext-path=<dir>` / `--ext-path <dir>`: the folders searched for C external descriptors
    /// (`<class>.desc`), in command-line order, before the built-in ones.
    pub(crate) ext_path: Vec<String>,
    /// `-fembed-files` / `-fno-embed-files`, the last one (default off): embed every sound file a load-time
    /// `soundfiler read` names (docs/DESIGN-soundfiler.md section 6).
    pub(crate) embed_all: bool,
    /// `--embed-file=<file>`, in command-line order: embed the reads that find this file.
    pub(crate) embed_files: Vec<String>,
    /// `-ffast-math` / `-ffinite-math-only`, the last of them and their `-fno-*` forms winning: the
    /// flag that turned it on, `None` = off. Its one effect: in hvcc mode the maxnum / minnum
    /// calls get `nnan` (`pdlang_codegen::compile::mark_minmax_nnan`).
    /// [`Options::finite_math_only`] is the resolved state.
    pub(crate) finite_math: Option<String>,
    /// `-fmath=host` (the last `-fmath=` wins; default `libm`): the transcendental maths calls
    /// the host's `pdlang_*` imports (`pdlang_codegen::compile::hostmath`).
    pub(crate) math_host: bool,
    /// `-fprecision=<double|single>`, the last one; `None` = not given (double in the pd modes).
    /// [`Options::precision`] is the resolved value.
    pub(crate) precision_flag: Option<pdlang_front::pdparse::Precision>,
    /// `-fsample-unroll=<1|2|4|8>`, the last one; `None` = not given. [`Options::sample_unroll`] is
    /// the resolved value: the most the mid-end runtime-unrolls a sample loop by on thumbv7em
    /// (`pdlang_codegen::midend::run_unroll`); other targets ignore it.
    pub(crate) sample_unroll_flag: Option<u8>,
    /// `--host-block-multiple=<K>`, the last one; 1 = not given: the multiple the host promises every call's
    /// frame count is (`pdlang_codegen::compile::Request::host_block_multiple`).
    pub(crate) host_block_multiple: u32,
    /// `-fextrt=<embed|external>`, the last one; `Auto` = not given: how a `-c` object of a patch
    /// with C externals carries their runtime (`pdlang_codegen::compile::ExtrtMode`).
    pub(crate) extrt: pdlang_codegen::compile::ExtrtMode,
    /// `--symbol-prefix=<id>` (the last one wins): prepended to the names of the entry points the
    /// object DEFINES (`pdlang_init`, ...), so two objects compiled with different prefixes link
    /// into one binary without colliding. Empty (the default, no flag): today's names, so default
    /// output is bit-identical. A C-identifier-safe value (letters, digits, underscore; not
    /// starting with a digit); an invalid value is a `UsageError`. The host-DEFINED hooks
    /// (`pdlang_host_print` / `pdlang_host_print_str` / `pdlang_host_send`) and `-fmath=host`'s imports are never
    /// prefixed.
    pub(crate) sym_prefix: String,
    /// `-W<name>`, `-Wno-<name>`, `-Werror[=<name>]`, `-Wno-error[=<name>]`: what each warning is.
    pub(crate) warn: WarnOptions,
    /// `-ferror-limit=<n>` (clang's flag, the last one wins): the most lowering refusals one compile reports before it
    /// stops with clang's `too many errors emitted` line; 0 = no limit. Default [`DEFAULT_ERROR_LIMIT`].
    pub(crate) error_limit: usize,
}

/// The default of `-ferror-limit=` (clang's).
pub(crate) const DEFAULT_ERROR_LIMIT: usize = 20;

/// What a warning is in this compile ([`WarnOptions::level`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WarnLevel {
    /// `-Wno-<name>`: not printed.
    Ignored,
    Warning,
    /// `-Werror` / `-Werror=<name>`: printed as an error; the compile fails.
    Error,
}

/// The warning options of the command line, as clang reads them: every warning is on and not an error by
/// default; for one name the last of its `-W<name>` / `-Wno-<name>` / `-Werror=<name>` (which also turns it on) /
/// `-Wno-error=<name>` wins, and a name's own error setting beats `-Werror` / `-Wno-error` (the last of them).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct WarnOptions {
    /// `-Werror` (true) / `-Wno-error` (false), the last one.
    pub(crate) werror: bool,
    /// Per name: on / off, and error / not an error, as the name's own flags last set them.
    pub(crate) by_name: Vec<(&'static str, Option<bool>, Option<bool>)>,
    /// The `-W` options that name no warning, in command-line order (each one an `unknown-warning-option`).
    pub(crate) unknown: Vec<String>,
}

impl WarnOptions {
    fn entry(&mut self, name: &'static str) -> &mut (&'static str, Option<bool>, Option<bool>) {
        if let Some(i) = self.by_name.iter().position(|e| e.0 == name) {
            return &mut self.by_name[i];
        }
        self.by_name.push((name, None, None));
        self.by_name.last_mut().expect("pushed")
    }

    /// Read one `-W...` argument (`arg` starts with `-W`).
    fn take(&mut self, arg: &str) {
        let named = |s: &str| {
            pdlang_control::control::warn::NAMES
                .iter()
                .map(|(n, _)| *n)
                .find(|n| *n == s)
        };
        let body = &arg[2..];
        match body {
            "error" => self.werror = true,
            "no-error" => self.werror = false,
            // clang's groups: every warning here is in them, and on by default.
            "all" | "extra" | "everything" => {
                for (n, _) in pdlang_control::control::warn::NAMES {
                    self.entry(n).1 = Some(true);
                }
            }
            _ => {
                let (on, err, name) = if let Some(n) = body.strip_prefix("error=") {
                    (Some(true), Some(true), n)
                } else if let Some(n) = body.strip_prefix("no-error=") {
                    (None, Some(false), n)
                } else if let Some(n) = body.strip_prefix("no-") {
                    (Some(false), None, n)
                } else {
                    (Some(true), None, body)
                };
                match named(name) {
                    Some(n) => {
                        let e = self.entry(n);
                        if on.is_some() {
                            e.1 = on;
                        }
                        if err.is_some() {
                            e.2 = err;
                        }
                    }
                    None => self.unknown.push(arg.to_string()),
                }
            }
        }
    }

    /// What the warning `name` is in this compile.
    pub(crate) fn level(&self, name: &str) -> WarnLevel {
        let (on, err) = self
            .by_name
            .iter()
            .find(|e| e.0 == name)
            .map(|e| (e.1, e.2))
            .unwrap_or((None, None));
        if on == Some(false) {
            WarnLevel::Ignored
        } else if err.unwrap_or(self.werror) {
            WarnLevel::Error
        } else {
            WarnLevel::Warning
        }
    }
}

impl Options {
    /// The precision the compile uses: the last `-fprecision=`, else `double` (which hvcc mode
    /// ignores: it is single precision throughout).
    pub(crate) fn precision(&self) -> pdlang_front::pdparse::Precision {
        self.precision_flag.unwrap_or_default()
    }

    /// The fast-math state the compile uses: on by `-ffast-math` / `-ffinite-math-only` unless a
    /// later `-fno-fast-math` / `-fno-finite-math-only` turned it off.
    pub(crate) fn finite_math_only(&self) -> bool {
        self.finite_math.is_some()
    }

    /// The pd modes' limit on an event's nested outlet calls in a message loop: the last `--max-message-depth=`, else
    /// 128 for the thumbv7em target (an OWL patch's stack holds no 1000 nested calls) and Pd's 1000 for the others.
    pub(crate) fn max_message_depth(&self) -> u32 {
        self.max_message_depth_flag.unwrap_or(match self.target {
            Target::Arm => pdlang_control::control::PD_STACKITER_ARM,
            _ => pdlang_control::control::PD_STACKITER,
        })
    }

    /// The mid-end level of the compile: the last `-O<x>`, else
    /// [`pdlang_codegen::midend::DEFAULT_LEVEL`].
    pub(crate) fn opt_level(&self) -> u8 {
        self.opt_level
            .unwrap_or(pdlang_codegen::midend::DEFAULT_LEVEL)
    }

    /// The sample-loop unroll limit the compile uses: the last `-fsample-unroll=` wherever it is
    /// in the command line, else the level's default
    /// ([`pdlang_codegen::midend::default_sample_unroll`]: 1 at `-Os`, 4 at the others).
    pub(crate) fn sample_unroll(&self) -> u8 {
        self.sample_unroll_flag
            .unwrap_or_else(|| pdlang_codegen::midend::default_sample_unroll(self.opt_level()))
    }

    /// The `-Rpass*` flags given, in [`REMARK_FLAGS`] order: each as written (`-Rpass=licm`) and as LLVM's
    /// option (`-pass-remarks=licm`).
    pub(crate) fn remark_options(&self) -> Vec<(String, String)> {
        REMARK_FLAGS
            .iter()
            .zip(&self.remarks)
            .filter_map(|((flag, llvm), re)| {
                re.as_ref()
                    .map(|re| (format!("{}{}", flag, re), format!("{}{}", llvm, re)))
            })
            .collect()
    }

    /// Every LLVM option the compile sets (in a child process, `super::compile_in_child`): the `-mllvm` values,
    /// then the LLVM option of each `-Rpass*` flag. LLVM keeps the last value of an option given twice, so a
    /// `-Rpass` flag wins over an `-mllvm -pass-remarks` of its own option.
    pub(crate) fn llvm_options(&self) -> Vec<String> {
        let mut v = self.llvm_args.clone();
        v.extend(self.remark_options().into_iter().map(|(_, l)| l));
        v
    }
}

/// clang's optimisation-remark flags, each with the LLVM option it sets: LLVM prints the remarks of the passes whose
/// name the regex matches (LLVM's `DiagnosticHandler`), as LLVM's default printer writes them (docs/CLI.md, the
/// `-Rpass` rows).
pub(crate) const REMARK_FLAGS: [(&str, &str); 3] = [
    ("-Rpass=", "-pass-remarks="),
    ("-Rpass-missed=", "-pass-remarks-missed="),
    ("-Rpass-analysis=", "-pass-remarks-analysis="),
];

/// The index in [`REMARK_FLAGS`] of the flag `arg` is, with its regex or without (`-Rpass`).
fn remark_flag(arg: &str) -> Option<usize> {
    REMARK_FLAGS
        .iter()
        .position(|(f, _)| arg.starts_with(f) || arg == f.trim_end_matches('='))
}

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Parsed {
    /// `--help` / `-h`: [`HELP`].
    Help,
    /// `--help-all`: [`HELP_ALL`].
    HelpAll,
    Version,
    /// `-print-pipeline-passes` (or `-mllvm -print-pipeline-passes`): print the mid-end pipeline of this
    /// `-O` level (`pdlang_codegen::midend::pipeline`) and compile nothing, as clang and `opt` do.
    PrintPipeline(u8),
    Compile(Box<Options>),
}

/// A command-line error: `pdlang: error: <message>` plus optional `pdlang: note:` lines.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsageError {
    pub(crate) message: String,
    pub(crate) notes: Vec<String>,
}

fn err(message: impl Into<String>) -> UsageError {
    UsageError {
        message: message.into(),
        notes: Vec::new(),
    }
}

/// The most lines of [`HELP`] and the most columns of one of its lines: one 80 x 24 terminal screen (a unit
/// test holds the text to it).
#[cfg(test)]
pub(crate) const HELP_SCREEN: (usize, usize) = (24, 80);

/// The text of `pdlang --help` / `-h` (standard output, exit 0): the everyday options in groups and a few
/// examples, in one 80 x 24 screen (`HELP_SCREEN`). Every option is in [`HELP_ALL`].
pub(crate) const HELP: &str = "\
USAGE: pdlang [options] <file.pd>
Compiles one patch to an object file. The everyday options (docs/CLI.md):
Input and output:
  -o <file>               Write the output to <file> (default: <input stem>.o)
  -c, -S, -emit-llvm      An object file (the default), assembly or LLVM IR
  -I <dir>                Add a folder searched for abstractions (repeatable)
  -emit-header[=<file>]   Also write a C header for the object
Optimisation:
  -O0, -O1, -O2, -O3, -Os The optimisation level (default -O2)
  --target=<triple>       wasm32, thumbv7em-none-eabihf or the host (default)
Modes:
  -fcompat=<hvcc|libpd|pdlang>  hvcc, vanilla Pd or pdlang (the default)
Warnings:
  -W<name>, -Wno-<name>   Turn a warning on or off; -Werror: every one an error
Host exposure:
  --host-receive=<name>   Expose this plain receive to the host (repeatable)
  --host-receive-all      Expose every connected plain receive
  --host-send=<name>      Pass the messages sent to <name> to the host
EXAMPLES:
  pdlang patch.pd                       (writes patch.o for this host)
  pdlang -fcompat=hvcc -O3 -o fx.o fx.pd
  pdlang --target=thumbv7em-none-eabihf -Os -emit-header pedal.pd
Every option: pdlang --help-all. Also -v, --version, -h, --help.
";

/// The text of `pdlang --help-all` (standard output, exit 0): every option, the full reference.
pub(crate) const HELP_ALL: &str = "\
OVERVIEW: pdlang - a compiler for Pure Data patches

USAGE: pdlang [options] <file.pd>

Compiles one patch to an object file (-c, the default), to assembly (-S) or to LLVM IR
(-emit-llvm). The object exports pdlang's persistent-state ABI: pdlang_ctx_size,
pdlang_init and pdlang_process, plus pdlang_send, pdlang_param_info and
pdlang_process_in when the patch has host messages, parameters or audio input
(docs/STATE-ABI.md). No flag selects another ABI. -emit-header writes a C header that
declares the entry points of the object. There is no link step.

The sample rate and the block size are not compile options: the host passes the sample
rate to pdlang_init and a block size to every pdlang_process call.

OPTIONS:
  -c                      Compile to an object file (the default).
  -S                      Compile to assembly. With -emit-llvm: textual LLVM IR.
  -emit-llvm              Emit LLVM IR. With -c: bitcode (.bc). With -S: text (.ll).
  -o <file>               Write the output to <file>. With -S, '-' is standard output.
                          Default: the input's name with .o, .s, .bc or .ll, in the
                          current directory.
  -I <dir>                Add <dir> to the folders searched for abstractions (repeatable;
                          also -I<dir>). They are searched after the patch's own folder and
                          its declare -path folders: in order (libpd, pdlang), or last
                          first as hvcc's -p (hvcc). A <dir> that does not exist is ignored.
  --ext-path=<dir>        Add <dir> to the folders searched for C external descriptors
                          (repeatable; also --ext-path <dir>): a box of a class the patch
                          names is lowered from the first <dir>/<class>.desc found, in order,
                          before the built-in descriptors; one that replaces a built-in one is
                          warned about. libpd and pdlang mode (hvcc mode refuses externals).
                          A <dir> that does not exist is an error. -emit-header names each
                          class's setup symbol and its descriptor's library line, to link.
  --target=<triple>       wasm32, thumbv7em-none-eabihf (Cortex-M4F or -M7, hard float), or
                          the host triple (the default).
  -march=<cpu>            The CPU of the host target: an LLVM CPU name (x86-64, haswell, ...)
                          with its own default features, or native (the default: this host's
                          CPU and features). Not with another --target.
  -mcpu=<cpu>             The CPU of the thumbv7em-none-eabihf target: cortex-m4 (the default:
                          FPv4-SP-D16, the OWL2) or cortex-m7 (FPv5-D16, the OWL3). Not with
                          another --target.
  -O0, -O1, -O2, -O3, -Os The LLVM IR optimisation level (the last one wins). -O0 runs no
                          optimisation pipeline; -O1..-O3 run LLVM's default<O1>..<O3>. The
                          default is -O2. -Os optimises for size, as clang's -Os: the -O2
                          pipeline with every function marked optsize, no full-tick copy of
                          a tick run's loop, and -fsample-unroll=1 unless one is given.
  -print-pipeline-passes  Print the -O level's LLVM pass pipeline, as opt -passes= takes it,
                          and compile nothing (also -mllvm -print-pipeline-passes). -O0: an
                          empty line.
  -mllvm <option>         Pass <option> to LLVM's own option parser, as clang does (repeatable,
                          in order; -mllvm -help-list-hidden lists them): it acts on the mid-end
                          and the code generator. An option LLVM does not take is an error.
  -Rpass=<regex>          Print LLVM's optimisation remarks of the passes whose name matches
                          <regex>: what each did (-Rpass=), did not do (-Rpass-missed=) or
  -Rpass-missed=<regex>   found in its analysis (-Rpass-analysis=), as clang does (the last
  -Rpass-analysis=<regex> of each wins). Each is LLVM's own line on standard error,
                          'remark: <unknown>:0:0: <message>'; the object does not change.
  -Xclang -disable-llvm-passes
                          With -emit-llvm: write the module as that pipeline receives it,
                          before the pipeline and the code generator (also
                          -Xclang -disable-llvm-optzns).
  -g                      Accepted. No debug information is emitted yet.
  -MD                     Write a make dependency file next to the output (<output>.d):
                          the patch and every abstraction it loads.
  -MF <file>              With -MD, write the dependency file to <file>.
  -emit-header[=<file>]   Also write a C header for the object (default: the output's
                          name with .h).
  -fdiagnostics-format=<clang|json>
                          Diagnostics as 'file:line:col: error: message' (the default) or
                          as one line of JSON on standard error.
  -ferror-limit=<n>       Stop after <n> refused objects (default 20; 0: no limit). A compile
                          reports every object the lowering refuses, not only the first, and
                          ends with a count ('2 errors generated.'); a refused patch another
                          -fcompat mode builds says so in a help line.
  -W<name>, -Wno-<name>   Turn the warning <name> on (the default for every warning) or off.
                          Each warning names itself as [-W<name>]; docs/CLI.md lists them.
  -Werror, -Werror=<name> Make every warning, or <name>, an error: the compile fails and
                          writes nothing. -Wno-error=<name> keeps <name> a warning, -Wno-error
                          undoes -Werror. For one name the last of its flags wins.
  -fcompat=<hvcc|libpd|pdlang>
                          Which reference to follow where vanilla Pd and hvcc differ: pdlang
                          (the default: libpd mode with faster kernels that stay virtually
                          indistinguishable from vanilla Pd; none yet), libpd (vanilla Pd
                          0.56-5's kernels and rules) or hvcc (hvcc's output).
  -ffast-math, -ffinite-math-only
                          With -fcompat=hvcc: assume max~, min~ and clip~ never see a
                          NaN (LLVM's nnan on their maxnum / minnum), so a Cortex-M4F
                          computes them inline instead of calling fmaxf / fminf. The output
                          differs only where a NaN reaches them. Nothing else changes; the pd
                          modes ignore it with a warning. Off by default; -fno-fast-math and
                          -fno-finite-math-only turn it off (the last flag wins).
  -fmath=<libm|host>      Where the transcendental maths (exp, log, pow, sin, cos, ...) comes
                          from: libm and LLVM's intrinsics, inline (the default), or the host:
                          the object calls pdlang_<libm name> (pdlang_expf, pdlang_pow, ...),
                          with libm's signature, and the host defines each one (-emit-header
                          declares them).
  -fprecision=<double|single>
                          The width of the maths that vanilla Pd computes in double (libpd and
                          pdlang mode): double, as Pd (the default), or single: binary32, Pd's
                          formula with float constants and the float libm function. Faster on
                          a single-precision FPU (Cortex-M4F); the output is close to Pd's, not
                          exact. Time (the queue's, line's, delays') stays double. hvcc mode is
                          single precision already:
                          single changes nothing there and double is an error.
  -fsample-unroll=<1|2|4|8>
                          On thumbv7em: the most a per-sample loop is unrolled by, 1 (rolled;
                          the default at -Os), 2, 4 (the default; LLVM's own choice for
                          Cortex-M) or 8 (about twice the loop code of 4). Unrolling makes
                          the loop faster and the code larger; a loop LLVM would not unroll
                          stays rolled. Other targets ignore it.
  --host-block-multiple=<K>
                          The host promises that every pdlang_process call's frame count is a
                          multiple of <K>: 1 (no promise, the default), 2, 4, 8, 16, 32 or 64.
                          A sample loop then needs no remainder code when <K> is a multiple
                          of its unroll count (thumbv7em: smaller code). A call that breaks
                          the promise renders only its frames up to the last multiple of <K>.
  -fextrt=<embed|external>
                          For a patch with C externals, -c: link their runtime into the object
                          (embed; the host links only the class libraries) or import it
                          (external; the host links libpdlang_extrt.a, externals/build.sh
                          --extrt-only). The default is embed on ELF and wasm32 targets when
                          pdlang was built with clang, else external (Mach-O always);
                          -fextrt=embed where it cannot be honoured is an error.
  --embed-file=<file>     Embed this sound file in the object for every soundfiler read at load
                          whose file name finds it (the patch's folder, then each -I folder;
                          libpd and pdlang mode). Repeatable.
  -fembed-files           Embed every sound file a soundfiler reads at load. -fno-embed-files
                          turns it off (the last flag wins). Without either, soundfiler is not
                          built.
  --max-sample-rate=<hz>  The highest rate the build is sized for (default 96000; 48000 for
                          thumbv7em): every delwrite~ table, each C external's heap and
                          pdlang mode's 1-word osc~ bound, Pd's output exactly up to that rate.
  --symbol-prefix=<id>    Prepend <id> to the names of the entry points the object defines
                          (pdlang_init, pdlang_process, ...), so two patches compiled with
                          different prefixes link into one binary without colliding. <id> is a
                          C identifier prefix (letters, digits, underscore; not a leading
                          digit). The default is empty: the names are unchanged. The host hooks
                          pdlang_host_print / pdlang_host_print_str / pdlang_host_send and
                          -fmath=host's imports (pdlang_expf, ...) are never prefixed: the host
                          provides them and coexisting patches share them. -emit-header declares
                          the prefixed entry points and the unprefixed hooks.
  --text-line-cap=<n>     The most lines a text written at run time holds (libpd and pdlang
                          mode), 1..1024; default 64. A write past it is dropped and posts
                          once. The text's state cells and code grow linearly with <n>. No
                          effect in hvcc mode.
  --max-pending-messages=<n>
                          The most pending messages a pipe or delay keeps when no rule bounds
                          them (libpd and pdlang mode), 1..4096 (4096 is the largest);
                          default 256. A message past it is dropped and posts once (warning
                          delay-pool-cap). The pool's state grows by about one word per slot.
                          No effect in hvcc mode, which keeps hvcc's 8 slots.
  --max-message-depth=<n> The most nested outlet calls one event makes in a message loop (libpd
                          and pdlang mode), 1..1000; default Pd's 1000, 128 for
                          thumbv7em-none-eabihf (each nested call is a native call on the
                          device). The call past it posts 'error: stack overflow' and, as in
                          Pd, nothing more is delivered until the event returns. No effect in
                          hvcc mode.
  --host-atoms=<kinds>    The host messages a host receiver takes: all (the default) in libpd
                          and pdlang mode a bang, 1-4 floats, 'symbol S' of a symbol the
                          patch knows, a symbol after the first atom and the selectors its
                          first boxes take, as Pd's [r] passes them on; in hvcc mode a bang
                          into any receiver and, into a receiver of [print]s, hvcc's typed
                          element lists; float only 1-4 floats (a bang only for @hv_event),
                          the smallest pdlang_send, for a host that sends floats only (OWL).
  --max-host-pending=<K>  The most host messages pending at once, 1..65535; default 256.
                          pdlang_send answers 0 for one past it. Each pending node costs
                          about 7 words of ctx, so a host that sends a few messages per
                          block (OWL: 16) saves most of a small patch's ctx.
  --max-host-atoms=<N>    The most atoms of one host message, 1..12; default 4. pdlang_send
                          answers 0 for more; a receiver takes lists of up to N floats and
                          a selector with up to N-1 floats. Each pending node costs N + 1
                          payload words.
  --host-receive=<name>[,<name>...]
                          Expose these plain receives to the host (repeatable): each takes
                          pdlang_send (a bang, 1-4 floats) and has a
                          descriptor entry. A name with $0 ('$0-freq', quoted for the
                          shell) is the root canvas's receive written so ($0 = 1001).
                          Receives with an extern attribute (@hv_param, @hv_event, ...), the
                          MIDI input names and a value GUI's receive nothing sends to are
                          exposed anyway;
                          every other receive is internal, and one nothing in the patch sends
                          to never fires (warning unexposed-receive). A name no receive uses
                          warns (unused-host-receive).
  --host-receive-all      Expose every connected plain receive, as hvcc and libpd do.
  --host-send=<name>[,<name>...]
                          Also pass the messages sent to these names by plain sends (and ';'
                          parts) to the host (repeatable): pdlang_host_send with the name's
                          type-5 descriptor entry, before the in-patch receives, a bang or
                          1-4 floats. A name no send uses warns (unused-host-send).
  -fhost-gui              List the patch's GUI and message boxes by box index (libpd and
                          pdlang mode): the object defines pdlang_box_count and
                          pdlang_box_info, an editor build's box table. Not with
                          -fcompat=hvcc. Off by default.
  --noise-seed=<s1,s2,..> The seeds hvcc passed to cRandom_init for each noise~, in file
                          order, to reproduce an hvcc build. Without it the k-th noise~
                          starts where Pd starts its k-th noise~ (in hvcc mode that value is
                          the seed); a shorter list defaults the rest, a longer one is an error.
  --random-seed=<s1,..>   The same for each random object.
  -v                      Print the version and the target to standard error.
  --version               Print the version and exit.
  -h, --help              Print a short help (the everyday options) and exit.
  --help-all              Print this help (every option) and exit.

EXIT STATUS: 0 on success, 1 on any error. A compile prints nothing on success, apart from
its warnings (a receive nothing sends to; in the pd modes a connection to a missing box,
outlet or inlet, dropped as Pd does; ...), each 'file:line:col: warning: ... [-W<name>]',
and a failed compile leaves no output file.
";

/// The note under an unknown `--sample-rate` / `--block-size`.
const RUN_TIME_NOTE: &str = "the sample rate and the block size are set by the host at run time (pdlang_init, pdlang_process), not when compiling";

/// Is `arg` an option for the sample rate or the block size (`--sample-rate`, `-r 48000`, `--blocksize=64`)?
/// Those are the host's choice at run time, not compile options (the usual first guess of a new user).
fn is_run_time_setting(arg: &str) -> bool {
    let name: String = arg
        .trim_start_matches('-')
        .split('=')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "samplerate" | "sr" | "blocksize" | "bs" | "block"
    )
}

/// Every option name, for the "did you mean" note.
const KNOWN: &[&str] = &[
    "-c",
    "-S",
    "-emit-llvm",
    "-print-pipeline-passes",
    "-mllvm",
    "-Rpass=",
    "-Rpass-missed=",
    "-Rpass-analysis=",
    "-Xclang",
    "-o",
    "-I",
    "--target=",
    "-march=",
    "-mcpu=",
    "-O0",
    "-O1",
    "-O2",
    "-O3",
    "-Os",
    "-g",
    "-MD",
    "-MF",
    "-emit-header",
    "-fdiagnostics-format=",
    "-fcompat=",
    "-fmath=",
    "-fprecision=",
    "-fsample-unroll=",
    "--host-block-multiple=",
    "-fextrt=",
    "-ferror-limit=",
    "--symbol-prefix=",
    "--text-line-cap=",
    "--max-pending-messages=",
    "--max-message-depth=",
    "--host-atoms=",
    "--max-host-pending=",
    "--max-host-atoms=",
    "--host-send=",
    "--host-receive=",
    "--host-receive-all",
    "--ext-path=",
    "--embed-file=",
    "-fembed-files",
    "-fno-embed-files",
    "-fhost-gui",
    "-ffast-math",
    "-fno-fast-math",
    "-ffinite-math-only",
    "-fno-finite-math-only",
    "--max-sample-rate",
    "--noise-seed",
    "--random-seed",
    "-v",
    "--version",
    "--help",
    "--help-all",
    "-h",
];

/// The option an unknown `arg` most likely meant, compared without its leading dashes and its `=value`:
/// the one whose name ends with it (`--sample-rate` -> `--max-sample-rate`) or differs only in case; else
/// the nearest by edit distance (a typo: `--host-recieve` -> `--host-receive`, `-ffast-mat` ->
/// `-ffast-math`), when it is at most 2 edits and at most a third of the name; else none.
pub(crate) fn suggestion(arg: &str) -> Option<&'static str> {
    let bare = arg.split('=').next().unwrap_or(arg).trim_start_matches('-');
    if bare.len() < 3 {
        return None;
    }
    let names = || {
        KNOWN.iter().copied().filter_map(|k| {
            let kb = k.trim_start_matches('-').trim_end_matches('=');
            (kb.len() > 2).then_some((k, kb))
        })
    };
    if let Some((k, _)) =
        names().find(|(_, kb)| kb.ends_with(bare) || kb.eq_ignore_ascii_case(bare))
    {
        return Some(k);
    }
    let typed = bare.to_ascii_lowercase();
    let limit = (typed.chars().count() / 3).min(2);
    names()
        .map(|(k, kb)| (edit_distance(&typed, &kb.to_ascii_lowercase()), k))
        .filter(|&(d, _)| d <= limit)
        .min_by_key(|&(d, _)| d)
        .map(|(_, k)| k)
}

/// The optimal-string-alignment distance from `a` to `b`: insertions, deletions, substitutions and swaps of
/// two adjacent characters, each one edit.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    // d[i][j]: the distance between a[..i] and b[..j].
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, v) in d[0].iter_mut().enumerate() {
        *v = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[a.len()][b.len()]
}

/// The target a `--target` value names. `host_triple` is the host's default triple.
pub(crate) fn parse_target(value: &str, host_triple: &str) -> Result<Target, UsageError> {
    match value {
        "wasm32" | "wasm32-unknown-unknown" => Ok(Target::Wasm),
        "thumbv7em-none-eabihf" | "thumbv7em-none-unknown-eabihf" => Ok(Target::Arm),
        v if v == host_triple => Ok(Target::Native),
        v => Err(UsageError {
            message: format!("unknown target triple '{}'", v),
            notes: vec![format!(
                "the targets are: wasm32, thumbv7em-none-eabihf and the host triple ({})",
                host_triple
            )],
        }),
    }
}

/// The CPU a `-march=<value>` selects for `target` ([`Options::cpu`]): `None` for `native`, else
/// the LLVM CPU name. As clang: a CPU outside [`pdlang_codegen::X86_64_CPUS`] is "unknown target
/// CPU" with the valid values in a note (on a host that is not x86_64 every name but `native` is
/// unknown); `-march=` with the wasm32 or thumbv7em target is "unsupported option" (wasm32's CPU
/// is fixed, generic; thumbv7em's is `-mcpu=`, [`parse_mcpu`]). The internal `render-emit-*`
/// commands share it.
pub(crate) fn parse_march(
    value: &str,
    target: Target,
    host_triple: &str,
) -> Result<Option<String>, UsageError> {
    let other = match target {
        Target::Native => None,
        Target::Wasm => Some("wasm32-unknown-unknown"),
        Target::Arm => Some(pdlang_codegen::ARM_TRIPLE),
    };
    if let Some(triple) = other {
        return Err(err(format!(
            "unsupported option '-march=' for target '{}'",
            triple
        )));
    }
    if value == "native" {
        return Ok(None);
    }
    let x86_64 = host_triple.starts_with("x86_64-");
    if x86_64 && pdlang_codegen::X86_64_CPUS.contains(&value) {
        return Ok(Some(value.to_string()));
    }
    Err(UsageError {
        message: format!("unknown target CPU '{}'", value),
        notes: vec![if x86_64 {
            format!(
                "valid target CPU values are: {}",
                pdlang_codegen::X86_64_CPUS.join(", ")
            )
        } else {
            format!(
                "pdlang knows the CPU names of x86_64 hosts only; on this host ({}) the value is native",
                host_triple
            )
        }],
    })
}

/// The CPU a `-mcpu=<value>` selects for `target` ([`Options::cpu`]). With the thumbv7em target a
/// name of [`pdlang_codegen::ARM_CPUS`]; another name is "unknown target CPU" with the valid values
/// in a note, the words clang's `-march` and its wasm32 `-mcpu` use (clang's own thumbv7em text,
/// "unsupported argument '<cpu>' to option '-mcpu='", names no valid value). With the native
/// target `-mcpu=` is "unsupported option", as clang says on x86_64 (the native CPU is `-march=`);
/// with wasm32 too, whose CPU is fixed (generic), where clang would take a wasm CPU name.
pub(crate) fn parse_mcpu(
    value: &str,
    target: Target,
    host_triple: &str,
) -> Result<Option<String>, UsageError> {
    let triple = match target {
        Target::Arm => {
            if pdlang_codegen::arm_cpu_features(Some(value)).is_some() {
                return Ok(Some(value.to_string()));
            }
            let names: Vec<&str> = pdlang_codegen::ARM_CPUS.iter().map(|(c, _)| *c).collect();
            return Err(UsageError {
                message: format!("unknown target CPU '{}'", value),
                notes: vec![format!("valid target CPU values are: {}", names.join(", "))],
            });
        }
        Target::Native => host_triple,
        Target::Wasm => "wasm32-unknown-unknown",
    };
    Err(err(format!(
        "unsupported option '-mcpu=' for target '{}'",
        triple
    )))
}

/// The target's CPU from the last `-march=<value>` and the last `-mcpu=<value>` ([`parse_march`],
/// [`parse_mcpu`]): each is checked against `target`, so at most one of them can stand.
pub(crate) fn parse_cpu(
    march: Option<&str>,
    mcpu: Option<&str>,
    target: Target,
    host_triple: &str,
) -> Result<Option<String>, UsageError> {
    let mut cpu = None;
    if let Some(v) = march {
        cpu = parse_march(v, target, host_triple)?;
    }
    if let Some(v) = mcpu {
        cpu = parse_mcpu(v, target, host_triple)?;
    }
    Ok(cpu)
}

/// The `render-emit-*` commands' CPU flags: every `-march=<cpu>` and `-mcpu=<cpu>` stripped from
/// `args` (anywhere, the last of each wins), then [`parse_cpu`] for `target`. Returns the remaining
/// arguments and the CPU; an error is the driver's usage error in its `pdlang: error:` /
/// `pdlang: note:` lines.
pub(crate) fn split_cpu_flags(
    args: &[String],
    target: Target,
    host_triple: &str,
) -> Result<(Vec<String>, Option<String>), String> {
    let mut rest = Vec::with_capacity(args.len());
    let (mut march, mut mcpu): (Option<&str>, Option<&str>) = (None, None);
    for a in args {
        if let Some(v) = a.strip_prefix("-march=") {
            march = Some(v);
        } else if let Some(v) = a.strip_prefix("-mcpu=") {
            mcpu = Some(v);
        } else {
            rest.push(a.clone());
        }
    }
    match parse_cpu(march, mcpu, target, host_triple) {
        Ok(cpu) => Ok((rest, cpu)),
        Err(e) => {
            let mut s = format!("pdlang: error: {}", e.message);
            for n in &e.notes {
                s.push_str(&format!("\npdlang: note: {}", n));
            }
            Err(s)
        }
    }
}

fn parse_seeds(flag: &str, value: &str) -> Result<Vec<i64>, UsageError> {
    value
        .split(',')
        .map(|t| t.trim().parse::<i64>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| err(format!("invalid value '{}' in '{}': {}", value, flag, e)))
}

/// The value of `-fcompat=<v>`: `hvcc`, `libpd` or `pdlang`. The internal render commands share it.
/// The old `pd` was renamed `libpd`; it is refused with a message that says so. `owl` is refused with a note
/// that names the OWL build's flags ([`COMPAT_OWL_NOTE`]).
pub(crate) fn parse_compat(value: &str) -> Result<pdlang_front::pdparse::CompatMode, UsageError> {
    pdlang_front::pdparse::CompatMode::parse(value).ok_or_else(|| UsageError {
        message: compat_error(value),
        notes: vec![compat_note(value).to_string()],
    })
}

/// The note under a bad `-fcompat=` value.
pub(crate) const COMPAT_VALUES_NOTE: &str = "the values are: hvcc, libpd and pdlang (the default)";

/// The note under `-fcompat=owl`: the OWL build is a mode plus the device flags.
pub(crate) const COMPAT_OWL_NOTE: &str = "the OWL build is -fcompat=pdlang or -fcompat=hvcc with --target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math";

/// The note under the bad `-fcompat=<value>`.
pub(crate) fn compat_note(value: &str) -> &'static str {
    if value == "owl" {
        COMPAT_OWL_NOTE
    } else {
        COMPAT_VALUES_NOTE
    }
}

/// The message for a bad `-fcompat=<value>`: the old `pd` names its new spelling.
pub(crate) fn compat_error(value: &str) -> String {
    if value == "pd" {
        "invalid value 'pd' in '-fcompat=pd'; it was renamed 'libpd'".to_string()
    } else {
        format!("invalid value '{}' in '-fcompat={}'", value, value)
    }
}

/// The value of `-fmath=<v>`: `libm` (false) or `host` (true).
fn parse_math(value: &str) -> Result<bool, UsageError> {
    match value {
        "libm" => Ok(false),
        "host" => Ok(true),
        v => Err(UsageError {
            message: format!("invalid value '{}' in '-fmath={}'", v, v),
            notes: vec!["the values are: libm (the default) and host".to_string()],
        }),
    }
}

/// The value of `-fprecision=<v>`: `double` or `single`.
fn parse_precision(value: &str) -> Result<pdlang_front::pdparse::Precision, UsageError> {
    pdlang_front::pdparse::Precision::parse(value).ok_or_else(|| UsageError {
        message: format!("invalid value '{}' in '-fprecision={}'", value, value),
        notes: vec!["the values are: double (the default) and single".to_string()],
    })
}

/// The value of `-fsample-unroll=<v>`: one of [`pdlang_codegen::midend::SAMPLE_UNROLL_VALUES`].
fn parse_sample_unroll(value: &str) -> Result<u8, UsageError> {
    use pdlang_codegen::midend::{DEFAULT_SAMPLE_UNROLL, SAMPLE_UNROLL_VALUES};
    SAMPLE_UNROLL_VALUES
        .into_iter()
        .find(|n| n.to_string() == value)
        .ok_or_else(|| UsageError {
            message: format!("invalid value '{}' in '-fsample-unroll={}'", value, value),
            notes: vec![format!(
                "the values are: 1, 2, 4 and 8 (the default: {})",
                DEFAULT_SAMPLE_UNROLL
            )],
        })
}

/// The value of `--host-block-multiple=<K>` as a number, one of
/// [`pdlang_codegen::compile::HOST_BLOCK_MULTIPLE_VALUES`]. The error is the clause after
/// `invalid value '<K>' in '--host-block-multiple'` (shared with the render commands' own parser).
pub(crate) fn host_block_multiple_value(value: &str) -> Result<u32, String> {
    pdlang_codegen::compile::HOST_BLOCK_MULTIPLE_VALUES
        .into_iter()
        .find(|k| k.to_string() == value)
        .ok_or_else(|| "the values are: 1 (the default), 2, 4, 8, 16, 32 and 64".to_string())
}

fn parse_host_block_multiple(value: &str) -> Result<u32, UsageError> {
    host_block_multiple_value(value).map_err(|why| UsageError {
        message: format!(
            "invalid value '{}' in '--host-block-multiple={}'",
            value, value
        ),
        notes: vec![why],
    })
}

/// The value of `-fextrt=<v>`: `embed` or `external`.
fn parse_extrt(value: &str) -> Result<pdlang_codegen::compile::ExtrtMode, UsageError> {
    use pdlang_codegen::compile::ExtrtMode;
    match value {
        "embed" => Ok(ExtrtMode::Embed),
        "external" => Ok(ExtrtMode::External),
        _ => Err(UsageError {
            message: format!("invalid value '{}' in '-fextrt={}'", value, value),
            notes: vec![
                "the values are: embed and external (the default: embed where the target \
                 and this pdlang can carry the runtime, else external)"
                    .to_string(),
            ],
        }),
    }
}

/// The value of `--symbol-prefix=<id>`: a prefix prepended to the module-DEFINED entry points'
/// names ([`pdlang_codegen::compile::entry_sym`]), so two objects compiled with different prefixes
/// link into one binary without colliding. A C-identifier-safe string: ASCII letters, digits and
/// underscore, not starting with a digit. Empty is valid (it is the default: no prefix). An
/// invalid value is a `UsageError`, following the `parse_*` pattern.
fn parse_sym_prefix(value: &str) -> Result<String, UsageError> {
    let bad = |why: &str| {
        Err(err(format!(
            "invalid value '{}' in '--symbol-prefix={}': {}",
            value, value, why
        )))
    };
    if value.is_empty() {
        return Ok(String::new());
    }
    let mut chars = value.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '_') {
        return bad("a prefix must start with a letter or underscore");
    }
    if value
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '_'))
    {
        return bad("a prefix may hold only letters, digits and underscores");
    }
    Ok(value.to_string())
}

/// The error for `-fhost-gui` in hvcc mode (docs/DESIGN-host-gui.md section 1), shared with the render commands' and
/// `dev queue-diag`'s parsers: hvcc builds a GUI as its library body, with no user action or displayed value.
pub(crate) const HOST_GUI_HVCC_ERROR: &str = "'-fhost-gui' is not supported with '-fcompat=hvcc': hvcc mode builds \
                                              its GUIs from libs/pd abstractions and has no click model";

/// The error for `-fprecision=double` in hvcc mode (`mode` is the `-fcompat=` value).
fn precision_double_error(mode: &str) -> UsageError {
    err(format!(
        "'-fprecision=double' is not supported with '-fcompat={}': {} mode is single precision",
        mode, mode
    ))
}

/// The value of `--text-line-cap=<n>` as a number: an integer in 1..=1024. The error is the clause
/// after `invalid value '<n>' in '--text-line-cap'` (shared with the render commands' own parser).
/// The embedding options of `-fembed-files` (`all`) and the `--embed-file=<file>`s, `None` when neither is given;
/// an `--embed-file` that is no file is the error `no such file: '<file>'`.
pub(crate) fn embed_of(
    all: bool,
    files: &[String],
) -> Result<Option<pdlang_codegen::compile::Embed>, String> {
    if !all && files.is_empty() {
        return Ok(None);
    }
    for f in files {
        if !std::path::Path::new(f).is_file() {
            return Err(format!("no such file: '{}'", f));
        }
    }
    Ok(Some(pdlang_codegen::compile::Embed {
        all,
        files: files.iter().map(std::path::PathBuf::from).collect(),
        decode: super::soundfile::decode,
    }))
}

pub(crate) fn text_line_cap_value(value: &str) -> Result<usize, String> {
    let n: usize = value.trim().parse().map_err(|e| format!("{}", e))?;
    if n == 0 || n > pdlang_control::control::TEXT_LINE_CAP_MAX {
        return Err(format!(
            "must be 1..{}",
            pdlang_control::control::TEXT_LINE_CAP_MAX
        ));
    }
    Ok(n)
}

/// The value of `-ferror-limit=<n>`: a non-negative integer (0: no limit). Anything else is clang's `invalid integral
/// value` error.
fn parse_error_limit(value: &str) -> Result<usize, UsageError> {
    value.parse::<usize>().map_err(|_| {
        err(format!(
            "invalid integral value '{}' in '-ferror-limit={}'",
            value, value
        ))
    })
}

fn parse_text_line_cap(value: &str) -> Result<usize, UsageError> {
    text_line_cap_value(value).map_err(|why| {
        err(format!(
            "invalid value '{}' in '--text-line-cap': {}",
            value, why
        ))
    })
}

/// The value of `--max-pending-messages=<n>` as a number: an integer in 1..=4096. The error is the clause after
/// `invalid value '<n>' in '--max-pending-messages'` (shared with the render commands' own parser).
pub(crate) fn max_pending_messages_value(value: &str) -> Result<u32, String> {
    let max = pdlang_control::control::PD_DELAY_SLOTS_FLAG_MAX;
    let n: u32 = value.trim().parse().map_err(|e| format!("{}", e))?;
    if n == 0 || n > max {
        return Err(format!("must be 1..{}", max));
    }
    Ok(n)
}

fn parse_max_pending_messages(value: &str) -> Result<u32, UsageError> {
    max_pending_messages_value(value).map_err(|why| {
        err(format!(
            "invalid value '{}' in '--max-pending-messages': {}",
            value, why
        ))
    })
}

/// The value of `--max-message-depth=<n>`: an integer in 1..=1000 (Pd's own limit is the largest: a deeper one is not
/// Pd's behaviour).
fn parse_max_message_depth(value: &str) -> Result<u32, UsageError> {
    let max = pdlang_control::control::PD_STACKITER;
    let why = match value.trim().parse::<u32>() {
        Ok(n) if (1..=max).contains(&n) => return Ok(n),
        Ok(_) => format!("must be 1..{}", max),
        Err(e) => format!("{}", e),
    };
    Err(err(format!(
        "invalid value '{}' in '--max-message-depth': {}",
        value, why
    )))
}

/// The value of `--host-atoms=<kinds>`: `float` or `all`. The error is the whole usage message (shared with the
/// render commands' own parser), in `--max-pending-messages`'s style.
pub(crate) fn host_atoms_value(value: &str) -> Result<pdlang_control::control::HostAtoms, String> {
    use pdlang_control::control::HostAtoms;
    match value {
        "float" => Ok(HostAtoms::Float),
        "all" => Ok(HostAtoms::All),
        v => Err(format!(
            "invalid value '{}' in '--host-atoms': must be float or all",
            v
        )),
    }
}

/// The value of `--max-host-pending=<K>`: an integer in 1..=65535. The error is the whole usage message (shared with
/// the render commands' own parser), in `--max-pending-messages`'s style.
pub(crate) fn max_host_pending_value(value: &str) -> Result<u32, String> {
    let max = pdlang_control::control::HOST_PENDING_FLAG_MAX;
    let why = match value.trim().parse::<u32>() {
        Ok(n) if (1..=max).contains(&n) => return Ok(n),
        Ok(_) => format!("must be 1..{}", max),
        Err(e) => format!("{}", e),
    };
    Err(format!(
        "invalid value '{}' in '--max-host-pending': {}",
        value, why
    ))
}

/// The value of `--max-host-atoms=<N>`: an integer in 1..=12. The error is the whole usage message (shared with the
/// render commands' own parser), in `--max-host-pending`'s style.
pub(crate) fn max_host_atoms_value(value: &str) -> Result<u32, String> {
    let max = pdlang_control::control::HOST_ATOMS_FLAG_MAX;
    let why = match value.trim().parse::<u32>() {
        Ok(n) if (1..=max).contains(&n) => return Ok(n),
        Ok(_) => format!("must be 1..{}", max),
        Err(e) => format!("{}", e),
    };
    Err(format!(
        "invalid value '{}' in '--max-host-atoms': {}",
        value, why
    ))
}

/// The names of one `--host-send=<name>[,<name>...]` value; an empty name is the error, in `--host-receive`'s form
/// (shared with the render commands' own parser).
pub(crate) fn host_send_names(value: &str) -> Result<Vec<String>, String> {
    if value.is_empty() {
        return Err("argument to '--host-send' is missing".to_string());
    }
    let names: Vec<String> = value.split(',').map(str::to_string).collect();
    if names.iter().any(String::is_empty) {
        return Err(format!(
            "invalid value '{}' in '--host-send': a send name is empty",
            value
        ));
    }
    Ok(names)
}

/// The names of one `--host-receive=<name>[,<name>...]` value; an empty name (an empty value, `a,,b`, a trailing comma)
/// is the error (shared with the render commands' own parser).
pub(crate) fn host_receive_names(value: &str) -> Result<Vec<String>, String> {
    if value.is_empty() {
        return Err("argument to '--host-receive' is missing".to_string());
    }
    let names: Vec<String> = value.split(',').map(str::to_string).collect();
    if names.iter().any(String::is_empty) {
        return Err(format!(
            "invalid value '{}' in '--host-receive': a receive name is empty",
            value
        ));
    }
    Ok(names)
}

fn parse_hz(value: &str) -> Result<u32, UsageError> {
    let hz: u32 = value.trim().parse().map_err(|e| {
        err(format!(
            "invalid value '{}' in '--max-sample-rate': {}",
            value, e
        ))
    })?;
    if hz == 0 || hz > i32::MAX as u32 {
        return Err(err(format!(
            "invalid value '{}' in '--max-sample-rate': must be 1..2147483647",
            value
        )));
    }
    Ok(hz)
}

/// Parse `args` (argv without the program name). `host_triple` is the host's default triple.
pub(crate) fn parse(args: &[String], host_triple: &str) -> Result<Parsed, UsageError> {
    let mut o = Options {
        input: String::new(),
        output: None,
        action: Action::Object,
        emit_llvm: false,
        disable_llvm_passes: false,
        llvm_args: Vec::new(),
        remarks: [None, None, None],
        target: Target::Native,
        cpu: None,
        opt_level: None,
        debug: false,
        verbose: false,
        depfile: false,
        depfile_path: None,
        emit_header: None,
        diag_json: false,
        max_sample_rate: None,
        text_line_cap: pdlang_control::control::TEXT_LINE_CAP,
        max_pending_messages: pdlang_control::control::PD_DELAY_SLOTS_MAX,
        max_message_depth_flag: None,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_opts: Default::default(),
        host_receives: Vec::new(),
        host_receive_all: false,
        noise_seeds: None,
        random_seeds: None,
        compat: pdlang_front::pdparse::CompatMode::Pdlang, // the default
        include: Vec::new(),
        ext_path: Vec::new(),
        embed_all: false,
        embed_files: Vec::new(),
        finite_math: None,
        math_host: false,
        precision_flag: None,
        sample_unroll_flag: None,
        host_block_multiple: 1,
        extrt: pdlang_codegen::compile::ExtrtMode::Auto,
        sym_prefix: String::new(),
        warn: WarnOptions::default(),
        error_limit: DEFAULT_ERROR_LIMIT,
    };
    let mut inputs: Vec<String> = Vec::new();
    // `-march=<cpu>` and `-mcpu=<cpu>`, the last of each; checked against the target after every
    // option is read.
    let mut march: Option<String> = None;
    let mut mcpu: Option<String> = None;
    let mut print_pipeline = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        // `-o x`, `-MF x`, `-target x`, `--target x`: the value is the next argument.
        let mut sep_value = |name: &str| -> Result<String, UsageError> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| {
                err(format!(
                    "argument to '{}' is missing (expected 1 value)",
                    name
                ))
            })
        };
        match a {
            "--help" | "-h" => return Ok(Parsed::Help),
            "--help-all" => return Ok(Parsed::HelpAll),
            "--version" => return Ok(Parsed::Version),
            "-c" => o.action = Action::Object,
            "-S" => o.action = Action::Assembly,
            "-emit-llvm" | "--emit-llvm" => o.emit_llvm = true,
            "-print-pipeline-passes" => print_pipeline = true,
            // clang passes these to LLVM's and the front end's own option parsers. `-mllvm`'s values
            // go to LLVM's (checked against it before the compile), `-print-pipeline-passes` being
            // pdlang's own; `-Xclang` takes the values pdlang implements.
            "-mllvm" => match sep_value(a)?.as_str() {
                "-print-pipeline-passes" => print_pipeline = true,
                v => o.llvm_args.push(v.to_string()),
            },
            "-Xclang" => match sep_value(a)?.as_str() {
                "-disable-llvm-passes" | "-disable-llvm-optzns" => o.disable_llvm_passes = true,
                v => {
                    return Err(unknown_passed_argument(
                        a,
                        v,
                        "-disable-llvm-passes and -disable-llvm-optzns",
                    ))
                }
            },
            "-g" => o.debug = true,
            "-v" => o.verbose = true,
            "-MD" => o.depfile = true,
            "-ffast-math" | "-ffinite-math-only" => o.finite_math = Some(a.to_string()),
            "-fno-fast-math" | "-fno-finite-math-only" => o.finite_math = None,
            "-fembed-files" => o.embed_all = true,
            "-fno-embed-files" => o.embed_all = false,
            "-fhost-gui" => o.host_opts.host_gui = true,
            _ if a.starts_with("--embed-file=") => {
                let v = &a["--embed-file=".len()..];
                if v.is_empty() {
                    return Err(err("argument to '--embed-file' is missing".to_string()));
                }
                o.embed_files.push(v.to_string());
            }
            "-emit-header" | "--emit-header" => o.emit_header = Some(None),
            "-O0" | "-O1" | "-O2" | "-O3" => o.opt_level = Some(a.as_bytes()[2] - b'0'),
            "-Os" => o.opt_level = Some(pdlang_codegen::midend::OS_LEVEL),
            "-o" => o.output = Some(sep_value("-o")?),
            "-MF" => o.depfile_path = Some(sep_value("-MF")?),
            "-I" => o.include.push(sep_value("-I")?),
            "--ext-path" => o.ext_path.push(sep_value(a)?),
            _ if a.starts_with("--ext-path=") => {
                let v = &a["--ext-path=".len()..];
                if v.is_empty() {
                    return Err(err("argument to '--ext-path' is missing".to_string()));
                }
                o.ext_path.push(v.to_string());
            }
            "-target" | "--target" => o.target = parse_target(&sep_value(a)?, host_triple)?,
            "--max-sample-rate" => o.max_sample_rate = Some(parse_hz(&sep_value(a)?)?),
            "--noise-seed" => o.noise_seeds = Some(parse_seeds(a, &sep_value(a)?)?),
            "--random-seed" => o.random_seeds = Some(parse_seeds(a, &sep_value(a)?)?),
            _ if a.starts_with("--target=") => {
                o.target = parse_target(&a["--target=".len()..], host_triple)?
            }
            _ if a.starts_with("-march=") => march = Some(a["-march=".len()..].to_string()),
            _ if a.starts_with("-mcpu=") => mcpu = Some(a["-mcpu=".len()..].to_string()),
            // The regex is joined, as clang takes it. LLVM reads an empty one as none: no remark would print.
            _ if remark_flag(a).is_some() => {
                let k = remark_flag(a).unwrap_or_default();
                let flag = REMARK_FLAGS[k].0.trim_end_matches('=');
                match a.get(flag.len() + 1..) {
                    Some(re) if !re.is_empty() => o.remarks[k] = Some(re.to_string()),
                    _ => return Err(err(format!("argument to '{}' is missing", flag))),
                }
            }
            _ if a.starts_with("--max-sample-rate=") => {
                o.max_sample_rate = Some(parse_hz(&a["--max-sample-rate=".len()..])?)
            }
            _ if a.starts_with("--noise-seed=") => {
                o.noise_seeds = Some(parse_seeds("--noise-seed", &a["--noise-seed=".len()..])?)
            }
            _ if a.starts_with("--random-seed=") => {
                o.random_seeds = Some(parse_seeds("--random-seed", &a["--random-seed=".len()..])?)
            }
            _ if a.starts_with("-emit-header=") || a.starts_with("--emit-header=") => {
                let v = a.split_once('=').map(|(_, v)| v).unwrap_or("");
                if v.is_empty() {
                    return Err(err(format!("argument to '{}' is missing", a)));
                }
                o.emit_header = Some(Some(v.to_string()));
            }
            _ if a.starts_with("-fdiagnostics-format=") => {
                match &a["-fdiagnostics-format=".len()..] {
                    "clang" => o.diag_json = false,
                    "json" => o.diag_json = true,
                    v => {
                        return Err(err(format!(
                            "invalid value '{}' in '-fdiagnostics-format={}'",
                            v, v
                        )))
                    }
                }
            }
            _ if a.starts_with("-fcompat=") => {
                o.compat = parse_compat(&a["-fcompat=".len()..])?;
            }
            _ if a.starts_with("-fmath=") => o.math_host = parse_math(&a["-fmath=".len()..])?,
            _ if a.starts_with("-fprecision=") => {
                o.precision_flag = Some(parse_precision(&a["-fprecision=".len()..])?)
            }
            _ if a.starts_with("-fsample-unroll=") => {
                o.sample_unroll_flag = Some(parse_sample_unroll(&a["-fsample-unroll=".len()..])?)
            }
            _ if a.starts_with("--host-block-multiple=") => {
                o.host_block_multiple =
                    parse_host_block_multiple(&a["--host-block-multiple=".len()..])?
            }
            _ if a.starts_with("-fextrt=") => o.extrt = parse_extrt(&a["-fextrt=".len()..])?,
            _ if a.starts_with("-ferror-limit=") => {
                o.error_limit = parse_error_limit(&a["-ferror-limit=".len()..])?
            }
            _ if a.starts_with("--symbol-prefix=") => {
                o.sym_prefix = parse_sym_prefix(&a["--symbol-prefix=".len()..])?
            }
            _ if a.starts_with("--text-line-cap=") => {
                o.text_line_cap = parse_text_line_cap(&a["--text-line-cap=".len()..])?
            }
            _ if a.starts_with("--max-pending-messages=") => {
                o.max_pending_messages =
                    parse_max_pending_messages(&a["--max-pending-messages=".len()..])?
            }
            _ if a.starts_with("--max-message-depth=") => {
                o.max_message_depth_flag =
                    Some(parse_max_message_depth(&a["--max-message-depth=".len()..])?)
            }
            _ if a.starts_with("--host-atoms=") => {
                o.host_atoms = host_atoms_value(&a["--host-atoms=".len()..]).map_err(err)?
            }
            _ if a.starts_with("--max-host-pending=") => {
                o.host_opts.max_pending =
                    max_host_pending_value(&a["--max-host-pending=".len()..]).map_err(err)?
            }
            _ if a.starts_with("--max-host-atoms=") => {
                o.host_opts.max_atoms =
                    max_host_atoms_value(&a["--max-host-atoms=".len()..]).map_err(err)?
            }
            _ if a.starts_with("--host-send=") => o
                .host_opts
                .sends
                .extend(host_send_names(&a["--host-send=".len()..]).map_err(err)?),
            "--host-receive-all" => o.host_receive_all = true,
            _ if a.starts_with("--host-receive=") => o
                .host_receives
                .extend(host_receive_names(&a["--host-receive=".len()..]).map_err(err)?),
            _ if a.starts_with("-o") && a.len() > 2 => {
                // clang's joined form: `-ofile.o`.
                o.output = Some(a[2..].to_string());
            }
            _ if a.starts_with("-I") && a.len() > 2 => {
                // clang's joined form: `-Idir`.
                o.include.push(a[2..].to_string());
            }
            _ if a.starts_with("-W") => o.warn.take(a),
            _ if a.starts_with('-') && a.len() > 1 => {
                let mut e = err(format!("unknown argument: '{}'", a));
                if let Some(s) = suggestion(a) {
                    let s = s.trim_end_matches('=');
                    e.notes.push(format!("did you mean '{}'?", s));
                }
                if is_run_time_setting(a) {
                    e.notes.push(RUN_TIME_NOTE.to_string());
                }
                return Err(e);
            }
            _ => inputs.push(a.to_string()),
        }
        i += 1;
    }
    if print_pipeline {
        // As `clang -mllvm -print-pipeline-passes`, which prints and compiles nothing: an input
        // file may be given and is not read; the target and CPU are still checked.
        parse_cpu(march.as_deref(), mcpu.as_deref(), o.target, host_triple)?;
        return Ok(Parsed::PrintPipeline(o.opt_level()));
    }
    match inputs.len() {
        0 => return Err(err("no input file")),
        1 => o.input = inputs.remove(0),
        _ => {
            return Err(UsageError {
                message: format!("more than one input file: {}", quoted(&inputs)),
                notes: vec!["pdlang compiles one patch at a time".to_string()],
            })
        }
    }
    o.cpu = parse_cpu(march.as_deref(), mcpu.as_deref(), o.target, host_triple)?;
    let hvcc_host = o.compat.rules().host_rules() == pdlang_front::compat::HostRules::Hvcc;
    if o.precision_flag == Some(pdlang_front::pdparse::Precision::Double) && hvcc_host {
        return Err(precision_double_error("hvcc"));
    }
    if o.host_opts.host_gui && hvcc_host {
        return Err(err(HOST_GUI_HVCC_ERROR));
    }
    if o.depfile_path.is_some() && !o.depfile {
        return Err(err("'-MF' needs '-MD'"));
    }
    if o.disable_llvm_passes && !o.emit_llvm {
        return Err(err("'-Xclang -disable-llvm-passes' needs '-emit-llvm'"));
    }
    if o.output.as_deref() == Some("-") {
        if o.action != Action::Assembly {
            return Err(err(
                "cannot write an object or bitcode file to standard output; use -S or a file name",
            ));
        }
        if o.depfile && o.depfile_path.is_none() {
            return Err(err(
                "'-MD' needs '-MF <file>' when the output is standard output",
            ));
        }
        if matches!(o.emit_header, Some(None)) {
            return Err(err(
                "'-emit-header' needs '-emit-header=<file>' when the output is standard output",
            ));
        }
    }
    Ok(Parsed::Compile(Box::new(o)))
}

/// The error for an `-Xclang` value (`flag`) pdlang does not take: clang's text for an unknown
/// argument, with a note naming the values it takes (`known`).
fn unknown_passed_argument(flag: &str, value: &str, known: &str) -> UsageError {
    UsageError {
        message: format!("unknown argument: '{} {}'", flag, value),
        notes: vec![format!("pdlang's '{}' takes {}", flag, known)],
    }
}

fn quoted(v: &[String]) -> String {
    v.iter()
        .map(|s| format!("'{}'", s))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `-march=<cpu>`: the parse, `native`, an unknown CPU, a non-host target.
#[cfg(test)]
#[path = "march_tests.rs"]
mod march_tests;

/// `-mcpu=<cpu>`: each thumbv7em CPU, an unknown CPU, another target, the last flag winning, the
/// `render-emit-*` commands' splitter, and the CPU reaching the code generator.
#[cfg(test)]
#[path = "mcpu_tests.rs"]
mod mcpu_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "x86_64-pc-linux-gnu";

    fn p(a: &[&str]) -> Result<Parsed, UsageError> {
        let v: Vec<String> = a.iter().map(|s| s.to_string()).collect();
        parse(&v, HOST)
    }

    fn opts(a: &[&str]) -> Options {
        match p(a).expect("parses") {
            Parsed::Compile(o) => *o,
            other => panic!("not a compile: {:?}", other),
        }
    }

    fn msg(a: &[&str]) -> String {
        p(a).expect_err("is an error").message
    }

    #[test]
    fn defaults_are_a_native_object() {
        let o = opts(&["x.pd"]);
        assert_eq!(o.input, "x.pd");
        assert_eq!(o.action, Action::Object);
        assert!(!o.emit_llvm);
        assert_eq!(o.target, Target::Native);
        assert_eq!(o.output, None);
    }

    /// `-fcompat=hvcc|libpd|pdlang`, default pdlang, a bad value named.
    #[test]
    fn fcompat_is_parsed() {
        use pdlang_front::pdparse::CompatMode;
        assert_eq!(opts(&["x.pd"]).compat, CompatMode::Pdlang); // the default
        assert_eq!(opts(&["-fcompat=libpd", "x.pd"]).compat, CompatMode::Libpd);
        assert_eq!(
            opts(&["-fcompat=pdlang", "x.pd"]).compat,
            CompatMode::Pdlang
        );
        assert_eq!(opts(&["x.pd", "-fcompat=hvcc"]).compat, CompatMode::Hvcc);
        let e = p(&["-fcompat=vanilla", "x.pd"]).expect_err("bad value");
        assert_eq!(e.message, "invalid value 'vanilla' in '-fcompat=vanilla'");
        assert_eq!(e.notes, vec![COMPAT_VALUES_NOTE]);
        assert_eq!(
            COMPAT_VALUES_NOTE,
            "the values are: hvcc, libpd and pdlang (the default)"
        );
        for text in [HELP, HELP_ALL] {
            assert!(text.contains("-fcompat=<hvcc|libpd|pdlang>"));
            assert!(!text.contains("owl"));
        }
        assert!(HELP_ALL.contains(
            "pdlang\n                          (the default: libpd mode with faster kernels"
        ));
    }

    /// The old name of the libpd mode has no alias, so it is an unknown value like any other.
    #[test]
    fn fcompat_old_name_is_unknown() {
        let e = p(&["-fcompat=pdlib", "x.pd"]).expect_err("refused"); // rename: keep (the old name, no alias)
        let want = "invalid value 'pdlib' in '-fcompat=pdlib'"; // rename: keep (the old name, no alias)
        assert_eq!(e.message, want);
        assert_eq!(e.notes, vec![COMPAT_VALUES_NOTE]);
    }

    /// The old `-fcompat=pd` is a usage error that names `libpd`.
    #[test]
    fn fcompat_pd_was_renamed_libpd() {
        let e = p(&["-fcompat=pd", "x.pd"]).expect_err("pd is refused");
        assert_eq!(
            e.message,
            "invalid value 'pd' in '-fcompat=pd'; it was renamed 'libpd'"
        );
        assert_eq!(e.notes, vec![COMPAT_VALUES_NOTE]);
    }

    /// `-fcompat=owl` is a usage error whose note names the OWL build's flags.
    #[test]
    fn fcompat_owl_is_refused_with_the_owl_build() {
        for args in [["-fcompat=owl", "x.pd"], ["x.pd", "-fcompat=owl"]] {
            let e = p(&args).expect_err("owl is refused");
            assert_eq!(e.message, "invalid value 'owl' in '-fcompat=owl'");
            assert_eq!(
                e.notes,
                vec![
                    "the OWL build is -fcompat=pdlang or -fcompat=hvcc with \
                     --target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math"
                ]
            );
        }
    }

    /// `-ffast-math` / `-ffinite-math-only` are off by default, the last flag wins and a `-fno-*` form of
    /// either turns them off; the option records the flag that turned it on (for the pd modes' warning).
    #[test]
    fn fast_math_flags_last_wins() {
        let fm = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).finite_math
        };
        assert_eq!(fm(&[]), None);
        assert_eq!(fm(&["-ffast-math"]).as_deref(), Some("-ffast-math"));
        assert_eq!(
            fm(&["-ffinite-math-only"]).as_deref(),
            Some("-ffinite-math-only")
        );
        assert_eq!(
            fm(&["-ffast-math", "-ffinite-math-only"]).as_deref(),
            Some("-ffinite-math-only")
        );
        assert_eq!(fm(&["-ffast-math", "-fno-fast-math"]), None);
        assert_eq!(fm(&["-ffast-math", "-fno-finite-math-only"]), None);
        assert_eq!(fm(&["-ffinite-math-only", "-fno-fast-math"]), None);
        assert_eq!(
            fm(&["-fno-fast-math", "-ffast-math"]).as_deref(),
            Some("-ffast-math")
        );
        assert_eq!(
            fm(&["-ffinite-math-only", "-fno-finite-math-only", "-ffast-math"]).as_deref(),
            Some("-ffast-math")
        );
        // The resolved state: off by default in every mode, the last flag wins.
        let on = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).finite_math_only()
        };
        assert!(!on(&[]));
        assert!(on(&["-ffast-math"]));
        for m in ["hvcc", "libpd", "pdlang"] {
            assert!(!on(&[&format!("-fcompat={m}")]), "{m}");
        }
        assert!(on(&["-fno-fast-math", "-fcompat=hvcc", "-ffast-math"]));
        assert!(!on(&["-fcompat=hvcc", "-ffast-math", "-fno-fast-math"]));
        let e = p(&["-ffast-maths", "x.pd"]).unwrap_err();
        assert_eq!(e.message, "unknown argument: '-ffast-maths'");
        assert_eq!(
            p(&["-fast-math", "x.pd"]).unwrap_err().notes,
            vec!["did you mean '-ffast-math'?"]
        );
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(p(&["--help"]), Ok(Parsed::Help));
        assert_eq!(p(&["-h"]), Ok(Parsed::Help));
        assert_eq!(p(&["--help-all"]), Ok(Parsed::HelpAll));
        assert_eq!(p(&["x.pd", "--help-all", "-c"]), Ok(Parsed::HelpAll));
        assert_eq!(p(&["x.pd", "--version"]), Ok(Parsed::Version));
    }

    /// The option names a help text shows: every word that starts with `-` (in a flag column, a description
    /// or an example), cut before its value (`--target=<triple>` and `--target=wasm32` are `--target=`,
    /// `-emit-header[=<file>]` is `-emit-header`, `-W<name>` is `-W`).
    fn help_flags(text: &str) -> Vec<String> {
        let mut v = Vec::new();
        for w in text.split_whitespace() {
            let w = w
                .trim_start_matches('(')
                .trim_end_matches([',', '.', ';', ':', ')']);
            if w.len() < 2 || !w.starts_with('-') {
                continue;
            }
            let name = match w.find(['=', '<', '[']) {
                Some(i) if w[i..].starts_with('=') => &w[..=i],
                Some(i) => &w[..i],
                None => w,
            };
            if !v.iter().any(|n| n == name) {
                v.push(name.to_string());
            }
        }
        v
    }

    /// `--help` is the everyday options in one screen and names `--help-all`; `--help-all` is the full
    /// reference: it shows every option the parser knows ([`KNOWN`]) and every option `--help` shows, so
    /// every flag is in one of them. Each is printed whole on standard output.
    #[test]
    fn short_help_fits_one_screen_and_help_all_has_every_flag() {
        let (rows, cols) = HELP_SCREEN;
        assert!(
            HELP.lines().count() <= rows,
            "--help has {} lines",
            HELP.lines().count()
        );
        for l in HELP.lines() {
            assert!(l.chars().count() <= cols, "--help line too long: {:?}", l);
        }
        assert!(HELP.lines().any(|l| l.starts_with("USAGE: pdlang ")));
        assert!(HELP.contains("pdlang --help-all"));
        for group in [
            "Input and output:",
            "Optimisation:",
            "Modes:",
            "Warnings:",
            "Host exposure:",
            "EXAMPLES:",
        ] {
            assert!(HELP.lines().any(|l| l == group), "--help lacks {}", group);
        }
        for k in KNOWN {
            assert!(HELP_ALL.contains(k), "--help-all lacks {}", k);
        }
        let short = help_flags(HELP);
        assert!(short.len() >= 20, "{:?}", short);
        for f in &short {
            assert!(HELP_ALL.contains(f.as_str()), "--help-all lacks {}", f);
            assert!(
                KNOWN.contains(&f.as_str()) || f.starts_with("-W"),
                "--help shows {}, which the parser does not know",
                f
            );
        }
        for (arg, text) in [("--help", HELP), ("-h", HELP), ("--help-all", HELP_ALL)] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let rc = crate::driver::run_io(&[arg.to_string()], &mut out, &mut err);
            assert_eq!(rc, 0, "{}", arg);
            assert_eq!(String::from_utf8(out).unwrap(), text, "{}", arg);
            assert!(err.is_empty(), "{}", arg);
        }
    }

    #[test]
    fn o_takes_a_value_in_any_position_and_joined() {
        assert_eq!(opts(&["-o", "a.o", "x.pd"]).output.as_deref(), Some("a.o"));
        assert_eq!(opts(&["x.pd", "-o", "a.o"]).output.as_deref(), Some("a.o"));
        assert_eq!(opts(&["x.pd", "-oa.o"]).output.as_deref(), Some("a.o"));
        assert_eq!(
            msg(&["x.pd", "-o"]),
            "argument to '-o' is missing (expected 1 value)"
        );
    }

    #[test]
    fn actions_and_llvm() {
        let o = opts(&["-S", "-emit-llvm", "x.pd"]);
        assert_eq!((o.action, o.emit_llvm), (Action::Assembly, true));
        let o = opts(&["-c", "x.pd", "-emit-llvm"]);
        assert_eq!((o.action, o.emit_llvm), (Action::Object, true));
    }

    #[test]
    fn targets() {
        assert_eq!(opts(&["--target=wasm32", "x.pd"]).target, Target::Wasm);
        assert_eq!(
            opts(&["--target", "thumbv7em-none-eabihf", "x.pd"]).target,
            Target::Arm
        );
        assert_eq!(opts(&["-target", HOST, "x.pd"]).target, Target::Native);
        let e = p(&["--target=mips", "x.pd"]).unwrap_err();
        assert_eq!(e.message, "unknown target triple 'mips'");
        assert!(e.notes[0].contains("wasm32"));
    }

    #[test]
    fn opt_levels_and_debug_are_accepted() {
        use pdlang_codegen::midend::OS_LEVEL;
        for (f, n) in [
            ("-O0", 0),
            ("-O1", 1),
            ("-O2", 2),
            ("-O3", 3),
            ("-Os", OS_LEVEL),
        ] {
            assert_eq!(opts(&[f, "x.pd"]).opt_level, Some(n));
        }
        assert_eq!(
            opts(&["-Os", "-O3", "x.pd"]).opt_level(),
            3,
            "the last -O wins"
        );
        assert_eq!(opts(&["-O1", "-Os", "x.pd"]).opt_level(), OS_LEVEL);
        assert_eq!(opts(&["x.pd"]).opt_level(), 2);
        assert!(msg(&["-Oz", "x.pd"]).contains("unknown argument: '-Oz'"));
        assert!(opts(&["-g", "x.pd"]).debug);
        assert!(msg(&["-O4", "x.pd"]).contains("unknown argument: '-O4'"));
    }

    #[test]
    fn unknown_option_is_named_and_gets_a_suggestion() {
        let e = p(&["--sample-rate", "48000", "x.pd"]).unwrap_err();
        assert_eq!(e.message, "unknown argument: '--sample-rate'");
        assert_eq!(
            e.notes,
            vec!["did you mean '--max-sample-rate'?", RUN_TIME_NOTE,]
        );
        let e = p(&["--block-size", "64", "x.pd"]).unwrap_err();
        assert_eq!(e.message, "unknown argument: '--block-size'");
        assert_eq!(e.notes, vec![RUN_TIME_NOTE]);
        // The same hint for the other spellings a user tries, and none for an unrelated typo.
        for a in [
            "--samplerate=48000",
            "-sr",
            "--blocksize",
            "--bs=64",
            "--block",
        ] {
            assert!(
                p(&[a, "x.pd"])
                    .unwrap_err()
                    .notes
                    .contains(&RUN_TIME_NOTE.to_string()),
                "{}",
                a
            );
        }
        assert!(p(&["-frobnicate", "x.pd"]).unwrap_err().notes.is_empty());
    }

    #[test]
    fn input_count_is_exactly_one() {
        assert_eq!(msg(&[]), "no input file");
        assert_eq!(msg(&["-c"]), "no input file");
        assert!(msg(&["a.pd", "b.pd"]).starts_with("more than one input file: 'a.pd', 'b.pd'"));
        assert!(msg(&["render-emit-ctx2", "a.pd", "a.o"]).contains("more than one input file"));
    }

    #[test]
    fn dependency_file_options() {
        let o = opts(&["-MD", "-MF", "d.d", "x.pd"]);
        assert!(o.depfile);
        assert_eq!(o.depfile_path.as_deref(), Some("d.d"));
        assert_eq!(msg(&["-MF", "d.d", "x.pd"]), "'-MF' needs '-MD'");
    }

    #[test]
    fn diagnostics_format() {
        assert!(opts(&["-fdiagnostics-format=json", "x.pd"]).diag_json);
        assert!(!opts(&["-fdiagnostics-format=clang", "x.pd"]).diag_json);
        assert_eq!(
            msg(&["-fdiagnostics-format=sarif", "x.pd"]),
            "invalid value 'sarif' in '-fdiagnostics-format=sarif'"
        );
    }

    #[test]
    fn header_option() {
        assert_eq!(opts(&["-emit-header", "x.pd"]).emit_header, Some(None));
        assert_eq!(
            opts(&["-emit-header=a.h", "x.pd"]).emit_header,
            Some(Some("a.h".to_string()))
        );
    }

    #[test]
    fn hvcc_compatible_value_options() {
        let o = opts(&[
            "--max-sample-rate",
            "48000",
            "--noise-seed=1,-2",
            "--random-seed",
            "7",
            "x.pd",
        ]);
        assert_eq!(o.max_sample_rate, Some(48000));
        assert_eq!(o.noise_seeds, Some(vec![1, -2]));
        assert_eq!(o.random_seeds, Some(vec![7]));
        assert!(msg(&["--max-sample-rate=0", "x.pd"]).contains("must be 1..2147483647"));
        assert!(msg(&["--noise-seed=a", "x.pd"]).contains("invalid value 'a'"));
    }

    #[test]
    fn standard_output_needs_a_text_format() {
        assert!(p(&["-S", "-o", "-", "x.pd"]).is_ok());
        assert!(msg(&["-o", "-", "x.pd"]).contains("cannot write an object"));
        assert!(msg(&["-S", "-o", "-", "-MD", "x.pd"]).contains("'-MD' needs '-MF"));
    }

    #[test]
    fn help_text_names_every_documented_option() {
        for k in [
            "-c",
            "-S",
            "-emit-llvm",
            "-o <file>",
            "--target=",
            "-O0",
            "-O3",
            "-Os",
            "-print-pipeline-passes",
            "-mllvm -print-pipeline-passes",
            "-Xclang -disable-llvm-passes",
            "-Xclang -disable-llvm-optzns",
            "-g",
            "-MD",
            "-MF",
            "-emit-header",
            "-fdiagnostics-format=",
            "-ffast-math",
            "-ffinite-math-only",
            "-fno-fast-math",
            "-fno-finite-math-only",
            "-fmath=<libm|host>",
            "-fprecision=<double|single>",
            "-fsample-unroll=<1|2|4|8>",
            "-fextrt=<embed|external>",
            "--max-sample-rate",
            "--noise-seed",
            "--random-seed",
            "-v",
            "--version",
            "--help",
        ] {
            assert!(HELP_ALL.contains(k), "--help-all lacks {}", k);
        }
        assert!(
            HELP_ALL.lines().all(|l| l.len() <= 100),
            "a help line is too long"
        );
    }

    /// `-fmath=`: `libm` by default, `host` turns the imports on, the last one wins, in every mode
    /// and with every target; another value is clang's "invalid value" with the values in a note.
    #[test]
    fn fmath_is_parsed() {
        let host = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).math_host
        };
        assert!(!host(&[]));
        assert!(!host(&["-fmath=libm"]));
        assert!(host(&["-fmath=host"]));
        assert!(!host(&["-fmath=host", "-fmath=libm"]));
        assert!(host(&["-fmath=libm", "-fmath=host"]));
        for m in ["hvcc", "libpd", "pdlang"] {
            let c = format!("-fcompat={m}");
            assert!(host(&[c.as_str(), "-fmath=host"]), "{m}");
            for t in ["--target=wasm32", "--target=thumbv7em-none-eabihf"] {
                assert!(host(&[c.as_str(), t, "-fmath=host"]), "{m} {t}");
            }
        }
        let e = p(&["-fmath=fast", "x.pd"]).expect_err("bad value");
        assert_eq!(e.message, "invalid value 'fast' in '-fmath=fast'");
        assert_eq!(e.notes, vec!["the values are: libm (the default) and host"]);
        let e = p(&["-fmath=", "x.pd"]).expect_err("empty value");
        assert_eq!(e.message, "invalid value '' in '-fmath='");
        assert_eq!(suggestion("--fmath"), Some("-fmath="));
    }

    /// `-fsample-unroll=`: the default without one, 1, 2, 4 or 8 as given, the last one wins, with every
    /// target and mode; another value (16 among them) is clang's "invalid value" naming the flag, the values in a note.
    #[test]
    fn fsample_unroll_is_parsed() {
        use pdlang_codegen::midend::DEFAULT_SAMPLE_UNROLL;
        let unroll = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).sample_unroll()
        };
        assert_eq!(DEFAULT_SAMPLE_UNROLL, 4);
        assert_eq!(unroll(&[]), 4);
        assert_eq!(unroll(&["-O1"]), 4);
        assert_eq!(unroll(&["-O3"]), 4);
        // -Os's default is 1; a -fsample-unroll= anywhere wins over it.
        assert_eq!(unroll(&["-Os"]), 1);
        assert_eq!(unroll(&["-Os", "-O2"]), DEFAULT_SAMPLE_UNROLL);
        assert_eq!(unroll(&["-Os", "-fsample-unroll=2"]), 2);
        assert_eq!(unroll(&["-fsample-unroll=4", "-Os"]), 4);
        assert_eq!(unroll(&["-fsample-unroll=1"]), 1);
        assert_eq!(unroll(&["-fsample-unroll=2"]), 2);
        assert_eq!(unroll(&["-fsample-unroll=4"]), 4);
        assert_eq!(unroll(&["-fsample-unroll=8"]), 8);
        assert_eq!(unroll(&["-fsample-unroll=8", "-Os"]), 8);
        assert_eq!(unroll(&["-fsample-unroll=4", "-fsample-unroll=1"]), 1);
        assert_eq!(unroll(&["-fsample-unroll=1", "-fsample-unroll=8"]), 8);
        for t in [
            "--target=wasm32",
            "--target=thumbv7em-none-eabihf",
            "-fcompat=hvcc",
            "-fcompat=libpd",
        ] {
            assert_eq!(unroll(&[t, "-fsample-unroll=1"]), 1, "{t}");
        }
        for v in ["0", "3", "16", "08", "02", "two", ""] {
            let a = format!("-fsample-unroll={v}");
            let e = p(&[a.as_str(), "x.pd"]).expect_err("bad value");
            assert_eq!(
                e.message,
                format!("invalid value '{v}' in '-fsample-unroll={v}'")
            );
            assert_eq!(
                e.notes,
                vec![format!(
                    "the values are: 1, 2, 4 and 8 (the default: {})",
                    DEFAULT_SAMPLE_UNROLL
                )]
            );
        }
        assert_eq!(suggestion("--fsample-unroll"), Some("-fsample-unroll="));
    }

    /// `--host-block-multiple=`: 1 without one, each power of two 1..64 as given, the last one wins, with every target
    /// and mode and any `-O`; another value is clang's "invalid value" naming the flag, the values in a note.
    #[test]
    fn host_block_multiple_is_parsed() {
        let k = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).host_block_multiple
        };
        assert_eq!(k(&[]), 1);
        for v in pdlang_codegen::compile::HOST_BLOCK_MULTIPLE_VALUES {
            let a = format!("--host-block-multiple={v}");
            assert_eq!(k(&[a.as_str()]), v);
            for t in [
                "--target=wasm32",
                "--target=thumbv7em-none-eabihf",
                "-fcompat=hvcc",
                "-fcompat=libpd",
                "-Os",
                "-O0",
            ] {
                assert_eq!(k(&[t, a.as_str()]), v, "{t}");
            }
        }
        assert_eq!(
            k(&["--host-block-multiple=4", "--host-block-multiple=1"]),
            1
        );
        assert_eq!(
            k(&["--host-block-multiple=1", "--host-block-multiple=64"]),
            64
        );
        for v in ["0", "3", "128", "04", "-4", "four", ""] {
            let a = format!("--host-block-multiple={v}");
            let e = p(&[a.as_str(), "x.pd"]).expect_err("bad value");
            assert_eq!(
                e.message,
                format!("invalid value '{v}' in '--host-block-multiple={v}'")
            );
            assert_eq!(
                e.notes,
                vec!["the values are: 1 (the default), 2, 4, 8, 16, 32 and 64"]
            );
        }
        assert_eq!(
            suggestion("--host-block-multiplex"),
            Some("--host-block-multiple=")
        );
    }

    /// `-fextrt=`: `Auto` without one, `embed` / `external` as given, the last one wins, with every
    /// target; another value is clang's "invalid value" naming the flag, the values in a note.
    #[test]
    fn fextrt_is_parsed() {
        use pdlang_codegen::compile::ExtrtMode;
        let mode = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).extrt
        };
        assert_eq!(mode(&[]), ExtrtMode::Auto);
        assert_eq!(mode(&["-c"]), ExtrtMode::Auto);
        assert_eq!(mode(&["-fextrt=embed"]), ExtrtMode::Embed);
        assert_eq!(mode(&["-fextrt=external"]), ExtrtMode::External);
        assert_eq!(
            mode(&["-fextrt=embed", "-fextrt=external"]),
            ExtrtMode::External
        );
        assert_eq!(
            mode(&["-fextrt=external", "-c", "-fextrt=embed"]),
            ExtrtMode::Embed
        );
        for t in [
            "--target=wasm32",
            "--target=thumbv7em-none-eabihf",
            "-fcompat=hvcc",
        ] {
            assert_eq!(mode(&[t, "-fextrt=external"]), ExtrtMode::External, "{t}");
        }
        for v in ["", "auto", "Embed", "none", "embed,external"] {
            let a = format!("-fextrt={v}");
            let e = p(&[a.as_str(), "x.pd"]).expect_err("bad value");
            assert_eq!(e.message, format!("invalid value '{v}' in '-fextrt={v}'"));
            assert_eq!(e.notes.len(), 1);
            assert!(
                e.notes[0].starts_with("the values are: embed and external"),
                "{:?}",
                e.notes
            );
        }
        assert_eq!(suggestion("--fextrt"), Some("-fextrt="));
    }

    /// `-fprecision=`: `double` by default, `single` or `double` as given, the last one wins, with
    /// every target and with `-fmath=host` / `-ffast-math`; another value is clang's "invalid value"
    /// with the values in a note; `double` in hvcc mode (either order) is refused, `single` there
    /// is accepted.
    #[test]
    fn fprecision_is_parsed() {
        use pdlang_front::pdparse::Precision::{Double, Single};
        let prec = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            let o = opts(&v);
            (o.precision_flag, o.precision())
        };
        assert_eq!(prec(&[]), (None, Double));
        assert_eq!(prec(&["-fprecision=double"]), (Some(Double), Double));
        assert_eq!(prec(&["-fprecision=single"]), (Some(Single), Single));
        assert_eq!(
            prec(&["-fprecision=single", "-fprecision=double"]),
            (Some(Double), Double)
        );
        assert_eq!(
            prec(&["-fprecision=double", "-fprecision=single"]),
            (Some(Single), Single)
        );
        for m in ["libpd", "pdlang"] {
            let c = format!("-fcompat={m}");
            for t in ["--target=wasm32", "--target=thumbv7em-none-eabihf"] {
                for p in ["-fprecision=single", "-fprecision=double"] {
                    let o = opts(&[c.as_str(), t, p, "-fmath=host", "-ffast-math", "x.pd"]);
                    assert_eq!(
                        o.precision() == Single,
                        p.ends_with("single"),
                        "{m} {t} {p}"
                    );
                    assert!(o.math_host);
                }
            }
        }
        {
            let m = "hvcc";
            let c = format!("-fcompat={m}");
            assert_eq!(prec(&[c.as_str(), "-fprecision=single"]).1, Single);
            assert_eq!(prec(&[c.as_str()]), (None, Double));
            let want = format!(
                "'-fprecision=double' is not supported with '-fcompat={m}': {m} mode is single precision"
            );
            for a in [
                [c.as_str(), "-fprecision=double"],
                ["-fprecision=double", c.as_str()],
            ] {
                let e = p(&[a[0], a[1], "x.pd"]).expect_err("hvcc mode refuses double");
                assert_eq!(e.message, want);
                assert!(e.notes.is_empty());
            }
            // The last -fprecision= is the one refused or accepted.
            let e = p(&[
                c.as_str(),
                "-fprecision=single",
                "-fprecision=double",
                "x.pd",
            ])
            .expect_err("the last one is double");
            assert_eq!(e.message, want);
            assert_eq!(
                prec(&[c.as_str(), "-fprecision=double", "-fprecision=single"]).1,
                Single
            );
        }
        assert_eq!(
            p(&["-fcompat=hvcc", "-fprecision=double", "x.pd"])
                .expect_err("hvcc")
                .message,
            "'-fprecision=double' is not supported with '-fcompat=hvcc': hvcc mode is single precision"
        );
        for v in ["half", "", "Single", "float"] {
            let a = format!("-fprecision={v}");
            let e = p(&[a.as_str(), "x.pd"]).expect_err("bad value");
            assert_eq!(
                e.message,
                format!("invalid value '{v}' in '-fprecision={v}'")
            );
            assert_eq!(
                e.notes,
                vec!["the values are: double (the default) and single"]
            );
        }
        assert_eq!(suggestion("--fprecision"), Some("-fprecision="));
    }

    /// `-fhost-gui`: off by default, on in libpd and pdlang mode with any target; with `-fcompat=hvcc`, in either
    /// order, the usage error of docs/DESIGN-host-gui.md section 1 with no note.
    #[test]
    fn fhost_gui_is_parsed_and_refused_in_hvcc_mode() {
        assert!(!opts(&["x.pd"]).host_opts.host_gui);
        for m in ["libpd", "pdlang"] {
            let c = format!("-fcompat={m}");
            for t in ["--target=wasm32", "--target=thumbv7em-none-eabihf"] {
                assert!(
                    opts(&[c.as_str(), t, "-fhost-gui", "x.pd"])
                        .host_opts
                        .host_gui
                );
                assert!(
                    opts(&["-fhost-gui", t, c.as_str(), "x.pd"])
                        .host_opts
                        .host_gui
                );
            }
        }
        assert!(opts(&["-fhost-gui", "x.pd"]).host_opts.host_gui);
        let want = "'-fhost-gui' is not supported with '-fcompat=hvcc': hvcc mode builds its GUIs from libs/pd \
                    abstractions and has no click model";
        for a in [
            ["-fcompat=hvcc", "-fhost-gui"],
            ["-fhost-gui", "-fcompat=hvcc"],
        ] {
            let e = p(&[a[0], a[1], "x.pd"]).expect_err("hvcc mode refuses -fhost-gui");
            assert_eq!(e.message, want);
            assert!(e.notes.is_empty());
        }
        // The last -fcompat= decides.
        assert!(
            opts(&["-fcompat=hvcc", "-fhost-gui", "-fcompat=libpd", "x.pd"])
                .host_opts
                .host_gui
        );
        assert!(HELP_ALL.contains("  -fhost-gui "));
    }

    /// `--text-line-cap=<n>`: 64 by default, an integer in 1..=1024, the last one wins; anything else
    /// is a usage error naming the value.
    #[test]
    fn text_line_cap_is_parsed() {
        assert_eq!(opts(&["x.pd"]).text_line_cap, 64);
        assert_eq!(opts(&["--text-line-cap=128", "x.pd"]).text_line_cap, 128);
        assert_eq!(opts(&["--text-line-cap=1", "x.pd"]).text_line_cap, 1);
        assert_eq!(opts(&["--text-line-cap=1024", "x.pd"]).text_line_cap, 1024);
        let last = ["--text-line-cap=8", "--text-line-cap=16", "x.pd"];
        assert_eq!(opts(&last).text_line_cap, 16);
        for bad in ["0", "1025", "-3", "abc", "", "6.5"] {
            let m = msg(&[&format!("--text-line-cap={}", bad), "x.pd"]);
            assert!(
                m.contains(&format!("invalid value '{}' in '--text-line-cap'", bad)),
                "{}",
                m
            );
        }
        assert!(msg(&["--text-line-cap=0", "x.pd"]).contains("must be 1..1024"));
    }

    /// `--max-pending-messages=<n>`: 256 by default, an integer in 1..=4096, the last one wins; anything else is a
    /// usage error naming the value, in `--text-line-cap`'s style.
    #[test]
    fn max_pending_messages_is_parsed() {
        let f = "--max-pending-messages";
        assert_eq!(opts(&["x.pd"]).max_pending_messages, 256);
        for n in [1u32, 4, 64, 256, 4096] {
            let a = format!("{}={}", f, n);
            assert_eq!(opts(&[&a, "x.pd"]).max_pending_messages, n);
        }
        let (a, b) = (format!("{}=8", f), format!("{}=300", f));
        assert_eq!(opts(&[&a, &b, "x.pd"]).max_pending_messages, 300);
        for bad in ["0", "4097", "-3", "abc", "", "6.5"] {
            let m = msg(&[&format!("{}={}", f, bad), "x.pd"]);
            assert!(
                m.contains(&format!("invalid value '{}' in '{}'", bad, f)),
                "{}",
                m
            );
        }
        assert!(msg(&[&format!("{}=0", f), "x.pd"]).contains("must be 1..4096"));
    }

    /// `--max-message-depth=<n>`: Pd's 1000 by default, 128 with `--target=thumbv7em-none-eabihf` (wherever the
    /// target is given), an integer in 1..=1000, the last one wins over either default; anything else is a usage
    /// error naming the value, in `--max-pending-messages`'s style.
    #[test]
    fn max_message_depth_is_parsed() {
        let f = "--max-message-depth";
        let arm = "--target=thumbv7em-none-eabihf";
        assert_eq!(opts(&["x.pd"]).max_message_depth(), 1000);
        assert_eq!(opts(&[arm, "x.pd"]).max_message_depth(), 128);
        assert_eq!(opts(&["x.pd", arm]).max_message_depth(), 128);
        assert_eq!(opts(&["--target=wasm32", "x.pd"]).max_message_depth(), 1000);
        for n in [1u32, 64, 128, 999, 1000] {
            let a = format!("{}={}", f, n);
            assert_eq!(opts(&[&a, "x.pd"]).max_message_depth(), n);
            assert_eq!(opts(&[arm, &a, "x.pd"]).max_message_depth(), n);
            assert_eq!(opts(&[&a, arm, "x.pd"]).max_message_depth(), n);
        }
        let (a, b) = (format!("{}=8", f), format!("{}=300", f));
        assert_eq!(opts(&[&a, &b, "x.pd"]).max_message_depth(), 300);
        assert_eq!(opts(&[&b, &a, arm, "x.pd"]).max_message_depth(), 8);
        for bad in ["0", "1001", "4096", "-3", "abc", "", "6.5"] {
            let m = msg(&[&format!("{}={}", f, bad), "x.pd"]);
            assert!(
                m.contains(&format!("invalid value '{}' in '{}'", bad, f)),
                "{}",
                m
            );
        }
        let m = msg(&[&format!("{}=1001", f), "x.pd"]);
        assert!(
            m.contains("invalid value '1001' in '--max-message-depth': must be 1..1000"),
            "{}",
            m
        );
    }

    /// `--host-atoms=float|all`: `all` by default, the last one wins; any other value (an empty one too) is a usage
    /// error naming the value, in `--max-pending-messages`'s style.
    #[test]
    fn host_atoms_is_parsed() {
        use pdlang_control::control::HostAtoms;
        assert_eq!(opts(&["x.pd"]).host_atoms, HostAtoms::All);
        assert_eq!(
            opts(&["--host-atoms=float", "x.pd"]).host_atoms,
            HostAtoms::Float
        );
        assert_eq!(
            opts(&["--host-atoms=float", "--host-atoms=all", "x.pd"]).host_atoms,
            HostAtoms::All
        );
        assert_eq!(
            opts(&["--host-atoms=all", "--host-atoms=float", "x.pd"]).host_atoms,
            HostAtoms::Float
        );
        for bad in ["", "Float", "floats", "symbol", "all,float"] {
            let m = msg(&[&format!("--host-atoms={}", bad), "x.pd"]);
            assert!(
                m.contains(&format!(
                    "invalid value '{}' in '--host-atoms': must be float or all",
                    bad
                )),
                "{}",
                m
            );
        }
    }

    /// `--max-host-pending=<K>`: 256 by default, an integer in 1..=65535, the last one wins; anything else (an empty
    /// value too) is a usage error naming the value, in `--max-pending-messages`'s style.
    #[test]
    fn max_host_pending_is_parsed() {
        let f = "--max-host-pending";
        assert_eq!(opts(&["x.pd"]).host_opts.max_pending, 256);
        for n in [1u32, 16, 256, 65535] {
            let a = format!("{}={}", f, n);
            assert_eq!(opts(&[&a, "x.pd"]).host_opts.max_pending, n);
        }
        let (a, b) = (format!("{}=8", f), format!("{}=300", f));
        assert_eq!(opts(&[&a, &b, "x.pd"]).host_opts.max_pending, 300);
        for bad in ["0", "65536", "-3", "abc", "", "6.5"] {
            let m = msg(&[&format!("{}={}", f, bad), "x.pd"]);
            assert!(
                m.contains(&format!("invalid value '{}' in '{}'", bad, f)),
                "{}",
                m
            );
        }
        assert!(msg(&[&format!("{}=0", f), "x.pd"]).contains("must be 1..65535"));
    }

    /// `--max-host-atoms=<N>`: 4 by default, an integer in 1..=12, the last one wins; anything else (0, 13, an empty
    /// value too) is a usage error naming the value, in `--max-host-pending`'s style.
    #[test]
    fn max_host_atoms_is_parsed() {
        let f = "--max-host-atoms";
        assert_eq!(opts(&["x.pd"]).host_opts.max_atoms, 4);
        for n in [1u32, 4, 5, 8, 12] {
            let a = format!("{}={}", f, n);
            assert_eq!(opts(&[&a, "x.pd"]).host_opts.max_atoms, n);
        }
        let (a, b) = (format!("{}=8", f), format!("{}=2", f));
        assert_eq!(opts(&[&a, &b, "x.pd"]).host_opts.max_atoms, 2);
        for bad in ["0", "13", "", "-1", "abc", "4.5"] {
            let m = msg(&[&format!("{}={}", f, bad), "x.pd"]);
            assert!(
                m.contains(&format!("invalid value '{}' in '{}'", bad, f)),
                "{}",
                m
            );
        }
        assert!(msg(&[&format!("{}=13", f), "x.pd"]).contains("must be 1..12"));
    }

    /// `--host-send=<name>[,<name>...]`: none by default, repeatable, the names add up in command-line order; an
    /// empty value or an empty name is a usage error in `--host-receive`'s form.
    #[test]
    fn host_send_is_parsed() {
        assert!(opts(&["x.pd"]).host_opts.sends.is_empty());
        assert_eq!(
            opts(&["--host-send=a,b", "--host-send=c", "x.pd"])
                .host_opts
                .sends,
            vec!["a", "b", "c"]
        );
        assert!(msg(&["--host-send=", "x.pd"]).contains("argument to '--host-send' is missing"));
        for bad in ["a,,b", ",a", "a,"] {
            let m = msg(&[&format!("--host-send={}", bad), "x.pd"]);
            assert!(
                m.contains(&format!(
                    "invalid value '{}' in '--host-send': a send name is empty",
                    bad
                )),
                "{}",
                m
            );
        }
    }

    /// `--symbol-prefix=<id>`: empty by default, a C-identifier prefix as given, the last one wins;
    /// an invalid value is a usage error naming the flag, and a leading digit, a hyphen, a space or
    /// a dot are each invalid.
    #[test]
    fn symbol_prefix_is_parsed() {
        let pfx = |a: &[&str]| {
            let mut v = a.to_vec();
            v.push("x.pd");
            opts(&v).sym_prefix
        };
        assert_eq!(pfx(&[]), "");
        assert_eq!(pfx(&["--symbol-prefix="]), "");
        assert_eq!(pfx(&["--symbol-prefix=foo_"]), "foo_");
        assert_eq!(pfx(&["--symbol-prefix=_p1"]), "_p1");
        assert_eq!(pfx(&["--symbol-prefix=A9"]), "A9");
        // The last one wins.
        assert_eq!(pfx(&["--symbol-prefix=a_", "--symbol-prefix=b_"]), "b_");
        for bad in ["1foo", "a-b", "a b", "a.b", "pré_"] {
            let a = format!("--symbol-prefix={bad}");
            let e = p(&[a.as_str(), "x.pd"]).expect_err("bad value");
            assert!(
                e.message.starts_with(&format!(
                    "invalid value '{bad}' in '--symbol-prefix={bad}': "
                )),
                "value '{bad}': {}",
                e.message
            );
            assert!(e.notes.is_empty(), "no note for '{bad}'");
        }
    }
}
