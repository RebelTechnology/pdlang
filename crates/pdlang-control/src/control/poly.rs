//! Vanilla Pd's `poly` in libpd / pdlang mode (`src/x_midi.c:981-1139` at pure-data f009fd8d: `poly_new`,
//! `poly_float`, `poly_flushvoice`, `poly_stop`, `poly_clear`, `poly_steal`), lowered on the run-time control queue.
//! hvcc mode does not come here: it expands the box into hvcc's own `libs/pd/poly.pd` (pdtree.rs `Expander::find`), so
//! the control layer sees that body and never a `poly` box.
//!
//! A `poly` allocates voice numbers to notes. It has two inlets and three outlets (left to right: the voice number,
//! 1-based; the pitch; the velocity). Its state is `n` voices (pitch, used, serial), the velocity of the right inlet
//! (a float, 0 at creation), the steal flag and one serial counter (0 at creation):
//!
//! * left inlet, `float f`, with the velocity `> 0` (a note on): of the vacant voices the one with the SMALLEST serial
//!   wins, the lowest index among equal serials (a never-used voice has serial 0). The outputs are the velocity, the
//!   pitch and then the voice number (outlets fire right to left); the voice is marked used with the serial
//!   `counter++`. With every voice used and the steal flag set, the used voice with the smallest serial (the lowest
//!   index among equals) is flushed (velocity 0, its old pitch, its voice number) and the note goes to it, so a steal
//!   uses two serials; with the flag clear nothing is output and nothing changes;
//! * with the velocity `<= 0` (a note off, a negative velocity too; also a NaN, which is not `> 0`): the USED voice
//!   holding the pitch `f` with the smallest serial is flushed (velocity 0, its pitch, its voice number: the voice is
//!   vacant with serial `counter++`); with none nothing happens;
//! * `stop` flushes every used voice, in index order; `clear` makes every voice vacant with serial 0 (nothing is
//!   output, the counter is NOT reset); `steal <f>` sets the steal flag to `f != 0`;
//! * a list goes through `obj_list` (m_obj.c:296-315): atom 1 is the right inlet's velocity, set first, then atom 0
//!   goes through `poly_float` (atoms past the second have no inlet and are dropped);
//! * a bang into the left inlet is Pd's post `poly: no method for 'bang'` (`pd_defaultanything`, src/m_class.c), and
//!   nothing changes or is sent.
//!
//! The creation arguments are the voice count `n` (truncated, below 1 it is 1) and the steal flag (`f != 0`), both
//! floats and optional (m_class.c:1115-1127 `A_DEFFLOAT`: a symbol in one of the two makes the creation fail, a third
//! argument is ignored).
//!
//! The state is the cells of the box: `steal`, `vel`, `serial`, `posted`, four search cells and then the voices'
//! pitches, used flags and serials as three arrays of `n` cells ([`PolyCells`]). The voice count is a creation
//! constant, so every search is unrolled over `n` voices, never over the cap, and the voice a note takes is a
//! run-time cell value (the voice number out of the left outlet). Each cell is the queue's f32: a serial counts notes
//! exactly to 2^24 = 16,777,216 (each note on takes one, each flush one, a steal two), then the counter stops
//! advancing: the voices handed out after that tie in serial and the lowest index wins, and the box's first float
//! after it posts `poly: serial counter past 2^24: voice order approximate`.
//!
//! Where the queue differs from Pd:
//!
//! * the voice count is at most [`POLY_CAP`] where Pd's is unbounded (every mode stays static): a larger `poly N` is
//!   refused at build time ([`PD_POLY_CAP_REFUSAL`]; docs/DESIGN-compat.md `poly-cap`);
//! * `resize <f>`, which changes the voice count at run time, is refused ([`PD_POLY_RESIZE_REFUSAL`]);
//! * a message that reaches the box again while its own output is still running (a float, list, `stop`, `clear`,
//!   `steal` or a right-inlet float from its outlets) is refused ([`PD_POLY_REENTER_REFUSAL`]): Pd has no guard, and
//!   updates the voice after its outputs, so the reached message sees the state of a flush that is half done; a
//!   dispatch program cannot follow a path that depends on how far an output has got;
//! * the serial counter is exact to 2^24 (above).

