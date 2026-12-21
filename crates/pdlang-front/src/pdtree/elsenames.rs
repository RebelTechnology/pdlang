//! ELSE's `receiver` and `sender` whose names are creation arguments, lowered by the loader itself in the pd modes.
//!
//! What the classes do (ELSE `Source/Control/receiver.c`, `sender.c`, pd-else ea4610c): `[receiver [-local] [depth]
//! [name1] [name2]]` and `[sender ...]` take `-local` only as the first atom, then a float depth (truncated, negative
//! 0), then up to two symbol names. The names are realised at creation by `canvas_realizedollar` against the canvas
//! the depth walks to: the root of the box's own canvas (`canvas_getrootfor`: the abstraction instance or top-level
//! patch holding it, through any sub-patch), then `depth` roots up while an owner exists, so `$0` is that root's
//! number and `$k` its k-th creation argument (src/g_canvas.c `canvas_realizedollar`, src/m_binbuf.c
//! `binbuf_realizedollsym` at f009fd8d: an argument past the root's keeps its `$k`). A box spells such a name with
//! an escaped dollar, which Pd's load keeps as a plain `$`; a dollar Pd's load expands is the box's own root's before
//! the class sees it. With `-local` each name is prefixed `.x<address of the box's own canvas>-`: a receiver
//! prefixes before it realises, a sender after (`get_send_name`), the same name for the same arguments, so only a
//! sender and receivers of one canvas (a sub-patch is a canvas of its own, and so is each instance of an
//! abstraction) meet on it.
//!
//! A `receiver` binds its names at creation (`pd_bind`, first name first) and passes on every message sent to them
//! out of its left outlet, but a list of one atom, which comes out as a float or a symbol (`receiver_list`), and a
//! list of none, which comes out as a bang; its right outlet fires only in learn mode. Its one inlet is a proxy
//! whose messages re-bind, clear, send or learn its names. The loader replaces a receiver with nothing wired into
//! it with a `[pd receiver]` sub-patch at the box's index: an `[r <name>]` per name (so each binds where the
//! receiver bound it, in the same order), into a `[route bang float symbol]` whose every outlet goes to the left
//! `[outlet]` (Pd's `route_list` sends a list of no atoms as a bang and one of one atom as a float or a symbol, and
//! passes every other message on unchanged), and a right `[outlet]` that never fires. A receiver with a box wired
//! into it becomes a box of the class [`RECEIVER_CLASS`] ([`receiver_box`]) holding its realised names and what a
//! symbol into it is realised and prefixed with, which the control layer lowers: only it knows what reaches the
//! inlet (`control/elsereceiver.rs`).
//!
//! A `sender` sends every message into its left inlet to its first name, then to its second, each when something
//! binds it, as `[s]` does; its inlets 1 and 2 are symbol inlets setting the names, so a box wired into them is
//! refused. The loader replaces it with an `[s <name>]` for one name, a `[pd sender]` sub-patch of `[inlet] -> [t a
//! a]` into an `[s]` per name for two (the trigger's right outlet, which fires first, into the first name), and a
//! sub-patch of a lone `[inlet]` for none. Before each message a sender pings its root's link name (`sender_ping`):
//! it sends a message of the link name's selector and one symbol, its first name realised but not `-local`-prefixed
//! (the empty symbol when it has none), to whatever binds the link name, which only a `receiver` in learn mode does;
//! a sender whose first name is `empty` never pings. The replacement sends the ping first, from the trigger's
//! rightmost outlet, as a `[symbol <first name>(` into an `[s <LINK_NAME>]` ([`LINK_NAME`], the one link name of the
//! compiled patch, as ELSE's is the topmost root's): the control layer's learner takes it there
//! (`control/elsereceiver.rs`), and with none, nothing receives it.
//!
//! The `-local` prefix is `.x<z>.<c>-`, `z` the `$0` of the file instance holding the box and `c` its canvas's index
//! in that file: unique per canvas as Pd's address is, but stable from run to run.
//!
//! Which spellings are the classes: `else/receiver` and `else/sender` always, the bare names only when the compile's
//! `--ext-path` holds a descriptor of the library `else` (the rule of ELSE's `args`,
//! [`super::elseargs::is_args_class`]).

use super::elseargs::Frame;
use super::Canvas;
use crate::pdlex::{restore_raw, Restored};
use crate::pdtree::InletIdx;

