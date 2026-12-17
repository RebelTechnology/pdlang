//! Pd's `oscformat` and `oscparse` (src/x_misc.c at f009fd8d) in the pd modes: a list written as the bytes of an OSC
//! message (an address, a `,`-led type string and 4-byte-aligned data) and a list of bytes read back into an
//! address and its values. The static schedule runs both on the messages it knows (`Sim::pd_osc`); the run-time
//! queue refuses them ([`PD_OSC_QUEUE_REFUSAL`]). hvcc mode never builds them (hvcc rejects both classes).

use super::super::{hash_atom, sym_of, Arg, MAtom, Node, NodeKind};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};

/// The run-time queue's refusal of a pd-mode `oscformat` / `oscparse`.
pub(crate) const PD_OSC_QUEUE_REFUSAL: &str =
    "`oscformat` / `oscparse` on the run-time queue (a list whose length is the length of an OSC packet built from \
     a run-time message, or the message read from a run-time list of bytes) is not modelled; only the static \
     loadbang schedule lowers them";

/// Pd's `MAXPDSTRING` (src/m_pd.h): the buffer `atom_string` writes an address part into and `grabstring` reads
/// a string into.
const MAXPDSTRING: usize = 1000;

/// Is `n` an `oscformat` or `oscparse` box?
pub(crate) fn is_pd_osc(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "oscformat" | "oscparse")
}

/// What an `oscformat` box holds: its address (`x_pathbuf`) and its type string (`x_format`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OscFormat {
    pub(crate) path: String,
    pub(crate) format: String,
}

/// One step of a box's answer to a message: a message sent on an outlet, or one of Pd's console errors (its words).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum OscOut {
    Send(usize, Vec<MAtom>),
    Post(Vec<String>),
}

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_string).collect()
}

/// A creation argument as the message atom Pd holds for it.
fn arg_atom(a: &Arg) -> MAtom {
    match a {
        Arg::Num(v) => MAtom::F(*v as f32),
        Arg::Sym(s) => MAtom::Sym(s.clone()),
    }
}

/// `oscformat_format`: `Ok(Some(post))` for a type letter other than f / i / s / b (Pd posts and keeps the old type
/// string), `Ok(None)` when `fmt` is taken.
fn format_post(fmt: &str) -> Option<Vec<String>> {
    let bad = fmt.find(|c| !matches!(c, 'f' | 'i' | 's' | 'b'))?;
    Some(words(&format!(
        "oscformat '{}' may only contain 'f', 'i'. 's', and/or 'b'",
        &fmt[bad..]
    )))
}

/// `oscformat_set` of `atoms`: each atom's `atom_string` after a `/`, a symbol that starts with `/` without
/// another. `Err`, the refusal, for an atom the simulation has no Pd text for.
fn set_path(atoms: &[MAtom]) -> Result<String, Diag> {
    let mut path = String::new();
    for a in atoms {
        let text = match a {
            MAtom::F(v) => super::super::symvals::makefilename::g_text(*v),
            MAtom::Bang => return Err("a bang atom inside a message is not modelled".into()),
            a if hash_atom(a).is_some() => {
                return Err("a hashed symbol (hvcc's `symbol` cell) is not modelled".into())
            }
            a => {
                let name = sym_of(a).unwrap_or_default();
                if name.len() > MAXPDSTRING / 2 {
                    return Err(diag!(
                        "an address part of more than {} bytes (vanilla Pd cuts its text) is not modelled",
                        MAXPDSTRING / 2
                    ));
                }
                let t = super::fudi::print_sym_text(name);
                if t.starts_with('/') {
                    path.push_str(&t);
                    continue;
                }
                t
            }
        };
        path.push('/');
        path.push_str(&text);
    }
    Ok(path)
}

