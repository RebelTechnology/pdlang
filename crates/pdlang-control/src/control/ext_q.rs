//! C externals on the run-time control queue, libpd / pdlang mode (docs/DESIGN-externals.md 1.2 and 2.6).
//!
//! A message into a control inlet of a box of a control class (a descriptor with no signal let, [`ExtClass::kind`]) is a
//! [`QStmt::ExtCall`]: the
//! compiled patch calls the class's method through the externals runtime, and what the external sends out of an outlet while it runs
//! (`outlet_float`, `outlet_list`) runs the outlet's downstream at once, depth first, as Pd's `outlet_float` does
//! (`src/m_obj.c:601-610`). The downstream of each connected outlet is generated here as an arm of the statement, so
//! every analysis of a dispatch body sees it.
//!
//! What an outlet sends is read from the descriptor's outlet token: `c:float` is one float, `c:list<N>` (`c:list2` of
//! `linedrive`) a list of exactly N floats, which the arm binds to N consecutive locals and sends downstream as one list
//! message. The runtime's outlet hook carries the atoms of a message, not its kind, so a one-atom `outlet_list` and an
//! `outlet_float` look alike, which Pd's `pd_defaultlist` treats alike downstream as well (`scale` sends the one by a bang
//! before any message and the other after it: its outlet is `c:list1`). `c:bang` sends no atom (`outlet_bang`), and its
//! arm sends a bang downstream. An outlet of another type that is connected is refused ([`PD_EXT_OUTLET_REFUSAL`]).
//!
//! The method is picked at build time with Pd's own rules for a message the class has no exact method for
//! (`src/m_class.c:298-415`, `pd_defaultbang` / `pd_defaultfloat` / `pd_defaultlist`): a bang becomes an empty list for
//! a class with a list method, a float a one-atom list, and a list of one float goes to the float method when the
//! class has no list method. The run-time call then carries a method index, not a selector.
//!
//! Where the queue differs from Pd:
//!
//! * a message that is not a bang, a float, a list of floats or a message of a class method with float arguments (a
//!   symbol, `anything`, a run-time symbol) is refused naming the class ([`PD_EXT_MSG_REFUSAL`]), except a constant
//!   name at an atom the descriptor admits a symbol at ([`ExtClass::symbol_atoms`]: `pique`'s table names), which the
//!   call carries in its `syms`; a table atom only the running patch knows, or naming a table written at run time by
//!   anything but one `tabwrite~`, is refused by name ([`table_atoms_refusal`]);
//! * a list of two or more floats into a class that sends a list as long as the one it got (a `list` method and a
//!   `c:list1` outlet: `scale`) is refused ([`PD_EXT_LONG_LIST_REFUSAL`]) unless its descriptor's `listsends` line has
//!   an entry for the method ([`ExtClass::list_sends`]): a call of such a method has an arm per (outlet, length) the
//!   entry's rule gives for the message's length ([`list_arm_shapes`]), whatever the outlet's token, and refuses a
//!   length set by a message into another inlet ([`PD_EXT_LIST_RUNTIME_REFUSAL`]) or past the outlet hook's buffer
//!   ([`PD_EXT_LIST_ARM_REFUSAL`]); a constant name in such a list goes where the rule puts its atom;
//! * a feedback path from an outlet back into the same instance is refused ([`PD_EXT_REENTER_REFUSAL`]): Pd recurses
//!   until its stack limit, a dispatch program cannot follow it;
//! * a message into an inlet past the first is a method call only where the inlet forwards a selector (`peakamp~`'s
//!   `ft1`); a `floatinlet_new` inlet (`rdiv`'s right inlet) takes a float, or a list of one, as a write into the
//!   object ([`EXT_INLET_METHOD`]: no method runs, nothing is sent) and drops any other message as Pd's `inlet_wrong`
//!   does, and so does a unit's signal inlet whose scalar only the constructor knows (`<inlet>=ctor`: the write sets
//!   the scalar the runtime fills the unconnected inlet with); a proxy inlet (`inlet_new(.., proxy, 0, 0)`,
//!   [`ExtClass::proxy`]) calls a method of its proxy's class, picked by the same rules from that class's methods
//!   ([`EXT_PROXY_SHIFT`]); any other inlet is refused ([`PD_EXT_INLET_REFUSAL`]);
//! * a call carries at most [`EXT_CALL_MAX_FLOATS`] (256) floats, the runtime's call buffer; a longer message is refused
//!   naming the class ([`PD_EXT_LIST_REFUSAL`]);
//! * a method sends at most once out of each outlet per call as far as the analyses of the arms count (a class that
//!   sends more is not lowered);
//! * a float or a list of floats into a main signal inlet made by `CLASS_MAINSIGNALIN` that the lowering did not make
//!   the inlet's constant signal (beside a signal connection, or from a message box that also calls a method) is
//!   refused ([`PD_EXT_UNIT_FLOAT_REFUSAL`]), unless that inlet's scalar is the constructor's (`0=ctor`, ELSE's
//!   `pluck~`): there every message is a call, which the runtime dispatches as Pd does.
//!
//! A message with no method for it (a bang into a class with no bang, list or anything method, `clear` into a class
//! with no `clear` and no `anything` method, a float into a class with no float, list or anything method) changes
//! nothing and posts Pd's `<class>: no method for '<selector>'` line, as the queue's `error` print.
//!
//! A unit (a class with a signal let, `bob~`, `lrshift~`) is called the same way, between two of its `perform` calls:
//! a message that is not a float into its main signal inlet, any message into a main signal inlet declared by a
//! `signal` method (`trunc~`, `avg~`: no scalar, so a float there is a call too), or any message into one of its control
//! inlets (a `floatinlet_new` one, `c:float`), is a call (`lower/unit/ext.rs` `is_call_edge` leaves those edges in place;
//! a float into another signal inlet is the inlet's constant signal). The queue runs a message in control time before the next tick's
//! signal, as Pd's `sched_tick` runs the clocks due before `dsp_tick` (src/m_sched.c), so that tick's `perform` sees
//! what the method changed. A unit's signal outlets are never an arm of the call.

use super::ext::{
    ext_class, is_ext_control, is_ext_unit, AtomValue, ExtClass, Let, ListAtom, ListKind, ListRule,
    OutAtom, OutSel, OutShape, SizeRule, Stored, LIST_OUTLET_MAX,
};
use super::host::QUEUE_TARGETS_REFUSAL;
use super::queue::QShape;
use super::{
    cerr, Arg, Node, NodeKind, QAtom, QExtArm, QExtClock, QExtSel, QSim, QStmt, QTarget,
    EXT_CLOCK_METHOD, EXT_INLET_METHOD, QV,
};
use crate::control::CellId;
use pdlang_front::compat::ClassModel;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

#[cfg(test)]
#[path = "ext_q_tests.rs"]
mod ext_q_tests;

#[cfg(test)]
#[path = "ext_listsends_q_tests.rs"]
mod ext_listsends_q_tests;

/// A message into a C external that the queue does not call a method with.
pub(crate) const PD_EXT_MSG_REFUSAL: &str = "a message into a C external other than a bang, a float, a list of floats \
     or a message of one of its methods with float arguments (a symbol, `anything` or a run-time symbol: not lowered \
     yet) is not lowered in libpd / pdlang mode";
/// A feedback path from an external's outlet to the same instance.
pub(crate) const PD_EXT_REENTER_REFUSAL: &str = "a message reaching a C external again from its own outlet (a feedback \
     path through the external; Pd recurses until its stack limit) is not lowered in libpd / pdlang mode";
/// An inlet the queue does not drive.
pub(crate) const PD_EXT_INLET_REFUSAL: &str =
    "a message into an inlet other than the first of a C external is not \
     lowered in libpd / pdlang mode";
/// A float that reaches the main signal inlet of a unit as a message (beside a signal connection, or from a message box
/// that also calls a method).
pub(crate) const PD_EXT_UNIT_FLOAT_REFUSAL: &str = "a float or a list of floats into the main signal inlet of a C \
     external that reaches it beside a signal connection, or from a message box that also calls one of its methods \
     (Pd sets the inlet's scalar), is not lowered in libpd / pdlang mode";
/// A list of two or more floats into a class whose outlet sends a list as long as the one it got.
pub(crate) const PD_EXT_LONG_LIST_REFUSAL: &str =
    "a list of two or more floats into a C external that sends a list as long as the one it got \
     (`scale` scales every float of a list) is not lowered in libpd / pdlang mode: only a float, a bang and a list \
     of one float are";
/// A list into a class of a `listsends` entry whose messages' lengths a message into another of its inlets sets.
pub(crate) const PD_EXT_LIST_RUNTIME_REFUSAL: &str = "a list of two or more floats into a C external whose \
     outlets send lists of a length set by a message into another of its inlets (`unmerge`'s group size into inlet 1, \
     known only at run time) is not lowered in libpd / pdlang mode";
/// A message of a `listsends` rule longer than the runtime's outlet hook carries ([`LIST_OUTLET_MAX`]).
pub(crate) const PD_EXT_LIST_ARM_REFUSAL: &str = "a list of more than 64 floats out of a connected outlet of a C \
     external (the externals runtime's outlet hook holds 64 floats and clips a longer message) is not lowered in libpd \
     / pdlang mode";
/// The most floats one call of a C external carries: the runtime's call buffer holds this many (`pdlang_ext_call_f`), which is
/// cyclone's own bound on a list (`PDCYMAXN` of `maximum` and `minimum`). Kept equal to `PDLANG_EXT_CALL_MAX` in
/// externals/extrt/extrt.c (docs/STATE-ABI.md); the runtime runs nothing for a longer call.
pub(crate) const EXT_CALL_MAX_FLOATS: usize = 256;
/// A message with more floats than one call carries ([`EXT_CALL_MAX_FLOATS`]).
pub(crate) const PD_EXT_LIST_REFUSAL: &str =
    "a message of more than 256 floats into a C external (the externals runtime's call \
     buffer holds 256: a call of a longer list cannot run) is not lowered in libpd / pdlang mode";
/// An outlet whose message shape the queue does not build.
pub(crate) const PD_EXT_OUTLET_REFUSAL: &str =
    "a connection from an outlet of a C external that sends neither a float, \
     a bang nor a list of floats is not lowered in libpd / pdlang mode";
/// An outlet whose `outshapes` entry has a symbol the class makes at run time (an `n` atom): the compiled patch's
/// symbol table holds only the constant names, so such a name has no id to carry.
pub(crate) const PD_EXT_OUTLET_MADE_REFUSAL: &str =
    "a C external that makes a symbol at run time and sends it out of an outlet is not lowered in libpd / pdlang mode \
     (the run-time symbol pool is not built)";

/// A shape arm whose names would need more arms on one outlet of a call than [`EXT_ECHO_ARMS_MAX`].
pub(crate) const PD_EXT_ECHO_REFUSAL: &str =
    "a message into a C external that sends the names it was given on, \
     for which an outlet would need more than 64 arms, is not lowered in libpd / pdlang mode";
/// The most arms one outlet of a call may have when its shapes hold names ([`PD_EXT_ECHO_REFUSAL`]).
pub(crate) const EXT_ECHO_ARMS_MAX: usize = 64;

/// A message into a box of a `stored` line ([`Stored`]) that is not in the set of those it can get
/// ([`QSim::kept_messages`]), which its arms were built from.
pub(crate) const PD_EXT_STORED_REFUSAL: &str =
    "a message into a C external that keeps it and sends it later, from a source whose messages are not all known at \
     build time, is not lowered in libpd / pdlang mode";

/// The message a shape arm of the selector `sel` and `natoms` atoms sends downstream, as a message box sends the same
/// constant message: atom `i` the name `syms[i]` where that is not `None` (`syms` empty: every atom a float), else
/// the float bound to the local `param + i`; `bang` of no atom a bang, `float` of one float a float, `list` its atoms
/// (the empty list for none, `list` kept before a name first, `[list foo 1(`, and before one float, `[list 5(`, which
/// `[changed]` tells from `[5(`), any other selector `QAtom::Sym(sel)` then the atoms (`[mantissa 0 1 ...(`).
fn shape_message(sel: &str, natoms: usize, syms: &[Option<String>], param: u32) -> Vec<QAtom> {
    let name = |i: usize| syms.get(i).and_then(Option::as_ref);
    let atoms = (0..natoms).map(|i| match name(i) {
        Some(s) => QAtom::Sym(s.clone()),
        None => QAtom::F(QV::L(param + i as u32)),
    });
    match (sel, natoms) {
        ("bang", 0) => vec![QAtom::Bang],
        ("list", 0) => vec![QAtom::Sym("list".to_string())],
        ("float", 1) | ("list", 2..) if name(0).is_none() => atoms.collect(),
        _ => std::iter::once(QAtom::Sym(sel.to_string()))
            .chain(atoms)
            .collect(),
    }
}

/// The names of each arm of a shape holding names ([`OutAtom::Given`] `s` atoms, [`OutAtom::Const`] `c<name>`
/// ones): one per assignment of `names` (the box's, in order) to its `s` atoms, each one entry per atom, `None` at a
/// float; none when the shape has an `s` atom and `names` is empty. `None` past `most` arms.
fn shape_name_arms(
    s: &OutShape,
    names: &[String],
    most: usize,
) -> Option<Vec<Vec<Option<String>>>> {
    let mut arms: Vec<Vec<Option<String>>> = vec![Vec::new()];
    for a in &s.atoms {
        let (k, opts): (usize, Vec<Option<String>>) = match a {
            OutAtom::Floats(k) => (*k, vec![None]),
            OutAtom::Given(k) => (*k, names.iter().cloned().map(Some).collect()),
            OutAtom::Const(c) => (1, vec![Some(c.clone())]),
            OutAtom::Made(k) => (*k, Vec::new()),
        };
        for _ in 0..k {
            if arms.len().saturating_mul(opts.len()) > most {
                return None;
            }
            arms = arms
                .iter()
                .flat_map(|v| {
                    opts.iter().map(move |o| {
                        let mut v = v.clone();
                        v.push(o.clone());
                        v
                    })
                })
                .collect();
        }
    }
    Some(arms)
}

/// A method call of a box, for the arms of what it sends ([`QSim::ext_arms`]): the method (`None` for a proxy inlet's,
/// which is no method of the box's class), its atom count and the constant names among its atoms
/// ([`QStmt::ExtCall::syms`]).
#[derive(Clone, Copy)]
struct ExtCallMsg<'c> {
    method: Option<u32>,
    natoms: usize,
    syms: &'c [Option<String>],
    /// What the call makes a class of a `stored` line keep, and in which inlet ([`kept_message`]); `None` for another
    /// class's call and for one that keeps nothing.
    kept: Option<(usize, &'c EchoPart)>,
}

impl ExtCallMsg<'_> {
    /// The message the method got, its selector first: `Some(name)` at the selector and each name, `None` at a float.
    /// An `anything` call's atom 0 is its selector already.
    fn words(&self, cls: &ExtClass) -> Option<Vec<Option<String>>> {
        let sel = method_selector(cls, self.method?)?;
        let atoms = (0..self.natoms).map(|i| self.syms.get(i).cloned().flatten());
        Some(if sel == "anything" {
            atoms.collect()
        } else {
            std::iter::once(Some(sel.to_string()))
                .chain(atoms)
                .collect()
        })
    }
}

/// A part of a message ([`echo_parts`]): its selector, and per atom after it the name, or `None` for a float.
type EchoPart = (String, Vec<Option<String>>);

/// The distinct parts of the message `words` ([`ExtCallMsg::words`]) an `echoparts` outlet may send
/// ([`ExtClass::echoparts`]): each run that starts at a name and ends before a name or at the end, its first name the
/// selector. Parts that differ only in their floats are one, as an arm binds those. `None` past
/// [`EXT_ECHO_ARMS_MAX`] parts, or for one of more than [`LIST_OUTLET_MAX`] atoms, which the outlet hook clips.
fn echo_parts(words: &[Option<String>]) -> Option<Vec<EchoPart>> {
    let mut parts: Vec<EchoPart> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let Some(sel) = w else { continue };
        let ends = (i + 1..words.len()).filter(|j| words[*j].is_some());
        for end in ends.chain([words.len()]) {
            let atoms = &words[i + 1..end];
            if atoms.len() > LIST_OUTLET_MAX {
                return None;
            }
            if !parts.iter().any(|(s, a)| s == sel && a == atoms) {
                if parts.len() == EXT_ECHO_ARMS_MAX {
                    return None;
                }
                parts.push((sel.clone(), atoms.to_vec()));
            }
        }
    }
    Some(parts)
}

/// The forms in which a class whose `echoparts` line says `whole` ([`ExtClass::echowhole`]) may send the message `words`
/// ([`ExtCallMsg::words`]) on: as it is, and a `list` of one atom or none as the float, the symbol or the bang it
/// stands for too (ELSE's `router` sends `list 5`, its `robin` the float 5). `None` for one of more than
/// [`LIST_OUTLET_MAX`] atoms, which the outlet hook clips.
fn echo_whole(words: &[Option<String>]) -> Option<Vec<EchoPart>> {
    let (sel, atoms) = words.split_first()?;
    let sel = sel.clone()?;
    if atoms.len() > LIST_OUTLET_MAX {
        return None;
    }
    let other = match atoms {
        [] => Some("bang"),
        [None] => Some("float"),
        [Some(_)] => Some("symbol"),
        _ => None,
    };
    let other = other.filter(|_| sel == "list").map(str::to_string);
    let forms = std::iter::once(sel).chain(other);
    Some(forms.map(|s| (s, atoms.to_vec())).collect())
}

/// One arm `ext_arms` builds: (outlet, atoms bound, the selector a shape arm matches, the names it holds).
type ArmShape = (usize, usize, Option<QExtSel>, Vec<Option<String>>);

/// The message `msg` makes a class of the `stored` line `st` keep, under the selector the class sends it with:
/// `Ok(None)` when it keeps nothing (`set` alone, and a bang without the line's `bang`), `Err` for one whose kept form
/// is not one of the arms' (a run-time symbol, `set symbol` with no name after it, which ELSE's `hot` keeps as the
/// name `symbol`).
///
/// Pd's defaults first: the empty list is a bang, a list of one float or one name a `float` or a `symbol`. After `set`
/// the class keeps the message as its atoms spell it: `set list 5` sends a `list` of one float, `set float 5` a float.
fn kept_message(st: &Stored, msg: &[QAtom]) -> Result<Option<EchoPart>, ()> {
    let atoms = |a: &[QAtom]| -> Result<Vec<Option<String>>, ()> {
        a.iter()
            .map(|x| match x {
                QAtom::F(_) => Ok(None),
                QAtom::Sym(s) => Ok(Some(s.clone())),
                QAtom::Bang => Ok(Some("bang".to_string())),
                QAtom::Id(_) => Err(()),
            })
            .collect()
    };
    let one = |sel: &str, a: Vec<Option<String>>| Ok(Some((sel.to_string(), a)));
    let list = |a: Vec<Option<String>>| match a.as_slice() {
        [] if st.bang => one("bang", a),
        [] => Ok(None),
        [None] => one("float", a),
        [Some(_)] => one("symbol", a),
        _ => one("list", a),
    };
    match msg {
        [] | [QAtom::Bang] => list(Vec::new()),
        [QAtom::Bang, rest @ ..] => atoms(rest).and_then(|_| list(Vec::new())),
        [QAtom::F(_), ..] => list(atoms(msg)?),
        [QAtom::Id(_), ..] => Err(()),
        [QAtom::Sym(s), rest @ ..] => {
            let a = atoms(rest)?;
            match s.as_str() {
                "bang" => list(Vec::new()),
                "list" => list(a),
                "float" => one("float", vec![None]),
                "symbol" => match a.as_slice() {
                    [] => one("symbol", vec![Some(String::new())]),
                    [Some(_)] => one("symbol", a),
                    _ => Err(()),
                },
                "set" if st.set => match a.split_first() {
                    None => Ok(None),
                    Some((None, _)) => list(a),
                    Some((Some(sel), rest)) => match (sel.as_str(), rest) {
                        ("bang", _) => one("bang", Vec::new()),
                        ("float", _) => one("float", vec![None]),
                        ("symbol", [name @ Some(_), ..]) => one("symbol", vec![name.clone()]),
                        ("symbol", _) => Err(()),
                        _ => one(sel, rest.to_vec()),
                    },
                },
                _ => one(s, a),
            }
        }
    }
}

