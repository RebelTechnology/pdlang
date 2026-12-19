//! The `expr` / `expr~` box grammar of `docs/DESIGN-parser.md`
//! section 3, parsed by hand-written precedence climbing (section 3.3) with the two precedence
//! profiles of section 3.2 as DATA ([`level`]):
//!
//! * [`Profile::HvccSignal`] -- hvcc's `expr~` PEG (`hvcc/generators/ir2c/expr/expr_arpeggio_grammar.py`):
//!   `< >` is its own level, tighter than `<= >=`; numbers are `D+` or `D+.D+` only.
//! * [`Profile::Control`] -- control `expr` (hvcc compiles the box text as ONE C expression,
//!   `ControlExpr.py`) and Pd's `x_vexp`: C's single comparison level and C's literals.
//!
//! The lexer runs over the box's atoms joined by single spaces (atom boundaries do not delimit expr
//! tokens: `$f1*2` is one Pd atom). Every token keeps its [`Loc`] (atom index, byte offset in the
//! RAW atom text, escapes included), which the driver maps back to file:line:col through the
//! atom table. Constructs hvcc lacks (`$s`, `$x` / `$y` history, tables, `=` stores, strings) are
//! parse-level diagnostics naming the construct, not grammar holes. Vanilla Pd's control `expr` (libpd / pdlang
//! mode, [`parse_box_pd`]) also takes a bare name, Pd's `value` variable, and a whole-expression store `NAME = e`.
//!
//! [`cfold`] evaluates a parsed control expression with hvcc's C semantics (C's typing).

pub mod boxes;
pub mod cfold;
pub mod pdfold;
#[cfg(test)]
mod tests;

/// Which precedence ladder and literal syntax the box is parsed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// hvcc's `expr~` PEG [H22].
    HvccSignal,
    /// Control `expr` (C's grammar over hvcc's names [H24]); also Pd's ladder [P3].
    Control,
    /// Vanilla Pd's `expr~` (libpd / pdlang mode): x_vexp's one grammar, so [`Profile::Control`]'s ladder
    /// and literals, with `$v` signal variables.
    PdSignal,
    /// Vanilla Pd's `fexpr~` (libpd / pdlang mode): [`Profile::PdSignal`]'s
    /// grammar with `$xN` / `$yN` (and `$x` / `$y` for `$x1` / `$y1`, x_vexp.c:1981-2012) and their index
    /// `$xN[e]` / `$yN[e]` ([`Ex::Var`]'s `idx`) in place of `$v` (Pd: "$v? works only for expr~").
    PdFexpr,
}

impl Profile {
    /// Whether the profile reads C's ladder and literals (control `expr`, Pd's `expr~`).
    fn c_like(self) -> bool {
        self != Profile::HvccSignal
    }
}

/// Where a token starts: the box atom (0 = the first argument after the class) and the byte offset
/// in that atom's raw text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loc {
    pub atom: usize,
    pub off: usize,
}

/// A parse (or fold) diagnostic and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct ExprError {
    pub(crate) loc: Option<Loc>,
    pub msg: String,
    /// The refusal's docs/DIAGNOSTICS.md code, kept by the `Diag` made of it; `None`: the driver names the text.
    pub code: Option<crate::diag::Code>,
}

impl ExprError {
    pub(crate) fn at(loc: Loc, msg: impl Into<String>) -> ExprError {
        ExprError {
            loc: Some(loc),
            msg: msg.into(),
            code: None,
        }
    }
    pub(crate) fn nowhere(msg: impl Into<String>) -> ExprError {
        ExprError {
            loc: None,
            msg: msg.into(),
            code: None,
        }
    }
    /// The token it points at, the location its [`render`](ExprError::render) marker writes.
    pub fn loc(&self) -> Option<Loc> {
        self.loc
    }
    /// The error with its code set.
    pub(crate) fn code(mut self, code: crate::diag::Code) -> ExprError {
        self.code = Some(code);
        self
    }
    /// The message with its position as a marker the driver reads (`[expr-at A:O]`).
    pub fn render(&self) -> String {
        match self.loc {
            Some(l) => format!("{} {}{}:{}]", self.msg, EXPR_AT, l.atom, l.off),
            None => self.msg.clone(),
        }
    }
}

/// The rendered text, its marker kept, with `expr_at` set to the marker's location and the error's code.
impl From<ExprError> for crate::diag::Diag {
    fn from(e: ExprError) -> crate::diag::Diag {
        let mut d = crate::diag::Diag::from(e.render());
        d.expr_at = e.loc;
        d.code = e.code;
        d
    }
}

/// The marker [`ExprError::render`] appends: `[expr-at <atom>:<offset>]`.
pub(crate) const EXPR_AT: &str = "[expr-at ";

