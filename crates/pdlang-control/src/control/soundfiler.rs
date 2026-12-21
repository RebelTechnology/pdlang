//! `soundfiler read` with the file embedded at compile time (libpd / pdlang mode; docs/DESIGN-soundfiler.md
//! sections 1, 4, 5 and 6, step 1 of section 9).
//!
//! [`embed_reads`] runs on the loaded patch, before the lowering, when `--embed-file=<file>` or `-fembed-files` is
//! given. For each `soundfiler` it finds the `read` message the load cascade sends it (a small model of Pd's load
//! cascade, [`load_reads`]), finds and decodes the file, and applies Pd's `soundfiler_read`
//! (`src/d_soundfile.c:1248-1504`) at compile time:
//!
//! - every table the read writes becomes the read's result: its `#X array` declaration takes the new size and the
//!   decoded points as its `#A` data, so each reader sees a table filled at load and nothing writing it;
//! - the `soundfiler` box becomes [`SF_EMBEDDED`], a load-time message source whose outlets send constants: Pd's
//!   posts first (as `print` lines), then the info list on outlet 1, then the frame count on outlet 0
//!   ([`EmbeddedRead`]); a message into it after load is refused by name (a read at run time);
//! - a message box whose only targets are embedded soundfilers becomes `[bang(` (its symbols were folded into the
//!   read).
//!
//! A read the model cannot resolve, a file that is not embedded and every read without the options keep the
//! `soundfiler` box, so its refusal is today's. hvcc mode never embeds (hvcc rejects `soundfiler`).

use super::warn::{self, Warning};
use super::{cerr, Arg, HashMap, Node, NodeKind, Patch};
use pdlang_front::compat::HostRules;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "soundfiler_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "sfhost_get_tests.rs"]
mod sfhost_get_tests;

#[cfg(test)]
#[path = "sfhost_range_tests.rs"]
mod sfhost_range_tests;

#[cfg(test)]
#[path = "sfhost_sigsub_tests.rs"]
mod sfhost_sigsub_tests;

#[cfg(test)]
#[path = "sfhost_semi_tests.rs"]
mod sfhost_semi_tests;

/// The class an embedded `soundfiler` becomes (a name no patch can create: Pd's class names never start with `__`
/// in a box this compile reads, and the lowering's own synthetic classes use the same prefix).
pub const SF_EMBEDDED: &str = "__soundfiler_embedded";

/// What a decoder read from a sound file: the header fields of Pd's info list and the samples.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// The file's own sample rate (Pd's `sf_samplerate`, an int; not converted).
    pub sample_rate: u32,
    /// The byte offset of the first sample (Pd's `sf_headersize`).
    pub header_size: u32,
    pub channels: u32,
    pub bytes_per_sample: u32,
    /// `b` (true) or `l` in the info list.
    pub big_endian: bool,
    /// The frames the header promises after the skipped ones (`sf_bytelimit / sf_bytesperframe`, B9).
    pub frames: u64,
    /// Per channel, the frames the file holds after the skipped ones, at most [`Decoded::frames`] (fewer for a
    /// truncated file), each converted to a float as Pd converts it.
    pub data: Vec<Vec<f32>>,
}

/// Why a decoder gave no samples.
#[derive(Debug, Clone, PartialEq)]
pub enum DecodeError {
    /// A header Pd cannot read either: `soundfile_strerror`'s text (`unknown header format`, `bad header format`,
    /// `unsupported sample format`). The read fails at load as Pd's does (B5).
    Header(&'static str),
    /// A file Pd reads that pdlang does not embed yet (CAF, NeXT, 8-bit, 64-bit float): the compile refuses it,
    /// naming it.
    Unsupported(String),
}

/// A decoder: the file's bytes and the frames to skip (`-skip`) to what it read.
pub type Decoder = fn(&[u8], u64) -> Result<Decoded, DecodeError>;

/// The embedding options of one compile.
#[derive(Clone, Debug)]
pub struct Embed {
    /// `-fembed-files`: embed every file a load-time read names (found by the search of [`find_file`]).
    pub all: bool,
    /// `--embed-file=<file>`, in command-line order: embed a read whose name the search resolves to one of these.
    pub files: Vec<PathBuf>,
    /// The sound-file decoder (the driver's `driver/soundfile.rs`).
    pub decode: Decoder,
}

impl Embed {
    /// Does this compile embed anything?
    pub fn active(&self) -> bool {
        self.all || !self.files.is_empty()
    }
}

/// `SFMAXFRAMES` (`src/d_soundfile.c`): no cap.
const SFMAXFRAMES: u64 = usize::MAX as u64;
/// `MAXSFCHANS` (`src/d_soundfile.c:28`): the most tables one read writes.
const MAXSFCHANS: usize = 64;
/// The most points an embedded table holds (`MAX_TABLE_LEN`, the readers' limit).
const MAX_EMBED_POINTS: u64 = super::MAX_TABLE_LEN;

/// The refusal of a `soundfiler` inside an abstraction instance (its search folders are not built in this step).
pub const SF_ABSTRACTION_REFUSAL: &str =
    "embedding a read inside an abstraction is not built (only a `soundfiler` of the root file or its sub-patches \
     is embedded)";
/// The refusal of a `soundfiler` that the load cascade does not send a read.
pub const SF_RUNTIME_REFUSAL: &str =
    "a `soundfiler read` at run time is not built (only a read the load cascade sends is embedded)";
/// The refusal of a read that is not `read` (`write` and Pd's other methods).
pub const SF_WRITE_REFUSAL: &str = "`soundfiler write` is not built (only `read` is)";

/// One embedded read's outputs, in the order Pd sends them: the posts, then the info list, then the frames.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedRead {
    /// Pd's console lines (`pd_error`'s `error: ...`, `post`'s `warning: ...`), each a `print` label and its
    /// words.
    pub posts: Vec<(String, Vec<String>)>,
    /// The info list: sample rate, header size, channels, bytes per sample.
    pub info: [f64; 4],
    /// `b` or `l`.
    pub endian: String,
    /// The frames outlet.
    pub frames: f64,
}

impl EmbeddedRead {
    /// The node arguments and body tokens that carry it on the [`SF_EMBEDDED`] box.
    fn encode(&self) -> (Vec<Arg>, Vec<String>) {
        let mut args: Vec<Arg> = self.info.iter().map(|v| Arg::Num(*v)).collect();
        args.push(Arg::Sym(self.endian.clone()));
        args.push(Arg::Num(self.frames));
        let mut body = vec![self.posts.len().to_string()];
        for (label, words) in &self.posts {
            body.push(label.clone());
            body.push(words.len().to_string());
            body.extend(words.iter().cloned());
        }
        (args, body)
    }

