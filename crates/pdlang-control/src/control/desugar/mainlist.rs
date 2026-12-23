//! libpd / pdlang mode: a list into the main inlet of a signal object, or of `swap`, `int`, `moses` or `metro`
//! ([`spread_main_lists`]), whatever box sends it.
//!
//! No class of [`main_list_inlets`] has a list method, so Pd's `pd_defaultlist` hands a list to
//! `obj_list` (src/m_obj.c:296-315), which sends atoms 2.. to the inlets 1.. in order and then atom 1 to the main inlet,
//! the atoms past the last inlet dropped. A hidden `unpack` does the same (right to left, the left outlet last).
//!
//! Which edges carry a list is read from the patch: [`Walk`] follows a source back through the boxes that pass a message
//! on (`s` / `r`, a `;` part, `t l` / `t a`, `list ...`, `spigot`, `route`, ...) to the boxes that make one, and gives
//! the shapes of the messages each outlet may send.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::super::ext::{ExtClass, Let, OutAtom, OutSel};
use super::*;

/// The atoms of a [`Shape`] kept: more than the inlets of any class of [`main_list_inlets`] but a wide `dac~`, whose
/// inlets past it take the atoms of a longer list as numbers.
const MAX_ATOMS: usize = 32;

/// One message a box may send: its selector and its atoms. A float is a list of one atom and a bang one of none, as
/// `obj_list` takes them; `word` is any other selector (`clear`, `set`, `symbol`, ...).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    word: Option<String>,
    /// Per atom, whether it is a symbol. A `$k` argument counts as a number.
    syms: Vec<bool>,
}

impl Shape {
    fn list(mut syms: Vec<bool>) -> Shape {
        syms.truncate(MAX_ATOMS);
        Shape { word: None, syms }
    }

    fn numbers(n: usize) -> Shape {
        Shape::list(vec![false; n])
    }

    fn word(w: &str) -> Shape {
        Shape {
            word: Some(w.to_string()),
            syms: Vec::new(),
        }
    }

    /// The message as a list object stores it: a selector is its first atom, but `symbol x` is the one atom `x`.
    fn as_list(&self) -> Vec<bool> {
        match self.word.as_deref() {
            None => self.syms.clone(),
            Some("symbol") => vec![true],
            Some(_) => std::iter::once(true)
                .chain(self.syms.iter().copied())
                .collect(),
        }
    }
}

/// What an outlet may send.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Sent {
    shapes: BTreeSet<Shape>,
    /// It may also send messages the walk does not know (a class it does not follow).
    unknown: bool,
}

impl Sent {
    fn of(shapes: impl IntoIterator<Item = Shape>) -> Sent {
        Sent {
            shapes: shapes.into_iter().collect(),
            unknown: false,
        }
    }

    fn unknown() -> Sent {
        Sent {
            shapes: BTreeSet::new(),
            unknown: true,
        }
    }

    fn join(&mut self, o: &Sent) {
        self.shapes.extend(o.shapes.iter().cloned());
        self.unknown |= o.unknown;
    }

    fn map(&self, f: impl Fn(&Shape) -> Option<Shape>) -> Sent {
        Sent {
            shapes: self.shapes.iter().filter_map(f).collect(),
            unknown: self.unknown,
        }
    }

    /// Whether a list of two or more atoms is among the messages.
    fn has_list(&self) -> bool {
        self.shapes
            .iter()
            .any(|s| s.word.is_none() && s.syms.len() >= 2)
    }

    /// Whether a bang (a list of no atoms) is among the messages.
    fn has_bang(&self) -> bool {
        self.shapes.contains(&Shape::numbers(0))
    }

    fn words(&self) -> BTreeSet<&str> {
        self.shapes
            .iter()
            .filter_map(|s| s.word.as_deref())
            .collect()
    }

    /// Whether every list has a symbol at place `k`, among those that have an atom there (at least one).
    fn symbol_at(&self, k: usize) -> bool {
        let mut at = self
            .shapes
            .iter()
            .filter(|s| s.word.is_none())
            .filter_map(|s| s.syms.get(k))
            .peekable();
        at.peek().is_some() && at.all(|s| *s)
    }
}

/// The messages each outlet asked for may send: the least solution of [`Walk::eval`]'s equations, which a cycle of
/// boxes makes recursive. An outlet no message reaches sends none.
struct Walk<'a> {
    patch: &'a Patch,
    into: HashMap<(NodeId, InletIdx), Vec<(NodeId, OutletIdx)>>,
    /// The outlets that send to each name (a `[s NAME]`'s feeds), the messages the `;` parts send to it, and those of
    /// the senders whose name a message gives, which may be any.
    feeds: HashMap<&'a str, Vec<NodeId>>,
    remote: HashMap<String, Sent>,
    any_feeds: Vec<NodeId>,
    any_remote: Sent,
    /// Each `listbox` with its receive and send name.
    lists: Vec<(NodeId, Option<String>, Option<String>)>,
    sent: BTreeMap<(NodeId, OutletIdx), Sent>,
}

