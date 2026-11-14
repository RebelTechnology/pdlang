//! Cycle 137 (w1-pdline, D2): Pd 0.56-5's control `line` (`x_time.c`, from libpd.a's `x_time.o`:
//! `harness/evidence/fm3sr-cycle136/line_tick.dis`, constants `harness/evidence/pdline-cycle137/rodata.txt`) under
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

use super::{Arg, Node};

/// The cells of one pd-mode control `line`, from its first cell.
pub(crate) const PD_LINE_CELLS: u32 = 11;
/// `x_targetval` (f32).
pub(crate) const PL_TARGET: u32 = 0;
/// `x_setval` (f32).
pub(crate) const PL_SET: u32 = 1;
/// `x_prevtime`: a pd time in two cells (libpd mode the f64's bits, pdlang mode the sample clock's i64; low word
/// first), as a `timer`'s start.
pub(crate) const PL_PREV: u32 = 2;
/// `x_targettime`, two cells as [`PL_PREV`].
pub(crate) const PL_TTIME: u32 = 4;
/// `x_1overtimediff`: an f64 in two cells (low word first), per pd time unit of the mode's clock.
pub(crate) const PL_INV: u32 = 6;
/// `x_in1`, the ramp time in ms (f32: Pd's double is `line_ft1`'s `cvtss2sd` of a float, so it is exact).
pub(crate) const PL_IN1: u32 = 8;
/// `x_grain` (f32).
pub(crate) const PL_GRAIN: u32 = 9;
/// `x_gotinlet` (0.0 / 1.0).
pub(crate) const PL_GOT: u32 = 10;

/// `.LC11`: `line_tick` / `line_float` output `targetval` when `clock_gettimesince(targettime)` is above it.
pub(crate) const PD_LINE_DONE_SINCE: f64 = -1e-9;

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
#[cfg(test)]
pub(crate) fn pd_line_value(s: f32, t: f32, inv: f64, d: f64) -> f32 {
    (((t - s) as f64 * inv) * d + s as f64) as f32
}

/// `clock_gettimesince(targettime) > -1e-9` for `since` = `(now - targettime)` in ms.
#[cfg(test)]
pub(crate) fn pd_line_done(since: f64) -> bool {
    since > PD_LINE_DONE_SINCE
}

/// The re-arm ms of a tick that is not done, `msectogo = -since`, as the delay's f32: the f32 at or above it (see the
/// module text; the next f32 is the bits + 1, as `since` is at most `-1e-9` here, so `msectogo` is positive).
#[cfg(test)]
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
