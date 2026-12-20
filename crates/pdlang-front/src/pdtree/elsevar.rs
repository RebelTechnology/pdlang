//! ELSE's `var` (a list of named Pd values) and `canvas.edit` (its canvas's edit mode), lowered by the loader itself
//! in the pd modes.
//!
//! What `var` does (ELSE `Source/Control/var.c`): `[var n1 .. nk]` holds a reference to the Pd value of each name
//! (`value_get`; a float argument names the value `float`, `atom_getsymbol`, src/m_atom.c at f009fd8d). A bang
//! sends the list of the k values' floats out of its one outlet (`outlet_list`); a list sets the first `min(ac, k)`
//! values to `atom_getfloat` of its atoms and sends nothing; an empty list is a bang. It has a bang and a list
//! method only: a float reaches the list method as a list of one float (it sets `n1`), a symbol as a list of one
//! symbol (src/m_class.c `pd_defaultsymbol`: it sets `n1` to 0), any other selector posts `no method`.
//!
//! The loader replaces the box with a `[pd var]` sub-patch of vanilla boxes: `[inlet] -> [route bang]`, whose bang
//! outlet (a bang, or a list of no atoms: src/x_connective.c `route_list`) fires a `[t b .. b]` reading every name
//! into a `[pack f .. f]`, the last name first so the pack's left inlet, which sends, fires last; its reject outlet
//! (a float or a list) goes into an `[unpack f .. f]` whose outlet i sets `[value n_i]`. `unpack` drops the atoms
//! past its k outlets as `var_list` does, and sets the values right to left, which no box sees (setting a value
//! sends nothing). The sub-patch differs from `var` only for a symbol atom (`unpack` posts a type mismatch where
//! `var` sets 0) and a selector other than bang, float and list, so a box wired from a source that may send one is
//! refused ([`var_input_refusal`]), as is a `var` with no name (the value named by the empty symbol is the one a
//! nameless `[value]` reads before its name is set).
//!
//! What `canvas.edit` does (ELSE `Source/Control/canvas.edit.c`): it sends its canvas's `gl_edit` (0 under libpd,
//! which runs no editor) on its `loadbang` at `LB_LOAD` and on a bang; the editor's `editmode` messages, sent to the
//! canvas's address, never come. The loader replaces the box with an `nbx` whose init flag is set and whose value is
//! 0: on `LB_LOAD` it sends its value (src/g_numbox.c `my_numbox_loadbang`) and on a bang the same
//! (`my_numbox_bang`), from the box's own index, so it fires among its canvas's own loadbang boxes in box order
//! (src/g_canvas.c `canvas_loadbangsubpatches`), where a sub-patch's `[loadbang]` would fire before them. Its
//! number box sets and sends any float it gets, so a box wired from a source that may send anything but a bang is
//! refused.
//!
//! Which spellings are the classes: `else/var` and `else/canvas.edit` always, the bare names only when the compile's
//! `--ext-path` holds a descriptor of the library `else` (the rule of ELSE's `args`,
//! [`super::elseargs::is_args_class`]). The same rule names ELSE's `canvas.setname` ([`is_canvas_setname_class`]),
//! which the loader keeps for the control layer.

use crate::pdlex::{Kind, Token};
use crate::pdparse::OutletIdx;

/// Is the box class `class` ELSE's `var` in a pd mode: `else/var`, or `var` when the compile loads a descriptor of
/// the library `else`.
pub fn is_var_class(class: &str) -> bool {
    class == "else/var" || (class == "var" && super::elseargs::else_loaded())
}

/// Is the box class `class` ELSE's `canvas.edit` in a pd mode: `else/canvas.edit`, or `canvas.edit` when the
/// compile loads a descriptor of the library `else`.
pub fn is_canvas_edit_class(class: &str) -> bool {
    class == "else/canvas.edit" || (class == "canvas.edit" && super::elseargs::else_loaded())
}

/// Is the box class `class` ELSE's `canvas.setname` in a pd mode: `else/canvas.setname`, or `canvas.setname` when
/// the compile loads a descriptor of the library `else`. The loader keeps the box; the control layer reads its name
/// as a canvas's and removes it (`control::desugar::canvasmeth`).
pub fn is_canvas_setname_class(class: &str) -> bool {
    class == "else/canvas.setname" || (class == "canvas.setname" && super::elseargs::else_loaded())
}

/// The name of the value a `var` creation argument `a` (its text, as written in the box) refers to: the argument
/// itself, or `float` for a float (`atom_getsymbol`).
pub fn value_name(a: &str) -> String {
    if crate::pdlex::pd_float_text(a).is_some() {
        "float".to_string()
    } else {
        a.to_string()
    }
}

