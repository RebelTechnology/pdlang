//! Host parameters (`@hv_param` / `@hv_event`), signal coupling of the queue path, `env~`, `random` seeds.

use super::{
    build_queue, bus_name_in, c_float_literal, cerr, check_lowered_classes_env, expr_connected_in,
    host_send_of, hv_hash_str, is_recv_obj, is_send_obj, is_signal_obj, pd_random_init_state,
    plain_symbol, rt_binop, Arg, BTreeMap, BTreeSet, BinOp, ControlPlan, Edge, HashMap, Node,
    NodeKind, Patch, PhasorMode, QueuePlan, HVCC_REJECTS, LIB_BENDIN, LIB_BENDOUT, LIB_CTLIN,
    LIB_CTLOUT, LIB_MIDIIN, LIB_MIDIOUT, LIB_MIDIREALTIMEIN, LIB_NOTEIN, LIB_NOTEOUT, LIB_PGMIN,
    LIB_PGMOUT, LIB_POLYTOUCHIN, LIB_POLYTOUCHOUT, LIB_TOUCHIN, LIB_TOUCHOUT, PD_LIB_BENDOUT,
    PD_LIB_CTLOUT, PD_LIB_MIDIOUT, PD_LIB_NOTEOUT, PD_LIB_PGMOUT, PD_LIB_POLYTOUCHOUT,
    PD_LIB_TOUCHOUT, VANILLA_SIG_BINOPS,
};
use pdlang_front::compat::{ArithRules, ClassModel, RefusalText, RouteRules};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

// ---- host PARAMETERS ----------------------------------
//
// hvcc's extern receives / sends (quotes: crates/pdlang-codegen/testdata/hvparam/hvcc_quotes.txt):
// `r <name> @hv_param [min max default type]` / `@hv_event`, and the `@raw` / deprecated `@owl`
// attributes. A patch holding one goes to the run-time queue path (as a MIDI
// patch does): an extern receive is a HOST receiver addressed by the index of its
// descriptor entry (`pdlang_send`), an extern send calls the host output hook (`pdlang_host_send`),
// and the module exports a descriptor (`pdlang_param_info`, docs/STATE-ABI.md "Host
// parameters") with the values hvcc's metadata carries.

/// The kind of an extern receive / send (`@hv_param` -> "param",
/// `@hv_event` -> "event"; `@raw` / `@owl` force "param").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternKind {
    Param,
    Event,
}

/// An extern receive's / send's `attributes` dict as pd2hv builds it:
/// `None` = the key is absent (an `@hv_event` has none; a `@raw` / `@owl` one has no `type`).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ExternAttrs {
    pub(crate) min: Option<f64>,
    pub(crate) max: Option<f64>,
    pub(crate) default: Option<f64>,
    pub(crate) typ: Option<String>,
    pub(crate) raw: Option<String>,
}

impl ExternAttrs {
    fn is_empty(&self) -> bool {
        *self == ExternAttrs::default()
    }
}

/// One entry of the exported parameter descriptor (docs/STATE-ABI.md "Host
/// parameters"). `ptype` is hvcc's `HvParameterType`: 0 PARAMETER_IN, 1 PARAMETER_OUT,
/// 2 EVENT_IN, 3 EVENT_OUT. `min` / `max` / `def` are the f32 values hvcc's generated C carries
/// (`{{v.attributes.min}}f`,: the Python float's repr read as a C float literal); an event
/// carries 0 / 0 / 0 as getParameterInfo does. `raw` / `vtype` = the `raw` / `type` attribute
/// strings, "" when absent.
#[derive(Clone, Debug, PartialEq)]
pub struct HostParam {
    pub name: String,
    pub hash: u32,
    pub ptype: u32,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub raw: String,
    pub vtype: String,
}

/// An extern receive / send in a patch whose control part touches the signal graph.
pub(crate) const PARAM_SIGNAL_REFUSAL: &str = "a host parameter (an `@hv_param` / `@hv_event` / `@raw` / \
     `@owl` receive or send) in a patch whose control part has an edge to or from a signal object is \
     not lowered (host parameters run on the control-only run-time queue; hvcc accepts it)";
/// An extern receive / send shape pdlang does not reproduce (the cause follows).
pub(crate) const PARAM_SHAPE_REFUSAL: &str = "this host parameter declaration is not lowered";
/// A message into an extern parameter send that is neither 1..=4 floats nor a bang.
pub(crate) const PARAM_SEND_SHAPE_REFUSAL: &str =
    "a message into an extern parameter send (`s <name> \
     @hv_param` / `@hv_event` / `@raw` / `@owl`) that is not 1..=4 floats or a bang is not lowered \
     (`pdlang_host_send` passes floats; hvcc's send hook gets any message)";
/// [`PARAM_SEND_SHAPE_REFUSAL`] in libpd / pdlang mode.
pub(crate) const PARAM_SEND_SHAPE_REFUSAL_PD: &str =
    "a message into an extern parameter send (`s <name> \
     @hv_param` / `@hv_event` / `@raw` / `@owl`) that is not 1..=4 floats or a bang is not lowered \
     (pdlang's host output, `pdlang_host_send`, passes floats only; in Pd the box is a plain `send` of the \
     message to that name)";
/// A message to a `--host-send` name that the host output hook does not pass (the name follows).
pub(crate) const HOST_SEND_NAMED_SHAPE_REFUSAL: &str =
    "a message to a host send name that is not 1..=4 floats or a bang is not lowered \
     (`pdlang_host_send` passes floats)";

/// A token of pd2hv's `obj_args` after `replace_owl`: a symbol, or a number pdlang's
/// lexer read (its text is gone, so it is never used where hvcc reads the string).
#[derive(Clone, Debug)]
enum RawTok {
    S(String),
    N(f64),
}

/// Python's `float(s)` on a symbol token: `Err(true)` = certainly a ValueError (hvcc's except
/// path); `Err(false)` = a spelling Python may accept (`inf`, `nan`, `1_0`, ...) that pdlang's
/// lexer kept as a symbol: refused, not guessed.
fn py_float_sym(s: &str) -> Result<f64, bool> {
    let t = s.trim().to_ascii_lowercase();
    let u = t.trim_start_matches(['+', '-']);
    // Python reads `inf` / `infinity` / `nan` (any case, signed) and digits with `_` separators.
    let maybe = matches!(u, "inf" | "infinity" | "nan")
        || (t.contains(|c: char| c.is_ascii_digit()) && t.replace('_', "").parse::<f64>().is_ok());
    Err(!maybe)
}

/// Why [`extern_decl`] refuses a min / max / default word that Python's `float()` may read as a number (`inf`, `nan`,
/// `1_0`): hvcc's reading of it is not reproduced.
const PARAM_PY_FLOAT_WHY: &str = "(Python's float() may read it as a number)";

/// [`PARAM_PY_FLOAT_WHY`] in libpd / pdlang mode: Pd's `receive` / `send` (`src/x_connective.c`) reads only its
/// first creation arg, the name, so vanilla Pd makes a plain receive / send of such a box.
pub(crate) const PARAM_PY_FLOAT_PD_WHY: &str =
    "is not a number in vanilla Pd, whose `r` / `s` reads only its \
     first arg, the name, and ignores the args after it (a plain receive / send in Pd)";

/// What vanilla Pd does with an extern declaration's extra arguments (`[r foo @hv_param ...]`): `receive_new` /
/// `send_new` read the name only (src/x_connective.c).
const PD_PLAIN_EXTERN: &str =
    "in Pd the box is a plain `receive` / `send` that ignores its further arguments";

/// The reason of an [`extern_decl`] refusal: hvcc mode's `hv`, or in the pd modes (`pd`) the pdlang rule `rule`
/// and what vanilla Pd does with the box.
fn extern_why(pd: bool, hv: &str, rule: &str) -> String {
    if pd {
        format!("{}; {}", rule, PD_PLAIN_EXTERN)
    } else {
        hv.to_string()
    }
}

/// [`extern_why`] of a host parameter attribute given two values.
fn set_order_why(pd: bool) -> String {
    extern_why(
        pd,
        "hvcc's result depends on Python's set iteration order",
        "pdlang does not choose between two values given for one host parameter attribute",
    )
}

fn ext_err<T: From<Diag>>(n: &Node, why: &str) -> T {
    T::from(
        cerr::<Diag>(n, &format!("{}: {}", PARAM_SHAPE_REFUSAL, why))
            .code(Code::HostParameter)
            .id("PARAM_SHAPE_REFUSAL"),
    )
}