    /// The read an [`SF_EMBEDDED`] box carries (`None` for any other box).
    pub fn of(n: &Node) -> Option<EmbeddedRead> {
        if n.kind != NodeKind::Object || n.name != SF_EMBEDDED {
            return None;
        }
        let num = |i: usize| n.args.get(i).and_then(|a| a.as_num());
        let info = [num(0)?, num(1)?, num(2)?, num(3)?];
        let endian = match n.args.get(4) {
            Some(Arg::Sym(s)) => s.clone(),
            _ => return None,
        };
        let frames = num(5)?;
        let mut toks = n.body.iter();
        let count: usize = toks.next()?.parse().ok()?;
        let mut posts = Vec::with_capacity(count);
        for _ in 0..count {
            let label = toks.next()?.clone();
            let k: usize = toks.next()?.parse().ok()?;
            let words: Vec<String> = toks.by_ref().take(k).cloned().collect();
            if words.len() != k {
                return None;
            }
            posts.push((label, words));
        }
        Some(EmbeddedRead {
            posts,
            info,
            endian,
            frames,
        })
    }
}

/// The class a host-loaded `soundfiler` becomes ([`host_reads`]): a box of the run-time queue only, whose reads the
/// module makes through the host import `pdlang_host_load` during `pdlang_init` ([`HostRead`]).
pub const SF_HOST: &str = "__soundfiler_host";

/// One load-time read the host makes (docs/DESIGN-soundfiler.md section 2): the arguments of `pdlang_host_load`.
#[derive(Debug, Clone, PartialEq)]
pub struct HostRead {
    /// The soundfiler's canvas folder relative to the root patch's folder (`""` at the root).
    pub dir: String,
    /// The file name as Pd gets it after `$` expansion.
    pub file: String,
    /// `-skip n` (0 if absent).
    pub skip: u32,
    /// `-maxsize n` (`u32::MAX` if absent): the most frames a `-resize` read keeps.
    pub max_frames: u32,
    /// `-resize` (or `-maxsize`, or tables of different lengths, B8): the host allocates each table's points.
    pub resize: bool,
    /// The tables, in the order the message names them (channel `i` into table `i`).
    pub tables: Vec<String>,
}

impl HostRead {
    fn encode(reads: &[HostRead]) -> Vec<String> {
        let mut body = vec![reads.len().to_string()];
        for r in reads {
            body.push(r.dir.clone());
            body.push(r.file.clone());
            body.push(r.skip.to_string());
            body.push(r.max_frames.to_string());
            body.push(if r.resize { "1" } else { "0" }.to_string());
            body.push(r.tables.len().to_string());
            body.extend(r.tables.iter().cloned());
        }
        body
    }

    /// The reads an [`SF_HOST`] box makes, in the order the load cascade sends them (`None` for any other box).
    pub fn of(n: &Node) -> Option<Vec<HostRead>> {
        if n.kind != NodeKind::Object || n.name != SF_HOST {
            return None;
        }
        let mut t = n.body.iter();
        let count: usize = t.next()?.parse().ok()?;
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let dir = t.next()?.clone();
            let file = t.next()?.clone();
            let skip = t.next()?.parse().ok()?;
            let max_frames = t.next()?.parse().ok()?;
            let resize = t.next()? == "1";
            let k: usize = t.next()?.parse().ok()?;
            let tables: Vec<String> = t.by_ref().take(k).cloned().collect();
            if tables.len() != k {
                return None;
            }
            out.push(HostRead {
                dir,
                file,
                skip,
                max_frames,
                resize,
                tables,
            });
        }
        Some(out)
    }
}

/// Is table `name` one that a host-loaded `-resize` read of `patch` sizes (its length a run-time value the host sets
/// in `pdlang_init`, held in a length cell)?
pub(crate) fn host_resized(patch: &Patch, name: &str) -> bool {
    patch.nodes.iter().any(|x| {
        HostRead::of(x).is_some_and(|rs| {
            rs.iter()
                .any(|r| r.resize && r.tables.iter().any(|t| t == name))
        })
    })
}

// ---- the load cascade model ------------------------------------------------------------------------------------

/// One atom of a load-time message.
#[derive(Debug, Clone, PartialEq)]
enum A {
    F(f64),
    S(String),
}

/// A message: Pd's selector (`bang`, `float`, `symbol`, `list` or any other) and its arguments.
#[derive(Debug, Clone, PartialEq)]
struct M {
    sel: String,
    args: Vec<A>,
}

impl M {
    fn bang() -> M {
        M {
            sel: "bang".into(),
            args: Vec::new(),
        }
    }

    /// The message of a list of atoms (`binbuf_eval`'s rule): a leading float makes a float or a list, a leading
    /// symbol is the selector, nothing is a bang.
    fn of_atoms(mut atoms: Vec<A>) -> M {
        match atoms.first() {
            None => M::bang(),
            Some(A::F(_)) if atoms.len() == 1 => M {
                sel: "float".into(),
                args: atoms,
            },
            Some(A::F(_)) => M {
                sel: "list".into(),
                args: atoms,
            },
            Some(A::S(s)) => {
                let sel = s.clone();
                atoms.remove(0);
                M { sel, args: atoms }
            }
        }
    }

    /// The list a `pack` or `list` outlet sends.
    fn list(args: Vec<A>) -> M {
        M {
            sel: "list".into(),
            args,
        }
    }
}

/// What the model saw reach a `soundfiler` at load.
#[derive(Debug, Clone, PartialEq)]
enum Got {
    /// A message whose every atom is known.
    Read(Vec<A>),
    /// A message the model could not resolve (a `$` it does not know, a class it does not model upstream).
    Unknown,
}

/// The model of the load cascade: only the classes a read's name travels through, everything else stops a path.
struct Cascade<'a> {
    p: &'a Patch,
    out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    recv: HashMap<String, Vec<usize>>,
    pack: HashMap<usize, Vec<A>>,
    symbol: HashMap<usize, String>,
    got: HashMap<usize, Vec<Got>>,
    steps: usize,
}

/// The most deliveries the model makes (a loop at load is Pd's stack overflow; the model just stops).
const CASCADE_STEPS: usize = 100_000;
/// The deepest chain the model follows.
const CASCADE_DEPTH: usize = 500;

