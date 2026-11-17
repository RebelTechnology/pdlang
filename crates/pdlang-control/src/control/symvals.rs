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
//!   `symbolinlet_new` in `select_new`), compared with one run-time `==`; a message of the other type rejects.
//! * `route` ([`QSim::pd_route_sym`]): a message whose selector is a run-time symbol is `route_anything`: the
//!   selector against each symbol argument, a case sending the rest (its `__slice`), the reject outlet the whole
//!   message. A symbol message (constant or run-time) is `route_list` with one symbol atom (`route` has no symbol
//!   method, `pd_defaultsymbol`): it matches a `symbol` argument and is sent as `symbol x`, else it is rejected.
//! * `trigger`: an `s` outlet sends `atom_getsymbol` of the first atom (`trigger_list`: a float is `float`, no atom
//!   `symbol`), an `a` outlet the message; bang and float outlets as for any message (a symbol reads as 0,
//!   `atom_getfloat`). A message with another selector converts only to `a` and `b` (`trigger_anything`).
//! * `pack` with a symbol slot ([`pd_pack_tmpl`], [`QSim::pd_pack_q`]): one cell per slot, a symbol slot holding an
//!   id, initially the symbol `symbol` (`pack_new`); `pack_float` / `pack_symbol` / `obj_list` / `pack_anything`
//!   into the left inlet, a float or symbol inlet for each other slot; the output is the list of the slots (with the
//!   `list` selector when the first slot is a symbol; one symbol slot is `symbol x`).
//! * a message box's `$k` ([`pd_dollar_args`]): argument k of a symbol message or of a message holding a run-time
//!   symbol, its selector dropped (`message_symbol` / `message_list`, src/g_text.c), so `$1` of `symbol x` is `x`
//!   and `[$1 ...(` makes the symbol the next message's selector.
//! * `print`: the id's string as a `type 2` atom (the IR reads it from the table).
//! * passed on unchanged by a `spigot` (`__if`), a `send` and the case outlets of a `sel`.
//! * `makefilename` (symvals/makefilename.rs): `%s` of an id from a finite set is a lookup of the formatted
//!   strings' ids; its outputs are ids of this table too.
//!
//! No lowered object schedules a message holding an id ([`super::QShape::I`] is built): `del` / `metro` send bangs and a
//! symbol `pipe` stays refused. A run-time symbol that spells `bang`, `float`, `symbol` or `list` used as a
//! selector is an ordinary selector here, where Pd's `pd_typedmess` would call that method. Every other consumer
//! refuses a run-time symbol by name ([`QUEUE_SYMID_REFUSAL`]).

use super::{cerr, Arg, HashMap, Node, NodeKind, QAtom, QSim, QStmt, TObj, Tmpl, QE, QV};

#[cfg(test)]
#[path = "symvals_tests.rs"]
mod symvals_tests;

/// Read-only `text` (step S2 part 1): its lines' symbols are ids of this table.
#[path = "text.rs"]
pub(super) mod text;

/// `makefilename` over finite input sets (step S5 part 1): its strings are ids of this table.
#[path = "makefilename.rs"]
pub(super) mod makefilename;

/// The libpd / pdlang mode run-time queue's `[symbol]` (the one primitive of its expansion, [`pd_symbol_tmpl`]).
pub(crate) const PD_SYMBOL: &str = "@hv __pd_symbol";

/// A run-time symbol reaching an object that does not lower one.
pub(crate) const QUEUE_SYMID_REFUSAL: &str = "a run-time symbol (a `symbol` box's stored value) into this object is \
     not lowered by the run-time queue (under -fcompat=libpd or pdlang it is lowered into `symbol`, `sel` / `select`, \
     `route`, `print`, `trigger`, `pack`, `spigot`, `send`, `makefilename` and a message box)";

/// A `[symbol]` creation argument that is a nonzero number: Pd's `A_SYMBOL` argument is "bad arguments" (only a 0, an
/// unfilled `$` argument, reads as the empty symbol), so the box is not created.
pub(crate) const PD_SYMBOL_ARG_REFUSAL: &str =
    "a `symbol` creation argument that is a nonzero number: vanilla Pd \
     does not create the object (bad arguments)";

