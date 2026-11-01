//! pdlang's static loadbang event schedule (cycle 35, task 35.1, R26).
//!
//! Spec: `docs/DESIGN-control.md` (hvcc file:line refs) and its executable model
//! `harness/control_model.py`. For the control subset {`loadbang`, `msg`,
//! `t`/`trigger`, `del`/`delay`, an input-less `bng`} driving `line~` and the
//! `phasor~` frequency / phase inlets, NO control object reads a signal and
//! nothing enters at runtime, so the whole control layer is a pure function of
//! (patch, sample rate). This module runs it at COMPILE time, symbolically, and
//! produces a [`ControlPlan`]:
//!
//! * the **root dispatch** (the loadbang bang at timestamp 0, delivered before
//!   sample 0) and every **`del` dispatch** (a scheduled `del` bang), each with
//!   the ordered list of state updates ([`CtlOp`]) its synchronous depth-first
//!   propagation applies to `line~` / `phasor~` cells;
//! * per `del` dispatch its parent dispatch, its insertion rank within the
//!   parent (`dfs`), and the `del` time in ms (f32) in effect when it was
//!   scheduled. Its timestamp is `ts(parent) + ms2samples(ms)` (u32), which
//!   depends on the RUNTIME sample rate and is computed by `pdlang_init`.
//!
//! Every message value is a compile-time constant (message-box literals, `$N`
//! of compile-time messages, loadbang bangs), so only the TIMING and the
//! `line~` slope arithmetic are runtime work; there is no runtime message queue.
//!
//! hvcc semantics reproduced (all from DESIGN-control.md section 1):
//! * `[t ...]` fires its outlets RIGHT to LEFT; `a` passes, `b` bangs, `f`
//!   forwards a float and drops anything else (`HLangSequence.py:61`,
//!   `HvControlCast.c:19-36`). Numeric casts are `f` (`PdTriggerObject.py`).
//! * a message box replaces its input by its literals (`{float(e)}f` C literal,
//!   rounded here exactly as the C compiler rounds it), `$N` copying element
//!   N-1 of the incoming message (`ControlMessage.py:57-66`).
//! * `del` = `libs/pd/delay.pd`: `stop` clears; anything else clears all pending
//!   bangs, sets the delay if it is a float, then schedules a bang at
//!   `ts + delay`; a float into the right inlet sets the delay (`HvControlDelay.c`).
//! * queue order: by timestamp, FIFO by insertion on equal timestamps
//!   (`HvMessageQueue.c:82-122`). A dispatch's children are inserted during
//!   the parent's dispatch in depth-first order, so the global dispatch order
//!   is: smallest `ts`, then the earliest-dispatched parent, then `dfs`. That
//!   order is sr-dependent for deep chains, so `pdlang_init` computes it from
//!   the runtime timestamps (`slice0`'s selection, a direct queue simulation).
//!
//! Shapes this static schedule does not cover are HARD errors (DESIGN-control
//! section 5): runtime / host input, control reading a signal, control out,
//! tables, `metro` and self-retriggering `del`, value objects, symbols other
//! than `stop`, control fan-out, more than one `loadbang`, a `del` touched from
//! more than one dispatch (its pending-bang bookkeeping would depend on the
//! runtime order), message boxes with `,` / `;` or `$0`.

use crate::pdparse::{Arg, Edge, Node, NodeKind, Patch};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// One compile-time message atom.
#[derive(Clone, Debug, PartialEq)]
pub enum MAtom {
    /// A float (already rounded to binary32 the way hvcc's C literal is).
    F(f32),
    /// `bang`.
    Bang,
    /// The symbol `stop` (the only symbol line~ / del react to).
    Stop,
    /// Cycle 39: any other symbol (`symbol`, `dog`, a naked `$`). Only accepted in
    /// a message box whose every path reaches a `print` (see `print_only_nodes`),
    /// so no other control target ever receives one.
    Sym(String),
}

/// One message-box atom before `$N` substitution.
#[derive(Clone, Debug, PartialEq)]
pub enum BoxAtom {
    Lit(MAtom),
    /// `$N` (N >= 1): element N-1 of the incoming message.
    Dollar(usize),
}

/// A state update applied to a `line~` / `phasor~` cell (DESIGN-control 4.4-4.5),
/// or (cycle 39) a `print` call.
#[derive(Clone, Debug, PartialEq)]
pub enum CtlOp {
    /// `line~` `<v> <ms>`: x = (n > 0) ? x + m : t; n = (int) ms2samples(ms);
    /// m = (v - x) / (float) n; t = v. `node` is the line~ node index.
    LineRamp { node: usize, v: f32, ms: f32 },
    /// `line~` `<v>`: n = 0; x = v; m = 0; t = v.
    LineJump { node: usize, v: f32 },
    /// `line~` `stop`: x = (n > 0) ? x + m : t; n = 0; m = 0; t = x.
    LineStop { node: usize },
    /// control-rate `phasor~` frequency: inc = (int32)(f * (2^32 / sr)).
    PhasorFreq { node: usize, f: f32 },
    /// `phasor~` phase inlet: phase = (u32)(wrap01(p) * 2^32), folded here.
    PhasorPhase { node: usize, phase: u32 },
    /// Cycle 36: a float into a message-driven `sig~` (`__var~f`,
    /// HvSignalVar.c:41-45 / 21-33 HV_SIMD_NONE): `v = msg_getFloat(m, 0)`.
    SigSet { node: usize, v: f32 },
    /// Cycle 39: hvcc's `print` (`HLangPrint.py` -> `__print`, `ControlPrint.py:46-47`
    /// `cPrint_onMessage(_c, m, "<label>")`): the host hook receives the label and
    /// the message atoms (compile-time constants). Emitted as a call to the
    /// imported `pdlang_host_print` (docs/STATE-ABI.md); only at the loadbang
    /// instant (a print reached from a `del` dispatch is refused).
    Print { label: String, atoms: Vec<MAtom> },
}

/// One scheduled `del` bang (a queue entry that is not cancelled).
#[derive(Clone, Debug, PartialEq)]
pub struct Dispatch {
    /// The dispatch whose propagation scheduled this one (`None` = the root
    /// loadbang dispatch).
    pub parent: Option<usize>,
    /// Insertion rank within the parent's propagation (0, 1, ...; gaps where a
    /// scheduled bang was cancelled again in the same propagation).
    pub dfs: u32,
    /// The `del` node that fires.
    pub del_node: usize,
    /// The del time (ms, f32) in effect when it was scheduled.
    pub ms: f32,
    /// The updates its propagation applies, in order.
    pub ops: Vec<CtlOp>,
}

/// How a `phasor~` node is driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhasorMode {
    /// A signal on inlet 0: hvcc's `__phasor~f` (control only on inlet 1).
    Signal,
    /// No signal on inlet 0 but message edges: `__phasor_k~f` with a mutable
    /// increment cell.
    Control,
}

/// The compile-time result: everything `slice0` needs to emit the schedule.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ControlPlan {
    /// Updates of the loadbang instant (ts 0), applied by init.
    pub root_ops: Vec<CtlOp>,
    /// Every `del` dispatch (parents precede children).
    pub dispatches: Vec<Dispatch>,
    /// Every `line~` node index, file order (one cell group each).
    pub lines: Vec<usize>,
    /// Every `phasor~` node with an incoming edge, and how it is driven.
    pub phasors: Vec<(usize, PhasorMode)>,
    /// Cycle 36: every `osc~` with an incoming message edge (file order). Its
    /// inner phasor is `__phasor_k~f` (`libs/pd/osc~.pd`), driven by
    /// [`CtlOp::PhasorFreq`] / [`CtlOp::PhasorPhase`] exactly like a
    /// message-driven `phasor~`.
    pub oscs: Vec<usize>,
    /// Cycle 36: every `sig~` with an incoming message edge (file order) and
    /// its initial value (the creation arg, default 0), driven by
    /// [`CtlOp::SigSet`].
    pub sigs: Vec<(usize, f32)>,
    /// Cycle 45: the timed class (`del` / `pipe` / `timer` dispatches reaching
    /// `print`), docs/DESIGN-control-timed.md section 6 step 1. `None` on every
    /// patch the static schedule lowers (their plan, IR and bytes are unchanged).
    pub timed: Option<TimedPlan>,
    /// Cycle 46: the run-time control queue (self-rearming delays: `metro`, control
    /// `line`), docs/DESIGN-control-timed.md section 6 step 2. `None` on every patch
    /// an earlier path lowers (their plan, IR and bytes are unchanged).
    pub queue: Option<QueuePlan>,
    /// Cycle 52 (D102): one clang-style `pdlang: warning:` line per receive name with no
    /// in-patch sender (lowered as never firing). Printed on stderr by the lowering; never part
    /// of the emitted module.
    pub warnings: Vec<String>,
    /// Cycle 53 (w1-sigctl): the signal -> control objects of a timed plan (`snapshot~`,
    /// `threshold~`); `None` on every other plan (unchanged IR).
    pub sigctl: Option<SigCtl>,
}

/// Classes that make a patch "have control" (engage this module).
fn is_engaging(n: &Node) -> bool {
    // Cycle 53: a signal -> control object engages the plan (its outlets are messages).
    if n.kind == NodeKind::Object && crate::pdparse::is_sigctl_class(&n.name) {
        return true;
    }
    match n.kind {
        NodeKind::Placeholder => n.name == "msg",
        NodeKind::Object => matches!(
            n.name.as_str(),
            "loadbang" | "t" | "trigger" | "del" | "delay" | "line~" | "bng"
        ),
    }
}

/// Is this node a signal-domain object (its outlets carry signals)?
fn is_signal_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name.ends_with('~')
}

/// The supported control classes (message domain).
fn is_ctl_supported(n: &Node) -> bool {
    match n.kind {
        NodeKind::Placeholder => n.name == "msg",
        NodeKind::Object => {
            matches!(
                n.name.as_str(),
                "loadbang"
                    | "t"
                    | "trigger"
                    | "del"
                    | "delay"
                    | "bng"
                    | "print"
                    | "s"
                    | "send"
                    | "r"
                    | "receive"
            ) || binop_of(&n.name).is_some()
                || is_hv_prim(n)
                || unop_of(&n.name).is_some()
                || is_bang_obj(n)
                || float_obj_value(n).is_some()
        }
    }
}

/// Cycle 40: a patch made only of lowered control objects (and comments): no
/// signal object, no `dac~`, nothing hvcc would compute audio for. Such a patch
/// (hvcc's test-empty_patch, test-hanging_binop) renders silent stereo.
pub fn is_control_only(patch: &Patch) -> bool {
    let defs = table_defs(patch).unwrap_or_default();
    patch.nodes.iter().all(|n| match n.kind {
        NodeKind::Placeholder => {
            n.name == "msg"
                || n.name == "text"
                || (n.name == "restore" && !patch.nesting.is_empty())
                // Cycle 50: an `#X array` graph's box (`#X restore x y graph`), in a file
                // parsed flat (D3): its canvas holds only the array records.
                || (n.name == "restore" && !patch.arrays.is_empty())
        }
        // Cycle 47: an empty object box (`#X obj 110 77;`) with no connection is
        // pd2hv's "null object placeholder" comment (PdParser.py, WARNING_EMPTY_OBJECT;
        // hvcc's test-null_object).
        NodeKind::Object if is_null_object(patch, n) => true,
        // Cycle 50: a named, unconnected `table` declaration (hvcc's test-table) and a
        // `tabread` / `tabwrite` of a declared table.
        NodeKind::Object if n.name == "table" => {
            !n.args.is_empty()
                && !patch
                    .edges
                    .iter()
                    .any(|e| e.src_node == n.index || e.dst_node == n.index)
        }
        NodeKind::Object if is_table_obj(n) => table_resolves(n, &defs),
        NodeKind::Object => is_ctl_supported(n) || is_value_obj(n),
    })
}

/// Cycle 47: an object record with no class name and no connection (pd2hv turns it
/// into a comment with a WARNING_EMPTY_OBJECT; pdlang prints no warning).
pub fn is_null_object(patch: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name.is_empty()
        && n.args.is_empty()
        && !patch
            .edges
            .iter()
            .any(|e| e.src_node == n.index || e.dst_node == n.index)
}

/// Cycle 40: hvcc's control binops lowered on the static schedule
/// (`HLangBinop.py` -> `__add`/`__add_k` ..., `ControlBinop.py`, `HvControlBinop.c`),
/// and `div` (`libs/pd/div.pd` -> `@hv_obj __intdiv \$1`, the same `cBinop`
/// machinery with `HV_BINOP_INT_DIV`). Cycle 42: the rest of hvcc's control
/// `BinopType` reachable from a Pd spelling (pd2hv `PdBinopObject` +
/// `HLangBinop.__HEAVY_DICT`, docs/DESIGN-control-runtime.md section 10), and
/// `atan2` (`libs/pd/atan2.pd` -> `@hv_obj __atan2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    /// `mod` -> `__unimod` -> `HV_BINOP_MOD_UNIPOLAR`.
    ModUni,
    /// `%` -> `__bimod` -> `HV_BINOP_MOD_BIPOLAR`.
    ModBi,
    /// `<<` -> `__shiftleft`.
    Shl,
    /// `>>` -> `__shiftright`.
    Shr,
    /// `&` -> `__and` (bitwise).
    BitAnd,
    /// `|` -> `__or` (bitwise).
    BitOr,
    Eq,
    Neq,
    /// `&&` -> `__logand`.
    LogAnd,
    /// `||` -> `__logor`.
    LogOr,
    Lt,
    Lte,
    Gt,
    Gte,
    Max,
    Min,
    Pow,
    /// `atan2` (`libs/pd/atan2.pd`: both abstraction inlets wired, so always the
    /// stateful `__atan2`, `cBinop_init(.., 1.0f)` from heavy.ir.json `y` = 1).
    Atan2,
}

/// The binop of a class name, if lowered.
pub fn binop_of(name: &str) -> Option<BinOp> {
    Some(match name {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "div" => BinOp::IntDiv,
        "mod" => BinOp::ModUni,
        "%" => BinOp::ModBi,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        "&" => BinOp::BitAnd,
        "|" => BinOp::BitOr,
        "==" => BinOp::Eq,
        "!=" => BinOp::Neq,
        "&&" => BinOp::LogAnd,
        "||" => BinOp::LogOr,
        "<" => BinOp::Lt,
        "<=" => BinOp::Lte,
        ">" => BinOp::Gt,
        ">=" => BinOp::Gte,
        "max" => BinOp::Max,
        "min" => BinOp::Min,
        "pow" => BinOp::Pow,
        "atan2" => BinOp::Atan2,
        _ => return None,
    })
}

/// The no-creation-arg `k`. pd2hv `PdBinopObject.validate_configuration` sets
/// `self.__k = 0.0` when there is no arg and `to_hv` passes `{"k": self.__k}`
/// EXPLICITLY, so heavy.lang.json's defaults (`/` 1, `mod` / `%` 1) are never
/// used: hvcc generates `cBinop_k_onMessage(_c, NULL, HV_BINOP_DIVIDE, 0.0f, ..)`
/// for a bare `[/]` (cycle 42, evidence ctlmath-cycle42; the cycle-40 value 1
/// for `/` was wrong). The two abstractions take theirs from the abstraction:
/// `libs/pd/div.pd` `@hv_arg \$1 k float 1 false`, `libs/pd/atan2.pd` a bare
/// `@hv_obj __atan2` (heavy.ir.json `__atan2` `y` default 1).
fn binop_default(op: BinOp) -> f32 {
    match op {
        BinOp::IntDiv | BinOp::Atan2 => 1.0,
        _ => 0.0,
    }
}

/// Is this binop always hvcc's stateful form? `div` / `atan2` are abstractions
/// whose inner `__intdiv` / `__atan2` has both inlets wired.
fn binop_always_stateful(op: BinOp) -> bool {
    matches!(op, BinOp::IntDiv | BinOp::Atan2)
}

/// The cold-inlet initial value: `cBinop_init(&o, {float(k)}f)` /
/// `cBinop_k_onMessage(..., {float(k)}f, ...)` (`ControlBinop.py`).
pub fn binop_arg(n: &Node, op: BinOp) -> Result<f32, String> {
    if op == BinOp::Atan2 && !n.args.is_empty() {
        // libs/pd/atan2.pd has no `\$1`: the arg would be silently dropped.
        return Err(cerr(
            n,
            "an `atan2` creation arg is ignored by hvcc's libs/pd/atan2.pd (no `$1`), so it is \
             not supported",
        ));
    }
    match n.args.as_slice() {
        [] => Ok(binop_default(op)),
        [Arg::Num(v)] => Ok(c_float_literal(*v)),
        _ => Err(cerr(
            n,
            "a control binop needs no creation arg or one number (other args are not verified)",
        )),
    }
}

/// C's `(int) f` where it is defined (|f| < 2^31, not NaN); `None` = UB.
fn c_int(f: f32) -> Option<i32> {
    if f.is_nan() || !(-2147483648.0..2147483648.0).contains(&(f as f64)) {
        None
    } else {
        Some(f as i32)
    }
}

fn int_of(v: f32, what: &str) -> Result<i32, String> {
    c_int(v).ok_or_else(|| format!("`(int) {}` (the {}) is undefined in C", v, what))
}

/// A shift count `(int) k`: C is undefined outside 0..=31 (and x86 / wasm mask
/// it to 5 bits while ARM uses the low byte, so the targets disagree).
fn shift_count(k: f32) -> Result<u32, String> {
    let c = int_of(k, "shift count")?;
    if !(0..=31).contains(&c) {
        return Err(format!(
            "the shift count `(int) {}` = {} is outside 0..31: undefined in C (x86 / wasm mask it, \
             ARM does not)",
            k, c
        ));
    }
    Ok(c as u32)
}

/// `hv_max_f` / `hv_min_f` = libm `fmaxf` / `fminf` (HvUtils.h:234-235). For a
/// +0 / -0 pair the result is libm-defined (glibc's generic `fmaxf(-0, +0)` is
/// -0, musl's +0), so that pair is refused.
fn max_min(f: f32, k: f32, max: bool) -> Result<f32, String> {
    if f == 0.0 && k == 0.0 && f.is_sign_negative() != k.is_sign_negative() {
        return Err(format!(
            "`{}({}, {})` of a +0 / -0 pair is libm-defined (glibc and musl differ)",
            if max { "fmaxf" } else { "fminf" },
            f,
            k
        ));
    }
    Ok(if max { f.max(k) } else { f.min(k) })
}

/// `cBinop_perform_op` (`HvControlBinop.c:24-61`), in f32, op for op:
/// `f + k`, `f - k`, `f * k`, `(k != 0.0f) ? (f/k) : 0.0f`,
/// `ik = (int) k; (ik != 0) ? (float) (((int) f) / ik) : 0.0f`,
/// `%`: `ik = (int) k; (ik != 0) ? (float) (((int) f) % ik) : 0.0f`,
/// `mod`: `f = (k == 0.0f) ? 0.0f : (float) ((int) f % (int) k); (f < 0.0f) ? f +
/// fabsf(k) : f`, `(float) (((int) f) << ((int) k))`, `>>`, `&`, `|` on the int
/// casts, the comparisons `(f OP k) ? 1.0f : 0.0f`, `&&` `((f == 0.0f) || (k ==
/// 0.0f)) ? 0.0f : 1.0f`, `||` `((f == 0.0f) && (k == 0.0f)) ? 0.0f : 1.0f`,
/// `fmaxf`, `fminf`, `(f > 0.0f) ? powf(f, k) : 0.0f`, `((f == 0.0f) && (k ==
/// 0.0f)) ? 0.0f : atan2f(f, k)`.
/// `Err` where the C is undefined (an out-of-range float -> int, an int `/` or `%`
/// overflow or by zero, a shift count outside 0..31), libm-defined (a +0 / -0
/// `fmaxf` / `fminf`), or the result is a NaN (its sign / payload is
/// target-defined: x86 SSE makes a negative default NaN that glibc prints `-nan`,
/// wasm a positive one). `<<` of a negative / overflowing int is computed as
/// two's complement (gcc documents that semantics; clang / emcc emit the same
/// `shl`); `>>` of a negative int is arithmetic (gcc / clang).
pub fn binop_eval(op: BinOp, f: f32, k: f32) -> Result<f32, String> {
    let b = |c: bool| if c { 1.0f32 } else { 0.0 };
    let r = match op {
        BinOp::Add => f + k,
        BinOp::Sub => f - k,
        BinOp::Mul => f * k,
        BinOp::Div => {
            if k != 0.0 {
                f / k
            } else {
                0.0
            }
        }
        BinOp::IntDiv => {
            let ik = c_int(k).ok_or_else(|| {
                format!("`(int) {}` (the div right operand) is undefined in C", k)
            })?;
            if ik == 0 {
                0.0
            } else {
                let fi = c_int(f).ok_or_else(|| {
                    format!("`(int) {}` (the div left operand) is undefined in C", f)
                })?;
                fi.checked_div(ik)
                    .ok_or_else(|| format!("`{} / {}` overflows int in C", fi, ik))?
                    as f32
            }
        }
        BinOp::ModBi => {
            let ik = int_of(k, "% right operand")?;
            if ik == 0 {
                0.0
            } else {
                let fi = int_of(f, "% left operand")?;
                fi.checked_rem(ik)
                    .ok_or_else(|| format!("`{} % {}` overflows int in C", fi, ik))?
                    as f32
            }
        }
        BinOp::ModUni => {
            let m = if k == 0.0 {
                0.0
            } else {
                let fi = int_of(f, "mod left operand")?;
                let ik = int_of(k, "mod right operand")?;
                if ik == 0 {
                    return Err(format!(
                        "`mod {}`: `(int) {}` is 0, so `(int) f % (int) k` divides by zero in C \
                         (hvcc only tests `k == 0.0f`)",
                        k, k
                    ));
                }
                fi.checked_rem(ik)
                    .ok_or_else(|| format!("`{} % {}` overflows int in C", fi, ik))?
                    as f32
            };
            if m < 0.0 {
                m + k.abs()
            } else {
                m
            }
        }
        BinOp::Shl => {
            let fi = int_of(f, "<< left operand")?;
            fi.wrapping_shl(shift_count(k)?) as f32
        }
        BinOp::Shr => {
            let fi = int_of(f, ">> left operand")?;
            (fi >> shift_count(k)?) as f32
        }
        BinOp::BitAnd => (int_of(f, "& left operand")? & int_of(k, "& right operand")?) as f32,
        BinOp::BitOr => (int_of(f, "| left operand")? | int_of(k, "| right operand")?) as f32,
        BinOp::Eq => b(f == k),
        BinOp::Neq => b(f != k),
        BinOp::LogAnd => b(!(f == 0.0 || k == 0.0)),
        BinOp::LogOr => b(!(f == 0.0 && k == 0.0)),
        BinOp::Lt => b(f < k),
        BinOp::Lte => b(f <= k),
        BinOp::Gt => b(f > k),
        BinOp::Gte => b(f >= k),
        BinOp::Max => max_min(f, k, true)?,
        BinOp::Min => max_min(f, k, false)?,
        BinOp::Pow => {
            if f > 0.0 {
                f.powf(k)
            } else {
                0.0
            }
        }
        BinOp::Atan2 => {
            if f == 0.0 && k == 0.0 {
                0.0
            } else {
                f.atan2(k)
            }
        }
    };
    if r.is_nan() {
        return Err(format!(
            "the control binop result {:?}({}, {}) is NaN: its sign / payload is target-defined",
            op, f, k
        ));
    }
    Ok(r)
}

/// Cycle 42: hvcc's control unops (`HvControlUnop.c`, `ControlUnop.py`), each
/// reached from a Pd spelling: `abs sin cos tan atan log sqrt` are
/// `libs/pd/<name>.pd` = `@hv_obj __<name>`; `exp` is `libs/pd/exp.pd` = `[min
/// 87.3365]` (the constant `__min_k`) then `@hv_obj __exp`; `wrap` is
/// `libs/pd/wrap.pd` = `__cast_f` -> `[t a a]` -> (right) `__floor` -> `[-]`
/// inlet 1, (left) `[-]` inlet 0, i.e. `x - floorf(x)`; `log2` / `log10` exist
/// only as a `pd @hv_obj log2` / `log10` sub-patch (HLangUnop `__log2` /
/// `__log10`; pdparse names that node `@hv_obj log2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Abs,
    Sin,
    Cos,
    Tan,
    Atan,
    /// `libs/pd/exp.pd`: `fminf(x, 87.3365f)` (a list's 2nd element replaces
    /// 87.3365, `cBinop_k_onMessage`) then `expf`.
    Exp,
    Log,
    Log2,
    Log10,
    Sqrt,
    /// `libs/pd/wrap.pd`: `x - floorf(x)` (the `[-]` binop, f32).
    Wrap,
    /// Cycle 43: `__floor` / `__ceil` (`HV_UNOP_FLOOR` / `HV_UNOP_CEIL`,
    /// HvControlUnop.c:42-43, `floorf` / `ceilf`), reached only inside
    /// `libs/pd/int.pd`.
    Floor,
    Ceil,
}

/// The unop of a class name, if lowered.
pub fn unop_of(name: &str) -> Option<UnOp> {
    Some(match name {
        "abs" => UnOp::Abs,
        "sin" => UnOp::Sin,
        "cos" => UnOp::Cos,
        "tan" => UnOp::Tan,
        "atan" => UnOp::Atan,
        "exp" => UnOp::Exp,
        "log" => UnOp::Log,
        "sqrt" => UnOp::Sqrt,
        "wrap" => UnOp::Wrap,
        "@hv_obj log2" => UnOp::Log2,
        "@hv_obj log10" => UnOp::Log10,
        "@hv __floor" => UnOp::Floor,
        "@hv __ceil" => UnOp::Ceil,
        _ => return None,
    })
}

/// `libs/pd/exp.pd`'s `[min 87.3365]`: `{float("87.3365")}f`.
pub fn exp_clamp() -> f32 {
    c_float_literal(87.3365)
}

/// `1.442695040888963f` / `0.434294481903252f` (HvControlUnop.c:36-37): C float
/// literals, rounded once from the decimal.
pub fn unop_k_log2() -> f32 {
    "1.442695040888963".parse::<f32>().expect("literal")
}
pub fn unop_k_log10() -> f32 {
    "0.434294481903252".parse::<f32>().expect("literal")
}

/// `cUnop_onMessage` (`HvControlUnop.c:19-51`) on element 0 (a float), f32, the
/// host libm (`hv_sin_f` = `sinf` ...; HvUtils.h:238-258): `sinf cosf tanf atanf
/// expf fabsf`, `(f > 0.0f) ? sqrtf(f) : 0.0f`, `(f > 0.0f) ? logf(f) : 0.0f`,
/// `(f > 0.0f) ? (1.442695040888963f*logf(f)) : 0.0f`, `(f > 0.0f) ?
/// (0.434294481903252f*logf(f)) : 0.0f`. `Exp` / `Wrap` here are only the inner
/// `__exp` / `x - floorf(x)`; the exp clamp is applied by the caller (it reads
/// the message's 2nd element). `Err` on a NaN result (sign / payload is
/// target-defined).
pub fn unop_eval(op: UnOp, f: f32) -> Result<f32, String> {
    let r = match op {
        UnOp::Abs => f.abs(),
        UnOp::Sin => f.sin(),
        UnOp::Cos => f.cos(),
        UnOp::Tan => f.tan(),
        UnOp::Atan => f.atan(),
        UnOp::Exp => f.exp(),
        UnOp::Log => {
            if f > 0.0 {
                f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log2 => {
            if f > 0.0 {
                unop_k_log2() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log10 => {
            if f > 0.0 {
                unop_k_log10() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Sqrt => {
            if f > 0.0 {
                f.sqrt()
            } else {
                0.0
            }
        }
        UnOp::Wrap => binop_eval(BinOp::Sub, f, f.floor())?,
        UnOp::Floor => f.floor(),
        UnOp::Ceil => f.ceil(),
    };
    if r.is_nan() {
        return Err(format!(
            "the control unop result {:?}({}) is NaN: its sign / payload is target-defined",
            op, f
        ));
    }
    Ok(r)
}

/// Cycle 42: a bare-number object box (`#X obj x y 1;`): pd2hv
/// `PdParser` `elif self.__is_float(obj_type)` -> `HeavyObject("__var",
/// [float(obj_type)])` (`cVar_init_f(&o, {k}f)`, HvControlVar.c). `None` for any
/// other class name (and for `inf` / `nan` text, B34).
pub fn float_obj_value(n: &Node) -> Option<f32> {
    if n.kind != NodeKind::Object || crate::pdparse::is_nonfinite_text(&n.name) {
        return None;
    }
    let v: f64 = n.name.parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    Some(c_float_literal(v))
}

/// Cycle 42: Pd's `bang` / `b` = `libs/pd/{bang,b}.pd` = `@hv_obj __cast_b`
/// (`HV_CAST_BANG`: every message becomes a bang, HvControlCast.c:21-26).
fn is_bang_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && (n.name == "bang" || n.name == "b")
}

// ---- cycle 43 (w2-ctlvalue): value / routing / conversion objects --------
//
// docs/DESIGN-control-runtime.md section 11; hvcc quotes in
// harness/evidence/ctlvalue-cycle43/hvcc_C_quotes.txt. Every Pd class below is
// lowered the way pd2hv lowers it: an abstraction of `libs/pd/<name>.pd`
// (`int change moses spigot swap clip mtof ftom dbtopow dbtorms powtodb
// rmstodb`, transcribed object for object and connection for connection
// below), a Python graph (`select`/`sel` = PdSelectObject, `route` =
// PdRouteObject, `unpack` = PdUnpackObject), or one heavy object (`f`/`float` =
// `libs/pd/f.pd` = `@hv_obj __var \$1`; `pack` = PdPackObject `__pack`; a `bng`
// with an input = `libs/pd/bng.pd` = `@hv_obj __cast_b`). The expansion is
// spliced into the graph the way hv2ir keeps connection order (an abstraction
// inlet's connections replace the outer connection IN PLACE, an inner
// connection to an outlet is replaced by the outer connections of that outlet
// in order), and the heavy primitives below are folded at the loadbang instant.

/// The synthetic heavy primitives (names no `#X obj` record can spell: a Pd
/// class name never contains a space).
const HV_VAR: &str = "@hv __var";
const HV_IF: &str = "@hv __if";
const HV_SWITCH: &str = "@hv __switchcase";
const HV_SLICE: &str = "@hv __slice";
const HV_CAST_B: &str = "@hv __cast_b";
const HV_PACK: &str = "@hv __pack";
const HV_FLOOR: &str = "@hv __floor";
const HV_CEIL: &str = "@hv __ceil";
/// The unconnected right inlet of `select` / `route` (PdSelectObject /
/// PdRouteObject `inlet_right`, nothing behind it): a message into it is dropped.
const HV_UNUSED_INLET: &str = "@hv __inlet_right";
/// Cycle 44: hvcc's `__list` (`libs/pd/list.pd` -> `@hv_obj __list \$1`,
/// `HvControlList.c`); its one arg is the `hvListType` name.
const HV_LIST: &str = "@hv __list";
/// Cycle 52: a `symbol <word>` that only ever feeds `list store` messages (symhash_ok):
/// hvcc's `__var` initialised with `cVar_init_s` (HV_MSG_HASH), banged.
const HV_SYMHASH: &str = "@hv __symhash";
/// Cycle 52: the in-simulation spelling of HV_SYMHASH's output, a HASH atom (never printed:
/// only `list store` `send` may consume it). `<tag><symbol node>:<word>`.
const HASH_TAG: &str = "\u{1}hvhash:";

/// Cycle 52: a hash atom's (symbol node, word), if `a` is one.
fn hash_atom(a: &MAtom) -> Option<(usize, &str)> {
    match a {
        MAtom::Sym(s) => {
            let r = s.strip_prefix(HASH_TAG)?;
            let (i, w) = r.split_once(':')?;
            Some((i.parse().ok()?, w))
        }
        _ => None,
    }
}

/// Cycle 52: the refusal a hash atom gives anywhere but a `list store` `send` name.
fn hash_refusal(node: usize) -> String {
    format!(
        "control: `symbol` (node {}): {}",
        node, SYMBOL_HASH_ARG_REFUSAL
    )
}

/// Cycle 52: a `symbol <word>` (plain word, no inlet-1 edge) whose every outgoing edge goes to
/// inlet 0 of a plain message box (no `,` / `;`) whose every outgoing edge goes to inlet 0 of a
/// `list store`. Its hash can then reach only `list store` messages; the simulation refuses it
/// in every one except as a `send` name (HvControlList.c cList_store_send: a hash names the
/// receiver as the symbol's own hash would).
fn symhash_ok(patch: &Patch, n: &Node) -> bool {
    if !(n.kind == NodeKind::Object
        && n.name == "symbol"
        && matches!(n.args.as_slice(), [Arg::Sym(w)] if plain_symbol(w)))
    {
        return false;
    }
    let outs: Vec<&Edge> = patch
        .edges
        .iter()
        .filter(|e| e.src_node == n.index)
        .collect();
    if outs.is_empty()
        || patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet != 0)
    {
        return false;
    }
    outs.iter().all(|e| {
        let m = match patch.node(e.dst_node) {
            Some(m) => m,
            None => return false,
        };
        let mouts: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|x| x.src_node == m.index)
            .collect();
        e.src_outlet == 0
            && e.dst_inlet == 0
            && m.kind == NodeKind::Placeholder
            && m.name == "msg"
            && !is_seq_msg(m)
            && !mouts.is_empty()
            && mouts.iter().all(|x| {
                x.dst_inlet == 0 && patch.node(x.dst_node).map(is_list_store).unwrap_or(false)
            })
    })
}

/// Cycle 52: rewrite every symhash_ok `symbol` to HV_SYMHASH (the same node index).
fn symhash_rewrite(mut p: Patch) -> Patch {
    let ok: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| symhash_ok(&p, n))
        .map(|n| n.index)
        .collect();
    for n in p.nodes.iter_mut().filter(|n| ok.contains(&n.index)) {
        n.name = HV_SYMHASH.to_string();
    }
    p
}
/// Cycle 47: hvcc's `__random` (HvControlRandom.c), from libs/pd/random.pd's
/// `pd @hv_obj random`.
const HV_RANDOM: &str = "@hv __random";
/// Cycle 50 (B19 step 13): hvcc's `__tabread` / `__tabwrite` (HvControlTabread.c /
/// HvControlTabwrite.c) from libs/pd/tabread.pd / tabwrite.pd, and the length source
/// standing for tabread.pd's `symbol $1` -> `table $1 length` -> `system` chain (it always
/// names the creation-arg table and outputs `(float) hTable_getLength`); arg 0 = table name.
const HV_TABREAD: &str = "@hv __tabread";
const HV_TABWRITE: &str = "@hv __tabwrite";
const HV_TABLEN: &str = "@hv __tablen";
/// Cycle 50: the largest control table pdlang lowers (floats); hvcc has no bound.
pub const MAX_TABLE_LEN: u64 = 1 << 20;

/// Cycle 50 (B19 step 13): one control table as hvcc builds it (quotes
/// `harness/evidence/tables-cycle50/hvcc_quotes.txt` [P1]-[P8] [R1]-[R6] [C1]-[C5]): a `table NAME
/// [SIZE [@hv_table]]` object or an `#X array` record. `init` holds exactly `len` binary32
/// values: the `#A` values as hvcc's C literals (`{float(v)}f`), zero-padded to `len` (hvcc's
/// `hTable_init` / `hTable_initWithData` zero the buffer first). Under HV_SIMD_NONE (every oracle
/// column) `hTable_getSize` == `hTable_getLength` == `len`.
#[derive(Clone, Debug, PartialEq)]
pub struct TableDef {
    pub name: String,
    pub len: u32,
    pub init: Vec<f32>,
    /// `@hv_table` (hvcc's host API exposes it; pdlang does not, this cycle).
    pub is_extern: bool,
}

/// Cycle 50: the diagnostic prefix of a table shape pdlang refuses (hvcc's own verdict is named
/// after it where hvcc rejects the shape too).
const TABLE_REFUSAL: &str = "control table";

/// Cycle 50: does `patch` use control tables (a `tabread` / `tabwrite` box or an `#X array`
/// record)? Only such a patch has its table declarations checked and stored (docs/STATE-ABI.md 4s).
pub fn uses_control_tables(patch: &Patch) -> bool {
    !patch.arrays.is_empty() || patch.nodes.iter().any(is_table_obj)
}

fn is_table_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "tabread" | "tabwrite")
}

/// The table a `tabread` / `tabwrite` names (hvcc: `args["table"].split(" ")[0]`, after
/// `HeavyObject` cut a `NAME @hv_table` atom to NAME, [P7] [R2] [R3]); `None` when it has no
/// single symbol arg or a space that is not exactly ` @hv_table` (its `symbol $1` would then
/// hold a different string than the name the table is found by — not modelled).
fn table_ref(n: &Node) -> Option<String> {
    match n.args.as_slice() {
        [Arg::Sym(s)] => {
            let s = s.strip_suffix(" @hv_table").unwrap_or(s);
            if s.is_empty() || s.contains(' ') {
                None
            } else {
                Some(s.to_string())
            }
        }
        _ => None,
    }
}

/// `int(decimal.Decimal(text))` for an `#X array` SIZE atom ([P3]): truncation toward zero.
fn array_size(text: &str) -> Option<u64> {
    let v: f64 = text.parse().ok()?;
    if !v.is_finite() || v < 0.0 || v.trunc() > u64::MAX as f64 {
        return None;
    }
    Some(v.trunc() as u64)
}

/// Cycle 50: every control table of `patch` (the `#X array` records first, in file order, then
/// the `table` objects in node order), as hvcc builds them; a shape hvcc rejects, or one whose
/// hvcc reading is not verified, is refused (positioned, naming the cause).
pub fn table_defs(patch: &Patch) -> Result<Vec<TableDef>, String> {
    let mut defs: Vec<TableDef> = Vec::new();
    let mut add = |d: TableDef, at: &str| -> Result<(), String> {
        if d.is_extern
            && !d
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!(
                "{}: {} `{}`: an `@hv_table` name may only hold letters, digits and `_` \
                 (HLangTable: \"Table names may only contain alphanumeric characters or \
                 underscore\"); {}",
                at, TABLE_REFUSAL, d.name, HVCC_REJECTS
            ));
        }
        if d.len as u64 > MAX_TABLE_LEN {
            return Err(format!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                at, TABLE_REFUSAL, d.name, d.len, MAX_TABLE_LEN
            ));
        }
        if defs.iter().any(|e| e.name == d.name) {
            return Err(format!(
                "{}: {} `{}`: a second table of the same name (tables are one public namespace; \
                 hv2ir LocalVars.register_object raises \"already exists, and the new object is \
                 static or unique\"); {}",
                at, TABLE_REFUSAL, d.name, HVCC_REJECTS
            ));
        }
        defs.push(d);
        Ok(())
    };
    for a in &patch.arrays {
        let mut parts = a.name.split(' ');
        let name = parts.next().unwrap_or("").to_string();
        let is_extern = parts.next() == Some("@hv_table");
        let declared = array_size(&a.size).ok_or_else(|| {
            format!(
                "{}: {} `{}`: the `#X array` size `{}` is not a non-negative number",
                a.at, TABLE_REFUSAL, name, a.size
            )
        })?;
        if name.is_empty() || a.name.split(' ').count() > 2 || (!is_extern && a.name.contains(' '))
        {
            return Err(format!(
                "{}: {} `{}`: an `#X array` name with a space (other than ` @hv_table`) is not \
                 supported",
                a.at, TABLE_REFUSAL, a.name
            ));
        }
        let mut init = Vec::with_capacity(a.values.len());
        for v in &a.values {
            let x: f64 = v.parse().unwrap_or(f64::NAN);
            if !x.is_finite() {
                return Err(format!(
                    "{}: {} `{}`: the `#A` value `{}` is not finite (hvcc writes `{{float(v)}}f` into \
                     its C, which does not compile)",
                    a.at, TABLE_REFUSAL, name, v
                ));
            }
            init.push(c_float_literal(x));
        }
        // B59 (cycle 51, gui-cycle51/hvcc_quotes.txt [B1] [B4]): finalize_array, when it runs,
        // sets size = max(declared, n) but EXTENDS the values by `max(declared, n) - declared`
        // zeros (not up to the size); HLangTable then sets the length to the NUMBER OF VALUES when
        // there are any, else keeps the size. declared 3 + 4 values -> [v v v v 0] length 5;
        // declared 5 + 2 values -> [v v] length 2; no values -> declared zeros.
        let n = init.len() as u64;
        if a.finalized && declared != n {
            let extra = declared.max(n) - declared;
            if n + extra > MAX_TABLE_LEN {
                return Err(format!(
                    "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                    a.at,
                    TABLE_REFUSAL,
                    name,
                    n + extra,
                    MAX_TABLE_LEN
                ));
            }
            init.resize((n + extra) as usize, 0.0);
        }
        let len = if init.is_empty() {
            declared
        } else {
            init.len() as u64
        };
        if len > MAX_TABLE_LEN {
            return Err(format!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                a.at, TABLE_REFUSAL, name, len, MAX_TABLE_LEN
            ));
        }
        init.resize(len as usize, 0.0);
        add(
            TableDef {
                name,
                len: len as u32,
                init,
                is_extern,
            },
            &a.at,
        )?;
    }
    for n in &patch.nodes {
        if n.kind != NodeKind::Object || n.name != "table" {
            continue;
        }
        let at = format!("control: `table` (node {})", n.index);
        let name = match n.args.first() {
            Some(Arg::Sym(s)) if !s.contains(' ') => s.clone(),
            Some(Arg::Sym(s)) => {
                return Err(format!(
                    "{}: {} `{}`: a `table` name with a space is not supported",
                    at, TABLE_REFUSAL, s
                ))
            }
            Some(Arg::Num(_)) => {
                return Err(format!(
                    "{}: {}: a numeric `table` name is not supported (hvcc's reading not verified)",
                    at, TABLE_REFUSAL
                ))
            }
            // A nameless `table` keeps its pre-cycle-50 refusal (B50: \"except as an
            // unconnected box with a name\"; pd2hv: ERROR_MISSING_REQUIRED_ARGUMENT).
            None => continue,
        };
        // PdTableObject [P6]: size = int(arg 1), 0 when absent; extern iff arg 2 == @hv_table.
        let len = match n.args.get(1) {
            None => 0u64,
            Some(Arg::Num(v)) if v.is_finite() && *v >= 0.0 && v.fract() == 0.0 => *v as u64,
            Some(_) => {
                return Err(format!(
                    "{}: {} `{}`: a `table` size that is not a non-negative integer is not \
                     supported (hvcc's `int()` reading not verified)",
                    at, TABLE_REFUSAL, name
                ))
            }
        };
        let is_extern = match n.args.get(2) {
            None => false,
            Some(Arg::Sym(s)) if s == "@hv_table" && n.args.len() == 3 => true,
            Some(_) => {
                return Err(format!(
                "{}: {} `{}`: `table` takes NAME [SIZE [@hv_table]] (other args are not verified)",
                at, TABLE_REFUSAL, name
            ))
            }
        };
        if len > MAX_TABLE_LEN {
            return Err(format!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                at, TABLE_REFUSAL, name, len, MAX_TABLE_LEN
            ));
        }
        add(
            TableDef {
                name,
                len: len as u32,
                init: vec![0.0; len as usize],
                is_extern,
            },
            &at,
        )?;
    }
    Ok(defs)
}

/// Cycle 50: does the `tabread` / `tabwrite` `n` name a table of `defs` with at least one
/// element? (One that does not keeps its pre-cycle-50 refusal, B26; hvcc rejects a missing
/// table too: "Cannot find table named ...".)
fn table_resolves(n: &Node, defs: &[TableDef]) -> bool {
    match table_ref(n) {
        Some(t) => defs.iter().any(|d| d.name == t && d.len > 0),
        None => false,
    }
}
/// Cycle 44: the `hvListType` names (`HvControlList.h:26-33`) a `list` sub-selector
/// may spell (`ControlList.get_C_init`: `HV_LIST_<type.upper()>`).
const LIST_TYPES: [&str; 6] = ["append", "prepend", "split", "store", "trim", "length"];

// ---- cycle 44 (w1-ctllist): hvcc's `__list` (HvControlList.c), op for op ----
//
// docs/DESIGN-control-runtime.md section 12; quotes in
// harness/evidence/ctllist-cycle44/hvcc_C_quotes.txt. A message is a Vec<MAtom>
// (HvMessage elements: F = HV_MSG_FLOAT, Bang = HV_MSG_BANG, Sym / Stop =
// HV_MSG_SYMBOL; HV_MSG_HASH never reaches a list here: `__var` / `__pack`
// refuse symbols that would become hashes). Timestamps are irrelevant (the
// loadbang instant).

/// The symbol text of an element (`msg_isSymbol` + `msg_getSymbol`).
fn sym_of(a: &MAtom) -> Option<&str> {
    match a {
        MAtom::Sym(s) => Some(s.as_str()),
        MAtom::Stop => Some("stop"),
        _ => None,
    }
}

/// `aIsEmpty = (msg_getNumElements(a) == 1 && msg_isBang(a, 0))`.
fn list_is_empty(a: &[MAtom]) -> bool {
    a.len() == 1 && a[0] == MAtom::Bang
}

/// `cList_combine_lists` (HvControlList.c:43-69): a, then b, an "empty" (a lone
/// bang) side contributing nothing; nothing at all -> a bang.
fn list_combine(a: &[MAtom], b: &[MAtom]) -> Vec<MAtom> {
    let mut n = Vec::new();
    if !list_is_empty(a) {
        n.extend_from_slice(a);
    }
    if !list_is_empty(b) {
        n.extend_from_slice(b);
    }
    if n.is_empty() {
        n.push(MAtom::Bang);
    }
    n
}

/// `cList_trim` (:72-94): a leading symbol `list` / `symbol` is dropped (a lone
/// one -> a bang); anything else passes unchanged.
fn list_trim(m: &[MAtom]) -> Vec<MAtom> {
    match m.first().and_then(sym_of) {
        Some("list") | Some("symbol") => {
            if m.len() <= 1 {
                vec![MAtom::Bang]
            } else {
                m[1..].to_vec()
            }
        }
        _ => m.to_vec(),
    }
}

/// `cList_untrim` (:109-126) + `cList_wrap_symbol` (:97-106): a message whose
/// element 0 is a symbol gets `list` prepended, a lone symbol becomes
/// `symbol <s>`; anything else passes unchanged.
fn list_untrim(m: &[MAtom]) -> Vec<MAtom> {
    if m.first().and_then(sym_of).is_some() {
        let tag = if m.len() == 1 { "symbol" } else { "list" };
        let mut n = vec![MAtom::Sym(tag.to_string())];
        n.extend_from_slice(m);
        n
    } else {
        m.to_vec()
    }
}

/// `cList_slice` (:129-158): elements `[start, end)` (`end < 0` counts from the
/// end, `numElements + 1 + end`); an empty / out-of-range slice -> a bang; a
/// slice starting with a symbol is tagged `symbol` (one element) or `list`.
fn list_slice(m: &[MAtom], start: i64, end: i64) -> Vec<MAtom> {
    let ne = m.len() as i64;
    let end = if end < 0 { ne + 1 + end } else { end };
    if start >= end || start < 0 || start >= ne || end < 0 || end > ne {
        return vec![MAtom::Bang];
    }
    let part = &m[start as usize..end as usize];
    let mut n = Vec::new();
    if sym_of(&part[0]).is_some() {
        n.push(MAtom::Sym(
            if part.len() == 1 { "symbol" } else { "list" }.to_string(),
        ));
    }
    n.extend_from_slice(part);
    n
}

/// `(int) msg_getFloat(m, i)` where hvcc's read is defined: `i` in range, the
/// element a float (a bang reads `data.f` of `data.s = NULL`, i.e. 0.0f: both are
/// accepted) and the cast defined. `what` names the operand in the diagnostic.
fn list_int_at(m: &[MAtom], i: usize, what: &str) -> Result<i32, String> {
    let f = match m.get(i) {
        Some(MAtom::F(v)) => *v,
        Some(MAtom::Bang) => 0.0,
        Some(_) => {
            return Err(format!(
                "{}: hvcc reads `msg_getFloat` of a SYMBOL element (its pointer bits; \
                 target-dependent), so it is not supported",
                what
            ))
        }
        None => {
            return Err(format!(
                "{}: hvcc reads `msg_getFloat(m, {})` past the end of a {}-element message \
                 (undefined), so it is not supported",
                what,
                i,
                m.len()
            ))
        }
    };
    c_int(f).ok_or_else(|| {
        format!(
            "{}: `(int) {}` is undefined in C, so it is not supported",
            what, f
        )
    })
}

/// i64 arithmetic of hvcc's `int` expressions, refused if it would overflow the
/// C `int` (undefined).
fn list_i32(v: i64, what: &str) -> Result<i64, String> {
    if v < i32::MIN as i64 || v > i32::MAX as i64 {
        Err(format!(
            "{}: the C `int` arithmetic overflows (undefined), so it is not supported",
            what
        ))
    } else {
        Ok(v)
    }
}

/// A synthetic primitive node of the expansion.
fn is_hv_prim(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name.starts_with("@hv ")
}

/// Cycle 43: the Pd classes lowered by the value-object expansion.
pub fn is_value_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(
            n.name.as_str(),
            "f" | "float"
                | "symbol"
                | "i"
                | "int"
                | "change"
                | "moses"
                | "sel"
                | "select"
                | "route"
                | "spigot"
                | "swap"
                | "pack"
                | "unpack"
                | "clip"
                | "mtof"
                | "ftom"
                | "dbtopow"
                | "dbtorms"
                | "powtodb"
                | "rmstodb"
                // Cycle 44: `libs/pd/list.pd` (`__list`) and `libs/pd/until.pd`.
                | "list"
                | "until"
                // Cycle 47: libs/pd/stripnote.pd, random.pd, makenote.pd (verbatim text).
                | "stripnote"
                | "random"
                | "makenote"
        )
}

/// `hv_string_to_hash` (static/HvUtils.c:19-50, MurmurHash2, seed 0 ^ len) for
/// the ASCII strings pdlang passes (`plain_symbol`): `msg_getHash` of a symbol
/// element and `HeavyObject.get_hash` of a string case (the same algorithm).
pub fn hv_hash_str(s: &str) -> u32 {
    const N: u32 = 0x5bd1_e995;
    let b = s.as_bytes();
    let mut x: u32 = b.len() as u32;
    let mut i = 0;
    while b.len() - i >= 4 {
        let mut k = u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        k = k.wrapping_mul(N);
        k ^= k >> 24;
        k = k.wrapping_mul(N);
        x = x.wrapping_mul(N);
        x ^= k;
        i += 4;
    }
    let rest = b.len() - i;
    if rest >= 3 {
        x ^= (b[i + 2] as u32) << 16;
    }
    if rest >= 2 {
        x ^= (b[i + 1] as u32) << 8;
    }
    if rest >= 1 {
        x ^= b[i] as u32;
        x = x.wrapping_mul(N);
    }
    x ^= x >> 13;
    x = x.wrapping_mul(N);
    x ^= x >> 15;
    x
}

/// `msg_getHash(m, i)` (static/HvMessage.c:146-159): bang `0xFFFFFFFF`, a float
/// its binary32 bits, a symbol `hv_string_to_hash`.
pub fn atom_hash(a: &MAtom) -> u32 {
    match a {
        MAtom::Bang => 0xFFFF_FFFF,
        MAtom::F(v) => v.to_bits(),
        MAtom::Stop => hv_hash_str("stop"),
        MAtom::Sym(s) => hv_hash_str(s),
    }
}

/// Cycle 71 (B79): a lone `symbol` atom into `del` / `delay` (hvcc's switchcase reads element 1 of a
/// 1-element message: `hv_assert(i < msg_getNumElements(m))` in msg_getHash, quotes fm7-cycle71 [W2]).
pub const DEL_LONE_SYMBOL_REFUSAL: &str =
    "a lone `symbol` atom into `del` / `delay`: hvcc's switchcase reads \
     element 1 of a 1-element message (msg_getHash past the end, an assert in hvcc)";

/// Cycle 71 (B79): the element hvcc's generated `__switchcase` switches on (ControlSwitchcase.get_C_impl, quotes
/// fm7-cycle71 [W1]): element 1 when element 0 hashes to "symbol" (a `symbol` symbol, or a float whose bits are that
/// hash), else element 0. `None` for an empty message; `Some(None)` for a lone `symbol` (hvcc asserts, [W2]).
pub fn switchcase_key(msg: &[MAtom]) -> Option<Option<&MAtom>> {
    let first = msg.first()?;
    if atom_hash(first) == hv_hash_str("symbol") {
        Some(msg.get(1))
    } else {
        Some(Some(first))
    }
}

/// Cycle 71 (B79): does a message into `del` / `delay` inlet 0 take delay.pd's `__switchcase stop` case
/// (quotes [W1] [W5])? `Err` for a lone `symbol` (refused, hvcc asserts).
fn del_is_stop(n: &Node, msg: &[MAtom]) -> Result<bool, String> {
    match switchcase_key(msg) {
        None => Ok(false),
        Some(None) => Err(cerr(n, DEL_LONE_SYMBOL_REFUSAL)),
        Some(Some(k)) => Ok(atom_hash(k) == hv_hash_str("stop")),
    }
}

/// Python's `float(token)` accepts digit-group underscores (`1_0` = 10) that
/// Rust's parse refuses: such a token's case hash would differ, so it is refused.
fn py_float_ambiguous(t: &str) -> bool {
    t.contains('_') && t.replace('_', "").parse::<f64>().is_ok()
}

/// One `__switchcase` case (PdSelectObject / PdRouteObject: `float(a)` where it
/// converts, else the string) -> its hash (`HeavyObject.get_hash`: a float is
/// `unpack("@I", pack("@f", float(x)))` = the f64 rounded to binary32 by a C
/// cast — NOT the decimal->f32 rounding of a message literal; a string its
/// MurmurHash2; `"bang"` is `0xFFFFFFFF`).
fn case_hash(n: &Node, a: &Arg) -> Result<u32, String> {
    match a {
        Arg::Num(v) => {
            if !v.is_finite() || !((*v as f32).is_finite()) {
                return Err(cerr(
                    n,
                    &format!(
                        "a non-finite `{}` case `{}` (inf / nan text, or beyond binary32) is not \
                         supported (not verified against hvcc)",
                        n.name, v
                    ),
                ));
            }
            Ok((*v as f32).to_bits())
        }
        Arg::Sym(s) if s == "bang" => Ok(0xFFFF_FFFF),
        Arg::Sym(s) if py_float_ambiguous(s) => Err(cerr(
            n,
            &format!(
                "`{}` case `{}`: Python's float() reads it as a number but pdlang does not (digit \
                 underscores), so its hash is not verified",
                n.name, s
            ),
        )),
        Arg::Sym(s) if plain_symbol(s) => Ok(hv_hash_str(s)),
        Arg::Sym(s) => Err(cerr(
            n,
            &format!(
                "`{}` case `{}` (a `$`, backslash or quote) is not supported",
                n.name, s
            ),
        )),
    }
}

/// One object of an expansion template.
#[derive(Clone, Debug)]
enum TObj {
    /// A comment of the abstraction (keeps the transcribed indices verbatim).
    Skip,
    /// An abstraction inlet / outlet, with its port number (pd2hv orders an
    /// abstraction's inlets and outlets by x position).
    Inlet(usize),
    Outlet(usize),
    /// An object (class name + args).
    Obj(String, Vec<Arg>),
    /// A message box (body tokens).
    Msg(Vec<String>),
    /// Cycle 44: an object whose RAW body tokens matter (`print <label> ...`:
    /// `print_label` reads the first body token): class name + tokens.
    ObjBody(String, Vec<String>),
}

/// An expansion: objects + connections `(src, outlet, dst, inlet)` in the
/// abstraction's connection order.
#[derive(Clone, Debug)]
struct Tmpl {
    objs: Vec<TObj>,
    conns: Vec<(usize, usize, usize, usize)>,
}

impl Tmpl {
    fn n_ports(&self, inlet: bool) -> usize {
        self.objs
            .iter()
            .filter_map(|o| match (o, inlet) {
                (TObj::Inlet(j), true) | (TObj::Outlet(j), false) => Some(j + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }
}

fn o(name: &str, args: &[f64]) -> TObj {
    TObj::Obj(
        name.to_string(),
        args.iter().map(|v| Arg::Num(*v)).collect(),
    )
}
fn os(name: &str, args: &[&str]) -> TObj {
    TObj::Obj(
        name.to_string(),
        args.iter().map(|s| Arg::Sym(s.to_string())).collect(),
    )
}
fn m(body: &str) -> TObj {
    TObj::Msg(body.split_whitespace().map(|t| t.to_string()).collect())
}
fn tmpl(objs: Vec<TObj>, conns: &[(usize, usize, usize, usize)]) -> Tmpl {
    Tmpl {
        objs,
        conns: conns.to_vec(),
    }
}

/// The `\$k` values of an abstraction (`@hv_arg \$k <name> float <default>`):
/// creation args where given (numbers only), else the defaults.
fn abs_args(n: &Node, defaults: &[f64]) -> Result<Vec<f64>, String> {
    if n.args.len() > defaults.len() {
        return Err(cerr(
            n,
            &format!(
                "`{}` takes at most {} creation arg(s) in hvcc's libs/pd abstraction (extra args \
                 are not verified)",
                n.name,
                defaults.len()
            ),
        ));
    }
    let mut v = defaults.to_vec();
    for (i, a) in n.args.iter().enumerate() {
        match a {
            Arg::Num(x) if x.is_finite() => v[i] = *x,
            _ => {
                return Err(cerr(
                    n,
                    &format!(
                        "`{}` creation arg {} is not a finite number (hvcc's `@hv_arg` is a float)",
                        n.name,
                        i + 1
                    ),
                ))
            }
        }
    }
    Ok(v)
}

/// The expansion of one value object, or `None` for a heavy primitive / a class
/// that is not expanded. Templates are transcribed from
/// `hvcc/interpreters/pd2hv/libs/pd/<name>.pd` with the file's object indices
/// (comments kept as `Skip`); `pd @hv_obj <t> ...` sub-patches are the heavy
/// object `<t>` (pd2hv ignores their canvas).
fn expansion(n: &Node, has_input: bool) -> Result<Option<Tmpl>, String> {
    let t = match n.name.as_str() {
        // libs/pd/f.pd, float.pd: inlet(x13) -> __var in 0, inlet(x124) -> in 1.
        "f" | "float" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Skip,
                    o(HV_VAR, &[a[0]]),
                    TObj::Outlet(0),
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                ],
                &[(1, 0, 2, 0), (3, 0, 1, 0), (4, 0, 1, 1)],
            )
        }
        // Cycle 49: libs/pd/symbol.pd = float.pd's shape: inlet(x13) -> `__var \$1` in 0,
        // inlet(x124) -> in 1, one outlet. hvcc's `__var` arg is `value_type: auto`
        // (heavy.ir.json): measured (abstractions2-cycle49/logs/symbol_hvcc_init.log)
        // `symbol 0` / `symbol 2.5` / a bare `symbol` -> cVar_init_f(k), `symbol foo`
        // -> cVar_init_s (HV_MSG_HASH). A numeric `symbol` is therefore `f` at run time.
        "symbol" => {
            if let Some(Arg::Sym(_)) = n.args.first() {
                return Err(cerr(n, SYMBOL_HASH_ARG_REFUSAL));
            }
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    o(HV_VAR, &[a[0]]),
                    TObj::Inlet(1),
                    TObj::Skip,
                ],
                &[(0, 0, 2, 0), (2, 0, 1, 0), (3, 0, 2, 1)],
            )
        }
        // libs/pd/i.pd: `int \$1` between two inlets and an outlet.
        "i" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(0),
                    TObj::Skip,
                    o("int", &[a[0]]),
                ],
                &[(0, 0, 4, 0), (1, 0, 4, 1), (4, 0, 2, 0)],
            )
        }
        // libs/pd/int.pd
        "int" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    o("f", &[a[0]]),
                    TObj::Inlet(1),
                    TObj::Outlet(0),
                    o(HV_IF, &[a[0]]),
                    o(">", &[0.0]),
                    o(HV_FLOOR, &[]),
                    o(HV_CEIL, &[]),
                    TObj::Skip,
                    os("t", &["a", "a"]),
                ],
                &[
                    (0, 0, 1, 0),
                    (1, 0, 9, 0),
                    (2, 0, 1, 1),
                    (4, 0, 7, 0),
                    (4, 1, 6, 0),
                    (5, 0, 4, 1),
                    (6, 0, 3, 0),
                    (7, 0, 3, 0),
                    (9, 0, 4, 0),
                    (9, 1, 5, 0),
                ],
            )
        }
        // libs/pd/change.pd (`pd @hv_obj if` with no arg: heavy.lang `if` k 0)
        "change" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    o(HV_IF, &[0.0]),
                    os("t", &["f", "f"]),
                    TObj::Outlet(0),
                    os("route", &["bang", "set"]),
                    o("!=", &[a[0]]),
                    TObj::Skip,
                    TObj::Inlet(0),
                    os("t", &["f", "f"]),
                    o("f", &[a[0]]),
                ],
                &[
                    (0, 1, 1, 0),
                    (1, 0, 8, 0),
                    (1, 1, 4, 1),
                    (3, 0, 8, 0),
                    (3, 1, 4, 1),
                    (3, 1, 8, 1),
                    (3, 2, 7, 0),
                    (4, 0, 0, 1),
                    (6, 0, 3, 0),
                    (7, 0, 0, 0),
                    (7, 1, 4, 0),
                    (8, 0, 2, 0),
                ],
            )
        }
        // libs/pd/moses.pd (`pd @hv_obj __if`: heavy.ir `__if` k 0)
        "moses" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(0),
                    TObj::Outlet(1),
                    o(">=", &[a[0]]),
                    TObj::Skip,
                    os("t", &["a", "a"]),
                    o(HV_IF, &[0.0]),
                ],
                &[
                    (0, 0, 6, 0),
                    (1, 0, 4, 1),
                    (4, 0, 7, 1),
                    (6, 0, 7, 0),
                    (6, 1, 4, 0),
                    (7, 0, 2, 0),
                    (7, 1, 3, 0),
                ],
            )
        }
        // libs/pd/spigot.pd
        "spigot" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(0),
                    TObj::Skip,
                    o(HV_IF, &[a[0]]),
                ],
                &[(0, 0, 4, 0), (1, 0, 4, 1), (4, 1, 2, 0)],
            )
        }
        // libs/pd/swap.pd (`pd @hv_obj __switchcase bang`: HvSwitchcase, not route)
        "swap" => {
            let a = abs_args(n, &[0.0])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(0),
                    TObj::Outlet(1),
                    o("f", &[]),
                    os("t", &["b", "b"]),
                    os("t", &["b", "f"]),
                    o("f", &[a[0]]),
                    os(HV_SWITCH, &["bang"]),
                    TObj::Skip,
                ],
                &[
                    (0, 0, 8, 0),
                    (1, 0, 7, 1),
                    (4, 0, 3, 0),
                    (5, 0, 7, 0),
                    (5, 1, 4, 0),
                    (6, 0, 7, 0),
                    (6, 1, 4, 0),
                    (7, 0, 2, 0),
                    (8, 0, 5, 0),
                    (8, 1, 6, 0),
                ],
            )
        }
        // libs/pd/clip.pd (inlets by x: x14 = 0, x61 = 1, x104 = 2)
        "clip" => {
            let a = abs_args(n, &[0.0, 1.0])?;
            tmpl(
                vec![
                    TObj::Inlet(1),
                    TObj::Inlet(2),
                    TObj::Skip,
                    TObj::Skip,
                    o("min", &[a[1]]),
                    o("max", &[a[0]]),
                    TObj::Outlet(0),
                    TObj::Inlet(0),
                ],
                &[
                    (0, 0, 5, 1),
                    (1, 0, 4, 1),
                    (4, 0, 5, 0),
                    (5, 0, 6, 0),
                    (7, 0, 4, 0),
                ],
            )
        }
        // libs/pd/mtof.pd
        "mtof" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    TObj::Skip,
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    o("*", &[440.0]),
                    o("-", &[69.0]),
                    o("/", &[12.0]),
                    o("pow", &[1.0]),
                    m("2"),
                    os("t", &["a", "a"]),
                ],
                &[
                    (1, 0, 4, 0),
                    (3, 0, 2, 0),
                    (4, 0, 5, 0),
                    (5, 0, 8, 0),
                    (6, 0, 3, 0),
                    (7, 0, 6, 0),
                    (8, 0, 7, 0),
                    (8, 1, 6, 1),
                ],
            )
        }
        // libs/pd/ftom.pd (`pd @hv_obj __log2` = HLangUnop `__log2`)
        "ftom" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    o("/", &[440.0]),
                    o("*", &[12.0]),
                    o("+", &[69.0]),
                    TObj::Skip,
                    os("t", &["f", "f"]),
                    o(">", &[0.0]),
                    m("-1500"),
                    o(HV_IF, &[0.0]),
                    o("@hv_obj log2", &[]),
                ],
                &[
                    (0, 0, 6, 0),
                    (2, 0, 10, 0),
                    (3, 0, 4, 0),
                    (4, 0, 1, 0),
                    (6, 0, 9, 0),
                    (6, 1, 7, 0),
                    (7, 0, 9, 1),
                    (8, 0, 1, 0),
                    (9, 0, 8, 0),
                    (9, 1, 2, 0),
                    (10, 0, 3, 0),
                ],
            )
        }
        // libs/pd/dbtopow.pd
        "dbtopow" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    m("10"),
                    o("pow", &[]),
                    o("-", &[100.0]),
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    os("t", &["f", "f"]),
                    o(">", &[0.0]),
                    m("0"),
                    o("min", &[870.0]),
                    os("t", &["a", "a"]),
                    o(HV_IF, &[0.0]),
                    o("/", &[10.0]),
                ],
                &[
                    (0, 0, 1, 0),
                    (1, 0, 4, 0),
                    (2, 0, 11, 0),
                    (3, 0, 5, 0),
                    (5, 0, 10, 0),
                    (5, 1, 6, 0),
                    (6, 0, 10, 1),
                    (7, 0, 4, 0),
                    (8, 0, 2, 0),
                    (9, 0, 0, 0),
                    (9, 1, 1, 1),
                    (10, 0, 7, 0),
                    (10, 1, 8, 0),
                    (11, 0, 9, 0),
                ],
            )
        }
        // libs/pd/dbtorms.pd
        "dbtorms" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    m("10"),
                    o("pow", &[]),
                    o("-", &[100.0]),
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    os("t", &["f", "f"]),
                    o(">", &[0.0]),
                    o("min", &[485.0]),
                    m("0"),
                    o(HV_IF, &[0.0]),
                    o("/", &[20.0]),
                    os("t", &["a", "a"]),
                ],
                &[
                    (0, 0, 1, 0),
                    (1, 0, 4, 0),
                    (2, 0, 10, 0),
                    (3, 0, 5, 0),
                    (5, 0, 9, 0),
                    (5, 1, 6, 0),
                    (6, 0, 9, 1),
                    (7, 0, 2, 0),
                    (8, 0, 4, 0),
                    (9, 0, 8, 0),
                    (9, 1, 7, 0),
                    (10, 0, 11, 0),
                    (11, 0, 0, 0),
                    (11, 1, 1, 1),
                ],
            )
        }
        // libs/pd/powtodb.pd (`pd @hv_obj __log10` = HLangUnop `__log10`)
        "powtodb" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    os("t", &["f", "f"]),
                    m("0"),
                    o("+", &[100.0]),
                    o("max", &[0.0]),
                    o(">", &[0.0]),
                    o("*", &[10.0]),
                    o(HV_IF, &[0.0]),
                    o("@hv_obj log10", &[]),
                ],
                &[
                    (0, 0, 2, 0),
                    (2, 0, 8, 0),
                    (2, 1, 6, 0),
                    (3, 0, 1, 0),
                    (4, 0, 5, 0),
                    (5, 0, 1, 0),
                    (6, 0, 8, 1),
                    (7, 0, 4, 0),
                    (8, 0, 3, 0),
                    (8, 1, 9, 0),
                    (9, 0, 7, 0),
                ],
            )
        }
        // libs/pd/rmstodb.pd
        "rmstodb" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    os("t", &["f", "f"]),
                    m("0"),
                    o("*", &[20.0]),
                    o("+", &[100.0]),
                    o("max", &[0.0]),
                    o(">", &[0.0]),
                    o(HV_IF, &[0.0]),
                    o("@hv_obj log10", &[]),
                ],
                &[
                    (0, 0, 2, 0),
                    (2, 0, 8, 0),
                    (2, 1, 7, 0),
                    (3, 0, 1, 0),
                    (4, 0, 5, 0),
                    (5, 0, 6, 0),
                    (6, 0, 1, 0),
                    (7, 0, 8, 1),
                    (8, 0, 3, 0),
                    (8, 1, 9, 0),
                    (9, 0, 4, 0),
                ],
            )
        }
        // PdSelectObject.to_hv / PdRouteObject.to_hv: inlet -> __switchcase; case i ->
        // `__cast_b` (select) or `slice 1 -1` (both slice outlets, route) -> outlet i;
        // the default outlet N -> outlet N; an unconnected right inlet (hvcc: "The
        // right inlet of select/route is not supported. It will not do anything.").
        "sel" | "select" | "route" => {
            if n.args.is_empty() {
                return Err(cerr(
                    n,
                    &format!(
                        "`{}` needs at least one argument (hvcc: \"At least one argument is \
                         required.\")",
                        n.name
                    ),
                ));
            }
            let mut seen = HashSet::new();
            for a in &n.args {
                if !seen.insert(case_hash(n, a)?) {
                    return Err(cerr(
                        n,
                        &format!(
                            "`{}` has two cases with the same hash (hvcc: \"All arguments ... must \
                             be unique\", or a duplicate C `case` label)",
                            n.name
                        ),
                    ));
                }
            }
            let route = n.name == "route";
            let k = n.args.len();
            let mut objs = vec![
                TObj::Inlet(0),
                TObj::Inlet(1),
                TObj::Obj(HV_SWITCH.to_string(), n.args.clone()),
                TObj::Outlet(k),
            ];
            if route {
                // the switchcase knows it is a route (the `float` special case)
                objs[2] = TObj::Obj(format!("{} route", HV_SWITCH), n.args.clone());
            }
            let mut conns = vec![(0, 0, 2, 0), (2, k, 3, 0)];
            // hvcc warns ("The right inlet of select is not supported. It will not do
            // anything.") and the message goes nowhere: a sink stands for it.
            objs.push(o(HV_UNUSED_INLET, &[]));
            conns.push((1, 0, objs.len() - 1, 0));
            for i in 0..k {
                let x = objs.len();
                if route {
                    objs.push(o(HV_SLICE, &[1.0, -1.0]));
                } else {
                    objs.push(o(HV_CAST_B, &[]));
                }
                objs.push(TObj::Outlet(i));
                conns.push((2, i, x, 0));
                conns.push((x, 0, x + 1, 0));
                if route {
                    conns.push((x, 1, x + 1, 0));
                }
            }
            Tmpl { objs, conns }
        }
        // PdUnpackObject.to_hv: for i in reversed(range(N)): slice i 1 (inlet ->
        // slice_i, slice_i -> outlet i), so the inlet fans out to slice N-1 first.
        "unpack" => {
            if n.args.is_empty() {
                return Err(cerr(
                    n,
                    "`unpack` needs at least one argument (hvcc: \"Unpack requires at least one \
                     argument.\")",
                ));
            }
            let k = n.args.len();
            let mut objs = vec![TObj::Inlet(0)];
            let mut conns = Vec::new();
            for i in (0..k).rev() {
                let x = objs.len();
                objs.push(o(HV_SLICE, &[i as f64, 1.0]));
                objs.push(TObj::Outlet(i));
                conns.push((0, 0, x, 0));
                conns.push((x, 0, x + 1, 0));
            }
            Tmpl { objs, conns }
        }
        // PdPackObject: `__pack` with `values` (no args: [0.0, 0.0]; a number;
        // `f` / `float`, or `s` / `symbol` after the first, -> 0.0).
        "pack" => {
            let mut vals = Vec::new();
            if n.args.is_empty() {
                vals = vec![0.0, 0.0];
            }
            for (i, a) in n.args.iter().enumerate() {
                match a {
                    Arg::Num(v) if v.is_finite() => vals.push(*v),
                    Arg::Sym(s) if s == "f" || s == "float" => vals.push(0.0),
                    Arg::Sym(s) if i > 0 && (s == "s" || s == "symbol") => vals.push(0.0),
                    _ => {
                        return Err(cerr(
                            n,
                            &format!(
                                "`pack` argument {} is not supported (hvcc: \
                                 ERROR_PACK_FLOAT_ARGUMENTS)",
                                i + 1
                            ),
                        ))
                    }
                }
            }
            let k = vals.len();
            let mut objs: Vec<TObj> = (0..k).map(TObj::Inlet).collect();
            // Cycle 44: a slot declared `s` / `symbol` keeps that marker as its arg
            // (its value is still 0.0, `Sim::prim` reads `as_num` -> 0.0); only such
            // a slot may store a symbol (test_pack_symbol, cPack_onMessage inlet j>0).
            let pargs: Vec<Arg> = vals
                .iter()
                .enumerate()
                .map(|(i, v)| match n.args.get(i) {
                    Some(Arg::Sym(s)) if i > 0 && (s == "s" || s == "symbol") => {
                        Arg::Sym("s".to_string())
                    }
                    _ => Arg::Num(*v),
                })
                .collect();
            objs.push(TObj::Obj(HV_PACK.to_string(), pargs));
            objs.push(TObj::Outlet(0));
            let mut conns: Vec<(usize, usize, usize, usize)> =
                (0..k).map(|j| (j, 0, k, j)).collect();
            conns.push((k, 0, k + 1, 0));
            Tmpl { objs, conns }
        }
        // Cycle 44: libs/pd/list.pd = inlet(x55) -> `pd @hv_obj __list \$1` in 0,
        // inlet(x192) -> in 1; its outlets 0/1/2 -> outlet x55 / x123 / x192. Only
        // `\$1` (`@hv_arg \$1 type string append false`) reaches `__list`.
        "list" => {
            let ty = match n.args.as_slice() {
                [] => "append".to_string(),
                [Arg::Sym(s)] if LIST_TYPES.contains(&s.as_str()) => s.clone(),
                [Arg::Sym(s), _, ..] if LIST_TYPES.contains(&s.as_str()) => {
                    return Err(cerr(
                        n,
                        &format!(
                            "`list {}` with creation args after the sub-selector: hvcc's \
                             libs/pd/list.pd passes only `$1` to `__list` and drops the rest \
                             (Pd would use them), so it is not supported",
                            s
                        ),
                    ))
                }
                [a, ..] => {
                    let t = match a {
                        Arg::Sym(s) => s.clone(),
                        Arg::Num(v) => format!("{}", v),
                    };
                    return Err(cerr(
                        n,
                        &format!(
                            "`list {}`: hvcc's `__list` has no type `{}` (HvControlList.h \
                             hvListType: append prepend split store trim length), so it is not \
                             supported",
                            t, t
                        ),
                    ));
                }
            };
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    TObj::Inlet(1),
                    os(HV_LIST, &[ty.as_str()]),
                    TObj::Outlet(1),
                    TObj::Outlet(2),
                    TObj::Skip,
                ],
                &[
                    (0, 0, 3, 0),
                    (2, 0, 3, 1),
                    (3, 0, 1, 0),
                    (3, 1, 4, 0),
                    (3, 2, 5, 0),
                ],
            )
        }
        // Cycle 44: libs/pd/until.pd, object for object (file indices 0..18) and
        // connection for connection (file order). Inlets by x: obj 0 (x39) = 0,
        // obj 10 (x170) = 1; one outlet (obj 6).
        "until" => {
            abs_args(n, &[])?;
            tmpl(
                vec![
                    TObj::Inlet(0),              // 0 inlet
                    os("t", &["f", "f"]),        // 1
                    o("spigot", &[0.0]),         // 2
                    o("<", &[]),                 // 3
                    o("f", &[]),                 // 4
                    o("+", &[1.0]),              // 5
                    TObj::Outlet(0),             // 6 outlet
                    o("moses", &[1.0]),          // 7
                    o("int", &[]),               // 8
                    os("t", &["f", "b"]),        // 9
                    TObj::Inlet(1),              // 10 inlet
                    m("0"),                      // 11
                    os("t", &["f", "b"]),        // 12
                    m("1"),                      // 13
                    o("spigot", &[1.0]),         // 14
                    m("input needs to be >= 1"), // 15
                    TObj::ObjBody(
                        "print".to_string(),
                        vec!["(heavy)".into(), "until".into(), "error".into()],
                    ), // 16
                    o("f", &[0.0]),              // 17
                    os("t", &["b", "f"]),        // 18
                ],
                &[
                    (0, 0, 12, 0),
                    (1, 0, 2, 0),
                    (1, 1, 3, 0),
                    (2, 0, 9, 0),
                    (3, 0, 2, 1),
                    (4, 0, 1, 0),
                    (5, 0, 4, 0),
                    (7, 0, 15, 0),
                    (7, 1, 18, 0),
                    (8, 0, 7, 0),
                    (9, 0, 14, 0),
                    (9, 1, 6, 0),
                    (10, 0, 11, 0),
                    (11, 0, 14, 1),
                    (12, 0, 8, 0),
                    (12, 1, 13, 0),
                    (13, 0, 14, 1),
                    (14, 0, 5, 0),
                    (15, 0, 16, 0),
                    (17, 0, 4, 0),
                    (18, 0, 17, 0),
                    (18, 1, 3, 1),
                ],
            )
        }
        // libs/pd/bng.pd: inlet -> `@hv_obj __cast_b` -> outlet (an input-less bng
        // stays the inert cycle-35 source).
        "bng" if has_input => tmpl(
            vec![TObj::Inlet(0), o(HV_CAST_B, &[]), TObj::Outlet(0)],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        // Cycle 47: libs/pd/stripnote.pd, random.pd, makenote.pd, expanded from their
        // VERBATIM text (`lib_template`, as the cycle-46 queue path does): `\$k` takes
        // the creation arg, else the `@hv_arg` default.
        "stripnote" | "random" | "makenote" => {
            let (src, defaults) = static_lib(&n.name).expect("a static lib");
            abs_args(n, defaults)?;
            heavy_lang_names(lib_template(src, n)?)?
        }
        // Cycle 47: libs/pd/tgl.pd (`[f 1]` -> outlet, `[f 1]` -> `[== 0]` -> its cold
        // inlet). pd2hv passes the GUI record's args to tgl.pd, which has no `\$k`, so
        // they are dropped (the send / receive names are checked by the caller).
        "tgl" if has_input => {
            let mut bare = n.clone();
            bare.args.clear();
            heavy_lang_names(lib_template(LIB_TGL, &bare)?)?
        }
        // Cycle 50 (B19 step 13): libs/pd/tabread.pd ([P9]), transcribed with the file's object
        // indices: 0 inlet, 1 outlet, 2 `@hv_obj __tabread $1`, 3 `route set`, 4 text,
        // 5 `@hv_obj system`, 6 `max 0`, 7 `t f b`, 8 `symbol $1`, 9 `min 0`,
        // 10 msg `table $1 length`, 11 `- 1`. Objects 8 -> 10 -> 5 (symbol, the message, system)
        // are ONE length source here (`__tablen`, at 8): a bang from `t`'s right outlet always
        // makes them output `(float) hTable_getLength` of the CREATION-ARG table ($1) at the
        // message's timestamp ([C8]) and nothing else; 5 and 10 are skipped.
        "tabread" => {
            let t = Arg::Sym(table_ref(n).ok_or_else(|| cerr(n, "tabread: no table name"))?);
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Outlet(0),
                    TObj::Obj(HV_TABREAD.to_string(), vec![t.clone()]),
                    os("route", &["set"]),
                    TObj::Skip,
                    TObj::Skip,
                    o("max", &[0.0]),
                    os("t", &["f", "b"]),
                    TObj::Obj(HV_TABLEN.to_string(), vec![t]),
                    o("min", &[0.0]),
                    TObj::Skip,
                    o("-", &[1.0]),
                ],
                &[
                    (0, 0, 3, 0),
                    (2, 0, 1, 0),
                    (3, 0, 2, 1),
                    (3, 1, 7, 0),
                    (6, 0, 9, 0),
                    (7, 0, 6, 0),
                    (7, 1, 8, 0),
                    (8, 0, 11, 0),
                    (9, 0, 2, 0),
                    (11, 0, 9, 1),
                ],
            )
        }
        // Cycle 50: libs/pd/tabwrite.pd ([P10]): 0 inlet (x 12), 1 inlet (x 82), 2 outlet,
        // 3 `@hv_obj __tabwrite $1` (inlets by x: 142 -> 0, 206 -> 1, 257 -> 2), 4 `route set`,
        // 5 text. `__tabwrite` never sends (cTabwrite), so the outlet stays silent.
        "tabwrite" => {
            let t = Arg::Sym(table_ref(n).ok_or_else(|| cerr(n, "tabwrite: no table name"))?);
            tmpl(
                vec![
                    TObj::Inlet(0),
                    TObj::Inlet(1),
                    TObj::Outlet(0),
                    TObj::Obj(HV_TABWRITE.to_string(), vec![t]),
                    os("route", &["set"]),
                    TObj::Skip,
                ],
                &[
                    (0, 0, 4, 0),
                    (1, 0, 3, 1),
                    (3, 0, 2, 0),
                    (4, 0, 3, 2),
                    (4, 1, 3, 0),
                ],
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(t))
}

/// Cycle 47: the libs/pd abstractions the static / timed paths expand from their
/// verbatim text, with their `@hv_arg` defaults (the creation-arg check).
fn static_lib(name: &str) -> Option<(&'static str, &'static [f64])> {
    Some(match name {
        // no `@hv_arg`
        "stripnote" => (LIB_STRIPNOTE, &[]),
        // `@hv_arg \$1 range float 2 false`
        "random" => (LIB_RANDOM, &[2.0]),
        // `@hv_arg \$1 velocity float 0 false`, `@hv_arg \$2 duration float 0 false`
        "makenote" => (LIB_MAKENOTE, &[0.0, 0.0]),
        _ => return None,
    })
}

/// Cycle 47: a `pd @hv_obj <t>` sub-canvas names a HeavyLang object (hv2ir reduces
/// it to an IR object): `floor` -> `__floor` (HLangUnop), `slice` -> `__slice`
/// (HLangSlice), `random` -> `__random` (HLangRandom.reduce). IR names (`__...`)
/// are kept as they are.
fn heavy_lang_names(mut t: Tmpl) -> Result<Tmpl, String> {
    for ob in t.objs.iter_mut() {
        if let TObj::Obj(name, _) = ob {
            match name.as_str() {
                "@hv floor" => *name = HV_FLOOR.to_string(),
                "@hv slice" => *name = HV_SLICE.to_string(),
                "@hv random" => *name = HV_RANDOM.to_string(),
                _ => {}
            }
        }
    }
    Ok(t)
}

/// Cycle 47: a `tgl` record `tgl size init send receive label ...`: pd2hv reads the
/// send / receive names at args 2 / 3 (PdParser.py `arg_index` "tgl": (2, 3)) and
/// treats only the literal `empty` as "no name".
fn tgl_names_empty(n: &Node) -> bool {
    let name = |i: usize| matches!(n.args.get(i), Some(Arg::Sym(s)) if s == "empty");
    name(2) && name(3)
}

/// Cycle 47: a GUI object lowered through its libs/pd abstraction: a `bng` (cycle 43)
/// or a `tgl` (cycle 47) with an input and no send / receive name.
fn is_fed_gui_lib(n: &Node, has_input: bool) -> bool {
    n.kind == NodeKind::Object
        && has_input
        && match n.name.as_str() {
            "bng" => bng_names_empty(n),
            "tgl" => tgl_names_empty(n),
            _ => false,
        }
}

// ---------------------------------------------------------------------------------------------
// Cycle 51 (B19 step 14, D101): hvcc's GUI value objects, desugared the way pd2hv builds them
// (harness/evidence/gui-cycle51/hvcc_quotes.txt [G1]-[G12]).
// ---------------------------------------------------------------------------------------------

/// PdParser.py `arg_index` [G1]: (class, send arg index, receive arg index) of the IEM GUIs pd2hv
/// wires to a `send` / `receive` (`popmenu` is not lowered: its library body is not a `float`).
const GUI_NAME_ARGS: &[(&str, usize, usize)] = &[
    ("nbx", 6, 7),
    ("vsl", 6, 7),
    ("hsl", 6, 7),
    ("vradio", 4, 5),
    ("hradio", 4, 5),
    ("bng", 4, 5),
    ("tgl", 2, 3),
    ("knob", 5, 6),
];

/// The classes whose library body is `inlet -> float 0 -> outlet` (libs/pd/nbx.pd, hsl.pd,
/// vsl.pd, hradio.pd, vradio.pd, libs/else/knob.pd [G8] [G9]).
const GUI_FLOAT_LIBS: &[&str] = &["nbx", "hsl", "vsl", "hradio", "vradio", "knob"];

/// One GUI name as pd2hv reads it: the "no name" token (`empty` for an IEM GUI, `-` for a
/// floatatom) -> `Ok(None)`; a plain symbol -> `Ok(Some)`; anything pdlang does not prove (a
/// number, `$`, a backslash, a quote, a space, a missing atom) -> `Err(())`.
fn gui_name(a: Option<&str>, none: &str) -> Result<Option<String>, ()> {
    match a {
        Some(t) if t == none => Ok(None),
        Some(t) if plain_symbol(t) && t.parse::<f64>().is_err() => Ok(Some(t.to_string())),
        _ => Err(()),
    }
}

/// Cycle 56 (w1-cyclone): hvcc's handling of a MESSAGE into a cyclone bitwise abstraction
/// (`bitand~` `bitor~` `bitxor~` `bitnot~`, libs/cyclone/*.pd: `inlet~` -> `__bit_*~f` only). Its
/// generated C builds such a message and sends it nowhere (test-bit-and's `mode $1`,
/// `harness/evidence/cyclone-cycle56/hvcc_gen_C.txt`), so the edge is dropped. A message box or an
/// unnamed radio (`vradio` / `hradio`, every name `empty`) whose EVERY outgoing edge led only to
/// such dropped edges then has no effect at all and is removed with its incoming edges, repeatedly
/// (test-bit-and's `1` -> `vradio` -> `mode $1`). A patch without such an edge is returned unchanged.
pub fn drop_cyclone_bitwise_messages(patch: &Patch) -> Patch {
    let is_sig = |i: usize| patch.node(i).map(is_signal_obj).unwrap_or(false);
    let into_bitwise = |e: &Edge| {
        patch
            .node(e.dst_node)
            .map(|d| d.kind == NodeKind::Object && crate::slice0::is_cyclone_bitwise(&d.name))
            .unwrap_or(false)
            && !is_sig(e.src_node)
    };
    if !patch.edges.iter().any(into_bitwise) {
        return patch.clone();
    }
    let pure = |n: &Node| match (n.kind, n.name.as_str()) {
        (NodeKind::Placeholder, "msg") => true,
        (NodeKind::Object, "vradio" | "hradio") => n.args.iter().all(|a| match a {
            Arg::Sym(s) => s == "empty" || s.starts_with('#'),
            _ => true,
        }),
        _ => false,
    };
    let mut p = patch.clone();
    p.edges.retain(|e| !into_bitwise(e));
    // Nodes that lost an outgoing edge; a pure one left with none is removed (with its inputs).
    let mut lost: Vec<usize> = patch
        .edges
        .iter()
        .filter(|e| into_bitwise(e))
        .map(|e| e.src_node)
        .collect();
    while let Some(i) = lost.pop() {
        let Some(n) = p.node(i).cloned() else {
            continue;
        };
        if !pure(&n) || p.edges.iter().any(|e| e.src_node == i) {
            continue;
        }
        lost.extend(
            p.edges
                .iter()
                .filter(|e| e.dst_node == i)
                .map(|e| e.src_node),
        );
        p.edges.retain(|e| e.dst_node != i);
        p.nodes.retain(|x| x.index != i);
    }
    p
}

/// Cycle 57 (w1-cyclone2, B65 a): pd2hv's `PdBinopObject.validate_configuration` ([P2],
/// `harness/evidence/cyclone2-cycle57/hvcc_quotes.txt`) for the cyclone COMPARISON binops
/// (`>~` `greaterthan~` ... `notequals~`): an inlet fed ONLY by control connections gets an
/// inserted `var 0` (= `sig~ 0`), every control connection into that inlet re-pointed at its
/// inlet 0 and the var wired into the binop's inlet — the left inlet always, the right inlet
/// only when the binop has no creation arg (with an arg it is the `k` of the `_k` form). The new
/// `sig~` takes the next free node index (pd2hv `add_object` appends it) and its binop's nesting.
/// An inlet with NO connection is left alone (pdlang still refuses it), as is every vanilla
/// binop (`*~` ...: not this task's scope). A patch without such an inlet is returned unchanged.
pub fn insert_cyclone_cmp_vars(patch: &Patch) -> Patch {
    // A `snapshot~` / `threshold~` / `env~` outlet is a CONTROL outlet (`-->` in pd2hv).
    let sig_src = |i: usize| {
        patch
            .node(i)
            .map(|n| {
                is_signal_obj(n) && !matches!(n.name.as_str(), "snapshot~" | "threshold~" | "env~")
            })
            .unwrap_or(false)
    };
    let mut todo: Vec<(usize, usize)> = Vec::new();
    for n in &patch.nodes {
        if n.kind != NodeKind::Object || !crate::slice0::is_cyclone_comparison(&n.name) {
            continue;
        }
        for inlet in 0..2 {
            if inlet == 1 && !n.args.is_empty() {
                continue;
            }
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
                .collect();
            if !ins.is_empty() && ins.iter().all(|e| !sig_src(e.src_node)) {
                todo.push((n.index, inlet));
            }
        }
    }
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let first = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    for (next, (binop, inlet)) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: next,
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        for e in p.edges.iter_mut() {
            if e.dst_node == binop && e.dst_inlet == inlet {
                e.dst_node = next;
                e.dst_inlet = 0;
            }
        }
        p.edges.push(Edge {
            src_node: next,
            src_outlet: 0,
            dst_node: binop,
            dst_inlet: inlet,
        });
        if let Some(m) = patch.nesting.get(&binop).cloned() {
            p.nesting.insert(next, m);
        }
    }
    p
}

/// Cycle 59 (B67 / B65 e): the VANILLA signal binops pd2hv's `PdBinopObject` covers (quotes
/// paramsig-cycle59 [P1]: `+~ -~ *~ /~ max~ min~ pow~`; the cyclone comparisons keep cycle 57's
/// [`insert_cyclone_cmp_vars`]).
pub const VANILLA_SIG_BINOPS: [&str; 7] = ["+~", "-~", "*~", "/~", "max~", "min~", "pow~"];

/// Cycle 59 (B67 = B60 step 4, B65 e): pd2hv's control -> signal conversion at a VANILLA signal binop's
/// inlet, BEFORE the control layer and the signal walk see the patch (quotes paramsig-cycle59 [P1] [P2]
/// [V1] [V2]):
/// * LEFT inlet fed ONLY by control connections -> a `var 0` (pdlang's message-driven `sig~ 0`, the same
///   heavy `var` [P3]) whose signal outlet feeds the left inlet;
/// * RIGHT inlet of a binop WITHOUT a creation arg, fed only by control -> the same `var 0`;
/// * RIGHT inlet of a binop WITH a numeric creation arg, fed only by control (hv2ir's `fc` [V2]:
///   `__var~f` k = the arg + `__varread~f` into inlet 1 of the two-signal op) -> a `sig~ <arg>` into the
///   right inlet and the arg removed from the binop (it becomes the two-signal `ff` op) — only when the
///   left inlet carries a signal (else the shape is left as it was);
/// * the re-pointed control connections are APPENDED to the edge list (pd2hv appends the new connection
///   and removes the old one, [P2]): that is the order hvcc's receivers fan out in (hvcc_gen_C.txt:
///   HeavyTest's `r Osc1` calls `s Send1` before the var).
///
/// An inlet with a mixed signal + control feed, an unconnected inlet, a non-numeric arg: unchanged (their
/// earlier diagnostics stand). A patch with no such inlet is returned unchanged (byte-identical).
pub fn insert_binop_vars(patch: &Patch) -> Patch {
    let sig_src = |i: usize| {
        patch
            .node(i)
            .map(|n| {
                is_signal_obj(n) && !matches!(n.name.as_str(), "snapshot~" | "threshold~" | "env~")
            })
            .unwrap_or(false)
    };
    // (binop node, inlet, the var's init value, clear the binop's arg)
    let mut todo: Vec<(usize, usize, f64, bool)> = Vec::new();
    // pd2hv's k of an arg-less binop is 0.0 ([P1] lines 126-133): an arg-less `+~` / `-~` with NOTHING
    // on its right inlet is hv2ir's `f_` identity (k = 0, [V2] lines 101-126: one left connection
    // passes through, several become `__add~f(c0, rest)`), i.e. exactly `+~ 0` / `-~ 0`.
    let mut zero_k: Vec<usize> = Vec::new();
    for n in &patch.nodes {
        if n.kind != NodeKind::Object || !VANILLA_SIG_BINOPS.contains(&n.name.as_str()) {
            continue;
        }
        let ins = |inlet: usize| -> Vec<&Edge> {
            patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
                .collect()
        };
        let ctl_only = |es: &[&Edge]| !es.is_empty() && es.iter().all(|e| !sig_src(e.src_node));
        let left = ins(0);
        let left_ctl = ctl_only(&left);
        if left_ctl {
            todo.push((n.index, 0, 0.0, false));
        }
        let right = ins(1);
        if right.is_empty()
            && n.args.is_empty()
            && matches!(n.name.as_str(), "+~" | "-~")
            && !left.is_empty()
            && (left_ctl || left.iter().all(|e| sig_src(e.src_node)))
        {
            zero_k.push(n.index);
        }
        if ctl_only(&right) {
            if n.args.is_empty() {
                todo.push((n.index, 1, 0.0, false));
            } else if n.args.len() == 1 {
                let left_sig =
                    left_ctl || (!left.is_empty() && left.iter().all(|e| sig_src(e.src_node)));
                if let (Some(k), true) = (n.args[0].as_num(), left_sig) {
                    todo.push((n.index, 1, k, true));
                }
            }
        }
    }
    if todo.is_empty() && zero_k.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    for b in &zero_k {
        if let Some(n) = p.nodes.iter_mut().find(|n| n.index == *b) {
            n.args = vec![Arg::Num(0.0)];
        }
    }
    let first = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    for (next, (binop, inlet, k, clear)) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: next,
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(k)],
            body: Vec::new(),
        });
        if clear {
            if let Some(b) = p.nodes.iter_mut().find(|n| n.index == binop) {
                b.args.clear();
            }
        }
        // [P2]: the var -> inlet connection first, then every re-pointed control connection, all
        // appended (in the inlet's connection order); the old ones removed.
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == binop && e.dst_inlet == inlet)
            .cloned()
            .collect();
        p.edges
            .retain(|e| !(e.dst_node == binop && e.dst_inlet == inlet));
        p.edges.push(Edge {
            src_node: next,
            src_outlet: 0,
            dst_node: binop,
            dst_inlet: inlet,
        });
        for e in moved {
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: next,
                dst_inlet: 0,
            });
        }
        if let Some(m) = patch.nesting.get(&binop).cloned() {
            p.nesting.insert(next, m);
        }
    }
    p
}

/// Cycle 51: hvcc's GUI value objects, as pd2hv builds them, BEFORE the control layer sees the
/// patch. A GUI whose hvcc reading is proven is rewritten; every other GUI is left exactly as it
/// was, so its pre-cycle-51 refusal fires unchanged (B26).
/// * `floatatom` ([G2]: libs/pd/floatatom.pd `inlet -> f $1 -> outlet`; hvcc's generated C
///   initialises that `__var` to 0.0, measured in gui-cycle51/hvcc_gen_C.txt) -> `f` (init 0).
/// * `nbx` `hsl` `vsl` `hradio` `vradio` `knob` ([G8] [G9]: `inlet -> float 0 -> outlet`; no
///   limits, no init flag, no clamping) -> `float 0`.
/// * `bng` / `tgl` keep their cycle-43 / cycle-47 library expansions; only their names are
///   cleared here (the names become the `send` / `receive` below).
/// * a send name -> a NEW `send NAME` fed from the GUI's outlet 0, a receive name -> a NEW
///   `receive NAME` into its inlet 0 (`__create_send_recv` [G4]: added after every `#X connect`
///   of the canvas, all sends first, then all receives, each in object order). `empty` / `-` =
///   no name; a symbolatom's names are IGNORED by pd2hv ([G2]).
/// * a GUI that is fed (an edge or a receive name) but has no outgoing connection and no send
///   name is inert (its value is never read), and an unconnected `symbolatom` is inert ([G15]:
///   `symbol $1` = `symbol symbolatom`, a var nothing reads) -> a comment. A fully unconnected
///   floatatom / IEM GUI is not inert: it becomes its library body (`f` / `float 0`).
///
/// Not proven, so left as it was: a name that is a number or holds `$` / `\` / `"` / a space; a
/// record too short for pd2hv's index (an IndexError in hvcc); a connection to an inlet / from
/// an outlet other than 0; send name == receive name; a receive name with no in-patch sender
/// whose GUI has no outgoing connection or whose output can reach a signal object (cycle 52,
/// D102: otherwise it is kept, and its generated `receive` never fires) or with a second receiver (the receiver order of the
/// generated receives is not modelled); a GUI with a send name whose outlet also feeds a message box with `;` / `,` parts
/// (pd2hv adds remote sends before the GUI sends, augment_remote after).
pub fn desugar_gui(patch: &Patch) -> Patch {
    struct Cand {
        idx: usize,
        send: Option<String>,
        recv: Option<String>,
        inert: bool,
    }
    let has_in = |i: usize| patch.edges.iter().any(|e| e.dst_node == i);
    let has_out = |i: usize| patch.edges.iter().any(|e| e.src_node == i);
    let mut cands: Vec<Cand> = Vec::new();
    for n in &patch.nodes {
        let names = match (n.kind, n.name.as_str()) {
            (NodeKind::Object, c) => match GUI_NAME_ARGS.iter().find(|(k, _, _)| *k == c) {
                Some((_, si, ri)) => {
                    let arg = |i: usize| match n.args.get(i) {
                        Some(Arg::Sym(s)) => Some(s.as_str()),
                        _ => None,
                    };
                    match (gui_name(arg(*si), "empty"), gui_name(arg(*ri), "empty")) {
                        (Ok(s), Ok(r)) => (s, r),
                        _ => continue,
                    }
                }
                None => continue,
            },
            // [G2]: obj_args = the record from `floatatom` on, so receive = obj_args[8] =
            // body[5], send = obj_args[9] = body[6] (body = the atoms after x y).
            (NodeKind::Placeholder, "floatatom") => {
                let tok = |i: usize| n.body.get(i).map(|s| s.as_str());
                match (gui_name(tok(6), "-"), gui_name(tok(5), "-")) {
                    (Ok(s), Ok(r)) => (s, r),
                    _ => continue,
                }
            }
            (NodeKind::Placeholder, "symbolatom") => {
                if !has_in(n.index) && !has_out(n.index) {
                    cands.push(Cand {
                        idx: n.index,
                        send: None,
                        recv: None,
                        inert: true,
                    });
                }
                continue;
            }
            _ => continue,
        };
        let (send, recv) = names;
        // An unnamed `bng` / `tgl` is not touched at all: its cycle-43 / cycle-47 path is kept
        // exactly (B26; every already-passing vector holding one keeps its bytes).
        if matches!(n.name.as_str(), "bng" | "tgl") && send.is_none() && recv.is_none() {
            continue;
        }
        let ports_ok = patch.edges.iter().all(|e| {
            (e.dst_node != n.index || e.dst_inlet == 0)
                && (e.src_node != n.index || e.src_outlet == 0)
        });
        if !ports_ok || (send.is_some() && send == recv) {
            continue;
        }
        if send.is_some()
            && patch.edges.iter().any(|e| {
                e.src_node == n.index && patch.node(e.dst_node).map(is_seq_msg).unwrap_or(false)
            })
        {
            continue;
        }
        // Inert: FED (an edge or a receive name) but its value never leaves (no outgoing
        // connection, no send name). A fully unconnected GUI is NOT inert: it becomes its lowered
        // library body like any other box (B50: never dropped silently).
        let inert = send.is_none() && !has_out(n.index) && (has_in(n.index) || recv.is_some());
        cands.push(Cand {
            idx: n.index,
            send,
            recv,
            inert,
        });
    }
    // A receive name needs an in-patch sender (an `s` / `send` with an input, or another lowered
    // GUI's send name) and no other receiver; drop candidates until that holds (fixpoint).
    let plain_senders: HashSet<String> = patch
        .nodes
        .iter()
        .filter(|n| is_send_obj(n) && has_in(n.index))
        .filter_map(|n| bus_name(n).ok())
        .collect();
    let plain_recv: Vec<String> = patch
        .nodes
        .iter()
        .filter(|n| is_recv_obj(n))
        .filter_map(|n| bus_name(n).ok())
        .collect();
    loop {
        let senders: HashSet<String> = plain_senders
            .iter()
            .cloned()
            .chain(cands.iter().filter_map(|c| c.send.clone()))
            .collect();
        let all_recv: Vec<Option<String>> = cands.iter().map(|c| c.recv.clone()).collect();
        let before = cands.len();
        cands.retain(|c| match &c.recv {
            None => true,
            Some(r) => {
                // Cycle 52 (D102): a receive name with no in-patch sender is kept too when the
                // GUI has an outgoing connection and its output cannot reach a signal object:
                // its generated `receive` is then a host-less receive the control layer lowers
                // as never firing (with a warning). An unconnected GUI keeps its refusal (B26).
                (senders.contains(r) || (has_out(c.idx) && !raw_reaches_signal(patch, c.idx)))
                    && !plain_recv.contains(r)
                    && all_recv.iter().filter(|x| x.as_ref() == Some(r)).count() == 1
            }
        });
        if cands.len() == before {
            break;
        }
    }
    if cands.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let mut sends: Vec<(usize, String)> = Vec::new();
    let mut recvs: Vec<(usize, String)> = Vec::new();
    for c in &cands {
        let n = p
            .nodes
            .iter_mut()
            .find(|n| n.index == c.idx)
            .expect("candidate node");
        if c.inert {
            n.kind = NodeKind::Placeholder;
            n.name = "text".to_string();
            n.args.clear();
            n.body.clear();
            p.edges.retain(|e| e.dst_node != c.idx);
            continue;
        }
        match n.name.as_str() {
            "bng" | "tgl" => {
                let (_, si, ri) = *GUI_NAME_ARGS
                    .iter()
                    .find(|(k, _, _)| *k == n.name)
                    .expect("gui class");
                n.args[si] = Arg::Sym("empty".to_string());
                n.args[ri] = Arg::Sym("empty".to_string());
            }
            "floatatom" => {
                n.kind = NodeKind::Object;
                n.name = "f".to_string();
                n.args.clear();
                n.body.clear();
            }
            k if GUI_FLOAT_LIBS.contains(&k) => {
                n.name = "float".to_string();
                n.args = vec![Arg::Num(0.0)];
                n.body.clear();
            }
            _ => unreachable!("gui class"),
        }
        if let Some(s) = &c.send {
            sends.push((c.idx, s.clone()));
        }
        if let Some(r) = &c.recv {
            recvs.push((c.idx, r.clone()));
        }
    }
    // Cycle 52: each generated box records its GUI (class, node) in `body` (read only by the
    // D102 warning, which names the GUI the user wrote).
    let gui_class: HashMap<usize, String> = cands
        .iter()
        .filter_map(|c| patch.node(c.idx).map(|n| (c.idx, n.name.clone())))
        .collect();
    let mut add = |p: &mut Patch, gui: usize, class: &str, name: String, out: bool| {
        p.nodes.push(Node {
            index: next,
            kind: NodeKind::Object,
            name: class.to_string(),
            args: vec![Arg::Sym(name)],
            body: vec![
                GUI_GEN_TAG.to_string(),
                gui_class.get(&gui).cloned().unwrap_or_default(),
                gui.to_string(),
            ],
        });
        let (src, dst) = if out { (gui, next) } else { (next, gui) };
        p.edges.push(Edge {
            src_node: src,
            src_outlet: 0,
            dst_node: dst,
            dst_inlet: 0,
        });
        if let Some(m) = patch.nesting.get(&gui).cloned() {
            p.nesting.insert(next, m);
        }
        next += 1;
    };
    for (gui, name) in sends {
        add(&mut p, gui, "send", name, true);
    }
    for (gui, name) in recvs {
        add(&mut p, gui, "receive", name, false);
    }
    p
}

/// Splice the expansions of every value object (and `bng` with an input) into
/// `patch`, repeatedly (an expansion may contain `f`, `int`, `route`).
/// Returns the expanded patch and, per synthetic node, the user's node it came
/// from. `skip`: value nodes left in place (their refusal fires later).
fn expand_values(patch: &Patch, skip: &HashSet<usize>) -> Result<(Patch, SynOrigin), String> {
    let mut p = patch.clone();
    let mut origin: HashMap<usize, (usize, String)> = HashMap::new();
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let mut rounds = 0;
    loop {
        let pick = p.nodes.iter().find_map(|n| {
            if skip.contains(&n.index) || n.kind != NodeKind::Object {
                return None;
            }
            let has_input = p.edges.iter().any(|e| e.dst_node == n.index);
            if n.name == "bng" && !(has_input && bng_names_empty(n)) {
                return None;
            }
            if n.name == "tgl" {
                // Cycle 47: libs/pd/tgl.pd, like a fed bng.
                return is_fed_gui_lib(n, has_input).then(|| (n.clone(), has_input));
            }
            if !(is_value_obj(n) || is_table_obj(n) || n.name == "bng") {
                return None;
            }
            Some((n.clone(), has_input))
        });
        let (x, has_input) = match pick {
            Some(v) => v,
            None => return Ok((p, origin)),
        };
        rounds += 1;
        if rounds > 10_000 {
            return Err(cerr(&x, "value-object expansion does not terminate"));
        }
        let t = expansion(&x, has_input)?.expect("value objects expand");
        let org = origin
            .get(&x.index)
            .cloned()
            .unwrap_or((x.index, x.name.clone()));
        let n_in = t.n_ports(true);
        let n_out = t.n_ports(false);
        for e in &p.edges {
            if e.src_node == x.index && e.dst_node == x.index {
                return Err(cerr(
                    &x,
                    &format!(
                        "is connected to its own inlet (outlet {} -> inlet {}): hvcc fails at \
                         generation on a control self-connection, so it is not supported",
                        e.src_outlet, e.dst_inlet
                    ),
                ));
            }
            if e.dst_node == x.index && e.dst_inlet >= n_in {
                return Err(cerr(&x, &format!("has no inlet {} in hvcc", e.dst_inlet)));
            }
            if e.src_node == x.index && e.src_outlet >= n_out {
                return Err(cerr(&x, &format!("has no outlet {} in hvcc", e.src_outlet)));
            }
        }
        // New nodes.
        let mut map: HashMap<usize, usize> = HashMap::new();
        let mut inlet_obj: HashMap<usize, usize> = HashMap::new();
        let mut outlet_obj: HashMap<usize, usize> = HashMap::new();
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
                    index: next,
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: args.clone(),
                    body: Vec::new(),
                },
                TObj::ObjBody(name, toks) => Node {
                    index: next,
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: toks.iter().map(|t| Arg::Sym(t.clone())).collect(),
                    body: toks.clone(),
                },
                TObj::Msg(body) => Node {
                    index: next,
                    kind: NodeKind::Placeholder,
                    name: "msg".to_string(),
                    args: Vec::new(),
                    body: body.clone(),
                },
            };
            map.insert(ti, next);
            origin.insert(next, org.clone());
            p.nodes.push(node);
            next += 1;
        }
        let outer_out = |j: usize| -> Vec<(usize, usize)> {
            p.edges
                .iter()
                .filter(|e| e.src_node == x.index && e.src_outlet == j)
                .map(|e| (e.dst_node, e.dst_inlet))
                .collect()
        };
        // The targets of a template connection's destination (an outlet resolves
        // to that outlet's outer connections, in order).
        let resolve = |b: usize, bi: usize| -> Vec<(usize, usize)> {
            match outlet_obj.get(&b) {
                Some(j) => outer_out(*j),
                None => vec![(map[&b], bi)],
            }
        };
        let mut edges = Vec::new();
        for e in &p.edges {
            if e.src_node == x.index {
                continue;
            }
            if e.dst_node == x.index {
                if let Some(ti) = inlet_obj.get(&e.dst_inlet) {
                    for (a, _ao, b, bi) in &t.conns {
                        if a == ti {
                            for (d, di) in resolve(*b, *bi) {
                                edges.push(Edge {
                                    src_node: e.src_node,
                                    src_outlet: e.src_outlet,
                                    dst_node: d,
                                    dst_inlet: di,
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
                        src_node: sa,
                        src_outlet: *ao,
                        dst_node: d,
                        dst_inlet: di,
                    });
                }
            }
        }
        p.edges = edges;
        p.nodes.retain(|n| n.index != x.index);
    }
}

/// Cycle 43: the value objects (and inputs-fed `bng`s) of `patch` whose output
/// is OBSERVED only through `print`: every node reachable from it (edges of any
/// outlet, control buses) is a control object, and a `print` is among them —
/// or the node has no input at all (inert; hvcc removes it). Every other value
/// object (one that can reach a signal object, or a fed one whose output reaches
/// no print) keeps its pre-cycle-43 refusal, text unchanged (B26): parity of a
/// value object driving a signal is not verified by any vector this cycle.
fn observable_values(patch: &Patch, defs: &[TableDef], sigctl: bool) -> HashSet<usize> {
    let mut bus: HashMap<String, Vec<usize>> = HashMap::new();
    for n in &patch.nodes {
        if is_recv_obj(n) {
            if let Ok(nm) = bus_name(n) {
                bus.entry(nm).or_default().push(n.index);
            }
        }
    }
    let succ = |i: usize| -> Vec<usize> {
        let mut v: Vec<usize> = patch
            .edges
            .iter()
            .filter(|e| e.src_node == i)
            .map(|e| e.dst_node)
            .collect();
        if let Some(n) = patch.node(i) {
            if is_send_obj(n) {
                if let Ok(nm) = bus_name(n) {
                    v.extend(bus.get(&nm).cloned().unwrap_or_default());
                }
            }
        }
        v
    };
    let mut ok = HashSet::new();
    for n in &patch.nodes {
        let fed = patch.edges.iter().any(|e| e.dst_node == n.index);
        // Cycle 50: a `tabread` / `tabwrite` of a declared table is a value object here; a
        // `tabwrite` is observed through its table (its outlet never sends: cTabwrite).
        let tab = is_table_obj(n) && table_resolves(n, defs);
        if !(is_value_obj(n)
            || tab
            || (n.kind == NodeKind::Object && n.name == "bng" && fed)
            || (n.name == "tgl" && is_fed_gui_lib(n, fed)))
        {
            continue;
        }
        if tab && n.name == "tabwrite" {
            ok.insert(n.index);
            continue;
        }
        let mut seen = HashSet::new();
        let mut stack = succ(n.index);
        let (mut sig, mut print) = (false, false);
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            if let Some(d) = patch.node(x) {
                if is_signal_obj(d)
                    && !(sigctl && (d.name == "sig~" || crate::pdparse::is_sigctl_class(&d.name)))
                {
                    sig = true;
                }
                if d.kind == NodeKind::Object && d.name == "print" {
                    print = true;
                }
                // Cycle 56: a message into a timed `sig~` ends there (its value cell, an
                // action); what follows `sig~` is the signal graph, read back only through a
                // `snapshot~` whose own control outlet is reached separately.
                if sigctl && d.kind == NodeKind::Object && d.name == "sig~" {
                    continue;
                }
            }
            stack.extend(succ(x));
        }
        if !sig && (print || !fed) {
            ok.insert(n.index);
        }
    }
    ok
}

/// Per synthetic node of the value-object expansion: the user's node (index, class).
type SynOrigin = HashMap<usize, (usize, String)>;

/// The diagnostic every cycle-43 primitive gives when reached from a `del` dispatch.
const VALUE_DEL_REFUSAL: &str = "a value / routing / conversion object (`f` `int` `change` \
     `moses` `sel` `route` `spigot` `swap` `pack` `unpack` `clip` `mtof` `ftom` `dbtopow` \
     `dbtorms` `powtodb` `rmstodb`, a fed `bng`) reached from a scheduled del bang is not \
     supported (only the loadbang instant folds it)";

/// Cycle 44: the diagnostic a `list` object gives when reached from a `del` dispatch.
const LIST_DEL_REFUSAL: &str = "a `list` object reached from a scheduled del bang is not \
     supported (only the loadbang instant folds hvcc's `__list`)";

/// A short reason for a control class outside the static schedule (section 5).
fn refused_reason(n: &Node) -> Option<&'static str> {
    let nm = n.name.as_str();
    if n.kind == NodeKind::Placeholder {
        return match nm {
            "floatatom" | "symbolatom" => Some("a GUI atom is runtime / host input"),
            "msg" | "text" | "restore" => None,
            _ => Some("not part of the static loadbang schedule"),
        };
    }
    Some(match nm {
        // Cycle 61 (B66): `adc~` left this list: it is a signal source (no control inlet or outlet in
        // hvcc, quotes adc-cycle61 [P3]), lowered by slice0 on the ctx ABI; the render ABI refuses it
        // there ("driven by `adc~`"), so a control patch containing one no longer fails here.
        "r" | "receive" | "inlet" | "notein" | "ctlin" | "bendin" | "pgmin" | "touchin" | "key"
        | "keyup" | "hslider" | "vslider" | "hsl" | "vsl" | "nbx" | "tgl" | "toggle" | "hradio"
        | "vradio" | "hdl" | "vdl" | "knob" => {
            "runtime / host input is outside the static loadbang schedule"
        }
        "env~" | "snapshot~" | "threshold~" | "bang~" | "sig2float~" => {
            "control that reads a signal is outside the static loadbang schedule"
        }
        "outlet" | "noteout" | "ctlout" => "control output is outside the static loadbang schedule",
        "table" | "tabwrite~" | "tabread" | "tabwrite" | "tabread~" | "tabread4~" | "tabosc4~"
        | "array" => "tables are outside the static loadbang schedule",
        "metro" | "pipe" | "timer" | "realtime" | "cputime" => {
            "a periodic / runtime-timed control object is outside the static loadbang schedule"
        }
        // Cycle 42: the control binops / unops (`max min mod pow == != > < >= <= && ||
        // abs sqrt exp log wrap` ...) are lowered (binop_of / unop_of) and left
        // this list; every remaining class keeps this exact text (B26).
        "f" | "float" | "i" | "int" | "sel" | "select" | "route" | "spigot" | "pack" | "unpack"
        | "random" | "moses" | "change" | "swap" | "list" | "value" | "v" | "line" | "vline~"
        | "clip" | "mtof" | "ftom" | "dbtorms" | "rmstodb" | "samplerate~" | "until"
        | "makefilename" | "unpack~" => {
            "value computation is not modelled by the static loadbang schedule"
        }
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

/// `while (p < 0) p += 1; while (p > 1) p -= 1;` in float, then
/// `(hv_uint32_t)(p * 2^32)` (HvSignalPhasor.c:102-115). `None` where C is UB
/// or never terminates (non-finite, or p == 1.0 -> 2^32 out of range).
pub fn phasor_phase_bits(p: f32) -> Option<u32> {
    if !p.is_finite() {
        return None;
    }
    let mut p = p;
    while p < 0.0 {
        p += 1.0;
    }
    while p > 1.0 {
        p -= 1.0;
    }
    let u = p as f64 * 4294967296.0;
    if !(0.0..4294967296.0).contains(&u) {
        return None;
    }
    Some(u as u32)
}

fn cerr(n: &Node, what: &str) -> String {
    format!(
        "control: `{}` (node {}): {}",
        if n.name.is_empty() {
            "(empty)"
        } else {
            &n.name
        },
        n.index,
        what
    )
}

/// A symbol token pdlang passes through verbatim (cycle 39): no backslash
/// escape, no `$`, no quote, and printable ASCII only — so hvcc's
/// `msg_setSymbol(m, i, "<token>")` C literal and pdlang's rodata string agree.
fn plain_symbol(t: &str) -> bool {
    !t.is_empty()
        && t.bytes()
            .all(|b| (0x21..0x7f).contains(&b) && b != b'\\' && b != b'$' && b != b'"')
}

/// hvcc's `print` label (cycle 39): the RAW first argument token
/// (`libs/pd/print.pd` `@hv_arg \$1 label string print false`; measured: `print 012`
/// -> `012`, `print 1.50` -> `1.50`, `print x y` -> `x`), default `print`.
pub fn print_label(n: &Node) -> Result<String, String> {
    match n.body.first() {
        None => Ok("print".to_string()),
        Some(t) if plain_symbol(t) => Ok(t.clone()),
        Some(t) if c_literal_label(t).is_some() => Ok(c_literal_label(t).expect("checked")),
        Some(t) => Err(cerr(
            n,
            &format!(
                "print label `{}` (a `$`, backslash or quote in the label) is not supported",
                t
            ),
        )),
    }
}

/// Cycle 48 (B51): hvcc writes the label token into a C string literal
/// (`ControlPrint.get_C_onMessage`: `cPrint_onMessage(_c, m, "<label>")`) after its
/// `split_line` turned each `\ ` into a space, so what it PRINTS is the C reading of
/// the token. Measured (harness/evidence/ctlstrict-cycle48/logs/labels_hvcc.log):
/// `a\ b` -> `a b`, `a\ \ b` -> `a  b`, `\ ab` -> ` ab`, `a\\b` -> `a\b`; `a"b`, `a\,b`,
/// `a\;b` do not compile (hvcc's C build fails); `a\$1` -> `a0` and `a\$0` -> `a1001`
/// are hvcc's `$` resolution (front-end, B-OP3 S6). Lowered here: printable ASCII and
/// spaces with every backslash part of a `\\` pair (printed as one `\`), not at the end
/// (a token ending in `\\` was split differently by hvcc's `(?<!\\) ` rule), no `$`,
/// no quote. Everything else keeps the refusal.
fn c_literal_label(t: &str) -> Option<String> {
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

/// Parse a message-box body (the raw tokens after `#X msg x y`). Symbols other
/// than `stop` are refused, exactly as before cycle 39.
pub fn parse_msg_body(n: &Node) -> Result<Vec<BoxAtom>, String> {
    parse_msg_body_opts(n, false)
}

/// `parse_msg_body`, with `allow_sym` (cycle 39): accept any other plain symbol
/// token (`symbol`, `dog`) and a naked `$` as [`MAtom::Sym`] — for a message box
/// whose every path reaches a `print` (hvcc: `msg_setSymbol(m, i, "<token>")`).
/// Tokens with a backslash or an embedded `$` (other than `$N` / `\$N`) keep their
/// refusal.
pub fn parse_msg_body_opts(n: &Node, allow_sym: bool) -> Result<Vec<BoxAtom>, String> {
    parse_msg_tokens(n, &n.body, allow_sym)
}

/// The atoms of one message (part): the cycle-35 / 39 token rules.
fn parse_msg_tokens(n: &Node, toks: &[String], allow_sym: bool) -> Result<Vec<BoxAtom>, String> {
    let mut out = Vec::new();
    for t in toks {
        if t.contains(',') || t.contains(';') {
            return Err(cerr(
                n,
                "message boxes with `,` or `;` are not supported by the static schedule",
            ));
        }
        if let Ok(v) = t.parse::<f64>() {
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
                            return Err(cerr(
                                n,
                                &format!(
                                    "message atom `{}` ($0 / non-numeric $) is not supported",
                                    t
                                ),
                            ))
                        }
                    }
                } else if allow_sym && plain_symbol(t) {
                    out.push(BoxAtom::Lit(MAtom::Sym(t.clone())));
                } else {
                    return Err(cerr(
                        n,
                        &format!(
                            "symbol atom `{}`: symbols other than `stop` are not supported by the \
                             static schedule",
                            t
                        ),
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// Cycle 41: does this message box use hvcc's `,` sequencing or `;` remote
/// sends (a body token containing `,` or `;` — Pd writes them as `\,` / `\;`)?
pub fn is_seq_msg(n: &Node) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body.iter().any(|t| t.contains(',') || t.contains(';'))
}

/// Cycle 41: hvcc's message-box split, op for op from
/// `interpreters/pd2hv/PdMessageObject.py:__init__`:
/// `semi_split = obj_args[0].replace(r"\$", "$").split(r"\;")`, empty strings
/// removed; `local = [li.strip().split() for li in semi_split[0].split(r"\,") if
/// len(li.strip()) > 0]`; every later `\;` part is a remote message
/// `{receiver: l_split[0], message: l_split[1:]}`. (`obj_args[0]` is the record's
/// tokens joined by one space, `PdParser.py` `" ".join(line[4:])`.)
#[derive(Clone, Debug, PartialEq)]
pub struct MsgSplit {
    /// The local messages, each a token list, sent out of the box's outlet in order.
    pub local: Vec<Vec<String>>,
    /// The remote messages: (receiver name, the message tokens — which may hold `\,`).
    pub remote: Vec<(String, Vec<String>)>,
}

pub fn split_msg(n: &Node) -> Result<MsgSplit, String> {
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

/// Cycle 41: a control send / receive name (`s` / `send` / `r` / `receive`):
/// the first arg, `""` when there is none (`PdSendObject` / `PdReceiveObject`:
/// "send objects don't necessarily need to have a name"; a bare `s` reaches a
/// bare `r`, test-send_receive.pd). Only a plain symbol name is supported.
pub fn bus_name(n: &Node) -> Result<String, String> {
    match n.args.as_slice() {
        [] => Ok(String::new()),
        [Arg::Sym(s)] if plain_symbol(s) => Ok(s.clone()),
        [Arg::Sym(s)] => Err(cerr(
            n,
            &format!(
                "control send / receive name `{}` (a `$`, backslash or quote in the name) is \
                 not supported",
                s
            ),
        )),
        [Arg::Num(_)] => Err(cerr(
            n,
            "a numeric control send / receive name is not supported (hvcc renames it)",
        )),
        _ => Err(cerr(
            n,
            "a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a \
             receiver priority) is not supported",
        )),
    }
}

/// Cycle 52: the `body` tag of a `send` / `receive` that desugar_gui generated for a GUI.
const GUI_GEN_TAG: &str = "__gui";

/// Cycle 52 (D102): the control receives of one plan that have no in-patch `s` sender
/// (first node per name, file order) and the refusal the first of them had before cycle 52.
#[derive(Default)]
struct HostLess {
    recv: Vec<(usize, String)>,
    legacy: Option<String>,
}

/// Cycle 52: the diagnostics introduced by cycle 52 (reported as they are, never replaced by a
/// host-less receive's pre-cycle-52 refusal).
const C52_NEW: [&str; 2] = [LS_SEND_NAME_REFUSAL, LS_SEND_RECV_REFUSAL];

/// Cycle 52: `list store` `send` with a name element that is not a symbol.
pub const LS_SEND_NAME_REFUSAL: &str = "a `list store` `send` whose name element is not a symbol \
     (hvcc hashes a symbol; any other atom gives hash 0, HvControlList.c cList_store_send) is not \
     supported";
/// Cycle 52: a receiver of a `list store` `send` must feed only `print` inlets directly.
pub const LS_SEND_RECV_REFUSAL: &str =
    "a receive reached by `list store` `send` (delivered through \
     hvcc's input queue at the start of the NEXT process() call, stamped with the current call's \
     start: HeavyContext.cpp sendMessageToReceiver) must connect only to `print` inlets: any \
     other object would run at a host-block-dependent time, which pdlang does not model";

/// Cycle 52 (D102): can a message out of `start` reach a signal object, following the raw
/// patch's edges and its `s` / `send` buses (by name)?
fn raw_reaches_signal(patch: &Patch, start: usize) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![start];
    while let Some(x) = stack.pop() {
        if !seen.insert(x) {
            continue;
        }
        let Some(xn) = patch.node(x) else { continue };
        if x != start && is_signal_obj(xn) {
            return true;
        }
        for e in patch.edges.iter().filter(|e| e.src_node == x) {
            stack.push(e.dst_node);
        }
        if is_send_obj(xn) {
            if let Ok(nm) = bus_name(xn) {
                for r in patch.nodes.iter().filter(|r| is_recv_obj(r)) {
                    if bus_name(r).ok().as_deref() == Some(nm.as_str()) {
                        stack.push(r.index);
                    }
                }
            }
        }
    }
    false
}

/// Cycle 52: the static path's refusal of a `list store` `send` (or of the hash atom a
/// HV_SYMHASH `symbol` sends into a `list store`): the timed path lowers or names the cause.
fn static_ls_artifact(patch: &Patch, e: &str) -> bool {
    patch.nodes.iter().any(is_list_store)
        && (e.contains("the `send` message (hvcc's `hv_sendMessageToReceiver`")
            || (e.contains(SYMBOL_HASH_ARG_REFUSAL)
                && patch.nodes.iter().any(|n| symhash_ok(patch, n))))
}

/// Cycle 52: a `list store` object (`list store`, hvcc `__list` HV_LIST_STORE).
fn is_list_store(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "list"
        && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "store")
}

fn is_send_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && (n.name == "s" || n.name == "send")
}

fn is_recv_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && (n.name == "r" || n.name == "receive")
}

/// Cycle 41: hvcc's `PdParser.__create_send_recv` (pd2hv/PdParser.py): for every
/// message box with remote (`;`) parts, in graph order, and for each remote part
/// in order, a NEW message box (the part's tokens) and a NEW `send <receiver>`
/// are added, the new box is connected from every upstream object of the
/// original box (`for conn in conns["0"]: g.add_parsed_connection(up_index, 0,
/// msg_index, 0)` — always OUTLET 0 of the upstream object) and to the send.
/// These connections are appended after every `#X connect` of the file, so the
/// remote parts fire after the upstream outlet's other receivers.
/// Returns the augmented patch and, per added node, the original box it came from.
fn augment_remote(patch: &Patch) -> Result<(Patch, HashMap<usize, usize>), String> {
    let mut aug = patch.clone();
    let mut origin = HashMap::new();
    let mut next = patch.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    for n in &patch.nodes {
        if !is_seq_msg(n) {
            continue;
        }
        let split = split_msg(n)?;
        if split.remote.is_empty() {
            continue;
        }
        if patch
            .nesting
            .get(&n.index)
            .map(|p| p.0 > 1)
            .unwrap_or(false)
        {
            return Err(cerr(
                n,
                "a message box with `;` remote messages inside a sub-patch is not supported \
                 (hvcc wires its remote parts from the sub-patch's own upstream objects)",
            ));
        }
        let conns: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == 0)
            .collect();
        if let Some(e) = conns.iter().find(|e| e.src_outlet != 0) {
            return Err(cerr(
                n,
                &format!(
                    "a message box with `;` remote messages fed from outlet {} of node {}: hvcc \
                     re-wires its remote parts from OUTLET 0 of that object (pd2hv \
                     __create_send_recv); not supported",
                    e.src_outlet, e.src_node
                ),
            ));
        }
        for (recv, msg) in &split.remote {
            if !plain_symbol(recv) || recv.parse::<f64>().is_ok() {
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
                index: m,
                kind: NodeKind::Placeholder,
                name: "msg".to_string(),
                args: Vec::new(),
                body: msg.clone(),
            });
            aug.nodes.push(Node {
                index: s,
                kind: NodeKind::Object,
                name: "send".to_string(),
                args: vec![Arg::Sym(recv.clone())],
                body: Vec::new(),
            });
            origin.insert(m, n.index);
            origin.insert(s, n.index);
            for c in &conns {
                aug.edges.push(Edge {
                    src_node: c.src_node,
                    src_outlet: 0,
                    dst_node: m,
                    dst_inlet: 0,
                });
            }
            aug.edges.push(Edge {
                src_node: m,
                src_outlet: 0,
                dst_node: s,
                dst_inlet: 0,
            });
        }
    }
    Ok((aug, origin))
}

/// The pre-cycle-41 diagnostic for a `,` / `;` message box, kept verbatim (B26) for
/// the shapes that stay refused: one reached from a `del` dispatch, or one whose
/// output can reach a signal object.
pub const SEQ_REFUSAL: &str =
    "message boxes with `,` or `;` are not supported by the static schedule";

/// `$N` substitution of one message (part): hvcc's `msg_setElementToFrom(m, i, n, N-1)`.
fn substitute(n: &Node, body: &[BoxAtom], msg: &[MAtom]) -> Result<Vec<MAtom>, String> {
    let mut m = Vec::with_capacity(body.len());
    for a in body {
        match a {
            BoxAtom::Lit(x) => m.push(x.clone()),
            BoxAtom::Dollar(k) => match msg.get(k - 1) {
                Some(x) => m.push(x.clone()),
                None => {
                    return Err(cerr(
                        n,
                        &format!(
                            "`${}` beyond the incoming {}-atom message (hv_assert in hvcc)",
                            k,
                            msg.len()
                        ),
                    ))
                }
            },
        }
    }
    Ok(m)
}

/// The control successors of `node`: its outlet receivers, or (a send) the
/// receivers of its bus.
fn ctl_succ(
    patch: &Patch,
    out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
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

/// Cycle 41: can a message out of `start` reach a signal object?
fn reaches_signal(
    patch: &Patch,
    out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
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
            if patch.node(d).map(is_signal_obj).unwrap_or(false) {
                return true;
            }
            stack.push(d);
        }
    }
    false
}

/// A `[t ...]` cast.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cast {
    A,
    B,
    F,
    /// Cycle 72 (w1-fm8, BF-10): hvcc's `__cast_s` (HLangSequence.reduce, cCast_onMessage HV_CAST_SYMBOL, quotes
    /// fm8-cycle72 [C2] [C4]). Only from [`trigger_casts_s`], i.e. a trigger whose every edge goes to a `print`.
    S,
}

/// The refusal text of a `t s` pdlang does not lower (row herr35_h18, text kept, B26).
const TRIGGER_S_REFUSAL: &str = "trigger cast `s` is not supported (only a, b, f)";

fn trigger_casts(n: &Node) -> Result<Vec<Cast>, String> {
    trigger_casts_opt(n, false)
}

/// Cycle 72 (BF-10): [`trigger_casts`] with the `s` cast accepted ([`Cast::S`]).
fn trigger_casts_s(n: &Node) -> Result<Vec<Cast>, String> {
    trigger_casts_opt(n, true)
}

/// Cycle 72 (BF-10): does trigger `n` have an `s` cast, and does every control edge out of it (at least one) go
/// straight to inlet 0 of a `print`? Only then is `s` lowered: the symbol messages `__cast_s` makes (`bang`,
/// `float`, or the incoming symbol message) reach nothing but a print hook, as cycle 39's symbol atoms.
fn trigger_s_to_print(
    patch: &Patch,
    out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
    n: &Node,
) -> bool {
    let has_s = n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == "s"));
    if !has_s {
        return false;
    }
    let dsts: Vec<&(usize, usize)> = out
        .iter()
        .filter(|((src, _), _)| *src == n.index)
        .flat_map(|(_, d)| d.iter())
        .collect();
    let edges_out = patch.edges.iter().filter(|e| e.src_node == n.index).count();
    !dsts.is_empty()
        && dsts.len() == edges_out
        && dsts.iter().all(|(d, inlet)| {
            *inlet == 0
                && patch
                    .node(*d)
                    .map(|m| m.kind == NodeKind::Object && m.name == "print")
                    .unwrap_or(false)
        })
}

/// Cycle 72 (BF-10): cCast_onMessage HV_CAST_SYMBOL ([C4]) on a static-schedule message: element 0 a bang -> the
/// symbol `bang`, a float -> the symbol `float`, a symbol -> the message as is; a hash (or nothing) -> no output.
fn cast_s(msg: &[MAtom]) -> Option<Vec<MAtom>> {
    match msg.first()? {
        MAtom::Bang => Some(vec![MAtom::Sym("bang".to_string())]),
        MAtom::F(_) => Some(vec![MAtom::Sym("float".to_string())]),
        a @ MAtom::Sym(_) if hash_atom(a).is_some() => None,
        MAtom::Sym(_) | MAtom::Stop => Some(msg.to_vec()),
    }
}

fn trigger_casts_opt(n: &Node, s_ok: bool) -> Result<Vec<Cast>, String> {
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
                "s" => Err(cerr(n, TRIGGER_S_REFUSAL)),
                // Cycle 47: any other cast is rejected by pd2hv too
                // (PdTriggerObject: "Heavy only supports arguments 'a', 'f', 's', and 'b'.").
                other => Err(cerr(
                    n,
                    &format!(
                        "trigger cast `{}` is not supported (only a, b, f): {} \
                         (ERROR_TRIGGER_ABFS: only a, f, s, b)",
                        other, HVCC_REJECTS
                    ),
                )),
            },
        })
        .collect()
}

fn del_arg_ms(n: &Node) -> Result<f32, String> {
    match n.args.as_slice() {
        [] => Ok(0.0),
        [Arg::Num(v)] => Ok(c_float_literal(*v)),
        [Arg::Sym(_)] => Err(cerr(n, "the delay time arg is not a number")),
        _ => Err(cerr(
            n,
            "del with more than one arg (time units) is not supported",
        )),
    }
}

/// bng record args: `size hold interrupt init send receive label ...` — the send
/// and receive names are args 4 and 5 (`PdParser.py:571`).
fn bng_names_empty(n: &Node) -> bool {
    let name = |i: usize| match n.args.get(i) {
        None => true,
        Some(Arg::Sym(s)) => s == "empty" || s == "-",
        Some(Arg::Num(_)) => false,
    };
    name(4) && name(5)
}

#[derive(Clone, Default)]
struct DelSt {
    ms: f32,
    /// The dispatch (None = root) whose propagation touched this del.
    owner: Option<Option<usize>>,
    pending: Option<usize>,
}

#[derive(Clone)]
struct Sim<'a> {
    patch: &'a Patch,
    /// Every control receiver of (node, outlet), in `#X connect` FILE order —
    /// hvcc's call order (cycle 40, docs/DESIGN-control-runtime.md section 6).
    out: HashMap<(usize, usize), Vec<(usize, usize)>>,
    /// Cycle 41: each control send's bus name.
    send_name: HashMap<usize, String>,
    /// Cycle 41: per bus name, its receivers in hvcc's call order (file order).
    bus: HashMap<String, Vec<usize>>,
    /// Cycle 41: `,` / `;` message boxes (and those built from `;` parts) ->
    /// the original message box.
    seq_origin: HashMap<usize, usize>,
    /// Cycle 40: each control binop's stored right operand `k` (`cBinop_init`).
    binop_k: HashMap<usize, f32>,
    /// Cycle 40: binops with a connected right inlet (hvcc's stateful `__add`
    /// form, `cBinop_onMessage`); the rest are the `__add_k` constant form
    /// (`cBinop_k_onMessage`: a list's 2nd element is used, NOT stored).
    binop_stateful: HashSet<usize>,
    /// Cycle 42: each bare-number object's stored value (`__var`, `cVar_init_f`).
    var_val: HashMap<usize, f32>,
    /// Cycle 43: each `__if`'s `k` (`cIf_init(&o, k != 0)`).
    if_k: HashMap<usize, bool>,
    /// Cycle 43: each `__pack`'s stored message (`cPack_init` floats).
    pack_vals: HashMap<usize, Vec<MAtom>>,
    /// Cycle 44: each `__list`'s `o->list` (`cList_init`: a lone bang).
    lists: HashMap<usize, Vec<MAtom>>,
    /// Cycle 47: each `__random`'s `o->state` once a `seed` set it (absent: hvcc's
    /// compile-time Python seed, not reproducible).
    rand_state: HashMap<usize, u32>,
    /// Cycle 63 (B54): each user `random` box's build-seeded initial state ([`random_seed_map`] of the
    /// patch as given; empty without `--random-seed`): an output before any `seed` starts from it.
    rand_init: HashMap<usize, u32>,
    /// Cycle 44: per `list store`, which elements of `o->list` are symbols whose
    /// STRINGS live in `o->list`'s own buffer (the cold inlet's `msg_copy`); a
    /// rebuild that keeps one of them reads freed memory in hvcc.
    list_deep: HashMap<usize, Vec<bool>>,
    /// Cycle 44: `__list` nodes whose output is being propagated right now (their
    /// outgoing message may point into `o->list`).
    list_active: HashSet<usize>,
    /// Cycle 44: (node, inlet) reachable from a `__list` outlet (its symbols may
    /// point into a list object's buffer): a pointer store there is refused.
    list_fed: HashSet<(usize, usize)>,
    /// Cycle 43: per synthetic node of the value-object expansion, the user's
    /// node it came from (named in its diagnostics).
    syn_origin: HashMap<usize, (usize, String)>,
    /// Messages delivered so far (a fan-out blow-up guard).
    sends: usize,
    /// Cycle 39: message boxes whose every path reaches a `print` (symbols allowed).
    print_only: HashSet<usize>,
    phasor_mode: HashMap<usize, PhasorMode>,
    dels: HashMap<usize, DelSt>,
    disp: Vec<(Dispatch, bool)>,
    next_dfs: HashMap<Option<usize>, u32>,
    /// Cycle 45: the timed class (`docs/DESIGN-control-timed.md` section 6 step 1):
    /// hvcc's message queue simulated at compile time with symbolic timestamps.
    /// `None` on the static (cycle-35) path, so nothing there changes.
    tq: Option<TState>,
    /// Cycle 50 (B19 step 13): every control table's contents, by name (`table_defs`), as the
    /// compile-time simulation reads and writes them; per `__tabread` / `__tabwrite` its
    /// current table (`None` = hvcc's NULL after a `set` naming no table) and per
    /// `__tabwrite` its index `x` (cTabwrite_init: 0).
    tables: HashMap<String, Vec<f32>>,
    tab_cur: HashMap<usize, Option<String>>,
    tab_x: HashMap<usize, u32>,
    /// Cycle 53: the timed path lowers `sig~` / `snapshot~` / `threshold~` messages (a patch with
    /// a signal -> control object); `false` everywhere else.
    sigctl: bool,
    /// Cycle 56: per `snapshot~` node, its position in hvcc's signal-function order (the index
    /// of its `TAtom::Snap` / `TAct::SnapArm` cell); empty everywhere else.
    snap_k: HashMap<usize, usize>,
}

const MAX_DEPTH: usize = 256;
/// Cycle 50: the synchronous message depth the STATIC / TIMED compile-time simulation follows
/// (hvcc's own recursion runs on the C stack; test-array's 100-step `f` / `+ 1` / `sel 100` loop
/// through `tabread` is deeper than [`MAX_DEPTH`]). The run-time queue path keeps [`MAX_DEPTH`].
const MAX_DEPTH_SIM: usize = 4096;
/// Cycle 50: the stack of the thread [`ControlPlan::build`] runs on (virtual; Linux commits
/// only what the recursion touches). A debug build's `send` -> `send_inner` -> `emit` frames
/// at [`MAX_DEPTH_SIM`] levels need far more than a default 8 MiB main-thread stack.
const CTL_STACK_BYTES: usize = 1 << 30;
/// Upper bound on compile-time message deliveries (cycle 40: fan-out can grow
/// a trigger tree exponentially).
pub const MAX_SENDS: usize = 100_000;
/// Upper bound on scheduled `del` dispatches (the init-time order selection is
/// unrolled, O(D^2)).
pub const MAX_DISPATCHES: usize = 64;

impl<'a> Sim<'a> {
    fn node(&self, i: usize) -> Result<&'a Node, String> {
        self.patch
            .node(i)
            .ok_or_else(|| format!("control: edge endpoint node {} not found", i))
    }

    fn emit(
        &mut self,
        src: usize,
        outlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        // A fan-out calls its receivers one after another in connection order,
        // each propagation running to completion first (depth-first).
        let dsts = match self.out.get(&(src, outlet)) {
            Some(v) => v.clone(),
            None => return Ok(()),
        };
        for (d, di) in dsts {
            self.send(d, di, msg, cur, ops, depth + 1)?;
        }
        Ok(())
    }

    /// Cycle 40: `cBinop_onMessage` / `cBinop_k_onMessage` (HvControlBinop.c):
    /// inlet 0, element 0 a float: (stateful) `if (msg_isFloat(m, 1)) o->k =
    /// msg_getFloat(m, 1)` then output `op(m[0], o->k)`; (constant `_k` form)
    /// output `op(m[0], msg_isFloat(m, 1) ? m[1] : k)`. Inlet 1, element 0 a
    /// float: `o->k = m[0]`. Anything else (a bang, a symbol) is ignored — hvcc
    /// does NOT re-output on a bang ("Heavy does not support sending bangs to
    /// binop objects to return the previous output").
    #[allow(clippy::too_many_arguments)]
    fn binop(
        &mut self,
        n: &'a Node,
        op: BinOp,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        if cur.is_some() {
            return Err(cerr(
                n,
                "a control binop reached from a scheduled del bang is not supported (only the \
                 loadbang instant folds binops)",
            ));
        }
        let node = n.index;
        let k0 = binop_arg(n, op)?;
        let k = *self.binop_k.entry(node).or_insert(k0);
        let f0 = match msg.first() {
            Some(MAtom::F(v)) => *v,
            _ => return Ok(()), // msg_isFloat(m, 0) false: ignored
        };
        match inlet {
            0 => {
                let second = match msg.get(1) {
                    Some(MAtom::F(v)) => Some(*v),
                    _ => None,
                };
                let kk = if self.binop_stateful.contains(&node) {
                    if let Some(v) = second {
                        self.binop_k.insert(node, v);
                    }
                    self.binop_k[&node]
                } else {
                    second.unwrap_or(k)
                };
                let r = binop_eval(op, f0, kk).map_err(|e| cerr(n, &e))?;
                self.emit(node, 0, &[MAtom::F(r)], cur, ops, depth)
            }
            1 => {
                self.binop_k.insert(node, f0);
                Ok(())
            }
            _ => Err(cerr(n, &format!("a control binop has no inlet {}", inlet))),
        }
    }

    /// Cycle 42: `cUnop_onMessage` (HvControlUnop.c:19-51): element 0 a float ->
    /// output `op(m[0])`; anything else is ignored. `exp` is `libs/pd/exp.pd`:
    /// first its `[min 87.3365]` (`cBinop_k_onMessage`: the k is a list's 2nd
    /// element if it is a float), then `__exp`; `wrap` is `libs/pd/wrap.pd`
    /// (`__cast_f` keeps element 0 only, then `x - floorf(x)`).
    #[allow(clippy::too_many_arguments)]
    fn unop(
        &mut self,
        n: &'a Node,
        op: UnOp,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        if cur.is_some() {
            return Err(cerr(
                n,
                "a control unop reached from a scheduled del bang is not supported (only the \
                 loadbang instant folds unops)",
            ));
        }
        if inlet != 0 {
            return Err(cerr(
                n,
                &format!("a control unop has one inlet in hvcc (no inlet {})", inlet),
            ));
        }
        let f0 = match msg.first() {
            Some(MAtom::F(v)) => *v,
            _ => return Ok(()), // msg_isFloat(m, 0) false: ignored
        };
        let x = if op == UnOp::Exp {
            let kk = match msg.get(1) {
                Some(MAtom::F(v)) => *v,
                _ => exp_clamp(),
            };
            binop_eval(BinOp::Min, f0, kk).map_err(|e| cerr(n, &e))?
        } else {
            f0
        };
        let r = unop_eval(op, x).map_err(|e| cerr(n, &e))?;
        self.emit(n.index, 0, &[MAtom::F(r)], cur, ops, depth)
    }

    /// Cycle 42: a bare-number object = hvcc's `__var` (HvControlVar.c:35-80):
    /// inlet 0 bang -> output the stored float; a float (element 0) -> store it
    /// and send the WHOLE message on; inlet 1 float -> store. A symbol would be
    /// stored as a hash (not modelled: refused); anything else is ignored.
    #[allow(clippy::too_many_arguments)]
    fn float_var(
        &mut self,
        n: &'a Node,
        init: f32,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        if cur.is_some() {
            return Err(cerr(
                n,
                "a number object reached from a scheduled del bang is not supported (only the \
                 loadbang instant folds its stored value)",
            ));
        }
        // Cycle 65 (fm1-cycle65 [D3]): pd2hv makes `__var` with ONE arg float(class) and DROPS the
        // box's other args (`[3 4]`, `[\$1 junk]` -> `__var 3`), so they are ignored here too.
        if inlet > 1 {
            return Err(cerr(n, &format!("a number object has no inlet {}", inlet)));
        }
        let node = n.index;
        let cur_v = *self.var_val.entry(node).or_insert(init);
        match msg.first() {
            Some(MAtom::Bang) if inlet == 0 => {
                self.emit(node, 0, &[MAtom::F(cur_v)], cur, ops, depth)
            }
            Some(MAtom::F(v)) => {
                self.var_val.insert(node, *v);
                if inlet == 0 {
                    self.emit(node, 0, msg, cur, ops, depth)
                } else {
                    Ok(())
                }
            }
            Some(MAtom::Sym(_)) | Some(MAtom::Stop) => Err(cerr(
                n,
                "a symbol into a number object (hvcc stores its hash) is not supported",
            )),
            _ => Ok(()),
        }
    }

    /// Deliver `msg` to (`node`, `inlet`). Cycle 43: a diagnostic raised BY a
    /// synthetic node of the value-object expansion names the user's object it
    /// came from.
    fn send(
        &mut self,
        node: usize,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        let r = self.send_inner(node, inlet, msg, cur, ops, depth);
        match (r, self.syn_origin.get(&node).cloned()) {
            (Err(e), Some((org, on))) => {
                let n = self.node(node)?;
                let own = format!(
                    "control: `{}` (node {}):",
                    if n.name.is_empty() {
                        "(empty)"
                    } else {
                        &n.name
                    },
                    n.index
                );
                if e.starts_with(&own) {
                    Err(format!("{} (inside `{}`, node {})", e, on, org))
                } else {
                    Err(e)
                }
            }
            (r, _) => r,
        }
    }

    /// Cycle 44: is every control successor of `node` print-only (symbol-safe)?
    fn successors_print_only(&self, node: usize) -> bool {
        let d = ctl_succ(self.patch, &self.out, &self.send_name, &self.bus, node);
        d.iter().all(|x| self.print_only.contains(x))
    }

    /// Cycle 44: `cList_onMessage` (HvControlList.c:391-510), op for op, at the
    /// loadbang instant. `o->list` starts as a lone bang (`cList_init`).
    #[allow(clippy::too_many_arguments)]
    fn list_msg(
        &mut self,
        n: &'a Node,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        let node = n.index;
        let ty = match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            _ => return Err(cerr(n, "`__list` without a type")),
        };
        if msg.is_empty() {
            return Ok(());
        }
        if self.list_active.contains(&node) {
            return Err(cerr(
                n,
                &format!(
                    "`list {}` receives a message while its own output is still being \
                     propagated (a feedback path): hvcc's outgoing message may point into the \
                     stored list it is about to replace (use-after-free), so it is not supported",
                    ty
                ),
            ));
        }
        let st = self
            .lists
            .entry(node)
            .or_insert_with(|| vec![MAtom::Bang])
            .clone();
        let e = |w: String| cerr(n, &format!("`list {}`: {}", ty, w));
        match inlet {
            0 => match ty.as_str() {
                // cList_onAppend: untrim(combine(trim(m), o->list)) -> outlet 0.
                "append" => {
                    let out = list_untrim(&list_combine(&list_trim(msg), &st));
                    self.lemit(node, 0, &out, cur, ops, depth)
                }
                // cList_onPrepend: untrim(combine(o->list, trim(m))) -> outlet 0.
                "prepend" => {
                    let out = list_untrim(&list_combine(&st, &list_trim(msg)));
                    self.lemit(node, 0, &out, cur, ops, depth)
                }
                "split" => {
                    // A message whose element 0 is a bang -> outlet 2 unchanged.
                    if msg[0] == MAtom::Bang {
                        return self.lemit(node, 2, msg, cur, ops, depth);
                    }
                    // cList_onSplit (:189-214).
                    let m1 = list_trim(msg);
                    let ne = m1.len() as i64;
                    let split = list_int_at(&st, 0, "the split point").map_err(e)? as i64;
                    if split > ne {
                        if ne == 1 && sym_of(&m1[0]).is_some() {
                            let w = vec![MAtom::Sym("symbol".to_string()), m1[0].clone()];
                            self.lemit(node, 2, &w, cur, ops, depth)
                        } else {
                            self.lemit(node, 2, &m1, cur, ops, depth)
                        }
                    } else if split >= 0 {
                        let n1 = list_slice(&m1, 0, split);
                        let n2 = list_slice(&m1, split, ne);
                        self.lemit(node, 1, &n2, cur, ops, depth)?;
                        self.lemit(node, 0, &n1, cur, ops, depth)
                    } else {
                        Ok(())
                    }
                }
                // cList_onLength: numElements, minus 1 after a leading list/symbol.
                "length" => {
                    let mut ne = msg.len();
                    if matches!(sym_of(&msg[0]), Some("list") | Some("symbol")) {
                        ne -= 1;
                    }
                    self.lemit(node, 0, &[MAtom::F(ne as f32)], cur, ops, depth)
                }
                "trim" => {
                    let out = list_trim(msg);
                    self.lemit(node, 0, &out, cur, ops, depth)
                }
                "store" => self.list_store(n, &ty, msg, st, cur, ops, depth),
                _ => Err(cerr(n, "unknown `__list` type")),
            },
            // inlet 1: append / prepend / store: o->list = copy(trim(m)); split:
            // element 0 copied into o->list[0]; trim / length: ignored.
            1 => {
                match ty.as_str() {
                    "append" | "prepend" | "store" => {
                        // `msg_copy` copies the symbol STRINGS into the new buffer.
                        let v = list_trim(msg);
                        let deep = v.iter().map(|a| sym_of(a).is_some()).collect();
                        self.lists.insert(node, v);
                        self.list_deep.insert(node, deep);
                    }
                    "split" => {
                        let mut v = st;
                        v[0] = msg[0].clone();
                        self.lists.insert(node, v);
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => Err(cerr(n, &format!("`__list` has no inlet {}", inlet))),
        }
    }

    /// Cycle 44: `emit` from a `__list`, marking it active (its message may point
    /// into its stored list) for the whole propagation.
    fn lemit(
        &mut self,
        node: usize,
        outlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        self.list_active.insert(node);
        let r = self.emit(node, outlet, msg, cur, ops, depth);
        self.list_active.remove(&node);
        r
    }

    /// Cycle 44: `list store` inlet 0 (HvControlList.c:409-474 + the store
    /// handlers :236-386).
    #[allow(clippy::too_many_arguments)]
    fn list_store(
        &mut self,
        n: &'a Node,
        ty: &str,
        msg: &[MAtom],
        st: Vec<MAtom>,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        let node = n.index;
        let e = |w: String| cerr(n, &format!("`list {}`: {}", ty, w));
        // A bang (element 0) -> untrim(o->list) on outlet 0.
        if msg[0] == MAtom::Bang {
            let out = list_untrim(&st);
            return self.lemit(node, 0, &out, cur, ops, depth);
        }
        let m1 = list_trim(msg);
        let ne = m1.len();
        let list_len = st.len() as i64;
        let cmd = m1.first().and_then(sym_of).map(|s| s.to_string());
        // Cycle 52: a hash atom (HV_SYMHASH) is lowered only as a `send` name (element 1).
        if let Some((i, (sn, _))) = msg
            .iter()
            .enumerate()
            .find_map(|(i, a)| hash_atom(a).map(|h| (i, h)))
        {
            let _ = i;
            let only_name = cmd.as_deref() == Some("send")
                && m1
                    .iter()
                    .enumerate()
                    .all(|(k, a)| k == 1 || hash_atom(a).is_none());
            if !only_name || self.tq.is_none() {
                return Err(hash_refusal(sn));
            }
        }
        let deep = self
            .list_deep
            .get(&node)
            .cloned()
            .unwrap_or_else(|| vec![false; st.len()]);
        // A rebuild (insert / delete / append / prepend) that keeps elements
        // [a, b) of the old o->list: hvcc then `msg_free`s the old buffer, so a kept
        // symbol whose string lives there dangles.
        let kept_deep = |ranges: &[(i64, i64)]| {
            ranges.iter().any(|(a, b)| {
                (*a.max(&0)..*b.min(&list_len)).any(|i| deep.get(i as usize) == Some(&true))
            })
        };
        let uaf = |what: &str| {
            e(format!(
                "`{}` rebuilds the stored list while it keeps a symbol copied in by the right \
                 inlet: hvcc frees the old buffer that symbol's string lives in (use-after-free; \
                 measured: emcc hvcc prints garbage), so it is not supported",
                what
            ))
        };
        let fed = self.list_fed.contains(&(node, 0));
        let ptr_store = |what: &str, payload: &[MAtom]| -> Result<(), String> {
            if fed && payload.iter().any(|a| sym_of(a).is_some()) {
                Err(e(format!(
                    "`{}` stores a symbol that may come from another list object's buffer \
                     (hvcc copies only the pointer; that buffer can be freed later), so it is not \
                     supported",
                    what
                )))
            } else {
                Ok(())
            }
        };
        match cmd.as_deref() {
            Some("get") => {
                // cList_store_get: index = (int) m1[1]; with a length (int) m1[2]
                // (< 0: to the end); the slice -> outlet 1 if it is a bang, else 0.
                let index = list_int_at(&m1, 1, "the `get` index").map_err(e)? as i64;
                let end = if ne >= 3 {
                    let length = list_int_at(&m1, 2, "the `get` length").map_err(e)? as i64;
                    if length < 0 {
                        list_len
                    } else {
                        list_i32(index + length, "`get` index + length").map_err(e)?
                    }
                } else {
                    list_i32(index + 1, "`get` index + 1").map_err(e)?
                };
                let out = list_slice(&st, index, end);
                let o = if out[0] == MAtom::Bang { 1 } else { 0 };
                self.lemit(node, o, &out, cur, ops, depth)
            }
            Some("set") => {
                // cList_store_set: overwrite from index; superfluous items ignored.
                let index = list_int_at(&m1, 1, "the `set` index").map_err(e)? as i64;
                let payload = ne as i64 - 2;
                list_i32(index + payload, "`set` index + payload length").map_err(e)?;
                let count = if index + payload > list_len {
                    list_len - index
                } else {
                    payload
                };
                if count > 0 && index < 0 {
                    return Err(e(format!(
                        "`set` at index {}: hvcc writes before the start of the stored list \
                         (undefined), so it is not supported",
                        index
                    )));
                }
                ptr_store("set", &m1[2.min(ne)..])?;
                let mut v = st;
                let mut d = deep.clone();
                for i in 0..count.max(0) {
                    v[(index + i) as usize] = m1[(2 + i) as usize].clone();
                    d[(index + i) as usize] = false;
                }
                self.lists.insert(node, v);
                self.list_deep.insert(node, d);
                Ok(())
            }
            Some("insert") => {
                // cList_store_insert: head [0, c) + payload m1[2..] + tail [c, len).
                let index = list_int_at(&m1, 1, "the `insert` index").map_err(e)? as i64;
                let c = index.clamp(0, list_len);
                if ne < 2 {
                    return Ok(()); // payloadLen 0 (the index read above is defined)
                }
                let payload: Vec<MAtom> = m1[2..].to_vec();
                if payload.is_empty() {
                    return Ok(());
                }
                ptr_store("insert", &payload)?;
                if kept_deep(&[(0, c), (c, list_len)]) {
                    return Err(uaf("insert"));
                }
                let head = (c > 0).then(|| list_slice(&st, 0, c));
                let tail = (c < list_len).then(|| list_slice(&st, c, list_len));
                let v = match (head, tail) {
                    (Some(h), Some(t)) => list_combine(&list_combine(&h, &payload), &t),
                    (Some(h), None) => list_combine(&h, &payload),
                    (None, Some(t)) => list_combine(&payload, &t),
                    (None, None) => payload,
                };
                self.lists.insert(node, v);
                self.list_deep.remove(&node);
                Ok(())
            }
            Some("delete") => {
                // cList_store_delete: keep [0, index) + [end, len).
                let index = list_int_at(&m1, 1, "the `delete` index").map_err(e)? as i64;
                let mut end = if ne >= 3 {
                    let count = list_int_at(&m1, 2, "the `delete` count").map_err(e)? as i64;
                    if count < 0 {
                        list_len
                    } else {
                        list_i32(index + count, "`delete` index + count").map_err(e)?
                    }
                } else {
                    list_i32(index + 1, "`delete` index + 1").map_err(e)?
                };
                if end > list_len {
                    end = list_len;
                }
                let head = (index > 0).then(|| list_slice(&st, 0, index));
                let tail = (end < list_len).then(|| list_slice(&st, end, list_len));
                let mut keep = Vec::new();
                if index > 0 {
                    keep.push((0, index));
                }
                if end < list_len {
                    keep.push((end, list_len));
                }
                if kept_deep(&keep) {
                    return Err(uaf("delete"));
                }
                let v = match (head, tail) {
                    (Some(h), Some(t)) => list_combine(&h, &t),
                    (Some(h), None) => h,
                    (None, Some(t)) => t,
                    (None, None) => vec![MAtom::Bang],
                };
                self.lists.insert(node, v);
                self.list_deep.remove(&node);
                Ok(())
            }
            Some(c @ ("append" | "prepend")) => {
                let sl = list_slice(&m1, 1, ne as i64);
                ptr_store(c, &sl)?;
                if kept_deep(&[(0, list_len)]) {
                    return Err(uaf(c));
                }
                let v = if c == "append" {
                    list_combine(&st, &sl)
                } else {
                    list_combine(&sl, &st)
                };
                self.lists.insert(node, v);
                self.list_deep.remove(&node);
                Ok(())
            }
            Some("send") if self.tq.is_none() => Err(e(
                "the `send` message (hvcc's `hv_sendMessageToReceiver` enqueues the stored list \
                 on the input message queue for a later block, a runtime-timed dispatch) is not \
                 supported"
                    .to_string(),
            )),
            // Cycle 52, timed path: cList_store_send (HvControlList.c:376-386): element 1 a
            // symbol -> its hash; `untrim(o->list)` to that receiver with delay 0 =
            // `blockStartTimestamp` into the INPUT queue (HeavyContext.cpp:114-136), drained at
            // the start of the NEXT process() call (Heavy_NAME.cpp:178-187), before any message
            // of that call (an older timestamp, HvMessageQueue.c:90-95). Fewer than 2 elements:
            // nothing (:449-452). No outlet fires. Every receiver of the name must feed only
            // `print`: each print becomes a DEFERRED event (TimedPlan::deferred).
            Some("send") => {
                if ne < 2 {
                    return Ok(());
                }
                let name = match (hash_atom(&m1[1]), sym_of(&m1[1])) {
                    // HV_MSG_HASH: `h = msg_getHash(m1, 1)` = the symbol's own hash.
                    (Some((_, w)), _) => w.to_string(),
                    (None, Some(s)) => s.to_string(),
                    _ => return Err(e(LS_SEND_NAME_REFUSAL.to_string())),
                };
                let out = list_untrim(&st);
                let now = self.tq().now.clone();
                self.tq().ls_sent.insert(name.clone());
                let rs = self.bus.get(&name).cloned().unwrap_or_default();
                for r in rs {
                    let rn = self.node(r)?;
                    for (d, di) in self.out.get(&(r, 0)).cloned().unwrap_or_default() {
                        let dn = self.node(d)?;
                        if !(dn.kind == NodeKind::Object && dn.name == "print" && di == 0) {
                            return Err(cerr(rn, LS_SEND_RECV_REFUSAL));
                        }
                        let label = print_label(dn)?;
                        self.tq().events.push(RawEv {
                            ts: now.clone(),
                            label,
                            atoms: out.iter().cloned().map(RawAtom::C).collect(),
                            deferred: true,
                            act: TAct::Print,
                        });
                    }
                }
                Ok(())
            }
            // No command matched / not a symbol: untrim(combine(m1, o->list)).
            _ => {
                let out = list_untrim(&list_combine(&m1, &st));
                self.lemit(node, 0, &out, cur, ops, depth)
            }
        }
    }

    /// Cycle 43: the heavy primitives of the value-object expansion
    /// (`HvControlVar.c`, `HvControlIf.c`, the generated `cSwitchcase_*`,
    /// `HvControlSlice.c`, `HvControlPack.c`, `HV_CAST_BANG`), at the loadbang
    /// instant only. `Ok(false)`: not a primitive.
    #[allow(clippy::too_many_arguments)]
    /// Cycle 50 (B19 step 13): `__tabread` / `__tabwrite` op for op (HvControlTabread.c /
    /// HvControlTabwrite.c, quotes [C6] [C7]) and tabread.pd's length source ([P9] [C8]),
    /// folded on the compile-time copy of the tables (HV_SIMD_NONE: size == length, [C5]).
    #[allow(clippy::too_many_arguments)]
    fn table_prim(
        &mut self,
        n: &'a Node,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        let node = n.index;
        let own = match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            _ => return Err(cerr(n, "a table primitive without a table name (internal)")),
        };
        let nm = n.name.as_str();
        if nm == HV_TABLEN {
            // `symbol $1` -> `table $1 length` -> system: `(float) hTable_getLength`.
            let len = self
                .tables
                .get(&own)
                .map(|b| b.len())
                .ok_or_else(|| cerr(n, "tabread's table is not declared (internal)"))?;
            return self.emit(node, 0, &[MAtom::F(len as f32)], cur, ops, depth);
        }
        let cur_t = self
            .tab_cur
            .entry(node)
            .or_insert_with(|| Some(own.clone()))
            .clone();
        // msg_isHashLike(m, 0): a symbol (`stop` included); hv_table_get by its hash.
        let retarget = |s: &mut Self, a: Option<&MAtom>| {
            let name = match a {
                Some(MAtom::Sym(t)) => Some(t.clone()),
                Some(MAtom::Stop) => Some("stop".to_string()),
                _ => None,
            };
            if let Some(t) = name {
                let found = s.tables.contains_key(&t).then_some(t);
                s.tab_cur.insert(node, found);
            }
        };
        // `(hv_uint32_t) f` of a float >= 0 is defined only below 2^32.
        let index = |f: f32| -> Result<u32, String> {
            if f >= 4_294_967_296.0 {
                Err(cerr(
                    n,
                    &format!(
                        "{}: index {} is outside hv_uint32_t (hvcc's `(hv_uint32_t)` cast is undefined in C)",
                        TABLE_REFUSAL, f
                    ),
                ))
            } else {
                Ok(f as u32)
            }
        };
        if nm == HV_TABREAD {
            match inlet {
                0 => {
                    let f = match msg.first() {
                        Some(MAtom::F(v)) if *v >= 0.0 => *v,
                        _ => return Ok(()),
                    };
                    let t = match cur_t {
                        Some(t) => t,
                        None => return Ok(()),
                    };
                    let x = index(f)? as usize;
                    let v = self.tables[&t].get(x).copied();
                    match v {
                        Some(v) => self.emit(node, 0, &[MAtom::F(v)], cur, ops, depth),
                        None => Ok(()),
                    }
                }
                1 => {
                    retarget(self, msg.first());
                    Ok(())
                }
                _ => Err(cerr(n, &format!("`__tabread` has no inlet {}", inlet))),
            }
        } else {
            let x = *self.tab_x.entry(node).or_insert(0);
            match inlet {
                0 => {
                    if let (Some(MAtom::F(v)), Some(t)) = (msg.first(), cur_t) {
                        let buf = self.tables.get_mut(&t).expect("a declared table");
                        if x as usize >= buf.len() {
                            return Err(cerr(
                                n,
                                &format!(
                                    "{}: a write at index {} of `{}` ({} floats) after a `set`: \
                                     hvcc writes past the end of the table's buffer (its index \
                                     was checked against the previous table)",
                                    TABLE_REFUSAL,
                                    x,
                                    t,
                                    buf.len()
                                ),
                            ));
                        }
                        buf[x as usize] = *v;
                    }
                    Ok(())
                }
                1 => {
                    if let (Some(MAtom::F(v)), Some(t)) = (msg.first(), cur_t) {
                        if *v >= 0.0 {
                            let xi = index(*v)?;
                            if (xi as usize) < self.tables[&t].len() {
                                self.tab_x.insert(node, xi);
                            }
                        }
                    }
                    Ok(())
                }
                2 => {
                    retarget(self, msg.first());
                    Ok(())
                }
                _ => Err(cerr(n, &format!("`__tabwrite` has no inlet {}", inlet))),
            }
        }
    }

    fn prim(
        &mut self,
        n: &'a Node,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<bool, String> {
        if !is_hv_prim(n) || unop_of(&n.name).is_some() {
            return Ok(false);
        }
        if cur.is_some() && n.name == HV_LIST {
            return Err(cerr(n, LIST_DEL_REFUSAL));
        }
        if cur.is_some() {
            return Err(cerr(n, VALUE_DEL_REFUSAL));
        }
        let node = n.index;
        let num = |i: usize| n.args.get(i).and_then(|a| a.as_num()).unwrap_or(0.0);
        if n.name == HV_LIST {
            self.list_msg(n, inlet, msg, cur, ops, depth)?;
            return Ok(true);
        }
        let nm = n.name.as_str();
        if nm == HV_TABREAD || nm == HV_TABWRITE || nm == HV_TABLEN {
            self.table_prim(n, inlet, msg, cur, ops, depth)?;
            return Ok(true);
        }
        if nm == HV_SYMHASH {
            // Cycle 52: cVar_onMessage inlet 0 bang with `o->e` = HV_MSG_HASH (cVar_init_s):
            // `msg_initWithHash(n, ts, o->e.data.h)` on outlet 0. Anything else would change
            // the var (a float / symbol is stored): not lowered.
            let w = match n.args.first() {
                Some(Arg::Sym(w)) => w.clone(),
                _ => return Err(hash_refusal(node)),
            };
            return match (inlet, msg.first()) {
                (0, Some(MAtom::Bang)) => {
                    let h = MAtom::Sym(format!("{}{}:{}", HASH_TAG, node, w));
                    self.emit(node, 0, &[h], cur, ops, depth)?;
                    Ok(true)
                }
                _ => Err(hash_refusal(node)),
            };
        }
        if nm == HV_VAR {
            // cVar_onMessage (HvControlVar.c:35-83): inlet 0 bang -> the stored
            // float; a float -> stored, the WHOLE message sent on; inlet 1 a float
            // -> stored. A symbol is stored as its hash (HV_MSG_HASH): refused.
            let init = c_float_literal(num(0));
            let v = *self.var_val.entry(node).or_insert(init);
            match (inlet, msg.first()) {
                (_, Some(MAtom::Sym(_))) | (_, Some(MAtom::Stop)) => Err(cerr(
                    n,
                    "a symbol into `f` / `float` (hvcc's `__var` stores its hash, HV_MSG_HASH, and outputs it) is not supported",
                )),
                (0, Some(MAtom::Bang)) => {
                    self.emit(node, 0, &[MAtom::F(v)], cur, ops, depth)?;
                    Ok(true)
                }
                (0, Some(MAtom::F(x))) => {
                    self.var_val.insert(node, *x);
                    self.emit(node, 0, msg, cur, ops, depth)?;
                    Ok(true)
                }
                (1, Some(MAtom::F(x))) => {
                    self.var_val.insert(node, *x);
                    Ok(true)
                }
                (0 | 1, _) => Ok(true),
                _ => Err(cerr(n, &format!("`__var` has no inlet {}", inlet))),
            }
        } else if nm == HV_IF {
            // cIf_onMessage (HvControlIf.c:24-41): inlet 0 -> outlet `k ? 1 : 0`
            // (the whole message); inlet 1 a float -> `k = (f != 0.0f)`.
            let k = *self.if_k.entry(node).or_insert(num(0) != 0.0);
            match inlet {
                0 => {
                    self.emit(node, if k { 1 } else { 0 }, msg, cur, ops, depth)?;
                    Ok(true)
                }
                1 => {
                    if let Some(MAtom::F(x)) = msg.first() {
                        self.if_k.insert(node, *x != 0.0);
                    }
                    Ok(true)
                }
                _ => Err(cerr(n, &format!("`__if` has no inlet {}", inlet))),
            }
        } else if nm.starts_with(HV_SWITCH) {
            // The generated cSwitchcase_*_onMessage (ControlSwitchcase.get_C_impl):
            // `msgIndex = 1` when element 0 hashes to "symbol"; route's `float`
            // first case wraps a lone float as `float <f>` for case 0; then the
            // first case whose hash equals msg_getHash(m, msgIndex) gets `m`, else
            // the default outlet (N) gets `m`.
            if inlet != 0 {
                return Err(cerr(n, "`__switchcase` has one inlet"));
            }
            let route = nm.ends_with(" route");
            let k = n.args.len();
            let first = match msg.first() {
                Some(a) => a,
                None => return Ok(true),
            };
            let idx = if atom_hash(first) == hv_hash_str("symbol") {
                1
            } else {
                0
            };
            if idx >= msg.len() {
                return Err(cerr(
                    n,
                    "a lone `symbol` atom into `sel` / `route` / `swap`: hvcc reads element 1 of a 1-element message (msg_getHash past the end, undefined)",
                ));
            }
            if route
                && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "float")
                && msg.len() == 1
                && matches!(msg[0], MAtom::F(_))
            {
                let w = vec![MAtom::Sym("float".to_string()), msg[0].clone()];
                self.emit(node, 0, &w, cur, ops, depth)?;
                return Ok(true);
            }
            let h = atom_hash(&msg[idx]);
            for (i, a) in n.args.iter().enumerate() {
                if case_hash(n, a)? == h {
                    self.emit(node, i, msg, cur, ops, depth)?;
                    return Ok(true);
                }
            }
            self.emit(node, k, msg, cur, ops, depth)?;
            Ok(true)
        } else if nm == HV_SLICE {
            // cSlice_onMessage (HvControlSlice.c:25-62), inlet 0.
            if inlet != 0 {
                return Err(cerr(n, "only inlet 0 of `__slice` is supported"));
            }
            let i = num(0) as i64;
            let len = num(1) as i64;
            let ne = msg.len() as i64;
            if i < ne {
                let mut x = ne - i;
                if len > 0 {
                    x = x.min(len);
                }
                let part = msg[i as usize..(i + x) as usize].to_vec();
                self.emit(node, 0, &part, cur, ops, depth)?;
            } else {
                self.emit(node, 1, &[MAtom::Bang], cur, ops, depth)?;
            }
            Ok(true)
        } else if nm == HV_PACK {
            // cPack_onMessage (HvControlPack.c:39-67): inlet 0 stores elements
            // min(N, len)-1 .. 0 (floats; a symbol becomes a HASH) and sends the
            // whole stored message; inlet j > 0 stores element 0 at j (a symbol:
            // `msg_getSymbol(m, 1)`, past the end of a 1-element message).
            let width = n.args.len();
            self.pack_vals.entry(node).or_insert_with(|| {
                (0..width)
                    .map(|i| MAtom::F(c_float_literal(num(i))))
                    .collect()
            });
            if inlet >= width {
                return Err(cerr(n, &format!("`pack` has no inlet {}", inlet)));
            }
            let sym_err = || {
                cerr(
                    n,
                    "a symbol into `pack` (hvcc stores a hash, or reads element 1 of the message) is not supported",
                )
            };
            if inlet == 0 {
                let upto = width.min(msg.len());
                for i in (0..upto).rev() {
                    match &msg[i] {
                        MAtom::F(v) => {
                            self.pack_vals.get_mut(&node).expect("pack")[i] = MAtom::F(*v)
                        }
                        // Cycle 72 (w1-fm8, BF-11): `case HV_MSG_SYMBOL: case HV_MSG_HASH: msg_setHash(o->msg,
                        // i, msg_getHash(m, i))` (quotes fm8-cycle72 [P1] [P2]): the element is stored as a HASH,
                        // which hvcc's print renders `0x%X` ([P4]). Lowered only when every successor of the pack
                        // is print-only (the stored hash then reaches nothing but a print hook, printed as its
                        // text); a cycle-52 hash atom keeps the refusal.
                        a @ (MAtom::Sym(_) | MAtom::Stop)
                            if hash_atom(a).is_none() && self.successors_print_only(node) =>
                        {
                            self.pack_vals.get_mut(&node).expect("pack")[i] =
                                MAtom::Sym(format!("0x{:X}", atom_hash(a)))
                        }
                        MAtom::Sym(_) | MAtom::Stop => return Err(sym_err()),
                        MAtom::Bang => {}
                    }
                }
                let out = self.pack_vals[&node].clone();
                self.emit(node, 0, &out, cur, ops, depth)?;
            } else {
                match msg.first() {
                    Some(MAtom::F(v)) => {
                        self.pack_vals.get_mut(&node).expect("pack")[inlet] = MAtom::F(*v)
                    }
                    // Cycle 44 (test_pack_symbol): `msg_setSymbol(o->msg, letIn,
                    // msg_getSymbol(m, 1))` — accepted only into a slot declared `s` /
                    // `symbol`, when element 1 exists and is a symbol (else hvcc reads
                    // past the end / a float's bits), and the pack's every successor
                    // is print-only (the symbol it then outputs is printed or dropped).
                    Some(MAtom::Sym(_)) | Some(MAtom::Stop)
                        if matches!(n.args.get(inlet), Some(Arg::Sym(s)) if s == "s")
                            && msg.get(1).and_then(sym_of).is_some()
                            && self.successors_print_only(node)
                            && self.list_fed.contains(&(node, inlet)) =>
                    {
                        return Err(cerr(
                            n,
                            "a symbol into a `pack` `s` slot that may come from a list object's \
                             buffer (hvcc stores only the pointer; that buffer can be freed later) \
                             is not supported",
                        ));
                    }
                    Some(MAtom::Sym(_)) | Some(MAtom::Stop)
                        if matches!(n.args.get(inlet), Some(Arg::Sym(s)) if s == "s")
                            && msg.get(1).and_then(sym_of).is_some()
                            && self.successors_print_only(node) =>
                    {
                        self.pack_vals.get_mut(&node).expect("pack")[inlet] = msg[1].clone()
                    }
                    Some(MAtom::Sym(_)) | Some(MAtom::Stop) => return Err(sym_err()),
                    _ => {}
                }
            }
            Ok(true)
        } else if nm == HV_UNUSED_INLET {
            Ok(true)
        } else if nm == HV_CAST_B {
            // HV_CAST_BANG (HvControlCast.c:22-26): any message -> a bang.
            if inlet != 0 {
                return Err(cerr(n, "`__cast_b` has one inlet"));
            }
            self.emit(node, 0, &[MAtom::Bang], cur, ops, depth)?;
            Ok(true)
        } else if nm == HV_RANDOM {
            // Cycle 47: cRandom_onMessage (HvControlRandom.c:27-46). Inlet 0, any
            // message: state = (u32)((u64 state * 279470273) % 4294967291), out
            // `(float)(state >> 9) * 0.00000011920929f`. Inlet 1, element 0 a float:
            // state = (hv_uint32_t) f. The initial state is hvcc's compile-time Python
            // seed (HLangRandom.reduce, unseeded): an output before a seed is refused.
            match inlet {
                0 => {
                    let st = match self.rand_state.get(&node) {
                        Some(s) => *s,
                        // Cycle 63 (B54): the build's seed for this box, when the caller supplied it.
                        None => match self
                            .syn_origin
                            .get(&node)
                            .and_then(|o| self.rand_init.get(&o.0))
                        {
                            Some(s) => *s,
                            None => return Err(cerr(n, RANDOM_SEED_REFUSAL)),
                        },
                    };
                    let (st, f) = random_step(st);
                    self.rand_state.insert(node, st);
                    self.emit(node, 0, &[MAtom::F(f)], cur, ops, depth)?;
                    Ok(true)
                }
                1 => {
                    if let Some(MAtom::F(f)) = msg.first() {
                        let s =
                            random_seed_of(*f).ok_or_else(|| cerr(n, RANDOM_SEED_RANGE_REFUSAL))?;
                        self.rand_state.insert(node, s);
                    }
                    Ok(true)
                }
                _ => Err(cerr(n, &format!("`__random` has no inlet {}", inlet))),
            }
        } else {
            Err(cerr(n, "unknown heavy primitive"))
        }
    }

    fn send_inner(
        &mut self,
        node: usize,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        let n = self.node(node)?;
        if depth > MAX_DEPTH_SIM {
            return Err(cerr(
                n,
                "control message recursion (a message loop) is not supported",
            ));
        }
        self.sends += 1;
        if self.sends > MAX_SENDS {
            return Err(cerr(
                n,
                &format!(
                    "more than {} control messages at compile time (a fan-out blow-up) is not \
                     supported",
                    MAX_SENDS
                ),
            ));
        }
        if self.prim(n, inlet, msg, cur, ops, depth)? {
            return Ok(());
        }
        if n.kind == NodeKind::Object {
            if let Some(op) = binop_of(&n.name) {
                return self.binop(n, op, inlet, msg, cur, ops, depth);
            }
            if let Some(op) = unop_of(&n.name) {
                return self.unop(n, op, inlet, msg, cur, ops, depth);
            }
            if let Some(v) = float_obj_value(n) {
                return self.float_var(n, v, inlet, msg, cur, ops, depth);
            }
            if is_bang_obj(n) {
                // `HV_CAST_BANG`: any message on its one inlet becomes a bang.
                if inlet != 0 {
                    return Err(cerr(
                        n,
                        &format!("`bang` has one inlet (no inlet {})", inlet),
                    ));
                }
                return self.emit(node, 0, &[MAtom::Bang], cur, ops, depth);
            }
        }
        if n.kind == NodeKind::Placeholder && n.name == "msg" {
            let allow = self.print_only.contains(&node);
            if let Some(org) = self.seq_origin.get(&node).copied() {
                // Cycle 41: hvcc's `cMsg_*_sendMessage` builds and sends each local
                // part in order (ControlMessage.get_C_impl: per part
                // `msg_init(m, len, msg_getTimestamp(n))`, `msg_setElementToFrom(m,
                // i, n, k-1)` for `$k`, then every receiver), only at the loadbang
                // instant.
                let on = self.node(org)?;
                if cur.is_some() {
                    return Err(cerr(on, SEQ_REFUSAL));
                }
                for part in split_msg(n)?.local {
                    let body = parse_msg_tokens(on, &part, allow)?;
                    let m = substitute(on, &body, msg)?;
                    self.emit(node, 0, &m, cur, ops, depth)?;
                }
                return Ok(());
            }
            let body = parse_msg_body_opts(n, allow)?;
            let m = substitute(n, &body, msg)?;
            if m.is_empty() {
                return Err(cerr(n, "an empty message box is not supported"));
            }
            return self.emit(node, 0, &m, cur, ops, depth);
        }
        if self.tq.is_some() && self.timed_send(n, inlet, msg, depth)? {
            return Ok(());
        }
        match n.name.as_str() {
            "t" | "trigger" => {
                let casts = if trigger_s_to_print(self.patch, &self.out, n) {
                    trigger_casts_s(n)?
                } else {
                    trigger_casts(n)?
                };
                for k in (0..casts.len()).rev() {
                    match casts[k] {
                        Cast::A => self.emit(node, k, msg, cur, ops, depth)?,
                        Cast::B => self.emit(node, k, &[MAtom::Bang], cur, ops, depth)?,
                        Cast::F => {
                            if let Some(MAtom::F(v)) = msg.first() {
                                self.emit(node, k, &[MAtom::F(*v)], cur, ops, depth)?;
                            }
                        }
                        Cast::S => {
                            if let Some(w) = cast_s(msg) {
                                self.emit(node, k, &w, cur, ops, depth)?;
                            }
                        }
                    }
                }
                Ok(())
            }
            "s" | "send" => {
                // Cycle 41: `cSend_*_sendMessage` calls the grouped receiver,
                // which calls every receiver's connections in hvcc's order.
                if cur.is_some() {
                    return Err(cerr(
                        n,
                        "a control send reached from a scheduled del bang is not supported (only \
                         the loadbang instant routes control buses)",
                    ));
                }
                let rs = self
                    .send_name
                    .get(&node)
                    .and_then(|nm| self.bus.get(nm))
                    .cloned()
                    .unwrap_or_default();
                for r in rs {
                    self.emit(r, 0, msg, cur, ops, depth)?;
                }
                Ok(())
            }
            "del" | "delay" => {
                let init_ms = del_arg_ms(n)?;
                let st = self.dels.entry(node).or_insert_with(|| DelSt {
                    ms: init_ms,
                    ..DelSt::default()
                });
                match st.owner {
                    None => st.owner = Some(cur),
                    Some(o) if o == cur => {}
                    Some(_) => {
                        return Err(cerr(
                            n,
                            "a del reached from more than one scheduled instant (a self-\
                             retriggering del / metro-like loop, or a del re-armed by a later \
                             del) is outside the static schedule",
                        ))
                    }
                }
                match inlet {
                    1 => {
                        if let Some(MAtom::F(v)) = msg.first() {
                            st.ms = *v;
                        }
                        Ok(())
                    }
                    0 => {
                        // Cycle 71 (B79): delay.pd's `__switchcase stop` skips a leading `symbol`
                        // (`[symbol stop(` takes the stop case); a lone `symbol` is refused.
                        let stop = del_is_stop(n, msg)?;
                        let st = self.dels.get_mut(&node).expect("del state");
                        if let Some(p) = st.pending.take() {
                            self.disp[p].1 = true; // cancelled (hv_cancelMessage)
                        }
                        if stop {
                            return Ok(());
                        }
                        if let Some(MAtom::F(v)) = msg.first() {
                            st.ms = *v;
                        }
                        let ms = st.ms;
                        let dfs = self.next_dfs.entry(cur).or_insert(0);
                        let d = Dispatch {
                            parent: cur,
                            dfs: *dfs,
                            del_node: node,
                            ms,
                            ops: Vec::new(),
                        };
                        *dfs += 1;
                        self.disp.push((d, false));
                        let id = self.disp.len() - 1;
                        self.dels.get_mut(&node).expect("del state").pending = Some(id);
                        if self.disp.len() > MAX_DISPATCHES * 4 {
                            return Err(cerr(n, "too many scheduled del bangs"));
                        }
                        Ok(())
                    }
                    _ => Err(cerr(n, &format!("del inlet {} is not supported", inlet))),
                }
            }
            "line~" => {
                if inlet > 1 {
                    return Err(cerr(n, &format!("line~ has no inlet {}", inlet)));
                }
                // sLine_onMessage ignores letIn (HvSignalLine.c:44-46).
                match (msg.first(), msg.get(1)) {
                    (Some(MAtom::F(v)), Some(MAtom::F(ms))) => ops.push(CtlOp::LineRamp {
                        node,
                        v: *v,
                        ms: *ms,
                    }),
                    (Some(MAtom::F(v)), _) => ops.push(CtlOp::LineJump { node, v: *v }),
                    (Some(MAtom::Stop), _) => ops.push(CtlOp::LineStop { node }),
                    _ => {} // a bang: msg_isFloat and compareSymbol(stop) both false
                }
                Ok(())
            }
            "phasor~" => {
                let mode = *self
                    .phasor_mode
                    .get(&node)
                    .expect("phasor~ with an edge has a mode");
                let v = match msg.first() {
                    Some(MAtom::F(v)) => *v,
                    _ => return Ok(()), // msg_isFloat false: ignored
                };
                match (inlet, mode) {
                    (1, _) => {
                        let phase = phasor_phase_bits(v).ok_or_else(|| {
                            cerr(
                                n,
                                &format!(
                                    "phase {} wraps to a value whose (uint32)(p * 2^32) is \
                                     undefined in C (non-finite or exactly 1.0)",
                                    v
                                ),
                            )
                        })?;
                        ops.push(CtlOp::PhasorPhase { node, phase });
                    }
                    (0, PhasorMode::Control) => ops.push(CtlOp::PhasorFreq { node, f: v }),
                    (0, PhasorMode::Signal) => unreachable!("rejected by validate"),
                    _ => return Err(cerr(n, &format!("phasor~ has no inlet {}", inlet))),
                }
                Ok(())
            }
            "sig~" => {
                // sVarf_onMessage (HvSignalVar.c:41-45): only a float element 0
                // updates `v` (HV_SIMD_NONE `o->v = k`, :31-32); bang / stop ignored.
                if let Some(MAtom::F(v)) = msg.first() {
                    ops.push(CtlOp::SigSet { node, v: *v });
                }
                Ok(())
            }
            "osc~" => {
                // libs/pd/osc~.pd: inlet 0 (`-~>`) -> @hv_obj phasor inlet 0, inlet
                // `phase` -> inlet 1; with no signal on inlet 0 it is hvcc's
                // `__phasor_k~f`, so the ops are the control phasor~'s.
                let v = match msg.first() {
                    Some(MAtom::F(v)) => *v,
                    _ => return Ok(()), // msg_isFloat false: ignored
                };
                match inlet {
                    0 => ops.push(CtlOp::PhasorFreq { node, f: v }),
                    _ => {
                        let phase = phasor_phase_bits(v).ok_or_else(|| {
                            cerr(
                                n,
                                &format!(
                                    "osc~ phase {} wraps to a value whose (uint32)(p * 2^32) \
                                     is undefined in C (non-finite or exactly 1.0)",
                                    v
                                ),
                            )
                        })?;
                        ops.push(CtlOp::PhasorPhase { node, phase });
                    }
                }
                Ok(())
            }
            "print" => {
                if cur.is_some() {
                    return Err(cerr(
                        n,
                        "a `print` reached from a scheduled del bang is not supported (only the \
                         loadbang instant is printed; its runtime timestamp is not modelled)",
                    ));
                }
                if inlet != 0 {
                    return Err(cerr(n, &format!("print has no inlet {}", inlet)));
                }
                ops.push(CtlOp::Print {
                    label: print_label(n)?,
                    atoms: msg.to_vec(),
                });
                Ok(())
            }
            _ => Err(cerr(
                n,
                "receives a control message but is not a supported control target (msg, t, \
                 del, line~, phasor~)",
            )),
        }
    }
}

/// Cycle 44: every (node, inlet) a message out of a `__list` (other than `list
/// length`, which outputs a fresh float) can reach through any control path
/// (edges in `#X connect` order, control buses).
fn list_fed_inlets(
    patch: &Patch,
    out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
) -> HashSet<(usize, usize)> {
    let succ = |node: usize| -> Vec<(usize, usize)> {
        if let Some(nm) = send_name.get(&node) {
            let mut v = Vec::new();
            for r in bus.get(nm).cloned().unwrap_or_default() {
                for ((s, _), d) in out.iter() {
                    if *s == r {
                        v.extend(d.iter().copied());
                    }
                }
            }
            return v;
        }
        out.iter()
            .filter(|((s, _), _)| *s == node)
            .flat_map(|(_, d)| d.iter().copied())
            .collect()
    };
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for n in &patch.nodes {
        if n.name == HV_LIST && !matches!(n.args.first(), Some(Arg::Sym(t)) if t == "length") {
            stack.extend(succ(n.index));
        }
    }
    while let Some(x) = stack.pop() {
        if seen.insert(x) {
            stack.extend(succ(x.0));
        }
    }
    seen
}

/// Cycle 39: the `msg` / `t` nodes whose EVERY outgoing control edge leads (via
/// further such nodes) to a `print`, with at least one edge — the only places a
/// symbol atom may travel. Least fixpoint, so a message loop is never included.
fn print_only_nodes(
    patch: &Patch,
    out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
    seq_origin: &HashMap<usize, usize>,
    timed: bool,
) -> HashSet<usize> {
    // Cycle 53: on the timed path of a patch with a signal -> control object, `snapshot~` (any
    // message only stores its timestamp [N2]), `threshold~` (inlet 0: always a no-op; inlet 1:
    // `msg_isFloat` [T3]) and `sig~` (`msg_isFloat` [O2]) never pass a symbol on.
    let sigctl = timed && has_sigctl(patch);
    // Cycle 40: a control binop is a symbol sink too (`msg_isFloat(m, 0)` false:
    // the message is dropped on either inlet), and it only ever outputs floats.
    let mut good: HashSet<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && (n.name == "print"
                    || binop_of(&n.name).is_some()
                    // Cycle 42: unops drop a symbol (`msg_isFloat(m, 0)` false; exp's
                    // `[min]` and wrap's `__cast_f` too) and `bang` turns it into a bang.
                    || unop_of(&n.name).is_some()
                    || is_bang_obj(n)
                    // Cycle 43: `__cast_b` turns a symbol into a bang; `__var` and
                    // `__pack` refuse a symbol at fold time (their inlet 1+ never
                    // forward), so a symbol cannot pass them silently.
                    || n.name == HV_CAST_B
                    || n.name == HV_PACK
                    || n.name == HV_UNUSED_INLET
                    // Cycle 44: `list length` outputs only a float.
                    || (n.name == HV_LIST
                        && matches!(n.args.first(), Some(Arg::Sym(t)) if t == "length"))
                    // Cycle 45 (timed path): `del` takes any symbol (`stop` clears, any
                    // other is the default case: a bang), `timer` replaces any message.
                    || (timed && matches!(n.name.as_str(), "del" | "delay" | "timer"))
                    // Cycle 47: `__random` outputs a fresh float on inlet 0 (any
                    // message) and ignores a non-float on inlet 1 (`msg_isFloat`).
                    || n.name == HV_RANDOM
                    // Cycle 50: `__tabread` drops a non-float on inlet 0 and takes a symbol on
                    // inlet 1 (`set`), outputting only floats; `__tabwrite` takes a symbol on
                    // inlet 2 and never sends; the length source outputs one float.
                    || n.name == HV_TABREAD
                    || n.name == HV_TABWRITE
                    || n.name == HV_TABLEN
                    || (sigctl
                        && (n.name == "sig~" || crate::pdparse::is_sigctl_class(&n.name))))
        })
        .map(|n| n.index)
        .collect();
    loop {
        let mut grew = false;
        for n in &patch.nodes {
            // Cycle 41: control sends / receives relay too; a send with no
            // receiver, a receive with no connection and a `,` / `;` box whose
            // local output is unconnected drop the message (vacuously print-only).
            let bus_obj = is_send_obj(n) || is_recv_obj(n);
            // Cycle 43: `__var` (forwards a list whose 2nd+ element may be a
            // symbol), `__if`, `__switchcase` and `__slice` forward the message.
            let relay = (n.kind == NodeKind::Placeholder && n.name == "msg")
                || (n.kind == NodeKind::Object && (n.name == "t" || n.name == "trigger"))
                || bus_obj
                || (n.kind == NodeKind::Object
                    && (n.name == HV_VAR
                        || n.name == HV_IF
                        || n.name.starts_with(HV_SWITCH)
                        || n.name == HV_SLICE
                        // Cycle 44: `__list` forwards (and tags) symbols.
                        || n.name == HV_LIST
                        // Cycle 45 (timed path): `pipe` schedules a copy of the whole
                        // message (`flush` / `clear` are its commands).
                        || (timed && n.name == "pipe")));
            if !relay || good.contains(&n.index) {
                continue;
            }
            let dsts = ctl_succ(patch, out, send_name, bus, n.index);
            let vacuous_ok = bus_obj || seq_origin.contains_key(&n.index);
            // A non-signal edge out of this node that `out` does not hold (an
            // input-less bng never is a dst; signal edges are refused) cannot
            // exist, so `out` is the node's whole fan-out.
            if (vacuous_ok || !dsts.is_empty()) && dsts.iter().all(|d| good.contains(d)) {
                good.insert(n.index);
                grew = true;
            }
        }
        if !grew {
            return good;
        }
    }
}

/// Cycle 47: the marker of a diagnostic for a shape hvcc rejects at generation too
/// (pd2hv / the hvcc stage), so pdlang's refusal is hvcc's own verdict.
pub const HVCC_REJECTS: &str = "hvcc rejects it too";

/// Cycle 62 (S5): a signal sub-patch with no signal object ([V14]).
pub const SIGSUB_ZERO_REFUSAL: &str =
    "this sub-patch holds no signal object (e.g. an `inlet~` wired \
     straight to an `outlet~`): hvcc leaves such a sub-graph out of the signal order \
     (HeavyGraph.does_process_signal) and its outlet~ delivers hvcc's zero buffer; pdlang does not \
     lower that silence (B-OP3 S5)";
/// Cycle 62 (S5): an `outlet~` with nothing connected inside, read by the parent.
pub const SIGSUB_EMPTY_OUTLET_REFUSAL: &str = "this sub-patch `outlet~` has no signal connection \
     inside its sub-patch: hvcc's parent reads its zero buffer there; pdlang does not lower that \
     silence (B-OP3 S5)";
/// Cycle 62 (S5): a message through a kept signal let.
pub const SIGSUB_MESSAGE_REFUSAL: &str = "a message through a signal sub-patch's `inlet~` / \
     `outlet~` is not lowered (B-OP3 S5 lowers its signal connections only)";
/// Cycle 62 (S5): a connection into an `inlet~` object from inside its own sub-patch.
pub const SIGSUB_INNER_INLET_REFUSAL: &str =
    "a connection into an `inlet~` object from inside its \
     own sub-patch is not lowered (B-OP3 S5)";

/// Cycle 62 (S5): the signal classes whose result depends on the ORDER signal objects run in (a
/// shared delay line, signal send / receive / throw / catch, a table read or written by signal):
/// hvcc runs a sub-graph at its own place in its parent's signal order ([V12] [V13]), which S5 does
/// not model, so one inside a signal sub-patch is refused.
const SIGSUB_ORDER_CLASSES: &[&str] = &[
    "delwrite~",
    "delread~",
    "delread4~",
    "vd~",
    "s~",
    "send~",
    "r~",
    "receive~",
    "throw~",
    "catch~",
    "tabwrite~",
    "tabread~",
    "tabread4~",
    "tabosc4~",
    "tabplay~",
    "tabreceive~",
    "tabsend~",
];

/// Cycle 66 (B74 (b)): the delay-line classes of [`SIGSUB_ORDER_CLASSES`] that ARE lowered inside a
/// signal sub-patch: `slice0` emits their reads and writes in hvcc's per-graph signal order
/// (`slice0::DelayPlan`, quotes fm2-cycle66) or refuses the shape with its cause.
pub const SIGSUB_DELAY_CLASSES: &[&str] = &["delwrite~", "delread~", "delread4~", "vd~"];

/// Cycle 71 (B-OP5 step 7, B74 (b)): the signal send / receive classes of [`SIGSUB_ORDER_CLASSES`] that ARE
/// lowered inside a signal sub-patch: `slice0::SendRecvPlan` resolves each `r~` with hvcc's per-graph order of
/// `__varread~f` against `__varwrite~f` (quotes fm7-cycle71 [R1]-[R13]) or refuses the shape with its cause.
pub const SIGSUB_SENDRECV_CLASSES: &[&str] = &["s~", "send~", "r~", "receive~"];

/// The Pd spelling of an S5 kept let (for diagnostics).
fn sig_let_pd_name(name: &str) -> &'static str {
    if name == crate::pdparse::SIG_LET_IN {
        "inlet~"
    } else {
        "outlet~"
    }
}

/// Cycle 62 (B72 = B-OP3 S5): refuse, with its cause, every signal sub-patch shape the S5
/// flattening keeps but pdlang does not lower. A patch with no S5 let (every patch the historical
/// front end parses) returns `Ok` at once, so no earlier diagnostic moves.
pub fn check_sig_subpatch(patch: &Patch) -> Result<(), String> {
    use crate::pdparse::{is_sig_let, SIG_LET_IN, SIG_LET_INNER_INLET, SIG_LET_OUT, SIG_LET_ZERO};
    if !patch.nodes.iter().any(|n| is_sig_let(&n.name)) {
        return Ok(());
    }
    let lerr = |n: &Node, what: &str| -> String {
        format!(
            "control: `{}` (node {}, in a sub-patch): {}",
            sig_let_pd_name(&n.name),
            n.index,
            what
        )
    };
    let node = |i: usize| patch.node(i);
    // A source / destination that carries a SIGNAL on this outlet / inlet of a let edge: a `~`
    // object other than the signal -> control classes (their outlets are messages), or a kept let.
    let sig_src = |i: usize, o: usize| -> bool {
        match node(i) {
            Some(s) if s.name == SIG_LET_IN || s.name == SIG_LET_OUT => o == 0,
            Some(s) => {
                s.kind == NodeKind::Object
                    && s.name.ends_with('~')
                    && !crate::pdparse::is_sigctl_class(&s.name)
                    && s.name != "env~"
            }
            None => false,
        }
    };
    let sig_dst = |i: usize| -> bool {
        node(i)
            .map(|d| d.kind == NodeKind::Object && (d.name.ends_with('~') || is_sig_let(&d.name)))
            .unwrap_or(false)
    };
    for n in patch.nodes.iter().filter(|n| is_sig_let(&n.name)) {
        let outs: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.src_node == n.index)
            .collect();
        let ins: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index)
            .collect();
        if n.name == SIG_LET_ZERO && !outs.is_empty() {
            return Err(lerr(n, SIGSUB_ZERO_REFUSAL));
        }
        if ins.iter().any(|e| e.dst_inlet == SIG_LET_INNER_INLET) {
            return Err(lerr(n, SIGSUB_INNER_INLET_REFUSAL));
        }
        if ins.iter().any(|e| !sig_src(e.src_node, e.src_outlet))
            || outs
                .iter()
                .any(|e| e.src_outlet != 0 || !sig_dst(e.dst_node))
        {
            return Err(lerr(n, SIGSUB_MESSAGE_REFUSAL));
        }
        if n.name == SIG_LET_OUT && ins.is_empty() && !outs.is_empty() {
            return Err(lerr(n, SIGSUB_EMPTY_OUTLET_REFUSAL));
        }
    }
    let inside = |n: &Node| {
        patch
            .nesting
            .get(&n.index)
            .map(|d| d.0 > 1)
            .unwrap_or(false)
    };
    if let Some(n) = patch.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && inside(n)
            && SIGSUB_ORDER_CLASSES.contains(&n.name.as_str())
            && !SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
            && !SIGSUB_SENDRECV_CLASSES.contains(&n.name.as_str())
    }) {
        return Err(cerr(
            n,
            "inside a signal sub-patch: hvcc runs a sub-graph at its own place in its parent's signal \
             order (HeavyGraph.order_signal_objects), which pdlang does not model for this \
             order-dependent class (B-OP3 S5)",
        ));
    }
    let dacs: Vec<&Node> = patch.nodes.iter().filter(|n| n.name == "dac~").collect();
    if dacs.len() > 2 {
        if let Some(n) = dacs.iter().find(|n| inside(n)) {
            return Err(cerr(
                n,
                "inside a signal sub-patch, in a patch with more than two `dac~`: hvcc sums the \
                 outputs in its signal order across sub-graphs, which pdlang does not model (B-OP3 S5)",
            ));
        }
    }
    Ok(())
}

/// Cycle 47: shapes hvcc rejects at generation that no earlier pdlang check names
/// (hvcc's expect-error vectors test_top_level_lets, test_extern_names_capitals):
/// - a top-level `inlet~` / `outlet~` (PdGraph.validate_configuration, `is_root`:
///   ERROR_NO_TOPLEVEL_SIGNAL_LETS, "Top-level graphs may not contain inlet~ or
///   outlet~ objects. Use adc~ and dac~.");
/// - two extern receivers of one kind (`r <name> @hv_param` = input parameter,
///   `@hv_event` = input event) whose names differ only in case
///   (compiler.py `check_extern_name_conflicts`: `v[0].upper() == u[0].upper()`).
pub fn check_hvcc_rejects(patch: &Patch) -> Result<(), String> {
    for n in &patch.nodes {
        // Cycle 62 (S5): a ROOT-canvas let also when the file is flattened (its nodes carry
        // nesting depth 1); a sub-patch let is kept under its internal `@let` class.
        if n.kind == NodeKind::Object
            && (n.name == "inlet~" || n.name == "outlet~")
            && patch
                .nesting
                .get(&n.index)
                .map(|d| d.0 <= 1)
                .unwrap_or(true)
        {
            return Err(cerr(
                n,
                &format!(
                    "top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and \
                     dac~): {} (ERROR_NO_TOPLEVEL_SIGNAL_LETS)",
                    HVCC_REJECTS
                ),
            ));
        }
    }
    for (tag, kind) in [
        ("@hv_param", "input parameter"),
        ("@hv_event", "input event"),
    ] {
        // hvcc sorts the list by name (`list.sort(key=lambda x: x[0])`) and reports
        // the first pair (i < j) whose upper-cased names are equal.
        let mut names: Vec<String> = patch
            .nodes
            .iter()
            .filter(|n| is_recv_obj(n))
            .filter(|n| matches!(n.args.get(1), Some(Arg::Sym(s)) if s == tag))
            .filter_map(|n| match n.args.first() {
                Some(Arg::Sym(s)) => Some(s.clone()),
                _ => None,
            })
            .collect();
        names.sort();
        names.dedup();
        for i in 0..names.len() {
            for j in i + 1..names.len() {
                if names[i].to_uppercase() == names[j].to_uppercase() {
                    return Err(format!(
                        "control: conflicting {} names `{}` and `{}` (extern names become \
                         capitalised enums; capital letters may not be the only difference): {}",
                        kind, names[i], names[j], HVCC_REJECTS
                    ));
                }
            }
        }
    }
    Ok(())
}

// ---- cycle 48 (w2-ctlstrict, B50): no box is dropped silently ----------------
//
// hvcc resolves EVERY `#X obj` box (PdParser.graph_from_file, quotes in
// harness/evidence/ctlstrict-cycle48/hvcc_quotes.txt): a user abstraction, then
// `libs/pd_converted`, `libs/heavy_converted`, `libs/pd`, `libs/heavy`, `libs/else`,
// `libs/cyclone`, `libs/<sub>/`, then `__PD_CLASSES` (+ the PdBinopObject spellings),
// then a float literal; anything else is `ERROR_UNKNOWN_OBJECT` ("Don't know how to
// parse object ..."), connected or not. pdlang lowered only what its signal walk
// (from `dac~`) and its control plan reach, so an unconnected box of a class it does
// not lower vanished (B50; cycle 47 test-loadbang printed a WRONG trace that way).

/// The class marker of the B50 diagnostic.
pub const B50_NOT_LOWERED: &str = "is not lowered by pdlang (an unconnected or unreachable box is \
     not dropped silently)";

/// pdlang's signal classes (the `slice0::resolve_edge` arms + its sinks).
const LOWERED_SIGNAL: &[&str] = &[
    "osc~",
    "phasor~",
    "line~",
    "sig~",
    // Cycle 53: the signal -> control objects (timed path).
    "snapshot~",
    "threshold~",
    "*~",
    "+~",
    "-~",
    "/~",
    "max~",
    "min~",
    "clip~",
    "wrap~",
    "lop~",
    "hip~",
    "noise~",
    "bp~",
    "abs~",
    "exp~",
    "q8_sqrt~",
    "mtof~",
    "dbtopow~",
    "dbtorms~",
    "ftom~",
    "powtodb~",
    "rmstodb~",
    "samphold~",
    "cos~",
    "sqrt~",
    "rpole~",
    "rzero~",
    "rzero_rev~",
    "biquad~",
    "cpole~",
    "czero~",
    "czero_rev~",
    // Cycle 69 (w1-fm5): libs/pd/vcf~.pd (slice0's `vcf~` composite).
    "vcf~",
    "r~",
    "receive~",
    "catch~",
    "delread~",
    "vd~",
    "delread4~",
    "dac~",
    "delwrite~",
    "throw~",
    "s~",
    "send~",
];

/// Cycle 72 (w1-fm8): a class pdlang lowers whose every outlet carries a SIGNAL (a [`LOWERED_SIGNAL`] class
/// other than the sinks and the signal -> control objects `snapshot~` / `threshold~` / `env~`).
pub fn is_signal_only_outlet_class(c: &str) -> bool {
    LOWERED_SIGNAL.contains(&c)
        && !matches!(
            c,
            "snapshot~" | "threshold~" | "env~" | "dac~" | "delwrite~" | "throw~" | "s~" | "send~"
        )
}

/// pdlang's control classes (static schedule, timed table, run-time queue, value
/// expansion, binops / unops). `bng` / `tgl` only without a send / receive name.
const LOWERED_CONTROL: &[&str] = &[
    "loadbang",
    "t",
    "trigger",
    "del",
    "delay",
    "bng",
    "print",
    "s",
    "send",
    "r",
    "receive",
    "+",
    "-",
    "*",
    "/",
    "div",
    "mod",
    "%",
    "<<",
    ">>",
    "&",
    "|",
    "==",
    "!=",
    "&&",
    "||",
    "<",
    "<=",
    ">",
    ">=",
    "max",
    "min",
    "pow",
    "atan2",
    "abs",
    "sin",
    "cos",
    "tan",
    "atan",
    "exp",
    "log",
    "sqrt",
    "wrap",
    "@hv_obj log2",
    "@hv_obj log10",
    "bang",
    "b",
    "f",
    "float",
    "symbol",
    "i",
    "int",
    "change",
    "moses",
    "sel",
    "select",
    "route",
    "spigot",
    "swap",
    "pack",
    "unpack",
    "clip",
    "mtof",
    "ftom",
    "dbtopow",
    "dbtorms",
    "powtodb",
    "rmstodb",
    "list",
    "until",
    "stripnote",
    "random",
    "makenote",
    "pipe",
    "timer",
    "metro",
    "line",
    "tgl",
    // Cycle 54: the MIDI input objects (libs/pd/<x>in.pd on the run-time queue path).
    "notein",
    "ctlin",
    "bendin",
    "pgmin",
    "touchin",
    "polytouchin",
    "midiin",
    "midirealtimein",
    // Cycle 55: the MIDI output objects (libs/pd/<x>out.pd on the run-time queue path).
    "noteout",
    "ctlout",
    "bendout",
    "pgmout",
    "touchout",
    "polytouchout",
];

/// Classes whose box is output-neutral in hvcc when it has NO connection (quoted):
/// `declare` (libs/pd/declare.pd: one comment; `#X declare` records, not boxes, add
/// search paths), `cnv` (libs/pd/cnv.pd: one comment), `block~` (PdParser: replaced by
/// a comment, WARNING_USELESS_OBJECT).
const NEUTRAL_UNCONNECTED: &[&str] = &["declare", "cnv", "block~"];

/// hvcc's class names at the pinned checkout (6fa166d): the files of `libs/pd` (117),
/// `libs/heavy` (3), `libs/heavy_converted` (1), `libs/else` (2) and `libs/cyclone`
/// (20; also spelled `else/…` / `cyclone/…` through `libs/<sub>/`), `__PD_CLASSES`
/// (PdParser.py:797-825) and `PdBinopObject.__PD_HEAVY_DICT` (PdBinopObject.py:28-77).
/// `hvcc_class_list_matches_checkout` re-derives it from the checkout.
pub const HVCC_CLASSES_LIBS: &[(&str, &[&str])] = &[
    (
        "pd",
        &[
            "abs",
            "abs~",
            "atan",
            "atan2",
            "b",
            "bang",
            "bang~",
            "bendin",
            "bendout",
            "biquad~",
            "bng",
            "bp~",
            "change",
            "clip",
            "clip~",
            "cnv",
            "cos",
            "cos~",
            "cpole~",
            "ctlin",
            "ctlout",
            "czero_rev~",
            "czero~",
            "dbtopow",
            "dbtopow~",
            "dbtorms",
            "dbtorms~",
            "declare",
            "del",
            "delay",
            "delread4~",
            "delread~",
            "delwrite~",
            "div",
            "env~",
            "exp",
            "exp~",
            "f",
            "float",
            "floatatom",
            "ftom",
            "ftom~",
            "hip~",
            "hradio",
            "hsl",
            "i",
            "int",
            "line",
            "line~",
            "list",
            "loadbang",
            "log",
            "lop~",
            "makenote",
            "metro",
            "midiin",
            "midiout",
            "midirealtimein",
            "moses",
            "mtof",
            "mtof~",
            "nbx",
            "noise~",
            "notein",
            "noteout",
            "osc~",
            "pgmin",
            "pgmout",
            "phasor~",
            "pipe",
            "poly",
            "polytouchin",
            "polytouchout",
            "powtodb",
            "powtodb~",
            "print",
            "q8_rsqrt~",
            "q8_sqrt~",
            "random",
            "rmstodb",
            "rmstodb~",
            "rpole~",
            "rsqrt~",
            "rzero_rev~",
            "rzero~",
            "samphold~",
            "samplerate~",
            "sig~",
            "sin",
            "snapshot~",
            "spigot",
            "sqrt",
            "sqrt~",
            "stripnote",
            "swap",
            "symbol",
            "symbolatom",
            "tabosc4~",
            "tabplay~",
            "tabread",
            "tabread4~",
            "tabread~",
            "tabwrite",
            "tabwrite~",
            "tan",
            "tgl",
            "threshold~",
            "timer",
            "touchin",
            "touchout",
            "until",
            "vcf~",
            "vd~",
            "vradio",
            "vsl",
            "wrap",
            "wrap~",
        ],
    ),
    ("heavy", &["conv~", "lorenz~", "pdnam~"]),
    ("heavy_converted", &["lorenz~"]),
    ("else", &["knob", "popmenu"]),
    (
        "cyclone",
        &[
            "acosh~",
            "acos~",
            "asinh~",
            "asin~",
            "atan2~",
            "atanh~",
            "atan~",
            "bitand~",
            "bitnot~",
            "bitor~",
            "bitsafe~",
            "bitxor~",
            "cartopol~",
            "cosh~",
            "cosx~",
            "poltocar~",
            "sinh~",
            "sinx~",
            "tanh~",
            "tanx~",
        ],
    ),
];

/// `__PD_CLASSES` keys + the PdBinopObject Pd spellings.
pub const HVCC_CLASSES_PY: &[&str] = &[
    "adc~", "dac~", "expr", "expr~", "inlet", "inlet~", "outlet", "outlet~", "pack", "pd", "route",
    "sel", "select", "t", "trigger", "table", "unpack", "s", "send", "s~", "send~", "throw~", "r",
    "receive", "r~", "receive~", "catch~", "+", "+~", "-", "-~", "*", "*~", "/", "/~", "mod", "%",
    "max", "max~", "min", "min~", "&", "&&", "|", "||", "==", "!=", "<", "<=", ">", ">=", "pow",
    "pow~", ">>", "<<",
];

/// `PdBinopObject.__PD_HEAVY_DICT_CYCLONE` (also spelled `cyclone/…`).
pub const HVCC_CLASSES_CYCLONE_BINOP: &[&str] = &[
    ">~",
    "greaterthan~",
    ">=~",
    "greaterthaneq~",
    "<~",
    "lessthan~",
    "<=~",
    "lessthaneq~",
    "==~",
    "equals~",
    "!=~",
    "notequals~",
];

/// Where hvcc finds `class` (a box class), if it knows it at all (ignoring user
/// abstractions, which the front end loads or refuses before lowering).
pub fn hvcc_class_source(class: &str) -> Option<String> {
    let (sub, base) = match class.split_once('/') {
        Some((s, b)) if s == "else" || s == "cyclone" => (Some(s), b),
        _ => (None, class),
    };
    for (dir, names) in HVCC_CLASSES_LIBS {
        if names.contains(&base) && sub.map(|s| s == *dir).unwrap_or(true) {
            let ext = if *dir == "heavy_converted" {
                "hv.json"
            } else {
                "pd"
            };
            return Some(format!("libs/{}/{}.{}", dir, base, ext));
        }
    }
    if (sub.is_none() && HVCC_CLASSES_PY.contains(&class))
        || (sub != Some("else") && HVCC_CLASSES_CYCLONE_BINOP.contains(&base))
    {
        return Some("PdParser.__PD_CLASSES / PdBinopObject".to_string());
    }
    None
}

/// Cycle 48 (B50): refuse every node of `patch` whose class pdlang does not lower
/// and whose box is not provably output-neutral in hvcc, wherever it sits
/// (connected, unconnected, unreachable). Called by `slice0` ONLY after every
/// other check accepted the patch, so no refused patch changes its diagnostic (B26).
/// ONE diagnostic, for the first such node in file order.
pub fn check_lowered_classes(patch: &Patch) -> Result<(), String> {
    check_lowered_classes_opts(patch, false)
}

/// `check_lowered_classes` with cycle 61's `adc~` (B66): `adc_ok` = the ctx ABI, which lowers
/// `adc~` (connected or not: an unconnected one still counts toward hvcc's input channels).
pub fn check_lowered_classes_opts(patch: &Patch, adc_ok: bool) -> Result<(), String> {
    check_lowered_classes_env(patch, adc_ok, false)
}

/// Cycle 64 (B70): [`check_lowered_classes_opts`]; `env_ok` = the run-time queue lowered this patch's `env~`s.
pub fn check_lowered_classes_env(patch: &Patch, adc_ok: bool, env_ok: bool) -> Result<(), String> {
    let touched = |i: usize| {
        patch
            .edges
            .iter()
            .any(|e| e.src_node == i || e.dst_node == i)
    };
    for n in &patch.nodes {
        if adc_ok && n.kind == NodeKind::Object && n.name == "adc~" {
            continue;
        }
        if env_ok && n.kind == NodeKind::Object && n.name == "env~" {
            continue;
        }
        let why: String = match n.kind {
            // `text` = pd2hv's comment; `restore` = a sub-canvas box (`pd NAME` /
            // `graph`) whose contents are nodes of their own, checked one by one.
            NodeKind::Placeholder if matches!(n.name.as_str(), "msg" | "text" | "restore") => {
                continue
            }
            NodeKind::Placeholder => {
                let hv = match n.name.as_str() {
                    "floatatom" | "symbolatom" => {
                        format!("hvcc knows the class (libs/pd/{}.pd)", n.name)
                    }
                    _ => format!("{} (\"Don't know how to parse line\")", HVCC_REJECTS),
                };
                format!("the `#X {}` record {}; {}", n.name, B50_NOT_LOWERED, hv)
            }
            NodeKind::Object if is_null_object(patch, n) => continue,
            // Cycle 62 (S5): a kept sub-patch signal let (check_sig_subpatch refused its other uses).
            NodeKind::Object if crate::pdparse::is_sig_let(&n.name) => continue,
            NodeKind::Object => {
                let c = n.name.as_str();
                let gui_named =
                    (c == "bng" && !bng_names_empty(n)) || (c == "tgl" && !tgl_names_empty(n));
                if !gui_named
                    && (LOWERED_SIGNAL.contains(&c)
                        || LOWERED_CONTROL.contains(&c)
                        // Cycle 56: the cyclone comparison / bitwise signal classes.
                        || crate::slice0::is_cyclone_signal_class(c)
                        || float_obj_value(n).is_some())
                {
                    continue;
                }
                // Cycle 50: a `tabread` / `tabwrite` of a declared table is lowered; one that
                // names no table keeps this check's text (hvcc rejects it too: "Cannot find
                // table named").
                if is_table_obj(n) && table_resolves(n, &table_defs(patch).unwrap_or_default()) {
                    continue;
                }
                if !touched(n.index)
                    && (NEUTRAL_UNCONNECTED.contains(&c) || (c == "table" && !n.args.is_empty()))
                {
                    continue;
                }
                if gui_named {
                    format!(
                        "a `{}` with a send / receive name {}; hvcc knows the class (libs/pd/{}.pd)",
                        c, B50_NOT_LOWERED, c
                    )
                } else if NEUTRAL_UNCONNECTED.contains(&c) || c == "table" {
                    format!(
                        "class `{}` {} except as an unconnected box{} (output-neutral in hvcc)",
                        c,
                        B50_NOT_LOWERED,
                        if c == "table" { " with a name" } else { "" }
                    )
                } else if c.is_empty() {
                    format!("an empty box with a connection {}", B50_NOT_LOWERED)
                } else if c.contains('$') {
                    format!(
                        "class `{}` {}; a `$` in a class name is resolved by hvcc (not checked here)",
                        c, B50_NOT_LOWERED
                    )
                } else {
                    match hvcc_class_source(c) {
                        Some(src) => format!(
                            "class `{}` {}; hvcc knows the class ({}), pdlang does not lower it yet",
                            c, B50_NOT_LOWERED, src
                        ),
                        None => format!(
                            "class `{}` {}; {} (ERROR_UNKNOWN_OBJECT: Don't know how to parse \
                             object \"{}\")",
                            c, B50_NOT_LOWERED, HVCC_REJECTS, c
                        ),
                    }
                }
            }
        };
        return Err(cerr(n, &why));
    }
    Ok(())
}

impl ControlPlan {
    /// Build the static schedule for `patch`. `Ok(None)`: the patch has no
    /// control at all (no msg / loadbang / t / del / bng / line~ and no edge into
    /// a phasor~) — every such patch is lowered exactly as before.
    pub fn build(patch: &Patch) -> Result<Option<ControlPlan>, String> {
        // Cycle 50: deep (finite) synchronous message recursion is simulated on a thread with
        // a large stack (MAX_DEPTH_SIM); the result is the same as on the caller's thread.
        // Cycle 76 (w1-fm12): a unit test's per-thread Rule I switch follows the build onto that thread.
        #[cfg(test)]
        let sw = RANGE_SWITCH_TEST.with(|c| c.get());
        std::thread::scope(|s| {
            match std::thread::Builder::new()
                .stack_size(CTL_STACK_BYTES)
                .spawn_scoped(s, move || {
                    #[cfg(test)]
                    RANGE_SWITCH_TEST.with(|c| c.set(sw));
                    Self::build_on_stack(patch)
                }) {
                Ok(h) => h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)),
                Err(e) => Err(format!(
                    "control: could not start the control-plan thread: {}",
                    e
                )),
            }
        })
    }

    fn build_on_stack(patch: &Patch) -> Result<Option<ControlPlan>, String> {
        // Cycle 47: shapes hvcc itself rejects at generation (its expect-error
        // vectors) are refused first, naming hvcc's cause.
        check_hvcc_rejects(patch)?;
        // Cycle 62 (B72 = B-OP3 S5): the signal sub-patch shapes S5 does not lower, each with its cause.
        check_sig_subpatch(patch)?;
        // Cycle 53: a sub-patch `inlet~` the front end kept (pdparse::splice_child): a message into
        // one with no signal connection and a connected left outlet.
        if let Some(n) = patch.nodes.iter().find(|n| {
            n.kind == NodeKind::Object && n.name == "inlet~" && patch.nesting.contains_key(&n.index)
        }) {
            return Err(cerr(n, SIGCTL_LET_ORDER_REFUSAL));
        }
        // Cycle 50: in a patch that uses control tables, every table declaration is checked as
        // hvcc builds it (a second table of one name, an `@hv_table` name that is not
        // [A-Za-z0-9_]+, a non-finite `#A` value are refused even where nothing reads that
        // table). A patch without a `tabread` / `tabwrite` / `#X array` is unchanged (its
        // `table` objects keep their earlier checks: B50, a bare vd~ table's).
        if uses_control_tables(patch) {
            table_defs(patch)?;
        }
        // Cycle 54 (B60 step 1): a patch with a MIDI input object is lowered on the run-time queue
        // path (its receives are host receivers), when its control part is decoupled from the
        // signal graph; every other patch keeps its path (no such object in any earlier row).
        // Cycle 55 (B60 step 2): so is a patch with a MIDI OUTPUT object (its extern sends are
        // host output calls); no earlier row has one but r54_04.
        let m_in = patch.nodes.iter().find(|n| is_midi_in_obj(n));
        if let Some(m) = m_in.or_else(|| patch.nodes.iter().find(|n| is_midi_out_obj(n))) {
            if !midi_decoupled(patch) {
                // A patch with a MIDI input object keeps cycle 54's text (B26).
                let why = if m_in.is_some() {
                    MIDI_SIGNAL_REFUSAL
                } else {
                    MIDI_OUT_SIGNAL_REFUSAL
                };
                return Err(cerr(m, why));
            }
            return build_queue(patch).map(|q| {
                Some(ControlPlan {
                    queue: Some(q),
                    ..ControlPlan::default()
                })
            });
        }
        // Cycle 58 (B60 step 3): a patch with a host parameter (an extern receive / send: `@hv_param`
        // / `@hv_event` / `@raw` / `@owl`) goes to the run-time queue path too, when its control part
        // is decoupled from the signal graph. hvcc's own errors on the declarations come first.
        if has_host_param(patch) {
            host_params(patch)?;
            // Cycle 59 (B67 = B60 step 4): a parameter (or any run-time queue value) may drive the
            // signal graph through a message-driven `sig~` (pd2hv's binop var, [P1]) or an `osc~`'s
            // frequency inlet; every other coupling keeps cycle 58's refusal (B26).
            if !param_coupling_ok_c67(patch) {
                // hvcc's own error first: a signal binop inlet fed by a signal AND a control edge is
                // HLangBinop's 'm' format (quotes paramsig-cycle59 [V2] lines 215-220: an ERROR).
                if let Some(n) = mixed_binop_inlet(patch) {
                    return Err(cerr(n, MIXED_INLET_REFUSAL));
                }
                let n = patch
                    .nodes
                    .iter()
                    .find(|n| matches!(extern_decl(n), Ok(Some(_))))
                    .expect("an extern node");
                // Cycle 67 (w1-fm3): the text names the first extern, not the cause; append the first
                // coupling the queue does not lower (B26: the prefix is unchanged).
                let cause = param_coupling_failures(patch)
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| "(no failing coupling found)".to_string());
                return Err(param_signal_refusal_with(n, &cause));
            }
            // Cycle 63 (B70): a coupling only the cycle-63 targets (`line~`, `bp~`'s centre frequency) allow:
            // a queue refusal reports the cycle-58 / 59 text unchanged (B26).
            if !param_coupling_ok_c62(patch) {
                let q = match check_lowered_classes_opts(patch, false) {
                    Ok(()) => build_queue(patch),
                    Err(ce) => Err(ce),
                };
                return match q {
                    Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                    Err(qe) => {
                        if let Some(n) = mixed_binop_inlet(patch) {
                            return Err(cerr(n, MIXED_INLET_REFUSAL));
                        }
                        let n = patch
                            .nodes
                            .iter()
                            .find(|n| matches!(extern_decl(n), Ok(Some(_))))
                            .expect("an extern node");
                        // Cycle 67 (w1-fm3): append the class check's / queue's own refusal (B26 prefix kept).
                        Err(param_signal_refusal_with(n, &qe))
                    }
                };
            }
            return build_queue(patch).map(|q| Some(queue_plan_with_signal_cells(patch, q)));
        }
        // Cycle 64 (B70): a patch whose every `env~` is connected and whose couplings the run-time queue lowers
        // (c64_queue_entry) goes to the queue FIRST: no such patch had a plan before (the static path refused
        // its env~, or engaged nothing and the class check refused it). If the queue refuses it, the flow below
        // runs unchanged and keeps its text (B26), with the queue's cause appended where the static path
        // names env~.
        if c64_queue_entry(patch) && check_lowered_classes_env(patch, false, true).is_ok() {
            if let Ok(q) = build_queue(patch) {
                return Ok(Some(queue_plan_with_signal_cells(patch, q)));
            }
        }
        // Cycle 45: the static (cycle-35..44) path first, unchanged. Only a patch it
        // refuses AND whose control part is timed and decoupled from the signal
        // graph tries the timed path; the static diagnostic is kept unless the
        // timed path refuses with one of its NEW diagnostics (B26: no row moves).
        match Self::build_mode(patch, false) {
            Ok(p) => Ok(p),
            Err(e) => {
                if !timed_eligible(patch) {
                    // Cycle 60 (B69 a): a patch with NO host parameter whose run-time control (a `metro`, `del`,
                    // control `line`, ...) reaches the signal graph only through the cycle-59 queue targets is lowered
                    // on the run-time queue exactly as a host-parameter patch is (hvcc lowers both the same: quotes
                    // queueops-cycle60 [X1], hvcc_gen_C.txt j44 vs j44b). Only a patch the STATIC path refused for its
                    // run-time timing; every other refusal keeps its text (B26).
                    if e.contains(STATIC_RUNTIME_TIMED_REFUSAL) && coupled_queue_eligible_c62(patch)
                    {
                        return match build_queue(patch) {
                            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                            Err(qe) if is_new_queue_refusal(&qe) => Err(format!(
                                "{}; the run-time control queue refuses it: {}",
                                e, qe
                            )),
                            Err(_) => Err(e),
                        };
                    }
                    // Cycle 63 (B54 / B70): a coupled patch the static path refused that the queue may now
                    // lower (a queue-driven `line~` / `bp~` centre frequency, or `random` with the build's
                    // seeds); any queue error keeps the static text unchanged (B26).
                    if c63_queue_entry(patch) {
                        // Cycle 70 (w1-fm6): a patch that enters ONLY for a queue-driven `vcf~` q (j69b) has the
                        // cycle-70 static text (VCF_Q_STATIC_REFUSAL), which names no cause of its own: the
                        // class check's / queue's true cause is appended. Every other entry keeps B26.
                        let vcf_only = c63_vcf_only_entry(patch);
                        // A plan whose patch the class check (B50, run after the plan by slice0) would refuse is
                        // not taken either: the static text stays (B26; an unconnected `env~` / `tabread` / named
                        // `bng` beside a queue-driven line~). `adc~` counts as unlowered here (conservative: the
                        // render ABI refuses it with its own text).
                        if let Err(ce) = check_lowered_classes_opts(patch, false) {
                            return Err(if vcf_only {
                                format!("{}; the run-time control queue refuses it: {}", e, ce)
                            } else {
                                e
                            });
                        }
                        return match build_queue(patch) {
                            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                            Err(qe) if vcf_only => Err(format!(
                                "{}; the run-time control queue refuses it: {}",
                                e, qe
                            )),
                            Err(_) => Err(e),
                        };
                    }
                    // Cycle 64 (B70): `env~` (signal -> control) on the run-time queue. Only a patch with a
                    // connected env~ whose every coupling the queue lowers reaches it; the static text stays the
                    // prefix and the queue's / class check's true cause is appended (the static text names env~,
                    // which is no longer the cause).
                    if c64_queue_entry(patch) {
                        if let Err(ce) = check_lowered_classes_env(patch, false, true) {
                            return Err(format!(
                                "{}; the run-time control queue refuses it: {}",
                                e, ce
                            ));
                        }
                        return match build_queue(patch) {
                            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                            Err(qe) => Err(format!(
                                "{}; the run-time control queue refuses it: {}",
                                e, qe
                            )),
                        };
                    }
                    // Cycle 70 (w1-fm6): the vcf~ q text names no cause of its own; name why the queue does not
                    // take the patch (the first coupling it does not lower, as cycle 67's unmask).
                    if e.contains(VCF_Q_STATIC_REFUSAL) {
                        let cause = if midi_decoupled(patch) {
                            "a MIDI object decouples the patch from the queue".to_string()
                        } else if let Some(n) = mixed_binop_inlet(patch) {
                            cerr(n, MIXED_INLET_REFUSAL)
                        } else {
                            param_coupling_failures(patch)
                                .into_iter()
                                .next()
                                .unwrap_or_else(|| "(no failing coupling found)".to_string())
                        };
                        return Err(format!(
                            "{}; the run-time control queue does not take this patch: {}",
                            e, cause
                        ));
                    }
                    return Err(e);
                }
                match Self::build_mode(patch, true) {
                    Ok(p) => Ok(p),
                    // Cycle 46: the run-time queue for what needs it. Its own refusals
                    // keep the cycle-45 text as the prefix (no corpus-errors row moves,
                    // B26) and name the new reason after it.
                    Err(te) if te.contains(TIMED_QUEUE_REFUSAL) => match build_queue(patch) {
                        Ok(q) => Ok(Some(ControlPlan {
                            queue: Some(q),
                            ..ControlPlan::default()
                        })),
                        Err(qe) if is_new_queue_refusal(&qe) => Err(format!(
                            "{}; the run-time control queue refuses it: {}",
                            te, qe
                        )),
                        Err(_) => Err(te),
                    },
                    Err(te) if is_new_timed_refusal(&te) => Err(te),
                    // Cycle 52: a static refusal that only says the static path cannot run a
                    // `list store` `send` (or its hash name) defers to the timed path's verdict.
                    Err(te) if static_ls_artifact(patch, &e) => Err(te),
                    Err(_) => Err(e),
                }
            }
        }
    }

    /// One mode (static / timed) of the plan. Cycle 52 (D102): a control receive with no
    /// in-patch sender is lowered as one that never fires (see [`HostLess`]); if the patch is
    /// refused anyway after such a receive was accepted, the receive's pre-cycle-52 refusal is
    /// reported instead (no corpus-errors row moves, B26), unless the refusal is one of the
    /// cycle-52 diagnostics ([`C52_NEW`]).
    fn build_mode(patch: &Patch, timed: bool) -> Result<Option<ControlPlan>, String> {
        let mut hl = HostLess::default();
        match Self::build_mode_core(patch, timed, &mut hl) {
            Ok(p) => Ok(p),
            Err(e) if C52_NEW.iter().any(|t| e.contains(t)) => Err(e),
            // A `list store` may feed the receive (its `send`): the real cause is reported.
            Err(e) if patch.nodes.iter().any(is_list_store) => Err(e),
            Err(e) => Err(hl.legacy.unwrap_or(e)),
        }
    }

    fn build_mode_core(
        patch: &Patch,
        timed: bool,
        hl: &mut HostLess,
    ) -> Result<Option<ControlPlan>, String> {
        let phasor_has_edge = |i: usize| patch.edges.iter().any(|e| e.dst_node == i);
        let engaged = patch.nodes.iter().any(|n| {
            is_engaging(n)
                || (n.kind == NodeKind::Object && n.name == "phasor~" && phasor_has_edge(n.index))
        });
        if !engaged {
            return Ok(None);
        }
        // Cycle 41: hvcc's `;` remote parts become new message boxes + sends
        // (`augment_remote`); its error, if any, is reported after the class
        // refusals below so no pre-existing diagnostic moves.
        let aug_res = augment_remote(patch);
        let senders: HashSet<String> = {
            let p = aug_res.as_ref().map(|(a, _)| a).unwrap_or(patch);
            p.nodes
                .iter()
                .filter(|n| is_send_obj(n))
                .filter(|n| p.edges.iter().any(|e| e.dst_node == n.index))
                .filter_map(|n| bus_name(n).ok())
                .collect()
        };
        // Cycle 43: value objects observed only through `print` are lowered; the
        // rest keep their refusal text (B26).
        let defs = if uses_control_tables(patch) {
            table_defs(patch)?
        } else {
            Vec::new()
        };
        // Cycle 53: on the timed path a patch with a signal -> control object lowers the messages
        // into `sig~` / `snapshot~` / `threshold~` (timed_eligible admitted only those couplings).
        let sigctl = timed && has_sigctl(patch);
        let observable = observable_values(
            aug_res.as_ref().map(|(a, _)| a).unwrap_or(patch),
            &defs,
            sigctl,
        );
        // Refused classes anywhere in a control patch (section 5). Cycle 41: an
        // `r` / `receive` whose name has an internal sender is an internal control
        // bus (hvcc `group_control_receivers`); without one it stays host input.
        let unconnected = |i: usize| {
            !patch
                .edges
                .iter()
                .any(|e| e.src_node == i || e.dst_node == i)
        };
        for n in &patch.nodes {
            if (is_value_obj(n) || is_table_obj(n)) && observable.contains(&n.index) {
                continue;
            }
            // Cycle 50: a named, unconnected `table` is a declaration (table_defs).
            if n.kind == NodeKind::Object
                && n.name == "table"
                && !n.args.is_empty()
                && unconnected(n.index)
            {
                continue;
            }
            // Cycle 50: a `tabread` / `tabwrite` with no arg names hvcc's own verdict
            // (hvcc's expect-error vector test_tabread_no_args).
            if is_table_obj(n) && n.args.is_empty() {
                return Err(cerr(
                    n,
                    &format!(
                        "`{}` needs a table name (pd2hv: \"There is a missing required argument \
                         named \\\"table\\\"\", ERROR_MISSING_REQUIRED_ARGUMENT); {}",
                        n.name, HVCC_REJECTS
                    ),
                ));
            }
            // Cycle 47: a fed `tgl` without names, observed through `print`, is
            // libs/pd/tgl.pd (an input-less one keeps the host-input refusal, B26).
            if n.name == "tgl" && observable.contains(&n.index) {
                continue;
            }
            if is_recv_obj(n) {
                let name = bus_name(n)?;
                if senders.contains(&name) {
                    continue;
                }
                // A `;` remote part that could not be built may be its sender.
                if let Err(e) = &aug_res {
                    return Err(e.clone());
                }
                // Cycle 52 (D102): no in-patch `s` sender. hvcc keeps it as a receiver the host
                // may address by hash (scheduleMessageForReceiver); the only run-time-named
                // in-patch send is `list store`'s `send` (HvControlList.c cList_store_send),
                // whose names the compile-time simulation knows exactly (static path: a `send`
                // refuses; timed path: every name sent is recorded). So it never fires in any
                // run pdlang can make (no host message input, B60). A receive whose output can
                // reach a signal object keeps its refusal (not measured).
                if !raw_reaches_signal(patch, n.index) {
                    if hl.legacy.is_none() {
                        if let Some(why) = refused_reason_m(n, timed) {
                            hl.legacy = Some(cerr(n, why));
                        }
                    }
                    if !hl.recv.iter().any(|(_, m)| *m == name) {
                        hl.recv.push((n.index, name));
                    }
                    continue;
                }
            }
            if let Some(why) = refused_reason_m(n, timed) {
                return Err(cerr(n, why));
            }
        }
        let (aug, origin) = aug_res?;
        // Cycle 52: `symbol <word>` feeding only `list store` messages (the hash names a
        // `send` receiver, test_list_store2) is hvcc's hash-valued `__var` (see symhash_ok).
        let aug = symhash_rewrite(aug);
        // Cycle 43: splice in every lowered value object's expansion; the others
        // (and every fed `bng` not observed through `print`) stay as they are, so
        // their pre-cycle-43 diagnostics fire below unchanged.
        let skip: HashSet<usize> = aug
            .nodes
            .iter()
            .filter(|n| {
                (is_value_obj(n)
                    || is_table_obj(n)
                    || (n.kind == NodeKind::Object && (n.name == "bng" || n.name == "tgl")))
                    && !observable.contains(&n.index)
            })
            .map(|n| n.index)
            .collect();
        let (exp, syn_origin) = expand_values(&aug, &skip)?;
        // Cycle 63 (B54): the build seeds belong to the user `random` boxes, which the expansion replaces.
        let rand_init = random_seed_map(patch)?;
        let patch = &exp;
        let node = |i: usize| {
            patch
                .node(i)
                .ok_or_else(|| format!("control: edge endpoint node {} not found", i))
        };
        // Edge classification + section-5 checks.
        let mut out: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
        let mut phasor_mode: HashMap<usize, PhasorMode> = HashMap::new();
        for e in &patch.edges {
            let s = node(e.src_node)?;
            let d = node(e.dst_node)?;
            if !is_signal_obj(s)
                && e.src_node == e.dst_node
                && !(s.name == "del" || s.name == "delay")
            {
                // B37 (cycle 41): hvcc fails at generation on a control object
                // connected to its own inlet (hv2ir `HeavyLangObject.py`
                // `replace_connection`: ValueError ... is not in list). A `del`
                // feeding itself keeps its pre-cycle-41 self-retrigger refusal
                // (row herr35_h10_self_retrigger, B26).
                return Err(cerr(
                    s,
                    &format!(
                        "is connected to its own inlet (outlet {} -> inlet {}): hvcc fails at \
                         generation on a control self-connection, so it is not supported",
                        e.src_outlet, e.dst_inlet
                    ),
                ));
            }
            if is_send_obj(s) {
                return Err(cerr(s, "a control send has no outlet"));
            }
            if is_recv_obj(d) {
                return Err(cerr(
                    d,
                    "a connection into a control receive (setting its name) is not supported",
                ));
            }
            if is_send_obj(d) && e.dst_inlet != 0 {
                // pd2hv PdSendObject.validate_configuration: "Connections to the
                // right inlet of a send object are not supported."
                return Err(cerr(
                    d,
                    "a connection into the right inlet of a control send is not supported \
                     (hvcc: a name should be given)",
                ));
            }
            // Cycle 53: a signal -> control object's outlets are MESSAGE outlets; its left inlet
            // takes a signal and messages, `threshold~`'s right inlet messages only.
            let s_sigctl = sigctl && crate::pdparse::is_sigctl_class(&s.name);
            let d_sigctl = sigctl && crate::pdparse::is_sigctl_class(&d.name);
            if is_signal_obj(s) && !s_sigctl {
                if d_sigctl && e.dst_inlet != 0 {
                    return Err(cerr(d, SIGCTL_INLET_REFUSAL));
                }
                if !is_signal_obj(d) {
                    return Err(format!(
                        "control: signal edge from `{}` (node {}) into the control object `{}` \
                         (node {}) inlet {}: control that reads a signal is outside the static \
                         loadbang schedule",
                        s.name, s.index, d.name, d.index, e.dst_inlet
                    ));
                }
                if d.name == "line~" {
                    return Err(format!(
                        "control: signal edge from `{}` (node {}) into `line~` (node {}) inlet \
                         {}: line~ takes only control messages",
                        s.name, s.index, d.index, e.dst_inlet
                    ));
                }
                if d.name == "phasor~" && e.dst_inlet == 0 {
                    phasor_mode.insert(d.index, PhasorMode::Signal);
                }
                continue;
            }
            // A control (message) edge.
            if !is_ctl_supported_m(s, timed) {
                return Err(cerr(
                    s,
                    "is not a supported control source (loadbang, msg, t, del, bng)",
                ));
            }
            if s.name == "bng" {
                // an input-less bng never fires: its edges carry nothing.
                continue;
            }
            if d.name == "sig~" || d.name == "osc~" {
                // Cycle 36: sig~ (`__var~f`, one inlet) and osc~ (inlet 0 =
                // frequency, inlet 1 = phase of its `__phasor_k~f`).
                let n_in = if d.name == "sig~" { 1 } else { 2 };
                if e.dst_inlet >= n_in {
                    return Err(format!(
                        "control: message edge from `{}` (node {}) into `{}` (node {}) inlet {}: \
                         {} has {} inlet(s) in hvcc",
                        s.name, s.index, d.name, d.index, e.dst_inlet, d.name, n_in
                    ));
                }
            } else if d_sigctl {
                let n_in = if d.name == "snapshot~" { 1 } else { 2 };
                if e.dst_inlet >= n_in {
                    return Err(cerr(d, TIMED_INLET_REFUSAL));
                }
            } else if d.name == "vcf~" && e.dst_inlet == 2 {
                // Cycle 70 (w1-fm6): vcf~ inlet 2 is libs/pd vcf~.pd's CONTROL `inlet q` ([C1]-[C3]), not a
                // signal inlet: say so (the generic text below called vcf~ "signal-only", judge cycle 69).
                return Err(format!(
                    "control: message edge from `{}` (node {}) into `vcf~` (node {}) inlet 2: {}",
                    s.name, s.index, d.index, VCF_Q_STATIC_REFUSAL
                ));
            } else if is_signal_obj(d) && d.name != "line~" && d.name != "phasor~" {
                return Err(format!(
                    "control: message edge from `{}` (node {}) into the signal-only object `{}` \
                     (node {}) inlet {}: a message edge into a signal-only object is not \
                     supported",
                    s.name, s.index, d.name, d.index, e.dst_inlet
                ));
            }
            if !is_signal_obj(d) && !is_ctl_supported_m(d, timed) {
                return Err(cerr(d, "is not a supported control target"));
            }
            if d.name == "loadbang" || d.name == "bng" {
                return Err(cerr(
                    d,
                    "a loadbang / bng with an input (runtime input) is not supported",
                ));
            }
            // Cycle 40: control fan-out in hvcc's order = `#X connect` file order
            // (pd2hv `PdGraph` appends each connection; hv2ir
            // `HeavyLangObject.add_connection` appends and `replace_connection`
            // keeps the outlet order through every reduction; ir2c emits one call
            // per outlet connection in that order — DESIGN-control-runtime sec. 6).
            out.entry((e.src_node, e.src_outlet))
                .or_default()
                .push((e.dst_node, e.dst_inlet));
        }
        // phasor~ modes; message edges into a signal-rate phasor~'s inlet 0.
        for e in &patch.edges {
            let s = node(e.src_node)?;
            let d = node(e.dst_node)?;
            if d.name != "phasor~" || is_signal_obj(s) || s.name == "bng" {
                continue;
            }
            match phasor_mode.get(&d.index) {
                Some(PhasorMode::Signal) if e.dst_inlet == 0 => {
                    return Err(cerr(
                        d,
                        "messages into the frequency inlet of a signal-rate phasor~ are not \
                         supported",
                    ))
                }
                Some(_) => {}
                None => {
                    phasor_mode.insert(d.index, PhasorMode::Control);
                }
            }
        }
        let loadbangs: Vec<&Node> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "loadbang")
            .collect();
        // Cycle 47: a loadbang of a libs/pd expansion (makenote.pd's own) is not the
        // user's: the "more than one loadbang" rule counts the user's only, as before.
        let user_lbs: Vec<&Node> = loadbangs
            .iter()
            .copied()
            .filter(|n| !syn_origin.contains_key(&n.index))
            .collect();
        // Cycle 49 (w1-abstractions2): several user loadbangs (sub-canvases, abstraction
        // instances) are lowered in hvcc's order. Each loadbang is libs/pd/loadbang.pd =
        // `r __hv_init \$1` (+ `@hv_arg \$1 priority int 0`): a creation arg would SET the
        // receiver's priority (PdReceiveObject.__init__: `int(self.obj_args[1])`), so with
        // more than one loadbang an arg is refused (not modelled).
        if loadbangs.len() > 1 {
            if let Some(u) = user_lbs.iter().find(|n| !n.args.is_empty()) {
                return Err(cerr(u, LOADBANG_PRIORITY_ARG_REFUSAL));
            }
            // priority `depth * 1000 - instance` orders by depth first ONLY while two
            // instance numbers differ by < 1000. pd2hv counts one instance per
            // receive-family object, and every such object is (or is expanded from) one
            // node here (the only libs/pd class with more, poly.pd, is not lowered), so
            // fewer than 1000 nodes keeps every difference < 1000.
            if patch.nodes.len() >= 1000 {
                return Err(cerr(
                    user_lbs.first().unwrap_or(&loadbangs[0]),
                    LOADBANG_1000_REFUSAL,
                ));
            }
        }
        // hvcc fires every `__hv_init` receiver by priority `depth * 1000 - instance`,
        // DESCENDING (PdReceiveObject.to_hv: "deeper receivers fire first. Receivers on
        // the same level fire in the order of instantiation"; HeavyGraph
        // `receivers.sort(key=priority, reverse=True)`). A library's loadbang is one
        // canvas deeper than the object that instantiated it. `instance` = pd2hv's global
        // PdReceiveObject construction counter, i.e. TEXT order with every sub-canvas and
        // every inlined abstraction instance read at its own position (PdParser builds a
        // sub-canvas / abstraction when it reaches it) = the nesting serial here. A
        // library loadbang at the user loadbang's depth stays refused (cycle 47).
        let depth_of = |i: usize| patch.nesting.get(&i).map(|d| d.0).unwrap_or(1);
        let serial_of = |i: usize| patch.nesting.get(&i).map(|d| d.1).unwrap_or(i);
        let lb_depth = |n: &Node| match syn_origin.get(&n.index) {
            Some((org, _)) => depth_of(*org) + 1,
            None => depth_of(n.index),
        };
        let lb_serial = |n: &Node| match syn_origin.get(&n.index) {
            Some((org, _)) => serial_of(*org),
            None => serial_of(n.index),
        };
        for u in &user_lbs {
            if let Some(l) = loadbangs
                .iter()
                .find(|l| syn_origin.contains_key(&l.index) && lb_depth(l) == lb_depth(u))
            {
                let (org, on) = syn_origin[&l.index].clone();
                return Err(format!(
                    "control: `{}` (node {}): {}",
                    on, org, LIB_LOADBANG_TIE_REFUSAL
                ));
            }
        }
        let mut loadbangs = loadbangs;
        loadbangs.sort_by_key(|n| (std::cmp::Reverse(lb_depth(n)), lb_serial(n)));
        for n in &patch.nodes {
            if n.kind != NodeKind::Object {
                continue;
            }
            match n.name.as_str() {
                "bng" if !bng_names_empty(n) => {
                    return Err(cerr(
                        n,
                        "a bng with a send/receive name is runtime host input / control output",
                    ))
                }
                "line~" if !n.args.is_empty() => {
                    return Err(cerr(n, "line~ creation arguments are not supported"))
                }
                "t" | "trigger" => {
                    if trigger_s_to_print(patch, &out, n) {
                        trigger_casts_s(n)?;
                    } else {
                        trigger_casts(n)?;
                    }
                }
                "del" | "delay" => {
                    let ms = del_arg_ms(n)?;
                    if timed {
                        timed_ms_ok(n, ms)?;
                    }
                }
                "pipe" if timed => {
                    let ms = pipe_arg_ms(n)?;
                    timed_ms_ok(n, ms)?;
                }
                "timer" if timed && !n.args.is_empty() => {
                    return Err(cerr(n, TIMED_TIMER_ARGS));
                }
                "snapshot~" if sigctl && !n.args.is_empty() => {
                    return Err(cerr(n, SIGCTL_ARGS_REFUSAL));
                }
                "threshold~" if sigctl => {
                    thr_args(n)?;
                }
                nm if binop_of(nm).is_some() => {
                    binop_arg(n, binop_of(nm).expect("binop"))?;
                }
                // Cycle 42: hvcc's unop abstractions (`libs/pd/abs.pd` ...) have no
                // `\$1`, so an arg would be dropped silently: not verified, refused.
                nm if unop_of(nm).is_some() && !n.args.is_empty() => {
                    return Err(cerr(
                        n,
                        "a control unop takes no creation arg in hvcc (its libs/pd abstraction \
                         has no `$1`), so one is not supported",
                    ));
                }
                _ => {}
            }
        }
        // Cycle 41: internal control buses. Every `s`/`send` name, and per name
        // its receivers in hvcc's call order: `group_control_receivers` sorts the
        // receivers by `priority` DESCENDING (`receivers.sort(key=lambda x:
        // x.args["priority"], reverse=True)`), with pd2hv's default priority
        // `(parent_graph.get_depth() * 1000) - instance` (PdReceiveObject.to_hv:
        // "deeper receivers fire first. Receivers on the same level fire in the
        // order of instantiation"). In one flat canvas that is FILE order.
        let mut send_name: HashMap<usize, String> = HashMap::new();
        let mut bus: HashMap<String, Vec<usize>> = HashMap::new();
        for n in &patch.nodes {
            if is_send_obj(n) {
                send_name.insert(n.index, bus_name(n)?);
            } else if is_recv_obj(n) {
                bus.entry(bus_name(n)?).or_default().push(n.index);
            }
        }
        // Deeper canvases first, then file (instantiation) order; a flat patch
        // has no nesting entries and keeps node-index = file order.
        let rank = |i: usize| match patch.nesting.get(&i) {
            Some((d, s)) => (std::cmp::Reverse(*d), *s),
            None => (std::cmp::Reverse(1), i),
        };
        for v in bus.values_mut() {
            v.sort_by_key(|i| rank(*i));
        }
        // Cycle 45: an unbounded (self-rearming) timed stream is refused first.
        if timed {
            check_self_rearming(patch, &out, &send_name, &bus)?;
        }
        // Message boxes with `,` / `;` (and the boxes their `;` parts became),
        // each mapped to the original box (named in diagnostics).
        let mut seq_origin: HashMap<usize, usize> = origin.clone();
        for n in &patch.nodes {
            if is_seq_msg(n) {
                seq_origin.insert(n.index, n.index);
            }
        }
        // A `,` / `;` message whose output can reach a signal object (line~,
        // phasor~, sig~, osc~) keeps the pre-cycle-41 refusal (TASKS 41.2 item 1).
        {
            let mut seqs: Vec<(usize, usize)> = seq_origin.iter().map(|(a, b)| (*b, *a)).collect();
            seqs.sort_unstable();
            for (org, start) in seqs {
                if reaches_signal(patch, &out, &send_name, &bus, start) {
                    return Err(cerr(node(org)?, SEQ_REFUSAL));
                }
            }
        }
        let print_only = print_only_nodes(patch, &out, &send_name, &bus, &seq_origin, timed);
        for n in &patch.nodes {
            if n.kind == NodeKind::Placeholder && n.name == "msg" {
                let allow = print_only.contains(&n.index);
                match seq_origin.get(&n.index) {
                    Some(org) => {
                        let on = node(*org)?;
                        for part in split_msg(n)?.local {
                            parse_msg_tokens(on, &part, allow)?;
                        }
                    }
                    None => {
                        parse_msg_body_opts(n, allow)?;
                    }
                }
            }
            if n.kind == NodeKind::Object && n.name == "print" {
                print_label(n)?;
            }
        }
        // hvcc's `HLangBinop.reduce`: `has_inlet_connection_format("cc")` (a
        // control connection on BOTH inlets) -> the stateful `__add`; `"c_"` ->
        // the constant `__add_k`. `div` is `libs/pd/div.pd`, whose `__intdiv` is
        // always the stateful form (its two abstraction inlets are wired).
        let binop_stateful: HashSet<usize> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object)
            .filter_map(|n| binop_of(&n.name).map(|op| (n, op)))
            .filter(|(n, op)| {
                binop_always_stateful(*op)
                    || patch
                        .edges
                        .iter()
                        .any(|e| e.dst_node == n.index && e.dst_inlet == 1)
            })
            .map(|(n, _)| n.index)
            .collect();
        let list_fed = list_fed_inlets(patch, &out, &send_name, &bus);
        // Cycle 53: at most one `snapshot~` and one `threshold~`; a `threshold~` bang reaches only
        // prints (directly or through bng's `__cast_b`), collected in hvcc's call order.
        let sigctl_plan = if sigctl {
            let of = |c: &str| -> Vec<&Node> {
                patch
                    .nodes
                    .iter()
                    .filter(|n| n.kind == NodeKind::Object && n.name == c)
                    .collect()
            };
            let (snaps, thrs) = (of("snapshot~"), of("threshold~"));
            // Cycle 56: several `snapshot~`s on the root canvas are ordered as hvcc's signal
            // functions (`snapshot_signal_order`); a nested one next to another, or a second
            // `threshold~`, keeps the cycle-53 refusal (B26).
            let nested = |n: &&Node| n.index >= NESTED_INDEX_BASE;
            if (snaps.len() > 1 && snaps.iter().any(nested)) || thrs.len() > 1 {
                return Err(cerr(
                    if thrs.len() > 1 {
                        thrs[1]
                    } else {
                        snaps.iter().copied().find(nested).unwrap_or(snaps[1])
                    },
                    SIGCTL_MANY_REFUSAL,
                ));
            }
            let snaps = snapshot_signal_order(patch, &snaps);
            let thr = match thrs.first() {
                None => None,
                Some(t) => {
                    let (t_val, t_deb, r_val, r_deb) = thr_args(t)?;
                    let mut outs: [Vec<String>; 2] = [Vec::new(), Vec::new()];
                    for (k, labels) in outs.iter_mut().enumerate() {
                        fn walk(
                            patch: &Patch,
                            out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
                            from: (usize, usize),
                            t: &Node,
                            labels: &mut Vec<String>,
                            depth: usize,
                        ) -> Result<(), String> {
                            if depth > MAX_DEPTH {
                                return Err(cerr(t, SIGCTL_THR_OUT_REFUSAL));
                            }
                            for (d, di) in out.get(&from).cloned().unwrap_or_default() {
                                let dn = patch
                                    .node(d)
                                    .ok_or_else(|| cerr(t, SIGCTL_THR_OUT_REFUSAL))?;
                                if dn.kind == NodeKind::Object && dn.name == "print" && di == 0 {
                                    labels.push(print_label(dn)?);
                                } else if dn.name == HV_CAST_B && di == 0 {
                                    walk(patch, out, (d, 0), t, labels, depth + 1)?;
                                } else {
                                    return Err(cerr(t, SIGCTL_THR_OUT_REFUSAL));
                                }
                            }
                            Ok(())
                        }
                        walk(patch, &out, (t.index, k), t, labels, 0)?;
                    }
                    Some(ThrPlan {
                        node: t.index,
                        t_val,
                        t_deb,
                        r_val,
                        r_deb,
                        outs,
                    })
                }
            };
            Some(SigCtl { snaps, thr })
        } else {
            None
        };
        let mut sim = Sim {
            patch,
            out,
            send_name,
            bus,
            seq_origin,
            binop_k: HashMap::new(),
            binop_stateful,
            var_val: HashMap::new(),
            if_k: HashMap::new(),
            pack_vals: HashMap::new(),
            lists: HashMap::new(),
            rand_state: HashMap::new(),
            rand_init,
            list_deep: HashMap::new(),
            list_active: HashSet::new(),
            list_fed,
            syn_origin,
            sends: 0,
            print_only,
            phasor_mode: phasor_mode.clone(),
            dels: HashMap::new(),
            disp: Vec::new(),
            next_dfs: HashMap::new(),
            tq: if timed { Some(TState::default()) } else { None },
            tables: defs
                .iter()
                .map(|d| (d.name.clone(), d.init.clone()))
                .collect(),
            tab_cur: HashMap::new(),
            tab_x: HashMap::new(),
            sigctl,
            snap_k: sigctl_plan
                .as_ref()
                .map(|s| s.snaps.iter().enumerate().map(|(k, n)| (*n, k)).collect())
                .unwrap_or_default(),
        };
        let mut root_ops = Vec::new();
        for lb in &loadbangs {
            sim.emit(lb.index, 0, &[MAtom::Bang], None, &mut root_ops, 0)?;
        }
        let mut ls_sent: std::collections::BTreeSet<String> = Default::default();
        let timed_plan = if timed {
            if !root_ops.is_empty() {
                return Err("control: the timed path produced a signal update (internal)".into());
            }
            let (tp, sent) = explore_timed(sim.clone())?;
            ls_sent = sent;
            Some(tp)
        } else {
            None
        };
        // Every dispatch, in creation order (parents first). A del's state is
        // touched from one dispatch only, so this order cannot change any value.
        let mut k = 0;
        while k < sim.disp.len() {
            if !sim.disp[k].1 {
                let dn = sim.disp[k].0.del_node;
                if let Some(st) = sim.dels.get_mut(&dn) {
                    if st.pending == Some(k) {
                        st.pending = None; // cDelay_clearExecutingMessage
                    }
                }
                let mut ops = Vec::new();
                sim.emit(dn, 0, &[MAtom::Bang], Some(k), &mut ops, 0)?;
                sim.disp[k].0.ops = ops;
            }
            k += 1;
        }
        // Compact the cancelled entries away.
        let mut remap: Vec<Option<usize>> = vec![None; sim.disp.len()];
        let mut dispatches = Vec::new();
        for (i, (d, cancelled)) in sim.disp.iter().enumerate() {
            if *cancelled {
                continue;
            }
            let mut d = d.clone();
            d.parent = d
                .parent
                .map(|p| remap[p].expect("a live dispatch's parent is live"));
            remap[i] = Some(dispatches.len());
            dispatches.push(d);
        }
        if dispatches.len() > MAX_DISPATCHES {
            return Err(format!(
                "control: {} scheduled del bangs: more than the {} supported",
                dispatches.len(),
                MAX_DISPATCHES
            ));
        }
        let lines: Vec<usize> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "line~")
            .map(|n| n.index)
            .collect();
        let mut phasors: Vec<(usize, PhasorMode)> = phasor_mode.into_iter().collect();
        phasors.sort_unstable_by_key(|p| p.0);
        // Cycle 36: message-driven sig~ / osc~ (a message edge from a firing
        // control source; an input-less bng carries nothing).
        let msg_driven = |i: usize| {
            patch.edges.iter().any(|e| {
                e.dst_node == i
                    && patch
                        .node(e.src_node)
                        .map(|s| !is_signal_obj(s) && s.name != "bng")
                        .unwrap_or(false)
            })
        };
        let mut oscs = Vec::new();
        let mut sigs = Vec::new();
        for n in &patch.nodes {
            if n.kind != NodeKind::Object || !msg_driven(n.index) {
                continue;
            }
            match n.name.as_str() {
                "osc~" => oscs.push(n.index),
                "sig~" => {
                    let k = match n.args.as_slice() {
                        [] => 0.0,
                        [Arg::Num(v)] => c_float_literal(*v),
                        _ => {
                            return Err(cerr(
                                n,
                                "a message-driven sig~ needs no creation arg or one number",
                            ))
                        }
                    };
                    sigs.push((n.index, k));
                }
                _ => {}
            }
        }
        Ok(Some(ControlPlan {
            root_ops,
            dispatches,
            lines,
            phasors,
            oscs,
            sigs,
            timed: timed_plan,
            queue: None,
            sigctl: sigctl_plan,
            warnings: hl
                .recv
                .iter()
                .filter(|(_, name)| !ls_sent.contains(name))
                .map(|(i, name)| {
                    // A GUI's generated receive names the GUI box (desugar_gui's body tag).
                    let (cls, at) = match patch.node(*i) {
                        Some(n) if n.body.len() == 3 && n.body[0] == GUI_GEN_TAG => {
                            (n.body[1].clone(), n.body[2].clone())
                        }
                        Some(n) => (n.name.clone(), i.to_string()),
                        None => ("r".to_string(), i.to_string()),
                    };
                    format!(
                        "pdlang: warning: control: `{}` (node {}): receive `{}` has no in-patch \
                         sender; host message input is not implemented (B60), so it never fires",
                        cls, at, name
                    )
                })
                .collect(),
        }))
    }

    /// The drive mode of a `phasor~` node (`None`: no incoming edge).
    pub fn phasor_mode(&self, node: usize) -> Option<PhasorMode> {
        self.phasors.iter().find(|p| p.0 == node).map(|p| p.1)
    }

    /// Every op of the plan (root first, then dispatches in order).
    pub fn all_ops(&self) -> impl Iterator<Item = &CtlOp> {
        self.root_ops
            .iter()
            .chain(self.dispatches.iter().flat_map(|d| d.ops.iter()))
    }

    /// Reference implementation of the runtime order for one sample rate
    /// (unit tests + docs): per dispatch its timestamp, then the dispatch
    /// indices in delivery order. Mirrors the IR emitted by `slice0`.
    pub fn order_at(&self, sr: f64) -> (Vec<u32>, Vec<usize>) {
        let ts: Vec<u32> = {
            let mut ts = vec![0u32; self.dispatches.len()];
            for (i, d) in self.dispatches.iter().enumerate() {
                let p = d.parent.map(|p| ts[p]).unwrap_or(0);
                ts[i] = p.wrapping_add(ms2samples(d.ms, sr));
            }
            ts
        };
        let mut rank: Vec<Option<u32>> = vec![None; self.dispatches.len()];
        let mut order = Vec::new();
        for r in 0..self.dispatches.len() {
            let mut best: Option<(u32, u32, u32, usize)> = None;
            for (i, d) in self.dispatches.iter().enumerate() {
                if rank[i].is_some() {
                    continue;
                }
                let pr = match d.parent {
                    None => 0,
                    Some(p) => match rank[p] {
                        Some(x) => x,
                        None => continue,
                    },
                };
                let key = (ts[i], pr, d.dfs, i);
                if best
                    .map(|b| (key.0, key.1, key.2) < (b.0, b.1, b.2))
                    .unwrap_or(true)
                {
                    best = Some(key);
                }
            }
            let b = best.expect("a dispatch is always eligible");
            rank[b.3] = Some(r as u32 + 1);
            order.push(b.3);
        }
        (ts, order)
    }
}

/// Cycle 47: one `cRandom_onMessage` inlet-0 step (HvControlRandom.c:32-33):
/// `state = (hv_uint32_t)(((unsigned long long) state * 279470273UL) % 4294967291UL)`,
/// output `((float)(state >> 9)) * 0.00000011920929f` (the C literal rounded to
/// binary32, one f32 multiply). Returns (new state, output).
pub fn random_step(state: u32) -> (u32, f32) {
    let s = ((state as u64 * 279_470_273u64) % 4_294_967_291u64) as u32;
    let f = ((s >> 9) as f32) * c_float_literal(0.000_000_119_209_29);
    (s, f)
}

/// Cycle 47: `(hv_uint32_t) msg_getFloat(m, 0)` (HvControlRandom.c:40): truncation
/// toward zero; `None` where C leaves it undefined (NaN, integral part outside u32).
pub fn random_seed_of(f: f32) -> Option<u32> {
    if f.is_nan() || f <= -1.0 || f >= 4_294_967_296.0 {
        return None;
    }
    Some(f.trunc() as u32)
}

/// hvcc's `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0)`
/// (HeavyContext.hpp:39) — the reference for the IR's init arithmetic.
pub fn ms2samples(ms: f32, sr: f64) -> u32 {
    let m = if ms > 0.0 { ms } else { 0.0 }; // fmaxf(0, ms): NaN -> 0
    (m as f64 * sr / 1000.0) as u32
}

// ===========================================================================
// Cycle 45 (task 45.1, B19 step 8): the TIMED static class.
//
// docs/DESIGN-control-timed.md section 6 step 1, spec `harness/control_timed_model.py`.
// A control part that has `del` / `pipe` / `timer` dispatches reaching `print` (and
// the value objects folded since cycle 39-44), with no self-rearming delay and no
// coupling to the signal graph, has a FINITE message history rooted at the
// loadbang. Every message VALUE is a compile-time constant except `timer`'s
// (`(float) ts` / `samplerate`), but every TIMESTAMP is a sum of
// `(hv_uint32_t)(fmaxf(0, ms) * sr / 1000.0)` terms (HeavyContext.hpp:39), so the
// ORDER of the queue (HvMessageQueue.c: by ts, FIFO on ties) can depend on the
// run-time sample rate. pdlang therefore runs hvcc's queue HERE, with symbolic
// timestamps (a multiset of ms terms), and FORKS on every comparison it cannot
// decide for all sample rates. The result is a decision tree over `sum(x) <= sum(y)`
// guards whose leaves are complete print traces; `pdlang_init` evaluates the guards
// for the run-time sr and stores the chosen leaf's event table, and
// `pdlang_process` delivers each event when `now` reaches its timestamp
// (docs/STATE-ABI.md 4m-4q, docs/DESIGN-control-runtime.md section 13).
// ===========================================================================

/// hvcc's `__HV_DELAY_MAX_MESSAGES` (HvControlDelay.h:20).
pub const HV_DELAY_SLOTS: usize = 8;
/// Upper bound on the decision tree's leaves (sample-rate-dependent orderings).
pub const MAX_TIMED_LEAVES: usize = 64;
/// Upper bound on print events in one trace (one ctx table entry each).
pub const MAX_TIMED_EVENTS: usize = 256;
/// Upper bound on queue dispatches along one path (a blow-up guard; a finite
/// history is guaranteed by the self-rearming check).
pub const MAX_TIMED_DISPATCHES: usize = 1024;
/// The largest timestamp total (ms) accepted: `sum * 192 kHz / 1000 < 2^32`, so
/// no timestamp or `(hv_uint32_t)` conversion wraps at any sr <= 192 kHz.
pub const TIMED_MAX_TOTAL_MS: f64 = 4294967295.0 / 192.0;

/// NEW diagnostics of the timed path (each a unique phrase, `is_new_timed_refusal`).
pub const TIMED_QUEUE_REFUSAL: &str = "needs hvcc's run-time message queue (a periodic `metro`, \
     a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered \
     yet (the static timed table covers only a finite message history)";
pub const TIMED_SLOTS_REFUSAL: &str = "more than 8 messages pending on one delay (hvcc's \
     `__delay` has 8 slots and `hv_assert`s on a ninth) is not supported";
pub const TIMED_FLUSH_REFUSAL: &str = "a message flushed out of this delay reaches the same \
     delay again during the flush (hvcc's NOTE in HvControlDelay.c: its closing memclear orphans \
     what was just scheduled) is not supported";
pub const TIMED_TS_REFUSAL: &str = "a timed message whose timestamp can reach 2^32 samples \
     (hvcc's hv_uint32_t timestamps wrap) is not supported";
pub const TIMED_MS_REFUSAL: &str = "a non-finite delay time on the timed path (hvcc's \
     `(hv_uint32_t)` conversion of it is undefined) is not supported";
pub const TIMED_TIMER_OUT: &str = "a `timer` output that reaches anything but a `print` inlet \
     directly is not lowered (its value is computed at init from the run-time sample rate)";
pub const TIMED_TIMER_ARGS: &str = "a `timer` creation arg is dropped by hvcc (libs/pd/timer.pd \
     has no `$1`): not verified, so it is not supported";
pub const TIMED_PIPE_ARGS: &str = "a `pipe` with more than one creation arg (Pd's typed pipe; \
     hvcc's libs/pd/pipe.pd keeps only `$1`) is not supported";
pub const TIMED_BOUND_REFUSAL: &str = "the timed schedule is too large to tabulate (more \
     sample-rate-dependent orderings, print events or dispatches than pdlang's static table \
     holds) and needs the run-time queue";
pub const TIMED_INLET_REFUSAL: &str = "has no such inlet on the timed path";

const TIMED_NEW: [&str; 13] = [
    TIMED_QUEUE_REFUSAL,
    TIMED_SLOTS_REFUSAL,
    TIMED_FLUSH_REFUSAL,
    TIMED_TS_REFUSAL,
    TIMED_MS_REFUSAL,
    TIMED_TIMER_OUT,
    TIMED_TIMER_ARGS,
    TIMED_PIPE_ARGS,
    TIMED_BOUND_REFUSAL,
    TIMED_INLET_REFUSAL,
    // Cycle 47: reported from the timed path too (makenote / random in a timed patch).
    RANDOM_SEED_REFUSAL,
    RANDOM_SEED_RANGE_REFUSAL,
    LIB_LOADBANG_TIE_REFUSAL,
];

/// Cycle 47: a `random` output that depends on hvcc's compile-time seed.
pub const RANDOM_SEED_REFUSAL: &str = "a `random` that outputs before a `seed` message has set \
     its state: hvcc seeds every `__random` at compile time with Python's unseeded \
     `random.uniform(-2147483647, 2147483648)` (HLangRandom.reduce), a different value on every \
     build, so that output cannot be reproduced";
/// Cycle 47: `o->state = (hv_uint32_t) msg_getFloat(m, 0)` (HvControlRandom.c:40) is
/// undefined in C unless the float's integral part fits a `hv_uint32_t`.
pub const RANDOM_SEED_RANGE_REFUSAL: &str = "a `random` seed whose `(hv_uint32_t)` conversion \
     is undefined in C (NaN, or not in (-1, 2^32)), so it is not supported";
/// Cycle 49: `symbol <word>` initialises hvcc's `__var` with `cVar_init_s` (a hash).
pub const SYMBOL_HASH_ARG_REFUSAL: &str = "a `symbol` whose creation arg is a symbol: hvcc's \
     `__var` stores it as a hash (cVar_init_s, HV_MSG_HASH) and outputs that hash, which pdlang \
     does not lower, so it is not supported (a numeric arg is lowered)";
/// Cycle 49: a loadbang creation arg sets its `__hv_init` receiver's priority.
pub const LOADBANG_PRIORITY_ARG_REFUSAL: &str =
    "a loadbang with a creation arg (libs/pd/loadbang.pd \
     passes it to `r __hv_init` as the receiver's PRIORITY) next to another loadbang: the order it \
     sets is not modelled, so it is not supported";
/// Cycle 49: hvcc's `depth * 1000 - instance` priority stops ordering by depth past 1000 receivers.
pub const LOADBANG_1000_REFUSAL: &str = "several loadbangs in a patch of 1000 or more objects: \
     hvcc's receiver priority `depth * 1000 - instance` may then order a shallower loadbang first, \
     which pdlang does not model, so it is not supported";
/// Cycle 47: a libs/pd abstraction's loadbang at the user loadbang's canvas depth.
pub const LIB_LOADBANG_TIE_REFUSAL: &str = "its libs/pd abstraction has a loadbang at the same \
     canvas depth as the patch's own loadbang: hvcc orders the two by pd2hv's receiver instance \
     counter (PdReceiveObject priority `depth * 1000 - instance`), which pdlang does not model, \
     so it is not supported";

fn is_new_timed_refusal(e: &str) -> bool {
    TIMED_NEW.iter().any(|t| e.contains(t)) || SIGCTL_NEW.iter().any(|t| e.contains(t))
}

/// The timed classes of a patch (any one makes it a candidate).
fn is_timed_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(
            n.name.as_str(),
            "del" | "delay" | "pipe" | "timer" | "metro" | "line"
                // Cycle 47: libs/pd/makenote.pd contains a `pipe`.
                | "makenote"
        )
}

/// Cycle 45: a patch the timed path may lower: it has a timed object and its
/// control part is DECOUPLED from the signal graph (no edge between a signal
/// object and a control object, either way), as the model's control-only subset.
/// Cycle 52: a `list store` makes a patch a candidate too (its `send` is lowered only on
/// the timed path, whose events can be deferred to the next process() call).
fn timed_eligible(patch: &Patch) -> bool {
    let sigctl = has_sigctl(patch);
    if !sigctl
        && !patch
            .nodes
            .iter()
            .any(|n| is_timed_obj(n) || is_list_store(n))
    {
        return false;
    }
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => {
                is_signal_obj(s) == is_signal_obj(d)
                    // Cycle 53: the signal -> control coupling (and only it): a message into a
                    // `sig~` / `snapshot~` / `threshold~`, a signal -> control object's message outlet.
                    || (sigctl
                        && !is_signal_obj(s)
                        && (d.name == "sig~" || crate::pdparse::is_sigctl_class(&d.name)))
                    || (sigctl && crate::pdparse::is_sigctl_class(&s.name) && !is_signal_obj(d))
            }
            _ => false,
        })
}

/// Cycle 53: `threshold~`'s creation args as `sSchmitt_init` stores them [T1 T3]: `$1..$4` =
/// trigValue, trigDebounce, restValue, restDebounce (`@hv_arg` default 0, C float literals);
/// the dead times clamped `>= 0`. A dead time whose `(int)(deb * sr / 1000)` overflows an int at
/// 192 kHz is C UB in hvcc: refused.
fn thr_args(n: &Node) -> Result<(f32, f32, f32, f32), String> {
    if n.args.len() > 4 {
        return Err(cerr(n, SIGCTL_ARGS_REFUSAL));
    }
    let mut v = [0.0f32; 4];
    for (i, a) in n.args.iter().enumerate() {
        match a {
            Arg::Num(x) => v[i] = c_float_literal(*x),
            _ => return Err(cerr(n, SIGCTL_ARGS_REFUSAL)),
        }
    }
    let t_deb = v[1].max(0.0);
    let r_deb = v[3].max(0.0);
    for d in [t_deb, r_deb] {
        // NaN or >= 2^31 - 1 samples at 192 kHz: refused.
        let fits = (d as f64 * 192000.0 / 1000.0).partial_cmp(&2147483647.0)
            == Some(std::cmp::Ordering::Less);
        if !fits {
            return Err(cerr(n, SIGCTL_DEB_REFUSAL));
        }
    }
    Ok((v[0], t_deb, v[2], r_deb))
}

/// Cycle 56: the first node index of a flattened sub-canvas (pdparse `SUB_BASE`): a node below
/// it is on the root canvas.
const NESTED_INDEX_BASE: usize = crate::pdparse::SUB_BASE;

/// Cycle 56 (w1-cyclone): hvcc's order of the `snapshot~` signal functions [N4]. hv2ir
/// `HeavyGraph.order_signal_objects`: for every LEAF of the graph (an object with no outgoing
/// connection) in object order, `get_parent_order` = a post-order walk over each inlet's
/// connections (inlet order, connection order), each object placed once; `__hv_sample_f` runs
/// in that order. pdlang applies it to the flattened patch: leaves in node-index order (root
/// file order), parents by (inlet, `#X connect` order). Only root-canvas `snapshot~`s reach here
/// when there are several (`NESTED_INDEX_BASE`).
fn snapshot_signal_order(patch: &Patch, snaps: &[&Node]) -> Vec<usize> {
    let want: HashSet<usize> = snaps.iter().map(|n| n.index).collect();
    let mut nodes: Vec<usize> = patch.nodes.iter().map(|n| n.index).collect();
    nodes.sort_unstable();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut order: Vec<usize> = Vec::new();
    for &leaf in &nodes {
        if patch.edges.iter().any(|e| e.src_node == leaf) {
            continue;
        }
        // iterative post-order over parents
        let mut stack: Vec<(usize, bool)> = vec![(leaf, false)];
        while let Some((x, done)) = stack.pop() {
            if done {
                if want.contains(&x) {
                    order.push(x);
                }
                continue;
            }
            if !seen.insert(x) {
                continue;
            }
            stack.push((x, true));
            let mut ins: Vec<(usize, usize, usize)> = patch
                .edges
                .iter()
                .enumerate()
                .filter(|(_, e)| e.dst_node == x)
                .map(|(i, e)| (e.dst_inlet, i, e.src_node))
                .collect();
            ins.sort_unstable();
            // pushed in reverse so the first inlet's first connection is walked first
            for (_, _, p) in ins.into_iter().rev() {
                if !seen.contains(&p) {
                    stack.push((p, false));
                }
            }
        }
    }
    for n in snaps {
        if !order.contains(&n.index) {
            order.push(n.index);
        }
    }
    order
}

/// Cycle 53: does the patch hold a signal -> control object (`snapshot~`, `threshold~`)?
fn has_sigctl(patch: &Patch) -> bool {
    patch
        .nodes
        .iter()
        .any(|n| n.kind == NodeKind::Object && crate::pdparse::is_sigctl_class(&n.name))
}

/// Cycle 70 (w1-fm6): a q message into `vcf~`'s control inlet 2 outside the run-time control queue.
pub const VCF_Q_STATIC_REFUSAL: &str = "the q inlet of `vcf~` is a control inlet (libs/pd vcf~.pd `inlet \
     q`); pdlang lowers a q message only on the run-time control queue (cycle 69 / 70), not on the static \
     loadbang schedule";

/// Cycle 53: the NEW diagnostics of the signal -> control objects (reported as they are, B26).
pub const SIGCTL_MANY_REFUSAL: &str =
    "more than one `snapshot~` / more than one `threshold~` in a \
     patch: the order of their outputs within one sample follows hvcc's signal-function order, \
     which pdlang does not model (cycle 53)";
pub const SIGCTL_SNAP_OUT_REFUSAL: &str = "a `snapshot~` output that reaches anything but a \
     `print` inlet directly: its value is a run-time signal sample (cycle 53, like `timer`)";
pub const SIGCTL_THR_OUT_REFUSAL: &str = "a `threshold~` output that reaches anything but `print` \
     (directly or through a `bng`): its bangs are run-time signal events (cycle 53)";
pub const SIGCTL_ARGS_REFUSAL: &str = "creation args of a signal -> control object that hvcc's \
     libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most \
     four numbers)";
pub const SIGCTL_DEB_REFUSAL: &str = "a `threshold~` dead time whose `(int)(ms * sr / 1000)` \
     overflows an int at some sample rate <= 192 kHz (C undefined behaviour in hvcc)";
pub const SIGCTL_INLET_REFUSAL: &str = "a signal into a signal -> control object inlet other \
     than its left (signal) inlet";
pub const SIGCTL_LET_ORDER_REFUSAL: &str = "a message into a sub-patch `inlet~` that has no signal \
     connection while its left outlet is connected: whether hvcc sends the message there is not modelled \
     (cycle 53, probe p53e: it did not)";
const SIGCTL_NEW: [&str; 7] = [
    SIGCTL_LET_ORDER_REFUSAL,
    SIGCTL_MANY_REFUSAL,
    SIGCTL_SNAP_OUT_REFUSAL,
    SIGCTL_THR_OUT_REFUSAL,
    SIGCTL_ARGS_REFUSAL,
    SIGCTL_DEB_REFUSAL,
    SIGCTL_INLET_REFUSAL,
];

/// `refused_reason`, with the timed path's classes: `pipe` / `timer` are lowered,
/// `metro` / control `line` get the NEW run-time-queue diagnostic.
fn refused_reason_m(n: &Node, timed: bool) -> Option<&'static str> {
    if timed && n.kind == NodeKind::Object {
        match n.name.as_str() {
            "pipe" | "timer" => return None,
            // Cycle 53: lowered on the timed path (only a patch timed_eligible admits reaches it).
            "snapshot~" | "threshold~" => return None,
            "metro" | "line" => return Some(TIMED_QUEUE_REFUSAL),
            _ => {}
        }
    }
    refused_reason(n)
}

fn is_ctl_supported_m(n: &Node, timed: bool) -> bool {
    is_ctl_supported(n)
        || (timed
            && n.kind == NodeKind::Object
            && matches!(
                n.name.as_str(),
                "pipe" | "timer" | "snapshot~" | "threshold~"
            ))
}

/// `pipe`'s delay (libs/pd/pipe.pd `@hv_arg \$1 delay float 0`).
fn pipe_arg_ms(n: &Node) -> Result<f32, String> {
    match n.args.as_slice() {
        [] => Ok(0.0),
        [Arg::Num(v)] => Ok(c_float_literal(*v)),
        [Arg::Sym(_)] => Err(cerr(n, "the pipe delay arg is not a number")),
        _ => Err(cerr(n, TIMED_PIPE_ARGS)),
    }
}

fn timed_ms_ok(n: &Node, ms: f32) -> Result<(), String> {
    if !ms.is_finite() {
        return Err(cerr(n, TIMED_MS_REFUSAL));
    }
    Ok(())
}

/// A `del` / `pipe` whose output can reach its own LEFT inlet (through any control
/// path or bus) re-arms itself: an unbounded event stream (DESIGN-control-timed
/// section 2). Refused with the run-time-queue diagnostic.
fn check_self_rearming(
    patch: &Patch,
    out: &HashMap<(usize, usize), Vec<(usize, usize)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
) -> Result<(), String> {
    for n in &patch.nodes {
        if !(n.kind == NodeKind::Object && matches!(n.name.as_str(), "del" | "delay" | "pipe")) {
            continue;
        }
        let start = n.index;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut stack: Vec<usize> = ctl_succ(patch, out, send_name, bus, start);
        let feeds_left = |v: usize| {
            out.iter()
                .any(|((s, _), ds)| *s == v && ds.contains(&(start, 0)))
        };
        if feeds_left(start) {
            return Err(cerr(n, TIMED_QUEUE_REFUSAL));
        }
        while let Some(v) = stack.pop() {
            if !seen.insert(v) {
                continue;
            }
            if feeds_left(v) {
                return Err(cerr(n, TIMED_QUEUE_REFUSAL));
            }
            if v != start {
                stack.extend(ctl_succ(patch, out, send_name, bus, v));
            }
        }
    }
    Ok(())
}

/// A symbolic timestamp: the multiset of positive ms terms whose
/// `(hv_uint32_t)(ms * sr / 1000.0)` values sum to it (sorted ascending; an empty
/// expression is ts 0). A delay of `ms <= 0` contributes 0 samples and no term.
pub type TsExpr = Vec<f32>;

/// Cycle 53: the term of a [`TsExpr`] that is exactly ONE SAMPLE at every sample rate (hvcc's
/// `snapshot~` output, `(i + HV_N_SIMD) & ~mask` = i + 1 under HV_SIMD_NONE [N2]). Every real ms
/// term is > 0, so this negative value is never a delay; it sorts first.
pub const TS_ONE_SAMPLE: f32 = -1.0;

fn is_one_sample(ms: f32) -> bool {
    ms.to_bits() == TS_ONE_SAMPLE.to_bits()
}

/// The bound check's ms total of a timestamp (a one-sample term counts as 1 ms: >= 1 sample at
/// every sr >= 1 kHz, so the bound stays conservative).
fn ts_total_ms(t: &[f32]) -> f64 {
    t.iter()
        .map(|x| if is_one_sample(*x) { 1.0 } else { *x as f64 })
        .sum()
}

/// Cycle 53: `t` + one sample.
fn ts_push_sample(t: &TsExpr) -> TsExpr {
    let mut v = t.clone();
    v.insert(0, TS_ONE_SAMPLE);
    v
}

/// One term's samples: `ms2samples`, or 1 for [`TS_ONE_SAMPLE`].
pub fn term_samples(ms: f32, sr: f64) -> u32 {
    if is_one_sample(ms) {
        1
    } else {
        ms2samples(ms, sr)
    }
}

fn ts_push(t: &TsExpr, ms: f32) -> TsExpr {
    let mut v = t.clone();
    if ms > 0.0 {
        let at = v.partition_point(|x| *x <= ms);
        v.insert(at, ms);
    }
    v
}

/// One atom of a timed print: a compile-time constant, or (`timer`) a value the
/// init code computes in f32 from two timestamps (index into the event's timers).
#[derive(Clone, Debug, PartialEq)]
pub enum TAtom {
    C(MAtom),
    Timer(usize),
    /// Cycle 53: the value `snapshot~` read (its ctx cell, written at the end of the read sample).
    /// Cycle 56: the cell of the k-th `snapshot~` of `SigCtl::snaps`.
    Snap(usize),
}

/// Cycle 53 (w1-sigctl): what a timed template DOES when its event is delivered (before the
/// sample, like a print). `Print` for every template of a plan without a signal -> control class.
#[derive(Clone, Debug, PartialEq)]
pub enum TAct {
    /// `pdlang_host_print` (the template's label + atoms).
    Print,
    /// A float into a message-driven `sig~` (`sVarf_onMessage`, [O2]): its value cell := v.
    Sig { node: usize, v: f32 },
    /// A float into `threshold~`'s right inlet (`sSchmitt_onMessage` inlet 2, [T3]): state :=
    /// (v != 0) ? 1 : 0, debounce counter := 0.
    SchmittState { v: f32 },
    /// The `snapshot~` read at THIS sample (`__hv_sample_f` after the chunk's messages, [N2]):
    /// arm it; the per-sample code stores the input sample into the snap cell and disarms.
    /// Cycle 56: of the k-th `snapshot~` of `SigCtl::snaps`.
    SnapArm(usize),
}

/// Cycle 53: `threshold~` = libs/pd/threshold~.pd = `__schmitt~f $1 $2 $3 $4` [T1]: the creation
/// args as sSchmitt_init stores them [T3] and, per outlet (0 trigger, 1 rest), the print labels a
/// bang out of it reaches (through bng's `__cast_b`), in hvcc's call order.
#[derive(Clone, Debug, PartialEq)]
pub struct ThrPlan {
    pub node: usize,
    pub t_val: f32,
    pub t_deb: f32,
    pub r_val: f32,
    pub r_deb: f32,
    pub outs: [Vec<String>; 2],
}

/// Cycle 53: the signal -> control objects of a timed plan (at most one of each).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SigCtl {
    /// The `snapshot~` nodes, in hvcc's signal-function order (their values feed
    /// `TAtom::Snap(k)` print atoms only). Cycle 53: at most one; cycle 56: several, all on the
    /// root canvas.
    pub snaps: Vec<usize>,
    pub thr: Option<ThrPlan>,
}

/// One print event of a trace: its timestamp, its (label, atoms) template, and per
/// `TAtom::Timer` the (now, start) timestamps (`None` start = the `-`'s k = 0).
#[derive(Clone, Debug, PartialEq)]
pub struct TEvent {
    pub ts: TsExpr,
    pub tpl: usize,
    pub timers: Vec<(TsExpr, Option<TsExpr>)>,
}

/// The decision tree: `Le` tests `sum(x) <= sum(y)` (u32 sums of truncated terms).
#[derive(Clone, Debug, PartialEq)]
pub enum TTree {
    Leaf(usize),
    Le {
        x: TsExpr,
        y: TsExpr,
        yes: Box<TTree>,
        no: Box<TTree>,
    },
}

/// The timed plan: templates, one event list per leaf, and the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedPlan {
    pub templates: Vec<(String, Vec<TAtom>)>,
    pub leaves: Vec<Vec<TEvent>>,
    /// Cycle 52: per leaf, the DEFERRED print events (a `list store` `send` reaching a
    /// receive -> `print`), in send order: hvcc delivers each at the start of the process()
    /// call AFTER the one its `ts` falls in, stamped with the start of that earlier call
    /// (docs/DESIGN-control-runtime.md section 20). EMPTY (no leaf at all) on every plan
    /// without one, so their IR is unchanged.
    pub deferred: Vec<Vec<TEvent>>,
    pub tree: TTree,
    /// Cycle 53: per template, its action (aligned with `templates`); EMPTY on every plan without a
    /// signal -> control class (all prints, unchanged IR).
    pub acts: Vec<TAct>,
    /// Cycle 56 (B62): `Some(hz)` when the tree was built under the sample-rate floor
    /// [`TIMED_SR_FLOOR_HZ`] (the unrestricted tree exceeded [`MAX_TIMED_LEAVES`]); `None` on every
    /// plan the unrestricted exploration tabulates (unchanged trees and IR).
    pub sr_floor: Option<f64>,
}

/// A value of the reference trace (`TimedPlan::trace_at`).
#[derive(Clone, Debug, PartialEq)]
pub enum TVal {
    Bang,
    F(f32),
    S(String),
}

/// `(hv_uint32_t)(ms * sr / 1000.0)` summed with u32 wrap (hvcc's `ts + o->delay`).
pub fn ts_eval(t: &[f32], sr: f64) -> u32 {
    t.iter()
        .fold(0u32, |a, ms| a.wrapping_add(term_samples(*ms, sr)))
}

/// `timer`'s value (libs/pd/timer.pd): `(float) now - (float) start` (`[-]`,
/// HvControlBinop.c:27) divided (`[/]`, :29, `k != 0 ? f / k : 0`) by
/// `(float) sr / 1000` (`system samplerate` = `(float) hv_getSampleRate`,
/// HvControlSystem.c:24, then `[/ 1000]`), all f32.
pub fn timer_value(now: u32, start: Option<u32>, sr: f64) -> f32 {
    let d = now as f32 - start.map(|s| s as f32).unwrap_or(0.0);
    let k = (sr as f32) / 1000.0f32;
    if k != 0.0 {
        d / k
    } else {
        0.0
    }
}

impl TimedPlan {
    /// Any print at all (the dac~-less rule, slice0).
    pub fn has_print(&self) -> bool {
        self.leaves.iter().any(|l| !l.is_empty())
    }

    /// Cycle 53: template `k`'s action (`Print` on every plan without a signal -> control class).
    pub fn act(&self, k: usize) -> TAct {
        self.acts.get(k).cloned().unwrap_or(TAct::Print)
    }

    /// The leaf `pdlang_init` selects for `sr` (the IR evaluates the same guards).
    pub fn leaf_at(&self, sr: f64) -> usize {
        let mut t = &self.tree;
        loop {
            match t {
                TTree::Leaf(i) => return *i,
                TTree::Le { x, y, yes, no } => {
                    t = if ts_eval(x, sr) <= ts_eval(y, sr) {
                        yes
                    } else {
                        no
                    };
                }
            }
        }
    }

    /// Reference trace for `sr` when the host processes `horizon` samples: every
    /// event with `ts < horizon` (pdlang_process delivers `ts <= now` before sample
    /// `now`), in table order. Mirrors the IR.
    pub fn trace_at(&self, sr: f64, horizon: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut out = Vec::new();
        for ev in &self.leaves[self.leaf_at(sr)] {
            let ts = ts_eval(&ev.ts, sr);
            if (ts as u64) >= horizon {
                break;
            }
            if self.act(ev.tpl) != TAct::Print {
                continue; // a signal-cell update, not a trace line
            }
            let (label, atoms) = &self.templates[ev.tpl];
            let vals = atoms
                .iter()
                .map(|a| match a {
                    TAtom::C(MAtom::Bang) => TVal::Bang,
                    TAtom::C(MAtom::F(v)) => TVal::F(*v),
                    TAtom::C(MAtom::Stop) => TVal::S("stop".into()),
                    TAtom::C(MAtom::Sym(s)) => TVal::S(s.clone()),
                    TAtom::Timer(k) => {
                        let (n, s) = &ev.timers[*k];
                        TVal::F(timer_value(
                            ts_eval(n, sr),
                            s.as_ref().map(|s| ts_eval(s, sr)),
                            sr,
                        ))
                    }
                    // A run-time signal value: not known to the compile-time reference.
                    TAtom::Snap(_) => TVal::S("<snapshot~>".into()),
                })
                .collect();
            out.push((ts, label.clone(), vals));
        }
        out
    }

    /// The most events of any leaf (the ctx table capacity).
    pub fn capacity(&self) -> usize {
        self.leaves.iter().map(|l| l.len()).max().unwrap_or(0)
    }

    /// The most `timer` floats of any template (ctx floats per event).
    pub fn floats_per_event(&self) -> usize {
        self.templates
            .iter()
            .map(|(_, a)| a.iter().filter(|x| matches!(x, TAtom::Timer(_))).count())
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
enum RawAtom {
    C(MAtom),
    Timer {
        now: TsExpr,
        start: Option<TsExpr>,
    },
    /// Cycle 53: `snapshot~`'s run-time value. Cycle 56: of the k-th `snapshot~` (SigCtl::snaps).
    Snap(usize),
}

#[derive(Clone, Debug)]
struct RawEv {
    ts: TsExpr,
    label: String,
    atoms: Vec<RawAtom>,
    /// Cycle 52: a print reached through `list store` `send` (delivered at the start of the
    /// next process() call, stamped with the start of the call it was sent in).
    deferred: bool,
    /// Cycle 53: a signal-cell action instead of a print (`TAct::Print` for a print).
    act: TAct,
}

#[derive(Clone, Debug)]
struct TNode {
    ts: TsExpr,
    /// Insertion order (FIFO on equal timestamps).
    seq: u64,
    /// The `del` / `pipe` node that owns it.
    delay: usize,
    msg: Vec<MAtom>,
    live: bool,
    /// Cycle 53: a `snapshot~` queue node instead of a delay's message (`TNodeKind::Msg` else).
    kind: TNodeKind,
}

/// Cycle 53: what a timed queue node is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TNodeKind {
    /// A delay's message (every node before cycle 53).
    Msg,
    /// The end of the signal chunk of sample ts, where `__hv_sample_f` reads `snapshot~`'s input
    /// [O1 N2]: sorts after EVERY message of the same ts (its seq is >= SNAP_SEQ), so it runs once
    /// all of that sample's messages (also ones scheduled later at the same ts) were dispatched.
    SnapRead,
    /// `snapshot~`'s float output at ts = read + 1 sample (a normal message, FIFO by its seq).
    SnapOut,
}

/// Cycle 53: the seq base of a `TNodeKind::SnapRead` node (above every message's seq).
const SNAP_SEQ: u64 = 1 << 62;

#[derive(Clone, Debug)]
struct TDelay {
    /// The delay in ms; hvcc stores `ms2samples(ms)` at set time, the same value.
    ms: f32,
    slots: [Option<usize>; HV_DELAY_SLOTS],
}

/// hvcc's queue + every `__delay` / `timer` state, with symbolic timestamps.
#[derive(Clone, Debug, Default)]
struct TState {
    now: TsExpr,
    q: Vec<TNode>,
    seq: u64,
    delays: HashMap<usize, TDelay>,
    /// Per `timer`: the start timestamp (`[-]`'s stored k; absent = 0).
    timers: HashMap<usize, TsExpr>,
    events: Vec<RawEv>,
    /// Delays whose flush is running (a re-entry is refused).
    flushing: HashSet<usize>,
    dispatches: usize,
    /// Cycle 52: every receiver name a `list store` `send` used (D102's proof).
    ls_sent: std::collections::BTreeSet<String>,
    /// Cycle 53: the pending `snapshot~` read node (hvcc's single `o->i`, [N3]). Cycle 56: one
    /// per `snapshot~` node (its own sSample slot).
    snap_pending: HashMap<usize, usize>,
}

impl<'a> Sim<'a> {
    fn tq(&mut self) -> &mut TState {
        self.tq.as_mut().expect("timed state")
    }

    fn tdelay(&mut self, n: &Node) -> Result<&mut TDelay, String> {
        let ms = if n.name == "pipe" {
            pipe_arg_ms(n)?
        } else {
            del_arg_ms(n)?
        };
        Ok(self.tq().delays.entry(n.index).or_insert(TDelay {
            ms,
            slots: [None; HV_DELAY_SLOTS],
        }))
    }

    /// `cDelay_onMessage` inlet 0 `clear` (HvControlDelay.c:42-50).
    fn tclear(&mut self, n: &Node) -> Result<(), String> {
        if self.tq().flushing.contains(&n.index) {
            return Err(cerr(n, TIMED_FLUSH_REFUSAL));
        }
        let slots = self.tdelay(n)?.slots;
        for q in slots.iter().flatten() {
            self.tq().q[*q].live = false; // hv_cancelMessage
        }
        self.tdelay(n)?.slots = [None; HV_DELAY_SLOTS];
        Ok(())
    }

    /// `cDelay_onMessage` inlet 0, anything else (:51-62): a copy of the message
    /// at `ts + delay` into the first free slot.
    fn tschedule(&mut self, n: &Node, msg: &[MAtom]) -> Result<(), String> {
        if self.tq().flushing.contains(&n.index) {
            return Err(cerr(n, TIMED_FLUSH_REFUSAL));
        }
        let ms = self.tdelay(n)?.ms;
        timed_ms_ok(n, ms)?;
        let free = self.tdelay(n)?.slots.iter().position(|s| s.is_none());
        let slot = free.ok_or_else(|| cerr(n, TIMED_SLOTS_REFUSAL))?;
        let ts = ts_push(&self.tq().now, ms);
        if ts_total_ms(&ts) >= TIMED_MAX_TOTAL_MS {
            return Err(cerr(n, TIMED_TS_REFUSAL));
        }
        let st = self.tq();
        st.seq += 1;
        let node = TNode {
            ts,
            seq: st.seq,
            delay: n.index,
            msg: msg.to_vec(),
            live: true,
            kind: TNodeKind::Msg,
        };
        st.q.push(node);
        let id = st.q.len() - 1;
        self.tdelay(n)?.slots[slot] = Some(id);
        Ok(())
    }

    /// `cDelay_onMessage` inlet 0 `flush` (:27-41): in SLOT order, re-stamp each
    /// pending message to now, send it (its slot cleared first,
    /// `cDelay_clearExecutingMessage`), cancel it; then clear every slot.
    fn tflush(&mut self, n: &Node, depth: usize) -> Result<(), String> {
        if self.tq().flushing.contains(&n.index) {
            return Err(cerr(n, TIMED_FLUSH_REFUSAL));
        }
        self.tq().flushing.insert(n.index);
        for i in 0..HV_DELAY_SLOTS {
            let q = match self.tdelay(n)?.slots[i] {
                Some(q) => q,
                None => continue,
            };
            self.tdelay(n)?.slots[i] = None;
            let msg = self.tq().q[q].msg.clone();
            self.tq().q[q].live = false;
            let mut ops = Vec::new();
            self.emit(n.index, 0, &msg, None, &mut ops, depth)?;
            if !ops.is_empty() {
                return Err(cerr(
                    n,
                    "a timed dispatch reached a signal object (internal)",
                ));
            }
        }
        self.tq().flushing.remove(&n.index);
        self.tdelay(n)?.slots = [None; HV_DELAY_SLOTS];
        Ok(())
    }

    /// The timed path's objects (`del` / `pipe` / `timer` / `print`). `Ok(false)`:
    /// not one of them (the static code handles the node).
    fn timed_send(
        &mut self,
        n: &'a Node,
        inlet: usize,
        msg: &[MAtom],
        depth: usize,
    ) -> Result<bool, String> {
        if n.kind != NodeKind::Object {
            return Ok(false);
        }
        match n.name.as_str() {
            "del" | "delay" => {
                // libs/pd/delay.pd: inlet 0 -> `__switchcase stop`: `stop` -> clear;
                // default -> [t b a a]: clear, (a float) set the delay, schedule a
                // bang. Inlet 1 -> `__delay` inlet 1 (a float sets the ms).
                match inlet {
                    0 => {
                        // Cycle 71 (B79): the switchcase skips a leading `symbol` ([W1] [W5]).
                        let stop = del_is_stop(n, msg)?;
                        self.tclear(n)?;
                        if stop {
                            return Ok(true);
                        }
                        if let Some(MAtom::F(v)) = msg.first() {
                            timed_ms_ok(n, *v)?;
                            self.tdelay(n)?.ms = *v;
                        }
                        self.tschedule(n, &[MAtom::Bang])?;
                    }
                    1 => {
                        if let Some(MAtom::F(v)) = msg.first() {
                            timed_ms_ok(n, *v)?;
                            self.tdelay(n)?.ms = *v;
                        }
                    }
                    _ => return Err(cerr(n, TIMED_INLET_REFUSAL)),
                }
                Ok(true)
            }
            "pipe" => {
                // libs/pd/pipe.pd: inlet 0 -> `__delay` inlet 0 (flush / clear /
                // schedule a copy of the WHOLE message), inlet 1 -> `__delay` inlet 1.
                match (inlet, msg.first()) {
                    (0, Some(MAtom::Sym(s))) if s == "flush" => self.tflush(n, depth)?,
                    (0, Some(MAtom::Sym(s))) if s == "clear" => self.tclear(n)?,
                    (0, _) => self.tschedule(n, msg)?,
                    (1, Some(MAtom::F(v))) => {
                        timed_ms_ok(n, *v)?;
                        self.tdelay(n)?.ms = *v;
                    }
                    (1, _) => {}
                    _ => return Err(cerr(n, TIMED_INLET_REFUSAL)),
                }
                Ok(true)
            }
            "timer" => {
                // libs/pd/timer.pd: inlet 0 (any message) -> `currentTime` -> the
                // `[-]`'s cold inlet: start = (float) ts. Inlet 1 (any) -> [t a a]:
                // `samplerate` -> `[/ 1000]` -> `[/]` k, then `currentTime` -> `[-]`
                // hot -> `[/]` hot -> outlet: ((float) now - start) / (sr / 1000).
                match inlet {
                    0 => {
                        let now = self.tq().now.clone();
                        self.tq().timers.insert(n.index, now);
                    }
                    1 => {
                        let now = self.tq().now.clone();
                        let start = self.tq().timers.get(&n.index).cloned();
                        let dsts = self.out.get(&(n.index, 0)).cloned().unwrap_or_default();
                        for (d, di) in dsts {
                            let dn = self.node(d)?;
                            if !(dn.kind == NodeKind::Object && dn.name == "print" && di == 0) {
                                return Err(cerr(n, TIMED_TIMER_OUT));
                            }
                            let label = print_label(dn)?;
                            self.tq().events.push(RawEv {
                                ts: now.clone(),
                                label,
                                atoms: vec![RawAtom::Timer {
                                    now: now.clone(),
                                    start: start.clone(),
                                }],
                                deferred: false,
                                act: TAct::Print,
                            });
                        }
                    }
                    _ => return Err(cerr(n, TIMED_INLET_REFUSAL)),
                }
                Ok(true)
            }
            // Cycle 53 (w1-sigctl): the messages into the signal -> control objects and `sig~`.
            "snapshot~" if self.sigctl => {
                // libs/pd/snapshot~.pd: the one mixed inlet's messages go to __sample~f inlet 1
                // [N1]; sSample_onMessage stores the message's timestamp in its ONE slot whatever
                // the message is [N2 N3]. The read happens at the end of this sample's chunk: a
                // SnapRead node after every message of this ts [O1]. A second message before it
                // stores the same timestamp again: one read.
                if inlet != 0 {
                    return Err(cerr(n, TIMED_INLET_REFUSAL));
                }
                if !self.tq().snap_pending.contains_key(&n.index) {
                    // Cycle 56: several `snapshot~`s read at the end of the SAME chunk run in
                    // hvcc's signal-function order (their `__hv_sample_f` calls, [N4]); each
                    // schedules its float in that order. The read node's seq is SNAP_SEQ plus
                    // that position, so equal-ts reads pop in signal order, after every message.
                    let k = self.snap_k.get(&n.index).copied().unwrap_or(0) as u64;
                    let now = self.tq().now.clone();
                    let st = self.tq();
                    st.seq += 1; // unchanged numbering of every later message (cycle 53)
                    let seq = SNAP_SEQ + k;
                    st.q.push(TNode {
                        ts: now,
                        seq,
                        delay: n.index,
                        msg: Vec::new(),
                        live: true,
                        kind: TNodeKind::SnapRead,
                    });
                    st.snap_pending.insert(n.index, st.q.len() - 1);
                }
                Ok(true)
            }
            "threshold~" if self.sigctl => {
                match inlet {
                    // inlet 0 -> `__switchcase set` -> `slice 1 1` -> sSchmitt inlet 1: at most ONE
                    // element reaches it and it needs >= 4 [T1 T2 T3]: every message is a no-op.
                    0 => {}
                    // inlet 1 -> sSchmitt inlet 2: a float sets the state and clears the counter.
                    1 => {
                        if let Some(MAtom::F(v)) = msg.first() {
                            let now = self.tq().now.clone();
                            self.tq().events.push(RawEv {
                                ts: now,
                                label: String::new(),
                                atoms: Vec::new(),
                                deferred: false,
                                act: TAct::SchmittState { v: *v },
                            });
                        }
                    }
                    _ => return Err(cerr(n, TIMED_INLET_REFUSAL)),
                }
                Ok(true)
            }
            "sig~" if self.sigctl => {
                // sVarf_onMessage [O2]: only a float element 0 sets v.
                if inlet != 0 {
                    return Err(cerr(n, TIMED_INLET_REFUSAL));
                }
                if let Some(MAtom::F(v)) = msg.first() {
                    let now = self.tq().now.clone();
                    self.tq().events.push(RawEv {
                        ts: now,
                        label: String::new(),
                        atoms: Vec::new(),
                        deferred: false,
                        act: TAct::Sig {
                            node: n.index,
                            v: *v,
                        },
                    });
                }
                Ok(true)
            }
            "print" => {
                if inlet != 0 {
                    return Err(cerr(n, &format!("print has no inlet {}", inlet)));
                }
                let label = print_label(n)?;
                let now = self.tq().now.clone();
                self.tq().events.push(RawEv {
                    ts: now,
                    label,
                    atoms: msg.iter().cloned().map(RawAtom::C).collect(),
                    deferred: false,
                    act: TAct::Print,
                });
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Pop + dispatch one queue node (Heavy_NAME.cpp process: `sendMessage` of the
    /// node's object; `__delay`'s first clears its executing slot).
    fn tdispatch(&mut self, qi: usize) -> Result<(), String> {
        let node = self.tq().q[qi].clone();
        let dn = self.node(node.delay)?;
        let st = self.tq();
        st.q[qi].live = false;
        st.now = node.ts.clone();
        st.dispatches += 1;
        if st.dispatches > MAX_TIMED_DISPATCHES {
            return Err(cerr(dn, TIMED_BOUND_REFUSAL));
        }
        if let Some(d) = st.delays.get_mut(&node.delay) {
            for s in d.slots.iter_mut() {
                if *s == Some(qi) {
                    *s = None;
                }
            }
        }
        match node.kind {
            TNodeKind::Msg => {}
            // Cycle 53: the end of chunk `ts`: __hv_sample_f reads this sample and schedules its
            // float at ts + 1 sample, after every message already queued for that ts [N2 O1].
            TNodeKind::SnapRead => {
                let k = self.snap_k.get(&node.delay).copied().unwrap_or(0);
                let st = self.tq();
                st.snap_pending.remove(&node.delay);
                st.events.push(RawEv {
                    ts: node.ts.clone(),
                    label: String::new(),
                    atoms: Vec::new(),
                    deferred: false,
                    act: TAct::SnapArm(k),
                });
                let ts = ts_push_sample(&node.ts);
                if ts_total_ms(&ts) >= TIMED_MAX_TOTAL_MS {
                    return Err(cerr(dn, TIMED_TS_REFUSAL));
                }
                st.seq += 1;
                let seq = st.seq;
                st.q.push(TNode {
                    ts,
                    seq,
                    delay: node.delay,
                    msg: Vec::new(),
                    live: true,
                    kind: TNodeKind::SnapOut,
                });
                return Ok(());
            }
            // The float out of `snapshot~` (sSample_sendMessage): each receiver must be a
            // `print` inlet (its value is a run-time sample, like `timer`'s).
            TNodeKind::SnapOut => {
                let k = self.snap_k.get(&node.delay).copied().unwrap_or(0);
                let dsts = self.out.get(&(node.delay, 0)).cloned().unwrap_or_default();
                for (d, di) in dsts {
                    let dn2 = self.node(d)?;
                    if !(dn2.kind == NodeKind::Object && dn2.name == "print" && di == 0) {
                        return Err(cerr(dn, SIGCTL_SNAP_OUT_REFUSAL));
                    }
                    let label = print_label(dn2)?;
                    self.tq().events.push(RawEv {
                        ts: node.ts.clone(),
                        label,
                        atoms: vec![RawAtom::Snap(k)],
                        deferred: false,
                        act: TAct::Print,
                    });
                }
                return Ok(());
            }
        }
        let mut ops = Vec::new();
        self.emit(node.delay, 0, &node.msg, None, &mut ops, 0)?;
        if !ops.is_empty() {
            return Err(cerr(
                dn,
                "a timed dispatch reached a signal object (internal)",
            ));
        }
        Ok(())
    }
}

/// `sum(x) <= sum(y)` for every sample rate? Common terms cancel; `Some(true)` if
/// x is dominated term by term (ms2samples is non-decreasing in ms, extra terms
/// are >= 0); else the path's assumptions (and the linear bounds they imply) may
/// decide it; `None` = fork.
fn decide_le(
    x: &[f32],
    y: &[f32],
    asm: &[(TsExpr, TsExpr, bool)],
) -> (TsExpr, TsExpr, Option<bool>) {
    let (xc, yc) = cancel_common(x, y);
    if xc.is_empty() {
        return (xc, yc, Some(true));
    }
    // Cycle 53: only one-sample terms left on both sides: a comparison of two constants.
    if xc.iter().chain(yc.iter()).all(|v| is_one_sample(*v)) {
        return (xc.clone(), yc.clone(), Some(xc.len() <= yc.len()));
    }
    if dominated(&xc, &yc) {
        return (xc, yc, Some(true));
    }
    if let Some((_, _, v)) = asm.iter().find(|(a, b, _)| *a == xc && *b == yc) {
        return (xc, yc, Some(*v));
    }
    let (lo, hi) = r_interval(asm);
    let t = feasible(lo, hi, &le_constraint(&xc, &yc, true));
    let f = feasible(lo, hi, &le_constraint(&xc, &yc, false));
    let v = match (t, f) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    };
    (xc, yc, v)
}

fn cancel_common(x: &[f32], y: &[f32]) -> (TsExpr, TsExpr) {
    let mut ys: Vec<f32> = y.to_vec();
    let mut xs = Vec::new();
    for v in x {
        if let Some(i) = ys.iter().position(|w| w.to_bits() == v.to_bits()) {
            ys.remove(i);
        } else {
            xs.push(*v);
        }
    }
    (xs, ys)
}

fn dominated(x: &[f32], y: &[f32]) -> bool {
    if x.len() > y.len() {
        return false;
    }
    // Cycle 53: a one-sample term in x (after cancelling) is not <= any one ms term at every sr.
    // In y it is a term >= 0 (1 sample), which the pairing below never needs.
    if x.iter().any(|v| is_one_sample(*v)) {
        return false;
    }
    let mut a = x.to_vec();
    let mut b = y.to_vec();
    a.sort_by(|p, q| q.total_cmp(p));
    b.sort_by(|p, q| q.total_cmp(p));
    a.iter().zip(&b).all(|(p, q)| p <= q)
}

/// The NECESSARY condition on r = sr / 1000 > 0 that one guard outcome implies,
/// as `(a, b, less)`: `a * r < b` (less) or `a * r > b`. With `v = ms * r (1 +- e)`
/// (two double roundings) and `s = floor(v)` in `(v - 1, v]`:
/// `sum x <= sum y` needs `Mx r (1-e) - kx < My r (1+e)`; `sum x >= sum y + 1`
/// needs `Mx r (1+e) > My r (1-e) - ky + 1`. Sound (never excludes a real r).
/// Cycle 53: a one-sample term (`TS_ONE_SAMPLE`) is an exact constant 1: with `cx` / `cy` of them,
/// `sum x <= sum y` needs `Mx r (1-e) - kx + cx < My r (1+e) + cy` and `sum x >= sum y + 1` needs
/// `Mx r (1+e) + cx > My r (1-e) - ky + cy + 1` (`kx` / `ky` count only the real terms).
fn le_constraint(x: &[f32], y: &[f32], le: bool) -> (f64, f64, bool) {
    const E: f64 = 1e-9;
    let real = |e: &[f32]| -> (f64, f64, f64) {
        let ms: f64 = e
            .iter()
            .filter(|v| !is_one_sample(**v))
            .map(|v| *v as f64)
            .sum();
        let c = e.iter().filter(|v| is_one_sample(**v)).count() as f64;
        (ms, e.len() as f64 - c, c)
    };
    let (mx, kx, cx) = real(x);
    let (my, ky, cy) = real(y);
    if le {
        (mx * (1.0 - E) - my * (1.0 + E), kx + cy - cx, true)
    } else {
        (mx * (1.0 + E) - my * (1.0 - E), 1.0 - ky + cy - cx, false)
    }
}

fn apply_constraint(lo: f64, hi: f64, c: &(f64, f64, bool)) -> Option<(f64, f64)> {
    let (a, b, less) = *c;
    let (mut lo, mut hi) = (lo, hi);
    if a.abs() < 1e-300 {
        let ok = if less { 0.0 < b } else { 0.0 > b };
        return if ok { Some((lo, hi)) } else { None };
    }
    let q = b / a;
    // a r < b: a > 0 -> r < q; a < 0 -> r > q.  a r > b: the reverse.
    if (a > 0.0) == less {
        hi = hi.min(q);
    } else {
        lo = lo.max(q);
    }
    Some((lo, hi))
}

fn r_interval(asm: &[(TsExpr, TsExpr, bool)]) -> (f64, f64) {
    let (mut lo, mut hi) = (R_FLOOR.with(|f| f.get()), f64::INFINITY);
    for (x, y, v) in asm {
        if let Some((l, h)) = apply_constraint(lo, hi, &le_constraint(x, y, *v)) {
            lo = l;
            hi = h;
        }
    }
    (lo, hi)
}

/// Is some r in (lo, hi) (after the constraint) possible? Conservative: only a
/// clearly empty interval counts as infeasible.
fn feasible(lo: f64, hi: f64, c: &(f64, f64, bool)) -> bool {
    match apply_constraint(lo, hi, c) {
        None => false,
        Some((l, h)) => l < h * (1.0 + 1e-6) + 1e-12,
    }
}

struct TAcc {
    leaves: Vec<Vec<RawEv>>,
    forks: usize,
    /// Cycle 52: the union over every leaf of the names `list store` `send` used.
    ls_sent: std::collections::BTreeSet<String>,
}

fn explore(
    mut sim: Sim,
    asm: Vec<(TsExpr, TsExpr, bool)>,
    acc: &mut TAcc,
) -> Result<TTree, String> {
    loop {
        let live: Vec<usize> = {
            let st = sim.tq();
            (0..st.q.len()).filter(|i| st.q[*i].live).collect()
        };
        if live.is_empty() {
            let ev = std::mem::take(&mut sim.tq().events);
            acc.ls_sent.extend(sim.tq().ls_sent.iter().cloned());
            if ev.len() > MAX_TIMED_EVENTS {
                return Err(format!("control: {}", TIMED_BOUND_REFUSAL));
            }
            acc.leaves.push(ev);
            return Ok(TTree::Leaf(acc.leaves.len() - 1));
        }
        let mut best = live[0];
        let mut fork: Option<(TsExpr, TsExpr)> = None;
        for &c in &live[1..] {
            let st = sim.tq();
            let (a, b) = (&st.q[c], &st.q[best]);
            // `c` pops before `best` iff (ts_c, seq_c) < (ts_b, seq_b).
            let (x, y, want) = if a.seq < b.seq {
                (a.ts.clone(), b.ts.clone(), true) // ts_c <= ts_b
            } else {
                (b.ts.clone(), a.ts.clone(), false) // !(ts_b <= ts_c)
            };
            let (xc, yc, v) = decide_le(&x, &y, &asm);
            match v {
                Some(v) => {
                    if v == want {
                        best = c;
                    }
                }
                None => {
                    fork = Some((xc, yc));
                    break;
                }
            }
        }
        if let Some((x, y)) = fork {
            acc.forks += 1;
            if acc.forks >= MAX_TIMED_LEAVES {
                return Err(format!("control: {}", TIMED_BOUND_REFUSAL));
            }
            let mut a1 = asm.clone();
            a1.push((x.clone(), y.clone(), true));
            let yes = explore(sim.clone(), a1, acc)?;
            let mut a2 = asm;
            a2.push((x.clone(), y.clone(), false));
            let no = explore(sim, a2, acc)?;
            return Ok(TTree::Le {
                x,
                y,
                yes: Box::new(yes),
                no: Box::new(no),
            });
        }
        sim.tdispatch(best)?;
    }
}

/// Cycle 56 (B62): the sample-rate floor of a timed tree that the unrestricted exploration could
/// not tabulate. Every ordering of two timestamps that can only tie (or invert by the one-sample
/// `snapshot~` term) below this rate is decided as at every rate >= it; the tree's guards still
/// compare the run-time sums. docs/STATE-ABI.md "Timed plans below the sample-rate floor".
pub const TIMED_SR_FLOOR_HZ: f64 = 8000.0;

thread_local! {
    /// The lower bound on r = sr / 1000 that [`r_interval`] starts from (0 = every sr > 0).
    static R_FLOOR: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Run hvcc's queue from the loadbang instant (already propagated into `sim`)
/// to exhaustion on every sample-rate-dependent ordering; collect the templates.
/// Cycle 56 (B62): a tree too large to tabulate for every sr > 0 is explored again under the
/// sample-rate floor [`TIMED_SR_FLOOR_HZ`]; every tree the unrestricted exploration tabulates is
/// kept exactly (no plan that lowered before changes).
fn explore_timed(sim: Sim) -> Result<(TimedPlan, std::collections::BTreeSet<String>), String> {
    match explore_timed_at(sim.clone()) {
        Err(e) if e.contains(TIMED_BOUND_REFUSAL) => {
            R_FLOOR.with(|f| f.set(TIMED_SR_FLOOR_HZ / 1000.0));
            let r = explore_timed_at(sim);
            R_FLOOR.with(|f| f.set(0.0));
            r.map(|(mut p, s)| {
                p.sr_floor = Some(TIMED_SR_FLOOR_HZ);
                (p, s)
            })
        }
        r => r,
    }
}

fn explore_timed_at(sim: Sim) -> Result<(TimedPlan, std::collections::BTreeSet<String>), String> {
    let mut acc = TAcc {
        leaves: Vec::new(),
        forks: 0,
        ls_sent: Default::default(),
    };
    let tree = explore(sim, Vec::new(), &mut acc)?;
    let mut templates: Vec<(String, Vec<TAtom>)> = Vec::new();
    let mut acts: Vec<TAct> = Vec::new();
    let mut leaves = Vec::new();
    let mut deferred = Vec::new();
    for raw in acc.leaves {
        let mut evs = Vec::new();
        let mut devs = Vec::new();
        for r in raw {
            let mut timers = Vec::new();
            let atoms: Vec<TAtom> = r
                .atoms
                .iter()
                .map(|a| match a {
                    RawAtom::C(m) => TAtom::C(m.clone()),
                    RawAtom::Timer { now, start } => {
                        timers.push((now.clone(), start.clone()));
                        TAtom::Timer(timers.len() - 1)
                    }
                    RawAtom::Snap(k) => TAtom::Snap(*k),
                })
                .collect();
            let key = (r.label.clone(), atoms);
            // Cycle 53: a template is (label, atoms, action).
            let tpl =
                match (0..templates.len()).position(|i| templates[i] == key && acts[i] == r.act) {
                    Some(i) => i,
                    None => {
                        templates.push(key);
                        acts.push(r.act.clone());
                        templates.len() - 1
                    }
                };
            let ev = TEvent {
                ts: r.ts,
                tpl,
                timers,
            };
            if r.deferred {
                devs.push(ev);
            } else {
                evs.push(ev);
            }
        }
        leaves.push(evs);
        deferred.push(devs);
    }
    // A plan with no `list store` `send` keeps an EMPTY `deferred` (no new cells, same IR).
    if deferred.iter().all(|d| d.is_empty()) {
        deferred.clear();
    }
    // A plan without a signal -> control action keeps an EMPTY `acts` (same plan, same IR).
    if acts.iter().all(|a| *a == TAct::Print) {
        acts.clear();
    }
    Ok((
        TimedPlan {
            templates,
            leaves,
            deferred,
            tree,
            acts,
            sr_floor: None,
        },
        acc.ls_sent,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdparse::parse_patch;

    fn plan(pd: &str) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&parse_patch(pd).expect("parses"))
    }

    /// Cycle 45: the STATIC path alone (its diagnostics are unchanged; shapes the
    /// timed path now lowers keep them only there).
    fn plan_static(pd: &str) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build_mode(&parse_patch(pd).expect("parses"), false)
    }

    const TEST_LINE: &str = "#N canvas 446 209 231 190 10;\n\
        #X obj 14 9 loadbang;\n#X obj 14 129 line~;\n#X obj 14 152 dac~ 1;\n\
        #X obj 93 73 del 500;\n#X msg 14 73 1 2000;\n#X obj 14 33 t a a a a;\n\
        #X msg 63 73 0;\n#X obj 147 73 del 750;\n#X msg 93 95 1 500;\n#X msg 147 95 1;\n\
        #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 3 0 8 0;\n#X connect 4 0 1 0;\n\
        #X connect 5 0 4 0;\n#X connect 5 1 6 0;\n#X connect 5 2 3 0;\n#X connect 5 3 7 0;\n\
        #X connect 6 0 1 0;\n#X connect 7 0 9 0;\n#X connect 8 0 1 0;\n#X connect 9 0 1 0;\n";

    /// test-line.pd: `t a a a a` fires right to left: del 750, del 500, [0(,
    /// [1 2000( (DESIGN-control section 1, generated C).
    #[test]
    fn test_line_schedule_trigger_order_and_del_sums() {
        let p = plan(TEST_LINE).unwrap().unwrap();
        assert_eq!(
            p.root_ops,
            vec![
                CtlOp::LineJump { node: 1, v: 0.0 },
                CtlOp::LineRamp {
                    node: 1,
                    v: 1.0,
                    ms: 2000.0
                }
            ]
        );
        assert_eq!(p.dispatches.len(), 2);
        assert_eq!(p.dispatches[0].del_node, 7, "del 750 first (outlet 3)");
        assert_eq!(p.dispatches[0].dfs, 0);
        assert_eq!(p.dispatches[1].del_node, 3);
        assert_eq!(p.dispatches[1].dfs, 1);
        assert_eq!(
            p.dispatches[0].ops,
            vec![CtlOp::LineJump { node: 1, v: 1.0 }]
        );
        assert_eq!(
            p.dispatches[1].ops,
            vec![CtlOp::LineRamp {
                node: 1,
                v: 1.0,
                ms: 500.0
            }]
        );
        // The model's event list (DESIGN-control section 3): 24000, 36000 @48k;
        // 22050, 33075 @44.1k.
        let (ts, ord) = p.order_at(48000.0);
        assert_eq!(ts, vec![36000, 24000]);
        assert_eq!(ord, vec![1, 0]);
        let (ts, _) = p.order_at(44100.0);
        assert_eq!(ts, vec![33075, 22050]);
    }

    /// p2: a depth-2 chain `del 10 -> t b b b -> {del 0, del 20, msg}`; the del 0
    /// bang is queued AFTER the synchronous msg of the same instant, and the
    /// chain offsets sum.
    #[test]
    fn depth2_chain_and_del0_order() {
        let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 del 10;\n\
            #X obj 10 70 t b b b;\n#X msg 10 100 -0.3 10;\n#X obj 80 100 del 0;\n\
            #X msg 80 130 0.6 1.3333;\n#X obj 150 100 del 20;\n#X msg 150 130 0.125;\n\
            #X obj 10 160 line~;\n#X obj 10 190 dac~ 1;\n#X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 6 0;\n#X connect 2 2 4 0;\n\
            #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 3 0 8 0;\n#X connect 5 0 8 0;\n\
            #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert!(p.root_ops.is_empty());
        assert_eq!(p.dispatches.len(), 3);
        assert_eq!(p.dispatches[0].parent, None);
        assert_eq!(
            p.dispatches[1].del_node, 4,
            "del 0 (outlet 2) scheduled first"
        );
        assert_eq!(p.dispatches[1].parent, Some(0));
        assert_eq!(p.dispatches[2].del_node, 6);
        assert_eq!(p.dispatches[2].parent, Some(0));
        let (ts, ord) = p.order_at(48000.0);
        assert_eq!(ts, vec![480, 480, 1440]);
        assert_eq!(
            ord,
            vec![0, 1, 2],
            "del 10 instant, then its del 0, then del 20"
        );
    }

    /// `$N`, a float into del's left inlet (sets the delay), and `stop`.
    #[test]
    fn dollar_del_float_and_stop() {
        let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.6 125;\n\
            #X obj 10 70 t a a;\n#X msg 10 100 \\$1 \\$2;\n#X msg 80 100 \\$2;\n\
            #X obj 80 130 del 900;\n#X msg 80 160 stop;\n#X obj 10 200 line~;\n\
            #X obj 10 230 dac~ 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
            #X connect 3 0 7 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";
        let p = plan(pd).unwrap().unwrap();
        let v06 = c_float_literal(0.6);
        assert_eq!(
            p.root_ops,
            vec![CtlOp::LineRamp {
                node: 7,
                v: v06,
                ms: 125.0
            }]
        );
        assert_eq!(p.dispatches.len(), 1);
        assert_eq!(p.dispatches[0].ms, 125.0, "the float $2 set the del time");
        assert_eq!(p.dispatches[0].ops, vec![CtlOp::LineStop { node: 7 }]);
    }

    /// A re-triggered del (clear) keeps only its last scheduling (p7).
    #[test]
    fn retrigger_clears() {
        let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
            #X msg 10 70 50;\n#X obj 10 100 del 100;\n#X msg 10 130 1 20;\n#X obj 10 160 line~;\n\
            #X obj 10 190 dac~ 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n\
            #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(p.dispatches.len(), 1);
        assert_eq!(p.dispatches[0].ms, 50.0);
        assert_eq!(
            p.dispatches[0].dfs, 1,
            "the cancelled first bang kept rank 0"
        );
    }

    #[test]
    fn literals_round_like_c() {
        assert_eq!(c_float_literal(0.6), 0.6f32);
        assert_eq!(c_float_literal(1.3333), 1.3333f32);
        assert_eq!(c_float_literal(-440.0), -440.0f32);
        assert_eq!(phasor_phase_bits(0.25), Some(0x4000_0000));
        assert_eq!(phasor_phase_bits(-0.75), Some(0x4000_0000));
        assert_eq!(phasor_phase_bits(1.0), None);
        assert_eq!(phasor_phase_bits(f32::NAN), None);
        assert_eq!(ms2samples(7.3, 48000.0), 350);
        assert_eq!(ms2samples(-5.0, 48000.0), 0);
    }

    #[test]
    fn non_control_patch_is_not_engaged() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n";
        assert_eq!(plan(pd).unwrap(), None);
    }

    /// Every section-5 shape is a hard error naming the cause.
    #[test]
    fn section5_hard_errors() {
        let head = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 160 line~;\n\
                    #X obj 10 190 dac~ 1;\n#X connect 1 0 2 0;\n";
        // Cycle 63 (B70): the STATIC path's own diagnostics (unchanged); the public build now lowers several of these
        // line~-fed shapes on the run-time queue (their corpus-errors twins are retired, MATCH hvcc).
        let err = |extra: &str| plan_static(&format!("{}{}", head, extra)).unwrap_err();
        // value object: cycle 63 (B70) -- `f` into a queue-driven line~ lowers on the queue (= retired rows
        // herr35_h02_value_f / qe1_float_obj, MATCH hvcc); so does a metro (= herr35_h01_metro)
        let ok = |extra: &str| {
            plan(&format!("{}{}", head, extra))
                .unwrap()
                .unwrap()
                .queue
                .is_some()
        };
        assert!(ok(
            "#X obj 50 50 f 3;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n"
        ));
        assert!(ok(
            "#X obj 50 50 metro 100;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n"
        ));
        // control out (cycle 39: `print` is lowered; cycle 41: `s` is an internal
        // bus; `outlet` keeps the refusal)
        let e = err("#X obj 50 50 outlet;\n#X connect 0 0 3 0;\n");
        assert!(e.contains("control output"), "{}", e);
        // host input
        let e = err("#X obj 50 50 r foo;\n#X connect 3 0 1 0;\n");
        assert!(e.contains("host input"), "{}", e);
        // a signal read by control
        let e = err("#X obj 50 50 env~;\n#X connect 2 0 3 0;\n");
        assert!(e.contains("reads a signal"), "{}", e);
        let e = err("#X msg 50 50 1;\n#X connect 1 0 3 0;\n");
        assert!(e.contains("reads a signal"), "{}", e);
        // tables
        let e = err("#X obj 50 50 tabread t;\n");
        assert!(e.contains("tables"), "{}", e);
        // symbol other than stop
        let e = err("#X msg 50 50 set 3;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
        assert!(e.contains("symbols other than `stop`"), "{}", e);
        // control fan-out (cycle 40: lowered in file order; a binop reached
        // from a del dispatch keeps a refusal)
        let e = err(
            "#X obj 50 50 del 5;\n#X obj 50 80 + 1;\n#X connect 0 0 3 0;\n\
                     #X connect 3 0 4 0;\n#X connect 3 0 1 0;\n",
        );
        assert!(
            e.contains("binop reached from a scheduled del bang"),
            "{}",
            e
        );
        // > 1 loadbang (cycle 49: lowered in hvcc's order; a priority arg is refused)
        let e = err("#X obj 50 50 loadbang 3;\n");
        assert!(e.contains(LOADBANG_PRIORITY_ARG_REFUSAL), "{}", e);
        // self-retriggering del
        let e = err(
            "#X obj 50 50 del 10;\n#X obj 50 80 t b b;\n#X connect 0 0 3 0;\n\
                     #X connect 3 0 4 0;\n#X connect 4 0 3 0;\n#X connect 4 1 1 0;\n",
        );
        assert!(e.contains("self-retriggering"), "{}", e);
        // message into a signal-only object (cycle 36: osc~ / sig~ now take
        // schedule messages, so the example target is abs~)
        let e = err("#X obj 50 50 abs~;\n#X msg 50 80 3;\n#X connect 0 0 4 0;\n\
                     #X connect 4 0 3 0;\n");
        assert!(e.contains("signal-only") && e.contains("`msg`"), "{}", e);
        // message box with a comma
        let e = err("#X msg 50 50 1 \\, 2;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
        assert!(e.contains("`,`"), "{}", e);
        // $N beyond the message
        let e = err("#X msg 50 50 \\$2;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
        assert!(e.contains("beyond"), "{}", e);
        // $0
        let e = err("#X msg 50 50 \\$0;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n");
        assert!(e.contains("$0"), "{}", e);
        // bng with a receive name / with an input
        let e = err("#X obj 50 50 bng 15 250 50 0 empty foo empty 17 7 0 10 -1 -1 -1;\n");
        assert!(e.contains("send/receive"), "{}", e);
        let e = err(
            "#X obj 50 50 bng 15 250 50 0 empty empty empty 17 7 0 10 -1 -1 -1;\n\
             #X connect 0 0 3 0;\n",
        );
        assert!(e.contains("with an input"), "{}", e);
        // trigger cast s / line~ args / del units
        let e = err("#X obj 50 50 t s;\n#X connect 0 0 3 0;\n");
        assert!(e.contains("trigger cast"), "{}", e);
        let e = plan(&head.replace("line~;", "line~ 3;")).unwrap_err();
        assert!(e.contains("line~ creation"), "{}", e);
        let e = err("#X obj 50 50 del 1 2 msec;\n#X connect 0 0 3 0;\n");
        assert!(e.contains("time units"), "{}", e);
        // phasor~ phase that wraps to exactly 1.0 (UB in C)
        let e = plan(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 phasor~ 5;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
        )
        .unwrap_err();
        assert!(e.contains("undefined"), "{}", e);
        // a message into the frequency inlet of a signal-rate phasor~
        let e = plan(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X obj 0 0 osc~ 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 4 0 2 0;\n#X connect 2 0 3 0;\n",
        )
        .unwrap_err();
        assert!(e.contains("signal-rate phasor~"), "{}", e);
    }

    /// Cycle 36: `t b b b` fires right to left: [0.5( -> sig~, [550( -> osc~
    /// frequency, [0.125( -> osc~ phase, all at the loadbang instant.
    #[test]
    fn sig_osc_ops_in_trigger_order() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n\
            #X msg 0 0 0.5;\n#X msg 0 0 550;\n#X msg 0 0 0.125;\n#X obj 0 0 sig~;\n\
            #X obj 0 0 osc~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n\
            #X connect 1 1 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 5 0;\n#X connect 3 0 6 0;\n\
            #X connect 4 0 6 1;\n#X connect 6 0 7 0;\n#X connect 5 0 7 1;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(
            p.root_ops,
            vec![
                CtlOp::SigSet { node: 5, v: 0.5 },
                CtlOp::PhasorFreq { node: 6, f: 550.0 },
                CtlOp::PhasorPhase {
                    node: 6,
                    phase: 0x2000_0000
                },
            ]
        );
        assert_eq!(p.oscs, vec![6]);
        assert_eq!(p.sigs, vec![(5, 0.0)]);
        assert!(p.phasors.is_empty());
    }

    /// Cycle 39: test-print.pd verbatim — bare `t` (= `t b b`), `t a a`, `t f f`,
    /// a `symbol dog` message and two labels, in hvcc's golden order.
    #[test]
    fn print_test_print_order_and_atoms() {
        let pd = "#N canvas 231 101 279 228 10;\n#X obj 33 124 t;\n#X obj 61 124 t b b;\n\
            #X obj 33 32 loadbang;\n#X obj 182 179 print B;\n#X obj 33 178 print A;\n\
            #X obj 106 125 t a a;\n#X msg 155 93 0.5;\n#X obj 155 124 t f f;\n\
            #X msg 76 94 symbol dog;\n#X obj 33 54 t b b b b;\n#X connect 0 0 4 0;\n\
            #X connect 0 1 3 0;\n#X connect 1 0 4 0;\n#X connect 1 1 3 0;\n#X connect 2 0 9 0;\n\
            #X connect 5 0 4 0;\n#X connect 5 1 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 4 0;\n\
            #X connect 7 1 3 0;\n#X connect 8 0 5 0;\n#X connect 9 0 0 0;\n#X connect 9 1 1 0;\n\
            #X connect 9 2 8 0;\n#X connect 9 3 6 0;\n";
        let p = plan(pd).unwrap().unwrap();
        let pr = |l: &str, a: Vec<MAtom>| CtlOp::Print {
            label: l.to_string(),
            atoms: a,
        };
        let dog = || vec![MAtom::Sym("symbol".into()), MAtom::Sym("dog".into())];
        assert_eq!(
            p.root_ops,
            vec![
                pr("B", vec![MAtom::F(0.5)]),
                pr("A", vec![MAtom::F(0.5)]),
                pr("B", dog()),
                pr("A", dog()),
                pr("B", vec![MAtom::Bang]),
                pr("A", vec![MAtom::Bang]),
                pr("B", vec![MAtom::Bang]),
                pr("A", vec![MAtom::Bang]),
            ]
        );
        assert!(p.dispatches.is_empty());
    }

    /// Cycle 39: default label, raw-text label, `$N` substitution of a symbol,
    /// the naked `$` symbol, `t f` dropping a symbol, `stop` printed as a symbol.
    #[test]
    fn print_labels_dollars_and_casts() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n\
            #X msg 0 0 0.25 dog;\n#X msg 0 0 \\$2 \\$1 $;\n#X obj 0 0 print;\n#X msg 0 0 symbol zz;\n\
            #X obj 0 0 t f a;\n#X obj 0 0 print 1.50;\n#X msg 0 0 stop;\n#X connect 0 0 1 0;\n\
            #X connect 1 2 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 1 1 5 0;\n\
            #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 1 7 0;\n#X connect 1 0 8 0;\n\
            #X connect 8 0 4 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(
            p.root_ops,
            vec![
                CtlOp::Print {
                    label: "print".into(),
                    atoms: vec![
                        MAtom::Sym("dog".into()),
                        MAtom::F(0.25),
                        MAtom::Sym("$".into())
                    ]
                },
                CtlOp::Print {
                    label: "1.50".into(),
                    atoms: vec![MAtom::Sym("symbol".into()), MAtom::Sym("zz".into())]
                },
                CtlOp::Print {
                    label: "print".into(),
                    atoms: vec![MAtom::Stop]
                },
            ],
            "t f a: `a` (outlet 1) first, then `f` drops the symbol message"
        );
    }

    /// Cycle 39: a bare `t` is `t b b` (PdTriggerObject.py:40-42).
    #[test]
    fn bare_trigger_is_t_b_b() {
        let n = crate::pdparse::parse_patch("#N canvas 0 0 1 1 10;\n#X obj 0 0 t;\n")
            .unwrap()
            .nodes[0]
            .clone();
        assert_eq!(trigger_casts(&n).unwrap(), vec![Cast::B, Cast::B]);
    }

    /// Cycle 39: the refusals that stay — a symbol that can reach a non-print
    /// target, a print fed from a del dispatch, a label with `$`, and every
    /// pre-existing diagnostic text unchanged.
    #[test]
    fn print_refusals() {
        let head = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n";
        // symbol into a t whose other outlet reaches line~: cycle 63 (B70) -- line~ is a queue target and ignores
        // a symbol (sLine_onMessage), so the patch lowers on the queue (= retired row herr39_e03, MATCH hvcc)
        let q = plan(&format!(
            "{}#X msg 0 0 symbol a;\n#X obj 0 0 t a a;\n#X obj 0 0 print;\n#X obj 0 0 line~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 2 1 4 0;\n#X connect 4 0 5 0;\n",
            head
        ))
        .unwrap()
        .unwrap();
        assert!(q.queue.is_some());
        // print reached from a del dispatch
        let e = plan_static(&format!(
            "{}#X obj 0 0 del 10;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            head
        ))
        .unwrap_err();
        assert!(e.contains("reached from a scheduled del bang"), "{}", e);
        // a `$` in the label
        let e = plan(&format!(
            "{}#X obj 0 0 print \\$0-x;\n#X connect 0 0 1 0;\n",
            head
        ))
        .unwrap_err();
        assert!(e.contains("print label"), "{}", e);
        // an unconnected symbol message box keeps its refusal
        let e = plan(&format!(
            "{}#X msg 0 0 hello;\n#X obj 0 0 print;\n#X connect 0 0 2 0;\n",
            head
        ))
        .unwrap_err();
        assert!(e.contains("symbols other than `stop`"), "{}", e);
    }

    /// Cycle 39: hvcc's width suffix (`, f N`) is stripped (test-width.pd).
    #[test]
    fn width_suffix_is_ignored() {
        let pd = "#N canvas 447 194 167 93 10;\n#X obj 15 10 loadbang, f 13;\n\
            #X obj 15 56 print, f 10;\n#X msg 15 33 hello, f 9;\n#X connect 0 0 2 0;\n\
            #X connect 2 0 1 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(
            p.root_ops,
            vec![CtlOp::Print {
                label: "print".into(),
                atoms: vec![MAtom::Sym("hello".into())]
            }]
        );
    }

    // ---- cycle 40 (w1-ctlbinop) ------------------------------------------

    #[test]
    fn binop_eval_matches_hvcc_c() {
        use BinOp::*;
        assert_eq!(binop_eval(Add, 5.0, 7.0).unwrap(), 12.0);
        assert_eq!(binop_eval(Sub, 5.0, 7.0).unwrap(), -2.0);
        assert_eq!(binop_eval(Mul, 5.0, 7.0).unwrap(), 35.0);
        assert_eq!(binop_eval(Div, 5.0, 7.0).unwrap(), 5.0f32 / 7.0f32);
        assert_eq!(binop_eval(Div, 5.0, 0.0).unwrap(), 0.0); // (k!=0)?f/k:0
        assert_eq!(binop_eval(IntDiv, 13.0, 4.0).unwrap(), 3.0); // (int)13/(int)4
        assert_eq!(binop_eval(IntDiv, 13.0, 0.0).unwrap(), 0.0); // ik==0 -> 0
                                                                 // NaN result is refused (sign/payload target-defined)
        assert!(binop_eval(Mul, f32::INFINITY, 0.0).is_err());
        // out-of-range float -> int is UB -> refused
        assert!(binop_eval(IntDiv, 3e9, 2.0).is_err());
    }

    /// Fan-out from one outlet fires its receivers in `#X connect` FILE order
    /// (hvcc's order). loadbang -> msg3 (file-first) then two prints on msg 2's
    /// own fan-out (Y before X before the plain one).
    #[test]
    fn fanout_is_connect_file_order() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X msg 0 0 1;\n\
            #X msg 0 0 2;\n#X obj 0 0 print;\n#X obj 0 0 print X;\n#X obj 0 0 print Y;\n\
            #X connect 0 0 3 0;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 4 0;\n\
            #X connect 2 0 4 0;\n#X connect 3 0 6 0;\n#X connect 3 0 5 0;\n#X connect 3 0 4 0;\n";
        let p = plan(pd).unwrap().unwrap();
        let labels: Vec<(String, f32)> = p
            .root_ops
            .iter()
            .map(|o| match o {
                CtlOp::Print { label, atoms } => match atoms[..] {
                    [MAtom::F(v)] => (label.clone(), v),
                    _ => panic!("float atom"),
                },
                _ => panic!("print"),
            })
            .collect();
        // loadbang outlet fans out in file order 3,1,2; the receiver of a msg
        // box is its own fan-out — but each msg box forwards to its targets, so
        // msg 3's and msg 2's prints interleave as hvcc emits them. Verified
        // line-exact against hvcc in ctlvec-pdlang (f1_fanout_msgs).
        assert_eq!(
            labels,
            vec![
                ("Y".into(), 2.0),
                ("X".into(), 2.0),
                ("print".into(), 2.0),
                ("print".into(), 3.0),
                ("print".into(), 1.0),
            ]
        );
    }

    /// A list `a b` into a stateful binop's left inlet: right := b, then output
    /// op(a, b) (cBinop_onMessage: `if (msg_isFloat(m,1)) o->k = msg_getFloat(m,1)`).
    #[test]
    fn binop_list_split_and_cold_store() {
        // stateful + : right inlet connected. msg `5 7` -> + -> 12; then a lone
        // `2` into the left inlet reuses the stored 7 -> 9.
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n\
            #X msg 0 0 5 7;\n#X msg 0 0 2;\n#X obj 0 0 + 0;\n#X obj 0 0 print;\n\
            #X msg 0 0 1;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
            #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 4 1;\n";
        // node 6 (an unfired msg `1`) wires the right inlet, so + is the stateful
        // form; its own box never fires (no loadbang edge).
        let p = plan(pd).unwrap().unwrap();
        let vals: Vec<f32> = p
            .root_ops
            .iter()
            .map(|o| match o {
                CtlOp::Print { atoms, .. } => match atoms[..] {
                    [MAtom::F(v)] => v,
                    _ => panic!(),
                },
                _ => panic!(),
            })
            .collect();
        assert_eq!(vals, vec![12.0, 9.0]);
    }

    /// The constant `_k` form (right inlet NOT connected): a list `5 7` uses 7
    /// as the operand but does NOT store it; a later lone float reuses the
    /// creation arg. `+ 4` with `5 7` -> 12, then `2` -> 6.
    #[test]
    fn binop_k_form_does_not_store_list() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n\
            #X msg 0 0 5 7;\n#X msg 0 0 2;\n#X obj 0 0 + 4;\n#X obj 0 0 print;\n\
            #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n\
            #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
        let p = plan(pd).unwrap().unwrap();
        let vals: Vec<f32> = p
            .root_ops
            .iter()
            .map(|o| match o {
                CtlOp::Print { atoms, .. } => match atoms[..] {
                    [MAtom::F(v)] => v,
                    _ => panic!(),
                },
                _ => panic!(),
            })
            .collect();
        assert_eq!(vals, vec![12.0, 6.0]);
    }

    #[test]
    fn b34_nonfinite_arg_refused_and_overflow_ok() {
        use crate::pdparse::{check_nonfinite_args, is_nonfinite_text, parse_patch};
        assert!(
            is_nonfinite_text("inf") && is_nonfinite_text("-NaN") && is_nonfinite_text("Infinity")
        );
        assert!(!is_nonfinite_text("1e39") && !is_nonfinite_text("info"));
        let p = parse_patch(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ inf;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n",
        )
        .unwrap();
        let e = check_nonfinite_args(&p).unwrap_err();
        assert!(e.contains("sig~") && e.contains("inf"), "{}", e);
        // overflow stays a number (accepted)
        let p = parse_patch(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1e39;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n",
        )
        .unwrap();
        assert!(check_nonfinite_args(&p).is_ok());
        // a label arg (print) is a string, not refused
        let p = parse_patch(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print nan;\n\
             #X connect 0 0 1 0;\n",
        )
        .unwrap();
        assert!(check_nonfinite_args(&p).is_ok());
    }

    #[test]
    fn empty_and_hanging_binop_are_control_only() {
        use crate::control::is_control_only;
        use crate::pdparse::parse_patch;
        let empty = parse_patch("#N canvas 0 0 1 1 10;\n").unwrap();
        assert!(is_control_only(&empty));
        // test-hanging_binop: loadbang -> t a a a -> unconnected `+` objects
        let p = parse_patch(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print;\n#X obj 0 0 +;\n\
             #X obj 0 0 +;\n#X msg 0 0 1;\n#X obj 0 0 t a a a;\n#X connect 0 0 4 0;\n\
             #X connect 2 0 1 0;\n#X connect 3 0 1 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 1;\n",
        )
        .unwrap();
        assert!(is_control_only(&p));
    }

    // ---- cycle 41 (w2-ctlmsg) --------------------------------------------

    fn prints(p: &ControlPlan) -> Vec<String> {
        p.root_ops
            .iter()
            .map(|o| match o {
                CtlOp::Print { label, atoms } => {
                    let a: Vec<String> = atoms
                        .iter()
                        .map(|x| match x {
                            MAtom::F(v) => format!("{}", v),
                            MAtom::Bang => "bang".into(),
                            MAtom::Stop => "stop".into(),
                            MAtom::Sym(s) => s.clone(),
                        })
                        .collect();
                    format!("{}: {}", label, a.join(" "))
                }
                other => panic!("not a print: {:?}", other),
            })
            .collect()
    }

    /// hvcc's PdMessageObject split: local parts by `\,`, remote by `\;`, empty
    /// parts dropped, a LEADING `\;` leaves the first part local (quirk kept).
    #[test]
    fn split_msg_matches_pd2hv() {
        let n = |body: &str| Node {
            index: 0,
            kind: NodeKind::Placeholder,
            name: "msg".into(),
            args: vec![],
            body: body.split_whitespace().map(|t| t.to_string()).collect(),
        };
        let s = split_msg(&n("_ \\; bla 1 \\; die \\$1 2 \\; blub 4 \\, \\$2 1")).unwrap();
        assert_eq!(s.local, vec![vec!["_".to_string()]]);
        assert_eq!(s.remote.len(), 3);
        assert_eq!(s.remote[2].0, "blub");
        assert_eq!(s.remote[2].1.join(" "), "4 \\, $2 1");
        let s = split_msg(&n("message 1 \\, message 2 \\;")).unwrap();
        assert_eq!(s.local.len(), 2);
        assert!(s.remote.is_empty());
        let s = split_msg(&n("\\; x 1")).unwrap();
        assert_eq!(s.local, vec![vec!["x".to_string(), "1".to_string()]]);
        assert!(split_msg(&n("a \\; \\; b 1")).is_err());
    }

    /// `,` parts are sent one after another, each with its own `$N`.
    #[test]
    fn comma_parts_in_order_with_dollars() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3 4;\n\
            #X msg 0 0 \\$2 \\$1 \\, sym \\$1 \\, \\$1 \\$2 \\$1;\n#X obj 0 0 print;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(
            prints(&p),
            vec!["print: 4 3", "print: sym 3", "print: 3 4 3"]
        );
    }

    /// test-remote-msg.pd: remote parts fire after the upstream outlet's file
    /// connections, `$N` from the ORIGINAL incoming message, `\,` inside a remote.
    #[test]
    fn remote_parts_after_fanout() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 r bla;\n\
            #X obj 0 0 print;\n#X obj 0 0 r die;\n#X obj 0 0 r blub;\n#X msg 0 0 3 2;\n\
            #X msg 0 0 _ \\; bla 1 \\; die \\$1 2 \\; blub 4 \\, \\$2 1;\n\
            #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 3 0 2 0;\n#X connect 4 0 2 0;\n\
            #X connect 5 0 6 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(
            prints(&p),
            vec!["print: 1", "print: 3 2", "print: 4", "print: 2 1"]
        );
    }

    /// Receivers of one bus fire in FILE order (not connect order, not x).
    #[test]
    fn bus_receivers_in_file_order() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 s x;\n\
            #X obj 200 0 r x;\n#X obj 300 0 r x;\n#X obj 250 0 r x;\n#X obj 0 0 print A;\n\
            #X obj 0 0 print B;\n#X obj 0 0 print C;\n#X connect 0 0 1 0;\n\
            #X connect 4 0 7 0;\n#X connect 3 0 6 0;\n#X connect 2 0 5 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(prints(&p), vec!["A: bang", "B: bang", "C: bang"]);
        // an `s` with no receiver is a no-op; cycle 52 (D102): an `r` with no sender never fires
        // (lowered, one warning; it was refused as host input before)
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 s nobody;\n\
            #X obj 0 0 r foo;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert!(prints(&p).is_empty());
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    }

    /// Deeper receivers fire first (sub-patch), and sub-patch inlets are ordered
    /// by x position.
    #[test]
    fn subpatch_depth_first_and_inlet_x_order() {
        let pd = "#N canvas 0 0 500 300 10;\n#X obj 10 10 r w;\n#X obj 10 40 print TOP;\n\
            #X obj 100 10 loadbang;\n#X obj 100 40 t b b;\n#X obj 200 70 s w;\n#X msg 100 70 4;\n\
            #X msg 150 70 10;\n#N canvas 0 0 200 200 sub 0;\n#X obj 10 10 r w;\n\
            #X obj 10 40 print SUB;\n#X connect 0 0 1 0;\n#X restore 300 40 pd sub;\n\
            #N canvas 0 0 200 200 sub2 0;\n#X obj 100 10 inlet;\n#X obj 10 10 inlet;\n\
            #X obj 10 50 -;\n#X obj 10 90 outlet;\n#X connect 0 0 2 1;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n#X restore 400 40 pd sub2;\n#X obj 400 100 print O;\n\
            #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 3 0 5 0;\n\
            #X connect 3 0 6 0;\n#X connect 5 0 8 1;\n#X connect 6 0 8 0;\n#X connect 8 0 9 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(prints(&p), vec!["SUB: bang", "TOP: bang", "O: 6"]);
    }

    /// B37 and the cycle-41 refusals.
    #[test]
    fn ctlmsg_refusals() {
        let head = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n";
        let e = plan(&format!(
            "{}#X obj 0 0 + 1;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 1 1;\n\
             #X connect 1 0 2 0;\n",
            head
        ))
        .unwrap_err();
        assert!(e.contains("connected to its own inlet"), "{}", e);
        // `,` message reached from a del dispatch: the pre-cycle-41 text
        let e = plan_static(&format!(
            "{}#X obj 0 0 del 1;\n#X msg 0 0 1 \\, 2;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            head
        ))
        .unwrap_err();
        assert!(e.contains(SEQ_REFUSAL), "{}", e);
        // a send from a del dispatch
        let e = plan_static(&format!(
            "{}#X obj 0 0 del 1;\n#X obj 0 0 s x;\n#X obj 0 0 r x;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
            head
        ))
        .unwrap_err();
        assert!(
            e.contains("control send reached from a scheduled del"),
            "{}",
            e
        );
        // `;` fed from outlet 1
        let e = plan(&format!(
            "{}#X obj 0 0 t b b;\n#X msg 0 0 a \\; x 1;\n#X obj 0 0 r x;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 3 0 4 0;\n",
            head
        ))
        .unwrap_err();
        assert!(e.contains("OUTLET 0"), "{}", e);
    }

    // ---- cycle 42 (w1-ctlmath) ------------------------------------------

    /// Every new `cBinop_perform_op` case, values derived from HvControlBinop.c:24-61.
    #[test]
    fn binop_eval_cycle42_ops_match_hvcc_c() {
        use BinOp::*;
        let ev = |op, f, k| binop_eval(op, f, k).unwrap();
        // HV_BINOP_MOD_BIPOLAR: (float)((int)f % (int)k), ik == 0 -> 0
        assert_eq!(ev(ModBi, -7.9, 3.0), -1.0);
        assert_eq!(ev(ModBi, 7.0, 0.5), 0.0);
        assert!(binop_eval(ModBi, -2147483648.0, -1.0).is_err()); // INT_MIN % -1
        assert!(binop_eval(ModBi, 3e9, 2.0).is_err()); // (int) 3e9
                                                       // HV_BINOP_MOD_UNIPOLAR: k == 0 -> 0; f < 0 -> f + fabsf(k)
        assert_eq!(ev(ModUni, -7.9, 3.0), 2.0);
        assert_eq!(ev(ModUni, 7.9, -3.0), 1.0);
        assert_eq!(ev(ModUni, -7.0, -2.5), 1.5);
        assert_eq!(ev(ModUni, -6.0, 0.0), 0.0);
        assert_eq!(ev(ModUni, -100.0, 4.0), 0.0);
        let e = binop_eval(ModUni, 3.0, 0.5).unwrap_err();
        assert!(e.contains("divides by zero"), "{}", e);
        // shifts / bitwise on (int) casts
        assert_eq!(ev(Shl, -3.7, 2.0), -12.0);
        assert_eq!(ev(Shl, 5.0, 7.0), 640.0);
        assert_eq!(ev(Shl, 1.0, 31.0), -2147483648.0);
        assert_eq!(ev(Shr, -9.0, 1.0), -5.0);
        assert_eq!(ev(Shr, 4.0, 3.0), 0.0);
        assert!(binop_eval(Shl, 1.0, 32.0)
            .unwrap_err()
            .contains("outside 0..31"));
        assert!(binop_eval(Shr, 1.0, -1.0)
            .unwrap_err()
            .contains("outside 0..31"));
        assert_eq!(ev(BitAnd, -1.5, 6.0), 6.0);
        assert_eq!(ev(BitAnd, 5.0, 7.0), 5.0);
        assert_eq!(ev(BitOr, 12.7, 1.9), 13.0);
        assert_eq!(ev(BitOr, 4.0, 3.0), 7.0);
        // comparisons + logical (f32 compares, 1.0f / 0.0f)
        assert_eq!(ev(Eq, 0.0, -0.0), 1.0);
        assert_eq!(ev(Neq, 0.0, -0.0), 0.0);
        assert_eq!(ev(Lt, 4.0, 5.0), 1.0);
        assert_eq!(ev(Lte, 5.0, 5.0), 1.0);
        assert_eq!(ev(Gt, 5.0, 5.0), 0.0);
        assert_eq!(ev(Gte, 5.0, 5.0), 1.0);
        assert_eq!(ev(LogAnd, 2.0, 0.0), 0.0);
        assert_eq!(ev(LogAnd, 2.0, -3.0), 1.0);
        assert_eq!(ev(LogOr, 0.0, 5.0), 1.0);
        assert_eq!(ev(LogOr, 0.0, -0.0), 0.0);
        // fmaxf / fminf; +0 / -0 refused
        assert_eq!(ev(Max, 2.0, 100.0), 100.0);
        assert_eq!(ev(Min, -4.5, 3.0), -4.5);
        assert!(binop_eval(Max, -0.0, 0.0).unwrap_err().contains("+0 / -0"));
        assert!(binop_eval(Min, 0.0, -0.0).is_err());
        assert_eq!(ev(Max, 0.0, 0.0), 0.0);
        // pow: (f > 0) ? powf(f, k) : 0
        assert_eq!(ev(Pow, -5.0, 2.0), 0.0);
        assert_eq!(ev(Pow, 0.0, 2.0), 0.0);
        assert_eq!(ev(Pow, 3.0, 2.0), 9.0);
        assert_eq!(ev(Pow, 2.0, -2.0), 0.25);
        assert_eq!(ev(Pow, 10.0, 40.0), f32::INFINITY);
        // atan2: (0, 0) -> 0, else atan2f
        assert_eq!(ev(Atan2, 0.0, 0.0), 0.0);
        assert_eq!(ev(Atan2, 0.0, -2.0), std::f32::consts::PI);
        assert_eq!(ev(Atan2, 1.0, 1.0), 1.0f32.atan2(1.0));
    }

    /// `cUnop_onMessage` (HvControlUnop.c:19-51).
    #[test]
    fn unop_eval_matches_hvcc_c() {
        use UnOp::*;
        let ev = |op, f| unop_eval(op, f).unwrap();
        assert_eq!(ev(Abs, -14.3), 14.3);
        assert!(ev(Abs, -0.0).is_sign_positive());
        assert_eq!(ev(Sin, 0.0), 0.0);
        assert_eq!(ev(Cos, 0.0), 1.0);
        assert!(ev(Tan, -0.0).is_sign_negative());
        assert_eq!(ev(Atan, 3.7), 3.7f32.atan());
        assert_eq!(ev(Exp, 2.0), 2.0f32.exp());
        assert_eq!(ev(Log, -2.0), 0.0); // f > 0 guard
        assert_eq!(ev(Log, 0.0), 0.0);
        assert_eq!(ev(Log, 3.7), 3.7f32.ln());
        // log2 / log10 are `K * logf(f)` with C float literals, NOT log2f / log10f
        // (the C literals round to the same binary32 as LOG2_E / LOG10_E)
        assert_eq!(unop_k_log2(), std::f32::consts::LOG2_E);
        assert_eq!(unop_k_log10(), std::f32::consts::LOG10_E);
        assert_eq!(ev(Log2, 3.7), std::f32::consts::LOG2_E * 3.7f32.ln());
        assert_eq!(ev(Log10, 3.7), std::f32::consts::LOG10_E * 3.7f32.ln());
        assert_eq!(ev(Log2, -1.0), 0.0);
        assert_eq!(ev(Sqrt, -100.0), 0.0);
        assert_eq!(ev(Sqrt, 10000.0), 100.0);
        assert!(ev(Sqrt, -0.0).is_sign_positive());
        assert_eq!(ev(Wrap, -0.25), 0.75);
        assert_eq!(ev(Wrap, 0.75), 0.75);
        assert_eq!(ev(Wrap, -3.0), 0.0);
        assert_eq!(ev(Wrap, 1000.92), 1000.92f32 - 1000.0);
        assert!(unop_eval(Sin, f32::INFINITY).unwrap_err().contains("NaN"));
        assert_eq!(exp_clamp(), 87.3365f32);
    }

    #[test]
    fn number_object_value() {
        let obj = |name: &str| Node {
            index: 0,
            kind: NodeKind::Object,
            name: name.into(),
            args: vec![],
            body: vec![],
        };
        assert_eq!(float_obj_value(&obj("1")), Some(1.0));
        assert_eq!(float_obj_value(&obj("-2.5")), Some(-2.5));
        assert_eq!(float_obj_value(&obj("1e3")), Some(1000.0));
        assert_eq!(float_obj_value(&obj("0.1")), Some(0.1f32));
        assert_eq!(float_obj_value(&obj("inf")), None);
        assert_eq!(float_obj_value(&obj("nan")), None);
        assert_eq!(float_obj_value(&obj("f")), None);
        assert_eq!(float_obj_value(&obj("1e39")), Some(f32::INFINITY));
    }

    const HEAD42: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n";

    /// test-eq's shape: a number object `1` banged, `== 0` cold / hot.
    #[test]
    fn number_object_and_comparison_fanout() {
        let p = plan(&format!(
            "{}#X obj 0 0 t b b;\n#X obj 0 0 3.5;\n#X obj 0 0 == 3.5;\n#X obj 0 0 print;\n\
             #X msg 0 0 7 8;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 1 0 5 0;\n#X connect 5 0 2 0;\n#X connect 2 0 4 0;\n",
            HEAD42
        ))
        .unwrap()
        .unwrap();
        // bang -> 3.5 -> (== 3.5) 1, and print 3.5; then `7 8` -> var stores 7,
        // passes `7 8` -> (== k form, k = 8) 7 == 8 -> 0, and print `7 8`.
        assert_eq!(
            prints(&p),
            vec!["print: 1", "print: 3.5", "print: 0", "print: 7 8"]
        );
    }

    /// Cycle 65 (fm1-cycle65 [D3]): pd2hv makes `__var float(class)` and DROPS a number class's
    /// other args, so `[3 4]` (the retired row ctl42_e12) and `[-3 junk]` (a `$1 junk` class
    /// after substitution) behave as `[3]` / `[-3]`.
    #[test]
    fn fm1_cycle65_number_class_args_dropped() {
        let p = plan(&format!(
            "{}#X obj 0 0 t b b;\n#X msg 0 0 4;\n#X obj 0 0 3 4;\n#X obj 0 0 -3 junk;\n\
             #X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 1 4 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n",
            HEAD42
        ))
        .unwrap()
        .unwrap();
        assert_eq!(prints(&p), vec!["print: -3", "print: 4"]);
    }

    #[test]
    fn exp_clamp_list_and_wrap_and_bang_obj() {
        let p = plan(&format!(
            "{}#X obj 0 0 t b b b;\n#X msg 0 0 200 1;\n#X msg 0 0 88;\n#X msg 0 0 abc;\n\
             #X obj 0 0 exp;\n#X obj 0 0 wrap;\n#X obj 0 0 bang;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
             #X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 3 0 6 0;\n#X connect 4 0 7 0;\n\
             #X connect 4 0 6 0;\n#X connect 5 0 8 0;\n#X connect 6 0 8 0;\n#X connect 7 0 8 0;\n",
            HEAD42
        ))
        .unwrap()
        .unwrap();
        let e1 = 1.0f32.exp();
        let e2 = 87.3365f32.exp();
        assert_eq!(
            prints(&p),
            vec![
                format!("print: {}", e1),
                format!("print: {}", e2),
                format!("print: {}", 88.0f32 - 88.0),
                "print: bang".to_string(),
            ]
        );
    }

    /// pd2hv passes `k = 0.0` for a binop with no creation arg (the cycle-40
    /// default 1 for `/` was not hvcc's; `pow` 6^0 = 1); atan2 starts at 1 (heavy.ir.json).
    #[test]
    fn no_arg_binop_defaults_are_pd2hv_zero() {
        for (cls, want) in [
            ("/", "0"),
            ("mod", "0"),
            ("%", "0"),
            ("pow", "1"),
            ("atan2", ""),
        ] {
            let p = plan(&format!(
                "{}#X msg 0 0 6;\n#X obj 0 0 {};\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                HEAD42, cls
            ))
            .unwrap()
            .unwrap();
            let want = if cls == "atan2" {
                format!("print: {}", 6.0f32.atan2(1.0))
            } else {
                format!("print: {}", want)
            };
            assert_eq!(prints(&p), vec![want], "{}", cls);
        }
    }

    #[test]
    fn hv_obj_log2_subpatch_is_one_unop() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print;\n\
                  #X msg 0 0 8;\n#N canvas 0 0 10 10 @hv_obj 0;\n#X obj 0 0 inlet;\n\
                  #X obj 0 0 outlet;\n#X connect 0 0 1 0;\n#X restore 0 0 pd @hv_obj log2;\n\
                  #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n";
        let p = plan(pd).unwrap().unwrap();
        assert_eq!(
            prints(&p),
            vec![format!("print: {}", std::f32::consts::LOG2_E * 8.0f32.ln())]
        );
    }

    #[test]
    fn ctlmath_refusals() {
        let one = |obj: &str, msg: &str| {
            plan(&format!(
                "{}#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                HEAD42, msg, obj
            ))
        };
        let e = one("sqrt 2", "4").unwrap_err();
        assert!(e.contains("a control unop takes no creation arg"), "{}", e);
        let e = one("atan2 2", "4").unwrap_err();
        assert!(e.contains("`atan2` creation arg is ignored"), "{}", e);
        let e = one("mod 0.5", "3").unwrap_err();
        assert!(e.contains("divides by zero"), "{}", e);
        let e = one("<< 32", "1").unwrap_err();
        assert!(e.contains("outside 0..31"), "{}", e);
        let e = one("max 0", "-0").unwrap_err();
        assert!(e.contains("+0 / -0"), "{}", e);
        let e = one("2", "dog").unwrap_err();
        assert!(e.contains("symbol"), "{}", e);
        let e = one("sin", "1e39").unwrap_err();
        assert!(e.contains("NaN"), "{}", e);
        // an unop reached from a del dispatch
        let e = plan_static(&format!(
            "{}#X obj 0 0 del 1;\n#X msg 0 0 1;\n#X obj 0 0 abs;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            HEAD42
        ))
        .unwrap_err();
        assert!(
            e.contains("control unop reached from a scheduled del"),
            "{}",
            e
        );
        // the remaining value-computation classes keep their old text (B26);
        // cycle 43: `f` into a print is lowered, `list` stays refused. Cycle 47: `random` is
        // libs/pd/random.pd now; an output before any `seed` is refused for its real cause
        // (hvcc's build-dependent compile-time seed; no corpus-errors row carried the old text).
        let e = one("random 4", "1").unwrap_err();
        assert!(e.contains(RANDOM_SEED_REFUSAL), "{}", e);
        assert_eq!(prints(&one("f", "1").unwrap().unwrap()), vec!["print: 1"]);
    }

    // ---- cycle 43 (w2-ctlvalue) ------------------------------------------

    /// loadbang -> `t b b ...` (one outlet per message, fired right to left, so
    /// `msgs` run in list order) -> each message box -> (`obj`, inlet) -> prints.
    /// `outs` = the print label per outlet of `obj`.
    fn vplan(obj: &str, msgs: &[(&str, usize)], outs: &[&str]) -> Result<Vec<String>, String> {
        let k = msgs.len();
        let mut s = format!("{}#X obj 0 0 t{};\n", HEAD42, " b".repeat(k));
        for (m, _) in msgs {
            s += &format!("#X msg 0 0 {};\n", m);
        }
        let ob = 2 + k;
        s += &format!("#X obj 0 0 {};\n", obj);
        for l in outs {
            s += &format!("#X obj 0 0 print {};\n", l);
        }
        s += "#X connect 0 0 1 0;\n";
        for (i, (_, inl)) in msgs.iter().enumerate() {
            s += &format!("#X connect 1 {} {} 0;\n", k - 1 - i, 2 + i);
            s += &format!("#X connect {} 0 {} {};\n", 2 + i, ob, inl);
        }
        for j in 0..outs.len() {
            s += &format!("#X connect {} {} {} 0;\n", ob, j, ob + 1 + j);
        }
        plan(&s).map(|p| prints(&p.expect("control")))
    }

    #[test]
    fn hv_hash_matches_hvcc() {
        // HeavyObject.get_hash / hv_string_to_hash (MurmurHash2, seed 0 ^ len),
        // values computed by hvcc's Python get_hash.
        assert_eq!(atom_hash(&MAtom::Bang), 0xFFFF_FFFF);
        assert_eq!(atom_hash(&MAtom::F(1.0)), 0x3F80_0000);
        assert_eq!(atom_hash(&MAtom::F(-0.0)), 0x8000_0000);
        assert_eq!(hv_hash_str(""), 0);
        // case labels hvcc generated (harness/evidence/ctlvalue-cycle43/hvcc_C_quotes.txt)
        assert_eq!(hv_hash_str("symbol"), 0x06D6_0E6E);
        assert_eq!(hv_hash_str("set"), 0x3E00_4DAB);
        assert_eq!(hv_hash_str("stop"), 0x7A5B_032D);
        assert_eq!(hv_hash_str("a"), 0x9268_5F5E);
        assert_eq!(hv_hash_str("float"), 0xE270_CAB2);
        // every tail length (0..3) and a 4-byte block take distinct paths
        let hs: Vec<u32> = ["a", "ab", "abc", "abcd", "abcde", "symbol"]
            .iter()
            .map(|s| hv_hash_str(s))
            .collect();
        let uniq: HashSet<u32> = hs.iter().copied().collect();
        assert_eq!(uniq.len(), hs.len());
    }

    #[test]
    fn f_and_i_cold_hot_lists() {
        let r = vplan(
            "f 2.5",
            &[("bang", 0), ("7", 1), ("bang", 0), ("3 9", 0)],
            &["F"],
        )
        .unwrap();
        assert_eq!(r, vec!["F: 2.5", "F: 7", "F: 3 9"]);
        // int.pd: f -> t a a -> `> 0` -> if -> floor (true) / ceil (false)
        let r = vplan(
            "i 9.7",
            &[
                ("bang", 0),
                ("-2.5", 1),
                ("bang", 0),
                ("4.9 1", 0),
                ("-0.5", 0),
            ],
            &["I"],
        )
        .unwrap();
        assert_eq!(r, vec!["I: 9", "I: -2", "I: 4", "I: -0"]);
        let e = vplan("f", &[("symbol x", 0)], &["F"]).unwrap_err();
        assert!(e.contains("a symbol into `f` / `float`"), "{}", e);
        assert!(e.contains("(inside `f`, node"), "{}", e);
        let e = vplan("int foo", &[("1", 0)], &["I"]).unwrap_err();
        assert!(e.contains("is not a finite number"), "{}", e);
        let e = vplan("f 1 2", &[("1", 0)], &["F"]).unwrap_err();
        assert!(e.contains("takes at most 1 creation arg"), "{}", e);
    }

    #[test]
    fn change_repeats_set_and_signed_zero() {
        let r = vplan(
            "change 3",
            &[
                ("3", 0),
                ("4", 0),
                ("4", 0),
                ("set 9", 0),
                ("9", 0),
                ("bang", 0),
                ("set", 0),
                ("-0", 0),
                ("2 5", 0),
            ],
            &["C"],
        )
        .unwrap();
        assert_eq!(r, vec!["C: 4", "C: 9", "C: -0", "C: 2"]);
        // -0 != 0 is false in C: not a change
        let r = vplan("change", &[("-0", 0), ("bang", 0)], &["C"]).unwrap();
        assert_eq!(r, vec!["C: 0"]);
    }

    #[test]
    fn moses_spigot_swap_clip() {
        // moses' `>=` is stateful only when its right inlet is wired (a list stores k)
        let r = vplan(
            "moses 5",
            &[
                ("5", 0),
                ("4.99", 0),
                ("10", 1),
                ("7", 0),
                ("8 2", 0),
                ("7", 0),
            ],
            &["L", "R"],
        )
        .unwrap();
        assert_eq!(r, vec!["R: 5", "L: 4.99", "L: 7", "R: 8 2", "R: 7"]);
        let r = vplan("moses 5", &[("4 2", 0), ("4", 0)], &["L", "R"]).unwrap();
        assert_eq!(
            r,
            vec!["R: 4 2", "L: 4"],
            "unwired right inlet: the `_k` form"
        );
        let r = vplan(
            "spigot",
            &[
                ("1", 0),
                ("0.5", 1),
                ("x 1", 0),
                ("-0", 1),
                ("2", 0),
                ("3 4", 1),
                ("bang", 0),
            ],
            &["S"],
        )
        .unwrap();
        assert_eq!(r, vec!["S: x 1", "S: bang"]);
        let r = vplan(
            "swap 2",
            &[("9", 0), ("5", 1), ("bang", 0), ("1 2", 0), ("symbol z", 0)],
            &["L", "R"],
        )
        .unwrap();
        assert_eq!(
            r,
            vec!["R: 9", "L: 2", "R: 9", "L: 5", "R: 1", "L: 5", "L: 5"]
        );
        let r = vplan("clip -1 1", &[("3", 0), ("-7", 0), ("5 0.5", 0)], &["K"]).unwrap();
        assert_eq!(r, vec!["K: 1", "K: -1", "K: 0.5"]);
        let r = vplan("clip 0 10", &[("4", 2), ("6 2", 0), ("6", 0)], &["K"]).unwrap();
        assert_eq!(
            r,
            vec!["K: 2", "K: 2"],
            "wired upper inlet: `min` stores the list's k"
        );
    }

    #[test]
    fn sel_route_cases_and_reject() {
        let r = vplan(
            "sel 1 2.5 foo",
            &[
                ("2.5", 0),
                ("symbol foo", 0),
                ("3", 0),
                ("1 7", 0),
                ("bang", 0),
                ("foo 3", 0),
                ("symbol 1", 0),
                ("9", 1),
            ],
            &["s0", "s1", "s2", "sR"],
        )
        .unwrap();
        assert_eq!(
            r,
            vec!["s1: bang", "s2: bang", "sR: 3", "s0: bang", "sR: bang", "s2: bang", "s0: bang"],
            "the right inlet does nothing (hvcc)"
        );
        let r = vplan(
            "route 3 bar",
            &[
                ("3 x y", 0),
                ("bar 9", 0),
                ("bar", 0),
                ("3", 0),
                ("symbol bar", 0),
                ("baz 1", 0),
            ],
            &["r0", "r1", "rR"],
        )
        .unwrap();
        assert_eq!(
            r,
            vec![
                "r0: x y",
                "r1: 9",
                "r1: bang",
                "r0: bang",
                "r1: bar",
                "rR: baz 1"
            ]
        );
        // route's `float` first case wraps a lone float (ControlSwitchcase)
        let r = vplan(
            "route float",
            &[("2", 0), ("float 3", 0), ("2 3", 0)],
            &["L", "R"],
        )
        .unwrap();
        assert_eq!(r, vec!["L: 2", "L: 3", "R: 2 3"]);
        let r = vplan(
            "select float",
            &[("symbol float", 0), ("3", 0)],
            &["L", "R"],
        )
        .unwrap();
        assert_eq!(r, vec!["L: bang", "R: 3"]);
        let e = vplan("sel", &[("1", 0)], &["A"]).unwrap_err();
        assert!(e.contains("needs at least one argument"), "{}", e);
        let e = vplan("sel 1 1.0", &[("1", 0)], &["A", "B"]).unwrap_err();
        assert!(e.contains("two cases with the same hash"), "{}", e);
        let e = vplan("sel 1_0", &[("1", 0)], &["A"]).unwrap_err();
        assert!(e.contains("digit underscores"), "{}", e);
        let e = vplan("route a", &[("symbol", 0)], &["A"]).unwrap_err();
        assert!(e.contains("a lone `symbol` atom"), "{}", e);
    }

    #[test]
    fn pack_unpack_bang_obj() {
        let r = vplan(
            "pack 0 s f",
            &[("5", 2), ("7", 1), ("1 2", 0), ("bang", 0), ("9 8 7 6", 0)],
            &["P"],
        )
        .unwrap();
        assert_eq!(r, vec!["P: 1 2 5", "P: 1 2 5", "P: 9 8 7"]);
        let r = vplan("pack", &[("3", 0)], &["P"]).unwrap();
        assert_eq!(r, vec!["P: 3 0"]);
        let e = vplan("pack s f", &[("3", 0)], &["P"]).unwrap_err();
        assert!(e.contains("ERROR_PACK_FLOAT_ARGUMENTS"), "{}", e);
        let e = vplan("pack f f", &[("symbol x", 1)], &["P"]).unwrap_err();
        assert!(e.contains("a symbol into `pack`"), "{}", e);
        let r = vplan(
            "unpack f s f",
            &[("a 2 b 4", 0), ("5", 0), ("bang", 0)],
            &["U0", "U1", "U2"],
        )
        .unwrap();
        assert_eq!(r, vec!["U2: b", "U1: 2", "U0: a", "U0: 5", "U0: bang"]);
        let e = vplan("unpack", &[("1", 0)], &["U"]).unwrap_err();
        assert!(e.contains("needs at least one argument"), "{}", e);
        // a bng WITH an input = libs/pd/bng.pd `__cast_b`
        let r = vplan(
            "bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1",
            &[("1 2", 0), ("hello", 0)],
            &["B"],
        )
        .unwrap();
        assert_eq!(r, vec!["B: bang", "B: bang"]);
    }

    #[test]
    fn conversions_fold_in_f32() {
        let r = vplan("mtof", &[("69", 0), ("81", 0), ("57", 0)], &["M"]).unwrap();
        assert_eq!(r, vec!["M: 440", "M: 880", "M: 220"]);
        let r = vplan("ftom", &[("440", 0), ("0", 0), ("-3", 0)], &["M"]).unwrap();
        assert_eq!(r, vec!["M: 69", "M: -1500", "M: -1500"]);
        let r = vplan("dbtopow", &[("110", 0), ("0", 0), ("1000", 0)], &["M"]).unwrap();
        assert_eq!(r, vec!["M: 10", "M: 0", "M: inf"]);
        let r = vplan("dbtorms", &[("100", 0), ("-5", 0)], &["M"]).unwrap();
        assert_eq!(r, vec!["M: 1", "M: 0"]);
        let r = vplan("powtodb", &[("1", 0), ("0", 0)], &["M"]).unwrap();
        assert_eq!(r, vec!["M: 100", "M: 0"]);
        let r = vplan("rmstodb", &[("1", 0), ("1e-06", 0)], &["M"]).unwrap();
        assert_eq!(r, vec!["M: 100", "M: 0"]);
        let e = vplan("mtof 3", &[("1", 0)], &["M"]).unwrap_err();
        assert!(e.contains("takes at most 0 creation arg"), "{}", e);
    }

    #[test]
    fn value_objects_outside_print_keep_old_refusals() {
        // into a signal object: cycle 63 (B70) -- a queue-driven line~ now takes it on the run-time queue (=
        // retired row herr35_qe1_float_obj, MATCH hvcc); before, the pre-cycle-43 text
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 f 3;\n\
            #X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
        assert!(plan(pd).unwrap().unwrap().queue.is_some());
        // fed but reaching no print: refused too
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 mtof;\n\
            #X obj 0 0 print;\n#X connect 0 0 1 0;\n";
        assert!(plan(pd).is_err());
        // an unconnected value object is inert (hvcc removes it)
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 swap;\n\
            #X msg 0 0 1;\n#X obj 0 0 print;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n";
        assert_eq!(prints(&plan(pd).unwrap().unwrap()), vec!["print: 1"]);
        // a fed bng that reaches no print keeps its cycle-35 refusal
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n\
            #X obj 0 0 bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1;\n\
            #X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
        // Cycle 63 (B70): the static path keeps it; the public build lowers it on the queue (a bang into the
        // queue-driven line~ is ignored, sLine_onMessage).
        let e = plan_static(pd).unwrap_err();
        assert!(plan(pd).unwrap().unwrap().queue.is_some());
        assert!(e.contains("a loadbang / bng with an input"), "{}", e);
    }

    #[test]
    fn value_objects_from_del_refused() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 1;\n\
            #X obj 0 0 sel 1;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 1 3 0;\n";
        let e = plan_static(pd).unwrap_err();
        // Cycle 45: the public build lowers it on the timed path (row herr43_e01 retired).
        assert!(plan(pd).unwrap().unwrap().timed.is_some());
        assert!(e.contains("reached from a scheduled del bang"), "{}", e);
        assert!(e.contains("(inside `sel`, node 2)"), "{}", e);
    }

    // ---- cycle 44 (w1-ctllist): `__list`, `pack` symbol slots, `until` ----

    fn sy(s: &str) -> MAtom {
        MAtom::Sym(s.to_string())
    }

    /// The HvControlList.c helpers, case by case.
    #[test]
    fn list_helpers_match_hvcc_c() {
        let f = MAtom::F;
        // cList_trim: leading list / symbol dropped; a lone one -> bang.
        assert_eq!(list_trim(&[sy("list"), f(1.0)]), vec![f(1.0)]);
        assert_eq!(list_trim(&[sy("symbol")]), vec![MAtom::Bang]);
        assert_eq!(list_trim(&[sy("foo"), f(1.0)]), vec![sy("foo"), f(1.0)]);
        assert_eq!(list_trim(&[f(3.0), sy("list")]), vec![f(3.0), sy("list")]);
        // cList_untrim / wrap_symbol.
        assert_eq!(list_untrim(&[sy("a")]), vec![sy("symbol"), sy("a")]);
        assert_eq!(
            list_untrim(&[sy("a"), f(1.0)]),
            vec![sy("list"), sy("a"), f(1.0)]
        );
        assert_eq!(list_untrim(&[MAtom::Stop]), vec![sy("symbol"), MAtom::Stop]);
        assert_eq!(list_untrim(&[f(1.0), sy("a")]), vec![f(1.0), sy("a")]);
        // cList_combine_lists: a lone bang is empty.
        assert_eq!(
            list_combine(&[MAtom::Bang], &[MAtom::Bang]),
            vec![MAtom::Bang]
        );
        assert_eq!(list_combine(&[MAtom::Bang], &[f(2.0)]), vec![f(2.0)]);
        assert_eq!(
            list_combine(&[MAtom::Bang, f(1.0)], &[f(2.0)]),
            vec![MAtom::Bang, f(1.0), f(2.0)]
        );
        // cList_slice: negative end, out of range, tags.
        let m = [sy("a"), f(1.0), sy("b")];
        assert_eq!(list_slice(&m, 0, 1), vec![sy("symbol"), sy("a")]);
        assert_eq!(list_slice(&m, 0, 2), vec![sy("list"), sy("a"), f(1.0)]);
        assert_eq!(list_slice(&m, 1, -1), vec![f(1.0), sy("b")]);
        assert_eq!(list_slice(&m, 1, 4), vec![MAtom::Bang]);
        assert_eq!(list_slice(&m, 2, 2), vec![MAtom::Bang]);
        assert_eq!(list_slice(&m, -1, 2), vec![MAtom::Bang]);
        // (int) msg_getFloat: a bang reads 0.0f; a symbol / past the end / overflow refused.
        assert_eq!(list_int_at(&[MAtom::Bang], 0, "x"), Ok(0));
        assert_eq!(list_int_at(&[f(-1.9)], 0, "x"), Ok(-1));
        assert!(list_int_at(&[sy("a")], 0, "x")
            .unwrap_err()
            .contains("SYMBOL"));
        assert!(list_int_at(&[f(1.0)], 1, "x")
            .unwrap_err()
            .contains("past the end"));
        assert!(list_int_at(&[f(3e9)], 0, "x")
            .unwrap_err()
            .contains("undefined"));
    }

    #[test]
    fn list_append_prepend_cold_hot_and_bare_list() {
        let r = vplan(
            "list append",
            &[("x 2", 1), ("bang", 0), ("3 y", 0), ("symbol z", 0)],
            &["A"],
        );
        assert_eq!(
            r.unwrap(),
            vec!["A: list x 2", "A: 3 y x 2", "A: list z x 2"]
        );
        let r = vplan(
            "list prepend",
            &[("1 2", 1), ("symbol w", 0), ("list", 1), ("symbol q", 0)],
            &["P"],
        );
        assert_eq!(r.unwrap(), vec!["P: 1 2 w", "P: symbol q"]);
        // bare `list` = `list append` (the @hv_arg default).
        let r = vplan("list", &[("list", 0), ("4 b", 0)], &["L"]);
        assert_eq!(r.unwrap(), vec!["L: bang", "L: 4 b"]);
    }

    #[test]
    fn list_split_outlet_order_and_point() {
        let r = vplan(
            "list split",
            &[
                ("1 2", 0),
                ("2", 1),
                ("a b c", 0),
                ("list 7 8", 0),
                ("symbol k", 0),
                ("bang", 0),
                ("-1", 1),
                ("4 5", 0),
            ],
            &["S0", "S1", "S2"],
        );
        assert_eq!(
            r.unwrap(),
            vec![
                "S1: 1 2",
                "S0: bang",
                "S1: symbol c",
                "S0: list a b",
                "S1: bang",
                "S0: 7 8",
                "S2: symbol k",
                "S2: bang"
            ]
        );
    }

    #[test]
    fn list_trim_and_length() {
        let r = vplan(
            "list trim",
            &[
                ("list 1 2", 0),
                ("symbol s", 0),
                ("foo 1", 0),
                ("symbol", 0),
            ],
            &["T"],
        );
        assert_eq!(r.unwrap(), vec!["T: 1 2", "T: s", "T: foo 1", "T: bang"]);
        let r = vplan(
            "list length",
            &[("list", 0), ("bang", 0), ("symbol a", 0), ("a b c", 0)],
            &["N"],
        );
        assert_eq!(r.unwrap(), vec!["N: 0", "N: 1", "N: 1", "N: 3"]);
    }

    #[test]
    fn list_store_commands() {
        let r = vplan(
            "list store",
            &[
                ("1 2 3 4", 1),
                ("get 1 2", 0),
                ("get 4", 0),
                ("set 0 a b", 0),
                ("insert 2 x", 0),
                ("bang", 0),
                ("delete 9", 0),
                ("bang", 0),
                ("append 5", 0),
                ("prepend symbol", 0),
                ("get 0 -1", 0),
                ("7", 0),
            ],
            &["G", "R"],
        );
        assert_eq!(
            r.unwrap(),
            vec![
                "G: 2 3",
                "R: bang",
                "G: list list a b x 3 4",
                "G: bang",
                "G: list symbol symbol 5",
                "G: 7 symbol symbol 5"
            ]
        );
    }

    #[test]
    fn list_refusals() {
        let err =
            |obj: &str, msgs: &[(&str, usize)], outs: &[&str]| vplan(obj, msgs, outs).unwrap_err();
        assert!(err("list fromsymbol", &[("1", 0)], &["L"]).contains("has no type `fromsymbol`"));
        assert!(err("list 3 4", &[("1", 0)], &["L"]).contains("has no type `3`"));
        assert!(err("list split 2", &[("1", 0)], &["L"]).contains("passes only `$1`"));
        // Cycle 52: `send foo` is lowered on the timed path (nothing receives `foo` here: no
        // print).
        assert_eq!(vplan("list store", &[("send foo", 0)], &["L"]), Ok(vec![]));
        assert!(
            err("list store", &[("a b", 1), ("insert 1 x", 0)], &["L"]).contains("use-after-free")
        );
        assert!(
            err("list store", &[("a b", 1), ("append 1", 0)], &["L"]).contains("use-after-free")
        );
        assert!(
            err("list store", &[("a b", 1), ("delete 1", 0)], &["L"]).contains("use-after-free")
        );
        // a rebuild that keeps no copied symbol is fine (test_list_store3's `delete 0 -1`)
        assert_eq!(
            vplan(
                "list store",
                &[("a b", 1), ("delete 0 -1", 0), ("bang", 0)],
                &["L"]
            )
            .unwrap(),
            vec!["L: bang"]
        );
        assert!(err("list split", &[("symbol x", 1), ("1 2", 0)], &["L"]).contains("SYMBOL"));
        assert!(err("list store", &[("get", 0)], &["L"]).contains("past the end"));
        assert!(
            err("list store", &[("1 2", 1), ("set -1 5", 0)], &["L"]).contains("before the start")
        );
        assert!(err("until 5", &[("1", 0)], &["U"]).contains("at most 0 creation arg"));
    }

    #[test]
    fn list_reentrant_and_list_fed_pointer_stores_refused() {
        let pd = format!(
            "{}#X msg 0 0 1 2;\n#X obj 0 0 list append;\n#X obj 0 0 t a a;\n#X obj 0 0 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 3 1 2 1;\n",
            HEAD42
        );
        assert!(plan(&pd)
            .unwrap_err()
            .contains("while its own output is still being propagated"));
        let pd = format!(
            "{}#X obj 0 0 t b b;\n#X msg 0 0 5;\n#X msg 0 0 symbol b;\n#X obj 0 0 list append;\n\
             #X obj 0 0 pack f s;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 1 1 3 0;\n#X connect 2 0 5 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 1;\n\
             #X connect 5 0 6 0;\n",
            HEAD42
        );
        assert!(plan(&pd)
            .unwrap_err()
            .contains("may come from a list object's buffer"));
    }

    #[test]
    fn pack_symbol_slots() {
        let r = vplan(
            "pack f s",
            &[("symbol bla", 1), ("3", 0), ("bang", 0)],
            &["P"],
        );
        assert_eq!(r.unwrap(), vec!["P: 3 bla", "P: 3 bla"]);
        let r = vplan("pack 100 s", &[("symbol bla", 1), ("10", 0)], &["P"]);
        assert_eq!(r.unwrap(), vec!["P: 10 bla"]);
        // an `f` slot keeps the cycle-43 refusal text (row herr43_e03, B26)
        let e = vplan("pack f f", &[("symbol x", 1)], &["P"]).unwrap_err();
        assert!(
            e.contains("a symbol into `pack` (hvcc stores a hash"),
            "{}",
            e
        );
        // a lone symbol (msg_getSymbol(m, 1) past the end) keeps it too
        let e = vplan("pack f s", &[("x", 1)], &["P"]).unwrap_err();
        assert!(
            e.contains("a symbol into `pack` (hvcc stores a hash"),
            "{}",
            e
        );
    }

    #[test]
    fn until_counts_and_error_print() {
        let r = vplan("until", &[("3", 0)], &["U"]);
        assert_eq!(r.unwrap(), vec!["U: bang", "U: bang", "U: bang"]);
        let r = vplan("until", &[("0", 0)], &["U"]);
        assert_eq!(r.unwrap(), vec!["(heavy): input needs to be >= 1"]);
        // a bang into the left inlet: `t f b` drops it on the left (no count): nothing
        let r = vplan("until", &[("bang", 0)], &["U"]);
        assert_eq!(r.unwrap(), Vec::<String>::new());
    }

    #[test]
    fn list_not_observed_through_print_keeps_old_refusal() {
        let pd = format!(
            "{}#X obj 0 0 list append;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            HEAD42
        );
        let e = plan(&pd).unwrap_err();
        assert!(
            e.contains("`list` (node 1): value computation is not modelled"),
            "{}",
            e
        );
        let pd = format!(
            "{}#X obj 0 0 until;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            HEAD42
        );
        // Cycle 63 (B70): the queue now drives `line~`; a bang into `until`'s left inlet sends nothing (its `t f b`
        // drops it, as the static model above), so the line~ is never set: the patch lowers on the queue.
        assert!(plan(&pd).unwrap().unwrap().queue.is_some());
    }
}

/// Cycle 45: the timed static class (DESIGN-control-timed section 6 step 1).
#[cfg(test)]
mod timed_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    fn tplan(pd: &str) -> TimedPlan {
        let p = ControlPlan::build(&parse_patch(pd).expect("parses"))
            .expect("lowers")
            .expect("engaged");
        p.timed.expect("a timed plan")
    }

    fn up(name: &str) -> String {
        std::fs::read_to_string(format!(
            "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control/{}",
            name
        ))
        .expect("hvcc test patch")
    }

    fn ev(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/../harness/evidence/{}",
            env!("CARGO_MANIFEST_DIR"),
            name
        ))
        .expect("evidence patch")
    }

    /// (ts, label, atoms-as-text) of the reference trace.
    fn tr(p: &TimedPlan, sr: f64, horizon: u64) -> Vec<(u32, String, String)> {
        p.trace_at(sr, horizon)
            .into_iter()
            .map(|(ts, l, v)| {
                let t: Vec<String> = v
                    .iter()
                    .map(|a| match a {
                        TVal::Bang => "bang".to_string(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, l, t.join(" "))
            })
            .collect()
    }

    fn row(ts: u32, l: &str, a: &str) -> (u32, String, String) {
        (ts, l.to_string(), a.to_string())
    }

    /// Cycle 71 (B79): hvcc's switchcase key -- element 1 after a leading `symbol` (a symbol, or a float whose
    /// bits are its hash), else element 0; a lone `symbol` has none (hvcc asserts).
    #[test]
    fn b79_switchcase_key() {
        let sy = |s: &str| MAtom::Sym(s.to_string());
        let hs = f32::from_bits(hv_hash_str("symbol"));
        assert_eq!(switchcase_key(&[]), None);
        assert_eq!(switchcase_key(&[MAtom::Stop]), Some(Some(&MAtom::Stop)));
        assert_eq!(
            switchcase_key(&[sy("symbol"), MAtom::Stop]),
            Some(Some(&MAtom::Stop))
        );
        assert_eq!(
            switchcase_key(&[MAtom::F(hs), MAtom::Stop]),
            Some(Some(&MAtom::Stop))
        );
        assert_eq!(switchcase_key(&[sy("symbol")]), Some(None));
        assert_eq!(
            switchcase_key(&[sy("dog"), MAtom::Stop]),
            Some(Some(&sy("dog")))
        );
        let n = parse_patch("#N canvas 0 0 10 10 10;\n#X obj 0 0 delay 5;\n")
            .expect("parses")
            .nodes[0]
            .clone();
        assert!(del_is_stop(&n, &[sy("symbol"), MAtom::Stop]).unwrap());
        assert!(!del_is_stop(&n, &[sy("symbol"), sy("dog")]).unwrap());
        assert!(!del_is_stop(&n, &[sy("symbol"), MAtom::F(7.0)]).unwrap());
        assert!(!del_is_stop(&n, &[MAtom::Bang]).unwrap());
        let e = del_is_stop(&n, &[sy("symbol")]).unwrap_err();
        assert!(e.contains(DEL_LONE_SYMBOL_REFUSAL), "{}", e);
    }

    /// Cycle 71 (B79): `[symbol stop(` into a pending `delay` cancels it (stop case), on the timed table (del18's
    /// shape, probe p71a) and the static schedule alike; `symbol dog` / `symbol 7` take the default (clear +
    /// reschedule, the time unchanged: element 0 is not a float), probe p71b.
    #[test]
    fn b79_symbol_stop_into_delay() {
        let trace = |pd: &str| -> Vec<(u32, String, String)> {
            let p = ControlPlan::build(&parse_patch(pd).expect("parses"))
                .expect("lowers")
                .expect("engaged");
            tr(p.timed.as_ref().expect("a timed plan"), 48000.0, 4096)
        };
        assert_eq!(
            trace(&ev("fm7-cycle71/probes/p71a_del_symstop_same_instant.pd")),
            vec![row(144, "E", "bang")]
        );
        assert_eq!(
            trace(&ev("fm7-cycle71/probes/p71b_del_symdog_sym7_retrigger.pd")),
            vec![row(1200, "D", "bang"), row(2400, "D", "bang")]
        );
        let p = ControlPlan::build_mode(
            &parse_patch(&ev("fm7-cycle71/probes/p71a_del_symstop_same_instant.pd"))
                .expect("parses"),
            false,
        );
        if let Ok(Some(p)) = p {
            let live: Vec<usize> = p.dispatches.iter().map(|d| d.del_node).collect();
            assert!(
                !live.contains(&4),
                "the static schedule cancels delay 10: {:?}",
                live
            );
        }
    }

    /// The event table of test-delay.pd: re-trigger + stop of `delay 10`, a float
    /// into `delay 5` sets the delay, a right-inlet float into `del 5`.
    #[test]
    fn event_table_test_delay() {
        let p = tplan(&up("test-delay.pd"));
        assert_eq!(
            tr(&p, 48000.0, 1024),
            vec![
                row(384, "print", "first"),
                row(480, "print", "second"),
                row(720, "print", "third")
            ]
        );
        assert!(p.has_print());
        assert!(p.leaves.len() <= MAX_TIMED_LEAVES);
    }

    /// Equal timestamps are FIFO by insertion (HvMessageQueue.c): three `del 10`
    /// scheduled on one sample fire in insertion order, and a `del 0` scheduled
    /// during the first one runs after all three (probe t1).
    #[test]
    fn fifo_ties_t1() {
        let p = tplan(&ev("timedmodel-cycle44/probes/t1_del_same_sample_fifo.pd"));
        assert_eq!(
            tr(&p, 48000.0, 1024),
            vec![
                row(1, "print", "E"),
                row(480, "print", "A"),
                row(480, "print", "B"),
                row(480, "print", "C"),
                row(480, "print", "D")
            ]
        );
    }

    /// ms -> samples is `(hv_uint32_t)(fmaxf(0,ms) * sr / 1000.0)`: truncated, per
    /// term; `del 0.03` = 1.44 -> 1 sample; a sum of truncations can differ from
    /// the truncation of the sum, which flips the FIFO order with the sample rate.
    #[test]
    fn ms_to_samples_truncation_and_sr_dependent_order() {
        assert_eq!(ms2samples(0.03, 48000.0), 1);
        assert_eq!(ms2samples(2.51, 48000.0), 120);
        assert_eq!(ms2samples(5.0, 44100.0), 220);
        assert_eq!(ms2samples(-3.0, 48000.0), 0);
        assert_eq!(ts_eval(&[5.0, 5.0], 44100.0), 440);
        assert_eq!(ts_eval(&[10.0], 44100.0), 441);
        let p = tplan(&ev("ctltimed-cycle45/probes/c6_sr_dependent_order.pd"));
        assert!(p.leaves.len() >= 2, "the order is sr-dependent: a guard");
        assert_eq!(
            tr(&p, 48000.0, 1024),
            vec![
                row(240, "print", "5"),
                row(480, "print", "ten"),
                row(480, "print", "twice")
            ]
        );
        let t44 = tr(&p, 44100.0, 1024);
        assert_eq!(t44[1], row(440, "print", "twice"));
        assert_eq!(t44[2], row(441, "print", "ten"));
        // timer at 44.1 kHz: (float) 220 / ((float) 44100 / 1000), f32.
        assert_eq!(
            timer_value(220, None, 44100.0),
            220.0f32 / (44100.0f32 / 1000.0)
        );
        assert_eq!(t44[0].2, format!("{}", 220.0f32 / (44100.0f32 / 1000.0)));
    }

    /// Cancellation: `del` re-trigger / `stop`, `pipe` `clear` / `flush` (slot order,
    /// re-stamped to now), a right-inlet change before a re-trigger.
    #[test]
    fn cancellation_retrigger_stop_clear_flush() {
        let c1 = tplan(&ev(
            "ctltimed-cycle45/probes/c1_del_retrigger_rightinlet.pd",
        ));
        assert_eq!(
            tr(&c1, 48000.0, 1024),
            vec![
                row(192, "print", "D"),
                row(336, "print", "B"),
                row(672, "print", "A")
            ]
        );
        let t3 = tplan(&ev(
            "timedmodel-cycle44/probes/t3_pipe_pending_flush_slots.pd",
        ));
        assert_eq!(
            tr(&t3, 48000.0, 1024),
            vec![
                row(96, "print", "1"),
                row(96, "print", "2 7"),
                row(96, "print", "9"),
                row(288, "print", "5")
            ]
        );
        let c2 = tplan(&ev("ctltimed-cycle45/probes/c2_pipe_clear_between.pd"));
        assert_eq!(
            tr(&c2, 48000.0, 100 * 1024),
            vec![
                row(144, "print", "1"),
                row(144, "print", "foo 5"),
                row(1200, "print", "4")
            ]
        );
    }

    /// The horizon: an event at or past the processed sample count is not in the
    /// trace (test-pipe: 1 iteration prints only the flushed `100`).
    #[test]
    fn horizon_bounds_the_trace() {
        let p = tplan(&up("test-pipe.pd"));
        assert_eq!(tr(&p, 48000.0, 1024), vec![row(0, "print", "100")]);
        assert_eq!(
            tr(&p, 48000.0, 100 * 1024),
            vec![
                row(0, "print", "100"),
                row(48000, "print", "1 500"),
                row(52800, "print", "-200")
            ]
        );
        assert_eq!(
            tr(&p, 48000.0, 48000).len(),
            1,
            "ts 48000 needs 48001 samples"
        );
        assert_eq!(tr(&p, 48000.0, 48001).len(), 2);
        let t = tplan(&up("test-timer.pd"));
        assert_eq!(
            tr(&t, 48000.0, 20 * 1024),
            vec![
                row(3312, "print", "69"),
                row(10272, "print", "214"),
                row(16560, "print", "345")
            ]
        );
    }

    /// Guards that hold for EVERY sample rate are decided at compile time; only
    /// an undecidable one forks.
    #[test]
    fn decide_le_rules() {
        let none: Vec<(TsExpr, TsExpr, bool)> = Vec::new();
        assert_eq!(decide_le(&[], &[5.0], &none).2, Some(true));
        assert_eq!(decide_le(&[5.0], &[5.0, 3.0], &none).2, Some(true));
        assert_eq!(decide_le(&[3.0, 4.0], &[5.0, 4.0], &none).2, Some(true));
        assert_eq!(decide_le(&[10.0], &[5.0], &none).2, None);
        assert_eq!(decide_le(&[5.0, 5.0], &[10.0], &none).2, None);
        let asm = vec![(vec![10.0f32], vec![5.0f32], false)];
        assert_eq!(decide_le(&[10.0], &[5.0], &asm).2, Some(false));
    }

    /// metro / control line / a self-rearming del get the NEW run-time-queue
    /// diagnostic; a 9th pending message, a timer into a binop are refused.
    #[test]
    fn timed_refusals() {
        // Cycle 46: what needs the run-time queue now lowers there (queue_tests).
        for f in ["test-metro.pd", "test-line.pd"] {
            let p = ControlPlan::build(&parse_patch(&up(f)).unwrap())
                .unwrap()
                .unwrap();
            assert!(p.timed.is_none() && p.queue.is_some(), "{}", f);
        }
        for f in ["r03_self_rearming_del.pd", "r05_flush_reenters_pipe.pd"] {
            let pd = ev(&format!("ctltimed-cycle45/herr/{}", f));
            let p = ControlPlan::build(&parse_patch(&pd).unwrap())
                .unwrap()
                .unwrap();
            assert!(p.queue.is_some(), "{}", f);
        }
        for (f, want) in [
            ("r04_nine_pending_pipe.pd", TIMED_SLOTS_REFUSAL),
            ("r06_ts_2pow32.pd", TIMED_TS_REFUSAL),
            ("r07_timer_into_binop.pd", TIMED_TIMER_OUT),
            ("r08_timer_arg.pd", TIMED_TIMER_ARGS),
            ("r09_pipe_two_args.pd", TIMED_PIPE_ARGS),
            ("r10_del_overflow_inf.pd", TIMED_MS_REFUSAL),
        ] {
            let pd = ev(&format!("ctltimed-cycle45/herr/{}", f));
            let e = ControlPlan::build(&parse_patch(&pd).unwrap()).unwrap_err();
            assert!(e.contains(want), "{}: {}", f, e);
        }
    }

    /// The retired corpus-errors shapes (and a `,` message in a dispatch) lower on
    /// the timed path with the trace hvcc printed (ctltimed-cycle45/retired/*.golden.txt).
    #[test]
    fn retired_shapes_lower() {
        for (f, want) in [
            (
                "retired/herr39_e01_print_after_del.pd",
                vec![row(480, "late", "bang")],
            ),
            (
                "retired/herr39_e05_print_retrigger_del.pd",
                vec![row(96, "again", "bang"), row(96, "again", "bang")],
            ),
            (
                "retired/ctl41_e03_send_from_del.pd",
                vec![row(240, "print", "bang")],
            ),
            (
                "retired/ctl42_e01_unop_from_del.pd",
                vec![row(48, "print", "1")],
            ),
            (
                "retired/ctl42_e09_number_obj_from_del.pd",
                vec![row(48, "print", "2")],
            ),
            (
                "retired/herr43_e01_value_from_del.pd",
                vec![row(48, "print", "bang")],
            ),
            (
                "retired/herr44_e01_list_from_del.pd",
                vec![row(48, "print", "1 2")],
            ),
            (
                "probes/c7_comma_msg_in_del_dispatch.pd",
                vec![row(48, "print", "1"), row(48, "print", "2")],
            ),
        ] {
            let p = tplan(&ev(&format!("ctltimed-cycle45/{}", f)));
            assert_eq!(tr(&p, 48000.0, 1024), want, "{}", f);
        }
    }

    /// A patch the static schedule lowers keeps its static plan (no timed plan).
    #[test]
    fn static_patches_keep_the_static_plan() {
        let line = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 del 5;\n\
                    #X msg 10 70 1 10;\n#X obj 10 100 line~;\n#X obj 10 130 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 4 0;\n";
        let p = ControlPlan::build(&parse_patch(line).unwrap())
            .unwrap()
            .unwrap();
        assert!(p.timed.is_none());
        assert_eq!(p.dispatches.len(), 1);
    }
}

// ===========================================================================
// Cycle 46 (task 46.1, B19 step 9): the RUN-TIME control queue.
//
// docs/DESIGN-control-timed.md sections 2-3 and 6 step 2; executable spec
// `harness/control_timed_model.py`; docs/DESIGN-control-runtime.md section 14;
// docs/STATE-ABI.md 4r. A control-only patch with a SELF-REARMING delay (`metro`,
// control `line`, a `del` / `pipe` re-arming its own left inlet) has an unbounded
// message history, so the cycle-45 compile-time simulation cannot tabulate it. Here
// hvcc's own algorithm runs at run time: a fixed-capacity queue in ctx (by ts, FIFO
// on equal ts), per-sample head dispatch in `pdlang_process`, and per dispatch
// target a compiled BODY that evaluates the graph exactly as hvcc's generated C
// does — message TYPES are known at compile time, float VALUES are run-time f32
// (state cells, `samplerate`, `currentTime`), branches on run-time floats are real
// branches. `metro`, `line`, `del` / `delay`, `pipe`, `timer`, `samplerate~` are
// expanded from the VERBATIM text of hvcc's libs/pd abstractions (no hand-written
// `metro` / `line` semantics); the value objects reuse the cycle-43/44 expansion.
// Only a patch that the cycle-45 timed path refuses with TIMED_QUEUE_REFUSAL comes
// here, so every patch an earlier path lowers keeps its plan, IR and bytes.
// ===========================================================================

/// `hvcc/interpreters/pd2hv/libs/pd/metro.pd`, verbatim.
const LIB_METRO: &str = r#"#N canvas 115 218 483 232 10;
#X obj 62 50 inlet;
#X obj 255 7 inlet;
#X obj 62 205 outlet;
#X text 112 206 @hv_arg \$1 period float 1000 false;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 158 79 inlet;
#X obj 173 183 outlet;
#X obj 275 180 outlet;
#X obj 116 183 outlet;
#X restore 62 76 pd @hv_obj __switchcase 0 stop;
#X msg 150 145 clear;
#X obj 62 175 t a a;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 133 43 inlet;
#X obj 197 44 inlet;
#X obj 179 240 outlet;
#X obj 272 47 inlet;
#X restore 150 175 pd @hv_obj __delay;
#X obj 62 122 bang;
#X obj 62 145 t a a;
#X text 264 162 minimum period is set to one sample;
#X obj 255 145 max 1;
#X obj 292 76 samplerate~;
#X obj 292 99 / 1000;
#X obj 255 123 *;
#X obj 255 76 f \$1;
#X obj 265 52 t a a;
#X obj 265 29 loadbang;
#X connect 0 0 4 0;
#X connect 1 0 15 0;
#X connect 4 0 5 0;
#X connect 4 1 5 0;
#X connect 4 2 8 0;
#X connect 5 0 7 0;
#X connect 6 0 2 0;
#X connect 6 1 7 0;
#X connect 7 0 6 0;
#X connect 8 0 9 0;
#X connect 9 0 6 0;
#X connect 9 1 5 0;
#X connect 11 0 7 2;
#X connect 12 0 13 0;
#X connect 13 0 14 1;
#X connect 14 0 11 0;
#X connect 15 0 14 0;
#X connect 16 0 15 0;
#X connect 16 1 12 0;
#X connect 17 0 16 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/line.pd`, verbatim.
const LIB_LINE: &str = r#"#N canvas 300 23 663 743 10;
#X obj 118 709 outlet;
#X obj 22 17 inlet target;
#X obj 452 120 samplerate~;
#X obj 437 317 / 1000;
#X obj 437 293 *;
#X obj 118 409 metro 20;
#X obj 464 341 *;
#X obj 465 363 / 1000;
#X obj 118 449 f;
#X obj 148 449 -;
#X msg 118 378 1;
#X obj 118 509 sel 0 1;
#X msg 174 569 0;
#X obj 118 479 <= 0;
#X obj 159 649 +;
#X obj 371 287 / 20;
#X obj 270 457 /;
#X obj 371 263 t f f;
#X obj 190 276 t f f;
#X obj 137 539 t b b;
#X text 482 316 num samples to target;
#X text 295 460 slope;
#X obj 214 709 +;
#X text 469 397 next output value;
#X obj 452 142 t a a;
#X obj 22 47 route stop set;
#X msg 22 232 0;
#X obj 165 202 inlet ramp;
#X obj 373 17 inlet grain;
#X text 284 691 @hv_arg \$1 initial_value float 0 false;
#X text 284 707 @hv_arg \$2 grain float 20 false;
#X obj 150 232 f 0;
#X msg 103 93 0;
#X obj 373 120 f \$2;
#X obj 373 70 max 0;
#X obj 373 143 sel 0;
#X msg 373 167 20;
#X obj 432 397 f \$1;
#X obj 137 569 f;
#X obj 118 649 f \$1;
#X obj 62 187 t f b;
#X obj 190 306 -;
#X obj 174 597 t a a;
#X obj 174 621 t a a;
#X obj 195 458 t a a b;
#X obj 373 193 t a a a;
#X obj 118 679 t a a;
#X obj 413 96 t a a a;
#X obj 137 114 unpack f f;
#X obj 103 70 t b b a b;
#X obj 413 71 loadbang;
#X connect 1 0 25 0;
#X connect 2 0 24 0;
#X connect 3 0 8 1;
#X connect 4 0 3 0;
#X connect 5 0 8 0;
#X connect 6 0 7 0;
#X connect 7 0 9 1;
#X connect 8 0 9 0;
#X connect 8 0 13 0;
#X connect 9 0 8 1;
#X connect 10 0 5 0;
#X connect 11 0 39 0;
#X connect 11 1 19 0;
#X connect 12 0 42 0;
#X connect 13 0 11 0;
#X connect 14 0 39 1;
#X connect 15 0 16 1;
#X connect 16 0 43 0;
#X connect 17 0 15 0;
#X connect 17 1 4 0;
#X connect 18 0 41 0;
#X connect 18 1 38 1;
#X connect 19 0 38 0;
#X connect 19 1 12 0;
#X connect 22 0 37 0;
#X connect 24 0 4 1;
#X connect 24 1 6 1;
#X connect 25 0 26 0;
#X connect 25 1 40 0;
#X connect 25 2 49 0;
#X connect 26 0 5 0;
#X connect 27 0 31 1;
#X connect 28 0 34 0;
#X connect 31 0 17 0;
#X connect 32 0 31 1;
#X connect 33 0 35 0;
#X connect 34 0 33 0;
#X connect 35 0 36 0;
#X connect 35 1 45 0;
#X connect 36 0 45 0;
#X connect 37 0 41 1;
#X connect 38 0 39 0;
#X connect 39 0 14 0;
#X connect 39 0 46 0;
#X connect 40 0 44 0;
#X connect 40 1 26 0;
#X connect 41 0 16 0;
#X connect 42 0 43 0;
#X connect 42 1 5 0;
#X connect 43 0 14 1;
#X connect 43 1 22 1;
#X connect 44 0 39 1;
#X connect 44 1 22 0;
#X connect 44 2 12 0;
#X connect 45 0 5 1;
#X connect 45 1 15 1;
#X connect 45 2 6 0;
#X connect 46 0 0 0;
#X connect 46 1 22 0;
#X connect 47 0 33 0;
#X connect 47 1 37 0;
#X connect 47 2 2 0;
#X connect 48 0 18 0;
#X connect 48 1 17 0;
#X connect 49 0 32 0;
#X connect 49 1 10 0;
#X connect 49 2 48 0;
#X connect 49 3 31 0;
#X connect 50 0 47 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/delay.pd`, verbatim.
const LIB_DELAY: &str = r#"#N canvas 362 256 269 251 10;
#X obj 21 20 inlet;
#X obj 144 20 inlet;
#X obj 21 221 outlet;
#X text 67 221 @hv_arg \$1 delay float 0 false;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 179 47 inlet;
#X obj 275 124 outlet;
#X obj 209 124 outlet;
#X restore 21 43 pd @hv_obj __switchcase stop;
#X msg 21 149 clear;
#N canvas 377 209 450 300 @hv_obj 0;
#X obj 152 38 inlet;
#X obj 261 44 inlet;
#X obj 199 177 outlet;
#X restore 21 196 pd @hv_obj __delay \$1;
#X obj 186 67 t b a a;
#X connect 0 0 4 0;
#X connect 1 0 6 1;
#X connect 4 0 5 0;
#X connect 4 1 7 0;
#X connect 5 0 6 0;
#X connect 6 0 2 0;
#X connect 7 0 6 0;
#X connect 7 1 6 1;
#X connect 7 2 5 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/del.pd`, verbatim.
const LIB_DEL: &str = r#"#N canvas 66 332 226 143 10;
#X obj 13 16 inlet;
#X obj 58 16 inlet;
#X obj 13 67 outlet;
#X text 12 94 @hv_arg \$1 delay float 0 false;
#X obj 13 42 delay \$1;
#X connect 0 0 4 0;
#X connect 1 0 4 1;
#X connect 4 0 2 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/pipe.pd`, verbatim.
const LIB_PIPE: &str = r#"#N canvas 715 492 262 117 10;
#X obj 14 16 inlet;
#X obj 137 16 inlet;
#X obj 14 62 outlet;
#X text 12 87 @hv_arg \$1 delay float 0 false;
#N canvas 377 209 450 300 @hv_obj 0;
#X obj 152 38 inlet;
#X obj 261 44 inlet;
#X obj 199 177 outlet;
#X restore 14 39 pd @hv_obj __delay \$1;
#X connect 0 0 4 0;
#X connect 1 0 4 1;
#X connect 4 0 2 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/timer.pd`, verbatim.
const LIB_TIMER: &str = r#"#N canvas 192 130 288 304 10;
#X obj 24 23 inlet, f 6;
#X obj 136 23 inlet;
#X obj 83 272 outlet;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 145 62 inlet;
#X obj 150 127 outlet;
#X restore 24 115 pd @hv_obj system;
#X msg 24 85 currentTime;
#X obj 82 161 -;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 145 62 inlet;
#X obj 150 127 outlet;
#X restore 136 115 pd @hv_obj system;
#X msg 136 85 currentTime;
#X obj 83 247 /;
#X obj 136 53 t a a;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 145 62 inlet;
#X obj 150 127 outlet;
#X restore 163 177 pd @hv_obj system;
#X msg 163 147 samplerate;
#X obj 163 207 / 1000;
#X connect 0 0 4 0;
#X connect 1 0 9 0;
#X connect 3 0 5 1;
#X connect 4 0 3 0;
#X connect 5 0 8 0;
#X connect 6 0 5 0;
#X connect 7 0 6 0;
#X connect 8 0 2 0;
#X connect 9 0 7 0;
#X connect 9 1 11 0;
#X connect 10 0 12 0;
#X connect 11 0 10 0;
#X connect 12 0 8 1;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/samplerate~.pd`, verbatim.
const LIB_SAMPLERATE: &str = r#"#N canvas 698 370 281 258 10;
#X obj 19 11 inlet;
#X obj 19 84 outlet;
#X msg 19 35 samplerate;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 119 57 inlet;
#X obj 119 97 outlet;
#X restore 19 59 pd @hv_obj system;
#X connect 0 0 2 0;
#X connect 2 0 3 0;
#X connect 3 0 1 0;
"#;
/// Cycle 47: `hvcc/interpreters/pd2hv/libs/pd/tgl.pd`, verbatim.
const LIB_TGL: &str = r#"#N canvas 409 120 143 157 10;
#X obj 32 32 inlet;
#X obj 71 64 == 0;
#X obj 32 96 outlet;
#X obj 32 64 f 1;
#X connect 0 0 3 0;
#X connect 1 0 3 1;
#X connect 3 0 1 0;
#X connect 3 0 2 0;
"#;
/// Cycle 47: `hvcc/interpreters/pd2hv/libs/pd/stripnote.pd`, verbatim.
const LIB_STRIPNOTE: &str = r#"#N canvas 648 404 450 300 12;
#X obj 47 10 inlet;
#X obj 47 503 outlet;
#X obj 47 335 unpack f f;
#X obj 96 503 outlet;
#X obj 47 460 spigot;
#X obj 107 408 != 0;
#X obj 96 460 spigot;
#X obj 248 10 inlet;
#X obj 216 289 spigot;
#X obj 96 365 t f f;
#X obj 96 87 unpack f f;
#X obj 47 41 t a a;
#X obj 111 199 f;
#X msg 96 159 0;
#X msg 144 159 1;
#X obj 47 289 spigot;
#X obj 216 199 pack f f;
#X obj 96 117 t b f b;
#X obj 241 258 == 0;
#X connect 0 0 11 0;
#X connect 2 0 4 0;
#X connect 2 1 9 0;
#X connect 4 0 1 0;
#X connect 5 0 4 1;
#X connect 5 0 6 1;
#X connect 6 0 3 0;
#X connect 6 0 16 1;
#X connect 7 0 16 1;
#X connect 8 0 2 0;
#X connect 9 0 6 0;
#X connect 9 1 5 0;
#X connect 10 0 17 0;
#X connect 10 1 14 0;
#X connect 11 0 15 0;
#X connect 11 1 10 0;
#X connect 12 0 15 1;
#X connect 12 0 18 0;
#X connect 13 0 12 1;
#X connect 14 0 12 1;
#X connect 15 0 2 0;
#X connect 16 0 8 0;
#X connect 17 0 13 0;
#X connect 17 1 16 0;
#X connect 17 2 12 0;
#X connect 18 0 8 1;
"#;
/// Cycle 47: `hvcc/interpreters/pd2hv/libs/pd/random.pd`, verbatim.
const LIB_RANDOM: &str = r#"#N canvas 585 151 215 219 10;
#X obj 13 10 inlet;
#X obj 34 105 inlet;
#X obj 13 172 outlet;
#X obj 13 128 * \$1;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 223 53 inlet;
#X obj 241 144 outlet;
#X restore 13 150 pd @hv_obj floor;
#X text 12 192 @hv_arg \$1 range float 2 false;
#N canvas 636 94 450 300 @hv_obj 0;
#X obj 37 37 inlet;
#X obj 190 49 inlet;
#X obj 155 131 outlet;
#X restore 13 83 pd @hv_obj random;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 178 47 inlet;
#X obj 165 128 outlet;
#X restore 13 57 pd @hv_obj slice 1 1;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 169 24 inlet;
#X obj 221 83 outlet;
#X obj 159 83 outlet;
#X restore 13 34 pd @hv_obj __switchcase seed;
#X connect 0 0 8 0;
#X connect 1 0 3 1;
#X connect 3 0 4 0;
#X connect 4 0 2 0;
#X connect 6 0 3 0;
#X connect 7 0 6 1;
#X connect 8 0 7 0;
#X connect 8 1 6 0;
"#;
/// Cycle 47: `hvcc/interpreters/pd2hv/libs/pd/makenote.pd`, verbatim.
const LIB_MAKENOTE: &str = r#"#N canvas 156 563 504 438 10;
#X obj 37 31 inlet pitch;
#X obj 155 31 inlet velocity;
#X obj 325 31 inlet duration;
#X msg 102 342 0;
#X obj 257 31 loadbang;
#X obj 325 143 f \$2;
#X obj 325 165 max 0;
#X obj 37 250 pipe;
#X obj 141 373 outlet velocity;
#X obj 37 373 outlet pitch;
#X obj 37 190 spigot 0;
#X obj 155 105 f \$1;
#X obj 141 314 f;
#X obj 182 153 != 0;
#X text 209 260 @hv_arg \$1 velocity float 0 false;
#X text 209 281 @hv_arg \$2 duration float 0 false;
#X obj 257 53 t a a;
#X obj 155 129 t a a;
#X obj 37 214 t a a;
#X obj 37 293 t a a;
#X obj 114 283 t a b;
#X obj 37 53 unpack f f f;
#X connect 0 0 21 0;
#X connect 1 0 11 0;
#X connect 2 0 5 0;
#X connect 3 0 8 0;
#X connect 4 0 16 0;
#X connect 5 0 6 0;
#X connect 6 0 7 1;
#X connect 7 0 19 0;
#X connect 10 0 18 0;
#X connect 11 0 17 0;
#X connect 12 0 8 0;
#X connect 13 0 10 1;
#X connect 16 0 11 0;
#X connect 16 1 5 0;
#X connect 17 0 12 1;
#X connect 17 1 13 0;
#X connect 18 0 7 0;
#X connect 18 1 20 0;
#X connect 19 0 9 0;
#X connect 19 1 3 0;
#X connect 20 0 9 0;
#X connect 20 1 12 0;
#X connect 21 0 10 0;
#X connect 21 1 11 0;
#X connect 21 2 5 0;
"#;

// ---- cycle 54 (B60 step 1): the MIDI input objects ------------------------------------------
// hvcc's libs/pd/<x>in.pd, VERBATIM (harness/evidence/midiin-cycle54/hvcc_quotes.txt [L1]-[L8]). Each
// receives on `r __hv_<x>in` (a HOST receiver, [C1]) and is expanded object for object by
// `lib_template` on the run-time queue path; `\$k` with no creation arg is 0 ([A1]).
/// `hvcc/interpreters/pd2hv/libs/pd/notein.pd`, verbatim.
const LIB_NOTEIN: &str = r#"#N canvas 692 314 379 296 10;
#X text 18 13 data0/pitch data1/velocity channel;
#X obj 140 69 unpack f f f;
#X obj 23 39 loadbang;
#X obj 23 67 i \$1;
#X obj 203 212 spigot;
#X obj 22 181 spigot;
#X obj 87 181 spigot;
#X obj 209 100 + 1;
#X obj 140 214 spigot;
#X obj 23 99 == 0;
#X obj 209 147 ==;
#X obj 209 181 t f f;
#X obj 23 124 t f f;
#X obj 22 250 outlet;
#X obj 140 247 outlet;
#X obj 301 250 outlet;
#X obj 140 38 r __hv_notein;
#X obj 301 219 max 1;
#X connect 1 0 8 0;
#X connect 1 0 5 0;
#X connect 1 1 6 0;
#X connect 1 1 4 0;
#X connect 1 2 7 0;
#X connect 2 0 3 0;
#X connect 3 0 9 0;
#X connect 3 0 10 1;
#X connect 4 0 14 0;
#X connect 5 0 13 0;
#X connect 6 0 14 0;
#X connect 7 0 10 0;
#X connect 7 0 17 0;
#X connect 8 0 13 0;
#X connect 9 0 12 0;
#X connect 10 0 11 0;
#X connect 11 0 8 1;
#X connect 11 1 4 1;
#X connect 12 0 5 1;
#X connect 12 1 6 1;
#X connect 16 0 1 0;
#X connect 17 0 15 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/ctlin.pd`, verbatim.
const LIB_CTLIN: &str = r#"#N canvas 881 247 766 648 12;
#X obj 14 591 outlet;
#X obj 229 591 outlet;
#X obj 551 591 outlet;
#X obj 33 60 loadbang;
#X text 19 24 data1/value data0/cc# channel;
#X obj 438 56 r __hv_ctlin;
#X obj 33 93 t a a;
#X obj 33 118 i \$1;
#X obj 120 118 i \$2;
#X obj 438 81 unpack f f f;
#X obj 519 117 + 1;
#X obj 519 201 max 1;
#X obj 393 225 ==;
#X obj 33 143 t f f;
#X obj 33 168 == 0;
#X obj 14 258 spigot;
#X obj 70 258 spigot;
#X obj 354 294 spigot;
#X text 120 259 0 args case;
#X obj 416 436 spigot 1, f 11;
#X obj 31 414 spigot 1;
#X obj 33 371 == 0;
#X text 507 441 this should close if there is 2 args set, f 13;
#X text 178 69 the special case when first argument is 0 is buggy at
the moment, f 25;
#X obj 31 543 spigot 1;
#X obj 416 483 spigot 1;
#X obj 551 303 spigot;
#X obj 120 143 t f f;
#X obj 590 270 != 0;
#X obj 519 269 t f f;
#X obj 468 221 t a a;
#X obj 469 460 == 0;
#X obj 84 501 ==;
#X text 607 305 2 args case;
#X obj 519 338 t f f;
#X obj 551 366 spigot;
#X text 605 365 0 arg case;
#X text 420 509 1 arg case;
#X obj 416 402 f;
#X obj 590 337 t a;
#X text 98 536 this will keep open unless there is a second arg and
it doesn't match, f 15;
#X text 102 409 this will close if there is 0 arg set, f 11;
#X obj 393 255 t f b f;
#X obj 33 193 t f f f f;
#X connect 3 0 6 0;
#X connect 5 0 9 0;
#X connect 6 0 7 0;
#X connect 6 1 8 0;
#X connect 7 0 13 0;
#X connect 8 0 27 0;
#X connect 9 0 15 0;
#X connect 9 0 17 0;
#X connect 9 1 16 0;
#X connect 9 1 12 0;
#X connect 9 2 10 0;
#X connect 10 0 11 0;
#X connect 11 0 29 0;
#X connect 12 0 42 0;
#X connect 13 0 14 0;
#X connect 13 1 12 1;
#X connect 14 0 43 0;
#X connect 15 0 0 0;
#X connect 16 0 1 0;
#X connect 17 0 20 0;
#X connect 19 0 25 0;
#X connect 20 0 24 0;
#X connect 21 0 20 1;
#X connect 24 0 0 0;
#X connect 25 0 1 0;
#X connect 26 0 32 0;
#X connect 27 0 32 1;
#X connect 27 1 30 0;
#X connect 28 0 26 1;
#X connect 29 0 34 0;
#X connect 29 1 26 0;
#X connect 30 0 31 0;
#X connect 30 1 28 0;
#X connect 31 0 25 1;
#X connect 32 0 24 1;
#X connect 34 0 38 1;
#X connect 34 1 35 0;
#X connect 35 0 2 0;
#X connect 38 0 19 0;
#X connect 39 0 35 1;
#X connect 42 0 17 1;
#X connect 42 1 38 0;
#X connect 42 2 19 1;
#X connect 43 0 21 0;
#X connect 43 1 15 1;
#X connect 43 2 16 1;
#X connect 43 3 39 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/bendin.pd`, verbatim.
const LIB_BENDIN: &str = r#"#N canvas 114 229 459 438 10;
#X obj 209 337 outlet;
#X obj 152 76 unpack f f;
#X obj 152 47 r __hv_bendin;
#X obj 50 307 outlet;
#X obj 83 104 loadbang;
#X obj 83 174 == 0;
#X obj 83 128 i \$1;
#X obj 50 266 spigot;
#X obj 209 101 + 1;
#X obj 209 236 spigot;
#X obj 215 175 ==;
#X obj 152 237 spigot;
#X obj 215 200 t f f;
#X obj 209 313 max 1;
#X text 226 78 bend value and channel/port;
#X obj 83 197 t f f;
#X obj 150 270 spigot;
#X connect 1 0 11 0;
#X connect 1 0 7 0;
#X connect 1 1 8 0;
#X connect 2 0 1 0;
#X connect 4 0 6 0;
#X connect 5 0 15 0;
#X connect 6 0 5 0;
#X connect 6 0 10 1;
#X connect 7 0 3 0;
#X connect 8 0 10 0;
#X connect 8 0 16 0;
#X connect 8 0 9 0;
#X connect 9 0 13 0;
#X connect 10 0 12 0;
#X connect 11 0 3 0;
#X connect 12 0 11 1;
#X connect 12 1 9 1;
#X connect 13 0 0 0;
#X connect 15 0 7 1;
#X connect 15 1 16 1;
#X connect 16 0 13 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/pgmin.pd`, verbatim.
const LIB_PGMIN: &str = r#"#N canvas 114 229 459 438 10;
#X obj 209 337 outlet;
#X obj 152 76 unpack f f;
#X obj 50 334 outlet;
#X obj 83 104 loadbang;
#X obj 83 174 == 0;
#X obj 83 128 i \$1;
#X obj 50 266 spigot;
#X obj 209 101 + 1;
#X obj 209 236 spigot;
#X obj 215 175 ==;
#X obj 152 237 spigot;
#X obj 215 200 t f f;
#X obj 209 313 max 1;
#X obj 83 197 t f f;
#X obj 150 270 spigot;
#X obj 152 47 r __hv_pgmin;
#X text 226 78 program value and channel/port;
#X obj 50 299 + 1;
#X connect 1 0 10 0;
#X connect 1 0 6 0;
#X connect 1 1 7 0;
#X connect 3 0 5 0;
#X connect 4 0 13 0;
#X connect 5 0 4 0;
#X connect 5 0 9 1;
#X connect 6 0 17 0;
#X connect 7 0 9 0;
#X connect 7 0 14 0;
#X connect 7 0 8 0;
#X connect 8 0 12 0;
#X connect 9 0 11 0;
#X connect 10 0 17 0;
#X connect 11 0 10 1;
#X connect 11 1 8 1;
#X connect 12 0 0 0;
#X connect 13 0 6 1;
#X connect 13 1 14 1;
#X connect 14 0 12 0;
#X connect 15 0 1 0;
#X connect 17 0 2 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/touchin.pd`, verbatim.
const LIB_TOUCHIN: &str = r#"#N canvas 114 229 459 438 10;
#X obj 209 337 outlet;
#X obj 152 76 unpack f f;
#X obj 50 334 outlet;
#X obj 83 104 loadbang;
#X obj 83 174 == 0;
#X obj 83 128 i \$1;
#X obj 50 266 spigot;
#X obj 209 101 + 1;
#X obj 209 236 spigot;
#X obj 215 175 ==;
#X obj 152 237 spigot;
#X obj 215 200 t f f;
#X obj 209 313 max 1;
#X obj 83 197 t f f;
#X obj 150 270 spigot;
#X obj 152 47 r __hv_touchin;
#X text 226 78 pressure value and channel/port;
#X connect 1 0 10 0;
#X connect 1 0 6 0;
#X connect 1 1 7 0;
#X connect 3 0 5 0;
#X connect 4 0 13 0;
#X connect 5 0 4 0;
#X connect 5 0 9 1;
#X connect 6 0 2 0;
#X connect 7 0 9 0;
#X connect 7 0 14 0;
#X connect 7 0 8 0;
#X connect 8 0 12 0;
#X connect 9 0 11 0;
#X connect 10 0 2 0;
#X connect 11 0 10 1;
#X connect 11 1 8 1;
#X connect 12 0 0 0;
#X connect 13 0 6 1;
#X connect 13 1 14 1;
#X connect 14 0 12 0;
#X connect 15 0 1 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/polytouchin.pd`, verbatim.
const LIB_POLYTOUCHIN: &str = r#"#N canvas 692 314 379 296 10;
#X obj 140 69 unpack f f f;
#X obj 23 39 loadbang;
#X obj 23 67 i \$1;
#X obj 203 212 spigot;
#X obj 22 181 spigot;
#X obj 87 181 spigot;
#X obj 209 100 + 1;
#X obj 140 214 spigot;
#X obj 23 99 == 0;
#X obj 209 147 ==;
#X obj 209 181 t f f;
#X obj 23 124 t f f;
#X obj 22 250 outlet;
#X obj 140 247 outlet;
#X obj 301 250 outlet;
#X obj 301 219 max 1;
#X obj 140 38 r __hv_polytouchin;
#X text 18 13 data0/note data1/pressure channel;
#X connect 0 0 7 0;
#X connect 0 0 4 0;
#X connect 0 1 5 0;
#X connect 0 1 3 0;
#X connect 0 2 6 0;
#X connect 1 0 2 0;
#X connect 2 0 8 0;
#X connect 2 0 9 1;
#X connect 3 0 13 0;
#X connect 4 0 12 0;
#X connect 5 0 13 0;
#X connect 6 0 9 0;
#X connect 6 0 15 0;
#X connect 7 0 12 0;
#X connect 8 0 11 0;
#X connect 9 0 10 0;
#X connect 10 0 7 1;
#X connect 10 1 3 1;
#X connect 11 0 4 1;
#X connect 11 1 5 1;
#X connect 15 0 14 0;
#X connect 16 0 0 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/midiin.pd`, verbatim.
const LIB_MIDIIN: &str = r#"#N canvas 814 376 208 199 10;
#X obj 77 126 outlet;
#X obj 20 148 outlet;
#X obj 20 37 r __hv_midiin;
#X text 18 13 data port;
#X obj 20 61 unpack f f;
#X obj 77 93 + 1;
#X connect 2 0 4 0;
#X connect 4 0 1 0;
#X connect 4 1 5 0;
#X connect 5 0 0 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/midirealtimein.pd`, verbatim.
const LIB_MIDIREALTIMEIN: &str = r#"#N canvas 951 312 204 190 12;
#X obj 86 148 outlet;
#X obj 20 148 outlet;
#X text 23 13 data port;
#X obj 20 61 unpack f f;
#X obj 20 37 r __hv_midirealtimein;
#X connect 3 0 1 0;
#X connect 3 1 0 0;
#X connect 4 0 3 0;
"#;

// Cycle 55 (B60 step 2): hvcc's libs/pd/<x>out.pd, VERBATIM (harness/evidence/midiout-cycle55/hvcc_quotes.txt
// [L1]-[L6]). Each ends in `s __hv_<x>out @hv_param`, an EXTERN send whose generated function calls the host's
// send hook synchronously ([P1] [G1]); on the run-time queue path that send is a HOST OUTPUT call
// (`QStmt::HostSend`, `pdlang_host_send`). `\$k` with no creation arg is 0 ([A1] of cycle 54).
/// `hvcc/interpreters/pd2hv/libs/pd/noteout.pd`, verbatim.
const LIB_NOTEOUT: &str = r#"#N canvas 734 290 278 331 10;
#X obj 59 232 pack f f f;
#X obj 59 264 s __hv_noteout @hv_param;
#X obj 59 22 inlet note;
#X obj 87 76 inlet vel;
#X obj 126 133 loadbang;
#X obj 116 163 f \$1;
#X obj 116 106 inlet channel;
#X obj 116 185 - 1;
#X obj 116 208 max;
#X obj 59 49 unpack f f f;
#X connect 0 0 1 0;
#X connect 2 0 9 0;
#X connect 3 0 0 1;
#X connect 4 0 5 0;
#X connect 5 0 7 0;
#X connect 6 0 5 0;
#X connect 7 0 8 0;
#X connect 8 0 0 2;
#X connect 9 0 0 0;
#X connect 9 1 0 1;
#X connect 9 2 5 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/ctlout.pd`, verbatim.
const LIB_CTLOUT: &str = r#"#N canvas 21 409 309 367 10;
#X obj 59 278 pack f f f;
#X obj 155 76 loadbang;
#X obj 116 156 inlet channel;
#X obj 59 310 s __hv_ctlout @hv_param;
#X obj 59 11 inlet value;
#X obj 116 203 f \$2;
#X obj 87 76 inlet cc;
#X obj 87 118 f \$1;
#X obj 155 98 t b b;
#X obj 116 225 - 1;
#X obj 116 248 max;
#X obj 59 43 unpack f f f;
#X connect 0 0 3 0;
#X connect 1 0 8 0;
#X connect 2 0 5 0;
#X connect 4 0 11 0;
#X connect 5 0 9 0;
#X connect 6 0 7 0;
#X connect 7 0 0 1;
#X connect 8 0 7 0;
#X connect 8 1 5 0;
#X connect 9 0 10 0;
#X connect 10 0 0 2;
#X connect 11 0 0 0;
#X connect 11 1 7 0;
#X connect 11 2 5 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/bendout.pd`, verbatim.
const LIB_BENDOUT: &str = r#"#N canvas 282 275 248 326 10;
#X obj 46 232 pack f f;
#X obj 91 104 inlet channel;
#X obj 91 155 f \$1;
#X obj 108 129 loadbang;
#X obj 46 262 s __hv_bendout @hv_param;
#X obj 46 14 inlet bend;
#X obj 46 72 + 8192;
#X obj 91 181 - 1;
#X obj 91 204 max;
#X obj 46 43 unpack f f;
#X connect 0 0 4 0;
#X connect 1 0 2 0;
#X connect 2 0 7 0;
#X connect 3 0 2 0;
#X connect 5 0 9 0;
#X connect 6 0 0 0;
#X connect 7 0 8 0;
#X connect 8 0 0 1;
#X connect 9 0 6 0;
#X connect 9 1 2 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/pgmout.pd`, verbatim.
const LIB_PGMOUT: &str = r#"#N canvas 611 471 232 295 10;
#X obj 52 248 s __hv_pgmout @hv_param;
#X obj 52 216 pack f f;
#X obj 97 74 inlet channel;
#X obj 97 146 f \$1;
#X obj 114 106 loadbang;
#X obj 52 16 inlet program;
#X obj 97 168 - 1;
#X obj 97 191 max;
#X obj 52 168 - 1;
#X obj 52 191 max;
#X obj 52 44 unpack f f;
#X connect 1 0 0 0;
#X connect 2 0 3 0;
#X connect 3 0 6 0;
#X connect 4 0 3 0;
#X connect 5 0 10 0;
#X connect 6 0 7 0;
#X connect 7 0 1 1;
#X connect 8 0 9 0;
#X connect 9 0 1 0;
#X connect 10 0 8 0;
#X connect 10 1 3 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/touchout.pd`, verbatim.
const LIB_TOUCHOUT: &str = r#"#N canvas 311 459 231 322 10;
#X obj 52 215 pack f f;
#X obj 97 74 inlet channel;
#X obj 97 146 f \$1;
#X obj 114 106 loadbang;
#X obj 52 21 inlet touch;
#X obj 52 247 s __hv_touchout @hv_param;
#X obj 97 168 - 1;
#X obj 97 191 max;
#X obj 52 44 unpack f f;
#X connect 0 0 5 0;
#X connect 1 0 2 0;
#X connect 2 0 6 0;
#X connect 3 0 2 0;
#X connect 4 0 8 0;
#X connect 6 0 7 0;
#X connect 7 0 0 1;
#X connect 8 0 0 0;
#X connect 8 1 2 0;
"#;
/// `hvcc/interpreters/pd2hv/libs/pd/polytouchout.pd`, verbatim.
const LIB_POLYTOUCHOUT: &str = r#"#N canvas 259 393 278 331 10;
#X obj 59 232 pack f f f;
#X obj 126 133 loadbang;
#X obj 116 163 f \$1;
#X obj 116 106 inlet channel;
#X obj 116 185 - 1;
#X obj 116 208 max;
#X obj 59 264 s __hv_polytouchout @hv_param;
#X obj 59 15 inlet touch;
#X obj 87 76 inlet note;
#X obj 59 38 unpack f f f;
#X connect 0 0 6 0;
#X connect 1 0 2 0;
#X connect 2 0 4 0;
#X connect 3 0 2 0;
#X connect 4 0 5 0;
#X connect 5 0 0 2;
#X connect 7 0 9 0;
#X connect 8 0 0 1;
#X connect 9 0 0 0;
#X connect 9 1 0 1;
#X connect 9 2 2 0;
"#;

// ---- the queue path: diagnostics ---------------------------------------------

/// Cycle 46: a class the run-time queue path does not lower.
pub const QUEUE_OBJ_REFUSAL: &str = "is not lowered by the run-time control queue (cycle 46)";
/// Cycle 46: a binop the run-time dispatch does not evaluate on a run-time value.
pub const QUEUE_BINOP_REFUSAL: &str = "a control binop on a run-time value that the run-time \
     control queue does not evaluate (only + - * / max min and the comparisons)";
/// Cycle 46: a unop on a run-time value.
pub const QUEUE_UNOP_REFUSAL: &str =
    "a control unop on a run-time value is not lowered by the run-time control queue";
/// Cycle 46: `;` remote sends from a dispatch (B39).
pub const QUEUE_REMOTE_REFUSAL: &str =
    "a `;` remote send on the run-time control queue path is not lowered (B39)";
/// Cycle 46: more than 8 pending messages cannot be excluded.
pub const QUEUE_SLOTS_REFUSAL: &str = "the run-time control queue cannot prove at most 8 \
     pending messages on this delay (hvcc's `__delay` has 8 slots; a 9th trips hv_assert, \
     HvControlDelay.c:61)";
/// Cycle 46: a flushed message that schedules on (or flushes) its own delay.
pub const QUEUE_FLUSH_REFUSAL: &str = "a message flushed out of this delay can reach the same \
     delay during the flush (hvcc's closing memclear orphans what it scheduled, \
     HvControlDelay.c:37-41)";
/// Cycle 46: a delay in samples that is not a `hv_uint32_t` (`metro` period).
pub const QUEUE_PERIOD_REFUSAL: &str = "a delay period whose sample count is not representable \
     as hvcc's hv_uint32_t for some sample rate <= 192 kHz (C UB in the cast)";
/// Cycle 46: host-fed receivers.
pub const QUEUE_HOST_REFUSAL: &str =
    "host / runtime input is outside the run-time control queue (cycle 46)";
/// Cycle 46: the generated dispatch program is too large / a synchronous loop.
pub const QUEUE_SIZE_REFUSAL: &str =
    "the run-time control queue dispatch program is too large (or a synchronous message loop)";
/// Cycle 46: a symbol into `__var` / an abstraction arg pdlang does not verify.
pub const QUEUE_VALUE_REFUSAL: &str =
    "a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue";
pub const QUEUE_ARGS_REFUSAL: &str =
    "creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path";

/// Cycle 54: one step of a host event list: `Ok((hash, delay_ms, floats))` = a
/// `pdlang_send_message` call between blocks, `Err(n)` = a `pdlang_process` of n samples.
pub type HostEvent = Result<(u32, f64, Vec<f32>), u32>;

/// Cycle 54 (B60 step 1): hvcc's MIDI input objects (libs/pd/<x>in.pd, quotes [L1]-[L8]).
pub const MIDI_IN_CLASSES: [&str; 8] = [
    "notein",
    "ctlin",
    "bendin",
    "pgmin",
    "touchin",
    "polytouchin",
    "midiin",
    "midirealtimein",
];
/// Cycle 54: the receivers they listen on = hvcc's `count_midi_objects` list (quotes [C1]); in a
/// patch with a MIDI input object every receive of one of these names is a HOST receiver.
pub const MIDI_IN_RECEIVERS: [&str; 8] = [
    "__hv_bendin",
    "__hv_ctlin",
    "__hv_midiin",
    "__hv_midirealtimein",
    "__hv_notein",
    "__hv_pgmin",
    "__hv_polytouchin",
    "__hv_touchin",
];
/// Cycle 54: host messages of 1..=HOST_MAX_FLOATS floats are delivered (one compiled dispatch
/// target per receiver and float count); any other count is refused by `pdlang_send_message`.
pub const HOST_MAX_FLOATS: u32 = 4;
/// Cycle 54: queue nodes for pending host messages (hvcc: an 11 KB input ring buffer, test_midi.cpp's
/// `hv_heavy_new_with_options(48000.0, 10, 11, 0)`); a send beyond them returns 0 (hvcc: false).
pub const HOST_NODES: u32 = 256;
/// Cycle 54: a MIDI input object whose patch couples control and signal objects.
pub const MIDI_SIGNAL_REFUSAL: &str = "a MIDI input object in a patch whose control part has an edge to \
     or from a signal object is not lowered (B60 step 1: host messages run on the control-only run-time \
     queue; hvcc accepts it)";
/// Cycle 55: the same for a patch whose only MIDI objects are output objects.
pub const MIDI_OUT_SIGNAL_REFUSAL: &str = "a MIDI output object in a patch whose control part has an edge \
     to or from a signal object is not lowered (B60 step 2: host output runs on the control-only run-time \
     queue; hvcc accepts it)";

/// Cycle 54: is `n` one of hvcc's MIDI input objects?
pub fn is_midi_in_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && MIDI_IN_CLASSES.contains(&n.name.as_str())
}

/// Cycle 55 (B60 step 2): hvcc's MIDI output objects pdlang lowers (libs/pd/<x>out.pd, quotes
/// [L1]-[L6] of harness/evidence/midiout-cycle55/hvcc_quotes.txt). `midiout` is not one of them
/// (MIDIOUT_REFUSAL).
pub const MIDI_OUT_CLASSES: [&str; 6] = [
    "noteout",
    "ctlout",
    "bendout",
    "pgmout",
    "touchout",
    "polytouchout",
];
/// Cycle 55: the extern sends they end in (`s <name> @hv_param`, quotes [P1] [G1]) and the float
/// count their `pack` always sends = the floats hvcc's test_midi_out.cpp send hook reads ([D4]).
/// A send to one of these names is a HOST OUTPUT call (`QStmt::HostSend`, `pdlang_host_send`).
pub const MIDI_OUT_SENDS: [(&str, u32); 6] = [
    ("__hv_noteout", 3),
    ("__hv_ctlout", 3),
    ("__hv_polytouchout", 3),
    ("__hv_pgmout", 2),
    ("__hv_touchout", 2),
    ("__hv_bendout", 2),
];
/// Cycle 55: `midiout` (libs/pd/midiout.pd, quotes [L7]) stays refused.
pub const MIDIOUT_REFUSAL: &str = "`midiout` is not lowered (B60 step 2 lowers noteout / ctlout / bendout / \
     pgmout / touchout / polytouchout only: midiout sends ANY message unconverted to `__hv_midiout` and a \
     loadbang-time port number to `__hv_midioutport`, and hvcc's own test_midiout vector is @SkipTest with no \
     golden, so no oracle checks it); hvcc accepts it";
/// Cycle 55: a message into a host-output send that is not exactly the floats hvcc's send hook reads.
pub const HOST_SEND_SHAPE_REFUSAL: &str = "a message into an extern MIDI output send (`s __hv_<x>out \
     @hv_param`) that is not exactly the float count its libs/pd abstraction sends (hvcc's send hook reads \
     fixed float indices of it, test_midi_out.cpp:66-117) is not lowered";
/// Cycle 55: the reference trace's label for a host-output call (`QMachine` / `QueuePlan::run_host`):
/// this prefix + the send hash as 8 hex digits; never a `print` label (those are plain symbols).
pub const HOST_SEND_LABEL: &str = "\u{1}pdlang_host_send:";

/// Cycle 55: is `n` one of the MIDI output objects pdlang lowers?
pub fn is_midi_out_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && MIDI_OUT_CLASSES.contains(&n.name.as_str())
}

/// Cycle 55: a MIDI input or output object (a patch with one goes to the run-time queue path).
pub fn is_midi_obj(n: &Node) -> bool {
    is_midi_in_obj(n) || is_midi_out_obj(n)
}

/// Cycle 55: `s <name> @hv_param` with `<name>` one of MIDI_OUT_SENDS: (hvcc hash, float count).
fn host_send_of(n: &Node) -> Option<(u32, u32)> {
    if !is_send_obj(n) {
        return None;
    }
    match n.args.as_slice() {
        [Arg::Sym(s), Arg::Sym(t)] if t == "@hv_param" => MIDI_OUT_SENDS
            .iter()
            .find(|(m, _)| m == s)
            .map(|(m, k)| (hv_hash_str(m), *k)),
        _ => None,
    }
}

// ---- cycle 58 (w1-hvparam, B60 step 3): host PARAMETERS ----------------------------------
//
// hvcc's extern receives / sends (quotes: harness/evidence/hvparam-cycle58/hvcc_quotes.txt):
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
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ExternAttrs {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<f64>,
    pub typ: Option<String>,
    pub raw: Option<String>,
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
pub const PARAM_SIGNAL_REFUSAL: &str = "a host parameter (an `@hv_param` / `@hv_event` / `@raw` / \
     `@owl` receive or send) in a patch whose control part has an edge to or from a signal object is \
     not lowered (B60 step 3: host parameters run on the control-only run-time queue; hvcc accepts it)";
/// Cycle 58: an extern receive / send shape pdlang does not reproduce (the cause follows).
pub const PARAM_SHAPE_REFUSAL: &str = "this host parameter declaration is not lowered";
/// Cycle 58: a message into an extern parameter send that is neither 1..=4 floats nor a bang.
pub const PARAM_SEND_SHAPE_REFUSAL: &str = "a message into an extern parameter send (`s <name> \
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
/// named, `PARAM_SHAPE_REFUSAL`).
pub fn extern_decl(n: &Node) -> Result<Option<(ExternKind, ExternAttrs)>, String> {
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
    // [P1] [P3]: `'@raw' in self.obj_args or '@owl' in self.obj_args` (whole elements).
    let has_raw = n
        .args
        .iter()
        .any(|a| matches!(a, Arg::Sym(s) if s == "@raw" || s == "@owl"));
    if tag.is_none() && !has_raw {
        return Ok(None);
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
            raw: None,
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
    if has_raw {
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
/// send nodes + hash).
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
        let d = extern_decl(n)?;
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
    // [G4]: getParameterInfo = the extern receivers in key order (params and events together).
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
            && !matches!(extern_decl(n), Ok(None))
    })
}

/// Cycle 58: the receive / send name of a bus node, extern or not (an extern's name is its first
/// arg; every other node keeps `bus_name`'s rules).
fn qbus_name(n: &Node) -> Result<String, String> {
    match extern_decl(n) {
        Ok(Some(_)) => match n.args.first() {
            Some(Arg::Sym(s)) => Ok(s.clone()),
            _ => bus_name(n),
        },
        Err(e) => Err(e),
        Ok(None) => bus_name(n),
    }
}

fn midi_lib(name: &str) -> Option<&'static str> {
    Some(match name {
        "notein" => LIB_NOTEIN,
        "ctlin" => LIB_CTLIN,
        "bendin" => LIB_BENDIN,
        "pgmin" => LIB_PGMIN,
        "touchin" => LIB_TOUCHIN,
        "polytouchin" => LIB_POLYTOUCHIN,
        "midiin" => LIB_MIDIIN,
        "midirealtimein" => LIB_MIDIREALTIMEIN,
        // Cycle 55: the MIDI output objects.
        "noteout" => LIB_NOTEOUT,
        "ctlout" => LIB_CTLOUT,
        "bendout" => LIB_BENDOUT,
        "pgmout" => LIB_PGMOUT,
        "touchout" => LIB_TOUCHOUT,
        "polytouchout" => LIB_POLYTOUCHOUT,
        _ => return None,
    })
}

/// Cycle 54: a patch with a MIDI input object goes to the run-time queue path; only when no edge
/// joins a signal object and a control object (the queue is control-only).
fn midi_decoupled(patch: &Patch) -> bool {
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
pub const QUEUE_OSC_PHASE_REFUSAL: &str = "a run-time message into the phase inlet of `osc~` is not \
     lowered (B67: the run-time control queue drives an osc~'s frequency inlet only; hvcc accepts it)";

/// Cycle 68 (w1-fm4, Rule E): a CONSTANT phase on the run-time queue whose hvcc wrap (`while (p < 0) p += 1; while
/// (p > 1) p -= 1;`, quotes fm4-cycle68 [O4] [O5]) ends at exactly 1.0 or is not finite: `(hv_uint32_t)(p * 2^32)` is
/// undefined in C there.
pub const QUEUE_OSC_PHASE_WRAP_REFUSAL: &str = "a run-time-queue message into the phase inlet of `osc~` whose phase \
     wraps to exactly 1.0 or is not finite ((hv_uint32_t)(p * 2^32) is undefined in C) is not lowered";

/// Cycle 67 (w1-fm3, Rule C): a queue-lowered `snapshot~` in a patch that also has an `env~` (their joint signal
/// order on the queue is not modelled).
pub const QUEUE_SNAP_ENV_REFUSAL: &str = "a run-time-queue `snapshot~` in a patch that also has an `env~` is not \
     lowered (their joint hvcc signal order on the run-time queue is not modelled; hvcc accepts it)";

/// Cycle 59 (B67): hvcc REJECTS a signal binop inlet fed by both a signal and a control connection
/// (HLangBinop.reduce, quotes paramsig-cycle59 [V2]: "A binary operator cannot have both a signal and control
/// connection to the same inlet").
pub const MIXED_INLET_REFUSAL: &str = "a signal binop inlet has both a signal and a control connection \
     (hvcc rejects it: \"A binary operator cannot have both a signal and control connection to the same inlet\")";

/// Cycle 59: the first (node order) VANILLA signal binop with an inlet fed by a signal AND a control edge.
fn mixed_binop_inlet(p: &Patch) -> Option<&Node> {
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

/// Cycle 59 (B67): is `n` a signal object the run-time queue writes: a `sig~` (incl. pd2hv's inserted
/// binop var, [P1] [P3]) with a CONTROL edge into inlet 0 and no signal edge, or an `osc~` with a control
/// edge into inlet 0 or 1 and NO signal on its frequency inlet 0 (its inner phasor is `__phasor_k~f`, [V3])?
fn q_sig_target(p: &Patch, n: &Node) -> bool {
    q_sig_target_c62(p, n)
        || q_line_target(p, n)
        || q_bp_target(p, n)
        || q_phasor_target(p, n)
        || q_lop_target(p, n)
        || q_osc_phase_target(p, n)
        || q_vcf_target(p, n)
}

/// Cycle 69 (w1-fm5, quotes fm5-cycle69 [V1]): a `vcf~` whose q inlet 2 has at least one edge, every one from a
/// CONTROL object, and every edge into its signal inlets 0 / 1 from a SIGNAL object (nothing into another inlet):
/// the queue runs libs/pd vcf~.pd's q chain (`[f $1]` -> `[moses 1e-05]` -> invq / ampcorrect / min~ right) on each
/// q message ([`vcf_q_values`] at run time).
fn q_vcf_target(p: &Patch, n: &Node) -> bool {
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

/// Cycle 68 (w1-fm4, Rule D, quotes fm4-cycle68 [L1] [L2]): a `lop~` / `hip~` whose cutoff inlet 1 has at least one
/// edge, every one from a CONTROL object, every edge into its signal inlet 0 from a SIGNAL object, and no edge into
/// any other inlet: the queue runs libs/pd lop~.pd / hip~.pd's coefficient chain on each cutoff message.
fn q_lop_target(p: &Patch, n: &Node) -> bool {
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
fn q_osc_phase_target(p: &Patch, n: &Node) -> bool {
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
/// [`q_osc_phase_target`] or the k-rate frequency target of cycle 59 with a phase edge).
fn q_has_phase_edge(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "osc~"
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == 1
                && !p.node(e.src_node).map(is_signal_obj).unwrap_or(false)
        })
}

/// Cycle 67 (w1-fm3, quotes fm3-cycle67 [P1]-[P5]): a `phasor~` whose every incoming edge is a CONTROL edge into its
/// frequency inlet 0 (at least one; nothing into the phase inlet 1): HLangPhasor's `__phasor_k~f`, its increment
/// driven by the queue exactly as an osc~'s frequency (sPhasor_k_updateFrequency).
fn q_phasor_target(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || n.name != "phasor~" {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    !ins.is_empty() && ins.iter().all(|e| !is_sig(e) && e.dst_inlet == 0)
}

/// Cycle 63 (B70): a `line~` with a CONTROL edge and no signal edge (libs/pd/line~.pd: both inlets go to
/// heavy `__line~f`, which ignores the inlet, quotes fire1-cycle63 [L1] [L4]): the queue drives its state.
fn q_line_target(p: &Patch, n: &Node) -> bool {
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
fn q_bp_target(p: &Patch, n: &Node) -> bool {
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

/// Cycle 59 (B67): the cycle-59..62 queue signal targets (`sig~`, `osc~`), kept so that a patch only the
/// cycle-63 targets make eligible keeps its earlier refusal text when the queue refuses it (B26).
fn q_sig_target_c62(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "sig~" | "osc~") {
        return false;
    }
    let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
    let is_sig = |e: &Edge| p.node(e.src_node).map(is_signal_obj).unwrap_or(false);
    let ctl = ins.iter().any(|e| !is_sig(e));
    let sig0 = ins.iter().any(|e| e.dst_inlet == 0 && is_sig(e));
    ctl && !sig0 && (n.name == "osc~" || ins.iter().all(|e| e.dst_inlet == 0))
}

/// Cycle 59 (B67): a host-parameter patch whose control part meets the signal graph ONLY through
/// edges from a control object into a run-time queue signal target ([`q_sig_target`]); no signal ->
/// control edge. (`midi_decoupled` patches pass trivially.)
fn param_coupling_ok(patch: &Patch) -> bool {
    param_coupling_with(patch, q_sig_target)
}

/// Cycle 63: [`param_coupling_ok`] with the cycle-59..62 targets only.
fn param_coupling_ok_c62(patch: &Patch) -> bool {
    param_coupling_with(patch, q_sig_target_c62)
}

/// Cycle 67 (w1-fm3, Rule C, quotes fm3-cycle67 [S1] [S2]): a `snapshot~` the run-time queue lowers: every incoming
/// edge into inlet 0 (its one `inlet~ -~>`), at least one from a SIGNAL object and at least one from a control
/// object (the message that arms it).
fn q_snap_node(p: &Patch, n: &Node) -> bool {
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
fn param_coupling_ok_c67(patch: &Patch) -> bool {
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
pub fn param_coupling_failures(patch: &Patch) -> Vec<String> {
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
        out.push(format!(
            "{}: `{}` (node {}) outlet {} -> `{}` (node {}) inlet {}",
            kind, s.name, s.index, e.src_outlet, d.name, d.index, e.dst_inlet
        ));
    }
    out
}

/// Cycle 67 (w1-fm3 step 1): [`PARAM_SIGNAL_REFUSAL`] (kept, B26) with the true cause appended: `cause` is the
/// failing coupling ([`param_coupling_failures`]'s first) or the class check's / queue's own refusal.
fn param_signal_refusal_with(n: &Node, cause: &str) -> String {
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
const STATIC_RUNTIME_TIMED_REFUSAL: &str =
    "a periodic / runtime-timed control object is outside the static loadbang schedule";

/// Cycle 60 (B69 a): a patch with no host parameter / MIDI object whose control part IS coupled to the signal graph,
/// and only through the cycle-59 run-time queue targets ([`param_coupling_ok`]; no signal -> control edge, no binop
/// inlet fed by a signal and a control edge).
fn coupled_queue_eligible(patch: &Patch) -> bool {
    !midi_decoupled(patch) && param_coupling_ok(patch) && mixed_binop_inlet(patch).is_none()
}

/// Cycle 63: [`coupled_queue_eligible`] with the cycle-59..62 targets only.
fn coupled_queue_eligible_c62(patch: &Patch) -> bool {
    !midi_decoupled(patch) && param_coupling_ok_c62(patch) && mixed_binop_inlet(patch).is_none()
}

/// Cycle 63 (B54 / B70): a coupled patch the static path refused that the run-time queue may now lower: it
/// is queue-eligible with the cycle-63 targets and has a queue-driven `line~` / `bp~` centre frequency, or
/// a `random` with the build's seeds supplied. A queue error keeps the static text unchanged (B26).
fn c63_queue_entry(patch: &Patch) -> bool {
    coupled_queue_eligible(patch)
        && (patch
            .nodes
            .iter()
            .any(|n| q_line_target(patch, n) || q_bp_target(patch, n))
            || (patch.random_seeds.is_some()
                && patch
                    .nodes
                    .iter()
                    .any(|n| n.kind == NodeKind::Object && n.name == "random"))
            // Cycle 70 (w1-fm6, Rule I): a `vcf~` q driven on ANY control route (a delay's output, a loadbang
            // msg, ...), not only a host parameter: hvcc runs the same q chain whatever sends the message
            // (quotes fm6-cycle70 [C1]-[C7]; judge probe j69b).
            || patch.nodes.iter().any(|n| q_vcf_target(patch, n)))
}

/// Cycle 70 (w1-fm6): [`c63_queue_entry`] holds for this patch ONLY because of a queue-driven `vcf~` q.
fn c63_vcf_only_entry(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| q_vcf_target(patch, n))
        && !patch
            .nodes
            .iter()
            .any(|n| q_line_target(patch, n) || q_bp_target(patch, n))
        && !(patch.random_seeds.is_some()
            && patch
                .nodes
                .iter()
                .any(|n| n.kind == NodeKind::Object && n.name == "random"))
}

/// Cycle 64 (B70): the largest `env~` window lowered (its state is 3 * window words of the queue block).
pub const ENV_MAX_WINDOW: u32 = 16384;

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
    !ins.is_empty()
        && ins.iter().all(|e| e.dst_inlet == 0 && is_sig(e))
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

/// Cycle 64 (B70): [`param_coupling_ok`] that also admits an edge out of a [`q_env_source`] `env~` into a control
/// object (its message enters the run-time queue).
fn param_coupling_c64(patch: &Patch) -> bool {
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            (Some(s), Some(d)) => {
                if s.kind == NodeKind::Object && s.name == "env~" {
                    // env~ -> control: the queue; env~ -> a signal object: refused (it has no signal outlet).
                    !is_signal_obj(d) && q_env_source(patch, s)
                } else {
                    is_signal_obj(s) == is_signal_obj(d)
                        || (!is_signal_obj(s) && q_sig_target(patch, d))
                }
            }
            _ => false,
        })
}

/// Cycle 64 (B70): a coupled patch the static path refused, with at least one `env~` and every `env~` a
/// [`q_env_source`], whose every other coupling is a cycle-63 queue target. Patches without a connected `env~`
/// never take this entry (their routes and texts are unchanged); a queue error keeps the static text (B26).
fn c64_queue_entry(patch: &Patch) -> bool {
    let envs: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "env~")
        .collect();
    !envs.is_empty()
        && envs.iter().all(|n| q_env_source(patch, n))
        && !midi_decoupled(patch)
        && param_coupling_c64(patch)
        && mixed_binop_inlet(patch).is_none()
}

/// Cycle 63 (B54): the user `random` boxes in FILE order (record order across canvases, hvcc's
/// `cRandom_init` order, quotes [R5]): a flattened sub-patch node by its file position, else its index.
pub fn random_boxes(patch: &Patch) -> Vec<usize> {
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
pub fn random_seed_map(patch: &Patch) -> Result<HashMap<usize, u32>, String> {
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
fn queue_plan_with_signal_cells(patch: &Patch, q: QueuePlan) -> ControlPlan {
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
/// format `f_`, quotes fm6-cycle70 [H1]) -- the same `PhasorMode::Signal` slice0 has lowered on the static path since
/// cycle 35 (FascinationMachine III's random_source.pd: `sig~` -> `phasor~`). Node order.
fn queue_signal_phasors(patch: &Patch) -> Vec<(usize, PhasorMode)> {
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

const QUEUE_NEW: [&str; 21] = [
    // Cycle 73 (w1-fm9): a `set` of another table into a queue-driven `tabread`.
    QUEUE_TABSET_REFUSAL,
    PARAM_SIGNAL_REFUSAL,
    QUEUE_OSC_PHASE_REFUSAL,
    QUEUE_OSC_PHASE_WRAP_REFUSAL,
    PARAM_SHAPE_REFUSAL,
    PARAM_SEND_SHAPE_REFUSAL,
    MIDI_SIGNAL_REFUSAL,
    MIDI_OUT_SIGNAL_REFUSAL,
    MIDIOUT_REFUSAL,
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
];

fn is_new_queue_refusal(e: &str) -> bool {
    QUEUE_NEW.iter().any(|t| e.contains(t))
}

/// Upper bound on the statements of all dispatch bodies together. Cycle 74 (w1-fm10, B77 (b)): of the SHARED program
/// the IR emits (every target `sbody` / flat body plus every outlined [`QProc`]; an `If` is 1 + its arms, a `Call`
/// is 1).
pub const MAX_QUEUE_STMTS: usize = 50_000;
/// Cycle 74 (w1-fm10, B77 (b)): upper bound on the FLAT (fully inlined) program the analyses walk (the pending-slot
/// proof, the timing bound, the flush check). FascinationMachine I is 55 643 statements flat.
pub const MAX_QUEUE_FLAT_STMTS: usize = 1_000_000;
/// Upper bound on the dispatch targets (delay x message shape).
pub const MAX_QUEUE_TARGETS: usize = 256;

// ---- the queue path: the program ----------------------------------------------

/// A run-time f32 value: a compile-time constant (hvcc's f32 arithmetic folded
/// exactly, `binop_eval`) or a local computed by the dispatch.
#[derive(Clone, Debug, PartialEq)]
pub enum QV {
    K(f32),
    L(u32),
}

/// One atom of a run-time message: its TYPE is known at compile time.
#[derive(Clone, Debug, PartialEq)]
pub enum QAtom {
    Bang,
    Sym(String),
    F(QV),
}

/// A local's definition (evaluated once, when the dispatch reaches it).
#[derive(Clone, Debug, PartialEq)]
pub enum QE {
    /// The f32 state cell (`__var` value, stateful binop `k`, `__if` k).
    Load(u32),
    /// hvcc's `cBinop_perform_op` in f32 (`rt_binop`).
    Bin(BinOp, QV, QV),
    /// `(float) hv_getSampleRate(_c)` (HvControlSystem.c:25).
    Sr,
    /// `(float) msg_getTimestamp(m)` (HvControlSystem.c:31): the dispatch's ts.
    Now,
    /// Float `i` of the dispatched message's payload.
    Pay(u32),
    /// Cycle 54: `hv_floor_f` / `hv_ceil_f` (HvControlUnop.c:42-43, `__floor` / `__ceil` of
    /// libs/pd/int.pd) on a run-time value.
    Floor(QV),
    Ceil(QV),
    /// Cycle 60 (B69): any other control unop on a run-time value ([`rt_unop`]).
    Un(UnOp, QV),
    /// Cycle 63 (B54): one `cRandom_onMessage` inlet-0 step on the u32 state held (as bits) in state cell
    /// `c` (quotes fire1-cycle63 [R4]): `state = (u32)((u64 state * 279470273) % 4294967291)`, stored
    /// back; the value is `(float)(state >> 9) * 0.00000011920929f`. Side-effecting: evaluated exactly
    /// once, where the dispatch reaches it (as every `Let`).
    Rand(u32),
    /// Cycle 73 (w1-fm9, B-OP5 step 9): `hTable_getBuffer(table)[(hv_uint32_t) f]` of READ-ONLY table `t`
    /// ([`QueuePlan::tables`]; quotes fm9-cycle73 [C2] [C4]). Only reached under a [`QCond::TabIn`] of the same
    /// value and table length, so the index is in range.
    TabRead(u32, QV),
}

/// A run-time branch condition.
#[derive(Clone, Debug, PartialEq)]
pub enum QCond {
    /// The binary32 bits of the value equal a hash (`__switchcase` on a float).
    BitsEq(QV, u32),
    /// `v != 0.0f`.
    NonZero(QV),
    /// Cycle 73 (w1-fm9): cTabread_onMessage's guard on a float ([C4]: `f >= 0.0f` and
    /// `(hv_uint32_t) f < hTable_getSize`) for a table of `len` floats (HV_SIMD_NONE: size == length):
    /// `f >= 0.0f && f < (float) len` (equal for every f below 2^32, the cast's defined range; NaN: false).
    TabIn(QV, u32),
}

/// One statement of a dispatch body (structured; executed in order).
#[derive(Clone, Debug, PartialEq)]
pub enum QStmt {
    Let(u32, QE),
    Store(u32, QV),
    If(QCond, Vec<QStmt>, Vec<QStmt>),
    /// `cPrint_onMessage`: the hook with the dispatch's ts.
    Print {
        label: String,
        atoms: Vec<QAtom>,
    },
    /// Cycle 55 (B60 step 2): an extern send's `getSendHook()(_c, name, hash, m)` (ControlSend.py,
    /// quotes [G1]): `pdlang_host_send(ctx, hash, ts, floats, n)` with the dispatch's ts.
    HostSend {
        hash: u32,
        atoms: Vec<QV>,
    },
    /// `cDelay_onMessage` inlet 0 (anything but flush / clear): schedule a copy
    /// at `ts + delay` into the first free of the 8 slots, as target `target`.
    Sched {
        delay: u32,
        target: u32,
        pay: Vec<QV>,
    },
    /// inlet 0 `clear`: cancel every slot.
    Clear(u32),
    /// inlet 0 `flush`: in slot order, send each pending message at the current
    /// ts (its slot cleared first), cancel it; then clear every slot.
    Flush(u32),
    /// inlet 1: `delay = hv_millisecondsToSamples(ms)`.
    SetMs {
        delay: u32,
        ms: QV,
    },
    /// inlet 2: `delay = (hv_uint32_t) hv_max_f(0.0f, v)`.
    SetSamples {
        delay: u32,
        v: QV,
    },
    /// Cycle 59 (B67): a float into the frequency inlet of a message-driven `osc~` (its inner
    /// `__phasor_k~f`, quotes paramsig-cycle59 [S3] [S4]): the i32 increment held in state cell `cell`
    /// becomes `(hv_int32_t)(f * (2^32 / sr))` with the product in DOUBLE and the run-time sr; the phase
    /// is kept. (A float into a message-driven `sig~` is a plain [`QStmt::Store`] into its cell, [S1].)
    SetInc {
        cell: u32,
        f: QV,
    },
    /// Cycle 63 (B70): `sLine_onMessage` HV_SIMD_NONE (quotes fire1-cycle63 [L4]) on a queue-driven
    /// `line~` whose state is the four cells `cell..cell+3` = n (i32 bits), x, m, t. `ms: Some` = a ramp:
    /// `x = (n > 0) ? x + m : t; n = (int) hv_millisecondsToSamples(ms); m = (v - x) / (float) n; t = v`;
    /// `ms: None` = a jump: `n = 0; x = v; m = 0; t = v`.
    LineSet {
        cell: u32,
        v: QV,
        ms: Option<QV>,
    },
    /// Cycle 63 (B70): `stop`: `x = (n > 0) ? x + m : t; n = 0; m = 0; t = x` ([L4]).
    LineStop(u32),
    /// Cycle 63 (B54): a compile-time u32 written into a cell as BITS (a `seed` into `__random`).
    SetBits {
        cell: u32,
        bits: u32,
    },
    /// Cycle 74 (w1-fm10, B77 (b)): run shared dispatch body [`QueuePlan::procs`]`[proc]` to completion here, its
    /// parameter `i` = `args[i]` (docs/DESIGN-control-runtime.md section 39). Only in [`QTarget::sbody`] and in
    /// the procs; never in a flat [`QTarget::body`].
    Call {
        proc: u32,
        args: Vec<QV>,
    },
}

/// Cycle 74 (w1-fm10, B77 (b)): one shared dispatch body -- the statements of one (node, inlet, message) send, with
/// the message's run-time floats as parameters (locals `0..nparams`), called from every place that sends it (as
/// hvcc's one `_sendMessage` function per object). Holds no state: state lives in the cells.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QProc {
    pub nparams: u32,
    pub nlocals: u32,
    pub body: Vec<QStmt>,
}

/// The shape of one atom of a scheduled message (its floats are the payload).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum QShape {
    B,
    S(String),
    F,
}

/// A dispatch target: the loadbang (target 0, `delay: None`) or the output of one
/// `__delay` for one message shape.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QTarget {
    pub delay: Option<u32>,
    /// Cycle 54 (B60 step 1): a HOST target: the receiver hash a host addresses through
    /// `pdlang_send_message` (hvcc's `hv_sendMessageToReceiver`); its shape is `npay` floats.
    pub host: Option<u32>,
    pub shape: Vec<QShape>,
    pub npay: u32,
    pub nlocals: u32,
    pub body: Vec<QStmt>,
    /// Cycle 64 (B70): an `env~` OUTLET target: the index into [`QueuePlan::envs`] whose message
    /// (one float, the dB value, quotes fire2-cycle64 [E6]) the signal loop schedules.
    pub env: Option<u32>,
    /// Cycle 74 (w1-fm10, B77 (b)): the SHARED form of `body` (with [`QStmt::Call`]s into [`QueuePlan::procs`]) and
    /// its local count; what the IR and the reference machine run. None = no shared body is used by this plan
    /// (then `body` is run, as before). `body` stays the FLAT program every analysis reads.
    pub sbody: Option<Vec<QStmt>>,
    pub snlocals: u32,
}

/// Cycle 64 (B70): one `env~` (libs/pd/env~.pd = heavy `__env~f`, quotes fire2-cycle64 [E1]-[E7]) whose
/// output message enters the run-time queue: its window / period after sEnv_init's HV_SIMD_NONE clamps
/// ([E5]) and its dispatch target (the outlet's propagation, [Q4]). The signal loop owns its state
/// (`n`, the hanning weights, the 2 * window buffer, in the queue block after every other word).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QEnv {
    pub node: usize,
    pub window: u32,
    pub period: u32,
    pub target: u32,
}

/// Cycle 67 (w1-fm3, Rule C): one queue-lowered `snapshot~` (quotes fm3-cycle67 [S2]), in hvcc's signal order:
/// its armed cell (f32 word, 0 = __HV_SAMPLE_NULL) and the target its queued float runs.
#[derive(Clone, Debug, PartialEq)]
pub struct QSnap {
    pub node: usize,
    pub cell: u32,
    pub target: u32,
}

/// One `__delay` (libs/pd/delay.pd, pipe.pd, metro.pd), in creation order.
#[derive(Clone, Debug, PartialEq)]
pub struct QDelay {
    /// The user's object it belongs to (diagnostics / docs).
    pub origin: usize,
    /// `cDelay_init(.., {float(delay)}f)`: the creation ms (f32).
    pub init_ms: f32,
    /// Proven upper bound on its pending messages (<= 8).
    pub bound: u32,
    /// Some dispatch flushes it.
    pub flushed: bool,
}

/// Cycle 46 (task 46.1, B19 step 9): hvcc's message queue AT RUN TIME
/// (docs/DESIGN-control-timed.md sections 2-3 and 6 step 2,
/// docs/DESIGN-control-runtime.md section 14, docs/STATE-ABI.md 4r).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QueuePlan {
    /// Initial values of the f32 state cells.
    pub cells: Vec<f32>,
    pub delays: Vec<QDelay>,
    /// Target 0 is the loadbang.
    pub targets: Vec<QTarget>,
    /// Queue nodes: 8 x delays + 1 (+1 per flushed delay).
    pub capacity: u32,
    /// The most payload floats of any target.
    pub max_pay: u32,
    /// Cycle 54: queue nodes reserved for host messages (0 = no host target: the layout and IR
    /// of every earlier queue patch are unchanged).
    pub host_nodes: u32,
    /// Cycle 58 (B60 step 3): the exported parameter descriptor (`pdlang_param_info`), empty for
    /// a patch without an extern receive / send (no symbol is emitted then).
    pub params: Vec<HostParam>,
    /// Cycle 59 (B67): the message-driven `sig~` (incl. pd2hv's inserted binop vars) the queue writes,
    /// as (node, state cell): the cell holds the f32 value the signal loop reads each sample (after
    /// that sample's due messages, [Q2]); its init value is the sig~'s arg. Empty on every earlier
    /// queue plan (unchanged layout and IR).
    pub sig_cells: Vec<(usize, u32)>,
    /// Cycle 59 (B67): the message-driven `osc~` (control on its frequency inlet) the queue drives, as
    /// (node, state cell): the cell holds the i32 phase increment (init: the creation arg's, written by
    /// the signal lowering's init). Empty on every earlier queue plan.
    pub osc_cells: Vec<(usize, u32)>,
    /// Cycle 67 (w1-fm3): the nodes of `osc_cells` that are a `phasor~` (`__phasor_k~f`, no cosine stage); the
    /// cell is the same i32 increment. Empty on every earlier queue plan.
    pub phasor_nodes: Vec<usize>,
    /// Cycle 63 (B54): the state cells that hold a `__random`'s u32 state as BITS (their init value is
    /// written by bits, never through a float constant). Empty on every earlier queue plan.
    pub rand_cells: Vec<u32>,
    /// Cycle 63 (B70): the queue-driven `line~` as (node, first of its four cells n x m t, all zero at
    /// init = sLine_init [L3]); the signal loop runs `__hv_line_f` on them each sample after the due
    /// messages. Empty on every earlier queue plan.
    pub line_cells: Vec<(usize, u32)>,
    /// Cycle 63 (B70): the `bp~` whose centre frequency the queue sets, as (node, first of its three
    /// coefficient cells b0 a1 a2; their init values are written by the signal lowering's init from the
    /// loadbang chain); the biquad reads them each sample. Empty on every earlier queue plan.
    pub bp_cells: Vec<(usize, u32)>,
    /// Cycle 64 (B70): the `env~`s whose message enters the queue, in hvcc's signal-function order
    /// ([Q5]: their equal-stamp messages are FIFO in that order). Empty on every earlier queue plan.
    pub envs: Vec<QEnv>,
    /// Cycle 67 (w1-fm3, Rule C): the queue-lowered `snapshot~`s, in hvcc's signal-function order. Empty on every
    /// earlier queue plan.
    pub snaps: Vec<QSnap>,
    /// Cycle 68 (w1-fm4, Rule D): the queue-driven `lop~` / `hip~` cutoff, as (node, first of its three cells gain b
    /// fc: lop~'s k / hip~'s g, the rpole coefficient, the stored cutoff). gain and b start at the loadbang chain's
    /// values (written by the signal lowering's init); the filter reads them each sample. Empty on every earlier plan.
    pub lop_cells: Vec<(usize, u32)>,
    /// Cycle 68 (w1-fm4, Rule E): the `osc~`s whose phase the queue sets, as (node, first of its two cells: the u32
    /// phase as bits, a pending flag); each sample, after its due messages, a set flag copies the bits into the
    /// oscillator's phase and clears. Empty on every earlier plan.
    pub phase_cells: Vec<(usize, u32)>,
    /// Cycle 69 (w1-fm5): the queue-driven `vcf~` q, as (node, first of its four cells: min~ right, invq, ampcorrect,
    /// the stored q), initialised to the creation q's folded chain; the signal reads the first three each sample
    /// after its due messages. Empty on every earlier plan.
    pub vcf_cells: Vec<(usize, u32)>,
    /// Cycle 73 (w1-fm9, B-OP5 step 9): the control tables a run-time `__tabread` reads, as their exact binary32
    /// contents (hTable_initWithData / hTable_init, quotes fm9-cycle73 [C1] [C2]). READ-ONLY: a queue plan holds a
    /// table only when no dispatch writes or re-targets it (a `tabwrite`, a `set`, keep their refusals), so the
    /// IR emits each as a private constant global, not state (docs/STATE-ABI.md unchanged). Empty on every
    /// earlier plan.
    pub tables: Vec<Vec<f32>>,
    /// Cycle 74 (w1-fm10, B77 (b)): the shared dispatch bodies the targets' `sbody` call. Empty (and every `sbody`
    /// None) when no (node, inlet, message) send is reached from two places: the plan is then the flat one.
    pub procs: Vec<QProc>,
    /// Cycle 77 (w1-fm13, Rule T, internal switch ON only): Some(TIMED_SR_FLOOR_HZ) when a delay's pending bound was
    /// proven by Rule T, which holds for sr >= that floor (B62's; docs/STATE-ABI.md "Host parameters"); None on every
    /// other plan. Not read by the IR (no layout or code change). Cycle 78 (w1-fm14): also set when T4 proved a bound
    /// whose resets a metro spaces (design.txt T4.4).
    pub sr_floor: Option<f64>,
}

/// hvcc's `cBinop_perform_op` for every op the run-time dispatch evaluates (quotes queueops-cycle60 [B1],
/// HvControlBinop.c:24-61): f32, `/` is `k != 0 ? f / k : 0`, max / min are `fmaxf` / `fminf` (LLVM `maxnum` /
/// `minnum`), comparisons give 1.0f / 0.0f. Cycle 60 (B69): every other op, as the run-time IR computes it.
/// hvcc's `(int) f` is C's float -> int conversion, undefined outside the int range; the IR uses LLVM's defined
/// `fptosi.sat` there (= Rust's saturating `as i32`: NaN -> 0), the emcc oracle's non-trapping wasm conversion; a
/// `% 0`-shaped C division by zero (`mod k` with 0 < |k| < 1, or `INT_MIN / -1`) is a C trap in hvcc and is
/// given a defined value here (0, or the wrapping result) -- never reached by a row with a valid oracle.
pub fn rt_binop(op: BinOp, f: f32, k: f32) -> f32 {
    let b = |c: bool| if c { 1.0 } else { 0.0 };
    let i = |x: f32| x as i32;
    match op {
        BinOp::Add => f + k,
        BinOp::Sub => f - k,
        BinOp::Mul => f * k,
        BinOp::Div => {
            if k != 0.0 {
                f / k
            } else {
                0.0
            }
        }
        BinOp::Max => f.max(k),
        BinOp::Min => f.min(k),
        BinOp::Lt => b(f < k),
        BinOp::Lte => b(f <= k),
        BinOp::Gt => b(f > k),
        BinOp::Gte => b(f >= k),
        BinOp::Eq => b(f == k),
        BinOp::Neq => b(f != k),
        // Cycle 59 (B67): HvControlBinop.c:57, hv_pow_f = powf (the run-time IR calls libm `powf`).
        BinOp::Pow => {
            if f > 0.0 {
                f.powf(k)
            } else {
                0.0
            }
        }
        // Cycle 60 (B69), [B1] 30-58.
        BinOp::IntDiv => match i(k) {
            0 => 0.0,
            ik => i(f).wrapping_div(ik) as f32,
        },
        BinOp::ModBi => match i(k) {
            0 => 0.0,
            ik => i(f).wrapping_rem(ik) as f32,
        },
        BinOp::ModUni => {
            let m = if k == 0.0 {
                0.0
            } else {
                match i(k) {
                    0 => 0.0,
                    ik => i(f).wrapping_rem(ik) as f32,
                }
            };
            if m < 0.0 {
                m + k.abs()
            } else {
                m
            }
        }
        BinOp::Shl => i(f).wrapping_shl(i(k) as u32) as f32,
        BinOp::Shr => i(f).wrapping_shr(i(k) as u32) as f32,
        BinOp::BitAnd => (i(f) & i(k)) as f32,
        BinOp::BitOr => (i(f) | i(k)) as f32,
        BinOp::LogAnd => b(!(f == 0.0 || k == 0.0)),
        BinOp::LogOr => b(!(f == 0.0 && k == 0.0)),
        BinOp::Atan2 => {
            if f == 0.0 && k == 0.0 {
                0.0
            } else {
                f.atan2(k)
            }
        }
    }
}

/// Cycle 60 (B69): `cUnop_onMessage` (quotes queueops-cycle60 [U1], HvControlUnop.c:19-51) on a run-time f32, as the
/// run-time IR computes it (libm `sinf cosf tanf atanf expf logf`, D-OP1); `Exp` here is the inner `__exp` (the
/// `[min 87.3365]` of libs/pd/exp.pd [L6] is a `QE::Bin(Min, ..)` before it), `Wrap` is libs/pd/wrap.pd's
/// `x - floorf(x)` [L5].
pub fn rt_unop(op: UnOp, f: f32) -> f32 {
    match op {
        UnOp::Abs => f.abs(),
        UnOp::Sin => f.sin(),
        UnOp::Cos => f.cos(),
        UnOp::Tan => f.tan(),
        UnOp::Atan => f.atan(),
        UnOp::Exp => f.exp(),
        UnOp::Log => {
            if f > 0.0 {
                f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log2 => {
            if f > 0.0 {
                unop_k_log2() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log10 => {
            if f > 0.0 {
                unop_k_log10() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Sqrt => {
            if f > 0.0 {
                f.sqrt()
            } else {
                0.0
            }
        }
        UnOp::Wrap => f - f.floor(),
        UnOp::Floor => f.floor(),
        UnOp::Ceil => f.ceil(),
    }
}

/// Cycle 60 (B69): every control binop is evaluated on the run-time queue (was: + - * / max min pow and the
/// comparisons). Kept as a function so the one call site reads as before.
fn rt_binop_ok(_op: BinOp) -> bool {
    true
}

/// `(hv_uint32_t) hv_max_f(0.0f, v)` (HvControlDelay.c:77), saturating where C
/// is undefined (the compile-time refusal excludes constants there).
pub fn samples_of(v: f32) -> u32 {
    let m = v.max(0.0);
    m as u32
}

impl QueuePlan {
    /// Cycle 55: does some dispatch call the host output hook (`pdlang_host_send`)?
    pub fn has_host_send(&self) -> bool {
        fn any(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::HostSend { .. } => true,
                QStmt::If(_, a, c) => any(a) || any(c),
                _ => false,
            })
        }
        self.targets.iter().any(|t| any(&t.body))
    }

    pub fn has_print(&self) -> bool {
        fn any(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::Print { .. } => true,
                QStmt::If(_, a, c) => any(a) || any(c),
                _ => false,
            })
        }
        self.targets.iter().any(|t| any(&t.body))
    }

    /// Reference execution (mirrors the IR op for op): the print calls a host
    /// would receive when processing `samples` samples at `sr`.
    pub fn run(&self, sr: f64, samples: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        let mut n: u64 = 0;
        while n < samples {
            m.before_sample(n as u32);
            n += 1;
        }
        m.prints
    }

    /// Cycle 74 (w1-fm10): [`QueuePlan::run`] on the FLAT bodies (the cross-check of the shared form).
    pub fn run_flat(&self, sr: f64, samples: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        m.flat = true;
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.prints
    }

    /// Cycle 74 (w1-fm10): the number of shared bodies the IR emits as functions.
    pub fn n_procs(&self) -> usize {
        self.procs.len()
    }

    /// Cycle 74 (w1-fm10, measurement): (flat statements, shared statements) of the dispatch program -- every target's
    /// flat body; every target's emitted body (`sbody`, else `body`) plus every proc (an If = 1 + arms, a Call = 1).
    pub fn program_sizes(&self) -> (usize, usize) {
        let flat = self.targets.iter().map(|t| qsize(&t.body)).sum();
        let shared = self
            .targets
            .iter()
            .map(|t| qsize(t.sbody.as_ref().unwrap_or(&t.body)))
            .sum::<usize>()
            + self.procs.iter().map(|p| qsize(&p.body)).sum::<usize>();
        (flat, shared)
    }

    /// Cycle 54: the reference run of a host event list (`Ok((hash, delay_ms, floats))` = a
    /// `pdlang_send_message` call between blocks, `Err(n)` = a `pdlang_process` of n samples).
    #[allow(clippy::type_complexity)]
    pub fn run_host(
        &self,
        sr: f64,
        events: &[HostEvent],
    ) -> (Vec<(u32, String, Vec<TVal>)>, Vec<i32>) {
        let mut m = QMachine::new(self, sr);
        let mut now: u32 = 0;
        let mut rcs = Vec::new();
        for e in events {
            match e {
                Ok((h, ms, f)) => rcs.push(m.host_send(now, *h, *ms, f)),
                Err(n) => {
                    for _ in 0..*n {
                        m.before_sample(now);
                        now += 1;
                    }
                }
            }
        }
        (m.prints, rcs)
    }

    /// The same with the host processing `parts` block sizes in turn (the ctx
    /// ABI's partition independence: delivery is per sample).
    pub fn run_partitioned(&self, sr: f64, parts: &[u32]) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        let mut now: u32 = 0;
        for p in parts {
            for _ in 0..*p {
                m.before_sample(now);
                now = now.wrapping_add(1);
            }
        }
        m.prints
    }

    /// The largest number of queue nodes in use at any time during `samples`
    /// samples (a unit-test probe of the capacity bound).
    pub fn max_in_use(&self, sr: f64, samples: u64) -> u32 {
        let mut m = QMachine::new(self, sr);
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.max_used
    }
}

/// The reference machine: the ctx state of docs/STATE-ABI.md 4r as Rust values.
struct QMachine<'a> {
    p: &'a QueuePlan,
    sr: f64,
    qmin: u32,
    seq: u32,
    ts: Vec<u32>,
    sq: Vec<u32>,
    tgt: Vec<i32>,
    pay: Vec<Vec<f32>>,
    dsamp: Vec<u32>,
    slots: Vec<[i32; HV_DELAY_SLOTS]>,
    cells: Vec<f32>,
    prints: Vec<(u32, String, Vec<TVal>)>,
    max_used: u32,
    /// Cycle 54: queue nodes holding a pending host message.
    hcnt: u32,
    /// Cycle 74 (w1-fm10): run the FLAT bodies even where a shared one exists (a unit-test cross-check only).
    flat: bool,
}

impl<'a> QMachine<'a> {
    fn new(p: &'a QueuePlan, sr: f64) -> Self {
        let n = p.capacity as usize;
        let mut m = QMachine {
            p,
            sr,
            qmin: 0,
            seq: 1,
            ts: vec![0; n],
            sq: vec![0; n],
            tgt: vec![-1; n],
            pay: vec![vec![0.0; p.max_pay as usize]; n],
            dsamp: p.delays.iter().map(|d| ms2samples(d.init_ms, sr)).collect(),
            slots: vec![[-1; HV_DELAY_SLOTS]; p.delays.len()],
            cells: p.cells.clone(),
            prints: Vec::new(),
            max_used: 1,
            hcnt: 0,
            flat: false,
        };
        m.tgt[0] = 0; // the ctor's bang @ ts 0 to __hv_init (Heavy_NAME.cpp:66-68)
        m
    }

    fn before_sample(&mut self, now: u32) {
        if self.qmin > now {
            return;
        }
        loop {
            let mut best: Option<usize> = None;
            for k in 0..self.tgt.len() {
                if self.tgt[k] < 0 {
                    continue;
                }
                best = match best {
                    None => Some(k),
                    Some(b) if (self.ts[k], self.sq[k]) < (self.ts[b], self.sq[b]) => Some(k),
                    x => x,
                };
            }
            let b = match best {
                None => {
                    self.qmin = u32::MAX;
                    return;
                }
                Some(b) => b,
            };
            if self.ts[b] > now {
                self.qmin = self.ts[b];
                return;
            }
            let t = self.tgt[b] as usize;
            if let Some(d) = self.p.targets[t].delay {
                // cDelay_clearExecutingMessage
                if let Some(s) = self.slots[d as usize].iter_mut().find(|s| **s == b as i32) {
                    *s = -1;
                }
            }
            let ts = self.ts[b];
            let pay = self.pay[b].clone();
            self.exec(t, ts, &pay);
            self.tgt[b] = -1; // mq_pop after sendMessage
            if self.p.targets[t].host.is_some() {
                self.hcnt -= 1;
            }
        }
    }

    /// Cycle 54: `pdlang_send_message(ctx, hash, delay_ms, f, n)` between process calls, `now` =
    /// the samples processed so far (hvcc's blockStartTimestamp). Returns the ABI's result.
    fn host_send(&mut self, now: u32, hash: u32, delay_ms: f64, f: &[f32]) -> i32 {
        let n = f.len() as u32;
        let t = self
            .p
            .targets
            .iter()
            .position(|t| t.host == Some(hash) && t.npay == n);
        let t = match t {
            Some(t) => t,
            // a receiver this patch has, but a float count it was not compiled for
            None if self.p.targets.iter().any(|t| t.host == Some(hash)) => return 0,
            // hvcc: queued, then dropped at drain (`default: return;`, [Q3])
            None => return 1,
        };
        if self.hcnt >= self.p.host_nodes {
            return 0;
        }
        let k = self
            .tgt
            .iter()
            .position(|x| *x < 0)
            .expect("a free node (host_nodes reserved)");
        let ts = now.wrapping_add((delay_ms.max(0.0) * (self.sr / 1000.0)) as u32);
        self.ts[k] = ts;
        self.sq[k] = self.seq;
        self.seq = self.seq.wrapping_add(1);
        self.tgt[k] = t as i32;
        for (j, x) in f.iter().enumerate() {
            self.pay[k][j] = *x;
        }
        if ts < self.qmin {
            self.qmin = ts;
        }
        self.hcnt += 1;
        1
    }

    fn exec(&mut self, t: usize, ts: u32, pay: &[f32]) {
        let tg = &self.p.targets[t];
        // Cycle 74 (w1-fm10): the shared form when the plan has one (what the IR runs).
        let (body, nl) = match (&tg.sbody, self.flat) {
            (Some(b), false) => (b, tg.snlocals),
            _ => (&tg.body, tg.nlocals),
        };
        let mut loc = vec![0.0f32; nl as usize];
        self.walk(body, ts, pay, &mut loc);
    }

    fn val(loc: &[f32], v: &QV) -> f32 {
        match v {
            QV::K(x) => *x,
            QV::L(i) => loc[*i as usize],
        }
    }

    fn walk(&mut self, body: &'a [QStmt], ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        for s in body {
            match s {
                QStmt::Let(i, e) => {
                    let v = match e {
                        QE::Load(c) => self.cells[*c as usize],
                        QE::Bin(op, a, b) => rt_binop(*op, Self::val(loc, a), Self::val(loc, b)),
                        QE::Sr => self.sr as f32,
                        QE::Now => ts as f32,
                        QE::Pay(j) => pay[*j as usize],
                        QE::Floor(a) => Self::val(loc, a).floor(),
                        QE::Ceil(a) => Self::val(loc, a).ceil(),
                        QE::Un(op, a) => rt_unop(*op, Self::val(loc, a)),
                        QE::Rand(c) => {
                            let (s, f) = random_step(self.cells[*c as usize].to_bits());
                            self.cells[*c as usize] = f32::from_bits(s);
                            f
                        }
                        QE::TabRead(t, a) => {
                            self.p.tables[*t as usize][Self::val(loc, a) as u32 as usize]
                        }
                    };
                    loc[*i as usize] = v;
                }
                QStmt::Store(c, v) => self.cells[*c as usize] = Self::val(loc, v),
                QStmt::SetBits { cell, bits } => self.cells[*cell as usize] = f32::from_bits(*bits),
                // Cycle 63 (B70): sLine_onMessage HV_SIMD_NONE ([L4]); n is kept as the cell's i32 bits.
                QStmt::LineSet { cell, v, ms } => {
                    let c = *cell as usize;
                    let v = Self::val(loc, v);
                    match ms {
                        Some(ms) => {
                            let n_old = self.cells[c].to_bits() as i32;
                            let (x, m, t) =
                                (self.cells[c + 1], self.cells[c + 2], self.cells[c + 3]);
                            let x = if n_old > 0 { x + m } else { t };
                            let n = ms2samples(Self::val(loc, ms), self.sr) as i32;
                            self.cells[c] = f32::from_bits(n as u32);
                            self.cells[c + 1] = x;
                            self.cells[c + 2] = (v - x) / (n as f32);
                            self.cells[c + 3] = v;
                        }
                        None => {
                            self.cells[c] = f32::from_bits(0);
                            self.cells[c + 1] = v;
                            self.cells[c + 2] = 0.0;
                            self.cells[c + 3] = v;
                        }
                    }
                }
                QStmt::LineStop(cell) => {
                    let c = *cell as usize;
                    let n_old = self.cells[c].to_bits() as i32;
                    let (x, m, t) = (self.cells[c + 1], self.cells[c + 2], self.cells[c + 3]);
                    let x = if n_old > 0 { x + m } else { t };
                    self.cells[c] = f32::from_bits(0);
                    self.cells[c + 1] = x;
                    self.cells[c + 2] = 0.0;
                    self.cells[c + 3] = x;
                }
                // Cycle 59: the osc~ increment, kept as the cell's bits (the IR stores an i32 there).
                QStmt::SetInc { cell, f } => {
                    let inc = (Self::val(loc, f) as f64 * (4294967296.0 / self.sr)) as i32;
                    self.cells[*cell as usize] = f32::from_bits(inc as u32);
                }
                QStmt::If(c, a, b) => {
                    let yes = match c {
                        QCond::BitsEq(v, h) => Self::val(loc, v).to_bits() == *h,
                        QCond::NonZero(v) => Self::val(loc, v) != 0.0,
                        QCond::TabIn(v, len) => {
                            let f = Self::val(loc, v);
                            f >= 0.0 && f < *len as f32
                        }
                    };
                    self.walk(if yes { a } else { b }, ts, pay, loc);
                }
                QStmt::Print { label, atoms } => {
                    let v = atoms
                        .iter()
                        .map(|a| match a {
                            QAtom::Bang => TVal::Bang,
                            QAtom::Sym(s) => TVal::S(s.clone()),
                            QAtom::F(x) => TVal::F(Self::val(loc, x)),
                        })
                        .collect();
                    self.prints.push((ts, label.clone(), v));
                }
                // Cycle 55: the host output call, in the same trace (its order vs print matters).
                QStmt::HostSend { hash, atoms } => {
                    let v = atoms.iter().map(|x| TVal::F(Self::val(loc, x))).collect();
                    self.prints
                        .push((ts, format!("{}{:08x}", HOST_SEND_LABEL, hash), v));
                }
                QStmt::Sched {
                    delay,
                    target,
                    pay: pv,
                } => {
                    let d = *delay as usize;
                    let si = self.slots[d].iter().position(|s| *s < 0);
                    let k = self.tgt.iter().position(|x| *x < 0);
                    let (si, k) = match (si, k) {
                        (Some(si), Some(k)) => (si, k),
                        // Proven unreachable at compile time (QDelay::bound, capacity).
                        _ => panic!(
                            "queue capacity / delay slots exceeded (compile-time bound broken)"
                        ),
                    };
                    let nts = ts.wrapping_add(self.dsamp[d]);
                    self.ts[k] = nts;
                    self.sq[k] = self.seq;
                    self.seq = self.seq.wrapping_add(1);
                    self.tgt[k] = *target as i32;
                    for (j, x) in pv.iter().enumerate() {
                        self.pay[k][j] = Self::val(loc, x);
                    }
                    self.slots[d][si] = k as i32;
                    if nts < self.qmin {
                        self.qmin = nts;
                    }
                    let used = self.tgt.iter().filter(|x| **x >= 0).count() as u32;
                    self.max_used = self.max_used.max(used);
                }
                QStmt::Clear(d) => {
                    for s in self.slots[*d as usize].iter_mut() {
                        if *s >= 0 {
                            self.tgt[*s as usize] = -1;
                        }
                        *s = -1;
                    }
                }
                QStmt::Flush(d) => {
                    let d = *d as usize;
                    for i in 0..HV_DELAY_SLOTS {
                        let k = self.slots[d][i];
                        if k >= 0 {
                            let k = k as usize;
                            self.slots[d][i] = -1; // clearExecutingMessage (first match = i)
                            let t = self.tgt[k] as usize;
                            let pay = self.pay[k].clone();
                            self.exec(t, ts, &pay); // msg_setTimestamp(n, now)
                            self.tgt[k] = -1; // hv_cancelMessage
                        }
                    }
                    for s in self.slots[d].iter_mut() {
                        *s = -1;
                    }
                }
                QStmt::SetMs { delay, ms } => {
                    self.dsamp[*delay as usize] = ms2samples(Self::val(loc, ms), self.sr)
                }
                QStmt::SetSamples { delay, v } => {
                    self.dsamp[*delay as usize] = samples_of(Self::val(loc, v))
                }
                // Cycle 74 (w1-fm10): a shared body, run to completion here with the dispatch's ts.
                QStmt::Call { proc, args } => {
                    let pr = &self.p.procs[*proc as usize];
                    let mut l2 = vec![0.0f32; pr.nlocals as usize];
                    for (i, a) in args.iter().enumerate() {
                        l2[i] = Self::val(loc, a);
                    }
                    self.walk(&pr.body, ts, pay, &mut l2);
                }
            }
        }
    }
}

// ---- the queue path: libs/pd abstractions -----------------------------------------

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
fn lib_template(src: &str, n: &Node) -> Result<Tmpl, String> {
    lib_template_opts(src, n, false)
}

/// Cycle 54: `zero_default` = pd2hv's reading of a `\$k` that has neither a creation arg nor an
/// `@hv_arg` default: "0" (`PdParser.__resolve_object_args`, quotes [A1]); the abstraction then
/// takes as many args as its highest `\$k` (the MIDI input objects, which declare no `@hv_arg`).
fn lib_template_opts(src: &str, n: &Node, zero_default: bool) -> Result<Tmpl, String> {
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
        for t in &recs {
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
    if n.args.len() > nargs {
        return Err(cerr(
            n,
            &format!(
                "{}: `{}` takes at most {} creation arg(s) in hvcc's libs/pd/{}.pd",
                QUEUE_ARGS_REFUSAL, n.name, nargs, n.name
            ),
        ));
    }
    let mut vals: Vec<Arg> = vec![Arg::Num(0.0); nargs];
    for (k, v) in &defaults {
        vals[k - 1] = v.clone();
    }
    for (i, a) in n.args.iter().enumerate() {
        match a {
            Arg::Num(x) if x.is_finite() => vals[i] = a.clone(),
            _ => {
                let why = format!(
                    "{}: creation arg {} of `{}` is not a finite number",
                    QUEUE_ARGS_REFUSAL,
                    i + 1,
                    n.name
                );
                return Err(cerr(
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
                ));
            }
        }
    }
    let resolve = |toks: &[String]| -> Result<Vec<Arg>, String> {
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
                TObj::Outlet(j)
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
        _ => return None,
    })
}

/// Per node of the expanded graph: (canvas depth of the graph it is in, parse key)
/// — hvcc's receiver priority order is (deeper first, then instantiation order).
type QMeta = HashMap<usize, (u32, Vec<usize>)>;

/// Splice every value object and every queue abstraction into `patch`
/// (expand_values' splice, plus the parse-order metadata).
fn expand_queue(patch: &Patch) -> Result<(Patch, QMeta, SynOrigin), String> {
    let mut p = patch.clone();
    let mut meta: QMeta = HashMap::new();
    for n in &p.nodes {
        let (d, s) = patch.nesting.get(&n.index).cloned().unwrap_or((1, n.index));
        meta.insert(n.index, (d, vec![s]));
    }
    let mut origin: SynOrigin = HashMap::new();
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let mut rounds = 0;
    // Cycle 73 (w1-fm9): the tables a run-time `tabread` may read ([`queue_tabread`]).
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
            if queue_tabread(&p, n, &tdefs) {
                return Some((n.clone(), true));
            }
            let has_input = p.edges.iter().any(|e| e.dst_node == n.index);
            if n.name == "bng" {
                return if has_input && bng_names_empty(n) {
                    Some((n.clone(), has_input))
                } else {
                    None
                };
            }
            // Cycle 67 (w1-fm3, quotes fm3-cycle67 [T1]-[T3]): a fed, unnamed `tgl` = libs/pd tgl.pd, as the
            // static path's expand_values (cycle 47); a named one keeps QUEUE_HOST_REFUSAL (B26).
            // Cycle 68 (w1-fm4, Rule F): so is an UNFED unnamed tgl -- tgl.pd has no loadbang, so with nothing into
            // its inlet hvcc's graph never outputs (inert); e.g. chronos.pd's tgl behind an unconnected inlet.
            if n.name == "tgl" {
                return tgl_names_empty(n).then(|| (n.clone(), has_input));
            }
            if is_value_obj(n) || queue_lib(&n.name).is_some() || midi_lib(&n.name).is_some() {
                Some((n.clone(), has_input))
            } else {
                None
            }
        });
        let (x, has_input) = match pick {
            Some(v) => v,
            None => return Ok((p, meta, origin)),
        };
        rounds += 1;
        if rounds > 10_000 {
            return Err(cerr(&x, QUEUE_SIZE_REFUSAL));
        }
        let t = match (queue_lib(&x.name), midi_lib(&x.name)) {
            (Some(src), _) => lib_template(src, &x)?,
            // Cycle 54: a MIDI input object = its libs/pd text, `\$k` defaulting to 0.
            (None, Some(src)) => lib_template_opts(src, &x, true)?,
            // Cycle 68 (w1-fm4, Rule F): an unfed unnamed tgl gets the same tgl.pd template (the template does not
            // depend on the input; the gate in `expansion` is the static path's).
            (None, None) => {
                expansion(&x, has_input || x.name == "tgl")?.expect("value objects expand")
            }
        };
        let org = origin
            .get(&x.index)
            .cloned()
            .unwrap_or((x.index, x.name.clone()));
        let (xd, xk) = meta.get(&x.index).cloned().unwrap_or((1, vec![x.index]));
        let n_in = t.n_ports(true);
        let n_out = t.n_ports(false);
        for e in &p.edges {
            if e.src_node == x.index && e.dst_node == x.index {
                return Err(cerr(
                    &x,
                    &format!(
                        "is connected to its own inlet (outlet {} -> inlet {}): hvcc fails at \
                         generation on a control self-connection, so it is not supported",
                        e.src_outlet, e.dst_inlet
                    ),
                ));
            }
            if e.dst_node == x.index && e.dst_inlet >= n_in {
                return Err(cerr(&x, &format!("has no inlet {} in hvcc", e.dst_inlet)));
            }
            if e.src_node == x.index && e.src_outlet >= n_out {
                return Err(cerr(&x, &format!("has no outlet {} in hvcc", e.src_outlet)));
            }
        }
        let mut map: HashMap<usize, usize> = HashMap::new();
        let mut inlet_obj: HashMap<usize, usize> = HashMap::new();
        let mut outlet_obj: HashMap<usize, usize> = HashMap::new();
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
                    index: next,
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: args.clone(),
                    body: Vec::new(),
                },
                TObj::ObjBody(name, toks) => Node {
                    index: next,
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: toks.iter().map(|t| Arg::Sym(t.clone())).collect(),
                    body: toks.clone(),
                },
                TObj::Msg(body) => Node {
                    index: next,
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
        let outer_out = |j: usize| -> Vec<(usize, usize)> {
            p.edges
                .iter()
                .filter(|e| e.src_node == x.index && e.src_outlet == j)
                .map(|e| (e.dst_node, e.dst_inlet))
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
                if let Some(ti) = inlet_obj.get(&e.dst_inlet) {
                    for (a, _ao, b, bi) in &t.conns {
                        if a == ti {
                            for (d, di) in resolve(*b, *bi) {
                                edges.push(Edge {
                                    src_node: e.src_node,
                                    src_outlet: e.src_outlet,
                                    dst_node: d,
                                    dst_inlet: di,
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
                        src_node: sa,
                        src_outlet: *ao,
                        dst_node: d,
                        dst_inlet: di,
                    });
                }
            }
        }
        p.edges = edges;
        p.nodes.retain(|n| n.index != x.index);
    }
}

// ---- the queue path: the evaluator ----------------------------------------------

struct QSim<'a> {
    p: &'a Patch,
    pos: HashMap<usize, usize>,
    out: HashMap<(usize, usize), Vec<(usize, usize)>>,
    send_name: HashMap<usize, String>,
    /// Cycle 55: the extern MIDI output sends: node -> (hvcc hash, float count).
    host_send: HashMap<usize, (u32, u32)>,
    /// Cycle 58: the extern PARAMETER sends: node -> hvcc hash (1..=4 floats or a bang).
    param_send: HashMap<usize, u32>,
    bus: HashMap<String, Vec<usize>>,
    stateful: HashSet<usize>,
    origin: SynOrigin,
    cells: Vec<f32>,
    cell_of: HashMap<usize, u32>,
    /// Cycle 54: `__pack`'s element cells, per (node, element).
    pack_cells: HashMap<(usize, usize), u32>,
    delays: Vec<QDelay>,
    delay_of: HashMap<usize, u32>,
    targets: Vec<QTarget>,
    tkey: HashMap<(u32, Vec<QShape>), u32>,
    todo: Vec<u32>,
    nloc: u32,
    nstmt: usize,
    /// Cycle 59 (B67): message-driven `sig~` node -> its value cell; frequency-driven `osc~` -> its
    /// increment cell.
    sig_cell: HashMap<usize, u32>,
    osc_cell: HashMap<usize, u32>,
    /// Cycle 63 (B54): user `random` box -> its build-seeded initial state ([`random_seed_map`]).
    rand_init: HashMap<usize, u32>,
    /// Cycle 63: the cells holding a `__random` state as bits.
    rand_cells: Vec<u32>,
    /// Cycle 63 (B70): queue-driven `line~` -> its first state cell; `bp~` -> (first coefficient cell, its
    /// q clamped as the loadbang chain's `[max 0.001]`, quotes [B1]).
    line_cell: HashMap<usize, u32>,
    bp_cell: HashMap<usize, (u32, f32)>,
    /// Cycle 67 (w1-fm3, Rule C): queue-lowered `snapshot~` -> its armed cell.
    snap_cell: HashMap<usize, u32>,
    /// Cycle 68 (w1-fm4, Rule D): queue-driven `lop~` / `hip~` -> its first cell (gain, b, fc).
    lop_cell: HashMap<usize, u32>,
    /// Cycle 68 (w1-fm4, Rule E): an `osc~` whose phase the queue sets -> its first cell (bits, flag).
    phase_cell: HashMap<usize, u32>,
    /// Cycle 69 (w1-fm5): a queue-driven `vcf~` q -> its first cell (qv, invq, amp, the stored q).
    vcf_cell: HashMap<usize, u32>,
    /// Cycle 73 (w1-fm9): every control table of the patch ([`table_defs`]) by name, and the ones a run-time
    /// `__tabread` reads (name -> index into `tables`, the plan's read-only [`QueuePlan::tables`]).
    tab_defs: HashMap<String, Vec<f32>>,
    tab_idx: HashMap<String, u32>,
    tables: Vec<Vec<f32>>,
    /// Cycle 74 (w1-fm10, B77 (b)): the statement bound of this pass (MAX_QUEUE_FLAT_STMTS for both passes; the
    /// shared program's own bound is checked by [`share_plan`]).
    stmt_max: usize,
    /// Cycle 74 (w1-fm10): pass 2 (MEMO mode): each (node, inlet, message) send is generated once, as a proc.
    memo: Option<QMemo>,
}

/// Cycle 74 (w1-fm10, B77 (b)): one atom of a send's EXACT key: a bang, a symbol, a constant float's bits, or a run-time
/// float as the index of its first occurrence among the message's run-time floats (a proc parameter).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum QKAtom {
    B,
    S(String),
    K(u32),
    P(u32),
}

/// Cycle 74 (w1-fm10): pass 2's memo -- exact key (node, inlet, atoms) -> proc, the procs, and which are being built.
#[derive(Default)]
struct QMemo {
    keys: HashMap<(usize, usize, Vec<QKAtom>), u32>,
    procs: Vec<QProc>,
    busy: Vec<bool>,
}

/// Cycle 73 (w1-fm9, B-OP5 step 9): a `set` (a symbol on `__tabread` inlet 1, quotes fm9-cycle73 [C3] [C4]) on the
/// run-time queue: the read-only table lowering does not re-target a table at run time.
pub const QUEUE_TABSET_REFUSAL: &str = "a `set` naming another table into `tabread` on the run-time control \
     queue (it re-targets the table at run time) is not lowered (cycle 73 lowers `tabread` of its own read-only \
     table only)";

const SYMBOL_HASH_NOTE: &str = "symbol";

impl<'a> QSim<'a> {
    fn node(&self, i: usize) -> Result<&'a Node, String> {
        self.pos
            .get(&i)
            .map(|k| &self.p.nodes[*k])
            .ok_or_else(|| format!("control: edge endpoint node {} not found", i))
    }

    fn push(&mut self, out: &mut Vec<QStmt>, s: QStmt) -> Result<(), String> {
        self.nstmt += 1;
        if self.nstmt > self.stmt_max {
            return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
        }
        out.push(s);
        Ok(())
    }

    fn let_(&mut self, out: &mut Vec<QStmt>, e: QE) -> Result<QV, String> {
        let l = self.nloc;
        self.nloc += 1;
        self.push(out, QStmt::Let(l, e))?;
        Ok(QV::L(l))
    }

    fn cell(&mut self, node: usize, init: f32) -> u32 {
        if let Some(c) = self.cell_of.get(&node) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.push(init);
        self.cell_of.insert(node, c);
        c
    }

    fn bin(
        &mut self,
        n: &Node,
        out: &mut Vec<QStmt>,
        op: BinOp,
        a: QV,
        b: QV,
    ) -> Result<QV, String> {
        if let (QV::K(x), QV::K(y)) = (&a, &b) {
            return binop_eval(op, *x, *y).map(QV::K).map_err(|e| cerr(n, &e));
        }
        if !rt_binop_ok(op) {
            return Err(cerr(n, QUEUE_BINOP_REFUSAL));
        }
        self.let_(out, QE::Bin(op, a, b))
    }

    /// Cycle 63 (B70): libs/pd/bp~.pd's coefficient chain (quotes fire1-cycle63 [B1]) on a run-time fc, in
    /// hvcc's message order and f32 ops (the same formulas slice0's `bp_coeffs_ir` folds at init; `pow 2`
    /// is the queue's run-time `pow`, hvcc's `powf` call [B1]):
    ///   omega = (fc * 6.28319f) / sr;  c2 = cosf(omega) * 2;  onemr = fminf(omega / qq, 1);
    ///   r = onemr * -1 + 1;  a2 = ((r > 0 ? powf(r, 2) : 0) * -1) * -1;  a1 = (r * c2) * -1;
    ///   b0 = (onemr * 2) * (onemr + r * omega).
    // `6.28319` is hvcc's literal (bp~.pd's `[* 6.28319]`), not TAU.
    #[allow(clippy::approx_constant)]
    fn bp_chain(
        &mut self,
        n: &Node,
        out: &mut Vec<QStmt>,
        fc: QV,
        qq: f32,
    ) -> Result<(QV, QV, QV), String> {
        let fcx = self.bin(n, out, BinOp::Mul, fc, QV::K(6.28319f64 as f32))?;
        let sr = self.let_(out, QE::Sr)?;
        let omega = self.bin(n, out, BinOp::Div, fcx, sr)?;
        let c = self.let_(out, QE::Un(UnOp::Cos, omega.clone()))?;
        let c2 = self.bin(n, out, BinOp::Mul, c, QV::K(2.0))?;
        let odiv = self.bin(n, out, BinOp::Div, omega.clone(), QV::K(qq))?;
        let onemr = self.bin(n, out, BinOp::Min, odiv, QV::K(1.0))?;
        let rneg = self.bin(n, out, BinOp::Mul, onemr.clone(), QV::K(-1.0))?;
        let r = self.bin(n, out, BinOp::Add, rneg, QV::K(1.0))?;
        let pw = self.bin(n, out, BinOp::Pow, r.clone(), QV::K(2.0))?;
        let coef2 = self.bin(n, out, BinOp::Mul, pw, QV::K(-1.0))?;
        let a2 = self.bin(n, out, BinOp::Mul, coef2, QV::K(-1.0))?;
        let coef1 = self.bin(n, out, BinOp::Mul, r.clone(), c2)?;
        let a1 = self.bin(n, out, BinOp::Mul, coef1, QV::K(-1.0))?;
        let rw = self.bin(n, out, BinOp::Mul, r, omega)?;
        let s = self.bin(n, out, BinOp::Add, onemr.clone(), rw)?;
        let g2 = self.bin(n, out, BinOp::Mul, onemr, QV::K(2.0))?;
        let b0 = self.bin(n, out, BinOp::Mul, g2, s)?;
        Ok((b0, a1, a2))
    }

    /// Cycle 68 (w1-fm4, Rule D): libs/pd lop~.pd / hip~.pd's cutoff chain (quotes fm4-cycle68 [L1] [L2] [L3], the
    /// queue's cBinop ops [B1]-[B3]) on a run-time fc, in hvcc's f32 order -- the same ops slice0 folds at init for a
    /// constant lop~ / hip~. Returns (gain, b):
    ///   lop~: w = 6.28319 / sr;  k = max(min(fc * w, 1), 0);  (k, k - 1)
    ///   hip~: w = (max(fc, 1) * 6.28319) / sr;  c = max(min(1 - w, 1), 0);  ((c + 1) * 0.5, c * -1)
    // `6.28319` is hvcc's literal (hz2rad's `[msg 6.28319 $1]`, hip~'s `[* 6.28319]`), not TAU.
    #[allow(clippy::approx_constant)]
    fn lop_chain(
        &mut self,
        n: &Node,
        out: &mut Vec<QStmt>,
        fc: QV,
        hip: bool,
    ) -> Result<(QV, QV), String> {
        let two_pi = QV::K(6.28319f64 as f32);
        let sr = self.let_(out, QE::Sr)?;
        if !hip {
            let w = self.bin(n, out, BinOp::Div, two_pi, sr)?;
            let kx = self.bin(n, out, BinOp::Mul, fc, w)?;
            let kmin = self.bin(n, out, BinOp::Min, kx, QV::K(1.0))?;
            let k = self.bin(n, out, BinOp::Max, kmin, QV::K(0.0))?;
            let b = self.bin(n, out, BinOp::Sub, k.clone(), QV::K(1.0))?;
            return Ok((k, b));
        }
        let fce = self.bin(n, out, BinOp::Max, fc, QV::K(1.0))?;
        let wx = self.bin(n, out, BinOp::Mul, fce, two_pi)?;
        let w = self.bin(n, out, BinOp::Div, wx, sr)?;
        let c0 = self.bin(n, out, BinOp::Sub, QV::K(1.0), w)?;
        let cmin = self.bin(n, out, BinOp::Min, c0, QV::K(1.0))?;
        let c = self.bin(n, out, BinOp::Max, cmin, QV::K(0.0))?;
        let c1 = self.bin(n, out, BinOp::Add, c.clone(), QV::K(1.0))?;
        let g = self.bin(n, out, BinOp::Mul, c1, QV::K(0.5))?;
        let b = self.bin(n, out, BinOp::Mul, c, QV::K(-1.0))?;
        Ok((g, b))
    }

    /// Cycle 68 (w1-fm4, Rule E): a message into a queue osc~'s phase inlet ([O4] [O5]): element 0 a float CONSTANT
    /// -> the static fold `phasor_phase_bits` (hvcc's f32 wrap loops, then (u32)(p * 2^32) in double) written as bits
    /// into cell `c`, and the pending flag `c + 1` set; a run-time value keeps QUEUE_OSC_PHASE_REFUSAL (the wrap loops
    /// are not lowered at run time); a bang / symbol is ignored (msg_isFloat false).
    fn phase_msg(
        &mut self,
        n: &Node,
        out: &mut Vec<QStmt>,
        msg: &[QAtom],
        c: u32,
    ) -> Result<(), String> {
        match &msg[0] {
            QAtom::F(QV::K(p)) => {
                let bits =
                    phasor_phase_bits(*p).ok_or_else(|| cerr(n, QUEUE_OSC_PHASE_WRAP_REFUSAL))?;
                self.push(out, QStmt::SetBits { cell: c, bits })?;
                self.push(out, QStmt::Store(c + 1, QV::K(1.0)))
            }
            QAtom::F(QV::L(_)) => Err(cerr(n, QUEUE_OSC_PHASE_REFUSAL)),
            _ => Ok(()),
        }
    }

    fn target(&mut self, delay: u32, msg: &[QAtom]) -> Result<(u32, Vec<QV>), String> {
        let shape: Vec<QShape> = msg
            .iter()
            .map(|a| match a {
                QAtom::Bang => QShape::B,
                QAtom::Sym(s) => QShape::S(s.clone()),
                QAtom::F(_) => QShape::F,
            })
            .collect();
        let pay: Vec<QV> = msg
            .iter()
            .filter_map(|a| match a {
                QAtom::F(v) => Some(v.clone()),
                _ => None,
            })
            .collect();
        let key = (delay, shape.clone());
        if let Some(t) = self.tkey.get(&key) {
            return Ok((*t, pay));
        }
        let t = self.targets.len() as u32;
        if self.targets.len() >= MAX_QUEUE_TARGETS {
            return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
        }
        self.targets.push(QTarget {
            delay: Some(delay),
            npay: pay.len() as u32,
            shape,
            ..QTarget::default()
        });
        self.tkey.insert(key, t);
        self.todo.push(t);
        Ok((t, pay))
    }

    fn emit(
        &mut self,
        src: usize,
        outlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let dsts = match self.out.get(&(src, outlet)) {
            Some(v) => v.clone(),
            None => return Ok(()),
        };
        for (d, di) in dsts {
            self.send(d, di, msg, out, depth + 1)?;
        }
        Ok(())
    }

    fn send(
        &mut self,
        node: usize,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        if self.memo.is_none() {
            return self.send_plain(node, inlet, msg, out, depth);
        }
        // Cycle 74 (w1-fm10, B77 (b)), pass 2: the send's exact key; its run-time floats become the parameters.
        let mut args: Vec<u32> = Vec::new();
        let key: Vec<QKAtom> = msg
            .iter()
            .map(|a| match a {
                QAtom::Bang => QKAtom::B,
                QAtom::Sym(s) => QKAtom::S(s.clone()),
                QAtom::F(QV::K(k)) => QKAtom::K(k.to_bits()),
                QAtom::F(QV::L(l)) => QKAtom::P(match args.iter().position(|x| x == l) {
                    Some(i) => i as u32,
                    None => {
                        args.push(*l);
                        (args.len() - 1) as u32
                    }
                }),
            })
            .collect();
        let key = (node, inlet, key);
        let found = self.memo.as_ref().and_then(|m| m.keys.get(&key).cloned());
        let p = match found {
            Some(p) => {
                if self.memo.as_ref().map(|m| m.busy[p as usize]) == Some(true) {
                    // pass 1 terminated, so a send cannot reach its own key (internal).
                    return Err(cerr(self.node(node)?, QUEUE_SIZE_REFUSAL));
                }
                p
            }
            None => {
                let m = self.memo.as_mut().expect("memo");
                let p = m.procs.len() as u32;
                m.procs.push(QProc::default());
                m.busy.push(true);
                m.keys.insert(key, p);
                let pmsg: Vec<QAtom> = msg
                    .iter()
                    .map(|a| match a {
                        QAtom::F(QV::L(l)) => QAtom::F(QV::L(
                            args.iter().position(|x| x == l).expect("param") as u32,
                        )),
                        a => a.clone(),
                    })
                    .collect();
                let saved = self.nloc;
                self.nloc = args.len() as u32;
                let mut body = Vec::new();
                let r = self.send_plain(node, inlet, &pmsg, &mut body, depth);
                let nl = self.nloc;
                self.nloc = saved;
                r?;
                let m = self.memo.as_mut().expect("memo");
                m.procs[p as usize] = QProc {
                    nparams: args.len() as u32,
                    nlocals: nl,
                    body,
                };
                m.busy[p as usize] = false;
                p
            }
        };
        self.push(
            out,
            QStmt::Call {
                proc: p,
                args: args.into_iter().map(QV::L).collect(),
            },
        )
    }

    fn send_plain(
        &mut self,
        node: usize,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let r = self.send_inner(node, inlet, msg, out, depth);
        match (r, self.origin.get(&node).cloned()) {
            (Err(e), Some((org, on))) => {
                // Only a diagnostic raised BY this synthetic node names the user's object.
                let n = self.node(node)?;
                let own = format!(
                    "control: `{}` (node {}):",
                    if n.name.is_empty() {
                        "(empty)"
                    } else {
                        &n.name
                    },
                    n.index
                );
                if e.starts_with(&own) && !e.contains("(inside `") {
                    Err(format!("{} (inside `{}`, node {})", e, on, org))
                } else {
                    Err(e)
                }
            }
            (r, _) => r,
        }
    }

    fn send_inner(
        &mut self,
        node: usize,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let n = self.node(node)?;
        if depth > MAX_DEPTH {
            return Err(cerr(n, QUEUE_SIZE_REFUSAL));
        }
        if msg.is_empty() {
            return Err(cerr(n, "an empty message (internal)"));
        }
        if n.kind == NodeKind::Placeholder {
            if n.name != "msg" {
                return Err(cerr(n, QUEUE_OBJ_REFUSAL));
            }
            let sp = split_msg(n)?;
            if !sp.remote.is_empty() {
                return Err(cerr(n, QUEUE_REMOTE_REFUSAL));
            }
            if sp.local.is_empty() {
                return Err(cerr(n, "an empty message box is not supported"));
            }
            for part in sp.local {
                let body = parse_msg_tokens(n, &part, true)?;
                let mut m = Vec::with_capacity(body.len());
                for a in body {
                    match a {
                        BoxAtom::Lit(MAtom::F(v)) => m.push(QAtom::F(QV::K(v))),
                        BoxAtom::Lit(MAtom::Bang) => m.push(QAtom::Bang),
                        BoxAtom::Lit(MAtom::Stop) => m.push(QAtom::Sym("stop".into())),
                        BoxAtom::Lit(MAtom::Sym(s)) => m.push(QAtom::Sym(s)),
                        BoxAtom::Dollar(k) => match msg.get(k - 1) {
                            Some(x) => m.push(x.clone()),
                            None => {
                                return Err(cerr(
                                    n,
                                    &format!(
                                    "`${}` beyond the incoming {}-atom message (hv_assert in hvcc)",
                                    k,
                                    msg.len()
                                ),
                                ))
                            }
                        },
                    }
                }
                if m.is_empty() {
                    return Err(cerr(n, "an empty message box is not supported"));
                }
                self.emit(node, 0, &m, out, depth)?;
            }
            return Ok(());
        }
        let nm = n.name.as_str();
        let first_f = match &msg[0] {
            QAtom::F(v) => Some(v.clone()),
            _ => None,
        };
        let num = |i: usize| n.args.get(i).and_then(|a| a.as_num()).unwrap_or(0.0);
        if nm == HV_VAR || float_obj_value(n).is_some() {
            if inlet > 1 {
                return Err(cerr(n, &format!("`__var` has no inlet {}", inlet)));
            }
            // Cycle 65 ([D3]): a number class's extra args are dropped, as pd2hv does.
            let init = if nm == HV_VAR {
                c_float_literal(num(0))
            } else {
                float_obj_value(n).expect("number")
            };
            let c = self.cell(node, init);
            match (&msg[0], inlet) {
                (QAtom::Sym(_), _) => return Err(cerr(n, QUEUE_VALUE_REFUSAL)),
                (QAtom::Bang, 0) => {
                    let v = self.let_(out, QE::Load(c))?;
                    return self.emit(node, 0, &[QAtom::F(v)], out, depth);
                }
                (QAtom::F(v), 0) => {
                    self.push(out, QStmt::Store(c, v.clone()))?;
                    return self.emit(node, 0, msg, out, depth);
                }
                (QAtom::F(v), 1) => return self.push(out, QStmt::Store(c, v.clone())),
                _ => return Ok(()),
            }
        }
        if nm.starts_with(HV_SWITCH) {
            if inlet != 0 {
                return Err(cerr(n, "`__switchcase` has one inlet"));
            }
            return self.switchcase(n, msg, out, depth);
        }
        if nm == HV_SLICE {
            if inlet != 0 {
                return Err(cerr(n, "only inlet 0 of `__slice` is supported"));
            }
            let i = num(0) as i64;
            let len = num(1) as i64;
            let ne = msg.len() as i64;
            if i < ne {
                let mut x = ne - i;
                if len > 0 {
                    x = x.min(len);
                }
                let part = msg[i as usize..(i + x) as usize].to_vec();
                return self.emit(node, 0, &part, out, depth);
            }
            return self.emit(node, 1, &[QAtom::Bang], out, depth);
        }
        if nm == HV_CAST_B || is_bang_obj(n) {
            if inlet != 0 {
                return Err(cerr(n, "`__cast_b` has one inlet"));
            }
            return self.emit(node, 0, &[QAtom::Bang], out, depth);
        }
        if nm == HV_UNUSED_INLET {
            return Ok(());
        }
        if nm == HV_IF {
            let c = self.cell(node, if num(0) != 0.0 { 1.0 } else { 0.0 });
            return match inlet {
                0 => {
                    let k = self.let_(out, QE::Load(c))?;
                    let mut a = Vec::new();
                    let mut b = Vec::new();
                    self.emit(node, 1, msg, &mut a, depth)?;
                    self.emit(node, 0, msg, &mut b, depth)?;
                    self.push(out, QStmt::If(QCond::NonZero(k), a, b))
                }
                1 => {
                    if let Some(v) = first_f {
                        let nz = self.bin(n, out, BinOp::Neq, v, QV::K(0.0))?;
                        self.push(out, QStmt::Store(c, nz))?;
                    }
                    Ok(())
                }
                _ => Err(cerr(n, &format!("`__if` has no inlet {}", inlet))),
            };
        }
        if nm == "@hv __delay" {
            return self.delay(n, inlet, msg, out);
        }
        if nm == "@hv system" {
            match &msg[0] {
                QAtom::Sym(s) if s == "samplerate" => {
                    let v = self.let_(out, QE::Sr)?;
                    return self.emit(node, 0, &[QAtom::F(v)], out, depth);
                }
                QAtom::Sym(s) if s == "currentTime" => {
                    let v = self.let_(out, QE::Now)?;
                    return self.emit(node, 0, &[QAtom::F(v)], out, depth);
                }
                QAtom::Sym(s)
                    if matches!(
                        s.as_str(),
                        "numInputChannels" | "numOutputChannels" | "table"
                    ) =>
                {
                    return Err(cerr(n, QUEUE_OBJ_REFUSAL));
                }
                _ => return Ok(()), // cSystem_onMessage: `else return;`
            }
        }
        // Cycle 54: libs/pd/int.pd's `__floor` / `__ceil` (HvControlUnop.c:42-43) on a run-time
        // float; a bang / symbol: cUnop_onMessage acts on floats only.
        if nm == HV_FLOOR || nm == HV_CEIL {
            let v = match &first_f {
                Some(v) => v.clone(),
                None => return Ok(()),
            };
            let r = match v {
                QV::K(x) => QV::K(if nm == HV_FLOOR { x.floor() } else { x.ceil() }),
                l => self.let_(
                    out,
                    if nm == HV_FLOOR {
                        QE::Floor(l)
                    } else {
                        QE::Ceil(l)
                    },
                )?,
            };
            return self.emit(node, 0, &[QAtom::F(r)], out, depth);
        }
        // Cycle 54: `__pack` (cPack_onMessage, HvControlPack.c:39-67) with run-time floats: one
        // state cell per element (init = the creation values); inlet 0 stores elements
        // min(N, len)-1 .. 0 that are floats (a bang is skipped) and sends every element; inlet j > 0
        // stores a float at j. A symbol (hvcc stores a hash) is refused.
        if nm == HV_PACK {
            let width = n.args.len();
            if inlet >= width {
                return Err(cerr(n, &format!("`pack` has no inlet {}", inlet)));
            }
            let cells: Vec<u32> = (0..width)
                .map(|i| {
                    if let Some(c) = self.pack_cells.get(&(node, i)) {
                        return *c;
                    }
                    let c = self.cells.len() as u32;
                    self.cells.push(c_float_literal(num(i)));
                    self.pack_cells.insert((node, i), c);
                    c
                })
                .collect();
            if inlet == 0 {
                for i in (0..width.min(msg.len())).rev() {
                    match &msg[i] {
                        QAtom::F(v) => self.push(out, QStmt::Store(cells[i], v.clone()))?,
                        QAtom::Sym(_) => return Err(cerr(n, QUEUE_VALUE_REFUSAL)),
                        QAtom::Bang => {}
                    }
                }
                let mut m = Vec::with_capacity(width);
                for c in &cells {
                    let v = self.let_(out, QE::Load(*c))?;
                    m.push(QAtom::F(v));
                }
                return self.emit(node, 0, &m, out, depth);
            }
            return match &msg[0] {
                QAtom::F(v) => self.push(out, QStmt::Store(cells[inlet], v.clone())),
                QAtom::Sym(_) => Err(cerr(n, QUEUE_VALUE_REFUSAL)),
                QAtom::Bang => Ok(()),
            };
        }
        // Cycle 63 (B54): `__random` (cRandom_onMessage, quotes fire1-cycle63 [R4]) with its build-seeded
        // state in a cell (as bits). Without the build's seed for its box the queue refuses it exactly as
        // before (QUEUE_OBJ_REFUSAL, B26).
        if nm == HV_RANDOM {
            let org = self.origin.get(&node).map(|o| o.0).unwrap_or(node);
            let init = match self.rand_init.get(&org) {
                Some(s) => *s,
                None => return Err(cerr(n, QUEUE_OBJ_REFUSAL)),
            };
            let c = match self.cell_of.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cell(node, f32::from_bits(init));
                    self.rand_cells.push(c);
                    c
                }
            };
            return match inlet {
                0 => {
                    let v = self.let_(out, QE::Rand(c))?;
                    self.emit(node, 0, &[QAtom::F(v)], out, depth)
                }
                1 => match &msg[0] {
                    QAtom::F(QV::K(f)) => {
                        let s =
                            random_seed_of(*f).ok_or_else(|| cerr(n, RANDOM_SEED_RANGE_REFUSAL))?;
                        self.push(out, QStmt::SetBits { cell: c, bits: s })
                    }
                    QAtom::F(QV::L(_)) => Err(cerr(n, QUEUE_VALUE_REFUSAL)),
                    _ => Ok(()), // msg_isFloat false: ignored
                },
                _ => Err(cerr(n, &format!("`__random` has no inlet {}", inlet))),
            };
        }
        // Cycle 73 (w1-fm9, B-OP5 step 9, quotes fm9-cycle73 [C3] [C4]): libs/pd/tabread.pd on the run-time queue,
        // for a READ-ONLY table (no `tabwrite` in the patch, [`queue_tabread`]). `__tablen` (tabread.pd's `symbol $1`
        // -> `table $1 length` -> system) outputs `(float) hTable_getLength` of the creation-arg table; `__tabread`
        // inlet 0: a float f >= 0 with (hv_uint32_t) f < size outputs buffer[f], anything else nothing; inlet 1
        // (`set`): its own table is a no-op, another table (a run-time re-target) is refused ([S1]-[S4]).
        if nm == HV_TABLEN || nm == HV_TABREAD {
            let t = match n.args.first() {
                Some(Arg::Sym(s)) => s.clone(),
                _ => return Err(cerr(n, "a table primitive without a table name (internal)")),
            };
            let data = match self.tab_defs.get(&t) {
                Some(d) => d.clone(),
                None => return Err(cerr(n, "tabread's table is not declared (internal)")),
            };
            let len = data.len() as u32;
            if nm == HV_TABLEN {
                return self.emit(node, 0, &[QAtom::F(QV::K(len as f32))], out, depth);
            }
            return match inlet {
                0 => {
                    let f = match &msg[0] {
                        QAtom::F(v) => v.clone(),
                        _ => return Ok(()), // msg_isFloat false: nothing
                    };
                    if let QV::K(x) = f {
                        // a compile-time index: cTabread folded exactly
                        if x >= 0.0 && x < len as f32 {
                            let v = data[x as u32 as usize];
                            return self.emit(node, 0, &[QAtom::F(QV::K(v))], out, depth);
                        }
                        return Ok(());
                    }
                    let ti = match self.tab_idx.get(&t) {
                        Some(i) => *i,
                        None => {
                            let i = self.tables.len() as u32;
                            self.tables.push(data);
                            self.tab_idx.insert(t.clone(), i);
                            i
                        }
                    };
                    let mut a = Vec::new();
                    let v = self.let_(&mut a, QE::TabRead(ti, f.clone()))?;
                    self.emit(node, 0, &[QAtom::F(v)], &mut a, depth)?;
                    self.push(out, QStmt::If(QCond::TabIn(f, len), a, Vec::new()))
                }
                // inlet 1 (quotes [C4] [S1]-[S4]): msg_isHashLike false (a float / bang) is ignored; `set NAME` of
                // the tabread's OWN creation-arg table re-targets it to the same HvTable (a no-op, e.g.
                // FascinationMachine's quantizer2 at its loadbang); any other name changes the table at run time.
                1 => match &msg[0] {
                    QAtom::Sym(s) if *s == t => Ok(()),
                    QAtom::Sym(_) => Err(cerr(n, QUEUE_TABSET_REFUSAL)),
                    _ => Ok(()),
                },
                _ => Err(cerr(n, &format!("`__tabread` has no inlet {}", inlet))),
            };
        }
        if is_hv_prim(n) {
            return Err(cerr(n, QUEUE_OBJ_REFUSAL));
        }
        // Cycle 63 (B70): a message into a queue-driven `line~` (sLine_onMessage ignores the inlet, quotes
        // fire1-cycle63 [L1] [L4]): `<v> <ms>` a ramp, `<v>` (or a float and a non-float) a jump, `stop`.
        if let Some(c) = self.line_cell.get(&node).cloned() {
            if inlet > 1 {
                return Err(cerr(n, &format!("line~ has no inlet {}", inlet)));
            }
            return match (&msg[0], msg.get(1)) {
                (QAtom::F(v), Some(QAtom::F(ms))) => self.push(
                    out,
                    QStmt::LineSet {
                        cell: c,
                        v: v.clone(),
                        ms: Some(ms.clone()),
                    },
                ),
                (QAtom::F(v), _) => self.push(
                    out,
                    QStmt::LineSet {
                        cell: c,
                        v: v.clone(),
                        ms: None,
                    },
                ),
                (QAtom::Sym(s), _) if s == "stop" => self.push(out, QStmt::LineStop(c)),
                _ => Ok(()), // a bang / another symbol: neither branch of sLine_onMessage
            };
        }
        // Cycle 63 (B70): a message into a queue-driven `bp~`'s centre-frequency inlet: libs/pd/bp~.pd's
        // `[f $1]` (stores a float, outputs it; a bang outputs the stored value) then the coefficient chain
        // ([B1]) with the creation q and the loadbang's sample rate, in hvcc's f32 order; the three biquad
        // coefficients land in their cells ([B3]: HV_SIMD_NONE computes nothing else).
        if let Some((c, qq)) = self.bp_cell.get(&node).cloned() {
            if inlet != 1 {
                return Err(cerr(
                    n,
                    &format!("bp~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let fcell = c + 3;
            let f = match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(fcell, v.clone()))?;
                    v.clone()
                }
                QAtom::Bang => self.let_(out, QE::Load(fcell))?,
                QAtom::Sym(_) => return Err(cerr(n, QUEUE_VALUE_REFUSAL)),
            };
            let (b0, a1, a2) = self.bp_chain(n, out, f, qq)?;
            self.push(out, QStmt::Store(c + 2, a2))?;
            self.push(out, QStmt::Store(c + 1, a1))?;
            return self.push(out, QStmt::Store(c, b0));
        }
        // Cycle 68 (w1-fm4, Rule D): a message into a queue-driven `lop~` / `hip~`'s cutoff inlet: the abstraction's
        // `[f $1]` (a float stores and continues, a bang continues with the stored fc), then its coefficient chain
        // (quotes fm4-cycle68 [L1] [L2]) in hvcc's f32 order; the gain (lop~ k / hip~ g) and the rpole coefficient
        // land in their cells (the __var~f values [V1] the filter reads every sample [R2]).
        if let Some(c) = self.lop_cell.get(&node).cloned() {
            if inlet != 1 {
                return Err(cerr(
                    n,
                    &format!("{} inlet {} is not driven by the queue", n.name, inlet),
                ));
            }
            let fcell = c + 2;
            let f = match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(fcell, v.clone()))?;
                    v.clone()
                }
                QAtom::Bang => self.let_(out, QE::Load(fcell))?,
                QAtom::Sym(_) => return Err(cerr(n, QUEUE_VALUE_REFUSAL)),
            };
            let (gain, b) = self.lop_chain(n, out, f, n.name == "hip~")?;
            // [t a a]: outlet 1 first (lop~: b via `- 1` -> sig~; hip~: g via `+ 1` -> `* 0.5`), then outlet 0.
            if n.name == "hip~" {
                self.push(out, QStmt::Store(c, gain))?;
                return self.push(out, QStmt::Store(c + 1, b));
            }
            self.push(out, QStmt::Store(c + 1, b))?;
            return self.push(out, QStmt::Store(c, gain));
        }
        // Cycle 69 (w1-fm5): a message into a queue-driven `vcf~`'s q inlet 2 (quotes fm5-cycle69 [V1]): its `[f $1]`
        // (a float stores and continues, a bang continues with the stored q, a symbol is refused), then `[moses
        // 1e-05]` and the invq / ampcorrect chains in hvcc's f32 order (`vcf_q_values`, here as queue ops); the
        // three values land in their cells (the __var~f values [V11] the signal reads every sample).
        if let Some(c) = self.vcf_cell.get(&node).cloned() {
            if inlet != 2 {
                return Err(cerr(
                    n,
                    &format!("vcf~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let q = match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(c + 3, v.clone()))?;
                    v.clone()
                }
                QAtom::Bang => self.let_(out, QE::Load(c + 3))?,
                QAtom::Sym(_) => return Err(cerr(n, QUEUE_VALUE_REFUSAL)),
            };
            if let QV::K(k) = q {
                let v = vcf_q_values(k);
                for (j, x) in v.iter().enumerate() {
                    self.push(out, QStmt::Store(c + j as u32, QV::K(*x)))?;
                }
                return Ok(());
            }
            let ge = self.bin(n, out, BinOp::Gte, q.clone(), QV::K(c_float_literal(1e-05)))?;
            let mut hi = Vec::new();
            let invq = self.bin(n, &mut hi, BinOp::Div, QV::K(1.0), q.clone())?;
            let s = self.bin(n, &mut hi, BinOp::Add, q.clone(), QV::K(2.0))?;
            let d = self.bin(n, &mut hi, BinOp::Div, QV::K(2.0), s)?;
            let amp = self.bin(n, &mut hi, BinOp::Sub, QV::K(2.0), d)?;
            self.push(&mut hi, QStmt::Store(c, q))?;
            self.push(&mut hi, QStmt::Store(c + 1, invq))?;
            self.push(&mut hi, QStmt::Store(c + 2, amp))?;
            let lo_v = vcf_q_values(0.0);
            let mut lo = Vec::new();
            for (j, x) in lo_v.iter().enumerate() {
                self.push(&mut lo, QStmt::Store(c + j as u32, QV::K(*x)))?;
            }
            return self.push(out, QStmt::If(QCond::NonZero(ge), hi, lo));
        }
        // Cycle 68 (w1-fm4, Rule E (a)): a message into a signal-frequency osc~'s phase inlet (sPhasor_onMessage
        // inlet 1, [O4]); its frequency inlet carries only signals, so nothing else reaches it here.
        if !self.osc_cell.contains_key(&node) {
            if let Some(c) = self.phase_cell.get(&node).cloned() {
                if inlet != 1 {
                    return Err(cerr(
                        n,
                        &format!("osc~ inlet {} is not driven by the queue", inlet),
                    ));
                }
                return self.phase_msg(n, out, msg, c);
            }
        }
        // Cycle 59 (B67): a message into a message-driven `sig~` (incl. pd2hv's inserted binop var):
        // sVarf_onMessage [S1] HV_SIMD_NONE `v = msg_getFloat(m, 0)` iff element 0 is a float (a bang /
        // symbol is ignored). Into the frequency inlet of an `osc~`: sPhasor_k_onMessage [S4] inlet 0,
        // floats only, the increment from the run-time sr [S3].
        if let Some(c) = self.sig_cell.get(&node).cloned() {
            if inlet != 0 {
                return Err(cerr(n, &format!("sig~ has no control inlet {}", inlet)));
            }
            return match first_f {
                Some(v) => self.push(out, QStmt::Store(c, v)),
                None => Ok(()),
            };
        }
        // Cycle 67 (w1-fm3, Rule C): sSample_onMessage [S2]: ANY message arms a queue-lowered snapshot~.
        if let Some(c) = self.snap_cell.get(&node).cloned() {
            return self.push(out, QStmt::Store(c, QV::K(1.0)));
        }
        if let Some(c) = self.osc_cell.get(&node).cloned() {
            if inlet != 0 {
                // Cycle 68 (w1-fm4, Rule E (b)): sPhasor_k_onMessage inlet 1 ([O5]) on a k-rate osc~ with phase cells.
                if inlet == 1 {
                    if let Some(pc) = self.phase_cell.get(&node).cloned() {
                        return self.phase_msg(n, out, msg, pc);
                    }
                }
                return Err(cerr(n, QUEUE_OSC_PHASE_REFUSAL));
            }
            return match first_f {
                Some(f) => self.push(out, QStmt::SetInc { cell: c, f }),
                None => Ok(()),
            };
        }
        if n.kind == NodeKind::Object {
            if let Some(op) = binop_of(nm) {
                return self.binop(n, op, inlet, msg, out, depth);
            }
            if let Some(op) = unop_of(nm) {
                if inlet != 0 {
                    return Err(cerr(
                        n,
                        &format!("a control unop has one inlet in hvcc (no inlet {})", inlet),
                    ));
                }
                let f0 = match &first_f {
                    Some(v) => v.clone(),
                    None => return Ok(()),
                };
                // A constant: folded at compile time exactly as before (unop_eval, its refusals).
                // Cycle 60 (B69): a run-time value is evaluated on the queue ([U1] [L5] [L6], rt_unop).
                let f0k = match &f0 {
                    QV::K(v) => Some(*v),
                    QV::L(_) => None,
                };
                let kk = if op == UnOp::Exp {
                    match msg.get(1) {
                        Some(QAtom::F(v)) => v.clone(),
                        _ => QV::K(exp_clamp()),
                    }
                } else {
                    QV::K(0.0)
                };
                if let (Some(v), QV::K(kc)) = (f0k, &kk) {
                    let x = if op == UnOp::Exp {
                        binop_eval(BinOp::Min, v, *kc).map_err(|e| cerr(n, &e))?
                    } else {
                        v
                    };
                    let r = unop_eval(op, x).map_err(|e| cerr(n, &e))?;
                    return self.emit(node, 0, &[QAtom::F(QV::K(r))], out, depth);
                }
                let x = if op == UnOp::Exp {
                    self.bin(n, out, BinOp::Min, f0, kk)?
                } else {
                    f0
                };
                let r = self.let_(out, QE::Un(op, x))?;
                return self.emit(node, 0, &[QAtom::F(r)], out, depth);
            }
        }
        match nm {
            "t" | "trigger" => {
                let casts = trigger_casts(n)?;
                for k in (0..casts.len()).rev() {
                    match casts[k] {
                        Cast::A => self.emit(node, k, msg, out, depth)?,
                        Cast::B => self.emit(node, k, &[QAtom::Bang], out, depth)?,
                        // Cycle 72: trigger_casts never yields `s` (the queue keeps its refusal).
                        Cast::S => return Err(cerr(n, TRIGGER_S_REFUSAL)),
                        Cast::F => {
                            if let Some(v) = &first_f {
                                self.emit(node, k, &[QAtom::F(v.clone())], out, depth)?;
                            }
                        }
                    }
                }
                Ok(())
            }
            "print" => {
                if inlet != 0 {
                    return Err(cerr(n, &format!("print has no inlet {}", inlet)));
                }
                let label = print_label(n)?;
                self.push(
                    out,
                    QStmt::Print {
                        label,
                        atoms: msg.to_vec(),
                    },
                )
            }
            "s" | "send" => {
                // Cycle 55: an extern MIDI output send calls the host's hook FIRST, then the
                // in-patch receivers of its name (ControlSend.get_C_impl, quotes [G1]).
                if let Some((hash, k)) = self.host_send.get(&node).cloned() {
                    let fl: Option<Vec<QV>> = msg
                        .iter()
                        .map(|a| match a {
                            QAtom::F(v) => Some(v.clone()),
                            _ => None,
                        })
                        .collect();
                    match fl {
                        Some(f) if f.len() == k as usize => {
                            self.push(out, QStmt::HostSend { hash, atoms: f })?
                        }
                        _ => return Err(cerr(n, HOST_SEND_SHAPE_REFUSAL)),
                    }
                }
                // Cycle 58 (B60 step 3): an extern PARAMETER send calls the hook first too ([G2]),
                // with 1..=4 floats (n floats) or a bang (n = 0, docs/STATE-ABI.md "Host output").
                if let Some(hash) = self.param_send.get(&node).cloned() {
                    let fl: Option<Vec<QV>> = msg
                        .iter()
                        .map(|a| match a {
                            QAtom::F(v) => Some(v.clone()),
                            _ => None,
                        })
                        .collect();
                    match (fl, msg) {
                        (Some(f), _) if (1..=HOST_MAX_FLOATS as usize).contains(&f.len()) => {
                            self.push(out, QStmt::HostSend { hash, atoms: f })?
                        }
                        (_, [QAtom::Bang]) => self.push(
                            out,
                            QStmt::HostSend {
                                hash,
                                atoms: Vec::new(),
                            },
                        )?,
                        _ => return Err(cerr(n, PARAM_SEND_SHAPE_REFUSAL)),
                    }
                }
                let rs = self
                    .send_name
                    .get(&node)
                    .and_then(|nm| self.bus.get(nm))
                    .cloned()
                    .unwrap_or_default();
                for r in rs {
                    self.emit(r, 0, msg, out, depth)?;
                }
                Ok(())
            }
            _ => Err(cerr(n, QUEUE_OBJ_REFUSAL)),
        }
    }

    /// `cBinop_onMessage` / `cBinop_k_onMessage` (HvControlBinop.c), the model's
    /// `Runtime.binop`.
    fn binop(
        &mut self,
        n: &Node,
        op: BinOp,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let node = n.index;
        let k0 = binop_arg(n, op)?;
        let f0 = match &msg[0] {
            QAtom::F(v) => v.clone(),
            _ => return Ok(()),
        };
        let second = match msg.get(1) {
            Some(QAtom::F(v)) => Some(v.clone()),
            _ => None,
        };
        if self.stateful.contains(&node) {
            let c = self.cell(node, k0);
            match inlet {
                0 => {
                    if let Some(v) = second {
                        self.push(out, QStmt::Store(c, v))?;
                    }
                    let k = self.let_(out, QE::Load(c))?;
                    let r = self.bin(n, out, op, f0, k)?;
                    self.emit(node, 0, &[QAtom::F(r)], out, depth)
                }
                1 => self.push(out, QStmt::Store(c, f0)),
                _ => Err(cerr(n, &format!("a control binop has no inlet {}", inlet))),
            }
        } else {
            if inlet != 0 {
                return Ok(());
            }
            let k = second.unwrap_or(QV::K(k0));
            let r = self.bin(n, out, op, f0, k)?;
            self.emit(node, 0, &[QAtom::F(r)], out, depth)
        }
    }

    /// The generated `cSwitchcase_*_onMessage` (ControlSwitchcase.get_C_impl).
    fn switchcase(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let route = n.name.ends_with(" route");
        let hsym = hv_hash_str(SYMBOL_HASH_NOTE);
        match &msg[0] {
            QAtom::F(QV::L(_)) => {
                // msgIndex = 1 iff element 0 hashes to "symbol": a float whose bits are
                // that hash (8.0519e-35) at run time.
                let v = match &msg[0] {
                    QAtom::F(v) => v.clone(),
                    _ => unreachable!(),
                };
                let mut a = Vec::new();
                if msg.len() > 1 {
                    self.switch_at(n, msg, 1, route, &mut a, depth)?;
                } // len 1: hvcc reads past the message (UB): nothing is sent
                let mut b = Vec::new();
                self.switch_at(n, msg, 0, route, &mut b, depth)?;
                self.push(out, QStmt::If(QCond::BitsEq(v, hsym), a, b))
            }
            first => {
                let h0 = match first {
                    QAtom::Bang => 0xFFFF_FFFF,
                    QAtom::Sym(s) => hv_hash_str(s),
                    QAtom::F(QV::K(v)) => v.to_bits(),
                    QAtom::F(QV::L(_)) => unreachable!(),
                };
                let idx = if h0 == hsym { 1 } else { 0 };
                if idx >= msg.len() {
                    return Err(cerr(
                        n,
                        "a lone `symbol` atom into `sel` / `route` / `swap`: hvcc reads element 1 of a 1-element message (msg_getHash past the end, undefined)",
                    ));
                }
                self.switch_at(n, msg, idx, route, out, depth)
            }
        }
    }

    fn switch_at(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        idx: usize,
        route: bool,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let node = n.index;
        if route
            && idx == 0
            && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "float")
            && msg.len() == 1
            && matches!(msg[0], QAtom::F(_))
        {
            let w = vec![QAtom::Sym("float".to_string()), msg[0].clone()];
            return self.emit(node, 0, &w, out, depth);
        }
        let k = n.args.len();
        let hashes: Vec<u32> = n
            .args
            .iter()
            .map(|a| case_hash(n, a))
            .collect::<Result<_, _>>()?;
        match &msg[idx] {
            QAtom::F(QV::L(l)) => {
                // run time: the first case whose hash equals the float's bits
                let v = QV::L(*l);
                let mut chain: Vec<QStmt> = Vec::new();
                self.emit(node, k, msg, &mut chain, depth)?;
                for i in (0..k).rev() {
                    let mut a = Vec::new();
                    self.emit(node, i, msg, &mut a, depth)?;
                    chain = vec![QStmt::If(QCond::BitsEq(v.clone(), hashes[i]), a, chain)];
                    self.nstmt += 1;
                }
                for s in chain {
                    self.push(out, s)?;
                }
                Ok(())
            }
            a => {
                let h = match a {
                    QAtom::Bang => 0xFFFF_FFFF,
                    QAtom::Sym(s) => hv_hash_str(s),
                    QAtom::F(QV::K(v)) => v.to_bits(),
                    QAtom::F(QV::L(_)) => unreachable!(),
                };
                for (i, hc) in hashes.iter().enumerate() {
                    if *hc == h {
                        return self.emit(node, i, msg, out, depth);
                    }
                }
                self.emit(node, k, msg, out, depth)
            }
        }
    }

    /// `cDelay_onMessage` (HvControlDelay.c:25-83).
    fn delay(
        &mut self,
        n: &Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), String> {
        let d = match self.delay_of.get(&n.index) {
            Some(d) => *d,
            None => return Err(cerr(n, "unknown __delay (internal)")),
        };
        match inlet {
            0 => match &msg[0] {
                QAtom::Sym(s) if s == "flush" => {
                    self.delays[d as usize].flushed = true;
                    self.push(out, QStmt::Flush(d))
                }
                QAtom::Sym(s) if s == "clear" => self.push(out, QStmt::Clear(d)),
                _ => {
                    let (t, pay) = self.target(d, msg)?;
                    self.push(
                        out,
                        QStmt::Sched {
                            delay: d,
                            target: t,
                            pay,
                        },
                    )
                }
            },
            1 => match &msg[0] {
                QAtom::F(v) => {
                    if let QV::K(ms) = v {
                        if !ms.is_finite() || (ms.max(0.0) as f64) * 192.0 >= 4294967296.0 {
                            return Err(cerr(n, QUEUE_PERIOD_REFUSAL));
                        }
                    }
                    self.push(
                        out,
                        QStmt::SetMs {
                            delay: d,
                            ms: v.clone(),
                        },
                    )
                }
                _ => Ok(()),
            },
            2 => match &msg[0] {
                QAtom::F(v) => {
                    if let QV::K(x) = v {
                        if !(x.is_nan() || (x.max(0.0) as f64) < 4294967296.0) {
                            return Err(cerr(n, QUEUE_PERIOD_REFUSAL));
                        }
                    }
                    self.push(
                        out,
                        QStmt::SetSamples {
                            delay: d,
                            v: v.clone(),
                        },
                    )
                }
                _ => Ok(()),
            },
            _ => Err(cerr(n, &format!("`__delay` has no inlet {}", inlet))),
        }
    }
}

/// Upper bound of pending messages per delay through `body` (sound: a Clear /
/// Flush empties, a Sched adds one, an If takes the larger arm).
fn pend_walk(
    p: &[QTarget],
    body: &[QStmt],
    st: &mut Vec<u32>,
    hi: &mut Vec<u32>,
    depth: usize,
) -> Result<(), ()> {
    if depth > 32 {
        return Err(());
    }
    for s in body {
        match s {
            QStmt::Sched { delay, .. } => {
                let d = *delay as usize;
                st[d] += 1;
                hi[d] = hi[d].max(st[d]);
                if st[d] > 64 {
                    return Err(());
                }
            }
            QStmt::Clear(d) => st[*d as usize] = 0,
            QStmt::Flush(d) => {
                for _ in 0..HV_DELAY_SLOTS {
                    for t in p.iter().filter(|t| t.delay == Some(*d)) {
                        pend_walk(p, &t.body, st, hi, depth + 1)?;
                    }
                }
                st[*d as usize] = 0;
            }
            QStmt::If(_, a, b) => {
                let mut sa = st.clone();
                let mut sb = st.clone();
                pend_walk(p, a, &mut sa, hi, depth)?;
                pend_walk(p, b, &mut sb, hi, depth)?;
                for i in 0..st.len() {
                    st[i] = sa[i].max(sb[i]);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// ---- cycle 48 (w2-ctlstrict, B48): a timing bound for a metro-fed delay -------
//
// DESIGN-control-runtime §14a. The counting proof above has no notion of time: a
// `pipe 2` behind a `metro 5` gains one pending message per tick in the abstraction
// and is refused although it never holds more than one. `timing_bound` proves a
// bound for ONE delay X from the period of the ONE delay M that feeds it:
//  (1) X is scheduled only by the loadbang body (target 0) and by M's own dispatch
//      bodies, and X's ms / samples are never written (its delay is
//      `hv_millisecondsToSamples(init_ms)` = trunc(max(0, x) * sr / 1000), constant);
//  (2) M is scheduled only by target 0 and by its own bodies (it re-arms itself) and
//      its samples are written only at the top level of target 0, last with a value
//      `v` for which the linear lower bounds below give v >= 1 and v >= alpha * sr
//      (metro.pd: `max 1` of `period * (samplerate / 1000)`), so after init every
//      re-arm uses the same Dm = (hv_uint32_t) v >= max(1, floor(alpha * sr)) and M's
//      dispatches s_1 < s_2 < ... are exactly Dm apart (s_1 is whatever target 0
//      scheduled, at most one: M's own bound is 1);
//  (3) no `flush` reaches X or M (no out-of-schedule dispatch).
// A message of X is pending at ts tau only if it was sent at some s in [tau - Dx, tau]
// (sent at s, due at s + Dx; a due one still queued on a tie counts). That window
// holds at most floor(Dx / Dm) + 1 of M's dispatches, and Dx / Dm < 2 x' / alpha for
// EVERY sr > 0 (x' = x / 1000: if alpha sr >= 1, Dx / Dm <= (x' / alpha) u / floor(u)
// with u = alpha sr, and u / floor(u) < 2; else Dm >= 1 and Dx <= x' sr < x' / alpha).
// So pending(X) <= c0 + c * (max(0, ceil(2 x' / alpha) - 1) + 1), c0 / c = the most
// `Sched(X)` on one path of target 0 / of one M body (`if` = the larger arm). f32
// rounding of the period computation is covered by a 1e-5 relative margin.

/// The most `Sched` on delay `x` along one path of `body` (no flush recursion).
fn sched_count(body: &[QStmt], x: u32) -> u32 {
    let mut n = 0u32;
    for s in body {
        match s {
            QStmt::Sched { delay, .. } if *delay == x => n += 1,
            QStmt::If(_, a, b) => n += sched_count(a, x).max(sched_count(b, x)),
            _ => {}
        }
    }
    n
}

/// Every statement of `body`, If arms included, with whether it is at top level.
fn walk_stmts<'a>(body: &'a [QStmt], top: bool, out: &mut Vec<(&'a QStmt, bool)>) {
    for s in body {
        out.push((s, top));
        if let QStmt::If(_, a, b) = s {
            walk_stmts(a, false, out);
            walk_stmts(b, false, out);
        }
    }
}

/// Linear lower bounds `a * sr + b` (each one holds) of every local and cell, by
/// a forward pass over the TOP level of `body` (cells start at `cells`; a cell stored
/// inside an `if` arm, or a value not linear in sr, has no bound). Returns the bounds
/// of `v` at the LAST top-level `SetSamples` on delay `m`.
///
/// A value is EXACT (an f32 computed from constants and init-time cells: `Exact`) or
/// only BOUNDED below (`Lin`); `Exact(c) * x` (c >= 0) and `x / Exact(c)` (c > 0)
/// scale x's bounds, `max(x, y)` keeps the bounds of both, `Sr` is `Lin[(1, 0)]`.
fn set_samples_lb(body: &[QStmt], cells: &[f32], m: u32) -> Option<Vec<(f64, f64)>> {
    #[derive(Clone)]
    enum V {
        Exact(f32),
        Lin(Vec<(f64, f64)>),
    }
    let lin = |v: &V| match v {
        V::Exact(c) => vec![(0.0, *c as f64)],
        V::Lin(l) => l.clone(),
    };
    let scale = |v: &V, c: f64| V::Lin(lin(v).iter().map(|(a, b)| (a * c, b * c)).collect());
    let mut loc: HashMap<u32, Option<V>> = HashMap::new();
    let mut cell: Vec<Option<V>> = cells.iter().map(|c| Some(V::Exact(*c))).collect();
    let mut nested = Vec::new();
    for s in body {
        if let QStmt::If(_, a, b) = s {
            walk_stmts(a, false, &mut nested);
            walk_stmts(b, false, &mut nested);
        }
    }
    for (s, _) in &nested {
        if let QStmt::Store(c, _) = s {
            if let Some(slot) = cell.get_mut(*c as usize) {
                *slot = None;
            }
        }
    }
    let val = |v: &QV, loc: &HashMap<u32, Option<V>>| -> Option<V> {
        match v {
            QV::K(k) => Some(V::Exact(*k)),
            QV::L(l) => loc.get(l).cloned().flatten(),
        }
    };
    let mut last: Option<Option<V>> = None;
    for s in body {
        match s {
            QStmt::Let(l, e) => {
                let v = match e {
                    QE::Sr => Some(V::Lin(vec![(1.0, 0.0)])),
                    QE::Load(c) => cell.get(*c as usize).cloned().flatten(),
                    QE::Bin(op, f, k) => match (op, val(f, &loc), val(k, &loc)) {
                        (op, Some(V::Exact(f)), Some(V::Exact(k))) => {
                            Some(V::Exact(rt_binop(*op, f, k)))
                        }
                        (BinOp::Max, Some(a), Some(b)) => {
                            let mut v = lin(&a);
                            v.extend(lin(&b));
                            Some(V::Lin(v))
                        }
                        (BinOp::Max, Some(a), None) | (BinOp::Max, None, Some(a)) => {
                            Some(V::Lin(lin(&a)))
                        }
                        (BinOp::Mul, Some(V::Exact(c)), Some(x))
                        | (BinOp::Mul, Some(x), Some(V::Exact(c)))
                            if c >= 0.0 =>
                        {
                            Some(scale(&x, c as f64))
                        }
                        (BinOp::Div, Some(x), Some(V::Exact(c))) if c > 0.0 => {
                            Some(scale(&x, 1.0 / c as f64))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                loc.insert(*l, v);
            }
            QStmt::Store(c, v) => {
                let v = val(v, &loc);
                if let Some(slot) = cell.get_mut(*c as usize) {
                    if slot.is_some() {
                        *slot = v;
                    }
                }
            }
            QStmt::SetSamples { delay, v } if *delay == m => last = Some(val(v, &loc)),
            _ => {}
        }
    }
    last.flatten().map(|v| lin(&v))
}

/// The timing bound on the pending messages of delay `x` (see above), if it holds.
/// Cycle 75 (w1-fm11): c0 / c are Rule P's path-sensitive counts (never larger than sched_count's).
fn timing_bound(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
) -> Option<u32> {
    let xd = x as u32;
    // (1) the one feeding delay M.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            feeders.insert(t.delay?);
        }
    }
    if feeders.len() != 1 {
        return None;
    }
    let m = *feeders.iter().next()?;
    if m == xd {
        return None;
    }
    let mut m_samples_writes = 0;
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, top) in all {
            match s {
                QStmt::Sched { delay, .. } if (*delay == xd || *delay == m) => {
                    if !(ti == 0 || own_m) {
                        return None;
                    }
                }
                QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. } if *delay == xd => {
                    return None
                }
                QStmt::SetMs { delay, .. } if *delay == m => return None,
                QStmt::SetSamples { delay, .. } if *delay == m => {
                    if ti != 0 || !top {
                        return None;
                    }
                    m_samples_writes += 1;
                }
                // (3) no flush reaches X or M.
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return None;
                }
                _ => {}
            }
        }
    }
    if m_samples_writes == 0 {
        return None;
    }
    // (2) Dm >= max(1, floor(alpha * sr)).
    let lbs = set_samples_lb(&targets[0].body, cells, m)?;
    let one = lbs.iter().any(|(a, b)| *a == 0.0 && *b >= 1.0);
    let alpha = lbs
        .iter()
        .filter(|(a, b)| *a > 0.0 && *b >= 0.0)
        .map(|(a, _)| *a)
        .fold(0.0f64, f64::max)
        * (1.0 - 1e-5);
    if !one || alpha.is_nan() || alpha <= 0.0 {
        return None;
    }
    let xms = delays.get(x)?.init_ms;
    if !xms.is_finite() {
        return None;
    }
    let xp = (xms.max(0.0) as f64) / 1000.0 * (1.0 + 1e-6);
    let window = ((2.0 * xp / alpha).ceil() - 1.0).max(0.0) + 1.0;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs) as f64;
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0) as f64;
    let b = c0 + c * window;
    if b <= HV_DELAY_SLOTS as f64 {
        Some(b as u32)
    } else {
        None
    }
}

/// Does `body` (or a body it flushes) schedule on or flush delay `d`?
fn touches_delay(p: &[QTarget], body: &[QStmt], d: u32, depth: usize) -> bool {
    if depth > 32 {
        return true;
    }
    body.iter().any(|s| match s {
        QStmt::Sched { delay, .. } => *delay == d,
        QStmt::Flush(e) => {
            *e == d
                || p.iter()
                    .filter(|t| t.delay == Some(*e))
                    .any(|t| touches_delay(p, &t.body, d, depth + 1))
        }
        QStmt::If(_, a, b) => touches_delay(p, a, d, depth) || touches_delay(p, b, d, depth),
        _ => false,
    })
}

// ---- cycle 75 (w1-fm11, B77 (a) + B82): exclusive gate pairs and a relational timing bound -----------------------
//
// docs/DESIGN-control-runtime.md section 40, harness/evidence/fm11-cycle75/design.txt. Two additions to the pending
// proof, consulted only where the count fixed point fails (pend_walk is unchanged):
//  Rule P: `sched_count_ps` counts the `Sched`s on one path with facts about EXCLUSIVE `__if` gate pairs (two cells
//          never both nonzero, proven from their stores), so a tree of complementary spigot pairs counts one path
//          instead of the sum of its arms (FascinationMachine II: 32 -> 1).
//  Rule R: `timing_bound_rel` bounds a delay X fed by one self-rearming delay M whose delays are both run-time values,
//          from the relation Dx <= Dm proven at the end of every body that writes them (II: pipe = tempo / 8 vs the
//          metro period tempo, both from one host value).

/// A gate cell's truth as a symbolic predicate of one local (or a constant).
#[derive(Clone, Copy, PartialEq, Debug)]
enum GTruth {
    Const(bool),
    /// `x != 0.0f` of local x.
    Nz(u32),
    /// `x == 0.0f` of local x.
    Z(u32),
}

/// The lets of a flat body (every `Let`, If arms included; locals are defined once per target).
fn body_lets(body: &[QStmt], m: &mut HashMap<u32, QE>) {
    for s in body {
        match s {
            QStmt::Let(l, e) => {
                m.insert(*l, e.clone());
            }
            QStmt::If(_, a, b) => {
                body_lets(a, m);
                body_lets(b, m);
            }
            _ => {}
        }
    }
}

/// Is `v` the constant zero (0.0 or -0.0)?
fn qv_is_zero(v: &QV) -> bool {
    matches!(v, QV::K(k) if *k == 0.0)
}

/// The truth of `v != 0.0f` (what `__if` tests) as a [`GTruth`]: `Neq(y, 0)` / `Eq(y, 0)` give exactly 1.0f / 0.0f
/// (rt_binop: C `!=` / `==`), so `(y != 0) != 0` is `y != 0` and `(y == 0) != 0` is `y == 0`.
fn gate_truth(v: &QV, lets: &HashMap<u32, QE>) -> GTruth {
    match v {
        QV::K(k) => GTruth::Const(*k != 0.0),
        QV::L(l) => match lets.get(l) {
            Some(QE::Bin(BinOp::Neq, QV::L(y), z)) if qv_is_zero(z) => gate_truth(&QV::L(*y), lets),
            Some(QE::Bin(BinOp::Eq, QV::L(y), z)) if qv_is_zero(z) => {
                match gate_truth(&QV::L(*y), lets) {
                    GTruth::Const(b) => GTruth::Const(!b),
                    GTruth::Nz(x) => GTruth::Z(x),
                    GTruth::Z(x) => GTruth::Nz(x),
                }
            }
            _ => GTruth::Nz(*l),
        },
    }
}

/// Can `a != 0` and `b != 0` both hold?
fn gate_exclusive(a: GTruth, b: GTruth) -> bool {
    match (a, b) {
        (GTruth::Const(false), _) | (_, GTruth::Const(false)) => true,
        (GTruth::Z(x), GTruth::Nz(y)) | (GTruth::Nz(x), GTruth::Z(y)) => x == y,
        _ => false,
    }
}

/// The cells written by something other than a `Store` (and so never a gate cell).
fn non_store_cells(body: &[QStmt], out: &mut HashSet<u32>) {
    for s in body {
        match s {
            QStmt::Let(_, QE::Rand(c)) => {
                out.insert(*c);
            }
            QStmt::SetBits { cell, .. } | QStmt::SetInc { cell, .. } => {
                out.insert(*cell);
            }
            QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                for i in 0..4 {
                    out.insert(cell + i);
                }
            }
            QStmt::If(_, a, b) => {
                non_store_cells(a, out);
                non_store_cells(b, out);
            }
            _ => {}
        }
    }
}

/// Rule P: the EXCLUSIVE pairs among `gates` (the `__if` cells), as a partner list per cell. (a, b) is exclusive iff
/// the init values are not both nonzero and, in every statement list of every body, each `Store` into a or b is one
/// half of an adjacent couple Store(a, va) / Store(b, vb) (any order; only `Let`s between, none loading a or b) whose
/// values are never both nonzero. Then no statement outside a couple sees both nonzero.
fn exclusive_pairs(
    targets: &[QTarget],
    cells: &[f32],
    gates: &HashSet<u32>,
) -> HashMap<u32, Vec<u32>> {
    let mut bad: HashSet<u32> = HashSet::new();
    for t in targets {
        non_store_cells(&t.body, &mut bad);
    }
    // Candidates: the next Store across only Lets.
    fn cands(b: &[QStmt], out: &mut HashSet<(u32, u32)>) {
        for (i, s) in b.iter().enumerate() {
            if let QStmt::Store(a, _) = s {
                let mut j = i + 1;
                while j < b.len() && matches!(b[j], QStmt::Let(..)) {
                    j += 1;
                }
                if let Some(QStmt::Store(c, _)) = b.get(j) {
                    if c != a {
                        out.insert(((*a).min(*c), (*a).max(*c)));
                    }
                }
            }
            if let QStmt::If(_, x, y) = s {
                cands(x, out);
                cands(y, out);
            }
        }
    }
    let mut cand = HashSet::new();
    for t in targets {
        cands(&t.body, &mut cand);
    }
    // Check one candidate over one statement list (recursively).
    fn ok_list(b: &[QStmt], a: u32, c: u32, lets: &HashMap<u32, QE>) -> bool {
        let mut i = 0;
        while i < b.len() {
            match &b[i] {
                QStmt::Store(x, vx) if *x == a || *x == c => {
                    let other = if *x == a { c } else { a };
                    let mut j = i + 1;
                    while j < b.len() {
                        match &b[j] {
                            QStmt::Let(_, QE::Load(y)) if *y == a || *y == c => return false,
                            QStmt::Let(..) => j += 1,
                            _ => break,
                        }
                    }
                    match b.get(j) {
                        Some(QStmt::Store(y, vy)) if *y == other => {
                            if !gate_exclusive(gate_truth(vx, lets), gate_truth(vy, lets)) {
                                return false;
                            }
                            i = j + 1;
                            continue;
                        }
                        _ => return false,
                    }
                }
                QStmt::If(_, x, y) if !ok_list(x, a, c, lets) || !ok_list(y, a, c, lets) => {
                    return false
                }
                _ => {}
            }
            i += 1;
        }
        true
    }
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut m = HashMap::new();
        body_lets(&t.body, &mut m);
        lets_of.push(m);
    }
    let mut out: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut cv: Vec<(u32, u32)> = cand.into_iter().collect();
    cv.sort_unstable();
    for (a, c) in cv {
        if !gates.contains(&a) || !gates.contains(&c) || bad.contains(&a) || bad.contains(&c) {
            continue;
        }
        let (ia, ic) = match (cells.get(a as usize), cells.get(c as usize)) {
            (Some(x), Some(y)) => (*x, *y),
            _ => continue,
        };
        if ia != 0.0 && ic != 0.0 {
            continue;
        }
        if targets
            .iter()
            .zip(&lets_of)
            .all(|(t, l)| ok_list(&t.body, a, c, l))
        {
            out.entry(a).or_default().push(c);
            out.entry(c).or_default().push(a);
        }
    }
    out
}

/// Facts of [`sched_count_ps`]: cell truths that hold now, local = cell associations (the cell unchanged since the
/// local loaded it), local truths.
#[derive(Clone, Default, PartialEq)]
struct GFacts {
    cell: HashMap<u32, bool>,
    assoc: HashMap<u32, u32>,
    ltruth: HashMap<u32, bool>,
}

impl GFacts {
    fn forget(&mut self, c: u32) {
        self.cell.remove(&c);
        self.assoc.retain(|_, x| *x != c);
    }
    fn meet(a: &GFacts, b: &GFacts) -> GFacts {
        let keep = |x: &HashMap<u32, bool>, y: &HashMap<u32, bool>| {
            x.iter()
                .filter(|(k, v)| y.get(k) == Some(v))
                .map(|(k, v)| (*k, *v))
                .collect::<HashMap<u32, bool>>()
        };
        GFacts {
            cell: keep(&a.cell, &b.cell),
            assoc: a
                .assoc
                .iter()
                .filter(|(k, v)| b.assoc.get(k) == Some(v))
                .map(|(k, v)| (*k, *v))
                .collect(),
            ltruth: keep(&a.ltruth, &b.ltruth),
        }
    }
}

/// Rule P: the most states [`sched_count_ps`] keeps apart; more are merged into one (their common facts, the
/// largest count), which is sound and only loses precision.
const PS_MAX_STATES: usize = 512;

/// Rule P: the most `Sched` on delay `x` along one FEASIBLE path of `body` under the exclusive `pairs` (no flush
/// recursion, as [`sched_count`]; never larger than it). The walk carries a SET of (facts, count) states: an `If` on
/// a gate whose truth a state knows sends that state down one arm only, and a state's facts survive the `If` (the
/// arms' states are not met), so two sibling `If`s on an exclusive pair are never both taken on one path. Facts are
/// kept only about pair cells.
fn sched_count_ps(body: &[QStmt], x: u32, pairs: &HashMap<u32, Vec<u32>>) -> u32 {
    type St = Vec<(GFacts, u32)>;
    fn norm(mut v: St) -> St {
        let mut out: St = Vec::new();
        for (f, n) in v.drain(..) {
            match out.iter_mut().find(|(g, _)| *g == f) {
                Some((_, m)) => *m = (*m).max(n),
                None => out.push((f, n)),
            }
        }
        if out.len() > PS_MAX_STATES {
            let mut it = out.into_iter();
            let (mut f, mut n) = it.next().expect("state");
            for (g, m) in it {
                f = GFacts::meet(&f, &g);
                n = n.max(m);
            }
            return vec![(f, n)];
        }
        out
    }
    fn walk(body: &[QStmt], x: u32, pairs: &HashMap<u32, Vec<u32>>, mut sts: St) -> St {
        for s in body {
            match s {
                QStmt::Let(l, QE::Load(c)) if pairs.contains_key(c) => {
                    for (f, _) in sts.iter_mut() {
                        f.assoc.insert(*l, *c);
                        if let Some(t) = f.cell.get(c).copied() {
                            f.ltruth.insert(*l, t);
                        }
                    }
                }
                QStmt::Let(_, QE::Rand(c)) => sts.iter_mut().for_each(|(f, _)| f.forget(*c)),
                QStmt::Store(c, v) if pairs.contains_key(c) => {
                    for (f, _) in sts.iter_mut() {
                        f.forget(*c);
                        if let QV::K(k) = v {
                            f.cell.insert(*c, *k != 0.0);
                        }
                    }
                    sts = norm(sts);
                }
                QStmt::SetBits { cell, .. } | QStmt::SetInc { cell, .. } => {
                    sts.iter_mut().for_each(|(f, _)| f.forget(*cell))
                }
                QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                    for (f, _) in sts.iter_mut() {
                        for i in 0..4 {
                            f.forget(cell + i);
                        }
                    }
                }
                // A flush runs other bodies here: they may store any cell.
                QStmt::Flush(_) => {
                    sts.iter_mut().for_each(|(f, _)| *f = GFacts::default());
                    sts = norm(sts);
                }
                QStmt::Sched { delay, .. } if *delay == x => {
                    sts.iter_mut().for_each(|(_, n)| *n = n.saturating_add(1))
                }
                QStmt::If(c, a, b) => {
                    let mut sa: St = Vec::new();
                    let mut sb: St = Vec::new();
                    for (f, n) in sts.drain(..) {
                        let l = match c {
                            QCond::NonZero(QV::L(l)) => Some(*l),
                            _ => None,
                        };
                        // A local's truth: recorded, or its cell's (unchanged since the load) known now.
                        let known = l.and_then(|l| {
                            f.ltruth
                                .get(&l)
                                .copied()
                                .or_else(|| f.assoc.get(&l).and_then(|c| f.cell.get(c).copied()))
                        });
                        match known {
                            Some(true) => sa.push((f, n)),
                            Some(false) => sb.push((f, n)),
                            None => {
                                let mut fa = f.clone();
                                let mut fb = f;
                                if let Some(l) = l {
                                    if let Some(cc) = fa.assoc.get(&l).copied() {
                                        fa.ltruth.insert(l, true);
                                        fb.ltruth.insert(l, false);
                                        fa.cell.insert(cc, true);
                                        for p in pairs.get(&cc).into_iter().flatten() {
                                            fa.cell.insert(*p, false);
                                        }
                                        fb.cell.insert(cc, false);
                                    }
                                }
                                sa.push((fa, n));
                                sb.push((fb, n));
                            }
                        }
                    }
                    let mut ra = if sa.is_empty() {
                        Vec::new()
                    } else {
                        walk(a, x, pairs, sa)
                    };
                    let rb = if sb.is_empty() {
                        Vec::new()
                    } else {
                        walk(b, x, pairs, sb)
                    };
                    ra.extend(rb);
                    sts = norm(ra);
                }
                _ => {}
            }
        }
        sts
    }
    if pairs.is_empty() {
        return sched_count(body, x);
    }
    walk(body, x, pairs, vec![(GFacts::default(), 0)])
        .into_iter()
        .map(|(_, n)| n)
        .max()
        .unwrap_or(0)
}

/// Rule R's margin: a pipe-to-period scale must be at most `1 - REL_MARGIN` (f32 / f64 rounding of the two delay
/// computations is below 2^-21 relative; design.txt).
const REL_MARGIN: f64 = 1e-5;

/// The base of a delay value: a local or a constant ms.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RBase {
    L(u32),
    K(f32),
}

/// The relation state of Rule R at one point of a body.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RState {
    /// Dx <= Dm holds now.
    Holds,
    /// Neither delay is known relative to the other.
    Unk,
    /// Dx = ms2samples(base * scale) (scale >= 0); Dm unknown.
    PendX(RBase, f64),
    /// Dm = max(1, base * sr / 1000) in samples; Dx unknown.
    PendM(RBase),
    Bad,
}

/// Rule R: the pending bound of delay `x` from a RELATIONAL timing argument (design.txt, DESIGN-control-runtime
/// section 40), if it holds: `(bound, strict)`.
fn timing_bound_rel(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
) -> Option<u32> {
    let xd = x as u32;
    // R1: the one feeding delay M.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            feeders.insert(t.delay?);
        }
    }
    if feeders.len() != 1 {
        return None;
    }
    let m = *feeders.iter().next()?;
    if m == xd || targets.is_empty() {
        return None;
    }
    let mut x_written = false;
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            match s {
                QStmt::Sched { delay, .. }
                    if (*delay == xd || *delay == m) && !(ti == 0 || own_m) =>
                {
                    return None
                }
                QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. }
                    if (*delay == xd || *delay == m) && own_m =>
                {
                    return None
                }
                QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. } if *delay == xd => {
                    x_written = true
                }
                // R2: no flush reaches X or M.
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return None
                }
                _ => {}
            }
        }
    }
    // R1: at most one M message is ever pending.
    if sched_count_ps(&targets[0].body, m, pairs) > 1
        || targets
            .iter()
            .filter(|t| t.delay == Some(m))
            .any(|t| sched_count_ps(&t.body, m, pairs) > 1)
    {
        return None;
    }
    let xms = delays.get(x)?.init_ms;
    let mms = delays.get(m as usize)?.init_ms;
    if !xms.is_finite() || !mms.is_finite() {
        return None;
    }
    // The cells that hold f32(f32(sr) / 1000): every store is Div(Sr, 1000), and target 0 stores it at top level.
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut mm = HashMap::new();
        body_lets(&t.body, &mut mm);
        lets_of.push(mm);
    }
    let is_sr_div = |v: &QV, lets: &HashMap<u32, QE>| -> bool {
        if let QV::L(q) = v {
            if let Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) = lets.get(q) {
                return *k == 1000.0 && matches!(lets.get(r), Some(QE::Sr));
            }
        }
        false
    };
    let mut sr_cell_ok: HashMap<u32, bool> = HashMap::new();
    for (t, lets) in targets.iter().zip(&lets_of) {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Store(c, v) = s {
                let ok = is_sr_div(v, lets);
                let e = sr_cell_ok.entry(*c).or_insert(true);
                *e = *e && ok;
            }
        }
    }
    let sr_t0: HashSet<u32> = targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::Store(c, _) if sr_cell_ok.get(c) == Some(&true) => Some(*c),
            _ => None,
        })
        .collect();
    let mut ratio = 0.0f64;
    for (ti, t) in targets.iter().enumerate() {
        let lets = &lets_of[ti];
        let mut ctx = RelCtx {
            xd,
            m,
            lets,
            cells,
            sr_cell_ok: &sr_cell_ok,
            sr_t0: &sr_t0,
            ext,
            t0: ti == 0,
            stored: HashSet::new(),
            const_loc: HashMap::new(),
            sr_ready: HashSet::new(),
            ratio: &mut ratio,
        };
        let (st0, xk0) = if ti == 0 {
            let s = if xms <= 0.0 {
                RState::Holds
            } else {
                match ctx.cmp_const(xms as f64, mms) {
                    true => RState::Holds,
                    false => RState::Unk,
                }
            };
            (s, Some(xms))
        } else if !x_written {
            (RState::Holds, Some(xms))
        } else {
            (RState::Holds, None)
        };
        let (st, xk) = ctx.walk(&t.body, st0, xk0, true);
        let end = match (st, xk) {
            (RState::Holds, _) => true,
            (_, Some(c)) if c <= 0.0 || c.is_nan() => true,
            (RState::PendM(RBase::K(cm)), Some(cx)) => ctx.cmp_const(cx as f64, cm),
            _ => false,
        };
        if !end {
            return None;
        }
    }
    let strict = ratio <= (1.0 - REL_MARGIN) / 2.0;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs);
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0);
    let b = c0 as u64 + c as u64 * if strict { 1 } else { 2 };
    if b <= HV_DELAY_SLOTS as u64 {
        Some(b as u32)
    } else {
        None
    }
}

/// The walk of Rule R over one body (see [`RState`]).
struct RelCtx<'r> {
    xd: u32,
    m: u32,
    lets: &'r HashMap<u32, QE>,
    cells: &'r [f32],
    sr_cell_ok: &'r HashMap<u32, bool>,
    /// The sr cells target 0 stores at TOP level (valid in every other body: target 0 runs first, to completion).
    sr_t0: &'r HashSet<u32>,
    /// Cells the signal side writes or initialises (their `cells` value is not their value at the loadbang).
    ext: &'r HashSet<u32>,
    t0: bool,
    /// Target 0 only: cells stored so far (a load of any other cell reads its init value).
    stored: HashSet<u32>,
    /// Target 0 only: locals that loaded a not-yet-stored cell (= its init value).
    const_loc: HashMap<u32, f32>,
    /// Target 0 only: the sr cells stored at top level so far.
    sr_ready: HashSet<u32>,
    /// The largest Dx / Dm scale used to establish the relation.
    ratio: &'r mut f64,
}

impl RelCtx<'_> {
    /// cx <= cm * (1 - margin) for constant ms values (cx > 0); records the ratio.
    fn cmp_const(&mut self, cx: f64, cm: f32) -> bool {
        let cm = cm as f64;
        if cm.is_nan() || cm <= 0.0 || !cx.is_finite() || cx > cm * (1.0 - REL_MARGIN) {
            return false;
        }
        *self.ratio = self.ratio.max(cx / cm);
        true
    }

    fn base(&self, v: &QV) -> Option<RBase> {
        match v {
            QV::K(k) if k.is_finite() => Some(RBase::K(*k)),
            QV::K(_) => None,
            QV::L(l) => Some(match self.const_loc.get(l) {
                Some(k) if k.is_finite() => RBase::K(*k),
                Some(_) => return None,
                None => RBase::L(*l),
            }),
        }
    }

    /// X's ms value: (base, scale) or Zero (Dx = 0 whatever sr is).
    fn x_form(&self, v: &QV) -> Option<(RBase, f64)> {
        if let QV::L(l) = v {
            if !self.const_loc.contains_key(l) {
                match self.lets.get(l) {
                    Some(QE::Bin(BinOp::Div, b, QV::K(k))) if *k > 0.0 && k.is_finite() => {
                        return Some((self.base(b)?, 1.0 / *k as f64))
                    }
                    Some(QE::Bin(BinOp::Mul, b, QV::K(k)))
                    | Some(QE::Bin(BinOp::Mul, QV::K(k), b))
                        if *k >= 0.0 && k.is_finite() =>
                    {
                        return Some((self.base(b)?, *k as f64))
                    }
                    _ => {}
                }
            }
        }
        Some((self.base(v)?, 1.0))
    }

    /// Is `v` a local holding f32(f32(sr) / 1000) here?
    fn is_s(&self, v: &QV) -> bool {
        let QV::L(l) = v else { return false };
        match self.lets.get(l) {
            Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) => {
                *k == 1000.0 && matches!(self.lets.get(r), Some(QE::Sr))
            }
            Some(QE::Load(c)) => {
                self.sr_cell_ok.get(c) == Some(&true)
                    && if self.t0 {
                        self.sr_ready.contains(c)
                    } else {
                        // target 0 runs to completion before any other body and stores the cell at top level
                        self.sr_t0.contains(c)
                    }
            }
            _ => false,
        }
    }

    /// M's samples value `max(base * S, 1)` (either operand order): its base.
    fn m_form(&self, v: &QV) -> Option<RBase> {
        let QV::L(l) = v else { return None };
        let p = match self.lets.get(l) {
            Some(QE::Bin(BinOp::Max, p, QV::K(one))) | Some(QE::Bin(BinOp::Max, QV::K(one), p))
                if *one == 1.0 =>
            {
                p
            }
            _ => return None,
        };
        let QV::L(pl) = p else { return None };
        match self.lets.get(pl) {
            Some(QE::Bin(BinOp::Mul, a, b)) => {
                if self.is_s(b) {
                    self.base(a)
                } else if self.is_s(a) {
                    self.base(b)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// An X write of (base, scale) in state `st` with X's known constant ms `xk`.
    fn on_x(&mut self, st: RState, b: RBase, s: f64) -> RState {
        if let RBase::K(k) = b {
            let v = k as f64 * s;
            if v <= 0.0 {
                *self.ratio = self.ratio.max(0.0);
                return RState::Holds;
            }
        }
        match st {
            RState::PendM(mb) if mb == b && s <= 1.0 - REL_MARGIN => {
                *self.ratio = self.ratio.max(s);
                RState::Holds
            }
            RState::PendM(RBase::K(cm)) => match b {
                RBase::K(k) if self.cmp_const(k as f64 * s, cm) => RState::Holds,
                _ => RState::PendX(b, s),
            },
            RState::Bad => RState::Bad,
            _ => RState::PendX(b, s),
        }
    }

    /// An M write of base `b` in state `st`.
    fn on_m(&mut self, st: RState, b: RBase, xk: Option<f32>) -> RState {
        if let Some(cx) = xk {
            if cx <= 0.0 || cx.is_nan() {
                return RState::Holds;
            }
            if let RBase::K(cm) = b {
                if self.cmp_const(cx as f64, cm) {
                    return RState::Holds;
                }
            }
        }
        match st {
            RState::PendX(xb, s) if xb == b && s <= 1.0 - REL_MARGIN => {
                *self.ratio = self.ratio.max(s);
                RState::Holds
            }
            RState::PendX(RBase::K(k), s) => match b {
                RBase::K(cm) if self.cmp_const(k as f64 * s, cm) => RState::Holds,
                _ => RState::PendM(b),
            },
            RState::Bad => RState::Bad,
            _ => RState::PendM(b),
        }
    }

    fn walk(
        &mut self,
        body: &[QStmt],
        mut st: RState,
        mut xk: Option<f32>,
        top: bool,
    ) -> (RState, Option<f32>) {
        for s in body {
            match s {
                QStmt::Let(l, QE::Load(c))
                    if self.t0 && !self.stored.contains(c) && !self.ext.contains(c) =>
                {
                    if let Some(v) = self.cells.get(*c as usize) {
                        self.const_loc.insert(*l, *v);
                    }
                }
                QStmt::Store(c, _) => {
                    self.stored.insert(*c);
                    if self.t0 && top && self.sr_cell_ok.get(c) == Some(&true) {
                        self.sr_ready.insert(*c);
                    }
                }
                QStmt::Let(_, QE::Rand(c)) => {
                    self.stored.insert(*c);
                }
                QStmt::SetBits { cell, .. } | QStmt::SetInc { cell, .. } => {
                    self.stored.insert(*cell);
                }
                QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                    for i in 0..4 {
                        self.stored.insert(cell + i);
                    }
                }
                QStmt::SetMs { delay, ms } if *delay == self.xd => match self.x_form(ms) {
                    Some((b, sc)) => {
                        xk = match b {
                            RBase::K(k) => Some((k as f64 * sc) as f32),
                            RBase::L(_) => None,
                        };
                        st = self.on_x(st, b, sc);
                    }
                    None => st = RState::Bad,
                },
                QStmt::SetSamples { delay, v } if *delay == self.xd => {
                    // Only a constant <= 0 (Dx = 0) is recognised in samples.
                    match v {
                        QV::K(k) if *k <= 0.0 || k.is_nan() => {
                            xk = Some(0.0);
                            st = RState::Holds;
                        }
                        _ => st = RState::Bad,
                    }
                }
                QStmt::SetSamples { delay, v } if *delay == self.m => match self.m_form(v) {
                    Some(b) => st = self.on_m(st, b, xk),
                    None => st = RState::Bad,
                },
                // M's delay in ms has no max(1, .): unrecognised.
                QStmt::SetMs { delay, .. } if *delay == self.m => st = RState::Bad,
                QStmt::Flush(_) => {
                    if st != RState::Holds {
                        st = RState::Bad;
                    }
                    xk = None;
                }
                QStmt::If(_, a, b) => {
                    let saved = (
                        self.stored.clone(),
                        self.const_loc.clone(),
                        self.sr_ready.clone(),
                    );
                    let (sa, xa) = self.walk(a, st, xk, false);
                    let after_a = (self.stored.clone(), self.const_loc.clone());
                    self.stored = saved.0.clone();
                    self.sr_ready = saved.2.clone();
                    let (sb, xb) = self.walk(b, st, xk, false);
                    // A cell stored in either arm is stored after the If; arm-local constants stay in their arm.
                    self.stored.extend(after_a.0);
                    for (k, v) in after_a.1 {
                        self.const_loc.entry(k).or_insert(v);
                    }
                    self.sr_ready = saved.2;
                    st = if sa == sb {
                        sa
                    } else if sa == RState::Holds && sb == RState::Holds {
                        RState::Holds
                    } else {
                        RState::Bad
                    };
                    xk = if xa.map(f32::to_bits) == xb.map(f32::to_bits) {
                        xa
                    } else {
                        None
                    };
                }
                _ => {}
            }
        }
        (st, xk)
    }
}

// ---- cycle 76 (w1-fm12, B77 (a), ESCALATE E1): Rule I -- the pending bound under the DECLARED parameter range ------
//
// docs/DESIGN-control-runtime.md section 41, harness/evidence/fm12-cycle76/design.txt. Cycles 76-78: INTERNAL and default
// OFF (only with PDLANG_ASSUME_PARAM_RANGE=1); since cycle 79 the DEFAULT (see below). Only where the count and the
// cycle-48 / Rule R bounds all refused. An interval analysis whose ONLY bounded non-constant sources are the payloads of host targets of PARAMETER_IN
// receivers with a finite declared [min, max] (the assumption under test: hvcc does not clamp them), then section 14a's
// window bound with X's largest delay and M's smallest period taken from the intervals.

//
// ---- cycle 79 (w1-fm15, E1 answered A, DESIGN-control-runtime section 44): the declared range is a HOST CONTRACT
// (docs/STATE-ABI.md "Host parameter ranges are a host contract") and Rules I / T / T4 run BY DEFAULT. The variable
// survives only as an INTERNAL, measurement-only OPT-OUT: PDLANG_ASSUME_PARAM_RANGE=0 restores the pre-cycle-79
// behaviour (no range assumption). Not a public flag; any other value, or unset, = the default (ON). Emitted code is
// unchanged for every patch that compiled before; the 8 kHz sample-rate floor (QueuePlan::sr_floor, B62) is unchanged.

/// The INTERNAL opt-out of the range contract (measurement only; not a public flag, not part of the ABI).
pub const ASSUME_PARAM_RANGE_ENV: &str = "PDLANG_ASSUME_PARAM_RANGE";

#[cfg(test)]
thread_local! {
    /// Unit tests set the switch per test thread (never through the process environment, which tests share).
    static RANGE_SWITCH_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Does this process assume the declared host-parameter ranges (Rules I / T / T4)? Cycle 79: yes unless the internal
/// opt-out `PDLANG_ASSUME_PARAM_RANGE=0` is set.
pub fn assume_param_range() -> bool {
    #[cfg(test)]
    if let Some(v) = RANGE_SWITCH_TEST.with(|c| c.get()) {
        return v;
    }
    range_switch_from(std::env::var(ASSUME_PARAM_RANGE_ENV).ok().as_deref())
}

/// The switch's value for an environment value (`None` = unset): only `"0"` opts out.
fn range_switch_from(v: Option<&str>) -> bool {
    v != Some("0")
}

/// A set of f32 run-time values: every non-NaN value lies in [lo, hi] (held as f64, but every bound is an f32 value
/// or an infinity; a value may BE an infinity when the bound is infinite); `nan`: the value may be NaN. lo > hi = no
/// non-NaN value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iv {
    pub lo: f64,
    pub hi: f64,
    pub nan: bool,
}

impl Iv {
    pub const TOP: Iv = Iv {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
        nan: true,
    };
    const EMPTY: Iv = Iv {
        lo: f64::INFINITY,
        hi: f64::NEG_INFINITY,
        nan: false,
    };
    pub fn k(v: f32) -> Iv {
        if v.is_nan() {
            Iv {
                nan: true,
                ..Iv::EMPTY
            }
        } else {
            Iv {
                lo: v as f64,
                hi: v as f64,
                nan: false,
            }
        }
    }
    fn range(lo: f64, hi: f64) -> Iv {
        Iv { lo, hi, nan: false }
    }
    fn empty(&self) -> bool {
        self.lo > self.hi
    }
    pub fn join(&self, o: &Iv) -> Iv {
        Iv {
            lo: self.lo.min(o.lo),
            hi: self.hi.max(o.hi),
            nan: self.nan || o.nan,
        }
    }
    fn has(&self, v: f64) -> bool {
        self.lo <= v && v <= self.hi
    }
    /// The corner rule of `f` over the four corners, computed IN f32 (every bound is an f32 value or an infinity, so
    /// the casts are exact): one correctly rounded f32 operation is monotone in each operand on each region where the
    /// exact operation is (round-to-nearest is monotone), so its extremes over the box are the rounded corners --
    /// exactly what rt_binop / hvcc's C compute for those operands. A NaN corner (inf - inf, 0 * inf, inf / inf)
    /// gives TOP.
    fn corners(a: &Iv, b: &Iv, f: &dyn Fn(f32, f32) -> f32) -> Iv {
        let (al, ah, bl, bh) = (a.lo as f32, a.hi as f32, b.lo as f32, b.hi as f32);
        let cs = [f(al, bl), f(al, bh), f(ah, bl), f(ah, bh)];
        if cs.iter().any(|c| c.is_nan()) {
            return Iv::TOP;
        }
        let lo = cs.iter().map(|c| *c as f64).fold(f64::INFINITY, f64::min);
        let hi = cs
            .iter()
            .map(|c| *c as f64)
            .fold(f64::NEG_INFINITY, f64::max);
        Iv {
            lo,
            hi,
            nan: a.nan || b.nan,
        }
    }
    /// rt_binop over intervals (sound: the result covers rt_binop of every pair of covered values).
    pub fn bin(op: BinOp, a: &Iv, b: &Iv) -> Iv {
        match op {
            BinOp::Lt | BinOp::Lte | BinOp::Gt | BinOp::Gte | BinOp::Eq | BinOp::Neq => {
                Iv::range(0.0, 1.0)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Max | BinOp::Min => {
                if a.empty() || b.empty() {
                    // one side has no non-NaN value: NaN (or nothing) for + - * /; max / min return the other side
                    return match op {
                        BinOp::Max | BinOp::Min if a.empty() && !b.empty() => Iv {
                            nan: b.nan || a.nan,
                            ..*b
                        },
                        BinOp::Max | BinOp::Min if b.empty() && !a.empty() => Iv {
                            nan: a.nan || b.nan,
                            ..*a
                        },
                        _ => Iv {
                            nan: a.nan || b.nan,
                            ..Iv::EMPTY
                        },
                    };
                }
                match op {
                    BinOp::Add => {
                        let mut r = Iv::corners(a, b, &|x, y| x + y);
                        r.nan |= (a.hi == f64::INFINITY && b.lo == f64::NEG_INFINITY)
                            || (a.lo == f64::NEG_INFINITY && b.hi == f64::INFINITY);
                        r
                    }
                    BinOp::Sub => {
                        let mut r = Iv::corners(a, b, &|x, y| x - y);
                        r.nan |= (a.hi == f64::INFINITY && b.hi == f64::INFINITY)
                            || (a.lo == f64::NEG_INFINITY && b.lo == f64::NEG_INFINITY);
                        r
                    }
                    BinOp::Mul => {
                        let inf = |v: &Iv| v.lo.is_infinite() || v.hi.is_infinite();
                        let mut r = Iv::corners(a, b, &|x, y| x * y);
                        r.nan |= (a.has(0.0) && inf(b)) || (b.has(0.0) && inf(a));
                        r
                    }
                    BinOp::Div => {
                        // hvcc: `k != 0 ? f / k : 0` -- a divisor that may be 0 (or tiny) is not bounded here
                        if b.has(0.0) {
                            return Iv::TOP;
                        }
                        let inf = |v: &Iv| v.lo.is_infinite() || v.hi.is_infinite();
                        let mut r = Iv::corners(a, b, &|x, y| x / y);
                        r.nan |= inf(a) && inf(b);
                        r
                    }
                    BinOp::Max | BinOp::Min => {
                        let mx = op == BinOp::Max;
                        let f = |x: f64, y: f64| if mx { x.max(y) } else { x.min(y) };
                        let mut r = Iv {
                            lo: f(a.lo, b.lo),
                            hi: f(a.hi, b.hi),
                            nan: a.nan || b.nan,
                        };
                        // fmaxf / fminf: a NaN operand yields the OTHER operand
                        if a.nan {
                            r = r.join(b);
                        }
                        if b.nan {
                            r = r.join(a);
                        }
                        r
                    }
                    _ => Iv::TOP,
                }
            }
            _ => Iv::TOP,
        }
    }
}

/// The intervals Rule I reads: per target, every local's interval (locals are defined once per target).
pub struct RangeFacts {
    pub loc: Vec<HashMap<u32, Iv>>,
}

/// Cells whose `cells` value is not what a load reads (signal-side cells) or that something other than `Store`
/// writes: always TOP.
fn range_wild_cells(targets: &[QTarget], ext: &HashSet<u32>) -> HashSet<u32> {
    let mut w: HashSet<u32> = ext.clone();
    for t in targets {
        non_store_cells(&t.body, &mut w);
    }
    w
}

/// One walk of a flat body for [`range_facts`]. `t0`: Some(cell state) = target 0, flow-sensitive from the exact
/// init values (a store replaces, an `If` joins its arms); None = any other body (a load reads `global`, a store is
/// joined into `stores`). Err(()) = a `Flush` in target 0 (a flushed body would run inside it): the rule gives up.
#[allow(clippy::too_many_arguments)]
fn range_walk(
    body: &[QStmt],
    loc: &mut HashMap<u32, Iv>,
    t0: &mut Option<HashMap<u32, Iv>>,
    global: &HashMap<u32, Iv>,
    wild: &HashSet<u32>,
    pay: &[Iv],
    stores: &mut HashMap<u32, Iv>,
    pays: &mut HashMap<u32, Vec<Iv>>,
    tw: &mut Option<TWalk>,
) -> Result<(), ()> {
    let val = |v: &QV, loc: &HashMap<u32, Iv>| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => loc.get(l).cloned().unwrap_or(Iv::TOP),
        }
    };
    for s in body {
        match s {
            QStmt::Let(l, e) => {
                // Cycle 77 (Rule T, pass 2 only): T2's elapsed-time seed, the exact fold of point operands.
                if let Some(w) = tw.as_mut() {
                    if let Some(v) = w.on_let(*l, e, loc) {
                        loc.insert(*l, v);
                        continue;
                    }
                }
                let v = match e {
                    QE::Load(c) => {
                        if wild.contains(c) {
                            Iv::TOP
                        } else if let Some(st) = t0.as_ref() {
                            st.get(c).cloned().unwrap_or(Iv::TOP)
                        } else {
                            global.get(c).cloned().unwrap_or(Iv::TOP)
                        }
                    }
                    QE::Bin(op, a, b) => Iv::bin(*op, &val(a, loc), &val(b, loc)),
                    QE::Sr | QE::Now => Iv::range(0.0, f64::INFINITY),
                    QE::Pay(j) => pay.get(*j as usize).cloned().unwrap_or(Iv::TOP),
                    QE::Floor(a) => {
                        let a = val(a, loc);
                        Iv {
                            lo: a.lo.floor(),
                            hi: a.hi.floor(),
                            nan: a.nan,
                        }
                    }
                    QE::Ceil(a) => {
                        let a = val(a, loc);
                        Iv {
                            lo: a.lo.ceil(),
                            hi: a.hi.ceil(),
                            nan: a.nan,
                        }
                    }
                    QE::Rand(_) => Iv::range(0.0, 1.0),
                    QE::Un(..) | QE::TabRead(..) => Iv::TOP,
                };
                loc.insert(*l, v);
            }
            QStmt::Store(c, v) => {
                if let Some(w) = tw.as_mut() {
                    w.any.insert(*c);
                    w.all.insert(*c);
                }
                let v = val(v, loc);
                if let Some(st) = t0.as_mut() {
                    st.insert(*c, v);
                } else {
                    let e = stores.entry(*c).or_insert(Iv::EMPTY);
                    *e = e.join(&v);
                }
            }
            QStmt::Sched {
                target, pay: pv, ..
            } => {
                let vs: Vec<Iv> = pv.iter().map(|v| val(v, loc)).collect();
                let e = pays.entry(*target).or_default();
                for (j, v) in vs.iter().enumerate() {
                    if e.len() <= j {
                        e.push(Iv::EMPTY);
                    }
                    e[j] = e[j].join(v);
                }
            }
            QStmt::Flush(_) if t0.is_some() => return Err(()),
            QStmt::If(c, a, b) => {
                // Cycle 77 (Rule T, pass 2 only): an `If` decided for every value of its operand's interval walks only
                // the taken arm; the path facts of the arms are kept apart and met afterwards.
                let dec = match tw.as_ref() {
                    Some(_) => decide_cond(c, loc),
                    None => None,
                };
                let saved = tw.as_ref().map(|w| (w.any.clone(), w.all.clone()));
                let arm = |body: &[QStmt],
                           st: &mut Option<HashMap<u32, Iv>>,
                           loc: &mut HashMap<u32, Iv>,
                           stores: &mut HashMap<u32, Iv>,
                           pays: &mut HashMap<u32, Vec<Iv>>,
                           tw: &mut Option<TWalk>|
                 -> Result<Option<PathSets>, ()> {
                    if let (Some(w), Some((any, all))) = (tw.as_mut(), saved.as_ref()) {
                        w.any = any.clone();
                        w.all = all.clone();
                    }
                    range_walk(body, loc, st, global, wild, pay, stores, pays, tw)?;
                    Ok(tw.as_ref().map(|w| (w.any.clone(), w.all.clone())))
                };
                if let Some(st) = t0.as_ref() {
                    let base = st.clone();
                    let mut sa = Some(base.clone());
                    let mut sb = Some(base);
                    let (mut pa, mut pb) = (None, None);
                    if dec != Some(false) {
                        pa = arm(a, &mut sa, loc, stores, pays, tw)?;
                    }
                    if dec != Some(true) {
                        pb = arm(b, &mut sb, loc, stores, pays, tw)?;
                    }
                    let (sa, sb) = (sa.unwrap_or_default(), sb.unwrap_or_default());
                    let j = match dec {
                        Some(true) => sa,
                        Some(false) => sb,
                        None => {
                            let mut j = sa.clone();
                            for (c, v) in &sb {
                                let e = j.entry(*c).or_insert(*v);
                                *e = e.join(v);
                            }
                            j
                        }
                    };
                    *t0 = Some(j);
                    meet_paths(tw, pa, pb);
                } else {
                    let (mut pa, mut pb) = (None, None);
                    if dec != Some(false) {
                        pa = arm(a, t0, loc, stores, pays, tw)?;
                    }
                    if dec != Some(true) {
                        pb = arm(b, t0, loc, stores, pays, tw)?;
                    }
                    meet_paths(tw, pa, pb);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// ---- cycle 77 (w1-fm13, B77 (a)): Rule T's pass-2 walk -- T2's elapsed-time seeds and the constant arms ----------
//
// docs/DESIGN-control-runtime.md section 42, harness/evidence/fm13-cycle77/design.txt. Used ONLY by Rule T (switch ON);
// Rule I's own analysis (pass 1) runs range_walk with `tw = None`, exactly as in cycle 76.

/// The cells stored before on SOME path / on EVERY path of a body, after one `If` arm.
type PathSets = (HashSet<u32>, HashSet<u32>);

/// T2's configuration: the TIMESTAMP cells (cell -> (the delay P whose bodies store / load it, q_lo = the lower bound
/// in ms of `(Now - Load(c)) / (sr / 1000)` in P's bodies, an f32 value)) and the sr-cell recognizer (Rule R's).
struct TCfg {
    tscells: HashMap<u32, (u32, f64)>,
    sr_ok: HashMap<u32, bool>,
    sr_t0: HashSet<u32>,
}

/// The per-body state of the pass-2 walk: the cells stored before on SOME path (`any`) / on EVERY path (`all`) of this
/// body so far, and what some locals are known to hold.
struct TWalk {
    cfg: std::rc::Rc<TCfg>,
    ti: usize,
    delay: Option<u32>,
    any: HashSet<u32>,
    all: HashSet<u32>,
    now: HashSet<u32>,
    sr_raw: HashSet<u32>,
    /// locals holding f32(f32(sr) / 1000)
    srl: HashSet<u32>,
    /// local -> timestamp cell it loaded while the cell was stored on NO path of this body before
    fresh: HashMap<u32, u32>,
    /// local -> timestamp cell of `Now - (fresh load)`
    elapsed: HashMap<u32, u32>,
}

impl TWalk {
    fn new(cfg: std::rc::Rc<TCfg>, ti: usize, delay: Option<u32>) -> TWalk {
        TWalk {
            cfg,
            ti,
            delay,
            any: HashSet::new(),
            all: HashSet::new(),
            now: HashSet::new(),
            sr_raw: HashSet::new(),
            srl: HashSet::new(),
            fresh: HashMap::new(),
            elapsed: HashMap::new(),
        }
    }

    /// Book-keeping for `Let(l, e)`; Some(iv) = the interval to use instead of the ordinary transfer (T2's seed, or the
    /// exact fold of point operands).
    fn on_let(&mut self, l: u32, e: &QE, loc: &HashMap<u32, Iv>) -> Option<Iv> {
        let lv = |v: &QV| -> Option<u32> {
            match v {
                QV::L(x) => Some(*x),
                QV::K(_) => None,
            }
        };
        match e {
            QE::Now => {
                self.now.insert(l);
                None
            }
            QE::Sr => {
                self.sr_raw.insert(l);
                None
            }
            QE::Load(c) => {
                if self.cfg.sr_ok.get(c) == Some(&true)
                    && (self.all.contains(c) || (self.ti != 0 && self.cfg.sr_t0.contains(c)))
                {
                    self.srl.insert(l);
                }
                if let Some((p, _)) = self.cfg.tscells.get(c) {
                    if self.delay == Some(*p) && !self.any.contains(c) {
                        self.fresh.insert(l, *c);
                    }
                }
                None
            }
            QE::Bin(BinOp::Div, a, QV::K(k))
                if *k == 1000.0 && lv(a).map(|x| self.sr_raw.contains(&x)) == Some(true) =>
            {
                self.srl.insert(l);
                None
            }
            QE::Bin(BinOp::Sub, a, b) => {
                if let (Some(n), Some(t)) = (lv(a), lv(b)) {
                    if self.now.contains(&n) {
                        if let Some(c) = self.fresh.get(&t) {
                            self.elapsed.insert(l, *c);
                            return None;
                        }
                    }
                }
                fold_points(BinOp::Sub, a, b, loc)
            }
            QE::Bin(BinOp::Div, a, b) => {
                if let (Some(x), Some(s)) = (lv(a), lv(b)) {
                    if let Some(c) = self.elapsed.get(&x) {
                        if self.srl.contains(&s) {
                            let q = self.cfg.tscells[c].1;
                            return Some(Iv {
                                lo: q,
                                hi: f64::INFINITY,
                                nan: false,
                            });
                        }
                    }
                }
                fold_points(BinOp::Div, a, b, loc)
            }
            QE::Bin(op, a, b) => fold_points(*op, a, b, loc),
            QE::Un(op, a) => {
                let iv = match a {
                    QV::K(k) => Iv::k(*k),
                    QV::L(x) => loc.get(x).cloned().unwrap_or(Iv::TOP),
                };
                if matches!(op, UnOp::Abs | UnOp::Floor | UnOp::Ceil | UnOp::Wrap)
                    && !iv.nan
                    && iv.lo == iv.hi
                    && iv.lo.is_finite()
                {
                    let r = zero_signs(iv.lo as f32)
                        .iter()
                        .map(|x| Iv::k(rt_unop(*op, *x)))
                        .fold(Iv::EMPTY, |acc, v| acc.join(&v));
                    Some(r)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// Both signs of a zero, else the value.
fn zero_signs(x: f32) -> Vec<f32> {
    if x == 0.0 {
        vec![0.0, -0.0]
    } else {
        vec![x]
    }
}

/// The exact value of a binop whose operands are both non-NaN finite POINTS (every sign of a zero tried, joined); None =
/// not points (the ordinary transfer applies). Only the ops whose run-time IR is exactly rt_binop (no libm call).
fn fold_points(op: BinOp, a: &QV, b: &QV, loc: &HashMap<u32, Iv>) -> Option<Iv> {
    if matches!(op, BinOp::Pow | BinOp::Atan2) {
        return None;
    }
    let iv = |v: &QV| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(x) => loc.get(x).cloned().unwrap_or(Iv::TOP),
        }
    };
    let (x, y) = (iv(a), iv(b));
    let pt = |v: &Iv| !v.nan && v.lo == v.hi && v.lo.is_finite();
    if !pt(&x) || !pt(&y) {
        return None;
    }
    let mut r = Iv::EMPTY;
    for f in zero_signs(x.lo as f32) {
        for k in zero_signs(y.lo as f32) {
            r = r.join(&Iv::k(rt_binop(op, f, k)));
        }
    }
    Some(r)
}

/// Is `c` true (Some(true)) / false (Some(false)) for EVERY value its operand's interval covers? None = not decided.
fn decide_cond(c: &QCond, loc: &HashMap<u32, Iv>) -> Option<bool> {
    let iv = |v: &QV| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(x) => loc.get(x).cloned().unwrap_or(Iv::TOP),
        }
    };
    match c {
        QCond::NonZero(v) => {
            let x = iv(v);
            if x.nan || x.empty() {
                None
            } else if x.lo == 0.0 && x.hi == 0.0 {
                Some(false)
            } else if x.lo > 0.0 || x.hi < 0.0 {
                Some(true)
            } else {
                None
            }
        }
        QCond::BitsEq(v, h) => {
            let x = iv(v);
            if x.nan || x.empty() {
                return None;
            }
            let hf = f32::from_bits(*h);
            if x.lo == x.hi && x.lo != 0.0 {
                Some((x.lo as f32).to_bits() == *h)
            } else if hf.is_nan() || !(x.lo <= hf as f64 && hf as f64 <= x.hi) {
                // no covered value has these bits (an interval holds no NaN; +-0 are both inside [lo, hi] iff 0 is)
                Some(false)
            } else {
                None
            }
        }
        QCond::TabIn(..) => None,
    }
}

/// After an `If`: a cell is stored on SOME path if it is on some arm's, on EVERY path if it is on every walked arm's.
fn meet_paths(tw: &mut Option<TWalk>, pa: Option<PathSets>, pb: Option<PathSets>) {
    let Some(w) = tw.as_mut() else { return };
    let arms: Vec<(HashSet<u32>, HashSet<u32>)> = pa.into_iter().chain(pb).collect();
    if arms.is_empty() {
        return;
    }
    let mut any = HashSet::new();
    let mut all: Option<HashSet<u32>> = None;
    for (a, l) in arms {
        any.extend(a);
        all = Some(match all {
            None => l,
            Some(x) => x.intersection(&l).cloned().collect(),
        });
    }
    w.any = any;
    w.all = all.unwrap_or_default();
}

/// Rule I's interval analysis (design.txt): target 0 once, flow-sensitive from the exact init values; every other body
/// to a fixed point over the cells (end-of-target-0 value joined with every other body's stores) and the delay
/// targets' payloads (the join of every Sched into them). `ranges` = receiver hash -> declared [min, max] of a
/// PARAMETER_IN receiver; every other host / env payload is TOP. None = target 0 flushes, or no fixed point.
pub fn range_facts(
    targets: &[QTarget],
    cells: &[f32],
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Option<RangeFacts> {
    range_facts_ex(targets, cells, ext, ranges, None)
}

/// [`range_facts`], or (cycle 77, `cfg` Some) Rule T's PASS 2: the same analysis with T2's elapsed-time seeds and the
/// constant arms walked alone ([`TWalk`]).
fn range_facts_ex(
    targets: &[QTarget],
    cells: &[f32],
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
    cfg: Option<std::rc::Rc<TCfg>>,
) -> Option<RangeFacts> {
    if targets.is_empty() {
        return None;
    }
    let mk = |ti: usize| -> Option<TWalk> {
        cfg.as_ref()
            .map(|c| TWalk::new(c.clone(), ti, targets[ti].delay))
    };
    let wild = range_wild_cells(targets, ext);
    let mut init: HashMap<u32, Iv> = HashMap::new();
    for (c, v) in cells.iter().enumerate() {
        let c = c as u32;
        init.insert(
            c,
            if wild.contains(&c) {
                Iv::TOP
            } else {
                Iv::k(*v)
            },
        );
    }
    let mut pays0: HashMap<u32, Vec<Iv>> = HashMap::new();
    let mut loc0: HashMap<u32, Iv> = HashMap::new();
    let mut st0 = Some(init);
    let mut unused = HashMap::new();
    range_walk(
        &targets[0].body,
        &mut loc0,
        &mut st0,
        &HashMap::new(),
        &wild,
        &[],
        &mut unused,
        &mut pays0,
        &mut mk(0),
    )
    .ok()?;
    let post0 = st0.unwrap_or_default();
    let host_pay = |t: &QTarget| -> Vec<Iv> {
        let r = t.host.and_then(|h| ranges.get(&h)).cloned();
        (0..t.npay)
            .map(|_| match r {
                Some((lo, hi)) => Iv::range(lo as f64, hi as f64),
                None => Iv::TOP,
            })
            .collect()
    };
    let mut stores: HashMap<u32, Iv> = HashMap::new();
    let mut pays = pays0.clone();
    let mut locs: Vec<HashMap<u32, Iv>> = vec![HashMap::new(); targets.len()];
    locs[0] = loc0;
    for round in 0..24 {
        let mut global = post0.clone();
        for (c, v) in &stores {
            let e = global.entry(*c).or_insert(*v);
            *e = e.join(v);
        }
        let mut nstores: HashMap<u32, Iv> = HashMap::new();
        let mut npays = pays0.clone();
        for (ti, t) in targets.iter().enumerate().skip(1) {
            let pay: Vec<Iv> = if t.host.is_some() {
                host_pay(t)
            } else if t.delay.is_some() {
                let p = pays.get(&(ti as u32)).cloned().unwrap_or_default();
                (0..t.npay as usize)
                    .map(|j| p.get(j).cloned().unwrap_or(Iv::EMPTY))
                    .collect()
            } else {
                vec![Iv::TOP; t.npay as usize]
            };
            let mut loc = HashMap::new();
            let mut none = None;
            range_walk(
                &t.body,
                &mut loc,
                &mut none,
                &global,
                &wild,
                &pay,
                &mut nstores,
                &mut npays,
                &mut mk(ti),
            )
            .ok()?;
            locs[ti] = loc;
        }
        if nstores == stores && npays == pays {
            return Some(RangeFacts { loc: locs });
        }
        // Widening: a bound still moving after 8 rounds goes to its infinity.
        if round >= 8 {
            for (c, v) in nstores.iter_mut() {
                if let Some(o) = stores.get(c) {
                    if v.lo < o.lo {
                        v.lo = f64::NEG_INFINITY;
                    }
                    if v.hi > o.hi {
                        v.hi = f64::INFINITY;
                    }
                }
            }
            for (t, vs) in npays.iter_mut() {
                if let Some(os) = pays.get(t) {
                    for (j, v) in vs.iter_mut().enumerate() {
                        if let Some(o) = os.get(j) {
                            if v.lo < o.lo {
                                v.lo = f64::NEG_INFINITY;
                            }
                            if v.hi > o.hi {
                                v.hi = f64::INFINITY;
                            }
                        }
                    }
                }
            }
        }
        stores = nstores;
        pays = npays;
    }
    None
}

/// The cells that hold f32(f32(sr) / 1000) (every store anywhere is `Div(Sr, 1000)`) and those of them target 0 stores
/// at top level (valid in every other body: target 0 runs to completion first) -- Rule R's recognizer, shared.
fn sr_cells(
    targets: &[QTarget],
    lets_of: &[HashMap<u32, QE>],
) -> (HashMap<u32, bool>, HashSet<u32>) {
    let is_sr_div = |v: &QV, lets: &HashMap<u32, QE>| -> bool {
        if let QV::L(q) = v {
            if let Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) = lets.get(q) {
                return *k == 1000.0 && matches!(lets.get(r), Some(QE::Sr));
            }
        }
        false
    };
    let mut ok: HashMap<u32, bool> = HashMap::new();
    for (t, lets) in targets.iter().zip(lets_of) {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Store(c, v) = s {
                let good = is_sr_div(v, lets);
                let e = ok.entry(*c).or_insert(true);
                *e = *e && good;
            }
        }
    }
    let t0: HashSet<u32> = targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::Store(c, _) if ok.get(c) == Some(&true) => Some(*c),
            _ => None,
        })
        .collect();
    (ok, t0)
}

/// One write of a delay's delay, as Rule I reads it.
struct RWrite {
    target: usize,
    delay: u32,
    ms: bool,
    v: QV,
    /// metro.pd's form `max(B * S, 1)`: B (S recognised as sr / 1000 at this point).
    metro_base: Option<QV>,
    top: bool,
}

/// Every SetMs / SetSamples of `body` in order, with metro.pd's form recognised as Rule R does (in target 0 an sr cell
/// counts only once target 0 has stored it at top level).
#[allow(clippy::too_many_arguments)]
fn range_writes(
    body: &[QStmt],
    ti: usize,
    top: bool,
    lets: &HashMap<u32, QE>,
    sr_ok: &HashMap<u32, bool>,
    sr_t0: &HashSet<u32>,
    sr_ready: &mut HashSet<u32>,
    out: &mut Vec<RWrite>,
) {
    let is_s = |v: &QV, ready: &HashSet<u32>| -> bool {
        let QV::L(l) = v else { return false };
        match lets.get(l) {
            Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) => {
                *k == 1000.0 && matches!(lets.get(r), Some(QE::Sr))
            }
            Some(QE::Load(c)) => {
                sr_ok.get(c) == Some(&true)
                    && if ti == 0 {
                        ready.contains(c)
                    } else {
                        sr_t0.contains(c)
                    }
            }
            _ => false,
        }
    };
    let metro = |v: &QV, ready: &HashSet<u32>| -> Option<QV> {
        let QV::L(l) = v else { return None };
        let p = match lets.get(l) {
            Some(QE::Bin(BinOp::Max, p, QV::K(one))) | Some(QE::Bin(BinOp::Max, QV::K(one), p))
                if *one == 1.0 =>
            {
                p
            }
            _ => return None,
        };
        let QV::L(pl) = p else { return None };
        match lets.get(pl) {
            Some(QE::Bin(BinOp::Mul, a, b)) => {
                if is_s(b, ready) {
                    Some(a.clone())
                } else if is_s(a, ready) {
                    Some(b.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    };
    for s in body {
        match s {
            QStmt::Store(c, _) if ti == 0 && top && sr_ok.get(c) == Some(&true) => {
                sr_ready.insert(*c);
            }
            QStmt::SetMs { delay, ms } => out.push(RWrite {
                target: ti,
                delay: *delay,
                ms: true,
                v: ms.clone(),
                metro_base: None,
                top,
            }),
            QStmt::SetSamples { delay, v } => out.push(RWrite {
                target: ti,
                delay: *delay,
                ms: false,
                v: v.clone(),
                metro_base: metro(v, sr_ready),
                top,
            }),
            QStmt::If(_, a, b) => {
                let saved = sr_ready.clone();
                range_writes(a, ti, false, lets, sr_ok, sr_t0, sr_ready, out);
                *sr_ready = saved.clone();
                range_writes(b, ti, false, lets, sr_ok, sr_t0, sr_ready, out);
                *sr_ready = saved;
            }
            _ => {}
        }
    }
}

/// Rule I (see above, design.txt I1-I5): the pending bound of delay `x` from the declared-range intervals, if it holds.
fn timing_bound_range(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Option<u32> {
    let xd = x as u32;
    if targets.is_empty() {
        return None;
    }
    // I1: the one feeding delay M.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            feeders.insert(t.delay?);
        }
    }
    if feeders.len() != 1 {
        return None;
    }
    let m = *feeders.iter().next()?;
    if m == xd {
        return None;
    }
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            match s {
                QStmt::Sched { delay, .. }
                    if (*delay == xd || *delay == m) && !(ti == 0 || own_m) =>
                {
                    return None
                }
                // I2: no flush reaches X or M.
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return None
                }
                _ => {}
            }
        }
    }
    // I1: at most one M message is ever pending.
    if sched_count_ps(&targets[0].body, m, pairs) > 1
        || targets
            .iter()
            .filter(|t| t.delay == Some(m))
            .any(|t| sched_count_ps(&t.body, m, pairs) > 1)
    {
        return None;
    }
    let facts = range_facts(targets, cells, ext, ranges)?;
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut mm = HashMap::new();
        body_lets(&t.body, &mut mm);
        lets_of.push(mm);
    }
    let (sr_ok, sr_t0) = sr_cells(targets, &lets_of);
    let mut writes: Vec<RWrite> = Vec::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut ready = HashSet::new();
        range_writes(
            &t.body,
            ti,
            true,
            &lets_of[ti],
            &sr_ok,
            &sr_t0,
            &mut ready,
            &mut writes,
        );
    }
    let ivof = |ti: usize, v: &QV| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => facts.loc[ti].get(l).cloned().unwrap_or(Iv::TOP),
        }
    };
    // I3: X's largest delay (ms), init included.
    let xms = delays.get(x)?.init_ms;
    if !xms.is_finite() {
        return None;
    }
    let mut hi_x = xms as f64;
    // I4: M's smallest period (ms) over metro.pd-form writes; target 0 writes it at top level.
    let mut lo_m = f64::INFINITY;
    let mut hi_m = f64::NEG_INFINITY;
    let mut m_top0 = false;
    for w in &writes {
        if w.delay == xd {
            if !w.ms {
                return None;
            }
            let iv = ivof(w.target, &w.v);
            if iv.nan {
                return None;
            }
            hi_x = hi_x.max(iv.hi);
        } else if w.delay == m {
            if w.ms {
                return None;
            }
            let b = w.metro_base.as_ref()?;
            let iv = ivof(w.target, b);
            if iv.nan {
                return None;
            }
            lo_m = lo_m.min(iv.lo);
            hi_m = hi_m.max(iv.hi);
            if w.target == 0 && w.top {
                m_top0 = true;
            }
        }
    }
    let lim = 4294967296.0 / 192.0;
    if !m_top0
        || !lo_m.is_finite()
        || lo_m <= 0.0
        || !hi_m.is_finite()
        || hi_m >= lim
        || !hi_x.is_finite()
        || hi_x >= lim
    {
        return None;
    }
    // Section 14a's window on the interval bounds.
    let xp = hi_x.max(0.0) / 1000.0 * (1.0 + 1e-6);
    let alpha = lo_m / 1000.0 * (1.0 - 1e-5);
    let window = ((2.0 * xp / alpha).ceil() - 1.0).max(0.0) + 1.0;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs) as f64;
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0) as f64;
    let b = c0 + c * window;
    if b <= HV_DELAY_SLOTS as f64 {
        Some(b as u32)
    } else {
        None
    }
}

// ---- cycle 77 (w1-fm13, B77 (a)): Rule T -- a RESTARTABLE feeder (T1) with a `timer` elapsed-time bound (T2), proven
// for sr >= TIMED_SR_FLOOR_HZ (T3, B62's floor) ----------------------------------------------------------------------
//
// docs/DESIGN-control-runtime.md section 42, harness/evidence/fm13-cycle77/design.txt. Switch ON only (it is reached
// through Rule I's declared ranges), LAST in the chain, only for a delay every earlier rule refused.

/// T1: on every path of `body`, is every `Sched(d)` preceded by a `Clear(d)` with no `Sched(d)` between? `clear` = the
/// state at the start (target 0 and d's own dispatch bodies start clear: nothing of d is pending). Returns the state at
/// the end (clear on every path), or None if some Sched is not covered or d is flushed.
fn restart_walk(body: &[QStmt], d: u32, mut clear: bool) -> Option<bool> {
    for s in body {
        match s {
            QStmt::Clear(e) if *e == d => clear = true,
            QStmt::Sched { delay, .. } if *delay == d => {
                if !clear {
                    return None;
                }
                clear = false;
            }
            QStmt::Flush(e) if *e == d => return None,
            QStmt::If(_, a, b) => {
                let ca = restart_walk(a, d, clear)?;
                let cb = restart_walk(b, d, clear)?;
                clear = ca && cb;
            }
            QStmt::Call { .. } => return None,
            _ => {}
        }
    }
    Some(clear)
}

/// T1 for delay `d` over the whole plan: at most one `d` message is ever pending, so consecutive `d` dispatches are at
/// least the smallest value its delay register holds at a Sched apart (design.txt T1).
fn restartable(targets: &[QTarget], d: u32) -> bool {
    targets.iter().enumerate().all(|(ti, t)| {
        let start = ti == 0 || t.delay == Some(d);
        restart_walk(&t.body, d, start).is_some()
    })
}

/// Does `s` (recursively) schedule delay `d`?
fn stmt_scheds(s: &QStmt, d: u32) -> bool {
    match s {
        QStmt::Sched { delay, .. } => *delay == d,
        QStmt::If(_, a, b) => a.iter().chain(b.iter()).any(|x| stmt_scheds(x, d)),
        _ => false,
    }
}

/// Rule T for delay `x` (design.txt T0-T3, bound): Ok(bound) or Err(the first condition that fails).
#[allow(clippy::too_many_arguments)]
fn timing_bound_feeder_why(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Result<u32, String> {
    let xd = x as u32;
    if targets.is_empty() {
        return Err("no targets".into());
    }
    // T0: the one feeding delay M.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            match t.delay {
                Some(d) => {
                    feeders.insert(d);
                }
                None => return Err("X is scheduled by a host / env body".into()),
            }
        }
    }
    if feeders.len() != 1 {
        return Err(format!("{} feeding delays", feeders.len()));
    }
    let m = *feeders.iter().next().unwrap();
    if m == xd {
        return Err("X feeds itself".into());
    }
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            match s {
                QStmt::Sched { delay, .. } if *delay == xd && !(ti == 0 || own_m) => {
                    return Err(format!("Sched(X) in t{} outside target 0 / M's bodies", ti))
                }
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return Err("a flush reaches X or M".into())
                }
                _ => {}
            }
        }
    }
    // T1: M is restartable.
    if !restartable(targets, m) {
        return Err(format!(
            "T1: a Sched(d{}) without a Clear before it on some path",
            m
        ));
    }
    // Pass 1: Rule I's facts (only the declared ranges), and the delay writes.
    let facts1 =
        range_facts(targets, cells, ext, ranges).ok_or("no interval fixed point (pass 1)")?;
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut mm = HashMap::new();
        body_lets(&t.body, &mut mm);
        lets_of.push(mm);
    }
    let (sr_ok, sr_t0) = sr_cells(targets, &lets_of);
    let mut writes: Vec<RWrite> = Vec::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut ready = HashSet::new();
        range_writes(
            &t.body,
            ti,
            true,
            &lets_of[ti],
            &sr_ok,
            &sr_t0,
            &mut ready,
            &mut writes,
        );
    }
    // T2: the timestamp cells and their metro P.
    let r_f = TIMED_SR_FLOOR_HZ / 1000.0;
    let wild = range_wild_cells(targets, ext);
    let mut st: HashMap<u32, (bool, HashSet<usize>)> = HashMap::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Store(c, v) = s {
                let is_now = matches!(v, QV::L(l) if matches!(lets_of[ti].get(l), Some(QE::Now)));
                let e = st.entry(*c).or_insert((true, HashSet::new()));
                e.0 &= is_now;
                e.1.insert(ti);
            }
        }
    }
    let mut tscells: HashMap<u32, (u32, f64)> = HashMap::new();
    for (c, (all_now, tis)) in &st {
        let init = cells.get(*c as usize).cloned().unwrap_or(f32::NAN);
        if !*all_now || wild.contains(c) || !init.is_finite() || init > 0.0 {
            continue;
        }
        let ps: HashSet<Option<u32>> = tis
            .iter()
            .filter(|ti| **ti != 0)
            .map(|ti| targets[*ti].delay)
            .collect();
        if ps.len() != 1 {
            continue;
        }
        let Some(p) = *ps.iter().next().unwrap() else {
            continue;
        };
        if !restartable(targets, p) {
            continue;
        }
        // every write of P's delay in metro.pd's form, B finite and > 0 in pass 1; target 0 writes it at top level
        // before its first top-level statement that schedules P
        let mut lo_b = f64::INFINITY;
        let mut ok = true;
        for w in writes.iter().filter(|w| w.delay == p) {
            let Some(b) = (if w.ms { None } else { w.metro_base.as_ref() }) else {
                ok = false;
                break;
            };
            let iv = match b {
                QV::K(k) => Iv::k(*k),
                QV::L(l) => facts1.loc[w.target].get(l).cloned().unwrap_or(Iv::TOP),
            };
            if iv.nan || !iv.lo.is_finite() || !iv.hi.is_finite() || iv.lo <= 0.0 {
                ok = false;
                break;
            }
            lo_b = lo_b.min(iv.lo);
        }
        if !ok || !lo_b.is_finite() {
            continue;
        }
        let t0w: Vec<&QV> = writes
            .iter()
            .filter(|w| w.target == 0 && w.top && w.delay == p && w.metro_base.is_some())
            .map(|w| &w.v)
            .collect();
        let mut written = false;
        let mut dead = true;
        for s in &targets[0].body {
            if let QStmt::SetSamples { delay, v } = s {
                if *delay == p && t0w.contains(&v) {
                    written = true;
                }
            }
            if stmt_scheds(s, p) && !written {
                dead = false;
                break;
            }
        }
        if !dead {
            continue;
        }
        let q = (lo_b * (1.0 - 1e-5) - 257.0 / r_f) * (1.0 - 1e-6);
        if q <= 0.0 {
            continue;
        }
        let mut qf = q as f32;
        if qf as f64 > q {
            qf = f32::from_bits(qf.to_bits() - 1);
        }
        tscells.insert(*c, (p, qf as f64));
    }
    // Pass 2: the same analysis with T2's seeds and the constant arms walked alone.
    let cfg = std::rc::Rc::new(TCfg {
        tscells,
        sr_ok,
        sr_t0,
    });
    let facts = range_facts_ex(targets, cells, ext, ranges, Some(cfg))
        .ok_or("no interval fixed point (pass 2)")?;
    // The writes REACHED in pass 2 (an arm the walk decided unreachable defines no local: its write is dead).
    let ivof = |ti: usize, v: &QV| -> Option<Iv> {
        match v {
            QV::K(k) => Some(Iv::k(*k)),
            QV::L(l) => facts.loc[ti].get(l).cloned(),
        }
    };
    let xms = delays.get(x).ok_or("no such delay")?.init_ms;
    let mms = delays.get(m as usize).ok_or("no such delay")?.init_ms;
    if !xms.is_finite() || !mms.is_finite() {
        return Err("non-finite init delay".into());
    }
    let mut hi_x = (xms as f64).max(0.0);
    let mut lo_m = (mms as f64).max(0.0);
    for w in &writes {
        if w.delay != xd && w.delay != m {
            continue;
        }
        if !w.ms {
            return Err(format!(
                "d{}'s delay written in samples (t{})",
                w.delay, w.target
            ));
        }
        let Some(iv) = ivof(w.target, &w.v) else {
            continue;
        };
        if iv.empty() && !iv.nan {
            continue;
        }
        if iv.nan {
            return Err(format!("d{}'s write in t{} may be NaN", w.delay, w.target));
        }
        if w.delay == xd {
            hi_x = hi_x.max(iv.hi);
        } else {
            lo_m = lo_m.min(iv.lo.max(0.0));
        }
    }
    let lim = 4294967296.0 / 192.0;
    if !hi_x.is_finite() || hi_x >= lim {
        return Err(format!("X's largest delay {} ms", hi_x));
    }
    let den = lo_m * r_f * (1.0 - 1e-9) - 1.0;
    if den < 1.0 {
        return Err(format!(
            "T3: M's smallest delay {} ms gives no spacing at the floor",
            lo_m
        ));
    }
    let rho = hi_x * r_f * (1.0 + 1e-9) / den;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs) as f64;
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0) as f64;
    let b = c0 + c * (rho.floor() + 1.0);
    if b <= HV_DELAY_SLOTS as f64 {
        Ok(b as u32)
    } else {
        Err(format!(
            "bound {} > 8 (c0 {}, c {}, hi_x {} ms, lo_m {} ms)",
            b, c0, c, hi_x, lo_m
        ))
    }
}

/// Rule T (design.txt): the pending bound of delay `x` for every sr >= TIMED_SR_FLOOR_HZ, if it holds.
fn timing_bound_feeder(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Option<u32> {
    timing_bound_feeder_why(targets, cells, delays, x, pairs, ext, ranges).ok()
}

// ---- cycle 78 (w1-fm14, B77 (a)): T4 -- a per-burst COUNTING bound (a reset counter bounds the feeder's dispatches
// between resets, a metro spaces the resets, a modulo counter gates the sends), proven for sr >= TIMED_SR_FLOOR_HZ ------
//
// docs/DESIGN-control-runtime.md section 43, harness/evidence/fm14-cycle78/design.txt (T4.0-T4.5). Switch ON only (it is
// reached through Rule I's declared ranges), LAST in the chain, only for a delay every earlier rule (Rule T included)
// refused.

/// T4's literals: what one arm of an `If` asserts about the current dispatch.
#[derive(Clone, Copy, Debug, PartialEq)]
enum T4Lit {
    /// `Inc(c) <= R` for an R whose every value is <= the f64 bound (finite).
    Le(u32, f64),
    /// `ModBi(Inc(g), m)` has the bits of the integer `v` (|v| < |m|): Inc(g) == v (mod |m|).
    Hit(u32, i32, i32),
}

/// T4's abstract value of a local (or of a cell stored on the current path).
#[derive(Clone, Debug, PartialEq)]
enum T4V {
    /// Exactly this f32.
    K(f32),
    /// Cell `c`'s value at the start of the body (no store into c before on any path).
    Old(u32),
    /// `Old(c) + 1.0f`.
    Inc(u32),
    /// `ModBi(Inc(g), K(m))`, m a non-zero integer.
    Phase(u32, i32),
    /// Exactly 1.0f or 0.0f: the truth of (literal, polarity); None = a 0 / 1 value of unknown truth.
    Bool(Option<T4Lit>, bool),
    Top,
}

/// A cell stored on the current path: on every path (its value), or on some paths only.
#[derive(Clone, Debug, PartialEq)]
enum T4Cell {
    Stored(T4V),
    Maybe,
}

/// One path-state of T4's walk of one body (the walk carries a SET of them, as Rule P's [`sched_count_ps`]: an `If`
/// whose truth a state does not know sends a copy down each arm, and the states are not met after it, so sibling
/// `If`s on an exclusive gate pair are never both taken on one path).
#[derive(Clone, Debug, PartialEq)]
struct T4St {
    env: HashMap<u32, T4Cell>,
    lits: Vec<(T4Lit, bool)>,
    /// the most Sched(X) on one path so far
    sx: u32,
    /// the locals whose value depends on this path (a load of a cell stored on it, or such a local); every other
    /// local's value is the same on every path and lives in [`T4Walk::loc`]
    sloc: HashMap<u32, T4V>,
    /// Rule P's facts: the truth of an exclusive-pair gate cell's value at body entry (only read while the cell is
    /// not stored on the path)
    pt: HashMap<u32, bool>,
}

impl T4St {
    fn new() -> T4St {
        T4St {
            env: HashMap::new(),
            lits: Vec::new(),
            sx: 0,
            sloc: HashMap::new(),
            pt: HashMap::new(),
        }
    }
}

/// An `If`'s condition for T4: decided for every run, or undecided with the literal each arm asserts (and the
/// exclusive-pair cell it tests, if any).
enum T4Dec {
    Taken(bool),
    Open(Option<(T4Lit, bool)>, Option<(T4Lit, bool)>, Option<u32>),
}

/// The most path-states T4's walk keeps apart; more are joined into one (sound, only less precise).
const T4_MAX_STATES: usize = 512;

/// What T4's walk of M's bodies found: per Sched(M) its re-arm guard (counter cell, R's largest value), per Sched(X)
/// its gate witness (counter cell, modulus, residue), and the most Sched(X) on one path.
type T4Walked = (Vec<Option<(u32, f64)>>, Vec<Option<(u32, i32, i32)>>, u32);

/// T4.1's walk of feeder M's dispatch bodies (design.txt): per Sched(M) its re-arm guard, per Sched(X) its gate witness.
struct T4Walk<'a> {
    x: u32,
    m: u32,
    /// the counters whose every store must be the one increment of the path (the enforcing pass)
    tracked: HashSet<u32>,
    /// Rule I's pass-1 intervals of this body's locals
    iv: &'a HashMap<u32, Iv>,
    /// Rule P's exclusive gate pairs
    pairs: &'a HashMap<u32, Vec<u32>>,
    /// the path-independent locals
    loc: HashMap<u32, T4V>,
    rearm: Vec<Option<(u32, f64)>>,
    xw: Vec<Option<(u32, i32, i32)>>,
    err: Option<String>,
}

impl T4Walk<'_> {
    fn val(&self, st: &T4St, v: &QV) -> T4V {
        match v {
            QV::K(k) => T4V::K(*k),
            QV::L(l) => st
                .sloc
                .get(l)
                .or_else(|| self.loc.get(l))
                .cloned()
                .unwrap_or(T4V::Top),
        }
    }

    /// The largest value of an operand (a constant, or Rule I's pass-1 interval of a local): finite, or None.
    fn hi_of(&self, v: &QV) -> Option<f64> {
        let iv = match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => self.iv.get(l).cloned()?,
        };
        if iv.empty() || !iv.hi.is_finite() {
            None
        } else {
            Some(iv.hi)
        }
    }

    /// `Let(_, e)`'s value on this path, and whether it depends on the path (see [`T4St::sloc`]).
    fn on_let(&self, e: &QE, st: &T4St) -> (T4V, bool) {
        let dep = |v: &QV| matches!(v, QV::L(l) if st.sloc.contains_key(l));
        let d = match e {
            QE::Load(c) => st.env.contains_key(c),
            QE::Bin(_, a, b) => dep(a) || dep(b),
            QE::Floor(a) | QE::Ceil(a) | QE::Un(_, a) | QE::TabRead(_, a) => dep(a),
            _ => false,
        };
        (self.on_let_v(e, st), d)
    }

    fn on_let_v(&self, e: &QE, st: &T4St) -> T4V {
        match e {
            QE::Load(c) => match st.env.get(c) {
                Some(T4Cell::Stored(v)) => v.clone(),
                Some(T4Cell::Maybe) => T4V::Top,
                None => T4V::Old(*c),
            },
            QE::Bin(op, a, b) => {
                let (va, vb) = (self.val(st, a), self.val(st, b));
                let le = |c: u32, r: &QV| -> T4V {
                    match self.hi_of(r) {
                        Some(h) => T4V::Bool(Some(T4Lit::Le(c, h)), true),
                        None => T4V::Bool(None, true),
                    }
                };
                match (op, &va, &vb) {
                    (BinOp::Add, T4V::Old(c), T4V::K(k)) | (BinOp::Add, T4V::K(k), T4V::Old(c))
                        if *k == 1.0 =>
                    {
                        T4V::Inc(*c)
                    }
                    (BinOp::ModBi, T4V::Inc(g), T4V::K(k))
                        if k.fract() == 0.0 && *k != 0.0 && k.abs() < 16777216.0 =>
                    {
                        T4V::Phase(*g, *k as i32)
                    }
                    (BinOp::Lte, T4V::Inc(c), _) | (BinOp::Lt, T4V::Inc(c), _) => le(*c, b),
                    (BinOp::Gte, _, T4V::Inc(c)) | (BinOp::Gt, _, T4V::Inc(c)) => le(*c, a),
                    (BinOp::Neq, T4V::Bool(l, p), T4V::K(z))
                    | (BinOp::Neq, T4V::K(z), T4V::Bool(l, p))
                        if *z == 0.0 =>
                    {
                        T4V::Bool(*l, *p)
                    }
                    (BinOp::Eq, T4V::Bool(l, p), T4V::K(z))
                    | (BinOp::Eq, T4V::K(z), T4V::Bool(l, p))
                        if *z == 0.0 =>
                    {
                        T4V::Bool(*l, !*p)
                    }
                    (op, T4V::K(x), T4V::K(y)) if !matches!(op, BinOp::Pow | BinOp::Atan2) => {
                        T4V::K(rt_binop(*op, *x, *y))
                    }
                    (
                        BinOp::Lt | BinOp::Lte | BinOp::Gt | BinOp::Gte | BinOp::Eq | BinOp::Neq,
                        _,
                        _,
                    ) => T4V::Bool(None, true),
                    _ => T4V::Top,
                }
            }
            _ => T4V::Top,
        }
    }

    fn decide(&self, c: &QCond, st: &T4St) -> T4Dec {
        match c {
            QCond::NonZero(v) => match self.val(st, v) {
                T4V::K(x) => T4Dec::Taken(x != 0.0),
                T4V::Bool(Some(l), p) => T4Dec::Open(Some((l, p)), Some((l, !p)), None),
                // Rule P: an exclusive-pair gate cell's entry value, its truth known or recorded per arm
                T4V::Old(g) if self.pairs.contains_key(&g) => match st.pt.get(&g) {
                    Some(t) => T4Dec::Taken(*t),
                    None => T4Dec::Open(None, None, Some(g)),
                },
                _ => T4Dec::Open(None, None, None),
            },
            QCond::BitsEq(v, h) => match self.val(st, v) {
                T4V::K(x) => T4Dec::Taken(x.to_bits() == *h),
                T4V::Phase(g, m) => {
                    let f = f32::from_bits(*h);
                    // (float) of an int: an integer, never -0.0, |.| < |m| ([Q5])
                    if f.is_finite()
                        && f.fract() == 0.0
                        && (f.abs() as i64) < (m as i64).abs()
                        && (f.to_bits() == *h)
                        && !(f == 0.0 && *h != 0)
                    {
                        let l = T4Lit::Hit(g, m, f as i32);
                        T4Dec::Open(Some((l, true)), Some((l, false)), None)
                    } else {
                        T4Dec::Taken(false)
                    }
                }
                T4V::Bool(l, p) => {
                    if *h == 1.0f32.to_bits() {
                        match l {
                            Some(l) => T4Dec::Open(Some((l, p)), Some((l, !p)), None),
                            None => T4Dec::Open(None, None, None),
                        }
                    } else if *h == 0.0f32.to_bits() {
                        match l {
                            Some(l) => T4Dec::Open(Some((l, !p)), Some((l, p)), None),
                            None => T4Dec::Open(None, None, None),
                        }
                    } else {
                        T4Dec::Taken(false)
                    }
                }
                _ => T4Dec::Open(None, None, None),
            },
            QCond::TabIn(..) => T4Dec::Open(None, None, None),
        }
    }

    /// Two path-states as one (sound: what holds on either): a cell stored on both with different values is stored
    /// with an unknown value, on one only maybe-stored; the literals and pair facts both hold, the larger count.
    fn join(a: T4St, b: T4St) -> T4St {
        let mut env = HashMap::new();
        let keys: HashSet<u32> = a.env.keys().chain(b.env.keys()).cloned().collect();
        for c in keys {
            let (x, y) = (a.env.get(&c), b.env.get(&c));
            let v = match (x, y) {
                (Some(p), Some(q)) if p == q => p.clone(),
                (Some(T4Cell::Stored(_)), Some(T4Cell::Stored(_))) => T4Cell::Stored(T4V::Top),
                _ => T4Cell::Maybe,
            };
            env.insert(c, v);
        }
        let lits = a
            .lits
            .iter()
            .filter(|l| b.lits.contains(l))
            .cloned()
            .collect();
        // a path-dependent local: kept where both agree, else Top (it overrides the shared value)
        let mut sloc = HashMap::new();
        let lk: HashSet<u32> = a.sloc.keys().chain(b.sloc.keys()).cloned().collect();
        for l in lk {
            let v = match (a.sloc.get(&l), b.sloc.get(&l)) {
                (Some(p), Some(q)) if p == q => p.clone(),
                _ => T4V::Top,
            };
            sloc.insert(l, v);
        }
        let pt =
            a.pt.iter()
                .filter(|(k, v)| b.pt.get(k) == Some(v))
                .map(|(k, v)| (*k, *v))
                .collect();
        T4St {
            env,
            lits,
            sx: a.sx.max(b.sx),
            sloc,
            pt,
        }
    }

    /// Merge equal states (the largest count); more than T4_MAX_STATES are joined into one.
    fn norm(sts: Vec<T4St>) -> Vec<T4St> {
        let mut out: Vec<T4St> = Vec::new();
        for s in sts {
            match out
                .iter_mut()
                .find(|o| o.env == s.env && o.lits == s.lits && o.sloc == s.sloc && o.pt == s.pt)
            {
                Some(o) => o.sx = o.sx.max(s.sx),
                None => out.push(s),
            }
        }
        if out.len() > T4_MAX_STATES {
            let mut it = out.into_iter();
            let first = it.next().expect("state");
            return vec![it.fold(first, T4Walk::join)];
        }
        out
    }

    fn walk(&mut self, body: &[QStmt], mut sts: Vec<T4St>) -> Vec<T4St> {
        for s in body {
            if self.err.is_some() || sts.is_empty() {
                return sts;
            }
            if let QStmt::If(c, a, b) = s {
                let (mut sa, mut sb) = (Vec::new(), Vec::new());
                for st in sts.drain(..) {
                    match self.decide(c, &st) {
                        T4Dec::Taken(true) => sa.push(st),
                        T4Dec::Taken(false) => sb.push(st),
                        T4Dec::Open(lt, le, g) => {
                            let mut x = st.clone();
                            let mut y = st;
                            if let Some(l) = lt {
                                x.lits.push(l);
                            }
                            if let Some(l) = le {
                                y.lits.push(l);
                            }
                            if let Some(g) = g {
                                x.pt.insert(g, true);
                                for q in self.pairs.get(&g).into_iter().flatten() {
                                    x.pt.insert(*q, false);
                                }
                                y.pt.insert(g, false);
                            }
                            sa.push(x);
                            sb.push(y);
                        }
                    }
                }
                let mut ra = self.walk(a, sa);
                let rb = self.walk(b, sb);
                ra.extend(rb);
                sts = T4Walk::norm(ra);
                continue;
            }
            let mut next = Vec::with_capacity(sts.len());
            for st in sts.drain(..) {
                if let Some(st) = self.step(s, st) {
                    next.push(st);
                }
            }
            sts = next;
        }
        sts
    }

    /// One non-`If` statement on one path-state; None = an error was recorded.
    fn step(&mut self, s: &QStmt, mut st: T4St) -> Option<T4St> {
        {
            match s {
                QStmt::Let(l, e) => {
                    let (v, dep) = self.on_let(e, &st);
                    if dep {
                        st.sloc.insert(*l, v);
                    } else {
                        st.sloc.remove(l);
                        self.loc.insert(*l, v);
                    }
                }
                QStmt::Store(c, v) => {
                    let val = self.val(&st, v);
                    if self.tracked.contains(c) && (st.env.contains_key(c) || val != T4V::Inc(*c)) {
                        self.err = Some(format!(
                            "T4: c{} is stored other than by one increment per dispatch",
                            c
                        ));
                        return None;
                    }
                    st.env.insert(*c, T4Cell::Stored(val));
                }
                QStmt::Sched { delay, .. } if *delay == self.m => {
                    let w = st
                        .lits
                        .iter()
                        .filter_map(|(l, p)| match (l, p) {
                            (T4Lit::Le(c, h), true)
                                if st.env.get(c) == Some(&T4Cell::Stored(T4V::Inc(*c))) =>
                            {
                                Some((*c, *h))
                            }
                            _ => None,
                        })
                        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                    self.rearm.push(w);
                }
                QStmt::Sched { delay, .. } if *delay == self.x => {
                    let w = st.lits.iter().find_map(|(l, p)| match (l, p) {
                        (T4Lit::Hit(g, m, v), true)
                            if st.env.get(g) == Some(&T4Cell::Stored(T4V::Inc(*g))) =>
                        {
                            Some((*g, *m, *v))
                        }
                        _ => None,
                    });
                    self.xw.push(w);
                    st.sx += 1;
                }
                // a flush runs other bodies here (they may store any cell): not modelled
                QStmt::Flush(_) => {
                    self.err = Some("T4: a flush in M's body".into());
                    return None;
                }
                QStmt::Call { .. } => {
                    self.err = Some("T4: a Call in a flat body".into());
                    return None;
                }
                // a cell written other than by Store: its entry value is gone on this path
                QStmt::SetBits { cell, .. } | QStmt::SetInc { cell, .. } => {
                    if self.tracked.contains(cell) {
                        self.err = Some(format!("T4: counter c{} written by a non-Store", cell));
                        return None;
                    }
                    st.env.insert(*cell, T4Cell::Stored(T4V::Top));
                }
                QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                    for i in 0..4 {
                        if self.tracked.contains(&(cell + i)) {
                            self.err =
                                Some(format!("T4: counter c{} written by a non-Store", cell + i));
                            return None;
                        }
                        st.env.insert(cell + i, T4Cell::Stored(T4V::Top));
                    }
                }
                _ => {}
            }
        }
        if let QStmt::Let(_, QE::Rand(c)) = s {
            if self.tracked.contains(c) {
                self.err = Some(format!("T4: counter c{} written by a non-Store", c));
                return None;
            }
            st.env.insert(*c, T4Cell::Stored(T4V::Top));
        }
        Some(st)
    }
}

/// T4.2: in a reset body, every store into `c` is an integral constant and every Sched(m) follows one on its path.
/// Returns the range [lo, hi] of c's value at the END of the paths that stored it (None = no path stores it), or Err.
fn t4_reset_walk(
    body: &[QStmt],
    c: u32,
    m: u32,
    st: Option<(f32, f32, bool)>,
) -> Result<Option<(f32, f32, bool)>, String> {
    // st: Some((lo, hi, must)) = stored on some path (must: on every path) with these values; None = not stored
    let mut st = st;
    for s in body {
        match s {
            QStmt::Store(cc, v) if *cc == c => {
                let QV::K(k) = v else {
                    return Err(format!("T4: a reset stores a non-constant into c{}", c));
                };
                if k.fract() != 0.0 || k.abs() > 1048576.0 {
                    return Err(format!("T4: a reset stores {} into c{}", k, c));
                }
                st = Some((*k, *k, true));
            }
            QStmt::Sched { delay, .. } if *delay == m => {
                if !matches!(st, Some((_, _, true))) {
                    return Err(format!(
                        "T4: a Sched(d{}) outside its bodies without a reset of c{} before it",
                        m, c
                    ));
                }
            }
            QStmt::If(_, a, b) => {
                let ra = t4_reset_walk(a, c, m, st)?;
                let rb = t4_reset_walk(b, c, m, st)?;
                st = match (ra, rb) {
                    (None, None) => None,
                    (Some(p), None) | (None, Some(p)) => Some((p.0, p.1, false)),
                    (Some(p), Some(q)) => Some((p.0.min(q.0), p.1.max(q.1), p.2 && q.2)),
                };
            }
            QStmt::Call { .. } => return Err("T4: a Call in a flat body".into()),
            _ => {}
        }
    }
    Ok(st)
}

/// T4 for delay `x` (design.txt T4.0-T4.5): Ok((bound, needs the sr floor)) or Err(the first condition that fails).
fn timing_bound_count_why(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Result<(u32, bool), String> {
    let xd = x as u32;
    if targets.is_empty() {
        return Err("no targets".into());
    }
    // T4.0: the one feeding delay M; X scheduled only in M's bodies; no flush reaches X or M; M restartable.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            match t.delay {
                Some(d) => {
                    feeders.insert(d);
                }
                None => return Err("X is scheduled by a host / env body".into()),
            }
        }
    }
    if feeders.len() != 1 {
        return Err(format!("{} feeding delays", feeders.len()));
    }
    let m = *feeders.iter().next().unwrap();
    if m == xd {
        return Err("X feeds itself".into());
    }
    if sched_count(&targets[0].body, xd) > 0 {
        return Err("X is scheduled by target 0".into());
    }
    for t in targets {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Flush(e) = s {
                if *e == xd
                    || *e == m
                    || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                        touches_delay(targets, &u.body, xd, 0)
                            || touches_delay(targets, &u.body, m, 0)
                    })
                {
                    return Err("a flush reaches X or M".into());
                }
            }
        }
    }
    if !restartable(targets, m) {
        return Err(format!(
            "T1: a Sched(d{}) without a Clear before it on some path",
            m
        ));
    }
    let facts1 =
        range_facts(targets, cells, ext, ranges).ok_or("no interval fixed point (pass 1)")?;
    // T4.1: the discovery walk of M's bodies (witnesses), then the enforcing walk (the counters' stores).
    let mbodies: Vec<usize> = (0..targets.len())
        .filter(|ti| targets[*ti].delay == Some(m))
        .collect();
    let empty = HashMap::new();
    let run = |tracked: &HashSet<u32>| -> Result<T4Walked, String> {
        let (mut rearm, mut xw, mut sx) = (Vec::new(), Vec::new(), 0u32);
        for ti in &mbodies {
            let mut w = T4Walk {
                x: xd,
                m,
                tracked: tracked.clone(),
                iv: facts1.loc.get(*ti).unwrap_or(&empty),
                pairs,
                loc: HashMap::new(),
                rearm: Vec::new(),
                xw: Vec::new(),
                err: None,
            };
            let sts = w.walk(&targets[*ti].body, vec![T4St::new()]);
            if let Some(e) = w.err {
                return Err(e);
            }
            rearm.extend(w.rearm);
            xw.extend(w.xw);
            sx = sts.iter().map(|s| s.sx).fold(sx, u32::max);
        }
        Ok((rearm, xw, sx))
    };
    let (rearm, xw, sx) = run(&HashSet::new())?;
    if rearm.is_empty() {
        return Err("T4: M never re-arms itself (no burst to count)".into());
    }
    let mut cc: Option<u32> = None;
    let mut rhi = f64::NEG_INFINITY;
    for w in &rearm {
        let Some((c, h)) = w else {
            return Err(format!("T4: a re-arm of d{} without a counter guard", m));
        };
        if cc.is_some() && cc != Some(*c) {
            return Err("T4: two counters guard M's re-arms".into());
        }
        cc = Some(*c);
        rhi = rhi.max(*h);
    }
    let c = cc.unwrap();
    let gate = match xw.first() {
        Some(Some(g)) if xw.iter().all(|w| w.as_ref() == Some(g)) && g.0 != c => Some(*g),
        _ => None,
    };
    let mut tracked: HashSet<u32> = [c].into_iter().collect();
    if let Some((g, _, _)) = gate {
        tracked.insert(g);
    }
    run(&tracked)?;
    // T4.2: the resets, and the counters' cells.
    let wild = range_wild_cells(targets, ext);
    for k in &tracked {
        if wild.contains(k) {
            return Err(format!("T4: counter c{} is not a plain Store cell", k));
        }
    }
    let init = |k: u32| cells.get(k as usize).cloned().unwrap_or(f32::NAN);
    if init(c).fract() != 0.0 || init(c).abs() > 1048576.0 {
        return Err(format!("T4: counter c{}'s init {}", c, init(c)));
    }
    let mut kmin = f64::INFINITY;
    let mut p: Option<u32> = None;
    for (ti, t) in targets.iter().enumerate() {
        if t.delay == Some(m) {
            continue;
        }
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        let mut stores_c = false;
        for (s, _) in &all {
            match s {
                QStmt::Store(k, _) if gate.map(|g| g.0) == Some(*k) => {
                    return Err(format!(
                        "T4: the gate counter c{} is stored outside M's bodies",
                        k
                    ))
                }
                QStmt::Store(k, _) if *k == c => stores_c = true,
                _ => {}
            }
        }
        if !stores_c && sched_count(&t.body, m) == 0 {
            continue;
        }
        if ti != 0 {
            match t.delay {
                Some(d) if d != m && d != xd && (p.is_none() || p == Some(d)) => p = Some(d),
                _ => {
                    return Err(format!(
                        "T4: t{} resets c{} / schedules M outside target 0 and one metro",
                        ti, c
                    ))
                }
            }
        }
        if let Some((lo, _, _)) = t4_reset_walk(&t.body, c, m, None)? {
            kmin = kmin.min(lo as f64);
        }
    }
    if !kmin.is_finite() {
        return Err(format!("T4: nothing resets c{}", c));
    }
    if !rhi.is_finite() || rhi.abs() >= 8388608.0 {
        return Err(format!("T4: the re-arm bound {}", rhi));
    }
    let j = (rhi.floor() - kmin + 1.0).max(1.0);
    if j > 1048576.0 {
        return Err(format!("T4: {} dispatches per reset", j));
    }
    // T4.5's gate: the counter's init and its saturated value.
    if let Some((g, gm, gv)) = gate {
        if init(g).fract() != 0.0 || init(g).abs() > 16777216.0 {
            return Err(format!("T4: gate counter c{}'s init {}", g, init(g)));
        }
        if rt_binop(BinOp::ModBi, 16777216.0, gm as f32).to_bits() == (gv as f32).to_bits() {
            return Err("T4: a saturated gate counter would pass every message".into());
        }
    }
    // T4.4: X's largest delay, the resets' spacing.
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut mm = HashMap::new();
        body_lets(&t.body, &mut mm);
        lets_of.push(mm);
    }
    let (sr_ok, sr_t0) = sr_cells(targets, &lets_of);
    let mut writes: Vec<RWrite> = Vec::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut ready = HashSet::new();
        range_writes(
            &t.body,
            ti,
            true,
            &lets_of[ti],
            &sr_ok,
            &sr_t0,
            &mut ready,
            &mut writes,
        );
    }
    let ivof = |ti: usize, v: &QV| -> Option<Iv> {
        match v {
            QV::K(k) => Some(Iv::k(*k)),
            QV::L(l) => facts1.loc[ti].get(l).cloned(),
        }
    };
    let xms = delays.get(x).ok_or("no such delay")?.init_ms;
    if !xms.is_finite() {
        return Err("non-finite init delay".into());
    }
    let mut hi_x = (xms as f64).max(0.0);
    for w in writes.iter().filter(|w| w.delay == xd) {
        if !w.ms {
            return Err("X's delay written in samples".into());
        }
        let iv = ivof(w.target, &w.v).unwrap_or(Iv::TOP);
        if iv.empty() && !iv.nan {
            continue;
        }
        if iv.nan {
            return Err(format!("X's write in t{} may be NaN", w.target));
        }
        hi_x = hi_x.max(iv.hi);
    }
    let lim = 4294967296.0 / 192.0;
    if !hi_x.is_finite() || hi_x >= lim {
        return Err(format!("X's largest delay {} ms", hi_x));
    }
    let r_f = TIMED_SR_FLOOR_HZ / 1000.0;
    let n_e = match p {
        None => 1.0,
        Some(p) => {
            // P: Rule T's T2 conditions on the metro (restartable, metro.pd's form, target 0 writes it first)
            if !restartable(targets, p) {
                return Err(format!("T4: the reset metro d{} is not restartable", p));
            }
            let mut lo_b = f64::INFINITY;
            for w in writes.iter().filter(|w| w.delay == p) {
                let Some(b) = (if w.ms { None } else { w.metro_base.as_ref() }) else {
                    return Err(format!(
                        "T4: d{}'s delay is not written in metro.pd's form",
                        p
                    ));
                };
                let iv = ivof(w.target, b).unwrap_or(Iv::TOP);
                if iv.nan || !iv.lo.is_finite() || !iv.hi.is_finite() || iv.lo <= 0.0 {
                    return Err(format!("T4: d{}'s period {:?} ms", p, iv));
                }
                lo_b = lo_b.min(iv.lo);
            }
            if !lo_b.is_finite() {
                return Err(format!("T4: d{}'s period is never written", p));
            }
            let t0w: Vec<&QV> = writes
                .iter()
                .filter(|w| w.target == 0 && w.top && w.delay == p && w.metro_base.is_some())
                .map(|w| &w.v)
                .collect();
            let mut written = false;
            for s in &targets[0].body {
                if let QStmt::SetSamples { delay, v } = s {
                    if *delay == p && t0w.contains(&v) {
                        written = true;
                    }
                }
                if stmt_scheds(s, p) && !written {
                    return Err(format!(
                        "T4: target 0 schedules d{} before writing its period",
                        p
                    ));
                }
            }
            let den = lo_b * r_f * (1.0 - 1e-5) - 1.0;
            if den < 1.0 {
                return Err(format!(
                    "T4: d{}'s period {} ms gives no spacing at the floor",
                    p, lo_b
                ));
            }
            (hi_x * r_f * (1.0 + 1e-9) / den).floor() + 1.0
        }
    };
    // T4.5: the bound.
    let n = (n_e + 1.0) * j;
    let b = match gate {
        Some((_, gm, _)) => sx as f64 * (n / (gm.unsigned_abs() as f64)).ceil(),
        None => sx as f64 * n,
    };
    if b <= HV_DELAY_SLOTS as f64 {
        Ok((b as u32, p.is_some()))
    } else {
        Err(format!(
            "T4: bound {} > 8 (resets per window {}, dispatches per reset {}, gate {:?}, sends per dispatch {}, hi_x {} ms)",
            b, n_e, j, gate, sx, hi_x
        ))
    }
}

/// T4 (design.txt): the pending bound of delay `x` (and whether it needs sr >= TIMED_SR_FLOOR_HZ), if it holds.
fn timing_bound_count(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Option<(u32, bool)> {
    timing_bound_count_why(targets, cells, delays, x, pairs, ext, ranges).ok()
}

// ---- cycle 74 (w1-fm10, B77 (b)): shared dispatch bodies --------------------------------------------------------
//
// docs/DESIGN-control-runtime.md section 39, harness/evidence/fm10-cycle74/design.txt. Pass 1 of build_queue (MEMO
// mode) generated every (node, inlet, message) send once, as a proc, and a `Call` at each site. `share_plan` keeps a
// proc as a function (OUTLINED) iff it has >= 2 call sites and its flat size is >= OUTLINE_MIN_STMTS, inlines every other
// call back (locals renamed into the caller), and CHECKS that expanding every call gives pass 0's flat bodies (up to
// local renaming) and that both passes allocated the same cells, targets, delays and tables.

/// The smallest flat body (statements, every call expanded) kept as a function when it is reached from >= 2 places.
/// A smaller one is inlined at each site: `metro`'s own tick (libs/pd/metro.pd: a `Sched` + its outlet, reached from
/// the start bang and from every tick) would otherwise turn every metro patch's 2-statement tail into a call.
const OUTLINE_MIN_STMTS: u64 = 4;

/// The shared form of a plan: per target its `sbody` and local count (None = run the flat body), the outlined procs.
struct SharedPlan {
    sbodies: Vec<Option<(Vec<QStmt>, u32)>>,
    procs: Vec<QProc>,
}

type PassSide<'r> = (
    &'r Vec<(usize, u32)>,
    &'r Vec<(usize, u32)>,
    &'r Vec<QEnv>,
    &'r Vec<QSnap>,
);

fn map_qv(v: &QV, f: &dyn Fn(u32) -> QV) -> QV {
    match v {
        QV::K(k) => QV::K(*k),
        QV::L(l) => f(*l),
    }
}

fn map_qe(e: &QE, f: &dyn Fn(u32) -> QV) -> QE {
    match e {
        QE::Load(c) => QE::Load(*c),
        QE::Bin(op, a, b) => QE::Bin(*op, map_qv(a, f), map_qv(b, f)),
        QE::Sr => QE::Sr,
        QE::Now => QE::Now,
        QE::Pay(j) => QE::Pay(*j),
        QE::Floor(a) => QE::Floor(map_qv(a, f)),
        QE::Ceil(a) => QE::Ceil(map_qv(a, f)),
        QE::Un(op, a) => QE::Un(*op, map_qv(a, f)),
        QE::Rand(c) => QE::Rand(*c),
        QE::TabRead(t, a) => QE::TabRead(*t, map_qv(a, f)),
    }
}

fn map_cond(c: &QCond, f: &dyn Fn(u32) -> QV) -> QCond {
    match c {
        QCond::BitsEq(v, h) => QCond::BitsEq(map_qv(v, f), *h),
        QCond::NonZero(v) => QCond::NonZero(map_qv(v, f)),
        QCond::TabIn(v, n) => QCond::TabIn(map_qv(v, f), *n),
    }
}

/// `s` with every local USE mapped by `f` and every local DEFINITION (a `Let`) by `def`; `If` arms recursively.
fn map_stmt(s: &QStmt, f: &dyn Fn(u32) -> QV, def: &dyn Fn(u32) -> u32) -> QStmt {
    let vs = |v: &[QV]| v.iter().map(|x| map_qv(x, f)).collect::<Vec<_>>();
    match s {
        QStmt::Let(i, e) => QStmt::Let(def(*i), map_qe(e, f)),
        QStmt::Store(c, v) => QStmt::Store(*c, map_qv(v, f)),
        QStmt::If(c, a, b) => QStmt::If(
            map_cond(c, f),
            a.iter().map(|x| map_stmt(x, f, def)).collect(),
            b.iter().map(|x| map_stmt(x, f, def)).collect(),
        ),
        QStmt::Print { label, atoms } => QStmt::Print {
            label: label.clone(),
            atoms: atoms
                .iter()
                .map(|a| match a {
                    QAtom::F(v) => QAtom::F(map_qv(v, f)),
                    a => a.clone(),
                })
                .collect(),
        },
        QStmt::HostSend { hash, atoms } => QStmt::HostSend {
            hash: *hash,
            atoms: vs(atoms),
        },
        QStmt::Sched { delay, target, pay } => QStmt::Sched {
            delay: *delay,
            target: *target,
            pay: vs(pay),
        },
        QStmt::Clear(d) => QStmt::Clear(*d),
        QStmt::Flush(d) => QStmt::Flush(*d),
        QStmt::SetMs { delay, ms } => QStmt::SetMs {
            delay: *delay,
            ms: map_qv(ms, f),
        },
        QStmt::SetSamples { delay, v } => QStmt::SetSamples {
            delay: *delay,
            v: map_qv(v, f),
        },
        QStmt::SetInc { cell, f: x } => QStmt::SetInc {
            cell: *cell,
            f: map_qv(x, f),
        },
        QStmt::LineSet { cell, v, ms } => QStmt::LineSet {
            cell: *cell,
            v: map_qv(v, f),
            ms: ms.as_ref().map(|m| map_qv(m, f)),
        },
        QStmt::LineStop(c) => QStmt::LineStop(*c),
        QStmt::SetBits { cell, bits } => QStmt::SetBits {
            cell: *cell,
            bits: *bits,
        },
        QStmt::Call { proc, args } => QStmt::Call {
            proc: *proc,
            args: vs(args),
        },
    }
}

/// The statements of `b` with `If` = 1 + its arms (a `Call` counts 1).
fn qsize(b: &[QStmt]) -> usize {
    b.iter()
        .map(|s| match s {
            QStmt::If(_, a, c) => 1 + qsize(a) + qsize(c),
            _ => 1,
        })
        .sum()
}

fn count_calls(b: &[QStmt], sites: &mut [u32]) {
    for s in b {
        match s {
            QStmt::Call { proc, .. } => sites[*proc as usize] += 1,
            QStmt::If(_, a, c) => {
                count_calls(a, sites);
                count_calls(c, sites);
            }
            _ => {}
        }
    }
}

/// The flat size of proc `p` (every call expanded), memoised; saturating.
fn proc_flat_size(p: usize, procs: &[QProc], memo: &mut Vec<Option<u64>>) -> u64 {
    if let Some(v) = memo[p] {
        return v;
    }
    let v = body_flat_size(&procs[p].body, procs, memo);
    memo[p] = Some(v);
    v
}

fn body_flat_size(b: &[QStmt], procs: &[QProc], memo: &mut Vec<Option<u64>>) -> u64 {
    let mut n: u64 = 0;
    for s in b {
        let k = match s {
            QStmt::Call { proc, .. } => proc_flat_size(*proc as usize, procs, memo),
            QStmt::If(_, a, c) => 1u64
                .saturating_add(body_flat_size(a, procs, memo))
                .saturating_add(body_flat_size(c, procs, memo)),
            _ => 1,
        };
        n = n.saturating_add(k);
    }
    n
}

/// `b` with every call to a proc `keep` rejects spliced in (its final form, `fin`), the callee's locals renamed to
/// fresh caller locals from `next` and its parameters replaced by the call's arguments.
fn splice(
    b: &[QStmt],
    procs: &[QProc],
    keep: &dyn Fn(usize) -> bool,
    fin: &mut Vec<Option<QProc>>,
    next: &mut u32,
) -> Vec<QStmt> {
    let mut out = Vec::with_capacity(b.len());
    for s in b {
        match s {
            QStmt::Call { proc, args } if !keep(*proc as usize) => {
                let q = final_proc(*proc as usize, procs, keep, fin);
                let base = *next;
                let np = q.nparams;
                let a = args.clone();
                let f = move |i: u32| {
                    if i < np {
                        a[i as usize].clone()
                    } else {
                        QV::L(base + (i - np))
                    }
                };
                let def = move |i: u32| base + (i - np);
                for x in &q.body {
                    out.push(map_stmt(x, &f, &def));
                }
                *next += q.nlocals - np;
            }
            QStmt::If(c, x, y) => {
                let x2 = splice(x, procs, keep, fin, next);
                let y2 = splice(y, procs, keep, fin, next);
                out.push(QStmt::If(c.clone(), x2, y2));
            }
            s => out.push(s.clone()),
        }
    }
    out
}

/// Proc `p` with every call `keep` rejects spliced in (memoised in `fin`).
fn final_proc(
    p: usize,
    procs: &[QProc],
    keep: &dyn Fn(usize) -> bool,
    fin: &mut Vec<Option<QProc>>,
) -> QProc {
    if let Some(q) = &fin[p] {
        return q.clone();
    }
    let mut next = procs[p].nlocals;
    let body = splice(&procs[p].body, procs, keep, fin, &mut next);
    let q = QProc {
        nparams: procs[p].nparams,
        nlocals: next,
        body,
    };
    fin[p] = Some(q.clone());
    q
}

/// Locals renumbered in definition order (the form two bodies are compared in), as text (bit-exact for every
/// float a statement carries, NaN included).
fn canon_text(b: &[QStmt]) -> String {
    fn walk(b: &[QStmt], m: &mut HashMap<u32, u32>, out: &mut Vec<QStmt>) {
        for s in b {
            match s {
                QStmt::Let(i, e) => {
                    let e2 = {
                        let mr = &*m;
                        map_qe(e, &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX)))
                    };
                    let n = m.len() as u32;
                    m.insert(*i, n);
                    out.push(QStmt::Let(n, e2));
                }
                QStmt::If(c, x, y) => {
                    let c2 = {
                        let mr = &*m;
                        map_cond(c, &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX)))
                    };
                    let mut x2 = Vec::new();
                    walk(x, m, &mut x2);
                    let mut y2 = Vec::new();
                    walk(y, m, &mut y2);
                    out.push(QStmt::If(c2, x2, y2));
                }
                s => {
                    let mr = &*m;
                    out.push(map_stmt(
                        s,
                        &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX)),
                        &|i| i,
                    ));
                }
            }
        }
    }
    let mut m = HashMap::new();
    let mut out = Vec::new();
    walk(b, &mut m, &mut out);
    format!("{:?}", out)
}

/// Cycle 74 (w1-fm10, B77 (b)): the shared form of a plan from pass 0 (`s0`, flat) and pass 1 (`s1`, memo).
fn share_plan(s0: &QSim, s1: &QSim, o0: PassSide, o1: PassSide) -> Result<SharedPlan, String> {
    let internal = |w: &str| {
        format!(
            "control: internal: the shared run-time queue dispatch program {} (cycle 74)",
            w
        )
    };
    let fbits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let tmeta = |t: &QTarget| (t.delay, t.host, t.shape.clone(), t.npay, t.env);
    if fbits(&s0.cells) != fbits(&s1.cells)
        || format!("{:?}", s0.delays) != format!("{:?}", s1.delays)
        || s0.tables.iter().map(|t| fbits(t)).collect::<Vec<_>>()
            != s1.tables.iter().map(|t| fbits(t)).collect::<Vec<_>>()
        || s0.rand_cells != s1.rand_cells
        || o0 != o1
        || s0.targets.len() != s1.targets.len()
        || s0
            .targets
            .iter()
            .zip(&s1.targets)
            .any(|(a, b)| tmeta(a) != tmeta(b))
    {
        return Err(internal(
            "allocated other cells / targets / delays than the flat one",
        ));
    }
    let procs = &s1.memo.as_ref().expect("memo").procs;
    let np = procs.len();
    let mut sites = vec![0u32; np];
    for t in &s1.targets {
        count_calls(&t.body, &mut sites);
    }
    for p in procs {
        count_calls(&p.body, &mut sites);
    }
    let mut fs = vec![None; np];
    let outlined: Vec<bool> = (0..np)
        .map(|p| sites[p] >= 2 && proc_flat_size(p, procs, &mut fs) >= OUTLINE_MIN_STMTS)
        .collect();
    let none = |_: usize| false;
    if !outlined.iter().any(|x| *x) {
        // No shared body: the flat program, bounded exactly as before cycle 74.
        if s0.nstmt > MAX_QUEUE_STMTS {
            return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
        }
        // the check below still runs: every call inlined must give the flat body
        let mut fin = vec![None; np];
        for (t0, t1) in s0.targets.iter().zip(&s1.targets) {
            let mut next = t1.nlocals;
            let e = splice(&t1.body, procs, &none, &mut fin, &mut next);
            if canon_text(&e) != canon_text(&t0.body) {
                return Err(internal("differs from the flat one"));
            }
        }
        return Ok(SharedPlan {
            sbodies: vec![None; s0.targets.len()],
            procs: Vec::new(),
        });
    }
    let keep = |p: usize| outlined[p];
    let mut fin = vec![None; np];
    let mut sb: Vec<(Vec<QStmt>, u32)> = Vec::new();
    for t in &s1.targets {
        let mut next = t.nlocals;
        let b = splice(&t.body, procs, &keep, &mut fin, &mut next);
        sb.push((b, next));
    }
    let ids: Vec<usize> = (0..np).filter(|p| outlined[*p]).collect();
    let newid: HashMap<usize, u32> = ids
        .iter()
        .enumerate()
        .map(|(k, p)| (*p, k as u32))
        .collect();
    let mut out_procs: Vec<QProc> = ids
        .iter()
        .map(|p| final_proc(*p, procs, &keep, &mut fin))
        .collect();
    // Self-check: every call expanded gives pass 0's flat body (before the ids are renumbered).
    {
        let mut fin2 = vec![None; np];
        for (k, t0) in s0.targets.iter().enumerate() {
            let mut next = sb[k].1;
            let e = splice(&sb[k].0, procs, &none, &mut fin2, &mut next);
            if canon_text(&e) != canon_text(&t0.body) {
                return Err(internal("differs from the flat one"));
            }
        }
    }
    fn renum(b: &mut [QStmt], newid: &HashMap<usize, u32>) {
        for s in b.iter_mut() {
            match s {
                QStmt::Call { proc, .. } => *proc = newid[&(*proc as usize)],
                QStmt::If(_, a, c) => {
                    renum(a, newid);
                    renum(c, newid);
                }
                _ => {}
            }
        }
    }
    for (b, _) in sb.iter_mut() {
        renum(b, &newid);
    }
    for q in out_procs.iter_mut() {
        renum(&mut q.body, &newid);
    }
    let size: usize = sb.iter().map(|(b, _)| qsize(b)).sum::<usize>()
        + out_procs.iter().map(|q| qsize(&q.body)).sum::<usize>();
    if size > MAX_QUEUE_STMTS {
        return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
    }
    Ok(SharedPlan {
        sbodies: sb.into_iter().map(Some).collect(),
        procs: out_procs,
    })
}

/// Cycle 46: build the run-time queue plan of a control-only timed patch that the
/// cycle-45 static timed path refused with TIMED_QUEUE_REFUSAL.
pub fn build_queue(patch: &Patch) -> Result<QueuePlan, String> {
    // metro periods: `max(1, period * (sr / 1000))` must be a hv_uint32_t for every
    // sr <= 192 kHz (a creation arg; a run-time period is characterised, not checked).
    for n in &patch.nodes {
        if n.kind == NodeKind::Object && n.name == "metro" {
            if let Some(Arg::Num(v)) = n.args.first() {
                if v.is_finite() && v * 192.0 >= 4294967296.0 {
                    return Err(cerr(n, QUEUE_PERIOD_REFUSAL));
                }
            }
        }
        if n.kind == NodeKind::Placeholder && matches!(n.name.as_str(), "floatatom" | "symbolatom")
        {
            return Err(cerr(n, QUEUE_HOST_REFUSAL));
        }
    }
    let (p, meta, origin) = expand_queue(patch)?;
    let pos: HashMap<usize, usize> = p
        .nodes
        .iter()
        .enumerate()
        .map(|(k, n)| (n.index, k))
        .collect();
    let mut out: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for e in &p.edges {
        out.entry((e.src_node, e.src_outlet))
            .or_default()
            .push((e.dst_node, e.dst_inlet));
    }
    let rank = |i: usize| {
        let (d, k) = meta.get(&i).cloned().unwrap_or((1, vec![i]));
        (std::cmp::Reverse(d), k)
    };
    let mut send_name: HashMap<usize, String> = HashMap::new();
    let mut bus: HashMap<String, Vec<usize>> = HashMap::new();
    // Cycle 55 (B60 step 2): `midiout` stays refused; every `s __hv_<x>out @hv_param` (the MIDI
    // output abstractions' extern sends, quotes [P1]) is a host output call.
    if let Some(n) = p
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Object && n.name == "midiout")
    {
        return Err(cerr(n, MIDIOUT_REFUSAL));
    }
    let mut host_send: HashMap<usize, (u32, u32)> = HashMap::new();
    // Cycle 58 (B60 step 3): the host parameters (extern receives / sends) of the expanded patch.
    let (params, param_recv, param_send) = host_params(&p)?.unwrap_or_default();
    for n in &p.nodes {
        if let Some(h) = host_send_of(n) {
            host_send.insert(n.index, h);
            if let Some(Arg::Sym(s)) = n.args.first() {
                send_name.insert(n.index, s.clone());
            }
        } else if is_send_obj(n) {
            send_name.insert(n.index, qbus_name(n)?);
        } else if is_recv_obj(n) {
            bus.entry(qbus_name(n)?).or_default().push(n.index);
        }
    }
    for v in bus.values_mut() {
        v.sort_by_key(|i| rank(*i));
    }
    let mut senders: HashSet<String> = send_name.values().cloned().collect();
    // `;` remote parts are senders too (their refusal is the dispatch's, B39).
    for n in &p.nodes {
        if is_seq_msg(n) {
            if let Ok(sp) = split_msg(n) {
                senders.extend(sp.remote.into_iter().map(|(r, _)| r));
            }
        }
    }
    // Cycle 54 (B60 step 1): in a patch with a MIDI input object, every receive of one of hvcc's
    // MIDI input receiver names is a HOST receiver (addressed by its hash, `pdlang_send_message`).
    let midi = patch.nodes.iter().any(is_midi_in_obj);
    let mut host_names: Vec<String> = if midi {
        bus.keys()
            .filter(|k| MIDI_IN_RECEIVERS.contains(&k.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    // Cycle 58: every extern receive name is a HOST receiver too (hvcc's hash of the name).
    for (nm, _) in &param_recv {
        if !host_names.contains(nm) {
            host_names.push(nm.clone());
        }
    }
    let host_events: HashSet<String> = param_recv
        .iter()
        .filter(|(_, k)| *k == ExternKind::Event)
        .map(|(nm, _)| nm.clone())
        .collect();
    host_names.sort();
    for n in &p.nodes {
        if is_recv_obj(n) {
            let nm = qbus_name(n)?;
            if !senders.contains(&nm) && !host_names.contains(&nm) {
                return Err(cerr(n, QUEUE_HOST_REFUSAL));
            }
        }
        if n.kind == NodeKind::Object && !is_signal_obj(n) {
            if let Some(why) = refused_reason(n) {
                if why.contains("runtime / host input") && !is_recv_obj(n) {
                    return Err(cerr(n, QUEUE_HOST_REFUSAL));
                }
            }
        }
    }
    let stateful: HashSet<usize> = p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object)
        .filter_map(|n| binop_of(&n.name).map(|op| (n, op)))
        .filter(|(n, op)| {
            binop_always_stateful(*op)
                || p.edges
                    .iter()
                    .any(|e| e.dst_node == n.index && e.dst_inlet == 1)
        })
        .map(|(n, _)| n.index)
        .collect();
    let mut delays = Vec::new();
    let mut delay_of = HashMap::new();
    for n in &p.nodes {
        if n.kind == NodeKind::Object && n.name == "@hv __delay" {
            let ms = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0);
            let ms = c_float_literal(ms);
            let org = origin.get(&n.index).map(|o| o.0).unwrap_or(n.index);
            if !ms.is_finite() {
                return Err(cerr(patch.node(org).unwrap_or(n), TIMED_MS_REFUSAL));
            }
            if (ms.max(0.0) as f64) * 192.0 >= 4294967296.0 {
                return Err(cerr(patch.node(org).unwrap_or(n), QUEUE_PERIOD_REFUSAL));
            }
            delay_of.insert(n.index, delays.len() as u32);
            delays.push(QDelay {
                origin: org,
                init_ms: ms,
                bound: 0,
                flushed: false,
            });
        }
    }
    let mut inits: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "loadbang")
        .map(|n| n.index)
        .collect();
    inits.sort_by_key(|i| rank(*i));
    for i in &inits {
        if p.edges.iter().any(|e| e.dst_node == *i) {
            let n = p.node(*i).expect("loadbang");
            return Err(cerr(
                n,
                "a loadbang with an input (runtime input) is not supported",
            ));
        }
    }
    let rand_init = random_seed_map(patch)?;
    let tab_defs = queue_table_defs(patch)?;
    // Cycle 74 (w1-fm10, B77 (b)): two passes of the SAME generation. Pass 0 = the flat program (as before, bounded
    // by MAX_QUEUE_FLAT_STMTS): every analysis below reads it, every refusal is its own. Pass 1 = MEMO mode: each
    // (node, inlet, message) send generated once as a proc; `share_plan` then outlines the procs reached from two
    // places, checks the shared program against the flat one and bounds it by MAX_QUEUE_STMTS
    // (docs/DESIGN-control-runtime.md section 39).
    type Pass<'q> = (
        QSim<'q>,
        Vec<(usize, u32)>,
        Vec<(usize, u32)>,
        Vec<QEnv>,
        Vec<QSnap>,
    );
    let mut pass0: Option<Pass> = None;
    let mut shared: Option<SharedPlan> = None;
    for pass in 0..2 {
        let mut sim = QSim {
            p: &p,
            pos: pos.clone(),
            out: out.clone(),
            send_name: send_name.clone(),
            host_send: host_send.clone(),
            param_send: param_send.clone(),
            bus: bus.clone(),
            stateful: stateful.clone(),
            origin: origin.clone(),
            cells: Vec::new(),
            cell_of: HashMap::new(),
            pack_cells: HashMap::new(),
            delays: delays.clone(),
            delay_of: delay_of.clone(),
            targets: vec![QTarget::default()],
            tkey: HashMap::new(),
            todo: Vec::new(),
            nloc: 0,
            nstmt: 0,
            sig_cell: HashMap::new(),
            osc_cell: HashMap::new(),
            rand_init: rand_init.clone(),
            rand_cells: Vec::new(),
            line_cell: HashMap::new(),
            bp_cell: HashMap::new(),
            snap_cell: HashMap::new(),
            lop_cell: HashMap::new(),
            phase_cell: HashMap::new(),
            vcf_cell: HashMap::new(),
            tab_defs: tab_defs.clone(),
            tab_idx: HashMap::new(),
            tables: Vec::new(),
            stmt_max: MAX_QUEUE_FLAT_STMTS,
            memo: if pass == 1 {
                Some(QMemo::default())
            } else {
                None
            },
        };
        // Cycle 59 (B67): every message-driven `sig~` / frequency-driven `osc~` (a control edge into it) gets
        // its state cell FIRST, in node order, so it exists even if no dispatch reaches it. Its init value:
        // the sig~'s arg ([P3] [S1]); an osc~'s cell is a placeholder (its i32 increment is written by init).
        let mut sig_cells = Vec::new();
        let mut osc_cells = Vec::new();
        for n in &p.nodes {
            if !q_sig_target(&p, n) {
                continue;
            }
            if q_line_target(&p, n) {
                // Cycle 63 (B70): sLine_init: n = 0, x = m = t = 0 ([L3]).
                let c = sim.cells.len() as u32;
                sim.cells.extend([0.0f32; 4]);
                sim.line_cell.insert(n.index, c);
                continue;
            }
            if q_bp_target(&p, n) {
                // Cycle 63 (B70): b0 a1 a2 placeholders (init writes the loadbang chain's values); q is the
                // creation arg (default 1, [B1] `@hv_arg $2 q float 1`) through `[max 0.001]`.
                let q = match n.args.get(1) {
                    None => 1.0f32,
                    Some(a) => match a.as_num() {
                        Some(v) => c_float_literal(v),
                        None => {
                            return Err(cerr(n, "a `bp~` q that is not a number is not supported"))
                        }
                    },
                };
                let fc = match n.args.first() {
                    None => 22050.0f32,
                    Some(a) => match a.as_num() {
                        Some(v) => c_float_literal(v),
                        None => {
                            return Err(cerr(n, "a `bp~` fc that is not a number is not supported"))
                        }
                    },
                };
                let c = sim.cells.len() as u32;
                sim.cells.extend([0.0f32, 0.0, 0.0, fc]);
                sim.bp_cell
                    .insert(n.index, (c, q.max(c_float_literal(0.001))));
                continue;
            }
            if q_lop_target(&p, n) {
                // Cycle 68 (w1-fm4, Rule D): gain / b placeholders (init writes the loadbang chain's values) and the
                // stored cutoff: `[f $1]` holds the creation fc ([L1] `@hv_arg $1 fc float 22050`, [L2] `... fc float 0`).
                let dflt = if n.name == "lop~" { 22050.0 } else { 0.0 };
                let fc = match n.args.first() {
                    None => dflt,
                    Some(a) => match a.as_num() {
                        Some(v) => c_float_literal(v),
                        None => {
                            return Err(cerr(
                                n,
                                &format!(
                                    "a `{}` cutoff that is not a number is not supported",
                                    n.name
                                ),
                            ))
                        }
                    },
                };
                let c = sim.cells.len() as u32;
                sim.cells.extend([0.0f32, 0.0, fc]);
                sim.lop_cell.insert(n.index, c);
                continue;
            }
            if q_vcf_target(&p, n) {
                // Cycle 69 (w1-fm5): the vcf~'s three k-rate values, initialised to the creation q's folded loadbang
                // chain (`f $1` = $1, default 0, quotes fm5-cycle69 [V1]), then the stored q of its `[f $1]`.
                let q = match n.args.first() {
                    None => 0.0,
                    Some(a) => match a.as_num() {
                        Some(v) => c_float_literal(v),
                        None => {
                            return Err(cerr(n, "a `vcf~` q that is not a number is not supported"))
                        }
                    },
                };
                let v = vcf_q_values(q);
                let c = sim.cells.len() as u32;
                sim.cells.extend([v[0], v[1], v[2], q]);
                sim.vcf_cell.insert(n.index, c);
                continue;
            }
            if q_osc_phase_target(&p, n) {
                // Cycle 68 (w1-fm4, Rule E): a signal-frequency osc~'s phase cells (bits, pending flag), both 0.
                let c = sim.cells.len() as u32;
                sim.cells.extend([0.0f32, 0.0]);
                sim.phase_cell.insert(n.index, c);
                continue;
            }
            if n.name == "sig~" {
                let k = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0);
                let c = sim.cell(n.index, c_float_literal(k));
                sim.sig_cell.insert(n.index, c);
                sig_cells.push((n.index, c));
            } else {
                let c = sim.cell(n.index, 0.0);
                sim.osc_cell.insert(n.index, c);
                osc_cells.push((n.index, c));
                if q_has_phase_edge(&p, n) {
                    // Cycle 68 (w1-fm4, Rule E (b)): a k-rate osc~'s phase cells (bits, pending flag), both 0.
                    let pc = sim.cells.len() as u32;
                    sim.cells.extend([0.0f32, 0.0]);
                    sim.phase_cell.insert(n.index, pc);
                }
            }
        }
        // Cycle 67 (w1-fm3, Rule C): each queue-lowered snapshot~'s armed cell (0 = __HV_SAMPLE_NULL, sSample_init
        // [S2]), appended after every earlier cell. A snapshot~ the queue does not lower keeps its refusal.
        let snap_nodes: Vec<&Node> = p.nodes.iter().filter(|n| q_snap_node(&p, n)).collect();
        if !snap_nodes.is_empty()
            && p.nodes
                .iter()
                .any(|n| n.kind == NodeKind::Object && n.name == "env~")
        {
            return Err(cerr(snap_nodes[0], QUEUE_SNAP_ENV_REFUSAL));
        }
        for n in &snap_nodes {
            let c = sim.cells.len() as u32;
            sim.cells.push(0.0);
            sim.snap_cell.insert(n.index, c);
        }
        let mut body = Vec::new();
        for i in &inits {
            sim.emit(*i, 0, &[QAtom::Bang], &mut body, 0)?;
        }
        sim.targets[0].body = body;
        sim.targets[0].nlocals = sim.nloc;
        // Cycle 54: one HOST target per (host receiver, float count 1..=HOST_MAX_FLOATS): the message's
        // floats go out of every receiver of the name, in hvcc's receiver order (the bus order, as an
        // in-patch `s`), at the message's own ts (Heavy_NAME.cpp scheduleMessageForReceiver, [Q3]).
        for name in &host_names {
            let h = hv_hash_str(name);
            let rs = sim.bus.get(name).cloned().unwrap_or_default();
            // Cycle 58: an `@hv_event` receiver also takes a BANG from the host (n = 0 atoms:
            // hv_sendBangToReceiver, [H2] [H3]); every other host receiver keeps 1..=4 floats.
            let k0 = if host_events.contains(name) { 0 } else { 1 };
            for k in k0..=HOST_MAX_FLOATS {
                if sim.targets.len() >= MAX_QUEUE_TARGETS {
                    return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
                }
                sim.nloc = 0;
                let mut body = Vec::new();
                let mut msg = Vec::new();
                for j in 0..k {
                    let l = sim.nloc;
                    sim.nloc += 1;
                    body.push(QStmt::Let(l, QE::Pay(j)));
                    msg.push(QAtom::F(QV::L(l)));
                }
                if k == 0 {
                    msg.push(QAtom::Bang);
                }
                for r in &rs {
                    sim.emit(*r, 0, &msg, &mut body, 0)?;
                }
                sim.targets.push(QTarget {
                    delay: None,
                    host: Some(h),
                    shape: if k == 0 {
                        vec![QShape::B]
                    } else {
                        vec![QShape::F; k as usize]
                    },
                    npay: k,
                    nlocals: sim.nloc,
                    body,
                    env: None,
                    ..QTarget::default()
                });
            }
        }
        // Cycle 64 (B70): one target per `env~` (quotes fire2-cycle64 [E6] [Q4]): the scheduled float leaves
        // the env~'s outlet synchronously into every receiver (its `sEnv_<id>_sendMessage`), with the message's
        // own ts. Ordered as hvcc's signal functions ([Q5]), so equal-stamp messages queue in that order.
        let env_nodes: Vec<&Node> = p
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "env~")
            .collect();
        let mut envs: Vec<QEnv> = Vec::new();
        if !env_nodes.is_empty() {
            for node in snapshot_signal_order(&p, &env_nodes) {
                let n = p.node(node).expect("env~ node");
                let (window, period) = env_args(n)?;
                if sim.targets.len() >= MAX_QUEUE_TARGETS {
                    return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
                }
                sim.nloc = 0;
                let mut body = Vec::new();
                let l = sim.nloc;
                sim.nloc += 1;
                body.push(QStmt::Let(l, QE::Pay(0)));
                sim.emit(node, 0, &[QAtom::F(QV::L(l))], &mut body, 0)?;
                let t = sim.targets.len() as u32;
                sim.targets.push(QTarget {
                    shape: vec![QShape::F],
                    npay: 1,
                    nlocals: sim.nloc,
                    body,
                    env: Some(envs.len() as u32),
                    ..QTarget::default()
                });
                envs.push(QEnv {
                    node,
                    window,
                    period,
                    target: t,
                });
            }
        }
        // Cycle 67 (w1-fm3, Rule C): one target per queue-lowered snapshot~ ([S2]: its float leaves the outlet into
        // every receiver), in hvcc's signal order (snapshot_signal_order; equal-stamp FIFO [M1]). Nested patches: the
        // order across sub-graphs is checked by slice0 (HvGraphs) or refused there.
        let mut snaps: Vec<QSnap> = Vec::new();
        for node in snapshot_signal_order(&p, &snap_nodes) {
            if sim.targets.len() >= MAX_QUEUE_TARGETS {
                return Err(format!("control: {}", QUEUE_SIZE_REFUSAL));
            }
            sim.nloc = 0;
            let mut body = Vec::new();
            let l = sim.nloc;
            sim.nloc += 1;
            body.push(QStmt::Let(l, QE::Pay(0)));
            sim.emit(node, 0, &[QAtom::F(QV::L(l))], &mut body, 0)?;
            let t = sim.targets.len() as u32;
            sim.targets.push(QTarget {
                shape: vec![QShape::F],
                npay: 1,
                nlocals: sim.nloc,
                body,
                ..QTarget::default()
            });
            let cell = *sim.snap_cell.get(&node).expect("snapshot~ cell");
            snaps.push(QSnap {
                node,
                cell,
                target: t,
            });
        }
        while let Some(t) = sim.todo.pop() {
            sim.nloc = 0;
            let tg = sim.targets[t as usize].clone();
            let d = tg.delay.expect("delay target") as usize;
            let dnode = p
                .nodes
                .iter()
                .find(|n| sim.delay_of.get(&n.index) == Some(&(d as u32)))
                .expect("delay node")
                .index;
            let mut body = Vec::new();
            let mut msg = Vec::new();
            let mut j = 0u32;
            for s in &tg.shape {
                match s {
                    QShape::B => msg.push(QAtom::Bang),
                    QShape::S(x) => msg.push(QAtom::Sym(x.clone())),
                    QShape::F => {
                        let l = sim.nloc;
                        sim.nloc += 1;
                        body.push(QStmt::Let(l, QE::Pay(j)));
                        msg.push(QAtom::F(QV::L(l)));
                        j += 1;
                    }
                }
            }
            sim.emit(dnode, 0, &msg, &mut body, 0)?;
            sim.targets[t as usize].body = body;
            sim.targets[t as usize].nlocals = sim.nloc;
        }
        if pass == 0 {
            pass0 = Some((sim, sig_cells, osc_cells, envs, snaps));
        } else {
            let p0 = pass0.as_ref().expect("pass 0");
            shared = Some(share_plan(
                &p0.0,
                &sim,
                (&p0.1, &p0.2, &p0.3, &p0.4),
                (&sig_cells, &osc_cells, &envs, &snaps),
            )?);
        }
    }
    let (sim, sig_cells, osc_cells, envs, snaps) = pass0.expect("pass 0");
    let shared = shared.expect("pass 1");
    let mut targets = sim.targets;
    for (t, sb) in targets.iter_mut().zip(shared.sbodies) {
        if let Some((b, nl)) = sb {
            t.sbody = Some(b);
            t.snlocals = nl;
        }
    }
    let targets = targets;
    let mut delays = sim.delays;
    let nd = delays.len();
    // A flushed message must not reach its own delay (HvControlDelay.c:37-41).
    for (di, dl) in delays.iter().enumerate() {
        if dl.flushed
            && targets
                .iter()
                .filter(|t| t.delay == Some(di as u32))
                .any(|t| touches_delay(&targets, &t.body, di as u32, 0))
        {
            let n = patch.node(dl.origin).expect("delay origin");
            return Err(cerr(n, QUEUE_FLUSH_REFUSAL));
        }
    }
    // The pending bound per delay: a fixed point over every body. Cycle 48 (B48): a
    // delay the count cannot bound may get a TIMING bound (`timing_bound`: a delay fed
    // only by one constant-period self-rearming delay); it then holds that value.
    let mut timed: HashMap<usize, u32> = HashMap::new();
    // Cycle 75 (w1-fm11): Rule P's exclusive `__if` gate pairs and the cells the signal side writes or initialises
    // (DESIGN-control-runtime section 40).
    let mut ext: HashSet<u32> = HashSet::new();
    let span = |out: &mut HashSet<u32>, c: u32, w: u32| {
        for i in 0..w {
            out.insert(c + i);
        }
    };
    for (_, c) in sig_cells.iter().chain(osc_cells.iter()) {
        span(&mut ext, *c, 1);
    }
    for c in sim.line_cell.values() {
        span(&mut ext, *c, 4);
    }
    for c in sim.bp_cell.values() {
        span(&mut ext, c.0, 3);
    }
    for c in sim.lop_cell.values() {
        span(&mut ext, *c, 3);
    }
    for c in sim.phase_cell.values() {
        span(&mut ext, *c, 2);
    }
    for c in sim.vcf_cell.values() {
        span(&mut ext, *c, 4);
    }
    for c in &sim.rand_cells {
        span(&mut ext, *c, 1);
    }
    for s in &snaps {
        span(&mut ext, s.cell, 1);
    }
    let gates: HashSet<u32> = sim
        .cell_of
        .iter()
        .filter(|(n, c)| {
            !ext.contains(c) && sim.p.node(**n).map(|x| x.name == HV_IF).unwrap_or(false)
        })
        .map(|(_, c)| *c)
        .collect();
    let pairs = exclusive_pairs(&targets, &sim.cells, &gates);
    // Cycle 76 (w1-fm12): Rule I's declared ranges (receiver hash -> [min, max] of every PARAMETER_IN entry with a
    // finite range); cycle 79: the default (the host contract), None only under the internal opt-out
    // PDLANG_ASSUME_PARAM_RANGE=0 (Rule I is not called).
    let ranges: Option<HashMap<u32, (f32, f32)>> = if assume_param_range() {
        Some(
            params
                .iter()
                .filter(|p| {
                    p.ptype == 0 && p.min.is_finite() && p.max.is_finite() && p.min <= p.max
                })
                .map(|p| (p.hash, (p.min, p.max)))
                .collect(),
        )
    } else {
        None
    };
    let mut bound;
    let mut converged;
    // Cycle 77 (w1-fm13): Some(TIMED_SR_FLOOR_HZ) iff Rule T admitted a delay (its bound holds for sr >= the floor).
    let mut sr_floor: Option<f64> = None;
    'proof: loop {
        bound = vec![0u32; nd];
        converged = false;
        for (d, b) in &timed {
            bound[*d] = *b;
        }
        for _ in 0..(9 * nd + 2) {
            let mut hi = bound.clone();
            for (ti, t) in targets.iter().enumerate() {
                let mut st = if ti == 0 { vec![0; nd] } else { bound.clone() };
                if let Some(d) = t.delay {
                    st[d as usize] = st[d as usize].saturating_sub(1);
                }
                if pend_walk(&targets, &t.body, &mut st, &mut hi, 0).is_err() {
                    hi = vec![u32::MAX; nd];
                    break;
                }
            }
            for (d, b) in &timed {
                if hi[*d] != u32::MAX {
                    hi[*d] = *b;
                }
            }
            if let Some(d) = (0..nd).find(|d| hi[*d] > HV_DELAY_SLOTS as u32) {
                if hi[d] != u32::MAX && !timed.contains_key(&d) {
                    if let Some(b) = timing_bound(&targets, &sim.cells, &delays, d, &pairs)
                        .or_else(|| {
                            timing_bound_rel(&targets, &sim.cells, &delays, d, &pairs, &ext)
                        })
                        .or_else(|| match &ranges {
                            // Cycle 76 (w1-fm12): Rule I, only with the internal switch ON.
                            Some(r) => timing_bound_range(
                                &targets, &sim.cells, &delays, d, &pairs, &ext, r,
                            ),
                            None => None,
                        })
                        .or_else(|| match &ranges {
                            // Cycle 77 (w1-fm13): Rule T, only with the internal switch ON; its bound holds for
                            // sr >= TIMED_SR_FLOOR_HZ, recorded in QueuePlan::sr_floor.
                            Some(r) => {
                                let b = timing_bound_feeder(
                                    &targets, &sim.cells, &delays, d, &pairs, &ext, r,
                                );
                                if b.is_some() {
                                    sr_floor = Some(TIMED_SR_FLOOR_HZ);
                                }
                                b
                            }
                            None => None,
                        })
                        .or_else(|| match &ranges {
                            // Cycle 78 (w1-fm14): T4, only with the internal switch ON; its bound holds for
                            // sr >= TIMED_SR_FLOOR_HZ when a metro spaces the resets (recorded in QueuePlan::sr_floor).
                            Some(r) => {
                                let b = timing_bound_count(
                                    &targets, &sim.cells, &delays, d, &pairs, &ext, r,
                                );
                                if let Some((_, true)) = b {
                                    sr_floor = Some(TIMED_SR_FLOOR_HZ);
                                }
                                b.map(|(n, _)| n)
                            }
                            None => None,
                        })
                    {
                        timed.insert(d, b);
                        continue 'proof;
                    }
                }
                let n = patch.node(delays[d].origin).expect("delay origin");
                return Err(cerr(n, QUEUE_SLOTS_REFUSAL));
            }
            if hi == bound {
                converged = true;
                break;
            }
            bound = hi;
        }
        break;
    }
    if !converged {
        return Err(format!("control: {}", QUEUE_SLOTS_REFUSAL));
    }
    for (d, b) in bound.iter().enumerate() {
        delays[d].bound = *b;
    }
    let nflush = delays.iter().filter(|d| d.flushed).count();
    let host_nodes = if targets.iter().any(|t| t.host.is_some()) {
        HOST_NODES
    } else {
        0
    };
    // Cycle 64: one node per env~ (at most one of its messages is pending: it is stamped at or before the next
    // frame and dispatched before that frame's signal, [Q2], so the next window cannot complete first).
    let capacity = (HV_DELAY_SLOTS * nd + 1 + nflush) as u32
        + host_nodes
        + envs.len() as u32
        + snaps.len() as u32;
    let max_pay = targets.iter().map(|t| t.npay).max().unwrap_or(0);
    let mut line_cells: Vec<(usize, u32)> = sim.line_cell.iter().map(|(n, c)| (*n, *c)).collect();
    line_cells.sort_unstable();
    let mut bp_cells: Vec<(usize, u32)> = sim.bp_cell.iter().map(|(n, c)| (*n, c.0)).collect();
    bp_cells.sort_unstable();
    let mut rand_cells = sim.rand_cells.clone();
    rand_cells.sort_unstable();
    let mut lop_cells: Vec<(usize, u32)> = sim.lop_cell.iter().map(|(n, c)| (*n, *c)).collect();
    lop_cells.sort_unstable();
    let mut phase_cells: Vec<(usize, u32)> = sim.phase_cell.iter().map(|(n, c)| (*n, *c)).collect();
    phase_cells.sort_unstable();
    let mut vcf_cells: Vec<(usize, u32)> = sim.vcf_cell.iter().map(|(n, c)| (*n, *c)).collect();
    vcf_cells.sort_unstable();
    let phasor_nodes: Vec<usize> = osc_cells
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| p.node(*n).map(|x| x.name == "phasor~").unwrap_or(false))
        .collect();
    Ok(QueuePlan {
        cells: sim.cells,
        delays,
        targets,
        capacity,
        max_pay,
        host_nodes,
        params,
        sig_cells,
        osc_cells,
        phasor_nodes,
        rand_cells,
        line_cells,
        bp_cells,
        envs,
        snaps,
        lop_cells,
        phase_cells,
        vcf_cells,
        tables: sim.tables,
        procs: shared.procs,
        sr_floor,
    })
}

/// Cycle 73 (w1-fm9): the control tables of a queue patch by name ([`table_defs`]; only when the patch uses
/// control tables, so every earlier queue patch builds nothing new). A table shape [`table_defs`] refuses keeps
/// its refusal.
fn queue_table_defs(patch: &Patch) -> Result<HashMap<String, Vec<f32>>, String> {
    if !uses_control_tables(patch) {
        return Ok(HashMap::new());
    }
    Ok(table_defs(patch)?
        .into_iter()
        .map(|d| (d.name, d.init))
        .collect())
}

/// Cycle 73 (w1-fm9): does the queue expansion splice libs/pd/tabread.pd for `n`? A `tabread` whose single
/// creation-arg table is declared ([`table_resolves`]) in a patch with no `tabwrite` (a written table is not
/// read-only); every other `tabread` keeps QUEUE_OBJ_REFUSAL unexpanded (B26).
fn queue_tabread(p: &Patch, n: &Node, defs: &[TableDef]) -> bool {
    n.kind == NodeKind::Object
        && n.name == "tabread"
        && table_resolves(n, defs)
        && !p
            .nodes
            .iter()
            .any(|m| m.kind == NodeKind::Object && m.name == "tabwrite")
}

#[cfg(test)]
mod queue_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const HV: &str = "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control";

    fn read(p: &str) -> String {
        std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {}", p, e))
    }
    fn ev(p: &str) -> String {
        format!("{}/../harness/evidence/{}", env!("CARGO_MANIFEST_DIR"), p)
    }
    fn qplan(pd: &str) -> QueuePlan {
        let p = ControlPlan::build(&parse_patch(pd).expect("parses"))
            .expect("lowers")
            .expect("engaged");
        assert!(p.timed.is_none() && p.dispatches.is_empty() && p.root_ops.is_empty());
        p.queue.expect("a queue plan")
    }
    fn qerr(pd: &str) -> String {
        ControlPlan::build(&parse_patch(pd).expect("parses")).expect_err("refused")
    }

    /// printf("%g") of a float promoted to double.
    fn fmt_g(v: f32) -> String {
        let x = v as f64;
        if x == 0.0 {
            return if x.is_sign_negative() {
                "-0".into()
            } else {
                "0".into()
            };
        }
        let e = format!("{:.5e}", x);
        let (m, ex) = e.split_once('e').unwrap();
        let ex: i32 = ex.parse().unwrap();
        let trim = |s: &str| -> String {
            if s.contains('.') {
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            } else {
                s.to_string()
            }
        };
        if !(-4..6).contains(&ex) {
            format!(
                "{}e{}{:02}",
                trim(m),
                if ex < 0 { '-' } else { '+' },
                ex.abs()
            )
        } else {
            trim(&format!("{:.*}", (5 - ex) as usize, x))
        }
    }

    /// The shim's text (harness/pdlang_print_shim.c) of the reference run.
    fn lines(q: &QueuePlan, sr: f64, samples: u64) -> Vec<String> {
        q.run(sr, samples).iter().map(|e| fmt_line(e, sr)).collect()
    }

    // ---- cycle 74 (w1-fm10, B77 (b)): shared dispatch bodies (DESIGN-control-runtime section 39) ----------------

    fn lines_flat(q: &QueuePlan, sr: f64, samples: u64) -> Vec<String> {
        q.run_flat(sr, samples)
            .iter()
            .map(|e| fmt_line(e, sr))
            .collect()
    }

    /// The probes of harness/evidence/fm10-cycle74/probes: their hand-written goldens (= hvcc native + emcc, phase A)
    /// from the SHARED program and from the flat one; each probe's receiver is reached from two places, so the plan
    /// has at least one outlined body.
    #[test]
    fn share74_probes_match_goldens_shared_and_flat() {
        for stem in [
            "p74d_two_metros_one_receiver_same_instant",
            "p74b_tbb_same_send_twice",
            "p74c_del_metro_shared_body_rearm",
        ] {
            let q = qplan(&read(&ev(&format!("fm10-cycle74/probes/{}.pd", stem))));
            let g: Vec<String> = read(&ev(&format!("fm10-cycle74/probes/{}.golden.txt", stem)))
                .lines()
                .map(|s| s.to_string())
                .collect();
            assert!(q.n_procs() > 0, "{}: no shared body", stem);
            assert!(q.targets.iter().all(|t| t.sbody.is_some()), "{}", stem);
            assert_eq!(lines(&q, 48000.0, 1024), g, "{} shared", stem);
            assert_eq!(lines_flat(&q, 48000.0, 1024), g, "{} flat", stem);
        }
    }

    /// The negative n74 (a golden in which each call restarts from the dispatch's initial state) is NOT what the
    /// shared program prints.
    #[test]
    fn share74_negative_differs() {
        let stem = "n74_tbb_shared_body_state_not_kept";
        let q = qplan(&read(&ev(&format!("fm10-cycle74/probes/{}.pd", stem))));
        let g: Vec<String> = read(&ev(&format!("fm10-cycle74/probes/{}.golden.txt", stem)))
            .lines()
            .map(|s| s.to_string())
            .collect();
        assert_ne!(lines(&q, 48000.0, 1024), g);
    }

    /// A queue patch with no send reached from two places keeps the flat plan exactly (no proc, no sbody): its IR is
    /// the pre-cycle-74 IR.
    #[test]
    fn share74_no_repeated_send_keeps_flat_plan() {
        let q = qplan(
            "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 5;\n#X obj 10 70 print X;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert_eq!(q.n_procs(), 0, "{:#?}", q.procs);
        assert!(q.targets.iter().all(|t| t.sbody.is_none()));
    }

    /// `levels` x `t b b` after `metro 1000` (the queue path): each tick's flat program holds 2^levels prints.
    fn doubling_chain(levels: usize) -> String {
        let mut s = String::from(
            "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1000;\n",
        );
        for i in 0..levels {
            s += &format!("#X obj 10 {} t b b;\n", 70 + 30 * i);
        }
        s += "#X obj 10 900 print D;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        for i in 0..levels {
            let next = if i + 1 < levels { i + 3 } else { levels + 2 };
            s += &format!(
                "#X connect {} 1 {} 0;\n#X connect {} 0 {} 0;\n",
                i + 2,
                next,
                i + 2,
                next
            );
        }
        s
    }

    /// A program over the old 50 000-statement bound flat (2 ticks' bodies of 2^16 = 65 536 prints each) but small
    /// shared now lowers, and runs exactly as the flat one: 65 536 `D: bang` at 0 ms.
    #[test]
    fn share74_flat_over_old_bound_lowers_shared() {
        let q = qplan(&doubling_chain(16));
        assert!(q.n_procs() >= 15, "procs {}", q.n_procs());
        let shared: usize = q
            .targets
            .iter()
            .map(|t| qsize(t.sbody.as_ref().expect("sbody")))
            .sum::<usize>()
            + q.procs.iter().map(|p| qsize(&p.body)).sum::<usize>();
        assert!(shared < 400, "shared size {}", shared);
        let a = lines(&q, 48000.0, 100);
        assert_eq!(a.len(), 65536);
        assert!(a.iter().all(|l| l == "[@ 0.000] D: bang"));
        assert_eq!(lines_flat(&q, 48000.0, 100), a);
    }

    /// The flat program the analyses walk stays bounded: 2^21 prints (> MAX_QUEUE_FLAT_STMTS) keep the size
    /// refusal.
    #[test]
    fn share74_flat_bound_still_refused() {
        let e = qerr(&doubling_chain(21));
        assert!(e.contains(QUEUE_SIZE_REFUSAL), "{}", e);
    }
    fn fmt_line(e: &(u32, String, Vec<TVal>), sr: f64) -> String {
        let (ts, l, v) = e;
        let a: Vec<String> = v
            .iter()
            .map(|a| match a {
                TVal::Bang => "bang".to_string(),
                TVal::F(f) => fmt_g(*f),
                TVal::S(s) => s.clone(),
            })
            .collect();
        format!(
            "[@ {:.3}] {}: {}",
            (1000.0 * *ts as f64 / sr) as f32,
            l,
            a.join(" ")
        )
    }
    fn golden(p: &str) -> Vec<String> {
        read(p).lines().map(|s| s.to_string()).collect()
    }

    #[test]
    fn fmt_g_matches_printf() {
        assert_eq!(fmt_g(100.0), "100");
        assert_eq!(fmt_g(0.2), "0.2");
        assert_eq!(fmt_g(1.0 / 48.0), "0.0208333");
        assert_eq!(fmt_g(1e6), "1e+06");
        assert_eq!(fmt_g(1.5e-5), "1.5e-05");
    }

    /// The four cycle-46 targets: the reference run of the plan equals hvcc's golden
    /// (test_metro 100 x 1024 samples; the others 1 x 1024).
    #[test]
    fn targets_match_goldens() {
        for (pd, g, iters) in [
            (
                format!("{}/test-metro.pd", HV),
                format!("{}/test-metro.golden.txt", HV),
                100u64,
            ),
            (
                format!("{}/test-line.pd", HV),
                format!("{}/test-line.golden.txt", HV),
                1,
            ),
            (
                ev("timedmodel-cycle44/probes/t2_metro_stopped_by_del_timer.pd"),
                ev("timedmodel-cycle44/probes/t2_metro_stopped_by_del_timer.golden.txt"),
                1,
            ),
            (
                ev("judge-probes-cycle44/probes/j12_metro_stop_pipe_del_trunc.pd"),
                ev("judge-probes-cycle44/probes/j12_metro_stop_pipe_del_trunc.golden.txt"),
                1,
            ),
        ] {
            let q = qplan(&read(&pd));
            assert_eq!(lines(&q, 48000.0, iters * 1024), golden(&g), "{}", pd);
        }
    }

    /// Equal timestamps are FIFO by insertion (HvMessageQueue.c:82-122): each metro
    /// tick schedules `del 1` A then B; a `del 0` scheduled by A's dispatch runs
    /// after B (it is inserted after every node with ts <= its own).
    #[test]
    fn fifo_ties_insertion_order() {
        let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
            #X obj 10 70 t b b;\n#X obj 10 100 del 1;\n#X obj 90 100 del 1;\n#X obj 10 130 t b b;\n\
            #X obj 10 160 print A;\n#X obj 90 160 print B;\n#X obj 170 160 del 0;\n#X obj 170 190 print C;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 2 0 4 0;\n\
            #X connect 3 0 5 0;\n#X connect 5 1 6 0;\n#X connect 5 0 8 0;\n#X connect 4 0 7 0;\n\
            #X connect 8 0 9 0;\n";
        let q = qplan(pd);
        let t: Vec<(u32, String)> = q
            .run(48000.0, 1000)
            .into_iter()
            .map(|(ts, l, _)| (ts, l))
            .collect();
        let want: Vec<(u32, String)> = [48u32, 528]
            .iter()
            .flat_map(|ts| ["A", "B", "C"].iter().map(move |l| (*ts, l.to_string())))
            .collect();
        assert_eq!(t, want);
    }

    /// A metro re-arms itself from its own dispatch forever; the queue never holds
    /// more than its compile-time capacity (8 x delays + 1), and a 10 ms metro at
    /// 48 kHz ticks every 480 samples for any render length.
    #[test]
    fn rearm_and_capacity() {
        let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
            #X obj 10 70 print tick;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let q = qplan(pd);
        assert_eq!(q.delays.len(), 1);
        assert_eq!(q.capacity, 9);
        assert_eq!(q.delays[0].bound, 1);
        let n = 48000u64 * 30;
        let t = q.run(48000.0, n);
        assert_eq!(t.len() as u64, n.div_ceil(480));
        assert!(t.iter().enumerate().all(|(i, e)| e.0 == 480 * i as u32));
        assert!(q.max_in_use(48000.0, n) <= q.capacity);
    }

    /// A `pipe` fed by a metro can accumulate without bound: refused at compile
    /// time (never a run-time overflow), keeping the cycle-45 text as the prefix.
    #[test]
    fn capacity_refused_at_compile_time() {
        let pd = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1;\n\
            #X obj 10 70 pipe 100;\n#X obj 10 100 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
        let e = qerr(pd);
        assert!(e.contains(TIMED_QUEUE_REFUSAL), "{}", e);
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        // 2 pending (j12's `7 \, 8` into `pipe 3`) is fine
        let q = qplan(&read(&ev(
            "judge-probes-cycle44/probes/j12_metro_stop_pipe_del_trunc.pd",
        )));
        assert!(q.delays.iter().any(|d| d.bound == 2));
    }

    /// Cancel: `stop` / `0` into a metro clears its pending tick.
    #[test]
    fn cancel_stop_and_zero() {
        for msg in ["stop", "0"] {
            let pd = format!(
                "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
                 #X obj 10 70 metro 2;\n#X obj 10 100 print tick;\n#X obj 90 70 del 5;\n#X msg 90 100 {};\n\
                 #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 4 0;\n#X connect 2 0 3 0;\n\
                 #X connect 4 0 5 0;\n#X connect 5 0 2 0;\n",
                msg
            );
            let q = qplan(&pd);
            let ts: Vec<u32> = q.run(48000.0, 4800).iter().map(|e| e.0).collect();
            assert_eq!(ts, vec![0, 96, 192], "{}", msg);
        }
    }

    /// metro's period is an INTEGER number of samples: `max(1, period * (sr/1000))`
    /// in f32, then (hv_uint32_t) (`metro 1.01` = 48 at 48 kHz, not 48.48; 44 at
    /// 44.1 kHz); a period below one sample is one sample.
    #[test]
    fn integer_metro_period() {
        let mk = |p: &str| {
            format!(
                "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro {};\n\
                 #X obj 10 70 print tick;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                p
            )
        };
        let ts =
            |q: &QueuePlan, sr: f64| -> Vec<u32> { q.run(sr, 200).iter().map(|e| e.0).collect() };
        let q = qplan(&mk("1.01"));
        assert_eq!(ts(&q, 48000.0), vec![0, 48, 96, 144, 192]);
        assert_eq!(ts(&q, 44100.0), vec![0, 44, 88, 132, 176]);
        let q = qplan(&mk("0.001"));
        assert_eq!(ts(&q, 48000.0), (0..200).collect::<Vec<u32>>());
    }

    /// Delivery is per sample in ctx: any host partition gives the same calls, and
    /// a message whose ts is never reached is never printed (the horizon).
    #[test]
    fn delivery_across_block_partitions_and_horizon() {
        let q = qplan(&read(&format!("{}/test-metro.pd", HV)));
        let all = q.run(48000.0, 100 * 1024);
        let mut parts = Vec::new();
        let mut left = 100 * 1024u32;
        let cyc = [1u32, 7, 64, 480, 13];
        let mut i = 0;
        while left > 0 {
            let p = cyc[i % cyc.len()].min(left);
            parts.push(p);
            left -= p;
            i += 1;
        }
        assert_eq!(q.run_partitioned(48000.0, &parts), all);
        assert!(q.run(48000.0, 0).is_empty());
        assert_eq!(q.run(48000.0, 1).len(), 1); // [@ 0.000] print: 100
        assert_eq!(q.run(48000.0, 4800).len(), 1); // 100 ms = 4800 samples: not reached
        assert_eq!(q.run(48000.0, 4801).len(), 2);
    }

    /// Patches every earlier path lowers keep their plan (no queue).
    #[test]
    fn earlier_paths_keep_their_plans() {
        let p = ControlPlan::build(&parse_patch(&read(&format!("{}/test-delay.pd", HV))).unwrap())
            .unwrap()
            .unwrap();
        assert!(p.queue.is_none() && p.timed.is_some());
    }
}

/// Cycle 47 (w2-ctlmisc): libs/pd `tgl` / `stripnote` / `random` / `makenote` from their
/// verbatim text, the empty object box, the shapes hvcc rejects (DESIGN-control-runtime
/// section 15).
#[cfg(test)]
mod misc_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const LIBS: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/hvcc/interpreters/pd2hv/libs/pd";

    fn up(name: &str) -> String {
        std::fs::read_to_string(format!(
            "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control/{}",
            name
        ))
        .expect("hvcc test patch")
    }

    fn build(pd: &str) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&parse_patch(pd).expect("parses"))
    }

    /// "label: atoms" of every loadbang-instant print, in order.
    fn prints(pd: &str) -> Vec<String> {
        let p = build(pd).expect("lowers").expect("engaged");
        p.root_ops
            .iter()
            .filter_map(|o| match o {
                CtlOp::Print { label, atoms } => {
                    let t: Vec<String> = atoms
                        .iter()
                        .map(|a| match a {
                            MAtom::F(f) => format!("{}", f),
                            MAtom::Bang => "bang".to_string(),
                            MAtom::Stop => "stop".to_string(),
                            MAtom::Sym(s) => s.clone(),
                        })
                        .collect();
                    Some(format!("{}: {}", label, t.join(" ")))
                }
                _ => None,
            })
            .collect()
    }

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    /// Cycle 67 (w1-fm3 step 1): PARAM_SIGNAL_REFUSAL keeps its text and names the true cause after it.
    #[test]
    fn param_signal_refusal_names_the_failing_coupling() {
        let to_phasor = "#N canvas 0 0 300 200 10;\n#X obj 10 10 r F @hv_param 0 1000 0;\n\
                         #X obj 10 40 phasor~;\n#X obj 10 70 dac~;\n#X connect 0 0 1 1;\n\
                         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        let e = ControlPlan::build(&parse_patch(to_phasor).unwrap()).unwrap_err();
        assert!(e.contains(PARAM_SIGNAL_REFUSAL), "{}", e);
        assert!(
            e.ends_with(
                "; the run-time control queue refuses it: a control edge into a signal object the \
                 queue does not drive: `r` (node 0) outlet 0 -> `phasor~` (node 1) inlet 1"
            ),
            "{}",
            e
        );
        // Cycle 68: `lop~`'s cutoff is a queue target now (Rule D); `phasor~`'s phase inlet is still refused.
        let snap = "#N canvas 0 0 300 200 10;\n#X obj 10 10 r G @hv_param 0 1 0;\n#X obj 10 40 osc~ 220;\n\
                    #X obj 10 70 snapshot~;\n#X obj 10 100 print S;\n#X obj 100 40 dac~;\n#X obj 100 70 phasor~;\n\
                    #X connect 0 0 5 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
                    #X connect 1 0 5 0;\n";
        let p = parse_patch(snap).unwrap();
        let f = param_coupling_failures(&p);
        assert_eq!(f.len(), 2, "{:?}", f);
        assert!(
            f[0].starts_with("a control edge into a signal object"),
            "{:?}",
            f
        );
        assert!(
            f[1].starts_with("a signal -> control edge: `snapshot~`"),
            "{:?}",
            f
        );
        // the census lists the couplings first, then the queue's own refusals
        let c = queue_census(&p);
        assert!(
            c[0].starts_with("coupling: ") && c[1].starts_with("coupling: "),
            "{:?}",
            c
        );
        assert!(c.len() > 2, "{:?}", c);
    }

    /// The embedded LIB_* texts are byte-identical to hvcc's libs/pd files.
    #[test]
    fn embedded_libs_are_verbatim() {
        for (name, text) in [
            ("tgl", LIB_TGL),
            ("stripnote", LIB_STRIPNOTE),
            ("random", LIB_RANDOM),
            ("makenote", LIB_MAKENOTE),
        ] {
            let f = std::fs::read_to_string(format!("{}/{}.pd", LIBS, name)).expect("libs/pd");
            assert_eq!(f, text, "{}", name);
        }
    }

    /// hvcc's test-tgl: `[f 1]` -> outlet, `[== 0]` into its cold inlet (a bang outputs
    /// the stored value, a float passes and stores its negation-as-0/1).
    #[test]
    fn tgl_is_libs_pd_tgl() {
        assert_eq!(
            prints(&up("test-tgl.pd")),
            v(&["print: 1", "print: 1", "print: 0", "print: -34", "print: 0"])
        );
    }

    /// An input-less tgl, and a fed tgl with a send name, keep the host-input refusal.
    #[test]
    fn tgl_without_input_or_with_names_keeps_refusal() {
        let unfed = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n\
                     #X obj 10 40 tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1;\n\
                     #X obj 10 70 print;\n#X connect 1 0 2 0;\n";
        let e = build(unfed).unwrap_err();
        assert!(e.contains("runtime / host input"), "{}", e);
        let named = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n\
                     #X obj 10 40 tgl 15 0 snd empty empty 17 7 0 10 -262144 -1 -1 0 1;\n\
                     #X obj 10 70 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let e = build(named).unwrap_err();
        assert!(e.contains("runtime / host input"), "{}", e);
    }

    /// hvcc's test-stripnote: a note-off (velocity 0) is dropped, a list / a float + a
    /// right-inlet velocity pass (libs/pd/stripnote.pd).
    #[test]
    fn stripnote_is_libs_pd_stripnote() {
        assert_eq!(
            prints(&up("test-stripnote.pd")),
            v(&[
                "print: 20",
                "print: 10",
                "print: 50",
                "print: 40",
                "print: 50",
                "print: 15",
                "print: 67.8",
                "print: 34.5"
            ])
        );
    }

    /// cRandom_onMessage op for op: hvcc's test-random (seed 7672 -> 2 7 1, seed 11 -> 7 0 5).
    #[test]
    fn random_after_seed_is_hvcc_lehmer() {
        assert_eq!(
            prints(&up("test-random.pd")),
            v(&["print: 2", "print: 7", "print: 1", "print: 7", "print: 0", "print: 5"])
        );
        // the raw generator: state 1 -> 279470273, output (279470273 >> 9) * 2^-23-ish
        let (s, f) = random_step(1);
        assert_eq!(s, 279_470_273);
        assert_eq!(
            f,
            ((279_470_273u32 >> 9) as f32) * c_float_literal(0.000_000_119_209_29)
        );
        // a zero state stays zero (cRandom_init maps only the INIT seed 0 to 1)
        assert_eq!(random_step(0), (0, 0.0));
    }

    #[test]
    fn random_seed_conversion_bounds() {
        assert_eq!(random_seed_of(3.7), Some(3));
        assert_eq!(random_seed_of(-0.5), Some(0));
        assert_eq!(random_seed_of(4_294_967_040.0), Some(4_294_967_040));
        assert_eq!(random_seed_of(-1.0), None);
        assert_eq!(random_seed_of(4_294_967_296.0), None);
        assert_eq!(random_seed_of(f32::NAN), None);
    }

    /// An output before any `seed` depends on hvcc's compile-time Python seed: refused;
    /// an undefined seed conversion is refused too.
    #[test]
    fn random_unseeded_or_bad_seed_refused() {
        let unseeded = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n\
                        #X obj 10 40 random 10;\n#X obj 10 70 print;\n\
                        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let e = build(unseeded).unwrap_err();
        assert!(e.contains(RANDOM_SEED_REFUSAL), "{}", e);
        assert!(e.contains("inside `random`"), "{}", e);
        let neg = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 seed -5;\n\
                   #X obj 10 50 random 10;\n#X obj 10 70 print;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let e = build(neg).unwrap_err();
        assert!(e.contains(RANDOM_SEED_RANGE_REFUSAL), "{}", e);
    }

    /// hvcc's test-makenote: the note-ons at t = 0, each note-off from makenote.pd's
    /// `pipe` at its own duration (50 ms default arg, 125 / 200 ms from the right inlet
    /// and a 3-element list), makenote.pd's own loadbang firing BEFORE the user's.
    #[test]
    fn makenote_is_libs_pd_makenote() {
        let p = build(&up("test-makenote.pd"))
            .expect("lowers")
            .expect("engaged");
        let t = p.timed.expect("a timed plan");
        let got: Vec<(u32, String)> = t
            .trace_at(48000.0, 10 * 1024)
            .into_iter()
            .map(|(ts, l, a)| {
                let s: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        TVal::F(f) => format!("{}", f),
                        TVal::Bang => "bang".to_string(),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, format!("{}: {}", l, s.join(" ")))
            })
            .collect();
        let want: Vec<(u32, String)> = [
            (0, "print: 60 60"),
            (0, "print: 70 -1203"),
            (0, "print: 60 124"),
            (0, "print: 69 127"),
            (0, "print: 55 100"),
            (2400, "print: 60 0"),
            (2400, "print: 70 0"),
            (2400, "print: 60 0"),
            (6000, "print: 55 0"),
            (9600, "print: 69 0"),
        ]
        .iter()
        .map(|(a, b)| (*a, b.to_string()))
        .collect();
        assert_eq!(got, want);
    }

    /// A user loadbang at the same canvas depth as a library's loadbang: hvcc orders the
    /// two by pd2hv's instance counter (not modelled) -> refused.
    #[test]
    fn library_loadbang_tie_refused() {
        let pd = "#N canvas 0 0 100 100 10;\n#N canvas 0 0 100 100 sub 0;\n\
                  #X obj 10 10 loadbang;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n\
                  #X restore 10 10 pd sub;\n#X obj 10 40 makenote 60 5;\n#X obj 10 70 print;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let parsed = parse_patch(pd).expect("parses");
        if parsed.nesting.is_empty() {
            return; // the sub-patch was not flattened: nothing to test here
        }
        let e = ControlPlan::build(&parsed).unwrap_err();
        assert!(e.contains(LIB_LOADBANG_TIE_REFUSAL), "{}", e);
    }

    /// Cycle 49: several user loadbangs fire in hvcc's priority order `depth * 1000 -
    /// instance`, descending: the deeper canvas first, then text (instantiation) order at
    /// one depth (two sub-canvases), the root last.
    #[test]
    fn several_loadbangs_hvcc_order() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 print root;\n\
                  #N canvas 0 0 100 100 a 0;\n#X obj 10 10 loadbang;\n#X obj 10 40 print a;\n\
                  #X connect 0 0 1 0;\n#X restore 10 10 pd a;\n\
                  #N canvas 0 0 100 100 b 0;\n#X obj 10 10 loadbang;\n#X obj 10 40 print b;\n\
                  #N canvas 0 0 100 100 c 0;\n#X obj 10 10 loadbang;\n#X obj 10 40 print c;\n\
                  #X connect 0 0 1 0;\n#X restore 10 70 pd c;\n\
                  #X connect 0 0 1 0;\n#X restore 10 40 pd b;\n#X connect 0 0 1 0;\n";
        if parse_patch(pd).expect("parses").nesting.is_empty() {
            return;
        }
        assert_eq!(
            prints(pd),
            vec!["c: bang", "a: bang", "b: bang", "root: bang"],
            "deepest (c, depth 3) first, then a before b (text order at depth 2), root last"
        );
    }

    /// Cycle 49: a loadbang creation arg is its receiver's priority: refused beside
    /// another loadbang; alone it changes nothing (one receiver) and stays accepted.
    #[test]
    fn loadbang_priority_arg_refused_when_several() {
        let two = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang 5;\n#X obj 10 40 print;\n\
                   #X obj 90 10 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n";
        let e = build(two).unwrap_err();
        assert!(e.contains(LOADBANG_PRIORITY_ARG_REFUSAL), "{}", e);
        assert!(e.contains("`loadbang` (node 0)"), "{}", e);
        let two_plain = two.replace("loadbang 5", "loadbang");
        assert_eq!(prints(&two_plain), vec!["print: bang", "print: bang"]);
    }

    /// Cycle 49: a numeric `symbol` is libs/pd/symbol.pd's `__var` (cVar_init_f): bang
    /// outputs the stored number, the right inlet sets it; `symbol foo` (cVar_init_s,
    /// a hash) is refused.
    #[test]
    fn symbol_value_object() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 30 t b b b;\n\
                  #X obj 10 60 symbol 2.5;\n#X msg 90 40 7;\n#X obj 10 90 print;\n\
                  #X obj 160 60 symbol;\n\
                  #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n\
                  #X connect 3 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n\
                  #X connect 1 0 5 0;\n#X connect 5 0 4 0;\n";
        assert_eq!(
            prints(pd),
            vec!["print: 2.5", "print: 7", "print: 0"],
            "init 2.5, set 7 cold, bang; a bare `symbol` holds 0"
        );
        let e = build(&pd.replace("symbol 2.5", "symbol foo")).unwrap_err();
        assert!(e.contains(SYMBOL_HASH_ARG_REFUSAL), "{}", e);
    }

    /// hvcc's test-null_object: `#X obj 110 77;` is a comment; the patch is control-only.
    #[test]
    fn null_object_is_a_comment() {
        let p = parse_patch(&up("test-null_object.pd")).expect("parses");
        assert!(is_null_object(&p, &p.nodes[0]));
        assert!(is_control_only(&p));
        assert_eq!(ControlPlan::build(&p), Ok(None));
    }

    /// Shapes hvcc rejects at generation are refused first, naming hvcc's cause.
    #[test]
    fn hvcc_rejects_are_named() {
        let e = build(&up("test-top_level_lets.pd")).unwrap_err();
        assert!(
            e.contains("ERROR_NO_TOPLEVEL_SIGNAL_LETS") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        let e = build(&up("test-extern_names_capitals.pd")).unwrap_err();
        assert!(
            e.contains("conflicting input parameter names `1_Test` and `1_test`"),
            "{}",
            e
        );
        let e = build(&up("test-trigger_invalid_args.pd")).unwrap_err();
        assert!(
            e.contains("ERROR_TRIGGER_ABFS") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // `s` keeps its pre-cycle-47 text (hvcc has it; pdlang does not)
        let s = "#N canvas 0 0 100 100 10;\n#X obj 10 10 t s;\n";
        let e = build(s).unwrap_err();
        assert!(
            e.ends_with("trigger cast `s` is not supported (only a, b, f)"),
            "{}",
            e
        );
        // distinct extern names, and an inlet~ inside a sub-patch, are not this check's
        let ok = "#N canvas 0 0 100 100 10;\n#X obj 10 10 r a1 @hv_param;\n#X obj 10 30 r b1 @hv_param;\n";
        assert!(check_hvcc_rejects(&parse_patch(ok).expect("parses")).is_ok());
    }
}

/// Cycle 48 (w2-ctlstrict): B50 (no silent drop of a box pdlang does not lower).
#[cfg(test)]
mod strict_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const CHAIN: &str = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 5;\n\
                         #X obj 10 50 print out;\n";
    const CHAIN_CONN: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    const SIG: &str = "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 50 dac~;\n";
    const SIG_CONN: &str = "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

    fn chk(head: &str, extra: &str, conn: &str) -> Result<(), String> {
        check_lowered_classes(
            &parse_patch(&format!("{}{}\n{}", head, extra, conn)).expect("parses"),
        )
    }

    fn graph(pd: &str) -> Result<(), String> {
        let ctx = inkwell::context::Context::create();
        crate::slice0::build_ctx_module_from_graph_seeded(
            &ctx,
            "t",
            &parse_patch(pd).unwrap(),
            None,
        )
        .map(|_| ())
    }

    #[test]
    fn b50_unknown_box_anywhere_is_refused() {
        // The judge's cycle-47 reproducer: an unconnected unknown box beside a working chain.
        let e = chk(CHAIN, "#X obj 100 100 foobarxyz 3;", CHAIN_CONN).unwrap_err();
        assert!(
            e.starts_with("control: `foobarxyz` (node 3): class `foobarxyz`"),
            "{}",
            e
        );
        assert!(
            e.contains(B50_NOT_LOWERED) && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        assert!(e.contains("ERROR_UNKNOWN_OBJECT"), "{}", e);
        // ... and through the whole lowering (rc 15 in the binary): it compiled before.
        let pd = format!("{}#X obj 100 100 foobarxyz 3;\n{}", CHAIN, CHAIN_CONN);
        assert!(graph(&format!("{}{}", CHAIN, CHAIN_CONN)).is_ok());
        assert!(graph(&pd).unwrap_err().contains(B50_NOT_LOWERED));
        // An unknown SIGNAL class in a signal-only patch (no control plan at all).
        let e = chk(SIG, "#X obj 100 100 foo~ 2;", SIG_CONN).unwrap_err();
        assert!(
            e.contains("`foo~` (node 2)") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // A connected but unreachable unknown chain (no source reaches it).
        let e = chk(
            SIG,
            "#X obj 100 100 osc~ 3;\n#X obj 100 130 foo~;",
            &format!("{}#X connect 2 0 3 0;\n", SIG_CONN),
        )
        .unwrap_err();
        assert!(e.contains("`foo~` (node 3)"), "{}", e);
        // ONE diagnostic: the first offending node in file order.
        let e = chk(
            CHAIN,
            "#X obj 100 100 zzz;\n#X obj 100 130 yyy;",
            CHAIN_CONN,
        )
        .unwrap_err();
        assert!(e.contains("`zzz` (node 3)") && !e.contains("yyy"), "{}", e);
    }

    #[test]
    fn b50_hvcc_known_but_not_lowered_names_hvcc_class() {
        for (extra, src) in [
            ("#X obj 100 100 tabread tt;", "libs/pd/tabread"),
            // Cycle 53: `snapshot~` is lowered now (timed path); `bang~` is still hvcc-known only.
            ("#X obj 100 100 bang~;", "libs/pd/bang~"),
            ("#X obj 100 100 expr $f1+1;", "PdParser.__PD_CLASSES"),
            // Cycle 57: `cyclone/sinh~` is lowered now; `cyclone/bitsafe~` is still hvcc-known only.
            ("#X obj 100 100 cyclone/bitsafe~;", "libs/cyclone/bitsafe~"),
            ("#X obj 100 100 lorenz~;", "libs/heavy/lorenz~"),
            ("#X obj 100 100 samplerate~;", "libs/pd/samplerate~"),
        ] {
            let e = chk(SIG, extra, SIG_CONN).unwrap_err();
            assert!(
                e.contains("hvcc knows the class (") && e.contains(src),
                "{} -> {}",
                extra,
                e
            );
            assert!(!e.contains(HVCC_REJECTS), "{}", e);
        }
        // A GUI atom record and an unknown record.
        let e = chk(SIG, "#X floatatom 100 100 5 0 0 0 - - -;", SIG_CONN).unwrap_err();
        assert!(
            e.contains("the `#X floatatom` record") && e.contains("libs/pd/floatatom.pd"),
            "{}",
            e
        );
        let e = chk(SIG, "#X scalar 100 100;", SIG_CONN).unwrap_err();
        assert!(
            e.contains("the `#X scalar` record") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // Named GUI objects: pdlang lowers bng / tgl only without names.
        let e = chk(
            SIG,
            "#X obj 50 70 bng 15 250 50 0 snd empty empty 17 7 0 10 -262144 -1 -1;",
            SIG_CONN,
        )
        .unwrap_err();
        assert!(e.contains("a `bng` with a send / receive name"), "{}", e);
        let e = chk(
            SIG,
            "#X obj 50 70 tgl 15 0 empty rcv empty 17 7 0 10 -262144 -1 -1 0 1;",
            SIG_CONN,
        )
        .unwrap_err();
        assert!(e.contains("a `tgl` with a send / receive name"), "{}", e);
    }

    #[test]
    fn b50_neutral_and_lowered_boxes_stay_accepted() {
        for extra in [
            "#X obj 50 70 declare -path abs;",
            "#X obj 50 70 cnv 15 100 60 empty empty empty 20 12 0 14 -233017 -66577 0;",
            "#X obj 50 70 block~ 64;",
            "#X obj 50 70 table tt 10;",
            "#X obj 50 70;",
            "#X text 50 70 a comment;",
            "#X obj 50 70 metro 100;",
            "#X obj 50 70 osc~ 3;",
            "#X obj 50 70 s foo;",
            "#X obj 50 70 3.5;",
            "#X obj 50 70 bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1;",
        ] {
            assert_eq!(chk(CHAIN, extra, CHAIN_CONN), Ok(()), "{}", extra);
            assert_eq!(chk(SIG, extra, SIG_CONN), Ok(()), "{}", extra);
        }
        // Neutral only while unconnected; a `table` needs its name (PdTableObject errors).
        let e = chk(
            CHAIN,
            "#X obj 50 70 declare;",
            &format!("{}#X connect 1 0 3 0;\n", CHAIN_CONN),
        )
        .unwrap_err();
        assert!(e.contains("except as an unconnected box"), "{}", e);
        let e = chk(SIG, "#X obj 50 70 table;", SIG_CONN).unwrap_err();
        assert!(
            e.contains("except as an unconnected box with a name"),
            "{}",
            e
        );
        // An empty box WITH a connection is not hvcc's null-object comment.
        let e = chk(
            CHAIN,
            "#X obj 50 70;",
            &format!("{}#X connect 1 0 3 0;\n", CHAIN_CONN),
        )
        .unwrap_err();
        assert!(e.contains("an empty box with a connection"), "{}", e);
    }

    #[test]
    fn b50_lowered_names_are_hvcc_classes() {
        for c in LOWERED_SIGNAL.iter().chain(LOWERED_CONTROL) {
            if c.starts_with("@hv_obj ") {
                continue;
            }
            assert!(hvcc_class_source(c).is_some(), "{} is not an hvcc class", c);
        }
        assert_eq!(hvcc_class_source("foobarxyz"), None);
        assert_eq!(hvcc_class_source("else/sinh~"), None);
        assert!(hvcc_class_source("else/knob").is_some());
    }

    /// The embedded hvcc lists equal the pinned checkout's library directories.
    #[test]
    fn hvcc_class_list_matches_checkout() {
        let root = "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/hvcc/interpreters/pd2hv/libs";
        if !std::path::Path::new(root).is_dir() {
            return; // no checkout mounted: nothing to compare (the list is quoted in the evidence)
        }
        for (dir, names) in HVCC_CLASSES_LIBS {
            let ext = if *dir == "heavy_converted" {
                ".hv.json"
            } else {
                ".pd"
            };
            let mut got: Vec<String> = std::fs::read_dir(format!("{}/{}", root, dir))
                .unwrap()
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter_map(|f| f.strip_suffix(ext).map(str::to_string))
                .collect();
            got.sort();
            let mut want: Vec<String> = names.iter().map(|s| s.to_string()).collect();
            want.sort();
            assert_eq!(got, want, "libs/{}", dir);
        }
    }

    const EV: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

    fn metro_pipe(period: &str, pipe: &str) -> String {
        format!(
            "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro {};\n\
             #X obj 10 70 pipe {};\n#X obj 10 100 print p;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            period, pipe
        )
    }

    /// The proven pending bound of the `__delay` that belongs to user node `origin`.
    fn pipe_bound(pd: &str, origin: usize) -> Result<u32, String> {
        let q = ControlPlan::build(&parse_patch(pd).expect("parses"))?
            .expect("plan")
            .queue
            .expect("queue plan");
        Ok(q.delays
            .iter()
            .find(|d| d.origin == origin)
            .expect("pipe delay")
            .bound)
    }

    /// B48: a pipe fed by a constant-period metro gets the timing bound
    /// c0 + c * (max(0, ceil(2 x / p) - 1) + 1) (x pipe ms, p metro ms).
    #[test]
    fn b48_timing_bound_metro_fed_pipe() {
        // q46_r02: metro 5 -> pipe 2: c0 = 1 (the start's immediate tick), window 1.
        assert_eq!(pipe_bound(&metro_pipe("5", "2"), 2), Ok(2));
        // pipe 8 behind metro 4 (probe p48d's shape): ceil(4.00005) = 5 -> 1 + 5.
        assert_eq!(pipe_bound(&metro_pipe("4", "8"), 2), Ok(6));
        // pipe 0: window 1.
        assert_eq!(pipe_bound(&metro_pipe("5", "0"), 2), Ok(2));
        // pipe 9 behind metro 2 (row s48_r10): 1 + 9 > 8 -> the cycle-46 refusal.
        let e = pipe_bound(&metro_pipe("2", "9"), 2).unwrap_err();
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        // A metro period written at run time (row s48_r11): not a constant period.
        let r11 = std::fs::read_to_string(format!(
            "{}/harness/evidence/ctlstrict-cycle48/herr/s48_r11_pipe_metro_period_changed.pd",
            EV
        ));
        // Cycle 75 (w1-fm11): it is not the cycle-48 rule's, but Rule R bounds it: pipe 2 ms vs the periods 5 ms
        // (loadbang) and 3 ms (the del's message), ratio 2/3 >= 1/2 -> c0 + 2c = 3.
        if let Ok(pd) = r11 {
            assert_eq!(pipe_bound(&pd, 2), Ok(3));
        }
        // A pipe fed by TWO metros is not fed by one constant-period delay.
        let two = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 5;\n\
                   #X obj 10 70 pipe 2;\n#X obj 10 100 print p;\n#X obj 60 40 metro 3;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                   #X connect 0 0 4 0;\n#X connect 4 0 2 0;\n";
        assert!(pipe_bound(two, 2)
            .unwrap_err()
            .contains(QUEUE_SLOTS_REFUSAL));
    }

    fn fm11_probe(stem: &str) -> Option<String> {
        std::fs::read_to_string(format!(
            "{}/harness/evidence/fm11-cycle75/probes/{}.pd",
            EV, stem
        ))
        .ok()
    }

    /// Cycle 75 (w1-fm11, B77 (a) + B82): Rule R and Rule P on the cycle's probes (DESIGN-control-runtime section 40).
    #[test]
    fn b77_rule_r_and_p_probe_bounds() {
        // p75a: pipe 4 ms behind a metro whose period goes 10 -> 12 ms at run time: ratio 0.4 < 1/2 (strict),
        // c0 = c = 3 -> 6.
        if let Some(pd) = fm11_probe("p75a_metro_pipe_burst3_period_changed") {
            assert_eq!(pipe_bound(&pd, 7), Ok(6));
        }
        // p75b: an exclusive spigot pair in front of the pipe: 4 messages per tick on one path (8 path-insensitive),
        // the cycle-48 window 1 -> c0 + c = 8.
        if let Some(pd) = fm11_probe("p75b_pair_gated_pipe") {
            assert_eq!(pipe_bound(&pd, 18), Ok(8));
        }
        // p75c: pipe = t / 4 and metro period = t from one run-time value: strict, 1 + 1.
        if let Some(pd) = fm11_probe("p75c_runtime_tempo_pipe_metro") {
            assert_eq!(pipe_bound(&pd, 5), Ok(2));
        }
        // n75: pipe = 10 t: hvcc's 9th message aborts; still refused.
        if let Some(pd) = fm11_probe("n75_tempo_pipe_ten_periods") {
            let e = pipe_bound(&pd, 5).unwrap_err();
            assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        }
    }

    /// Rule R's arithmetic (design.txt): with hvcc's exact conversions ([D2] [D5] [M1]) Dx = ms2samples(f32(t * s))
    /// and Dm = (u32) fmaxf(0, fmaxf(f32(t * f32(f32(sr) / 1000)), 1)), Dx <= Dm for s <= 1 - 1e-5 and Dx < Dm for
    /// s <= (1 - 1e-5) / 2, for every t and sr with t * sr / 1000 < 2^32 (the C conversions' defined range).
    #[test]
    fn b77_rule_r_relation_brute_force() {
        let srs = [
            1.0f64, 7.0, 37.0, 1000.0, 8000.0, 11025.0, 22050.0, 32000.0, 44100.0, 48000.0,
            88200.0, 96000.0, 176400.0, 192000.0, 47999.0, 44099.5,
        ];
        let scales = [
            1.0f64 / 8.0,
            0.25,
            (1.0 - REL_MARGIN) / 2.0,
            0.75,
            1.0 - REL_MARGIN,
        ];
        let mut ts: Vec<f32> = vec![
            -1.0e9,
            -1.0,
            -0.0,
            0.0,
            f32::NAN,
            1.0e-30,
            1.0e-3,
            0.02,
            0.5,
            1.0,
            3.0,
        ];
        let mut t = 0.001f32;
        while t < 4.0e7 {
            ts.push(t);
            ts.push(f32::from_bits(t.to_bits() + 1));
            t *= 1.37;
        }
        for t in 1..2000 {
            ts.push(t as f32 * 0.25);
        }
        for sr in srs {
            let s = (sr as f32) / 1000.0f32; // f32(f32(sr) / 1000), metro.pd's [samplerate~] [/ 1000]
            for &t in &ts {
                let p = t * s;
                let dm_f = p.max(1.0).max(0.0); // [max 1] then hv_max_f(0, .) (fmaxf: NaN -> the other)
                if dm_f.is_nan() || dm_f >= 4294967296.0 {
                    continue; // outside the defined conversion range (C UB in hvcc)
                }
                let dm = dm_f as u32;
                for &sc in &scales {
                    let ms = if sc == 0.25 {
                        t / 4.0
                    } else if sc == 1.0 / 8.0 {
                        t / 8.0
                    } else {
                        t * sc as f32
                    };
                    let dx = ms2samples(ms, sr);
                    assert!(
                        dx <= dm,
                        "sr {} t {} scale {}: Dx {} > Dm {}",
                        sr,
                        t,
                        sc,
                        dx,
                        dm
                    );
                    if sc <= (1.0 - REL_MARGIN) / 2.0 {
                        assert!(
                            dx < dm,
                            "sr {} t {} scale {}: Dx {} >= Dm {} (strict)",
                            sr,
                            t,
                            sc,
                            dx,
                            dm
                        );
                    }
                }
            }
        }
    }

    /// Rule R refuses a run-time pipe delay the metro period does not follow, and a metro period written in ms.
    #[test]
    fn b77_rule_r_needs_both_delays_from_one_value() {
        // A `del 1` sets the PIPE's delay from a counter (t / 4) while the metro keeps its constant 8 ms: the pipe can
        // grow past any period (refused).
        let only_x = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
                      #X obj 10 80 metro 8;\n#X obj 10 150 pipe 2;\n#X obj 10 180 print P;\n\
                      #X obj 300 40 del 1;\n#X obj 300 70 metro 30;\n#X obj 300 100 f;\n#X obj 340 100 + 1;\n\
                      #X obj 300 130 * 200;\n#X obj 360 220 / 4;\n\
                      #X connect 0 0 1 0;\n#X connect 1 1 5 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                      #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
                      #X connect 8 0 7 1;\n#X connect 7 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 3 1;\n";
        let e = pipe_bound(only_x, 3).unwrap_err();
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        // The same value into the pipe (t / 4) and the metro period (t) is bounded (p75c's shape, here with `* 2`).
        let both = only_x.replace(
            "#X connect 10 0 3 1;\n",
            "#X connect 10 0 3 1;\n#X connect 9 0 2 1;\n",
        );
        assert_eq!(pipe_bound(&both, 3), Ok(2));
    }

    /// Rule P's pair proof: exclusive only for adjacent couples of never-both-nonzero values, nothing reading
    /// either cell between the two halves, init values not both nonzero.
    #[test]
    fn b77_rule_p_exclusive_pairs_unit() {
        let gates: HashSet<u32> = [0u32, 1, 2].into_iter().collect();
        let t = |body: Vec<QStmt>| QTarget {
            body,
            ..Default::default()
        };
        // (x == 0) != 0 into c0 and x != 0 into c1 from one local x = L0, a Let between: exclusive.
        let good = vec![
            QStmt::Let(0, QE::Load(2)),
            QStmt::Let(1, QE::Bin(BinOp::Eq, QV::L(0), QV::K(0.0))),
            QStmt::Let(2, QE::Bin(BinOp::Neq, QV::L(1), QV::K(0.0))),
            QStmt::Store(0, QV::L(2)),
            QStmt::Let(3, QE::Bin(BinOp::Neq, QV::L(0), QV::K(0.0))),
            QStmt::Store(1, QV::L(3)),
        ];
        let p = exclusive_pairs(&[t(good.clone())], &[1.0, 0.0, 0.0], &gates);
        assert_eq!(p.get(&0), Some(&vec![1]));
        // Both initially nonzero: not exclusive.
        assert!(exclusive_pairs(&[t(good.clone())], &[1.0, 1.0, 0.0], &gates).is_empty());
        // The constants 1 / 1: not exclusive; 0 / 1: exclusive.
        let k = |a: f32, b: f32| vec![QStmt::Store(0, QV::K(a)), QStmt::Store(1, QV::K(b))];
        assert!(exclusive_pairs(&[t(k(1.0, 1.0))], &[1.0, 0.0, 0.0], &gates).is_empty());
        assert!(!exclusive_pairs(&[t(k(0.0, 1.0))], &[1.0, 0.0, 0.0], &gates).is_empty());
        // A load of a pair cell between the halves: not exclusive.
        let mut rd = k(0.0, 1.0);
        rd.insert(1, QStmt::Let(9, QE::Load(1)));
        assert!(exclusive_pairs(&[t(rd)], &[1.0, 0.0, 0.0], &gates).is_empty());
        // A lone store of one cell anywhere (another body): not exclusive.
        assert!(exclusive_pairs(
            &[t(k(0.0, 1.0)), t(vec![QStmt::Store(0, QV::K(1.0))])],
            &[1.0, 0.0, 0.0],
            &gates
        )
        .is_empty());
        // A cell that is not an `__if` gate: never paired.
        let only01: HashSet<u32> = [0u32].into_iter().collect();
        assert!(exclusive_pairs(&[t(k(0.0, 1.0))], &[1.0, 0.0, 0.0], &only01).is_empty());
        // The count: sibling Ifs on an exclusive pair, each with 3 Scheds -> 3 on one path (6 path-insensitive).
        let arm = || {
            vec![
                QStmt::Sched {
                    delay: 0,
                    target: 1,
                    pay: vec![],
                };
                3
            ]
        };
        let body = vec![
            QStmt::Let(10, QE::Load(0)),
            QStmt::If(QCond::NonZero(QV::L(10)), arm(), vec![]),
            QStmt::Let(11, QE::Load(1)),
            QStmt::If(QCond::NonZero(QV::L(11)), arm(), vec![]),
        ];
        let pairs = exclusive_pairs(&[t(k(0.0, 1.0))], &[1.0, 0.0, 0.0], &gates);
        assert_eq!(sched_count(&body, 0), 6);
        assert_eq!(sched_count_ps(&body, 0, &pairs), 3);
        // A store into the partner between the two Ifs: both may run.
        let mut b2 = body.clone();
        b2.insert(2, QStmt::Store(1, QV::K(1.0)));
        assert_eq!(sched_count_ps(&b2, 0, &pairs), 6);
        // Both locals loaded first; the else arm then stores the partner (l11 keeps the OLD value): on the then path
        // l11 = old c1 = 0 (skipped), on the else path the store's fact is not l11's (it may run): 3 either way.
        let b3 = vec![
            QStmt::Let(10, QE::Load(0)),
            QStmt::Let(11, QE::Load(1)),
            QStmt::If(
                QCond::NonZero(QV::L(10)),
                arm(),
                vec![QStmt::Store(1, QV::K(1.0))],
            ),
            QStmt::If(QCond::NonZero(QV::L(11)), arm(), vec![]),
        ];
        assert_eq!(sched_count_ps(&b3, 0, &pairs), 3);
        // ... and with the then arm storing 1 into the partner after its Scheds, the second If may run: 6.
        let b4 = vec![
            QStmt::Let(10, QE::Load(0)),
            QStmt::If(
                QCond::NonZero(QV::L(10)),
                [arm(), vec![QStmt::Store(1, QV::K(1.0))]].concat(),
                vec![],
            ),
            QStmt::Let(11, QE::Load(1)),
            QStmt::If(QCond::NonZero(QV::L(11)), arm(), vec![]),
        ];
        assert_eq!(sched_count_ps(&b4, 0, &pairs), 6);
    }

    fn fm12_probe(stem: &str) -> Option<String> {
        std::fs::read_to_string(format!(
            "{}/harness/evidence/fm12-cycle76/probes/{}.pd",
            EV, stem
        ))
        .ok()
    }

    /// `pipe_bound` with Rule I's internal switch set for this test thread only.
    fn pipe_bound_sw(pd: &str, origin: usize, on: bool) -> Result<u32, String> {
        RANGE_SWITCH_TEST.with(|c| c.set(Some(on)));
        let r = pipe_bound(pd, origin);
        RANGE_SWITCH_TEST.with(|c| c.set(None));
        r
    }

    /// Cycle 79 (w1-fm15, E1 = A): the range contract is the DEFAULT; only `PDLANG_ASSUME_PARAM_RANGE=0` opts out.
    #[test]
    fn e1_range_contract_is_default() {
        assert!(range_switch_from(None), "unset = ON");
        assert!(range_switch_from(Some("1")));
        assert!(range_switch_from(Some("")));
        assert!(range_switch_from(Some("yes")));
        assert!(!range_switch_from(Some("0")), "0 = the internal opt-out");
        // with no per-thread override, a test thread sees the process default (the gates never set the variable)
        if std::env::var(ASSUME_PARAM_RANGE_ENV).is_err() {
            RANGE_SWITCH_TEST.with(|c| c.set(None));
            assert!(assume_param_range());
        }
    }

    /// Cycle 79: the default (no per-thread override, variable unset) bounds the probes exactly as the switch ON did.
    #[test]
    fn e1_default_bounds_rule_i_probes() {
        if std::env::var(ASSUME_PARAM_RANGE_ENV).is_ok() {
            return;
        }
        for stem in [
            "p76a_param_pipe_delay",
            "p76b_param_metro_period",
            "p76c_two_params_pipe_metro",
        ] {
            if let Some(pd) = fm12_probe(stem) {
                RANGE_SWITCH_TEST.with(|c| c.set(None));
                assert_eq!(pipe_bound(&pd, 5), Ok(3), "{}", stem);
            }
        }
    }

    /// Cycle 76 (w1-fm12, B77 (a), E1): Rule I on the cycle's probes -- refused with the switch OFF, bounded ON
    /// (design.txt: x' / alpha 9 / 10, 8 / 10, 6 / 10 -> window 2 -> c0 + 2c = 3); the negative stays refused ON.
    #[test]
    fn b77_rule_i_probe_bounds() {
        for stem in [
            "p76a_param_pipe_delay",
            "p76b_param_metro_period",
            "p76c_two_params_pipe_metro",
        ] {
            if let Some(pd) = fm12_probe(stem) {
                let e = pipe_bound_sw(&pd, 5, false).unwrap_err();
                assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}: {}", stem, e);
                assert_eq!(pipe_bound_sw(&pd, 5, true), Ok(3), "{}", stem);
            }
        }
        if let Some(pd) = fm12_probe("n76_param_pipe_twenty_periods") {
            for on in [false, true] {
                let e = pipe_bound_sw(&pd, 5, on).unwrap_err();
                assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
            }
        }
    }

    /// Rule I's seeds are ONLY declared parameter ranges: a pipe delay from an `@hv_event` receive (no range), or from
    /// an in-patch counter (unbounded), stays refused with the switch ON; a pipe delay from a parameter whose range is
    /// larger than the metro period allows (A * 100 ms behind metro 10: window 20) is refused too.
    #[test]
    fn b77_rule_i_needs_a_declared_range() {
        let shape = |recv: &str, scale: &str| {
            format!(
                "#N canvas 0 0 500 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X obj 10 70 f;\n\
                 #X obj 60 100 + 1;\n#X obj 10 100 t f f;\n#X obj 10 160 pipe 3;\n#X obj 10 190 print P;\n\
                 #X obj 150 10 {};\n#X obj 150 40 * {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 4 0;\n#X connect 4 1 3 0;\n#X connect 3 0 2 1;\n#X connect 4 0 5 0;\n\
                 #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 5 1;\n",
                recv, scale
            )
        };
        // In range: A * 4 ms (0..4 ms) behind metro 10: x' 4 / alpha 10 -> window 1 -> c0 + c = 2.
        assert_eq!(
            pipe_bound_sw(&shape("r A @hv_param 0 1 0", "4"), 5, true),
            Ok(2)
        );
        assert!(pipe_bound_sw(&shape("r A @hv_param 0 1 0", "4"), 5, false).is_err());
        // An @hv_event receive carries no range: TOP.
        let e = pipe_bound_sw(&shape("r A @hv_event", "4"), 5, true).unwrap_err();
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        // The range is used as declared: [0, 100] * 4 ms = 400 ms behind metro 10 -> window 80 -> refused.
        let e = pipe_bound_sw(&shape("r A @hv_param 0 100 0", "4"), 5, true).unwrap_err();
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        // A pipe delay from the metro's own counter (no host value): unbounded -> refused ON.
        let counter = "#N canvas 0 0 500 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X obj 10 70 f;\n\
                       #X obj 60 100 + 1;\n#X obj 10 100 t f f f;\n#X obj 10 160 pipe 3;\n#X obj 10 190 print P;\n\
                       #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 2 3 0;\n\
                       #X connect 3 0 2 1;\n#X connect 4 1 5 1;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
        let e = pipe_bound_sw(counter, 5, true).unwrap_err();
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    }

    /// Rule I's interval transfer functions are SOUND for rt_binop (hvcc's f32 semantics): for every op and every
    /// pair of f32 values drawn from two intervals (corners, interior points, zeros, infinities), rt_binop's result
    /// lies in the computed interval, or is NaN with the interval's `nan` set. Counts every checked pair.
    #[test]
    fn b77_rule_i_interval_soundness_brute_force() {
        let ivs: Vec<(f32, f32)> = vec![
            (0.0, 1.0),
            (-1.0, 1.0),
            (-3.5, -0.25),
            (0.5, 20.0),
            (250.0, 550.0),
            (1e-30, 1e-20),
            (-1e30, 1e30),
            (3.0e38, f32::MAX),
            (f32::NEG_INFINITY, 0.0),
            (0.0, f32::INFINITY),
            (f32::NEG_INFINITY, f32::INFINITY),
            (7.0, 7.0),
            (-0.0, 0.0),
        ];
        let pts = |lo: f32, hi: f32| -> Vec<f32> {
            let mut v = vec![lo, hi];
            for k in 1..8 {
                let t = k as f64 / 8.0;
                let m = (lo as f64) * (1.0 - t) + (hi as f64) * t;
                if m.is_finite() {
                    v.push(m as f32);
                }
            }
            for z in [0.0f32, -0.0, 1.0, -1.0, 1e-38, 3.4e38] {
                if lo <= z && z <= hi {
                    v.push(z);
                }
            }
            v.retain(|x| *x >= lo && *x <= hi);
            v
        };
        let ops = [
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Div,
            BinOp::Max,
            BinOp::Min,
            BinOp::Lt,
            BinOp::Gte,
            BinOp::Eq,
            BinOp::Neq,
        ];
        let mut n = 0u64;
        for op in ops {
            for &(alo, ahi) in &ivs {
                for &(blo, bhi) in &ivs {
                    for nan_a in [false, true] {
                        let ia = Iv {
                            lo: alo as f64,
                            hi: ahi as f64,
                            nan: nan_a,
                        };
                        let ib = Iv {
                            lo: blo as f64,
                            hi: bhi as f64,
                            nan: false,
                        };
                        let r = Iv::bin(op, &ia, &ib);
                        let mut xs = pts(alo, ahi);
                        if nan_a {
                            xs.push(f32::NAN);
                        }
                        for &x in &xs {
                            for &y in &pts(blo, bhi) {
                                let z = rt_binop(op, x, y);
                                n += 1;
                                if z.is_nan() {
                                    assert!(
                                        r.nan,
                                        "{:?} {} {} -> NaN not covered by {:?}",
                                        op, x, y, r
                                    );
                                } else {
                                    assert!(
                                        r.lo <= z as f64 && z as f64 <= r.hi,
                                        "{:?} {} {} -> {} not in {:?}",
                                        op,
                                        x,
                                        y,
                                        z,
                                        r
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(n > 100_000, "checked {} pairs", n);
    }

    fn fm13_probe(stem: &str) -> Option<String> {
        std::fs::read_to_string(format!(
            "{}/harness/evidence/fm13-cycle77/probes/{}.pd",
            EV, stem
        ))
        .ok()
    }

    /// The queue plan with Rule I / T's internal switch set for this test thread only.
    fn qplan_sw(pd: &str, on: bool) -> Result<QueuePlan, String> {
        RANGE_SWITCH_TEST.with(|c| c.set(Some(on)));
        let r = ControlPlan::build(&parse_patch(pd).expect("parses"))
            .map(|p| p.expect("plan").queue.expect("queue plan"));
        RANGE_SWITCH_TEST.with(|c| c.set(None));
        r
    }

    /// Cycle 77 (w1-fm13, B77 (a)): Rule T on the cycle's probes (fm13-cycle77/design.txt): refused OFF; ON p77a (T1: a
    /// restartable del, 30 ms vs pipe 50) bound 2, p77b (T2: a timer quotient / 4 sets the del, vs pipe 100) bound 3, both
    /// plans record the B62 floor; the negative n77 (a pipe feeder that never clears) refused ON and OFF. A plan Rule I
    /// admits (p76a) records no floor.
    #[test]
    fn b77_rule_t_probe_bounds() {
        for (stem, origin, b) in [
            ("p77a_restart_del_pipe", 11, 2),
            ("p77b_timer_del_pipe", 13, 3),
        ] {
            if let Some(pd) = fm13_probe(stem) {
                let e = pipe_bound_sw(&pd, origin, false).unwrap_err();
                assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}: {}", stem, e);
                assert_eq!(pipe_bound_sw(&pd, origin, true), Ok(b), "{}", stem);
                assert_eq!(
                    qplan_sw(&pd, true).unwrap().sr_floor,
                    Some(TIMED_SR_FLOOR_HZ),
                    "{}",
                    stem
                );
            }
        }
        if let Some(pd) = fm13_probe("n77_pipe_feeder_no_clear") {
            for on in [false, true] {
                let e = qplan_sw(&pd, on).unwrap_err();
                assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
            }
        }
        if let Some(pd) = fm12_probe("p76a_param_pipe_delay") {
            assert_eq!(qplan_sw(&pd, true).unwrap().sr_floor, None);
        }
    }

    /// T1's walk: every Sched(d) needs a Clear(d) before it on its path (own bodies / target 0 start clear).
    #[test]
    fn b77_rule_t_restart_walk() {
        let sched = || QStmt::Sched {
            delay: 3,
            target: 1,
            pay: vec![],
        };
        let cond = || QCond::NonZero(QV::L(0));
        // clear then schedule, twice
        let ok = vec![QStmt::Clear(3), sched(), QStmt::Clear(3), sched()];
        assert_eq!(restart_walk(&ok, 3, false), Some(false));
        // a second Sched without a Clear between
        assert_eq!(
            restart_walk(&[QStmt::Clear(3), sched(), sched()], 3, false),
            None
        );
        // an unknown start (another body) needs the Clear; an own body starts clear
        assert_eq!(restart_walk(&[sched()], 3, false), None);
        assert_eq!(restart_walk(&[sched()], 3, true), Some(false));
        // a Clear in ONE arm only does not cover a Sched after the If
        let one_arm = vec![QStmt::If(cond(), vec![QStmt::Clear(3)], vec![]), sched()];
        assert_eq!(restart_walk(&one_arm, 3, false), None);
        let both = vec![
            QStmt::If(cond(), vec![QStmt::Clear(3)], vec![QStmt::Clear(3)]),
            sched(),
        ];
        assert_eq!(restart_walk(&both, 3, false), Some(false));
        // II's phoreo shape: If(spigot) { Clear; Sched } then Clear; Sched
        let phoreo = vec![
            QStmt::If(cond(), vec![QStmt::Clear(3), sched()], vec![]),
            QStmt::Clear(3),
            sched(),
        ];
        assert_eq!(restart_walk(&phoreo, 3, false), Some(false));
        // a flush of d, another delay's statements, a Call: refused / ignored as documented
        assert_eq!(restart_walk(&[QStmt::Flush(3)], 3, true), None);
        assert_eq!(
            restart_walk(
                &[QStmt::Sched {
                    delay: 4,
                    target: 1,
                    pay: vec![]
                }],
                3,
                false
            ),
            Some(false)
        );
        assert_eq!(
            restart_walk(
                &[QStmt::Call {
                    proc: 0,
                    args: vec![]
                }],
                3,
                true
            ),
            None
        );
    }

    /// The pass-2 walk's constant decisions and point folds are exact for every covered value.
    #[test]
    fn b77_rule_t_decide_and_fold() {
        let mut loc: HashMap<u32, Iv> = HashMap::new();
        loc.insert(0, Iv::k(1.0));
        loc.insert(1, Iv::k(0.0));
        loc.insert(2, Iv::range(0.0, 1.0));
        loc.insert(3, Iv::TOP);
        loc.insert(4, Iv::range(2.0, 5.0));
        let one = 1.0f32.to_bits();
        let sym = 114691694u32;
        assert_eq!(decide_cond(&QCond::BitsEq(QV::L(0), one), &loc), Some(true));
        assert_eq!(
            decide_cond(&QCond::BitsEq(QV::L(0), sym), &loc),
            Some(false)
        );
        // a zero point may be +0 or -0: equal to the bits of 0 is NOT decided, other hashes are false
        assert_eq!(decide_cond(&QCond::BitsEq(QV::L(1), 0), &loc), None);
        assert_eq!(
            decide_cond(&QCond::BitsEq(QV::L(1), 0x8000_0000), &loc),
            None
        );
        assert_eq!(
            decide_cond(&QCond::BitsEq(QV::L(1), one), &loc),
            Some(false)
        );
        // an interval: decided false only when the hash's float lies outside it
        assert_eq!(decide_cond(&QCond::BitsEq(QV::L(2), one), &loc), None);
        assert_eq!(
            decide_cond(&QCond::BitsEq(QV::L(4), one), &loc),
            Some(false)
        );
        assert_eq!(decide_cond(&QCond::BitsEq(QV::L(3), one), &loc), None);
        assert_eq!(decide_cond(&QCond::NonZero(QV::L(1)), &loc), Some(false));
        assert_eq!(decide_cond(&QCond::NonZero(QV::L(4)), &loc), Some(true));
        assert_eq!(decide_cond(&QCond::NonZero(QV::L(2)), &loc), None);
        assert_eq!(decide_cond(&QCond::NonZero(QV::L(3)), &loc), None);
        // point folds: exact (phoreo's (0 + 1) % 2), both zero signs tried; libm ops are not folded
        let f = fold_points(BinOp::ModBi, &QV::L(0), &QV::K(2.0), &loc).unwrap();
        assert_eq!((f.lo, f.hi, f.nan), (1.0, 1.0, false));
        let z = fold_points(BinOp::Div, &QV::K(1.0), &QV::L(1), &loc).unwrap();
        assert_eq!((z.lo, z.hi, z.nan), (0.0, 0.0, false));
        assert!(fold_points(BinOp::Add, &QV::L(2), &QV::K(1.0), &loc).is_none());
        assert!(fold_points(BinOp::Pow, &QV::L(0), &QV::K(2.0), &loc).is_none());
        let lt = fold_points(BinOp::Lt, &QV::L(1), &QV::L(0), &loc).unwrap();
        assert_eq!((lt.lo, lt.hi), (1.0, 1.0));
    }

    /// T2 + T3's arithmetic against hvcc's exact conversions ([T3] [T4] [T6], [M1]), brute force over sr in [8 kHz,
    /// 192 kHz]: (a) a metro period written as max(fl(B * S), 1) samples is >= floor(lo_B r (1 - 1e-5)); (b) for two
    /// timestamps N >= T + Pmin below 2^32, hvcc's `timer` quotient ((float) N - (float) T) / ((float) sr / 1000) is >=
    /// q_lo; (c) for M writes v >= v_lo and X delays x <= hi_x, floor(Dx / Dm) + 1 <= floor(rho) + 1 (the ratio at the
    /// floor bounds every higher rate). Counts the checked cases.
    #[test]
    fn b77_rule_t_elapsed_and_window_brute_force() {
        let ms2s = |ms: f32, sr: f64| -> u64 { (ms.max(0.0) as f64 * sr / 1000.0) as u64 };
        let r_f = TIMED_SR_FLOOR_HZ / 1000.0;
        let mut n = 0u64;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for (lo_b, k) in [(250.0f64, 4.0f32), (200.0, 4.0), (100.0, 1.0), (40.0, 2.0)] {
            let q_lo = (lo_b * (1.0 - 1e-5) - 257.0 / r_f) * (1.0 - 1e-6);
            for i in 0..4000 {
                let sr = if i % 4 == 0 {
                    [8000.0, 44100.0, 48000.0, 96000.0, 192000.0][i % 5]
                } else {
                    8000.0 + (rnd() % 184_001) as f64
                };
                let srf = sr as f32;
                let s = srf / 1000.0;
                // (a) metro period samples
                let b = (lo_b as f32) * (1.0 + (rnd() % 1000) as f32 / 1000.0);
                let dp = (b * s).max(1.0).max(0.0) as u64;
                let pmin = (lo_b * (sr / 1000.0) * (1.0 - 1e-5)).floor() as u64;
                assert!(dp >= pmin.max(1), "sr {} B {}: {} < {}", sr, b, dp, pmin);
                n += 1;
                // (b) the timer quotient for timestamps Pmin apart, near 0 and near 2^32
                for base in [
                    0u64,
                    rnd() % (1 << 24),
                    (1u64 << 32) - pmin - 1 - (rnd() % 1000),
                ] {
                    let t = base;
                    let nn = t + pmin;
                    if nn >= 1 << 32 {
                        continue;
                    }
                    let e = (nn as u32) as f32 - (t as u32) as f32;
                    let q = e / s;
                    assert!(
                        q as f64 >= q_lo,
                        "sr {} T {} N {}: q {} < {}",
                        sr,
                        t,
                        nn,
                        q,
                        q_lo
                    );
                    // (c) the window: M's delay from that quotient / k, X up to hi_x
                    let v = q / k;
                    let v_lo = q_lo / k as f64;
                    let hi_x = 137.5f64;
                    let dm = ms2s(v, sr);
                    let dx = ms2s(hi_x as f32, sr);
                    let den = v_lo * r_f * (1.0 - 1e-9) - 1.0;
                    if den >= 1.0 {
                        let rho = hi_x * r_f * (1.0 + 1e-9) / den;
                        assert!(dm >= 1, "sr {} v {}", sr, v);
                        assert!(
                            dx / dm <= rho.floor() as u64,
                            "sr {} dx {} dm {} rho {}",
                            sr,
                            dx,
                            dm,
                            rho
                        );
                    }
                    n += 1;
                }
            }
        }
        assert!(n > 40_000, "checked {}", n);
    }

    fn fm14_probe(stem: &str) -> Option<String> {
        std::fs::read_to_string(format!(
            "{}/harness/evidence/fm14-cycle78/probes/{}.pd",
            EV, stem
        ))
        .ok()
    }

    /// Cycle 78 (w1-fm14, B77 (a)): T4 on the cycle's probes (fm14-cycle78/design.txt): refused OFF; ON p78a (the direct
    /// `sel` gate: 5 dispatches per reset, 1 reset per 50 ms window -> ceil(10 / 4)) bound 3, p78b (swinger4's spigot
    /// gate, R <= 8 from a host range -> ceil(16 / 4)) bound 4, both record the B62 floor (a metro spaces the resets);
    /// the negative n78 (40 per burst, 10 pass the gate at one ts; hvcc aborts) and judge 77's nj77 refused ON and OFF.
    #[test]
    fn b78_t4_probe_bounds() {
        for (stem, origin, b) in [
            ("p78a_burst_sel_pipe", 17, 3),
            ("p78b_burst_spigot_pipe", 22, 4),
        ] {
            if let Some(pd) = fm14_probe(stem) {
                let e = pipe_bound_sw(&pd, origin, false).unwrap_err();
                assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}: {}", stem, e);
                assert_eq!(pipe_bound_sw(&pd, origin, true), Ok(b), "{}", stem);
                assert_eq!(
                    qplan_sw(&pd, true).unwrap().sr_floor,
                    Some(TIMED_SR_FLOOR_HZ),
                    "{}",
                    stem
                );
            }
        }
        let nj77 = std::fs::read_to_string(format!(
            "{}/harness/evidence/judge-probes-cycle77/probes/nj77_ts0_timer_zero_del_burst.pd",
            EV
        ))
        .ok();
        for pd in [fm14_probe("n78_burst_gate_overflow"), nj77]
            .into_iter()
            .flatten()
        {
            for on in [false, true] {
                let e = qplan_sw(&pd, on).unwrap_err();
                assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
            }
        }
    }

    /// T4.1's walk of one body (M = d1, X = d2): (error, re-arm witnesses, gate witnesses, most X scheds on a path).
    #[allow(clippy::type_complexity)]
    fn t4run(
        body: &[QStmt],
        tracked: &[u32],
        pairs: &HashMap<u32, Vec<u32>>,
    ) -> (
        Option<String>,
        Vec<Option<(u32, f64)>>,
        Vec<Option<(u32, i32, i32)>>,
        u32,
    ) {
        let iv = HashMap::new();
        let mut w = T4Walk {
            x: 2,
            m: 1,
            tracked: tracked.iter().cloned().collect(),
            iv: &iv,
            pairs,
            loc: HashMap::new(),
            rearm: Vec::new(),
            xw: Vec::new(),
            err: None,
        };
        let sts = w.walk(body, vec![T4St::new()]);
        let sx = sts.iter().map(|s| s.sx).max().unwrap_or(0);
        (w.err, w.rearm, w.xw, sx)
    }

    /// T4.1: the re-arm guard and the gate are recognised in phoreo's / swinger4's IR shapes (the direct `sel` form and
    /// the spigot-cell form), an unwitnessed Sched(X) is reported as such, a phase compared with a value it cannot hold
    /// is an unreachable arm, the enforcing pass refuses a second increment on one path, and Rule P's exclusive pairs
    /// keep two sibling gated copies off one path.
    #[test]
    fn b78_t4_walk_gate_and_rearm() {
        let l = QV::L;
        let k = QV::K;
        let sched = |d: u32| QStmt::Sched {
            delay: d,
            target: 1,
            pay: vec![],
        };
        let h3 = 3.0f32.to_bits();
        // phoreo: C = c10, R = 5; swinger: G = c11, m = 4
        let head = vec![
            QStmt::Let(0, QE::Load(10)),
            QStmt::Let(1, QE::Bin(BinOp::Add, l(0), k(1.0))),
            QStmt::Store(10, l(1)),
            QStmt::Let(2, QE::Bin(BinOp::Lte, l(1), k(5.0))),
            QStmt::Let(3, QE::Bin(BinOp::Neq, l(2), k(0.0))),
            QStmt::Store(12, l(3)),
            QStmt::Let(4, QE::Load(12)),
            QStmt::If(
                QCond::NonZero(l(4)),
                vec![QStmt::Clear(1), sched(1)],
                vec![],
            ),
            QStmt::Let(5, QE::Load(11)),
            QStmt::Let(6, QE::Bin(BinOp::Add, l(5), k(1.0))),
            QStmt::Store(11, l(6)),
            QStmt::Let(7, QE::Bin(BinOp::ModBi, l(6), k(4.0))),
        ];
        let np = HashMap::new();
        // the direct form: If BitsEq(phase, 3.0f) { Sched(X) }
        let mut direct = head.clone();
        direct.push(QStmt::If(QCond::BitsEq(l(7), h3), vec![sched(2)], vec![]));
        // (a witness is recorded per path-state that reaches the Sched: the re-arm If leaves two states here)
        let all = |v: &[Option<(u32, i32, i32)>], w: Option<(u32, i32, i32)>| {
            !v.is_empty() && v.iter().all(|x| *x == w)
        };
        let (e, re, xw, sx) = t4run(&direct, &[10, 11], &np);
        assert_eq!(e, None);
        assert_eq!(re, vec![Some((10, 5.0))]);
        assert!(all(&xw, Some((11, 4, 3))), "{:?}", xw);
        assert_eq!(sx, 1);
        // swinger4's spigot form: sel 3 stores the two spigot cells, a later If on one of them sends
        let mut spig = head.clone();
        spig.push(QStmt::If(
            QCond::BitsEq(l(7), 114691694),
            vec![],
            vec![QStmt::If(
                QCond::BitsEq(l(7), h3),
                vec![QStmt::Store(13, k(0.0)), QStmt::Store(14, k(1.0))],
                vec![QStmt::Store(13, k(1.0)), QStmt::Store(14, k(0.0))],
            )],
        ));
        spig.push(QStmt::Let(8, QE::Load(14)));
        spig.push(QStmt::If(QCond::NonZero(l(8)), vec![sched(2)], vec![]));
        let (e, re, xw, sx) = t4run(&spig, &[10, 11], &np);
        assert_eq!(e, None);
        assert_eq!(re, vec![Some((10, 5.0))]);
        assert!(all(&xw, Some((11, 4, 3))), "{:?}", xw);
        assert_eq!(sx, 1);
        // a Sched(X) on the MISS arm has no witness
        let mut miss = head.clone();
        miss.push(QStmt::If(QCond::BitsEq(l(7), h3), vec![], vec![sched(2)]));
        assert!(all(&t4run(&miss, &[], &np).2, None));
        // a phase never equals 5.0f (|5| >= 4): that arm is unreachable, its Sched never counted
        let mut never = head.clone();
        never.push(QStmt::If(
            QCond::BitsEq(l(7), 5.0f32.to_bits()),
            vec![sched(2)],
            vec![],
        ));
        let (_, _, xw, sx) = t4run(&never, &[], &np);
        assert!(xw.is_empty());
        assert_eq!(sx, 0);
        // a re-arm without the guard
        let bare = vec![QStmt::Clear(1), sched(1)];
        assert_eq!(t4run(&bare, &[], &np).1, vec![None]);
        // the enforcing pass: a second increment of G on one path
        let mut twice = direct.clone();
        twice.push(QStmt::Let(9, QE::Load(11)));
        twice.push(QStmt::Let(15, QE::Bin(BinOp::Add, l(9), k(1.0))));
        twice.push(QStmt::Store(11, l(15)));
        assert!(t4run(&twice, &[10, 11], &np).0.is_some());
        // a store of the counter that is not its increment
        let mut other = direct.clone();
        other.push(QStmt::Store(10, k(0.0)));
        assert!(t4run(&other, &[10, 11], &np).0.is_some());
        // two sibling copies of the gated swinger behind an EXCLUSIVE pair (c20, c21): one per path with Rule P's pairs
        let copy = |base: u32| -> Vec<QStmt> {
            vec![
                QStmt::Let(base, QE::Load(11)),
                QStmt::Let(base + 1, QE::Bin(BinOp::Add, l(base), k(1.0))),
                QStmt::Store(11, l(base + 1)),
                QStmt::Let(base + 2, QE::Bin(BinOp::ModBi, l(base + 1), k(4.0))),
                QStmt::If(QCond::BitsEq(l(base + 2), h3), vec![sched(2)], vec![]),
            ]
        };
        let sib = vec![
            QStmt::Let(30, QE::Load(20)),
            QStmt::If(QCond::NonZero(l(30)), copy(40), vec![]),
            QStmt::Let(31, QE::Load(21)),
            QStmt::If(QCond::NonZero(l(31)), copy(50), vec![]),
        ];
        let pairs: HashMap<u32, Vec<u32>> = [(20, vec![21]), (21, vec![20])].into_iter().collect();
        let (e, _, xw, sx) = t4run(&sib, &[11], &pairs);
        assert_eq!(e, None);
        assert!(all(&xw, Some((11, 4, 3))), "{:?}", xw);
        assert_eq!(sx, 1);
        // without the pair facts both copies may run on one path: a second increment, refused
        assert!(t4run(&sib, &[11], &np).0.is_some());
    }

    /// T4.2: a reset body stores integral constants into the counter before every Sched(M) on its path.
    #[test]
    fn b78_t4_reset_walk() {
        let sched = || QStmt::Sched {
            delay: 1,
            target: 1,
            pay: vec![],
        };
        let c = || QCond::NonZero(QV::L(0));
        let phoreo = vec![
            QStmt::Store(10, QV::K(0.0)),
            QStmt::Store(10, QV::K(1.0)),
            QStmt::If(c(), vec![QStmt::Clear(1), sched()], vec![]),
            QStmt::Clear(1),
            sched(),
        ];
        assert_eq!(
            t4_reset_walk(&phoreo, 10, 1, None),
            Ok(Some((1.0, 1.0, true)))
        );
        assert!(t4_reset_walk(&[sched()], 10, 1, None).is_err());
        assert!(t4_reset_walk(&[QStmt::Store(10, QV::L(3))], 10, 1, None).is_err());
        assert!(t4_reset_walk(&[QStmt::Store(10, QV::K(0.5))], 10, 1, None).is_err());
        let one_arm = vec![
            QStmt::If(c(), vec![QStmt::Store(10, QV::K(3.0))], vec![]),
            sched(),
        ];
        assert!(t4_reset_walk(&one_arm, 10, 1, None).is_err());
        let both = vec![
            QStmt::If(
                c(),
                vec![QStmt::Store(10, QV::K(2.0))],
                vec![QStmt::Store(10, QV::K(5.0))],
            ),
            sched(),
        ];
        assert_eq!(
            t4_reset_walk(&both, 10, 1, None),
            Ok(Some((2.0, 5.0, true)))
        );
        // a path that stores without scheduling is still a reset (its value counts), a body without either is none
        let store_only = vec![QStmt::If(c(), vec![QStmt::Store(10, QV::K(4.0))], vec![])];
        assert_eq!(
            t4_reset_walk(&store_only, 10, 1, None),
            Ok(Some((4.0, 4.0, false)))
        );
        assert_eq!(t4_reset_walk(&[QStmt::Clear(1)], 10, 1, None), Ok(None));
    }

    /// T4.5 / T4.4 by brute force: (a) among k consecutive f32 increments of a counter (hvcc's `+ 1`, saturating at
    /// 2^24) at most ceil(k / |m|) give ModBi(g, m) with v's bits, for every m, v and start T4 accepts (it refuses a
    /// (m, v) a saturated counter would hit); (b) a random schedule of resets (at ts 0, then >= Pmin apart) and of at
    /// most J dispatches between two resets never puts more than (floor(W / Pmin) + 2) J dispatches in a closed window
    /// of W samples. Counts the checked cases.
    #[test]
    fn b78_t4_counting_brute_force() {
        let mut n = 0u64;
        for m in [2i32, 3, 4, 5, 7, 8, -4] {
            for v in -(m.abs() - 1)..m.abs() {
                if rt_binop(BinOp::ModBi, 16777216.0, m as f32).to_bits() == (v as f32).to_bits() {
                    continue; // T4 refuses this gate
                }
                let starts: Vec<f32> = (-40..40)
                    .map(|x| x as f32)
                    .chain((0..40).map(|x| 16777216.0 - x as f32))
                    .collect();
                for g0 in starts {
                    for kk in 1..=40u32 {
                        let mut g = g0;
                        let mut hits = 0u32;
                        for _ in 0..kk {
                            g += 1.0;
                            if rt_binop(BinOp::ModBi, g, m as f32).to_bits() == (v as f32).to_bits()
                            {
                                hits += 1;
                            }
                        }
                        let cap = kk.div_ceil(m.unsigned_abs());
                        assert!(
                            hits <= cap,
                            "m {} v {} g0 {} k {}: {} hits > {}",
                            m,
                            v,
                            g0,
                            kk,
                            hits,
                            cap
                        );
                        n += 1;
                    }
                }
            }
        }
        // (b) xorshift schedules
        let mut s: u64 = 0x9e3779b97f4a7c15;
        let mut rnd = |lim: u64| -> u64 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s % lim.max(1)
        };
        for _ in 0..4000 {
            let pmin = 1 + rnd(3000);
            let w = rnd(3 * pmin);
            let j = 1 + rnd(20);
            let mut resets = vec![0u64];
            while resets.len() < 12 {
                let last = *resets.last().unwrap();
                resets.push(last + pmin + rnd(2 * pmin));
            }
            let mut disp: Vec<u64> = Vec::new();
            for (i, r) in resets.iter().enumerate() {
                let end = resets.get(i + 1).cloned().unwrap_or(r + 4 * pmin);
                let cnt = rnd(j + 1);
                let mut t = *r;
                for _ in 0..cnt {
                    t += rnd(1 + (end - t) / 3);
                    disp.push(t);
                }
            }
            disp.sort_unstable();
            let n_e = w / pmin + 1;
            let cap = (n_e + 1) * j;
            let mut lo = 0usize;
            for hi in 0..disp.len() {
                while disp[hi] - disp[lo] > w {
                    lo += 1;
                }
                assert!((hi - lo + 1) as u64 <= cap, "W {} Pmin {} J {}", w, pmin, j);
            }
            n += 1;
        }
        assert!(n > 100_000, "checked {}", n);
    }

    /// B48: the timing argument's window bound holds for every sr (brute force over the
    /// exact hvcc sample arithmetic for the shapes above, sr 1 Hz .. 192 kHz).
    #[test]
    fn b48_window_holds_for_every_sample_rate() {
        for (p, x) in [
            (5.0f32, 2.0f32),
            (4.0, 8.0),
            (2.0, 7.0),
            (0.3, 1.0),
            (1000.0, 1500.0),
        ] {
            let alpha = p as f64 / 1000.0 * (1.0 - 1e-5);
            let xp = x as f64 / 1000.0 * (1.0 + 1e-6);
            let window = ((2.0 * xp / alpha).ceil() - 1.0).max(0.0) as u64 + 1;
            for sr in (1..=192_000u32).step_by(7) {
                let srf = sr as f32;
                // metro.pd: max(1, period * (sr / 1000)) -> (hv_uint32_t) fmaxf(0, v)
                let dm = (p * (srf / 1000.0)).max(1.0) as u64;
                let dx = ((x.max(0.0) as f64) * sr as f64 / 1000.0) as u64;
                assert!(
                    dx / dm < window,
                    "p {} x {} sr {}: {} / {} vs {}",
                    p,
                    x,
                    sr,
                    dx,
                    dm,
                    window
                );
            }
        }
    }

    /// B51: the print label hvcc prints (its C string literal reading of the token).
    #[test]
    fn b51_print_labels() {
        for (tok, want) in [
            ("a b", Some("a b")),
            ("a  b", Some("a  b")),
            (" ab", Some(" ab")),
            ("a\\\\b", Some("a\\b")),
            ("a\"b", None),
            ("a\\,b", None),
            ("a\\;b", None),
            ("a\\$1", None),
            ("ab\\", None),
            ("ab\\\\", None),
            ("a$b", None),
        ] {
            assert_eq!(c_literal_label(tok).as_deref(), want, "{:?}", tok);
        }
        let n = |b: &str| Node {
            index: 2,
            kind: NodeKind::Object,
            name: "print".into(),
            args: vec![],
            body: vec![b.to_string()],
        };
        assert_eq!(print_label(&n("a b")), Ok("a b".to_string()));
        assert!(print_label(&n("a\\$1"))
            .unwrap_err()
            .contains("print label `a\\$1`"));
    }
}

/// Cycle 50 (w1-tables): control tables (B19 step 13), quotes
/// harness/evidence/tables-cycle50/hvcc_quotes.txt.
#[cfg(test)]
mod tables_tests {
    use super::*;
    use crate::pdtree::parse_patch_file;

    fn pp(text: &str) -> Patch {
        parse_patch_file("t.pd", text).expect("parses")
    }

    fn prints(p: &ControlPlan) -> Vec<String> {
        p.root_ops
            .iter()
            .filter_map(|o| match o {
                CtlOp::Print { label, atoms } => Some(format!(
                    "{}: {}",
                    label,
                    atoms
                        .iter()
                        .map(|x| match x {
                            MAtom::F(v) => format!("{}", v),
                            other => format!("{:?}", other),
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                )),
                _ => None,
            })
            .collect()
    }

    /// `#X array` + `#A` as pd2hv reads them ([P1] [P3] [P5]): a short `#A` is zero-padded, a long
    /// one grows the table, a second row is APPENDED (its start index ignored), a row with a
    /// non-number is skipped whole, `NAME @hv_table` is extern; a `table` object without a size
    /// has length 0 ([P6]).
    #[test]
    fn table_defs_read_as_hvcc() {
        let p = pp("#N canvas 0 0 100 100 10;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array a 4 float 3;\n#A 0 1 2;\n\
             #X coords 0 1 4 -1 200 140 1;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array b\\ @hv_table 1 float 3;\n#A 0 5 6;\n\
             #A 7 7;\n#A 0 x 9;\n#X coords 0 1 1 -1 200 140 1;\n#X restore 10 10 graph;\n\
             #X obj 10 10 table c;\n#X obj 10 10 table d 3;\n");
        let d = table_defs(&p).expect("accepted");
        let names: Vec<&str> = d.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c", "d"]);
        // B59: declared 4 + 2 values -> extended by max(4, 2) - 4 = 0 -> [1 2] length 2;
        // declared 1 + 3 values -> extended by 3 - 1 = 2 zeros -> [5 6 7 0 0] length 5.
        assert_eq!((d[0].len, d[0].init.clone()), (2, vec![1.0, 2.0]));
        assert_eq!((d[1].len, d[1].is_extern), (5, true));
        assert_eq!(d[1].init, vec![5.0, 6.0, 7.0, 0.0, 0.0]);
        assert_eq!((d[2].len, d[3].len), (0, 3));
        assert_eq!(d[3].init, vec![0.0; 3]);
        // `{float(v)}f`: the decimal rounded once to binary32
        let q = pp(
            "#N canvas 0 0 100 100 10;\n#N canvas 0 22 450 278 (subpatch) 0;\n\
             #X array e 1 float 3;\n#A 0 -0.528575;\n#X restore 10 10 graph;\n",
        );
        assert_eq!(table_defs(&q).unwrap()[0].init[0], -0.528575f32);
    }

    /// B59 (cycle 51): pd2hv finalizes an array only at its canvas's `#X restore` or at the next
    /// `#X array` of the same canvas; a finalized array is extended by `max(d, n) - d` zeros and
    /// its length is then the number of values (j23: d 3 + 4 values -> length 5; d 5 + 2 -> 2). A
    /// ROOT-canvas array that is the last of its canvas is never finalized: length = n.
    #[test]
    fn table_defs_b59_finalize() {
        let p = pp("#N canvas 0 0 100 100 10;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array tj 3 float 3;\n#A 0 1 2;\n\
             #A 5 3 4;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array tk 5 float 3;\n#A 0 7 8;\n\
             #X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array te 4 float 0;\n\
             #X restore 10 10 graph;\n\
             #X array r1 2 float 3;\n#A 0 1 2 3;\n#X array r2 2 float 3;\n#A 0 4 5 6;\n");
        let d = table_defs(&p).expect("accepted");
        let got: Vec<(&str, u32, Vec<f32>)> = d
            .iter()
            .map(|t| (t.name.as_str(), t.len, t.init.clone()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("tj", 5, vec![1.0, 2.0, 3.0, 4.0, 0.0]),
                ("tk", 2, vec![7.0, 8.0]),
                ("te", 4, vec![0.0; 4]),
                // r1 is finalized by r2 (same canvas): 2 + 3 values -> [1 2 3 0] length 4
                ("r1", 4, vec![1.0, 2.0, 3.0, 0.0]),
                // r2 is the last array of the ROOT canvas: never finalized -> length 3
                ("r2", 3, vec![4.0, 5.0, 6.0]),
            ]
        );
    }

    /// Shapes hvcc rejects (or whose reading is not verified) are refused, positioned.
    #[test]
    fn table_defs_refusals() {
        let e =
            |t: &str| table_defs(&pp(&format!("#N canvas 0 0 100 100 10;\n{}", t))).unwrap_err();
        let dup = e("#X obj 10 10 table t 2;\n#X obj 10 10 table t 3;\n");
        assert!(
            dup.contains("`table` (node 1)") && dup.contains("a second table of the same name")
        );
        assert!(dup.contains(HVCC_REJECTS));
        assert!(e("#X obj 10 10 table a-b 2 @hv_table;\n").contains("letters, digits and `_`"));
        assert!(e("#X obj 10 10 table t 2.5;\n").contains("not a non-negative integer"));
        assert!(e("#X obj 10 10 table 5 2;\n").contains("numeric `table` name"));
        assert!(e("#X obj 10 10 table t 1048577;\n").contains("more than the 1048576"));
        let inf = e(
            "#N canvas 0 22 450 278 (subpatch) 0;\n#X array a 2 float 3;\n#A 0 1 inf;\n\
                     #X restore 10 10 graph;\n",
        );
        assert!(inf.starts_with("t.pd:3:1: control table `a`") && inf.contains("not finite"));
        // a nameless `table` is left to B50 (unchanged text), not refused here
        assert_eq!(
            table_defs(&pp("#N canvas 0 0 100 100 10;\n#X obj 10 10 table;\n")),
            Ok(vec![])
        );
    }

    const READ: &str = "#N canvas 0 0 100 100 10;\n\
        #N canvas 0 22 450 278 (subpatch) 0;\n#X array ra 3 float 3;\n#A 0 1 2 3;\n#X restore 10 10 graph;\n\
        #N canvas 0 22 450 278 (subpatch) 0;\n#X array rb 2 float 3;\n#A 0 7 8;\n#X restore 10 10 graph;\n\
        #X obj 10 10 tabread ra;\n#X obj 10 10 print d;\n#X obj 10 10 loadbang;\n";

    fn seq(head: &str, first: usize, steps: &[(&str, usize, usize)]) -> String {
        // node `first` = loadbang, first+1 = `t b ... b`, then one msg per step (in order)
        let n = steps.len();
        let mut s = head.to_string();
        s += &format!("#X obj 10 10 t {};\n", vec!["b"; n].join(" "));
        for (body, _, _) in steps {
            s += &format!("#X msg 10 10 {};\n", body);
        }
        s += &format!("#X connect {} 0 {} 0;\n", first, first + 1);
        for (i, (_, dst, inlet)) in steps.iter().enumerate() {
            let m = first + 2 + i;
            s += &format!("#X connect {} {} {} 0;\n", first + 1, n - 1 - i, m);
            s += &format!("#X connect {} 0 {} {};\n", m, dst, inlet);
        }
        s
    }

    /// cTabread + tabread.pd ([C6] [P9]): clamp to [0, len-1] of the CREATION-ARG table, then
    /// `x < size` of the current one; `set` retargets (an unknown name -> NULL, no output).
    #[test]
    fn tabread_clamp_set_and_null() {
        let r = 2;
        let pd = format!(
            "{}#X connect 2 0 3 0;\n",
            seq(
                READ,
                4,
                &[
                    ("-1", r, 0),
                    ("1.9", r, 0),
                    ("9", r, 0),
                    ("set rb", r, 0),
                    ("1", r, 0),
                    ("2", r, 0),
                    ("set nosuch", r, 0),
                    ("0", r, 0),
                    ("set ra", r, 0),
                    ("0", r, 0),
                ],
            )
        );
        let p = ControlPlan::build(&pp(&pd))
            .expect("lowered")
            .expect("a plan");
        assert_eq!(prints(&p), ["d: 1", "d: 2", "d: 3", "d: 8", "d: 1"]);
    }

    /// cTabwrite ([C7]): x starts at 0; an index >= size (or < 0) leaves x; a fractional one
    /// truncates; `set` keeps x; the writes are visible to a tabread of the same table.
    #[test]
    fn tabwrite_index_rules_and_read_back() {
        let head =
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 table tw 3;\n#X obj 10 10 table tx 5;\n\
            #X obj 10 10 tabwrite tw;\n#X obj 10 10 tabread tx;\n#X obj 10 10 print b;\n\
            #X obj 10 10 loadbang;\n";
        let (w, r) = (2, 3);
        let pd = format!(
            "{}#X connect 3 0 4 0;\n",
            seq(
                head,
                5,
                &[
                    ("4", w, 1),
                    ("7", w, 0),
                    ("2.9", w, 1),
                    ("9", w, 0),
                    ("-1", w, 1),
                    ("set tx", w, 0),
                    ("6", w, 0),
                    ("2", r, 0),
                    ("0", r, 0),
                ],
            )
        );
        let p = ControlPlan::build(&pp(&pd))
            .expect("lowered")
            .expect("a plan");
        assert_eq!(prints(&p), ["b: 6", "b: 0"]);
    }

    /// Refusals inside the simulation name the user's box; a missing / argless table keeps or
    /// names hvcc's verdict (B26: a tabread of an undeclared table keeps its pre-cycle-50 text).
    #[test]
    fn table_simulation_refusals() {
        let base =
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 table w1 5;\n#X obj 10 10 table w2 2;\n\
            #X obj 10 10 tabwrite w1;\n#X obj 10 10 loadbang;\n";
        let pd = seq(base, 3, &[("4", 2, 1), ("set w2", 2, 0), ("1", 2, 0)]);
        let e = ControlPlan::build(&pp(&pd)).unwrap_err();
        assert!(
            e.contains("a write at index 4 of `w2`") && e.contains("(inside `tabwrite`, node 2)")
        );
        let none = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 10 1;\n\
            #X obj 10 10 tabread t;\n#X obj 10 10 print p;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        assert_eq!(
            ControlPlan::build(&pp(none)).unwrap_err(),
            "control: `tabread` (node 2): tables are outside the static loadbang schedule"
        );
        let argless = none.replace("tabread t;", "tabread;");
        let e = ControlPlan::build(&pp(&argless)).unwrap_err();
        assert!(e.contains("ERROR_MISSING_REQUIRED_ARGUMENT") && e.contains(HVCC_REJECTS));
    }

    /// Synchronous recursion deeper than the queue path's MAX_DEPTH (256) is simulated (test-array's
    /// 100-step loop through `tabread`): a 300-step `f` / `+ 1` / `sel 300` counter.
    #[test]
    fn deep_finite_recursion_is_simulated() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 10 t b;\n\
            #X obj 10 10 f;\n#X obj 10 10 + 1;\n#X obj 10 10 sel 300;\n#X obj 10 10 t b;\n\
            #X obj 10 10 print n;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
            #X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 1 0;\n#X connect 4 0 6 0;\n";
        let p = ControlPlan::build(&pp(pd))
            .expect("lowered")
            .expect("a plan");
        assert_eq!(prints(&p), ["n: Bang"]);
    }

    /// is_control_only: a named, unconnected `table` (hvcc's test-table) and a resolvable tabread.
    #[test]
    fn control_only_with_tables() {
        assert!(is_control_only(&pp(
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 table hello 256;\n"
        )));
        assert!(!is_control_only(&pp(
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 tabread nosuch;\n"
        )));
        assert!(is_control_only(&pp(
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 table t 2;\n#X obj 10 10 tabread t;\n"
        )));
    }
}

/// Cycle 51 (B19 step 14): `desugar_gui`, rule by rule (gui-cycle51/hvcc_quotes.txt [G1]-[G18]).
#[cfg(test)]
mod gui_tests {
    use super::*;
    use crate::pdtree::parse_patch_file;

    fn pp(text: &str) -> Patch {
        parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
    }
    const HSL: &str = "hsl 128 15 0 127 0 0";
    const TAIL: &str = "empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";

    fn class(p: &Patch, i: usize) -> (NodeKind, String, Vec<Arg>) {
        let n = p.node(i).expect("node");
        (n.kind, n.name.clone(), n.args.clone())
    }

    /// floatatom -> `f`, the float-bodied IEM GUIs -> `float 0`; the generated sends come first,
    /// then the receives, each in object order, wired after every `#X connect` ([G4]).
    #[test]
    fn floatatom_and_iem_become_their_library_body() {
        let p = pp(&format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s in;\n\
             #X floatatom 0 0 5 0 0 0 - in out;\n#X obj 0 0 {} out2 in2 {};\n\
             #X obj 0 0 s in2;\n#X obj 0 0 print p;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 5 0;\n#X connect 3 0 6 0;\n",
            HSL, TAIL
        ));
        assert_eq!(
            p.node(3).unwrap().body[5..7],
            ["in".to_string(), "out".to_string()]
        );
        let d = desugar_gui(&p);
        assert_eq!(class(&d, 3), (NodeKind::Object, "f".into(), vec![]));
        assert_eq!(
            class(&d, 4),
            (NodeKind::Object, "float".into(), vec![Arg::Num(0.0)])
        );
        let added: Vec<(String, Vec<Arg>)> = d.nodes[7..]
            .iter()
            .map(|n| (n.name.clone(), n.args.clone()))
            .collect();
        let s = |x: &str| vec![Arg::Sym(x.to_string())];
        assert_eq!(
            added,
            vec![
                ("send".into(), s("out")),
                ("send".into(), s("out2")),
                ("receive".into(), s("in")),
                ("receive".into(), s("in2")),
            ]
        );
        let tail: Vec<(usize, usize)> = d.edges[p.edges.len()..]
            .iter()
            .map(|e| (e.src_node, e.dst_node))
            .collect();
        assert_eq!(tail, vec![(3, 7), (4, 8), (9, 3), (10, 4)]);
        assert_eq!(&d.edges[..p.edges.len()], &p.edges[..]);
    }

    /// A shape whose hvcc reading is not proven is left exactly as it was (its refusal is kept).
    #[test]
    fn unproven_shapes_are_left_alone() {
        let same = |t: &str| {
            let p = pp(t);
            assert_eq!(desugar_gui(&p), p, "{}", t);
        };
        // receive name with no in-patch sender (host input) whose output reaches a signal object,
        // or with no outgoing connection (cycle 52: with a control-only outgoing edge it is kept)
        same(&format!(
            "#X obj 0 0 {} empty rx {};\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            HSL, TAIL
        ));
        same(&format!("#X obj 0 0 {} empty rx {};\n", HSL, TAIL));
        // a numeric / `$` name
        same(&format!(
            "#X obj 0 0 {} 5 empty {};\n#X obj 0 0 loadbang;\n#X connect 1 0 0 0;\n",
            HSL, TAIL
        ));
        same("#X floatatom 0 0 5 0 0 0 - - \\$1;\n");
        // a second receiver of the name
        same(&format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 s rx;\n#X obj 0 0 {} empty rx {};\n#X obj 0 0 r rx;\n\
             #X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 2 0 4 0;\n",
            HSL, TAIL
        ));
        // a connection to inlet 1; a record too short for pd2hv's index
        same("#X obj 0 0 loadbang;\n#X floatatom 0 0 5 0 0 0 - - -;\n#X connect 0 0 1 1;\n");
        same("#X obj 0 0 loadbang;\n#X floatatom 0 0 5 0 0;\n#X connect 0 0 1 0;\n");
        // send == receive
        same(&format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 s x;\n#X obj 0 0 {} x x {};\n#X connect 0 0 1 0;\n",
            HSL, TAIL
        ));
        // an unnamed bng / tgl keeps its cycle-43 / cycle-47 path untouched; a connected symbolatom
        same("#X obj 0 0 loadbang;\n#X obj 0 0 bng 15 250 50 0 empty empty empty 17 7 0 10 -1 -1 -1;\n\
              #X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
        same("#X obj 0 0 loadbang;\n#X symbolatom 0 0 10 0 0 0 - - -;\n#X connect 0 0 1 0;\n");
    }

    /// Inert: FED but its value never leaves -> a comment, its inputs dropped; an unconnected
    /// floatatom stays a lowered `f` (B50); an unconnected symbolatom is a comment.
    #[test]
    fn dead_ends_and_unconnected_atoms() {
        let p = pp(&format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 vradio 15 1 0 8 empty empty empty 0 -8 0 10 -1 -1 -1 0;\n\
             #X floatatom 0 0 5 0 0 0 - - -;\n#X symbolatom 0 0 10 0 0 0 - - -;\n\
             #X obj 0 0 {} empty empty {};\n#X connect 0 0 1 0;\n",
            HSL, TAIL
        ));
        let d = desugar_gui(&p);
        assert_eq!(class(&d, 1), (NodeKind::Placeholder, "text".into(), vec![]));
        assert!(d.edges.is_empty());
        assert_eq!(class(&d, 2), (NodeKind::Object, "f".into(), vec![]));
        assert_eq!(class(&d, 3), (NodeKind::Placeholder, "text".into(), vec![]));
        assert_eq!(class(&d, 4).1, "float");
        assert_eq!(d.nodes.len(), p.nodes.len());
    }

    /// A NAMED bng / tgl keeps its library expansion: only its names are cleared (they become the
    /// generated send / receive); the receive may be fed by another GUI's send.
    #[test]
    fn named_bng_tgl_names_cleared() {
        let p = pp(
            "#X obj 0 0 loadbang;\n#X obj 0 0 bng 15 250 50 0 b_s empty empty 17 7 0 10 -1 -1 -1;\n\
             #X obj 0 0 tgl 15 0 t_s b_s empty 17 7 0 10 -1 -1 -1 0 1;\n#X obj 0 0 r t_s;\n\
             #X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n",
        );
        let d = desugar_gui(&p);
        let e = Arg::Sym("empty".into());
        assert_eq!(
            (
                d.node(1).unwrap().args[4].clone(),
                d.node(1).unwrap().args[5].clone()
            ),
            (e.clone(), e.clone())
        );
        assert_eq!(
            (
                d.node(2).unwrap().args[2].clone(),
                d.node(2).unwrap().args[3].clone()
            ),
            (e.clone(), e)
        );
        let names: Vec<&str> = d.nodes[5..].iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["send", "send", "receive"]);
    }
}

/// Cycle 52 (w1-hostrecv): D102 host-less receives, `list store` `send`, the `symbol` hash name.
#[cfg(test)]
mod hostrecv_tests {
    use super::*;
    use crate::pdtree::parse_patch_file;

    fn pp(text: &str) -> Patch {
        parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
    }
    fn build(text: &str) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(&pp(text)))
    }

    /// D102: a receive with no in-patch sender is lowered (it never fires) with ONE warning per
    /// name, naming the first receive; a bus with a sender gets none.
    #[test]
    fn hostless_receive_lowered_with_one_warning_per_name() {
        let p = build(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s bus;\n#X obj 0 0 r bus;\n\
             #X obj 0 0 print A;\n#X obj 0 0 r nobody;\n#X obj 0 0 print B;\n#X obj 0 0 r nobody;\n\
             #X obj 0 0 print C;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
             #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n",
        )
        .expect("lowers")
        .expect("has control");
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
        let w = &p.warnings[0];
        assert!(
            w.starts_with("pdlang: warning: control: `r` (node 5): receive `nobody`"),
            "{}",
            w
        );
        assert!(
            w.contains("host message input is not implemented (B60)"),
            "{}",
            w
        );
        // The trace: only the bus fires.
        let prints: Vec<String> = p
            .all_ops()
            .filter_map(|o| match o {
                CtlOp::Print { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(prints, ["A"]);
    }

    /// A host-less receive whose output can reach a signal object keeps its refusal. Cycle 58 (B60
    /// step 3): `@hv_param` / `@hv_event` receives are no longer refused (D102's exception ends):
    /// they are host receivers of a queue plan with a descriptor entry.
    #[test]
    fn hostless_receive_to_signal_and_extern_receives_stay_refused() {
        let e = build(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 print p;\n#X obj 0 0 r f;\n\
             #X obj 0 0 osc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        )
        .unwrap_err();
        assert!(e.contains("`r` (node 3): runtime / host input"), "{}", e);
        for (ext, ptype) in [("@hv_param", 0), ("@hv_event", 2)] {
            let p = build(&format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 print p;\n#X obj 0 0 r g {};\n\
                 #X obj 0 0 print q;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
                ext
            ))
            .unwrap()
            .unwrap();
            let q = p.queue.expect("a queue plan");
            assert!(q.targets.iter().any(|t| t.host == Some(hv_hash_str("g"))));
            assert_eq!(
                q.params
                    .iter()
                    .map(|x| (x.name.as_str(), x.ptype))
                    .collect::<Vec<_>>(),
                vec![("g", ptype)]
            );
        }
    }

    /// A patch refused later (after a host-less receive was accepted) still names the receive's
    /// pre-cycle-52 refusal (B26: no corpus-errors text moves).
    #[test]
    fn later_refusal_reports_the_receive_as_before() {
        let e = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 r nobody;\n#X obj 0 0 print p;\n\
             #X obj 0 0 realtime;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 2 0;\n",
        )
        .unwrap_err();
        assert!(e.contains("`r` (node 1): runtime / host input"), "{}", e);
    }

    /// `list store` `send`: a deferred event per print behind each receiver (timed path), the
    /// receivers fed by it get no warning, a host-less one does.
    #[test]
    fn list_store_send_is_deferred_and_proves_its_receivers() {
        let p = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7 8;\n#X msg 0 0 send foo;\n\
             #X obj 0 0 list store;\n#X obj 0 0 print L;\n#X obj 0 0 r foo;\n#X obj 0 0 print F;\n\
             #X obj 0 0 r bar;\n#X obj 0 0 print B;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
             #X connect 1 1 2 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
             #X connect 6 0 7 0;\n#X connect 8 0 9 0;\n",
        )
        .expect("lowers")
        .expect("has control");
        let t = p.timed.as_ref().expect("timed path");
        assert!(t.leaves.iter().all(|l| l.is_empty()));
        assert_eq!(t.deferred.len(), t.leaves.len());
        let d = &t.deferred[0];
        assert_eq!(d.len(), 1);
        assert!(d[0].ts.is_empty(), "sent at the loadbang instant (ts 0)");
        assert_eq!(
            t.templates[d[0].tpl],
            (
                "F".to_string(),
                vec![TAtom::C(MAtom::F(7.0)), TAtom::C(MAtom::F(8.0))]
            )
        );
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
        assert!(p.warnings[0].contains("receive `bar`"), "{:?}", p.warnings);
    }

    /// The `send` refusals: a non-symbol name; a receiver that feeds anything but `print`.
    #[test]
    fn list_store_send_refusals() {
        let head = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 3;\n";
        let tail = "#X obj 0 0 list store;\n#X obj 0 0 print L;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 3 0;\n#X connect 1 1 2 0;\n#X connect 2 0 4 1;\n\
                    #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
        let e = build(&format!("{}#X msg 0 0 send 5;\n{}", head, tail)).unwrap_err();
        assert!(e.contains(LS_SEND_NAME_REFUSAL), "{}", e);
        let e = build(&format!(
            "{}#X msg 0 0 send foo;\n{}#X obj 0 0 r foo;\n#X obj 0 0 + 1;\n#X obj 0 0 print F;\n\
             #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n",
            head, tail
        ))
        .unwrap_err();
        assert!(
            e.contains("`r` (node 6)") && e.contains(LS_SEND_RECV_REFUSAL),
            "{}",
            e
        );
        // A `send` with no name element does nothing (HvControlList.c:449-452).
        let p = build(&format!("{}#X msg 0 0 send;\n{}", head, tail)).expect("lowers");
        assert!(p.is_some());
    }

    /// `symbol <word>` -> `send $1` -> `list store`: the hash names the receiver; the same hash
    /// stored by `append` is refused with the cycle-49 text; `symbol <word>` -> print is refused
    /// at expansion as before (r49_02).
    #[test]
    fn symbol_hash_only_as_a_send_name() {
        let body = |cmd: &str| {
            format!(
                "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 1 2;\n#X obj 0 0 symbol foo;\n\
                 #X msg 0 0 {} \\$1;\n#X obj 0 0 list store;\n#X obj 0 0 print L;\n#X obj 0 0 r foo;\n\
                 #X obj 0 0 print F;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n\
                 #X connect 2 0 5 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                 #X connect 7 0 8 0;\n",
                cmd
            )
        };
        let p = build(&body("send")).expect("lowers").expect("has control");
        let t = p.timed.as_ref().expect("timed");
        assert_eq!(t.deferred[0].len(), 1);
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        let e = build(&body("append")).unwrap_err();
        assert!(
            e.contains("`symbol` (node 3)") && e.contains(SYMBOL_HASH_ARG_REFUSAL),
            "{}",
            e
        );
        let e = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 symbol foo;\n#X obj 0 0 print;\n\
                       #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        )
        .unwrap_err();
        assert!(
            e.contains("`symbol` (node 1)") && e.contains(SYMBOL_HASH_ARG_REFUSAL),
            "{}",
            e
        );
    }

    /// desugar_gui keeps a GUI whose receive name has no sender only if it has an outgoing edge
    /// and cannot reach a signal object; the warning names the GUI box.
    #[test]
    fn gui_hostless_receive() {
        let tail = "empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
        let p = build(&format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 print p;\n\
             #X obj 0 0 hsl 128 15 0 127 0 0 empty knob {};\n#X obj 0 0 print g;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
            tail
        ))
        .expect("lowers")
        .expect("has control");
        assert_eq!(p.warnings.len(), 1);
        assert!(
            p.warnings[0].contains("`hsl` (node 3): receive `knob`"),
            "{:?}",
            p.warnings
        );
        // Unconnected: left as it was (refused, s48_r05's shape).
        let d = desugar_gui(&pp(&format!(
            "#X obj 0 0 hsl 128 15 0 127 0 0 empty knob {};\n",
            tail
        )));
        assert_eq!(d.node(0).unwrap().name, "hsl");
    }
}

/// Cycle 53 (w1-sigctl): signal -> control (`snapshot~`, `threshold~`) on the timed path.
#[cfg(test)]
mod sigctl_tests {
    use super::*;
    use crate::pdtree::parse_patch_file;

    fn build(text: &str) -> Result<Option<ControlPlan>, String> {
        let p = parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text))
            .expect("parses");
        ControlPlan::build(&desugar_gui(&p))
    }
    const S: f32 = TS_ONE_SAMPLE;

    /// The one-sample term is an exact constant 1 at every sr, never "dominated" by an ms term.
    #[test]
    fn one_sample_term_comparisons() {
        assert_eq!(ts_eval(&[S, 5.0], 48000.0), 241);
        assert_eq!(ts_eval(&[S, S], 44100.0), 2);
        assert_eq!(decide_le(&[S], &[], &[]).2, Some(false));
        assert_eq!(decide_le(&[], &[S], &[]).2, Some(true));
        assert_eq!(decide_le(&[S, 5.0], &[S, 5.0], &[]).2, Some(true));
        assert_eq!(decide_le(&[S, S], &[S], &[]).2, Some(false));
        assert!(
            !dominated(&[S], &[1.0]),
            "1 sample <= floor(1 ms * r) fails for r < 1"
        );
        // 1 sample vs 5 ms: not provable for every r: a fork.
        assert_eq!(decide_le(&[S], &[5.0], &[]).2, None);
        // le_constraint without the term is the cycle-45 formula.
        const E: f64 = 1e-9;
        assert_eq!(
            le_constraint(&[2.0], &[3.0], true),
            (2.0 * (1.0 - E) - 3.0 * (1.0 + E), 1.0, true)
        );
    }

    /// `threshold~` args as sSchmitt_init stores them; non-numbers and an overflowing dead time
    /// are refused.
    #[test]
    fn threshold_args() {
        let n = |args: &str| -> Node {
            let p = parse_patch_file(
                "t.pd",
                &format!(
                    "#N canvas 0 0 100 100 10;\n#X obj 0 0 threshold~ {};\n",
                    args
                ),
            )
            .unwrap();
            p.nodes[0].clone()
        };
        assert_eq!(thr_args(&n("1 -5 0.1")).unwrap(), (1.0, 0.0, 0.1f32, 0.0));
        assert_eq!(thr_args(&n("")).unwrap(), (0.0, 0.0, 0.0, 0.0));
        assert!(thr_args(&n("a")).unwrap_err().contains(SIGCTL_ARGS_REFUSAL));
        assert!(thr_args(&n("1 2 3 4 5"))
            .unwrap_err()
            .contains(SIGCTL_ARGS_REFUSAL));
        assert!(thr_args(&n("1 2e+07"))
            .unwrap_err()
            .contains(SIGCTL_DEB_REFUSAL));
    }

    /// Two messages into `snapshot~` before its read store ONE timestamp: one read, one output
    /// stamped one sample later; the plan carries the snapshot and the Snap atom.
    #[test]
    fn snapshot_one_slot_and_plus_one_sample() {
        let p = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 phasor~ 375;\n#X obj 0 0 snapshot~;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 3 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        )
        .unwrap()
        .unwrap();
        assert_eq!(p.sigctl.as_ref().unwrap().snaps, vec![3]);
        let tp = p.timed.as_ref().unwrap();
        let leaf = &tp.leaves[tp.leaf_at(48000.0)];
        let arms = leaf
            .iter()
            .filter(|e| tp.act(e.tpl) == TAct::SnapArm(0))
            .count();
        assert_eq!(arms, 1);
        let prints: Vec<&TEvent> = leaf
            .iter()
            .filter(|e| tp.act(e.tpl) == TAct::Print)
            .collect();
        assert_eq!(prints.len(), 1);
        assert_eq!(prints[0].ts, vec![TS_ONE_SAMPLE]);
        assert_eq!(
            tp.templates[prints[0].tpl],
            ("P".to_string(), vec![TAtom::Snap(0)])
        );
    }

    /// `threshold~`'s left-inlet messages (incl. `set`) are no-ops; its right inlet sets the
    /// state; a timed `sig~` float is an action; the outlets' prints go through bng.
    #[test]
    fn threshold_set_noop_state_and_sig_actions() {
        let p = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 1;\n#X msg 0 0 set 0 0 100 0;\n\
             #X obj 0 0 del 1;\n#X msg 0 0 0.75;\n#X obj 0 0 sig~;\n#X obj 0 0 threshold~ 0.7 0 0.5 0;\n\
             #X obj 0 0 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;\n\
             #X obj 0 0 print trig;\n#X obj 0 0 print rest;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 4 0;\n#X connect 1 1 3 0;\n#X connect 1 2 2 0;\n\
             #X connect 2 0 7 1;\n#X connect 3 0 7 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 7 1 10 0;\n",
        )
        .unwrap()
        .unwrap();
        let thr = p.sigctl.as_ref().unwrap().thr.clone().unwrap();
        assert_eq!(
            (thr.t_val, thr.t_deb, thr.r_val, thr.r_deb),
            (0.7f32, 0.0, 0.5, 0.0)
        );
        assert_eq!(
            thr.outs,
            [vec!["trig".to_string()], vec!["rest".to_string()]]
        );
        let tp = p.timed.as_ref().unwrap();
        let acts: Vec<TAct> = tp.leaves[0].iter().map(|e| tp.act(e.tpl)).collect();
        assert_eq!(
            acts,
            vec![
                TAct::SchmittState { v: 1.0 },
                TAct::Sig { node: 6, v: 0.75 }
            ],
            "the `set` message leaves no trace"
        );
        assert_eq!(tp.leaves[0][1].ts, vec![1.0]);
    }

    /// The shapes pdlang does not lower name their cause (hvcc accepts each: corpus-errors r53_*).
    #[test]
    fn sigctl_refusals() {
        let e = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 375;\n#X obj 0 0 snapshot~;\n#X obj 0 0 + 1;\n\
             #X obj 0 0 print S;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
        )
        .unwrap_err();
        assert!(e.contains(SIGCTL_SNAP_OUT_REFUSAL), "{}", e);
        let e = build(
            "#X obj 0 0 phasor~ 375;\n#X obj 0 0 threshold~ 0.5;\n#X obj 0 0 f 7;\n#X obj 0 0 print T;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        )
        .unwrap_err();
        assert!(e.contains(SIGCTL_THR_OUT_REFUSAL), "{}", e);
        let e = build(
            "#X obj 0 0 phasor~ 375;\n#X obj 0 0 threshold~ 0.5;\n#X obj 0 0 threshold~ 0.2;\n\
             #X obj 0 0 print T;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 2 0 3 0;\n",
        )
        .unwrap_err();
        assert!(e.contains(SIGCTL_MANY_REFUSAL), "{}", e);
        let e = build(
            "#X obj 0 0 phasor~ 375;\n#X obj 0 0 threshold~ 0.5;\n#X obj 0 0 print T;\n\
             #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        )
        .unwrap_err();
        assert!(e.contains(SIGCTL_INLET_REFUSAL), "{}", e);
        // A patch without a signal -> control object keeps its earlier verdict.
        let e = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 del 5;\n#X msg 0 0 1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 print X;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 1 0 5 0;\n",
        )
        .unwrap_err();
        assert!(!SIGCTL_NEW.iter().any(|t| e.contains(t)), "{}", e);
    }

    /// Cycle 56: several root `snapshot~`s are ordered as hvcc's signal functions: leaves (no
    /// outgoing edge) in node order, each walked parents-first. Print `B` (node 2) comes before
    /// print `A` (node 5), so snapshot~ 6 (feeding B) is first although it is later in the file.
    #[test]
    fn snapshot_signal_order_follows_leaves() {
        let p = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 375;\n#X obj 0 0 print B;\n\
             #X obj 0 0 snapshot~;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 print A;\n\
             #X obj 0 0 snapshot~;\n#X connect 0 0 3 0;\n#X connect 0 0 6 0;\n\
             #X connect 1 0 3 0;\n#X connect 4 0 6 0;\n#X connect 3 0 5 0;\n#X connect 6 0 2 0;\n",
        )
        .unwrap()
        .unwrap();
        assert_eq!(p.sigctl.as_ref().unwrap().snaps, vec![6, 3]);
        let tp = p.timed.as_ref().unwrap();
        assert_eq!(tp.sr_floor, None);
        let leaf = &tp.leaves[tp.leaf_at(48000.0)];
        let prints: Vec<&(String, Vec<TAtom>)> = leaf
            .iter()
            .filter(|e| tp.act(e.tpl) == TAct::Print)
            .map(|e| &tp.templates[e.tpl])
            .collect();
        assert_eq!(
            prints,
            vec![
                &("B".to_string(), vec![TAtom::Snap(0)]),
                &("A".to_string(), vec![TAtom::Snap(1)])
            ]
        );
    }

    /// Cycle 56: a `snapshot~` inside a sub-canvas next to another keeps the cycle-53 refusal.
    #[test]
    fn nested_second_snapshot_refused() {
        let e = build(
            "#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 375;\n\
             #X obj 0 0 snapshot~;\n#X obj 0 0 print A;\n#N canvas 0 0 300 300 sub 0;\n\
             #X obj 0 0 inlet;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print B;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X restore 0 0 pd sub;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 0 0 4 0;\n",
        )
        .unwrap_err();
        assert!(e.contains(SIGCTL_MANY_REFUSAL), "{}", e);
    }

    /// Cycle 56 (B62): five loadbang-fired `del`s in an order whose ties at a very low sample rate
    /// fork the tree past MAX_TIMED_LEAVES lower under the sample-rate floor; four keep the
    /// unrestricted tree (`sr_floor` None, no plan that lowered before changes).
    #[test]
    fn b62_floor_only_when_unrestricted_tree_is_too_large() {
        let dels = |n: usize| -> String {
            let ms = [1.0, 2.0, 2.5, 2.75, 4.0];
            let mut s = format!(
                "#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n#X obj 0 0 print X;\n",
                " b".repeat(n)
            );
            for m in ms.iter().take(n) {
                s += &format!("#X obj 0 0 del {};\n", m);
            }
            s += "#X connect 0 0 1 0;\n";
            for k in 0..n {
                s += &format!(
                    "#X connect 1 {} {} 0;\n#X connect {} 0 2 0;\n",
                    k,
                    3 + k,
                    3 + k
                );
            }
            s
        };
        let p4 = build(&dels(4)).unwrap().unwrap();
        assert_eq!(p4.timed.as_ref().unwrap().sr_floor, None);
        let p5 = build(&dels(5)).unwrap().unwrap();
        let tp = p5.timed.as_ref().unwrap();
        assert_eq!(tp.sr_floor, Some(TIMED_SR_FLOOR_HZ));
        assert!(tp.leaves.len() <= MAX_TIMED_LEAVES);
        // at 48 kHz: del 1, 2, 2.5, 2.75, 4 in time order
        assert_eq!(tp.trace_at(48000.0, 48000).len(), 5);
        assert_eq!(
            R_FLOOR.with(|f| f.get()),
            0.0,
            "the floor is reset after the retry"
        );
    }

    /// Cycle 56: a message into a cyclone bitwise abstraction is dropped (hvcc sends it nowhere),
    /// with the message box / unnamed radio chain that only fed it; any other patch is unchanged.
    #[test]
    fn cyclone_bitwise_messages_dropped() {
        let p = crate::pdparse::parse_patch(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n\
             #X obj 0 0 vradio 15 1 0 4 empty empty empty 0 -8 0 10 #dcdcdc #000000 #000000 0;\n\
             #X msg 0 0 mode \\$1;\n#X obj 0 0 sig~ 3;\n#X obj 0 0 cyclone/bitand~;\n\
             #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 0 0 6 0;\n",
        )
        .unwrap();
        let q = drop_cyclone_bitwise_messages(&p);
        let idx: Vec<usize> = q.nodes.iter().map(|n| n.index).collect();
        assert_eq!(idx, vec![0, 4, 5, 6]);
        assert_eq!(q.edges.len(), 2); // sig~ -> bitand~, loadbang -> print
        let plain = crate::pdparse::parse_patch(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X connect 0 0 1 0;\n",
        )
        .unwrap();
        assert_eq!(drop_cyclone_bitwise_messages(&plain), plain);
    }
}

#[cfg(test)]
mod midiin_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const MIDI: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi";

    fn plan(pd: &str) -> QueuePlan {
        ControlPlan::build(&parse_patch(pd).expect("parses"))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a queue plan")
    }
    fn err(pd: &str) -> String {
        ControlPlan::build(&parse_patch(pd).expect("parses")).expect_err("refused")
    }
    /// An event list (harness/midi_test_events.txt format).
    pub fn events(text: &str) -> Vec<HostEvent> {
        let mut v = Vec::new();
        for l in text.lines() {
            let t: Vec<&str> = l.split_whitespace().collect();
            match t.first() {
                Some(&"send") => v.push(Ok((
                    u32::from_str_radix(t[1], 16).unwrap(),
                    t[2].parse().unwrap(),
                    t[3..]
                        .iter()
                        .map(|x| if *x == "?" { 0.0 } else { x.parse().unwrap() })
                        .collect(),
                ))),
                Some(&"process") => v.push(Err(t[1].parse().unwrap())),
                _ => {}
            }
        }
        v
    }
    fn trace(q: &QueuePlan, ev: &str) -> Vec<String> {
        q.run_host(48000.0, &events(ev))
            .0
            .into_iter()
            .map(|(ts, l, a)| {
                let s: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        TVal::Bang => "bang".into(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                format!(
                    "[@ {:.3}] {}: {}",
                    ts as f64 * 1000.0 / 48000.0,
                    l,
                    s.join(" ")
                )
            })
            .collect()
    }

    /// The receiver identities = hvcc's test_midi.cpp hashes (quotes [D4]).
    #[test]
    fn midi_receiver_hashes_are_hvccs() {
        let want = [
            ("__hv_notein", 0x67E3_7CA3u32),
            ("__hv_ctlin", 0x41BE_0F9C),
            ("__hv_polytouchin", 0xBC53_0F59),
            ("__hv_pgmin", 0x2E1E_A03D),
            ("__hv_touchin", 0x5539_25BD),
            ("__hv_bendin", 0x3083_F0F7),
            ("__hv_midiin", 0x1496_31BE),
            ("__hv_midirealtimein", 0x6FFF_0BCF),
        ];
        for (n, h) in want {
            assert_eq!(hv_hash_str(n), h, "{}", n);
            assert!(MIDI_IN_RECEIVERS.contains(&n));
        }
    }

    /// The reference machine reproduces the goldens of the notein / ctlin families on the
    /// committed test_midi event list.
    #[test]
    fn reference_matches_notein_ctlin_goldens() {
        let ev = std::fs::read_to_string(format!(
            "{}/../harness/midi_test_events.txt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        for f in [
            "test-notein",
            "test-notein-channel",
            "test-ctlin",
            "test-ctlin-controller-channel",
        ] {
            let pd = std::fs::read_to_string(format!("{}/{}.pd", MIDI, f)).unwrap();
            let g = std::fs::read_to_string(format!("{}/{}.golden.txt", MIDI, f)).unwrap();
            let q = plan(&pd);
            assert_eq!(q.host_nodes, HOST_NODES);
            assert_eq!(trace(&q, &ev), g.lines().collect::<Vec<_>>(), "{}", f);
        }
    }

    /// `pdlang_send_message`'s results: unknown hash 1 (hvcc queues and drops), a count with no
    /// target 0, more than HOST_NODES pending 0; a delayed send lands at ts = now + delay samples.
    #[test]
    fn host_send_results_and_bound() {
        let q = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 touchin;\n#X obj 0 30 print t;\n#X connect 0 0 1 0;\n");
        let mut ev = vec![
            Ok((0x1234_5678, 0.0, vec![1.0])),
            Ok((0x5539_25BD, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        ];
        for i in 0..(HOST_NODES + 1) {
            ev.push(Ok((0x5539_25BD, 0.0, vec![i as f32, 0.0])));
        }
        ev.push(Err(1));
        let (p, rc) = q.run_host(48000.0, &ev);
        assert_eq!(rc[0], 1);
        assert_eq!(rc[1], 0);
        assert!(rc[2..2 + HOST_NODES as usize].iter().all(|r| *r == 1));
        assert_eq!(rc[2 + HOST_NODES as usize], 0);
        assert_eq!(p.len(), HOST_NODES as usize);
        let (p, _) = q.run_host(
            48000.0,
            &[Err(100), Ok((0x5539_25BD, 1.0, vec![9.0, 0.0])), Err(200)],
        );
        assert_eq!(p[0].0, 148);
    }

    /// `int`'s floor / ceil and `pack` on run-time host floats (probe p54d's shape).
    #[test]
    fn int_and_pack_on_host_floats() {
        let pd = std::fs::read_to_string(format!(
            "{}/../harness/evidence/midiin-cycle54/probes/p54d_touch_int.pd",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let q = plan(&pd);
        let t = trace(&q, "send 553925bd 0 7 0\nsend 553925bd 0 10 1\nprocess 1\n");
        assert_eq!(
            t,
            [
                "[@ 0.000] pos: 2",
                "[@ 0.000] neg: -2",
                "[@ 0.000] pos: 3",
                "[@ 0.000] neg: -3"
            ]
        );
        let q = plan(&std::fs::read_to_string(format!("{}/test-bendin.pd", MIDI)).unwrap());
        let t = trace(&q, "send 3083f0f7 0 5 3\nprocess 1\n");
        assert_eq!(t, ["[@ 0.000] print: 5 4"]);
    }

    /// Refusals: coupled to a signal object, too many / non-number creation args; a plain `r
    /// __hv_notein` without a MIDI object keeps D102 (never fires, no queue plan).
    #[test]
    fn midi_refusals_and_d102_unchanged() {
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 osc~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
        assert!(
            e.contains(MIDI_SIGNAL_REFUSAL) && e.contains("(node 0)"),
            "{}",
            e
        );
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein 1 2;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
        assert!(
            e.contains(QUEUE_ARGS_REFUSAL) && e.contains("at most 1"),
            "{}",
            e
        );
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 ctlin foo;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
        assert!(e.contains(QUEUE_ARGS_REFUSAL), "{}", e);
        let p = ControlPlan::build(&parse_patch("#N canvas 0 0 100 100 10;\n#X obj 0 0 r __hv_notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n").unwrap())
            .unwrap();
        assert!(p.map(|c| c.queue.is_none()).unwrap_or(true));
    }
}

/// Cycle 55 (w1-midiout, B60 step 2): the MIDI output objects and the host output call.
#[cfg(test)]
mod midiout_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const MIDI_OUT: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi_out";

    fn plan(pd: &str) -> QueuePlan {
        ControlPlan::build(&parse_patch(pd).expect("parses"))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a queue plan")
    }
    fn err(pd: &str) -> String {
        ControlPlan::build(&parse_patch(pd).expect("parses")).expect_err("refused")
    }
    /// The reference trace in hvcc's test_midi_out.cpp sendHook text (quotes [D4]); a print as
    /// test_midi.cpp prints it.
    fn trace(q: &QueuePlan, ev: &str) -> Vec<String> {
        q.run_host(48000.0, &super::midiin_tests::events(ev))
            .0
            .into_iter()
            .map(|(ts, l, a)| {
                let ms = ts as f32 * 1000.0 / 48000.0;
                if let Some(h) = l.strip_prefix(HOST_SEND_LABEL) {
                    let name = match u32::from_str_radix(h, 16).unwrap() {
                        0x0D1D_4AC2 => "noteout",
                        0xE5E2_A040 => "ctlout",
                        0xD5AC_A9D1 => "polytouchout",
                        0x8753_E39E => "pgmout",
                        0x476D_4387 => "touchout",
                        0xE845_8013 => "bendout",
                        _ => "?",
                    };
                    let f: Vec<String> = a
                        .iter()
                        .map(|x| match x {
                            TVal::F(f) => format!("{:.0}", f),
                            _ => "!".into(),
                        })
                        .collect();
                    format!("[@ {:.3}] {}: {}", ms, name, f.join(" "))
                } else {
                    let s: Vec<String> = a
                        .iter()
                        .map(|x| match x {
                            TVal::Bang => "bang".into(),
                            TVal::F(f) => format!("{}", f),
                            TVal::S(s) => s.clone(),
                        })
                        .collect();
                    format!("[@ {:.3}] {}: {}", ms, l, s.join(" "))
                }
            })
            .collect()
    }

    /// The send identities = hvcc's test_midi_out.cpp hashes (quotes [D3]).
    #[test]
    fn midi_out_send_hashes_are_hvccs() {
        let want = [
            ("__hv_noteout", 0x0D1D_4AC2u32),
            ("__hv_ctlout", 0xE5E2_A040),
            ("__hv_polytouchout", 0xD5AC_A9D1),
            ("__hv_pgmout", 0x8753_E39E),
            ("__hv_touchout", 0x476D_4387),
            ("__hv_bendout", 0xE845_8013),
        ];
        for (n, h) in want {
            assert_eq!(hv_hash_str(n), h, "{}", n);
            assert!(MIDI_OUT_SENDS.iter().any(|(m, _)| *m == n));
        }
        assert_eq!(hv_hash_str("__hv_midiout"), 0x6511_DE55);
    }

    /// The reference machine reproduces all 13 non-skipped test_midi_out goldens on the committed
    /// event list, and only through the host output call (no print).
    #[test]
    fn reference_matches_all_midi_out_goldens() {
        let ev = std::fs::read_to_string(format!(
            "{}/../harness/midi_test_events.txt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let mut n = 0;
        for e in std::fs::read_dir(MIDI_OUT).unwrap() {
            let p = e.unwrap().path();
            if p.extension().map(|x| x != "pd").unwrap_or(true)
                || p.file_stem().unwrap() == "test-midiout"
            {
                continue;
            }
            let g = std::fs::read_to_string(p.with_extension("golden.txt")).unwrap();
            let q = plan(&std::fs::read_to_string(&p).unwrap());
            assert!(q.has_host_send() && !q.has_print(), "{:?}", p);
            assert_eq!(trace(&q, &ev), g.lines().collect::<Vec<_>>(), "{:?}", p);
            n += 1;
        }
        assert_eq!(n, 13);
    }

    /// The hook is called BEFORE the in-patch receivers of the extern send's name ([G1]), and between
    /// prints in dispatch order (probes p55c / p55d).
    #[test]
    fn host_send_order_vs_receive_and_print() {
        let q = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 0 r __hv_noteout;\n#X obj 90 30 print r;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n#X connect 0 2 1 2;\n#X connect 2 0 3 0;\n");
        assert_eq!(
            trace(&q, "send 67e37ca3 0 60 100 0\nprocess 1\n"),
            ["[@ 0.000] noteout: 60 100 0", "[@ 0.000] r: 60 100 0"]
        );
        let q = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 bendin;\n#X obj 0 30 t f f f;\n#X obj 0 60 print b;\n#X obj 60 60 bendout 3;\n#X obj 120 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n");
        assert_eq!(
            trace(&q, "send 3083f0f7 0 100 0\nprocess 1\n"),
            [
                "[@ 0.000] a: 100",
                "[@ 0.000] bendout: 8292 2",
                "[@ 0.000] b: 100"
            ]
        );
    }

    /// Refusals: `midiout`, a MIDI output object coupled to the signal graph (and cycle 54's text
    /// kept when a MIDI input object is present), extra creation args, a wrong-shape extern send;
    /// a plain `s x @hv_param` keeps its old refusal.
    #[test]
    fn midi_out_refusals() {
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n");
        assert!(
            e.contains(MIDIOUT_REFUSAL) && e.contains("(node 1)"),
            "{}",
            e
        );
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 noteout;\n#X obj 90 30 osc~;\n#X obj 90 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n");
        assert!(
            e.contains(MIDI_OUT_SIGNAL_REFUSAL) && e.contains("(node 2)"),
            "{}",
            e
        );
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 30 osc~;\n#X obj 90 60 dac~;\n#X connect 0 0 2 0;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n");
        assert!(
            e.contains(MIDI_SIGNAL_REFUSAL) && e.contains("`notein`"),
            "{}",
            e
        );
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 ctlin;\n#X obj 0 30 ctlout 1 2 3;\n#X connect 0 0 1 0;\n");
        assert!(
            e.contains(QUEUE_ARGS_REFUSAL) && e.contains("at most 2"),
            "{}",
            e
        );
        let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 30 s __hv_noteout @hv_param;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n");
        assert!(
            e.contains(HOST_SEND_SHAPE_REFUSAL) && e.contains("(node 2)"),
            "{}",
            e
        );
        // Cycle 58 (B60 step 3): a plain `s x @hv_param` is a host PARAMETER send now (a bang:
        // n = 0 atoms); its old "more than one argument" refusal is gone.
        let q = ControlPlan::build(&parse_patch("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 30 s x @hv_param;\n#X connect 0 0 1 0;\n").unwrap())
            .unwrap()
            .unwrap()
            .queue
            .unwrap();
        assert!(matches!(
            q.targets[0].body.as_slice(),
            [QStmt::HostSend { atoms, .. }] if atoms.is_empty()
        ));
    }
}

#[cfg(test)]
mod cyclone_var_tests {
    //! Cycle 57 (w1-cyclone2, B65 a): pd2hv's `var` insertion for a cyclone comparison inlet
    //! fed only by control ([P2], `harness/evidence/cyclone2-cycle57/hvcc_quotes.txt`).
    use super::*;
    use crate::pdparse::parse_patch;

    const PD: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 2;\n\
                      #X obj 0 0 >~;\n#X obj 0 0 <=~ 1;\n#X obj 0 0 *~ 2;\n#X obj 0 0 sig~ 3;\n\
                      #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n\
                      #X connect 1 0 3 0;\n#X connect 1 0 3 1;\n#X connect 1 0 4 0;\n\
                      #X connect 5 0 4 1;\n";

    #[test]
    fn control_only_comparison_inlets_get_a_sig() {
        let p = parse_patch(PD).unwrap();
        let q = insert_cyclone_cmp_vars(&p);
        // `>~` (node 2): both inlets converted (no arg) -> sig~ 6 (inlet 0), sig~ 7 (inlet 1).
        // `<=~ 1` (node 3): only inlet 0 (inlet 1 is the k of the arg form) -> sig~ 8.
        // vanilla `*~ 2` (node 4): untouched (not this cycle's scope).
        assert_eq!(q.nodes.len(), p.nodes.len() + 3);
        for (i, (binop, inlet)) in [(2, 0), (2, 1), (3, 0)].into_iter().enumerate() {
            let v = 6 + i;
            let n = q.node(v).unwrap();
            assert_eq!(
                (n.name.as_str(), n.args.clone()),
                ("sig~", vec![Arg::Num(0.0)])
            );
            assert!(q.edges.contains(&Edge {
                src_node: v,
                src_outlet: 0,
                dst_node: binop,
                dst_inlet: inlet
            }));
            assert!(q.edges.contains(&Edge {
                src_node: 1,
                src_outlet: 0,
                dst_node: v,
                dst_inlet: 0
            }));
        }
        assert!(q.edges.contains(&Edge {
            src_node: 1,
            src_outlet: 0,
            dst_node: 3,
            dst_inlet: 1
        }));
        assert!(q.edges.contains(&Edge {
            src_node: 1,
            src_outlet: 0,
            dst_node: 4,
            dst_inlet: 0
        }));
        assert!(!q.edges.iter().any(|e| e.src_node == 1 && e.dst_node == 2));
    }

    #[test]
    fn signal_fed_or_absent_inlets_unchanged() {
        // A signal into the left inlet (sig~ 5) and nothing into the right: no change at all.
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 lessthan~;\n\
                  #X connect 0 0 1 0;\n";
        let p = parse_patch(pd).unwrap();
        assert_eq!(insert_cyclone_cmp_vars(&p), p);
        // a bitwise abstraction is not a PdBinopObject: untouched.
        let pd = "#N canvas 0 0 100 100 10;\n#X msg 0 0 2;\n#X obj 0 0 bitand~;\n\
                  #X connect 0 0 1 0;\n";
        let p = parse_patch(pd).unwrap();
        assert_eq!(insert_cyclone_cmp_vars(&p), p);
    }
}

/// Cycle 58 (w1-hvparam, B60 step 3): pd2hv's extern declaration rules (quotes [P1] [P3] [P5] [V1]-[V7]
/// [C1] [C2] [G4] of harness/evidence/hvparam-cycle58/hvcc_quotes.txt).
#[cfg(test)]
mod host_param_decl_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    fn node(obj: &str) -> Node {
        parse_patch(&format!("#N canvas 0 0 100 100 10;\n#X obj 0 0 {};\n", obj))
            .unwrap()
            .nodes[0]
            .clone()
    }
    fn decl(obj: &str) -> Result<Option<(ExternKind, ExternAttrs)>, String> {
        extern_decl(&node(obj))
    }
    fn attrs(obj: &str) -> ExternAttrs {
        decl(obj).unwrap().unwrap().1
    }
    fn desc(pd: &str) -> Vec<HostParam> {
        host_params(&parse_patch(pd).unwrap()).unwrap().unwrap().0
    }

    /// [P1]: defaults 0 / 1 / 0.5 / "float", overwritten in order; the range check is an ERROR.
    #[test]
    fn hv_param_attributes_and_range() {
        let a = attrs("r X @hv_param");
        assert_eq!(
            (a.min, a.max, a.default, a.typ.as_deref(), a.raw),
            (Some(0.0), Some(1.0), Some(0.5), Some("float"), None)
        );
        let a = attrs("s X @hv_param 0 10 2 int");
        assert_eq!(
            (a.max, a.default, a.typ.as_deref()),
            (Some(10.0), Some(2.0), Some("int"))
        );
        assert_eq!(
            decl("r X @hv_event").unwrap(),
            Some((ExternKind::Event, ExternAttrs::default()))
        );
        // min 2 with the default 0.5 < 2: hvcc's error
        let e = decl("r X @hv_param 2 3").unwrap_err();
        assert!(
            e.contains("less than the minimum") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        let e = decl("r X @hv_param 0 1 2").unwrap_err();
        assert!(
            e.contains("greater than the maximum") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // a non-number: hvcc warns (accepts) -> refused with that cause; `inf` may be read
        assert!(decl("r X @hv_param lo")
            .unwrap_err()
            .contains("hvcc accepts it"));
        // pdlang's lexer reads `inf` as a number; hvcc's C would carry `inff`
        assert!(decl("r X @hv_param 0 inf")
            .unwrap_err()
            .contains("non-finite"));
        assert!(decl("r X @hv_param 0 1_0")
            .unwrap_err()
            .contains("may read it as a number"));
        // not externs: a plain bus, a priority
        assert_eq!(decl("r X").unwrap(), None);
        assert_eq!(decl("r X 3").unwrap(), None);
        assert_eq!(decl("s X foo").unwrap(), None);
    }

    /// [P5]: replace_owl, `@raw` numbers, `@raw_*` keys, default (max - min) / 2, the order cases.
    #[test]
    fn raw_and_owl_attributes() {
        let a = attrs("r Osc3 @owl C @owl_min 400 @owl_max 4000 @owl_default 800");
        assert_eq!(
            (a.min, a.max, a.default, a.raw.as_deref(), a.typ),
            (Some(400.0), Some(4000.0), Some(800.0), Some("C"), None)
        );
        let a = attrs("r F @owl Bowl @owl_min 400 @owl_max 4000");
        assert_eq!((a.default, a.raw.as_deref()), (Some(1800.0), Some("Braw")));
        let a = attrs("s E @raw B -1 1");
        assert_eq!(
            (a.min, a.max, a.default),
            (Some(-1.0), Some(1.0), Some(1.0))
        );
        // no range check on @raw (witch-template's `Rate`: min 4000 > max 10)
        let a = attrs("r Rate @owl E 4000 10 1000");
        assert_eq!(
            (a.min, a.max, a.default),
            (Some(4000.0), Some(10.0), Some(1000.0))
        );
        // @hv_param then @owl: the raw dict wins for min / max / default, type stays (the token `@owl`)
        let (k, a) = decl("r X @hv_param 0 10 5 @owl A").unwrap().unwrap();
        assert_eq!(k, ExternKind::Param);
        assert_eq!(
            (a.max, a.default, a.typ.as_deref()),
            (Some(1.0), Some(0.5), Some("@owl"))
        );
        // @hv_event + @owl -> param
        assert_eq!(
            decl("r X @hv_event @owl A").unwrap().unwrap().0,
            ExternKind::Param
        );
        // only a WHOLE `@owl` / `@raw` element turns it on
        assert_eq!(decl("r X @owl_min 3").unwrap(), None);
        // hvcc's errors and the order-dependent cases
        assert!(decl("r X @owl A @owl_min")
            .unwrap_err()
            .contains("missing its value"));
        assert!(decl("r X @owl A @owl_max q")
            .unwrap_err()
            .contains("is not numeric"));
        assert!(decl("r X @owl")
            .unwrap_err()
            .contains("missing assigned parameter"));
        assert!(decl("r X @owl A 0 1 0.5 @owl_min 0.2")
            .unwrap_err()
            .contains("set iteration order"));
        assert!(attrs("r X @owl A 0 1 0.5 @owl_min 0").min == Some(0.0)); // equal: no conflict
        assert!(decl("r X @raw A @raw_param B")
            .unwrap_err()
            .contains("set iteration order"));
        assert!(decl("r X @owl 3").unwrap_err().contains("numeric `@raw`"));
    }

    /// [V3] [V6] [V7] [C1] [C2] [G4]: grouping, unconnected externs dropped, key order, capitals.
    #[test]
    fn descriptor_rules() {
        let h = |s| "#N canvas 0 0 100 100 10;\n".to_string() + s;
        // getParameterInfo order = receiver KEY order (`_2x` sorts after `B`), then outs, then out events
        let d = desc(&h("#X obj 0 0 r B @hv_event;\n#X obj 0 0 r 2x @hv_param;\n#X obj 0 0 r A @hv_param;\n#X obj 0 0 print p;\n#X obj 0 0 s Z @hv_event;\n#X obj 0 0 s Y @hv_param;\n#X obj 0 0 loadbang;\n#X connect 0 0 3 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n#X connect 6 0 4 0;\n#X connect 6 0 5 0;\n"));
        let names: Vec<(&str, u32)> = d.iter().map(|p| (p.name.as_str(), p.ptype)).collect();
        assert_eq!(
            names,
            vec![("A", 0), ("B", 2), ("2x", 0), ("Y", 1), ("Z", 3)]
        );
        assert_eq!((d[1].min, d[1].max, d[1].def), (0.0, 0.0, 0.0)); // an event: 0 / 0 / 0
                                                                     // an unconnected receive / send is dropped before grouping (no conflict) and not exported
        let d = desc(&h("#X obj 0 0 r Z @hv_param;\n#X obj 0 0 print Z;\n#X obj 0 0 r Z @hv_param 0 2 1;\n#X obj 0 0 s Gone @hv_param;\n#X connect 0 0 1 0;\n"));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].name.as_str(), d[0].max), ("Z", 1.0));
        // ... and its name is never checked ([V1]: HIrReceive is built for connected ones only)
        assert!(host_params(&parse_patch(&h("#X obj 0 0 r a-b @hv_param;\n#X obj 0 0 r X @hv_param;\n#X obj 0 0 print p;\n#X connect 1 0 2 0;\n")).unwrap()).is_ok());
        // a plain `r Z` grouped with an extern `r Z @hv_param` is a host receiver; attrs of the extern
        let p = parse_patch(&h("#X obj 0 0 r Z;\n#X obj 0 0 r Z @hv_param 0 4 2;\n#X obj 0 0 print p;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n")).unwrap();
        let (d, names, _) = host_params(&p).unwrap().unwrap();
        assert_eq!(
            (d.len(), d[0].max, names),
            (1, 4.0, vec![("Z".to_string(), ExternKind::Param)])
        );
        // hvcc's errors
        let e = host_params(&parse_patch(&h("#X obj 0 0 r X @hv_param;\n#X obj 0 0 r X @hv_param 0 2 1;\n#X obj 0 0 print p;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n")).unwrap()).unwrap_err();
        assert!(e.contains("conflicting min/max/default"), "{}", e);
        let e = host_params(&parse_patch(&h("#X obj 0 0 r ab @owl A;\n#X obj 0 0 r AB @owl B;\n#X obj 0 0 print p;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n")).unwrap()).unwrap_err();
        assert!(
            e.contains("conflicting input parameter names `AB` and `ab`"),
            "{}",
            e
        );
        // no extern at all, or only cycle 55's MIDI output sends: None (every earlier patch unchanged)
        assert!(
            host_params(&parse_patch(&h("#X obj 0 0 r X;\n#X obj 0 0 s X;\n")).unwrap())
                .unwrap()
                .is_none()
        );
        assert!(host_params(
            &parse_patch(&h(
                "#X obj 0 0 loadbang;\n#X obj 0 0 s __hv_noteout @hv_param;\n#X connect 0 0 1 0;\n"
            ))
            .unwrap()
        )
        .unwrap()
        .is_none());
    }

    /// The descriptor of the two OWL targets (owl/*.pd, verbatim) = hvcc's IR metadata (hvcc_gen_C.txt):
    /// HeavyTest's 3 inputs + 2 outputs, and the float values hvcc's C carries.
    #[test]
    fn owl_target_descriptors() {
        let root = env!("CARGO_MANIFEST_DIR");
        let rd = |f: &str| {
            std::fs::read_to_string(format!(
                "{}/../harness/evidence/hvparam-cycle58/owl/{}",
                root, f
            ))
            .unwrap()
        };
        let d = desc(&rd("HeavyTest.pd"));
        let got: Vec<(&str, u32, u32, f32, f32, f32, &str)> = d
            .iter()
            .map(|p| {
                (
                    p.name.as_str(),
                    p.hash,
                    p.ptype,
                    p.min,
                    p.max,
                    p.def,
                    p.raw.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                ("Osc1", 0x7841FAAB, 0, 0.0, 1.0, 0.5, "A"),
                ("Osc2", 0x465CD313, 0, 0.25, 0.75, 0.5, "B"),
                ("Osc3", 0x13F3AB70, 0, 400.0, 4000.0, 800.0, "C"),
                ("Send1", 0xC924F731, 1, 0.0, 1.0, 0.5, "F"),
                ("Send2", 0x6E9B1C8D, 1, 0.0, 1.0, 0.5, "G"),
            ]
        );
        let d = desc(&rd("witch-template.pd"));
        assert_eq!(d.len(), 11); // Button1 / Button4 are unconnected: hvcc drops them
        let rate = d.iter().find(|p| p.name == "Rate").unwrap();
        assert_eq!(
            (rate.hash, rate.min, rate.max, rate.def),
            (0xC09CC12B, 4000.0, 10.0, 1000.0)
        );
        // both patches drive signal objects from a parameter: refused with that cause
        for f in ["HeavyTest.pd", "witch-template.pd"] {
            let e = ControlPlan::build(&parse_patch(&rd(f)).unwrap()).unwrap_err();
            assert!(e.contains(PARAM_SIGNAL_REFUSAL), "{}: {}", f, e);
        }
    }

    /// The queue: an extern send of a bang is a HostSend with no atoms; 5 floats or a symbol are refused.
    #[test]
    fn param_send_shapes() {
        let h = |m: &str| {
            format!("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 s P @hv_event;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", m)
        };
        let q = ControlPlan::build(&parse_patch(&h("bang")).unwrap())
            .unwrap()
            .unwrap()
            .queue
            .unwrap();
        assert!(q.targets[0]
            .body
            .iter()
            .any(|s| matches!(s, QStmt::HostSend { atoms, .. } if atoms.is_empty())));
        assert_eq!(q.params.len(), 1);
        assert_eq!(q.params[0].ptype, 3);
        for m in ["1 2 3 4 5", "foo"] {
            let e = ControlPlan::build(&parse_patch(&h(m)).unwrap()).unwrap_err();
            assert!(e.contains(PARAM_SEND_SHAPE_REFUSAL), "{}: {}", m, e);
        }
    }
}

#[cfg(test)]
mod binop_var_tests {
    //! Cycle 59 (w1-paramsig, B67 + B65 e): pd2hv's `var` insertion at a VANILLA signal binop inlet fed only by
    //! control, hv2ir's `fc` var, the arg-less `+~` / `-~` k = 0, and the run-time queue's sig~ / osc~ cells
    //! (`harness/evidence/paramsig-cycle59/hvcc_quotes.txt` [P1] [P2] [V2] [S1] [S3] [S4]).
    use super::*;
    use crate::pdparse::parse_patch;

    fn e(s: usize, so: usize, d: usize, di: usize) -> Edge {
        Edge {
            src_node: s,
            src_outlet: so,
            dst_node: d,
            dst_inlet: di,
        }
    }

    #[test]
    fn control_only_left_inlet_gets_a_var_with_its_edges_appended() {
        // r Osc1 -> *~ 2000 (left) and -> s Send1: the re-pointed edge goes LAST ([P2]).
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 *~ 2000;\n#X obj 0 0 r Osc1;\n#X obj 0 0 s Send1;\n\
                  #X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
        let p = parse_patch(pd).unwrap();
        let q = insert_binop_vars(&p);
        let v = q.nodes.last().unwrap();
        assert_eq!(
            (v.name.as_str(), v.args.clone()),
            ("sig~", vec![Arg::Num(0.0)])
        );
        assert_eq!(
            q.node(0).unwrap().args,
            vec![Arg::Num(2000.0)],
            "the arg stays (f_)"
        );
        let i = v.index;
        assert_eq!(
            q.edges,
            vec![e(1, 0, 2, 0), e(0, 0, 3, 0), e(i, 0, 0, 0), e(1, 0, i, 0)]
        );
    }

    #[test]
    fn control_right_inlet_with_an_arg_is_hv2ir_fc() {
        // osc~ -> *~ 3 (left signal), r K -> right: `sig~ 3` into inlet 1, the binop loses its arg ([V2]).
        let pd =
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 3;\n#X obj 0 0 r K;\n\
                  #X connect 0 0 1 0;\n#X connect 2 0 1 1;\n";
        let q = insert_binop_vars(&parse_patch(pd).unwrap());
        let v = q.nodes.last().unwrap();
        assert_eq!(
            (v.name.as_str(), v.args.clone()),
            ("sig~", vec![Arg::Num(3.0)])
        );
        assert!(q.node(1).unwrap().args.is_empty());
        assert!(q.edges.contains(&e(v.index, 0, 1, 1)) && q.edges.contains(&e(2, 0, v.index, 0)));
        // a no-arg binop's right inlet: `var 0`.
        let pd0 = pd.replace("*~ 3", "*~");
        let q0 = insert_binop_vars(&parse_patch(&pd0).unwrap());
        assert_eq!(q0.nodes.last().unwrap().args, vec![Arg::Num(0.0)]);
    }

    #[test]
    fn argless_add_with_nothing_on_the_right_is_k_zero() {
        let pd =
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 +~;\n\
                  #X obj 0 0 -~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
        let q = insert_binop_vars(&parse_patch(pd).unwrap());
        assert_eq!(q.node(2).unwrap().args, vec![Arg::Num(0.0)]);
        assert_eq!(q.node(3).unwrap().args, vec![Arg::Num(0.0)]);
        assert_eq!(q.nodes.len(), 4, "no var inserted");
    }

    #[test]
    fn untouched_shapes_return_the_same_patch() {
        for pd in [
            // two signals, an arg with nothing on the right, a mixed left inlet, an unconnected left.
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 *~;\n#X obj 0 0 osc~ 2;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 1 1;\n",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 *~ 0.5;\n#X connect 0 0 1 0;\n",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 *~ 2;\n#X msg 0 0 3;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 1 0;\n",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 *~ 2;\n#X msg 0 0 3;\n#X connect 1 0 0 1;\n",
        ] {
            let p = parse_patch(pd).unwrap();
            assert_eq!(insert_binop_vars(&p), p, "{}", pd);
        }
    }

    const H: &str = "#N canvas 0 0 100 100 10;\n";

    fn qp(pd: &str) -> QueuePlan {
        let p = insert_binop_vars(&parse_patch(pd).unwrap());
        ControlPlan::build(&p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("queue")
    }

    #[test]
    fn a_parameter_into_a_var_is_a_store_into_its_cell() {
        let pd = format!(
            "{}#X obj 0 0 r A @hv_param 0 1 0;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            H
        );
        let q = qp(&pd);
        assert_eq!(q.sig_cells.len(), 1);
        let (_, c) = q.sig_cells[0];
        assert_eq!(q.cells[c as usize], 0.0, "var init 0 ([P2])");
        let host = q
            .targets
            .iter()
            .find(|t| t.host.is_some() && t.npay == 1)
            .unwrap();
        assert!(host
            .body
            .iter()
            .any(|s| matches!(s, QStmt::Store(x, QV::L(_)) if *x == c)));
        // ControlPlan exposes it as a message-driven sig~ for the signal walk.
        let cp = ControlPlan::build(&insert_binop_vars(&parse_patch(&pd).unwrap()))
            .unwrap()
            .unwrap();
        assert_eq!(cp.sigs.len(), 1);
        assert!(cp.oscs.is_empty());
    }

    #[test]
    fn a_parameter_into_osc_frequency_sets_the_increment() {
        let pd = format!(
            "{}#X obj 0 0 r F @hv_param 0 1000 0;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            H
        );
        let q = qp(&pd);
        assert_eq!(q.osc_cells.len(), 1);
        let c = q.osc_cells[0].1;
        assert!(q.targets.iter().any(|t| t
            .body
            .iter()
            .any(|s| matches!(s, QStmt::SetInc { cell, .. } if *cell == c))));
        // its phase inlet is refused, named.
        let e = ControlPlan::build(
            &parse_patch(&pd.replace("connect 0 0 1 0", "connect 0 0 1 1")).unwrap(),
        )
        .unwrap_err();
        assert!(e.contains(QUEUE_OSC_PHASE_REFUSAL), "{}", e);
    }

    #[test]
    fn other_couplings_keep_the_parameter_refusal_and_mixed_inlets_get_hvcc_cause() {
        // phasor~ PHASE inlet (cycle 67 lowered its frequency inlet), snapshot~ (signal -> control): cycle 58's
        // text (B26).
        for pd in [
            format!("{}#X obj 0 0 r F @hv_param;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n\
                     #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n", H),
            format!("{}#X obj 0 0 r G @hv_param;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 snapshot~;\n\
                     #X obj 0 0 print S;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n", H),
        ] {
            let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&pd).unwrap())).unwrap_err();
            assert!(e.contains(PARAM_SIGNAL_REFUSAL), "{}", e);
        }
        let pd = format!(
            "{}#X obj 0 0 r G @hv_param;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            H
        );
        let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&pd).unwrap())).unwrap_err();
        assert!(
            e.contains(MIXED_INLET_REFUSAL) && e.contains("`*~` (node 2)"),
            "{}",
            e
        );
    }

    /// Cycle 67 (w1-fm3, Rule B): a parameter into phasor~'s frequency inlet is a queue SetInc on its cell, and the
    /// node is a phasor (no cosine stage); a phasor~ fed by a signal or with a phase edge is not a queue target.
    #[test]
    fn a_parameter_into_phasor_frequency_sets_its_increment() {
        let pd = format!(
            "{}#X obj 0 0 r F @hv_param 0 1 0;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            H
        );
        let q = qp(&pd);
        assert_eq!((q.osc_cells.len(), q.phasor_nodes.clone()), (1, vec![1]));
        let c = q.osc_cells[0].1;
        assert!(q.targets.iter().any(|t| t
            .body
            .iter()
            .any(|s| matches!(s, QStmt::SetInc { cell, .. } if *cell == c))));
        let p = parse_patch(&pd).unwrap();
        assert!(q_phasor_target(&p, p.node(1).unwrap()));
        let ph = parse_patch(&pd.replace("connect 0 0 1 0", "connect 0 0 1 1")).unwrap();
        assert!(!q_phasor_target(&ph, ph.node(1).unwrap()));
        let sig = format!(
            "{}#X obj 0 0 osc~ 2;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            H
        );
        let ps = parse_patch(&sig).unwrap();
        assert!(!q_phasor_target(&ps, ps.node(1).unwrap()));
    }

    /// Cycle 68 (w1-fm4, Rule D): a parameter into lop~'s cutoff inlet: three cells (k, b, fc = the creation arg),
    /// a dispatch that stores fc, then b, then k ([t a a]: outlet 1 first); hip~ stores fc, then g, then b; a SIGNAL
    /// into the cutoff inlet, a control edge into inlet 0, or an edge into inlet 2 is no target.
    #[test]
    fn a_parameter_into_a_lop_or_hip_cutoff_runs_its_chain_on_the_queue() {
        for (cls, fc0, gain_first) in [("lop~ 500", 500.0f32, false), ("hip~", 0.0, true)] {
            let pd = format!(
                "{}#X obj 0 0 r Fc @hv_param 0 20000 0;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                H, cls
            );
            let p = parse_patch(&pd).unwrap();
            assert!(q_lop_target(&p, p.node(2).unwrap()), "{}", cls);
            assert!(q_sig_target(&p, p.node(2).unwrap()), "{}", cls);
            let q = qp(&pd);
            assert_eq!(q.lop_cells.len(), 1, "{}", cls);
            assert_eq!(q.lop_cells[0].0, 2);
            let c = q.lop_cells[0].1;
            assert_eq!(
                q.cells[c as usize + 2],
                fc0,
                "{}: fc cell = the creation arg",
                cls
            );
            let body = q
                .targets
                .iter()
                .find(|t| {
                    t.body
                        .iter()
                        .any(|s| matches!(s, QStmt::Store(x, _) if *x == c + 2))
                })
                .map(|t| t.body.clone())
                .expect("a dispatch writes the fc cell");
            let pos = |cell: u32| {
                body.iter()
                    .position(|s| matches!(s, QStmt::Store(x, _) if *x == cell))
                    .expect("stored")
            };
            assert!(
                pos(c + 2) < pos(c) && pos(c + 2) < pos(c + 1),
                "{}: [f $1] first",
                cls
            );
            assert_eq!(
                pos(c) < pos(c + 1),
                gain_first,
                "{}: [t a a] outlet 1 first",
                cls
            );
            for bad in [
                pd.replace("connect 1 0 2 0", "connect 1 0 2 1"),
                pd.replace("connect 0 0 2 1", "connect 0 0 2 0"),
                pd.replace("connect 0 0 2 1", "connect 0 0 2 2"),
            ] {
                let pb = parse_patch(&bad).unwrap();
                assert!(!q_lop_target(&pb, pb.node(2).unwrap()), "{}: {}", cls, bad);
            }
        }
    }

    /// Cycle 69 (w1-fm5): libs/pd vcf~.pd's q chain folded (quotes fm5-cycle69 [V1] [V9] [V10]): moses 1e-05's two
    /// branches, the threshold itself, NaN and a negative q.
    #[test]
    fn vcf_q_values_folds_the_moses_chain() {
        let r = |q: f32| vcf_q_values(q).map(f32::to_bits);
        let b = |v: [f32; 3]| v.map(f32::to_bits);
        assert_eq!(r(2.0), b([2.0, 0.5, 1.5]));
        assert_eq!(r(0.0), b([-1.0, -1.0, 1.0]));
        assert_eq!(r(-3.0), b([-1.0, -1.0, 1.0]));
        assert_eq!(r(f32::NAN), b([-1.0, -1.0, 1.0]));
        let thr = c_float_literal(1e-05);
        assert_eq!(
            vcf_q_values(thr)[0].to_bits(),
            thr.to_bits(),
            "q >= 1e-05f takes the right outlet"
        );
        let below = f32::from_bits(thr.to_bits() - 1);
        assert_eq!(r(below), b([-1.0, -1.0, 1.0]));
        let q = 0.3f32;
        let amp = 2.0f32 - 2.0f32 / (q + 2.0f32);
        assert_eq!(r(q), b([q, 1.0f32 / q, amp]));
    }

    /// Cycle 69 (w1-fm5): a parameter into vcf~'s q inlet 2: four cells (the creation q's folded values, then q),
    /// a dispatch that stores q, then an If on q >= 1e-05f writing the three values in each arm; a signal into
    /// inlet 2, a control edge into inlet 0 / 1, or an edge into inlet 3 is no target.
    #[test]
    fn a_parameter_into_a_vcf_q_runs_its_chain_on_the_queue() {
        let pd = format!(
            "{}#X obj 0 0 r Q @hv_param 0 10 1;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 3 2;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
            H
        );
        let p = parse_patch(&pd).unwrap();
        assert!(q_vcf_target(&p, p.node(3).unwrap()));
        assert!(q_sig_target(&p, p.node(3).unwrap()));
        let q = qp(&pd);
        assert_eq!(q.vcf_cells.len(), 1);
        assert_eq!(q.vcf_cells[0].0, 3);
        let c = q.vcf_cells[0].1 as usize;
        let want = vcf_q_values(2.0);
        assert_eq!(
            q.cells[c..c + 4]
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>(),
            [want[0], want[1], want[2], 2.0]
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>()
        );
        let body = q
            .targets
            .iter()
            .find(|t| {
                t.body
                    .iter()
                    .any(|s| matches!(s, QStmt::Store(x, _) if *x as usize == c + 3))
            })
            .map(|t| t.body.clone())
            .expect("a dispatch writes the q cell");
        let arms = body
            .iter()
            .find_map(|s| match s {
                QStmt::If(QCond::NonZero(_), a, b) => Some((a.clone(), b.clone())),
                _ => None,
            })
            .expect("a run-time q is an If on q >= 1e-05f");
        for arm in [&arms.0, &arms.1] {
            for j in 0..3 {
                assert!(arm
                    .iter()
                    .any(|s| matches!(s, QStmt::Store(x, _) if *x as usize == c + j)));
            }
        }
        for bad in [
            pd.replace("connect 0 0 3 2", "connect 1 0 3 2"),
            pd.replace("connect 0 0 3 2", "connect 0 0 3 1"),
            pd.replace("connect 0 0 3 2", "connect 0 0 3 3"),
        ] {
            let pb = parse_patch(&bad).unwrap();
            assert!(!q_vcf_target(&pb, pb.node(3).unwrap()), "{}", bad);
        }
    }

    /// Cycle 68 (w1-fm4, Rule E): a constant phase into a signal-frequency osc~ (bits from phasor_phase_bits + the
    /// pending flag); a k-rate osc~ with a phase edge gets both its increment cell and phase cells; a run-time phase
    /// value keeps QUEUE_OSC_PHASE_REFUSAL; a phase that wraps to 1.0 is refused, named.
    #[test]
    fn a_constant_phase_message_sets_an_osc_phase_on_the_queue() {
        let pd = format!(
            "{}#X obj 0 0 r P @hv_event;\n#X msg 0 0 1.6;\n#X obj 0 0 sig~ 750;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            H
        );
        let p = parse_patch(&pd).unwrap();
        assert!(q_osc_phase_target(&p, p.node(3).unwrap()));
        let q = qp(&pd);
        assert!(q.osc_cells.is_empty());
        assert_eq!(q.phase_cells.len(), 1);
        let c = q.phase_cells[0].1;
        let bits = phasor_phase_bits(1.6).unwrap();
        assert!(q.targets.iter().any(|t| t
            .body
            .windows(2)
            .any(|w| w[0] == QStmt::SetBits { cell: c, bits }
                && w[1] == QStmt::Store(c + 1, QV::K(1.0)))));
        // k-rate (a parameter on the frequency inlet): an increment cell AND phase cells
        let k = format!(
            "{}#X obj 0 0 r F @hv_param 0 2000 0;\n#X obj 0 0 r P @hv_event;\n#X msg 0 0 -0.4;\n\
             #X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
            H
        );
        let qk = qp(&k);
        assert_eq!((qk.osc_cells.len(), qk.phase_cells.len()), (1, 1));
        // a run-time phase value (a parameter straight into the phase inlet): the cycle-59 refusal, unchanged
        let rt = format!(
            "{}#X obj 0 0 r Ph @hv_param 0 1 0;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
            H
        );
        let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&rt).unwrap())).unwrap_err();
        assert!(e.contains(QUEUE_OSC_PHASE_REFUSAL), "{}", e);
        // a constant that wraps to exactly 1.0 ((u32)(1.0 * 2^32) is undefined in C)
        let one = k.replace("msg 0 0 -0.4", "msg 0 0 2");
        let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&one).unwrap())).unwrap_err();
        assert!(e.contains(QUEUE_OSC_PHASE_WRAP_REFUSAL), "{}", e);
    }

    /// Cycle 67 (w1-fm3, Rule C): an armed snapshot~ (control + signal into inlet 0) is a queue node both ways: a
    /// Store into its armed cell, one target per snapshot~ in signal order; with an env~ it is refused, named.
    #[test]
    fn a_parameter_armed_snapshot_runs_on_the_queue() {
        let pd = format!(
            "{}#X obj 0 0 r G @hv_param 0 1 0;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 snapshot~;\n\
             #X obj 0 0 print S;\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 1 0 4 0;\n",
            H
        );
        let p = parse_patch(&pd).unwrap();
        assert!(q_snap_node(&p, p.node(2).unwrap()));
        assert!(param_coupling_ok_c67(&p) && !param_coupling_ok(&p));
        let q = qp(&pd);
        assert_eq!(q.snaps.len(), 1);
        let s = &q.snaps[0];
        assert_eq!((s.node, q.cells[s.cell as usize]), (2, 0.0));
        assert!(q.targets.iter().any(|t| t
            .body
            .iter()
            .any(|x| matches!(x, QStmt::Store(c, QV::K(v)) if *c == s.cell && *v == 1.0))));
        // signal only (never armed): not a queue snapshot~
        let un =
            parse_patch(&pd.replace("#X connect 0 0 2 0;\n", "#X connect 0 0 3 0;\n")).unwrap();
        assert!(!q_snap_node(&un, un.node(2).unwrap()));
        // beside an env~: refused with its own text
        let env = format!(
            "{}#X obj 0 0 r G @hv_param 0 1 0;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 snapshot~;\n\
             #X obj 0 0 print S;\n#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 2 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n",
            H
        );
        let e = build_queue(&insert_binop_vars(&parse_patch(&env).unwrap())).unwrap_err();
        assert!(e.contains(QUEUE_SNAP_ENV_REFUSAL), "{}", e);
    }

    /// Cycle 67 (w1-fm3, Rule A): a fed unnamed tgl is its libs/pd body on the queue; an unfed one keeps
    /// QUEUE_HOST_REFUSAL (B26).
    #[test]
    fn a_fed_unnamed_tgl_runs_on_the_queue() {
        let tgl = "tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1";
        let pd = format!(
            "{}#X obj 0 0 r B @hv_event;\n#X obj 0 0 {};\n#X obj 0 0 print T;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            H, tgl
        );
        let q = qp(&pd);
        assert_eq!(q.phasor_nodes.len(), 1);
        let p = parse_patch(&pd).unwrap();
        let (x, _, _) = expand_queue(&p).unwrap();
        assert!(
            !x.nodes.iter().any(|n| n.name == "tgl"),
            "the tgl is expanded"
        );
        let unfed = parse_patch(&format!(
            "{}#X obj 0 0 r F @hv_param;\n#X obj 0 0 {};\n#X obj 0 0 print T;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
            H, tgl
        ))
        .unwrap();
        // Cycle 68 (w1-fm4, Rule F): an UNFED unnamed tgl is expanded too (tgl.pd, inert: no loadbang) ...
        let (xu, _, _) = expand_queue(&unfed).unwrap();
        assert!(
            !xu.nodes.iter().any(|n| n.name == "tgl"),
            "the unfed tgl is expanded"
        );
        let qu = build_queue(&unfed).expect("an unfed unnamed tgl is inert on the queue");
        assert_eq!(qu.phasor_nodes.len(), 1);
        // ... while a NAMED one keeps QUEUE_HOST_REFUSAL (B26).
        let named = parse_patch(&format!(
            "{}#X obj 0 0 r F @hv_param;\n#X obj 0 0 {};\n#X obj 0 0 print T;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
            H,
            tgl.replace("empty empty empty", "empty nm empty")
        ))
        .unwrap();
        let e = build_queue(&named).unwrap_err();
        assert!(e.contains(QUEUE_HOST_REFUSAL), "{}", e);
    }

    #[test]
    fn run_time_pow_is_hvccs_positive_base_rule() {
        assert_eq!(rt_binop(BinOp::Pow, 2.0, 3.0), 8.0);
        assert_eq!(rt_binop(BinOp::Pow, 0.0, 2.0), 0.0);
        assert_eq!(
            rt_binop(BinOp::Pow, -2.0, 2.0),
            0.0,
            "f <= 0 -> 0 (HvControlBinop.c:57)"
        );
        assert!(rt_binop_ok(BinOp::Pow));
        // mtof on a host parameter lowers (libs/pd/mtof.pd's `pow` on a run-time value).
        let pd = format!(
            "{}#X obj 0 0 r N @hv_param 0 127 60;\n#X obj 0 0 mtof;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            H
        );
        let q = qp(&pd);
        assert_eq!(q.osc_cells.len(), 1);
    }

    #[test]
    fn a_parameter_patch_without_signal_coupling_has_no_signal_cells() {
        let pd = format!(
            "{}#X obj 0 0 r A @hv_param;\n#X obj 0 0 print A;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
            H
        );
        let q = qp(&pd);
        assert!(q.sig_cells.is_empty() && q.osc_cells.is_empty());
    }

    fn plan(pd: &str) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&insert_binop_vars(&parse_patch(pd).unwrap()))
    }

    /// Cycle 60 (B69 a): j44's shape -- an in-patch `metro` counter into a binop var and an osc~ frequency, NO host
    /// parameter -- takes the run-time queue path (it was refused by the static path's runtime-timed text).
    #[test]
    fn metro_into_signal_without_a_host_parameter_takes_the_queue() {
        let pd = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 osc~;\n\
             #X obj 0 0 sig~ 0.25;\n#X obj 0 0 *~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 2 0 6 1;\n\
             #X connect 5 0 6 0;\n#X connect 4 0 7 0;\n#X connect 6 0 7 1;\n",
            H
        );
        let cp = plan(&pd).unwrap().unwrap();
        let q = cp.queue.as_ref().expect("the run-time queue");
        assert_eq!((q.sig_cells.len(), q.osc_cells.len()), (1, 1));
        assert_eq!(
            q.cells[q.sig_cells[0].1 as usize], 3.0,
            "fc: the var's k = the arg"
        );
        assert_eq!((cp.sigs.len(), cp.oscs.len()), (1, 1));
        assert!(!has_host_param(&parse_patch(&pd).unwrap()));
    }

    /// Cycle 60 (B69 a): every other coupling keeps its refusal text (B26): a metro into `line~` (not a queue
    /// target) keeps the static runtime-timed text; a coupled patch the static path refuses for another reason is
    /// not retried; a coupled queue patch the queue refuses keeps the static text as the prefix.
    #[test]
    fn other_couplings_keep_their_refusal() {
        let line = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            H
        );
        // Cycle 63 (B70): `line~` is now a queue target, so a metro into it LOWERS on the queue (the retired
        // corpus-errors row herr35_h01_metro is this shape and MATCHES hvcc, fire1-cycle63/retired/).
        let q = plan(&line).unwrap().unwrap().queue.unwrap();
        assert_eq!(q.line_cells.len(), 1);
        // A metro into an osc~'s PHASE inlet with a CONSTANT phase: cycle 68 (w1-fm4, Rule E) lowers it on the queue
        // (the retired corpus-errors row r60_01 is this shape and MATCHES hvcc, fm4-cycle68/retired/).
        let ph = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X msg 0 0 0.5;\n#X obj 0 0 osc~ 100;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
            H
        );
        let qph = plan(&ph).unwrap().unwrap().queue.unwrap();
        assert_eq!((qph.osc_cells.len(), qph.phase_cells.len()), (1, 1));
        // ... while a phase that wraps to exactly 1.0 keeps the static text with the queue's cause appended.
        let e = plan(&ph.replace("msg 0 0 0.5", "msg 0 0 2")).unwrap_err();
        assert!(
            e.contains(STATIC_RUNTIME_TIMED_REFUSAL)
                && e.contains("; the run-time control queue refuses it: ")
                && e.contains(QUEUE_OSC_PHASE_WRAP_REFUSAL),
            "{}",
            e
        );
        // A metro into a `lop~` cutoff (not a queue target): the static text alone.
        let lp = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 noise~;\n#X obj 0 0 lop~ 100;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            H
        );
        let e = plan(&lp).unwrap_err();
        assert!(
            e.contains(STATIC_RUNTIME_TIMED_REFUSAL)
                && !e.contains("run-time control queue refuses"),
            "{}",
            e
        );
    }

    /// Cycle 60 (B69 b): the run-time binops as hvcc's cBinop_perform_op (quotes queueops-cycle60 [B1]): negative
    /// operands, a 0 divisor, the unipolar `mod`, truncating `div` / `%`, shifts on the count's low 5 bits, and the
    /// C traps / out-of-range casts given a defined value (fptosi.sat: NaN -> 0, saturating).
    #[test]
    fn run_time_binops_match_hvcc_c() {
        use BinOp::*;
        let t = [
            (ModUni, -3.0, 2.0, 1.0),
            (ModUni, -2.0, 2.0, 0.0),
            (ModUni, 7.0, 0.0, 0.0),
            (ModUni, -1.0, -3.0, 2.0),
            (ModUni, 5.0, 0.5, 0.0),
            (ModBi, -3.0, 2.0, -1.0),
            (ModBi, 3.0, -2.0, 1.0),
            (ModBi, 7.0, 0.0, 0.0),
            (ModBi, 7.0, 0.9, 0.0),
            (IntDiv, -3.0, 2.0, -1.0),
            (IntDiv, 7.5, 2.0, 3.0),
            (IntDiv, 7.0, 0.0, 0.0),
            (IntDiv, -2147483648.0, -1.0, -2147483648.0),
            (Shl, -2.0, 2.0, -8.0),
            (Shl, 1.0, 33.0, 2.0),
            (Shr, -3.0, 1.0, -2.0),
            (BitAnd, -2.0, 3.0, 2.0),
            (BitOr, -2.0, 1.0, -1.0),
            (BitAnd, f32::NAN, -1.0, 0.0),
            (LogAnd, 2.0, 0.0, 0.0),
            (LogAnd, -0.5, 3.0, 1.0),
            (LogOr, 0.0, -0.0, 0.0),
            (LogOr, 0.0, 1e-30, 1.0),
            (Atan2, 0.0, 0.0, 0.0),
            (Atan2, 0.0, 1.0, 0.0),
        ];
        for (op, f, k, want) in t {
            let got = rt_binop(op, f, k);
            assert_eq!(
                got.to_bits(),
                (want as f32).to_bits(),
                "{:?}({}, {})",
                op,
                f,
                k
            );
        }
        assert!(rt_binop_ok(ModUni) && rt_binop_ok(Atan2) && rt_binop_ok(Shl));
        // Inside C's defined domain the run-time op equals the static fold (binop_eval).
        for op in [
            ModUni, ModBi, IntDiv, Shl, Shr, BitAnd, BitOr, LogAnd, LogOr, Atan2,
        ] {
            for f in [-7.0f32, -2.5, -1.0, 0.0, 1.0, 3.0, 100.25] {
                for k in [-3.0f32, -1.0, 1.0, 2.0, 5.0] {
                    if let Ok(s) = binop_eval(op, f, k) {
                        assert_eq!(
                            rt_binop(op, f, k).to_bits(),
                            s.to_bits(),
                            "{:?}({}, {})",
                            op,
                            f,
                            k
                        );
                    }
                }
            }
        }
    }

    /// Cycle 60 (B69 b): the run-time unops as cUnop_onMessage ([U1]): domain edges give 0 (`sqrt`, `log*` of x <= 0),
    /// `wrap` of a negative is in [0, 1), and every value equals the static fold (unop_eval) where it is defined.
    #[test]
    fn run_time_unops_match_hvcc_c() {
        use UnOp::*;
        assert_eq!(rt_unop(Sqrt, -1.0), 0.0);
        assert_eq!(rt_unop(Log, 0.0), 0.0);
        assert_eq!(rt_unop(Log2, -4.0), 0.0);
        assert_eq!(rt_unop(Log10, 0.0), 0.0);
        assert_eq!(rt_unop(Wrap, -0.5), 0.5);
        assert_eq!(rt_unop(Wrap, -2.25), 0.75);
        assert_eq!(rt_unop(Abs, -0.5), 0.5);
        for op in [
            Abs, Sin, Cos, Tan, Atan, Exp, Log, Log2, Log10, Sqrt, Wrap, Floor, Ceil,
        ] {
            for f in [-2.5f32, -0.5, 0.0, 0.5, 1.0, 2.5, 10.0] {
                if let Ok(s) = unop_eval(op, f) {
                    assert_eq!(rt_unop(op, f).to_bits(), s.to_bits(), "{:?}({})", op, f);
                }
            }
        }
    }

    /// Cycle 60 (B69 b): a run-time `mod` / `sin` lowers on the queue (was QUEUE_BINOP_REFUSAL / QUEUE_UNOP_REFUSAL);
    /// a constant operand pair is still folded at compile time (no local).
    #[test]
    fn run_time_mod_and_sin_lower_on_the_queue() {
        let pd = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n\
             #X obj 0 0 sin;\n#X obj 0 0 print S;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            H
        );
        let q = plan(&pd).unwrap().unwrap().queue.unwrap();
        let mut stmts = Vec::new();
        for t in &q.targets {
            walk_stmts(&t.body, true, &mut stmts);
        }
        assert!(stmts
            .iter()
            .any(|(s, _)| matches!(s, QStmt::Let(_, QE::Bin(BinOp::ModUni, QV::L(_), QV::K(_))))));
        assert!(stmts
            .iter()
            .any(|(s, _)| matches!(s, QStmt::Let(_, QE::Un(UnOp::Sin, QV::L(_))))));
    }
}

/// Cycle 63 (w1-fire1, B54 / B70): `random` seeded from the build, queue -> `line~`, queue -> `bp~` centre frequency, the
/// new queue entry's guards (quotes harness/evidence/fire1-cycle63/hvcc_quotes.txt).
#[cfg(test)]
mod fire1_cycle63_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";

    fn pp(body: &str, seeds: Option<Vec<i64>>) -> Patch {
        let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
        p.random_seeds = seeds;
        p
    }

    fn all_stmts(q: &QueuePlan) -> Vec<QStmt> {
        fn walk(b: &[QStmt], out: &mut Vec<QStmt>) {
            for s in b {
                out.push(s.clone());
                if let QStmt::If(_, a, c) = s {
                    walk(a, out);
                    walk(c, out);
                }
            }
        }
        let mut v = Vec::new();
        for t in &q.targets {
            walk(&t.body, &mut v);
        }
        v
    }

    /// [R4] + [R5]: one seed per user `random` box in file order; 0 becomes 1; a negative C int wraps to u32; a wrong
    /// count or a non-int seed is an error; no seeds = an empty map (every earlier path).
    #[test]
    fn random_seed_map_follows_c_random_init() {
        let body = "#X obj 0 0 random 5;\n#X obj 0 0 random 7;\n#X obj 0 0 print;\n";
        assert!(random_seed_map(&pp(body, None)).unwrap().is_empty());
        let m = random_seed_map(&pp(body, Some(vec![0, -969670115]))).unwrap();
        assert_eq!(m[&0], 1);
        assert_eq!(m[&1], (-969670115i32) as u32);
        assert!(random_seed_map(&pp(body, Some(vec![3])))
            .unwrap_err()
            .contains("2 random object(s) but 1"));
        assert!(random_seed_map(&pp(body, Some(vec![3, 1 << 40])))
            .unwrap_err()
            .contains("not a C int"));
    }

    /// p63a's shape: a metro-driven `random` on the queue draws from the build seed ([R4]), a constant `seed` resets it
    /// by bits; the reference machine prints the transcribed draws. Without seeds the queue keeps QUEUE_OBJ_REFUSAL.
    #[test]
    fn random_on_the_queue_draws_from_the_build_seed() {
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 random 1000;\n#X obj 0 0 print R;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let q = build_queue(&pp(body, Some(vec![12345]))).unwrap();
        assert_eq!(q.rand_cells.len(), 1);
        assert_eq!(q.cells[q.rand_cells[0] as usize].to_bits(), 12345);
        assert!(all_stmts(&q)
            .iter()
            .any(|s| matches!(s, QStmt::Let(_, QE::Rand(_)))));
        let pr = q.run(48000.0, 100);
        let mut st = 12345u32;
        let want: Vec<f32> = (0..3)
            .map(|_| {
                let (s, f) = random_step(st);
                st = s;
                (f * 1000.0).floor()
            })
            .collect();
        let got: Vec<f32> = pr
            .iter()
            .take(3)
            .map(|(_, _, v)| match v[0] {
                TVal::F(x) => x,
                _ => f32::NAN,
            })
            .collect();
        assert_eq!(got, want);
        let e = build_queue(&pp(body, None)).unwrap_err();
        assert!(e.contains(QUEUE_OBJ_REFUSAL), "{}", e);
        let seeded = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X msg 0 0 seed 3;\n#X obj 0 0 random 9;\n\
                      #X obj 0 0 print R;\n#X obj 0 0 t b b;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
                      #X connect 5 1 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 3 0;\n#X connect 3 0 4 0;\n";
        let q = build_queue(&pp(seeded, Some(vec![77]))).unwrap();
        assert!(all_stmts(&q)
            .iter()
            .any(|s| matches!(s, QStmt::SetBits { bits: 3, .. })));
    }

    /// The static path folds a build-seeded `random` at compile time (m47_r01's shape now lowers with seeds; without
    /// them it keeps RANDOM_SEED_REFUSAL).
    #[test]
    fn static_random_uses_the_build_seed() {
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 random 100;\n#X obj 0 0 print R;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let e = ControlPlan::build(&pp(body, None)).unwrap_err();
        assert!(e.contains(RANDOM_SEED_REFUSAL), "{}", e);
        assert!(
            ControlPlan::build(&pp(body, Some(vec![5]))).is_ok(),
            "{:?}",
            ControlPlan::build(&pp(body, Some(vec![5])))
        );
    }

    /// [L1] [L4]: a control-driven line~ is a queue target (cells n x m t); `<v> <ms>` = a ramp, `<v>` = a jump,
    /// `stop`; the reference machine reproduces HV_SIMD_NONE's `x = (n > 0) ? x + m : t` on a new ramp.
    #[test]
    fn line_target_cells_and_messages() {
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 5;\n#X msg 0 0 1 10 \\, 0.5 \\, stop;\n#X obj 0 0 line~;\n\
                    #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let p = pp(body, None);
        assert!(q_line_target(&p, p.node(3).unwrap()));
        assert!(!q_sig_target_c62(&p, p.node(3).unwrap()));
        let q = build_queue(&p).unwrap();
        assert_eq!(q.line_cells, vec![(3, 0)]);
        let s = all_stmts(&q);
        assert!(s
            .iter()
            .any(|x| matches!(x, QStmt::LineSet { ms: Some(_), .. })));
        assert!(s
            .iter()
            .any(|x| matches!(x, QStmt::LineSet { ms: None, .. })));
        assert!(s.iter().any(|x| matches!(x, QStmt::LineStop(_))));
        let mut m = QMachine::new(&q, 48000.0);
        let mut loc = Vec::new();
        let ramp1: &'static [QStmt] = Box::leak(
            vec![QStmt::LineSet {
                cell: 0,
                v: QV::K(1.0),
                ms: Some(QV::K(10.0)),
            }]
            .into_boxed_slice(),
        );
        let ramp2: &'static [QStmt] = Box::leak(
            vec![QStmt::LineSet {
                cell: 0,
                v: QV::K(0.0),
                ms: Some(QV::K(10.0)),
            }]
            .into_boxed_slice(),
        );
        m.walk(ramp1, 0, &[], &mut loc);
        assert_eq!(m.cells[0].to_bits(), 480);
        assert_eq!(m.cells[2], 1.0 / 480.0);
        m.walk(ramp2, 0, &[], &mut loc);
        assert_eq!(
            m.cells[1],
            1.0 / 480.0,
            "n > 0: the new ramp starts at x + m"
        );
    }

    /// [B1]: a bp~ with control on inlet 1 only is a queue target (b0 a1 a2 + the stored fc); a q edge keeps it off.
    #[test]
    fn bp_target_cells_and_chain() {
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 5;\n#X msg 0 0 2000;\n#X obj 0 0 sig~ 1;\n\
                    #X obj 0 0 bp~ 300 2;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                    #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
        let p = pp(body, None);
        assert!(q_bp_target(&p, p.node(4).unwrap()));
        let q = build_queue(&p).unwrap();
        assert_eq!(q.bp_cells.len(), 1);
        let c = q.bp_cells[0].1 as usize;
        assert_eq!(
            q.cells[c + 3],
            300.0,
            "the stored fc starts at the creation arg"
        );
        let s = all_stmts(&q);
        for k in 0..3u32 {
            assert!(s
                .iter()
                .any(|x| matches!(x, QStmt::Store(cc, QV::L(_)) if *cc == c as u32 + k)));
        }
        assert!(s
            .iter()
            .any(|x| matches!(x, QStmt::Let(_, QE::Un(UnOp::Cos, _)))));
        assert!(s
            .iter()
            .any(|x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Pow, _, _)))));
        let q_edge = body.replace(
            "#X connect 2 0 4 1;",
            "#X connect 2 0 4 1;\n#X connect 2 0 4 2;",
        );
        let p2 = pp(&q_edge, None);
        assert!(!q_bp_target(&p2, p2.node(4).unwrap()));
    }

    /// The new entry keeps the static text when the class check would refuse the patch (h05's shape: an unconnected
    /// env~ beside a control-driven line~), and is not taken by a control-only patch.
    #[test]
    fn c63_entry_guards() {
        let base =
            "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\, 0 5;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        assert!(ControlPlan::build(&pp(base, None))
            .unwrap()
            .unwrap()
            .queue
            .is_some());
        let with_env = format!("{}#X obj 0 0 env~;\n", base);
        let e = ControlPlan::build(&pp(&with_env, None)).unwrap_err();
        assert!(
            e.contains("`env~`") && e.contains("control that reads a signal"),
            "{}",
            e
        );
        let ctl_only =
            "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\, 2;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
                        #X connect 1 0 2 0;\n";
        assert!(!c63_queue_entry(&pp(ctl_only, None)));
    }
}

#[cfg(test)]
mod fire2_cycle64_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";

    fn pp(body: &str) -> Patch {
        parse_patch(&format!("{}{}", H, body)).unwrap()
    }

    /// [E1] [E3] [E5]: the defaults 1024 / 512, Python int() truncation, HV_N_SIMD = 1 clamps (<= 1 -> 1, period >
    /// window -> window), a window above ENV_MAX_WINDOW and a non-numeric arg refused.
    #[test]
    fn env_args_follow_senv_init() {
        let a = |t: &str| {
            let p = pp(&format!("#X obj 0 0 {};\n", t));
            env_args(&p.nodes[0])
        };
        assert_eq!(a("env~").unwrap(), (1024, 512));
        assert_eq!(a("env~ 256 128").unwrap(), (256, 128));
        assert_eq!(a("env~ 300.7 200.9").unwrap(), (300, 200));
        assert_eq!(a("env~ 0 0").unwrap(), (1, 1));
        assert_eq!(a("env~ -5 -1").unwrap(), (1, 1));
        assert_eq!(a("env~ 100 300").unwrap(), (100, 100));
        assert_eq!(a("env~ 64").unwrap(), (64, 64));
        assert!(a("env~ 20000").is_err());
        assert!(a("env~ foo").is_err());
    }

    /// c64_queue_entry: only a patch whose every env~ has a signal input AND an output edge; an env~ with no output
    /// (corpus-errors herr35_h05_env's shape), with no input, or no env~ at all keeps every earlier route.
    #[test]
    fn c64_entry_needs_connected_env() {
        let ok =
            "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n";
        assert!(c64_queue_entry(&pp(ok)));
        let no_out =
            "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 1 0;\n";
        assert!(!c64_queue_entry(&pp(no_out)));
        let no_in = "#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 1 0;\n";
        assert!(!c64_queue_entry(&pp(no_in)));
        let two = format!("{}#X obj 0 0 env~;\n", ok);
        assert!(!c64_queue_entry(&pp(&two)), "an unconnected second env~");
        let none = "#X obj 0 0 loadbang;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n";
        assert!(!c64_queue_entry(&pp(none)));
        // env~ into a signal object: no signal outlet in hvcc -> not this route
        let to_sig =
            "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                      #X connect 1 0 2 0;\n";
        assert!(!c64_queue_entry(&pp(to_sig)));
    }

    /// build_queue: one target per env~ (shape [F], one payload float, the env index), in hvcc's signal order, the
    /// capacity +1 per env~, the dB message reaching the print and a moses on the same dispatch (probe p64d's class).
    #[test]
    fn env_targets_and_capacity() {
        let t = "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~ 256 128;\n#X obj 0 0 moses 50;\n#X obj 0 0 print LO;\n\
                 #X obj 0 0 print HI;\n#X obj 0 0 env~;\n#X obj 0 0 print F;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 0 0 5 0;\n\
                 #X connect 5 0 6 0;\n";
        let plan = ControlPlan::build(&pp(t)).unwrap().unwrap();
        let q = plan.queue.expect("a queue plan");
        assert_eq!(q.envs.len(), 2);
        // leaves in node order: print LO (3) walks back to env~ 1 first, print F (6) to env~ 5
        assert_eq!(q.envs[0].node, 1);
        assert_eq!((q.envs[0].window, q.envs[0].period), (256, 128));
        assert_eq!(q.envs[1].node, 5);
        assert_eq!((q.envs[1].window, q.envs[1].period), (1024, 512));
        for (k, e) in q.envs.iter().enumerate() {
            let tg = &q.targets[e.target as usize];
            assert_eq!(tg.env, Some(k as u32));
            assert_eq!(tg.shape, vec![QShape::F]);
            assert_eq!(tg.npay, 1);
        }
        let prints = |b: &[QStmt]| {
            fn walk(b: &[QStmt], out: &mut Vec<String>) {
                for s in b {
                    match s {
                        QStmt::Print { label, .. } => out.push(label.clone()),
                        QStmt::If(_, a, c) => {
                            walk(a, out);
                            walk(c, out);
                        }
                        _ => {}
                    }
                }
            }
            let mut v = Vec::new();
            walk(b, &mut v);
            v
        };
        // the If's then-branch is __if's k != 0 arm (outlet 1, HI), the else-branch outlet 0 (LO)
        assert_eq!(
            prints(&q.targets[q.envs[0].target as usize].body),
            vec!["HI", "LO"]
        );
        assert_eq!(
            prints(&q.targets[q.envs[1].target as usize].body),
            vec!["F"]
        );
        // 8 x 0 delays + 1 + 0 flushed + 0 host + 2 env~
        assert_eq!(q.capacity, 3);
    }
}

#[cfg(test)]
mod fm6_cycle70_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";

    fn pp(body: &str) -> Patch {
        parse_patch(&format!("{}{}", H, body)).unwrap()
    }

    /// Rule H ([H1]): a queue plan marks a phasor~ whose inlet 0 takes only SIGNAL edges as `PhasorMode::Signal`;
    /// a control-fed phasor~ (q_phasor_target), one with a phase edge, or one with no edge is not marked.
    #[test]
    fn queue_signal_phasor_modes() {
        let sigfed = pp(
            "#X obj 0 0 r F @hv_param 0 1000 0;\n#X obj 0 0 sig~;\n#X obj 0 0 phasor~ 99;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        );
        assert_eq!(queue_signal_phasors(&sigfed), vec![(2, PhasorMode::Signal)]);
        let plan = ControlPlan::build(&sigfed).unwrap().expect("a queue plan");
        assert!(plan.queue.is_some());
        assert_eq!(plan.phasor_mode(2), Some(PhasorMode::Signal));
        let ctlfed = pp(
            "#X obj 0 0 r F @hv_param 0 1000 0;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert!(queue_signal_phasors(&ctlfed).is_empty());
        let phase = pp(
            "#X obj 0 0 sig~ 3;\n#X obj 0 0 phasor~;\n#X obj 0 0 msg 0;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 1 1;\n",
        );
        assert!(queue_signal_phasors(&phase).is_empty());
        let unfed = pp("#X obj 0 0 phasor~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n");
        assert!(queue_signal_phasors(&unfed).is_empty());
    }

    /// Rule I ([C1]-[C7], j69b): a vcf~ q driven by a delay's msg (no host parameter) enters the queue; a vcf~
    /// without a q edge does not; the vcf-only flag is false when a line~ / bp~ target also enters.
    #[test]
    fn vcf_q_any_route_enters_the_queue() {
        let j69b = pp("#X obj 0 0 loadbang;\n#X obj 0 0 delay 2;\n#X msg 0 0 -1;\n#X obj 0 0 sig~ 0.25;\n\
             #X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 5 2;\n#X connect 3 0 5 0;\n#X connect 4 0 5 1;\n#X connect 5 0 6 0;\n");
        assert!(c63_queue_entry(&j69b));
        assert!(c63_vcf_only_entry(&j69b));
        let plan = ControlPlan::build(&j69b).unwrap().expect("a queue plan");
        assert!(plan.queue.is_some());
        let noq = pp(
            "#X obj 0 0 sig~ 0.25;\n#X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
        );
        assert!(!c63_queue_entry(&noq));
    }

    /// Rule I's refusal text: a vcf~ q route the queue does not take names the vcf~ inlet as a CONTROL inlet and the
    /// coupling that keeps the queue out (corpus-errors r70_01's shape); never the "signal-only object" text.
    #[test]
    fn vcf_q_refusal_names_its_cause() {
        let p = pp(
            "#X obj 0 0 loadbang;\n#X obj 0 0 delay 2;\n#X msg 0 0 -1;\n#X obj 0 0 sig~ 0.25;\n\
             #X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n#X obj 0 0 dac~;\n#X obj 0 0 samphold~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 5 2;\n#X connect 3 0 5 0;\n\
             #X connect 4 0 5 1;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 2 0 7 1;\n\
             #X connect 7 0 6 1;\n",
        );
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(e.contains(VCF_Q_STATIC_REFUSAL), "{}", e);
        assert!(
            e.contains("the run-time control queue does not take this patch"),
            "{}",
            e
        );
        assert!(e.contains("`samphold~` (node 7) inlet 1"), "{}", e);
        assert!(!e.contains("signal-only object `vcf~`"), "{}", e);
    }
}

/// Cycle 72 (w1-fm8, BF-10 / BF-11): `t s` (hvcc's `__cast_s`) and a symbol into `pack`'s left inlet (a stored
/// HASH, printed `0x%X`) on the static schedule, quotes fm8-cycle72 [C2] [C4] [P1]-[P4]; probes p72d-f.
#[cfg(test)]
mod fm8_cycle72_tests {
    use super::*;
    use crate::pdparse::parse_patch;

    fn load(rel: &str) -> Patch {
        let path = format!(
            "{}/../harness/evidence/fm8-cycle72/{}",
            env!("CARGO_MANIFEST_DIR"),
            rel
        );
        let text = std::fs::read_to_string(&path).expect("probe");
        crate::pdtree::load_patch_file(&path, &text).expect("loads")
    }

    /// The root print calls of a static plan, as `<label>: <atoms>` (symbols as text, floats `%g`-like).
    fn prints(p: &Patch) -> Vec<String> {
        let plan = ControlPlan::build(p).expect("lowers").expect("engaged");
        plan.root_ops
            .iter()
            .filter_map(|o| match o {
                CtlOp::Print { label, atoms } => Some(format!(
                    "{}: {}",
                    label,
                    atoms
                        .iter()
                        .map(|a| match a {
                            MAtom::Bang => "bang".to_string(),
                            MAtom::F(v) => format!("{}", v),
                            MAtom::Stop => "stop".to_string(),
                            MAtom::Sym(s) => s.clone(),
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn bf10_trigger_s_into_print() {
        assert_eq!(
            prints(&load("probes/p72d_trigger_s_casts.pd")),
            vec![
                "S: bang",
                "S: float",
                "S: symbol dog",
                "S: foo bar",
                "S: stop"
            ]
        );
        assert_eq!(
            prints(&load("probes/p72e_trigger_mixed_s_symbol.pd")),
            vec![
                "Pa: symbol stop",
                "Ps: symbol stop",
                "Pb: bang",
                "Pa: 5",
                "Pf: 5",
                "Ps: float",
                "Pb: bang"
            ]
        );
    }

    #[test]
    fn bf10_trigger_s_elsewhere_keeps_refusal() {
        let e =
            ControlPlan::build(&load("herr/e72b_trigger_s_into_float.pd")).expect_err("refused");
        assert!(e.ends_with(TRIGGER_S_REFUSAL), "{}", e);
        // a `t s` with an edge into a print's inlet 0 AND one into a float: refused (not every edge is a print)
        let pd = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 3;\n#X obj 10 70 t s s;\n\
                  #X obj 10 100 print P;\n#X obj 100 100 f;\n#X obj 100 130 print F;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 4 0 5 0;\n";
        let e = ControlPlan::build(&crate::pdtree::load_patch_file("t_s_s.pd", pd).expect("loads"))
            .expect_err("refused");
        assert!(e.ends_with(TRIGGER_S_REFUSAL), "{}", e);
        let _ = parse_patch;
    }

    #[test]
    fn bf10_cast_s_rule() {
        assert_eq!(
            cast_s(&[MAtom::Bang]),
            Some(vec![MAtom::Sym("bang".into())])
        );
        assert_eq!(
            cast_s(&[MAtom::F(3.0), MAtom::F(4.0)]),
            Some(vec![MAtom::Sym("float".into())])
        );
        let m = vec![MAtom::Sym("symbol".into()), MAtom::Sym("x".into())];
        assert_eq!(cast_s(&m), Some(m.clone()));
        assert_eq!(cast_s(&[MAtom::Stop]), Some(vec![MAtom::Stop]));
        assert_eq!(cast_s(&[]), None);
        assert_eq!(
            cast_s(&[MAtom::Sym(format!("{}3:foo", HASH_TAG))]),
            None,
            "a hash element: cCast_onMessage's default case sends nothing"
        );
    }

    #[test]
    fn bf11_pack_symbol_left_stores_hash() {
        assert_eq!(hv_hash_str("foo"), 0x8FEA_6375);
        assert_eq!(hv_hash_str("symbol"), 0x06D6_0E6E);
        assert_eq!(
            prints(&load("probes/p72f_pack_symbol_left.pd")),
            vec!["K: 0x8FEA6375 5 0", "K: 7 5 0", "K: 0x6D60E6E 0x27F6E557 0"]
        );
        let e = ControlPlan::build(&load("herr/e72c_pack_symbol_left_into_float.pd"))
            .expect_err("refused");
        assert!(e.contains("a symbol into `f` / `float`"), "{}", e);
    }
}

/// Cycle 73 (w1-fm9, B-OP5 step 9): read-only `tabread` on the run-time queue
/// (`harness/evidence/fm9-cycle73/hvcc_quotes.txt` [A1] [B1] [C3]-[C5] [S1]-[S4]).
#[cfg(test)]
mod queue_tabread_tests {
    use super::*;
    use crate::pdtree::parse_patch_file;

    const HEAD: &str =
        "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
                        #X obj 10 70 f;\n#X obj 50 70 + 1;\n#X obj 10 100 tabread tb;\n\
                        #X obj 10 130 print b;\n";
    const ARR: &str = "#N canvas 0 22 450 278 (subpatch) 0;\n#X array tb 2 float 1;\n#A 0 7 8 9;\n\
                       #X restore 200 10 graph;\n";
    const WIRES: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                         #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";

    fn build(t: &str) -> Result<ControlPlan, String> {
        ControlPlan::build(&parse_patch_file("t.pd", t).expect("parses"))
            .map(|p| p.expect("engaged"))
    }

    fn floats(q: &QueuePlan, samples: u64) -> Vec<(u32, f32)> {
        q.run(48000.0, samples)
            .into_iter()
            .map(|(ts, _, v)| match v.as_slice() {
                [TVal::F(x)] => (ts, *x),
                other => panic!("not one float: {:?}", other),
            })
            .collect()
    }

    /// p73b's shape in one file: metro 10 -> counter -> `tabread tb` ([7 8 9 0], B59): the clamp
    /// of tabread.pd, then buffer[x]; one read-only table in the plan, read at run time.
    #[test]
    fn metro_counter_reads_constant_table() {
        let t = format!("{}{}{}", HEAD, ARR, WIRES);
        let p = build(&t).expect("lowered");
        let q = p.queue.expect("a queue plan");
        assert_eq!(q.tables, vec![vec![7.0, 8.0, 9.0, 0.0]]);
        assert_eq!(
            floats(&q, 2048),
            vec![(0, 7.0), (480, 8.0), (960, 9.0), (1440, 0.0), (1920, 0.0)]
        );
        fn has_tabread(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::Let(_, QE::TabRead(0, _)) => true,
                QStmt::If(_, a, c) => has_tabread(a) || has_tabread(c),
                _ => false,
            })
        }
        assert!(q.targets.iter().any(|t| has_tabread(&t.body)));
    }

    /// `set` of the tabread's own table is a no-op (quantizer2's loadbang); another table is refused.
    #[test]
    fn set_own_table_noop_other_refused() {
        let own = format!(
            "{}#X msg 120 40 set tb;\n{}{}#X connect 0 0 6 0;\n#X connect 6 0 4 0;\n",
            HEAD, ARR, WIRES
        );
        let q = build(&own).expect("lowered").queue.expect("queue");
        assert_eq!(floats(&q, 1024).len(), 3);
        let other = format!(
            "{}#X msg 120 40 set tc;\n{}#N canvas 0 22 450 278 (subpatch) 0;\n#X array tc 2 float 3;\n\
             #A 0 1 2;\n#X restore 200 10 graph;\n{}\
             #X connect 0 0 6 0;\n#X connect 6 0 4 0;\n",
            HEAD, ARR, WIRES
        );
        let e = build(&other).expect_err("refused");
        assert!(e.contains(QUEUE_TABSET_REFUSAL), "{}", e);
    }

    /// A patch with a `tabwrite` keeps the cycle-46 refusal on its queue `tabread` (not read-only);
    /// a ROOT-canvas array that is the last of its canvas is never finalized (B59: [7 8 9]).
    #[test]
    fn tabwrite_keeps_refusal_constant_index_folds() {
        let w = format!("{}{}#X obj 200 200 tabwrite tb;\n{}", HEAD, ARR, WIRES);
        let e = build(&w).expect_err("refused");
        assert!(e.contains(QUEUE_OBJ_REFUSAL), "{}", e);
        let k = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
                 #X msg 10 70 2;\n#X obj 10 100 tabread tb;\n#X obj 10 130 print b;\n\
                 #X array tb 2 float 1;\n#A 0 7 8 9;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let q = build(k).expect("lowered").queue.expect("queue");
        assert!(q.tables.iter().all(|t| t == &vec![7.0, 8.0, 9.0]));
        assert_eq!(floats(&q, 1024), vec![(0, 9.0), (480, 9.0), (960, 9.0)]);
    }
}