/// hvcc's `[A-Za-z0-9_]` rule for an extern name (`re.search(r"\W", name)`
/// is an ERROR; Python's `\w` also takes non-ASCII letters, which pdlang refuses).
fn extern_name_ok(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// pd2hv's extern declaration of a control `r` / `receive` / `s` / `send`. `Ok(None)`: not an extern (a plain
/// bus, or a shape the bus code refuses). `Ok(Some((kind, attrs)))`: exactly the extern / attributes pd2hv records. `Err`: a
/// shape hvcc REJECTS (its error, `HVCC_REJECTS`) or one pdlang does not reproduce (the cause
/// named, `PARAM_SHAPE_REFUSAL`). Every mode reads it so. The refusal is in hvcc mode's words: a caller that returns
/// it calls [`extern_decl_in`].
pub(crate) fn extern_decl(n: &Node) -> Result<Option<(ExternKind, ExternAttrs)>, Diag> {
    extern_decl_in(n, false)
}

/// [`extern_decl`], its refusal in the pd modes' words when `pd`.
pub(crate) fn extern_decl_in(
    n: &Node,
    pd: bool,
) -> Result<Option<(ExternKind, ExternAttrs)>, Diag> {
    let py_why = if pd {
        PARAM_PY_FLOAT_PD_WHY
    } else {
        PARAM_PY_FLOAT_WHY
    };
    let recv = is_recv_obj(n);
    if !(recv || is_send_obj(n)) || n.args.len() < 2 {
        return Ok(None);
    }
    let sym = |i: usize| match n.args.get(i) {
        Some(Arg::Sym(s)) => Some(s.as_str()),
        _ => None,
    };
    let tag = match sym(1) {
        Some("@hv_param") => Some(ExternKind::Param),
        Some("@hv_event") => Some(ExternKind::Event),
        _ => None,
    };
    let has = |k: &str| n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == k));
    // `'@raw' in self.obj_args or '@owl' in self.obj_args` (whole elements).
    let has_raw = has("@raw") || has("@owl");
    if tag.is_none() && !has_raw {
        return Ok(None);
    }
    match n.args.first() {
        Some(Arg::Sym(s)) if plain_symbol(s) => {}
        Some(Arg::Sym(_)) => {
            return Err(ext_err(n, "a `$`, backslash or quote in the name"));
        }
        _ if pd => {
            return Err(ext_err(
                n,
                &format!("a numeric name ({})", super::msg::PD_NUMERIC_BUS_WHY),
            ))
        }
        _ => return Err(ext_err(n, "a numeric extern name (hvcc prefixes `_`)")),
    };
    if recv && tag.is_none() {
        // `int(self.obj_args[1])` would set a receiver PRIORITY: not with an extern.
        if let Some(Arg::Num(_)) = n.args.get(1) {
            return Err(ext_err(n, "a receiver priority beside `@raw` / `@owl`"));
        }
    }
    let mut kind = tag;
    let mut at = ExternAttrs::default();
    if kind == Some(ExternKind::Param) {
        // Defaults, then args[2], [3], [4] as float and [5] as str, in order; a
        // non-number is hvcc's WARNING (the values read so far stay), a missing arg ends it.
        at = ExternAttrs {
            min: Some(0.0),
            max: Some(1.0),
            default: Some(0.5),
            typ: Some("float".into()),
            ..ExternAttrs::default()
        };
        for (i, slot) in [2usize, 3, 4].into_iter().enumerate() {
            let v = match n.args.get(slot) {
                None => break,
                Some(Arg::Num(v)) => *v,
                Some(Arg::Sym(s)) => match py_float_sym(s) {
                    Ok(v) => v,
                    Err(true) => {
                        return Err(ext_err(
                            n,
                            &format!(
                                "a non-numeric min / max / default `{}` ({})",
                                s,
                                extern_why(
                                    pd,
                                    "hvcc warns \"must be numbers\" and keeps the values read so \
                                     far; hvcc accepts it",
                                    "pdlang reads a host parameter's min / max / default as \
                                     numbers only"
                                )
                            ),
                        ))
                    }
                    Err(false) => return Err(ext_err(n, &format!("`{}` {}", s, py_why))),
                },
            };
            match i {
                0 => at.min = Some(v),
                1 => at.max = Some(v),
                _ => at.default = Some(v),
            }
        }
        match n.args.get(5) {
            None => {}
            Some(Arg::Sym(s)) => at.typ = Some(s.clone()),
            Some(_) => {
                return Err(ext_err(
                    n,
                    &format!(
                        "a numeric parameter type ({})",
                        extern_why(
                            pd,
                            "hvcc keeps the token's text",
                            "pdlang's host parameter type is a symbol"
                        )
                    ),
                ))
            }
        }
        let (mn, mx, d) = (at.min.unwrap(), at.max.unwrap(), at.default.unwrap());
        let what = if recv { "Receiver" } else { "Send" };
        // Python's `not (a <= b)` (true for a NaN, too).
        let le = |a: f64, b: f64| {
            matches!(
                a.partial_cmp(&b),
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
            )
        };
        if !le(mn, d) {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "default parameter value is less than the minimum ({} < {}; \"{} will not be \
                     exported\", an ERROR): {}",
                    d, mn, what, HVCC_REJECTS
                ),
            )
            .code(Code::HostParameter));
        }
        if !le(d, mx) {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "default parameter value is greater than the maximum ({} > {}; \"{} will not \
                     be exported\", an ERROR): {}",
                    d, mx, what, HVCC_REJECTS
                ),
            )
            .code(Code::HostParameter));
        }
    }
    if has_raw {
        let raw = parse_pd_raw_args(n, pd)?;
        // `self.__attributes.update(pd_raw_args)`; extern forced to "param".
        at.min = raw.min;
        at.max = raw.max;
        at.default = raw.default;
        at.raw = raw.raw;
        kind = Some(ExternKind::Param);
    }
    for v in [at.min, at.max, at.default].into_iter().flatten() {
        if !v.is_finite() {
            return Err(ext_err(
                n,
                &format!(
                    "a non-finite min / max / default `{}` ({})",
                    v,
                    extern_why(
                        pd,
                        &format!(
                            "hvcc's generated C writes it as `{}f`, which is not a C float literal",
                            v
                        ),
                        "pdlang's host parameter table holds finite numbers only"
                    )
                ),
            ));
        }
    }
    Ok(kind.map(|k| (k, at)))
}

/// pd2hv's `parse_pd_raw_args` on `n`'s args. Its keys are walked in a Python
/// SET's order (the string-hash order of the process), so every case whose result depends on
/// that order is refused; the rest is the dict hvcc builds, error for error. A refusal is in the pd modes' words
/// when `pd`.
fn parse_pd_raw_args(n: &Node, pd: bool) -> Result<ExternAttrs, Diag> {
    let py_why = if pd {
        PARAM_PY_FLOAT_PD_WHY
    } else {
        PARAM_PY_FLOAT_WHY
    };
    // replace_owl: every token's substring "owl" -> "raw" (also inside a value).
    let toks: Vec<RawTok> = n
        .args
        .iter()
        .map(|a| match a {
            Arg::Sym(s) => RawTok::S(s.replace("owl", "raw")),
            Arg::Num(v) => RawTok::N(*v),
        })
        .collect();
    let idx = |k: &str| {
        toks.iter()
            .position(|t| matches!(t, RawTok::S(s) if s == k))
    };
    let rej = |m: String| {
        cerr(
            n,
            &format!("{} (a PdRawException, an ERROR): {}", m, HVCC_REJECTS),
        )
    };
    let num = |t: Option<&RawTok>| -> Result<Option<f64>, Diag> {
        match t {
            None => Ok(None),
            Some(RawTok::N(v)) => Ok(Some(*v)),
            Some(RawTok::S(s)) => match py_float_sym(s) {
                Ok(v) => Ok(Some(v)),
                Err(true) => Ok(None),
                Err(false) => Err(ext_err(n, &format!("`{}` {}", s, py_why))),
            },
        }
    };
    let mut at = ExternAttrs {
        min: Some(0.0),
        max: Some(1.0),
        ..ExternAttrs::default()
    };
    // '@raw' / '@raw_param': raw = the next token.
    let mut raw_vals: Vec<String> = Vec::new();
    for key in ["@raw", "@raw_param"] {
        if let Some(i) = idx(key) {
            match toks.get(i + 1) {
                None => {
                    return Err(rej(format!(
                        "`{}` annotation missing assigned parameter",
                        key
                    )))
                }
                Some(RawTok::S(s)) => raw_vals.push(s.clone()),
                Some(RawTok::N(_)) => {
                    return Err(ext_err(
                        n,
                        &format!(
                            "a numeric `@raw` / `@owl` value ({})",
                            extern_why(
                                pd,
                                "hvcc keeps the token's text",
                                "pdlang's `@raw` / `@owl` value is the parameter's name, a symbol"
                            )
                        ),
                    ))
                }
            }
        }
    }
    if raw_vals.len() == 2 && raw_vals[0] != raw_vals[1] {
        return Err(ext_err(
            n,
            &format!(
                "both `@raw` and `@raw_param` with different values ({})",
                set_order_why(pd)
            ),
        ));
    }
    at.raw = raw_vals.first().cloned();
    // '@raw' then tries min / max / default = float of the 3 tokens after its value; the
    // first IndexError / ValueError keeps the defaults for the rest.
    let mut from_raw: Vec<(&str, f64)> = Vec::new();
    if let Some(i) = idx("@raw") {
        for (k, key) in ["min", "max", "default"].into_iter().enumerate() {
            match num(toks.get(i + 2 + k))? {
                Some(v) => from_raw.push((key, v)),
                None => break,
            }
        }
    }
    // '@raw_min' / '@raw_max' / '@raw_default': float of the next token, else an ERROR.
    let mut from_key: Vec<(&str, f64)> = Vec::new();
    for key in ["min", "max", "default"] {
        let tag = format!("@raw_{}", key);
        if let Some(i) = idx(&tag) {
            match toks.get(i + 1) {
                None => {
                    return Err(rej(format!("`{}` annotation is missing its value", tag))
                        .code(Code::BadArgument));
                }
                t => match num(t)? {
                    Some(v) => from_key.push((key, v)),
                    None => {
                        let s = match t {
                            Some(RawTok::S(s)) => s.clone(),
                            _ => String::new(),
                        };
                        return Err(rej(format!(
                            "`{}` annotation value `{}` is not numeric",
                            tag, s
                        )));
                    }
                },
            }
        }
    }
    for (k, v) in &from_raw {
        if let Some((_, w)) = from_key.iter().find(|(kk, _)| kk == k) {
            if v.to_bits() != w.to_bits() {
                return Err(ext_err(
                    n,
                    &format!(
                        "`{}` set both by `@raw`'s numbers and by `@raw_{}` ({})",
                        k,
                        k,
                        set_order_why(pd)
                    ),
                ));
            }
        }
    }
    for (k, v) in from_raw.iter().chain(from_key.iter()) {
        match *k {
            "min" => at.min = Some(*v),
            "max" => at.max = Some(*v),
            _ => at.default = Some(*v),
        }
    }
    if at.default.is_none() {
        // `(attrdict["max"] - attrdict["min"]) / 2.0` -- NOT the midpoint.
        at.default = Some((at.max.unwrap() - at.min.unwrap()) / 2.0);
    }
    Ok(at)
}

/// hvcc's code key of an extern name (a leading `_` before a digit).
fn extern_key(name: &str) -> String {
    if name.as_bytes().first().is_some_and(|b| b.is_ascii_digit()) {
        format!("_{}", name)
    } else {
        name.to_string()
    }
}

/// The host parameters of `patch` (its extern receives and sends; the MIDI output
/// abstractions' `s __hv_<x>out @hv_param` belong to the MIDI path and are not listed, as hvcc filters them
/// from its out parameters). `Ok(None)`: no extern at all. Grouping: every receive
/// of a name is one receiver whose extern is the group's one non-None kind (two kinds: hvcc's
/// ERROR) and whose attributes are its first non-empty dict (another, different, non-empty one:
/// hvcc's ERROR). Sends of one name must agree too (hvcc keeps one of them in its metadata;
/// pdlang does not model which). Returns (descriptor, in-receiver names + kinds, extern
/// send nodes + hash). Each declaration is hvcc's reading ([`extern_decl`]).
#[allow(clippy::type_complexity)]
pub fn host_params(
    patch: &Patch,
) -> Result<
    Option<(
        Vec<HostParam>,
        Vec<(String, ExternKind)>,
        HashMap<usize, u32>,
    )>,
    Diag,
