//! libpd / pdlang mode: the IEM GUIs' own methods sent from a message box, lowered as Pd's methods do or refused by
//! name.
//!
//! [`super::desugar_gui`] lowers an IEM GUI as its value (a `float` body for `hsl` `vsl` `nbx` `hradio` `vradio`,
//! Pd's toggle for `tgl`, a bang for `bng`, the graph of [`super::dial`] for `hdl` / `vdl`), which takes floats and
//! bangs only. A message box wired straight into the GUI's inlet whose message's selector is one of the class's
//! methods below is read here; the edge from the box then goes to a NEW `[route <the selectors>]` whose last
//! (reject) outlet feeds the body, so every other message reaches the body as before. Per selector (Pd 0.56-5 at
//! f009fd8d, every class at compatibility level >= 46, where a slider, `nbx` and radio send the float they hold
//! unclipped):
//! * no effect on what the box sends, so its outlet stays unconnected: a slider's `range`, `log`, `lin`, `steady`
//!   (`src/g_slider.c` `slider_range` / `slider_log` / `slider_lin` re-set `x_val`, the drawn position, from
//!   `x_fval` and return before any change, `slider_set` :515-517; `slider_bang` :362-372 sends `x_fval`), an
//!   `nbx`'s `lin` and `log_height` (`src/g_numbox.c`: only `x_lin0_log1` / `x_k`, the drag step), an `hradio` /
//!   `vradio`'s `number` (`src/g_radio.c` `radio_number`: `x_on`, the drawn cell; `radio_bang` sends `x_fval`), a
//!   `bng`'s `flashtime` (the drawing), and `init` (`x_loadinit`, read only when the box is sent `loadbang`) unless
//!   it may change the flag while the patch loads ([`at_load`]) or the patch also sends the box `loadbang`.
//! * the editor methods, likewise no effect on what the box sends and no console post on a headless Pd (every body
//!   only sets drawing state and redraws when the canvas is visible): `color`, `delta`, `pos`, `size`, `label_pos`,
//!   `label_font` (`A_GIMME`, any arguments) and `label` (`A_DEFSYM`: none or a name; a number is Pd's "Bad
//!   arguments" error) on every class here, `orientation` (`A_FLOAT`) on a slider and a radio (`hdl` / `vdl` make
//!   a radio). The shared bodies are `src/g_all_guis.c` `iemgui_label` :534, `iemgui_label_pos` :541,
//!   `iemgui_label_font` :549, `iemgui_size` :593, `iemgui_delta` :603, `iemgui_pos` :611, `iemgui_color` :619; the
//!   per-class ones that do more: `src/g_slider.c` `slider_size` (re-clips the drawn range `x_val` / drag step `x_k`,
//!   then `slider_set(x, x_fval)`, which returns at once for the value it holds), `slider_orientation` (swaps width
//!   and height), `src/g_numbox.c` `my_numbox_size` / `my_numbox_label_font` (the digit width), `src/g_radio.c`
//!   `radio_orientation`, `src/g_toggle.c` / `src/g_bang.c` `*_size` (the square's side). Registered at
//!   `src/g_slider.c` :785-814, `src/g_toggle.c` :391-399, `src/g_bang.c` :437-456, `src/g_numbox.c` :775-794,
//!   `src/g_radio.c` :702-725.
//! * `set f` (a slider, `nbx`, radio): the value, no output: the body `float`'s right inlet. A `tgl`'s `set` and
//!   `nonzero` (`src/g_toggle.c` `toggle_set` / `toggle_nonzero`) change Pd's toggle's `x_on` / `x_nonzero`: the
//!   `tgl` becomes the graph of [`tgl_graph`] with those cells.
//! * `loadbang` (no argument: `LB_LOAD`): with the init flag set the box sends what it holds (`slider_loadbang`,
//!   `my_numbox_loadbang`, `radio_loadbang`, `bng_loadbang`): a bang into the body; without it nothing.
//! * `send NAME` / `receive NAME` (`src/g_all_guis.c` `iemgui_send` / `iemgui_receive`, `empty` = none): each name
//!   the box may send to (the record's and each `send` message's) gets a NEW `[spigot]` on the body's outlet into a
//!   `[send NAME]`, open only for the record's name, and each `send` message closes every spigot but its name's (a
//!   NEW `[route NAME ...]` on the route's outlet, `[0(` / `[1(` boxes into the spigots); a receive name likewise
//!   gets a `[receive NAME]` through a spigot into the route.
//!
//! Refused by name ([`IEMMETH_REFUSED`], raised by the class check, `classes::check_node_class`), with what Pd does:
//! an `nbx`'s `range` / `log` (`my_numbox_check_minmax` clips the stored value), a dial's `number` (the cells its
//! floats are clipped to), an `hradio` / `vradio`'s `single_change` / `double_change` (Pd posts an error), `init` at
//! load that may change the flag, `loadbang` when an `init` message may change the flag or on a `tgl` with its init
//! flag set, a `tgl`'s `set` with its init flag set, and a `send` / `receive` name that another box receives or that
//! equals a send / receive name of the same box (`iemgui_verify_snd_ne_rcv`: the box then stops sending what it is
//! sent).
//!
//! Left as it was (the earlier refusal): a GUI `-fhost-gui` lists, one whose body [`super::desugar_gui`] did not lower,
//! a message box with a `;` part or a `$` in a method's name argument, a method message whose arguments are not
//! the ones Pd's argument check takes (a `set` with other than one number, ...), and a method sent through the
//! GUI's receive name or from anything but a message box wired to it.

