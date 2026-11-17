//! Host parameters (`@hv_param` / `@hv_event`), signal coupling of the queue path, `env~`, `random` seeds.

use super::{
    build_queue, bus_name, c_float_literal, cerr, check_lowered_classes_env, expr_connected_in,
    host_send_of, hv_hash_str, is_recv_obj, is_send_obj, is_signal_obj, pd_random_init_state,
    plain_symbol, rt_binop, Arg, BTreeMap, BTreeSet, BinOp, ControlPlan, Edge, HashMap, Node,
    NodeKind, Patch, PhasorMode, QueuePlan, SynOrigin, EXPR_QUEUE_REFUSAL,
    HOST_SEND_ANY_SHAPE_REFUSAL, HOST_SEND_SHAPE_REFUSAL, HVCC_REJECTS, LIB_BENDIN, LIB_BENDOUT,
    LIB_CTLIN, LIB_CTLOUT, LIB_MIDIIN, LIB_MIDIOUT, LIB_MIDIREALTIMEIN, LIB_NOTEIN, LIB_NOTEOUT,
    LIB_PGMIN, LIB_PGMOUT, LIB_POLYTOUCHIN, LIB_POLYTOUCHOUT, LIB_TOUCHIN, LIB_TOUCHOUT,
    MIDI_OUT_SIGNAL_REFUSAL, MIDI_RECV_SIGNAL_REFUSAL, MIDI_SEND_SIGNAL_REFUSAL,
    MIDI_SIGNAL_REFUSAL, OWL_BENDIN, OWL_CTLIN, OWL_MIDIIN, OWL_NOTEIN, OWL_PGMIN, OWL_TOUCHIN,
    PD_PIPE_FLUSH_REFUSAL, PD_PIPE_MSG_REFUSAL, QUEUE_ARGS_REFUSAL, QUEUE_BINOP_REFUSAL,
    QUEUE_FLUSH_REFUSAL, QUEUE_HOST_REFUSAL, QUEUE_OBJ_REFUSAL, QUEUE_PD_SLOTS_REFUSAL,
    QUEUE_PERIOD_REFUSAL, QUEUE_REMOTE_REFUSAL, QUEUE_SIZE_REFUSAL, QUEUE_SLOTS_REFUSAL,
    QUEUE_TABSET_REFUSAL, QUEUE_UNOP_REFUSAL, QUEUE_VALUE_REFUSAL, VANILLA_SIG_BINOPS,
};
use crate::pdparse::CompatMode;

// ---- cycle 58 (w1-hvparam, B60 step 3): host PARAMETERS ----------------------------------
//
// hvcc's extern receives / sends (quotes: harness/testdata/hvparam-cycle58/hvcc_quotes.txt):
// `r <name> @hv_param [min max default type]` / `@hv_event`, and the `@raw` / deprecated `@owl`
// attributes ([P1] [P3] [P5]). A patch holding one goes to the run-time queue path (as a MIDI
// patch, cycles 54 / 55): an extern receive is a HOST receiver addressed by hvcc's hash of its
// name (`pdlang_send_message`), an extern send calls the host output hook (`pdlang_host_send`),
// and the module exports a descriptor (`pdlang_param_info`, docs/STATE-ABI.md "Host
// parameters") with the values hvcc's metadata carries ([G4] [G5] [C2]).

/// Cycle 58: the kind of an extern receive / send ([P1] [P3]: `@hv_param` -> "param",
/// `@hv_event` -> "event"; `@raw` / `@owl` force "param").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternKind {
    Param,
    Event,
}

/// Cycle 58: an extern receive's / send's `attributes` dict as pd2hv builds it ([P1] [P3] [P5]):
/// `None` = the key is absent (an `@hv_event` has none; a `@raw` / `@owl` one has no `type`).
/// `owl` is the `owl` key OwlProgram's hvcc fork records for `@owl` (`pdowl.py`), owl mode only.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ExternAttrs {
    pub(crate) min: Option<f64>,
    pub(crate) max: Option<f64>,
    pub(crate) default: Option<f64>,
    pub(crate) typ: Option<String>,
    pub(crate) raw: Option<String>,
    pub(crate) owl: Option<String>,
}

impl ExternAttrs {
    fn is_empty(&self) -> bool {
        *self == ExternAttrs::default()
    }
}

/// Cycle 58: one entry of the exported parameter descriptor (docs/STATE-ABI.md "Host
/// parameters"). `ptype` is hvcc's `HvParameterType` ([H1]): 0 PARAMETER_IN, 1 PARAMETER_OUT,
/// 2 EVENT_IN, 3 EVENT_OUT. `min` / `max` / `def` are the f32 values hvcc's generated C carries
/// (`{{v.attributes.min}}f`, [G4]: the Python float's repr read as a C float literal); an event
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

/// Cycle 58: an extern receive / send in a patch whose control part touches the signal graph.
pub(crate) const PARAM_SIGNAL_REFUSAL: &str = "a host parameter (an `@hv_param` / `@hv_event` / `@raw` / \
     `@owl` receive or send) in a patch whose control part has an edge to or from a signal object is \
     not lowered (B60 step 3: host parameters run on the control-only run-time queue; hvcc accepts it)";
/// Cycle 58: an extern receive / send shape pdlang does not reproduce (the cause follows).
pub(crate) const PARAM_SHAPE_REFUSAL: &str = "this host parameter declaration is not lowered";
/// Cycle 58: a message into an extern parameter send that is neither 1..=4 floats nor a bang.
pub(crate) const PARAM_SEND_SHAPE_REFUSAL: &str =
    "a message into an extern parameter send (`s <name> \
     @hv_param` / `@hv_event` / `@raw` / `@owl`) that is not 1..=4 floats or a bang is not lowered \
     (`pdlang_host_send` passes floats; hvcc's send hook gets any message)";

/// A token of pd2hv's `obj_args` after `replace_owl` ([P5]): a symbol, or a number pdlang's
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

fn ext_err(n: &Node, why: &str) -> String {
    cerr(n, &format!("{}: {}", PARAM_SHAPE_REFUSAL, why))
}

/// Cycle 58: hvcc's `[A-Za-z0-9_]` rule for an extern name ([V1] [V2]: `re.search(r"\W", name)`
/// is an ERROR; Python's `\w` also takes non-ASCII letters, which pdlang refuses).
fn extern_name_ok(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Cycle 58: pd2hv's extern declaration of a control `r` / `receive` / `s` / `send` ([P1] [P3]
/// [P5] [V1] [V2]). `Ok(None)`: not an extern (a plain bus, or a shape the bus code refuses as
/// before). `Ok(Some((kind, attrs)))`: exactly the extern / attributes pd2hv records. `Err`: a
/// shape hvcc REJECTS (its error, `HVCC_REJECTS`) or one pdlang does not reproduce (the cause
/// named, `PARAM_SHAPE_REFUSAL`). hvcc mode's reading; [`extern_decl_in`] reads a mode's.
pub(crate) fn extern_decl(n: &Node) -> Result<Option<(ExternKind, ExternAttrs)>, String> {
    extern_decl_in(n, CompatMode::Hvcc)
}

/// [`extern_decl`] in `compat`. Under `compat.owl("owl-param")` (docs/DESIGN-owl-mode.md O9) it is
/// OwlProgram's hvcc fork's reading (`PdReceiveObject.py:35-87`, `PdSendObject.py:31-49`):
/// `@hv_param` reads min / max / default only (no `type`), and a whole `@owl` / `@owl_param`
/// element updates the attributes with `pdowl.py`'s dict (min 0, max 1, default `None`, the `owl`
/// name kept as written). The fork has no `@raw` (such an object is a plain bus there) and makes
/// `@owl_param` alone an extern, which pdlang's bus code does not read so: both are refused.
pub(crate) fn extern_decl_in(
    n: &Node,
    compat: CompatMode,
) -> Result<Option<(ExternKind, ExternAttrs)>, String> {
    let owl = compat.owl("owl-param");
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
    // [P1] [P3]: `'@raw' in self.obj_args or '@owl' in self.obj_args` (whole elements); the
    // fork's: `'@owl' in self.obj_args or '@owl_param' in self.obj_args`.
    let has_raw = if owl {
        has("@owl") || has("@owl_param")
    } else {
        has("@raw") || has("@owl")
    };
    if owl && has("@raw") {
        return Err(ext_err(
            n,
            "`@raw` in owl mode (OwlProgram's hvcc fork has no `@raw`: there the object is a plain \
             send / receive with extra arguments)",
        ));
    }
    if tag.is_none() && !has_raw {
        return Ok(None);
    }
    if owl && !has("@owl") && has("@owl_param") {
        return Err(ext_err(
            n,
            "`@owl_param` without `@owl` (an extern in OwlProgram's hvcc fork, a plain bus in \
             pdlang's bus code)",
        ));
    }
    match n.args.first() {
        Some(Arg::Sym(s)) if plain_symbol(s) => {}
        Some(Arg::Sym(_)) => {
            return Err(ext_err(n, "a `$`, backslash or quote in the name"));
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
        // [P1]: defaults, then args[2], [3], [4] as float and [5] as str, in order; a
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
                                "a non-numeric min / max / default `{}` (hvcc warns \"must be \
                                 numbers\" and keeps the values read so far; hvcc accepts it)",
                                s
                            ),
                        ))
                    }
                    Err(false) => {
                        return Err(ext_err(
                            n,
                            &format!("`{}` (Python's float() may read it as a number)", s),
                        ))
                    }
                },
            };
            match i {
                0 => at.min = Some(v),
                1 => at.max = Some(v),
                _ => at.default = Some(v),
            }
        }
        match n.args.get(5) {
            // The fork's `@hv_param` has no `type` key (PdReceiveObject.py:54-61).
            _ if owl => at.typ = None,
            None => {}
            Some(Arg::Sym(s)) => at.typ = Some(s.clone()),
            Some(_) => {
                return Err(ext_err(
                    n,
                    "a numeric parameter type (hvcc keeps the token's text)",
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
            return Err(cerr(
                n,
                &format!(
                    "default parameter value is less than the minimum ({} < {}; \"{} will not be \
                     exported\", an ERROR): {}",
                    d, mn, what, HVCC_REJECTS
                ),
            ));
        }
        if !le(d, mx) {
            return Err(cerr(
                n,
                &format!(
                    "default parameter value is greater than the maximum ({} > {}; \"{} will not \
                     be exported\", an ERROR): {}",
                    d, mx, what, HVCC_REJECTS
                ),
            ));
        }
    }
    if has_raw && owl {
        // `self.__attributes.update(pd_owl_args)`; extern forced to "param".
        let o = parse_pd_owl_args(n)?;
        at.min = o.min;
        at.max = o.max;
        at.default = o.default;
        at.owl = o.owl;
        kind = Some(ExternKind::Param);
    } else if has_raw {
        let raw = parse_pd_raw_args(n)?;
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
                    "a non-finite min / max / default `{}` (hvcc's generated C writes it as `{}f`, \
                     which is not a C float literal)",
                    v, v
                ),
            ));
        }
    }
    Ok(kind.map(|k| (k, at)))
}

