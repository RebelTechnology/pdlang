//! Message boxes, labels, buses, remote sends, trigger casts and the static path's refusal reasons.

use super::{
    hash_atom, is_signal_obj, symhash_ok, Arg, BoxAtom, Edge, HashMap, HashSet, MAtom, Node,
    NodeKind, Patch, HVCC_REJECTS,
};
use crate::pdparse::CompatMode;
use pdlang_front::compat::{ClassModel, MessageRules, SignalInletRule};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::{atom_float, restore_arg, restore_raw, Restored};

/// Per synthetic node of the value-object expansion: the user's node (index, class).
pub(super) type SynOrigin = HashMap<usize, (usize, String)>;

/// The diagnostic a value-object primitive gives when reached from a scheduled dispatch an instant does not fold it at
/// (`Sim::folds_at`): every build in hvcc mode, and the pd modes' builds before the lifted one. The pd modes' lifted build
/// folds it at the dispatch. The text, kept verbatim, still says only the loadbang instant folds it: that is so where it
/// is raised.
pub(super) const VALUE_DEL_REFUSAL: &str =
    "a value / routing / conversion object (`f` `int` `change` \
     `moses` `sel` `route` `spigot` `swap` `pack` `unpack` `clip` `mtof` `ftom` `dbtopow` \
     `dbtorms` `powtodb` `rmstodb`, a fed `bng`) reached from a scheduled del bang is not \
     supported (only the loadbang instant folds it)";

/// The diagnostic a `list` object gives when reached from a scheduled dispatch an instant does not fold it at
/// (`Sim::folds_at`, as [`VALUE_DEL_REFUSAL`]: hvcc mode, and the pd modes' builds before the lifted one).
pub(super) const LIST_DEL_REFUSAL: &str =
    "a `list` object reached from a scheduled del bang is not \
     supported (only the loadbang instant folds hvcc's `__list`)";

/// hvcc mode: why a connected `symbolatom` is refused where its stored hash reaches more than a print (it is not host
/// input: hvcc wires no send / receive for one).
pub(crate) const SYMBOLATOM_REFUSAL: &str = "a `symbolatom` is libs/pd/symbolatom.pd = [symbol $1] with $1 = the \
     class name (hvcc wires no send / receive for it): a symbol-valued `__var` (it starts as hash(symbolatom)), \
     which pdlang does not lower";

/// The diagnostic prefix of every hvcc-mode `tabread~` / `tabread4~` refusal (the
/// control layer's, `plan.rs`, and lower's, `lower/eval/tabsig.rs` `hv_table`), and of lower's hvcc-mode `tabplay~`
/// refusals under hvcc's table rules (`pd_tabplay`). A table control `tabwrite` boxes alone write is no refused
/// writer when the run-time queue holds it in cells, which the readers then read; the text names that table too.
pub const HV_TABREAD_REFUSAL: &str =
    "pdlang lowers `tabread~` / `tabread4~` in hvcc mode only over a patch table \
     nothing writes or that control `tabwrite` boxes alone write, with no message into the reader";

/// The diagnostic prefix of every hvcc-mode `tabosc4~` refusal: the control layer's (`plan.rs`, a table a control
/// object writes, in a patch the run-time queue does not hold) and lower's (`lower/eval/tabsig.rs`
/// `HV_TABOSC_REFUSAL`, the same text, which a lower unit test checks against this one). As for `tabread~`, a table
/// control `tabwrite` boxes alone write is read from the queue's cells when the queue holds the patch; the text
/// names that table too.
pub(super) const HV_TABOSC_REFUSAL: &str =
    "pdlang lowers `tabosc4~` in hvcc mode only as libs/pd/tabosc4~.pd builds it, over a patch table of at least \
     2 points that nothing writes, that one top-level `tabwrite~` writes or that control `tabwrite` boxes alone \
     write, with no `set` into it";

/// The static schedule's reason for a placeholder box of `patch` that the mode words apart from [`refused_reason`]:
/// in libpd / pdlang mode a `listbox` left as a placeholder is one `desugar::lower_pd_list_atoms` does not take, so
/// its refusal is the class check's ([`super::host::PD_LISTBOX_REFUSAL`]); hvcc mode keeps [`refused_reason`]'s.
pub(super) fn pd_placeholder_reason(patch: &Patch, n: &Node) -> Option<&'static str> {
    (patch.compat.rules().class_model() == ClassModel::Pd
        && n.kind == NodeKind::Placeholder
        && n.name == "listbox")
        .then_some(super::host::PD_LISTBOX_REFUSAL)
}

/// [`refused_reason`]'s class-level texts: a box of a class the static schedule does not model. The pd modes'
/// queue fallback (`ControlPlan::build`) takes a refusal that is exactly one of these after its `control: `X` (node
/// N): ` prefix, and the driver's `static-schedule` error code names them (`driver/codes.rs`).
pub const STATIC_RUNTIME_INPUT: &str =
    "runtime / host input is outside the static loadbang schedule";
pub const STATIC_VALUE_COMPUTATION: &str =
    "value computation is not modelled by the static loadbang schedule";
pub const STATIC_TIMED_CLASS: &str =
    "a periodic / runtime-timed control object is outside the static loadbang schedule";
pub const STATIC_GUI_ATOM: &str = "a GUI atom is runtime / host input";
pub const STATIC_TABLES: &str = "tables are outside the static loadbang schedule";
pub const STATIC_SIGNAL_READ: &str =
    "control that reads a signal is outside the static loadbang schedule";
pub const STATIC_CONTROL_OUTPUT: &str = "control output is outside the static loadbang schedule";
pub const STATIC_NOT_PART: &str = "not part of the static loadbang schedule";

/// Every class-level text of [`refused_reason`].
pub const STATIC_CLASS_REFUSALS: &[&str] = &[
    STATIC_RUNTIME_INPUT,
    STATIC_VALUE_COMPUTATION,
    STATIC_TIMED_CLASS,
    STATIC_GUI_ATOM,
    STATIC_TABLES,
    STATIC_SIGNAL_READ,
    STATIC_CONTROL_OUTPUT,
    STATIC_NOT_PART,
];

/// The refusal of `n` for its class-level reason `why` (`timed::refused_reason_m`), with the code of a reason that
/// has one (the run-time queue's text in hvcc mode only, `timed::timed_queue_refusal`). A placeholder's reasons keep
/// no code. The reasons that say the box is outside the static loadbang schedule set `asks_queue`.
pub(super) fn class_reason_refusal(patch: &Patch, n: &Node, why: &str) -> Diag {
    if why == super::TIMED_QUEUE_REFUSAL {
        return super::timed::timed_queue_refusal(patch, n, why);
    }
    let e: Diag = cerr(n, why);
    match why {
        STATIC_SIGNAL_READ => e.code(Code::SignalIntoControl).asks_queue(),
        super::desugar::HDL_VDL_REFUSAL => e.code(Code::OldDial),
        STATIC_TIMED_CLASS => e
            .code(Code::StaticSchedule)
            .id("STATIC_TIMED_CLASS")
            .asks_queue(),
        STATIC_RUNTIME_INPUT | STATIC_TABLES | STATIC_CONTROL_OUTPUT => {
            e.code(Code::StaticSchedule).asks_queue()
        }
        STATIC_VALUE_COMPUTATION | STATIC_GUI_ATOM => e.code(Code::StaticSchedule),
        _ => e,
    }
}

