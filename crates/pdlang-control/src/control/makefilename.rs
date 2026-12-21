//! `makefilename` over finite input sets on the libpd / pdlang mode run-time queue (docs/DESIGN-symbols.md sections
//! 1, 2 "makefilename" and 5, step S5 part 1; docs/DESIGN-control-runtime.md section 67). hvcc has no
//! `makefilename` (the class stays refused there).
//!
//! Pd's rules (src/x_connective.c at pure-data f009fd8d, `makefilename_*`): the format is the creation argument
//! (`file.%d` without one or with the empty symbol). `_formatscan` finds one conversion (`%%` is no conversion;
//! the flags `+- #.0-9hlL` are skipped, an `l` sets `x_long`): `s` accepts a string, `f F g G e E a A` a float,
//! `d i c` an int, `o u x X` an unsigned int, `p` a pointer; no conversion accepts NONE. A second conversion is
//! "invalid format string" and every message then posts. A float is clamped to the int / long / unsigned range
//! and `sprintf`ed (`%s`: its `%g` text); a symbol gives its name to a `%s`, 0 to a number conversion; a bang 0
//! to a number conversion; NONE (and a bang into `%s`) prints the format itself. An empty result sends nothing,
//! otherwise `outlet_symbol(gensym(buf))`: the string up to its first NUL.
//!
//! The strings are glibc's `sprintf` ([`mkfn_float`], [`mkfn_symbol`], [`mkfn_bang`]; the conversions, flags,
//! width, precision and `h` / `hh` / `l` / `ll` lengths formatted here as glibc does, pinned against the image's
//! glibc by `crates/pdlang-control/testdata/mkfn/glibc_rows.tsv`). Every string is made by the compiler:
//!
//! * a constant input (a float, a symbol, a bang; a creation argument is one) is the constant `symbol` message of
//!   its string;
//! * a run-time float into an integer conversion is a lookup: the queue's interval analysis (Rule I's
//!   [`super::range_walk`] over a probe generation, [`mkfn_domains`]) bounds the float to `[lo, hi]`, whose
//!   truncations are at most [`MKFN_SET_CAP`] integers; the box reads the id of the string of `(int) f` from a
//!   rodata table ([`super::QueuePlan::tables`]) at Pd's clamped index ([`super::QE::PdIdx`]), one table per box;
//! * a run-time symbol (an id) into `%s` is a lookup on the id over the ids the analysis bounds it to (a
//!   `[symbol]` cell, another `makefilename`'s output), each id's string formatted;
//! * a run-time symbol into a number conversion is the string of 0, a constant.
//!
//! The ids of a box's strings are interned at compile time, so a made string equal to a constant is that
//! constant's id (a `sel` takes its case). The analysis runs on probe generations (the boxes' outputs given the
//! interval of their table's ids) until the domains are stable ([`MKFN_ROUNDS`]); the plan's generation starts
//! from the probe's symbol table, so every id keeps its value.
//!
//! The static loadbang schedule does not lower `makefilename` (its messages carry floats and constant symbols
//! only, and a made symbol's id lives in the queue's table): a patch with the box goes to the queue, even when
//! every input is a constant loadbang message.
//!
//! `set <format>` (`makefilename_set`, step S5 part 2a; docs/DESIGN-control-runtime.md section 68) switches among the
//! formats the box can hold: its creation format and those of the constant `set <format>` message boxes connected
//! to it ([`QSim::mkfn_formats`]). With more than one, a cell holds the current format's index (`set` stores it,
//! 0 at creation) and every other message is a `QCond::BitsEq` chain over the formats, each format's strings
//! interned at compile time (one lookup table per format). The analysis's domains are the box's, shared by its
//! formats.
//!
//! Refused by name: an open input (a float the analysis does not bound, or that may be NaN or past the int range,
//! an id it does not bound), a set above the cap, two conversions, a `set` whose format does not come from a
//! constant `set <format>` box (a run-time format) or without one symbol, a float conversion or `%s` of a run-time float (S7 / Q6), a pointer conversion (the
//! string would be an address), a format glibc reads differently from Pd's scan (`%5-d`, `%Ld`, a trailing `%`), a
//! string past Pd's 1000-byte buffer or holding a byte past ASCII, a run-time string whose `print` text Pd cuts
//! (quoted by `atom_string`, past that buffer) and every other selector (Pd posts "no method"). A list is its first atom's message (`obj_list`: the rest go to
//! inlets the box has not).

use super::super::{
    cerr, Arg, BinOp, HashMap, Iv, Node, NodeKind, QAtom, QCond, QSim, QStmt, QTarget, RangeFacts,
    QE, QV,
};
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The refusal of box `n` for a conversion's `Err`: [`mkfn_float`], [`mkfn_symbol`], [`mkfn_bang`] and [`raw`] fail
/// only with [`PD_MKFN_RANGE_REFUSAL`].
fn range_refusal(n: &Node, w: &str) -> Diag {
    cerr::<Diag>(n, w).code(Code::HvccUndefined)
}

#[cfg(test)]
#[path = "makefilename_tests.rs"]
mod makefilename_tests;

/// The most strings one box's lookup holds (docs/DESIGN-symbols.md Q3: one cap for a finite symbol set).
pub(crate) const MKFN_SET_CAP: usize = 4096;

/// The most probe generations before the domains must be stable (a chain of `makefilename %s` boxes takes one
/// round per box).
pub(crate) const MKFN_ROUNDS: usize = 8;

/// Pd's `MAXPDSTRING`: `sprintf`'s buffer.
const MAXPDSTRING: usize = 1000;

/// A format with two conversions (Pd posts "invalid format string" at creation and for every message).
pub(crate) const PD_MKFN_TWO_REFUSAL: &str =
    "a `makefilename` format with more than one conversion (vanilla Pd posts \"invalid format string\" and \
     refuses every message) is not lowered";

