//! Compile-time warnings: each has a stable name (the `-W<name>` the public driver takes), the box it is about
//! when there is one, and its text.
//!
//! A producer makes a [`Warning`] and either returns it (a plan's `warnings`, a front-end pass's list) or hands it
//! to [`emit`]. Inside [`collect`] (the public driver's compile, `pdlang_codegen::compile::build_warned`) an
//! emitted warning is kept, once, in the order it was raised, for the driver to render through its diagnostic
//! system, or (the `dev route` and `dev queue-diag` commands, which run the front-end passes more than once) to print
//! each once; outside one (the `render-emit-*` commands, the unit tests) it is printed on standard error as the
//! `pdlang: warning: <text>` line it always was.

use std::cell::RefCell;

/// The prefix of a warning's standard-error line outside [`collect`].
pub const LINE_PREFIX: &str = "pdlang: warning: ";

/// A `#X connect` naming a box, outlet or inlet that does not exist, dropped (pd modes).
pub const DROPPED_CONNECTION: &str = "dropped-connection";
/// A `#X connect` repeating an earlier one of its canvas, dropped (pd modes).
pub const REPEATED_CONNECTION: &str = "repeated-connection";
/// A receive nothing in the patch sends to, lowered as never firing.
pub const UNSENT_RECEIVE: &str = "unsent-receive";
/// A receive with an in-patch sender that the compiled module gives the host no way to send to.
pub const HOST_UNREACHABLE_RECEIVE: &str = "host-unreachable-receive";
/// A signal binop's first argument that is not a number (it defaults to zero).
pub const BINOP_ARGUMENT: &str = "binop-argument";
/// A control message into a signal inlet that ignores it.
pub const IGNORED_SIGNAL_MESSAGE: &str = "ignored-signal-message";
/// A delay box whose pending messages no rule bounds: the queue keeps a fixed number.
pub const DELAY_POOL_CAP: &str = "delay-pool-cap";
/// A patch the static loadbang schedule refuses for a box's class (one of [`STATIC_CLASS_REFUSALS`]), built on the
/// run-time control queue instead (pd modes).
pub const QUEUE_FALLBACK: &str = "queue-fallback";
pub use super::msg::{
    STATIC_CLASS_REFUSALS, STATIC_CONTROL_OUTPUT, STATIC_GUI_ATOM, STATIC_NOT_PART,
    STATIC_RUNTIME_INPUT, STATIC_SIGNAL_READ, STATIC_TABLES, STATIC_TIMED_CLASS,
    STATIC_VALUE_COMPUTATION,
};
/// An `--ext-path` descriptor replacing a built-in one.
pub const EXT_DESCRIPTOR_OVERRIDE: &str = "ext-descriptor-override";
/// A command-line argument that has no effect on the compile (clang's name).
pub const UNUSED_COMMAND_LINE_ARGUMENT: &str = "unused-command-line-argument";
/// A `-W` option naming no warning (clang's name).
pub const UNKNOWN_WARNING_OPTION: &str = "unknown-warning-option";
/// Words after a send / receive name that mean nothing to it, and an `array` / `text` box's arguments its Pd
/// constructor ignores, dropped (pd modes).
pub const EXTRA_ARGUMENTS: &str = "extra-arguments";
/// A box with no connection, no name and no effect without input, of a class pdlang does not lower, dropped.
pub const DROPPED_BOX: &str = "dropped-box";
/// A box with no connection of a class neither hvcc nor vanilla Pd knows (a typo, a missing abstraction), dropped.
pub const DROPPED_UNKNOWN_CLASS: &str = "dropped-unknown-class";
/// A `symbolatom` / `listbox` receive name nothing in the patch sends to: the host sends floats only, so it never fires.
pub const HOST_SYMBOL_RECEIVE: &str = "host-symbol-receive";
/// A chain of boxes that never sends on a headless device (a GUI or message box nothing feeds, `openpanel`, `key`)
/// and holds a box pdlang does not lower, dropped (pd modes).
pub const NEVER_FIRES: &str = "never-fires";
/// A box pdlang does not lower whose output reaches only display boxes, dropped with them (pd modes).
pub const DISPLAY_CHAIN: &str = "display-chain";
/// A sound file embedded for a `soundfiler read` (`--embed-file`, `-fembed-files`).
pub const SOUNDFILE_EMBEDDED: &str = "soundfile-embedded";
/// A load-time `soundfiler read` whose file `-fembed-files` did not find (or could not read): it fails as Pd's does.
pub const SOUNDFILE_NOT_FOUND: &str = "soundfile-not-found";
/// A `soundfiler read` whose file name is not a compile-time constant: `-fembed-files` does not embed it.
pub const SOUNDFILE_NOT_EMBEDDED: &str = "soundfile-not-embedded";
/// An `--embed-file` that no load-time read uses.
pub const UNUSED_EMBED_FILE: &str = "unused-embed-file";
/// A table that host-loaded `soundfiler read -resize`s write more than once at load: each read makes the host allocate
/// again, and the earlier buffer stays allocated until the host releases the ctx.
pub const SOUNDFILE_REREAD: &str = "soundfile-reread";
/// hvcc mode: signal objects inside a sub-patch whose order in hvcc's schedule pdlang cannot prove, compiled in the
/// order pdlang assumes (a wrong guess shifts a value by one block against hvcc).
pub const UNPROVEN_SIGNAL_ORDER: &str = "unproven-signal-order";
/// A connected receive that nothing in the patch sends to and that is not exposed to the host (`--host-receive`): it
/// never fires.
pub const UNEXPOSED_RECEIVE: &str = "unexposed-receive";
/// A `--host-receive` name that no receive of the patch uses.
pub const UNUSED_HOST_RECEIVE: &str = "unused-host-receive";
/// A `--host-send` name that no send of the patch uses.
pub const UNUSED_HOST_SEND: &str = "unused-host-send";
/// A box that uses a `$0` number as a value, not only inside a name (pd modes): pdlang counts `$0` as Pd does
/// but from 1001, vanilla Pd from the canvases made before the patch.
pub const DOLLAR_ZERO_VALUE: &str = "dollar-zero-value";
/// `-fhost-gui`: a listed box (docs/DESIGN-host-gui.md section 2) whose user action or displayed value the build does
/// not lower: `pdlang_gui_input` on it answers 0, or `pdlang_host_gui` never reports it.
pub const HOST_GUI_BOX: &str = "host-gui-box";
/// A canvas GUI method (`vis`, `dirty`, `goprect`, `donecanvasdialog`) sent to a canvas name `pd-<name>`, dropped:
/// it changes only the canvas's window or saved state (pd modes).
pub const CANVAS_GUI_METHOD: &str = "canvas-gui-method";