/// A message into `[symbol]`'s right inlet that is not a symbol: Pd's symbol inlet posts "inlet: expected 'symbol'".
pub(crate) const PD_SYMBOL_IN1_REFUSAL: &str =
    "a message other than a symbol into the right inlet of `symbol` \
     (vanilla Pd posts \"inlet: expected 'symbol'\") is not lowered";

/// A `symbol` message whose argument is not a symbol (Pd's `A_SYMBOL` method posts "bad arguments").
pub(crate) const PD_SYMBOL_MSG_REFUSAL: &str =
    "a `symbol` message whose argument is not a symbol (vanilla Pd posts \
     \"bad arguments\") is not lowered";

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

/// A selector `trigger`'s `s` outlet cannot convert (Pd's `trigger_anything` posts as above).
pub(crate) const PD_TRIGGER_S_REFUSAL: &str =
    "a message other than a bang, float, symbol or list into a `trigger` with an `s` outlet (vanilla Pd posts \
     \"generic messages can only be converted to 'b' or 'a'\") is not lowered";

/// A `pack` with a symbol slot whose other arguments are not `f`, `s` or numbers (Pd posts "bad type"; a pointer
/// slot `p` holds a pointer, which the queue has none of).
pub(crate) const PD_PACK_ARG_REFUSAL: &str =
    "a `pack` symbol slot beside an argument that is not a number, `f` or `s` (a pointer slot, or one vanilla Pd \
     posts \"bad type\" for) is not lowered";

/// A message into a symbol-slot `pack` of the wrong type for the slot it sets (Pd posts "pack_float: wrong type",
/// "pack_symbol: wrong type" or the inlet's "expected" error).
pub(crate) const PD_PACK_MSG_REFUSAL: &str =
    "a message into a `pack` with a symbol slot whose atom does not match the slot it sets (vanilla Pd posts \
     \"wrong type\" or \"inlet: expected\"), or a selector it has no method for, is not lowered";

/// A message into a one-argument `sel` that is neither a float nor a symbol (Pd's `sel1` has no other method), or
/// into its right inlet one of the other type than its argument (Pd's float / symbol inlet posts "expected").
pub(crate) const PD_SEL1_MSG_REFUSAL: &str =
    "a message into a one-argument `sel` with a connected right inlet that is not a float or symbol, or into that \
     right inlet one that does not match the argument's type (vanilla Pd posts an error), is not lowered";

/// The pd-mode queue's one-argument `sel` / `select` with its right inlet connected (its one primitive,
/// [`pd_sel1_tmpl`]).
pub(crate) const PD_SEL1: &str = "@hv __pd_sel1";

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
}

