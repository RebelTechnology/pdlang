//! Vanilla Pd's `bag` in libpd / pdlang mode (`src/x_midi.c:1152-1309` at pure-data f009fd8d: `bag_new`, `bag_float`,
//! `bag_bang`, `bag_clear`, `bag_flush`, `bag_count`, `bag_unique`), lowered on the run-time control queue. hvcc has no
//! `bag`: hvcc mode keeps the class refused.
//!
//! A `bag` keeps a list of floats in insertion order and has two inlets and two outlets:
//!
//! * left inlet, `float f`: with the right inlet's velocity (a float, 0 at creation) not 0, `f` is appended (with the
//!   unique flag set, a `f` already in the list is not added and a bang leaves the right outlet instead); with the
//!   velocity 0, the FIRST element equal to `f` is removed (nothing if there is none);
//! * `bang`: every element, oldest first, out of the left outlet (depth first, one float each); the list is kept;
//! * `clear` empties the list, `flush` is a bang and then a clear;
//! * `count <f>`: the number of elements equal to `f`, as a float out of the right outlet;
//! * `unique <f>`: sets the unique flag to `f != 0` (duplicates already in the list stay);
//! * a list goes through `obj_list`: atom 1 is the right inlet's velocity, then atom 0 is the float (atoms past the
//!   second have no inlet and are dropped).
//!
//! The creation argument is nothing or one symbol: the flag `-u` sets the unique flag, any other symbol is Pd's
//! `bag <flag>: unknown flag` post at creation and a plain bag (the post is not modelled).
//!
//! The list is the cells of the box: `cnt` (the length), `uniq`, `velo`, `posted`, then [`BAG_CAP`] element cells
//! (`el`), the first `cnt` of them live. Every search is unrolled over the capacity, as the written `text`'s
//! (text.rs): the elements are compared with the queue's float `==` (Pd's `e_value == f`, a NaN equal to nothing).
//!
//! Where the queue differs from Pd:
//!
//! * the capacity is [`BAG_CAP`] elements where Pd's list is unbounded (every mode stays static): an add on a full
//!   bag is dropped and the first one of the box posts `bag: capacity N full: element dropped`
//!   (docs/DESIGN-compat.md);
//! * a float, list, `clear`, `flush` or `bang` that reaches a bag again while its own `bang` / `flush` is still
//!   outputting is refused ([`PD_BAG_REENTER_REFUSAL`]): Pd posts `bag: sorry, unable to reenter` and drops it
//!   (a `bang` recurses), a dispatch program cannot follow a path that depends on how far an output has got.

use super::{cerr, Arg, BinOp, Node, NodeKind, QAtom, QCond, QSim, QStmt, QE, QV};
use crate::control::CellId;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::OutletIdx;
use std::cell::RefCell;

#[cfg(test)]
#[path = "bag_tests.rs"]
mod bag_tests;

/// The most elements a bag holds: an add past it is dropped. 32 doubles the voices of a 16-voice `poly` and
/// covers the keys a hand holds, at `4 + 32` cells of queue state per box; the unrolled searches cost 5 to 11
/// statements per slot per send of a float (a few hundred, shared across the call sites of one message).
pub(crate) const BAG_CAP: usize = 32;

/// Is `n` a `bag` box?
pub(crate) fn is_pd_bag_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "bag"
}

/// A creation argument that is a number or more than one atom (`A_DEFSYM`: Pd cannot create the box).
pub(crate) const PD_BAG_ARGS_REFUSAL: &str =
    "a `bag` whose creation arguments are not nothing or the one flag `-u` (Pd takes one optional symbol) is not \
     lowered in libpd / pdlang mode";
/// A message into the left inlet that is not a bang, a float, a list of floats, `clear`, `flush`, `count <f>` or
/// `unique <f>`.
pub(crate) const PD_BAG_MSG_REFUSAL: &str =
    "a message into `bag` other than a bang, a float, a list of floats, `clear`, `flush`, `count <f>` or `unique <f>` \
     (Pd posts an error and changes nothing) is not lowered in libpd / pdlang mode";
/// A symbol or a message with a selector into the right inlet (a float, a bang and a list of floats are lowered).
pub(crate) const PD_BAG_INLET1_REFUSAL: &str =
    "a symbol or a message with a selector into a `bag`'s inlet 1 (Pd's velocity inlet takes a float; anything else \
     is an error post) is not lowered in libpd / pdlang mode";
