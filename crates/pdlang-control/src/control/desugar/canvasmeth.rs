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
//! * `loadbang` is the canvas's `canvas_loadbang` (src/g_canvas.c :1138-1180): it loadbangs the canvas's abstraction
//!   instances (searching its plain sub-patches for them), then its plain sub-patches, then its own boxes in box
//!   order, each `[loadbang]` box banging its outlet again, at the time the message is sent. Every canvas bound to
//!   the name takes it, the one bound last first (a canvas binds at its restore, `canvas_restore`). For a name
//!   bound by `[pd <name>]` sub-patches (the loader keeps the name on the restore's placeholder, `pd <name>`) the
//!   message is lowered: a hidden `[r pd-<name>] -> [route loadbang] -> [t b ...]` takes the sends to the name
//!   (the `;` parts become sends after this pass), its outlets, right to left, connected as each `[loadbang]` box in
//!   that order is, so the static schedule and the run-time queue run it as any send. It is refused, at the box
//!   that sends it, each with its own text, when: a canvas bound to the name holds a box whose `loadbang` method is
//!   not a `[loadbang]` box's (an IEM GUI's init, ELSE's `lb`, an external's; a `clone` is the loader's sub-patch
//!   of abstraction instances by then, `pdtree::clone`, which is loadbanged as Pd loadbangs a clone's instances); a
//!   `receive` of the name
//!   takes it too (their order is not modelled); the canvas's loadbangs reach the sending box again, so Pd runs the
//!   loadbangs inside each other until its stack overflows (a `delay`, `pipe` or `metro` on the way runs it later,
//!   no recursion); or no `[pd]` sub-patch binds the name as the compile reads it (the root's and an abstraction
//!   instance's `pd-<file>.pd`, a canvas name made by a `$` argument). A `loadbang` from a message box to a name set
//!   while the patch runs (an `[s]` named by its right inlet, a `;` part whose receiver is a `$` argument) may reach
//!   a canvas and is refused too.
//! * Every other message is refused by name, one error per box (its first such message), a `;` part's at its
//!   message box, a send's at the send (naming the message box): an editing method (dynamic patching: `obj`,
//!   `connect`, `clear`, ...), `dsp`, `menuclose` (the canvas deleted), any other canvas method, and a selector the
//!   canvas has no method for (Pd posts `canvas: no method for '<selector>'`), a float or a list among them; a
//!   message whose selector is a `$` argument too.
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

use super::{Arg, Edge, Node, NodeKind, Patch, Warning};
use crate::pdparse::{PdCanvas, SUB_BASE};
use pdlang_front::compat::GraphRules;
use pdlang_front::diag;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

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
        out.boxes.push((n.index.untyped(), why));
    }
    out
}

