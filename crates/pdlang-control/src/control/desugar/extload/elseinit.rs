//! libpd / pdlang mode: ELSE's load-time `initmess`, `sr~` and `nyquist~`, and its `message` and `click`, lowered to
//! vanilla boxes (the parent module's doc; docs/DESIGN-externals.md, "`loadbang`").
//!
//! * `initmess` (`Source/Control/initmess.c`, pd-else ea4610c) outputs on `LB_LOAD` the messages of its creation
//!   arguments ([`super::super::super::ext_q::initmess_msgs`]), and again on each bang. The box becomes a
//!   `[loadbang]` at its index, which Pd's load-time walk fires where it sends the box its `loadbang`, into a message
//!   box of those messages (each `,` part out of its outlet, each `;` part to its receiver), which takes the box's
//!   connections. Without arguments it never outputs: the box and its connections go.
//! * `sr~` / `nyquist~` (`Source/Audio/sr~.c`, `nyquist~.c`) output on `LB_INIT` and on each bang `sys_getsr()`
//!   (`nyquist~` times 0.5), times 0.001 for `-khz` / `-ms` and its reciprocal for `-ms` / `-sec`. The box becomes
//!   `[samplerate~]` and vanilla arithmetic, the bang coming from the box itself lowered as an `lb -init` of one
//!   outlet ([`super::lower_else_lb`]), so its init numbering and its escape rule hold. Pd's `[samplerate~]` gives
//!   `sys_getsr()` in a canvas that is not resampled (a resampled one is refused). `sr *= 0.001` is a float times a
//!   double rounded to float, which is the float quotient `sr / 1000` for every float `sr`: the two differ only where
//!   a float rounding midpoint lies between `sr / 1000` and the double product, and `sr / 1000` (a multiple of 1/1000)
//!   is at least 2^-34 of its size from any such midpoint, far beyond the product's 2^-52 error. `1. / sr` in double
//!   rounded to float is the float `1 / sr` (a double holds more than twice a float's bits), `[swap 1]` into `[/]`;
//!   `sr * 0.5` is exact in both.
//! * `message` (`Source/Control/message.c`) sends on each bang (and `click`) the messages of its creation arguments
//!   through `message_send`, which is `initmess_send`; with no arguments a bang. A box whose every input is a bang
//!   and whose right inlet is unconnected ([`super::super::super::ext_q::else_message_plan`]) becomes, at its
//!   index, a message box of those messages, as `initmess`'s; a vanilla message box sent a bang sends its `,` parts
//!   out of its outlet and its `;` parts to their receivers, as `message_send` does.
//! * `click` (`Source/Control/click.c`) has no inlet and bangs only from `click_click`, the method it adds to Pd's
//!   canvas class, which Pd's editor calls on a mouse click on the canvas's box. It is dropped with its connections
//!   and a `never-fires` warning, unless the patch sends to a canvas name (`pd-...`), where a `click` message
//!   reaches that method ([`super::super::super::ext_q::else_click_refusal`]).
use super::super::super::ext_q::{
    else_click_refusal, else_message_plan, is_else_click, is_else_message,
};
use super::super::super::ext_q::{
    else_initmess_plan, else_sr_class, else_sr_form, else_sr_refusal,
};
use super::super::super::ext_q::{is_else_initmess, InitAtom, InitMsg};
use super::super::super::warn::NEVER_FIRES;
use super::{cerr, Arg, Diag, Edge, Node, NodeKind, Patch, Warning};
use crate::pdparse::SUB_BASE;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The next free node index in the canvas of node `g` of `p` (one past the canvas's highest). A node's index names
/// its canvas (`SUB_BASE` per canvas), which later passes read (`[samplerate~]`'s resampling factor, an abstraction's
/// boxes for the `lb -init` escape rule), so a box replacing `g` is numbered in `g`'s canvas.
fn next_in_canvas_of(p: &Patch, g: usize) -> usize {
    let c = g / SUB_BASE;
    p.nodes
        .iter()
        .filter(|n| n.index.untyped() / SUB_BASE == c)
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(c * SUB_BASE)
}

/// A new object box.
fn obj(index: usize, name: &str, args: Vec<Arg>) -> Node {
    Node {
        index: NodeId::from_untyped(index),
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    }
}

/// The edge from outlet `so` of `s` into inlet `di` of `d`.
fn edge(s: usize, so: OutletIdx, d: usize, di: usize) -> Edge {
    Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: so,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(di),
    }
}