impl<'a> Walk<'a> {
    fn new(patch: &'a Patch) -> Walk<'a> {
        let mut w = Walk {
            patch,
            into: HashMap::new(),
            feeds: HashMap::new(),
            remote: HashMap::new(),
            any_feeds: Vec::new(),
            any_remote: Sent::default(),
            lists: fed_pd_atom_boxes(patch, "listbox"),
            sent: BTreeMap::new(),
        };
        for e in &patch.edges {
            w.into
                .entry((e.dst_node, e.dst_inlet))
                .or_default()
                .push((e.src_node, e.src_outlet));
        }
        for n in &patch.nodes {
            if n.kind == NodeKind::Placeholder && n.name == "msg" {
                for (name, ms) in box_parts(patch, n).map(|b| b.1).unwrap_or_default() {
                    let to = if name.contains('$') {
                        &mut w.any_remote
                    } else {
                        w.remote.entry(name).or_default()
                    };
                    to.shapes.extend(ms.iter().map(|m| msg_shape(patch, m)));
                }
            } else if matches!(n.name.as_str(), "s" | "send") {
                match n.args.first() {
                    Some(Arg::Sym(s)) => w.feeds.entry(s.as_str()).or_default().push(n.index),
                    _ => w.any_feeds.push(n.index),
                }
            }
        }
        w
    }

    /// What outlet `o` of node `src` may send.
    fn sent(&mut self, src: NodeId, o: OutletIdx) -> Sent {
        let key = (src, o);
        self.sent.entry(key).or_default();
        loop {
            let keys: Vec<_> = self.sent.keys().copied().collect();
            let asked = keys.len();
            let mut moved = false;
            for k in keys {
                let s = self.eval(k.0, k.1);
                if self.sent[&k] != s {
                    self.sent.insert(k, s);
                    moved = true;
                }
            }
            if !moved && self.sent.len() == asked {
                return self.sent[&key].clone();
            }
        }
    }

    /// The messages that reach inlet `k` of `n`, as far as they are known; an outlet not asked for yet is noted.
    fn arrive(&mut self, n: NodeId, k: usize) -> Sent {
        let mut all = Sent::default();
        let srcs = self.into.get(&(n, InletIdx::new(k)));
        for s in srcs.cloned().unwrap_or_default() {
            all.join(self.sent.entry(s).or_default());
        }
        all
    }

    /// The messages sent to the receive name `name`: a float or a bang (the host's), and what the patch sends.
    fn named(&mut self, name: &str) -> Sent {
        let mut all = Sent::of([Shape::numbers(0), Shape::numbers(1)]);
        let mut feeds = self.feeds.get(name).cloned().unwrap_or_default();
        feeds.extend(&self.any_feeds);
        for f in feeds {
            let s = self.arrive(f, 0);
            all.join(&s);
        }
        let boxes = self.lists.iter();
        let boxes: Vec<NodeId> = boxes
            .filter(|(_, _, send)| send.as_deref() == Some(name))
            .map(|(i, ..)| *i)
            .collect();
        for b in boxes {
            all.join(self.sent.entry((b, OutletIdx::new(0))).or_default());
        }
        if let Some(s) = self.remote.get(name) {
            all.join(s);
        }
        all.join(&self.any_remote);
        all
    }

    /// A `listbox`: the list it stores, which each message replaces and all but `set` send (src/g_text.c `gatom_list`).
    fn listbox_sends(&mut self, i: NodeId) -> Sent {
        let mut took = self.arrive(i, 0);
        let name = self.lists.iter().find(|(b, ..)| *b == i);
        if let Some(name) = name.and_then(|(_, recv, _)| recv.clone()) {
            took.join(&self.named(&name));
        }
        // The atoms a `set` stores are not known here.
        let set = took.words().iter().any(|w| *w != "symbol");
        let mut all = took.map(|s| {
            let kept = matches!(s.word.as_deref(), None | Some("symbol"));
            kept.then(|| Shape::list(s.as_list()))
        });
        if set {
            all.shapes.insert(Shape::numbers(MAX_ATOMS));
        }
        all
    }

    fn eval(&mut self, src: NodeId, o: OutletIdx) -> Sent {
        let patch = self.patch;
        let Some(n) = patch.node(src) else {
            return Sent::unknown();
        };
        let float = || Sent::of([Shape::numbers(1)]);
        let float_or_bang = || Sent::of([Shape::numbers(0), Shape::numbers(1)]);
        if n.kind == NodeKind::Placeholder {
            return match n.name.as_str() {
                "msg" => box_parts(patch, n)
                    .map(|(local, _)| Sent::of(local.iter().map(|m| msg_shape(patch, m))))
                    .unwrap_or_else(Sent::unknown),
                "floatatom" => float(),
                "listbox" => self.listbox_sends(src),
                _ => Sent::unknown(),
            };
        }
        let sym = |a: &Arg| matches!(a, Arg::Sym(s) if s != "f" && s != "float");
        let first = match n.args.first() {
            Some(Arg::Sym(s)) => Some(s.as_str()),
            _ => None,
        };
        match n.name.as_str() {
            "pack" => Sent::of([if n.args.is_empty() {
                Shape::numbers(2)
            } else {
                Shape::list(n.args.iter().map(sym).collect())
            }]),
            "unpack" => match n.args.get(o.index()) {
                Some(a) if sym(a) => Sent::of([Shape::word("symbol")]),
                _ => float(),
            },
            "t" | "trigger" => match n.args.get(o.index()) {
                Some(Arg::Sym(s)) => match s.as_str() {
                    "l" | "list" | "a" | "anything" => self.arrive(src, 0),
                    "s" | "symbol" => Sent::of([Shape::word("symbol")]),
                    "b" | "bang" => Sent::of([Shape::numbers(0)]),
                    _ => float(),
                },
                _ => float(),
            },
            "spigot" => self.arrive(src, 0),
            "r" | "receive" => match first {
                Some(name) => self.named(name),
                None => Sent::unknown(),
            },
            "route" => {
                let took = self.arrive(src, 0);
                route_sends(n, o.index(), &took)
            }
            "list" => self.list_sends(n, o.index()),
            "array" if first == Some("get") => Sent::of([Shape::numbers(MAX_ATOMS)]),
            "text" if first == Some("get") && o.index() == 0 => {
                Sent::of([Shape::numbers(MAX_ATOMS)])
            }
            // A line of the text, which may start with any word, then with `-g` or `-w` the wait times; the last outlet
            // is the end's bang (src/x_text.c:1572-1575).
            "text" if first == Some("sequence") => {
                let has = |w: &str| n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == w));
                let last = 1 + usize::from(has("-w") && !has("-g"));
                if o.index() == last {
                    return Sent::of([Shape::numbers(0)]);
                }
                let mut line = Sent::of([Shape::numbers(MAX_ATOMS)]);
                line.unknown = o.index() == 0 && !has("-g");
                line
            }
            "symbol" | "makefilename" => Sent::of([Shape::word("symbol")]),
            "loadbang" | "bang" | "b" | "metro" | "delay" | "del" => Sent::of([Shape::numbers(0)]),
            "sel" | "select" => float_or_bang(),
            _ => match super::super::ext::ext_class(&n.name) {
                Some(c) => self.ext_sends(c, n, o.index()),
                None if passes_anything(n) => Sent::unknown(),
                None => float_or_bang(),
            },
        }
    }

    /// Outlet `o` of box `n` of the lowered C external `c`, by its descriptor: the type of the outlet, else the shapes
    /// of its messages.
    fn ext_sends(&mut self, c: &ExtClass, n: &Node, o: usize) -> Sent {
        let ty = c.box_outlets(&n.args).get(o).cloned();
        match ty.as_ref().and_then(Let::list_len) {
            // As many atoms as the list the box got ([`ExtClass::sends_the_list_it_got`]).
            Some(1) => {
                let mut all = self
                    .arrive(n.index, 0)
                    .map(|s| s.word.is_none().then(|| s.clone()));
                all.shapes.insert(Shape::numbers(1));
                return all;
            }
            Some(k) => return Sent::of([Shape::numbers(k)]),
            None => {}
        }
        match ty {
            Some(Let::Control(Some(t))) if t == "float" => {
                return Sent::of([Shape::numbers(1)]);
            }
            Some(Let::Control(Some(t))) if t == "bang" => {
                return Sent::of([Shape::numbers(0)]);
            }
            _ => {}
        }
        if c.echoparts.contains(&o) {
            return self.arrive(n.index, 0);
        }
        let lets = c.box_lets(&n.args);
        let Some((_, shapes)) = lets.outshapes.iter().find(|(k, _)| *k == o) else {
            return Sent::unknown();
        };
        let mut all = Sent::default();
        for s in shapes {
            let syms: Vec<bool> = s
                .atoms
                .iter()
                .flat_map(|a| match a {
                    OutAtom::Floats(k) => vec![false; *k],
                    OutAtom::Given(k) | OutAtom::Made(k) => vec![true; *k],
                    OutAtom::Const(_) => vec![true],
                })
                .collect();
            match &s.sel {
                OutSel::Const(w) if matches!(w.as_str(), "bang" | "float" | "list") => {
                    all.shapes.insert(Shape::list(syms));
                }
                OutSel::Const(w) => {
                    all.shapes.insert(Shape::word(w));
                }
                OutSel::Given | OutSel::Made => all.unknown = true,
            }
        }
        all
    }

    /// A `list` box's outlet `o` (src/x_list.c).
    fn list_sends(&mut self, n: &Node, o: usize) -> Sent {
        let (ty, args) = match n.args.first() {
            Some(Arg::Sym(s))
                if matches!(
                    s.as_str(),
                    "append"
                        | "prepend"
                        | "split"
                        | "trim"
                        | "length"
                        | "store"
                        | "fromsymbol"
                        | "tosymbol"
                ) =>
            {
                (s.as_str(), &n.args[1..])
            }
            _ => ("append", &n.args[..]),
        };
        let took = self.arrive(n.index, 0);
        match ty {
            "append" | "prepend" => {
                // The stored list: the arguments, or what the right inlet took.
                let right = self.arrive(n.index, 1);
                let own: Vec<bool> = args.iter().map(|a| matches!(a, Arg::Sym(_))).collect();
                let stored: BTreeSet<Vec<bool>> = right
                    .shapes
                    .iter()
                    .map(Shape::as_list)
                    .chain([own])
                    .collect();
                let mut all = Sent {
                    shapes: BTreeSet::new(),
                    unknown: took.unknown || right.unknown,
                };
                for s in &took.shapes {
                    for t in &stored {
                        let (a, b) = (s.as_list(), t.clone());
                        let (a, b) = if ty == "append" { (a, b) } else { (b, a) };
                        all.shapes.insert(Shape::list([a, b].concat()));
                    }
                }
                all
            }
            "split" => {
                // A right inlet sets the split point, so each part may have any length up to the list's.
                let at = match args.first() {
                    _ if self.into.contains_key(&(n.index, InletIdx::new(1))) => None,
                    Some(a) => a.as_num().map(|v| v.max(0.0) as usize),
                    None => Some(0),
                };
                took.map(|s| {
                    let l = s.as_list();
                    let part = match (o, at) {
                        (0, Some(k)) => l.get(..k)?.to_vec(),
                        (1, Some(k)) => l.get(k..)?.to_vec(),
                        (2, Some(k)) if l.len() >= k => return None,
                        _ => l,
                    };
                    Some(Shape::list(part))
                })
            }
            // A list led by a symbol leaves as a message of that selector, which is not known here.
            "trim" => {
                let led = |s: &Shape| match s.word.as_deref() {
                    None => s.syms.first() == Some(&true),
                    Some(w) => w == "symbol",
                };
                let mut all = took.map(|s| (!led(s)).then(|| s.clone()));
                all.unknown |= took.shapes.iter().any(led);
                all
            }
            "store" => match o {
                0 => {
                    let mut all = self.arrive(n.index, 1);
                    all.join(&took);
                    all.shapes.insert(Shape::list(
                        args.iter().map(|a| matches!(a, Arg::Sym(_))).collect(),
                    ));
                    // `append` / `prepend` / `get` build or cut the stored list, so its length is any.
                    if all.words().iter().any(|w| *w != "symbol") {
                        all.shapes.insert(Shape::numbers(MAX_ATOMS));
                    }
                    all.map(|s| s.word.is_none().then(|| s.clone()))
                }
                _ => Sent::of([Shape::numbers(0)]),
            },
            "fromsymbol" => Sent::of([Shape::numbers(MAX_ATOMS)]),
            "tosymbol" => Sent::of([Shape::word("symbol")]),
            _ => Sent::of([Shape::numbers(1)]),
        }
    }
}

