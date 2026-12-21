//! ELSE's `format` in libpd / pdlang mode, on the run-time queue (docs/DESIGN-else-canvas.md section 3, step E4).
//! hvcc mode keeps the class refused.
//!
//! What the class does (ELSE `Source/Control/format.c`, pd-else ea4610c): its one creation argument (`A_DEFSYM`) is
//! the format, held as `atom_string` writes the symbol (a `;` `,` `\` or space, and a `$` before a digit, take a
//! backslash). `format_parsepattern` reads a pattern after each `%`: `%%` is one literal `%`, a backslash inside a
//! pattern is dropped, a pattern it cannot read is skipped with a post, and each pattern it reads is a slot: one
//! inlet per slot, the first the object's own. A slot formats its input with `sprintf` by its type (an integer slot
//! casts the float to its C type, a float slot passes it as a double, `%s` takes a symbol's text or a float's `%g`
//! text; a symbol into a number slot posts "can't convert symbol"), and holds the string until its next input; a
//! float input whose string is empty marks the slot invalid. A `%s` slot holds the empty symbol and a number slot 0
//! at creation. Only an input into slot 0 outputs: the literal text and every slot's string concatenated, each run
//! of backslashes then halved, as one symbol (`format_getsymbol`). A list fills the slots from its first atom right
//! to left (slot 0 last); an `anything` puts its arguments from slot 1 and its selector into slot 0; a bang does
//! nothing; into a slot inlet past the first, an `anything` (a bang, a list of other than one atom) puts its
//! selector there.
//!
//! The strings are made by the compiler, each slot's by `makefilename`'s glibc formatter
//! ([`mk::mkfn_float`], [`mk::mkfn_symbol`]) over the slot's own pattern. A slot past the first is a cell holding the
//! id of its string. An input's string is a constant id for a constant input, and a lookup for a run-time float into
//! an integer slot or a run-time symbol into `%s`, over the finite set the queue's interval analysis bounds it to
//! (`makefilename`'s domains, one per slot: [`MkKind::Fmt`]). The output is the constant symbol when every slot is
//! constant, otherwise a lookup in a table over the product of the id sets of slot 0's string and each slot cell.
//!
//! Refused by name: a creation argument that is not one symbol, a format ELSE posts about or reads apart from glibc
//! (a skipped pattern, a pattern whose scan reads past its field, a slot of `%c`, `%a`, `L` or of a conversion glibc
//! reads apart from ELSE's scan), a message into a `format` with no slot, a symbol into a number slot, an input whose
//! string is empty for a number, a float past an integer slot's C range, a run-time float into a `%s` or float slot,
//! a run-time input the analysis does not bound to a finite set, a set past [`MKFN_SET_CAP`] strings, and a message
//! led by a run-time symbol.

use super::symvals::makefilename::{self as mk, int_span, Accept, MkFmt, MkKind, MKFN_SET_CAP};
use super::{cerr, Arg, BinOp, Node, NodeKind, QAtom, QSim, QStmt, QE, QV};
use crate::control::CellId;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "elseformat_tests.rs"]
mod elseformat_tests;

/// ELSE's `FORMAT_MAXWIDTH`: a `%s` slot's symbol past it is cut to it, its pattern not applied.
const MAXWIDTH: usize = 256;

/// ELSE's `FORMAT_MAXPRECISION`.
const MAXPRECISION: i64 = 192;

/// A creation argument that is not one symbol.
pub(crate) const PD_FORMAT_ARG_REFUSAL: &str =
    "an ELSE `format` whose argument is a number, or with more than one argument, is not lowered in libpd / pdlang \
     mode (its creator takes one symbol)";

/// A format whose `atom_string` text Pd cuts.
pub(crate) const PD_FORMAT_LONG_REFUSAL: &str =
    "an ELSE `format` whose format is past Pd's 1000-byte `atom_string` buffer is not lowered in libpd / pdlang mode";

/// A pattern `format_parsepattern` skips (it posts "[format]: slot skipped").
pub(crate) const PD_FORMAT_SKIP_REFUSAL: &str =
    "an ELSE `format` pattern its scan skips (it posts \"[format]: slot skipped\": a conversion, modifier or field it \
     does not support) is not lowered in libpd / pdlang mode";