/// Replace box `g` of `out` (of class `class`) by the refusal `why`, without its connections.
fn refuse(out: &mut Patch, g: usize, class: &str, why: String) {
    if let Some(m) = out
        .nodes
        .iter_mut()
        .find(|m| m.index == NodeId::from_untyped(g))
    {
        *m = Node {
            index: NodeId::from_untyped(g),
            kind: NodeKind::Object,
            name: super::iemmeth::IEMMETH_REFUSED.to_string(),
            args: vec![Arg::Sym(class.to_string()), Arg::Num(g as f64)],
            body: vec![why],
        };
    }
    out.edges
        .retain(|e| e.src_node != NodeId::from_untyped(g) && e.dst_node != NodeId::from_untyped(g));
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
                            at: n.index.untyped(),
                            from: n.index.untyped(),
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
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
        {
            let Some(src) = patch.node(e.src_node) else {
                continue;
            };
            let sent = |atoms| Sent {
                at: n.index.untyped(),
                from: src.index.untyped(),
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

/// The vanilla classes, besides `[loadbang]`, with a `loadbang` method (the IEM GUIs' init, src/g_bang.c, g_toggle.c,
/// g_slider.c, g_radio.c, g_numbox.c), by every name Pd creates them by.
const LOADBANG_METHOD_GUIS: &[&str] = &[
    "bng",
    "tgl",
    "toggle",
    "nbx",
    "my_numbox",
    "hsl",
    "vsl",
    "hslider",
    "vslider",
    "hradio",
    "vradio",
    "hdl",
    "vdl",
    "rdb",
    "radiobut",
    "radiobutton",
];

/// The classes whose output comes later than their input: a `loadbang` that reaches its sender through one runs
/// again then, not inside itself.
const LATER_CLASSES: &[&str] = &["delay", "del", "pipe", "metro"];

/// Does box `n` have a `loadbang` method that is not a `[loadbang]` box's (an IEM GUI, ELSE's `lb` / `initmess`, a
/// lowered C external whose descriptor lists the method)?
fn other_loadbang_method(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && (LOADBANG_METHOD_GUIS.contains(&n.name.as_str())
            || super::super::ext_q::is_else_lb(n)
            || super::super::ext_q::is_else_initmess(n)
            || (super::super::is_lowered_external(&n.name)
                && super::super::ext::ext_class(&n.name)
                    .is_some_and(|c| c.methods.iter().any(|m| m == "loadbang"))))
}

/// The name sub-canvas `c` binds without its `pd-`, as its restore keeps it (`pd <name>`): `None` for an abstraction
/// instance (`pd-<file>.pd`), a graph and a sub-patch whose restore keeps no name.
fn subpatch_name<'a>(patch: &'a Patch, c: &PdCanvas) -> Option<&'a str> {
    if c.abstraction {
        return None;
    }
    let r = patch.node(NodeId::from_untyped(c.parent * SUB_BASE + c.ordinal))?;
    if r.kind != NodeKind::Placeholder || r.name != "restore" || r.body.first()? != "pd" {
        return None;
    }
    r.body.get(1).map(String::as_str)
}

/// Is node `i` in canvas `k` or one of its sub-canvases?
fn in_canvas(patch: &Patch, k: usize, i: usize) -> bool {
    let mut c = i / SUB_BASE;
    for _ in 0..=patch.pd_canvases.len() {
        if c == k {
            return true;
        }
        match patch.pd_canvases.get(&c) {
            Some(pc) if c != 0 => c = pc.parent,
            _ => return false,
        }
    }
    false
}

/// The sub-canvases in the order Pd binds their names: at each restore (`canvas_restore` renames the canvas,
/// src/g_canvas.c :1113-1125), so a canvas after the canvases inside it, siblings in box order.
fn bind_order(patch: &Patch) -> Vec<usize> {
    let mut kids: std::collections::BTreeMap<usize, Vec<(usize, usize)>> = Default::default();
    for (&k, c) in &patch.pd_canvases {
        kids.entry(c.parent).or_default().push((c.ordinal, k));
    }
    fn post(
        c: usize,
        kids: &std::collections::BTreeMap<usize, Vec<(usize, usize)>>,
        out: &mut Vec<usize>,
        depth: usize,
    ) {
        let mut v = kids.get(&c).cloned().unwrap_or_default();
        v.sort();
        for (_, k) in v {
            if depth < 64 && k != c {
                post(k, kids, out, depth + 1);
                out.push(k);
            }
        }
    }
    let mut out = Vec::new();
    post(0, &kids, &mut out, 0);
    out
}

/// The `[loadbang]` boxes a `loadbang` sent to canvas name `name` fires, in the order Pd fires them, or why it is
/// refused (module doc). Every canvas bound to the name takes the message, the one bound last first (`pd_bind`,
/// src/m_pd.c :129-158); in each, `canvas_loadbang` (src/g_canvas.c :1138-1180) loadbangs the abstraction instances
/// first, then the sub-patches, then the canvas's own boxes, as Pd's load-time walk does
/// ([`super::super::hvinit::pd_init_order`]).
fn loadbang_boxes(patch: &Patch, name: &str) -> Result<Vec<usize>, Diag> {
    let unknown = || {
        "the compile knows no `[pd]` sub-patch bound to it: a root patch's or an abstraction instance's \
         `pd-<file>.pd`, or a name made at load by a `$` argument, is not read; it would send `loadbang` to the \
         canvas's boxes again"
            .into()
    };
    let Some(want) = name.strip_prefix("pd-") else {
        return Err(unknown());
    };
    let mut targets = Vec::new();
    for k in bind_order(patch) {
        match patch
            .pd_canvases
            .get(&k)
            .and_then(|c| subpatch_name(patch, c))
        {
            Some(n) if n.contains('$') => return Err(unknown()),
            Some(n) if n == want => targets.push(k),
            _ => {}
        }
    }
    if targets.is_empty() {
        return Err(unknown());
    }
    targets.reverse();
    if let Some(r) = patch
        .nodes
        .iter()
        .find(|n| super::is_recv_obj(n) && matches!(n.args.first(), Some(Arg::Sym(s)) if s == name))
    {
        return Err(diag!(
            "`{}` (node {}) takes the message too, and the order of a canvas and a receive bound to one name is \
             not modelled",
            r.name, r.index
        ).at_node(r.index, &r.name));
    }
    let mut out = Vec::new();
    for k in targets {
        let inside: Vec<&Node> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && in_canvas(patch, k, n.index.untyped()))
            .collect();
        if let Some(n) = inside.iter().find(|n| other_loadbang_method(n)) {
            return Err(diag!(
                "the canvas holds `{}` (node {}), whose `loadbang` method is not a `[loadbang]` box's",
                n.name, n.index
            ));
        }
        let lbs: Vec<usize> = inside
            .iter()
            .filter(|n| n.name == "loadbang")
            .map(|n| n.index.untyped())
            .collect();
        out.extend(super::super::hvinit::pd_init_order(
            &patch.pd_canvases,
            &lbs,
            |_| None,
        ));
    }
    Ok(out)
}

