//! ELSE's `default` (an abstraction's fallback message), lowered by the loader itself in the pd modes.
//!
//! What the class does (ELSE `Source/Control/default.c`): `[default <atoms>]` stores a message when it is created:
//! nothing with no arguments, else a first symbol argument is its selector and the rest its atoms, or, when the
//! first argument is a float, the selector `list` with every argument. Its left inlet sends the stored message on a
//! bang (`outlet_anything`; nothing stored: `outlet_bang`) and passes every other message through unchanged
//! (`default_any`: `outlet_anything` of the selector and atoms it got). A message into its right inlet (a proxy)
//! replaces the stored message and sends nothing. It has one outlet.
//!
//! With the right inlet unconnected the stored message never changes, so the loader replaces the box with a `[pd
//! default]` sub-patch of vanilla boxes that does the same: `[inlet] -> [route bang]`, whose bang outlet sends a
//! message box of the stored message (`bang` when nothing is stored, `list <atoms>` for a float first argument, the
//! float alone for one float argument, `<selector> <atoms>` otherwise: a message box sends a message starting with a symbol under that selector,
//! src/m_binbuf.c `binbuf_eval` at f009fd8d) and whose reject outlet, like the message box, feeds `[outlet]`. Pd's
//! `route bang` sends a list of no atoms (a bang) to its bang case and every other message to its reject outlet as
//! it came (src/x_connective.c `route_list`, `route_anything`), which is `default_any`'s pass-through. A box whose
//! right inlet is connected is refused: what reaches it replaces the stored message at run time.
//!
//! Which spellings are the class: `else/default` always, the bare `default` only when the compile's `--ext-path`
//! holds a descriptor of the library `else` (the rule of ELSE's `args`, [`super::elseargs::is_args_class`]).

/// Is the box class `class` ELSE's `default` in a pd mode: `else/default`, or `default` when the compile loads a
/// descriptor of the library `else`.
pub fn is_default_class(class: &str) -> bool {
    class == "else/default" || (class == "default" && super::elseargs::else_loaded())
}

/// The body of the message box that sends what a `default` box created with the arguments `atoms` (their text, as
/// written in the box) sends on a bang: `bang` with no arguments, the float alone for one float, `list <atoms>` for
/// more atoms the first of which is a float, else the atoms as they are (the first, a symbol, the selector).
///
/// A list of one float reaches every receiver as that float does: an object without a list method of its own
/// takes it as a float (src/m_class.c `pd_defaultlist` at f009fd8d), an inlet as a float (src/m_obj.c
/// `inlet_list`). The message box `list <f>` into a signal object's inlet sets nothing in pdlang's lowering, the
/// float alone does.
pub fn stored_message(atoms: &[String]) -> String {
    match atoms.first() {
        None => "bang".to_string(),
        Some(a) if crate::pdlex::pd_float_text(a).is_some() => {
            if atoms.len() == 1 {
                a.clone()
            } else {
                format!("list {}", atoms.join(" "))
            }
        }
        Some(_) => atoms.join(" "),
    }
}

/// The records that replace a `default` box at (`x`, `y`) with the creation arguments `atoms`: a `[pd default]`
/// sub-patch (its `#N canvas` header, four boxes, their wires and the `#X restore` at the box's place), each
/// record ended by `;\n` but the last.
pub fn replacement(x: &str, y: &str, atoms: &[String]) -> String {
    format!(
        "#N canvas 0 0 450 300 default 0;\n\
         #X obj 10 10 inlet;\n\
         #X obj 10 40 route bang;\n\
         #X msg 10 70 {};\n\
         #X obj 10 100 outlet;\n\
         #X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n\
         #X connect 1 1 3 0;\n\
         #X connect 2 0 3 0;\n\
         #X restore {} {} pd default",
        stored_message(atoms),
        x,
        y
    )
}