impl<'a> Cascade<'a> {
    fn new(p: &'a Patch) -> Cascade<'a> {
        let mut out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>> = HashMap::new();
        for e in &p.edges {
            out.entry((e.src_node.untyped(), e.src_outlet))
                .or_default()
                .push((e.dst_node.untyped(), e.dst_inlet));
        }
        let mut recv: HashMap<String, Vec<usize>> = HashMap::new();
        for n in &p.nodes {
            if n.kind == NodeKind::Object && matches!(n.name.as_str(), "r" | "receive") {
                if let Some(Arg::Sym(s)) = n.args.first() {
                    recv.entry(s.clone()).or_default().push(n.index.untyped());
                }
            }
        }
        Cascade {
            p,
            out,
            recv,
            pack: HashMap::new(),
            symbol: HashMap::new(),
            got: HashMap::new(),
            steps: 0,
        }
    }

    /// Send `m` out of `node`'s `outlet`: Pd's last-connected-first order is not modelled; each target in
    /// connection order (the read's value does not depend on it in the forms modelled).
    fn emit(&mut self, node: usize, outlet: OutletIdx, m: &M, depth: usize) {
        let targets = self.out.get(&(node, outlet)).cloned().unwrap_or_default();
        for (d, i) in targets {
            self.deliver(d, i, m, depth + 1);
        }
    }

    fn send(&mut self, name: &str, m: &M, depth: usize) {
        for r in self.recv.get(name).cloned().unwrap_or_default() {
            self.emit(r, OutletIdx::new(0), m, depth);
        }
    }

    /// The `soundfiler`s downstream of `node` (over connections): a path the model cannot follow past `node` marks
    /// them unresolved.
    fn unknown_downstream(&mut self, node: usize) {
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![node];
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            if x != node && is_soundfiler(self.p, x) {
                self.got.entry(x).or_default().push(Got::Unknown);
                continue;
            }
            for ((s, _), d) in &self.out {
                if *s == x {
                    stack.extend(d.iter().map(|(n, _)| *n));
                }
            }
        }
    }

    fn deliver(&mut self, node: usize, inlet: InletIdx, m: &M, depth: usize) {
        self.steps += 1;
        if self.steps > CASCADE_STEPS || depth > CASCADE_DEPTH {
            return;
        }
        let Some(n) = self.p.node(NodeId::from_untyped(node)) else {
            return;
        };
        let n = n.clone();
        if n.kind == NodeKind::Placeholder {
            if n.name == "msg" && inlet == InletIdx::new(0) {
                self.msg_box(&n, m, depth);
            }
            return;
        }
        match n.name.as_str() {
            "soundfiler" => {
                let mut atoms = vec![A::S(m.sel.clone())];
                atoms.extend(m.args.iter().cloned());
                self.got.entry(node).or_default().push(Got::Read(atoms));
            }
            "t" | "trigger" => {
                if inlet != InletIdx::new(0) {
                    return;
                }
                let casts: Vec<String> = if n.args.is_empty() {
                    vec!["b".into(), "b".into()]
                } else {
                    n.args
                        .iter()
                        .map(|a| match a {
                            Arg::Sym(s) => s.clone(),
                            Arg::Num(_) => String::new(),
                        })
                        .collect()
                };
                for (k, c) in casts.iter().enumerate().rev() {
                    let o = match c.chars().next() {
                        Some('b') => Some(M::bang()),
                        Some('a') => Some(m.clone()),
                        Some('f') => match (m.sel.as_str(), m.args.first()) {
                            ("float" | "list", Some(A::F(v))) => Some(M {
                                sel: "float".into(),
                                args: vec![A::F(*v)],
                            }),
                            _ => None,
                        },
                        Some('s') => match (m.sel.as_str(), m.args.first()) {
                            ("symbol", Some(A::S(s))) => Some(sym_msg(s)),
                            ("float" | "list" | "bang" | "symbol", _) => None,
                            (sel, _) => Some(sym_msg(sel)),
                        },
                        Some('l') => match m.sel.as_str() {
                            "list" | "float" => Some(M::list(m.args.clone())),
                            "bang" => Some(M::list(Vec::new())),
                            _ => None,
                        },
                        _ => None,
                    };
                    match o {
                        Some(o) => self.emit(node, OutletIdx::new(k), &o, depth),
                        None => self.unknown_downstream(node),
                    }
                }
            }
            "route" => {
                if inlet != InletIdx::new(0) {
                    return;
                }
                for (k, a) in n.args.iter().enumerate() {
                    let hit = match a {
                        Arg::Sym(s) => *s == m.sel,
                        Arg::Num(v) => {
                            matches!((m.sel.as_str(), m.args.first()), ("float" | "list", Some(A::F(x))) if x == v)
                        }
                    };
                    if hit {
                        let rest = match a {
                            Arg::Sym(_) => m.args.clone(),
                            Arg::Num(_) => m.args[1..].to_vec(),
                        };
                        let o = M::of_atoms(rest);
                        self.emit(node, OutletIdx::new(k), &o, depth);
                        return;
                    }
                }
                self.emit(node, OutletIdx::new(n.args.len().max(1)), m, depth);
            }
            "pack" => {
                let init: Vec<A> = if n.args.is_empty() {
                    vec![A::F(0.0), A::F(0.0)]
                } else {
                    n.args
                        .iter()
                        .map(|a| match a {
                            Arg::Num(v) => A::F(*v),
                            Arg::Sym(s) if s.starts_with('s') => A::S("symbol".into()),
                            Arg::Sym(_) => A::F(0.0),
                        })
                        .collect()
                };
                let slots = self.pack.entry(node).or_insert(init).clone();
                let mut slots = slots;
                let set = |slots: &mut Vec<A>, k: usize, m: &M| -> bool {
                    match (m.sel.as_str(), m.args.first()) {
                        ("float", Some(a @ A::F(_))) | ("symbol", Some(a @ A::S(_)))
                            if k < slots.len() =>
                        {
                            slots[k] = a.clone();
                            true
                        }
                        _ => false,
                    }
                };
                if inlet == InletIdx::new(0) {
                    let spread = |slots: &mut Vec<A>, atoms: &[A]| {
                        for (k, a) in atoms.iter().enumerate() {
                            if k < slots.len() {
                                slots[k] = a.clone();
                            }
                        }
                        true
                    };
                    let ok = match m.sel.as_str() {
                        "bang" => true,
                        "list" => spread(&mut slots, &m.args),
                        "float" | "symbol" => set(&mut slots, 0, m),
                        // `pack_anything`: the selector is the list's first atom.
                        sel => {
                            let mut atoms = vec![A::S(sel.to_string())];
                            atoms.extend(m.args.iter().cloned());
                            spread(&mut slots, &atoms)
                        }
                    };
                    if !ok {
                        self.unknown_downstream(node);
                        return;
                    }
                    self.pack.insert(node, slots.clone());
                    self.emit(node, OutletIdx::new(0), &M::list(slots), depth);
                } else if set(&mut slots, inlet.index(), m) {
                    self.pack.insert(node, slots);
                }
            }
            "symbol" => {
                let cur = self
                    .symbol
                    .get(&node)
                    .cloned()
                    .unwrap_or_else(|| match n.args.first() {
                        Some(Arg::Sym(s)) => s.clone(),
                        _ => String::new(),
                    });
                let new = match (m.sel.as_str(), m.args.first()) {
                    ("bang", _) => Some(cur),
                    ("symbol", Some(A::S(s))) => Some(s.clone()),
                    ("float" | "list" | "symbol", _) => None,
                    (sel, _) => Some(sel.to_string()),
                };
                match (inlet.index(), new) {
                    (0, Some(s)) => {
                        self.symbol.insert(node, s.clone());
                        self.emit(node, OutletIdx::new(0), &sym_msg(&s), depth);
                    }
                    (1, Some(s)) if m.sel != "bang" => {
                        self.symbol.insert(node, s);
                    }
                    (0, None) => self.unknown_downstream(node),
                    _ => {}
                }
            }
            "s" | "send" if inlet == InletIdx::new(0) => {
                if let Some(Arg::Sym(nm)) = n.args.first() {
                    let nm = nm.clone();
                    self.send(&nm, m, depth);
                }
            }
            "r" | "receive" => self.emit(node, OutletIdx::new(0), m, depth),
            _ => {}
        }
    }