> {
    let mut recv: Vec<(String, Option<(ExternKind, ExternAttrs)>, &Node)> = Vec::new();
    let mut send: Vec<(String, (ExternKind, ExternAttrs), &Node)> = Vec::new();
    // Names + kinds of EVERY extern receive (connected or not): each is a host receiver, so the queue
    // accepts it (an unconnected one dispatches to nothing, as hvcc drops a message to it).
    let mut all_recv: BTreeMap<String, ExternKind> = BTreeMap::new();
    let mut send_hash: HashMap<usize, u32> = HashMap::new();
    let mut any = false;
    // hvcc REMOVES a receive whose outlet has no connection and a send whose inlet has none
    // (HLangReceive / HLangSend.reduce, connection format `_`, a warning; quote) before
    // grouping, the name rule and the metadata, so only connected externs count there.
    let has_out = |n: &Node| patch.edges.iter().any(|e| e.src_node == n.index);
    let has_in = |n: &Node| patch.edges.iter().any(|e| e.dst_node == n.index);
    for n in &patch.nodes {
        if !(is_recv_obj(n) || is_send_obj(n)) {
            continue;
        }
        if is_send_obj(n) && host_send_of(n).is_some() {
            continue; // the MIDI output sends
        }
        let d = extern_decl_in(
            n,
            patch.compat.rules().refusal_text() == RefusalText::PdMode,
        )?;
        let Some(Arg::Sym(nm)) = n.args.first() else {
            continue;
        };
        if let Some((k, _)) = &d {
            any = true;
            if is_recv_obj(n) {
                all_recv.entry(nm.clone()).or_insert(*k);
            } else {
                send_hash.insert(n.index.untyped(), hv_hash_str(nm));
            }
            let live = if is_recv_obj(n) {
                has_out(n)
            } else {
                has_in(n)
            };
            if live && !extern_name_ok(nm) {
                return Err(cerr::<Diag>(
                    n,
                    &format!(
                        "parameter and event names may only contain alphanumeric characters or \
                         underscore: `{}`: {}",
                        nm, HVCC_REJECTS
                    ),
                )
                .code(Code::HostParameter));
            }
        }
        if is_recv_obj(n) {
            if has_out(n) {
                recv.push((nm.clone(), d, n));
            }
        } else if let Some(d) = d {
            if has_in(n) {
                send.push((nm.clone(), d, n));
            }
        }
    }
    if !any {
        return Ok(None);
    }
    let mut groups: BTreeMap<String, Vec<(Option<(ExternKind, ExternAttrs)>, &Node)>> =
        BTreeMap::new();
    for (nm, d, n) in recv {
        groups.entry(nm).or_default().push((d, n));
    }
    let mut ins: Vec<(String, String, ExternKind, ExternAttrs)> = Vec::new();
    for (nm, g) in &groups {
        let kinds: BTreeSet<u8> = g
            .iter()
            .filter_map(|(d, _)| d.as_ref().map(|(k, _)| *k as u8))
            .collect();
        if kinds.is_empty() {
            continue;
        }
        if kinds.len() > 1 {
            return Err(cerr::<Diag>(
                g[0].1,
                &format!(
                    "parameter `{}` has conflicting extern types (param != event): {}",
                    nm, HVCC_REJECTS
                ),
            )
            .code(Code::HostParameter));
        }
        let kind = g
            .iter()
            .find_map(|(d, _)| d.as_ref().map(|(k, _)| *k))
            .unwrap();
        let attrs: Vec<(&ExternAttrs, &Node)> = g
            .iter()
            .filter_map(|(d, n)| d.as_ref().map(|(_, a)| (a, *n)))
            .filter(|(a, _)| !a.is_empty())
            .collect();
        if let Some((a0, _)) = attrs.first() {
            if let Some((_, n)) = attrs.iter().find(|(a, _)| a != a0) {
                return Err(cerr::<Diag>(
                    n,
                    &format!(
                        "conflicting min/max/default values for parameter `{}`: {}",
                        nm, HVCC_REJECTS
                    ),
                )
                .code(Code::HostParameter));
            }
        }
        let a = attrs.first().map(|(a, _)| (*a).clone()).unwrap_or_default();
        ins.push((extern_key(nm), nm.clone(), kind, a));
    }
    // hvcc sorts by the code KEY (`_` before a leading digit), not the name.
    ins.sort_by(|a, b| a.0.cmp(&b.0));
    let mut outs: BTreeMap<(u8, String), (String, ExternAttrs)> = BTreeMap::new();
    for (nm, (k, a), n) in &send {
        let key = (*k as u8, extern_key(nm));
        if let Some((_, a0)) = outs.get(&key) {
            if a0 != a {
                let why = match patch.compat.rules().refusal_text() {
                    RefusalText::Hvcc => {
                        "hvcc's metadata keeps one of them; pdlang does not model which"
                    }
                    RefusalText::PdMode => {
                        "pdlang's host parameter table holds one entry per send name; in Pd both boxes are \
                         plain `send`s to that name"
                    }
                };
                return Err(ext_err(
                    n,
                    &format!(
                        "two extern sends `{}` with different attributes ({})",
                        nm, why
                    ),
                ));
            }
        }
        if outs
            .keys()
            .any(|(kk, s)| *kk != *k as u8 && *s == extern_key(nm))
        {
            return Err(ext_err(
                n,
                &format!("extern sends `{}` of both kinds (param and event)", nm),
            ));
        }
        outs.insert(key, (nm.clone(), a.clone()));
    }
    // for every list (the in-parameter / in-event pair of the receives is checked first, with
    // its own text, by check_hvcc_rejects; `@raw` / `@owl` receives and the sends here).
    // Each list's code: an output list's text names no rule.
    let lists: [(&str, Option<Code>, Vec<String>); 4] = [
        (
            "input parameter",
            Some(Code::HostParameter),
            ins.iter()
                .filter(|x| x.2 == ExternKind::Param)
                .map(|x| x.0.clone())
                .collect(),
        ),
        (
            "input event",
            Some(Code::HostParameter),
            ins.iter()
                .filter(|x| x.2 == ExternKind::Event)
                .map(|x| x.0.clone())
                .collect(),
        ),
        (
            "output parameter",
            None,
            outs.keys()
                .filter(|k| k.0 == 0)
                .map(|k| k.1.clone())
                .collect(),
        ),
        (
            "output event",
            None,
            outs.keys()
                .filter(|k| k.0 == 1)
                .map(|k| k.1.clone())
                .collect(),
        ),
    ];
    for (kind, code, keys) in &lists {
        for i in 0..keys.len() {
            for j in i + 1..keys.len() {
                if keys[i].to_uppercase() == keys[j].to_uppercase() {
                    let d = diag!(
                        "control: conflicting {} names `{}` and `{}` (extern names become \
                         capitalised enums; capital letters may not be the only difference): {}",
                        kind,
                        keys[i],
                        keys[j],
                        HVCC_REJECTS
                    );
                    return Err(match code {
                        Some(c) => d.code(*c),
                        None => d,
                    });
                }
            }
        }
    }
    let f = |v: Option<f64>| v.map(c_float_literal).unwrap_or(0.0);
    let mut desc = Vec::new();
    // GetParameterInfo = the extern receivers in key order (params and events together).
    for (_, nm, k, a) in &ins {
        let ev = *k == ExternKind::Event;
        desc.push(HostParam {
            name: nm.clone(),
            hash: hv_hash_str(nm),
            ptype: if ev { 2 } else { 0 },
            min: if ev { 0.0 } else { f(a.min) },
            max: if ev { 0.0 } else { f(a.max) },
            def: if ev { 0.0 } else { f(a.default) },
            raw: a.raw.clone().unwrap_or_default(),
            vtype: a.typ.clone().unwrap_or_default(),
        });
    }
    // Then the out parameters, then the out events, each in key order.
    for ((k, _), (nm, a)) in &outs {
        let ev = *k == 1;
        desc.push(HostParam {
            name: nm.clone(),
            hash: hv_hash_str(nm),
            ptype: if ev { 3 } else { 1 },
            min: if ev { 0.0 } else { f(a.min) },
            max: if ev { 0.0 } else { f(a.max) },
            def: if ev { 0.0 } else { f(a.default) },
            raw: a.raw.clone().unwrap_or_default(),
            vtype: a.typ.clone().unwrap_or_default(),
        });
    }
    // The host receivers: every extern receive name; a name a CONNECTED group declares takes that
    // group's kind (an `@hv_event` group also takes a host bang).
    let mut names: Vec<(String, ExternKind)> = all_recv.into_iter().collect();
    for (nm, k) in names.iter_mut() {
        if let Some(x) = ins.iter().find(|x| &x.1 == nm) {
            *k = x.2;
        }
    }
    Ok(Some((desc, names, send_hash)))
}

/// The descriptor as text, one line per entry, in the format the parameter oracle's
/// drivers print from `pdlang_param_info` / hvcc's `hv_getParameterInfo` + metadata
/// (harness/param_vectors.py): `param <i> <name> hash=0x%08X type=%d min=0x%08X max=0x%08X
/// def=0x%08X raw=<raw> vtype=<type>`, floats as IEEE-754 bits (an exact comparison).
pub fn param_info_lines(desc: &[HostParam]) -> Vec<String> {
    desc.iter()
        .enumerate()
        .map(|(i, p)| {
            format!(
                "param {} {} hash=0x{:08X} type={} min=0x{:08X} max=0x{:08X} def=0x{:08X} raw={} \
                 vtype={}",
                i,
                p.name,
                p.hash,
                p.ptype,
                p.min.to_bits(),
                p.max.to_bits(),
                p.def.to_bits(),
                p.raw,
                p.vtype
            )
        })
        .collect()
}

/// Does `patch` hold an extern receive / send of the parameter path, or a send to a `--host-send` name (a
/// host output as an extern send is)?
pub fn has_host_param(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| {
        (is_recv_obj(n) || (is_send_obj(n) && host_send_of(n).is_none()))
            && !matches!(extern_decl(n), Ok(None))
    }) || !super::named_host_sends(patch).is_empty()
}

/// The receive / send name of a bus node, extern or not (an extern's name is its first
/// arg; every other node keeps `bus_name`'s rules). The refusal is in hvcc mode's words: a caller that returns it
/// calls [`qbus_name_in`].
pub(super) fn qbus_name(n: &Node) -> Result<String, Diag> {
    qbus_name_in(n, false)
}

/// [`qbus_name`], its refusal in the pd modes' words when `pd`.
pub(super) fn qbus_name_in(n: &Node, pd: bool) -> Result<String, Diag> {
    match extern_decl_in(n, pd) {
        Ok(Some(_)) => match n.args.first() {
            Some(Arg::Sym(s)) => Ok(s.clone()),
            _ => bus_name_in(n, pd),
        },
        Err(e) => Err(e),
        Ok(None) => bus_name_in(n, pd),
    }
}

/// The abstraction text a MIDI object expands to on the run-time queue: hvcc's libs/pd text, except that the pd modes
/// (`pd`) take the MIDI outputs' own texts, which truncate and clamp each value as Pd does (`PD_LIB_NOTEOUT` ...).
pub(super) fn midi_lib(name: &str, pd: bool) -> Option<&'static str> {
    if pd {
        match name {
            "midiout" => return Some(PD_LIB_MIDIOUT),
            "noteout" => return Some(PD_LIB_NOTEOUT),
            "ctlout" => return Some(PD_LIB_CTLOUT),
            "bendout" => return Some(PD_LIB_BENDOUT),
            "pgmout" => return Some(PD_LIB_PGMOUT),
            "touchout" => return Some(PD_LIB_TOUCHOUT),
            "polytouchout" => return Some(PD_LIB_POLYTOUCHOUT),
            _ => {}
        }
    }
    Some(match name {
        "notein" => LIB_NOTEIN,
        "ctlin" => LIB_CTLIN,
        "bendin" => LIB_BENDIN,
        "pgmin" => LIB_PGMIN,
        "touchin" => LIB_TOUCHIN,
        "polytouchin" => LIB_POLYTOUCHIN,
        "midiin" => LIB_MIDIIN,
        "midirealtimein" => LIB_MIDIREALTIMEIN,
        // The MIDI output objects (and `midiout`).
        "midiout" => LIB_MIDIOUT,
        "noteout" => LIB_NOTEOUT,
        "ctlout" => LIB_CTLOUT,
        "bendout" => LIB_BENDOUT,
        "pgmout" => LIB_PGMOUT,
        "touchout" => LIB_TOUCHOUT,
        "polytouchout" => LIB_POLYTOUCHOUT,
        _ => return None,
    })
}

