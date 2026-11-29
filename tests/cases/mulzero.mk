# A `*~` whose k is 0 with nothing connected to its right inlet (`[*~]`, `[*~ 0]`, `[*~ foo]`). hvcc deletes such a box
# with its connections and hvcc mode refuses every consumer but a `dac~` and a binop's right inlet; vanilla Pd keeps it
# and outputs `x * 0`, which libpd and pdlang mode compute. Each patch feeds the `*~` from an oscillator, a `sig~`
# or an `exp~` that overflows to +inf (inf * 0 is NaN), and prints once at load; each row checks the audio and the
# print trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# Into the left inlet of a `*~ 0.5` (`[*~]`, `[*~ foo]`, a `sig~ -1` source: -0, and an inf source: NaN).
pmz_a-libpd pmz_a-pdlang: golden/libpd/pmz_a.out
	exact $@ $^
	trace $@ $^

pmz_g-libpd pmz_g-pdlang: golden/libpd/pmz_g.out
	exact $@ $^
	trace $@ $^

pmz_neg-libpd pmz_neg-pdlang: golden/libpd/pmz_neg.out
	exact $@ $^
	trace $@ $^

pmz_inf-libpd pmz_inf-pdlang: golden/libpd/pmz_inf.out
	exact $@ $^
	trace $@ $^

# Into the left inlet of a `+~ 0.25`, a `lop~ 1000` (`[*~ 0]`) and a `delwrite~`, and beside the oscillator in a fan-in
# into one `dac~` inlet.
pmz_b-libpd pmz_b-pdlang: golden/libpd/pmz_b.out
	exact $@ $^
	trace $@ $^

pmz_d-libpd pmz_d-pdlang: golden/libpd/pmz_d.out
	exact $@ $^
	trace $@ $^

pmz_f-libpd pmz_f-pdlang: golden/libpd/pmz_f.out
	exact $@ $^
	trace $@ $^

pmz_h-libpd pmz_h-pdlang: golden/libpd/pmz_h.out
	exact $@ $^
	trace $@ $^
