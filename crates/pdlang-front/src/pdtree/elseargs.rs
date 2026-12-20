//! ELSE's `args` (an abstraction's creation arguments), lowered by the loader itself in the pd modes.
//!
//! What the class does (ELSE `Source/Control/args.c`, pd-else ea4610c): `[args [<sep>] [<depth>]]` copies, when it
//! is created, the arguments of the abstraction that holds it (`canvas_getrootfor`: through any sub-patch), or of
//! the abstraction `depth` owners up (a float argument; negative is 0, and the walk stops at the top-level patch,
//! whose arguments are none). A first symbol argument makes its first character the separator (break mode). It has
//! one outlet and one method, `list`: a bang (a list of no atoms) sends the arguments, any other list, float or
//! symbol replaces them, sending nothing. Without a separator a bang sends `outlet_list` of the arguments (none: a
//! list of no atoms, a bang to most receivers). In break mode it sends one message per segment: a segment starts at
//! a symbol whose first character is the separator, its selector that symbol; the first segment, when it does not
//! start with one, is a list. The atom just after a separator is never itself a separator (the scan starts one atom
//! later), which [`break_segments`] keeps.
//!
//! Every instance's arguments are known when the loader inlines the abstraction, so a box whose input only ever
//! bangs it becomes a box of vanilla Pd that sends the same messages on a bang: `[list append <args>]` without a
//! separator (Pd's `list append` sends `outlet_list` of its stored list on a bang, src/x_list.c `list_append_list`
//! at f009fd8d), and in break mode a message box of one message per segment (`list <atoms>` for a first list
//! segment; a message box sends a message starting with a symbol under that selector, src/m_binbuf.c `binbuf_eval`).
//! A box with any other input is refused ([`bang_only_source`]): what reaches it may replace the arguments.
//!
//! Which spellings are the class: `else/args` always (Pd creates it from ELSE's library folder), the bare `args`
//! only when the compile's `--ext-path` holds a descriptor of the library `else` ([`with_ext_libraries`]): vanilla Pd
//! without ELSE loaded posts "args ... couldn't create".

use crate::pdlex::pd_float_text;
use crate::pdparse::OutletIdx;
use std::cell::RefCell;

thread_local! {
    /// The libraries whose descriptors the compiles on this thread load ([`with_ext_libraries`]).
    static EXT_LIBRARIES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The canvas environments of the root patch and the abstraction instances the loader is expanding on this
    /// thread, outermost first ([`in_instance`]).
    static INSTANCES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}

/// The canvas environment of the root patch or of one abstraction instance: its `$0` (pdlang's numbering) and its
/// creation arguments (none for the root patch), as the loader resolved them.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub zero: u32,
    pub args: Vec<String>,
}

/// Run `f` (the expansion of the root patch or an abstraction instance) with `zero` and `args` as the innermost
/// canvas environment, then drop it (on a panic too).
pub(super) fn in_instance<R>(zero: u32, args: Vec<String>, f: impl FnOnce() -> R) -> R {
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            INSTANCES.with(|s| s.borrow_mut().pop());
        }
    }
    INSTANCES.with(|s| s.borrow_mut().push(Frame { zero, args }));
    let _pop = Pop;
    f()
}

/// The canvas environment at each depth, outermost first: the root patch's, then each instance's being expanded
/// ([`in_instance`]); the last is the file being expanded.
pub(super) fn instance_frames() -> Vec<Frame> {
    INSTANCES.with(|s| s.borrow().clone())
}

/// Run `f` with `libs` as the libraries the compile loads descriptors of, then restore the previous ones (on a
/// panic too). The loader reads them to know whether a bare `args` or `default` is ELSE's ([`is_args_class`],
/// [`super::elsedefault::is_default_class`]).
pub fn with_ext_libraries<R>(libs: Vec<String>, f: impl FnOnce() -> R) -> R {
    struct Restore(Vec<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            EXT_LIBRARIES.with(|l| *l.borrow_mut() = std::mem::take(&mut self.0));
        }
    }
    let _restore = Restore(EXT_LIBRARIES.with(|l| l.replace(libs)));
    f()
}

/// The libraries of the descriptors (`<dir>/*.desc`) in the `--ext-path` directories `dirs`: the first word of each
/// descriptor's `library` line, each library once, in the order found. A directory or file that cannot be read adds
/// nothing (the descriptor load reports it).
pub fn ext_libraries(dirs: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        let mut files: Vec<std::path::PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "desc"))
            .collect();
        files.sort();
        for p in files {
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let lib = text.lines().find_map(|l| {
                let mut w = l.split_whitespace();
                (w.next() == Some("library")).then(|| w.next().map(str::to_string))?
            });
            if let Some(lib) = lib {
                if !out.contains(&lib) {
                    out.push(lib);
                }
            }
        }
    }
    out
}

/// Is the box class `class` ELSE's `args` in a pd mode: `else/args`, or `args` when the compile loads a descriptor of
/// the library `else`.
pub fn is_args_class(class: &str) -> bool {
    class == "else/args" || (class == "args" && else_loaded())
}

