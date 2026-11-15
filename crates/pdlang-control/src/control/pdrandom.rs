//! Cycle 116 (w1-pdrandom, D2): the reference model of Pd 0.56-5's `random` under `-fcompat=libpd` / `pdlang`, a
//! copy of pure-data commit f009fd8d `src/x_misc.c:42-99` (cited per function; evidence
//! `harness/evidence/pdrandom-cycle116/RESULTS.md` section 1). hvcc mode keeps hvcc's `__random` (`plan.rs`
//! `random_step`) unchanged.
//!
//! One pd-mode `random` holds two words: `x_state` (an `unsigned int`) and `x_f` (the `t_float` range that the
//! creation argument, the right inlet and a float into the left inlet set).

/// `static unsigned int random_nextseed = 1489853723` (`x_misc.c:52`).
pub(crate) const PD_RANDOM_SEED0: u32 = 1_489_853_723;

/// `makeseed()` (`x_misc.c:50-55`): `random_nextseed = random_nextseed * 435898247 + 938284287` (unsigned,
/// wrapping), returning `random_nextseed & 0x7fffffff`. The static is shared by every `random` the process creates;
/// `random_new` (`x_misc.c:57-65`) calls it once, so the k-th `random` created (0-based, Pd creation order) in a
/// fresh process starts at the (k+1)-th value.
pub(crate) fn pd_random_init_state(rank: usize) -> u32 {
    let mut s = PD_RANDOM_SEED0;
    for _ in 0..=rank {
        s = s.wrapping_mul(435_898_247).wrapping_add(938_284_287);
    }
    s & 0x7fff_ffff
}

/// `int n = x->x_f; int range = (n < 1 ? 1 : n);` (`x_misc.c:69-70`). The `float -> int` conversion is gcc's
/// x86-64 `cvttss2si` (the libpd reference): truncation, and `INT_MIN` for NaN or a value outside int's range, which
/// the `n < 1` test turns into 1. So the range is `trunc(x_f)` for `1 <= x_f < 2^31`, else 1.
pub(crate) fn pd_random_range(f: f32) -> i32 {
    if (1.0..2_147_483_648.0).contains(&f) {
        f as i32
    } else {
        1
    }
}

/// `random_bang` (`x_misc.c:67-77`): `x_state = x_state * 472940017 + 832416023` (unsigned, wrapping); `nval =
/// (double) range * (double) x_state * (1./4294967296.)` truncated to int, clamped to `range - 1`; output
/// `(t_float) nval`. Returns (new state, output).
pub(crate) fn pd_random_step(state: u32, f: f32) -> (u32, f32) {
    let range = pd_random_range(f);
    let s = state.wrapping_mul(472_940_017).wrapping_add(832_416_023);
    let mut nval = ((range as f64) * (s as f64) * (1.0 / 4_294_967_296.0)) as i32;
    if nval >= range {
        nval = range - 1;
    }
    (s, nval as f32)
}

/// `random_seed` (`x_misc.c:86-89`): `x_state = f`, a `t_float` into an `unsigned int`. gcc x86-64 converts through
/// a 64-bit `cvttss2si` and keeps the low 32 bits (so `-1` -> 4294967295); NaN or `|f| >= 2^63` gives
/// 0x8000000000000000, whose low half is 0.
pub(crate) fn pd_random_seed_of(f: f32) -> u32 {
    if f.is_nan() || f.abs() >= 9_223_372_036_854_775_808.0 {
        0
    } else {
        (f as i64) as u32
    }
}

/// Cycle 163 (w1-arrq, D5): `array random`'s own `static unsigned int random_nextseed = 584926371`
/// (`x_array.c:731`), not shared with `random`'s.
pub(crate) const PD_ARRAY_RANDOM_SEED0: u32 = 584_926_371;

/// Cycle 163: `array_random_new` (`x_array.c:725-734`): `random_nextseed = random_nextseed * 435898247 + 938284287`
/// per `array random` created, and `x_state` is that value (no mask). The k-th `array random` created (0-based, Pd
/// creation order) in a fresh process starts at the (k+1)-th value.
pub(crate) fn pd_array_random_init_state(rank: usize) -> u32 {
    let mut s = PD_ARRAY_RANDOM_SEED0;
    for _ in 0..=rank {
        s = s.wrapping_mul(435_898_247).wrapping_add(938_284_287);
    }
    s
}