/// [`kept_message`] for an inlet of a class of a `stored bang` line ([`Stored::on_bang`]) whose methods are `methods`:
/// the message as Pd's defaults hand it to an `anything` method. A bang and the empty list are kept only where no
/// `bang` method takes them, and a `list` of one atom stays one (`pd_defaultlist`, src/m_class.c).
fn kept_whole(methods: &[String], msg: &[QAtom]) -> Result<Option<EchoPart>, ()> {
    let banged = methods.iter().any(|m| m == "bang");
    let atoms = |a: &[QAtom]| -> Result<Vec<Option<String>>, ()> {
        a.iter()
            .map(|x| match x {
                QAtom::F(_) => Ok(None),
                QAtom::Sym(s) => Ok(Some(s.clone())),
                QAtom::Bang => Ok(Some("bang".to_string())),
                QAtom::Id(_) => Err(()),
            })
            .collect()
    };
    let (sel, a) = match msg {
        [] | [QAtom::Bang, ..] => ("bang", Vec::new()),
        [QAtom::Id(_), ..] => return Err(()),
        [QAtom::F(_)] => ("float", vec![None]),
        [QAtom::F(_), ..] => ("list", atoms(msg)?),
        [QAtom::Sym(s), rest @ ..] => match (s.as_str(), atoms(rest)?) {
            ("bang", _) => ("bang", Vec::new()),
            ("float", _) => ("float", vec![None]),
            ("symbol", a) if a.is_empty() => ("symbol", vec![Some(String::new())]),
            ("symbol", a) if a.len() != 1 || a[0].is_none() => return Err(()),
            (s, a) => (s, a),
        },
    };
    if banged && a.is_empty() && matches!(sel, "bang" | "list") {
        return Ok(None);
    }
    Ok(Some((sel.to_string(), a)))
}

/// What the message `msg` into inlet `inlet` makes a box of `cls` with the creation atoms `args`, a class of the
/// `stored` line `st`, keep: [`kept_message`], or [`kept_whole`] for a `bang` line.
fn kept_at(
    cls: &ExtClass,
    st: &Stored,
    args: &[Arg],
    inlet: InletIdx,
    msg: &[QAtom],
) -> Result<Option<EchoPart>, ()> {
    if !st.on_bang {
        return kept_message(st, msg);
    }
    let methods = cls.proxy(inlet, args).map_or(&cls.methods, |p| &p.methods);
    kept_whole(methods, msg)
}

/// The message the creation atoms `args` of a box spell, as a class of a `stored bang ... args` line keeps it before any
/// other: led by a name that name's, one float a float, more a list, no atom the empty selector.
fn created_message(args: &[Arg]) -> EchoPart {
    let atom = |a: &Arg| match a {
        Arg::Sym(s) => Some(s.clone()),
        Arg::Num(_) => None,
    };
    let all: Vec<Option<String>> = args.iter().map(atom).collect();
    match all.as_slice() {
        [] => (String::new(), all),
        [Some(s), rest @ ..] => (s.clone(), rest.to_vec()),
        [None] => ("float".to_string(), all),
        _ => ("list".to_string(), all),
    }
}

/// `symbol <name>` into a class of a `stored` line with a `list` method and no `symbol` one is a list of that name
/// (`pd_defaultsymbol`, src/m_class.c), whose atoms the `list` slot takes; any other message is itself, the word `bang`
/// after its first atom the name it is there (`set bang`).
fn stored_default(methods: &[String], msg: &[QAtom]) -> Vec<QAtom> {
    let has = |s: &str| methods.iter().any(|m| m == s);
    let mut msg = msg.to_vec();
    for a in msg.iter_mut().skip(1) {
        if matches!(a, QAtom::Bang) {
            *a = QAtom::Sym("bang".to_string());
        }
    }
    match msg.as_slice() {
        [QAtom::Sym(s), rest @ ..] if s == "symbol" && has("list") && !has("symbol") => {
            let name = rest.first().cloned().unwrap_or(QAtom::Sym(String::new()));
            vec![QAtom::Sym("list".to_string()), name]
        }
        _ => msg,
    }
}

/// The messages each inlet of the boxes of a `stored` line can keep, each once ([`QSim::kept_messages`]).
type KeptSets = BTreeMap<(NodeId, usize), Vec<EchoPart>>;

/// The most messages the walk of [`QSim::kept_messages`] delivers before it stops with the sets it has.
const KEPT_WALK_MAX: usize = 1 << 16;

/// A message out of an outlet, as [`take_sent`] recorded it.
type Sent = (NodeId, OutletIdx, Vec<QAtom>);

thread_local! {
    /// The external boxes whose outlet arms the queue generation is inside, innermost last.
    static BUSY: RefCell<Vec<NodeId>> = const { RefCell::new(Vec::new()) };
    /// While [`QSim::kept_messages`] walks the graph: what the box it runs has sent.
    static SENT: RefCell<Option<Vec<Sent>>> = const { RefCell::new(None) };
    /// The last graph walked, held by its wires so that no other graph can take its address, and its sets.
    static KEPT: RefCell<Option<(super::qsim::WiresIn, Rc<KeptSets>)>> = const { RefCell::new(None) };
}

/// While the messages into the boxes of a `stored` line are listed, record `msg` out of `src`'s outlet `outlet` and
/// answer true: it is not delivered. False at any other time.
pub(super) fn take_sent(src: NodeId, outlet: OutletIdx, msg: &[QAtom]) -> bool {
    SENT.with(|s| match s.borrow_mut().as_mut() {
        Some(v) => {
            v.push((src, outlet, msg.to_vec()));
            true
        }
        None => false,
    })
}

/// The messages [`take_sent`] recorded since the last call.
fn take_walked() -> Vec<Sent> {
    SENT.with(|s| s.borrow_mut().as_mut().map(std::mem::take))
        .unwrap_or_default()
}

/// The class of the box `n` and its `stored` line, if it is a C external box with one.
fn stored_class(n: &Node) -> Option<(&'static ExtClass, &'static Stored)> {
    let cls = ext_class(&n.name).filter(|_| is_pd_ext_box(n))?;
    Some((cls, cls.stored.as_ref()?))
}

/// A message of the shape `shape`, its atom `i` where it is a run-time value the local `i`.
fn shape_atoms(shape: &[QShape]) -> Vec<QAtom> {
    let atom = |(i, s): (usize, &QShape)| match s {
        QShape::B => QAtom::Bang,
        QShape::S(x) => QAtom::Sym(x.clone()),
        QShape::F => QAtom::F(QV::L(i as u32)),
        QShape::I => QAtom::Id(QV::L(i as u32)),
    };
    shape.iter().enumerate().map(atom).collect()
}

/// The arms of the outlet `outlet` that sends one of the kept messages `msgs`: one per message, matched by its
/// selector and names; when all are floats and lists of two or more floats, one per count, matched by it alone as an
/// outlet token's are (a list of one float is no float to a box after it that keeps what it gets). `None` past
/// [`EXT_ECHO_ARMS_MAX`] messages, or for one of more than [`LIST_OUTLET_MAX`] atoms, which the outlet hook clips.
fn stored_shapes(outlet: usize, msgs: Vec<EchoPart>) -> Option<Vec<ArmShape>> {
    if msgs.len() > EXT_ECHO_ARMS_MAX || msgs.iter().any(|(_, a)| a.len() > LIST_OUTLET_MAX) {
        return None;
    }
    let floats = |(sel, a): &EchoPart| {
        (sel == "float" && a.len() == 1 || sel == "list" && a.len() > 1)
            && a.iter().all(Option::is_none)
    };
    let counted = msgs.iter().all(floats);
    let mut arms: Vec<ArmShape> = Vec::new();
    for (sel, atoms) in msgs {
        let n = atoms.len();
        let arm = if counted {
            (outlet, n, None, Vec::new())
        } else if atoms.iter().any(Option::is_some) {
            (outlet, n, Some(QExtSel::Const(sel)), atoms)
        } else {
            (outlet, n, Some(QExtSel::Const(sel)), Vec::new())
        };
        if !arms.contains(&arm) {
            arms.push(arm);
        }
    }
    Some(arms)
}

/// Is [`QSim::kept_messages`] running a box to see what it sends?
pub(super) fn walking() -> bool {
    SENT.with(|s| s.borrow().is_some())
}

/// Is `n` a box of a C external the queue can call: a control class or a unit (mixed or not; [`ExtClass::kind`])? A
/// message reaches a unit only where the lowering left a call edge into it (`lower/unit/ext.rs` `is_call_edge`: a float
/// into a signal inlet is that inlet's constant signal instead).
pub(crate) fn is_pd_ext_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && (is_ext_control(&n.name) || is_ext_unit(&n.name))
}

/// Is `n` a box the queue must exist for in `p`: a control class, a unit a message edge reaches (a source that is no
/// signal object: `avg~`'s `bang`, `bob~`'s `clear`), or a mixed one with a clock (the clock's firing is a queue node
/// and what it sends out runs the downstream; with no outlet connected it still runs, as Pd's does, since `perform` may
/// read what it leaves: `sigmund~`'s analysis empties the buffer its `perform` fills)? A unit nothing calls and has no
/// clock is a unit alone. An ELSE `message` or `click` the desugaring left as it is (no descriptor) is one too, so
/// [`ext_boxes`] refuses it with its reason before the static schedule names it an unsupported target.
pub(crate) fn is_pd_ext_target(p: &super::Patch, n: &Node) -> bool {
    if is_else_message(n) || is_else_click(n) {
        return true;
    }
    is_pd_ext_box(n)
        && (is_ext_control(&n.name)
            || p.edges.iter().any(|e| {
                e.dst_node == n.index
                    && p.node(e.src_node)
                        .is_some_and(|s| !crate::pdparse::sig_src_node(s))
            })
            || ext_class(&n.name).is_some_and(|c| c.clocks > 0)
            || ext_class(&n.name).is_some_and(|c| sends_from_perform_wired(p, n, c)))
}

/// Does the C external box `n` of class `cls` send from `perform` out of a connected message outlet? Its unit call is
/// then the call of its perform target ([`ExtClass::PERFORM_CLOCK`]).
fn sends_from_perform_wired(p: &super::Patch, n: &Node, cls: &ExtClass) -> bool {
    let outs = cls.box_outlets(&n.args);
    cls.sends_from_perform()
        && p.edges.iter().any(|e| {
            e.src_node == n.index && matches!(outs.get(e.src_outlet.index()), Some(Let::Control(_)))
        })
}

/// The boxes a message a C external sends from its perform routine may reach and still run right after the unit's
/// call, where Pd runs it inside the tick's DSP: boxes whose effect no signal computation of the same tick reads. Their
/// messages are passed on.
const PERFORM_SEND_PASS: &[&str] = &[
    "f",
    "float",
    "i",
    "int",
    "t",
    "trigger",
    "sel",
    "select",
    "route",
    "moses",
    "spigot",
    "change",
    "swap",
    "pack",
    "unpack",
    "+",
    "-",
    "*",
    "/",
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
    "%",
    "mod",
    "div",
    "abs",
    "inlet",
    "outlet",
    "s",
    "send",
    "r",
    "receive",
    // The control forms the queue's message graph writes these boxes as.
    "@hv __switchcase",
    "@hv __if",
    "@hv __cast_b",
    "@hv __var",
    "@hv __pack",
    "@hv __slice",
    "@hv __pd_sel1",
    "@hv __pd_route1",
    "@hv __inlet_right",
    "@hv __floor",
    "@hv __ceil",
];
/// Boxes that end such a message's walk: a print, and the timed boxes, whose output is a later message of the queue
/// (as the clock it sets is in Pd, run at the next tick start).
const PERFORM_SEND_END: &[&str] = &["print", "del", "delay", "metro", "pipe", "@hv __delay"];

/// A message the C external `n` sends from its perform routine reaches the box named in the text.
pub(crate) const PD_EXT_PERFORM_SEND_REFUSAL: &str = "a message the C external sends from its perform routine reaches \
     a box other than a print, a delay or a control box (float, trigger, select, route, spigot, pack, arithmetic): Pd \
     runs it in the middle of the tick's DSP, before or after that box's own signal computation as the DSP order \
     falls, which is not lowered in libpd / pdlang mode";

/// The refusal of the C external box `n` whose perform routine sends out of an outlet whose downstream (`out`, the
/// queue's message graph, with each `send` reaching its receives) reaches a box that is neither passing nor ending
/// ([`PERFORM_SEND_PASS`], [`PERFORM_SEND_END`]), naming the first such box: a signal object, another external, a
/// table, a message box that sends to a name. The unit's own message outlets are where the walk starts.
fn perform_send_refusal(
    p: &super::Patch,
    out: &std::collections::HashMap<(NodeId, OutletIdx), Vec<(NodeId, InletIdx)>>,
    n: &Node,
    cls: &ExtClass,
) -> Option<Diag> {
    let mut todo: Vec<(NodeId, OutletIdx)> = cls
        .box_outlets(&n.args)
        .iter()
        .enumerate()
        .filter(|(_, l)| **l != Let::Signal)
        .map(|(o, _)| (n.index, OutletIdx::new(o)))
        .collect();
    let mut seen = std::collections::HashSet::new();
    while let Some(from) = todo.pop() {
        for &(d, _) in out.get(&from).map(|v| v.as_slice()).unwrap_or(&[]) {
            if !seen.insert(d) {
                continue;
            }
            let Some(m) = p.node(d) else {
                continue;
            };
            let msg = m.kind == NodeKind::Placeholder && m.name == "msg";
            let atom = m.kind == NodeKind::Placeholder && m.name == "floatatom";
            let name = m.name.as_str();
            // A control form of the message graph is named by its primitive and the box it stands for.
            let kind = match name.strip_prefix("@hv ") {
                Some(rest) => &name[..4 + rest.find(' ').unwrap_or(rest.len())],
                None => name,
            };
            let refuse = || {
                cerr::<Diag>(
                    n,
                    &format!(
                        "{} (`{}`, node {})",
                        PD_EXT_PERFORM_SEND_REFUSAL, name, m.index
                    ),
                )
            };
            if msg {
                if m.body.iter().any(|t| t.contains(';')) {
                    return Some(refuse());
                }
            } else if !atom && (m.kind != NodeKind::Object || !PERFORM_SEND_PASS.contains(&kind)) {
                if m.kind == NodeKind::Object && PERFORM_SEND_END.contains(&kind) {
                    continue;
                }
                return Some(refuse());
            }
            if matches!(name, "s" | "send") && m.kind == NodeKind::Object {
                let Some(Arg::Sym(to)) = m.args.first() else {
                    return Some(refuse());
                };
                for r in p.nodes.iter().filter(|r| {
                    r.kind == NodeKind::Object
                        && matches!(r.name.as_str(), "r" | "receive")
                        && matches!(r.args.first(), Some(Arg::Sym(s)) if s == to)
                }) {
                    todo.push((r.index, OutletIdx::new(0)));
                }
            }
            todo.extend(out.keys().filter(|k| k.0 == d).copied());
        }
    }
    None
}

/// Does a message into inlet `inlet` of the C external box `n` reach something the queue calls: the main inlet, an
/// inlet that forwards a selector (`peakamp~`'s `ft1`), an inlet that takes a float into the object (`rdiv`'s right
/// inlet) or a proxy inlet (`pack2`'s)?
pub(crate) fn is_ext_call_inlet(n: &Node, inlet: InletIdx) -> bool {
    is_pd_ext_box(n)
        && (inlet == InletIdx::new(0)
            || ext_class(&n.name).is_some_and(|c| {
                forwarded_selector(c, inlet, &n.args).is_some()
                    || writes_float(c, inlet, &n.args)
                    || c.proxy(inlet, &n.args).is_some()
            }))
}

/// The method an inlet past the first of a box with the creation atoms `args` forwards its message to
/// (`inlet_new(.., &s_float, gensym("ft1"))`: `ft1`). An inlet whose selector is one of the class's own slots
/// (`floatinlet_new`, which the descriptor writes `c:float`) forwards to no method: see [`writes_float`].
fn forwarded_selector<'a>(cls: &'a ExtClass, inlet: InletIdx, args: &[Arg]) -> Option<&'a str> {
    match cls.box_lets(args).inlets.get(inlet.index()) {
        Some(Let::Control(Some(sel)))
            if inlet > InletIdx::new(0) && !SLOTS.contains(&sel.as_str()) =>
        {
            Some(sel.as_str())
        }
        _ => None,
    }
}

/// Is inlet `inlet` of a box of the class with the creation atoms `args` a `floatinlet_new` inlet (the descriptor's
/// `c:float` past the first inlet)? Pd's
/// `floatinlet_float` writes the float into the object's slot and runs no method (`src/m_obj.c:247-250`); the call is
/// the runtime's write into the inlet ([`EXT_INLET_METHOD`]). So is a signal inlet past the first whose scalar only the
/// constructor knows (`<inlet>=ctor`, [`ExtClass::ctor_scalar`]): Pd's `inlet_float` of a signal inlet sets its scalar
/// (`src/m_obj.c:126-131`) and runs nothing, and the runtime fills the inlet from that scalar before each `perform` while
/// no signal reaches it. `inlet_list` and a `float` message reach `inlet_float` by the same rules as for a
/// `floatinlet_new` inlet ([`written_float`]).
fn writes_float(cls: &ExtClass, inlet: InletIdx, args: &[Arg]) -> bool {
    inlet > InletIdx::new(0)
        && match cls.box_lets(args).inlets.get(inlet.index()) {
            Some(Let::Control(Some(sel))) => sel == "float",
            Some(Let::Signal) => cls.ctor_scalar(inlet, args),
            _ => false,
        }
}

/// The float a message writes into a `floatinlet_new` inlet, by Pd's rules for the class `floatinlet_class` (a `float`
/// method and an `anything` one that is `inlet_wrong`): a float, a `float` message (`pd_typedmess` takes the first atom
/// of one, 0 with none) and a list of one float (`pd_defaultlist`) write it; a bang, a symbol, a list of two or more
/// atoms and every other message reach `inlet_wrong`, which posts `inlet: expected 'float' ...` and changes nothing
/// (pdlang does not post), so they write nothing. A host receiver may send any of them, so none can be refused.
fn written_float(msg: &[QAtom]) -> Option<QV> {
    match msg {
        [QAtom::F(x)] => Some(x.clone()),
        [QAtom::Sym(s)] if s == "float" => Some(QV::K(0.0)),
        [QAtom::Sym(s), QAtom::F(x), ..] if s == "float" => Some(x.clone()),
        [QAtom::Sym(s), QAtom::F(x)] if s == "list" => Some(x.clone()),
        _ => None,
    }
}

