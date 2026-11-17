//! Read-only `text` on the libpd / pdlang mode run-time queue (docs/DESIGN-symbols.md section 2 "text", step S2
//! part 1; docs/DESIGN-control-runtime.md section 65). hvcc has no `text` (the class stays refused there).
//!
//! A `text define` whose contents no message writes is a constant: its `#A set ...` record (the `-k` contents, read
//! into the node's body by the front end; `text_define_set` / `binbuf_restore`, src/x_text.c and src/m_binbuf.c at
//! pure-data f009fd8d) or nothing. The contents are atoms (floats, symbols) with `;` / `,` ending lines; a line is
//! what `text_nthline` (x_text.c:229-248) finds: the atoms up to a terminator, the last unterminated run of atoms
//! one more line, two terminators in a row an empty line. A box naming the text reads it:
//!
//! * `text get` (`text_get_float`, x_text.c:813-857): a float `f` reads line `(int) f`. With a negative field
//!   number (`x_f1 < 0`, the default -1) the right outlet first sends 1 for a line ended by `,` and 0 otherwise,
//!   then the left outlet the whole line; a line past the end (or a negative one) sends 2 and an empty list. With a
//!   field number `x_f1 >= 0` it sends `x_f2` atoms (default 1) from field `x_f1`, nothing for a line past the end,
//!   and nothing (Pd posts) for a request past the line's end or a negative count. The field number and count are
//!   the creation arguments or Pd's float inlets 1 and 2 (`floatinlet_new`), held in two cells.
//! * `text size` (`text_size_bang` / `text_size_float`, x_text.c:1129-1160): a bang sends the number of lines, a
//!   float the number of atoms of line `(int) f`, -1 past the end.
//! * `text define` (x_text.c:2205-2229): `click` / `close` open and close the editor window, which libpd has not:
//!   nothing. A bang sends a pointer to the text: lowered only into `print`, which prints `(pointer)`
//!   (`print_pointer`, src/x_interface.c).
//!
//! The lines' shapes (the atom types of each) are fixed at compile time. A line read at a run-time number is a
//! lookup in rodata tables ([`super::super::QueuePlan::tables`]): every atom's value in one table (a float, or a
//! symbol's id, docs/DESIGN-symbols.md section 1), each line's first atom, length and terminator, and each line's
//! shape index; the reader dispatches on the shape index to one fixed-shape message per shape, its symbol atoms
//! [`QAtom::Id`]s. At most [`TEXT_SHAPE_CAP`] shapes per text and per reader. A line read at a constant number is
//! the constant message. The message Pd's `outlet_list` sends is pdlang's message of the same atoms: an empty
//! line a bang (`pd_defaultlist`), one float the float, one symbol `symbol x`, a list starting with a symbol
//! `list ...`.
//!
//! Every other use is refused by name: a writer (`text define`'s `clear`, `set`, `addline`, `sort`, `read`,
//! `write`; `text set` / `insert` / `delete` / `fromlist`; a send to the text's name), the pointer outlet into
//! anything but `print` and `-s` pointer clients, the name inlets, `text tolist` / `search` / `sequence` (part 2),
//! a client of no text or of a name two texts define, contents with `$` atoms, and every message Pd posts an error
//! for (a bang into `text get`, which has only a float method: `pd_defaultbang` -> `pd_defaultanything`'s "no
//! method for 'bang'", src/m_class.c:298-308). The one difference from Pd that remains: a field request past a line's end or a negative field count from
//! a run-time field inlet outputs nothing, as in Pd, but without Pd's error post (a constant request that can be
//! past the end of some line is refused).

use super::super::{
    cerr, x86_cvtt, Arg, BinOp, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, QE, QV,
};

#[cfg(test)]
#[path = "text_tests.rs"]
mod text_tests;

/// The most line shapes a text may have, and the most fixed-shape messages one reader dispatches over: above it the
/// text (or the reader) is refused (docs/DESIGN-symbols.md Q3).
pub(crate) const TEXT_SHAPE_CAP: usize = 64;

/// A `text` subcommand that writes the text (`text set` / `insert` / `delete` / `fromlist`).
pub(crate) const PD_TEXT_WRITER_BOX_REFUSAL: &str =
    "`text set`, `text insert`, `text delete` and `text fromlist` write a text at run time, which is not lowered \
     in libpd / pdlang mode (only a text no message writes is)";

/// `text tolist`, `text search`, `text sequence`: the next step.
pub(crate) const PD_TEXT_PART2_REFUSAL: &str =
    "`text tolist`, `text search` and `text sequence` are not lowered yet in libpd / pdlang mode";

/// A first argument of `text` that is no subcommand (Pd posts "unknown function" and makes no object).
pub(crate) const PD_TEXT_SUB_REFUSAL: &str =
    "a `text` subcommand vanilla Pd does not know (it posts \"unknown function\" and makes no object), or one \
     that is not lowered, is not lowered in libpd / pdlang mode";