    /// A message box: each local part with its `$N` from `m`'s arguments, in order; each `;` part sent to its
    /// receivers.
    fn msg_box(&mut self, n: &Node, m: &M, depth: usize) {
        let Some(split) = pd_msg_parts(n) else {
            self.unknown_downstream(n.index.untyped());
            return;
        };
        for part in &split.local {
            match subst(part, &m.args) {
                Some(atoms) => self.emit(
                    n.index.untyped(),
                    OutletIdx::new(0),
                    &M::of_atoms(atoms),
                    depth,
                ),
                None => self.unknown_downstream(n.index.untyped()),
            }
        }
        for (to, part) in &split.remote {
            match subst(part, &m.args) {
                Some(atoms) => self.send(to, &M::of_atoms(atoms), depth),
                // A remote message the model cannot resolve leaves each read behind its receivers unresolved.
                None => {
                    for r in self.recv.get(to).cloned().unwrap_or_default() {
                        self.unknown_downstream(r);
                    }
                }
            }
        }
    }
}

/// A message box's messages as Pd's `binbuf_eval` reads them (`src/m_binbuf.c`): the messages before the first `;`
/// go out of its outlet (`,` between them), and after each `;` the first atom names the receiver of the messages that
/// follow up to the next `;`. A box that starts with `;` sends nothing out of its outlet: hvcc's
/// [`split_msg`] reads its first remote part as the local one, Pd does not. `None` for a box the model does not read:
/// a `;` or `,` glued to another atom (a symbol atom `;`), or a receiver name holding a `$` or a backslash.
fn pd_msg_parts(n: &Node) -> Option<super::msg::MsgSplit> {
    let sep = |t: &String| t == "\\;" || t == "\\,";
    if n.body
        .iter()
        .any(|t| (t.contains(';') || t.contains(',')) && !sep(t))
    {
        return None;
    }
    let msgs = |g: &[String]| -> Vec<Vec<String>> {
        g.split(|t| t == "\\,")
            .filter(|m| !m.is_empty())
            .map(|m| m.to_vec())
            .collect()
    };
    let mut groups = n.body.split(|t| t == "\\;");
    let local = msgs(groups.next().unwrap_or(&[]));
    let mut remote = Vec::new();
    for g in groups {
        let Some((to, rest)) = g.split_first() else {
            continue;
        };
        if to.contains('$') || to.contains('\\') {
            return None;
        }
        for m in msgs(rest) {
            remote.push((to.clone(), m));
        }
    }
    Some(super::msg::MsgSplit { local, remote })
}

fn sym_msg(s: &str) -> M {
    M {
        sel: "symbol".into(),
        args: vec![A::S(s.to_string())],
    }
}

/// A message box part's tokens with `$N` replaced by argument N (`None` for a `$` the model does not resolve: `$0`,
/// a `$N` past the arguments, a `$` inside a word).
fn subst(toks: &[String], args: &[A]) -> Option<Vec<A>> {
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        let t = t.strip_prefix('\\').unwrap_or(t);
        if let Some(k) = t.strip_prefix('$') {
            let k: usize = k.parse().ok()?;
            out.push(args.get(k.checked_sub(1)?)?.clone());
            continue;
        }
        if t.contains('$') || t.contains('\\') {
            return None;
        }
        // Pd's float atom (`+5` and `inf` are symbols): the model runs in libpd / pdlang mode only.
        match pdlang_front::pdlex::pd_float_text(t) {
            Some(v) => out.push(A::F(v)),
            None => out.push(A::S(t.to_string())),
        }
    }
    Some(out)
}

fn is_soundfiler(p: &Patch, node: usize) -> bool {
    p.node(NodeId::from_untyped(node))
        .map(|n| n.kind == NodeKind::Object && n.name == "soundfiler")
        .unwrap_or(false)
}

/// What each `soundfiler` gets from the load cascade: every `loadbang` fires, a sub-patch's before the root's (Pd's
/// `canvas_loadbang` runs the sub-canvases first), and the model follows the messages.
fn load_reads(p: &Patch) -> HashMap<usize, Vec<Got>> {
    let mut c = Cascade::new(p);
    let mut lbs: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "loadbang")
        .map(|n| n.index.untyped())
        .collect();
    lbs.sort_by_key(|i| (*i < crate::pdparse::SUB_BASE, *i));
    for lb in lbs {
        c.emit(lb, OutletIdx::new(0), &M::bang(), 0);
    }
    c.got
}

// ---- the read --------------------------------------------------------------------------------------------------

/// A parsed `read` message (`soundfiler_read`'s flags, `src/d_soundfile.c:1264-1338`).
#[derive(Debug, Clone, PartialEq)]
struct ReadSpec {
    skip: u64,
    resize: bool,
    maxsize: u64,
    file: String,
    tables: Vec<String>,
}

fn atom_text(a: &A) -> String {
    match a {
        A::F(v) => format!("{}", v),
        A::S(s) => s.clone(),
    }
}

