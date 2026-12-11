//! ELSE's `format`: the loader spells the class as the control layer lowers it in the pd modes
//! (`control/elseformat.rs`).
//!
//! Its format is its creation argument, which Pd's load expands (a `$0` or `$k` in it is the canvas's), so the box
//! needs no rewrite beyond its class: `else/format` always, the bare `format` only when the compile's `--ext-path`
//! holds a descriptor of the library `else` (the rule of ELSE's `args`, [`super::elseargs::is_args_class`]), written
//! [`FORMAT_CLASS`] ([`replacement`]).

/// The class the control layer lowers ELSE's `format` as.
pub const FORMAT_CLASS: &str = "else/format";

/// Is the box class `class` ELSE's `format` in a pd mode: `else/format`, or `format` when the compile loads a
/// descriptor of the library `else`.
pub fn is_format_class(class: &str) -> bool {
    class == FORMAT_CLASS || (class == "format" && super::elseargs::else_loaded())
}

/// The record that replaces a `format` box at (`x`, `y`) whose creation atoms are written `args`: the same box of
/// the class [`FORMAT_CLASS`].
pub fn replacement(x: &str, y: &str, args: &[String]) -> String {
    let mut s = format!("#X obj {} {} {}", x, y, FORMAT_CLASS);
    for a in args {
        s.push(' ');
        s.push_str(a);
    }
    s
}
