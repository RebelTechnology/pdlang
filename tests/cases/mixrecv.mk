# A receive name that both a message a filter coefficient's inlet has no method for (`set`, `clear`) and floats
# reach, in the shapes beyond one receive with one edge, in libpd and pdlang mode. Pd's `[r NAME]` hands each message on
# unchanged (`receive_anything`, src/x_connective.c at f009fd8d): into `lop~`'s signal cutoff or `hip~`'s float cutoff
# the message posts `error: inlet: expected '<type>' but got '<sel>'` (`inlet_wrong`, src/m_obj.c) and changes nothing,
# each float sets the cutoff, and every other target of the receive gets every message. Each row: `[r pin]` ->
# `[delay 1]` -> `[t b b]` sends the wrong message box, then the second box, each into its own `[s lx]`, and fires the
# run-time queue (each row's `.events` sends `pin`) unless the row says otherwise; `osc~ 330` through the filter to
# `*~ 0.1` -> `dac~`. Every row is `exact` and its print trace (the posts included) line-exact vs libpd. hvcc mode has
# no row here.

# On the root canvas: the receive also feeds a `[print R]`; two receives of the name, one into lop~'s cutoff, one
# into hip~'s (Pd calls the later-created first); `set` and `clear` (two selectors, no float) into hip~'s cutoff.
mxrv_other-libpd mxrv_other-pdlang: golden/libpd/mxrv_other.out
	exact $@ $^
	trace $@ $^

mxrv_twor-libpd mxrv_twor-pdlang: golden/libpd/mxrv_twor.out
	exact $@ $^
	trace $@ $^

mxrv_twosel-libpd mxrv_twosel-pdlang: golden/libpd/mxrv_twosel.out
	exact $@ $^
	trace $@ $^

# Inside a `block~ 128` sub-patch: the receive and lop~ (a `set` and a float; on the queue and, from a loadbang, on
# the static schedule), the receive and hip~ (a `set` and a float), and `set` and `clear` into hip~.
mxrv_regq-libpd mxrv_regq-pdlang: golden/libpd/mxrv_regq.out
	exact $@ $^
	trace $@ $^

mxrv_regst-libpd mxrv_regst-pdlang: golden/libpd/mxrv_regst.out
	exact $@ $^
	trace $@ $^

mxrv_reghip-libpd mxrv_reghip-pdlang: golden/libpd/mxrv_reghip.out
	exact $@ $^
	trace $@ $^

mxrv_twoselreg-libpd mxrv_twoselreg-pdlang: golden/libpd/mxrv_twoselreg.out
	exact $@ $^
	trace $@ $^