/// The boxes the outlets of `lbs` are connected into.
fn fed_by(patch: &Patch, lbs: &[usize]) -> Vec<usize> {
    patch
        .edges
        .iter()
        .filter(|e| lbs.contains(&e.src_node.untyped()))
        .map(|e| e.dst_node.untyped())
        .collect()
}

/// Does a `loadbang` to the canvas name whose boxes are `lbs` reach box `sender` again, through connections, sends
/// to receives and the `loadbang`s of `lowered` (each canvas name the pass lowers, with its boxes), not through a
/// box whose output comes later ([`LATER_CLASSES`])?
fn reaches(patch: &Patch, lbs: &[usize], sender: usize, lowered: &[(String, Vec<usize>)]) -> bool {
    let to_name = |r: &str| -> Vec<usize> {
        let mut v: Vec<usize> = patch
            .nodes
            .iter()
            .filter(|n| {
                super::is_recv_obj(n) && matches!(n.args.first(), Some(Arg::Sym(s)) if s == r)
            })
            .map(|n| n.index.untyped())
            .collect();
        if let Some((_, b)) = lowered.iter().find(|(n, _)| n == r) {
            v.extend(fed_by(patch, b));
        }
        v
    };
    let mut seen = std::collections::HashSet::new();
    let mut todo = fed_by(patch, lbs);
    while let Some(i) = todo.pop() {
        if i == sender {
            return true;
        }
        if !seen.insert(i) {
            continue;
        }
        let Some(n) = patch.node(NodeId::from_untyped(i)) else {
            continue;
        };
        if n.kind == NodeKind::Object && LATER_CLASSES.contains(&n.name.as_str()) {
            continue;
        }
        todo.extend(
            patch
                .edges
                .iter()
                .filter(|e| e.src_node == NodeId::from_untyped(i))
                .map(|e| e.dst_node.untyped()),
        );
        if super::is_send_obj(n) {
            if let Some(Arg::Sym(r)) = n.args.first() {
                todo.extend(to_name(r));
            }
        }
        for (r, _) in parts(n).map(|p| p.1).unwrap_or_default() {
            todo.extend(to_name(&r));
        }
    }
    false
}