/// A `%p` conversion (the string of a pointer: an address for a symbol).
pub(crate) const PD_MKFN_PTR_REFUSAL: &str =
    "a `makefilename` `%p` conversion (it prints a pointer) is not lowered in libpd / pdlang mode";

/// A conversion pdlang's formatter does not read as glibc does from what Pd's scan accepts.
pub(crate) const PD_MKFN_SPEC_REFUSAL: &str =
    "a `makefilename` format whose conversion is not `%[flags][width][.precision][h|hh|l|ll]` and one of `d i c o \
     u x X f F e E g G s` (flags `-+ #0`; no length on `c` / `s`, only `l` on a float), or with a `%` after it that \
     is not `%%`, is not lowered in libpd / pdlang mode (glibc's sprintf reads it apart from Pd's scan)";

/// `%a` / `%A` (hexadecimal floats).
pub(crate) const PD_MKFN_HEX_REFUSAL: &str =
    "a `makefilename` `%a` / `%A` conversion is not lowered in libpd / pdlang mode";

/// A creation argument that is not a symbol (Pd's `A_DEFSYM`: bad arguments, no object).
pub(crate) const PD_MKFN_ARG_REFUSAL: &str =
    "a `makefilename` whose format argument is a number, or with more than one argument, is not lowered (vanilla \
     Pd takes one symbol)";

/// A `set` whose format is not one of the box's constant `set <format>` message boxes (a run-time format).
pub(crate) const PD_MKFN_SET_RT_REFUSAL: &str =
    "a `set` into `makefilename` whose format does not come from a constant `set <format>` message box connected to \
     it (a run-time format) is not lowered in libpd / pdlang mode";

/// A `set` without one symbol argument (Pd's `A_SYMBOL` method posts "bad arguments").
pub(crate) const PD_MKFN_SET_ARG_REFUSAL: &str =
    "a `set` into `makefilename` whose argument is not one symbol (vanilla Pd posts \"bad arguments\") is not \
     lowered";

/// A message makefilename has no method for.
pub(crate) const PD_MKFN_MSG_REFUSAL: &str =
    "a message into `makefilename` other than a bang, a float, a symbol, a list or `set` (vanilla Pd posts \"no \
     method\"), or into an inlet it has not, is not lowered";

/// A run-time float into a float conversion (step S7, Q6).
pub(crate) const PD_MKFN_FLOAT_RT_REFUSAL: &str =
    "a run-time float into a `makefilename` float conversion (`%f %e %g`) is not lowered in libpd / pdlang mode \
     (only a constant one is)";

/// A run-time float into `%s` (its `%g` text: step S6).
pub(crate) const PD_MKFN_STR_RT_REFUSAL: &str =
    "a run-time float into a `makefilename` `%s` conversion (its `%g` text) is not lowered in libpd / pdlang mode";

/// A run-time input the analysis does not bound to a finite set.
pub(crate) const PD_MKFN_OPEN_REFUSAL: &str =
    "a run-time input into `makefilename` whose values the queue's interval analysis does not bound to a finite \
     set (a float that may be unbounded, NaN or past the int range, or a symbol from an open source) is not \
     lowered in libpd / pdlang mode";

/// A finite set above [`MKFN_SET_CAP`].
pub(crate) const PD_MKFN_CAP_REFUSAL: &str =
    "a run-time input into `makefilename` that can take more than 4096 values is not lowered in libpd / pdlang \
     mode (a lookup table holds at most 4096 strings)";

/// A constant number glibc would receive through C's undefined conversion, or a string Pd's buffer cannot hold.
pub(crate) const PD_MKFN_RANGE_REFUSAL: &str =
    "a `makefilename` input past the int / unsigned range of its conversion (C's conversion is undefined), or whose \
     string is past Pd's 1000-byte buffer or holds a byte past ASCII, is not lowered in libpd / pdlang mode";

/// A run-time string whose `print` text Pd cuts: `atom_string` (src/m_atom.c:94-107) stops quoting it at
/// `MAXPDSTRING - 2` bytes and ends it with a `*`, which the queue's print does not write.
pub(crate) const PD_MKFN_ESCAPE_REFUSAL: &str =
    "a run-time `makefilename` string whose quoted `print` text is past Pd's 1000-byte buffer (Pd cuts it) is not \
     lowered in libpd / pdlang mode";

/// What a format's conversion accepts (`t_printtype`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accept {
    None,
    Int,
    UInt,
    Float,
    Str,
}

/// A conversion's length modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Len {
    None,
    H,
    Hh,
    L,
    Ll,
}

/// One conversion: `%[flags][width][.precision][length]conv`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spec {
    pub(crate) minus: bool,
    pub(crate) plus: bool,
    pub(crate) space: bool,
    pub(crate) hash: bool,
    pub(crate) zero: bool,
    pub(crate) width: usize,
    pub(crate) prec: Option<usize>,
    pub(crate) len: Len,
    pub(crate) conv: u8,
}

/// A scanned format: the text before and after the conversion (`%%` already one `%`), the conversion, what it
/// accepts and Pd's `x_long`; NONE keeps the whole format, printed as it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MkFmt {
    pub(crate) raw: String,
    pub(crate) accept: Accept,
    pub(crate) long: bool,
    pub(crate) pre: String,
    pub(crate) spec: Option<Spec>,
    pub(crate) post: String,
}

