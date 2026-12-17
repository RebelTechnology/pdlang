# A message-driven `osc~`, `phasor~`, `tabosc4~` and `noise~` inside a `switch~` canvas that does not reblock
# (lower/switch.rs, docs/DESIGN-control-runtime.md section "switch~"), in libpd and pdlang mode vs libpd. Each
# patch's canvas is switched on at load, off at 100 ms and on again at 300 ms; at 200 ms, while it is off, a phase
# (and in most rows a frequency) message reaches the oscillator. Pd skips the oscillator's perform while the canvas
# is off, so its phase holds, and its methods set what they set at once (`phasor~`'s and `osc~`'s phase inlet sets
# the phase, a float into the left inlet the frequency, `noise~`'s `seed` its state): the first tick on again starts
# from there. The frequencies (77.7, 131.3 Hz) leave a phase at the switch ticks that is not a whole cycle. Same row
# form as signal.mk: each row checks the audio and the print trace.

# A `phasor~ 77.7` fed through the canvas's inlets: phase 0.25 and frequency 131.3 sent while off.
swm_a_phs-libpd swm_a_phs-pdlang: golden/libpd/swm_a_phs.out
	exact $@ $^
	trace $@ $^

# A `loadbang -> [0.3(` into the `phasor~ 77.7`'s phase inlet inside the canvas: the phase it ran to holds while off.
swm_b_lbph-libpd swm_b_lbph-pdlang: golden/libpd/swm_b_lbph.out
	exact $@ $^
	trace $@ $^

# On the run-time queue (the host's `pin` starts it): a `phasor~` given its frequency at the start, never off.
swm_c_qfreq-libpd swm_c_qfreq-pdlang: golden/libpd/swm_c_qfreq.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: an `osc~ 77.7`, phase 0.25 and frequency 131.3 sent while off.
swm_d_qosc-libpd swm_d_qosc-pdlang: golden/libpd/swm_d_qosc.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: the `phasor~ 77.7` of swm_a_phs and its messages.
swm_e_qphs-libpd swm_e_qphs-pdlang: golden/libpd/swm_e_qphs.out
	exact $@ $^
	trace $@ $^

# On the static schedule: the `osc~ 77.7` of swm_d_qosc and its messages.
swm_f_osc-libpd swm_f_osc-pdlang: golden/libpd/swm_f_osc.out
	exact $@ $^
	trace $@ $^

# A `phasor~ 77.7` in a canvas nested in the switched one, its own switch on from load: only the outer switch goes
# off, and a phase sent to the inner oscillator while it is off holds until both are on; the outer canvas's
# `phasor~ 33.3` takes frequency 51.1 while off.
swm_g_nest-libpd swm_g_nest-pdlang: golden/libpd/swm_g_nest.out
	exact $@ $^
	trace $@ $^

# A `sig~ 330 -> tabosc4~` over a 515-point sine, phase 0.25 sent to its phase inlet while off (the run-time queue).
swm_h_tabosc-libpd swm_h_tabosc-pdlang: golden/libpd/swm_h_tabosc.out
	exact $@ $^
	trace $@ $^

# A `noise~` given `seed 7` while off: the first tick on again starts from that seed.
swm_i_noise-libpd swm_i_noise-pdlang: golden/libpd/swm_i_noise.out
	exact $@ $^
	trace $@ $^

# A switched root canvas: its `phasor~ 77.7 -> dac~` takes phase 0.25 and frequency 131.3 while off.
swm_k_root-libpd swm_k_root-pdlang: golden/libpd/swm_k_root.out
	exact $@ $^
	trace $@ $^

# An `osc~ 77.7` with phase messages only (nothing into its left inlet): phase 0.25 sent while off.
swm_l_oscph-libpd swm_l_oscph-pdlang: golden/libpd/swm_l_oscph.out
	exact $@ $^
	trace $@ $^

# The `phasor~` of swm_a_phs in a canvas below one tick (`switch~ 16`).
swm_m_sub16-libpd swm_m_sub16-pdlang: golden/libpd/swm_m_sub16.out
	exact $@ $^
	trace $@ $^

# The `osc~` of swm_f_osc in a canvas below one tick (`switch~ 16`).
swm_n_osc16-libpd swm_n_osc16-pdlang: golden/libpd/swm_n_osc16.out
	exact $@ $^
	trace $@ $^
