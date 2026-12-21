//! Run-time symbol values on the libpd / pdlang mode run-time queue (docs/DESIGN-symbols.md sections 1, 2 and 5,
//! step S1).
//!
//! A symbol made while the patch runs is a 32-bit id into the plan's static symbol table ([`SymTab`],
//! [`super::QueuePlan::syms`]): the strings of the patch's constant symbols that reach a symbol consumer, each once,
//! id 0 the empty symbol. A message atom holding one is [`QAtom::Id`]; it lives in a state cell, a dispatch local or a
//! queued message's payload word as the f32 VALUE of the id (exact below 2^24, far above any table), so Pd's pointer
//! identity of symbols is equality of the values and every comparison is one compare.
//!
//! Lowered here (Pd 0.56-5, pure-data f009fd8d):
//! * `[symbol]` (src/x_connective.c `pdsymbol_*`): one cell holding the id (its creation symbol, `&s_` without one,
//!   `pdsymbol_new`); a bang outputs it, a `symbol` message stores and outputs, any other selector stores the
//!   selector and outputs it (`pdsymbol_anything`; a float is `anything` of `float`, `pd_defaultfloat`; a list goes
//!   through `pd_defaultlist`: empty = bang, one symbol = `symbol`, otherwise `anything` of `list`); the right inlet
//!   is a symbol inlet (`symbolinlet_new`): a `symbol` message (or a one-symbol list) stores without output. A
//!   message whose selector is a run-time symbol stores that symbol.
//! * `sel` / `select` ([`QSim::sel_id`]): a run-time symbol is compared with the id of each argument
//!   (`sel2_symbol`, `sel1_symbol`: `s == x_atom.a_w.w_symbol`) when the first argument is a symbol (a float
//!   argument of such a box is the empty symbol, `atom_getsymbolarg`); a box whose first argument is a float rejects
//!   every symbol. The reject outlet passes the id on (`outlet_symbol`). A one-argument box with its right inlet
//!   connected is [`PD_SEL1`]: a cell holding the compared float or id, set by that inlet (`floatinlet_new` /
//!   `symbolinlet_new` in `select_new`), compared at run time: two ids by `==`, two floats as libpd's `-ffast-math`
//!   `==` (a NaN on either side matches, [`QSim::pd_case_ne`]); a message of the other type rejects. A message
//!   into the right inlet that is not of the argument's type is Pd's `inlet_wrong` post (src/m_obj.c).
//! * `route` ([`QSim::pd_route_sym`]): a message whose selector is a run-time symbol is `route_anything`: the
//!   selector against each symbol argument, a case sending the rest (its `__slice`), the reject outlet the whole
//!   message. A symbol message (constant or run-time) is `route_list` with one symbol atom (`route` has no symbol
//!   method, `pd_defaultsymbol`): it matches a `symbol` argument and is sent as `symbol x`, else it is rejected.
//!   A one-argument float box with its right inlet connected is [`PD_ROUTE1`] ([`QSim::pd_route1_q`]): a cell
//!   holding the case, set by that inlet (`floatinlet_new` in `route_new`), compared with the first float of a list
//!   as libpd's `-ffast-math` `==` compares (a NaN on either side matches); a match sends the rest (a bang when
//!   none is left), any other message is rejected whole; a message other than a float into the right inlet is
//!   Pd's `inlet_wrong` post. A one-argument symbol box with its right inlet connected is [`PD_ROUTE1`] too
//!   ([`QSim::pd_route1_sym_q`]): the cell holds the case's id, set by a symbol or a one-symbol list into the right
//!   inlet (`symbolinlet_new`; any other message is the `inlet_wrong` post), and a message into the left inlet is
//!   keyed by its selector, or a list by its type word (`route_anything`, `route_list`), the key's id compared with
//!   the cell's at run time.
//! * `trigger`: an `s` outlet sends `atom_getsymbol` of the first atom (`trigger_list`: a float is `float`, no atom
//!   `symbol`), an `a` outlet the message; bang and float outlets as for any message (a symbol reads as 0,
//!   `atom_getfloat`). A message with another selector converts only to `a` and `b` (`trigger_anything`).
//! * `pack` with a symbol slot ([`pd_pack_tmpl`], [`QSim::pd_pack_q`]): one cell per slot, a symbol slot holding an
//!   id, initially the symbol `symbol` (`pack_new`); `pack_float` / `pack_symbol` / `obj_list` / `pack_anything`
//!   into the left inlet, a float or symbol inlet for each other slot; the output is the list of the slots (with the
//!   `list` selector when the first slot is a symbol; one symbol slot is `symbol x`).
//! * a message box's `$k` ([`pd_dollar_args`]): argument k of a message led by a selector, constant or run-time,
//!   the selector dropped (`message_symbol` / `message_list` / `message_anything`, src/g_text.c), so `$1` of
//!   `symbol x` is `x`, of `foo 7` is `7`, and `[$1 ...(` makes the symbol the next message's selector; a bang
//!   names no atom (`message_bang`).
//! * `print`: the id's string as a `type 2` atom (the IR reads it from the table).
//! * passed on unchanged by a `spigot` (`__if`), a `send` and the case outlets of a `sel`.
//! * `makefilename` (symvals/makefilename.rs): `%s` of an id from a finite set is a lookup of the formatted
//!   strings' ids; its outputs are ids of this table too.
//! * a send name (step S5 part 2a; docs/DESIGN-control-runtime.md section 68): a nameless `s` / `send` with a
//!   connected right inlet ([`QSim::pd_send_switch`]: `send_new`'s symbol inlet on `x_sym`, the empty symbol
//!   first), a message box's `;` target `$k` ([`pd_semi_parts`], [`QSim::pd_semi_box`]: `binbuf_eval`, src/m_binbuf.c)
//!   and a nameless `value`'s name inlet ([`QSim::pd_value_switch`]: `value_symbol2`). The name's id is bounded by
//!   the queue's domain analysis (makefilename.rs, `MkKind::Name`) and switched on (`QCond::BitsEq`) over the
//!   candidates in its range, each case the constant-name send ([`QSim::send_to_name`]); any other id sends nothing
//!   from a `send` (`if (x->x_sym->s_thing)`) and is the "no such object" post of a `;` part. A `value`'s
//!   candidates are the named `value`s' cells; any other name is the box's own `vcommon`, made at 0 by every re-bind.
//!   Nameless `value`s each named once at load by one constant `symbol` ([`pd_value_folds`]) are folded: each holds
//!   its name's cell from the load on, bound after every creation-time receive (`plan::pd_load_bind_serial`). So
//!   is a nameless `value` or `send` whose name inlet the probe generations show reached once, only during the
//!   load, by one symbol the load computes (a `symbol` box, `makefilename`, ELSE's `format` or `dollsym`, a send
//!   and receive at load; [`pd_load_name_folds`]): the build is made again with it tagged ([`pd_mark_name_folds`]),
//!   a `value` then folded as above and a `send` the constant-name send once its cell holds the name, nothing
//!   before ([`pd_send_fold_name`]); neither is then a switch with an id domain.
//!   Refused by name: an id from an open set, a range holding a name another kind of object binds (a table, a text,
//!   a delay line, `catch~`, `send~`, an unsent `value`), a non-symbol into the name inlets, a `;` target `$k` that is
//!   no symbol, a `value` re-bind another object sees.
//!
//! No lowered object schedules a message holding an id ([`super::QShape::I`] is built): `del` / `metro` send bangs and a
//! symbol `pipe` stays refused. A run-time symbol that spells `bang`, `float`, `symbol` or `list` used as a
//! selector is an ordinary selector here, where Pd's `pd_typedmess` would call that method. Every other consumer
//! refuses a run-time symbol by name ([`QUEUE_SYMID_REFUSAL`]).

use super::{cerr, Arg, HashMap, Node, NodeKind, QAtom, QSim, QStmt, TObj, Tmpl, QE, QV};
use crate::control::CellId;
use pdlang_front::compat::TableModel;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "symvals_tests.rs"]
mod symvals_tests;

#[cfg(test)]
#[path = "escq_tests.rs"]
mod escq_tests;

#[cfg(test)]
#[path = "seldollar_tests.rs"]
mod seldollar_tests;

#[cfg(test)]
#[path = "packarg_tests.rs"]
mod packarg_tests;

#[cfg(test)]
#[path = "tabname_tests.rs"]
mod tabname_tests;

#[cfg(test)]
#[path = "tabsigname_tests.rs"]
mod tabsigname_tests;

#[cfg(test)]
#[path = "tabsetsig_tests.rs"]
mod tabsetsig_tests;

#[cfg(test)]
#[path = "sendname_tests.rs"]
mod sendname_tests;

#[cfg(test)]
#[path = "namelessq_tests.rs"]
mod namelessq_tests;

#[cfg(test)]
#[path = "valfold_tests.rs"]
mod valfold_tests;

/// Read-only `text` (step S2 part 1): its lines' symbols are ids of this table.
#[path = "text.rs"]
pub(super) mod text;

/// `makefilename` over finite input sets (step S5 part 1): its strings are ids of this table.
#[path = "makefilename.rs"]
pub(super) mod makefilename;

/// The libpd / pdlang mode run-time queue's `[symbol]` (the one primitive of its expansion, [`pd_symbol_tmpl`]).
pub(crate) const PD_SYMBOL: &str = "@hv __pd_symbol";

/// The libpd / pdlang modes' connected `symbolatom`: Pd's symbol atom box (src/g_text.c `gatom_*` at f009fd8d), one
/// cell holding the shown symbol (the empty symbol at load: a saved atom box keeps no value). A bang outputs it; a
/// `symbol` message, a float, a list or a `float` message stores `atom_getsymbol` of the first atom (a float reads
/// `float`; `gatom_set`) and outputs it (`gatom_symbol`, `gatom_float`, `gatom_list`: an empty list is a bang);
/// `set` stores so without output (with no atom it does nothing); any other selector is Pd's `gatom: no method for
/// '<sel>'` post (the class has no anything method). The box's send name is a generated `send` after it.
pub(crate) const PD_SYMATOM: &str = "@hv __pd_symatom";

/// The body of the `symbol` box [`super::desugar::lower_pd_symbol_atoms`] makes of a connected `symbolatom`: its
/// expansion is [`PD_SYMATOM`], not Pd's `[symbol]` ([`pd_symbol_tmpl`]).
pub(crate) const PD_SYMATOM_TAG: &str = "@pd symbolatom";

/// Is `n` the `symbol` box of a lowered `symbolatom` ([`PD_SYMATOM_TAG`])?
pub(crate) fn is_symatom_box(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "symbol"
        && n.body.first().is_some_and(|b| b == PD_SYMATOM_TAG)
}

/// A fed pd-mode `symbolatom` the lowering leaves as it is ([`super::desugar::lower_pd_symbol_atoms`]): its send name
/// equal to its receive name, a name that is not a plain symbol (a `$` name, a number), a connection into it while it
/// has a receive name or out of it while it has a send name (Pd gives it no inlet / outlet then), a port other than
/// 0, or one that `-fhost-gui` lists with a name.
pub(crate) const PD_SYMBOLATOM_REFUSAL: &str = "a `symbolatom` whose send name is its receive name or is not a plain \
     symbol, or with a connection to a port vanilla Pd does not give it (an outlet beside a send name, an inlet \
     beside a receive name), is not lowered under -fcompat=libpd or pdlang (a fed symbol atom box whose outlet or \
     plain send name is used is lowered as Pd runs it)";

/// A `param` message into a lowered `symbolatom` (Pd's `gatom_param`, which edits the box's properties).
pub(crate) const PD_SYMATOM_PARAM_REFUSAL: &str =
    "a `param` message into a `symbolatom` (vanilla Pd edits the box's properties) is not lowered";

/// A message whose selector is a run-time symbol into a lowered `symbolatom` on the run-time queue.
pub(crate) const PD_SYMATOM_RTSEL_REFUSAL: &str =
    "a message whose selector is a run-time symbol into a `symbolatom` is not lowered by the run-time queue";

/// A run-time symbol reaching an object that does not lower one.
pub(crate) const QUEUE_SYMID_REFUSAL: &str = "a run-time symbol (a `symbol` box's stored value) into this object is \
     not lowered by the run-time queue (under -fcompat=libpd or pdlang it is lowered into `symbol`, `sel` / `select`, \
     `route`, `print`, `trigger`, `pack`, `spigot`, `send`, `makefilename`, a nameless `value`'s name inlet and a \
     message box)";

/// A `[symbol]` creation argument that is a nonzero number: Pd's `A_SYMBOL` argument is "bad arguments" (only a 0, an
/// unfilled `$` argument, reads as the empty symbol), so the box is not created.
pub(crate) const PD_SYMBOL_ARG_REFUSAL: &str =
    "a `symbol` creation argument that is a nonzero number: vanilla Pd \
     does not create the object (bad arguments)";

/// A message into `[symbol]`'s right inlet that is not a symbol: Pd's symbol inlet posts "inlet: expected 'symbol'".
pub(crate) const PD_SYMBOL_IN1_REFUSAL: &str =
    "a message other than a symbol into the right inlet of `symbol` \
     (vanilla Pd posts \"inlet: expected 'symbol'\") is not lowered";

/// A `symbol` message whose first argument is the word `bang` or a hash atom: the simulations do not carry it as a
/// symbol. A float argument is Pd's empty symbol (`pd_typedmess`, src/m_class.c) and is lowered.
pub(crate) const PD_SYMBOL_MSG_REFUSAL: &str =
    "a `symbol` message whose first argument is the word `bang` or a hash atom is not lowered";

/// A run-time symbol into `route` in a list whose first atom is a run-time float (hvcc's `__switchcase` reads such a
/// float as a possible `symbol` hash; Pd's `route_list` compares it with float arguments).
pub(crate) const QUEUE_SYMID_ROUTE_REFUSAL: &str =
    "a run-time symbol into `route` in a list whose first atom is a run-time float is not lowered by the run-time \
     queue";

/// A message whose selector is a run-time symbol into `sel` / `select` (Pd's `select` has no method for it: an
/// error post).
pub(crate) const PD_SEL_ANY_REFUSAL: &str =
    "a message whose selector is a run-time symbol into `sel` / `select` (vanilla Pd has no method for it and posts \
     an error) is not lowered";

/// A message whose selector is a run-time symbol into a `trigger` with an outlet other than `a` / `b` (Pd's
/// `trigger_anything` posts "trigger: generic messages can only be converted to 'b' or 'a'").
pub(crate) const PD_TRIGGER_ANY_REFUSAL: &str =
    "a message whose selector is a run-time symbol into a `trigger` with an outlet other than `a` or `b` (vanilla \
     Pd posts \"generic messages can only be converted to 'b' or 'a'\") is not lowered";

/// A selector a class expansion's `trigger` `s` outlet cannot convert (vanilla Pd's class posts its own error).
pub(crate) const PD_TRIGGER_S_REFUSAL: &str =
    "a message other than a bang, float, symbol or list into a `trigger` with an `s` outlet (vanilla Pd posts \
     \"generic messages can only be converted to 'b' or 'a'\") is not lowered";

/// A `float` message whose argument is not a float into a `trigger` with an `s` outlet on the run-time queue (Pd's
/// `pd_typedmess` posts a bad-arguments error, src/m_class.c line 1031, and the trigger does not run).
pub(crate) const PD_TRIGGER_S_BADARG_REFUSAL: &str =
    "a `float` message whose argument is not a float into a `trigger` with an `s` outlet (vanilla Pd posts \
     \"Bad arguments for message 'float' to object 'trigger'\") is not lowered";

/// A `float` message whose argument is not a float into a `trigger` with an `l` outlet (Pd's `pd_typedmess` posts
/// a bad-arguments error, src/m_class.c line 1031, and the trigger does not run).
pub(crate) const PD_TRIGGER_L_BADARG_REFUSAL: &str =
    "a `float` message whose argument is not a float into a `trigger` with an `l` outlet (vanilla Pd posts \
     \"Bad arguments for message 'float' to object 'trigger'\") is not lowered";

/// A pd-mode `pack` argument led by `p`: Pd's `pack_new` makes it a pointer slot, which holds a gpointer, and
/// pdlang has no pointers.
pub(crate) const PD_PACK_ARG_REFUSAL: &str =
    "a `pack` argument led by `p` (vanilla Pd makes it a pointer slot, which holds a pointer) is not lowered: \
     pdlang has no pointers";

/// A message into a symbol-slot `pack` of the wrong type for the slot it sets (Pd posts "pack_float: wrong type",
/// "pack_symbol: wrong type" or the inlet's "expected" error).
pub(crate) const PD_PACK_MSG_REFUSAL: &str =
    "a message into a `pack` with a symbol slot whose atom does not match the slot it sets (vanilla Pd posts \
     \"wrong type\" or \"inlet: expected\"), or a selector it has no method for, is not lowered";

