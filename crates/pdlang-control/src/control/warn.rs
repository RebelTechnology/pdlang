//! Compile-time warnings: each has a stable name (the `-W<name>` the public driver takes), the box it is about
//! when there is one, and its text.
//!
//! A producer makes a [`Warning`] and either returns it (a plan's `warnings`, a front-end pass's list, the loader's
//! `LoadInfo.warnings`) or hands it to [`emit`]. Inside [`collect`] (the public driver's compile,
//! `pdlang_codegen::compile::build_warned`) an emitted warning is kept, once, in the order it was raised, for the
//! driver to render through its diagnostic system, or (the `dev route` and `dev queue-diag` commands, which run the
//! front-end passes more than once) to print each once; outside one (the `render-emit-*` commands, the unit tests) it
//! is printed on standard error as the `pdlang: warning: <text>` line it always was.
//!
//! `Warning` and the names are the front end's (`pdlang_front::diag`), so that the loader names its warnings where it
//! finds them; they are re-exported here, where the sink is.

use std::cell::RefCell;

pub use super::msg::{
    STATIC_CLASS_REFUSALS, STATIC_CONTROL_OUTPUT, STATIC_GUI_ATOM, STATIC_NOT_PART,
    STATIC_RUNTIME_INPUT, STATIC_SIGNAL_READ, STATIC_TABLES, STATIC_TIMED_CLASS,
    STATIC_VALUE_COMPUTATION,
};
pub use pdlang_front::diag::{
    is_name, Warning, BINOP_ARGUMENT, CANVAS_GUI_METHOD, CLONE_RUN_TIME_SOURCE, DELAY_POOL_CAP,
    DISPLAY_CHAIN, DOLLAR_ZERO_VALUE, DROPPED_BOX, DROPPED_CONNECTION, DROPPED_UNKNOWN_CLASS,
    EXTRA_ARGUMENTS, EXT_DESCRIPTOR_OVERRIDE, EXT_MESSAGE_HEAP, FEXPR_RUN_TIME_INDEX, HOST_GUI_BOX,
    HOST_SYMBOL_RECEIVE, HOST_UNREACHABLE_RECEIVE, HV_OBJ_SUBPATCH, IGNORED_SIGNAL_MESSAGE,
    LINE_PREFIX, MISSING_DELWRITE, NAMES, NEVER_FIRES, QUEUE_FALLBACK, REPEATED_CONNECTION,
    SOUNDFILE_EMBEDDED, SOUNDFILE_NOT_EMBEDDED, SOUNDFILE_NOT_FOUND, SOUNDFILE_REREAD,
    UNEXPOSED_RECEIVE, UNKNOWN_RECORD, UNKNOWN_WARNING_OPTION, UNPROVEN_SIGNAL_ORDER,
    UNSENT_RECEIVE, UNUSED_COMMAND_LINE_ARGUMENT, UNUSED_EMBED_FILE, UNUSED_HOST_RECEIVE,
    UNUSED_HOST_SEND,
};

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
            if !v.iter().any(|k| k.repeats(&w)) {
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