/// A message that writes a `text define`'s contents.
pub(crate) const PD_TEXT_WRITER_REFUSAL: &str =
    "a `clear`, `set`, `addline`, `sort`, `read` or `write` into `text define` (it writes the text at run time, or \
     reads a file) is not lowered in libpd / pdlang mode";

/// The pointer `text define` outputs, or a pointer client.
pub(crate) const PD_TEXT_POINTER_REFUSAL: &str =
    "a pointer to a text (`text define`'s left outlet into anything but `print`, its `send`, a `-s` struct client) \
     is not lowered in libpd / pdlang mode";

/// A connection into a client's name inlet (its rightmost: `symbolinlet_new` re-targets it at run time).
pub(crate) const PD_TEXT_NAME_INLET_REFUSAL: &str =
    "a message into a `text` client's name inlet (its rightmost; it names another text at run time) is not \
     lowered in libpd / pdlang mode";

/// A client with no text name (`text_client_getbuf` finds no buffer: nothing happens until a name inlet sets one).
pub(crate) const PD_TEXT_NO_NAME_REFUSAL: &str =
    "a `text get` / `text size` with no text name (vanilla Pd's box then reads nothing until its name inlet names \
     one) is not lowered in libpd / pdlang mode";

/// A client naming no `text define` of the patch (Pd posts "text: couldn't find text buffer").
pub(crate) const PD_TEXT_NOT_FOUND_REFUSAL: &str =
    "a `text` client naming no `text define` of the patch (vanilla Pd posts \"couldn't find text buffer\") is not \
     lowered in libpd / pdlang mode";

/// Two `text define`s of one name (Pd posts "multiply defined" and reads the one `pd_findbyclass` finds).
pub(crate) const PD_TEXT_DUP_REFUSAL: &str =
    "two `text define`s of one name (vanilla Pd posts \"warning: multiply defined\") is not lowered in libpd / \
     pdlang mode";

/// A send to a `text define`'s name (it reaches the text, a writer or a message Pd posts for).
pub(crate) const PD_TEXT_SEND_REFUSAL: &str =
    "a `send` or a `;` message to a `text define`'s name (the message reaches the text) is not lowered in libpd / \
     pdlang mode";

/// Contents the read-only text does not hold: a `$` atom (`A_DOLLAR` / `A_DOLLSYM`), a non-finite number, an escape,
/// an `#A` record other than `set`.
pub(crate) const PD_TEXT_CONTENTS_REFUSAL: &str =
    "`text define` contents with a `$` atom, an `inf` / `nan`, a backslash escape or an unescaped `,`, or an `#A` \
     record other than `set`, are not lowered in libpd / pdlang mode";

/// More than [`TEXT_SHAPE_CAP`] shapes.
pub(crate) const PD_TEXT_SHAPE_CAP_REFUSAL: &str =
    "a text with more distinct line shapes (atom type sequences) than the cap (64), or a `text get` whose reads take \
     more shapes than it, is not lowered in libpd / pdlang mode";

/// A message Pd has no method for, or posts about, into a `text` box.
pub(crate) const PD_TEXT_MSG_REFUSAL: &str =
    "a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a \
     float, its field inlets a float, `text size` a bang or a float, `text define` only `click` / `close` here) is \
     not lowered in libpd / pdlang mode";

/// Creation arguments Pd posts about (an unknown flag, a field argument that is no number, an extra argument).
pub(crate) const PD_TEXT_ARGS_REFUSAL: &str =
    "`text` creation arguments vanilla Pd posts about (an unknown flag, a field number or count that is not a \
     number, an extra argument) are not lowered in libpd / pdlang mode";

/// A constant field request that some line read can be too short for, or a negative constant count (Pd posts).
pub(crate) const PD_TEXT_FIELD_REFUSAL: &str =
    "a constant `text get` field request past the end of a line it can read, or a negative field count (vanilla \
     Pd posts \"field request out of range\" / \"bad field count\"), is not lowered in libpd / pdlang mode";

/// A box of class `text`.
pub(crate) fn is_pd_text_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "text"
}

/// One atom of a read-only text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TxAtom {
    F(f32),
    S(String),
}

/// One line of a text: its atoms and whether a `,` ended it (`text get`'s right outlet: 1, else 0).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TxLine {
    pub(crate) atoms: Vec<TxAtom>,
    pub(crate) comma: bool,
}

impl TxLine {
    /// The atom types (true = a symbol).
    fn shape(&self) -> Vec<bool> {
        self.atoms
            .iter()
            .map(|a| matches!(a, TxAtom::S(_)))
            .collect()
    }
}

/// What a `text` box is (`text_new`, x_text.c:1836-1870).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TextBox {
    /// `text define` / `text d` / `text` with no subcommand: its name (none: unbound).
    Define(Option<String>),
    /// `text get NAME [f1 [f2]]`.
    Get { name: String, f1: f32, f2: f32 },
    /// `text size NAME`.
    Size(String),
}