/// A message into a one-argument `sel` that is neither a float, a symbol, a bang, a list nor a constant selector (Pd's
/// `sel1` has no other method; a bang is Pd's post, [`PD_SEL_BANG_POST`], another selector [`pd_sel_nomethod_qpost`],
/// a list `obj_list`'s): a run-time selector, or a `float` / `symbol` message whose argument is of the other type; or
/// into its right inlet one of the other type than its argument whose selector is a run-time symbol (any other is
/// Pd's "inlet: expected" post).
pub(crate) const PD_SEL1_MSG_REFUSAL: &str =
    "a message into a one-argument `sel` with a connected right inlet that is not a float or symbol, or into that \
     right inlet one that does not match the argument's type and whose selector is a run-time symbol (vanilla Pd \
     posts an error), is not lowered";

/// Pd's console post for a bang into `sel` / `select`, whose words the pd modes print as an `error` print: both
/// select classes (`sel1_class`, `sel2_class`, src/x_connective.c `select_setup`, class name `select`) have only a
/// float and a symbol method, so a bang falls through `pd_defaultbang` and `pd_defaultlist` to `pd_defaultanything`
/// (src/m_class.c), which posts this and sends nothing.
pub(crate) const PD_SEL_BANG_POST: [&str; 5] = ["select:", "no", "method", "for", "'bang'"];

/// [`PD_SEL_BANG_POST`] as the run-time queue's `error` print.
pub(crate) fn pd_sel_bang_qpost() -> QStmt {
    QStmt::Print {
        label: "error".to_string(),
        atoms: PD_SEL_BANG_POST
            .iter()
            .map(|w| QAtom::Sym(w.to_string()))
            .collect(),
    }
}

/// Does Pd's `select` take a message of selector `sel` without its `no method` post? Both select classes have a float
/// and a symbol method only (`select_setup`, src/x_connective.c), and a `list` reaches them through
/// `pd_defaultlist`; every other selector falls to `pd_defaultanything` (src/m_class.c), which posts
/// `select: no method for '<sel>'` and sends nothing.
pub(crate) fn pd_sel_has_method(sel: &str) -> bool {
    matches!(sel, "float" | "symbol" | "list")
}

/// The message a list `msg` on the run-time queue delivers to a pd-mode `sel` / `select`, the queue's form of the
/// static schedule's [`super::sim::pd_sel_list`] (its doc holds Pd's rule, src/m_class.c `pd_defaultlist`, src/m_obj.c
/// `obj_list`): a list is its first atom, a float or `symbol s` (a run-time symbol too), the empty list (a bare
/// `list`, [`super::qsim::is_pd_empty_list`]) a bang. A float-led list of two or more atoms has no `list` word on the
/// queue (`qsim::pd_box_list`). `multi` false (a one-case box, whose right inlet takes the second atom) keeps a list
/// of two or more atoms unchanged. `None`: unchanged.
pub(crate) fn pd_sel_list_q(msg: &[QAtom], multi: bool) -> Option<Vec<QAtom>> {
    let atoms = match msg.first() {
        Some(QAtom::Sym(s)) if s == "list" => msg.len() - 1,
        _ => msg.len(),
    };
    if atoms >= 2 && !multi {
        return None;
    }
    match msg {
        [QAtom::Sym(s)] if s == "list" => Some(vec![QAtom::Bang]),
        [QAtom::Sym(s), a @ QAtom::F(_), ..] if s == "list" => Some(vec![a.clone()]),
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_)), ..] if s == "list" => {
            Some(vec![QAtom::Sym("symbol".to_string()), a.clone()])
        }
        [a @ QAtom::F(_), _, ..] => Some(vec![a.clone()]),
        _ => None,
    }
}

/// Pd's `select: no method for '<sel>'` post for a selector [`pd_sel_has_method`] refuses, as the run-time queue's
/// `error` print.
pub(crate) fn pd_sel_nomethod_qpost(sel: &str) -> QStmt {
    QStmt::Print {
        label: "error".to_string(),
        atoms: super::prims::pd_nomethod_words("select", sel)
            .into_iter()
            .map(QAtom::Sym)
            .collect(),
    }
}

/// Is `node_name`, a node of the expansion of a user `class` box, the node that box's left inlet feeds, for a class
/// the pd modes answer a bang with Pd's post (`<class>: no method for 'bang'`, [`pd_bang_post_words`]) and nothing
/// sent? `moses`'s `t a a` (Pd's `moses_class` has only a float method, src/x_connective.c `moses_setup`, where
/// hvcc's template passes the bang to its `__if`). `sel` / `select` are answered at their `__switchcase`.
pub(crate) fn pd_no_bang_entry(class: &str, node_name: &str) -> bool {
    class == "moses" && node_name == "t"
}

/// The classes the pd modes build on the run-time queue whatever feeds them, and that have neither a bang, a list
/// nor an anything method (src/x_time.c `line_setup`, d_array.c `tabread*_setup` / `tabwrite_setup`, d_delay.c
/// `sigdelread_setup` at f009fd8d: a float method and selectors): one node each, named after the class (a control
/// `line` is the pd modes' [`super::prims::PD_LINE`]), a bang into its left inlet Pd's post. With
/// [`super::sim::PD_NO_BANG_CLASSES`], the queue's list ([`pd_no_bang_box_q`]).
pub(crate) const PD_NO_BANG_QUEUE_CLASSES: &[(&str, &str)] = &[
    (super::prims::PD_LINE, "line"),
    ("tabread", "tabread"),
    ("tabread4", "tabread4"),
    ("tabwrite", "tabwrite"),
    ("delread~", "delread~"),
];

/// The run-time queue's twin of the static schedule's entry rule (sim.rs `Sim::pd_no_bang_entry`): the box and its
/// class when a message out of `src` into (`dst`, `inlet`) enters the left inlet of a box of
/// [`super::sim::PD_NO_BANG_CLASSES`] or [`PD_NO_BANG_QUEUE_CLASSES`] from outside it (a connection inside the
/// box's own expansion is the template's).
pub(crate) fn pd_no_bang_box_q(
    origin: &super::SynOrigin,
    src: usize,
    dst: &Node,
    inlet: InletIdx,
) -> Option<(usize, &'static str)> {
    if dst.kind == NodeKind::Object {
        if let Some((_, c)) = PD_NO_BANG_QUEUE_CLASSES
            .iter()
            .find(|(n, _)| *n == dst.name)
        {
            let org = origin.get(&dst.index).map_or(dst.index, |o| o.0);
            let inside = origin.get(&src).is_some_and(|(o, _)| *o == org);
            return (inlet == InletIdx::new(0) && !inside).then_some((org, *c));
        }
    }
    let (org, class, entry) = match origin.get(&dst.index) {
        Some((org, c)) => (*org, c.as_str(), Some(dst.name.as_str())),
        None if dst.kind == NodeKind::Object => (dst.index, dst.name.as_str(), None),
        None => return None,
    };
    if inlet != InletIdx::new(0) || origin.get(&src).is_some_and(|(o, _)| *o == org) {
        return None;
    }
    super::sim::PD_NO_BANG_CLASSES
        .iter()
        .find(|(c, e)| *c == class && *e == entry)
        .map(|(c, _)| (org, *c))
}

/// The words of Pd's `pd_defaultanything` post (src/m_class.c) for a bang into a box of `class`.
pub(crate) fn pd_bang_post_words(class: &str) -> Vec<String> {
    [format!("{}:", class)]
        .into_iter()
        .chain(
            ["no", "method", "for", "'bang'"]
                .iter()
                .map(|s| s.to_string()),
        )
        .collect()
}

/// [`pd_bang_post_words`] as the run-time queue's `error` print.
pub(crate) fn pd_bang_qpost(class: &str) -> QStmt {
    QStmt::Print {
        label: "error".to_string(),
        atoms: pd_bang_post_words(class)
            .into_iter()
            .map(QAtom::Sym)
            .collect(),
    }
}

/// The pd-mode queue's one-argument `sel` / `select` with its right inlet connected (its one primitive,
/// [`pd_sel1_tmpl`]).
pub(crate) const PD_SEL1: &str = "@hv __pd_sel1";

/// The pd-mode queue's one-argument `route` with its right inlet connected (its one primitive,
/// [`pd_route1_tmpl`]).
pub(crate) const PD_ROUTE1: &str = "@hv __pd_route1";

/// A message into the right inlet of a one-argument float `route` whose selector is a run-time symbol (any other
/// message but a float is Pd's float inlet's post, "inlet: expected 'float'").
pub(crate) const PD_ROUTE1_MSG_REFUSAL: &str =
    "a message whose selector is a run-time symbol into the right inlet of a one-argument `route` (vanilla Pd \
     posts \"inlet: expected 'float'\") is not lowered";

/// A message whose selector is a run-time symbol into the right inlet of a one-argument symbol `route` (any other
/// message but a symbol is Pd's symbol inlet's post, "inlet: expected 'symbol'").
pub(crate) const PD_ROUTE1_SYM_MSG_REFUSAL: &str =
    "a message whose selector is a run-time symbol into the right inlet of a one-argument symbol `route` (vanilla \
     Pd posts \"inlet: expected 'symbol'\") is not lowered";

/// The static symbol table of a queue plan: id `k` names `names[k]`, id 0 the empty symbol, equal strings one id;
/// ids are given in the order the generation first needs them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymTab {
    names: Vec<String>,
    ids: HashMap<String, u32>,
}

impl SymTab {
    /// The id of `s`, given on first use (`gensym`'s one symbol per string). The table starts with the empty symbol.
    pub fn intern(&mut self, s: &str) -> u32 {
        if self.names.is_empty() {
            self.names.push(String::new());
            self.ids.insert(String::new(), 0);
        }
        if let Some(k) = self.ids.get(s) {
            return *k;
        }
        let k = self.names.len() as u32;
        self.names.push(s.to_string());
        self.ids.insert(s.to_string(), k);
        k
    }

    /// The strings by id (empty when no id was given).
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The id of `s` if it has one (no id is given).
    pub fn get(&self, s: &str) -> Option<u32> {
        if self.names.is_empty() {
            return s.is_empty().then_some(0);
        }
        self.ids.get(s).copied()
    }
}

/// The symbol Pd's `[symbol]` box holds for its argument as the file spells it: `binbuf_text` and `binbuf_restore`
/// (src/m_binbuf.c) take its escapes off, so `x\\\,y` is `x,y` and `\\\$0-c` the plain `$0-c`. A text that restores to
/// a dollar symbol (`\$1-x`, the front end's spelling of an unexpanded dollar) is kept as it is.
fn pd_symbol_arg(s: &str) -> String {
    use pdlang_front::pdlex::{restore_arg, Restored};
    match restore_arg(s) {
        Some(Restored::Symbol(r)) if s.contains('\\') => r,
        _ => s.to_string(),
    }
}

/// The pd-mode queue expansion of `[symbol]`: its two inlets and its outlet around one [`PD_SYMBOL`] holding the
/// creation symbol (`pdsymbol_new`, [`pd_symbol_arg`]). A connected `symbolatom` (a `symbol` box whose body is
/// [`PD_SYMATOM_TAG`], [`super::desugar::lower_pd_symbol_atoms`]) is its one inlet and its outlet around one
/// [`PD_SYMATOM`].
pub(super) fn pd_symbol_tmpl(n: &Node) -> Result<Tmpl, Diag> {
    if is_symatom_box(n) {
        return Ok(Tmpl {
            objs: vec![
                TObj::Inlet(0),
                TObj::Outlet(OutletIdx::new(0)),
                TObj::Obj(PD_SYMATOM.to_string(), Vec::new()),
            ],
            conns: vec![(0, 0, 2, 0), (2, 0, 1, 0)],
        });
    }
    let a = match n.args.first() {
        None => Vec::new(),
        Some(Arg::Sym(s)) => vec![Arg::Sym(pd_symbol_arg(s))],
        Some(Arg::Num(x)) if *x == 0.0 => Vec::new(),
        Some(_) => return Err(cerr::<Diag>(n, PD_SYMBOL_ARG_REFUSAL).code(Code::BadArgument)),
    };
    Ok(Tmpl {
        objs: vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Obj(PD_SYMBOL.to_string(), a),
        ],
        conns: vec![(0, 0, 3, 0), (1, 0, 3, 1), (3, 0, 2, 0)],
    })
}

/// A symbol a message names: a constant string or a run-time id.
enum SymIn {
    K(String),
    Id(QV),
}

/// What a message into `[symbol]`'s left inlet does: `None` = output the stored symbol (a bang, an empty list),
/// `Some(s)` = store `s` and output it.
fn pd_symbol_in0(msg: &[QAtom]) -> Result<Option<SymIn>, &'static str> {
    let k = |s: &str| Ok(Some(SymIn::K(s.to_string())));
    match msg {
        [] | [QAtom::Bang, ..] => Ok(None),
        [QAtom::Sym(s)] if s == "bang" || s == "list" => Ok(None),
        [QAtom::Sym(s)] | [QAtom::Sym(s), QAtom::F(_), ..] if s == "symbol" => k(""),
        [QAtom::Sym(s), QAtom::Sym(x), ..] if s == "symbol" => k(x),
        [QAtom::Sym(s), QAtom::Id(v), ..] if s == "symbol" => Ok(Some(SymIn::Id(v.clone()))),
        [QAtom::Sym(s), ..] if s == "symbol" => Err(PD_SYMBOL_MSG_REFUSAL),
        [QAtom::Sym(s), QAtom::Sym(x)] if s == "list" => k(x),
        [QAtom::Sym(s), QAtom::Id(v)] if s == "list" => Ok(Some(SymIn::Id(v.clone()))),
        [QAtom::F(_)] => k("float"),
        [QAtom::F(_), ..] => k("list"),
        [QAtom::Sym(s), ..] => k(s),
        [QAtom::Id(v), ..] => Ok(Some(SymIn::Id(v.clone()))),
    }
}

/// What a message into `[symbol]`'s right (symbol) inlet stores.
fn pd_symbol_in1(msg: &[QAtom]) -> Result<SymIn, &'static str> {
    match msg {
        [QAtom::Sym(s)] | [QAtom::Sym(s), QAtom::F(_), ..] if s == "symbol" => {
            Ok(SymIn::K(String::new()))
        }
        [QAtom::Sym(s), QAtom::Sym(x), ..] if s == "symbol" => Ok(SymIn::K(x.clone())),
        [QAtom::Sym(s), QAtom::Id(v), ..] if s == "symbol" => Ok(SymIn::Id(v.clone())),
        [QAtom::Sym(s), QAtom::Sym(x)] if s == "list" => Ok(SymIn::K(x.clone())),
        [QAtom::Sym(s), QAtom::Id(v)] if s == "list" => Ok(SymIn::Id(v.clone())),
        _ => Err(PD_SYMBOL_IN1_REFUSAL),
    }
}

/// What a message into a lowered `symbolatom` ([`PD_SYMATOM`]) does on the run-time queue.
enum AtomIn {
    /// Output the stored symbol (`gatom_bang`).
    Bang,
    /// Store the symbol and output it (`gatom_set`, then `gatom_bang`).
    Out(SymIn),
    /// Store the symbol, no output (`set`).
    Set(SymIn),
    /// Nothing (`set` with no atom).
    Nothing,
    /// Pd's `gatom: no method for '<sel>'` post.
    Post(String),
}

/// [`AtomIn`] of `msg` (the [`PD_SYMATOM`] doc): `atom_getsymbol` of the first atom (`gatom_set`), a float `float`;
/// or why it is refused (the text alone, the box not named).
fn pd_symatom_in(msg: &[QAtom]) -> Result<AtomIn, Diag> {
    let first = |rest: &[QAtom]| match rest.first() {
        Some(QAtom::Sym(x)) => Ok(SymIn::K(x.clone())),
        Some(QAtom::Id(v)) => Ok(SymIn::Id(v.clone())),
        Some(QAtom::F(_)) => Ok(SymIn::K("float".into())),
        _ => Err(Diag::from(PD_SYMBOL_MSG_REFUSAL)),
    };
    Ok(match msg {
        [] | [QAtom::Bang, ..] => AtomIn::Bang,
        [QAtom::Sym(s)] if s == "bang" || s == "list" => AtomIn::Bang,
        [QAtom::Sym(s)] | [QAtom::Sym(s), QAtom::F(_), ..] if s == "symbol" => {
            AtomIn::Out(SymIn::K(String::new()))
        }
        [QAtom::Sym(s), rest @ ..] if s == "symbol" || s == "list" => AtomIn::Out(first(rest)?),
        [QAtom::Sym(s), ..] if s == "float" => AtomIn::Out(SymIn::K("float".into())),
        [QAtom::F(_), ..] => AtomIn::Out(SymIn::K("float".into())),
        [QAtom::Sym(s)] if s == "set" => AtomIn::Nothing,
        [QAtom::Sym(s), rest @ ..] if s == "set" => AtomIn::Set(first(rest)?),
        [QAtom::Sym(s), ..] if s == "param" => return Err(PD_SYMATOM_PARAM_REFUSAL.into()),
        [QAtom::Sym(s), ..] => AtomIn::Post(s.clone()),
        [QAtom::Id(_), ..] => {
            return Err(Diag::from(PD_SYMATOM_RTSEL_REFUSAL).code(Code::RuntimeSymbol))
        }
    })
}