use super::{cerr, Arg, BinOp, Node, NodeKind, QAtom, QCond, QSim, QStmt, QE, QV};
use crate::control::CellId;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::OutletIdx;
use std::cell::RefCell;

#[cfg(test)]
#[path = "poly_tests.rs"]
mod poly_tests;

/// The most voices a `poly` holds. 16 covers the voices of a synth patch (the voice count of vanilla's own help is
/// 4, hvcc's test 8); the program of a float is a search over every voice (about 14 statements per voice for a note
/// on, 12 for a note off) and `stop` is one flush per voice, each with the downstream of the three outlets, at
/// `7 + 3 * n` cells of queue state per box; a cap of 32 would double all of it.
pub(crate) const POLY_CAP: usize = 16;

/// The serial counter value from which the f32 cell stops counting (2^24: `x + 1 == x`).
const SERIAL_EXACT: f32 = 16_777_216.0;

/// A serial bound above every serial the cell holds: `0xffffffff` in Pd's searches (`serialon = serialoff = ...`).
const SERIAL_NONE: f32 = 4_294_967_296.0;

/// A bang message (a bang, or the selector `bang` alone).
fn is_bang(msg: &[QAtom]) -> bool {
    matches!(msg, [QAtom::Bang]) || matches!(msg, [QAtom::Sym(s)] if s == "bang")
}

/// Is `n` a `poly` box?
pub(crate) fn is_pd_poly_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "poly"
}

/// One of the first two creation arguments is not a float (`A_DEFFLOAT`: Pd cannot create the box).
pub(crate) const PD_POLY_ARGS_REFUSAL: &str =
    "a `poly` whose first two creation arguments (the voice count and the steal flag) are not floats (Pd cannot \
     create the box) is not lowered in libpd / pdlang mode";
/// A voice count past [`POLY_CAP`].
pub(crate) const PD_POLY_CAP_REFUSAL: &str =
    "a `poly` with more than 16 voices (Pd's voice count is unbounded; the run-time queue keeps every voice in a \
     cell) is not lowered in libpd / pdlang mode";
/// `resize <f>` into the left inlet.
pub(crate) const PD_POLY_RESIZE_REFUSAL: &str =
    "a `resize` message into `poly` (a run-time change of the voice count) is not lowered in libpd / pdlang mode";
/// A message into the left inlet that is not a float, a list of floats, `stop`, `clear` or `steal <f>`.
pub(crate) const PD_POLY_MSG_REFUSAL: &str =
    "a message into `poly` other than a float, a list of floats, `stop`, `clear` or `steal <f>` (Pd posts an error \
     and changes nothing) is not lowered in libpd / pdlang mode";
/// A symbol or a message with a selector into the right inlet (a float, a bang and a list of floats are lowered).
pub(crate) const PD_POLY_INLET1_REFUSAL: &str =
    "a symbol or a message with a selector into a `poly`'s inlet 1 (Pd's velocity inlet takes a float; anything else \
     is an error post) is not lowered in libpd / pdlang mode";
/// A message back into a poly from its own output.
pub(crate) const PD_POLY_REENTER_REFUSAL: &str =
    "a message reaching a `poly` again from its own output (a float, list, `stop`, `clear`, `steal` or a velocity \
     while a note or a flush is still being output) is not lowered in libpd / pdlang mode";

thread_local! {
    /// The poly nodes whose output the queue generation is inside, innermost last (generation is one thread's
    /// recursive walk, and every push is popped on every exit).
    static BUSY: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// The voice count of poly box `n`: its first creation argument truncated to an int, below 1 it is 1 (`poly_new`).
/// A count that does not fit is as large as the cap check needs it to be.
pub(crate) fn pd_poly_voices(n: &Node) -> usize {
    let f = match n.args.first() {
        Some(Arg::Num(v)) => *v as f32,
        _ => 0.0,
    };
    if f < 1.0 {
        1
    } else if f >= (POLY_CAP + 1) as f32 {
        POLY_CAP + 1
    } else {
        f as usize
    }
}

/// Why a `poly` box is not lowered by its creation arguments alone, or `None`.
pub(crate) fn pd_poly_shape_refusal(n: &Node) -> Option<&'static str> {
    if !is_pd_poly_box(n) {
        return None;
    }
    if n.args.iter().take(2).any(|a| !matches!(a, Arg::Num(_))) {
        return Some(PD_POLY_ARGS_REFUSAL);
    }
    if pd_poly_voices(n) > POLY_CAP {
        return Some(PD_POLY_CAP_REFUSAL);
    }
    None
}

