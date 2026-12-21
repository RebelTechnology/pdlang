//! Pd 0.56-5's control `line` (`x_time.c`, from libpd.a's `x_time.o`: its code and constants) under
//! `-fcompat=libpd` / `pdlang`, on the run-time queue. hvcc mode keeps hvcc's `libs/pd/line.pd` ([`super::LIB_LINE`],
//! a float slope added once per grain) unchanged.
//!
//! Pd computes every value once, in double, from the segment start: `line_tick` (`0x1a60`) outputs `targetval` when
//! `clock_gettimesince(targettime) > -1e-9` (`.LC11`), else `(float)((double)(float)(targetval - setval) *
//! x_1overtimediff * (now - prevtime) + (double)setval)` and re-arms with `clock_delay(grain < msectogo ? grain :
//! msectogo)` (`minsd`; a grain `<= 0` first becomes 20, `0x1b30`). `line_float` (`0x1fa0`): a ramp (`x_gotinlet`
//! and `x_in1 > 0`) sets `setval` (`targetval` if `now > targettime`, else the value at `now`), `prevtime = now`,
//! `targettime = now + 14112 * x_in1`, `targetval = f`, outputs `targetval` if the segment is already over, else the
//! value at `now`, sets `x_1overtimediff = 1.0 / (targettime - now)` and arms `clock_delay(min(grain, x_in1))`; a jump
//! unsets the clock, sets `setval = targetval = f` and outputs it; both clear `x_gotinlet`. `line_ft1` stores the ramp
//! time (as a double) and sets `x_gotinlet`; the grain inlet is a plain float inlet (`floatinlet_new`, no check);
//! `line_stop` (compatibility >= 48) sets `setval` (`targetval` if `now >= targettime`, else the value at `now`) and
//! `targetval = setval`, then unsets the clock; `line_set` unsets the clock and sets `setval = targetval = f`.
//! `line_new(f, grain)`: `setval = targetval = f`, `prevtime = targettime = 0` (the creation's logical time),
//! `x_1overtimediff = 1.0`, `x_gotinlet = 0`, the grain as given.
//!
//! The queue holds the object in [`PD_LINE_CELLS`] cells ([`PL_TARGET`] ..); the clock is a `__delay`
//! ([`pd_line_text`]). The one difference from Pd: the delay's word holds an f32 ms, so the LAST re-arm of a segment
//! (`msectogo < grain`, a double) is rounded UP to the next f32 ([`pd_line_go`]). The tick it schedules then lies at
//! or just after Pd's (within half an f32 ulp of a ms below the grain: 0.013 Pd units for a 20 ms grain), so it
//! outputs `targetval` exactly as Pd's; it lands in a later 64-sample tick than Pd's only when the target time lies
//! that close below a tick end.
//!
//! The static loadbang schedule (`Sim`, the pd modes) models the same object as a value class: a `line` that the
//! loadbang instant, `del` bangs and grain ticks feed outputs Pd's values at compile time ([`PdLineSt`], the same functions), and each grain tick
//! is a scheduled dispatch of the schedule (as a `del` bang is) whose ops carry what the tick's value does to the
//! signal graph. A tick's re-arm ms is the same rounded-up f32 as the queue's. A tick that reaches a `line` (another
//! line, or a chain back into its own) feeds it as a `del` bang does: a jump outputs at the tick's time, a ramp arms
//! the fed line's ticks as children of that tick.

use super::sim::{Sim, MAX_LINE_DISPATCHES};
use super::{cerr, pd_time_u, Arg, CtlOp, Dispatch, MAtom, Node, PD_UNITS_PER_MS};
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The cells of one pd-mode control `line`, from its first cell.
pub(crate) const PD_LINE_CELLS: u32 = 11;
/// `x_targetval` (f32).
pub const PL_TARGET: u32 = 0;
/// `x_setval` (f32).
pub const PL_SET: u32 = 1;
/// `x_prevtime`: a pd time in two cells (libpd mode the f64's bits, pdlang mode the sample clock's i64; low word
/// first), as a `timer`'s start.
pub const PL_PREV: u32 = 2;
/// `x_targettime`, two cells as [`PL_PREV`].
pub const PL_TTIME: u32 = 4;
/// `x_1overtimediff`: an f64 in two cells (low word first), per pd time unit of the mode's clock.
pub const PL_INV: u32 = 6;
/// `x_in1`, the ramp time in ms (f32: Pd's double is `line_ft1`'s `cvtss2sd` of a float, so it is exact).
pub const PL_IN1: u32 = 8;
/// `x_grain` (f32).
pub(crate) const PL_GRAIN: u32 = 9;
/// `x_gotinlet` (0.0 / 1.0).
pub(crate) const PL_GOT: u32 = 10;