use super::{is_recv_obj, Arg, Edge, HashSet, Node, NodeKind, Patch, GUI_GEN_TAG};

/// The class of the node a refused method becomes; its args are the GUI's class and node, its body the reason.
pub(crate) const IEMMETH_REFUSED: &str = "__iemgui_method";

/// The IEM GUI classes whose methods this pass reads.
const CLASSES: &[&str] = &[
    "hsl", "vsl", "tgl", "hradio", "vradio", "hdl", "vdl", "nbx", "bng",
];

/// What a method does to the lowered box.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Meth {
    Nop,
    Set,
    Nonzero,
    Loadbang,
    Init,
    Send,
    Receive,
    Refuse(&'static str),
}

const NBX_CLIP: &str =
    "it clips the value the box holds to the new range, `my_numbox_check_minmax`";
const DIAL_NUMBER: &str = "it changes the number of cells the dial's floats are clipped to";
const RADIO_CHANGE: &str =
    "vanilla Pd posts \"radio: no method for '...'\" for a radio that is not an old dial";

/// The argument shape Pd's method takes (`class_addmethod`'s types): `A_FLOAT` (exactly one number taken; more are
/// ignored by Pd, one is required), `A_DEFSYM` (a name, read only when it is the only argument: `Sym`; or none or a
/// symbol, more ignored: `DefSym`), `A_DEFFLOAT` / none, `A_GIMME`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Float,
    Sym,
    DefSym,
    NoArg,
    Any,
}

fn method(class: &str, sel: &str) -> Option<(Meth, Shape)> {
    let slider = matches!(class, "hsl" | "vsl");
    let radio = matches!(class, "hradio" | "vradio");
    let dial = matches!(class, "hdl" | "vdl");
    let nbx = class == "nbx";
    Some(match sel {
        "loadbang" => (Meth::Loadbang, Shape::NoArg),
        "init" => (Meth::Init, Shape::Float),
        "send" => (Meth::Send, Shape::Sym),
        "receive" => (Meth::Receive, Shape::Sym),
        "range" if slider => (Meth::Nop, Shape::Any),
        "log" | "lin" if slider => (Meth::Nop, Shape::Any),
        "steady" if slider => (Meth::Nop, Shape::Float),
        "lin" if nbx => (Meth::Nop, Shape::Any),
        "log_height" if nbx => (Meth::Nop, Shape::Float),
        "range" | "log" if nbx => (Meth::Refuse(NBX_CLIP), Shape::Any),
        "number" if radio => (Meth::Nop, Shape::Float),
        "number" if dial => (Meth::Refuse(DIAL_NUMBER), Shape::Float),
        "single_change" | "double_change" if radio => (Meth::Refuse(RADIO_CHANGE), Shape::Any),
        "flashtime" if class == "bng" => (Meth::Nop, Shape::Any),
        "color" | "delta" | "pos" | "size" | "label_pos" | "label_font" => (Meth::Nop, Shape::Any),
        "label" => (Meth::Nop, Shape::DefSym),
        "orientation" if slider || radio || dial => (Meth::Nop, Shape::Float),
        "set" if slider || radio || nbx || class == "tgl" => (Meth::Set, Shape::Float),
        "nonzero" if class == "tgl" => (Meth::Nonzero, Shape::Float),
        _ => return None,
    })
}