/// The state cells of one poly: from `steal`, the next seven, then `n` pitches, `n` used flags and `n` serials.
#[derive(Clone, Copy)]
struct PolyCells {
    n: usize,
    steal: u32,
    vel: u32,
    serial: u32,
    posted: u32,
    /// The searches' results: the smallest serial and its voice number (1-based, 0 = none) among the vacant voices
    /// (`off`) and among the used ones (`on`).
    off_best: u32,
    off_idx: u32,
    on_best: u32,
    on_idx: u32,
    pitch: u32,
    used: u32,
    ser: u32,
}

impl<'a> QSim<'a> {
    /// The cells of poly `node`: every voice vacant with serial 0, velocity 0, the steal flag from the creation
    /// arguments.
    fn poly_cells(&mut self, node: usize, n: &Node) -> PolyCells {
        let voices = pd_poly_voices(n);
        let fresh = !self.cell_of.contains_key(&node);
        let steal_init = match n.args.get(1) {
            Some(Arg::Num(v)) if (*v as f32) != 0.0 => 1.0,
            _ => 0.0,
        };
        let steal = self.cell(node, steal_init);
        if fresh {
            self.cells.extend(std::iter::repeat_n(0.0, 7 + 3 * voices));
        }
        let off = steal + 8;
        PolyCells {
            n: voices,
            steal,
            vel: steal + 1,
            serial: steal + 2,
            posted: steal + 3,
            off_best: steal + 4,
            off_idx: steal + 5,
            on_best: steal + 6,
            on_idx: steal + 7,
            pitch: off,
            used: off + voices as u32,
            ser: off + 2 * voices as u32,
        }
    }