/// `.LC11`: `line_tick` / `line_float` output `targetval` when `clock_gettimesince(targettime)` is above it.
pub const PD_LINE_DONE_SINCE: f64 = -1e-9;

/// The initial cells of `line_new(f, grain)` (`0x230`).
pub(crate) fn pd_line_init(f: f32, grain: f32) -> [f32; PD_LINE_CELLS as usize] {
    let mut c = [0.0f32; PD_LINE_CELLS as usize];
    c[PL_TARGET as usize] = f;
    c[PL_SET as usize] = f;
    let one = 1.0f64.to_bits();
    c[PL_INV as usize] = f32::from_bits(one as u32);
    c[PL_INV as usize + 1] = f32::from_bits((one >> 32) as u32);
    c[PL_GRAIN as usize] = grain;
    c
}

/// A value at time `d = now - prevtime` (in the clock's units, `inv` in the same): `(float)((double)(float)(t - s) *
/// inv * d + (double)s)` (`line_tick` `0x1ace-0x1aeb`; the same in `line_float` and `line_stop`).
pub(crate) fn pd_line_value(s: f32, t: f32, inv: f64, d: f64) -> f32 {
    (((t - s) as f64 * inv) * d + s as f64) as f32
}

/// `clock_gettimesince(targettime) > -1e-9` for `since` = `(now - targettime)` in ms.
pub(crate) fn pd_line_done(since: f64) -> bool {
    since > PD_LINE_DONE_SINCE
}

/// The re-arm ms of a tick that is not done, `msectogo = -since`, as the delay's f32: the f32 at or above it (see the
/// module text; the next f32 is the bits + 1, as `since` is at most `-1e-9` here, so `msectogo` is positive).
pub(crate) fn pd_line_go(since: f64) -> f32 {
    let x = -since;
    let f = x as f32;
    if (f as f64) < x {
        f32::from_bits(f.to_bits() + 1)
    } else {
        f
    }
}

/// The creation arguments of a pd-mode `line` (`line_new`, `A_DEFFLOAT A_DEFFLOAT`): `None` when one is a symbol (Pd
/// refuses the creation; the caller keeps hvcc's abstraction and its diagnostics).
pub(super) fn pd_line_creation(n: &Node) -> Option<(f32, f32)> {
    let num = |a: Option<&Arg>| match a {
        None => Some(0.0f32),
        Some(Arg::Num(v)) => Some(*v as f32),
        Some(Arg::Sym(_)) => None,
    };
    Some((num(n.args.first())?, num(n.args.get(1))?))
}

/// The pd-mode `line` abstraction text for the queue path ([`super::queue_libs`]): one [`super::PD_LINE`] primitive
/// (inlets: 0 the left inlet, 1 the ramp time, 2 the grain, 3 the clock; outlets: 0 the value, 1 `clear` / a bang into
/// the clock's inlet 0, 2 the re-arm ms into its inlet 1) and its clock, a `__delay` (as [`pd_metro_text`]).
pub(super) fn pd_line_text(f: f32, grain: f32) -> String {
    format!(
        "#N canvas 0 0 450 300 10;
#X obj 10 10 inlet;
#X obj 100 10 inlet;
#X obj 200 10 inlet;
#X obj 10 300 outlet;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 10 10 inlet;
#X obj 60 10 inlet;
#X obj 110 10 inlet;
#X obj 160 10 inlet;
#X obj 10 100 outlet;
#X obj 60 100 outlet;
#X obj 110 100 outlet;
#X restore 10 100 pd @hv_obj __pd_line {f:?} {grain:?};
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 133 43 inlet;
#X obj 197 44 inlet;
#X obj 179 240 outlet;
#X obj 272 47 inlet;
#X restore 100 200 pd @hv_obj __delay 0;
#X connect 0 0 4 0;
#X connect 1 0 4 1;
#X connect 2 0 4 2;
#X connect 4 0 3 0;
#X connect 4 1 5 0;
#X connect 4 2 5 1;
#X connect 5 0 4 3;
"
    )
}