/// Pd's `_formatscan` from byte `i`: the conversion letter's position (None = NONE) and whether an `l` was seen.
fn pd_formatscan(b: &[u8], mut i: usize, long: &mut bool) -> Option<usize> {
    let mut infmt = false;
    while i < b.len() {
        let c = b[i];
        if !infmt && c == b'%' {
            infmt = true;
        } else if infmt {
            if c == b'%' {
                infmt = false;
            } else if b"+- #.0123456789hlL".contains(&c) {
                if c == b'l' {
                    *long = true;
                }
            } else if b"sfFgGeEaAdicouxXp".contains(&c) {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// The literal text of `s` in a format with a conversion: `%%` is one `%`; any other `%` is refused.
fn literal(s: &str) -> Result<String, &'static str> {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '%' && it.next() != Some('%') {
            return Err(PD_MKFN_SPEC_REFUSAL);
        }
        o.push(c);
    }
    Ok(o)
}

/// Scan a format as `makefilename_scanformat` does and read its conversion (module doc).
pub(crate) fn parse_format(fmt: &str) -> Result<MkFmt, &'static str> {
    let b = fmt.as_bytes();
    let mut long = false;
    let Some(at) = pd_formatscan(b, 0, &mut long) else {
        return Ok(MkFmt {
            raw: fmt.to_string(),
            accept: Accept::None,
            long: false,
            pre: String::new(),
            spec: None,
            post: String::new(),
        });
    };
    let mut l2 = long;
    if pd_formatscan(b, at, &mut l2).is_some() {
        return Err(PD_MKFN_TWO_REFUSAL);
    }
    let accept = match b[at] {
        b's' => Accept::Str,
        b'f' | b'F' | b'g' | b'G' | b'e' | b'E' => Accept::Float,
        b'a' | b'A' => return Err(PD_MKFN_HEX_REFUSAL),
        b'd' | b'i' | b'c' => Accept::Int,
        b'o' | b'u' | b'x' | b'X' => Accept::UInt,
        _ => return Err(PD_MKFN_PTR_REFUSAL),
    };
    // The `%` that opens the conversion, as `_formatscan` walks to it.
    let (mut infmt, mut start) = (false, 0);
    for (i, c) in b[..at].iter().enumerate() {
        if *c == b'%' {
            if !infmt {
                start = i;
            }
            infmt = !infmt;
        }
    }
    let mut sp = Spec {
        minus: false,
        plus: false,
        space: false,
        hash: false,
        zero: false,
        width: 0,
        prec: None,
        len: Len::None,
        conv: b[at],
    };
    let mut j = start + 1;
    while j < at {
        match b[j] {
            b'-' => sp.minus = true,
            b'+' => sp.plus = true,
            b' ' => sp.space = true,
            b'#' => sp.hash = true,
            b'0' => sp.zero = true,
            _ => break,
        }
        j += 1;
    }
    let digits = |j: &mut usize| -> usize {
        let mut v = 0usize;
        while *j < at && b[*j].is_ascii_digit() {
            v = v.saturating_mul(10).saturating_add((b[*j] - b'0') as usize);
            *j += 1;
        }
        v
    };
    sp.width = digits(&mut j);
    if j < at && b[j] == b'.' {
        j += 1;
        sp.prec = Some(digits(&mut j));
    }
    let rest = &b[j..at];
    sp.len = match rest {
        b"" => Len::None,
        b"h" => Len::H,
        b"hh" => Len::Hh,
        b"l" => Len::L,
        b"ll" => Len::Ll,
        _ => return Err(PD_MKFN_SPEC_REFUSAL),
    };
    let len_ok = match accept {
        Accept::Str => sp.len == Len::None,
        Accept::Float => matches!(sp.len, Len::None | Len::L),
        _ => sp.conv != b'c' || sp.len == Len::None,
    };
    if !len_ok || sp.width >= MAXPDSTRING || sp.prec.is_some_and(|p| p >= MAXPDSTRING) {
        return Err(PD_MKFN_SPEC_REFUSAL);
    }
    Ok(MkFmt {
        raw: fmt.to_string(),
        accept,
        long,
        pre: literal(&fmt[..start])?,
        spec: Some(sp),
        post: literal(&fmt[at + 1..])?,
    })
}

/// `s` padded to the spec's width (`-`: on the right).
fn pad(sp: &Spec, s: String) -> String {
    if s.len() >= sp.width {
        return s;
    }
    let fill = " ".repeat(sp.width - s.len());
    if sp.minus {
        s + &fill
    } else {
        fill + &s
    }
}

/// `sign` + `prefix` + `body` padded as glibc pads a number: zeros after the prefix for the `0` flag (`zero_ok`),
/// otherwise spaces.
fn pad_num(sp: &Spec, sign: &str, prefix: &str, body: String, zero_ok: bool) -> String {
    let n = sign.len() + prefix.len() + body.len();
    if sp.zero && !sp.minus && zero_ok && n < sp.width {
        return format!("{}{}{}{}", sign, prefix, "0".repeat(sp.width - n), body);
    }
    pad(sp, format!("{}{}{}", sign, prefix, body))
}

/// The digits of `v` in `base` under the precision (`%.0d` of 0: none).
fn int_digits(sp: &Spec, v: u64, base: u32, upper: bool) -> String {
    let mut d = match (base, upper) {
        (8, _) => format!("{:o}", v),
        (16, false) => format!("{:x}", v),
        (16, true) => format!("{:X}", v),
        _ => format!("{}", v),
    };
    if let Some(p) = sp.prec {
        if p == 0 && v == 0 {
            d.clear();
        }
        if d.len() < p {
            d = "0".repeat(p - d.len()) + &d;
        }
    }
    d
}

/// `%d` / `%i` of `v` (already cast to the length's type).
fn fmt_signed(sp: &Spec, v: i64) -> String {
    let sign = if v < 0 {
        "-"
    } else if sp.plus {
        "+"
    } else if sp.space {
        " "
    } else {
        ""
    };
    let d = int_digits(sp, v.unsigned_abs(), 10, false);
    pad_num(sp, sign, "", d, sp.prec.is_none())
}

/// `%o %u %x %X` of `v` (already cast to the length's type).
fn fmt_unsigned(sp: &Spec, v: u64) -> String {
    let (base, upper) = match sp.conv {
        b'o' => (8, false),
        b'x' => (16, false),
        b'X' => (16, true),
        _ => (10, false),
    };
    let mut d = int_digits(sp, v, base, upper);
    let mut prefix = "";
    if sp.hash {
        match sp.conv {
            b'o' if !d.starts_with('0') => d.insert(0, '0'),
            b'x' if v != 0 => prefix = "0x",
            b'X' if v != 0 => prefix = "0X",
            _ => {}
        }
    }
    pad_num(sp, "", prefix, d, sp.prec.is_none())
}