/// A pattern whose scan reads through a null field pointer (a modifier or flag after the width or precision digits)
/// or never ends (a backslash at the end of the format).
pub(crate) const PD_FORMAT_SCAN_REFUSAL: &str =
    "an ELSE `format` pattern with a modifier or flag after its width or precision digits, or ending in a backslash, \
     is not lowered (ELSE's `format_parsepattern` reads a null field pointer there, or never ends)";

/// A slot pdlang does not format.
pub(crate) const PD_FORMAT_TYPE_REFUSAL: &str =
    "an ELSE `format` slot of `%c`, `%a` / `%A` or an `L` modifier is not lowered in libpd / pdlang mode";

/// A slot whose conversion glibc reads apart from the scan.
pub(crate) const PD_FORMAT_SPEC_REFUSAL: &str =
    "an ELSE `format` slot that is not `%[flags][width][.precision][h|hh|l|ll]` and one of `d i o u x X f F e E g G \
     s` (no length on `s`, only `l` on a float) is not lowered in libpd / pdlang mode (glibc's sprintf reads it apart \
     from ELSE's scan)";

/// A message into a `format` with no slot.
pub(crate) const PD_FORMAT_NOVARS_REFUSAL: &str =
    "a message into an ELSE `format` with no slot (it posts \"[format]: no variables given\") is not lowered";

/// A symbol into a number slot.
pub(crate) const PD_FORMAT_SYMNUM_REFUSAL: &str =
    "a symbol into an ELSE `format` number slot (it posts \"[format]: can't convert symbol\") is not lowered";

/// A float whose string is empty, which marks its slot invalid.
pub(crate) const PD_FORMAT_EMPTY_REFUSAL: &str =
    "a float into an ELSE `format` slot whose string is empty (ELSE marks the slot invalid and outputs nothing until \
     it is set again) is not lowered in libpd / pdlang mode";

/// A float past its integer slot's C type, or a string Pd does not hold.
pub(crate) const PD_FORMAT_RANGE_REFUSAL: &str =
    "a float into an ELSE `format` integer slot past its C type's range (the cast is undefined), or a string past \
     Pd's 1000-byte buffer or holding a byte past ASCII, is not lowered in libpd / pdlang mode";

/// A run-time float into a `%s` or float slot.
pub(crate) const PD_FORMAT_FLOAT_RT_REFUSAL: &str =
    "a run-time float into an ELSE `format` `%s` or float slot (`%f %e %g`) is not lowered in libpd / pdlang mode \
     (only a constant one, or a run-time float into an integer slot, is)";

/// A run-time input the analysis does not bound.
pub(crate) const PD_FORMAT_OPEN_REFUSAL: &str =
    "a run-time input into an ELSE `format` whose values the queue's interval analysis does not bound to a finite \
     set (a float that may be unbounded, NaN or past its slot's range, or a symbol from an open source) is not \
     lowered in libpd / pdlang mode";

/// A set past [`MKFN_SET_CAP`] strings.
pub(crate) const PD_FORMAT_CAP_REFUSAL: &str =
    "an ELSE `format` whose inputs can make more than 4096 strings is not lowered in libpd / pdlang mode (a lookup \
     table holds at most 4096 strings)";

/// A run-time output whose `print` text Pd cuts (`atom_string` quotes it past `MAXPDSTRING - 2` bytes).
pub(crate) const PD_FORMAT_ESCAPE_REFUSAL: &str =
    "a run-time ELSE `format` output whose quoted `print` text is past Pd's 1000-byte buffer (Pd cuts it) is not \
     lowered in libpd / pdlang mode";

/// A message led by a run-time symbol.
pub(crate) const PD_FORMAT_MSG_REFUSAL: &str =
    "a message into an ELSE `format` led by a run-time symbol is not lowered in libpd / pdlang mode";

/// A slot's type: the C type ELSE casts its float to (`FORMAT_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    Int,
    Short,
    Char,
    Long,
    UInt,
    UShort,
    UChar,
    ULong,
    Float,
    LongDouble,
    Str,
}