/// A message box's (messages out of its outlet, [(receiver, messages sent to it)]), each a token list.
type BoxParts = (Vec<Vec<String>>, Vec<(String, Vec<Vec<String>>)>);

/// The messages of message box `n`, its `;` parts read as Pd reads them ([`pd_remote_parts`]; a `,` in a part starts
/// another message to the same receiver). `None` for a box the message parser refuses.
fn box_parts(patch: &Patch, n: &Node) -> Option<BoxParts> {
    if let Some((local, remote)) = pd_remote_parts(n) {
        let commas = |t: &[String]| {
            t.split(|x| x == "\\,")
                .filter(|m| !m.is_empty())
                .map(<[String]>::to_vec)
                .collect::<Vec<_>>()
        };
        let remote = remote.into_iter().map(|(r, m)| (r, commas(&m))).collect();
        return Some((commas(&local), remote));
    }
    let mut sp = super::super::msg::split_msg_in(patch.compat, n).ok()?;
    let mut remote: Vec<_> = sp.remote.into_iter().map(|(r, m)| (r, vec![m])).collect();
    // The splitter reads a leading `;` part as the local one; its first word is the receiver.
    if n.body.first().is_some_and(|t| t == "\\;") && !sp.local.is_empty() {
        let mut ms = std::mem::take(&mut sp.local);
        remote.push((ms[0].remove(0), ms));
    }
    Some((sp.local, remote))
}