/// `%e`'s mantissa and exponent of a finite `x >= 0` at precision `p` (exact, round-half-even as glibc).
fn exp_parts(x: f64, p: usize) -> (String, i32) {
    let s = format!("{:.*e}", p, x);
    let (m, e) = s.split_once('e').expect("exponent form");
    (m.to_string(), e.parse().expect("exponent"))
}

/// `%e`'s body (no sign) of a finite `x >= 0`.
fn e_body(x: f64, p: usize, hash: bool, upper: bool) -> String {
    let (mut m, e) = exp_parts(x, p);
    if p == 0 && hash {
        m.push('.');
    }
    format!(
        "{}{}{}{:02}",
        m,
        if upper { 'E' } else { 'e' },
        if e < 0 { '-' } else { '+' },
        e.unsigned_abs()
    )
}

/// Drop the trailing zeros of a fraction, and its point when nothing is left (`%g` without `#`).
fn trim_frac(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `%f %F %e %E %g %G` of `x` (a C double).
fn fmt_float(sp: &Spec, x: f64) -> String {
    let upper = sp.conv.is_ascii_uppercase();
    let sign = if x.is_sign_negative() {
        "-"
    } else if sp.plus {
        "+"
    } else if sp.space {
        " "
    } else {
        ""
    };
    let a = x.abs();
    if !a.is_finite() {
        let t = if a.is_nan() { "nan" } else { "inf" };
        let t = if upper {
            t.to_uppercase()
        } else {
            t.to_string()
        };
        return pad_num(sp, sign, "", t, false);
    }
    let p = sp.prec.unwrap_or(6);
    let body = match sp.conv.to_ascii_lowercase() {
        b'f' => {
            let mut s = format!("{:.*}", p, a);
            if p == 0 && sp.hash {
                s.push('.');
            }
            s
        }
        b'e' => e_body(a, p, sp.hash, upper),
        _ => {
            let p = p.max(1);
            let x_exp = if a == 0.0 { 0 } else { exp_parts(a, p - 1).1 };
            if (p as i32) > x_exp && x_exp >= -4 {
                let fp = (p as i32 - 1 - x_exp) as usize;
                let mut s = format!("{:.*}", fp, a);
                if sp.hash {
                    if !s.contains('.') {
                        s.push('.');
                    }
                } else {
                    s = trim_frac(&s);
                }
                s
            } else {
                let s = e_body(a, p - 1, sp.hash, upper);
                if sp.hash {
                    s
                } else {
                    let (m, e) = s.split_at(s.find(['e', 'E']).expect("exponent"));
                    trim_frac(m) + e
                }
            }
        }
    };
    pad_num(sp, sign, "", body, true)
}

/// glibc's `%g` of `f` (Pd's `%s` of a float, and `atom_string`'s text of a float atom).
pub(crate) fn g_text(f: f32) -> String {
    let sp = Spec {
        minus: false,
        plus: false,
        space: false,
        hash: false,
        zero: false,
        width: 0,
        prec: None,
        len: Len::None,
        conv: b'g',
    };
    fmt_float(&sp, f as f64)
}

/// `%s` of `s`.
fn fmt_str(sp: &Spec, s: &str) -> String {
    let t = match sp.prec {
        Some(p) if p < s.len() => {
            let mut k = p;
            while !s.is_char_boundary(k) {
                k -= 1;
            }
            &s[..k]
        }
        _ => s,
    };
    pad(sp, t.to_string())
}

/// The value an integer conversion is given (already clamped / truncated by Pd), formatted.
fn fmt_intval(f: &MkFmt, sp: &Spec, v: i64) -> String {
    if f.accept == Accept::Int {
        if sp.conv == b'c' {
            return pad(sp, char::from(v as u8).to_string());
        }
        let v = match sp.len {
            Len::H => v as i16 as i64,
            Len::Hh => v as i8 as i64,
            Len::None if !f.long => v as i32 as i64,
            _ => v,
        };
        fmt_signed(sp, v)
    } else {
        let u = v as u64;
        let u = match sp.len {
            Len::H => u as u16 as u64,
            Len::Hh => u as u8 as u64,
            Len::None if !f.long => u as u32 as u64,
            _ => u,
        };
        fmt_unsigned(sp, u)
    }
}

/// `buf` as Pd sends it: up to the first NUL; refused past the buffer or with a byte past ASCII.
fn finish(f: &MkFmt, body: String) -> Result<String, &'static str> {
    let s = format!("{}{}{}", f.pre, body, f.post);
    if s.len() >= MAXPDSTRING {
        return Err(PD_MKFN_RANGE_REFUSAL);
    }
    let s = match s.find('\0') {
        Some(k) => s[..k].to_string(),
        None => s,
    };
    if !s.is_ascii() {
        return Err(PD_MKFN_RANGE_REFUSAL);
    }
    Ok(s)
}

/// The raw format (NONE, or a bang into `%s`): `sprintf(buf, "%s", fmt)`.
fn raw(f: &MkFmt) -> Result<String, &'static str> {
    if f.raw.len() >= MAXPDSTRING || !f.raw.is_ascii() {
        return Err(PD_MKFN_RANGE_REFUSAL);
    }
    Ok(f.raw.clone())
}

/// The number conversion of 0 (a symbol or a bang into it).
fn zero(f: &MkFmt) -> Result<String, &'static str> {
    let sp = f.spec.as_ref().expect("a conversion");
    match f.accept {
        Accept::Float => finish(f, fmt_float(sp, 0.0)),
        _ => finish(f, fmt_intval(f, sp, 0)),
    }
}