/// The `loadbang` of each lowered canvas name (`name`, its boxes `lbs`): a hidden `[r <name>] -> [route loadbang] ->
/// [t b ...]` whose outlets, right to left, are connected as each box of `lbs` in turn is, so a `loadbang` sent to the
/// name ([`super::lower_pd_sends`] makes a `;` part a send) bangs what the boxes bang, in Pd's order. Another message
/// to the name leaves the `route` by its unconnected outlet, as the canvas drops a GUI method here.
fn wire_loadbangs(out: &mut Patch, name: &str, lbs: &[usize], nest: Option<(u32, usize)>) {
    let mut next = out
        .nodes
        .iter()
        .map(|n| n.index.untyped())
        .max()
        .unwrap_or(0)
        + 1;
    let after = super::after_file_serial(out);
    let mut push = |out: &mut Patch, name: &str, args: Vec<Arg>| {
        let i = next;
        next += 1;
        out.nodes.push(Node {
            index: NodeId::from_untyped(i),
            kind: NodeKind::Object,
            name: name.to_string(),
            args,
            body: Vec::new(),
        });
        if let Some((d, _)) = nest {
            out.nesting.insert(NodeId::from_untyped(i), (d, after + i));
        }
        i
    };
    let r = push(out, "r", vec![Arg::Sym(name.to_string())]);
    let rt = push(out, "route", vec![Arg::Sym("loadbang".to_string())]);
    let t = push(out, "t", vec![Arg::Sym("b".to_string()); lbs.len()]);
    let mut edges = vec![
        Edge {
            src_node: NodeId::from_untyped(r),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(rt),
            dst_inlet: InletIdx::new(0),
        },
        Edge {
            src_node: NodeId::from_untyped(rt),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(t),
            dst_inlet: InletIdx::new(0),
        },
    ];
    for (k, lb) in lbs.iter().enumerate() {
        for e in out
            .edges
            .iter()
            .filter(|e| e.src_node == NodeId::from_untyped(*lb))
        {
            edges.push(Edge {
                src_node: NodeId::from_untyped(t),
                src_outlet: OutletIdx::new(lbs.len() - 1 - k),
                dst_node: e.dst_node,
                dst_inlet: e.dst_inlet,
            });
        }
    }
    out.edges.extend(edges);
}

/// A `loadbang` from a message box sent to a name set while the patch runs (an `[s]` with no name, a `;` part whose
/// receiver is a `$` argument), which may be a canvas's: why it is refused, at box `at`.
fn runtime_name_loadbangs(patch: &Patch) -> Vec<(usize, String)> {
    let is_lb = |m: &[String]| m.first().map(String::as_str) == Some("loadbang");
    let mut out: Vec<(usize, String)> = Vec::new();
    for n in &patch.nodes {
        if n.kind == NodeKind::Placeholder && n.name == "msg" {
            if let Some(r) = n
                .body
                .split(|t| t == "\\;")
                .skip(1)
                .filter_map(|g| g.split_first())
                .find(|(r, a)| r.contains('$') && messages(a).iter().any(|m| is_lb(m)))
                .map(|(r, _)| r)
            {
                out.push((
                    n.index.untyped(),
                    format!(
                        "`loadbang` sent to the name `{}`, which a `$` argument sets while the patch runs and may be \
                         a canvas's (it would send `loadbang` to the canvas's boxes again), is not supported in \
                         libpd / pdlang mode",
                        r.replace("\\$", "$")
                    ),
                ));
            }
        }
        if !super::is_send_obj(n) || !n.args.is_empty() {
            continue;
        }
        let from = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
            .filter_map(|e| patch.node(e.src_node))
            .find(|s| parts(s).is_some_and(|(l, _)| messages(&l).iter().any(|m| is_lb(m))));
        if let Some(s) = from {
            out.push((
                n.index.untyped(),
                format!(
                    "`loadbang` from `{}` (node {}) sent to the name its right inlet sets while the patch runs, \
                     which may be a canvas's (it would send `loadbang` to the canvas's boxes again), is not \
                     supported in libpd / pdlang mode",
                    s.name, s.index
                ),
            ));
        }
    }
    out
}