/// The text of an atom in a message box: a float as Pd stored it (a 32-bit float), a symbol as it is.
fn atom_text(a: &InitAtom) -> String {
    match a {
        InitAtom::F(f) => format!("{}", *f as f32),
        InitAtom::S(s) => s.clone(),
    }
}

/// The tokens of a message box that sends `msgs` in order: the outlet's messages split by `\,`, then each receiver's
/// as a `\;` part (`initmess` sends every outlet message before its first `;` part).
pub(crate) fn msg_body(msgs: &[InitMsg]) -> Vec<String> {
    let mut body = Vec::new();
    for (k, m) in msgs.iter().filter(|m| m.to.is_none()).enumerate() {
        if k > 0 {
            body.push("\\,".to_string());
        }
        body.push(m.sel.clone());
        body.extend(m.atoms.iter().map(atom_text));
    }
    for m in msgs.iter() {
        if let Some(to) = &m.to {
            body.push("\\;".to_string());
            body.push(to.clone());
            body.push(m.sel.clone());
            body.extend(m.atoms.iter().map(atom_text));
        }
    }
    body
}

/// Each `initmess` box that `else_initmess_plan` lets through, lowered (module doc); a refused one stays, refused by
/// `ext_q::ext_boxes` with its reason.
pub(super) fn lower_else_initmess(p: &Patch) -> Patch {
    let mut out = p.clone();
    let mut sends = false;
    for n in p.nodes.iter().filter(|n| is_else_initmess(n)) {
        let Ok(msgs) = else_initmess_plan(p, n) else {
            continue;
        };
        let g = n.index;
        let at = out
            .nodes
            .iter()
            .position(|m| m.index == g)
            .expect("initmess node");
        if msgs.is_empty() {
            out.nodes.remove(at);
            out.edges.retain(|e| e.src_node != g && e.dst_node != g);
            continue;
        }
        let msg = next_in_canvas_of(&out, g.untyped());
        sends |= msgs.iter().any(|m| m.to.is_some());
        out.nodes[at] = obj(g.untyped(), "loadbang", Vec::new());
        for e in out.edges.iter_mut() {
            if e.src_node == g {
                e.src_node = NodeId::from_untyped(msg);
            }
            if e.dst_node == g {
                e.dst_node = NodeId::from_untyped(msg);
            }
        }
        out.nodes.push(Node {
            index: NodeId::from_untyped(msg),
            kind: NodeKind::Placeholder,
            name: "msg".to_string(),
            args: Vec::new(),
            body: msg_body(&msgs),
        });
        out.edges.push(edge(g.untyped(), OutletIdx::new(0), msg, 0));
        if let Some(m) = out.nesting.get(&g).cloned() {
            out.nesting.insert(NodeId::from_untyped(msg), m);
        }
    }
    // the `;` parts as the desugaring's earlier pass gives every other message box's: `[msg( -> [s NAME]`
    if sends {
        super::super::lower_pd_sends(&out)
    } else {
        out
    }
}

/// Each `message` box that `else_message_plan` lets through, lowered (module doc); a refused one stays, refused by
/// `ext_q::ext_boxes` with its reason.
pub(super) fn lower_else_message(p: &Patch) -> Patch {
    let mut out = p.clone();
    let mut sends = false;
    for n in p.nodes.iter().filter(|n| is_else_message(n)) {
        let Ok(msgs) = else_message_plan(p, n) else {
            continue;
        };
        sends |= msgs.iter().any(|m| m.to.is_some());
        let at = out
            .nodes
            .iter()
            .position(|m| m.index == n.index)
            .expect("message node");
        out.nodes[at] = Node {
            index: n.index,
            kind: NodeKind::Placeholder,
            name: "msg".to_string(),
            args: Vec::new(),
            body: msg_body(&msgs),
        };
    }
    if sends {
        super::super::lower_pd_sends(&out)
    } else {
        out
    }
}

