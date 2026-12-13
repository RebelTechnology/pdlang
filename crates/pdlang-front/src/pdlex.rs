//! pdlang's Pd FILE tokenizer (`docs/DESIGN-parser.md` §1).
//!
//! The tokenizer is proven over every `.pd` the project reads (and differentially against
//! [`crate::pdparse`]) by the ignored test `pdlex::tests::corpus_driver`
//! (`cargo test -- --ignored corpus_driver`). Its float rule is also every reader's test of an
//! atom's text: [`pd_float_text`], and [`atom_float`] per compatibility mode.
//!
//! ## The rules (Pd's own, `src/m_binbuf.c` `binbuf_text` + `binbuf_restore`)
//!
//! Quoted verbatim in `crates/pdlang-front/testdata/parser/hvcc_quotes.txt` (§P1, §P2).
//! * Whitespace is space, tab, CR and LF; runs of it separate atoms.
//! * An UNESCAPED `;` or `,` is an atom of its own ([`Kind::Semi`] / [`Kind::Comma`]) and ends
//!   the atom before it. A `;` ends a record (a Pd message).
//! * A backslash escapes the next byte: it is kept literally in the atom's value and the atom
//!   cannot be a float (`binbuf_text` feeds the backslash itself to the float state machine).
//!   `\\` is a literal backslash; an escaped space / tab / newline stays inside the atom.
//! * Float vs symbol: Pd's 9-state machine, i.e. `-? (D+ (. D*)? | . D+) ([eE] [+-]? D+)?`. So
//!   `1.`, `.5`, `-.5`, `1e5` are floats; `+1`, `1e`, `inf`, `nan`, `0x10`, `-` are SYMBOLS.
//! * Dollars: a value containing `$` + digit is a dollar atom. `$` + digits only is
//!   [`Kind::Dollar`]; anything else (e.g. `$0-buf`) is [`Kind::DollSym`]. A `.pd` file spells
//!   them escaped (`\$1`); `binbuf_text` keeps that as the symbol `$1` and `binbuf_restore` turns
//!   it into A_DOLLAR / A_DOLLSYM. An UNESCAPED `$1` in a file is a file-level dollar (it is
//!   expanded when the file is evaluated, with no arguments) and gets a warning.
//! * An atom whose value is exactly `;` or `,` and that came from an escape (`\;`, `\,`) is the
//!   message-level separator inside a message box ([`Kind::EscSemi`] / [`Kind::EscComma`],
//!   `binbuf_restore`: "The symbol ";" goes to a semicolon").
//! * A symbol ATOM `;` / `,` (Pd 0.51+ saves one in a message box as `\\\;` / `\\\,`): `binbuf_text` reads
//!   `\\\;` as the symbol `\;`, which is no separator; `binbuf_restore` then strips its backslash, so the box
//!   holds the symbol `;` ([`restored`] / [`restore_raw`] give that loaded view of an atom).
//! * Box width: a record ending in unescaped `, f N` (`N` all digits) carries Pd's box width
//!   (hvcc `RE_WIDTH = r", f \d+$"`); [`split_records`] strips it into [`Record::width`].
//!
//! Every token carries its [`Pos`] (byte offset, 1-based line, 1-based byte column) so the
//! parser built on it can emit clang-style `file:line:col: error: ...` diagnostics.
//! The lexer never panics and never fails: malformed input becomes a [`Diag`].

use crate::compat::AtomReading;
use std::fmt;

/// Pd's `MAXPDSTRING`: `binbuf_text` silently ENDS an atom after this many bytes (the rest
/// becomes the next atom). pdlang keeps the atom whole and warns instead.
pub(crate) const MAXPDSTRING: usize = 1000;

/// A source position: byte offset, 1-based line, 1-based byte column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub offset: usize,
    pub line: u32,
    pub col: u32,
}

/// What an atom is, per Pd's rules.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// A float (Pd's state machine accepted the WHOLE atom). The value is the f64 Rust parses
    /// from the same text (Pd: `atof`, then stored as `t_float`).
    Float(f64),
    /// Any other atom; [`Token::text`] is its unescaped value.
    Symbol,
    /// `$N` alone (`\$1` in a file): an argument reference. N fits in u32.
    Dollar(u32),
    /// A symbol containing `$N` plus other text (`\$0-buf`, `\$1x`), or a `$N` too big for u32.
    DollSym,
    /// Unescaped `;`: ends a record.
    Semi,
    /// Unescaped `,`: separates messages within a record (e.g. Pd's `, f N` width message).
    Comma,
    /// `\;` as a whole atom: the message-level `;` inside a message box.
    EscSemi,
    /// `\,` as a whole atom: the message-level `,` inside a message box.
    EscComma,
}

/// Escape flags: which escapes a token's source text used.
pub(crate) const ESC_COMMA: u8 = 1;
pub(crate) const ESC_SEMI: u8 = 2;
pub(crate) const ESC_DOLLAR: u8 = 4;
pub(crate) const ESC_BACKSLASH: u8 = 8;
/// An escaped space, tab, CR or LF (`test\ ing`).
pub(crate) const ESC_SPACE: u8 = 16;
pub(crate) const ESC_OTHER: u8 = 32;

/// One atom.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: Kind,
    /// The unescaped value (`\$1` -> `$1`, `a\ b` -> `a b`, `\,` -> `,`).
    pub text: String,
    /// Where the atom's first source byte is.
    pub start: Pos,
    /// Byte offset one past its last source byte (`src[start.offset..end]` is the raw text).
    pub(crate) end: usize,
    /// `ESC_*` flags.
    pub(crate) esc: u8,
    /// A `$`+digit in this atom was NOT escaped in the source.
    pub(crate) unescaped_dollar: bool,
}

impl Token {
    /// The raw source text of this token (lossy for non-UTF-8 bytes).
    pub(crate) fn raw<'a>(&self, src: &'a [u8]) -> std::borrow::Cow<'a, str> {
        String::from_utf8_lossy(&src[self.start.offset..self.end])
    }
}

/// Diagnostic severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A positioned diagnostic. `code` is a stable machine name for tests and tools.
#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub severity: Severity,
    pub pos: Pos,
    pub code: &'static str,
    pub message: String,
}

impl Diag {
    /// clang's form: `file:line:col: error: message`.
    pub fn render(&self, file: &str) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        format!(
            "{}:{}:{}: {}: {}",
            file, self.pos.line, self.pos.col, sev, self.message
        )
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render("<input>"))
    }
}

/// The tokens of one source plus everything the lexer had to say about it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Lexed {
    pub(crate) tokens: Vec<Token>,
    pub(crate) diags: Vec<Diag>,
}

fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// Pd's float state machine (`binbuf_text`), run over a whole value. `true` iff it ends in
/// an accepting state (2, 4, 5 or 8).
fn float_accepts(s: &[u8]) -> bool {
    let mut st: i8 = 0;
    for &c in s {
        st = float_step(st, c);
        if st < 0 {
            return false;
        }
    }
    float_accepting(st)
}

#[cfg(test)]
pub(crate) fn is_pd_float(s: &[u8]) -> bool {
    float_accepts(s)
}

/// Whether an atom's text is a Pd float atom, and its value (`atof`): `binbuf_text`'s float state machine
/// (src/m_binbuf.c:90-174), the one the lexer runs, over the whole text. `-?` then digits with an optional `.` and
/// digits, or `.` and digits, then an optional exponent `[eE][+-]?digits`; so `1.`, `.5`, `1e39` (inf) are numbers and
/// `+5`, `inf`, `nan`, `1e`, `0x10` are symbols.
pub fn pd_float_text(t: &str) -> Option<f64> {
    if float_accepts(t.as_bytes()) {
        // The machine accepts only ASCII digits, `.`, `e` / `E` and signs, which Rust's parse reads as `atof` does.
        t.parse::<f64>().ok()
    } else {
        None
    }
}