/// The `text` box `n` (its subcommand and arguments), or why it is refused.
pub(crate) fn text_box(n: &Node) -> Result<TextBox, &'static str> {
    let a = &n.args;
    let (sub, rest): (&str, &[Arg]) = match a.first() {
        None | Some(Arg::Num(_)) => ("define", &a[..]),
        Some(Arg::Sym(s)) => (s.as_str(), &a[1..]),
    };
    match sub {
        "define" | "d" => {
            // `text_define_new`: `-k` (others post), then the name, then nothing (extra arguments post).
            let mut i = 0;
            while let Some(Arg::Sym(s)) = rest.get(i) {
                if !s.starts_with('-') {
                    break;
                }
                if s != "-k" {
                    return Err(PD_TEXT_ARGS_REFUSAL);
                }
                i += 1;
            }
            let name = match rest.get(i) {
                Some(Arg::Sym(s)) => {
                    i += 1;
                    Some(s.clone())
                }
                _ => None,
            };
            if rest.len() > i {
                return Err(PD_TEXT_ARGS_REFUSAL);
            }
            Ok(TextBox::Define(name))
        }
        "get" | "size" => {
            // `text_client_argparse`: `-s struct field` (a pointer client) or a name.
            let (name, rest) = match rest.first() {
                Some(Arg::Sym(s)) if s == "-s" => return Err(PD_TEXT_POINTER_REFUSAL),
                Some(Arg::Sym(s)) => (Some(s.clone()), &rest[1..]),
                _ => (None, rest),
            };
            let mut f = [-1.0f32, 1.0f32];
            let nf = if sub == "get" { 2 } else { 0 };
            if rest.len() > nf {
                return Err(PD_TEXT_ARGS_REFUSAL);
            }
            for (k, x) in rest.iter().enumerate() {
                match x {
                    Arg::Num(v) => f[k] = *v as f32,
                    Arg::Sym(_) => return Err(PD_TEXT_ARGS_REFUSAL),
                }
            }
            let name = name.ok_or(PD_TEXT_NO_NAME_REFUSAL)?;
            Ok(if sub == "get" {
                TextBox::Get {
                    name,
                    f1: f[0],
                    f2: f[1],
                }
            } else {
                TextBox::Size(name)
            })
        }
        "set" | "insert" | "delete" | "fromlist" => Err(PD_TEXT_WRITER_BOX_REFUSAL),
        "tolist" | "search" | "sequence" => Err(PD_TEXT_PART2_REFUSAL),
        _ => Err(PD_TEXT_SUB_REFUSAL),
    }
}

/// The lines of a `text define`'s contents: its `#A set ...` record's atoms (the node's body, `set` first), split
/// as `text_nthline` finds lines. `\;` / `\,` are the terminators (`binbuf_restore` turns the symbols `;` / `,`
/// into them).
pub(crate) fn text_lines(body: &[String]) -> Result<Vec<TxLine>, &'static str> {
    let atoms = match body.split_first() {
        None => return Ok(Vec::new()),
        Some((s, rest)) if s == "set" => rest,
        Some(_) => return Err(PD_TEXT_CONTENTS_REFUSAL),
    };
    let mut lines = Vec::new();
    let mut cur: Vec<TxAtom> = Vec::new();
    for t in atoms {
        match t.as_str() {
            "\\;" | "\\," => lines.push(TxLine {
                atoms: std::mem::take(&mut cur),
                comma: t == "\\,",
            }),
            _ if t.contains('$') || t.contains('\\') || t == "," || t == ";" => {
                return Err(PD_TEXT_CONTENTS_REFUSAL)
            }
            _ => match t.parse::<f64>() {
                Ok(v) if v.is_finite() => cur.push(TxAtom::F(v as f32)),
                Ok(_) => return Err(PD_TEXT_CONTENTS_REFUSAL),
                Err(_) => cur.push(TxAtom::S(t.clone())),
            },
        }
    }
    if !cur.is_empty() {
        lines.push(TxLine {
            atoms: cur,
            comma: false,
        });
    }
    Ok(lines)
}

/// The distinct shapes of `lines`, in order of first use, and each line's shape index.
fn line_shapes(lines: &[TxLine]) -> (Vec<Vec<bool>>, Vec<usize>) {
    let mut shapes: Vec<Vec<bool>> = Vec::new();
    let mut idx = Vec::with_capacity(lines.len());
    for l in lines {
        let s = l.shape();
        let k = match shapes.iter().position(|x| *x == s) {
            Some(k) => k,
            None => {
                shapes.push(s);
                shapes.len() - 1
            }
        };
        idx.push(k);
    }
    (shapes, idx)
}

/// A named `text define`: its name, box and lines.
type TextDef<'p> = (String, &'p Node, Vec<TxLine>);

