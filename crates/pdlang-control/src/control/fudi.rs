//! Pd's `fudiformat` and `fudiparse` (src/x_misc.c at f009fd8d) in the pd modes: a message turned into the bytes of
//! its FUDI text (`binbuf_gettext`, src/m_binbuf.c) and a list of bytes read back into messages (`binbuf_text`). The
//! static schedule runs both on the messages it knows (`Sim::pd_fudi`); the run-time queue refuses them
//! ([`PD_FUDI_QUEUE_REFUSAL`]). hvcc mode never builds them (hvcc rejects both classes).

use super::super::{hash_atom, sym_of, Arg, MAtom, Node, NodeKind};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};

/// The run-time queue's refusal of a pd-mode `fudiformat` / `fudiparse`.
pub(crate) const PD_FUDI_QUEUE_REFUSAL: &str =
    "`fudiformat` / `fudiparse` on the run-time queue (a list whose length is the length of a run-time message's \
     text, or the messages read from a run-time list of bytes) is not modelled; only the static loadbang schedule \
     lowers them";

/// Pd's `MAXPDSTRING` (src/m_pd.h): the buffer `atom_string` writes an atom into and `binbuf_text` reads one into.
const MAXPDSTRING: usize = 1000;

/// Is `n` a `fudiformat` or `fudiparse` box?
pub(crate) fn is_pd_fudi(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "fudiformat" | "fudiparse")
}

/// A `fudiformat` box's mode: `true` for `-u` (no `;` after the message). `fudiformat_new` takes one `A_DEFSYMBOL`:
/// none (or a float 0, which `pd_typedmess` reads as the empty symbol) and `-t` are the default mode. `Err`, the
/// refusal: another symbol, which Pd answers with its "unsupported mode" post at load, and another float, for which
/// Pd creates no object.
pub(crate) fn fudiformat_udp(n: &Node) -> Result<bool, Diag> {
    match n.args.first() {
        None => Ok(false),
        Some(Arg::Sym(s)) if s == "-u" => Ok(true),
        Some(Arg::Sym(s)) if s == "-t" => Ok(false),
        Some(Arg::Num(v)) if *v == 0.0 => Ok(false),
        Some(Arg::Sym(s)) => Err(diag!(
            "a mode other than `-u` or `-t` (vanilla Pd posts \"fudiformat: unsupported mode '{}'\" at load) is not \
             modelled",
            s
        )),
        Some(Arg::Num(_)) => Err(
            "a float creation argument other than 0 (vanilla Pd creates no object: its argument is a symbol) is \
             not modelled"
                .into(),
        ),
    }
}

/// One atom of a binbuf as `binbuf_gettext` writes it and `binbuf_text` reads it.
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    F(f32),
    /// A symbol's name, as bytes (`binbuf_text` can read a name that is not UTF-8).
    Sym(Vec<u8>),
    /// A `$` atom (`A_DOLLAR` / `A_DOLLSYM`): `fudiparse` drops its message.
    Dollar,
    Semi,
    Comma,
}

/// `atom_string` (src/m_atom.c) of a symbol: `;` `,` `\` and a space quoted with a `\`, and so is a `$` before a
/// digit. A `\$` before a digit is already that quote: the front end keeps a box argument's dollar that is not
/// expanded (`[symbol \$1-\$10]` in a root canvas) in its saved spelling. `None`: a name `atom_string` would cut (it
/// does not fit `MAXPDSTRING`).
fn sym_text(name: &str) -> Option<Vec<u8>> {
    let b = name.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let dollar_at =
        |i: usize| b.get(i) == Some(&b'$') && b.get(i + 1).is_some_and(u8::is_ascii_digit);
    for (i, &c) in b.iter().enumerate() {
        let quoted_dollar = c == b'\\' && dollar_at(i + 1);
        let bare_dollar = dollar_at(i) && !(i > 0 && b[i - 1] == b'\\');
        if (matches!(c, b';' | b',' | b'\\' | b' ') && !quoted_dollar) || bare_dollar {
            out.push(b'\\');
        }
        out.push(c);
    }
    (out.len() < MAXPDSTRING - 2).then_some(out)
}

/// The text Pd's `print` writes for a symbol atom after a message's first (`print_anything` / `print_list`,
/// src/x_interface.c, write those with `atom_string`): `name` quoted as [`sym_text`] quotes it.
pub fn print_sym_text(name: &str) -> String {
    match sym_text(name) {
        Some(t) => String::from_utf8(t).unwrap_or_else(|_| name.to_string()),
        None => name.to_string(),
    }
}