/// The records that replace a `var` box at (`x`, `y`) with the creation arguments `names` (at least one): a `[pd
/// var]` sub-patch (its `#N canvas` header, its boxes, their wires and the `#X restore` at the box's place), each
/// record ended by `;\n` but the last.
pub fn var_replacement(x: &str, y: &str, names: &[String]) -> String {
    let k = names.len();
    let names: Vec<String> = names.iter().map(|n| value_name(n)).collect();
    let bangs = vec!["b"; k].join(" ");
    let floats = vec!["f"; k].join(" ");
    // box indices: 0 inlet, 1 route, 2 trigger, 3.. the read values, then pack, outlet, unpack, the set values
    let (pack, outlet, unpack, set) = (3 + k, 4 + k, 5 + k, 6 + k);
    let mut s = String::from("#N canvas 0 0 450 300 var 0;\n");
    s.push_str("#X obj 10 10 inlet;\n#X obj 10 40 route bang;\n");
    s.push_str(&format!("#X obj 10 70 t {};\n", bangs));
    for (i, n) in names.iter().enumerate() {
        s.push_str(&format!("#X obj {} 100 v {};\n", 10 + 60 * i, n));
    }
    s.push_str(&format!("#X obj 10 130 pack {};\n", floats));
    s.push_str("#X obj 10 160 outlet;\n");
    s.push_str(&format!("#X obj 200 70 unpack {};\n", floats));
    for (i, n) in names.iter().enumerate() {
        s.push_str(&format!("#X obj {} 100 v {};\n", 200 + 60 * i, n));
    }
    let mut wire = |a: usize, o: usize, b: usize, i: usize| {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    };
    wire(0, 0, 1, 0);
    wire(1, 0, 2, 0);
    wire(1, 1, unpack, 0);
    for i in 0..k {
        wire(2, i, 3 + i, 0);
        wire(3 + i, 0, pack, i);
        wire(unpack, i, set + i, 0);
    }
    wire(pack, 0, outlet, 0);
    s.push_str(&format!("#X restore {} {} pd var", x, y));
    s
}

/// The record that replaces a `canvas.edit` box at (`x`, `y`): an init number box of value 0 with no send or
/// receive name.
pub fn canvas_edit_replacement(x: &str, y: &str) -> String {
    format!(
        "#X obj {} {} nbx 5 14 -1e+37 1e+37 0 1 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256",
        x, y
    )
}

/// What a source wired into a `var` box may send that the lowering does not give as `var` does, or `None`: an
/// object box of class `class` (arguments `args`) at outlet `outlet`, or a message box of the atoms `msg`
/// ([`msg_refusal`]). The objects refused send a symbol: `symbol`, `makefilename`, `list tosymbol`, and a
/// `trigger` outlet whose argument is `s` / `symbol` or `a` / `anything` (which passes on what it gets). Any other
/// source is taken to send bangs, floats and lists of floats.
pub fn var_input_refusal(class: Option<&str>, args: &[&str], outlet: OutletIdx) -> Option<String> {
    match class {
        Some("symbol") | Some("makefilename") => Some("a symbol".to_string()),
        Some("list") if args.first() == Some(&"tosymbol") => Some("a symbol".to_string()),
        Some("t") | Some("trigger") => match args.get(outlet.index()) {
            Some(&"s") | Some(&"symbol") => Some("a symbol".to_string()),
            Some(&"a") | Some(&"anything") => Some("any message it gets".to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// What a message box of the atoms `msg` sends out of its outlet that a `var` box does not take as a bang or a list
/// of floats, or `None`: each part before its first `;` (the parts after it go to receivers) is a bang, a float, a
/// `list` / `float` of floats and dollars, or a message that starts with a float or a dollar and holds only floats
/// and dollars. A dollar's value is the message's argument, a float wherever the box is fed floats.
pub fn msg_refusal(msg: &[Token]) -> Option<String> {
    let numeric = |t: &Token| matches!(t.kind, Kind::Float(_) | Kind::Dollar(_));
    let outlet_part = msg
        .iter()
        .position(|t| t.kind == Kind::EscSemi)
        .map_or(msg, |at| &msg[..at]);
    for part in outlet_part.split(|t| t.kind == Kind::EscComma) {
        let Some(first) = part.first() else {
            continue;
        };
        let ok = if numeric(first) {
            part.iter().all(numeric)
        } else if first.kind == Kind::Symbol {
            match first.text.as_str() {
                "bang" => true,
                "list" | "float" => part[1..].iter().all(numeric),
                _ => false,
            }
        } else {
            false
        };
        if !ok {
            let text: Vec<&str> = part.iter().map(|t| t.text.as_str()).collect();
            return Some(format!("`{}`", text.join(" ")));
        }
    }
    None
}