/// A float, list, `clear`, `flush` or `bang` back into a bag from its own bang / flush output.
pub(crate) const PD_BAG_REENTER_REFUSAL: &str =
    "a bang, float, list, `clear` or `flush` reaching a `bag` again from its own `bang` / `flush` output (Pd posts \
     `bag: sorry, unable to reenter` and drops it) is not lowered in libpd / pdlang mode";

thread_local! {
    /// The bag nodes whose output loop the queue generation is inside, innermost last (generation is one thread's
    /// recursive walk, and every push is popped on every exit).
    static BUSY: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Why a `bag` box is not lowered by its creation arguments alone, or `None`.
pub(crate) fn pd_bag_shape_refusal(n: &Node) -> Option<&'static str> {
    if !is_pd_bag_box(n) {
        return None;
    }
    match n.args.as_slice() {
        // `bag_new` (`A_DEFSYM`): `-u` sets the unique flag, another symbol posts `unknown flag` and leaves it clear.
        [] | [Arg::Sym(_)] => None,
        _ => Some(PD_BAG_ARGS_REFUSAL),
    }
}

/// The state cells of one bag: from `cnt`, the next three, then the elements.
#[derive(Clone, Copy)]
struct BagCells {
    cnt: u32,
    uniq: u32,
    velo: u32,
    posted: u32,
    el: u32,
}

impl<'a> QSim<'a> {
    /// The cells of bag `node`: the list empty, the unique flag set by `-u`, velocity 0.
    fn bag_cells(&mut self, node: usize, n: &Node) -> BagCells {
        let fresh = !self.cell_of.contains_key(&node);
        let cnt = self.cell(node, 0.0);
        if fresh {
            let u = matches!(n.args.first(), Some(Arg::Sym(s)) if s == "-u");
            self.cells.push(if u { 1.0 } else { 0.0 });
            self.cells.extend(std::iter::repeat_n(0.0, 2 + BAG_CAP));
        }
        BagCells {
            cnt,
            uniq: cnt + 1,
            velo: cnt + 2,
            posted: cnt + 3,
            el: cnt + 4,
        }
    }

