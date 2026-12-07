# A bang into a message box, in libpd and pdlang mode (docs/DESIGN-control-runtime.md, "Message-box atoms"): Pd's
# `message_bang` (src/g_text.c) calls `binbuf_eval` with no atoms, so each `$k` of the box is past the message
# (src/m_binbuf.c, case A_DOLLAR): Pd posts `error: $k: argument number out of range`, uses the float 0 and sends the
# message. Each patch plays an `osc~` tone; each row checks the audio and the trace (which holds Pd's posts) in libpd
# and pdlang mode vs libpd. hvcc mode reads the bang as its message's one atom.

# At load: a loadbang's bang into `[$1 5(` posts for `$1`, then prints `a: 0 5`.
pbm_a_load-libpd pbm_a_load-pdlang: golden/libpd/pbm_a_load.out
	exact $@ $^
	trace $@ $^

# Del-timed: 100 ms after load, a `del`'s bang into `[$1(` posts for `$1`, then prints `b: 0`.
pbm_b_del-libpd pbm_b_del-pdlang: golden/libpd/pbm_b_del.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: each bang of a `metro 300` (started at load, restarted by the host's `pin` bang) into
# `[foo $1 $2(` posts for `$1`, then `$2`, then prints `c: foo 0 0`.
pbm_c_queue-libpd pbm_c_queue-pdlang: golden/libpd/pbm_c_queue.out
	exact $@ $^
	trace $@ $^

# A `;` box: a loadbang's bang into `[; x $1 7(` posts for `$1`, then sends `0 7` to `[r x]`: `d: 0 7`.
pbm_d_semi-libpd pbm_d_semi-pdlang: golden/libpd/pbm_d_semi.out
	exact $@ $^
	trace $@ $^

# A `;` box on the run-time queue: each metro bang into `[; x $1, $2 3(` posts for `$1` and sends `0`, then posts for
# `$2` and sends `0 3` (each message is built, posted for and sent in turn).
pbm_e_semiq-libpd pbm_e_semiq-pdlang: golden/libpd/pbm_e_semiq.out
	exact $@ $^
	trace $@ $^

# A `;` target `$1`: a metro bang into `[; $1 5(` has no atom to name the target (Pd posts `$1: not enough
# arguments supplied` and skips the part); refused by name.
pbm_f_dest-libpd pbm_f_dest-pdlang:
	refused $@ $^ 'a message box `;` target `$$k` whose argument is not a symbol, or past the incoming message'"'"'s atoms'

# hvcc mode: the bang is a 1-atom message, so `$2` is past it, refused with hvcc's reason.
pbm_c_queue-hvcc:
	refused $@ $^ '`msg` (object 3): `$$2` beyond the incoming 1-atom message (hvcc stops its run there)'
