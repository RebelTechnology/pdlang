//! Run-time queue path: libs/pd abstraction templates and the queue expansion.

use super::desugar::{self_connection_check, self_inlet_targets};
use super::host::QUEUE_EXPAND_REFUSAL;
use super::pd_symbol_tmpl;
use super::{
    bng_names_empty, cerr, expansion_mode, is_midi_in_obj, is_value_obj, midi_lib,
    pd_clock_creation_unit, pd_line_creation, pd_line_text, pd_metro_creation_ms, pd_metro_text,
    queue_tabread, queue_tabwrite, table_defs, tgl_names_empty, uses_control_tables, Arg, Edge,
    HashMap, Node, NodeKind, Patch, SynOrigin, TObj, Tmpl, LIB_BANG, LIB_DEL, LIB_DELAY, LIB_LINE,
    LIB_METRO, LIB_PIPE, LIB_SAMPLERATE, LIB_TIMER, PD_TIMER_TEXT, QUEUE_ARGS_REFUSAL,
    QUEUE_PIPE_ARGS_PD_REFUSAL,
};
use pdlang_front::compat::{ClassModel, GraphRules, HostRules, MessageRules};
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The most library / value boxes the queue expansion replaces, one per round, before it refuses with
/// [`QUEUE_EXPAND_REFUSAL`] (a template that expands into itself would otherwise never finish).
pub(crate) const MAX_EXPAND_ROUNDS: usize = 10_000;

#[cfg(test)]
#[path = "qexpand_scan_tests.rs"]
mod qexpand_scan_tests;

#[cfg(test)]
#[path = "pipesym_tests.rs"]
mod pipesym_tests;

