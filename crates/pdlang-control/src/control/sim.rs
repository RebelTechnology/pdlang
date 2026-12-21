//! The static schedule: the compile-time message simulation `Sim` (loadbang / del dispatches).

use super::msg::{PdTrigL, SYMBOLATOM_REFUSAL};
use super::prims::{
    list_initial, pd_no_symbol_class, pd_nomethod_words, HV_SYMATOM, PD_LIST_FROMSYM,
    PD_LIST_TOSYM, PD_UNTIL,
};
use super::symvals::{pd_bang_post_words, pd_no_bang_entry, PD_TRIGGER_L_BADARG_REFUSAL};
use super::{
    atom_hash, binop_arg_mode, binop_eval, binop_eval_raw, binop_nan_insensitive, binop_nan_text,
    binop_of, binop_of_mode, c_float_literal, c_int, case_hash, cast_s, cerr, ctl_succ, del_args,
    del_is_stop, exp_clamp, float_obj_value, has_sigctl, hash_atom, hash_refusal, hv_hash_str,
    is_bang_obj, is_expr_obj, is_hv_prim, is_recv_obj, is_send_obj, list_combine, list_i32,
    list_int_at, list_slice, list_trim, list_untrim, pd_atom_of, pd_binop, pd_garray_list,
    pd_random_msg, pd_random_seed_of, pd_random_step, pd_table_list_atoms, pd_table_read, pd_unop,
    phasor_phase_bits, phasor_phase_defined, print_label, random_seed_of, random_step, substitute,
    sym_of, trigger_casts, trigger_casts_s, trigger_s_to_print, unop_eval, unop_of, unop_of_mode,
    Arg, BinOp, Cast, CtlOp, Dispatch, HashMap, HashSet, MAtom, Node, NodeKind, Patch, PdAtom,
    PdRandomMsg, PhasorMode, RawAtom, RawEv, TAct, TState, UnOp, HASH_TAG, HV_CAST_B, HV_IF,
    HV_LIST, HV_PACK, HV_RANDOM, HV_SLICE, HV_SWITCH, HV_SYMHASH, HV_TABLEN, HV_TABREAD,
    HV_TABWRITE, HV_UNUSED_INLET, HV_VAR, LIST_DEL_REFUSAL, LS_SEND_NAME_REFUSAL,
    LS_SEND_RECV_REFUSAL, PD_RANDOM, PD_TABCONST_ARG_REFUSAL, PD_TABLIST_ORDER_REFUSAL,
    PD_TABLIST_RUNTIME_REFUSAL, PD_VCOMMON, RANDOM_SEED_RANGE_REFUSAL, RANDOM_SEED_REFUSAL,
    SEQ_REFUSAL, TABLE_REFUSAL, VALUE_DEL_REFUSAL,
};
use pdlang_front::compat::{
    ArithRules, ClassModel, ExprDialect, HostRules, Kernels, MessageRules, OrderRules, RefusalText,
    RouteRules, SignalInletRule,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// A bang into a pd-mode class with no bang method (`sel` / `select`, `moses`) from a scheduled `del` dispatch where
/// the static schedule does not print at a dispatch's time (Pd posts "no method for 'bang'" then; `print`'s rule).
pub(super) const PD_BANG_DISPATCH_REFUSAL: &str =
    "a bang into `sel` / `select` / `moses` from a scheduled del bang (vanilla Pd posts \"no method for 'bang'\" \
     at that time) is not modelled by the static schedule";

/// The classes, other than `sel` / `select` / `moses`, whose box the pd modes' static schedule answers a bang into
/// the left inlet with Pd's post (`<class>: no method for 'bang'`, [`pd_bang_post_words`]) and nothing sent: each
/// Pd class (src/x_acoustics.c, x_arithmetic.c, x_midi.c, d_ctl.c at f009fd8d) has neither a bang, a list nor
/// an anything method, so a bang falls to `pd_defaultanything` (src/m_class.c). With the node of the box's
/// expansion its left inlet feeds (`None`: the box is one node, its inlet 0), so a connection into a right inlet
/// keeps its own path. The class name is Pd's, which is also the box's. A pd-mode loadbang into `delread~`,
/// `tabread`, `tabread4`, `tabwrite` or a control `line` builds on the run-time queue (`ControlPlan::build`'s
/// routes), whose post is the queue's (docs/DESIGN-control-runtime.md).
pub(super) const PD_NO_BANG_CLASSES: &[(&str, Option<&str>)] = &[
    ("mtof", Some(super::prims::PD_MTOF)),
    ("ftom", Some(super::prims::PD_FTOM)),
    ("powtodb", Some(super::prims::PD_POWTODB)),
    ("rmstodb", Some(super::prims::PD_RMSTODB)),
    ("dbtopow", Some(super::prims::PD_DBTOPOW)),
    ("dbtorms", Some(super::prims::PD_DBTORMS)),
    ("sin", None),
    ("cos", None),
    ("tan", None),
    ("atan", None),
    ("sqrt", None),
    ("exp", None),
    ("abs", None),
    ("wrap", None),
    // The pd modes' stripnote template: its inlet feeds a `t a a`; its right inlet an `unpack`.
    ("stripnote", Some("t")),
    // hvcc's makenote.pd: its left inlet feeds an `unpack f f f`, expanded into one `__slice` per outlet; its
    // right inlets feed `f` boxes.
    ("makenote", Some(HV_SLICE)),
    // Not `sig~`: the pd modes put a `sig~` of their own in front of a message-fed signal inlet (`+~`'s right inlet,
    // `lop~`'s cutoff, ...), which stands for that object's inlet and is not told from a user's `sig~` here; a bang
    // there is Pd's post of that object or its inlet.
    ("line~", None),
];

/// [`PD_BANG_DISPATCH_REFUSAL`] for a class of [`PD_NO_BANG_CLASSES`].
fn pd_no_bang_dispatch_refusal(class: &str) -> String {
    format!(
        "a bang into `{}` from a scheduled del bang (vanilla Pd posts \"{}: no method for 'bang'\" at that time) is \
         not modelled by the static schedule",
        class, class
    )
}

#[derive(Clone, Default)]
pub(super) struct DelSt {
    ms: f32,
    /// The creation time unit ([`super::pd_creation_unit`]), 1.0 = none.
    unit: f32,
    /// The dispatch (None = root) whose propagation touched this del.
    owner: Option<Option<usize>>,
    pub(super) pending: Option<usize>,
}

#[derive(Clone)]
pub(super) struct Sim<'a> {
    pub(super) patch: &'a Patch,
    /// Every control receiver of (node, outlet), in `#X connect` FILE order —
    /// hvcc's call order (docs/DESIGN-control-runtime.md section 6).
    pub(super) out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    /// Each control send's bus name.
    pub(super) send_name: HashMap<usize, String>,
    /// Per bus name, its receivers in hvcc's call order (file order).
    pub(super) bus: HashMap<String, Vec<usize>>,
    /// `,` / `;` message boxes (and those built from `;` parts) ->
    /// the original message box.
    pub(super) seq_origin: HashMap<usize, usize>,
    /// Each control binop's stored right operand `k` (`cBinop_init`).
    pub(super) binop_k: HashMap<usize, f32>,
    /// binops with a connected right inlet (hvcc's stateful `__add`
    /// form, `cBinop_onMessage`); the rest are the `__add_k` constant form
    /// (`cBinop_k_onMessage`: a list's 2nd element is used, NOT stored).
    pub(super) binop_stateful: HashSet<usize>,
    /// libpd / pdlang mode, each control binop's left operand `x_f1` (Pd's
    /// `binop1_float` stores it; a bang reuses it). Empty in hvcc mode.
    pub(super) pd_binop_f1: HashMap<usize, f32>,
    /// Each bare-number object's stored value (`__var`, `cVar_init_f`); in the pd modes also, under its
    /// `__switchcase`'s node, the case a one-case `sel` / `route`'s right inlet stored (`pd_set_case`).
    pub(super) var_val: HashMap<usize, f32>,
    /// In the pd modes, on the build that models the lifted classes, each `value` name's float once a message stored
    /// one (absent: 0, `value_get`'s new `vcommon`): Pd's one `vcommon` per name, which every box of the name and the
    /// name's receiver share (src/x_connective.c).
    pub(super) pd_values: HashMap<String, f32>,
    /// Each `__if`'s `k` (`cIf_init(&o, k != 0)`).
    pub(super) if_k: HashMap<usize, bool>,
    /// Each `__pack`'s stored message (`cPack_init` floats).
    pub(super) pack_vals: HashMap<usize, Vec<MAtom>>,
    /// Each `__list`'s `o->list` (`cList_init`: a lone bang).
    pub(super) lists: HashMap<usize, Vec<MAtom>>,
    /// Each `__random`'s `o->state` once a draw or a `seed` set it (absent: its box's entry in `rand_init`).
    pub(super) rand_state: HashMap<usize, u32>,
    /// Each user `random` box's initial state ([`random_seed_map`] of the patch as given: the `--random-seed`
    /// value or the default, one per box): an output before any `seed` starts from it.
    pub(super) rand_init: HashMap<usize, u32>,
    /// Each pd-mode `random`'s `x_f` once a message set it (absent: the creation arg).
    pub(super) pd_rand_f: HashMap<usize, f32>,
    /// Per `list store`, which elements of `o->list` are symbols whose
    /// STRINGS live in `o->list`'s own buffer (the cold inlet's `msg_copy`); a
    /// rebuild that keeps one of them reads freed memory in hvcc.
    pub(super) list_deep: HashMap<usize, Vec<bool>>,
    /// `__list` nodes whose output is being propagated right now (their
    /// outgoing message may point into `o->list`).
    pub(super) list_active: HashSet<usize>,
    /// (node, inlet) reachable from a `__list` outlet (its symbols may
    /// point into a list object's buffer): a pointer store there is refused.
    pub(super) list_fed: HashSet<(usize, InletIdx)>,
    /// The names a pd-mode `list store` `send` delivered to on the static schedule ([`Sim::pd_list_store_send`]):
    /// their receives have an in-patch sender.
    pub(super) ls_sent_static: std::collections::BTreeSet<String>,
    /// Per synthetic node of the value-object expansion, the user's
    /// node it came from (named in its diagnostics).
    pub(super) syn_origin: HashMap<usize, (usize, String)>,
    /// The user's value objects of a `SIGNAL_LIFTED_VALUE_CLASSES` class that reach a signal object
    /// (`observable_values`): their expansions model the messages `lifted_input_refusal` admits, with Pd's `int`
    /// zero and, in the pd modes, Pd's `sel` / `route` float compare and one-case right inlet.
    pub(super) lifted: HashSet<usize>,
    /// Messages delivered so far (a fan-out blow-up guard).
    pub(super) sends: usize,
    /// Message boxes whose every path reaches a `print` (symbols allowed).
    pub(super) print_only: HashSet<usize>,
    pub(super) phasor_mode: HashMap<usize, PhasorMode>,
    pub(super) dels: HashMap<usize, DelSt>,
    pub(super) disp: Vec<(Dispatch, bool)>,
    pub(super) next_dfs: HashMap<Option<usize>, u32>,
    /// The timed class (`docs/DESIGN-control-timed.md` section 6 step 1):
    /// hvcc's message queue simulated at compile time with symbolic timestamps.
    /// `None` on the static path, so nothing there changes.
    pub(super) tq: Option<TState>,
    /// Every control table's contents, by name (`table_defs`), as the
    /// compile-time simulation reads and writes them; per `__tabread` / `__tabwrite` its
    /// current table (`None` = hvcc's NULL after a `set` naming no table) and per
    /// `__tabwrite` its index `x` (cTabwrite_init: 0).
    pub(super) tables: HashMap<String, Vec<f32>>,
    pub(super) tab_cur: HashMap<usize, Option<String>>,
    pub(super) tab_x: HashMap<usize, u32>,
    /// The timed path lowers `sig~` / `snapshot~` / `threshold~` messages (a patch with
    /// a signal -> control object); `false` everywhere else.
    pub(super) sigctl: bool,
    /// Per `snapshot~` node, its position in hvcc's signal-function order (the index
    /// of its `TAtom::Snap` / `TAct::SnapArm` cell); empty everywhere else.
    pub(super) snap_k: HashMap<usize, usize>,
    /// Each control `expr`'s `args` (`ControlExpr::args`, 0.0f at init).
    pub(super) expr_args: HashMap<usize, Vec<f32>>,
    /// libpd / pdlang mode: each filter method's generation carrier's count (`desugar::SigMethRole`; absent: 0).
    pub(super) meth_gen: HashMap<usize, f32>,
    /// In the pd modes, each message box whose contents a `set` message replaced (`message_set`, src/g_text.c):
    /// its atoms now, every one a constant.
    pub(super) msg_set: HashMap<usize, Vec<MAtom>>,
    /// In the pd modes, on the build that models the lifted classes, the static schedule also models a control
    /// `line` the loadbang instant, `del` bangs and grain ticks feed (`pdctlline.rs`), a `print` a scheduled dispatch reaches and
    /// the value computation a dispatch reaches ([`Self::folds_at`]); `false` everywhere else, where all three are refused.
    pub(super) line_static: bool,
    /// Each modelled `line`'s state, from the first message into it.
    pub(super) pd_lines: HashMap<usize, super::pdctlline::PdLineSt>,
    /// In the pd modes, each `line~`'s `x_inletvalue` (its right inlet's ramp time) once a float set it (absent: 0).
    pub(super) pd_line_in: HashMap<usize, f32>,
    /// The Pd time of each dispatch of `disp` (Pd units, `pd_time_u` over its parents), filled in as
    /// `Sim::pd_now` reads them: a long ramp's tick chain is as deep as it has ticks.
    pub(super) disp_now: Vec<f64>,
}

pub(super) const MAX_DEPTH: usize = 256;
/// A plan body holds a [`super::queue::QStmt::Loop`] (a counting loop whose trip count is a run-time value) where an
/// analysis assumes a finite straight-line / branching body. Each analysis that cannot bound the loop refuses with
/// this text (never silently treating the body as run once), in the patch's terms: the `{}` is what the analysis
/// bounds ([`LOOP_ANALYSIS_WHAT`]). The widened counting loop a real build forms passes the analyses consulted on its
/// path (its body enqueues nothing, so the pending-slot bound accepts it); a build whose loop a consulted analysis
/// cannot bound keeps refusing.
pub(super) const LOOP_ANALYSIS_REFUSAL: &str =
    "a counted loop's body sends into a box whose pending messages (a `pipe`, `delay` or `metro`) or state pdlang \
     cannot bound in a loop: it bounds {} only outside a loop";

/// Each analysis's name as its callers pass it to [`loop_analysis_refusal`] (the start of the name), and what it
/// bounds in the patch's terms, for [`LOOP_ANALYSIS_REFUSAL`]. A name not listed reads as the last entry's words.
const LOOP_ANALYSIS_WHAT: &[(&str, &str)] = &[
    (
        "pending-slot bound",
        "how many messages each `delay`, `pipe` or `metro` keeps pending",
    ),
    ("pipe bound", "how many messages each `pipe` keeps pending"),
    (
        "timing rules",
        "when the messages each `delay`, `pipe` or `metro` keeps pending come out",
    ),
    (
        "range analysis (each value's range from the parameters' declared ranges) of the `makefilename` names",
        "the names a `makefilename` makes from the values the host sends",
    ),
    (
        "range analysis",
        "the range of each value from the host parameters' declared ranges",
    ),
    (
        "counting bound",
        "how many messages a counter that is reset lets through",
    ),
    ("restart-timing analysis", "how long a restarted `delay` waits"),
    (
        "static timed schedule",
        "the times of the messages a patch with no run-time input sends",
    ),
    ("", "the messages each box keeps pending"),
];

/// Does any statement of `body` (through `If` arms) hold a [`super::queue::QStmt::Loop`] or a re-entrant procedure
/// ([`super::queue::QStmt::Reentrant`])? Read by the test-only loop refusals and the loop-on queue tests.
#[cfg(test)]
pub(super) fn body_has_loop(body: &[super::queue::QStmt]) -> bool {
    use super::queue::QStmt;
    body.iter().any(|s| match s {
        QStmt::Loop { .. } | QStmt::Reentrant { .. } => true,
        QStmt::If(_, a, b) => body_has_loop(a) || body_has_loop(b),
        _ => false,
    })
}

/// The refusal of the named analysis for a plan holding a loop ([`LOOP_ANALYSIS_REFUSAL`]), the analysis named by
/// what it bounds ([`LOOP_ANALYSIS_WHAT`]: the first entry whose name starts `analysis`).
pub(super) fn loop_analysis_refusal(analysis: &str) -> Diag {
    let what = LOOP_ANALYSIS_WHAT
        .iter()
        .find(|(name, _)| analysis.starts_with(name))
        .map_or("", |(_, what)| what);
    diag!("control: {}", LOOP_ANALYSIS_REFUSAL.replace("{}", what)).code(Code::MessageLoop)
}

/// Every (analysis name, refusal) pair of [`LOOP_ANALYSIS_WHAT`]: the texts the scan in `qsize_causes_tests.rs` reads.
#[cfg(test)]
pub(super) fn loop_analysis_texts() -> Vec<(&'static str, String)> {
    LOOP_ANALYSIS_WHAT
        .iter()
        .map(|(name, _)| (*name, loop_analysis_refusal(name).into_text()))
        .collect()
}

/// On the timed path, a `list store` `send` under libpd / pdlang prints in its trigger's
/// instant (Pd's synchronous `pd_list`) instead of hvcc's next-block deferral.
pub const PD_LS_SEND_SYNC: bool = true;
/// The synchronous message depth the STATIC / TIMED compile-time simulation follows
/// (hvcc's own recursion runs on the C stack; test-array's 100-step `f` / `+ 1` / `sel 100` loop
/// through `tabread` is deeper than [`MAX_DEPTH`]). The run-time queue path keeps [`MAX_DEPTH`].
const MAX_DEPTH_SIM: usize = 4096;
/// The refusal of a send past [`MAX_DEPTH_SIM`] whose nesting re-enters an object (a message loop).
pub(super) const SIM_LOOP_REFUSAL: &str =
    "control message recursion (a message loop) is not supported";