/// `makefilename_float`: the string a float `x` makes ("" = nothing is sent).
pub(crate) fn mkfn_float(f: &MkFmt, x: f32) -> Result<String, &'static str> {
    let Some(sp) = f.spec.as_ref() else {
        return raw(f);
    };
    match f.accept {
        Accept::Int => {
            let lim = if f.long {
                9.223_372e18
            } else {
                2_147_483_648.0
            };
            if !(x > -lim - 1.0 && x < lim) {
                return Err(PD_MKFN_RANGE_REFUSAL);
            }
            finish(f, fmt_intval(f, sp, x.trunc() as i64))
        }
        Accept::UInt => {
            let lim = if f.long {
                1.844_674_4e19
            } else {
                4_294_967_296.0
            };
            if x.is_nan() || x >= lim {
                return Err(PD_MKFN_RANGE_REFUSAL);
            }
            let v = if x < 0.0 { 0 } else { x.trunc() as u64 };
            finish(f, fmt_intval(f, sp, v as i64))
        }
        Accept::Float => finish(f, fmt_float(sp, x as f64)),
        Accept::Str => finish(f, fmt_str(sp, &g_text(x))),
        Accept::None => raw(f),
    }
}

/// `makefilename_symbol`: the string a symbol `s` makes.
pub(crate) fn mkfn_symbol(f: &MkFmt, s: &str) -> Result<String, &'static str> {
    match (f.accept, f.spec.as_ref()) {
        (Accept::Str, Some(sp)) => finish(f, fmt_str(sp, s)),
        (Accept::None, _) | (_, None) => raw(f),
        _ => zero(f),
    }
}

/// `makefilename_bang`: the string a bang makes.
pub(crate) fn mkfn_bang(f: &MkFmt) -> Result<String, &'static str> {
    match f.accept {
        Accept::Int | Accept::UInt | Accept::Float => zero(f),
        Accept::Str | Accept::None => raw(f),
    }
}

/// Is `n` a `makefilename` box (the pd modes lower it; hvcc mode refuses the class)?
pub(crate) fn is_pd_mkfn_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "makefilename"
}

/// A box's format (`makefilename_new`: `file.%d` without an argument or with the empty symbol).
pub(crate) fn box_format(n: &Node) -> Result<MkFmt, &'static str> {
    let s = match n.args.as_slice() {
        [] => "file.%d",
        [Arg::Sym(s)] if s.is_empty() => "file.%d",
        [Arg::Sym(s)] => return parse_format(&loaded_format(s)),
        _ => return Err(PD_MKFN_ARG_REFUSAL),
    };
    parse_format(s)
}

/// The format Pd's box holds for the argument `s` as the file spells it: `binbuf_text` and `binbuf_restore`
/// (src/m_binbuf.c) take its escapes off, so `a\;%d` and `a\\\;%d` are `a;%d` and `a\\%d` is `a%d`
/// ([`pdlang_front::pdlex::restore_arg`]), `x\ y\;%d` is `x y;%d`, and `\\\$0-%d` is the plain `$0-%d`. A text that
/// restores to a dollar symbol (`\$1-%d`, the front end's spelling of an unexpanded dollar) is kept as it is.
pub(crate) fn loaded_format(s: &str) -> String {
    use pdlang_front::pdlex::{restore_arg, Restored};
    match restore_arg(s) {
        Some(Restored::Symbol(r)) if s.contains('\\') => r,
        _ => s.to_string(),
    }
}

/// The first `makefilename` of a pd-mode patch whose box is refused before any message (its argument or format).
pub(crate) fn pd_mkfn_shape_refusal(nodes: &[Node]) -> Option<(&Node, &'static str)> {
    nodes
        .iter()
        .filter(|n| is_pd_mkfn_box(n))
        .find_map(|n| box_format(n).err().map(|w| (n, w)))
}

/// Does `s` hold a byte `atom_string` (src/m_atom.c:89-93) quotes: a `;` `,` `\` or space, or a `$` before a digit?
pub(in crate::control) fn needs_escape(s: &str) -> bool {
    escapes(s) > 0
}

/// How many bytes of `s` `atom_string` quotes ([`needs_escape`]).
fn escapes(s: &str) -> usize {
    let b = s.as_bytes();
    b.iter()
        .enumerate()
        .filter(|&(i, c)| {
            matches!(c, b';' | b',' | b'\\' | b' ')
                || (*c == b'$' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        })
        .count()
}

/// Does Pd's `print` cut `s`? `atom_string` writes a quoted symbol into `MAXPDSTRING - 2` bytes (src/m_atom.c:96-106).
/// A quoted text of exactly that length, which Pd writes whole, counts too: the queue's quoting
/// ([`super::super::print_sym_text`]) leaves such a text unquoted.
pub(crate) fn print_cut(s: &str) -> bool {
    let e = escapes(s);
    e > 0 && s.len() + e >= MAXPDSTRING - 2
}

/// The kinds of run-time input the analysis bounds: a float (into an integer conversion), an id (into `%s`), or the
/// id that names a send's target (the send-name switches of symvals.rs: part `k` of a message box's `;` parts, 0 for
/// a `send` or a `value`), or the run-time argument a message box's dollar symbol is realised from (dollsym.rs: atom
/// `a` of the box's message `m`), or an input of ELSE's `format` (elseformat.rs: slot `k`'s run-time float, 0, or
/// symbol, 1, the id its cell holds, 2, and the box's output id, 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MkKind {
    F,
    Id,
    Name(u16),
    DollSym(u16, u16),
    Fmt(u16, u8),
}

/// The intervals of each box's run-time inputs, from the last probe generation ([`mkfn_domains`]).
pub(crate) type MkDoms = HashMap<(NodeId, MkKind), Iv>;

/// The generation's `makefilename` state ([`QSim::mkfn`]): a probe generation records its run-time inputs in
/// `probe`'s tables; both read the domains of the round before.
#[derive(Clone, Debug, Default)]
pub(crate) struct MkSim {
    pub(crate) probe: bool,
    pub(crate) doms: MkDoms,
    /// A probe's recording table per box and kind (the plan never holds one).
    pub(crate) probe_tabs: HashMap<u32, (NodeId, MkKind)>,
}

