//! libpd / pdlang mode: message-box dollar symbols (Pd's `A_DOLLSYM`: a symbol holding `$N` among other text, e.g.
//! `$1-tbl`, `pre$2`, `$1-$2`), realised from the incoming message as Pd's `binbuf_realizedollsym` does
//! (`src/m_binbuf.c` ~493-583 at f009fd8d), as a message argument and as a `;` part's destination.
//!
//! A destination is a name only the message gives, so [`super::desugar`]'s `lower_pd_sends` wires the part's box to one
//! `[s NAME]` per name of the patch the symbol can realise to ([`pd_dollsym_candidates`]: a receive or a table whose
//! name matches it, each `$N` standing for any text) and marks the box with the symbol ([`pd_dollsym_dest`]); the
//! static schedule's simulation realises it each time the box fires and delivers the message to the one send of that
//! name (`Sim`'s message box). Every analysis that follows sends by name sees the candidates, a superset of where the
//! message goes. The run-time queue refuses such a box ([`DOLLSYM_DEST_QUEUE_REFUSAL`]).

use super::symvals::makefilename::{int_span, needs_escape, MkKind, MKFN_SET_CAP};
use super::{
    cerr, is_recv_obj, Arg, BinOp, MAtom, Node, NodeKind, Patch, QAtom, QSim, QStmt, QE, QV,
};
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::{restore_raw, Restored};

/// The run-time queue's refusal of a message box whose `;` destination is a dollar symbol (its name is known only
/// when the message arrives; the static schedule realises it).
pub(crate) const DOLLSYM_DEST_QUEUE_REFUSAL: &str =
    "a `;` message whose destination is a dollar symbol (`$1-NAME`) is not supported on the run-time queue (only the \
     static loadbang schedule realises it)";

/// `strtol(s, &end, 10)` as `binbuf_expanddollsym` calls it on the text after a `$`: leading white space, an optional
/// sign, then digits. Returns the value (`None` past an `i64`) and the bytes taken; 0 bytes when no digit follows.
fn strtol_dec(b: &[u8]) -> (Option<i64>, usize) {
    let mut i = 0;
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let neg = i < b.len() && b[i] == b'-';
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let start = i;
    let mut v: Option<i64> = Some(0);
    while i < b.len() && b[i].is_ascii_digit() {
        v = v
            .and_then(|x| x.checked_mul(10))
            .and_then(|x| x.checked_add((b[i] - b'0') as i64));
        i += 1;
    }
    if i == start {
        return (Some(0), 0);
    }
    (v.map(|x| if neg { -x } else { x }), i)
}

/// One piece of a dollar symbol: literal text, or a `$N` reference (the `N` strtol reads; `None` past an `i64`).
#[derive(Debug, PartialEq)]
enum Piece {
    Text(Vec<u8>),
    Arg(Option<i64>),
}

/// The pieces of `s` as `binbuf_realizedollsym` walks it: the text before the first `$`, then per `$` either a
/// reference (digits follow) or a literal `$` (none do), then the text up to the next `$`.
fn pieces(s: &str) -> Vec<Piece> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let Some(first) = b.iter().position(|&c| c == b'$') else {
        return vec![Piece::Text(b.to_vec())];
    };
    out.push(Piece::Text(b[..first].to_vec()));
    let mut i = first + 1;
    loop {
        let (v, used) = strtol_dec(&b[i..]);
        if used == 0 {
            out.push(Piece::Text(b"$".to_vec()));
        } else {
            out.push(Piece::Arg(v));
        }
        i += used;
        match b[i..].iter().position(|&c| c == b'$') {
            Some(p) => {
                out.push(Piece::Text(b[i..i + p].to_vec()));
                i += p + 1;
            }
            None => {
                out.push(Piece::Text(b[i..].to_vec()));
                return out;
            }
        }
    }
}

/// The text Pd writes for an argument atom in a dollar symbol (`binbuf_expanddollsym`): a symbol its name, a float
/// `atom_string`'s `%g` (`src/m_atom.c`). `None` for a bang: Pd's message box gets no argument then (`message_bang`
/// evaluates the box with none).
fn atom_text(a: &MAtom) -> Option<String> {
    match a {
        MAtom::F(v) => Some(super::symvals::makefilename::g_text(*v)),
        MAtom::Sym(s) => Some(s.clone()),
        MAtom::Stop => Some("stop".to_string()),
        MAtom::Bang => None,
    }
}

