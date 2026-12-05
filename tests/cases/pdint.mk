# Pd's `int` (and `i`, the same class: src/x_connective.c:43-46 at f009fd8d, `pdint_float`) outputs
# `(t_float)(int64_t)f`, so a value in (-1, 0) gives +0, which Pd prints `0`. The pd modes expand `int` as hvcc's
# libs/pd/int.pd, whose `[__ceil]` of a value in (-1, 0) is -0, with a `[+ 0]` after the `[__ceil]` (expand.rs
# `int_tmpl`). `div` and `mod` beside them are Pd's integer division and modulo of the same values.

# The run-time queue: host floats into `[r x]` -> `[i]`, `[int]`, `[div 1]`, `[mod 3]`, each into a `[print]`. The
# values: (-1, 0), 0.5, -1.5, 0, -0, +-1e9. Not +-inf: C leaves the `int64_t` cast of an out-of-range float undefined
# and the image's libpd (x86-64 `cvttss2si`) gives -9.22337e+18 for both, where the template keeps inf. Not nan:
# events.h's form takes no nan.
pdint_q-libpd pdint_q-pdlang: golden/libpd/pdint_q.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: `[loadbang] -> [-0.5( -> [i] / [int] / [div 1]`.
pdint_l-libpd pdint_l-pdlang: golden/libpd/pdint_l.out
	exact $@ $^
	trace $@ $^
