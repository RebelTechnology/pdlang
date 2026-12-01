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

use super::{is_recv_obj, Arg, MAtom, Node, NodeKind, Patch};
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

#[cfg(test)]
#[path = "dollsym_tests.rs"]
mod dollsym_tests;