/// Cycle 58: pd2hv's `parse_pd_raw_args` ([P5]) on `n`'s args. Its keys are walked in a Python
/// SET's order (the string-hash order of the process), so every case whose result depends on
/// that order is refused; the rest is the dict hvcc builds, error for error.
fn parse_pd_raw_args(n: &Node) -> Result<ExternAttrs, String> {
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
    let num = |t: Option<&RawTok>| -> Result<Option<f64>, String> {
        match t {
            None => Ok(None),
            Some(RawTok::N(v)) => Ok(Some(*v)),
            Some(RawTok::S(s)) => match py_float_sym(s) {
                Ok(v) => Ok(Some(v)),
                Err(true) => Ok(None),
                Err(false) => Err(ext_err(
                    n,
                    &format!("`{}` (Python's float() may read it as a number)", s),
                )),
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
                        "a numeric `@raw` / `@owl` value (hvcc keeps the token's text)",
                    ))
                }
            }
        }
    }
    if raw_vals.len() == 2 && raw_vals[0] != raw_vals[1] {
        return Err(ext_err(
            n,
            "both `@raw` and `@raw_param` with different values (hvcc's result depends on Python's \
             set iteration order)",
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
                    return Err(rej(format!("`{}` annotation is missing its value", tag)));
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
                        "`{}` set both by `@raw`'s numbers and by `@raw_{}` (hvcc's result depends \
                         on Python's set iteration order)",
                        k, k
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

/// OwlProgram's hvcc fork's `parse_pd_owl_args` (`interpreters/pd2hv/pdowl.py:19-63`) on `n`'s
/// args: min 0, max 1, default `None`; the keys `@owl`, `@owl_min`, `@owl_max`, `@owl_default`,
/// `@owl_param` walked in that (list) order, each at its first element: `@owl` / `@owl_param` set
/// `owl` to the next token (none: a PdOwlException, an ERROR); `@owl` then reads min / max /
/// default from the next three tokens until the first that is missing or not a number; each
/// `@owl_<k>` sets `k` from the next token (missing or not a number: an ERROR). No token is
/// rewritten and no range is checked.
fn parse_pd_owl_args(n: &Node) -> Result<ExternAttrs, String> {
    let idx = |k: &str| {
        n.args
            .iter()
            .position(|a| matches!(a, Arg::Sym(s) if s == k))
    };
    let rej = |m: String| {
        cerr(
            n,
            &format!(
                "{} (a PdOwlException in OwlProgram's hvcc fork, an ERROR): {}",
                m, HVCC_REJECTS
            ),
        )
    };
    // A token as `float()` reads it: Ok(None) = a ValueError.
    let num = |a: &Arg| -> Result<Option<f64>, String> {
        match a {
            Arg::Num(v) => Ok(Some(*v)),
            Arg::Sym(s) => match py_float_sym(s) {
                Ok(v) => Ok(Some(v)),
                Err(true) => Ok(None),
                Err(false) => Err(ext_err(
                    n,
                    &format!("`{}` (Python's float() may read it as a number)", s),
                )),
            },
        }
    };
    let mut at = ExternAttrs {
        min: Some(0.0),
        max: Some(1.0),
        ..ExternAttrs::default()
    };
    for key in ["@owl", "@owl_min", "@owl_max", "@owl_default", "@owl_param"] {
        let Some(i) = idx(key) else { continue };
        if key == "@owl" || key == "@owl_param" {
            match n.args.get(i + 1) {
                None => {
                    return Err(rej(format!(
                        "`{}` annotation missing assigned parameter",
                        key
                    )))
                }
                Some(Arg::Sym(s)) => at.owl = Some(s.clone()),
                Some(Arg::Num(_)) => {
                    return Err(ext_err(
                        n,
                        "a numeric `@owl` / `@owl_param` value (the fork keeps the token's text)",
                    ))
                }
            }
            if key == "@owl" {
                for k in 0..3 {
                    let Some(v) = n.args.get(i + 2 + k).map(num).transpose()?.flatten() else {
                        break;
                    };
                    match k {
                        0 => at.min = Some(v),
                        1 => at.max = Some(v),
                        _ => at.default = Some(v),
                    }
                }
            }
        } else {
            let v = match n.args.get(i + 1) {
                None => return Err(rej(format!("`{}` annotation is missing its value", key))),
                Some(a) => match num(a)? {
                    Some(v) => v,
                    None => {
                        let s = match a {
                            Arg::Sym(s) => s.clone(),
                            Arg::Num(_) => String::new(),
                        };
                        return Err(rej(format!(
                            "`{}` annotation value `{}` is not numeric",
                            key, s
                        )));
                    }
                },
            };
            match key {
                "@owl_min" => at.min = Some(v),
                "@owl_max" => at.max = Some(v),
                _ => at.default = Some(v),
            }
        }
    }
    Ok(at)
}

/// Python 2.7's `hash()` of an ASCII `str` / `unicode` on a 64-bit build without `-R`
/// (Objects/stringobject.c `string_hash`), as an unsigned word (the dict uses `(size_t)hash`).
fn py27_hash(s: &str) -> u64 {
    let b = s.as_bytes();
    let Some(&b0) = b.first() else { return 0 };
    let mut x = (b0 as u64) << 7;
    for &c in b {
        x = x.wrapping_mul(1_000_003) ^ c as u64;
    }
    x ^= b.len() as u64;
    if x == u64::MAX {
        x = u64::MAX - 1; // -1 is reserved: -2
    }
    x
}

/// The iteration order of a Python 2.7 dict built by inserting the distinct `keys` in order into
/// an empty dict (Objects/dictobject.c: 8 slots, open addressing `i = 5i + perturb + 1`,
/// `perturb >>= 5`; resized to the first power of two above 4 * used once 3 * fill >= 2 * size,
/// old entries reinserted in slot order). The fork's `getParameterInfo` lists its extern receivers
/// so: ir2c's `filter_extern` (`generators/ir2c/ir2c.py:128-131`) rebuilds the sorted receiver
/// dict as a plain dict, which `Heavy_NAME.cpp:92` walks.
pub(crate) fn py27_dict_order(keys: &[String]) -> Vec<usize> {
    fn insert(tab: &mut [Option<usize>], h: &[u64], k: usize) {
        let mask = tab.len() as u64 - 1;
        let mut i = h[k] & mask;
        let mut perturb = h[k];
        while tab[(i & mask) as usize].is_some() {
            i = (i << 2)
                .wrapping_add(i)
                .wrapping_add(perturb)
                .wrapping_add(1);
            perturb >>= 5;
        }
        tab[(i & mask) as usize] = Some(k);
    }
    let h: Vec<u64> = keys.iter().map(|k| py27_hash(k)).collect();
    let mut tab: Vec<Option<usize>> = vec![None; 8];
    for k in 0..keys.len() {
        insert(&mut tab, &h, k);
        let used = k + 1;
        if used * 3 >= tab.len() * 2 {
            let minused = if used > 50000 { 2 } else { 4 } * used;
            let mut size = 8;
            while size <= minused {
                size <<= 1;
            }
            let old: Vec<usize> = tab.iter().flatten().copied().collect();
            tab = vec![None; size];
            for o in old {
                insert(&mut tab, &h, o);
            }
        }
    }
    tab.into_iter().flatten().collect()
}

/// Cycle 58: hvcc's code key of an extern name ([V2] [V4]: a leading `_` before a digit).
fn extern_key(name: &str) -> String {
    if name.as_bytes().first().is_some_and(|b| b.is_ascii_digit()) {
        format!("_{}", name)
    } else {
        name.to_string()
    }
}

/// Cycle 58: the host parameters of `patch` (its extern receives and sends; the MIDI output
/// abstractions' `s __hv_<x>out @hv_param` are cycle 55's and not listed, as hvcc filters them
/// from its out parameters, [C2]). `Ok(None)`: no extern at all. Grouping ([V3]): every receive
/// of a name is one receiver whose extern is the group's one non-None kind (two kinds: hvcc's
/// ERROR) and whose attributes are its first non-empty dict (another, different, non-empty one:
/// hvcc's ERROR). Sends of one name must agree too (hvcc keeps one of them in its metadata,
/// [C2]; pdlang does not model which). Returns (descriptor, in-receiver names + kinds, extern
/// send nodes + hash). Each declaration is read in `patch.compat` ([`extern_decl_in`]); under
/// `owl-param` the descriptor is the owl oracle's: the receivers in the fork's order, the sends
/// with no attributes.
#[allow(clippy::type_complexity)]
pub fn host_params(
    patch: &Patch,
) -> Result<
    Option<(
        Vec<HostParam>,
        Vec<(String, ExternKind)>,
        HashMap<usize, u32>,
    )>,
    String,
> {
    let owl = patch.compat.owl("owl-param");
    let mut recv: Vec<(String, Option<(ExternKind, ExternAttrs)>, &Node)> = Vec::new();
    let mut send: Vec<(String, (ExternKind, ExternAttrs), &Node)> = Vec::new();
    // Names + kinds of EVERY extern receive (connected or not): each is a host receiver, so the queue
    // accepts it (an unconnected one dispatches to nothing, as hvcc drops a message to it, [G4]).
    let mut all_recv: BTreeMap<String, ExternKind> = BTreeMap::new();
    let mut send_hash: HashMap<usize, u32> = HashMap::new();
    let mut any = false;
    // hvcc REMOVES a receive whose outlet has no connection and a send whose inlet has none
    // (HLangReceive / HLangSend.reduce, connection format `_`, a warning; quote [V6] [V7]) before
    // grouping, the name rule ([V1] [V2]) and the metadata, so only connected externs count there.
    let has_out = |n: &Node| patch.edges.iter().any(|e| e.src_node == n.index);
    let has_in = |n: &Node| patch.edges.iter().any(|e| e.dst_node == n.index);
    for n in &patch.nodes {
        if !(is_recv_obj(n) || is_send_obj(n)) {
            continue;
        }
        if is_send_obj(n) && host_send_of(n).is_some() {
            continue; // cycle 55's MIDI output sends
        }
        let mut d = extern_decl_in(n, patch.compat)?;
        if owl && is_send_obj(n) {
            // The fork's IR send (`core/hv2ir/HIrSend.py:31-41`) carries no attributes: the
            // oracle's descriptor (harness/param_vectors.py `write_meta`) reads 0 / 0 / 0, "" / "".
            if let Some((_, a)) = d.as_mut() {
                *a = ExternAttrs::default();
            }
        }
        let Some(Arg::Sym(nm)) = n.args.first() else {
            continue;
        };
        if let Some((k, _)) = &d {
            any = true;
            if is_recv_obj(n) {
                all_recv.entry(nm.clone()).or_insert(*k);
            } else {
                send_hash.insert(n.index, hv_hash_str(nm));
            }
            let live = if is_recv_obj(n) {
                has_out(n)
            } else {
                has_in(n)
            };
            if live && !extern_name_ok(nm) {
                return Err(cerr(
                    n,
                    &format!(
                        "parameter and event names may only contain alphanumeric characters or \
                         underscore: `{}`: {}",
                        nm, HVCC_REJECTS
                    ),
                ));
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
            return Err(cerr(
                g[0].1,
                &format!(
                    "parameter `{}` has conflicting extern types (param != event): {}",
                    nm, HVCC_REJECTS
                ),
            ));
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
                return Err(cerr(
                    n,
                    &format!(
                        "conflicting min/max/default values for parameter `{}`: {}",
                        nm, HVCC_REJECTS
                    ),
                ));
            }
        }
        let a = attrs.first().map(|(a, _)| (*a).clone()).unwrap_or_default();
        ins.push((extern_key(nm), nm.clone(), kind, a));
    }
    // hvcc sorts by the code KEY (`_` before a leading digit), not the name ([G1] [C2]).
    ins.sort_by(|a, b| a.0.cmp(&b.0));
    let mut outs: BTreeMap<(u8, String), (String, ExternAttrs)> = BTreeMap::new();
    for (nm, (k, a), n) in &send {
        let key = (*k as u8, extern_key(nm));
        if let Some((_, a0)) = outs.get(&key) {
            if a0 != a {
                return Err(ext_err(
                    n,
                    &format!(
                        "two extern sends `{}` with different attributes (hvcc's metadata keeps \
                         one of them; pdlang does not model which)",
                        nm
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
    // [C1] for every list (the in-parameter / in-event pair of the receives is checked first, with
    // its cycle-47 text, by check_hvcc_rejects; `@raw` / `@owl` receives and the sends here).
    let lists: [(&str, Vec<String>); 4] = [
        (
            "input parameter",
            ins.iter()
                .filter(|x| x.2 == ExternKind::Param)
                .map(|x| x.0.clone())
                .collect(),
        ),
        (
            "input event",
            ins.iter()
                .filter(|x| x.2 == ExternKind::Event)
                .map(|x| x.0.clone())
                .collect(),
        ),
        (
            "output parameter",
            outs.keys()
                .filter(|k| k.0 == 0)
                .map(|k| k.1.clone())
                .collect(),
        ),
        (
            "output event",
            outs.keys()
                .filter(|k| k.0 == 1)
                .map(|k| k.1.clone())
                .collect(),
        ),
    ];
    for (kind, keys) in &lists {
        for i in 0..keys.len() {
            for j in i + 1..keys.len() {
                if keys[i].to_uppercase() == keys[j].to_uppercase() {
                    return Err(format!(
                        "control: conflicting {} names `{}` and `{}` (extern names become \
                         capitalised enums; capital letters may not be the only difference): {}",
                        kind, keys[i], keys[j], HVCC_REJECTS
                    ));
                }
            }
        }
    }
    let f = |v: Option<f64>| v.map(c_float_literal).unwrap_or(0.0);
    let mut desc = Vec::new();
    // [G4]: getParameterInfo = the extern receivers in key order (params and events together); the
    // fork's: in the order of a Python 2 dict of those keys ([`py27_dict_order`]).
    let order: Vec<usize> = if owl {
        let keys: Vec<String> = ins.iter().map(|x| x.0.clone()).collect();
        py27_dict_order(&keys)
    } else {
        (0..ins.len()).collect()
    };
    for (_, nm, k, a) in order.iter().map(|&i| &ins[i]) {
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
    // [C2] [G5]: then the out parameters, then the out events, each in key order.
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

/// Cycle 58: the descriptor as text, one line per entry, in the format the parameter oracle's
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

/// Cycle 58: does `patch` hold an extern receive / send of the parameter path?
pub fn has_host_param(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| {
        (is_recv_obj(n) || (is_send_obj(n) && host_send_of(n).is_none()))
            && !matches!(extern_decl_in(n, patch.compat), Ok(None))
    })
}

/// Cycle 58: the receive / send name of a bus node, extern or not (an extern's name is its first
/// arg; every other node keeps `bus_name`'s rules).
pub(super) fn qbus_name(n: &Node) -> Result<String, String> {
    match extern_decl(n) {
        Ok(Some(_)) => match n.args.first() {
            Some(Arg::Sym(s)) => Ok(s.clone()),
            _ => bus_name(n),
        },
        Err(e) => Err(e),
        Ok(None) => bus_name(n),
    }
}

pub(super) fn midi_lib(name: &str) -> Option<&'static str> {
    Some(match name {
        "notein" => LIB_NOTEIN,
        "ctlin" => LIB_CTLIN,
        "bendin" => LIB_BENDIN,
        "pgmin" => LIB_PGMIN,
        "touchin" => LIB_TOUCHIN,
        "polytouchin" => LIB_POLYTOUCHIN,
        "midiin" => LIB_MIDIIN,
        "midirealtimein" => LIB_MIDIREALTIMEIN,
        // Cycle 55: the MIDI output objects (cycle 89: and `midiout`).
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

/// The libs/pd text a MIDI object of class `name` is spliced from in `compat`: under owl mode's `owl-midi-in`
/// (docs/DESIGN-owl-mode.md O8) the hvcc fork's `notein` / `ctlin` / `bendin` / `pgmin` / `touchin` / `midiin`
/// (`OWL_*`), every other class and mode hvcc's ([`midi_lib`]). The fork has no `polytouchin` /
/// `midirealtimein` (F12), so those keep hvcc's text.
pub(super) fn midi_lib_in(name: &str, compat: CompatMode) -> Option<&'static str> {
    if compat.owl("owl-midi-in") {
        let fork = match name {
            "notein" => Some(OWL_NOTEIN),
            "ctlin" => Some(OWL_CTLIN),
            "bendin" => Some(OWL_BENDIN),
            "pgmin" => Some(OWL_PGMIN),
            "touchin" => Some(OWL_TOUCHIN),
            "midiin" => Some(OWL_MIDIIN),
            _ => None,
        };
        if fork.is_some() {
            return fork;
        }
    }
    midi_lib(name)
}

/// The fewest floats a host message must carry for the host target of a receiver name whose receivers are `rs` (nodes
/// of the expanded patch `p`, `origin` = the MIDI object each spliced node came from): 1, unless one of them is the
/// `r __hv_<x>in` of a body [`midi_lib_in`] took from the hvcc fork, whose message boxes read the host message's
/// atoms by `\$k` (notein's `\$3 \$1`, ctlin's `\$2 \$3 \$1`, bendin's `\$2 \$1`): then the highest `k`. hvcc's C
/// reads a `\$k` past the message's end without a check (`msg_setElementToFrom`, an `hv_assert` only), so a shorter
/// message has no defined result there; pdlang builds no target for it, and `pdlang_send_message` answers 0 for that
/// float count, as for any count a receiver was not compiled for.
#[allow(dead_code)]
pub(super) fn midi_host_min_floats(p: &Patch, origin: &SynOrigin, rs: &[usize]) -> u32 {
    let mut k0 = 1;
    for r in rs {
        let Some((_, class)) = origin.get(r) else {
            continue;
        };
        let Some(src) = midi_lib_in(class, p.compat) else {
            continue;
        };
        if Some(src) == midi_lib(class) {
            continue;
        }
        for rec in src.split(";\n") {
            let t: Vec<&str> = rec.split_whitespace().collect();
            if t.get(1) != Some(&"msg") {
                continue;
            }
            for tok in t.iter().skip(4) {
                if let Some(k) = tok.strip_prefix("\\$").and_then(|d| d.parse::<u32>().ok()) {
                    k0 = k0.max(k);
                }
            }
        }
    }
    k0
}

/// Cycle 54: a patch with a MIDI input object goes to the run-time queue path; only when no edge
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

/// Cycle 59 (B67): a run-time message into an `osc~`'s PHASE inlet (sPhasor_k_onMessage inlet 1, quotes
/// paramsig-cycle59 [S4]: `phase = (hv_uint32_t)(wrap01(p) * 2^32)` with hvcc's while-loop wrap) is not
/// lowered on the run-time queue (hvcc accepts it).
pub(crate) const QUEUE_OSC_PHASE_REFUSAL: &str = "a run-time message into the phase inlet of `osc~` is not \
     lowered (B67: the run-time control queue drives an osc~'s frequency inlet only; hvcc accepts it)";

/// Cycle 95 (w1-ctlsig, B70): the same for a `phasor~`'s phase inlet 1 (`sPhasor_k_onMessage`, quotes `ctlsig-cycle95` CS05): a
/// message whose value is only known at run time needs hvcc's unbounded `while (p < 0) p += 1; while (p > 1) p -= 1;` loops
/// (they do not terminate for a large |p|), so only a constant phase (a message box's float, a folded constant) is lowered.
pub(crate) const QUEUE_PHASOR_PHASE_REFUSAL: &str = "a run-time message into the phase inlet of `phasor~` whose value is only known at \
     run time is not lowered (hvcc wraps it with unbounded `while` loops before (uint32)(p * 2^32); the run-time control queue \
     lowers a constant phase only; hvcc accepts it)";

/// Cycle 95 (w1-ctlsig, B70): the `phasor~` twin of [`QUEUE_OSC_PHASE_WRAP_REFUSAL`].
pub(crate) const QUEUE_PHASOR_PHASE_WRAP_REFUSAL: &str = "a run-time-queue message into the phase inlet of `phasor~` whose phase \
     wraps to exactly 1.0 or is not finite ((hv_uint32_t)(p * 2^32) is undefined in C) is not lowered";

/// Cycle 68 (w1-fm4, Rule E): a CONSTANT phase on the run-time queue whose hvcc wrap (`while (p < 0) p += 1; while
/// (p > 1) p -= 1;`, quotes fm4-cycle68 [O4] [O5]) ends at exactly 1.0 or is not finite: `(hv_uint32_t)(p * 2^32)` is
/// undefined in C there.
pub(crate) const QUEUE_OSC_PHASE_WRAP_REFUSAL: &str = "a run-time-queue message into the phase inlet of `osc~` whose phase \
     wraps to exactly 1.0 or is not finite ((hv_uint32_t)(p * 2^32) is undefined in C) is not lowered";

/// Cycle 67 (w1-fm3, Rule C): a queue-lowered `snapshot~` in a patch that also has an `env~` (their joint signal
/// order on the queue is not modelled).
pub(crate) const QUEUE_SNAP_ENV_REFUSAL: &str = "a run-time-queue `snapshot~` in a patch that also has an `env~` is not \
     lowered (their joint hvcc signal order on the run-time queue is not modelled; hvcc accepts it)";

/// Cycle 59 (B67): hvcc REJECTS a signal binop inlet fed by both a signal and a control connection
/// (HLangBinop.reduce, quotes paramsig-cycle59 [V2]: "A binary operator cannot have both a signal and control
/// connection to the same inlet").
pub(crate) const MIXED_INLET_REFUSAL: &str = "a signal binop inlet has both a signal and a control connection \
     (hvcc rejects it: \"A binary operator cannot have both a signal and control connection to the same inlet\")";

/// Cycle 90: does inlet `inlet` of `n`, a VANILLA signal binop or a cyclone comparison, have both a signal and a control
/// edge (hvcc rejects it, [`MIXED_INLET_REFUSAL`])? False for any other node.
pub(super) fn binop_inlet_is_mixed(p: &Patch, n: &Node, inlet: usize) -> bool {
    if n.kind != NodeKind::Object
        || !(VANILLA_SIG_BINOPS.contains(&n.name.as_str())
            || crate::cyclone_classes::is_cyclone_comparison(&n.name))
    {
        return false;
    }
    let is_sig = |i: usize| {
        p.node(i)
            .map(|x| {
                is_signal_obj(x) && !matches!(x.name.as_str(), "snapshot~" | "threshold~" | "env~")
            })
            .unwrap_or(false)
    };
    let ins: Vec<&Edge> = p
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
        .collect();
    ins.iter().any(|e| is_sig(e.src_node)) && ins.iter().any(|e| !is_sig(e.src_node))
}

/// Cycle 59: the first (node order) VANILLA signal binop with an inlet fed by a signal AND a control edge.
pub(super) fn mixed_binop_inlet(p: &Patch) -> Option<&Node> {
    let is_sig = |i: usize| {
        p.node(i)
            .map(|n| {
                is_signal_obj(n) && !matches!(n.name.as_str(), "snapshot~" | "threshold~" | "env~")
            })
            .unwrap_or(false)
    };
    p.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && VANILLA_SIG_BINOPS.contains(&n.name.as_str())
            && (0..2).any(|inlet| {
                let ins: Vec<&Edge> = p
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
                    .collect();
                ins.iter().any(|e| is_sig(e.src_node)) && ins.iter().any(|e| !is_sig(e.src_node))
            })
    })
}

/// Cycle 99 (w2-binsc, B-OP7 (e)): pdlang's front end reads a `pd` sub-patch FLAT when the file's `~` objects are all in the root
/// canvas (docs/DESIGN-parser.md 2.6 D3; pdtree.rs `legacy::nested`, quotes99b PD01 PD02): the sub-patch's objects take root node
/// numbers and its `#X connect` lines are read as root connections. A mixed inlet found in such a graph can come from those
/// misread lines (FmPerc `fmperc.pd` and Kick_Drum `Kick.pd`: hvcc, which numbers each canvas on its own, BC10 BC13, sees no mixed
/// inlet and compiles both, logs/shapes99b_*.txt), so [`MIXED_INLET_REFUSAL`]'s claim "hvcc rejects it" is not made for them.
pub(crate) const FLAT_SUBPATCH_REFUSAL: &str = "the patch has a `pd` sub-patch that pdlang's front end reads flat (a file whose `~` \
     objects are all in the root canvas: docs/DESIGN-parser.md D3), so the sub-patch's objects take root node numbers and its \
     connections are read as root connections; the signal / control mix found at this inlet may be that misreading (hvcc reads \
     each canvas on its own and is not shown to reject the patch), and the patch is not lowered";

/// Cycle 99 (w2-binsc, B-OP7 (e)): an input of the inlet is a `pd @hv_obj <type>` box. pd2hv turns the box into a Heavy object of
/// `<type>` (an hvcc IR object, quotes99b BC12) and types a connection by the SOURCE outlet's descriptor (BC06 BC08: `__rpole~f` has a
/// signal outlet, BC09). pdlang keeps no type for the box (a Placeholder `restore`) and counts it as a control source, so the
/// mix it reports is not hvcc's rule (Dustbowl `Dustbowl13.pd`: all three inputs of its `+~` are signals).
pub(crate) const IR_BOX_REFUSAL: &str = "an input of this signal binop is a `pd @hv_obj <type>` box, an hvcc IR object that pdlang \
     does not lower and keeps no type for (hvcc types the connection from the IR descriptor of <type>, so this is not hvcc's \
     mixed-inlet rule); node";

/// Cycle 99: the first object left in the graph by a flat-parsed sub-patch: a control `inlet` / `outlet` (a flattened sub-patch has
/// its lets spliced away, so one that is still a node means the sub-patch was read flat).
pub(super) fn flat_subpatch_let(p: &Patch) -> Option<&Node> {
    p.nodes
        .iter()
        .find(|n| n.kind == NodeKind::Object && matches!(n.name.as_str(), "inlet" | "outlet"))
}

/// Cycle 99: the diagnostic for a signal binop `n` that pdlang's reading shows with a signal and a non-signal connection on one
/// inlet. The gate that refuses the patch is unchanged ([`mixed_binop_inlet`], [`binop_inlet_is_mixed`]); only the CLAIM is
/// narrowed to what is true: hvcc's rejection (`MIXED_INLET_REFUSAL`) only where the graph pdlang read is the patch's own and
/// every source has a type. A flat-parsed sub-patch ([`FLAT_SUBPATCH_REFUSAL`]) is named first, then a `pd @hv_obj` box source
/// ([`IR_BOX_REFUSAL`]).
pub(super) fn binop_mix_refusal(p: &Patch, n: &Node) -> String {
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
    cerr(n, MIXED_INLET_REFUSAL)
}

/// Cycle 59 (B67): is `n` a signal object the run-time queue writes: a `sig~` (incl. pd2hv's inserted
/// binop var, [P1] [P3]) with a CONTROL edge into inlet 0 and no signal edge, or an `osc~` with a control
/// edge into inlet 0 or 1 and NO signal on its frequency inlet 0 (its inner phasor is `__phasor_k~f`, [V3])?
pub(super) fn q_sig_target(p: &Patch, n: &Node) -> bool {
    q_sig_target_c62(p, n)
        || q_line_target(p, n)
        || q_bp_target(p, n)
        || q_phasor_target(p, n)
        || q_lop_target(p, n)
        || q_osc_phase_target(p, n)
        || q_vcf_target(p, n)
        || q_biquad_target(p, n)
}

/// Cycle 69 (w1-fm5, quotes fm5-cycle69 [V1]): a `vcf~` whose q inlet 2 has at least one edge, every one from a
/// CONTROL object, and every edge into its signal inlets 0 / 1 from a SIGNAL object (nothing into another inlet):
/// the queue runs libs/pd vcf~.pd's q chain (`[f $1]` -> `[moses 1e-05]` -> invq / ampcorrect / min~ right) on each
/// q message ([`vcf_q_values`] at run time).
pub(super) fn q_vcf_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "vcf~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == 2)
        && ins.iter().all(|e| match e.dst_inlet {
            0 | 1 => is_sig(e),
            2 => !is_sig(e),
            _ => false,
        })
}

/// Cycle 69 (w1-fm5): libs/pd vcf~.pd's q chain folded for a q value (quotes fm5-cycle69 [V1] [V9] [V10]), cBinop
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

/// Cycle 134 (w1-pdfiltcoef): Pd 0.56-5's `sigbiquad_list` (libpd.a d_filter.o, 35ea9b65:harness/evidence/pdfiltcoef-cycle134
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

/// Cycle 134 (w1-pdfiltcoef): a `set` / `clear` message into a pd-mode `biquad~` (Pd's sigbiquad_set, which writes the
/// filter's two state words) is not built.
pub(crate) const PD_BIQUAD_SET_REFUSAL: &str =
    "a `set` / `clear` message into `biquad~` (Pd's sigbiquad_set, the \
     filter's state) is not supported in libpd / pdlang mode";

/// Cycle 134 (w1-pdfiltcoef): [`pd_biquad_list`]'s stability test, as libpd.a's `comiss` branches.
pub fn pd_biquad_stable(fb1: f32, fb2: f32) -> bool {
    let d = fb1 * fb1 + 4.0 * fb2;
    if d < 0.0 {
        fb2 >= -1.0
    } else {
        // libpd.a tests `!(fb1 > 2)`, true for a NaN fb1; `fb1 >= -2` is false for it, so `<=` is the same test.
        (-2.0..=2.0).contains(&fb1) && fb1 + fb2 <= 1.0 && fb1 - fb2 >= -1.0
    }
}

/// Cycle 134 (w1-pdfiltcoef, libpd / pdlang mode): a `biquad~` whose left inlet takes at least one CONTROL edge and at
/// least one SIGNAL edge, with nothing into another inlet: the queue runs Pd's `sigbiquad_list` on each list
/// ([`pd_biquad_list`]) into five coefficient cells the signal reads each sample. (A float there is Pd's input
/// scalar, unused while a signal is connected, so the queue ignores it.) hvcc mode: never.
pub(super) fn q_biquad_target(p: &Patch, n: &Node) -> bool {
    if !p.compat.follows_pd() || n.kind != NodeKind::Object || n.name != "biquad~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().all(|e| e.dst_inlet == 0)
        && ins.iter().any(|e| is_sig(e))
        && ins.iter().any(|e| !is_sig(e))
}

/// Cycle 68 (w1-fm4, Rule D, quotes fm4-cycle68 [L1] [L2]): a `lop~` / `hip~` whose cutoff inlet 1 has at least one
/// edge, every one from a CONTROL object, every edge into its signal inlet 0 from a SIGNAL object, and no edge into
/// any other inlet: the queue runs libs/pd lop~.pd / hip~.pd's coefficient chain on each cutoff message.
pub(super) fn q_lop_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "lop~" | "hip~") {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == 1)
        && ins.iter().all(|e| match e.dst_inlet {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// Cycle 68 (w1-fm4, Rule E, quotes [O1] [O2] [O4]): an `osc~` with a SIGNAL frequency (every inlet-0 edge from a
/// signal object, at least one: HLangPhasor's `__phasor~f`) and at least one CONTROL edge into its phase inlet 1
/// (every inlet-1 edge from a control object): the queue sets the phase (sPhasor_onMessage inlet 1).
pub(super) fn q_osc_phase_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "osc~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == 0)
        && ins.iter().any(|e| e.dst_inlet == 1)
        && ins.iter().all(|e| match e.dst_inlet {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// Cycle 68 (w1-fm4, Rule E): an osc~ the queue drives that has a CONTROL edge into its phase inlet 1 (either
/// [`q_osc_phase_target`] or the k-rate frequency target of cycle 59 with a phase edge). Cycle 95 (w1-ctlsig, B70): a
/// queue-driven `phasor~` ([`q_phasor_target`]) with a control edge into its phase inlet 1 is the same shape (quotes
/// `35ea9b65:harness/evidence/ctlsig-cycle95/hvcc_quotes95.txt` CS05: `sPhasor_k_onMessage` inlet 1 is `sPhasor_k_updatePhase`).
pub(super) fn q_has_phase_edge(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "osc~" | "phasor~")
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == 1
                && !p.node(e.src_node).map(is_signal_obj).unwrap_or(false)
        })
}

/// Cycle 67 (w1-fm3, quotes fm3-cycle67 [P1]-[P5]): a `phasor~` whose every incoming edge is a CONTROL edge into its
/// frequency inlet 0 (at least one): HLangPhasor's `__phasor_k~f`, its increment driven by the queue exactly as an
/// osc~'s frequency (sPhasor_k_updateFrequency). Cycle 95 (w1-ctlsig, B70, quotes `ctlsig-cycle95` CS02 CS05): the
/// phase inlet 1 may take control edges too (HLangPhasor picks the form from inlet 0 alone; `sPhasor_k_onMessage` inlet
/// 1 sets the phase), and a `phasor~` with control edges into inlet 1 ONLY keeps its creation frequency. A SIGNAL edge
/// into either inlet, or any edge into another inlet, still makes it no target.
pub(super) fn q_phasor_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "phasor~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    !ins.is_empty() && ins.iter().all(|e| !is_sig(e) && e.dst_inlet <= 1)
}

/// Cycle 63 (B70): a `line~` with a CONTROL edge and no signal edge (libs/pd/line~.pd: both inlets go to
/// heavy `__line~f`, which ignores the inlet, quotes fire1-cycle63 [L1] [L4]): the queue drives its state.
pub(super) fn q_line_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "line~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    !ins.is_empty() && ins.iter().all(|e| !is_sig(e) && e.dst_inlet <= 1)
}

/// Cycle 63 (B70): a `bp~` whose centre-frequency inlet 1 has a CONTROL edge, with no edge into its q
/// inlet 2 and no control edge into its signal inlet 0 (quotes [B1]: each fc message reruns bp~'s
/// coefficient chain with the creation q and the loadbang's sample rate).
pub(super) fn q_bp_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "bp~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().any(|e| e.dst_inlet == 1)
        && ins.iter().all(|e| match e.dst_inlet {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
}

/// Cycle 115 (w1-envthr, D2): an `env~` / `threshold~` box, whose outlets carry messages (libpd / pdlang mode queue).
/// Cycle 150 (w1-tabplaydone): `tabplay~`'s right outlet carries messages too (an edge check: `pd_ctl_outlet`).
pub(super) fn pd_sigctl_src(s: &Node) -> bool {
    s.kind == NodeKind::Object && matches!(s.name.as_str(), "env~" | "threshold~")
}

/// Cycle 59 (B67): the cycle-59..62 queue signal targets (`sig~`, `osc~`), kept so that a patch only the
/// cycle-63 targets make eligible keeps its earlier refusal text when the queue refuses it (B26).
pub(super) fn q_sig_target_c62(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "sig~" | "osc~") {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    // Cycle 97 (w2-hpsig, _LICH_2LFO_GATER, quotes hpsig-cycle97 HP16 HP17): for a `sig~` (the var pd2hv puts in front of a
    // signal binop's control inlet, or a user's `sig~`) a queue-lowered `snapshot~` is a CONTROL source: its float is a message
    // scheduled for the next sample (`__hv_sample_f`), which the queue delivers to the var's cell like any other message.
    let snap_ctl = n.name == "sig~";
    // Cycle 115 (w1-envthr, D2): in libpd / pdlang mode an `env~` / `threshold~` outlet is a CONTROL source too (Pd's
    // message, delivered at the next tick start by the queue).
    let pd = p.compat.follows_pd();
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
    let sig0 = ins.iter().any(|e| e.dst_inlet == 0 && is_sig(e));
    ctl && !sig0 && (n.name == "osc~" || ins.iter().all(|e| e.dst_inlet == 0))
}

/// Cycle 59 (B67): a host-parameter patch whose control part meets the signal graph ONLY through
/// edges from a control object into a run-time queue signal target ([`q_sig_target`]); no signal ->
/// control edge. (`midi_decoupled` patches pass trivially.)
pub(super) fn param_coupling_ok(patch: &Patch) -> bool {
    param_coupling_with(patch, q_sig_target)
}

/// Cycle 63: [`param_coupling_ok`] with the cycle-59..62 targets only.
pub(super) fn param_coupling_ok_c62(patch: &Patch) -> bool {
    param_coupling_with(patch, q_sig_target_c62)
}

/// Cycle 67 (w1-fm3, Rule C, quotes fm3-cycle67 [S1] [S2]): a `snapshot~` the run-time queue lowers: every incoming
/// edge into inlet 0 (its one `inlet~ -~>`), at least one from a SIGNAL object and at least one from a control
/// object (the message that arms it).
pub(super) fn q_snap_node(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "snapshot~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    ins.iter().all(|e| e.dst_inlet == 0)
        && ins.iter().any(|e| is_sig(e))
        && ins.iter().any(|e| !is_sig(e))
}

/// Cycle 67 (w1-fm3): the HOST-PARAMETER path's coupling check: [`param_coupling_ok`] plus a [`q_snap_node`]
/// `snapshot~` in both directions (a control edge into it, an edge out of it into a control object). Only the
/// host-parameter route uses it (every other route keeps its own check, B26).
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
        || (!is_signal_obj(s) && (q_sig_target(patch, d) || q_snap_node(patch, d)))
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

/// Cycle 67 (w1-fm3 step 1, unmask): the coupling edges [`param_coupling_ok`] rejects, in edge order, each
/// described as `<kind>: `S` (node a) outlet o -> `D` (node b) inlet i`. Measurement / diagnostics only.
pub(crate) fn param_coupling_failures(patch: &Patch) -> Vec<String> {
    let mut out = Vec::new();
    for e in &patch.edges {
        let (Some(s), Some(d)) = (patch.node(e.src_node), patch.node(e.dst_node)) else {
            out.push(format!(
                "an edge to a missing node: node {} outlet {} -> node {} inlet {}",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet
            ));
            continue;
        };
        let ok = param_edge_ok_c67(patch, s, d);
        if ok {
            continue;
        }
        let kind = if is_signal_obj(s) {
            "a signal -> control edge"
        } else {
            "a control edge into a signal object the queue does not drive"
        };
        let mut text = format!(
            "{}: `{}` (node {}) outlet {} -> `{}` (node {}) inlet {}",
            kind, s.name, s.index, e.src_outlet, d.name, d.index, e.dst_inlet
        );
        if d.name == "delread~" && e.dst_inlet == 0 && !is_signal_obj(s) {
            text.push_str(DELREAD_TIME_REFUSAL);
        }
        out.push(text);
    }
    out
}

/// Cycle 97 (w2-hpsig, Pluck's `* -> delread~ inlet 0`, BACKLOG B86 (b), quotes `35ea9b65:harness/evidence/hpsig-cycle97/hvcc_quotes97.txt`
/// HP30-HP39): why a control message into `delread~`'s delay-time inlet is refused. In hvcc the message stores the milliseconds,
/// reads the table's write-head word, re-seeks `__tabread~f` to `head - max(ms * sr / 1000, 1)` (a negative value wraps from the end
/// of the table) and clears and re-arms two `__delay` timers that wrap the read head; pdlang's delay lines are a static schedule
/// fixed at init (`docs/DESIGN-delay.md`) with no read-head cell the queue could set, and a delay beyond the line reads outside the
/// table in hvcc.
pub(super) const DELREAD_TIME_REFUSAL: &str = " (its delay-time inlet re-seeks the read head from the table's write head and re-arms two `__delay` \
     timers in hvcc, libs/pd/delread~.pd; pdlang's delay lines are a static schedule fixed at init, so a run-time delay time is not lowered: B86 (b))";

/// Cycle 67 (w1-fm3 step 1): [`PARAM_SIGNAL_REFUSAL`] (kept, B26) with the true cause appended: `cause` is the
/// failing coupling ([`param_coupling_failures`]'s first) or the class check's / queue's own refusal.
pub(super) fn param_signal_refusal_with(n: &Node, cause: &str) -> String {
    format!(
        "{}; the run-time control queue refuses it: {}",
        cerr(n, PARAM_SIGNAL_REFUSAL),
        cause
    )
}

/// Cycle 67 (w1-fm3 step 1, measurement only, `pdlang dev queue-diag --all`): EVERY reason the run-time queue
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
        let idx = e
            .find("(node ")
            .and_then(|i| e[i + 6..].split(')').next())
            .and_then(|s| s.trim().parse::<usize>().ok());
        out.push(format!("refusal: {}", e));
        match idx {
            Some(i) if p.node(i).is_some() => {
                p.nodes.retain(|n| n.index != i);
                p.edges.retain(|ed| ed.src_node != i && ed.dst_node != i);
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

/// Cycle 60 (B69 a): the static path's refusal of a run-time timed class (`metro`, `pipe`, `timer`, ...): the
/// exact text of [`refused_reason`]'s arm (B26).
pub(super) const STATIC_RUNTIME_TIMED_REFUSAL: &str =
    "a periodic / runtime-timed control object is outside the static loadbang schedule";

/// Cycle 60 (B69 a): a patch with no host parameter / MIDI object whose control part IS coupled to the signal graph,
/// and only through the cycle-59 run-time queue targets ([`param_coupling_ok`]; no signal -> control edge, no binop
/// inlet fed by a signal and a control edge).
fn coupled_queue_eligible(patch: &Patch) -> bool {
    !midi_decoupled(patch) && param_coupling_ok(patch) && mixed_binop_inlet(patch).is_none()
}

/// Cycle 63: [`coupled_queue_eligible`] with the cycle-59..62 targets only.
pub(super) fn coupled_queue_eligible_c62(patch: &Patch) -> bool {
    !midi_decoupled(patch) && param_coupling_ok_c62(patch) && mixed_binop_inlet(patch).is_none()
}

/// Cycle 63 (B54 / B70): a coupled patch the static path refused that the run-time queue may now lower: it
/// is queue-eligible with the cycle-63 targets and has a queue-driven `line~` / `bp~` centre frequency, or
/// a `random` with the build's seeds supplied. A queue error keeps the static text unchanged (B26).
pub(super) fn c63_queue_entry(patch: &Patch) -> bool {
    coupled_queue_eligible(patch)
        && (patch
            .nodes
            .iter()
            .any(|n| q_line_target(patch, n) || q_bp_target(patch, n))
            || ((patch.random_seeds.is_some() || patch.compat.follows_pd())
                && patch
                    .nodes
                    .iter()
                    .any(|n| n.kind == NodeKind::Object && n.name == "random"))
            // Cycle 70 (w1-fm6, Rule I): a `vcf~` q driven on ANY control route (a delay's output, a loadbang
            // msg, ...), not only a host parameter: hvcc runs the same q chain whatever sends the message
            // (quotes fm6-cycle70 [C1]-[C7]; judge probe j69b).
            || patch.nodes.iter().any(|n| q_vcf_target(patch, n))
            // Cycle 83 (B91): a `lop~` / `hip~` cutoff driven on ANY control route (a delay's output, a `[metro]`,
            // ...), as vcf~ above: hvcc runs the same libs/pd chain whatever sends the message (quotes83 L12-L14).
            || patch.nodes.iter().any(|n| q_lop_target(patch, n))
            // Cycle 134 (w1-pdfiltcoef): a pd-mode `biquad~` coefficient list on ANY control route (a loadbang msg,
            // a receive, ...): the static schedule has no biquad~ target, the queue runs Pd's sigbiquad_list.
            || patch.nodes.iter().any(|n| q_biquad_target(patch, n))
            // Cycle 95 (w1-ctlsig, B70): a `phasor~` driven on ANY control route (a `metro`, a `del`, a host-less
            // receive chain, ...) and/or with a constant phase message into its inlet 1: hvcc runs the same
            // `sPhasor_k_onMessage` whatever sends the message (quotes ctlsig-cycle95 CS02 CS05). A queue error keeps
            // the static text (B26), as for the other entries.
            || patch.nodes.iter().any(|n| q_phasor_target(patch, n))
            // Cycle 97 (w2-hpsig, quotes hpsig-cycle97 HP20 HP21): a `lop~` whose inlet 0 is fed by a message-driven `sig~`
            // (the var PdLibSignalGraph puts in front of it; TralfamadorianDelay): hvcc runs the same `sVarf_onMessage`
            // whatever sends the message.
            || patch.nodes.iter().any(|n| q_lop_input_var(patch, n)))
        // Cycle 138 (w1-qexpr, D4 step 3): a control `expr` (the static schedule folds one only at the loadbang
        // instant, and `timed_eligible` leaves a coupled patch with a connected one to this entry), with the
        // couplings the host-parameter path lowers (a `snapshot~` armed by a control edge included, as c97).
        || (!midi_decoupled(patch)
            && mixed_binop_inlet(patch).is_none()
            && param_coupling_ok_c67(patch)
            && patch.nodes.iter().any(expr_connected_in(patch)))
        // Cycle 97 (w2-hpsig, quotes hpsig-cycle97 HP16 HP17): a `sig~` var set by a queue-lowered `snapshot~`
        // (_LICH_2LFO_GATER). The snapshot~ is armed by a control edge (a `metro`, ...), which the plain coupling check
        // does not admit; the host-parameter path's own check ([`param_coupling_ok_c67`]) does.
        || c97_snap_sig_entry(patch)
}

/// Cycle 97 (w2-hpsig): a patch with a [`q_snap_sig_target`] whose every coupling is one the host-parameter path lowers
/// ([`param_coupling_ok_c67`]: the `snapshot~` arming edge and its output into the var included).
pub(super) fn c97_snap_sig_entry(patch: &Patch) -> bool {
    !midi_decoupled(patch)
        && mixed_binop_inlet(patch).is_none()
        && param_coupling_ok_c67(patch)
        && patch.nodes.iter().any(|n| q_snap_sig_target(patch, n))
}

/// Cycle 97 (w2-hpsig): a `sig~` target ([`q_sig_target_c62`]) with at least one edge from a queue-lowered `snapshot~`
/// ([`q_snap_node`]): the snapshot~'s float is a message scheduled for the next sample (quotes HP17).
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

/// Cycle 97 (w2-hpsig): a `lop~` whose inlet 0 is fed by a message-driven `sig~` ([`q_sig_target_c62`]): the `var 0`
/// `PdLibSignalGraph.validate_configuration` puts in front of a control-only inlet 0 (quotes HP21; the rewrite is
/// [`expand_lop_controls`]).
pub(super) fn q_lop_input_var(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "lop~"
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == 0
                && p.node(e.src_node)
                    .map(|s| {
                        s.kind == NodeKind::Object && s.name == "sig~" && q_sig_target_c62(p, s)
                    })
                    .unwrap_or(false)
        })
}

/// Cycle 70 (w1-fm6): [`c63_queue_entry`] holds for this patch ONLY because of a queue-driven `vcf~` q.
pub(super) fn c63_vcf_only_entry(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| q_vcf_target(patch, n))
        && !patch
            .nodes
            .iter()
            .any(|n| q_line_target(patch, n) || q_bp_target(patch, n) || q_phasor_target(patch, n))
        && !((patch.random_seeds.is_some() || patch.compat.follows_pd())
            && patch
                .nodes
                .iter()
                .any(|n| n.kind == NodeKind::Object && n.name == "random"))
}

/// Cycle 64 (B70): the largest `env~` window lowered (its state is 3 * window words of the queue block).
pub(crate) const ENV_MAX_WINDOW: u32 = 16384;

/// Cycle 64 (B70): an `env~` the run-time queue lowers: one or more SIGNAL edges into inlet 0 only (no
/// message into it: heavy `__env~f` has a signal inlet only, quotes fire2-cycle64 [E2]) and at least one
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
    // Cycle 84 (B76 (e), quotes dac-cycle84 M26 M29-M32): an env~ with NO input reads hvcc's ZERO buffer (its
    // window sums to 0, log(0) = -inf, sent as 0 every period), lowered as such (lower's env~ input is 0.0).
    ins.iter().all(|e| e.dst_inlet == 0 && is_sig(e))
        && p.edges.iter().any(|e| e.src_node == n.index)
}

/// Cycle 64 (B70): `env~`'s window / period as hvcc builds them: libs/pd/env~.pd's `@hv_arg $1 windowSize float
/// 1024` / `$2 period float 512` ([E1]), ir2c's `int(...)` (Python truncation, [E3]), then sEnv_init's
/// HV_SIMD_NONE clamps ([E5]: window <= 1 -> 1; period <= 1 -> 1, period > window -> window).
pub fn env_args(n: &Node) -> Result<(u32, u32), String> {
    let arg = |k: usize, d: f64| -> Result<f64, String> {
        match n.args.get(k) {
            None => Ok(d),
            Some(a) => match a.as_num() {
                Some(v) if v.is_finite() => Ok(v),
                _ => Err(cerr(
                    n,
                    "an `env~` window / period that is not a finite number is not supported",
                )),
            },
        }
    };
    let w = arg(0, 1024.0)?.trunc();
    let p = arg(1, 512.0)?.trunc();
    if w > ENV_MAX_WINDOW as f64 {
        return Err(cerr(
            n,
            "an `env~` window above 16384 samples is not supported (cycle 64)",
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

/// Cycle 115 (w1-envthr, D2): C's `(int)` of a `t_floatarg` as x86-64 `cvttss2si` gives it: the arg rounded to
/// binary32, truncated; NaN or out of the int range gives `INT_MIN`.
pub(crate) fn pd_float_to_int(v: f64) -> i32 {
    let f = v as f32;
    if f.is_nan() || f >= 2147483648.0 || f < -2147483648.0 {
        i32::MIN
    } else {
        f as i32
    }
}

/// Cycle 115 (w1-envthr, D2): `env~`'s window / period as vanilla Pd 0.56-5 builds them (`env_tilde_new`,
/// `d_ctl.c:621-632`): `npoints = (int) arg 1`, below 1 -> 1024; `period = (int) arg 2`, below 1 -> `npoints / 2`,
/// then at least `npoints / MAXOVERLAP + 1` (MAXOVERLAP 32). A period above the window is kept (Pd allows it).
/// Used in libpd and pdlang mode; hvcc mode keeps [`env_args`].
pub fn pd_env_args(n: &Node) -> Result<(u32, u32), String> {
    let arg = |k: usize| -> Result<i32, String> {
        match n.args.get(k) {
            None => Ok(0),
            Some(a) => match a.as_num() {
                Some(v) if v.is_finite() => Ok(pd_float_to_int(v)),
                _ => Err(cerr(
                    n,
                    "an `env~` window / period that is not a finite number is not supported",
                )),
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
            "an `env~` window above 16384 samples is not supported (cycle 64)",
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

/// Cycle 64 (B70): [`param_coupling_ok`] that also admits an edge out of a [`q_env_source`] `env~` into a control
/// object (its message enters the run-time queue). Cycle 115 (w1-envthr, D2): in libpd / pdlang mode also into a
/// queue-driven signal object's control inlet (a [`q_sig_target`], e.g. `env~ -> sig~`), as Pd sends it.
fn param_coupling_c64(patch: &Patch) -> bool {
    let pd = patch.compat.follows_pd();
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => {
                if s.kind == NodeKind::Object && s.name == "env~" {
                    // env~ -> control: the queue; env~ -> a signal object: refused (it has no signal outlet).
                    (!is_signal_obj(d) || (pd && q_sig_target(patch, d))) && q_env_source(patch, s)
                } else if pd && q_thr_source(patch, s) {
                    // Cycle 115: a pd-mode threshold~'s bangs, as env~'s float.
                    !is_signal_obj(d) || q_sig_target(patch, d)
                } else if pd && q_thr_source(patch, d) && !is_signal_obj(s) {
                    // Cycle 115: a message into a pd-mode threshold~ (`set`, or a float into its right inlet).
                    true
                } else {
                    is_signal_obj(s) == is_signal_obj(d)
                        || (!is_signal_obj(s) && q_sig_target(patch, d))
                }
            }
            _ => false,
        })
}

/// Cycle 115 (w1-envthr, D2): a `threshold~` the libpd / pdlang-mode run-time queue lowers: at least one SIGNAL edge
/// into inlet 0 and only signals there (Pd's scalar `x_f` beside no signal is not modelled); messages only into
/// inlet 1 from control objects; at least one edge out. Never in hvcc mode (its threshold~ keeps the timed path).
pub(super) fn q_thr_source(p: &Patch, n: &Node) -> bool {
    if !p.compat.follows_pd() || n.kind != NodeKind::Object || n.name != "threshold~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| {
        p.node(e.src_node)
            .map(|s| crate::pdparse::sig_src_node(s) && !pd_sigctl_src(s))
            .unwrap_or(false)
    };
    ins.iter().any(|e| e.dst_inlet == 0 && is_sig(e))
        && ins.iter().all(|e| match e.dst_inlet {
            0 => is_sig(e),
            1 => !is_sig(e),
            _ => false,
        })
        && pd_thr_args(n).is_ok()
        && p.edges.iter().any(|e| e.src_node == n.index)
}

/// Cycle 115 (w1-envthr, D2): `threshold~`'s creation args (hi, hideadtime, lo, lodeadtime; missing 0) as binary32,
/// Pd's `threshold_tilde_new` -> `threshold_tilde_set` (`d_ctl.c:759-789`, `lo > hi` -> `lo = hi`). More than four,
/// or a non-number, is refused with the existing signal -> control args text.
pub(crate) fn pd_thr_args(n: &Node) -> Result<[f32; 4], String> {
    if n.args.len() > 4 {
        return Err(cerr(n, crate::control::timed::SIGCTL_ARGS_REFUSAL));
    }
    let mut v = [0.0f32; 4];
    for (k, a) in n.args.iter().enumerate() {
        match a.as_num() {
            Some(x) => v[k] = c_float_literal(x),
            None => return Err(cerr(n, crate::control::timed::SIGCTL_ARGS_REFUSAL)),
        }
    }
    if v[2] > v[0] {
        v[2] = v[0];
    }
    Ok(v)
}

/// Cycle 64 (B70): a coupled patch the static path refused, with at least one `env~` and every `env~` a
/// [`q_env_source`], whose every other coupling is a cycle-63 queue target. Patches without a connected `env~`
/// never take this entry (their routes and texts are unchanged); a queue error keeps the static text (B26).
pub(super) fn c64_queue_entry(patch: &Patch) -> bool {
    let envs: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "env~")
        .collect();
    // Cycle 115 (w1-envthr, D2): in libpd / pdlang mode a patch whose every connected `threshold~` is a
    // [`q_thr_source`] enters too (with or without an env~); hvcc mode: no threshold~ takes this entry.
    let thrs: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "threshold~")
        .collect();
    let pd = patch.compat.follows_pd();
    let thr_ok = thrs.iter().all(|n| q_thr_source(patch, n));
    (!envs.is_empty() || (pd && !thrs.is_empty()))
        && envs.iter().all(|n| q_env_source(patch, n))
        && (!pd || thr_ok)
        && !midi_decoupled(patch)
        && param_coupling_c64(patch)
        && mixed_binop_inlet(patch).is_none()
}

/// Cycle 63 (B54): the user `random` boxes in FILE order (record order across canvases, hvcc's
/// `cRandom_init` order, quotes [R5]): a flattened sub-patch node by its file position, else its index.
pub(crate) fn random_boxes(patch: &Patch) -> Vec<usize> {
    let mut v: Vec<(usize, usize)> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "random")
        .map(|n| {
            (
                patch.nesting.get(&n.index).map(|x| x.1).unwrap_or(n.index),
                n.index,
            )
        })
        .collect();
    v.sort_unstable();
    v.into_iter().map(|x| x.1).collect()
}

/// Cycle 63 (B54): each user `random` box's initial `__random` state from the build's seeds
/// (`cRandom_init`: `state = seed != 0 ? seed : 1`, an int into a hv_uint32_t, quotes [R4]); empty
/// without seeds. A seed count other than the box count, or a seed outside C's int, is an error.
///
/// Cycle 116 (w1-pdrandom, D2): under `-fcompat=libpd` / `pdlang` every box gets its state, Pd's `x_state`:
/// without seeds, the rank-k box (file order = Pd's creation order, as noise~'s cycle-106 rule) starts at
/// [`pd_random_init_state`]`(k)` (a fresh Pd process); with `--random-seed` (the same count rule) seed k is box k's
/// raw state, as Pd's `seed` sets it (an int or unsigned int, kept modulo 2^32).
pub(crate) fn random_seed_map(patch: &Patch) -> Result<HashMap<usize, u32>, String> {
    if patch.compat.follows_pd() {
        let boxes = random_boxes(patch);
        if let Some(seeds) = &patch.random_seeds {
            if seeds.len() != boxes.len() {
                return Err(format!(
                    "patch has {} random object(s) but {} random seed(s) were supplied",
                    boxes.len(),
                    seeds.len()
                ));
            }
            let mut m = HashMap::new();
            for (b, s) in boxes.iter().zip(seeds) {
                if *s < i32::MIN as i64 || *s > u32::MAX as i64 {
                    return Err(format!(
                        "random seed {} is not a C int or unsigned int (Pd's `random` state is an unsigned int)",
                        s
                    ));
                }
                m.insert(*b, *s as u32);
            }
            return Ok(m);
        }
        return Ok(boxes
            .iter()
            .enumerate()
            .map(|(k, b)| (*b, pd_random_init_state(k)))
            .collect());
    }
    let seeds = match &patch.random_seeds {
        None => return Ok(HashMap::new()),
        Some(s) => s,
    };
    let boxes = random_boxes(patch);
    if seeds.len() != boxes.len() {
        return Err(format!(
            "patch has {} random object(s) but {} random seed(s) were supplied",
            boxes.len(),
            seeds.len()
        ));
    }
    let mut m = HashMap::new();
    for (b, s) in boxes.iter().zip(seeds) {
        let s32 = i32::try_from(*s).map_err(|_| {
            format!(
                "random seed {} is not a C int (cRandom_init takes an int)",
                s
            )
        })?;
        m.insert(*b, if s32 != 0 { s32 as u32 } else { 1 });
    }
    Ok(m)
}

/// Cycle 59 / 60: the plan of a run-time queue whose `sig~` / `osc~` cells the signal walk reads (the signal walk
/// accepts the queue's sig~ / osc~ targets as message-driven ones).
pub(super) fn queue_plan_with_signal_cells(patch: &Patch, q: QueuePlan) -> ControlPlan {
    let sigs = q
        .sig_cells
        .iter()
        .map(|(node, c)| (*node, q.cells[*c as usize]))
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

/// Cycle 70 (w1-fm6, Rule H): on the run-time queue, every `phasor~` whose frequency inlet 0 takes only SIGNAL
/// edges (>= 1) and whose phase inlet 1 takes nothing is hvcc's signal-rate `__phasor~f` (HLangPhasor.reduce,
/// format `f_`, quotes fm6-cycle70 [H1]) -- the same `PhasorMode::Signal` lower has lowered on the static path since
/// cycle 35 (FascinationMachine III's random_source.pd: `sig~` -> `phasor~`). Node order.
pub(super) fn queue_signal_phasors(patch: &Patch) -> Vec<(usize, PhasorMode)> {
    patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "phasor~")
        .filter(|n| {
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index)
                .collect();
            !ins.is_empty()
                && ins.iter().all(|e| {
                    e.dst_inlet == 0
                        && patch
                            .node(e.src_node)
                            .map(crate::pdparse::sig_src_node)
                            .unwrap_or(false)
                })
        })
        .map(|n| (n.index, PhasorMode::Signal))
        .collect()
}

const QUEUE_NEW: [&str; 27] = [
    // Cycle 73 (w1-fm9): a `set` of another table into a queue-driven `tabread`.
    QUEUE_TABSET_REFUSAL,
    // Cycle 87 (B98).
    MIDI_RECV_SIGNAL_REFUSAL,
    PARAM_SIGNAL_REFUSAL,
    QUEUE_OSC_PHASE_REFUSAL,
    QUEUE_OSC_PHASE_WRAP_REFUSAL,
    PARAM_SHAPE_REFUSAL,
    PARAM_SEND_SHAPE_REFUSAL,
    MIDI_SIGNAL_REFUSAL,
    MIDI_OUT_SIGNAL_REFUSAL,
    MIDI_SEND_SIGNAL_REFUSAL,
    // Cycle 89 (B99 (a)): `midiout` is lowered; the text of a send it cannot lower replaces MIDIOUT_REFUSAL.
    HOST_SEND_ANY_SHAPE_REFUSAL,
    HOST_SEND_SHAPE_REFUSAL,
    QUEUE_OBJ_REFUSAL,
    QUEUE_BINOP_REFUSAL,
    QUEUE_UNOP_REFUSAL,
    QUEUE_REMOTE_REFUSAL,
    QUEUE_SLOTS_REFUSAL,
    QUEUE_FLUSH_REFUSAL,
    QUEUE_PERIOD_REFUSAL,
    QUEUE_HOST_REFUSAL,
    QUEUE_SIZE_REFUSAL,
    QUEUE_VALUE_REFUSAL,
    QUEUE_ARGS_REFUSAL,
    // Cycle 108 (w2-pipebang): pd mode's `pipe` (never produced in hvcc mode).
    PD_PIPE_MSG_REFUSAL,
    PD_PIPE_FLUSH_REFUSAL,
    // Cycle 125 (w2-pipebound): pd mode's pending-bound refusal (never produced in hvcc mode).
    QUEUE_PD_SLOTS_REFUSAL,
    // Cycle 136 (w1-ctlexpr): an `expr` in a patch only the queue lowers. Cycle 138 (w1-qexpr): the queue lowers it;
    // this is the queue's refusal of one with a constant undefined operand.
    EXPR_QUEUE_REFUSAL,
];

pub(super) fn is_new_queue_refusal(e: &str) -> bool {
    QUEUE_NEW.iter().any(|t| e.contains(t))
}

/// Upper bound on the statements of all dispatch bodies together. Cycle 74 (w1-fm10, B77 (b)): of the SHARED program
/// the IR emits (every target `sbody` / flat body plus every outlined [`QProc`]; an `If` is 1 + its arms, a `Call`
/// is 1).
pub(crate) const MAX_QUEUE_STMTS: usize = 50_000;
/// Cycle 74 (w1-fm10, B77 (b)): upper bound on the FLAT (fully inlined) program the analyses walk (the pending-slot
/// proof, the timing bound, the flush check). FascinationMachine I is 55 643 statements flat.
pub(crate) const MAX_QUEUE_FLAT_STMTS: usize = 1_000_000;
/// Upper bound on the dispatch targets (delay x message shape).
pub(crate) const MAX_QUEUE_TARGETS: usize = 256;

#[cfg(test)]
#[path = "host_param_owl_tests.rs"]
mod host_param_owl_tests;

#[cfg(test)]
#[path = "midiin_owl_tests.rs"]
mod midiin_owl_tests;