impl Ty {
    /// The open interval of floats whose cast to the type is defined (`None`: not an integer type).
    fn range(self) -> Option<(f64, f64)> {
        Some(match self {
            Ty::Int => (-2_147_483_649.0, 2_147_483_648.0),
            Ty::Short => (-32_769.0, 32_768.0),
            Ty::Char => (-129.0, 128.0),
            Ty::Long => (-9.223_372_036_854_776e18 - 1.0, 9.223_372_036_854_776e18),
            Ty::UInt => (-1.0, 4_294_967_296.0),
            Ty::UShort => (-1.0, 65_536.0),
            Ty::UChar => (-1.0, 256.0),
            Ty::ULong => (-1.0, 1.844_674_407_370_955_2e19),
            Ty::Float | Ty::LongDouble | Ty::Str => return None,
        })
    }
}

/// One slot: its type and its pattern as `makefilename`'s scan reads it.
#[derive(Clone, Debug)]
struct Slot {
    ty: Ty,
    f: MkFmt,
}

/// A box's format: the literal texts around the slots (one more than the slots) and the slots.
#[derive(Clone, Debug)]
pub(crate) struct FmtBox {
    lits: Vec<String>,
    slots: Vec<Slot>,
}

/// What `format_parsepattern` read.
enum Pat {
    Literal,
    Slot(Ty),
}

/// `atom_string` of the symbol `s` (src/m_atom.c:89-107): a backslash before each `;` `,` `\` and space and before a
/// `$` that a digit follows.
fn atom_string(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len() + 4);
    for (i, c) in s.char_indices() {
        if matches!(c, ';' | ',' | '\\' | ' ')
            || (c == '$' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// `format_parsepattern` (its second pass, which edits the buffer) on the pattern at byte `p` of `b` (just past its
/// `%`): what it read and the byte past it.
fn parse_pattern(b: &mut Vec<u8>, p: usize) -> Result<(Pat, usize), &'static str> {
    let (mut modifier, mut hmod, mut lmod, mut big_l) = (0u8, 0, 0, 0);
    let (mut width, mut precision) = (0i64, 0i64);
    // the field the digits go to: Some(false) the width, Some(true) the precision, None ELSE's null pointer
    let mut numfield = Some(false);
    let mut dotseen = false;
    let mut ty: Option<Pat> = None;
    let mut ptr = p;
    while ptr < b.len() {
        let c = b[ptr];
        if c.is_ascii_digit() {
            let Some(prec) = numfield else {
                break;
            };
            let v = if prec { &mut precision } else { &mut width };
            *v = (10 * *v + (c - b'0') as i64).min(1 << 40);
            if (dotseen && precision > MAXPRECISION) || (!dotseen && width > MAXWIDTH as i64) {
                break;
            }
            ptr += 1;
            continue;
        }
        // `if(*numfield) numfield = 0;`
        match numfield {
            None => return Err(PD_FORMAT_SCAN_REFUSAL),
            Some(prec) => {
                if (if prec { precision } else { width }) != 0 {
                    numfield = None;
                }
            }
        }
        let int = |h: i32, l: i32, t: [Ty; 5]| match (h, l) {
            (0, 0) => t[0],
            (1, _) => t[1],
            (2, _) => t[2],
            (_, 1) => t[3],
            _ => t[4],
        };
        match c {
            b'd' | b'i' => {
                ty = Some(Pat::Slot(int(
                    hmod,
                    lmod,
                    [Ty::Int, Ty::Short, Ty::Char, Ty::Long, Ty::Long],
                )));
                break;
            }
            b'o' | b'u' | b'x' | b'X' => {
                ty = Some(Pat::Slot(int(
                    hmod,
                    lmod,
                    [Ty::UInt, Ty::UShort, Ty::UChar, Ty::ULong, Ty::ULong],
                )));
                break;
            }
            b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' => {
                ty = Some(Pat::Slot(if big_l > 0 {
                    Ty::LongDouble
                } else {
                    Ty::Float
                }));
                break;
            }
            b'c' => {
                if modifier == 0 {
                    ty = Some(Pat::Slot(Ty::UChar));
                }
                break;
            }
            b's' => {
                if modifier == 0 {
                    ty = Some(Pat::Slot(Ty::Str));
                }
                break;
            }
            b'%' => {
                // the buffer-shrinking hack: the second `%` is dropped, the scan goes on past the first
                ty = Some(Pat::Literal);
                b.remove(ptr);
                ptr -= 1;
                break;
            }
            b'\\' => {
                if ptr + 1 >= b.len() {
                    return Err(PD_FORMAT_SCAN_REFUSAL);
                }
                b.remove(ptr);
                continue;
            }
            b'l' | b'h' => {
                let n = if c == b'l' { &mut lmod } else { &mut hmod };
                if modifier == 0 {
                    modifier = c;
                    *n += 1;
                } else if modifier != c || *n >= 2 {
                    break;
                } else {
                    *n += 1;
                }
            }
            b'L' => {
                big_l += 1;
                if modifier != 0 {
                    break;
                }
                modifier = c;
            }
            b'.' => {
                if dotseen {
                    break;
                }
                numfield = Some(true);
                dotseen = true;
            }
            b'-' | b'+' | b' ' | b'#' => {
                if dotseen {
                    break;
                }
            }
            _ => break,
        }
        ptr += 1;
    }
    if ptr < b.len() {
        ptr += 1;
    }
    match ty {
        Some(t) => Ok((t, ptr)),
        None => Err(PD_FORMAT_SKIP_REFUSAL),
    }
}