/// A number token or a `$N` (a message-time argument).
fn number_like(t: &str) -> bool {
    t.parse::<f64>().is_ok()
        || t.strip_prefix("\\$")
            .or_else(|| t.strip_prefix('$'))
            .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
}

/// A name argument pdlang reads as Pd does: a plain symbol, no `$`, `\`, quote or `,` / `;`.
fn plain_name(t: &str) -> bool {
    t.parse::<f64>().is_err() && !t.chars().any(|c| matches!(c, '$' | '\\' | '"' | ',' | ';'))
}

/// The message box's parts (split at `\,`), or `None` when it has a `;` part or a `,` / `;` inside a token.
fn parts(m: &Node) -> Option<Vec<Vec<String>>> {
    if m.kind != NodeKind::Placeholder || m.name != "msg" {
        return None;
    }
    let mut out = vec![Vec::new()];
    for t in &m.body {
        if t == "\\," {
            out.push(Vec::new());
        } else if t.contains(',') || t.contains(';') {
            return None;
        } else {
            out.last_mut().expect("part").push(t.clone());
        }
    }
    Some(out.into_iter().filter(|p| !p.is_empty()).collect())
}

/// The record's init flag (`iem_inttosymargs`, bit 0 of the integer part of the class's flag argument).
fn init_flag(n: &Node) -> bool {
    let i = match n.name.as_str() {
        "hsl" | "vsl" | "nbx" => 5,
        "tgl" => 1,
        "hradio" | "vradio" | "hdl" | "vdl" => 2,
        "bng" => 3,
        _ => return false,
    };
    matches!(n.args.get(i), Some(Arg::Num(v)) if (*v as i64) & 1 == 1)
}

/// The record's (send, receive) names, `empty` = none.
fn record_names(n: &Node) -> (Option<String>, Option<String>) {
    let (si, ri) = match n.name.as_str() {
        "hsl" | "vsl" | "nbx" => (6, 7),
        "tgl" => (2, 3),
        "hradio" | "vradio" | "hdl" | "vdl" | "bng" => (4, 5),
        _ => return (None, None),
    };
    let name = |i: usize| match n.args.get(i) {
        Some(Arg::Sym(s)) if s != "empty" => Some(s.clone()),
        _ => None,
    };
    (name(si), name(ri))
}

/// Whether a message from box `m` may reach it while the patch loads: a backward walk from `m` that reaches a
/// `[loadbang]`, an IEM GUI with its init flag (it sends at load) or a receive (its senders are not followed), and
/// stops at the boxes that send only later (`delay`, `metro`, `pipe`, `line`, `vline~`, `timer`).
pub(crate) fn at_load(patch: &Patch, m: usize) -> bool {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut todo = vec![m];
    while let Some(i) = todo.pop() {
        if !seen.insert(i) {
            continue;
        }
        if let Some(n) = patch.node(i) {
            if n.kind == NodeKind::Object {
                let c = n.name.as_str();
                if matches!(
                    c,
                    "delay" | "del" | "metro" | "pipe" | "line" | "vline~" | "timer"
                ) {
                    continue;
                }
                if c == "loadbang" || is_recv_obj(n) || (CLASSES.contains(&c) && init_flag(n)) {
                    return true;
                }
            }
        }
        todo.extend(
            patch
                .edges
                .iter()
                .filter(|e| e.dst_node == i)
                .map(|e| e.src_node),
        );
    }
    false
}

/// One method message to one GUI.
struct Part {
    meth: Meth,
    sel: String,
    args: Vec<String>,
    msg: usize,
}

