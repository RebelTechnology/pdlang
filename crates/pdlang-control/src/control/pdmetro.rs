//! Cycle 117 (w2-pdmetro, D2): Pd 0.56-5's `metro` and `timer` under `-fcompat=libpd` / `pdlang`, from pure-data
//! commit f009fd8d `src/x_time.c` (cited per item; evidence `35ea9b65:harness/evidence/pdmetro-cycle117/RESULTS.md`). hvcc mode
//! keeps hvcc's `libs/pd/metro.pd` / `timer.pd` ([`super::libs`]) unchanged.
//!
//! `metro` (`x_time.c:141-215`): the period is a `double x_deltime` in ms, set from the creation argument and the right
//! inlet by `metro_ft1` (`:152-157`): any value `<= 0` (and so a missing argument, `A_DEFFLOAT` 0) becomes 1 ms; there is
//! no sample rounding and no one-sample floor (hvcc: `max(1, period * sr / 1000)` samples). `metro_tick` (`:159-164`)
//! clears `x_hit`, outputs, then re-arms with `clock_delay(x_deltime)` unless the output re-entered the metro (`x_hit`);
//! `metro_float` (`:166-171`) ticks on a non-zero float or bang, unsets the clock on 0 / `stop`, then sets `x_hit`. So a
//! period sent from the metro's own output applies to the re-arm that follows, and a `stop` from its own output stops it.

use super::{Arg, Node, PD_UNITS_PER_MS};

/// `metro_ft1` (`x_time.c:152-157`): `if (g <= 0) g = 1;` (NaN is kept, as in Pd).
pub(crate) fn pd_metro_period(g: f32) -> f32 {
    if g <= 0.0 {
        1.0
    } else {
        g
    }
}

/// `timer_bang2` (`x_time.c:368-372`) in ms units (`timer_new`'s unit 1, no tempo): `clock_gettimesincewithunits`
/// (`m_sched.c:162-173`) = `(pd_systime - x_settime) / (TIMEUNITPERMSEC * 1)` in double, output as `t_float`. `now` and
/// `start` are Pd logical times (Pd time units, [`super::pd_time`]); `timer_new` / `timer_bang` set `start` from the
/// logical time (0 at creation).
#[cfg(test)]
pub(crate) fn pd_timer_value(now: f64, start: f64) -> f32 {
    pd_timer_value_u(now, start, 1.0)
}

/// [`pd_timer_value`] of a timer with a creation time unit `unit` (ms, [`super::pd_creation_unit`]; `timer_new` calls
/// `clock_setunit` like `delay_new`): the divisor is `TIMEUNITPERMSEC * unit` (`m_sched.c:162-171`), in double.
/// With `unit == 1.0` the divisor is `PD_UNITS_PER_MS` and this is `pd_timer_value` bit for bit.
pub(crate) fn pd_timer_value_u(now: f64, start: f64, unit: f32) -> f32 {
    ((now - start) / (PD_UNITS_PER_MS * unit as f64)) as f32
}

