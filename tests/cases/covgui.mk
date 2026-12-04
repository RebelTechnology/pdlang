# Message-box rows for the behaviour coverage reading (docs/DESIGN-suite-legs.md section 6), the IEM GUIs' own
# non-editor methods: each patch drives one GUI class or two with a message box per method into the GUI's inlet, at
# load and from a `delay`, each followed by floats or bangs whose output a `[print]` shows (and a `[print]` behind a
# `receive` of each send name a `send` method sets). Each row checks the audio and the trace in libpd and pdlang
# mode vs libpd. Left out, as pdlang refuses them by name (`desugar/iemmeth.rs`): `nbx`'s `range` / `log` (they clip
# the value the box holds), `hdl`'s / `vdl`'s `number` (the cells its floats are clipped to), `hradio`'s /
# `vradio`'s `single_change` / `double_change` (vanilla Pd posts "radio: no method for ..."), `init` at load that
# changes the init flag, `loadbang` on a `tgl` saved with its init flag. The editor methods are not read here:
# `color`, `label*`, `pos`, `delta`, `size` and `orientation` are `coveditor.mk`'s; `click`, `motion`, `dialog` and
# `zoom` no family's.

# `hsl`: at load `range`, a float, `log`, `lin`, `steady`, `set`, a bang, `init 0`, `loadbang`, `send`, a float;
# from a delay `receive`, a float, `send empty`, a float, then a float into the new receive name.
pcgui_a_hsl-libpd pcgui_a_hsl-pdlang: golden/libpd/pcgui_a_hsl.out
	exact $@ $^
	trace $@ $^

# `vsl` saved with its init flag: at load `init 1`, `set`, `loadbang`, `range`; from a delay `log`, a bang, a
# float, `steady 1`, a bang.
pcgui_b_vsl-libpd pcgui_b_vsl-pdlang: golden/libpd/pcgui_b_vsl.out
	exact $@ $^
	trace $@ $^

# `tgl`: at load `nonzero 7` and bangs, `set 3`, `nonzero 0`, `init 0`, `loadbang`, a float; from a delay `send`,
# a bang, `receive`, a float into the receive name, `send empty`, a bang.
pcgui_c_tgl-libpd pcgui_c_tgl-pdlang: golden/libpd/pcgui_c_tgl.out
	exact $@ $^
	trace $@ $^

# `hradio`: at load `number`, a float, `set`, a bang, `init 0`, `loadbang`; `vradio` saved with its init flag and
# a send name: at load `loadbang`, `init 1`, `number`; from a delay `send`, a float, `receive`, a float into it.
pcgui_d_radio-libpd pcgui_d_radio-pdlang: golden/libpd/pcgui_d_radio.out
	exact $@ $^
	trace $@ $^

# `hdl`: at load `init 0`, `loadbang`, floats between `single_change` and `double_change`; from a delay `send`, a
# float, `receive`, a float into it; `vdl` saved with its init flag: at load `loadbang` and a bang.
pcgui_e_dial-libpd pcgui_e_dial-pdlang: golden/libpd/pcgui_e_dial.out
	exact $@ $^
	trace $@ $^

# `nbx` saved with its init flag: at load `lin`, `log_height`, `init 1`, `loadbang`, `set`, a bang, a list; from a
# delay `send`, a float, `receive`, a float into it.
pcgui_f_nbx-libpd pcgui_f_nbx-pdlang: golden/libpd/pcgui_f_nbx.out
	exact $@ $^
	trace $@ $^

# `bng`: at load `flashtime`, `init 0`, `loadbang`, a bang, a float, a list; from a delay `send`, a bang,
# `receive`, a bang into it.
pcgui_g_bng-libpd pcgui_g_bng-pdlang: golden/libpd/pcgui_g_bng.out
	exact $@ $^
	trace $@ $^