/// A short reason for a control class outside the static schedule (section 5).
pub(super) fn refused_reason(n: &Node) -> Option<&'static str> {
    let nm = n.name.as_str();
    if n.kind == NodeKind::Placeholder {
        return match nm {
            "floatatom" => Some(STATIC_GUI_ATOM),
            // A `symbolatom` left as a placeholder is one the pd modes' lowering does not take
            // (`desugar::lower_pd_symbol_atoms`); hvcc mode rewrites every one (`desugar::symbolatom_hvcc`).
            "symbolatom" => Some(super::symvals::PD_SYMBOLATOM_REFUSAL),
            "msg" | "text" | "restore" => None,
            _ => Some(STATIC_NOT_PART),
        };
    }
    Some(match nm {
        // `adc~` is not in this list: it is a signal source (no control inlet or outlet in
        // hvcc), lowered by lower on the ctx ABI; the render ABI refuses it
        // there ("driven by `adc~`"), so a control patch containing one does not fail here.
        "r" | "receive" | "inlet" | "notein" | "ctlin" | "bendin" | "pgmin" | "touchin" | "key"
        | "keyup" | "hslider" | "vslider" | "hsl" | "vsl" | "nbx" | "tgl" | "toggle" | "hradio"
        | "vradio" | "knob" => STATIC_RUNTIME_INPUT,
        // Pd's old dial, with outputs of its own: never lowered in hvcc mode; in the pd modes `desugar::dial` lowers
        // it, so one left here is a shape that pass does not read.
        "hdl" | "vdl" => super::desugar::HDL_VDL_REFUSAL,
        "env~" | "snapshot~" | "threshold~" | "bang~" | "sig2float~" => STATIC_SIGNAL_READ,
        "outlet" | "noteout" | "ctlout" => STATIC_CONTROL_OUTPUT,
        // The signal-rate table objects (`tabread~` `tabread4~` `tabwrite~` `tabosc4~` `tabplay~` `tabreceive~`) are
        // not here: lower lowers them or refuses each with its cause (lower/eval/tabsig.rs).
        "table" | "tabread" | "tabwrite" | "array" => STATIC_TABLES,
        "metro" | "pipe" | "timer" | "realtime" | "cputime" => STATIC_TIMED_CLASS,
        // The control binops / unops (`max min mod pow == != > < >= <= && ||
        // abs sqrt exp log wrap` ...) are lowered (binop_of / unop_of) and left
        // this list; every remaining class keeps this exact text.
        "f" | "float" | "i" | "int" | "sel" | "select" | "route" | "spigot" | "pack" | "unpack"
        | "random" | "moses" | "change" | "swap" | "list" | "value" | "v" | "line" | "vline~"
        | "clip" | "mtof" | "ftom" | "dbtorms" | "rmstodb" | "samplerate~" | "until"
        | "makefilename" | "unpack~" => STATIC_VALUE_COMPUTATION,
        _ => return None,
    })
}

/// `{float(text)}f`: hvcc writes Python's `repr(float(text))` as a C float
/// literal; the C compiler rounds that DECIMAL once to binary32. `format!("{:?}",
/// f64)` is the shortest round-trip decimal (the same value as Python's repr),
/// and `str::parse::<f32>` rounds a decimal correctly (nearest-even) — no double
/// rounding through the f64.
pub fn c_float_literal(v: f64) -> f32 {
    let s = format!("{:?}", v);
    s.parse::<f32>().unwrap_or(v as f32)
}

/// hvcc mode's phase word for a float into a phasor's phase inlet (`sPhasor_onMessage` / `sPhasor_k_onMessage`
/// inlet 1, HvSignalPhasor.c): `while (p < 0.0f) p += 1.0f; while (p > 1.0f) p -= 1.0f;`, then
/// `(hv_uint32_t)(p * 4294967296.0)` with the product in double.
///
/// For |p| < 2^24 every step of the loops but the last is exact (the operand's ulp is at most 1 and the result is
/// smaller in magnitude), so they end at the single f32 rounding of the exact wrap: `p - floor(p)` for p < 0 (the
/// last step rounds `q + 1` with q in [-1, 0), the same real number), `(p - ceil(p)) + 1` (exact) for p > 1. This
/// closed form is what the run-time lowering computes (`QStmt::HvPhase`), with no loop.
///
/// Where hvcc's C is undefined the result is 0, the same point of the cycle as phase 1.0: a wrap that ends at
/// exactly 1.0 ((uint32)(2^32), 0 in x86-64 gcc's conversion), a NaN (0 there too), an infinity or a |p| >= 2^24
/// (hvcc's loops may never end there: a step can round back to p; every f32 of that size is an integer, so a loop
/// that does end stops at 1.0 or 0, both phase 0). docs/HVCC-SCOPE.md states this rule.
pub(crate) fn phasor_phase_bits(p: f32) -> u32 {
    if p.is_nan() || p.abs() >= 16_777_216.0 {
        return 0;
    }
    let u = phasor_wrap(p) as f64 * 4294967296.0;
    if u < 4294967296.0 {
        u as u32
    } else {
        0
    }
}

/// True where hvcc's phase conversion is defined C that ends: a finite phase whose wrap loops terminate below 1.0
/// (the pd modes' static schedule keeps its refusal of the other phases; hvcc mode lowers them as phase 0,
/// [`phasor_phase_bits`]). A |p| >= 2^24 counts as undefined unless it is negative (those loops that end reach 0).
pub(crate) fn phasor_phase_defined(p: f32) -> bool {
    if !p.is_finite() || p >= 16_777_216.0 {
        return false;
    }
    if p <= -16_777_216.0 {
        return true;
    }
    phasor_wrap(p) < 1.0
}

/// hvcc's wrap of a finite phase with |p| < 2^24 (see [`phasor_phase_bits`]).
fn phasor_wrap(p: f32) -> f32 {
    if p < 0.0 {
        p - p.floor()
    } else if p > 1.0 {
        (p - p.ceil()) + 1.0
    } else {
        p
    }
}

pub(super) fn cerr<T: From<Diag>>(n: &Node, what: &str) -> T {
    let name = if n.name.is_empty() {
        "(empty)"
    } else {
        &n.name
    };
    T::from(diag!("control: `{}` (node {}): {}", name, n.index, what).at_node(n.index, name))
}

/// A symbol token pdlang passes through verbatim: no backslash
/// escape, no `$`, no quote, and printable ASCII only — so hvcc's
/// `msg_setSymbol(m, i, "<token>")` C literal and pdlang's rodata string agree.
pub(super) fn plain_symbol(t: &str) -> bool {
    !t.is_empty()
        && t.bytes()
            .all(|b| (0x21..0x7f).contains(&b) && b != b'\\' && b != b'$' && b != b'"')
}

/// A symbol whose every `\$` is followed by a number and which is otherwise a [`plain_symbol`]: in the pd modes,
/// the load leaves a dollar past the canvas's arguments inside a longer atom as written (Pd's
/// `binbuf_expanddollsym`, so `[s \$1-\$2]` in an abstraction given one argument `a` is the name `a-$2`); hvcc mode
/// has replaced every such dollar by then. As a send / receive name its [`bus_key`] reads each `\$` as `$`.
pub(super) fn kept_dollar_symbol(t: &str) -> bool {
    let mut parts = t.split("\\$");
    let head = parts.next().unwrap_or_default();
    let mut any = false;
    let rest_ok = parts.all(|p| {
        any = true;
        let sign = usize::from(p.starts_with(['+', '-']));
        p[sign..].bytes().next().is_some_and(|b| b.is_ascii_digit()) && plain_symbol(p)
    });
    any && rest_ok && (head.is_empty() || plain_symbol(head))
}

/// A [`plain_symbol`] that may also hold a literal `$` (file text `\\\$0-rm-1`, which the load leaves as the plain
/// symbol `$0-rm-1`). hvcc mode's load never leaves one: it writes such a dollar as `\\<n>`, a backslash.
pub(super) fn literal_dollar_symbol(t: &str) -> bool {
    !t.is_empty()
        && t.bytes()
            .all(|b| (0x21..0x7f).contains(&b) && b != b'\\' && b != b'"')
}

/// The bus key of a send / receive name, or `None` for a name pdlang does not support. The key is Pd's symbol: a
/// [`plain_symbol`] or [`literal_dollar_symbol`] as written, a [`kept_dollar_symbol`] with each `\$` read as `$`
/// (Pd's one symbol `$1-stop` is both the root `[s \$1-stop]` and `[r \\\$1-stop]`), so the keys also equal the
/// raw text of a run-time symbol (`makefilename`'s `$0-rm-%d`) that names the bus.
pub(super) fn bus_key(t: &str) -> Option<String> {
    if literal_dollar_symbol(t) {
        Some(t.to_string())
    } else if kept_dollar_symbol(t) {
        Some(t.replace("\\$", "$"))
    } else {
        None
    }
}

/// hvcc's `print` label: the RAW first argument token
/// (`libs/pd/print.pd` `@hv_arg \$1 label string print false`; measured: `print 012`
/// -> `012`, `print 1.50` -> `1.50`, `print x y` -> `x`), default `print`.
pub(crate) fn print_label(n: &Node) -> Result<String, Diag> {
    match n.body.first() {
        None => Ok("print".to_string()),
        Some(t) if plain_symbol(t) => Ok(t.clone()),
        Some(t) if c_literal_label(t).is_some() => Ok(c_literal_label(t).expect("checked")),
        Some(t) => Err(cerr::<Diag>(
            n,
            &format!(
                "print label `{}` (a `$`, backslash or quote in the label) is not supported",
                t
            ),
        )
        .code(Code::BadArgument)),
    }
}