/// The float a message into a forwarding inlet carries: `inlet_float` forwards a float, and `inlet_list` of a
/// float-forwarding inlet re-sends the whole list as the inlet's selector (`src/m_obj.c:170-175`), so the method takes
/// the first float and `pd_typedmess` drops the rest. A bang or a symbol is `inlet_wrong`, an error Pd posts and the
/// queue refuses.
fn forwarded_float(msg: &[QAtom]) -> Option<QV> {
    let floats = |a: &[QAtom]| -> Option<QV> {
        match a.first() {
            Some(QAtom::F(x)) if a.iter().all(|y| matches!(y, QAtom::F(_))) => Some(x.clone()),
            _ => None,
        }
    };
    match msg {
        [QAtom::Sym(s), rest @ ..] if s == "float" || s == "list" => floats(rest),
        _ => floats(msg),
    }
}

/// Each C external box of `p` -> its instance number: its position in [`ext_boxes`] (none in hvcc mode).
pub(super) fn ext_numbers(p: &super::Patch) -> std::collections::HashMap<NodeId, u32> {
    if p.compat.rules().class_model() == ClassModel::Hvcc {
        return std::collections::HashMap::new();
    }
    let mut boxes: Vec<NodeId> = p
        .nodes
        .iter()
        .filter(|n| is_pd_lowered_box(n))
        .map(|n| n.index)
        .collect();
    boxes.sort_unstable();
    boxes
        .into_iter()
        .enumerate()
        .map(|(k, n)| (n, k as u32))
        .collect()
}

/// Is `n` a box of a C external with an instance in the runtime: a unit, a control class or both?
fn is_pd_lowered_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && super::is_lowered_external(&n.name)
}

/// The caps on one patch's classes, instances and (separately) inlets and outlets made by `inlet_new` /
/// `floatinlet_new` / `signalinlet_new` and `outlet_new`. The runtime's tables in the patch's `externals` block are
/// sized from the patch's own counts, up to these; `MAX_CLASSES`, `MAX_INST` and `MAX_LETS` in
/// `externals/extrt/extrt.c` are the same values, for its introspection build.
const EXTRT_MAX_CLASSES: usize = 32;
const EXTRT_MAX_INSTANCES: usize = 128;
const EXTRT_MAX_LETS: usize = 256;

/// The refusal of a patch whose C external boxes need more of one runtime table than it holds.
pub(crate) fn extrt_cap_refusal(what: &str, count: usize, cap: usize) -> String {
    format!(
        "a patch with {} C external {} is not lowered in libpd / pdlang mode: the externals runtime's table of C external {} holds {} \
         per patch",
        count, what, what, cap
    )
}

/// The message the desugaring's load-time `[loadbang]` sends into a C external with a `loadbang` method
/// (`desugar::extload`): the method with Pd's `LB_LOAD`.
pub(crate) const LOADBANG_CALL: [&str; 2] = ["loadbang", "0"];

/// Is `e` the desugaring's load-time call into the C external box `n` (`desugar::extload`): from the message box it
/// adds just past the box's moved index, which sends [`LOADBANG_CALL`]?
fn is_load_call_edge(p: &super::Patch, n: &Node, e: &super::Edge) -> bool {
    e.dst_node == n.index
        && e.dst_inlet == InletIdx::new(0)
        && e.src_node == n.index.succ()
        && p.node(e.src_node).is_some_and(|s| {
            s.kind == NodeKind::Placeholder && s.name == "msg" && s.body == LOADBANG_CALL
        })
}

/// The refusal of a connection into the C external box `n` whose class has no inlet (`CLASS_NOINLET`), named at the
/// box the connection leaves: Pd's `canvas_connect` finds no inlet and loads the patch without the connection. The
/// desugaring's load-time call is no connection: Pd sends `loadbang` to the object itself.
fn noinlet_connection_refusal(p: &super::Patch, n: &Node) -> Option<Diag> {
    let e = p
        .edges
        .iter()
        .find(|e| e.dst_node == n.index && !is_load_call_edge(p, n, e))?;
    let src = p.node(e.src_node)?;
    Some(
        cerr::<Diag>(
            src,
            &format!(
                "a connection into inlet {} of `{}`, a C external with no inlet: vanilla Pd refuses it (\"connection \
                 failed\")",
                e.dst_inlet, n.name
            ),
        )
        .code(Code::BadConnection),
    )
}

/// The index the C external box `n` has in the patch as parsed, whose canvas is `index / SUB_BASE`: the desugaring
/// moves a box with a `loadbang` method past every node and leaves its load-time `[loadbang]` at the box's index
/// (`desugar::extload`), the source of the call's message box; any other box keeps its index.
fn parsed_index(p: &super::Patch, n: &Node) -> NodeId {
    p.edges
        .iter()
        .find(|e| is_load_call_edge(p, n, e))
        .and_then(|call| p.edges.iter().find(|e| e.dst_node == call.src_node))
        .map_or(n.index, |e| e.src_node)
}

/// The refusal of the box `n` of a class whose `loadbang` method sends when Pd calls it with `LB_CLOSE`
/// ([`ExtClass::close_sends`]) in a sub-patch or an abstraction: Pd makes that call when the canvas closes, and pdlang
/// builds no close-time call. On the root canvas Pd never makes it, and the box builds. Named at the box as parsed.
fn close_call_refusal(p: &super::Patch, n: &Node, cls: &ExtClass) -> Option<Diag> {
    let at = parsed_index(p, n);
    (cls.close_sends.is_some() && at.canvas() != 0).then(|| {
        let why = format!(
            "`{}` in a sub-patch or an abstraction: Pd calls the `loadbang` method of the C external with `LB_CLOSE` \
             when the patch closes, and pdlang builds no close-time call",
            n.name
        );
        cerr(&Node { index: at, ..n.clone() }, &why)
    })
}

/// The C external instances of `p` in box order (libpd / pdlang mode; none in hvcc mode): every box of a lowered class,
/// unit or control or both, so the number of a box is the same in its unit's `perform` call, in [`QStmt::ExtCall::inst`]
/// and in the init sequence. A box whose creation arguments Pd would not accept, or with a symbol where a rule of its
/// descriptor reads a float ([`ExtClass::symbol_args_refusal`]), or a flag that turns on a heap leak
/// ([`ExtClass::leak_flag_refusal`]), is refused here, reached or not.
pub fn ext_boxes(p: &super::Patch) -> Result<Vec<super::QExt>, Diag> {
    if p.compat.rules().class_model() == ClassModel::Hvcc {
        return Ok(Vec::new());
    }
    // An ELSE `sr~` / `nyquist~` (no descriptor) the desugaring left as it is (`desugar::extload`): its own reason.
    if let Some(n) = p.nodes.iter().find(|n| else_sr_class(n).is_some()) {
        let why = else_sr_refusal(p, n)
            .unwrap_or_else(|| "a box the desugaring did not lower (internal)".to_string());
        return Err(cerr(n, &why));
    }
    // An ELSE `message` / `click` (no descriptor) the desugaring left as it is: its own reason.
    if let Some(n) = p.nodes.iter().find(|n| is_else_message(n)) {
        let why = else_message_plan(p, n)
            .err()
            .unwrap_or_else(|| "a box the desugaring did not lower (internal)".into());
        return Err(cerr(n, why.text()));
    }
    if let Some(n) = p.nodes.iter().find(|n| is_else_click(n)) {
        let why = else_click_refusal(p)
            .unwrap_or_else(|| "a box the desugaring did not lower (internal)".to_string());
        return Err(cerr(n, &why));
    }
    let mut v = Vec::new();
    let mut boxes: Vec<&Node> = p.nodes.iter().filter(|n| is_pd_lowered_box(n)).collect();
    boxes.sort_by_key(|n| n.index);
    let mut classes: Vec<String> = Vec::new();
    let (mut inlets, mut outlets) = (0usize, 0usize);
    for (k, n) in boxes.iter().enumerate() {
        // An ELSE `lb` / `loadbanger` the desugaring left as it is (`desugar::extload`): its own reason.
        if is_else_lb(n) {
            if let Some(why) = else_lb_refusal(p, n) {
                return Err(cerr(n, &why));
            }
        }
        if is_else_initmess(n) {
            if let Err(why) = else_initmess_plan(p, n) {
                return Err(cerr(n, why.text()));
            }
        }
        let cls = ext_class(&n.name)
            .ok_or_else(|| cerr::<Diag>(n, "a class without a descriptor (internal)"))?;
        if let Some(why) = close_call_refusal(p, n, cls) {
            return Err(why);
        }
        let lets = cls.box_lets(&n.args);
        if lets.inlets.is_empty() {
            if let Some(why) = noinlet_connection_refusal(p, n) {
                return Err(why);
            }
        }
        // The runtime's tables (`externals/extrt/extrt.c`) are global and hold one patch: the first box past a cap is
        // refused here instead of failing when the patch runs.
        if !classes.contains(&n.name) {
            classes.push(n.name.clone());
            // a proxy class is a `class_new` of the box class's setup: an entry of the same table
            classes.extend(
                cls.proxy_classes()
                    .iter()
                    .map(|p| format!("{}\0{}", n.name, p)),
            );
            if classes.len() > EXTRT_MAX_CLASSES {
                return Err(cerr(
                    n,
                    &extrt_cap_refusal("classes", classes.len(), EXTRT_MAX_CLASSES),
                ));
            }
        }
        if k + 1 > EXTRT_MAX_INSTANCES {
            return Err(cerr(
                n,
                &extrt_cap_refusal("instances", k + 1, EXTRT_MAX_INSTANCES),
            ));
        }
        // `inlet_new` / `floatinlet_new` / `signalinlet_new` each take a table entry; the first inlet is the object's own
        // unless it is a proxy's
        inlets += cls.inlet_records(&n.args);
        if inlets > EXTRT_MAX_LETS {
            return Err(cerr(
                n,
                &extrt_cap_refusal("inlets", inlets, EXTRT_MAX_LETS),
            ));
        }
        let outs = cls.box_outlets(&n.args);
        outlets += outs.len();
        if outlets > EXTRT_MAX_LETS {
            return Err(cerr(
                n,
                &extrt_cap_refusal("outlets", outlets, EXTRT_MAX_LETS),
            ));
        }
        cls.check_creation(&n.args)
            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        cls.check_shape(&n.args)
            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        if let Some(why) =
            cls.multiout_args_refusal(&n.args, &|k| signal_into(p, n.index, InletIdx::new(k)))
        {
            return Err(cerr(n, &why));
        }
        cls.heap_ctor_bytes(&n.args)
            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        if let Some(why) = cls.symbol_args_refusal(&n.args) {
            return Err(cerr(n, &why));
        }
        if let Some(why) = cls.leak_flag_refusal(&n.args) {
            return Err(cerr::<Diag>(n, &why).id("LEAK_REFUSAL"));
        }
        v.push(super::QExt {
            node: n.index,
            class: cls.name.clone(),
            setup: cls.setup.clone(),
            creation: n.args.clone(),
            in_lets: ExtClass::let_kinds(lets.inlets),
            out_lets: ExtClass::let_kinds(&outs),
        });
    }
    // a box of a class that reads what only another class's code makes, with no box of such a class in the patch
    let names: Vec<&str> = v.iter().map(|e| e.class.as_str()).collect();
    for (e, n) in v.iter().zip(&boxes) {
        if let Some(why) = ext_class(&e.class).and_then(|c| c.needs_refusal(&names)) {
            return Err(cerr(n, &why));
        }
    }
    // the tables the boxes name: each refusal here, before any route is chosen
    ExtClass::patch_tables(p, &v)?;
    Ok(v)
}

/// The heap of each of the instances `boxes` ([`ext_boxes`]), in bytes, by instance number: [`ExtClass::box_heap`] over
/// the method calls of `plan` (`None`: a patch without a run-time queue, whose boxes get no message) whose arguments
/// are all constants, each rule evaluated at the sample rate `max_sr` (`--max-sample-rate`), and the calls of a `widest`
/// entry and of a method whose rule counts its atoms whatever their arguments ([`box_consts`]). Another call with a
/// run-time argument adds nothing. The one number of a box's heap, which the patch's minimum adds up
/// ([`ExtClass::heap_minimum`]).
pub fn box_heaps(
    boxes: &[super::QExt],
    plan: Option<&super::QueuePlan>,
    max_sr: u32,
) -> Result<Vec<u64>, Diag> {
    let calls = plan.map(super::QueuePlan::ext_calls).unwrap_or_default();
    let mut out = Vec::with_capacity(boxes.len());
    for (k, e) in boxes.iter().enumerate() {
        let cls = ext_class(&e.class)
            .ok_or_else(|| diag!("`{}`: no descriptor of the external class", e.class))?;
        let consts = box_consts(cls, &e.creation, k, &calls);
        out.push(cls.box_heap(&e.creation, &msg_calls(&consts), max_sr)?);
    }
    Ok(out)
}

/// The method calls of `calls` into instance `k` (a box of `cls` with the creation atoms `args`) whose arguments are all
/// constants, or whose heap rule reads no argument but their count (`limit`'s and `unmerge`'s copies of a message):
/// (selector, atoms, runs once), the atoms 0 in the second case. A call of a `widest` entry into a box whose right
/// operand is two or more floats is instead the `list` method's call of as many atoms as the rule sends (max(L, k),
/// [`widest_heap_call`]), whatever its arguments.
fn box_consts<'a>(
    cls: &'a ExtClass,
    args: &[Arg],
    k: usize,
    calls: &[super::ExtCallSite],
) -> Vec<(&'a str, Vec<f32>, bool)> {
    calls
        .iter()
        .filter(|c| c.inst as usize == k)
        .filter_map(|c| {
            if let Some(n) = widest_heap_call(cls, args, c.method, c.args.len()) {
                return Some(("list", vec![0.0; n], c.once));
            }
            let sel = method_selector(cls, c.method)?;
            let counted = |m: &super::ext::MsgHeap| {
                m.selector == sel && matches!(m.rule, SizeRule::Count { .. } | SizeRule::Const(_))
            };
            if cls.msgheap.iter().any(counted) {
                return Some((sel, vec![0.0; c.args.len()], c.once));
            }
            let atoms = c
                .args
                .iter()
                .map(|a| match a {
                    QV::K(x) => Some(*x),
                    QV::L(_) => None,
                })
                .collect::<Option<Vec<f32>>>()?;
            Some((sel, atoms, c.once))
        })
        .collect()
}

/// The atom count of the message a call of `l` floats of the method `method` sends from a box of `cls` with the creation
/// atoms `args`, when the method's entry is `widest` and the box's right operand is two or more floats (k >= 2): the
/// count the `list` method's `msgheap` rule is read at. Such a class's buffer holds the message it sends, and the
/// generator measures the rule on a box of one right-operand float, where that count is the list's own (`op`'s
/// `op_dooutput` grows its buffer to max(L, k) atoms, a float being L = 1). `None` otherwise: a box of k = 1 keeps the
/// measured entries of its methods.
fn widest_heap_call(cls: &ExtClass, args: &[Arg], method: u32, l: usize) -> Option<usize> {
    let rule = list_rule_of(cls, args, method, l)?;
    if !matches!(rule.kind, ListKind::Widest(_)) {
        return None;
    }
    (widest_len(cls, args, rule, 1)? > 1)
        .then(|| widest_len(cls, args, rule, l))
        .flatten()
}

/// The atom count of the longest message one call of `rule` with `l` floats sends from a box of `cls` with the creation
/// atoms `args` (a `widest` rule's max(L, k)); `None` when the rule refuses the call.
fn widest_len(cls: &ExtClass, args: &[Arg], rule: &ListRule, l: usize) -> Option<usize> {
    rule.calls(cls, args, l, &[])
        .ok()
        .and_then(|m| m.iter().map(|(_, a)| a.len()).max())
}

