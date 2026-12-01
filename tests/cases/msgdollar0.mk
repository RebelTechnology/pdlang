# A message box's `$0` in libpd and pdlang mode (docs/DESIGN-control-runtime.md, "Message-box atoms"): Pd evaluates
# the box with `binbuf_eval`, which sets a whole `$0` to `canvas_getdollarzero()` (src/m_binbuf.c ~724-726 at
# f009fd8d) and realises a dollar symbol's `$0` from the same value (`binbuf_realizedollsym`'s `dollarnull`, ~539);
# no canvas is current when a message box fires, so that value is 0 (src/g_canvas.c ~273-280). Each patch plays an
# `osc~` tone; each row checks the audio and the trace in libpd and pdlang mode vs libpd. hvcc mode keeps its refusal
# (tests/cases/hvrefused.mk, h13_dollar0-hvcc). Same row form as dollsym.mk.

# At load: `[$0 7(` prints `b: 0 7`, `[symbol $0-x(` prints `c: symbol 0-x`, `[$0(` into `[f]` prints `a: 0`.
pmd0_a_load-libpd pmd0_a_load-pdlang: golden/libpd/pmd0_a_load.out
	exact $@ $^
	trace $@ $^

# Dollar symbols mixing `$0` and `$1` realised from the message `7`: `[foo $0-$1 pre$0 $1-$0(` prints
# `d: foo 0-7 pre0 7-0`.
pmd0_b_dollsym-libpd pmd0_b_dollsym-pdlang: golden/libpd/pmd0_b_dollsym.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: a `metro 300`'s bangs into `[$0 7(` and `[symbol $0-x(`.
pmd0_c_queue-libpd pmd0_c_queue-pdlang: golden/libpd/pmd0_c_queue.out
	exact $@ $^
	trace $@ $^

# A `;` destination `$0-r`: the message goes to `[r 0-r]`, not to the receive an object box's `$0-r` would name.
pmd0_d_dest-libpd pmd0_d_dest-pdlang: golden/libpd/pmd0_d_dest.out
	exact $@ $^
	trace $@ $^