/// hvcc writes the label token into a C string literal
/// (`ControlPrint.get_C_onMessage`: `cPrint_onMessage(_c, m, "<label>")`) after its
/// `split_line` turned each `\ ` into a space, so what it PRINTS is the C reading of
/// the token. Measured:
/// `a\ b` -> `a b`, `a\ \ b` -> `a  b`, `\ ab` -> ` ab`, `a\\b` -> `a\b`; `a"b`, `a\,b`,
/// `a\;b` do not compile (hvcc's C build fails); `a\$1` -> `a0` and `a\$0` -> `a1001`
/// are hvcc's `$` resolution (front-end). Lowered here: printable ASCII and
/// spaces with every backslash part of a `\\` pair (printed as one `\`), not at the end
/// (a token ending in `\\` was split differently by hvcc's `(?<!\\) ` rule), no `$`,
/// no quote. Everything else keeps the refusal.
pub(super) fn c_literal_label(t: &str) -> Option<String> {
    if t.is_empty() || t.ends_with("\\\\") {
        return None;
    }
    let mut out = String::new();
    let mut it = t.bytes();
    while let Some(b) = it.next() {
        match b {
            b'\\' => match it.next() {
                Some(b'\\') => out.push('\\'),
                _ => return None,
            },
            b'$' | b'"' => return None,
            0x20..=0x7e => out.push(b as char),
            _ => return None,
        }
    }
    Some(out)
}

/// Parse a message-box body (the raw tokens after `#X msg x y`), with `allow_sym`
/// Accept any other plain symbol
/// token (`symbol`, `dog`) and a naked `$` as [`MAtom::Sym`] — for a message box
/// whose every path reaches a `print` (hvcc: `msg_setSymbol(m, i, "<token>")`).
/// Tokens with a backslash or an embedded `$` (other than `$N` / `\$N`) keep their
/// refusal, except, with `dollsym` (the pd modes' static schedule, where symbols are accepted), a dollar symbol, read
/// as [`BoxAtom::DollSym`] ([`parse_msg_tokens_pd`]).
pub(crate) fn parse_msg_body_pd(
    compat: CompatMode,
    n: &Node,
    allow_sym: bool,
    dollsym: bool,
) -> Result<Vec<BoxAtom>, Diag> {
    parse_msg_tokens_pd(compat, n, &n.body, allow_sym, dollsym)
}

/// In the pd modes, a message box whose every message is a one-float list (`list 0.5`, no `;` part) and whose every
/// target is a signal object: each target takes the list as that float (`sim::pd_list_float`), so its `list` word
/// is no symbol value there and the box parses with it on the schedules that take no symbols.
pub(super) fn pd_list_float_box(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    n: &Node,
) -> bool {
    if patch.compat.rules().message_rules() == MessageRules::Hvcc
        || n.kind != NodeKind::Placeholder
        || n.name != "msg"
    {
        return false;
    }
    let Ok(sp) = split_msg_in(patch.compat, n) else {
        return false;
    };
    let one_float = |m: &Vec<String>| matches!(m.as_slice(), [l, v] if l == "list" && atom_float(patch.compat, v).is_some());
    sp.remote.is_empty()
        && !sp.local.is_empty()
        && sp.local.iter().all(one_float)
        && out
            .get(&(n.index.untyped(), OutletIdx::new(0)))
            .is_some_and(|ds| {
                !ds.is_empty()
                    && ds.iter().all(|(d, _)| {
                        patch
                            .node(NodeId::from_untyped(*d))
                            .is_some_and(is_signal_obj)
                    })
            })
}

/// The atoms of one message (part): the static path's token rules.
pub(super) fn parse_msg_tokens(
    compat: CompatMode,
    n: &Node,
    toks: &[String],
    allow_sym: bool,
) -> Result<Vec<BoxAtom>, Diag> {
    parse_msg_tokens_pd(compat, n, toks, allow_sym, false)
}

/// [`parse_msg_tokens`]; with `dollsym` (libpd / pdlang mode's static schedule) a token that is a dollar symbol
/// (`\$1-tbl`, `pre\$2`, `\$1-\$2`, `\$0-\$1`: [`super::dollsym::pd_dollsym`], each `$0` already 0) is a
/// [`BoxAtom::DollSym`]. (The pd modes' desugaring has made a whole `$0` and a symbol holding only `$0` constants.)
/// A token is a number as `compat` reads it ([`atom_float`]): in the pd modes `inf`, `nan` and `+5` are symbols.
pub(super) fn parse_msg_tokens_pd(
    compat: CompatMode,
    n: &Node,
    toks: &[String],
    allow_sym: bool,
    dollsym: bool,
) -> Result<Vec<BoxAtom>, Diag> {
    let mut out = Vec::new();
    for t in toks {
        // A box's raw token `\$1 x` (no `,` / `;` part, so no split escaped its space again) is the dollar symbol `$1 x`.
        let dt =
            pd_escaped_dollsym(t).filter(|_| compat.rules().message_rules() == MessageRules::Pd);
        if let Some(s) = super::dollsym::pd_dollsym(dt.as_deref().unwrap_or(t)).filter(|_| dollsym)
        {
            out.push(BoxAtom::DollSym(s));
            continue;
        }
        // A symbol atom `;` / `,`: only [`split_msg_in`]'s libpd / pdlang-mode split keeps one whole.
        if let Some(s) = pd_sep_symbol(t).filter(|_| allow_sym) {
            out.push(BoxAtom::Lit(MAtom::Sym(s.to_string())));
            continue;
        }
        if let Some(s) = pd_literal_dollar_symbol(t)
            .filter(|_| allow_sym && compat.rules().message_rules() == MessageRules::Pd)
        {
            out.push(BoxAtom::Lit(MAtom::Sym(s)));
            continue;
        }
        if let Some(s) = pd_escaped_symbol(t)
            .filter(|_| allow_sym && compat.rules().message_rules() == MessageRules::Pd)
        {
            out.push(BoxAtom::Lit(MAtom::Sym(s)));
            continue;
        }
        if t.contains(',') || t.contains(';') {
            return Err(cerr::<Diag>(
                n,
                "message boxes with `,` or `;` are not supported by the static schedule",
            )
            .code(Code::StaticSchedule));
        }
        if let Some(v) = atom_float(compat, t) {
            out.push(BoxAtom::Lit(MAtom::F(c_float_literal(v))));
            continue;
        }
        match t.as_str() {
            "bang" => out.push(BoxAtom::Lit(MAtom::Bang)),
            "stop" => out.push(BoxAtom::Lit(MAtom::Stop)),
            _ => {
                let d = t.strip_prefix('\\').unwrap_or(t);
                if allow_sym && t == "$" {
                    // A naked `$` (test-naked_dollar.pd `\$1 $`): hvcc keeps it
                    // as the symbol `$` (golden `print: 1 $`).
                    out.push(BoxAtom::Lit(MAtom::Sym("$".to_string())));
                    continue;
                }
                if let Some(num) = d.strip_prefix('$') {
                    match num.parse::<usize>() {
                        Ok(k) if k >= 1 => out.push(BoxAtom::Dollar(k)),
                        _ => {
                            return Err(cerr::<Diag>(
                                n,
                                &format!(
                                    "message atom `{}` ($0 / non-numeric $) is not supported",
                                    t
                                ),
                            )
                            .code(Code::BadArgument))
                        }
                    }
                } else if allow_sym && plain_symbol(t) {
                    out.push(BoxAtom::Lit(MAtom::Sym(t.clone())));
                } else {
                    return Err(cerr::<Diag>(
                        n,
                        &format!(
                            "symbol atom `{}`: symbols other than `stop` are not supported by the \
                             static schedule",
                            t
                        ),
                    )
                    .code(Code::SymbolValue));
                }
            }
        }
    }
    Ok(out)
}

/// Does this message box use hvcc's `,` sequencing or `;` remote
/// sends (a body token containing `,` or `;` — Pd writes them as `\,` / `\;`)?
pub(crate) fn is_seq_msg(n: &Node) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body.iter().any(|t| t.contains(',') || t.contains(';'))
}

/// [`is_seq_msg`] as the mode reads the box: in libpd / pdlang mode a token [`split_msg_in`] keeps whole (a symbol
/// holding a `;` or `,`, the file's `a\\\;b`) is one atom, so only another token's `,` / `;` sequences the box.
pub(crate) fn is_seq_msg_in(compat: CompatMode, n: &Node) -> bool {
    if compat.rules().message_rules() == MessageRules::Hvcc {
        return is_seq_msg(n);
    }
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body
            .iter()
            .any(|t| (t.contains(',') || t.contains(';')) && !pd_held_token(t))
}

