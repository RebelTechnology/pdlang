# A `delwrite~` with no delay time, or with 0 or a negative one, in libpd and pdlang mode: Pd's shortest line. Pd's
# `delwrite~ <name> <ms>` defaults a missing ms to 0 (`A_DEFFLOAT`, src/d_delay.c:195-197 at f009fd8d), and
# `sigdelwrite_update` (src/d_delay.c:39-44) makes a line shorter than one sample one sample long, rounded up to 4 and
# lengthened by the block, so each reader's delay clamps to that line. Each patch writes an `osc~ 300` into the line
# and reads it with `delread~` at 0 and 5 ms (summed, left) and with a `vd~` at 3 ms (right), at the root or inside
# a `block~ 32` sub-patch; each row checks the audio and the trace vs libpd. hvcc mode keeps its refusals of the
# three forms (one row per text).

pdw0_noms-libpd pdw0_noms-pdlang: golden/libpd/pdw0_noms.out
	exact $@ $^
	trace $@ $^

pdw0_zero-libpd pdw0_zero-pdlang: golden/libpd/pdw0_zero.out
	exact $@ $^
	trace $@ $^

pdw0_neg-libpd pdw0_neg-pdlang: golden/libpd/pdw0_neg.out
	exact $@ $^
	trace $@ $^

pdw0_noms_b32-libpd pdw0_noms_b32-pdlang: golden/libpd/pdw0_noms_b32.out
	exact $@ $^
	trace $@ $^

pdw0_zero_b32-libpd pdw0_zero_b32-pdlang: golden/libpd/pdw0_zero_b32.out
	exact $@ $^
	trace $@ $^

pdw0_neg_b32-libpd pdw0_neg_b32-pdlang: golden/libpd/pdw0_neg_b32.out
	exact $@ $^
	trace $@ $^

pdw0_noms-hvcc:
	refused $@ $^ 'delwrite~ (object 1) has no delay time: `delwrite~ <name> <ms>` is required (hvcc'"'"'s defaults are not verified)'

pdw0_zero-hvcc:
	refused $@ $^ 'delwrite~ (object 1) delay time 0 ms must be a positive finite number (unverified otherwise)'

pdw0_neg-hvcc:
	refused $@ $^ 'delwrite~ (object 1) delay time -5 ms must be a positive finite number (unverified otherwise)'
