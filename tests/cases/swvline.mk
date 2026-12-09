# `vline~`, and a `delwrite~` with its `delread~`s, inside a `switch~` canvas that does not reblock (lower/switch.rs,
# docs/DESIGN-control-runtime.md section "switch~"), in libpd and pdlang mode vs libpd. Each patch's canvas holds an
# `[inlet] -> [switch~]`; it is switched on at load and off and on again by `del` bangs. Pd's `vline~` stores its
# segments by logical time whether or not its canvas runs, and only its perform, skipped while the canvas is off,
# reads them: its value and slope freeze while off, and the first tick on takes each segment whose start passed and
# ends a ramp at its scheduled time. Pd's `delwrite~` and a `delread~` of its canvas are skipped while it is off: the
# line's write phase and buffer hold, and the first tick on reads on as if the off span had not been. Same row form as
# signal.mk: each row checks the audio and the print trace.

# A 500 ms `vline~` ramp from load, frozen from 100 ms to 300 ms; it still ends at 500 ms.
swv_a_ramp-libpd swv_a_ramp-pdlang: golden/libpd/swv_a_ramp.out
	exact $@ $^
	trace $@ $^

# A delayed segment sent while off (`[0.6 200 50(` at 150 ms, from 200 ms): the first tick on, at 300 ms, takes it
# from the value the earlier ramp left.
swv_b_target-libpd swv_b_target-pdlang: golden/libpd/swv_b_target.out
	exact $@ $^
	trace $@ $^

# The messages on the run-time queue (the dels start from the host's `pin`): a ramp, a `stop`, a delayed segment and
# a jump, each sent while off, and a delayed segment sent while on.
swv_c_queue-libpd swv_c_queue-pdlang: golden/libpd/swv_c_queue.out
	exact $@ $^
	trace $@ $^

# `osc~ -> delwrite~` and a `delread~ -> outlet~` of the line in the switched canvas: the line holds while off.
swv_d_delay-libpd swv_d_delay-pdlang: golden/libpd/swv_d_delay.out
	exact $@ $^
	trace $@ $^

# A feedback line in the switched canvas, fed through its `inlet~` by a root `osc~`: the `delread~` feeds both the
# writer's input and the canvas's `outlet~`.
swv_e_feedback-libpd swv_e_feedback-pdlang: golden/libpd/swv_e_feedback.out
	exact $@ $^
	trace $@ $^

# A root `delwrite~` read by a `delread~` of the switched canvas: the line runs on while the canvas is off, and the
# first tick on reads its current block.
swv_f_readin-libpd swv_f_readin-pdlang: golden/libpd/swv_f_readin.out
	exact $@ $^
	trace $@ $^