/// hvcc's message-box split, op for op from
/// `interpreters/pd2hv/PdMessageObject.py:__init__`:
/// `semi_split = obj_args[0].replace(r"\$", "$").split(r"\;")`, empty strings
/// removed; `local = [li.strip().split() for li in semi_split[0].split(r"\,") if
/// len(li.strip()) > 0]`; every later `\;` part is a remote message
/// `{receiver: l_split[0], message: l_split[1:]}`. (`obj_args[0]` is the record's
/// tokens joined by one space, `PdParser.py` `" ".join(line[4:])`.)
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MsgSplit {
    /// The local messages, each a token list, sent out of the box's outlet in order.
    pub(crate) local: Vec<Vec<String>>,
    /// The remote messages: (receiver name, the message tokens — which may hold `\,`).
    pub(crate) remote: Vec<(String, Vec<String>)>,
}

pub(crate) fn split_msg(n: &Node) -> Result<MsgSplit, Diag> {
    let s = n.body.join(" ").replace("\\$", "$");
    let semi: Vec<&str> = s.split("\\;").filter(|x| !x.is_empty()).collect();
    let local = match semi.first() {
        Some(first) => first
            .split("\\,")
            .filter(|li| !li.trim().is_empty())
            .map(|li| li.split_whitespace().map(|t| t.to_string()).collect())
            .collect(),
        None => Vec::new(),
    };
    let mut remote = Vec::new();
    for li in semi.iter().skip(1) {
        let toks: Vec<String> = li.split_whitespace().map(|t| t.to_string()).collect();
        match toks.split_first() {
            None => {
                // hvcc: `l_split[0]` of an all-blank part is an IndexError at generation.
                return Err(cerr(
                    n,
                    "a `;` remote message with no receiver name (hvcc fails at generation: \
                     IndexError in PdMessageObject) is not supported",
                ));
            }
            Some((recv, msg)) => remote.push((recv.clone(), msg.to_vec())),
        }
    }
    Ok(MsgSplit { local, remote })
}

/// In hvcc mode, is `src` a `msg` box whose every atom is a non-float
/// literal (a symbol, `bang` or `stop`; no float and no `$N`), wired into inlet 0 of a constant-argument `biquad~`?
/// hvcc builds `biquad~` from libs/pd/biquad~.pd, where inlet 0's message fans through five `__slice`s into the five
/// coefficient inlets of `__biquad_k~f`; both `cBinop_k_onMessage` (the `* -1` on a1/a2) and `sBiquad_k_onMessage`
/// act only `if (msg_isFloat(m,0))`, so a message carrying no float leaves every coefficient at its loadbang-seeded
/// creation-arg value (verified on hilbert~'s `clear`). Such an edge is a run-time
/// no-op pdlang's static creation-arg fold already matches, so hvcc mode drops it (`plan.rs` accepts it; `resolve.rs`
/// drops it from the biquad~ inlet-0 signal fold). A float / list message would change a coefficient at run time and
/// stays refused; the pd modes keep PD_BIQUAD_SET_REFUSAL.
pub(crate) fn hv_biquad_drops_ctl_msg(
    p: &Patch,
    src: &Node,
    dst: &Node,
    dst_inlet: InletIdx,
) -> bool {
    if p.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        || dst_inlet != InletIdx::new(0)
        || dst.kind != NodeKind::Object
        || dst.name != "biquad~"
        || src.kind != NodeKind::Placeholder
        || src.name != "msg"
    {
        return false;
    }
    // Constant creation args only (a non-numeric arg is itself a hard error in `biquad_args`; more than five args is
    // unverified). Match that bound so a run-time coefficient shape is never silently dropped.
    if dst.args.len() > 5 || !dst.args.iter().all(|a| a.as_num().is_some()) {
        return false;
    }
    // Every local message the box can send carries only non-float literals. A `;` remote send reaches no biquad.
    let Ok(split) = split_msg(src) else {
        return false;
    };
    !split.local.is_empty()
        && split.local.iter().all(|msg| {
            !msg.is_empty()
                && msg.iter().all(|t| {
                    t != "$"
                        && !t.trim_start_matches('\\').starts_with('$')
                        && t.parse::<f64>().is_err()
                })
        })
}

/// libpd / pdlang mode: the symbol a raw message-box token holds when it is a symbol atom `;` / `,` (the file's
/// `\\\;` / `\\\,`, Pd 0.51+): Pd's loaded box holds the symbol, not a separator (pdlex [`Restored`]).
pub(crate) fn pd_sep_symbol(t: &str) -> Option<&'static str> {
    if !(t.ends_with("\\;") || t.ends_with("\\,")) {
        return None;
    }
    match restore_raw(t) {
        Some(Restored::Symbol(s)) if s == ";" => Some(";"),
        Some(Restored::Symbol(s)) if s == "," => Some(","),
        _ => None,
    }
}

/// libpd / pdlang mode: the plain symbol a raw message-box token holds when that symbol has a literal `$` (the
/// file's `\\\$0-q`, Pd's symbol `$0-q`, which no message's arguments expand). [`split_msg`]'s `\$` -> `$` rule
/// would turn the token into a dollar symbol (`\\$0-q`).
pub(crate) fn pd_literal_dollar_symbol(t: &str) -> Option<String> {
    if !t.contains("\\$") {
        return None;
    }
    match restore_raw(t) {
        Some(Restored::Symbol(s)) if s.contains('$') => Some(s),
        _ => None,
    }
}

/// libpd / pdlang mode: the plain symbol a raw message-box token holds when that symbol has a space, `;` or `,` in
/// it: the file's `x\ y` (kept as the token `x y`, its escaped space read), `a\\\;b` (Pd's symbol `a;b`) or `foo\;bar`
/// (`binbuf_text`'s symbol `foo;bar`, which `binbuf_restore` makes no separator: only a whole `;` atom is one).
/// [`split_msg`] would split such a token at the space or at the `\;` / `\,`.
pub(crate) fn pd_escaped_symbol(t: &str) -> Option<String> {
    if !(t.contains(' ') || t.contains("\\;") || t.contains("\\,")) {
        return None;
    }
    match restore_arg(t) {
        Some(Restored::Symbol(s)) => Some(s),
        _ => None,
    }
}

/// libpd / pdlang mode: a raw message-box token that is a dollar symbol holding a space, `;` or `,` (the file's
/// `\$1\ x`, kept as the token `\$1 x`; `\$1\;x`), as a token [`super::dollsym::pd_dollsym`] reads as that one
/// dollar symbol: each space escaped again (`\$1\ x`). Pd's `binbuf_text` reads it as one `A_DOLLSYM` atom, which
/// the incoming message realises (`$1 x` with `foo` is the symbol `foo x`); [`split_msg`] would split it.
pub(crate) fn pd_escaped_dollsym(t: &str) -> Option<String> {
    if !(t.contains(' ') || t.contains("\\;") || t.contains("\\,")) {
        return None;
    }
    match restore_arg(t) {
        Some(Restored::DollSym(_)) => Some(t.replace(' ', "\\ ")),
        _ => None,
    }
}

/// A token no `.pd` atom spells (it holds NUL bytes), standing for a held token through [`split_msg`].
const PD_SEP_HOLD: &str = "\u{0}pdsep\u{0}";

/// A raw token [`split_msg_in`] keeps whole through the split in the pd modes.
fn pd_held_token(t: &str) -> bool {
    pd_escaped_symbol(t).is_some()
        || pd_literal_dollar_symbol(t).is_some()
        || pd_escaped_dollsym(t).is_some()
}