/// The shape of one message of a message box, its tokens `m`.
fn msg_shape(patch: &Patch, m: &[String]) -> Shape {
    let sym = |t: &String| {
        atom_float(patch.compat, t).is_none()
            && !(t.starts_with('$') && t[1..].parse::<usize>().is_ok())
    };
    let atoms = |a: &[String]| Shape::list(a.iter().map(sym).collect());
    match m.first().map(String::as_str) {
        None | Some("bang") => Shape::numbers(0),
        Some("list" | "float") => atoms(&m[1..]),
        Some(w) if sym(&m[0]) => Shape {
            word: Some(w.to_string()),
            syms: atoms(&m[1..]).syms,
        },
        Some(_) => atoms(m),
    }
}

/// What outlet `o` of a `route` sends of the messages `took` (src/x_connective.c `route_list`, `route_anything`): a
/// number's or a symbol's outlet the rest of the message, the last one what no argument took. A numeric head is not
/// known to be any argument's, so a list may leave by each.
fn route_sends(n: &Node, o: usize, took: &Sent) -> Sent {
    let args = match n.args.len() {
        0 => &[Arg::Num(0.0)][..],
        _ => &n.args[..],
    };
    let types = ["bang", "float", "list", "symbol"];
    let named = |w: &str| args.iter().any(|a| matches!(a, Arg::Sym(s) if s == w));
    match args.get(o) {
        Some(Arg::Num(_)) => took.map(|s| {
            (s.word.is_none() && s.syms.first() == Some(&false))
                .then(|| Shape::list(s.syms[1..].to_vec()))
        }),
        Some(Arg::Sym(t)) => took.map(|s| match (&s.word, t.as_str()) {
            (Some(w), "symbol") if w == t => Some(s.clone()),
            (Some(w), _) if w == t => Some(Shape::list(s.syms.clone())),
            (None, "bang") if s.syms.is_empty() => Some(s.clone()),
            (None, "float") if s.syms.len() == 1 => Some(s.clone()),
            (None, "list") => Some(s.clone()),
            // A list headed by a symbol atom is matched by that atom.
            (None, w) if !types.contains(&w) && s.syms.first() == Some(&true) => {
                Some(Shape::list(s.syms[1..].to_vec()))
            }
            _ => None,
        }),
        None => took.map(|s| {
            let gone = match &s.word {
                Some(w) => named(w),
                None => named("list") || (s.syms.len() == 1 && named("float")),
            };
            (!gone).then(|| s.clone())
        }),
    }
}