/// A `$v` in an `fexpr~` (Pd's syntax error, x_vexp.c:1972-1980).
pub const FEXPR_NO_V: &str =
    "`$v` (signal) variables work only in an `expr~` (vanilla Pd: \"$v? works only for \
     expr~\", a syntax error); an `fexpr~` reads its signal inlets as `$x`";

/// `$x1` after a bare `$y` in an `fexpr~`. Vanilla Pd's lexer gives inlet 1 the type of a bare `$y`
/// (ET_YO, x_vexp.c:1996-2007) and refuses a later `$x1` (ET_XI) for it (x_vexp.c:2074-2084).
pub(crate) const FEXPR_ONE_TYPE: &str = "`$x1` after a bare `$y` (no number): vanilla Pd gives inlet 1 the type of the \
     bare `$y` and refuses the box (\"expr: syntax error: inlets can only have one type\"); write `$y1` for the \
     bare `$y`";

/// Strip a trailing [`EXPR_AT`] marker: (message without it, the location).
pub fn split_expr_at(msg: &str) -> (String, Option<Loc>) {
    if let Some(i) = msg.rfind(EXPR_AT) {
        let tail = &msg[i + EXPR_AT.len()..];
        if let Some(end) = tail.find(']') {
            if let Some((a, o)) = tail[..end].split_once(':') {
                if let (Ok(atom), Ok(off)) = (a.parse(), o.parse()) {
                    let mut m = msg[..i].trim_end().to_string();
                    m.push_str(&tail[end + 1..]);
                    return (m, Some(Loc { atom, off }));
                }
            }
        }
    }
    (msg.to_string(), None)
}

/// `msg` without the [`EXPR_AT`] marker [`ExprError::render`] wrote for `loc` (its last one, and the spaces before
/// it), as [`split_expr_at`] drops it; `msg` as it is when it holds none.
pub fn without_expr_at(msg: &str, loc: Loc) -> String {
    let marker = format!("{}{}:{}]", EXPR_AT, loc.atom, loc.off);
    match msg.rfind(&marker) {
        Some(i) => format!("{}{}", msg[..i].trim_end(), &msg[i + marker.len()..]),
        None => msg.to_string(),
    }
}

/// A variable's kind letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    /// `$fN`: inlet N as a float.
    F,
    /// `$iN`: inlet N as an int.
    I,
    /// `$sN`: a symbol / table name (not in hvcc).
    S,
    /// `$vN`: a signal inlet (`expr~` / `fexpr~`).
    V,
    /// `$xN`: `fexpr~`'s input history (not in hvcc).
    X,
    /// `$yN`: `fexpr~`'s output history (not in hvcc).
    Y,
    /// A bare name, vanilla Pd's `value` variable (a pd-mode control `expr`, [`parse_box_pd`]): `n` is its
    /// 1-based index in [`ExprBox::names`]. It is no inlet.
    N,
}

impl VarKind {
    pub(crate) fn letter(self) -> char {
        match self {
            VarKind::F => 'f',
            VarKind::I => 'i',
            VarKind::S => 's',
            VarKind::V => 'v',
            VarKind::X => 'x',
            VarKind::Y => 'y',
            VarKind::N => 'n',
        }
    }
}

/// A binary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    LOr,
    LAnd,
    BOr,
    BXor,
    BAnd,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl BinOp {
    pub fn text(self) -> &'static str {
        use BinOp::*;
        match self {
            LOr => "||",
            LAnd => "&&",
            BOr => "|",
            BXor => "^",
            BAnd => "&",
            Eq => "==",
            Ne => "!=",
            Lt => "<",
            Gt => ">",
            Le => "<=",
            Ge => ">=",
            Shl => "<<",
            Shr => ">>",
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Mod => "%",
        }
    }
    fn of(s: &str) -> Option<BinOp> {
        use BinOp::*;
        Some(match s {
            "||" => LOr,
            "&&" => LAnd,
            "|" => BOr,
            "^" => BXor,
            "&" => BAnd,
            "==" => Eq,
            "!=" => Ne,
            "<" => Lt,
            ">" => Gt,
            "<=" => Le,
            ">=" => Ge,
            "<<" => Shl,
            ">>" => Shr,
            "+" => Add,
            "-" => Sub,
            "*" => Mul,
            "/" => Div,
            "%" => Mod,
            _ => return None,
        })
    }
}