/// The refusal of a send past [`MAX_DEPTH_SIM`] down a chain of distinct objects (no loop).
pub(super) fn sim_depth_refusal() -> String {
    format!(
        "a control message chain more than {} messages deep is not supported",
        MAX_DEPTH_SIM
    )
}
thread_local! {
    /// The synchronous sends in progress on this thread, outermost first: each one's simulation (its address: a
    /// simulation may run inside another's send) and node. Read only to word a [`MAX_DEPTH_SIM`] refusal.
    static SEND_PATH: std::cell::RefCell<Vec<(usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Pops this send's [`SEND_PATH`] entry however the send returns.
struct SendPathEntry;
impl Drop for SendPathEntry {
    fn drop(&mut self) {
        SEND_PATH.with(|p| p.borrow_mut().pop());
    }
}
/// The stack of the thread [`ControlPlan::build`] runs on (virtual; Linux commits
/// only what the recursion touches). A debug build's `send` -> `send_inner` -> `emit` frames
/// at [`MAX_DEPTH_SIM`] levels need far more than a default 8 MiB main-thread stack.
pub(super) const CTL_STACK_BYTES: usize = 1 << 30;
/// Upper bound on compile-time message deliveries (fan-out can grow
/// a trigger tree exponentially).
pub(crate) const MAX_SENDS: usize = 100_000;
/// The words of the [`MAX_SENDS`] refusal, whose `id` a pd-mode `until` takes to name itself instead (`Sim::pd_until`).
const SENDS_BLOWUP: &str = "control messages at compile time (a fan-out blow-up)";
/// The static loadbang schedule's refusal of a `list store` `send` message.
pub(super) const LS_SEND_STATIC_REFUSAL: &str =
    "the `send` message (hvcc delivers the stored list to the named receive at a later \
     block, a run-time-timed dispatch this schedule does not build) is not supported";
/// The most rounds a pd-mode `until` runs on the static loadbang schedule (`Sim::pd_until`): a count above it is
/// refused, and so is a bang not stopped within it (each round of a loop that is observed sends at least one
/// message, so [`MAX_SENDS`] bounds it as well).
pub(super) const PD_UNTIL_MAX_ROUNDS: usize = MAX_SENDS;
/// A pd-mode `until`'s refusal of a message into its right inlet that is not a bang (Pd's `bang2` inlet posts
/// "inlet: expected 'bang' but got ..." for it).
pub(super) const PD_UNTIL_RIGHT_REFUSAL: &str =
    "a message other than a bang into the right inlet (Pd posts an inlet \
     error) is not modelled by the static loadbang schedule";
/// A pd-mode `until`'s refusal of a symbol, or a list holding one (Pd has no method for it: an error).
pub(super) const PD_UNTIL_SYMBOL_REFUSAL: &str =
    "a symbol, or a list holding one (Pd posts \"no method\"), is not \
     modelled by the static loadbang schedule";
/// A pd-mode `until`'s refusal of a list of two or more floats (Pd's `obj_list` sends the rest into the right inlet,
/// which posts an inlet error, then the first into the left).
pub(super) const PD_UNTIL_LIST_REFUSAL: &str =
    "a list of two or more atoms (Pd sends the rest into the right \
     inlet, which posts an inlet error) is not modelled by the static loadbang schedule";
/// Upper bound on scheduled `del` dispatches (the init-time order selection is
/// unrolled, O(D^2)).
pub(crate) const MAX_DISPATCHES: usize = 64;
/// Upper bound on the scheduled dispatches (grain ticks and `del` bangs together) of a plan with a modelled control
/// `line` (`pdctlline.rs`). Such a plan is built only in the pd modes, whose order is sorted at compile time (libpd
/// mode's Pd-time table, pdlang mode's sample-clock table past [`MAX_DISPATCHES`], `lower/rt.rs` `build_ctl_rt`),
/// so its order code is O(1) and its tables O(D) (docs/DESIGN-control-runtime.md, "Long control `line` ramps").
/// A ramp's grain ticks share one case of the run-time dispatch switch, its constants in compile-time tables
/// (`lower/abi.rs` `emit_static_dispatch`, `lower/rt.rs` `DispGroup`), so its code does not grow with the ticks
/// either; the bound caps the tables. 4096 ticks are 82 s at Pd's default 20 ms grain.
pub(super) const MAX_LINE_DISPATCHES: usize = 4096;

/// The atoms of a message Pd's `list` objects take by their list method: a bang is the empty list, a leading `list`
/// selector is dropped, and every other atom is a float. `None` for anything holding a symbol (Pd's `_anything`).
pub(super) fn pd_list_floats(msg: &[MAtom]) -> Option<Vec<MAtom>> {
    let rest = match msg {
        [MAtom::Bang] => return Some(Vec::new()),
        [MAtom::Sym(s), rest @ ..] if s == "list" => rest,
        _ => msg,
    };
    rest.iter()
        .all(|a| matches!(a, MAtom::F(_)))
        .then(|| rest.to_vec())
}

/// Pd's `outlet_list` of `atoms` as the simulation carries it: an empty list is a lone bang.
fn pd_list_out(atoms: &[MAtom]) -> Vec<MAtom> {
    if atoms.is_empty() {
        vec![MAtom::Bang]
    } else {
        atoms.to_vec()
    }
}

/// A message's atoms as Pd's list methods see them (`unpack_list` / `unpack_anything`, src/x_connective.c; the
/// list methods of src/x_list.c): a bang is the empty list, `list a b` the list `a b`, `symbol s` the list `s` and
/// `float f` the list `f` (`pd_defaultbang` / `_symbol` / `_float`, src/m_class.c); a message of another selector
/// is its selector then its arguments.
pub(super) fn pd_list_atoms(msg: &[MAtom]) -> Vec<MAtom> {
    match msg {
        [] | [MAtom::Bang] => Vec::new(),
        [MAtom::Sym(s)] if s == "bang" || s == "list" => Vec::new(),
        [MAtom::Sym(s)] if s == "symbol" => vec![MAtom::Sym(String::new())],
        [MAtom::Sym(s), rest @ ..] if s == "list" => rest.to_vec(),
        [MAtom::Sym(s), a] if s == "symbol" || s == "float" => vec![a.clone()],
        _ => msg.to_vec(),
    }
}

/// The name of the message Pd posts "no method for" when `msg` reaches a class without a method for it: the
/// selector (`bang` for a bang or an empty list, `float` for a float or a list led by one).
fn pd_no_method_sel(msg: &[MAtom]) -> String {
    match msg {
        [] | [MAtom::Bang, ..] => "bang".to_string(),
        [MAtom::F(_), ..] => "float".to_string(),
        [MAtom::Sym(s)] if s == "list" => "bang".to_string(),
        [MAtom::Sym(s), MAtom::F(_), ..] if s == "list" => "float".to_string(),
        [a, ..] => sym_of(a).unwrap_or("?").to_string(),
    }
}

/// The selector of `msg` when it is one Pd's `select` has no method for (`select_setup`, src/x_connective.c: both
/// classes have a float and a symbol method; a list reaches them through `pd_defaultlist`), which Pd answers with its
/// `select: no method for '<sel>'` post ([`super::symvals::pd_sel_has_method`]); `None` for a bang (its own post,
/// [`super::symvals::PD_SEL_BANG_POST`]), a float, a `float`, `symbol` or `list` selector.
pub(super) fn pd_sel_nomethod_sel(msg: &[MAtom]) -> Option<String> {
    let sel = match msg.first()? {
        MAtom::Sym(s) => s.as_str(),
        MAtom::Stop => "stop",
        MAtom::Bang | MAtom::F(_) => return None,
    };
    (!super::symvals::pd_sel_has_method(sel)).then(|| sel.to_string())
}

/// The message a list `msg` delivers to a pd-mode multi-case `sel` / `select` (`sel2_class`, src/x_connective.c
/// `select_setup`: a float and a symbol method only, no inlet past the first). `pd_defaultlist` (src/m_class.c)
/// gives one atom to the float or symbol method and the rest to `obj_list` (src/m_obj.c), which sends the atoms after
/// the first to inlets the class does not have and the first to its float or symbol method; the empty list falls
/// through `pd_emptylist` to the `no method for 'bang'` post. So a list is its first atom, a float or `symbol s`,
/// and the empty list is a bang ([`super::symvals::PD_SEL_BANG_POST`]). A one-case box (`sel1_class`) has a right
/// inlet, which `obj_list` gives the second atom: `multi` false keeps a list of two or more atoms unchanged. `None`:
/// unchanged.
pub(super) fn pd_sel_list(msg: &[MAtom], multi: bool) -> Option<Vec<MAtom>> {
    let atoms = match msg.first() {
        Some(MAtom::Sym(s)) if s == "list" => msg.len() - 1,
        _ => msg.len(),
    };
    if atoms >= 2 && !multi {
        return None;
    }
    match msg {
        [MAtom::Sym(s)] if s == "list" => Some(vec![MAtom::Bang]),
        [MAtom::Sym(s), MAtom::F(x), ..] if s == "list" => Some(vec![MAtom::F(*x)]),
        [MAtom::Sym(s), a, ..] if s == "list" && is_sym(a) => Some(sym_msg(a.clone())),
        [MAtom::F(x), _, ..] => Some(vec![MAtom::F(*x)]),
        _ => None,
    }
}

/// A list of two or more atoms into a pd-mode one-case `sel` / `select` (`sel1_class`, which has a float and a symbol
/// method only): `pd_defaultlist` hands it to `obj_list` (src/m_class.c, src/m_obj.c at f009fd8d), which sends atom 1
/// into the box's one other inlet, the case's (the atoms past it go to inlets the box does not have), then atom 0 to
/// the float or symbol method. Each as the message that inlet receives (a float, or `symbol s`), atom 0's first.
/// `None`: not such a list.
pub(super) fn pd_sel1_list(msg: &[MAtom]) -> Option<(Vec<MAtom>, Vec<MAtom>)> {
    let atoms = match msg {
        [MAtom::Sym(s), rest @ ..] if s == "list" => rest,
        [MAtom::F(_), ..] => msg,
        _ => return None,
    };
    let one = |a: &MAtom| match a {
        MAtom::F(x) => vec![MAtom::F(*x)],
        a => sym_msg(a.clone()),
    };
    match atoms {
        [a0, a1, ..] => Some((one(a0), one(a1))),
        _ => None,
    }
}

/// A symbol into the right inlet of a one-case symbol `sel` / `select` on the static schedule, which holds no symbol
/// case at run time.
pub(super) const PD_SEL1_SYM_IN1_REFUSAL: &str =
    "a list whose second atom is a symbol into a one-case symbol `select` (vanilla Pd's symbol inlet replaces the \
     case) is not modelled by the static loadbang schedule";

/// Pd's `list fromsymbol` (src/x_list.c `list_fromsymbol_symbol`) on `msg`: the bytes of the symbol's name as floats
/// (`(unsigned char) s_name[n]`, `strlen` of them: the empty symbol gives the empty list). The class has only a
/// symbol method, which a `symbol s` message and a list led by a symbol reach (`pd_defaultlist`: one symbol atom;
/// `obj_list`: the atoms after the first go to inlets the class does not have, the first to the symbol method,
/// src/m_class.c / src/m_obj.c). Anything else is Pd's "no method" error post: `Err`, the refusal.
pub(super) fn pd_list_fromsymbol(msg: &[MAtom]) -> Result<Vec<MAtom>, Diag> {
    let name = match msg {
        [MAtom::Sym(s)] if s == "symbol" => Some(String::new()),
        [MAtom::Sym(s), x, ..] if (s == "symbol" || s == "list") && is_sym(x) => {
            sym_of(x).map(str::to_string)
        }
        _ => None,
    };
    match name {
        Some(name) => Ok(name.bytes().map(|b| MAtom::F(b as f32)).collect()),
        None => Err(diag!(
            "a message other than a symbol, or a list led by one (vanilla Pd posts \"list fromsymbol: no method \
             for '{}'\"), is not modelled by the static loadbang schedule",
            pd_no_method_sel(msg)
        ).code(Code::NoMethod)),
    }
}

/// Pd's `list tosymbol` (src/x_list.c `list_tosymbol_list`) on `msg`: the symbol whose characters are the list's
/// atoms, each `(char) atom_getfloatarg(i, ...)` (a symbol atom reads 0), up to the first 0. The class has only a
/// list method, which a bang (the empty list: the empty symbol), a float and a `symbol` message reach too
/// (`pd_defaultbang` / `_float` / `_symbol`, src/m_class.c). Modelled are the characters `!` to `~` other than `,`
/// `;` `\` `$`, which Pd's `print` writes as they are (`atom_string`, src/m_atom.c, escapes those four and a space).
/// `Err`, the refusal: a message of another selector (Pd's "no method" post) and a code of another character (a
/// code outside a C `char` or a non-finite one has no defined conversion).
pub(super) fn pd_list_tosymbol(msg: &[MAtom]) -> Result<String, Diag> {
    let atoms: Vec<MAtom> = match msg {
        [] | [MAtom::Bang] => Vec::new(),
        [MAtom::Sym(s)] if matches!(s.as_str(), "bang" | "list" | "symbol" | "float") => Vec::new(),
        [MAtom::Sym(s), rest @ ..] if s == "list" => rest.to_vec(),
        [MAtom::Sym(s), a] if s == "symbol" || s == "float" => vec![a.clone()],
        [MAtom::F(_), ..] => msg.to_vec(),
        _ => {
            return Err(diag!(
                "a message of another selector than bang, float, symbol or list (vanilla Pd posts \"list \
                 tosymbol: no method for '{}'\") is not modelled by the static loadbang schedule",
                pd_no_method_sel(msg)
            ).code(Code::NoMethod))
        }
    };
    let mut s = String::new();
    for a in &atoms {
        let v = match a {
            MAtom::F(v) => *v,
            _ => 0.0,
        };
        let c = v.trunc();
        if c == 0.0 {
            break;
        }
        let ok = (33.0..=126.0).contains(&c) && !matches!(c as u8, b',' | b';' | b'\\' | b'$');
        if !ok {
            return Err(diag!(
                "a character code of {} (only the codes of the characters `!` to `~` other than `,` `;` `\\` `$` \
                 are modelled) is not modelled by the static loadbang schedule",
                v
            )
            .code(Code::StaticSchedule));
        }
        s.push(c as u8 as char);
    }
    Ok(s)
}

/// The message a pd-mode message box sends for its evaluated atoms `m`, as the simulation carries it. Pd's box
/// sends `list a b ...` with `outlet_list` of the atoms after the selector (`messresponder_list`, src/g_text.c),
/// which is the message a box of those atoms alone sends when they are two or more led by a float (`binbuf_eval`,
/// src/m_binbuf.c), so the `list` word goes. `list 4` keeps its word (a box `4` sends a float, another method), and
/// so does a list led by a symbol (without the word it would be the selector `foo`). A bare `list`, Pd's empty
/// list, keeps it too: the list objects' `__list` counts and splits it as Pd's empty list (a bang it takes as one
/// element), `print` writes it as `bang` ([`pd_print_msg`]) and `unpack` sends nothing ([`pd_list_atoms`]).
pub(super) fn pd_box_msg(m: Vec<MAtom>) -> Vec<MAtom> {
    match m.as_slice() {
        [MAtom::Sym(s), MAtom::F(_), _, ..] if s == "list" => m[1..].to_vec(),
        _ => m,
    }
}

/// In the pd modes, the message an inlet receives for a bare `symbol` (a `[symbol(` box, `[foo symbol(` through
/// `[route foo]`, `[list symbol(` through `[list trim]`) or a `symbol` whose first argument is a float (`[symbol 5(`,
/// `[symbol $1(` fed a float or a bang): Pd delivers the selector `symbol` as the symbol method with the empty
/// symbol unless its first argument is a symbol (`pd_typedmess`, src/m_class.c), so the receiver gets `symbol ""`:
/// `print` writes `symbol `, the list objects count one atom, `[symbol]` stores the empty symbol. `None`: unchanged
/// (hvcc mode, any other message).
pub(super) fn pd_empty_symbol(pd: bool, m: &[MAtom]) -> Option<Vec<MAtom>> {
    match m {
        [MAtom::Sym(s)] | [MAtom::Sym(s), MAtom::F(_), ..] if pd && s == "symbol" => {
            Some(vec![m[0].clone(), MAtom::Sym(String::new())])
        }
        _ => None,
    }
}

/// The atoms Pd's `print` writes for message `m` in the pd modes (`print_list`, src/x_interface.c): a list led by
/// a float with no selector (`list 4` prints `4`), a list of one symbol as `symbol s`, the empty list as `bang`;
/// any other message as it is.
pub(super) fn pd_print_msg(m: Vec<MAtom>) -> Vec<MAtom> {
    match m.as_slice() {
        [MAtom::Sym(s)] if s == "list" => vec![MAtom::Bang],
        [MAtom::Sym(s), MAtom::F(_), ..] if s == "list" => m[1..].to_vec(),
        [MAtom::Sym(s), a] if s == "list" && is_sym(a) => sym_msg(a.clone()),
        _ => m,
    }
}

/// The type of a pd-mode `unpack` slot, from its `__slice`'s third argument (the slot's creation word, which
/// `expand::pd_unpack_typed_tmpl` writes for a word that is not a float slot; none for a float slot): `true` for a
/// symbol slot (a word starting with `s`, `unpack_new` in src/x_connective.c), `false` for a float slot (any other
/// word too: Pd posts "bad type" at creation and makes it a float slot); `None` for a pointer slot (`p`), which the
/// simulation does not model.
pub(super) fn pd_unpack_slot(word: Option<&Arg>) -> Option<bool> {
    match word {
        Some(Arg::Sym(s)) if s.starts_with('s') => Some(true),
        Some(Arg::Sym(s)) if s.starts_with('p') => None,
        _ => Some(false),
    }
}

/// The message Pd's `unpack` outlet of slot type `sym` (a symbol slot when `true`) sends for atom `a` of the list
/// it splits (`unpack_list`, src/x_connective.c): `outlet_float` of a float into a float slot, `outlet_symbol` of
/// a symbol into a symbol slot (the simulation's `symbol s` message). `None` on a type mismatch, where Pd posts
/// "unpack: type mismatch" and that outlet sends nothing.
pub(super) fn pd_unpack_out(sym: bool, a: &MAtom) -> Option<Vec<MAtom>> {
    match a {
        MAtom::F(_) if !sym => Some(vec![a.clone()]),
        a if sym && is_sym(a) => Some(sym_msg(a.clone())),
        _ => None,
    }
}

/// The refusal of a message into `unpack` whose atom does not match its slot's type (or into a slot the
/// simulation does not model): Pd posts an error for it.
pub(super) const PD_UNPACK_TYPE_REFUSAL: &str =
    "a message into `unpack` with an atom of another type than its slot's (vanilla Pd posts \"unpack: type \
     mismatch\"), or into a pointer slot, is not modelled by the static loadbang schedule";

impl<'a> Sim<'a> {
    pub(super) fn node(&self, i: usize) -> Result<&'a Node, Diag> {
        self.patch
            .node(NodeId::from_untyped(i))
            .ok_or_else(|| diag!("control: edge endpoint node {} not found", i))
    }

    /// Does a refusal of this simulation take the pd modes' words?
    fn pd_words(&self) -> bool {
        self.patch.compat.rules().refusal_text() == RefusalText::PdMode
    }

    /// Is `node` the `__slice` of a case of a user `route` in the pd modes? Its outlet 0 is the case outlet, whose
    /// message every path of the `route` (the slice, or the symbol `route`'s own dispatch passing it by) sends on
    /// through [`pd_float_sel`].
    fn pd_route_case_slice(&self, node: usize) -> bool {
        self.patch.compat.rules().message_rules() == MessageRules::Pd
            && matches!(self.syn_origin.get(&node), Some((_, c)) if c == "route")
            && self
                .patch
                .node(NodeId::from_untyped(node))
                .is_some_and(|n| n.name == HV_SLICE)
    }

    pub(super) fn emit(
        &mut self,
        src: usize,
        outlet: OutletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A fan-out calls its receivers one after another in connection order,
        // each propagation running to completion first (depth-first).
        let dsts = match self.out.get(&(src, outlet)) {
            Some(v) => v.clone(),
            None => return Ok(()),
        };
        let cut;
        let msg = if outlet == OutletIdx::new(0) && self.pd_route_case_slice(src) {
            cut = pd_float_sel(self.node(src)?, msg.to_vec())?;
            &cut[..]
        } else {
            msg
        };
        if self.patch.compat.rules().route_rules() == RouteRules::Pd && self.in_lifted(src) {
            if msg.len() > 1 {
                self.lifted_list_refusal(src, &dsts, msg)?;
            } else if msg == [MAtom::Bang] && self.node(src)?.name == HV_LIST {
                self.lifted_empty_list_refusal(src, &dsts)?;
            }
        }
        let held = pd_empty_symbol(
            self.patch.compat.rules().message_rules() == MessageRules::Pd,
            msg,
        );
        let msg = held.as_deref().unwrap_or(msg);
        // A bang into the left inlet of a pd-mode box whose class has no bang method ([`PD_NO_BANG_CLASSES`]) is
        // Pd's post, once per box however many nodes of its expansion the connection feeds, and nothing is sent.
        let bang = matches!(msg.first(), Some(MAtom::Bang))
            && self.patch.compat.rules().message_rules() == MessageRules::Pd;
        let sel = match msg.first() {
            Some(MAtom::Stop) => Some("stop"),
            Some(MAtom::Sym(s)) => Some(s.as_str()),
            _ => None,
        }
        .filter(|_| self.patch.compat.rules().kernels() == Kernels::Pd);
        let mut posted: Vec<usize> = Vec::new();
        for (d, di) in dsts {
            if bang {
                if let Some((org, class)) = self.pd_no_bang_entry(src, d, di) {
                    if !posted.contains(&org) {
                        posted.push(org);
                        let n = self.node(d)?;
                        self.pd_bang_post(n, class, cur, ops)?;
                    }
                    continue;
                }
            }
            // A pd-mode `makenote`'s `stop` / `clear`: its pipe's `flush` / `clear`, once per box.
            let dn = self.node(d)?;
            let mk = super::msg::pd_makenote_method(
                &self.syn_origin,
                NodeId::from_untyped(src),
                NodeId::from_untyped(d),
                &dn.name,
                di,
                sel,
            );
            if let Some((org, m)) = mk {
                if !posted.contains(&org) {
                    posted.push(org);
                    let pipe = self.patch.nodes.iter().find(|x| {
                        x.name == "pipe"
                            && self
                                .syn_origin
                                .get(&x.index.untyped())
                                .is_some_and(|o| o.0 == org)
                    });
                    let pipe = pipe
                        .ok_or_else(|| cerr::<Diag>(dn, "makenote without its pipe (internal)"))?;
                    self.send(
                        pipe.index.untyped(),
                        InletIdx::new(0),
                        &[MAtom::Sym(m.to_string())],
                        cur,
                        ops,
                        depth + 1,
                    )?;
                }
                continue;
            }
            self.send(d, di, msg, cur, ops, depth + 1)?;
        }
        Ok(())
    }

    /// In the pd modes, a list out of a lifted value object's expansion `src` into a signal object of `dsts`: Pd's
    /// `obj_list` spreads it over the object's inlets (into `osc~`'s phase inlet, say), where the static schedule
    /// reads element 0 as hvcc does. A `sig~` is refused too: the pd modes put a `sig~` of their own in front of a
    /// message-fed signal inlet (`osc~`'s, a binop's), which stands for that object's inlet (`send` names the
    /// user's box after the synthetic one). A `symbol` message into an `osc~` / `phasor~` is no list: the class's or
    /// the inlet's post (`Sim::send_pd_entry`).
    fn lifted_list_refusal(
        &self,
        src: usize,
        dsts: &[(usize, InletIdx)],
        msg: &[MAtom],
    ) -> Result<(), Diag> {
        let sym = matches!(msg, [MAtom::Sym(s), _] if s == "symbol");
        for (d, _) in dsts {
            let dn = self.node(*d)?;
            if sym && dn.kind == NodeKind::Object && matches!(dn.name.as_str(), "osc~" | "phasor~")
            {
                continue;
            }
            if super::is_signal_obj(dn) {
                let class = self.syn_origin.get(&src).map_or("", |(_, c)| c.as_str());
                return Err(cerr::<Diag>(
                    self.node(src)?,
                    &format!(
                        "a list from `{}` into a signal object (Pd spreads it over the object's inlets) is not \
                         modelled by the static loadbang schedule",
                        class
                    ),
                )
                .code(Code::StaticSchedule));
            }
        }
        Ok(())
    }

    /// In the pd modes, an empty list (the `__list` node's lone bang) out of a lifted `list` into a signal object of
    /// `dsts`: Pd's `pd_emptylist` calls the object's bang method, which no signal object has (a console error).
    fn lifted_empty_list_refusal(
        &self,
        src: usize,
        dsts: &[(usize, InletIdx)],
    ) -> Result<(), Diag> {
        for (d, _) in dsts {
            if super::is_signal_obj(self.node(*d)?) {
                return Err(cerr::<Diag>(
                    self.node(src)?,
                    "an empty list from `list` into a signal object (Pd has no bang method there) is not modelled \
                     by the static loadbang schedule",
                )
                .code(Code::StaticSchedule));
            }
        }
        Ok(())
    }

    /// `cBinop_onMessage` / `cBinop_k_onMessage` (HvControlBinop.c):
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
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A scheduled dispatch folds one only where its plan fires every dispatch in Pd's order (`folds_at`).
        if !self.folds_at(cur) {
            return Err(cerr::<Diag>(
                n,
                "a control binop reached from a scheduled del bang is not supported (only the \
                 loadbang instant folds binops)",
            )
            .code(Code::StaticSchedule));
        }
        let node = n.index;
        let pd = self.patch.compat.rules().arith_rules() == ArithRules::PdArithmetic;
        let k0 = binop_arg_mode(n, op, pd)?;
        let k = *self.binop_k.entry(node.untyped()).or_insert(k0);
        // libpd / pdlang mode evaluates with Pd's x_arithmetic.c rule (`pd_binop`), on the
        // message as Pd's binop methods see it (`pd_binop_msg`).
        let op = pd_binop(op, pd);
        let norm;
        let msg: &[MAtom] = if pd {
            match pd_binop_msg(msg) {
                Some(m) => {
                    norm = m;
                    &norm
                }
                None => return Ok(()),
            }
        } else {
            msg
        };
        // Pd's `binop1_bang` (x_arithmetic.c) sends `f1 op f2`, f1 the last float
        // the left inlet got (0 at creation). hvcc ignores the bang.
        if pd && inlet == InletIdx::new(0) && matches!(msg.first(), Some(MAtom::Bang)) {
            let f1 = self
                .pd_binop_f1
                .get(&node.untyped())
                .copied()
                .unwrap_or(0.0);
            let (a, b) = if super::ops::pd_bang_swaps(op) {
                (k, f1)
            } else {
                (f1, k)
            };
            let r = binop_eval_raw(op, a, b).map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
            if r.is_nan() && !self.nan_only_compared(node.untyped()) {
                return Err(cerr::<Diag>(n, &binop_nan_text(op, f1, k)).code(Code::HvccUndefined));
            }
            return self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::F(r)],
                cur,
                ops,
                depth,
            );
        }
        let f0 = match msg.first() {
            Some(MAtom::F(v)) => *v,
            _ => return Ok(()), // msg_isFloat(m, 0) false: ignored
        };
        match inlet.index() {
            0 => {
                if pd {
                    self.pd_binop_f1.insert(node.untyped(), f0);
                }
                let second = match msg.get(1) {
                    Some(MAtom::F(v)) => Some(*v),
                    _ => None,
                };
                // In Pd every binop has its right inlet (`floatinlet_new(&x_f2)`), so a list's
                // element 1 is stored in f2 (`obj_list`) even with no connection; hvcc's constant-k form only uses it.
                let kk = if self.binop_stateful.contains(&node.untyped()) || pd {
                    if let Some(v) = second {
                        self.binop_k.insert(node.untyped(), v);
                    }
                    self.binop_k[&node.untyped()]
                } else {
                    second.unwrap_or(k)
                };
                let r = binop_eval_raw(op, f0, kk)
                    .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
                if r.is_nan() && !self.nan_only_compared(node.untyped()) {
                    return Err(
                        cerr::<Diag>(n, &binop_nan_text(op, f0, kk)).code(Code::HvccUndefined)
                    );
                }
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[MAtom::F(r)],
                    cur,
                    ops,
                    depth,
                )
            }
            1 => {
                self.binop_k.insert(node.untyped(), f0);
                Ok(())
            }
            _ => Err(
                cerr::<Diag>(n, &format!("a control binop has no inlet {}", inlet))
                    .code(Code::HvccPort),
            ),
        }
    }

    /// May a compile-time NaN result of control binop `node` be
    /// emitted? Only when its outlet has at least one receiver and EVERY receiver is
    /// a NaN-insensitive binop ([`binop_nan_insensitive`]: the six comparisons, `&&`,
    /// `||`; either inlet): each turns the NaN into exactly 0 or 1 as C does (quotes81
    /// K10-K13), so its sign / payload is never observed. Any other receiver (a
    /// `print`, a send, arithmetic, `min` / `max`) keeps the NaN refusal.
    fn nan_only_compared(&self, node: usize) -> bool {
        match self.out.get(&(node, OutletIdx::new(0))) {
            Some(dsts) if !dsts.is_empty() => dsts.iter().all(|(d, _)| {
                self.patch
                    .node(NodeId::from_untyped(*d))
                    .filter(|m| m.kind == NodeKind::Object)
                    .and_then(|m| binop_of(&m.name))
                    .map(binop_nan_insensitive)
                    .unwrap_or(false)
            }),
            _ => false,
        }
    }

    /// `cUnop_onMessage` (HvControlUnop.c:19-51): element 0 a float ->
    /// output `op(m[0])`; anything else is ignored. `exp` is `libs/pd/exp.pd`:
    /// first its `[min 87.3365]` (`cBinop_k_onMessage`: the k is a list's 2nd
    /// element if it is a float), then `__exp`; `wrap` is `libs/pd/wrap.pd`
    /// (`__cast_f` keeps element 0 only, then `x - floorf(x)`).
    #[allow(clippy::too_many_arguments)]
    fn unop(
        &mut self,
        n: &'a Node,
        op: UnOp,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        if !self.folds_at(cur) {
            return Err(cerr::<Diag>(
                n,
                "a control unop reached from a scheduled del bang is not supported (only the \
                 loadbang instant folds unops)",
            )
            .code(Code::StaticSchedule));
        }
        if inlet != InletIdx::new(0) {
            return Err(cerr::<Diag>(
                n,
                &format!("a control unop has one inlet in hvcc (no inlet {})", inlet),
            )
            .code(Code::HvccPort));
        }
        let f0 = match msg.first() {
            Some(MAtom::F(v)) => *v,
            _ => return Ok(()), // msg_isFloat(m, 0) false: ignored
        };
        // libpd / pdlang mode, Pd's `log` / `exp` (`pd_unop`; no clamp operand).
        let op = pd_unop(
            op,
            self.patch.compat.rules().arith_rules() == ArithRules::PdArithmetic,
        );
        let x = if op == UnOp::Exp {
            let kk = match msg.get(1) {
                Some(MAtom::F(v)) => *v,
                _ => exp_clamp(),
            };
            binop_eval(BinOp::Min, f0, kk).map_err(|e| super::coded_as(cerr(n, e.text()), &e))?
        } else {
            f0
        };
        let r = unop_eval(op, x).map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        self.emit(
            n.index.untyped(),
            OutletIdx::new(0),
            &[MAtom::F(r)],
            cur,
            ops,
            depth,
        )
    }

    /// A bare-number object = hvcc's `__var` (HvControlVar.c:35-80):
    /// inlet 0 bang -> output the stored float; a float (element 0) -> store it
    /// and send the WHOLE message on; inlet 1 float -> store. A symbol would be
    /// stored as a hash (not modelled: refused); anything else is ignored.
    #[allow(clippy::too_many_arguments)]
    fn float_var(
        &mut self,
        n: &'a Node,
        init: f32,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        if !self.folds_at(cur) {
            return Err(cerr::<Diag>(
                n,
                "a number object reached from a scheduled del bang is not supported (only the \
                 loadbang instant folds its stored value)",
            )
            .code(Code::StaticSchedule));
        }
        // pd2hv makes `__var` with ONE arg float(class) and DROPS the
        // box's other args (`[3 4]`, `[\$1 junk]` -> `__var 3`), so they are ignored here too.
        if inlet > InletIdx::new(1) {
            return Err(
                cerr::<Diag>(n, &format!("a number object has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let node = n.index;
        let cur_v = *self.var_val.entry(node.untyped()).or_insert(init);
        match msg.first() {
            Some(MAtom::Bang) if inlet == InletIdx::new(0) => self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::F(cur_v)],
                cur,
                ops,
                depth,
            ),
            Some(MAtom::F(v)) => {
                self.var_val.insert(node.untyped(), *v);
                if inlet == InletIdx::new(0) {
                    self.emit(node.untyped(), OutletIdx::new(0), msg, cur, ops, depth)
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

    /// Deliver `msg` to (`node`, `inlet`). A diagnostic raised BY a
    /// synthetic node of the value-object expansion names the user's object it
    /// came from.
    fn send(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sim = self as *const Self as usize;
        SEND_PATH.with(|p| p.borrow_mut().push((sim, node)));
        let entry = SendPathEntry;
        let r = self.send_inner(node, inlet, msg, cur, ops, depth);
        drop(entry);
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
                if e.text().starts_with(&own) {
                    Err(super::boxed_as(
                        super::coded_as(
                            diag!("{}", e)
                                .id_of(&e)
                                .inside_of(NodeId::from_untyped(org), &on),
                            &e,
                        ),
                        &e,
                    ))
                } else {
                    Err(e)
                }
            }
            (r, _) => r,
        }
    }

    /// Is `node` a synthetic node of a lifted value object's expansion?
    fn in_lifted(&self, node: usize) -> bool {
        self.syn_origin
            .get(&node)
            .is_some_and(|(org, _)| self.lifted.contains(org))
    }

    /// Does the instant `cur` fold value computation (a control binop / unop, a value / routing / conversion object,
    /// a `list` object, a `,` message box)? The loadbang instant always does. A scheduled dispatch (a `del` bang, a
    /// modelled `line`'s grain tick) does on the build that models the lifted classes in the pd modes
    /// ([`Self::line_static`]): its plan fires every dispatch at compile time in Pd's order (`bmc_dispatches`), so
    /// the state each object stores (an `f`'s value, a binop's operands, `pack`'s slots, `change`'s last value)
    /// carries from the loadbang instant through the dispatches as Pd's does, and what a dispatch sends into the
    /// signal graph or a `print` is a constant of that dispatch. hvcc mode and every other build refuse there.
    pub(super) fn folds_at(&self, cur: Option<usize>) -> bool {
        cur.is_none() || self.line_static
    }

    /// The refusal of a message into synthetic node `node` (its inlet `inlet`) of a lifted value object that the
    /// static schedule does not model, by the user's class: what is refused is where Pd and hvcc differ or where Pd
    /// has no method (a console error), and no row measures it.
    /// - `f` / `float` / `i` / `int`: a bang or one float (Pd reads a list's first atom, hvcc the whole message).
    /// - `sel` / `select` / `moses`: one float (Pd has no bang, list or symbol method for a float case); in the pd
    ///   modes a `sel` / `select` also a `symbol` message (Pd's `sel1_symbol` / `sel2_symbol`, the switchcase's
    ///   compare).
    /// - `spigot`: a bang or one float, and one float into its right inlet (Pd's float inlet).
    /// - `route`: a bang or floats (Pd and hvcc match the first atom and send the rest; a symbol takes Pd's
    ///   `outlet_anything`); in the pd modes any message, matched as Pd's `route` does ([`Sim::pd_route_static`] for a
    ///   symbol case).
    /// - `mtof` / `ftom` / `dbtopow` / `dbtorms` / `powtodb` / `rmstodb`: one float (Pd's only method).
    /// - `clip` / `swap`: a bang or one float, and one float into a right inlet (Pd's float inlets; Pd spreads a
    ///   list over `clip`'s inlets, hvcc does not).
    /// - `change`: a bang or one float (a `set` message box is refused before: the static schedule's message boxes
    ///   hold no symbol that reaches a signal object).
    /// - `unpack`: one float or a list of floats (Pd's `unpack_list`, outlets right to left, a list longer than
    ///   the outlets truncated); in the pd modes any message, its atoms as Pd's list method sees them, each checked
    ///   against its slot's type by the `__slice` (a bang, Pd's empty list, outputs nothing; hvcc's `__slice`
    ///   passes the bang on, so hvcc mode refuses it).
    /// - `pack`: a bang, one float or a list of floats into its left inlet (Pd's `obj_list` spreads a list over
    ///   the inlets, hvcc's `__pack` stores the same elements), and one float into a right inlet (Pd's float
    ///   inlets); in the pd modes any message, which Pd's `pack` takes or posts for ([`Sim::pd_pack`]).
    /// - `list` (append, prepend, split, trim, length): a bang (Pd's empty list), floats, or a `list` selector and
    ///   floats into its left inlet, and the same into `append` / `prepend`'s right inlet; one float into `split`'s
    ///   right inlet (Pd's float inlet). In hvcc mode a symbol, which takes Pd's `_anything` methods, is refused; the
    ///   pd modes take a message holding one into every type (the `simsym` and `absarg` rows: hvcc's `__list`
    ///   combines, trims, splits and counts it as Pd's does, a split at a point of at least 0). In hvcc
    ///   mode a bang into `split` / `length` is refused too: hvcc's `__list` passes it by outlet 2 / counts it as 1,
    ///   where Pd's empty list splits at 0 / counts 0.
    fn lifted_input_refusal(&self, node: usize, inlet: InletIdx, msg: &[MAtom]) -> Option<Diag> {
        let (org, class) = self.syn_origin.get(&node)?;
        if !self.lifted.contains(org) {
            return None;
        }
        // Pd's `list fromsymbol` / `list tosymbol` refuse what they do not model themselves (`Sim::prim`).
        if self
            .node(node)
            .is_ok_and(|x| x.name == PD_LIST_FROMSYM || x.name == PD_LIST_TOSYM)
        {
            return None;
        }
        let float = matches!(msg, [MAtom::F(_)]);
        let bang = matches!(msg, [MAtom::Bang]);
        let floats = !msg.is_empty() && msg.iter().all(|a| matches!(a, MAtom::F(_)));
        let ty = |t: &str| {
            class == "list"
                && self
                    .node(node)
                    .is_ok_and(|x| matches!(x.args.first(), Some(Arg::Sym(s)) if s == t))
        };
        let split = ty("split");
        let pd = self.patch.compat.rules().route_rules() == RouteRules::Pd;
        let what = match class.as_str() {
            "list" if inlet >= InletIdx::new(1) && split && !float => "a bang, a list or a symbol into the right inlet of",
            "list" if inlet == InletIdx::new(0) && bang && self.patch.compat.rules().route_rules() == RouteRules::Hvcc && (split || ty("length")) => {
                "a bang (Pd's empty list; hvcc's `__list` counts or splits it as one element) into"
            }
            "list" if pd_list_floats(msg).is_none() && !pd => {
                "a symbol, or a list holding one, into"
            }
            "unpack" if !(floats || pd) => {
                "a bang or a symbol, or a list holding one, into"
            }
            "pack" if !pd && inlet >= InletIdx::new(1) && !float => {
                "a bang, a list or a symbol into a right inlet of"
            }
            "pack" if !(pd || floats || bang) => "a symbol, or a list holding one, into",
            // A bang into a pd-mode `sel`'s left inlet, and a message whose selector `select` has no method for
            // (`-mode 4`), are Pd's posts (the `__switchcase` arm of `Sim::prim`).
            "sel" | "select"
                if !(float
                    || (pd && matches!(msg, [MAtom::Sym(s), MAtom::Sym(_)] if s == "symbol"))
                    || (pd
                        && (bang || pd_sel_nomethod_sel(msg).is_some())
                        && self.node(node).is_ok_and(|x| x.name.starts_with(HV_SWITCH)))) =>
            {
                "a bang, a list or a symbol into"
            }
            "moses" if !float => "a bang, a list or a symbol into",
            "spigot" if inlet == InletIdx::new(1) && !float && self.node(node).is_ok_and(|x| x.name == HV_IF) => {
                "a bang, a list or a symbol into the right inlet of"
            }
            "spigot" if !(float || bang) => "a list or a symbol into",
            "route"
                if !(pd
                    || bang
                    || (!msg.is_empty() && msg.iter().all(|a| matches!(a, MAtom::F(_))))) =>
            {
                "a symbol, or a list holding one, into"
            }
            "mtof" | "ftom" | "dbtopow" | "dbtorms" | "powtodb" | "rmstodb" if !float => {
                "a bang, a list or a symbol into"
            }
            "clip" | "swap" if inlet >= InletIdx::new(1) && !float => "a bang, a list or a symbol into a right inlet of",
            "clip" | "swap" | "change" if !(float || bang) => "a list or a symbol into",
            "f" | "float" | "i" | "int" if !(float || bang) => {
                return Some(
                    Diag::from(
                        "a list or a symbol into `f` / `float` / `i` / `int` is not modelled by the static \
                         loadbang schedule",
                    )
                    .code(Code::SymbolValue),
                )
            }
            _ => return None,
        };
        let d = diag!(
            "{} `{}` is not modelled by the static loadbang schedule",
            what,
            class
        );
        // A symbol named alone before the class is a symbol-value refusal; a symbol or a list holding one, a
        // bang and an inlet past the left one are static-schedule ones.
        Some(if what.ends_with("a symbol into") {
            d.code(Code::SymbolValue)
        } else {
            d.code(Code::StaticSchedule)
        })
    }

    /// The Pd class (`float` or `int`) of a lifted pd-mode `f` / `float` / `i` / `int` whose left inlet's
    /// `__var` (synthetic node `node`) gets a message whose selector is a symbol other than `list`, `float`,
    /// `symbol` and `send` (a `route` reject outlet's `gain 0.5`): Pd's float and int classes have no method for
    /// it, so `pd_defaultanything` (src/m_class.c) posts "<class>: no method for '<sel>'" and nothing is stored or
    /// sent. `None` for every other message, which [`Sim::lifted_input_refusal`] judges.
    fn pd_float_nomethod_class(
        &self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
    ) -> Option<&'static str> {
        if self.patch.compat.rules().message_rules() == MessageRules::Hvcc
            || inlet != InletIdx::new(0)
        {
            return None;
        }
        let (_, c) = self.syn_origin.get(&node)?;
        let class = match c.as_str() {
            "f" | "float" => "float",
            "i" | "int" => "int",
            _ => return None,
        };
        if self.node(node).ok()?.name != HV_VAR {
            return None;
        }
        match msg.first() {
            Some(MAtom::Sym(s)) if !matches!(s.as_str(), "list" | "float" | "symbol" | "send") => {
                Some(class)
            }
            _ => None,
        }
    }

    /// Is synthetic node `node` part of a one-case `sel` / `select` / `route` with a float case (Pd's `floatinlet_new`
    /// right inlet)? A lifted box's right inlet is checked by [`Sim::pd_set_case`] whatever its cases.
    fn pd_float_case1(&self, node: usize) -> bool {
        let Some((org, class)) = self.syn_origin.get(&node) else {
            return false;
        };
        matches!(class.as_str(), "sel" | "select" | "route")
            && self.syn_origin.iter().any(|(i, (o, _))| {
                o == org
                    && self.node(*i).is_ok_and(|x| {
                        x.name.starts_with(HV_SWITCH) && matches!(x.args.as_slice(), [Arg::Num(_)])
                    })
            })
    }

    /// Pd's right inlet of a one-case `sel` / `select` / `route` (`floatinlet_new` on its case, x_connective.c
    /// `select_new` / `route_new`) in the pd modes: a float replaces the case its `__switchcase` matches (kept in
    /// `var_val` under the switchcase's node; the switchcase then compares with Pd's `==`). hvcc's has no effect (its
    /// template's `__unused_inlet`). Called for a lifted box and for a one-case float box ([`Sim::pd_float_case1`]).
    fn pd_set_case(&mut self, n: &Node, node: usize, msg: &[MAtom]) -> Result<(), Diag> {
        let (org, class) = match self.syn_origin.get(&node) {
            Some(o) => o.clone(),
            None => return Ok(()),
        };
        let sw = self
            .syn_origin
            .iter()
            .filter(|(i, (o, _))| *o == org && **i != node)
            .map(|(i, _)| *i)
            .find(|i| self.node(*i).is_ok_and(|x| x.name.starts_with(HV_SWITCH)));
        let sw = match sw {
            Some(sw) => sw,
            None => return Ok(()),
        };
        if self.node(sw)?.args.len() != 1 {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`{}` with several cases has no right inlet in Pd: a message into it is not modelled by the \
                     static loadbang schedule",
                    class
                ),
            )
            .code(Code::StaticSchedule));
        }
        match msg {
            [MAtom::F(x)] => {
                self.var_val.insert(sw, *x);
                Ok(())
            }
            _ => Err(cerr::<Diag>(
                n,
                &format!(
                    "a bang, a list or a symbol into the right inlet of `{}` is not modelled by the static \
                     loadbang schedule",
                    class
                ),
            )
            .code(Code::StaticSchedule)),
        }
    }

    /// Atom 1 of a list `obj_list` spreads over a pd-mode one-case `sel` / `select` (its `__switchcase` `n`, node
    /// `node`), `a1` as that atom's message ([`pd_sel1_list`]), into the box's right inlet: `select_new`'s
    /// `floatinlet_new` for a float case, `symbolinlet_new` for a symbol case (src/x_connective.c at f009fd8d). A
    /// float into the float inlet replaces the case (`var_val`, as [`Sim::pd_set_case`]); an atom of the other type
    /// is the inlet's `inlet_wrong` post (src/m_obj.c) and keeps the case.
    fn pd_sel1_in1(
        &mut self,
        n: &Node,
        node: usize,
        a1: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let float_case = matches!(n.args.first(), Some(Arg::Num(_)));
        let got = match (a1, float_case) {
            ([MAtom::F(x)], true) => {
                self.var_val.insert(node, *x);
                return Ok(());
            }
            ([MAtom::F(_)], false) => "float",
            (_, true) => "symbol",
            (_, false) => {
                return Err(cerr::<Diag>(n, PD_SEL1_SYM_IN1_REFUSAL).code(Code::StaticSchedule))
            }
        };
        let expected = if float_case { "float" } else { "symbol" };
        let words: Vec<String> = format!("inlet: expected '{}' but got '{}'", expected, got)
            .split(' ')
            .map(str::to_string)
            .collect();
        let refusal = diag!(
            "a list into a one-case `select` from a scheduled del bang (vanilla Pd posts \"{}\" at that time) is \
             not modelled by the static schedule",
            words.join(" ")
        );
        self.pd_error_post(n, words, refusal, cur, ops)
    }

    /// Pd's `route` with a symbol first argument (its `__switchcase ... route`, node `node`) on `msg` in the pd
    /// modes ([`super::prims::pd_route_types`]): a case's output leaves by its `__slice`'s outlet (the message is
    /// already what Pd's outlet sends, so the slice's selector drop is passed by), the reject outlet's by the
    /// switchcase's own.
    fn pd_route_static(
        &mut self,
        n: &'a Node,
        node: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::prims::{pd_route_types, PdRoute};
        let k = n.args.len();
        match pd_route_types(&n.args, msg).map_err(|e| super::prims::pd_route_refusal(n, e))? {
            PdRoute::Nothing => Ok(()),
            PdRoute::RunTimeSel => Err(cerr(
                n,
                "a run-time selector on the static schedule (internal)",
            )),
            PdRoute::Out(i, m) if i == k => self.emit(node, OutletIdx::new(k), &m, cur, ops, depth),
            PdRoute::Out(i, m) => {
                let dsts = self
                    .out
                    .get(&(node, OutletIdx::new(i)))
                    .cloned()
                    .unwrap_or_default();
                for (d, _) in dsts {
                    if self.node(d)?.name != HV_SLICE {
                        return Err(cerr(
                            n,
                            "a `route` case outlet without its `__slice` (internal)",
                        ));
                    }
                    self.emit(d, OutletIdx::new(0), &m, cur, ops, depth + 1)?;
                }
                Ok(())
            }
        }
    }

    /// Is every control successor of `node` print-only (symbol-safe)?
    fn successors_print_only(&self, node: usize) -> bool {
        let d = ctl_succ(self.patch, &self.out, &self.send_name, &self.bus, node);
        d.iter().all(|x| self.print_only.contains(x))
    }

    /// `cList_onMessage` (HvControlList.c:391-510), op for op, at the
    /// loadbang instant. `o->list` starts as a lone bang (`cList_init`).
    #[allow(clippy::too_many_arguments)]
    fn list_msg(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let ty = match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            _ => return Err(cerr(n, "`__list` without a type")),
        };
        if msg.is_empty() {
            return Ok(());
        }
        // Pd's list objects copy the stored list into the outgoing message before they send it (src/x_list.c
        // `list_append_list`, `list_store_list`, ...), so in the pd modes a message back into the object while its
        // output propagates is an ordinary one; the simulation's outgoing message is a copy as well.
        if self.list_active.contains(&node.untyped())
            && self.patch.compat.rules().message_rules() == MessageRules::Hvcc
        {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`list {}` receives a message while its own output is still being \
                     propagated (a feedback path): hvcc's outgoing message may point into the \
                     stored list it is about to replace (use-after-free), so it is not supported",
                    ty
                ),
            )
            .code(Code::MessageLoop));
        }
        let st = self
            .lists
            .entry(node.untyped())
            .or_insert_with(|| list_initial(&n.args))
            .clone();
        let e = |w: Diag| super::coded_as(cerr(n, &format!("`list {}`: {}", ty, w)), &w);
        // In the pd modes, a lifted `list` (or one with creation arguments, which hvcc's template drops) takes Pd's
        // `list split` / `list length` methods on a message of floats, where hvcc's differ: a bang is Pd's empty
        // list, and a negative split point is Pd's 0 (on a message holding a symbol too, which hvcc's split takes as
        // Pd's does at a point of at least 0). Every `list length` and `list split` takes Pd's methods there, with
        // no creation argument too: hvcc's length counts a bang as one atom where Pd's `list_length_list` counts
        // none, and hvcc's split passes a bang to outlet 2 where Pd's splits the empty list at its point 0 (outlet 1,
        // then outlet 0). On a message holding a symbol hvcc's length and split agree with Pd's.
        let pd_list = self.patch.compat.rules().message_rules() == MessageRules::Pd
            && (self.in_lifted(node.untyped())
                || n.args.len() > 1
                || ty == "length"
                || ty == "split");
        let pd_atoms = if pd_list { pd_list_floats(msg) } else { None };
        match inlet.index() {
            // x_list.c `list_split_list`: `n = (int) x_f`, at least 0; a list of at least `n` atoms leaves its tail
            // by outlet 1, then its head by outlet 0; a shorter one leaves whole by outlet 2. The point is read as hvcc's
            // split reads it: no point yet is 0, and a point whose `(int)` C leaves undefined (NaN, outside the int
            // range) or a symbol (Pd's float inlet rejects it with an error post) keeps its refusal.
            0 if ty == "split" && pd_atoms.is_some() => {
                let a = pd_atoms.unwrap_or_default();
                let k = list_int_at(&st, 0, "the split point").map_err(e)?.max(0) as usize;
                if a.len() >= k {
                    self.lemit(
                        node.untyped(),
                        OutletIdx::new(1),
                        &pd_list_out(&a[k..]),
                        cur,
                        ops,
                        depth,
                    )?;
                    self.lemit(
                        node.untyped(),
                        OutletIdx::new(0),
                        &pd_list_out(&a[..k]),
                        cur,
                        ops,
                        depth,
                    )
                } else {
                    self.lemit(
                        node.untyped(),
                        OutletIdx::new(2),
                        &pd_list_out(&a),
                        cur,
                        ops,
                        depth,
                    )
                }
            }
            // x_list.c `list_length_list`: the atom count (a bang: 0).
            0 if ty == "length" && pd_atoms.is_some() => {
                let c = pd_atoms.map_or(0, |a| a.len());
                self.lemit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[MAtom::F(c as f32)],
                    cur,
                    ops,
                    depth,
                )
            }
            0 => match ty.as_str() {
                // cList_onAppend: untrim(combine(trim(m), o->list)) -> outlet 0.
                "append" => {
                    let out = list_untrim(&list_combine(&list_trim(msg), &st));
                    self.lemit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)
                }
                // cList_onPrepend: untrim(combine(o->list, trim(m))) -> outlet 0.
                "prepend" => {
                    let out = list_untrim(&list_combine(&st, &list_trim(msg)));
                    self.lemit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)
                }
                "split" => {
                    // A message whose element 0 is a bang -> outlet 2 unchanged.
                    if msg[0] == MAtom::Bang {
                        return self.lemit(node.untyped(), OutletIdx::new(2), msg, cur, ops, depth);
                    }
                    // cList_onSplit (:189-214).
                    let m1 = list_trim(msg);
                    let ne = m1.len() as i64;
                    let mut split = list_int_at(&st, 0, "the split point").map_err(e)? as i64;
                    if pd_list {
                        split = split.max(0);
                    }
                    if split > ne {
                        if ne == 1 && sym_of(&m1[0]).is_some() {
                            let w = vec![MAtom::Sym("symbol".to_string()), m1[0].clone()];
                            self.lemit(node.untyped(), OutletIdx::new(2), &w, cur, ops, depth)
                        } else {
                            self.lemit(node.untyped(), OutletIdx::new(2), &m1, cur, ops, depth)
                        }
                    } else if split >= 0 {
                        let n1 = list_slice(&m1, 0, split);
                        let n2 = list_slice(&m1, split, ne);
                        self.lemit(node.untyped(), OutletIdx::new(1), &n2, cur, ops, depth)?;
                        self.lemit(node.untyped(), OutletIdx::new(0), &n1, cur, ops, depth)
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
                    self.lemit(
                        node.untyped(),
                        OutletIdx::new(0),
                        &[MAtom::F(ne as f32)],
                        cur,
                        ops,
                        depth,
                    )
                }
                "trim" => {
                    let mut out = list_trim(msg);
                    if self.patch.compat.rules().message_rules() == MessageRules::Pd {
                        out = pd_float_sel(n, out)?;
                    }
                    self.lemit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)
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
                        self.lists.insert(node.untyped(), v);
                        self.list_deep.insert(node.untyped(), deep);
                    }
                    // Pd's split point is a float inlet (`floatinlet_new`, src/x_list.c): a float, or a list of
                    // one float, sets it; anything else is `inlet_wrong`'s post (src/m_obj.c) and keeps it.
                    "split" if self.patch.compat.rules().class_model() == ClassModel::Pd => {
                        let f = match msg {
                            [MAtom::F(v)] => Ok(*v),
                            [MAtom::Sym(s), MAtom::F(v)] if s == "list" || s == "float" => Ok(*v),
                            [MAtom::Sym(s)] if s == "float" => Ok(0.0),
                            [MAtom::Bang] => Err("bang".to_string()),
                            [MAtom::F(_), ..] => Err("list".to_string()),
                            [a, ..] => Err(sym_of(a).unwrap_or("list").to_string()),
                            [] => Err("bang".to_string()),
                        };
                        match f {
                            Ok(v) => {
                                self.lists.insert(node.untyped(), vec![MAtom::F(v)]);
                            }
                            Err(sel) => {
                                let words: Vec<String> =
                                    format!("inlet: expected 'float' but got '{}'", sel)
                                        .split(' ')
                                        .map(str::to_string)
                                        .collect();
                                let refusal = diag!(
                                    "a `{}` message into `list split`'s right inlet from a scheduled del bang \
                                     (vanilla Pd posts \"{}\" at that time) is not modelled by the static schedule",
                                    sel,
                                    words.join(" ")
                                );
                                self.pd_error_post(n, words, refusal, cur, ops)?;
                            }
                        }
                    }
                    "split" => {
                        let mut v = st;
                        v[0] = msg[0].clone();
                        self.lists.insert(node.untyped(), v);
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`__list` has no inlet {}", inlet))
                    .code(Code::HvccPort))
            }
        }
    }

    /// `emit` from a `__list`, marking it active (its message may point
    /// into its stored list) for the whole propagation.
    fn lemit(
        &mut self,
        node: usize,
        outlet: OutletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.list_active.insert(node);
        let r = self.emit(node, outlet, msg, cur, ops, depth);
        self.list_active.remove(&node);
        r
    }

    /// `list store` inlet 0 (HvControlList.c:409-474 + the store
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
    ) -> Result<(), Diag> {
        let node = n.index;
        let e = |w: Diag| super::coded_as(cerr(n, &format!("`list {}`: {}", ty, w)), &w).id_of(&w);
        // A bang (element 0) -> untrim(o->list) on outlet 0.
        if msg[0] == MAtom::Bang {
            let out = list_untrim(&st);
            return self.lemit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth);
        }
        let m1 = list_trim(msg);
        let ne = m1.len();
        let list_len = st.len() as i64;
        let cmd = m1.first().and_then(sym_of).map(|s| s.to_string());
        // A hash atom (HV_SYMHASH) is lowered only as a `send` name (element 1).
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
                return Err(hash_refusal(sn, self.pd_words()));
            }
        }
        if self.patch.compat.rules().message_rules() == MessageRules::Pd {
            return self.pd_list_store(n, msg, st, cur, ops, depth);
        }
        let deep = self
            .list_deep
            .get(&node.untyped())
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
            e(diag!(
                "`{}` rebuilds the stored list while it keeps a symbol copied in by the right \
                 inlet: hvcc frees the old buffer that symbol's string lives in (use-after-free; \
                 measured: emcc hvcc prints garbage), so it is not supported",
                what
            )
            .code(Code::HvccUndefined))
        };
        let fed = self.list_fed.contains(&(node.untyped(), InletIdx::new(0)));
        let ptr_store = |what: &str, payload: &[MAtom]| -> Result<(), Diag> {
            if fed && payload.iter().any(|a| sym_of(a).is_some()) {
                Err(e(diag!(
                    "`{}` stores a symbol that may come from another list object's buffer \
                     (hvcc copies only the pointer; that buffer can be freed later), so it is not \
                     supported",
                    what
                )
                .code(Code::HvccUndefined)))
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
                self.lemit(node.untyped(), OutletIdx::new(o), &out, cur, ops, depth)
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
                    return Err(e(diag!(
                        "`set` at index {}: hvcc writes before the start of the stored list \
                         (undefined), so it is not supported",
                        index
                    )
                    .code(Code::HvccUndefined)));
                }
                ptr_store("set", &m1[2.min(ne)..])?;
                let mut v = st;
                let mut d = deep.clone();
                for i in 0..count.max(0) {
                    v[(index + i) as usize] = m1[(2 + i) as usize].clone();
                    d[(index + i) as usize] = false;
                }
                self.lists.insert(node.untyped(), v);
                self.list_deep.insert(node.untyped(), d);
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
                self.lists.insert(node.untyped(), v);
                self.list_deep.remove(&node.untyped());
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
                self.lists.insert(node.untyped(), v);
                self.list_deep.remove(&node.untyped());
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
                self.lists.insert(node.untyped(), v);
                self.list_deep.remove(&node.untyped());
                Ok(())
            }
            Some("send") if self.tq.is_none() => Err(e(
                Diag::from(LS_SEND_STATIC_REFUSAL).id("LS_SEND_STATIC_REFUSAL")
            )),
            // Timed path: cList_store_send (HvControlList.c:376-386): element 1 a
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
                    _ => {
                        return Err(e(Diag::from(LS_SEND_NAME_REFUSAL)
                            .code(Code::SymbolValue)
                            .id("LS_SEND_NAME_REFUSAL")))
                    }
                };
                self.list_store_send_timed(&name, &list_untrim(&st))
            }
            // No command matched / not a symbol: untrim(combine(m1, o->list)).
            _ => {
                let out = list_untrim(&list_combine(&m1, &st));
                self.lemit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)
            }
        }
    }

    /// An hvcc-mode `list store` `send` of the stored list `out` to the receives of `name` on the timed path: each
    /// receive must feed only `print` inlets, and each print is an event deferred to the start of the next process()
    /// call. The pd modes deliver at once instead ([`Self::pd_list_store_send`]).
    fn list_store_send_timed(&mut self, name: &str, out: &[MAtom]) -> Result<(), Diag> {
        let now = self.tq().now.clone();
        let deferred = !(PD_LS_SEND_SYNC && self.patch.compat.rules().clock().is_pd());
        self.tq().ls_sent.insert(name.to_string());
        let rs = self.bus.get(name).cloned().unwrap_or_default();
        for r in rs {
            let rn = self.node(r)?;
            for (d, di) in self
                .out
                .get(&(r, OutletIdx::new(0)))
                .cloned()
                .unwrap_or_default()
            {
                let dn = self.node(d)?;
                if !(dn.kind == NodeKind::Object && dn.name == "print" && di == InletIdx::new(0)) {
                    return Err(cerr::<Diag>(rn, LS_SEND_RECV_REFUSAL)
                        .code(Code::SendReceive)
                        .id("LS_SEND_RECV_REFUSAL"));
                }
                let label = print_label(dn)?;
                let npd = self.tq().now_pd;
                self.tq().events.push(RawEv {
                    ts: now.clone(),
                    pd: npd,
                    label,
                    atoms: out.iter().cloned().map(RawAtom::C).collect(),
                    deferred,
                    act: TAct::Print,
                });
            }
        }
        Ok(())
    }

    /// `list store` inlet 0 in the pd modes: Pd's methods (src/x_list.c `list_store_*`, `list_store_setup`) on the
    /// stored atoms (`st`, a lone bang when empty). A bang, a float, a `symbol` and a list are the list method: the
    /// message's atoms then the stored ones out of outlet 0. `get` / `delete` take a float and an optional float,
    /// `send` a symbol, and a message whose arguments do not fit is Pd's `badarg` post; `set` / `insert` / `delete`
    /// at an index out of range post Pd's error, and a selector of no method its `no method` post. Pd copies the
    /// atoms in and out, so no buffer outlives its message. `send` is Pd's synchronous `pd_list` to the receives
    /// bound to the name, in the order a `send` object's message reaches them, on the static schedule and the timed
    /// path alike ([`Self::pd_list_store_send`]).
    #[allow(clippy::too_many_arguments)]
    fn pd_list_store(
        &mut self,
        n: &'a Node,
        msg: &[MAtom],
        st: Vec<MAtom>,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        const CLASS: &str = "list store";
        let node = n.index;
        let mut stored: Vec<MAtom> = if st == [MAtom::Bang] { Vec::new() } else { st };
        let len = stored.len() as i64;
        let (sel, args): (Option<&str>, &[MAtom]) = match msg {
            [MAtom::Sym(s), rest @ ..]
                if !matches!(s.as_str(), "list" | "symbol" | "float" | "bang") =>
            {
                (Some(s.as_str()), rest)
            }
            [MAtom::Stop, rest @ ..] => (Some("stop"), rest),
            _ => (None, msg),
        };
        // `(int)` of a method's float argument (`atom_getfloat`: a symbol reads 0).
        let int_of = |a: Option<&MAtom>, what: &str| -> Result<i64, Diag> {
            let f = match a {
                Some(MAtom::F(v)) => *v,
                _ => 0.0,
            };
            c_int(f).map(i64::from).ok_or_else(|| {
                cerr::<Diag>(
                    n,
                    &format!(
                        "`list store`: {}: `(int) {}` is undefined in C, so it is not supported",
                        what, f
                    ),
                )
                .code(Code::HvccUndefined)
            })
        };
        // `A_FLOAT, A_DEFFLOAT` (src/m_class.c `pd_typedmess`): a float, then an optional float; `None`: badarg.
        fn two_floats(args: &[MAtom]) -> Option<(Option<&MAtom>, Option<&MAtom>)> {
            match args {
                [a @ MAtom::F(_)] => Some((Some(a), None)),
                [a @ MAtom::F(_), b @ MAtom::F(_), ..] => Some((Some(a), Some(b))),
                _ => None,
            }
        }
        let badarg = |sel: &str| -> Vec<String> {
            super::msg::pd_badarg_words(CLASS, sel)
                .join(" ")
                .split(' ')
                .map(str::to_string)
                .collect()
        };
        let post = |s: &mut Self, words: Vec<String>, ops: &mut Vec<CtlOp>| -> Result<(), Diag> {
            let refusal = diag!(
                "a message into `list store` from a scheduled del bang that vanilla Pd answers with \"{}\" is not \
                 modelled by the static schedule",
                words.join(" ")
            )
            .code(Code::StaticSchedule);
            s.pd_error_post(n, words, refusal, cur, ops)
        };
        let range = |method: &str, index: i64| -> Vec<String> {
            format!("list_store_{}: index {} out of range", method, index)
                .split(' ')
                .map(str::to_string)
                .collect()
        };
        let keep = |s: &mut Self, v: &[MAtom]| {
            s.lists.insert(node.untyped(), pd_list_out(v));
        };
        match sel {
            // `list_store_list`: the message's atoms, then the stored ones.
            None => {
                let mut out = pd_list_atoms(msg);
                out.extend(stored);
                self.lemit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &list_untrim(&pd_list_out(&out)),
                    cur,
                    ops,
                    depth,
                )
            }
            Some("get") => {
                let Some((a, b)) = two_floats(args) else {
                    return post(self, badarg("get"), ops);
                };
                let onset = int_of(a, "the `get` index")?;
                let mut outc = int_of(b, "the `get` count")?;
                if outc == 0 {
                    outc = 1;
                } else if outc < 0 {
                    outc = len - onset;
                    if outc <= 0 {
                        return self.lemit(
                            node.untyped(),
                            OutletIdx::new(1),
                            &[MAtom::Bang],
                            cur,
                            ops,
                            depth,
                        );
                    }
                }
                if onset < 0 || onset + outc > len {
                    return self.lemit(
                        node.untyped(),
                        OutletIdx::new(1),
                        &[MAtom::Bang],
                        cur,
                        ops,
                        depth,
                    );
                }
                let out = stored[onset as usize..(onset + outc) as usize].to_vec();
                self.lemit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &list_untrim(&out),
                    cur,
                    ops,
                    depth,
                )
            }
            Some("set") => {
                if args.len() < 2 {
                    return Ok(());
                }
                let onset = int_of(args.first(), "the `set` index")?;
                if onset < 0 || onset >= len {
                    return post(self, range("set", onset), ops);
                }
                let k = (args.len() as i64 - 1).min(len - onset) as usize;
                let o = onset as usize;
                stored[o..o + k].clone_from_slice(&args[1..1 + k]);
                keep(self, &stored);
                Ok(())
            }
            Some("insert") => {
                if args.len() < 2 {
                    return Ok(());
                }
                let index = int_of(args.first(), "the `insert` index")?;
                if index < 0 {
                    return post(self, range("insert", index), ops);
                }
                let at = index.min(len) as usize;
                stored.splice(at..at, args[1..].iter().cloned());
                keep(self, &stored);
                Ok(())
            }
            Some("append") => {
                stored.extend(args.iter().cloned());
                keep(self, &stored);
                Ok(())
            }
            Some("prepend") => {
                stored.splice(0..0, args.iter().cloned());
                keep(self, &stored);
                Ok(())
            }
            Some("delete") => {
                let Some((a, b)) = two_floats(args) else {
                    return post(self, badarg("delete"), ops);
                };
                let index = int_of(a, "the `delete` index")?;
                let count = int_of(b, "the `delete` count")?;
                if index < 0 || index >= len {
                    return post(self, range("delete", index), ops);
                }
                let max = len - index;
                let count = if count == 0 {
                    1
                } else if count < 0 || count > max {
                    max
                } else {
                    count
                };
                stored.drain(index as usize..(index + count) as usize);
                keep(self, &stored);
                Ok(())
            }
            Some("send") => {
                let name = match args.first() {
                    Some(a) => match (hash_atom(a), sym_of(a)) {
                        (Some((_, w)), _) => w.to_string(),
                        (None, Some(s)) => s.to_string(),
                        _ => return post(self, badarg("send"), ops),
                    },
                    None => return post(self, badarg("send"), ops),
                };
                let out = list_untrim(&pd_list_out(&stored));
                self.pd_list_store_send(n, &name, &out, cur, ops, depth)
            }
            Some(s) => {
                let s = s.to_string();
                self.pd_nomethod_post(n, CLASS, &s, cur, ops)
            }
        }
    }

    /// In the pd modes, the user's class (`f`, `float`, `i`, `int`), Pd class and method of a `send` / `symbol`
    /// message `msg` into the left inlet of the `__var` `node` of a `float` / `int` ([`super::qsim::pd_value_method`]),
    /// or Pd's post for a selector the class (left inlet) has no method for ([`super::qsim::pd_value_nomethod`]; not
    /// for a cell that may be a value GUI's, [`super::qsim::pd_value_maybe_gui`]) or for any message but a float
    /// into its float inlet (right); an unnamed vanilla GUI's cell takes its GUI class's methods, not `float`'s
    /// ([`super::qsim::pd_gui_cell_nomethod`]); `None` for any other message or box.
    fn pd_value_method_s(
        &self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
    ) -> Option<((String, &'static str), super::qsim::PdValMeth)> {
        use super::qsim::{PdValArg, PdValMeth};
        if self.patch.compat.rules().message_rules() == MessageRules::Hvcc
            || inlet > InletIdx::new(1)
        {
            return None;
        }
        let var = self
            .patch
            .node(NodeId::from_untyped(node))
            .filter(|n| n.name == HV_VAR)?;
        let user = self.syn_origin.get(&node)?.1.clone();
        let class = super::qsim::pd_value_class(&user)?;
        // The right inlet is a float inlet (`floatinlet_new`, src/m_obj.c): a float is stored (the `__var`'s own
        // path); a bang, the empty list, a list of other atoms than one float, a symbol or another selector is its
        // `inlet_wrong` post alone, and `float` with another argument than a float `pd_typedmess`'s badarg post.
        if inlet == InletIdx::new(1) {
            let words = match pd_typed_in(msg)? {
                PdTypedIn::Float(_) => return None,
                PdTypedIn::List(a) if matches!(a.as_slice(), [MAtom::F(_)]) => return None,
                PdTypedIn::BadFloat => super::msg::pd_badarg_words("inlet", "float"),
                PdTypedIn::Bang => super::qsim::pd_floatinlet_wrong_words("bang"),
                PdTypedIn::Sym(_) => super::qsim::pd_floatinlet_wrong_words("symbol"),
                PdTypedIn::List(_) => super::qsim::pd_floatinlet_wrong_words("list"),
                PdTypedIn::Any(s, _) => super::qsim::pd_floatinlet_wrong_words(&s),
            };
            return Some(((user, class), PdValMeth::Post(words)));
        }
        let [MAtom::Sym(sel), rest @ ..] = msg else {
            return None;
        };
        let init = c_float_literal(var.args.first().and_then(|a| a.as_num()).unwrap_or(0.0));
        if let Some(gui) =
            super::qsim::pd_gui_cell_nomethod(self.patch, &self.syn_origin, node, init, sel)
        {
            return gui.map(|m| ((user, class), m));
        }
        let nomethod = || {
            let words = super::qsim::pd_value_nomethod(class, inlet, sel)?;
            (!super::qsim::pd_value_maybe_gui(self.patch, &self.syn_origin, node, init))
                .then(|| ((user.clone(), class), PdValMeth::Post(words)))
        };
        let arg = match rest.first() {
            None => PdValArg::Missing,
            Some(MAtom::Sym(s)) if hash_atom(&rest[0]).is_none() => PdValArg::Sym(s),
            Some(MAtom::Stop) => PdValArg::Sym("stop"),
            Some(MAtom::Bang) => PdValArg::Sym("bang"),
            Some(MAtom::F(_)) => PdValArg::Num,
            Some(_) => PdValArg::RtSym,
        };
        match super::qsim::pd_value_method(class, sel, arg) {
            Some(m) => Some(((user, class), m)),
            None => nomethod(),
        }
    }

    /// A pd-mode `float` / `int` method on the static schedule ([`Self::pd_value_method_s`]) with the stored value
    /// `v`: a post as [`Self::pd_error_post`] does, a converted symbol stored and output, or the stored value (an
    /// `int`'s truncated as `pdint_send`'s `(int64_t)` cast, [`pd_int64_cast`]) sent to the name as a
    /// [`Self::pd_bound_send`].
    #[allow(clippy::too_many_arguments)]
    fn pd_value_method_run(
        &mut self,
        n: &'a Node,
        node: usize,
        v: f32,
        (user, class): (String, &'static str),
        m: super::qsim::PdValMeth,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::qsim::PdValMeth;
        match m {
            PdValMeth::Post(words) => {
                let refusal = diag!(
                    "a message into `{}` from a scheduled del bang that vanilla Pd answers with \"{}\" is not \
                     modelled by the static schedule",
                    user,
                    words.join(" ")
                );
                self.pd_error_post(n, words, refusal, cur, ops)
            }
            PdValMeth::Refuse(why) => Err(cerr(n, &why)),
            PdValMeth::Float(f) => {
                self.var_val.insert(node, f);
                self.emit(node, OutletIdx::new(0), &[MAtom::F(f)], cur, ops, depth)
            }
            PdValMeth::Send(nm) => {
                let x = if class == "int" { pd_int64_cast(v) } else { v };
                if self.bus.get(&nm).is_none_or(|rs| rs.is_empty()) {
                    if super::qsim::pd_value_send_unlisted(self.patch, &nm) {
                        return Err(cerr(n, &super::host::pd_value_send_unlowered_refusal(&nm)));
                    }
                    // An unconnected receive box of the name takes the float and does nothing, as in Pd.
                    if self.patch.nodes.iter().any(|r| {
                        r.kind == NodeKind::Object
                            && matches!(r.name.as_str(), "r" | "receive")
                            && matches!(r.args.first(), Some(Arg::Sym(s)) if *s == nm)
                    }) {
                        return Ok(());
                    }
                }
                let who = format!("a `send` into `{}`", user);
                self.pd_bound_send(n, &who, &nm, &[MAtom::F(x)], cur, ops, depth)
            }
        }
    }

    /// A pd-mode `list store` `send` of the stored list `out` to `name` ([`Self::pd_bound_send`]).
    #[allow(clippy::too_many_arguments)]
    fn pd_list_store_send(
        &mut self,
        n: &'a Node,
        name: &str,
        out: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.pd_bound_send(n, "a `list store` `send`", name, out, cur, ops, depth)
    }

    /// A pd-mode send (`who` names it: a `list store`'s or a `float` / `int`'s `send`) of `out` to `name`: Pd's
    /// `pd_list` / `pd_float` to what the name is bound to, at once (src/x_list.c `list_store_send`,
    /// src/x_connective.c `pdfloat_send`), so each receive of the name sends the message on in the order a `send`
    /// object's message reaches them, in the sending instant (on the timed path too, where each receive's prints
    /// are events of that instant). A name nothing is bound to is Pd's `<name>: no such object` post. A name a
    /// table or another object may be bound to is refused, and so is a send a static schedule's scheduled dispatch
    /// reaches unless the lifted build routes sends there. The names reached are in-patch senders of their
    /// receives.
    #[allow(clippy::too_many_arguments)]
    fn pd_bound_send(
        &mut self,
        n: &'a Node,
        who: &str,
        name: &str,
        out: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        if cur.is_some() && !self.line_static && self.tq.is_none() {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "{} reached from a scheduled del bang is not supported (only the loadbang instant routes \
                     control buses)",
                    who
                ),
            )
            .code(Code::StaticSchedule));
        }
        let rs = self.bus.get(name).cloned().unwrap_or_default();
        // Besides the receives, a table, a `value`, a `send~` / `catch~` or a named canvas binds a name
        // (`pd_bind`): any box whose first argument is the name may, but a `send` and a `print` (its label) bind none.
        let bound_else = self.tables.contains_key(name)
            || self.patch.nodes.iter().any(|x| {
                x.kind == NodeKind::Object
                    && !rs.contains(&x.index.untyped())
                    && !matches!(x.name.as_str(), "s" | "send" | "print")
                    && matches!(x.args.first(), Some(Arg::Sym(s)) if s == name)
            });
        if bound_else {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "{} to `{}`, a name another object than a receive may be bound to, is not modelled by the \
                     static loadbang schedule",
                    who, name
                ),
            )
            .code(Code::StaticSchedule));
        }
        if rs.is_empty() {
            let words = vec![
                format!("{}:", name),
                "no".to_string(),
                "such".to_string(),
                "object".to_string(),
            ];
            let refusal = diag!(
                "{} to `{}` from a scheduled del bang (vanilla Pd posts \"{}: no such object\" at that time) is not \
                 modelled by the static schedule",
                who, name, name
            )
            .code(Code::StaticSchedule);
            return self.pd_error_post(n, words, refusal, cur, ops);
        }
        if self.tq.is_some() {
            self.tq().ls_sent.insert(name.to_string());
        } else {
            self.ls_sent_static.insert(name.to_string());
        }
        for r in rs {
            self.emit(r, OutletIdx::new(0), out, cur, ops, depth)?;
        }
        Ok(())
    }

    /// The heavy primitives of the value-object expansion
    /// (`HvControlVar.c`, `HvControlIf.c`, the generated `cSwitchcase_*`,
    /// `HvControlSlice.c`, `HvControlPack.c`, `HV_CAST_BANG`), at the loadbang
    /// instant only. `Ok(false)`: not a primitive.
    #[allow(clippy::too_many_arguments)]
    /// `__tabread` / `__tabwrite` op for op (HvControlTabread.c /
    /// HvControlTabwrite.c) and tabread.pd's length source,
    /// folded on the compile-time copy of the tables (HV_SIMD_NONE: size == length).
    #[allow(clippy::too_many_arguments)]
    fn table_prim(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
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
                .ok_or_else(|| cerr::<Diag>(n, "tabread's table is not declared (internal)"))?;
            return self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::F(len as f32)],
                cur,
                ops,
                depth,
            );
        }
        let cur_t = self
            .tab_cur
            .entry(node.untyped())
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
                s.tab_cur.insert(node.untyped(), found);
            }
        };
        // `(hv_uint32_t) f` of a float >= 0 is defined only below 2^32.
        let index = |f: f32| -> Result<u32, Diag> {
            if f >= 4_294_967_296.0 {
                Err(cerr::<Diag>(
                    n,
                    &format!(
                        "{}: index {} is 2^32 or more (hvcc's conversion of such an index to an unsigned 32-bit integer is undefined)",
                        TABLE_REFUSAL, f
                    ),
                )
                .code(Code::HvccUndefined))
            } else {
                Ok(f as u32)
            }
        };
        if nm == HV_TABREAD {
            match inlet.index() {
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
                        Some(v) => self.emit(
                            node.untyped(),
                            OutletIdx::new(0),
                            &[MAtom::F(v)],
                            cur,
                            ops,
                            depth,
                        ),
                        None => Ok(()),
                    }
                }
                1 => {
                    retarget(self, msg.first());
                    Ok(())
                }
                _ => Err(
                    cerr::<Diag>(n, &format!("`__tabread` has no inlet {}", inlet))
                        .code(Code::HvccPort),
                ),
            }
        } else {
            let x = *self.tab_x.entry(node.untyped()).or_insert(0);
            match inlet.index() {
                0 => {
                    if let (Some(MAtom::F(v)), Some(t)) = (msg.first(), cur_t) {
                        let buf = self.tables.get_mut(&t).expect("a declared table");
                        if x as usize >= buf.len() {
                            return Err(cerr::<Diag>(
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
                            )
                            .code(Code::HvccUndefined));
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
                                self.tab_x.insert(node.untyped(), xi);
                            }
                        }
                    }
                    Ok(())
                }
                2 => {
                    retarget(self, msg.first());
                    Ok(())
                }
                _ => Err(
                    cerr::<Diag>(n, &format!("`__tabwrite` has no inlet {}", inlet))
                        .code(Code::HvccPort),
                ),
            }
        }
    }

    fn prim(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<bool, Diag> {
        if !is_hv_prim(n) || unop_of(&n.name).is_some() {
            return Ok(false);
        }
        if !self.folds_at(cur) && n.name == HV_LIST {
            return Err(cerr::<Diag>(n, LIST_DEL_REFUSAL).code(Code::StaticSchedule));
        }
        if !self.folds_at(cur) {
            return Err(cerr::<Diag>(n, VALUE_DEL_REFUSAL).code(Code::StaticSchedule));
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
        if nm == HV_SYMATOM {
            // cVar_onMessage on a var started by cVar_init_s (hash(`symbolatom`)); the stored value is a
            // float or the hash's `0x<HEX>` text (what hvcc's print gives a hash). A hash reaches only
            // print-only successors; anything else keeps the symbolatom refusal.
            if inlet != InletIdx::new(0) {
                return Err(
                    cerr::<Diag>(n, &format!("`symbolatom` has no inlet {}", inlet))
                        .code(Code::HvccPort),
                );
            }
            let st = self
                .pack_vals
                .entry(node.untyped())
                .or_insert_with(|| vec![MAtom::Sym(format!("0x{:X}", hv_hash_str("symbolatom")))])
                .clone();
            return match msg.first() {
                Some(MAtom::Bang) => {
                    if matches!(st[0], MAtom::Sym(_)) && !self.successors_print_only(node.untyped())
                    {
                        return Err(cerr::<Diag>(n, SYMBOLATOM_REFUSAL).code(Code::SymbolValue));
                    }
                    self.emit(node.untyped(), OutletIdx::new(0), &st, cur, ops, depth)?;
                    Ok(true)
                }
                Some(MAtom::F(x)) => {
                    self.pack_vals.insert(node.untyped(), vec![MAtom::F(*x)]);
                    self.emit(node.untyped(), OutletIdx::new(0), msg, cur, ops, depth)?;
                    Ok(true)
                }
                Some(a @ (MAtom::Sym(_) | MAtom::Stop)) if hash_atom(a).is_none() => {
                    if !self.successors_print_only(node.untyped()) {
                        return Err(cerr::<Diag>(n, SYMBOLATOM_REFUSAL).code(Code::SymbolValue));
                    }
                    let h = MAtom::Sym(format!("0x{:X}", atom_hash(a)));
                    self.pack_vals.insert(node.untyped(), vec![h]);
                    self.emit(node.untyped(), OutletIdx::new(0), msg, cur, ops, depth)?;
                    Ok(true)
                }
                Some(a) if hash_atom(a).is_some() => {
                    Err(hash_refusal(node.untyped(), self.pd_words()))
                }
                _ => Ok(true),
            };
        }
        if nm == super::PD_SYMBOL {
            self.pd_symbol(n, inlet, msg, cur, ops, depth)?;
            return Ok(true);
        }
        if nm == super::symvals::PD_SYMATOM {
            self.pd_symatom(n, inlet, msg, cur, ops, depth)?;
            return Ok(true);
        }
        if nm == PD_LIST_FROMSYM || nm == PD_LIST_TOSYM {
            let org = self
                .syn_origin
                .get(&node.untyped())
                .map_or(node, |o| NodeId::from_untyped(o.0));
            let out = if nm == PD_LIST_FROMSYM {
                pd_list_fromsymbol(msg).map(|a| pd_list_out(&a))
            } else {
                pd_list_tosymbol(msg).map(|s| sym_msg(sym_atom(&s)))
            };
            let class = if nm == PD_LIST_FROMSYM {
                "list fromsymbol"
            } else {
                "list tosymbol"
            };
            let out = out.map_err(|why| {
                super::coded_as(
                    diag!("control: `list` (node {}): `{}`: {}", org, class, why)
                        .at_node(org, "list"),
                    &why,
                )
            })?;
            self.emit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)?;
            return Ok(true);
        }
        // A pd-mode `pack` is Pd's ([`Self::pd_pack`]: `pack_list` is `obj_list`, so a `list` selector's atoms
        // spread over the slots, where hvcc's `__pack` stores the selector word as element 0).
        if nm == HV_PACK && self.patch.compat.rules().class_model() == ClassModel::Pd {
            self.pd_pack(n, inlet, msg, cur, ops, depth)?;
            return Ok(true);
        }
        if nm == HV_SYMHASH {
            // cVar_onMessage inlet 0 bang with `o->e` = HV_MSG_HASH (cVar_init_s):
            // `msg_initWithHash(n, ts, o->e.data.h)` on outlet 0. Anything else would change
            // the var (a float / symbol is stored): not lowered.
            let w = match n.args.first() {
                Some(Arg::Sym(w)) => w.clone(),
                _ => return Err(hash_refusal(node.untyped(), self.pd_words())),
            };
            return match (inlet.index(), msg.first()) {
                (0, Some(MAtom::Bang)) => {
                    let h = MAtom::Sym(format!("{}{}:{}", HASH_TAG, node, w));
                    self.emit(node.untyped(), OutletIdx::new(0), &[h], cur, ops, depth)?;
                    Ok(true)
                }
                _ => Err(hash_refusal(node.untyped(), self.pd_words())),
            };
        }
        if nm == HV_VAR {
            // cVar_onMessage (HvControlVar.c:35-83): inlet 0 bang -> the stored
            // float; a float -> stored, the WHOLE message sent on; inlet 1 a float
            // -> stored. A symbol is stored as its hash (HV_MSG_HASH): refused.
            let init = c_float_literal(num(0));
            let v = *self.var_val.entry(node.untyped()).or_insert(init);
            if let Some((class, m)) = self.pd_value_method_s(node.untyped(), inlet, msg) {
                self.pd_value_method_run(n, node.untyped(), v, class, m, cur, ops, depth)?;
                return Ok(true);
            }
            // A one-float list into a pd-mode `float` / `int`'s float inlet is stored as the float
            // (`pd_defaultlist`, src/m_class.c).
            if let (1, [MAtom::Sym(s), MAtom::F(x)]) = (inlet.index(), msg) {
                if s == "list"
                    && self.patch.compat.rules().class_model() == ClassModel::Pd
                    && self
                        .syn_origin
                        .get(&node.untyped())
                        .and_then(|(_, c)| super::qsim::pd_value_class(c))
                        .is_some()
                {
                    self.var_val.insert(node.untyped(), *x);
                    return Ok(true);
                }
            }
            match (inlet.index(), msg.first()) {
                (_, Some(MAtom::Sym(_))) | (_, Some(MAtom::Stop)) => Err(cerr::<Diag>(
                    n,
                    "a symbol into `f` / `float` (hvcc stores the symbol's hash and outputs that number) is not supported",
                )
                .code(Code::SymbolValue)),
                (0, Some(MAtom::Bang)) => {
                    self.emit(node.untyped(), OutletIdx::new(0), &[MAtom::F(v)], cur, ops, depth)?;
                    Ok(true)
                }
                (0, Some(MAtom::F(x))) => {
                    self.var_val.insert(node.untyped(), *x);
                    // Pd's `f` / `float` outputs a list's first float alone (`pd_defaultlist`, `obj_list`), as
                    // do the value GUIs `desugar_gui` makes a `float` cell of; another `__var` keeps hvcc's.
                    if self.patch.compat.rules().message_rules() == MessageRules::Pd
                        && msg.len() > 1
                        && matches!(self.syn_origin.get(&node.untyped()), Some((_, c)) if c == "f" || c == "float")
                    {
                        self.emit(node.untyped(), OutletIdx::new(0), &[MAtom::F(*x)], cur, ops, depth)?;
                    } else {
                        self.emit(node.untyped(), OutletIdx::new(0), msg, cur, ops, depth)?;
                    }
                    Ok(true)
                }
                (1, Some(MAtom::F(x))) => {
                    self.var_val.insert(node.untyped(), *x);
                    Ok(true)
                }
                (0 | 1, _) => Ok(true),
                _ => Err(cerr::<Diag>(n, &format!("`__var` has no inlet {}", inlet)).code(Code::HvccPort)),
            }
        } else if nm == HV_IF {
            // cIf_onMessage (HvControlIf.c:24-41): inlet 0 -> outlet `k ? 1 : 0`
            // (the whole message); inlet 1 a float -> `k = (f != 0.0f)`.
            let k = *self.if_k.entry(node.untyped()).or_insert(num(0) != 0.0);
            match inlet.index() {
                0 => {
                    self.emit(
                        node.untyped(),
                        if k {
                            OutletIdx::new(1)
                        } else {
                            OutletIdx::new(0)
                        },
                        msg,
                        cur,
                        ops,
                        depth,
                    )?;
                    Ok(true)
                }
                1 => {
                    if let Some(MAtom::F(x)) = msg.first() {
                        self.if_k.insert(node.untyped(), *x != 0.0);
                    }
                    Ok(true)
                }
                _ => {
                    Err(cerr::<Diag>(n, &format!("`__if` has no inlet {}", inlet))
                        .code(Code::HvccPort))
                }
            }
        } else if nm.starts_with(HV_SWITCH) {
            // The generated cSwitchcase_*_onMessage (ControlSwitchcase.get_C_impl):
            // `msgIndex = 1` when element 0 hashes to "symbol"; route's `float`
            // first case wraps a lone float as `float <f>` for case 0; then the
            // first case whose hash equals msg_getHash(m, msgIndex) gets `m`, else
            // the default outlet (N) gets `m`.
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, "`__switchcase` has one inlet"));
            }
            let route = nm.ends_with(" route");
            let k = n.args.len();
            // A list of two or more atoms into a pd-mode one-case `sel` / `select` is `obj_list`'s ([`pd_sel1_list`]):
            // atom 1 into the right inlet, then atom 0 into the left.
            if !route
                && k == 1
                && self.patch.compat.rules().message_rules() == MessageRules::Pd
                && matches!(self.syn_origin.get(&node.untyped()), Some((_, c)) if c == "sel" || c == "select")
            {
                if let Some((a0, a1)) = pd_sel1_list(msg) {
                    self.pd_sel1_in1(n, node.untyped(), &a1, cur, ops)?;
                    return self.prim(n, InletIdx::new(0), &a0, cur, ops, depth);
                }
            }
            // A list into a pd-mode multi-case `sel` / `select` is its first atom, the empty list a bang
            // ([`pd_sel_list`]); `route` keeps its own list rule (it has a list method).
            let sel_list;
            let msg = match (!route
                && self.patch.compat.rules().message_rules() == MessageRules::Pd)
                .then(|| self.syn_origin.get(&node.untyped()))
                .flatten()
            {
                Some((_, c)) if c == "sel" || c == "select" => match pd_sel_list(msg, k >= 2) {
                    Some(m) => {
                        sel_list = m;
                        &sel_list[..]
                    }
                    None => msg,
                },
                _ => msg,
            };
            // A symbol `route` in the pd modes is Pd's (prims.rs `pd_route_types`): by type and selector.
            if route
                && self.patch.compat.rules().message_rules() == MessageRules::Pd
                && matches!(n.args.first(), Some(Arg::Sym(_)))
            {
                self.pd_route_static(n, node.untyped(), msg, cur, ops, depth)?;
                return Ok(true);
            }
            // A bang into a pd-mode `sel` / `select`: Pd's post, and nothing is sent ([`PD_SEL_BANG_POST`]; hvcc's
            // switchcase sends it out of the reject outlet).
            if !route
                && matches!(msg.first(), Some(MAtom::Bang))
                && self.patch.compat.rules().message_rules() == MessageRules::Pd
                && matches!(self.syn_origin.get(&node.untyped()), Some((_, c)) if c == "sel" || c == "select")
            {
                // `pd_bang_post_words("select")` is `PD_SEL_BANG_POST`'s words (selbang_tests.rs pins both).
                self.pd_bang_post(n, "select", cur, ops)?;
                return Ok(true);
            }
            // Any selector other than `float`, `symbol` and `list` into a pd-mode `sel` / `select`: Pd's post, and
            // nothing is sent ([`pd_sel_nomethod_sel`]; hvcc's switchcase compares the selector's hash).
            if !route
                && self.patch.compat.rules().message_rules() == MessageRules::Pd
                && matches!(self.syn_origin.get(&node.untyped()), Some((_, c)) if c == "sel" || c == "select")
            {
                if let Some(sel) = pd_sel_nomethod_sel(msg) {
                    self.pd_nomethod_post(n, "select", &sel, cur, ops)?;
                    return Ok(true);
                }
            }
            let first = match msg.first() {
                Some(a) => a,
                None => return Ok(true),
            };
            let pd = self.patch.compat.rules().message_rules() == MessageRules::Pd;
            // A `symbol` message into a pd-mode `del` / `swap` (no symbol, list or anything method): Pd's post,
            // and nothing is sent.
            if pd && matches!(first, MAtom::Sym(s) if s == "symbol") {
                if let Some(class) = self
                    .syn_origin
                    .get(&node.untyped())
                    .and_then(|(_, c)| pd_no_symbol_class(c))
                {
                    self.pd_nomethod_post(n, class, "symbol", cur, ops)?;
                    return Ok(true);
                }
            }
            // A user `sel` / `select` / `route` in the pd modes compares a float as libpd's `==` does
            // ([`pd_float_hit`]), so 0 matches -0 where hvcc's hash (the bits) does not; the switchcases inside other
            // objects' expansions keep their own compare.
            let pd_user = pd
                && matches!(self.syn_origin.get(&node.untyped()), Some((_, c)) if c == "sel" || c == "select" || c == "route");
            // A `list` message into a pd-mode user `route` of float cases is Pd's `route_list` on its atoms: the
            // empty list is rejected as a bang (`outlet_list` of no atoms), and a list whose first atom is a
            // float is matched as that float list is (the case outlet's slice sends the atoms after it).
            let route_list;
            let (msg, first) = match msg {
                [MAtom::Sym(s), rest @ ..]
                    if route
                        && pd_user
                        && s == "list"
                        && matches!(n.args.first(), Some(Arg::Num(_)))
                        && matches!(rest.first(), None | Some(MAtom::F(_))) =>
                {
                    if rest.is_empty() {
                        self.emit(
                            node.untyped(),
                            OutletIdx::new(k),
                            &[MAtom::Bang],
                            cur,
                            ops,
                            depth,
                        )?;
                        return Ok(true);
                    }
                    route_list = rest.to_vec();
                    (&route_list[..], &route_list[0])
                }
                _ => (msg, first),
            };
            // A lifted `sel` / `select` / `route` (float cases only) in the pd modes: Pd compares a float with `==`
            // (`sel1_float`, `sel2_float`, `route_list`); a one-case box matches the float its right inlet stored
            // (`pd_set_case`), lifted or not, and a NaN on either side matches.
            if let (MAtom::F(x), true) = (
                first,
                self.patch.compat.rules().message_rules() == MessageRules::Pd
                    && (self.in_lifted(node.untyped())
                        || self.var_val.contains_key(&node.untyped())),
            ) {
                let hit = match self.var_val.get(&node.untyped()) {
                    Some(c) => (*c == *x || c.is_nan() || x.is_nan()).then_some(0),
                    None if pd_user => pd_float_hit(n, *x),
                    None => n.args.iter().position(|a| match a {
                        Arg::Num(v) => *v as f32 == *x,
                        Arg::Sym(_) => false,
                    }),
                };
                self.emit(
                    node.untyped(),
                    OutletIdx::new(hit.unwrap_or(k)),
                    msg,
                    cur,
                    ops,
                    depth,
                )?;
                return Ok(true);
            }
            // hvcc switches on element 1 when element 0 hashes to "symbol" (a float of those bits too); the pd
            // modes read a float as a float, and a bare `symbol` as the empty symbol (`pd_typedmess`).
            let empty;
            let (msg, idx) = if pd {
                match msg {
                    [MAtom::Sym(s)] if s == "symbol" => {
                        empty = [MAtom::Sym(s.clone()), MAtom::Sym(String::new())];
                        (&empty[..], 1)
                    }
                    [MAtom::Sym(s), _, ..] if s == "symbol" => (msg, 1),
                    _ => (msg, 0),
                }
            } else {
                let idx = if atom_hash(first) == hv_hash_str("symbol") {
                    1
                } else {
                    0
                };
                if idx >= msg.len() {
                    return Err(cerr::<Diag>(n, super::prims::SWITCH_LONE_SYMBOL_REFUSAL)
                        .code(Code::HvccUndefined));
                }
                (msg, idx)
            };
            if route
                && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "float")
                && msg.len() == 1
                && matches!(msg[0], MAtom::F(_))
            {
                let w = vec![MAtom::Sym("float".to_string()), msg[0].clone()];
                self.emit(node.untyped(), OutletIdx::new(0), &w, cur, ops, depth)?;
                return Ok(true);
            }
            if let (true, MAtom::F(x)) = (pd_user, &msg[idx]) {
                let hit = pd_float_hit(n, *x);
                // a case `case_hash` refuses is refused up to the match, as in the hash compare below
                for a in &n.args[..hit.map_or(k, |i| i + 1)] {
                    case_hash(n, a)?;
                }
                self.emit(
                    node.untyped(),
                    OutletIdx::new(hit.unwrap_or(k)),
                    msg,
                    cur,
                    ops,
                    depth,
                )?;
                return Ok(true);
            }
            let h = atom_hash(&msg[idx]);
            // The pd modes' other switchcases compare a float with the float cases only.
            let float_key = pd && matches!(msg[idx], MAtom::F(_));
            for (i, a) in n.args.iter().enumerate() {
                if float_key && matches!(a, Arg::Sym(_)) {
                    continue;
                }
                if case_hash(n, a)? == h {
                    self.emit(node.untyped(), OutletIdx::new(i), msg, cur, ops, depth)?;
                    return Ok(true);
                }
            }
            self.emit(node.untyped(), OutletIdx::new(k), msg, cur, ops, depth)?;
            Ok(true)
        } else if nm == HV_SLICE {
            // cSlice_onMessage (HvControlSlice.c:25-62), inlet 0.
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, "only inlet 0 of `__slice` is supported"));
            }
            // Pd's `unpack` (`unpack_list` / `unpack_anything`): the message's atoms as its list method sees them
            // (a bang is the empty list: nothing is output, where hvcc's `__slice` passes the bang on), and outlet
            // `i` sends atom `i` alone by its slot's type (a symbol as `symbol s`), where hvcc's `__slice` sends
            // element `i` of the message as it is (a `list` word included).
            if self.patch.compat.rules().message_rules() == MessageRules::Pd
                && matches!(self.syn_origin.get(&node.untyped()), Some((_, c)) if c == "unpack")
            {
                let sym = pd_unpack_slot(n.args.get(2)).ok_or_else(|| {
                    cerr::<Diag>(n, PD_UNPACK_TYPE_REFUSAL).code(Code::StaticSchedule)
                })?;
                let atoms = pd_list_atoms(msg);
                let Some(a) = atoms.get(num(0) as usize) else {
                    return Ok(true);
                };
                let m = pd_unpack_out(sym, a).ok_or_else(|| {
                    cerr::<Diag>(n, PD_UNPACK_TYPE_REFUSAL).code(Code::StaticSchedule)
                })?;
                self.emit(node.untyped(), OutletIdx::new(0), &m, cur, ops, depth)?;
                return Ok(true);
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
                self.emit(node.untyped(), OutletIdx::new(0), &part, cur, ops, depth)?;
            } else {
                self.emit(
                    node.untyped(),
                    OutletIdx::new(1),
                    &[MAtom::Bang],
                    cur,
                    ops,
                    depth,
                )?;
            }
            Ok(true)
        } else if nm == HV_PACK {
            // cPack_onMessage (HvControlPack.c:39-67): inlet 0 stores elements
            // min(N, len)-1 .. 0 (floats; a symbol becomes a HASH) and sends the
            // whole stored message; inlet j > 0 stores element 0 at j (a symbol:
            // `msg_getSymbol(m, 1)`, past the end of a 1-element message).
            let width = n.args.len();
            self.pack_vals.entry(node.untyped()).or_insert_with(|| {
                (0..width)
                    .map(|i| MAtom::F(c_float_literal(num(i))))
                    .collect()
            });
            if inlet >= InletIdx::new(width) {
                return Err(
                    cerr::<Diag>(n, &format!("`pack` has no inlet {}", inlet)).code(Code::HvccPort)
                );
            }
            let sym_err = || {
                cerr::<Diag>(
                    n,
                    "a symbol into `pack` (hvcc stores a hash, or reads element 1 of the message) is not supported",
                )
                .code(Code::SymbolValue)
            };
            if inlet == InletIdx::new(0) {
                let upto = width.min(msg.len());
                for i in (0..upto).rev() {
                    match &msg[i] {
                        MAtom::F(v) => {
                            self.pack_vals.get_mut(&node.untyped()).expect("pack")[i] = MAtom::F(*v)
                        }
                        // `case HV_MSG_SYMBOL: case HV_MSG_HASH: msg_setHash(o->msg,
                        // i, msg_getHash(m, i))` (quotes fm8 [P1] [P2]): the element is stored as a HASH,
                        // which hvcc's print renders `0x%X` ([P4]). Lowered only when every successor of the pack
                        // is print-only (the stored hash then reaches nothing but a print hook, printed as its
                        // text); any other hash atom keeps the refusal.
                        a @ (MAtom::Sym(_) | MAtom::Stop)
                            if hash_atom(a).is_none()
                                && self.successors_print_only(node.untyped()) =>
                        {
                            self.pack_vals.get_mut(&node.untyped()).expect("pack")[i] =
                                MAtom::Sym(format!("0x{:X}", atom_hash(a)))
                        }
                        MAtom::Sym(_) | MAtom::Stop => return Err(sym_err()),
                        MAtom::Bang => {}
                    }
                }
                let out = self.pack_vals[&node.untyped()].clone();
                self.emit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)?;
            } else {
                match msg.first() {
                    Some(MAtom::F(v)) => {
                        self.pack_vals.get_mut(&node.untyped()).expect("pack")[inlet.index()] =
                            MAtom::F(*v)
                    }
                    // `msg_setSymbol(o->msg, letIn,
                    // msg_getSymbol(m, 1))` — accepted only into a slot declared `s` /
                    // `symbol`, when element 1 exists and is a symbol (else hvcc reads
                    // past the end / a float's bits), and the pack's every successor
                    // is print-only (the symbol it then outputs is printed or dropped).
                    Some(MAtom::Sym(_)) | Some(MAtom::Stop)
                        if matches!(n.args.get(inlet.index()), Some(Arg::Sym(s)) if s == "s")
                            && msg.get(1).and_then(sym_of).is_some()
                            && self.successors_print_only(node.untyped())
                            && self.list_fed.contains(&(node.untyped(), inlet)) =>
                    {
                        return Err(cerr::<Diag>(
                            n,
                            "a symbol into a `pack` `s` slot that may come from a list object's \
                             buffer (hvcc stores only the pointer; that buffer can be freed later) \
                             is not supported",
                        )
                        .code(Code::HvccUndefined));
                    }
                    Some(MAtom::Sym(_)) | Some(MAtom::Stop)
                        if matches!(n.args.get(inlet.index()), Some(Arg::Sym(s)) if s == "s")
                            && msg.get(1).and_then(sym_of).is_some()
                            && self.successors_print_only(node.untyped()) =>
                    {
                        self.pack_vals.get_mut(&node.untyped()).expect("pack")[inlet.index()] =
                            msg[1].clone()
                    }
                    Some(MAtom::Sym(_)) | Some(MAtom::Stop) => return Err(sym_err()),
                    _ => {}
                }
            }
            Ok(true)
        } else if nm == HV_UNUSED_INLET {
            if self.patch.compat.rules().message_rules() == MessageRules::Pd
                && super::prims::is_sym_route1(self.patch, &self.syn_origin, node.untyped())
            {
                return Err(cerr(n, super::prims::PD_ROUTE_SYM1_IN1_REFUSAL));
            }
            if self.patch.compat.rules().message_rules() == MessageRules::Pd
                && (self.in_lifted(node.untyped()) || self.pd_float_case1(node.untyped()))
            {
                self.pd_set_case(n, node.untyped(), msg)?;
            }
            Ok(true)
        } else if nm == HV_CAST_B {
            // HV_CAST_BANG (HvControlCast.c:22-26): any message -> a bang.
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, "`__cast_b` has one inlet"));
            }
            self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::Bang],
                cur,
                ops,
                depth,
            )?;
            Ok(true)
        } else if nm == HV_RANDOM {
            // cRandom_onMessage (HvControlRandom.c:27-46). Inlet 0, any
            // message: state = (u32)((u64 state * 279470273) % 4294967291), out
            // `(float)(state >> 9) * 0.00000011920929f`. Inlet 1, element 0 a float:
            // state = (hv_uint32_t) f. hvcc's initial state is a compile-time Python
            // seed (HLangRandom.reduce, unseeded); pdlang starts each user box at its
            // `random_seed_map` entry (supplied or default). A `__random` with no user box
            // behind it has no seed: an output before a `seed` is refused.
            match inlet.index() {
                0 => {
                    let st = match self.rand_state.get(&node.untyped()) {
                        Some(s) => *s,
                        None => match self
                            .syn_origin
                            .get(&node.untyped())
                            .and_then(|o| self.rand_init.get(&o.0))
                        {
                            Some(s) => *s,
                            None => {
                                return Err(
                                    cerr::<Diag>(n, RANDOM_SEED_REFUSAL).id("RANDOM_SEED_REFUSAL")
                                )
                            }
                        },
                    };
                    let (st, f) = random_step(st);
                    self.rand_state.insert(node.untyped(), st);
                    self.emit(
                        node.untyped(),
                        OutletIdx::new(0),
                        &[MAtom::F(f)],
                        cur,
                        ops,
                        depth,
                    )?;
                    Ok(true)
                }
                1 => {
                    if let Some(MAtom::F(f)) = msg.first() {
                        let s = random_seed_of(*f).ok_or_else(|| {
                            cerr::<Diag>(n, RANDOM_SEED_RANGE_REFUSAL)
                                .id("RANDOM_SEED_RANGE_REFUSAL")
                                .code(Code::HvccUndefined)
                        })?;
                        self.rand_state.insert(node.untyped(), s);
                    }
                    Ok(true)
                }
                _ => Err(
                    cerr::<Diag>(n, &format!("`__random` has no inlet {}", inlet))
                        .code(Code::HvccPort),
                ),
            }
        } else if nm == PD_RANDOM {
            // Pd's `random` (x_misc.c:57-89, `pdrandom.rs`). Its state starts at the
            // box's `random_seed_map` entry (every box has one in the pd modes), its range at the creation arg.
            let pm: Vec<PdAtom<f32>> = msg.iter().map(pd_atom_of).collect();
            let st0 = match self.rand_state.get(&node.untyped()) {
                Some(s) => *s,
                None => match self
                    .syn_origin
                    .get(&node.untyped())
                    .and_then(|o| self.rand_init.get(&o.0))
                {
                    Some(s) => *s,
                    None => return Err(cerr(n, "internal: a pd-mode `random` without its state")),
                },
            };
            let f0 = *self
                .pd_rand_f
                .get(&node.untyped())
                .unwrap_or(&(num(0) as f32));
            match pd_random_msg(inlet, &pm, 0.0f32) {
                PdRandomMsg::Draw(f) => {
                    let f = f.unwrap_or(f0);
                    let (st, v) = pd_random_step(st0, f);
                    self.rand_state.insert(node.untyped(), st);
                    self.pd_rand_f.insert(node.untyped(), f);
                    self.emit(
                        node.untyped(),
                        OutletIdx::new(0),
                        &[MAtom::F(v)],
                        cur,
                        ops,
                        depth,
                    )?;
                }
                PdRandomMsg::Seed(f) => {
                    self.rand_state.insert(node.untyped(), pd_random_seed_of(f));
                }
                PdRandomMsg::SetRange(f) => {
                    self.pd_rand_f.insert(node.untyped(), f);
                }
                PdRandomMsg::Ignore => {}
            }
            Ok(true)
        } else if nm == PD_UNTIL {
            self.pd_until(n, inlet, msg, ops, depth)?;
            Ok(true)
        } else {
            Err(cerr(n, "unknown heavy primitive"))
        }
    }

    /// Pd's `until` ([`PD_UNTIL`], `x_connective.c:1235-1251`) on the static loadbang schedule. Inlet 0: a float
    /// sets `x_run` and `x_count` (negative -> 0, truncated to an int), a bang sets `x_count` to -1 (no count: it
    /// runs until stopped); then, while `x_run` and `x_count` is nonzero, `x_count` is decremented and the outlet
    /// banged. A bang into inlet 1 clears `x_run`. The loop is Pd's `while`: each round is sent at this message's
    /// depth, and `x_run` / `x_count` are read again after it, so a stop or a new count from the round's own
    /// messages (a `[sel]` into the right inlet, the outlet fed back into the left inlet) acts as in Pd. They are
    /// kept under the primitive's node in `if_k` (`x_run`) and `var_val` (`x_count`, exact as an `f32` below
    /// [`PD_UNTIL_MAX_ROUNDS`]).
    ///
    /// A loop the static schedule cannot finish is refused by the user's `until`, never run on: a count above
    /// [`PD_UNTIL_MAX_ROUNDS`], a bang not stopped within that many rounds, and a loop whose rounds need more than
    /// [`MAX_SENDS`] messages (Pd's count named where it is known). So is a message Pd posts an error for: a
    /// symbol, a list of two or more atoms (`obj_list` sends the rest into the right inlet, a `bang` inlet), and
    /// anything but a bang into the right inlet.
    fn pd_until(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let org = self
            .syn_origin
            .get(&node.untyped())
            .map_or(node, |o| NodeId::from_untyped(o.0));
        let refuse =
            |why: String| diag!("control: `until` (node {}): {}", org, why).at_node(org, "until");
        if inlet == InletIdx::new(1) {
            if !matches!(msg, [MAtom::Bang]) {
                return Err(refuse(PD_UNTIL_RIGHT_REFUSAL.to_string()).code(Code::NoMethod));
            }
            self.if_k.insert(node.untyped(), false);
            return Ok(());
        }
        let atoms = pd_list_floats(msg).ok_or_else(|| {
            refuse(PD_UNTIL_SYMBOL_REFUSAL.to_string()).code(Code::StaticSchedule)
        })?;
        let count: f32 = match atoms.as_slice() {
            [] => -1.0,
            [MAtom::F(f)] if !f.is_finite() => {
                return Err(refuse(format!(
                    "a count of {} (Pd's int conversion of it is undefined) is not modelled by the static \
                     loadbang schedule",
                    f
                ))
                .code(Code::StaticSchedule))
            }
            [MAtom::F(f)] => f.max(0.0).trunc(),
            _ => return Err(refuse(PD_UNTIL_LIST_REFUSAL.to_string()).code(Code::NoMethod)),
        };
        if count > PD_UNTIL_MAX_ROUNDS as f32 {
            return Err(refuse(format!(
                "a count of {} rounds (Pd bangs the outlet {} times) is more than the {} rounds the static \
                 loadbang schedule runs",
                count, count, PD_UNTIL_MAX_ROUNDS
            ))
            .code(Code::BadArgument));
        }
        self.if_k.insert(node.untyped(), true);
        self.var_val.insert(node.untyped(), count);
        let mut rounds = 0usize;
        while self.if_k.get(&node.untyped()) == Some(&true)
            && self.var_val.get(&node.untyped()).is_some_and(|c| *c != 0.0)
        {
            if rounds == PD_UNTIL_MAX_ROUNDS {
                return Err(refuse(format!(
                    "a bang whose loop no bang into the right inlet stops within {} rounds is not supported by \
                     the static loadbang schedule (Pd loops until that bang; never stopped, Pd hangs)",
                    PD_UNTIL_MAX_ROUNDS
                ))
                .code(Code::MessageLoop));
            }
            rounds += 1;
            let c = self.var_val[&node.untyped()];
            self.var_val.insert(node.untyped(), c - 1.0);
            if let Err(e) = self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::Bang],
                None,
                ops,
                depth,
            ) {
                if !e.is("SENDS_BLOWUP") {
                    return Err(e);
                }
                return Err(if count < 0.0 {
                    refuse(format!(
                        "a bang whose loop no bang into the right inlet stops within {} control messages at \
                         compile time (round {}) is not supported by the static loadbang schedule (Pd loops until \
                         that bang; never stopped, Pd hangs)",
                        MAX_SENDS, rounds
                    ))
                    .code(Code::MessageLoop)
                } else {
                    refuse(format!(
                        "a count of {} rounds (Pd bangs the outlet {} times) needs more than {} control messages \
                         at compile time (round {}): not supported by the static loadbang schedule",
                        count, count, MAX_SENDS, rounds
                    ))
                });
            }
        }
        Ok(())
    }

    /// A message into `node`'s `inlet`: the dispatcher. Its checks (the depth and message-count refusals, the pd
    /// modes' entry posts and refusals), the primitives, then one test per object family in the order the single
    /// function tested its arms, each calling the family function that holds those arms unchanged
    /// (docs/ARCHITECTURE.md 1.3); `send_value_obj` re-tests its own arms in file order and ends in `unreachable!`.
    fn send_inner(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let n = self.node(node)?;
        if depth > MAX_DEPTH_SIM {
            return Err(self.sim_depth_err(n));
        }
        self.sends += 1;
        if self.sends > MAX_SENDS {
            return Err(cerr::<Diag>(
                n,
                &format!("more than {} {} is not supported", MAX_SENDS, SENDS_BLOWUP),
            )
            .id("SENDS_BLOWUP"));
        }
        let one;
        let msg = match pd_list_float(
            self.patch.compat.rules().message_rules() == MessageRules::Pd,
            n,
            msg,
        ) {
            Some(v) => {
                one = [MAtom::F(v)];
                &one[..]
            }
            None => msg,
        };
        let typed;
        let msg = match pd_typed_msg(
            self.patch.compat.rules().message_rules() == MessageRules::Pd,
            msg,
        ) {
            Some(m) => {
                typed = m;
                &typed[..]
            }
            None => msg,
        };
        if self.send_pd_entry(node, inlet, msg, cur, ops, depth)? {
            return Ok(());
        }
        if self.prim(n, inlet, msg, cur, ops, depth)? {
            return Ok(());
        }
        if super::host::is_pd_listbox(n) {
            return self.pd_listbox(n, inlet, msg, cur, ops, depth);
        }
        if let Some(rd) = super::soundfiler::EmbeddedRead::of(n) {
            return self.send_embedded_read(n, node, rd, cur, ops, depth);
        }
        let pd = self.patch.compat.rules().expr_dialect() == ExprDialect::PdVexp;
        if n.kind == NodeKind::Object
            && (is_expr_obj(n)
                || binop_of_mode(&n.name, pd).is_some()
                || unop_of_mode(&n.name, pd).is_some()
                || float_obj_value(n).is_some()
                || is_bang_obj(n))
        {
            return self.send_value_obj(node, inlet, msg, cur, ops, depth);
        }
        if n.kind == NodeKind::Placeholder && n.name == "msg" {
            return self.send_msg_box(node, inlet, msg, cur, ops, depth);
        }
        if self.tq.is_some() && self.timed_send(n, inlet, msg, depth)? {
            return Ok(());
        }
        match n.name.as_str() {
            "line" if self.line_static => {
                self.pd_line_send(n, NodeId::from_untyped(node), inlet, msg, cur, ops, depth)
            }
            "t" | "trigger" if pd => self.pd_trigger(n, msg, cur, ops, depth),
            "t" | "trigger" => self.send_trigger(n, node, msg, cur, ops, depth),
            "s" | "send" => self.send_bus(n, node, msg, cur, ops, depth),
            "del" | "delay" => self.send_del(n, node, inlet, msg, cur, ops),
            "line~" => self.send_line_tilde(n, node, inlet, msg, ops),
            "phasor~" => self.send_phasor(n, node, inlet, msg, ops),
            "sig~" => self.send_sig(node, inlet, msg, ops),
            "osc~" => self.send_osc(n, node, inlet, msg, ops),
            "print" => self.send_print(n, inlet, msg, cur, ops),
            pdlang_front::pdtree::elsedollsym::DOLLSYM_CLASS if pd => {
                self.pd_else_dollsym(n, msg, cur, ops, depth)
            }
            "fudiformat" | "fudiparse" if pd => self.pd_fudi(n, msg, cur, ops, depth),
            "oscformat" | "oscparse" if pd => self.pd_osc(n, inlet, msg, cur, ops, depth),
            "value" | "v" | PD_VCOMMON if self.pd_static() => {
                self.pd_value_send(n, node, inlet, msg, cur, ops, depth)
            }
            _ => Err(cerr::<Diag>(
                n,
                "receives a control message but is not a supported control target (msg, t, \
                 del, line~, phasor~)",
            )
            .code(Code::ControlTarget)),
        }
    }

    /// The refusal of a send past [`MAX_DEPTH_SIM`] levels: a loop's when the send path holds a node twice, the
    /// depth's otherwise.
    fn sim_depth_err(&self, n: &Node) -> Diag {
        // a loop re-enters an object whose send is still in progress; a deep chain passes each object once
        let sim = self as *const Self as usize;
        let looped = SEND_PATH.with(|p| {
            let mut nodes: Vec<usize> = p
                .borrow()
                .iter()
                .filter(|&&(s, _)| s == sim)
                .map(|&(_, k)| k)
                .collect();
            let all = nodes.len();
            nodes.sort_unstable();
            nodes.dedup();
            nodes.len() < all
        });
        if looped {
            cerr::<Diag>(n, SIM_LOOP_REFUSAL).code(Code::MessageLoop)
        } else {
            cerr(n, &sim_depth_refusal())
        }
    }

    /// The pd modes' checks before the primitives: a further inlet's method by name, a bang into a class with no
    /// bang method, a lifted class's refusals and a symbol into a box not ready for one. `Ok(true)`: the message was
    /// taken (sent on or posted).
    fn send_pd_entry(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<bool, Diag> {
        let n = self.node(node)?;
        // A further inlet's method sent by name into the left inlet (`[ft1 20(` into `delay`) is that inlet's message.
        if inlet == InletIdx::new(0)
            && n.kind == NodeKind::Object
            && self.patch.compat.rules().message_rules() == MessageRules::Pd
        {
            match super::msg::pd_inlet_method_m(&n.name, msg) {
                Some(Ok(m)) => {
                    return self
                        .send_inner(node, InletIdx::new(1), &[m], cur, ops, depth)
                        .map(|()| true)
                }
                // A lone `ft1` or a symbol argument: Pd's "bad arguments" post, nothing sent.
                Some(Err(words)) => return self.pd_badarg_post(n, words, cur, ops).map(|()| true),
                None => {}
            }
        }
        // A bang into a pd-mode class with no bang method whose expansion would pass it on (`moses`): Pd's post.
        if inlet == InletIdx::new(0)
            && matches!(msg.first(), Some(MAtom::Bang))
            && self.patch.compat.rules().message_rules() == MessageRules::Pd
        {
            if let Some((_, c)) = self.syn_origin.get(&node) {
                if pd_no_bang_entry(c, &n.name) {
                    let c = c.clone();
                    return self.pd_bang_post(n, &c, cur, ops).map(|()| true);
                }
            }
        }
        if self.in_lifted(node) {
            // A lifted class reached from a scheduled dispatch an instant that does not fold it (`folds_at`): the
            // primitives' own refusal, given here for every node of the expansion, its binops and triggers too.
            if !self.folds_at(cur) {
                return Err(cerr::<Diag>(n, VALUE_DEL_REFUSAL).code(Code::StaticSchedule));
            }
            if let Some(class) = self.pd_float_nomethod_class(node, inlet, msg) {
                let sel = sym_of(&msg[0]).unwrap_or_default().to_string();
                return self
                    .pd_nomethod_post(n, class, &sel, cur, ops)
                    .map(|()| true);
            }
            if let Some(why) = self.lifted_input_refusal(node, inlet, msg) {
                return Err(super::coded_as(cerr(n, why.text()), &why));
            }
        }
        // A `symbol` message into the left inlet of a pd-mode arithmetic box (src/x_arithmetic.c: its classes have a
        // bang and a float method only, so `pd_defaultsymbol` calls the default anything method): Pd's
        // `<class>: no method for 'symbol'` post, and nothing is sent.
        if self.pd_static()
            && inlet == InletIdx::new(0)
            && !self.syn_origin.contains_key(&node)
            && n.kind == NodeKind::Object
            && PD_ARITH_CLASSES.contains(&n.name.as_str())
            && matches!(msg.first(), Some(MAtom::Sym(s)) if s == "symbol")
        {
            let class = n.name.clone();
            return self
                .pd_nomethod_post(n, &class, "symbol", cur, ops)
                .map(|()| true);
        }
        // A symbol, or a selector the inlet has no method for, from a value object into an `osc~` / `phasor~` the
        // schedule drives (`unpack`'s symbol slot): the inlet's or the class's error post
        // (`desugar::pd_sig_inlet_wrong_post`), and nothing is set.
        if self.pd_static()
            && n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "osc~" | "phasor~")
        {
            let sel = match msg {
                [MAtom::Sym(s), ..] if s != "list" && s != "float" && s != "bang" => {
                    Some(s.as_str())
                }
                _ => None,
            };
            if let Some(line) =
                sel.and_then(|s| super::desugar::pd_sig_inlet_wrong_post(n, inlet, s))
            {
                let words = line.split(' ').map(str::to_string).collect();
                let refusal = diag!(
                    "a message into `{}` from a scheduled del bang (vanilla Pd posts \"{}\" at that time) is not \
                     modelled by the static schedule",
                    n.name, line
                ).code(Code::NoMethod);
                return self
                    .pd_error_post(n, words, refusal, cur, ops)
                    .map(|()| true);
            }
        }
        if self.pd_static()
            && pd_has_sym(msg)
            && !pd_sym_ready(n)
            && self.pd_value_method_s(node, inlet, msg).is_none()
        {
            let class = self
                .syn_origin
                .get(&node)
                .map_or(n.name.as_str(), |(_, c)| c.as_str());
            return Err(cerr::<Diag>(n, &pd_sym_sink_refusal(class)).code(Code::SymbolValue));
        }
        Ok(false)
    }

    /// An embedded `soundfiler read` (soundfiler.rs): Pd's posts, then the info list, then the frames.
    fn send_embedded_read(
        &mut self,
        n: &'a Node,
        node: usize,
        rd: super::soundfiler::EmbeddedRead,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        if cur.is_some() {
            return Err(
                cerr::<Diag>(n, super::soundfiler::SF_RUNTIME_REFUSAL).code(Code::Soundfiler)
            );
        }
        for (label, words) in rd.posts {
            ops.push(CtlOp::Print {
                label,
                atoms: words.into_iter().map(MAtom::Sym).collect(),
            });
        }
        let mut info: Vec<MAtom> = rd.info.iter().map(|v| MAtom::F(*v as f32)).collect();
        info.push(MAtom::Sym(rd.endian));
        self.emit(node, OutletIdx::new(1), &info, cur, ops, depth)?;
        self.emit(
            node,
            OutletIdx::new(0),
            &[MAtom::F(rd.frames as f32)],
            cur,
            ops,
            depth,
        )
    }

    /// The value objects: a control `expr`, the control binops and unops, `float` and `bang`.
    fn send_value_obj(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let n = self.node(node)?;
        if is_expr_obj(n) {
            return self.expr_obj(n, inlet, msg, cur, ops, depth);
        }
        let pd = self.patch.compat.rules().arith_rules() == ArithRules::PdArithmetic;
        if let Some(op) = binop_of_mode(&n.name, pd) {
            return self.binop(n, op, inlet, msg, cur, ops, depth);
        }
        if let Some(op) = unop_of_mode(&n.name, pd) {
            return self.unop(n, op, inlet, msg, cur, ops, depth);
        }
        if let Some(v) = float_obj_value(n) {
            return self.float_var(n, v, inlet, msg, cur, ops, depth);
        }
        if is_bang_obj(n) {
            // `HV_CAST_BANG`: any message on its one inlet becomes a bang.
            if inlet != InletIdx::new(0) {
                return Err(cerr(
                    n,
                    &format!("`bang` has one inlet (no inlet {})", inlet),
                ));
            }
            return self.emit(node, OutletIdx::new(0), &[MAtom::Bang], cur, ops, depth);
        }
        unreachable!("send_value_obj: not a value object")
    }

    /// A message box: its pd-mode methods and `set` contents, each `;`-free part of a box a `;` split, or its body,
    /// the `$k` from the incoming message.
    fn send_msg_box(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let n = self.node(node)?;
        let pd = self.pd_static();
        let allow = pd
            || self.print_only.contains(&node)
            || super::msg::pd_list_float_box(self.patch, &self.out, n);
        if pd {
            if self.pd_msg_method(n, node, inlet, msg)? {
                return Ok(());
            }
            if let Some(atoms) = self.msg_set.get(&node).cloned() {
                // A box `set` emptied sends nothing (`binbuf_eval` of an empty binbuf).
                if atoms.is_empty() {
                    return Ok(());
                }
                let m = pd_box_msg(atoms);
                if super::msg::pd_float_badarg(&m) {
                    let words = super::msg::pd_badarg_words(super::msg::PD_MSG_RESPONDER, "float");
                    return self.pd_badarg_post(n, words, cur, ops);
                }
                let m = super::msg::pd_responder_cut(m);
                return self.emit(node, OutletIdx::new(0), &m, cur, ops, depth);
            }
        }
        // Pd's `message_*` methods hand `binbuf_eval` the atoms without the selector, and `message_bang` none, on
        // the static schedule and the timed path alike: a `symbol`, `list` or other selector message reaches the
        // timed path too (a `[symbol foo]`, `[list foo(` or `[foo 7(` after a scheduled `delay`).
        let args;
        let msg: &[MAtom] = if self.patch.compat.rules().message_rules() == MessageRules::Pd {
            args = pd_dollar_args(msg);
            &args
        } else {
            msg
        };
        if let Some(org) = self.seq_origin.get(&node).copied() {
            // hvcc's `cMsg_*_sendMessage` builds and sends each local
            // part in order (ControlMessage.get_C_impl: per part
            // `msg_init(m, len, msg_getTimestamp(n))`, `msg_setElementToFrom(m,
            // i, n, k-1)` for `$k`, then every receiver), at an instant that folds
            // it (`folds_at`: the loadbang instant; a scheduled dispatch in the pd modes'
            // lifted build).
            let on = self.node(org)?;
            if !self.folds_at(cur) {
                return Err(cerr::<Diag>(on, SEQ_REFUSAL).code(Code::StaticSchedule));
            }
            for part in super::msg::split_msg_in(self.patch.compat, n)?.local {
                if self.pd_box_float_badarg(on, &part, msg, cur, ops)? {
                    continue;
                }
                let body =
                    super::msg::parse_msg_tokens_pd(self.patch.compat, on, &part, allow, pd)?;
                let (mut m, past) = substitute(
                    on,
                    &body,
                    msg,
                    self.patch.compat.rules().message_rules() == MessageRules::Pd,
                )?;
                self.pd_range_posts(on, msg.len(), past, cur, ops)?;
                if pd {
                    m = pd_box_msg(m);
                }
                if self.patch.compat.rules().message_rules() == MessageRules::Pd {
                    m = super::msg::pd_responder_cut(m);
                }
                self.emit(node, OutletIdx::new(0), &m, cur, ops, depth)?;
            }
            return Ok(());
        }
        if super::dollsym::pd_dollsym_dest(n).is_none()
            && self.pd_box_float_badarg(n, &n.body, msg, cur, ops)?
        {
            return Ok(());
        }
        let body = super::msg::parse_msg_body_pd(self.patch.compat, n, allow, pd)?;
        let (mut m, past) = substitute(
            n,
            &body,
            msg,
            self.patch.compat.rules().message_rules() == MessageRules::Pd,
        )?;
        self.pd_range_posts(n, msg.len(), past, cur, ops)?;
        if m.is_empty() {
            // libpd / pdlang mode: any message into an empty box is `binbuf_eval` of an empty binbuf
            // (src/g_text.c `message_bang` / `message_float` / `message_list`, src/m_binbuf.c): nothing is
            // sent and nothing posted.
            if self.patch.compat.rules().message_rules() == MessageRules::Pd {
                return Ok(());
            }
            return Err(cerr(n, "an empty message box is not supported"));
        }
        if pd {
            m = pd_box_msg(m);
        }
        if let Some(pat) = super::dollsym::pd_dollsym_dest(n) {
            return self.pd_dollsym_send(n, node, pat, msg, &m, cur, ops, depth);
        }
        // Pd's responder sends only the atoms its method takes (the static schedule and the timed path).
        if self.patch.compat.rules().message_rules() == MessageRules::Pd {
            m = super::msg::pd_responder_cut(m);
        }
        self.emit(node, OutletIdx::new(0), &m, cur, ops, depth)
    }

    /// libpd / pdlang mode, on the static schedule and the timed path: is message box `n`'s message `toks`, its `$k`
    /// read from `args`, a `float` message Pd's responder drops ([`super::msg::pd_float_badarg`])? Then its `$k`
    /// range posts and Pd's `badarg` post are made ([`Self::pd_badarg_post`]) and the caller sends nothing. The
    /// tokens are read with symbols allowed, so a box whose symbol atom the schedule takes nowhere else is dropped
    /// as Pd drops it; a message the read or the substitution refuses is left to the caller's own read.
    fn pd_box_float_badarg(
        &mut self,
        n: &Node,
        toks: &[String],
        args: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<bool, Diag> {
        if self.patch.compat.rules().message_rules() == MessageRules::Hvcc
            || toks.len() < 2
            || toks[0] != "float"
        {
            return Ok(false);
        }
        let pd = self.pd_static();
        let Ok(body) = super::msg::parse_msg_tokens_pd(self.patch.compat, n, toks, true, pd) else {
            return Ok(false);
        };
        let Ok((m, past)) = substitute(n, &body, args, true) else {
            return Ok(false);
        };
        if !super::msg::pd_float_badarg(&m) {
            return Ok(false);
        }
        self.pd_range_posts(n, args.len(), past, cur, ops)?;
        let words = super::msg::pd_badarg_words(super::msg::PD_MSG_RESPONDER, "float");
        self.pd_badarg_post(n, words, cur, ops)?;
        Ok(true)
    }

    /// hvcc mode's `trigger` (the pd modes take [`Self::pd_trigger`]): each outlet right to left, its cast of the
    /// message.
    fn send_trigger(
        &mut self,
        n: &'a Node,
        node: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let casts = if trigger_s_to_print(self.patch, &self.out, n) {
            trigger_casts_s(n)?
        } else {
            trigger_casts(n)?
        };
        for k in (0..casts.len()).rev() {
            match casts[k] {
                Cast::A => self.emit(node, OutletIdx::new(k), msg, cur, ops, depth)?,
                Cast::B => self.emit(node, OutletIdx::new(k), &[MAtom::Bang], cur, ops, depth)?,
                // `trigger_casts` / `trigger_casts_s` never yield `l`.
                Cast::L => unreachable!("send_trigger: an `l` cast in hvcc mode"),
                Cast::F => {
                    if let Some(MAtom::F(v)) = msg.first() {
                        self.emit(node, OutletIdx::new(k), &[MAtom::F(*v)], cur, ops, depth)?;
                    }
                }
                Cast::S => {
                    if let Some(w) = cast_s(msg) {
                        self.emit(node, OutletIdx::new(k), &w, cur, ops, depth)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// `send`: every receiver of the name, in hvcc's order; under libpd / pdlang a table's name also takes Pd's
    /// `garray` methods, between the receivers bound before and after the table.
    fn send_bus(
        &mut self,
        n: &'a Node,
        node: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        // `cSend_*_sendMessage` calls the grouped receiver,
        // which calls every receiver's connections in hvcc's order.
        // The pd modes' lifted build (`line_static`) also routes a send a scheduled dispatch (a `del` bang, a
        // modelled `line`'s grain tick) reaches, `[s NAME]` and a `;` part alike: Pd's `send_float` /
        // `binbuf_eval` call what the name is bound to at once (`pd_typedmess`, src/m_pd.c `bindlist_*`), so
        // the receives take the message at the dispatch's instant, in the order the loadbang instant uses,
        // and what they reach folds there (`folds_at`). A send to a table's name at a dispatch stays
        // refused: the static schedule writes a table's contents at load only.
        if cur.is_some() && !self.line_static {
            return Err(cerr::<Diag>(
                n,
                "a control send reached from a scheduled del bang is not supported (only \
                         the loadbang instant routes control buses)",
            )
            .code(Code::StaticSchedule));
        }
        let rs = self
            .send_name
            .get(&node)
            .and_then(|nm| self.bus.get(nm))
            .cloned()
            .unwrap_or_default();
        if cur.is_some()
            && self
                .send_name
                .get(&node)
                .is_some_and(|nm| self.tables.contains_key(nm))
        {
            return Err(cerr(n, PD_TABLIST_RUNTIME_REFUSAL));
        }
        // Under libpd / pdlang a list sent to a table's name is Pd's
        // `garray_list`, folded into the simulation's copy of the table.
        if self.patch.compat.rules().order_rules() == OrderRules::Pd {
            let nm = self.send_name.get(&node).cloned().unwrap_or_default();
            if self.tables.contains_key(&nm) {
                // Pd's bind order (docs/DESIGN-control-runtime.md, "A name bound by a table and receives"):
                // the receivers created after the table first, then the table's method, then the rest. A
                // table whose place is not known keeps the receivers' order, and a write to it is refused.
                let split = if rs.is_empty() {
                    Some(0)
                } else {
                    let key = |i: usize| super::plan::pd_bind_serial(self.patch, i);
                    super::plan::pd_table_bind_split(self.patch, &nm, &rs, key)
                };
                let unordered = split.is_none();
                let k = split.unwrap_or(0);
                for r in &rs[..k] {
                    self.emit(*r, OutletIdx::new(0), msg, cur, ops, depth)?;
                }
                self.send_garray_method(n, &nm, msg, unordered)?;
                if let Some((first, vals)) = pd_table_list_atoms(msg) {
                    if unordered {
                        return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
                    }
                    let t = self.tables.get_mut(&nm).expect("table");
                    pd_garray_list(t, first, &vals).map_err(|w| cerr::<Diag>(n, w))?;
                }
                for r in &rs[k..] {
                    self.emit(*r, OutletIdx::new(0), msg, cur, ops, depth)?;
                }
                return Ok(());
            }
        }
        for r in rs {
            self.emit(r, OutletIdx::new(0), msg, cur, ops, depth)?;
        }
        Ok(())
    }

    /// Pd's other `garray` methods into the table `nm` (prims.rs, "Pd's `garray` method messages"): a load-time
    /// `const [g]` sets every point, a load-time `normalize [f]` scales them (`pd_garray_normalize`); any other
    /// selector into a table something reads is refused. `unordered`: the table's place among the name's receivers
    /// is not known, so a write to it is refused.
    fn send_garray_method(
        &mut self,
        n: &Node,
        nm: &str,
        msg: &[MAtom],
        unordered: bool,
    ) -> Result<(), Diag> {
        let (sel, args) = match msg {
            [MAtom::Sym(sel), args @ ..] => (sel, args),
            _ => return Ok(()),
        };
        if matches!(sel.as_str(), "list" | "float" | "bang" | "symbol") {
            return Ok(());
        }
        if sel == "normalize" {
            if pd_table_read(self.patch, nm) {
                let f = match args {
                    [] => 0.0,
                    [MAtom::F(f)] => *f,
                    _ => {
                        return Err(cerr::<Diag>(n, &super::pd_normalize_arg_refusal(nm))
                            .code(Code::GarrayMethod))
                    }
                };
                if unordered {
                    return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
                }
                let t = self.tables.get_mut(nm).expect("table");
                super::pd_garray_normalize(t, f);
            }
        } else if sel != "const" {
            if pd_table_read(self.patch, nm) {
                let fs: Vec<Option<f32>> = args
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => Some(*f),
                        _ => None,
                    })
                    .collect();
                return Err(cerr::<Diag>(n, &super::pd_garray_refusal_of(sel, nm, &fs))
                    .code(Code::GarrayMethod));
            }
        } else {
            if unordered {
                return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
            }
            let g = match args {
                [] => 0.0,
                [MAtom::F(g)] => *g,
                _ => return Err(cerr(n, PD_TABCONST_ARG_REFUSAL)),
            };
            let t = self.tables.get_mut(nm).expect("table");
            t.iter_mut().for_each(|p| *p = g);
        }
        Ok(())
    }

    /// `delay`: a bang (or a float, its new time) schedules one dispatch and cancels the pending one, `stop`
    /// cancels; a float on inlet 1 sets the time. A `del` reached from two scheduled instants is refused unless one
    /// of them is a modelled `line`'s grain tick (the line build fires them in Pd's order). In the pd
    /// modes a `symbol` message into inlet 0 is Pd's post and changes nothing ([`pd_no_symbol_class`]).
    fn send_del(
        &mut self,
        n: &'a Node,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let pd = self.patch.compat.rules().message_rules() == MessageRules::Pd;
        if pd
            && inlet == InletIdx::new(0)
            && matches!(msg.first(), Some(MAtom::Sym(s)) if s == "symbol")
        {
            return self.pd_nomethod_post(n, "delay", "symbol", cur, ops);
        }
        let (init_ms, unit) = del_args(self.patch, n)?;
        // On the build that models a control `line` (`line_static`) the plan fires every dispatch in Pd's order, so
        // a del a line's grain tick reaches may be reached from another instant too (each tick, the loadbang, a del
        // bang): its state passes from one to the next as Pd's does. The new instant becomes the owner, so a del
        // re-armed from its own or another del's bangs alone stays refused.
        let tick_shared = self.line_static
            && (self.at_line_tick(cur)
                || self
                    .dels
                    .get(&node)
                    .and_then(|s| s.owner)
                    .is_some_and(|o| self.at_line_tick(o)));
        let st = self.dels.entry(node).or_insert_with(|| DelSt {
            ms: init_ms,
            unit,
            ..DelSt::default()
        });
        match st.owner {
            None => st.owner = Some(cur),
            Some(o) if o == cur => {}
            Some(_) if tick_shared => st.owner = Some(cur),
            Some(_) => {
                return Err(cerr::<Diag>(
                    n,
                    "a del reached from more than one scheduled instant (a self-\
                             retriggering del / metro-like loop, or a del re-armed by a later \
                             del) is outside the static schedule",
                )
                .code(Code::MessageLoop))
            }
        }
        match inlet.index() {
            1 => {
                if let Some(MAtom::F(v)) = msg.first() {
                    st.ms = *v;
                }
                Ok(())
            }
            0 => {
                // hvcc mode: delay.pd's `__switchcase stop` skips a leading `symbol` (`[symbol stop(` takes the
                // stop case); a lone `symbol` is refused. The pd modes: Pd's `stop` method only.
                let stop = del_is_stop(n, msg, pd)?;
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
                let (ms, unit) = (st.ms, st.unit);
                let dfs = self.next_dfs.entry(cur).or_insert(0);
                let d = Dispatch {
                    parent: cur,
                    dfs: *dfs,
                    del_node: NodeId::from_untyped(node),
                    ms,
                    unit,
                    ops: Vec::new(),
                };
                *dfs += 1;
                self.disp.push((d, false));
                let id = self.disp.len() - 1;
                self.dels.get_mut(&node).expect("del state").pending = Some(id);
                let cap = if self.pd_lines.is_empty() {
                    MAX_DISPATCHES
                } else {
                    MAX_LINE_DISPATCHES
                };
                if self.disp.len() > cap * 4 {
                    return Err(cerr(n, "too many scheduled del bangs"));
                }
                Ok(())
            }
            _ => Err(cerr(n, &format!("del inlet {} is not supported", inlet))),
        }
    }

    /// `line~`: the pd modes' ramp (`pd_line_tilde`), hvcc's `sLine_onMessage` otherwise.
    fn send_line_tilde(
        &mut self,
        n: &Node,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        if inlet > InletIdx::new(1) {
            return Err(
                cerr::<Diag>(n, &format!("line~ has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        if self.patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
            return self.pd_line_tilde(NodeId::from_untyped(node), inlet, msg, ops);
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

    /// `phasor~`: a float on inlet 0 sets a control phasor's frequency, one on inlet 1 its phase.
    fn send_phasor(
        &mut self,
        n: &Node,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let mode = *self
            .phasor_mode
            .get(&node)
            .expect("phasor~ with an edge has a mode");
        let v = match msg.first() {
            Some(MAtom::F(v)) => *v,
            _ => return Ok(()), // msg_isFloat false: ignored
        };
        match (inlet.index(), mode) {
            (1, _) => {
                // hvcc mode lowers every phase (phase 0 where hvcc's C is undefined, `phasor_phase_bits`);
                // the pd modes keep the refusal of those.
                if self.patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
                    && !phasor_phase_defined(v)
                {
                    return Err(cerr::<Diag>(
                        n,
                        &format!(
                            "phase {} wraps to a value whose (uint32)(p * 2^32) is \
                                     undefined in C (non-finite or exactly 1.0)",
                            v
                        ),
                    )
                    .code(Code::HvccUndefined));
                }
                let phase = phasor_phase_bits(v);
                ops.push(CtlOp::PhasorPhase { node, phase });
            }
            (0, PhasorMode::Control) => ops.push(CtlOp::PhasorFreq { node, f: v }),
            (0, PhasorMode::Signal) => unreachable!("rejected by validate"),
            _ => {
                return Err(cerr::<Diag>(n, &format!("phasor~ has no inlet {}", inlet))
                    .code(Code::HvccPort))
            }
        }
        Ok(())
    }

    /// `sig~`: a float sets its value; a filter method's carrier takes the method's value.
    fn send_sig(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        // libpd / pdlang mode: a filter method's carrier (`desugar::pd_sigmeth_inlets`) takes the method's
        // value (a generation carrier the next count), never a float; `bp~`'s take a float on inlet 0 and
        // the methods on inlet 1.
        let role = super::desugar::sigmeth_role(self.patch, NodeId::from_untyped(node))
            .filter(|r| !(r.takes_floats() && inlet == InletIdx::new(0)));
        if let Some(role) = role {
            use super::desugar::{sigmeth_act, sigmeth_next_gen, MethArg, SigMethAct};
            // A box's `stop` word is its own atom (`fexpr~`'s `stop` method).
            let sel = match msg.first() {
                Some(MAtom::Sym(s)) => s.as_str(),
                Some(MAtom::Stop) => "stop",
                _ => return Ok(()),
            };
            let arg = |i: usize| match msg.get(i) {
                None => MethArg::Missing,
                Some(MAtom::F(_)) => MethArg::Num,
                Some(_) => MethArg::Sym,
            };
            let v = match sigmeth_act(role, sel, arg) {
                None => return Ok(()),
                Some(SigMethAct::Const(v)) => v,
                Some(SigMethAct::Arg(i)) => match msg.get(i) {
                    Some(MAtom::F(v)) => *v,
                    _ => unreachable!("sigmeth_act reads a float atom"),
                },
                Some(SigMethAct::Inc) => {
                    let g = self.meth_gen.entry(node).or_insert(0.0);
                    *g = sigmeth_next_gen(*g);
                    *g
                }
            };
            ops.push(CtlOp::SigSet { node, v });
            return Ok(());
        }
        // sVarf_onMessage (HvSignalVar.c:41-45): only a float element 0
        // updates `v` (HV_SIMD_NONE `o->v = k`, :31-32); bang / stop ignored.
        if let Some(MAtom::F(v)) = msg.first() {
            ops.push(CtlOp::SigSet { node, v: *v });
        }
        Ok(())
    }

    /// `osc~` with no signal on inlet 0: a float sets its frequency, one on the phase inlet its phase.
    fn send_osc(
        &mut self,
        n: &Node,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        // libs/pd/osc~.pd: inlet 0 (`-~>`) -> @hv_obj phasor inlet 0, inlet
        // `phase` -> inlet 1; with no signal on inlet 0 it is hvcc's
        // `__phasor_k~f`, so the ops are the control phasor~'s.
        let v = match msg.first() {
            Some(MAtom::F(v)) => *v,
            _ => return Ok(()), // msg_isFloat false: ignored
        };
        match inlet.index() {
            0 => ops.push(CtlOp::PhasorFreq { node, f: v }),
            _ => {
                if self.patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
                    && !phasor_phase_defined(v)
                {
                    return Err(cerr::<Diag>(
                        n,
                        &format!(
                            "osc~ phase {} wraps to a value whose (uint32)(p * 2^32) \
                                     is undefined in C (non-finite or exactly 1.0)",
                            v
                        ),
                    )
                    .code(Code::HvccUndefined));
                }
                let phase = phasor_phase_bits(v);
                ops.push(CtlOp::PhasorPhase { node, phase });
            }
        }
        Ok(())
    }

    /// `print`: the message as a print op at the loadbang instant, or at a scheduled dispatch's on the build that
    /// models the lifted classes.
    fn send_print(
        &mut self,
        n: &Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        // libpd / pdlang mode, on the build that models the lifted classes (the one a patch no route
        // takes gets): a print a scheduled dispatch reaches (a `del` bang, a control `line`'s grain tick)
        // is an op of that dispatch, printed at the dispatch's Pd time as Pd's print is. Every earlier
        // build keeps the refusal, so a patch another route takes keeps it; hvcc mode keeps it too.
        if cur.is_some() && !(self.line_static && self.pd_static()) {
            return Err(cerr::<Diag>(
                n,
                "a `print` reached from a scheduled del bang is not supported (only the \
                         loadbang instant is printed; its runtime timestamp is not modelled)",
            )
            .code(Code::StaticSchedule));
        }
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("print has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        let atoms = if self.patch.compat.rules().host_rules() == HostRules::Pd {
            // Pd's print writes each atom after the first with `atom_string`, which quotes a symbol's `;` `,` `\`,
            // space and `$` before a digit.
            let mut m = pd_print_msg(msg.to_vec());
            for a in m.iter_mut().skip(1) {
                if hash_atom(a).is_none() {
                    if let MAtom::Sym(s) = a {
                        *s = fudi::print_sym_text(s);
                    }
                }
            }
            m
        } else {
            msg.to_vec()
        };
        ops.push(CtlOp::Print {
            label: print_label(n)?,
            atoms,
        });
        Ok(())
    }

    /// A message into a named `value` / `v` box or a name's `vcommon` (src/x_connective.c at f009fd8d), on the pd
    /// modes' build that models the lifted classes (`observable_values` keeps the boxes only there): one float per
    /// name, 0 until a message stores one. A box's bang (or an empty list, `pd_defaultlist`) outputs the name's
    /// float (`value_bang`); a float stores it with no output (`value_float`), and a longer list stores its first
    /// float (`obj_list`: a named box has no further inlet). The `vcommon` (a float sent to the name, Pd's
    /// `vcommon_float`) takes a float or a one-float list. Every other message, which Pd answers with an error post
    /// or a method the schedule does not model (`value_send`, `symbol2`), is refused, so the patch keeps the
    /// run-time queue and its texts.
    #[allow(clippy::too_many_arguments)]
    fn pd_value_send(
        &mut self,
        n: &'a Node,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::desugar::{
            pd_value_or_vcommon_name, PD_VALUE_INLET_REFUSAL, PD_VALUE_SEND_REFUSAL,
            PD_VALUE_SYMBOL_REFUSAL,
        };
        if !self.folds_at(cur) {
            return Err(cerr::<Diag>(n, VALUE_DEL_REFUSAL).code(Code::StaticSchedule));
        }
        let name = pd_value_or_vcommon_name(n)
            .ok_or_else(|| cerr::<Diag>(n, PD_VALUE_SYMBOL_REFUSAL).code(Code::NoMethod))?;
        if inlet != InletIdx::new(0) {
            return Err(cerr(n, PD_VALUE_INLET_REFUSAL));
        }
        let typed = pd_typed_in(msg);
        if n.name == PD_VCOMMON {
            let v = match typed {
                Some(PdTypedIn::Float(v)) => v,
                Some(PdTypedIn::List(a)) => match a.as_slice() {
                    [MAtom::F(v)] => *v,
                    _ => return Err(cerr::<Diag>(n, PD_VCOMMON_MSG_REFUSAL).code(Code::NoMethod)),
                },
                _ => return Err(cerr::<Diag>(n, PD_VCOMMON_MSG_REFUSAL).code(Code::NoMethod)),
            };
            self.pd_values.insert(name, v);
            return Ok(());
        }
        match typed {
            Some(PdTypedIn::Bang) => {
                let v = self.pd_values.get(&name).copied().unwrap_or(0.0);
                self.emit(node, OutletIdx::new(0), &[MAtom::F(v)], cur, ops, depth)
            }
            Some(PdTypedIn::Float(v)) => {
                self.pd_values.insert(name, v);
                Ok(())
            }
            Some(PdTypedIn::List(a)) => match a.first() {
                None => {
                    let v = self.pd_values.get(&name).copied().unwrap_or(0.0);
                    self.emit(node, OutletIdx::new(0), &[MAtom::F(v)], cur, ops, depth)
                }
                Some(MAtom::F(v)) => {
                    self.pd_values.insert(name, *v);
                    Ok(())
                }
                Some(_) => Err(cerr::<Diag>(n, PD_VALUE_SYMBOL_REFUSAL).code(Code::NoMethod)),
            },
            Some(PdTypedIn::Any(s, _)) if s == "send" => Err(cerr(n, PD_VALUE_SEND_REFUSAL)),
            _ => Err(cerr::<Diag>(n, PD_VALUE_SYMBOL_REFUSAL).code(Code::NoMethod)),
        }
    }
}

#[cfg(test)]
#[path = "valstatic_tests.rs"]
mod valstatic_tests;

#[cfg(test)]
#[path = "listsig_tests.rs"]
mod listsig_tests;

/// A message other than a float (or a one-float list) sent to a `value` name: Pd's `vcommon` has a float method only,
/// so it posts "no method"; the static schedule does not model the post.
const PD_VCOMMON_MSG_REFUSAL: &str =
    "a message other than a float sent to a `value` name (vanilla Pd's `vcommon` posts \"no method\") is not \
     modelled by the static loadbang schedule";

/// The value each case of a pd-mode `sel` / `select` / `route` compares a float with, by Pd's `==`
/// (`sel1_float`, `sel2_float`, `route_list`; src/x_connective.c): the box's type is its first argument's
/// (`select_new`, `route_new`), so with a float first argument every case is a float, a symbol case `0`
/// (`atom_getfloatarg`); with a symbol first argument no case matches a float (`None` each).
pub(super) fn pd_float_cases(n: &Node) -> Vec<Option<f32>> {
    let float_box = !matches!(n.args.first(), Some(Arg::Sym(_)));
    n.args
        .iter()
        .map(|a| match a {
            _ if !float_box => None,
            Arg::Num(v) => Some(*v as f32),
            Arg::Sym(_) => Some(0.0),
        })
        .collect()
}

/// The case a float `x` into a pd-mode `sel` / `select` / `route` matches ([`pd_float_cases`]), as libpd's
/// `-ffast-math` build compares: its `==` is `comiss` and `je` alone, true for a NaN operand, so a NaN matches the
/// first case of a float box.
pub(super) fn pd_float_hit(n: &Node, x: f32) -> Option<usize> {
    let cases = pd_float_cases(n);
    if x.is_nan() {
        return cases.first().and_then(|c| c.map(|_| 0));
    }
    cases.iter().position(|c| *c == Some(x))
}

/// A `float` message whose first argument is not a float, sent on by a pd-mode `route` case or `list trim`: each
/// receiver's `pd_typedmess` posts its own `badarg` line, which names the receiver's class.
pub(super) const PD_FLOAT_SEL_BADARG_REFUSAL: &str =
    "a `float` message whose first argument is not a float, sent on by `route` or `list trim` (vanilla Pd's \
     receiver posts \"bad arguments for message 'float'\"), is not modelled";

/// libpd / pdlang mode: the message a `route` case or `list trim` sends on, `m` its atoms selector first. Both send
/// a message led by a symbol with `outlet_anything` (`route_list` / `route_anything`, src/x_connective.c;
/// `list_trim_list`, src/x_list.c at f009fd8d), and the receiver's `pd_typedmess` (src/m_class.c) takes the selector
/// `float` by its float method: `float` alone is the float 0, `float <f> ...` the float `f` (the atoms after it are
/// not read), the message a message box's responder makes of it ([`super::msg::pd_responder_cut`]). A non-float
/// after `float` is the receiver's `badarg` post: refused. Any other message is sent as it is.
pub(super) fn pd_float_sel(n: &Node, m: Vec<MAtom>) -> Result<Vec<MAtom>, Diag> {
    if !matches!(m.first(), Some(MAtom::Sym(s)) if s == "float") {
        return Ok(m);
    }
    if super::msg::pd_float_badarg(&m) {
        return Err(cerr::<Diag>(n, PD_FLOAT_SEL_BADARG_REFUSAL).code(Code::StaticSchedule));
    }
    Ok(super::msg::pd_responder_cut(m))
}

/// Every (node, inlet) a message out of a `__list` (other than `list
/// length`, which outputs a fresh float) can reach through any control path
/// (edges in `#X connect` order, control buses).
pub(super) fn list_fed_inlets(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
) -> HashSet<(usize, InletIdx)> {
    let succ = |node: usize| -> Vec<(usize, InletIdx)> {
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
    let mut seen: HashSet<(usize, InletIdx)> = HashSet::new();
    let mut stack: Vec<(usize, InletIdx)> = Vec::new();
    for n in &patch.nodes {
        if n.name == HV_LIST && !matches!(n.args.first(), Some(Arg::Sym(t)) if t == "length") {
            stack.extend(succ(n.index.untyped()));
        }
    }
    while let Some(x) = stack.pop() {
        if seen.insert(x) {
            stack.extend(succ(x.0));
        }
    }
    seen
}

/// The `msg` / `t` nodes whose EVERY outgoing control edge leads (via
/// further such nodes) to a `print`, with at least one edge — the only places a
/// symbol atom may travel. Least fixpoint, so a message loop is never included.
pub(super) fn print_only_nodes(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
    seq_origin: &HashMap<usize, usize>,
    timed: bool,
) -> HashSet<usize> {
    // On the timed path of a patch with a signal -> control object, `snapshot~` (any
    // message only stores its timestamp [N2]), `threshold~` (inlet 0: always a no-op; inlet 1:
    // `msg_isFloat` [T3]) and `sig~` (`msg_isFloat` [O2]) never pass a symbol on.
    let sigctl = timed && has_sigctl(patch);
    // A control binop is a symbol sink too (`msg_isFloat(m, 0)` false:
    // the message is dropped on either inlet), and it only ever outputs floats.
    let mut good: HashSet<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && (n.name == "print"
                    || binop_of(&n.name).is_some()
                    // `expr` stores only floats (cExpr_onMessage) and outputs floats.
                    || n.name == "expr"
                    // unops drop a symbol (`msg_isFloat(m, 0)` false; exp's
                    // `[min]` and wrap's `__cast_f` too) and `bang` turns it into a bang.
                    || unop_of(&n.name).is_some()
                    || is_bang_obj(n)
                    // `__cast_b` turns a symbol into a bang; `__var` and
                    // `__pack` refuse a symbol at fold time (their inlet 1+ never
                    // forward), so a symbol cannot pass them silently.
                    || n.name == HV_CAST_B
                    || n.name == HV_PACK
                    || n.name == HV_UNUSED_INLET
                    // `list length` outputs only a float.
                    || (n.name == HV_LIST
                        && matches!(n.args.first(), Some(Arg::Sym(t)) if t == "length"))
                    // `del` takes any symbol (`stop` clears, any
                    // other is the default case: a bang), `timer` replaces any message.
                    || (timed && matches!(n.name.as_str(), "del" | "delay" | "timer"))
                    // `__random` outputs a fresh float on inlet 0 (any
                    // message) and ignores a non-float on inlet 1 (`msg_isFloat`).
                    || n.name == HV_RANDOM
                    // Pd's `random` takes `seed` and ignores other symbols; it
                    // outputs only floats.
                    || n.name == PD_RANDOM
                    // A pd-mode `until` refuses a symbol by name (`Sim::pd_until`) and outputs only bangs.
                    || n.name == PD_UNTIL
                    // A pd-mode `list fromsymbol` takes a symbol and outputs only floats.
                    || n.name == PD_LIST_FROMSYM
                    // A pd-mode `fudiformat` takes any message and outputs only floats.
                    || (patch.compat.rules().class_model() == ClassModel::Pd && n.name == "fudiformat")
                    // A pd-mode `oscformat` takes any message and outputs only floats.
                    || (patch.compat.rules().class_model() == ClassModel::Pd && n.name == "oscformat")
                    // `__tabread` drops a non-float on inlet 0 and takes a symbol on
                    // inlet 1 (`set`), outputting only floats; `__tabwrite` takes a symbol on
                    // inlet 2 and never sends; the length source outputs one float.
                    || n.name == HV_TABREAD
                    || n.name == HV_TABWRITE
                    || n.name == HV_TABLEN
                    || (sigctl
                        && (n.name == "sig~" || crate::pdparse::is_sigctl_class(&n.name)))
                    // libpd / pdlang mode: a filter method's carrier (`desugar::pd_sigmeth_inlets`) takes the
                    // method's selector (`Sim`'s `sig~`) and has no control outlet.
                    || (n.name == "sig~"
                        && n.body.first().map(String::as_str) == Some(super::desugar::SIGMETH_TAG)))
        })
        .map(|n| n.index.untyped())
        .collect();
    loop {
        let mut grew = false;
        for n in &patch.nodes {
            // Control sends / receives relay too; a send with no
            // receiver, a receive with no connection and a `,` / `;` box whose
            // local output is unconnected drop the message (vacuously print-only).
            let bus_obj = is_send_obj(n) || is_recv_obj(n);
            // `__var` (forwards a list whose 2nd+ element may be a
            // symbol), `__if`, `__switchcase` and `__slice` forward the message.
            let relay = (n.kind == NodeKind::Placeholder && n.name == "msg")
                || (n.kind == NodeKind::Object && (n.name == "t" || n.name == "trigger"))
                || bus_obj
                || (n.kind == NodeKind::Object
                    && (n.name == HV_VAR
                        || n.name == HV_SYMATOM
                        || n.name == HV_IF
                        || n.name.starts_with(HV_SWITCH)
                        || n.name == HV_SLICE
                        // `__list` forwards (and tags) symbols.
                        || n.name == HV_LIST
                        // A pd-mode `list tosymbol` outputs a symbol.
                        || n.name == PD_LIST_TOSYM
                        // A pd-mode `fudiparse` outputs the messages it reads, symbols among them.
                        || (patch.compat.rules().class_model() == ClassModel::Pd && n.name == "fudiparse")
                        // A pd-mode `oscparse` outputs the address it reads, symbols among it.
                        || (patch.compat.rules().class_model() == ClassModel::Pd && n.name == "oscparse")
                        // `pipe` schedules a copy of the whole
                        // message (`flush` / `clear` are its commands).
                        || (timed && n.name == "pipe")));
            if !relay || good.contains(&n.index.untyped()) {
                continue;
            }
            let dsts = ctl_succ(patch, out, send_name, bus, n.index.untyped());
            let vacuous_ok = bus_obj || seq_origin.contains_key(&n.index.untyped());
            // A non-signal edge out of this node that `out` does not hold (an
            // input-less bng never is a dst; signal edges are refused) cannot
            // exist, so `out` is the node's whole fan-out.
            if (vacuous_ok || !dsts.is_empty()) && dsts.iter().all(|d| good.contains(d)) {
                good.insert(n.index.untyped());
                grew = true;
            }
        }
        if !grew {
            return good;
        }
    }
}

/// The static-path twin of `qsim::pd_binop_qmsg`: a message into a pd-mode binop as Pd's
/// binop methods see it (`list a b ..` -> `a b ..`, an empty list a bang, `float a ..` -> `a`, `bang` a bang).
pub(super) fn pd_binop_msg(msg: &[MAtom]) -> Option<Vec<MAtom>> {
    match msg.first().and_then(sym_of) {
        Some("list") => match msg.get(1) {
            None => Some(vec![MAtom::Bang]),
            Some(MAtom::F(_)) => Some(msg[1..].to_vec()),
            _ => None,
        },
        Some("float") => match msg.get(1) {
            Some(MAtom::F(v)) => Some(vec![MAtom::F(*v)]),
            None => Some(vec![MAtom::F(0.0)]),
            _ => None,
        },
        Some("bang") => Some(vec![MAtom::Bang]),
        _ if msg.is_empty() => None,
        _ => Some(msg.to_vec()),
    }
}

/// The message a libpd / pdlang-mode `[trigger]` runs on for `msg`: Pd's `pd_typedmess` (src/m_class.c lines
/// 1015-1031) calls the float method of a `float` message with its first argument, 0 without one, so a bare
/// `float` is `trigger_float(0)` and `float 3 4` `trigger_float(3)`: the float `0` / `3`. Any other message is
/// unchanged (a `float` whose first argument is a symbol too: Pd posts a bad-arguments error for it).
pub(super) fn pd_trigger_msg(msg: &[MAtom]) -> std::borrow::Cow<'_, [MAtom]> {
    match msg {
        [MAtom::Sym(s)] if s == "float" => vec![MAtom::F(0.0)].into(),
        [MAtom::Sym(s), MAtom::F(v), ..] if s == "float" => vec![MAtom::F(*v)].into(),
        _ => msg.into(),
    }
}

/// What a libpd / pdlang-mode `[trigger]`'s `f` outlet sends for `msg` (Pd 0.56-5
/// x_connective.c). A bang, a float, a `symbol` or a `list` message goes to `trigger_list`, whose float outlet
/// sends `argc ? atom_getfloat(argv) : 0` (a symbol atom gives 0); any other selector goes to
/// `trigger_anything`, which sends nothing from a float outlet (`None`: Pd posts).
pub(super) fn pd_trigger_f(msg: &[MAtom]) -> Option<f32> {
    let first_f = |rest: &[MAtom]| match rest.first() {
        Some(MAtom::F(v)) => *v,
        _ => 0.0,
    };
    match msg.first() {
        None | Some(MAtom::Bang) => Some(0.0),
        Some(MAtom::F(v)) => Some(*v),
        Some(a) => match sym_of(a) {
            Some("bang") => Some(0.0),
            Some("symbol") => Some(0.0),
            Some("list") | Some("float") => Some(first_f(&msg[1..])),
            _ => None,
        },
    }
}

/// The symbol a libpd / pdlang-mode `[trigger]`'s `s` outlet sends for `msg` (src/x_connective.c `trigger_list`:
/// `atom_getsymbol` of the first atom, a float reading `float`, no atom `symbol`; a bare `symbol` message carries
/// the empty symbol, `pd_typedmess`). `None` for a message with another selector (`trigger_anything` posts).
pub(super) fn pd_trigger_s(msg: &[MAtom]) -> Option<MAtom> {
    let first = match msg {
        [] | [MAtom::Bang, ..] => None,
        [MAtom::Sym(s)] if s == "symbol" => Some(MAtom::Sym(String::new())),
        [MAtom::Sym(s), rest @ ..]
            if matches!(s.as_str(), "symbol" | "list" | "float" | "bang") =>
        {
            rest.first().cloned()
        }
        [a, ..] if sym_of(a).is_some() => return None,
        [a, ..] => Some(a.clone()),
    };
    Some(match first {
        None | Some(MAtom::Bang) => MAtom::Sym("symbol".to_string()),
        Some(MAtom::F(_)) => MAtom::Sym("float".to_string()),
        Some(a) => a,
    })
}

/// What a libpd / pdlang-mode `trigger`'s `l` outlet does with `msg` (src/x_connective.c). A bang, a float, a
/// `symbol` message and a list reach `trigger_list` (lines 1039-1062, through `trigger_bang` / `trigger_float` /
/// `trigger_symbol`, lines 1078-1102, as 0 / 1-atom lists), whose `outlet_list` sends the atoms as a list: the
/// message a `[list <atoms>(` box sends ([`pd_box_msg`]): a bang the empty list, `5` the list `5`, `symbol foo`
/// the list `foo`. Any other selector is `trigger_anything` (line 1074).
pub(super) fn pd_trigger_l(msg: &[MAtom]) -> PdTrigL<MAtom> {
    let atoms = match msg {
        [] | [MAtom::Bang, ..] => Vec::new(),
        [MAtom::F(_), ..] => msg.to_vec(),
        [a, rest @ ..] => match sym_of(a) {
            Some("bang") => Vec::new(),
            Some("list") => rest.to_vec(),
            // `pd_typedmess` (src/m_class.c lines 1015-1062): `float` with no argument is 0; `symbol` without a
            // symbol argument the empty symbol.
            Some("float") => match rest.first() {
                None => vec![MAtom::F(0.0)],
                Some(MAtom::F(v)) => vec![MAtom::F(*v)],
                Some(_) => return PdTrigL::BadArg,
            },
            Some("symbol") => match rest.first() {
                Some(x) if is_sym(x) => vec![x.clone()],
                _ => vec![MAtom::Sym(String::new())],
            },
            _ => return PdTrigL::Generic,
        },
    };
    let mut m = vec![MAtom::Sym("list".to_string())];
    m.extend(atoms);
    PdTrigL::List(pd_box_msg(m))
}

/// `sel` / `select` / `route` / `spigot` / `moses` whose output reaches a signal object, on the static loadbang schedule.
#[cfg(test)]
#[path = "simflow_tests.rs"]
mod simflow_tests;

/// A bang into `sel` / `select` in the pd modes: Pd's post, on the static schedule and the run-time queue.
#[cfg(test)]
#[path = "selbang_tests.rs"]
mod selbang_tests;

/// A bang into a class of [`PD_NO_BANG_CLASSES`] in the pd modes: Pd's post on the static schedule.
#[cfg(test)]
#[path = "nomethod_tests.rs"]
mod nomethod_tests;

/// `bang`, `float` and `symbol` with atoms their method does not read, in the pd modes: every box takes the method's
/// form ([`pd_typed_msg`]), on the static schedule, the timed path and the run-time queue.
#[cfg(test)]
#[path = "bangargs_tests.rs"]
mod bangargs_tests;

/// A control send a scheduled dispatch reaches, on the static loadbang schedule in the pd modes.
#[cfg(test)]
#[path = "simdelsend_tests.rs"]
mod simdelsend_tests;

/// The compile-time simulation's depth limit: a deep chain's refusal and a message loop's.
#[cfg(test)]
#[path = "simdepth_tests.rs"]
mod simdepth_tests;

/// `clip`, the six acoustics classes, `change` and `swap` whose output reaches a signal object, on the static
/// loadbang schedule.
#[cfg(test)]
#[path = "simscalar_tests.rs"]
mod simscalar_tests;

/// `pack` and `unpack` with float slots whose output reaches a signal object, on the static loadbang schedule.
#[cfg(test)]
#[path = "simpack_tests.rs"]
mod simpack_tests;

/// `list append` / `prepend` / `split` / `trim` / `length` whose output reaches a signal object, on the static
/// loadbang schedule.
#[cfg(test)]
#[path = "simlist_tests.rs"]
mod simlist_tests;

/// A `float`-led message out of a `route` case or `list trim` in the pd modes, static schedule and queue.
#[cfg(test)]
#[path = "rtfloat_tests.rs"]
mod rtfloat_tests;

/// `list store`'s methods, posts and `send`, `list split`'s point and a `list append` fed back, in the pd modes on
/// the static loadbang schedule.
#[cfg(test)]
#[path = "lstpd_tests.rs"]
mod lstpd_tests;

/// `list store`'s `send` in the pd modes into receives that feed other objects than `print`, on the static loadbang
/// schedule, the timed path and the run-time queue.
#[cfg(test)]
#[path = "lssend_tests.rs"]
mod lssend_tests;

/// Symbol values on the static loadbang schedule in the pd modes: `symbol`, `pack` with symbol slots, message boxes
/// holding symbols, `trigger` and `$k`, lists led by `list` into `print` and `unpack` (symbol slots too), each
/// against libpd's trace.
#[cfg(test)]
#[path = "simsym_tests.rs"]
mod simsym_tests;

/// An abstraction's symbol-holding creation arguments (`list append` / `prepend`, a symbol `sel` / `route` case,
/// `symbol`) reaching a signal object on the pd modes' static schedule, against libpd's trace.
#[cfg(test)]
#[path = "absarg_tests.rs"]
mod absarg_tests;

/// `trigger`'s `l` outlet in the pd modes: casts, the message it sends, static / timed / queue prints vs libpd.
#[cfg(test)]
#[path = "trigl_tests.rs"]
mod trigl_tests;

/// `trigger` in the pd modes on another selector (one post per `f` / `s` / `l` outlet) and on a `float` message,
/// and the timed `print` of a `list` message: static / timed / queue prints vs libpd.
#[cfg(test)]
#[path = "trigany_tests.rs"]
mod trigany_tests;

/// Pd's empty symbol in the pd modes: a bare `symbol` reaches an inlet as `symbol ""` (`print`, `list trim`,
/// `list length`, `route`) on the static schedule and the run-time queue; hvcc mode keeps the bare word.
#[cfg(test)]
#[path = "emptysym_tests.rs"]
mod emptysym_tests;

/// Pd's `route` with symbol arguments in the pd modes (by type and selector) on the static schedule and the
/// run-time queue, against libpd's trace; hvcc mode keeps hvcc's `__switchcase`.
#[cfg(test)]
#[path = "routetype_tests.rs"]
mod routetype_tests;

/// A `sel` / `select` / `route` in the pd modes typed by its first argument, with duplicate cases (the first one
/// matching), and Pd's `no method` post for a selector `select` has no method for, on both paths, against libpd's
/// trace; hvcc mode keeps hvcc's `__switchcase` and its refusal of a duplicate case hash.
#[cfg(test)]
#[path = "selmix_tests.rs"]
mod selmix_tests;

/// A list into a multi-case `sel` / `select` in the pd modes (its first atom; the empty list Pd's bang post) on the
/// run-time queue, the static schedule and the timed path, against libpd's trace; hvcc mode keeps hvcc's
/// `__switchcase`.
#[cfg(test)]
#[path = "sellist_tests.rs"]
mod sellist_tests;

/// A constant symbol-selector message into `route` / `select` with symbol cases on the pd modes' static schedule,
/// against libpd's traces; what stays refused.
#[cfg(test)]
#[path = "symroute_tests.rs"]
mod symroute_tests;

/// A one-atom or empty `list` into a float-only `pack` and a float-case `route` in the pd modes (Pd's `obj_list` and
/// `route_list`) on the static schedule, the timed path and the run-time queue, against libpd's trace; hvcc mode
/// keeps hvcc's `__pack`.
#[cfg(test)]
#[path = "tlist_tests.rs"]
mod tlist_tests;

/// A `float` message box with a symbol argument and a message of the wrong type into `pack` in the pd modes, on the
/// static schedule, the timed path and the run-time queue, against libpd's trace (Pd's posts included).
#[cfg(test)]
#[path = "simmsgtype_tests.rs"]
mod simmsgtype_tests;

/// Pd's `fudiformat` / `fudiparse` (`Sim::pd_fudi`), with their unit tests.
#[path = "fudi.rs"]
pub(super) mod fudi;

/// Pd's `oscformat` / `oscparse` (`Sim::pd_osc`), with their unit tests.
#[path = "oscpkt.rs"]
pub(super) mod oscpkt;

/// The atom spelling a symbol `s` (the simulation's `stop` is its own atom).
fn sym_atom(s: &str) -> MAtom {
    if s == "stop" {
        MAtom::Stop
    } else {
        MAtom::Sym(s.to_string())
    }
}

/// Is `a` a symbol atom (not a hash atom)?
fn is_sym(a: &MAtom) -> bool {
    matches!(a, MAtom::Stop) || matches!(a, MAtom::Sym(_) if hash_atom(a).is_none())
}

/// `outlet_symbol(s)` as the simulation carries it.
fn sym_msg(s: MAtom) -> Vec<MAtom> {
    vec![MAtom::Sym("symbol".to_string()), s]
}

/// In the pd modes, does `msg` hold a symbol the simulation carries as a value: any symbol atom but a leading
/// `list`, `float` or `bang` selector, `stop` (which `line~` / `del` take) and a hash atom?
pub(super) fn pd_has_sym(msg: &[MAtom]) -> bool {
    msg.iter().enumerate().any(|(i, a)| match a {
        MAtom::Sym(s) => {
            hash_atom(a).is_none() && !(i == 0 && matches!(s.as_str(), "list" | "float" | "bang"))
        }
        _ => false,
    })
}

/// Can `n` take a message holding a symbol on the static schedule (`pd_has_sym`)? A message box, `print`,
/// `trigger`, `send`, `bang`, Pd's `symbol`, a lowered `symbolatom`, a `pack` with a symbol slot, a named `value` and a
/// `vcommon`, the list objects, `sel` / `route`, Pd's
/// `random` and `until`, `fudiformat` / `fudiparse`, `oscformat` / `oscparse`, `soundfiler`, a control `line` (`set`; each models Pd's methods for it, or refuses by its
/// own text) and `spigot`'s `__if` (Pd's `spigot_anything` passes any message whole while open, as `__if` does).
pub(super) fn pd_sym_ready(n: &Node) -> bool {
    if n.kind == NodeKind::Placeholder {
        return n.name == "msg";
    }
    n.kind == NodeKind::Object
        && (matches!(
            n.name.as_str(),
            "print" | "t" | "trigger" | "s" | "send" | "soundfiler" | "line"
        ) || n.name == super::PD_SYMBOL
            || n.name == super::symvals::PD_SYMATOM
            || n.name == HV_LIST
            || n.name == HV_CAST_B
            || n.name.starts_with(HV_SWITCH)
            || n.name == HV_SLICE
            || n.name == PD_RANDOM
            || n.name == PD_UNTIL
            || n.name == PD_LIST_FROMSYM
            || n.name == PD_LIST_TOSYM
            || fudi::is_pd_fudi(n)
            || oscpkt::is_pd_osc(n)
            || n.name == HV_IF
            || n.name == super::soundfiler::SF_EMBEDDED
            // `Sim::pd_else_dollsym`: ELSE's `dollsym` as the loader rewrites it.
            || super::dollsym::is_else_dollsym(n)
            || is_bang_obj(n)
            // `Sim::pd_value_send`: a named `value` box's list method (`list 2 3`), any other symbol refused.
            || super::desugar::pd_value_or_vcommon_name(n).is_some()
            // `Sim::pd_pack`: Pd's `pack`, a symbol of the wrong type for its slot Pd's post.
            || n.name == HV_PACK
            // A filter method's carrier (`desugar::pd_sigmeth_inlets`): `Sim`'s `sig~` reads the method.
            || (n.name == "sig~" && n.body.first().map(String::as_str) == Some(super::desugar::SIGMETH_TAG)))
}

/// Is `n` a slice of a pd-mode `unpack` (`expand::pd_unpack_typed_tmpl`: a `__slice` whose third argument is its
/// slot's word), which takes any message as Pd's `unpack` does (`Sim`'s `__slice`)?
pub(super) fn pd_unpack_slice(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == HV_SLICE && matches!(n.args.get(2), Some(Arg::Sym(_)))
}

/// On the pd modes' static schedule, may message box `n` hold a symbol atom: does every edge out of it go to a box
/// that takes one ([`pd_sym_ready`]), not counting the primitives of a value object's expansion (`sel` / `route`'s
/// `__switchcase` and `__slice`, Pd's `random` and `until`, `spigot`'s `__if`, which models Pd's symbol methods but which a box of
/// another class, `change` say, is made of too) but counting an `unpack`'s slices ([`pd_unpack_slice`]) and a
/// value cell (`__var`: `Sim`'s arm models `float` / `int`'s `send` and `symbol` methods and the posts for a selector
/// they have no method for, and refuses any other symbol by its own text) and the switchcase of a `sel` / `route`
/// with symbol cases ([`pd_sym_case_switch`])? A box feeding another keeps the message box's refusal.
pub(super) fn pd_box_targets_ready(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    n: &Node,
) -> bool {
    let ready = |d: &Node| {
        pd_unpack_slice(d)
            || d.name == HV_VAR
            || pd_sym_case_switch(d)
            || (pd_user_route_switch(d) && pd_float_sel_lists(patch, n))
            || (pd_sym_ready(d)
                && !(d.name.starts_with(HV_SWITCH)
                    || d.name == HV_SLICE
                    || d.name == PD_RANDOM
                    || d.name == PD_UNTIL
                    || d.name == HV_IF))
    };
    out.get(&(n.index.untyped(), OutletIdx::new(0)))
        .is_none_or(|ds| {
            ds.iter()
                .all(|(d, _)| patch.node(NodeId::from_untyped(*d)).is_some_and(ready))
        })
}

/// Is `d` the `__switchcase` of a patch's `sel` / `select` / `route` box whose first case is a symbol
/// (`expand::sel_route_tmpl`, tagged [`super::desugar::USER_CASES_TAG`])? The simulation runs Pd's methods on any
/// message into one: `route_anything` / `route_list` ([`Sim::pd_route_static`]), `sel1_symbol` / `sel2_symbol` and the
/// posts for the selectors `select` has no method for. The switchcases inside another class's expansion (`swap`,
/// `clip`, a toggle, `change`'s `route bang set`) are not such a box: the message box keeps its refusal there.
pub(super) fn pd_sym_case_switch(d: &Node) -> bool {
    d.kind == NodeKind::Object
        && d.name.starts_with(HV_SWITCH)
        && d.body.first().map(String::as_str) == Some(super::desugar::USER_CASES_TAG)
        && matches!(d.args.first(), Some(Arg::Sym(_)))
}

/// Is `d` the `__switchcase` of a patch's own `route` box (tagged [`super::desugar::USER_CASES_TAG`]), float cases
/// included? Its simulation is Pd's `route_list` for a float-led list whatever the atoms after the first: a case
/// sends the rest by its `__slice`, cut as Pd's receiver reads a `float`-led message ([`pd_float_sel`]), and the
/// reject outlet the whole list.
fn pd_user_route_switch(d: &Node) -> bool {
    d.kind == NodeKind::Object
        && d.name.starts_with(HV_SWITCH)
        && d.name.ends_with(" route")
        && d.body.first().map(String::as_str) == Some(super::desugar::USER_CASES_TAG)
}

/// Is every message of message box `n` (no `;` part) a list of numbers whose one symbol is a `float` second (`2
/// float 4`), which a `route` case sends on as the float after it ([`pd_user_route_switch`])?
fn pd_float_sel_lists(patch: &Patch, n: &Node) -> bool {
    let Ok(sp) = super::msg::split_msg_in(patch.compat, n) else {
        return false;
    };
    let num = |t: &String| pdlang_front::pdlex::atom_float(patch.compat, t).is_some();
    sp.remote.is_empty()
        && !sp.local.is_empty()
        && sp
            .local
            .iter()
            .all(|m| m.len() >= 3 && num(&m[0]) && m[1] == "float" && m[2..].iter().all(num))
}

/// `(t_float)(int64_t)f` as Pd's `pdint_send` / `pdint_float` compute it on x86-64 (`cvttss2si`): truncated toward
/// zero, a NaN or a value outside the int64 range the integer indefinite, -2^63.
pub(super) fn pd_int64_cast(f: f32) -> f32 {
    const LIM: f32 = 9_223_372_036_854_775_808.0;
    if f.is_nan() || !(-LIM..LIM).contains(&f) {
        return i64::MIN as f32;
    }
    (f as i64) as f32
}

/// Pd's arithmetic classes (src/x_arithmetic.c `x_arithmetic_setup`): each has a bang and a float method on its left
/// inlet and no symbol, list or anything method.
const PD_ARITH_CLASSES: &[&str] = &[
    "+", "-", "*", "/", "pow", "max", "min", "log", "==", "!=", ">", "<", ">=", "<=", "&", "&&",
    "|", "||", "<<", ">>", "%", "mod", "div", "sin", "cos", "tan", "atan", "atan2", "sqrt", "exp",
    "abs", "wrap",
];

/// The refusal of a symbol message into `class`, a box the static schedule does not give one to.
pub(super) fn pd_sym_sink_refusal(class: &str) -> String {
    let numeric = binop_of(class).is_some()
        || unop_of(class).is_some()
        || matches!(
            class,
            "f" | "float"
                | "i"
                | "int"
                | "del"
                | "delay"
                | "line~"
                | "phasor~"
                | "osc~"
                | "sig~"
                | "clip"
                | "moses"
                | "swap"
        );
    if numeric {
        format!(
            "a symbol message into `{}`, which takes numbers (vanilla Pd posts \"no method for\" the symbol or \
             \"inlet: expected 'float' but got 'symbol'\" and the box does nothing), is not lowered",
            class
        )
    } else {
        format!(
            "a symbol message into `{}` is not modelled by the static loadbang schedule",
            class
        )
    }
}

/// The atoms a pd-mode message box's `$k` names, on the static schedule and the timed path: `message_symbol` /
/// `message_list` / `message_anything` (src/g_text.c) hand `binbuf_eval` a symbol message's argument (the empty
/// symbol for a bare `symbol`) and the atoms of a list or of a message with another selector, without the
/// selector; `message_bang` hands it no atoms. A float, a list led by a float and one led by a hash atom (a stored
/// symbol value, [`hash_atom`]) keep their atoms.
pub(super) fn pd_dollar_args(msg: &[MAtom]) -> Vec<MAtom> {
    match msg {
        [MAtom::Bang] => Vec::new(),
        [MAtom::Sym(s)] if s == "symbol" => vec![MAtom::Sym(String::new())],
        [MAtom::Sym(s), x, ..] if s == "symbol" => vec![x.clone()],
        [a @ MAtom::Sym(_), rest @ ..] if hash_atom(a).is_none() => rest.to_vec(),
        _ => msg.to_vec(),
    }
}

/// A message as Pd's `pd_typedmess` (src/m_class.c at f009fd8d) hands it to a box with bang, float, symbol and list
/// methods ([`pd_typed_in`]).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PdTypedIn {
    /// A bang, or a `bang` message (its atoms are not read).
    Bang,
    /// A float, `float <f> ...` (the atoms after the first are not read) or a bare `float` (0).
    Float(f32),
    /// `symbol <s>`, or the empty symbol for a `symbol` whose first argument is not a symbol.
    Sym(MAtom),
    /// A list's atoms: `list ...`, or two atoms or more led by a float.
    List(Vec<MAtom>),
    /// Another selector and its atoms.
    Any(String, Vec<MAtom>),
    /// `float` whose first argument is not a float: Pd's `badarg` post, no call.
    BadFloat,
}

/// The method Pd calls for `msg` ([`PdTypedIn`]); `None` for a message whose selector is an hvcc hash.
pub(super) fn pd_typed_in(msg: &[MAtom]) -> Option<PdTypedIn> {
    Some(match msg {
        [] | [MAtom::Bang, ..] => PdTypedIn::Bang,
        [MAtom::F(v)] => PdTypedIn::Float(*v),
        [MAtom::F(_), ..] => PdTypedIn::List(msg.to_vec()),
        [MAtom::Stop, rest @ ..] => PdTypedIn::Any("stop".to_string(), rest.to_vec()),
        [a @ MAtom::Sym(s), rest @ ..] if hash_atom(a).is_none() => match s.as_str() {
            "bang" => PdTypedIn::Bang,
            "float" => match rest.first() {
                None => PdTypedIn::Float(0.0),
                Some(MAtom::F(v)) => PdTypedIn::Float(*v),
                Some(_) => PdTypedIn::BadFloat,
            },
            "symbol" => PdTypedIn::Sym(match rest.first() {
                Some(x) if is_sym(x) => x.clone(),
                Some(MAtom::Bang) => MAtom::Sym("bang".to_string()),
                _ => MAtom::Sym(String::new()),
            }),
            "list" => PdTypedIn::List(rest.to_vec()),
            _ => PdTypedIn::Any(s.clone(), rest.to_vec()),
        },
        _ => return None,
    })
}

/// In the pd modes (`pd`), `msg` as every box takes it when its selector is `bang`, `float` or `symbol` and it
/// carries atoms the method does not read: `pd_typedmess` (src/m_class.c at f009fd8d) calls the bang method with no
/// atom, the float and symbol methods with the first, before any anything method or inlet sees the message, so
/// `bang 7` is a bang, `float 3 4` the float 3 and `symbol x 5` the symbol `x`. `None` for any other message (a
/// `float` or `symbol` whose first atom is of the other type keeps its form: Pd's own handling of it, [`pd_typed_in`])
/// and in hvcc mode.
pub(super) fn pd_typed_msg(pd: bool, msg: &[MAtom]) -> Option<Vec<MAtom>> {
    if !pd {
        return None;
    }
    match msg {
        [MAtom::Bang, _, ..] => Some(vec![MAtom::Bang]),
        [MAtom::Sym(s), _, ..] if s == "bang" => Some(vec![MAtom::Bang]),
        [MAtom::Sym(s), MAtom::F(v), _, ..] if s == "float" => Some(vec![MAtom::F(*v)]),
        [MAtom::Sym(s), x, _, ..] if s == "symbol" && (is_sym(x) || *x == MAtom::Bang) => {
            Some(vec![msg[0].clone(), x.clone()])
        }
        _ => None,
    }
}

/// In the pd modes (`pd`), the float a one-float list (`list 0.5`) into signal object `n` is: Pd's `inlet_list`
/// (src/m_obj.c at f009fd8d) hands a list of one float atom to a further inlet as `inlet_float` (a signal inlet's
/// scalar, a float inlet's method), and `pd_defaultlist` hands it to the main inlet as `pd_float`. `None` for any
/// other message, node or mode.
pub(super) fn pd_list_float(pd: bool, n: &Node, msg: &[MAtom]) -> Option<f32> {
    match msg {
        [MAtom::Sym(s), MAtom::F(v)] if pd && s == "list" && super::is_signal_obj(n) => Some(*v),
        _ => None,
    }
}

/// One atom of a list as `obj_list` (src/m_obj.c at f009fd8d) hands it to an inlet: `pd_float` of a float,
/// `pd_symbol` of any other atom (the word `bang` is the symbol `bang`).
fn pd_atom_in(a: &MAtom) -> PdTypedIn {
    match a {
        MAtom::F(v) => PdTypedIn::Float(*v),
        MAtom::Bang => PdTypedIn::Sym(MAtom::Sym("bang".to_string())),
        _ => PdTypedIn::Sym(a.clone()),
    }
}

impl<'a> Sim<'a> {
    /// The pd modes' static loadbang schedule (not the timed path), where symbols are values: message boxes hold
    /// them, `trigger` is Pd's and a box that cannot take one refuses it ([`pd_sym_ready`]).
    fn pd_static(&self) -> bool {
        self.patch.compat.rules().route_rules() == RouteRules::Pd && self.tq.is_none()
    }

    /// The box and its class when a bang out of `src` into (`dst`, `inlet`) enters the left inlet of a box of
    /// [`PD_NO_BANG_CLASSES`] from outside it (a connection inside the box's own expansion is the template's).
    fn pd_no_bang_entry(
        &self,
        src: usize,
        dst: usize,
        inlet: InletIdx,
    ) -> Option<(usize, &'static str)> {
        let d = self.node(dst).ok()?;
        let (org, class, entry) = match self.syn_origin.get(&dst) {
            Some((org, c)) => (*org, c.as_str(), Some(d.name.as_str())),
            None if d.kind == NodeKind::Object => (dst, d.name.as_str(), None),
            None => return None,
        };
        if inlet != InletIdx::new(0) || self.syn_origin.get(&src).is_some_and(|(o, _)| *o == org) {
            return None;
        }
        PD_NO_BANG_CLASSES
            .iter()
            .find(|(c, e)| *c == class && *e == entry)
            .map(|(c, _)| (org, *c))
    }

    /// Pd's post for a bang into a box of `class`, which has no bang method ([`pd_bang_post_words`]), as an `error`
    /// print; nothing is sent. From a scheduled dispatch it is printed under a `print`'s rule; on the timed path it
    /// is an event at the current time, as a `print`'s is there.
    fn pd_bang_post(
        &mut self,
        n: &Node,
        class: &str,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let words = pd_bang_post_words(class);
        if self.tq.is_some() {
            // The timed path: an event at the current time, as its `print` records one.
            let now = self.tq().now.clone();
            let npd = self.tq().now_pd;
            self.tq().events.push(RawEv {
                ts: now,
                pd: npd,
                label: "error".to_string(),
                atoms: words
                    .into_iter()
                    .map(|w| RawAtom::C(MAtom::Sym(w)))
                    .collect(),
                deferred: false,
                act: TAct::Print,
            });
            return Ok(());
        }
        if cur.is_some() && !(self.line_static && self.pd_static()) {
            return Err(if matches!(class, "select" | "moses") {
                cerr::<Diag>(n, PD_BANG_DISPATCH_REFUSAL).code(Code::NoMethod)
            } else {
                cerr::<Diag>(n, &pd_no_bang_dispatch_refusal(class)).code(Code::NoMethod)
            });
        }
        ops.push(CtlOp::Print {
            label: "error".to_string(),
            atoms: words.into_iter().map(MAtom::Sym).collect(),
        });
        Ok(())
    }

    /// Pd's `badarg` post for a further inlet's method sent by name into box `n`'s left inlet with no float argument
    /// (`words`, [`super::msg::pd_badarg_words`]), as an `error` print; nothing is sent. On the timed path it is an
    /// event at the current time, as a `print`'s is there; at the loadbang instant an op; from a scheduled dispatch
    /// the static schedule refuses it.
    fn pd_badarg_post(
        &mut self,
        n: &Node,
        words: Vec<String>,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let refusal = diag!(
            "a message into `{}` from a scheduled del bang that vanilla Pd answers with \"{}\" is not \
             modelled by the static schedule",
            n.name,
            words.join(" ")
        )
        .code(Code::StaticSchedule);
        self.pd_error_post(n, words, refusal, cur, ops)
    }

    /// Pd's `<class>: no method for '<sel>'` post ([`pd_nomethod_words`]) for a message box `n` of Pd class `class`
    /// has no method for, as an `error` print; nothing is sent. Posted as [`Self::pd_error_post`] does (on the timed
    /// path an event at the current time; from a scheduled dispatch the static schedule refuses it).
    pub(super) fn pd_nomethod_post(
        &mut self,
        n: &Node,
        class: &str,
        sel: &str,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let words = pd_nomethod_words(class, sel);
        let refusal = diag!(
            "a `{}` message into `{}` from a scheduled del bang (vanilla Pd posts \"{}\" at that time) is not \
             modelled by the static schedule",
            sel,
            class,
            words.join(" ")
        );
        self.pd_error_post(n, words, refusal, cur, ops)
    }

    /// Pd's `error: $k: argument number out of range` post (src/m_binbuf.c `binbuf_eval`) for each `$k` of `past`
    /// (in the message's order: [`super::msg::substitute`], which used 0 for each) that message box `n` read past
    /// its incoming `len`-atom message; posted as [`Self::pd_error_post`] does, before the box sends.
    fn pd_range_posts(
        &mut self,
        n: &Node,
        len: usize,
        past: Vec<usize>,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        for k in past {
            let refusal = diag!(
                "`${}` beyond the incoming {}-atom message, from a scheduled del bang, which vanilla Pd answers \
                 with \"${}: argument number out of range\", is not modelled by the static schedule",
                k, len, k
            )
            .code(Code::StaticSchedule);
            self.pd_error_post(n, super::msg::pd_range_words(k), refusal, cur, ops)?;
        }
        Ok(())
    }

    /// One of Pd's console errors (`words`) posted from box `n`, as an `error` print. On the timed path it is an
    /// event at the current time, as a `print`'s is there; at the loadbang instant an op; from a scheduled dispatch
    /// the static schedule refuses it with `refusal` (its code kept) unless the pd modes' lifted build folds the
    /// dispatch.
    fn pd_error_post(
        &mut self,
        n: &Node,
        words: Vec<String>,
        refusal: Diag,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        if self.tq.is_some() {
            let now = self.tq().now.clone();
            let npd = self.tq().now_pd;
            self.tq().events.push(RawEv {
                ts: now,
                pd: npd,
                label: "error".to_string(),
                atoms: words
                    .into_iter()
                    .map(|w| RawAtom::C(MAtom::Sym(w)))
                    .collect(),
                deferred: false,
                act: TAct::Print,
            });
            return Ok(());
        }
        if cur.is_some() && !(self.line_static && self.pd_static()) {
            return Err(super::coded_as(cerr(n, refusal.text()), &refusal));
        }
        ops.push(CtlOp::Print {
            label: "error".to_string(),
            atoms: words.into_iter().map(MAtom::Sym).collect(),
        });
        Ok(())
    }

    /// Pd's `fudiformat` / `fudiparse` box `n` ([`fudi`]) on a message into its one inlet: `fudiformat` sends the
    /// list of the message's text bytes; `fudiparse` sends each message its bytes spell in order, a message holding
    /// a dollar Pd's post instead, and a selector it has no method for Pd's post.
    fn pd_fudi(
        &mut self,
        n: &'a Node,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        if n.name == "fudiformat" {
            let udp = fudi::fudiformat_udp(n)
                .map_err(|why| super::coded_as(cerr(n, why.text()), &why))?;
            let out = fudi::pd_fudiformat(msg, udp)
                .map_err(|why| super::coded_as(cerr(n, why.text()), &why))?;
            return self.emit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth);
        }
        match fudi::pd_fudiparse(msg).map_err(|why| super::coded_as(cerr(n, why.text()), &why))? {
            fudi::FudiParse::NoMethod(sel) => self.pd_nomethod_post(n, "fudiparse", &sel, cur, ops),
            fudi::FudiParse::Msgs(msgs) => {
                for m in msgs {
                    match m {
                        Some(m) => {
                            self.emit(node.untyped(), OutletIdx::new(0), &m, cur, ops, depth)?
                        }
                        None => {
                            let words = fudi::fudiparse_dollar_words();
                            let refusal = diag!(
                                "a message holding a dollar from a scheduled del bang (vanilla Pd posts \"{}\" at \
                                 that time) is not modelled by the static schedule",
                                words.join(" ")
                            )
                            .code(Code::StaticSchedule);
                            self.pd_error_post(n, words, refusal, cur, ops)?;
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// Pd's `oscformat` / `oscparse` box `n` ([`oscpkt`]) on a message into its one inlet: `oscformat` (its address
    /// and type string kept in `pack_vals`) takes `set` / `format` and sends a list's OSC bytes; `oscparse` sends
    /// each message of the packet, its address part count on outlet 1 first; Pd's posts in their place.
    fn pd_osc(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`{}` has no inlet {}", n.name, inlet))
                    .code(Code::HvccPort),
            );
        }
        let node = n.index;
        let outs = if n.name == "oscformat" {
            let mut st = match self.pack_vals.get(&node.untyped()).map(Vec::as_slice) {
                Some([MAtom::Sym(path), MAtom::Sym(format)]) => oscpkt::OscFormat {
                    path: path.clone(),
                    format: format.clone(),
                },
                _ => oscpkt::oscformat_new(n)
                    .map_err(|why| super::coded_as(cerr(n, why.text()), &why))?,
            };
            let outs = oscpkt::pd_oscformat(&mut st, msg)
                .map_err(|why| super::coded_as(cerr(n, why.text()), &why))?;
            self.pack_vals.insert(
                node.untyped(),
                vec![MAtom::Sym(st.path), MAtom::Sym(st.format)],
            );
            outs
        } else {
            oscpkt::pd_oscparse(n, msg).map_err(|why| super::coded_as(cerr(n, why.text()), &why))?
        };
        for o in outs {
            match o {
                oscpkt::OscOut::Send(outlet, m) => {
                    self.emit(node.untyped(), OutletIdx::new(outlet), &m, cur, ops, depth)?
                }
                oscpkt::OscOut::Post(words) => {
                    let refusal = diag!(
                        "a message into `{}` from a scheduled del bang (vanilla Pd posts \"{}\" at that time) is \
                         not modelled by the static schedule",
                        n.name,
                        words.join(" ")
                    );
                    self.pd_error_post(n, words, refusal, cur, ops)?;
                }
            }
        }
        Ok(())
    }

    /// Pd's `symbol` ([`super::PD_SYMBOL`], src/x_connective.c `pdsymbol_*`) at the loadbang instant: the cell starts
    /// as the creation symbol (the empty symbol without one). Inlet 0: a bang (or an empty list) outputs it; a
    /// `symbol` message stores and outputs its symbol (the empty symbol when its first argument is a float,
    /// `pd_typedmess`); a float stores `float`, a list led by a float `list`, a one-symbol list its symbol and any
    /// other selector the selector (`pdsymbol_anything`), each then output. Inlet 1 (`symbolinlet_new`): a symbol
    /// message (the empty symbol for a float argument too), or a one-symbol list, stores without output.
    fn pd_symbol(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let init = match n.args.first() {
            Some(Arg::Sym(s)) => sym_atom(s),
            _ => MAtom::Sym(String::new()),
        };
        let held = self
            .pack_vals
            .entry(node.untyped())
            .or_insert_with(|| vec![init])[0]
            .clone();
        let sym = |s: &str| Some(sym_atom(s));
        let refuse = |t: &str| cerr(n, t);
        if inlet == InletIdx::new(1) {
            let v = match msg {
                [MAtom::Sym(s)] | [MAtom::Sym(s), MAtom::F(_), ..] if s == "symbol" => {
                    MAtom::Sym(String::new())
                }
                [MAtom::Sym(s), x, ..] if s == "symbol" && is_sym(x) => x.clone(),
                [MAtom::Sym(s), x] if s == "list" && is_sym(x) => x.clone(),
                _ => {
                    return Err(
                        cerr::<Diag>(n, super::symvals::PD_SYMBOL_IN1_REFUSAL).code(Code::NoMethod)
                    )
                }
            };
            self.pack_vals.insert(node.untyped(), vec![v]);
            return Ok(());
        }
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`symbol` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        let store = match msg {
            [] | [MAtom::Bang, ..] => None,
            [MAtom::Sym(s)] if s == "bang" || s == "list" => None,
            [MAtom::Sym(s)] | [MAtom::Sym(s), MAtom::F(_), ..] if s == "symbol" => sym(""),
            [MAtom::Sym(s), x, ..] if s == "symbol" && is_sym(x) => Some(x.clone()),
            [MAtom::Sym(s), ..] if s == "symbol" => {
                return Err(refuse(super::symvals::PD_SYMBOL_MSG_REFUSAL))
            }
            [MAtom::Sym(s), x] if s == "list" && is_sym(x) => Some(x.clone()),
            [MAtom::F(_)] => sym("float"),
            [MAtom::F(_), ..] => sym("list"),
            [a, ..] => Some(a.clone()),
        };
        let out = match store {
            Some(v) => {
                self.pack_vals.insert(node.untyped(), vec![v.clone()]);
                v
            }
            None => held,
        };
        self.emit(
            node.untyped(),
            OutletIdx::new(0),
            &sym_msg(out),
            cur,
            ops,
            depth,
        )
    }

    /// A lowered `symbolatom` ([`super::symvals::PD_SYMATOM`], src/g_text.c `gatom_*`): the cell starts as the empty
    /// symbol. A bang (or an empty list) outputs it; a `symbol` message, a float, a `float` message or a list stores
    /// `atom_getsymbol` of its first atom (`gatom_set`: a float reads `float`; a `symbol` message with a float
    /// argument is the empty symbol, `pd_typedmess`) and outputs it; `set` stores so without output, and does nothing
    /// with no atom; any other selector is Pd's `gatom: no method for '<sel>'` post.
    fn pd_symatom(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::symvals::PD_SYMATOM_PARAM_REFUSAL;
        use super::symvals::PD_SYMBOL_MSG_REFUSAL;
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`symbolatom` has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let node = n.index;
        let held = self
            .pack_vals
            .entry(node.untyped())
            .or_insert_with(|| vec![MAtom::Sym(String::new())])[0]
            .clone();
        let first = |rest: &[MAtom]| match rest.first() {
            Some(x) if is_sym(x) => Ok(x.clone()),
            Some(MAtom::F(_)) => Ok(sym_atom("float")),
            _ => Err(cerr::<Diag>(n, PD_SYMBOL_MSG_REFUSAL)),
        };
        // (store, output)
        let (store, output) = match msg {
            [] | [MAtom::Bang, ..] => (None, true),
            [MAtom::Sym(s)] if s == "bang" || s == "list" => (None, true),
            [MAtom::Sym(s)] | [MAtom::Sym(s), MAtom::F(_), ..] if s == "symbol" => {
                (Some(MAtom::Sym(String::new())), true)
            }
            [MAtom::Sym(s), rest @ ..] if s == "symbol" || s == "list" => {
                (Some(first(rest)?), true)
            }
            [MAtom::Sym(s), ..] if s == "float" => (Some(sym_atom("float")), true),
            [MAtom::F(_), ..] => (Some(sym_atom("float")), true),
            [MAtom::Sym(s)] if s == "set" => (None, false),
            [MAtom::Sym(s), rest @ ..] if s == "set" => (Some(first(rest)?), false),
            [MAtom::Sym(s), ..] if s == "param" => return Err(cerr(n, PD_SYMATOM_PARAM_REFUSAL)),
            [MAtom::Sym(s), ..] if hash_atom(&msg[0]).is_none() => {
                let s = s.clone();
                return self.pd_nomethod_post(n, "gatom", &s, cur, ops);
            }
            [MAtom::Stop, ..] => return self.pd_nomethod_post(n, "gatom", "stop", cur, ops),
            _ => return Err(cerr(n, PD_SYMBOL_MSG_REFUSAL)),
        };
        let out = match store {
            Some(v) => {
                self.pack_vals.insert(node.untyped(), vec![v.clone()]);
                v
            }
            None => held,
        };
        if !output {
            return Ok(());
        }
        self.emit(
            node.untyped(),
            OutletIdx::new(0),
            &sym_msg(out),
            cur,
            ops,
            depth,
        )
    }

    /// A fed `listbox` (`desugar::lower_pd_list_atoms`; src/g_text.c `gatom_*` at f009fd8d): the stored list starts
    /// empty (a saved box keeps no value). A bang or an empty list outputs it (`gatom_bang`: `outlet_list` of the
    /// stored atoms, a bang when there are none); a float, a `symbol` message or a non-empty list stores its atoms
    /// (`gatom_set`) and outputs them (`gatom_float`, `gatom_symbol`, `gatom_list`); `set` stores its atoms without
    /// output (with none it empties the box). Any other selector (Pd's `gatom: no method for '<sel>'` post, the class
    /// has no anything method), `param`, and a `symbol` / `float` message of another atom type are refused
    /// ([`super::host::PD_LISTBOX_MSG_REFUSAL`]).
    fn pd_listbox(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::host::{listbox_err, PD_LISTBOX_MSG_REFUSAL};
        if inlet != InletIdx::new(0) {
            return Err(
                listbox_err::<Diag>(n, &format!("`listbox` has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let node = n.index;
        let refuse = || Err(listbox_err::<Diag>(n, PD_LISTBOX_MSG_REFUSAL).code(Code::NoMethod));
        if msg.iter().any(|a| hash_atom(a).is_some()) {
            return refuse();
        }
        // (the atoms stored, output?)
        let (store, output) = match msg {
            [] | [MAtom::Bang] => (None, true),
            [MAtom::Sym(s)] if s == "bang" || s == "list" => (None, true),
            [MAtom::Sym(s), rest @ ..] if s == "set" => (Some(rest.to_vec()), false),
            [MAtom::Sym(s), rest @ ..] if s == "list" => (Some(rest.to_vec()), true),
            [MAtom::Sym(s), a] if s == "symbol" && is_sym(a) => (Some(vec![a.clone()]), true),
            [MAtom::Sym(s), a @ MAtom::F(_)] if s == "float" => (Some(vec![a.clone()]), true),
            [MAtom::F(_), ..] => (Some(msg.to_vec()), true),
            _ => return refuse(),
        };
        // `gatom_list`: an empty list stores nothing (it is a bang); `set` with no atom empties the box.
        if let Some(a) = store.filter(|a| !a.is_empty() || !output) {
            self.pack_vals.insert(node.untyped(), a);
        }
        if !output {
            return Ok(());
        }
        let held = self
            .pack_vals
            .get(&node.untyped())
            .cloned()
            .unwrap_or_default();
        let out = if held.is_empty() {
            vec![MAtom::Bang]
        } else {
            list_untrim(&held)
        };
        self.emit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)
    }

    /// Pd's `pack` (src/x_connective.c `pack_*` at f009fd8d) in the pd modes, on the static schedule and the timed
    /// path: a slot per argument, a symbol slot starting as the symbol `symbol` (`pack_new`). A bang outputs the
    /// slots; a float or a symbol sets slot 0 (of its type) and outputs; a list (or another selector, then its
    /// atoms) is `obj_list`: atoms 1.. go to the cold inlets left to right, then atom 0 to the left inlet. A cold
    /// inlet takes a float or a symbol of its slot's type ([`Self::pd_pack_cold`]). A message of the wrong type for
    /// its slot is Pd's post ("pack_float: wrong type", "pack_symbol: wrong type", "inlet: expected ...") and sets
    /// and sends nothing. The output is the slots as a list (`outlet_list`).
    fn pd_pack(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let width = n.args.len();
        if inlet >= InletIdx::new(width) {
            return Err(
                cerr::<Diag>(n, &format!("`pack` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        self.pack_vals.entry(node.untyped()).or_insert_with(|| {
            n.args
                .iter()
                .map(|a| match a {
                    Arg::Num(v) => MAtom::F(c_float_literal(*v)),
                    Arg::Sym(_) => MAtom::Sym("symbol".to_string()),
                })
                .collect()
        });
        let Some(inp) = pd_typed_in(msg) else {
            return Err(cerr::<Diag>(n, super::symvals::PD_PACK_MSG_REFUSAL).code(Code::NoMethod));
        };
        if inlet > InletIdx::new(0) {
            return self.pd_pack_cold(n, inlet, &inp, cur, ops);
        }
        // `pack_float` / `pack_symbol` set slot 0 when it is of the atom's type, else post "wrong type" and send
        // nothing; a list is `obj_list` (src/m_obj.c: atoms 1.. into the inlets, extra atoms dropped, then atom 0 as
        // a float or a symbol into the left inlet; the empty list is `pd_emptylist`, the bang method); another
        // selector is `pack_anything`, the list of it and its atoms.
        let head = match inp {
            PdTypedIn::Bang => None,
            PdTypedIn::Float(v) => Some(MAtom::F(v)),
            PdTypedIn::Sym(s) => Some(s),
            PdTypedIn::BadFloat => {
                let words = super::msg::pd_badarg_words("pack", "float");
                return self.pd_pack_post(n, words, cur, ops);
            }
            PdTypedIn::List(atoms) => self.pd_pack_spread(n, atoms, cur, ops)?,
            PdTypedIn::Any(sel, rest) => {
                let atoms = std::iter::once(MAtom::Sym(sel)).chain(rest).collect();
                self.pd_pack_spread(n, atoms, cur, ops)?
            }
        };
        if let Some(a) = head {
            let float = matches!(a, MAtom::F(_));
            if float == is_sym(&self.pack_vals[&node.untyped()][0]) {
                let what = if float { "pack_float:" } else { "pack_symbol:" };
                let words = [what, "wrong", "type"]
                    .iter()
                    .map(|w| w.to_string())
                    .collect();
                return self.pd_pack_post(n, words, cur, ops);
            }
            self.pack_vals.get_mut(&node.untyped()).expect("pack")[0] = a;
        }
        let slots = self.pack_vals[&node.untyped()].clone();
        let out = match slots.as_slice() {
            [a] if is_sym(a) => sym_msg(a.clone()),
            [a, ..] if is_sym(a) => {
                let mut m = vec![MAtom::Sym("list".to_string())];
                m.extend(slots.iter().cloned());
                m
            }
            _ => slots,
        };
        self.emit(node.untyped(), OutletIdx::new(0), &out, cur, ops, depth)
    }

    /// `obj_list` (src/m_obj.c at f009fd8d) of a non-empty list `atoms` into a pd-mode `pack` ([`Self::pd_pack`]):
    /// atoms 1.. into the cold inlets (the atoms past the last inlet dropped), each as a float or a symbol; returns
    /// atom 0, for the left inlet. The empty list is `pd_emptylist`, the bang method: `None`.
    fn pd_pack_spread(
        &mut self,
        n: &Node,
        atoms: Vec<MAtom>,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<Option<MAtom>, Diag> {
        for (i, a) in atoms.iter().enumerate().take(n.args.len()).skip(1) {
            self.pd_pack_cold(n, InletIdx::new(i), &pd_atom_in(a), cur, ops)?;
        }
        Ok(atoms.into_iter().next())
    }

    /// A message `inp` into cold inlet `i` of a pd-mode `pack`: a float inlet (`floatinlet_new`, src/m_obj.c at
    /// f009fd8d) stores a float, a symbol inlet (`symbolinlet_new`) a symbol, a list of one such atom too
    /// (`pd_defaultlist`); any other message reaches the inlet's `inlet_wrong`, Pd's "inlet: expected '<type>' but
    /// got '<selector>'" post (a bang `bang`, a float or symbol of the other type `float` / `symbol`, any other list
    /// `list`), and stores nothing.
    fn pd_pack_cold(
        &mut self,
        n: &Node,
        i: InletIdx,
        inp: &PdTypedIn,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let node = n.index;
        let slot_sym = is_sym(&self.pack_vals[&node.untyped()][i.index()]);
        let got = match inp {
            PdTypedIn::Float(v) if !slot_sym => Some(MAtom::F(*v)),
            PdTypedIn::Sym(s) if slot_sym => Some(s.clone()),
            PdTypedIn::List(a) => match a.as_slice() {
                [MAtom::F(v)] if !slot_sym => Some(MAtom::F(*v)),
                [s] if slot_sym && is_sym(s) => Some(s.clone()),
                _ => None,
            },
            _ => None,
        };
        if let Some(v) = got {
            self.pack_vals.get_mut(&node.untyped()).expect("pack")[i.index()] = v;
            return Ok(());
        }
        let sel = match inp {
            PdTypedIn::BadFloat => {
                let words = super::msg::pd_badarg_words("inlet", "float");
                return self.pd_pack_post(n, words, cur, ops);
            }
            PdTypedIn::Bang => "bang".to_string(),
            PdTypedIn::Float(_) => "float".to_string(),
            PdTypedIn::Sym(_) => "symbol".to_string(),
            PdTypedIn::List(_) => "list".to_string(),
            PdTypedIn::Any(s, _) => s.clone(),
        };
        let expected = if slot_sym { "symbol" } else { "float" };
        let words = format!("inlet: expected '{}' but got '{}'", expected, sel)
            .split(' ')
            .map(str::to_string)
            .collect();
        self.pd_pack_post(n, words, cur, ops)
    }

    /// One of Pd's posts for a message a pd-mode `pack` does not take (`words`), as [`Self::pd_error_post`] makes it.
    fn pd_pack_post(
        &mut self,
        n: &Node,
        words: Vec<String>,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let refusal = diag!(
            "a message into `pack` from a scheduled del bang that vanilla Pd answers with \"{}\" is not modelled \
             by the static schedule",
            words.join(" ")
        );
        self.pd_error_post(n, words, refusal, cur, ops)
    }

    /// Pd's `trigger` (src/x_connective.c `trigger_list` / `trigger_anything`) in the pd modes, on the static
    /// schedule and the timed path, each outlet right to left. A bang, a float, a `symbol` message and a list go to
    /// `trigger_list`: a float outlet sends the first atom's float (a symbol reads 0, no atom 0), a symbol outlet
    /// the first atom's symbol (a float reads `float`, no atom `symbol`), an `l` outlet the atoms as a list, an `a`
    /// outlet the message and a bang outlet a bang; a `float` message first becomes its float
    /// ([`pd_trigger_msg`]). A message with another selector converts only to `a` and `b`: `trigger_anything`
    /// posts once for each other outlet and sends nothing there ([`Self::pd_trigger_any_post`]). The timed path
    /// takes an `s` outlet only when it reaches nothing but `print`s (`plan.rs` refuses it otherwise).
    fn pd_trigger(
        &mut self,
        n: &'a Node,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let s_ok = self.tq.is_none() || trigger_s_to_print(self.patch, &self.out, n);
        let casts = super::msg::trigger_casts_pd(n, s_ok)?;
        // A `trigger` of a class's expansion (`stripnote`, `ctlout`, ...): for another selector vanilla Pd's class
        // posts its own error, not the trigger's, so the static schedule refuses it and the timed path sends
        // nothing on that outlet.
        let user = !self.syn_origin.contains_key(&node.untyped());
        if !user
            && self.tq.is_none()
            && pd_trigger_f(msg).is_none()
            && casts.iter().any(|c| matches!(c, Cast::F | Cast::S))
        {
            return Err(
                cerr::<Diag>(n, super::symvals::PD_TRIGGER_ANY_REFUSAL).code(Code::RuntimeSymbol)
            );
        }
        let msg = pd_trigger_msg(msg);
        let msg = msg.as_ref();
        for k in (0..casts.len()).rev() {
            match casts[k] {
                Cast::A => self.emit(node.untyped(), OutletIdx::new(k), msg, cur, ops, depth)?,
                Cast::B => self.emit(
                    node.untyped(),
                    OutletIdx::new(k),
                    &[MAtom::Bang],
                    cur,
                    ops,
                    depth,
                )?,
                Cast::F => match pd_trigger_f(msg) {
                    Some(v) => self.emit(
                        node.untyped(),
                        OutletIdx::new(k),
                        &[MAtom::F(v)],
                        cur,
                        ops,
                        depth,
                    )?,
                    None if user => self.pd_trigger_any_post(n, 'f', cur, ops)?,
                    None => {}
                },
                Cast::S => match pd_trigger_s(msg) {
                    Some(s) => self.emit(
                        node.untyped(),
                        OutletIdx::new(k),
                        &sym_msg(s),
                        cur,
                        ops,
                        depth,
                    )?,
                    None if user => self.pd_trigger_any_post(n, 's', cur, ops)?,
                    None => {}
                },
                Cast::L => self.pd_trigger_l_out(n, k, msg, cur, ops, depth)?,
            }
        }
        Ok(())
    }

    /// Pd's `trigger_anything` post for a pd-mode `trigger`'s outlet of cast `cast` (`f`, `s` or `l`) on a message
    /// whose selector is not bang, float, symbol or list ([`Self::pd_error_post`]): the outlet sends nothing.
    fn pd_trigger_any_post(
        &mut self,
        n: &Node,
        cast: char,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let words = super::msg::pd_trigger_any_words();
        let refusal = diag!(
            "a message other than a bang, float, symbol or list into a `trigger` `{}` outlet from a scheduled del \
             bang (vanilla Pd posts \"{}\" at that time) is not modelled by the static schedule",
            cast,
            words.join(" ")
        ).code(Code::NoMethod);
        self.pd_error_post(n, words, refusal, cur, ops)
    }

    /// A pd-mode `trigger`'s `l` outlet `k` on `msg` ([`pd_trigger_l`]), on the static schedule and the timed path:
    /// the list it sends, or Pd's `trigger_anything` post ([`Self::pd_trigger_any_post`]: nothing is sent).
    fn pd_trigger_l_out(
        &mut self,
        n: &'a Node,
        k: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        match pd_trigger_l(msg) {
            PdTrigL::List(m) => {
                self.emit(n.index.untyped(), OutletIdx::new(k), &m, cur, ops, depth)
            }
            PdTrigL::Generic => self.pd_trigger_any_post(n, 'l', cur, ops),
            PdTrigL::BadArg => Err(cerr(n, PD_TRIGGER_L_BADARG_REFUSAL)),
        }
    }

    /// A `;` part whose destination is the dollar symbol `pat` (libpd / pdlang mode, `lower_pd_sends`): Pd's
    /// `binbuf_eval` realises it from the box's incoming message `args` (`src/m_binbuf.c` ~663-672) and sends `m` to
    /// what the name is bound to. The box is wired to one `[s NAME]` per name it can realise to
    /// (`dollsym::pd_dollsym_candidates`); the message goes to the one of the realised name. A reference the message
    /// does not supply, or a name no receive or table of the patch has, is refused (Pd posts an error).
    #[allow(clippy::too_many_arguments)]
    fn pd_dollsym_send(
        &mut self,
        n: &'a Node,
        node: usize,
        pat: &str,
        args: &[MAtom],
        m: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let name = super::dollsym::pd_realize_dollsym(pat, args).map_err(|k| {
            cerr::<Diag>(
                n,
                &super::dollsym::dollsym_dest_range_refusal(pat, k, args.len()),
            )
        })?;
        let dsts: Vec<(usize, InletIdx)> = self
            .out
            .get(&(node, OutletIdx::new(0)))
            .map(|v| {
                v.iter()
                    .filter(|(d, _)| self.send_name.get(d) == Some(&name))
                    .copied()
                    .collect()
            })
            .unwrap_or_default();
        if dsts.is_empty() {
            return Err(cerr(
                n,
                &super::dollsym::dollsym_dest_none_refusal(pat, &name),
            ));
        }
        let held = pd_empty_symbol(
            self.patch.compat.rules().message_rules() == MessageRules::Pd,
            m,
        );
        let m = held.as_deref().unwrap_or(m);
        for (d, di) in dsts {
            self.send(d, di, m, cur, ops, depth + 1)?;
        }
        Ok(())
    }

    /// A pd-mode message box's own methods (src/g_text.c): `set` replaces its contents with the message's atoms
    /// (`message_set`), with no output; `add`, `add2`, `addcomma`, `addsemi`, `adddollar`, `adddollsym` and `click`
    /// are refused by name, as is a `set` into a box with `,` / `;` parts. `true` when the message was one of them.
    fn pd_msg_method(
        &mut self,
        n: &'a Node,
        node: usize,
        inlet: InletIdx,
        msg: &[MAtom],
    ) -> Result<bool, Diag> {
        let sel = match msg.first() {
            Some(MAtom::Sym(s)) if inlet == InletIdx::new(0) => s.as_str(),
            _ => return Ok(false),
        };
        let seq = self.seq_origin.contains_key(&node)
            || super::msg::is_seq_msg_in(self.patch.compat, n)
            || super::dollsym::pd_dollsym_dest(n).is_some();
        match sel {
            "set" if !seq => {
                self.msg_set.insert(node, msg[1..].to_vec());
                Ok(true)
            }
            "set" | "add" | "add2" | "addcomma" | "addsemi" | "adddollar" | "adddollsym"
            | "click" => Err(cerr::<Diag>(
                n,
                &format!(
                    "a `{}` message into a message box (it edits the box's contents) is not modelled by the \
                     static loadbang schedule",
                    sel
                ),
            )
            .code(Code::StaticSchedule)),
            _ => Ok(false),
        }
    }
}