/// The GUI's lowering plan, or `Err(reason)` for its first refused method, or `Ok(None)` to leave it as it was.
fn read_gui(patch: &Patch, g: &Node) -> Result<Option<Vec<Part>>, &'static str> {
    let mut out: Vec<Part> = Vec::new();
    let mut any = false;
    for e in patch.edges.iter().filter(|e| e.dst_node == g.index) {
        let m = match patch.node(e.src_node) {
            Some(m) if m.kind == NodeKind::Placeholder && m.name == "msg" => m,
            _ => continue,
        };
        if e.dst_inlet != 0 {
            continue;
        }
        let ps = match parts(m) {
            Some(ps) => ps,
            None => {
                if m.body.iter().any(|t| t.contains(';')) {
                    return Ok(None);
                }
                continue;
            }
        };
        for p in ps {
            let (meth, shape) = match method(&g.name, &p[0]) {
                Some(x) => x,
                None => continue,
            };
            any = true;
            let args = p[1..].to_vec();
            let ok = match shape {
                Shape::Float => !args.is_empty() && number_like(&args[0]),
                Shape::Sym => args.len() == 1 && plain_name(&args[0]),
                Shape::DefSym => args.first().is_none_or(|a| plain_name(a)),
                Shape::NoArg => args.is_empty(),
                Shape::Any => true,
            } && !(matches!(meth, Meth::Set | Meth::Nonzero) && args.len() != 1);
            if !ok {
                return Ok(None);
            }
            if out.iter().all(|q| q.msg != m.index || q.sel != p[0]) {
                out.push(Part {
                    meth,
                    sel: p[0].clone(),
                    args,
                    msg: m.index,
                });
            }
        }
    }
    if !any {
        return Ok(None);
    }
    Ok(Some(out))
}

/// Why the plan refuses, checked against the patch.
fn refusal(patch: &Patch, g: &Node, plan: &[Part]) -> Option<String> {
    let class = g.name.as_str();
    if let Some(p) = plan.iter().find(|p| matches!(p.meth, Meth::Refuse(_))) {
        if let Meth::Refuse(why) = p.meth {
            return Some(refusal_text(class, &p.sel, why));
        }
    }
    let flag = init_flag(g);
    let may_change = |p: &Part| match p.args[0].parse::<f64>() {
        Ok(v) => (v != 0.0) != flag,
        Err(_) => true,
    };
    let inits: Vec<&Part> = plan.iter().filter(|p| p.meth == Meth::Init).collect();
    if inits.iter().any(|p| may_change(p) && at_load(patch, p.msg)) {
        return Some(refusal_text(
            class,
            "init",
            "at load it changes whether the box sends its value when the patch loads",
        ));
    }
    let has_lb = plan.iter().any(|p| p.meth == Meth::Loadbang);
    if has_lb && inits.iter().any(|p| may_change(p)) {
        return Some(refusal_text(
            class,
            "loadbang",
            "an `init` message changes whether it sends the box's value",
        ));
    }
    if class == "tgl" && flag {
        if has_lb {
            return Some(refusal_text(
                class,
                "loadbang",
                "on a `tgl` saved with its init flag, it sends the value the box holds without toggling",
            ));
        }
        if plan.iter().any(|p| p.meth == Meth::Set) {
            return Some(refusal_text(
                class,
                "set",
                "on a `tgl` saved with its init flag, the value it sets is what the box sends at load",
            ));
        }
    }
    // Send / receive names.
    let (s0, r0) = record_names(g);
    let sends: Vec<String> = s0
        .iter()
        .cloned()
        .chain(
            plan.iter()
                .filter(|p| p.meth == Meth::Send)
                .map(|p| p.args[0].clone()),
        )
        .filter(|s| s != "empty")
        .collect();
    let recvs: Vec<String> = r0
        .iter()
        .cloned()
        .chain(
            plan.iter()
                .filter(|p| p.meth == Meth::Receive)
                .map(|p| p.args[0].clone()),
        )
        .filter(|s| s != "empty")
        .collect();
    let dynamic = plan
        .iter()
        .any(|p| matches!(p.meth, Meth::Send | Meth::Receive));
    if dynamic && sends.iter().any(|s| recvs.contains(s)) {
        return Some(refusal_text(
            class,
            if plan.iter().any(|p| p.meth == Meth::Send) {
                "send"
            } else {
                "receive"
            },
            "a send name equal to the box's receive name stops it sending what it is sent, \
             `iemgui_verify_snd_ne_rcv`",
        ));
    }
    for p in plan.iter().filter(|p| p.meth == Meth::Receive) {
        let n = &p.args[0];
        if n == "empty" || Some(n) == r0.as_ref() {
            continue;
        }
        let other = patch.nodes.iter().any(|o| {
            o.index != g.index
                && ((is_recv_obj(o) && o.args.first() == Some(&Arg::Sym(n.clone())))
                    || (CLASSES.contains(&o.name.as_str())
                        && o.kind == NodeKind::Object
                        && record_names(o).1.as_ref() == Some(n)))
        });
        if other {
            return Some(refusal_text(
                class,
                "receive",
                "another box receives the name: the order of the receivers is not modelled",
            ));
        }
    }
    None
}