    /// `if c { a } else { b }` on a value, folded when `c` is a constant.
    fn bag_if(
        &mut self,
        c: QV,
        out: &mut Vec<QStmt>,
        a: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
        b: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<(), Diag> {
        if let QV::K(x) = c {
            return if x != 0.0 { a(self, out) } else { b(self, out) };
        }
        let (mut ta, mut tb) = (Vec::new(), Vec::new());
        a(self, &mut ta)?;
        b(self, &mut tb)?;
        self.push(out, QStmt::If(QCond::NonZero(c), ta, tb))
    }

    /// Does an outlet of `node` have a connection (an unconnected one needs no code)?
    fn bag_wired(&self, node: usize, outlet: OutletIdx) -> bool {
        self.out.get(&(node, outlet)).is_some_and(|d| !d.is_empty())
    }

    /// A message into `bag` node `node` (libpd / pdlang mode).
    pub(super) fn pd_bag_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let Some(why) = pd_bag_shape_refusal(n) {
            return Err(cerr(n, why));
        }
        if inlet > InletIdx::new(1) {
            return Err(
                cerr::<Diag>(n, &format!("`bag` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        let c = self.bag_cells(node, n);
        // `pd_defaultlist`: a list of no atom is a bang, of one float a float; a leading `list` selector is the same.
        let body: &[QAtom] = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
            _ => msg,
        };
        if inlet == InletIdx::new(1) {
            // The velocity inlet is a `floatinlet`: a float (or a one-float list) sets it, a bang or a list is
            // `inlet_wrong`'s error post and changes nothing, any other message is refused.
            return match (msg, body) {
                (_, [QAtom::F(v)]) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c.velo), v.clone()))
                }
                ([QAtom::Bang], _) => self.bag_inlet_wrong(out, "bang"),
                (_, b) if b.iter().all(|a| matches!(a, QAtom::F(_))) => {
                    self.bag_inlet_wrong(out, "list")
                }
                _ => Err(cerr(n, PD_BAG_INLET1_REFUSAL)),
            };
        }
        match body {
            [QAtom::Sym(s), QAtom::F(f), ..] if s == "count" => {
                let hits = self.bag_hits(n, c, f, out)?;
                self.emit(node, OutletIdx::new(1), &[QAtom::F(hits)], out, depth)
            }
            [QAtom::Sym(s), QAtom::F(f), ..] if s == "unique" => self.bag_if(
                f.clone(),
                out,
                |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c.uniq), QV::K(1.0))),
                |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c.uniq), QV::K(0.0))),
            ),
            [QAtom::Sym(s)] if s == "clear" => {
                self.bag_enter(n, node)?;
                self.push(out, QStmt::Store(CellId::from_untyped(c.cnt), QV::K(0.0)))
            }
            [QAtom::Sym(s)] if s == "flush" => {
                self.bag_bang(node, n, c, out, depth)?;
                self.push(out, QStmt::Store(CellId::from_untyped(c.cnt), QV::K(0.0)))
            }
            [] | [QAtom::Bang] => self.bag_bang(node, n, c, out, depth),
            [QAtom::F(f), rest @ ..] => {
                // `obj_list`: atom 1 is the velocity inlet's float, set first; atoms past it are dropped.
                match rest {
                    [] => {}
                    [QAtom::F(v), ..] => {
                        self.push(out, QStmt::Store(CellId::from_untyped(c.velo), v.clone()))?
                    }
                    _ => return Err(cerr(n, PD_BAG_MSG_REFUSAL)),
                }
                self.bag_enter(n, node)?;
                self.bag_float(node, n, c, f, out, depth)
            }
            _ => Err(cerr(n, PD_BAG_MSG_REFUSAL)),
        }
    }

    /// `inlet_wrong` (m_obj.c): the error post of a message the velocity inlet has no method for.
    fn bag_inlet_wrong(&mut self, out: &mut Vec<QStmt>, got: &str) -> Result<(), Diag> {
        let atoms = [
            "inlet:",
            "expected",
            "'float'",
            "but",
            "got",
            &format!("'{}'", got),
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

    /// A message that `bag_reenter` blocks in Pd reaches bag `node`: refused while its output loop is running.
    fn bag_enter(&self, n: &Node, node: usize) -> Result<(), Diag> {
        if BUSY.with(|b| b.borrow().contains(&node)) {
            return Err(cerr(n, PD_BAG_REENTER_REFUSAL));
        }
        Ok(())
    }

    /// `bag_bang`: every element, oldest first, out of outlet 0, the list kept.
    fn bag_bang(
        &mut self,
        node: usize,
        n: &Node,
        c: BagCells,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.bag_enter(n, node)?;
        if !self.bag_wired(node, OutletIdx::new(0)) {
            return Ok(());
        }
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        BUSY.with(|b| b.borrow_mut().push(node));
        let r = self.bag_bang_loop(node, n, c, &cnt, out, depth);
        BUSY.with(|b| b.borrow_mut().pop());
        r
    }

    fn bag_bang_loop(
        &mut self,
        node: usize,
        n: &Node,
        c: BagCells,
        cnt: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        for i in 0..BAG_CAP as u32 {
            let live = self.bin(n, out, BinOp::Lt, QV::K(i as f32), cnt.clone())?;
            self.bag_if(
                live,
                out,
                |s, o| {
                    let v = s.let_(o, QE::Load(CellId::from_untyped(c.el + i)))?;
                    s.emit(node, OutletIdx::new(0), &[QAtom::F(v)], o, depth)
                },
                |_, _| Ok(()),
            )?;
        }
        Ok(())
    }

    /// The number of live elements equal to `f`.
    fn bag_hits(
        &mut self,
        n: &Node,
        c: BagCells,
        f: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let mut hits = QV::K(0.0);
        for i in 0..BAG_CAP as u32 {
            let e = self.let_(out, QE::Load(CellId::from_untyped(c.el + i)))?;
            let eq = self.bin(n, out, BinOp::Eq, e, f.clone())?;
            let live = self.bin(n, out, BinOp::Lt, QV::K(i as f32), cnt.clone())?;
            let h = self.bin(n, out, BinOp::Mul, eq, live)?;
            hits = self.bin(n, out, BinOp::Add, hits, h)?;
        }
        Ok(hits)
    }

    /// `bag_float`: with the velocity not 0 add `f` (or, unique and present, bang outlet 1), else remove the first
    /// element equal to `f`.
    fn bag_float(
        &mut self,
        node: usize,
        n: &Node,
        c: BagCells,
        f: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let velo = self.let_(out, QE::Load(CellId::from_untyped(c.velo)))?;
        self.bag_if(
            velo,
            out,
            |s, o| {
                let u = s.let_(o, QE::Load(CellId::from_untyped(c.uniq)))?;
                s.bag_if(
                    u,
                    o,
                    |s, o| {
                        let hits = s.bag_hits(n, c, f, o)?;
                        s.bag_if(
                            hits,
                            o,
                            |s, o| s.emit(node, OutletIdx::new(1), &[QAtom::Bang], o, depth),
                            |s, o| s.bag_append(n, c, f, o),
                        )
                    },
                    |s, o| s.bag_append(n, c, f, o),
                )
            },
            |s, o| s.bag_remove(n, c, f, o),
        )
    }

    /// Append `f` as the newest element, or drop it (and post once) when the bag is full.
    fn bag_append(
        &mut self,
        n: &Node,
        c: BagCells,
        f: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let room = self.bin(n, out, BinOp::Lt, cnt.clone(), QV::K(BAG_CAP as f32))?;
        self.bag_if(
            room,
            out,
            |s, o| {
                s.push(
                    o,
                    QStmt::StoreAt {
                        base: CellId::from_untyped(c.el),
                        len: BAG_CAP as u32,
                        idx: cnt.clone(),
                        v: f.clone(),
                    },
                )?;
                let c1 = s.bin(n, o, BinOp::Add, cnt.clone(), QV::K(1.0))?;
                s.push(o, QStmt::Store(CellId::from_untyped(c.cnt), c1))
            },
            |s, o| s.bag_overflow(c, o),
        )
    }

    /// An add past the capacity: nothing, and the box's first one posts.
    fn bag_overflow(&mut self, c: BagCells, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        let p = self.let_(out, QE::Load(CellId::from_untyped(c.posted)))?;
        let atoms = [
            "bag:".to_string(),
            "capacity".to_string(),
            BAG_CAP.to_string(),
            "full:".to_string(),
            "element".to_string(),
            "dropped".to_string(),
        ]
        .into_iter()
        .map(QAtom::Sym)
        .collect();
        let mut a = Vec::new();
        self.push(
            &mut a,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )?;
        self.push(
            &mut a,
            QStmt::Store(CellId::from_untyped(c.posted), QV::K(1.0)),
        )?;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(p, 0.0f32.to_bits()), a, Vec::new()),
        )
    }

    /// Remove the first (oldest) element equal to `f`, moving the later ones down; nothing when there is none.
    fn bag_remove(
        &mut self,
        n: &Node,
        c: BagCells,
        f: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        // The index of the first live match, `BAG_CAP` when there is none: from the last slot down, a match
        // replaces the index (`idx += match * (i - idx)`).
        let mut idx = QV::K(BAG_CAP as f32);
        for i in (0..BAG_CAP as u32).rev() {
            let e = self.let_(out, QE::Load(CellId::from_untyped(c.el + i)))?;
            let eq = self.bin(n, out, BinOp::Eq, e, f.clone())?;
            let live = self.bin(n, out, BinOp::Lt, QV::K(i as f32), cnt.clone())?;
            let m = self.bin(n, out, BinOp::Mul, eq, live)?;
            let d = self.bin(n, out, BinOp::Sub, QV::K(i as f32), idx.clone())?;
            let step = self.bin(n, out, BinOp::Mul, m, d)?;
            idx = self.bin(n, out, BinOp::Add, idx, step)?;
        }
        let hit = self.bin(n, out, BinOp::Lt, idx.clone(), QV::K(BAG_CAP as f32))?;
        self.bag_if(
            hit,
            out,
            |s, o| {
                for j in 0..BAG_CAP as u32 - 1 {
                    let g = s.bin(n, o, BinOp::Gte, QV::K(j as f32), idx.clone())?;
                    s.bag_if(
                        g,
                        o,
                        |s, o| {
                            let v = s.let_(o, QE::Load(CellId::from_untyped(c.el + j + 1)))?;
                            s.push(o, QStmt::Store(CellId::from_untyped(c.el + j), v))
                        },
                        |_, _| Ok(()),
                    )?;
                }
                let c1 = s.bin(n, o, BinOp::Sub, cnt.clone(), QV::K(1.0))?;
                s.push(o, QStmt::Store(CellId::from_untyped(c.cnt), c1))
            },
            |_, _| Ok(()),
        )
    }
}