/// A patch with a MIDI input object goes to the run-time queue path; only when no edge
/// joins a signal object and a control object (the queue is control-only).
pub(super) fn midi_decoupled(patch: &Patch) -> bool {
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => is_signal_obj(s) == is_signal_obj(d),
            _ => false,
        })
}

/// A run-time message into the PHASE inlet of a queue-driven `osc~` that has no phase cells
/// (sPhasor_k_onMessage inlet 1). An osc~ with a phase edge has them, and its phase
/// messages are lowered (`QStmt::HvPhase`); this one is not (hvcc accepts it).
pub(crate) const QUEUE_OSC_PHASE_REFUSAL: &str =
    "a run-time message into the phase inlet of `osc~` is not \
     lowered (the run-time control queue drives an osc~'s frequency inlet only; hvcc accepts it)";

/// Rule C: a queue-lowered `snapshot~` in a patch that also has an `env~` (their joint signal
/// order on the queue is not modelled).
pub(crate) const QUEUE_SNAP_ENV_REFUSAL: &str = "a run-time-queue `snapshot~` in a patch that also has an `env~` is not \
     lowered (their joint hvcc signal order on the run-time queue is not modelled; hvcc accepts it)";

/// hvcc REJECTS a signal binop inlet fed by both a signal and a control connection
/// (HLangBinop.reduce: "A binary operator cannot have both a signal and control
/// connection to the same inlet").
pub(crate) const MIXED_INLET_REFUSAL: &str = "a signal binop inlet has both a signal and a control connection \
     (hvcc rejects it: \"A binary operator cannot have both a signal and control connection to the same inlet\")";
/// [`MIXED_INLET_REFUSAL`] in libpd / pdlang mode: Pd keeps a float sent to a signal inlet as that inlet's scalar
/// (`src/m_obj.c` `inlet_float`), which the DSP graph reads only for an inlet no signal is connected to
/// (`src/d_ugen.c`), so the float has no effect while the signal is connected.
pub(crate) const MIXED_INLET_REFUSAL_PD: &str = "a signal binop inlet has both a signal and a control \
     connection: vanilla Pd keeps the control value as the inlet's scalar, which it reads only while no signal is \
     connected, so the value has no effect here; pdlang does not build such an inlet in libpd / pdlang mode";

/// Does inlet `inlet` of `n`, a VANILLA signal binop or a cyclone comparison, have both a signal and a control
/// edge (hvcc rejects it, [`MIXED_INLET_REFUSAL`])? False for any other node.
pub(super) fn binop_inlet_is_mixed(p: &Patch, n: &Node, inlet: InletIdx) -> bool {
    if n.kind != NodeKind::Object
        || !(VANILLA_SIG_BINOPS.contains(&n.name.as_str())
            || crate::cyclone_classes::is_cyclone_comparison(&n.name))
    {
        return false;
    }
    let is_sig = |i: usize| {
        p.node(NodeId::from_untyped(i))
            .map(|x| is_signal_obj(x) && !super::desugar::ctl_outlet_class(p, x))
            .unwrap_or(false)
    };
    let ins: Vec<&Edge> = p
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
        .collect();
    ins.iter().any(|e| is_sig(e.src_node.untyped()))
        && ins.iter().any(|e| !is_sig(e.src_node.untyped()))
}

/// The first (node order) VANILLA signal binop with an inlet fed by a signal AND a control edge.
pub(super) fn mixed_binop_inlet(p: &Patch) -> Option<&Node> {
    let is_sig = |i: usize| {
        p.node(NodeId::from_untyped(i))
            .map(|n| is_signal_obj(n) && !super::desugar::ctl_outlet_class(p, n))
            .unwrap_or(false)
    };
    p.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && VANILLA_SIG_BINOPS.contains(&n.name.as_str())
            && (0..2).any(|inlet| {
                let ins: Vec<&Edge> = p
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(inlet))
                    .collect();
                ins.iter().any(|e| is_sig(e.src_node.untyped()))
                    && ins.iter().any(|e| !is_sig(e.src_node.untyped()))
            })
    })
}

/// pdlang's front end reads a `pd` sub-patch FLAT when the file's `~` objects are all in the root
/// canvas (docs/DESIGN-parser.md 2.6, the flat parse; pdtree.rs `legacy::nested`): the sub-patch's objects take root node
/// numbers and its `#X connect` lines are read as root connections. A mixed inlet found in such a graph can come from those
/// misread lines (FmPerc `fmperc.pd` and Kick_Drum `Kick.pd`: hvcc, which numbers each canvas on its own, BC10 BC13, sees no mixed
/// inlet and compiles both, logs/shapes99b_*.txt), so [`MIXED_INLET_REFUSAL`]'s claim "hvcc rejects it" is not made for them.
pub(crate) const FLAT_SUBPATCH_REFUSAL: &str = "the patch has a `pd` sub-patch that pdlang's front end reads flat (a file whose `~` \
     objects are all in the root canvas), so the sub-patch's objects take root node numbers and its \
     connections are read as root connections; the signal / control mix found at this inlet may be that misreading (hvcc reads \
     each canvas on its own and is not shown to reject the patch), and the patch is not lowered";

/// An input of the inlet is a `pd @hv_obj <type>` box. pd2hv turns the box into a Heavy object of
/// `<type>` (an hvcc IR object) and types a connection by the SOURCE outlet's descriptor (BC06 BC08: `__rpole~f` has a
/// signal outlet, BC09). pdlang keeps no type for the box (a Placeholder `restore`) and counts it as a control source, so the
/// mix it reports is not hvcc's rule (Dustbowl `Dustbowl13.pd`: all three inputs of its `+~` are signals). The loader refuses
/// such a box at the box first (`pdtree::hv_ir_box`, every mode), so a compile never reaches this text; it stays for a patch
/// read by `parse_patch_file` alone, which skips the loader's checks.
pub(crate) const IR_BOX_REFUSAL: &str = "an input of this signal binop is a `pd @hv_obj <type>` box, an hvcc IR object that pdlang \
     does not lower and keeps no type for (hvcc types the connection from the IR descriptor of <type>, so this is not hvcc's \
     mixed-inlet rule); node";

/// The first object left in the graph by a flat-parsed sub-patch: a control `inlet` / `outlet` (a flattened sub-patch has
/// its lets spliced away, so one that is still a node means the sub-patch was read flat).
pub(super) fn flat_subpatch_let(p: &Patch) -> Option<&Node> {
    p.nodes
        .iter()
        .find(|n| n.kind == NodeKind::Object && matches!(n.name.as_str(), "inlet" | "outlet"))
}

/// The diagnostic for a signal binop `n` that pdlang's reading shows with a signal and a non-signal connection on one
/// inlet. The gate that refuses the patch is unchanged ([`mixed_binop_inlet`], [`binop_inlet_is_mixed`]); only the CLAIM is
/// narrowed to what is true: hvcc's rejection (`MIXED_INLET_REFUSAL`) only where the graph pdlang read is the patch's own and
/// every source has a type. A flat-parsed sub-patch ([`FLAT_SUBPATCH_REFUSAL`]) is named first, then a `pd @hv_obj` box source
/// ([`IR_BOX_REFUSAL`]). In libpd / pdlang mode the last text states Pd's outcome instead ([`MIXED_INLET_REFUSAL_PD`]).
pub(super) fn binop_mix_refusal(p: &Patch, n: &Node) -> Diag {
    if let Some(l) = flat_subpatch_let(p) {
        return cerr(
            n,
            &format!(
                "{} (the sub-patch's `{}` object, node {}, is still in the root graph)",
                FLAT_SUBPATCH_REFUSAL, l.name, l.index
            ),
        );
    }
    let ir = p
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index)
        .filter_map(|e| p.node(e.src_node))
        .find(|s| s.kind == NodeKind::Placeholder && s.name == "restore");
    if let Some(r) = ir {
        return cerr(n, &format!("{} {}", IR_BOX_REFUSAL, r.index));
    }
    if p.compat.rules().refusal_text() == RefusalText::PdMode {
        return cerr::<Diag>(n, MIXED_INLET_REFUSAL_PD).code(Code::MixedInlet);
    }
    cerr::<Diag>(n, MIXED_INLET_REFUSAL).code(Code::MixedInlet)
}

/// Is `n` a signal object the run-time queue writes: a `sig~` (incl. pd2hv's inserted
/// binop var) with a CONTROL edge into inlet 0 and no signal edge, or an `osc~` with a control
/// edge into inlet 0 or 1 and NO signal on its frequency inlet 0 (its inner phasor is `__phasor_k~f`)?
pub(super) fn q_sig_target(p: &Patch, n: &Node) -> bool {
    q_sig_target_c62(p, n)
        || q_line_target(p, n)
        || super::vline::q_vline_target(p, n)
        || q_bp_target(p, n)
        || q_phasor_target(p, n)
        || q_lop_target(p, n)
        || q_osc_phase_target(p, n)
        || q_phasor_phase_target(p, n)
        || q_vcf_target(p, n)
        || q_biquad_target(p, n)
}

/// A `vcf~` whose q inlet 2 has at least one edge, every one from a
/// CONTROL object, and every edge into its signal inlets 0 / 1 from a SIGNAL object (nothing into another inlet):
/// the queue runs libs/pd vcf~.pd's q chain (`[f $1]` -> `[moses 1e-05]` -> invq / ampcorrect / min~ right) on each
/// q message ([`vcf_q_values`] at run time).
pub(super) fn q_vcf_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "vcf~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == InletIdx::new(2))
        && ins.iter().all(|e| match e.dst_inlet.index() {
            0 | 1 => is_sig(e),
            2 => !is_sig(e),
            _ => false,
        })
}

/// libs/pd vcf~.pd's q chain folded for a q value, cBinop
/// f32 ops in hvcc's order: `[moses 1e-05]` right (q >= 1e-05f): min~ right = q, invq = 1 / q, ampcorrect = 2 -
/// 2 / (q + 2); left (q < 1e-05f, or NaN: `>=` is false): min~ right = -1, invq = -1, ampcorrect = 2 - 2 / (0 + 2)
/// = 1 (msg 0 -> `+ 2` -> msg `2 $1` -> `/` -> msg `2 $1` -> `-`). Returns [min~ right, invq, ampcorrect].
pub fn vcf_q_values(q: f32) -> [f32; 3] {
    let thr = c_float_literal(1e-05);
    if rt_binop(BinOp::Gte, q, thr) != 0.0 {
        let invq = rt_binop(BinOp::Div, 1.0, q);
        let s = rt_binop(BinOp::Add, q, 2.0);
        let d = rt_binop(BinOp::Div, 2.0, s);
        [q, invq, rt_binop(BinOp::Sub, 2.0, d)]
    } else {
        let s = rt_binop(BinOp::Add, 0.0, 2.0);
        let d = rt_binop(BinOp::Div, 2.0, s);
        [-1.0, -1.0, rt_binop(BinOp::Sub, 2.0, d)]
    }
}

