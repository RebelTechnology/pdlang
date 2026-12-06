# The fixed-slot messages a message box wired straight into an IEM GUI sends, in libpd and pdlang mode (Pd 0.56-5
# at f009fd8d): the box's responder (`messresponder`, src/g_text.c) refuses `float <symbol>` (`bad arguments for
# message 'float' to object 'messresponder'`); `symbol ...` and `list <symbol> ...` reach a class with no symbol
# method, which posts `<class>: no method for 'symbol'` (`pd_defaultsymbol` / `pd_defaultlist`, src/m_class.c),
# but an `nbx`'s list method takes and drops them (src/g_numbox.c `my_numbox_list`); `list <f> ...` is the float,
# a bare `list` a bang, a bare `float` 0. pdlang reads these parts of the box (control/desugar/iemmeth.rs). Each row
# checks the audio and the trace (the posts are its `error:` lines) vs libpd. hvcc mode builds its GUIs from hvcc's
# abstractions: not run here.

# Every slot into an `hsl`, a `tgl`, a `vradio` and an `nbx`, from a loadbang (the static schedule).
iemslot_all-libpd iemslot_all-pdlang: golden/libpd/iemslot_all.out
	exact $@ $^
	trace $@ $^

# The same from a host bang into `[r go]` (the run-time queue).
iemslot_queue-libpd iemslot_queue-pdlang: golden/libpd/iemslot_queue.out
	exact $@ $^
	trace $@ $^

# A `vsl` from a loadbang, with a bare `float`, `float 5 x` and `list 3 y` too.
iemslot_vsl-libpd iemslot_vsl-pdlang: golden/libpd/iemslot_vsl.out
	exact $@ $^
	trace $@ $^

# An old dial `hdl` from a host bang: it sends the cell it leaves and the one it takes.
iemslot_hdl-libpd iemslot_hdl-pdlang: golden/libpd/iemslot_hdl.out
	exact $@ $^
	trace $@ $^

# An old dial `vdl` from a loadbang.
iemslot_vdl-libpd iemslot_vdl-pdlang: golden/libpd/iemslot_vdl.out
	exact $@ $^
	trace $@ $^