/// The precedence level of `op` in `profile` (1 = loosest), DESIGN-parser.md section 3.2's table.
pub(crate) fn level(profile: Profile, op: BinOp) -> u8 {
    use BinOp::*;
    match (profile, op) {
        (_, LOr) => 1,
        (_, LAnd) => 2,
        (_, BOr) => 3,
        (_, BXor) => 4,
        (_, BAnd) => 5,
        (_, Eq | Ne) => 6,
        (Profile::HvccSignal, Le | Ge) => 7,
        (Profile::HvccSignal, Lt | Gt) => 8,
        (Profile::HvccSignal, Shl | Shr) => 9,
        (Profile::HvccSignal, Add | Sub) => 10,
        (Profile::HvccSignal, Mul | Div | Mod) => 11,
        (Profile::Control | Profile::PdSignal | Profile::PdFexpr, Lt | Gt | Le | Ge) => 7,
        (Profile::Control | Profile::PdSignal | Profile::PdFexpr, Shl | Shr) => 8,
        (Profile::Control | Profile::PdSignal | Profile::PdFexpr, Add | Sub) => 9,
        (Profile::Control | Profile::PdSignal | Profile::PdFexpr, Mul | Div | Mod) => 10,
    }
}

/// A unary operator (`+` only in the control / C profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    BNot,
    LNot,
    Plus,
}

/// A literal, typed as C types it: an integer literal is `int`, one with a dot or an exponent is
/// `double` (the expr~ profile has no exponent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lit {
    Int(i32),
    Dbl(f64),
}

/// One expression node.
#[derive(Clone, Debug, PartialEq)]
pub enum Ex {
    Num {
        lit: Lit,
        loc: Loc,
    },
    Var {
        kind: VarKind,
        n: u32,
        /// The index expression of `$xN[e]` / `$yN[e]` ([`Profile::PdFexpr`] only), `None` for a bare
        /// variable (Pd: `$xN` is `$xN[0]`, `$yN` is `$yN[-1]`).
        idx: Option<Box<Ex>>,
        loc: Loc,
    },
    Un {
        op: UnOp,
        e: Box<Ex>,
        loc: Loc,
    },
    Bin {
        op: BinOp,
        l: Box<Ex>,
        r: Box<Ex>,
        loc: Loc,
    },
    Call {
        f: &'static str,
        args: Vec<Ex>,
        loc: Loc,
    },
}

impl Ex {
    pub fn loc(&self) -> Loc {
        match self {
            Ex::Num { loc, .. }
            | Ex::Var { loc, .. }
            | Ex::Un { loc, .. }
            | Ex::Bin { loc, .. }
            | Ex::Call { loc, .. } => *loc,
        }
    }

    /// Fully parenthesised text (the tests' associativity probe).
    #[cfg(test)]
    pub(crate) fn sexp(&self) -> String {
        match self {
            Ex::Num {
                lit: Lit::Int(i), ..
            } => i.to_string(),
            Ex::Num {
                lit: Lit::Dbl(d), ..
            } => format!("{:?}", d),
            Ex::Var { kind, n, idx, .. } => match idx {
                Some(i) => format!("${}{}[{}]", kind.letter(), n, i.sexp()),
                None => format!("${}{}", kind.letter(), n),
            },
            Ex::Un { op, e, .. } => {
                let o = match op {
                    UnOp::Neg => "-",
                    UnOp::BNot => "~",
                    UnOp::LNot => "!",
                    UnOp::Plus => "+",
                };
                format!("({}{})", o, e.sexp())
            }
            Ex::Bin { op, l, r, .. } => format!("({} {} {})", l.sexp(), op.text(), r.sexp()),
            Ex::Call { f, args, .. } => format!(
                "{}({})",
                f,
                args.iter().map(Ex::sexp).collect::<Vec<_>>().join(", ")
            ),
        }
    }

    /// Visit every variable (kind, index).
    pub(crate) fn vars(&self, out: &mut Vec<(VarKind, u32, Loc)>) {
        match self {
            Ex::Var { kind, n, idx, loc } => {
                out.push((*kind, *n, *loc));
                if let Some(i) = idx {
                    i.vars(out);
                }
            }
            Ex::Num { .. } => {}
            Ex::Un { e, .. } => e.vars(out),
            Ex::Bin { l, r, .. } => {
                l.vars(out);
                r.vars(out);
            }
            Ex::Call { args, .. } => args.iter().for_each(|a| a.vars(out)),
        }
    }
}

