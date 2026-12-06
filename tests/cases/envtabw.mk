# An `env~` beside a message-driven `tabwrite~` in libpd and pdlang mode vs libpd. Such a patch builds on the run-time
# queue (the `tabwrite~` commands live in queue cells); the queue also runs each `env~`'s output, which Pd sends from a
# 0-delay clock its perform routine sets (src/d_ctl.c `env_tilde_perform`, `env_tilde_tick`), at the start of the next
# scheduler pass. Each row reads the table back to the right channel and checks the audio and the print trace.

# An `env~` -> print beside a metro-fed `tabwrite~`, both at the top level.
envtabw_root-libpd envtabw_root-pdlang: golden/libpd/envtabw_root.out
	exact $@ $^
	trace $@ $^

# rjlib's soundoutput.pd meter: two `env~` into a `moses 0` holding the peak, reset by a `del 1500`, in a sub-patch
# fed by `inlet~`s, beside a metro-fed `tabwrite~`.
envtabw_meter-libpd envtabw_meter-pdlang: golden/libpd/envtabw_meter.out
	exact $@ $^
	trace $@ $^

# An `env~` whose output reaches the `tabwrite~` (`> 80` -> `change` -> `sel 1` -> its bang), beside a metro.
envtabw_reach-libpd envtabw_reach-pdlang: golden/libpd/envtabw_reach.out
	exact $@ $^
	trace $@ $^

# The same path through a `send` and a `receive`, with no metro.
envtabw_send-libpd envtabw_send-pdlang: golden/libpd/envtabw_send.out
	exact $@ $^
	trace $@ $^

# Pd's clock order in one tick: each `env~` output stops the writer and a 12 ms metro starts it, each printed first.
# Where the two meet (12 ms, 108 ms, ...: the `env~` outputs every 8 ticks from tick 1, the metro every 9) libpd runs
# the `env~`'s stop before the metro's start, so that tick's write runs; the trace holds the order.
envtabw_order-libpd envtabw_order-pdlang: golden/libpd/envtabw_order.out
	exact $@ $^
	trace $@ $^

# An `env~` whose output reaches a `tabplay~` (its bang), with the done outlet printed.
envtabw_play-libpd envtabw_play-pdlang: golden/libpd/envtabw_play.out
	exact $@ $^
	trace $@ $^