/// Pd's `DEFAULTLINEGRAIN` (`x_time.c`): the grain a `line` arms its clock with when its own is `<= 0`.
const PD_LINE_DEFAULT_GRAIN: f32 = 20.0;

/// The refusal of a message a static-schedule `line` has no method for (Pd posts an error).
pub(super) const LINE_MSG_REFUSAL: &str =
    "a bang, a symbol other than `stop` / `set <f>`, or a list holding one into `line` (vanilla Pd posts \
     \"no method\" or \"inlet: expected 'float'\"), is not modelled by the static loadbang schedule";

/// The refusal of a ramp whose grain ticks the static schedule cannot hold: more than [`MAX_LINE_DISPATCHES`]
/// dispatches scheduled in all (every line's ticks and every `del` bang, cancelled ones included). The public build
/// reports it in place of the first build's class refusal (`ControlPlan::build_on_stack`).
pub(super) const LINE_TICKS_REFUSAL: &str =
    "a control `line` ramp whose grain ticks, with the patch's other scheduled dispatches, number more than \
     the 4096 the static loadbang schedule holds is not modelled by it";

/// A pd-mode control `line`'s `t_line` on the static loadbang schedule (`Sim`, compile time): the fields
/// [`pd_line_init`] gives the queue's cells, Pd times in Pd's own units (14112 per ms, f64), and the dispatch its clock
/// has pending.
#[derive(Clone, Debug)]
pub(super) struct PdLineSt {
    target: f32,
    set: f32,
    prev: f64,
    ttime: f64,
    inv: f64,
    in1: f64,
    grain: f32,
    got: bool,
    pending: Option<usize>,
}

impl PdLineSt {
    /// `line_new(f, grain)`, read from [`pd_line_init`]'s cells.
    fn new(f: f32, grain: f32) -> Self {
        let c = pd_line_init(f, grain);
        let word = |k: u32| {
            f64::from_bits(
                c[k as usize].to_bits() as u64 | ((c[k as usize + 1].to_bits() as u64) << 32),
            )
        };
        PdLineSt {
            target: c[PL_TARGET as usize],
            set: c[PL_SET as usize],
            prev: word(PL_PREV),
            ttime: word(PL_TTIME),
            inv: word(PL_INV),
            in1: c[PL_IN1 as usize] as f64,
            grain: c[PL_GRAIN as usize],
            got: c[PL_GOT as usize] != 0.0,
            pending: None,
        }
    }

    /// The value at Pd time `now` ([`pd_line_value`]).
    fn value(&self, now: f64) -> f32 {
        pd_line_value(self.set, self.target, self.inv, now - self.prev)
    }
}

