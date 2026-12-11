# A send / receive name and a `sel` case holding a literal `$` in libpd and pdlang mode: the file text `\\\$0-rm-1`
# is Pd's plain symbol `$0-rm-1`, never expanded, and a run-time symbol of that text (a `makefilename` string) names
# the same receive. A dollar the load keeps as written (`\$2` past an abstraction's one argument) is the same symbol
# as its literal spelling. Each patch drives a `dac~` and runs from its loadbang; each row checks the audio and the
# trace in libpd and pdlang mode vs libpd.

# A `metro 100` counter through `mod 3` into `[makefilename \\\$0-rm-%d]`, through `[t b s]` as a nameless `[s]`'s
# name to `[r \\\$0-rm-1]` and `[r \\\$0-rm-2]`, and into `[sel \\\$0-rm-1 \\\$0-rm-2]`: the run-time queue.
pdrv_a_queue-libpd pdrv_a_queue-pdlang: golden/libpd/pdrv_a_queue.out
	exact $@ $^
	trace $@ $^

# A loadbang into `[s \\\$0-rm-1]`, `[r \\\$0-rm-1]` printed: a constant literal-`$` send on the static schedule.
pdrv_b_const-libpd pdrv_b_const-pdlang: golden/libpd/pdrv_b_const.out
	exact $@ $^
	trace $@ $^

# The counter into `[makefilename x-%d]`, and the metro into a constant `[symbol x-1]`, each through `[t b s]` as a
# nameless `[s]`'s name to `[r x-1]` and `[r x-2]`.
pdrv_c_nameless-libpd pdrv_c_nameless-pdlang: golden/libpd/pdrv_c_nameless.out
	exact $@ $^
	trace $@ $^

# A loadbang into `[pdrv_ab a]`, whose `[s \$1-\$2]` and `[r \$1-\$2]` are the name `a-$2` (its `\$2` past the one
# argument stays as written), and the root's `[r a-\\\$2]`, each printed: one bus.
pdrv_d_kept-libpd pdrv_d_kept-pdlang: golden/libpd/pdrv_d_kept.out
	exact $@ $^
	trace $@ $^
