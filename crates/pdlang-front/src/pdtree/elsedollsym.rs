//! ELSE's `dollsym`: the loader writes the canvas environment it realises against into the box, for the control
//! layer to lower in the pd modes.
//!
//! What the class does (ELSE `Source/Control/dollsym.c`, pd-else ea4610c): `[dollsym [depth] [sym]]` takes a first
//! float as the depth (truncated, negative 0) and walks from the root of the box's own canvas (`canvas_getrootfor`)
//! `depth` roots up while an owner exists, as `receiver` does ([`super::elsenames::walked`]). A first symbol after
//! it is realised against that root (`canvas_realizedollar`, [`super::elsenames::realize`]) and stored; without one
//! the stored symbol is the empty symbol. `bang` outputs the stored symbol; `symbol s`, and an `anything` with no
//! arguments (its selector `s`), realise `s` against the root, store it and output it; an `anything` with arguments
//! does nothing; there is no float method, so a float goes to the `anything` method with one argument and does
//! nothing. One symbol outlet.
//!
//! The root's environment is known when the loader expands the box, the symbols it realises only when the patch
//! runs, so the loader replaces the box by one of the class [`DOLLSYM_CLASS`] whose creation arguments are that
//! environment and the stored symbol, realised ([`replacement`]): `<$0> <k> <arg 1> ... <arg k> [<stored>]`. The
//! control layer realises each symbol it gets against them (`control/dollsym.rs`).
//!
//! Which spellings are the class: `else/dollsym` always, the bare `dollsym` only when the compile's `--ext-path`
//! holds a descriptor of the library `else` (the rule of ELSE's `args`, [`super::elseargs::is_args_class`]).

use super::elseargs::Frame;
use super::elsenames::Atom;

/// The class of the box that replaces a `dollsym` in the pd modes: what the control layer lowers.
pub const DOLLSYM_CLASS: &str = "else/dollsym";

/// Is the box class `class` ELSE's `dollsym` in a pd mode: `else/dollsym`, or `dollsym` when the compile loads a
/// descriptor of the library `else`.
pub fn is_dollsym_class(class: &str) -> bool {
    class == DOLLSYM_CLASS || (class == "dollsym" && super::elseargs::else_loaded())
}

/// The depth and the symbol (as written) of the arguments `atoms` (`dollsym_new`): a first float is the depth, a
/// first symbol after it the symbol; every other atom is ignored.
pub fn creation(atoms: &[Atom]) -> (usize, Option<String>) {
    let mut rest = atoms;
    let mut depth = 0;
    if let Some(Atom::Float(v)) = rest.first() {
        // `(int)argval`, a negative depth 0
        depth = if v.is_nan() || *v < 1.0 {
            0
        } else {
            v.min(i32::MAX as f64) as usize
        };
        rest = &rest[1..];
    }
    let sym = match rest.first() {
        Some(Atom::Symbol(s)) => Some(s.clone()),
        _ => None,
    };
    (depth, sym)
}

/// Can the environment argument or stored symbol `a` be written as one atom of the replacing box and read back with
/// the same text: a float as Pd reads it, or a plain symbol ([`super::elsenames::plain_name`]).
pub fn writable(a: &str) -> bool {
    crate::pdlex::pd_float_text(a).is_some() || super::elsenames::plain_name(a)
}

/// Can the realised stored symbol `s` be written as the replacing box's last atom and read back as the same text: a
/// plain symbol, or a float text that Pd's `%g` writes back unchanged (the control layer reads a float atom there as
/// that text).
pub fn stored_writable(s: &str) -> bool {
    match crate::pdlex::pd_float_text(s) {
        Some(v) => crate::expr::pdfold::fmt_g(v as f32) == s,
        None => super::elsenames::plain_name(s),
    }
}

/// The record that replaces a `dollsym` box at (`x`, `y`) realising against `env`, its stored symbol `stored`
/// (realised; `None` or empty for the empty symbol). Every argument and the stored symbol are [`writable`].
pub fn replacement(x: &str, y: &str, env: &Frame, stored: Option<&str>) -> String {
    let mut s = format!(
        "#X obj {} {} {} {} {}",
        x,
        y,
        DOLLSYM_CLASS,
        env.zero,
        env.args.len()
    );
    for a in &env.args {
        s.push(' ');
        s.push_str(a);
    }
    if let Some(t) = stored.filter(|t| !t.is_empty()) {
        s.push(' ');
        s.push_str(t);
    }
    s
}