/// A message atom's number in `compat`, by its [`AtomReading`]: Pd's rule ([`pd_float_text`]) in the pd modes,
/// where `inf`, `nan`, `infinity` (any case, optional sign) and `+5` are symbols; Rust's parse in hvcc mode, which
/// reads them as numbers as hvcc's Python `float()` does.
pub fn atom_float(compat: crate::pdparse::CompatMode, t: &str) -> Option<f64> {
    match compat.rules().atom_reading() {
        AtomReading::PdBinbuf => pd_float_text(t),
        AtomReading::PythonFloat => t.parse::<f64>().ok(),
    }
}

/// Whether a state of [`float_step`] accepts (2, 4, 5 or 8).
fn float_accepting(st: i8) -> bool {
    matches!(st, 2 | 4 | 5 | 8)
}

fn float_step(st: i8, c: u8) -> i8 {
    let digit = c.is_ascii_digit();
    let dot = c == b'.';
    let minus = c == b'-';
    let plusminus = minus || c == b'+';
    let expon = c == b'e' || c == b'E';
    // binbuf_text: 0 start, 1 got '-', 2 digits, 3 '.' without digits, 4 '.' after digits,
    // 5 digits after '.', 6 'e', 7 sign after 'e', 8 exponent digits; -1 = not a float.
    match st {
        0 if minus => 1,
        0 | 1 if digit => 2,
        0 | 1 if dot => 3,
        2 if dot => 4,
        2 | 4 | 5 if expon => 6,
        2 if digit => 2,
        3 | 4 if digit => 5,
        5 if digit => 5,
        6 if plusminus => 7,
        6..=8 if digit => 8,
        _ => -1,
    }
}

/// Byte offset -> (line, col) table.
struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    fn new(src: &[u8]) -> Self {
        let mut starts = vec![0];
        for (i, &c) in src.iter().enumerate() {
            if c == b'\n' {
                starts.push(i + 1);
            }
        }
        Lines { starts }
    }
    fn pos(&self, offset: usize) -> Pos {
        let li = match self.starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        Pos {
            offset,
            line: (li + 1) as u32,
            col: (offset - self.starts[li] + 1) as u32,
        }
    }
}

fn esc_flag(c: u8) -> u8 {
    match c {
        b',' => ESC_COMMA,
        b';' => ESC_SEMI,
        b'$' => ESC_DOLLAR,
        b'\\' => ESC_BACKSLASH,
        b' ' | b'\t' | b'\r' | b'\n' => ESC_SPACE,
        _ => ESC_OTHER,
    }
}

/// Classify an unescaped value that is not a float: Dollar / DollSym / Symbol.
fn dollar_kind(v: &[u8]) -> Option<Kind> {
    let has = v.windows(2).any(|w| w[0] == b'$' && w[1].is_ascii_digit());
    if !has {
        return None;
    }
    if v.len() > 1 && v[0] == b'$' && v[1..].iter().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = std::str::from_utf8(&v[1..]).unwrap_or("").parse::<u32>() {
            return Some(Kind::Dollar(n));
        }
    }
    Some(Kind::DollSym)
}

/// Tokenize a whole `.pd` source (Pd's `binbuf_text`, plus `binbuf_restore`'s dollar /
/// separator view). Never panics; never fails.
pub(crate) fn lex(src: &[u8]) -> Lexed {
    let lines = Lines::new(src);
    let mut out = Lexed::default();
    let n = src.len();
    let mut i = 0usize;
    loop {
        while i < n && is_ws(src[i]) {
            i += 1;
        }
        if i >= n {
            break;
        }
        let c = src[i];
        if c == b';' || c == b',' {
            out.tokens.push(Token {
                kind: if c == b';' { Kind::Semi } else { Kind::Comma },
                text: (c as char).to_string(),
                start: lines.pos(i),
                end: i + 1,
                esc: 0,
                unescaped_dollar: false,
            });
            i += 1;
            continue;
        }
        let start = i;
        let mut buf: Vec<u8> = Vec::new();
        let mut st: i8 = 0;
        let mut slash = false;
        let mut esc = 0u8;
        let mut unescaped_dollar = false;
        let mut long_warned = false;
        loop {
            let c = src[i];
            i += 1;
            let lastslash = slash;
            slash = c == b'\\';
            if st >= 0 {
                st = float_step(st, c);
            }
            if !lastslash && c == b'$' && i < n && src[i].is_ascii_digit() {
                unescaped_dollar = true;
            }
            if lastslash {
                esc |= esc_flag(c);
            }
            if !slash {
                buf.push(c);
            } else if lastslash {
                buf.push(c);
                slash = false;
            }
            if buf.len() > MAXPDSTRING && !long_warned {
                long_warned = true;
                out.diags.push(Diag {
                    severity: Severity::Warning,
                    pos: lines.pos(start),
                    code: "long-atom",
                    message: format!(
                        "atom longer than Pd's MAXPDSTRING ({} bytes): Pd would split it",
                        MAXPDSTRING
                    ),
                });
            }
            if i >= n {
                if slash {
                    out.diags.push(Diag {
                        severity: Severity::Error,
                        pos: lines.pos(i - 1),
                        code: "dangling-escape",
                        message: "backslash at end of file escapes nothing".to_string(),
                    });
                }
                break;
            }
            let next = src[i];
            if !(slash || !(is_ws(next) || next == b',' || next == b';')) {
                break;
            }
        }
        let accepting = float_accepting(st);
        let text = String::from_utf8_lossy(&buf).into_owned();
        let kind = if accepting {
            // The state machine only accepts ASCII digits / . / e / sign, so this parses.
            Kind::Float(text.parse::<f64>().unwrap_or(f64::NAN))
        } else if let Some(k) = dollar_kind(&buf) {
            k
        } else if text == ";" && esc & ESC_SEMI != 0 {
            Kind::EscSemi
        } else if text == "," && esc & ESC_COMMA != 0 {
            Kind::EscComma
        } else {
            Kind::Symbol
        };
        let is_dollar = matches!(kind, Kind::Dollar(_) | Kind::DollSym);
        if is_dollar && unescaped_dollar {
            out.diags.push(Diag {
                severity: Severity::Warning,
                pos: lines.pos(start),
                code: "unescaped-dollar",
                message: format!(
                    "unescaped `{}` in a patch file: Pd expands it when the FILE is loaded \
                     (Pd saves argument references as `\\$N`)",
                    text
                ),
            });
        }
        out.tokens.push(Token {
            kind,
            text,
            start: lines.pos(start),
            end: i,
            esc,
            unescaped_dollar: is_dollar && unescaped_dollar,
        });
    }
    out
}

/// One `;`-terminated record (a Pd message), width suffix stripped.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Record {
    /// The atoms, without the terminating `;` and without a `, f N` width suffix.
    pub(crate) atoms: Vec<Token>,
    /// `Some(N)` iff the record ended in `, f N` (Pd's box width).
    pub(crate) width: Option<u32>,
    /// Position of the first atom (or of the `;` for an empty record).
    pub(crate) start: Pos,
    /// `false` only for a trailing record with no `;` (an error; see [`lex_records`]).
    pub(crate) terminated: bool,
    /// Byte offset of the terminating `;` (the source length for an unterminated record), so
    /// `src[start.offset..end]` is the record's raw text (`pdtree`'s `Compat::Pdparse` view
    /// needs it).
    pub(crate) end: usize,
}

impl Record {
    /// The value of atom `i`, if any.
    #[cfg(test)]
    pub(crate) fn text(&self, i: usize) -> Option<&str> {
        self.atoms.get(i).map(|t| t.text.as_str())
    }
}

fn strip_width(atoms: &mut Vec<Token>, src: &[u8]) -> Option<u32> {
    let k = atoms.len();
    if k < 3 {
        return None;
    }
    let (c, f, w) = (&atoms[k - 3], &atoms[k - 2], &atoms[k - 1]);
    let digits = {
        let raw = &src[w.start.offset..w.end];
        !raw.is_empty() && raw.iter().all(|b| b.is_ascii_digit())
    };
    if c.kind == Kind::Comma && f.kind == Kind::Symbol && f.text == "f" && f.esc == 0 && digits {
        let n = w.text.parse::<u32>().ok()?;
        atoms.truncate(k - 3);
        return Some(n);
    }
    None
}