/// The atoms a pd-mode message box's `$k` names (module doc): `message_symbol` / `message_list` /
/// `message_anything` (src/g_text.c) pass `binbuf_eval` a symbol message's argument, and a list's or another
/// selector's atoms without the selector, and `message_bang` passes none. A message led by a symbol, constant or
/// run-time, is a selector and its arguments, so that symbol is dropped; a float or a list led by a float keeps its
/// atoms.
pub(super) fn pd_dollar_args(msg: &[QAtom]) -> &[QAtom] {
    match msg {
        [QAtom::Bang] => &[],
        [QAtom::Sym(_) | QAtom::Id(_), rest @ ..] => rest,
        _ => msg,
    }
}

/// The symbol a pd-mode `trigger`'s `s` outlet sends for `msg` (`trigger_list`, src/x_connective.c: the first atom
/// by `atom_getsymbol`, a float reading `float`; no atom (a bang, an empty list) `symbol`); `None` for a message
/// with another selector (`trigger_anything` posts).
fn pd_trigger_sym(msg: &[QAtom]) -> Option<QAtom> {
    let first = |rest: &[QAtom]| match rest.first() {
        None => QAtom::Sym("symbol".into()),
        Some(QAtom::F(_)) => QAtom::Sym("float".into()),
        Some(QAtom::Bang) => QAtom::Sym("bang".into()),
        Some(a) => a.clone(),
    };
    match msg {
        [] | [QAtom::Bang, ..] => Some(QAtom::Sym("symbol".into())),
        [QAtom::F(_), ..] => Some(QAtom::Sym("float".into())),
        [QAtom::Sym(s)] if s == "symbol" => Some(QAtom::Sym(String::new())),
        [QAtom::Sym(s), rest @ ..] if s == "symbol" || s == "list" => Some(first(rest)),
        _ => None,
    }
}

/// Is `a` a `pack` symbol-slot argument (Pd's `pack_new`: a symbol whose first letter is `s`)?
fn pack_sym_arg(a: &Arg) -> bool {
    matches!(a, Arg::Sym(s) if s.starts_with('s'))
}

/// Does a pd-mode `pack` take the symbol-slot lowering ([`pd_pack_tmpl`])?
pub(super) fn pd_pack_has_sym(n: &Node) -> bool {
    n.name == "pack" && n.args.iter().any(pack_sym_arg)
}

/// Is a pd-mode `__pack` one of [`pd_pack_tmpl`] (a symbol slot)?
pub(super) fn pd_pack_has_sym_slot(n: &Node) -> bool {
    n.args.iter().any(pack_sym_arg)
}

/// Is `a` a `pack` pointer-slot argument (Pd's `pack_new`: a symbol whose first letter is `p`)?
fn pack_ptr_arg(a: &Arg) -> bool {
    matches!(a, Arg::Sym(s) if s.starts_with('p'))
}

/// A pd-mode `pack` with no symbol slot ([`pd_pack_has_sym`] false) as Pd's `pack_new` reads its arguments: `None`
/// when each is a number, `f` or `float` (hvcc's `pack` template takes it as it is); else the node with each other
/// symbol written `f`, since Pd makes any symbol not led by `s` or `p` a float slot holding 0 (one not led by `f`
/// also posts "pack: <sym>: bad type" when the box is created, a post pdlang does not make). A pointer slot (a
/// symbol led by `p`) is refused ([`PD_PACK_ARG_REFUSAL`]).
pub(super) fn pd_pack_float_words(n: &Node) -> Result<Option<Node>, Diag> {
    if n.args.iter().any(pack_ptr_arg) {
        return Err(cerr(n, PD_PACK_ARG_REFUSAL));
    }
    let word = |a: &Arg| matches!(a, Arg::Sym(s) if s != "f" && s != "float");
    if !n.args.iter().any(word) {
        return Ok(None);
    }
    let mut x = n.clone();
    for a in x.args.iter_mut().filter(|a| word(a)) {
        *a = Arg::Sym("f".into());
    }
    Ok(Some(x))
}

/// The pd-mode queue expansion of a `pack` with a symbol slot (`pack_new`): hvcc's `__pack` shape (one inlet per
/// slot into it), each slot's argument `s` (a symbol slot) or its float (a number; 0 for any symbol not led by `s`
/// or `p`, Pd's float slot). A pointer slot (`p`) is refused ([`PD_PACK_ARG_REFUSAL`]).
pub(super) fn pd_pack_tmpl(n: &Node) -> Result<Tmpl, Diag> {
    let args: Vec<Arg> = n
        .args
        .iter()
        .map(|a| match a {
            Arg::Num(v) if v.is_finite() => Ok(Arg::Num(*v)),
            a if pack_sym_arg(a) => Ok(Arg::Sym("s".into())),
            a if pack_ptr_arg(a) => Err(cerr::<Diag>(n, PD_PACK_ARG_REFUSAL)),
            Arg::Sym(_) => Ok(Arg::Num(0.0)),
            _ => Err(cerr(n, PD_PACK_ARG_REFUSAL)),
        })
        .collect::<Result<_, _>>()?;
    let k = args.len();
    let mut objs: Vec<TObj> = (0..k).map(TObj::Inlet).collect();
    objs.push(TObj::Obj(super::HV_PACK.to_string(), args));
    objs.push(TObj::Outlet(OutletIdx::new(0)));
    let mut conns: Vec<(usize, usize, usize, usize)> = (0..k).map(|j| (j, 0, k, j)).collect();
    conns.push((k, 0, k + 1, 0));
    Ok(Tmpl { objs, conns })
}

/// The pd-mode queue expansion of a one-argument `sel` / `select` whose right inlet is connected (`sel1`): its two
/// inlets and outlets around one [`PD_SEL1`] holding the argument.
pub(super) fn pd_sel1_tmpl(n: &Node) -> Tmpl {
    Tmpl {
        objs: vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Outlet(OutletIdx::new(1)),
            TObj::Obj(PD_SEL1.to_string(), n.args.clone()),
        ],
        conns: vec![(0, 0, 4, 0), (1, 0, 4, 1), (4, 0, 2, 0), (4, 1, 3, 0)],
    }
}

/// May a list of two or more atoms reach the left inlet of the user box `x` of `p`? A one-argument `sel` /
/// `select` it may reach is [`PD_SEL1`] whatever its right inlet's wires: `obj_list` (src/m_obj.c at f009fd8d) gives
/// atom 1 of such a list to the right inlet, which replaces the case (`sel2`, a box of several cases, has no right
/// inlet). A conservative walk up the wires: a message box with a part of two or more atoms that is not led by a
/// selector other than `list`, a list-making class or any class not known to send one atom per message answers yes;
/// a `trigger`'s `a` / `l` outlet, a `route`, a `spigot`, a sub-patch's `inlet` / `outlet` and a `receive` (its
/// senders, or any message box with a `;` part) pass the question on. A host message is not walked: a float list a
/// host sends to a receive of such a box is compared by its first float, as on hvcc's switchcase. A box of another
/// box's expansion (`origin`) answers as its user box's class.
pub(super) fn pd_list_may_reach(
    p: &super::Patch,
    origin: &HashMap<usize, (usize, String)>,
    x: usize,
) -> bool {
    const ONE_ATOM: &[&str] = &[
        "f",
        "float",
        "i",
        "int",
        "+",
        "-",
        "*",
        "/",
        "pow",
        "max",
        "min",
        "==",
        "!=",
        ">",
        "<",
        ">=",
        "<=",
        "&&",
        "||",
        "&",
        "|",
        "<<",
        ">>",
        "%",
        "mod",
        "div",
        "sqrt",
        "abs",
        "exp",
        "log",
        "sin",
        "cos",
        "tan",
        "atan",
        "atan2",
        "wrap",
        "mtof",
        "ftom",
        "dbtopow",
        "dbtorms",
        "powtodb",
        "rmstodb",
        "sel",
        "select",
        "moses",
        "symbol",
        "bang",
        "b",
        "loadbang",
        "metro",
        "del",
        "delay",
        "timer",
        "random",
        "line",
        "change",
        "clip",
        "tgl",
        "toggle",
        "bng",
        "nbx",
        "hsl",
        "vsl",
        "hslider",
        "vslider",
        "hradio",
        "vradio",
        "hdl",
        "vdl",
        "notein",
        "ctlin",
        "bendin",
        "pgmin",
        "touchin",
        "polytouchin",
        "key",
        "keyup",
        "value",
        "v",
        "swap",
        "unpack",
        "until",
        "expr",
        "env~",
        "snapshot~",
        "threshold~",
        "makefilename",
        "floatatom",
        "symbolatom",
    ];
    let mut seen = std::collections::HashSet::new();
    let mut todo: Vec<(usize, Option<usize>)> = vec![(x, Some(0))];
    let any_semi = p.nodes.iter().any(|m| {
        m.kind == NodeKind::Placeholder && m.name == "msg" && m.body.iter().any(|t| t == "\\;")
    });
    while let Some((dst, inlet)) = todo.pop() {
        for e in p
            .edges
            .iter()
            .filter(|e| e.dst_node == dst && inlet.is_none_or(|i| e.dst_inlet == InletIdx::new(i)))
        {
            if !seen.insert((e.src_node, e.src_outlet)) {
                continue;
            }
            let Some(m) = p.node(e.src_node) else {
                return true;
            };
            if m.kind == NodeKind::Placeholder {
                if m.name == "msg" && msg_may_list(&m.body) || m.name == "listbox" {
                    return true;
                }
                continue;
            }
            let class = origin
                .get(&m.index)
                .map_or(m.name.as_str(), |(_, c)| c.as_str());
            match class {
                c if ONE_ATOM.contains(&c) => {}
                // inside a `route`'s expansion: the walk goes on through its nodes to the box's feeders
                "route" if origin.contains_key(&m.index) => todo.push((m.index, None)),
                "t" | "trigger" => {
                    let pass = match m.args.get(e.src_outlet.index()) {
                        Some(Arg::Sym(s)) => s.starts_with('a') || s.starts_with('l'),
                        _ => false,
                    };
                    if pass {
                        todo.push((m.index, Some(0)));
                    }
                }
                "route" | "spigot" => todo.push((m.index, Some(0))),
                "inlet" | "outlet" => todo.push((m.index, None)),
                "r" | "receive" => {
                    let Some(name) = m.args.first() else {
                        return true;
                    };
                    if any_semi {
                        return true;
                    }
                    for s in p.nodes.iter().filter(|s| {
                        s.kind == NodeKind::Object
                            && matches!(s.name.as_str(), "s" | "send")
                            && s.args.first() == Some(name)
                    }) {
                        todo.push((s.index, Some(0)));
                    }
                }
                _ => return true,
            }
        }
    }
    false
}

/// Does a message box of `body` (its raw tokens) send a list of two or more atoms: a part (between `\,`, before the
/// first `\;`) of two or more atoms led by a float or a `$` argument, or `list` and two or more atoms?
fn msg_may_list(body: &[String]) -> bool {
    let end = body.iter().position(|t| t == "\\;").unwrap_or(body.len());
    body[..end].split(|t| t == "\\,").any(|part| match part {
        [l, _, _, ..] if l == "list" => true,
        [a, _, ..] => a.contains('$') || a.parse::<f64>().is_ok(),
        _ => false,
    })
}

/// The pd-mode queue expansion of a one-argument `route` whose right inlet is connected: its two inlets and
/// outlets around one [`PD_ROUTE1`] holding the case.
pub(super) fn pd_route1_tmpl(n: &Node) -> Tmpl {
    Tmpl {
        objs: vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Outlet(OutletIdx::new(0)),
            TObj::Outlet(OutletIdx::new(1)),
            TObj::Obj(PD_ROUTE1.to_string(), n.args.clone()),
        ],
        conns: vec![(0, 0, 4, 0), (1, 0, 4, 1), (4, 0, 2, 0), (4, 1, 3, 0)],
    }
}

/// The queue's atoms as Pd's `route` types them: a run-time float is a float, a run-time id a symbol whose text is
/// known at run time only.
impl super::prims::PdRouteAtom for QAtom {
    fn pd_kind(&self) -> super::prims::PdKind<'_> {
        use super::prims::PdKind;
        match self {
            QAtom::Bang => PdKind::Bang,
            QAtom::F(_) => PdKind::Float,
            QAtom::Sym(s) => PdKind::Sym(Some(s.as_str())),
            QAtom::Id(_) => PdKind::Sym(None),
        }
    }
    fn pd_sym(s: &str) -> Self {
        QAtom::Sym(s.to_string())
    }
    fn pd_bang() -> Self {
        QAtom::Bang
    }
    fn pd_zero() -> Self {
        QAtom::F(QV::K(0.0))
    }
}

/// A one-symbol message's symbol: `symbol x` (or `symbol` alone, the empty symbol) or a one-symbol list. A `bang`
/// atom there (as the message parser holds the word) is the symbol `bang`.
fn one_sym(msg: &[QAtom]) -> Option<QAtom> {
    match msg {
        [QAtom::Sym(s)] if s == "symbol" => Some(QAtom::Sym(String::new())),
        [QAtom::Sym(s), QAtom::Bang] if s == "symbol" || s == "list" => {
            Some(QAtom::Sym("bang".into()))
        }
        [QAtom::Sym(s), QAtom::Bang, ..] if s == "symbol" => Some(QAtom::Sym("bang".into())),
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_))] if s == "symbol" || s == "list" => {
            Some(a.clone())
        }
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_)), ..] if s == "symbol" => Some(a.clone()),
        _ => None,
    }
}

/// A one-float message's float: a float or a one-float list.
fn one_f(msg: &[QAtom]) -> Option<QV> {
    match msg {
        [QAtom::F(v)] => Some(v.clone()),
        [QAtom::Sym(s), QAtom::F(v)] if s == "list" || s == "float" => Some(v.clone()),
        _ => None,
    }
}

/// The selector Pd names for `msg` when a float or symbol inlet has no method for it: `floatinlet_class` and
/// `symbolinlet_class` (src/m_obj.c at f009fd8d) have their one typed method and `inlet_wrong` as their anything
/// method, which `pd_defaultbang`, `pd_defaultfloat`, `pd_defaultsymbol` and `pd_defaultlist` (src/m_class.c) reach
/// with `bang`, `float`, `symbol` and `list` (a list of other than one atom of the inlet's type). `None` for a
/// message whose selector is a run-time symbol.
fn inlet_wrong_sel(msg: &[QAtom]) -> Option<String> {
    match msg {
        [QAtom::Bang] => Some("bang".into()),
        [QAtom::F(_)] => Some("float".into()),
        [QAtom::F(_), ..] => Some("list".into()),
        [QAtom::Sym(s), ..] => Some(s.clone()),
        _ => None,
    }
}

/// The float a float inlet stores for `msg`: one float, a one-float list, or a bare `float` (`pd_typedmess`,
/// src/m_class.c, calls the float method with 0 for `float` without an argument).
fn inlet_f(msg: &[QAtom]) -> Option<QV> {
    match msg {
        [QAtom::Sym(s)] if s == "float" => Some(QV::K(0.0)),
        _ => one_f(msg),
    }
}

/// Pd's `inlet_wrong` post (src/m_obj.c: "inlet: expected '<type>' but got '<selector>'") as the run-time queue's
/// `error` print, for a message into an inlet of type `expected` that has no method for selector `got`.
fn pd_inlet_wrong_qpost(expected: &str, got: &str) -> QStmt {
    let words = [
        "inlet:",
        "expected",
        &format!("'{}'", expected),
        "but",
        "got",
    ];
    QStmt::Print {
        label: "error".to_string(),
        atoms: words
            .iter()
            .map(|w| w.to_string())
            .chain([format!("'{}'", got)])
            .map(QAtom::Sym)
            .collect(),
    }
}

impl<'a> QSim<'a> {
    /// The value of a symbol atom: a constant's id, or the run-time id.
    pub(super) fn sym_qv(&mut self, a: &QAtom) -> QV {
        match a {
            QAtom::Id(v) => v.clone(),
            QAtom::Sym(s) => QV::K(self.syms.intern(s) as f32),
            _ => unreachable!("sym_qv: not a symbol atom"),
        }
    }