/// The format `fmt` (the box's symbol) as `format_new` reads it.
pub(crate) fn parse_format(fmt: &str) -> Result<FmtBox, &'static str> {
    let text = atom_string(fmt);
    if text.len() >= 998 {
        return Err(PD_FORMAT_LONG_REFUSAL);
    }
    let mut b = text.into_bytes();
    let mut at: Vec<(Ty, usize, usize)> = Vec::new();
    let mut p1 = 0;
    while let Some(k) = b[p1..].iter().position(|c| *c == b'%') {
        let p2 = p1 + k;
        let (pat, end) = parse_pattern(&mut b, p2 + 1)?;
        p1 = end;
        if let Pat::Slot(t) = pat {
            at.push((t, p2, end));
        }
    }
    let s = |a: usize, z: usize| String::from_utf8_lossy(&b[a..z]).into_owned();
    let mut lits = Vec::with_capacity(at.len() + 1);
    let mut slots = Vec::with_capacity(at.len());
    let mut from = 0;
    for (ty, p2, end) in &at {
        lits.push(s(from, *p2));
        from = *end;
        let pat = s(*p2, *end);
        if matches!(ty, Ty::LongDouble) || pat.ends_with(['c', 'a', 'A']) {
            return Err(PD_FORMAT_TYPE_REFUSAL);
        }
        let f = mk::parse_format(&pat).map_err(|_| PD_FORMAT_SPEC_REFUSAL)?;
        let ok = match f.accept {
            Accept::Str => *ty == Ty::Str,
            Accept::Float => *ty == Ty::Float,
            Accept::Int => matches!(ty, Ty::Int | Ty::Short | Ty::Char | Ty::Long),
            Accept::UInt => matches!(ty, Ty::UInt | Ty::UShort | Ty::UChar | Ty::ULong),
            Accept::None => false,
        };
        if !ok || !f.pre.is_empty() || !f.post.is_empty() {
            return Err(PD_FORMAT_SPEC_REFUSAL);
        }
        slots.push(Slot { ty: *ty, f });
    }
    lits.push(s(from, b.len()));
    let fb = FmtBox { lits, slots };
    for k in 0..fb.slots.len() {
        fb.initial(k)?;
    }
    Ok(fb)
}

impl FmtBox {
    /// How many slots (inlets) the box has.
    pub(crate) fn nslots(&self) -> usize {
        self.slots.len()
    }

    /// The string slot `k` holds at creation (`format_new`: the empty symbol into `%s`, 0 into a number slot).
    fn initial(&self, k: usize) -> Result<String, &'static str> {
        if self.slots[k].ty == Ty::Str {
            self.symbol(k, "")
        } else {
            self.float(k, 0.0)
        }
    }

    /// The string a float `x` makes in slot `k` (`format_proxy_checkit`).
    fn float(&self, k: usize, x: f32) -> Result<String, &'static str> {
        let s = &self.slots[k];
        if let Some((lo, hi)) = s.ty.range() {
            if !(x as f64 > lo && (x as f64) < hi) {
                return Err(PD_FORMAT_RANGE_REFUSAL);
            }
        }
        let r = mk::mkfn_float(&s.f, x).map_err(|_| PD_FORMAT_RANGE_REFUSAL)?;
        if r.is_empty() {
            return Err(PD_FORMAT_EMPTY_REFUSAL);
        }
        Ok(r)
    }

    /// The string a symbol `name` makes in slot `k`.
    fn symbol(&self, k: usize, name: &str) -> Result<String, &'static str> {
        let s = &self.slots[k];
        if s.ty != Ty::Str {
            return Err(PD_FORMAT_SYMNUM_REFUSAL);
        }
        if name.len() > MAXWIDTH {
            let mut z = MAXWIDTH;
            while !name.is_char_boundary(z) {
                z -= 1;
            }
            if !name.is_ascii() {
                return Err(PD_FORMAT_RANGE_REFUSAL);
            }
            return Ok(name[..z].to_string());
        }
        mk::mkfn_symbol(&s.f, name).map_err(|_| PD_FORMAT_RANGE_REFUSAL)
    }

    /// The symbol the box outputs when its slots hold `strs` (`format_getsymbol`).
    pub(crate) fn output(&self, strs: &[&str]) -> String {
        let mut s = self.lits[0].clone();
        for (k, t) in strs.iter().enumerate() {
            s.push_str(t);
            s.push_str(&self.lits[k + 1]);
        }
        halve(&s)
    }
}