/// The patch's `text define`s by name: each one's lines, or why it is refused.
fn text_defs(patch: &Patch) -> Result<Vec<TextDef<'_>>, (&Node, &'static str)> {
    let mut v: Vec<TextDef<'_>> = Vec::new();
    for n in patch.nodes.iter().filter(|n| is_pd_text_box(n)) {
        if let Ok(TextBox::Define(name)) = text_box(n) {
            let lines = text_lines(&n.body).map_err(|w| (n, w))?;
            if let Some(name) = name {
                if v.iter().any(|(m, _, _)| *m == name) {
                    return Err((n, PD_TEXT_DUP_REFUSAL));
                }
                v.push((name, n, lines));
            }
        }
    }
    Ok(v)
}

/// The lines of the text `name` defines in `patch`, or why a client of it is refused.
pub(crate) fn text_named(patch: &Patch, name: &str) -> Result<Vec<TxLine>, &'static str> {
    let defs = text_defs(patch).map_err(|(_, w)| w)?;
    defs.into_iter()
        .find(|(m, _, _)| m == name)
        .map(|(_, _, l)| l)
        .ok_or(PD_TEXT_NOT_FOUND_REFUSAL)
}

/// Does a message box send to `name` (a `;` target)?
fn msg_sends_to(n: &Node, name: &str) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body.windows(2).any(|w| w[0] == "\\;" && w[1] == name)
}

/// The first `text` box of a libpd / pdlang-mode patch that the run-time queue does not lower, and why (module doc).
pub(crate) fn pd_text_shape_refusal(patch: &Patch) -> Option<(&Node, String)> {
    let defs = match text_defs(patch) {
        Ok(d) => d,
        Err((n, w)) => return Some((n, w.to_string())),
    };
    for (name, n, lines) in &defs {
        if line_shapes(lines).0.len() > TEXT_SHAPE_CAP {
            return Some((n, PD_TEXT_SHAPE_CAP_REFUSAL.to_string()));
        }
        if let Some(s) = patch.nodes.iter().find(|s| {
            (s.kind == NodeKind::Object
                && matches!(s.name.as_str(), "s" | "send")
                && matches!(s.args.first(), Some(Arg::Sym(x)) if x == name))
                || msg_sends_to(s, name)
        }) {
            return Some((s, PD_TEXT_SEND_REFUSAL.to_string()));
        }
    }
    for n in patch.nodes.iter().filter(|n| is_pd_text_box(n)) {
        let b = match text_box(n) {
            Ok(b) => b,
            Err(w) => return Some((n, w.to_string())),
        };
        let name_inlet = match &b {
            TextBox::Define(_) => {
                // The pointer outlet: only into `print`.
                let bad = patch.edges.iter().any(|e| {
                    e.src_node == n.index
                        && e.src_outlet == 0
                        && patch
                            .node(e.dst_node)
                            .is_some_and(|d| !(d.kind == NodeKind::Object && d.name == "print"))
                });
                if bad {
                    return Some((n, PD_TEXT_POINTER_REFUSAL.to_string()));
                }
                continue;
            }
            TextBox::Get { .. } => 3,
            TextBox::Size(_) => 1,
        };
        let name = match &b {
            TextBox::Get { name, .. } | TextBox::Size(name) => name,
            TextBox::Define(_) => unreachable!(),
        };
        if !defs.iter().any(|(m, _, _)| m == name) {
            return Some((n, PD_TEXT_NOT_FOUND_REFUSAL.to_string()));
        }
        if patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == name_inlet)
        {
            return Some((n, PD_TEXT_NAME_INLET_REFUSAL.to_string()));
        }
    }
    None
}

/// The float of a float message (a float, `float x`, a one-float list), as Pd's float method / float inlet takes it.
fn text_float(msg: &[QAtom]) -> Option<QV> {
    match msg {
        [QAtom::F(v)] => Some(v.clone()),
        [QAtom::Sym(s), QAtom::F(v)] if s == "float" || s == "list" => Some(v.clone()),
        _ => None,
    }
}

/// The message Pd's `outlet_list` of `atoms` is (module doc).
fn list_msg(atoms: Vec<QAtom>) -> Vec<QAtom> {
    match atoms.first() {
        None => vec![QAtom::Bang],
        Some(QAtom::F(_)) => atoms,
        Some(_) if atoms.len() == 1 => {
            let mut m = vec![QAtom::Sym("symbol".into())];
            m.extend(atoms);
            m
        }
        Some(_) => {
            let mut m = vec![QAtom::Sym("list".into())];
            m.extend(atoms);
            m
        }
    }
}

/// The constant message of `atoms`.
fn const_msg(atoms: &[TxAtom]) -> Vec<QAtom> {
    list_msg(
        atoms
            .iter()
            .map(|a| match a {
                TxAtom::F(v) => QAtom::F(QV::K(*v)),
                TxAtom::S(s) => QAtom::Sym(s.clone()),
            })
            .collect(),
    )
}

