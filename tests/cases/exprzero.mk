# Control expr's max / min of a signed-zero tie, libpd and pdlang mode vs libpd (docs/DESIGN-parser.md section 3.7).
# Each patch sends `0 -0` and `-0 0` into `expr max($f1, $f2)` and `expr min($f1, $f2)` and prints the four results,
# beside an `osc~ 440` tone. pdlang computes Pd's C (`max` gives the right operand of a tie, `min` the left), the
# oracle's -ffast-math libpd.a its `maxss` / `minss` (the other operand), so each printed zero has the other sign:
# `exact` holds the audio, `trace-value ... 0` the prints by value, where -0 equals 0, and every time, label and order.

# pexz_static: one loadbang sends each pair once (the static loadbang schedule).
pexz_static-libpd pexz_static-pdlang: golden/libpd/pexz_static.out
	exact $@ $^
	trace-value $@ $^ 0

# pexz_queue: a `metro 100` sends each pair every 100 ms (the run-time queue).
pexz_queue-libpd pexz_queue-pdlang: golden/libpd/pexz_queue.out
	exact $@ $^
	trace-value $@ $^ 0