/// Pd 0.56-5's `sigbiquad_list` (libpd.a d_filter.o,
/// RESULTS.md section 1) on `[fb1 fb2 ff1 ff2 ff3]` (each `atom_getfloatarg`: a missing or symbol atom is 0), in f32:
/// `d = fb1 * fb1 + 4 * fb2`; stable when `d < 0` and `fb2 >= -1`, or (`d` not below 0) `fb1 <= 2`, `fb1 >= -2`, `fb1 + fb2 <= 1` and `fb1 - fb2 >= -1`; an unstable list sets ALL FIVE coefficients to 0.
/// Returns the stored `[fb1 fb2 ff1 ff2 ff3]`.
pub fn pd_biquad_list(v: [f32; 5]) -> [f32; 5] {
    if pd_biquad_stable(v[0], v[1]) {
        v
    } else {
        [0.0; 5]
    }
}

/// A `set` / `clear` message into a pd-mode `biquad~` (Pd's sigbiquad_set, which writes the
/// filter's two state words) is not built.
pub(crate) const PD_BIQUAD_SET_REFUSAL: &str =
    "a `set` / `clear` message into `biquad~` (Pd's sigbiquad_set, the \
     filter's state) is not supported in libpd / pdlang mode";

/// [`pd_biquad_list`]'s stability test, as libpd.a's `comiss` branches.
pub fn pd_biquad_stable(fb1: f32, fb2: f32) -> bool {
    let d = fb1 * fb1 + 4.0 * fb2;
    if d < 0.0 {
        fb2 >= -1.0
    } else {
        // libpd.a tests `!(fb1 > 2)`, true for a NaN fb1; `fb1 >= -2` is false for it, so `<=` is the same test.
        (-2.0..=2.0).contains(&fb1) && fb1 + fb2 <= 1.0 && fb1 - fb2 >= -1.0
    }
}

