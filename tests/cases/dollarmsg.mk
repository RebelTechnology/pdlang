# A message-box symbol holding a literal `$` in libpd and pdlang mode: the file text `\\\$0-q` is Pd's plain symbol
# `$0-q`, never expanded, on the run-time queue as in Pd: it prints as Pd prints it (`symbol \$0-q`), hits a
# literal-`$` `sel` case and names the bus of a nameless `[s]`. Each patch drives a `dac~` and runs from its
# loadbang; each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# A loadbang into `[t b b]`: `[symbol \\\$0-q(` into `[sel \\\$0-q]` and a `[print]`, then `[bang(` into
# `[s \\\$0-q]`, whose `[r \\\$0-q]` prints.
pdlm_a_sel-libpd pdlm_a_sel-pdlang: golden/libpd/pdlm_a_sel.out
	exact $@ $^
	trace $@ $^

# A `metro 100` into `[t b b]`: `[symbol \\\$0-q(` into `[sel \\\$0-q]`, and `[symbol \\\$0-q(` through `[t b s]` as
# a nameless `[s]`'s name, then a bang into it, which `[r \\\$0-q]` prints.
pdlm_b_nameless-libpd pdlm_b_nameless-pdlang: golden/libpd/pdlm_b_nameless.out
	exact $@ $^
	trace $@ $^

# A loadbang into `[symbol \\\$0-q(` into `[print m]`.
pdlm_c_print-libpd pdlm_c_print-pdlang: golden/libpd/pdlm_c_print.out
	exact $@ $^
	trace $@ $^

# A loadbang `[list x 3(` into `[symbol \\\$0-\$1 \$2(`, an atom that is also a message-time dollar (Pd's dollar
# symbol `$0-$1`, `0-x`), and into `[\\\$0-q \$1 a\\\$1(`, a literal-`$` selector, each into a `[print]`.
pdlm_d_dollsym-libpd pdlm_d_dollsym-pdlang: golden/libpd/pdlm_d_dollsym.out
	exact $@ $^
	trace $@ $^
