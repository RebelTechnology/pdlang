# Synchronous message loops (docs/DESIGN-control-runtime.md section 100): a box whose output reaches it again within
# one message, as Pd's nested method calls. In hvcc mode `poly` is hvcc's own abstraction (libs/pd/poly.pd), whose
# voice search is a counted loop (`pd count`) that outputs from inside its body; the run-time queue builds it as a
# loop statement, and the pending-slot bound accepts it when each delay the body schedules is re-armed (a `clear`
# before its bang) and each `line~` it reaches only replaces its ramp (the one-slot rule, `bounds.rs`). The pd modes
# lower vanilla `poly` with no loop.
#
# The patches: shape F of section 100.1, `[poly 4 1]` with stealing into a `[pack]` printed, its voice numbers routed
# into a `[del 5]` (msgloop-poly, a float into the delay's left inlet sets its time and starts it), into a `line~`
# that sets an `osc~`'s level (msgloop-polyline), or into nothing (msgloop-polybare), driven by host notes and
# velocities into `[r nn]` / `[r vel]`. The `-hvcc` rows are judged against hvcc's own C (golden/hvcc/), the `-libpd`
# / `-pdlang` rows against libpd; every row is exact, trace line-exact.

msgloop-poly-hvcc: golden/hvcc/msgloop-poly.out
	exact $@ $^
	trace $@ $^

msgloop-poly-libpd msgloop-poly-pdlang: golden/libpd/msgloop-poly.out
	exact $@ $^
	trace $@ $^

msgloop-polyline-hvcc: golden/hvcc/msgloop-polyline.out
	exact $@ $^
	trace $@ $^

msgloop-polyline-libpd msgloop-polyline-pdlang: golden/libpd/msgloop-polyline.out
	exact $@ $^
	trace $@ $^

msgloop-polybare-hvcc: golden/hvcc/msgloop-polybare.out
	exact $@ $^
	trace $@ $^

msgloop-polybare-libpd msgloop-polybare-pdlang: golden/libpd/msgloop-polybare.out
	exact $@ $^
	trace $@ $^

# Shape E of section 100.1 (PolySequer's step sequencer): a bang into `[r go]` fills an 8-point table with
# `[random 2]` through a counted `until` (`[8(` -> `until` -> `i` / `+ 1`, reset by a `[0(`), whose body writes the
# counter, `random`'s seed and the table, while `[r ck]` starts a `[metro 10]` into a `[pipe 35]` that keeps
# messages pending; host floats into `[r rd @hv_param 0 7 0]` read the table back. The timing rules see the cells the
# loop writes as unknown, and the pipe's bound reads none of them, so the pd modes build it as without the loop.
# hvcc mode refuses the patch (the `until` unrolled past the queue's depth), so it has no `-hvcc` row.

msgloop-until8-libpd msgloop-until8-pdlang: golden/libpd/msgloop-until8.out
	exact $@ $^
	trace $@ $^
