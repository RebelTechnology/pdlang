//! Run-time queue path: the evaluator `QSim` that builds the dispatch program.

use super::host::{
    PD_NBX_SET_REFUSAL, PD_UNTIL_UNSTOPPED_REFUSAL, QUEUE_DEPTH_REFUSAL, QUEUE_FLAT_STMTS_REFUSAL,
    QUEUE_LOOP_REFUSAL, QUEUE_TARGETS_REFUSAL,
};
use super::msg::PdTrigL;
use super::prims::{PD_LIST_FROMSYM, PD_LIST_SYM_QUEUE_REFUSAL, PD_LIST_TOSYM};
use super::symvals::{
    pd_bang_qpost, pd_no_bang_box_q, pd_no_bang_entry, pd_pack_has_sym_slot, pd_sel_bang_qpost,
    pd_sel_has_method, pd_sel_list_q, pd_sel_nomethod_qpost, PD_ROUTE1, PD_SEL1,
    PD_SEL_ANY_REFUSAL, PD_TRIGGER_ANY_REFUSAL,
};
use super::{
    binop_arg_mode, binop_eval, binop_of, binop_of_mode, c_float_literal, case_hash, cerr,
    exp_clamp, float_obj_value, hv_hash_str, is_bang_obj, is_expr_obj, is_hv_prim, is_pd_array_box,
    is_pd_value_box, parse_msg_tokens, pd_array_count_dyn, pd_array_extreme, pd_array_name_inlet,
    pd_array_onset_dyn, pd_array_random_boxes, pd_array_random_init_state, pd_array_range,
    pd_array_refusal, pd_array_specs, pd_array_sum, pd_binop, pd_biquad_list, pd_cvtt_i32,
    pd_garray_list, pd_line_init, pd_mtab_len_key, pd_random_msg, pd_random_seed_of,
    pd_reader_refusal, pd_resize_len, pd_resize_lens, pd_tab_index, pd_table_contents,
    pd_table_defined, pd_table_list_written_only, pd_tabread4, pd_unop, pd_value_cell_node,
    pd_value_shape_refusal, phasor_phase_bits, plain_symbol, print_label, random_seed_of, rt_binop,
    rt_binop_ok, table_defs, trigger_casts, unop_eval, unop_of, unop_of_mode, vcf_q_values, Arg,
    BinOp, BoxAtom, Cast, CellOp, HashMap, HashSet, MAtom, Node, NodeKind, Patch, PdArrayOp,
    PdArraySpec, PdAtom, PdRandomMsg, PdResize, QAtom, QCond, QDelay, QProc, QShape, QStmt,
    QTarget, SynOrigin, UnOp, HOST_MAX_FLOATS, HOST_SEND_ANY, HOST_SEND_ANY_SHAPE_REFUSAL,
    HOST_SEND_NAMED_SHAPE_REFUSAL, HOST_SEND_SHAPE_REFUSAL, HOST_SEND_SHAPE_REFUSAL_PD, HV_CAST_B,
    HV_CEIL, HV_DELAY_SLOTS, HV_FLOOR, HV_IF, HV_LIST, HV_PACK, HV_RANDOM, HV_SLICE, HV_SWITCH,
    HV_TABLEN, HV_TABREAD, HV_TABWRITE, HV_TABW_CMD, HV_TABW_IN_SIZE, HV_TABW_IN_SR,
    HV_TABW_IN_STOP, HV_TABW_MSPS, HV_TABW_SET_REFUSAL, HV_TABW_SIZE, HV_TABW_START_REFUSAL,
    HV_TABW_VAL, HV_UNUSED_INLET, HV_VAR, MAX_DEPTH, MAX_QUEUE_TARGETS, PARAM_SEND_SHAPE_REFUSAL,
    PARAM_SEND_SHAPE_REFUSAL_PD, PD_ARRAY_DEFINE_MSG_REFUSAL, PD_ARRAY_RANGE_MAX_LEN,
    PD_ARRAY_RESIZE_REFUSAL, PD_ARRAY_WALK_MSG_REFUSAL, PD_BIQUAD_SET_REFUSAL, PD_LINE, PD_RANDOM,
    PD_SIGOBJ_COUPLING_REFUSAL, PD_TABLIST_ORDER_REFUSAL, PD_TABLIST_READ_REFUSAL,
    PD_TABLIST_RUNTIME_REFUSAL, PD_TABO_MSG_REFUSAL, PD_TABPLAY_MSG_REFUSAL,
    PD_TABPLAY_SET_REFUSAL, PD_TABW_FLOAT_REFUSAL, PD_TABW_MSG_REFUSAL, PD_TABW_SET_REFUSAL,
    PD_TIMER, PD_VALUE_ARGS_REFUSAL, PD_VALUE_INLET_REFUSAL, PD_VALUE_SEND_REFUSAL,
    PD_VALUE_SYMBOL_REFUSAL, PD_VCOMMON, PL_GOT, PL_GRAIN, PL_IN1, PL_SET, PL_TARGET, QE,
    QUEUE_BINOP_REFUSAL, QUEUE_OBJ_REFUSAL, QUEUE_OSC_PHASE_REFUSAL, QUEUE_PERIOD_REFUSAL,
    QUEUE_REMOTE_REFUSAL, QUEUE_VALUE_REFUSAL, QV, RANDOM_SEED_RANGE_REFUSAL, TRIGGER_S_REFUSAL,
};
use super::{PD_SYMBOL, QUEUE_SYMID_REFUSAL, QUEUE_SYMID_ROUTE_REFUSAL};
use crate::control::CellId;
use pdlang_front::compat::{
    ArithRules, ClassModel, HostRules, MessageRules, OrderRules, RefusalText, SignalInletRule,
    TableModel,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::OutletIdx;

// ---- the queue path: the evaluator ----------------------------------------------

/// The message box's own methods besides `set` that edit its contents (src/g_text.c `message_add`, `message_add2`,
/// `message_addcomma`, `message_addsemi`, `message_adddollar`, `message_adddollsym`).
pub(super) const PD_MSG_EDIT_SELECTORS: &[&str] = &[
    "add",
    "add2",
    "addcomma",
    "addsemi",
    "adddollar",
    "adddollsym",
];
pub(super) const QUEUE_MSG_EDIT_REFUSAL: &str = "an `add` / `add2` / `addcomma` / `addsemi` / `adddollar` / \
     `adddollsym` message into a message box (it edits the box's contents) is not modelled on the run-time queue";
pub(super) const QUEUE_MSG_SET_BOX_REFUSAL: &str = "a `set` message into a message box is modelled on the run-time \
     queue only for a box of one message of floats and symbols (no `$k`, `,` or `;`, wired to no `send`) that a \
     message box starting with `set` is wired into";
pub(super) const QUEUE_MSG_SET_SHAPE_REFUSAL: &str = "a `set` message into a message box is modelled on the run-time \
     queue only with the atoms of a shape the box holds or a message box starting with `set` wired into it gives: the \
     same symbols, floats at the same places (a run-time symbol, or another shape, gives the box one the patch does \
     not show)";

/// A message's element 1 when it is a FLOAT -- what hvcc's cBinop / cBinop_k
/// read as the right operand of a list into the left inlet (`msg_isFloat(m, 1)`). A single float, a bang or a
/// non-float element 1 gives None.
pub(super) fn list_operand(msg: &[QAtom]) -> Option<QV> {
    match (msg.first(), msg.get(1)) {
        (Some(QAtom::F(_)), Some(QAtom::F(v))) => Some(v.clone()),
        _ => None,
    }
}

/// `cList_trim` (HvControlList.c:72-94) on a run-time message: a leading `list` / `symbol` is dropped (a lone one
/// leaves a bang).
fn q_list_trim(m: &[QAtom]) -> Vec<QAtom> {
    match m.first() {
        Some(QAtom::Sym(s)) if s == "list" || s == "symbol" => {
            if m.len() <= 1 {
                vec![QAtom::Bang]
            } else {
                m[1..].to_vec()
            }
        }
        _ => m.to_vec(),
    }
}

/// `cList_combine_lists` (:43-69): a, then b, a lone bang contributing nothing; nothing at all gives a bang.
fn q_list_combine(a: &[QAtom], b: &[QAtom]) -> Vec<QAtom> {
    let empty = |x: &[QAtom]| x.len() == 1 && x[0] == QAtom::Bang;
    let mut n = Vec::new();
    if !empty(a) {
        n.extend_from_slice(a);
    }
    if !empty(b) {
        n.extend_from_slice(b);
    }
    if n.is_empty() {
        n.push(QAtom::Bang);
    }
    n
}

/// `cList_untrim` (:109-126): a list whose element 0 is a symbol gets `symbol` (one element) or `list` in front.
pub(super) fn q_list_untrim(m: &[QAtom]) -> Vec<QAtom> {
    if matches!(m.first(), Some(QAtom::Sym(_))) {
        let tag = if m.len() == 1 { "symbol" } else { "list" };
        let mut n = vec![QAtom::Sym(tag.to_string())];
        n.extend_from_slice(m);
        n
    } else {
        m.to_vec()
    }
}

/// The `__list` types the queue lowers in the pd modes ([`QSim::pd_list_q`]).
const PD_QUEUE_LIST_TYPES: [&str; 5] = ["append", "prepend", "split", "trim", "length"];

/// The prefix of a pd-mode `list store` refusal on the run-time queue ([`QSim::pd_list_store_q`]); the cause follows.
pub(super) const PD_LSTORE_QUEUE_REFUSAL: &str = "the run-time control queue models a pd-mode `list store` only with \
     message boxes of constant atoms into its right inlet and a bang, a float, a `symbol`, a list or `send NAME` into \
     its left inlet";

/// The atoms `[get onset count(` takes out of a stored list of `len` atoms (src/x_list.c `list_store_get`): `count`
/// atoms from `onset`, one for a count of 0, the rest of the list for a negative count; `None` (Pd's bang out of
/// outlet 1) when that range is empty or leaves the list.
fn pd_list_store_get_range(len: usize, onset: i64, count: i64) -> Option<std::ops::Range<usize>> {
    let len = len as i64;
    let count = match count {
        0 => 1,
        c if c < 0 => len - onset,
        c => c,
    };
    if count <= 0 || onset < 0 || onset + count > len {
        return None;
    }
    Some(onset as usize..(onset + count) as usize)
}

/// A message's atoms as Pd's `list` methods of x_list.c see them, and whether it is a message of another selector
/// (an `_anything` method, whose atoms are the selector and its arguments): a bang is the empty list, `list a b` the
/// list `a b`, `symbol s` the list `s` and `float f` the list `f` (`pd_defaultbang` / `_symbol` / `_float`, m_class.c).
fn pd_msg_atoms(msg: &[QAtom]) -> (Vec<QAtom>, bool) {
    match msg {
        [QAtom::Bang] => (Vec::new(), false),
        [QAtom::Sym(s)] if s == "bang" || s == "list" => (Vec::new(), false),
        [QAtom::Sym(s)] if s == "symbol" => (vec![QAtom::Sym(String::new())], false),
        [QAtom::Sym(s), rest @ ..] if s == "list" => (rest.to_vec(), false),
        [QAtom::Sym(s), a] if s == "symbol" || s == "float" => (vec![a.clone()], false),
        [QAtom::Sym(_), ..] => (msg.to_vec(), true),
        _ => (msg.to_vec(), false),
    }
}

/// A pd-mode message box's message whose first atom is `list`, followed by a float and at least one more atom, as
/// the queue holds a list of floats: the atoms after `list`. Pd's message box sends `list a b ...` with
/// `outlet_list` of the atoms after the selector (`messresponder_list`, src/g_text.c), which is the message a box of
/// those atoms alone sends (`binbuf_eval`, src/m_binbuf.c, sends two atoms or more led by a float as a list), so a
/// consumer sees no `list` word (`print` writes `0 7`, `unpack` sends the first float out of its outlet 0). `list 4`
/// keeps its word: a box `4` sends a float, which a class with a list method takes by another method. A list led by
/// a symbol keeps it too: without it the queue's message would be the selector `foo` (`outlet_anything`).
pub(super) fn pd_box_list(m: Vec<QAtom>) -> Vec<QAtom> {
    match m.as_slice() {
        [QAtom::Sym(s), QAtom::F(_), _, ..] if s == "list" => m[1..].to_vec(),
        _ => m,
    }
}

/// The queue's [`super::msg::pd_float_badarg`]: a pd-mode message box's `float` message whose first argument is not
/// a float (a symbol, a run-time symbol or `bang`), which Pd's responder drops with its `badarg` post. A first
/// argument is a float or a run-time symbol by the box's text and its `$k`'s type, so the drop is the same at every
/// dispatch.
pub(super) fn pd_float_badarg_q(m: &[QAtom]) -> bool {
    matches!(m, [QAtom::Sym(s), a, ..] if s == "float" && !matches!(a, QAtom::F(_)))
}

/// The queue's [`super::msg::pd_responder_cut`]: a pd-mode message box's message as its responder sends it on,
/// `float <f> ...` the float `f`, `bang ...` `bang`, `symbol <s> ...` `symbol s`. A selector is known at compile
/// time (a run-time symbol leading the message is `anything`, sent whole), so the cut is the same at every dispatch.
pub(super) fn pd_responder_cut_q(mut m: Vec<QAtom>) -> Vec<QAtom> {
    match m.as_slice() {
        [QAtom::Sym(s)] if s == "float" => vec![QAtom::F(QV::K(0.0))],
        [QAtom::Sym(s), QAtom::F(v), ..] if s == "float" => vec![QAtom::F(v.clone())],
        [QAtom::Bang, ..] => vec![QAtom::Bang],
        [QAtom::Sym(s), ..] if s == "bang" => vec![QAtom::Bang],
        [QAtom::Sym(s), _, ..] if s == "symbol" => {
            m.truncate(2);
            m
        }
        _ => m,
    }
}

/// The queue's [`super::sim::pd_float_sel`]: a pd-mode `route` case's or `list trim`'s message led by the symbol
/// `float` as the float its receiver takes, refused when a non-float follows `float` (the receiver's `badarg`).
/// The selector is known at compile time ([`pd_responder_cut_q`]), so the cut is the same at every dispatch.
fn pd_float_sel_q(n: &Node, m: Vec<QAtom>) -> Result<Vec<QAtom>, Diag> {
    if !matches!(m.first(), Some(QAtom::Sym(s)) if s == "float") {
        return Ok(m);
    }
    if pd_float_badarg_q(&m) {
        return Err(cerr(n, super::sim::PD_FLOAT_SEL_BADARG_REFUSAL));
    }
    Ok(pd_responder_cut_q(m))
}

/// The pd modes: the message an inlet receives for a bare `symbol` or a `symbol` whose first argument is a float
/// (`[symbol $1(` fed a float), `symbol ""` (`pd_typedmess` gives the symbol method the empty symbol unless a symbol
/// argument follows; the static schedule's `pd_empty_symbol`, sim.rs). A run-time symbol argument keeps its symbol.
/// `None`: unchanged.
pub(super) fn pd_empty_symbol_q(pd: bool, m: &[QAtom]) -> Option<Vec<QAtom>> {
    match m {
        [QAtom::Sym(s)] | [QAtom::Sym(s), QAtom::F(_), ..] if pd && s == "symbol" => {
            Some(vec![m[0].clone(), QAtom::Sym(String::new())])
        }
        _ => None,
    }
}

/// libpd / pdlang mode: the atoms `print` writes for a `list` message (`print_list`, src/x_interface.c): a list led
/// by a float with no selector (`list 4` prints `4`), a list of one symbol as `symbol s`, the empty list (a bare
/// `[list(` box) as `bang` (`print_list` with no atom calls `print_bang`); any other message as it is.
pub(super) fn pd_print_list(m: Vec<QAtom>) -> Vec<QAtom> {
    match m.as_slice() {
        [QAtom::Sym(s)] if s == "list" => vec![QAtom::Bang],
        [QAtom::Sym(s), QAtom::F(_), ..] if s == "list" => m[1..].to_vec(),
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_))] if s == "list" => {
            vec![QAtom::Sym("symbol".into()), a.clone()]
        }
        _ => m,
    }
}

/// Whether `msg` is the empty list as the queue holds it: a bare `list` word (a `[list(` box, `messresponder_list`
/// with no atom, src/g_text.c).
pub(super) fn is_pd_empty_list(msg: &[QAtom]) -> bool {
    matches!(msg, [QAtom::Sym(s)] if s == "list")
}

/// The Pd class of a value object made from the user's box of class `class` (its origin), for the methods
/// `pdfloat_class` / `pdint_class` have beside bang and float (src/x_connective.c `pdfloat_setup`, `pdint_setup`):
/// `float` for `f` / `float`, `int` for `int` / `i`; `None` for any other box a `__var` is made of (a value GUI's).
pub(super) fn pd_value_class(class: &str) -> Option<&'static str> {
    match class {
        "f" | "float" => Some("float"),
        "int" | "i" => Some("int"),
        _ => None,
    }
}

/// Pd's post for a message `sel ...` into inlet `inlet` of a pd-mode value object of Pd class `class` (`float` /
/// `int`, [`pd_value_class`]) that the class has no method for, as `pd_typedmess` (src/m_class.c) dispatches it:
/// inlet 0, a selector other than bang, float, symbol, list, pointer and `send` reaches `pd_defaultanything`
/// (`float: no method for 'set'`); inlet 1 is a `floatinlet_new` (src/m_obj.c), whose `inlet_wrong` answers a
/// selector other than float (`inlet: expected 'float' but got 'symbol'`). Nothing is stored or output. `None` for
/// the selectors [`pd_value_method`] and the float and list paths handle.
pub(super) fn pd_value_nomethod(class: &str, inlet: InletIdx, sel: &str) -> Option<Vec<String>> {
    match (inlet.index(), sel) {
        (_, "float" | "list" | "bang" | "pointer") => None,
        (0, "send" | "symbol") => None,
        (0, _) => Some(super::prims::pd_nomethod_words(class, sel)),
        (1, _) => Some(pd_floatinlet_wrong_words(sel)),
        _ => None,
    }
}

/// The words of a float inlet's (`floatinlet_new`, src/m_obj.c) `inlet_wrong` post for a message Pd hands it as
/// selector `sel` (`bang`, `list`, `symbol` or another selector): `inlet: expected 'float' but got '<sel>'`.
pub(super) fn pd_floatinlet_wrong_words(sel: &str) -> Vec<String> {
    ["inlet:", "expected", "'float'", "but", "got"]
        .iter()
        .map(|w| w.to_string())
        .chain([format!("'{}'", sel)])
        .collect()
}

/// The cases of the `route` that stands for Pd's float inlet in the pd modes' midiout text (`PD_LIB_MIDIOUT`).
const PD_FLOAT_INLET_CASES: [&str; 4] = ["bang", "symbol", "float", "list"];

/// The case outlet (the `list` case) a message takes at the `route` standing for Pd's float inlet
/// ([`QSim::pd_float_inlet_route`]) where Pd's float inlet and Pd's `route` disagree: an empty list and a list of
/// one symbol. The float inlet's class has no bang or symbol method, so `pd_defaultlist` (src/m_class.c at f009fd8d)
/// hands both to its anything method, `inlet_wrong`, with the selector `list`; Pd's `route_list` reads them as a
/// bang and a symbol. `None`: any other message, which the `route` rule routes as Pd's float inlet does.
fn pd_float_inlet_list_case(n: &Node, msg: &[QAtom]) -> Option<usize> {
    match msg {
        [QAtom::Sym(s)] | [QAtom::Sym(s), QAtom::Sym(_) | QAtom::Id(_)] if s == "list" => n
            .args
            .iter()
            .position(|a| matches!(a, Arg::Sym(c) if c == "list")),
        _ => None,
    }
}

/// Can the pd-mode value cell `node` (stored value `init` at creation), made from a box of class `f` / `float`, be a
/// value GUI's cell rather than the user's own box? `desugar_gui` makes an unnamed `floatatom` a plain `f` and an
/// unnamed `nbx`, slider, radio or `knob` a `float 0`, each marked by a comment ([`super::desugar::is_gui_cell`]); a
/// named or `-fhost-gui`-listed GUI's cell is told apart by its generated receive / send box or the box table. A GUI
/// has methods (`set`, ...) Pd's `float` class lacks, so [`pd_value_nomethod`]'s left-inlet post is not made for such
/// a cell (an unnamed vanilla GUI's makes its class's own, [`pd_gui_cell_nomethod`]). A cell of no known box may be
/// one too.
pub(super) fn pd_value_maybe_gui(p: &Patch, origin: &SynOrigin, node: usize, init: f32) -> bool {
    let Some((o, class)) = origin.get(&node) else {
        return true;
    };
    if matches!(class.as_str(), "f" | "float") && init == 0.0 && super::desugar::is_gui_cell(p, *o)
    {
        return true;
    }
    let org = o.to_string();
    super::host::listed_gui_boxes()
        .iter()
        .any(|b| b.node == Some(*o))
        || p.nodes
            .iter()
            .any(|m| m.body.len() == 3 && m.body[0] == super::GUI_GEN_TAG && m.body[2] == org)
}

/// The Pd class whose name a vanilla value GUI's posts carry and the selectors it has a method for beside bang,
/// float, symbol and list, by the class `desugar_gui` records for the GUI's cell: `gatom` (src/g_text.c
/// `g_text_setup`), `nbx` (src/g_numbox.c `g_numbox_setup`), `hsl` for both sliders (src/g_slider.c
/// `g_slider_setup`: `vsl` is a creator of the one class) and `hradio` for both radios (src/g_radio.c
/// `g_radio_setup`). `None` for another GUI: ELSE's `knob` is an external, whose methods are its library's.
fn pd_gui_methods(gui: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match gui {
        "floatatom" => ("gatom", &["set", "param"]),
        "nbx" => (
            "nbx",
            &[
                "click",
                "motion",
                "dialog",
                "loadbang",
                "set",
                "size",
                "delta",
                "pos",
                "range",
                "color",
                "send",
                "receive",
                "label",
                "label_pos",
                "label_font",
                "log",
                "lin",
                "init",
                "log_height",
                "zoom",
            ],
        ),
        "hsl" | "vsl" => (
            "hsl",
            &[
                "click",
                "motion",
                "dialog",
                "loadbang",
                "set",
                "size",
                "delta",
                "pos",
                "range",
                "color",
                "send",
                "receive",
                "label",
                "label_pos",
                "label_font",
                "log",
                "lin",
                "init",
                "steady",
                "orientation",
                "zoom",
            ],
        ),
        "hradio" | "vradio" => (
            "hradio",
            &[
                "click",
                "dialog",
                "loadbang",
                "set",
                "size",
                "delta",
                "pos",
                "color",
                "send",
                "receive",
                "label",
                "label_pos",
                "label_font",
                "init",
                "number",
                "orientation",
                "zoom",
                "single_change",
                "double_change",
            ],
        ),
        _ => return None,
    })
}

/// What a message of selector `sel` into the left inlet of the pd-mode value cell `node` (stored value `init` at
/// creation) does when the cell is an unnamed vanilla value GUI's ([`super::desugar::gui_cell_class`], no
/// generated receive or send box, not `-fhost-gui`-listed): `Some(Some(Post))`, the GUI class's
/// `pd_defaultanything` post (`gatom: no method for 'foo'`), for a selector the class has no method for
/// ([`pd_gui_methods`]; `symbol` too for a class with neither a symbol nor a list method, as `pd_defaultsymbol`
/// hands it on, src/m_class.c); `Some(Some(Float(0)))` for `symbol` into a `gatom`, whose `gatom_symbol` stores
/// `atom_getfloat` of the symbol, 0, and outputs it (src/g_text.c); `Some(None)` for a selector another of its
/// methods takes (`symbol` into an `nbx` included), whose message keeps its refusal; `None` for bang, float, list
/// and pointer, which take the `float` cell's paths, or another cell, whose `float` / `int` methods hold.
pub(super) fn pd_gui_cell_nomethod(
    p: &Patch,
    origin: &SynOrigin,
    node: usize,
    init: f32,
    sel: &str,
) -> Option<Option<PdValMeth>> {
    if matches!(sel, "float" | "list" | "bang" | "pointer") {
        return None;
    }
    let (o, user) = origin.get(&node)?;
    if !matches!(user.as_str(), "f" | "float") || init != 0.0 {
        return None;
    }
    let cls = super::desugar::gui_cell_class(p, *o)?;
    let org = o.to_string();
    let named = super::host::listed_gui_boxes()
        .iter()
        .any(|b| b.node == Some(*o))
        || p.nodes
            .iter()
            .any(|m| m.body.len() == 3 && m.body[0] == super::GUI_GEN_TAG && m.body[2] == org);
    let (pd_class, meths) = pd_gui_methods(cls).filter(|_| !named)?;
    Some(match (sel, pd_class) {
        ("symbol", "gatom") => Some(PdValMeth::Float(0.0)),
        ("symbol", "nbx") => None,
        (s, _) if meths.contains(&s) => None,
        (s, _) => Some(PdValMeth::Post(super::prims::pd_nomethod_words(
            pd_class, s,
        ))),
    })
}

/// Does the build expose only the receives it lists (`--host-receive`, the driver's default rule) and not `nm`, and
/// does no constant `send NAME` message of `p` name it ([`super::host::pd_send_msg_names`])? A connected receive of
/// such a name with no sender the no-sender proof counts is removed before any route sees it
/// (`without_unexposed_recvs`); the proof counts a message box's constant `send` message but not one built from
/// other boxes, so a pd-mode `float` / `int` `send` of such a name that finds no receive cannot tell Pd's `no such
/// object` from a dropped receive.
pub(super) fn pd_value_send_unlisted(p: &Patch, nm: &str) -> bool {
    matches!(super::host_receives(), Some(l) if !l.iter().any(|x| x == nm))
        && !super::host::pd_send_msg_names(p).contains(nm)
}

/// The first argument of a message into a pd-mode `float` / `int`, as [`pd_value_method`] reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PdValArg<'s> {
    /// No argument.
    Missing,
    /// A float atom (a constant or a run-time value).
    Num,
    /// A constant symbol's text.
    Sym(&'s str),
    /// A symbol known only at run time.
    RtSym,
}

/// What a pd-mode `float` / `int` does with a `send` or `symbol` message ([`pd_value_method`]).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PdValMeth {
    /// `pdfloat_send` / `pdint_send`: the stored value (an `int`'s truncated) to what the name is bound to.
    Send(String),
    /// `pdfloat_symbol` on text strtod converts: the value (rounded to a float) stored and output.
    Float(f32),
    /// Pd's console error, its words; nothing is stored or output.
    Post(Vec<String>),
    /// Not modelled: the refusal text.
    Refuse(String),
}

/// A message `sel arg ...` into the pd-mode value object of Pd class `class` (`float` / `int`,
/// [`pd_value_class`]), as `pd_typedmess` (src/m_class.c) dispatches it, for the selectors `send` and `symbol`;
/// `None` for another selector. `send` takes one `A_SYMBOL`: without one (none, or a float) Pd posts `bad arguments`.
/// A `symbol` message reaches the class's symbol method with its symbol, or the empty symbol when its argument is
/// not one; `float`'s converts the text with strtod ([`pd_strtod`]) and posts `couldn't convert` when nothing
/// reads as a number; `int` has none (`no method for 'symbol'`). A run-time symbol is refused: its text is not
/// held.
pub(super) fn pd_value_method(class: &str, sel: &str, arg: PdValArg) -> Option<PdValMeth> {
    let w = |s: &[&str]| PdValMeth::Post(s.iter().map(|x| x.to_string()).collect());
    let obj = format!("'{}'", class);
    Some(match (sel, arg) {
        ("send" | "symbol", PdValArg::RtSym) => {
            PdValMeth::Refuse(super::host::PD_VALUE_RTSYM_REFUSAL.to_string())
        }
        ("send", PdValArg::Sym(nm)) => PdValMeth::Send(nm.to_string()),
        ("send", _) => w(&[
            "bad",
            "arguments",
            "for",
            "message",
            "'send'",
            "to",
            "object",
            &obj,
        ]),
        ("symbol", _) if class == "int" => {
            PdValMeth::Post(super::prims::pd_nomethod_words(class, "symbol"))
        }
        ("symbol", a) => {
            let s = match a {
                PdValArg::Sym(s) => s,
                _ => "",
            };
            match pd_strtod(s) {
                Ok(Some(v)) => PdValMeth::Float(v as f32),
                Ok(None) => w(&["couldn't", "convert", s, "to", "float"]),
                Err(why) => PdValMeth::Refuse(format!("{} (`{}`)", why, s)),
            }
        }
        _ => return None,
    })
}

/// C's `strtod` in the "C" locale (glibc), as Pd's `pdfloat_symbol` calls it on a symbol's text: the value of the
/// longest prefix after leading white space that reads as a number, or `Ok(None)` when none does (no character
/// read: Pd's `couldn't convert` case). A decimal prefix (digits with an optional point and exponent) is read by
/// Rust's parser, correctly rounded as glibc's is (an overflow is an infinity, an underflow 0); `inf` /
/// `infinity` and `nan` by name, in any case (a `nan(...)` payload is not read); a `0x` prefix with a hexadecimal
/// digit is a hexadecimal float (`p` exponent), converted exactly when its significant bits fit 53 and its value
/// is a normal double, else refused ([`super::host::PD_VALUE_HEX_REFUSAL`]).
pub(super) fn pd_strtod(s: &str) -> Result<Option<f64>, &'static str> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let neg = match b.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let sign = |v: f64| if neg { -v } else { v };
    let low = |k: usize| b.get(k).map(|c| c.to_ascii_lowercase());
    let word = |w: &str| w.bytes().enumerate().all(|(k, c)| low(i + k) == Some(c));
    if word("inf") {
        return Ok(Some(sign(f64::INFINITY)));
    }
    if word("nan") {
        return Ok(Some(sign(f64::NAN)));
    }
    let hex = |k: usize| b.get(k).is_some_and(|c| c.is_ascii_hexdigit());
    if b.get(i) == Some(&b'0')
        && matches!(b.get(i + 1), Some(b'x' | b'X'))
        && (hex(i + 2) || (b.get(i + 2) == Some(&b'.') && hex(i + 3)))
    {
        return pd_strtod_hex(&b[i + 2..]).map(|v| Some(sign(v)));
    }
    let dec = |k: usize| b.get(k).is_some_and(|c| c.is_ascii_digit());
    let mut j = i;
    while dec(j) {
        j += 1;
    }
    let mut digits = j > i;
    if b.get(j) == Some(&b'.') {
        j += 1;
        while dec(j) {
            j += 1;
            digits = true;
        }
    }
    if !digits {
        return Ok(None);
    }
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let mut k = j + 1;
        if matches!(b.get(k), Some(b'+' | b'-')) {
            k += 1;
        }
        if dec(k) {
            while dec(k) {
                k += 1;
            }
            j = k;
        }
    }
    // Digits with an optional point (`5.`, `.5`) and exponent: Rust's grammar takes each.
    let v: f64 = s[i..j].parse().expect("a decimal prefix parses");
    Ok(Some(sign(v)))
}

/// The hexadecimal float after strtod's `0x` ([`pd_strtod`]): hex digits, an optional point and hex digits, an
/// optional `p` exponent, exactly (a value of more than 53 significant bits, subnormal or past the largest double
/// is refused).
fn pd_strtod_hex(b: &[u8]) -> Result<f64, &'static str> {
    let refuse = super::host::PD_VALUE_HEX_REFUSAL;
    let mut m: u64 = 0;
    // The binary exponent of `m`'s last bit.
    let mut e: i64 = 0;
    let mut i = 0;
    let mut frac = false;
    loop {
        match b.get(i) {
            Some(b'.') if !frac => frac = true,
            Some(c) if c.is_ascii_hexdigit() => {
                let d = (*c as char).to_digit(16).expect("hex digit") as u64;
                if m >> 56 != 0 {
                    // No room for the digit: only a zero digit leaves the value as it is.
                    if d != 0 {
                        return Err(refuse);
                    }
                    if !frac {
                        e += 4;
                    }
                } else {
                    m = m * 16 + d;
                    if frac {
                        e -= 4;
                    }
                }
            }
            _ => break,
        }
        i += 1;
    }
    if matches!(b.get(i), Some(b'p' | b'P')) {
        let mut k = i + 1;
        let neg = match b.get(k) {
            Some(b'-') => {
                k += 1;
                true
            }
            Some(b'+') => {
                k += 1;
                false
            }
            _ => false,
        };
        if b.get(k).is_some_and(|c| c.is_ascii_digit()) {
            let mut x: i64 = 0;
            while let Some(c) = b.get(k).filter(|c| c.is_ascii_digit()) {
                x = (x * 10 + (c - b'0') as i64).min(1 << 20);
                k += 1;
            }
            e += if neg { -x } else { x };
        }
    }
    if m == 0 {
        return Ok(0.0);
    }
    let tz = m.trailing_zeros();
    m >>= tz;
    e += tz as i64;
    if m >= 1 << 53 {
        return Err(refuse);
    }
    let top = 63 - m.leading_zeros() as i64 + e;
    if !(-1022..=1023).contains(&top) {
        return Err(refuse);
    }
    let pow2 = |k: i64| f64::from_bits(((k + 1023) as u64) << 52);
    // `m * 2^e` in two exact steps, each power of two a normal double.
    let h = e / 2;
    Ok(m as f64 * pow2(h) * pow2(e - h))
}

/// libpd / pdlang mode: whether an `unpack` slot of type `slot` sends atom `a` (`unpack_list`, src/x_connective.c:
/// the atom's type must be the slot's). A pd-mode `unpack`'s `__slice` holds its slot's creation word as its third
/// argument (`expand::pd_unpack_typed_tmpl`), typed by its first letter as `unpack_new` does: `s` a symbol, `p` a
/// pointer (which no queue atom is), anything else a float. A slice without one sends every atom.
pub(super) fn pd_unpack_slot_takes(slot: Option<&Arg>, a: &QAtom) -> bool {
    match slot {
        Some(Arg::Sym(t)) if t.starts_with('s') => matches!(a, QAtom::Sym(_) | QAtom::Id(_)),
        Some(Arg::Sym(t)) if t.starts_with('p') => false,
        Some(_) => matches!(a, QAtom::F(_)),
        None => true,
    }
}

/// libpd / pdlang mode: the message `unpack`'s outlet sends for atom `a` of the list it splits (`unpack_list`,
/// src/x_connective.c): `outlet_float` of a float, `outlet_symbol` of a symbol (the queue's `symbol s` message).
pub(super) fn pd_unpack_out(a: &QAtom) -> Vec<QAtom> {
    match a {
        QAtom::Sym(_) | QAtom::Id(_) => vec![QAtom::Sym("symbol".into()), a.clone()],
        _ => vec![a.clone()],
    }
}

/// One atom of a pd-mode list's stored list held in queue cells ([`LStore::Cells`]): a float in its own state cell
/// (the creation atom at init, then each right-inlet message's atom), or an atom every message stores the same.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum LSlot {
    Cell(u32),
    K(QAtom),
}

/// How a pd-mode `list append` / `prepend` / `split` keeps its stored list (`x_alist`; `split`: `x_f`) on the queue.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum LStore {
    /// A compile-time value (the trimmed atoms; `split`: its point as one float): no right-inlet message, or only
    /// constants the init target sends ([`QSim::lprep_init_fed`]).
    Static(Vec<QAtom>),
    /// A right inlet some other target feeds: the list has one shape for its whole run, its creation atoms' (every
    /// right-inlet message must have it), with each float in a cell.
    Cells(Vec<LSlot>),
}

/// A pd-mode list's stored list ([`QSim::lprep`]) and how often the init target replaced a [`LStore::Static`] one
/// after a left-inlet dispatch had read it ([`QSim::lprep_epoch`]).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LPrep {
    pub(super) store: LStore,
    pub(super) later: u32,
}

/// One atom of a shape a message box may hold ([`MsgCells::shapes`]).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum MsgAtom {
    /// A float: a run-time value, held in the value cell of its place.
    F,
    /// A constant atom (a symbol, or `bang`), the same in every message of the shape.
    K(QAtom),
}

impl MsgAtom {
    /// Does the atom `a` of a `set` fit this place? A float fits a float place; a symbol (or `bang`) the same
    /// constant. A run-time symbol fits none: the box would hold a symbol no generated output has.
    fn fits(&self, a: &QAtom) -> bool {
        let word = |a: &QAtom| match a {
            QAtom::Bang => Some("bang".to_string()),
            QAtom::Sym(s) => Some(s.clone()),
            _ => None,
        };
        match self {
            MsgAtom::F => matches!(a, QAtom::F(_)),
            MsgAtom::K(k) => word(k).is_some() && word(k) == word(a),
        }
    }
}

/// A message box's own shape and its float at each place ([`QSim::pd_msg_box_shape`]).
type BoxShape = (Vec<MsgAtom>, Vec<f32>);

/// libpd / pdlang mode: the state of a message box a `set` may replace the atoms of ([`QSim::pd_msg_cells`]).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct MsgCells {
    /// One value cell per place of the longest shape the box can hold, each the box's own float there at creation
    /// (0 past its atoms and at its constants). A shape's float at place `i` is held in cell `i`.
    pub(super) vals: Vec<u32>,
    /// The shapes the box can hold (its own and each wired setter part's, once each): those of floats alone first,
    /// by count ascending, then the others, the box's own first, then the setters' in node order.
    pub(super) shapes: Vec<Vec<MsgAtom>>,
    /// The cell holding the code of the box's current shape ([`MsgCells::code`]; its own at creation), when
    /// `shapes` holds more than one.
    pub(super) shape: Option<u32>,
}

impl MsgCells {
    /// The code of shape `i` in the shape cell: a shape of floats alone is coded by its count, any other by -1, -2,
    /// ... in `shapes` order, so no two shapes share a code.
    fn code(&self, i: usize) -> f32 {
        let floats = self
            .shapes
            .iter()
            .take_while(|s| s.iter().all(|a| *a == MsgAtom::F))
            .count();
        if i < floats {
            self.shapes[i].len() as f32
        } else {
            -((i - floats + 1) as f32)
        }
    }
}

/// The wires into each node, `(sender, outlet, inlet)` in edge order: the reverse of [`QSim::out`], built once per
/// graph and shared by every pass's sim, so asking for a node's senders does not scan every outlet's wires.
pub(super) type WiresIn = std::rc::Rc<HashMap<usize, Vec<(usize, OutletIdx, InletIdx)>>>;

/// [`WiresIn`] of the edges `(src, outlet, dst, inlet)`, in their order.
pub(super) fn wires_in(
    edges: impl Iterator<Item = (usize, OutletIdx, usize, InletIdx)>,
) -> WiresIn {
    let mut m: HashMap<usize, Vec<(usize, OutletIdx, InletIdx)>> = HashMap::new();
    for (s, o, d, i) in edges {
        m.entry(d).or_default().push((s, o, i));
    }
    std::rc::Rc::new(m)
}

/// Clone: a host target's optional arm is generated on the sim and the sim restored from a copy when the arm does
/// not compile ([`QSim::arm_save`]).
#[derive(Clone)]
pub(super) struct QSim<'a> {
    pub(super) p: &'a Patch,
    pub(super) pos: HashMap<usize, usize>,
    pub(super) out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    /// The same wires by destination ([`WiresIn`]).
    pub(super) wires_in: WiresIn,
    pub(super) send_name: HashMap<usize, String>,
    /// The extern MIDI output sends: node -> (hvcc hash, float count).
    pub(super) host_send: HashMap<usize, (u32, u32)>,
    /// The extern PARAMETER sends: node -> hvcc hash (1..=4 floats or a bang).
    pub(super) param_send: HashMap<usize, u32>,
    /// The `--host-send` names a plain send uses -> hvcc hash: a message sent to such a name calls the host output
    /// hook first, as an extern parameter send's does ([`QSim::send_to_name`]).
    pub(super) named_send: std::collections::BTreeMap<String, u32>,
    pub(super) bus: HashMap<String, Vec<usize>>,
    pub(super) stateful: HashSet<usize>,
    /// libpd / pdlang mode, the binops whose left inlet may get a bang (they keep
    /// Pd's `x_f1`), and each one's `x_f1` cell once allocated (0 at creation).
    pub(super) pd_f1: HashSet<usize>,
    pub(super) pd_f1_cell: HashMap<usize, u32>,
    /// libpd / pdlang mode, an ELSE `receiver`'s cells besides its first name slot's, by (node, use): its second name
    /// slot, the realised names a bang sends out, its slots' ranks among the bindings of shared names and its learn
    /// mode (elsereceiver.rs).
    pub(super) er_cells: HashMap<(usize, u8), u32>,
    /// libpd / pdlang mode, the receivers' shared names once asked for (elsereceiver.rs `er_sets`).
    pub(super) er_sets: Option<std::rc::Rc<super::elsereceiver::ErSets>>,
    /// libpd / pdlang mode, the one ELSE `receiver` fed `learn` so far (elsereceiver.rs).
    pub(super) er_learner: Option<usize>,
    /// libpd / pdlang mode, whether the code being generated runs while a ping to the link name is delivered
    /// (elsereceiver.rs).
    pub(super) er_in_ping: bool,
    pub(super) origin: SynOrigin,
    pub(super) cells: Vec<f32>,
    pub(super) cell_of: HashMap<usize, u32>,
    /// `__pack`'s element cells, per (node, element).
    pub(super) pack_cells: HashMap<(usize, usize), u32>,
    /// A pd-mode `list prepend` / `append`'s stored list, or a `list split`'s point (one float), as of the code
    /// generated so far (absent = not touched yet: from its creation atoms), and the ones a left-inlet dispatch has
    /// already been generated for ([`QSim::pd_list_q`]).
    pub(super) lprep: HashMap<usize, LPrep>,
    pub(super) lprep_used: HashSet<usize>,
    /// libpd / pdlang mode, per message box asked about so far: its state cells when a `set` may replace its atoms on
    /// the run-time queue, `None` when not ([`QSim::pd_msg_cells`]).
    pub(super) msg_cells: HashMap<usize, Option<MsgCells>>,
    /// Each control `expr`'s first `args` cell (one per inlet, 0.0f at init, `cExpr_init`).
    pub(super) expr_cells: HashMap<usize, u32>,
    /// Each `vu`'s first state cell (`x_fr`; `x_fp` follows it), -101 at creation (vu.rs).
    pub(super) pd_vu_cell: HashMap<usize, u32>,
    /// `-fhost-gui`: each listed `listbox`'s first value cell (its header, then its atoms; `host::hostgui`).
    pub(super) gui_list_cell: HashMap<usize, u32>,
    pub(super) delays: Vec<QDelay>,
    pub(super) delay_of: HashMap<usize, u32>,
    pub(super) targets: Vec<QTarget>,
    pub(super) tkey: HashMap<(u32, Vec<QShape>), u32>,
    pub(super) todo: Vec<u32>,
    pub(super) nloc: u32,
    pub(super) nstmt: usize,
    /// Message-driven `sig~` node -> its value cell; frequency-driven `osc~` -> its
    /// increment cell.
    pub(super) sig_cell: HashMap<usize, u32>,
    pub(super) osc_cell: HashMap<usize, u32>,
    /// User `random` box -> its build-seeded initial state ([`random_seed_map`]).
    pub(super) rand_init: HashMap<usize, u32>,
    /// The cells holding a `__random` state as bits.
    pub(super) rand_cells: Vec<u32>,
    /// Each pd-mode `timer`'s first cell (its f64 start in two cells).
    pub(super) pdtimer_cells: Vec<u32>,
    /// Each pd-mode `timer` with a creation time unit other than 1.0: (its first cell, the unit).
    pub(super) pdtimer_units: Vec<(u32, f32)>,
    /// Each pd-mode control `line`'s first cell (its [`PD_LINE_CELLS`] cells).
    pub(super) pdline_cells: Vec<u32>,
    /// Queue-driven `line~` -> its first state cell; `bp~` -> (first coefficient cell, its
    /// q clamped as the loadbang chain's `[max 0.001]`, quotes [B1]).
    pub(super) line_cell: HashMap<usize, u32>,
    /// A pd-mode queue-driven `line~` with an edge into its right inlet -> its `x_inletvalue` cell (the ramp time
    /// the next float into its left inlet uses, then 0), after its seven cells.
    pub(super) line_in_cell: HashMap<usize, u32>,
    /// A pd-mode queue-driven `vline~` -> (its first cell, its segment cap) ([`super::vline`]).
    pub(super) vline_cell: HashMap<usize, (u32, u32)>,
    pub(super) bp_cell: HashMap<usize, (u32, f32)>,
    /// Queue-lowered `snapshot~` -> its armed cell.
    pub(super) snap_cell: HashMap<usize, u32>,
    /// Queue-lowered `threshold~` (pd mode) -> its first cell ([`super::queue::QThr`]).
    pub(super) thr_cell: HashMap<usize, u32>,
    /// The pd-mode threshold~ plan entries built with this sim (pass 0's are the plan's).
    pub(super) thr_plan: Vec<super::queue::QThr>,
    /// The done-connected pd-mode tabplay~ plan entries built with this sim.
    pub(super) tabpd_plan: Vec<super::queue::QTabDone>,
    /// The pd-mode `bang~` plan entries built with this sim.
    pub(super) bangs_plan: Vec<super::queue::QBang>,
    /// The clocks of the C external boxes built with this sim ([`super::QueuePlan::ext_clocks`]).
    pub(super) ext_clock_plan: Vec<super::queue::QExtClock>,
    /// Queue-driven `lop~` / `hip~` -> its first cell (gain, b, fc).
    pub(super) lop_cell: HashMap<usize, u32>,
    /// An `osc~` whose phase the queue sets -> its first cell (bits, flag).
    pub(super) phase_cell: HashMap<usize, u32>,
    /// A queue-driven `vcf~` q -> its first cell (qv, invq, amp, the stored q).
    pub(super) vcf_cell: HashMap<usize, u32>,
    /// A queue-driven pd-mode `biquad~` -> its first cell (fb1 fb2 ff1 ff2 ff3).
    pub(super) biquad_cell: HashMap<usize, u32>,
    /// A queue-driven pd-mode `tabwrite~` -> its first cell (onset, pending command).
    pub(super) tabw_cell: HashMap<usize, u32>,
    /// A queue-driven pd-mode `tabplay~` -> its first cell (onset, length, pending command).
    pub(super) tabp_cell: HashMap<usize, u32>,
    /// A queue-driven pd-mode `tabosc4~` -> its first cell (phase, pending flag).
    pub(super) tabo_cell: HashMap<usize, u32>,
    /// A queue-driven pd-mode `delread~` -> its first cell (delay in ms, pending flag).
    pub(super) delr_cell: HashMap<usize, u32>,
    /// Per `set`-re-targeted pd-mode `tabread~` / `tabread4~` ([`q_tabsel_target`]): its
    /// selector cell (0 its own table, `k + 1` candidate `k`).
    pub(super) tabsel_cell: HashMap<usize, u32>,
    /// Per `set`-re-targeted pd-mode signal table object (a reader or a `tabwrite~`):
    /// its narrowed candidate list, the single source of truth the selector indices and codegen's `alts` both read
    /// (own at 0, then the constant-`set` names, then the declared tables the id analysis's range reaches). A
    /// run-time `set $k` box fed a symbol id narrows it to the id range; a box with only constant `set`s holds every
    /// declared table, as before. Carried to codegen on [`super::QueuePlan::tabsel_names`].
    pub(super) tabsel_names: HashMap<usize, Vec<String>>,
    /// A pd-mode `array` range operation -> its first cell (`x_onset`, `x_n`, then the
    /// clamped onset and count the dispatch computes, [`QSim::pd_array_q`]).
    pub(super) arr_cell: HashMap<usize, u32>,
    /// Each pd-mode `array` box resolved on the patch before the queue expansion (`pd_array_spec`), with
    /// whether a float may reach its onset (inlet 0) and its count (inlet 1): one spec per table a constant `symbol`
    /// into its name inlet can point it at (`pd_array_specs`, its own first).
    pub(super) arr_spec: HashMap<usize, (Vec<PdArraySpec>, bool, bool)>,
    /// Every control table of the patch ([`table_defs`]) by name, and the ones a run-time
    /// `__tabread` reads (name -> index into `tables`, the plan's read-only [`QueuePlan::tables`]).
    pub(super) tab_defs: HashMap<String, Vec<f32>>,
    pub(super) tab_idx: HashMap<String, u32>,
    pub(super) tables: Vec<Vec<f32>>,
    /// Each run-time-written table's Pd load-time contents (`pd_mtab_init`), the cells
    /// it is given when first reached (name -> first cell, points), the plan's [`QueuePlan::mtabs`] in that order (a
    /// resized table's length cell after it, under `pd_mtab_len_key`), and each `tabwrite`'s index cell (`x_ft1`, 0
    /// at creation).
    pub(super) mtab_init: HashMap<String, Vec<f32>>,
    pub(super) mtab_of: HashMap<String, (u32, u32)>,
    pub(super) mtabs: Vec<(String, u32, u32)>,
    pub(super) mtab_ix: HashMap<usize, u32>,
    /// Each control `tabread4`'s value cell over a table a host-loaded `-resize` read sizes ([`QSim::pd_tab_host_q`]).
    pub(super) host_tab_v: HashMap<usize, u32>,
    /// The tables `array size` resizes at run time (`pd_resize_lens`, computed when first
    /// needed), each one's length cell (name -> cell, its load length at start), and the length the reader being
    /// generated runs at (set by [`QSim::pd_by_len`] for each length the table can take; cleared by a resize).
    pub(super) mtab_rsz: Option<HashMap<String, PdResize>>,
    pub(super) mtab_lc: HashMap<String, u32>,
    pub(super) mtab_ovr: HashMap<String, u32>,
    /// Each pd-mode control `tabread` / `tabread4` / `tabwrite` a constant `set` can
    /// re-target -> its current-table cell (the index into its tables, 0 = its own at creation) and those tables
    /// (`pd_tab_set_names`); a box with one table has none.
    pub(super) tab_sel: HashMap<usize, (Option<u32>, Vec<String>)>,
    /// Each such box a run-time `set $k` re-targets -> the table-name ids that select its tables: (symbol id, index
    /// into its `tab_sel` names); the names past `nreal` are ids' strings no declared table binds ("no such array").
    pub(super) tab_rt: HashMap<usize, super::symvals::TabRt>,
    /// Each pd-mode `array random` -> its `x_state` cell (u32 bits), and each read-only table
    /// an `array quantile` / `array random` walks -> the cells of its copy (first cell, points).
    pub(super) arr_rand: HashMap<usize, u32>,
    pub(super) arr_copy: HashMap<String, (u32, u32)>,
    /// Each pd-mode `array` box with more than one table (a constant `symbol` into its name inlet re-targets it) ->
    /// its current-table cell (the index into its specs, 0 = its own at creation).
    pub(super) arr_sel: HashMap<usize, u32>,
    /// Each such box a name reaches at run time (a `symbol <id>`, `QSim::pd_array_rt_init`) -> the ids that select
    /// its tables, and the strings of the id range that name no table.
    pub(super) arr_rt: HashMap<usize, super::symvals::ArrRt>,
    /// Each `text` client whose name inlet is fed ([`super::symvals::text::text_rt_name_inlet`]) -> the texts it can
    /// name, the ids that select them and its current-text cell (`QSim::pd_text_rt_init`).
    pub(super) txt_rt: HashMap<usize, super::symvals::text::TxRt>,
    /// The statement bound of this pass (MAX_QUEUE_FLAT_STMTS for both passes; the
    /// shared program's own bound is checked by [`share_plan`]).
    pub(super) stmt_max: usize,
    /// Pass 2 (MEMO mode): each (node, inlet, message) send is generated once, as a proc.
    pub(super) memo: Option<QMemo>,
    /// Under `-fcompat=libpd`, the delays that are a user `pipe` (Pd's `pipe_list`,
    /// `x_time.c:563-616`: a bang sends the stored float, a float or list stores before it is scheduled). Empty in
    /// hvcc mode.
    pub(super) pd_pipe: HashSet<u32>,
    /// `true` while the init target (the loadbang chain) is generated: only there is a
    /// list sent to a table's name (libpd / pdlang, Pd's `garray_list`) folded into the table's contents.
    pub(super) init_gen: bool,
    /// The host-loaded reads reached in the init target ([`QueuePlan::host_loads`]), and per host-loaded `soundfiler`
    /// how many of its reads the cascade has sent so far.
    pub(super) host_loads: Vec<super::QHostLoad>,
    pub(super) host_hits: HashMap<usize, usize>,
    /// The static symbol table of the run-time symbols ([`super::SymTab`], the plan's `syms`); pass 1 starts from pass
    /// 0's, so both give every string the same id.
    pub(super) syms: super::SymTab,
    /// Each pd-mode `text get` with a connected field inlet -> its first cell (`x_f1`, `x_f2`; symvals/text.rs).
    pub(super) text_cells: HashMap<usize, u32>,
    /// The pd-mode `makefilename` state: the domains of each box's run-time inputs and, in a probe generation,
    /// the tables recording them (symvals/makefilename.rs).
    pub(super) mkfn: super::symvals::makefilename::MkSim,
    /// The pd-mode texts written at run time: their line shapes (the shape fixpoint's) and cells (symvals/text.rs).
    pub(super) txt: super::symvals::text::TxSim,
    /// Each pd-mode nameless `value` with a connected name inlet -> its private cell (a name no named `value`
    /// binds; symvals.rs [`QSim::pd_value_switch`]).
    pub(super) name_cells: HashMap<usize, u32>,
    /// Each name the pd-mode nameless `value`s take once at load -> its `vcommon`'s float cell and made flag
    /// (symvals.rs [`QSim::fold_cells`]).
    pub(super) fold_cells: HashMap<String, (u32, u32)>,
    /// May this pass emit a [`QStmt::Loop`] / [`QStmt::Recur`] for a tail-recursive synchronous message loop
    /// (poly.pd's `pd count` through a `spigot`)? `true` on every real build ([`bq_sim`] sets it from
    /// `build_queue.rs`'s `loops_on`, which a unit test can force off), but [`QSim::send_loop`] forms a loop only for
    /// the WIDENED counting-loop shape (poly's count, which the simulator folds to constants so it cannot unroll);
    /// every finite, exactly-unrollable control recursion (the vanilla `until`) keeps its unrolled program unchanged.
    /// When a unit test forces it off, the real `poly` / `pc223*` loops refuse again (`qloop_real_tests.rs`).
    pub(super) allow_loops: bool,
    /// The send keys active on the current send path (the loop-header candidates), innermost last. A send whose key
    /// is already here is a synchronous recursion (poly.pd's `pd count` through the `spigot`). When `allow_loops` is
    /// set and the recursion is in tail position, the header frame wraps its body in a [`QStmt::Loop`] and the
    /// re-entry emits a [`QStmt::Recur`] ([`QSim::send_loop`], which also widens a recursion whose count was folded
    /// to constants); otherwise the recursion keeps refusing ([`QUEUE_LOOP_REFUSAL`], or [`QUEUE_DEPTH_REFUSAL`] when
    /// it unrolls past [`MAX_DEPTH`]).
    pub(super) active: Vec<ActiveKey>,
    /// The next widened header's generation id ([`ActiveKey::gid`]), counted from [`REENTRY_GID`].
    pub(super) hdr_gid: u32,
    /// Each C external box ([`super::ext_q::is_pd_ext_box`], libpd / pdlang mode) -> its instance number in
    /// [`super::QueuePlan::exts`] (box order).
    pub(super) ext_inst: HashMap<usize, u32>,
}

/// `atom_string` of a symbol atom (src/m_atom.c:83-109): a backslash before each `;`, `,`, `\`, space and a `$`
/// followed by a digit.
fn pd_atom_string_sym(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut o = String::with_capacity(s.len());
    for (i, ch) in c.iter().enumerate() {
        let dollar = *ch == '$' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if matches!(ch, ';' | ',' | '\\' | ' ') || dollar {
            o.push('\\');
        }
        o.push(*ch);
    }
    o
}

/// A queue message sent to a table's name as Pd's `garray_list` sees it: `None` when it
/// writes nothing (a bang, one atom, another selector); otherwise its atoms, the start index first, `None` for a
/// run-time value (a symbol element reads as 0, `atom_getfloat`).
fn q_table_list_atoms(msg: &[QAtom]) -> Option<Vec<Option<f32>>> {
    let atoms = match msg {
        [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
        _ => msg,
    };
    if !matches!(atoms.first(), Some(QAtom::F(_))) || atoms.len() < 2 {
        return None;
    }
    Some(
        atoms
            .iter()
            .map(|a| match a {
                QAtom::F(QV::K(v)) => Some(*v),
                QAtom::F(_) => None,
                _ => Some(0.0),
            })
            .collect(),
    )
}

/// A message box into the frequency inlet of a pd-mode `phasor~` of a signal frequency that is neither a float (Pd's
/// unused scalar) nor `ft1` (Pd's `phasor_ft1`, the phase).
pub(crate) const PD_PHASOR_INLET0_REFUSAL: &str = "under -fcompat=libpd or pdlang, a message into the frequency \
     inlet of a signal-rate `phasor~` other than a float or `ft1` (Pd's `phasor_ft1`) is not lowered";

/// A message into a pd-mode `pipe`'s left inlet that is not a bang, a float, a list of
/// floats, `flush` or `clear`.
pub(crate) const PD_PIPE_MSG_REFUSAL: &str = "under -fcompat=libpd or pdlang, a message into `pipe`'s left inlet other than a bang, a \
     float, a list of floats, `flush` or `clear` (Pd stores a symbol as 0 and refuses any other selector) is not \
     lowered";

/// One atom of a send's EXACT key: a bang, a symbol, a constant float's bits, or a run-time
/// float as the index of its first occurrence among the message's run-time floats (a proc parameter).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum QKAtom {
    B,
    S(String),
    K(u32),
    P(u32),
    /// A run-time symbol ([`QAtom::Id`]) as the index of its parameter, as `P`; a constant id's bits.
    I(u32),
    IK(u32),
}

/// One send key active on the current path ([`QSim::active`]):
/// its (node, inlet) and the message's shape key (constant atoms by value, run-time floats by their position, as a
/// proc key), so a re-entry with the same control shape is recognised as the loop header. `abs` is the same key
/// with every float atom, constant or run-time, as one wildcard ([`abs_shape_key`]); `widen` marks an entry that
/// a later send on its path matched by `abs` only (a recursion whose count the simulator folded to constants), and
/// `flat` one that pass 1's memo found busy (an exact re-entry the memo path refuses before the loop path sees it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActiveKey {
    node: usize,
    inlet: InletIdx,
    shape: Vec<QKAtom>,
    abs: Vec<QKAtom>,
    widen: bool,
    flat: bool,
    /// This header was pushed by a WIDENING attempt ([`QSim::send_loop`]'s retry, `loop_attempt(.., true)` after the
    /// exact attempt failed). A re-entry forms a [`QStmt::Recur`] only when it re-enters such a header, so a finite,
    /// exactly-unrollable recursion (the vanilla `until`), whose header is an exact attempt, keeps unrolling.
    widened_hdr: bool,
    /// The `Recur`s emitted to this entry so far (a header wraps its body in a loop only when it has one).
    recurs: u32,
    /// A widened header's generation id (from [`REENTRY_GID`]; 0 for an exact attempt). Each re-entry of
    /// the header is generated as a [`QStmt::CallSelf`] whose `proc` is this id, which the header replaces when its
    /// body is complete ([`reentry_close`]): by a `Recur` where the re-entry is a tail call, by a nested call of the
    /// header's [`QStmt::Reentrant`] where it is not.
    gid: u32,
    /// This header was pushed by the abs-matching attempt ([`QSim::send_loop`]'s third one): a re-entry
    /// whose message differs from the header's only in its float atoms (a constant `[0(` back into a widened `[f]`)
    /// also re-enters it.
    abs_hdr: bool,
    /// The positions in the header's message of its run-time atoms (the carried locals, the procedure's
    /// parameters): a re-entry's arguments are its message's atoms there.
    pos: Vec<usize>,
    /// The pd modes: [`StkState::calls`] where the header is entered.
    calls: u32,
    /// A re-entry of this header is nested in outlet calls made since it was entered (Pd's count grows each time
    /// round): the header is generated again with [`ActiveKey::sd`] (`QSim::send_loop`).
    nests: bool,
    /// The local that holds, in the header's body, how many outlet calls the nested runs and iterations around it
    /// add to [`StkState::calls`] (0 on its first run): one more parameter of the procedure, carried by its loop.
    /// Each outlet call generated inside tests it against the build's limit ([`pd_stackiter`]).
    sd: Option<u32>,
    /// The box whose send re-entered this header last (the send path's innermost entry then), which a loop
    /// refusal names as the box that sends the message back ([`QSim::loop_refusal`]).
    back: Option<usize>,
}

/// Does every path through `body` make a nested call of the procedure `level` out ([`QStmt::CallSelf`]): one in its
/// sequence, in both arms of an `If`, or in the body of a `Loop` (run at least once) or a nested procedure?
pub(super) fn reenters_always(body: &[QStmt], level: u32) -> bool {
    body.iter().any(|s| match s {
        QStmt::CallSelf { proc, .. } => *proc == level,
        QStmt::If(_, a, b) => reenters_always(a, level) && reenters_always(b, level),
        QStmt::Loop { body, .. } => reenters_always(body, level),
        QStmt::Reentrant { body, .. } => reenters_always(body, level + 1),
        _ => false,
    })
}

/// Does `body` (through `If` arms, loops, external arms and the procs it calls, `reent` per proc) hold a
/// [`QStmt::Reentrant`]?
fn holds_reentrant(body: &[QStmt], reent: &[bool]) -> bool {
    body.iter().any(|s| match s {
        QStmt::Reentrant { .. } => true,
        QStmt::Call { proc, .. } => reent.get(*proc as usize).copied().unwrap_or(false),
        QStmt::If(_, a, b) => holds_reentrant(a, reent) || holds_reentrant(b, reent),
        QStmt::Loop { body, .. } => holds_reentrant(body, reent),
        QStmt::ExtCall { arms, .. } => arms.iter().any(|a| holds_reentrant(&a.body, reent)),
        _ => false,
    })
}

/// The first generation id of a widened header ([`ActiveKey::gid`]); a [`QStmt::CallSelf`] `proc`
/// below it counts enclosing procedures.
pub(super) const REENTRY_GID: u32 = 1 << 31;

/// Pd's limit on nested outlet calls (`STACKITER`, src/m_obj.c :357-387): the outlet call that would be the 1000th
/// nested one of an event sets `overflow`, and while it is set every outlet call posts `error: stack overflow` and
/// delivers nothing, until the event's outermost outlet call returns. The pd modes' default limit
/// (`--max-message-depth`), also the largest the driver accepts.
pub const PD_STACKITER: u32 = 1000;

/// The default `--max-message-depth` for the thumbv7em target: each nested outlet call of a loop is a native call on
/// the device (docs/DESIGN-control-runtime.md 100.3 "Native stack"), and Pd's 1000 would take more stack than an OWL
/// patch has.
pub const PD_STACKITER_ARM: u32 = 128;

thread_local! {
    /// The limit of the build running on this thread ([`with_max_message_depth`]).
    static STACKITER: std::cell::Cell<u32> = const { std::cell::Cell::new(PD_STACKITER) };
}

/// The pd modes' limit on an event's nested outlet calls in the build running on this thread: what
/// `--max-message-depth` set through [`with_max_message_depth`], [`PD_STACKITER`] outside one. The outlet call that
/// would be the limit's nested one fails as Pd's 1000th does.
pub(super) fn pd_stackiter() -> u32 {
    STACKITER.with(|c| c.get())
}

/// Run `f` with [`pd_stackiter`] = `n`, then restore the previous value (on a panic too).
pub fn with_max_message_depth<R>(n: u32, f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            STACKITER.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(STACKITER.with(|c| c.replace(n)));
    f()
}

/// The [`QSim::cell_of`] key of the pd modes' `overflow` cell (no node has it): 1.0 while Pd's flag is set.
const STK_OVF_NODE: usize = usize::MAX;

/// Pd's outlet-call count as the pd modes' generation follows it (docs/DESIGN-control-runtime.md 100.3 "Pd's depth
/// limit, exactly"), kept per thread as the interval fold's frames are ([`qrange`]): the simulator's constructor is
/// not this file's. Every field is set again where it is read from: `calls` and `live` at each event's first emit
/// (an emit at depth 0), so two simulators on one thread never see each other's.
#[derive(Default)]
struct StkState {
    /// The outlet calls of user boxes active on the generation's path, the event's own counted from its entry: the
    /// count Pd's `stackcount` holds there, when no loop of the event has nested (each nested level adds its
    /// [`ActiveKey::sd`] at run time).
    calls: u32,
    /// The event has formed a loop or procedure that nests outlet calls, so `overflow` may be set from here on: each
    /// outlet call generated after it tests it.
    live: bool,
    /// The loops and procedures that nest outlet calls formed so far (never reset): a pass-1 proc whose generation
    /// formed one is not reused ([`QMemo::reent`]), as its tests hold the depths of the place it was made for.
    formed: u32,
}

thread_local! {
    static STK: std::cell::RefCell<StkState> = std::cell::RefCell::new(StkState::default());
}

fn stk<R>(f: impl FnOnce(&mut StkState) -> R) -> R {
    STK.with(|s| f(&mut s.borrow_mut()))
}

/// Pd's `outlet_stackerror` post (`pd_error(x->o_owner, "stack overflow")`).
fn pd_stack_post() -> QStmt {
    QStmt::Print {
        label: "error".to_string(),
        atoms: vec![
            QAtom::Sym("stack".to_string()),
            QAtom::Sym("overflow".to_string()),
        ],
    }
}

/// Is each re-entry of the header `gid` in `body` in tail position, as [`body_tail_recur_ok`] decides for a
/// `Recur`: the last statement of its sequence, or inside an `If` that is, never inside a nested `Loop`,
/// procedure or external's arm (those run on after it returns)? `tail`: the sequence is itself in tail position.
pub(super) fn reentry_tail_ok(body: &[QStmt], gid: u32, tail: bool) -> bool {
    body.iter().enumerate().all(|(i, s)| {
        let t = tail && i + 1 == body.len();
        match s {
            QStmt::CallSelf { proc, .. } => *proc != gid || t,
            QStmt::If(_, a, b) => reentry_tail_ok(a, gid, t) && reentry_tail_ok(b, gid, t),
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                reentry_tail_ok(body, gid, false)
            }
            QStmt::ExtCall { arms, .. } => {
                arms.iter().all(|a| reentry_tail_ok(&a.body, gid, false))
            }
            _ => true,
        }
    })
}

/// The header `gid`'s complete body with its re-entries replaced: one in tail position (`tail`, as
/// [`reentry_tail_ok`]) by a `Recur` of the loop the header forms, every other by a nested call of its procedure,
/// `CallSelf { proc: level }` (`level`: the procedures entered on the way to it). Returns the body and whether it
/// holds such a `Recur`.
pub(super) fn reentry_close(
    body: Vec<QStmt>,
    gid: u32,
    tail: bool,
    level: u32,
) -> (Vec<QStmt>, bool) {
    let n = body.len();
    let mut rec = false;
    let out = body
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let t = tail && i + 1 == n;
            match s {
                QStmt::CallSelf { proc, args } if proc == gid => {
                    if t {
                        rec = true;
                        QStmt::Recur(args)
                    } else {
                        QStmt::CallSelf { proc: level, args }
                    }
                }
                QStmt::If(c, a, b) => {
                    let (a, ra) = reentry_close(a, gid, t, level);
                    let (b, rb) = reentry_close(b, gid, t, level);
                    rec |= ra || rb;
                    QStmt::If(c, a, b)
                }
                QStmt::Loop { carried, body } => QStmt::Loop {
                    carried,
                    body: reentry_close(body, gid, false, level).0,
                },
                QStmt::Reentrant { params, body } => QStmt::Reentrant {
                    params,
                    body: reentry_close(body, gid, false, level + 1).0,
                },
                QStmt::ExtCall {
                    inst,
                    method,
                    args,
                    syms,
                    arms,
                } => QStmt::ExtCall {
                    inst,
                    method,
                    args,
                    syms,
                    arms: arms
                        .into_iter()
                        .map(|a| super::QExtArm {
                            body: reentry_close(a.body, gid, false, level).0,
                            ..a
                        })
                        .collect(),
                },
                s => s,
            }
        })
        .collect();
    (out, rec)
}

/// One generation of a loop-header candidate ([`QSim::loop_attempt`]).
pub(super) struct LoopAttempt {
    r: Result<(), Diag>,
    body: Vec<QStmt>,
    key: ActiveKey,
    outer_marked: bool,
    outer_recurs: bool,
}

/// The message's shape key with every float atom (constant or run-time) as one wildcard: two sends of a counting
/// loop's successive constant counts (`0`, `1`, ...) match.
fn abs_shape_key(msg: &[QAtom]) -> Vec<QKAtom> {
    shape_key(msg)
        .into_iter()
        .zip(msg)
        .map(|(k, a)| match a {
            QAtom::F(_) => QKAtom::P(u32::MAX),
            _ => k,
        })
        .collect()
}

/// What a loop-header candidate rolls back before it regenerates itself ([`QSim::loop_rollback`]): the counters
/// and allocation lengths at its entry, and pass 1's proc count.
pub(super) struct LoopSnap {
    nstmt: usize,
    nloc: u32,
    cells: usize,
    targets: usize,
    todo: usize,
    delays: usize,
    tables: usize,
    mtabs: usize,
    rand_cells: usize,
    procs: Option<usize>,
    lprep_epoch: u32,
    /// [`StkState::live`] at the snapshot.
    live: bool,
}

/// The sim as it was before a host target's optional arm ([`QSim::arm_save`]): a copy of every field but those of
/// [`ArmKept`], and the targets' and pass 1's procs' counts.
pub(super) struct ArmSave<'a> {
    sim: Box<QSim<'a>>,
    targets: usize,
    procs: Option<usize>,
}

/// The fields of a [`QSim`] an [`ArmSave`] holds no copy of.
struct ArmKept {
    targets: Vec<QTarget>,
    memo: Option<QMemo>,
    pos: HashMap<usize, usize>,
    out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    bus: HashMap<String, Vec<usize>>,
    send_name: HashMap<usize, String>,
}

/// A [`QMemo`] key: (node, inlet, atoms, [`QSim::lprep_epoch`], [`StkState::live`]) at the send.
type MemoKey = (usize, InletIdx, Vec<QKAtom>, u32, bool);

/// The queue's `sim::PdTypedIn`: a message as Pd's `pd_typedmess` (src/m_class.c at f009fd8d) hands it to a
/// float-only `pack` ([`pd_typed_in_q`]). A symbol's value is not read: a float-only `pack` takes none.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PdTypedInQ {
    /// A bang, or a `bang` message.
    Bang,
    /// A float, `float <f> ...` or a bare `float` (0).
    Float(QV),
    /// A `symbol` message.
    Sym,
    /// A list's atoms: `list ...`, or two atoms or more led by a float.
    List(Vec<QAtom>),
    /// Another selector and its atoms.
    Any(String, Vec<QAtom>),
    /// `float` whose first argument is not a float: Pd's `badarg` post, no call.
    BadFloat,
}

/// The method Pd calls for `msg` ([`PdTypedInQ`]); `None` for a message whose selector is a run-time symbol.
pub(super) fn pd_typed_in_q(msg: &[QAtom]) -> Option<PdTypedInQ> {
    Some(match msg {
        [] | [QAtom::Bang, ..] => PdTypedInQ::Bang,
        [QAtom::F(v)] => PdTypedInQ::Float(v.clone()),
        [QAtom::F(_), ..] => PdTypedInQ::List(msg.to_vec()),
        [QAtom::Sym(s), rest @ ..] => match s.as_str() {
            "bang" => PdTypedInQ::Bang,
            "float" => match rest.first() {
                None => PdTypedInQ::Float(QV::K(0.0)),
                Some(QAtom::F(v)) => PdTypedInQ::Float(v.clone()),
                Some(_) => PdTypedInQ::BadFloat,
            },
            "symbol" => PdTypedInQ::Sym,
            "list" => PdTypedInQ::List(rest.to_vec()),
            _ => PdTypedInQ::Any(s.clone(), rest.to_vec()),
        },
        [QAtom::Id(_), ..] => return None,
    })
}

/// The run-time queue's [`super::sim::pd_typed_msg`]: in the pd modes (`pd`), `bang <atoms>` as a bang, `float <f>
/// <atoms>` as the float and `symbol <s> <atoms>` as the symbol, as every box takes them; `None` for any other
/// message and in hvcc mode.
pub(super) fn pd_typed_msg_q(pd: bool, msg: &[QAtom]) -> Option<Vec<QAtom>> {
    if !pd {
        return None;
    }
    match msg {
        [QAtom::Bang, _, ..] => Some(vec![QAtom::Bang]),
        [QAtom::Sym(s), _, ..] if s == "bang" => Some(vec![QAtom::Bang]),
        [QAtom::Sym(s), f @ QAtom::F(_), _, ..] if s == "float" => Some(vec![f.clone()]),
        [QAtom::Sym(s), x @ (QAtom::Sym(_) | QAtom::Id(_) | QAtom::Bang), _, ..]
            if s == "symbol" =>
        {
            Some(vec![msg[0].clone(), x.clone()])
        }
        _ => None,
    }
}

/// One of Pd's console errors (`text`, its words split at spaces) as the queue's `error` print.
fn pd_error_qpost(text: &str) -> QStmt {
    QStmt::Print {
        label: "error".to_string(),
        atoms: text.split(' ').map(|w| QAtom::Sym(w.to_string())).collect(),
    }
}

/// Pass 2's memo -- exact key (node, inlet, atoms, [`QSim::lprep_epoch`] at the send) -> proc,
/// the procs, and which are being built. The epoch keeps a body generated before the init target replaced a
/// list's stored list from being reused after it (the body holds the old list as constants). A key holds one proc per
/// set of answers its generation read about the code before it (`assume`, [`qrange`]): a send reuses the first whose
/// every answer is the same at its call site. The key's last field is [`StkState::live`] at the send: a body
/// generated where Pd's `overflow` may be set tests it at each outlet call, one generated before any loop does not.
#[derive(Clone, Default)]
pub(super) struct QMemo {
    keys: HashMap<MemoKey, Vec<u32>>,
    pub(super) procs: Vec<QProc>,
    busy: Vec<bool>,
    /// Per proc: the questions about the code before it that its generation asked, with the answers (so far, while
    /// it is busy).
    assume: Vec<Vec<(qrange::RQ, qrange::R)>>,
    /// Per completed proc: the cells its body may write ([`qrange::wsum`]).
    wr: Vec<qrange::WSum>,
    /// Per completed proc: does its body (or a proc it calls) hold a [`QStmt::Reentrant`]? Such a proc is never
    /// reused: which box of the loop becomes its procedure depends on the loop headers active where the send is
    /// generated (the flat pass regenerates the send there), so each send gets its own body. So is one whose
    /// generation formed a loop that nests outlet calls ([`StkState::formed`]): its tests of Pd's limit hold the
    /// outlet-call depths of the place it was generated for.
    reent: Vec<bool>,
}

impl QMemo {
    /// The node whose send proc `p` is (the box a size diagnostic names).
    pub(super) fn proc_node(&self, p: usize) -> Option<usize> {
        self.keys
            .iter()
            .find(|(_, q)| q.contains(&(p as u32)))
            .map(|((node, _, _, _, _), _)| *node)
    }

    /// Drop the procs from `n` on, and every key's reference to them: a key left with none is gone, as one never
    /// made (a key's empty list and no key are read alike).
    fn truncate(&mut self, n: usize) {
        self.procs.truncate(n);
        self.busy.truncate(n);
        self.assume.truncate(n);
        self.wr.truncate(n);
        self.reent.truncate(n);
        for v in self.keys.values_mut() {
            v.retain(|p| (*p as usize) < n);
        }
        self.keys.retain(|_, v| !v.is_empty());
    }
}

/// A `set` (a symbol on `__tabread` inlet 1, quotes fm9 [C3] [C4]) on the
/// run-time queue: the read-only table lowering does not re-target a table at run time.
pub(crate) const QUEUE_TABSET_REFUSAL: &str = "a `set` naming another table into `tabread` on the run-time control \
     queue (it re-targets the table at run time) is not lowered (the queue lowers `tabread` of its own read-only \
     table only)";

/// A `set` naming another table (or a run-time symbol) into an hvcc-mode control `tabwrite` on the run-time queue:
/// hvcc's `cTabwrite` re-targets the writer to that table at run time (inlet 2), which is not lowered.
pub(crate) const HV_TABWRITE_SET_REFUSAL: &str = "a `set` naming another table into `tabwrite` on the run-time control \
     queue (hvcc re-targets the writer at run time, and its index is not re-checked against the new table) is not \
     lowered; a `set` of the box's own table is";

const SYMBOL_HASH_NOTE: &str = "symbol";

/// The refusal of a message into a pd-mode `print~` other than `bang` and floats.
pub(crate) const PRINT_MSG_REFUSAL: &str =
    "`print~` takes `bang` and a float (the number of blocks to post) only: a symbol or any \
     other message has no method (Pd reports an error), which pdlang does not model";

/// The refusal of a message into a pd-mode `vsnapshot~` other than `bang`, a float and a list of floats.
pub(crate) const VSNAP_MSG_REFUSAL: &str = "`vsnapshot~` takes `bang` (and a float, the signal inlet's scalar) only: \
     a symbol or any other message has no method (Pd reports an error), which pdlang does not model";

/// Is every [`QStmt::Recur`] in `body` in TAIL position --
/// the last thing that runs on its path up to the loop header? A `Recur` jumps to the loop header, so a statement
/// that would run after it (later in a sequence, or in the sequence that encloses an `If` whose arm recurs) makes
/// the recursion non-tail: hvcc's C recursion would run that code AFTER the recursive call returns, which a bounded
/// loop cannot reproduce. The sound rule, through nested `If` arms (the `spigot`'s then / else): a `Recur` is
/// tail-ok only as the LAST statement of a sequence, or inside an `If` that is itself the last statement of a
/// sequence (then each arm is checked the same way). A body with no `Recur` is trivially tail-ok (it falls out of
/// the loop). Used to decide whether to emit a loop or refuse with [`QUEUE_LOOP_REFUSAL`]
/// ([`QSim::try_loop_body`]); a non-tail recursion keeps refusing.
pub(super) fn body_tail_recur_ok(body: &[QStmt]) -> bool {
    for (i, s) in body.iter().enumerate() {
        let last = i + 1 == body.len();
        match s {
            QStmt::Recur(_) => {
                if !last {
                    return false;
                }
            }
            QStmt::If(_, a, b) => {
                let arm_recurs = body_has_recur(a) || body_has_recur(b);
                if arm_recurs && !last {
                    // an If whose arm recurs must be the last statement of this sequence
                    return false;
                }
                if !body_tail_recur_ok(a) || !body_tail_recur_ok(b) {
                    return false;
                }
            }
            // A `Loop` nested inside this body is a self-contained loop: its own `Recur`s belong to it, not to this
            // header, so they are not this body's tail recursions. Its own tail-ok was checked when it was built.
            QStmt::Loop { .. } => {}
            // Any other statement never holds a `Recur`.
            _ => {}
        }
    }
    true
}

/// Does `body` hold a [`QStmt::Recur`] on some path (through `If` arms, not into a nested `Loop`)?
pub(super) fn body_has_recur(body: &[QStmt]) -> bool {
    body.iter().any(|s| match s {
        QStmt::Recur(_) => true,
        QStmt::If(_, a, b) => body_has_recur(a) || body_has_recur(b),
        QStmt::Loop { .. } => false,
        _ => false,
    })
}

/// The CONTROL shape of a message for loop-header recognition
/// ([`QSim::send_loop`]): constant atoms by their bits, run-time floats / ids by the position of their first
/// occurrence among the message's run-time values (so two sends with the same control shape but different counts in
/// the same local slots match). Mirrors the proc-key encoding of [`QSim::send`].
fn shape_key(msg: &[QAtom]) -> Vec<QKAtom> {
    let mut seen: Vec<QV> = Vec::new();
    let mut param = |v: &QV| -> u32 {
        match seen.iter().position(|x| x == v) {
            Some(i) => i as u32,
            None => {
                seen.push(v.clone());
                (seen.len() - 1) as u32
            }
        }
    };
    msg.iter()
        .map(|a| match a {
            QAtom::Bang => QKAtom::B,
            QAtom::Sym(s) => QKAtom::S(s.clone()),
            QAtom::F(QV::K(k)) => QKAtom::K(k.to_bits()),
            QAtom::F(v @ QV::L(_)) => QKAtom::P(param(v)),
            QAtom::Id(QV::K(k)) => QKAtom::IK(k.to_bits()),
            QAtom::Id(v @ QV::L(_)) => QKAtom::I(param(v)),
        })
        .collect()
}

impl<'a> QSim<'a> {
    pub(super) fn node(&self, i: usize) -> Result<&'a Node, Diag> {
        self.pos
            .get(&i)
            .map(|k| &self.p.nodes[*k])
            .ok_or_else(|| diag!("control: edge endpoint node {} not found", i))
    }

    /// A diagnostic at the user's box `idx`, as [`cerr`] writes one: a node of the expanded patch (with the user
    /// object a library node belongs to, as `send_plain_err` adds it), else the user object a library expansion
    /// replaced (a delay's [`QDelay`] origin), else no box.
    pub(super) fn box_err<T: From<Diag>>(&self, idx: usize, what: &str) -> T {
        if let Ok(n) = self.node(idx) {
            return match self.origin.get(&idx) {
                Some((org, on)) => T::from(cerr::<Diag>(n, what).inside_of(*org, on)),
                None => cerr(n, what),
            };
        }
        T::from(match self.origin.values().find(|(o, _)| *o == idx) {
            Some((o, name)) => {
                diag!("control: `{}` (node {}): {}", name, o, what).at_node(*o, name)
            }
            None => diag!("control: {}", what),
        })
    }

    pub(super) fn push(&mut self, out: &mut Vec<QStmt>, s: QStmt) -> Result<(), Diag> {
        self.nstmt += 1;
        if self.nstmt > self.stmt_max {
            // `send_inner` names the box this statement was lowered for.
            return Err(
                diag!("control: {}", QUEUE_FLAT_STMTS_REFUSAL).id("QUEUE_FLAT_STMTS_REFUSAL")
            );
        }
        out.push(s);
        Ok(())
    }

    pub(super) fn let_(&mut self, out: &mut Vec<QStmt>, e: QE) -> Result<QV, Diag> {
        let l = self.nloc;
        self.nloc += 1;
        self.push(out, QStmt::Let(l, e))?;
        Ok(QV::L(l))
    }

    /// An `If` arm generated by `f` into a fresh vector: it runs after `out`'s statements, so the interval fold reads
    /// them while it is generated ([`qrange::RFrame`]).
    pub(super) fn arm(
        &mut self,
        out: &mut Vec<QStmt>,
        f: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<Vec<QStmt>, Diag> {
        let mut a = Vec::new();
        qrange::push_frame(self.sim_id(), out, qrange::addr(&a), None, None);
        let r = f(self, &mut a);
        qrange::pop_frame(out);
        r.map(|_| a)
    }

    /// This simulator's identity for the interval fold's frames ([`qrange::RFrame::sim`]).
    fn sim_id(&self) -> usize {
        self as *const QSim as usize
    }

    /// The interval fold's answer to `q` at the end of `out`, the vector being generated ([`qrange::ask`]).
    pub(super) fn rng(&self, out: &Vec<QStmt>, q: qrange::RQ) -> qrange::R {
        let sim = self.sim_id();
        let fixed = |c: u32| {
            let exists = (c as usize) < self.cells.len();
            qrange::fixed_memo(sim, c, exists, || self.fixed_cell(c))
        };
        let (r, log) = qrange::ask(self.sim_id(), out, q, self.memo.as_ref(), &fixed);
        qrange::record(log);
        r
    }

    /// The set of `v` at the end of `out` ([`QSim::rng`]).
    pub(super) fn rng_v(&self, out: &Vec<QStmt>, v: &QV) -> qrange::R {
        match v {
            QV::K(k) => qrange::R::k(*k),
            QV::L(l) => self.rng(out, qrange::RQ::Local(*l)),
        }
    }

    /// The value of cell `c` when no message ever changes it, so it holds its creation value at every point: a pd-mode
    /// `random`'s range `x_f` (the cell after its state) when its right inlet has no connection and everything
    /// connected to its left inlet sends only bangs (a float there sets the range), or a binop's right operand when
    /// its right inlet has no connection and everything connected to its left inlet sends only floats or bangs (a
    /// list's element 1 sets it).
    fn fixed_cell(&self, c: u32) -> Option<qrange::R> {
        let v = *self.cells.get(c as usize)?;
        let into0 = |node: usize, ok: &dyn Fn(usize, OutletIdx) -> bool| {
            self.outlets_into(node, Some(InletIdx::new(1)))
                .next()
                .is_none()
                && self
                    .outlets_into(node, Some(InletIdx::new(0)))
                    .all(|(s, o)| ok(s, o))
        };
        for (node, x) in &self.cell_of {
            // Only a box whose cell is `c` or `c - 1` can answer: the others are skipped before the node lookup.
            if *x != c && (c == 0 || *x != c - 1) {
                continue;
            }
            let Ok(n) = self.node(*node) else {
                continue;
            };
            if c > 0 && *x == c - 1 && n.name == PD_RANDOM {
                return into0(*node, &|s, o| self.bang_only(s, o)).then(|| qrange::R::k(v));
            }
            if *x == c && binop_of(&n.name).is_some() {
                return into0(*node, &|s, o| self.float_only_deep(s, o, 8))
                    .then(|| qrange::R::k(v));
            }
        }
        None
    }

    /// Does outlet `outlet` of `src` send only bangs: a `trigger`'s bang outlet, `bang`, `loadbang`, `metro`,
    /// `delay`?
    fn bang_only(&self, src: usize, outlet: OutletIdx) -> bool {
        let n = match self.node(src) {
            Ok(n) if n.kind == NodeKind::Object => n,
            _ => return false,
        };
        match n.name.as_str() {
            "t" | "trigger" => {
                let casts = if self.p.compat.rules().message_rules() == MessageRules::Pd {
                    super::msg::trigger_casts_pd(n, true)
                } else {
                    trigger_casts(n)
                };
                matches!(casts, Ok(c) if matches!(c.get(outlet.index()), Some(Cast::B)))
            }
            "b" | "bang" | "loadbang" | "metro" | "del" | "delay" => outlet == OutletIdx::new(0),
            _ => false,
        }
    }

    pub(super) fn cell(&mut self, node: usize, init: f32) -> u32 {
        if let Some(c) = self.cell_of.get(&node) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.push(init);
        self.cell_of.insert(node, c);
        c
    }

    /// A pd-mode binop's `x_f1` cell (0 at creation, Pd's `binop_new`).
    fn pd_f1_cell(&mut self, node: usize) -> u32 {
        if let Some(c) = self.pd_f1_cell.get(&node) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.push(0.0);
        self.pd_f1_cell.insert(node, c);
        c
    }

    /// May a message with a float element 1 (a list) reach binop `node`'s left inlet? A
    /// static over-approximation from the patch alone (so asking it in any order gives the same answer): true unless
    /// every source of inlet 0 sends only floats or bangs (a binop / unop / number object, a one-atom message box, a
    /// `trigger` outlet cast `f` or `b`, a float-only class).
    pub(super) fn pd_list_in(&self, node: usize) -> bool {
        self.outlets_into(node, Some(InletIdx::new(0)))
            .any(|(s, so)| !self.float_only_src(s, so))
    }

    /// Does outlet `so` of `s` send only floats or bangs ([`QSim::pd_list_in`]'s sources)?
    fn float_only_src(&self, s: usize, so: OutletIdx) -> bool {
        const FLOAT_ONLY: &[&str] = &[
            "f",
            "float",
            "i",
            "int",
            "floatatom",
            "nbx",
            "hsl",
            "vsl",
            "hslider",
            "vslider",
            "tgl",
            "toggle",
            "bng",
            "metro",
            "random",
            "line",
            "loadbang",
            "del",
            "delay",
            "timer",
            "moses",
            "change",
            "clip",
            "mtof",
            "ftom",
            "dbtopow",
            "dbtorms",
            "powtodb",
            "rmstodb",
            "bang",
            "b",
        ];
        let Ok(m) = self.node(s) else {
            return false;
        };
        match m.kind {
            NodeKind::Placeholder => {
                m.name == "floatatom" || (m.name == "msg" && m.body.len() <= 1)
            }
            NodeKind::Object => {
                // `f` / `float` / a number box expand to `__var`, which Pd's class sends as one float.
                [HV_VAR, HV_CAST_B, HV_FLOOR, HV_CEIL].contains(&m.name.as_str())
                    || binop_of(&m.name).is_some()
                    || unop_of(&m.name).is_some()
                    || float_obj_value(m).is_some()
                    || FLOAT_ONLY.contains(&m.name.as_str())
                    || ((m.name == "t" || m.name == "trigger")
                        && super::msg::trigger_casts_mode(
                            m,
                            self.p.compat.rules().message_rules() == MessageRules::Pd,
                        )
                        .ok()
                        .and_then(|c| c.get(so.index()).copied())
                        .map(|c| matches!(c, Cast::F | Cast::B))
                        .unwrap_or(false))
            }
        }
    }

    /// [`QSim::float_only_src`], a pd-mode `random`, or a `trigger`'s `a` outlet whose own sources all send only
    /// floats or bangs (`moses`' `[t a a]`), `depth` triggers deep at most.
    fn float_only_deep(&self, s: usize, so: OutletIdx, depth: usize) -> bool {
        if self.float_only_src(s, so) {
            return true;
        }
        let Ok(m) = self.node(s) else {
            return false;
        };
        if m.kind == NodeKind::Object && m.name == PD_RANDOM {
            return true;
        }
        let a_outlet = m.kind == NodeKind::Object
            && (m.name == "t" || m.name == "trigger")
            && matches!(
                super::msg::trigger_casts_mode(
                    m,
                    self.p.compat.rules().message_rules() == MessageRules::Pd
                )
                .ok()
                .and_then(|c| c.get(so.index()).copied()),
                Some(Cast::A)
            );
        depth > 0
            && a_outlet
            && self
                .outlets_into(s, Some(InletIdx::new(0)))
                .all(|(x, xo)| self.float_only_deep(x, xo, depth - 1))
    }

    pub(super) fn bin(
        &mut self,
        n: &Node,
        out: &mut Vec<QStmt>,
        op: BinOp,
        a: QV,
        b: QV,
    ) -> Result<QV, Diag> {
        if let (QV::K(x), QV::K(y)) = (&a, &b) {
            return binop_eval(op, *x, *y)
                .map(QV::K)
                .map_err(|e| super::coded_as(cerr(n, e.text()), &e));
        }
        if !rt_binop_ok(op) {
            return Err(cerr::<Diag>(n, QUEUE_BINOP_REFUSAL).id("QUEUE_BINOP_REFUSAL"));
        }
        // A comparison box (`==`, `<`, ..., `moses`' `>=`) with one outcome for every value its operands can take
        // is that constant ([`qrange`]): what it feeds (a `sel`, a `moses`' `__if`) then takes one branch. The
        // comparisons other lowerings make (a `text`'s bounds check) keep theirs.
        if matches!(
            op,
            BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Lte | BinOp::Gt | BinOp::Gte
        ) && binop_of(&n.name).is_some()
        {
            let (ra, rb) = (self.rng_v(out, &a), self.rng_v(out, &b));
            if ra.varies() || rb.varies() {
                if let Some(t) = qrange::decide_cmp(op, &ra, &rb) {
                    return Ok(QV::K(if t { 1.0 } else { 0.0 }));
                }
            }
        }
        self.let_(out, QE::Bin(op, a, b))
    }

    /// libs/pd/bp~.pd's coefficient chain on a run-time fc, in
    /// hvcc's message order and f32 ops (the same formulas lower's `bp_coeffs_ir` folds at init; `pow 2`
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
        kmul: Option<QV>,
    ) -> Result<(QV, QV, QV), Diag> {
        // `kmul` = a list's float element 1, the cBinop_k's operand in place of 6.28319 (P05).
        let k = kmul.unwrap_or(QV::K(6.28319f64 as f32));
        let fcx = self.bin(n, out, BinOp::Mul, fc, k)?;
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

    /// libs/pd lop~.pd / hip~.pd's cutoff chain (the
    /// queue's cBinop ops) on a run-time fc, in hvcc's f32 order -- the same ops lower folds at init for a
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
        kmax: Option<QV>,
    ) -> Result<(QV, QV), Diag> {
        let two_pi = QV::K(6.28319f64 as f32);
        if !hip {
            // `kmax` is hz2rad's stored k (the caller loads cell c + 3: init 6.28319 / sr, or the
            // last list's float element 1, quotes83 L04 L14).
            let w = match kmax {
                Some(k) => k,
                None => {
                    let sr = self.let_(out, QE::Sr)?;
                    self.bin(n, out, BinOp::Div, two_pi, sr)?
                }
            };
            let kx = self.bin(n, out, BinOp::Mul, fc, w)?;
            let kmin = self.bin(n, out, BinOp::Min, kx, QV::K(1.0))?;
            let k = self.bin(n, out, BinOp::Max, kmin, QV::K(0.0))?;
            let b = self.bin(n, out, BinOp::Sub, k.clone(), QV::K(1.0))?;
            return Ok((k, b));
        }
        // hip~'s `[max 1]` is a cBinop_k: a list's float element 1 is its
        // operand for this message (P05).
        let sr = self.let_(out, QE::Sr)?;
        let fce = self.bin(n, out, BinOp::Max, fc, kmax.unwrap_or(QV::K(1.0)))?;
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

    /// A message into a queue osc~'s or phasor~'s phase inlet ([O4] [O5]). In hvcc mode
    /// element 0 a float sets the phase word in cell `c` and the pending flag `c + 1`: a CONSTANT as the bits of
    /// `phasor_phase_bits` (hvcc's f32 wrap loops, then (u32)(p * 2^32) in double; phase 0 where that C is
    /// undefined), a run-time value as a [`QStmt::HvPhase`] (the same conversion, computed at run time); a bang /
    /// symbol is ignored (msg_isFloat false).
    ///
    /// Under -fcompat=libpd / pdlang Pd stores any float (`d_osc.c` `osc_ft1`: `x_phase = COSTABLESIZE * f`;
    /// `phasor_ft1`: `x_phase = f`), so cell `c` takes the float itself, a constant or a run-time value, and the flag
    /// `c + 1` is set; the codegen turns it into Pd's phase where it applies the pending phase (`lower/abi.rs`
    /// `apply_queue_phase`). A bang / symbol is ignored there too (Pd's `ft1` method takes a float only).
    fn phase_msg(&mut self, out: &mut Vec<QStmt>, msg: &[QAtom], c: u32) -> Result<(), Diag> {
        if self.p.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
            return match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
                    self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)))
                }
                _ => Ok(()),
            };
        }
        match &msg[0] {
            QAtom::F(QV::K(p)) => {
                let bits = phasor_phase_bits(*p);
                self.push(
                    out,
                    QStmt::SetBits {
                        cell: CellId::from_untyped(c),
                        bits,
                    },
                )?;
                self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)))
            }
            QAtom::F(f @ QV::L(_)) => {
                self.push(
                    out,
                    QStmt::HvPhase {
                        cell: CellId::from_untyped(c),
                        f: f.clone(),
                    },
                )?;
                self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)))
            }
            _ => Ok(()),
        }
    }

    /// A message into a queue-lowered `snapshot~` under -fcompat=libpd / pdlang. Pd 0.56-5
    /// (`d_ctl.c:454-500`): the perform routine stores the LAST sample of every tick into the value (here cell `c`,
    /// written by `pdlang_qsnap<k>` at the tick's last sample); a bang outputs the value at once (`outlet_list`, one
    /// float), `set` stores its first atom as a float (none: 0); a float or a list is the main signal inlet's scalar
    /// (no output) and any other selector has no method: nothing happens.
    fn pd_snap_msg(
        &mut self,
        node: usize,
        c: u32,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match msg {
            [] | [QAtom::Bang] => {
                let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
            }
            [QAtom::Sym(s), rest @ ..] if s == "set" => {
                let v = match rest.first() {
                    Some(QAtom::F(v)) => v.clone(),
                    _ => QV::K(0.0), // no atom (`SETFLOAT(x_vec, 0)`) or a symbol (`atom_getfloat`: 0)
                };
                self.push(out, QStmt::Store(CellId::from_untyped(c), v))
            }
            _ => Ok(()),
        }
    }

    /// A message into a queue-lowered `vsnapshot~` (cells from `c`, [`super::queue::QSnap`]) under -fcompat=libpd /
    /// pdlang. Pd 0.56-5 (`d_ctl.c:563-577`, `:586-593`): `bang` outputs the held block's sample at the message's own
    /// time ([`QE::PdVSnap`]) at once; a float (or a list of floats) is the main signal inlet's scalar (no output), and
    /// no other message has a method (Pd posts an error), which is refused by name.
    fn pd_vsnap_msg(
        &mut self,
        node: usize,
        c: u32,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match msg {
            [] | [QAtom::Bang] => {
                let v = self.let_(out, QE::PdVSnap(CellId::from_untyped(c)))?;
                self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
            }
            // A float, or a list of floats (a host message of 2 to 4 floats): `pd_defaultlist` hands the first atom to
            // the float method, the main signal inlet's scalar, and no other inlet takes the rest.
            [QAtom::F(_), ..] => Ok(()),
            _ => Err(match self.p.node(node) {
                Some(n) => cerr(n, VSNAP_MSG_REFUSAL),
                None => diag!("control: {}", VSNAP_MSG_REFUSAL),
            }),
        }
    }

    /// A message into a queue-lowered `print~` (cells from `c`, [`super::queue::QSnap::print`]) under -fcompat=libpd /
    /// pdlang. Pd 0.56-5 (`d_misc.c:57-66`): `bang` sets `x_count = 1`; a float sets `x_count = f` (an int, after
    /// `f < 0` is made 0) and does not set the main signal inlet's scalar (it has a float method of its own). Both are
    /// one store: the cell holds the float and the kernel reads its integer part (a negative, a NaN or a fraction below
    /// 1 arms nothing). A list of floats (a host message of 2 to 4 floats) is the float method of its first atom, as
    /// `pd_defaultlist` hands it. Nothing else has a method.
    fn pd_print_msg(
        &mut self,
        node: usize,
        c: u32,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        match msg {
            [] | [QAtom::Bang] => self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(1.0))),
            [QAtom::F(v), ..] => self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone())),
            _ => Err(match self.p.node(node) {
                Some(n) => cerr(n, PRINT_MSG_REFUSAL),
                None => diag!("control: {}", PRINT_MSG_REFUSAL),
            }),
        }
    }

    /// A message into a queue-lowered `threshold~` (cells from `c`, [`super::queue::QThr`]),
    /// Pd 0.56-5 `d_ctl.c:777-795`. Inlet 1 (`ft1`): a float sets `x_state = (f != 0)` and `x_deadwait = 0`. Inlet 0:
    /// `set hi hideadtime lo lodeadtime` (missing atoms 0; `lo > hi` -> `lo = hi`), constants only; a float is the
    /// main signal inlet's scalar, unused beside the signal the queue requires (no effect). Any other message has no
    /// method in Pd (an error, no output): nothing happens.
    fn pd_thr_msg(
        &mut self,
        node: usize,
        c: u32,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        use super::queue::{THR_HI, THR_HIDEAD, THR_LO, THR_LODEAD, THR_STATE, THR_WAIT};
        let first_f = match msg.first() {
            Some(QAtom::F(v)) => Some(v.clone()),
            _ => None,
        };
        match inlet.index() {
            1 => {
                if let Some(v) = first_f {
                    let st = match v {
                        QV::K(k) => {
                            vec![QStmt::Store(
                                CellId::from_untyped(c + THR_STATE),
                                QV::K((k != 0.0) as u32 as f32),
                            )]
                        }
                        l => vec![QStmt::If(
                            QCond::NonZero(l),
                            vec![QStmt::Store(
                                CellId::from_untyped(c + THR_STATE),
                                QV::K(1.0),
                            )],
                            vec![QStmt::Store(
                                CellId::from_untyped(c + THR_STATE),
                                QV::K(0.0),
                            )],
                        )],
                    };
                    for s in st {
                        self.push(out, s)?;
                    }
                    self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c + THR_WAIT), QV::K(0.0)),
                    )?;
                }
                Ok(())
            }
            0 => match msg {
                [QAtom::Sym(s), rest @ ..] if s == "set" => {
                    let mut v = [0.0f32; 4];
                    for (k, a) in rest.iter().take(4).enumerate() {
                        match a {
                            QAtom::F(QV::K(x)) => v[k] = *x,
                            _ => {
                                return Err(cerr(
                                    self.node(node)?,
                                    "a `threshold~` `set` whose arguments are not constants is not lowered",
                                ))
                            }
                        }
                    }
                    let lo = if v[2] > v[0] { v[0] } else { v[2] };
                    for (o, x) in [
                        (THR_HI, v[0]),
                        (THR_HIDEAD, v[1]),
                        (THR_LO, lo),
                        (THR_LODEAD, v[3]),
                    ] {
                        self.push(out, QStmt::Store(CellId::from_untyped(c + o), QV::K(x)))?;
                    }
                    Ok(())
                }
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// The state to restore when the code generated next is dropped ([`QSim::arm_restore`]), made outside every
    /// send. The targets and pass 1's procs are not copied: they are the bulk of the sim (each host receiver's
    /// arms), and generating code outside a send only appends to them (a delivery target, [`QSim::target`]; a C
    /// external's or a `-fhost-gui` box's; a proc, which is changed only while it is busy, and its key), so their
    /// counts undo it. Nor is the graph (`pos`, `out`, `bus`, `send_name`), which no generation writes.
    pub(super) fn arm_save(&mut self) -> ArmSave<'a> {
        debug_assert!(self.memo.as_ref().is_none_or(|m| !m.busy.contains(&true)));
        let kept = self.arm_take();
        let save = ArmSave {
            sim: Box::new(self.clone()),
            targets: kept.targets.len(),
            procs: kept.memo.as_ref().map(|m| m.procs.len()),
        };
        self.arm_put(kept);
        save
    }

    /// Back to the state of [`QSim::arm_save`]: the targets and procs added since are dropped.
    pub(super) fn arm_restore(&mut self, s: ArmSave<'a>) {
        let mut kept = self.arm_take();
        kept.targets.truncate(s.targets);
        if let (Some(m), Some(n)) = (kept.memo.as_mut(), s.procs) {
            m.truncate(n);
        }
        *self = *s.sim;
        self.arm_put(kept);
    }

    /// The fields [`QSim::arm_save`] does not copy, moved out of the sim.
    fn arm_take(&mut self) -> ArmKept {
        ArmKept {
            targets: std::mem::take(&mut self.targets),
            memo: self.memo.take(),
            pos: std::mem::take(&mut self.pos),
            out: std::mem::take(&mut self.out),
            bus: std::mem::take(&mut self.bus),
            send_name: std::mem::take(&mut self.send_name),
        }
    }

    /// The fields of [`QSim::arm_take`] moved back.
    fn arm_put(&mut self, k: ArmKept) {
        self.targets = k.targets;
        self.memo = k.memo;
        self.pos = k.pos;
        self.out = k.out;
        self.bus = k.bus;
        self.send_name = k.send_name;
    }

    /// Is the plan's target budget (`MAX_QUEUE_TARGETS`) spent? A host receiver is one target but is charged one
    /// slot per float count it takes (its `npay`, `--max-host-atoms`; one more with a bang), the budget of a target per count,
    /// so a plan is refused, or drops its sent receives, exactly where it did with one target per count.
    pub(super) fn targets_full(&self) -> bool {
        self.targets_used() >= MAX_QUEUE_TARGETS
    }

    /// The target budget spent so far ([`Self::targets_full`]).
    pub(super) fn targets_used(&self) -> usize {
        self.targets.iter().map(Self::target_charge).sum()
    }

    /// The budget slots target `t` is charged ([`Self::targets_full`]).
    pub(super) fn target_charge(t: &QTarget) -> usize {
        if t.host.is_some() {
            t.npay as usize + usize::from(t.host_bang)
        } else {
            1
        }
    }

    fn target(&mut self, delay: u32, msg: &[QAtom]) -> Result<(u32, Vec<QV>), Diag> {
        let shape: Vec<QShape> = msg
            .iter()
            .map(|a| match a {
                QAtom::Bang => QShape::B,
                QAtom::Sym(s) => QShape::S(s.clone()),
                QAtom::F(_) => QShape::F,
                QAtom::Id(_) => QShape::I,
            })
            .collect();
        let pay: Vec<QV> = msg
            .iter()
            .filter_map(|a| match a {
                QAtom::F(v) | QAtom::Id(v) => Some(v.clone()),
                _ => None,
            })
            .collect();
        let key = (delay, shape.clone());
        if let Some(t) = self.tkey.get(&key) {
            return Ok((*t, pay));
        }
        let t = self.targets.len() as u32;
        if self.targets_full() {
            return Err(match self.delays.get(delay as usize) {
                Some(d) => self.box_err::<Diag>(d.origin, QUEUE_TARGETS_REFUSAL),
                None => diag!("control: {}", QUEUE_TARGETS_REFUSAL),
            }
            .id("QUEUE_TARGETS_REFUSAL"));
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

    /// The message `msg` out of `src`'s outlet `outlet`, to each of its connections in turn. In the pd modes an emit
    /// from one user box into another, or into its own inlet, is one of Pd's outlet calls, counted towards Pd's limit ([`pd_stackiter`]): an
    /// event starts at its first emit (depth 0), and where Pd's `overflow` may be set by then ([`StkState::live`])
    /// that emit ends by clearing it, as Pd's count returning to 0 does.
    pub(super) fn emit(
        &mut self,
        src: usize,
        outlet: OutletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let pd = self.p.compat.rules().message_rules() == MessageRules::Pd;
        let dsts = match self.out.get(&(src, outlet)) {
            Some(v) => v.clone(),
            // An unconnected outlet of a user box is still one of Pd's outlet calls (it posts past the limit). One
            // of a library expansion's boxes is not told from a dead end inside the expansion, so it counts none.
            None if pd && depth > 0 && !self.origin.contains_key(&src) => Vec::new(),
            None => return Ok(()),
        };
        // A pd-mode user `route`'s case outlet, by every path of the `route` ([`pd_float_sel_q`]): the `__slice` of
        // hvcc's template, or the one node of a one-case box whose right inlet is connected (`PD_ROUTE1`).
        let cut;
        let msg = if pd
            && outlet == OutletIdx::new(0)
            && matches!(self.origin.get(&src), Some((_, c)) if c == "route")
            && matches!(self.node(src)?.name.as_str(), HV_SLICE | PD_ROUTE1)
        {
            cut = pd_float_sel_q(self.node(src)?, msg.to_vec())?;
            &cut[..]
        } else {
            msg
        };
        if !pd {
            return self.emit_to(src, msg, dsts, out, depth);
        }
        if depth == 0 {
            stk(|s| {
                s.calls = 0;
                s.live = false;
            });
        }
        // A connection inside one box's library expansion is no outlet call of Pd's; one between two user boxes is,
        // and so is a user box's connection into its own inlet (`[+ 1]`'s outlet into its left inlet recurses
        // until Pd's limit stops it).
        let user = !self.origin.contains_key(&src);
        let call = dsts
            .iter()
            .any(|(d, _)| self.owner(*d) != self.owner(src) || (user && *d == src));
        let r = if dsts.is_empty() || call {
            self.outlet_call(out, |s, a| s.emit_to(src, msg, dsts, a, depth))
        } else {
            self.emit_to(src, msg, dsts, out, depth)
        };
        r?;
        if depth == 0 && stk(|s| std::mem::take(&mut s.live)) {
            let ovf = self.cell(STK_OVF_NODE, 0.0);
            self.push(out, QStmt::Store(CellId::from_untyped(ovf), QV::K(0.0)))?;
        }
        Ok(())
    }

    /// The user box a node is (a library expansion's node: the box it expands).
    fn owner(&self, n: usize) -> usize {
        self.origin.get(&n).map_or(n, |o| o.0)
    }

    /// The pd modes: the sub-patch `inlet` / `outlet` boxes a connection from `src` into `dst` passes (they are
    /// inlined away): each of Pd's `vinlet` / `voutlet` methods is one more nested outlet call (`outlet_float` on
    /// the box's own outlet). Counted by canvas depth, so a connection out of one sub-patch into a sibling's counts
    /// none; 0 in a patch with no sub-patch.
    fn sub_crossings(&self, src: usize, dst: usize) -> u32 {
        let depth = |n: usize| self.p.nesting.get(&self.owner(n)).map(|x| x.0);
        match (depth(src), depth(dst)) {
            (Some(a), Some(b)) => a.abs_diff(b),
            _ => 0,
        }
    }

    /// One of Pd's outlet calls, `deliver` its deliveries: counted as the next nested one of the event on the
    /// generation's path ([`StkState::calls`]). Inside a loop or procedure that nests outlet calls (the innermost
    /// [`ActiveKey::sd`]) the call fails when `sd + calls` reaches the limit ([`pd_stackiter`]) or Pd's `overflow` is set, and
    /// sets it; after such a loop in the event ([`StkState::live`]) it fails while `overflow` is set. A failed call
    /// posts Pd's `stack overflow` and delivers nothing (`outlet_bang` ... `outlet_anything`, src/m_obj.c
    /// :572-583). Anywhere else Pd's count is the static `calls`, below Pd's 1000 (the generation stops at
    /// [`MAX_DEPTH`] boxes), so the call is made as before; under a lower `--max-message-depth` such a loop-free chain
    /// is not cut either (it recurses no deeper than its boxes, so it holds no stack risk).
    fn outlet_call(
        &mut self,
        out: &mut Vec<QStmt>,
        deliver: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<(), Diag> {
        let calls = stk(|s| {
            s.calls += 1;
            s.calls
        });
        let r = self.outlet_guard(out, calls, deliver);
        stk(|s| s.calls -= 1);
        r
    }

    /// [`QSim::outlet_call`]'s test and deliveries, the call the `calls`-th nested one.
    fn outlet_guard(
        &mut self,
        out: &mut Vec<QStmt>,
        calls: u32,
        deliver: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<(), Diag> {
        let sd = self.active.iter().rev().find_map(|a| a.sd);
        if sd.is_none() && !stk(|s| s.live) {
            return deliver(self, out);
        }
        let ovf = self.cell(STK_OVF_NODE, 0.0);
        let o = self.let_(out, QE::Load(CellId::from_untyped(ovf)))?;
        let mut fail = Vec::new();
        let cond = match sd {
            Some(sd) => {
                let n = self.let_(out, QE::Bin(BinOp::Add, QV::L(sd), QV::K(calls as f32)))?;
                let lim = QV::K(pd_stackiter() as f32);
                let over = self.let_(out, QE::Bin(BinOp::Gte, n, lim))?;
                self.push(
                    &mut fail,
                    QStmt::Store(CellId::from_untyped(ovf), QV::K(1.0)),
                )?;
                self.let_(out, QE::Bin(BinOp::Add, over, o))?
            }
            None => o,
        };
        self.push(&mut fail, pd_stack_post())?;
        let ok = self.arm(out, deliver)?;
        self.push(out, QStmt::If(QCond::NonZero(cond), fail, ok))
    }

    /// `msg` into `node`'s `inlet` through `cross` sub-patch boundaries ([`QSim::sub_crossings`]), each one more of
    /// Pd's outlet calls nested around the send.
    fn cross_send(
        &mut self,
        cross: u32,
        node: usize,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if cross == 0 {
            return self.send(node, inlet, msg, out, depth);
        }
        self.outlet_call(out, |s, a| {
            s.cross_send(cross - 1, node, inlet, msg, a, depth)
        })
    }

    /// [`QSim::emit`]'s deliveries: `msg` into each of `dsts`, in order.
    fn emit_to(
        &mut self,
        src: usize,
        msg: &[QAtom],
        dsts: Vec<(usize, InletIdx)>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let held = pd_empty_symbol_q(
            self.p.compat.rules().message_rules() == MessageRules::Pd,
            msg,
        );
        let msg = held.as_deref().unwrap_or(msg);
        // A bang into the left inlet of a pd-mode box whose class has no bang method ([`pd_no_bang_box_q`]) is Pd's
        // post, once per box however many nodes of its expansion the connection feeds, and nothing is sent: the
        // static schedule's rule (sim.rs `Sim::emit`).
        let bang = matches!(msg.first(), Some(QAtom::Bang))
            && self.p.compat.rules().message_rules() == MessageRules::Pd;
        let sel = match msg.first() {
            Some(QAtom::Sym(s)) if self.p.compat.rules().message_rules() == MessageRules::Pd => {
                Some(s.clone())
            }
            _ => None,
        };
        let mut posted: Vec<usize> = Vec::new();
        for (d, di) in dsts {
            if bang {
                let hit = pd_no_bang_box_q(&self.origin, src, self.node(d)?, di);
                if let Some((org, class)) = hit {
                    if !posted.contains(&org) {
                        posted.push(org);
                        self.push(out, pd_bang_qpost(class))?;
                    }
                    continue;
                }
            }
            // A pd-mode `makenote`'s `stop` / `clear`: its pipe's `flush` / `clear` (the pipe's `__delay`), once per
            // box (sim.rs `Sim::emit`).
            let dn = self.node(d)?;
            let mk =
                super::msg::pd_makenote_method(&self.origin, src, d, &dn.name, di, sel.as_deref());
            if let Some((org, m)) = mk {
                if !posted.contains(&org) {
                    posted.push(org);
                    let dl = self.p.nodes.iter().find(|x| {
                        self.delay_of.contains_key(&x.index)
                            && self.origin.get(&x.index).is_some_and(|o| o.0 == org)
                    });
                    let dl =
                        dl.ok_or_else(|| cerr::<Diag>(dn, "makenote without its pipe (internal)"))?;
                    let dl = dl.index;
                    self.send(
                        dl,
                        InletIdx::new(0),
                        &[QAtom::Sym(m.to_string())],
                        out,
                        depth + 1,
                    )?;
                }
                continue;
            }
            let cross = match self.p.compat.rules().order_rules() {
                OrderRules::Pd => self.sub_crossings(src, d),
                OrderRules::Hvcc => 0,
            };
            self.cross_send(cross, d, di, msg, out, depth + 1)?;
        }
        Ok(())
    }

    fn send(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A host-loaded `soundfiler` makes its next read at each message (`pd_host_load_q`): two equal sends are two
        // reads, never one shared body.
        let host_sf = self
            .node(node)
            .is_ok_and(|n| n.kind == NodeKind::Object && n.name == super::soundfiler::SF_HOST);
        if self.memo.is_none() || host_sf {
            return self.send_plain(node, inlet, msg, out, depth);
        }
        // Pass 2: the send's exact key; its run-time floats become the parameters.
        let mut args: Vec<u32> = Vec::new();
        let mut param = |l: &u32| match args.iter().position(|x| x == l) {
            Some(i) => i as u32,
            None => {
                args.push(*l);
                (args.len() - 1) as u32
            }
        };
        let key: Vec<QKAtom> = msg
            .iter()
            .map(|a| match a {
                QAtom::Bang => QKAtom::B,
                QAtom::Sym(s) => QKAtom::S(s.clone()),
                QAtom::F(QV::K(k)) => QKAtom::K(k.to_bits()),
                QAtom::F(QV::L(l)) => QKAtom::P(param(l)),
                QAtom::Id(QV::K(k)) => QKAtom::IK(k.to_bits()),
                QAtom::Id(QV::L(l)) => QKAtom::I(param(l)),
            })
            .collect();
        let key = (node, inlet, key, self.lprep_epoch(), stk(|s| s.live));
        // The key's procs, each reused only where the answers its generation read about the code before it are the
        // same here ([`qrange`]): the flat pass generates this send in this place, so it folds what they folded.
        let cands = self
            .memo
            .as_ref()
            .and_then(|m| m.keys.get(&key).cloned())
            .unwrap_or_default();
        let mut found = None;
        for p in cands {
            if self.memo.as_ref().expect("memo").reent[p as usize] {
                continue;
            }
            // A proc still being generated has asked only some of its questions so far (its frame holds them).
            let asks = match qrange::live_assume(self.sim_id(), p) {
                Some(a) => a,
                None => self.memo.as_ref().expect("memo").assume[p as usize].clone(),
            };
            let same = asks.iter().all(|(q, a)| {
                let q = match q {
                    // a parameter's question is about the argument the caller passes
                    qrange::RQ::Local(i) => qrange::RQ::Local(args[*i as usize]),
                    c => *c,
                };
                self.rng(out, q) == *a
            });
            if same {
                found = Some(p);
                break;
            }
        }
        let p = match found {
            Some(p) => {
                if self.memo.as_ref().map(|m| m.busy[p as usize]) == Some(true) {
                    // pass 1 terminated, so a send cannot reach its own key (internal). With the loop path on, an
                    // exact re-entry of an active header is pass 0's `Recur`: mark the header so it regenerates its
                    // body flat ([`QSim::send_loop`]), where the re-entry reaches the loop path.
                    if self.allow_loops {
                        let shape = shape_key(msg);
                        if let Some(a) = self
                            .active
                            .iter_mut()
                            .find(|a| a.node == node && a.inlet == inlet && a.shape == shape)
                        {
                            a.flat = true;
                        }
                    }
                    return Err(self.loop_refusal(node, self.active.last().map(|a| a.node)));
                }
                p
            }
            None => {
                let snap = self.loop_snap();
                let m = self.memo.as_mut().expect("memo");
                let p = m.procs.len() as u32;
                m.procs.push(QProc::default());
                m.busy.push(true);
                m.assume.push(Vec::new());
                m.wr.push(qrange::WSum {
                    any: true,
                    ..Default::default()
                });
                m.reent.push(false);
                m.keys.entry(key.clone()).or_default().push(p);
                let loads0 = self.host_loads.len();
                let pmsg: Vec<QAtom> = msg
                    .iter()
                    .map(|a| match a {
                        QAtom::F(QV::L(l)) => QAtom::F(QV::L(
                            args.iter().position(|x| x == l).expect("param") as u32,
                        )),
                        QAtom::Id(QV::L(l)) => QAtom::Id(QV::L(
                            args.iter().position(|x| x == l).expect("param") as u32,
                        )),
                        a => a.clone(),
                    })
                    .collect();
                let saved = self.nloc;
                self.nloc = args.len() as u32;
                // A proc is called from every place that sends its key, so no table length a
                // caller's branch fixed (`pd_by_len`) holds inside it.
                let ovr = std::mem::take(&mut self.mtab_ovr);
                let mut body = Vec::new();
                // The body runs where the caller's statements end: its questions about the code before it are
                // answered there and recorded with the proc.
                let params: Vec<QV> = args.iter().map(|l| QV::L(*l)).collect();
                qrange::push_frame(
                    self.sim_id(),
                    out,
                    qrange::addr(&body),
                    Some((p, params)),
                    None,
                );
                let formed = stk(|s| s.formed);
                let r = self.send_plain(node, inlet, &pmsg, &mut body, depth);
                let nests = stk(|s| s.formed) != formed;
                let (asks, _) = qrange::pop_frame(out);
                self.mtab_ovr = ovr;
                let nl = self.nloc;
                self.nloc = saved;
                self.memo.as_mut().expect("memo").assume[p as usize] = asks;
                r?;
                let m = self.memo.as_mut().expect("memo");
                m.wr[p as usize] = qrange::wsum(&body, &m.wr);
                m.reent[p as usize] = holds_reentrant(&body, &m.reent) || nests;
                m.procs[p as usize] = QProc {
                    nparams: args.len() as u32,
                    nlocals: nl,
                    body,
                };
                m.busy[p as usize] = false;
                // A body that reached a host-loaded `soundfiler` made that box's next read (`pd_host_load_q`): the
                // next equal send makes the read after it, so it gets a body of its own (one proc per call, as the
                // flat pass generates it), never this one.
                if self.host_loads.len() != loads0 {
                    if let Some(v) = m.keys.get_mut(&key) {
                        v.retain(|q| *q != p);
                    }
                    p
                } else {
                    // Another proc of the key whose answers differ from these but whose body is the same (the
                    // answers decided no fold differently) is that proc: this one is rolled back, as the key was
                    // shared before the fold, when the rollback can undo what its generation allocated.
                    let same = m.keys.get(&key).and_then(|v| {
                        v.iter().copied().find(|q| {
                            *q != p
                                && !m.busy[*q as usize]
                                && m.procs[*q as usize] == m.procs[p as usize]
                        })
                    });
                    match same {
                        Some(q) if self.loop_rollback(&snap) => q,
                        _ => p,
                    }
                }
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
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // The synchronous-loop path. ON for every real patch
        // ([`loops_on`]), but [`QSim::send_loop`] forms a loop only for the WIDENED poly counting-loop shape and
        // returns `Ok(None)` for everything else, so a finite, exactly-unrollable recursion (`until`) falls through
        // to the unchanged `send_inner` below and keeps its unrolled program. A unit test can force the path off.
        if self.allow_loops {
            if let Some(r) = self.send_loop(node, inlet, msg, out, depth, false)? {
                return r;
            }
        }
        let r = self.send_inner(node, inlet, msg, out, depth);
        self.send_plain_err(node, r)
    }

    /// The diagnostic rewrite shared by [`QSim::send_plain`] and its loop path -- only a diagnostic
    /// raised BY this synthetic node names the user's object. The flat-statement refusal ([`QSim::push`], which
    /// knows no box) is named here first, at the innermost box being lowered when it tripped.
    fn send_plain_err(&self, node: usize, r: Result<(), Diag>) -> Result<(), Diag> {
        let r = match r {
            Err(e) if e.is("QUEUE_FLAT_STMTS_REFUSAL") && e.node.is_none() => {
                Err(cerr::<Diag>(self.node(node)?, QUEUE_FLAT_STMTS_REFUSAL)
                    .id("QUEUE_FLAT_STMTS_REFUSAL"))
            }
            r => r,
        };
        match (r, self.origin.get(&node).cloned()) {
            (Err(e), Some((org, on))) => {
                let n = self.node(node)?;
                // The box's own refusal: the box it is placed at is this one (a wrap keeps that field), not yet
                // given the user's object by an enclosing frame (`inside`).
                let own = e.node == Some(n.index)
                    && e.class.as_deref()
                        == Some(if n.name.is_empty() {
                            "(empty)"
                        } else {
                            &n.name
                        });
                if own && e.inside_any().is_none() {
                    Err(e.inside_of(org, &on))
                } else {
                    Err(e)
                }
            }
            (r, _) => r,
        }
    }

    /// The tail-recursive synchronous loop (poly.pd's `pd
    /// count` through a `spigot`). Returns `Ok(None)` when this send is not loop-related (the caller falls through to
    /// the plain `send_inner`). Returns `Ok(Some(r))` when it handled the send: either it emitted a widened
    /// [`QStmt::Loop`], OR the send is a finite, exactly-unrollable recursion (the vanilla `until`) whose exact
    /// attempt already unrolled it, in which case that unrolled body is appended unchanged (today's program,
    /// byte-for-byte). `allow_loops` is already checked by the caller.
    ///
    /// Two kinds of recursion reach here, and ONLY the second forms a loop:
    /// - A recursion that RE-ENTERS the same control shape exactly and terminates by unrolling below `MAX_DEPTH`
    ///   (the vanilla `until`: its bang re-enters, folds, and stops). The exact attempt `loop_attempt(.., false)`
    ///   succeeds with no re-entry forming a `Recur` (its header is not a widened one), so its body is the unrolled
    ///   program; it is appended as before. Gated off the loop so hvcc-mode output does not move for a shipping form.
    /// - A counting loop whose count the simulator folds to a CONSTANT each step (poly.pd's `pd count` starts its
    ///   `f` from a `0` message box, so the sends carry `0`, `1`, ... while the `spigot`'s `__if` reads its cell at
    ///   run time), so no exact re-entry ever happens and the unrolling hits `MAX_DEPTH`. The exact attempt FAILS;
    ///   the WIDENING retry binds each float atom to a fresh local (`QE::Bin(Add, v, K(-0.0))`, a `Let` before the
    ///   loop) and re-runs `loop_attempt(.., true)` so the re-entry matches exactly and becomes a `Recur`. Only this
    ///   path sets the local `widened` flag and pushes a [`QStmt::Loop`].
    ///
    /// Recognising the loop: the send's (node, inlet, shape) key. A re-entry (the key is already active) emits a
    /// [`QStmt::Recur`] carrying the message's run-time floats (the count) -- but only when it re-enters a WIDENED
    /// header ([`ActiveKey::widened_hdr`]), so an exact re-entry of the unrollable case (whose header is an exact
    /// attempt) keeps unrolling into its plain body instead. A header candidate pushes its key, runs `send_inner`
    /// into a fresh body, pops it; if that body recurred to THIS key, the recursion must be tail-position sound
    /// ([`body_tail_recur_ok`]) -- then the widened body is wrapped in a [`QStmt::Loop`] whose carried locals are the
    /// run-time float parameters of the key's message; a non-tail recursion refuses with [`QUEUE_LOOP_REFUSAL`]. A
    /// body that did not recur is appended unchanged (no loop).
    ///
    /// The widened body is generated flat (pass 1's memo is set aside for it): a `Loop` stays inline inside the proc
    /// that holds it and a `Recur` is never inside a `Call`, so both passes emit the same loop and
    /// [`super::build_queue`]'s `share_plan` check compares it like any other statement.
    ///
    /// Re-entrant procedures (docs/DESIGN-control-runtime.md section 100.3, shapes B and D; 100.4 S4 and S4h): a
    /// widened header's re-entries are generated as its [`QStmt::CallSelf`]s ([`ActiveKey::gid`]). When every one is
    /// in tail position the header forms the loop above, each a `Recur`; otherwise its body becomes a
    /// [`QStmt::Reentrant`] procedure whose parameters are the carried locals, each re-entry not in tail position a
    /// nested call of it (one in tail position stays a `Recur` of a loop inside it), as Pd's nested method calls and
    /// hvcc's C recursion (in hvcc mode through hvcc's own abstractions). Where the widened attempt fails (a re-entry
    /// with other float atoms, a constant count, unrolls past [`MAX_DEPTH`]), a third, abs-matching attempt also
    /// takes such a re-entry as a nested call. A procedure that calls itself on every path keeps the refusal it had.
    ///
    /// Pd's limit (docs/DESIGN-control-runtime.md 100.3 "Pd's depth limit, exactly"): in the pd modes a header whose
    /// re-entries are nested in outlet calls (Pd's count grows each time round: [`ActiveKey::nests`]), and every
    /// procedure, is generated again with `guard`: a count local ([`ActiveKey::sd`]) is one more parameter, each
    /// re-entry passes it grown by the outlet calls on its path, and each outlet call inside tests it
    /// ([`QSim::emit_guarded`]). A loop whose iterations are not nested (a pd-mode `until`'s, whose `spigot`
    /// re-enters after the body's outlet calls returned) keeps no count and is generated as before.
    fn send_loop(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
        guard: bool,
    ) -> Result<Option<Result<(), Diag>>, Diag> {
        let shape = shape_key(msg);
        let abs = abs_shape_key(msg);
        let carried: Vec<QV> = msg
            .iter()
            .filter_map(|a| match a {
                QAtom::F(v) | QAtom::Id(v) => Some(v.clone()),
                _ => None,
            })
            .collect();
        let hit = self
            .active
            .iter()
            .position(|a| a.node == node && a.inlet == inlet && a.shape == shape && a.widened_hdr)
            .or_else(|| {
                self.active
                    .iter()
                    .position(|a| a.node == node && a.inlet == inlet && a.abs_hdr && a.abs == abs)
            });
        if let Some(i) = hit {
            // Re-entry into a WIDENED header: jump to the loop header with the carried floats. Tail position is
            // proven by the header. Only a widened header (poly's counting loop) matches here; an exactly
            // unrollable recursion (`until`) re-enters an exact header, which is not matched, so it keeps unrolling
            // into its plain body and never forms a loop. The re-entry is the header's `CallSelf`, which the
            // header makes a `Recur` or a nested call when its body is complete.
            // The outlet calls this re-entry is nested in since the header was entered: Pd's count grows by them
            // each time round. A header generated with its count local passes it on, grown by them; one generated
            // without is generated again with it (`nests`).
            let grow = stk(|s| s.calls).saturating_sub(self.active[i].calls);
            let cur = self.active.iter().rev().find_map(|a| a.sd);
            let sd_arg = match (self.active[i].sd, cur) {
                (Some(_), Some(c)) => {
                    Some(self.let_(out, QE::Bin(BinOp::Add, QV::L(c), QV::K(grow as f32)))?)
                }
                _ => None,
            };
            let back = self.active.last().map(|a| a.node);
            let a = &mut self.active[i];
            a.back = back;
            a.recurs += 1;
            a.nests |= grow > 0;
            let s = if a.gid != 0 {
                let mut args: Vec<QV> = a
                    .pos
                    .iter()
                    .map(|p| match &msg[*p] {
                        QAtom::F(v) | QAtom::Id(v) => v.clone(),
                        _ => QV::K(0.0),
                    })
                    .collect();
                args.extend(sd_arg);
                QStmt::CallSelf { proc: a.gid, args }
            } else {
                QStmt::Recur(carried)
            };
            let r = self.push(out, s);
            return Ok(Some(r));
        }
        if let Some(a) = self
            .active
            .iter_mut()
            .find(|a| a.node == node && a.inlet == inlet && a.abs == abs)
        {
            a.widen = true;
        }
        // Every box of a libpd / pdlang-mode `until` is a widened header at once: its count and `x_run` are cells, so
        // an exact attempt of its loop never ends before `MAX_DEPTH`, and a body that allocates (a `random`'s seed
        // cell, a delay) would block the rollback. Only the box its loop re-enters with a bang (the `spigot` of
        // `expand::pd_until_tmpl`) recurs, so only it forms a loop; the others append their plain bodies.
        let direct = self.pd_until_node(node);
        // Header candidate: run the send into a fresh body with the key marked active.
        let snap = self.loop_snap();
        let mut pre: Vec<QStmt> = Vec::new();
        let sd = match guard && direct {
            true => Some(self.stk_local(&mut pre)?),
            false => None,
        };
        let mut at = self.loop_attempt(node, inlet, msg, out, depth, direct, false, sd);
        let mut wmsg: Vec<QAtom> = msg.to_vec();
        // Set only when the loop is formed through the WIDENING retry below (poly's counting loop) or at a pd-mode
        // `until`'s head. An exactly unrollable recursion leaves it false: the exact attempt succeeds with no
        // re-entry, so no loop.
        let mut widened = direct;
        // The refusal the widened attempt kept when the abs-matching one formed the header.
        let mut abs_err: Option<Diag> = None;
        if direct {
            if let Err(e) = at.r {
                return Ok(Some(Err(e)));
            }
        } else if let Err(e) = at.r {
            let me = &at.key;
            if !(me.widen || me.flat) || at.outer_marked || !self.loop_rollback_keyed(&snap, true) {
                return Ok(Some(Err(e)));
            }
            // Pass 0 forms a loop only through `widen`, which binds the message's floats to new locals; pass 1 binds
            // them too where its memo found the re-entry first (`flat`), as its program must be pass 0's (a
            // procedure re-entered with a run-time float: a pd-mode `until`'s counter, or hvcc's `until.pd`
            // abstraction, whose counter re-enters the same way).
            let widen = me.widen || me.flat;
            // In the pd modes a widened header outside an `until` re-enters through user boxes' outlets, so it
            // counts them from its first generation (generated again, a loop that made a target or a delay would
            // not roll back).
            let guard = guard || self.p.compat.rules().order_rules() == OrderRules::Pd;
            let (pre_w, msg_w) = (&mut pre, &mut wmsg);
            let hdr = (widen, false, guard);
            let mut r = self.widened_attempt(node, inlet, msg, out, depth, hdr, pre_w, msg_w);
            // A third try where the widened attempt fails: a re-entry whose float atoms differ from the header's (a
            // constant `[0(` back into the widened `[f]`, which the widened attempt unrolls until it passes
            // `MAX_DEPTH`) also re-enters the header, as a nested call of its procedure.
            if r.is_err() && self.loop_rollback_keyed(&snap, true) {
                let hdr = (widen, true, guard);
                r = self.widened_attempt(node, inlet, msg, out, depth, hdr, pre_w, msg_w);
            }
            match r {
                Ok(a) => {
                    if a.key.abs_hdr {
                        abs_err = Some(e);
                    }
                    at = a;
                    widened = true;
                }
                Err(()) => {
                    self.loop_rollback_keyed(&snap, true);
                    return Ok(Some(Err(e)));
                }
            }
        }
        let body = std::mem::take(&mut at.body);
        if at.key.recurs == 0 || !widened {
            // Either no recursion to this key, or an exactly-unrollable recursion whose re-entry did not match a
            // widened header (the vanilla `until`): the plain body is what today's output holds (the exact attempt's
            // `send_inner` already unrolled it). A `Recur` it holds belongs to an outer widened header, which checks
            // it. Only a WIDENED loop (poly's counting loop) forms a `QStmt::Loop`.
            out.extend(pre);
            out.extend(body);
            return Ok(Some(Ok(())));
        }
        if at.key.gid != 0 {
            // The header's re-entries are its `CallSelf`s. All in tail position: the loop above, each
            // a `Recur`. Otherwise a re-entrant procedure whose parameters are the carried locals, each re-entry in
            // tail position still a `Recur` of a loop inside it and every other a nested call. A re-entry of an
            // outer header stays that header's `CallSelf`, a nested call of its procedure.
            let gid = at.key.gid;
            let tail = reentry_tail_ok(&body, gid, true);
            let (body, rec) = reentry_close(body, gid, true, 0);
            let hn = self.node(node)?;
            let guarded = super::poly::is_pd_poly_box(hn)
                || super::bag::is_pd_bag_box(hn)
                || super::ext_q::is_pd_ext_box(hn);
            let pd = self.p.compat.rules().order_rules() == OrderRules::Pd;
            if pd && !guard && at.key.sd.is_none() && (at.key.nests || !tail) && !(guarded && !tail)
            {
                // Pd's count grows each time round, or a procedure nests: generated again with the count.
                if !self.loop_rollback_keyed(&snap, true) {
                    return Ok(Some(Err(self.loop_refusal(node, at.key.back))));
                }
                return self.send_loop(node, inlet, msg, out, depth, true);
            }
            if !tail && (reenters_always(&body, 0) || guarded) {
                // A procedure that calls itself on every path never returns, and a `poly`, `bag` or C external
                // re-entered from its own output is refused by its own lowering (a nested call would pass by its
                // guard): the refusal it had. (In the pd modes each re-entry is an outlet call that Pd's limit
                // stops, so no procedure calls itself on every path there.)
                return Ok(Some(match abs_err {
                    Some(e) => {
                        self.loop_rollback_keyed(&snap, true);
                        Err(e)
                    }
                    None => Err(self.loop_refusal(node, at.key.back)),
                }));
            }
            let params: Vec<u32> = at
                .key
                .pos
                .iter()
                .filter_map(|p| match &wmsg[*p] {
                    QAtom::F(QV::L(l)) | QAtom::Id(QV::L(l)) => Some(*l),
                    _ => None,
                })
                .collect();
            let mut params = params;
            if let Some(sd) = at.key.sd {
                params.push(sd);
                stk(|s| {
                    s.formed += 1;
                    s.live = true;
                });
            }
            out.extend(pre);
            let s = if tail {
                QStmt::Loop {
                    carried: params,
                    body,
                }
            } else if rec {
                QStmt::Reentrant {
                    params: params.clone(),
                    body: vec![QStmt::Loop {
                        carried: params,
                        body,
                    }],
                }
            } else {
                QStmt::Reentrant { params, body }
            };
            return Ok(Some(self.push(out, s)));
        }
        if at.outer_recurs || !body_tail_recur_ok(&body) {
            // A recursion to an outer header from inside this loop (its `Recur` would jump to this header), or a
            // non-tail recursion, cannot be a bounded loop.
            return Ok(Some(Err(self.loop_refusal(node, at.key.back))));
        }
        // The carried locals are the run-time float parameters of the key's message (the count), in order.
        let carried_locals: Vec<u32> = wmsg
            .iter()
            .filter_map(|a| match a {
                QAtom::F(QV::L(l)) | QAtom::Id(QV::L(l)) => Some(*l),
                _ => None,
            })
            .collect();
        out.extend(pre);
        let r = self.push(
            out,
            QStmt::Loop {
                carried: carried_locals,
                body,
            },
        );
        Ok(Some(r))
    }

    /// [`QSim::send_loop`]'s widening retry: each float atom of `msg` bound to a fresh local (its `Let` into `pre`)
    /// when `widen`, the result into `wmsg`, then one widened generation of the header (`abs_hdr`: also re-entered
    /// by a message whose float atoms differ; `guard`: with Pd's count local, [`ActiveKey::sd`], its `Let` into
    /// `pre` too). `Err` unless it succeeds and re-enters the header.
    #[allow(clippy::too_many_arguments)]
    fn widened_attempt(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
        (widen, abs_hdr, guard): (bool, bool, bool),
        pre: &mut Vec<QStmt>,
        wmsg: &mut Vec<QAtom>,
    ) -> Result<LoopAttempt, ()> {
        pre.clear();
        wmsg.clear();
        for a in msg {
            wmsg.push(match a {
                QAtom::F(v) if widen => QAtom::F(
                    self.let_(pre, QE::Bin(BinOp::Add, v.clone(), QV::K(-0.0)))
                        .map_err(|_| ())?,
                ),
                a => a.clone(),
            });
        }
        let sd = match guard {
            true => Some(self.stk_local(pre).map_err(|_| ())?),
            false => None,
        };
        let at = self.loop_attempt(node, inlet, wmsg, out, depth, true, abs_hdr, sd);
        match at.r {
            Ok(()) if at.key.recurs > 0 => Ok(at),
            _ => Err(()),
        }
    }

    /// One generation of a loop-header candidate ([`QSim::send_loop`]): `msg` into a fresh body with its key active
    /// (pass 1's memo set aside when `flat`, so the body is flat as pass 0's and a `Recur` is never inside a
    /// `Call`; `flat` also tags the header as a WIDENED one, so only a re-entry of a widened header forms a `Recur`).
    /// `abs_hdr`: the third attempt ([`ActiveKey::abs_hdr`]). Returns the result, the body, the key as the
    /// body left it (its marks and `Recur` count), whether an outer entry was marked, and whether the body recurred
    /// to an outer entry. `sd`: the header's count local ([`ActiveKey::sd`]).
    #[allow(clippy::too_many_arguments)]
    fn loop_attempt(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
        flat: bool,
        abs_hdr: bool,
        sd: Option<u32>,
    ) -> LoopAttempt {
        let gid = if flat {
            self.hdr_gid += 1;
            REENTRY_GID + self.hdr_gid
        } else {
            0
        };
        let pos = msg
            .iter()
            .enumerate()
            .filter(|(_, a)| matches!(a, QAtom::F(QV::L(_)) | QAtom::Id(QV::L(_))))
            .map(|(i, _)| i)
            .collect();
        let key = ActiveKey {
            gid,
            abs_hdr,
            pos,
            node,
            inlet,
            shape: shape_key(msg),
            abs: abs_shape_key(msg),
            widen: false,
            flat: false,
            // `flat` is set only by the widening retry (`loop_attempt(.., true)`), so it marks this header as a
            // widened one: a re-entry forms a `Recur` only when it re-enters a widened header ([`QSim::send_loop`]).
            widened_hdr: flat,
            recurs: 0,
            calls: stk(|s| s.calls),
            nests: false,
            sd,
            back: None,
        };
        let at = self.active.len();
        let outer_before: u32 = self.active.iter().map(|a| a.recurs).sum();
        self.active.push(key);
        let memo = if flat { self.memo.take() } else { None };
        let mut body: Vec<QStmt> = Vec::new();
        // An exact attempt's body is appended to `out`: it runs where `out`'s statements end, so the interval fold
        // reads them ([`qrange`]). A widened attempt's body (or a pd-mode `until`'s) may become a loop, run again
        // after its own statements changed the cells: it reads nothing before it. The frame also holds pass 1's memo
        // while it is set aside, for the procs the code before calls.
        let mut none = Vec::new();
        let caller = if flat { &mut none } else { &mut *out };
        qrange::push_frame(self.sim_id(), caller, qrange::addr(&body), None, memo);
        let r = self.send_inner(node, inlet, msg, &mut body, depth);
        let (_, memo) = qrange::pop_frame(caller);
        if flat {
            self.memo = memo;
        }
        let key = self.active[at].clone();
        let outer_marked = self.active[..at].iter().any(|a| a.widen || a.flat);
        let outer_after: u32 = self.active[..at].iter().map(|a| a.recurs).sum();
        self.active.truncate(at);
        LoopAttempt {
            r: self.send_plain_err(node, r),
            body,
            key,
            outer_marked,
            outer_recurs: outer_after != outer_before,
        }
    }

    /// A new header's count local ([`ActiveKey::sd`]), its `Let` into `pre`: on the header's first run the nested
    /// outlet calls Pd's count holds beyond the static count are those of the header it is in (0 outside any).
    fn stk_local(&mut self, pre: &mut Vec<QStmt>) -> Result<u32, Diag> {
        let cur = self.active.iter().rev().find_map(|a| a.sd);
        let v = cur.map_or(QV::K(0.0), QV::L);
        match self.let_(pre, QE::Bin(BinOp::Add, v, QV::K(-0.0)))? {
            QV::L(l) => Ok(l),
            QV::K(_) => unreachable!("a let is a local"),
        }
    }

    /// Is `node` a box of a libpd / pdlang-mode `until`'s expansion (`expand::pd_until_tmpl`, its boxes expanded in
    /// turn, so the `spigot` its loop re-enters is an `@hv` box by now)?
    fn pd_until_node(&self, node: usize) -> bool {
        self.p.compat.rules().order_rules() == OrderRules::Pd
            && self.origin.get(&node).is_some_and(|(_, on)| on == "until")
    }

    /// The simulator state a header candidate may roll back to before it widens ([`QSim::send_loop`]).
    fn loop_snap(&self) -> LoopSnap {
        LoopSnap {
            nstmt: self.nstmt,
            nloc: self.nloc,
            cells: self.cells.len(),
            targets: self.targets.len(),
            todo: self.todo.len(),
            delays: self.delays.len(),
            tables: self.tables.len(),
            mtabs: self.mtabs.len(),
            rand_cells: self.rand_cells.len(),
            procs: self.memo.as_ref().map(|m| m.procs.len()),
            lprep_epoch: self.lprep_epoch(),
            live: stk(|s| s.live),
        }
    }

    /// Roll back to `s` after a failed exact attempt: the statement and local counters, and pass 1's procs (the
    /// failed attempt left some `busy`). `false` (no widening) when the attempt allocated a target, delay, table or
    /// random cell, or replaced a list's static stored list after it was read ([`QSim::lprep_epoch`]), which the
    /// counters cannot undo. State cells it allocated stay: they are keyed by node and the
    /// widened attempt reuses them, and both passes allocate them in the same order.
    fn loop_rollback(&mut self, s: &LoopSnap) -> bool {
        self.loop_rollback_keyed(s, false)
    }

    /// [`QSim::loop_rollback`]; with `keyed` (the loop path, [`QSim::send_loop`]) the cells of a run-time-written
    /// table and the state cells of a `random` the attempt reached stay as other state cells do: they are keyed by
    /// the table's name ([`QSim::mtab_cells`]) and by the node, and the widened attempt reuses them. In hvcc mode the
    /// delivery targets it reached stay too, keyed by the delay and message shape ([`QSim::target`]; still queued to
    /// be generated): hvcc's `metro.pd` schedules its `__delay` inside the loop it restarts. The pd modes keep the
    /// rollback they had, so their refusals do not move (a `pipe` first scheduled inside a loop keeps the depth
    /// refusal, `reentry_tests.rs`).
    fn loop_rollback_keyed(&mut self, s: &LoopSnap, keyed: bool) -> bool {
        let tkeyed = keyed && self.p.compat.rules().order_rules() == OrderRules::Hvcc;
        if (self.targets.len() != s.targets && !tkeyed)
            || (self.todo.len() != s.todo && !tkeyed)
            || self.delays.len() != s.delays
            || self.tables.len() != s.tables
            || (self.mtabs.len() != s.mtabs && !keyed)
            || (self.rand_cells.len() != s.rand_cells && !keyed)
            || self.lprep_epoch() != s.lprep_epoch
            || self.cells.len() < s.cells
        {
            return false;
        }
        self.nstmt = s.nstmt;
        self.nloc = s.nloc;
        if keyed {
            // the attempt is generated again: what it formed is gone
            stk(|k| k.live = s.live);
        }
        if let (Some(m), Some(n)) = (self.memo.as_mut(), s.procs) {
            m.truncate(n);
        }
        true
    }

    /// The user's box `node` is made from, as (node, class): a library or value box's user object (`origin`), else
    /// the box itself. The driver prints the node as the box's `object N` in its canvas.
    fn user_box(&self, node: usize) -> Option<(usize, String)> {
        match self.origin.get(&node) {
            Some((org, on)) => Some((*org, on.clone())),
            None => self.node(node).ok().map(|m| (m.index, m.name.clone())),
        }
    }

    /// `` `f` (node 2): its output reaches it again through `+` (node 3) before it has finished `` for a loop that
    /// re-enters the user box of `node`, sent back by the user box of `back` (left out when it is the same box or
    /// unknown): the head of a loop refusal, its box set.
    fn loop_head(&self, node: usize, back: Option<usize>) -> Diag {
        let (idx, name) = self
            .user_box(node)
            .unwrap_or_else(|| (node, String::from("(unknown)")));
        let through = match back.and_then(|b| self.user_box(b)) {
            Some((b, bn)) if b != idx => format!(" through `{}` (node {})", bn, b),
            _ => String::new(),
        };
        diag!(
            "control: `{}` (node {}): its output reaches it again{} before it has finished",
            name,
            idx,
            through
        )
        .at_node(idx, &name)
    }

    /// [`QUEUE_LOOP_REFUSAL`] for a loop whose header is `node`, re-entered by `back` ([`ActiveKey::back`]).
    fn loop_refusal(&self, node: usize, back: Option<usize>) -> Diag {
        self.loop_head(node, back)
            .map_text(|h| format!("{}, {}", h, QUEUE_LOOP_REFUSAL))
            .code(Code::MessageLoop)
            .id("QUEUE_LOOP_REFUSAL")
    }

    /// [`QUEUE_DEPTH_REFUSAL`] at `n`. When the send path ([`QSim::active`], the loop path's header candidates: every
    /// send on a real build) enters one user box more than once (a library box counts as its user object), the text
    /// names the loop the simulator kept unrolling: the user box entered most often (the first on the path among
    /// equals) and the user box whose send entered it last. Otherwise it is at `n`'s user box.
    fn depth_refusal(&self, n: &Node) -> Diag {
        let users: Vec<Option<usize>> = self
            .active
            .iter()
            .map(|a| self.user_box(a.node).map(|u| u.0))
            .collect();
        // A message through a library box's expansion enters several of its boxes in a row: one entry of its user box.
        let entered = |j: usize| users[j].is_some() && (j == 0 || users[j - 1] != users[j]);
        let mut count: HashMap<usize, usize> = HashMap::new();
        for j in (0..users.len()).filter(|j| entered(*j)) {
            *count.entry(users[j].expect("entered")).or_default() += 1;
        }
        let mut best: Option<(usize, usize)> = None;
        for j in (0..users.len()).filter(|j| entered(*j)) {
            let k = count[&users[j].expect("entered")];
            if k > 1 && best.is_none_or(|(_, bk)| k > bk) {
                best = Some((self.active[j].node, k));
            }
        }
        match best {
            Some((node, _)) => {
                // The last entry of the loop's box on the path, and the nearest other user box before it.
                let u = self.user_box(node).map(|u| u.0);
                let last = users.iter().rposition(|x| *x == u).unwrap_or(0);
                let back = (0..last)
                    .rev()
                    .find(|j| users[*j].is_some() && users[*j] != u)
                    .map(|j| self.active[j].node);
                self.loop_head(node, back)
                    .map_text(|h| {
                        format!(
                            "{}, and pdlang cannot bound how often (a synchronous message loop): {}",
                            h, QUEUE_DEPTH_REFUSAL
                        )
                    })
                    .code(Code::MessageLoop)
                .id("QUEUE_DEPTH_REFUSAL")
            }
            None => {
                let (idx, name) = self
                    .user_box(n.index)
                    .unwrap_or_else(|| (n.index, n.name.clone()));
                diag!(
                    "control: `{}` (node {}): {}: a very long chain of boxes, or a synchronous message loop the \
                     queue cannot bound",
                    name, idx, QUEUE_DEPTH_REFUSAL
                ).at_node(idx, &name)
                .code(Code::MessageLoop)
                .id("QUEUE_DEPTH_REFUSAL")
            }
        }
    }

    /// Is the libpd / pdlang-mode `until` whose user box is `org` one that nothing in the patch can stop
    /// (docs/DESIGN-control-runtime.md 100.3 "An `until` nothing stops")? Its stop is the `[0(` its right inlet feeds
    /// in `expand::pd_until_tmpl`; it is stopped when a message out of any box of its expansion (its loop body and
    /// what that reaches) can reach that box, following the connections and the `s` / `r` buses. A box on the way
    /// that may send to a name chosen at run time (an `s` with no plain name or a connected right inlet, a `;` part
    /// with a `$` target, a `list store`, a `text` / `qlist` sequencer) or a GUI box (its send name) counts as a
    /// stop, as does an expansion whose stop box is not found.
    fn pd_until_unstopped(&self, org: usize) -> bool {
        let mine = |i: &usize| {
            self.origin
                .get(i)
                .is_some_and(|(o, on)| *o == org && on == "until")
        };
        let boxes: Vec<usize> = self
            .p
            .nodes
            .iter()
            .map(|n| n.index)
            .filter(|i| mine(i))
            .collect();
        let Some(stop) = boxes.iter().copied().find(|i| {
            self.p.node(*i).is_some_and(|n| {
                n.kind == NodeKind::Placeholder && n.name == "msg" && n.body == ["0"]
            })
        }) else {
            return false;
        };
        let mut succ: HashMap<usize, Vec<usize>> = HashMap::new();
        for e in &self.p.edges {
            succ.entry(e.src_node).or_default().push(e.dst_node);
        }
        // The stop box and an expansion box wired into it (the right inlet, where the expansion keeps it as a box):
        // a connection into one of them from outside the expansion stops the loop.
        let mut stops: HashSet<usize> = HashSet::from([stop]);
        stops.extend(
            boxes
                .iter()
                .copied()
                .filter(|i| succ.get(i).is_some_and(|d| d.contains(&stop))),
        );
        let fed_right = |i: usize| {
            self.p
                .edges
                .iter()
                .any(|e| e.dst_node == i && e.dst_inlet == InletIdx::new(1))
        };
        let mut seen: HashSet<usize> = HashSet::new();
        let mut stack = boxes;
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            let Some(n) = self.p.node(x) else {
                return false;
            };
            let runtime_named = match n.kind {
                NodeKind::Placeholder => n.name != "msg" || n.body.iter().any(|t| t == "\\;"),
                _ => {
                    (super::msg::is_send_obj(n)
                        && (!self.send_name.contains_key(&x) || fed_right(x)))
                        || super::msg::is_list_store(n)
                        || matches!(
                            n.name.as_str(),
                            "text"
                                | "qlist"
                                | "textfile"
                                | "bng"
                                | "tgl"
                                | "nbx"
                                | "hsl"
                                | "vsl"
                                | "hslider"
                                | "vslider"
                                | "hradio"
                                | "vradio"
                                | "hdl"
                                | "vdl"
                                | "knob"
                                | "vu"
                                | "cnv"
                        )
                }
            };
            if runtime_named {
                return false;
            }
            for d in succ.get(&x).into_iter().flatten() {
                if stops.contains(d) && !mine(&x) {
                    return false;
                }
                stack.push(*d);
            }
            if let Some(nm) = self.send_name.get(&x) {
                stack.extend(self.bus.get(nm).into_iter().flatten().copied());
            }
        }
        true
    }

    /// A message into `node`'s `inlet`: the dispatcher. It tests each object family
    /// once, in the order the single function tested its arms, and calls the family function that holds those arms
    /// unchanged (docs/ARCHITECTURE.md 1.3). A family function re-tests its own arms in file order and ends in
    /// `unreachable!`; `send_sig_source` is called from three places, as its arms were.
    fn send_inner(
        &mut self,
        node: usize,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let n = self.node(node)?;
        if depth > MAX_DEPTH {
            return Err(self.depth_refusal(n));
        }
        if msg.is_empty() {
            return Err(cerr(n, "an empty message (internal)"));
        }
        if let Some(m) = pd_typed_msg_q(
            self.p.compat.rules().message_rules() == MessageRules::Pd,
            msg,
        ) {
            return self.send_inner(node, inlet, &m, out, depth);
        }
        // A one-float list into a signal object is that float, as the static schedule takes it (`sim::pd_list_float`).
        if let [QAtom::Sym(s), f @ QAtom::F(_)] = msg {
            if s == "list"
                && self.p.compat.rules().message_rules() == MessageRules::Pd
                && super::is_signal_obj(n)
            {
                return self.send_inner(node, inlet, std::slice::from_ref(f), out, depth);
            }
        }
        // `-fhost-gui`: a listed `listbox` (`host::hostgui`; none without the flag).
        if n.kind == NodeKind::Object && n.name == super::host::GUI_LISTBOX {
            return self.gui_listbox_q(node, n, inlet, msg, out, depth);
        }
        // A fed pd-mode `listbox` (`desugar::lower_pd_list_atoms`, named by `host::with_gui_sources`).
        if n.kind == NodeKind::Object && n.name == super::host::PD_LISTBOX {
            return self.pd_listbox_q(node, n, inlet, msg, out, depth);
        }
        // A bang into a pd-mode class with no bang method (`moses`): Pd's post, and nothing is sent.
        if inlet == InletIdx::new(0)
            && matches!(msg[0], QAtom::Bang)
            && self.p.compat.rules().message_rules() == MessageRules::Pd
        {
            if let Some((_, c)) = self.origin.get(&node) {
                if pd_no_bang_entry(c, &n.name) {
                    let post = pd_bang_qpost(c);
                    return self.push(out, post);
                }
            }
        }
        // A run-time symbol reaches only the objects that lower one (symvals.rs); a pd-mode float-only `pack` is
        // Pd's on it by its type alone ([`QSim::pd_pack_float_q`]).
        let pd_pack =
            n.name == HV_PACK && self.p.compat.rules().message_rules() == MessageRules::Pd;
        if msg.iter().any(|a| matches!(a, QAtom::Id(_))) && !pd_pack && !self.takes_sym_id(n, inlet)
        {
            return Err(cerr::<Diag>(n, QUEUE_SYMID_REFUSAL).code(Code::QueueClass));
        }
        if n.name == PD_SYMBOL && n.kind == NodeKind::Object {
            return self.pd_symbol_q(node, n, inlet, msg, out, depth);
        }
        if n.name == super::symvals::PD_SYMATOM && n.kind == NodeKind::Object {
            return self.pd_symatom_q(node, n, inlet, msg, out, depth);
        }
        if n.name == PD_SEL1 && n.kind == NodeKind::Object {
            return self.pd_sel1_q(node, n, inlet, msg, out, depth);
        }
        if n.name == PD_ROUTE1 && n.kind == NodeKind::Object {
            return self.pd_route1_q(node, n, inlet, msg, out, depth);
        }
        // A pd-mode `pack` is Pd's: with a symbol slot [`QSim::pd_pack_q`], float-only [`QSim::pd_pack_float_q`]
        // (a `list` selector's atoms spread over its slots, a message of another type is Pd's post).
        if n.name == HV_PACK && self.p.compat.rules().message_rules() == MessageRules::Pd {
            if pd_pack_has_sym_slot(n) {
                return self.pd_pack_q(node, n, inlet, msg, out, depth);
            }
            return self.pd_pack_float_q(node, n, inlet, msg, out, depth);
        }
        if let Some(rd) = super::soundfiler::EmbeddedRead::of(n) {
            // An embedded `soundfiler read` (soundfiler.rs): Pd's posts, then the info list, then the frames, all
            // constants. Only the init target (the load cascade) sends one a message.
            if !self.init_gen {
                return Err(
                    cerr::<Diag>(n, super::soundfiler::SF_RUNTIME_REFUSAL).code(Code::Soundfiler)
                );
            }
            for (label, words) in rd.posts {
                let atoms = words.into_iter().map(QAtom::Sym).collect();
                self.push(out, QStmt::Print { label, atoms })?;
            }
            let mut info: Vec<QAtom> = rd.info.iter().map(|v| QAtom::F(QV::K(*v as f32))).collect();
            info.push(QAtom::Sym(rd.endian));
            self.emit(node, OutletIdx::new(1), &info, out, depth)?;
            return self.emit(
                node,
                OutletIdx::new(0),
                &[QAtom::F(QV::K(rd.frames as f32))],
                out,
                depth,
            );
        }
        if let Some(reads) = super::soundfiler::HostRead::of(n) {
            return self.pd_host_load_q(node, n, reads, out, depth);
        }
        if n.kind == NodeKind::Placeholder {
            // A bang into a pd-mode `until` reaches its expansion's `[-1(` (`expand::pd_until_tmpl`: a count of -1,
            // a loop until stopped): refused when nothing can stop it.
            if n.name == "msg" && n.body == ["-1"] && self.pd_until_node(node) {
                let org = self.origin[&node].0;
                if self.pd_until_unstopped(org) {
                    return Err(diag!(
                        "control: `until` (node {}): {}",
                        org,
                        PD_UNTIL_UNSTOPPED_REFUSAL
                    )
                    .at_node(org, "until")
                    .code(Code::MessageLoop)
                    .id("PD_UNTIL_UNSTOPPED_REFUSAL"));
                }
            }
            return self.send_msg_box(node, n, msg, out, depth);
        }
        let nm = n.name.as_str();
        // A control `expr` (src/control/ctlexpr.rs `QSim::expr_q`).
        if is_expr_obj(n) {
            return self.expr_q(n, inlet, msg, out, depth);
        }
        let first_f = match &msg[0] {
            QAtom::F(v) => Some(v.clone()),
            _ => None,
        };
        // libpd / pdlang mode's `vu` (g_vumeter.c; vu.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd && super::vu::is_pd_vu_box(n) {
            // A bang into the typed `ft1` inlet (a host receiver's bang arm into `[r NAME] -> vu` inlet 1) is
            // `inlet_bang`'s `inlet_wrong` (src/m_obj.c): Pd posts the error and the box does nothing.
            if inlet == InletIdx::new(1) && matches!(msg, [QAtom::Bang] | []) {
                let atoms = ["inlet:", "expected", "'float'", "but", "got", "'bang'"]
                    .iter()
                    .map(|s| QAtom::Sym(s.to_string()))
                    .collect();
                return self.push(
                    out,
                    QStmt::Print {
                        label: "error".to_string(),
                        atoms,
                    },
                );
            }
            return self.pd_vu_q(node, n, inlet, msg, out, depth);
        }
        // A C external (ext_q.rs): the method call and the outlets' downstream.
        if self.p.compat.rules().class_model() == ClassModel::Pd && super::ext_q::is_pd_ext_box(n) {
            return self.pd_ext_q(node, n, inlet, msg, out, depth);
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd && super::bag::is_pd_bag_box(n) {
            return self.pd_bag_q(node, n, inlet, msg, out, depth);
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd && super::poly::is_pd_poly_box(n) {
            return self.pd_poly_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's `samplerate~` (d_ugen.c; samplerate.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && super::samplerate::is_pd_samplerate_box(n)
        {
            return self.pd_samplerate_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's reading `array` subcommands (x_array.c).
        if self.p.compat.rules().class_model() == ClassModel::Pd && is_pd_array_box(n) {
            return self.pd_array_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's read-only `text` (x_text.c; symvals/text.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && super::symvals::text::is_pd_text_box(n)
        {
            return self.pd_text_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's ELSE `dollsym`, as the loader rewrites it (dollsym.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && super::dollsym::is_else_dollsym(n)
        {
            return self.pd_else_dollsym_q(node, n, msg, out, depth);
        }
        // libpd / pdlang mode's ELSE `receiver` with a box wired into it, as the loader keeps it (elsereceiver.rs).
        if self.p.compat.rules().message_rules() == MessageRules::Pd
            && super::elsereceiver::is_else_receiver(n)
        {
            return self.pd_else_receiver_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's ELSE `format` over finite input sets (elseformat.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && super::elseformat::is_else_format(n)
        {
            return self.pd_else_format_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's `makefilename` over finite input sets (x_connective.c; symvals/makefilename.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && super::symvals::makefilename::is_pd_mkfn_box(n)
        {
            return self.pd_mkfn_q(node, n, inlet, msg, out, depth);
        }
        // libpd / pdlang mode's control `tabwrite`, `tabread` and `tabread4` (d_array.c).
        if self.p.compat.rules().table_model() == TableModel::Pd
            && n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "tabwrite" | "tabread" | "tabread4")
        {
            return self.pd_tab_q(node, n, inlet, msg, out, depth);
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && (is_pd_value_box(n) || nm == PD_VCOMMON)
        {
            return self.send_pd_value(node, n, inlet, msg, out, depth);
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd && nm == super::symvals::PD_VFOLD {
            return self.pd_vfold_recv(n, msg, out);
        }
        if nm == HV_VAR
            || float_obj_value(n).is_some()
            || nm.starts_with(HV_SWITCH)
            || nm == HV_SLICE
            || nm == HV_CAST_B
            || is_bang_obj(n)
            || nm == HV_UNUSED_INLET
            || nm == HV_IF
            || nm == "@hv __delay"
            || nm == "@hv system"
            || nm == HV_FLOOR
            || nm == HV_CEIL
            || nm == HV_PACK
            || nm == HV_RANDOM
        {
            return self.send_hv_prim(node, n, inlet, msg, out, depth, first_f);
        }
        if nm == PD_TIMER || nm == PD_LINE || nm == PD_RANDOM {
            return self.send_pd_prim(node, n, inlet, msg, out, depth);
        }
        if nm == HV_TABLEN || nm == HV_TABREAD {
            return self.send_hv_tabread(node, n, inlet, msg, out, depth);
        }
        if nm == HV_TABWRITE {
            return self.send_hv_tabwrite(node, n, inlet, msg, out);
        }
        if nm == HV_LIST
            && self.p.compat.rules().message_rules() == MessageRules::Pd
            && matches!(n.args.first(), Some(Arg::Sym(t)) if PD_QUEUE_LIST_TYPES.contains(&t.as_str()))
        {
            return self.pd_list_q(node, n, inlet, msg, out, depth);
        }
        if nm == HV_LIST
            && self.p.compat.rules().message_rules() == MessageRules::Pd
            && matches!(n.args.first(), Some(Arg::Sym(t)) if t == "store")
        {
            return self.pd_list_store_q(node, n, inlet, msg, out, depth);
        }
        if nm == PD_LIST_FROMSYM || nm == PD_LIST_TOSYM {
            return Err(cerr::<Diag>(n, PD_LIST_SYM_QUEUE_REFUSAL)
                .code(Code::RuntimeSymbol)
                .id("PD_LIST_SYM_QUEUE_REFUSAL"));
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd && super::sim::fudi::is_pd_fudi(n)
        {
            return Err(cerr::<Diag>(n, super::sim::fudi::PD_FUDI_QUEUE_REFUSAL)
                .id("PD_FUDI_QUEUE_REFUSAL"));
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd && super::sim::oscpkt::is_pd_osc(n)
        {
            return Err(cerr::<Diag>(n, super::sim::oscpkt::PD_OSC_QUEUE_REFUSAL)
                .id("PD_OSC_QUEUE_REFUSAL"));
        }
        if is_hv_prim(n) {
            return Err(cerr::<Diag>(n, QUEUE_OBJ_REFUSAL)
                .id("QUEUE_OBJ_REFUSAL")
                .code(Code::QueueClass));
        }
        if let Some((c, cap)) = self.vline_cell.get(&node).cloned() {
            return self.send_vline(n, inlet, msg, out, c, cap);
        }
        if self.line_cell.contains_key(&node) {
            return self.send_sig_source(node, n, inlet, msg, out, first_f);
        }
        if self.bp_cell.contains_key(&node) || self.lop_cell.contains_key(&node) {
            return self.send_sig_simple_filter(node, n, inlet, msg, out);
        }
        if self.p.compat.rules().table_model() == TableModel::Hvcc
            && self.tabw_cell.contains_key(&node)
        {
            return self.send_hv_tabw(node, n, inlet, msg, out, depth);
        }
        if self.tabsel_cell.contains_key(&node) {
            return self.send_sig_tabsel(node, n, inlet, msg, out);
        }
        if let Some(c) = self.delr_cell.get(&node).cloned() {
            return self.send_sig_delread(c, n, inlet, msg, out);
        }
        if self.tabp_cell.contains_key(&node)
            || self.tabo_cell.contains_key(&node)
            || self.tabw_cell.contains_key(&node)
        {
            return self.send_sig_table(node, n, inlet, msg, out);
        }
        if self.biquad_cell.contains_key(&node) || self.vcf_cell.contains_key(&node) {
            return self.send_sig_raw_filter(node, n, inlet, msg, out);
        }
        if (!self.osc_cell.contains_key(&node) && self.phase_cell.contains_key(&node))
            || self.sig_cell.contains_key(&node)
        {
            return self.send_sig_source(node, n, inlet, msg, out, first_f);
        }
        if self.thr_cell.contains_key(&node) || self.snap_cell.contains_key(&node) {
            return self.send_sig_probe(node, n, inlet, msg, out, depth);
        }
        if self.osc_cell.contains_key(&node) {
            return self.send_sig_source(node, n, inlet, msg, out, first_f);
        }
        if n.kind == NodeKind::Object && (binop_of(nm).is_some() || unop_of(nm).is_some()) {
            return self.send_arith(node, n, inlet, msg, out, depth, first_f);
        }
        self.send_flow(node, n, inlet, msg, out, depth, first_f)
    }

    /// A message box: each `;`-free part, its `$k` from the incoming message, sent from outlet 0.
    fn send_msg_box(
        &mut self,
        node: usize,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if n.kind == NodeKind::Placeholder {
            if n.name != "msg" {
                return Err(cerr::<Diag>(n, QUEUE_OBJ_REFUSAL)
                    .id("QUEUE_OBJ_REFUSAL")
                    .code(Code::QueueClass));
            }
            if self.p.compat.rules().message_rules() == MessageRules::Pd {
                // The message box's own methods (src/g_text.c): `set` replaces its atoms with no output
                // (`message_set`); the `add*` methods edit them too and are refused.
                if let Some(QAtom::Sym(sel)) = msg.first() {
                    if PD_MSG_EDIT_SELECTORS.contains(&sel.as_str()) {
                        return Err(cerr(n, QUEUE_MSG_EDIT_REFUSAL));
                    }
                    if sel == "set" {
                        return self.pd_msg_set(node, n, &msg[1..], out);
                    }
                }
                // Any other message makes a box `set` may edit output its atoms as they now are (`message_bang`,
                // `message_float`, ...: the box holds no `$k`, so the message's own atoms are not read).
                if let Some(mc) = self.pd_msg_cells(node, n)? {
                    return self.pd_msg_output(node, &mc, out, depth);
                }
            }
            // libpd / pdlang mode: a box with a `;` target `$k` is Pd's `binbuf_eval` (symvals.rs).
            if self.p.compat.rules().message_rules() == MessageRules::Pd {
                if let Some(parts) = super::symvals::pd_semi_parts(n) {
                    return self.pd_semi_box(node, n, parts, msg, out, depth);
                }
            }
            let sp = super::msg::split_msg_in(self.p.compat, n)?;
            if !sp.remote.is_empty() {
                return Err(cerr::<Diag>(n, QUEUE_REMOTE_REFUSAL)
                    .id("QUEUE_REMOTE_REFUSAL")
                    .code(Code::SendReceive));
            }
            if sp.local.is_empty() {
                // libpd / pdlang mode: any message into an empty box is `binbuf_eval` of an empty binbuf
                // (src/g_text.c, src/m_binbuf.c): nothing is sent and nothing posted.
                if self.p.compat.rules().message_rules() == MessageRules::Pd {
                    return Ok(());
                }
                return Err(cerr(n, "an empty message box is not supported"));
            }
            // libpd / pdlang mode: `$k` names argument k of a message led by a selector (`symbol`, `list` or any
            // other, constant or run-time; symvals.rs `pd_dollar_args`), and a bang none (`message_bang`,
            // src/g_text.c: `binbuf_eval` with no atoms); a float or a float-led list keeps its atoms.
            let args = if self.p.compat.rules().message_rules() == MessageRules::Pd {
                super::symvals::pd_dollar_args(msg)
            } else {
                msg
            };
            for (mi, part) in sp.local.into_iter().enumerate() {
                let padded = self.pd_dollar_posts(n, &part, args, out)?;
                let mut m = self.box_atoms(n, mi, &part, padded.as_deref().unwrap_or(args), out)?;
                if self.p.compat.rules().message_rules() == MessageRules::Pd {
                    match self.pd_box_out_q(m, out)? {
                        Some(cut) => m = cut,
                        None => continue,
                    }
                }
                self.emit(node, OutletIdx::new(0), &m, out, depth)?;
            }
            return Ok(());
        }
        unreachable!("send_msg_box: not a message box")
    }

    /// libpd / pdlang mode: Pd's float-only `pack` (src/x_connective.c `pack_*` at f009fd8d), a state cell per slot,
    /// each starting as its argument (`pack_new`). A bang outputs the slots; a float sets slot 0 and outputs; a list
    /// (or another selector, then its atoms) is `obj_list` (src/m_obj.c): atoms 1.. into the cold inlets (extra
    /// atoms dropped), then atom 0 into the left inlet, the empty list the bang method. A symbol into the left
    /// inlet is Pd's "pack_symbol: wrong type" post with no output; a cold inlet ([`QSim::pd_pack_cold_q`]) takes a
    /// float only. Every choice is by the atoms' types, which the queue knows at compile time.
    #[allow(clippy::too_many_arguments)]
    fn pd_pack_float_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let width = n.args.len();
        if inlet >= InletIdx::new(width) {
            return Err(
                cerr::<Diag>(n, &format!("`pack` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        let mut cells = Vec::with_capacity(width);
        for (i, a) in n.args.iter().enumerate() {
            if let Some(c) = self.pack_cells.get(&(node, i)) {
                cells.push(*c);
                continue;
            }
            let c = self.cells.len() as u32;
            self.cells
                .push(super::c_float_literal(a.as_num().unwrap_or(0.0)));
            self.pack_cells.insert((node, i), c);
            cells.push(c);
        }
        let Some(inp) = pd_typed_in_q(msg) else {
            return Err(cerr::<Diag>(n, super::symvals::PD_PACK_MSG_REFUSAL).code(Code::NoMethod));
        };
        if inlet > InletIdx::new(0) {
            return self.pd_pack_cold_q(cells[inlet.index()], &inp, out);
        }
        let head = match inp {
            PdTypedInQ::Bang => None,
            PdTypedInQ::Float(v) => Some(QAtom::F(v)),
            PdTypedInQ::Sym => Some(QAtom::Sym(String::new())),
            PdTypedInQ::BadFloat => {
                let words = super::msg::pd_badarg_words("pack", "float").join(" ");
                return self.push(out, pd_error_qpost(&words));
            }
            PdTypedInQ::List(atoms) => self.pd_pack_spread_q(&cells, atoms, out)?,
            PdTypedInQ::Any(sel, rest) => {
                let atoms = std::iter::once(QAtom::Sym(sel)).chain(rest).collect();
                self.pd_pack_spread_q(&cells, atoms, out)?
            }
        };
        match head {
            Some(QAtom::F(v)) => self.push(out, QStmt::Store(CellId::from_untyped(cells[0]), v))?,
            Some(_) => return self.push(out, pd_error_qpost("pack_symbol: wrong type")),
            None => {}
        }
        let mut m = Vec::with_capacity(width);
        for c in &cells {
            m.push(QAtom::F(
                self.let_(out, QE::Load(CellId::from_untyped(*c)))?,
            ));
        }
        self.emit(node, OutletIdx::new(0), &m, out, depth)
    }

    /// `obj_list` of a non-empty list `atoms` into a float-only `pack` ([`QSim::pd_pack_float_q`]): atoms 1.. into
    /// the cold inlets of `cells` (the atoms past the last dropped); returns atom 0, for the left inlet (`None`: the
    /// empty list, `pd_emptylist`'s bang).
    fn pd_pack_spread_q(
        &mut self,
        cells: &[u32],
        atoms: Vec<QAtom>,
        out: &mut Vec<QStmt>,
    ) -> Result<Option<QAtom>, Diag> {
        for (i, a) in atoms.iter().enumerate().take(cells.len()).skip(1) {
            let inp = match a {
                QAtom::F(v) => PdTypedInQ::Float(v.clone()),
                _ => PdTypedInQ::Sym,
            };
            self.pd_pack_cold_q(cells[i], &inp, out)?;
        }
        Ok(atoms.into_iter().next())
    }

    /// A message `inp` into a float inlet (`floatinlet_new`, src/m_obj.c at f009fd8d: a float-only `pack`'s cold
    /// inlet, a pd-mode `float` / `int`'s right inlet), its slot `cell`: a float or a one-float list is stored; any other message is the inlet's `inlet_wrong`, Pd's "inlet:
    /// expected 'float' but got '<selector>'" post (`bang`, `symbol`, `list` or the selector), and stores nothing.
    fn pd_pack_cold_q(
        &mut self,
        cell: u32,
        inp: &PdTypedInQ,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let sel = match inp {
            PdTypedInQ::Float(v) => {
                return self.push(out, QStmt::Store(CellId::from_untyped(cell), v.clone()))
            }
            PdTypedInQ::List(a) => match a.as_slice() {
                [QAtom::F(v)] => {
                    return self.push(out, QStmt::Store(CellId::from_untyped(cell), v.clone()))
                }
                _ => "list",
            },
            PdTypedInQ::BadFloat => {
                let words = super::msg::pd_badarg_words("inlet", "float").join(" ");
                return self.push(out, pd_error_qpost(&words));
            }
            PdTypedInQ::Bang => "bang",
            PdTypedInQ::Sym => "symbol",
            PdTypedInQ::Any(s, _) => s.as_str(),
        };
        let text = format!("inlet: expected 'float' but got '{}'", sel);
        self.push(out, pd_error_qpost(&text))
    }

    /// libpd / pdlang mode: `message_set` (src/g_text.c) on message box `node`: its atoms become `args` (already
    /// evaluated: a `$k` the setter held was substituted when it sent), with no output. Modelled on the box's state
    /// cells ([`QSim::pd_msg_cells`]): a `set` whose atoms are one of the shapes the box can hold (the same symbols,
    /// floats at the same places) stores its floats and that shape's code; anything else is refused by name.
    fn pd_msg_set(
        &mut self,
        node: usize,
        n: &Node,
        args: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let Some(mc) = self.pd_msg_cells(node, n)? else {
            return Err(cerr(n, QUEUE_MSG_SET_BOX_REFUSAL));
        };
        let fits =
            |s: &Vec<MsgAtom>| s.len() == args.len() && s.iter().zip(args).all(|(x, a)| x.fits(a));
        let Some(i) = mc.shapes.iter().position(fits) else {
            return Err(cerr(n, QUEUE_MSG_SET_SHAPE_REFUSAL));
        };
        for (c, a) in mc.vals.iter().zip(args) {
            if let QAtom::F(v) = a {
                self.push(out, QStmt::Store(CellId::from_untyped(*c), v.clone()))?;
            }
        }
        if let Some(c) = mc.shape {
            self.push(
                out,
                QStmt::Store(CellId::from_untyped(c), QV::K(mc.code(i))),
            )?;
        }
        Ok(())
    }

    /// libpd / pdlang mode: a message box modelled by [`QSim::pd_msg_cells`] outputs the atoms it now holds
    /// (`message_bang`, `message_float`, ...: `binbuf_eval` of its binbuf, which holds no `$k`): its shape's atoms,
    /// each float from the value cell of its place, as one message, which the box's responder sends on as it does a
    /// box of those atoms ([`QSim::pd_box_out_q`]: a symbol first is that selector's message); nothing when it holds
    /// none. With more than one possible shape, one branch per shape on the shape cell, exactly one taken.
    fn pd_msg_output(
        &mut self,
        node: usize,
        mc: &MsgCells,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let deliver = |s: &mut Self, i: usize, o: &mut Vec<QStmt>| -> Result<(), Diag> {
            let shape = &mc.shapes[i];
            if shape.is_empty() {
                return Ok(());
            }
            let mut m = Vec::with_capacity(shape.len());
            for (c, a) in mc.vals.iter().zip(shape) {
                m.push(match a {
                    MsgAtom::F => QAtom::F(s.let_(o, QE::Load(CellId::from_untyped(*c)))?),
                    MsgAtom::K(k) => k.clone(),
                });
            }
            match s.pd_box_out_q(m, o)? {
                Some(m) => s.emit(node, OutletIdx::new(0), &m, o, depth),
                None => Ok(()),
            }
        };
        let Some(c) = mc.shape else {
            return deliver(self, 0, out);
        };
        let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
        // `if k == c0 {..} else if k == c1 {..} ... else {last}`, built from the last shape back.
        let last = mc.shapes.len() - 1;
        let mut tail = self.arm(out, |s, a| deliver(s, last, a))?;
        for i in (0..last).rev() {
            let a = self.arm(out, |s, a| deliver(s, i, a))?;
            let cond = QCond::BitsEq(k.clone(), mc.code(i).to_bits());
            tail = vec![QStmt::If(cond, a, tail)];
        }
        for st in tail {
            self.push(out, st)?;
        }
        Ok(())
    }

    /// libpd / pdlang mode: the state cells of message box `node` when a `set` may replace its atoms on the run-time
    /// queue: a message box whose text holds a part starting with `set` is wired into it (a static property of the
    /// patch, so the box's every dispatch reads the cells whichever target is generated first), and its text is one
    /// message of constant atoms, floats and symbols (no `$k`, `,` or `;`; none at all for an empty box), so its
    /// output never depends on the message it receives. The shapes it can hold are its own and each wired setter
    /// part's (the atoms after `set`: a `$k` a float, a symbol that constant), known from the patch: value cells for
    /// the longest (each the box's own float at creation, 0 elsewhere), and a shape cell (the box's own shape's code
    /// at creation) only when there is more than one, so a box every setter gives its own shape keeps one cell per
    /// place alone. A setter part holding a dollar symbol (`foo$1`) gives no shape: its `set` carries a run-time
    /// symbol, and is refused when it is reached. `None` for any other box: its output stays the compile-time one,
    /// and a `set` that reaches it is refused ([`QSim::pd_msg_set`]).
    pub(super) fn pd_msg_cells(&mut self, node: usize, n: &Node) -> Result<Option<MsgCells>, Diag> {
        if let Some(c) = self.msg_cells.get(&node) {
            return Ok(c.clone());
        }
        let cells = self.pd_msg_box_shape(node, n)?.map(|(own, init)| {
            let mut found = vec![own.clone()];
            found.extend(self.pd_msg_set_shapes(node));
            let floats = |s: &Vec<MsgAtom>| s.iter().all(|a| *a == MsgAtom::F);
            // Stable: the shapes with a constant keep the order they were found in.
            found.sort_by_key(|s| if floats(s) { (0, s.len()) } else { (1, 0) });
            let mut shapes: Vec<Vec<MsgAtom>> = Vec::with_capacity(found.len());
            for s in found {
                if !shapes.contains(&s) {
                    shapes.push(s);
                }
            }
            let max = shapes.iter().map(Vec::len).max().unwrap_or(0);
            let mut cell = |v: f32| {
                let c = self.cells.len() as u32;
                self.cells.push(v);
                c
            };
            let vals = (0..max)
                .map(|i| cell(init.get(i).copied().unwrap_or(0.0)))
                .collect::<Vec<u32>>();
            let mut mc = MsgCells {
                vals,
                shapes,
                shape: None,
            };
            if mc.shapes.len() > 1 {
                let i = mc.shapes.iter().position(|s| *s == own).expect("own shape");
                mc.shape = Some(cell(mc.code(i)));
            }
            mc
        });
        self.msg_cells.insert(node, cells.clone());
        Ok(cells)
    }

    /// The shape of message box `node` when [`QSim::pd_msg_cells`] models it (`set`-fed, one message of floats and
    /// symbols), and its float at each place (0 at a constant).
    fn pd_msg_box_shape(&self, node: usize, n: &Node) -> Result<Option<BoxShape>, Diag> {
        if !self.pd_msg_set_fed(node)
            || super::symvals::pd_semi_parts(n).is_some()
            || self.pd_msg_split_part(node)
        {
            return Ok(None);
        }
        let sp = super::msg::split_msg_in(self.p.compat, n)?;
        let part: &[String] = match (sp.local.as_slice(), sp.remote.is_empty()) {
            ([], true) => &[],
            ([part], true) => part,
            _ => return Ok(None),
        };
        let Some(shape) = self.pd_msg_shape_toks(n, part, false) else {
            return Ok(None);
        };
        let init = parse_msg_tokens(self.p.compat, n, part, true)?
            .into_iter()
            .map(|a| match a {
                BoxAtom::Lit(MAtom::F(v)) => v,
                _ => 0.0,
            })
            .collect();
        Ok(Some((shape, init)))
    }

    /// The shape of the atoms `toks` of message box `n`: a float a float place, a symbol or `bang` that constant, a
    /// `$k` a float place when `dollar` (a setter's `$k`, which a float into the setter fills); `None` when it holds
    /// a dollar symbol, a `$k` without `dollar`, or a token that does not parse.
    fn pd_msg_shape_toks(&self, n: &Node, toks: &[String], dollar: bool) -> Option<Vec<MsgAtom>> {
        let body = super::msg::parse_msg_tokens_pd(self.p.compat, n, toks, true, true).ok()?;
        body.into_iter()
            .map(|a| match a {
                BoxAtom::Lit(MAtom::F(_)) => Some(MsgAtom::F),
                BoxAtom::Lit(MAtom::Bang) => Some(MsgAtom::K(QAtom::Bang)),
                BoxAtom::Lit(MAtom::Stop) => Some(MsgAtom::K(QAtom::Sym("stop".into()))),
                BoxAtom::Lit(MAtom::Sym(s)) => Some(MsgAtom::K(QAtom::Sym(s))),
                BoxAtom::Dollar(_) if dollar => Some(MsgAtom::F),
                BoxAtom::Dollar(_) | BoxAtom::DollSym(_) => None,
            })
            .collect()
    }

    /// libpd / pdlang mode: a message box's message `m` as its responder sends it on (`binbuf_eval`, then
    /// `messresponder_*`, src/g_text.c): `list` dropped before a float list ([`pd_box_list`]), the `float` method's
    /// `badarg` post in place of any output (`None`), the selector's cut ([`pd_responder_cut_q`]).
    fn pd_box_out_q(
        &mut self,
        m: Vec<QAtom>,
        out: &mut Vec<QStmt>,
    ) -> Result<Option<Vec<QAtom>>, Diag> {
        let m = pd_box_list(m);
        if pd_float_badarg_q(&m) {
            let words = super::msg::pd_badarg_words(super::msg::PD_MSG_RESPONDER, "float");
            self.push(
                out,
                QStmt::Print {
                    label: "error".to_string(),
                    atoms: words.into_iter().map(QAtom::Sym).collect(),
                },
            )?;
            return Ok(None);
        }
        Ok(Some(pd_responder_cut_q(m)))
    }

    /// May message box `node` be one part of a box with `;` parts? `lower_pd_sends` (desugar.rs) splits such a box
    /// into its local part and one `[msg( -> [s <name>]` chain per `;` part, each wired from the original's senders,
    /// so a `set` reaches every part although Pd replaces the whole box. Told apart from the patch alone: the box
    /// feeds a `send`, or another message box with the same senders does. An over-approximation (a box the patch
    /// itself wires into `[s]` counts), which only refuses a `set`.
    fn pd_msg_split_part(&self, node: usize) -> bool {
        let feeds_send = |m: usize| {
            self.out.get(&(m, OutletIdx::new(0))).is_some_and(|v| {
                v.iter().any(|(d, _)| {
                    self.node(*d).is_ok_and(|x| {
                        x.kind == NodeKind::Object && matches!(x.name.as_str(), "s" | "send")
                    })
                })
            })
        };
        if feeds_send(node) {
            return true;
        }
        let senders = |m: usize| {
            let mut v: Vec<(usize, OutletIdx)> = self
                .out
                .iter()
                .filter(|(_, d)| d.iter().any(|(x, xi)| *x == m && *xi == InletIdx::new(0)))
                .map(|(k, _)| *k)
                .collect();
            v.sort_unstable();
            v
        };
        let mine = senders(node);
        self.p.nodes.iter().any(|m| {
            m.index != node
                && m.kind == NodeKind::Placeholder
                && m.name == "msg"
                && feeds_send(m.index)
                && senders(m.index) == mine
        })
    }

    /// Is a message box with a part starting with `set` wired into inlet 0 of `node`?
    fn pd_msg_set_fed(&self, node: usize) -> bool {
        !self.pd_msg_setters(node).is_empty()
    }

    /// Each part starting with `set` of each message box wired into inlet 0 of `node`, as (setter node, the part's
    /// atoms after `set`), setters in node order.
    fn pd_msg_setters(&self, node: usize) -> Vec<(usize, Vec<String>)> {
        let mut from = self.senders_of(node, Some(InletIdx::new(0)));
        from.sort_unstable();
        from.dedup();
        let mut parts = Vec::new();
        for s in from {
            let Ok(m) = self.node(s) else { continue };
            if m.kind != NodeKind::Placeholder || m.name != "msg" {
                continue;
            }
            if let Ok(sp) = super::msg::split_msg_in(self.p.compat, m) {
                for part in sp.local {
                    if part.first().is_some_and(|t| t == "set") {
                        parts.push((s, part[1..].to_vec()));
                    }
                }
            }
        }
        parts
    }

    /// The shape of each wired setter part ([`QSim::pd_msg_setters`]) that has one ([`QSim::pd_msg_shape_toks`]).
    fn pd_msg_set_shapes(&self, node: usize) -> Vec<Vec<MsgAtom>> {
        self.pd_msg_setters(node)
            .into_iter()
            .filter_map(|(s, toks)| {
                let m = self.node(s).ok()?;
                self.pd_msg_shape_toks(m, &toks, true)
            })
            .collect()
    }

    /// libpd / pdlang mode: Pd's `binbuf_eval` on a `$k` past the incoming message's `args.len()` atoms
    /// (src/m_binbuf.c): it posts `error: $k: argument number out of range` and uses 0 (as for a `-fhost-gui`
    /// click, `message_click`'s one float 0, into a box with a `$2`). One post per such `$k`, in the part's order, is
    /// pushed to `out`, and the arguments padded with 0 up to the highest are returned; `None` when no `$k` is past
    /// them, and in hvcc mode (the box keeps hvcc's refusal, [`Self::box_atoms`]).
    fn pd_dollar_posts(
        &mut self,
        n: &Node,
        part: &[String],
        args: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<Option<Vec<QAtom>>, Diag> {
        if self.p.compat.rules().message_rules() == MessageRules::Hvcc {
            return Ok(None);
        }
        let body = super::msg::parse_msg_tokens_pd(self.p.compat, n, part, true, true)?;
        // A dollar symbol's reference past the arguments is refused before they are padded (Pd posts and sends the
        // symbol unrealised, `binbuf_realizedollsym`).
        for a in &body {
            if let BoxAtom::DollSym(s) = a {
                let len = args.len();
                if let Some(k) = super::dollsym::pd_dollsym_refs(s)
                    .into_iter()
                    .find(|&k| k < 1 || k as u64 > len as u64)
                {
                    return Err(
                        cerr::<Diag>(n, &super::dollsym::dollsym_range_refusal(s, k, len))
                            .code(Code::BadArgument),
                    );
                }
            }
        }
        let past: Vec<usize> = body
            .into_iter()
            .filter_map(|a| match a {
                BoxAtom::Dollar(k) if k > args.len() => Some(k),
                _ => None,
            })
            .collect();
        let Some(&top) = past.iter().max() else {
            return Ok(None);
        };
        for k in past {
            self.push(
                out,
                QStmt::Print {
                    label: "error".to_string(),
                    atoms: super::msg::pd_range_words(k)
                        .into_iter()
                        .map(QAtom::Sym)
                        .collect(),
                },
            )?;
        }
        let mut padded = args.to_vec();
        padded.resize(top, QAtom::F(QV::K(0.0)));
        Ok(Some(padded))
    }

    /// One message of box `n` (its tokens `part`, the box's message `mi`), `$k` read from `args`; in libpd / pdlang
    /// mode a dollar symbol is realised from `args` ([`QSim::pd_dollsym_q`], its lookups pushed to `out`).
    pub(super) fn box_atoms(
        &mut self,
        n: &Node,
        mi: usize,
        part: &[String],
        args: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<Vec<QAtom>, Diag> {
        if super::dollsym::pd_dollsym_dest(n).is_some() {
            return Err(cerr(n, super::dollsym::DOLLSYM_DEST_QUEUE_REFUSAL));
        }
        let pd = self.p.compat.rules().message_rules() == MessageRules::Pd;
        let body = super::msg::parse_msg_tokens_pd(self.p.compat, n, part, true, pd)?;
        let mut m = Vec::with_capacity(body.len());
        for (ai, a) in body.into_iter().enumerate() {
            match a {
                BoxAtom::DollSym(s) => {
                    let a = self.pd_dollsym_q(n.index, n, (mi, ai), &s, args, out)?;
                    m.push(a);
                }
                BoxAtom::Lit(MAtom::F(v)) => m.push(QAtom::F(QV::K(v))),
                BoxAtom::Lit(MAtom::Bang) => m.push(QAtom::Bang),
                BoxAtom::Lit(MAtom::Stop) => m.push(QAtom::Sym("stop".into())),
                BoxAtom::Lit(MAtom::Sym(s)) => m.push(QAtom::Sym(s)),
                BoxAtom::Dollar(k) => match args.get(k - 1) {
                    Some(x) => m.push(x.clone()),
                    None => {
                        return Err(cerr(
                            n,
                            &format!(
                            "`${}` beyond the incoming {}-atom message (hvcc stops its run there)",
                            k,
                            args.len()
                        ),
                        ))
                    }
                },
            }
        }
        if m.is_empty() {
            return Err(cerr(n, "an empty message box is not supported"));
        }
        Ok(m)
    }

    /// libpd / pdlang mode's `value` / `v` and its `vcommon` receiver.
    fn send_pd_value(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let nm = n.name.as_str();
        // libpd / pdlang mode `value <name>` / `v <name>` (x_connective.c `value_bang`,
        // `value_float`, `pd_defaultlist`) and the name's generated `vcommon` receiver (`vcommon_float`): one cell per
        // NAME, 0 at creation, held by the name's first-created box.
        // libpd / pdlang mode: a nameless `value` whose name inlet is connected (symvals.rs).
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && super::symvals::is_pd_value_switch(self.p, n)
        {
            return self.pd_value_switch(node, n, inlet, msg, out, depth);
        }
        if self.p.compat.rules().class_model() == ClassModel::Pd
            && (is_pd_value_box(n) || nm == PD_VCOMMON)
        {
            if let Some(why) = pd_value_shape_refusal(self.p, n) {
                return Err(cerr(n, why));
            }
            let name = match n.args.first() {
                Some(Arg::Sym(s)) => s.clone(),
                _ => return Err(cerr(n, PD_VALUE_ARGS_REFUSAL)),
            };
            let c = self.cell(pd_value_cell_node(self.p, &name, node), 0.0);
            if nm == PD_VCOMMON {
                // `vcommon_class` (CLASS_PD) has a float method only: a float or a one-float list sets the value; any
                // other message is Pd's "no method" error post and changes nothing (the post is not modelled).
                return match msg {
                    [QAtom::F(v)] => {
                        self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))
                    }
                    [QAtom::Sym(l), QAtom::F(v)] if l == "list" => {
                        self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))
                    }
                    _ => Ok(()),
                };
            }
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, PD_VALUE_INLET_REFUSAL));
            }
            if matches!(msg.first(), Some(QAtom::Sym(s)) if s == "send") {
                return Err(cerr(n, PD_VALUE_SEND_REFUSAL));
            }
            // Pd's selectors: a list goes through `pd_defaultlist` (no atom = bang, one float = float); a longer list
            // goes to `obj_list`, which hands atoms 2.. to the box's extra inlets (a named box has none) and its first
            // atom to the float method.
            let body: &[QAtom] = match msg {
                [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
                _ => msg,
            };
            return match body {
                [] | [QAtom::Bang] => {
                    let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
                }
                [QAtom::F(v), ..] => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))
                }
                _ => Err(cerr::<Diag>(n, PD_VALUE_SYMBOL_REFUSAL).code(Code::NoMethod)),
            };
        }
        unreachable!("send_pd_value: not a value box")
    }

    /// libpd / pdlang mode: whether `node` is the value cell of a `floatatom`. `desugar_gui` turns the atom box into
    /// an `f` at the same index (the origin of this expansion) and records that index in the `receive` / `send` box it
    /// generates for the box's names. A floatatom with neither name is not told apart from a plain `[f]` here, so a
    /// `set` into it keeps the plain `f`'s refusal (Pd's `float` class has no `set` method).
    fn is_pd_atom_box_var(&self, node: usize) -> bool {
        self.is_pd_gui_var(node, "f", "floatatom")
    }

    /// libpd / pdlang mode: whether `node` is the value cell of a GUI of class `gui` that `desugar_gui` made a `class`
    /// box (told apart by the `receive` / `send` box it generates for the GUI's names, which records the GUI's index).
    fn is_pd_gui_var(&self, node: usize, class: &str, gui: &str) -> bool {
        if self.p.compat.rules().class_model() == ClassModel::Hvcc {
            return false;
        }
        let (o, org) = match self.origin.get(&node) {
            Some((o, on)) if on == class => (*o, o.to_string()),
            _ => return false,
        };
        // `-fhost-gui`: a listed box of that class is told apart by the box table, named or not.
        if super::host::listed_gui_boxes()
            .iter()
            .any(|b| b.node == Some(o) && b.cls == gui)
        {
            return true;
        }
        self.p.nodes.iter().any(|m| {
            m.body.len() == 3
                && m.body[0] == super::GUI_GEN_TAG
                && m.body[1] == gui
                && m.body[2] == org
        })
    }

    /// libpd / pdlang mode: whether `node` is the value cell of an `nbx` (`desugar_gui`'s `float 0`) with a name.
    fn is_pd_nbx_var(&self, node: usize) -> bool {
        self.is_pd_gui_var(node, "float", "nbx")
    }

    /// `-fhost-gui`: whether `node` is the value cell of a listed slider (`desugar_gui`'s `float 0` of an `hsl` /
    /// `vsl`), whose `set` method `slider_set` (src/g_slider.c:513) stores the float as `x_fval` without output.
    fn is_pd_listed_slider_var(&self, node: usize) -> bool {
        let listed = |gui: &str| {
            matches!(self.origin.get(&node), Some((o, on)) if on == "float"
                && super::host::listed_gui_boxes().iter().any(|b| b.node == Some(*o) && b.cls == gui))
        };
        self.p.compat.rules().host_rules() == HostRules::Pd && (listed("hsl") || listed("vsl"))
    }

    /// `my_numbox_set` (src/g_numbox.c:489, its `set` method takes one `A_FLOAT`, :773) on a number box: the value
    /// becomes the float and nothing is output (it is clipped only below compatibility 0.53; Pd 0.56 is 56); atoms after
    /// the float are not read. A `set` with no atom or a symbol first is Pd's "bad arguments for message 'set' to object
    /// 'nbx'" post with the value kept, which pdlang does not print: refused by name.
    fn pd_nbx_set(
        &mut self,
        n: &Node,
        c: u32,
        args: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        match args.first() {
            Some(QAtom::F(v)) => self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone())),
            _ => Err(cerr::<Diag>(n, PD_NBX_SET_REFUSAL).code(Code::BadArgument)),
        }
    }

    /// `gatom_set` (src/g_text.c) on a float atom box: the value becomes the first atom's `atom_getfloat` (0 for a
    /// symbol) and nothing is output; a `set` with no atom does nothing. A later bang or float outputs as before.
    fn pd_atom_box_set(
        &mut self,
        n: &Node,
        c: u32,
        args: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        match args.first() {
            None => Ok(()),
            Some(QAtom::F(v)) => self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone())),
            Some(QAtom::Sym(_)) | Some(QAtom::Id(_)) => {
                self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(0.0)))
            }
            Some(QAtom::Bang) => Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                .id("QUEUE_VALUE_REFUSAL")
                .code(Code::SymbolValue)),
        }
    }

    /// A pd-mode `float` / `int` method ([`pd_value_method`]) on the value object's cell `c`: a post as the queue's
    /// `error` print, a converted symbol stored and output, or the stored value (an `int`'s truncated toward zero, as
    /// `pdint_send`'s `(int64_t)` cast) sent to the name ([`Self::pd_value_send_q`]).
    #[allow(clippy::too_many_arguments)]
    fn pd_value_method_q(
        &mut self,
        n: &Node,
        node: usize,
        c: u32,
        class: &str,
        m: PdValMeth,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match m {
            PdValMeth::Post(words) => self.push(
                out,
                QStmt::Print {
                    label: "error".to_string(),
                    atoms: words.into_iter().map(QAtom::Sym).collect(),
                },
            ),
            PdValMeth::Refuse(why) => Err(cerr(n, &why)),
            PdValMeth::Float(f) => {
                self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(f)))?;
                self.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(f))], out, depth)
            }
            PdValMeth::Send(nm) => {
                let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                if class != "int" {
                    return self.pd_value_send_q(n, &nm, k, out, depth);
                }
                // `pdint_send`'s `(int64_t)` cast as x86-64 computes it (`super::sim::pd_int64_cast`), as the pd
                // modes' `int` template does (`expand::pd_int_tmpl`): k clamped to [-2^63, 2^63] by Pd's
                // compare-and-select max / min (a NaN gives the bound), trunc(c) = floor(c) + (c < 0 && c !=
                // floor(c)) (0, not -0, for c in (-1, 0)), plus (c < 2^63) * 2^64 - 2^64: +0 in range, -2^64 at 2^63.
                const LIM: f32 = 9_223_372_036_854_775_808.0;
                let lo = self.let_(out, QE::Bin(BinOp::PdMax, k, QV::K(-LIM)))?;
                let c = self.let_(out, QE::Bin(BinOp::PdMin, lo, QV::K(LIM)))?;
                let fl = self.let_(out, QE::Floor(c.clone()))?;
                let lt = self.let_(out, QE::Bin(BinOp::Lt, c.clone(), QV::K(0.0)))?;
                let ne = self.let_(out, QE::Bin(BinOp::Neq, c.clone(), fl.clone()))?;
                let up = self.let_(out, QE::Bin(BinOp::Mul, lt, ne))?;
                let t = self.let_(out, QE::Bin(BinOp::Add, fl, up))?;
                let inr = self.let_(out, QE::Bin(BinOp::Lt, c, QV::K(LIM)))?;
                let sc = self.let_(out, QE::Bin(BinOp::Mul, inr, QV::K(2.0 * LIM)))?;
                let off = self.let_(out, QE::Bin(BinOp::Sub, sc, QV::K(2.0 * LIM)))?;
                let v = self.let_(out, QE::Bin(BinOp::Add, t, off))?;
                self.pd_value_send_q(n, &nm, v, out, depth)
            }
        }
    }

    /// `pd_float` of `v` to what the name `nm` is bound to, for a pd-mode `float` / `int` `send`: each receive of
    /// the name ([`Self::send_to_name`], a `--host-send` name's hook too); nothing bound is Pd's `no such object`
    /// post. A name a table or another object than a receive, `send` or `print` may be bound to (a `value`, a
    /// `send~`, ...: any box whose first argument is the name) is refused.
    fn pd_value_send_q(
        &mut self,
        n: &Node,
        nm: &str,
        v: QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let rs = self.bus.get(nm).cloned().unwrap_or_default();
        let bound_else = self.tab_defs.contains_key(nm)
            || self.p.nodes.iter().any(|x| {
                let class = self
                    .origin
                    .get(&x.index)
                    .map_or(x.name.as_str(), |o| o.1.as_str());
                x.kind == NodeKind::Object
                    && !rs.contains(&x.index)
                    && !matches!(class, "s" | "send" | "r" | "receive" | "print")
                    && matches!(x.args.first(), Some(Arg::Sym(s)) if s == nm)
            });
        if bound_else {
            return Err(cerr(
                n,
                &format!(
                    "a `send` from `f` / `float` / `int` to `{}`, a name another object than a receive may be bound \
                     to, is not lowered",
                    nm
                ),
            ));
        }
        if rs.is_empty() && !self.named_send.contains_key(nm) {
            if pd_value_send_unlisted(self.p, nm) {
                return Err(cerr(n, &super::host::pd_value_send_unlowered_refusal(nm)));
            }
            // An unconnected receive box of the name takes the float and does nothing, as in Pd.
            let bound = self.p.nodes.iter().any(|x| {
                let class = self
                    .origin
                    .get(&x.index)
                    .map_or(x.name.as_str(), |o| o.1.as_str());
                x.kind == NodeKind::Object
                    && matches!(class, "r" | "receive")
                    && matches!(x.args.first(), Some(Arg::Sym(s)) if s == nm)
            });
            if bound {
                return Ok(());
            }
            return self.push(out, pd_error_qpost(&format!("{}: no such object", nm)));
        }
        self.send_to_name(n, nm, &[QAtom::F(v)], out, depth)
    }

    /// hvcc's control primitives: `__var` and the number classes, `__switchcase`, `__slice`, `__cast_b` / bang,
    /// `__unused_inlet`, `__if`, `__delay`, `system`, `__floor` / `__ceil`, `__pack`, `__random`.
    #[allow(clippy::too_many_arguments)]
    fn send_hv_prim(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
        first_f: Option<QV>,
    ) -> Result<(), Diag> {
        let nm = n.name.as_str();
        let num = |i: usize| n.args.get(i).and_then(|a| a.as_num()).unwrap_or(0.0);
        if nm == HV_VAR || float_obj_value(n).is_some() {
            if inlet > InletIdx::new(1) {
                return Err(cerr::<Diag>(n, &format!("`__var` has no inlet {}", inlet))
                    .code(Code::HvccPort));
            }
            // A number class's extra args are dropped, as pd2hv does.
            let init = if nm == HV_VAR {
                c_float_literal(num(0))
            } else {
                float_obj_value(n).expect("number")
            };
            let c = self.cell(node, init);
            if inlet == InletIdx::new(0)
                && matches!(&msg[0], QAtom::Sym(s) if s == "set")
                && self.is_pd_atom_box_var(node)
            {
                return self.pd_atom_box_set(n, c, &msg[1..], out);
            }
            if inlet == InletIdx::new(0)
                && matches!(&msg[0], QAtom::Sym(s) if s == "set")
                && self.is_pd_nbx_var(node)
            {
                return self.pd_nbx_set(n, c, &msg[1..], out);
            }
            // `slider_set` takes one float as `my_numbox_set` does (a `set` with none is refused by the same text);
            // its replacing a bad float (NaN, inf, denormal) by 0 is not modelled, as the slider's float method's is
            // not.
            if inlet == InletIdx::new(0)
                && matches!(&msg[0], QAtom::Sym(s) if s == "set")
                && self.is_pd_listed_slider_var(node)
            {
                return self.pd_nbx_set(n, c, &msg[1..], out);
            }
            // Pd: the empty list (a bare `[list(` box) into a value object's left inlet is a bang
            // (`pd_defaultlist`, src/m_class.c, for `f` / `int` / `tgl`; `gatom_list` / `my_numbox_list` for the
            // atom and number boxes).
            let bang = [QAtom::Bang];
            let msg = if self.p.compat.rules().class_model() == ClassModel::Pd
                && inlet == InletIdx::new(0)
                && is_pd_empty_list(msg)
            {
                &bang[..]
            } else {
                msg
            };
            // Pd's `float` / `int` right inlet is a float inlet (`floatinlet_new`): a float or a one-float list is
            // stored; a bang, the empty list or a list of other atoms is its `inlet_wrong` post alone
            // (`pd_pack_cold_q`), and so is a symbol or another selector (`pd_value_nomethod`, below).
            if self.p.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
                && inlet == InletIdx::new(1)
                && self
                    .origin
                    .get(&node)
                    .and_then(|(_, o)| pd_value_class(o))
                    .is_some()
            {
                if let Some(
                    inp @ (PdTypedInQ::Bang
                    | PdTypedInQ::Float(_)
                    | PdTypedInQ::List(_)
                    | PdTypedInQ::BadFloat),
                ) = pd_typed_in_q(msg)
                {
                    return self.pd_pack_cold_q(c, &inp, out);
                }
            }
            // Pd's `float` / `int` methods beside bang and float: `send` and `float`'s `symbol` (`pd_value_method`);
            // a selector the class or its right inlet has no method for is Pd's post alone (`pd_value_nomethod`),
            // but in the left inlet of a cell that may be a value GUI's (`pd_value_maybe_gui`). An unnamed vanilla
            // GUI's cell takes the GUI class's methods instead (`pd_gui_cell_nomethod`): its post, or the refusal.
            if self.p.compat.rules().message_rules() == MessageRules::Pd {
                let class = self.origin.get(&node).and_then(|(_, o)| pd_value_class(o));
                if let (Some(class), [QAtom::Sym(sel), rest @ ..]) = (class, msg) {
                    let arg = match rest.first() {
                        None => PdValArg::Missing,
                        Some(QAtom::Sym(s)) => PdValArg::Sym(s),
                        Some(QAtom::Bang) => PdValArg::Sym("bang"),
                        Some(QAtom::Id(_)) => PdValArg::RtSym,
                        Some(QAtom::F(_)) => PdValArg::Num,
                    };
                    let gui = (inlet == InletIdx::new(0))
                        .then(|| pd_gui_cell_nomethod(self.p, &self.origin, node, init, sel))
                        .flatten();
                    match gui {
                        Some(Some(m)) => {
                            return self.pd_value_method_q(n, node, c, class, m, out, depth);
                        }
                        Some(None) => {
                            return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                                .id("QUEUE_VALUE_REFUSAL")
                                .code(Code::SymbolValue))
                        }
                        None => {}
                    }
                    if inlet == InletIdx::new(0) {
                        if let Some(m) = pd_value_method(class, sel, arg) {
                            return self.pd_value_method_q(n, node, c, class, m, out, depth);
                        }
                    }
                    if let Some(words) = pd_value_nomethod(class, inlet, sel) {
                        if inlet == InletIdx::new(1)
                            || !pd_value_maybe_gui(self.p, &self.origin, node, init)
                        {
                            return self.pd_value_method_q(
                                n,
                                node,
                                c,
                                class,
                                PdValMeth::Post(words),
                                out,
                                depth,
                            );
                        }
                    }
                }
            }
            match (&msg[0], inlet.index()) {
                (QAtom::Sym(_), _) => {
                    return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue))
                }
                (QAtom::Bang, 0) => {
                    let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                    return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
                }
                (QAtom::F(v), 0) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
                    // hvcc's `cVar_onMessage` sends the whole message on; Pd's `f` / `float` reads a list's first
                    // atom and outputs that float alone (`pd_defaultlist`, `obj_list`), as do the value GUIs
                    // `desugar_gui` makes a `float` cell of (`hslider_list`, `my_numbox_list`, `gatom_list`, ...).
                    // Another `__var` (a `tgl`'s) keeps hvcc's.
                    if self.p.compat.rules().message_rules() == MessageRules::Pd
                        && msg.len() > 1
                        && matches!(self.origin.get(&node), Some((_, c)) if c == "f" || c == "float")
                    {
                        return self.emit(
                            node,
                            OutletIdx::new(0),
                            &[QAtom::F(v.clone())],
                            out,
                            depth,
                        );
                    }
                    return self.emit(node, OutletIdx::new(0), msg, out, depth);
                }
                (QAtom::F(v), 1) => {
                    return self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))
                }
                _ => return Ok(()),
            }
        }
        if nm.starts_with(HV_SWITCH) {
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, "`__switchcase` has one inlet"));
            }
            return self.switchcase(n, msg, out, depth);
        }
        if nm == HV_SLICE {
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, "only inlet 0 of `__slice` is supported"));
            }
            if self.p.compat.rules().class_model() == ClassModel::Pd && self.is_pd_unpack_part(n) {
                // `unpack_list` / `unpack_anything` (src/x_connective.c): the list's atoms without a `list` /
                // `symbol` / `float` selector, another selector as atom 0; outlet `i` sends atom `i` alone. A bang
                // is the empty list (Pd's `unpack` has only a list method): nothing is output, where hvcc's
                // `__slice` passes the bang on. An atom whose type is not its slot's posts `unpack: type
                // mismatch` and sends nothing from that slot (the slices run right to left, as `unpack_list`
                // walks the slots).
                let (atoms, _) = pd_msg_atoms(msg);
                let i = num(0) as usize;
                return match atoms.get(i) {
                    Some(a) if !pd_unpack_slot_takes(n.args.get(2), a) => self.push(
                        out,
                        QStmt::Print {
                            label: "error".to_string(),
                            atoms: ["unpack:", "type", "mismatch"]
                                .iter()
                                .map(|s| QAtom::Sym(s.to_string()))
                                .collect(),
                        },
                    ),
                    Some(a) => self.emit(node, OutletIdx::new(0), &pd_unpack_out(a), out, depth),
                    None => Ok(()),
                };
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
                return self.emit(node, OutletIdx::new(0), &part, out, depth);
            }
            return self.emit(node, OutletIdx::new(1), &[QAtom::Bang], out, depth);
        }
        if nm == HV_CAST_B || is_bang_obj(n) {
            if inlet != InletIdx::new(0) {
                return Err(cerr(n, "`__cast_b` has one inlet"));
            }
            return self.emit(node, OutletIdx::new(0), &[QAtom::Bang], out, depth);
        }
        if nm == HV_UNUSED_INLET {
            // A one-case symbol `route` whose right inlet is connected is `PD_ROUTE1` here (queue_libs.rs), so a
            // message reaching hvcc's sink inside one would be dropped where Pd replaces the case: refused.
            if self.p.compat.rules().message_rules() == MessageRules::Pd
                && super::prims::is_sym_route1(self.p, &self.origin, node)
            {
                return Err(cerr(n, super::prims::PD_ROUTE_SYM1_IN1_REFUSAL));
            }
            return Ok(());
        }
        if nm == HV_IF {
            let c = self.cell(node, if num(0) != 0.0 { 1.0 } else { 0.0 });
            return match inlet.index() {
                0 => {
                    let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                    // A test with one outcome for every value the cell can hold here takes its branch alone
                    // ([`qrange`]).
                    let r = self.rng_v(out, &k);
                    match r.nonzero() {
                        Some(true) if r.varies() => {
                            return self.emit(node, OutletIdx::new(1), msg, out, depth)
                        }
                        _ => {}
                    }
                    let a = self.arm(out, |s, a| s.emit(node, OutletIdx::new(1), msg, a, depth))?;
                    let b = self.arm(out, |s, b| s.emit(node, OutletIdx::new(0), msg, b, depth))?;
                    self.push(out, QStmt::If(QCond::NonZero(k), a, b))
                }
                1 => {
                    if let Some(v) = first_f {
                        let nz = self.bin(n, out, BinOp::Neq, v, QV::K(0.0))?;
                        self.push(out, QStmt::Store(CellId::from_untyped(c), nz))?;
                    }
                    Ok(())
                }
                _ => {
                    Err(cerr::<Diag>(n, &format!("`__if` has no inlet {}", inlet))
                        .code(Code::HvccPort))
                }
            };
        }
        if nm == "@hv __delay" {
            return self.delay(n, inlet, msg, out);
        }
        if nm == "@hv system" {
            match &msg[0] {
                QAtom::Sym(s) if s == "samplerate" => {
                    let v = self.let_(out, QE::Sr)?;
                    return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
                }
                QAtom::Sym(s) if s == "currentTime" => {
                    let v = self.let_(out, QE::Now)?;
                    return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
                }
                QAtom::Sym(s)
                    if matches!(
                        s.as_str(),
                        "numInputChannels" | "numOutputChannels" | "table"
                    ) =>
                {
                    return Err(cerr::<Diag>(n, QUEUE_OBJ_REFUSAL)
                        .id("QUEUE_OBJ_REFUSAL")
                        .code(Code::QueueClass));
                }
                _ => return Ok(()), // cSystem_onMessage: `else return;`
            }
        }
        // libs/pd/int.pd's `__floor` / `__ceil` (HvControlUnop.c:42-43) on a run-time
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
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(r)], out, depth);
        }
        // `__pack` (cPack_onMessage, HvControlPack.c:39-67) with run-time floats: one
        // state cell per element (init = the creation values); inlet 0 stores elements
        // min(N, len)-1 .. 0 that are floats (a bang is skipped) and sends every element; inlet j > 0
        // stores a float at j. A symbol (hvcc stores a hash) is refused.
        if nm == HV_PACK {
            let width = n.args.len();
            if inlet >= InletIdx::new(width) {
                return Err(
                    cerr::<Diag>(n, &format!("`pack` has no inlet {}", inlet)).code(Code::HvccPort)
                );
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
            if inlet == InletIdx::new(0) {
                for i in (0..width.min(msg.len())).rev() {
                    match &msg[i] {
                        QAtom::F(v) => {
                            self.push(out, QStmt::Store(CellId::from_untyped(cells[i]), v.clone()))?
                        }
                        QAtom::Sym(_) | QAtom::Id(_) => {
                            return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                                .id("QUEUE_VALUE_REFUSAL")
                                .code(Code::SymbolValue))
                        }
                        QAtom::Bang => {}
                    }
                }
                let mut m = Vec::with_capacity(width);
                for c in &cells {
                    let v = self.let_(out, QE::Load(CellId::from_untyped(*c)))?;
                    m.push(QAtom::F(v));
                }
                return self.emit(node, OutletIdx::new(0), &m, out, depth);
            }
            return match &msg[0] {
                QAtom::F(v) => self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(cells[inlet.index()]), v.clone()),
                ),
                QAtom::Sym(_) | QAtom::Id(_) => Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                    .id("QUEUE_VALUE_REFUSAL")
                    .code(Code::SymbolValue)),
                QAtom::Bang => Ok(()),
            };
        }
        // `__random` (cRandom_onMessage) with its box's seeded state (supplied or
        // default, `random_seed_map`) in a cell (as bits). A `__random` with no user box behind it has no seed
        // and is refused (QUEUE_OBJ_REFUSAL).
        if nm == HV_RANDOM {
            let org = self.origin.get(&node).map(|o| o.0).unwrap_or(node);
            let init = match self.rand_init.get(&org) {
                Some(s) => *s,
                None => {
                    return Err(cerr::<Diag>(n, QUEUE_OBJ_REFUSAL)
                        .id("QUEUE_OBJ_REFUSAL")
                        .code(Code::QueueClass))
                }
            };
            let c = match self.cell_of.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cell(node, f32::from_bits(init));
                    self.rand_cells.push(c);
                    c
                }
            };
            return match inlet.index() {
                0 => {
                    let v = self.let_(out, QE::Rand(CellId::from_untyped(c)))?;
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
                }
                1 => match &msg[0] {
                    QAtom::F(QV::K(f)) => {
                        let s = random_seed_of(*f).ok_or_else(|| {
                            cerr::<Diag>(n, RANDOM_SEED_RANGE_REFUSAL)
                                .id("RANDOM_SEED_RANGE_REFUSAL")
                                .code(Code::HvccUndefined)
                        })?;
                        self.push(
                            out,
                            QStmt::SetBits {
                                cell: CellId::from_untyped(c),
                                bits: s,
                            },
                        )
                    }
                    QAtom::F(QV::L(_)) => Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue)),
                    _ => Ok(()), // msg_isFloat false: ignored
                },
                _ => Err(
                    cerr::<Diag>(n, &format!("`__random` has no inlet {}", inlet))
                        .code(Code::HvccPort),
                ),
            };
        }
        unreachable!("send_hv_prim: not an hvcc control primitive")
    }

    /// Pd's `list append` / `prepend` / `split` / `trim` / `length` in the pd modes (a `__list` of that type), after
    /// x_list.c at f009fd8d. The left inlet's message has a shape known at compile time (its float atoms may be
    /// run-time values), so every output's shape is too:
    /// - `append` (`list_append_list` / `_anything`, :210-255): message ++ stored; `prepend` (`list_prepend_list`,
    ///   :288-309): stored ++ message.
    /// - `split` (`list_split_list` / `_anything`, :637-659): `n = (int) x_f`, at least 0; a list of at least `n`
    ///   atoms leaves its tail by outlet 1, then its head by outlet 0; a shorter one leaves whole by outlet 2.
    /// - `trim` (`list_trim_list` / `_anything`, :688-700): a list whose first atom is a symbol leaves as a message
    ///   of that selector; any other list or message leaves unchanged.
    /// - `length` (`list_length_list` / `_anything`, :729-739): the atom count, the selector of a message counted.
    ///
    /// A message's atoms are a list's (`list` stripped, a bang empty, `symbol s` the list `s`) or, for any other
    /// selector, the selector and its arguments (the `_anything` methods). The stored list (`append` / `prepend`:
    /// the creation atoms; `split`: the split point) is kept one of two ways ([`LStore`], fixed at the node's first
    /// message, [`Self::pd_list_entry`]):
    /// - a compile-time value when every message into the right inlet is a constant sent by a message box that only
    ///   a `loadbang` feeds ([`Self::lprep_init_fed`]): the creation atoms, replaced by each such message as the init
    ///   target is generated (it runs once, in generation order, before any other target, so a dispatch sees the
    ///   list generated last; a replacement after a dispatch read the list moves [`Self::lprep_epoch`]);
    /// - otherwise in queue cells: the list keeps its creation atoms' shape (their count, a cell per float, each
    ///   symbol as it is), a right-inlet message of that shape (a float, constant or run-time, where the creation
    ///   atom is a float; the same symbol where it is a symbol) stores its floats in the cells, and a left-inlet
    ///   dispatch loads them. A message of another shape is refused ([`super::host::queue_list_right_refusal_at`]):
    ///   the list's length or a symbol in it would be known only at run time.
    ///
    /// `trim` and `length` have no right inlet in Pd.
    fn pd_list_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let ty = match n.args.first() {
            Some(Arg::Sym(t)) => t.clone(),
            _ => unreachable!("pd_list_q: a typed `__list`"),
        };
        if ty != "prepend" && ty != "append" {
            return self.pd_list_shape_q(node, n, &ty, inlet, msg, out, depth);
        }
        match inlet.index() {
            0 => {
                let l = self.pd_list_entry(node, n, &ty);
                self.lprep_used.insert(node);
                // `alist_toatoms`: the stored atoms as they are when the message arrives, before anything is sent
                let stored = match l.store {
                    LStore::Static(v) => v,
                    LStore::Cells(slots) => {
                        let mut v = Vec::new();
                        for s in slots {
                            v.push(match s {
                                LSlot::Cell(c) => {
                                    QAtom::F(self.let_(out, QE::Load(CellId::from_untyped(c)))?)
                                }
                                LSlot::K(a) => a,
                            });
                        }
                        v
                    }
                };
                let m = q_list_trim(msg);
                let res = if ty == "append" {
                    q_list_combine(&m, &stored)
                } else {
                    q_list_combine(&stored, &m)
                };
                self.emit(node, OutletIdx::new(0), &q_list_untrim(&res), out, depth)
            }
            1 => self.pd_list_set_q(node, n, &ty, msg, out),
            _ => {
                Err(cerr::<Diag>(n, &format!("`__list` has no inlet {}", inlet))
                    .code(Code::HvccPort))
            }
        }
    }

    /// libpd / pdlang mode's `list store` (src/x_list.c `list_store_*`) on the run-time queue, for a store whose right
    /// inlet only message boxes of constant atoms feed ([`Self::pd_list_store_lists`]): the stored list is the
    /// creation atoms or the list one of those boxes sent last, and a cell holds which (0: the creation atoms, k: the
    /// k-th box's), read where the stored list is used, one branch per list. The left inlet takes Pd's list method (a
    /// bang, a float, a `symbol`, a list: the message's atoms, then the stored ones, out of outlet 0) and `send NAME`
    /// (`list_store_send`: `pd_list` of the stored list to what NAME is bound to, at once, as a `send` object's
    /// message reaches it) and `get` with one or two constant floats (the slice of each stored list known at compile
    /// time, [`pd_list_store_get_range`]). Every other method, a `send` to a name nothing is bound to (Pd's `no such
    /// object` post) and any other message into the right inlet are refused with [`PD_LSTORE_QUEUE_REFUSAL`].
    fn pd_list_store_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let refuse = |what: &str| Err(cerr(n, &format!("{}: {}", PD_LSTORE_QUEUE_REFUSAL, what)));
        let lists = self.pd_list_store_lists(node, n)?;
        let c = self.cell(node, 0.0);
        if inlet == InletIdx::new(1) {
            let (atoms, _) = pd_msg_atoms(msg);
            return match lists.iter().position(|l| *l == atoms) {
                Some(_) if lists.len() == 1 => Ok(()),
                Some(k) => self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(k as f32))),
                None => refuse(
                    "a message into the right inlet that is not one of its boxes' constant lists",
                ),
            };
        }
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`__list` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        let mut get: Option<(i64, i64)> = None;
        let name = match msg {
            [QAtom::Sym(s), rest @ ..]
                if !matches!(s.as_str(), "list" | "symbol" | "float" | "bang") =>
            {
                match (s.as_str(), rest.first()) {
                    ("send", Some(QAtom::Sym(nm))) => Some(nm.clone()),
                    ("send", _) => return refuse("a `send` whose name is not a constant symbol"),
                    ("get", _) => {
                        // `list_store_get`'s A_FLOAT, A_DEFFLOAT, each truncated to an int.
                        let k = |a: &QAtom| match a {
                            QAtom::F(QV::K(v)) => Some(*v as i64),
                            _ => None,
                        };
                        get = match rest {
                            [a] => k(a).map(|o| (o, 0)),
                            [a, b] => k(a).zip(k(b)),
                            _ => None,
                        };
                        if get.is_none() {
                            return refuse("a `get` other than one or two constant floats");
                        }
                        None
                    }
                    (sel, _) => return refuse(&format!("the `{}` method", sel)),
                }
            }
            _ => None,
        };
        if let Some(nm) = &name {
            if !self.bus.contains_key(nm) && !self.tab_defs.contains_key(nm) {
                return refuse(&format!(
                    "a `send` to `{}`, a name no receive or table is bound to (Pd posts \"{}: no such object\")",
                    nm, nm
                ));
            }
        }
        let head = if name.is_none() && get.is_none() {
            q_list_trim(msg)
        } else {
            Vec::new()
        };
        // The stored list `k` out: the list method's message atoms then the stored ones, the stored list to NAME, or
        // `get`'s slice of it (a bang out of outlet 1 for a range outside it).
        let deliver = |s: &mut Self, k: usize, o: &mut Vec<QStmt>| -> Result<(), Diag> {
            if let Some((onset, count)) = get {
                return match pd_list_store_get_range(lists[k].len(), onset, count) {
                    Some(r) => s.emit(
                        node,
                        OutletIdx::new(0),
                        &q_list_untrim(&lists[k][r]),
                        o,
                        depth,
                    ),
                    None => s.emit(node, OutletIdx::new(1), &[QAtom::Bang], o, depth),
                };
            }
            let stored = if lists[k].is_empty() {
                vec![QAtom::Bang]
            } else {
                lists[k].clone()
            };
            match &name {
                None => {
                    let res = q_list_untrim(&q_list_combine(&head, &stored));
                    s.emit(node, OutletIdx::new(0), &res, o, depth)
                }
                Some(nm) => s.send_to_name(n, nm, &q_list_untrim(&stored), o, depth),
            }
        };
        if lists.len() == 1 {
            return deliver(self, 0, out);
        }
        let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
        // `if k == 0 {..} else if k == 1 {..} ... else {last}`, built from the last list back.
        let last = lists.len() - 1;
        let mut tail = self.arm(out, |s, a| deliver(s, last, a))?;
        for i in (0..last).rev() {
            let a = self.arm(out, |s, a| deliver(s, i, a))?;
            let cond = QCond::BitsEq(k.clone(), (i as f32).to_bits());
            tail = vec![QStmt::If(cond, a, tail)];
        }
        for st in tail {
            self.push(out, st)?;
        }
        Ok(())
    }

    /// The lists the pd-mode `list store` `node` can hold ([`Self::pd_list_store_q`]): its creation atoms, then, per
    /// message box that sends into its right inlet, the atoms Pd's `alist_list` / `alist_anything` store from that
    /// box's message (a float, a `symbol`, a list led by `list`, a bang the empty list, any other selector with its
    /// arguments). A box holding a `$` argument, a `,` or a `;`, and any other sender into the right inlet, is
    /// refused: the stored list would be known only at run time.
    fn pd_list_store_lists(&self, node: usize, n: &Node) -> Result<Vec<Vec<QAtom>>, Diag> {
        let to_q = |a: MAtom| match a {
            MAtom::F(v) => QAtom::F(QV::K(v)),
            MAtom::Bang => QAtom::Bang,
            MAtom::Stop => QAtom::Sym("stop".to_string()),
            MAtom::Sym(s) => QAtom::Sym(s),
        };
        let initial = super::prims::list_initial(&n.args);
        let first: Vec<QAtom> = if initial == [MAtom::Bang] {
            Vec::new()
        } else {
            initial.into_iter().map(to_q).collect()
        };
        let mut lists = vec![first];
        let mut from = self.senders_of(node, Some(InletIdx::new(1)));
        from.sort_unstable();
        from.dedup();
        for f in from {
            let b = self.node(f)?;
            let constant = b.kind == NodeKind::Placeholder
                && b.name == "msg"
                && !b.body.is_empty()
                && b.body
                    .iter()
                    .all(|t| !t.contains('$') && t != "\\," && t != "\\;");
            if !constant {
                return Err(cerr::<Diag>(
                    n,
                    &format!(
                        "{}: its right inlet takes a message other than a message box's constant atoms (node {})",
                        PD_LSTORE_QUEUE_REFUSAL, f
                    ),
                ).code(Code::NoMethod));
            }
            let toks: Vec<QAtom> = b
                .body
                .iter()
                .map(
                    |t| match pdlang_front::pdlex::atom_float(self.p.compat, t) {
                        Some(v) => QAtom::F(QV::K(v as f32)),
                        None => QAtom::Sym(t.clone()),
                    },
                )
                .collect();
            let (atoms, _) = pd_msg_atoms(&toks);
            if !lists.contains(&atoms) {
                lists.push(atoms);
            }
        }
        Ok(lists)
    }

    /// The stored list of the `list <ty>` `node` ([`Self::pd_list_q`]), made at its first message: from the creation
    /// atoms (`split`: the first one as its point, 0 for none or a symbol, `list_split_new`), in cells
    /// ([`LStore::Cells`]) when a message other than a constant the init target sends may reach its right inlet.
    fn pd_list_entry(&mut self, node: usize, n: &Node, ty: &str) -> LPrep {
        if let Some(l) = self.lprep.get(&node) {
            return l.clone();
        }
        let initial = super::prims::list_initial(&n.args);
        let atoms: Vec<QAtom> = if ty == "split" {
            match initial.first() {
                Some(MAtom::F(f)) => vec![QAtom::F(QV::K(*f))],
                _ => vec![QAtom::F(QV::K(0.0))],
            }
        } else {
            initial
                .into_iter()
                .map(|a| match a {
                    MAtom::F(v) => QAtom::F(QV::K(v)),
                    MAtom::Bang => QAtom::Bang,
                    MAtom::Stop => QAtom::Sym("stop".to_string()),
                    MAtom::Sym(s) => QAtom::Sym(s),
                })
                .collect()
        };
        let runtime =
            !self.senders_of(node, Some(InletIdx::new(1))).is_empty() && !self.lprep_init_fed(node);
        let store = if runtime {
            // `list_initial`'s lone bang is the empty list (no creation atom): no slot
            let atoms = if atoms == [QAtom::Bang] {
                Vec::new()
            } else {
                atoms
            };
            LStore::Cells(
                atoms
                    .into_iter()
                    .map(|a| match a {
                        QAtom::F(QV::K(v)) => {
                            let c = self.cells.len() as u32;
                            self.cells.push(v);
                            LSlot::Cell(c)
                        }
                        a => LSlot::K(a),
                    })
                    .collect(),
            )
        } else {
            LStore::Static(atoms)
        };
        let l = LPrep { store, later: 0 };
        self.lprep.insert(node, l.clone());
        l
    }

    /// How often the init target replaced a static stored list after a left-inlet dispatch read it, over every list
    /// so far: part of pass 1's memo key, and a loop attempt that moves it is not rolled back.
    pub(super) fn lprep_epoch(&self) -> u32 {
        self.lprep.values().map(|l| l.later).sum()
    }

    /// A message into the right inlet of the `list <ty>` `node` ([`Self::pd_list_q`]): `append` / `prepend`'s
    /// `alist_list` / `alist_anything` (the message's atoms, [`pd_msg_atoms`]), `split`'s float inlet (one float).
    fn pd_list_set_q(
        &mut self,
        node: usize,
        n: &Node,
        ty: &str,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let l = self.pd_list_entry(node, n, ty);
        let refuse = |detail: &str| {
            Err(
                cerr::<Diag>(n, &super::host::queue_list_right_refusal_at(ty, detail))
                    .code(Code::ClassNotLowered),
            )
        };
        let slots = match l.store {
            LStore::Static(old) => {
                let constant = msg
                    .iter()
                    .all(|a| matches!(a, QAtom::Bang | QAtom::Sym(_) | QAtom::F(QV::K(_))));
                if !self.init_gen || !constant || !self.lprep_init_fed(node) {
                    return Err(cerr::<Diag>(n, &super::host::queue_list_right_refusal(ty))
                        .code(Code::ClassNotLowered));
                }
                let new = if ty == "split" {
                    match pd_list_floats(msg).as_deref() {
                        Some([QV::K(f)]) => vec![QAtom::F(QV::K(*f))],
                        _ => {
                            return Err(cerr::<Diag>(n, &super::host::queue_list_right_refusal(ty))
                                .code(Code::ClassNotLowered))
                        }
                    }
                } else {
                    q_list_trim(msg)
                };
                let later = l.later + u32::from(new != old && self.lprep_used.contains(&node));
                self.lprep.insert(
                    node,
                    LPrep {
                        store: LStore::Static(new),
                        later,
                    },
                );
                return Ok(());
            }
            LStore::Cells(slots) => slots,
        };
        let atoms = if ty == "split" {
            match pd_list_floats(msg) {
                Some(v) if v.len() == 1 => vec![QAtom::F(v[0].clone())],
                _ => return refuse("a split point other than one float"),
            }
        } else {
            pd_msg_atoms(msg).0
        };
        if atoms.len() != slots.len() {
            return refuse(&format!(
                "a message of {} atom{} into a stored list of {}: its length would be known only at run time",
                atoms.len(),
                if atoms.len() == 1 { "" } else { "s" },
                slots.len()
            ));
        }
        let what = |a: &QAtom| match a {
            QAtom::F(_) => "a float".to_string(),
            QAtom::Sym(s) => format!("the symbol `{}`", s),
            QAtom::Id(_) => "a run-time symbol".to_string(),
            QAtom::Bang => "a bang".to_string(),
        };
        let mut stores = Vec::new();
        for (i, (a, s)) in atoms.iter().zip(&slots).enumerate() {
            match (s, a) {
                (LSlot::Cell(c), QAtom::F(v)) => stores.push((*c, v.clone())),
                (LSlot::K(k), a) if a == k => {}
                (s, a) => {
                    let held = match s {
                        LSlot::Cell(_) => "a float".to_string(),
                        LSlot::K(k) => what(k),
                    };
                    return refuse(&format!(
                        "atom {} of the message is {} where the stored list holds {}",
                        i + 1,
                        what(a),
                        held
                    ));
                }
            }
        }
        for (c, v) in stores {
            self.push(out, QStmt::Store(CellId::from_untyped(c), v))?;
        }
        Ok(())
    }

    /// `list split`, `list trim` and `list length` on the queue ([`Self::pd_list_q`]).
    #[allow(clippy::too_many_arguments)]
    fn pd_list_shape_q(
        &mut self,
        node: usize,
        n: &Node,
        ty: &str,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // Pd's `outlet_list` of `atoms` as the queue carries it: an empty list is a bang, a list whose first atom is
        // a symbol carries `list` (or `symbol`, alone) in front, a lone float is a float.
        let list_out = |atoms: &[QAtom]| {
            if atoms.is_empty() {
                vec![QAtom::Bang]
            } else {
                q_list_untrim(atoms)
            }
        };
        let (atoms, anything) = pd_msg_atoms(msg);
        match (ty, inlet.index()) {
            ("split", 0) => {
                let l = self.pd_list_entry(node, n, ty);
                self.lprep_used.insert(node);
                let c = match l.store {
                    LStore::Static(v) => {
                        let k = match v.first() {
                            Some(QAtom::F(QV::K(f))) => (*f as i64).max(0) as usize,
                            _ => 0,
                        };
                        return if atoms.len() >= k {
                            self.emit(node, OutletIdx::new(1), &list_out(&atoms[k..]), out, depth)?;
                            self.emit(node, OutletIdx::new(0), &list_out(&atoms[..k]), out, depth)
                        } else {
                            self.emit(node, OutletIdx::new(2), &list_out(&atoms), out, depth)
                        };
                    }
                    LStore::Cells(s) => match s.first() {
                        Some(LSlot::Cell(c)) => *c,
                        _ => unreachable!("pd_list_entry: a split point is one float cell"),
                    },
                };
                // A run-time point: `int n = x->x_f` (`cvttss2si`), at least 0, as `QE::PdIdx` truncates and
                // clamps it; with `len` atoms, `n` in `0 ..= len` splits there and anything above (the index
                // `len + 1`) sends the whole list out of outlet 2. One branch per case, exactly one taken.
                let len = atoms.len() as u32;
                let f = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let k = self.let_(out, QE::PdIdx(len + 2, f))?;
                for i in 0..=len as usize + 1 {
                    let mut b = Vec::new();
                    if i <= atoms.len() {
                        self.emit(
                            node,
                            OutletIdx::new(1),
                            &list_out(&atoms[i..]),
                            &mut b,
                            depth,
                        )?;
                        self.emit(
                            node,
                            OutletIdx::new(0),
                            &list_out(&atoms[..i]),
                            &mut b,
                            depth,
                        )?;
                    } else {
                        self.emit(node, OutletIdx::new(2), &list_out(&atoms), &mut b, depth)?;
                    }
                    let cond = QCond::BitsEq(k.clone(), (i as f32).to_bits());
                    self.push(out, QStmt::If(cond, b, Vec::new()))?;
                }
                Ok(())
            }
            // `floatinlet_new`: only a float sets the split point (Pd's float inlet posts an error on any other).
            ("split", 1) => self.pd_list_set_q(node, n, ty, msg, out),
            ("trim", 0) => match atoms.first() {
                Some(QAtom::Sym(_)) if !anything => {
                    let m = pd_float_sel_q(n, atoms)?;
                    self.emit(node, OutletIdx::new(0), &m, out, depth)
                }
                _ if anything => self.emit(node, OutletIdx::new(0), msg, out, depth),
                _ => self.emit(node, OutletIdx::new(0), &list_out(&atoms), out, depth),
            },
            ("length", 0) => self.emit(
                node,
                OutletIdx::new(0),
                &[QAtom::F(QV::K(atoms.len() as f32))],
                out,
                depth,
            ),
            _ => Err(
                cerr::<Diag>(n, &format!("`list {}` has no inlet {}", ty, inlet))
                    .code(Code::HvccPort),
            ),
        }
    }

    /// Is every wire into inlet 1 of `node` from a message box that only `loadbang`s (through `trigger`s, which keep no
    /// state and branch on nothing) feed, so its message is sent once, by the init target's own straight-line code?
    fn lprep_init_fed(&self, node: usize) -> bool {
        let mut any = false;
        for src in self.senders_of(node, Some(InletIdx::new(1))) {
            any = true;
            let Ok(s) = self.node(src) else { return false };
            if s.kind != NodeKind::Placeholder || s.name != "msg" || !self.init_only(src, 0) {
                return false;
            }
        }
        any
    }

    /// The nodes with a wire into `node` (into inlet `inlet`, or any): one entry per sending outlet, in (node, outlet)
    /// order.
    fn senders_of(&self, node: usize, inlet: Option<InletIdx>) -> Vec<usize> {
        let mut from: Vec<(usize, OutletIdx)> = self.outlets_into(node, inlet).collect();
        from.sort_unstable();
        from.dedup();
        from.into_iter().map(|(s, _)| s).collect()
    }

    /// The (sender, outlet) of each wire into `node` (into inlet `inlet`, or any), in edge order; an outlet wired
    /// twice comes twice.
    fn outlets_into(
        &self,
        node: usize,
        inlet: Option<InletIdx>,
    ) -> impl Iterator<Item = (usize, OutletIdx)> + '_ {
        self.wires_in
            .get(&node)
            .into_iter()
            .flatten()
            .filter(move |(_, _, i)| inlet.is_none_or(|x| x == (*i)))
            .map(|(s, o, _)| (*s, *o))
    }

    /// Does `node` have senders, all of them `loadbang`s or `trigger`s that are themselves [`Self::init_only`]?
    fn init_only(&self, node: usize, depth: usize) -> bool {
        let from = self.senders_of(node, None);
        depth < 16
            && !from.is_empty()
            && from.iter().all(|f| match self.node(*f) {
                Ok(l) if l.kind == NodeKind::Object && l.name == "loadbang" => true,
                Ok(l)
                    if l.kind == NodeKind::Object && matches!(l.name.as_str(), "t" | "trigger") =>
                {
                    self.init_only(*f, depth + 1)
                }
                _ => false,
            })
    }

    /// Pd's stateful control objects lowered to queue primitives: `timer`, control `line`, `random`.
    fn send_pd_prim(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let nm = n.name.as_str();
        // Pd's `random` (`pdrandom.rs`) on the queue: two cells, `x_state` (u32 bits,
        // one of `rand_cells`) and `x_f` (f32) right after it; its state starts at the box's `random_seed_map` entry.
        // A constant `seed` is a `SetBits` of Pd's converted state, a run-time one a `PdSeed` (the conversion at run
        // time); a run-time range is stored.
        // Pd's `timer` (`pdmetro.rs`) on the queue: inlet 0 (any message; Pd's only
        // method there is bang) is `timer_bang`, inlet 1 `timer_bang2`; the start is an f64 in two cells (0 =
        // `timer_new`'s logical time 0).
        if nm == PD_TIMER {
            let c = match self.cell_of.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cell(node, 0.0);
                    self.cells.push(0.0);
                    self.pdtimer_cells.push(c);
                    // `@hv __pd_timer unit` (queue_libs): the creation time unit, written when it is not 1.0.
                    if let Some(u) = n.args.first().and_then(|a| a.as_num()) {
                        self.pdtimer_units.push((c, c_float_literal(u)));
                    }
                    c
                }
            };
            // `bang2` sent by name into the left inlet is the right inlet's bang (`super::msg::pd_inlet_method`).
            let bang2 = matches!(msg, [QAtom::Sym(s), ..] if s == "bang2");
            return match inlet.index() {
                0 if !bang2 => self.push(out, QStmt::PdTimerSet(CellId::from_untyped(c))),
                0 => {
                    let v = self.let_(out, QE::PdTimer(CellId::from_untyped(c)))?;
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
                }
                1 => {
                    let v = self.let_(out, QE::PdTimer(CellId::from_untyped(c)))?;
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
                }
                _ => Err(cerr::<Diag>(n, &format!("`timer` has no inlet {}", inlet))
                    .code(Code::HvccPort)),
            };
        }
        // Pd's control `line` (`pdctlline.rs`) on the queue: [`PD_LINE_CELLS`] cells
        // from `line_new`'s arguments (the primitive's own two), its clock the `__delay` its outlets 1 / 2 feed.
        if nm == PD_LINE {
            let c = match self.cell_of.get(&node) {
                Some(c) => *c,
                None => {
                    let a = |i: usize| n.args.get(i).and_then(|a| a.as_num()).unwrap_or(0.0) as f32;
                    let init = pd_line_init(a(0), a(1));
                    let c = self.cell(node, init[0]);
                    self.cells.extend_from_slice(&init[1..]);
                    self.pdline_cells.push(c);
                    c
                }
            };
            return self.pd_line_msg(n, node, c, inlet, msg, out, depth);
        }
        if nm == PD_RANDOM {
            let org = self.origin.get(&node).map(|o| o.0).unwrap_or(node);
            let init = match self.rand_init.get(&org) {
                Some(s) => *s,
                None => {
                    return Err(cerr::<Diag>(n, QUEUE_OBJ_REFUSAL)
                        .id("QUEUE_OBJ_REFUSAL")
                        .code(Code::QueueClass))
                }
            };
            let c = match self.cell_of.get(&node) {
                Some(c) => *c,
                None => {
                    let f0 = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0) as f32;
                    let c = self.cell(node, f32::from_bits(init));
                    self.rand_cells.push(c);
                    self.cells.push(f0);
                    c
                }
            };
            let pm: Vec<PdAtom<QV>> = msg
                .iter()
                .map(|a| match a {
                    QAtom::F(v) => PdAtom::F(v.clone()),
                    QAtom::Bang => PdAtom::Bang,
                    QAtom::Sym(s) => PdAtom::Sym(s.clone()),
                    QAtom::Id(_) => {
                        unreachable!("a run-time symbol is refused before (takes_sym_id)")
                    }
                })
                .collect();
            return match pd_random_msg(inlet, &pm, QV::K(0.0)) {
                PdRandomMsg::Draw(f) => {
                    if let Some(f) = f {
                        self.push(out, QStmt::Store(CellId::from_untyped(c + 1), f))?;
                    }
                    let v = self.let_(out, QE::PdRand(CellId::from_untyped(c)))?;
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
                }
                PdRandomMsg::Seed(QV::K(f)) => self.push(
                    out,
                    QStmt::SetBits {
                        cell: CellId::from_untyped(c),
                        bits: pd_random_seed_of(f),
                    },
                ),
                PdRandomMsg::Seed(f) => self.push(
                    out,
                    QStmt::PdSeed {
                        cell: CellId::from_untyped(c),
                        f,
                    },
                ),
                PdRandomMsg::SetRange(f) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c + 1), f))
                }
                PdRandomMsg::Ignore => Ok(()),
            };
        }
        unreachable!("send_pd_prim: not a Pd control primitive")
    }

    /// hvcc's `__tablen` / `__tabread` (libs/pd/tabread.pd) over a read-only table.
    fn send_hv_tabread(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let nm = n.name.as_str();
        // libs/pd/tabread.pd on the run-time queue ([`queue_tabread`], quotes fm9 [C3] [C4]). `__tablen`
        // (tabread.pd's `symbol $1` -> `table $1 length` -> system) outputs `(float) hTable_getLength` of the
        // creation-arg table; `__tabread` inlet 0: a float f >= 0 with (hv_uint32_t) f < size outputs buffer[f],
        // anything else nothing; inlet 1 (`set`): its own table is a no-op, another table (a run-time re-target) is
        // refused ([S1]-[S4]). A table no `tabwrite` writes is the constant `tab_defs` copy; a written one is read
        // from its cells below.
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
                return self.emit(
                    node,
                    OutletIdx::new(0),
                    &[QAtom::F(QV::K(len as f32))],
                    out,
                    depth,
                );
            }
            // A table a control `tabwrite` writes at run time lives in queue cells (`bq_hv_mtab_init`); hvcc's
            // `cTabread` reads `buffer[(hv_uint32_t) f]` for an `f >= 0` below the table's size (HV_N_SIMD 1: its
            // length), which `QCond::TabIn` tests and `QE::PdIdx` truncates.
            if inlet == InletIdx::new(0) && self.mtab_init.contains_key(&t) {
                let f = match &msg[0] {
                    QAtom::F(v) => v.clone(),
                    _ => return Ok(()),
                };
                let (base, len) = self.mtab(n, &t)?;
                if let QV::K(x) = f {
                    if !(x >= 0.0 && x < len as f32) {
                        return Ok(());
                    }
                    let i = self.let_(out, QE::PdIdx(len, QV::K(x)))?;
                    let v = self.let_(out, QE::CellAt(CellId::from_untyped(base), len, i))?;
                    return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
                }
                let mut a = Vec::new();
                let i = self.let_(&mut a, QE::PdIdx(len, f.clone()))?;
                let v = self.let_(&mut a, QE::CellAt(CellId::from_untyped(base), len, i))?;
                self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], &mut a, depth)?;
                return self.push(out, QStmt::If(QCond::TabIn(f, len), a, Vec::new()));
            }
            return match inlet.index() {
                0 => {
                    let f = match &msg[0] {
                        QAtom::F(v) => v.clone(),
                        _ => return Ok(()), // msg_isFloat false: nothing
                    };
                    if let QV::K(x) = f {
                        // a compile-time index: cTabread folded exactly
                        if x >= 0.0 && x < len as f32 {
                            let v = data[x as u32 as usize];
                            return self.emit(
                                node,
                                OutletIdx::new(0),
                                &[QAtom::F(QV::K(v))],
                                out,
                                depth,
                            );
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
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], &mut a, depth)?;
                    self.push(out, QStmt::If(QCond::TabIn(f, len), a, Vec::new()))
                }
                // inlet 1 (quotes [C4] [S1]-[S4]): msg_isHashLike false (a float / bang) is ignored; `set NAME` of
                // the tabread's OWN creation-arg table re-targets it to the same HvTable (a no-op, e.g.
                // FascinationMachine's quantizer2 at its loadbang); any other name changes the table at run time.
                1 => match &msg[0] {
                    QAtom::Sym(s) if *s == t => Ok(()),
                    QAtom::Sym(_) => Err(cerr::<Diag>(n, QUEUE_TABSET_REFUSAL)
                        .id("QUEUE_TABSET_REFUSAL")
                        .code(Code::TableAccess)),
                    _ => Ok(()),
                },
                _ => Err(
                    cerr::<Diag>(n, &format!("`__tabread` has no inlet {}", inlet))
                        .code(Code::HvccPort),
                ),
            };
        }
        unreachable!("send_hv_tabread: not `__tablen` / `__tabread`")
    }

    /// hvcc's `__tabwrite` (libs/pd/tabwrite.pd, `cTabwrite_onMessage`) over a table in queue cells. Inlet 1 sets
    /// the index `x` from a float `f >= 0` with `(hv_uint32_t) f` below the table's size (else it is left alone);
    /// inlet 0 stores a float at `buffer[x]` (`x` is 0 at creation); inlet 2 (`set`) of the box's own table is a
    /// no-op and any other table re-targets the writer at run time, which is refused. A non-float on inlets 0 and 1
    /// does nothing. The size is the table's length (HV_N_SIMD 1, the build pdlang models).
    fn send_hv_tabwrite(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let t = match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            _ => return Err(cerr(n, "a table primitive without a table name (internal)")),
        };
        if !self.mtab_init.contains_key(&t) {
            return Err(cerr(n, "tabwrite's table was not resolved (internal)"));
        }
        if inlet == InletIdx::new(2) {
            return match &msg[0] {
                QAtom::Sym(s) if *s == t => Ok(()),
                QAtom::Sym(_) | QAtom::Id(_) => {
                    Err(cerr::<Diag>(n, HV_TABWRITE_SET_REFUSAL).code(Code::QueueClass))
                }
                _ => Ok(()),
            };
        }
        if inlet > InletIdx::new(2) {
            return Err(
                cerr::<Diag>(n, &format!("`__tabwrite` has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let f = match &msg[0] {
            QAtom::F(v) => v.clone(),
            _ => return Ok(()),
        };
        let (base, len) = self.mtab(n, &t)?;
        let ix = match self.mtab_ix.get(&node) {
            Some(c) => *c,
            None => {
                let c = self.cells.len() as u32;
                self.cells.push(0.0);
                self.mtab_ix.insert(node, c);
                c
            }
        };
        if inlet == InletIdx::new(0) {
            return self.pd_tabwrite_at(out, base, len, ix, f);
        }
        if let QV::K(x) = f {
            if x >= 0.0 && x < len as f32 {
                return self.push(out, QStmt::Store(CellId::from_untyped(ix), QV::K(x)));
            }
            return Ok(());
        }
        let a = vec![QStmt::Store(CellId::from_untyped(ix), f.clone())];
        self.nstmt += 1;
        self.push(out, QStmt::If(QCond::TabIn(f, len), a, Vec::new()))
    }

    /// A message into a queue-driven hvcc-abstraction filter's frequency inlet: `bp~`, `lop~` / `hip~`.
    fn send_sig_simple_filter(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        // A message into a queue-driven `bp~`'s centre-frequency inlet: libs/pd/bp~.pd's
        // `[f $1]` (stores a float, outputs it; a bang outputs the stored value) then the coefficient chain
        // ([B1]) with the creation q and the loadbang's sample rate, in hvcc's f32 order; the three biquad
        // coefficients land in their cells ([B3]: HV_SIMD_NONE computes nothing else).
        if let Some((c, qq)) = self.bp_cell.get(&node).cloned() {
            if inlet != InletIdx::new(1) {
                return Err(cerr(
                    n,
                    &format!("bp~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let fcell = c + 3;
            if self.p.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
                // Pd's bp~ (libpd / pdlang mode): `sigbp_ft1` stores the float as the centre frequency and reruns
                // sigbp_docoef, which the signal side does from this cell. A list reaches ft1 through
                // `inlet_list`'s typedmess, which takes its first float and drops the rest; a bang is
                // `inlet_wrong` (Pd posts an error and changes nothing; pdlang does not post).
                return match &msg[0] {
                    QAtom::F(v) => {
                        self.push(out, QStmt::Store(CellId::from_untyped(fcell), v.clone()))
                    }
                    QAtom::Bang => Ok(()),
                    QAtom::Sym(_) | QAtom::Id(_) => Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue)),
                };
            }
            let f = match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(fcell), v.clone()))?;
                    v.clone()
                }
                QAtom::Bang => self.let_(out, QE::Load(CellId::from_untyped(fcell)))?,
                QAtom::Sym(_) | QAtom::Id(_) => {
                    return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue))
                }
            };
            // `[f $1]` stores element 0 and forwards the WHOLE list; the
            // cBinop_k `[* 6.28319]` takes a FLOAT element 1 as its operand for this message only (nothing
            // persists: a later float / bang uses 6.28319 again). A bang outputs one float (no element 1).
            let kmul = list_operand(msg);
            let (b0, a1, a2) = self.bp_chain(n, out, f, qq, kmul)?;
            self.push(out, QStmt::Store(CellId::from_untyped(c + 2), a2))?;
            self.push(out, QStmt::Store(CellId::from_untyped(c + 1), a1))?;
            return self.push(out, QStmt::Store(CellId::from_untyped(c), b0));
        }
        // A message into a queue-driven `lop~` / `hip~`'s cutoff inlet: the abstraction's
        // `[f $1]` (a float stores and continues, a bang continues with the stored fc), then its coefficient chain
        // in hvcc's f32 order; the gain (lop~ k / hip~ g) and the rpole coefficient
        // land in their cells (the __var~f values the filter reads every sample).
        if let Some(c) = self.lop_cell.get(&node).cloned() {
            if inlet != InletIdx::new(1) {
                return Err(cerr(
                    n,
                    &format!("{} inlet {} is not driven by the queue", n.name, inlet),
                ));
            }
            let fcell = c + 2;
            let f = match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(fcell), v.clone()))?;
                    v.clone()
                }
                QAtom::Bang => self.let_(out, QE::Load(CellId::from_untyped(fcell)))?,
                QAtom::Sym(_) | QAtom::Id(_) => {
                    return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue))
                }
            };
            // A list's float element 1. hip~: the cBinop_k `[max 1]`'s operand (P16 P17, P05).
            // lop~: hz2rad's right-connected `[*]` (a cBinop) STORES it as
            // its k (cell c + 3, init 6.28319 / sr) BEFORE multiplying; every later float / bang uses the stored k.
            let k2 = list_operand(msg);
            let k2 = if n.name == "lop~" {
                if let Some(v) = k2 {
                    self.push(out, QStmt::Store(CellId::from_untyped(c + 3), v))?;
                }
                Some(self.let_(out, QE::Load(CellId::from_untyped(c + 3)))?)
            } else {
                k2
            };
            let (gain, b) = self.lop_chain(n, out, f, n.name == "hip~", k2)?;
            // [t a a]: outlet 1 first (lop~: b via `- 1` -> sig~; hip~: g via `+ 1` -> `* 0.5`), then outlet 0.
            if n.name == "hip~" {
                self.push(out, QStmt::Store(CellId::from_untyped(c), gain))?;
                return self.push(out, QStmt::Store(CellId::from_untyped(c + 1), b));
            }
            self.push(out, QStmt::Store(CellId::from_untyped(c + 1), b))?;
            return self.push(out, QStmt::Store(CellId::from_untyped(c), gain));
        }
        unreachable!("send_sig_simple_filter: no bp~ / lop~ cell")
    }

    /// A message into an hvcc-mode queue-driven `tabwrite~`: the control part of
    /// hvcc's libs/pd/tabwrite~.pd. Inlet 0
    /// (the `inlet~ -~>`) goes to `__switchcase start stop set`: `start` with no argument (`slice 1 1`'s right outlet,
    /// `[0(`) or `start F` (its left outlet, F) and every other message (the default case, `[0(`: a bang, a float, a
    /// `clear`, ...) give the onset; `stop` is `[stop(`; `set` is refused. The onset goes to `__tabwrite_stoppable~f`'s
    /// inlet 1 (HvSignalTabwrite.c:30-34: the head becomes `f >= 0 ? (hv_uint32_t) f : stopped`, applied by the signal
    /// side from the value and command cells) and to the `-` whose `* -1`, `/` (by `samplerate / 1000`) and `t a a a`
    /// clear the `__delay`, set its ms and schedule it; the delay's output is `[stop(`. The synthetic inlets
    /// ([`HV_TABW_IN_STOP`] ..) are the loadbangs' and the delay's (`bq_hv_tabw_nodes`).
    fn send_hv_tabw(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = *self.tabw_cell.get(&node).expect("an hvcc tabwrite~ cell");
        match inlet {
            HV_TABW_IN_STOP => {
                return self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(c + HV_TABW_CMD), QV::K(2.0)),
                )
            }
            HV_TABW_IN_SIZE => {
                // `[table $1 size(` -> `system`: hTable_getSize, hvcc's length of the table (table_defs).
                let name = match n.args.as_slice() {
                    [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
                    [] => return Err(cerr(n, "it names no table")),
                    [_] => return Err(cerr(n, "its argument is not a table name")),
                    _ => {
                        return Err(cerr(
                            n,
                            "it has more than one argument (hvcc reads only `$1`; the others are not verified)",
                        ))
                    }
                };
                let len = table_defs(self.p)?
                    .into_iter()
                    .find(|d| d.name == name)
                    .map(|d| d.len)
                    .ok_or_else(|| {
                        cerr::<Diag>(
                            n,
                            &format!("no `#X array` or `table` named `{}` in the patch", name),
                        )
                    })?;
                return self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(c + HV_TABW_SIZE), QV::K(len as f32)),
                );
            }
            HV_TABW_IN_SR => {
                // `[samplerate(` -> `system` -> `[/ 1000]` (a float division).
                let sr = self.let_(out, QE::Sr)?;
                let q = self.bin(n, out, BinOp::Div, sr, QV::K(1000.0))?;
                return self.push(out, QStmt::Store(CellId::from_untyped(c + HV_TABW_MSPS), q));
            }
            i if i == InletIdx::new(0) => {}
            _ => {
                return Err(
                    cerr::<Diag>(n, &format!("`tabwrite~` has no inlet {} in hvcc", inlet))
                        .code(Code::HvccPort),
                )
            }
        }
        let onset = match (&msg[0], msg.get(1)) {
            (QAtom::Sym(s), _) if s == "set" => {
                return Err(cerr::<Diag>(n, HV_TABW_SET_REFUSAL).code(Code::TableAccess))
            }
            (QAtom::Sym(s), _) if s == "stop" => {
                return self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(c + HV_TABW_CMD), QV::K(2.0)),
                )
            }
            (QAtom::Sym(s), None) if s == "start" => QV::K(0.0),
            (QAtom::Sym(s), Some(QAtom::F(v))) if s == "start" => v.clone(),
            (QAtom::Sym(s), Some(_)) if s == "start" => return Err(cerr(n, HV_TABW_START_REFUSAL)),
            _ => QV::K(0.0),
        };
        self.push(
            out,
            QStmt::Store(CellId::from_untyped(c + HV_TABW_VAL), onset.clone()),
        )?;
        self.push(
            out,
            QStmt::Store(CellId::from_untyped(c + HV_TABW_CMD), QV::K(1.0)),
        )?;
        let size = self.let_(out, QE::Load(CellId::from_untyped(c + HV_TABW_SIZE)))?;
        let a = self.bin(n, out, BinOp::Sub, onset, size)?;
        let b = self.bin(n, out, BinOp::Mul, a, QV::K(-1.0))?;
        let q = self.let_(out, QE::Load(CellId::from_untyped(c + HV_TABW_MSPS)))?;
        let ms = self.bin(n, out, BinOp::Div, b, q)?;
        let d = self
            .p
            .edges
            .iter()
            .find(|e| {
                e.dst_node == node
                    && e.dst_inlet == HV_TABW_IN_STOP
                    && self
                        .p
                        .node(e.src_node)
                        .map(|s| s.name == "@hv __delay")
                        .unwrap_or(false)
            })
            .map(|e| e.src_node)
            .ok_or_else(|| cerr::<Diag>(n, "an hvcc tabwrite~ without its `__delay` (internal)"))?;
        // `t a a a`, right to left: `[clear(`, the delay's ms, the scheduled float.
        self.send(
            d,
            InletIdx::new(0),
            &[QAtom::Sym("clear".into())],
            out,
            depth + 1,
        )?;
        self.send(d, InletIdx::new(1), &[QAtom::F(ms.clone())], out, depth + 1)?;
        self.send(d, InletIdx::new(0), &[QAtom::F(ms)], out, depth + 1)
    }

    /// A message into a queue-driven signal table object (libpd / pdlang mode): `tabplay~`, `tabosc4~`'s phase,
    /// `tabwrite~`.
    fn send_sig_table(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        // A message into a queue-driven `tabplay~` (d_array.c): the list
        // method `tabplay_tilde_list` (a `bang` is the empty list, a float a one-atom list; atom k a missing or symbol
        // atom: 0) stores its onset and length and the pending command 1; `stop` stores 2 (the last one of a sample
        // wins, as each method overwrites `d_phase`); the signal side does Pd's int conversions. `set` and every
        // other selector are refused.
        if let Some(c) = self.tabp_cell.get(&node).cloned() {
            if inlet != InletIdx::new(0) {
                return Err(cerr(
                    n,
                    &format!("tabplay~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let atoms: &[QAtom] = match &msg[0] {
                QAtom::Bang => &[],
                QAtom::F(_) => msg,
                QAtom::Sym(s) if s == "bang" => &[],
                QAtom::Sym(s) if s == "list" => &msg[1..],
                QAtom::Sym(s) if s == "float" => &msg[1..msg.len().min(2)],
                QAtom::Sym(s) if s == "stop" => {
                    return self.push(out, QStmt::Store(CellId::from_untyped(c + 2), QV::K(2.0)));
                }
                QAtom::Sym(s) if s == "set" => return Err(cerr(n, PD_TABPLAY_SET_REFUSAL)),
                QAtom::Sym(_) | QAtom::Id(_) => {
                    return Err(cerr::<Diag>(n, PD_TABPLAY_MSG_REFUSAL).code(Code::NoMethod))
                }
            };
            let arg = |k: usize| match atoms.get(k) {
                Some(QAtom::F(x)) => x.clone(),
                _ => QV::K(0.0),
            };
            self.push(out, QStmt::Store(CellId::from_untyped(c), arg(0)))?;
            self.push(out, QStmt::Store(CellId::from_untyped(c + 1), arg(1)))?;
            return self.push(out, QStmt::Store(CellId::from_untyped(c + 2), QV::K(1.0)));
        }
        // A float into a queue-driven `tabosc4~`'s phase inlet (Pd's
        // `inlet_new(.., &s_float, gensym("ft1"))`, d_osc.c `tabosc4_tilde_ft1`: `x_phase = f`) stores the phase and
        // the pending flag; the signal side applies it at the next tick start (the last one before it wins). A list
        // (or a `float` / `list` message) whose first atom is a float is that float (m_obj.c `inlet_list` passes it
        // to ft1, which takes one A_FLOAT; the p151 probe `plist` measures a two-float list against libpd). A bang
        // changes nothing (m_obj.c `inlet_bang` -> `inlet_wrong`: Pd prints "inlet: expected 'float' but got 'bang'"
        // and leaves `x_phase`; a host receive may send one). A message whose first atom is a symbol is refused.
        if let Some(c) = self.tabo_cell.get(&node).cloned() {
            if inlet != InletIdx::new(1) {
                return Err(cerr(
                    n,
                    &format!("tabosc4~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let f = match msg {
                [QAtom::Bang] => return Ok(()),
                [QAtom::Sym(s)] if s == "bang" => return Ok(()),
                [QAtom::F(v), ..] => v.clone(),
                [QAtom::Sym(s), QAtom::F(v), ..] if s == "float" || s == "list" => v.clone(),
                _ => return Err(cerr(n, PD_TABO_MSG_REFUSAL)),
            };
            self.push(out, QStmt::Store(CellId::from_untyped(c), f))?;
            return self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)));
        }
        // A message into a queue-driven `tabwrite~` (d_array.c):
        // `bang` is `tabwrite_tilde_start(x, 0)`, `start [f]` stores the onset (A_DEFFLOAT: none is 0), `stop` sets
        // the phase to MAX_PHASE. Each stores the pending command in cell c + 1 (1 start, 2 stop; the last one of a
        // tick wins, as each method overwrites `d_phase`); the signal side turns the onset into `f > 0 ? (int)f : 0`.
        if let Some(c) = self.tabw_cell.get(&node).cloned() {
            if inlet != InletIdx::new(0) {
                return Err(cerr(
                    n,
                    &format!("tabwrite~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let onset = match (&msg[0], msg.get(1)) {
                (QAtom::Bang, _) => Some(QV::K(0.0)),
                (QAtom::Sym(s), None) if s == "bang" => Some(QV::K(0.0)),
                (QAtom::Sym(s), None) if s == "start" => Some(QV::K(0.0)),
                (QAtom::Sym(s), Some(QAtom::F(v))) if s == "start" => Some(v.clone()),
                (QAtom::Sym(s), _) if s == "stop" => None,
                (QAtom::Sym(s), _) if s == "set" => return Err(cerr(n, PD_TABW_SET_REFUSAL)),
                (QAtom::F(_), _) => {
                    return Err(cerr::<Diag>(n, PD_TABW_FLOAT_REFUSAL).code(Code::MessageIntoSignal))
                }
                _ => return Err(cerr::<Diag>(n, PD_TABW_MSG_REFUSAL).code(Code::NoMethod)),
            };
            return match onset {
                Some(v) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c), v))?;
                    self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)))
                }
                None => self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(2.0))),
            };
        }
        unreachable!("send_sig_table: no tabplay~ / tabosc4~ / tabwrite~ cell")
    }

    /// libpd / pdlang mode: a message into a queue-driven `delread~`'s delay-time inlet 0 (its cells `c`: the delay
    /// in ms, the pending flag). A float is Pd's `sigdelread_float` (`x_deltime = f`): it stores the delay and sets
    /// the flag; the signal side computes `delsamps` and re-seeks the reader at the next tick start, where Pd's perform
    /// routine first reads it (the last float before it wins). A list whose first atom is a float is that float
    /// (m_obj.c `obj_list`: `delread~` has no other inlet, so the rest is dropped), as are `float` / `list` messages.
    /// A bang changes nothing (Pd posts an error); a symbol or anything else is refused. hvcc mode: a float first
    /// atom is stored, and every message sets the flag (the re-seek with the stored ms).
    fn send_sig_delread(
        &mut self,
        c: u32,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        if inlet != InletIdx::new(0) {
            return Err(cerr(
                n,
                &format!("delread~ inlet {} is not driven by the queue", inlet),
            ));
        }
        if self.p.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
            // hvcc mode (libs/pd/delread~.pd): `[t b a]` sends the message to `[* $2]`'s right inlet, which keeps a
            // float first atom only (HvControlBinop.c), then bangs the re-seek, which takes the stored ms at the
            // message's own sample (lower/delay.rs `hv_delread_apply`).
            if let [QAtom::F(v), ..] = msg {
                self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
            }
            return self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)));
        }
        let f = match msg {
            // m_class.c `pd_defaultbang`: Pd posts "no method for 'bang'" and keeps the delay (a host receive may
            // send one); the queue changes nothing.
            [QAtom::Bang] => return Ok(()),
            [QAtom::Sym(s)] if s == "bang" => return Ok(()),
            [QAtom::F(v), ..] => v.clone(),
            [QAtom::Sym(s), QAtom::F(v), ..] if s == "float" || s == "list" => v.clone(),
            _ => {
                return Err(cerr::<Diag>(n, super::build_queue::PD_DELREAD_MSG_REFUSAL)
                    .code(Code::NoMethod))
            }
        };
        self.push(out, QStmt::Store(CellId::from_untyped(c), f))?;
        self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(1.0)))
    }

    /// In libpd / pdlang mode: a message into a
    /// `set`-re-targeted `tabread~` / `tabread4~` reader or a `tabwrite~` writer ([`q_tabsel_target`]). A constant
    /// `set NAME` into inlet 0 (the message boxes wired there hold nothing else, [`pd_sigset_box`]) stores NAME's index
    /// among [`pd_tab_set_names_rt`] (0: the object's own) in the selector cell; `tabread_tilde_set` / `tabwrite_tilde_set`
    /// (d_array.c) look the table up at the `set`, so the signal side uses that table from the next sample. For a
    /// `tabwrite~` every other message (`bang` / `start` / `stop`) still goes to [`QSim::send_sig_table`].
    fn send_sig_tabsel(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        // A `tabwrite~` also carries its start/stop cells (`tabw_cell`); a non-`set` message is its
        // command, handled by `send_sig_table`.
        let is_set = matches!(msg, [QAtom::Sym(s), ..] if s == "set");
        if self.tabw_cell.contains_key(&node) && !is_set {
            return self.send_sig_table(node, n, inlet, msg, out);
        }
        // Pd's `arrayvec_set` (d_array.c) sets the writer's phase to MAX_PHASE before it looks the name up, so every
        // `set` into a `tabwrite~` stops it (a later `bang` / `start` restarts it): the stop command, as `stop` stores.
        // The signal side stops every candidate slot on a command (eval/tabsig.rs `tabw_sample_sel`).
        if let (true, Some(&tc)) = (
            is_set && inlet == InletIdx::new(0),
            self.tabw_cell.get(&node),
        ) {
            self.push(out, QStmt::Store(CellId::from_untyped(tc + 1), QV::K(2.0)))?;
        }
        let c = self.tabsel_cell[&node];
        match (inlet.index(), msg) {
            (0, [QAtom::Sym(s), QAtom::Sym(x)]) if s == "set" && plain_symbol(x) => {
                // The deterministic candidate list (own at 0, `pd_tab_set_names_rt` order): a constant `set NAME`
                // stores NAME's index. A run-time `set $k` box makes the list run-time (`rt`) and the id analysis
                // narrows its declared-table candidates (`pd_sig_tab_names`); a constant `set` among such boxes still
                // names a table of the list.
                let (names, rt) = self.pd_sig_tab_names(node, n)?;
                // The index that reads 0: the empty name a constant `set` that binds no array put in the list
                // (`pd_tab_names_impl`), else the sentinel past the list a run-time `set $k` re-targeted reader has.
                let unset = names.iter().position(|t| t.is_empty());
                match names.iter().position(|t| t == x) {
                    Some(i) => self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(i as f32))),
                    // A `set` naming no declared table is Pd's "no such array" at the set, then reads 0.
                    // A candidate that IS a declared table but not in `names` (reached another way)
                    // stays refused.
                    None if (rt || unset.is_some()) && !pd_table_defined(self.p, x) => {
                        self.pd_tab_no_array(x, out)?;
                        let i = unset.unwrap_or(names.len());
                        self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(i as f32)))
                    }
                    None => Err(cerr(
                        n,
                        &format!(
                            "`{}` with a `set` naming `{}`, which is not one of its tables (a `set` that reaches it \
                             other than from a message box wired to its inlet 0 is not lowered)",
                            n.name, x
                        ),
                    )),
                }
            }
            // A run-time `set $k` (a `set $1` box fed a symbol id): the id selects the
            // candidate's index in the selector cell (symvals.rs `pd_sig_tab_set_rt`); an id no declared table binds
            // posts "no such array" and selects the empty sentinel (the signal side then reads 0).
            (0, [QAtom::Sym(s), QAtom::Id(v)]) if s == "set" => {
                self.pd_sig_tab_set_rt(node, n, &v.clone(), c, out)
            }
            // A constant `set` with no argument or a float argument into a reader (`pd_tab_names_impl` put the empty
            // name in its list): Pd's `arrayvec_set` leaves the name empty, posting "expected symbolic array name,
            // got number instead" for the float; the reader then reads 0. A float into a reader a `set $k` also
            // re-targets may come from a run-time `$k` (not lowered): refused there.
            (0, [QAtom::Sym(s)]) | (0, [QAtom::Sym(s), QAtom::F(_)]) if s == "set" => {
                let (names, rt) = self.pd_sig_tab_names(node, n)?;
                match names.iter().position(|t| t.is_empty()) {
                    Some(i) if msg.len() == 1 || !rt => {
                        if msg.len() == 2 {
                            self.pd_sig_tab_set_float(out)?;
                        }
                        self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(i as f32)))
                    }
                    _ => Err(cerr(
                        n,
                        &pd_reader_refusal(
                            n,
                            "with a `set` whose argument is not one constant plain symbol",
                        ),
                    )),
                }
            }
            // A `set` whose argument is not one constant plain symbol nor a run-time id (a float from a `$1` fed a
            // bang / number, or several atoms): Pd's `arrayvec_set` wants a symbolic name; not lowered.
            (0, [QAtom::Sym(s), ..]) if s == "set" => Err(cerr(
                n,
                &pd_reader_refusal(
                    n,
                    "with a `set` whose argument is not one constant plain symbol",
                ),
            )),
            _ => Err(cerr::<Diag>(n, PD_SIGOBJ_COUPLING_REFUSAL).code(Code::MessageIntoSignal)),
        }
    }

    /// A message into a queue-driven raw filter's coefficient inlet: `biquad~` (libpd / pdlang mode), `vcf~`'s q.
    fn send_sig_raw_filter(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        // A message into a queue-driven `biquad~`'s left inlet. A float
        // is Pd's input scalar (CLASS_MAINSIGNALIN), unused while a signal is connected (q_biquad_target): nothing. A
        // list of two or more atoms (or a bang: an empty list, pd_defaultbang) is `sigbiquad_list`: element k (a
        // missing or symbol atom: 0) is coefficient k, then Pd's stability test; five stores. `set` / `clear`
        // (sigbiquad_set, the filter's state) are refused; any other selector is refused as before.
        if let Some(c) = self.biquad_cell.get(&node).cloned() {
            if inlet != InletIdx::new(0) {
                return Err(cerr(
                    n,
                    &format!("biquad~ inlet {} is not driven by the queue", inlet),
                ));
            }
            let atoms: &[QAtom] = match &msg[0] {
                QAtom::F(_) if msg.len() == 1 => return Ok(()),
                QAtom::Bang => &[],
                QAtom::Sym(s) if s == "list" => &msg[1..],
                QAtom::Sym(s) if s == "set" || s == "clear" => {
                    return Err(cerr(n, PD_BIQUAD_SET_REFUSAL))
                }
                QAtom::Sym(_) | QAtom::Id(_) => {
                    return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue))
                }
                QAtom::F(_) => msg,
            };
            let v: Vec<QV> = (0..5)
                .map(|k| match atoms.get(k) {
                    Some(QAtom::F(x)) => x.clone(),
                    _ => QV::K(0.0),
                })
                .collect();
            if let [QV::K(a), QV::K(b), QV::K(f1), QV::K(f2), QV::K(f3)] = v.as_slice() {
                let w = pd_biquad_list([*a, *b, *f1, *f2, *f3]);
                for (k, x) in w.iter().enumerate() {
                    self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c + k as u32), QV::K(*x)),
                    )?;
                }
                return Ok(());
            }
            let (fb1, fb2) = (v[0].clone(), v[1].clone());
            let sq = self.bin(n, out, BinOp::Mul, fb1.clone(), fb1.clone())?;
            let f4 = self.bin(n, out, BinOp::Mul, QV::K(4.0), fb2.clone())?;
            let d = self.bin(n, out, BinOp::Add, sq, f4)?;
            let neg = self.bin(n, out, BinOp::Lt, d, QV::K(0.0))?;
            let a = self.bin(n, out, BinOp::Gte, fb2.clone(), QV::K(-1.0))?;
            let b1 = self.bin(n, out, BinOp::Lte, fb1.clone(), QV::K(2.0))?;
            let b2 = self.bin(n, out, BinOp::Gte, fb1.clone(), QV::K(-2.0))?;
            let s = self.bin(n, out, BinOp::Add, fb1.clone(), fb2.clone())?;
            let b3 = self.bin(n, out, BinOp::Lte, s, QV::K(1.0))?;
            let df = self.bin(n, out, BinOp::Sub, fb1, fb2)?;
            let b4 = self.bin(n, out, BinOp::Gte, df, QV::K(-1.0))?;
            let b12 = self.bin(n, out, BinOp::LogAnd, b1, b2)?;
            let b34 = self.bin(n, out, BinOp::LogAnd, b3, b4)?;
            let e = self.bin(n, out, BinOp::LogAnd, b12, b34)?;
            let stores = |vals: &[QV], this: &mut Self| -> Result<Vec<QStmt>, Diag> {
                let mut b = Vec::new();
                for (k, x) in vals.iter().enumerate() {
                    this.push(
                        &mut b,
                        QStmt::Store(CellId::from_untyped(c + k as u32), x.clone()),
                    )?;
                }
                Ok(b)
            };
            let zeros = vec![QV::K(0.0); 5];
            let (s1, z1, s2, z2) = (
                stores(&v, self)?,
                stores(&zeros, self)?,
                stores(&v, self)?,
                stores(&zeros, self)?,
            );
            let mut lo = Vec::new();
            self.push(&mut lo, QStmt::If(QCond::NonZero(a), s1, z1))?;
            let mut hi = Vec::new();
            self.push(&mut hi, QStmt::If(QCond::NonZero(e), s2, z2))?;
            return self.push(out, QStmt::If(QCond::NonZero(neg), lo, hi));
        }
        // A message into a queue-driven `vcf~`'s q inlet 2: its `[f $1]`
        // (a float stores and continues, a bang continues with the stored q, a symbol is refused), then `[moses
        // 1e-05]` and the invq / ampcorrect chains in hvcc's f32 order (`vcf_q_values`, here as queue ops); the
        // three values land in their cells (the __var~f values [V11] the signal reads every sample).
        if let Some(c) = self.vcf_cell.get(&node).cloned() {
            if inlet != InletIdx::new(2) {
                return Err(cerr(
                    n,
                    &format!("vcf~ inlet {} is not driven by the queue", inlet),
                ));
            }
            if self.p.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
                // Pd's vcf~ q inlet is `inlet_new(.., gensym("float"), gensym("ft1"))`
                // (d_osc.c:312): a float or a list's float element 0 calls sigvcf_ft1 (d_osc.c:323-328: `f < 0 ->
                // 0`, `f > BIGFLOAT (1e19) -> BIGFLOAT`, then `c_q = f`); a bang is inlet_wrong (m_obj.c:100-110,
                // nothing changes); a symbol is refused as before. Only cell 0 (`c_q`) is written.
                return match &msg[0] {
                    QAtom::F(QV::K(v)) => {
                        // f32::clamp keeps a NaN and -0, as sigvcf_ft1's two compares do
                        self.push(
                            out,
                            QStmt::Store(CellId::from_untyped(c), QV::K(v.clamp(0.0, 1.0e19f32))),
                        )
                    }
                    QAtom::F(v) => {
                        let lt = self.bin(n, out, BinOp::Lt, v.clone(), QV::K(0.0))?;
                        let gt = self.bin(n, out, BinOp::Gt, v.clone(), QV::K(1.0e19f32))?;
                        let mut neg = Vec::new();
                        self.push(&mut neg, QStmt::Store(CellId::from_untyped(c), QV::K(0.0)))?;
                        let mut big = Vec::new();
                        self.push(
                            &mut big,
                            QStmt::Store(CellId::from_untyped(c), QV::K(1.0e19f32)),
                        )?;
                        let mut keep = Vec::new();
                        self.push(&mut keep, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
                        let mut rest = Vec::new();
                        self.push(&mut rest, QStmt::If(QCond::NonZero(gt), big, keep))?;
                        self.push(out, QStmt::If(QCond::NonZero(lt), neg, rest))
                    }
                    QAtom::Bang => Ok(()),
                    QAtom::Sym(_) | QAtom::Id(_) => Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue)),
                };
            }
            let q = match &msg[0] {
                QAtom::F(v) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c + 3), v.clone()))?;
                    v.clone()
                }
                QAtom::Bang => self.let_(out, QE::Load(CellId::from_untyped(c + 3)))?,
                QAtom::Sym(_) | QAtom::Id(_) => {
                    return Err(cerr::<Diag>(n, QUEUE_VALUE_REFUSAL)
                        .id("QUEUE_VALUE_REFUSAL")
                        .code(Code::SymbolValue))
                }
            };
            // `[f $1]` forwards the WHOLE list into `[moses 1e-05]`.
            // moses' inlet 1 is unconnected in vcf~.pd, so hv2ir prunes it (L28) and `[>= $1]` is a cBinop_k: a
            // float element 1 is the threshold for THIS message only (else 1e-05); `__if` forwards the whole list,
            // so the cBinop_k `[+ 2]` takes element 1 as its operand too (`[1 $1(` and min~'s var take element 0).
            // Nothing is stored: a later float / bang compares with 1e-05 and adds 2.
            let k2 = list_operand(msg);
            let thr = k2.clone().unwrap_or(QV::K(c_float_literal(1e-05)));
            if let (QV::K(qk), QV::K(tk), QV::K(pk)) = (&q, &thr, &k2.clone().unwrap_or(QV::K(2.0)))
            {
                // all constants: the chain folded at compile time (with the list's operands)
                let v = if rt_binop(BinOp::Gte, *qk, *tk) != 0.0 {
                    let s = rt_binop(BinOp::Add, *qk, *pk);
                    let d = rt_binop(BinOp::Div, 2.0, s);
                    [
                        *qk,
                        rt_binop(BinOp::Div, 1.0, *qk),
                        rt_binop(BinOp::Sub, 2.0, d),
                    ]
                } else {
                    vcf_q_values(0.0)
                };
                for (j, x) in v.iter().enumerate() {
                    self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c + j as u32), QV::K(*x)),
                    )?;
                }
                return Ok(());
            }
            let ge = self.bin(n, out, BinOp::Gte, q.clone(), thr)?;
            let mut hi = Vec::new();
            let plus = k2.unwrap_or(QV::K(2.0));
            let (invq, amp) = if let (QV::K(qk), QV::K(pk)) = (&q, &plus) {
                // constants: hvcc's cBinop f32 ops folded exactly as `vcf_q_values` does (rt_binop: `/` by 0 = 0)
                let s = rt_binop(BinOp::Add, *qk, *pk);
                let d = rt_binop(BinOp::Div, 2.0, s);
                (
                    QV::K(rt_binop(BinOp::Div, 1.0, *qk)),
                    QV::K(rt_binop(BinOp::Sub, 2.0, d)),
                )
            } else {
                let invq = self.bin(n, &mut hi, BinOp::Div, QV::K(1.0), q.clone())?;
                let s = self.bin(n, &mut hi, BinOp::Add, q.clone(), plus)?;
                let d = self.bin(n, &mut hi, BinOp::Div, QV::K(2.0), s)?;
                let amp = self.bin(n, &mut hi, BinOp::Sub, QV::K(2.0), d)?;
                (invq, amp)
            };
            self.push(&mut hi, QStmt::Store(CellId::from_untyped(c), q))?;
            self.push(&mut hi, QStmt::Store(CellId::from_untyped(c + 1), invq))?;
            self.push(&mut hi, QStmt::Store(CellId::from_untyped(c + 2), amp))?;
            let lo_v = vcf_q_values(0.0);
            let mut lo = Vec::new();
            for (j, x) in lo_v.iter().enumerate() {
                self.push(
                    &mut lo,
                    QStmt::Store(CellId::from_untyped(c + j as u32), QV::K(*x)),
                )?;
            }
            return self.push(out, QStmt::If(QCond::NonZero(ge), hi, lo));
        }
        unreachable!("send_sig_raw_filter: no biquad~ / vcf~ cell")
    }

    /// A message into a pd-mode `vline~` (cells from `c`, `cap` segments; `d_ctl.c:310-425`): a float into inlet 1
    /// or 2 sets the ramp time or the delay (its float inlet); into inlet 0 a float is `vline_tilde_float`, a list
    /// sets inlets 1 and 2 from its second and third atoms (Pd's `obj_list`, later atoms dropped) and then floats its
    /// first, `stop` is `vline_tilde_stop`. Anything else makes Pd post an error and is refused.
    fn send_vline(
        &mut self,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        c: u32,
        cap: u32,
    ) -> Result<(), Diag> {
        use super::vline::{VL_IN1, VL_IN2};
        let refuse = |what: &str| {
            Err(cerr(
                n,
                &format!(
                    "{} into `vline~` inlet {} is not lowered (Pd posts an error for it)",
                    what, inlet
                ),
            ))
        };
        let kind = |a: &QAtom| match a {
            QAtom::Bang => "a bang",
            QAtom::Sym(_) | QAtom::Id(_) => "a symbol",
            QAtom::F(_) => "a float",
        };
        // Pd's console posts, which enter a trace as an `error` print: `pd_defaultanything`'s (m_class.c) for a message
        // the class has no method for, `inlet_wrong`'s (m_obj.c) for a non-float into a float inlet.
        let post = |sel: &str, inlet_wrong: bool| {
            let text: Vec<String> = if inlet_wrong {
                ["inlet:", "expected", "'float'", "but", "got"]
                    .iter()
                    .map(|s| s.to_string())
                    .chain([format!("'{}'", sel)])
                    .collect()
            } else {
                ["vline~:", "no", "method", "for"]
                    .iter()
                    .map(|s| s.to_string())
                    .chain([format!("'{}'", sel)])
                    .collect()
            };
            QStmt::Print {
                label: "error".to_string(),
                atoms: text.into_iter().map(QAtom::Sym).collect(),
            }
        };
        if inlet == InletIdx::new(1) || inlet == InletIdx::new(2) {
            return match msg {
                [QAtom::F(v)] => {
                    let cell = c + if inlet == InletIdx::new(1) {
                        VL_IN1
                    } else {
                        VL_IN2
                    };
                    self.push(out, QStmt::Store(CellId::from_untyped(cell), v.clone()))
                }
                [QAtom::Bang] => self.push(out, post("bang", true)),
                [QAtom::Sym(s), ..] => self.push(out, post(s, true)),
                [QAtom::F(_), _, ..] => self.push(out, post("list", true)),
                [a, ..] => refuse(kind(a)),
                [] => refuse("an empty message"),
            };
        }
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`vline~` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        match msg {
            [QAtom::Sym(s)] if s == "stop" => self.push(
                out,
                QStmt::PdVline {
                    cell: CellId::from_untyped(c),
                    cap,
                    f: None,
                },
            ),
            [QAtom::F(f), rest @ ..] => {
                for (k, a) in rest.iter().take(2).enumerate() {
                    let cell = c + if k == 0 { VL_IN1 } else { VL_IN2 };
                    match a {
                        QAtom::F(v) => self.push(out, QStmt::Store(CellId::from_untyped(cell), v.clone()))?,
                        a => {
                            return Err(cerr(
                                n,
                                &format!(
                                    "{} at atom {} of a list into `vline~` is not lowered (Pd posts an error for it)",
                                    kind(a),
                                    k + 2
                                ),
                            ))
                        }
                    }
                }
                self.push(
                    out,
                    QStmt::PdVline {
                        cell: CellId::from_untyped(c),
                        cap,
                        f: Some(f.clone()),
                    },
                )
            }
            [QAtom::Bang] => self.push(out, post("bang", false)),
            [QAtom::Sym(s), ..] if s != "stop" && s != "float" && s != "list" && s != "symbol" => {
                self.push(out, post(s, false))
            }
            [a, ..] => refuse(kind(a)),
            [] => refuse("an empty message"),
        }
    }

    /// A message into a pd-mode queue-driven `line~` (cells from `c`) with an edge into its right inlet, whose
    /// `x_inletvalue` is cell `ci` (`d_ctl.c:164-184`, `:200`): a float into the right inlet stores it; a float into
    /// the left inlet is a ramp over it when it is > 0, which then resets it to 0, else a jump; a list `<v> <ms>` is
    /// Pd's distribution (`ms` into the right inlet, then `v`); `stop` keeps it. A bang or another symbol has no
    /// method (Pd's post): nothing.
    fn pd_line_tilde_msg(
        &mut self,
        c: u32,
        ci: u32,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        if inlet == InletIdx::new(1) {
            return match msg {
                [QAtom::F(ms)] => {
                    self.push(out, QStmt::Store(CellId::from_untyped(ci), ms.clone()))
                }
                _ => Ok(()),
            };
        }
        let v = match msg {
            [QAtom::Sym(s), ..] if s == "stop" => {
                return self.push(out, QStmt::LineStop(CellId::from_untyped(c)))
            }
            [QAtom::F(v), rest @ ..] => {
                if let Some(QAtom::F(ms)) = rest.first() {
                    self.push(out, QStmt::Store(CellId::from_untyped(ci), ms.clone()))?;
                }
                v.clone()
            }
            _ => return Ok(()),
        };
        // `LineSet` with an ms <= 0 is the jump (`QStmt::LineStop`'s pd-mode note).
        let ms = self.let_(out, QE::Load(CellId::from_untyped(ci)))?;
        self.push(
            out,
            QStmt::LineSet {
                cell: CellId::from_untyped(c),
                v,
                ms: Some(ms.clone()),
            },
        )?;
        let pos = self.let_(out, QE::Bin(BinOp::Gt, ms, QV::K(0.0)))?;
        let mut reset = Vec::new();
        self.push(
            &mut reset,
            QStmt::Store(CellId::from_untyped(ci), QV::K(0.0)),
        )?;
        self.push(out, QStmt::If(QCond::NonZero(pos), reset, Vec::new()))
    }

    /// libpd / pdlang mode: a message into the carrier `sig~` (cell `c`) of a filter method (`desugar::sigmeth_role`):
    /// a generation carrier counts the method (`desugar::sigmeth_next_gen` at run time), a value carrier takes the
    /// method's value (`desugar::sigmeth_act`). Anything else, a float too, leaves it unchanged. A run-time symbol
    /// argument (an id) is refused: Pd's A_DEFFLOAT check of it is not modelled.
    fn sigmeth_msg(
        &mut self,
        role: super::desugar::SigMethRole,
        c: u32,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        use super::desugar::{sigmeth_act, MethArg, SigMethAct, SIGMETH_GEN_WRAP};
        let Some(QAtom::Sym(sel)) = msg.first() else {
            return Ok(());
        };
        if msg.iter().any(|a| matches!(a, QAtom::Id(_))) {
            return Err(
                "control: a filter method (`set`, `clear`, `reset`) with a run-time symbol argument is not \
                 supported"
                    .into(),
            );
        }
        let arg = |i: usize| match msg.get(i) {
            None => MethArg::Missing,
            Some(QAtom::F(_)) => MethArg::Num,
            Some(_) => MethArg::Sym,
        };
        match sigmeth_act(role, sel, arg) {
            None => Ok(()),
            Some(SigMethAct::Const(v)) => {
                self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(v)))
            }
            Some(SigMethAct::Arg(i)) => match msg.get(i) {
                Some(QAtom::F(v)) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))
                }
                _ => unreachable!("sigmeth_act reads a float atom"),
            },
            Some(SigMethAct::Inc) => {
                let old = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let n = self.let_(out, QE::Bin(BinOp::Add, old, QV::K(1.0)))?;
                let wrap =
                    self.let_(out, QE::Bin(BinOp::Gte, n.clone(), QV::K(SIGMETH_GEN_WRAP)))?;
                let mut at_wrap = Vec::new();
                self.push(
                    &mut at_wrap,
                    QStmt::Store(CellId::from_untyped(c), QV::K(1.0)),
                )?;
                let mut below = Vec::new();
                self.push(&mut below, QStmt::Store(CellId::from_untyped(c), n))?;
                self.push(out, QStmt::If(QCond::NonZero(wrap), at_wrap, below))
            }
        }
    }

    /// A message into a queue-driven signal source: `line~`, an `osc~`'s phase inlet, a message-driven `sig~`, a
    /// k-rate `osc~`.
    fn send_sig_source(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        first_f: Option<QV>,
    ) -> Result<(), Diag> {
        // A message into a queue-driven `line~` (sLine_onMessage ignores the inlet): `<v> <ms>` a ramp, `<v>` (or a
        // float and a non-float) a jump, `stop`.
        if let Some(c) = self.line_cell.get(&node).cloned() {
            if inlet > InletIdx::new(1) {
                return Err(
                    cerr::<Diag>(n, &format!("line~ has no inlet {}", inlet)).code(Code::HvccPort)
                );
            }
            if let Some(ci) = self.line_in_cell.get(&node).copied() {
                return self.pd_line_tilde_msg(c, ci, inlet, msg, out);
            }
            return match (&msg[0], msg.get(1)) {
                (QAtom::F(v), Some(QAtom::F(ms))) => self.push(
                    out,
                    QStmt::LineSet {
                        cell: CellId::from_untyped(c),
                        v: v.clone(),
                        ms: Some(ms.clone()),
                    },
                ),
                (QAtom::F(v), _) => self.push(
                    out,
                    QStmt::LineSet {
                        cell: CellId::from_untyped(c),
                        v: v.clone(),
                        ms: None,
                    },
                ),
                (QAtom::Sym(s), _) if s == "stop" => {
                    self.push(out, QStmt::LineStop(CellId::from_untyped(c)))
                }
                _ => Ok(()), // a bang / another symbol: neither branch of sLine_onMessage
            };
        }
        // A message into a signal-frequency osc~'s phase inlet (sPhasor_onMessage
        // inlet 1, [O4]) or, in the pd modes, a signal-frequency phasor~'s (`phasor_ft1`); the frequency inlet
        // carries only signals, so nothing else reaches it here.
        if !self.osc_cell.contains_key(&node) {
            if let Some(c) = self.phase_cell.get(&node).cloned() {
                if inlet == InletIdx::new(0) && n.name == "phasor~" {
                    // A message box into the signal frequency inlet: a float is Pd's scalar, unused beside the
                    // signal; `ft1` reaches the phase inlet through the `[route ft1]` the method desugaring adds
                    // (`desugar::pd_sigmeth_inlets`).
                    return match msg.first() {
                        Some(QAtom::F(_)) => Ok(()),
                        Some(QAtom::Sym(s)) if s == "ft1" => Ok(()),
                        _ => Err(cerr(n, PD_PHASOR_INLET0_REFUSAL)),
                    };
                }
                if inlet != InletIdx::new(1) {
                    return Err(cerr(
                        n,
                        &format!("{} inlet {} is not driven by the queue", n.name, inlet),
                    ));
                }
                return self.phase_msg(out, msg, c);
            }
        }
        // A message into a message-driven `sig~` (incl. pd2hv's inserted binop var):
        // sVarf_onMessage [S1] HV_SIMD_NONE `v = msg_getFloat(m, 0)` iff element 0 is a float (a bang /
        // symbol is ignored). Into the frequency inlet of an `osc~`: sPhasor_k_onMessage [S4] inlet 0,
        // floats only, the increment from the run-time sr [S3].
        if let Some(c) = self.sig_cell.get(&node).cloned() {
            // libpd / pdlang mode: a filter method's carrier (`desugar::pd_sigmeth_inlets`) takes the method's value,
            // never a float; `bp~`'s take a float on inlet 0 and the methods on inlet 1.
            let role = super::desugar::sigmeth_role(self.p, node);
            let meth_inlet = if role.is_some_and(|r| r.takes_floats()) {
                1
            } else {
                0
            };
            if inlet != InletIdx::new(0) && inlet != InletIdx::new(meth_inlet) {
                return Err(cerr(n, &format!("sig~ has no control inlet {}", inlet)));
            }
            if let Some(role) = role.filter(|_| inlet == InletIdx::new(meth_inlet)) {
                return self.sigmeth_msg(role, c, msg, out);
            }
            return match first_f {
                Some(v) => self.push(out, QStmt::Store(CellId::from_untyped(c), v)),
                None => Ok(()),
            };
        }
        if let Some(c) = self.osc_cell.get(&node).cloned() {
            if inlet != InletIdx::new(0) {
                // sPhasor_k_onMessage inlet 1 ([O5]) on a k-rate osc~ with phase cells.
                if inlet == InletIdx::new(1) {
                    if let Some(pc) = self.phase_cell.get(&node).cloned() {
                        return self.phase_msg(out, msg, pc);
                    }
                }
                return Err(cerr::<Diag>(n, QUEUE_OSC_PHASE_REFUSAL).id("QUEUE_OSC_PHASE_REFUSAL"));
            }
            return match first_f {
                Some(f) => self.push(
                    out,
                    QStmt::SetInc {
                        cell: CellId::from_untyped(c),
                        f,
                    },
                ),
                None => Ok(()),
            };
        }
        unreachable!("send_sig_source: no line~ / osc~ / sig~ cell")
    }

    /// A message into a queue-lowered control-rate reader of a signal: `threshold~` (libpd / pdlang mode),
    /// `snapshot~`.
    fn send_sig_probe(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A message into a queue-lowered threshold~ (libpd / pdlang mode).
        if let Some(c) = self.thr_cell.get(&node).cloned() {
            return self.pd_thr_msg(n.index, c, inlet, msg, out);
        }
        // sSample_onMessage [S2]: ANY message arms a queue-lowered snapshot~.
        if let Some(c) = self.snap_cell.get(&node).cloned() {
            if self.p.compat.rules().class_model() == ClassModel::Pd {
                if n.name == "vsnapshot~" {
                    return self.pd_vsnap_msg(node, c, msg, out, depth);
                }
                if n.name == "print~" {
                    return self.pd_print_msg(node, c, msg, out);
                }
                return self.pd_snap_msg(node, c, msg, out, depth);
            }
            return self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(1.0)));
        }
        unreachable!("send_sig_probe: no threshold~ / snapshot~ cell")
    }

    /// A control binop (`binop`) or unop on the queue.
    #[allow(clippy::too_many_arguments)]
    fn send_arith(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
        first_f: Option<QV>,
    ) -> Result<(), Diag> {
        let nm = n.name.as_str();
        if n.kind == NodeKind::Object {
            let pd = self.p.compat.rules().arith_rules() == ArithRules::PdArithmetic;
            if let Some(op) = binop_of_mode(nm, pd) {
                return self.binop(n, op, inlet, msg, out, depth);
            }
            if let Some(op) = unop_of_mode(nm, pd) {
                if inlet != InletIdx::new(0) {
                    return Err(cerr::<Diag>(
                        n,
                        &format!("a control unop has one inlet in hvcc (no inlet {})", inlet),
                    )
                    .code(Code::HvccPort));
                }
                // libpd / pdlang mode, Pd's `log` / `exp` (`pd_unop`; no clamp operand).
                let op = pd_unop(op, pd);
                let f0 = match &first_f {
                    Some(v) => v.clone(),
                    None => return Ok(()),
                };
                // A constant: folded at compile time exactly as before (unop_eval, its refusals).
                // A run-time value is evaluated on the queue ([U1] [L5] [L6], rt_unop).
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
                        binop_eval(BinOp::Min, v, *kc)
                            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?
                    } else {
                        v
                    };
                    let r = unop_eval(op, x).map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
                    return self.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(r))], out, depth);
                }
                let x = if op == UnOp::Exp {
                    self.bin(n, out, BinOp::Min, f0, kk)?
                } else {
                    f0
                };
                let r = self.let_(out, QE::Un(op, x))?;
                return self.emit(node, OutletIdx::new(0), &[QAtom::F(r)], out, depth);
            }
        }
        unreachable!("send_arith: not a control binop / unop")
    }

    /// The message-flow objects `trigger`, `print`, `send` (host and parameter hooks, a table's list); any other
    /// object is refused (the last family).
    #[allow(clippy::too_many_arguments)]
    fn send_flow(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
        first_f: Option<QV>,
    ) -> Result<(), Diag> {
        let nm = n.name.as_str();
        match nm {
            "t" | "trigger" => {
                // libpd / pdlang mode lowers Pd's `s` (symvals.rs) and `l` outlets; hvcc mode keeps the queue's
                // refusal.
                let casts = if self.p.compat.rules().message_rules() == MessageRules::Pd {
                    super::msg::trigger_casts_pd(n, true)?
                } else {
                    trigger_casts(n)?
                };
                // A message whose selector is a run-time symbol is `trigger_anything`: only `a` and `b` convert it.
                if matches!(msg.first(), Some(QAtom::Id(_)))
                    && casts.iter().any(|c| !matches!(c, Cast::A | Cast::B))
                {
                    return Err(cerr::<Diag>(n, PD_TRIGGER_ANY_REFUSAL).code(Code::RuntimeSymbol));
                }
                let normed;
                let msg = if self.p.compat.rules().message_rules() == MessageRules::Pd {
                    normed = pd_trigger_qmsg(msg);
                    normed.as_ref()
                } else {
                    msg
                };
                for k in (0..casts.len()).rev() {
                    match casts[k] {
                        Cast::A => self.emit(node, OutletIdx::new(k), msg, out, depth)?,
                        Cast::B => {
                            self.emit(node, OutletIdx::new(k), &[QAtom::Bang], out, depth)?
                        }
                        Cast::S if self.p.compat.rules().message_rules() == MessageRules::Pd => {
                            self.pd_trigger_s(n, k, msg, out, depth)?
                        }
                        // hvcc mode: trigger_casts never yields `s` (the queue keeps its refusal).
                        Cast::S => {
                            return Err(cerr::<Diag>(n, TRIGGER_S_REFUSAL).code(Code::BadArgument))
                        }
                        // Only from `trigger_casts_pd` (the pd modes).
                        Cast::L => match pd_trigger_ql(msg) {
                            PdTrigL::List(m) => {
                                self.emit(node, OutletIdx::new(k), &m, out, depth)?
                            }
                            PdTrigL::Generic => self.pd_trigger_any_qpost(out)?,
                            PdTrigL::BadArg => {
                                return Err(cerr(n, super::symvals::PD_TRIGGER_L_BADARG_REFUSAL))
                            }
                        },
                        // libpd / pdlang mode, Pd's `trigger_list` float outlet (`pd_trigger_qf`), or
                        // `trigger_anything`'s post for another selector. A `trigger` of a class's expansion
                        // sends nothing there: vanilla Pd's class posts its own error, not the trigger's.
                        Cast::F if self.p.compat.rules().message_rules() == MessageRules::Pd => {
                            match pd_trigger_qf(msg) {
                                Some(v) => {
                                    self.emit(node, OutletIdx::new(k), &[QAtom::F(v)], out, depth)?
                                }
                                None if !self.origin.contains_key(&node) => {
                                    self.pd_trigger_any_qpost(out)?
                                }
                                None => {}
                            }
                        }
                        // hvcc mode sends only a float.
                        Cast::F => {
                            if let Some(v) = first_f.clone() {
                                self.emit(node, OutletIdx::new(k), &[QAtom::F(v)], out, depth)?;
                            }
                        }
                    }
                }
                Ok(())
            }
            "print" => {
                if inlet != InletIdx::new(0) {
                    return Err(cerr::<Diag>(n, &format!("print has no inlet {}", inlet))
                        .code(Code::HvccPort));
                }
                let label = print_label(n)?;
                let mut atoms = msg.to_vec();
                if self.p.compat.rules().host_rules() == HostRules::Pd {
                    atoms = pd_print_list(atoms);
                    // Pd's `print` writes each argument with `atom_string` (src/m_atom.c:83-109), which puts a
                    // backslash before a `;`, `,`, `\`, space or `$` + digit of a symbol (`text tolist`'s
                    // terminators); the selector is written as it is.
                    let first = usize::from(matches!(atoms.first(), Some(QAtom::Sym(_))));
                    for a in atoms.iter_mut().skip(first) {
                        if let QAtom::Sym(s) = a {
                            *s = pd_atom_string_sym(s);
                        }
                    }
                }
                self.push(out, QStmt::Print { label, atoms })
            }
            "s" | "send" => {
                // libpd / pdlang mode: a nameless send whose right inlet sets its name (symvals.rs).
                if self.p.compat.rules().class_model() == ClassModel::Pd
                    && super::symvals::is_pd_send_switch(self.p, n)
                {
                    return self.pd_send_switch(node, n, inlet, msg, out, depth);
                }
                // An extern MIDI output send calls the host's hook FIRST, then the
                // in-patch receivers of its name (hvcc's ControlSend.get_C_impl).
                if let Some((hash, k)) = self.host_send.get(&node).cloned() {
                    let fl: Option<Vec<QV>> = msg
                        .iter()
                        .map(|a| match a {
                            QAtom::F(v) => Some(v.clone()),
                            _ => None,
                        })
                        .collect();
                    if k == HOST_SEND_ANY {
                        // `midiout`'s sends take the message as it
                        // arrives. The hook reads element 0 as a float (MO05, MO08): a list of floats passes whole,
                        // a bang reads 0 (MO07: the host gets no float); a symbol or a mixed message is refused.
                        match (fl, msg) {
                            (Some(f), _) if !f.is_empty() => {
                                self.push(out, QStmt::HostSend { hash, atoms: f })?
                            }
                            (_, [QAtom::Bang]) => self.push(
                                out,
                                QStmt::HostSend {
                                    hash,
                                    atoms: Vec::new(),
                                },
                            )?,
                            _ => {
                                return Err(cerr::<Diag>(n, HOST_SEND_ANY_SHAPE_REFUSAL)
                                    .id("HOST_SEND_ANY_SHAPE_REFUSAL")
                                    .code(Code::HostParameter))
                            }
                        }
                    } else {
                        // The hook reads `k` fixed float indices; a list of at
                        // least `k` floats is the same call (it reads the first `k`; quotes89 MO05 MO10), a
                        // shorter one aborts hvcc's run (MO08 MO09) and stays refused.
                        match fl {
                            Some(f) if f.len() >= k as usize => {
                                self.push(out, QStmt::HostSend { hash, atoms: f })?
                            }
                            _ => {
                                let why = match self.p.compat.rules().refusal_text() {
                                    RefusalText::Hvcc => HOST_SEND_SHAPE_REFUSAL,
                                    RefusalText::PdMode => HOST_SEND_SHAPE_REFUSAL_PD,
                                };
                                return Err(cerr::<Diag>(n, why)
                                    .id("HOST_SEND_SHAPE_REFUSAL")
                                    .code(Code::HostParameter));
                            }
                        }
                    }
                }
                // An extern PARAMETER send calls the hook first too,
                // with 1..=4 floats (n floats) or a bang (n = 0, docs/STATE-ABI.md "Host output").
                if let Some(hash) = self.param_send.get(&node).cloned() {
                    if !self.param_host_send(hash, msg, out)? {
                        let why = match self.p.compat.rules().refusal_text() {
                            RefusalText::Hvcc => PARAM_SEND_SHAPE_REFUSAL,
                            RefusalText::PdMode => PARAM_SEND_SHAPE_REFUSAL_PD,
                        };
                        return Err(cerr::<Diag>(n, why)
                            .id("PARAM_SEND_SHAPE_REFUSAL")
                            .code(Code::HostParameter));
                    }
                }
                match self.send_name.get(&node).cloned() {
                    Some(nm) => self.send_to_name(n, &nm, msg, out, depth),
                    None => Ok(()),
                }
            }
            _ => Err(cerr::<Diag>(n, QUEUE_OBJ_REFUSAL)
                .id("QUEUE_OBJ_REFUSAL")
                .code(Code::QueueClass)),
        }
    }

    /// The host output call of a parameter send (an extern one, or a `--host-send` name) for `msg`: 1..=4 floats as
    /// `n` float atoms, a bang as none (docs/STATE-ABI.md "Host output"); `Ok(false)` for any other message, which
    /// the caller refuses with its text.
    fn param_host_send(
        &mut self,
        hash: u32,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<bool, Diag> {
        let fl: Option<Vec<QV>> = msg
            .iter()
            .map(|a| match a {
                QAtom::F(v) => Some(v.clone()),
                _ => None,
            })
            .collect();
        let atoms = match (fl, msg) {
            (Some(f), _) if (1..=HOST_MAX_FLOATS as usize).contains(&f.len()) => f,
            (_, [QAtom::Bang]) => Vec::new(),
            _ => return Ok(false),
        };
        self.push(out, QStmt::HostSend { hash, atoms })?;
        Ok(true)
    }

    /// A message `msg` sent by `n` to the name `nm`: each receive of the name, in bus order (a pd-mode send
    /// switch's case, symvals.rs, is this send too).
    pub(super) fn send_to_name(
        &mut self,
        n: &Node,
        nm: &str,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A `--host-send` name: the host output hook first, then the receivers, as an extern send does
        // (docs/DESIGN-host-abi.md section 6). No extern send uses such a name (`named_host_sends`), so no send of it
        // has called the hook already.
        if let Some(hash) = self.named_send.get(nm).copied() {
            if !self.param_host_send(hash, msg, out)? {
                return Err(cerr::<Diag>(
                    n,
                    &format!("{} (`--host-send={}`)", HOST_SEND_NAMED_SHAPE_REFUSAL, nm),
                )
                .id("HOST_SEND_NAMED_SHAPE_REFUSAL"));
            }
        }
        let rs = self.bus.get(nm).cloned().unwrap_or_default();
        if self.p.compat.rules().table_model() == TableModel::Pd && self.tab_defs.contains_key(nm) {
            // Pd's bind order (docs/DESIGN-control-runtime.md, "A name bound by a table and receives"): the receivers
            // created after the table first, then the table's method, then the receivers created before it. A table
            // whose place is not known (`pd_table_bind_split`: `None`) keeps the receivers' order, and a write to it
            // is refused below.
            let split = if rs.is_empty() {
                Some(0)
            } else {
                let key = |i: usize| {
                    super::plan::pd_bind_serial(
                        self.p,
                        self.origin.get(&i).map(|o| o.0).unwrap_or(i),
                    )
                };
                super::plan::pd_table_bind_split(self.p, nm, &rs, key)
            };
            let unordered = split.is_none();
            let k = split.unwrap_or(0);
            for r in &rs[..k] {
                self.emit(*r, OutletIdx::new(0), msg, out, depth)?;
            }
            // Pd's `garray` methods (prims.rs, "Pd's `garray` method messages"): `const` fills a run-time-written
            // table's cells and `normalize` scales them, or each folds into a load-time table's contents at load; a
            // list into a run-time-written table writes its cells; any other selector into a table something reads is
            // refused by name.
            if !self.pd_garray_method_q(n, nm, msg, unordered, out)? {
                // A list sent to a table's name is Pd's `garray_list`. A list of constants
                // in the loadbang chain is folded into the table's contents (the run-time copy is taken at its first
                // run-time read, after init); any other form is refused.
                if let Some(atoms) = q_table_list_atoms(msg) {
                    if unordered {
                        return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
                    }
                    let ks: Option<Vec<f32>> = atoms.into_iter().collect();
                    let ks = match ks {
                        Some(k) if self.init_gen => k,
                        _ => return Err(cerr(n, PD_TABLIST_RUNTIME_REFUSAL)),
                    };
                    if self.tab_idx.contains_key(nm) {
                        return Err(cerr(n, PD_TABLIST_READ_REFUSAL));
                    }
                    let t = self.tab_defs.get_mut(nm).expect("table");
                    pd_garray_list(t, ks[0], &ks[1..]).map_err(|w| cerr::<Diag>(n, w))?;
                }
            }
            for r in &rs[k..] {
                self.emit(*r, OutletIdx::new(0), msg, out, depth)?;
            }
            return Ok(());
        }
        for r in rs {
            self.emit(r, OutletIdx::new(0), msg, out, depth)?;
        }
        Ok(())
    }

    /// `cBinop_onMessage` / `cBinop_k_onMessage` (HvControlBinop.c), the model's
    /// `Runtime.binop`.
    fn binop(
        &mut self,
        n: &Node,
        op: BinOp,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let pd = self.p.compat.rules().arith_rules() == ArithRules::PdArithmetic;
        let k0 = binop_arg_mode(n, op, pd)?;
        // libpd / pdlang mode evaluates with Pd's x_arithmetic.c rule (`pd_binop`).
        let op = pd_binop(op, pd);
        // In Pd every binop has its right inlet, so a list's element 1 sets f2 (`obj_list`)
        // even with nothing connected there: a pd-mode binop a list can reach keeps an f2 cell ([`Self::pd_list_in`]).
        let stateful = self.stateful.contains(&node) || (pd && self.pd_list_in(node));
        let norm;
        let msg: &[QAtom] = if pd {
            match pd_binop_qmsg(msg) {
                Some(m) => {
                    norm = m;
                    &norm
                }
                None => return Ok(()),
            }
        } else {
            msg
        };
        // libpd / pdlang mode, Pd's `binop1_bang` (x_arithmetic.c): a bang into the
        // left inlet sends `f1 op f2`; `binop1_float` stores f1 first. Only `pd_f1` binops (a bang can reach
        // them) keep the f1 cell; hvcc mode ignores the bang.
        let pdf1 = self.pd_f1.contains(&node);
        if inlet == InletIdx::new(0)
            && matches!(msg[0], QAtom::Bang)
            && self.p.compat.rules().message_rules() == MessageRules::Pd
        {
            if !pdf1 {
                return Err(cerr(
                    n,
                    "internal: a bang reached a binop's left inlet outside the pd-mode f1 set",
                ));
            }
            let c1 = self.pd_f1_cell(node);
            let f1 = self.let_(out, QE::Load(CellId::from_untyped(c1)))?;
            let k = if stateful {
                let c = self.cell(node, k0);
                self.let_(out, QE::Load(CellId::from_untyped(c)))?
            } else {
                QV::K(k0)
            };
            let r = if super::ops::pd_bang_swaps(op) {
                self.bin(n, out, op, k, f1)?
            } else {
                self.bin(n, out, op, f1, k)?
            };
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(r)], out, depth);
        }
        let f0 = match &msg[0] {
            QAtom::F(v) => v.clone(),
            _ => return Ok(()),
        };
        let second = match msg.get(1) {
            Some(QAtom::F(v)) => Some(v.clone()),
            _ => None,
        };
        if pdf1 && inlet == InletIdx::new(0) {
            let c1 = self.pd_f1_cell(node);
            self.push(out, QStmt::Store(CellId::from_untyped(c1), f0.clone()))?;
        }
        if stateful {
            let c = self.cell(node, k0);
            match inlet.index() {
                0 => {
                    if let Some(v) = second {
                        self.push(out, QStmt::Store(CellId::from_untyped(c), v))?;
                    }
                    let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                    let r = self.bin(n, out, op, f0, k)?;
                    self.emit(node, OutletIdx::new(0), &[QAtom::F(r)], out, depth)
                }
                1 => self.push(out, QStmt::Store(CellId::from_untyped(c), f0)),
                _ => Err(
                    cerr::<Diag>(n, &format!("a control binop has no inlet {}", inlet))
                        .code(Code::HvccPort),
                ),
            }
        } else {
            if inlet != InletIdx::new(0) {
                return Ok(());
            }
            let k = second.unwrap_or(QV::K(k0));
            let r = self.bin(n, out, op, f0, k)?;
            self.emit(node, OutletIdx::new(0), &[QAtom::F(r)], out, depth)
        }
    }

    /// Is `n` one of the `__slice`s a user `unpack` expands to?
    fn is_pd_unpack_part(&self, n: &Node) -> bool {
        matches!(self.origin.get(&n.index), Some((_, c)) if c == "unpack")
    }

    /// Is `n` the `__switchcase` of a user `sel` / `select` / `route` in a pd mode, which compares a float as Pd's
    /// `==` does ([`super::sim::pd_float_hit`])? The switchcases inside other objects' expansions keep their own
    /// compare.
    fn pd_float_switch(&self, n: &Node) -> bool {
        self.p.compat.rules().class_model() == ClassModel::Pd
            && matches!(self.origin.get(&n.index), Some((_, c)) if c == "sel" || c == "select" || c == "route")
    }

    /// Is `n` the `__switchcase` of the port inlet's `[route bang symbol float list]` in the pd modes' midiout text
    /// (`PD_LIB_MIDIOUT`), which stands for Pd's float inlet (`floatinlet_new`, src/m_obj.c at f009fd8d)? Any other
    /// `route` of the same text keeps Pd's `route` rule.
    fn pd_float_inlet_route(&self, n: &Node) -> bool {
        self.p.compat.rules().class_model() == ClassModel::Pd
            && matches!(self.origin.get(&n.index), Some((_, c)) if c == "midiout")
            && n.args.len() == PD_FLOAT_INLET_CASES.len()
            && n.args
                .iter()
                .zip(PD_FLOAT_INLET_CASES)
                .all(|(a, c)| matches!(a, Arg::Sym(s) if s == c))
    }

    /// Case outlet `i` of the `__switchcase` `n` of a symbol `route` sends `msg` through its `__slice`, passed by:
    /// `msg` is what Pd's outlet sends.
    fn pd_route_case_q(
        &mut self,
        n: &Node,
        i: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let dsts = self
            .out
            .get(&(n.index, OutletIdx::new(i)))
            .cloned()
            .unwrap_or_default();
        for (d, _) in dsts {
            if self.node(d)?.name != super::HV_SLICE {
                return Err(cerr(
                    n,
                    "a `route` case outlet without its `__slice` (internal)",
                ));
            }
            self.emit(d, OutletIdx::new(0), msg, out, depth + 1)?;
        }
        Ok(())
    }

    /// The generated `cSwitchcase_*_onMessage` (ControlSwitchcase.get_C_impl).
    fn switchcase(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let route = n.name.ends_with(" route");
        // A list into a pd-mode `sel` / `select` is its first atom, the empty list a bang ([`pd_sel_list_q`]);
        // `route` keeps its own list rule (it has a list method).
        let sel_list;
        let msg = match (!route && self.p.compat.rules().message_rules() == MessageRules::Pd)
            .then(|| self.origin.get(&n.index))
            .flatten()
        {
            Some((_, c)) if c == "sel" || c == "select" => {
                match pd_sel_list_q(msg, n.args.len() >= 2) {
                    Some(m) => {
                        sel_list = m;
                        &sel_list[..]
                    }
                    None => msg,
                }
            }
            _ => msg,
        };
        if route && self.pd_float_inlet_route(n) {
            if let Some(i) = pd_float_inlet_list_case(n, msg) {
                return self.pd_route_case_q(n, i, msg, out, depth);
            }
        }
        // A `list` message into a pd-mode user `route` of float cases is Pd's `route_list` on its atoms
        // (`Sim::prim`'s rule): the empty list is rejected as a bang, and a list whose first atom is a float is
        // matched as that float list is.
        let route_list;
        let msg = match msg {
            [QAtom::Sym(s), rest @ ..]
                if route
                    && s == "list"
                    && self.pd_float_switch(n)
                    && matches!(n.args.first(), Some(Arg::Num(_)))
                    && matches!(rest.first(), None | Some(QAtom::F(_))) =>
            {
                if rest.is_empty() {
                    return self.emit(
                        n.index,
                        OutletIdx::new(n.args.len()),
                        &[QAtom::Bang],
                        out,
                        depth,
                    );
                }
                route_list = rest.to_vec();
                &route_list[..]
            }
            _ => msg,
        };
        // libpd / pdlang mode: Pd's `route` on a symbol message or a run-time selector (symvals.rs); `sel` has no
        // method for a run-time selector.
        if self.p.compat.rules().message_rules() == MessageRules::Pd {
            if route {
                if self.pd_route_sym(n, msg, out, depth)? {
                    return Ok(());
                }
            } else if matches!(msg[0], QAtom::Id(_)) {
                return Err(cerr::<Diag>(n, PD_SEL_ANY_REFUSAL).code(Code::RuntimeSymbol));
            } else if matches!(msg[0], QAtom::Bang)
                && matches!(self.origin.get(&n.index), Some((_, c)) if c == "sel" || c == "select")
            {
                // Pd's `select` has no bang method: its post, and nothing is sent (hvcc's switchcase sends a bang
                // out of the reject outlet).
                return self.push(out, pd_sel_bang_qpost());
            } else if let QAtom::Sym(s) = &msg[0] {
                // Any other selector but `float`, `symbol` and `list`: Pd's `select: no method for '<sel>'` post,
                // and nothing is sent (hvcc's switchcase compares the selector's hash).
                if !pd_sel_has_method(s)
                    && matches!(self.origin.get(&n.index), Some((_, c)) if c == "sel" || c == "select")
                {
                    return self.push(out, pd_sel_nomethod_qpost(s));
                }
            }
        }
        let pd = self.p.compat.rules().message_rules() == MessageRules::Pd;
        if pd && matches!(&msg[0], QAtom::Sym(s) if s == "symbol") {
            // A `symbol` message into a pd-mode `del` / `swap` (no symbol, list or anything method): Pd's post, and
            // nothing is sent.
            if let Some(class) = self
                .origin
                .get(&n.index)
                .and_then(|(_, c)| super::prims::pd_no_symbol_class(c))
            {
                let atoms = super::prims::pd_nomethod_words(class, "symbol")
                    .into_iter()
                    .map(QAtom::Sym)
                    .collect();
                return self.push(
                    out,
                    QStmt::Print {
                        label: "error".to_string(),
                        atoms,
                    },
                );
            }
            // A bare `symbol` is the empty symbol (`pd_typedmess`).
            if msg.len() == 1 {
                let m = [msg[0].clone(), QAtom::Sym(String::new())];
                return self.switch_at(n, &m, 1, route, out, depth);
            }
            return self.switch_at(n, msg, 1, route, out, depth);
        }
        // The pd modes switch on element 0 otherwise: a float is a float, whatever its bits.
        if pd && !matches!(msg[0], QAtom::Id(_)) {
            // A run-time float then a run-time symbol into `route`: a matched case sends the symbol as the
            // selector (`route_list`'s `outlet_anything`), which the queue does not lower.
            if route
                && matches!(msg[0], QAtom::F(QV::L(_)))
                && matches!(msg.get(1), Some(QAtom::Id(_)))
            {
                return Err(cerr::<Diag>(n, QUEUE_SYMID_ROUTE_REFUSAL).code(Code::QueueClass));
            }
            return self.switch_at(n, msg, 0, route, out, depth);
        }
        let hsym = hv_hash_str(SYMBOL_HASH_NOTE);
        match &msg[0] {
            QAtom::F(QV::L(_)) => {
                // msgIndex = 1 iff element 0 hashes to "symbol": a float whose bits are
                // that hash (8.0519e-35) at run time.
                let v = match &msg[0] {
                    QAtom::F(v) => v.clone(),
                    _ => unreachable!(),
                };
                // len 1: hvcc reads past the message (UB): nothing is sent
                let a = self.arm(out, |s, a| {
                    if msg.len() > 1 {
                        s.switch_at(n, msg, 1, route, a, depth)?;
                    }
                    Ok(())
                })?;
                let b = self.arm(out, |s, b| s.switch_at(n, msg, 0, route, b, depth))?;
                self.push(out, QStmt::If(QCond::BitsEq(v, hsym), a, b))
            }
            // hvcc mode: a host's symbol element (DESIGN-host-abi.md section 2): msgIndex = 1 iff it is `symbol`,
            // compared as its id (one id per string).
            QAtom::Id(v) if self.p.compat.rules().message_rules() == MessageRules::Hvcc => {
                let v = v.clone();
                let ks = (self.syms.intern(SYMBOL_HASH_NOTE) as f32).to_bits();
                let mut a = Vec::new();
                if msg.len() > 1 {
                    self.switch_at(n, msg, 1, route, &mut a, depth)?;
                }
                let mut b = Vec::new();
                self.switch_at(n, msg, 0, route, &mut b, depth)?;
                self.push(out, QStmt::If(QCond::BitsEq(v, ks), a, b))
            }
            QAtom::Id(_) => Err(cerr::<Diag>(n, QUEUE_SYMID_REFUSAL).code(Code::QueueClass)),
            first => {
                let h0 = match first {
                    QAtom::Bang => 0xFFFF_FFFF,
                    QAtom::Sym(s) => hv_hash_str(s),
                    QAtom::F(QV::K(v)) => v.to_bits(),
                    QAtom::F(QV::L(_)) | QAtom::Id(_) => unreachable!(),
                };
                let idx = if h0 == hsym { 1 } else { 0 };
                if idx >= msg.len() {
                    return Err(cerr::<Diag>(n, super::prims::SWITCH_LONE_SYMBOL_REFUSAL)
                        .code(Code::HvccUndefined));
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
    ) -> Result<(), Diag> {
        let node = n.index;
        if route
            && idx == 0
            && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "float")
            && msg.len() == 1
            && matches!(msg[0], QAtom::F(_))
        {
            let w = vec![QAtom::Sym("float".to_string()), msg[0].clone()];
            return self.emit(node, OutletIdx::new(0), &w, out, depth);
        }
        let k = n.args.len();
        let hashes: Vec<u32> = n
            .args
            .iter()
            .map(|a| case_hash(n, a))
            .collect::<Result<_, _>>()?;
        match &msg[idx] {
            // hvcc mode's `route` of symbol cases compares a host's symbol element by its id (`sel_id`), as
            // hvcc's switchcase compares the element's hash with each case's
            QAtom::Id(_)
                if route
                    && (self.p.compat.rules().message_rules() == MessageRules::Pd
                        || !n.args.iter().all(|a| matches!(a, Arg::Sym(_)))) =>
            {
                Err(cerr::<Diag>(n, QUEUE_SYMID_ROUTE_REFUSAL).code(Code::QueueClass))
            }
            QAtom::Id(v) => self.sel_id(n, msg, &v.clone(), out, depth),
            QAtom::F(QV::L(l)) => {
                // run time: the first case whose hash equals the float's bits; a case no value the float can take
                // has those bits is not generated ([`qrange`]). A pd-mode user box compares as libpd's `==` does
                // ([`QSim::pd_float_switch`]): a zero case is `!(v != 0.0f)`, true for both zeros, any other float
                // case has one bit pattern `==` to it (a NaN case is refused), a symbol box's case is never tested,
                // and a NaN takes the first case: that test is `!(v < c || v > c)`, unless the value cannot be a NaN
                let v = QV::L(*l);
                let r = self.rng_v(out, &v);
                let pd = self.pd_float_switch(n);
                let pd_cases = super::sim::pd_float_cases(n);
                let may_nan = !r.excludes_bits(f32::NAN.to_bits());
                let mut chain =
                    self.arm(out, |s, c| s.emit(node, OutletIdx::new(k), msg, c, depth))?;
                for i in (0..k).rev() {
                    let bits = match pd_cases[i] {
                        _ if !pd => hashes[i],
                        Some(c) => c.to_bits(),
                        None => continue,
                    };
                    let nan_first = pd && i == 0 && may_nan;
                    if !nan_first && r.varies() && r.excludes_bits(bits) {
                        continue;
                    }
                    let a = self.arm(out, |s, a| s.emit(node, OutletIdx::new(i), msg, a, depth))?;
                    chain = if nan_first {
                        let c = QV::K(f32::from_bits(bits));
                        let lt = self.let_(out, QE::Bin(super::BinOp::Lt, v.clone(), c.clone()))?;
                        let gt = self.let_(out, QE::Bin(super::BinOp::Gt, v.clone(), c))?;
                        let ne = self.let_(out, QE::Bin(super::BinOp::LogOr, lt, gt))?;
                        vec![QStmt::If(QCond::NonZero(ne), chain, a)]
                    } else if pd && f32::from_bits(bits) == 0.0 {
                        vec![QStmt::If(QCond::NonZero(v.clone()), chain, a)]
                    } else {
                        vec![QStmt::If(QCond::BitsEq(v.clone(), bits), a, chain)]
                    };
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
                    QAtom::F(QV::L(_)) | QAtom::Id(_) => unreachable!(),
                };
                // A pd-mode user box compares a float as libpd's `==` does ([`QSim::pd_float_switch`]); the pd
                // modes' other switchcases compare a float with the float cases only.
                if let (true, QAtom::F(QV::K(x))) = (self.pd_float_switch(n), a) {
                    let hit = super::sim::pd_float_hit(n, *x);
                    return self.emit(node, OutletIdx::new(hit.unwrap_or(k)), msg, out, depth);
                }
                let float_key = self.p.compat.rules().message_rules() == MessageRules::Pd
                    && matches!(a, QAtom::F(_));
                for (i, hc) in hashes.iter().enumerate() {
                    if float_key && matches!(n.args[i], Arg::Sym(_)) {
                        continue;
                    }
                    if *hc == h {
                        return self.emit(node, OutletIdx::new(i), msg, out, depth);
                    }
                }
                self.emit(node, OutletIdx::new(k), msg, out, depth)
            }
        }
    }

    /// A message into a pd-mode control `line` ([`PD_LINE`], cells from `c`;
    /// `pdctlline.rs`). Inlet 0: a float is `line_float`; `stop` is `line_stop`; `set f` is `line_set` (`A_FLOAT`:
    /// without a float Pd reports "bad arguments", no call); a list (or `list` / `float` selector) of two or more atoms is `obj_list` (`m_obj.c`): atom 1
    /// into inlet 1, atom 2 into inlet 2, then atom 0 (a float) into `line_float`; a bang, an empty list, a symbol
    /// first atom or another selector has no method (Pd prints an error and nothing changes). Inlet 1: a float is
    /// `line_ft1`; inlet 2: a float stores the grain (a float inlet); anything else there is ignored (Pd's inlet
    /// error). Inlet 3 is the clock: `line_tick`.
    #[allow(clippy::too_many_arguments)]
    fn pd_line_msg(
        &mut self,
        n: &Node,
        node: usize,
        c: u32,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let one_f = |m: &[QAtom]| -> Option<QV> {
            match m {
                [QAtom::F(v)] => Some(v.clone()),
                [QAtom::Sym(s), QAtom::F(v)] if s == "list" || s == "float" => Some(v.clone()),
                _ => None,
            }
        };
        match inlet.index() {
            0 => {
                let atoms: &[QAtom] = match msg {
                    // `ft1` sent by name into the left inlet is `line_ft1` (`super::msg::pd_inlet_method`: a float
                    // first argument is the ramp time; no argument or a symbol one is Pd's "bad arguments" post, no
                    // call).
                    [QAtom::Sym(s), rest @ ..] if s == "ft1" => {
                        let v = match rest.first() {
                            Some(QAtom::F(v)) => v.clone(),
                            _ => {
                                let post = QStmt::Print {
                                    label: "error".to_string(),
                                    atoms: super::msg::pd_badarg_words("line", "ft1")
                                        .into_iter()
                                        .map(QAtom::Sym)
                                        .collect(),
                                };
                                return self.push(out, post);
                            }
                        };
                        return self.pd_line_msg(
                            n,
                            node,
                            c,
                            InletIdx::new(1),
                            &[QAtom::F(v)],
                            out,
                            depth,
                        );
                    }
                    [QAtom::Sym(s), ..] if s == "stop" => {
                        self.push(out, QStmt::PdLineStop(CellId::from_untyped(c)))?;
                        return self.emit(
                            node,
                            OutletIdx::new(1),
                            &[QAtom::Sym("clear".into())],
                            out,
                            depth,
                        );
                    }
                    [QAtom::Sym(s), rest @ ..] if s == "set" => {
                        // `line_set` is `A_FLOAT`: no argument (or a symbol) is Pd's "bad arguments", no call.
                        let v = match rest.first() {
                            Some(QAtom::F(v)) => v.clone(),
                            _ => return Ok(()),
                        };
                        self.emit(
                            node,
                            OutletIdx::new(1),
                            &[QAtom::Sym("clear".into())],
                            out,
                            depth,
                        )?;
                        self.push(
                            out,
                            QStmt::Store(CellId::from_untyped(c + PL_TARGET), v.clone()),
                        )?;
                        return self.push(out, QStmt::Store(CellId::from_untyped(c + PL_SET), v));
                    }
                    [QAtom::Sym(s), rest @ ..] if s == "list" || s == "float" => rest,
                    [QAtom::F(_), ..] => msg,
                    _ => return Ok(()),
                };
                if atoms.len() >= 2 {
                    self.pd_line_msg(n, node, c, InletIdx::new(1), &atoms[1..2], out, depth)?;
                    if atoms.len() >= 3 {
                        self.pd_line_msg(n, node, c, InletIdx::new(2), &atoms[2..3], out, depth)?;
                    }
                }
                match atoms.first() {
                    Some(QAtom::F(f)) => self.pd_line_float(node, c, f.clone(), out, depth),
                    _ => Ok(()),
                }
            }
            1 => match one_f(msg) {
                Some(v) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c + PL_IN1), v))?;
                    self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c + PL_GOT), QV::K(1.0)),
                    )
                }
                None => Ok(()),
            },
            2 => match one_f(msg) {
                Some(v) => self.push(out, QStmt::Store(CellId::from_untyped(c + PL_GRAIN), v)),
                None => Ok(()),
            },
            3 => {
                // line_tick: done -> targetval; else the value at now, then clock_delay(min(grain, msectogo)) with
                // msectogo taken before the output (`0x1ab6`) and the grain after it (`0x1af4`).
                let done = self.let_(out, QE::PdLineDone(CellId::from_untyped(c)))?;
                let mut a = Vec::new();
                let t = self.let_(&mut a, QE::Load(CellId::from_untyped(c + PL_TARGET)))?;
                self.emit(node, OutletIdx::new(0), &[QAtom::F(t)], &mut a, depth)?;
                let mut b = Vec::new();
                let go = self.let_(&mut b, QE::PdLineGo(CellId::from_untyped(c)))?;
                let v = self.let_(&mut b, QE::PdLineVal(CellId::from_untyped(c)))?;
                self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], &mut b, depth)?;
                self.pd_line_arm(node, c, go, &mut b, depth)?;
                self.push(out, QStmt::If(QCond::NonZero(done), a, b))
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`line` has no inlet {}", inlet)).code(Code::HvccPort))
            }
        }
    }

    /// `line_float(f)` (`0x1fa0`) on a pd-mode control `line`.
    fn pd_line_float(
        &mut self,
        node: usize,
        c: u32,
        f: QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // x_gotinlet && x_in1 > 0 (x_gotinlet is 0.0 / 1.0)
        let got = self.let_(out, QE::Load(CellId::from_untyped(c + PL_GOT)))?;
        let in1 = self.let_(out, QE::Load(CellId::from_untyped(c + PL_IN1)))?;
        let pos = self.let_(out, QE::Bin(BinOp::Gt, in1, QV::K(0.0)))?;
        let ramp = self.let_(out, QE::Bin(BinOp::Mul, got, pos))?;
        // A ramp: the state, the output (targetval if already over, else the value at now = setval), the slope's
        // 1 / (targettime - now), then clock_delay(min(grain, x_in1)), then x_gotinlet = 0.
        let mut a = Vec::new();
        self.push(
            &mut a,
            QStmt::PdLineRamp {
                cell: CellId::from_untyped(c),
                f: f.clone(),
            },
        )?;
        let done = self.let_(&mut a, QE::PdLineDone(CellId::from_untyped(c)))?;
        let mut a1 = Vec::new();
        let t = self.let_(&mut a1, QE::Load(CellId::from_untyped(c + PL_TARGET)))?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(t)], &mut a1, depth)?;
        let mut a2 = Vec::new();
        let v = self.let_(&mut a2, QE::PdLineVal(CellId::from_untyped(c)))?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], &mut a2, depth)?;
        self.push(&mut a, QStmt::If(QCond::NonZero(done), a1, a2))?;
        self.push(&mut a, QStmt::PdLineInv(CellId::from_untyped(c)))?;
        let i1 = self.let_(&mut a, QE::Load(CellId::from_untyped(c + PL_IN1)))?;
        self.pd_line_arm(node, c, i1, &mut a, depth)?;
        self.push(
            &mut a,
            QStmt::Store(CellId::from_untyped(c + PL_GOT), QV::K(0.0)),
        )?;
        // A jump: clock_unset, setval = targetval = f, the output, x_gotinlet = 0.
        let mut b = Vec::new();
        self.emit(
            node,
            OutletIdx::new(1),
            &[QAtom::Sym("clear".into())],
            &mut b,
            depth,
        )?;
        self.push(
            &mut b,
            QStmt::Store(CellId::from_untyped(c + PL_SET), f.clone()),
        )?;
        self.push(
            &mut b,
            QStmt::Store(CellId::from_untyped(c + PL_TARGET), f.clone()),
        )?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(f)], &mut b, depth)?;
        self.push(
            &mut b,
            QStmt::Store(CellId::from_untyped(c + PL_GOT), QV::K(0.0)),
        )?;
        self.push(out, QStmt::If(QCond::NonZero(ramp), a, b))
    }

    /// `if (x_grain <= 0) x_grain = 20; clock_delay(x_grain < ms ? x_grain: ms)` (`minsd`,
    /// [`BinOp::PdMin`] with the grain as its left operand, so a NaN ms gives the ms): the ms into the clock's inlet 1,
    /// then `clear` and a bang into its inlet 0 (one pending tick).
    fn pd_line_arm(
        &mut self,
        node: usize,
        c: u32,
        ms: QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let g = self.let_(out, QE::Load(CellId::from_untyped(c + PL_GRAIN)))?;
        let le = self.let_(out, QE::Bin(BinOp::Lte, g, QV::K(0.0)))?;
        let mut fix = Vec::new();
        self.push(
            &mut fix,
            QStmt::Store(CellId::from_untyped(c + PL_GRAIN), QV::K(20.0)),
        )?;
        self.push(out, QStmt::If(QCond::NonZero(le), fix, Vec::new()))?;
        let g = self.let_(out, QE::Load(CellId::from_untyped(c + PL_GRAIN)))?;
        let d = self.let_(out, QE::Bin(BinOp::PdMin, g, ms))?;
        self.emit(node, OutletIdx::new(2), &[QAtom::F(d)], out, depth)?;
        self.emit(
            node,
            OutletIdx::new(1),
            &[QAtom::Sym("clear".into())],
            out,
            depth,
        )?;
        self.emit(node, OutletIdx::new(1), &[QAtom::Bang], out, depth)
    }

    /// `cDelay_onMessage` (HvControlDelay.c:25-83).
    fn delay(
        &mut self,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let d = match self.delay_of.get(&n.index) {
            Some(d) => *d,
            None => return Err(cerr(n, "unknown __delay (internal)")),
        };
        if self.pd_pipe.contains(&d) {
            return self.pd_pipe_msg(n, d, inlet, msg, out);
        }
        match inlet.index() {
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
                        let unit = self.delays[d as usize].unit as f64;
                        if !ms.is_finite() || (ms.max(0.0) as f64) * unit * 192.0 >= 4294967296.0 {
                            return Err(cerr::<Diag>(n, QUEUE_PERIOD_REFUSAL)
                                .id("QUEUE_PERIOD_REFUSAL")
                                .code(Code::HvccUndefined));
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
                            return Err(cerr::<Diag>(n, QUEUE_PERIOD_REFUSAL)
                                .id("QUEUE_PERIOD_REFUSAL")
                                .code(Code::HvccUndefined));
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
            _ => Err(
                cerr::<Diag>(n, &format!("`__delay` has no inlet {}", inlet)).code(Code::HvccPort),
            ),
        }
    }

    /// A message into a pd-mode `pipe` (one float slot; Pd 0.56-5 `x_time.c`).
    /// The slot's stored float is the state cell of the `__delay` node (init 0, `pipe_new` `:459-464`).
    /// Inlet 0: a bang is `pipe_list` with no atoms (`pd_defaultbang`, `m_class.c:303-308`): the stored float is
    /// scheduled. A float, or a list whose atoms are all floats, stores atom 0 (`:580-598`); a second atom sets the
    /// delay first (`:573-578`); the stored float is scheduled. `flush` / `clear` as hvcc's (`:618-631`; a flush
    /// with more than one pending message is refused by `build_queue`). Inlet 1 is a float inlet (`:511`,
    /// `m_obj.c:247`): a float sets the ms; anything else is an error in Pd and changes nothing.
    fn pd_pipe_msg(
        &mut self,
        n: &Node,
        d: u32,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let set_ms = |s: &mut Self, out: &mut Vec<QStmt>, v: &QV| -> Result<(), Diag> {
            if let QV::K(ms) = v {
                if !ms.is_finite() || (ms.max(0.0) as f64) * 192.0 >= 4294967296.0 {
                    return Err(cerr::<Diag>(n, QUEUE_PERIOD_REFUSAL)
                        .id("QUEUE_PERIOD_REFUSAL")
                        .code(Code::HvccUndefined));
                }
            }
            s.push(
                out,
                QStmt::SetMs {
                    delay: d,
                    ms: v.clone(),
                },
            )
        };
        match inlet.index() {
            0 => {
                let c = self.cell(n.index, 0.0);
                let v = match msg {
                    [QAtom::Sym(s)] if s == "flush" => {
                        self.delays[d as usize].flushed = true;
                        return self.push(out, QStmt::Flush(d));
                    }
                    [QAtom::Sym(s)] if s == "clear" => return self.push(out, QStmt::Clear(d)),
                    [QAtom::Bang] => self.let_(out, QE::Load(CellId::from_untyped(c)))?,
                    [QAtom::F(a), rest @ ..] if rest.iter().all(|x| matches!(x, QAtom::F(_))) => {
                        if let Some(QAtom::F(ms)) = rest.first() {
                            set_ms(self, out, ms)?;
                        }
                        self.push(out, QStmt::Store(CellId::from_untyped(c), a.clone()))?;
                        a.clone()
                    }
                    _ => {
                        return Err(cerr::<Diag>(n, PD_PIPE_MSG_REFUSAL)
                            .id("PD_PIPE_MSG_REFUSAL")
                            .code(Code::NoMethod))
                    }
                };
                let one = [QAtom::F(v)];
                let (t, pay) = self.target(d, &one)?;
                self.push(
                    out,
                    QStmt::Sched {
                        delay: d,
                        target: t,
                        pay,
                    },
                )
            }
            1 => match msg {
                [QAtom::F(v)] => set_ms(self, out, v),
                _ => Ok(()),
            },
            _ => {
                Err(cerr::<Diag>(n, &format!("`pipe` has no inlet {}", inlet)).code(Code::HvccPort))
            }
        }
    }
}

/// Upper bound of pending messages per delay through `body` (sound: a Clear /
/// Flush empties, a Sched adds one, an If takes the larger arm).
/// It gives up past `cap` pending on one delay (64 in hvcc mode; [`super::pend_walk_cap_pd`] in pd modes, where
/// a timed bound up to the pool cap (`--max-pending-messages`) plus one body's schedules must not trip it).
pub(super) fn pend_walk_cap(
    p: &[QTarget],
    body: &[QStmt],
    st: &mut Vec<u32>,
    hi: &mut Vec<u32>,
    depth: usize,
    cap: u32,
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
                if st[d] > cap {
                    return Err(());
                }
            }
            QStmt::Clear(d) => st[*d as usize] = 0,
            QStmt::Flush(d) => {
                for _ in 0..HV_DELAY_SLOTS {
                    for t in p.iter().filter(|t| t.delay == Some(*d)) {
                        pend_walk_cap(p, &t.body, st, hi, depth + 1, cap)?;
                    }
                }
                st[*d as usize] = 0;
            }
            QStmt::If(_, a, b) => {
                let mut sa = st.clone();
                let mut sb = st.clone();
                pend_walk_cap(p, a, &mut sa, hi, depth, cap)?;
                pend_walk_cap(p, b, &mut sb, hi, depth, cap)?;
                for i in 0..st.len() {
                    st[i] = sa[i].max(sb[i]);
                }
            }
            // Each outlet arm of an external's call runs at most once: a branch that may or may not happen.
            QStmt::ExtCall { arms, .. } => {
                for a in arms {
                    let mut sa = st.clone();
                    pend_walk_cap(p, &a.body, &mut sa, hi, depth, cap)?;
                    for i in 0..st.len() {
                        st[i] = st[i].max(sa[i]);
                    }
                }
            }
            // A loop body the pending-slot bound accepts (`bounds::bounds_loop_refusal`, the one-slot rule) leaves
            // after any number of iterations at most what one iteration leaves, or, run zero times, what was there:
            // walked once, as a branch that may or may not happen.
            QStmt::Loop { body, .. } => {
                let mut sl = st.clone();
                pend_walk_cap(p, body, &mut sl, hi, depth, cap)?;
                for i in 0..st.len() {
                    st[i] = st[i].max(sl[i]);
                }
            }
            // A procedure's body runs once, walked with its `CallSelf`s stepped over. Under the one-slot rule each
            // nested run clears a delay before it schedules it, so it leaves at most one message of each delay it
            // schedules: after the procedure each holds at most the walk's count or one.
            QStmt::Reentrant { body, .. } => {
                pend_walk_cap(p, body, st, hi, depth, cap)?;
                let mut ds = Vec::new();
                sched_delays(body, &mut ds);
                for d in ds {
                    let d = d as usize;
                    st[d] = st[d].max(1);
                    hi[d] = hi[d].max(1);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The delays `body` (through `If` arms, loops, procedures and external arms) schedules on.
fn sched_delays(body: &[QStmt], out: &mut Vec<u32>) {
    for s in body {
        match s {
            QStmt::Sched { delay, .. } if !out.contains(delay) => out.push(*delay),
            QStmt::If(_, a, b) => {
                sched_delays(a, out);
                sched_delays(b, out);
            }
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => sched_delays(body, out),
            QStmt::ExtCall { arms, .. } => arms.iter().for_each(|a| sched_delays(&a.body, out)),
            _ => {}
        }
    }
}

/// A message into a pd-mode binop as Pd's binop methods see it (`binop1_bang` /
/// `binop1_float`, `pd_defaultlist` -> `obj_list`): `list a b ..` is the list `a b ..` (an empty one a bang), `float
/// a ..` the float `a` (no f2), `bang ..` a bang. None = Pd sends nothing (a list or float whose first atom is a
/// symbol: "no method for symbol" / a bad float arg).
pub(super) fn pd_binop_qmsg(msg: &[QAtom]) -> Option<Vec<QAtom>> {
    match msg.first() {
        Some(QAtom::Sym(s)) if s == "list" => match msg.get(1) {
            None => Some(vec![QAtom::Bang]),
            Some(QAtom::F(_)) => Some(msg[1..].to_vec()),
            _ => None,
        },
        Some(QAtom::Sym(s)) if s == "float" => match msg.get(1) {
            Some(QAtom::F(v)) => Some(vec![QAtom::F(v.clone())]),
            None => Some(vec![QAtom::F(QV::K(0.0))]),
            _ => None,
        },
        Some(QAtom::Sym(s)) if s == "bang" => Some(vec![QAtom::Bang]),
        None => None,
        _ => Some(msg.to_vec()),
    }
}

/// The run-time form of [`super::sim::pd_trigger_msg`]: a `float` message into a libpd / pdlang-mode `[trigger]`
/// is `trigger_float` of its first argument, 0 without one (`pd_typedmess`, src/m_class.c lines 1015-1031).
pub(super) fn pd_trigger_qmsg(msg: &[QAtom]) -> std::borrow::Cow<'_, [QAtom]> {
    match msg {
        [QAtom::Sym(s)] if s == "float" => vec![QAtom::F(QV::K(0.0))].into(),
        [QAtom::Sym(s), QAtom::F(v), ..] if s == "float" => vec![QAtom::F(v.clone())].into(),
        _ => msg.into(),
    }
}

/// The run-time form of [`super::sim::pd_trigger_f`]: what a libpd / pdlang-mode
/// `[trigger]`'s `f` outlet sends for `msg` (`None`: nothing, Pd's `trigger_anything`).
pub(super) fn pd_trigger_qf(msg: &[QAtom]) -> Option<QV> {
    let first_f = |rest: &[QAtom]| match rest.first() {
        Some(QAtom::F(v)) => v.clone(),
        _ => QV::K(0.0),
    };
    match msg.first() {
        None | Some(QAtom::Bang) => Some(QV::K(0.0)),
        Some(QAtom::F(v)) => Some(v.clone()),
        Some(QAtom::Sym(s)) => match s.as_str() {
            "bang" | "symbol" => Some(QV::K(0.0)),
            "list" | "float" => Some(first_f(&msg[1..])),
            _ => None,
        },
        // A run-time selector is refused before it reaches a trigger (takes_sym_id).
        Some(QAtom::Id(_)) => None,
    }
}

/// The run-time form of [`super::sim::pd_trigger_l`]: what a libpd / pdlang-mode `[trigger]`'s `l` outlet does
/// with `msg` (src/x_connective.c `trigger_list` / `trigger_anything`): the list a `[list <atoms>(` box sends for
/// the atoms `trigger_list` takes ([`pd_box_list`]), or Pd's post for another selector.
pub(super) fn pd_trigger_ql(msg: &[QAtom]) -> PdTrigL<QAtom> {
    let atoms = match msg {
        [] | [QAtom::Bang, ..] => Vec::new(),
        [QAtom::F(_), ..] => msg.to_vec(),
        [QAtom::Sym(s), rest @ ..] => match s.as_str() {
            "bang" => Vec::new(),
            "list" => rest.to_vec(),
            // `pd_typedmess` (src/m_class.c lines 1015-1062): `float` with no argument is 0; `symbol` without a
            // symbol argument the empty symbol.
            "float" => match rest.first() {
                None => vec![QAtom::F(QV::K(0.0))],
                Some(QAtom::F(v)) => vec![QAtom::F(v.clone())],
                Some(_) => return PdTrigL::BadArg,
            },
            "symbol" => match rest.first() {
                Some(x @ (QAtom::Sym(_) | QAtom::Id(_))) => vec![x.clone()],
                _ => vec![QAtom::Sym(String::new())],
            },
            _ => return PdTrigL::Generic,
        },
        // A run-time selector: `trigger_anything` (the queue refuses it before the casts, `send_flow`).
        [QAtom::Id(_), ..] => return PdTrigL::Generic,
    };
    let mut m = vec![QAtom::Sym("list".to_string())];
    m.extend(atoms);
    PdTrigL::List(pd_box_list(m))
}

/// A message into a built `array` box that is neither a bang nor a float (inlet 0), nor a
/// float (a range operation's count inlet 1): a symbol, another selector, or a list Pd spreads over the inlets.
pub(crate) const PD_ARRAY_MSG_REFUSAL: &str =
    "a message other than a bang or a float into inlet 0, or a float into the count inlet 1 (a symbol, another \
     selector, or a list of several atoms that Pd spreads over the inlets)";

impl<'a> QSim<'a> {
    /// Register a constant table of the plan under `key` (a name no patch table can have) and its index.
    pub(super) fn pd_array_table(&mut self, key: String, data: Vec<f32>) -> u32 {
        if let Some(i) = self.tab_idx.get(&key) {
            return *i;
        }
        let i = self.tables.len() as u32;
        self.tables.push(data);
        self.tab_idx.insert(key, i);
        i
    }

    /// The clamped index of raw cell `raw` into scratch cell `t`, then its value: the onset (`count =
    /// false`: `(int) x_onset` clamped to 0 .. len, 0 for NaN and every value outside the int range) or the count's
    /// class (`count = true`: `len` for `x_n < 0`, else `(int) x_n` cut at `len`, 0 for NaN and outside the int range).
    fn pd_array_index(
        &mut self,
        out: &mut Vec<QStmt>,
        raw: u32,
        t: u32,
        len: usize,
        count: bool,
    ) -> Result<QV, Diag> {
        let r = self.let_(out, QE::Load(CellId::from_untyped(raw)))?;
        self.push(out, QStmt::Store(CellId::from_untyped(t), QV::K(0.0)))?;
        let mut inr = Vec::new();
        let lt = self.let_(&mut inr, QE::Bin(BinOp::Lt, r.clone(), QV::K(2147483648.0)))?;
        let mut cut = Vec::new();
        let fl = self.let_(&mut cut, QE::Floor(r.clone()))?;
        let m = self.let_(&mut cut, QE::Bin(BinOp::Min, fl, QV::K(len as f32)))?;
        self.push(&mut cut, QStmt::Store(CellId::from_untyped(t), m))?;
        self.push(&mut inr, QStmt::If(QCond::NonZero(lt), cut, Vec::new()))?;
        if count {
            let neg = self.let_(out, QE::Bin(BinOp::Lt, r, QV::K(0.0)))?;
            let all = vec![QStmt::Store(CellId::from_untyped(t), QV::K(len as f32))];
            self.nstmt += 1;
            self.push(out, QStmt::If(QCond::NonZero(neg), all, inr))?;
        } else {
            let ge = self.let_(out, QE::Bin(BinOp::Gte, r, QV::K(0.0)))?;
            self.push(out, QStmt::If(QCond::NonZero(ge), inr, Vec::new()))?;
        }
        self.let_(out, QE::Load(CellId::from_untyped(t)))
    }

    /// A message into a libpd / pdlang-mode `array` box (Pd 0.56-5
    /// x_array.c), its shape checked first (`pd_array_spec`). `array define`: a bang (its outlet is unconnected) does
    /// nothing; any other message is refused. `array size`: a bang outputs the table's length; a float (a resize) is
    /// refused. A range operation (`sum`, `get`, `max`, `min`): a bang runs it, a float into inlet 0 sets `x_onset`
    /// first, a float into inlet 1 sets `x_n`; then `array_rangeop_getrange`'s onset and count select the result.
    /// The table is read-only, so each result is a constant: folded when the onset and count are compile-time ones,
    /// else read from a constant table of the plan indexed by the clamped onset and / or count class (computed into
    /// the box's scratch cells). `array max` / `min` output the index (outlet 1) before the value (outlet 0).
    /// A box a constant `symbol` into its table-name inlet can re-target ([`pd_array_specs`]) dispatches on its
    /// current-table cell ([`QSim::pd_array_name_q`] stores it).
    pub(super) fn pd_array_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (specs, odyn, cdyn) = match self.arr_spec.get(&node) {
            Some(s) => s.clone(),
            None => (
                pd_array_specs(self.p, n).map_err(|w| super::coded_as(cerr(n, w.text()), &w))?,
                pd_array_onset_dyn(self.p, n),
                pd_array_count_dyn(self.p, n),
            ),
        };
        // A box a name reaches at run time: its tables are the ones the queue's id range names (built once).
        let (specs, odyn, cdyn) =
            if !self.arr_rt.contains_key(&node) && super::prims::pd_array_name_rt(self.p, n) {
                self.pd_array_rt_init(node, n)?;
                self.arr_spec
                    .get(&node)
                    .cloned()
                    .unwrap_or((specs, odyn, cdyn))
            } else {
                (specs, odyn, cdyn)
            };
        let unknown: Vec<String> = self
            .arr_rt
            .get(&node)
            .map(|r| r.unknown.clone())
            .unwrap_or_default();
        let Some(own) = specs.first() else {
            return Err(cerr(n, "an `array` box with no table (internal)"));
        };
        // A box a `symbol` can re-target holds its current table in a cell; a `symbol` into its name inlet
        // stores it, a message into inlet 0 dispatches on it (one branch per table, then one per name that is no
        // table). The other inlets store the box's own onset / count, which no table changes.
        let states = specs.len() + unknown.len();
        let cell = if states > 1 {
            Some(match self.arr_sel.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells.push(0.0);
                    self.arr_sel.insert(node, c);
                    c
                }
            })
        } else {
            None
        };
        if pd_array_name_inlet(own.op) == Some(inlet) {
            if let [QAtom::Sym(s), QAtom::Id(v)] = msg {
                if s == "symbol" && self.arr_rt.contains_key(&node) {
                    return self.pd_array_name_rt_q(node, n, &v.clone(), cell, out);
                }
            }
            return self.pd_array_name_q(n, inlet, msg, cell, &specs, out);
        }
        let cell = match cell {
            Some(c) if inlet == InletIdx::new(0) => c,
            _ => return self.pd_array_q_on(node, n, inlet, msg, own, odyn, cdyn, out, depth),
        };
        let lv = self.let_(out, QE::Load(CellId::from_untyped(cell)))?;
        let mut tail: Vec<QStmt> = Vec::new();
        for i in (0..states).rev() {
            let mut b = Vec::new();
            match specs.get(i) {
                Some(spec) => {
                    self.pd_array_q_on(node, n, inlet, msg, spec, odyn, cdyn, &mut b, depth)?
                }
                None => {
                    let name = unknown[i - specs.len()].clone();
                    self.pd_array_missing_q(node, n, own, msg, &name, odyn, cdyn, &mut b, depth)?;
                }
            }
            if i + 1 == states {
                tail = b;
            } else {
                self.nstmt += 1;
                tail = vec![QStmt::If(
                    QCond::BitsEq(lv.clone(), (i as f32).to_bits()),
                    b,
                    tail,
                )];
            }
        }
        out.extend(tail);
        Ok(())
    }

    /// A message into inlet 0 of `array` box `n` (subcommand and creation arguments as `own`'s) while its table name,
    /// `name`, is no table of the patch: every operation looks the table up first and, with none, posts "array:
    /// couldn't find named array" and does nothing more (`array_client_getbuf`, x_array.c:285-300). Before it a range
    /// operation's or `array random`'s float has stored its onset; `array quantile` has no bang method. Lowered here:
    /// a bang or a float, `array set`'s list of floats, `array random`'s `seed`.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_missing_q(
        &mut self,
        node: usize,
        n: &'a Node,
        own: &PdArraySpec,
        msg: &[QAtom],
        name: &str,
        odyn: bool,
        cdyn: bool,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // `array set` takes any list of floats (one error per list); a `seed` into `array random` only sets its
        // state, with or without a table.
        if own.op == PdArrayOp::Set && pd_list_floats(msg).is_some() {
            return self.pd_array_no_table(name, out);
        }
        if own.op == PdArrayOp::Random && matches!(msg, [QAtom::Sym(s), QAtom::F(_)] if s == "seed")
        {
            return self.pd_array_walk_q(
                node,
                n,
                InletIdx::new(0),
                msg,
                own,
                odyn,
                cdyn,
                out,
                depth,
            );
        }
        let body: Option<Option<QV>> = match msg {
            [QAtom::Bang] => Some(None),
            [QAtom::Sym(s)] if s == "bang" || s == "list" => Some(None),
            [QAtom::F(v)] => Some(Some(v.clone())),
            [QAtom::Sym(s), QAtom::F(v)] if s == "float" || s == "list" => Some(Some(v.clone())),
            _ => None,
        };
        let Some(body) = body else {
            return Err(cerr::<Diag>(
                n,
                &pd_array_refusal::<String>(
                    n,
                    &format!(
                        "with a message other than a bang or a float into inlet 0 while its table name `{}` is no \
                         table of the patch (a run-time `symbol`)",
                        name
                    ),
                ),
            ).code(Code::NoMethod));
        };
        let op = own.op;
        if op == PdArrayOp::Quantile && body.is_none() {
            return Ok(());
        }
        if let (Some(v), true) = (
            &body,
            matches!(
                op,
                PdArrayOp::Sum
                    | PdArrayOp::Get
                    | PdArrayOp::Max
                    | PdArrayOp::Min
                    | PdArrayOp::Random
            ),
        ) {
            // A float into inlet 0 sets `x_onset` before the lookup fails; `array quantile`'s float is the quantile.
            if !odyn {
                return Err(cerr(
                    n,
                    "an `array` onset / count message the static check did not see (internal)",
                ));
            }
            let c = match self.arr_cell.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells
                        .extend_from_slice(&[own.onset, own.count, 0.0, 0.0]);
                    self.arr_cell.insert(node, c);
                    c
                }
            };
            self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
        }
        self.pd_array_no_table(name, out)
    }

    /// A message into the table-name inlet of `array` box `n` (`symbolinlet_symbol`: a `symbol NAME` stores the
    /// name), whose tables are `specs`' (current-table cell `cell` when more than one). The box's own table with no
    /// cell is a no-op; anything but a `symbol` of one constant plain symbol, one naming no table of the patch, or one
    /// naming a table that is not among `specs` (it reached the box other than from a message box wired to its name
    /// inlet) is refused.
    fn pd_array_name_q(
        &mut self,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        cell: Option<u32>,
        specs: &[PdArraySpec],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let refuse = |why: String| Err(cerr(n, &pd_array_refusal::<String>(n, &why)));
        let x = match msg {
            [QAtom::Sym(s), QAtom::Sym(x)] if s == "symbol" && plain_symbol(x) => Some(x),
            _ => None,
        };
        let Some(x) = x else {
            let why =
                "with a message other than a constant `symbol NAME` into its table-name inlet";
            return Err(cerr::<Diag>(
                n,
                &pd_array_refusal::<String>(n, &format!("{} {}", why, inlet)),
            )
            .code(Code::NoMethod));
        };
        if !pd_table_defined(self.p, x) {
            return refuse(format!(
                "with a `symbol` naming `{}`, no table of the patch, into its table-name inlet {} (Pd posts \
                 \"array: couldn't find named array '{}'\" on its next operation)",
                x, inlet, x
            ));
        }
        match (specs.iter().position(|s| s.table == *x), cell) {
            (Some(i), Some(c)) => self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(i as f32))),
            (Some(_), None) => Ok(()),
            (None, _) => refuse(format!(
                "with a `symbol` naming another table (it re-targets the box at run time) that does not come from a \
                 message box wired to its table-name inlet {}",
                inlet
            )),
        }
    }

    /// [`QSim::pd_array_q`] over one of the box's tables, `spec`'s. A reader or writer over a table resized at run
    /// time runs once per length it can take; `array size` itself reads (a bang) or sets (a float) the length cell.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_q_on(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        spec: &PdArraySpec,
        odyn: bool,
        cdyn: bool,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if matches!(spec.op, PdArrayOp::Size | PdArrayOp::Define) {
            return self.pd_array_q_at(node, n, inlet, msg, spec, odyn, cdyn, out, depth);
        }
        let table = spec.table.clone();
        self.pd_by_len(n, &table, out, |s, o| {
            s.pd_array_q_at(node, n, inlet, msg, spec, odyn, cdyn, o, depth)
        })
    }

    /// [`QSim::pd_array_q`] at the table's current length.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_q_at(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        spec: &PdArraySpec,
        odyn: bool,
        cdyn: bool,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let spec = spec.clone();
        // `array quantile` / `array random` walk the table's cells.
        if spec.op.is_walk() {
            return self.pd_array_walk_q(node, n, inlet, msg, &spec, odyn, cdyn, out, depth);
        }
        // Pd's selectors: `bang`; a float (`float` selector or a bare float); `list` through `pd_defaultlist` (no atom
        // = bang, one float = float); anything else (a symbol, another selector, a longer list) is refused.
        let body: Option<Option<QV>> = match msg {
            [QAtom::Bang] => Some(None),
            [QAtom::Sym(s)] if s == "bang" || s == "list" => Some(None),
            [QAtom::F(v)] => Some(Some(v.clone())),
            [QAtom::Sym(s), QAtom::F(v)] if s == "float" || s == "list" => Some(Some(v.clone())),
            _ => None,
        };
        let refuse = |why: &str| {
            Err(cerr::<Diag>(n, &pd_array_refusal::<String>(n, why)).code(Code::NoMethod))
        };
        let len = spec.data.len();
        match spec.op {
            PdArrayOp::Define => {
                return match (inlet.index(), body) {
                    (0, Some(None)) => Ok(()),
                    _ => Err(cerr(n, PD_ARRAY_DEFINE_MSG_REFUSAL)),
                }
            }
            PdArrayOp::Size => {
                return match (inlet.index(), body) {
                    (0, Some(None)) => {
                        // The length cell of a table resized at run time.
                        let v = self.pd_len_value(n, &spec.table, len, out)?;
                        self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
                    }
                    (0, Some(Some(QV::K(f)))) if self.resize_of(&spec.table)?.is_some() => {
                        self.pd_resize_q(n, &spec.table, f, out)
                    }
                    (0, Some(Some(_))) => Err(cerr(n, PD_ARRAY_RESIZE_REFUSAL)),
                    _ => refuse(PD_ARRAY_MSG_REFUSAL),
                };
            }
            PdArrayOp::Set => return self.pd_array_set_q(node, n, inlet, msg, &spec, odyn, out),
            _ => {}
        }
        let c = if odyn || cdyn {
            match self.arr_cell.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells
                        .extend_from_slice(&[spec.onset, spec.count, 0.0, 0.0]);
                    self.arr_cell.insert(node, c);
                    c
                }
            }
        } else {
            u32::MAX
        };
        match (inlet.index(), body) {
            (0, Some(None)) => {}
            (0, Some(Some(v))) if odyn => {
                self.push(out, QStmt::Store(CellId::from_untyped(c), v))?
            }
            (1, Some(Some(v))) if cdyn => {
                return self.push(out, QStmt::Store(CellId::from_untyped(c + 1), v))
            }
            (0, Some(Some(_))) | (1, Some(Some(_))) => {
                return Err(cerr(
                    n,
                    "an `array` onset / count message the static check did not see (internal)",
                ))
            }
            _ => return refuse(PD_ARRAY_MSG_REFUSAL),
        }
        // A table written at run time is read from its cells.
        if self.mtab_init.contains_key(&spec.table) {
            return self.pd_array_cells_q(node, n, &spec, odyn, cdyn, c, out, depth);
        }
        // The result of the range (o, k) as the floats Pd outputs, one per outlet in Pd's output order.
        let op = spec.op;
        let d = &spec.data;
        let result = |o: usize, k: usize| -> Vec<(usize, f32)> {
            match op {
                PdArrayOp::Sum => vec![(0, pd_array_sum(d, o, k))],
                PdArrayOp::Max | PdArrayOp::Min => {
                    let (v, i) = pd_array_extreme(d, o, k, op == PdArrayOp::Max);
                    vec![(1, i), (0, v)]
                }
                _ => Vec::new(),
            }
        };
        if !odyn && !cdyn {
            let (o, k) = pd_array_range(len, spec.onset, spec.count);
            if op == PdArrayOp::Get {
                let atoms: Vec<QAtom> = d[o..o + k].iter().map(|v| QAtom::F(QV::K(*v))).collect();
                return self.emit(node, OutletIdx::new(0), &atoms, out, depth);
            }
            for (outlet, v) in result(o, k) {
                self.emit(
                    node,
                    OutletIdx::new(outlet),
                    &[QAtom::F(QV::K(v))],
                    out,
                    depth,
                )?;
            }
            return Ok(());
        }
        if op == PdArrayOp::Get {
            return Err(cerr(n, "a run-time `array get` range (internal)"));
        }
        // The constant tables: entry e of the onset class o and count class kc (effective count min(kc, len - o)).
        let (o0, _) = pd_array_range(len, spec.onset, 0.0);
        let mut entries: Vec<(usize, usize)> = Vec::new();
        match (odyn, cdyn) {
            (true, false) => {
                for o in 0..=len {
                    entries.push(pd_array_range(len, o as f32, spec.count));
                }
            }
            (false, true) => {
                for kc in 0..=len {
                    entries.push((o0, kc.min(len - o0)));
                }
            }
            _ => {
                for o in 0..=len {
                    for kc in 0..=len {
                        entries.push((o, kc.min(len - o)));
                    }
                }
            }
        }
        let cols: Vec<Vec<(usize, f32)>> = entries.iter().map(|(o, k)| result(*o, *k)).collect();
        let idx = match (odyn, cdyn) {
            (true, false) => self.pd_array_index(out, c, c + 2, len, false)?,
            (false, true) => self.pd_array_index(out, c + 1, c + 3, len, true)?,
            _ => {
                let o = self.pd_array_index(out, c, c + 2, len, false)?;
                let kc = self.pd_array_index(out, c + 1, c + 3, len, true)?;
                let row = self.let_(out, QE::Bin(BinOp::Mul, o, QV::K((len + 1) as f32)))?;
                self.let_(out, QE::Bin(BinOp::Add, row, kc))?
            }
        };
        let size = entries.len() as u32;
        for j in 0..cols.first().map(|c| c.len()).unwrap_or(0) {
            let outlet = cols[0][j].0;
            let data: Vec<f32> = cols.iter().map(|c| c[j].1).collect();
            // A re-targeted box has one table per candidate: its key names the table.
            let key = format!(
                "@array {} {} {}{}{}",
                node,
                op.name(),
                outlet,
                if odyn {
                    if cdyn {
                        " ok"
                    } else {
                        " o"
                    }
                } else {
                    " k"
                },
                if self.arr_sel.contains_key(&node) {
                    format!(" {}", spec.table)
                } else {
                    String::new()
                }
            );
            let ti = self.pd_array_table(key, data);
            let mut a = Vec::new();
            let v = self.let_(&mut a, QE::TabRead(ti, idx.clone()))?;
            self.emit(node, OutletIdx::new(outlet), &[QAtom::F(v)], &mut a, depth)?;
            self.push(
                out,
                QStmt::If(QCond::TabIn(idx.clone(), size), a, Vec::new()),
            )?;
        }
        Ok(())
    }
}

/// A `set` into a libpd / pdlang-mode control `tabwrite` / `tabread` naming another table
/// (`tabwrite_set` / `tabread_set`, d_array.c:823-826, :946-949: the box is re-targeted at run time). A constant
/// `set` from a message box wired to the box's inlet 0 is lowered ([`QSim::pd_tab_set`]);
/// this is the refusal of one that reaches it any other way (a relay, a `send`), or into `tabwrite`'s inlet 1.
pub(crate) const PD_TAB_SET_REFUSAL: &str =
    "a `set` naming another table (it re-targets the box at run time) that does not come \
     from a message box wired to its inlet 0 is not lowered in libpd / pdlang mode";

/// A message into a pd-mode `array set` other than a bang, a float or a list into inlet 0, or a float into
/// its onset inlet 1.
pub(crate) const PD_ARRAY_SET_MSG_REFUSAL: &str =
    "a message other than a bang, a float or a list into inlet 0, or a float \
     into the onset inlet 1";

/// The floats of a list-like message as Pd's `obj_list` / `array_set_list` sees them: `None` for a
/// selector that is not `bang`, `float` or `list` (a bare symbol, another method). A symbol element reads as 0
/// (`atom_getfloatarg`).
fn pd_list_floats(msg: &[QAtom]) -> Option<Vec<QV>> {
    let atoms = match msg {
        [QAtom::Bang] => return Some(Vec::new()),
        [QAtom::Sym(s)] if s == "bang" || s == "list" => return Some(Vec::new()),
        [QAtom::Sym(s), rest @ ..] if s == "list" || (s == "float" && rest.len() == 1) => rest,
        [QAtom::F(_), ..] => msg,
        _ => return None,
    };
    Some(
        atoms
            .iter()
            .map(|a| match a {
                QAtom::F(v) => v.clone(),
                _ => QV::K(0.0),
            })
            .collect(),
    )
}

impl<'a> QSim<'a> {
    /// A host-loaded `soundfiler` reached by the load cascade (soundfiler.rs `host_reads`): its next read is one of
    /// the plan's [`QueuePlan::host_loads`], which `pdlang_init` makes before the init target runs; the box sends the
    /// result as Pd's `soundfiler_read` does at `done:` (`src/d_soundfile.c:1498-1503`): the info list (rate, header
    /// size, channels, bytes per sample, `b` / `l`) out of outlet 1, then the frames out of outlet 0.
    fn pd_host_load_q(
        &mut self,
        node: usize,
        n: &Node,
        reads: Vec<super::soundfiler::HostRead>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if !self.init_gen {
            return Err(
                cerr::<Diag>(n, super::soundfiler::SF_HOST_RUNTIME_REFUSAL).code(Code::Soundfiler)
            );
        }
        let k = self.host_hits.get(&node).copied().unwrap_or(0);
        let Some(read) = reads.get(k).cloned() else {
            return Err(cerr(
                n,
                "a host-loaded `soundfiler` that more load-time messages reach than the load cascade model found \
                 (internal)",
            ));
        };
        self.host_hits.insert(node, k + 1);
        for t in &read.tables {
            self.mtab_cells(n, t)?;
        }
        let cell = self.cells.len() as u32;
        self.cells
            .extend(std::iter::repeat_n(0.0, super::HOST_LOAD_CELLS as usize));
        self.host_loads.push(super::QHostLoad { node, read, cell });
        let sr = self.let_(out, QE::Load(CellId::from_untyped(cell + 2)))?;
        let hdr = self.let_(out, QE::Load(CellId::from_untyped(cell + 3)))?;
        let ch = self.let_(out, QE::Load(CellId::from_untyped(cell + 4)))?;
        let bps = self.let_(out, QE::Load(CellId::from_untyped(cell + 5)))?;
        let be = self.let_(out, QE::Load(CellId::from_untyped(cell + 6)))?;
        let info = |e: &str| {
            vec![
                QAtom::F(sr.clone()),
                QAtom::F(hdr.clone()),
                QAtom::F(ch.clone()),
                QAtom::F(bps.clone()),
                QAtom::Sym(e.to_string()),
            ]
        };
        let mut big = Vec::new();
        self.emit(node, OutletIdx::new(1), &info("b"), &mut big, depth)?;
        let mut little = Vec::new();
        self.emit(node, OutletIdx::new(1), &info("l"), &mut little, depth)?;
        self.push(out, QStmt::If(QCond::NonZero(be), big, little))?;
        let frames = self.let_(out, QE::Load(CellId::from_untyped(cell + 1)))?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(frames)], out, depth)
    }

    /// Is table `name` one that a host-loaded `-resize` read sizes (its length a run-time value, in a length cell)?
    fn host_resized(&self, name: &str) -> bool {
        super::soundfiler::host_resized(self.p, name)
    }

    /// The cells of run-time-written table `name` (first cell, points), given its Pd
    /// load-time contents (`pd_mtab_init`) the first time it is reached. A table resized at
    /// run time has the points of the length the reader being generated runs at ([`QSim::pd_by_len`]).
    fn mtab(&mut self, n: &Node, name: &str) -> Result<(u32, u32), Diag> {
        let (base, cap) = self.mtab_cells(n, name)?;
        if self.host_resized(name) {
            return Err(cerr(
                n,
                &format!(
                    "a control writer or walk of table `{}` (`tabwrite`, `array set`, `array quantile`, `array \
                     random`), whose length and points a host-loaded `soundfiler read -resize` sets at load, is not \
                     built: its index or range is clamped to a compile-time length, and the table's is a run-time \
                     value (its readers `array size`, `array get` with a creation onset and count, `array sum` / \
                     `max` / `min`, the control `tabread` / `tabread4` and the signal `tabread~` / `tabread4~` are \
                     built)",
                    name
                ),
            ));
        }
        if self.resize_of(name)?.is_none() {
            return Ok((base, cap));
        }
        match self.mtab_ovr.get(name) {
            Some(l) => Ok((base, *l)),
            None => Err(cerr(
                n,
                "a table resized at run time reached outside its length dispatch (internal)",
            )),
        }
    }

    /// The table `array size` resizes at run time named `name`, if it is one (libpd / pdlang
    /// mode: a run-time-written table).
    fn resize_of(&mut self, name: &str) -> Result<Option<PdResize>, Diag> {
        if !self.mtab_init.contains_key(name) {
            return Ok(None);
        }
        if self.mtab_rsz.is_none() {
            self.mtab_rsz = Some(pd_resize_lens(self.p)?);
        }
        Ok(self.mtab_rsz.as_ref().and_then(|m| m.get(name)).cloned())
    }

    /// The cells of run-time-written table `name` (first cell, all its points: a resized table's
    /// capacity), made the first time it is reached; a resized table's length cell after them.
    fn mtab_cells(&mut self, n: &Node, name: &str) -> Result<(u32, u32), Diag> {
        if let Some(t) = self.mtab_of.get(name) {
            return Ok(*t);
        }
        let data = match self.mtab_init.get(name) {
            Some(d) => d.clone(),
            None => {
                return Err(cerr(
                    n,
                    "a run-time-written table that was not resolved (internal)",
                ))
            }
        };
        let base = self.cells.len() as u32;
        let len = data.len() as u32;
        self.cells.extend_from_slice(&data);
        self.mtab_of.insert(name.to_string(), (base, len));
        self.mtabs.push((name.to_string(), base, len));
        // A table a `tabsend~` writes: the sender's lowering finds the cells under its own key and stores its samples
        // there at each run of its canvas. The reference machine keeps the load-time points (it runs no signal object).
        if let Some(s) = super::pd_sendtab_sender(self.p, name) {
            self.mtabs.push((super::pd_mtab_send_key(s), base, 0));
        }
        if let Some(r) = self.resize_of(name)? {
            let lc = self.cells.len() as u32;
            self.mtab_lc.insert(name.to_string(), lc);
            self.cells.push(r.load as f32);
            // The signal readers find the length cell under its own key (`pd_mtab_len_key`).
            self.mtabs.push((pd_mtab_len_key(name), lc, 1));
        } else if self.host_resized(name) {
            // A host-loaded `-resize` read sets the length (and the points' pointer) in `pdlang_init`.
            let lc = self.cells.len() as u32;
            self.mtab_lc.insert(name.to_string(), lc);
            self.cells.push(len as f32);
            self.mtabs.push((pd_mtab_len_key(name), lc, 1));
        }
        Ok((base, len))
    }

    /// The current length of table `name` read by an `array size` bang: its length cell
    /// when `array size` resizes it at run time, else `len`.
    fn pd_len_value(
        &mut self,
        n: &Node,
        name: &str,
        len: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        if self.resize_of(name)?.is_none() && !self.host_resized(name) {
            return Ok(QV::K(len as f32));
        }
        self.mtab_cells(n, name)?;
        let lc = self.mtab_lc[name];
        self.let_(out, QE::Load(CellId::from_untyped(lc)))
    }

    /// `garray_resize_long` (pure-data f009fd8d src/g_array.c:1327) of table `name` by
    /// the constant float `f` (`pd_resize_lens` checked every resize value is one): the length cell becomes
    /// `pd_resize_len(f)`, and the cells from it to the capacity are zeroed (so a later grow finds the zeros
    /// `array_resize`'s `word_initvec` writes: every writer is cut at the length, so those cells stay 0).
    fn pd_resize_q(
        &mut self,
        n: &Node,
        name: &str,
        f: f32,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let r = match self.resize_of(name)? {
            Some(r) => r,
            None => return Err(cerr(n, PD_ARRAY_RESIZE_REFUSAL)),
        };
        let k = pd_resize_len(f);
        if !r.lens.iter().any(|l| *l as u64 == k) {
            return Err(cerr(
                n,
                "an `array size` resize value the static check did not see (internal)",
            ));
        }
        let (base, cap) = self.mtab_cells(n, name)?;
        let lc = self.mtab_lc[name];
        self.push(out, QStmt::Store(CellId::from_untyped(lc), QV::K(k as f32)))?;
        for i in k as u32..cap {
            self.push(
                out,
                QStmt::StoreAt {
                    base: CellId::from_untyped(base),
                    len: cap,
                    idx: QV::K(i as f32),
                    v: QV::K(0.0),
                },
            )?;
        }
        self.mtab_ovr.remove(name);
        Ok(())
    }

    /// Generate `body` (a control reader or writer of table `name`) once per length the
    /// table can take when `array size` resizes it at run time, each under a branch on its length cell, with
    /// [`QSim::mtab`] giving that length; else once. A reader inside `body`'s output branches again (a resize may
    /// come between); every reader computes its values before it emits.
    fn pd_by_len(
        &mut self,
        n: &Node,
        name: &str,
        out: &mut Vec<QStmt>,
        mut body: impl FnMut(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<(), Diag> {
        let lens = match self.resize_of(name)? {
            Some(r) => r.lens,
            None => return body(self, out),
        };
        self.mtab_cells(n, name)?;
        let lc = self.mtab_lc[name];
        let lv = self.let_(out, QE::Load(CellId::from_untyped(lc)))?;
        let prior = self.mtab_ovr.get(name).copied();
        let mut tail: Vec<QStmt> = Vec::new();
        for (i, l) in lens.iter().enumerate().rev() {
            let mut b = Vec::new();
            self.mtab_ovr.insert(name.to_string(), *l);
            let r = body(self, &mut b);
            match prior {
                Some(p) => self.mtab_ovr.insert(name.to_string(), p),
                None => self.mtab_ovr.remove(name),
            };
            r?;
            if i + 1 == lens.len() {
                tail = b;
            } else {
                self.nstmt += 1;
                tail = vec![QStmt::If(
                    QCond::BitsEq(lv.clone(), (*l as f32).to_bits()),
                    b,
                    tail,
                )];
            }
        }
        out.extend(tail);
        Ok(())
    }

    /// A message into a libpd / pdlang-mode control `tabwrite NAME` or `tabread NAME`
    /// (pure-data f009fd8d src/d_array.c). `tabwrite`: inlet 1 stores the float `x_ft1` (a cell, 0 at creation,
    /// `tabwrite_new`); a float into inlet 0 writes it at point `(int) x_ft1` clamped to `0 .. n - 1`
    /// (`tabwrite_float`, :924-944); a list of two floats sets `x_ft1` from element 1 first (`obj_list`, right to
    /// left). `tabread`: a float outputs point `(int) f` clamped to `0 .. n - 1` (`tabread_float`, :804-821) -- of the
    /// table's cells when it is written at run time, else of its read-only constant table (hvcc's contents,
    /// [`QueuePlan::tables`]); `npoints == 0` outputs 0. A `set` of the box's own table is a no-op; of another table
    /// it is refused ([`PD_TAB_SET_REFUSAL`]). Any other message into `tabread` makes Pd post "no method" and output
    /// nothing: nothing is lowered for it (as hvcc's tabread.pd drops it). `tabread4` as
    /// `tabread`, its value [`pd_tabread4`] (`QE::Cell4` over the cells, `QE::PdTab4` over a read-only table).
    pub(super) fn pd_tab_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A box a constant `set` can re-target holds its current table in a cell; a `set`
        // into inlet 0 stores it, a float there dispatches on it (one branch per table, [`QSim::pd_tab_sel`]).
        let (cell, names) = self.pd_tab_sel(node, n)?;
        let nreal = self.tab_rt.get(&node).map_or(names.len(), |r| r.nreal);
        if let [QAtom::Sym(s), rest @ ..] = msg {
            if s == "set" && inlet == InletIdx::new(0) && !names.is_empty() {
                if let [QAtom::Id(v)] = rest {
                    if self.tab_rt.contains_key(&node) {
                        return self.pd_tab_set_rt(node, n, &v.clone(), cell, out);
                    }
                }
                if !rest.iter().any(|a| matches!(a, QAtom::Id(_))) {
                    return self.pd_tab_set(n, rest, cell, &names, out);
                }
            }
        }
        // A run-time symbol reaches the box only as a `set` of a box a `set $k` is wired to.
        if msg.iter().any(|a| matches!(a, QAtom::Id(_))) {
            return Err(cerr::<Diag>(n, QUEUE_SYMID_REFUSAL).code(Code::QueueClass));
        }
        let cell = match cell {
            Some(c) if inlet == InletIdx::new(0) => c,
            _ => {
                let t = names.first().cloned();
                return self.pd_tab_q_one(node, n, t, inlet, msg, out, depth);
            }
        };
        let lv = self.let_(out, QE::Load(CellId::from_untyped(cell)))?;
        let mut tail: Vec<QStmt> = Vec::new();
        for (i, t) in names.iter().enumerate().rev() {
            let mut b = Vec::new();
            if i >= nreal {
                self.pd_tab_unknown_q(node, n, t, inlet, msg, &mut b)?;
            } else {
                self.pd_tab_q_one(node, n, Some(t.clone()), inlet, msg, &mut b, depth)?;
            }
            if i + 1 == names.len() {
                tail = b;
            } else {
                self.nstmt += 1;
                tail = vec![QStmt::If(
                    QCond::BitsEq(lv.clone(), (i as f32).to_bits()),
                    b,
                    tail,
                )];
            }
        }
        out.extend(tail);
        Ok(())
    }

    /// Control table box `n`'s tables ([`pd_tab_set_names`]: its own first) and, when
    /// there are more than one, its current-table cell (0, its own, at creation), made the first time it is reached.
    fn pd_tab_sel(&mut self, node: usize, n: &Node) -> Result<(Option<u32>, Vec<String>), Diag> {
        if let Some(s) = self.tab_sel.get(&node) {
            return Ok(s.clone());
        }
        let names = self.pd_tab_names_q(node, n)?;
        let cell = if names.len() > 1 {
            let c = self.cells.len() as u32;
            self.cells.push(0.0);
            Some(c)
        } else {
            None
        };
        self.tab_sel.insert(node, (cell, names.clone()));
        Ok((cell, names))
    }

    /// A `set` (atoms `rest`) into inlet 0 of control table box `n`, whose tables are
    /// `names` (current-table cell `cell` when more than one): `tabread_set` / `tabread4_set` / `tabwrite_set` store
    /// the name (d_array.c:823, :891, :946). The box's own table with no cell is a no-op; a `set` that is not one
    /// constant plain symbol, names no table of the patch, or names a table that is not one of `names` (it reached
    /// the box other than from a message box wired to its inlet 0) is refused.
    fn pd_tab_set(
        &mut self,
        n: &Node,
        rest: &[QAtom],
        cell: Option<u32>,
        names: &[String],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let x = match rest {
            [QAtom::Sym(x)] if plain_symbol(x) => x,
            [] => {
                return Err(cerr::<Diag>(
                    n,
                    &pd_reader_refusal(
                        n,
                        "with a `set` with no argument (Pd: bad arguments for message `set`)",
                    ),
                )
                .code(Code::BadArgument))
            }
            _ => {
                return Err(cerr(
                    n,
                    &pd_reader_refusal(
                        n,
                        "with a `set` whose argument is not one constant plain symbol",
                    ),
                ))
            }
        };
        if !pd_table_defined(self.p, x) {
            return Err(cerr::<Diag>(
                n,
                &pd_reader_refusal(
                    n,
                    &format!(
                        "with a `set` naming `{}`, no table of the patch (Pd posts \"{}: no such array\" on its next \
                         float)",
                        x, x
                    ),
                ),
            )
            .code(Code::TableAccess));
        }
        match (names.iter().position(|t| t == x), cell) {
            (Some(i), Some(c)) => {
                self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(i as f32)))
            }
            (Some(_), None) => Ok(()),
            (None, _) => Err(cerr(n, &pd_reader_refusal(n, PD_TAB_SET_REFUSAL))),
        }
    }

    /// Control box `n` whose current table name `name` (a run-time `set`) no declared table binds: a float into inlet
    /// 0 (a list's first float, `obj_list`) posts Pd's `"%s: no such array"` and does nothing else
    /// (`tabread_float`, `tabread4_float`, `tabwrite_float`); a `tabwrite`'s list `v i` first sets `x_ft1` to `i`. Any
    /// other message does what it does over a table (nothing, or `tabwrite`'s inlet 1 store).
    fn pd_tab_unknown_q(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let fl = pd_list_floats(msg);
        if n.name == "tabwrite" {
            let ix = match self.mtab_ix.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells.push(0.0);
                    self.mtab_ix.insert(node, c);
                    c
                }
            };
            return match (inlet.index(), fl.as_deref()) {
                (1, Some([v])) => self.push(out, QStmt::Store(CellId::from_untyped(ix), v.clone())),
                (0, Some([_])) => self.pd_tab_no_array(name, out),
                (0, Some([_, i, ..])) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(ix), i.clone()))?;
                    self.pd_tab_no_array(name, out)
                }
                _ => Ok(()),
            };
        }
        match fl.as_deref() {
            Some([_, ..]) if inlet == InletIdx::new(0) => self.pd_tab_no_array(name, out),
            _ => Ok(()),
        }
    }

    /// [`QSim::pd_tab_q`] over table `t` (the box's current one, a parameter).
    #[allow(clippy::too_many_arguments)]
    fn pd_tab_q_one(
        &mut self,
        node: usize,
        n: &'a Node,
        t: Option<String>,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // Over a table resized at run time, once per length it can take.
        match t {
            Some(t) => self.pd_by_len(n, &t.clone(), out, |s, o| {
                s.pd_tab_q_at(node, n, &t, inlet, msg, o, depth)
            }),
            None => Err(cerr::<Diag>(
                n,
                &pd_reader_refusal(n, "with no table name (Pd's box then finds no table)"),
            )
            .code(Code::NoTableName)),
        }
    }

    /// [`QSim::pd_tab_q`] at the table's current length.
    #[allow(clippy::too_many_arguments)]
    fn pd_tab_q_at(
        &mut self,
        node: usize,
        n: &'a Node,
        t: &str,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let t = t.to_string();
        if let [QAtom::Sym(s), rest @ ..] = msg {
            if s == "set" {
                return match rest {
                    [QAtom::Sym(x)] if *x == t => Ok(()),
                    _ => Err(cerr(n, &pd_reader_refusal(n, PD_TAB_SET_REFUSAL))),
                };
            }
        }
        if n.name == "tabwrite" {
            let (base, len) = self.mtab(n, &t)?;
            let ix = match self.mtab_ix.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells.push(0.0);
                    self.mtab_ix.insert(node, c);
                    c
                }
            };
            let fl = pd_list_floats(msg);
            // Any other message (a bang, a symbol, a list into the float inlet 1) makes Pd post an error and write
            // nothing (`pd_defaultanything`, `inlet_list`); nothing is lowered for it, as for `tabread`. A list of more
            // than two floats sets `x_ft1` from element 1 and writes element 0 (`obj_list`: the rest finds no inlet).
            return match (inlet.index(), fl.as_deref()) {
                (1, Some([v])) => self.push(out, QStmt::Store(CellId::from_untyped(ix), v.clone())),
                (0, Some([v])) => self.pd_tabwrite_at(out, base, len, ix, v.clone()),
                (0, Some([v, i, ..])) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(ix), i.clone()))?;
                    self.pd_tabwrite_at(out, base, len, ix, v.clone())
                }
                _ => Ok(()),
            };
        }
        // tabread: inlet 0 only (Pd's box has one inlet); a float, or a list's first float (`obj_list`).
        let f = match pd_list_floats(msg).as_deref() {
            Some([f, ..]) if inlet == InletIdx::new(0) => f.clone(),
            _ => return Ok(()),
        };
        // `tabread4` (`tabread4_float`, [`pd_tabread4`]; one inlet, as `tabread`).
        let four = n.name == "tabread4";
        if self.host_resized(&t) {
            let v = self.pd_tab_host_q(node, n, &t, four, f, out)?;
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
        }
        if self.mtab_init.contains_key(&t) {
            let (base, len) = self.mtab(n, &t)?;
            if four {
                let v = if len < 4 {
                    QV::K(0.0)
                } else {
                    self.let_(out, QE::Cell4(CellId::from_untyped(base), len, f))?
                };
                return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
            }
            let i = self.let_(out, QE::PdIdx(len, f))?;
            let v = self.let_(out, QE::CellAt(CellId::from_untyped(base), len, i))?;
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
        }
        // A table only a loadbang list fills (the `garray_list` fold: `s NAME` / `; NAME ...`) reads its
        // folded contents, as the spliced hvcc `tabread` does; a read of the run-time copy registers it
        // (`tab_idx`), so a list written after it is refused (PD_TABLIST_READ_REFUSAL).
        let (data, folded) = match pd_table_contents(self.p, n, &t) {
            Ok(d) => (d, false),
            Err(w) => match self.tab_defs.get(&t) {
                Some(d) if pd_table_list_written_only(self.p, &t) => (d.clone(), true),
                _ => return Err(super::coded_as(cerr(n, w.text()), &w)),
            },
        };
        let len = data.len() as u32;
        if four && len < 4 {
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(0.0))], out, depth);
        }
        if len == 0 {
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(0.0))], out, depth);
        }
        // A constant index reads the contents as they are: a load-time table's always, a list-filled one's while the
        // loadbang chain is generated (a read there before a later fold sees the points Pd's bind order leaves it,
        // `send_to_name`), the run-time copy otherwise.
        if let (QV::K(x), false) = (&f, folded && !self.init_gen) {
            let x = *x;
            let v = if four {
                pd_tabread4(&data, x)
            } else {
                data[pd_tab_index(len, x) as usize]
            };
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(v))], out, depth);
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
        if four {
            let v = self.let_(out, QE::PdTab4(ti, f))?;
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
        }
        let i = self.let_(out, QE::PdIdx(len, f))?;
        let mut a = Vec::new();
        let v = self.let_(&mut a, QE::TabRead(ti, i.clone()))?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], &mut a, depth)?;
        self.push(out, QStmt::If(QCond::TabIn(i, len), a, Vec::new()))
    }

    /// A message `msg` sent by `n` to the name of table `nm` (libpd / pdlang mode), as Pd's `garray` methods run it
    /// (prims.rs, "Pd's `garray` method messages"): `true` when it is lowered here, `false` when the `garray_list`
    /// path (or nothing: a bang, a float, a symbol) takes it.
    /// - `const [g]`: into a run-time-written table ([`QSim::mtab`]) a [`QStmt::Fill`] of its cells with `g` (0 with
    ///   none); into a load-time table at load, folded into its contents (as a list is); else refused.
    /// - a list into a run-time-written table: Pd's `garray_list` on its cells, from a constant start index.
    /// - `normalize [f]`: [`QSim::pd_normalize_q`].
    /// - any other selector into a table something reads: refused by name (a `sinesum` / `cosinesum` size Pd rounds
    ///   with that reason, `pd_garray_refusal_of`).
    ///
    /// `unordered`: the name has receivers and the table's place in Pd's bind order is not known
    /// ([`super::plan::pd_table_bind_split`]): a write is refused ([`PD_TABLIST_ORDER_REFUSAL`]).
    fn pd_garray_method_q(
        &mut self,
        n: &Node,
        nm: &str,
        msg: &[QAtom],
        unordered: bool,
        out: &mut Vec<QStmt>,
    ) -> Result<bool, Diag> {
        let mtab = self.mtab_init.contains_key(nm);
        let (sel, args) = match msg {
            [QAtom::Sym(s), rest @ ..]
                if !matches!(s.as_str(), "list" | "float" | "bang" | "symbol") =>
            {
                (s.as_str(), rest)
            }
            _ => {
                let Some(atoms) = q_table_list_atoms(msg) else {
                    return Ok(false);
                };
                if !mtab {
                    return Ok(false);
                }
                if unordered {
                    return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
                }
                let first = match atoms[0] {
                    Some(f) => f,
                    None => return Err(cerr(n, PD_TABLIST_RUNTIME_REFUSAL)),
                };
                let vals: Vec<QV> = msg
                    .iter()
                    .skip_while(|a| matches!(a, QAtom::Sym(s) if s == "list"))
                    .skip(1)
                    .map(|a| match a {
                        QAtom::F(v) => v.clone(),
                        _ => QV::K(0.0),
                    })
                    .collect();
                if self.resize_of(nm)?.is_some() {
                    return Err(cerr(n, &super::pd_tabconst_runtime_refusal(nm)));
                }
                let (base, len) = self.mtab(n, nm)?;
                // `pd_garray_list` on the value numbers: point `p` gets value `k`, clipped at both ends (-1: kept).
                let mut marks = vec![-1.0f32; len as usize];
                let ks: Vec<f32> = (0..vals.len()).map(|k| k as f32).collect();
                pd_garray_list(&mut marks, first, &ks).map_err(|w| cerr::<Diag>(n, w))?;
                for (p, k) in marks.iter().enumerate() {
                    if *k >= 0.0 {
                        self.push(
                            out,
                            QStmt::StoreAt {
                                base: CellId::from_untyped(base),
                                len,
                                idx: QV::K(p as f32),
                                v: vals[*k as usize].clone(),
                            },
                        )?;
                    }
                }
                return Ok(true);
            }
        };
        if sel == "normalize" {
            return self.pd_normalize_q(n, nm, args, unordered, out);
        }
        if sel != "const" {
            if super::pd_table_read(self.p, nm) {
                let fs: Vec<Option<f32>> = args
                    .iter()
                    .map(|a| match a {
                        QAtom::F(QV::K(f)) => Some(*f),
                        _ => None,
                    })
                    .collect();
                return Err(cerr::<Diag>(n, &super::pd_garray_refusal_of(sel, nm, &fs))
                    .code(Code::GarrayMethod));
            }
            return Ok(false);
        }
        if unordered {
            return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
        }
        let g = match args {
            [] => 0.0,
            [QAtom::F(QV::K(g))] => *g,
            _ => return Err(cerr(n, super::PD_TABCONST_ARG_REFUSAL)),
        };
        if mtab && self.resize_of(nm)?.is_none() && !self.host_resized(nm) {
            let (base, len) = self.mtab(n, nm)?;
            self.push(
                out,
                QStmt::Fill {
                    base: CellId::from_untyped(base),
                    len,
                    v: QV::K(g),
                },
            )?;
            return Ok(true);
        }
        if !mtab && self.init_gen && !self.tab_idx.contains_key(nm) {
            // A load-time `const` before any read (the `garray_list` fold, as a list's): the table's contents from the first
            // tick. After a read at load the fold would change what that read saw: refused below with a run-time one.
            if let Some(t) = self.tab_defs.get_mut(nm) {
                t.iter_mut().for_each(|p| *p = g);
            }
            return Ok(true);
        }
        if !super::pd_table_read(self.p, nm) {
            return Ok(true);
        }
        Err(cerr(n, &super::pd_tabconst_runtime_refusal(nm)))
    }

    /// A `normalize [f]` sent to table `nm` ([`QSim::pd_garray_method_q`]): into a run-time-written table a
    /// [`QStmt::Normalize`] of its cells at message time (Pd's `garray_normalize`, `f` 0 when absent, then 1 for 0 or
    /// less); into a table nothing reads nothing (Pd's points change, no one sees them); else refused by name, as is a
    /// factor other than one constant float (a run-time `$1`, a symbol, a second atom) and a table `array size` or
    /// the host resizes (its run-time length is not modelled here).
    fn pd_normalize_q(
        &mut self,
        n: &Node,
        nm: &str,
        args: &[QAtom],
        unordered: bool,
        out: &mut Vec<QStmt>,
    ) -> Result<bool, Diag> {
        if !super::pd_table_read(self.p, nm) {
            return Ok(true);
        }
        // The factor: none is Pd's `A_DEFFLOAT` 0; a constant or a run-time float (a `$1`) as given. Pd's `f <= 0` -> 1
        // runs at message time on a run-time one (the reference machine, `mtab_normalize`).
        //
        // A bang atom is the `$1` of a bang into the `[normalize $1(` box (the queue passes a bang on as one bang atom;
        // every plain host receive takes a bang, so `[r nf]` gets a bang arm). Pd's `binbuf_eval` (src/m_binbuf.c
        // ~733) posts `$1: argument number out of range` and uses 0, so the factor is 1 after the post. A literal
        // `bang` atom (`[normalize bang(`, Pd's "Bad arguments" with the points unchanged) reaches here the same way:
        // a patch holding one keeps the refusal.
        let literal_bang = || {
            self.p.nodes.iter().any(|b| {
                b.kind == NodeKind::Placeholder
                    && b.name == "msg"
                    && b.body
                        .windows(2)
                        .any(|w| w[0] == "normalize" && w[1] == "bang")
            })
        };
        let mut dollar_post = false;
        let f = match args {
            [] => QV::K(0.0),
            [QAtom::F(qv)] => qv.clone(),
            [QAtom::Bang] if !literal_bang() => {
                dollar_post = true;
                QV::K(0.0)
            }
            _ => {
                return Err(
                    cerr::<Diag>(n, &super::pd_normalize_arg_refusal(nm)).code(Code::GarrayMethod)
                )
            }
        };
        let post = |s: &mut Self, out: &mut Vec<QStmt>| -> Result<(), Diag> {
            if dollar_post {
                let text = "$1: argument number out of range";
                s.push(
                    out,
                    QStmt::Print {
                        label: "error".to_string(),
                        atoms: text.split(' ').map(|w| QAtom::Sym(w.to_string())).collect(),
                    },
                )?;
            }
            Ok(())
        };
        if unordered {
            return Err(cerr(n, PD_TABLIST_ORDER_REFUSAL));
        }
        let mtab = self.mtab_init.contains_key(nm);
        if !mtab && self.init_gen && !self.tab_idx.contains_key(nm) {
            // A load-time `normalize` before any read, into a table that is no queue cells (a relay `[r x] -> [s NAME]`
            // sends it): folded into the table's contents, as a load-time `const` is. Only a constant factor folds; a
            // run-time one into such a table is refused below, as any method into a table that is no queue cells.
            if let QV::K(k) = f {
                post(self, out)?;
                if let Some(t) = self.tab_defs.get_mut(nm) {
                    super::pd_garray_normalize(t, k);
                }
                return Ok(true);
            }
        }
        if !mtab || self.resize_of(nm)?.is_some() || self.host_resized(nm) {
            return Err(
                cerr::<Diag>(n, &super::pd_garray_method_refusal("normalize", nm))
                    .code(Code::GarrayMethod),
            );
        }
        let (base, len) = self.mtab(n, nm)?;
        let f = match f {
            QV::K(k) if k <= 0.0 => QV::K(1.0),
            f => f,
        };
        post(self, out)?;
        self.push(
            out,
            QStmt::Normalize {
                base: CellId::from_untyped(base),
                len,
                f,
            },
        )?;
        Ok(true)
    }

    /// `tabwrite_float`'s store of `v` at the clamped `(int) x_ft1` (cell `ix`).
    fn pd_tabwrite_at(
        &mut self,
        out: &mut Vec<QStmt>,
        base: u32,
        len: u32,
        ix: u32,
        v: QV,
    ) -> Result<(), Diag> {
        let r = self.let_(out, QE::Load(CellId::from_untyped(ix)))?;
        let i = self.let_(out, QE::PdIdx(len, r))?;
        self.push(
            out,
            QStmt::StoreAt {
                base: CellId::from_untyped(base),
                len,
                idx: i,
                v,
            },
        )
    }

    /// A message into a libpd / pdlang-mode `array set NAME [ONSET [N]]`
    /// (`array_set_list`, x_array.c:670-683, with `array_rangeop_getrange`, :553-593). Inlet 1 stores the float
    /// `x_onset` (a cell, the creation onset; only when something is connected there). A bang, a float or a list into
    /// inlet 0 writes its atoms (a symbol atom as 0, `atom_getfloatarg`) from the onset `(int) x_onset` clamped to `0
    /// .. n`, cut at the table's end and, with a creation `N >= 0`, at `(int) N` items.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_set_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        spec: &PdArraySpec,
        odyn: bool,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let (base, len) = self.mtab(n, &spec.table)?;
        let c = if odyn {
            match self.arr_cell.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells.extend_from_slice(&[spec.onset, 0.0]);
                    self.arr_cell.insert(node, c);
                    c
                }
            }
        } else {
            u32::MAX
        };
        let fl = pd_list_floats(msg);
        let refuse = || {
            Err(
                cerr::<Diag>(n, &pd_array_refusal::<String>(n, PD_ARRAY_SET_MSG_REFUSAL))
                    .code(Code::NoMethod),
            )
        };
        let atoms = match (inlet.index(), fl) {
            (1, Some(v)) if v.len() == 1 && odyn => {
                return self.push(out, QStmt::Store(CellId::from_untyped(c), v[0].clone()));
            }
            (0, Some(v)) => v,
            _ => return refuse(),
        };
        // `x_n < 0`: no item cap; else `(int) x_n` items at most (NaN / out of the int range: INT_MIN, no item).
        let kmax = if spec.count < 0.0 {
            usize::MAX
        } else {
            pd_cvtt_i32(spec.count).max(0) as usize
        };
        let m = atoms.len().min(kmax);
        if !odyn {
            let (o, _) = pd_array_range(len as usize, spec.onset, -1.0);
            for (i, v) in atoms.iter().take(m).enumerate() {
                if o + i < len as usize {
                    self.push(
                        out,
                        QStmt::StoreAt {
                            base: CellId::from_untyped(base),
                            len,
                            idx: QV::K((o + i) as f32),
                            v: v.clone(),
                        },
                    )?;
                }
            }
            return Ok(());
        }
        if m == 0 {
            return Ok(());
        }
        let o = self.pd_array_index(out, c, c + 1, len as usize, false)?;
        for (i, v) in atoms.iter().take(m).enumerate() {
            let idx = if i == 0 {
                o.clone()
            } else {
                self.let_(out, QE::Bin(BinOp::Add, o.clone(), QV::K(i as f32)))?
            };
            let lt = self.let_(out, QE::Bin(BinOp::Lt, idx.clone(), QV::K(len as f32)))?;
            let w = vec![QStmt::StoreAt {
                base: CellId::from_untyped(base),
                len,
                idx,
                v: v.clone(),
            }];
            self.nstmt += 1;
            self.push(out, QStmt::If(QCond::NonZero(lt), w, Vec::new()))?;
        }
        Ok(())
    }
}

impl<'a> QSim<'a> {
    /// `array sum` / `get` / `max` / `min` over a table a control `tabwrite` /
    /// `array set` writes at run time (its cells, [`QSim::mtab`]), after `pd_array_q` handled the message (an onset /
    /// count float is in the box's cells `c`, `c + 1`). The range is `array_rangeop_getrange`'s (x_array.c:553-593):
    /// a creation onset and count fold; a run-time one is clamped into the scratch cells (`pd_array_index`), and the
    /// count is cut at `len - onset`. `sum` / `max` / `min` are [`QE::CellRange`] loops over the cells (libpd.a's
    /// summation order; Pd's strict compare, the first index winning a tie); `max` / `min` compute both results before
    /// emitting the index (outlet 1) and then the value (outlet 0). `get` (a creation range only, at most
    /// [`PD_ARRAY_RANGE_MAX_LEN`] points, `pd_array_spec`) emits the list of the range's current points.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_cells_q(
        &mut self,
        node: usize,
        n: &'a Node,
        spec: &PdArraySpec,
        odyn: bool,
        cdyn: bool,
        c: u32,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if spec.op == PdArrayOp::Get && self.host_resized(&spec.table) {
            if odyn || cdyn {
                return Err(cerr(n, "a run-time `array get` range (internal)"));
            }
            return self.pd_array_get_host_q(node, n, spec, out, depth);
        }
        if spec.op != PdArrayOp::Get && self.host_resized(&spec.table) {
            return self.pd_array_range_host_q(node, n, spec, odyn, cdyn, c, out, depth);
        }
        let (base, len32) = self.mtab(n, &spec.table)?;
        let len = len32 as usize;
        if spec.op == PdArrayOp::Get {
            if odyn || cdyn {
                return Err(cerr(n, "a run-time `array get` range (internal)"));
            }
            let (o, k) = pd_array_range(len, spec.onset, spec.count);
            // Over a resized table, at each length it can take (`pd_array_spec` checked the
            // load length).
            if k == 0 {
                return Err(cerr(
                    n,
                    &pd_array_refusal::<String>(
                        n,
                        &format!(
                            "over an empty range at the length {} table `{}` can take (Pd outputs an empty list)",
                            len, spec.table
                        ),
                    ),
                ));
            }
            if k > PD_ARRAY_RANGE_MAX_LEN {
                return Err(cerr(
                    n,
                    &pd_array_refusal::<String>(
                        n,
                        &format!(
                            "over table `{}`, written at run time, with a range of {} points (more than the {} pdlang \
                             lowers in one list)",
                            spec.table, k, PD_ARRAY_RANGE_MAX_LEN
                        ),
                    ),
                ));
            }
            let mut atoms = Vec::with_capacity(k);
            for i in o..o + k {
                let v = self.let_(
                    out,
                    QE::CellAt(CellId::from_untyped(base), len32, QV::K(i as f32)),
                )?;
                atoms.push(QAtom::F(v));
            }
            return self.emit(node, OutletIdx::new(0), &atoms, out, depth);
        }
        let (o, k) = self.pd_array_range_q(spec, odyn, cdyn, c, len, out)?;
        let res = match spec.op {
            PdArrayOp::Sum => vec![(0, CellOp::Sum)],
            PdArrayOp::Max => vec![(1, CellOp::MaxAt), (0, CellOp::Max)],
            PdArrayOp::Min => vec![(1, CellOp::MinAt), (0, CellOp::Min)],
            _ => {
                return Err(cerr(
                    n,
                    "an `array` box that is not a range operation (internal)",
                ))
            }
        };
        let mut vals = Vec::new();
        for (outlet, op) in res {
            let v = self.let_(
                out,
                QE::CellRange(op, CellId::from_untyped(base), len32, o.clone(), k.clone()),
            )?;
            vals.push((outlet, v));
        }
        for (outlet, v) in vals {
            self.emit(node, OutletIdx::new(outlet), &[QAtom::F(v)], out, depth)?;
        }
        Ok(())
    }

    /// `array get` with a creation onset and a count `c >= 0` (`pd_array_spec` checked both) over table
    /// `spec.table`, whose length `L` a host-loaded `soundfiler read -resize` sets at load (its length cell; the
    /// points are the host's buffer, the table's block). Pd's range (`array_rangeop_getrange`, x_array.c:553-590,
    /// onset `o` clamped at 0 and at `L`) holds `min(c, max(0, L - o))` points: one of the `c + 1` lengths `0 ..= c`.
    /// The list is generated once per length, each under a branch on the length cell: `c` points when `L >= o + c`,
    /// else `j` points when `L == o + j` (`j` from `c - 1` down to 1), else the empty list (a bang, as `outlet_list`
    /// of no atom reaches a box). In the branch of `j` points the table holds at least `o + j`, so every point read
    /// is inside the buffer; each branch reads its points before it emits.
    fn pd_array_get_host_q(
        &mut self,
        node: usize,
        n: &'a Node,
        spec: &PdArraySpec,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (base, _) = self.mtab_cells(n, &spec.table)?;
        let lc = self.mtab_lc[&spec.table];
        let o = pd_cvtt_i32(spec.onset).max(0) as usize;
        let c = pd_cvtt_i32(spec.count).max(0) as usize;
        let mut tail = Vec::new();
        self.emit(node, OutletIdx::new(0), &[QAtom::Bang], &mut tail, depth)?;
        if c == 0 {
            out.extend(tail);
            return Ok(());
        }
        let lv = self.let_(out, QE::Load(CellId::from_untyped(lc)))?;
        let get = |s: &mut Self, j: usize| -> Result<Vec<QStmt>, Diag> {
            let mut b = Vec::new();
            let mut atoms = Vec::with_capacity(j);
            for i in o..o + j {
                let v = s.let_(
                    &mut b,
                    QE::CellAt(CellId::from_untyped(base), (o + j) as u32, QV::K(i as f32)),
                )?;
                atoms.push(QAtom::F(v));
            }
            s.emit(node, OutletIdx::new(0), &atoms, &mut b, depth)?;
            Ok(b)
        };
        for j in 1..c {
            let b = get(self, j)?;
            self.nstmt += 1;
            tail = vec![QStmt::If(
                QCond::BitsEq(lv.clone(), ((o + j) as f32).to_bits()),
                b,
                tail,
            )];
        }
        let full = get(self, c)?;
        let short = self.let_(out, QE::Bin(BinOp::Lt, lv, QV::K((o + c) as f32)))?;
        self.push(out, QStmt::If(QCond::NonZero(short), tail, full))
    }

    /// The current length of table `name`, which a host-loaded `soundfiler read -resize` sizes: its length cell (the
    /// declared size before the read, the host's point count after one that returns 0, 1 after a failed `-resize` of
    /// an empty file: never
    /// 0), and the table's first cell (the base of its block, whose points are then the host's buffer).
    fn pd_host_len(
        &mut self,
        n: &Node,
        name: &str,
        out: &mut Vec<QStmt>,
    ) -> Result<(u32, QV), Diag> {
        let (base, _) = self.mtab_cells(n, name)?;
        let lc = self.mtab_lc[name];
        Ok((base, self.let_(out, QE::Load(CellId::from_untyped(lc)))?))
    }

    /// `array sum` / `max` / `min` over table `spec.table`, whose length `L` a host-loaded `soundfiler read -resize`
    /// sets at load: the range of [`QSim::pd_array_cells_q`] with `L` a run-time value ([`QE::CellRangeL`] clamps
    /// the onset to `0 .. L` and the count to `0 .. L - onset`, `array_rangeop_getrange`, x_array.c:553-590). The
    /// onset and count reach it as Pd converts them (`(int)` of the float: below 0, NaN and past the int range give
    /// onset 0; a negative count is the rest of the table, a NaN or past-range one none): a creation onset and count
    /// fold, a run-time one is clamped into the box's scratch cells (`pd_array_index`, at most 2^31). An empty
    /// range gives Pd's sum 0, max / min index -1 and value -1e30 / 1e30.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_range_host_q(
        &mut self,
        node: usize,
        n: &'a Node,
        spec: &PdArraySpec,
        odyn: bool,
        cdyn: bool,
        c: u32,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // Every count `array_rangeop_getrange` can keep: more than any table's length.
        const ALL: usize = 1 << 31;
        let (base, lv) = self.pd_host_len(n, &spec.table, out)?;
        let o = if odyn {
            self.pd_array_index(out, c, c + 2, ALL, false)?
        } else {
            QV::K(pd_cvtt_i32(spec.onset).max(0) as f32)
        };
        let k = if cdyn {
            self.pd_array_index(out, c + 1, c + 3, ALL, true)?
        } else if spec.count < 0.0 {
            QV::K(ALL as f32)
        } else {
            QV::K(pd_cvtt_i32(spec.count).max(0) as f32)
        };
        let res = match spec.op {
            PdArrayOp::Sum => vec![(0, CellOp::Sum)],
            PdArrayOp::Max => vec![(1, CellOp::MaxAt), (0, CellOp::Max)],
            PdArrayOp::Min => vec![(1, CellOp::MinAt), (0, CellOp::Min)],
            _ => {
                return Err(cerr(
                    n,
                    "an `array` box that is not a range operation (internal)",
                ))
            }
        };
        let mut vals = Vec::new();
        for (outlet, op) in res {
            let v = self.let_(
                out,
                QE::CellRangeL(
                    op,
                    CellId::from_untyped(base),
                    lv.clone(),
                    o.clone(),
                    k.clone(),
                ),
            )?;
            vals.push((outlet, v));
        }
        for (outlet, v) in vals {
            self.emit(node, OutletIdx::new(outlet), &[QAtom::F(v)], out, depth)?;
        }
        Ok(())
    }

    /// The control `tabread` / `tabread4` (`four`) at the float `f` over table `t`, whose length `L` a host-loaded
    /// `soundfiler read -resize` sets at load (`tabread_float`, `tabread4_float`, d_array.c:804-821, :855-889): the
    /// point at `(int) f` clamped to `0 .. L - 1` ([`QE::CellAtL`]; `L >= 1`, [`QSim::pd_host_len`]), or
    /// [`pd_tabread4`] over the `L` points ([`QE::Cell4L`]), 0 when `L < 4`: a branch on the length cell that stores
    /// the value in the box's value cell, read after it.
    fn pd_tab_host_q(
        &mut self,
        node: usize,
        n: &Node,
        t: &str,
        four: bool,
        f: QV,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        let (base, lv) = self.pd_host_len(n, t, out)?;
        if !four {
            return self.let_(out, QE::CellAtL(CellId::from_untyped(base), lv, f));
        }
        let vc = match self.host_tab_v.get(&node) {
            Some(c) => *c,
            None => {
                let c = self.cells.len() as u32;
                self.cells.push(0.0);
                self.host_tab_v.insert(node, c);
                c
            }
        };
        let few = self.let_(out, QE::Bin(BinOp::Lt, lv.clone(), QV::K(4.0)))?;
        let mut rd = Vec::new();
        let v = self.let_(&mut rd, QE::Cell4L(CellId::from_untyped(base), lv, f))?;
        self.push(&mut rd, QStmt::Store(CellId::from_untyped(vc), v))?;
        let zero = vec![QStmt::Store(CellId::from_untyped(vc), QV::K(0.0))];
        self.nstmt += 1;
        self.push(out, QStmt::If(QCond::NonZero(few), zero, rd))?;
        self.let_(out, QE::Load(CellId::from_untyped(vc)))
    }

    /// The range `array_rangeop_getrange` (x_array.c:553-593) selects over a table of `len`
    /// points held in cells, as two values: a creation onset and count fold; a run-time one (in the box's cells `c`,
    /// `c + 1`) is clamped into the scratch cells (`pd_array_index`), and the count is cut at `len - onset`. Shared
    /// with `array quantile` / `array random`.
    #[allow(clippy::too_many_arguments)]
    fn pd_array_range_q(
        &mut self,
        spec: &PdArraySpec,
        odyn: bool,
        cdyn: bool,
        c: u32,
        len: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<(QV, QV), Diag> {
        if !odyn && !cdyn {
            let (o, k) = pd_array_range(len, spec.onset, spec.count);
            return Ok((QV::K(o as f32), QV::K(k as f32)));
        }
        let o = if odyn {
            self.pd_array_index(out, c, c + 2, len, false)?
        } else {
            QV::K(pd_array_range(len, spec.onset, 0.0).0 as f32)
        };
        // The count's class: len for `x_n < 0`, else `(int) x_n` cut at len (0 for NaN / outside the int range).
        let kc = if cdyn {
            self.pd_array_index(out, c + 1, c + 3, len, true)?
        } else if spec.count < 0.0 {
            QV::K(len as f32)
        } else {
            QV::K(pd_cvtt_i32(spec.count).max(0).min(len as i32) as f32)
        };
        let rest = self.let_(out, QE::Bin(BinOp::Sub, QV::K(len as f32), o.clone()))?;
        let k = self.let_(out, QE::Bin(BinOp::Min, kc, rest))?;
        Ok((o, k))
    }

    /// A message into a libpd / pdlang-mode `array quantile` or `array
    /// random` (pure-data f009fd8d src/x_array.c:687-756), its shape checked by `pd_array_spec`. Both walk the table's
    /// cells ([`QE::CellQuant`]): a run-time-written table's ([`QSim::mtab`]), else a copy of the read-only table
    /// made the first time a walk reaches it. `quantile`: a float into inlet 0 outputs the walk's index at it; a float
    /// into inlet 1 sets `x_onset`, into inlet 2 `x_n` (the box's cells, as the range operations'). `random`: a bang
    /// draws ([`QE::PdArrRand`] on the box's `x_state` cell, which starts at Pd's creation-order seed,
    /// [`pd_array_random_init_state`]) and outputs the walk's index at the draw; a float sets `x_onset` and draws;
    /// `seed f` sets the state (a constant `f` as a [`QStmt::SetBits`], a run-time one as a [`QStmt::PdSeed`]); a float into inlet 1 sets `x_n`. Any other message is refused
    /// ([`PD_ARRAY_WALK_MSG_REFUSAL`]: Pd posts an error for most of them).
    #[allow(clippy::too_many_arguments)]
    fn pd_array_walk_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        spec: &PdArraySpec,
        odyn: bool,
        cdyn: bool,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let refuse = || {
            Err(
                cerr::<Diag>(n, &pd_array_refusal::<String>(n, PD_ARRAY_WALK_MSG_REFUSAL))
                    .code(Code::NoMethod),
            )
        };
        // The floats of a float or list message (`float f`; `list f ...`, a bare list).
        let floats: Option<Vec<QV>> = {
            let body = match msg {
                [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
                [QAtom::Sym(s), v @ QAtom::F(_)] if s == "float" => std::slice::from_ref(v),
                _ => msg,
            };
            body.iter()
                .map(|a| match a {
                    QAtom::F(v) => Some(v.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<QV>>>()
                .filter(|v| !v.is_empty())
        };
        let mut float: Option<QV> = floats.as_ref().map(|v| v[0].clone());
        let bang = matches!(msg, [QAtom::Bang])
            || matches!(msg, [QAtom::Sym(s)] if s == "bang" || s == "list");
        let random = spec.op == PdArrayOp::Random;
        let (onset_in, count_in) = if random { (0, 1) } else { (1, 2) };
        // `array quantile` has no bang method: Pd posts "no method for 'bang'" and outputs nothing; nothing is lowered
        // for it (as for the control `tabread`'s, `pd_tab_q`). A host receiver sends one.
        if !random && inlet == InletIdx::new(0) && bang {
            return Ok(());
        }
        let c = if odyn || cdyn {
            match self.arr_cell.get(&node) {
                Some(c) => *c,
                None => {
                    let c = self.cells.len() as u32;
                    self.cells
                        .extend_from_slice(&[spec.onset, spec.count, 0.0, 0.0]);
                    self.arr_cell.insert(node, c);
                    c
                }
            }
        } else {
            u32::MAX
        };
        let internal = || {
            Err(cerr(
                n,
                "an `array` onset / count message the static check did not see (internal)",
            ))
        };
        // The cell stores and the value the walk runs at (None: no walk).
        // `obj_list` (m_obj.c:296-316): a list of 2+ floats into inlet 0 first hands element j to inlet j (the onset /
        // count inlets; an element into the name inlet makes Pd post "inlet: expected 'symbol' but got 'float'" and
        // is dropped here, past the last inlet one is ignored), then element 0 is the float.
        if inlet == InletIdx::new(0) {
            if let Some(fs) = floats.as_ref().filter(|v| v.len() >= 2) {
                for (j, v) in fs.iter().enumerate().skip(1) {
                    if j == onset_in {
                        if !odyn {
                            return internal();
                        }
                        self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
                    } else if j == count_in {
                        if !cdyn {
                            return internal();
                        }
                        self.push(out, QStmt::Store(CellId::from_untyped(c + 1), v.clone()))?;
                    }
                }
            }
        } else if floats.as_ref().map(|v| v.len()) != Some(1) {
            // A float inlet takes one float (a list of more is `inlet_wrong`).
            float = None;
        }
        let at: Option<QV> = if random {
            let sc = match self.arr_rand.get(&node) {
                Some(s) => *s,
                None => {
                    let rank = pd_array_random_boxes(self.p)
                        .iter()
                        .position(|b| *b == node)
                        .ok_or_else(|| {
                            cerr::<Diag>(n, "an `array random` not in the patch (internal)")
                        })?;
                    let s = self.cells.len() as u32;
                    self.cells
                        .push(f32::from_bits(pd_array_random_init_state(rank)));
                    self.arr_rand.insert(node, s);
                    s
                }
            };
            match (inlet.index(), msg) {
                (0, [QAtom::Sym(s), QAtom::F(QV::K(f))]) if s == "seed" => {
                    return self.push(
                        out,
                        QStmt::SetBits {
                            cell: CellId::from_untyped(sc),
                            bits: pd_random_seed_of(*f),
                        },
                    );
                }
                (0, [QAtom::Sym(s), QAtom::F(f @ QV::L(_))]) if s == "seed" => {
                    return self.push(
                        out,
                        QStmt::PdSeed {
                            cell: CellId::from_untyped(sc),
                            f: f.clone(),
                        },
                    );
                }
                _ => {}
            }
            if inlet == InletIdx::new(0) && bang {
                Some(self.let_(out, QE::PdArrRand(CellId::from_untyped(sc)))?)
            } else if inlet == InletIdx::new(0) && float.is_some() {
                if !odyn {
                    return internal();
                }
                self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(c), float.clone().unwrap_or(QV::K(0.0))),
                )?;
                Some(self.let_(out, QE::PdArrRand(CellId::from_untyped(sc)))?)
            } else {
                None
            }
        } else if inlet == InletIdx::new(0) && float.is_some() {
            float.clone()
        } else {
            None
        };
        let at = match at {
            Some(v) => v,
            None => {
                return match (float, inlet) {
                    (Some(v), i) if i == InletIdx::new(onset_in) && inlet != InletIdx::new(0) => {
                        if !odyn {
                            return internal();
                        }
                        self.push(out, QStmt::Store(CellId::from_untyped(c), v))
                    }
                    (Some(v), i) if i == InletIdx::new(count_in) => {
                        if !cdyn {
                            return internal();
                        }
                        self.push(out, QStmt::Store(CellId::from_untyped(c + 1), v))
                    }
                    _ => refuse(),
                }
            }
        };
        let (base, len32) = if self.mtab_init.contains_key(&spec.table) {
            self.mtab(n, &spec.table)?
        } else if let Some(t) = self.arr_copy.get(&spec.table) {
            *t
        } else {
            let base = self.cells.len() as u32;
            let len = spec.data.len() as u32;
            self.cells.extend_from_slice(&spec.data);
            self.arr_copy.insert(spec.table.clone(), (base, len));
            (base, len)
        };
        let (o, k) = self.pd_array_range_q(spec, odyn, cdyn, c, len32 as usize, out)?;
        let v = self.let_(
            out,
            QE::CellQuant(CellId::from_untyped(base), len32, o, k, at),
        )?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
    }
}

#[cfg(test)]
#[path = "atomset_tests.rs"]
mod atomset_tests;

#[cfg(test)]
#[path = "guisel_tests.rs"]
mod guisel_tests;

#[cfg(test)]
#[path = "nbxset_tests.rs"]
mod nbxset_tests;

#[cfg(test)]
#[path = "msgset_tests.rs"]
mod msgset_tests;

#[cfg(test)]
#[path = "listq_tests.rs"]
mod listq_tests;

#[cfg(test)]
#[path = "listright_tests.rs"]
mod listright_tests;

#[cfg(test)]
#[path = "listsel_tests.rs"]
mod listsel_tests;

#[cfg(test)]
#[path = "qfeq_tests.rs"]
mod qfeq_tests;

#[cfg(test)]
#[path = "listdollar_tests.rs"]
mod listdollar_tests;

/// The interval fold: the values the generated code before a point can bound, and the cases and comparisons they
/// decide (docs/DESIGN-control-runtime.md section 100.3).
#[path = "qrange.rs"]
pub(super) mod qrange;

#[cfg(test)]
#[path = "reentry_tests.rs"]
mod reentry_tests;

#[cfg(test)]
#[path = "stackiter_tests.rs"]
mod stackiter_tests;

#[cfg(test)]
#[path = "qhotloop_tests.rs"]
mod qhotloop_tests;

/// A message to a name that a table and `receive` boxes share, delivered in Pd's bind order (libpd / pdlang mode).
#[cfg(test)]
#[path = "tabbind_tests.rs"]
mod tabbind_tests;

/// `list store` on the run-time queue fed by host bangs through receives and triggers, and its `get` method.
#[cfg(test)]
#[path = "lsqueue_tests.rs"]
mod lsqueue_tests;

/// `float` / `int`'s `send` and `float`'s `symbol` methods on the static schedule and the run-time queue.
#[cfg(test)]
#[path = "fsend_tests.rs"]
mod fsend_tests;
/// `float` / `int`: a constant `send` message as a sender, and the posts for a selector they have no method for.
#[cfg(test)]
#[path = "fvalue_tests.rs"]
mod fvalue_tests;