/// The refusal text of a method.
pub(crate) fn refusal_text(class: &str, method: &str, why: &str) -> String {
    format!(
        "`{}`'s `{}` method ({}) is not supported in libpd / pdlang mode",
        class, method, why
    )
}

/// The class check's refusal of a node this pass made ([`IEMMETH_REFUSED`]): (the GUI as a node to name, the text).
pub(crate) fn refused(n: &Node) -> Option<(Node, String)> {
    if n.kind != NodeKind::Object || n.name != IEMMETH_REFUSED {
        return None;
    }
    let class = match n.args.first() {
        Some(Arg::Sym(s)) => s.clone(),
        _ => return None,
    };
    let index = match n.args.get(1) {
        Some(Arg::Num(v)) => *v as usize,
        _ => n.index,
    };
    Some((
        Node {
            index,
            kind: NodeKind::Object,
            name: class,
            args: Vec::new(),
            body: Vec::new(),
        },
        n.body.join(" "),
    ))
}

/// The node each message box's edge into GUI `g` reaches in `p` (the lowered body), when one node does for all.
fn body_of(parsed: &Patch, p: &Patch, g: usize) -> Option<usize> {
    let mut found: Option<usize> = None;
    for e in parsed.edges.iter().filter(|e| e.dst_node == g) {
        let others: HashSet<usize> = parsed
            .edges
            .iter()
            .filter(|x| x.src_node == e.src_node && x.dst_node != g)
            .map(|x| x.dst_node)
            .collect();
        for x in p
            .edges
            .iter()
            .filter(|x| x.src_node == e.src_node && !others.contains(&x.dst_node))
        {
            if x.dst_inlet != 0 || found.is_some_and(|b| b != x.dst_node) {
                return None;
            }
            found = Some(x.dst_node);
        }
    }
    found
}

/// The node of `p` that sends what GUI `g`'s outlet sent in `parsed`: the source of `p`'s edge into the far end of one
/// of `g`'s edges, or of the edge into the `send` the name pass made for `g`'s send name.
fn outlet_node(parsed: &Patch, p: &Patch, g: usize) -> Option<usize> {
    let new = |i: usize| i == g || parsed.node(i).is_none();
    for e in parsed.edges.iter().filter(|e| e.src_node == g) {
        if let Some(x) = p
            .edges
            .iter()
            .find(|x| x.dst_node == e.dst_node && x.dst_inlet == e.dst_inlet && new(x.src_node))
        {
            return Some(x.src_node);
        }
    }
    let tag_of = |n: &Node| n.body.first().map(|t| t.as_str()) == Some(GUI_GEN_TAG);
    p.nodes
        .iter()
        .filter(|n| n.name == "send" && tag_of(n) && n.body.get(2) == Some(&g.to_string()))
        .find_map(|n| p.edges.iter().find(|e| e.dst_node == n.index))
        .map(|e| e.src_node)
}

