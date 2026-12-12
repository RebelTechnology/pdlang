# Pd's `int` (and `i`, the same class: src/x_connective.c:43-46 at f009fd8d, `pdint_float`) outputs
# `(t_float)(int64_t)f`, so a value in (-1, 0) gives +0, which Pd prints `0`. The pd modes expand `int` as hvcc's
# libs/pd/int.pd, whose `[__ceil]` of a value in (-1, 0) is -0, with a `[+ 0]` after the `[__ceil]` (expand.rs
# `int_tmpl`). `div` and `mod` beside them are Pd's integer division and modulo of the same values. C leaves the cast
# of a NaN or of a value outside int64's range undefined; the image's libpd (x86-64 `cvttss2si`) gives -2^63
# (printed -9.22337e+18), which the pd modes' template gives through a range test in front of it.

# The run-time queue: host floats into `[r x]` -> `[i]`, `[int]`, `[div 1]`, `[mod 3]`, each into a `[print]`. The
# values: (-1, 0), 0.5, -1.5, 0, -0, +-1e9.
pdint_q-libpd pdint_q-pdlang: golden/libpd/pdint_q.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: `[loadbang] -> [-0.5( -> [i] / [int] / [div 1]`.
pdint_l-libpd pdint_l-pdlang: golden/libpd/pdint_l.out
	exact $@ $^
	trace $@ $^

# Out of int64's range on the static loadbang schedule: `[1e+30, -1e+30, 9.3e+18, -9.3e+18, 123.7, -123.7(` -> `[i]`.
pdint_r_big-libpd pdint_r_big-pdlang: golden/libpd/pdint_r_big.out
	exact $@ $^
	trace $@ $^

# The same message box fed by `[metro 400]` (stopped at 500 ms), on the run-time queue.
pdint_s_bigq-libpd pdint_s_bigq-pdlang: golden/libpd/pdint_s_bigq.out
	exact $@ $^
	trace $@ $^

# A NaN (`[symbol nan(` -> `[f]`, Pd's `pdfloat_symbol`) through `[i]`'s float method, then `[send pqx(` into the
# same `[i]` (`pdint_send`) to `[r pqx]`, from a loadbang, on the static schedule.
pdint_t_nan-libpd pdint_t_nan-pdlang: golden/libpd/pdint_t_nan.out
	exact $@ $^
	trace $@ $^

# The same patch with `[r pin]` in place of the loadbang, banged by the host, on the run-time queue.
pdint_u_nanq-libpd pdint_u_nanq-pdlang: golden/libpd/pdint_u_nanq.out
	exact $@ $^
	trace $@ $^

# A NaN through `[i]` fed by `[metro 400]` (stopped at 500 ms), on the run-time queue.
pdint_v_nanm-libpd pdint_v_nanm-pdlang: golden/libpd/pdint_v_nanm.out
	exact $@ $^
	trace $@ $^