    /// `if c { a } else { b }` on a value, folded when `c` is a constant.
    fn poly_if(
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

    /// A message into `poly` node `node` (libpd / pdlang mode).
    pub(super) fn pd_poly_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let Some(why) = pd_poly_shape_refusal(n) {
            return Err(cerr(n, why));
        }
        if inlet > InletIdx::new(1) {
            return Err(
                cerr::<Diag>(n, &format!("`poly` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        // A bang into the left inlet: `poly` has no bang, list or anything method, so `pd_defaultbang` falls to
        // `pd_defaultanything` (src/m_class.c), which posts "poly: no method for 'bang'"; nothing changes or is sent.
        if inlet == InletIdx::new(0) && is_bang(msg) {
            return self.push(out, super::symvals::pd_bang_qpost("poly"));
        }
        if BUSY.with(|b| b.borrow().contains(&node)) {
            return Err(cerr(n, PD_POLY_REENTER_REFUSAL));
        }
        let c = self.poly_cells(node, n);
        // `pd_defaultlist`: a list of one float is a float; a leading `list` selector is the same.
        let body: &[QAtom] = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
            _ => msg,
        };
        if inlet == InletIdx::new(1) {
            // The velocity inlet is a `floatinlet`: a float (or a one-float list) sets it, a bang or a list is
            // `inlet_wrong`'s error post and changes nothing, any other message is refused.
            return match (msg, body) {
                (_, [QAtom::F(v)]) => {
                    self.push(out, QStmt::Store(CellId::from_untyped(c.vel), v.clone()))
                }
                ([QAtom::Bang], _) => self.poly_inlet_wrong(out, "bang"),
                (_, b) if b.iter().all(|a| matches!(a, QAtom::F(_))) => {
                    self.poly_inlet_wrong(out, "list")
                }
                _ => Err(cerr(n, PD_POLY_INLET1_REFUSAL)),
            };
        }
        BUSY.with(|b| b.borrow_mut().push(node));
        let r = self.pd_poly_left(node, n, c, body, out, depth);
        BUSY.with(|b| b.borrow_mut().pop());
        r
    }

    /// A message into the left inlet, the box marked busy.
    fn pd_poly_left(
        &mut self,
        node: usize,
        n: &Node,
        c: PolyCells,
        body: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match body {
            [QAtom::Sym(s)] if s == "stop" => self.poly_stop(node, n, c, out, depth),
            [QAtom::Sym(s)] if s == "clear" => {
                for i in 0..c.n as u32 {
                    self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c.used + i), QV::K(0.0)),
                    )?;
                    self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c.ser + i), QV::K(0.0)),
                    )?;
                }
                Ok(())
            }
            [QAtom::Sym(s), QAtom::F(f), ..] if s == "steal" => self.poly_if(
                f.clone(),
                out,
                |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c.steal), QV::K(1.0))),
                |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c.steal), QV::K(0.0))),
            ),
            [QAtom::Sym(s), ..] if s == "resize" => Err(cerr(n, PD_POLY_RESIZE_REFUSAL)),
            [QAtom::F(f), rest @ ..] => {
                // `obj_list`: atom 1 is the velocity inlet's float, set first; atoms past it are dropped.
                match rest {
                    [] => {}
                    [QAtom::F(v), ..] => {
                        self.push(out, QStmt::Store(CellId::from_untyped(c.vel), v.clone()))?
                    }
                    _ => return Err(cerr(n, PD_POLY_MSG_REFUSAL)),
                }
                self.poly_float(node, n, c, f, out, depth)
            }
            _ => Err(cerr(n, PD_POLY_MSG_REFUSAL)),
        }
    }

    /// `inlet_wrong` (m_obj.c): the error post of a message the velocity inlet has no method for.
    fn poly_inlet_wrong(&mut self, out: &mut Vec<QStmt>, got: &str) -> Result<(), Diag> {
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

    /// `x_serial++`: the counter's value, and the counter one more.
    fn poly_tick(&mut self, n: &Node, c: PolyCells, out: &mut Vec<QStmt>) -> Result<QV, Diag> {
        let s = self.let_(out, QE::Load(CellId::from_untyped(c.serial)))?;
        let s1 = self.bin(n, out, BinOp::Add, s.clone(), QV::K(1.0))?;
        self.push(out, QStmt::Store(CellId::from_untyped(c.serial), s1))?;
        Ok(s)
    }

    /// The three outlets of a note: the velocity, the pitch, then the voice number (right to left).
    fn poly_outs(
        &mut self,
        node: usize,
        vel: &QV,
        pitch: &QV,
        voice: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.emit(
            node,
            OutletIdx::new(2),
            &[QAtom::F(vel.clone())],
            out,
            depth,
        )?;
        self.emit(
            node,
            OutletIdx::new(1),
            &[QAtom::F(pitch.clone())],
            out,
            depth,
        )?;
        self.emit(
            node,
            OutletIdx::new(0),
            &[QAtom::F(voice.clone())],
            out,
            depth,
        )
    }

    /// `poly_float`: a note on with the velocity `> 0`, else a note off.
    fn poly_float(
        &mut self,
        node: usize,
        n: &Node,
        c: PolyCells,
        f: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.poly_serial_notice(n, c, out)?;
        let vel = self.let_(out, QE::Load(CellId::from_untyped(c.vel)))?;
        let on = self.bin(n, out, BinOp::Gt, vel.clone(), QV::K(0.0))?;
        self.poly_if(
            on,
            out,
            |s, o| s.poly_note_on(node, n, c, &vel, f, o, depth),
            |s, o| s.poly_note_off(node, n, c, f, o, depth),
        )
    }

    /// The box's first float after the counter stopped counting posts once.
    fn poly_serial_notice(
        &mut self,
        n: &Node,
        c: PolyCells,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let s = self.let_(out, QE::Load(CellId::from_untyped(c.serial)))?;
        let past = self.bin(n, out, BinOp::Gte, s, QV::K(SERIAL_EXACT))?;
        let mut body = Vec::new();
        let p = self.let_(&mut body, QE::Load(CellId::from_untyped(c.posted)))?;
        let atoms = [
            "poly:",
            "serial",
            "counter",
            "past",
            "2^24:",
            "voice",
            "order",
            "approximate",
        ]
        .iter()
        .map(|s| QAtom::Sym(s.to_string()))
        .collect();
        let mut first = Vec::new();
        self.push(
            &mut first,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )?;
        self.push(
            &mut first,
            QStmt::Store(CellId::from_untyped(c.posted), QV::K(1.0)),
        )?;
        self.push(
            &mut body,
            QStmt::If(QCond::BitsEq(p, 0.0f32.to_bits()), first, Vec::new()),
        )?;
        match past {
            QV::K(_) => Ok(()),
            v => self.push(out, QStmt::If(QCond::NonZero(v), body, Vec::new())),
        }
    }

    /// Reset the four search cells (the best serials to above any serial, no voice).
    fn poly_search_reset(&mut self, c: PolyCells, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        for (cell, v) in [
            (c.off_best, SERIAL_NONE),
            (c.off_idx, 0.0),
            (c.on_best, SERIAL_NONE),
            (c.on_idx, 0.0),
        ] {
            self.push(out, QStmt::Store(CellId::from_untyped(cell), QV::K(v)))?;
        }
        Ok(())
    }

    /// `if s < best { best = s; idx = voice }` on the search cells (`best`, `idx`) for voice number `voice`.
    fn poly_better(
        &mut self,
        n: &Node,
        s: &QV,
        best: u32,
        idx: u32,
        voice: u32,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let b = self.let_(out, QE::Load(CellId::from_untyped(best)))?;
        let lt = self.bin(n, out, BinOp::Lt, s.clone(), b)?;
        self.poly_if(
            lt,
            out,
            |sim, o| {
                sim.push(o, QStmt::Store(CellId::from_untyped(best), s.clone()))?;
                sim.push(
                    o,
                    QStmt::Store(CellId::from_untyped(idx), QV::K(voice as f32)),
                )
            },
            |_, _| Ok(()),
        )
    }

    /// A note on: the vacant voice freed longest ago, else (steal flag) the used voice held longest, else nothing.
    #[allow(clippy::too_many_arguments)]
    fn poly_note_on(
        &mut self,
        node: usize,
        n: &Node,
        c: PolyCells,
        vel: &QV,
        f: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.poly_search_reset(c, out)?;
        for i in 0..c.n as u32 {
            let u = self.let_(out, QE::Load(CellId::from_untyped(c.used + i)))?;
            let s = self.let_(out, QE::Load(CellId::from_untyped(c.ser + i)))?;
            self.poly_if(
                u,
                out,
                |sim, o| sim.poly_better(n, &s, c.on_best, c.on_idx, i + 1, o),
                |sim, o| sim.poly_better(n, &s, c.off_best, c.off_idx, i + 1, o),
            )?;
        }
        let oi = self.let_(out, QE::Load(CellId::from_untyped(c.off_idx)))?;
        self.poly_if(
            oi.clone(),
            out,
            |s, o| {
                s.poly_outs(node, vel, f, &oi, o, depth)?;
                s.poly_take(n, c, &oi, f, o)
            },
            |s, o| {
                let st = s.let_(o, QE::Load(CellId::from_untyped(c.steal)))?;
                s.poly_if(
                    st,
                    o,
                    |s, o| {
                        // with no vacant voice every voice is used, so the used search has found one
                        let ni = s.let_(o, QE::Load(CellId::from_untyped(c.on_idx)))?;
                        s.poly_flush_dyn(node, n, c, &ni, o, depth)?;
                        s.poly_outs(node, vel, f, &ni, o, depth)?;
                        s.poly_take(n, c, &ni, f, o)
                    },
                    |_, _| Ok(()),
                )
            },
        )
    }

    /// Voice number `voice` (1-based, a run-time value) takes the note: its pitch, used, and the next serial.
    fn poly_take(
        &mut self,
        n: &Node,
        c: PolyCells,
        voice: &QV,
        f: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let ix = self.bin(n, out, BinOp::Sub, voice.clone(), QV::K(1.0))?;
        let len = c.n as u32;
        self.push(
            out,
            QStmt::StoreAt {
                base: CellId::from_untyped(c.pitch),
                len,
                idx: ix.clone(),
                v: f.clone(),
            },
        )?;
        self.push(
            out,
            QStmt::StoreAt {
                base: CellId::from_untyped(c.used),
                len,
                idx: ix.clone(),
                v: QV::K(1.0),
            },
        )?;
        let t = self.poly_tick(n, c, out)?;
        self.push(
            out,
            QStmt::StoreAt {
                base: CellId::from_untyped(c.ser),
                len,
                idx: ix,
                v: t,
            },
        )
    }

    /// `poly_flushvoice` of voice number `voice` (1-based, a run-time value): velocity 0, its pitch, its number;
    /// then vacant with the next serial.
    fn poly_flush_dyn(
        &mut self,
        node: usize,
        n: &Node,
        c: PolyCells,
        voice: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let ix = self.bin(n, out, BinOp::Sub, voice.clone(), QV::K(1.0))?;
        let len = c.n as u32;
        let old = self.let_(
            out,
            QE::CellAt(CellId::from_untyped(c.pitch), len, ix.clone()),
        )?;
        self.poly_outs(node, &QV::K(0.0), &old, voice, out, depth)?;
        self.push(
            out,
            QStmt::StoreAt {
                base: CellId::from_untyped(c.used),
                len,
                idx: ix.clone(),
                v: QV::K(0.0),
            },
        )?;
        let t = self.poly_tick(n, c, out)?;
        self.push(
            out,
            QStmt::StoreAt {
                base: CellId::from_untyped(c.ser),
                len,
                idx: ix,
                v: t,
            },
        )
    }

    /// A note off: the used voice holding pitch `f` with the smallest serial is flushed.
    fn poly_note_off(
        &mut self,
        node: usize,
        n: &Node,
        c: PolyCells,
        f: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        self.poly_search_reset(c, out)?;
        for i in 0..c.n as u32 {
            let u = self.let_(out, QE::Load(CellId::from_untyped(c.used + i)))?;
            let p = self.let_(out, QE::Load(CellId::from_untyped(c.pitch + i)))?;
            let eq = self.bin(n, out, BinOp::Eq, p, f.clone())?;
            let m = self.bin(n, out, BinOp::Mul, u, eq)?;
            self.poly_if(
                m,
                out,
                |sim, o| {
                    let s = sim.let_(o, QE::Load(CellId::from_untyped(c.ser + i)))?;
                    sim.poly_better(n, &s, c.on_best, c.on_idx, i + 1, o)
                },
                |_, _| Ok(()),
            )?;
        }
        let ni = self.let_(out, QE::Load(CellId::from_untyped(c.on_idx)))?;
        self.poly_if(
            ni.clone(),
            out,
            |s, o| s.poly_flush_dyn(node, n, c, &ni, o, depth),
            |_, _| Ok(()),
        )
    }

    /// `poly_stop`: every used voice, in index order, flushed.
    fn poly_stop(
        &mut self,
        node: usize,
        n: &Node,
        c: PolyCells,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        for i in 0..c.n as u32 {
            let u = self.let_(out, QE::Load(CellId::from_untyped(c.used + i)))?;
            self.poly_if(
                u,
                out,
                |s, o| {
                    let p = s.let_(o, QE::Load(CellId::from_untyped(c.pitch + i)))?;
                    s.poly_outs(node, &QV::K(0.0), &p, &QV::K((i + 1) as f32), o, depth)?;
                    s.push(
                        o,
                        QStmt::Store(CellId::from_untyped(c.used + i), QV::K(0.0)),
                    )?;
                    let t = s.poly_tick(n, c, o)?;
                    s.push(o, QStmt::Store(CellId::from_untyped(c.ser + i), t))
                },
                |_, _| Ok(()),
            )?;
        }
        Ok(())
    }
}