/// One box's lookup: its table, the integer (or id) of entry 0, the entries and whether one is the empty string.
pub(in crate::control) struct MkTab {
    pub(in crate::control) t: u32,
    pub(in crate::control) lo: i64,
    pub(in crate::control) len: usize,
    pub(in crate::control) min_id: u32,
    pub(in crate::control) max_id: u32,
    has_empty: bool,
}

/// Every probe recording ([`MkSim::probe_tabs`]) in `body`: (box, kind, the recorded value). `load`: target 0's
/// facts, whose decided `If`s add only the arm the load runs.
fn probe_reads(
    body: &[QStmt],
    tabs: &HashMap<u32, (NodeId, MkKind)>,
    load: Option<&HashMap<u32, Iv>>,
    out: &mut Vec<(NodeId, MkKind, QV)>,
) {
    for s in body {
        match s {
            QStmt::Let(_, QE::TabRead(t, v)) => {
                if let Some((n, k)) = tabs.get(t) {
                    out.push((*n, *k, v.clone()));
                }
            }
            QStmt::If(c, a, b) => {
                for arm in super::super::range::load_arms(c, a, b, load) {
                    probe_reads(arm, tabs, load, out);
                }
            }
            _ => {}
        }
    }
}

/// The domains a probe generation's analysis gives each box: the join of the intervals of every value it recorded
/// (`facts` None: the analysis found no fixed point, every input is TOP).
pub(crate) fn mkfn_domains(
    targets: &[QTarget],
    tabs: &HashMap<u32, (NodeId, MkKind)>,
    facts: Option<&RangeFacts>,
) -> MkDoms {
    let mut d: MkDoms = HashMap::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut reads = Vec::new();
        let load = facts.and_then(|f| f.loc.first()).filter(|_| ti == 0);
        probe_reads(&t.body, tabs, load, &mut reads);
        for (n, k, v) in reads {
            let iv = match (&v, facts) {
                (QV::K(x), _) => Iv::k(*x),
                (QV::L(l), Some(f)) => f
                    .loc
                    .get(ti)
                    .and_then(|m| m.get(l))
                    .cloned()
                    .unwrap_or(Iv::TOP),
                (QV::L(_), None) => Iv::TOP,
            };
            let e = d.entry((n, k)).or_insert(Iv::EMPTY);
            *e = e.join(&iv);
        }
    }
    d
}

/// The integers `(int) f` takes for every non-NaN `f` of `iv` (None: open, NaN or past `lim`).
pub(in crate::control) fn int_span(iv: &Iv, lim: f64) -> Option<(i64, i64)> {
    if iv.nan || iv.empty() || !(iv.lo > -lim - 1.0 && iv.hi < lim) {
        return None;
    }
    Some((iv.lo.trunc() as i64, iv.hi.trunc() as i64))
}

/// The message a made string is sent as (nothing for the empty string).
fn sym_msg(s: String) -> Option<Vec<QAtom>> {
    if s.is_empty() {
        None
    } else {
        Some(vec![QAtom::Sym("symbol".into()), QAtom::Sym(s)])
    }
}