/// Every run of backslashes in `s` halved (an odd one rounded down).
fn halve(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut run = 0;
    for c in s.chars() {
        if c == '\\' {
            run += 1;
            continue;
        }
        o.push_str(&"\\".repeat(run / 2));
        run = 0;
        o.push(c);
    }
    o.push_str(&"\\".repeat(run / 2));
    o
}

/// Is `n` ELSE's `format` (as the loader spells it, `pdlang_front::pdtree::elseformat`)?
pub(crate) fn is_else_format(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == pdlang_front::pdtree::elseformat::FORMAT_CLASS
}

/// Box `n`'s format (`format_new`: the empty symbol without an argument).
pub(crate) fn box_format(n: &Node) -> Result<FmtBox, &'static str> {
    match n.args.as_slice() {
        [] => parse_format(""),
        [Arg::Sym(s)] => parse_format(&mk::loaded_format(s)),
        _ => Err(PD_FORMAT_ARG_REFUSAL),
    }
}

/// The first `format` of a pd-mode patch whose box is refused before any message (its argument or format).
pub(crate) fn pd_format_shape_refusal(nodes: &[Node]) -> Option<(&Node, &'static str)> {
    nodes
        .iter()
        .filter(|n| is_else_format(n))
        .find_map(|n| box_format(n).err().map(|w| (n, w)))
}

/// One input to one slot.
#[derive(Clone, Debug)]
enum In {
    F(QV),
    S(String),
    Id(QV),
}

/// The slot inputs, in Pd's order, a message `msg` into inlet `inlet` of a box of `nslots` slots makes (the module
/// doc); an input into slot 0 outputs.
fn inputs(
    n: &Node,
    nslots: usize,
    inlet: InletIdx,
    msg: &[QAtom],
) -> Result<Vec<(usize, In)>, Diag> {
    if nslots == 0 {
        return Err(cerr(n, PD_FORMAT_NOVARS_REFUSAL));
    }
    let atom = |a: &QAtom| match a {
        QAtom::F(v) => In::F(v.clone()),
        QAtom::Sym(s) => In::S(s.clone()),
        QAtom::Id(v) => In::Id(v.clone()),
        QAtom::Bang => In::S("bang".into()),
    };
    // `format_dolist` from slot `start`: right to left, the first atom last
    let list = |atoms: &[QAtom], start: usize| -> Vec<(usize, In)> {
        let ac = atoms.len().min(nslots.saturating_sub(start));
        (0..ac)
            .rev()
            .map(|i| (start + i, atom(&atoms[i])))
            .collect()
    };
    if inlet > InletIdx::new(0) {
        let one = match msg {
            [QAtom::F(v)] => In::F(v.clone()),
            [QAtom::Sym(s), QAtom::F(v), ..] if s == "float" => In::F(v.clone()),
            [QAtom::Sym(s)] if s == "symbol" => In::S(String::new()),
            [QAtom::Sym(s), a, ..] if s == "symbol" => atom(a),
            [QAtom::Sym(s), a] if s == "list" => atom(a),
            [] | [QAtom::Bang] => In::S("bang".into()),
            [QAtom::F(_), ..] => In::S("list".into()),
            [QAtom::Sym(s), ..] => In::S(s.clone()),
            [QAtom::Id(_) | QAtom::Bang, ..] => return Err(cerr(n, PD_FORMAT_MSG_REFUSAL)),
        };
        return Ok(vec![(inlet.index(), one)]);
    }
    Ok(match msg {
        // `pd_defaultbang`: the list method with no atoms
        [] | [QAtom::Bang] => Vec::new(),
        [QAtom::Sym(s)] if s == "bang" => Vec::new(),
        [QAtom::F(v)] => vec![(0, In::F(v.clone()))],
        [QAtom::Sym(s), QAtom::F(v), ..] if s == "float" => vec![(0, In::F(v.clone()))],
        [QAtom::Sym(s)] if s == "symbol" => vec![(0, In::S(String::new()))],
        [QAtom::Sym(s), a, ..] if s == "symbol" => vec![(0, atom(a))],
        [QAtom::Sym(s), rest @ ..] if s == "list" => list(rest, 0),
        [QAtom::F(_), ..] => list(msg, 0),
        [QAtom::Sym(s), rest @ ..] => {
            let mut v = list(rest, 1);
            v.push((0, In::S(s.clone())));
            v
        }
        [QAtom::Id(_) | QAtom::Bang, ..] => return Err(cerr(n, PD_FORMAT_MSG_REFUSAL)),
    })
}