/// Pd's class name of a control class of [`main_list_inlets`]: `i` creates an `int` and `fswap` a `swap`
/// (src/x_connective.c). `None` for any other node.
fn ctl_class(n: &Node) -> Option<&'static str> {
    match n.name.as_str() {
        "swap" | "fswap" => Some("swap"),
        "int" | "i" => Some("int"),
        "moses" => Some("moses"),
        "metro" => Some("metro"),
        _ => None,
    }
}

/// The number of inlets over which Pd's `obj_list` spreads a list into the left inlet of a class without a list method,
/// for the classes with two or more that [`spread_main_lists`] rewrites: the `CLASS_MAINSIGNALIN` ones and the control
/// ones of [`ctl_class`]. `None` for any other node: `biquad~` has a list method (its coefficients), one inlet takes
/// atom 1 alone, and the other control classes (`float`, `clip`, `random`, ...) lower their lists themselves.
fn main_list_inlets(n: &Node) -> Option<usize> {
    if n.kind != NodeKind::Object {
        return None;
    }
    match n.name.as_str() {
        "dac~" => Some(if n.args.is_empty() { 2 } else { n.args.len() }).filter(|k| *k > 1),
        "log~" | "osc~" | "phasor~" | "tabosc4~" | "lop~" | "hip~" | "samphold~" | "tabread4~"
        | "rpole~" | "rzero~" | "rzero_rev~" | "fft~" | "ifft~" | "rifft~" | "framp~" => Some(2),
        "bp~" | "vcf~" | "clip~" => Some(3),
        "cpole~" | "czero~" | "czero_rev~" => Some(4),
        "slop~" => Some(6),
        _ if ctl_class(n).is_some() => Some(2),
        s if VANILLA_SIG_BINOPS.contains(&s)
            || crate::cyclone_classes::is_cyclone_comparison(s) =>
        {
            Some(2)
        }
        _ => None,
    }
}

/// The methods of the main inlet of a class [`spread_lists`] rewrites ([`sigmeth_class`]'s, the table readers' `set`,
/// `fexpr~`'s of src/x_vexp_if.c:892-910 and the control classes', their bang included).
fn main_methods(n: &Node) -> &'static [&'static str] {
    match n.name.as_str() {
        "tabread4~" | "tabosc4~" => &["set"],
        "expr~" => &["version"],
        "fexpr~" => &["start", "stop", "set", "clear", "verbose", "version"],
        "metro" => &["bang", "stop", "ft1", "tempo"],
        "int" | "i" => &["bang", "send"],
        "swap" | "fswap" => &["bang"],
        _ => sigmeth_class(n).map_or(&[], |(_, _, m)| m),
    }
}

