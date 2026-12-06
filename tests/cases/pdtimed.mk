# The static timed path's delay-time limits in libpd and pdlang mode (crates/pdlang-control/src/control/timed.rs,
# `timed_ms_ok_m`): two `del` bangs into one `del` put a patch on the timed path, whose table holds each message at
# its delivery sample. Pd's `delay` (src/x_time.c:73-87 at f009fd8d) keeps any time >= 0 as a double and
# `clock_delay` sets the clock at `systime + unit * delay` (src/m_sched.c:113-119), which `sched_tick` fires only
# once it is below the next tick's time (src/m_sched.c:370): an infinite time never fires, however often it is
# re-armed, and a later finite time re-arms it to fire. Each patch drives an `osc~` into both `dac~` channels.

# A `1e+39` message (a float overflow, +inf) into a `del`, then two bangs (the inf time kept), then a `7` message
# (re-armed to fire 7 ms later): only the prints before and the `7`'s bang reach the trace.
pdtimed_delinfmsg-libpd pdtimed_delinfmsg-pdlang: golden/libpd/pdtimed_delinfmsg.out
	exact $@ $^
	trace $@ $^

# The same with the `del`'s creation time `1e+39`: its two bangs never fire, the `7` fires 7 ms later.
pdtimed_delinfarg-libpd pdtimed_delinfarg-pdlang: golden/libpd/pdtimed_delinfarg.out
	exact $@ $^
	trace $@ $^

# A timed message 30000000 ms after a `del` bang: Pd fires it after about 8.3 hours; the static timed table's
# delivery samples are 32-bit, so a timestamp that can reach 2^32 samples (at 192 kHz) is refused with that reason.
pdtimed_tsbound-libpd pdtimed_tsbound-pdlang:
	refused $@ $^ 'a timed message whose timestamp can reach 2^32 samples is not supported (Pd'"'"'s clock has no such bound, but the static timed table'"'"'s 32-bit sample timestamps wrap there, about 6.2 hours at 192 kHz)'

# A `3 1e+39` list into a `pipe` (its delay +inf), then a bang: Pd keeps both messages pending, never due, but a
# `flush` would still send them (src/x_time.c:618-621), so the timed table, which holds only messages that fall
# due, refuses it.
pdtimed_pipeinf-libpd pdtimed_pipeinf-pdlang:
	refused $@ $^ 'an infinite `pipe` delay on the timed path is not supported (Pd keeps the message pending, never due, and a `flush` still sends it; the static timed table holds only messages that fall due)'