/// [`split_msg`] as the mode reads the box: in libpd / pdlang mode a symbol atom `;` / `,` ([`pd_sep_symbol`]) is
/// one atom of its message, not a separator, and a symbol holding a literal `$` ([`pd_literal_dollar_symbol`]) is
/// not read as a dollar symbol: each keeps its raw token, which [`parse_msg_tokens`] reads; a dollar symbol holding a
/// space, `;` or `,` ([`pd_escaped_dollsym`]) is kept whole too, its spaces escaped. A `;` part's receiver
/// name keeps [`split_msg`]'s reading. hvcc mode splits the raw text as hvcc does.
pub(crate) fn split_msg_in(compat: CompatMode, n: &Node) -> Result<MsgSplit, Diag> {
    if compat.rules().message_rules() == MessageRules::Hvcc
        || !n.body.iter().any(|t| pd_held_token(t))
    {
        return split_msg(n);
    }
    let mut held: Vec<String> = Vec::new();
    let mut m = n.clone();
    for t in m.body.iter_mut() {
        if pd_held_token(t) {
            held.push(std::mem::replace(t, PD_SEP_HOLD.to_string()));
        }
    }
    let mut sp = split_msg(&m)?;
    let mut it = held.into_iter();
    let mut next = || it.next().expect("one held token per placeholder");
    let atom = |h: String| pd_escaped_dollsym(&h).unwrap_or(h);
    for t in sp.local.iter_mut().flatten() {
        if t == PD_SEP_HOLD {
            *t = atom(next());
        }
    }
    for (r, msg) in sp.remote.iter_mut() {
        if r == PD_SEP_HOLD {
            let h = next();
            if pd_sep_symbol(&h).is_some() {
                return Err(cerr(
                    n,
                    "a `;` remote message whose receiver name is the symbol `;` or `,` is not supported",
                ));
            }
            if pd_escaped_symbol(&h).is_some() || pd_escaped_dollsym(&h).is_some() {
                return Err(cerr(
                    n,
                    "a `;` remote message whose receiver name holds a space, `;` or `,` is not supported",
                ));
            }
            *r = h.replace("\\$", "$");
        }
        for t in msg.iter_mut() {
            if t == PD_SEP_HOLD {
                *t = atom(next());
            }
        }
    }
    Ok(sp)
}

/// A control send / receive name (`s` / `send` / `r` / `receive`):
/// the first arg, `""` when there is none (`PdSendObject` / `PdReceiveObject`:
/// "send objects don't necessarily need to have a name"; a bare `s` reaches a
/// bare `r`, test-send_receive.pd). Only a plain symbol name is supported, or one holding a literal `$` or a dollar
/// the pd modes' load kept as written, each named by its [`bus_key`]. The refusal is in hvcc mode's words: a caller
/// that returns it calls [`bus_name_in`].
pub(crate) fn bus_name(n: &Node) -> Result<String, Diag> {
    bus_name_in(n, false)
}

/// Why vanilla Pd has no control `send` / `receive` of a numeric name.
pub(crate) const PD_NUMERIC_BUS_WHY: &str =
    "vanilla Pd does not create a `send` / `receive` whose name is a \
     nonzero number: its name argument is a symbol, src/x_connective.c";

/// [`bus_name`], its refusal in the pd modes' words when `pd`.
pub(crate) fn bus_name_in(n: &Node, pd: bool) -> Result<String, Diag> {
    match n.args.as_slice() {
        [] => Ok(String::new()),
        [Arg::Sym(s)] => bus_key(s).ok_or_else(|| {
            cerr(
                n,
                &format!(
                    "control send / receive name `{}` (a `$`, backslash or quote in the name) is \
                     not supported",
                    s
                ),
            )
        }),
        [Arg::Num(_)] => Err(cerr::<Diag>(
            n,
            &format!(
                "a numeric control send / receive name is not supported ({})",
                if pd {
                    PD_NUMERIC_BUS_WHY
                } else {
                    "hvcc renames it"
                }
            ),
        )
        .code(Code::SendReceive)),
        _ => Err(cerr::<Diag>(n, MULTI_ARG_BUS_REFUSAL)
            .code(Code::SendReceive)
            .id("MULTI_ARG_BUS_REFUSAL")),
    }
}

/// The refusal of a control send / receive with words after its name (the driver's `help:` line keys on it).
pub const MULTI_ARG_BUS_REFUSAL: &str =
    "a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a \
     receiver priority) is not supported";

/// The `body` tag of a `send` / `receive` that desugar_gui generated for a GUI.
pub(super) const GUI_GEN_TAG: &str = "__gui";

/// The control receives of one plan that have no in-patch `s` sender
/// (first node per name, file order) and the static path's refusal of the first of them.
#[derive(Default)]
pub(super) struct HostLess {
    pub(super) recv: Vec<(usize, String)>,
    pub(super) legacy: Option<Diag>,
}

/// The `id`s of the `list store` send diagnostics (reported as they are, never replaced by a
/// host-less receive's static-path refusal).
pub(super) const C52_NEW: [&str; 2] = ["LS_SEND_NAME_REFUSAL", "LS_SEND_RECV_REFUSAL"];

/// `list store` `send` with a name element that is not a symbol (HvControlList.c cList_store_send).
pub(crate) const LS_SEND_NAME_REFUSAL: &str =
    "a `list store` `send` whose name element is not a symbol \
     (hvcc hashes a symbol; any other atom gives hash 0) is not \
     supported";
/// A receiver of a `list store` `send` must feed only `print` inlets directly (HeavyContext.cpp
/// sendMessageToReceiver).
pub(crate) const LS_SEND_RECV_REFUSAL: &str =
    "a receive reached by `list store` `send` (delivered through \
     hvcc's input queue at the start of the NEXT process() call, stamped with the current call's \
     start) must connect only to `print` inlets: any \
     other object would run at a host-block-dependent time, which pdlang does not model";

/// Can a message out of `start` reach a signal object, following the raw
/// patch's edges and its `s` / `send` buses (by name)?
pub(super) fn raw_reaches_signal(patch: &Patch, start: usize) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![start];
    while let Some(x) = stack.pop() {
        if !seen.insert(x) {
            continue;
        }
        let Some(xn) = patch.node(NodeId::from_untyped(x)) else {
            continue;
        };
        if x != start && is_signal_obj(xn) {
            return true;
        }
        for e in patch
            .edges
            .iter()
            .filter(|e| e.src_node == NodeId::from_untyped(x))
        {
            stack.push(e.dst_node.untyped());
        }
        if is_send_obj(xn) {
            if let Ok(nm) = bus_name(xn) {
                for r in patch.nodes.iter().filter(|r| is_recv_obj(r)) {
                    if bus_name(r).ok().as_deref() == Some(nm.as_str()) {
                        stack.push(r.index.untyped());
                    }
                }
            }
        }
    }
    false
}

/// The static path's refusal of a `list store` `send` (or of the hash atom a
/// HV_SYMHASH `symbol` sends into a `list store`): the timed path lowers or names the cause.
pub(super) fn static_ls_artifact(patch: &Patch, e: &Diag) -> bool {
    patch.nodes.iter().any(is_list_store)
        && (e.is("LS_SEND_STATIC_REFUSAL")
            || (e.is("SYMBOL_HASH_ARG_REFUSAL")
                && patch.nodes.iter().any(|n| symhash_ok(patch, n))))
}

/// A `list store` object (`list store`, hvcc `__list` HV_LIST_STORE).
pub(super) fn is_list_store(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "list"
        && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "store")
}

/// The receive names a pd-mode `list store` `n` sends its list to: one per message box `[send NAME(` (a plain symbol
/// that is not a number) wired into its inlet 0, in edge order, each once. Pd's `list_store_send` calls `pd_list` on
/// what the name is bound to at once (src/x_list.c), so the receives of these names are where its list goes on.
/// Empty in hvcc mode and for any other `list store`.
pub(super) fn pd_list_store_send_names(patch: &Patch, n: &Node) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if patch.compat.rules().message_rules() == MessageRules::Hvcc || !is_list_store(n) {
        return names;
    }
    for e in patch
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
    {
        let Some(b) = patch.node(e.src_node) else {
            continue;
        };
        if let (NodeKind::Placeholder, "msg", [s, name]) =
            (b.kind, b.name.as_str(), b.body.as_slice())
        {
            if s == "send"
                && plain_symbol(name)
                && atom_float(patch.compat, name).is_none()
                && !names.contains(name)
            {
                names.push(name.clone());
            }
        }
    }
    names
}

/// In the pd modes, the names every `list store` of `patch` can send to, when they are known before the run: each
/// store's inlet 0 is fed only by message boxes of constant atoms (no `$` argument, `,` or `;`), and each such box
/// that holds a `send` is exactly `[send NAME(` ([`pd_list_store_send_names`]). `None` in hvcc mode and when a store
/// could send to a name chosen at run time.
pub(super) fn pd_list_store_sends_known(patch: &Patch) -> Option<Vec<String>> {
    if patch.compat.rules().message_rules() == MessageRules::Hvcc {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    for n in patch.nodes.iter().filter(|n| is_list_store(n)) {
        for e in patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
        {
            let b = patch.node(e.src_node)?;
            let constant = b.kind == NodeKind::Placeholder
                && b.name == "msg"
                && b.body
                    .iter()
                    .all(|t| !t.contains('$') && t != "\\," && t != "\\;");
            let sends = b.body.iter().any(|t| t == "send");
            if !constant || (sends && b.body.len() != 2) {
                return None;
            }
        }
        // A `[send 5(` (a number name) is Pd's `badarg` post: it sends nowhere.
        for nm in pd_list_store_send_names(patch, n) {
            if !names.contains(&nm) {
                names.push(nm);
            }
        }
    }
    Some(names)
}

pub(super) fn is_send_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && (n.name == "s" || n.name == "send")
}

