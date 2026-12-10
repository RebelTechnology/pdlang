# The signal -> control objects `snapshot~`, `env~` and `threshold~` inside a `switch~` sub-patch canvas that does
# not reblock (lower/switch.rs, docs/DESIGN-control-runtime.md section "switch~"), in libpd and pdlang mode vs libpd.
# Pd skips their perform while the canvas is off: a `snapshot~` keeps the last sample its last tick on stored and a
# bang still outputs it; an `env~`'s window sums and period count and a `threshold~`'s state and dead time freeze,
# and neither outputs, then goes on at the first tick on again as if no time had passed. Each canvas is on at the
# start, off from 100 ms to 300 ms. Same row form as signal.mk: each row checks the audio and the print trace.

# `[phasor~ 5] -> [snapshot~]` banged every 10 ms by a `metro` through an inlet: the value frozen while off, the bang
# still answered, the phasor~ resumed from its frozen phase.
swe_a_snap-libpd swe_a_snap-pdlang: golden/libpd/swe_a_snap.out
	exact $@ $^
	trace $@ $^

# `[osc~ 100] -> [env~ 256 128]`: no output while off, its sequence resumed where it stopped.
swe_b_env-libpd swe_b_env-pdlang: golden/libpd/swe_b_env.out
	exact $@ $^
	trace $@ $^

# `[phasor~ 5] -> [threshold~ 0.6 30 0.3 30]`: its crossings and dead time held while off.
swe_c_thr-libpd swe_c_thr-pdlang: golden/libpd/swe_c_thr.out
	exact $@ $^
	trace $@ $^

# A `snapshot~` and an `env~` in one canvas on the run-time queue (the `metro` and the `del`s start from the host's
# `pin`), switched on, off at 100 ms, on at 300 ms, off at 500 ms and on at 650 ms.
swe_d_queue-libpd swe_d_queue-pdlang: golden/libpd/swe_d_queue.out
	exact $@ $^
	trace $@ $^

# A `snapshot~` and an `env~` in one canvas switched by host floats into `[r sw] -> [f]`, some between two host
# blocks' starts (on, off at 100 ms, on at 300 ms, off at 500 ms, on at 625.33 ms).
swe_e_host-libpd swe_e_host-pdlang: golden/libpd/swe_e_host.out
	exact $@ $^
	trace $@ $^

# A `threshold~` switched by the same host floats.
swe_f_hostthr-libpd swe_f_hostthr-pdlang: golden/libpd/swe_f_hostthr.out
	exact $@ $^
	trace $@ $^