/// libpd / pdlang mode: every IEM GUI a message box sends one of its methods to, lowered or refused as this module's
/// head says. `parsed` is the patch before [`super::desugar_gui`], `p` the lowered one. A patch with no such message
/// is returned unchanged.
pub(crate) fn lower_pd_iemgui_methods(parsed: &Patch, p: &Patch) -> Patch {
    if p.compat.follows_hvcc() {
        return p.clone();
    }
    let listed = super::super::host::displayed_gui_nodes();
    let mut out = p.clone();
    let mut bld = Builder {
        next: out.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0),
        nesting: None,
    };
    for g in &parsed.nodes {
        if g.kind != NodeKind::Object
            || !CLASSES.contains(&g.name.as_str())
            || listed.contains(&g.index)
        {
            continue;
        }
        let plan = match read_gui(parsed, g) {
            Ok(Some(plan)) => plan,
            _ => continue,
        };
        let b = match body_of(parsed, p, g.index) {
            Some(b) => b,
            None => continue,
        };
        let body_class = out.node(b).map(|n| n.name.clone()).unwrap_or_default();
        let expect = match g.name.as_str() {
            "tgl" => body_class == "tgl" || body_class == "f",
            "bng" => body_class == "bng",
            "hdl" | "vdl" => body_class == "route",
            _ => body_class == "float",
        };
        if !expect {
            continue;
        }
        let msgs: Vec<usize> = parsed
            .edges
            .iter()
            .filter(|e| e.dst_node == g.index)
            .map(|e| e.src_node)
            .filter(|&m| parsed.node(m).is_some_and(|n| n.name == "msg"))
            .collect();
        bld.nesting = out.nesting.get(&b).cloned();
        let edge = |out: &mut Patch, s: usize, so: usize, d: usize, di: usize| {
            out.edges.push(Edge {
                src_node: s,
                src_outlet: so,
                dst_node: d,
                dst_inlet: di,
            })
        };
        // A `tgl` saved on with its init flag has the body of `lower_iemgui_init`, not Pd's toggle.
        let refuse = refusal(parsed, g, &plan).or_else(|| {
            plan.iter()
                .find(|p| matches!(p.meth, Meth::Set | Meth::Nonzero))
                .filter(|_| g.name == "tgl" && body_class != "tgl")
                .map(|p| refusal_text("tgl", &p.sel, "on a `tgl` saved on with its init flag"))
        });
        // A refusal: the message boxes' edges into the body go, so no earlier stage (the plan's edge check, the
        // simulation) reports the message first, and an unconnected refusal node (never dropped, `classes::dropped_box`)
        // makes the class check name the method.
        if let Some(why) = refuse {
            bld.obj(
                &mut out,
                IEMMETH_REFUSED,
                vec![Arg::Sym(g.name.clone()), Arg::Num(g.index as f64)],
                vec![why],
            );
            out.edges
                .retain(|e| !(e.dst_node == b && msgs.contains(&e.src_node)));
            continue;
        }
        // A message box that feeds only this box loses the parts that change nothing it sends (the static schedule
        // has no symbol messages), and a `loadbang` part becomes the bang the box then sends; a box left empty loses
        // its edges. The boxes still holding a method part go through the route.
        let flag = init_flag(g);
        let mut routed: Vec<usize> = Vec::new();
        for &m in &msgs {
            let only_g = parsed
                .edges
                .iter()
                .filter(|e| e.src_node == m)
                .all(|e| e.dst_node == g.index && e.dst_inlet == 0);
            let ps = match out.node(m).and_then(parts) {
                Some(ps) if only_g => ps,
                _ => {
                    if plan.iter().any(|p| p.msg == m) && !routed.contains(&m) {
                        routed.push(m);
                    }
                    continue;
                }
            };
            let keep: Vec<Vec<String>> = ps
                .into_iter()
                .filter_map(|p| match method(&g.name, &p[0]).map(|x| x.0) {
                    Some(Meth::Nop | Meth::Init) => None,
                    Some(Meth::Loadbang) => flag.then(|| vec!["bang".to_string()]),
                    _ => Some(p),
                })
                .collect();
            if keep.iter().any(|p| method(&g.name, &p[0]).is_some()) && !routed.contains(&m) {
                routed.push(m);
            }
            let body: Vec<String> = keep.join(&"\\,".to_string());
            if let Some(n) = out.nodes.iter_mut().find(|n| n.index == m) {
                if body.is_empty() {
                    // Nothing left to send: the box becomes a comment, as an inert GUI does.
                    n.name = "text".to_string();
                    n.args.clear();
                }
                n.body = body;
            }
            if keep.is_empty() {
                out.edges.retain(|e| e.src_node != m && e.dst_node != m);
            }
        }
        if routed.is_empty() {
            continue;
        }
        let msgs = routed;
        let retarget = |out: &mut Patch, to: usize| {
            for e in out.edges.iter_mut() {
                if e.dst_node == b && msgs.contains(&e.src_node) {
                    e.dst_node = to;
                    e.dst_inlet = 0;
                }
            }
        };
        // The route: one outlet per selector of a routed box, in first-message order, then the reject outlet into
        // the body.
        let mut sels: Vec<(String, Meth)> = Vec::new();
        for p in plan.iter().filter(|p| msgs.contains(&p.msg)) {
            if !sels.iter().any(|(s, _)| *s == p.sel) {
                sels.push((p.sel.clone(), p.meth));
            }
        }
        let route = bld.obj(
            &mut out,
            "route",
            sels.iter().map(|(s, _)| Arg::Sym(s.clone())).collect(),
            Vec::new(),
        );
        retarget(&mut out, route);
        // A `tgl` with `set` / `nonzero` becomes Pd's toggle with its cells reachable.
        let cells = if g.name == "tgl"
            && sels
                .iter()
                .any(|(_, m)| matches!(m, Meth::Set | Meth::Nonzero))
        {
            Some(tgl_graph(&mut out, b, &mut bld))
        } else {
            None
        };
        // The node whose outlet is the box's: the toggle graph's `[t f f]`, else the one `p` sends the box's output
        // from (a dial's `[t a]`, else the body).
        let src = cells
            .map(|c| c.2)
            .unwrap_or_else(|| outlet_node(parsed, p, g.index).unwrap_or(b));
        edge(&mut out, route, sels.len(), b, 0);
        let (s0, r0) = record_names(g);
        for (j, (sel, meth)) in sels.iter().enumerate() {
            match meth {
                Meth::Nop | Meth::Init | Meth::Refuse(_) => {}
                Meth::Set => match cells {
                    Some((x, _, _)) => edge(&mut out, route, j, x, 1),
                    None => edge(&mut out, route, j, b, 1),
                },
                Meth::Nonzero => {
                    let (_, nz, _) = cells.expect("tgl cells");
                    let sel0 = bld.obj(&mut out, "sel", vec![Arg::Num(0.0)], Vec::new());
                    edge(&mut out, route, j, sel0, 0);
                    edge(&mut out, sel0, 1, nz, 1);
                }
                Meth::Loadbang => {
                    if init_flag(g) {
                        edge(&mut out, route, j, b, 0);
                    }
                }
                Meth::Send | Meth::Receive => {
                    let send = *meth == Meth::Send;
                    let first = if send { s0.clone() } else { r0.clone() };
                    let msg_names: Vec<String> = plan
                        .iter()
                        .filter(|p| p.sel == *sel)
                        .map(|p| p.args[0].clone())
                        .fold(Vec::new(), |mut v, n| {
                            if !v.contains(&n) {
                                v.push(n);
                            }
                            v
                        });
                    let mut names: Vec<String> = first.iter().cloned().collect();
                    for n in &msg_names {
                        if n != "empty" && !names.contains(n) {
                            names.push(n.clone());
                        }
                    }
                    let tag = vec![GUI_GEN_TAG.to_string(), g.name.clone(), g.index.to_string()];
                    let generated = |out: &Patch, class: &str| {
                        out.nodes
                            .iter()
                            .find(|n| n.name == class && n.body == tag)
                            .map(|n| n.index)
                    };
                    let mut gates: Vec<(String, usize)> = Vec::new();
                    for n in &names {
                        let open = Some(n) == first.as_ref();
                        let gate = bld.obj(
                            &mut out,
                            "spigot",
                            vec![Arg::Num(if open { 1.0 } else { 0.0 })],
                            Vec::new(),
                        );
                        let class = if send { "send" } else { "receive" };
                        let old = if open { generated(&out, class) } else { None };
                        let end = match old {
                            Some(o) => o,
                            None => {
                                bld.obj(&mut out, class, vec![Arg::Sym(n.clone())], tag.clone())
                            }
                        };
                        if send {
                            match out
                                .edges
                                .iter_mut()
                                .find(|e| e.src_node == src && e.dst_node == end)
                            {
                                Some(e) => e.dst_node = gate,
                                None => edge(&mut out, src, 0, gate, 0),
                            }
                            edge(&mut out, gate, 0, end, 0);
                        } else {
                            match out
                                .edges
                                .iter_mut()
                                .find(|e| e.src_node == end && e.dst_node == b)
                            {
                                Some(e) => e.dst_node = gate,
                                None => edge(&mut out, end, 0, gate, 0),
                            }
                            edge(&mut out, gate, 0, route, 0);
                        }
                        gates.push((n.clone(), gate));
                    }
                    let names_route = bld.obj(
                        &mut out,
                        "route",
                        msg_names.iter().map(|n| Arg::Sym(n.clone())).collect(),
                        Vec::new(),
                    );
                    edge(&mut out, route, j, names_route, 0);
                    for (k, n) in msg_names.iter().enumerate() {
                        for (gn, gate) in &gates {
                            let v = if gn == n { "1" } else { "0" };
                            let m = bld.node(
                                &mut out,
                                NodeKind::Placeholder,
                                "msg",
                                Vec::new(),
                                vec![v.to_string()],
                            );
                            edge(&mut out, names_route, k, m, 0);
                            edge(&mut out, m, 0, *gate, 1);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Replace the `tgl` body `b` by Pd's toggle (`toggle_bang` / `toggle_float`, as `expand::pd_tgl_tmpl` builds it) with
/// its cells reachable: `[route bang]` at `b` (a bang toggles, anything else is a float into the `[t f f]`), x_on
/// `[f 0]` -> `[abs]` -> `[> 0]` -> `[sel 1 0]`: on -> `[f 0]`, off -> x_nonzero `[f nz]`, both -> `[t f f]`: x_on is
/// set first, then the value leaves by every edge the body had. Returns (x_on, x_nonzero, the `[t f f]`).
fn tgl_graph(out: &mut Patch, b: usize, bld: &mut Builder) -> (usize, usize, usize) {
    let nz = out
        .node(b)
        .map(super::super::expand::pd_tgl_nonzero)
        .unwrap_or(1.0);
    let t = bld.obj(
        out,
        "t",
        vec![Arg::Sym("f".into()), Arg::Sym("f".into())],
        Vec::new(),
    );
    for e in out.edges.iter_mut() {
        if e.src_node == b {
            e.src_node = t;
        }
    }
    let at = out
        .nodes
        .iter()
        .position(|n| n.index == b)
        .expect("tgl body");
    out.nodes[at] = Node {
        index: b,
        kind: NodeKind::Object,
        name: "route".to_string(),
        args: vec![Arg::Sym("bang".into())],
        body: Vec::new(),
    };
    let x = bld.obj(out, "f", vec![Arg::Num(0.0)], Vec::new());
    let abs = bld.obj(out, "abs", Vec::new(), Vec::new());
    let gt = bld.obj(out, ">", vec![Arg::Num(0.0)], Vec::new());
    let sel = bld.obj(out, "sel", vec![Arg::Num(1.0), Arg::Num(0.0)], Vec::new());
    let off = bld.obj(out, "f", vec![Arg::Num(0.0)], Vec::new());
    let on = bld.obj(out, "f", vec![Arg::Num(nz as f64)], Vec::new());
    let mut e = |s: usize, so: usize, d: usize, di: usize| {
        out.edges.push(Edge {
            src_node: s,
            src_outlet: so,
            dst_node: d,
            dst_inlet: di,
        })
    };
    e(b, 0, x, 0);
    e(b, 1, t, 0);
    e(x, 0, abs, 0);
    e(abs, 0, gt, 0);
    e(gt, 0, sel, 0);
    e(sel, 0, off, 0);
    e(sel, 1, on, 0);
    e(off, 0, t, 0);
    e(on, 0, t, 0);
    // `[t f f]`'s right outlet stores x_on before its left one sends the value.
    e(t, 1, x, 1);
    (x, on, t)
}

/// Allocates the new nodes' indices, each in the GUI's nesting.
struct Builder {
    next: usize,
    nesting: Option<(u32, usize)>,
}

impl Builder {
    fn node(
        &mut self,
        out: &mut Patch,
        kind: NodeKind,
        name: &str,
        args: Vec<Arg>,
        body: Vec<String>,
    ) -> usize {
        let i = self.next;
        self.next += 1;
        out.nodes.push(Node {
            index: i,
            kind,
            name: name.to_string(),
            args,
            body,
        });
        if let Some(m) = self.nesting {
            out.nesting.insert(i, m);
        }
        i
    }

    fn obj(&mut self, out: &mut Patch, name: &str, args: Vec<Arg>, body: Vec<String>) -> usize {
        self.node(out, NodeKind::Object, name, args, body)
    }
}

#[cfg(test)]
#[path = "iemmeth_tests.rs"]
mod iemmeth_tests;