/// An `oscformat` box's state at creation (`oscformat_new`): `-f <types>` first (two symbols) sets the type
/// string, the other arguments the address. `Err`, the refusal: a creation `-f` Pd answers with its post at load.
pub(crate) fn oscformat_new(n: &Node) -> Result<OscFormat, Diag> {
    let mut args: Vec<MAtom> = n.args.iter().map(arg_atom).collect();
    let mut format = String::new();
    if let [MAtom::Sym(f), MAtom::Sym(t), ..] = args.as_slice() {
        if f == "-f" {
            if let Some(post) = format_post(t) {
                return Err(diag!(
                    "a creation type string with a letter other than f, i, s or b (vanilla Pd posts \"{}\" at \
                     load) is not modelled",
                    post.join(" ")
                ));
            }
            format = t.clone();
            args.drain(..2);
        }
    }
    Ok(OscFormat {
        path: set_path(&args)?,
        format,
    })
}

/// Pd's `oscformat` (state `st`) on message `msg` into its inlet: `set` replaces the address, `format` the type
/// string (or posts), the list method (which a bang, a float and a symbol reach too, `pd_defaultbang` / `_float` /
/// `_symbol`, src/m_class.c) sends the packet's bytes or posts; any other selector is Pd's "no method" post.
/// `Err`, the refusal.
pub(crate) fn pd_oscformat(st: &mut OscFormat, msg: &[MAtom]) -> Result<Vec<OscOut>, Diag> {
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
                 object 'oscformat'\") is not modelled",
            )
            .code(Code::BadArgument))
        }
        [MAtom::Sym(s), a, ..] if s == "symbol" && !matches!(a, MAtom::F(_) | MAtom::Bang) => {
            vec![a.clone()]
        }
        [MAtom::Sym(s), ..] if s == "symbol" => vec![MAtom::Sym(String::new())],
        [MAtom::Sym(s), rest @ ..] if s == "set" => {
            st.path = set_path(rest)?;
            return Ok(Vec::new());
        }
        [MAtom::Sym(s), rest @ ..] if s == "format" => {
            let t = match rest.first() {
                None => String::new(),
                Some(MAtom::F(_)) | Some(MAtom::Bang) => {
                    return Err(Diag::from(
                        "a `format` message with a float argument (vanilla Pd posts \"bad arguments for message \
                         'format' to object 'oscformat'\") is not modelled",
                    )
                    .code(Code::BadArgument))
                }
                Some(a) if hash_atom(a).is_some() => {
                    return Err("a hashed symbol (hvcc's `symbol` cell) is not modelled".into())
                }
                Some(a) => sym_of(a).unwrap_or_default().to_string(),
            };
            return Ok(match format_post(&t) {
                Some(post) => vec![OscOut::Post(post)],
                None => {
                    st.format = t;
                    Vec::new()
                }
            });
        }
        [a, ..] if hash_atom(a).is_none() => {
            let sel = sym_of(a).unwrap_or_default();
            return Ok(vec![OscOut::Post(super::super::prims::pd_nomethod_words(
                "oscformat",
                sel,
            ))]);
        }
        _ => return Err("a hashed selector is not modelled".into()),
    };
    Ok(vec![match oscformat_list(st, &atoms)? {
        Ok(bytes) => OscOut::Send(0, bytes),
        Err(post) => OscOut::Post(post),
    }])
}

/// A float as the C `int` `(int)f` makes of it. `Err`, the refusal, for one outside `int` (no defined value).
fn c_int(f: f32) -> Result<i32, Diag> {
    let t = f.trunc();
    if !(-2147483648.0..2147483648.0).contains(&t) {
        return Err(diag!(
            "the float {} where vanilla Pd converts to a C `int` (no defined value outside it) is not modelled",
            f
        ));
    }
    Ok(t as i32)
}

/// `WRITEINT`: the four bytes of `i`, high first, each a float.
fn write_int(out: &mut Vec<MAtom>, i: u32) {
    for sh in [24, 16, 8, 0] {
        out.push(MAtom::F(((i >> sh) & 0xff) as f32));
    }
}