/// Group tokens into records at every [`Kind::Semi`]; strip `, f N` width suffixes.
pub(crate) fn split_records(tokens: Vec<Token>, src: &[u8]) -> Vec<Record> {
    let mut recs = Vec::new();
    let mut cur: Vec<Token> = Vec::new();
    for t in tokens {
        if t.kind == Kind::Semi {
            let start = cur.first().map(|a| a.start).unwrap_or(t.start);
            let mut atoms = std::mem::take(&mut cur);
            let width = strip_width(&mut atoms, src);
            recs.push(Record {
                atoms,
                width,
                start,
                terminated: true,
                end: t.start.offset,
            });
        } else {
            cur.push(t);
        }
    }
    if !cur.is_empty() {
        let start = cur[0].start;
        let mut atoms = cur;
        let width = strip_width(&mut atoms, src);
        recs.push(Record {
            atoms,
            width,
            start,
            terminated: false,
            end: src.len(),
        });
    }
    recs
}

/// Lex + split. Adds an error for an unterminated trailing record (hvcc's `get_pd_line`
/// silently drops it; Pd would still evaluate it), and a warning for an empty record and for
/// any unescaped `,` left inside a record (Pd sends what follows as a second message).
pub(crate) fn lex_records(src: &[u8]) -> (Vec<Record>, Vec<Diag>) {
    let Lexed { tokens, mut diags } = lex(src);
    let recs = split_records(tokens, src);
    for r in &recs {
        if !r.terminated {
            diags.push(Diag {
                severity: Severity::Error,
                pos: r.start,
                code: "unterminated-record",
                message: "record is not terminated by `;`".to_string(),
            });
        }
        if r.atoms.is_empty() && r.width.is_none() {
            diags.push(Diag {
                severity: Severity::Warning,
                pos: r.start,
                code: "empty-record",
                message: "empty record (a lone `;`)".to_string(),
            });
        }
        for a in r.atoms.iter().filter(|a| a.kind == Kind::Comma) {
            diags.push(Diag {
                severity: Severity::Warning,
                pos: a.start,
                code: "inner-comma",
                message: "unescaped `,` inside a record that is not a `, f N` width suffix"
                    .to_string(),
            });
        }
    }
    (recs, diags)
}

/// One atom of a box's contents as Pd holds it after loading: `binbuf_restore` (src/m_binbuf.c) over the atom
/// `binbuf_text` read from the file. A message box, `text define`'s `set` and `addline` all hold their atoms so.
#[derive(Debug, Clone, PartialEq)]
pub enum Restored {
    /// The message separator `;` (the file's `\;`).
    Semi,
    /// The message separator `,` (the file's `\,`).
    Comma,
    Float(f64),
    /// A symbol, its backslashes stripped (the file's `\\\;` is the symbol `;`, `\\\,` the symbol `,`).
    Symbol(String),
    /// `$N`.
    Dollar(u32),
    /// A symbol holding `$N` among other text (`$0-buf`).
    DollSym(String),
}

/// [`Restored`] of one lexed atom. `binbuf_text` already took one level of escapes off ([`Token::text`]);
/// `binbuf_restore` makes the symbols `;` / `,` separators, takes a second level off any other symbol holding a
/// backslash (a `$` it escapes stays a plain `$`), and makes `$N` / `x$N` dollar atoms. `None` for an unescaped
/// `;` / `,` (a record or message boundary of the file, no atom).
pub fn restored(t: &Token) -> Option<Restored> {
    let s = t.text.as_str();
    match &t.kind {
        Kind::Semi | Kind::Comma => return None,
        Kind::Float(v) => return Some(Restored::Float(*v)),
        // An unescaped file-level `$N`: `binbuf_text` makes it a dollar atom, which `binbuf_restore` keeps.
        Kind::Dollar(n) if t.unescaped_dollar => return Some(Restored::Dollar(*n)),
        Kind::DollSym if t.unescaped_dollar => return Some(Restored::DollSym(t.text.clone())),
        _ => {}
    }
    if s == ";" {
        return Some(Restored::Semi);
    }
    if s == "," {
        return Some(Restored::Comma);
    }
    let (val, dollar) = if s.contains('\\') {
        let mut out = String::new();
        let mut dollar = false;
        let mut slashed = false;
        let b = s.as_bytes();
        for (i, c) in s.char_indices() {
            if slashed {
                out.push(c);
                slashed = false;
            } else if c == '\\' {
                slashed = true;
            } else {
                if c == '$' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
                    dollar = true;
                }
                out.push(c);
            }
        }
        (out, dollar)
    } else {
        let b = s.as_bytes();
        let dollar = b.windows(2).any(|w| w[0] == b'$' && w[1].is_ascii_digit());
        (s.to_string(), dollar)
    };
    if !dollar {
        return Some(Restored::Symbol(val));
    }
    match val.strip_prefix('$') {
        Some(d) if d.bytes().all(|c| c.is_ascii_digit()) => {
            // Pd: `sscanf("%d")`; a number past an int is out of every patch's argument range.
            Some(Restored::Dollar(d.parse::<u32>().unwrap_or(u32::MAX)))
        }
        _ => Some(Restored::DollSym(val)),
    }
}

/// [`restored`] of a raw atom's source text (a message box's body token as the front end keeps it, e.g. `\\\;`);
/// `None` unless the text lexes to exactly one atom.
pub fn restore_raw(raw: &str) -> Option<Restored> {
    let l = lex(raw.as_bytes());
    match l.tokens.as_slice() {
        [t] => restored(t),
        _ => None,
    }
}

