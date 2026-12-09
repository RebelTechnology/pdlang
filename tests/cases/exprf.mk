# Floats into `expr~` `$f` / `$i` inlets in libpd and pdlang mode (hvcc mode keeps its own expr~ rules): the
# expression reads the float last sent to the inlet as a scalar at each block, at any position of the expression,
# `$i` as its `long` (a `sig~` in front of the inlet: lower/sigexpr/inlets.rs; the scalar's value as control `expr`
# computes it: docs/DESIGN-parser.md, the expr~ section), at the root and in a `block~ 128` sub-patch; and a user's
# own `sig~` fed by floats in a `block~ 128` sub-patch. Each shape runs from a loadbang message (the static
# schedule, -2.6) and from a metro (the run-time queue: an [r pin] the host bangs at frame 0 starts it, the patch's
# .events file; a counter sends -2.6 .. 2.6 in steps of 0.65 every 7 ms).

# `$f2` in an `if` condition (left) and in a scalar subtree (right).
exf_a-libpd exf_a-pdlang: golden/libpd/exf_a.out
	exact $@ $^
	trace $@ $^

exf_a_m-libpd exf_a_m-pdlang: golden/libpd/exf_a_m.out
	exact $@ $^
	trace $@ $^

# `$f2` as a function argument (left) and as the operand of unary `-` and `!` (right).
exf_b-libpd exf_b-pdlang: golden/libpd/exf_b.out
	exact $@ $^
	trace $@ $^

exf_b_m-libpd exf_b_m-pdlang: golden/libpd/exf_b_m.out
	exact $@ $^
	trace $@ $^

# `$i2` in control expr's integer division and modulo (left); `cos($f2)` and an `if` with a `$f2` condition whose
# branches are a vector and a scalar, beside a vector (right).
exf_c-libpd exf_c-pdlang: golden/libpd/exf_c.out
	exact $@ $^
	trace $@ $^

exf_c_m-libpd exf_c_m-pdlang: golden/libpd/exf_c_m.out
	exact $@ $^
	trace $@ $^

# In a `block~ 128` sub-patch, the float from the sub-patch's control inlet: `$f2` in an `if` condition (left), in a
# scalar subtree, a function argument and as `$i2` (right).
exf_r-libpd exf_r-pdlang: golden/libpd/exf_r.out
	exact $@ $^
	trace $@ $^

exf_r_m-libpd exf_r_m-pdlang: golden/libpd/exf_r_m.out
	exact $@ $^
	trace $@ $^

# A user's `sig~` fed by floats inside a `block~ 128` sub-patch, into `*~`'s right inlet.
exf_rsig-libpd exf_rsig-pdlang: golden/libpd/exf_rsig.out
	exact $@ $^
	trace $@ $^

exf_rsig_m-libpd exf_rsig_m-pdlang: golden/libpd/exf_rsig_m.out
	exact $@ $^
	trace $@ $^

# The hvcc-mode refusal probe crates/pdlang-codegen/testdata/sigexpr/probes/p137_msginlet.pd, verbatim: `$v1 + $f2 *
# 10` (a `$f2` in a scalar subtree) fed 2 at load and 5 later from a `delay` chain, printed through `snapshot~`.
exf_p137-libpd exf_p137-pdlang: golden/libpd/exf_p137.out
	exact $@ $^
	trace $@ $^