fn msg_calls<'a>(consts: &'a [(&'a str, Vec<f32>, bool)]) -> Vec<super::ext::MsgCall<'a>> {
    consts
        .iter()
        .map(|(selector, atoms, once)| super::ext::MsgCall {
            selector,
            atoms,
            once: *once,
        })
        .collect()
}

impl ExtClass {
    /// Whether an outlet of a box of the class with the creation atoms `args` sends a name it was given as its
    /// selector: an `(s)` shape of the box's `outshapes` ([`ExtClass::box_lets`], [`OutSel::Given`]).
    pub(crate) fn echoes_selector(&self, args: &[Arg]) -> bool {
        self.box_lets(args)
            .outshapes
            .iter()
            .any(|(_, ss)| ss.iter().any(OutShape::given_sel))
    }

    /// The least heap, in bytes (a multiple of 16), the external boxes `boxes` ([`ext_boxes`]) of one ctx need from the
    /// one heap they share (docs/DESIGN-extrt-host.md 5.4): each box's [`box_heaps`] entry rounded up to the heap's
    /// 16-byte unit, added; and, when more than one box has a heap, the constructor's blocks (`heap_ctor` for its
    /// arguments, rounded up to 16) of each box whose constant `peak` messages take its heap past `heap_ctor` +
    /// `heap_msg`. Alone in the heap such a box's `realloc` grows in place into the free tail, as the descriptor
    /// generator measured the rule; beside another box's blocks it may move, holding its old block (at most its
    /// constructor's) beside the new one until the call returns. 0 when no box allocates. `plan` and `max_sr` as
    /// [`box_heaps`].
    pub fn heap_minimum(
        boxes: &[super::QExt],
        plan: Option<&super::QueuePlan>,
        max_sr: u32,
    ) -> Result<u64, Diag> {
        let round16 = |n: u64| n.div_ceil(16) * 16;
        let heaps = box_heaps(boxes, plan, max_sr)?;
        let mut min: u64 = heaps.iter().map(|&h| round16(h)).sum();
        if heaps.iter().filter(|&&h| h > 0).count() < 2 {
            return Ok(min);
        }
        let calls = plan.map(super::QueuePlan::ext_calls).unwrap_or_default();
        for (k, e) in boxes.iter().enumerate() {
            let cls = ext_class(&e.class)
                .ok_or_else(|| diag!("`{}`: no descriptor of the external class", e.class))?;
            let is_peak = |sel: &str| {
                cls.msgheap
                    .iter()
                    .any(|m| m.selector == sel && m.kind == super::ext::MsgHeapKind::Peak)
            };
            let peaks: Vec<_> = box_consts(cls, &e.creation, k, &calls)
                .into_iter()
                .filter(|(sel, _, _)| is_peak(sel))
                .collect();
            if peaks.is_empty() {
                continue;
            }
            let base = cls.instance_heap_at(&e.creation, max_sr)?;
            if cls.box_heap(&e.creation, &msg_calls(&peaks), max_sr)? > base {
                min += round16(base - u64::from(cls.heap_msg));
            }
        }
        Ok(min)
    }
}

/// Does a signal edge reach inlet `inlet` of box `node`? The rule the lowering passes the runtime its `s` / `k` inlet
/// kinds by, which a class's `else_magic_inlet_connection` reads.
fn signal_into(p: &super::Patch, node: NodeId, inlet: InletIdx) -> bool {
    p.edges.iter().any(|d| {
        d.dst_node == node
            && d.dst_inlet == inlet
            && p.node(d.src_node).is_some_and(crate::pdparse::sig_src_node)
    })
}

/// The slots `class_addbang` .. `class_addanything` fill, in the runtime's method-index order.
const SLOTS: [&str; 5] = ["bang", "float", "symbol", "list", "anything"];

/// The selector of the runtime's method index `m` ([`method_index`]).
fn method_selector(cls: &ExtClass, m: u32) -> Option<&str> {
    selector_in(&cls.methods, m)
}

/// [`method_selector`] in the method list `methods` (a class's, or a proxy class's).
fn selector_in(methods: &[String], m: u32) -> Option<&str> {
    match m as usize {
        i if i < SLOTS.len() => Some(SLOTS[i]),
        i => methods
            .iter()
            .filter(|s| !SLOTS.contains(&s.as_str()))
            .nth(i - SLOTS.len())
            .map(String::as_str),
    }
}

/// The runtime's index of a class method by selector: 0..=4 the slots, `5 + i` the `i`-th entry of the table.
fn method_index(cls: &ExtClass, sel: &str) -> Option<u32> {
    index_in(&cls.methods, sel)
}

/// [`method_index`] in the method list `methods` (a class's, or a proxy class's).
fn index_in(methods: &[String], sel: &str) -> Option<u32> {
    if !methods.iter().any(|m| m == sel) {
        return None;
    }
    if let Some(s) = SLOTS.iter().position(|s| *s == sel) {
        return Some(s as u32);
    }
    let i = methods
        .iter()
        .filter(|m| !SLOTS.contains(&m.as_str()))
        .position(|m| m == sel)?;
    Some(5 + i as u32)
}

/// The shift of a proxy method in a call's method: [`EXT_INLET_METHOD`] `+ ((m + 1) << EXT_PROXY_SHIFT) + k` calls
/// method `m` (numbered as [`method_index`] numbers a class's) of the proxy inlet `k` forwards to, with every float of the
/// call. Kept equal to `PDLANG_EXT_PROXY_SHIFT` in externals/extrt/extrt.c (docs/STATE-ABI.md); an inlet is below
/// `1 << EXT_PROXY_SHIFT`, the runtime's inlet table holding fewer ([`EXTRT_MAX_LETS`]).
pub(crate) const EXT_PROXY_SHIFT: u32 = 8;

/// The call of method `m` of the proxy of inlet `inlet` ([`EXT_PROXY_SHIFT`]).
pub(crate) fn proxy_method(inlet: InletIdx, m: u32) -> u32 {
    EXT_INLET_METHOD + ((m + 1) << EXT_PROXY_SHIFT) + inlet.index() as u32
}

/// Is `msg` a float or a list of floats (`list` or `float` and floats after it, or floats alone)?
fn is_float_msg(msg: &[QAtom]) -> bool {
    let rest = match msg {
        [QAtom::Sym(s), rest @ ..] if s == "list" || s == "float" => rest,
        _ => msg,
    };
    !rest.is_empty() && rest.iter().all(|a| matches!(a, QAtom::F(_)))
}

/// Pd's post for a message no method of the class `class` answers (`pd_defaultanything`, src/m_class.c:
/// `<class>: no method for '<selector>'`), as the queue's `error` print. The selector is the one that reaches
/// `pd_defaultanything`: `bang` for a bang or an empty list, `float` for a float or a list of floats, or the message's
/// own selector.
fn no_method_qpost(class: &str, msg: &[QAtom]) -> QStmt {
    let sel = match msg {
        [QAtom::Sym(s), rest @ ..] if s == "list" => {
            if rest.is_empty() {
                "bang"
            } else {
                "float"
            }
        }
        [QAtom::Sym(s), ..] => s.as_str(),
        [QAtom::Bang] | [] => "bang",
        _ => "float",
    };
    QStmt::Print {
        label: "error".to_string(),
        atoms: [
            format!("{}:", class),
            "no".to_string(),
            "method".to_string(),
            "for".to_string(),
            format!("'{}'", sel),
        ]
        .into_iter()
        .map(QAtom::Sym)
        .collect(),
    }
}

/// The method a message into a box of `cls` with the creation atoms `args` calls and its float arguments, by Pd's
/// default rules; `Ok(None)` when no method answers (Pd posts `no method for` and changes nothing:
/// [`no_method_qpost`]).
#[cfg(test)]
pub(crate) fn resolve_ext_msg(
    cls: &ExtClass,
    args: &[Arg],
    msg: &[QAtom],
) -> Result<Option<(u32, Vec<QV>)>, &'static str> {
    resolve_ext_atoms(cls, args, msg).map(|r| r.map(|(m, a, _)| (m, a)))
}

/// A method call a message resolves to: the method, its floats (0 at a symbol atom) and, when an atom is a symbol, the
/// constant name of each atom ([`QStmt::ExtCall::syms`]; empty for floats only).
pub(crate) type ResolvedCall = (u32, Vec<QV>, Vec<Option<String>>);

/// [`resolve_ext_msg`] with the constant symbols the class admits: a symbol atom at an atom the descriptor measured
/// a name at ([`ExtClass::symbol_atoms`] of the method's selector) is a name of the call.
pub(crate) fn resolve_ext_atoms(
    cls: &ExtClass,
    args: &[Arg],
    msg: &[QAtom],
) -> Result<Option<ResolvedCall>, &'static str> {
    let into = match &cls.stored {
        Some(_) => stored_default(&cls.methods, msg),
        None => msg.to_vec(),
    };
    resolve_in(
        &cls.methods,
        Some(cls.box_lets(args).inlets.len()),
        cls.stored.is_none()
            && cls.sends_the_list_it_got(args)
            && cls.list_sends(args, "list").is_none(),
        &into,
        &|m| method_selector(cls, m).map_or_else(Vec::new, |s| cls.symbol_atoms(s)),
        cls.echoes_selector(args).then_some(cls.heap_msg),
    )
}

/// The `listsends` rule a call of the method `method` with `l` floats into a box of `cls` with the creation atoms
/// `args` builds its arms from: the method's entry ([`ExtClass::list_sends`]), for a list of one or more floats, and for
/// the empty list only when the entry has an `@0` suffix (`@0=<o>:0`, `quantizer`'s, sends the empty list on) or is of
/// a rule that names its atoms, whose empty list sends nothing (`unmerge`, `delace`). `None`: the arms are the outlet
/// tokens'.
pub(crate) fn list_rule_of<'c>(
    cls: &'c ExtClass,
    args: &[Arg],
    method: u32,
    l: usize,
) -> Option<&'c ListRule> {
    let rule = cls.list_sends(args, method_selector(cls, method)?)?;
    (l > 0 || rule.empty.is_some() || rule.kind.names_atoms()).then_some(rule)
}

/// The (outlet, floats) of every message one call of `rule` with `l` floats sends into a box of `cls` with the
/// creation atoms `args`, each once, in the rule's order: the arms such a call needs on the outlets that are connected
/// (a `one:` rule's alternatives each an arm; a float into a `split` box whose count inlet is connected has an arm on
/// each of outlets 0 and 1, the count's sign known only at run time). Refused: a call whose lengths a message into
/// another inlet sets, when `connected(inlet)` says one reaches it (`groups`' group-size inlet and `split`'s count
/// inlet for a list of two or more floats, `widest`'s
/// inlet 1 on a box of two or more right-operand floats: [`PD_EXT_LIST_RUNTIME_REFUSAL`]), and the rule's own refusals
/// ([`ListRule::calls`]). A `widest` box of one right-operand float keeps its lengths with inlet 1 fed: a list of two
/// or more floats into that inlet is refused there ([`QSim::pd_ext_q`]), so only a float, which makes k 1 again,
/// reaches it.
pub(crate) fn list_arm_shapes(
    cls: &ExtClass,
    args: &[Arg],
    rule: &ListRule,
    l: usize,
    connected: &dyn Fn(InletIdx) -> bool,
) -> Result<Vec<(usize, usize)>, &'static str> {
    let mut shapes: Vec<(usize, usize)> = Vec::new();
    for (o, atoms) in list_arm_atoms(cls, args, rule, l, connected)? {
        if !shapes.contains(&(o, atoms.len())) {
            shapes.push((o, atoms.len()));
        }
    }
    Ok(shapes)
}

/// [`list_arm_shapes`]'s messages with the atoms of each ([`ListRule::calls`]), the same refusals: what the arms of a
/// call with names are made of, each name at the atom the rule puts it at ([`ListAtom::In`]).
fn list_arm_atoms(
    cls: &ExtClass,
    args: &[Arg],
    rule: &ListRule,
    l: usize,
    connected: &dyn Fn(InletIdx) -> bool,
) -> Result<Vec<(usize, Vec<ListAtom>)>, &'static str> {
    let runtime = match rule.kind {
        ListKind::Groups { inlet, .. } | ListKind::Split { inlet, .. } => l > 1 && connected(inlet),
        ListKind::Widest(_) => {
            connected(InletIdx::new(1)) && widest_len(cls, args, rule, 1).is_none_or(|k| k > 1)
        }
        _ => false,
    };
    if runtime {
        return Err(PD_EXT_LIST_RUNTIME_REFUSAL);
    }
    let calls = rule.calls(cls, args, l, &[])?;
    if let ListKind::Split { inlet, .. } = rule.kind {
        // the count's sign picks a float's outlet: with the count inlet fed, either outlet, as `one:`'s alternatives
        if l == 1 && connected(inlet) {
            return Ok((0..2).map(|o| (o, vec![ListAtom::In(0)])).collect());
        }
    }
    Ok(calls)
}

/// The arms on outlet `outlet` of a rule's message `atoms` out of a call whose atoms hold the names `syms`
/// ([`QStmt::ExtCall::syms`]): the message under `list` with each name at its atom; one atom also under `float` or
/// `symbol`, as a class may send either (`delace` a list of one atom, `unmerge` the atom).
fn named_list_arms(outlet: usize, atoms: &[ListAtom], syms: &[Option<String>]) -> Vec<ArmShape> {
    let mut names: Vec<Option<String>> = atoms
        .iter()
        .map(|a| match a {
            ListAtom::In(i) => syms.get(*i).cloned().flatten(),
            ListAtom::Made => None,
        })
        .collect();
    let plain = match names.as_slice() {
        [None] => Some("float"),
        [Some(_)] => Some("symbol"),
        _ => None,
    };
    if names.iter().all(Option::is_none) {
        // an arm of floats alone holds no names: it matches a message with none
        names.clear();
    }
    std::iter::once("list")
        .chain(plain)
        .map(|s| {
            let sel = Some(QExtSel::Const(s.to_string()));
            (outlet, atoms.len(), sel, names.clone())
        })
        .collect()
}

/// Does the message box `n` only hand names to C externals that read the tables they name (a `tables method` class's
/// first inlet), with no `;` part?
pub fn names_tables_to_read(p: &super::Patch, n: &crate::pdparse::Node) -> bool {
    let mut out = p.edges.iter().filter(|e| e.src_node == n.index).peekable();
    out.peek().is_some()
        && !n.body.iter().any(|t| t.ends_with(';'))
        && out.all(|e| {
            e.dst_inlet == InletIdx::new(0)
                && p.node(e.dst_node)
                    .and_then(|d| ext_class(&d.name))
                    .is_some_and(|c| !c.table_atoms.is_empty())
        })
}

/// The refusal of a message `msg` into the first inlet of a box of `cls` in `p` that calls the class's `tables method`
/// with table atoms ([`ExtClass::table_atoms`]), naming the atom: one only the running patch knows (a run-time float,
/// such as a `$` argument the queue does not fold, a run-time symbol, an atom of a list built at run time), whose name
/// reaches no C external; and a constant name of a table whose run-time writer is no single `tabwrite~` of that table
/// alone ([`message_table`](super::ext::message_table)): a lookup reads the saved points or that writer's cells. A
/// constant float at a table atom, or a table atom the message lacks, is Pd's empty symbol, which names no table.
/// `None` for every other message.
pub(crate) fn table_atoms_refusal(
    p: &super::Patch,
    cls: &ExtClass,
    msg: &[QAtom],
) -> Option<String> {
    let sel = cls
        .table_method
        .as_deref()
        .filter(|_| !cls.table_atoms.is_empty())?;
    let rest = match msg {
        [QAtom::Sym(s), rest @ ..] if s == sel => rest,
        [QAtom::F(_), ..] if sel == "list" => msg,
        _ => return None,
    };
    for &k in &cls.table_atoms {
        match rest.get(k) {
            Some(QAtom::Id(_)) | Some(QAtom::F(QV::L(_))) => {
                return Some(format!(
                    "`{}`: atom {} of the `{}` message names a table only the running patch knows, which is not \
                     built",
                    cls.name, k, sel
                ))
            }
            Some(QAtom::Sym(name)) => {
                if let super::ext::MessageTable::Refused(w, why) =
                    super::ext::message_table(p, name)
                {
                    let wn = p.node(w).map_or("?", |w| w.name.as_str());
                    return Some(format!(
                        "`{}`: atom {} of the `{}` message names the table `{}`, which `{}` (node {}) writes at run \
                         time: {}; a table a message names may have one writer, a `tabwrite~` of that table alone",
                        cls.name, k, sel, name, wn, w, why
                    ));
                }
            }
            _ => {}
        }
    }
    None
}

/// [`resolve_ext_msg`] against the method list `methods`. `obj_list` is the inlets of a patchable class, whose list
/// with no method for it goes to Pd's `obj_list`; `None` for a proxy class, where such a list is refused. With
/// `long_list`, a list of two or more floats into a `list` method is refused ([`PD_EXT_LONG_LIST_REFUSAL`]). A constant
/// symbol among the message's arguments is a name of the call where `sym_atoms` of the method it calls holds its atom
/// (0 the first argument) and every argument reaches the method; a word no method takes is `None`, Pd's
/// `no method for` post, with names after it too; any other symbol keeps [`PD_EXT_MSG_REFUSAL`]. A constant name into
/// the `symbol` or `anything` slot is [`slot_symbol_call`]'s, a bang or a list Pd's defaults hand the `anything` method
/// [`default_any_call`]'s.
fn resolve_in(
    methods: &[String],
    obj_list: Option<usize>,
    long_list: bool,
    msg: &[QAtom],
    sym_atoms: &dyn Fn(u32) -> Vec<usize>,
    echo: Option<u32>,
) -> Result<Option<ResolvedCall>, &'static str> {
    if let Some(call) = slot_symbol_call(methods, msg, sym_atoms, echo)? {
        return Ok(Some(call));
    }
    if echo.is_none() {
        if let Some(call) = symbol_list_call(methods, msg, sym_atoms) {
            return Ok(Some(call));
        }
        if let Some(call) = default_any_call(methods, msg, sym_atoms) {
            return Ok(Some(call));
        }
    }
    let first = usize::from(matches!(msg.first(), Some(QAtom::Sym(_))));
    let mut syms: Vec<Option<String>> = Vec::new();
    let mut floats: Vec<QAtom> = msg.to_vec();
    for (k, a) in floats.iter_mut().enumerate().skip(first) {
        if let QAtom::Sym(s) = a {
            syms.resize(k - first, None);
            syms.push(Some(std::mem::take(s)));
            *a = QAtom::F(QV::K(0.0));
        }
    }
    if syms.is_empty() {
        return Ok(resolve_floats(methods, obj_list, long_list, msg)?.map(|(m, fs)| (m, fs, syms)));
    }
    // Pd's own selectors with a name after them have other posts than a word's: a list led by a name is
    // `no method for 'symbol'`, `float a` and `pointer a` are `Bad arguments for message`
    let word = matches!(msg.first(), Some(QAtom::Sym(s)) if s != "pointer" && !SLOTS.contains(&s.as_str()));
    // a message with a symbol argument that does not reach a method as it is keeps the symbol refusal
    let (m, fs) = match resolve_floats(methods, obj_list, long_list, &floats) {
        Ok(Some(call)) => call,
        // no method of the class takes the word: Pd's post, whatever the atoms
        Ok(None) if word => return Ok(None),
        _ => return Err(PD_EXT_MSG_REFUSAL),
    };
    let admitted = sym_atoms(m);
    if fs.len() != msg.len() - first
        || syms
            .iter()
            .enumerate()
            .any(|(k, s)| s.is_some() && !admitted.contains(&k))
    {
        return Err(PD_EXT_MSG_REFUSAL);
    }
    syms.resize(fs.len(), None);
    Ok(Some((m, fs, syms)))
}

/// The call of the `symbol` (2) or `anything` (4) slot by a message holding a constant name where `sym_atoms` of that
/// slot admits one, with the atoms the runtime's `call_index` reads (`S_SYMBOL`, `S_ANY`): `symbol <name>` calls the
/// `symbol` method with the name as atom 0 (`symbol` of no atom with the empty symbol); a message whose selector is
/// no method of a class with an `anything` method calls that method with the selector as atom 0 and the floats after
/// it (a name only at an admitted atom), as Pd's `pd_typedmess` does. `None` for every other message, which keeps the
/// float-only rules: a `symbol` of a run-time name, and a run-time symbol anywhere ([`QAtom::Id`]), stay
/// [`PD_EXT_MSG_REFUSAL`] there. With `echo` (the `heap_msg` of a class that sends a name it was given as its
/// selector, [`ExtClass::echoes_selector`]) the name at atom 0 must be [`echo_name_admitted`], else the call is
/// [`PD_EXT_OUTLET_MADE_REFUSAL`].
fn slot_symbol_call(
    methods: &[String],
    msg: &[QAtom],
    sym_atoms: &dyn Fn(u32) -> Vec<usize>,
    echo: Option<u32>,
) -> Result<Option<ResolvedCall>, &'static str> {
    let [QAtom::Sym(sel), rest @ ..] = msg else {
        return Ok(None);
    };
    let has = |s: &str| methods.iter().any(|m| m == s);
    // a name the class may send on as its selector: only a plain one ([`echo_name_admitted`])
    let plain = |name: &str| {
        if echo.is_some_and(|heap| !echo_name_admitted(name, heap)) {
            Err(PD_EXT_OUTLET_MADE_REFUSAL)
        } else {
            Ok(())
        }
    };
    if sel == "symbol" {
        // `symbol` of no atom is the empty symbol (Pd's `pd_typedmess` calls the slot with `&s_`)
        let name = match rest {
            [QAtom::Sym(name)] => name.as_str(),
            [] => "",
            _ => return Ok(None),
        };
        if !(has("symbol") && sym_atoms(2).contains(&0)) {
            return Ok(None);
        }
        plain(name)?;
        return Ok(Some((2, vec![QV::K(0.0)], vec![Some(name.to_string())])));
    }
    if SLOTS.contains(&sel.as_str()) || index_in(methods, sel).is_some() || !has("anything") {
        return Ok(None);
    }
    let admitted = sym_atoms(4);
    if !admitted.contains(&0) {
        return Ok(None);
    }
    let mut args = vec![QV::K(0.0)];
    let mut syms = vec![Some(sel.clone())];
    for (k, a) in rest.iter().enumerate() {
        match a {
            QAtom::F(v) => {
                args.push(v.clone());
                syms.push(None);
            }
            QAtom::Sym(s) if admitted.contains(&(k + 1)) => {
                args.push(QV::K(0.0));
                syms.push(Some(s.clone()));
            }
            _ => return Ok(None),
        }
    }
    plain(sel)?;
    Ok(Some((4, args, syms)))
}

/// The call Pd's `pd_defaultsymbol` (`src/m_class.c`) makes of `symbol <name>` into a class with a `list` method and no
/// `symbol` one: the list of that name (`symbol` of no atom that of the empty symbol), where `sym_atoms` admits a name
/// at the list's atom 0. `None` for every other message.
fn symbol_list_call(
    methods: &[String],
    msg: &[QAtom],
    sym_atoms: &dyn Fn(u32) -> Vec<usize>,
) -> Option<ResolvedCall> {
    let has = |s: &str| methods.iter().any(|m| m == s);
    let name = match msg {
        [QAtom::Sym(s)] if s == "symbol" => "",
        [QAtom::Sym(s), QAtom::Sym(name)] if s == "symbol" => name.as_str(),
        _ => return None,
    };
    let calls = has("list") && !has("symbol") && sym_atoms(3).contains(&0);
    calls.then(|| (3, vec![QV::K(0.0)], vec![Some(name.to_string())]))
}

