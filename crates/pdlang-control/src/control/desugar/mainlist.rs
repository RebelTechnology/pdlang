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
    /// Per atom, the symbol it is, empty where its name is not known; `None` for a number.
    syms: Vec<Atom>,
}

type Atom = Option<String>;

/// A symbol atom whose name is not known.
fn some_symbol() -> Atom {
    Some(String::new())
}

fn arg_atom(a: &Arg) -> Atom {
    match a {
        Arg::Sym(s) => Some(s.clone()),
        Arg::Num(_) => None,
    }
}

impl Shape {
    fn list(mut syms: Vec<Atom>) -> Shape {
        syms.truncate(MAX_ATOMS);
        Shape { word: None, syms }
    }

    fn numbers(n: usize) -> Shape {
        Shape::list(vec![None; n])
    }

    /// The message a box makes of `atoms` whose first one, when it is a symbol, is the selector (`list trim`,
    /// `route`, a message box's `$1`); `Err` where that symbol is not known.
    fn led(atoms: &[Atom]) -> Result<Shape, ()> {
        match atoms.first() {
            Some(Some(w)) if w.is_empty() => Err(()),
            Some(Some(w)) if matches!(w.as_str(), "bang" | "float" | "list") => {
                Ok(Shape::list(atoms[1..].to_vec()))
            }
            Some(Some(w)) => Ok(Shape {
                word: Some(w.clone()),
                syms: Shape::list(atoms[1..].to_vec()).syms,
            }),
            _ => Ok(Shape::list(atoms.to_vec())),
        }
    }

    fn word(w: &str) -> Shape {
        Shape {
            word: Some(w.to_string()),
            syms: Vec::new(),
        }
    }