    /// A pd-mode `trigger`'s `s` outlet `k` (module doc): the symbol message, or `trigger_anything`'s post for a
    /// message whose selector is not bang, float, symbol or list. A `trigger` of a class's expansion refuses that
    /// message (vanilla Pd's class posts its own error, not the trigger's).
    pub(super) fn pd_trigger_s(
        &mut self,
        n: &Node,
        k: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let generic = super::qsim::pd_trigger_ql(msg) == super::msg::PdTrigL::Generic;
        match pd_trigger_sym(msg) {
            Some(s) => self.emit(
                n.index,
                OutletIdx::new(k),
                &[QAtom::Sym("symbol".into()), s],
                out,
                depth,
            ),
            None if generic && !self.origin.contains_key(&n.index) => {
                self.pd_trigger_any_qpost(out)
            }
            None if generic => Err(cerr::<Diag>(n, PD_TRIGGER_S_REFUSAL).code(Code::NoMethod)),
            None => Err(cerr(n, PD_TRIGGER_S_BADARG_REFUSAL)),
        }
    }

    /// Pd's `trigger_anything` post (src/x_connective.c line 1074) for one pd-mode `trigger` outlet other than `a`
    /// or `b`, as an `error` print: the outlet sends nothing.
    pub(super) fn pd_trigger_any_qpost(&mut self, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        let atoms = super::msg::pd_trigger_any_words()
            .into_iter()
            .map(QAtom::Sym)
            .collect();
        self.push(
            out,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )
    }

    /// A pd-mode `route` (its `__switchcase ... route`) on a symbol message or a message whose selector is a
    /// run-time symbol (module doc); `false` (nothing done) for any other message, which keeps hvcc's lowering.
    pub(super) fn pd_route_sym(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<bool, Diag> {
        let node = n.index;
        let k = n.args.len();
        let sym_args = matches!(n.args.first(), Some(Arg::Sym(_)));
        if sym_args {
            return self.pd_route_types_q(n, msg, out, depth).map(|_| true);
        }
        if let [QAtom::Sym(s), ..] = msg {
            if s != "symbol" {
                return Ok(false);
            }
            // A float `route`'s `route_list` with one symbol atom (`pd_defaultsymbol`) rejects it: the reject
            // outlet sends the one-symbol list, which every lowered consumer reads as `symbol x`.
            let Some(a) = one_sym(msg) else {
                return Ok(false);
            };
            self.emit(
                node,
                OutletIdx::new(k),
                &[QAtom::Sym("symbol".into()), a],
                out,
                depth,
            )?;
            return Ok(true);
        }
        let v = match msg.first() {
            Some(QAtom::Id(v)) => v.clone(),
            _ => return Ok(false),
        };
        // A float `route`'s `route_anything` rejects every selector (`sel_id` finds no symbol case).
        self.sel_id(n, msg, &v, out, depth)?;
        Ok(true)
    }

    /// A pd-mode `route` with a symbol first argument (its `__switchcase ... route`) on `msg`: Pd's `route_list` /
    /// `route_anything` by type and selector ([`super::prims::pd_route_types`]). A case's output leaves by its
    /// `__slice`'s outlet (the message is already what Pd's outlet sends, so the slice's selector drop is passed
    /// by), the reject outlet's by the switchcase's own. A run-time selector is `route_anything` at run time: the
    /// selector against each symbol argument ([`QSim::sel_id`]; a float argument is the empty symbol,
    /// `atom_getsymbolarg`), a case sending the rest through its `__slice`, the reject outlet the whole message.
    fn pd_route_types_q(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::prims::{pd_route_types, PdRoute};
        let node = n.index;
        let k = n.args.len();
        match pd_route_types(&n.args, msg).map_err(|e| super::prims::pd_route_refusal(n, e))? {
            PdRoute::Nothing => Ok(()),
            PdRoute::RunTimeSel => {
                let v = match msg.first() {
                    Some(QAtom::Id(v)) => v.clone(),
                    _ => return Err(cerr(n, "a run-time selector that is not an id (internal)")),
                };
                self.sel_id(n, msg, &v, out, depth)
            }
            PdRoute::Out(i, m) if i == k => self.emit(node, OutletIdx::new(k), &m, out, depth),
            PdRoute::Out(i, m) => {
                let dsts = self
                    .out
                    .get(&(node, OutletIdx::new(i)))
                    .cloned()
                    .unwrap_or_default();
                for (d, _) in dsts {
                    if self.node(d)?.name != super::HV_SLICE {
                        return Err(cerr(
                            n,
                            "a `route` case outlet without its `__slice` (internal)",
                        ));
                    }
                    self.emit(d, OutletIdx::new(0), &m, out, depth + 1)?;
                }
                Ok(())
            }
        }
    }

    /// A pd-mode `pack` with a symbol slot (`HV_PACK` from [`pd_pack_tmpl`]; module doc).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_pack_q(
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
        let is_sym: Vec<bool> = n.args.iter().map(pack_sym_arg).collect();
        let mut cells = Vec::with_capacity(width);
        for (i, (a, s)) in n.args.iter().zip(&is_sym).enumerate() {
            if let Some(c) = self.pack_cells.get(&(node, i)) {
                cells.push(*c);
                continue;
            }
            // `pack_new`: a symbol slot starts as the symbol `symbol`, a float slot as its argument.
            let init = if *s {
                self.syms.intern("symbol") as f32
            } else {
                super::c_float_literal(a.as_num().unwrap_or(0.0))
            };
            let c = self.cells.len() as u32;
            self.cells.push(init);
            self.pack_cells.insert((node, i), c);
            cells.push(c);
        }
        let refuse = || cerr::<Diag>(n, PD_PACK_MSG_REFUSAL).code(Code::NoMethod);
        // The value an atom stores in slot `i`, if it has the slot's type.
        let slot = |s: &mut Self, i: usize, a: &QAtom| -> Result<QV, Diag> {
            match (is_sym[i], a) {
                (false, QAtom::F(v)) => Ok(v.clone()),
                (true, QAtom::Sym(_) | QAtom::Id(_)) => Ok(s.sym_qv(a)),
                _ => Err(refuse()),
            }
        };
        if inlet > InletIdx::new(0) {
            // A float inlet (`floatinlet_new`) or a symbol inlet (`symbolinlet_new`).
            let a = if is_sym[inlet.index()] {
                one_sym(msg).ok_or_else(refuse)?
            } else {
                QAtom::F(one_f(msg).ok_or_else(refuse)?)
            };
            let v = slot(self, inlet.index(), &a)?;
            return self.push(
                out,
                QStmt::Store(CellId::from_untyped(cells[inlet.index()]), v),
            );
        }
        // `pack_float` / `pack_symbol` set slot 0; a list is `obj_list` (atoms 1.. into the inlets, extra atoms
        // dropped, then atom 0 into slot 0); another selector is `pack_anything`, the list of it and its atoms.
        let atoms: Vec<QAtom> = match msg {
            [QAtom::Bang] => Vec::new(),
            [QAtom::Sym(s)] if s == "bang" || s == "list" => Vec::new(),
            [QAtom::Sym(s), ..] if s == "symbol" => vec![one_sym(msg).ok_or_else(refuse)?],
            [QAtom::Sym(s), rest @ ..] if s == "list" || s == "float" => rest.to_vec(),
            [QAtom::F(_), ..] | [QAtom::Sym(_), ..] | [QAtom::Id(_), ..] => msg.to_vec(),
            _ => return Err(refuse()),
        };
        let mut stores = Vec::new();
        for (i, a) in atoms.iter().enumerate().skip(1).take(width - 1) {
            stores.push((cells[i], slot(self, i, a)?));
        }
        if let Some(a) = atoms.first() {
            stores.push((cells[0], slot(self, 0, a)?));
        }
        for (c, v) in stores {
            self.push(out, QStmt::Store(CellId::from_untyped(c), v))?;
        }
        // `pack_bang`: `outlet_list` of every slot. A list whose first atom is a symbol carries the `list`
        // selector; a one-symbol list is read as `symbol x`.
        let mut m = Vec::with_capacity(width + 1);
        if is_sym[0] {
            m.push(QAtom::Sym(
                if width == 1 { "symbol" } else { "list" }.into(),
            ));
        }
        for (i, c) in cells.iter().enumerate() {
            let v = self.let_(out, QE::Load(CellId::from_untyped(*c)))?;
            m.push(if is_sym[i] { QAtom::Id(v) } else { QAtom::F(v) });
        }
        self.emit(node, OutletIdx::new(0), &m, out, depth)
    }