/// Parse a read, or the refusal of one pdlang does not embed (`write`, `-ascii`, `-raw`, a type flag pdlang does not
/// read, Pd's usage error).
fn parse_read(n: &Node, atoms: &[A]) -> Result<ReadSpec, Diag> {
    match atoms.first() {
        Some(A::S(s)) if s == "read" => {}
        Some(A::S(s)) if s == "write" => return Err(cerr(n, SF_WRITE_REFUSAL)),
        Some(a) => {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`soundfiler` has no method for `{}` (Pd: \"no method\"; only `read` is built)",
                    atom_text(a)
                ),
            )
            .code(Code::NoMethod))
        }
        None => return Err(cerr::<Diag>(n, SF_RUNTIME_REFUSAL).code(Code::Soundfiler)),
    }
    let usage = |why: &str| {
        cerr::<Diag>(
            n,
            &format!(
                "a `read` that Pd answers with its usage error ({}) is refused: Pd reads nothing, so the patch \
                 is a mistake",
                why
            ),
        ).code(Code::NoMethod)
    };
    let mut rest = &atoms[1..];
    let mut spec = ReadSpec {
        skip: 0,
        resize: false,
        maxsize: SFMAXFRAMES,
        file: String::new(),
        tables: Vec::new(),
    };
    while let Some(A::S(flag)) = rest.first() {
        let Some(f) = flag.strip_prefix('-') else {
            break;
        };
        match f {
            "skip" => match rest.get(1) {
                Some(A::F(v)) if *v >= 0.0 => {
                    spec.skip = *v as u64;
                    rest = &rest[2..];
                }
                _ => return Err(usage("`-skip` takes a frame count")),
            },
            "resize" => {
                spec.resize = true;
                rest = &rest[1..];
            }
            "maxsize" => match rest.get(1) {
                Some(A::F(v)) if *v >= 0.0 => {
                    spec.maxsize = if *v > SFMAXFRAMES as f64 {
                        SFMAXFRAMES
                    } else {
                        *v as u64
                    };
                    spec.resize = true;
                    rest = &rest[2..];
                }
                _ => return Err(usage("`-maxsize` takes a frame count")),
            },
            "ascii" | "raw" => {
                return Err(cerr(
                    n,
                    &format!(
                        "a `-{}` read is not built (only a sound file with a header is embedded)",
                        f
                    ),
                ))
            }
            "wave" | "aiff" => {
                // The type Pd would also find from the header: the decoder reads the header.
                rest = &rest[1..];
            }
            "caf" | "next" => {
                return Err(cerr(
                    n,
                    &format!(
                        "a `-{}` read is not built (CAF and NeXT files are not embedded)",
                        f
                    ),
                ))
            }
            _ => return Err(usage(&format!("the unknown flag `{}`", flag))),
        }
    }
    match rest.first() {
        Some(A::S(f)) => spec.file = f.clone(),
        _ => return Err(usage("no file name")),
    }
    rest = &rest[1..];
    if rest.len() > MAXSFCHANS {
        return Err(usage("more than 64 tables"));
    }
    for a in rest {
        match a {
            A::S(t) => spec.tables.push(t.clone()),
            A::F(_) => return Err(usage("a table name that is a number")),
        }
    }
    if spec.file.ends_with(".txt") {
        return Err(cerr(
            n,
            "a read of a `.txt` file (Pd's implicit `-ascii`) is not built (only a sound file with a header is \
             embedded)",
        ));
    }
    Ok(spec)
}

/// A table of the patch as the read sees it.
struct Table {
    /// Its index in `patch.arrays`.
    at: usize,
    points: Vec<f32>,
}

/// The `#X array` named `name`, with its points (Pd's array of its declared size, zeros past its `#A` data), or the
/// refusal.
fn find_table(p: &Patch, n: &Node, name: &str) -> Result<Table, Diag> {
    let other = p.nodes.iter().any(|t| {
        t.kind == NodeKind::Object
            && ((t.name == "table" && matches!(t.args.first(), Some(Arg::Sym(s)) if s == name))
                || (super::is_pd_array_box(t)
                    && matches!(t.args.first(), Some(Arg::Sym(s)) if s == "d" || s == "define")
                    && matches!(t.args.get(1), Some(Arg::Sym(s)) if s == name)))
    });
    let decls: Vec<usize> = p
        .arrays
        .iter()
        .enumerate()
        .filter(|(_, a)| a.name == name)
        .map(|(i, _)| i)
        .collect();
    if other || decls.len() > 1 {
        return Err(cerr(
            n,
            &format!(
                "embedding into table `{}` is not built (only a table that one `#X array` declares is filled)",
                name
            ),
        ));
    }
    let Some(&at) = decls.first() else {
        // B6: Pd posts "no such table" and reads nothing.
        return Err(cerr::<Diag>(
            n,
            &format!(
                "a `read` into `{}`, which is not a table of the patch, is refused (Pd posts \"no such table\" \
                 and reads nothing, so the patch is a mistake)",
                name
            ),
        )
        .code(Code::TableAccess));
    };
    let a = &p.arrays[at];
    let size = a
        .size
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v as f32 as i64)
        .ok_or_else(|| {
            cerr::<Diag>(
                n,
                &format!(
                    "table `{}`: the `#X array` size `{}` is not a number Pd sizes",
                    name, a.size
                ),
            )
            .code(Code::BadArgument)
        })?;
    let k = if size <= 0 { 100 } else { size as usize };
    let mut points = Vec::with_capacity(k);
    for t in a.values.iter().take(k) {
        let v = t.parse::<f64>().map(|v| v as f32).unwrap_or(0.0);
        points.push(v);
    }
    points.resize(k, 0.0);
    Ok(Table { at, points })
}