/// The pd-mode queue expansion of `[symbol]`: its two inlets and its outlet around one [`PD_SYMBOL`] holding the
/// creation symbol (`pdsymbol_new`).
pub(super) fn pd_symbol_tmpl(n: &Node) -> Result<Tmpl, String> {
    let a = match n.args.first() {
        None => Vec::new(),
        Some(Arg::Sym(s)) => vec![Arg::Sym(s.clone())],
        Some(Arg::Num(x)) if *x == 0.0 => Vec::new(),
        Some(_) => return Err(cerr(n, PD_SYMBOL_ARG_REFUSAL)),
    };
    Ok(Tmpl {
        objs: vec![
            TObj::Inlet(0),
            TObj::Inlet(1),
            TObj::Outlet(0),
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
        [QAtom::Sym(s)] if s == "symbol" => k(""),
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
        [QAtom::Sym(s)] if s == "symbol" => Ok(SymIn::K(String::new())),
        [QAtom::Sym(s), QAtom::Sym(x), ..] if s == "symbol" => Ok(SymIn::K(x.clone())),
        [QAtom::Sym(s), QAtom::Id(v), ..] if s == "symbol" => Ok(SymIn::Id(v.clone())),
        [QAtom::Sym(s), QAtom::Sym(x)] if s == "list" => Ok(SymIn::K(x.clone())),
        [QAtom::Sym(s), QAtom::Id(v)] if s == "list" => Ok(SymIn::Id(v.clone())),
        _ => Err(PD_SYMBOL_IN1_REFUSAL),
    }
}

/// The atoms a pd-mode message box's `$k` names (module doc): `message_symbol` / `message_list` (src/g_text.c) pass
/// `binbuf_eval` a symbol message's argument, and a list's or another selector's atoms without the selector (its
/// anything method is `message_list`). The selector is dropped for a `symbol` message and for any message holding a
/// run-time symbol; any other message keeps hvcc's indexing of its atoms (equal to Pd's for a float and a list of
/// floats).
pub(super) fn pd_dollar_args(msg: &[QAtom]) -> &[QAtom] {
    let has_id = msg.iter().any(|a| matches!(a, QAtom::Id(_)));
    match msg {
        [QAtom::Sym(s), rest @ ..] if s == "symbol" => rest,
        [QAtom::Sym(_) | QAtom::Id(_), rest @ ..] if has_id => rest,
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

/// The pd-mode queue expansion of a `pack` with a symbol slot (`pack_new`): hvcc's `__pack` shape (one inlet per
/// slot into it), each slot's argument `s` (a symbol slot) or its float.
pub(super) fn pd_pack_tmpl(n: &Node) -> Result<Tmpl, String> {
    let args: Vec<Arg> = n
        .args
        .iter()
        .map(|a| match a {
            Arg::Num(v) if v.is_finite() => Ok(Arg::Num(*v)),
            a if pack_sym_arg(a) => Ok(Arg::Sym("s".into())),
            Arg::Sym(s) if s.starts_with('f') => Ok(Arg::Num(0.0)),
            _ => Err(cerr(n, PD_PACK_ARG_REFUSAL)),
        })
        .collect::<Result<_, _>>()?;
    let k = args.len();
    let mut objs: Vec<TObj> = (0..k).map(TObj::Inlet).collect();
    objs.push(TObj::Obj(super::HV_PACK.to_string(), args));
    objs.push(TObj::Outlet(0));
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
            TObj::Outlet(0),
            TObj::Outlet(1),
            TObj::Obj(PD_SEL1.to_string(), n.args.clone()),
        ],
        conns: vec![(0, 0, 4, 0), (1, 0, 4, 1), (4, 0, 2, 0), (4, 1, 3, 0)],
    }
}

/// A one-symbol message's symbol: `symbol x` (or `symbol` alone, the empty symbol) or a one-symbol list.
fn one_sym(msg: &[QAtom]) -> Option<QAtom> {
    match msg {
        [QAtom::Sym(s)] if s == "symbol" => Some(QAtom::Sym(String::new())),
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

impl<'a> QSim<'a> {
    /// The value of a symbol atom: a constant's id, or the run-time id.
    fn sym_qv(&mut self, a: &QAtom) -> QV {
        match a {
            QAtom::Id(v) => v.clone(),
            QAtom::Sym(s) => QV::K(self.syms.intern(s) as f32),
            _ => unreachable!("sym_qv: not a symbol atom"),
        }
    }

    /// A pd-mode `trigger`'s `s` outlet `k` (module doc).
    pub(super) fn pd_trigger_s(
        &mut self,
        n: &Node,
        k: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let s = pd_trigger_sym(msg).ok_or_else(|| cerr(n, PD_TRIGGER_S_REFUSAL))?;
        self.emit(n.index, k, &[QAtom::Sym("symbol".into()), s], out, depth)
    }

    /// A pd-mode `route` (its `__switchcase ... route`) on a symbol message or a message whose selector is a
    /// run-time symbol (module doc); `false` (nothing done) for any other message, which keeps hvcc's lowering.
    pub(super) fn pd_route_sym(
        &mut self,
        n: &Node,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<bool, String> {
        let node = n.index;
        let k = n.args.len();
        let sym_args = matches!(n.args.first(), Some(Arg::Sym(_)));
        if let [QAtom::Sym(s), ..] = msg {
            if s != "symbol" {
                return Ok(false);
            }
            // `route_list` with one symbol atom (`pd_defaultsymbol`): a `symbol` argument's outlet sends `symbol x`
            // (`outlet_symbol`, past the case's `__slice`, which would drop the selector); otherwise the reject
            // outlet sends the one-symbol list, which every lowered consumer reads as `symbol x`.
            let Some(a) = one_sym(msg) else {
                return Ok(false);
            };
            let m = [QAtom::Sym("symbol".into()), a];
            let hit = if sym_args {
                n.args
                    .iter()
                    .position(|x| matches!(x, Arg::Sym(s) if s == "symbol"))
            } else {
                None
            };
            let Some(i) = hit else {
                self.emit(node, k, &m, out, depth)?;
                return Ok(true);
            };
            let dsts = self.out.get(&(node, i)).cloned().unwrap_or_default();
            for (d, _) in dsts {
                if self.node(d)?.name != super::HV_SLICE {
                    return Err(cerr(
                        n,
                        "a `route` case outlet without its `__slice` (internal)",
                    ));
                }
                self.emit(d, 0, &m, out, depth + 1)?;
            }
            return Ok(true);
        }
        let v = match msg.first() {
            Some(QAtom::Id(v)) => v.clone(),
            _ => return Ok(false),
        };
        // `route_anything`: the selector against each symbol argument (a float argument of a symbol `route` is
        // the empty symbol, `atom_getsymbolarg`; a float `route` rejects every selector); a case's `__slice`
        // drops the selector, as `route_anything` sends the rest.
        self.sel_id(n, msg, &v, out, depth)?;
        Ok(true)
    }

    /// A pd-mode `pack` with a symbol slot (`HV_PACK` from [`pd_pack_tmpl`]; module doc).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_pack_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let width = n.args.len();
        if inlet >= width {
            return Err(cerr(n, &format!("`pack` has no inlet {}", inlet)));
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
        let refuse = || cerr(n, PD_PACK_MSG_REFUSAL);
        // The value an atom stores in slot `i`, if it has the slot's type.
        let slot = |s: &mut Self, i: usize, a: &QAtom| -> Result<QV, String> {
            match (is_sym[i], a) {
                (false, QAtom::F(v)) => Ok(v.clone()),
                (true, QAtom::Sym(_) | QAtom::Id(_)) => Ok(s.sym_qv(a)),
                _ => Err(refuse()),
            }
        };
        if inlet > 0 {
            // A float inlet (`floatinlet_new`) or a symbol inlet (`symbolinlet_new`).
            let a = if is_sym[inlet] {
                one_sym(msg).ok_or_else(refuse)?
            } else {
                QAtom::F(one_f(msg).ok_or_else(refuse)?)
            };
            let v = slot(self, inlet, &a)?;
            return self.push(out, QStmt::Store(cells[inlet], v));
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
            self.push(out, QStmt::Store(c, v))?;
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
            let v = self.let_(out, QE::Load(*c))?;
            m.push(if is_sym[i] { QAtom::Id(v) } else { QAtom::F(v) });
        }
        self.emit(node, 0, &m, out, depth)
    }

    /// A pd-mode one-argument `sel` with its right inlet connected ([`PD_SEL1`], module doc).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_sel1_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let sym = matches!(n.args.first(), Some(Arg::Sym(_)));
        let init = match n.args.first() {
            Some(Arg::Sym(s)) => self.syms.intern(s) as f32,
            Some(Arg::Num(x)) => *x as f32,
            None => 0.0,
        };
        let c = self.cell(node, init);
        let refuse = || cerr(n, PD_SEL1_MSG_REFUSAL);
        let (f, s) = (one_f(msg), one_sym(msg));
        match inlet {
            1 => {
                let v = match (sym, f, s) {
                    (false, Some(v), _) => v,
                    (true, _, Some(a)) => self.sym_qv(&a),
                    _ => return Err(refuse()),
                };
                self.push(out, QStmt::Store(c, v))
            }
            0 => {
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
                let mut b = Vec::new();
                self.emit(node, 1, &rej, &mut b, depth)?;
                if is_f == sym {
                    // The message's type is not the argument's: always the reject outlet.
                    for st in b {
                        self.push(out, st)?;
                    }
                    return Ok(());
                }
                let k = self.let_(out, QE::Load(c))?;
                let eq = self.bin(n, out, super::BinOp::Eq, v, k)?;
                let mut a = Vec::new();
                self.emit(node, 0, &[QAtom::Bang], &mut a, depth)?;
                self.push(out, QStmt::If(super::QCond::NonZero(eq), a, b))
            }
            _ => Err(cerr(n, &format!("`sel` has no inlet {}", inlet))),
        }
    }

    /// May a message holding a run-time symbol reach inlet `inlet` of `n`? (Checked before any object's dispatch, so
    /// no other lowering sees a [`QAtom::Id`].)
    pub(super) fn takes_sym_id(&self, n: &Node, inlet: usize) -> bool {
        let nm = n.name.as_str();
        if n.kind == NodeKind::Placeholder {
            return nm == "msg";
        }
        nm == PD_SYMBOL
            || nm == PD_SEL1
            // a `route` case's `__slice` (it drops the selector); `unpack`'s slices would make a lone symbol
            // atom a selector
            || (nm == super::HV_SLICE
                && matches!(self.origin.get(&n.index), Some((_, o)) if o == "route"))
            || (nm == super::HV_PACK && n.args.iter().any(pack_sym_arg))
            || nm.starts_with(super::HV_SWITCH)
            || nm == super::HV_CAST_B
            || super::is_bang_obj(n)
            || (nm == super::HV_IF && inlet == 0)
            || nm == "print"
            // `text search`'s list method compares a symbol key with the lines' symbols (symvals/text.rs)
            || (inlet == 0
                && text::is_pd_text_box(n)
                && matches!(text::text_box(n), Ok(text::TextBox::Search { .. })))
            || makefilename::is_pd_mkfn_box(n)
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
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let init = match n.args.first() {
            Some(Arg::Sym(s)) => self.syms.intern(s),
            _ => 0,
        };
        let c = self.cell(node, init as f32);
        let set = match inlet {
            0 => pd_symbol_in0(msg).map_err(|w| cerr(n, w))?,
            1 => {
                let s = pd_symbol_in1(msg).map_err(|w| cerr(n, w))?;
                return match s {
                    SymIn::K(s) => {
                        let k = self.syms.intern(&s);
                        self.push(out, QStmt::Store(c, QV::K(k as f32)))
                    }
                    SymIn::Id(v) => self.push(out, QStmt::Store(c, v)),
                };
            }
            _ => return Err(cerr(n, &format!("`symbol` has no inlet {}", inlet))),
        };
        let m = match set {
            None => {
                let v = self.let_(out, QE::Load(c))?;
                vec![QAtom::Sym("symbol".into()), QAtom::Id(v)]
            }
            Some(SymIn::K(s)) => {
                let k = self.syms.intern(&s);
                self.push(out, QStmt::Store(c, QV::K(k as f32)))?;
                vec![QAtom::Sym("symbol".into()), QAtom::Sym(s)]
            }
            Some(SymIn::Id(v)) => {
                self.push(out, QStmt::Store(c, v.clone()))?;
                vec![QAtom::Sym("symbol".into()), QAtom::Id(v)]
            }
        };
        self.emit(node, 0, &m, out, depth)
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
    ) -> Result<(), String> {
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
        self.emit(node, k, msg, &mut chain, depth)?;
        for (i, id) in ids.iter().enumerate().rev() {
            let mut a = Vec::new();
            self.emit(node, i, msg, &mut a, depth)?;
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