    /// A pd-mode one-argument `sel` with its right inlet connected ([`PD_SEL1`], module doc). A bang into inlet 0
    /// is Pd's post and sends nothing ([`PD_SEL_BANG_POST`]), as on every other pd-mode `sel` path, rather than a
    /// refusal: Pd accepts the patch and only posts, so the build does too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_sel1_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sym = matches!(n.args.first(), Some(Arg::Sym(_)));
        let init = match n.args.first() {
            Some(Arg::Sym(s)) => self.syms.intern(s) as f32,
            Some(Arg::Num(x)) => *x as f32,
            None => 0.0,
        };
        let c = self.cell(node, init);
        let refuse = || cerr::<Diag>(n, PD_SEL1_MSG_REFUSAL).code(Code::RuntimeSymbol);
        let (f, s) = (one_f(msg), one_sym(msg));
        match inlet.index() {
            1 => {
                // `floatinlet_new` / `symbolinlet_new`: a message of the argument's type stores, any other is
                // Pd's `inlet_wrong` post.
                let v = match (sym, inlet_f(msg), s) {
                    (false, Some(v), _) => v,
                    (true, _, Some(a)) => self.sym_qv(&a),
                    _ => {
                        let got = inlet_wrong_sel(msg).ok_or_else(refuse)?;
                        let expected = if sym { "symbol" } else { "float" };
                        return self.push(out, pd_inlet_wrong_qpost(expected, &got));
                    }
                };
                self.push(out, QStmt::Store(CellId::from_untyped(c), v))
            }
            0 => {
                // A bang: Pd's post and no output ([`PD_SEL_BANG_POST`]), as a multi-case `sel` on the queue; so is
                // any selector but `float`, `symbol` and `list` ([`pd_sel_nomethod_qpost`]).
                if matches!(msg, [QAtom::Bang]) {
                    return self.push(out, pd_sel_bang_qpost());
                }
                if let Some(QAtom::Sym(s)) = msg.first() {
                    if !pd_sel_has_method(s) {
                        return self.push(out, pd_sel_nomethod_qpost(s));
                    }
                }
                // A list of none or 2 or more atoms: `sel1` has no list method, so `pd_defaultlist` hands it to
                // `obj_list` (src/m_obj.c at f009fd8d): an empty list is a bang (`pd_emptylist`, the post above);
                // otherwise atom 1 goes into the right inlet (`pd_float` / `pd_symbol`, the atoms past it dropped),
                // then atom 0 into the left inlet.
                let list: Option<&[QAtom]> = match msg {
                    [QAtom::Sym(s)] if s == "list" => Some(&[]),
                    [QAtom::Sym(s), rest @ ..] if s == "list" && rest.len() >= 2 => Some(rest),
                    [QAtom::F(_), _, ..] => Some(msg),
                    _ => None,
                };
                if let Some(atoms) = list {
                    let [a0, a1, ..] = atoms else {
                        return self.push(out, pd_sel_bang_qpost());
                    };
                    let one = |a: &QAtom| match a {
                        QAtom::F(v) => vec![QAtom::F(v.clone())],
                        QAtom::Bang => vec![QAtom::Sym("symbol".into()), QAtom::Sym("bang".into())],
                        a => vec![QAtom::Sym("symbol".into()), a.clone()],
                    };
                    let (m0, m1) = (one(a0), one(a1));
                    self.pd_sel1_q(node, n, InletIdx::new(1), &m1, out, depth)?;
                    return self.pd_sel1_q(node, n, InletIdx::new(0), &m0, out, depth);
                }
                // `sel1_float` / `sel1_symbol`: a bang on a match, else the message on the reject outlet.
                let (v, rej, is_f) = match (f, s) {
                    (Some(v), _) => (v.clone(), vec![QAtom::F(v)], true),
                    (_, Some(a)) => (
                        self.sym_qv(&a),
                        vec![QAtom::Sym("symbol".into()), a.clone()],
                        false,
                    ),
                    _ => return Err(refuse()),
                };
                if is_f != sym {
                    // A message that can never equal the case the cell holds here, or always does, takes one outlet
                    // (`qrange`). A float misses only when it is ordered below or above the case: a NaN on either
                    // side matches ([`QSim::pd_case_ne`]).
                    use super::qsim::qrange::{decide_cmp, RQ};
                    use super::BinOp;
                    let (rv, rc) = (self.rng_v(out, &v), self.rng(out, RQ::Cell(c)));
                    let miss = if is_f {
                        [BinOp::Lt, BinOp::Gt]
                            .iter()
                            .any(|op| decide_cmp(*op, &rv, &rc) == Some(true))
                    } else {
                        decide_cmp(BinOp::Eq, &rv, &rc) == Some(false)
                    };
                    let hit = decide_cmp(BinOp::Eq, &rv, &rc) == Some(true);
                    if rv.varies() || rc.varies() {
                        if hit {
                            return self.emit(node, OutletIdx::new(0), &[QAtom::Bang], out, depth);
                        }
                        if miss {
                            return self.emit(node, OutletIdx::new(1), &rej, out, depth);
                        }
                    }
                }
                let mut b = Vec::new();
                self.emit(node, OutletIdx::new(1), &rej, &mut b, depth)?;
                if is_f == sym {
                    // The message's type is not the argument's: always the reject outlet.
                    for st in b {
                        self.push(out, st)?;
                    }
                    return Ok(());
                }
                let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let mut a = Vec::new();
                self.emit(node, OutletIdx::new(0), &[QAtom::Bang], &mut a, depth)?;
                if is_f {
                    let ne = self.pd_case_ne(out, v, k)?;
                    return self.push(out, QStmt::If(super::QCond::NonZero(ne), b, a));
                }
                // Two symbol ids are equal exactly when the symbols are (module doc).
                let eq = self.bin(n, out, super::BinOp::Eq, v, k)?;
                self.push(out, QStmt::If(super::QCond::NonZero(eq), a, b))
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`sel` has no inlet {}", inlet)).code(Code::HvccPort))
            }
        }
    }

    /// A pd-mode one-argument float `route` with its right inlet connected ([`PD_ROUTE1`], module doc): Pd's
    /// `route_list` / `route_anything` for a float `route` (x_connective.c), its case in a cell the right inlet's
    /// `floatinlet_new` sets. A symbol argument is [`QSim::pd_route1_sym_q`]'s.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_route1_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let Some(Arg::Sym(s)) = n.args.first() {
            let init = self.syms.intern(s) as f32;
            let c = self.cell(node, init);
            return self.pd_route1_sym_q(node, n, c, inlet, msg, out, depth);
        }
        let init = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0);
        let c = self.cell(node, super::c_float_literal(init));
        match inlet.index() {
            1 => {
                // `floatinlet_new`: a float stores, any other message is Pd's `inlet_wrong` post.
                if let Some(v) = inlet_f(msg) {
                    return self.push(out, QStmt::Store(CellId::from_untyped(c), v));
                }
                let got = inlet_wrong_sel(msg).ok_or_else(|| {
                    cerr::<Diag>(n, PD_ROUTE1_MSG_REFUSAL).code(Code::RuntimeSymbol)
                })?;
                self.push(out, pd_inlet_wrong_qpost("float", &got))
            }
            0 => {
                // The list's atoms (a float, a list or a `float` message); anything else is not a list of a float
                // first: a bang (the empty list) and a symbol (a one-symbol list) are rejected as they are, as is a
                // message with another selector (`route_anything`: a float `route` matches no selector).
                let atoms = match msg {
                    [QAtom::F(_), ..] => msg,
                    [QAtom::Sym(s), rest @ ..]
                        if (s == "list" || s == "float")
                            && matches!(rest.first(), Some(QAtom::F(_))) =>
                    {
                        rest
                    }
                    [QAtom::Sym(s)] if s == "bang" || s == "list" => {
                        return self.emit(node, OutletIdx::new(1), &[QAtom::Bang], out, depth)
                    }
                    _ => return self.emit(node, OutletIdx::new(1), msg, out, depth),
                };
                let QAtom::F(v) = &atoms[0] else {
                    unreachable!("a float first")
                };
                let v = v.clone();
                // A match sends the rest (`outlet_list`, or `outlet_anything` when it starts with a symbol; a bang
                // when nothing is left), a miss the whole list on the reject outlet.
                let rest: Vec<QAtom> = if atoms.len() > 1 {
                    atoms[1..].to_vec()
                } else {
                    vec![QAtom::Bang]
                };
                let mut a = Vec::new();
                self.emit(node, OutletIdx::new(0), &rest, &mut a, depth)?;
                let mut b = Vec::new();
                self.emit(node, OutletIdx::new(1), atoms, &mut b, depth)?;
                let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let ne = self.pd_case_ne(out, v, k)?;
                self.push(out, QStmt::If(super::QCond::NonZero(ne), b, a))
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`route` has no inlet {}", inlet))
                    .code(Code::HvccPort))
            }
        }
    }

    /// A pd-mode one-argument symbol `route` with its right inlet connected ([`PD_ROUTE1`], module doc), its case
    /// the symbol id in cell `c`: the right inlet is `route_new`'s `symbolinlet_new`, the left inlet Pd's
    /// `route_anything` / `route_list` for a symbol `route` against the case at run time
    /// ([`super::prims::pd_route_key`]).
    #[allow(clippy::too_many_arguments)]
    fn pd_route1_sym_q(
        &mut self,
        node: usize,
        n: &Node,
        c: u32,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        use super::prims::{pd_route_key, PdRouteKey};
        match inlet.index() {
            1 => {
                // `symbolinlet_symbol` stores a symbol (a one-symbol list reaches it, `pd_defaultlist`); any other
                // message is Pd's `inlet_wrong` post.
                if let Some(a) = one_sym(msg) {
                    let v = self.sym_qv(&a);
                    return self.push(out, QStmt::Store(CellId::from_untyped(c), v));
                }
                let got = inlet_wrong_sel(msg).ok_or_else(|| {
                    cerr::<Diag>(n, PD_ROUTE1_SYM_MSG_REFUSAL).code(Code::RuntimeSymbol)
                })?;
                self.push(out, pd_inlet_wrong_qpost("symbol", &got))
            }
            0 => {
                let (v, hit, rej) =
                    match pd_route_key(msg).map_err(|e| super::prims::pd_route_refusal(n, e))? {
                        PdRouteKey::Nothing => return Ok(()),
                        PdRouteKey::RunTimeSel => {
                            let QAtom::Id(v) = &msg[0] else {
                                return Err(cerr(
                                    n,
                                    "a run-time selector that is not an id (internal)",
                                ));
                            };
                            // `route_anything`: the rest (`outlet_anything` when a symbol leads it, else
                            // `outlet_list`, a bang when it is empty), or the whole message.
                            let rest = if msg.len() > 1 {
                                msg[1..].to_vec()
                            } else {
                                vec![QAtom::Bang]
                            };
                            (v.clone(), rest, msg.to_vec())
                        }
                        PdRouteKey::Keyed { key, hit, rej } => {
                            (QV::K(self.syms.intern(&key) as f32), hit, rej)
                        }
                    };
                let mut a = Vec::new();
                self.emit(node, OutletIdx::new(0), &hit, &mut a, depth)?;
                let mut b = Vec::new();
                self.emit(node, OutletIdx::new(1), &rej, &mut b, depth)?;
                // Two symbol ids are equal exactly when the symbols are (module doc).
                let k = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let eq = self.bin(n, out, super::BinOp::Eq, v, k)?;
                self.push(out, QStmt::If(super::QCond::NonZero(eq), a, b))
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`route` has no inlet {}", inlet))
                    .code(Code::HvccPort))
            }
        }
    }

    /// The test that a float `v` misses the case `k` of a one-case float `sel` / `route` ([`PD_SEL1`],
    /// [`PD_ROUTE1`]), as libpd compares: `sel1_float`'s and `route_list`'s `==` (src/x_connective.c at f009fd8d)
    /// is `comiss` and `je` alone in its `-ffast-math` build, true for an unordered compare, so a NaN on either side
    /// matches; a miss is `v < k || v > k`, which is also false for -0 against 0.
    fn pd_case_ne(&mut self, out: &mut Vec<QStmt>, v: QV, k: QV) -> Result<QV, Diag> {
        use super::BinOp;
        let lt = self.let_(out, QE::Bin(BinOp::Lt, v.clone(), k.clone()))?;
        let gt = self.let_(out, QE::Bin(BinOp::Gt, v, k))?;
        self.let_(out, QE::Bin(BinOp::LogOr, lt, gt))
    }

    /// May a message holding a run-time symbol reach inlet `inlet` of `n`? (Checked before any object's dispatch, so
    /// no other lowering sees a [`QAtom::Id`].)
    pub(super) fn takes_sym_id(&self, n: &Node, inlet: InletIdx) -> bool {
        let nm = n.name.as_str();
        if n.kind == NodeKind::Placeholder {
            return nm == "msg";
        }
        nm == PD_SYMBOL
            || nm == PD_SYMATOM
            || nm == PD_SEL1
            || nm == PD_ROUTE1
            // a `route` case's `__slice` (it drops the selector); `unpack`'s slices would make a lone symbol
            // atom a selector
            || (nm == super::HV_SLICE
                && matches!(self.origin.get(&n.index), Some((_, o)) if o == "route"))
            || (nm == super::HV_PACK && n.args.iter().any(pack_sym_arg))
            || nm.starts_with(super::HV_SWITCH)
            || nm == super::HV_CAST_B
            || super::is_bang_obj(n)
            || (nm == super::HV_IF && inlet == InletIdx::new(0))
            || nm == "print"
            // `text search`'s list method compares a symbol key with the lines' symbols (symvals/text.rs)
            || (inlet == InletIdx::new(0)
                && text::is_pd_text_box(n)
                && matches!(text::text_box(n), Ok(text::TextBox::Search { .. })))
            // `text set` / `text insert` store a run-time symbol's id in the text's cells (symvals/text.rs)
            || (inlet == InletIdx::new(0)
                && text::is_pd_text_box(n)
                && matches!(
                    text::text_box(n),
                    Ok(text::TextBox::Set { .. } | text::TextBox::Insert { .. })
                ))
            || makefilename::is_pd_mkfn_box(n)
            // ELSE's `dollsym` realises a run-time symbol over its id's finite set (dollsym.rs)
            || super::dollsym::is_else_dollsym(n)
            // ELSE's `format` formats a run-time symbol into `%s` over its id's finite set (elseformat.rs)
            || super::elseformat::is_else_format(n)
            // ELSE's `receiver` binds a run-time symbol's name and passes on what its names get (elsereceiver.rs)
            || super::elsereceiver::is_else_receiver(n)
            // a control table box's `set <id>` (its table-name switch, `QSim::pd_tab_set_rt`)
            || (inlet == InletIdx::new(0)
                && n.kind == NodeKind::Object
                && matches!(nm, "tabread" | "tabread4" | "tabwrite")
                && self.p.compat.rules().table_model() == TableModel::Pd)
            // a signal table reader's `set <id>` (its selector switch, `pd_sig_tab_set_rt`)
            || (inlet == InletIdx::new(0)
                && self.p.compat.rules().table_model() == TableModel::Pd
                && super::build_queue::q_tabsel_target(self.p, n))
            // an `array` box's table-name inlet (`QSim::pd_array_name_rt_q`)
            || (self.p.compat.rules().table_model() == TableModel::Pd
                && super::prims::pd_array_rt_name_inlet(self.p, n) == Some(inlet))
            // a `text` client's name inlet (`QSim::pd_text_rt_q`)
            || (self.p.compat.rules().table_model() == TableModel::Pd
                && text::text_rt_name_inlet(self.p, n) == Some(inlet))
            // a nameless `value`'s name inlet (its name switch)
            || (inlet == InletIdx::new(1) && is_pd_value_switch(self.p, n))
            || nm == "t"
            || nm == "trigger"
            || (matches!(nm, "s" | "send")
                && !self.host_send.contains_key(&n.index)
                && !self.param_send.contains_key(&n.index))
    }

    /// `[symbol]` ([`PD_SYMBOL`], module doc).
    pub(super) fn pd_symbol_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let init = match n.args.first() {
            Some(Arg::Sym(s)) => self.syms.intern(s),
            _ => 0,
        };
        let c = self.cell(node, init as f32);
        let set = match inlet.index() {
            0 => pd_symbol_in0(msg).map_err(|w| cerr::<Diag>(n, w))?,
            1 => {
                let s = pd_symbol_in1(msg).map_err(|w| cerr::<Diag>(n, w).code(Code::NoMethod))?;
                return match s {
                    SymIn::K(s) => {
                        let k = self.syms.intern(&s);
                        self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(k as f32)))
                    }
                    SymIn::Id(v) => self.push(out, QStmt::Store(CellId::from_untyped(c), v)),
                };
            }
            _ => {
                return Err(cerr::<Diag>(n, &format!("`symbol` has no inlet {}", inlet))
                    .code(Code::HvccPort))
            }
        };
        let m = match set {
            None => {
                let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                vec![QAtom::Sym("symbol".into()), QAtom::Id(v)]
            }
            Some(SymIn::K(s)) => {
                let k = self.syms.intern(&s);
                self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(k as f32)))?;
                vec![QAtom::Sym("symbol".into()), QAtom::Sym(s)]
            }
            Some(SymIn::Id(v)) => {
                self.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
                vec![QAtom::Sym("symbol".into()), QAtom::Id(v)]
            }
        };
        self.emit(node, OutletIdx::new(0), &m, out, depth)
    }

    /// A lowered `symbolatom` ([`PD_SYMATOM`]): one cell holding the shown symbol's id, the empty symbol (id 0) at
    /// load.
    pub(super) fn pd_symatom_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`symbolatom` has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let c = self.cell(node, 0.0);
        let store = |q: &mut Self, s: SymIn, out: &mut Vec<QStmt>| -> Result<QAtom, Diag> {
            match s {
                SymIn::K(s) => {
                    let k = q.syms.intern(&s);
                    q.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(k as f32)))?;
                    Ok(QAtom::Sym(s))
                }
                SymIn::Id(v) => {
                    q.push(out, QStmt::Store(CellId::from_untyped(c), v.clone()))?;
                    Ok(QAtom::Id(v))
                }
            }
        };
        let a = match pd_symatom_in(msg).map_err(|w| super::coded_as(cerr(n, w.text()), &w))? {
            AtomIn::Nothing => return Ok(()),
            AtomIn::Set(s) => return store(self, s, out).map(|_| ()),
            AtomIn::Post(sel) => {
                let atoms = super::prims::pd_nomethod_words("gatom", &sel)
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
            AtomIn::Bang => QAtom::Id(self.let_(out, QE::Load(CellId::from_untyped(c)))?),
            AtomIn::Out(s) => store(self, s, out)?,
        };
        self.emit(
            node,
            OutletIdx::new(0),
            &[QAtom::Sym("symbol".into()), a],
            out,
            depth,
        )
    }

    /// `sel` / `select` (its `__switchcase`) on the run-time symbol `v`, element `idx` of `msg` (module doc): the first
    /// case whose argument is that symbol, else the reject outlet `k`, each sent `msg`.
    pub(super) fn sel_id(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        v: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let node = n.index;
        let k = n.args.len();
        let ids: Vec<u32> = match n.args.first() {
            Some(Arg::Sym(_)) => n
                .args
                .iter()
                .map(|a| match a {
                    Arg::Sym(s) => self.syms.intern(s),
                    _ => 0,
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut chain: Vec<QStmt> = Vec::new();
        self.emit(node, OutletIdx::new(k), msg, &mut chain, depth)?;
        for (i, id) in ids.iter().enumerate().rev() {
            let mut a = Vec::new();
            self.emit(node, OutletIdx::new(i), msg, &mut a, depth)?;
            chain = vec![QStmt::If(
                super::QCond::BitsEq(v.clone(), (*id as f32).to_bits()),
                a,
                chain,
            )];
            self.nstmt += 1;
        }
        for s in chain {
            self.push(out, s)?;
        }
        Ok(())
    }
}

/// A message other than a symbol into a nameless `send`'s right inlet (Pd's symbol inlet posts "inlet: expected
/// 'symbol'").
pub(crate) const PD_SEND_IN1_REFUSAL: &str =
    "a message other than a symbol into the right inlet of a nameless `send` (vanilla Pd posts \"inlet: expected \
     'symbol'\") is not lowered";

/// Added to a synchronous-loop refusal raised inside a nameless `send`'s switch case: the name its right inlet
/// can hold whose receive leads back into the loop.
pub(crate) const PD_SEND_LOOP_NOTE: &str =
    "can send to a name its right inlet stores, whose receive re-enters the loop";

/// A run-time name id whose set the queue's interval analysis does not bound.
pub(crate) const PD_NAME_OPEN_REFUSAL: &str =
    "a run-time symbol naming a send target (a nameless `send`'s name, a `;` target `$k`, a nameless `value`'s \
     name) whose ids the queue's interval analysis does not bound to a finite set of at most 4096 (an id from an \
     open set) is not lowered in libpd / pdlang mode";

/// A run-time name that may name something other than receives and `value`s.
pub(crate) const PD_NAME_BIND_REFUSAL: &str =
    "a run-time send target that may name a table, array, text, delay line, `catch~`, `send~` or a `value` no \
     in-patch `send` names (vanilla Pd sends to that object) is not lowered in libpd / pdlang mode";

/// A `;` target `$k` that is not a symbol (Pd posts "$k: symbol needed as message destination" or "not enough
/// arguments supplied").
pub(crate) const PD_SEMI_DEST_REFUSAL: &str =
    "a message box `;` target `$k` whose argument is not a symbol, or past the incoming message's atoms (vanilla Pd \
     posts \"symbol needed as message destination\" or \"not enough arguments supplied\"), is not lowered";

/// A message other than `symbol` into a nameless `value`'s name inlet.
pub(crate) const PD_VALUE_NAME_MSG_REFUSAL: &str =
    "a message other than a symbol into a nameless `value`'s name inlet is not lowered in libpd / pdlang mode";

/// A nameless `value` whose re-binding is seen by another object.
pub(crate) const PD_VALUE_REBIND_REFUSAL: &str =
    "a nameless `value` whose name inlet may give it a name no named `value` binds while the patch sends to that \
     name, or with another such `value` (the re-bind creates a `vcommon` other objects reach), is not lowered in \
     libpd / pdlang mode";

/// A `;` part's target in a pd-mode message box: a constant name or argument `$k`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SemiTo {
    Name(String),
    Arg(usize),
}

/// A pd-mode message box with a `$k` `;` target, split as Pd's `binbuf_eval` (src/m_binbuf.c) reads it: the local
/// messages (before the first `;`, split at `,`), then per `;` part its target and messages (split at `,`; the
/// target holds until the next `;`).
pub(crate) type SemiParts = (Vec<Vec<String>>, Vec<(SemiTo, Vec<Vec<String>>)>);

/// The parts of a message box with a `;` target `$k` ([`SemiParts`]); `None` for every other box (no `;`, a `;` or
/// `,` glued to a token, no `$k` target, a target neither a plain name nor `$k`), which keeps its lowering
/// (desugar.rs `lower_pd_sends` makes constant targets `[s <name>]`).
pub(crate) fn pd_semi_parts(n: &Node) -> Option<SemiParts> {
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return None;
    }
    let toks: Vec<String> = n.body.iter().map(|t| t.replace("\\$", "$")).collect();
    if !toks.iter().any(|t| t == "\\;")
        || toks
            .iter()
            .any(|t| (t.contains(';') && t != "\\;") || (t.contains(',') && t != "\\,"))
    {
        return None;
    }
    let msgs = |g: &[String]| -> Vec<Vec<String>> {
        g.split(|t| t == "\\,")
            .filter(|m| !m.is_empty())
            .map(|m| m.to_vec())
            .collect()
    };
    let mut groups = toks.split(|t| t == "\\;");
    let local = msgs(groups.next()?);
    let mut rem = Vec::new();
    let mut dollar = false;
    for g in groups {
        let Some((r, m)) = g.split_first() else {
            continue;
        };
        let k = r
            .strip_prefix('$')
            .filter(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
            .and_then(|d| d.parse::<usize>().ok());
        let to = match k {
            Some(k) if k >= 1 => {
                dollar = true;
                SemiTo::Arg(k)
            }
            _ if super::plain_symbol(r) && pdlang_front::pdlex::pd_float_text(r).is_none() => {
                SemiTo::Name(r.clone())
            }
            _ => return None,
        };
        rem.push((to, msgs(m)));
    }
    dollar.then_some((local, rem))
}

/// Is `n` a nameless `s` / `send` with a connection into its right inlet (Pd's `send_new` gives it a symbol inlet
/// on its name)?
pub(crate) fn is_pd_send_switch(p: &super::Patch, n: &Node) -> bool {
    super::is_send_obj(n)
        && n.args.is_empty()
        && p.edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
}

/// Is `n` a nameless `value` / `v` with a connection into its name inlet (`value_new`'s `symbol2` inlet)?
pub(crate) fn is_pd_value_switch(p: &super::Patch, n: &Node) -> bool {
    super::is_pd_value_box(n)
        && n.args.is_empty()
        && p.edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
}

/// Does message `i` fire exactly once, at load: its one connection comes from a `loadbang` nothing feeds, directly
/// or through `trigger`s each fed by one connection that fires once?
pub(crate) fn pd_fires_once_at_load(p: &super::Patch, i: usize) -> bool {
    let mut at = i;
    for _ in 0..64 {
        let mut ins = p.edges.iter().filter(|e| e.dst_node == at);
        let (Some(e), None) = (ins.next(), ins.next()) else {
            return false;
        };
        let Some(s) = p.node(e.src_node) else {
            return false;
        };
        if s.kind != NodeKind::Object || e.dst_inlet != InletIdx::new(0) {
            return false;
        }
        match s.name.as_str() {
            "loadbang" => return !p.edges.iter().any(|e| e.dst_node == s.index),
            "t" | "trigger" => at = s.index,
            _ => return false,
        }
    }
    false
}

/// The body tag of a nameless `send` or `value` switch, or an ELSE `receiver` (elsereceiver.rs), the queue found
/// named once at load by a computed symbol ([`pd_load_name_folds`]): the node's body is this tag and the name. A
/// box's body is otherwise empty for these classes (pdparse.rs `Node::body`).
const PD_NAME_FOLD_TAG: &str = "@pd name fold";

/// The name a switch box or receiver holds from the load on by the queue's fold of a computed name
/// ([`PD_NAME_FOLD_TAG`]).
pub(crate) fn pd_marked_fold(n: &Node) -> Option<&str> {
    match n.body.as_slice() {
        [t, s] if t == PD_NAME_FOLD_TAG => Some(s.as_str()),
        _ => None,
    }
}

/// `p` with each switch box of `folds` (node, name) tagged with the name it holds from the load on
/// ([`PD_NAME_FOLD_TAG`]); every other box as it is.
pub(crate) fn pd_mark_name_folds(p: &super::Patch, folds: &[(usize, String)]) -> super::Patch {
    let mut q = p.clone();
    for n in q.nodes.iter_mut() {
        if let Some((_, s)) = folds.iter().find(|(i, _)| *i == n.index) {
            n.body = vec![PD_NAME_FOLD_TAG.to_string(), s.clone()];
        }
    }
    q
}

/// The constant name a pd-mode nameless `send` switch sends to from the load on: the queue found its name inlet
/// reached once, during the load, by one symbol ([`pd_load_name_folds`]).
pub(crate) fn pd_send_fold_name(p: &super::Patch, n: &Node) -> Option<String> {
    if !is_pd_send_switch(p, n) {
        return None;
    }
    pd_marked_fold(n).map(str::to_string)
}

/// The probe recording of each id a nameless `send` or `value` switch's name inlet, or an ELSE `receiver`'s inlet,
/// stores ([`pd_load_name_folds`]). `Name(k)` is otherwise a `;` part `k` of a message box or a switch's own name cell
/// (`Name(0)`), so no box records this kind for another reason.
pub(crate) const PD_NAME_SET: makefilename::MkKind = makefilename::MkKind::Name(u16::MAX);

/// The probe recording of each id an ELSE `receiver`'s second name slot stores (a list of two names, or the empty
/// symbol of a `clear`; elsereceiver.rs). A box with one is never folded ([`pd_load_name_folds`]): its first slot is
/// not all it binds.
pub(crate) const ER_NAME_SET2: makefilename::MkKind = makefilename::MkKind::Name(u16::MAX - 1);

/// The probe recording of an ELSE `receiver`'s learn-mode cell where a `learn` reaches the box (elsereceiver.rs): its
/// domain tells whether the box may already be in learn mode then. Not a name: [`pd_load_name_folds`] skips it.
pub(crate) const ER_LEARN_SET: makefilename::MkKind = makefilename::MkKind::Name(u16::MAX - 2);

/// The switches whose names a probe generation shows set once at load (DESIGN-symbols.md, the load-time fold): every
/// [`PD_NAME_SET`] recording of the box lies in the load target (target 0), outside every loop, re-entrant body and
/// external's outlet arm, there is exactly one, and there is no [`ER_NAME_SET2`] recording. So the name inlet is reached once, only during the load (no
/// timer, host input or run-time receive leads to it). `Some(name)` when the interval `facts` give its id is one id
/// of a non-empty name in `syms`; `None` when the id is a run-time value whose interval is not one id (yet: a probe
/// before the domains settle stands for any id). Sorted by node.
pub(crate) fn pd_load_name_folds(
    targets: &[super::QTarget],
    tabs: &HashMap<u32, (usize, makefilename::MkKind)>,
    facts: Option<&super::RangeFacts>,
    syms: &SymTab,
) -> Vec<(usize, Option<String>)> {
    // Each recording (box, its value, or None where it disqualifies the box: outside the load target or in a
    // loop); returns per box the most recordings one path through `body` runs (the arms of an `If` are two paths).
    // `load`: target 0's facts, whose decided `If`s walk only the arm the load runs.
    fn walk(
        body: &[QStmt],
        tabs: &HashMap<u32, (usize, makefilename::MkKind)>,
        ok: bool,
        load: Option<&HashMap<u32, super::Iv>>,
        out: &mut Vec<(usize, Option<super::QV>)>,
    ) -> HashMap<usize, usize> {
        let mut n: HashMap<usize, usize> = HashMap::new();
        let add = |m: HashMap<usize, usize>, n: &mut HashMap<usize, usize>| {
            for (k, c) in m {
                *n.entry(k).or_default() += c;
            }
        };
        for s in body {
            match s {
                QStmt::Let(_, QE::TabRead(t, v)) => match tabs.get(t) {
                    Some((b, PD_NAME_SET)) => {
                        out.push((*b, ok.then(|| v.clone())));
                        *n.entry(*b).or_default() += 1;
                    }
                    Some((b, ER_NAME_SET2)) => out.push((*b, None)),
                    _ => {}
                },
                QStmt::If(c, a, b) => {
                    let [a, b] = super::range::load_arms(c, a, b, load);
                    let mut m = walk(a, tabs, ok, load, out);
                    for (k, c) in walk(b, tabs, ok, load, out) {
                        let e = m.entry(k).or_default();
                        *e = (*e).max(c);
                    }
                    add(m, &mut n);
                }
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                    add(walk(body, tabs, false, None, out), &mut n)
                }
                QStmt::ExtCall { arms, .. } => {
                    for a in arms {
                        add(walk(&a.body, tabs, false, None, out), &mut n);
                    }
                }
                _ => {}
            }
        }
        n
    }
    let mut recs: Vec<(usize, Option<super::QV>)> = Vec::new();
    let mut once: HashMap<usize, usize> = HashMap::new();
    for (ti, t) in targets.iter().enumerate() {
        let load = facts.and_then(|f| f.loc.first()).filter(|_| ti == 0);
        let c = walk(&t.body, tabs, ti == 0, load, &mut recs);
        if ti == 0 {
            once = c;
        }
    }
    let mut nodes: Vec<usize> = recs.iter().map(|r| r.0).collect();
    nodes.sort_unstable();
    nodes.dedup();
    let names = syms.names();
    let mut folds = Vec::new();
    for node in nodes {
        if once.get(&node) != Some(&1) {
            continue;
        }
        let mut iv = super::Iv::EMPTY;
        let mut known = true;
        let mut ok = true;
        for (_, v) in recs.iter().filter(|r| r.0 == node) {
            let x = match (v, facts) {
                (None, _) => {
                    ok = false;
                    break;
                }
                (Some(super::QV::K(x)), _) => super::Iv::k(*x),
                (Some(super::QV::L(l)), Some(f)) => {
                    known = false;
                    f.loc
                        .first()
                        .and_then(|m| m.get(l))
                        .cloned()
                        .unwrap_or(super::Iv::TOP)
                }
                (Some(super::QV::L(_)), None) => {
                    known = false;
                    super::Iv::TOP
                }
            };
            iv = iv.join(&x);
        }
        if !ok {
            continue;
        }
        let one = makefilename::int_span(&iv, 4_294_967_296.0)
            .filter(|(a, b)| a == b && *a >= 0)
            .and_then(|(a, _)| names.get(a as usize));
        match one {
            Some(s) if !s.is_empty() => folds.push((node, Some(s.clone()))),
            Some(_) => {}
            None if !known => folds.push((node, None)),
            None => {}
        }
    }
    folds
}