/// Pd's `binbuf_realizedollsym(s, ac, av, 0)`: `s` with each `$N` replaced by argument N's text ([`atom_text`]), a `$`
/// that no digit follows kept. `Err(N)` for the first `$N` out of range (N < 1 or past `args`; Pd returns no symbol
/// then), a bang argument, or `$0` (a message box's `$0` is 0, which [`pd_dollsym`] has already written in its place).
pub fn pd_realize_dollsym(s: &str, args: &[MAtom]) -> Result<String, i64> {
    let mut out: Vec<u8> = Vec::new();
    for p in pieces(s) {
        match p {
            Piece::Text(t) => out.extend(t),
            Piece::Arg(v) => {
                let k = v.unwrap_or(i64::MAX);
                if k < 1 || k as u64 > args.len() as u64 {
                    return Err(k);
                }
                out.extend(atom_text(&args[(k - 1) as usize]).ok_or(k)?.into_bytes());
            }
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// The atom a realised dollar symbol is, as the message-box parse reads the same text (`bang` and `stop` are
/// [`MAtom::Bang`] / [`MAtom::Stop`]; every other text, a number's included, stays a symbol, as Pd's `gensym` keeps it).
pub fn dollsym_atom(text: String) -> MAtom {
    match text.as_str() {
        "bang" => MAtom::Bang,
        "stop" => MAtom::Stop,
        _ => MAtom::Sym(text),
    }
}

/// The dollar symbol a raw message-box token is (`\$1-tbl` is `$1-tbl`): Pd's `A_DOLLSYM`, `pdlex::restore_raw`'s
/// [`Restored::DollSym`], with each `$0` reference already realised ([`zero_dollar0`]: `\$0-\$1` is `0-$1`). `None`
/// for any other token: a whole `$N` (an `A_DOLLAR`) and a plain symbol.
pub(crate) fn pd_dollsym(t: &str) -> Option<String> {
    match restore_raw(t)? {
        Restored::DollSym(s) => Some(zero_dollar0(&s).0),
        _ => None,
    }
}

/// Dollar symbol `s` with each `$0` reference (a `$` whose digits `strtol` reads as 0: `$0`, `$00`) replaced by `0`,
/// the value a message box's `$0` takes in Pd (`binbuf_realizedollsym`'s `dollarnull` is `canvas_getdollarzero()`,
/// `src/m_binbuf.c` ~539, which is 0 when no canvas is current, as none is when a message box fires: `src/g_canvas.c`
/// ~273-280); every other byte is kept. Also returns whether `s` holds a `$N` reference with N other than 0.
fn zero_dollar0(s: &str) -> (String, bool) {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut other = false;
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'$' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        let (v, used) = strtol_dec(&b[i + 1..]);
        if used > 0 && v == Some(0) {
            out.push(b'0');
        } else {
            other |= used > 0;
            out.extend(&b[i..i + 1 + used]);
        }
        i += 1 + used;
    }
    (String::from_utf8_lossy(&out).into_owned(), other)
}

/// libpd / pdlang mode: the raw message-box token that stands for raw token `t` once its `$0` is realised, when that
/// is a constant: a whole `$0` (`\$0`, Pd's `A_DOLLAR` 0, which `binbuf_eval` sets to `canvas_getdollarzero()`, 0
/// when a message box fires: `src/m_binbuf.c` ~724-726) is `0`, and a dollar symbol whose only references are `$0`
/// (`\$0-x`, `pre\$0`) is the plain symbol with `0` in their place (`0-x`, `pre0`). `None` for every other token, and
/// for such a symbol whose text the parse would not read back as that symbol (a number, `0.5` from `\$0.5`; a `$`,
/// backslash or quote in it): [`pd_dollsym`] reads it on the static schedule.
pub(crate) fn pd_msg_dollar0(t: &str) -> Option<String> {
    match restore_raw(t)? {
        Restored::Dollar(0) => Some("0".to_string()),
        Restored::DollSym(s) => {
            let (z, other) = zero_dollar0(&s);
            let constant = !other
                && z != s
                && super::msg::plain_symbol(&z)
                && matches!(restore_raw(&z), Some(Restored::Symbol(r)) if r == z);
            constant.then_some(z)
        }
        _ => None,
    }
}

/// The dollar-symbol destination `lower_pd_sends` marked message box `n` with (its one argument; a parsed message
/// box has none).
pub(crate) fn pd_dollsym_dest(n: &Node) -> Option<&str> {
    match (n.kind, n.name.as_str(), n.args.as_slice()) {
        (NodeKind::Placeholder, "msg", [Arg::Sym(s)]) => Some(s.as_str()),
        _ => None,
    }
}

/// Can dollar symbol `pat` realise to `name`? Each `$N` reference stands for any text (a symbol argument may be any
/// name, a float's `%g` text any of its digits, signs, `e`, `inf`, `nan`); the rest must match as it is.
pub fn pd_dollsym_matches(pat: &str, name: &str) -> bool {
    // Glob matching of the pieces against the name: `Arg` is `*`.
    fn go(ps: &[Piece], s: &[u8]) -> bool {
        match ps.split_first() {
            None => s.is_empty(),
            Some((Piece::Text(t), rest)) => s.starts_with(t) && go(rest, &s[t.len()..]),
            Some((Piece::Arg(_), rest)) => (0..=s.len()).any(|k| go(rest, &s[k..])),
        }
    }
    go(&pieces(pat), name.as_bytes())
}

/// The names of `patch` a `;` part with dollar-symbol destination `pat` can reach: every `receive` name and every
/// declared table name (`#X array`, `table`, `array define`) that [`pd_dollsym_matches`] it, sorted, once each.
pub(crate) fn pd_dollsym_candidates(patch: &Patch, pat: &str) -> Vec<String> {
    let mut v: Vec<String> = patch
        .nodes
        .iter()
        .filter(|n| is_recv_obj(n))
        .filter_map(|n| super::bus_name(n).ok())
        .chain(super::prims::pd_declared_tables(patch))
        .filter(|nm| pd_dollsym_matches(pat, nm))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// The refusal of a dollar-symbol argument `s` whose reference `$k` the `n`-atom incoming message does not supply (Pd
/// posts "argument number out of range" and sends the symbol unrealised, a console line the static schedule does
/// not model).
pub(crate) fn dollsym_range_refusal(s: &str, k: i64, n: usize) -> String {
    format!(
        "message atom `{}`: `${}` beyond the incoming {}-atom message (Pd posts \"{}: argument number out of \
         range\" and sends the symbol as it is) is not supported",
        s, k, n, s
    )
}

/// The refusal of a dollar-symbol `;` destination `s` whose reference `$k` the `n`-atom incoming message does not
/// supply (Pd posts "not enough arguments supplied" and skips that message).
pub(crate) fn dollsym_dest_range_refusal(s: &str, k: i64, n: usize) -> String {
    format!(
        "`;` message destination `{}`: `${}` beyond the incoming {}-atom message (Pd posts \"not enough arguments \
         supplied\" and skips the message) is not supported",
        s, k, n
    )
}

/// The refusal of a dollar-symbol `;` destination `s` realised to `name`, which no receive or table of the patch
/// names (Pd posts "no such object", or delivers to an object that binds the name, which is not modelled here).
pub(crate) fn dollsym_dest_none_refusal(s: &str, name: &str) -> String {
    format!(
        "`;` message destination `{}` realised to `{}`, which no `receive` or table of the patch names (Pd posts \
         \"{}: no such object\" or delivers to another object bound to it) is not supported",
        s, name, name
    )
}

/// The `$N` references of dollar symbol `s` (each `$0` already realised, [`pd_dollsym`]), in order; `i64::MAX` for
/// one past an `i64`.
pub(crate) fn pd_dollsym_refs(s: &str) -> Vec<i64> {
    pieces(s)
        .into_iter()
        .filter_map(|p| match p {
            Piece::Arg(v) => Some(v.unwrap_or(i64::MAX)),
            Piece::Text(_) => None,
        })
        .collect()
}

/// libpd / pdlang mode: is `n` a connected message box with a dollar-symbol argument that holds a `$N` reference
/// (not a `;` destination, [`pd_dollsym_dest`])? On the run-time queue the incoming message realises it
/// ([`QSim::pd_dollsym_q`]), so the queue's domain analysis runs for the patch.
pub(crate) fn pd_dollsym_arg_box(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && pd_dollsym_dest(n).is_none()
        && n.body
            .iter()
            .any(|t| pd_dollsym(t).is_some_and(|s| !pd_dollsym_refs(&s).is_empty()))
        && p.edges.iter().any(|e| e.dst_node == n.index)
}

/// The run-time queue's refusal of a dollar symbol realised from two different run-time arguments.
fn dollsym_two_rt_refusal(s: &str) -> String {
    format!(
        "message atom `{}`: a dollar symbol realised from two different run-time arguments is not supported on the \
         run-time queue",
        s
    )
}

/// The run-time queue's refusal of a dollar symbol realised from a run-time float that may take more than one value
/// (its `%g` text over an open set of floats).
fn dollsym_float_refusal(s: &str, k: usize) -> String {
    format!(
        "message atom `{}` realised from `${}`, a run-time float the queue's interval analysis does not bound to one \
         value (its `%g` text over a range of floats), is not supported on the run-time queue",
        s, k
    )
}

/// The run-time queue's refusal of a dollar symbol realised from a run-time symbol whose ids the analysis does not
/// bound to a finite set of at most 4096, or whose text `print` would escape.
fn dollsym_id_refusal(s: &str, k: usize) -> String {
    format!(
        "message atom `{}` realised from `${}`, a run-time symbol the queue's interval analysis does not bound to a \
         finite set of at most 4096 ids whose realised strings hold no space, `;`, `,`, `\\` or `$` and a digit, is \
         not supported on the run-time queue",
        s, k
    )
}

/// `s` realised with each `$N` replaced by argument N's text: a symbol its name, a constant float its `%g` text,
/// the run-time argument `rt` (1-based) the text `rt_text`. Every reference is in range and constant or `rt`.
fn realize_q(s: &str, args: &[QAtom], rt: usize, rt_text: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    for p in pieces(s) {
        match p {
            Piece::Text(t) => out.extend(t),
            Piece::Arg(v) => {
                let k = v.unwrap_or(i64::MAX) as usize;
                let t = match &args[k - 1] {
                    _ if k == rt => rt_text.to_string(),
                    QAtom::Sym(x) => x.clone(),
                    QAtom::F(QV::K(x)) => super::symvals::makefilename::g_text(*x),
                    a => unreachable!("realize_q: argument {} is {:?}", k, a),
                };
                out.extend(t.into_bytes());
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The atom a realised dollar symbol is on the queue ([`dollsym_atom`]).
fn dollsym_qatom(text: String) -> QAtom {
    match dollsym_atom(text) {
        MAtom::Bang => QAtom::Bang,
        MAtom::Stop => QAtom::Sym("stop".into()),
        MAtom::Sym(s) => QAtom::Sym(s),
        MAtom::F(_) => unreachable!("a dollar symbol is never a float"),
    }
}

impl QSim<'_> {
    /// libpd / pdlang mode: dollar symbol `s`, atom `ai` of message `mi` of box `node`, realised on the run-time queue
    /// from the box's arguments `args` (Pd's `binbuf_realizedollsym`, [`pd_realize_dollsym`]). Constant arguments make
    /// a constant symbol. One run-time argument `$k` (referenced any number of times) is bounded by the queue's
    /// domain analysis (symvals/makefilename.rs, [`MkKind::DollSym`]): a float the analysis bounds to one value is
    /// that value's `%g` text, a constant; a run-time symbol is a lookup on its id over the ids it is bounded to, each
    /// id's realised string interned at compile time. Refused by name: a reference past the arguments (Pd posts
    /// "argument number out of range"), two run-time arguments, a float that may take more than one value (the `%g`
    /// text of an open set of floats) and an id from an open set.
    pub(in crate::control) fn pd_dollsym_q(
        &mut self,
        node: NodeId,
        n: &Node,
        (mi, ai): (usize, usize),
        s: &str,
        args: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<QAtom, Diag> {
        let mut rt: Option<usize> = None;
        for k in pd_dollsym_refs(s) {
            if k < 1 || k as u64 > args.len() as u64 {
                return Err(cerr::<Diag>(n, &dollsym_range_refusal(s, k, args.len()))
                    .code(Code::BadArgument));
            }
            let k = k as usize;
            match &args[k - 1] {
                QAtom::Sym(_) | QAtom::F(QV::K(_)) => {}
                QAtom::Bang => {
                    return Err(
                        cerr::<Diag>(n, &dollsym_range_refusal(s, k as i64, args.len()))
                            .code(Code::BadArgument),
                    )
                }
                QAtom::F(QV::L(_)) | QAtom::Id(_) => match rt {
                    Some(j) if j != k => {
                        return Err(
                            cerr::<Diag>(n, &dollsym_two_rt_refusal(s)).code(Code::BadArgument)
                        )
                    }
                    _ => rt = Some(k),
                },
            }
        }
        let Some(k) = rt else {
            return Ok(dollsym_qatom(realize_q(s, args, 0, "")));
        };
        let kind = MkKind::DollSym(mi as u16, ai as u16);
        let dom = self.mkfn.doms.get(&(node, kind)).cloned();
        match args[k - 1].clone() {
            QAtom::F(v) => {
                let one = dom
                    .filter(|iv| !iv.nan && !iv.empty() && iv.lo == iv.hi)
                    .map(|iv| iv.lo as f32);
                let probe = if self.mkfn.probe {
                    Some(self.mkfn_probe(node, kind, &v, None, out)?)
                } else {
                    None
                };
                match (one, probe) {
                    (Some(x), _) => {
                        let t = super::symvals::makefilename::g_text(x);
                        Ok(dollsym_qatom(realize_q(s, args, k, &t)))
                    }
                    (None, Some(id)) => Ok(QAtom::Id(id)),
                    (None, None) => {
                        Err(cerr::<Diag>(n, &dollsym_float_refusal(s, k)).code(Code::BadArgument))
                    }
                }
            }
            QAtom::Id(v) => {
                let nsyms = self.syms.names().len() as i64;
                let span = dom
                    .as_ref()
                    .and_then(|iv| int_span(iv, 4_294_967_296.0))
                    .filter(|(a, b)| *a >= 0 && *b < nsyms && ((b - a) as usize) < MKFN_SET_CAP);
                let mut tb = None;
                if let Some((a, b)) = span {
                    let strs: Vec<String> = self.syms.names()[a as usize..=b as usize]
                        .iter()
                        .map(|x| realize_q(s, args, k, x))
                        .collect();
                    if !strs.iter().any(|x| needs_escape(x)) {
                        tb = Some(self.mkfn_table(n, kind, 0, a, strs)?);
                    }
                }
                if self.mkfn.probe {
                    let ids = tb.as_ref().map(|t| (t.min_id, t.max_id));
                    let id = self.mkfn_probe(node, kind, &v, ids, out)?;
                    return Ok(QAtom::Id(id));
                }
                let Some(tb) = tb else {
                    return Err(cerr::<Diag>(n, &dollsym_id_refusal(s, k)).code(Code::BadArgument));
                };
                let x = if tb.lo > 0 {
                    self.let_(out, QE::Bin(BinOp::Sub, v, QV::K(tb.lo as f32)))?
                } else {
                    v
                };
                let idx = self.let_(out, QE::PdIdx(tb.len as u32, x))?;
                Ok(QAtom::Id(self.let_(out, QE::TabRead(tb.t, idx))?))
            }
            a => unreachable!("pd_dollsym_q: run-time argument {:?}", a),
        }
    }
}

/// libpd / pdlang mode: ELSE's `dollsym`, as the loader rewrites it (`pdlang_front::pdtree::elsedollsym`): its
/// creation arguments are the `$0` and the arguments of the canvas environment it realises against, then its stored
/// symbol (realised; absent for the empty symbol). ELSE's `dollsym_*` (`Source/Control/dollsym.c`, pd-else ea4610c):
/// `bang` outputs the stored symbol; `symbol s` and an `anything` of no arguments (its selector `s`) realise `s`
/// against the environment (`canvas_realizedollar`), store it and output it; a float, and an `anything` of
/// arguments, do nothing (a float goes to the `anything` method with one argument: there is no float method). A list
/// is Pd's `pd_defaultlist`: none is a bang, one symbol a `symbol`, anything else the `anything` method.
///
/// The static schedule realises each symbol it carries. On the run-time queue a constant symbol is realised at
/// compile time; a run-time symbol (an id) is a lookup over the ids the queue's domain analysis bounds it to
/// ([`MkKind::Id`] of the box), each id's realised string interned at compile time, as a message box's dollar
/// symbol is ([`QSim::pd_dollsym_q`]); the stored symbol is a cell of its id, read by a bang, unless nothing but
/// bangs reaches the box, when a bang outputs the creation symbol itself. Refused by name: a realised symbol that is
/// not one plain symbol (it holds a space, `;`, `,`, `\` or a `$` and a digit: a `$k` past the environment's
/// arguments stays `$k`), and a run-time symbol from an open set.
pub(crate) fn is_else_dollsym(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == pdlang_front::pdtree::elsedollsym::DOLLSYM_CLASS
}

/// What a message into a `dollsym` does.
#[derive(Debug, PartialEq)]
enum DsIn<V> {
    /// Output the stored symbol.
    Bang,
    /// Realise this symbol, store it and output it.
    Sym(String),
    /// Realise the run-time symbol (an id), store it and output it.
    Rt(V),
    /// Nothing (a float, an `anything` of arguments).
    Nothing,
}

/// The refusal of a message into `dollsym` whose atoms the lowering does not carry.
const ELSE_DOLLSYM_MSG_REFUSAL: &str =
    "gets a message whose atoms pdlang does not carry into ELSE's `dollsym` (a symbol whose text is not known at \
     compile time)";

/// The refusal of a realised symbol that is not one plain symbol.
fn else_dollsym_name_refusal(s: &str, r: &str) -> String {
    format!(
        "realises `{}` as `{}`, which is not one plain symbol (it holds a space, `;`, `,`, `\\` or a `$` and a digit: \
         a `$k` past the canvas's creation arguments stays `$k`): pdlang lowers ELSE's `dollsym` only for symbols \
         that realise to one",
        s, r
    )
}

/// The run-time queue's refusal of a run-time symbol into `dollsym` from an open set.
const ELSE_DOLLSYM_RT_REFUSAL: &str =
    "gets a run-time symbol that the queue's interval analysis does not bound to a finite set of at most 4096 ids \
     whose realised strings hold no space, `;`, `,`, `\\` or `$` and a digit (an id from an open set), which is not \
     supported on the run-time queue";

/// The canvas environment and the stored symbol a rewritten `dollsym` box carries (the module doc above
/// [`is_else_dollsym`]).
fn ds_box(n: &Node) -> Result<(pdlang_front::pdtree::elseargs::Frame, String), Diag> {
    let text = |a: &Arg| match a {
        Arg::Num(v) => super::symvals::makefilename::g_text(*v as f32),
        Arg::Sym(s) => s.clone(),
    };
    let bad = || cerr::<Diag>(n, "is not a box the loader wrote (internal)");
    let zero = n.args.first().and_then(Arg::as_num).ok_or_else(bad)?;
    let k = n.args.get(1).and_then(Arg::as_num).ok_or_else(bad)? as usize;
    let args: Vec<String> = n
        .args
        .get(2..2 + k)
        .ok_or_else(bad)?
        .iter()
        .map(text)
        .collect();
    let stored = n.args.get(2 + k).map(text).unwrap_or_default();
    Ok((
        pdlang_front::pdtree::elseargs::Frame {
            zero: zero as u32,
            args,
        },
        stored,
    ))
}

/// `canvas_realizedollar` of `s` against `env`, refused when the result is not one plain symbol.
fn ds_realize(
    n: &Node,
    env: &pdlang_front::pdtree::elseargs::Frame,
    s: &str,
) -> Result<String, Diag> {
    let r = pdlang_front::pdtree::elsenames::realize(s, env);
    if needs_escape(&r) {
        return Err(cerr(n, &else_dollsym_name_refusal(s, &r)));
    }
    Ok(r)
}

/// What the static schedule's message `msg` does in a `dollsym` (the module doc above [`is_else_dollsym`]).
fn ds_in_static(n: &Node, msg: &[MAtom]) -> Result<DsIn<()>, Diag> {
    let sym = |a: &MAtom| match a {
        MAtom::Sym(s) if super::hash_atom(a).is_none() => Some(s.clone()),
        MAtom::Stop => Some("stop".to_string()),
        _ => None,
    };
    let refuse = || Err(cerr(n, ELSE_DOLLSYM_MSG_REFUSAL));
    Ok(match msg {
        [] | [MAtom::Bang] => DsIn::Bang,
        [MAtom::Sym(s)] if s == "bang" || s == "list" => DsIn::Bang,
        [MAtom::Sym(s)] if s == "symbol" => DsIn::Sym(String::new()),
        [MAtom::Sym(s), a, ..] if s == "symbol" => match a {
            MAtom::F(_) | MAtom::Bang => DsIn::Sym(String::new()),
            a => match sym(a) {
                Some(x) => DsIn::Sym(x),
                None => return refuse(),
            },
        },
        [MAtom::Sym(s), a] if s == "list" => match a {
            MAtom::F(_) => DsIn::Nothing,
            a => match sym(a) {
                Some(x) => DsIn::Sym(x),
                None => return refuse(),
            },
        },
        [MAtom::F(_), ..] | [MAtom::Bang, _, ..] => DsIn::Nothing,
        [a] => match sym(a) {
            Some(x) => DsIn::Sym(x),
            None => return refuse(),
        },
        [_, _, ..] => DsIn::Nothing,
    })
}

/// What the run-time queue's message `msg` does in a `dollsym` (the module doc above [`is_else_dollsym`]).
fn ds_in_q(n: &Node, msg: &[QAtom]) -> Result<DsIn<QV>, Diag> {
    let refuse = || Err(cerr(n, ELSE_DOLLSYM_MSG_REFUSAL));
    Ok(match msg {
        [] | [QAtom::Bang] => DsIn::Bang,
        [QAtom::Sym(s)] if s == "bang" || s == "list" => DsIn::Bang,
        [QAtom::Sym(s)] if s == "symbol" => DsIn::Sym(String::new()),
        [QAtom::Sym(s), a, ..] if s == "symbol" => match a {
            QAtom::Sym(x) => DsIn::Sym(x.clone()),
            QAtom::Id(v) => DsIn::Rt(v.clone()),
            QAtom::F(_) | QAtom::Bang => DsIn::Sym(String::new()),
        },
        [QAtom::Sym(s), a] if s == "list" => match a {
            QAtom::Sym(x) => DsIn::Sym(x.clone()),
            QAtom::Id(v) => DsIn::Rt(v.clone()),
            QAtom::F(_) | QAtom::Bang => DsIn::Nothing,
        },
        [QAtom::F(_), ..] | [QAtom::Bang, _, ..] => DsIn::Nothing,
        [QAtom::Sym(s)] => DsIn::Sym(s.clone()),
        [QAtom::Id(_), ..] => return refuse(),
        [_, _, ..] => DsIn::Nothing,
    })
}

/// Does only a bang ever reach `dollsym` box `n` (every box wired into it sends bangs only), so its stored symbol
/// is its creation symbol?
fn ds_bangs_only(p: &Patch, n: &Node) -> bool {
    p.edges.iter().filter(|e| e.dst_node == n.index).all(|e| {
        p.node(e.src_node).is_some_and(|s| {
            let args: Vec<String> = s
                .args
                .iter()
                .map(|a| match a {
                    Arg::Num(v) => super::symvals::makefilename::g_text(*v as f32),
                    Arg::Sym(x) => x.clone(),
                })
                .collect();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            s.kind == NodeKind::Object
                && pdlang_front::pdtree::elseargs::bang_only_source(&s.name, &args, e.src_outlet)
        })
    })
}

/// The symbol message of `s` as the static schedule carries it (`stop` is its own atom).
fn ds_sym_msg(s: String) -> Vec<MAtom> {
    let a = if s == "stop" {
        MAtom::Stop
    } else {
        MAtom::Sym(s)
    };
    vec![MAtom::Sym("symbol".to_string()), a]
}

impl<'a> super::sim::Sim<'a> {
    /// A message into ELSE's `dollsym` on the static schedule (the module doc above [`is_else_dollsym`]); the stored
    /// symbol is the box's `pack_vals` entry.
    pub(super) fn pd_else_dollsym(
        &mut self,
        n: &'a Node,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<super::CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (env, stored) = ds_box(n)?;
        let node = n.index;
        let out = match ds_in_static(n, msg)? {
            DsIn::Nothing => return Ok(()),
            DsIn::Bang => match self.pack_vals.get(&node.untyped()).and_then(|v| v.first()) {
                Some(MAtom::Sym(s)) => s.clone(),
                _ => stored,
            },
            DsIn::Sym(s) => {
                let r = ds_realize(n, &env, &s)?;
                self.pack_vals
                    .insert(node.untyped(), vec![MAtom::Sym(r.clone())]);
                r
            }
            DsIn::Rt(()) => unreachable!("the static schedule carries no run-time symbol"),
        };
        self.emit(
            node.untyped(),
            OutletIdx::new(0),
            &ds_sym_msg(out),
            cur,
            ops,
            depth,
        )
    }
}

impl QSim<'_> {
    /// A message into ELSE's `dollsym` on the run-time queue (the module doc above [`is_else_dollsym`]).
    pub(in crate::control) fn pd_else_dollsym_q(
        &mut self,
        node: NodeId,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (env, stored) = ds_box(n)?;
        let fixed = ds_bangs_only(self.p, n);
        let symbol = || QAtom::Sym("symbol".into());
        match ds_in_q(n, msg)? {
            DsIn::Nothing => Ok(()),
            DsIn::Bang if fixed => self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[symbol(), QAtom::Sym(stored)],
                out,
                depth,
            ),
            DsIn::Bang => {
                let init = self.syms.intern(&stored) as f32;
                let c = self.cell(node.untyped(), init);
                let v = self.let_(out, QE::Load(c))?;
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[symbol(), QAtom::Id(v)],
                    out,
                    depth,
                )
            }
            DsIn::Sym(s) => {
                let r = ds_realize(n, &env, &s)?;
                let init = self.syms.intern(&stored) as f32;
                let c = self.cell(node.untyped(), init);
                let id = self.syms.intern(&r) as f32;
                self.push(out, QStmt::Store(c, QV::K(id)))?;
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[symbol(), QAtom::Sym(r)],
                    out,
                    depth,
                )
            }
            DsIn::Rt(v) => {
                let id = self.else_dollsym_rt(node, n, &env, v, out)?;
                let init = self.syms.intern(&stored) as f32;
                let c = self.cell(node.untyped(), init);
                self.push(out, QStmt::Store(c, id.clone()))?;
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[symbol(), QAtom::Id(id)],
                    out,
                    depth,
                )
            }
        }
    }

    /// The id of run-time symbol `v` realised against `env` in `dollsym` box `node`: a lookup on `v` over the ids
    /// the domain analysis bounds it to, each id's string realised and interned (a probe generation records `v`).
    fn else_dollsym_rt(
        &mut self,
        node: NodeId,
        n: &Node,
        env: &pdlang_front::pdtree::elseargs::Frame,
        v: QV,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        let kind = MkKind::Id;
        let dom = self.mkfn.doms.get(&(node, kind)).cloned();
        let nsyms = self.syms.names().len() as i64;
        let span = dom
            .as_ref()
            .and_then(|iv| int_span(iv, 4_294_967_296.0))
            .filter(|(a, b)| *a >= 0 && *b < nsyms && ((b - a) as usize) < MKFN_SET_CAP);
        let mut tb = None;
        if let Some((a, b)) = span {
            let strs: Vec<String> = self.syms.names()[a as usize..=b as usize]
                .iter()
                .map(|x| pdlang_front::pdtree::elsenames::realize(x, env))
                .collect();
            if !strs.iter().any(|x| needs_escape(x)) {
                tb = Some(self.mkfn_table(n, kind, 0, a, strs)?);
            }
        }
        if self.mkfn.probe {
            let ids = tb.as_ref().map(|t| (t.min_id, t.max_id));
            return self.mkfn_probe(node, kind, &v, ids, out);
        }
        let Some(tb) = tb else {
            return Err(cerr(n, ELSE_DOLLSYM_RT_REFUSAL));
        };
        let x = if tb.lo > 0 {
            self.let_(out, QE::Bin(BinOp::Sub, v, QV::K(tb.lo as f32)))?
        } else {
            v
        };
        let idx = self.let_(out, QE::PdIdx(tb.len as u32, x))?;
        self.let_(out, QE::TabRead(tb.t, idx))
    }
}

#[cfg(test)]
#[path = "dollsym_tests.rs"]
mod dollsym_tests;