pub(super) fn is_recv_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && (n.name == "r" || n.name == "receive")
}

/// hvcc's `PdParser.__create_send_recv` (pd2hv/PdParser.py): for every
/// message box with remote (`;`) parts, in graph order, and for each remote part
/// in order, a new message box (the part's tokens) and a new `send <receiver>`
/// are added, the new box is connected from every upstream object of the
/// original box (`for conn in conns["0"]: g.add_parsed_connection(up_index, 0,
/// msg_index, 0)` — always OUTLET 0 of the upstream object) and to the send.
/// These connections are appended after every `#X connect` of the file, so the
/// remote parts fire after the upstream outlet's other receivers.
/// Returns the augmented patch and, per added node, the original box it came from.
pub(super) fn augment_remote(patch: &Patch) -> Result<(Patch, HashMap<usize, usize>), Diag> {
    let mut aug = patch.clone();
    let mut origin: HashMap<usize, usize> = HashMap::new();
    let mut next = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for n in &patch.nodes {
        if !is_seq_msg_in(patch.compat, n) {
            continue;
        }
        let split = split_msg_in(patch.compat, n)?;
        if split.remote.is_empty() {
            continue;
        }
        if patch
            .nesting
            .get(&n.index)
            .map(|p| p.0 > 1)
            .unwrap_or(false)
        {
            return Err(cerr::<Diag>(
                n,
                "a message box with `;` remote messages inside a sub-patch is not supported \
                 (hvcc wires its remote parts from the sub-patch's own upstream objects)",
            )
            .code(Code::SendReceive));
        }
        let conns: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
            .collect();
        if let Some(e) = conns.iter().find(|e| e.src_outlet != OutletIdx::new(0)) {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "a message box with `;` remote messages fed from outlet {} of node {}: hvcc \
                     re-wires its remote parts from OUTLET 0 of that object (pd2hv \
                     __create_send_recv); not supported",
                    e.src_outlet, e.src_node
                ),
            )
            .code(Code::SendReceive));
        }
        for (recv, msg) in &split.remote {
            if !plain_symbol(recv) || atom_float(patch.compat, recv).is_some() {
                return Err(cerr(
                    n,
                    &format!(
                        "`;` remote receiver name `{}` (a number, `$`, backslash or quote) is not \
                         supported",
                        recv
                    ),
                ));
            }
            let m = next;
            let s = next + 1;
            next += 2;
            aug.nodes.push(Node {
                index: NodeId::from_untyped(m),
                kind: NodeKind::Placeholder,
                name: "msg".to_string(),
                args: Vec::new(),
                body: msg.clone(),
            });
            aug.nodes.push(Node {
                index: NodeId::from_untyped(s),
                kind: NodeKind::Object,
                name: "send".to_string(),
                args: vec![Arg::Sym(recv.clone())],
                body: Vec::new(),
            });
            origin.insert(m, n.index.untyped());
            origin.insert(s, n.index.untyped());
            for c in &conns {
                aug.edges.push(Edge {
                    src_node: c.src_node,
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(m),
                    dst_inlet: InletIdx::new(0),
                });
            }
            aug.edges.push(Edge {
                src_node: NodeId::from_untyped(m),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(s),
                dst_inlet: InletIdx::new(0),
            });
        }
    }
    Ok((aug, origin))
}

/// The diagnostic for a `,` / `;` message box, kept verbatim for the shapes that
/// stay refused: one reached from a scheduled dispatch an instant does not fold it at
/// (`Sim::folds_at`: hvcc mode, and the pd modes' builds before the lifted one), or one
/// whose output can reach a signal object (in the pd modes' lifted build, one other than
/// a scalar input: a `sig~`, an `osc~` / `phasor~` frequency; `plan.rs` `bmc_seq_checks`).
pub(crate) const SEQ_REFUSAL: &str =
    "message boxes with `,` or `;` are not supported by the static schedule";

/// `$N` substitution of one message (part): hvcc's `msg_setElementToFrom(m, i, n, N-1)`. A dollar symbol (the pd
/// modes) is realised from the same message (Pd's `binbuf_eval`, `src/m_binbuf.c` ~738-747).
///
/// A `$k` past the message's atoms: hvcc stops its run there, so hvcc mode (`pd` false) refuses it. Pd's
/// `binbuf_eval` (case `A_DOLLAR`, ~722-737) posts `error: $k: argument number out of range` for a message box and
/// uses the float 0, so with `pd` the atom is 0 and `k` is returned, one entry per such atom in the message's
/// order, for the caller to post ([`pd_range_words`]) before it sends the message.
pub(super) fn substitute(
    n: &Node,
    body: &[BoxAtom],
    msg: &[MAtom],
    pd: bool,
) -> Result<(Vec<MAtom>, Vec<usize>), Diag> {
    let mut m = Vec::with_capacity(body.len());
    let mut past = Vec::new();
    for a in body {
        match a {
            BoxAtom::Lit(x) => m.push(x.clone()),
            BoxAtom::Dollar(k) => match msg.get(k - 1) {
                Some(x) => m.push(x.clone()),
                None if pd => {
                    past.push(*k);
                    m.push(MAtom::F(0.0));
                }
                None => {
                    return Err(cerr(
                        n,
                        &format!(
                            "`${}` beyond the incoming {}-atom message (hvcc stops its run there)",
                            k,
                            msg.len()
                        ),
                    ))
                }
            },
            BoxAtom::DollSym(s) => match super::dollsym::pd_realize_dollsym(s, msg) {
                Ok(t) => m.push(super::dollsym::dollsym_atom(t)),
                Err(k) => {
                    return Err(cerr::<Diag>(
                        n,
                        &super::dollsym::dollsym_range_refusal(s, k, msg.len()),
                    )
                    .code(Code::BadArgument))
                }
            },
        }
    }
    Ok((m, past))
}

/// The words of Pd's post for a message box's `$k` past its message (`binbuf_eval`'s
/// `"$%d: argument number out of range"`), as an `error` print's atoms.
pub(crate) fn pd_range_words(k: usize) -> Vec<String> {
    format!("${}: argument number out of range", k)
        .split(' ')
        .map(str::to_string)
        .collect()
}

/// The control successors of `node`: its outlet receivers, or (a send) the
/// receivers of its bus.
pub(super) fn ctl_succ(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
    node: usize,
) -> Vec<usize> {
    if let Some(nm) = send_name.get(&node) {
        return bus.get(nm).cloned().unwrap_or_default();
    }
    let mut v: Vec<usize> = out
        .iter()
        .filter(|((s, _), _)| *s == node)
        .flat_map(|(_, d)| d.iter().map(|(x, _)| *x))
        .collect();
    v.sort_unstable();
    v.dedup();
    let _ = patch;
    v
}

/// Can a message out of `start` reach a signal object?
pub(super) fn reaches_signal(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
    start: usize,
) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![start];
    while let Some(x) = stack.pop() {
        if !seen.insert(x) {
            continue;
        }
        for d in ctl_succ(patch, out, send_name, bus, x) {
            if patch
                .node(NodeId::from_untyped(d))
                .map(is_signal_obj)
                .unwrap_or(false)
            {
                return true;
            }
            stack.push(d);
        }
    }
    false
}

/// A `[t ...]` cast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Cast {
    A,
    B,
    F,
    /// hvcc's `__cast_s` (HLangSequence.reduce, cCast_onMessage HV_CAST_SYMBOL). Only from [`trigger_casts_s`], i.e.
    /// a trigger whose every edge goes to a `print`.
    S,
    /// Pd's list outlet (`TR_LIST`, src/x_connective.c `trigger_new` line 1021): `trigger_list` sends the incoming
    /// atoms with `outlet_list` (line 1059), `trigger_anything` posts instead (line 1074). Only from
    /// [`trigger_casts_pd`] (libpd / pdlang mode); hvcc mode refuses `l`.
    L,
}

/// The refusal text of a `t s` pdlang does not lower (row herr35_h18, text kept).
pub(super) const TRIGGER_S_REFUSAL: &str = "trigger cast `s` is not supported (only a, b, f)";

pub(super) fn trigger_casts(n: &Node) -> Result<Vec<Cast>, Diag> {
    trigger_casts_opt(n, false)
}

/// [`trigger_casts`] with the `s` cast accepted ([`Cast::S`]).
pub(super) fn trigger_casts_s(n: &Node) -> Result<Vec<Cast>, Diag> {
    trigger_casts_opt(n, true)
}