/// A slot's string: its id and the range of ids it may be (one id for a constant; `None`: not known yet, on a probe
/// generation).
struct SlotId {
    v: QV,
    ids: Option<(u32, u32)>,
}

impl<'a> QSim<'a> {
    /// A message into a pd-mode ELSE `format` (module doc).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::control) fn pd_else_format_q(
        &mut self,
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let fb = box_format(n).map_err(|w| cerr::<Diag>(n, w))?;
        if inlet >= InletIdx::new(fb.nslots().max(1)) {
            return Err(cerr(n, PD_FORMAT_MSG_REFUSAL));
        }
        let ins = inputs(n, fb.nslots(), inlet, msg)?;
        for (k, i) in ins {
            let sid = self.fmt_slot_id(node, n, &fb, k, i, out)?;
            if k == 0 {
                self.fmt_output(node, n, &fb, sid, out, depth)?;
            } else {
                let c = self.fmt_cell(node, n, &fb, k)?;
                self.push(out, QStmt::Store(c, sid.v))?;
            }
        }
        Ok(())
    }

    /// The cell of slot `k >= 1` of box `node` (the box's cells one per slot past the first, made together, each
    /// holding the id of its slot's creation string).
    fn fmt_cell(&mut self, node: NodeId, n: &Node, fb: &FmtBox, k: usize) -> Result<CellId, Diag> {
        if let Some(c) = self.cell_of.get(&node.untyped()) {
            return Ok(CellId::new((*c).get() + k as u32 - 1));
        }
        let mut init = Vec::with_capacity(fb.nslots() - 1);
        for j in 1..fb.nslots() {
            let s = fb.initial(j).map_err(|w| cerr::<Diag>(n, w))?;
            init.push(self.syms.intern(&s) as f32);
        }
        let c = self.cell(node.untyped(), init[0]);
        self.cells.extend_from_slice(&init[1..]);
        Ok(CellId::new(c.get() + k as u32 - 1))
    }

    /// The id of the string input `i` makes in slot `k` of box `node`.
    fn fmt_slot_id(
        &mut self,
        node: NodeId,
        n: &Node,
        fb: &FmtBox,
        k: usize,
        i: In,
        out: &mut Vec<QStmt>,
    ) -> Result<SlotId, Diag> {
        let konst = |me: &mut Self, s: Result<String, &'static str>| {
            let id = me.syms.intern(&s.map_err(|w| cerr::<Diag>(n, w))?);
            Ok(SlotId {
                v: QV::K(id as f32),
                ids: Some((id, id)),
            })
        };
        let ty = fb.slots[k].ty;
        match i {
            In::F(QV::K(x)) => konst(self, fb.float(k, x)),
            In::S(s) => konst(self, fb.symbol(k, &s)),
            In::Id(_) if ty != Ty::Str => Err(cerr(n, PD_FORMAT_SYMNUM_REFUSAL)),
            In::F(_) if ty.range().is_none() => Err(cerr(n, PD_FORMAT_FLOAT_RT_REFUSAL)),
            In::Id(v) => self.fmt_rt(node, n, fb, k, MkKind::Fmt(k as u16, 1), v, out),
            In::F(v) => self.fmt_rt(node, n, fb, k, MkKind::Fmt(k as u16, 0), v, out),
        }
    }

    /// The id of the string a run-time float (`kind` `Fmt(k, 0)`) or symbol (`Fmt(k, 1)`) `v` makes in slot `k`: a
    /// lookup over its domain's strings (a probe generation records `v`).
    #[allow(clippy::too_many_arguments)]
    fn fmt_rt(
        &mut self,
        node: NodeId,
        n: &Node,
        fb: &FmtBox,
        k: usize,
        kind: MkKind,
        v: QV,
        out: &mut Vec<QStmt>,
    ) -> Result<SlotId, Diag> {
        let float = kind == MkKind::Fmt(k as u16, 0);
        let nsyms = self.syms.names().len() as i64;
        let span = self.mkfn.doms.get(&(node, kind)).and_then(|iv| {
            if float {
                int_span(iv, 9_007_199_254_740_992.0)
            } else {
                int_span(iv, 4_294_967_296.0).filter(|(a, b)| *a >= 0 && *b < nsyms)
            }
        });
        let tb = match span {
            Some((a, b)) if ((b - a) as usize) < MKFN_SET_CAP => {
                let strs = if float {
                    (a..=b)
                        .map(|x| fb.float(k, x as f32))
                        .collect::<Result<Vec<_>, _>>()
                } else {
                    self.syms.names()[a as usize..=b as usize]
                        .iter()
                        .map(|s| fb.symbol(k, s))
                        .collect::<Result<Vec<_>, _>>()
                };
                let strs = strs.map_err(|w| cerr::<Diag>(n, w))?;
                Some(self.mkfn_table(n, kind, 0, a, strs)?)
            }
            Some(_) if !self.mkfn.probe => return Err(cerr(n, PD_FORMAT_CAP_REFUSAL)),
            _ if !self.mkfn.probe => return Err(cerr(n, PD_FORMAT_OPEN_REFUSAL)),
            _ => None,
        };
        let ids = tb.as_ref().map(|t| (t.min_id, t.max_id));
        if self.mkfn.probe {
            let v = self.mkfn_probe(node, kind, &v, ids, out)?;
            return Ok(SlotId { v, ids });
        }
        let tb = tb.expect("a table");
        // `(int) v - lo` in range, as `makefilename`'s lookup takes it: a float less a non-negative `lo`, or the
        // clamped indices of `v` and `-v` (one of them 0), whose difference is `(int) v`.
        let idx = if tb.lo >= 0 {
            let x = if tb.lo > 0 {
                self.let_(out, QE::Bin(BinOp::Sub, v, QV::K(tb.lo as f32)))?
            } else {
                v
            };
            self.let_(out, QE::PdIdx(tb.len as u32, x))?
        } else {
            let hi = tb.lo + tb.len as i64 - 1;
            let pos = self.let_(out, QE::PdIdx((hi.max(0) + 1) as u32, v.clone()))?;
            let neg_v = self.let_(out, QE::Bin(BinOp::Sub, QV::K(0.0), v))?;
            let neg = self.let_(out, QE::PdIdx((-tb.lo + 1) as u32, neg_v))?;
            let d = self.let_(out, QE::Bin(BinOp::Sub, pos, neg))?;
            self.let_(out, QE::Bin(BinOp::Add, d, QV::K((-tb.lo) as f32)))?
        };
        let v = self.let_(out, QE::TabRead(tb.t, idx))?;
        Ok(SlotId { v, ids })
    }

    /// Box `node`'s output once slot 0 holds `s0` (`format_dooutput`): the constant symbol when every slot is one,
    /// otherwise a lookup over the product of the id sets of slot 0 and each slot cell.
    fn fmt_output(
        &mut self,
        node: NodeId,
        n: &Node,
        fb: &FmtBox,
        s0: SlotId,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sym = || QAtom::Sym("symbol".into());
        let mut dims: Vec<(QV, Option<(u32, u32)>)> = vec![(s0.v, s0.ids)];
        let nsyms = self.syms.names().len() as i64;
        for k in 1..fb.nslots() {
            let c = self.fmt_cell(node, n, fb, k)?;
            let v = self.let_(out, QE::Load(c))?;
            let kind = MkKind::Fmt(k as u16, 2);
            if self.mkfn.probe {
                self.mkfn_probe(node, kind, &v, None, out)?;
            }
            let ids = self
                .mkfn
                .doms
                .get(&(node, kind))
                .and_then(|iv| int_span(iv, 4_294_967_296.0))
                .filter(|(a, b)| *a >= 0 && *b < nsyms)
                .map(|(a, b)| (a as u32, b as u32));
            dims.push((v, ids));
        }
        if let [(QV::K(id), _)] = dims.as_slice() {
            let s = fb.output(&[self.syms.names()[*id as usize].as_str()]);
            return self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym(), QAtom::Sym(s)],
                out,
                depth,
            );
        }
        let known: Option<Vec<(u32, u32)>> = dims.iter().map(|(_, r)| *r).collect();
        let size = known.as_ref().map(|r| {
            r.iter()
                .map(|(a, b)| (b - a + 1) as usize)
                .try_fold(1usize, |p, l| p.checked_mul(l))
                .unwrap_or(usize::MAX)
        });
        let tab = match (&known, size) {
            (Some(r), Some(sz)) if sz <= MKFN_SET_CAP => Some(self.fmt_table(n, node, fb, r)?),
            (Some(_), Some(_)) if !self.mkfn.probe => return Err(cerr(n, PD_FORMAT_CAP_REFUSAL)),
            _ if !self.mkfn.probe => return Err(cerr(n, PD_FORMAT_OPEN_REFUSAL)),
            _ => None,
        };
        if self.mkfn.probe {
            let ids = tab.map(|(_, a, b)| (a, b));
            let v = self.mkfn_probe(node, MkKind::Fmt(0, 3), &QV::K(0.0), ids, out)?;
            return self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym(), QAtom::Id(v)],
                out,
                depth,
            );
        }
        let (t, _, _) = tab.expect("a table");
        let r = known.expect("known");
        // row-major over the slots, slot 0 slowest
        let mut idx = QV::K(0.0);
        let mut stride = 1u32;
        for ((v, _), (a, b)) in dims.into_iter().zip(r).rev() {
            let len = b - a + 1;
            let x = if a > 0 {
                self.let_(out, QE::Bin(BinOp::Sub, v, QV::K(a as f32)))?
            } else {
                v
            };
            let i = self.let_(out, QE::PdIdx(len, x))?;
            let i = if stride > 1 {
                self.let_(out, QE::Bin(BinOp::Mul, i, QV::K(stride as f32)))?
            } else {
                i
            };
            idx = match idx {
                QV::K(0.0) => i,
                o => self.let_(out, QE::Bin(BinOp::Add, o, i))?,
            };
            stride *= len;
        }
        let id = self.let_(out, QE::TabRead(t, idx))?;
        self.emit(
            node.untyped(),
            OutletIdx::new(0),
            &[sym(), QAtom::Id(id)],
            out,
            depth,
        )
    }

    /// The table of box `node`'s outputs over the id ranges `r` (slot 0 first; row-major, slot 0 slowest), each
    /// output interned: the table, its least and greatest id.
    fn fmt_table(
        &mut self,
        n: &Node,
        node: NodeId,
        fb: &FmtBox,
        r: &[(u32, u32)],
    ) -> Result<(u32, u32, u32), Diag> {
        let names = self.syms.names().to_vec();
        let mut ids: Vec<u32> = Vec::new();
        let mut cur: Vec<u32> = r.iter().map(|(a, _)| *a).collect();
        loop {
            let strs: Vec<&str> = cur.iter().map(|i| names[*i as usize].as_str()).collect();
            let s = fb.output(&strs);
            if mk::print_cut(&s) {
                return Err(cerr(n, PD_FORMAT_ESCAPE_REFUSAL));
            }
            ids.push(self.syms.intern(&s));
            // the next combination, the last slot fastest
            let mut j = cur.len();
            loop {
                if j == 0 {
                    let key = format!("\0format\0{}\0{:?}", node, r);
                    let t = self.pd_array_table(key, ids.iter().map(|i| *i as f32).collect());
                    let lo = *ids.iter().min().expect("an output");
                    let hi = *ids.iter().max().expect("an output");
                    return Ok((t, lo, hi));
                }
                j -= 1;
                if cur[j] < r[j].1 {
                    cur[j] += 1;
                    break;
                }
                cur[j] = r[j].0;
            }
        }
    }
}
