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
//! whose messages re-bind, clear, send or learn its names: a box wired into it is refused
//! ([`super::Expander`]'s `else_names`), but for one constant `symbol` once at load, which binds that name then
//! ([`load_symbol_into`]). The loader replaces it with a `[pd receiver]` sub-patch at the box's
//! index: an `[r <name>]` per name (so each binds where the receiver bound it, in the same order), into a `[route
//! bang float symbol]` whose every outlet goes to the left `[outlet]` (Pd's `route_list` sends a list of no atoms as a
//! bang and one of one atom as a float or a symbol, and passes every other message on unchanged), and a right
//! `[outlet]` that never fires.
//!
//! A `sender` sends every message into its left inlet to its first name, then to its second, each when something
//! binds it, as `[s]` does; its inlets 1 and 2 are symbol inlets setting the names, so a box wired into them is
//! refused. The loader replaces it with an `[s <name>]` for one name, a `[pd sender]` sub-patch of `[inlet] -> [t a
//! a]` into an `[s]` per name for two (the trigger's right outlet, which fires first, into the first name), and a
//! sub-patch of a lone `[inlet]` for none. Before each message a sender pings its root's link name (`sender_ping`),
//! which only a `receiver` in learn mode binds; such a receiver is one fed `learn`, refused above, so no box can take
//! the ping and the replacement drops it.
//!
//! The `-local` prefix is `.x<z>.<c>-`, `z` the `$0` of the file instance holding the box and `c` its canvas's index
//! in that file: unique per canvas as Pd's address is, but stable from run to run.
//!
//! Which spellings are the classes: `else/receiver` and `else/sender` always, the bare names only when the compile's
//! `--ext-path` holds a descriptor of the library `else` (the rule of ELSE's `args`,
//! [`super::elseargs::is_args_class`]).

use super::elseargs::Frame;
use super::{Canvas, Item, ItemKind};
use crate::pdlex::{restore_raw, Kind, Restored};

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

/// The record(s) that replace a `sender` box at (`x`, `y`) sending to `names`: `[s <name>]` for one name; for two a
/// `[pd sender]` sub-patch of `[inlet] -> [t a a]`, the right outlet into `[s <first>]`, the left into `[s
/// <second>]`; for none a sub-patch of a lone `[inlet]`. Each record of a sub-patch is ended by `;\n` but the last.
pub fn sender_replacement(x: &str, y: &str, names: &[String]) -> String {
    match names {
        [n] => format!("#X obj {} {} s {}", x, y, n),
        [a, b] => format!(
            "#N canvas 0 0 450 300 sender 0;\n#X obj 10 10 inlet;\n#X obj 10 40 t a a;\n#X obj 100 70 s {};\n\
             #X obj 10 70 s {};\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
             #X restore {} {} pd sender",
            a, b, x, y
        ),
        _ => format!(
            "#N canvas 0 0 450 300 sender 0;\n#X obj 10 10 inlet;\n#X restore {} {} pd sender",
            x, y
        ),
    }
}

/// The symbol of a `[symbol <s>(` message box `it`: one constant symbol, no dollar, not empty.
pub fn symbol_msg(it: &Item) -> Option<String> {
    match &it.kind {
        ItemKind::Msg { atoms }
            if atoms.len() == 2
                && atoms[0].kind == Kind::Symbol
                && atoms[0].text == "symbol"
                && atoms[1].kind == Kind::Symbol
                && !atoms[1].text.is_empty()
                && !atoms[1].text.contains('$') =>
        {
            Some(atoms[1].text.clone())
        }
        _ => None,
    }
}

/// Does box `ordinal` of canvas `c` get exactly one message, once, at load: its one connection (into inlet 0) comes
/// from a `loadbang` nothing feeds, directly or through `trigger`s each fed by one connection that fires once?
pub fn fires_once_at_load(c: &Canvas, ordinal: usize) -> bool {
    let mut at = ordinal;
    for _ in 0..64 {
        let mut ins = c.connects.iter().filter(|k| k.dst == at);
        let (Some(k), None) = (ins.next(), ins.next()) else {
            return false;
        };
        let class = match c.items.get(k.src).map(|s| &s.kind) {
            Some(ItemKind::Obj { class: Some(t), .. }) if k.inlet == 0 => t.text.as_str(),
            _ => return false,
        };
        match class {
            "loadbang" => return !c.connects.iter().any(|j| j.dst == k.src),
            "t" | "trigger" => at = k.src,
            _ => return false,
        }
    }
    false
}

/// The symbol a `receiver` (box `ordinal` of canvas `c`) gets once at load from its one input: a `[symbol <s>(`
/// ([`symbol_msg`]) that [`fires_once_at_load`]. Such a receiver binds the name at load, once
/// (`receiver_proxy_symbol`: its creation names unbound, the symbol realised and, with `-local`, prefixed as a
/// creation name is), and keeps it: the loader replaces it with [`receiver_fold_replacement`] and a receive of the
/// name after every box ([`load_bind_records`]), the newest binding of the name as Pd's load-time `pd_bind` makes
/// it. The creation names are bound only until then and the new name only from then: a message sent to either
/// during the load before the bind is delivered as if the bind came first.
pub fn load_symbol_into(c: &Canvas, ordinal: usize) -> Option<String> {
    let mut ins = c.connects.iter().filter(|k| k.dst == ordinal);
    let (Some(k), None) = (ins.next(), ins.next()) else {
        return None;
    };
    let s = c.items.get(k.src)?;
    if k.inlet != 0 || k.outlet != 0 {
        return None;
    }
    let sym = symbol_msg(s)?;
    fires_once_at_load(c, k.src).then_some(sym)
}

/// The private name joining the `k`-th load-time receive ([`load_bind_records`]) to its receiver's sub-patch
/// ([`receiver_fold_replacement`]).
pub fn load_bind_hop(k: usize) -> String {
    format!("pdlang.receiver.{}", k)
}

/// The records a root canvas ends with for the `k`-th name a `receiver` binds at load: `[r <name>]` into `[s
/// <hop>]` ([`load_bind_hop`]), box `first` and `first + 1` of the canvas, each record ended by `;\n`.
pub fn load_bind_records(first: usize, name: &str, k: usize) -> String {
    format!(
        "#X obj 0 0 r {};\n#X obj 0 0 s {};\n#X connect {} 0 {} 0;\n",
        name,
        load_bind_hop(k),
        first,
        first + 1
    )
}

/// The records that replace a `receiver` box at (`x`, `y`) that binds the `k`-th load-time name: a `[pd receiver]`
/// sub-patch of `[r <hop>]` ([`load_bind_hop`]) into a `[route bang float symbol]` into its left outlet, a right
/// outlet that never fires, and an inlet taking the load-time `symbol` (its bind is the receive
/// [`load_bind_records`] adds), each record ended by `;\n` but the last.
pub fn receiver_fold_replacement(x: &str, y: &str, k: usize) -> String {
    format!(
        "#N canvas 0 0 450 300 receiver 0;\n#X obj 10 10 r {};\n#X obj 10 40 route bang float symbol;\n\
         #X obj 10 70 outlet;\n#X obj 200 70 outlet;\n#X obj 300 10 inlet;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 1 2 0;\n#X connect 1 2 2 0;\n#X connect 1 3 2 0;\n\
         #X restore {} {} pd receiver",
        load_bind_hop(k),
        x,
        y
    )
}