/// The call Pd's defaults make of a bang, a float, a symbol or a list into a class with an `anything` method and no
/// `list` one (`pd_defaultbang`, `pd_defaultfloat`, `pd_defaultsymbol`, `pd_defaultlist`, `src/m_class.c` 303-308 and
/// 338-415), where `sym_atoms` admits a name as that slot's selector: with no method of its own a bang calls it under
/// `bang`, a float under `float`, `symbol <name>` under `symbol` (of no atom the empty symbol); a list of one name
/// calls the `symbol` method where there is one, one of one float the `float` method; any other list calls it under
/// `list`, its names each at an admitted atom. `None` for every other message, a list of no atom of a class with a
/// `bang` method and one of one float of a class with a `float` one among them.
fn default_any_call(
    methods: &[String],
    msg: &[QAtom],
    sym_atoms: &dyn Fn(u32) -> Vec<usize>,
) -> Option<ResolvedCall> {
    let has = |s: &str| methods.iter().any(|m| m == s);
    if !has("anything") || has("list") {
        return None;
    }
    let admitted = sym_atoms(4);
    if !admitted.contains(&0) {
        return None;
    }
    let empty = [QAtom::Sym(String::new())];
    let (sel, atoms) = match msg {
        [QAtom::Bang] => ("bang", &[][..]),
        [QAtom::Sym(s)] if s == "bang" => ("bang", &[][..]),
        [QAtom::Sym(s), rest @ ..] if s == "list" => ("list", rest),
        [QAtom::F(_)] => ("float", msg),
        [QAtom::Sym(s), QAtom::F(_)] if s == "float" => ("float", &msg[1..]),
        [QAtom::Sym(s)] if s == "symbol" && !has("symbol") => ("symbol", &empty[..]),
        [QAtom::Sym(s), QAtom::Sym(_)] if s == "symbol" && !has("symbol") => ("symbol", &msg[1..]),
        [QAtom::F(_), _, ..] => ("list", msg),
        _ => return None,
    };
    match atoms {
        [] if has("bang") => return None,
        [QAtom::F(_)] if has("float") => return None,
        [QAtom::Sym(name)] if has("symbol") => {
            return sym_atoms(2)
                .contains(&0)
                .then(|| (2, vec![QV::K(0.0)], vec![Some(name.clone())]));
        }
        _ => {}
    }
    let mut args = vec![QV::K(0.0)];
    let mut syms = vec![Some(sel.to_string())];
    for (k, a) in atoms.iter().enumerate() {
        match a {
            QAtom::F(v) => {
                args.push(v.clone());
                syms.push(None);
            }
            QAtom::Sym(s) if admitted.contains(&(k + 1)) => {
                args.push(QV::K(0.0));
                syms.push(Some(s.clone()));
            }
            _ => return None,
        }
    }
    Some((4, args, syms))
}

/// Whether a constant `name` may be given to a box of a class that sends a name it was given as its selector
/// (docs/DESIGN-externals.md 2.13, "Names refused at build time"), the class's `heap_msg` `heap`: the empty symbol
/// (the class's bang), or a name its first byte an ASCII letter or `_`, the others letters, digits, `_`, `-` or `.`,
/// that is none of Pd's selectors the queue would take as an ordinary one (`bang`, `float`, `symbol`, `list`,
/// `pointer`) nor, in any case, a word `strtod` reads whole (`inf`, `infinity`, `nan`), and whose copy (its bytes and
/// a NUL, in the heap's 16-byte units) fits the class's `heap_msg`. Any other name the class's output is made from:
/// `symbol2any` splits it at a space or makes a float of it.
fn echo_name_admitted(name: &str, heap: u32) -> bool {
    let b = name.as_bytes();
    if b.is_empty() {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
        && !matches!(name, "bang" | "float" | "symbol" | "list" | "pointer")
        && !matches!(lower.as_str(), "inf" | "infinity" | "nan")
        && (b.len() as u64 + 1).div_ceil(16) * 16 <= u64::from(heap)
}

/// [`resolve_in`] of a message whose arguments are floats.
fn resolve_floats(
    methods: &[String],
    obj_list: Option<usize>,
    long_list: bool,
    msg: &[QAtom],
) -> Result<Option<(u32, Vec<QV>)>, &'static str> {
    let has = |s: &str| methods.iter().any(|m| m == s);
    let bang = || -> Result<Option<(u32, Vec<QV>)>, &'static str> {
        if has("bang") {
            Ok(Some((0, Vec::new())))
        } else if has("list") {
            Ok(Some((3, Vec::new())))
        } else if has("anything") {
            Err(PD_EXT_MSG_REFUSAL)
        } else {
            Ok(None)
        }
    };
    let float = |x: QV| -> Result<Option<(u32, Vec<QV>)>, &'static str> {
        if has("float") {
            Ok(Some((1, vec![x])))
        } else if has("list") {
            Ok(Some((3, vec![x])))
        } else if has("anything") {
            Err(PD_EXT_MSG_REFUSAL)
        } else {
            Ok(None)
        }
    };
    let list = |fs: Vec<QV>| -> Result<Option<(u32, Vec<QV>)>, &'static str> {
        if has("list") {
            // The outlet sends a list as long as this one, and the descriptor states the one-atom case only.
            if fs.len() > 1 && long_list {
                return Err(PD_EXT_LONG_LIST_REFUSAL);
            }
            return Ok(Some((3, fs)));
        }
        if fs.is_empty() && has("bang") {
            return Ok(Some((0, Vec::new())));
        }
        if fs.len() == 1 && has("float") {
            return Ok(Some((1, fs)));
        }
        if has("anything") || obj_list.is_none_or(|n| n > 1) {
            return Err(PD_EXT_MSG_REFUSAL);
        }
        // `obj_list`: the first atom goes to the float method, the rest to inlets a one-inlet class does not have.
        match fs.into_iter().next() {
            Some(x) => float(x),
            None => bang(),
        }
    };
    let floats = |a: &[QAtom]| -> Result<Vec<QV>, &'static str> {
        a.iter()
            .map(|x| match x {
                QAtom::F(v) => Ok(v.clone()),
                _ => Err(PD_EXT_MSG_REFUSAL),
            })
            .collect()
    };
    match msg {
        [QAtom::Bang] => bang(),
        [QAtom::Sym(sel), rest @ ..] => {
            let fs = floats(rest)?;
            match sel.as_str() {
                "list" => list(fs),
                "bang" if fs.is_empty() => bang(),
                "float" if fs.len() == 1 => float(fs[0].clone()),
                s => match index_in(methods, s) {
                    Some(m) if !SLOTS.contains(&s) => Ok(Some((m, fs))),
                    // a selector of no method of a class with no `anything` method: `pd_defaultanything` posts
                    // `no method for` and changes nothing
                    None if !SLOTS.contains(&s) && !has("anything") => Ok(None),
                    _ => Err(PD_EXT_MSG_REFUSAL),
                },
            }
        }
        [QAtom::F(x)] => float(x.clone()),
        _ => list(floats(msg)?),
    }
}