/// Is the box class `class` ELSE's `receiver` in a pd mode: `else/receiver`, or `receiver` when the compile loads a
/// descriptor of the library `else`.
pub fn is_receiver_class(class: &str) -> bool {
    class == "else/receiver" || (class == "receiver" && super::elseargs::else_loaded())
}

/// Is the box class `class` ELSE's `sender` in a pd mode: `else/sender`, or `sender` when the compile loads a
/// descriptor of the library `else`.
pub fn is_sender_class(class: &str) -> bool {
    class == "else/sender" || (class == "sender" && super::elseargs::else_loaded())
}

/// One creation argument as the class gets it once Pd has loaded the box.
#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    Float(f64),
    Symbol(String),
}

/// The creation argument written `raw` in the file, `resolved` its text once the loader expanded its dollars (when
/// it holds one), as the class gets it: a token with no dollar Pd's load expands is read from `raw` (a `\\\$0-x` is
/// the symbol `$0-x`, which the class realises), one with such dollars from `resolved`. `None` for a separator, a
/// dollar the load left, or a token holding both kinds of dollar.
pub fn atom(raw: &str, resolved: Option<&str>) -> Option<Atom> {
    let plain = |r: Restored| match r {
        Restored::Float(v) => Some(Atom::Float(v)),
        Restored::Symbol(s) => Some(Atom::Symbol(s)),
        _ => None,
    };
    match restore_raw(raw)? {
        Restored::Dollar(_) | Restored::DollSym(_) if !raw.contains("\\\\\\$") => {
            plain(restore_raw(resolved?)?)
        }
        r => plain(r),
    }
}

/// What a box's creation arguments set: the `-local` flag, the depth and the names as written (at most two, none
/// empty), in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Creation {
    pub local: bool,
    pub depth: usize,
    pub names: Vec<String>,
}

/// The [`Creation`] of the arguments `atoms` (`receiver_new` / `sender_new`): `-local` only as the first atom, then
/// a float depth, then a symbol name, then another; an atom out of that order ends the names.
pub fn creation(atoms: &[Atom]) -> Creation {
    let mut c = Creation::default();
    let mut rest = atoms;
    if let Some(Atom::Symbol(s)) = rest.first() {
        if s == "-local" {
            c.local = true;
            rest = &rest[1..];
        }
    }
    if let Some(Atom::Float(v)) = rest.first() {
        // `atom_getint`: truncated toward zero; a negative depth is 0
        c.depth = if v.is_nan() || *v < 1.0 {
            0
        } else {
            v.min(i32::MAX as f64) as usize
        };
        rest = &rest[1..];
    }
    for _ in 0..2 {
        let Some(Atom::Symbol(s)) = rest.first() else {
            break;
        };
        if !s.is_empty() {
            c.names.push(s.clone());
        }
        rest = &rest[1..];
    }
    c
}

/// The frame a box walks to: `depth` roots up from the last of `frames` (the root patch's first, the file holding the
/// box last), stopping at the root patch.
pub fn walked(frames: &[Frame], depth: usize) -> Option<&Frame> {
    let last = frames.len().checked_sub(1)?;
    frames.get(last - depth.min(last))
}

/// The text Pd's `atom_string` gives the creation argument `a` (as the loader holds it) in a realised name: a float
/// as C's `%g` of the `t_float`, a symbol itself.
fn arg_text(a: &str) -> String {
    match crate::pdlex::pd_float_text(a) {
        Some(v) => crate::expr::pdfold::fmt_g(v as f32),
        None => a.to_string(),
    }
}

/// C's `strtol(s, &end, 10)` cast to `int`: the value and the bytes it read (0 when no digits follow the optional
/// leading white space and sign).
fn strtol_int(s: &str) -> (i32, usize) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let neg = b.get(i) == Some(&b'-');
    if matches!(b.get(i), Some(b'-') | Some(b'+')) {
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return (0, 0);
    }
    let n: i128 = s[start..i]
        .parse::<i128>()
        .unwrap_or(i128::MAX)
        .min(i64::MAX as i128 + 1);
    let n = if neg { -n } else { n };
    (n.clamp(i64::MIN as i128, i64::MAX as i128) as i64 as i32, i)
}