/// libpd / pdlang mode: every message the patch sends to a canvas name, dropped with its warning, lowered (a
/// `loadbang`) or refused, and each `canvas.setname` box removed or refused, as the module doc says. A patch with no
/// such message or box is returned unchanged; hvcc mode always is.
pub(crate) fn lower_pd_canvas_methods(patch: &Patch) -> Patch {
    if patch.compat.rules().graph_rules() == GraphRules::Hvcc {
        return patch.clone();
    }
    let setnames = setname_boxes(patch);
    let msgs = canvas_messages(patch, &setnames.names);
    let runtime = runtime_name_loadbangs(patch);
    if msgs.is_empty() && setnames.boxes.is_empty() && runtime.is_empty() {
        return patch.clone();
    }
    let mut out = patch.clone();
    let mut refused: Vec<usize> = Vec::new();
    for (at, why) in runtime {
        if !refused.contains(&at) {
            let class = patch
                .node(NodeId::from_untyped(at))
                .map_or(String::new(), |n| n.name.clone());
            refused.push(at);
            refuse(&mut out, at, &class, why);
        }
    }
    // The `loadbang`s sent to a canvas name: each name's boxes, or why it is refused; the boxes that send them.
    let mut lb_names: Vec<(String, Result<Vec<usize>, Diag>)> = Vec::new();
    let mut lb_sent: Vec<(usize, String)> = Vec::new();
    for (g, why) in &setnames.boxes {
        let Some(n) = patch.node(NodeId::from_untyped(*g)) else {
            continue;
        };
        if let Some(why) = why {
            refused.push(*g);
            refuse(&mut out, *g, &n.name, why.clone());
        } else if let Some(m) = out
            .nodes
            .iter_mut()
            .find(|m| m.index == NodeId::from_untyped(*g))
        {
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
        let (Some(at), Some(from)) = (
            patch.node(NodeId::from_untyped(s.at)),
            patch.node(NodeId::from_untyped(s.from)),
        ) else {
            continue;
        };
        let via = if s.at == s.from {
            String::new()
        } else {
            format!(" from `{}` (node {})", from.name, from.index)
        };
        let v = match &s.atoms {
            Some(atoms) if selector(atoms).as_deref() == Some("loadbang") => {
                if !lb_names.iter().any(|(n, _)| *n == s.name) {
                    lb_names.push((s.name.clone(), loadbang_boxes(patch, &s.name)));
                }
                match &lb_names.iter().find(|(n, _)| *n == s.name).expect("resolved").1 {
                    Ok(_) => {
                        lb_sent.push((s.at, s.name.clone()));
                        continue;
                    }
                    Err(why) => (
                        Some("loadbang".to_string()),
                        Verdict::Refuse(format!(
                            "`loadbang`{} sent to the canvas name `{}` ({}) is not supported in libpd / pdlang \
                             mode",
                            via, s.name, why
                        )),
                    ),
                }
            }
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
                super::super::warn::emit(Warning::of(super::super::warn::CANVAS_GUI_METHOD, super::cerr::<Diag>(from,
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
    let lowered: Vec<(String, Vec<usize>)> = lb_names
        .into_iter()
        .filter_map(|(n, r)| r.ok().map(|b| (n, b)))
        .collect();
    for (at, name) in &lb_sent {
        if refused.contains(at) {
            continue;
        }
        let lbs = &lowered.iter().find(|(n, _)| n == name).expect("lowered").1;
        if !reaches(patch, lbs, *at, &lowered) {
            continue;
        }
        let class = patch
            .node(NodeId::from_untyped(*at))
            .map_or(String::new(), |n| n.name.clone());
        let via = match patch.node(NodeId::from_untyped(*at)) {
            Some(n) if super::is_send_obj(n) => " from a message box",
            _ => "",
        };
        refused.push(*at);
        refuse(
            &mut out,
            *at,
            &class,
            format!(
                "`loadbang`{} sent to the canvas name `{}` (the canvas's loadbangs reach the box that sends it, so \
                 Pd runs them inside each other until its stack overflows) is not supported in libpd / pdlang mode",
                via, name
            ),
        );
    }
    for (name, lbs) in &lowered {
        let senders: Vec<usize> = lb_sent
            .iter()
            .filter(|(at, n)| n == name && !refused.contains(at))
            .map(|(at, _)| *at)
            .collect();
        if lbs.is_empty() || senders.is_empty() {
            continue;
        }
        let nest = senders
            .iter()
            .find_map(|i| patch.nesting.get(&NodeId::from_untyped(*i)).copied());
        wire_loadbangs(&mut out, name, lbs, nest);
    }
    out
}

#[cfg(test)]
#[path = "canvasmeth_tests.rs"]
mod canvasmeth_tests;