/// The casts of a libpd / pdlang-mode `trigger` as Pd's `trigger_new` reads them (src/x_connective.c lines
/// 993-1037): by the first character of each symbol argument, a float argument `f`. `a`, `b`, `f` and `l`
/// ([`Cast::L`]) are taken, `s` when `s_ok` (else [`TRIGGER_S_REFUSAL`]); a pointer outlet `p` and a character Pd
/// does not know are refused with Pd's reason.
pub(super) fn trigger_casts_pd(n: &Node, s_ok: bool) -> Result<Vec<Cast>, Diag> {
    if n.args.is_empty() {
        return Ok(vec![Cast::B, Cast::B]);
    }
    n.args
        .iter()
        .map(|a| match a {
            Arg::Num(_) => Ok(Cast::F),
            Arg::Sym(s) => match s.chars().next() {
                Some('a') => Ok(Cast::A),
                Some('b') => Ok(Cast::B),
                Some('f') => Ok(Cast::F),
                Some('l') => Ok(Cast::L),
                Some('s') if s_ok => Ok(Cast::S),
                Some('s') => Err(cerr::<Diag>(n, TRIGGER_S_REFUSAL).code(Code::BadArgument)),
                Some('p') => {
                    Err(cerr::<Diag>(n, &trigger_pointer_refusal(s)).code(Code::BadArgument))
                }
                _ => Err(cerr::<Diag>(n, &trigger_bad_type_refusal(s)).code(Code::BadArgument)),
            },
        })
        .collect()
}

/// [`trigger_casts_pd`] in libpd / pdlang mode (`pd`), else [`trigger_casts`] (hvcc mode).
pub(super) fn trigger_casts_mode(n: &Node, pd: bool) -> Result<Vec<Cast>, Diag> {
    if pd {
        trigger_casts_pd(n, false)
    } else {
        trigger_casts(n)
    }
}

/// The pd modes' refusal of a pointer outlet (Pd's `TR_POINTER`, src/x_connective.c line 1015: it sends only a
/// pointer, and `trigger_list` posts "trigger: bad pointer" for any other message, lines 1052-1056).
fn trigger_pointer_refusal(arg: &str) -> String {
    format!(
        "trigger cast `{}` (a pointer outlet) is not supported: pdlang has no pointers (vanilla Pd's pointer \
         outlet sends only a pointer and posts \"trigger: bad pointer\" for any other message)",
        arg
    )
}

/// The pd modes' refusal of a cast Pd does not know (src/x_connective.c lines 1030-1034: `trigger_new` posts
/// "trigger: <arg>: bad type" and makes the outlet a float outlet).
fn trigger_bad_type_refusal(arg: &str) -> String {
    format!(
        "trigger cast `{}` is not supported (vanilla Pd posts \"trigger: {}: bad type\" when it creates the \
         box and makes that outlet a float outlet; only a, b, f, l, s)",
        arg, arg
    )
}

/// What a pd-mode `trigger`'s `l` outlet ([`Cast::L`]) does with a message (`super::sim::pd_trigger_l`,
/// `super::qsim::pd_trigger_ql`).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PdTrigL<T> {
    /// `trigger_list`'s `outlet_list`: the message a `[list <atoms>(` box sends for the atoms.
    List(Vec<T>),
    /// `trigger_anything`: Pd posts [`pd_trigger_any_words`] and sends nothing.
    Generic,
    /// A `float` message whose argument is not a float: Pd's `pd_typedmess` posts a bad-arguments error before the
    /// trigger runs (src/m_class.c line 1031).
    BadArg,
}

/// The words of Pd's post for a message whose selector is not bang, float, symbol or list into a `trigger`
/// outlet other than `b` / `a` (`trigger_anything`, src/x_connective.c line 1074), one post per such outlet.
pub(super) fn pd_trigger_any_words() -> Vec<String> {
    "trigger: generic messages can only be converted to 'b' or 'a'"
        .split(' ')
        .map(str::to_string)
        .collect()
}

/// Does trigger `n` have an `s` cast, and does every control edge out of it (at least one) go
/// straight to inlet 0 of a `print`? Only then is `s` lowered: the symbol messages `__cast_s` makes (`bang`,
/// `float`, or the incoming symbol message) reach nothing but a print hook, as a print's symbol atoms do.
pub(super) fn trigger_s_to_print(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    n: &Node,
) -> bool {
    let has_s = n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == "s"));
    if !has_s {
        return false;
    }
    let dsts: Vec<&(usize, InletIdx)> = out
        .iter()
        .filter(|((src, _), _)| *src == n.index.untyped())
        .flat_map(|(_, d)| d.iter())
        .collect();
    let edges_out = patch.edges.iter().filter(|e| e.src_node == n.index).count();
    !dsts.is_empty()
        && dsts.len() == edges_out
        && dsts.iter().all(|(d, inlet)| {
            *inlet == InletIdx::new(0)
                && patch
                    .node(NodeId::from_untyped(*d))
                    .map(|m| m.kind == NodeKind::Object && m.name == "print")
                    .unwrap_or(false)
        })
}

/// cCast_onMessage HV_CAST_SYMBOL on a static-schedule message: element 0 a bang -> the
/// symbol `bang`, a float -> the symbol `float`, a symbol -> the message as is; a hash (or nothing) -> no output.
pub(super) fn cast_s(msg: &[MAtom]) -> Option<Vec<MAtom>> {
    match msg.first()? {
        MAtom::Bang => Some(vec![MAtom::Sym("bang".to_string())]),
        MAtom::F(_) => Some(vec![MAtom::Sym("float".to_string())]),
        a @ MAtom::Sym(_) if hash_atom(a).is_some() => None,
        MAtom::Sym(_) | MAtom::Stop => Some(msg.to_vec()),
    }
}

fn trigger_casts_opt(n: &Node, s_ok: bool) -> Result<Vec<Cast>, Diag> {
    if n.args.is_empty() {
        return Ok(vec![Cast::B, Cast::B]);
    }
    n.args
        .iter()
        .map(|a| match a {
            Arg::Num(_) => Ok(Cast::F),
            Arg::Sym(s) => match s.as_str() {
                "a" => Ok(Cast::A),
                "b" => Ok(Cast::B),
                "f" => Ok(Cast::F),
                "s" if s_ok => Ok(Cast::S),
                // `s` is a cast hvcc has and pdlang does not (row herr35_h18, text kept).
                "s" => Err(cerr::<Diag>(n, TRIGGER_S_REFUSAL).code(Code::BadArgument)),
                // Any other cast is rejected by pd2hv too
                // (PdTriggerObject: "Heavy only supports arguments 'a', 'f', 's', and 'b'.").
                other => Err(cerr::<Diag>(
                    n,
                    &format!(
                        "trigger cast `{}` is not supported (only a, b, f): {} \
                         (ERROR_TRIGGER_ABFS: only a, f, s, b)",
                        other, HVCC_REJECTS
                    ),
                )
                .code(Code::BadArgument)),
            },
        })
        .collect()
}

pub(super) fn del_arg_ms(n: &Node) -> Result<f32, Diag> {
    match n.args.as_slice() {
        [] => Ok(0.0),
        [Arg::Num(v)] => Ok(c_float_literal(*v)),
        [Arg::Sym(_)] => Err(cerr::<Diag>(n, "the delay time arg is not a number")
            .code(Code::DelayLine)
            .arg_not_a_number()),
        _ => Err(cerr::<Diag>(
            n,
            "del with more than one arg (time units) is not supported",
        )
        .code(Code::TimeUnit)),
    }
}

/// A `del` / `delay`'s creation time (ms) and time unit (ms per time, [`super::pd_creation_unit`]; 1.0 = none). In
/// hvcc mode, the time alone ([`del_arg_ms`]: hvcc's `delay.pd` has no unit). In libpd / pdlang mode, `T`, `T tempo` or
/// `T tempo unit` as `delay_new` reads them; more than three args keep [`del_arg_ms`]'s refusal, as does a nonzero
/// float unit (Pd's bad arguments); a float 0 unit is Pd's empty unit, 1 ms, as are a missing unit and any unknown
/// name (`ms` among them: Pd knows `msec`, posts `ms: unknown time unit` and uses 1 ms); a sample unit is refused by
/// [`super::pd_creation_unit`] (the plan check, which runs first, raises it).
pub(super) fn del_args(patch: &Patch, n: &Node) -> Result<(f32, f32), Diag> {
    if !patch.compat.rules().clock().is_pd() {
        return del_arg_ms(n).map(|ms| (ms, 1.0));
    }
    let ok = match n.args.as_slice() {
        [Arg::Num(_), Arg::Num(_)] | [Arg::Num(_), Arg::Num(_), Arg::Sym(_)] => true,
        [Arg::Num(_), Arg::Num(_), Arg::Num(u)] => *u == 0.0,
        _ => false,
    };
    if !ok {
        return del_arg_ms(n).map(|ms| (ms, 1.0));
    }
    let ms = match n.args.first() {
        Some(Arg::Num(v)) => c_float_literal(*v),
        _ => 0.0,
    };
    Ok((ms, super::pd_creation_unit(n, 1)?))
}

