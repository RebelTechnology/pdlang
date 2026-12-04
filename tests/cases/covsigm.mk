# Message-box rows into the left inlet of signal classes whose methods change their state, for the behaviour coverage
# reading (docs/DESIGN-suite-legs.md section 6): `threshold~`'s `set` / `ft1`, `biquad~`'s `set` / `clear` / a list,
# `slop~`'s `set` and `noise~`'s `seed`, each at load and (but `threshold~`'s) from a `[delay]` the static schedule
# folds. Each row checks the audio and the trace in libpd and pdlang mode vs libpd. Left out, as pdlang refuses it:
# `delwrite~`'s `clear`.

# `threshold~ 0.9 5 -0.9 5` on an `osc~`: `set 0.3 20 -0.3 20` at load.
pcsm_a_thrset-libpd pcsm_a_thrset-pdlang: golden/libpd/pcsm_a_thrset.out
	exact $@ $^
	trace $@ $^

# `threshold~ 0.5 10 -0.5 10` on an `osc~`: `ft1 1` (the high state) at load.
pcsm_b_thrft1-libpd pcsm_b_thrft1-pdlang: golden/libpd/pcsm_b_thrft1.out
	exact $@ $^
	trace $@ $^

# Two `biquad~` on an `osc~`: `set 0.4 -0.2` (its two state words) at load and `clear` after 15 ms into one, `set 0.7`
# (the second word 0) after 25 ms into the other.
pcsm_c_bqset-libpd pcsm_c_bqset-pdlang: golden/libpd/pcsm_c_bqset.out
	exact $@ $^
	trace $@ $^

# `biquad~ 0 0 1 0 0` on an `osc~`: a stable coefficient list at load, an unstable one (Pd sets every coefficient
# to 0) after 20 ms.
pcsm_d_bqlist-libpd pcsm_d_bqlist-pdlang: golden/libpd/pcsm_d_bqlist.out
	exact $@ $^
	trace $@ $^

# `slop~ 50 0 0 0 0` on an `osc~`: `set 0.5` (its last output) at load, `set -0.25` after 20 ms.
pcsm_e_slop-libpd pcsm_e_slop-pdlang: golden/libpd/pcsm_e_slop.out
	exact $@ $^
	trace $@ $^

# `noise~`: `seed 5` at load, `seed 123` after 20 ms.
pcsm_f_noise-libpd pcsm_f_noise-pdlang: golden/libpd/pcsm_f_noise.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: `biquad~`'s `set` / `clear`, `slop~`'s `set` and `noise~`'s `seed` from a `[delay]` that an
# `[r pin]` restarts (its `.events` file).
pcsm_g_queue-libpd pcsm_g_queue-pdlang: golden/libpd/pcsm_g_queue.out
	exact $@ $^
	trace $@ $^
