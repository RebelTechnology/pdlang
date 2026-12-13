//! libpd / pdlang mode: the messages a patch sends to a canvas by its name, `pd-<name>`.
//!
//! Each Pd canvas binds `pd-<its name>` (`canvas_bind`, `canvas_makebindsym`, src/g_canvas.c :740-755 at f009fd8d): a
//! `[pd sub]` binds `pd-sub`, the root patch and each abstraction instance `pd-<file>.pd`, a graph `pd-graph<N>`. A
//! message sent there is a call of one of the canvas class's methods (src/g_canvas.c :2111-2204, src/g_editor.c
//! :5124-5188, src/g_graph.c :1168-1190, src/g_readwrite.c :894-909). The messages read here are the ones whose
//! selector the compile knows: each message of a message box's `;` part to such a name, and each local message of a
//! message box wired into an `s` / `send` of such a name (the pass runs before [`super::lower_pd_sends`] makes the
//! `;` parts sends).
//!
//! * The canvas's GUI methods, [`GUI_METHODS`], set only what a canvas's window shows or its saved state: `vis`
//!   (`canvas_vis`, the window), `dirty` (`canvas_dirty`, the modified flag), `goprect` (`graph_goprect`, the
//!   graph-on-parent rectangle) and `donecanvasdialog` (`canvas_donecanvasdialog`, the properties dialog's scale,
//!   graph-on-parent and ranges). A headless device has no window: each such message gets a
//!   [`super::super::warn::CANVAS_GUI_METHOD`] warning, and the patch is left as it is (the canvas's delivery was
//!   never modelled; a `receive` of the same name still takes the message, as in Pd).
//! * Every other message is refused by name, one error per box (its first such message), a `;` part's at its
//!   message box, a send's at the send (naming the message box): an editing method (dynamic patching: `obj`,
//!   `connect`, `clear`, ...), `loadbang` (the canvas's `loadbang` boxes again), `dsp`, `menuclose` (the canvas
//!   deleted), any other canvas method, and a selector the canvas has no method for (Pd posts `canvas: no method
//!   for '<selector>'`), a float or a list among them; a message whose selector is a `$` argument too.
//! * An `s` / `send` of such a name fed by anything but a message box (a `receive`, a `trigger`, ...: a selector the
//!   compile does not know) is refused at the send.
//! * A `click` message in a patch that holds an ELSE `click` box is left as it is: ELSE's class replaces the
//!   canvas's `click` method, and its own refusal names it (`ext_q::else_click_refusal`).
//!
//! The parsed patch keeps no canvas names, so every `pd-` name is read as a canvas's but Pd's own `pd-dsp-started`
//! / `pd-dsp-stopped`; a `pd-` name no canvas binds is Pd's `error: pd-x: no such object` post, the message dropped.
//! A run-time send name (`[s]` named by its right inlet, a `;` part whose receiver is a `$` symbol) is not read.
//!
//! ELSE's `canvas.setname` ([`pdlang_front::pdtree::elsevar::is_canvas_setname_class`]) binds a canvas, its own or
//! one `depth` levels up, to the name of its first argument (ELSE's `Source/Control/canvas.setname.c`
//! `canvas_setname_new`: `pd_bind` of the canvas, so a `receive` of that name is bound beside it; an empty name binds
//! nothing). Which canvas it is changes nothing here, so each such name, as the loader resolved it (`$0` included), is
//! read as a canvas name too and the box is removed (a comment at its index): it has no outlet and nothing else.
//! A `canvas.setname` with a box wired into it is refused by name (its `name`, `depth` and `mode` methods re-bind
//! the canvas while the patch runs), as is one named by a float other than 0 (Pd cannot create the box: the name is
//! a symbol, `A_DEFSYM`).
//!
//! A refused box becomes a node of [`super::iemmeth::IEMMETH_REFUSED`] at its own index, without its connections,
//! which the class check (`classes::check_node_class`) raises as an error of the box.

use super::{Arg, Node, NodeKind, Patch, Warning};
use pdlang_front::compat::GraphRules;

/// The canvas methods that act only on a canvas's window or saved state, dropped with a warning.
pub(crate) const GUI_METHODS: &[&str] = &["vis", "dirty", "goprect", "donecanvasdialog"];