/// The line `(int) f` of `nl` lines reads (`text_nthline`'s int `line`: x86's truncation), if in range.
fn line_of(f: f32, nl: usize) -> Option<usize> {
    let k = x86_cvtt(f);
    (k >= 0 && (k as usize) < nl).then_some(k as usize)
}

/// The flat rodata layout of a text: every line atom's value in line order, and each line's first atom.
struct Flat {
    vals: Vec<f32>,
    off: Vec<usize>,
}

impl<'a> QSim<'a> {
    /// A message into pd-mode `text` box `n` (module doc).
    pub(in crate::control) fn pd_text_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let b = text_box(n).map_err(|w| cerr(n, w))?;
        match b {
            TextBox::Define(_) => self.pd_text_define_q(node, n, inlet, msg, out, depth),
            TextBox::Size(name) => {
                let lines = text_named(self.p, &name).map_err(|w| cerr(n, w))?;
                self.pd_text_size_q(node, n, &name, &lines, inlet, msg, out, depth)
            }
            TextBox::Get { name, f1, f2 } => {
                let lines = text_named(self.p, &name).map_err(|w| cerr(n, w))?;
                self.pd_text_get_q(node, n, &name, &lines, (f1, f2), inlet, msg, out, depth)
            }
        }
    }

    /// `text define`'s methods (module doc).
    fn pd_text_define_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        if inlet != 0 {
            return Err(cerr(n, PD_TEXT_MSG_REFUSAL));
        }
        let sel = match msg {
            [QAtom::Bang] => "bang",
            [QAtom::Sym(s), ..] => s.as_str(),
            _ => return Err(cerr(n, PD_TEXT_MSG_REFUSAL)),
        };
        match (sel, msg.len()) {
            ("click" | "close", 1) => Ok(()),
            ("bang", 1) => {
                // `text_define_bang`: a pointer, which `print` prints as `(pointer)` (the static check admits no
                // other destination).
                let dsts = self.out.get(&(node, 0)).cloned().unwrap_or_default();
                for (d, _) in &dsts {
                    if self.node(*d)?.name != "print" {
                        return Err(cerr(n, PD_TEXT_POINTER_REFUSAL));
                    }
                }
                self.emit(node, 0, &[QAtom::Sym("(pointer)".into())], out, depth)
            }
            ("send" | "frompointer" | "topointer", _) => Err(cerr(n, PD_TEXT_POINTER_REFUSAL)),
            ("clear" | "set" | "addline" | "sort" | "read" | "write", _) => {
                Err(cerr(n, PD_TEXT_WRITER_REFUSAL))
            }
            _ => Err(cerr(n, PD_TEXT_MSG_REFUSAL)),
        }
    }

    /// A text's rodata table `what` (registered once per text name).
    fn text_table(&mut self, name: &str, what: &str, data: Vec<f32>) -> u32 {
        self.pd_array_table(format!("\0text\0{}\0{}", name, what), data)
    }

    /// The flat layout of `lines` (symbols interned).
    fn text_flat(&mut self, lines: &[TxLine]) -> Flat {
        let mut vals = Vec::new();
        let mut off = Vec::with_capacity(lines.len());
        for l in lines {
            off.push(vals.len());
            for a in &l.atoms {
                vals.push(match a {
                    TxAtom::F(v) => *v,
                    TxAtom::S(s) => self.syms.intern(s) as f32,
                });
            }
        }
        Flat { vals, off }
    }

    /// `if c { a } else { b }`, folded when `c` is a constant.
    fn text_if(
        &mut self,
        c: QV,
        out: &mut Vec<QStmt>,
        a: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), String>,
        b: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), String>,
    ) -> Result<(), String> {
        if let QV::K(x) = c {
            return if x != 0.0 { a(self, out) } else { b(self, out) };
        }
        let (mut ta, mut tb) = (Vec::new(), Vec::new());
        a(self, &mut ta)?;
        b(self, &mut tb)?;
        self.push(out, QStmt::If(QCond::NonZero(c), ta, tb))
    }

    /// 1 when `f` reads a line of `nl` (`(int) f` in `0 .. nl`: `f > -1 && f < nl`, false for NaN), else 0.
    fn text_in_range(
        &mut self,
        n: &Node,
        f: &QV,
        nl: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, String> {
        if let QV::K(x) = f {
            return Ok(QV::K(if line_of(*x, nl).is_some() { 1.0 } else { 0.0 }));
        }
        if nl == 0 {
            return Ok(QV::K(0.0));
        }
        let g = self.bin(n, out, BinOp::Gt, f.clone(), QV::K(-1.0))?;
        let h = self.bin(n, out, BinOp::Lt, f.clone(), QV::K(nl as f32))?;
        self.bin(n, out, BinOp::Mul, g, h)
    }

    /// The line number `(int) f` of a float [`Self::text_in_range`] admitted.
    fn text_line_ix(&mut self, f: &QV, nl: usize, out: &mut Vec<QStmt>) -> Result<QV, String> {
        match f {
            QV::K(x) => Ok(QV::K(line_of(*x, nl).unwrap_or(0) as f32)),
            _ => self.let_(out, QE::PdIdx(nl as u32, f.clone())),
        }
    }

    /// `text size` (module doc).
    #[allow(clippy::too_many_arguments)]
    fn pd_text_size_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        lines: &[TxLine],
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let nl = lines.len();
        let bang = matches!(msg, [QAtom::Bang])
            || matches!(msg, [QAtom::Sym(s)] if s == "bang" || s == "list");
        if inlet != 0 {
            return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
        }
        if bang {
            return self.emit(node, 0, &[QAtom::F(QV::K(nl as f32))], out, depth);
        }
        let f = text_float(msg).ok_or_else(|| cerr(n, PD_TEXT_MSG_REFUSAL))?;
        if let QV::K(x) = f {
            let v = line_of(x, nl).map_or(-1.0, |k| lines[k].atoms.len() as f32);
            return self.emit(node, 0, &[QAtom::F(QV::K(v))], out, depth);
        }
        if nl == 0 {
            return self.emit(node, 0, &[QAtom::F(QV::K(-1.0))], out, depth);
        }
        let ok = self.text_in_range(n, &f, nl, out)?;
        let lens: Vec<f32> = lines.iter().map(|l| l.atoms.len() as f32).collect();
        self.text_if(
            ok,
            out,
            |s, o| {
                let l = s.text_line_ix(&f, nl, o)?;
                let t = s.text_table(name, "len", lens);
                let v = s.let_(o, QE::TabRead(t, l))?;
                s.emit(node, 0, &[QAtom::F(v)], o, depth)
            },
            |s, o| s.emit(node, 0, &[QAtom::F(QV::K(-1.0))], o, depth),
        )
    }

    /// `text get`'s field number / count cells (Pd's `x_f1`, `x_f2`; the creation values at start), when a field
    /// inlet is connected.
    fn text_get_cells(&mut self, node: usize, f1: f32, f2: f32) -> u32 {
        if let Some(c) = self.text_cells.get(&node) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.extend_from_slice(&[f1, f2]);
        self.text_cells.insert(node, c);
        c
    }

    /// `text get` (module doc).
    #[allow(clippy::too_many_arguments)]
    fn pd_text_get_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        lines: &[TxLine],
        (f1, f2): (f32, f32),
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let fed = |k: usize| {
            self.p
                .edges
                .iter()
                .any(|e| e.dst_node == node && e.dst_inlet == k)
        };
        let dynf = fed(1) || fed(2);
        let f = text_float(msg).ok_or_else(|| cerr(n, PD_TEXT_MSG_REFUSAL))?;
        match inlet {
            0 => {}
            1 | 2 => {
                let c = self.text_get_cells(node, f1, f2);
                return self.push(out, QStmt::Store(c + inlet as u32 - 1, f));
            }
            _ => return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL)),
        }
        let (v1, v2) = if dynf {
            let c = self.text_get_cells(node, f1, f2);
            let a = self.let_(out, QE::Load(c))?;
            let b = self.let_(out, QE::Load(c + 1))?;
            (a, b)
        } else {
            (QV::K(f1), QV::K(f2))
        };
        if let (QV::K(a), QV::K(b)) = (&v1, &v2) {
            if *a >= 0.0 {
                self.text_field_check(n, lines, &f, x86_cvtt(*a), x86_cvtt(*b))?;
            }
        }
        let nl = lines.len();
        let ok = self.text_in_range(n, &f, nl, out)?;
        let whole = self.bin(n, out, BinOp::Lt, v1.clone(), QV::K(0.0))?;
        let w2 = whole.clone();
        self.text_if(
            ok,
            out,
            |s, o| {
                let l = s.text_line_ix(&f, nl, o)?;
                s.text_if(
                    w2,
                    o,
                    |s, o| s.text_whole_line(node, name, lines, &l, o, depth),
                    |s, o| s.text_fields(node, n, name, lines, &l, &v1, &v2, o, depth),
                )
            },
            |s, o| {
                // A line past the end: with a whole-line request, 2 and an empty list; else nothing.
                s.text_if(
                    whole,
                    o,
                    |s, o| {
                        s.emit(node, 1, &[QAtom::F(QV::K(2.0))], o, depth)?;
                        s.emit(node, 0, &[QAtom::Bang], o, depth)
                    },
                    |_, _| Ok(()),
                )
            },
        )
    }

    /// Refuse a constant field request (`sf`, `nf`, ints) Pd would post for on some line `f` can read.
    fn text_field_check(
        &self,
        n: &Node,
        lines: &[TxLine],
        f: &QV,
        sf: i32,
        nf: i32,
    ) -> Result<(), String> {
        let bad = |l: &TxLine| nf < 0 || sf as i64 + nf as i64 > l.atoms.len() as i64;
        let any = match f {
            QV::K(x) => line_of(*x, lines.len()).is_some_and(|k| bad(&lines[k])),
            _ => lines.iter().any(bad),
        };
        if any {
            return Err(cerr(n, PD_TEXT_FIELD_REFUSAL));
        }
        Ok(())
    }

    /// The whole line `l`: its terminator on the right outlet, then the line on the left.
    fn text_whole_line(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        l: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        if let QV::K(k) = l {
            let line = &lines[*k as usize];
            let c = if line.comma { 1.0 } else { 0.0 };
            self.emit(node, 1, &[QAtom::F(QV::K(c))], out, depth)?;
            return self.emit(node, 0, &const_msg(&line.atoms), out, depth);
        }
        let terms: Vec<f32> = lines
            .iter()
            .map(|x| if x.comma { 1.0 } else { 0.0 })
            .collect();
        let t = if terms.iter().all(|x| *x == terms[0]) {
            QV::K(terms[0])
        } else {
            let tt = self.text_table(name, "term", terms);
            self.let_(out, QE::TabRead(tt, l.clone()))?
        };
        self.emit(node, 1, &[QAtom::F(t)], out, depth)?;
        let (shapes, idx) = line_shapes(lines);
        let sel: Vec<f32> = idx.iter().map(|k| *k as f32).collect();
        self.text_dispatch(node, name, lines, "shape", &shapes, sel, l, l, out, depth)
    }

    /// `nf` fields of line `l` from field `sf` (`v1`, `v2`: Pd's `x_f1 >= 0`, `x_f2`).
    #[allow(clippy::too_many_arguments)]
    fn text_fields(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        lines: &[TxLine],
        l: &QV,
        v1: &QV,
        v2: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let maxlen = lines.iter().map(|x| x.atoms.len()).max().unwrap_or(0);
        // `startfield` / `nfield` as ints, clamped above to `maxlen + 1` (past every line, so a clamped request
        // stays out of range); a negative count reads nothing.
        let top = (maxlen + 2) as u32;
        let int_of = |s: &mut Self, v: &QV, o: &mut Vec<QStmt>| -> Result<QV, String> {
            match v {
                QV::K(x) => Ok(QV::K(x86_cvtt(*x).clamp(0, top as i32 - 1) as f32)),
                _ => s.let_(o, QE::PdIdx(top, v.clone())),
            }
        };
        let pos_n = self.bin(n, out, BinOp::Gt, v2.clone(), QV::K(-1.0))?;
        let (v1, v2) = (v1.clone(), v2.clone());
        self.text_if(
            pos_n,
            out,
            |s, o| {
                let sf = int_of(s, &v1, o)?;
                let nf = int_of(s, &v2, o)?;
                let len = match l {
                    QV::K(k) => QV::K(lines[*k as usize].atoms.len() as f32),
                    _ => {
                        let lens: Vec<f32> = lines.iter().map(|x| x.atoms.len() as f32).collect();
                        let t = s.text_table(name, "len", lens);
                        s.let_(o, QE::TabRead(t, l.clone()))?
                    }
                };
                let end = s.bin(n, o, BinOp::Add, sf.clone(), nf.clone())?;
                let fits = s.bin(n, o, BinOp::Lte, end, len)?;
                s.text_if(
                    fits,
                    o,
                    |s, o| s.text_window(node, n, name, lines, l, &sf, &nf, maxlen, o, depth),
                    |_, _| Ok(()),
                )
            },
            |_, _| Ok(()),
        )
    }

    /// The `nf` atoms of line `l` from field `sf` (the request fits the line).
    #[allow(clippy::too_many_arguments)]
    fn text_window(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        lines: &[TxLine],
        l: &QV,
        sf: &QV,
        nf: &QV,
        maxlen: usize,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        if let (QV::K(k), QV::K(a), QV::K(b)) = (l, sf, nf) {
            let (a, b) = (*a as usize, *b as usize);
            let m = const_msg(&lines[*k as usize].atoms[a..a + b]);
            return self.emit(node, 0, &m, out, depth);
        }
        let flat = self.text_flat(lines);
        let base = match l {
            QV::K(k) => QV::K(flat.off[*k as usize] as f32),
            _ => {
                let offs: Vec<f32> = flat.off.iter().map(|x| *x as f32).collect();
                let t = self.text_table(name, "off", offs);
                self.let_(out, QE::TabRead(t, l.clone()))?
            }
        };
        let pos = self.bin(n, out, BinOp::Add, base, sf.clone())?;
        let counts: Vec<usize> = match nf {
            QV::K(b) => vec![*b as usize],
            _ => (0..=maxlen).collect(),
        };
        // One window table per count: the shape index of the `k` atoms from each flat position (0 where they do
        // not fit in the position's line, which no fitting request reads).
        let mut cases: Vec<(usize, Vec<Vec<bool>>, Vec<f32>)> = Vec::new();
        let mut total = 0;
        for &k in &counts {
            let mut shapes: Vec<Vec<bool>> = Vec::new();
            let mut sel = vec![0.0f32; flat.vals.len() + 1];
            for (li, line) in lines.iter().enumerate() {
                let sh = line.shape();
                for s0 in 0..=line.atoms.len() {
                    if s0 + k > line.atoms.len() {
                        break;
                    }
                    let w = sh[s0..s0 + k].to_vec();
                    let j = match shapes.iter().position(|x| *x == w) {
                        Some(j) => j,
                        None => {
                            shapes.push(w);
                            shapes.len() - 1
                        }
                    };
                    sel[flat.off[li] + s0] = j as f32;
                }
            }
            total += shapes.len();
            cases.push((k, shapes, sel));
        }
        if total > TEXT_SHAPE_CAP {
            return Err(cerr(n, PD_TEXT_SHAPE_CAP_REFUSAL));
        }
        self.text_count_chain(node, name, lines, nf, &pos, cases, out, depth)
    }

    /// The window dispatch for each count of `cases` (a chain on the run-time count `nf`, the last case its else).
    #[allow(clippy::too_many_arguments)]
    fn text_count_chain(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        nf: &QV,
        pos: &QV,
        mut cases: Vec<(usize, Vec<Vec<bool>>, Vec<f32>)>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let (k, shapes, sel) = cases.remove(0);
        let what = format!("win{}", k);
        if cases.is_empty() || matches!(nf, QV::K(_)) {
            return self
                .text_dispatch(node, name, lines, &what, &shapes, sel, pos, pos, out, depth);
        }
        let mut a = Vec::new();
        self.text_dispatch(
            node, name, lines, &what, &shapes, sel, pos, pos, &mut a, depth,
        )?;
        let mut b = Vec::new();
        self.text_count_chain(node, name, lines, nf, pos, cases, &mut b, depth)?;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(nf.clone(), (k as f32).to_bits()), a, b),
        )
    }

    /// The message of the atoms from flat position `base` with one of `shapes`, chosen by the index table `sel`
    /// (registered as `what`) at `at`; one shape needs no table.
    #[allow(clippy::too_many_arguments)]
    fn text_dispatch(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        what: &str,
        shapes: &[Vec<bool>],
        sel: Vec<f32>,
        at: &QV,
        base: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        if shapes.len() > TEXT_SHAPE_CAP {
            let n = self.node(node)?;
            return Err(cerr(n, PD_TEXT_SHAPE_CAP_REFUSAL));
        }
        // A whole-line read indexes the line table (`at` = the line), a window the flat atoms (`at` = `base`).
        let base = if what == "shape" {
            let flat = self.text_flat(lines);
            if shapes.iter().all(|s| s.is_empty()) {
                QV::K(0.0)
            } else {
                let offs: Vec<f32> = flat.off.iter().map(|x| *x as f32).collect();
                let t = self.text_table(name, "off", offs);
                self.let_(out, QE::TabRead(t, base.clone()))?
            }
        } else {
            base.clone()
        };
        let s = if shapes.len() > 1 {
            let t = self.text_table(name, what, sel);
            Some(self.let_(out, QE::TabRead(t, at.clone()))?)
        } else {
            None
        };
        let mut chain: Vec<QStmt> = Vec::new();
        for (i, sh) in shapes.iter().enumerate().rev() {
            let mut a = Vec::new();
            self.text_shape_msg(node, name, lines, sh, &base, &mut a, depth)?;
            chain = match (&s, i + 1 == shapes.len()) {
                (_, true) => a,
                (Some(sv), false) => {
                    self.nstmt += 1;
                    vec![QStmt::If(
                        QCond::BitsEq(sv.clone(), (i as f32).to_bits()),
                        a,
                        chain,
                    )]
                }
                (None, false) => unreachable!("one shape has no dispatch"),
            };
        }
        for st in chain {
            self.push(out, st)?;
        }
        Ok(())
    }

    /// The message of shape `sh` whose atoms are the flat values from `base`.
    #[allow(clippy::too_many_arguments)]
    fn text_shape_msg(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        sh: &[bool],
        base: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let mut atoms = Vec::with_capacity(sh.len());
        if !sh.is_empty() {
            let flat = self.text_flat(lines);
            let t = self.text_table(name, "vals", flat.vals);
            let n = self.node(node)?;
            for (j, is_sym) in sh.iter().enumerate() {
                let ix = if j == 0 {
                    base.clone()
                } else {
                    self.bin(n, out, BinOp::Add, base.clone(), QV::K(j as f32))?
                };
                let v = self.let_(out, QE::TabRead(t, ix))?;
                atoms.push(if *is_sym { QAtom::Id(v) } else { QAtom::F(v) });
            }
        }
        self.emit(node, 0, &list_msg(atoms), out, depth)
    }
}
