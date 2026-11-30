# `max~` / `min~` / `clip~` in the pd modes (docs/DESIGN-compat.md `minmax-nm`). libpd mode keeps Pd's compare and
# select (`src/d_arithmetic.c` max_perform `f > g ? f : g`, `src/d_math.c` CLIP_DO, as libpd's -ffast-math objects
# order them): a NaN or a signed zero into each of them, both operand orders of `max~` / `min~`, `clip~` with its
# bounds in order and out of order, is Pd's value bit for bit, printed through `snapshot~` and heard on `dac~`.
# pdlang mode marks those compares and selects `nnan nsz` (the target's own min / max), so its value for a NaN or a
# signed zero is not Pd's to the bit and those rows run in libpd mode only; ordinary inputs are exact in both pd modes:
# two signals and a scalar, `clip~` with constant bounds in and out of order, folded into the arithmetic after it
# (`*~ -1` -> `+~ 1`, Wavefolder's shape), and bounds set by messages.

# A NaN (inf - inf) into `max~`'s right inlet beside an `osc~`, then into its left inlet.
pmx_a_max_nan-libpd: golden/libpd/pmx_a_max_nan.out
	exact $@ $^
	trace $@ $^

# +0 and -0 into `max~`, both orders.
pmx_b_max_zeros-libpd: golden/libpd/pmx_b_max_zeros.out
	exact $@ $^
	trace $@ $^

# A NaN into `min~`'s right inlet beside an `osc~`, then into its left inlet.
pmx_c_min_nan-libpd: golden/libpd/pmx_c_min_nan.out
	exact $@ $^
	trace $@ $^

# +0 and -0 into `min~`, both orders.
pmx_d_min_zeros-libpd: golden/libpd/pmx_d_min_zeros.out
	exact $@ $^
	trace $@ $^

# A NaN into `clip~ -0.5 0.5` and into `clip~ 0.5 -0.25` (bounds out of order).
pmx_e_clip_nan-libpd: golden/libpd/pmx_e_clip_nan.out
	exact $@ $^
	trace $@ $^

# -0 into `clip~ 0 1` (at the lower bound) and `clip~ -1 0` (at the upper bound).
pmx_f_clip_zeros-libpd: golden/libpd/pmx_f_clip_zeros.out
	exact $@ $^
	trace $@ $^

# Two `osc~` into `max~` and `min~` in either order, `max~ 0.25` and `min~ -0.25`.
pmx_g_minmax_ord-libpd pmx_g_minmax_ord-pdlang: golden/libpd/pmx_g_minmax_ord.out
	exact $@ $^
	trace $@ $^

# `clip~ -1 1`, `clip~ 1 100` and `clip~ -100 -1` of `osc~ 220 -> *~ 3`, the last two into `*~ -1` -> `+~ 1` / `-~ 1`,
# and `clip~ 0.5 -0.25` (out of order) of the `osc~`.
pmx_h_clip_ord-libpd pmx_h_clip_ord-pdlang: golden/libpd/pmx_h_clip_ord.out
	exact $@ $^
	trace $@ $^

# `clip~ -1 1` with its bounds set at load by messages, in order (-0.3, 0.6) and out of order (0.4, -0.2).
pmx_i_clip_msg-libpd pmx_i_clip_msg-pdlang: golden/libpd/pmx_i_clip_msg.out
	exact $@ $^
	trace $@ $^