/// The 47 function names of hvcc's expr grammar (`f_name`, `size` / `sum` commented out there) and
/// their arity.
pub(crate) const FUNCS: &[(&str, usize)] = &[
    ("abs", 1),
    ("acos", 1),
    ("acosh", 1),
    ("asin", 1),
    ("asinh", 1),
    ("atan", 1),
    ("atan2", 2),
    ("atanh", 1),
    ("cbrt", 1),
    ("ceil", 1),
    ("copysign", 2),
    ("cos", 1),
    ("cosh", 1),
    ("drem", 2),
    ("erf", 1),
    ("erfc", 1),
    ("exp", 1),
    ("expm1", 1),
    ("fact", 1),
    ("finite", 1),
    ("float", 1),
    ("floor", 1),
    ("fmod", 2),
    ("if", 3),
    ("imodf", 1),
    ("int", 1),
    ("isinf", 1),
    ("isnan", 1),
    ("ldexp", 2),
    ("ln", 1),
    ("log", 1),
    ("log10", 1),
    ("log1p", 1),
    ("max", 2),
    ("min", 2),
    ("modf", 1),
    ("pow", 2),
    ("remainder", 2),
    ("rint", 1),
    ("round", 1),
    ("nearbyint", 1),
    ("sin", 1),
    ("sinh", 1),
    ("sqrt", 1),
    ("tan", 1),
    ("tanh", 1),
    ("trunc", 1),
];

/// A parsed box: one expression per `\;`-separated part (one outlet each), and the inlet count
/// (the largest variable index, at least 1: hvcc's PdParser `max_inlet`, Pd's expr inlets).
#[derive(Clone, Debug, PartialEq)]
pub struct ExprBox {
    pub exprs: Vec<Ex>,
    pub inlets: usize,
    /// [`Profile::PdFexpr`] only, else false: Pd's lexer leaves inlet 1 typed ET_YO, i.e. the box's
    /// last bare `$x` / bare `$y` / `$x1` is a bare `$y` (x_vexp.c:1981-2007, 2074-2084). `expr_perform` then never
    /// saves inlet 1's block (x_vexp_if.c:540-542 copy only ET_XI inlets), so a `$x1[-k]` reaching before the
    /// block start reads the calloc'ed buffer: 0 (x_vexp_if.c:428-433, x_vexp.c:1811-1824).
    pub(crate) inlet1_y: bool,
    /// [`parse_box_pd`] only, else empty: the distinct bare names the box reads or stores, in text order
    /// ([`VarKind::N`] indexes it).
    pub names: Vec<String>,
    /// [`parse_box_pd`] only, else empty: per expression, the name (a 1-based [`ExprBox::names`] index) its top
    /// `NAME = e` stores into (Pd's `OP_STORE`, `max_ex_var_store`), `None` for a plain expression; the
    /// expression in [`ExprBox::exprs`] is then the stored `e`.
    pub stores: Vec<Option<u32>>,
}

/// hvcc's `MAX_EXPR_ARGS` (HvControlExpr.h; PdParser: "Heavy expr supports up to 100 variables").
pub const MAX_EXPR_ARGS: usize = 100;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(String),
    Var(VarKind, u32),
    Ident(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
    Semi,
    LBrack,
    RBrack,
    Assign,
    Str,
    End,
}

fn tok_text(t: &Tok) -> String {
    match t {
        Tok::Num(s) | Tok::Ident(s) => format!("`{}`", s),
        Tok::Var(k, n) => format!("`${}{}`", k.letter(), n),
        Tok::Op(o) => format!("`{}`", o),
        Tok::LParen => "`(`".into(),
        Tok::RParen => "`)`".into(),
        Tok::Comma => "`\\,`".into(),
        Tok::Semi => "`\\;`".into(),
        Tok::LBrack => "`[`".into(),
        Tok::RBrack => "`]`".into(),
        Tok::Assign => "`=`".into(),
        Tok::Str => "a string".into(),
        Tok::End => "the end of the box".into(),
    }
}

const OPS2: &[&str] = &["||", "&&", "==", "!=", "<=", ">=", "<<", ">>"];
const OPS1: &[&str] = &["|", "^", "&", "<", ">", "+", "-", "*", "/", "%", "~", "!"];

/// The joined box text: per char its location (a separator space belongs to the end of the atom
/// before it).
fn join(atoms: &[String]) -> Vec<(char, Loc)> {
    let mut out = Vec::new();
    for (a, s) in atoms.iter().enumerate() {
        if a > 0 {
            out.push((
                ' ',
                Loc {
                    atom: a - 1,
                    off: atoms[a - 1].len(),
                },
            ));
        }
        for (off, c) in s.char_indices() {
            out.push((c, Loc { atom: a, off }));
        }
    }
    out
}