/// An `#X` record of a selector Pd's canvas has no method for: Pd posts "canvas: no method for" and loads the file
/// without it (pd modes).
pub const UNKNOWN_RECORD: &str = "unknown-record";

/// An `fexpr~` history index computed at every sample (pd modes): it reads the samples Pd reads, but Pd's one
/// console post when the index leaves the history it keeps is not made.
pub const FEXPR_RUN_TIME_INDEX: &str = "fexpr-run-time-index";

/// The words of a [`DOLLAR_ZERO_VALUE`] load line that [`Warning::from_load_line`] names it by.
pub const DOLLAR_ZERO_VALUE_TEXT: &str = "uses a `$0` number as a value";
/// The words of an [`UNKNOWN_RECORD`] load line that [`Warning::from_load_line`] names it by.
pub const UNKNOWN_RECORD_TEXT: &str = "(Pd: \"canvas: no method for '";

/// Every warning name, with what it means to a patch author (docs/CLI.md "Warnings" lists the same).
pub const NAMES: &[(&str, &str)] = &[
    (
        DROPPED_CONNECTION,
        "a connection to a missing box, outlet or inlet is dropped, as Pd drops it",
    ),
    (
        REPEATED_CONNECTION,
        "a connection that repeats an earlier one is dropped, as Pd drops it",
    ),
    (
        UNSENT_RECEIVE,
        "a receive nothing in the patch sends to never fires",
    ),
    (
        HOST_UNREACHABLE_RECEIVE,
        "a receive with a sender in the patch cannot be sent to by the host",
    ),
    (
        BINOP_ARGUMENT,
        "a signal operator's argument is not a number and defaults to zero",
    ),
    (
        IGNORED_SIGNAL_MESSAGE,
        "a control message into a signal inlet is ignored",
    ),
    (
        DELAY_POOL_CAP,
        "a delay keeps a fixed number of pending messages",
    ),
    (
        QUEUE_FALLBACK,
        "control the static loadbang schedule does not model is built on the run-time control queue",
    ),
    (
        EXT_DESCRIPTOR_OVERRIDE,
        "an --ext-path descriptor replaces a built-in one",
    ),
    (
        UNUSED_COMMAND_LINE_ARGUMENT,
        "a command-line argument has no effect",
    ),
    (UNKNOWN_WARNING_OPTION, "a -W option names no warning"),
    (
        EXTRA_ARGUMENTS,
        "words after a send / receive name, or an array / text box's arguments Pd never reads, are ignored",
    ),
    (
        DROPPED_BOX,
        "an unconnected, unnamed box that has no effect without input is dropped",
    ),
    (
        DROPPED_UNKNOWN_CLASS,
        "an unconnected box of an unknown class is dropped",
    ),
    (
        HOST_SYMBOL_RECEIVE,
        "a symbol or list box's receive name nothing in the patch sends to never fires",
    ),
    (
        NEVER_FIRES,
        "a chain of boxes that never sends on a headless device is dropped",
    ),
    (
        DISPLAY_CHAIN,
        "a box pdlang does not lower (an atom box among them) whose output only reaches display boxes is dropped",
    ),
    (
        SOUNDFILE_EMBEDDED,
        "a sound file a soundfiler reads at load is embedded in the object",
    ),
    (
        SOUNDFILE_NOT_FOUND,
        "a sound file a soundfiler reads at load is not found: the read fails as Pd's does",
    ),
    (
        SOUNDFILE_NOT_EMBEDDED,
        "a soundfiler read whose file name is not a compile-time constant is not embedded",
    ),
    (
        UNUSED_EMBED_FILE,
        "an --embed-file names a file no load-time read uses",
    ),
    (
        SOUNDFILE_REREAD,
        "a table host-loaded soundfiler -resize reads write twice at load: the host allocates for each read",
    ),
    (
        UNPROVEN_SIGNAL_ORDER,
        "hvcc mode: signal objects in a sub-patch run in an order pdlang assumes; output may differ from hvcc's by a block",
    ),
    (
        UNEXPOSED_RECEIVE,
        "a receive nothing in the patch sends to and the host is not given (--host-receive) never fires",
    ),
    (
        UNUSED_HOST_RECEIVE,
        "a --host-receive names no receive of the patch",
    ),
    (
        UNUSED_HOST_SEND,
        "a --host-send names no send of the patch",
    ),
    (
        DOLLAR_ZERO_VALUE,
        "a box uses a $0 number as a value: pdlang's $0 numbers differ from vanilla Pd's",
    ),
    (
        HOST_GUI_BOX,
        "-fhost-gui: a listed box takes no user action from the host, or never reports its value, in this build",
    ),
    (
        CANVAS_GUI_METHOD,
        "a canvas GUI method sent to a canvas name pd-<name> is dropped: a headless device has no window",
    ),
    (
        UNKNOWN_RECORD,
        "a record Pd's canvas has no method for is ignored, as Pd ignores it",
    ),
    (
        FEXPR_RUN_TIME_INDEX,
        "an fexpr~ history index computed at every sample: Pd's console post when it leaves the history is not made",
    ),
];

