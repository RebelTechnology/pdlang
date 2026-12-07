# A message box's `$k` past the atoms of the message it receives, in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "Message-box atoms"): Pd's `binbuf_eval` (src/m_binbuf.c, case A_DOLLAR, ~722-737
# at f009fd8d) posts `error: $k: argument number out of range` for each such atom, in the message's order, uses the
# float 0 for it, and sends the message. Each patch plays an `osc~` tone; each row checks the audio and the trace
# (which holds Pd's post) in libpd and pdlang mode vs libpd. hvcc mode keeps its refusal: hvcc stops its run there.

# At load: `[1(` into `[$2(` posts for `$2`, then prints `a: 0`.
pmr_a_load-libpd pmr_a_load-pdlang: golden/libpd/pmr_a_load.out
	exact $@ $^
	trace $@ $^

# A `,` box: `[5(` into `[$1, $2 7(` prints `b: 5`, posts for `$2`, then prints `b: 0 7` (each part is built, posted
# for and sent in turn).
pmr_b_seq-libpd pmr_b_seq-pdlang: golden/libpd/pmr_b_seq.out
	exact $@ $^
	trace $@ $^

# Two atoms past a 1-atom message: `[1(` into `[foo $1 $3 $2(` posts for `$3`, then `$2`, then prints `c: foo 1 0 0`.
pmr_c_two-libpd pmr_c_two-pdlang: golden/libpd/pmr_c_two.out
	exact $@ $^
	trace $@ $^

# Del-timed: 100 ms after load, `[1(` into `[$2 9(` posts for `$2`, then prints `d: 0 9`.
pmr_d_del-libpd pmr_d_del-pdlang: golden/libpd/pmr_d_del.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: each bang of a `metro 300` into `[1(` then `[$1 $2(` (posts for `$2`, prints `e: 1 0`), and
# straight into `[$1(` (a bang has no atoms: posts for `$1`, prints `f: 0`).
pmr_e_queue-libpd pmr_e_queue-pdlang: golden/libpd/pmr_e_queue.out
	exact $@ $^
	trace $@ $^

# hvcc mode: refused with hvcc's reason.
pmr_a_load-hvcc:
	refused $@ $^ '`msg` (object 2): `$$2` beyond the incoming 1-atom message (hvcc stops its run there)'