/// `binbuf_gettext` (src/m_binbuf.c) of `toks`: each atom's text then a space, a `;` or `,` taking the space before
/// it, a newline after a `;`, the last space dropped.
fn gettext(toks: &[Tok]) -> Result<Vec<u8>, Diag> {
    let mut buf: Vec<u8> = Vec::new();
    for t in toks {
        let semi = matches!(t, Tok::Semi);
        if (semi || matches!(t, Tok::Comma)) && buf.last() == Some(&b' ') {
            buf.pop();
        }
        match t {
            Tok::F(v) => {
                buf.extend_from_slice(super::super::symvals::makefilename::g_text(*v).as_bytes())
            }
            Tok::Sym(s) => {
                let name = String::from_utf8_lossy(s);
                let text = sym_text(&name).ok_or_else(|| {
                    format!(
                        "a symbol of {} bytes or more (vanilla Pd cuts its text) is not modelled",
                        MAXPDSTRING - 2
                    )
                })?;
                buf.extend_from_slice(&text);
            }
            Tok::Semi => buf.push(b';'),
            Tok::Comma => buf.push(b','),
            Tok::Dollar => unreachable!("fudiformat writes no dollar atom"),
        }
        buf.push(if semi { b'\n' } else { b' ' });
    }
    if buf.last() == Some(&b' ') {
        buf.pop();
    }
    Ok(buf)
}

/// A message atom as a binbuf atom: a float, or a symbol (`stop` too). `Err`, the refusal, for what has no Pd atom.
fn atom_tok(a: &MAtom) -> Result<Tok, Diag> {
    match a {
        MAtom::F(v) => Ok(Tok::F(*v)),
        MAtom::Bang => Err("a bang atom inside a message is not modelled".into()),
        a if hash_atom(a).is_some() => {
            Err("a hashed symbol (hvcc's `symbol` cell) is not modelled".into())
        }
        a => Ok(Tok::Sym(sym_of(a).unwrap_or_default().as_bytes().to_vec())),
    }
}

/// The selector and atoms `fudiformat_any` gets for `msg` (the class has only an anything method, so
/// `pd_defaultbang` / `_float` / `_symbol` / `_list`, src/m_class.c, hand it every message under its own
/// selector; `pd_typedmess` gives the `float` method one float, 0 without one, the `symbol` method one symbol, the
/// empty one without one, and the `bang` method none).
fn fudiformat_msg(msg: &[MAtom]) -> Result<(String, Vec<MAtom>), Diag> {
    let sym = |s: &str| s.to_string();
    Ok(match msg {
        [] | [MAtom::Bang, ..] => (sym("bang"), Vec::new()),
        [MAtom::F(_)] => (sym("float"), msg.to_vec()),
        [MAtom::F(_), ..] => (sym("list"), msg.to_vec()),
        [MAtom::Sym(s), ..] if s == "bang" => (sym("bang"), Vec::new()),
        [MAtom::Sym(s)] if s == "float" => (sym("float"), vec![MAtom::F(0.0)]),
        [MAtom::Sym(s), MAtom::F(v), ..] if s == "float" => (sym("float"), vec![MAtom::F(*v)]),
        [MAtom::Sym(s), ..] if s == "float" => {
            return Err(Diag::from(
                "a `float` message led by a symbol (vanilla Pd posts \"bad arguments for message 'float' to \
                 object 'fudiformat'\") is not modelled",
            )
            .code(Code::BadArgument))
        }
        [MAtom::Sym(s), a, ..] if s == "symbol" && !matches!(a, MAtom::F(_) | MAtom::Bang) => {
            (sym("symbol"), vec![a.clone()])
        }
        [MAtom::Sym(s), ..] if s == "symbol" => (sym("symbol"), vec![MAtom::Sym(String::new())]),
        [a, rest @ ..] if hash_atom(a).is_none() => {
            (sym_of(a).unwrap_or_default().to_string(), rest.to_vec())
        }
        _ => return Err("a hashed selector is not modelled".into()),
    })
}

/// Pd's `fudiformat` on `msg` (`fudiformat_any`): the bytes of the binbuf text of the selector, the atoms and, unless
/// `udp`, a `;` (with the newline `binbuf_gettext` writes after it), each byte a float of its C `char` (a byte past
/// 127 negative), sent by `outlet_list` as the simulation carries it.
pub(crate) fn pd_fudiformat(msg: &[MAtom], udp: bool) -> Result<Vec<MAtom>, Diag> {
    let (sel, atoms) = fudiformat_msg(msg)?;
    let mut toks = vec![Tok::Sym(sel.into_bytes())];
    for a in &atoms {
        toks.push(atom_tok(a)?);
    }
    if !udp {
        toks.push(Tok::Semi);
    }
    let bytes = gettext(&toks)?;
    let floats: Vec<MAtom> = bytes.iter().map(|&b| MAtom::F(b as i8 as f32)).collect();
    Ok(list_out(floats))
}