/// The canvas's editing methods (src/g_canvas.c, src/g_editor.c, src/g_readwrite.c): each makes, deletes, moves or
/// wires boxes.
const EDITING_METHODS: &[&str] = &[
    "obj",
    "msg",
    "floatatom",
    "symbolatom",
    "listbox",
    "text",
    "graph",
    "array",
    "scalar",
    "bng",
    "toggle",
    "vslider",
    "hslider",
    "hdial",
    "vdial",
    "hradio",
    "vradio",
    "vumeter",
    "mycnv",
    "numbox",
    "connect",
    "disconnect",
    "clear",
    "paste",
    "paste-replace",
    "cut",
    "duplicate",
    "triggerize",
    "restore",
    "coords",
    "mergefile",
    "read",
    "tidy",
    "undo",
    "redo",
];

/// The canvas class's other methods (src/g_canvas.c, src/g_editor.c, src/g_graph.c, src/g_readwrite.c).
const OTHER_METHODS: &[&str] = &[
    "loadbang",
    "dsp",
    "menuclose",
    "pop",
    "setbounds",
    "relocate",
    "menu-open",
    "map",
    "click",
    "rename",
    "declare",
    "f",
    "mouse",
    "mouseup",
    "key",
    "motion",
    "copy",
    "selectall",
    "deselectall",
    "reselect",
    "cycleselect",
    "connect_selection",
    "texteditor",
    "editmode",
    "print",
    "menufont",
    "font",
    "zoom",
    "find",
    "findagain",
    "findparent",
    "done-popup",
    "arraydialog",
    "write",
    "savetofile",
    "saveto",
    "saved",
    "menusave",
    "menusaveas",
    "bounds",
    "xticks",
    "xlabel",
    "yticks",
    "ylabel",
    "menuarray",
    "sort",
];

/// Is `name` a canvas's bound name as this pass reads it (module doc): a `pd-` name, or one of `bound`, the names
/// of the patch's `canvas.setname` boxes?
pub(crate) fn is_canvas_name(name: &str, bound: &[String]) -> bool {
    (name.len() > 3
        && name.starts_with("pd-")
        && !matches!(name, "pd-dsp-started" | "pd-dsp-stopped"))
        || bound.iter().any(|b| b == name)
}

/// The patch's `canvas.setname` boxes (module doc).
struct Setnames {
    /// The names they bind, in file order.
    names: Vec<String>,
    /// Each box's index, with its refusal when it is refused.
    boxes: Vec<(usize, Option<String>)>,
}

/// The `canvas.setname` boxes of `patch`, their names and their refusals.
fn setname_boxes(patch: &Patch) -> Setnames {
    let mut out = Setnames {
        names: Vec::new(),
        boxes: Vec::new(),
    };
    for n in patch.nodes.iter().filter(|n| {
        n.kind == NodeKind::Object
            && pdlang_front::pdtree::elsevar::is_canvas_setname_class(&n.name)
    }) {
        let mut why = None;
        match n.args.first() {
            Some(Arg::Sym(s)) if !s.is_empty() => out.names.push(s.clone()),
            Some(Arg::Num(v)) if *v != 0.0 => {
                why = Some(format!(
                "`{}` is named by the float {}: the name is a symbol, and Pd cannot create the box",
                n.name, v
            ))
            }
            _ => {}
        }
        if let Some(e) = patch.edges.iter().find(|e| e.dst_node == n.index) {
            let src = patch.node(e.src_node).map_or("?", |s| s.name.as_str());
            why = Some(format!(
                "`{}` gets messages from `{}` (node {}): its `name`, `depth` and `mode` methods re-bind the canvas \
                 name while the patch runs, which is not supported in libpd / pdlang mode",
                n.name, src, e.src_node
            ));
        }
        out.boxes.push((n.index, why));
    }
    out
}

/// Replace box `g` of `out` (of class `class`) by the refusal `why`, without its connections.
fn refuse(out: &mut Patch, g: usize, class: &str, why: String) {
    if let Some(m) = out.nodes.iter_mut().find(|m| m.index == g) {
        *m = Node {
            index: g,
            kind: NodeKind::Object,
            name: super::iemmeth::IEMMETH_REFUSED.to_string(),
            args: vec![Arg::Sym(class.to_string()), Arg::Num(g as f64)],
            body: vec![why],
        };
    }
    out.edges.retain(|e| e.src_node != g && e.dst_node != g);
}

