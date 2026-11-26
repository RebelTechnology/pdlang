//! libpd / pdlang mode: the chains of boxes that never send on a headless device, and the display chains, taken out of
//! the patch where a refusal would otherwise stop the compile (Pd's headless behaviour is the reference).
//!
//! A compiled patch has no GUI, no keyboard and no file dialog. So these boxes never send:
//!
//! - an IEM GUI (`bng` `tgl` `hsl` `vsl` `nbx` `hradio` `vradio`) with no receive name, nothing wired into it and its
//!   init flag clear (`iem_inttosymargs`, src/g_all_guis.c: with it set the GUI sends at load, `bng_loadbang` and the
//!   others);
//! - an atom box (`floatatom` / `symbolatom` / `listbox`) with no receive name and nothing wired into it (a gatom has
//!   no init);
//! - a message box nothing is wired into;
//! - `openpanel` (it waits for the GUI's file dialog, src/x_misc.c `openpanel_bang`), `key` / `keyup` / `keyname` (the
//!   GUI's key events, src/x_gui.c), whatever reaches them.
//!
//! A box of a class that sends only when a message reaches it ([`REACTIVE`]), every one of whose connections in comes
//! from such a box, never sends either (the fixpoint). `pdcontrol` is one: fed by a live box it sends (`[loadbang] ->
//! [dir( -> [pdcontrol] -> [print]` prints the patch's directory in libpd), so only a dead input makes it dead;
//! `samplerate~` (a bang makes it send) is another.
//!
//! A `tabwrite~` at least one message reaches, every message into which comes from a dead box, never writes: Pd's
//! `tabwrite~` starts idle and writes only after a `bang` or `start` (`src/d_array.c`), whatever its signal input. It
//! is dead with the fixpoint, and so is each signal box every one of whose outputs reaches a dead box (the `adc~` that
//! feeds only that writer), except `noise~` (Pd seeds each `noise~` by its creation order).
//!
//! A display chain: the boxes whose output reaches nothing audible or observable — every connection out of each goes to
//! another such box — of the classes [`PURE`] lists (atom boxes without a send name, message boxes without a `;` part,
//! control arithmetic and routing, `env~` and the other signal analysers whose only effect is their output).
//!
//! A chain (the boxes of one set joined by their connections) is dropped only when it holds a box the class check
//! refuses ([`super::super::classes::check_node_class`]) or, for a dead chain no message box starts (a GUI or
//! `openpanel` does), a table writer the table model refuses (a `tabwrite~`, or a send to a table's name: a run-time
//! write or resize): every other chain compiles as it did, with no new warning. A dropped box becomes a comment (a `#X text` placeholder: every node keeps its index), every
//! connection in or out of it is dropped (Pd sends nothing on them, so a box with a live input as well keeps that one
//! only), and its chain gets one warning: [`super::super::warn::NEVER_FIRES`] at its first source, naming the chain's
//! box count and each `tabwrite~` it holds, or [`super::super::warn::DISPLAY_CHAIN`] at its first refused box, naming
//! the chain's box count. A chain with no
//! connection at all (one lone box) is left to [`super::drop_inert_boxes`]. A display chain needs a refused box that
//! is not an atom box (a live-fed atom box keeps its refusal), and one refused only for an `env~` is dropped only when
//! the patch without it builds on the static schedule (the run-time queue lowers `env~`). hvcc mode never comes here.

use super::{cerr, Arg, HashMap, HashSet, Node, NodeKind, Patch, Warning};
use crate::control::samplerate::PD_SAMPLERATE;
use crate::control::warn;

/// The classes that never send on a headless device, whatever reaches them.
pub(crate) const HEADLESS_SILENT: &[&str] = &["openpanel", "key", "keyup", "keyname"];

/// (class, init flag arg, receive name arg) of the IEM GUIs whose record [`never_fire_sources`] reads: the atoms
/// after the class name (`bng_new` src/g_bang.c, `toggle_new` g_toggle.c, `slider_new` g_slider.c, `my_numbox_new`
/// g_numbox.c, `radio_donew` g_radio.c). The init flag is bit 0 of the arg's integer part.
const IEM_INIT_RECEIVE: &[(&str, usize, usize)] = &[
    ("bng", 3, 5),
    ("tgl", 1, 3),
    ("hsl", 5, 7),
    ("vsl", 5, 7),
    ("nbx", 5, 7),
    ("hradio", 2, 5),
    ("vradio", 2, 5),
];