/// `canvas_realizedollar` of the symbol `s` against the canvas environment `env` (`binbuf_realizedollsym` with
/// `tonew` set): each `$<number>` becomes `$0`'s number or that creation argument's text, an argument past the
/// environment's stays `$<number>`, and a `$` with no number stays.
pub fn realize(s: &str, env: &Frame) -> String {
    let Some(at) = s.find('$') else {
        return s.to_string();
    };
    let mut out = s[..at].to_string();
    let mut rest = &s[at + 1..];
    loop {
        let (argno, used) = strtol_int(rest);
        if used == 0 {
            out.push('$');
        } else if argno < 0 || argno as usize > env.args.len() {
            out.push_str(&format!("${}", argno));
        } else if argno == 0 {
            out.push_str(&arg_text(&env.zero.to_string()));
        } else {
            out.push_str(&arg_text(&env.args[argno as usize - 1]));
        }
        rest = &rest[used..];
        match rest.find('$') {
            Some(k) => {
                out.push_str(&rest[..k]);
                rest = &rest[k + 1..];
            }
            None => {
                out.push_str(rest);
                return out;
            }
        }
    }
}

/// The `-local` prefix of a box in canvas `canvas` of the file instance whose `$0` is `zero`.
pub fn local_prefix(zero: u32, canvas: usize) -> String {
    format!(".x{}.{}-", zero, canvas)
}

/// The names a box of creation `c` binds or sends to: each name realised against the frame its depth walks to in
/// `frames` (the file holding the box last), with `-local` prefixed by [`local_prefix`] of the last frame and
/// `canvas`. A receiver prefixes, then realises; a sender realises, then prefixes: the prefix holds no `$`, so both
/// give the same name.
pub fn bound_names(c: &Creation, frames: &[Frame], canvas: usize) -> Vec<String> {
    let (Some(own), Some(env)) = (frames.last(), walked(frames, c.depth)) else {
        return Vec::new();
    };
    c.names
        .iter()
        .map(|n| {
            let r = realize(n, env);
            if c.local {
                format!("{}{}", local_prefix(own.zero, canvas), r)
            } else {
                r
            }
        })
        .collect()
}

/// Can `name` be written as a vanilla `[r]` / `[s]` box's one symbol argument: a plain atom that Pd does not read
/// as a float.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c > b' ' && c < 0x7f && !matches!(c, b'\\' | b'$' | b';' | b','))
        && crate::pdlex::pd_float_text(name).is_none()
}

/// The records that replace a `receiver` box at (`x`, `y`) binding `names`: a `[pd receiver]` sub-patch of an `[r]`
/// per name into a `[route bang float symbol]` into its left outlet, and a right outlet that never fires, each record
/// ended by `;\n` but the last.
pub fn receiver_replacement(x: &str, y: &str, names: &[String]) -> String {
    let k = names.len();
    let mut s = String::from("#N canvas 0 0 450 300 receiver 0;\n");
    for (i, n) in names.iter().enumerate() {
        s.push_str(&format!("#X obj {} 10 r {};\n", 10 + 100 * i, n));
    }
    // box indices: 0.. the receives, then route (when there are names), the left outlet, the right outlet
    let route = k;
    let left = if k > 0 { k + 1 } else { 0 };
    if k > 0 {
        s.push_str("#X obj 10 40 route bang float symbol;\n");
    }
    s.push_str("#X obj 10 70 outlet;\n#X obj 200 70 outlet;\n");
    for i in 0..k {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", i, route));
    }
    if k > 0 {
        for o in 0..4 {
            s.push_str(&format!("#X connect {} {} {} 0;\n", route, o, left));
        }
    }
    s.push_str(&format!("#X restore {} {} pd receiver", x, y));
    s
}

/// The name every ELSE `sender` pings and every `receiver` in learn mode binds: ELSE's `.x<address of the topmost
/// root>-link` (`get_cname` at depth 100), one per compiled patch. No `-local` prefix (`.x<z>.<c>-`) makes it.
pub const LINK_NAME: &str = ".x-link";

/// The symbol a sender sending to `names` pings with (`sender_ping`'s `x_sym1`): its first name as realised, without
/// the `-local` prefix of the box's file instance (`$0` `zero`) when it has one, the empty symbol when it has no name;
/// `None` when that is `empty`, for which it does not ping.
pub fn ping_symbol(names: &[String], zero: u32) -> Option<String> {
    let Some(first) = names.first() else {
        return Some(String::new());
    };
    let own = format!(".x{}.", zero);
    let raw = first
        .strip_prefix(&own)
        .and_then(|r| {
            let d = r.bytes().take_while(u8::is_ascii_digit).count();
            (d > 0).then(|| &r[d..]).and_then(|r| r.strip_prefix('-'))
        })
        .unwrap_or(first);
    (raw != "empty").then(|| raw.to_string())
}