/// `putstring`: the bytes of `s`, its 0 and zeros to a multiple of 4 atoms.
fn put_string(out: &mut Vec<MAtom>, s: &[u8]) {
    out.extend(s.iter().map(|&b| MAtom::F(b as f32)));
    out.push(MAtom::F(0.0));
    while out.len() & 3 != 0 {
        out.push(MAtom::F(0.0));
    }
}

/// A list atom's name when it is a symbol (`A_SYMBOL`).
fn atom_sym(a: &MAtom) -> Result<Option<&str>, Diag> {
    match a {
        MAtom::F(_) => Ok(None),
        MAtom::Bang => Err("a bang atom inside a message is not modelled".into()),
        a if hash_atom(a).is_some() => {
            Err("a hashed symbol (hvcc's `symbol` cell) is not modelled".into())
        }
        a => Ok(Some(sym_of(a).unwrap_or_default())),
    }
}

/// `atom_getfloat`: a float's value, 0 for a symbol.
fn atom_float(a: &MAtom) -> f32 {
    match a {
        MAtom::F(v) => *v,
        _ => 0.0,
    }
}

/// A blob's size (`oscformat_list`): the size field's `(int)` when it is a float and not negative, else all the
/// atoms after it; never more than the `rest` atoms after it.
fn blob_size(a: &MAtom, rest: usize) -> Result<usize, Diag> {
    let mut size = usize::MAX;
    if let MAtom::F(v) = a {
        let i = c_int(*v)?;
        if i >= 0 {
            size = i as usize;
        }
    }
    Ok(size.min(rest))
}

/// `oscformat_list` of `atoms`: `Ok(Ok(bytes))` the packet sent, `Ok(Err(post))` Pd's post for a float where the
/// type string asks for a symbol (nothing sent). Each atom takes the next type letter, or with none left `s` for a
/// symbol and `f` otherwise; `b` takes a size (when a float not below 0) and that many atoms after it, the size
/// cut to what is left. `Err`, the refusal.
fn oscformat_list(
    st: &OscFormat,
    atoms: &[MAtom],
) -> Result<Result<Vec<MAtom>, Vec<String>>, Diag> {
    let mut types: Vec<u8> = Vec::new();
    let mut data: Vec<MAtom> = Vec::new();
    let mut fmt = st.format.bytes();
    let mut j = 0;
    while j < atoms.len() {
        let a = &atoms[j];
        let sym = atom_sym(a)?;
        let tc = fmt
            .next()
            .unwrap_or(if sym.is_some() { b's' } else { b'f' });
        types.push(tc);
        match tc {
            b's' => match sym {
                Some(name) => put_string(&mut data, name.as_bytes()),
                None => {
                    return Ok(Err(words(&format!(
                        "oscformat: expected symbol for argument {}",
                        j + 1
                    ))))
                }
            },
            b'b' => {
                let size = blob_size(a, atoms.len() - j - 1)?;
                write_int(&mut data, size as u32);
                for b in &atoms[j + 1..j + 1 + size] {
                    data.push(MAtom::F(match atom_sym(b)? {
                        Some(name) => name.bytes().next().unwrap_or(0) as f32,
                        None => atom_float(b),
                    }));
                }
                while data.len() & 3 != 0 {
                    data.push(MAtom::F(0.0));
                }
                j += size;
            }
            b'i' => write_int(&mut data, c_int(atom_float(a))? as u32),
            _ => write_int(&mut data, atom_float(a).to_bits()),
        }
        j += 1;
    }
    let mut out = Vec::new();
    put_string(&mut out, st.path.as_bytes());
    out.push(MAtom::F(b',' as f32));
    out.extend(types.iter().map(|&t| MAtom::F(t as f32)));
    put_string(&mut out, &[]);
    out.extend(data);
    Ok(Ok(out))
}

/// `ROUNDUPTO4`.
fn up4(x: usize) -> usize {
    (x + 3) & !3
}