/// `soundfiler_read` from the opening of the file to `done:` (`src/d_soundfile.c:1355-1497`) on `tables` (the
/// read's tables, in order): the new table contents and the outputs. `file` is the decoded file or the text of
/// Pd's failed open (`object_sferror`).
fn pd_read(
    spec: &ReadSpec,
    tables: &mut [Vec<f32>],
    file: Result<&Decoded, String>,
) -> EmbeddedRead {
    let mut posts: Vec<(String, Vec<String>)> = Vec::new();
    let words = |s: &str| s.split(' ').map(|w| w.to_string()).collect::<Vec<_>>();
    let mut resize = spec.resize;
    let mut finalsize: u64 = 0;
    for t in tables.iter() {
        let v = t.len() as u64;
        if finalsize != 0 && finalsize != v && !resize {
            // B8. Pd also posts `arrays have different lengths, resizing...`, a console line with no label: a
            // `print` line always has one (`label: ...`), so the module does not post it.
            resize = true;
        }
        finalsize = v;
    }
    let failed = |posts: Vec<(String, Vec<String>)>| EmbeddedRead {
        posts,
        info: [0.0; 4],
        endian: "l".into(),
        frames: 0.0,
    };
    let d = match file {
        Ok(d) => d,
        Err(why) => {
            posts.push((
                "error".into(),
                words(&format!("[soundfiler] read: {}: {}", spec.file, why)),
            ));
            return failed(posts);
        }
    };
    let info = [
        d.sample_rate as f64,
        d.header_size as f64,
        d.channels as f64,
        d.bytes_per_sample as f64,
    ];
    let endian = if d.big_endian { "b" } else { "l" }.to_string();
    let mut framesinfile = d.frames;
    let done = |posts, frames: u64| EmbeddedRead {
        posts,
        info,
        endian: endian.clone(),
        frames: frames as f64,
    };
    if resize {
        if framesinfile > spec.maxsize {
            posts.push((
                "error".into(),
                words(&format!(
                    "[soundfiler] read: truncated to {} elements",
                    spec.maxsize
                )),
            ));
            framesinfile = spec.maxsize;
        }
        finalsize = framesinfile;
        for t in tables.iter_mut() {
            // `garray_resize_long` clamps to 1 point (`g_array.c:1330`); the points below the new size stay.
            t.resize(framesinfile.max(1) as usize, 0.0);
            if t.len() as u64 != framesinfile {
                posts.push(("error".into(), words("[soundfiler] read: resize failed")));
                return done(posts, 0);
            }
        }
    }
    if finalsize == 0 {
        finalsize = SFMAXFRAMES;
    }
    if finalsize > framesinfile {
        finalsize = framesinfile;
    }
    if tables.is_empty() {
        return done(posts, finalsize);
    }
    let held = d.data.first().map(|c| c.len() as u64).unwrap_or(0);
    let framesread = finalsize.min(held);
    let nch = d.channels as usize;
    for (i, t) in tables.iter_mut().enumerate() {
        if i < nch {
            let src = &d.data[i];
            for (j, p) in t.iter_mut().enumerate().take(framesread as usize) {
                *p = src[j];
            }
        }
    }
    if resize && framesread < finalsize {
        posts.push((
            "warning".into(),
            words(&format!(
                "soundfile {} header promised {} points but file was truncated to {}",
                spec.file, finalsize, framesread
            )),
        ));
    }
    for t in tables.iter_mut() {
        for p in t.iter_mut().skip(framesread as usize) {
            *p = 0.0;
        }
    }
    for t in tables.iter_mut().skip(nch) {
        t.iter_mut().for_each(|p| *p = 0.0);
    }
    done(posts, framesread)
}

/// The file a read's name `name` finds (the part this step builds): an absolute name itself, a relative one in
/// the root file's folder, then in each `-I` folder in order. `None`: no such file.
pub fn find_file(root_path: &str, include: &[String], name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    let root_dir = Path::new(root_path)
        .parent()
        .map(|d| d.to_path_buf())
        .unwrap_or_default();
    std::iter::once(root_dir)
        .chain(include.iter().map(PathBuf::from))
        .map(|d| d.join(name))
        .find(|f| f.is_file())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// The text of one `#A` value: the f32's exact decimal (its f64 value), so the table's parse gives the same float.
fn point_text(v: f32) -> String {
    format!("{}", v as f64)
}

/// Embed every `soundfiler read` the options select (module docs). Returns the refusal of a read pdlang does not
/// embed (section 5's list); each warning goes to [`warn::emit`]. Without embedding options, in hvcc mode and for a
/// patch with no `soundfiler`, the patch is unchanged.
pub fn embed_reads(
    patch: &mut Patch,
    root_path: &str,
    root_text: &str,
    include: &[String],
    e: &Embed,
) -> Result<(), Diag> {
    let mut used = vec![false; e.files.len()];
    let result = embed_reads_used(patch, root_path, root_text, include, e, &mut used);
    if result.is_ok() {
        for (f, u) in e.files.iter().zip(&used) {
            if !*u {
                warn::emit(Warning::new(
                    warn::UNUSED_EMBED_FILE,
                    None,
                    format!(
                        "--embed-file '{}' is not used: no load-time read names it",
                        f.display()
                    ),
                ));
            }
        }
    }
    result
}

fn embed_reads_used(
    patch: &mut Patch,
    root_path: &str,
    root_text: &str,
    include: &[String],
    e: &Embed,
    used: &mut [bool],
) -> Result<(), Diag> {
    if !e.active() || patch.compat.rules().host_rules() == HostRules::Hvcc {
        return Ok(());
    }
    let sfs: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "soundfiler")
        .map(|n| n.index.untyped())
        .collect();
    if sfs.is_empty() {
        return Ok(());
    }
    // A `soundfiler` of an abstraction: the loaded patch holds more of them than the root file's text names.
    let in_root = root_soundfilers(root_text);
    let reads = load_reads(patch);
    let mut embedded: Vec<usize> = Vec::new();
    for sf in sfs {
        let n = patch
            .node(NodeId::from_untyped(sf))
            .expect("soundfiler node")
            .clone();
        if sfs_len_exceeds(patch, in_root) {
            return Err(cerr(&n, SF_ABSTRACTION_REFUSAL));
        }
        let got = reads.get(&sf).cloned().unwrap_or_default();
        let atoms = match got.as_slice() {
            [] if e.all => return Err(cerr::<Diag>(&n, SF_RUNTIME_REFUSAL).code(Code::Soundfiler)),
            [] => continue,
            [Got::Read(a)] => a.clone(),
            [Got::Unknown] => {
                if e.all {
                    warn::emit(Warning::of(warn::SOUNDFILE_NOT_EMBEDDED, cerr::<Diag>(&n,
                            "the file name of this read is not a compile-time constant: it is not embedded",
                        ),
                    ));
                }
                continue;
            }
            _ => {
                return Err(cerr(
                    &n,
                    "more than one load-time message into one `soundfiler` is not built (one read is embedded)",
                ))
            }
        };
        let spec = parse_read(&n, &atoms)?;
        let found = find_file(root_path, include, &spec.file);
        let selected = match &found {
            Some(f) => {
                let hit = e.files.iter().position(|g| same_file(f, g));
                if let Some(k) = hit {
                    used[k] = true;
                }
                e.all || hit.is_some()
            }
            None => e.all,
        };
        if !selected {
            continue;
        }
        if let Some(src) = runtime_feeder(patch, sf) {
            let why = match patch.node(NodeId::from_untyped(src)) {
                Some(s) if s.index != NodeId::from_untyped(sf) => format!(
                    "{} (`{}`, node {}, may send it a message after load)",
                    SF_RUNTIME_REFUSAL, s.name, s.index
                ),
                _ => SF_RUNTIME_REFUSAL.to_string(),
            };
            return Err(cerr::<Diag>(&n, &why).code(Code::Soundfiler));
        }
        let mut tabs: Vec<Table> = Vec::new();
        for t in &spec.tables {
            tabs.push(find_table(patch, &n, t)?);
        }
        let bytes = match &found {
            Some(f) => Some(std::fs::read(f).map_err(|err| {
                cerr::<Diag>(&n, &format!("cannot read '{}': {}", f.display(), err))
            })?),
            None => None,
        };
        let decoded = match &bytes {
            Some(b) => match (e.decode)(b, spec.skip) {
                Ok(d) => Ok(d),
                Err(DecodeError::Header(t)) => Err(t.to_string()),
                Err(DecodeError::Unsupported(what)) => {
                    return Err(cerr(
                        &n,
                        &format!("'{}': {} is not embedded yet", spec.file, what),
                    ))
                }
            },
            None => Err("No such file or directory".to_string()),
        };
        match (&found, &decoded) {
            (None, _) => warn::emit(Warning::of(warn::SOUNDFILE_NOT_FOUND, cerr::<Diag>(&n,
                    &format!(
                        "no file '{}' in the patch's folder or the -I folders: the read fails at load as Pd's does",
                        spec.file
                    ),
                ),
            )),
            (Some(f), Err(why)) => warn::emit(Warning::of(warn::SOUNDFILE_NOT_FOUND, cerr::<Diag>(&n,
                    &format!("'{}' is no sound file Pd reads ({}): the read fails at load as Pd's does", f.display(), why),
                ),
            )),
            _ => {}
        }
        let mut points: Vec<Vec<f32>> = tabs.iter().map(|t| t.points.clone()).collect();
        let out = pd_read(&spec, &mut points, decoded.as_ref().map_err(|s| s.clone()));
        if let (Some(f), Ok(d)) = (&found, &decoded) {
            for (t, name) in points.iter().zip(&spec.tables) {
                warn::emit(Warning::of(warn::SOUNDFILE_EMBEDDED, cerr::<Diag>(&n,
                        &format!(
                            "embedding '{}' ({} frames, {} channels, {} bytes in the object) for table '{}'",
                            f.display(),
                            d.frames,
                            d.channels,
                            t.len() * 4,
                            name
                        ),
                    ),
                ));
            }
        }
        for (t, pts) in tabs.iter().zip(points) {
            if pts.len() as u64 > MAX_EMBED_POINTS {
                return Err(cerr::<Diag>(
                    &n,
                    &format!(
                        "table `{}`: {} points is more than the {} pdlang lowers",
                        patch.arrays[t.at].name,
                        pts.len(),
                        MAX_EMBED_POINTS
                    ),
                )
                .code(Code::BadArgument));
            }
            let a = &mut patch.arrays[t.at];
            a.size = pts.len().to_string();
            a.values = pts.into_iter().map(point_text).collect();
        }
        let (args, body) = out.encode();
        let node = patch
            .nodes
            .iter_mut()
            .find(|x| x.index == NodeId::from_untyped(sf))
            .expect("soundfiler node");
        node.name = SF_EMBEDDED.to_string();
        node.args = args;
        node.body = body;
        embedded.push(sf);
    }
    // A message box whose only targets are embedded soundfilers: its read is folded, it sends a bang.
    bang_feeders(patch, &embedded);
    Ok(())
}