/// Cycle 163: `array_random_bang`'s draw (`x_array.c:742-752`): `x_state = x_state * 472940017 + 832416023`
/// (unsigned, wrapping), then `(1./4294967296.0) * (double) x_state` (exact) passed as a `t_floatarg`: rounded to the
/// nearest f32 (`cvtsd2ss`, so a state near 2^32 gives 1.0). Returns (new state, the quantile's f). `array_random_seed`
/// sets the state as [`pd_random_seed_of`] (the same 64-bit `cvttss2si`, x_array.dis).
#[cfg(test)]
pub(crate) fn pd_array_random_step(state: u32) -> (u32, f32) {
    let s = state.wrapping_mul(472_940_017).wrapping_add(832_416_023);
    (s, ((1.0 / 4_294_967_296.0) * (s as f64)) as f32)
}

/// What one message does to a pd-mode `random` (Pd's dispatch, `m_class.c:374-416` `pd_defaultlist`, `m_obj.c:296-316`
/// `obj_list`, `m_class.c:1113-1124` A_FLOAT, `m_obj.c:1006-1009` the float inlet class).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PdRandomMsg<T> {
    /// Set `x_f` (when `Some`), then `random_bang`.
    Draw(Option<T>),
    /// `seed <f>`: `x_state = f`.
    Seed(T),
    /// Set `x_f` only (the right inlet's float, or a list whose element 1 is a float and element 0 a symbol).
    SetRange(T),
    /// Nothing happens (Pd prints an error: no method, bad arguments, or the float inlet's `inlet_wrong`).
    Ignore,
}

/// One atom as [`pd_random_msg`] classifies it: a float (its value of type `T`), a bang token, or a symbol.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PdAtom<T> {
    F(T),
    Bang,
    Sym(String),
}

/// The effect of a message into inlet 0 (`random_class`: bang, float, `seed f` methods, patchable, no list / symbol
/// / anything method) or inlet 1 (`floatinlet_new(&x->x_f)`: a float method, anything else `inlet_wrong`).
///
/// Inlet 0: a bang (or an empty list) draws; a float (or `float f`, or a list whose element 0 is a float) sets the
/// range to element 0 and draws (obj_list first sends element 1 to the right inlet, which element 0 then
/// overwrites); `seed f ...` seeds (extra args ignored; no float: "bad arguments", nothing); a list of a symbol and
/// a float sets the range only; any other selector is ignored. Inlet 1: one float (or `float f` / `list f`) sets the
/// range; anything else is ignored.
/// `zero` is the float 0 of type `T` (a bare `float` message).
pub(crate) fn pd_random_msg<T: Clone>(inlet: usize, msg: &[PdAtom<T>], zero: T) -> PdRandomMsg<T> {
    use PdAtom as A;
    use PdRandomMsg as M;
    let sel = |s: &str| matches!(msg.first(), Some(A::Sym(x)) if x == s);
    let (args, list) = if sel("list") {
        (&msg[1..], true)
    } else if sel("float") {
        (&msg[1..], false)
    } else {
        (msg, false)
    };
    if inlet == 1 {
        return match args {
            [A::F(f)] => M::SetRange(f.clone()),
            [] if sel("float") => M::SetRange(zero),
            _ => M::Ignore,
        };
    }
    if inlet != 0 {
        return M::Ignore;
    }
    if sel("seed") {
        return match msg.get(1) {
            Some(A::F(f)) => M::Seed(f.clone()),
            _ => M::Ignore,
        };
    }
    match args {
        [] if list => M::Draw(None),
        // `float` with no argument: pd_typedmess's s_float case calls the float method with 0.
        [] if sel("float") => M::Draw(Some(zero)),
        [A::Bang, ..] => M::Draw(None),
        [A::F(f), ..] => M::Draw(Some(f.clone())),
        // A list of a symbol and a float: obj_list sends the float to the right inlet and the symbol to the left
        // one (no symbol method). A bare `foo 1` is the unknown selector `foo` instead.
        [A::Sym(_), A::F(f), ..] if list => M::SetRange(f.clone()),
        _ => M::Ignore,
    }
}