impl<'a> QSim<'a> {
    /// A message into inlet `inlet` of the C external box `node`: a [`QStmt::ExtCall`] whose arms are the downstream of
    /// each connected outlet.
    pub(super) fn pd_ext_q(
        &mut self,
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let cls = ext_class(&n.name)
            .ok_or_else(|| cerr::<Diag>(n, "a class without a descriptor (internal)"))?;
        cls.check_creation(&n.args)
            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        cls.check_shape(&n.args)
            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        cls.heap_ctor_bytes(&n.args)
            .map_err(|e| super::coded_as(cerr(n, e.text()), &e))?;
        if let Some(why) = cls.symbol_args_refusal(&n.args) {
            return Err(cerr(n, &why));
        }
        // A `tables` class renames its table by a message (`set`, `table`, and `channel` for another `<k>-<name>`),
        // which would need a run-time lookup of a table the module did not register.
        if let Some(QAtom::Sym(s)) = msg.first().filter(|_| inlet == InletIdx::new(0)) {
            if cls.renames_table(s) {
                return Err(cerr(n, &super::ext::table_message_refusal(&n.name, s)));
            }
            if let Some(why) = cls.undefined_arg_refusal(&n.name, s) {
                return Err(cerr(n, &why));
            }
        }
        let ins = cls.box_lets(&n.args).inlets;
        // A control inlet past the first of a `tables` class sets what its reader looks up (cyclone's `index~` takes
        // its channel there, and a channel of a multi-channel table is another table), which only a run-time lookup
        // could follow.
        if inlet > InletIdx::new(0)
            && cls.tables
            && matches!(ins.get(inlet.index()), Some(Let::Control(_)))
        {
            return Err(cerr(
                n,
                &super::ext::table_inlet_refusal(&n.name, inlet.index()),
            ));
        }
        if inlet == InletIdx::new(0) {
            if let Some(why) = table_atoms_refusal(self.p, cls, msg) {
                return Err(cerr(n, &why));
            }
        }
        // A class with no inlet takes only the load-time call, which `ext_boxes` left as the one message into it: Pd
        // sends its methods to the object, and the runtime calls them by index.
        if inlet >= InletIdx::new(ins.len()) && !(inlet == InletIdx::new(0) && ins.is_empty()) {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "a message into inlet {} of `{}`, past the {} inlet(s) of the C external",
                    inlet,
                    n.name,
                    ins.len()
                ),
            )
            .code(Code::BadConnection));
        }
        // A proxy inlet forwards every message to its proxy, whose class answers it by Pd's rules as the box's class
        // answers a message into its first inlet; a class whose outlet sends a list as long as the one it got keeps a
        // list the proxy stores for its next one (`op`'s right operand), so a long list is refused there too: with the
        // run-time text when the class's `list` entry is `widest`, whose length that list sets. A class with no `list`
        // method (`pack2 5`) sends one atom from such an outlet whatever its proxy gets.
        if let Some(px) = cls.proxy(inlet, &n.args) {
            if BUSY.with(|b| b.borrow().contains(&node)) {
                return Err(cerr(n, PD_EXT_REENTER_REFUSAL));
            }
            let long = cls.stored.is_none() && cls.sends_the_list_it_got(&n.args);
            let widest = inlet == InletIdx::new(1)
                && cls
                    .list_sends(&n.args, "list")
                    .is_some_and(|r| matches!(r.kind, ListKind::Widest(_)));
            // the slots a class of a `stored` line admits names in are its proxies' too: each keeps what its inlet gets
            let names = |m: u32| match (&cls.stored, selector_in(&px.methods, m)) {
                (Some(_), Some(s)) => cls.symbol_atoms(s),
                _ => Vec::new(),
            };
            let into = match &cls.stored {
                Some(_) => stored_default(&px.methods, msg),
                None => msg.to_vec(),
            };
            let (m, args, syms) = match resolve_in(&px.methods, None, long, &into, &names, None)
                .map_err(|why| match why {
                    PD_EXT_LONG_LIST_REFUSAL if widest => PD_EXT_LIST_RUNTIME_REFUSAL,
                    _ => why,
                })
                .map_err(|why| cerr::<Diag>(n, why))?
            {
                Some(m) => m,
                None => return self.push(out, no_method_qpost(&px.class, msg)),
            };
            if args.len() > EXT_CALL_MAX_FLOATS {
                return Err(cerr(n, PD_EXT_LIST_REFUSAL));
            }
            let inst = *self.ext_inst.get(&node).ok_or_else(|| {
                cerr::<Diag>(n, "an external box the plan does not hold (internal)")
            })?;
            let kept = self.kept_by(node, n, cls, inlet, msg)?;
            let call = ExtCallMsg {
                method: None,
                natoms: args.len(),
                syms: &syms,
                kept: kept.as_ref().map(|k| (inlet.index(), k)),
            };
            let arms = self.ext_arms(node, n, cls, None, depth, Some(call))?;
            return self.push(
                out,
                QStmt::ExtCall {
                    inst,
                    method: proxy_method(inlet, m),
                    args,
                    syms,
                    arms,
                },
            );
        }
        // A unit's methods hang on its main signal inlet (`avg~`'s `bang`, `bob~`'s `clear`); a float into a
        // `CLASS_MAINSIGNALIN` inlet is the unit's constant signal, which the lowering routes around the box, so only the
        // messages that are calls reach it.
        let sig_main = cls.is_unit() && ins.first() == Some(&Let::Signal);
        // An inlet that forwards one selector (`inlet_new(.., &s_float, gensym("ft1"))`) calls that method with the float.
        let forward = forwarded_selector(cls, inlet, &n.args);
        // A `floatinlet_new` inlet takes the float into the object: a write through the runtime, no method and no outlet.
        let write = writes_float(cls, inlet, &n.args);
        if forward.is_none()
            && !write
            && (inlet != InletIdx::new(0)
                || !(ins
                    .get(inlet.index())
                    .is_none_or(|l| *l == Let::Control(None))
                    || sig_main))
        {
            return Err(cerr(n, PD_EXT_INLET_REFUSAL));
        }
        // A float (or a list of floats) that still reaches a main signal inlet made by `CLASS_MAINSIGNALIN` sets the
        // inlet's scalar in Pd (and a list spreads over the inlets, `obj_list`); the lowering made a `sig~` of the floats
        // only where every message into the inlet is one, so this one comes beside a signal connection or from a message
        // box that also calls a method. A main inlet declared by a `signal` method has no scalar: the float goes on to
        // the list method or to the `no method for 'float'` post (`pd_defaultfloat`), and so it does into a mixed class.
        // A main inlet whose scalar is the constructor's (`0=ctor`) takes every message as a call (`is_call_edge`): the
        // runtime's dispatch is Pd's, a float setting the `CLASS_MAINSIGNALIN` field it fills the inlet from and a list
        // reaching the list method or `obj_list`.
        let has = |m: &str| cls.methods.iter().any(|x| x == m);
        if inlet == InletIdx::new(0)
            && sig_main
            && !cls.ctor_scalar(InletIdx::new(0), &n.args)
            && !cls.is_mixed()
            && !has("float")
            && !has("signal")
            && is_float_msg(msg)
        {
            return Err(cerr::<Diag>(n, PD_EXT_UNIT_FLOAT_REFUSAL).code(Code::ExternalMethod));
        }
        if BUSY.with(|b| b.borrow().contains(&node)) {
            return Err(cerr(n, PD_EXT_REENTER_REFUSAL));
        }
        let resolved = match forward {
            _ if write => written_float(msg)
                .map(|x| (EXT_INLET_METHOD + inlet.index() as u32, vec![x], Vec::new())),
            // A bang: `inlet_bang` of a float-forwarding inlet is `inlet_wrong` (Pd posts `inlet: expected 'float' but got
            // 'bang'` and changes nothing; pdlang does not post). A host receiver may send one, so it cannot be refused.
            Some(_) if matches!(msg, [QAtom::Bang]) => None,
            Some(sel) => {
                let x = forwarded_float(msg).ok_or_else(|| cerr::<Diag>(n, PD_EXT_MSG_REFUSAL))?;
                let m = method_index(cls, sel).ok_or_else(|| {
                    cerr::<Diag>(n, "a forwarding inlet whose method the class lacks")
                })?;
                Some((m, vec![x], Vec::new()))
            }
            None => {
                match resolve_ext_atoms(cls, &n.args, msg).map_err(|why| cerr::<Diag>(n, why))? {
                    Some(m) => Some(m),
                    // No method answers: Pd's `pd_defaultanything` posts `<class>: no method for '<selector>'` and changes
                    // nothing.
                    None => return self.push(out, no_method_qpost(&cls.name, msg)),
                }
            }
        };
        let (method, args, syms) = match resolved {
            Some(m) => m,
            None => return Ok(()),
        };
        self.intern_call_names(cls, &n.args, &syms);
        if args.len() > EXT_CALL_MAX_FLOATS {
            return Err(cerr(n, PD_EXT_LIST_REFUSAL));
        }
        // A method that makes Pd's output multichannel for a longer message (`ffdelay~`'s `time 10 20`) or a larger
        // first atom (`white~`'s `ch 2`): a constant is compared, a run-time value is refused.
        if let Some(sel) = method_selector(cls, method).filter(|_| !write) {
            // A method that turns on a heap leak of the class (`envgen~`'s `suspoint`), whatever its value.
            if let Some(why) = cls.leak_msg_refusal(sel) {
                return Err(cerr::<Diag>(n, &why).id("LEAK_REFUSAL"));
            }
            let p = self.p;
            let atoms: Vec<AtomValue> = args
                .iter()
                .map(|a| match a {
                    QV::K(x) => Some(*x),
                    QV::L(_) => None,
                })
                .collect();
            if let Some(why) = cls.multiout_msg_refusal(sel, &atoms, &n.args, &|k| {
                signal_into(p, node, InletIdx::new(k))
            }) {
                return Err(cerr(n, &why));
            }
        }
        let inst = *self
            .ext_inst
            .get(&node)
            .ok_or_else(|| cerr::<Diag>(n, "an external box the plan does not hold (internal)"))?;
        let arms = if write {
            Vec::new()
        } else {
            // a class that also sends its message on whole: the rule counts floats, so it gives neither a name's arm
            // nor the `list` of one atom that a box after it tells from the atom
            let echoed = cls.echowhole && (args.len() < 2 || syms.iter().any(Option::is_some));
            let list = list_rule_of(cls, &n.args, method, args.len())
                .filter(|_| !echoed)
                .map(|r| (r, args.len()));
            let kept = self.kept_by(node, n, cls, inlet, msg)?;
            let call = ExtCallMsg {
                method: Some(method),
                natoms: args.len(),
                syms: &syms,
                kept: kept.as_ref().map(|k| (inlet.index(), k)),
            };
            self.ext_arms(node, n, cls, list, depth, Some(call))?
        };
        self.push(
            out,
            QStmt::ExtCall {
                inst,
                method,
                args,
                syms,
                arms,
            },
        )
    }

    /// What the message `msg` into inlet `inlet` of the box `node` makes a class of a `stored` line keep
    /// ([`kept_message`]), when a connected outlet sends it. It must be one of the messages the arms of the box are
    /// built from ([`Self::kept_messages`]): any other is [`PD_EXT_STORED_REFUSAL`], so no message is kept that a later
    /// call could not send. `None` for a class without the line and for a message it does not keep.
    fn kept_by(
        &mut self,
        node: NodeId,
        n: &Node,
        cls: &ExtClass,
        inlet: InletIdx,
        msg: &[QAtom],
    ) -> Result<Option<EchoPart>, Diag> {
        let Some(st) = &cls.stored else {
            return Ok(None);
        };
        let i = inlet.index();
        let sent = (0..cls.box_outlets(&n.args).len()).any(|o| {
            let wires = self.out.get(&(node, OutletIdx::new(o)));
            st.sends(o, i) && wires.is_some_and(|d| !d.is_empty())
        });
        if !sent {
            return Ok(None);
        }
        let refuse = || cerr::<Diag>(n, PD_EXT_STORED_REFUSAL);
        let Some(kept) = kept_at(cls, st, &n.args, inlet, msg).map_err(|()| refuse())? else {
            return Ok(None);
        };
        if self
            .kept_messages()
            .get(&(node, i))
            .is_none_or(|set| !set.contains(&kept))
        {
            return Err(refuse());
        }
        Ok(Some(kept))
    }

    /// The messages each inlet of every box of a `stored` line can keep (docs/DESIGN-externals.md 2.13): the graph's
    /// messages, listed by running each box on each message it can get and delivering what it sends
    /// ([`Self::walk_kept`]). What that generates is dropped and the sim put back, so the plan is as if it had not
    /// run. Made once per graph.
    fn kept_messages(&mut self) -> Rc<KeptSets> {
        let known = KEPT.with(|k| {
            k.borrow()
                .as_ref()
                .filter(|(w, _)| Rc::ptr_eq(w, &self.wires_in))
                .map(|(_, s)| s.clone())
        });
        if let Some(s) = known {
            return s;
        }
        let memo = self.memo.take();
        let targets = std::mem::replace(&mut self.targets, vec![QTarget::default()]);
        let save = self.arm_save();
        let busy = BUSY.with(|b| b.take());
        SENT.with(|s| s.replace(Some(Vec::new())));
        let sets = Rc::new(self.walk_kept());
        SENT.with(|s| s.replace(None));
        BUSY.with(|b| b.replace(busy));
        self.arm_restore(save);
        self.targets = targets;
        self.memo = memo;
        KEPT.with(|k| k.replace(Some((self.wires_in.clone(), sets.clone()))));
        sets
    }

    /// The walk of [`Self::kept_messages`], on a sim its caller puts back: from the messages boxes send unasked
    /// ([`Self::unasked_messages`]), each message goes to every inlet its outlet is wired to, a box runs on each
    /// message of a new shape (its floats run-time values) and what it sends goes on, a delay's when it is scheduled.
    /// A box of a `stored` line does not run: it keeps the message, which its outlets of that inlet send. A box that
    /// refuses a message sends what it had sent before: the generation refuses it too, or never sends it.
    fn walk_kept(&mut self) -> KeptSets {
        self.tkey.clear();
        self.todo.clear();
        self.active.clear();
        self.allow_loops = false;
        self.init_gen = true;
        let delays: HashMap<u32, NodeId> = self.delay_of.iter().map(|(n, d)| (*d, *n)).collect();
        let mut sets = KeptSets::new();
        let mut todo: VecDeque<Sent> = self.unasked_messages(&mut sets).into();
        let mut seen: HashSet<(NodeId, InletIdx, Vec<QShape>)> = HashSet::new();
        while let Some((src, outlet, msg)) = todo.pop_front() {
            let shape: Vec<QShape> = msg
                .iter()
                .map(|a| match a {
                    QAtom::Bang => QShape::B,
                    QAtom::Sym(s) => QShape::S(s.clone()),
                    QAtom::F(_) => QShape::F,
                    QAtom::Id(_) => QShape::I,
                })
                .collect();
            for (d, i) in self.out.get(&(src, outlet)).cloned().unwrap_or_default() {
                if seen.len() >= KEPT_WALK_MAX {
                    return sets;
                }
                let Ok(n) = self.node(d) else { continue };
                if !seen.insert((d, i, shape.clone())) {
                    continue;
                }
                let msg = shape_atoms(&shape);
                if let Some((cls, st)) = stored_class(n) {
                    let Ok(Some(k)) = kept_at(cls, st, &n.args, i, &msg) else {
                        continue;
                    };
                    let m = shape_message(&k.0, k.1.len(), &k.1, 0);
                    if i == InletIdx::new(0) {
                        // the call's own message, out of the outlets of an `echoparts` line beside this one
                        for o in &cls.echoparts {
                            todo.push_back((d, OutletIdx::new(*o), m.clone()));
                        }
                    }
                    let set = sets.entry((d, i.index())).or_default();
                    if !set.contains(&k) {
                        for o in
                            (0..cls.box_outlets(&n.args).len()).filter(|o| st.sends(*o, i.index()))
                        {
                            todo.push_back((d, OutletIdx::new(o), m.clone()));
                        }
                        set.push(k);
                    }
                    continue;
                }
                self.nloc = shape.len() as u32;
                self.nstmt = 0;
                let first = self.targets.len();
                // what it refuses is refused, by its own name, where the generation sends it
                let _ = self.send(d, i, &msg, &mut Vec::new(), 0);
                todo.extend(take_walked());
                for t in &self.targets[first..] {
                    if let Some(node) = t.delay.and_then(|k| delays.get(&k)) {
                        todo.push_back((*node, OutletIdx::new(0), shape_atoms(&t.shape)));
                    }
                }
            }
        }
        sets
    }

    /// The messages the boxes of the graph send with no message into them, for [`Self::walk_kept`]: a loadbang's bang;
    /// a receive's from the host (a bang and the float lists of `--max-host-atoms`); a float and a bang out of a
    /// signal object's message outlets and out of a box with nothing wired into it; what the clocks and the `perform`
    /// of a C external send; and the float 0 a fresh inlet of a `zero` box holds, which is put in `sets` too.
    fn unasked_messages(&mut self, sets: &mut KeptSets) -> Vec<Sent> {
        let mut v: Vec<Sent> = Vec::new();
        let receives: HashSet<NodeId> = self.bus.values().flatten().copied().collect();
        let mut wired: Vec<(NodeId, OutletIdx)> = self
            .out
            .iter()
            .filter(|(_, d)| !d.is_empty())
            .map(|(k, _)| *k)
            .collect();
        wired.sort_unstable();
        let floats = |k: usize| vec![QAtom::F(QV::L(0)); k];
        let mut ran: Vec<NodeId> = Vec::new();
        for (src, outlet) in wired {
            let Ok(n) = self.node(src) else { continue };
            if let Some((_, st)) = stored_class(n) {
                if let Some(i) = st.inlet_of(outlet.index()).filter(|_| st.zero) {
                    let zero = ("float".to_string(), vec![None]);
                    let set = sets.entry((src, i)).or_default();
                    if !set.contains(&zero) {
                        set.push(zero);
                    }
                    v.push((src, outlet, floats(1)));
                }
                if let Some(i) = st.inlet_of(outlet.index()).filter(|_| st.args) {
                    let made = created_message(&n.args);
                    v.push((
                        src,
                        outlet,
                        shape_message(&made.0, made.1.len(), &made.1, 0),
                    ));
                    sets.entry((src, i)).or_default().push(made);
                }
            } else if is_pd_ext_box(n) {
                let cls = ext_class(&n.name)
                    .filter(|c| c.clocks > 0 || c.sends_from_perform())
                    .filter(|_| !ran.contains(&src));
                if let Some(cls) = cls {
                    ran.push(src);
                    let _ = self.ext_arms(src, n, cls, None, 0, None);
                    v.extend(take_walked());
                }
            } else if n.name == "loadbang" {
                v.push((src, outlet, vec![QAtom::Bang]));
            } else if receives.contains(&src) {
                v.push((src, outlet, vec![QAtom::Bang]));
                let most = super::host_opts().max_atoms as usize;
                v.extend((1..=most).map(|k| (src, outlet, floats(k))));
            } else if n.name.ends_with('~')
                || (n.kind == NodeKind::Object && !self.wires_in.contains_key(&src))
            {
                v.push((src, outlet, vec![QAtom::Bang]));
                v.push((src, outlet, floats(1)));
            }
        }
        v
    }

    /// Put in the plan's symbol table the creation symbols of the C external box `n`, a box with a given-selector arm
    /// ([`QExtSel::Given`]): with the constant names of the calls into it ([`Self::intern_call_names`]) they are every
    /// name the box can be given (a run-time symbol into it is [`PD_EXT_MSG_REFUSAL`]), so the module's search finds
    /// each echo. A patch with no such arm interns nothing here, and its table is unchanged.
    fn intern_box_names(&mut self, n: &Node) {
        for a in &n.args {
            if let Arg::Sym(s) = a {
                self.syms.intern(s);
            }
        }
    }

    /// The constant names `syms` of a call into a box of `cls` with the creation atoms `args`, put in the plan's symbol
    /// table when one of the box's outlets sends the name it was given as its selector ([`Self::intern_box_names`]).
    fn intern_call_names(&mut self, cls: &ExtClass, args: &[Arg], syms: &[Option<String>]) {
        if cls.echoes_selector(args) {
            for s in syms.iter().flatten() {
                self.syms.intern(s);
            }
        }
    }

    /// The arms of a call of the external box `node`: the downstream of each connected outlet, with the sent floats bound
    /// to the arm's consecutive locals (one for a `float` outlet, N for a `list<N>` one, none for a `bang` one) and sent
    /// on as one message. A call of a method of a `listsends` entry (`list`: the rule and the call's float count,
    /// [`list_rule_of`]) has instead an arm per (outlet, length) the rule gives on each connected outlet
    /// ([`list_arm_shapes`]), whatever the outlet's token, and none on an outlet the call does not send from; such an
    /// arm of no float sends the empty list on. Such a call with names has the arms of the rule's messages with each
    /// name at its atom ([`named_list_arms`]), for a rule that names its atoms ([`ListKind::names_atoms`]). On a method
    /// call (not a clock's callback nor a `perform`) a connected outlet with an `outshapes` entry (`call`: the method
    /// call; the box's entry: its `letshapes` row's or the class's, [`ExtClass::box_lets`]) has an arm per shape,
    /// whatever its token ([`shape_message`]); a shape the class makes a symbol of is refused ([`PD_EXT_OUTLET_MADE_REFUSAL`]). A shape
    /// of a constant selector with names (`s` atoms, the names the box was given, and `c<name>` constants) has an arm
    /// per assignment of the box's names to its `s` atoms ([`shape_name_arms`]): its creation symbols and the
    /// constant names of this call ([`ExtCallMsg::syms`]), the only names the class can send on in it; each arm
    /// sends its names as constants ([`QExtArm::syms`]), and an outlet past [`EXT_ECHO_ARMS_MAX`] such arms is
    /// [`PD_EXT_ECHO_REFUSAL`]. The given selector of no atom (`(s):-`) has an arm that sends its id on as a run-time
    /// selector ([`QExtSel::Given`]) and puts the box's names in the plan's symbol table
    /// ([`Self::intern_box_names`]); a given selector with atoms is [`PD_EXT_OUTLET_REFUSAL`]. A connected outlet of
    /// the `echoparts` line has an arm per part of the call's message ([`echo_parts`]; which of them the class sends
    /// depends on its state, and an arm it never sends to never runs), or for a `whole` line the message's one or two
    /// forms ([`echo_whole`]; beside a `listsends` entry for every call but a list of two or more floats, whose arms
    /// are the entry's), [`PD_EXT_ECHO_REFUSAL`] past its bounds; a
    /// float call, whose one part is that float, keeps the outlet token's arm. A connected outlet of the `stored` line
    /// ([`Stored`]) has the arms of the messages its inlet can keep ([`Self::kept_messages`], [`stored_shapes`]), or on
    /// a method call of a class that sends them from its clock the arm of the call's own message; of a `stored bang`
    /// line ([`Stored::on_bang`]) a bang has the arms of every inlet the outlet sends from, any other message into the
    /// first inlet the arm of itself, one into another inlet none.
    fn ext_arms(
        &mut self,
        node: NodeId,
        n: &Node,
        cls: &ExtClass,
        list: Option<(&ListRule, usize)>,
        depth: usize,
        call: Option<ExtCallMsg>,
    ) -> Result<Vec<QExtArm>, Diag> {
        let shaped = call.is_some();
        // the call's message, for the `echoparts` outlets; method 1 is the `float` slot
        let words = call
            .filter(|c| !cls.echoparts.is_empty() && c.method != Some(1))
            .and_then(|c| c.words(cls));
        let wired =
            |q: &Self, outlet: OutletIdx| q.out.get(&(node, outlet)).is_some_and(|d| !d.is_empty());
        let mut shapes: Vec<ArmShape> = Vec::new();
        if let Some((rule, l)) = list {
            let p = self.p;
            let connected = |i: InletIdx| {
                p.edges
                    .iter()
                    .any(|e| e.dst_node == node && e.dst_inlet == i)
            };
            let syms = call.map_or(&[][..], |c| c.syms);
            if syms.iter().any(Option::is_some) {
                // a rule that makes the atoms it sends says nothing of a name
                if !rule.kind.names_atoms() {
                    return Err(cerr(n, PD_EXT_MSG_REFUSAL));
                }
                for (outlet, atoms) in list_arm_atoms(cls, &n.args, rule, l, &connected)
                    .map_err(|why| cerr::<Diag>(n, why))?
                {
                    if !wired(self, OutletIdx::new(outlet)) {
                        continue;
                    }
                    if atoms.len() > LIST_OUTLET_MAX {
                        return Err(cerr(n, PD_EXT_LIST_ARM_REFUSAL));
                    }
                    shapes.extend(named_list_arms(outlet, &atoms, syms));
                }
            } else {
                for (outlet, nfloats) in list_arm_shapes(cls, &n.args, rule, l, &connected)
                    .map_err(|why| cerr::<Diag>(n, why))?
                {
                    if !wired(self, OutletIdx::new(outlet)) {
                        continue;
                    }
                    if nfloats > LIST_OUTLET_MAX {
                        return Err(cerr(n, PD_EXT_LIST_ARM_REFUSAL));
                    }
                    shapes.push((outlet, nfloats, None, Vec::new()));
                }
            }
        }
        // the names this call's arms may send on: the box's creation symbols, then the call's own, each once
        let mut names: Vec<String> = Vec::new();
        let creation = n.args.iter().filter_map(|a| match a {
            Arg::Sym(s) => Some(s),
            _ => None,
        });
        for s in creation.chain(call.map_or(&[][..], |c| c.syms).iter().flatten()) {
            if !names.contains(s) {
                names.push(s.clone());
            }
        }
        for (outlet, kind) in cls.box_outlets(&n.args).iter().enumerate() {
            // a unit's signal outlet carries its `perform` output, never a message of the call
            if list.is_some() || *kind == Let::Signal || !wired(self, OutletIdx::new(outlet)) {
                continue;
            }
            if let Some((st, from)) = cls
                .stored
                .as_ref()
                .and_then(|s| s.inlet_of(outlet).map(|i| (s, i)))
            {
                let msgs = match call {
                    // a bang sends the last message kept, whichever of the outlet's inlets got it
                    Some(c) if st.on_bang && c.method == Some(0) => {
                        let sets = self.kept_messages();
                        let mut msgs: Vec<EchoPart> = Vec::new();
                        for ((_, i), set) in sets.range((node, 0)..=(node, usize::MAX)) {
                            for m in set.iter().filter(|_| st.sends(outlet, *i)) {
                                if !msgs.contains(m) {
                                    msgs.push(m.clone());
                                }
                            }
                        }
                        msgs
                    }
                    // any other message into the first inlet is sent itself, one into another sends nothing
                    Some(c) if st.on_bang => c
                        .kept
                        .filter(|(i, _)| *i == 0)
                        .map(|(_, k)| k.clone())
                        .into_iter()
                        .collect(),
                    // the class sends the call's own message now, or keeps it for its clock
                    Some(c) if st.clock => c
                        .kept
                        .filter(|(i, _)| *i == from)
                        .map(|(_, k)| k.clone())
                        .into_iter()
                        .collect(),
                    _ => self
                        .kept_messages()
                        .get(&(node, from))
                        .cloned()
                        .unwrap_or_default(),
                };
                shapes.extend(
                    stored_shapes(outlet, msgs)
                        .ok_or_else(|| cerr::<Diag>(n, PD_EXT_ECHO_REFUSAL))?,
                );
                continue;
            }
            let kept_only = |c: ExtCallMsg| c.method.is_none_or(|m| m == 0);
            if cls.stored.as_ref().is_some_and(|s| s.on_bang) && call.is_some_and(kept_only) {
                // a `stored bang` line's bang and its messages into another inlet send from the line's outlets or
                // nothing
                continue;
            }
            if let Some((_, os)) = cls
                .box_lets(&n.args)
                .outshapes
                .iter()
                .find(|(o, _)| *o == outlet)
                .filter(|_| shaped)
            {
                let mut named = false;
                let first = shapes.len();
                for s in os {
                    if s.makes_symbol() {
                        return Err(cerr(n, PD_EXT_OUTLET_MADE_REFUSAL));
                    }
                    if let (None, OutSel::Const(c)) = (s.floats(), &s.sel) {
                        // a shape of names: an arm per assignment of the box's names, each sent on as a constant
                        named = true;
                        let left = (EXT_ECHO_ARMS_MAX + first).saturating_sub(shapes.len());
                        for syms in shape_name_arms(s, &names, left)
                            .ok_or_else(|| cerr::<Diag>(n, PD_EXT_ECHO_REFUSAL))?
                        {
                            shapes.push((outlet, s.len(), Some(QExtSel::Const(c.clone())), syms));
                        }
                        continue;
                    }
                    let nfloats = s
                        .floats()
                        .ok_or_else(|| cerr::<Diag>(n, PD_EXT_OUTLET_REFUSAL))?;
                    let sel = match &s.sel {
                        // the given selector alone, an `anything` of no atom: one with atoms after it is not built
                        OutSel::Given if nfloats == 0 => {
                            self.intern_box_names(n);
                            QExtSel::Given
                        }
                        OutSel::Const(c) => QExtSel::Const(c.clone()),
                        _ => return Err(cerr(n, PD_EXT_OUTLET_REFUSAL)),
                    };
                    shapes.push((outlet, nfloats, Some(sel), Vec::new()));
                }
                if named && shapes.len() - first > EXT_ECHO_ARMS_MAX {
                    return Err(cerr(n, PD_EXT_ECHO_REFUSAL));
                }
                continue;
            }
            if let Some(words) = words.as_ref().filter(|_| cls.echoparts.contains(&outlet)) {
                let msgs = if cls.echowhole {
                    echo_whole(words)
                } else {
                    echo_parts(words)
                };
                for (sel, atoms) in msgs.ok_or_else(|| cerr::<Diag>(n, PD_EXT_ECHO_REFUSAL))? {
                    let nfloats = atoms.len();
                    // an arm of floats alone holds no names: it matches a message with none
                    let syms = if atoms.iter().any(Option::is_some) {
                        atoms
                    } else {
                        Vec::new()
                    };
                    shapes.push((outlet, nfloats, Some(QExtSel::Const(sel)), syms));
                }
                continue;
            }
            // A `float` outlet sends one float, a `list<N>` outlet a list of N floats (the descriptor's length, 1 to
            // `LIST_OUTLET_MAX`; `list1` is `scale`'s): the arm binds one local per float and sends them all on as one message.
            // A `bang` outlet sends no atom (`outlet_bang`): its arm binds none and sends a bang on.
            let nfloats = if *kind == Let::Control(Some("float".to_string())) {
                1
            } else if *kind == Let::Control(Some("bang".to_string())) {
                0
            } else {
                kind.list_len()
                    .ok_or_else(|| cerr::<Diag>(n, PD_EXT_OUTLET_REFUSAL))?
            };
            shapes.push((outlet, nfloats, None, Vec::new()));
        }
        let mut arms = Vec::new();
        for (outlet, nfloats, sel, syms) in shapes {
            // `param` is a definition to every pass that renumbers locals: a bang arm still takes one (never read), so
            // its number is not the first local its body defines.
            let param = self.nloc;
            self.nloc += nfloats.max(1) as u32;
            // a rule's message of no float is `outlet_list` of no atom (an `@0=<o>:0` entry): the empty list
            let msg: Vec<QAtom> = if let Some(QExtSel::Const(s)) = &sel {
                shape_message(s, nfloats, &syms, param)
            } else if sel.is_some() {
                // the given selector, its id bound to `param`: a run-time selector of no atom (`anything foo`)
                vec![QAtom::Id(QV::L(param))]
            } else if nfloats == 0 && list.is_some() {
                vec![QAtom::Sym("list".to_string())]
            } else if nfloats == 0 {
                vec![QAtom::Bang]
            } else {
                (0..nfloats as u32)
                    .map(|i| QAtom::F(QV::L(param + i)))
                    .collect()
            };
            let mut body = Vec::new();
            BUSY.with(|b| b.borrow_mut().push(node));
            // A loop header outside the arm cannot be jumped to from the external's callback: the arm starts with no
            // active key, so a recursion through the external unrolls into the size refusal instead.
            let active = std::mem::take(&mut self.active);
            let r = self.emit(node, OutletIdx::new(outlet), &msg, &mut body, depth + 1);
            self.active = active;
            BUSY.with(|b| b.borrow_mut().pop());
            r?;
            arms.push(QExtArm {
                outlet: OutletIdx::new(outlet),
                nfloats: nfloats as u32,
                param,
                sel,
                syms,
                body,
            });
        }
        Ok(arms)
    }

    /// One target per clock of each C external box of the patch ([`QueuePlan::ext_clocks`]): its body is the call
    /// [`EXT_CLOCK_METHOD`] `+ clock` of the instance, whose arms are what the clock's callback sends out. Each clock
    /// also gets a state cell for its pending node. A box with no connected outlet still gets its clock (the callback
    /// runs, nothing is sent). Run once the numbering of the boxes is known.
    pub(super) fn ext_clock_targets(&mut self) -> Result<(), Diag> {
        let p = self.p;
        let mut clocks = Vec::new();
        let mut boxes: Vec<&Node> = p
            .nodes
            .iter()
            .filter(|n| is_pd_ext_box(n) && p.compat.rules().class_model() == ClassModel::Pd)
            .collect();
        boxes.sort_by_key(|n| n.index);
        for n in boxes {
            let cls = ext_class(&n.name)
                .ok_or_else(|| cerr::<Diag>(n, "a class without a descriptor (internal)"))?;
            let inst = *self.ext_inst.get(&n.index).ok_or_else(|| {
                cerr::<Diag>(n, "an external box the plan does not hold (internal)")
            })?;
            for clock in 0..cls.clocks {
                if self.targets_full() {
                    return Err(cerr::<Diag>(n, QUEUE_TARGETS_REFUSAL).id("QUEUE_TARGETS_REFUSAL"));
                }
                self.nloc = 0;
                let mut body = Vec::new();
                let arms = self.ext_arms(n.index, n, cls, None, 0, None)?;
                self.push(
                    &mut body,
                    QStmt::ExtCall {
                        inst,
                        method: EXT_CLOCK_METHOD + clock,
                        args: Vec::new(),
                        syms: Vec::new(),
                        arms,
                    },
                )?;
                let target = self.targets.len() as u32;
                self.targets.push(QTarget {
                    shape: Vec::new(),
                    npay: 0,
                    nlocals: self.nloc,
                    body,
                    ..QTarget::default()
                });
                let cell = CellId::new(self.cells.len() as u32);
                self.cells.push(0.0);
                clocks.push(QExtClock {
                    inst,
                    clock,
                    cell,
                    target,
                });
            }
            // A class that sends from `perform` out of a connected outlet: one more target, the instance's perform
            // target, whose call runs the unit's `perform` with the outlet hook (docs/DESIGN-externals.md 2.7), its arms
            // what `perform` sends; `emit_perform` calls it in place of the plain `perform`.
            if sends_from_perform_wired(p, n, cls) {
                if let Some(e) = perform_send_refusal(p, &self.out, n, cls) {
                    return Err(e);
                }
                if self.targets_full() {
                    return Err(cerr::<Diag>(n, QUEUE_TARGETS_REFUSAL).id("QUEUE_TARGETS_REFUSAL"));
                }
                self.nloc = 0;
                let mut body = Vec::new();
                let arms = self.ext_arms(n.index, n, cls, None, 0, None)?;
                self.push(
                    &mut body,
                    QStmt::ExtCall {
                        inst,
                        method: EXT_CLOCK_METHOD + ExtClass::PERFORM_CLOCK,
                        args: Vec::new(),
                        syms: Vec::new(),
                        arms,
                    },
                )?;
                let target = self.targets.len() as u32;
                self.targets.push(QTarget {
                    shape: Vec::new(),
                    npay: 0,
                    nlocals: self.nloc,
                    body,
                    ..QTarget::default()
                });
                let cell = CellId::new(self.cells.len() as u32);
                self.cells.push(0.0);
                clocks.push(QExtClock {
                    inst,
                    clock: ExtClass::PERFORM_CLOCK,
                    cell,
                    target,
                });
            }
        }
        self.ext_clock_plan = clocks;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// ELSE's `lb` / `loadbanger`, which the desugaring lowers to vanilla boxes (`desugar::extload`).
// ---------------------------------------------------------------------------------------------

/// What an `lb` / `loadbanger` box is (ELSE `Source/Control/loadbanger.c`, `Source/Extra/Aliases/lb.c` the same
/// code, pd-else ea4610c): its bang outlets, and its `-init` / `-fin` flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ElseLb {
    /// The outlets, 1 to 64.
    pub outs: usize,
    /// `-init`: it bangs on `LB_INIT` only.
    pub init: bool,
    /// `-fin` (without `-init`): its `LB_LOAD` bang waits for the clock's time 0.
    pub fin: bool,
}