/// The tokens, and ([`Profile::PdFexpr`]) the type Pd's lexer leaves on inlet 1 ([`ExprBox::inlet1_y`]).
fn lex(atoms: &[String], profile: Profile) -> Result<(Vec<(Tok, Loc)>, bool), ExprError> {
    let cs = join(atoms);
    let end = cs
        .last()
        .map(|(c, l)| Loc {
            atom: l.atom,
            off: l.off + c.len_utf8(),
        })
        .unwrap_or(Loc { atom: 0, off: 0 });
    let mut out = Vec::new();
    let mut i = 0;
    // [`Profile::PdFexpr`]: the type Pd's lexer has recorded for inlet 1 so far, in text order
    // across every expression of the box (`exp_var[0].ex_type`): a bare `$x` / `$y` sets it unchecked, `$x1`
    // sets it when unset and is refused when it is `$y`'s (x_vexp.c:1981-2007, 2074-2084).
    let mut inlet1: Option<VarKind> = None;
    let at = |i: usize| cs.get(i).map(|x| x.0);
    while i < cs.len() {
        let (c, loc) = cs[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // A backslash escapes the next char (`\,` `\;` `\$` in the file's text).
        let (c, adv) = if c == '\\' {
            match at(i + 1) {
                Some(n) => (n, 2),
                None => return Err(ExprError::at(loc, "a lone `\\` at the end of the box")),
            }
        } else {
            (c, 1)
        };
        if adv == 2 && !matches!(c, ',' | ';' | '$') {
            return Err(ExprError::at(
                loc,
                format!("the escape `\\{}` has no meaning in an expression", c),
            ));
        }
        let j = i + adv;
        match c {
            ',' => {
                out.push((Tok::Comma, loc));
                i = j;
            }
            ';' => {
                out.push((Tok::Semi, loc));
                i = j;
            }
            '(' => {
                out.push((Tok::LParen, loc));
                i = j;
            }
            ')' => {
                out.push((Tok::RParen, loc));
                i = j;
            }
            '[' => {
                out.push((Tok::LBrack, loc));
                i = j;
            }
            ']' => {
                out.push((Tok::RBrack, loc));
                i = j;
            }
            '"' => {
                out.push((Tok::Str, loc));
                i = j;
            }
            '$' => {
                let k =
                    match at(j) {
                        Some('f') => VarKind::F,
                        Some('i') => VarKind::I,
                        Some('s') => VarKind::S,
                        Some('v') => VarKind::V,
                        Some('x') => VarKind::X,
                        Some('y') => VarKind::Y,
                        _ => return Err(ExprError::at(
                            loc,
                            "`$` must start a variable `$f`, `$i`, `$s`, `$v`, `$x` or `$y` and \
                             its inlet number",
                        )),
                    };
                let mut e = j + 1;
                while at(e).is_some_and(|d| d.is_ascii_digit()) {
                    e += 1;
                }
                let digits: String = cs[j + 1..e].iter().map(|x| x.0).collect();
                let n: u32 = match digits.parse() {
                    Ok(n) if n >= 1 => n,
                    // Pd's `$x` / `$y` with no number is `$x1` / `$y1` (x_vexp.c:1981-2005).
                    _ if digits.is_empty()
                        && profile == Profile::PdFexpr
                        && matches!(k, VarKind::X | VarKind::Y) =>
                    {
                        1
                    }
                    _ => {
                        return Err(ExprError::at(
                            loc,
                            format!(
                                "the variable `${}` needs an inlet number 1 or more",
                                k.letter()
                            ),
                        ))
                    }
                };
                if profile == Profile::PdFexpr {
                    match k {
                        VarKind::X | VarKind::Y if digits.is_empty() => inlet1 = Some(k),
                        VarKind::X if n == 1 => {
                            if inlet1 == Some(VarKind::Y) {
                                return Err(ExprError::at(loc, FEXPR_ONE_TYPE));
                            }
                            inlet1 = Some(VarKind::X);
                        }
                        _ => {}
                    }
                }
                out.push((Tok::Var(k, n), loc));
                i = e;
            }
            d if d.is_ascii_digit() || (d == '.' && at(j).is_some_and(|x| x.is_ascii_digit())) => {
                // C's pp-number: digits, letters, `_`, `.`, and a sign after an exponent letter.
                let mut e = i;
                while let Some(x) = at(e) {
                    let prev = if e > i { at(e - 1) } else { None };
                    let sign = (x == '+' || x == '-')
                        && matches!(prev, Some('e' | 'E'))
                        && !cs[i..e].iter().any(|y| y.0 == 'x' || y.0 == 'X');
                    if x.is_ascii_alphanumeric() || x == '_' || x == '.' || sign {
                        e += 1;
                    } else {
                        break;
                    }
                }
                let text: String = cs[i..e].iter().map(|x| x.0).collect();
                if profile == Profile::HvccSignal {
                    // hvcc's PEG: `\d+\.\d+` | `\d+`, then the next token starts.
                    let b: Vec<char> = text.chars().collect();
                    let mut k = 0;
                    while k < b.len() && b[k].is_ascii_digit() {
                        k += 1;
                    }
                    if k > 0
                        && k < b.len()
                        && b[k] == '.'
                        && b.get(k + 1).is_some_and(|x| x.is_ascii_digit())
                    {
                        k += 1;
                        while k < b.len() && b[k].is_ascii_digit() {
                            k += 1;
                        }
                    }
                    if k == 0 || k < b.len() {
                        return Err(ExprError::at(
                            loc,
                            format!(
                                "the number `{}`: hvcc's expr~ grammar takes `D+` or `D+.D+` only \
                                 (no exponent, leading or trailing dot, hex)",
                                text
                            ),
                        ));
                    }
                }
                out.push((Tok::Num(text), loc));
                i = e;
            }
            a if a.is_ascii_alphabetic() || a == '_' => {
                let mut e = i;
                while at(e).is_some_and(|x| x.is_ascii_alphanumeric() || x == '_') {
                    e += 1;
                }
                out.push((Tok::Ident(cs[i..e].iter().map(|x| x.0).collect()), loc));
                i = e;
            }
            _ => {
                let two: String = [Some(c), at(j)].iter().flatten().collect();
                if let Some(o) = OPS2.iter().find(|o| **o == two) {
                    out.push((Tok::Op(o), loc));
                    i = j + 1;
                } else if c == '=' {
                    out.push((Tok::Assign, loc));
                    i = j;
                } else if let Some(o) = OPS1.iter().find(|o| o.starts_with(c)) {
                    out.push((Tok::Op(o), loc));
                    i = j;
                } else if c == '?' || c == ':' {
                    return Err(ExprError::at(
                        loc,
                        "the C conditional `?:` is not supported: use `if(c, a, b)`",
                    ));
                } else {
                    return Err(ExprError::at(
                        loc,
                        format!("the character `{}` is not part of the expr grammar", c),
                    ));
                }
            }
        }
    }
    out.push((Tok::End, end));
    Ok((out, inlet1 == Some(VarKind::Y)))
}

/// A C integer / floating literal (control profile) or hvcc's `D+` / `D+.D+` (expr~ profile).
fn literal(text: &str, loc: Loc, profile: Profile) -> Result<Lit, ExprError> {
    let bad = |why: &str| ExprError::at(loc, format!("the number `{}`: {}", text, why));
    let is_float = profile == Profile::HvccSignal && text.contains('.')
        || profile.c_like()
            && !text.starts_with("0x")
            && !text.starts_with("0X")
            && text.contains(['.', 'e', 'E']);
    if is_float {
        if text.ends_with(['f', 'F', 'l', 'L']) {
            return Err(bad("a C literal suffix is not supported"));
        }
        return text
            .parse::<f64>()
            .map(Lit::Dbl)
            .map_err(|_| bad("not a C floating literal"));
    }
    let (digits, radix) = if let Some(h) = text.strip_prefix("0x").or(text.strip_prefix("0X")) {
        (h, 16)
    } else if profile.c_like() && text.len() > 1 && text.starts_with('0') {
        (&text[1..], 8)
    } else {
        (text, 10)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        if digits.ends_with(['u', 'U', 'l', 'L']) {
            return Err(bad("a C literal suffix is not supported"));
        }
        return Err(bad("not a C integer literal"));
    }
    match i64::from_str_radix(digits, radix) {
        Ok(v) if v <= i32::MAX as i64 => Ok(Lit::Int(v as i32)),
        _ => Err(bad(
            "larger than INT_MAX: C gives it a wider type whose size is target-defined",
        )),
    }
}

struct P<'t> {
    toks: &'t [(Tok, Loc)],
    i: usize,
    profile: Profile,
    /// [`parse_box_pd`]'s control `expr`: the bare names read so far ([`ExprBox::names`]); `None` refuses a bare
    /// name and a store as the hvcc grammar does.
    names: Option<Vec<String>>,
}