impl<'a> QSim<'a> {
    /// A message into a pd-mode `makefilename` (module doc).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::control) fn pd_mkfn_q(
        &mut self,
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if inlet != InletIdx::new(0) {
            return Err(cerr(n, PD_MKFN_MSG_REFUSAL));
        }
        let fmts = self.mkfn_formats(n)?;
        if let [QAtom::Sym(s), rest @ ..] = msg {
            if s == "set" {
                return match rest {
                    [QAtom::Sym(x)] => match fmts.iter().position(|(r, _)| r == x) {
                        Some(_) if fmts.len() == 1 => Ok(()),
                        Some(k) => {
                            let c = self.cell(node.untyped(), 0.0);
                            self.push(out, QStmt::Store(c, QV::K(k as f32)))
                        }
                        None => Err(cerr(n, PD_MKFN_SET_RT_REFUSAL)),
                    },
                    [QAtom::Id(_)] => Err(cerr(n, PD_MKFN_SET_RT_REFUSAL)),
                    _ => Err(cerr::<Diag>(n, PD_MKFN_SET_ARG_REFUSAL).code(Code::BadArgument)),
                };
            }
        }
        if fmts.len() == 1 {
            return self.mkfn_one(node, n, &fmts[0].1, 0, msg, out, depth);
        }
        // `makefilename_set` among the constant formats: the format cell's index selects each format's lowering.
        let c = self.cell(node.untyped(), 0.0);
        let sel = self.let_(out, QE::Load(c))?;
        let mut chain: Vec<QStmt> = Vec::new();
        for (k, (_, f)) in fmts.iter().enumerate().rev() {
            let mut b = Vec::new();
            self.mkfn_one(node, n, f, k, msg, &mut b, depth)?;
            if k + 1 == fmts.len() {
                chain = b;
                continue;
            }
            chain = vec![QStmt::If(
                QCond::BitsEq(sel.clone(), (k as f32).to_bits()),
                b,
                chain,
            )];
            self.nstmt += 1;
        }
        for s in chain {
            self.push(out, s)?;
        }
        Ok(())
    }

    /// The formats box `n` can hold: its creation format, then the format of each constant `set <format>` message
    /// box connected to its inlet, each once (Pd's `makefilename_set`; a second conversion is Pd's "invalid format
    /// string" post).
    fn mkfn_formats(&self, n: &Node) -> Result<Vec<(String, MkFmt)>, Diag> {
        let raw0 = match n.args.as_slice() {
            [Arg::Sym(s)] if !s.is_empty() => s.clone(),
            _ => "file.%d".to_string(),
        };
        let mut v = vec![(raw0, box_format(n).map_err(|w| cerr::<Diag>(n, w))?)];
        for e in &self.p.edges {
            if e.dst_node != n.index || e.dst_inlet != InletIdx::new(0) {
                continue;
            }
            let Some(m) = self.p.node(e.src_node) else {
                continue;
            };
            if m.kind != NodeKind::Placeholder || m.name != "msg" {
                continue;
            }
            let x = match m.body.as_slice() {
                [s, x]
                    if s == "set"
                        && pdlang_front::pdlex::atom_float(self.p.compat, x).is_none()
                        && super::super::plain_symbol(x) =>
                {
                    x.clone()
                }
                _ => continue,
            };
            if !v.iter().any(|(r, _)| *r == x) {
                let f = parse_format(&x).map_err(|w| cerr::<Diag>(n, w))?;
                v.push((x, f));
            }
        }
        Ok(v)
    }

    /// A message (not `set`) into box `n` under its format `f`, the box's format `fk` (module doc).
    #[allow(clippy::too_many_arguments)]
    fn mkfn_one(
        &mut self,
        node: NodeId,
        n: &Node,
        f: &MkFmt,
        fk: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let f = f.clone();
        let k = |r: Result<String, &'static str>| r.map(sym_msg).map_err(|w| range_refusal(n, w));
        // A list (`pd_defaultlist`: empty = bang, one atom its method; more: `obj_list`, whose first atom goes to
        // the float or symbol method, the rest to inlets the box has not) is the message of its first atom.
        let first: Vec<QAtom>;
        let msg = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => {
                first = match rest.first() {
                    None => vec![QAtom::Bang],
                    Some(QAtom::F(v)) => vec![QAtom::F(v.clone())],
                    Some(a) => vec![QAtom::Sym("symbol".into()), a.clone()],
                };
                &first[..]
            }
            [QAtom::F(_), _, ..] => &msg[..1],
            _ => msg,
        };
        let m = match msg {
            [] | [QAtom::Bang] => k(mkfn_bang(&f))?,
            [QAtom::Sym(s)] if s == "bang" => k(mkfn_bang(&f))?,
            [QAtom::F(QV::K(x))] => k(mkfn_float(&f, *x))?,
            [QAtom::Sym(s), QAtom::F(QV::K(x))] if s == "float" => k(mkfn_float(&f, *x))?,
            [QAtom::F(v)] => return self.mkfn_rt_float(node, n, &f, fk, v, out, depth),
            [QAtom::Sym(s), QAtom::F(v)] if s == "float" => {
                return self.mkfn_rt_float(node, n, &f, fk, v, out, depth)
            }
            [QAtom::Sym(s)] if s == "symbol" => k(mkfn_symbol(&f, ""))?,
            [QAtom::Sym(s), a, ..] if s == "symbol" => match a {
                QAtom::Sym(x) => k(mkfn_symbol(&f, x))?,
                QAtom::Id(v) if f.accept == Accept::Str => {
                    return self.mkfn_rt_id(node, n, &f, fk, v, out, depth)
                }
                QAtom::Id(_) => k(mkfn_symbol(&f, ""))?,
                _ => return Err(cerr(n, PD_MKFN_MSG_REFUSAL)),
            },
            _ => return Err(cerr(n, PD_MKFN_MSG_REFUSAL)),
        };
        match m {
            Some(m) => self.emit(node.untyped(), OutletIdx::new(0), &m, out, depth),
            None => Ok(()),
        }
    }

    /// A probe generation's recording of a run-time input `v` of box `node` (module doc): the value, read from the
    /// box's recording table so the analysis finds it, and the output id it stands for (the interval of the ids
    /// of the box's table when its domain is known, otherwise any value).
    pub(in crate::control) fn mkfn_probe(
        &mut self,
        node: NodeId,
        kind: MkKind,
        v: &QV,
        tab: Option<(u32, u32)>,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        let key = format!("\0mkfn-probe\0{}\0{:?}", node, kind);
        let t = self.pd_array_table(key, vec![0.0]);
        self.mkfn.probe_tabs.insert(t, (node, kind));
        let r = self.let_(out, QE::TabRead(t, v.clone()))?;
        match tab {
            Some((lo, hi)) => {
                let a = self.let_(out, QE::PdIdx(hi - lo + 1, r))?;
                self.let_(out, QE::Bin(BinOp::Add, QV::K(lo as f32), a))
            }
            None => Ok(r),
        }
    }

    /// Send the id `id` read from box `node`'s table `tb` (nothing when it is the empty string's).
    fn mkfn_send(
        &mut self,
        node: NodeId,
        tb: &MkTab,
        id: QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let m = [QAtom::Sym("symbol".into()), QAtom::Id(id.clone())];
        if !tb.has_empty {
            return self.emit(node.untyped(), OutletIdx::new(0), &m, out, depth);
        }
        let mut b = Vec::new();
        self.emit(node.untyped(), OutletIdx::new(0), &m, &mut b, depth)?;
        self.nstmt += 1;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(id, 0f32.to_bits()), Vec::new(), b),
        )
    }

    /// The table of box `node`'s strings `strs` (entry `k` the string of input `lo + k`) under its format `fk`,
    /// registered once per box and format.
    pub(in crate::control) fn mkfn_table(
        &mut self,
        n: &Node,
        kind: MkKind,
        fk: usize,
        lo: i64,
        strs: Vec<String>,
    ) -> Result<MkTab, Diag> {
        let mut ids = Vec::with_capacity(strs.len());
        let mut has_empty = false;
        for s in &strs {
            if print_cut(s) {
                return Err(cerr(n, PD_MKFN_ESCAPE_REFUSAL));
            }
            has_empty |= s.is_empty();
            ids.push(self.syms.intern(s));
        }
        let (min_id, max_id) = (
            *ids.iter().min().expect("a string"),
            *ids.iter().max().expect("a string"),
        );
        let key = if fk == 0 {
            format!("\0mkfn\0{}\0{:?}", n.index, kind)
        } else {
            format!("\0mkfn\0{}\0{:?}\0{}", n.index, kind, fk)
        };
        let t = self.pd_array_table(key, ids.iter().map(|i| *i as f32).collect());
        Ok(MkTab {
            t,
            lo,
            len: strs.len(),
            min_id,
            max_id,
            has_empty,
        })
    }

    /// A run-time float `v` into box `n`'s integer conversion (its format `fk`): the lookup on `(int) v` (module
    /// doc).
    #[allow(clippy::too_many_arguments)]
    fn mkfn_rt_float(
        &mut self,
        node: NodeId,
        n: &Node,
        f: &MkFmt,
        fk: usize,
        v: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match f.accept {
            Accept::None => {
                let m = raw(f).map(sym_msg).map_err(|w| range_refusal(n, w))?;
                return match m {
                    Some(m) => self.emit(node.untyped(), OutletIdx::new(0), &m, out, depth),
                    None => Ok(()),
                };
            }
            Accept::Float => return Err(cerr(n, PD_MKFN_FLOAT_RT_REFUSAL)),
            Accept::Str => return Err(cerr(n, PD_MKFN_STR_RT_REFUSAL)),
            Accept::Int | Accept::UInt => {}
        }
        let lim = match (f.accept, f.long) {
            (Accept::Int, false) => 2_147_483_648.0,
            (Accept::UInt, false) => 4_294_967_296.0,
            _ => 9_007_199_254_740_992.0,
        };
        let span = self
            .mkfn
            .doms
            .get(&(node, MkKind::F))
            .and_then(|iv| int_span(iv, lim))
            .map(|(a, b)| {
                if f.accept == Accept::UInt {
                    (a.max(0), b.max(0))
                } else {
                    (a, b)
                }
            });
        let tb = match span {
            Some((a, b)) if ((b - a) as usize) < MKFN_SET_CAP => {
                let strs = (a..=b)
                    .map(|i| mkfn_float(f, i as f32))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|w| range_refusal(n, w))?;
                Some(self.mkfn_table(n, MkKind::F, fk, a, strs)?)
            }
            Some(_) if !self.mkfn.probe => return Err(cerr(n, PD_MKFN_CAP_REFUSAL)),
            _ if !self.mkfn.probe => return Err(cerr(n, PD_MKFN_OPEN_REFUSAL)),
            _ => None,
        };
        if self.mkfn.probe {
            let id = self.mkfn_probe(
                node,
                MkKind::F,
                v,
                tb.as_ref().map(|t| (t.min_id, t.max_id)),
                out,
            )?;
            let m = [QAtom::Sym("symbol".into()), QAtom::Id(id)];
            return self.emit(node.untyped(), OutletIdx::new(0), &m, out, depth);
        }
        let tb = tb.expect("a table");
        // `(int) v - lo`, in range: for a non-negative `lo` the float less `lo` (exact: `v >= lo`, or `lo` is 0 and
        // a negative `v` is clamped to entry 0 as UINT's 0 and INT's 0 for `-1 < v < 0`); otherwise the clamped
        // indices of `v` and `-v` (one of them is 0), whose difference is `(int) v`.
        let idx = if tb.lo >= 0 {
            let x = if tb.lo > 0 {
                self.let_(out, QE::Bin(BinOp::Sub, v.clone(), QV::K(tb.lo as f32)))?
            } else {
                v.clone()
            };
            self.let_(out, QE::PdIdx(tb.len as u32, x))?
        } else {
            let hi = tb.lo + tb.len as i64 - 1;
            let pos = self.let_(out, QE::PdIdx((hi.max(0) + 1) as u32, v.clone()))?;
            let neg_v = self.let_(out, QE::Bin(BinOp::Sub, QV::K(0.0), v.clone()))?;
            let neg = self.let_(out, QE::PdIdx((-tb.lo + 1) as u32, neg_v))?;
            let d = self.let_(out, QE::Bin(BinOp::Sub, pos, neg))?;
            self.let_(out, QE::Bin(BinOp::Add, d, QV::K((-tb.lo) as f32)))?
        };
        let id = self.let_(out, QE::TabRead(tb.t, idx))?;
        self.mkfn_send(node, &tb, id, out, depth)
    }

    /// A run-time id `v` into box `n`'s `%s` (its format `fk`): the lookup on the id (module doc).
    #[allow(clippy::too_many_arguments)]
    fn mkfn_rt_id(
        &mut self,
        node: NodeId,
        n: &Node,
        f: &MkFmt,
        fk: usize,
        v: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let nsyms = self.syms.names().len() as i64;
        let span = self
            .mkfn
            .doms
            .get(&(node, MkKind::Id))
            .and_then(|iv| int_span(iv, 4_294_967_296.0))
            .filter(|(a, b)| *a >= 0 && *b < nsyms);
        let tb = match span {
            Some((a, b)) if ((b - a) as usize) < MKFN_SET_CAP => {
                let names: Vec<String> = self.syms.names()[a as usize..=b as usize].to_vec();
                let strs = names
                    .iter()
                    .map(|s| mkfn_symbol(f, s))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|w| range_refusal(n, w))?;
                Some(self.mkfn_table(n, MkKind::Id, fk, a, strs)?)
            }
            Some(_) if !self.mkfn.probe => return Err(cerr(n, PD_MKFN_CAP_REFUSAL)),
            _ if !self.mkfn.probe => return Err(cerr(n, PD_MKFN_OPEN_REFUSAL)),
            _ => None,
        };
        if self.mkfn.probe {
            let id = self.mkfn_probe(
                node,
                MkKind::Id,
                v,
                tb.as_ref().map(|t| (t.min_id, t.max_id)),
                out,
            )?;
            let m = [QAtom::Sym("symbol".into()), QAtom::Id(id)];
            return self.emit(node.untyped(), OutletIdx::new(0), &m, out, depth);
        }
        let tb = tb.expect("a table");
        let x = if tb.lo > 0 {
            self.let_(out, QE::Bin(BinOp::Sub, v.clone(), QV::K(tb.lo as f32)))?
        } else {
            v.clone()
        };
        let idx = self.let_(out, QE::PdIdx(tb.len as u32, x))?;
        let id = self.let_(out, QE::TabRead(tb.t, idx))?;
        self.mkfn_send(node, &tb, id, out, depth)
    }
}