/// Where a message that is no list goes from the hidden `route`'s outlet of its selector.
#[derive(Clone, Debug, PartialEq, Eq)]
enum WordTo {
    /// Nowhere: the source's own edge into the main inlet stays, and the method's lowering reads it.
    Edge,
    /// The inlet that calls the method (`osc~`'s `ft1` is its inlet 1's).
    Inlet(InletIdx),
    /// A message box of this word into the main inlet: a filter's method, which [`pd_sigmeth_inlets`] lowers from a box
    /// that names it alone, or `metro`'s `stop`.
    Box(&'static str),
    /// The main inlet, the selector put back in front of the atoms the `route` left (`[list prepend send]` ->
    /// `[list trim]`).
    Again(&'static str),
    /// A post of Pd's console line.
    Post(String),
}

/// A control class never keeps the source's edge, which would hand it the list a second time, its main inlet's float
/// before the others.
fn word_to(d: &Node, w: &str) -> WordTo {
    match (ctl_class(d).unwrap_or(&d.name), w) {
        ("osc~" | "phasor~" | "hip~" | "metro", "ft1") => WordTo::Inlet(InletIdx::new(1)),
        ("swap" | "int" | "metro", "bang") => WordTo::Inlet(InletIdx::new(0)),
        ("metro", "stop") => WordTo::Box("stop"),
        ("metro", "tempo") => WordTo::Again("tempo"),
        ("int", "send") => WordTo::Again("send"),
        // The box's lowering takes no method beside floats, and refuses one from a `list` by name.
        ("expr~" | "fexpr~", _) if main_methods(d).contains(&w) => {
            let m = main_methods(d).iter().find(|m| **m == w);
            WordTo::Again(m.expect("a method of the class"))
        }
        // The comparisons' own lowering takes or refuses a selector.
        (c, _) if crate::cyclone_classes::is_cyclone_comparison(c) => WordTo::Edge,
        ("lop~" | "hip~" | "bp~" | "vcf~", "clear") => WordTo::Box("clear"),
        _ if main_methods(d).contains(&w) => WordTo::Edge,
        _ => wrong_post(d, InletIdx::new(0), w).map_or(WordTo::Edge, WordTo::Post),
    }
}

/// The type of inlet `k` of an `expr~` / `fexpr~`: `signal` where the text reads it as `$v` / `$x`, else `float`
/// (src/x_vexp_if.c:413-425).
fn expr_inlet_type(n: &Node, k: InletIdx) -> &'static str {
    let args = n.args.iter().filter_map(|a| match a {
        Arg::Sym(s) => Some(s),
        Arg::Num(_) => None,
    });
    let num = (k.index() + 1).to_string();
    let reads = |t: &str| {
        t.split('$').skip(1).any(|v| {
            let v = v.strip_prefix(['v', 'V', 'x', 'X']);
            let rest = v.and_then(|v| v.strip_prefix(num.as_str()));
            rest.is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit()))
        })
    };
    match n.body.iter().chain(args).any(|t| reads(t)) {
        true => "signal",
        false => "float",
    }
}

/// Pd's console line for selector `sel` into inlet `k` of `d`, whose main inlet has no method for it
/// ([`pd_sig_inlet_wrong_post`]; every class of [`main_list_inlets`] leaves a selector it does not name to
/// `pd_defaultanything`, src/m_class.c:298-301). A control class's inlet 1 is a float inlet (`floatinlet_new`, or
/// `metro`'s `ft1`), and an `expr~` / `fexpr~` inlet's type is its variable's ([`expr_inlet_type`]). `None` for an inlet
/// whose type is not known here.
fn wrong_post(d: &Node, k: InletIdx, sel: &str) -> Option<String> {
    let class = ctl_class(d);
    let ty = match d.name.as_str() {
        _ if k == InletIdx::new(0) => None,
        "expr~" | "fexpr~" => Some(expr_inlet_type(d, k)),
        _ => class.map(|_| "float"),
    };
    if let Some(ty) = ty {
        return Some(format!("inlet: expected '{ty}' but got '{sel}'"));
    }
    pd_sig_inlet_wrong_post(d, k, sel).or_else(|| {
        let class = class.unwrap_or(&d.name);
        (k == InletIdx::new(0)).then(|| format!("{class}: no method for '{sel}'"))
    })
}