/// The byte `(char)f` makes of a float. A C conversion of a float outside `char` has no defined value: modelled
/// are -128 to 255 (truncated), the byte of their low eight bits, as the x86-64 build converts them.
fn c_char(f: f32) -> Result<u8, Diag> {
    let c = f.trunc();
    if !(-128.0..=255.0).contains(&c) {
        return Err(diag!(
            "a byte of {} (only -128 to 255 have a defined C `char` conversion) is not modelled",
            f
        ));
    }
    Ok(c as i32 as u8)
}

/// `READINT` of the four floats at `at`.
fn read_int(v: &[f32], at: usize) -> Result<u32, Diag> {
    let mut i: u32 = 0;
    for k in 0..4 {
        i = (i << 8) | (c_int(v[at + k])? as u32 & 0xff);
    }
    Ok(i)
}

/// A string read from the packet as the simulation's atom. `Err`, the refusal: bytes that are not UTF-8 or that
/// spell the simulation's own hash tag.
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

/// `grabstring` from `*ip`: with `slash`, the `/`s there skipped and the bytes up to the next `/` or 0; without,
/// the bytes up to a 0, `*ip` then past it at the next multiple of 4. At most `MAXPDSTRING - 1` bytes, never past
/// `v`'s end.
fn grab_string(v: &[f32], ip: &mut usize, slash: bool) -> Result<Vec<u8>, Diag> {
    let argc = v.len();
    if slash {
        while *ip < argc && v[*ip] == b'/' as f32 {
            *ip += 1;
        }
    }
    let mut buf = Vec::new();
    while buf.len() < MAXPDSTRING - 1 && *ip < argc {
        let c = c_char(v[*ip])?;
        if c == 0 || (slash && c == b'/') {
            break;
        }
        buf.push(c);
        *ip += 1;
    }
    if !slash {
        *ip = up4(*ip + 1);
    }
    *ip = (*ip).min(argc);
    Ok(buf)
}

