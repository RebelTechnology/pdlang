# Message-box rows into the signal inlets of the unary signal classes, for the behaviour coverage reading
# (docs/DESIGN-suite-legs.md section 6): a float into the main inlet of a class with no signal connected there (Pd's
# `CLASS_MAINSIGNALIN` scalar, read as a constant signal), and the left-inlet methods `ft1` / `clear` of `hip~`,
# `lop~`, `osc~` and `phasor~`. Each row checks the audio and the trace in libpd and pdlang mode vs libpd; the
# `pcsi_g_queue` and `pcsi_h_qfilt` rows send them from a `[delay]` an `[r pin]` restarts (their `.events` files), on
# the run-time queue.

# A float at load into the main inlet of `cos~` `dbtopow~` `dbtorms~` `exp~` `wrap~` `ftom~` `mtof~` `powtodb~`
# `rmstodb~`.
pcsi_a_unary-libpd pcsi_a_unary-pdlang: golden/libpd/pcsi_a_unary.out
	exact $@ $^
	trace $@ $^

# A float at load into the main inlet of `abs~` `sqrt~` `lop~ 1000` `hip~ 100`.
pcsi_b_more-libpd pcsi_b_more-pdlang: golden/libpd/pcsi_b_more.out
	exact $@ $^
	trace $@ $^

# `rsqrt~`: a float at load into its main inlet, and a signal.
pcsi_c_rsqrt-libpd pcsi_c_rsqrt-pdlang: golden/libpd/pcsi_c_rsqrt.out
	exact $@ $^
	trace $@ $^

# A float index at load into the main inlet of `tabread~` and `tabread4~`.
pcsi_d_tabread-libpd pcsi_d_tabread-pdlang: golden/libpd/pcsi_d_tabread.out
	exact $@ $^
	trace $@ $^

# `hip~ 100` on an `osc~`: a float into its right inlet, `ft1` and `clear` at load; `lop~ 1000`: `clear` at load.
pcsi_e_hip-libpd pcsi_e_hip-pdlang: golden/libpd/pcsi_e_hip.out
	exact $@ $^
	trace $@ $^

# `ft1` (the phase) at load into the main inlet of `osc~` and `phasor~`.
pcsi_f_ft1-libpd pcsi_f_ft1-pdlang: golden/libpd/pcsi_f_ft1.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: floats into `cos~` / `tabread~` at load and from the `[delay]`, `ft1` into `osc~` /
# `phasor~` from the `[delay]`.
pcsi_g_queue-libpd pcsi_g_queue-pdlang: golden/libpd/pcsi_g_queue.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: `hip~` with a float into its right inlet at load, `ft1` and `clear` from the `[delay]`;
# `lop~` with `clear` from the `[delay]`.
pcsi_h_qfilt-libpd pcsi_h_qfilt-pdlang: golden/libpd/pcsi_h_qfilt.out
	exact $@ $^
	trace $@ $^