/// Each `click` box, when `else_click_refusal` lets them through, dropped with its connections and a `never-fires`
/// warning (module doc): it becomes a comment (a `#X text` placeholder), so every node keeps its index. A refused
/// one stays, refused by `ext_q::ext_boxes` with its reason.
pub(super) fn lower_else_click(p: &Patch) -> Patch {
    if else_click_refusal(p).is_some() {
        return p.clone();
    }
    let mut out = p.clone();
    for n in p.nodes.iter().filter(|n| is_else_click(n)) {
        let g = n.index;
        let wires = out
            .edges
            .iter()
            .filter(|e| e.src_node == g || e.dst_node == g)
            .count();
        out.edges.retain(|e| e.src_node != g && e.dst_node != g);
        if let Some(m) = out.nodes.iter_mut().find(|m| m.index == g) {
            m.kind = NodeKind::Placeholder;
            m.name = "text".to_string();
            m.args.clear();
            m.body.clear();
        }
        super::super::super::warn::emit(Warning::of(NEVER_FIRES, cerr::<Diag>(n,
                &format!(
                    "ELSE's `click` sends only when Pd's editor clicks the box of its canvas, which never happens \
                     on a headless device: the box and its {} connection{} dropped",
                    wires,
                    if wires == 1 { "" } else { "s" }
                ),
            ),
        ));
    }
    out
}

/// Each `sr~` / `nyquist~` box that `else_sr_refusal` lets through gets its value boxes: its outlet's connections
/// leave the last of `[samplerate~]` and the arithmetic, which the box's own outlet feeds. Returns the patch and the
/// boxes, which [`super::lower_else_lb`] then lowers as `lb -init` boxes of one outlet (their bang into
/// `[samplerate~]`). A refused one stays, refused by `ext_q::ext_boxes` with its reason.
pub(super) fn lower_else_sr(p: &Patch) -> (Patch, Vec<usize>) {
    let mut out = p.clone();
    let mut boxes: Vec<usize> = Vec::new();
    for n in p.nodes.iter().filter(|n| else_sr_class(n).is_some()) {
        if else_sr_refusal(p, n).is_some() {
            continue;
        }
        let Ok(f) = else_sr_form(n) else { continue };
        let g = n.index;
        let mut next = next_in_canvas_of(&out, g.untyped());
        let mut take = || {
            next += 1;
            next - 1
        };
        let sr = take();
        let mut news = vec![obj(sr, "samplerate~", Vec::new())];
        let mut wires = vec![edge(g.untyped(), OutletIdx::new(0), sr, 0)];
        let mut last = sr;
        let mut then = |news: &mut Vec<Node>, name: &str, arg: f64, at: usize| {
            news.push(obj(at, name, vec![Arg::Num(arg)]));
            wires.push(edge(last, OutletIdx::new(0), at, 0));
            last = at;
        };
        if f.nyquist {
            then(&mut news, "*", 0.5, take());
        }
        if f.khz {
            then(&mut news, "/", 1000.0, take());
        }
        if f.period {
            let (swap, div) = (take(), take());
            then(&mut news, "swap", 1.0, swap);
            news.push(obj(div, "/", Vec::new()));
            wires.push(edge(swap, OutletIdx::new(1), div, 1));
            wires.push(edge(swap, OutletIdx::new(0), div, 0));
            last = div;
        }
        for e in out.edges.iter_mut() {
            if e.src_node == g {
                e.src_node = NodeId::from_untyped(last);
            }
        }
        if let Some(m) = out.nesting.get(&g).cloned() {
            for b in &news {
                out.nesting.insert(b.index, m);
            }
        }
        out.nodes.extend(news);
        out.edges.extend(wires);
        boxes.push(g.untyped());
    }
    // the new `[samplerate~]` boxes as the desugaring's first pass gives every other one
    (
        super::super::super::samplerate::lower_pd_samplerate(&out),
        boxes,
    )
}