/// `outlet_list` of `atoms` as the simulation carries it: the empty list a bang, a one-atom list under the `list`
/// selector, a longer one led by a float its atoms alone.
fn list_out(atoms: Vec<MAtom>) -> Vec<MAtom> {
    match atoms.len() {
        0 => vec![MAtom::Bang],
        1 => vec![MAtom::Sym("list".to_string()), atoms[0].clone()],
        _ => atoms,
    }
}

/// The byte `fudiparse_list` makes of an atom: `char b = atom_getfloat(...)` (a symbol reads 0). A C conversion of a
/// float outside `char` has no defined value: modelled are the codes -128 to 255 (truncated), the byte of their
/// low eight bits, as the x86-64 build converts them.
fn atom_byte(a: &MAtom) -> Result<u8, Diag> {
    let v = match a {
        MAtom::F(v) => *v,
        _ => 0.0,
    };
    let c = v.trunc();
    if !(-128.0..=255.0).contains(&c) {
        return Err(diag!(
            "a byte of {} (only -128 to 255 have a defined C `char` conversion) is not modelled",
            v
        ));
    }
    Ok(c as i32 as u8)
}

/// `binbuf_text` (src/m_binbuf.c) of `text`: atoms split at a space, tab, newline or carriage return, `;` and `,`
/// atoms of their own, a `\` quoting the next byte, a float where Pd's float grammar reads one (`atof`), an atom
/// holding a `$` before a digit a dollar atom, any other a symbol (its name cut at a 0 byte, `gensym`). An atom
/// longer than `MAXPDSTRING` is cut and the rest read as the next atom, as Pd's buffer does.
fn text_toks(text: &[u8]) -> Vec<Tok> {
    let n = text.len();
    let ws = |c: u8| matches!(c, b' ' | b'\n' | b'\r' | b'\t');
    let mut i = 0;
    let mut toks = Vec::new();
    loop {
        while i < n && ws(text[i]) {
            i += 1;
        }
        if i == n {
            break;
        }
        if text[i] == b';' {
            toks.push(Tok::Semi);
            i += 1;
        } else if text[i] == b',' {
            toks.push(Tok::Comma);
            i += 1;
        } else {
            let mut buf: Vec<u8> = Vec::new();
            let (mut floatstate, mut slash, mut dollar) = (0i32, false, false);
            loop {
                let c = text[i];
                i += 1;
                let lastslash = slash;
                slash = c == b'\\';
                if floatstate >= 0 {
                    floatstate = float_step(floatstate, c);
                }
                if !lastslash && c == b'$' && i < n && text[i].is_ascii_digit() {
                    dollar = true;
                }
                if !slash {
                    buf.push(c);
                } else if lastslash {
                    buf.push(c);
                    slash = false;
                }
                let more = i < n
                    && buf.len() != MAXPDSTRING
                    && (slash || !(ws(text[i]) || text[i] == b',' || text[i] == b';'));
                if !more {
                    break;
                }
            }
            if matches!(floatstate, 2 | 4 | 5 | 8) {
                let s = String::from_utf8_lossy(&buf);
                toks.push(Tok::F(s.parse::<f64>().unwrap_or(0.0) as f32));
            } else if dollar {
                toks.push(Tok::Dollar);
            } else {
                let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                buf.truncate(end);
                toks.push(Tok::Sym(buf));
            }
        }
        if i == n {
            break;
        }
    }
    toks
}

/// One step of `binbuf_text`'s float recogniser on byte `c` from state `s` (`-1`: not a float).
fn float_step(s: i32, c: u8) -> i32 {
    let digit = c.is_ascii_digit();
    let (dot, minus, expon) = (c == b'.', c == b'-', c == b'e' || c == b'E');
    let plusminus = minus || c == b'+';
    match s {
        0 if minus => 1,
        0 | 1 if digit => 2,
        0 | 1 if dot => 3,
        2 if dot => 4,
        2 | 4 | 5 if expon => 6,
        2 | 5 | 8 if digit => s,
        3 | 4 if digit => 5,
        6 if plusminus => 7,
        6 | 7 if digit => 8,
        _ => -1,
    }
}