/// Whether edge `e` already has its `route` -> `unpack` beside it: the rewrite keeps such an edge, and runs twice.
fn has_route(patch: &Patch, e: &Edge) -> bool {
    let next = |from: NodeId, class: &'static str| {
        patch
            .edges
            .iter()
            .filter(move |x| x.src_node == from)
            .map(|x| x.dst_node)
            .filter(move |d| patch.node(*d).is_some_and(|n| n.name == class))
    };
    next(e.src_node, "route")
        .flat_map(|r| next(r, "unpack"))
        .any(|u| {
            patch
                .edges
                .iter()
                .any(|x| x.src_node == u && x.dst_node == e.dst_node)
        })
}

/// libpd / pdlang mode: each control edge into the left inlet of a class of [`main_list_inlets`] over which the patch
/// may send a list of two or more atoms ([`Walk`]) gets a hidden `unpack f f ...`, one outlet per inlet:
///
/// * A source of floats, bangs and lists alone: the `unpack` takes the edge's place in the fan-out, outlet k into inlet
///   k. A float into a signal inlet with a signal connected sets a scalar Pd does not read, so no outlet goes there. A
///   place every list fills with a symbol is an `s` outlet, into a post of the line Pd's inlet gives
///   ([`wrong_post`]).
/// * A source that may also send another selector (`clear, 0 2000`): a hidden `[route <the selectors>]` takes the edge's
///   place, its last outlet into the `unpack`, each other one where [`word_to`] says. A method only the source's own
///   edge carries ([`WordTo::Edge`]) keeps that edge, for itself and atom 1; the `route` then follows it and the
///   `unpack` feeds the inlets 1.. alone.
/// * A control class ([`ctl_class`]) has `bang` among the selectors where the source may send one, and its own edge
///   never stays: `metro` would start on atom 1 before its new interval is set.
///
/// A source that sends single floats and bangs only, or whose class the walk does not follow, keeps its edge alone. A
/// patch with no such edge, and hvcc mode, is returned unchanged.
pub(crate) fn spread_main_lists(patch: &Patch) -> Patch {
    spread_lists(patch, &main_list_inlets)
}