/// bng record args: `size hold interrupt init send receive label ...` — the send
/// and receive names are args 4 and 5 (`PdParser.py:571`).
pub(super) fn bng_names_empty(n: &Node) -> bool {
    let name = |i: usize| match n.args.get(i) {
        None => true,
        Some(Arg::Sym(s)) => s == "empty" || s == "-",
        Some(Arg::Num(_)) => false,
    };
    name(4) && name(5)
}

/// What a further inlet's method does when it is sent by name into the left inlet (libpd / pdlang mode). Each
/// further inlet of these classes is an `inlet_new(..., gensym("float" | "bang"), gensym("ft1" | "bang2"))`, so
/// the class has the method itself and `[ft1 20(` into the left inlet is what `20` into the right inlet is:
/// `delay` / `del` (`src/x_time.c:119`, the delay time), `metro` (`:203`, the period), `line` (`:332`, the ramp
/// time), `timer` (`:390`, `bang2`: output the elapsed time). `ft1` is `A_FLOAT`: a float first argument is
/// the inlet's float and further atoms are dropped; no argument or a symbol one is `pd_typedmess`'s `badarg`
/// (`src/m_class.c:1113-1121`, `:1160-1162`): Pd's "bad arguments" post and no call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PdInletMethod {
    /// A float into inlet 1.
    Float(f32),
    /// A bang into inlet 1.
    Bang,
    /// Pd's post ([`pd_badarg_words`]) and nothing sent.
    BadArgs,
}

/// The words of Pd's `badarg` post (`src/m_class.c:1160-1162`) for method `sel` of a box of `class`: `bad arguments
/// for message '<sel>' to object '<class>'`, the class's own name (`delay` for a `del` box, Pd's alias).
pub(crate) fn pd_badarg_words(class: &str, sel: &str) -> Vec<String> {
    let class = if class == "del" { "delay" } else { class };
    let mut w: Vec<String> = ["bad", "arguments", "for", "message"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    w.push(format!("'{sel}'"));
    w.extend(["to", "object"].iter().map(|s| s.to_string()));
    w.push(format!("'{class}'"));
    w
}

/// The further-inlet method a message `sel args` into the left inlet of a `class` names ([`PdInletMethod`]), with
/// `arg0` its first argument (`None`: none, `Some(None)`: not a float). `None` when `sel` is none of the class's.
pub(crate) fn pd_inlet_method(
    class: &str,
    sel: &str,
    arg0: Option<Option<f32>>,
) -> Option<PdInletMethod> {
    match (class, sel) {
        ("delay" | "del" | "metro" | "line", "ft1") => match arg0 {
            Some(Some(v)) => Some(PdInletMethod::Float(v)),
            None | Some(None) => Some(PdInletMethod::BadArgs),
        },
        ("timer", "bang2") => Some(PdInletMethod::Bang),
        _ => None,
    }
}

/// A pd-mode `makenote`'s `stop` / `clear` (`src/x_midi.c:910-933`, no arguments read): a message with selector `sel`
/// from `src` into (`dst`, `inlet`), `dst` named `dst_name`, that enters the left inlet of a `makenote` expansion from
/// outside it (hvcc's makenote.pd: its left inlet feeds the `__slice`s of an `unpack`, its right inlets `f` boxes).
/// Returns the user's box and what its `pipe` is sent instead: `flush` for `stop` (each pending note-off now, the
/// newest first as Pd's hang list), `clear` for `clear` (dropped).
pub(crate) fn pd_makenote_method(
    origin: &SynOrigin,
    src: usize,
    dst: usize,
    dst_name: &str,
    inlet: InletIdx,
    sel: Option<&str>,
) -> Option<(usize, &'static str)> {
    let (org, class) = origin.get(&dst)?;
    if class != "makenote"
        || inlet != InletIdx::new(0)
        || dst_name != super::HV_SLICE
        || origin.get(&src).is_some_and(|(o, _)| o == org)
    {
        return None;
    }
    match sel? {
        "stop" => Some((*org, "flush")),
        "clear" => Some((*org, "clear")),
        _ => None,
    }
}

/// [`pd_inlet_method`] on a static-schedule or timed-path message: `Ok` with the message for inlet 1, or `Err` with
/// the words of Pd's post ([`pd_badarg_words`]) when nothing is sent.
pub(crate) fn pd_inlet_method_m(class: &str, msg: &[MAtom]) -> Option<Result<MAtom, Vec<String>>> {
    let [MAtom::Sym(sel), rest @ ..] = msg else {
        return None;
    };
    let arg0 = rest.first().map(|a| match a {
        MAtom::F(v) => Some(*v),
        _ => None,
    });
    Some(match pd_inlet_method(class, sel, arg0)? {
        PdInletMethod::Float(v) => Ok(MAtom::F(v)),
        PdInletMethod::Bang => Ok(MAtom::Bang),
        PdInletMethod::BadArgs => Err(pd_badarg_words(class, sel)),
    })
}

/// The Pd class a message box sends through: `binbuf_eval` hands the box's evaluated message to its responder
/// (`messresponder`, src/g_text.c at f009fd8d), whose methods pass each message on through the box's outlet.
pub(crate) const PD_MSG_RESPONDER: &str = "messresponder";

/// Is the evaluated message `m` of a libpd / pdlang-mode message box a `float` message whose first argument is
/// not a float? The responder takes it by `pd_typedmess` (src/m_class.c at f009fd8d, the `s_float` branch): a
/// first atom that is not `A_FLOAT` is `badarg`, Pd's "bad arguments for message 'float' to object
/// 'messresponder'" post ([`pd_badarg_words`] of [`PD_MSG_RESPONDER`]), and the box sends nothing. `float` alone
/// is `float 0` and `float 5 x` is `float 5` (the atoms after the first are not read).
pub(crate) fn pd_float_badarg(m: &[MAtom]) -> bool {
    matches!(m, [MAtom::Sym(s), a, ..] if s == "float" && !matches!(a, MAtom::F(_)))
}

/// The evaluated message `m` of a libpd / pdlang-mode message box as its responder sends it on (static schedule
/// and timed path). `pd_typedmess` (src/m_class.c at f009fd8d) gives the responder's `float` method one `A_FLOAT`
/// (`float` alone: 0), `symbol` one `A_SYMBOL` and `bang` none, and the method (`messresponder_float`, `_symbol`,
/// `_bang`, src/g_text.c) sends that alone through the outlet, so the atoms past them are not sent: `[float 3 foo(`
/// sends the float `3` (the message a box `3` sends), `[bang 5(` `bang`, `[symbol foo bar(` `symbol foo`. A `float`
/// led by another atom (Pd's `badarg`, [`pd_float_badarg`], posted by the caller) and any other selector: unchanged.
pub(crate) fn pd_responder_cut(mut m: Vec<MAtom>) -> Vec<MAtom> {
    match m.as_slice() {
        [MAtom::Sym(s)] if s == "float" => vec![MAtom::F(0.0)],
        [MAtom::Sym(s), MAtom::F(v), ..] if s == "float" => vec![MAtom::F(*v)],
        [MAtom::Bang, ..] => vec![MAtom::Bang],
        [MAtom::Sym(s), ..] if s == "bang" => vec![MAtom::Bang],
        [MAtom::Sym(s), _, ..] if s == "symbol" => {
            m.truncate(2);
            m
        }
        _ => m,
    }
}

#[cfg(test)]
mod hvphase_tests;

#[cfg(test)]
#[path = "atomtyp_tests.rs"]
mod atomtyp_tests;

#[cfg(test)]
#[path = "emsg_tests.rs"]
mod emsg_tests;

#[cfg(test)]
#[path = "busdollar_tests.rs"]
mod busdollar_tests;

#[cfg(test)]
#[path = "dolrecv_tests.rs"]
mod dolrecv_tests;

#[cfg(test)]
#[path = "dollarmsg_tests.rs"]
mod dollarmsg_tests;

#[cfg(test)]
#[path = "escseq_tests.rs"]
mod escseq_tests;