/// The classes with no effect but their outlets that send only when a message reaches them: a chain of them is a
/// display chain when its output reaches nothing else, and dead when all it gets comes from dead boxes.
pub(crate) const PURE: &[&str] = &[
    "f",
    "float",
    "i",
    "int",
    "t",
    "trigger",
    "b",
    "bang",
    "symbol",
    "list",
    "sel",
    "select",
    "route",
    "spigot",
    "moses",
    "change",
    "swap",
    "pack",
    "unpack",
    "makefilename",
    "+",
    "-",
    "*",
    "/",
    "pow",
    "max",
    "min",
    "==",
    "!=",
    ">",
    "<",
    ">=",
    "<=",
    "&&",
    "||",
    "&",
    "|",
    "<<",
    ">>",
    "%",
    "mod",
    "div",
    "abs",
    "sqrt",
    "exp",
    "log",
    "wrap",
    "clip",
    "mtof",
    "ftom",
    "dbtorms",
    "rmstodb",
    "powtodb",
    "dbtopow",
    "tabread",
    "tabread4",
    "delay",
    "del",
    "metro",
    "pipe",
    "line",
    "timer",
    "until",
];

/// The signal classes whose only effect is their control output (`env~`, src/d_ctl.c; `sigmund~` / `bonk~`, extra/):
/// a member of a display chain.
const PURE_ANALYSERS: &[&str] = &["env~", "sigmund~", "bonk~"];

/// The classes that act only when a message reaches them beyond [`PURE`]: dead when every input is dead, never part
/// of a display chain (they print, send, set a value or query Pd). `samplerate~` outputs only on a bang
/// (`src/d_ugen.c` `samplerate_tilde_bang`); the desugared patch spells it [`PD_SAMPLERATE`]. The file and table
/// writers (`soundfiler`, `tabwrite`, ...) are not listed: they stay live and keep their own refusals; `tabwrite~` has
/// its own rule ([`dead_tabwrite`]).
const REACTIVE: &[&str] = &[
    "print",
    "s",
    "send",
    "v",
    "value",
    "pdcontrol",
    "inlet",
    "outlet",
    "samplerate~",
    PD_SAMPLERATE,
];

/// Why a source never sends, for its warning.
fn source_reason(n: &Node) -> Option<String> {
    match n.kind {
        NodeKind::Object => {
            if HEADLESS_SILENT.contains(&n.name.as_str()) {
                return Some(format!(
                    "`{}` never sends on a headless device (it waits for the GUI)",
                    n.name
                ));
            }
            let (_, init, rcv) = IEM_INIT_RECEIVE.iter().find(|(c, _, _)| *c == n.name)?;
            let init_clear = matches!(n.args.get(*init), Some(Arg::Num(v)) if (*v as i64) & 1 == 0);
            let unnamed = matches!(n.args.get(*rcv), Some(Arg::Sym(s)) if s == "empty");
            (init_clear && unnamed).then(|| {
                format!(
                    "a `{}` with no receive name, no init value and nothing wired into it never sends",
                    n.name
                )
            })
        }
        NodeKind::Placeholder => match n.name.as_str() {
            "msg" => Some("a message box nothing is wired into never sends".to_string()),
            "floatatom" | "symbolatom" | "listbox" if n.body.get(5).is_some_and(|s| s == "-") => {
                Some(format!(
                    "a `#X {}` with no receive name and nothing wired into it never sends",
                    n.name
                ))
            }
            _ => None,
        },
    }
}

/// The boxes of the parsed `patch` that never send whatever the patch does, with why (before the GUI rewrites, which
/// keep every node's index).
pub(crate) fn never_fire_sources(patch: &Patch) -> Vec<(usize, String)> {
    let fed: HashSet<usize> = patch.edges.iter().map(|e| e.dst_node).collect();
    patch
        .nodes
        .iter()
        .filter(|n| {
            !fed.contains(&n.index)
                || (n.kind == NodeKind::Object && HEADLESS_SILENT.contains(&n.name.as_str()))
        })
        .filter_map(|n| source_reason(n).map(|why| (n.index, why)))
        .collect()
}