/// `strtod` (glibc, the C locale) of an address part for `oscparse -n`: `Some` the float it reads from the
/// part's start (a partial parse included), `None` when it reads nothing. `Err`, the refusal: a hexadecimal,
/// infinite or not-a-number spelling, and a value past a float's range.
fn strtod(s: &[u8]) -> Result<Option<f32>, Diag> {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let start = i;
    if i < s.len() && matches!(s[i], b'+' | b'-') {
        i += 1;
    }
    let lower: Vec<u8> = s[i..].iter().take(3).map(u8::to_ascii_lowercase).collect();
    if lower.starts_with(b"0x") || lower == b"inf" || lower == b"nan" {
        return Err(
            "an `oscparse -n` address part that `strtod` reads as hexadecimal, infinite or not a number is not \
             modelled"
                .into(),
        );
    }
    let digits = |i: &mut usize| {
        let a = *i;
        while *i < s.len() && s[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - a
    };
    let mut nd = digits(&mut i);
    if i < s.len() && s[i] == b'.' {
        let mut k = i + 1;
        let frac = digits(&mut k);
        if nd > 0 || frac > 0 {
            i = k;
            nd += frac;
        }
    }
    if nd == 0 {
        return Ok(None);
    }
    if i < s.len() && matches!(s[i], b'e' | b'E') {
        let mut k = i + 1;
        if k < s.len() && matches!(s[k], b'+' | b'-') {
            k += 1;
        }
        if digits(&mut k) > 0 {
            i = k;
        }
    }
    let text = std::str::from_utf8(&s[start..i]).unwrap_or("0");
    let v = text.parse::<f64>().unwrap_or(0.0) as f32;
    if !v.is_finite() {
        return Err(diag!(
            "an `oscparse -n` address part `{}` past a float's range is not modelled",
            text
        ));
    }
    Ok(Some(v))
}

/// Pd's `PD_BADFLOAT` (src/m_pd.h): a float other than 0 or -0 whose exponent bits are all 0 or all 1 (a denormal,
/// an infinity), which `oscparse` sends as 0.
fn bad_float(f: f32) -> bool {
    let e = f.to_bits() & 0x7f80_0000;
    f != 0.0 && (e == 0 || e == 0x7f80_0000)
}

/// `outlet_list` of `atoms` as the simulation carries it: the empty list a bang, a one-atom list and one led by a
/// symbol under the `list` selector, a longer one led by a float its atoms alone.
fn list_out(atoms: Vec<MAtom>) -> Vec<MAtom> {
    match atoms.as_slice() {
        [] => vec![MAtom::Bang],
        [MAtom::F(_), _, ..] => atoms,
        _ => {
            let mut m = vec![MAtom::Sym("list".to_string())];
            m.extend(atoms);
            m
        }
    }
}

/// `oscparse_list` of the floats `v` (`flag`: created `-n`), its sends and posts appended to `out` in order.
fn parse_packet(v: &[f32], flag: bool, out: &mut Vec<OscOut>) -> Result<(), Diag> {
    let argc = v.len();
    let post = |out: &mut Vec<OscOut>, t: &str| out.push(OscOut::Post(words(t)));
    if argc == 0 {
        return Ok(());
    }
    if v[0] == b'#' as f32 {
        if argc < 16 || v[1] != b'b' as f32 {
            post(out, "oscparse: malformed bundle");
            return Ok(());
        }
        let mut i = 16;
        while i + 4 < argc {
            let msize = read_int(v, i)? as i32;
            if msize <= 0 || msize & 3 != 0 {
                post(out, "oscparse: bad bundle element size");
                return Ok(());
            }
            let msize = msize as usize;
            if i + 4 + msize > argc {
                return Err(
                    "a bundle element that runs past the bundle's end (vanilla Pd reads past its list) is not \
                     modelled"
                        .into(),
                );
            }
            parse_packet(&v[i + 4..i + 4 + msize], flag, out)?;
            i += msize + 4;
        }
        return Ok(());
    }
    if v[0] != b'/' as f32 {
        post(out, "oscparse: not an OSC message (no leading slash)");
        return Ok(());
    }
    let past_end = || {
        Diag::from("a message whose type string lies past its end (vanilla Pd reads past its list) is not modelled")
    };
    let mut outc = 1;
    let mut i = 1;
    while i < argc && v[i] != 0.0 {
        if v[i] == b'/' as f32 {
            outc += 1;
        }
        i += 1;
    }
    i = up4(i + 1);
    if i >= argc {
        return Err(past_end());
    }
    if v[i] != b',' as f32 || i + 1 >= argc {
        let t = format!(
            "oscparse: malformed type string (char {}, index {})",
            c_int(v[i])?,
            i
        );
        post(out, &t);
        return Ok(());
    }
    i += 1;
    let typeonset = i;
    let mut blob = false;
    while i < argc && v[i] != 0.0 {
        if v[i] == b'b' as f32 {
            blob = true;
        }
        i += 1;
    }
    let nfield = i - typeonset;
    outc += if blob { argc - typeonset } else { nfield };
    let dataonset = up4(i + 1);
    let mut outv: Vec<MAtom> = Vec::new();
    let mut address_n: i32 = -1;
    let mut i = 0;
    while i < typeonset - 1 && v[i] != 0.0 && outv.len() < outc {
        let name = grab_string(v, &mut i, true)?;
        let num = if flag { strtod(&name)? } else { None };
        outv.push(match num {
            Some(f) => MAtom::F(f),
            None => sym_name(&name)?,
        });
        address_n = outv.len() as i32;
    }
    let bug = || Diag::from("a packet that makes vanilla Pd post a `bug:` line is not modelled");
    let mut k = dataonset;
    for t in typeonset..typeonset + nfield {
        let tag = c_int(v[t])?;
        let short = |k: usize| argc < 4 || k > argc - 4;
        match tag {
            0x66 | 0x69 => {
                if short(k) {
                    post(out, "oscparse: OSC message ended prematurely");
                    return Ok(());
                }
                if outv.len() >= outc {
                    return Err(bug());
                }
                let bits = read_int(v, k)?;
                let f = if tag == 0x69 {
                    bits as i32 as f32
                } else {
                    let f = f32::from_bits(bits);
                    if f.is_nan() {
                        return Err(
                            "an `f` value whose bits are a NaN (vanilla Pd's `-ffast-math` build leaves its \
                             compare undefined) is not modelled"
                                .into(),
                        );
                    }
                    if bad_float(f) {
                        0.0
                    } else {
                        f
                    }
                };
                outv.push(MAtom::F(f));
                k += 4;
            }
            0x73 => {
                if outv.len() >= outc {
                    return Err(bug());
                }
                let name = grab_string(v, &mut k, false)?;
                outv.push(sym_name(&name)?);
            }
            0x62 => {
                if short(k) {
                    post(out, "oscparse: OSC message ended prematurely");
                    return Ok(());
                }
                let size = read_int(v, k)? as i32;
                k += 4;
                if size < 0 || size as usize > argc - k {
                    post(out, "oscparse: OSC message ended prematurely");
                    return Ok(());
                }
                let size = size as usize;
                if outv.len() + size + 1 > outc {
                    return Err(bug());
                }
                outv.push(MAtom::F(size as f32));
                outv.extend(v[k..k + size].iter().map(|&b| MAtom::F(b)));
                k = up4(k + size);
            }
            _ => {
                if !(33..=126).contains(&tag) {
                    return Err(diag!(
                        "an unknown type tag {} that vanilla Pd posts as an unprintable `%c` is not modelled",
                        tag
                    ));
                }
                let t = format!("oscparse: unknown tag '{}' ({})", tag as u8 as char, tag);
                post(out, &t);
            }
        }
    }
    out.push(OscOut::Send(1, vec![MAtom::F(address_n as f32)]));
    out.push(OscOut::Send(0, list_out(outv)));
    Ok(())
}

/// Is `n` an `oscparse` created `-n` (`oscparse_new`: its first argument the symbol `-n`)?
fn oscparse_flag(n: &Node) -> bool {
    matches!(n.args.first(), Some(Arg::Sym(s)) if s == "-n")
}

/// Pd's `oscparse` box `n` on message `msg` into its inlet (`oscparse_list`; the class has only a list method,
/// which a bang, a float and a symbol reach too): for each message of the packet (each of a bundle's, in order)
/// the address part count on outlet 1, then the list of the address parts and the values on outlet 0; a malformed
/// packet, or a symbol in the list, Pd's post; any other selector Pd's "no method" post. `Err`, the refusal.
pub(crate) fn pd_oscparse(n: &Node, msg: &[MAtom]) -> Result<Vec<OscOut>, Diag> {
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
                 object 'oscparse'\") is not modelled",
            )
            .code(Code::BadArgument))
        }
        [MAtom::Sym(s), ..] if s == "symbol" => vec![MAtom::Sym(String::new())],
        [a, ..] if hash_atom(a).is_none() => {
            let sel = sym_of(a).unwrap_or_default();
            return Ok(vec![OscOut::Post(super::super::prims::pd_nomethod_words(
                "oscparse", sel,
            ))]);
        }
        _ => return Err("a hashed selector is not modelled".into()),
    };
    let mut v = Vec::with_capacity(atoms.len());
    for a in &atoms {
        match a {
            MAtom::F(f) => v.push(*f),
            MAtom::Bang => return Err("a bang atom inside a message is not modelled".into()),
            _ => return Ok(vec![OscOut::Post(words("oscparse: takes numbers only"))]),
        }
    }
    let mut out = Vec::new();
    parse_packet(&v, oscparse_flag(n), &mut out)?;
    Ok(out)
}

#[cfg(test)]
#[path = "oscpkt_tests.rs"]
mod oscpkt_tests;
