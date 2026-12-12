# A message box's `$k` in libpd and pdlang mode, vs Pd 0.56 (src/ at f009fd8d): `message_symbol`, `message_list`
# and `message_anything` (src/g_text.c) hand `binbuf_eval` the incoming message's atoms without its selector, and
# `message_bang` none, so `$1` of a `symbol foo`, `list foo` or `foo 7` message is `foo`, `foo` and `7`, and a bare
# `foo` has no `$1` (Pd posts `$1: argument number out of range` and reads 0). Each patch feeds one source into
# `[list \$1 b(` -> `[print o]` from a `[loadbang]` through a `[del 2]` (the timed path, or the static schedule
# where it folds the patch) or a `[metro 500]` (the run-time queue), and drives an `osc~ 440` into the `dac~`; each
# row checks the audio and the trace in libpd and pdlang mode vs libpd.

# `[symbol foo(`, after the `del` (`o: list foo b`).
psdl_symmsg-libpd psdl_symmsg-pdlang: golden/libpd/psdl_symmsg.out
	exact $@ $^
	trace $@ $^

# A `[symbol foo]` object, after the `del` (`o: list foo b`).
psdl_symobj-libpd psdl_symobj-pdlang: golden/libpd/psdl_symobj.out
	exact $@ $^
	trace $@ $^

# `[list foo(`, after the `del` (`o: list foo b`).
psdl_listsrc-libpd psdl_listsrc-pdlang: golden/libpd/psdl_listsrc.out
	exact $@ $^
	trace $@ $^

# `[foo 7(`, after the `del` (`o: 7 b`).
psdl_any7-libpd psdl_any7-pdlang: golden/libpd/psdl_any7.out
	exact $@ $^
	trace $@ $^

# `[foo(`, after the `del`: Pd's out-of-range post, then `o: 0 b`.
psdl_any-libpd psdl_any-pdlang: golden/libpd/psdl_any.out
	exact $@ $^
	trace $@ $^

# A `[symbol foo]` object into `[list \$1 a\\\;b(`, after the `del` (`o: list foo a\;b`).
psdl_dolheld-libpd psdl_dolheld-pdlang: golden/libpd/psdl_dolheld.out
	exact $@ $^
	trace $@ $^

# `[symbol foo(` and `[symbol bar(` into `[pack s s]`, after the `del` (`o: list foo b`).
psdl_pack-libpd psdl_pack-pdlang: golden/libpd/psdl_pack.out
	exact $@ $^
	trace $@ $^

# `[symbol foo(` into `[list append bar]`, after the `del` (`o: list foo b`).
psdl_lapp-libpd psdl_lapp-pdlang: golden/libpd/psdl_lapp.out
	exact $@ $^
	trace $@ $^

# `[foo 7(` out of `[route x]`'s reject outlet, after the `del` (`o: 7 b`).
psdl_route-libpd psdl_route-pdlang: golden/libpd/psdl_route.out
	exact $@ $^
	trace $@ $^

# `[foo 7(` through `[t a]`, after the `del` (`o: 7 b`).
psdl_tany-libpd psdl_tany-pdlang: golden/libpd/psdl_tany.out
	exact $@ $^
	trace $@ $^

# `[list foo 7(` through `[t a]`, after the `del` (`o: list foo b`).
psdl_tlist-libpd psdl_tlist-pdlang: golden/libpd/psdl_tlist.out
	exact $@ $^
	trace $@ $^

# `[list foo bar(` out of `[unpack s s]`'s left outlet, after the `del` (`o: list foo b`).
psdl_unpack-libpd psdl_unpack-pdlang: golden/libpd/psdl_unpack.out
	exact $@ $^
	trace $@ $^

# `[list foo 7(` through `[list trim]` (the message `foo 7`), after the `del` (`o: 7 b`).
psdl_ltrim-libpd psdl_ltrim-pdlang: golden/libpd/psdl_ltrim.out
	exact $@ $^
	trace $@ $^

# The seven sources above (pack, list append, route reject, `t a` of `foo 7` and of `list foo 7`, unpack, list trim)
# from one `[t b b b b b b b]` after the `del`, each into its own `[list \$1 b(` and print: the static schedule.
psdl_prodt-libpd psdl_prodt-pdlang: golden/libpd/psdl_prodt.out
	exact $@ $^
	trace $@ $^

# The same seven sources every `metro` tick: the run-time queue.
psdl_prodq-libpd psdl_prodq-pdlang: golden/libpd/psdl_prodq.out
	exact $@ $^
	trace $@ $^

# `[symbol foo]` every `metro` tick (`o: list foo b`).
psdl_symq-libpd psdl_symq-pdlang: golden/libpd/psdl_symq.out
	exact $@ $^
	trace $@ $^

# `[list foo(` every `metro` tick (`o: list foo b`).
psdl_listq-libpd psdl_listq-pdlang: golden/libpd/psdl_listq.out
	exact $@ $^
	trace $@ $^

# `[foo 7(` every `metro` tick (`o: 7 b`).
psdl_any7q-libpd psdl_any7q-pdlang: golden/libpd/psdl_any7q.out
	exact $@ $^
	trace $@ $^

# `[foo(` every `metro` tick: Pd's out-of-range post, then `o: 0 b`.
psdl_anyq-libpd psdl_anyq-pdlang: golden/libpd/psdl_anyq.out
	exact $@ $^
	trace $@ $^

# A run-time count: `[metro 500] -> [f] x [+ 1] -> [foo \$1(` (`o: 0 b`, `o: 1 b`, ...).
psdl_anyrt-libpd psdl_anyrt-pdlang: golden/libpd/psdl_anyrt.out
	exact $@ $^
	trace $@ $^