/// Is `n` an atom box (`#X floatatom` / `symbolatom` / `listbox`)?
fn is_atom_box(n: &Node) -> bool {
    n.kind == NodeKind::Placeholder
        && matches!(n.name.as_str(), "floatatom" | "symbolatom" | "listbox")
}

/// Is `n` a comment (a `#X text` placeholder: what a dropped box becomes)?
fn is_comment(n: &Node) -> bool {
    n.kind == NodeKind::Placeholder && n.name == "text"
}

/// Does `n` send only when a message reaches it?
fn reactive(n: &Node) -> bool {
    match n.kind {
        NodeKind::Object => PURE.contains(&n.name.as_str()) || REACTIVE.contains(&n.name.as_str()),
        NodeKind::Placeholder => {
            matches!(
                n.name.as_str(),
                "msg" | "floatatom" | "symbolatom" | "listbox"
            )
        }
    }
}

/// Is `n` a box whose only effect is its output: a display chain's member?
fn pure(n: &Node) -> bool {
    match n.kind {
        NodeKind::Object => {
            PURE.contains(&n.name.as_str()) || PURE_ANALYSERS.contains(&n.name.as_str())
        }
        NodeKind::Placeholder => match n.name.as_str() {
            "msg" => !n.body.iter().any(|t| t.contains(';')),
            "floatatom" | "symbolatom" | "listbox" => n.body.get(6).is_some_and(|s| s == "-"),
            _ => false,
        },
    }
}