/// What `fudiparse` does with one incoming message.
#[derive(Debug, PartialEq)]
pub(crate) enum FudiParse {
    /// Each message of the text in order: `Some` the message sent, `None` one holding a dollar atom (Pd posts
    /// [`fudiparse_dollar_words`] and sends nothing for it).
    Msgs(Vec<Option<Vec<MAtom>>>),
    /// A selector the class has no method for (it has only a list method): Pd's "no method" post.
    NoMethod(String),
}

/// Pd's `fudiparse: got dollar sign in message` post, as the words of an `error` print.
pub(crate) fn fudiparse_dollar_words() -> Vec<String> {
    ["fudiparse:", "got", "dollar", "sign", "in", "message"]
        .iter()
        .map(|w| w.to_string())
        .collect()
}

/// A symbol name read from the text as the simulation's atom. `Err`, the refusal: a name that is not UTF-8 or that
/// spells the simulation's own hash tag.
fn sym_name(b: &[u8]) -> Result<MAtom, Diag> {
    let s = std::str::from_utf8(b).map_err(|_| {
        Diag::from(
            "a symbol whose bytes are not UTF-8 is not modelled by the static loadbang schedule",
        )
        .code(Code::StaticSchedule)
    })?;
    if s.starts_with(super::super::HASH_TAG) {
        return Err("a symbol starting with byte 1 is not modelled".into());
    }
    Ok(if s == "stop" {
        MAtom::Stop
    } else {
        MAtom::Sym(s.to_string())
    })
}

/// Pd's `fudiparse` on `msg` (`fudiparse_list`, `fudiparse_binbufout`): its atoms as bytes, read by `binbuf_text`,
/// each `;` / `,`-separated message sent in order: one led by a float by `outlet_list` (a lone float by
/// `outlet_float`), one led by a symbol by `outlet_anything`, as the simulation carries each. The class has only a
/// list method, which a bang (no bytes), a float and a symbol (byte 0) reach too (`pd_defaultbang` / `_float` /
/// `_symbol`, src/m_class.c). `Err`, the refusal.
pub(crate) fn pd_fudiparse(msg: &[MAtom]) -> Result<FudiParse, Diag> {
    let atoms: Vec<MAtom> = match msg {
        [] | [MAtom::Bang, ..] => Vec::new(),
        [MAtom::Sym(s), ..] if s == "bang" => Vec::new(),
        [MAtom::F(_), ..] => msg.to_vec(),
        [MAtom::Sym(s), rest @ ..] if s == "list" => rest.to_vec(),
        [MAtom::Sym(s)] if s == "float" => vec![MAtom::F(0.0)],
        [MAtom::Sym(s), MAtom::F(v), ..] if s == "float" => vec![MAtom::F(*v)],
        [MAtom::Sym(s), ..] if s == "float" => {
            return Err(Diag::from(
                "a `float` message led by a symbol (vanilla Pd posts \"bad arguments for message 'float' to \
                 object 'fudiparse'\") is not modelled",
            )
            .code(Code::BadArgument))
        }
        [MAtom::Sym(s), ..] if s == "symbol" => vec![MAtom::Sym(String::new())],
        [a, ..] => return Ok(FudiParse::NoMethod(sym_of(a).unwrap_or_default().to_string())),
    };
    let bytes = atoms
        .iter()
        .map(atom_byte)
        .collect::<Result<Vec<u8>, Diag>>()?;
    let toks = text_toks(&bytes);
    let mut out = Vec::new();
    for part in toks.split(|t| matches!(t, Tok::Semi | Tok::Comma)) {
        if part.is_empty() {
            continue;
        }
        if part.contains(&Tok::Dollar) {
            out.push(None);
            continue;
        }
        let mut m = Vec::with_capacity(part.len());
        for t in part {
            m.push(match t {
                Tok::F(v) => MAtom::F(*v),
                Tok::Sym(s) => sym_name(s)?,
                Tok::Dollar | Tok::Semi | Tok::Comma => unreachable!("split and checked above"),
            });
        }
        let m = match m.as_slice() {
            [MAtom::F(_)] | [MAtom::F(_), _, ..] => m,
            _ => {
                let m = super::pd_box_msg(m);
                if super::super::msg::pd_float_badarg(&m) {
                    return Err(Diag::from(
                        "a `float` message led by a symbol from `fudiparse` (vanilla Pd posts \"bad arguments \
                         for message 'float'\") is not modelled",
                    )
                    .code(Code::BadArgument));
                }
                super::super::msg::pd_responder_cut(m)
            }
        };
        out.push(Some(m));
    }
    Ok(FudiParse::Msgs(out))
}

#[cfg(test)]
#[path = "fudi_tests.rs"]
mod fudi_tests;
