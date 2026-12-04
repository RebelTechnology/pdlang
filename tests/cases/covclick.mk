# Message-box rows for the behaviour coverage reading (docs/DESIGN-suite-legs.md section 6), the IEM GUIs' mouse
# methods sent from a message box, at load and from a `delay`, each between floats or bangs whose output a
# `[print]` shows: a `bng`'s `click`, `symbol` and any other selector (a bang), a `tgl`'s `click` (`toggle_bang`),
# an `nbx`'s `motion`, `range` and `log`, a `vu`'s `ft1` (`desugar/iemmeth.rs` head; `vu`: `control/vu.rs`). Each
# row checks the audio and the trace in libpd and pdlang mode vs libpd. Refused by name, so left out: a slider's
# and an `nbx`'s `click` (Pd's `glist_grab` reads the canvas's editor, which a patch with no window lacks: libpd
# crashes), a radio's `click` (the cell is where the click is relative to the box's canvas position), a slider's
# `motion` (the held pixel position `x_pos`), an `nbx`'s `motion` in log mode and its `range` in log mode; `dialog`
# (every class) is not lowered.

# `bng`: at load `click` (five numbers, then six), `symbol foo`, `foo 1 2`; from a delay `click` with a shift
# flag, `symbol`, `bar`, a float.
pcgc_a_bng-libpd pcgc_a_bng-pdlang: golden/libpd/pcgc_a_bng.out
	exact $@ $^
	trace $@ $^

# `tgl`: at load `click`, `click` with a sixth number, a float, `click`; a `tgl` of nonzero value 5 sent three
# `click`s; from a delay `click`, a bang, and `click` from a message box that also feeds a print.
pcgc_b_tgl-libpd pcgc_b_tgl-pdlang: golden/libpd/pcgc_b_tgl.out
	exact $@ $^
	trace $@ $^

# `nbx` (0 .. 100): at load `motion` up, down past the maximum, a float, `range 0 10`, a bang, `motion` with a
# non-zero `up`, a half step, `range 20 5` (a minimum above the maximum), `motion`; from a delay `range -10 10`,
# `motion`s, `set`, `motion`, a bang. `log` on a box of -5 .. 100 (its minimum moved to 1) after floats outside
# the range, with `log_height` and `lin` between, and on a box saved in log mode (1 .. 1000).
pcgc_c_nbx-libpd pcgc_c_nbx-pdlang: golden/libpd/pcgc_c_nbx.out
	exact $@ $^
	trace $@ $^

# `vu`: at load `ft1 -10`, a bang, `ft1` with a second number, a float and a bang; from a delay `ft1 -99.996`
# (rounded to hundredths), `ft1 12.345` and a float, a bang.
pcgc_d_vu-libpd pcgc_d_vu-pdlang: golden/libpd/pcgc_d_vu.out
	exact $@ $^
	trace $@ $^