impl Sim<'_> {
    /// The Pd time (Pd units) of the instant `cur`: 0 for the loadbang instant, else the dispatch's [`pd_time_u`]
    /// over its parents (as `plan::pd_order` times it).
    /// Each dispatch's time is computed once, parents first (a parent is pushed before its children).
    pub(super) fn pd_now(&mut self, cur: Option<usize>) -> f64 {
        let Some(k) = cur else {
            return 0.0;
        };
        while self.disp_now.len() <= k {
            let d = &self.disp[self.disp_now.len()].0;
            let p = d.parent.map_or(0.0, |p| self.disp_now[p]);
            self.disp_now.push(pd_time_u(p, d.ms, d.unit));
        }
        self.disp_now[k]
    }

    /// Is the instant `cur` a modelled `line`'s grain tick? A `del` such a tick reaches may also be reached from
    /// another instant (`Sim::send_del`): the plan fires both in Pd's order.
    pub(super) fn at_line_tick(&self, cur: Option<usize>) -> bool {
        cur.is_some_and(|k| self.is_pd_line(NodeId::from_untyped(self.disp[k].0.del_node)))
    }

    /// Is `node` a `line` the static schedule models (one a message reached so far)?
    pub(super) fn is_pd_line(&self, node: NodeId) -> bool {
        self.pd_lines.contains_key(&node.untyped())
    }

    fn pd_line_st(&mut self, node: NodeId) -> &mut PdLineSt {
        self.pd_lines
            .get_mut(&node.untyped())
            .expect("a modelled line")
    }

    /// `clock_unset`: the pending tick, if any, is cancelled.
    fn pd_line_unset(&mut self, node: NodeId) {
        if let Some(p) = self.pd_line_st(node).pending.take() {
            self.disp[p].1 = true;
        }
    }

    /// `clock_delay(ms)` from the instant `cur`: the pending tick is cancelled and a new one scheduled (a dispatch
    /// whose `del_node` is the line), inserted after the instant's earlier ones as `clock_set` inserts it.
    fn pd_line_arm(
        &mut self,
        n: &Node,
        node: NodeId,
        ms: f32,
        cur: Option<usize>,
    ) -> Result<(), Diag> {
        self.pd_line_unset(node);
        let dfs = self.next_dfs.entry(cur).or_insert(0);
        let d = Dispatch {
            parent: cur,
            dfs: *dfs,
            del_node: node.untyped(),
            ms,
            unit: 1.0,
            ops: Vec::new(),
        };
        *dfs += 1;
        self.disp.push((d, false));
        let id = self.disp.len() - 1;
        self.pd_line_st(node).pending = Some(id);
        if self.disp.len() > MAX_LINE_DISPATCHES {
            return Err(cerr::<Diag>(n, LINE_TICKS_REFUSAL).id("LINE_TICKS_REFUSAL"));
        }
        Ok(())
    }

    /// A message into inlet `inlet` of `line` node `n` on the static schedule: `line_float`, `line_ft1`, the grain's
    /// float inlet, `line_stop`, `line_set` and Pd's `obj_list` (a list's second atom into the ramp time, its third
    /// into the grain, then its first into `line_float`; further atoms are dropped).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pd_line_send(
        &mut self,
        n: &Node,
        node: NodeId,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        // A `del` bang's or a line's grain tick's instant feeds a line as the loadbang's does: the plan fires its
        // dispatches in Pd's order (`bmc_dispatches`), so every tick before the instant has fired and the line's
        // pending tick is the one Pd's `clock_delay` / `clock_unset` would cancel. A ramp armed from a tick is a
        // child dispatch of it, ordered by its time as any other; a chain of lines (one feeding itself through a
        // later tick included) is bounded by `MAX_LINE_DISPATCHES` (`LINE_TICKS_REFUSAL`), and a synchronous loop
        // back into a line by `MAX_DEPTH_SIM`.
        if let std::collections::hash_map::Entry::Vacant(e) = self.pd_lines.entry(node.untyped()) {
            let (f, grain) = pd_line_creation(n)
                .ok_or_else(|| cerr::<Diag>(n, LINE_MSG_REFUSAL).code(Code::NoMethod))?;
            e.insert(PdLineSt::new(f, grain));
        }
        let refuse = || Err(cerr::<Diag>(n, LINE_MSG_REFUSAL).code(Code::NoMethod));
        match inlet.index() {
            0 => {
                let atoms: &[MAtom] = match msg {
                    [MAtom::Stop, ..] => {
                        // `line_stop` (compatibility >= 48).
                        let now = self.pd_now(cur);
                        let st = self.pd_line_st(node);
                        st.set = if now >= st.ttime {
                            st.target
                        } else {
                            st.value(now)
                        };
                        st.target = st.set;
                        self.pd_line_unset(node);
                        return Ok(());
                    }
                    [MAtom::Sym(s), rest @ ..] if s == "set" => {
                        // `line_set` is `A_FLOAT`: without a float Pd posts "bad arguments".
                        let Some(MAtom::F(v)) = rest.first() else {
                            return refuse();
                        };
                        self.pd_line_unset(node);
                        let st = self.pd_line_st(node);
                        st.target = *v;
                        st.set = *v;
                        return Ok(());
                    }
                    [MAtom::Sym(s), rest @ ..] if s == "list" || s == "float" => rest,
                    [MAtom::F(_), ..] => msg,
                    _ => return refuse(),
                };
                let used = &atoms[..atoms.len().min(3)];
                if used.is_empty() || !used.iter().all(|a| matches!(a, MAtom::F(_))) {
                    return refuse();
                }
                for (k, a) in used.iter().enumerate().skip(1) {
                    self.pd_line_send(
                        n,
                        node,
                        InletIdx::new(k),
                        std::slice::from_ref(a),
                        cur,
                        ops,
                        depth,
                    )?;
                }
                let MAtom::F(f) = used[0] else {
                    unreachable!("checked above")
                };
                self.pd_line_float(n, node, f, cur, ops, depth)
            }
            1 => {
                let [MAtom::F(v)] = msg else {
                    return refuse();
                };
                let st = self.pd_line_st(node);
                st.in1 = *v as f64;
                st.got = true;
                Ok(())
            }
            2 => {
                let [MAtom::F(v)] = msg else {
                    return refuse();
                };
                self.pd_line_st(node).grain = *v;
                Ok(())
            }
            _ => {
                Err(cerr::<Diag>(n, &format!("`line` has no inlet {}", inlet)).code(Code::HvccPort))
            }
        }
    }

    /// `line_float(f)` at the instant `cur`. A ramp outputs as `line_tick` does (the segment starts at `now`, so its
    /// value is `setval` unless the ramp time is below Pd's done margin), then arms `min(grain, ramp time)`; the
    /// tick's own re-arm is replaced by that one, as in Pd (`clock_delay` re-sets the clock).
    fn pd_line_float(
        &mut self,
        n: &Node,
        node: NodeId,
        f: f32,
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        let now = self.pd_now(cur);
        let st = self.pd_line_st(node);
        if st.got && st.in1 > 0.0 {
            st.set = if now > st.ttime {
                st.target
            } else {
                st.value(now)
            };
            st.prev = now;
            st.ttime = now + PD_UNITS_PER_MS * st.in1;
            st.target = f;
            let v = if pd_line_done((now - st.ttime) / PD_UNITS_PER_MS) {
                st.target
            } else {
                st.value(now)
            };
            self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::F(v)],
                cur,
                ops,
                depth,
            )?;
            let st = self.pd_line_st(node);
            st.got = false;
            st.inv = 1.0 / (st.ttime - now);
            if st.grain <= 0.0 {
                st.grain = PD_LINE_DEFAULT_GRAIN;
            }
            let ms = if st.grain as f64 > st.in1 {
                st.in1 as f32
            } else {
                st.grain
            };
            self.pd_line_arm(n, node, ms, cur)?;
        } else {
            st.target = f;
            st.set = f;
            self.pd_line_unset(node);
            self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::F(f)],
                cur,
                ops,
                depth,
            )?;
        }
        self.pd_line_st(node).got = false;
        Ok(())
    }

    /// `line_tick` of `line` node `node` as dispatch `k` fires: `targetval` once the segment is done, else the value
    /// at the tick's time and a re-arm of `min(grain, msectogo)` (msectogo taken before the output, the grain after
    /// it; [`pd_line_go`] rounds msectogo up to the delay's f32).
    pub(super) fn pd_line_tick(
        &mut self,
        node: NodeId,
        k: usize,
        ops: &mut Vec<CtlOp>,
    ) -> Result<(), Diag> {
        let n = self.node(node.untyped())?;
        let now = self.pd_now(Some(k));
        let st = self.pd_line_st(node);
        if st.pending == Some(k) {
            st.pending = None;
        }
        let since = (now - st.ttime) / PD_UNITS_PER_MS;
        if pd_line_done(since) {
            let t = st.target;
            return self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[MAtom::F(t)],
                Some(k),
                ops,
                0,
            );
        }
        let v = st.value(now);
        self.emit(
            node.untyped(),
            OutletIdx::new(0),
            &[MAtom::F(v)],
            Some(k),
            ops,
            0,
        )?;
        let st = self.pd_line_st(node);
        if st.grain <= 0.0 {
            st.grain = PD_LINE_DEFAULT_GRAIN;
        }
        let ms = if st.grain as f64 > -since {
            pd_line_go(since)
        } else {
            st.grain
        };
        self.pd_line_arm(n, node, ms, Some(k))
    }
}