/// libpd / pdlang mode: a `biquad~` whose left inlet takes at least one CONTROL edge and at
/// least one SIGNAL edge, with nothing into another inlet: the queue runs Pd's `sigbiquad_list` on each list
/// ([`pd_biquad_list`]) into five coefficient cells the signal reads each sample. (A float there is Pd's input
/// scalar, unused while a signal is connected, so the queue ignores it.) hvcc mode: never.
pub(super) fn q_biquad_target(p: &Patch, n: &Node) -> bool {
    if p.compat.rules().route_rules() == RouteRules::Hvcc
        || n.kind != NodeKind::Object
        || n.name != "biquad~"
    {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().all(|e| e.dst_inlet == InletIdx::new(0))
        && ins.iter().any(|e| is_sig(e))
        && ins.iter().any(|e| !is_sig(e))
}

/// Rule D: a `lop~` / `hip~` whose cutoff inlet 1 has at least one
/// edge, every one from a CONTROL object, every edge into its signal inlet 0 from a SIGNAL object, and no edge into
/// any other inlet: the queue runs libs/pd lop~.pd / hip~.pd's coefficient chain on each cutoff message.
pub(super) fn q_lop_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "lop~" | "hip~") {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == InletIdx::new(1))
        && ins.iter().all(|e| match e.dst_inlet.index() {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// Rule E: an `osc~` with a SIGNAL frequency (every inlet-0 edge from a
/// signal object, at least one: HLangPhasor's `__phasor~f`) and at least one CONTROL edge into its phase inlet 1
/// (every inlet-1 edge from a control object): the queue sets the phase (sPhasor_onMessage inlet 1).
pub(super) fn q_osc_phase_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "osc~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == InletIdx::new(0))
        && ins.iter().any(|e| e.dst_inlet == InletIdx::new(1))
        && ins.iter().all(|e| match e.dst_inlet.index() {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// libpd / pdlang mode: a `phasor~` with a SIGNAL frequency (every inlet-0 edge from a signal object, at least one)
/// and at least one CONTROL edge into its phase inlet 1 (every inlet-1 edge from a control object): the queue sets
/// the phase as Pd's `phasor_ft1` does (`x_phase = f`, read by the next tick's `phasor_perform`). hvcc mode: never.
pub(super) fn q_phasor_phase_target(p: &Patch, n: &Node) -> bool {
    if p.compat.rules().route_rules() == RouteRules::Hvcc
        || n.kind != NodeKind::Object
        || n.name != "phasor~"
    {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    let is_msg = |e: &Edge| {
        p.node(e.src_node)
            .map(|s| s.kind == NodeKind::Placeholder && s.name == "msg")
            .unwrap_or(false)
    };
    ins.iter()
        .any(|e| e.dst_inlet == InletIdx::new(0) && is_sig(e))
        && ins.iter().any(|e| e.dst_inlet == InletIdx::new(1))
        && ins.iter().all(|e| match e.dst_inlet.index() {
            0 => is_sig(e) || is_msg(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// Rule E: an osc~ the queue drives that has a CONTROL edge into its phase inlet 1 (either
/// [`q_osc_phase_target`] or the k-rate frequency target with a phase edge). A
/// queue-driven `phasor~` ([`q_phasor_target`]) with a control edge into its phase inlet 1 is the same shape
/// (`sPhasor_k_onMessage` inlet 1 is `sPhasor_k_updatePhase`).
pub(super) fn q_has_phase_edge(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "osc~" | "phasor~")
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == InletIdx::new(1)
                && !p.node(e.src_node).map(is_signal_obj).unwrap_or(false)
        })
}

/// A `phasor~` whose every incoming edge is a CONTROL edge into its
/// frequency inlet 0 (at least one): HLangPhasor's `__phasor_k~f`, its increment driven by the queue exactly as an
/// osc~'s frequency (sPhasor_k_updateFrequency). The
/// phase inlet 1 may take control edges too (HLangPhasor picks the form from inlet 0 alone; `sPhasor_k_onMessage` inlet
/// 1 sets the phase), and a `phasor~` with control edges into inlet 1 ONLY keeps its creation frequency. A SIGNAL edge
/// into either inlet, or any edge into another inlet, still makes it no target.
pub(super) fn q_phasor_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "phasor~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    !ins.is_empty()
        && ins
            .iter()
            .all(|e| !is_sig(e) && e.dst_inlet <= InletIdx::new(1))
}

/// A `line~` with a CONTROL edge and no signal edge (libs/pd/line~.pd: both inlets go to
/// heavy `__line~f`, which ignores the inlet): the queue drives its state.
pub(super) fn q_line_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "line~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    !ins.is_empty()
        && ins
            .iter()
            .all(|e| !is_sig(e) && e.dst_inlet <= InletIdx::new(1))
}

/// A `bp~` whose centre-frequency inlet 1 has a CONTROL edge, with no edge into its q
/// inlet 2 and no control edge into its signal inlet 0 (quotes: each fc message reruns bp~'s
/// coefficient chain with the creation q and the loadbang's sample rate).
pub(super) fn q_bp_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "bp~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == InletIdx::new(1))
        && ins.iter().all(|e| match e.dst_inlet.index() {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// An `env~` / `threshold~` box, whose outlets carry messages (libpd / pdlang mode queue).
/// `tabplay~`'s right outlet carries messages too (an edge check: `pd_ctl_outlet`).
pub(super) fn pd_sigctl_src(s: &Node) -> bool {
    s.kind == NodeKind::Object && matches!(s.name.as_str(), "env~" | "threshold~")
}

/// The narrow queue signal targets (`sig~`, `osc~`), kept apart from the full set ([`q_sig_target`]) so that a
/// patch only the full set makes eligible keeps the narrow set's refusal text when the queue refuses it.
pub(super) fn q_sig_target_c62(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "sig~" | "osc~") {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    // _LICH_2LFO_GATER HP16 HP17: for a `sig~` (the var pd2hv puts in front of a
    // signal binop's control inlet, or a user's `sig~`) a queue-lowered `snapshot~` is a CONTROL source: its float is a message
    // scheduled for the next sample (`__hv_sample_f`), which the queue delivers to the var's cell like any other message.
    let snap_ctl = n.name == "sig~";
    // In libpd / pdlang mode an `env~` / `threshold~` outlet is a CONTROL source too (Pd's
    // message, delivered at the next tick start by the queue).
    let pd = p.compat.rules().route_rules() == RouteRules::Pd;
    let is_sig = |e: &Edge| {
        p.node(e.src_node)
            .map(|s| {
                is_signal_obj(s)
                    && !(snap_ctl && q_snap_node(p, s))
                    && !(pd && pd_sigctl_src(s))
                    && !(pd && super::pd_ctl_outlet(s, e.src_outlet))
            })
            .unwrap_or(false)
    };
    let ctl = ins.iter().any(|e| !is_sig(e));
    let sig0 = ins
        .iter()
        .any(|e| e.dst_inlet == InletIdx::new(0) && is_sig(e));
    // A `bp~` method carrier (`desugar::pd_sigmeth_inlets`) also takes the left inlet's methods on inlet 1.
    let bp_carrier = n.name == "sig~"
        && super::desugar::sigmeth_role(p, n.index.untyped()).is_some_and(|r| r.takes_floats());
    ctl && !sig0
        && (n.name == "osc~"
            || ins.iter().all(|e| {
                e.dst_inlet == InletIdx::new(0) || (bp_carrier && e.dst_inlet == InletIdx::new(1))
            }))
}

/// A host-parameter patch whose control part meets the signal graph ONLY through
/// edges from a control object into a run-time queue signal target ([`q_sig_target`]); no signal ->
/// control edge. (`midi_decoupled` patches pass trivially.)
pub(super) fn param_coupling_ok(patch: &Patch) -> bool {
    param_coupling_with(patch, q_sig_target)
}

/// [`param_coupling_ok`] with the narrow targets ([`q_sig_target_c62`]) only.
pub(super) fn param_coupling_ok_c62(patch: &Patch) -> bool {
    param_coupling_with(patch, q_sig_target_c62)
}

/// Rule C: a `snapshot~` the run-time queue lowers: every incoming
/// edge into inlet 0 (its one `inlet~ -~>`), at least one from a SIGNAL object and at least one from a control
/// object (the message that arms it).
pub(super) fn q_snap_node(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object
        || !(n.name == "snapshot~" || q_vsnap_class(p, n) || q_print_class(p, n))
    {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    // A `print~` is armed by a message into its one inlet, which a signal also reaches. It is built with either (one
    // with no signal prints zeros, one with no message never prints) but not with neither.
    if q_print_class(p, n) {
        return !ins.is_empty() && ins.iter().all(|e| e.dst_inlet == InletIdx::new(0));
    }
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    // A `vsnapshot~` with no message into it is built too (it copies its block every tick and never outputs): the forms
    // probe of a `vsnapshot~` has a signal and no message.
    ins.iter().all(|e| e.dst_inlet == InletIdx::new(0))
        && ins.iter().any(|e| is_sig(e))
        && (n.name == "vsnapshot~" || ins.iter().any(|e| !is_sig(e)))
}

/// A libpd / pdlang-mode `vsnapshot~` box (hvcc rejects the class, so hvcc mode never lowers one).
pub(crate) fn q_vsnap_class(p: &Patch, n: &Node) -> bool {
    p.compat.rules().class_model() == ClassModel::Pd
        && n.kind == NodeKind::Object
        && n.name == "vsnapshot~"
}

/// A libpd / pdlang-mode `print~` box (hvcc rejects the class, so hvcc mode never lowers one).
pub(crate) fn q_print_class(p: &Patch, n: &Node) -> bool {
    p.compat.rules().class_model() == ClassModel::Pd
        && n.kind == NodeKind::Object
        && n.name == "print~"
}

/// The label a `print~` posts under: Pd's `A_DEFSYM` creation argument (`m_class.c:1128-1149`): none gives `print~`,
/// a symbol is the label, a float 0 is the empty symbol (so the label is `print~` too), any other float makes Pd
/// refuse to create the object, and further arguments are dropped.
pub(crate) fn q_print_label(n: &Node) -> Result<String, Diag> {
    let label = match n.args.first() {
        None | Some(Arg::Num(0.0)) => "print~".to_string(),
        Some(Arg::Sym(s)) if s.is_empty() => "print~".to_string(),
        Some(Arg::Sym(s)) if s.contains('$') => {
            return Err(super::classes::PRINT_DOLLAR_REFUSAL.into())
        }
        Some(Arg::Sym(s)) => s.clone(),
        Some(Arg::Num(_)) => return Err(super::classes::PRINT_ARG_REFUSAL.into()),
    };
    if label.len() > crate::control::PRINT_LABEL_MAX {
        return Err(super::classes::PRINT_LABEL_REFUSAL.into());
    }
    Ok(label)
}

/// The HOST-PARAMETER path's coupling check: [`param_coupling_ok`] plus a [`q_snap_node`]
/// `snapshot~` in both directions (a control edge into it, an edge out of it into a control object). Only the
/// host-parameter route uses it (every other route keeps its own check).
pub(super) fn param_coupling_ok_c67(patch: &Patch) -> bool {
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => param_edge_ok_c67(patch, s, d),
            _ => false,
        })
}

fn param_edge_ok_c67(patch: &Patch, s: &Node, d: &Node) -> bool {
    if q_snap_node(patch, s) && !is_signal_obj(d) {
        return true;
    }
    is_signal_obj(s) == is_signal_obj(d)
        || (!is_signal_obj(s)
            && (q_sig_target(patch, d)
                || q_snap_node(patch, d)
                || super::q_delread_target(patch, d)))
}

fn param_coupling_with(patch: &Patch, tgt: fn(&Patch, &Node) -> bool) -> bool {
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => {
                is_signal_obj(s) == is_signal_obj(d) || (!is_signal_obj(s) && tgt(patch, d))
            }
            _ => false,
        })
}

/// The kind of a coupling edge from a control box into a signal object the run-time queue does not drive, as
/// [`param_coupling_failures`] words it (the driver's `help:` line keys on it).
pub const CTL_EDGE_UNDRIVEN: &str = "a control edge into a signal object the queue does not drive";

/// Unmask: the coupling edges [`param_coupling_ok`] rejects, in edge order, each
/// described as `<kind>: `S` (node a) outlet o -> `D` (node b) inlet i`. Measurement / diagnostics only.
pub(crate) fn param_coupling_failures(patch: &Patch) -> Vec<String> {
    coupling_failures(patch)
        .into_iter()
        .map(Diag::into_text)
        .collect()
}

/// [`param_coupling_failures`] as diagnostics, an undriven control edge's with its code.
fn coupling_failures(patch: &Patch) -> Vec<Diag> {
    let mut out = Vec::new();
    for e in &patch.edges {
        let (Some(s), Some(d)) = (patch.node(e.src_node), patch.node(e.dst_node)) else {
            out.push(diag!(
                "an edge to a missing node: node {} outlet {} -> node {} inlet {}",
                e.src_node,
                e.src_outlet,
                e.dst_node,
                e.dst_inlet
            ));
            continue;
        };
        let ok = param_edge_ok_c67(patch, s, d);
        if ok {
            continue;
        }
        let at = format!(
            "`{}` (node {}) outlet {} -> `{}` (node {}) inlet {}",
            s.name, s.index, e.src_outlet, d.name, d.index, e.dst_inlet
        );
        let d = if is_signal_obj(s) {
            diag!("a signal -> control edge: {}", at).code(Code::SignalIntoControl)
        } else {
            diag!("{}: {}", CTL_EDGE_UNDRIVEN, at).code(Code::UndrivenSignalEdge)
        };
        out.push(d.at_edge(e.into()));
    }
    out
}

/// The first failing coupling of [`param_coupling_failures`], `(no failing coupling found)` when there is none.
pub(super) fn first_coupling_failure(patch: &Patch) -> Diag {
    coupling_failures(patch)
        .into_iter()
        .next()
        .unwrap_or_else(|| "(no failing coupling found)".into())
}

/// [`PARAM_SIGNAL_REFUSAL`] (kept) with the true cause appended: `cause` is the
/// failing coupling ([`first_coupling_failure`]) or the class check's / queue's own refusal, whose code the
/// refusal takes.
pub(super) fn param_signal_refusal_with(n: &Node, cause: &Diag) -> Diag {
    coded_as(
        super::host::queue_refuses(
            cerr::<Diag>(n, PARAM_SIGNAL_REFUSAL).id("PARAM_SIGNAL_REFUSAL"),
            cause.clone(),
        ),
        cause,
    )
}

/// `d`, a refusal that joins `cause` after its own text, with `cause`'s code (none when `cause` has none) and the
/// message boxes of the sends `cause`'s text names ([`Diag::send_parts`]), which `d`'s text names too.
pub(super) fn coded_as(d: Diag, cause: &Diag) -> Diag {
    let d = cause
        .send_parts()
        .iter()
        .fold(d, |d, &(n, m)| d.send_part_of(n, m));
    match cause.code {
        Some(c) => d.code(c),
        None => d,
    }
}

/// `d`, a refusal whose text starts with `of`'s (a wrap that adds after it), with `of`'s box (`node`, `class`)
/// when set.
pub(super) fn boxed_as(d: Diag, of: &Diag) -> Diag {
    match (of.node, of.class.as_deref()) {
        (Some(n), Some(c)) => d.at_node(n, c),
        _ => d,
    }
}

/// Measurement only, `pdlang dev queue-diag --all`: EVERY reason the run-time queue
/// path refuses `patch` (already front-end rewritten), not only the first: (1) each coupling edge
/// [`param_coupling_ok`] rejects; (2) the class check (env~ admitted) and [`build_queue`] run repeatedly, each
/// refusal recorded and its node removed (with its edges) before the next run, until both pass or 400 rounds.
/// Removing a node is a CENSUS approximation (a later refusal may only exist because of the removal, or be hidden
/// by it); it is never used to compile anything.
pub fn queue_census(patch: &Patch) -> Vec<String> {
    let mut out: Vec<String> = param_coupling_failures(patch)
        .into_iter()
        .map(|s| format!("coupling: {}", s))
        .collect();
    let mut p = patch.clone();
    for _ in 0..400 {
        let r = check_lowered_classes_env(&p, true, true)
            .map(|_| ())
            .and_then(|_| build_queue(&p).map(|_| ()));
        let Err(e) = r else {
            out.push("queue: OK after the removals above".to_string());
            return out;
        };
        let e = e.into_text();
        let idx = e
            .find("(node ")
            .and_then(|i| e[i + 6..].split(')').next())
            .and_then(|s| s.trim().parse::<usize>().ok());
        out.push(format!("refusal: {}", e));
        match idx {
            Some(i) if p.node(NodeId::from_untyped(i)).is_some() => {
                p.nodes.retain(|n| n.index != NodeId::from_untyped(i));
                p.edges.retain(|ed| {
                    ed.src_node != NodeId::from_untyped(i) && ed.dst_node != NodeId::from_untyped(i)
                });
            }
            _ => {
                out.push("stop: the refusal names no node to remove".to_string());
                return out;
            }
        }
    }
    out.push("stop: 400 rounds".to_string());
    out
}

/// The static path's refusal of a run-time timed class (`metro`, `pipe`, `timer`, ...): the
/// exact text of [`refused_reason`]'s arm.
pub(super) const STATIC_RUNTIME_TIMED_REFUSAL: &str =
    "a periodic / runtime-timed control object is outside the static loadbang schedule";

/// A patch with no host parameter / MIDI object whose control part IS coupled to the signal graph,
/// and only through the run-time queue targets ([`param_coupling_ok`]; no signal -> control edge, no binop
/// inlet fed by a signal and a control edge).
fn coupled_queue_eligible(patch: &Patch) -> bool {
    !midi_decoupled(patch) && param_coupling_ok(patch) && mixed_binop_inlet(patch).is_none()
}

/// [`coupled_queue_eligible`] with the narrow targets ([`q_sig_target_c62`]) only.
pub(super) fn coupled_queue_eligible_c62(patch: &Patch) -> bool {
    !midi_decoupled(patch) && param_coupling_ok_c62(patch) && mixed_binop_inlet(patch).is_none()
}

/// A coupled patch the static path refused that the run-time queue may lower: it is queue-eligible with the
/// full target set ([`q_sig_target`]) and has a queue-driven `line~` / `bp~` centre frequency, or
/// a `random` (every box has a seed, supplied or default: [`random_seed_map`]). A queue error keeps the static
/// text unchanged.
pub(super) fn c63_queue_entry(patch: &Patch) -> bool {
    coupled_queue_eligible(patch)
        && (patch
            .nodes
            .iter()
            .any(|n| q_line_target(patch, n) || q_bp_target(patch, n))
            || patch
                .nodes
                .iter()
                .any(|n| n.kind == NodeKind::Object && n.name == "random")
            // Rule I: a `vcf~` q driven on ANY control route (a delay's output, a loadbang
            // msg, ...), not only a host parameter: hvcc runs the same q chain whatever sends the message
            // (probe j69b).
            || patch.nodes.iter().any(|n| q_vcf_target(patch, n))
            // A `lop~` / `hip~` cutoff driven on ANY control route (a delay's output, a `[metro]`,
            // ...), as vcf~ above: hvcc runs the same libs/pd chain whatever sends the message.
            || patch.nodes.iter().any(|n| q_lop_target(patch, n))
            // A pd-mode `biquad~` coefficient list on ANY control route (a loadbang msg,
            // a receive, ...): the static schedule has no biquad~ target, the queue runs Pd's sigbiquad_list.
            || patch.nodes.iter().any(|n| q_biquad_target(patch, n))
            // A `phasor~` driven on ANY control route (a `metro`, a `del`, a host-less
            // receive chain, ...) and/or with a constant phase message into its inlet 1: hvcc runs the same
            // `sPhasor_k_onMessage` whatever sends the message. A queue error keeps
            // the static text, as for the other entries.
            || patch.nodes.iter().any(|n| q_phasor_target(patch, n))
            // A `lop~` whose inlet 0 is fed by a message-driven `sig~`
            // (the var PdLibSignalGraph puts in front of it; TralfamadorianDelay): hvcc runs the same `sVarf_onMessage`
            // whatever sends the message.
            || patch.nodes.iter().any(|n| q_lop_input_var(patch, n))
            // The pd modes: a filter coefficient's `sig~` (`lop~`'s cutoff scalar, a `hip~` / `bp~` / `vcf~`
            // carrier) on ANY control route: the static schedule sets it from loadbang-time floats, and a patch it
            // refuses for another box takes the queue here, as with the queue's own fc / q cells above.
            || patch.nodes.iter().any(|n| q_filt_coef_sig(patch, n)))
        // A control `expr` (the static schedule folds one only at the loadbang
        // instant, and `timed_eligible` leaves a coupled patch with a connected one to this entry), with the
        // couplings the host-parameter path lowers (a `snapshot~` armed by a control edge included, as c97).
        || (!midi_decoupled(patch)
            && mixed_binop_inlet(patch).is_none()
            && param_coupling_ok_c67(patch)
            && patch.nodes.iter().any(expr_connected_in(patch)))
        // A `sig~` var set by a queue-lowered `snapshot~`
        // (_LICH_2LFO_GATER). The snapshot~ is armed by a control edge (a `metro`, ...), which the plain coupling check
        // does not admit; the host-parameter path's own check ([`param_coupling_ok_c67`]) does.
        || c97_snap_sig_entry(patch)
        // The pd modes: a signal-frequency `osc~` whose phase a control route sets (a `metro`, a `del`, ...;
        // [`q_osc_phase_target`]), or a signal-frequency `phasor~`'s ([`q_phasor_phase_target`]): Pd's `osc_ft1` /
        // `phasor_ft1` takes the float whatever sends it.
        || (patch.compat.rules().route_rules() == RouteRules::Pd
            && !midi_decoupled(patch)
            && mixed_binop_inlet(patch).is_none()
            && param_coupling_ok_c67(patch)
            && patch
                .nodes
                .iter()
                .any(|n| q_osc_phase_target(patch, n) || q_phasor_phase_target(patch, n)))
}

/// A patch with a [`q_snap_sig_target`] whose every coupling is one the host-parameter path lowers
/// ([`param_coupling_ok_c67`]: the `snapshot~` arming edge and its output into the var included).
pub(super) fn c97_snap_sig_entry(patch: &Patch) -> bool {
    !midi_decoupled(patch)
        && mixed_binop_inlet(patch).is_none()
        && param_coupling_ok_c67(patch)
        && patch.nodes.iter().any(|n| q_snap_sig_target(patch, n))
}

/// A `sig~` target ([`q_sig_target_c62`]) with at least one edge from a queue-lowered `snapshot~`
/// ([`q_snap_node`]): the snapshot~'s float is a message scheduled for the next sample.
pub(super) fn q_snap_sig_target(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "sig~"
        && q_sig_target_c62(p, n)
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && p.node(e.src_node)
                    .map(|s| q_snap_node(p, s))
                    .unwrap_or(false)
        })
}

/// A `lop~` whose inlet 0 is fed by a message-driven `sig~` ([`q_sig_target_c62`]): the `var 0`
/// `PdLibSignalGraph.validate_configuration` puts in front of a control-only inlet 0 (quotes HP21; the rewrite is
/// [`expand_lop_controls`]).
pub(super) fn q_lop_input_var(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "lop~"
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == InletIdx::new(0)
                && p.node(e.src_node)
                    .map(|s| {
                        s.kind == NodeKind::Object && s.name == "sig~" && q_sig_target_c62(p, s)
                    })
                    .unwrap_or(false)
        })
}