    /// The message as a list object stores it: a selector is its first atom, but `symbol x` is the one atom `x`.
    fn as_list(&self) -> Vec<Atom> {
        match self.word.as_deref() {
            None => self.syms.clone(),
            Some("symbol") => vec![self.syms.first().cloned().flatten().or_else(some_symbol)],
            Some(w) => std::iter::once(Some(w.to_string()))
                .chain(self.syms.iter().cloned())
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
        at.peek().is_some() && at.all(Option::is_some)
    }

    /// Each message made of what [`Shape::led`] reads as its selector and atoms.
    fn led(&self, f: impl Fn(&Shape) -> Option<Vec<Atom>>) -> Sent {
        let mut all = Sent {
            shapes: BTreeSet::new(),
            unknown: self.unknown,
        };
        for atoms in self.shapes.iter().filter_map(f) {
            match Shape::led(&atoms) {
                Ok(s) => _ = all.shapes.insert(s),
                Err(()) => all.unknown = true,
            }
        }
        all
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
    /// Whether a receive also gets the host's floats and bangs.
    host: bool,
}

impl<'a> Walk<'a> {
    /// The messages the patch sends itself.
    fn without_host(patch: &'a Patch) -> Walk<'a> {
        Walk {
            host: false,
            ..Walk::new(patch)
        }
    }

    fn new(patch: &'a Patch) -> Walk<'a> {
        let mut w = Walk {
            host: true,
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
        let host = [Shape::numbers(0), Shape::numbers(1)];
        let mut all = Sent::of(host.into_iter().filter(|_| self.host));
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
                "msg" => match box_parts(patch, n) {
                    Some((local, _)) => self.msg_sends(src, &local),
                    None => Sent::unknown(),
                },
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
                Shape::list(n.args.iter().map(|a| sym(a).then(String::new)).collect())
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
            // A match is a bang; the last outlet sends on the float or symbol nothing matched (src/x_connective.c
            // `sel1_float`, `sel2_symbol`, ...), for a list its first atom.
            "sel" | "select" if o.index() < n.args.len().max(1) => Sent::of([Shape::numbers(0)]),
            "sel" | "select" => {
                let took = self.arrive(src, 0);
                let mut all = took.map(|s| match (&s.word, s.syms.first()) {
                    (None, Some(None)) => Some(Shape::numbers(1)),
                    (None, Some(Some(_))) => Some(Shape::word("symbol")),
                    (Some(w), _) if w == "symbol" => Some(s.clone()),
                    _ => None,
                });
                all.unknown = false;
                if took.unknown {
                    all.shapes.insert(Shape::numbers(1));
                }
                all
            }
            "bng" | "until" | "threshold~" => float_or_bang(),
            _ => match super::super::ext::ext_class(&n.name) {
                Some(c) => self.ext_sends(c, n, o.index()),
                None if passes_anything(n) => Sent::unknown(),
                None => float(),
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
            let syms: Vec<Atom> = s
                .atoms
                .iter()
                .flat_map(|a| match a {
                    OutAtom::Floats(k) => vec![None; *k],
                    OutAtom::Given(k) | OutAtom::Made(k) => vec![some_symbol(); *k],
                    OutAtom::Const(_) => vec![some_symbol()],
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

    /// What message box `i` sends for the messages `local` out of its outlet, a `$k` the atom `k` of each message that
    /// reaches it (a number where that message has none).
    fn msg_sends(&mut self, i: NodeId, local: &[Vec<String>]) -> Sent {
        let patch = self.patch;
        let mut all = Sent::default();
        for m in local {
            let arg = |t: &String| t.strip_prefix('$').and_then(|k| k.parse::<usize>().ok());
            if !m.iter().any(|t| arg(t).is_some()) {
                all.shapes.insert(msg_shape(patch, m));
                continue;
            }
            let took = self.arrive(i, 0);
            all.unknown |= took.unknown;
            // What a source not followed gives is not known: its atoms count as numbers.
            if took.unknown || took.shapes.is_empty() {
                all.shapes.insert(msg_shape(patch, m));
            }
            for s in &took.shapes {
                let given = match s.word.as_deref() {
                    Some("symbol") => s.as_list(),
                    _ => s.syms.clone(),
                };
                let atoms: Vec<Atom> = m
                    .iter()
                    .map(|t| match arg(t) {
                        Some(k) => given.get(k.wrapping_sub(1)).cloned().flatten(),
                        None => atom_float(patch.compat, t).is_none().then(|| t.clone()),
                    })
                    .collect();
                match Shape::led(&atoms) {
                    Ok(s) => _ = all.shapes.insert(s),
                    Err(()) => all.unknown = true,
                }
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
                let own: Vec<Atom> = args.iter().map(arg_atom).collect();
                let stored: BTreeSet<Vec<Atom>> = right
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
            // A list led by a symbol leaves as a message of that selector.
            "trim" => took.led(|s| Some(s.as_list())),
            "store" => match o {
                0 => {
                    let mut all = self.arrive(n.index, 1);
                    all.join(&took);
                    all.shapes
                        .insert(Shape::list(args.iter().map(arg_atom).collect()));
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
    let atoms = |a: &[String]| Shape::list(a.iter().map(|t| sym(t).then(|| t.clone())).collect());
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
        Some(Arg::Num(_)) => took.led(|s| {
            (s.word.is_none() && s.syms.first() == Some(&None)).then(|| s.syms[1..].to_vec())
        }),
        Some(Arg::Sym(t)) if types.contains(&t.as_str()) => {
            took.map(|s| match (&s.word, t.as_str()) {
                (Some(w), "symbol") if w == t => Some(s.clone()),
                (None, "bang") if s.syms.is_empty() => Some(s.clone()),
                (None, "float") if s.syms.len() == 1 => Some(s.clone()),
                (None, "list") => Some(s.clone()),
                _ => None,
            })
        }
        Some(Arg::Sym(t)) => took.led(|s| match (&s.word, s.syms.first()) {
            (Some(w), _) if w == t => Some(s.syms.clone()),
            // A list headed by a symbol atom is matched by that atom.
            (None, Some(Some(w))) if w == t || w.is_empty() => Some(s.syms[1..].to_vec()),
            _ => None,
        }),
        None => took.map(|s| {
            let gone = match &s.word {
                Some(w) => named(w),
                None => {
                    named("list")
                        || (s.syms.len() == 1 && named("float"))
                        || (s.syms.is_empty() && named("bang"))
                }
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
///
/// Before that, a message an inlet of a control class has no method for becomes Pd's post ([`post_unknown_messages`]).
pub(crate) fn spread_main_lists(patch: &Patch) -> Patch {
    spread_lists(&post_unknown_messages(patch), &main_list_inlets)
}

/// What an inlet past the main one of a control class takes in Pd; anything else is `inlet_wrong`'s post
/// (src/m_obj.c:84-88).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    /// `floatinlet_new`: a float. A list of two or more atoms is posted too (`inlet_list`).
    Float,
    /// `inlet_new(.., "float", "ft1")`: a float, or a list, whose first atom is the method's argument.
    FloatMethod,
    /// As `FloatMethod`, where the box's own lowering takes a list's first atom (`expr`'s `$f2`).
    FloatProxy,
    /// `inlet_new(.., "bang", "bang2")`: a bang.
    Bang,
    /// An inlet of another type (a symbol's, a pointer's): not read here.
    Other,
}

/// The selectors the main inlet of a control class has a method for, `symbol` apart.
#[derive(Clone, Copy, Debug)]
enum Methods {
    Of(&'static [&'static str]),
    /// `class_addanything`: all of them.
    Any,
    /// A `tgl`'s ([`iemmeth::pd_post`]).
    Tgl,
}

/// Where a message a control class's inlet does not take as it came goes from the hidden `route`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum To {
    /// Into the inlet.
    On,
    /// A list's first atom into the inlet.
    First,
    /// A post of this line.
    Post(String),
    /// A post of this line, then a bang into the inlet.
    PostBang(String),
    /// A message box of this text into the inlet.
    Send(&'static str),
}

/// A control class whose lowering does not check a message's selector itself.
struct Checked<'a> {
    /// Pd's class name.
    class: &'a str,
    methods: Methods,
    /// What `symbol abc` does at the main inlet; `None` posts as any other word.
    symbol: Option<To>,
    /// The inlets 1.., in order.
    more: Vec<Takes>,
}

/// The type letter of the variable `$<letter><k + 1>` in the text of an `expr` (`f`, `i`, `s`, ...); `None` where the
/// text does not read the inlet.
fn expr_var(n: &Node, k: usize) -> Option<char> {
    let args = n.args.iter().filter_map(|a| match a {
        Arg::Sym(s) => Some(s),
        Arg::Num(_) => None,
    });
    let num = (k + 1).to_string();
    n.body.iter().chain(args).find_map(|t| {
        t.split('$').skip(1).find_map(|v| {
            let c = v.chars().next().filter(char::is_ascii_alphabetic)?;
            let rest = v[1..].strip_prefix(num.as_str())?;
            let whole = !rest.starts_with(|c: char| c.is_ascii_digit());
            whole.then_some(c.to_ascii_lowercase())
        })
    })
}

/// The inlets and methods of `n`, from Pd's class setup (src/x_arithmetic.c, x_connective.c, x_time.c, x_misc.c,
/// x_midi.c, x_acoustics.c, x_vexp_if.c); `None` for a class not read here (`float`, `int`, `select`, `pack`, ... post
/// in their own lowering).
fn checked_class(n: &Node) -> Option<Checked<'_>> {
    use Takes::*;
    if n.kind != NodeKind::Object {
        return None;
    }
    let of = |class, methods, more: &[Takes]| {
        Some(Checked {
            class,
            methods: Methods::Of(methods),
            symbol: None,
            more: more.to_vec(),
        })
    };
    match n.name.as_str() {
        c @ ("+" | "-" | "*" | "/" | "pow" | "log" | "max" | "min" | "==" | "!=" | ">" | "<"
        | ">=" | "<=" | "&" | "&&" | "|" | "||" | "<<" | ">>" | "%" | "mod" | "div"
        | "atan2") => of(c, &[], &[Float]),
        c @ ("mtof" | "ftom" | "powtodb" | "dbtopow" | "rmstodb" | "dbtorms" | "sqrt" | "sin"
        | "cos" | "tan" | "atan" | "exp" | "abs" | "wrap") => of(c, &[], &[]),
        "clip" => of("clip", &[], &[Float, Float]),
        "swap" | "fswap" => of("swap", &[], &[Float]),
        "moses" => of("moses", &[], &[Float]),
        "change" => of("change", &["set"], &[]),
        "random" => of("random", &["seed"], &[Float]),
        "metro" => of("metro", &["stop", "ft1", "tempo"], &[FloatMethod]),
        "delay" | "del" => of("delay", &["stop", "ft1", "tempo"], &[FloatMethod]),
        "line" => of("line", &["stop", "set", "ft1"], &[FloatMethod, Float]),
        "timer" => of("timer", &["bang2", "tempo"], &[Bang]),
        "makenote" => of("makenote", &["stop", "clear"], &[Float, Float]),
        "stripnote" => of("stripnote", &[], &[Float]),
        "poly" => of("poly", &["stop", "clear", "resize", "steal"], &[Float]),
        "bag" => of("bag", &["flush", "clear", "count", "unique"], &[Float]),
        "value" | "v" => of("value", &["symbol2", "send"], &[]),
        "spigot" => Some(Checked {
            class: "spigot",
            methods: Methods::Any,
            symbol: Some(To::On),
            more: vec![Float],
        }),
        "tgl" => Some(Checked {
            class: "tgl",
            methods: Methods::Tgl,
            symbol: None,
            more: Vec::new(),
        }),
        // `pipe_new` (src/x_time.c:437-515): a slot per argument but the last, the delay. The list method reads a
        // symbol in a float slot as 0 (`atom_getfloat`).
        "pipe" => {
            let slot = |a: &Arg| match a {
                Arg::Sym(s) if s.starts_with(['s', 'p']) => Other,
                _ => Float,
            };
            let slots = &n.args[..n.args.len().saturating_sub(1)];
            let first = slots.first().map_or(Float, slot);
            Some(Checked {
                class: "pipe",
                methods: Methods::Of(&["flush", "clear"]),
                symbol: Some(if first == Float {
                    To::Send("0")
                } else {
                    To::On
                }),
                more: slots.iter().skip(1).map(slot).chain([Float]).collect(),
            })
        }
        // `expr_new` and `expr_list` (src/x_vexp_if.c:70-94, 357-384): a symbol for a number variable is posted and
        // the expression evaluated all the same.
        "expr" => {
            let last = (1..100).rev().find(|k| expr_var(n, *k).is_some());
            let inlet = |k| match expr_var(n, k) {
                Some('f' | 'i') => FloatProxy,
                None => Float,
                Some(_) => Other,
            };
            Some(Checked {
                class: "expr",
                methods: Methods::Of(&["version"]),
                symbol: Some(match expr_var(n, 0) {
                    Some('f' | 'i') => To::PostBang("expr: type mismatch for inlet 1".into()),
                    None => To::Send("bang"),
                    Some(_) => To::On,
                }),
                more: (1..=last.unwrap_or(0)).map(inlet).collect(),
            })
        }
        _ => None,
    }
}

impl Checked<'_> {
    /// Where word `w` into the main inlet goes.
    fn main(&self, w: &str) -> To {
        let known = match self.methods {
            _ if w == "symbol" => false,
            Methods::Of(m) => m.contains(&w),
            Methods::Any => true,
            Methods::Tgl => iemmeth::pd_post("tgl", &[w.to_string()])
                .is_none_or(|line| !line.contains("no method")),
        };
        match &self.symbol {
            Some(to) if w == "symbol" => to.clone(),
            _ if known => To::On,
            _ => To::Post(format!("{}: no method for '{w}'", self.class)),
        }
    }

    /// The selectors of the hidden `route` in front of inlet `k`, each with where it goes, for a source that may send
    /// `sent`, and a bang if `bang` says so; none for a source all of whose messages the inlet takes.
    fn routed(&self, k: usize, sent: &Sent, bang: impl FnOnce() -> bool) -> Vec<(String, To)> {
        if k == 0 {
            let to = sent.words().into_iter().map(|w| (w, self.main(w)));
            let to: Vec<_> = to
                .filter(|(_, to)| *to != To::On)
                .map(|(w, to)| (w.to_string(), to))
                .collect();
            // The queue and the timed schedule post `delay`'s line for `symbol` themselves.
            if self.class == "delay" && to.iter().all(|(w, _)| w == "symbol") {
                return Vec::new();
            }
            return to;
        }
        let Some(takes) = self.more.get(k - 1).filter(|t| **t != Takes::Other) else {
            return Vec::new();
        };
        let ty = match takes {
            Takes::Bang => "bang",
            _ => "float",
        };
        let post = |w: &str| {
            let line = format!("inlet: expected '{ty}' but got '{w}'");
            (w.to_string(), To::Post(line))
        };
        let mut to = Vec::new();
        match takes {
            Takes::Bang => {
                let atoms = |s: &Shape| s.word.is_none() && !s.syms.is_empty();
                if sent.shapes.iter().any(atoms) {
                    to.extend([post("float"), post("list")]);
                }
            }
            // `list` takes a float too, unless `float` is named.
            Takes::Float if sent.has_list() => {
                to.extend([("float".to_string(), To::On), post("list")]);
            }
            Takes::FloatMethod if sent.has_list() => {
                to.extend([("float", To::On), ("list", To::First)].map(|(w, t)| (w.into(), t)));
            }
            _ => {}
        }
        if *takes != Takes::Bang && sent.has_bang() && bang() {
            to.push(post("bang"));
        }
        to.extend(sent.words().into_iter().map(post));
        to
    }
}

/// libpd / pdlang mode: a message an inlet of a [`checked_class`] has no method for is Pd's console line and nothing
/// else. A hidden `[route <those selectors>]` takes the edge's place in the fan-out and sends each into a post
/// ([`Checked::routed`]), every other message on as it came. An edge whose source sends only what the inlet takes, as
/// far as [`Walk`] knows, stays; so does a host's bang into a float inlet, which changes nothing there.
fn post_unknown_messages(patch: &Patch) -> Patch {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
        return patch.clone();
    }
    let mut walk: Option<Walk> = None;
    let mut own: Option<Walk> = None;
    let mut todo: Vec<(&Edge, Vec<(String, To)>)> = Vec::new();
    for e in &patch.edges {
        let Some(c) = patch.node(e.dst_node).and_then(checked_class) else {
            continue;
        };
        let sig = |s: &Node| is_signal_obj(s) && !ctl_outlet_class(patch, s);
        if patch.node(e.src_node).is_some_and(sig) {
            continue;
        }
        let sent = walk
            .get_or_insert_with(|| Walk::new(patch))
            .sent(e.src_node, e.src_outlet);
        let bang = || {
            own.get_or_insert_with(|| Walk::without_host(patch))
                .sent(e.src_node, e.src_outlet)
                .has_bang()
        };
        let to = c.routed(e.dst_inlet.index(), &sent, bang);
        if !to.is_empty() {
            todo.push((e, to));
        }
    }
    let mut p = patch.clone();
    let wire = |p: &mut Patch, (src_node, o): (NodeId, usize), dst_node, dst_inlet| {
        p.edges.push(Edge {
            src_node,
            src_outlet: OutletIdx::new(o),
            dst_node,
            dst_inlet,
        });
    };
    let main = InletIdx::new(0);
    for (e, to) in todo {
        let nest = patch.nesting.get(&e.dst_node).cloned();
        let object = |p: &mut Patch, kind, name: &str, args: &[&str], body: &[&str]| {
            let index = past_last(p);
            p.nodes.push(Node {
                index,
                kind,
                name: name.to_string(),
                args: args.iter().map(|a| Arg::Sym(a.to_string())).collect(),
                body: body.iter().map(|t| t.to_string()).collect(),
            });
            if let Some(m) = nest {
                p.nesting.insert(index, m);
            }
            index
        };
        let words: Vec<&str> = to.iter().map(|(w, _)| w.as_str()).collect();
        let route = object(&mut p, NodeKind::Object, "route", &words, &[]);
        let at = p.edges.iter().position(|x| x == e).expect("the edge");
        p.edges[at].dst_node = route;
        p.edges[at].dst_inlet = main;
        let inlet = (e.dst_node, e.dst_inlet);
        wire(&mut p, (route, to.len()), inlet.0, inlet.1);
        for (o, (_, to)) in to.iter().enumerate() {
            match to {
                To::On => wire(&mut p, (route, o), inlet.0, inlet.1),
                To::First => {
                    let u = object(&mut p, NodeKind::Object, "unpack", &["f"], &[]);
                    wire(&mut p, (route, o), u, main);
                    wire(&mut p, (u, 0), inlet.0, inlet.1);
                }
                To::Send(text) => {
                    let m = object(&mut p, NodeKind::Placeholder, "msg", &[], &[text]);
                    wire(&mut p, (route, o), m, main);
                    wire(&mut p, (m, 0), inlet.0, inlet.1);
                }
                To::Post(line) => {
                    let next = past_last(&p);
                    wire(&mut p, (route, o), next, main);
                    add_post_line(&mut p, nest, next, line);
                }
                To::PostBang(line) => {
                    let t = object(&mut p, NodeKind::Object, "t", &["b", "b"], &[]);
                    wire(&mut p, (route, o), t, main);
                    wire(&mut p, (t, 0), inlet.0, inlet.1);
                    let next = past_last(&p);
                    wire(&mut p, (t, 1), next, main);
                    add_post_line(&mut p, nest, next, line);
                }
            }
        }
    }
    p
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