/// Is `name` a warning name?
pub fn is_name(name: &str) -> bool {
    NAMES.iter().any(|(n, _)| *n == name)
}

/// One compile-time warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// Its stable name ([`NAMES`]).
    pub name: &'static str,
    /// The lowering's node of the box it is about, if one.
    pub node: Option<usize>,
    /// The text after `warning: `, as it always read (a lowering text keeps its `control: ` stage prefix).
    pub text: String,
}

impl Warning {
    pub fn new(name: &'static str, node: Option<usize>, text: impl Into<String>) -> Warning {
        debug_assert!(is_name(name), "unnamed warning {}", name);
        Warning {
            name,
            node,
            text: text.into(),
        }
    }

    /// The warning as the `render-emit-*` / `dev` commands print it: `pdlang: warning: <text>`.
    pub fn line(&self) -> String {
        format!("{}{}", LINE_PREFIX, self.text)
    }

    /// A load warning line of the front end (`pdtree`'s `LoadInfo.warnings`: `pdlang: warning: <file>:<l>:<c>:
    /// ...`, a dropped bad or repeated `#X connect`, a box using a `$0` number as a value, a record of no canvas
    /// method) with its name. A line of another form keeps its text, named [`DROPPED_CONNECTION`].
    pub fn from_load_line(line: &str) -> Warning {
        let text = line.strip_prefix(LINE_PREFIX).unwrap_or(line);
        let name = if text.contains(DOLLAR_ZERO_VALUE_TEXT) {
            DOLLAR_ZERO_VALUE
        } else if text.contains(UNKNOWN_RECORD_TEXT) {
            UNKNOWN_RECORD
        } else if text.contains("the repeat is dropped") {
            REPEATED_CONNECTION
        } else {
            DROPPED_CONNECTION
        };
        Warning::new(name, None, text)
    }
}