/// libpd / pdlang mode: a message-driven `sig~` ([`q_sig_target_c62`]) that holds a filter coefficient: the one in
/// front of a `lop~`'s cutoff inlet 1, or a `hip~` / `bp~` / `vcf~` carrier of its cutoff, centre, or q
/// (`desugar::SigMethRole::HipFc` / `BpFc` / `BpQ` / `VcfQ`).
pub(super) fn q_filt_coef_sig(p: &Patch, n: &Node) -> bool {
    use super::desugar::SigMethRole::{BpFc, BpQ, HipFc, VcfQ};
    p.compat.rules().route_rules() == RouteRules::Pd
        && n.kind == NodeKind::Object
        && n.name == "sig~"
        && q_sig_target_c62(p, n)
        && (matches!(
            super::desugar::sigmeth_role(p, n.index.untyped()),
            Some(HipFc | BpFc | BpQ | VcfQ)
        ) || p.edges.iter().any(|e| {
            e.src_node == n.index
                && e.dst_inlet == InletIdx::new(1)
                && p.node(e.dst_node)
                    .is_some_and(|d| d.kind == NodeKind::Object && d.name == "lop~")
        }))
}

/// [`c63_queue_entry`] holds for this patch ONLY because of a queue-driven `vcf~` q.
pub(super) fn c63_vcf_only_entry(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| q_vcf_target(patch, n))
        && !patch
            .nodes
            .iter()
            .any(|n| q_line_target(patch, n) || q_bp_target(patch, n) || q_phasor_target(patch, n))
        && !patch
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Object && n.name == "random")
}

/// The largest `env~` window lowered (its state is 3 * window words of the queue block).
pub(crate) const ENV_MAX_WINDOW: u32 = 16384;

/// An `env~` the run-time queue lowers: one or more SIGNAL edges into inlet 0 only (no
/// message into it: heavy `__env~f` has a signal inlet only) and at least one
/// edge out of its control outlet.
fn q_env_source(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "env~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| {
        p.node(e.src_node)
            .map(crate::pdparse::sig_src_node)
            .unwrap_or(false)
    };
    // An env~ with NO input reads hvcc's ZERO buffer (its
    // window sums to 0, log(0) = -inf, sent as 0 every period), lowered as such (lower's env~ input is 0.0).
    ins.iter()
        .all(|e| e.dst_inlet == InletIdx::new(0) && is_sig(e))
        && p.edges.iter().any(|e| e.src_node == n.index)
}

/// `env~`'s window / period as hvcc builds them: libs/pd/env~.pd's `@hv_arg $1 windowSize float
/// 1024` / `$2 period float 512`, ir2c's `int(...)` (Python truncation), then sEnv_init's
/// HV_SIMD_NONE clamps (window <= 1 -> 1; period <= 1 -> 1, period > window -> window).
pub fn env_args(n: &Node) -> Result<(u32, u32), Diag> {
    let arg = |k: usize, d: f64| -> Result<f64, Diag> {
        match n.args.get(k) {
            None => Ok(d),
            Some(a) => match a.as_num() {
                Some(v) if v.is_finite() => Ok(v),
                _ => Err(cerr::<Diag>(
                    n,
                    "an `env~` window / period that is not a finite number is not supported",
                )
                .code(Code::BadArgument)),
            },
        }
    };
    let w = arg(0, 1024.0)?.trunc();
    let p = arg(1, 512.0)?.trunc();
    if w > ENV_MAX_WINDOW as f64 {
        return Err(cerr(
            n,
            "an `env~` window above 16384 samples is not supported",
        ));
    }
    let w = if w <= 1.0 { 1u32 } else { w as u32 };
    let p = if p <= 1.0 {
        1u32
    } else if p > w as f64 {
        w
    } else {
        p as u32
    };
    Ok((w, p))
}

/// C's `(int)` of a `t_floatarg` as x86-64 `cvttss2si` gives it: the arg rounded to
/// binary32, truncated; NaN or out of the int range gives `INT_MIN`.
pub(crate) fn pd_float_to_int(v: f64) -> i32 {
    let f = v as f32;
    if f.is_nan() || f >= 2147483648.0 || f < -2147483648.0 {
        i32::MIN
    } else {
        f as i32
    }
}

/// `env~`'s window / period as vanilla Pd 0.56-5 builds them (`env_tilde_new`,
/// `d_ctl.c:621-632`): `npoints = (int) arg 1`, below 1 -> 1024; `period = (int) arg 2`, below 1 -> `npoints / 2`,
/// then at least `npoints / MAXOVERLAP + 1` (MAXOVERLAP 32). A period above the window is kept (Pd allows it).
/// Used in libpd and pdlang mode; hvcc mode keeps [`env_args`].
pub fn pd_env_args(n: &Node) -> Result<(u32, u32), Diag> {
    let arg = |k: usize| -> Result<i32, Diag> {
        match n.args.get(k) {
            None => Ok(0),
            Some(a) => match a.as_num() {
                Some(v) if v.is_finite() => Ok(pd_float_to_int(v)),
                _ => Err(cerr::<Diag>(
                    n,
                    "an `env~` window / period that is not a finite number is not supported",
                )
                .code(Code::BadArgument)),
            },
        }
    };
    let mut w = arg(0)?;
    if w < 1 {
        w = 1024;
    }
    if w as u32 > ENV_MAX_WINDOW {
        return Err(cerr(
            n,
            "an `env~` window above 16384 samples is not supported",
        ));
    }
    let mut p = arg(1)?;
    if p < 1 {
        p = w / 2;
    }
    if p < w / 32 + 1 {
        p = w / 32 + 1;
    }
    Ok((w as u32, p as u32))
}

/// [`param_coupling_ok`] that also admits an edge out of a [`q_env_source`] `env~` into a control
/// object (its message enters the run-time queue). In libpd / pdlang mode also into a
/// queue-driven signal object's control inlet (a [`q_sig_target`], e.g. `env~ -> sig~`), as Pd sends it. In libpd /
/// pdlang mode a patch with an `env~` also admits the edges into and out of a queue `snapshot~` ([`q_snap_node`]); a
/// patch without one keeps its route (a `snapshot~` beside a `threshold~` alone stays on the static schedule).
fn param_coupling_c64(patch: &Patch) -> bool {
    let pd = patch.compat.rules().route_rules() == RouteRules::Pd;
    let snap = pd
        && patch
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Object && n.name == "env~");
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => {
                if s.kind == NodeKind::Object && s.name == "env~" {
                    // env~ -> control: the queue; env~ -> a signal object: refused (it has no signal outlet).
                    (!is_signal_obj(d) || (pd && q_sig_target(patch, d))) && q_env_source(patch, s)
                } else if pd && q_thr_source(patch, s) {
                    // A pd-mode threshold~'s bangs, as env~'s float.
                    !is_signal_obj(d) || q_sig_target(patch, d)
                } else if pd && q_thr_source(patch, d) && !is_signal_obj(s) {
                    // A message into a pd-mode threshold~ (`set`, or a float into its right inlet).
                    true
                } else if snap && q_snap_node(patch, s) && !is_signal_obj(d) {
                    // A pd-mode queue `snapshot~`'s float (its value cell, loaded by the message that bangs it).
                    true
                } else if snap && q_snap_node(patch, d) && !is_signal_obj(s) {
                    // The message that bangs a pd-mode queue `snapshot~` (or `set`s it).
                    true
                } else {
                    is_signal_obj(s) == is_signal_obj(d)
                        || (!is_signal_obj(s) && q_sig_target(patch, d))
                }
            }
            _ => false,
        })
}