/// Is `n` a box of ELSE's `lb` or `loadbanger` (a descriptor of the library `else` under that name)?
pub(crate) fn is_else_lb(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "lb" | "loadbanger")
        && ext_class(&n.name).is_some_and(|c| c.library_name() == "else")
}

/// The form of an `lb` / `loadbanger` box from its creation arguments, as `loadbanger_new` reads them: at most two
/// arguments; the flags `-init` / `-fin` only before the count; one float, the count, truncated as C's `int` (a
/// float past its range is `INT_MIN`, as x86's conversion gives) and clipped to 1..64. Any other argument list makes
/// it post "[loadbanger]: improper args" and create no box: the refusal's text.
pub(crate) fn else_lb_form(n: &Node) -> Result<ElseLb, Diag> {
    let improper = || {
        diag!(
            "the creation arguments of ELSE's `{}` are not one it takes (at most two: the flags `-init` / `-fin`, \
             then the outlet count): its constructor posts \"[loadbanger]: improper args\" and creates no box \
             (loadbanger.c `loadbanger_new`), which is not modelled",
            n.name
        )
    };
    if n.args.len() > 2 {
        return Err(improper());
    }
    let (mut outs, mut init, mut fin, mut counted) = (1i64, false, false, false);
    for a in &n.args {
        match a {
            Arg::Num(f) if !counted => {
                outs = if *f > -2147483649.0 && *f < 2147483648.0 {
                    f.trunc() as i64
                } else {
                    i32::MIN as i64
                };
                counted = true;
            }
            Arg::Sym(s) if !counted && s == "-init" => init = true,
            Arg::Sym(s) if !counted && s == "-fin" => fin = true,
            _ => return Err(improper()),
        }
    }
    Ok(ElseLb {
        outs: outs.clamp(1, 64) as usize,
        init,
        fin: fin && !init,
    })
}

/// The canvas of node index `i` and each canvas above it, innermost first, up to the root (0).
fn canvas_chain(p: &super::Patch, i: NodeId) -> Vec<usize> {
    let mut c = i.canvas();
    let mut out = vec![c];
    while let Some(pc) = p.pd_canvases.get(&c) {
        if c == 0 || out.len() > p.pd_canvases.len() + 1 {
            break;
        }
        c = pc.parent;
        out.push(c);
    }
    out
}

/// The abstraction instance whose file holds node `i`: its canvas id, `None` for the root file (the patch's own file
/// and its `[pd]` sub-patches).
fn instance_of(p: &super::Patch, i: NodeId) -> Option<usize> {
    canvas_chain(p, i)
        .into_iter()
        .find(|c| p.pd_canvases.get(c).is_some_and(|pc| pc.abstraction))
}

/// Does a message into inlet `inlet` of the vanilla box `n` only store a value, sending nothing on? Each class's
/// non-first inlets here are Pd's own store inlets (src/ at f009fd8d): `f` / `float` and `i` / `int` a
/// `floatinlet_new` (x_connective.c:84, :34); the two-operand arithmetic, comparison and bitwise boxes a
/// `floatinlet_new` of the right operand (x_arithmetic.c:49 `+ - * / pow max min`, :207 `== != > < >= <=`, :333
/// `& && | || << >> % mod div`); `list split` a `floatinlet_new` of the split point (x_list.c:632); `list append` /
/// `list prepend` (`list` with no first symbol is `list append`, x_list.c:827) an `inlet_new` into the box's own
/// stored list (x_list.c:206, :284). A class an external defines under the name is none: its descriptor does not say
/// what its other inlets do.
fn inlet_only_stores(n: &Node, inlet: InletIdx) -> bool {
    if inlet == InletIdx::new(0) || n.kind != NodeKind::Object || ext_class(&n.name).is_some() {
        return false;
    }
    match n.name.as_str() {
        "f" | "float" | "i" | "int" | "+" | "-" | "*" | "/" | "pow" | "max" | "min" | "=="
        | "!=" | ">" | "<" | ">=" | "<=" | "&" | "&&" | "|" | "||" | "<<" | ">>" | "%" | "mod"
        | "div" => inlet == InletIdx::new(1),
        "list" => {
            inlet == InletIdx::new(1)
                && match n.args.first() {
                    None | Some(Arg::Num(_)) => true,
                    Some(Arg::Sym(s)) => matches!(s.as_str(), "append" | "prepend" | "split"),
                }
        }
        _ => false,
    }
}

/// Why an `lb -init` box `g` inside an abstraction cannot be lowered, `None` when it can (or is in the root file).
///
/// Pd sends `LB_INIT` to an abstraction's boxes when it has read the abstraction's file (`canvas_initbang`,
/// src/g_canvas.c:1188-1201, from `binbuf_evalfile`, src/m_binbuf.c:1500 at f009fd8d), while the parent is still
/// being read: the connections from the abstraction's outlets and the parent's later boxes do not exist yet. Within
/// the instance's own canvases everything does. So the bang is lowered where everything it reaches is inside the
/// instance: following the connections from the box, every box reached lies in the instance's canvases, and every
/// `[s NAME]` reached sends to receivers (boxes naming `NAME`) inside it only, which then go on. The walk stops at an
/// inlet of a box inside the instance that only stores ([`inlet_only_stores`]: the value waits there for a later
/// message, as Pd keeps it). Anything else (an outlet into the parent, a send to a receiver outside, a send without
/// a name, a box outside fed on any inlet) may find Pd's object or connection missing at that time and is refused.
pub(crate) fn else_lb_init_escape(p: &super::Patch, g: NodeId) -> Option<String> {
    let inst = instance_of(p, g)?;
    let inside = |i: NodeId| canvas_chain(p, i).contains(&inst);
    let what = |n: &Node| format!("`{}` (node {})", n.name, n.index);
    let mut seen: std::collections::HashSet<NodeId> = std::collections::HashSet::from([g]);
    let mut todo = vec![g];
    let why = |reach: String| {
        Some(format!(
            "an `-init` box inside an abstraction bangs when Pd has read the abstraction's file, before the parent's \
             later boxes and its connections exist (`canvas_initbang`, src/g_canvas.c:1188-1201 at f009fd8d); its \
             bang reaches {}, which may not exist then: not modelled",
            reach
        ))
    };
    while let Some(u) = todo.pop() {
        let Some(un) = p.node(u) else {
            continue;
        };
        let mut next: Vec<(NodeId, InletIdx)> = p
            .edges
            .iter()
            .filter(|e| e.src_node == u)
            .map(|e| (e.dst_node, e.dst_inlet))
            .collect();
        if super::is_send_obj(un) {
            let Some(Arg::Sym(name)) = un.args.first() else {
                return why(format!(
                    "{}, a send whose name is set at run time",
                    what(un)
                ));
            };
            for w in p.nodes.iter().filter(|w| {
                w.index != u
                    && !super::is_send_obj(w)
                    && w.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
            }) {
                if !inside(w.index) {
                    return why(format!(
                        "{} through the send `{}`, outside the abstraction",
                        what(w),
                        name
                    ));
                }
                next.push((w.index, InletIdx::new(0)));
            }
        }
        for (v, inlet) in next {
            let Some(vn) = p.node(v) else {
                continue;
            };
            if !inside(v) && !super::is_send_obj(vn) {
                return why(format!("{}, outside the abstraction", what(vn)));
            }
            if inlet_only_stores(vn, inlet) {
                continue;
            }
            if seen.insert(v) {
                todo.push(v);
            }
        }
    }
    None
}

/// Why the `lb` / `loadbanger` box `n` of `p` is not lowered ([`else_lb_form`], [`else_lb_init_escape`]); `None`
/// when the desugaring lowers it.
pub(crate) fn else_lb_refusal(p: &super::Patch, n: &Node) -> Option<String> {
    match else_lb_form(n) {
        Err(e) => Some(e.into_text()),
        Ok(f) if f.init => else_lb_init_escape(p, n.index),
        Ok(_) => None,
    }
}

// ---------------------------------------------------------------------------------------------
// ELSE's `initmess`, `sr~` and `nyquist~`, which the desugaring also lowers to vanilla boxes (`desugar::extload`).
// ---------------------------------------------------------------------------------------------

/// What an `sr~` / `nyquist~` box is (ELSE `Source/Audio/sr~.c`, `Source/Audio/nyquist~.c`, pd-else ea4610c): the
/// class and the unit its creation flags choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElseSr {
    /// `nyquist~`: half the sample rate.
    pub nyquist: bool,
    /// `-khz` or `-ms`: the rate times 0.001.
    pub khz: bool,
    /// `-ms` or `-sec`: the reciprocal of that.
    pub period: bool,
}

/// Is `n` a box of ELSE's `sr~` or `nyquist~` (`Some(true)` for `nyquist~`)? These have no descriptor (their C calls
/// `value_get`, which pdlang's externals runtime lacks): `else/sr~` always, the bare name with an ELSE descriptor
/// loaded (`pdtree::elseargs::else_init_class`).
pub(crate) fn else_sr_class(n: &Node) -> Option<bool> {
    if n.kind != NodeKind::Object {
        return None;
    }
    match pdlang_front::pdtree::elseargs::else_init_class(&n.name) {
        Some("sr~") => Some(false),
        Some("nyquist~") => Some(true),
        _ => None,
    }
}

/// Is `n` a box of ELSE's `initmess` (its descriptor of the library `else`; `else/initmess` is renamed to it first)?
pub(crate) fn is_else_initmess(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "initmess"
        && ext_class(&n.name).is_some_and(|c| c.library_name() == "else")
}

/// The form of an `sr~` / `nyquist~` box from its creation arguments, as `sr_new` / `nyquist_new` read them: symbols
/// only (`sr~` at most two); `-khz`, `-ms` and `-sec` set the unit, in order, each overriding the one before only in
/// the bits it sets (`-khz` then `-sec` is `-ms`). Any other symbol names a `[value]` the class writes on each output,
/// which is refused here; a float, or a third argument to `sr~`, makes it post "improper args" and create no box.
pub(crate) fn else_sr_form(n: &Node) -> Result<ElseSr, Diag> {
    let nyquist = else_sr_class(n) == Some(true);
    let cls = if nyquist { "nyquist~" } else { "sr~" };
    let improper = || {
        diag!(
            "the creation arguments of ELSE's `{}` are not ones it takes (the symbols `-khz`, `-ms`, `-sec` or a \
             `[value]` name{}): its constructor posts \"[{}]: improper args\" and creates no box, which is not \
             modelled",
            cls,
            if nyquist { "" } else { ", at most two" },
            cls
        )
    };
    if !nyquist && n.args.len() > 2 {
        return Err(improper());
    }
    let (mut khz, mut period) = (false, false);
    for a in &n.args {
        match a {
            Arg::Sym(s) if s == "-khz" => khz = true,
            Arg::Sym(s) if s == "-ms" => (khz, period) = (true, true),
            Arg::Sym(s) if s == "-sec" => period = true,
            Arg::Sym(s) => {
                return Err(diag!(
                    "the symbol argument `{}` of ELSE's `{}` names a `[value]` the box writes on each output \
                     (`value_setfloat`), which is not lowered",
                    s, cls
                ))
            }
            Arg::Num(_) => return Err(improper()),
        }
    }
    Ok(ElseSr {
        nyquist,
        khz,
        period,
    })
}

/// Does every connection into the box `g` come from a box that sends only bangs (`pdtree::elseargs::
/// bang_only_source`, the outlet of `metro`, `del` / `delay` or `bang` / `b`, or a message box `[bang(`)? `None` when
/// it does, else the text naming the first other source.
fn bang_only_inputs(p: &super::Patch, g: NodeId, cls: &str, methods: &str) -> Option<Diag> {
    for e in p.edges.iter().filter(|e| e.dst_node == g) {
        let Some(s) = p.node(e.src_node) else {
            continue;
        };
        let args: Vec<String> = s
            .args
            .iter()
            .map(|a| match a {
                Arg::Sym(t) => t.clone(),
                Arg::Num(x) => format!("{}", x),
            })
            .collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let bang = match s.kind {
            NodeKind::Object
                if matches!(s.name.as_str(), "metro" | "del" | "delay" | "bang" | "b") =>
            {
                e.src_outlet == OutletIdx::new(0)
            }
            NodeKind::Object => {
                pdlang_front::pdtree::elseargs::bang_only_source(&s.name, &args, e.src_outlet)
            }
            _ => s.name == "msg" && s.body == ["bang"],
        };
        if !bang {
            return Some(diag!(
                "a message into ELSE's `{}` from `{}` (node {}), which may send something other than a bang: its \
                 other methods ({}) and Pd's \"no method\" post for any other message are not modelled",
                cls, s.name, s.index, methods
            ));
        }
    }
    None
}

/// Is any canvas holding node `g` (its own and every owner) reblocked with a sampling factor other than 1 (a
/// `block~` / `switch~` third argument)? Its `[block~ N 1 F]` then gives the box another sample rate at DSP time.
fn resampled_canvas(p: &super::Patch, g: NodeId) -> Option<&Node> {
    let chain = canvas_chain(p, g);
    p.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "block~" | "switch~")
            && chain.contains(&n.index.canvas())
            && n.args
                .get(2)
                .is_some_and(|a| !matches!(a, Arg::Num(f) if *f == 1.0))
    })
}

/// Why the `sr~` / `nyquist~` box `n` of `p` is not lowered, `None` when the desugaring lowers it: its creation
/// arguments ([`else_sr_form`]), a message into it that may not be a bang, a canvas resampled at DSP time (where the
/// box's `dsp` method outputs the canvas's own rate again, `sr_dsp` / `nyquist_tick`), and an output inside an
/// abstraction that leaves its instance ([`else_lb_init_escape`]: the box bangs on `LB_INIT`, as `lb -init` does).
pub(crate) fn else_sr_refusal(p: &super::Patch, n: &Node) -> Option<String> {
    if let Err(e) = else_sr_form(n) {
        return Some(e.into_text());
    }
    let cls = if else_sr_class(n) == Some(true) {
        "nyquist~"
    } else {
        "sr~"
    };
    if let Some(why) = bang_only_inputs(p, n.index, cls, "`hz`, `khz`, `ms`, `sec`, `click`") {
        return Some(why.into_text());
    }
    if let Some(b) = resampled_canvas(p, n.index) {
        return Some(format!(
            "ELSE's `{}` in a canvas whose `{}` (node {}) resamples it: its `dsp` method outputs the canvas's own \
             sample rate again when DSP starts, which is not modelled",
            cls, b.name, b.index
        ));
    }
    else_lb_init_escape(p, n.index)
}