/// A warning reads as its text (`w.contains(..)`, `w.starts_with(..)`).
impl std::ops::Deref for Warning {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.line())
    }
}

thread_local! {
    /// The warnings of the [`collect`] running on this thread; `None` outside one.
    static SINK: RefCell<Option<Vec<Warning>>> = const { RefCell::new(None) };
    /// The lines of the [`printed`] running on this thread; `None` outside one.
    static PRINTED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Is a [`collect`] running on this thread?
pub fn collecting() -> bool {
    SINK.with(|s| s.borrow().is_some())
}

/// Report `w`: kept by the running [`collect`] (once: a repeat of a kept warning is dropped), else printed on
/// standard error as [`Warning::line`] (taken by the running [`printed`] instead, if any).
pub fn emit(w: Warning) {
    let kept = SINK.with(|s| match s.borrow_mut().as_mut() {
        Some(v) => {
            if !v.contains(&w) {
                v.push(w.clone());
            }
            true
        }
        None => false,
    });
    if kept {
        return;
    }
    let line = w.line();
    let taken = PRINTED.with(|s| match s.borrow_mut().as_mut() {
        Some(v) => {
            v.push(line.clone());
            true
        }
        None => false,
    });
    if !taken {
        eprintln!("{}", line);
    }
}

/// Run `f` taking every line [`emit`] would print on standard error meanwhile on this thread (each print, repeats
/// too) instead of printing it; returns them with `f`'s result. A [`collect`] inside `f` keeps its warnings as
/// ever: only what reaches standard error is taken.
pub fn printed<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
    struct Restore(Option<Vec<String>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRINTED.with(|s| *s.borrow_mut() = self.0.take());
        }
    }
    let restore = Restore(PRINTED.with(|s| s.replace(Some(Vec::new()))));
    let r = f();
    let got = PRINTED.with(|s| s.borrow_mut().take()).unwrap_or_default();
    drop(restore);
    (r, got)
}

/// Run `f` keeping every warning [`emit`]ted on this thread meanwhile, in order and each once, instead of printing
/// it; returns them with `f`'s result. Nests (an inner one keeps its own; the outer one's are restored after it, on a
/// panic too).
pub fn collect<R>(f: impl FnOnce() -> R) -> (R, Vec<Warning>) {
    struct Restore(Option<Vec<Warning>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SINK.with(|s| *s.borrow_mut() = self.0.take());
        }
    }
    let restore = Restore(SINK.with(|s| s.replace(Some(Vec::new()))));
    let r = f();
    let got = SINK.with(|s| s.borrow_mut().take()).unwrap_or_default();
    drop(restore);
    (r, got)
}