/// A static-path atom as [`pd_random_msg`] reads it.
pub(crate) fn pd_atom_of(a: &super::MAtom) -> PdAtom<f32> {
    match a {
        super::MAtom::F(f) => PdAtom::F(*f),
        super::MAtom::Bang => PdAtom::Bang,
        super::MAtom::Stop => PdAtom::Sym("stop".to_string()),
        super::MAtom::Sym(s) => PdAtom::Sym(s.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// makeseed's first values, computed by hand from x_misc.c:52-54.
    #[test]
    fn makeseed_sequence() {
        let s1 = 1_489_853_723u32
            .wrapping_mul(435_898_247)
            .wrapping_add(938_284_287);
        assert_eq!(pd_random_init_state(0), s1 & 0x7fff_ffff);
        let s2 = s1.wrapping_mul(435_898_247).wrapping_add(938_284_287);
        assert_eq!(pd_random_init_state(1), s2 & 0x7fff_ffff);
    }

    #[test]
    fn range_rule() {
        assert_eq!(pd_random_range(0.0), 1);
        assert_eq!(pd_random_range(-3.0), 1);
        assert_eq!(pd_random_range(2.5), 2);
        assert_eq!(pd_random_range(f32::NAN), 1);
        assert_eq!(pd_random_range(4_294_967_296.0), 1);
        assert_eq!(pd_random_range(1000.0), 1000);
    }

    #[test]
    fn step_and_seed() {
        // range 1 always draws 0; the state still advances.
        let (s, v) = pd_random_step(1, 0.0);
        assert_eq!(v, 0.0);
        assert_eq!(s, 472_940_017u32.wrapping_add(832_416_023));
        // seed 0, range 10: state 832416023, 10 * 832416023 / 2^32 = 1.938.. -> 1
        assert_eq!(pd_random_step(0, 10.0), (832_416_023, 1.0));
        assert_eq!(pd_random_seed_of(-1.0), u32::MAX);
        assert_eq!(pd_random_seed_of(4.7), 4);
        assert_eq!(pd_random_seed_of(f32::NAN), 0);
        assert_eq!(pd_random_seed_of(4_294_967_296.0), 0);
        assert_eq!(pd_random_seed_of(4_294_967_297.0), 0);
        assert_eq!(
            pd_random_seed_of(5_000_000_000.0),
            (5_000_000_000i64) as u32
        );
    }

    #[test]
    fn message_dispatch() {
        use PdAtom as A;
        use PdRandomMsg as M;
        let s = |x: &str| A::<f32>::Sym(x.to_string());
        let m = |i: usize, msg: &[A<f32>]| pd_random_msg(i, msg, 0.0);
        assert_eq!(m(0, &[A::Bang]), M::Draw(None));
        assert_eq!(m(0, &[A::F(5.0)]), M::Draw(Some(5.0)));
        assert_eq!(m(0, &[A::F(1.0), A::F(2.0), A::F(3.0)]), M::Draw(Some(1.0)));
        assert_eq!(m(0, &[s("float")]), M::Draw(Some(0.0)));
        assert_eq!(m(0, &[s("seed"), A::F(3.0)]), M::Seed(3.0));
        assert_eq!(m(0, &[s("seed"), A::F(3.0), A::F(4.0)]), M::Seed(3.0));
        assert_eq!(m(0, &[s("seed")]), M::Ignore);
        assert_eq!(m(0, &[s("seed"), s("foo")]), M::Ignore);
        assert_eq!(m(0, &[s("symbol"), s("foo")]), M::Ignore);
        assert_eq!(m(0, &[s("list")]), M::Draw(None));
        assert_eq!(m(0, &[s("list"), s("foo"), A::F(7.0)]), M::SetRange(7.0));
        assert_eq!(m(0, &[s("foo"), A::F(7.0)]), M::Ignore);
        assert_eq!(m(1, &[A::F(100.0)]), M::SetRange(100.0));
        assert_eq!(m(1, &[A::F(100.0), A::F(9.0)]), M::Ignore);
        assert_eq!(m(1, &[A::Bang]), M::Ignore);
        assert_eq!(m(1, &[s("list"), A::F(4.0)]), M::SetRange(4.0));
    }
}