/// The name a pd-mode nameless `value` switch takes once at load and keeps: its name inlet's one connection comes
/// from a `[symbol <name>(` message box ([`pd_fires_once_at_load`]), the name one plain symbol that is not a number,
/// or the queue found it named once at load by a computed symbol ([`pd_load_name_folds`]).
pub(crate) fn pd_value_fold_name(p: &super::Patch, n: &Node) -> Option<String> {
    if !is_pd_value_switch(p, n) {
        return None;
    }
    if let Some(s) = pd_marked_fold(n) {
        return Some(s.to_string());
    }
    let mut ins = p
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1));
    let (Some(e), None) = (ins.next(), ins.next()) else {
        return None;
    };
    let m = p.node(e.src_node)?;
    if m.kind != NodeKind::Placeholder || m.name != "msg" || e.src_outlet != OutletIdx::new(0) {
        return None;
    }
    let s = match m.body.as_slice() {
        [k, s] if k == "symbol" => s,
        _ => return None,
    };
    let plain = super::plain_symbol(s)
        && !s.contains('$')
        && pdlang_front::pdlex::pd_float_text(s).is_none();
    (plain && pd_fires_once_at_load(p, m.index)).then(|| s.clone())
}

/// The load-time fold of a pd-mode patch's nameless `value` switches: each switch and the name it takes once at load
/// ([`pd_value_fold_name`]), when every switch of the patch takes one; `None` when one does not (or there is none).
pub(crate) fn pd_value_folds(p: &super::Patch) -> Option<Vec<(usize, String)>> {
    let mut v = Vec::new();
    for n in p.nodes.iter().filter(|n| is_pd_value_switch(p, n)) {
        v.push((n.index, pd_value_fold_name(p, n)?));
    }
    (!v.is_empty()).then_some(v)
}

/// The hidden node of a folded name's `vcommon` ([`pd_value_folds`], one symbol argument: the name), fed by a
/// generated `[r <name>]` (build_queue.rs `bq_pd_vfold_nodes`): Pd binds it when the first switch takes the name at
/// load, so that receive is first in the name's bus (`pd_bind`), and it sets the name's cell only once it exists
/// ([`QSim::pd_vfold_recv`]).
pub(crate) const PD_VFOLD: &str = "@pd vfold";

/// Does a pd-mode patch hold a send-name switch: a nameless `send` or `value` with a connected name inlet, or a
/// message box with a `;` target `$k`? (Such a patch goes to the run-time queue, which bounds the ids.)
pub(crate) fn pd_name_switches(p: &super::Patch) -> bool {
    p.nodes.iter().any(|n| {
        is_pd_send_switch(p, n)
            || is_pd_value_switch(p, n)
            || pd_semi_parts(n).is_some()
            || super::prims::pd_array_rt_name_inlet(p, n).is_some()
    })
}

/// [`pd_name_switches`], a `text` client whose name inlet is fed, a fed message box with a dollar-symbol argument
/// ([`super::dollsym::pd_dollsym_arg_box`]), or an ELSE `dollsym`, `format` or fed `receiver`: a patch whose queue
/// bounds run-time symbol ids or the arguments a dollar symbol is realised from (the range analysis and the
/// first-pass probe generations).
pub(crate) fn pd_name_ids(p: &super::Patch) -> bool {
    pd_name_switches(p)
        || p.nodes.iter().any(|n| {
            text::text_rt_name_inlet(p, n).is_some()
                || super::dollsym::pd_dollsym_arg_box(p, n)
                || super::dollsym::is_else_dollsym(n)
                || super::elseformat::is_else_format(n)
                || super::elsereceiver::is_else_receiver(n)
        })
}

/// A `symbol` into the table-name inlet of an `array` box whose table-name ids the analysis does not bound.
pub(crate) const PD_ARRAY_NAME_OPEN_REFUSAL: &str =
    "with a `symbol` whose run-time table name (an id of the queue's symbol table) the queue's interval analysis does \
     not bound to a finite set of at most 4096 ids (an id from an open set)";

/// The ids a run-time `symbol` into an `array` box's table-name inlet can carry: (symbol id, state), a state being
/// an index into the box's tables (`arr_spec`) or, from the table count on, into `unknown`: the strings of the id
/// range that name no declared table (Pd posts "array: couldn't find named array" on each operation).
#[derive(Clone, Debug, Default)]
pub(crate) struct ArrRt {
    pub(crate) ids: Vec<(u32, usize)>,
    pub(crate) unknown: Vec<String>,
}

impl<'a> QSim<'a> {
    /// The tables of `array` box `node` when a name reaches its table-name inlet at run time: its own and the
    /// constant ones, then the declared tables the queue's id range names, each checked as a candidate
    /// ([`super::prims::pd_array_specs_rt`]); and the box's [`ArrRt`]. A probe generation (every id possible) holds every
    /// declared table. Done once per box, replacing the constant-names specs of `arr_spec`.
    pub(super) fn pd_array_rt_init(&mut self, node: usize, n: &Node) -> Result<(), Diag> {
        // `None`: every declared table is a candidate (a probe generation, or no site sends the box an id);
        // `Some(range)`: the analysis's id range, empty (`(1, 0)`) when it is open (the name store refuses).
        let span = self.tab_name_range(node);
        let in_range = |syms: &SymTab, s: &str| match span {
            None => true,
            Some((a, b)) => syms.get(s).is_some_and(|i| (a..=b).contains(&i)),
        };
        let syms = &self.syms;
        let mut specs =
            super::prims::pd_array_specs_rt(self.p, n, &|s| span.is_some() && in_range(syms, s))
                .map_err(|w| super::coded_as(cerr(n, w.text()), &w))?;
        if span.is_none() {
            // No id range (a probe generation, or no site sends the box an id): a table that fails a candidate's
            // checks is left out, as no id selects it.
            for t in super::prims::pd_declared_tables(self.p) {
                if specs.iter().any(|s| s.table == t) {
                    continue;
                }
                if let Ok(mut v) = super::prims::pd_array_specs_rt(self.p, n, &|s| s == t) {
                    specs.extend(v.pop().filter(|s| s.table == t));
                }
            }
        }
        let mut rt = ArrRt::default();
        match span {
            None => {
                for (pos, s) in specs.iter().enumerate() {
                    rt.ids.push((self.syms.intern(&s.table), pos));
                }
            }
            Some((a, b)) => {
                for id in a..=b {
                    let s = self.syms.names()[id as usize].clone();
                    let pos = match specs.iter().position(|t| t.table == s) {
                        Some(p) => p,
                        None => {
                            let j = match rt.unknown.iter().position(|u| *u == s) {
                                Some(j) => j,
                                None => {
                                    rt.unknown.push(s);
                                    rt.unknown.len() - 1
                                }
                            };
                            specs.len() + j
                        }
                    };
                    rt.ids.push((id, pos));
                }
            }
        }
        let odyn = super::pd_array_onset_dyn(self.p, n);
        let cdyn = super::pd_array_count_dyn(self.p, n);
        self.arr_spec.insert(node, (specs, odyn, cdyn));
        self.arr_rt.insert(node, rt);
        Ok(())
    }

    /// A `symbol <id>` into the table-name inlet of `array` box `node` (`symbolinlet_symbol` stores the name): a
    /// chain on the id over the range's ids, each case storing its table's state in the box's cell `cell`. The id's
    /// bound is recorded in a probe generation and refused when open.
    pub(super) fn pd_array_name_rt_q(
        &mut self,
        node: usize,
        n: &Node,
        v: &QV,
        cell: Option<u32>,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        self.name_span(n, node, makefilename::MkKind::Name(0), v, out)
            .map_err(|_| {
                cerr::<Diag>(
                    n,
                    &super::pd_array_refusal::<String>(n, PD_ARRAY_NAME_OPEN_REFUSAL),
                )
            })?;
        let Some(c) = cell else {
            return Ok(());
        };
        let mut ids = self
            .arr_rt
            .get(&node)
            .map(|r| r.ids.clone())
            .unwrap_or_default();
        ids.sort();
        let bodies = ids
            .into_iter()
            .map(|(id, pos)| {
                (
                    id,
                    vec![QStmt::Store(CellId::from_untyped(c), QV::K(pos as f32))],
                )
            })
            .collect();
        self.id_chain(v, bodies, Vec::new(), out)
    }

