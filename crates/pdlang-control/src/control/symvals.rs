//! Run-time symbol values on the libpd / pdlang mode run-time queue (docs/DESIGN-symbols.md sections 1, 2 and 5,
//! step S1 part 1).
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
//!   is a symbol inlet (`symbolinlet_new`): a `symbol` message (or a one-symbol list) stores without output.
//! * `sel` / `select` ([`QSim::sel_id`]): a run-time symbol is compared with the id of each argument
//!   (`sel2_symbol`, `sel1_symbol`: `s == x_atom.a_w.w_symbol`) when the first argument is a symbol (a float
//!   argument of such a box is the empty symbol, `atom_getsymbolarg`); a box whose first argument is a float rejects
//!   every symbol. The reject outlet passes the id on (`outlet_symbol`).
//! * `print`: the id's string as a `type 2` atom (the IR reads it from the table).
//! * passed on unchanged by `trigger`'s bang and float outlets (a symbol reads as 0, `atom_getfloat`), a `spigot`
//!   (`__if`), a `send` and the case outlets of a `sel`, and as the trigger of a message box without `$`.
//!
//! Every other consumer refuses a run-time symbol by name ([`QUEUE_SYMID_REFUSAL`]): `t s` / `t a`, `pack s`, `$1` in
//! a message box and a run-time-selector `route` are step S1 part 2.

use super::{cerr, Arg, HashMap, Node, NodeKind, QAtom, QSim, QStmt, TObj, Tmpl, QE, QV};

#[cfg(test)]
#[path = "symvals_tests.rs"]
mod symvals_tests;

/// The libpd / pdlang mode run-time queue's `[symbol]` (the one primitive of its expansion, [`pd_symbol_tmpl`]).
pub(crate) const PD_SYMBOL: &str = "@hv __pd_symbol";

/// A run-time symbol reaching an object that does not lower one.
pub(crate) const QUEUE_SYMID_REFUSAL: &str = "a run-time symbol (a `symbol` box's stored value) into this object is \
     not lowered by the run-time queue (under -fcompat=libpd or pdlang it is lowered into `symbol`, `sel` / `select`, \
     `print`, a `trigger` bang or float outlet, `spigot`, `send` and a message box without `$`)";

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

/// A run-time symbol into `route` (it matches the message's selector, `symbol` for a symbol message: step S1 part 2).
pub(crate) const QUEUE_SYMID_ROUTE_REFUSAL: &str =
    "a run-time symbol into `route` is not lowered by the run-time queue";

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
        [QAtom::Id(_), ..] => Err(QUEUE_SYMID_REFUSAL),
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

impl<'a> QSim<'a> {
    /// May a message holding a run-time symbol reach inlet `inlet` of `n`? (Checked before any object's dispatch, so
    /// no other lowering sees a [`QAtom::Id`].)
    pub(super) fn takes_sym_id(&self, n: &Node, inlet: usize) -> bool {
        let nm = n.name.as_str();
        if n.kind == NodeKind::Placeholder {
            return nm == "msg";
        }
        nm == PD_SYMBOL
            || nm.starts_with(super::HV_SWITCH)
            || nm == super::HV_CAST_B
            || super::is_bang_obj(n)
            || (nm == super::HV_IF && inlet == 0)
            || nm == "print"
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