/// The record(s) that replace a `sender` box at (`x`, `y`) of the file instance being expanded sending to `names`
/// ([`sender_records`] with its [`ping_symbol`]).
pub fn sender_replacement(x: &str, y: &str, names: &[String]) -> String {
    let zero = super::elseargs::instance_frames()
        .last()
        .map_or(0, |f| f.zero);
    sender_records(x, y, names, ping_symbol(names, zero).as_deref())
}

/// The record(s) that replace a `sender` box at (`x`, `y`) sending to `names`, pinging with `ping`
/// ([`ping_symbol`]): a `[pd sender]` sub-patch of `[inlet] -> [t a.. b]` whose rightmost outlet, which fires first,
/// bangs a `[symbol <ping>(` into `[s <LINK_NAME>]` and whose other outlets, right to left, go into an `[s]` per name,
/// the first name first. With no ping, `[s <name>]` for one name, a sub-patch of `[inlet] -> [t a a]` into the two
/// `[s]` for two, and a sub-patch of a lone `[inlet]` for none. Each record of a sub-patch is ended by `;\n` but the
/// last.
pub fn sender_records(x: &str, y: &str, names: &[String], ping: Option<&str>) -> String {
    let head = "#N canvas 0 0 450 300 sender 0;\n#X obj 10 10 inlet;\n";
    let tail = format!("#X restore {} {} pd sender", x, y);
    match (names, ping) {
        ([n], None) => format!("#X obj {} {} s {}", x, y, n),
        ([a, b], None) => format!(
            "{}#X obj 10 40 t a a;\n#X obj 100 70 s {};\n#X obj 10 70 s {};\n#X connect 0 0 1 0;\n\
             #X connect 1 1 2 0;\n#X connect 1 0 3 0;\n{}",
            head, a, b, tail
        ),
        (_, None) => format!("{}{}", head, tail),
        (_, Some(p)) => {
            // box indices: 0 the inlet, 1 the trigger, 2 the ping's message, 3 its send, 4.. the names' sends
            let k = names.len();
            let mut s = format!("{}#X obj 10 40 t{} b;\n", head, " a".repeat(k));
            let msg = if p.is_empty() {
                "symbol".to_string()
            } else {
                format!("symbol {}", p)
            };
            s.push_str(&format!(
                "#X msg 200 70 {};\n#X obj 200 100 s {};\n",
                msg, LINK_NAME
            ));
            for (i, n) in names.iter().enumerate() {
                s.push_str(&format!("#X obj {} 70 s {};\n", 100 - 90 * i, n));
            }
            s.push_str(&format!(
                "#X connect 0 0 1 0;\n#X connect 1 {} 2 0;\n#X connect 2 0 3 0;\n",
                k
            ));
            for i in 0..k {
                s.push_str(&format!("#X connect 1 {} {} 0;\n", k - 1 - i, 4 + i));
            }
            s.push_str(&tail);
            s
        }
    }
}

/// The class of the box that replaces a `receiver` with a box wired into its inlet: what the control layer lowers
/// (`control/elsereceiver.rs`).
pub const RECEIVER_CLASS: &str = "else/receiver";

/// Is a box wired into inlet 0 of box `ordinal` of canvas `c` (a `receiver`'s one inlet, its proxy)?
pub fn fed(c: &Canvas, ordinal: usize) -> bool {
    c.connects
        .iter()
        .any(|k| k.dst == ordinal && k.inlet == InletIdx::new(0))
}

/// The record that replaces a fed `receiver` box at (`x`, `y`) binding `names` (realised, `-local`-prefixed) at
/// creation, a symbol into its inlet realised against `env` and, with `-local`, prefixed by `prefix`
/// ([`local_prefix`]): `else/receiver <k> <name 1> ... <name k> <$0> <n> <arg 1> ... <arg n> [<prefix>]`. Every
/// name and argument can be written as one atom and read back with the same text.
pub fn receiver_box(
    x: &str,
    y: &str,
    names: &[String],
    env: &Frame,
    prefix: Option<&str>,
) -> String {
    let mut s = format!("#X obj {} {} {} {}", x, y, RECEIVER_CLASS, names.len());
    for n in names {
        s.push(' ');
        s.push_str(n);
    }
    s.push_str(&format!(" {} {}", env.zero, env.args.len()));
    for a in &env.args {
        s.push(' ');
        s.push_str(a);
    }
    if let Some(p) = prefix {
        s.push(' ');
        s.push_str(p);
    }
    s
}
