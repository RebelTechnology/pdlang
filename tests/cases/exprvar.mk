# Vanilla Pd's `value` variables in a control `expr` (libpd and pdlang mode): a bare name reads the float its
# `value` boxes share (src/x_vexp_if.c `max_ex_var`, `value_getfloat`) and `NAME = e` stores into it
# (`max_ex_var_store`, `value_setfloat`; the result is `e`'s value and type). With no `value` box of the name Pd
# reads an int 0 and posts `error: expr: '<box text>'` and `error: no such var '<name>'` at each read; `sys_idx`
# is an int 0 in a control expr. A patch with a `value` box builds on the run-time control queue (one cell per
# name); one without folds on the static schedule. Each patch prints the exprs' outlets beside an `osc~` tone; a
# `_q` patch fires from its `[r pin]` (its `.events`), the others from their loadbang.
#
# - exvr_read, exvr_read_q: `[value foo]` set to 5, then `[expr foo]` / `[expr foo * 2]` banged.
# - exvr_vq: the value set to 5 and to 7 between two bangs of one `[expr foo]` (two `[v foo]` boxes, one cell).
# - exvr_novar: no `value` box: `foo + 1` (the two posts, 1), `(bar + 7) / 2` (int division of the int 0: 3),
#   `sys_idx + 1` (1, no post).
# - exvr_novar_q: `bar + foo` beside `[value foo]` (the posts for `bar`, 5), and `foo` read in an `if` branch.
# - exvr_store: `[expr foo = $f1 * 2; foo + 1]` fed 3: the last expression first (`foo + 1` reads 0: 1), then
#   the store (6), then `[value foo]` banged (6).
# - exvr_store_q: a float store (4.5), a two-expression box whose `foo * 2` reads it before its int store `7 / 2`,
#   then the value (3).
# - exvr_store_int_q: `foo = 7` stores the int 7 as a float, so `foo / 2` is float division (3.5).

exvr_read-libpd exvr_read-pdlang: golden/libpd/exvr_read.out
	exact $@ $^
	trace $@ $^

exvr_read_q-libpd exvr_read_q-pdlang: golden/libpd/exvr_read_q.out
	exact $@ $^
	trace $@ $^

exvr_vq-libpd exvr_vq-pdlang: golden/libpd/exvr_vq.out
	exact $@ $^
	trace $@ $^

exvr_novar-libpd exvr_novar-pdlang: golden/libpd/exvr_novar.out
	exact $@ $^
	trace $@ $^

exvr_novar_q-libpd exvr_novar_q-pdlang: golden/libpd/exvr_novar_q.out
	exact $@ $^
	trace $@ $^

exvr_store-libpd exvr_store-pdlang: golden/libpd/exvr_store.out
	exact $@ $^
	trace $@ $^

exvr_store_q-libpd exvr_store_q-pdlang: golden/libpd/exvr_store_q.out
	exact $@ $^
	trace $@ $^

exvr_store_int_q-libpd exvr_store_int_q-pdlang: golden/libpd/exvr_store_int_q.out
	exact $@ $^
	trace $@ $^
