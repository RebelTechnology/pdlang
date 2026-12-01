# Canvases below one tick (`block~ N` with N < 64 in a sub-patch): Pd runs the canvas 64 / N times a tick, so it lowers as
# a plain sub-patch whose block-length-dependent objects take N (docs/DESIGN-block-unit.md "BT5b16"; an exact `osc~`
# rounds its phase once per N samples, "Overlap 1" there). Each patch feeds a `block~ N` canvas (N = 1 .. 64) from
# root oscillators or runs one inside it, and prints once at load; each row checks the audio and the print trace in
# libpd and pdlang mode vs libpd. Same row form as signal.mk.

# A feedback FM operator (phasor~, a samphold~ sync, phase modulation, a 1-sample delwrite~ / delread~ feedback whose
# delay samplerate~ sets at load, wrap~, cos~) in a `block~ 1` canvas: feedback gain 0.3 and 0, and without the sync.
psub_fmfb-libpd psub_fmfb-pdlang: golden/libpd/psub_fmfb.out
	exact $@ $^
	trace $@ $^

psub_fmfb0-libpd psub_fmfb0-pdlang: golden/libpd/psub_fmfb0.out
	exact $@ $^
	trace $@ $^

psub_fmns-libpd psub_fmns-pdlang: golden/libpd/psub_fmns.out
	exact $@ $^
	trace $@ $^

# cos~, wrap~ and samphold~ alone in a `block~ 1` and a `block~ 8` canvas (per-sample kernels; samphold~'s state
# carries from one run of the canvas to the next).
psub_cos1-libpd psub_cos1-pdlang: golden/libpd/psub_cos1.out
	exact $@ $^
	trace $@ $^

psub_cos8-libpd psub_cos8-pdlang: golden/libpd/psub_cos8.out
	exact $@ $^
	trace $@ $^

psub_wrap1-libpd psub_wrap1-pdlang: golden/libpd/psub_wrap1.out
	exact $@ $^
	trace $@ $^

psub_wrap8-libpd psub_wrap8-pdlang: golden/libpd/psub_wrap8.out
	exact $@ $^
	trace $@ $^

psub_samphold1-libpd psub_samphold1-pdlang: golden/libpd/psub_samphold1.out
	exact $@ $^
	trace $@ $^

psub_samphold8-libpd psub_samphold8-pdlang: golden/libpd/psub_samphold8.out
	exact $@ $^
	trace $@ $^

# delread~ in the canvas: Pd's delay `clamp(R + N - zerodel, N, c_n)` behind the write phase (src/d_delay.c:236-249,
# 274-300 at f009fd8d), `zerodel` 0 when Pd sorts the writer first, else N. A reader that feeds its own writer (0 ms:
# a lag of N), a reader sorted first with 0 ms and 3 samples, a reader sorted after its writer (0 ms: no lag; 3
# samples), and a delay a metro changes at run time.
psub_delfb1-libpd psub_delfb1-pdlang: golden/libpd/psub_delfb1.out
	exact $@ $^
	trace $@ $^

psub_delfb8-libpd psub_delfb8-pdlang: golden/libpd/psub_delfb8.out
	exact $@ $^
	trace $@ $^

psub_del0b1-libpd psub_del0b1-pdlang: golden/libpd/psub_del0b1.out
	exact $@ $^
	trace $@ $^

psub_del0a8-libpd psub_del0a8-pdlang: golden/libpd/psub_del0a8.out
	exact $@ $^
	trace $@ $^

psub_del3a1-libpd psub_del3a1-pdlang: golden/libpd/psub_del3a1.out
	exact $@ $^
	trace $@ $^

psub_del3a8-libpd psub_del3a8-pdlang: golden/libpd/psub_del3a8.out
	exact $@ $^
	trace $@ $^

psub_delwf1-libpd psub_delwf1-pdlang: golden/libpd/psub_delwf1.out
	exact $@ $^
	trace $@ $^

