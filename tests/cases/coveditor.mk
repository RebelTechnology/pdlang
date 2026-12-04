# Message-box rows for the behaviour coverage reading (docs/DESIGN-suite-legs.md section 6), the IEM GUIs' editor
# methods: each patch sends one GUI class or two every method that only changes how the box is drawn (`color`,
# `label`, `label_font`, `label_pos`, `pos`, `delta`, `size`, a slider's / radio's `orientation`, a `vu`'s `scale`),
# one message box per method into the GUI's inlet, at load and from a `delay`, each followed by floats or bangs
# whose output a `[print]` shows: the methods change nothing the box sends and post nothing on a headless Pd
# (`desugar/iemmeth.rs` head; `vu`: `control/vu.rs`). Each row checks the audio and the trace in libpd and pdlang
# mode vs libpd. Left out: `zoom` (`A_CANT`: a message box cannot send it), `cnv`'s methods (`cnv` has no inlet,
# `CLASS_NOINLET`, so no message box is wired to it; its receive name is not read here), and the methods that
# change the value or the names (`click`, `motion`: `covclick.mk`; `dialog`: not lowered).

# `hsl`: at load `color`, `label foo`, `label_font`, `label_pos`, `pos`, `delta`, `size`, `orientation 1`, a float;
# `vsl`: `orientation 0`, `size`, a float; from a delay `orientation 0`, `size`, `color` with hex symbols, `label`
# with no name, `label_pos`, `label_font`, `delta`, `pos`, a bang, a float.
pced_a_slider-libpd pced_a_slider-pdlang: golden/libpd/pced_a_slider.out
	exact $@ $^
	trace $@ $^

# `hradio`: at load `color`, `label foo`, `label_font`, `label_pos`, `pos`, `delta`, `size`, `orientation 1`, a
# float; `vdl`: `orientation 1`, `size`, a float; from a delay `send` (a `[print]` behind a `receive` of the name), a
# float, `receive`, a float into the new receive name, `orientation 0`, `color` with one hex symbol, a bang.
pced_b_radio-libpd pced_b_radio-pdlang: golden/libpd/pced_b_radio.out
	exact $@ $^
	trace $@ $^

# `tgl` and `bng`: at load `color`, `label`, `label_font`, `label_pos`, `pos`, `delta`, `size`, then a bang into
# each; from a delay `size`, `color 0`, `label` with no name, `delta`, a bang into the `tgl`; `pos`, `label_pos`,
# `label_font`, a bang into the `bng`; a float into the `tgl`.
pced_c_tglbng-libpd pced_c_tglbng-pdlang: golden/libpd/pced_c_tglbng.out
	exact $@ $^
	trace $@ $^

# `nbx`: at load `color`, `label foo`, `label_font`, `label_pos`, `pos`, `delta`, `size 8 20`, a float; from a
# delay `size 2` (below the minimum width), `label_font`, `color`, `label`, `label_pos`, `delta`, `pos`, a bang, a
# float.
pced_d_nbx-libpd pced_d_nbx-pdlang: golden/libpd/pced_d_nbx.out
	exact $@ $^
	trace $@ $^

# `vu`: at load `color`, `label foo`, `label_font`, `label_pos`, `pos`, `delta`, `size`, `scale 0`, a float, a bang;
# from a delay `size`, `scale 1`, `color`, `label`, `label_pos`, `label_font`, `delta`, `pos`, a float into the
# right inlet, a bang.
pced_e_vu-libpd pced_e_vu-pdlang: golden/libpd/pced_e_vu.out
	exact $@ $^
	trace $@ $^