/// The classes whose output starts at run time: the timing classes, the signal-to-control objects and the MIDI /
/// key inputs.
const RUNTIME_SOURCES: &[&str] = &[
    "metro",
    "del",
    "delay",
    "pipe",
    "timer",
    "realtime",
    "line",
    "snapshot~",
    "env~",
    "threshold~",
    "bang~",
    "notein",
    "ctlin",
    "bendin",
    "pgmin",
    "touchin",
    "polytouchin",
    "midiin",
    "sysexin",
    "key",
    "keyup",
    "keyname",
    "netreceive",
    "adc~",
];
/// The GUI classes and the position of their receive name: a click sends from one, which a device never does; the
/// host can send to it only through that name.
const GUI_RECEIVE_ARG: &[(&str, usize)] = &[
    ("bng", 5),
    ("tgl", 3),
    ("nbx", 7),
    ("hsl", 7),
    ("vsl", 7),
    ("hradio", 5),
    ("vradio", 5),
];

/// A box whose message may reach `sf` after load, walking back over connections and in-patch sends: a
/// run-time source ([`RUNTIME_SOURCES`]), a receive the host can send to (no in-patch sender), a GUI box with a
/// receive name or a GUI atom. A message box, GUI box or `loadbang` nothing feeds is a load-time or never-firing
/// source.
fn runtime_feeder(p: &Patch, sf: usize) -> Option<usize> {
    let mut senders: HashMap<String, Vec<usize>> = HashMap::new();
    for n in &p.nodes {
        if n.kind == NodeKind::Object && matches!(n.name.as_str(), "s" | "send") {
            if let Some(Arg::Sym(s)) = n.args.first() {
                senders
                    .entry(s.clone())
                    .or_default()
                    .push(n.index.untyped());
            }
        }
        if n.kind == NodeKind::Placeholder && n.name == "msg" {
            if let Some(split) =
                pd_msg_parts(n).or_else(|| super::msg::split_msg_in(p.compat, n).ok())
            {
                for (to, _) in split.remote {
                    senders.entry(to).or_default().push(n.index.untyped());
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![sf];
    while let Some(x) = stack.pop() {
        if !seen.insert(x) {
            continue;
        }
        let Some(n) = p.node(NodeId::from_untyped(x)) else {
            continue;
        };
        let c = n.name.as_str();
        if n.kind == NodeKind::Placeholder && matches!(c, "floatatom" | "symbolatom" | "listbox") {
            return Some(x);
        }
        if n.kind == NodeKind::Object {
            if RUNTIME_SOURCES.contains(&c) {
                return Some(x);
            }
            // A file dialog's output: never on a device (CLI.md `never-fires`).
            if matches!(c, "openpanel" | "savepanel") {
                continue;
            }
            if let Some((_, k)) = GUI_RECEIVE_ARG.iter().find(|(g, _)| *g == c) {
                // A receive name (`empty` is none): the host may send to it.
                if matches!(n.args.get(*k), Some(Arg::Sym(s)) if s != "empty") {
                    return Some(x);
                }
            }
            if matches!(c, "r" | "receive") {
                match n.args.first() {
                    Some(Arg::Sym(s)) => match senders.get(s) {
                        Some(v) => stack.extend(v.iter().copied()),
                        None => return Some(x),
                    },
                    _ => return Some(x),
                }
            }
        }
        stack.extend(
            p.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(x))
                .map(|e| e.src_node.untyped()),
        );
    }
    None
}

/// The refusal of a host-loaded read inside an abstraction instance (its `dir` argument is not built).
pub const SF_HOST_ABSTRACTION_REFUSAL: &str =
    "a host-loaded read inside an abstraction is not built (only a `soundfiler` of the root file or its \
     sub-patches passes the host its folder)";

/// Make every `soundfiler` that [`embed_reads`] left and whose load-time reads the cascade model resolves a host-loaded
/// one (docs/DESIGN-soundfiler.md sections 2 and 4): the box becomes [`SF_HOST`] with its [`HostRead`]s, and a message
/// box whose only targets are such soundfilers sends a bang (its symbols are folded into the reads). The run-time
/// queue then calls `pdlang_host_load` for each read during `pdlang_init`, and the box's outlets send the result in the
/// load cascade. A `soundfiler` the cascade sends nothing, or a message the model cannot resolve, keeps its box and
/// so its refusal. A second load-time `-resize` read of one table warns [`warn::SOUNDFILE_REREAD`]. hvcc mode and a
/// patch with no `soundfiler` are unchanged.
pub fn host_reads(patch: &mut Patch, root_text: &str) -> Result<(), Diag> {
    if patch.compat.rules().host_rules() == HostRules::Hvcc {
        return Ok(());
    }
    let sfs: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "soundfiler")
        .map(|n| n.index.untyped())
        .collect();
    if sfs.is_empty() {
        return Ok(());
    }
    let in_root = root_soundfilers(root_text);
    let reads = load_reads(patch);
    let mut hosted: Vec<usize> = Vec::new();
    let mut resized: HashMap<String, usize> = HashMap::new();
    for sf in sfs {
        let n = patch
            .node(NodeId::from_untyped(sf))
            .expect("soundfiler node")
            .clone();
        let got = reads.get(&sf).cloned().unwrap_or_default();
        let atoms: Vec<Vec<A>> = got
            .iter()
            .filter_map(|g| match g {
                Got::Read(a) => Some(a.clone()),
                Got::Unknown => None,
            })
            .collect();
        if atoms.is_empty() || atoms.len() != got.len() {
            continue;
        }
        if sfs_len_exceeds(patch, in_root) {
            return Err(cerr(&n, SF_HOST_ABSTRACTION_REFUSAL));
        }
        if let Some(src) = runtime_feeder(patch, sf) {
            let why = match patch.node(NodeId::from_untyped(src)) {
                Some(s) if s.index != NodeId::from_untyped(sf) => format!(
                    "{} (`{}`, node {}, may send it a message after load)",
                    SF_HOST_RUNTIME_REFUSAL, s.name, s.index
                ),
                _ => SF_HOST_RUNTIME_REFUSAL.to_string(),
            };
            return Err(cerr::<Diag>(&n, &why).code(Code::Soundfiler));
        }
        let mut list = Vec::with_capacity(atoms.len());
        for a in &atoms {
            let spec = parse_read(&n, a)?;
            let mut lens = Vec::with_capacity(spec.tables.len());
            for t in &spec.tables {
                lens.push(find_table(patch, &n, t)?.points.len());
            }
            // B8: tables of different lengths switch `-resize` on.
            let resize = spec.resize || lens.windows(2).any(|w| w[0] != w[1]);
            if resize {
                for t in &spec.tables {
                    let k = resized.entry(t.clone()).or_default();
                    *k += 1;
                    if *k == 2 {
                        warn::emit(Warning::of(warn::SOUNDFILE_REREAD, cerr::<Diag>(&n,
                                &format!(
                                    "table `{}` is read with `-resize` again at load: the host allocates its points \
                                     again, and the earlier buffer stays allocated until the host releases the ctx",
                                    t
                                ),
                            ),
                        ));
                    }
                }
            }
            list.push(HostRead {
                dir: String::new(),
                file: spec.file,
                skip: spec.skip.min(u32::MAX as u64) as u32,
                max_frames: spec.maxsize.min(u32::MAX as u64) as u32,
                resize,
                tables: spec.tables,
            });
        }
        let node = patch
            .nodes
            .iter_mut()
            .find(|x| x.index == NodeId::from_untyped(sf))
            .expect("soundfiler node");
        node.name = SF_HOST.to_string();
        node.args = Vec::new();
        node.body = HostRead::encode(&list);
        hosted.push(sf);
    }
    bang_feeders(patch, &hosted);
    Ok(())
}

/// The refusal of a host-loaded `soundfiler` that may get a message after load.
pub const SF_HOST_RUNTIME_REFUSAL: &str =
    "a `soundfiler read` at run time is not built (only a read the load cascade sends is loaded through the host, \
     during `pdlang_init`)";

/// The `soundfiler` boxes the root file's text creates.
fn root_soundfilers(root_text: &str) -> usize {
    root_text
        .split(';')
        .filter(|r| {
            let t: Vec<&str> = r.split_whitespace().collect();
            t.len() >= 5 && t[0] == "#X" && t[1] == "obj" && t[4] == "soundfiler"
        })
        .count()
}

/// A message box whose only targets are the soundfilers `done` (their reads were folded) sends a bang.
fn bang_feeders(patch: &mut Patch, done: &[usize]) {
    let feeders: Vec<usize> = patch
        .edges
        .iter()
        .filter(|ed| done.contains(&ed.dst_node.untyped()))
        .map(|ed| ed.src_node.untyped())
        .collect();
    for m in feeders {
        let only = patch
            .edges
            .iter()
            .filter(|ed| ed.src_node == NodeId::from_untyped(m))
            .all(|ed| done.contains(&ed.dst_node.untyped()));
        if let Some(node) = patch
            .nodes
            .iter_mut()
            .find(|x| x.index == NodeId::from_untyped(m))
        {
            if only && node.kind == NodeKind::Placeholder && node.name == "msg" {
                node.body = vec!["bang".to_string()];
            }
        }
    }
}

/// Does the loaded patch hold more `soundfiler`s than the root file names (one of them is an abstraction's)?
fn sfs_len_exceeds(p: &Patch, in_root: usize) -> bool {
    p.nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && (n.name == "soundfiler" || n.name == SF_EMBEDDED || n.name == SF_HOST)
        })
        .count()
        > in_root
}