    /// Pd's `pd_error(x, "array: couldn't find named array '%s'")` (`array_client_getbuf`, src/x_array.c:296) of
    /// `array` box `n` while its current table name is `name`, no table: a print line, and nothing else.
    pub(super) fn pd_array_no_table(
        &mut self,
        name: &str,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let atoms = [
            "array:",
            "couldn't",
            "find",
            "named",
            "array",
            &format!("'{}'", name),
        ]
        .iter()
        .map(|s| QAtom::Sym(s.to_string()))
        .collect();
        self.push(
            out,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )
    }
}

/// A `set $k` into a control table box whose table-name ids the analysis does not bound.
pub(crate) const PD_TAB_NAME_OPEN_REFUSAL: &str =
    "with a `set` whose run-time table name (an id of the queue's symbol table) the queue's interval analysis does \
     not bound to a finite set of at most 4096 ids (an id from an open set)";

/// The ids a control table box's run-time `set $k` can carry: (symbol id, index into the box's names). The names
/// from `nreal` on are strings no declared table binds (Pd posts "no such array" for each float).
#[derive(Clone, Debug, Default)]
pub(crate) struct TabRt {
    pub(crate) nreal: usize,
    pub(crate) ids: Vec<(u32, usize)>,
}

impl<'a> QSim<'a> {
    /// The id range a `set`-re-targeted table box `node`'s run-time name can take,
    /// resolved for a candidate narrowing: `None` every declared table is a candidate (a probe generation, or no
    /// `set $k` site sends the box an id); `Some((a, b))` the analysis's id range (`(1, 0)`, empty, when the range
    /// is open: the `set` that carries the id then refuses). The single place the control readers, the signal
    /// readers / writer and `pd_array_rt_init` read the range from (`self.mkfn.doms`, `makefilename::int_span`).
    fn tab_name_range(&self, node: usize) -> Option<(u32, u32)> {
        let nsyms = self.syms.names().len() as i64;
        if self.mkfn.probe {
            return None;
        }
        match self
            .mkfn
            .doms
            .get(&(node, makefilename::MkKind::Name(0)))
            .cloned()
        {
            None => None,
            Some(iv) => makefilename::int_span(&iv, 4_294_967_296.0)
                .filter(|(a, b)| {
                    *a >= 0 && *b < nsyms && ((*b - *a) as usize) < makefilename::MKFN_SET_CAP
                })
                .map_or(Some((1, 0)), |(a, b)| Some((a as u32, b as u32))),
        }
    }

    /// The narrowed candidate list of a `set`-re-targeted pd-mode signal table object
    /// `n` (a `tabread~` / `tabread4~` reader or a `tabwrite~` writer), computed once and cached in
    /// [`QSim::tabsel_names`]: its own table at 0, then every constant-`set NAME`, then the declared tables the id
    /// analysis's range reaches (`pd_tab_set_names_rt`'s order under the in-range predicate). A run-time `set $k`
    /// (`rt` true) fed an id of an open range refuses here ([`PD_TAB_NAME_OPEN_REFUSAL`]). The selector indices
    /// (`send_sig_tabsel`, `pd_sig_tab_set_rt`) and codegen's `alts` ([`super::QueuePlan::tabsel_names`]) both read
    /// this list, so the queue's index `k + 1` and codegen's candidate `k` always name the same table. Returns the
    /// list and whether a run-time `set $k` box re-targets it (`rt`).
    pub(super) fn pd_sig_tab_names(
        &mut self,
        node: usize,
        n: &Node,
    ) -> Result<(Vec<String>, bool), Diag> {
        let rt = super::pd_tab_set_names_rt(self.p, n, &|_| true, false)?.1;
        // A box with only constant `set`s keeps every declared table (the id analysis has no
        // range to narrow it by): its narrowing is `None`.
        let span = if rt { self.tab_name_range(node) } else { None };
        let in_range = |syms: &SymTab, s: &str| match span {
            None => true,
            Some((a, b)) => syms.get(s).is_some_and(|i| (a..=b).contains(&i)),
        };
        let syms = &self.syms;
        let names = super::pd_tab_set_names_rt(self.p, n, &|s| in_range(syms, s), true)?.0;
        self.tabsel_names.insert(node, names.clone());
        Ok((names, rt))
    }

    /// The tables of control box `n` (`tabread` / `tabread4` / `tabwrite`) and, when a `set $k` is wired to it, its
    /// [`TabRt`]: the declared tables the id range names after the constant ones, then the range's other strings.
    /// A probe generation (every id possible) holds every declared table.
    pub(super) fn pd_tab_names_q(&mut self, node: usize, n: &Node) -> Result<Vec<String>, Diag> {
        let (_, rt) = super::pd_tab_set_names_rt(self.p, n, &|_| true, false)?;
        if !rt {
            return super::pd_tab_set_names(self.p, n);
        }
        // `None`: every declared table is a candidate; `Some((a, b))`: the analysis's id range (`(1, 0)` when open:
        // the `set` that carries the id refuses, [`PD_TAB_NAME_OPEN_REFUSAL`]).
        let span = self.tab_name_range(node);
        let in_range = |syms: &SymTab, s: &str| match span {
            None => true,
            Some((a, b)) => syms.get(s).is_some_and(|i| (a..=b).contains(&i)),
        };
        let syms = &self.syms;
        let (mut names, _) = super::pd_tab_set_names_rt(self.p, n, &|s| in_range(syms, s), true)?;
        let nreal = names.len();
        let mut ids = Vec::new();
        match span {
            None => {
                if self.mkfn.probe {
                    for (pos, s) in names.clone().iter().enumerate() {
                        ids.push((self.syms.intern(s), pos));
                    }
                }
            }
            Some((a, b)) => {
                for id in a..=b {
                    let s = self.syms.names()[id as usize].clone();
                    let pos = match names.iter().position(|t| *t == s) {
                        Some(p) => p,
                        None => {
                            names.push(s);
                            names.len() - 1
                        }
                    };
                    ids.push((id, pos));
                }
            }
        }
        self.tab_rt.insert(node, TabRt { nreal, ids });
        Ok(names)
    }

    /// A `set <id>` into control table box `n` (`tabread_set` / `tabread4_set` / `tabwrite_set` store the name): the
    /// id selects the box's current table, a chain on the id over the range's ids, each case the constant `set`'s
    /// store. The id's bound is recorded in a probe generation and refused when open.
    pub(super) fn pd_tab_set_rt(
        &mut self,
        node: usize,
        n: &Node,
        v: &QV,
        cell: Option<u32>,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        self.name_span(n, node, makefilename::MkKind::Name(0), v, out)
            .map_err(|_| cerr::<Diag>(n, &super::pd_reader_refusal(n, PD_TAB_NAME_OPEN_REFUSAL)))?;
        let Some(c) = cell else {
            return Ok(());
        };
        let Some(rt) = self.tab_rt.get(&node).cloned() else {
            return Err(cerr(
                n,
                &super::pd_reader_refusal(
                    n,
                    "with a `set` of a run-time name no `set $k` box wired to it makes",
                ),
            ));
        };
        let mut ids = rt.ids;
        ids.sort();
        let bodies = ids
            .into_iter()
            .map(|(id, pos)| {
                (
                    id,
                    vec![QStmt::Store(CellId::from_untyped(c), QV::K(pos as f32))],
                )
            })
            .collect();
        self.id_chain(v, bodies, Vec::new(), out)
    }

    /// Pd's `"%s: no such array"` (`tabread_float`, `tabread4_float`, `tabwrite_float`, src/d_array.c) for a float
    /// into inlet 0 of box `n` while its current table name is `name`, no table: a print line, and nothing else.
    pub(super) fn pd_tab_no_array(&mut self, name: &str, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        let atoms = [&format!("{}:", name), "no", "such", "array"]
            .iter()
            .map(|s| QAtom::Sym(s.to_string()))
            .collect();
        self.push(
            out,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )
    }

    /// Pd's `"expected symbolic array name, got number instead"` (`arrayvec_set`, src/d_array.c) for a `set` with a
    /// float argument into a signal reader: a print line at the `set`, and nothing else.
    pub(super) fn pd_sig_tab_set_float(&mut self, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        let atoms = "expected symbolic array name, got number instead"
            .split(' ')
            .map(|s| QAtom::Sym(s.to_string()))
            .collect();
        self.push(
            out,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )
    }

    /// A run-time `set <id>` into a `set`-re-targeted signal reader / writer (`tabread~` /
    /// `tabread4~` / `tabwrite~`), its selector cell `c`. The id selects the candidate's index in the box's
    /// deterministic candidate list (own at 0, [`super::pd_tab_set_names_rt`]'s `|_| true` order from 1): a
    /// `QCond::BitsEq` chain on the id, each case storing the index. Pd's `arrayvec_set` looks the name up at the
    /// `set` (`arrayvec_testvec`, src/d_array.c): an id no declared table binds posts `"%s: no such array"` once
    /// (not per sample, unlike the control reader) and the object then reads 0 / writes nothing — the selector
    /// stores `names.len()`, the empty sentinel (lower/eval/tabsig.rs `tabsig_read_sel`, `tabw_sample_sel`). An id
    /// range the analysis does not bound is refused ([`PD_TAB_NAME_OPEN_REFUSAL`]).
    pub(super) fn pd_sig_tab_set_rt(
        &mut self,
        node: usize,
        n: &Node,
        v: &QV,
        c: u32,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        // `name_span` records the id in a probe generation and refuses an open range (the selector cannot be built);
        // `pd_sig_tab_names` then gives the narrowed candidate list codegen shares (own at 0, the id range's declared
        // tables after the constant ones). An id in the range but naming no declared table selects the sentinel.
        let span = self
            .name_span(n, node, makefilename::MkKind::Name(0), v, out)
            .map_err(|_| cerr::<Diag>(n, &super::pd_reader_refusal(n, PD_TAB_NAME_OPEN_REFUSAL)))?;
        let names = self.pd_sig_tab_names(node, n)?.0;
        let sentinel = names.len();
        // In a probe generation (`span` None) the id is recorded by `name_span`; the chain below still stores the
        // selector so the probe renders the selected read.
        let Some((a, b)) = span else {
            // A probe records each possible id; build a chain over every declared name plus the sentinel.
            let mut cases = Vec::new();
            for (pos, s) in names.iter().enumerate() {
                if let Some(id) = self.syms.get(s) {
                    cases.push((
                        id,
                        vec![QStmt::Store(CellId::from_untyped(c), QV::K(pos as f32))],
                    ));
                }
            }
            return self.id_chain(v, cases, Vec::new(), out);
        };
        let mut cases: Vec<(u32, Vec<QStmt>)> = Vec::new();
        for id in a..=b {
            let s = self.syms.names()[id as usize].clone();
            let body = match names.iter().position(|t| *t == s) {
                Some(pos) => vec![QStmt::Store(CellId::from_untyped(c), QV::K(pos as f32))],
                None => {
                    let mut b = vec![QStmt::Store(
                        CellId::from_untyped(c),
                        QV::K(sentinel as f32),
                    )];
                    self.pd_tab_no_array(&s, &mut b)?;
                    b
                }
            };
            cases.push((id, body));
        }
        self.id_chain(v, cases, Vec::new(), out)
    }
}

/// The cases of a switch on a run-time name id: (id, name) of each name it selects, and (id, string) of each other id
/// of its domain.
type NameCases = (Vec<(u32, String)>, Vec<(u32, String)>);