/// A `=` below the top of a pd-mode control expression (`(a = 1) + 2`, `a = b = 1`, `$f1 = 2`).
pub const PD_EXPR_STORE_INNER: &str = "a `=` store that is not the whole expression (`NAME = e` with a bare name \
     on its left, e.g. inside parentheses, chained, or into `$f` / a table): not built for vanilla Pd's control expr \
     in this mode";

impl<'t> P<'t> {
    fn peek(&self) -> &(Tok, Loc) {
        &self.toks[self.i]
    }
    fn bump(&mut self) -> (Tok, Loc) {
        let t = self.toks[self.i].clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }

    fn expr(&mut self) -> Result<Ex, ExprError> {
        self.binary(1)
    }

    /// A `=` the grammar does not take here: hvcc has none; the pd modes take one only as a whole expression.
    fn store_err(&self, loc: Loc) -> ExprError {
        if self.names.is_some() {
            ExprError::at(loc, PD_EXPR_STORE_INNER)
        } else {
            ExprError::at(loc, "the store `=` is not supported (hvcc has no `=`)")
        }
    }

    /// The 1-based [`ExprBox::names`] index of `name`, added when new.
    fn name_ix(&mut self, name: &str) -> u32 {
        let ns = self.names.as_mut().expect("a pd-mode parse");
        match ns.iter().position(|m| m == name) {
            Some(i) => i as u32 + 1,
            None => {
                ns.push(name.to_string());
                ns.len() as u32
            }
        }
    }