#[cfg(test)]
thread_local! {
    /// Test-only: how many times [`expand_queue`] scanned the edge list for a node's input on this thread.
    static INPUT_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// ---- the queue path: libs/pd abstractions -----------------------------------------

/// The libs/pd abstractions on the run-time queue path whose creation args past the highest `\$k` /
/// `@hv_arg` the abstraction writes are ignored, as pd2hv does for every abstraction (PdParser `graph_args = [$0] + obj_args`,
/// no count check; only a `\$x` written inside is replaced). Only `line` and (jrp-harm-reso's
/// `delay 80 1 msec`; libs/pd/delay.pd writes `\$1` only),
/// `delay` and `bang~` (libs/pd/bang~.pd is `[r __hv_bang~]` and `[loadbang]` into its outlet and writes no `\$k`, so hvcc ignores every
/// argument: `[bang~ 5]` bangs after each process() call) are listed: their extra-argument rows are measured (hp97 rows; `hvfpar-q100a` /
/// `hvfpar-q100b` of `tests/cases/hvfpar.mk`; `fbat-f85_bg09-hvcc` and `tests/cases/hvbangn.mk` for `bang~`); every other abstraction keeps
/// [`QUEUE_ARGS_REFUSAL`] until a row proves it.
pub(super) const QUEUE_LINE_EXTRA_ARGS_IGNORED: [&str; 3] = ["line", "delay", "bang~"];

/// The `\$k` value of an abstraction arg: the creation arg, else the `@hv_arg` default.
fn lib_dollar(tok: &str, vals: &[Arg]) -> Option<Arg> {
    let k: usize = tok.strip_prefix("\\$")?.parse().ok()?;
    vals.get(k.checked_sub(1)?).cloned()
}

/// pd2hv's `graph_from_canvas` for the flat abstractions pdlang embeds verbatim
/// (`LIB_*`): one object per record (`#X text` a comment), a `pd @hv_obj <type>
/// args` sub-canvas = the heavy object `@hv <type>` (its inner records ignored),
/// `\$k` resolved against the creation args or the `@hv_arg` defaults
/// (`PdParser.__resolve_object_args`), inlets / outlets ordered by x (stable),
/// `, f N` width suffixes stripped.
pub(super) fn lib_template(src: &str, n: &Node) -> Result<Tmpl, Diag> {
    lib_template_opts(src, n, false)
}

/// `zero_default` = pd2hv's reading of a `\$k` that has neither a creation arg nor an
/// `@hv_arg` default: "0" (`PdParser.__resolve_object_args`, quotes [A1]); the abstraction then
/// takes as many args as its highest `\$k` (the MIDI input objects, which declare no `@hv_arg`).
pub(super) fn lib_template_opts(src: &str, n: &Node, zero_default: bool) -> Result<Tmpl, Diag> {
    let mut recs: Vec<Vec<String>> = Vec::new();
    let mut cur = String::new();
    for li in src.lines() {
        let li = li.trim_end();
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(li);
        if cur.ends_with(';') && !cur.ends_with("\\;") {
            let mut r = cur[..cur.len() - 1].to_string();
            if let Some(p) = r.rfind(", f ") {
                if r[p + 4..].chars().all(|c| c.is_ascii_digit()) && p + 4 < r.len() {
                    r.truncate(p);
                }
            }
            recs.push(r.split(' ').map(|t| t.to_string()).collect());
            cur.clear();
        }
    }
    // @hv_arg defaults of the ROOT canvas.
    let mut defaults: Vec<(usize, Arg)> = Vec::new();
    {
        let mut depth = 0;
        for t in &recs {
            if t[0] == "#N" && t[1] == "canvas" {
                depth += 1;
            } else if t[0] == "#X" && t[1] == "restore" {
                depth -= 1;
            } else if depth == 1
                && t[0] == "#X"
                && t[1] == "text"
                && t.get(4).map(|s| s.as_str()) == Some("@hv_arg")
            {
                let k: usize = t[5]
                    .trim_start_matches("\\$")
                    .parse()
                    .map_err(|_| "lib @hv_arg".to_string())?;
                let v = match t[7].as_str() {
                    "float" | "int" => Arg::Num(
                        t[8].parse()
                            .map_err(|_| "lib @hv_arg default".to_string())?,
                    ),
                    _ => Arg::Sym(t[8].clone()),
                };
                defaults.push((k, v));
            }
        }
    }
    let mut nargs = defaults.iter().map(|(k, _)| *k).max().unwrap_or(0);
    if zero_default {
        // A message box's `\$k` is the k-th element of the message it receives, never a creation arg: pd2hv
        // resolves `\$k` in object boxes only (`PdParser.__resolve_object_args`), so `#X msg` records are skipped.
        for t in recs
            .iter()
            .filter(|t| t.get(1).map(|s| s.as_str()) != Some("msg"))
        {
            for tok in t.iter().skip(2) {
                let mut rest = tok.as_str();
                while let Some(i) = rest.find("\\$") {
                    let digits: String = rest[i + 2..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if let Ok(k) = digits.parse::<usize>() {
                        nargs = nargs.max(k);
                    }
                    rest = &rest[i + 2..];
                }
            }
        }
    }
    // An abstraction's graph args are ALL its creation args and only a `\$k` written inside it
    // reads one: a MIDI input object's args past its highest `\$k` (notein's $1,
    // ctlin's $2, none in midiin / midirealtimein) are never read, so hvcc ignores them, whatever they are.
    // The same for `midiout`, whose only `\$k` is `\$1` (the port): `midiout 3 5` reads 3 (quotes89
    // MO03; forms mo12 measured on hvcc native + emcc). The six other MIDI output objects keep BF-29's refusal.
    // The same rule for libs/pd/line.pd on the run-time queue path (_LICH_Margot_Chorus's `line 0 1 500`) -- its graph
    // args are ALL the creation args, it
    // names `\$1` (initial value) and `\$2` (grain) only, so a third argument is never read. [`QUEUE_LINE_EXTRA_ARGS_IGNORED`]
    // lists the abstractions whose extra arguments are dropped this way (measured on hvcc native + emcc, rows `hp97*`).
    let drops_extra = (zero_default && (is_midi_in_obj(n) || n.name == "midiout"))
        || QUEUE_LINE_EXTRA_ARGS_IGNORED.contains(&n.name.as_str());
    let args: &[Arg] = if drops_extra && n.args.len() > nargs {
        &n.args[..nargs]
    } else {
        &n.args
    };
    if args.len() > nargs {
        return Err(cerr::<Diag>(
            n,
            &format!(
                "{}: `{}` takes at most {} creation arg(s) in hvcc's libs/pd/{}.pd",
                QUEUE_ARGS_REFUSAL, n.name, nargs, n.name
            ),
        )
        .code(Code::BadArgument)
        .id("QUEUE_ARGS_REFUSAL"));
    }
    let mut vals: Vec<Arg> = vec![Arg::Num(0.0); nargs];
    for (k, v) in &defaults {
        vals[k - 1] = v.clone();
    }
    for (i, a) in args.iter().enumerate() {
        match a {
            Arg::Num(x) if x.is_finite() => vals[i] = a.clone(),
            _ => {
                let why = format!(
                    "{}: creation arg {} of `{}` is not a finite number",
                    QUEUE_ARGS_REFUSAL,
                    i + 1,
                    n.name
                );
                return Err(cerr::<Diag>(
                    n,
                    &format!(
                        "{} ({})",
                        why,
                        if zero_default {
                            "pd2hv substitutes it as text into `\\$k`; only numbers are verified"
                        } else {
                            "its `@hv_arg` is a float"
                        }
                    ),
                )
                .code(Code::BadArgument)
                .id("QUEUE_ARGS_REFUSAL"));
            }
        }
    }
    let resolve = |toks: &[String]| -> Result<Vec<Arg>, Diag> {
        toks.iter()
            .map(|t| {
                if t.contains('$') {
                    lib_dollar(t, &vals).ok_or_else(|| cerr(n, "lib `$` arg not resolved"))
                } else if let Ok(v) = t.parse::<f64>() {
                    Ok(Arg::Num(v))
                } else {
                    Ok(Arg::Sym(t.clone()))
                }
            })
            .collect()
    };
    let mut objs: Vec<TObj> = Vec::new();
    let mut lets: Vec<(usize, i64, bool)> = Vec::new(); // (obj index, x, is_inlet)
    let mut conns = Vec::new();
    let mut depth = 0;
    for t in &recs {
        match (t[0].as_str(), t[1].as_str()) {
            ("#N", "canvas") => depth += 1,
            ("#X", "restore") => {
                depth -= 1;
                if depth == 1 {
                    if t.get(5).map(|s| s.as_str()) != Some("@hv_obj") {
                        return Err(cerr(n, "lib sub-canvas without @hv_obj"));
                    }
                    let args = resolve(&t[7..])?;
                    objs.push(TObj::Obj(format!("@hv {}", t[6]), args));
                }
            }
            _ if depth > 1 => {}
            ("#X", "obj") => {
                let name = t[4].as_str();
                if name == "inlet" || name == "outlet" {
                    let x: i64 = t[2].parse().unwrap_or(0);
                    lets.push((objs.len(), x, name == "inlet"));
                    objs.push(TObj::Skip); // replaced below
                } else if name == "print" {
                    // A `print`'s label is its body's first token (`print_label`); the pd modes' midiout posts
                    // Pd's errors through a `[print error]`.
                    objs.push(TObj::ObjBody(name.to_string(), t[5..].to_vec()));
                } else {
                    objs.push(TObj::Obj(name.to_string(), resolve(&t[5..])?));
                }
            }
            ("#X", "msg") => objs.push(TObj::Msg(t[4..].to_vec())),
            ("#X", "text") => objs.push(TObj::Skip),
            ("#X", "connect") => {
                let v: Vec<usize> = t[2..6]
                    .iter()
                    .map(|s| s.parse().unwrap_or(usize::MAX))
                    .collect();
                conns.push((v[0], v[1], v[2], v[3]));
            }
            _ => {
                return Err(cerr(
                    n,
                    "unexpected record in an embedded libs/pd abstraction",
                ))
            }
        }
    }
    for is_in in [true, false] {
        let mut v: Vec<(usize, i64)> = lets
            .iter()
            .filter(|l| l.2 == is_in)
            .map(|l| (l.0, l.1))
            .collect();
        v.sort_by_key(|x| x.1); // stable
        for (j, (oi, _)) in v.iter().enumerate() {
            objs[*oi] = if is_in {
                TObj::Inlet(j)
            } else {
                TObj::Outlet(OutletIdx::new(j))
            };
        }
    }
    Ok(Tmpl { objs, conns })
}

/// The abstractions the queue path expands from their verbatim text.
fn queue_lib(name: &str) -> Option<&'static str> {
    Some(match name {
        "metro" => LIB_METRO,
        "line" => LIB_LINE,
        "delay" => LIB_DELAY,
        "del" => LIB_DEL,
        "pipe" => LIB_PIPE,
        "timer" => LIB_TIMER,
        "samplerate~" => LIB_SAMPLERATE,
        "bang~" => LIB_BANG,
        _ => return None,
    })
}

/// A libpd / pdlang-mode `[pipe <symbol>]`: `pipe_new` (`src/x_time.c:437-466` at pure-data f009fd8d) posts
/// `pipe: <symbol>: bad time delay value` for a last argument that is not a float, takes the delay 0 and, with no
/// argument left, one float slot holding 0: the box is `[pipe 0]` (the post is not modelled). A symbol delay after
/// other arguments (a typed pipe) and every hvcc-mode form keep the argument check.
fn pd_pipe_symbol_delay(x: &Node, follows_pd: bool) -> bool {
    follows_pd
        && x.kind == NodeKind::Object
        && x.name == "pipe"
        && matches!(x.args.as_slice(), [Arg::Sym(_)])
}

/// A creation argument written as a symbol of its own: not a `$`-led dollar argument (as saved, `\$1`) nor an
/// `@`-led host annotation.
fn plain_sym(a: &Arg) -> Option<&str> {
    match a {
        Arg::Sym(s) if !s.trim_start_matches('\\').starts_with('$') && !s.starts_with('@') => {
            Some(s.as_str())
        }
        _ => None,
    }
}

/// The MIDI object `x` with each plain symbol creation argument read as the mode reads it, before its libs/pd text
/// is expanded ([`lib_template_opts`]); an argument left a symbol keeps that function's refusal.
///
/// hvcc mode, the six MIDI output abstractions (libs/pd `noteout.pd` ... `polytouchout.pd`): pd2hv writes the
/// symbol into the `\$k` of an `[f \$k]`, a `__var` that holds the symbol's hash (`cVar_init_s`, an `HV_MSG_HASH`
/// element). A channel `\$k` (ctlout's `\$2`, the others' `\$1`) feeds `[- 1]`, whose binop sends nothing for a
/// non-float element (`cBinop_onMessage`), so the `pack`'s channel slot keeps its 0: the argument reads as 0, which
/// `[- 1] -> [max]` also turns into 0. ctlout's `\$1` (the controller) goes into the `pack` and out to the host as
/// that hash element; a host reading it with `hv_msg_getFloat` gets the float of the hash's bits, which is what
/// pdlang sends (a non-finite one keeps the refusal). `midiout`'s port goes to the host the same way at load and
/// keeps the refusal; the MIDI inputs read their arguments with `[i \$k]`, which hvcc's pd2hv fails for a symbol.
///
/// libpd / pdlang mode: a class whose Pd creator types its arguments (`A_DEFFLOAT`: every MIDI class but `ctlin`,
/// `midiin`, `midirealtimein`) is not created by Pd for a symbol there (`bad arguments`), and is refused with that
/// reason ([`super::classes::pd_creation_arg_refusal`]). `ctlin` reads its atoms with `atom_getfloatarg`
/// (`ctlin_new`, src/x_midi.c:195-212 at f009fd8d), a symbol as 0.
fn midi_sym_args(p: &Patch, x: &Node) -> Result<Node, Diag> {
    if p.compat.rules().class_model() == ClassModel::Pd {
        if let Some(e) = super::classes::pd_creation_arg_refusal(p, x) {
            return Err(e.code(Code::BadArgument));
        }
    }
    let mut m = x.clone();
    for (i, a) in m.args.iter_mut().enumerate() {
        let Some(s) = plain_sym(a) else { continue };
        let v = match (
            p.compat.rules().host_rules() == HostRules::Pd,
            x.name.as_str(),
            i,
        ) {
            (true, "ctlin", 0 | 1) => Some(0.0),
            (false, "ctlout", 0) => {
                let h = f32::from_bits(super::hv_hash_str(s));
                h.is_finite().then_some(h as f64)
            }
            (false, "ctlout", 1)
            | (false, "noteout" | "bendout" | "pgmout" | "touchout" | "polytouchout", 0) => {
                Some(0.0)
            }
            _ => None,
        };
        if let Some(v) = v {
            *a = Arg::Num(v);
        }
    }
    Ok(m)
}

/// A libpd / pdlang-mode `ctlin` whose controller argument Pd reads as 0 (`(int)atom_getfloatarg(0, ...)`: 0, a
/// symbol, a fraction above -1): Pd's ctlin then takes controller 0 only. hvcc's libs/pd/ctlin.pd reads a controller
/// 0 as "no controller argument" (every controller, a controller outlet), so this form has a text of its own,
/// [`pd_ctlin0_text`].
fn pd_ctlin_zero(x: &Node, follows_pd: bool) -> bool {
    follows_pd
        && x.kind == NodeKind::Object
        && x.name == "ctlin"
        && matches!(x.args.first(), Some(Arg::Num(v)) if v.trunc() == 0.0)
}

/// Pd's `ctlin 0 <channel>` (`ctlin_new`, `ctlin_list`, src/x_midi.c:195-231 at f009fd8d) over the host's
/// `__hv_ctlin` list (value, controller, 0-based channel, as libs/pd/ctlin.pd reads it): a message passes when its
/// controller is 0 and, for a channel argument above 0, its channel (1-based, `[+ 1] -> [max 1]` as ctlin.pd) is
/// that channel. Channel 0 (or none): two outlets, the value and the channel, the channel sent first; any other
/// channel: the value outlet only.
fn pd_ctlin0_text(x: &Node) -> String {
    let ch = match x.args.get(1) {
        Some(Arg::Num(c)) => c.trunc(),
        _ => 0.0,
    };
    let head =
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 r __hv_ctlin;\n#X obj 10 40 unpack f f f;\n";
    if ch == 0.0 {
        // 2 `+ 1`, 3 `max 1`, 4 `== 0`, 5 `t f b`, 6 the channel's `f`, 7 / 8 the channel / value spigots.
        format!(
            "{head}#X obj 150 70 + 1;\n#X obj 150 100 max 1;\n#X obj 80 70 == 0;\n#X obj 10 70 t f b;\n\
             #X obj 100 130 f;\n#X obj 100 160 spigot;\n#X obj 10 160 spigot;\n#X obj 10 200 outlet;\n\
             #X obj 100 200 outlet;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 6 1;\n#X connect 1 1 4 0;\n#X connect 4 0 7 1;\n#X connect 4 0 8 1;\n\
             #X connect 1 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 10 0;\n\
             #X connect 5 0 8 0;\n#X connect 8 0 9 0;\n"
        )
    } else if ch > 0.0 {
        // 2 `+ 1`, 3 `max 1`, 4 `== <ch>`, 5 `*` (channel and controller match), 6 `== 0`, 7 the value spigot.
        format!(
            "{head}#X obj 150 70 + 1;\n#X obj 150 100 max 1;\n#X obj 150 130 == {ch};\n#X obj 80 160 *;\n\
             #X obj 80 70 == 0;\n#X obj 10 190 spigot;\n#X obj 10 220 outlet;\n#X connect 0 0 1 0;\n\
             #X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 1;\n\
             #X connect 1 1 6 0;\n#X connect 6 0 5 0;\n#X connect 5 0 7 1;\n#X connect 1 0 7 0;\n\
             #X connect 7 0 8 0;\n"
        )
    } else {
        // A channel below 0: no channel filter (`x_channel > 0` fails) and the value outlet only.
        format!(
            "{head}#X obj 80 70 == 0;\n#X obj 10 100 spigot;\n#X obj 10 130 outlet;\n#X connect 0 0 1 0;\n\
             #X connect 1 1 2 0;\n#X connect 2 0 3 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n"
        )
    }
}

/// Puts a `[route <sel>]` in front of template `t`'s left inlet, for a box of `class` whose further inlet's method
/// `sel` is `A_FLOAT` (`super::msg::pd_inlet_method`); its reject outlet goes where the left inlet went. Its match
/// outlet feeds a `[route float list]`: a float first argument (`ft1 30` is a float out of the `route`, `ft1 30 foo` a
/// list) goes through a `[t f]` (further atoms dropped, as Pd's `pd_typedmess`) where the right inlet goes; no
/// argument (a bang out of the `route`) or a symbol one (an anything) is Pd's `badarg` post through a message box
/// and a `[print error]` ([`super::msg::pd_badarg_words`]), nothing sent.
fn pd_inlet_method_front(mut t: Tmpl, class: &str, sel: &str) -> Tmpl {
    let port = |t: &Tmpl, j: usize| {
        t.objs
            .iter()
            .position(|o| matches!(o, TObj::Inlet(k) if *k == j))
    };
    let (Some(i0), Some(i1)) = (port(&t, 0), port(&t, 1)) else {
        return t;
    };
    let r = t.objs.len();
    t.objs.push(TObj::Obj(
        "route".to_string(),
        vec![Arg::Sym(sel.to_string())],
    ));
    // r + 1: `[route float list]`; r + 2: `[t f]`; r + 3: the post's message box; r + 4: `[print error]`.
    t.objs.push(TObj::Obj(
        "route".to_string(),
        vec![Arg::Sym("float".to_string()), Arg::Sym("list".to_string())],
    ));
    t.objs
        .push(TObj::Obj("t".to_string(), vec![Arg::Sym("f".to_string())]));
    t.objs
        .push(TObj::Msg(super::msg::pd_badarg_words(class, sel)));
    t.objs.push(TObj::ObjBody(
        "print".to_string(),
        vec!["error".to_string()],
    ));
    t.conns.push((r, 0, r + 1, 0));
    t.conns.push((r + 1, 0, r + 2, 0));
    t.conns.push((r + 1, 1, r + 2, 0));
    t.conns.push((r + 1, 2, r + 3, 0));
    t.conns.push((r + 3, 0, r + 4, 0));
    let hit = (r + 2, 0);
    let right: Vec<(usize, usize)> = t
        .conns
        .iter()
        .filter(|c| c.0 == i1)
        .map(|c| (c.2, c.3))
        .collect();
    for c in t.conns.iter_mut().filter(|c| c.0 == i0) {
        c.0 = r;
        c.1 = 1;
    }
    t.conns.push((i0, 0, r, 0));
    for (d, di) in right {
        t.conns.push((hit.0, hit.1, d, di));
    }
    t
}

/// Per node of the expanded graph: (canvas depth of the graph it is in, parse key)
/// — hvcc's receiver priority order is (deeper first, then instantiation order).
type QMeta = HashMap<usize, (u32, Vec<usize>)>;

/// Splice every value object and every queue abstraction into `patch`
/// (expand_values' splice, plus the parse-order metadata).
pub(super) fn expand_queue(patch: &Patch) -> Result<(Patch, QMeta, SynOrigin), Diag> {
    let mut p = patch.clone();
    let mut meta: QMeta = HashMap::new();
    for n in &p.nodes {
        let (d, s) = patch
            .nesting
            .get(&n.index)
            .cloned()
            .unwrap_or((1, n.index.untyped()));
        meta.insert(n.index.untyped(), (d, vec![s]));
    }
    let mut origin: SynOrigin = HashMap::new();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let mut rounds = 0;
    // The tables a run-time `tabread` may read ([`queue_tabread`]).
    let tdefs = if uses_control_tables(patch) {
        table_defs(patch).unwrap_or_default()
    } else {
        Vec::new()
    };
    loop {
        let pick = p.nodes.iter().find_map(|n| {
            if n.kind != NodeKind::Object {
                return None;
            }
            if queue_tabread(&p, n, &tdefs) || queue_tabwrite(&p, n, &tdefs) {
                return Some((n.clone(), true));
            }
            // Whether `n` has an incoming edge: a scan of every edge, so it is asked only of a node the
            // round picks (asked of every node scanned, the expansion is quadratic in the patch size).
            let has_input = || {
                #[cfg(test)]
                INPUT_SCANS.with(|c| c.set(c.get() + 1));
                p.edges.iter().any(|e| e.dst_node == n.index)
            };
            if n.name == "bng" {
                return if bng_names_empty(n) && has_input() {
                    Some((n.clone(), true))
                } else {
                    None
                };
            }
            // A fed, unnamed `tgl` = libs/pd tgl.pd, as the
            // static path's expand_values; a named one keeps QUEUE_HOST_REFUSAL.
            // So is an UNFED unnamed tgl -- tgl.pd has no loadbang, so with nothing into
            // its inlet hvcc's graph never outputs (inert); e.g. chronos.pd's tgl behind an unconnected inlet.
            if n.name == "tgl" {
                return tgl_names_empty(n).then(|| (n.clone(), has_input()));
            }
            if is_value_obj(n) || queue_lib(&n.name).is_some() || midi_lib(&n.name, false).is_some()
            {
                Some((n.clone(), has_input()))
            } else {
                None
            }
        });
        let (x, has_input) = match pick {
            Some(v) => v,
            None => return Ok((p, meta, origin)),
        };
        rounds += 1;
        if rounds > MAX_EXPAND_ROUNDS {
            return Err(cerr::<Diag>(&x, QUEUE_EXPAND_REFUSAL).id("QUEUE_EXPAND_REFUSAL"));
        }
        // A pd-mode `metro` is Pd's (`pdmetro.rs`); a symbol period keeps hvcc's text.
        let pd_metro = (x.name == "metro" && p.compat.rules().class_model() == ClassModel::Pd)
            .then(|| pd_metro_creation_ms(&x))
            .flatten();
        // A pd-mode `line` is Pd's (`pdctlline.rs`); a symbol argument keeps hvcc's text.
        let pd_line = (x.name == "line" && p.compat.rules().class_model() == ClassModel::Pd)
            .then(|| pd_line_creation(&x))
            .flatten();
        // A pd-mode `delay` / `del` / `metro` / `timer` reads its creation tempo and unit itself ([`pd_clock_creation_unit`],
        // checked at plan time): the template sees the time argument only and the unit is an argument of the clock
        // (`__delay ms unit`, `__pd_timer unit`), written only when it is not 1.0. An unknown unit name (`ms` among
        // them: Pd knows `msec`) is Pd's 1 ms, so the clock gets no unit argument.
        let clock_at = match x.name.as_str() {
            "delay" | "del" | "metro" => Some(1),
            "timer" => Some(0),
            _ => None,
        }
        .filter(|_| p.compat.rules().clock().is_pd() && x.kind == NodeKind::Object);
        let unit = clock_at.map_or(1.0, |at| pd_clock_creation_unit(&x, at));
        let xl = match clock_at {
            Some(at) if x.args.len() > at => {
                let mut c = x.clone();
                c.args.truncate(at);
                c
            }
            _ if pd_pipe_symbol_delay(&x, p.compat.rules().clock().is_pd()) => {
                let mut c = x.clone();
                c.args = vec![Arg::Num(0.0)];
                c
            }
            _ => x.clone(),
        };
        let t = match (
            queue_lib(&x.name),
            midi_lib(&x.name, p.compat.rules().host_rules() == HostRules::Pd),
        ) {
            (Some(_), _) if pd_metro.is_some() => {
                lib_template(&pd_metro_text(pd_metro.unwrap_or(1.0), unit), &xl)?
            }
            // A `delay` / `del` with a time unit: delay.pd's text with the unit as the `__delay`'s second argument.
            (Some(_), _) if unit != 1.0 && matches!(x.name.as_str(), "delay" | "del") => {
                lib_template(
                    &LIB_DELAY.replace("__delay \\$1;", &format!("__delay \\$1 {unit:?};")),
                    &xl,
                )?
            }
            (Some(_), _) if pd_line.is_some() => {
                let (f, g) = pd_line.unwrap_or((0.0, 0.0));
                lib_template(&pd_line_text(f, g), &x)?
            }
            // A pd-mode `timer` is Pd's (`pdmetro.rs`, one primitive).
            (Some(_), _)
                if x.name == "timer" && p.compat.rules().class_model() == ClassModel::Pd =>
            {
                let text = if unit == 1.0 {
                    PD_TIMER_TEXT.to_string()
                } else {
                    PD_TIMER_TEXT.replace("__pd_timer;", &format!("__pd_timer {unit:?};"))
                };
                lib_template(&text, &xl)?
            }
            // A pd-mode `pipe` of several slots is Pd's object, not libs/pd/pipe.pd of one delay arg.
            (Some(_), _)
                if x.name == "pipe"
                    && p.compat.rules().class_model() == ClassModel::Pd
                    && xl.args.len() > 1 =>
            {
                return Err(cerr::<Diag>(&x, QUEUE_PIPE_ARGS_PD_REFUSAL)
                    .id("QUEUE_PIPE_ARGS_PD_REFUSAL")
                    .code(Code::BadArgument));
            }
            (Some(src), _) => lib_template(src, &xl)?,
            // A pd-mode `symbol` is Pd's, a cell holding a run-time symbol (symvals.rs).
            (None, None)
                if x.name == "symbol"
                    && x.kind == NodeKind::Object
                    && p.compat.rules().class_model() == ClassModel::Pd =>
            {
                pd_symbol_tmpl(&x)?
            }
            // A pd-mode `pack` with a symbol slot holds run-time symbols (symvals.rs).
            (None, None)
                if x.kind == NodeKind::Object
                    && p.compat.rules().message_rules() == MessageRules::Pd
                    && super::symvals::pd_pack_has_sym(&x) =>
            {
                super::symvals::pd_pack_tmpl(&x)?
            }
            // A pd-mode one-argument `sel` with its right inlet connected sets the compared value there, as does a
            // list of two or more atoms into its left inlet (`symvals::pd_list_may_reach`).
            (None, None)
                if x.kind == NodeKind::Object
                    && p.compat.rules().class_model() == ClassModel::Pd
                    && matches!(x.name.as_str(), "sel" | "select")
                    && x.args.len() == 1
                    && (p
                        .edges
                        .iter()
                        .any(|e| e.dst_node == x.index && e.dst_inlet == InletIdx::new(1))
                        || (!origin.contains_key(&x.index.untyped())
                            && super::symvals::pd_list_may_reach(
                                &p,
                                &origin,
                                x.index.untyped(),
                            ))) =>
            {
                super::symvals::pd_sel1_tmpl(&x)
            }
            // A pd-mode one-argument `route` with its right inlet connected sets its case there (a float inlet
            // for a float argument, a symbol inlet for a symbol one).
            (None, None)
                if x.kind == NodeKind::Object
                    && p.compat.rules().class_model() == ClassModel::Pd
                    && x.name == "route"
                    && matches!(x.args.as_slice(), [Arg::Num(_)] | [Arg::Sym(_)])
                    && p.edges
                        .iter()
                        .any(|e| e.dst_node == x.index && e.dst_inlet == InletIdx::new(1)) =>
            {
                super::symvals::pd_route1_tmpl(&x)
            }
            // A pd-mode `until` is Pd's (a run-time loop over its count cell), not hvcc's until.pd.
            (None, None)
                if x.kind == NodeKind::Object
                    && x.name == "until"
                    && p.compat.rules().class_model() == ClassModel::Pd =>
            {
                super::expand::pd_until_tmpl()
            }
            // A MIDI object = its libs/pd text (a pd-mode MIDI output: pdlang's text with Pd's value rule,
            // `midi_lib`), `\$k` defaulting to 0; a symbol argument read as the mode reads it ([`midi_sym_args`]).
            (None, Some(src)) => {
                let m = midi_sym_args(&p, &x)?;
                if pd_ctlin_zero(&m, p.compat.rules().host_rules() == HostRules::Pd) {
                    let mut bare = m.clone();
                    bare.args.clear();
                    lib_template(&pd_ctlin0_text(&m), &bare)?
                } else {
                    lib_template_opts(src, &m, true)?
                }
            }
            // An unfed unnamed tgl gets the same tgl.pd template (the template does not
            // depend on the input; the gate in `expansion` is the static path's).
            (None, None) => expansion_mode(
                &x,
                has_input || x.name == "tgl",
                p.compat.rules().class_model() == ClassModel::Pd,
            )?
            .expect("value objects expand"),
        };
        // A pd-mode `delay` / `metro` / `line` / `timer` has its right inlet's method by name (`ft1` / `bang2`,
        // `super::msg::pd_inlet_method`): sent into the left inlet it is that inlet's message.
        let t = match x.name.as_str() {
            _ if !(p.compat.rules().message_rules() == MessageRules::Pd
                && x.kind == NodeKind::Object) =>
            {
                t
            }
            "delay" | "metro" => pd_inlet_method_front(t, &x.name, "ft1"),
            // `line` and `timer` are one primitive each: `qsim.rs` reads the selector there.
            _ => t,
        };
        let org = origin
            .get(&x.index.untyped())
            .cloned()
            .unwrap_or((x.index.untyped(), x.name.clone()));
        let (xd, xk) = meta
            .get(&x.index.untyped())
            .cloned()
            .unwrap_or((1, vec![x.index.untyped()]));
        let n_in = t.n_ports(true);
        let n_out = t.n_ports(false);
        for e in &p.edges {
            if e.src_node == x.index && e.dst_node == x.index {
                self_connection_check(&x, e, &t, p.compat.rules().graph_rules() == GraphRules::Pd)?;
            }
            if e.dst_node == x.index && e.dst_inlet >= InletIdx::new(n_in) {
                return Err(
                    cerr::<Diag>(&x, &format!("has no inlet {} in hvcc", e.dst_inlet))
                        .code(Code::HvccPort),
                );
            }
            if e.src_node == x.index && e.src_outlet >= OutletIdx::new(n_out) {
                return Err(
                    cerr::<Diag>(&x, &format!("has no outlet {} in hvcc", e.src_outlet))
                        .code(Code::HvccPort),
                );
            }
        }
        let mut map: HashMap<usize, usize> = HashMap::new();
        let mut inlet_obj: HashMap<usize, usize> = HashMap::new();
        let mut outlet_obj: HashMap<usize, OutletIdx> = HashMap::new();
        for (ti, ob) in t.objs.iter().enumerate() {
            let node = match ob {
                TObj::Skip => continue,
                TObj::Inlet(j) => {
                    inlet_obj.insert(*j, ti);
                    continue;
                }
                TObj::Outlet(j) => {
                    outlet_obj.insert(ti, *j);
                    continue;
                }
                TObj::Obj(name, args) => Node {
                    index: NodeId::from_untyped(next),
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: args.clone(),
                    body: Vec::new(),
                },
                TObj::ObjBody(name, toks) => Node {
                    index: NodeId::from_untyped(next),
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: toks.iter().map(|t| Arg::Sym(t.clone())).collect(),
                    body: toks.clone(),
                },
                TObj::Msg(body) => Node {
                    index: NodeId::from_untyped(next),
                    kind: NodeKind::Placeholder,
                    name: "msg".to_string(),
                    args: Vec::new(),
                    body: body.clone(),
                },
            };
            map.insert(ti, next);
            origin.insert(next, org.clone());
            let mut k = xk.clone();
            k.push(ti);
            meta.insert(next, (xd + 1, k));
            p.nodes.push(node);
            next += 1;
        }
        // An outlet's outer connections, in order; one back into the object itself (a pd-mode self-connection)
        // goes where that inlet's template connections go.
        let outer_out = |j: OutletIdx| -> Vec<(usize, usize)> {
            p.edges
                .iter()
                .filter(|e| e.src_node == x.index && e.src_outlet == j)
                .flat_map(|e| {
                    if e.dst_node == x.index {
                        self_inlet_targets(&t, &inlet_obj, &map, e.dst_inlet)
                    } else {
                        vec![(e.dst_node.untyped(), e.dst_inlet.index())]
                    }
                })
                .collect()
        };
        let resolve = |b: usize, bi: usize| -> Vec<(usize, usize)> {
            match outlet_obj.get(&b) {
                Some(j) => outer_out(*j),
                None => match map.get(&b) {
                    Some(m) => vec![(*m, bi)],
                    None => Vec::new(),
                },
            }
        };
        let mut edges = Vec::new();
        for e in &p.edges {
            if e.src_node == x.index {
                continue;
            }
            if e.dst_node == x.index {
                if let Some(ti) = inlet_obj.get(&e.dst_inlet.index()) {
                    for (a, _ao, b, bi) in &t.conns {
                        if a == ti {
                            for (d, di) in resolve(*b, *bi) {
                                edges.push(Edge {
                                    src_node: e.src_node,
                                    src_outlet: e.src_outlet,
                                    dst_node: NodeId::from_untyped(d),
                                    dst_inlet: InletIdx::new(di),
                                });
                            }
                        }
                    }
                }
                continue;
            }
            edges.push(e.clone());
        }
        for (a, ao, b, bi) in &t.conns {
            if let Some(&sa) = map.get(a) {
                for (d, di) in resolve(*b, *bi) {
                    edges.push(Edge {
                        src_node: NodeId::from_untyped(sa),
                        src_outlet: OutletIdx::new(*ao),
                        dst_node: NodeId::from_untyped(d),
                        dst_inlet: InletIdx::new(di),
                    });
                }
            }
        }
        p.edges = edges;
        p.nodes.retain(|n| n.index != x.index);
    }
}
