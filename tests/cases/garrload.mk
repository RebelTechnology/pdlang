# Pd's garray methods `resize`, `sinesum`, `cosinesum` and `normalize` (src/g_array.c at f009fd8d: garray_resize_long,
# garray_dofo, garray_normalize) sent to an `#X array` only at load, which libpd and pdlang mode fold into the table's
# size and points before the first tick (docs/DESIGN-block-unit.md, "A table resized at load"). Each patch reads the
# table with `phasor~ -> *~ N -> +~ 1 -> tabread4~` into both `dac~` channels, with an idle `[r pin]` and a `*~ 0`
# carrier; each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# `sinesum` at the table's folded size (8 + 3) and over a 2051-point table saved with points (four partials, the
# scalar sum); `cosinesum` (its first partial the DC term).
garrload_a_sine8-libpd garrload_a_sine8-pdlang: golden/libpd/garrload_a_sine8.out
	exact $@ $^
	trace $@ $^

garrload_b_sine2048-libpd garrload_b_sine2048-pdlang: golden/libpd/garrload_b_sine2048.out
	exact $@ $^
	trace $@ $^

garrload_c_cos-libpd garrload_c_cos-pdlang: golden/libpd/garrload_c_cos.out
	exact $@ $^
	trace $@ $^

# `sinesum` then `normalize 0.5` as two `;` parts of one box; `resize` then `sinesum` (Pd resizes to N + 3 again); a
# table that saves no points; `normalize` alone over saved points.
garrload_d_sinenorm-libpd garrload_d_sinenorm-pdlang: golden/libpd/garrload_d_sinenorm.out
	exact $@ $^
	trace $@ $^

garrload_e_resize-libpd garrload_e_resize-pdlang: golden/libpd/garrload_e_resize.out
	exact $@ $^
	trace $@ $^

garrload_f_nopoints-libpd garrload_f_nopoints-pdlang: golden/libpd/garrload_f_nopoints.out
	exact $@ $^
	trace $@ $^

garrload_g_normsaved-libpd garrload_g_normsaved-pdlang: golden/libpd/garrload_g_normsaved.out
	exact $@ $^
	trace $@ $^

# The static route's shape: a `[pd init]` loadbang into a `sinesum` box and a `normalize` box; one loadbang into a
# `normalize` box and, connected first, a `sinesum` box after it in the file (Pd's fan-out order is the connections').
garrload_h_subinit-libpd garrload_h_subinit-pdlang: golden/libpd/garrload_h_subinit.out
	exact $@ $^
	trace $@ $^

garrload_j_order-libpd garrload_j_order-pdlang: golden/libpd/garrload_j_order.out
	exact $@ $^
	trace $@ $^

# Seven partials: libpd sums partials 1-4 in two lanes with libmvec's `sin`, which the fold computes with glibc's.
garrload_i_many-libpd garrload_i_many-pdlang: golden/libpd/garrload_i_many.out
	exact $@ $^
	trace $@ $^