/// What a message to a canvas does here: dropped (a GUI method) or refused, with why.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Verdict {
    Drop,
    Refuse(String),
}

/// The selector of one message's atoms as Pd reads it, `None` when it is a `$` argument: a bare message is `bang`,
/// one starting with a number `float` or `list`.
fn selector(atoms: &[String]) -> Option<String> {
    let Some(first) = atoms.first() else {
        return Some("bang".to_string());
    };
    if first.contains('$') {
        return None;
    }
    if pdlang_front::pdlex::pd_float_text(first).is_some() {
        return Some(if atoms.len() == 1 { "float" } else { "list" }.to_string());
    }
    Some(first.clone())
}

/// The verdict on one message (its atoms) sent to canvas name `name`; `from` names the message box in a send's
/// refusal (` from `msg` (node N)`), empty for a `;` part's.
pub(crate) fn verdict(name: &str, atoms: &[String], from: &str) -> (Option<String>, Verdict) {
    let Some(sel) = selector(atoms) else {
        return (
            None,
            Verdict::Refuse(format!(
                "a message whose selector `{}` is a `$` argument{}, sent to the canvas name `{}`, may call any \
                 canvas method: not supported in libpd / pdlang mode",
                atoms[0].replace("\\$", "$"),
                from,
                name
            )),
        );
    };
    if GUI_METHODS.contains(&sel.as_str()) {
        return (Some(sel), Verdict::Drop);
    }
    let why = if EDITING_METHODS.contains(&sel.as_str()) {
        "an editing method: dynamic patching changes the canvas the compile has built".to_string()
    } else if sel == "loadbang" {
        "it sends `loadbang` to the canvas's boxes again".to_string()
    } else if sel == "dsp" {
        "it turns the canvas's DSP on or off".to_string()
    } else if sel == "menuclose" {
        "it closes the canvas, deleting its boxes".to_string()
    } else if OTHER_METHODS.contains(&sel.as_str()) {
        "a canvas method pdlang does not model".to_string()
    } else {
        format!(
            "the canvas has no method for it: Pd posts `canvas: no method for '{}'`",
            sel
        )
    };
    let text = format!(
        "`{}`{} sent to the canvas name `{}` ({}) is not supported in libpd / pdlang mode",
        sel, from, name, why
    );
    (Some(sel), Verdict::Refuse(text))
}

/// The messages of one message part's atoms, split at each `,`.
fn messages(atoms: &[String]) -> Vec<Vec<String>> {
    atoms
        .split(|t| t == "\\,")
        .filter(|m| !m.is_empty())
        .map(|m| m.to_vec())
        .collect()
}

/// Message box `n`'s local part and its `;` parts as Pd reads them ([`super::pd_remote_parts`], the parts
/// [`super::lower_pd_sends`] makes sends): `None` for a box of another form.
fn parts(n: &Node) -> Option<super::PdRemoteParts> {
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return None;
    }
    if !n.body.iter().any(|t| t.contains(';')) {
        return Some((n.body.clone(), Vec::new()));
    }
    super::pd_remote_parts(n)
}

/// One message sent to a canvas name.
struct Sent {
    /// The box a refusal names: the message box of a `;` part, else the send.
    at: usize,
    /// The box sending it: the message box (its warning's box), or the source of a send's input.
    from: usize,
    /// The canvas name.
    name: String,
    /// The message's atoms, `None` from a source that is no message box.
    atoms: Option<Vec<String>>,
}