/// [`restore_raw`] of an object box's argument as the patch keeps it: the reader splits a record at unescaped
/// whitespace and turns each `\ ` into a space but keeps every other escape (`x y\;%d` for the file's `x\ y\;%d`), so
/// each space is put back as the escape it was before the atom is read.
pub fn restore_arg(arg: &str) -> Option<Restored> {
    if !arg.contains(' ') {
        return restore_raw(arg);
    }
    restore_raw(&arg.replace(' ', "\\ "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<Token> {
        lex(s.as_bytes()).tokens
    }
    fn kinds(s: &str) -> Vec<Kind> {
        toks(s).into_iter().map(|t| t.kind).collect()
    }
    fn one(s: &str) -> Token {
        let t = toks(s);
        assert_eq!(t.len(), 1, "{:?} -> {:?}", s, t);
        t.into_iter().next().unwrap()
    }

    // ---- floats (Pd's state machine) ----
    #[test]
    fn float_forms_pd_accepts() {
        for (s, v) in [
            ("1", 1.0),
            ("-1", -1.0),
            ("0", 0.0),
            ("1.5", 1.5),
            (".5", 0.5),
            ("-.5", -0.5),
            ("1.", 1.0),
            ("-3.", -3.0),
            ("1e5", 1e5),
            ("1E-3", 1e-3),
            ("1.5e+2", 150.0),
            ("-1.e3", -1000.0),
            (".5e1", 5.0),
            ("1e999", f64::INFINITY),
            ("007", 7.0),
        ] {
            assert_eq!(one(s).kind, Kind::Float(v), "{}", s);
            assert!(is_pd_float(s.as_bytes()), "{}", s);
        }
    }

    #[test]
    fn float_lookalikes_are_symbols() {
        for s in [
            "-", ".", "-.", "1e", "1e+", "+1", "+.5", "1.2.3", "inf", "-inf", "nan", "NaN",
            "infinity", "0x10", "1a", "-e5", "e5", "1-", "1e5.0", "--1", "1,5x",
        ] {
            let ts = toks(s);
            // "1,5x" lexes as 1 , 5x: the comma ends the atom (checked separately).
            if s == "1,5x" {
                assert_eq!(ts.len(), 3);
                assert_eq!(ts[0].kind, Kind::Float(1.0));
                assert_eq!(ts[1].kind, Kind::Comma);
                assert_eq!(ts[2].kind, Kind::Symbol);
                continue;
            }
            assert_eq!(ts.len(), 1, "{}", s);
            assert_eq!(ts[0].kind, Kind::Symbol, "{}", s);
            assert_eq!(ts[0].text, s);
            assert!(!is_pd_float(s.as_bytes()), "{}", s);
        }
    }

    #[test]
    fn pd_float_atoms_follow_binbuf_text() {
        for (s, v) in [
            ("7", 7.0),
            ("-7", -7.0),
            ("2.0", 2.0),
            ("5.", 5.0),
            (".5", 0.5),
            ("-.5", -0.5),
            ("1e+10", 1e10),
            ("1E5", 1e5),
            ("2.5e-3", 2.5e-3),
            ("1.e5", 1e5),
            ("1e39", 1e39),
        ] {
            assert_eq!(pd_float_text(s), Some(v), "{}", s);
        }
        let z = pd_float_text("-0").unwrap();
        assert!(z == 0.0 && z.is_sign_negative());
        for s in [
            "+5",
            "+.5",
            "0x10",
            "inf",
            "-Infinity",
            "NaN",
            "nan",
            "1e",
            "-",
            ".",
            "$f1",
            "7.0/2",
            "1e+",
        ] {
            assert_eq!(pd_float_text(s), None, "{}", s);
        }
    }

    #[test]
    fn atom_float_is_pd_s_rule_in_the_pd_modes_and_rust_s_in_hvcc_mode() {
        use crate::pdparse::CompatMode;
        let pd_modes = [CompatMode::Libpd, CompatMode::Pdlang];
        for s in ["inf", "-Infinity", "NaN", "+.5", "+5"] {
            for m in pd_modes {
                assert_eq!(atom_float(m, s), None, "{} {:?}", s, m);
            }
        }
        let hv = |s: &str| atom_float(CompatMode::Hvcc, s);
        assert_eq!(hv("inf"), Some(f64::INFINITY));
        assert_eq!(hv("-Infinity"), Some(f64::NEG_INFINITY));
        assert!(hv("NaN").unwrap().is_nan());
        assert_eq!(hv("+.5"), Some(0.5));
        assert_eq!(hv("+5"), Some(5.0));
        // `1e39` is finite as an f64; it overflows to inf only where it is stored as a t_float.
        for (s, v) in [("1.e5", 1e5), ("1e39", 1e39), ("2", 2.0)] {
            for m in pd_modes.into_iter().chain([CompatMode::Hvcc]) {
                assert_eq!(atom_float(m, s), Some(v), "{} {:?}", s, m);
            }
        }
        for m in pd_modes.into_iter().chain([CompatMode::Hvcc]) {
            let z = atom_float(m, "-0").unwrap();
            assert!(z == 0.0 && z.is_sign_negative(), "{:?}", m);
            assert_eq!(atom_float(m, "1e"), None, "{:?}", m);
        }
    }

    #[test]
    fn escaped_digit_is_a_symbol() {
        // binbuf_text feeds the backslash to the float machine: `1\.5` is the SYMBOL "1.5".
        let t = one("1\\.5");
        assert_eq!(t.kind, Kind::Symbol);
        assert_eq!(t.text, "1.5");
        assert_eq!(t.esc, ESC_OTHER);
    }

    // ---- symbols, whitespace, separators ----
    #[test]
    fn symbols_and_whitespace() {
        let t = toks("osc~\t440\r\n  dac~\n");
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].kind, Kind::Symbol);
        assert_eq!(t[0].text, "osc~");
        assert_eq!(t[1].kind, Kind::Float(440.0));
        assert_eq!(t[2].text, "dac~");
        assert!(toks("").is_empty());
        assert!(toks(" \t\r\n ").is_empty());
    }

    #[test]
    fn semi_and_comma_end_atoms() {
        assert_eq!(
            kinds("a;b,c ;"),
            vec![
                Kind::Symbol,
                Kind::Semi,
                Kind::Symbol,
                Kind::Comma,
                Kind::Symbol,
                Kind::Semi
            ]
        );
        assert_eq!(kinds(";;"), vec![Kind::Semi, Kind::Semi]);
    }

    #[test]
    fn non_ascii_bytes_are_symbol_bytes() {
        let t = one("caf\u{e9}");
        assert_eq!(t.kind, Kind::Symbol);
        assert_eq!(t.text, "caf\u{e9}");
        // invalid UTF-8 never panics
        let l = lex(&[b'a', 0xff, b' ', b'1', b';']);
        assert_eq!(l.tokens.len(), 3);
        assert_eq!(l.tokens[1].kind, Kind::Float(1.0));
    }

    // ---- escapes ----
    #[test]
    fn escaped_comma_and_semi_atoms() {
        let t = toks("1 \\, 2 \\; r 3");
        assert_eq!(
            t.iter().map(|t| t.kind.clone()).collect::<Vec<_>>(),
            vec![
                Kind::Float(1.0),
                Kind::EscComma,
                Kind::Float(2.0),
                Kind::EscSemi,
                Kind::Symbol,
                Kind::Float(3.0)
            ]
        );
        assert_eq!(t[1].text, ",");
        assert_eq!(t[1].esc, ESC_COMMA);
        assert_eq!(t[3].text, ";");
        assert_eq!(t[3].esc, ESC_SEMI);
    }

    #[test]
    fn escaped_separators_inside_a_symbol() {
        let t = one("foo\\;bar\\,baz");
        assert_eq!(t.kind, Kind::Symbol);
        assert_eq!(t.text, "foo;bar,baz");
        assert_eq!(t.esc, ESC_SEMI | ESC_COMMA);
    }

    #[test]
    fn escaped_dollar_atoms() {
        let t = one("\\$1");
        assert_eq!(t.kind, Kind::Dollar(1));
        assert_eq!(t.text, "$1");
        assert_eq!(t.esc, ESC_DOLLAR);
        assert!(!t.unescaped_dollar);
        assert_eq!(one("\\$0").kind, Kind::Dollar(0));
        assert_eq!(one("\\$12").kind, Kind::Dollar(12));
        let s = one("\\$0-buf");
        assert_eq!(s.kind, Kind::DollSym);
        assert_eq!(s.text, "$0-buf");
        assert_eq!(one("x\\$1y").kind, Kind::DollSym);
        // too big for u32: still a dollar atom, as a DollSym
        assert_eq!(one("\\$99999999999").kind, Kind::DollSym);
        // `$` not followed by a digit is an ordinary symbol
        assert_eq!(one("\\$x").kind, Kind::Symbol);
        assert_eq!(one("$").kind, Kind::Symbol);
        assert!(lex(b"\\$1").diags.is_empty());
    }

    #[test]
    fn unescaped_dollar_warns() {
        let l = lex(b"#X obj 1 2 f $1;");
        let d: Vec<_> = l.tokens.iter().filter(|t| t.unescaped_dollar).collect();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].kind, Kind::Dollar(1));
        assert_eq!(l.diags.len(), 1);
        assert_eq!(l.diags[0].code, "unescaped-dollar");
        assert_eq!(l.diags[0].severity, Severity::Warning);
        assert_eq!((l.diags[0].pos.line, l.diags[0].pos.col), (1, 14));
    }

    #[test]
    fn escaped_backslash() {
        let t = one("a\\\\b");
        assert_eq!(t.kind, Kind::Symbol);
        assert_eq!(t.text, "a\\b");
        assert_eq!(t.esc, ESC_BACKSLASH);
        // `\\$1`: the dollar is NOT escaped (lastslash is clear again) -> a DollSym "\$1"
        let d = one("\\\\$1");
        assert_eq!(d.kind, Kind::DollSym);
        assert_eq!(d.text, "\\$1");
        assert!(d.unescaped_dollar);
    }

    /// Pd 0.51+ writes a symbol atom `;` / `,` of a message box as `\\\;` / `\\\,`: one atom (the `;` is escaped,
    /// so it ends no record), `binbuf_text`'s symbol `\;`, which `binbuf_restore` turns into the symbol `;`.
    #[test]
    fn escaped_backslash_then_escaped_separator_is_a_symbol_atom() {
        let l = lex_records(b"#X msg 20 350 set 9 9 9 \\\\\\; 1 \\\\\\, 2 \\; x;").0;
        assert_eq!(l.len(), 1);
        let a = &l[0].atoms;
        let texts: Vec<&str> = a.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(
            texts,
            ["#X", "msg", "20", "350", "set", "9", "9", "9", "\\;", "1", "\\,", "2", ";", "x"]
        );
        assert_eq!(a[8].kind, Kind::Symbol);
        assert_eq!(a[8].esc, ESC_BACKSLASH | ESC_SEMI);
        assert_eq!(a[10].kind, Kind::Symbol);
        assert_eq!(a[12].kind, Kind::EscSemi);
        let r: Vec<Option<Restored>> = a[4..].iter().map(restored).collect();
        assert_eq!(
            r,
            [
                Some(Restored::Symbol("set".into())),
                Some(Restored::Float(9.0)),
                Some(Restored::Float(9.0)),
                Some(Restored::Float(9.0)),
                Some(Restored::Symbol(";".into())),
                Some(Restored::Float(1.0)),
                Some(Restored::Symbol(",".into())),
                Some(Restored::Float(2.0)),
                Some(Restored::Semi),
                Some(Restored::Symbol("x".into())),
            ]
        );
    }

    /// Pd's other escapes keep their loaded meaning under [`restore_raw`]: `\;` / `\,` separators, `\$1` an
    /// argument, `\\\$1` the plain symbol `$1`, an unescaped file `$1` a dollar, `foo\;bar` one symbol.
    #[test]
    fn restore_raw_follows_binbuf_restore() {
        assert_eq!(restore_raw("\\\\\\;"), Some(Restored::Symbol(";".into())));
        assert_eq!(restore_raw("\\\\\\,"), Some(Restored::Symbol(",".into())));
        assert_eq!(restore_raw("\\;"), Some(Restored::Semi));
        assert_eq!(restore_raw("\\,"), Some(Restored::Comma));
        assert_eq!(restore_raw("\\$1"), Some(Restored::Dollar(1)));
        assert_eq!(
            restore_raw("\\$0-t"),
            Some(Restored::DollSym("$0-t".into()))
        );
        assert_eq!(restore_raw("\\\\\\$1"), Some(Restored::Symbol("$1".into())));
        assert_eq!(restore_raw("$1"), Some(Restored::Dollar(1)));
        assert_eq!(
            restore_raw("\\\\$1"),
            Some(Restored::DollSym("\\$1".into()))
        );
        assert_eq!(
            restore_raw("foo\\;bar"),
            Some(Restored::Symbol("foo;bar".into()))
        );
        assert_eq!(restore_raw("a\\ b"), Some(Restored::Symbol("a b".into())));
        assert_eq!(restore_raw("-1.5"), Some(Restored::Float(-1.5)));
        assert_eq!(restore_raw("inf"), Some(Restored::Symbol("inf".into())));
        // not one atom
        assert_eq!(restore_raw(";"), None);
        assert_eq!(restore_raw("a b"), None);
        assert_eq!(restore_raw(""), None);
    }

    /// An object argument with an escaped space among other escapes (`x\ y\;%d` in the file, `x y\;%d` as the
    /// patch keeps it) loses every escape, as `binbuf_text` + `binbuf_restore` take them off; `\\\,` is the plain `,`.
    #[test]
    fn restore_arg_reads_an_escaped_space_with_other_escapes() {
        assert_eq!(
            restore_arg("x y\\;%d"),
            Some(Restored::Symbol("x y;%d".into()))
        );
        assert_eq!(
            restore_arg("x %d\\,y"),
            Some(Restored::Symbol("x %d,y".into()))
        );
        assert_eq!(restore_arg("a b"), Some(Restored::Symbol("a b".into())));
        assert_eq!(
            restore_arg("x\\\\\\,y"),
            Some(Restored::Symbol("x,y".into()))
        );
        assert_eq!(
            restore_arg("\\\\\\$0-c"),
            Some(Restored::Symbol("$0-c".into()))
        );
        // The file's `a\\\ b`: `binbuf_text` reads `a\ b`, whose backslash `binbuf_restore` takes off.
        assert_eq!(restore_arg("a\\\\ b"), Some(Restored::Symbol("a b".into())));
        assert_eq!(
            restore_arg("\\$1 x"),
            Some(Restored::DollSym("$1 x".into()))
        );
    }

    #[test]
    fn escaped_whitespace_stays_in_the_atom() {
        let t = toks("#X array test\\ ing 10 float 3;");
        assert_eq!(t[2].text, "test ing");
        assert_eq!(t[2].esc, ESC_SPACE);
        assert_eq!(t[3].kind, Kind::Float(10.0));
        let tab = one("a\\\tb");
        assert_eq!(tab.text, "a\tb");
        assert_eq!(tab.esc, ESC_SPACE);
        let nl = one("a\\\nb");
        assert_eq!(nl.text, "a\nb");
    }

    #[test]
    fn escape_other() {
        let t = one("\\x");
        assert_eq!(t.text, "x");
        assert_eq!(t.esc, ESC_OTHER);
    }

    #[test]
    fn dangling_escape_is_an_error() {
        let l = lex(b"#X obj 1 2 foo\\");
        assert_eq!(l.tokens.last().unwrap().text, "foo");
        assert_eq!(l.diags.len(), 1);
        assert_eq!(l.diags[0].code, "dangling-escape");
        assert_eq!(l.diags[0].severity, Severity::Error);
        assert_eq!((l.diags[0].pos.line, l.diags[0].pos.col), (1, 15));
    }

    // ---- positions + diagnostics ----
    #[test]
    fn positions_lines_cols_offsets() {
        let src = b"#N canvas 0 0 1 1 10;\r\n#X obj 15 \n  20 osc~ 440;\n";
        let t = lex(src).tokens;
        let osc = t.iter().find(|t| t.text == "osc~").unwrap();
        assert_eq!((osc.start.line, osc.start.col), (3, 6));
        assert_eq!(osc.raw(src), "osc~");
        let x = t.iter().find(|t| t.text == "#X").unwrap();
        assert_eq!((x.start.line, x.start.col, x.start.offset), (2, 1, 23));
        let semi = t.iter().filter(|t| t.kind == Kind::Semi).nth(1).unwrap();
        assert_eq!((semi.start.line, semi.start.col), (3, 14));
    }

    #[test]
    fn diag_renders_clang_style() {
        let (_, d) = lex_records(b"#N canvas 0 0 1 1 10;\n#X obj 1 2 osc~");
        assert_eq!(d.len(), 1);
        assert_eq!(
            d[0].render("p.pd"),
            "p.pd:2:1: error: record is not terminated by `;`"
        );
    }

    #[test]
    fn long_atom_warns_once_and_stays_whole() {
        let s = "x".repeat(MAXPDSTRING + 5);
        let l = lex(s.as_bytes());
        assert_eq!(l.tokens.len(), 1);
        assert_eq!(l.tokens[0].text.len(), MAXPDSTRING + 5);
        assert_eq!(l.diags.len(), 1);
        assert_eq!(l.diags[0].code, "long-atom");
    }

    // ---- records + width ----
    #[test]
    fn records_and_width_suffix() {
        let src = b"#N canvas 0 0 1 1 10;\n#X obj 172 79 t b b, f 22;\n#X msg 1 2 hi, f 9;\n";
        let (r, d) = lex_records(src);
        assert!(d.is_empty(), "{:?}", d);
        assert_eq!(r.len(), 3);
        assert_eq!(r[1].width, Some(22));
        assert_eq!(r[1].atoms.len(), 7);
        assert_eq!(r[1].text(6), Some("b"));
        assert_eq!(r[2].width, Some(9));
        assert_eq!(r[0].width, None);
        assert!(r.iter().all(|r| r.terminated));
        assert_eq!((r[1].start.line, r[1].start.col), (2, 1));
    }

    #[test]
    fn not_a_width_suffix() {
        // `, f x` / `, g 3` / `\, f 3` are not widths; inner unescaped commas warn.
        for src in [
            &b"#X obj 1 2 t b, f x;"[..],
            &b"#X obj 1 2 t b, g 3;"[..],
            &b"#X obj 1 2 t b, f 3.5;"[..],
        ] {
            let (r, d) = lex_records(src);
            assert_eq!(r[0].width, None, "{:?}", String::from_utf8_lossy(src));
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].code, "inner-comma");
        }
        let (r, d) = lex_records(b"#X msg 1 2 a \\, f 3;");
        assert_eq!(r[0].width, None);
        assert!(d.is_empty());
        assert_eq!(r[0].atoms[5].kind, Kind::EscComma);
    }

    #[test]
    fn multi_line_record_and_empty_record() {
        let (r, d) = lex_records(b"#X obj 1 2\n  osc~\n 440;\n;\n");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].atoms.len(), 6);
        assert!(r[1].atoms.is_empty());
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code, "empty-record");
    }

    #[test]
    fn message_box_record() {
        let (r, _) = lex_records(b"#X msg 15 33 set \\$1 \\, bang \\; other 2;");
        let k: Vec<Kind> = r[0].atoms[4..].iter().map(|t| t.kind.clone()).collect();
        assert_eq!(
            k,
            vec![
                Kind::Symbol,
                Kind::Dollar(1),
                Kind::EscComma,
                Kind::Symbol,
                Kind::EscSemi,
                Kind::Symbol,
                Kind::Float(2.0)
            ]
        );
    }

    // ---------------------------------------------------------------------------------
    // The step-4 proof driver. Run in the container:
    //   cargo test --lib -- --ignored corpus_driver --nocapture
    // with PDLEX_MANIFEST (default crates/pdlang-front/testdata/parser/manifest.tsv) and
    // PDLEX_REPORT (where to write the full report).
    // ---------------------------------------------------------------------------------
    use crate::pdparse;
    use crate::pdtree::Reading;
    use std::collections::BTreeMap;

    #[derive(Debug, Clone, PartialEq)]
    struct PNode {
        kind: pdparse::NodeKind,
        name: String,
        args: Vec<pdparse::Arg>,
        body: Vec<String>,
    }

    /// What `pdparse`'s FLAT rule predicts from pdlex records (raw token text, its f64 rule).
    struct Pred {
        nodes: Vec<PNode>,
        /// per node: canvas depth of the record that created it (1 = root)
        depth: Vec<u32>,
        edges: Vec<pdparse::Edge>,
        ignored: usize,
        canvases: usize,
    }

    fn raw_arg(t: &Token, src: &[u8]) -> pdparse::Arg {
        let r = t.raw(src).into_owned();
        match r.parse::<f64>() {
            Ok(n) => pdparse::Arg::Num(n),
            Err(_) => pdparse::Arg::Sym(r),
        }
    }

    fn predict(recs: &[Record], src: &[u8], nested: bool) -> Pred {
        let mut p = Pred {
            nodes: Vec::new(),
            depth: Vec::new(),
            edges: Vec::new(),
            ignored: 0,
            canvases: 0,
        };
        let mut depth = 0u32;
        for r in recs {
            let a = &r.atoms;
            if a.is_empty() {
                continue;
            }
            let raw = |i: usize| a.get(i).map(|t| t.raw(src).into_owned());
            match raw(0).as_deref() {
                Some("#N") => {
                    p.canvases += 1;
                    depth += 1;
                }
                Some("#A") => p.ignored += 1,
                Some("#X") => {
                    let sel = raw(1).unwrap_or_default();
                    let push = |p: &mut Pred, n: PNode, d: u32| {
                        p.nodes.push(n);
                        p.depth.push(d);
                    };
                    match sel.as_str() {
                        "obj" => {
                            let name = raw(4).unwrap_or_default();
                            let args = a.iter().skip(5).map(|t| raw_arg(t, src)).collect();
                            // `loadbang` / `r __hv_init` keep raw tokens (pdparse).
                            let hv_init = pdparse::keeps_hv_init_raw(
                                &name,
                                a.get(5).map(|t| t.raw(src).into_owned()).as_deref(),
                            );
                            let body =
                                if (name == "dac~" || name == "print" || hv_init) && a.len() > 5 {
                                    a[5..].iter().map(|t| t.raw(src).into_owned()).collect()
                                } else {
                                    Vec::new()
                                };
                            push(
                                &mut p,
                                PNode {
                                    kind: pdparse::NodeKind::Object,
                                    name,
                                    args,
                                    body,
                                },
                                depth,
                            );
                        }
                        "connect" => {
                            let f = |i: usize| raw(i).and_then(|s| s.parse::<usize>().ok());
                            if let (Some(s), Some(so), Some(d), Some(di)) = (f(2), f(3), f(4), f(5))
                            {
                                p.edges.push(pdparse::Edge {
                                    src_node: s,
                                    src_outlet: so,
                                    dst_node: d,
                                    dst_inlet: di,
                                });
                            }
                        }
                        // pdparse's node rule: hvcc's reading of the box-index rule.
                        s if !crate::pdtree::boxindex::takes_node(s, Reading::Hvcc) => {
                            p.ignored += 1
                        }
                        _ => {
                            let d = depth;
                            if sel == "restore" {
                                depth = depth.saturating_sub(1);
                            }
                            let hv = nested
                                && sel == "restore"
                                && a.len() == 7
                                && raw(4).as_deref() == Some("pd")
                                && raw(5).as_deref() == Some("@hv_obj")
                                && pdparse::HV_OBJ_COLLAPSED.contains(&raw(6).unwrap().as_str());
                            let n = if hv {
                                PNode {
                                    kind: pdparse::NodeKind::Object,
                                    name: format!("@hv_obj {}", raw(6).unwrap()),
                                    args: Vec::new(),
                                    body: Vec::new(),
                                }
                            } else {
                                PNode {
                                    kind: pdparse::NodeKind::Placeholder,
                                    name: sel.clone(),
                                    args: Vec::new(),
                                    body: if sel == "msg" {
                                        a.iter().skip(4).map(|t| t.raw(src).into_owned()).collect()
                                    } else {
                                        Vec::new()
                                    },
                                }
                            };
                            // a restore belongs to the PARENT canvas
                            push(
                                &mut p,
                                n,
                                if sel == "restore" {
                                    d.saturating_sub(1)
                                } else {
                                    d
                                },
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        p
    }

    fn arg_eq(a: &pdparse::Arg, b: &pdparse::Arg) -> bool {
        match (a, b) {
            (pdparse::Arg::Num(x), pdparse::Arg::Num(y)) => {
                x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan())
            }
            (pdparse::Arg::Sym(x), pdparse::Arg::Sym(y)) => x == y,
            _ => false,
        }
    }

    fn node_eq(a: &PNode, b: &pdparse::Node) -> bool {
        a.kind == b.kind
            && a.name == b.name
            && a.body == b.body
            && a.args.len() == b.args.len()
            && a.args.iter().zip(&b.args).all(|(x, y)| arg_eq(x, y))
    }

    fn node_key(
        kind: pdparse::NodeKind,
        name: &str,
        args: &[pdparse::Arg],
        body: &[String],
    ) -> String {
        let a: Vec<String> = args
            .iter()
            .map(|a| match a {
                pdparse::Arg::Num(x) => format!("N{:x}", x.to_bits()),
                pdparse::Arg::Sym(s) => format!("S{}", s),
            })
            .collect();
        format!("{:?}|{}|{}|{}", kind, name, a.join(" "), body.join(" "))
    }

    /// A manifest path as a file: a leading `$NAME/` or `${NAME}/` from the environment (an unset NAME panics,
    /// naming it), else relative to the repository root.
    fn manifest_file(p: &str) -> std::path::PathBuf {
        if let Some(rest) = p.strip_prefix('$') {
            let (name, tail) = match rest.strip_prefix('{') {
                Some(r) => r.split_once('}').unwrap_or((r, "")),
                None => rest.split_at(rest.find('/').unwrap_or(rest.len())),
            };
            let root = std::env::var(name).unwrap_or_else(|_| panic!("{p}: {name} is not set"));
            return std::path::PathBuf::from(format!("{root}{tail}"));
        }
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(p)
    }

    #[test]
    #[ignore]
    fn corpus_driver() {
        let ev = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/parser");
        let manifest = std::env::var("PDLEX_MANIFEST")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| ev.join("manifest.tsv"));
        let pyl = manifest.with_file_name("py_lex.tsv");
        let mut py: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        if let Ok(t) = std::fs::read_to_string(&pyl) {
            for l in t.lines().filter(|l| !l.starts_with('#')) {
                let f: Vec<&str> = l.split('\t').collect();
                py.insert(
                    f[0].to_string(),
                    f[1..].iter().map(|x| x.parse().unwrap()).collect(),
                );
            }
        }
        let list = std::fs::read_to_string(&manifest).expect("manifest");
        let mut rep: Vec<String> = Vec::new();
        let mut files = 0usize;
        let (mut nrec, mut ntok, mut nsemi) = (0usize, 0usize, 0usize);
        let mut kinds: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut panics = 0usize;
        let mut missing: Vec<String> = Vec::new();
        let mut py_mismatch = 0usize;
        let mut diag_lines: Vec<String> = Vec::new();
        let mut diag_count: BTreeMap<String, usize> = BTreeMap::new();
        // differential
        let mut d_accept = 0usize;
        let mut d_reject: Vec<String> = Vec::new();
        let mut d_flat_ident = 0usize;
        let mut d_flat_diff: Vec<String> = Vec::new();
        let mut d_nested_ident = 0usize;
        let mut d_nested_diff: Vec<String> = Vec::new();
        let mut flat_of_nested: Vec<String> = Vec::new();
        let mut classify_div: BTreeMap<String, usize> = BTreeMap::new();
        let mut classify_files: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for line in list
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let path = line.split('\t').next().unwrap().to_string();
            // scratch-resident entries (anchors, owl snapshot) vanish with their session:
            // count them instead of failing (regenerate with inventory.py).
            let src = match std::fs::read(manifest_file(&path)) {
                Ok(s) => s,
                Err(_) => {
                    missing.push(path);
                    continue;
                }
            };
            files += 1;
            let res = std::panic::catch_unwind(|| lex_records(&src));
            let (recs, diags) = match res {
                Ok(v) => v,
                Err(_) => {
                    panics += 1;
                    rep.push(format!("PANIC {}", path));
                    continue;
                }
            };
            let lx = lex(&src);
            let semis = lx.tokens.iter().filter(|t| t.kind == Kind::Semi).count();
            let commas = lx.tokens.iter().filter(|t| t.kind == Kind::Comma).count();
            let atoms = lx.tokens.len() - semis;
            for t in &lx.tokens {
                let k = match t.kind {
                    Kind::Float(_) => "float",
                    Kind::Symbol => "symbol",
                    Kind::Dollar(_) => "dollar",
                    Kind::DollSym => "dollsym",
                    Kind::Semi => "semi",
                    Kind::Comma => "comma",
                    Kind::EscSemi => "esc-semi",
                    Kind::EscComma => "esc-comma",
                };
                *kinds.entry(k).or_default() += 1;
            }
            nrec += recs.len();
            ntok += lx.tokens.len();
            nsemi += semis;
            match py.get(&path) {
                Some(v) if v == &vec![recs.len(), atoms, semis, commas] => {}
                other => {
                    py_mismatch += 1;
                    rep.push(format!(
                        "PY-MISMATCH {} rust=[{} {} {} {}] py={:?}",
                        path,
                        recs.len(),
                        atoms,
                        semis,
                        commas,
                        other
                    ));
                }
            }
            for d in &diags {
                diag_lines.push(d.render(&path));
                *diag_count.entry(d.code.to_string()).or_default() += 1;
            }
            // ---- differential vs pdparse ----
            let text = String::from_utf8_lossy(&src).into_owned();
            let parsed = std::panic::catch_unwind(|| pdparse::parse_patch(&text));
            let p = match parsed {
                Ok(Ok(p)) => p,
                Ok(Err(e)) => {
                    d_reject.push(format!("{}: {}", path, e));
                    continue;
                }
                Err(_) => {
                    d_reject.push(format!("{}: pdparse PANICKED", path));
                    continue;
                }
            };
            d_accept += 1;
            let nested = !p.nesting.is_empty();
            let pr = predict(&recs, &src, nested);
            // classification: pdparse's f64 rule vs Pd's rule, for every obj arg atom
            for r in &recs {
                if r.atoms.len() > 5 && r.text(0) == Some("#X") && r.text(1) == Some("obj") {
                    for t in &r.atoms[5..] {
                        let rawt = t.raw(&src).into_owned();
                        let rust_num = rawt.parse::<f64>().is_ok();
                        let pd_num = matches!(t.kind, Kind::Float(_));
                        if rust_num != pd_num {
                            let key = format!(
                                "{} `{}` (pdparse {}, Pd {})",
                                if rust_num { "num-vs-sym" } else { "sym-vs-num" },
                                rawt,
                                if rust_num { "Num" } else { "Sym" },
                                if pd_num { "float" } else { "symbol" }
                            );
                            *classify_div.entry(key.clone()).or_default() += 1;
                            classify_files.entry(key).or_default().push(path.clone());
                        }
                    }
                }
            }
            if !nested {
                if pr.canvases > 1 {
                    flat_of_nested.push(path.clone());
                }
                let mut why: Vec<String> = Vec::new();
                if pr.nodes.len() != p.nodes.len() {
                    why.push(format!("nodes {} vs {}", pr.nodes.len(), p.nodes.len()));
                }
                for (i, (a, b)) in pr.nodes.iter().zip(&p.nodes).enumerate() {
                    if b.index != i || !node_eq(a, b) {
                        why.push(format!("node {}: pdlex {:?} vs pdparse {:?}", i, a, b));
                    }
                }
                if pr.edges != p.edges {
                    why.push(format!("edges {} vs {}", pr.edges.len(), p.edges.len()));
                }
                if pr.ignored != p.ignored_records {
                    why.push(format!("ignored {} vs {}", pr.ignored, p.ignored_records));
                }
                if why.is_empty() {
                    d_flat_ident += 1;
                } else {
                    d_flat_diff.push(format!("{}\n    {}", path, why.join("\n    ")));
                }
            } else {
                // flattened by pdparse: compare node MULTISETS; pdparse drops
                // the child canvases' inlet / outlet objects and renumbers.
                let mut want: BTreeMap<String, i64> = BTreeMap::new();
                for (n, d) in pr.nodes.iter().zip(&pr.depth) {
                    if *d > 1
                        && n.kind == pdparse::NodeKind::Object
                        && (n.name == "inlet" || n.name == "outlet")
                    {
                        continue;
                    }
                    *want
                        .entry(node_key(n.kind, &n.name, &n.args, &n.body))
                        .or_default() += 1;
                }
                for n in &p.nodes {
                    *want
                        .entry(node_key(n.kind, &n.name, &n.args, &n.body))
                        .or_default() -= 1;
                }
                let bad: Vec<String> = want
                    .iter()
                    .filter(|(_, v)| **v != 0)
                    .map(|(k, v)| format!("{:+} {}", v, k))
                    .collect();
                if bad.is_empty() {
                    d_nested_ident += 1;
                } else {
                    d_nested_diff.push(format!("{}\n    {}", path, bad.join("\n    ")));
                }
            }
        }
        let mut s: Vec<String> = Vec::new();
        s.push("# pdlex corpus driver -- tokenizer proof + differential vs pdparse".into());
        s.push(format!("manifest: {}", manifest.display()));
        s.push(format!(
            "lex: files={} records={} tokens={} (semis={}) panics={} py_lex_mismatch={} missing={}",
            files,
            nrec,
            ntok,
            nsemi,
            panics,
            py_mismatch,
            missing.len()
        ));
        for m in &missing {
            s.push(format!("  MISSING {}", m));
        }
        s.push(format!("token kinds: {:?}", kinds));
        s.push(format!(
            "diagnostics: {} {:?}",
            diag_lines.len(),
            diag_count
        ));
        for d in &diag_lines {
            s.push(format!("  {}", d));
        }
        s.push(format!(
            "differential: pdparse accepts {} / {} files (rejects {})",
            d_accept,
            files,
            d_reject.len()
        ));
        s.push(format!(
            "  flat parses: identical={} different={}",
            d_flat_ident,
            d_flat_diff.len()
        ));
        s.push(format!(
            "  flattened (pdparse nesting): node-multiset identical={} different={}",
            d_nested_ident,
            d_nested_diff.len()
        ));
        s.push(format!(
            "  pdparse FLAT parse of a multi-canvas file (sub-canvas nodes share the root ordinal): {}",
            flat_of_nested.len()
        ));
        s.push(format!(
            "  obj-arg classification divergence (pdparse f64 rule vs Pd's float rule): {} distinct",
            classify_div.len()
        ));
        for (k, v) in &classify_div {
            let f = &classify_files[k];
            s.push(format!("    {} x{}  e.g. {}", k, v, f[0]));
        }
        s.push("## flat differences".into());
        s.extend(d_flat_diff.iter().cloned());
        s.push("## flattened differences".into());
        s.extend(d_nested_diff.iter().cloned());
        s.push("## pdparse flat parse of multi-canvas files".into());
        s.extend(flat_of_nested.iter().cloned());
        s.push("## pdparse rejects".into());
        s.extend(d_reject.iter().cloned());
        s.extend(rep.iter().cloned());
        let txt = s.join("\n") + "\n";
        if let Ok(out) = std::env::var("PDLEX_REPORT") {
            std::fs::write(out, &txt).expect("write report");
        }
        for l in s.iter().take(12) {
            println!("{}", l);
        }
        assert_eq!(panics, 0, "lexer panicked");
        assert_eq!(py_mismatch, 0, "rust lexer != python port");
    }

    // ---- Diag's warning form, and the differential helpers on small patches ----

    #[test]
    fn diag_warning_renders_and_display_is_input() {
        let l = lex(b"#X obj 1 2 f $1;");
        assert_eq!(l.diags.len(), 1);
        let d = &l.diags[0];
        let want_tail =
            "1:14: warning: unescaped `$1` in a patch file: Pd expands it when the FILE is loaded \
                         (Pd saves argument references as `\\$N`)";
        assert_eq!(d.render("p.pd"), format!("p.pd:{}", want_tail));
        // Display is the render with the file name `<input>`
        assert_eq!(d.to_string(), format!("<input>:{}", want_tail));
    }

    /// `predict` (pdparse's flat rule read from pdlex records) agrees with `pdparse::parse_patch` node for node,
    /// edge for edge and on the ignored-record count, as `corpus_driver` checks over the whole corpus.
    #[test]
    fn flat_prediction_matches_pdparse() {
        let src: &[u8] = b"#N canvas 0 0 450 300 12;\n\
            #X obj 10 10 osc~ 440 0.5 -3 1e2 +1 abc;\n\
            #X obj 10 40 *~ 0.1;\n\
            #X obj 10 70 dac~ 1 2;\n\
            #X obj 90 10 loadbang;\n\
            #X obj 90 40 print hello world;\n\
            #X msg 90 70 set \\$1 \\, bang;\n\
            #X text 90 130 a comment;\n\
            #X array tab 4 float 2;\n\
            #A 0 1 2 3 4;\n\
            #X coords 0 1 4 -1 200 140 1;\n\
            #X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n\
            #X connect 1 0 2 1;\n\
            #X connect 3 0 5 0;\n";
        let (recs, diags) = lex_records(src);
        assert!(diags.is_empty(), "{:?}", diags);
        let text = String::from_utf8_lossy(src).into_owned();
        let p = pdparse::parse_patch(&text).expect("pdparse accepts the patch");
        assert!(p.nesting.is_empty());
        let pr = predict(&recs, src, false);
        assert_eq!(pr.canvases, 1);
        assert_eq!(pr.nodes.len(), p.nodes.len());
        for (i, (a, b)) in pr.nodes.iter().zip(&p.nodes).enumerate() {
            assert_eq!(b.index, i);
            assert!(
                node_eq(a, b),
                "node {}: pdlex {:?} vs pdparse {:?}",
                i,
                a,
                b
            );
            assert_eq!(
                node_key(a.kind, &a.name, &a.args, &a.body),
                node_key(b.kind, &b.name, &b.args, &b.body)
            );
        }
        assert_eq!(pr.edges, p.edges);
        assert_eq!(pr.edges.len(), 4);
        assert_eq!(pr.ignored, p.ignored_records);
        // the obj args: Rust's f64 rule (pdparse's), so `+1` is a number there although Pd reads a symbol
        let osc = &pr.nodes[0];
        assert_eq!(osc.name, "osc~");
        assert_eq!(osc.args.len(), 6);
        assert!(arg_eq(&osc.args[4], &pdparse::Arg::Num(1.0)));
        assert!(arg_eq(&osc.args[5], &pdparse::Arg::Sym("abc".into())));
        assert!(!arg_eq(&osc.args[5], &pdparse::Arg::Num(1.0)));
        assert!(arg_eq(
            &pdparse::Arg::Num(f64::NAN),
            &pdparse::Arg::Num(f64::NAN)
        ));
        // `dac~`, `print` and `loadbang`-style objects keep their raw tokens as the body
        assert_eq!(pr.nodes[2].body, vec!["1", "2"]);
        assert_eq!(pr.nodes[4].body, vec!["hello", "world"]);
        // a message box keeps its raw text from the 5th atom
        assert_eq!(pr.nodes[5].kind, pdparse::NodeKind::Placeholder);
        assert_eq!(pr.nodes[5].body, vec!["set", "\\$1", "\\,", "bang"]);
    }

    /// `#X declare` / `#X f` take no node (the box-index rule), in the prediction as in pdparse.
    #[test]
    fn declare_and_width_records_take_no_node() {
        let src: &[u8] =
            b"#N canvas 0 0 450 300 12;\n#X declare -path lib;\n#X obj 1 2 t b b;\n#X f 22;\n";
        let (recs, _) = lex_records(src);
        let pr = predict(&recs, src, false);
        let text = String::from_utf8_lossy(src).into_owned();
        let p = pdparse::parse_patch(&text).expect("pdparse accepts the patch");
        assert_eq!(pr.nodes.len(), 1);
        assert_eq!(p.nodes.len(), 1);
        assert_eq!(pr.ignored, 2);
        assert_eq!(pr.ignored, p.ignored_records);
    }

    /// A control sub-patch: pdparse flattens it, so the comparison is of node multisets with the child canvas's
    /// inlet / outlet objects left out (as `corpus_driver` does); a `restore` belongs to the parent canvas.
    #[test]
    fn nested_prediction_matches_pdparse_as_a_multiset() {
        let src: &[u8] = b"#N canvas 0 0 450 300 12;\n\
            #X obj 10 10 metro 100;\n\
            #N canvas 0 0 200 200 sub 0;\n\
            #X obj 10 10 inlet;\n\
            #X obj 10 40 + 1;\n\
            #X obj 10 70 outlet;\n\
            #X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n\
            #X restore 10 40 pd sub;\n\
            #X obj 10 70 print;\n\
            #X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n";
        let (recs, diags) = lex_records(src);
        assert!(diags.is_empty(), "{:?}", diags);
        let text = String::from_utf8_lossy(src).into_owned();
        let p = pdparse::parse_patch(&text).expect("pdparse accepts the patch");
        let nested = !p.nesting.is_empty();
        let pr = predict(&recs, src, nested);
        assert_eq!(pr.canvases, 2);
        assert_eq!(pr.depth, vec![1, 2, 2, 2, 1, 1]);
        let mut want: BTreeMap<String, i64> = BTreeMap::new();
        for (n, d) in pr.nodes.iter().zip(&pr.depth) {
            if *d > 1
                && n.kind == pdparse::NodeKind::Object
                && (n.name == "inlet" || n.name == "outlet")
            {
                continue;
            }
            *want
                .entry(node_key(n.kind, &n.name, &n.args, &n.body))
                .or_default() += 1;
        }
        for n in &p.nodes {
            *want
                .entry(node_key(n.kind, &n.name, &n.args, &n.body))
                .or_default() -= 1;
        }
        let bad: Vec<_> = want.iter().filter(|(_, v)| **v != 0).collect();
        assert!(bad.is_empty(), "pdlex vs pdparse multiset: {:?}", bad);
    }
}