    fn binary(&mut self, min: u8) -> Result<Ex, ExprError> {
        let mut lhs = self.unary()?;
        loop {
            let (t, loc) = self.peek().clone();
            let op = match &t {
                Tok::Op(o) => match BinOp::of(o) {
                    Some(op) => op,
                    None => break,
                },
                Tok::Assign => return Err(self.store_err(loc)),
                _ => break,
            };
            let lv = level(self.profile, op);
            if lv < min {
                break;
            }
            self.bump();
            let rhs = self.binary(lv + 1)?;
            lhs = Ex::Bin {
                op,
                l: Box::new(lhs),
                r: Box::new(rhs),
                loc,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Ex, ExprError> {
        let (t, loc) = self.peek().clone();
        let op = match t {
            Tok::Op("-") => Some(UnOp::Neg),
            Tok::Op("~") => Some(UnOp::BNot),
            Tok::Op("!") => Some(UnOp::LNot),
            Tok::Op("+") if self.profile.c_like() => Some(UnOp::Plus),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let e = self.unary()?;
            return Ok(Ex::Un {
                op,
                e: Box::new(e),
                loc,
            });
        }
        self.primary()
    }

    fn expect_close(&mut self, open: Loc, what: &str) -> Result<(), ExprError> {
        let (t, loc) = self.bump();
        if t != Tok::RParen {
            return Err(ExprError::at(
                loc,
                format!(
                    "expected `)` to close {} opened at atom {} offset {}, found {}",
                    what,
                    open.atom + 1,
                    open.off,
                    tok_text(&t)
                ),
            ));
        }
        Ok(())
    }

    fn primary(&mut self) -> Result<Ex, ExprError> {
        let (t, loc) = self.bump();
        let e = match t {
            Tok::Num(s) => Ex::Num {
                lit: literal(&s, loc, self.profile)?,
                loc,
            },
            Tok::Var(kind, n) => {
                let fx = self.profile == Profile::PdFexpr;
                let gate = match kind {
                    VarKind::S => Some("`$s` (symbol / table) variables are not supported by hvcc"),
                    VarKind::X | VarKind::Y if fx => None,
                    VarKind::X | VarKind::Y => {
                        Some("`$x` / `$y` (fexpr~ history) variables are not supported by hvcc")
                    }
                    VarKind::V if self.profile == Profile::Control => Some(
                        "`$v` (signal) variables are not supported in a control `expr` (hvcc's \
                         ControlExpr binds only `$f` / `$i`; its C build fails)",
                    ),
                    VarKind::V if fx => Some(FEXPR_NO_V),
                    _ => None,
                };
                if let Some(g) = gate {
                    return Err(ExprError::at(loc, g));
                }
                let mut idx = None;
                if self.peek().0 == Tok::LBrack {
                    if !(fx && matches!(kind, VarKind::X | VarKind::Y)) {
                        return Err(ExprError::at(
                            self.peek().1,
                            "indexing a variable (`$x[...]` history / `$s[...]` tables) is not \
                             supported by hvcc",
                        ));
                    }
                    // `$xN[e]` / `$yN[e]`, the index any expression (Pd's eval_sigidx evaluates it).
                    let (_, open) = self.bump();
                    let e = self.expr()?;
                    let (t, l2) = self.bump();
                    if t != Tok::RBrack {
                        return Err(ExprError::at(
                            l2,
                            format!(
                                "expected `]` to close the index opened at atom {} offset {}, found {}",
                                open.atom + 1,
                                open.off,
                                tok_text(&t)
                            ),
                        ));
                    }
                    idx = Some(Box::new(e));
                }
                Ex::Var { kind, n, idx, loc }
            }
            Tok::LParen => {
                let e = self.expr()?;
                self.expect_close(loc, "the group")?;
                e
            }
            Tok::Ident(name) => {
                let next = self.peek().0.clone();
                if next == Tok::LBrack {
                    return Err(ExprError::at(
                        loc,
                        format!("the table read `{}[...]` is not supported by hvcc", name),
                    ));
                }
                if next != Tok::LParen && self.names.is_some() {
                    // Pd's `ex_match`: a name neither called nor indexed is a variable (`ET_VAR`).
                    let n = self.name_ix(&name);
                    return Ok(Ex::Var {
                        kind: VarKind::N,
                        n,
                        idx: None,
                        loc,
                    });
                }
                if next != Tok::LParen {
                    return Err(ExprError::at(
                        loc,
                        format!(
                            "`{}` is not a number, a variable or a function call (a bare symbol \
                             is not supported by hvcc)",
                            name
                        ),
                    )
                    .code(crate::diag::Code::BadArgument));
                }
                let (f, arity) = match FUNCS.iter().find(|(n, _)| *n == name) {
                    Some(x) => *x,
                    None => {
                        return Err(ExprError::at(
                            loc,
                            format!("unknown expr function `{}`", name),
                        ))
                    }
                };
                self.bump();
                let mut args = Vec::new();
                if self.peek().0 != Tok::RParen {
                    args.push(self.expr()?);
                    while self.peek().0 == Tok::Comma {
                        self.bump();
                        args.push(self.expr()?);
                    }
                }
                self.expect_close(loc, &format!("the call to `{}`", f))?;
                if args.len() != arity {
                    return Err(ExprError::at(
                        loc,
                        format!(
                            "`{}` takes {} argument{}, {} given",
                            f,
                            arity,
                            if arity == 1 { "" } else { "s" },
                            args.len()
                        ),
                    ));
                }
                Ex::Call { f, args, loc }
            }
            Tok::Str => return Err(ExprError::at(loc, "strings are not supported by hvcc")),
            Tok::Assign => return Err(self.store_err(loc)),
            other => {
                return Err(ExprError::at(
                    loc,
                    format!("expected an operand, found {}", tok_text(&other)),
                ))
            }
        };
        Ok(e)
    }
}

/// Parse one box (its argument atoms, raw file text: `\,` `\;` `\$` escaped or not).
pub fn parse_box(atoms: &[String], profile: Profile) -> Result<ExprBox, ExprError> {
    parse_box_with(atoms, profile, false)
}

/// Parse a vanilla Pd control `expr` box (libpd / pdlang mode, [`Profile::Control`]): as [`parse_box`], and a bare
/// name that is not called or indexed is Pd's `value` variable ([`VarKind::N`]), and an expression may be a store
/// `NAME = e` ([`ExprBox::stores`]; `=` binds loosest in Pd, `OP_STORE`).
pub fn parse_box_pd(atoms: &[String]) -> Result<ExprBox, ExprError> {
    parse_box_with(atoms, Profile::Control, true)
}

fn parse_box_with(atoms: &[String], profile: Profile, pd: bool) -> Result<ExprBox, ExprError> {
    let (toks, inlet1_y) = lex(atoms, profile)?;
    if toks.len() == 1 {
        return Err(
            ExprError::nowhere("an empty expression (hvcc: \"Empty expression\")")
                .code(crate::diag::Code::BadArgument),
        );
    }
    let mut p = P {
        toks: &toks,
        i: 0,
        profile,
        names: pd.then(Vec::new),
    };
    let mut exprs = Vec::new();
    let mut stores = Vec::new();
    loop {
        let (t, loc) = p.peek().clone();
        if matches!(t, Tok::Semi | Tok::End) {
            return Err(
                ExprError::at(loc, "an empty expression between `\\;` separators")
                    .code(crate::diag::Code::BadArgument),
            );
        }
        let mut store = None;
        if let (true, Tok::Ident(name)) = (pd, &t) {
            if p.toks.get(p.i + 1).map(|x| &x.0) == Some(&Tok::Assign) {
                store = Some(p.name_ix(name));
                p.bump();
                p.bump();
            }
        }
        if pd {
            stores.push(store);
        }
        exprs.push(p.expr()?);
        let (t, loc) = p.bump();
        match t {
            Tok::End => break,
            Tok::Semi => continue,
            Tok::RParen => return Err(ExprError::at(loc, "a `)` with no `(` to close")),
            Tok::Comma => {
                return Err(ExprError::at(
                    loc,
                    "a `\\,` outside a function call (C's comma operator is not supported)",
                ))
            }
            other => {
                return Err(ExprError::at(
                    loc,
                    format!("expected an operator, found {}", tok_text(&other)),
                ))
            }
        }
    }
    let mut vars = Vec::new();
    exprs.iter().for_each(|e| e.vars(&mut vars));
    let mut inlets = 1usize;
    for (_, n, loc) in vars.iter().filter(|v| v.0 != VarKind::N) {
        if *n as usize > MAX_EXPR_ARGS {
            return Err(ExprError::at(
                *loc,
                format!(
                    "inlet {} is more than hvcc's {} expr variables",
                    n, MAX_EXPR_ARGS
                ),
            ));
        }
        inlets = inlets.max(*n as usize);
    }
    Ok(ExprBox {
        exprs,
        inlets,
        inlet1_y,
        names: p.names.unwrap_or_default(),
        stores,
    })
}