/// The sets of `members` joined by the connections of `p` between two members, each in node order.
fn chains(p: &Patch, members: &HashSet<usize>) -> Vec<Vec<usize>> {
    let mut parent: HashMap<usize, usize> = members.iter().map(|&i| (i, i)).collect();
    fn root(parent: &mut HashMap<usize, usize>, mut i: usize) -> usize {
        while parent[&i] != i {
            let up = parent[&parent[&i]];
            parent.insert(i, up);
            i = up;
        }
        i
    }
    for e in &p.edges {
        if members.contains(&e.src_node) && members.contains(&e.dst_node) {
            let (a, b) = (root(&mut parent, e.src_node), root(&mut parent, e.dst_node));
            if a != b {
                parent.insert(a.max(b), a.min(b));
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut sorted: Vec<usize> = members.iter().copied().collect();
    sorted.sort_unstable();
    for i in sorted {
        let r = root(&mut parent, i);
        by_root.entry(r).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = by_root.into_values().collect();
    out.sort();
    out
}

/// Does the class check refuse `n` in `p`?
fn refused(p: &Patch, n: &Node) -> bool {
    super::super::classes::check_node_class(p, n, true, false).is_err()
}

/// The chains of `members` worth dropping: some connection touches the chain and some member is refused, or, with
/// `msg_sources` (the dead chains: their message-box sources), a member is a table writer the table model refuses
/// ([`table_writer`]) and no message box starts the chain (a chain a message box starts keeps the table model's
/// refusal: such a box stands for a click the patch's author makes).
fn droppable(
    p: &Patch,
    members: &HashSet<usize>,
    msg_sources: Option<&HashSet<usize>>,
) -> Vec<Vec<usize>> {
    let names = match msg_sources {
        Some(_) => table_names(p),
        None => HashSet::new(),
    };
    chains(p, members)
        .into_iter()
        .filter(|c| {
            p.edges
                .iter()
                .any(|e| c.contains(&e.src_node) || c.contains(&e.dst_node))
        })
        .filter(|c| {
            let tables = msg_sources.is_some_and(|m| !c.iter().any(|i| m.contains(i)));
            c.iter().any(|&i| {
                p.node(i)
                    .is_some_and(|n| refused(p, n) || (tables && table_writer(n, &names)))
            })
        })
        .collect()
}

/// Turn every box of `drop` into a comment and drop every connection in or out of one.
fn comment_out(p: &mut Patch, drop: &HashSet<usize>) {
    for n in p.nodes.iter_mut().filter(|n| drop.contains(&n.index)) {
        n.kind = NodeKind::Placeholder;
        n.name = "text".to_string();
        n.args.clear();
        n.body.clear();
    }
    p.edges
        .retain(|e| !drop.contains(&e.src_node) && !drop.contains(&e.dst_node));
}

/// "the box is" / "the chain of N boxes is".
fn chain_words(len: usize) -> String {
    if len == 1 {
        "the box is".to_string()
    } else {
        format!("the chain of {} boxes is", len)
    }
}

/// The dead boxes of `p` (the desugared patch): `sources` (by index, from [`never_fire_sources`] on the parsed patch)
/// and the fixpoint of the reactive boxes all of whose inputs are dead.
fn dead_boxes(p: &Patch, sources: &[(usize, String)]) -> HashSet<usize> {
    let mut dead: HashSet<usize> = sources
        .iter()
        .map(|(i, _)| *i)
        .filter(|&i| p.node(i).is_some_and(|n| !is_comment(n)))
        .collect();
    let mut incoming: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in &p.edges {
        incoming.entry(e.dst_node).or_default().push(e.src_node);
    }
    loop {
        let grown: Vec<usize> = p
            .nodes
            .iter()
            .filter(|n| !dead.contains(&n.index))
            .filter(|n| {
                (reactive(n)
                    && incoming
                        .get(&n.index)
                        .is_some_and(|srcs| srcs.iter().all(|s| dead.contains(s))))
                    || dead_tabwrite(p, n, &dead)
            })
            .map(|n| n.index)
            .collect();
        if grown.is_empty() {
            break;
        }
        dead.extend(grown);
    }
    // The signal boxes whose every output reaches a dead box (a dead `tabwrite~`'s signal inlet, or a signal box taken
    // already): nothing they compute is heard or written. `noise~` stays: Pd seeds each one by its creation order.
    loop {
        let grown: Vec<usize> = p
            .nodes
            .iter()
            .filter(|n| {
                !dead.contains(&n.index)
                    && n.kind == NodeKind::Object
                    && n.name.ends_with('~')
                    && n.name != "noise~"
            })
            .filter(|n| {
                let mut outs = p.edges.iter().filter(|e| e.src_node == n.index).peekable();
                outs.peek().is_some() && outs.all(|e| dead.contains(&e.dst_node))
            })
            .map(|n| n.index)
            .collect();
        if grown.is_empty() {
            return dead;
        }
        dead.extend(grown);
    }
}

/// Is `n` a `tabwrite~` none of whose messages can fire: at least one message reaches it and every one comes from a
/// box of `dead`? Its signal input does not count: Pd's `tabwrite~` starts idle and writes only after a `bang` or
/// `start` (`src/d_array.c` `tabwrite_tilde_new`, `tabwrite_tilde_perform`), so it never writes.
fn dead_tabwrite(p: &Patch, n: &Node, dead: &HashSet<usize>) -> bool {
    if n.kind != NodeKind::Object || n.name != "tabwrite~" {
        return false;
    }
    let mut msgs = p
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index)
        .filter(|e| p.node(e.src_node).is_none_or(crate::control::tabw_ctl_src))
        .peekable();
    msgs.peek().is_some() && msgs.all(|e| dead.contains(&e.src_node))
}

/// The table names of `p`: its `#X array` declarations and `table` boxes.
fn table_names(p: &Patch) -> HashSet<&str> {
    let mut out: HashSet<&str> = p
        .arrays
        .iter()
        .filter_map(|a| a.name.split(' ').next())
        .collect();
    for n in p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "table")
    {
        if let Some(Arg::Sym(s)) = n.args.first() {
            out.insert(s.as_str());
        }
    }
    out
}

/// Is `n` a box of a dead chain that the table model, not the class check, would refuse: a `tabwrite~` (a writer of
/// its table) or a send to a table name (a message that writes or resizes the table at run time)?
fn table_writer(n: &Node, tables: &HashSet<&str>) -> bool {
    n.kind == NodeKind::Object
        && (n.name == "tabwrite~"
            || (matches!(n.name.as_str(), "s" | "send")
                && matches!(n.args.first(), Some(Arg::Sym(s)) if tables.contains(s.as_str()))))
}

/// [`never_fires`]'s chains dropped from `p`, each with its warning.
fn drop_dead_chains(parsed: &Patch, mut p: Patch) -> Patch {
    let sources = never_fire_sources(parsed);
    if sources.is_empty() {
        return p;
    }
    let dead = dead_boxes(&p, &sources);
    let why: HashMap<usize, &String> = sources.iter().map(|(i, w)| (*i, w)).collect();
    let msg_sources: HashSet<usize> = sources
        .iter()
        .map(|(i, _)| *i)
        .filter(|&i| {
            parsed
                .node(i)
                .is_some_and(|n| n.kind == NodeKind::Placeholder && n.name == "msg")
        })
        .collect();
    let mut drop: HashSet<usize> = HashSet::new();
    for c in droppable(&p, &dead, Some(&msg_sources)) {
        let Some(&first) = c.iter().find(|i| why.contains_key(i)) else {
            continue;
        };
        let n = parsed
            .node(first)
            .or_else(|| p.node(first))
            .expect("a node");
        // A `tabwrite~` the chain holds is named: it is dropped although its signal input is live.
        let writers: Vec<String> = c
            .iter()
            .filter(|&&i| {
                p.node(i)
                    .is_some_and(|w| w.kind == NodeKind::Object && w.name == "tabwrite~")
            })
            .map(|i| format!("`tabwrite~` (node {})", i))
            .collect();
        let words = chain_words(c.len());
        let words = if writers.is_empty() {
            words
        } else {
            format!(
                "{} (with {}, which no message starts: it never writes) is",
                words.trim_end_matches(" is"),
                writers.join(", ")
            )
        };
        warn::emit(Warning::new(
            warn::NEVER_FIRES,
            Some(first),
            cerr(
                n,
                &format!(
                    "{}, nor does a box fed only by boxes that never send: {} dropped",
                    why[&first], words
                ),
            ),
        ));
        drop.extend(c);
    }
    comment_out(&mut p, &drop);
    p
}

/// The display chains of `p` dropped, each with its warning.
fn drop_display_chains(mut p: Patch) -> Patch {
    let mut disp: HashSet<usize> = p
        .nodes
        .iter()
        .filter(|n| pure(n))
        .map(|n| n.index)
        .collect();
    loop {
        let leaks: HashSet<usize> = p
            .edges
            .iter()
            .filter(|e| disp.contains(&e.src_node) && !disp.contains(&e.dst_node))
            .map(|e| e.src_node)
            .collect();
        if leaks.is_empty() {
            break;
        }
        disp.retain(|i| !leaks.contains(i));
    }
    let mut drop: HashSet<usize> = HashSet::new();
    for c in droppable(&p, &disp, None) {
        // An atom box a live box feeds keeps its refusal (its in-patch behaviour is not lowered): the chain needs a
        // refused box of another kind.
        let Some(n) = c
            .iter()
            .filter_map(|&i| p.node(i))
            .find(|n| refused(&p, n) && !is_atom_box(n))
        else {
            continue;
        };
        // An `env~` is refused only on the static schedule: the run-time queue lowers it (`check_lowered_classes_env`'s
        // `env_ok`). A chain no other box of which is refused is dropped only when the patch without it builds on the
        // static schedule; a patch the queue takes keeps it, as it compiles today.
        let hard = c
            .iter()
            .filter_map(|&i| p.node(i))
            .any(|n| super::super::classes::check_node_class(&p, n, true, true).is_err());
        if !hard {
            let mut trial = p.clone();
            comment_out(&mut trial, &c.iter().copied().collect());
            let (built, _) = warn::collect(|| crate::control::ControlPlan::build(&trial));
            let static_schedule = match built {
                Ok(None) => true,
                Ok(Some(plan)) => plan.queue.is_none(),
                Err(_) => false,
            };
            if !static_schedule {
                continue;
            }
        }
        warn::emit(Warning::new(
            warn::DISPLAY_CHAIN,
            Some(n.index),
            cerr(
                n,
                &format!(
                    "pdlang does not lower this box and its output reaches only display boxes (nothing audible, \
                     sent, written or printed): {} dropped",
                    chain_words(c.len())
                ),
            ),
        ));
        drop.extend(c);
    }
    comment_out(&mut p, &drop);
    p
}

/// libpd / pdlang mode: the never-firing chains of `p` (the desugared `parsed`), then its display chains, dropped
/// where they hold a refused box; any other patch is returned as it is.
pub(crate) fn never_fires(parsed: &Patch, p: Patch) -> Patch {
    if !p.compat.follows_pd() {
        return p;
    }
    drop_display_chains(drop_dead_chains(parsed, p))
}
