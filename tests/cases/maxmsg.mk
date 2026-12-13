# `max~` / `min~` whose right inlet takes messages and no signal, in the pd modes. Pd reads that inlet as a scalar
# (with an argument a float inlet, without one an unconnected signal inlet, `src/d_arithmetic.c` `any_binop_dsp`) and
# runs its scalar routine, `l > k ? l : k` (`l < k ? l : k`), which libpd's -ffast-math objects order unlike the
# two-signal one: a NaN on the left gives the float, a signed zero the float's sign. libpd mode is Pd's value bit for
# bit on the static schedule, on the run-time queue (a `metro`) and in a reblocked canvas. pdlang mode's `minmax-nm`
# (docs/DESIGN-compat.md) gives up a NaN's and a signed zero's value, so those rows run in libpd mode only; ordinary
# floats crossing a signal are exact in both pd modes.

# `[max~ 0]` of a NaN (inf - inf) with 0.5 sent into its right inlet at load: 0.5, on the static schedule.
pmxm_a_max_nan-libpd: golden/libpd/pmxm_a_max_nan.out
	exact $@ $^
	trace $@ $^

# `[max~ 0]` and `[min~]` of `sig~ 0` with -0 sent into each right inlet at load, printed by a `metro`: -0 and -0.
pmxm_b_msg_zeros-libpd: golden/libpd/pmxm_b_msg_zeros.out
	exact $@ $^
	trace $@ $^

# `[min~ 0]` of a NaN with -0.5 sent into its right inlet at load: -0.5, on the static schedule.
pmxm_c_min_nan-libpd: golden/libpd/pmxm_c_min_nan.out
	exact $@ $^
	trace $@ $^

# `[max~]` and `[min~ 0.5]` of an `osc~ 220`, each right inlet taking a float every 50 ms from a counter
# (-0.875 .. 0.875) that crosses the `osc~`.
pmxm_d_msg_ord-libpd pmxm_d_msg_ord-pdlang: golden/libpd/pmxm_d_msg_ord.out
	exact $@ $^
	trace $@ $^

# A NaN into a canvas reblocked by `block~ 128` whose `[max~]` takes 0.5 at load and whose `[min~ 0]` takes -0.5 from
# a `metro`: 0.5 and -0.5.
pmxm_e_region_nan-libpd: golden/libpd/pmxm_e_region_nan.out
	exact $@ $^
	trace $@ $^