psub_delwf8-libpd psub_delwf8-pdlang: golden/libpd/psub_delwf8.out
	exact $@ $^
	trace $@ $^

psub_delmsg1-libpd psub_delmsg1-pdlang: golden/libpd/psub_delmsg1.out
	exact $@ $^
	trace $@ $^

# An exact `osc~` in the canvas: Pd rounds its 43-bit phase to 2^-32 cycles at the end of each perform
# (`src/d_osc.h` 121-125 at f009fd8d), once per N samples. A 20..120 Hz signal frequency through the `inlet~` at
# `block~ 1`, `8` and `32`, the constant `osc~ 1.1` (a step with bits below 2^-32 cycles, so the exact kernel in
# pdlang mode too) at `block~ 16`, a metro-driven frequency and a phase message at `block~ 4`, and the `block~ 64`
# control (one tick, as a plain canvas).
psub_osc1-libpd psub_osc1-pdlang: golden/libpd/psub_osc1.out
	exact $@ $^
	trace $@ $^

psub_osc8-libpd psub_osc8-pdlang: golden/libpd/psub_osc8.out
	exact $@ $^
	trace $@ $^

psub_osc16c-libpd psub_osc16c-pdlang: golden/libpd/psub_osc16c.out
	exact $@ $^
	trace $@ $^

psub_osc32-libpd psub_osc32-pdlang: golden/libpd/psub_osc32.out
	exact $@ $^
	trace $@ $^

psub_oscmsg4-libpd psub_oscmsg4-pdlang: golden/libpd/psub_oscmsg4.out
	exact $@ $^
	trace $@ $^

psub_osc64-libpd psub_osc64-pdlang: golden/libpd/psub_osc64.out
	exact $@ $^
	trace $@ $^

# A plain sub-patch (no `block~` of its own) inside the canvas: Pd gives it the canvas's block length N, so it runs inline
# at N. `osc~ 440 -> inlet~ -> [pd inner] (lop~ 3000) -> outlet~` at `block~ 32` and `block~ 8`; an exact `osc~` (its
# phase rounded every N samples) with `lop~` in the sub-patch at `block~ 8`; a `delread~` behind its `delwrite~` in the
# sub-patch (Pd's lag at x_n = 8); two levels of sub-patches at `block~ 4`; two instances of the abstraction
# `psubabs_lpd` (`lop~ $1`, a `$0` delay line) at `block~ 16`.
psub_nest32-libpd psub_nest32-pdlang: golden/libpd/psub_nest32.out
	exact $@ $^
	trace $@ $^

psub_nest8-libpd psub_nest8-pdlang: golden/libpd/psub_nest8.out
	exact $@ $^
	trace $@ $^

psub_nestosc8-libpd psub_nestosc8-pdlang: golden/libpd/psub_nestosc8.out
	exact $@ $^
	trace $@ $^

psub_nestdel8-libpd psub_nestdel8-pdlang: golden/libpd/psub_nestdel8.out
	exact $@ $^
	trace $@ $^

psub_nest2lv4-libpd psub_nest2lv4-pdlang: golden/libpd/psub_nest2lv4.out
	exact $@ $^
	trace $@ $^

psub_nestabs16-libpd psub_nestabs16-pdlang: golden/libpd/psub_nestabs16.out
	exact $@ $^
	trace $@ $^

# A canvas below one tick inside another (`block~ M` in `block~ N`, M < N < 64): Pd runs the inner canvas N / M times a
# run of the outer, so both lower inline, each object at its own canvas's block length. An exact `osc~` and `lop~` at
# `block~ 16` in `block~ 32`; an exact `osc~` and a `delread~` behind its `delwrite~` at `block~ 8` in `block~ 32`,
# with `lop~` in the outer canvas.
psub_nestb16-libpd psub_nestb16-pdlang: golden/libpd/psub_nestb16.out
	exact $@ $^
	trace $@ $^

psub_nestb8-libpd psub_nestb8-pdlang: golden/libpd/psub_nestb8.out
	exact $@ $^
	trace $@ $^