/// [`spread_main_lists`] over the boxes to which `inlets` gives an inlet count.
pub fn spread_lists(patch: &Patch, inlets: &dyn Fn(&Node) -> Option<usize>) -> Patch {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
        return patch.clone();
    }
    let is_sig = |i: NodeId| {
        patch
            .node(i)
            .is_some_and(|s| is_signal_obj(s) && !ctl_outlet_class(patch, s))
    };
    let mut walk: Option<Walk> = None;
    // (edge, inlet count, what the source may send)
    let mut todo: Vec<(&Edge, usize, Sent)> = Vec::new();
    for e in &patch.edges {
        if e.dst_inlet != InletIdx::new(0) || is_sig(e.src_node) {
            continue;
        }
        let Some(d) = patch.node(e.dst_node) else {
            continue;
        };
        let Some(k) = inlets(d) else {
            continue;
        };
        // An argument-less `log~` with a signal on its value inlet keeps its refusal by name.
        let log_sig = d.name == "log~"
            && patch
                .edges
                .iter()
                .any(|f| f.dst_node == d.index && f.dst_inlet == e.dst_inlet && is_sig(f.src_node));
        if log_sig || has_route(patch, e) {
            continue;
        }
        let sent = walk
            .get_or_insert_with(|| Walk::new(patch))
            .sent(e.src_node, e.src_outlet);
        if sent.has_list() {
            todo.push((e, k, sent));
        }
    }
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut first = past_last(&p);
    let per_canvas = !patch.canvases.is_empty();
    let regions = region_canvases(patch);
    let mut add = |p: &mut Patch, near: NodeId, name: &str, args: Vec<Arg>| {
        let canvas = near.canvas();
        let index = if (per_canvas && canvas == 0) || regions.contains(&canvas) {
            next_in_canvas(p, canvas, &mut first)
        } else {
            let fresh = first;
            first = first.succ();
            fresh
        };
        p.nodes.push(Node {
            index,
            kind: NodeKind::Object,
            name: name.to_string(),
            args,
            body: Vec::new(),
        });
        if let Some(m) = patch.nesting.get(&near).cloned() {
            p.nesting.insert(index, m);
        }
        index
    };
    // (the outlet, the box, where what leaves the outlet goes)
    let mut words_to: Vec<(NodeId, OutletIdx, NodeId, WordTo)> = Vec::new();
    for (e, k, sent) in todo {
        let d = patch.node(e.dst_node).expect("edge target exists");
        let mut words: BTreeSet<&str> = sent.words();
        if sent.unknown {
            // `metro`'s `tempo` and `fexpr~`'s methods are not lowered: a box for a word that may never come would
            // refuse the patch.
            let lowered = |w: &&&str| !matches!(word_to(d, w), WordTo::Again(m) if m != "send");
            words.extend(main_methods(d).iter().filter(lowered));
        }
        // The `unpack` sends nothing for a bang. A signal class has no bang method and changes nothing either.
        if ctl_class(d).is_some() && (sent.unknown || sent.has_bang()) {
            words.insert("bang");
        }
        // Past the words, the `route`'s last outlet is the lists' and floats'. A word that is not known here would set
        // the inlets to its atoms there, so where one may come those two have outlets of their own.
        let lists: &[&str] = if sent.unknown {
            &["list", "float"]
        } else {
            &[]
        };
        let to: Vec<WordTo> = words.iter().map(|w| word_to(d, w)).collect();
        let kept = to.contains(&WordTo::Edge);
        let args = (0..k)
            .map(|i| Arg::Sym(if sent.symbol_at(i) { "s" } else { "f" }.to_string()))
            .collect();
        let unpack = add(&mut p, e.dst_node, "unpack", args);
        let at = p
            .edges
            .iter()
            .position(|x| x == e)
            .expect("the edge is still there");
        if words.is_empty() && lists.is_empty() {
            p.edges[at].dst_node = unpack;
        } else {
            let named = words.iter().chain(lists);
            let args = named.map(|w| Arg::Sym(w.to_string())).collect();
            let route = add(&mut p, e.dst_node, "route", args);
            if kept {
                p.edges.insert(at + 1, e.clone());
                p.edges[at + 1].dst_node = route;
            } else {
                p.edges[at].dst_node = route;
            }
            for i in 0..lists.len().max(1) {
                p.edges.push(Edge {
                    src_node: route,
                    src_outlet: OutletIdx::new(words.len() + i),
                    dst_node: unpack,
                    dst_inlet: InletIdx::new(0),
                });
            }
            if sent.unknown && !kept {
                let class = ctl_class(d).unwrap_or(&d.name);
                let line = format!("{class}: no method for the message");
                let last = OutletIdx::new(words.len() + lists.len());
                words_to.push((route, last, e.dst_node, WordTo::Post(line)));
            }
            for (i, t) in to.into_iter().enumerate() {
                words_to.push((route, OutletIdx::new(i), e.dst_node, t));
            }
        }
        for i in usize::from(kept)..k {
            let inlet = InletIdx::new(i);
            let outlet = OutletIdx::new(i);
            if sent.symbol_at(i) {
                if let Some(line) = wrong_post(d, inlet, "symbol") {
                    words_to.push((unpack, outlet, e.dst_node, WordTo::Post(line)));
                }
                continue;
            }
            let fed = patch
                .edges
                .iter()
                .any(|f| f.dst_node == d.index && f.dst_inlet == inlet && is_sig(f.src_node));
            if !fed {
                p.edges.push(Edge {
                    src_node: unpack,
                    src_outlet: outlet,
                    dst_node: e.dst_node,
                    dst_inlet: inlet,
                });
            }
        }
    }
    for (src_node, src_outlet, dst, to) in words_to {
        let nest = patch.nesting.get(&dst).cloned();
        let next = past_last(&p);
        let (dst_node, dst_inlet) = match &to {
            WordTo::Edge => continue,
            WordTo::Inlet(k) => (dst, *k),
            WordTo::Box(_) | WordTo::Again(_) | WordTo::Post(_) => (next, InletIdx::new(0)),
        };
        p.edges.push(Edge {
            src_node,
            src_outlet,
            dst_node,
            dst_inlet,
        });
        match to {
            WordTo::Post(line) => add_post_line(&mut p, nest, next, &line),
            WordTo::Box(w) => {
                p.nodes.push(Node {
                    index: next,
                    kind: NodeKind::Placeholder,
                    name: "msg".to_string(),
                    args: Vec::new(),
                    body: vec![w.to_string()],
                });
                if let Some(m) = nest {
                    p.nesting.insert(next, m);
                }
                p.edges.push(Edge {
                    src_node: next,
                    src_outlet: OutletIdx::new(0),
                    dst_node: dst,
                    dst_inlet: InletIdx::new(0),
                });
            }
            WordTo::Again(w) => {
                let trim = next.succ();
                for (index, args) in [(next, vec!["prepend", w]), (trim, vec!["trim"])] {
                    p.nodes.push(Node {
                        index,
                        kind: NodeKind::Object,
                        name: "list".to_string(),
                        args: args.iter().map(|a| Arg::Sym(a.to_string())).collect(),
                        body: Vec::new(),
                    });
                    if let Some(m) = nest {
                        p.nesting.insert(index, m);
                    }
                }
                for (src_node, dst_node) in [(next, trim), (trim, dst)] {
                    p.edges.push(Edge {
                        src_node,
                        src_outlet: OutletIdx::new(0),
                        dst_node,
                        dst_inlet: InletIdx::new(0),
                    });
                }
            }
            WordTo::Edge | WordTo::Inlet(_) => {}
        }
    }
    p
}

#[cfg(test)]
#[path = "mainlist_tests.rs"]
mod mainlist_tests;