/// The pd-mode `metro` abstraction text for the queue path ([`super::queue_libs`]): Pd's `metro_float` / `metro_tick` /
/// `metro_ft1` in hvcc heavy objects. `ms` is the creation period after [`pd_metro_period`] (`metro_new` calls
/// `metro_ft1`, `x_time.c:206`), the `__delay`'s initial ms. Objects (index: role):
/// 4 `__switchcase 0 stop` (inlet 0); 5 `t b b` on 0 / `stop`: `clear` the delay (`clock_unset`), then hit = 1;
/// 8 `t b b` on anything else: tick, then hit = 1; 9 `t b b b` the tick: hit = 0 (cell 11 `f`), outlet, then if
/// hit == 0 re-arm (13: `clear` then schedule, as `clock_delay` re-sets the one clock); 14 `__delay` fires into the
/// tick; 15 `moses 0` / 17 `sel 0` / 16 `1`: the right inlet's `metro_ft1` into `__delay` inlet 1 (ms).
/// `unit` is the creation time unit ([`super::pd_creation_unit`]): the `__delay`'s second argument, written only when
/// it is not 1.0 (a metro without a unit keeps its text).
pub(super) fn pd_metro_text(ms: f32, unit: f32) -> String {
    let unit = if unit == 1.0 {
        String::new()
    } else {
        format!(" {unit:?}")
    };
    format!(
        "#N canvas 0 0 450 300 10;
#X obj 10 10 inlet;
#X obj 300 10 inlet;
#X obj 10 400 outlet;
#X text 100 400 @hv_arg \\$1 period float 0 false;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 158 79 inlet;
#X obj 173 183 outlet;
#X obj 275 180 outlet;
#X obj 116 183 outlet;
#X restore 10 40 pd @hv_obj __switchcase 0 stop;
#X obj 10 70 t b b;
#X msg 10 340 clear;
#X msg 60 160 1;
#X obj 100 70 t b b;
#X obj 100 130 t b b b;
#X msg 160 160 0;
#X obj 100 190 f;
#X obj 100 220 sel 0;
#X obj 100 250 t b b;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 133 43 inlet;
#X obj 197 44 inlet;
#X obj 179 240 outlet;
#X obj 272 47 inlet;
#X restore 100 370 pd @hv_obj __delay {ms:?}{unit};
#X obj 300 40 moses 0;
#X msg 300 100 1;
#X obj 350 70 sel 0;
#X connect 0 0 4 0;
#X connect 4 0 5 0;
#X connect 4 1 5 0;
#X connect 4 2 8 0;
#X connect 5 1 6 0;
#X connect 5 0 7 0;
#X connect 6 0 14 0;
#X connect 7 0 11 1;
#X connect 8 1 9 0;
#X connect 8 0 7 0;
#X connect 9 2 10 0;
#X connect 10 0 11 1;
#X connect 9 1 2 0;
#X connect 9 0 11 0;
#X connect 11 0 12 0;
#X connect 12 0 13 0;
#X connect 13 1 6 0;
#X connect 13 0 14 0;
#X connect 14 0 9 0;
#X connect 1 0 15 0;
#X connect 15 0 16 0;
#X connect 15 1 17 0;
#X connect 16 0 14 1;
#X connect 17 0 16 0;
#X connect 17 1 14 1;
"
    )
}

/// The pd-mode `timer` abstraction text for the queue path: Pd's object as one primitive ([`super::PD_TIMER`]).
pub(super) const PD_TIMER_TEXT: &str = "#N canvas 0 0 300 200 10;
#X obj 10 10 inlet;
#X obj 100 10 inlet;
#X obj 10 100 outlet;
#N canvas 0 22 450 300 @hv_obj 0;
#X obj 10 10 inlet;
#X obj 100 10 inlet;
#X obj 10 100 outlet;
#X restore 10 50 pd @hv_obj __pd_timer;
#X connect 0 0 3 0;
#X connect 1 0 3 1;
#X connect 3 0 2 0;
";

/// The creation period of a pd-mode `metro` (`metro_new` -> `metro_ft1`): `None` when the first argument is a symbol
/// (Pd refuses the creation; the caller keeps hvcc's abstraction and its diagnostics).
pub(super) fn pd_metro_creation_ms(n: &Node) -> Option<f32> {
    match n.args.first() {
        None => Some(pd_metro_period(0.0)),
        Some(Arg::Num(v)) => Some(pd_metro_period(*v as f32)),
        Some(Arg::Sym(_)) => None,
    }
}

/// The creation time unit of a pd-mode `metro` / `timer` ([`super::pd_creation_unit`]: the tempo and unit args at
/// `at`), 1.0 for a missing or refused one (the check [`super::plan`] runs first names the refusal).
pub(super) fn pd_clock_creation_unit(n: &Node, at: usize) -> f32 {
    super::pd_creation_unit(n, at).unwrap_or(1.0)
}