/// The messages of `patch` sent to a canvas name (`bound`: the `canvas.setname` names), in file order.
fn canvas_messages(patch: &Patch, bound: &[String]) -> Vec<Sent> {
    let mut out = Vec::new();
    for n in &patch.nodes {
        if n.kind == NodeKind::Placeholder && n.name == "msg" {
            for (r, atoms) in parts(n).map(|p| p.1).unwrap_or_default() {
                if is_canvas_name(&r, bound) {
                    for m in messages(&atoms) {
                        out.push(Sent {
                            at: n.index,
                            from: n.index,
                            name: r.clone(),
                            atoms: Some(m),
                        });
                    }
                }
            }
            continue;
        }
        if !super::is_send_obj(n) {
            continue;
        }
        let Some(Arg::Sym(name)) = n.args.first() else {
            continue;
        };
        if !is_canvas_name(name, bound) {
            continue;
        }
        for e in patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == 0)
        {
            let Some(src) = patch.node(e.src_node) else {
                continue;
            };
            let sent = |atoms| Sent {
                at: n.index,
                from: src.index,
                name: name.clone(),
                atoms,
            };
            if src.kind == NodeKind::Placeholder && src.name == "msg" {
                let Some((local, _)) = parts(src) else {
                    continue;
                };
                out.extend(messages(&local).into_iter().map(|m| sent(Some(m))));
            } else {
                out.push(sent(None));
            }
        }
    }
    out
}

/// libpd / pdlang mode: every message the patch sends to a canvas name, dropped with its warning or refused, and
/// each `canvas.setname` box removed or refused, as the module doc says. A patch with no such message or box is
/// returned unchanged; hvcc mode always is.
pub(crate) fn lower_pd_canvas_methods(patch: &Patch) -> Patch {
    if patch.compat.rules().graph_rules() == GraphRules::Hvcc {
        return patch.clone();
    }
    let setnames = setname_boxes(patch);
    let msgs = canvas_messages(patch, &setnames.names);
    if msgs.is_empty() && setnames.boxes.is_empty() {
        return patch.clone();
    }
    let mut out = patch.clone();
    let mut refused: Vec<usize> = Vec::new();
    for (g, why) in &setnames.boxes {
        let Some(n) = patch.node(*g) else {
            continue;
        };
        if let Some(why) = why {
            refused.push(*g);
            refuse(&mut out, *g, &n.name, why.clone());
        } else if let Some(m) = out.nodes.iter_mut().find(|m| m.index == *g) {
            m.kind = NodeKind::Placeholder;
            m.name = "text".to_string();
            m.args.clear();
            m.body.clear();
        }
    }
    // ELSE's `click` class replaces the canvas's `click` method (vanilla's opens the window) with one that bangs the
    // canvas's `click` boxes: with such a box in the patch a `click` message is left to its own refusal
    // (`ext_q::else_click_refusal`).
    let else_click = patch
        .nodes
        .iter()
        .any(|n| n.kind == NodeKind::Object && matches!(n.name.as_str(), "click" | "else/click"));
    for s in msgs {
        if else_click
            && s.atoms.as_ref().and_then(|a| a.first()).map(String::as_str) == Some("click")
        {
            continue;
        }
        let (Some(at), Some(from)) = (patch.node(s.at), patch.node(s.from)) else {
            continue;
        };
        let via = if s.at == s.from {
            String::new()
        } else {
            format!(" from `{}` (node {})", from.name, from.index)
        };
        let v = match &s.atoms {
            Some(atoms) => verdict(&s.name, atoms, &via),
            None => (
                None,
                Verdict::Refuse(format!(
                    "a message{} to the canvas name `{}`, whose selector the compile does not know, may call any \
                     canvas method: not supported in libpd / pdlang mode",
                    via, s.name
                )),
            ),
        };
        match v {
            (Some(sel), Verdict::Drop) => {
                super::super::warn::emit(Warning::new(
                    super::super::warn::CANVAS_GUI_METHOD,
                    Some(from.index),
                    super::cerr(
                        from,
                        &format!(
                            "`{}` to the canvas name `{}` dropped: a canvas's GUI method, which changes only the \
                             canvas's window or saved state, and a headless device has no window",
                            sel, s.name
                        ),
                    ),
                ));
            }
            (_, Verdict::Refuse(why)) => {
                if refused.contains(&s.at) {
                    continue;
                }
                refused.push(s.at);
                // The refused box becomes the refusal, without its connections: no earlier stage reports its
                // messages first, and a census that removes the box it names removes the refusal with it.
                refuse(&mut out, s.at, &at.name, why);
            }
            (None, Verdict::Drop) => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "canvasmeth_tests.rs"]
mod canvasmeth_tests;
