# The float whose binary32 bits are hvcc's hash of "symbol" (0x06D60E6E, printed 8.05191e-35) and a lone `symbol`
# message into `del`, `sel`, `route` and `swap`, in libpd and pdlang mode (Pd 0.56-5 at f009fd8d). hvcc's
# `__switchcase` switches on element 1 when element 0 hashes to "symbol", so a float with those bits reads past the
# end of a one-element message; Pd reads a float as a float: `del` sets the delay and schedules it (src/x_time.c
# `delay_float`), `sel` compares floats (a symbol argument sends a float to the reject outlet), `route` goes by the
# first atom's type (src/x_connective.c `route_list`), `swap` stores the float and bangs. A lone `symbol` message is
# the empty symbol (src/m_class.c `pd_typedmess`): `sel` sends it out of the reject outlet, `route` rejects it, and
# `del` / `swap`, with no symbol, list or anything method, post `<class>: no method for 'symbol'` and send nothing
# (`pd_defaultsymbol`, `pd_defaultanything`), so `symbol stop` does not stop a `del`. The trace holds a post as an
# `error:` line. Each patch drives a `dac~`; each row checks the audio and the trace vs libpd.

# The float into each class, on the static loadbang schedule.
psh_a_float-libpd psh_a_float-pdlang: golden/libpd/psh_a_float.out
	exact $@ $^
	trace $@ $^

# A lone `symbol` into each class, on the static loadbang schedule.
psh_b_sym-libpd psh_b_sym-pdlang: golden/libpd/psh_b_sym.out
	exact $@ $^
	trace $@ $^

# `del 10` armed by `5`, then `symbol stop`: the delay still fires.
psh_c_stop-libpd psh_c_stop-pdlang: golden/libpd/psh_c_stop.out
	exact $@ $^
	trace $@ $^

# All of the above on the run-time queue: a host `pin` starts a `metro 400`, whose ticks send each message.
psh_d_queue-libpd psh_d_queue-pdlang: golden/libpd/psh_d_queue.out
	exact $@ $^
	trace $@ $^
