# An IEM GUI sent a message Pd rejects, in libpd and pdlang mode (Pd 0.56-5 at f009fd8d): a selector the class has
# no method for posts `<class>: no method for '<sel>'` (`pd_defaultanything`, src/m_class.c), arguments the
# method's types refuse (a symbol where it takes a float, a number where it takes a symbol, ...) post `bad
# arguments for message '<sel>' to object '<class>'` (`pd_typedmess`), and neither changes the box. `<class>` is
# the class Pd made: `hsl` for `vsl`, `hradio` for `vradio` and the old dials `hdl` / `vdl`. pdlang turns each such
# part of a message box wired straight into the GUI into a print of the post (control/desugar/iemmeth.rs). Each
# patch sends the messages from message boxes a host bang triggers (the host sends no symbol message), prints what
# the GUI sends and drives a `dac~`; each row checks the audio and the trace (the posts are its `error:` lines) vs
# libpd. hvcc mode builds its GUIs from hvcc's abstractions: not run here.

# A float, a bad `set`, an unknown message, a bang, a good `set` and a bang, into an old dial `hdl`.
iempost_dial-libpd iempost_dial-pdlang: golden/libpd/iempost_dial.out
	exact $@ $^
	trace $@ $^

# The same into `hradio`, `vradio`, `vdl`, `hsl`, `vsl`, `nbx`; `tgl` also gets `orientation`, which it has no
# method for.
iempost_hrad-libpd iempost_hrad-pdlang: golden/libpd/iempost_hrad.out
	exact $@ $^
	trace $@ $^

iempost_vrad-libpd iempost_vrad-pdlang: golden/libpd/iempost_vrad.out
	exact $@ $^
	trace $@ $^

iempost_vdl-libpd iempost_vdl-pdlang: golden/libpd/iempost_vdl.out
	exact $@ $^
	trace $@ $^

iempost_hsl-libpd iempost_hsl-pdlang: golden/libpd/iempost_hsl.out
	exact $@ $^
	trace $@ $^

iempost_vsl-libpd iempost_vsl-pdlang: golden/libpd/iempost_vsl.out
	exact $@ $^
	trace $@ $^

iempost_nbx-libpd iempost_nbx-pdlang: golden/libpd/iempost_nbx.out
	exact $@ $^
	trace $@ $^

iempost_tgl-libpd iempost_tgl-pdlang: golden/libpd/iempost_tgl.out
	exact $@ $^
	trace $@ $^

# Every argument shape Pd's check rejects, several parts to a box, into an `hradio`, an `hsl`, an `nbx` and a `tgl`.
iempost_shapes-libpd iempost_shapes-pdlang: golden/libpd/iempost_shapes.out
	exact $@ $^
	trace $@ $^

# Boxes mixing rejected parts with floats, methods and bangs: each post in its place among the other parts.
iempost_mixed-libpd iempost_mixed-pdlang: golden/libpd/iempost_mixed.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: a bad `set` and an unknown message at load, then a float.
iempost_static-libpd iempost_static-pdlang: golden/libpd/iempost_static.out
	exact $@ $^
	trace $@ $^