/// An atom of an `initmess` box's creation arguments, as its constructor stored it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InitAtom {
    F(f64),
    S(String),
}

/// One message `initmess_send` sends: out of the box's outlet (`to` `None`) or to the receiver `to`, the selector
/// `sel` and its atoms.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InitMsg {
    pub to: Option<String>,
    pub sel: String,
    pub atoms: Vec<InitAtom>,
}

/// The messages an `initmess` box sends each time it outputs (`initmess_send`, `Source/Control/initmess.c:18-133` at
/// pd-else ea4610c), from its creation arguments: none without arguments; else a first symbol is the selector (`list`
/// without one), and the atoms are split at each symbol starting with `,` (the next message out of the outlet) or
/// `;` (from then on, messages to the receiver named next), as a message box splits them. A part that starts with a
/// float is a `list`; a lone `list` selector is a bang. `bound` says whether a receiver name has a receiver when the
/// box outputs: the C sends to it only then. An object box's escaped `\,` / `\;` are the symbols `,` / `;`. `cls`
/// is the class a refusal names: `initmess`, or `message`, whose `message_send` is the same function.
pub(crate) fn initmess_msgs(
    cls: &str,
    args: &[InitAtom],
    bound: &dyn Fn(&str) -> bool,
) -> Result<Vec<InitMsg>, Diag> {
    let mut out = Vec::new();
    let Some(first) = args.first() else {
        return Ok(out);
    };
    let (s, av): (String, &[InitAtom]) = match first {
        InitAtom::S(t) => (t.clone(), &args[1..]),
        InitAtom::F(_) => ("list".to_string(), args),
    };
    let msg = |to: Option<&str>, sel: &str, atoms: &[InitAtom]| InitMsg {
        to: to.map(str::to_string),
        sel: sel.to_string(),
        atoms: atoms.to_vec(),
    };
    let starts = |a: &InitAtom, c: char| matches!(a, InitAtom::S(t) if t.starts_with(c));
    let is_sep = |a: &InitAtom| matches!(a, InitAtom::S(t) if t == "," || t == ";");
    let sym_of = |a: &InitAtom| match a {
        InitAtom::F(_) => "float".to_string(),
        InitAtom::S(t) => t.clone(),
    };
    if av.is_empty() {
        if s != ";" && s != "," {
            out.push(msg(None, &s, &[]));
        }
        return Ok(out);
    }
    let ac = av.len();
    let (mut send_flag, mut last_send, mut last_comma) = (false, false, false);
    let mut send_sym: Option<String> = None;
    // a message to `to`, as `typedmess` gets it: a part starting with a float is a list
    let send = |out: &mut Vec<InitMsg>, to: &str, part: &[InitAtom]| match part.first() {
        Some(InitAtom::F(_)) => out.push(msg(Some(to), "list", part)),
        Some(InitAtom::S(t)) => out.push(msg(Some(to), t, &part[1..])),
        None => {}
    };
    let mut i = 0;
    while i < ac {
        if last_send {
            send_flag = true;
        }
        let mut send_this = last_send;
        let split_this = last_comma;
        if send_this && split_this {
            send_this = false;
        }
        let mut j = i;
        while j < ac {
            if starts(&av[j], ';') {
                (last_comma, last_send) = (false, true);
                break;
            } else if starts(&av[j], ',') {
                (last_send, last_comma) = (false, true);
                break;
            }
            j += 1;
        }
        let n = j - i;
        if i == 0 {
            if n == 0 {
                if s == "list" {
                    out.push(msg(None, "bang", &[]));
                } else if s != ";" && s != "," {
                    out.push(msg(None, &s, &[]));
                }
            } else if s == ";" {
                let to = sym_of(&av[0]);
                if bound(&to) && n > 1 {
                    send(&mut out, &to, &av[1..n]);
                }
                send_sym = Some(to);
                last_send = true;
            } else if s == "," {
                match &av[0] {
                    InitAtom::F(_) => out.push(msg(None, "list", &av[..n])),
                    InitAtom::S(t) => out.push(msg(None, t, &av[1..n])),
                }
            } else {
                out.push(msg(None, &s, &av[..n]));
            }
        } else if send_flag {
            if send_this {
                let to = sym_of(&av[i]);
                if bound(&to) && n > 1 {
                    send(&mut out, &to, &av[i + 1..i + n]);
                }
                send_sym = Some(to);
            } else if split_this {
                let to = send_sym.clone().unwrap_or_default();
                if bound(&to) && !(is_sep(&av[i]) && n == 0) {
                    if n == 0 {
                        return Err(empty_part(cls));
                    }
                    send(&mut out, &to, &av[i..i + n]);
                }
            }
        } else {
            match &av[i] {
                InitAtom::S(_) if is_sep(&av[i]) && n == 0 => {}
                InitAtom::S(t) => {
                    if n == 0 {
                        return Err(empty_part(cls));
                    }
                    out.push(msg(None, t, &av[i + 1..i + n]));
                }
                InitAtom::F(_) => out.push(msg(None, "list", &av[i..i + n])),
            }
        }
        i = j + 1;
    }
    Ok(out)
}

/// A part of no atoms whose separator symbol is not exactly `,` or `;` (`,a`): the C reads one atom before the
/// part.
fn empty_part(cls: &str) -> Diag {
    diag!(
        "a part of ELSE's `{}` arguments that is a separator symbol longer than `,` / `;` followed by another \
         separator: its C sends a message of -1 atoms, which is not modelled",
        cls
    )
}

/// An `initmess` box's creation arguments as [`InitAtom`]s: an escaped `\,` / `\;` is the symbol `,` / `;`, any
/// other symbol its text. A symbol holding a `$` (not one of the instance's arguments) is refused: the message box
/// the desugaring writes would read it as a message-time argument.
pub(crate) fn initmess_atoms(n: &Node) -> Result<Vec<InitAtom>, Diag> {
    stored_atoms(n, "initmess")
}

/// [`initmess_atoms`] for a box of the class `cls`, whose name a refusal gives.
fn stored_atoms(n: &Node, cls: &str) -> Result<Vec<InitAtom>, Diag> {
    n.args
        .iter()
        .map(|a| match a {
            Arg::Num(f) if f.is_finite() => Ok(InitAtom::F(*f)),
            Arg::Num(_) => Err(diag!(
                "a creation argument of ELSE's `{}` that is not a finite float is not lowered",
                cls
            )),
            Arg::Sym(s) if s == "\\," => Ok(InitAtom::S(",".to_string())),
            Arg::Sym(s) if s == "\\;" => Ok(InitAtom::S(";".to_string())),
            Arg::Sym(s) if s.contains('$') || s.contains('\\') => Err(diag!(
                "the creation argument `{}` of ELSE's `{}` holds a `$` or `\\` that is not one of the \
                 abstraction's arguments: not lowered",
                s, cls
            )),
            Arg::Sym(s) => Ok(InitAtom::S(s.clone())),
        })
        .collect()
}

/// Does a receive box of `p` (`[r NAME]` / `[receive NAME]`) hold `name`?
pub(crate) fn has_receiver(p: &super::Patch, name: &str) -> bool {
    p.nodes
        .iter()
        .any(|n| super::is_recv_obj(n) && matches!(n.args.first(), Some(Arg::Sym(s)) if s == name))
}

/// The messages of the `initmess` box `n` of `p` ([`initmess_msgs`]), or why it is not lowered: its arguments
/// ([`initmess_atoms`]), a message into it that may not be a bang, and a `;` part to a name no receive box holds
/// (another object may hold it, or none, where the C sends nothing and a message box posts an error).
pub(crate) fn else_initmess_plan(p: &super::Patch, n: &Node) -> Result<Vec<InitMsg>, Diag> {
    let atoms = initmess_atoms(n)?;
    if let Some(why) = bang_only_inputs(p, n.index, "initmess", "`click`") {
        return Err(why);
    }
    bound_msgs(p, "initmess", &atoms)
}

/// The messages of the class `cls`'s stored atoms `atoms` ([`initmess_msgs`]), refused for a `;` part to a name no
/// receive box of `p` holds.
fn bound_msgs(p: &super::Patch, cls: &str, atoms: &[InitAtom]) -> Result<Vec<InitMsg>, Diag> {
    let unbound = std::cell::RefCell::new(None::<String>);
    let msgs = initmess_msgs(cls, atoms, &|name: &str| {
        let ok = has_receiver(p, name);
        if !ok && unbound.borrow().is_none() {
            *unbound.borrow_mut() = Some(name.to_string());
        }
        ok
    })?;
    if let Some(name) = unbound.into_inner() {
        return Err(diag!(
            "a `;` part of ELSE's `{}` arguments to `{}`, which no `[r {}]` holds: the C sends to it only when \
             something holds the name, which is not modelled",
            cls, name, name
        ));
    }
    Ok(msgs)
}

// ---------------------------------------------------------------------------------------------
// ELSE's `message` and `click`, which the desugaring lowers with no descriptor (`desugar::extload`).
// ---------------------------------------------------------------------------------------------

/// Is `n` a box of ELSE's `message` (`Source/Control/message.c`, pd-else ea4610c)? No descriptor (its `anything`
/// method calls `canvas_realizedollar`): `else/message` always, the bare name with an ELSE descriptor loaded
/// (`pdtree::elseargs::else_init_class`).
pub(crate) fn is_else_message(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && pdlang_front::pdtree::elseargs::else_init_class(&n.name) == Some("message")
}

/// libpd / pdlang mode: why the ELSE `sr~` / `nyquist~`, `message` or `click` box `n` of `p`, which the desugaring
/// left as it is, is not lowered ([`else_sr_refusal`], [`else_message_plan`], [`else_click_refusal`]); `None` for
/// any other box, in hvcc mode, and when the box's own check finds no cause.
pub(crate) fn else_box_refusal(p: &super::Patch, n: &Node) -> Option<String> {
    if p.compat.rules().class_model() == ClassModel::Hvcc {
        return None;
    }
    if else_sr_class(n).is_some() {
        else_sr_refusal(p, n)
    } else if is_else_message(n) {
        else_message_plan(p, n).err().map(Diag::into_text)
    } else if is_else_click(n) {
        else_click_refusal(p)
    } else {
        None
    }
}

/// Is `n` a box of ELSE's `click` (`Source/Control/click.c`), spelt as [`is_else_message`]?
pub(crate) fn is_else_click(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && pdlang_front::pdtree::elseargs::else_init_class(&n.name) == Some("click")
}

/// The messages the `message` box `n` of `p` sends on each bang, or why it is not lowered. `message_new` stores its
/// creation arguments (a first symbol the selector, `list` without one) and `message_output` sends them through
/// `message_send`, which is `initmess_send` ([`initmess_msgs`]); with no arguments it sends a bang. Refused: a
/// connection into its right inlet (a proxy that replaces the stored message), a message into its left inlet that
/// may not be a bang (`anything` replaces the stored message, then sends it), and the arguments and `;` parts
/// [`else_initmess_plan`] refuses.
pub(crate) fn else_message_plan(p: &super::Patch, n: &Node) -> Result<Vec<InitMsg>, Diag> {
    let atoms = stored_atoms(n, "message")?;
    if let Some(e) = p
        .edges
        .iter()
        .find(|e| e.dst_node == n.index && e.dst_inlet > InletIdx::new(0))
    {
        let from = p.node(e.src_node).map(|s| s.name.as_str()).unwrap_or("");
        return Err(diag!(
            "a connection into the right inlet of ELSE's `message` from `{}` (node {}): it replaces the stored \
             message, which is not modelled",
            from, e.src_node
        ));
    }
    if let Some(why) = bang_only_inputs(p, n.index, "message", "`click` and `anything`") {
        return Err(why);
    }
    if atoms.is_empty() {
        return Ok(vec![InitMsg {
            to: None,
            sel: "bang".to_string(),
            atoms: Vec::new(),
        }]);
    }
    bound_msgs(p, "message", &atoms)
}

/// Why the `click` boxes of `p` are not dropped, `None` when they are: a send to a canvas name (`[s pd-...]`, which
/// a message box's `;` part to it has become), where a `click` message makes the canvas bang its `click` boxes
/// (`click_click`, the method click.c adds to Pd's canvas class). Nothing else sends it headless: Pd's editor does
/// on a mouse click.
pub(crate) fn else_click_refusal(p: &super::Patch) -> Option<String> {
    let s = p.nodes.iter().find(|s| {
        s.kind == NodeKind::Object
            && matches!(s.name.as_str(), "s" | "send")
            && matches!(s.args.first(), Some(Arg::Sym(t)) if t.starts_with("pd-"))
    })?;
    Some(format!(
        "ELSE's `click` in a patch that sends to the canvas name `{}` (`{}`, node {}): a `click` message to a \
         canvas bangs its `click` boxes, which is not modelled",
        match s.args.first() {
            Some(Arg::Sym(t)) => t.as_str(),
            _ => "",
        },
        s.name,
        s.index
    ))
}

/// The calls of a unit's methods (`bob~`, `lrshift~`: built-in units with signal lets only) on the queue.
#[cfg(test)]
mod unit_call_tests {
    use super::super::{desugar_gui, ControlPlan, Patch, QStmt};
    use super::*;
    use crate::pdparse::CompatMode;

    /// `osc~ 220` and `[loadbang] -> [<msg>(` into inlet 0 of `<class>`, into `dac~`.
    fn patch(class: &str, msg: &str, mode: CompatMode) -> Patch {
        let src = format!(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 220;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n\
             #X obj 0 0 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n",
            msg, class
        );
        let mut p = crate::pdtree::parse_patch_file("t.pd", &src).expect("parses");
        p.compat = mode;
        p
    }

    /// Every statement of the queue plan's targets, flattened (arms and branches are not walked: the calls here are
    /// top-level statements of the loadbang's target).
    fn stmts(p: &Patch) -> Result<Vec<QStmt>, Diag> {
        let q = ControlPlan::build(&desugar_gui(p))?
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        Ok(q.targets.into_iter().flat_map(|t| t.body).collect())
    }

    #[test]
    fn a_method_message_into_a_unit_is_one_call_with_its_float_arguments() {
        let bob = ext_class("bob~").expect("built in");
        let sat = method_index(bob, "saturation").expect("a method");
        let clear = method_index(bob, "clear").expect("a method");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for (msg, want, n) in [("saturation 3", sat, 1), ("clear", clear, 0)] {
                let calls: Vec<(u32, u32, usize, usize)> = stmts(&patch("bob~", msg, mode))
                    .expect("lowers")
                    .into_iter()
                    .filter_map(|s| match s {
                        QStmt::ExtCall {
                            inst,
                            method,
                            args,
                            syms,
                            arms,
                        } if syms.is_empty() => Some((inst, method, args.len(), arms.len())),
                        _ => None,
                    })
                    .collect();
                // instance 0, no arm: bob~'s outlet is a signal
                assert_eq!(calls, vec![(0, want, n, 0)], "{}", msg);
            }
        }
    }

    #[test]
    fn a_message_a_unit_has_no_method_for_is_pds_post_and_no_call() {
        for (class, msg, words) in [
            (
                "lrshift~ 2",
                "clear",
                ["lrshift~:", "no", "method", "for", "'clear'"],
            ),
            ("bob~", "bang", ["bob~:", "no", "method", "for", "'bang'"]),
        ] {
            let s = stmts(&patch(class, msg, CompatMode::Libpd)).expect("lowers");
            assert!(
                !s.iter().any(|s| matches!(s, QStmt::ExtCall { .. })),
                "{}",
                msg
            );
            let want: Vec<QAtom> = words.iter().map(|w| QAtom::Sym(w.to_string())).collect();
            assert!(
                s.iter().any(|s| matches!(s, QStmt::Print { label, atoms } if label == "error" && *atoms == want)),
                "{} {}: {:?}",
                class,
                msg,
                s
            );
        }
    }

    #[test]
    fn a_float_into_the_main_signal_inlet_and_a_symbol_argument_stay_refused_naming_the_class() {
        // `saturation 2, 0.5`: the float reaches the main signal inlet beside the call
        let e =
            stmts(&patch("bob~", "saturation 2 \\, 0.5", CompatMode::Pdlang)).expect_err("refused");
        assert!(
            e.text().contains("`bob~`") && e.text().contains(PD_EXT_UNIT_FLOAT_REFUSAL),
            "{}",
            e
        );
        let e = stmts(&patch("bob~", "saturation foo", CompatMode::Pdlang)).expect_err("refused");
        assert!(
            e.text().contains("`bob~`") && e.text().contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
    }

    /// A unit whose main signal inlet's scalar is the constructor's (`0=ctor`) with a `list` method and no `float` or
    /// `signal` one (the shape of ELSE's `pluck~`): the fixture `pfxctor~` with that inlet and method line, loaded as
    /// `--ext-path` loads it, under a name no other test uses.
    fn ctor_main_unit() -> &'static ExtClass {
        static DONE: std::sync::Once = std::sync::Once::new();
        DONE.call_once(|| {
            let fx = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../crates/pdlang-control/testdata/extpath/fixtures/pfxctor~.desc"
            );
            let text = std::fs::read_to_string(fx)
                .expect("the fixture")
                .replace("pfxctor", "pfxmctor")
                .replace(
                    "methods            signal dsp(!)",
                    "methods            list dsp(!) clear()",
                )
                .replace(
                    "inlet_scalars      1=arg0:0 2=ctor",
                    "inlet_scalars      0=ctor 1=ctor 2=ctor",
                );
            let d = std::env::temp_dir().join(format!("pdlang_ext_q_mctor_{}", std::process::id()));
            std::fs::create_dir_all(&d).expect("temp dir");
            std::fs::write(d.join("pfxmctor~.desc"), text).expect("write");
            ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxmctor~"])
                .expect("loads");
        });
        ext_class("pfxmctor~").expect("loaded")
    }

    #[test]
    fn a_float_or_a_list_into_a_ctor_scalar_main_inlet_beside_a_signal_is_a_call_of_the_list_method(
    ) {
        let cls = ctor_main_unit();
        assert!(cls.ctor_scalar(InletIdx::new(0), &[]) && cls.is_unit() && !cls.is_mixed());
        let list = method_index(cls, "list").expect("a method");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for (msg, n) in [("0.5", 1), ("1 2", 2), ("list 3", 1)] {
                let calls: Vec<(u32, usize)> = stmts(&patch("pfxmctor~", msg, mode))
                    .expect("lowers")
                    .into_iter()
                    .filter_map(|s| match s {
                        QStmt::ExtCall { method, args, .. } => Some((method, args.len())),
                        _ => None,
                    })
                    .collect();
                assert_eq!(calls, vec![(list, n)], "{}", msg);
            }
        }
    }

    #[test]
    fn the_selector_of_pds_no_method_post() {
        let f = |x: f32| QAtom::F(QV::K(x));
        let s = |t: &str| QAtom::Sym(t.to_string());
        let sel = |msg: &[QAtom]| match no_method_qpost("c", msg) {
            QStmt::Print { atoms, .. } => match atoms.last() {
                Some(QAtom::Sym(w)) => w.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        assert_eq!(sel(&[QAtom::Bang]), "'bang'");
        assert_eq!(sel(&[f(1.0)]), "'float'");
        assert_eq!(sel(&[f(1.0), f(2.0)]), "'float'");
        assert_eq!(sel(&[s("list")]), "'bang'");
        assert_eq!(sel(&[s("clear")]), "'clear'");
        assert!(is_float_msg(&[f(1.0)]) && is_float_msg(&[s("list"), f(1.0), f(2.0)]));
        assert!(!is_float_msg(&[s("list")]) && !is_float_msg(&[s("set"), f(1.0)]));
    }
}