impl<'a> QSim<'a> {
    /// The names the patch's receives bind (a send to one is today's constant-name send), sorted.
    fn bound_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .bus
            .iter()
            .filter(|(_, r)| !r.is_empty())
            .map(|(k, _)| k.clone())
            .collect();
        v.sort();
        v
    }

    /// The names Pd binds by another object: tables and arrays, `text define`, delay lines, `catch~`, `send~`, and
    /// a `value` that has no `vcommon` receive (no in-patch `send` names it).
    fn other_bound_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.tab_defs.keys().cloned().collect();
        for n in &self.p.nodes {
            if n.kind != NodeKind::Object {
                continue;
            }
            let syms: Vec<&String> = n
                .args
                .iter()
                .filter_map(|a| match a {
                    Arg::Sym(s) => Some(s),
                    _ => None,
                })
                .collect();
            let name = match (n.name.as_str(), syms.first()) {
                ("delwrite~" | "catch~" | "send~" | "s~" | "table", Some(s)) => Some((*s).clone()),
                ("text" | "array", Some(d)) if *d == "define" || *d == "d" => syms
                    .iter()
                    .skip(1)
                    .find(|s| !s.starts_with('-'))
                    .map(|s| (*s).clone()),
                ("value" | "v", Some(s)) if !self.bus.contains_key(*s) => Some((*s).clone()),
                _ => None,
            };
            v.extend(name);
        }
        v.sort();
        v.dedup();
        v
    }

    /// The ids box `node`'s run-time name `v` (input `kind`) can take, as an id range: in a probe generation the
    /// value is recorded and every id is possible (`None`); otherwise the analysis's domain, refused when open.
    fn name_span(
        &mut self,
        n: &Node,
        node: usize,
        kind: makefilename::MkKind,
        v: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<Option<(u32, u32)>, Diag> {
        if self.mkfn.probe {
            self.mkfn_probe(node, kind, v, None, out)?;
            return Ok(None);
        }
        let nsyms = self.syms.names().len() as i64;
        self.mkfn
            .doms
            .get(&(node, kind))
            .and_then(|iv| makefilename::int_span(iv, 4_294_967_296.0))
            .filter(|(a, b)| {
                *a >= 0 && *b < nsyms && ((*b - *a) as usize) < makefilename::MKFN_SET_CAP
            })
            .map(|(a, b)| Some((a as u32, b as u32)))
            .ok_or_else(|| cerr(n, PD_NAME_OPEN_REFUSAL))
    }

    /// The cases of a send-name switch on `v` over the names in `names` ([`NameCases`]; module doc).
    fn name_cases(
        &mut self,
        n: &Node,
        node: usize,
        kind: makefilename::MkKind,
        v: &QV,
        names: &[String],
        out: &mut Vec<QStmt>,
    ) -> Result<NameCases, Diag> {
        let Some((a, b)) = self.name_span(n, node, kind, v, out)? else {
            let c = names
                .iter()
                .map(|s| (self.syms.intern(s), s.clone()))
                .collect();
            return Ok((c, Vec::new()));
        };
        let inr = |id: u32| (a..=b).contains(&id);
        let cases: Vec<(u32, String)> = names
            .iter()
            .filter_map(|s| self.syms.get(s).filter(|i| inr(*i)).map(|i| (i, s.clone())))
            .collect();
        let rest = (a..=b)
            .filter(|i| !cases.iter().any(|(c, _)| c == i))
            .map(|i| (i, self.syms.names()[i as usize].clone()))
            .collect();
        Ok((cases, rest))
    }

    /// The names a probe generation's send switch on box `node`'s name (input `kind`) expands: those in the domain
    /// the round before gave it, none before a round has (the domains grow from the empty set, so a send whose
    /// cell never holds the name of a receive that drives it is not expanded into that receive), every name when
    /// that domain is open. Outside a probe: `names`.
    fn probe_send_names(
        &mut self,
        node: usize,
        kind: makefilename::MkKind,
        names: Vec<String>,
    ) -> Vec<String> {
        if !self.mkfn.probe {
            return names;
        }
        // Every candidate gets its id in this round, as the plan's symbol table numbers it whatever is expanded.
        for s in &names {
            self.syms.intern(s);
        }
        let Some(iv) = self.mkfn.doms.get(&(node, kind)) else {
            return Vec::new();
        };
        let Some((a, b)) = makefilename::int_span(iv, 4_294_967_296.0) else {
            return names;
        };
        names
            .into_iter()
            .filter(|s| {
                self.syms
                    .get(s)
                    .is_some_and(|i| (a..=b).contains(&(i as i64)))
            })
            .collect()
    }

    /// A synchronous-loop refusal `e` ([`super::host::QUEUE_DEPTH_REFUSAL`]) raised inside the case of send switch
    /// `node` that sends to `name`, with the switch and the name added ([`PD_SEND_LOOP_NOTE`]) by the innermost switch
    /// on the loop: the noted refusal takes that note's `id`, so an enclosing switch adds none.
    fn send_loop_note(&self, node: usize, name: &str, e: Diag) -> Diag {
        if !e.is("QUEUE_DEPTH_REFUSAL") {
            return e;
        }
        let u = self.origin.get(&node).map_or(node, |o| o.0);
        e.map_text(|t| {
            format!(
                "{}; the nameless `s` (node {}) {}: `{}`",
                t, u, PD_SEND_LOOP_NOTE, name
            )
        })
        .id("PD_SEND_LOOP_NOTE")
    }

    /// Refuse a send switch whose domain holds a name another object binds ([`PD_NAME_BIND_REFUSAL`]).
    fn name_bind_check(&self, n: &Node, rest: &[(u32, String)]) -> Result<(), Diag> {
        let other = self.other_bound_names();
        if rest.iter().any(|(_, s)| other.contains(s)) {
            return Err(cerr(n, PD_NAME_BIND_REFUSAL));
        }
        Ok(())
    }

    /// A chain `if v == id_k { cases[k] } else ...` of the bodies in `cases`, pushed to `out`.
    pub(in crate::control) fn id_chain(
        &mut self,
        v: &QV,
        cases: Vec<(u32, Vec<QStmt>)>,
        mut last: Vec<QStmt>,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        for (id, body) in cases.into_iter().rev() {
            last = vec![QStmt::If(
                super::QCond::BitsEq(v.clone(), (id as f32).to_bits()),
                body,
                last,
            )];
            self.nstmt += 1;
        }
        for s in last {
            self.push(out, s)?;
        }
        Ok(())
    }

    /// A pd-mode nameless `send` with a connected right inlet (Pd's `send_new`, `send_*`, src/x_connective.c): a cell
    /// holding the id of its name (initially the empty symbol, `x_sym = &s_`), stored by a symbol into the right
    /// inlet; a message into the left inlet is a switch on the id over the names the patch's receives bind, each case
    /// the constant-name send; any other id sends nothing (`if (x->x_sym->s_thing)`). A send folded at load
    /// ([`pd_send_fold_name`]) has one case, its name; a probe generation records each id stored ([`PD_NAME_SET`]).
    pub(super) fn pd_send_switch(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = self.cell(node, 0.0);
        let fold = pd_send_fold_name(self.p, n);
        match inlet.index() {
            1 => {
                let a = one_sym(msg)
                    .ok_or_else(|| cerr::<Diag>(n, PD_SEND_IN1_REFUSAL).code(Code::NoMethod))?;
                let v = self.sym_qv(&a);
                if self.mkfn.probe {
                    self.mkfn_probe(node, PD_NAME_SET, &v, None, out)?;
                }
                self.push(out, QStmt::Store(CellId::from_untyped(c), v))
            }
            0 if fold.is_some() => {
                // Folded: the constant-name send once the load has stored the name, nothing before.
                let s = fold.unwrap_or_default();
                if self.other_bound_names().contains(&s) {
                    return Err(cerr(n, PD_NAME_BIND_REFUSAL));
                }
                if !self.bound_names().contains(&s) && !self.named_send.contains_key(&s) {
                    return Ok(());
                }
                let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let id = self.syms.intern(&s);
                let mut b = Vec::new();
                self.send_to_name(n, &s, msg, &mut b, depth)
                    .map_err(|e| self.send_loop_note(node, &s, e))?;
                self.id_chain(&v, vec![(id, b)], Vec::new(), out)
            }
            0 => {
                let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let kind = makefilename::MkKind::Name(0);
                let names = self.probe_send_names(node, kind, self.bound_names());
                let (cases, rest) = self.name_cases(n, node, kind, &v, &names, out)?;
                self.name_bind_check(n, &rest)?;
                let mut bodies = Vec::with_capacity(cases.len());
                for (id, s) in cases {
                    let mut b = Vec::new();
                    self.send_to_name(n, &s, msg, &mut b, depth)
                        .map_err(|e| self.send_loop_note(node, &s, e))?;
                    bodies.push((id, b));
                }
                self.id_chain(&v, bodies, Vec::new(), out)
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`send` has no inlet {}", inlet)).code(Code::HvccPort))
            }
        }
    }

    /// Pd's "%s: no such object " post of `binbuf_eval` for a `;` target nobody binds (src/m_binbuf.c, with its
    /// trailing space), as a print line: the empty last atom is that space, as the line joins its atoms with one.
    fn semi_post(&mut self, name: &str, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        let atoms = [&format!("{}:", name), "no", "such", "object", ""]
            .iter()
            .map(|s| QAtom::Sym(s.to_string()))
            .collect();
        self.push(
            out,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )
    }

    /// The messages `ms` of one `;` part to the constant target `name` (`binbuf_eval`: its receivers, else the post).
    fn semi_send(
        &mut self,
        n: &Node,
        name: &str,
        ms: &[Vec<QAtom>],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A `--host-send` name is bound by the host (its hook), as a libpd host binds it.
        if self.bus.get(name).is_some_and(|r| !r.is_empty())
            || self.tab_defs.contains_key(name)
            || self.named_send.contains_key(name)
        {
            for m in ms {
                self.send_to_name(n, name, m, out, depth)?;
            }
            return Ok(());
        }
        if self.other_bound_names().iter().any(|s| s == name) {
            return Err(cerr(n, PD_NAME_BIND_REFUSAL));
        }
        self.semi_post(name, out)
    }

    /// A pd-mode message box with a `;` target `$k` ([`pd_semi_parts`]; `binbuf_eval`): its local messages to its
    /// outlet, then each `;` part's messages to its target, `$k` read from the incoming message ([`pd_dollar_args`]);
    /// a run-time target is a switch on its id over the names the receives bind, any other id of its domain Pd's
    /// "no such object" post.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_semi_box(
        &mut self,
        node: usize,
        n: &Node,
        parts: SemiParts,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (local, rem) = parts;
        let args = pd_dollar_args(msg).to_vec();
        // A `$k` target past the message's atoms (any, for a bang) is refused whichever part reaches it first.
        if rem
            .iter()
            .any(|(to, _)| matches!(to, SemiTo::Arg(k) if *k > args.len()))
        {
            return Err(cerr(n, PD_SEMI_DEST_REFUSAL));
        }
        // Each message's index among the box's messages, locals first (the key of its dollar symbols' domains).
        let mut mi = 0;
        for part in &local {
            let m = self.box_atoms(n, mi, part, &args, out)?;
            mi += 1;
            self.emit(node, OutletIdx::new(0), &m, out, depth)?;
        }
        for (j, (to, parts)) in rem.iter().enumerate() {
            let mut ms = Vec::with_capacity(parts.len());
            for p in parts {
                ms.push(self.box_atoms(n, mi, p, &args, out)?);
                mi += 1;
            }
            let to = match to {
                SemiTo::Name(s) => SymIn::K(s.clone()),
                SemiTo::Arg(k) => match args.get(k - 1) {
                    Some(QAtom::Sym(s)) => SymIn::K(s.clone()),
                    Some(QAtom::Id(v)) => SymIn::Id(v.clone()),
                    _ => return Err(cerr(n, PD_SEMI_DEST_REFUSAL)),
                },
            };
            let v = match to {
                SymIn::K(s) => {
                    self.semi_send(n, &s, &ms, out, depth)?;
                    continue;
                }
                SymIn::Id(v) => v,
            };
            let names = self.bound_names();
            let kind = makefilename::MkKind::Name(j as u16);
            let (cases, rest) = self.name_cases(n, node, kind, &v, &names, out)?;
            self.name_bind_check(n, &rest)?;
            let mut bodies = Vec::with_capacity(cases.len() + rest.len());
            for (id, s) in cases {
                let mut b = Vec::new();
                for m in &ms {
                    self.send_to_name(n, &s, m, &mut b, depth)?;
                }
                bodies.push((id, b));
            }
            for (id, s) in rest {
                let mut b = Vec::new();
                self.semi_post(&s, &mut b)?;
                bodies.push((id, b));
            }
            bodies.sort_by_key(|(id, _)| *id);
            self.id_chain(&v, bodies, Vec::new(), out)?;
        }
        Ok(())
    }

    /// A pd-mode nameless `value` with a connected name inlet (`value_new`, `value_symbol2`, `value_get` /
    /// `value_release`, src/x_connective.c): a cell holding the id of its name (initially the empty symbol) and a
    /// private cell. A name some named `value` binds shares that name's cell; any other name is a `vcommon` only this
    /// box holds, created at 0 when the box takes the name and freed when it leaves it, so the private cell is set to
    /// 0 by every `symbol` into the name inlet. A bang or float is a switch on the id over the named `value`s' names,
    /// the private cell otherwise.
    pub(super) fn pd_value_switch(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sel = self.cell(node, 0.0);
        let folds = pd_value_folds(self.p);
        // Folded: every nameless `value` shares the empty name's `vcommon` until it takes its name.
        let own = match (&folds, self.name_cells.get(&node)) {
            (Some(_), _) => self.fold_cells("").0,
            (None, Some(c)) => *c,
            (None, None) => {
                let c = self.cells.len() as u32;
                self.cells.push(0.0);
                self.name_cells.insert(node, c);
                c
            }
        };
        if inlet == InletIdx::new(1) && self.mkfn.probe {
            // The id stored, for the load-time fold's check; NaN (no id) for a message that is no symbol.
            let v = match msg {
                [QAtom::Sym(s)] if s == "symbol" => self.sym_qv(&QAtom::Sym(String::new())),
                [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_)), ..] if s == "symbol" => {
                    self.sym_qv(a)
                }
                _ => QV::K(f32::NAN),
            };
            self.mkfn_probe(node, PD_NAME_SET, &v, None, out)?;
        }
        if let (Some(f), 1) = (&folds, inlet.index()) {
            // `value_symbol2` once, at load: the name's `vcommon` is made (or found) and kept.
            let name = f
                .iter()
                .find(|(i, _)| *i == node)
                .map(|(_, s)| s.clone())
                .unwrap_or_default();
            let v = self.sym_qv(&QAtom::Sym(name.clone()));
            self.push(out, QStmt::Store(CellId::from_untyped(sel), v))?;
            let flag = self.fold_cells(&name).1;
            return self.push(out, QStmt::Store(CellId::from_untyped(flag), QV::K(1.0)));
        }
        if inlet == InletIdx::new(1) {
            let a = match msg {
                [QAtom::Sym(s)] if s == "symbol" => QAtom::Sym(String::new()),
                [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_)), ..] if s == "symbol" => {
                    a.clone()
                }
                _ => return Err(cerr::<Diag>(n, PD_VALUE_NAME_MSG_REFUSAL).code(Code::NoMethod)),
            };
            let v = self.sym_qv(&a);
            self.push(out, QStmt::Store(CellId::from_untyped(sel), v))?;
            return self.push(out, QStmt::Store(CellId::from_untyped(own), QV::K(0.0)));
        }
        if inlet != InletIdx::new(0) {
            return Err(
                cerr::<Diag>(n, &format!("`value` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        if matches!(msg.first(), Some(QAtom::Sym(s)) if s == "send") {
            return Err(cerr(n, super::PD_VALUE_SEND_REFUSAL));
        }
        let body: &[QAtom] = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
            _ => msg,
        };
        let store = match body {
            [] | [QAtom::Bang] => None,
            [QAtom::F(v), ..] => Some(v.clone()),
            _ => return Err(cerr::<Diag>(n, super::PD_VALUE_SYMBOL_REFUSAL).code(Code::NoMethod)),
        };
        let mut shared: Vec<String> = self
            .p
            .nodes
            .iter()
            .filter_map(super::desugar::pd_value_name)
            .collect();
        // A folded name no named `value` binds has its own `vcommon` cell ([`Self::fold_cells`]).
        let named = shared.clone();
        if let Some(f) = &folds {
            shared.extend(f.iter().map(|(_, s)| s.clone()));
        }
        shared.sort();
        shared.dedup();
        let id = self.let_(out, QE::Load(CellId::from_untyped(sel)))?;
        let (cases, rest) =
            self.name_cases(n, node, makefilename::MkKind::Name(0), &id, &shared, out)?;
        if !self.mkfn.probe {
            self.value_rebind_check(n, &rest, folds.is_some())?;
        }
        // The cell each case reads or writes, then the private cell.
        let mut cells: Vec<(u32, u32)> = Vec::with_capacity(cases.len());
        for (k, s) in &cases {
            let c = if named.contains(s) {
                let cn = super::pd_value_cell_node(self.p, s, node);
                self.cell(cn, 0.0)
            } else {
                self.fold_cells(s).0
            };
            cells.push((*k, c));
        }
        let op = |s: &mut Self, c: u32| -> Result<Vec<QStmt>, Diag> {
            let mut b = Vec::new();
            match &store {
                Some(v) => s.push(&mut b, QStmt::Store(CellId::from_untyped(c), v.clone()))?,
                None => {
                    let x = s.let_(&mut b, QE::Load(CellId::from_untyped(c)))?;
                    s.emit(node, OutletIdx::new(0), &[QAtom::F(x)], &mut b, depth)?;
                }
            }
            Ok(b)
        };
        let mut bodies = Vec::with_capacity(cells.len());
        for (k, c) in cells {
            bodies.push((k, op(self, c)?));
        }
        let last = op(self, own)?;
        self.id_chain(&id, bodies, last, out)
    }

    /// The cells of the `vcommon` of `name` that a folded switch takes at load ([`pd_value_folds`]): its float (0 when
    /// made) and whether it exists yet (1 once a switch has taken the name). The empty name's is the one every
    /// nameless `value` shares until it takes its name.
    pub(super) fn fold_cells(&mut self, name: &str) -> (u32, u32) {
        if let Some(c) = self.fold_cells.get(name) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.push(0.0);
        self.cells.push(0.0);
        self.fold_cells.insert(name.to_string(), (c, c + 1));
        (c, c + 1)
    }

    /// A message to a folded name reaching its `vcommon` ([`PD_VFOLD`]): `vcommon_float` sets the float, once a
    /// switch has made the `vcommon`; before that nothing binds it here. Like the named `value`'s `vcommon`, a
    /// message other than a float (Pd's "no method" post) changes nothing.
    pub(super) fn pd_vfold_recv(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let name = match n.args.first() {
            Some(Arg::Sym(s)) => s.clone(),
            _ => return Err(cerr(n, "internal: a folded `vcommon` without its name")),
        };
        let v = match msg {
            [QAtom::F(v)] => v.clone(),
            [QAtom::Sym(l), QAtom::F(v)] if l == "list" => v.clone(),
            _ => return Ok(()),
        };
        let (c, flag) = self.fold_cells(&name);
        let made = self.let_(out, QE::Load(CellId::from_untyped(flag)))?;
        self.nstmt += 1;
        self.push(
            out,
            QStmt::If(
                super::QCond::BitsEq(made, 1.0f32.to_bits()),
                vec![QStmt::Store(CellId::from_untyped(c), v)],
                Vec::new(),
            ),
        )
    }

    /// Refuse a nameless `value` switch whose re-binding another object sees ([`PD_VALUE_REBIND_REFUSAL`]): `rest` are
    /// the names of its domain no named `value` binds. With every switch `folded` ([`pd_value_folds`]) each takes
    /// one name once and keeps it, and its `vcommon` is a bus entry ([`PD_VFOLD`]): only a run-time send target
    /// (a nameless `send`'s name not folded at load, or a `;` target `$k`), which could reach that `vcommon`, is
    /// refused. A `send` folded at load ([`pd_send_fold_name`]) counts as a send to its name.
    fn value_rebind_check(
        &self,
        n: &Node,
        rest: &[(u32, String)],
        folded: bool,
    ) -> Result<(), Diag> {
        let p = self.p;
        // A send switch folded at load ([`pd_send_fold_name`]) is a constant-name send, no run-time target.
        let rt_name = |m: &Node| {
            (is_pd_send_switch(p, m) && pd_send_fold_name(p, m).is_none())
                || pd_semi_parts(m).is_some()
        };
        if folded {
            let rt = p.nodes.iter().any(rt_name);
            return if rt {
                Err(cerr(n, PD_VALUE_REBIND_REFUSAL))
            } else {
                Ok(())
            };
        }
        let others = p
            .nodes
            .iter()
            .filter(|m| m.index != n.index && is_pd_value_switch(p, m))
            .count();
        let mut sent: Vec<String> = Vec::new();
        let mut any_name = false;
        for m in &p.nodes {
            if let Some(s) = pd_send_fold_name(p, m) {
                sent.push(s);
            } else if rt_name(m) {
                any_name = true;
            } else if super::is_send_obj(m) {
                match m.args.first() {
                    Some(Arg::Sym(s)) => sent.push(s.clone()),
                    None => sent.push(String::new()),
                    _ => {}
                }
            } else if super::msg::is_seq_msg_in(p.compat, m) {
                if let Ok(sp) = super::msg::split_msg_in(p.compat, m) {
                    sent.extend(sp.remote.into_iter().map(|(r, _)| r));
                }
            }
        }
        let seen = rest
            .iter()
            .any(|(_, s)| any_name || sent.iter().any(|x| x == s));
        if others > 0 || seen {
            return Err(cerr(n, PD_VALUE_REBIND_REFUSAL));
        }
        Ok(())
    }
}
