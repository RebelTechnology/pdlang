# A nameless `[s]` on the run-time queue in libpd and pdlang mode, its name set by a constant `symbol` message and
# driven by a `metro` whose `[r pin]` has an in-patch sender (`[loadbang] -> [1( -> [s pin]`): it builds, as no name
# its cell can hold is `pin`. Each patch drives a `dac~`; each built row checks the audio and the trace vs libpd.

# `[r pin] -> [metro 100] -> [symbol foo( -> [t b s]` into the nameless `[s]` (right outlet its name, left a bang),
# `[r foo] -> [print bus]`.
pnsq_a_timer-libpd pnsq_a_timer-pdlang: golden/libpd/pnsq_a_timer.out
	exact $@ $^
	trace $@ $^

# The `metro` into `[t b b]`: `[symbol \\\$0-q(` into `[sel \\\$0-q]`, and `[symbol \\\$0-q(` through `[t b s]` as the
# nameless `[s]`'s name, then a bang into it, which `[r \\\$0-q]` prints.
pnsq_c_dollar-libpd pnsq_c_dollar-pdlang: golden/libpd/pnsq_c_dollar.out
	exact $@ $^
	trace $@ $^

# pnsq_a_timer with `[symbol pin(`: the send's bang reaches `[r pin]`, which starts the `metro` again before it has
# finished (in Pd a recursion without end), refused naming the send and the name.
pnsq_d_self-libpd pnsq_d_self-pdlang:
	refused $@ $^ 'the nameless `s` (object 4) can send to a name its right inlet stores, whose receive re-enters the loop: `pin`'

# pnsq_a_timer's patch with host events into `[r pin]`, whose `[s pin]` keeps it a host receiver beside the nameless
# `[s]`: a bang restarts the `metro`, a 0 stops it, a 1 starts it again.
pnsq_e_host-libpd pnsq_e_host-pdlang: golden/libpd/pnsq_e_host.out
	exact $@ $^
	trace $@ $^

# pnsq_e_host's shape plus `[r q] -> [print q]`, whose `[s q]` is fed only by a message box nothing triggers, so the
# host's bang and float are all it prints; then `pin` stops and restarts the `metro`.
pnsq_e_second-libpd pnsq_e_second-pdlang: golden/libpd/pnsq_e_second.out
	exact $@ $^
	trace $@ $^