/// The ELSE class a box of class `class` is when the pd modes' desugaring lowers it with no descriptor (`sr~`,
/// `nyquist~`: their C calls `value_get`, which pdlang's externals runtime lacks; `message`, whose C calls
/// `canvas_realizedollar`; `click`, whose C adds a method to Pd's canvas class): `else/<class>` always, the bare
/// name when the compile loads a descriptor of the library `else`, as [`is_args_class`].
pub fn else_init_class(class: &str) -> Option<&'static str> {
    ["sr~", "nyquist~", "message", "click"]
        .into_iter()
        .find(|c| class.strip_prefix("else/") == Some(*c) || (class == *c && else_loaded()))
}

/// Does the compile on this thread load a descriptor of the library `else` ([`with_ext_libraries`])?
pub fn else_loaded() -> bool {
    EXT_LIBRARIES.with(|l| l.borrow().iter().any(|n| n == "else"))
}

/// Does outlet `outlet` of a box of class `class` (arguments `args`) send only bangs? `loadbang`, ELSE's `lb` and
/// `loadbanger` (with or without the `else/` prefix), `bng`, and a `trigger` outlet whose argument is `b` / `bang`.
pub fn bang_only_source(class: &str, args: &[&str], outlet: OutletIdx) -> bool {
    let bare = class.strip_prefix("else/").unwrap_or(class);
    match class {
        "loadbang" | "bng" => true,
        "t" | "trigger" => matches!(args.get(outlet.index()), Some(&"b") | Some(&"bang")),
        _ => matches!(bare, "lb" | "loadbanger"),
    }
}

/// Does Pd read the atom text `a` as a float?
fn is_float(a: &str) -> bool {
    pd_float_text(a).is_some()
}

/// The separator and depth of an `args` box from its creation arguments (`args_new`): a first symbol's first
/// character is the separator; the next float (or the first, with no separator) the depth, truncated as C's `(int)`
/// and negative as 0.
pub fn creation(atoms: &[String]) -> (Option<char>, usize) {
    let mut rest = atoms;
    let mut sep = None;
    if let Some(a) = rest.first() {
        if !is_float(a) {
            sep = a.chars().next();
            rest = &rest[1..];
        }
    }
    let depth = rest
        .first()
        .and_then(|a| pd_float_text(a))
        .map(|v| {
            if v.is_nan() || v <= 0.0 {
                0
            } else {
                v.min(i32::MAX as f64) as usize
            }
        })
        .unwrap_or(0);
    (sep, depth)
}

/// One message of break mode: its selector (`None`: a list) and its atoms.
pub type Segment = (Option<String>, Vec<String>);

/// The messages `args_break` sends for the arguments `av` and the separator `sep`, in order. No arguments: one list
/// of no atoms.
pub fn break_segments(av: &[String], sep: char) -> Vec<Segment> {
    let is_sep = |a: &String| !is_float(a) && a.starts_with(sep);
    let ac = av.len() as isize;
    if ac == 0 {
        return vec![(None, Vec::new())];
    }
    let mut out = Vec::new();
    let (mut i, mut first) = (-1isize, true);
    while i < ac {
        let mut j = i + 1;
        while j < ac {
            j += 1;
            if j == ac {
                break;
            }
            if is_sep(&av[j as usize]) {
                break;
            }
        }
        let n = (j - i - 1) as usize;
        if first {
            if is_sep(&av[0]) {
                out.push((Some(av[0].clone()), av[1..n].to_vec()));
            } else {
                out.push((None, av[..n].to_vec()));
            }
            first = false;
        } else {
            let s = i as usize;
            out.push((Some(av[s].clone()), av[s + 1..s + 1 + n].to_vec()));
        }
        i = j;
    }
    out
}

/// The record that replaces an `args` box at (`x`, `y`) with the creation arguments `atoms`, `frames` the
/// arguments of the abstraction instances from the root file (first, none) to the file holding the box (last), and
/// `width` its box width: `#X obj x y list append <args>` without a separator, `#X msg x y <segments>` in break mode
/// (segments joined by ` \, `), each without its `;`.
pub fn replacement(
    x: &str,
    y: &str,
    atoms: &[String],
    frames: &[Vec<String>],
    width: Option<u32>,
) -> String {
    let (sep, depth) = creation(atoms);
    let at = frames
        .len()
        .saturating_sub(1 + depth.min(frames.len().saturating_sub(1)));
    let args: &[String] = frames.get(at).map(Vec::as_slice).unwrap_or(&[]);
    let mut s = match sep {
        Some(sep) if !args.is_empty() => {
            let msgs: Vec<String> = break_segments(args, sep)
                .into_iter()
                .map(|(sel, a)| {
                    std::iter::once(sel.unwrap_or_else(|| "list".to_string()))
                        .chain(a)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            format!("#X msg {} {} {}", x, y, msgs.join(" \\, "))
        }
        _ => {
            let mut s = format!("#X obj {} {} list append", x, y);
            for a in args {
                s.push(' ');
                s.push_str(a);
            }
            s
        }
    };
    if let Some(w) = width {
        s.push_str(&format!(", f {}", w));
    }
    s
}