/// A `threshold~` the libpd / pdlang-mode run-time queue lowers: at least one SIGNAL edge
/// into inlet 0 and only signals there (Pd's scalar `x_f` beside no signal is not modelled); messages only into
/// inlet 1 from control objects; at least one edge out. Never in hvcc mode (its threshold~ keeps the timed path).
pub(super) fn q_thr_source(p: &Patch, n: &Node) -> bool {
    if p.compat.rules().route_rules() == RouteRules::Hvcc
        || n.kind != NodeKind::Object
        || n.name != "threshold~"
    {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| {
        p.node(e.src_node)
            .map(|s| crate::pdparse::sig_src_node(s) && !pd_sigctl_src(s))
            .unwrap_or(false)
    };
    ins.iter()
        .any(|e| e.dst_inlet == InletIdx::new(0) && is_sig(e))
        && ins.iter().all(|e| match e.dst_inlet.index() {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
        && pd_thr_args(n).is_ok()
        && p.edges.iter().any(|e| e.src_node == n.index)
}

/// `threshold~`'s creation args (hi, hideadtime, lo, lodeadtime; missing 0) as binary32,
/// Pd's `threshold_tilde_new` -> `threshold_tilde_set` (`d_ctl.c:759-789`, `lo > hi` -> `lo = hi`). More than four,
/// or a non-number, is refused with the existing signal -> control args text.
pub(crate) fn pd_thr_args(n: &Node) -> Result<[f32; 4], Diag> {
    let refusal = || {
        cerr::<Diag>(n, crate::control::timed::SIGCTL_ARGS_REFUSAL)
            .code(Code::BadArgument)
            .id("SIGCTL_ARGS_REFUSAL")
    };
    if n.args.len() > 4 {
        return Err(refusal());
    }
    let mut v = [0.0f32; 4];
    for (k, a) in n.args.iter().enumerate() {
        match a.as_num() {
            Some(x) => v[k] = c_float_literal(x),
            None => return Err(refusal()),
        }
    }
    if v[2] > v[0] {
        v[2] = v[0];
    }
    Ok(v)
}

/// A coupled patch the static path refused, with at least one `env~` and every `env~` a
/// [`q_env_source`], whose every other coupling is a queue target ([`q_sig_target`]). Patches without a
/// connected `env~` never take this entry (their routes and texts are unchanged); a queue error keeps the static text.
pub(super) fn c64_queue_entry(patch: &Patch) -> bool {
    let envs: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "env~")
        .collect();
    // In libpd / pdlang mode a patch whose every connected `threshold~` is a
    // [`q_thr_source`] enters too (with or without an env~); hvcc mode: no threshold~ takes this entry.
    let thrs: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "threshold~")
        .collect();
    let pd = patch.compat.rules().route_rules() == RouteRules::Pd;
    let thr_ok = thrs.iter().all(|n| q_thr_source(patch, n));
    (!envs.is_empty() || (pd && !thrs.is_empty()))
        && envs.iter().all(|n| q_env_source(patch, n))
        && (!pd || thr_ok)
        && !midi_decoupled(patch)
        && param_coupling_c64(patch)
        && mixed_binop_inlet(patch).is_none()
}

/// The user `random` boxes in FILE order (record order across canvases, hvcc's
/// `cRandom_init` order, quotes): a flattened sub-patch node by its file position, else its index.
pub(crate) fn random_boxes(patch: &Patch) -> Vec<usize> {
    let mut v: Vec<(usize, usize)> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "random")
        .map(|n| {
            (
                patch
                    .nesting
                    .get(&n.index)
                    .map(|x| x.1)
                    .unwrap_or(n.index.untyped()),
                n.index.untyped(),
            )
        })
        .collect();
    v.sort_unstable();
    v.into_iter().map(|x| x.1).collect()
}

/// Each user `random` box's initial state, keyed by box: every box has one in every mode. The rank-k box (file
/// order, [`random_boxes`]: Pd's creation order) takes seed k of `--random-seed` when the list has one, else the
/// default `pd_random_init_state(k)`, the state Pd's k-th `random` starts at in a fresh process. A list longer than
/// the box count is an error naming both counts; a shorter one seeds the first boxes.
///
/// hvcc mode: the seed goes through `cRandom_init` (`state = seed != 0 ? seed : 1`, an int into a hv_uint32_t);
/// a supplied seed outside C's int is an error. hvcc itself draws a fresh seed per
/// build, so the default stands in for that draw; it is below 2^31 (`makeseed` masks it), so it fits the int.
///
/// `-fcompat=libpd` / `pdlang`: the seed is box k's raw `x_state`, as Pd's `seed` sets it (an int or unsigned
/// int, kept modulo 2^32).
pub(crate) fn random_seed_map(patch: &Patch) -> Result<HashMap<usize, u32>, Diag> {
    let boxes = random_boxes(patch);
    let seeds: &[i64] = patch.random_seeds.as_deref().unwrap_or(&[]);
    if seeds.len() > boxes.len() {
        return Err(diag!(
            "patch has {} random object(s) but {} random seed(s) were supplied",
            boxes.len(),
            seeds.len()
        ));
    }
    let pd = patch.compat.rules().arith_rules() == ArithRules::PdArithmetic;
    let mut m = HashMap::new();
    for (k, b) in boxes.iter().enumerate() {
        let state = match seeds.get(k) {
            Some(s) if pd => {
                if *s < i32::MIN as i64 || *s > u32::MAX as i64 {
                    return Err(diag!(
                        "random seed {} is not a C int or unsigned int (Pd's `random` state is an unsigned int)",
                        s
                    ));
                }
                *s as u32
            }
            Some(s) => hv_random_init(i32::try_from(*s).map_err(|_| {
                format!(
                    "random seed {} is not a C int (hvcc's random generator takes an int seed)",
                    s
                )
            })?),
            None if pd => pd_random_init_state(k),
            // Two's complement of the u32; the default is below 2^31, so this is its value.
            None => hv_random_init(pd_random_init_state(k) as i32),
        };
        m.insert(*b, state);
    }
    Ok(m)
}

/// hvcc's `cRandom_init(o, seed)`: `state = seed != 0 ? seed : 1` (an int into a hv_uint32_t).
fn hv_random_init(seed: i32) -> u32 {
    if seed != 0 {
        seed as u32
    } else {
        1
    }
}

/// The plan of a run-time queue whose `sig~` / `osc~` cells the signal walk reads (the signal walk
/// accepts the queue's sig~ / osc~ targets as message-driven ones).
pub(super) fn queue_plan_with_signal_cells(patch: &Patch, q: QueuePlan) -> ControlPlan {
    let sigs = q
        .sig_cells
        .iter()
        .map(|(node, c)| (*node, q.cells[(*c).index()]))
        .collect();
    let oscs = q.osc_cells.iter().map(|(node, _)| *node).collect();
    ControlPlan {
        queue: Some(q),
        sigs,
        oscs,
        phasors: queue_signal_phasors(patch),
        ..ControlPlan::default()
    }
}

/// Rule H: on the run-time queue, every `phasor~` whose frequency inlet 0 takes only SIGNAL
/// edges (>= 1) and whose phase inlet 1 takes nothing is hvcc's signal-rate `__phasor~f` (HLangPhasor.reduce,
/// format `f_`) -- the same `PhasorMode::Signal` lower lowers on the static path
/// (FascinationMachine III's random_source.pd: `sig~` -> `phasor~`). In the pd modes a phase inlet the queue sets
/// ([`q_phasor_phase_target`]) keeps that form. Node order.
pub(super) fn queue_signal_phasors(patch: &Patch) -> Vec<(usize, PhasorMode)> {
    patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "phasor~")
        .filter(|n| {
            if q_phasor_phase_target(patch, n) {
                return true;
            }
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index)
                .collect();
            !ins.is_empty()
                && ins.iter().all(|e| {
                    e.dst_inlet == InletIdx::new(0)
                        && patch
                            .node(e.src_node)
                            .map(crate::pdparse::sig_src_node)
                            .unwrap_or(false)
                })
        })
        .map(|n| (n.index.untyped(), PhasorMode::Signal))
        .collect()
}

/// The `id`s of the run-time queue's own refusals (each its text constant's name).
const QUEUE_NEW: [&str; 32] = [
    // A `set` of another table into a queue-driven `tabread`.
    "QUEUE_TABSET_REFUSAL",
    // A user MIDI receive coupled to the signal graph.
    "MIDI_RECV_SIGNAL_REFUSAL",
    "PARAM_SIGNAL_REFUSAL",
    "QUEUE_OSC_PHASE_REFUSAL",
    "PARAM_SHAPE_REFUSAL",
    "PARAM_SEND_SHAPE_REFUSAL",
    "HOST_SEND_NAMED_SHAPE_REFUSAL",
    "MIDI_SIGNAL_REFUSAL",
    "MIDI_OUT_SIGNAL_REFUSAL",
    "MIDI_SEND_SIGNAL_REFUSAL",
    // `midiout` is lowered; the text of a send it cannot lower replaces MIDIOUT_REFUSAL.
    "HOST_SEND_ANY_SHAPE_REFUSAL",
    "HOST_SEND_SHAPE_REFUSAL",
    "QUEUE_OBJ_REFUSAL",
    "QUEUE_BINOP_REFUSAL",
    "QUEUE_REMOTE_REFUSAL",
    "QUEUE_SLOTS_REFUSAL",
    "QUEUE_FLUSH_REFUSAL",
    "QUEUE_PERIOD_REFUSAL",
    "QUEUE_HOST_REFUSAL",
    "QUEUE_FLAT_STMTS_REFUSAL",
    "QUEUE_STMTS_REFUSAL",
    "QUEUE_TARGETS_REFUSAL",
    "QUEUE_LOOP_REFUSAL",
    "QUEUE_DEPTH_REFUSAL",
    // A depth refusal with the note of the send loop it is.
    "PD_SEND_LOOP_NOTE",
    "QUEUE_EXPAND_REFUSAL",
    "QUEUE_VALUE_REFUSAL",
    "QUEUE_ARGS_REFUSAL",
    // Pd mode's `pipe` (never produced in hvcc mode).
    "PD_PIPE_MSG_REFUSAL",
    "QUEUE_PIPE_ARGS_PD_REFUSAL",
    // Pd mode's pending-bound refusal (never produced in hvcc mode).
    "QUEUE_PD_SLOTS_REFUSAL",
    // An `expr` in a patch only the queue lowers. The queue lowers it;
    // this is the queue's refusal of one with a constant undefined operand.
    "EXPR_QUEUE_REFUSAL",
];

/// Is `e` (or a cause it joins) one of the run-time queue's own refusals ([`QUEUE_NEW`])?
pub(super) fn is_new_queue_refusal(e: &Diag) -> bool {
    e.holds_any(&QUEUE_NEW)
}

/// Upper bound on the statements of all dispatch bodies together. Of the SHARED program
/// the IR emits (every target `sbody` / flat body plus every outlined [`QProc`]; an `If` is 1 + its arms, a `Call`
/// is 1).
pub(crate) const MAX_QUEUE_STMTS: usize = 50_000;
/// Upper bound on the FLAT (fully inlined) program the analyses walk (the pending-slot
/// proof, the timing bound, the flush check). FascinationMachine I is 55 643 statements flat.
pub(crate) const MAX_QUEUE_FLAT_STMTS: usize = 1_000_000;
/// Upper bound on the dispatch targets (delay x message shape).
pub(crate) const MAX_QUEUE_TARGETS: usize = 1024;
// `pdlang_send`'s index table (pdlang-codegen `lower::queue_init::host_index_table`) packs a target index in the low
// 16 bits of each word: the bound must keep every index below 2^16.
const _: () = assert!(MAX_QUEUE_TARGETS <= 1 << 16);

#[cfg(test)]
#[path = "hvseed_default_tests.rs"]
mod hvseed_default_tests;
