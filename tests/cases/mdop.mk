# midiout's port inlet in the pd modes on an empty list and a one-symbol list, against vanilla Pd. Each patch has the
# HOST_MIDI argument (tools/cases.py), as cases/pdmidi.mk's: each byte midiout sends is a trace line `send
# 0x6511de55: <byte> <port>`, judged against golden/libpd-midi/<patch>.out (oracle/libpd_midi.c).
#
# Pd's port inlet is a float inlet (`floatinlet_new`, src/m_obj.c): its class has no bang or symbol method, so an
# empty list and `list foo` reach its anything method, `inlet_wrong`, as `list` (`pd_defaultlist`, src/m_class.c),
# which posts `inlet: expected 'float' but got 'list'` and keeps the port. Pd's `route` would read them as a bang and
# a symbol; pdlang's midiout text routes the port through a `route` whose list case takes both
# (crates/pdlang-control/src/control/libs.rs `PD_LIB_MIDIOUT`).
#
# - mdop_load: from the loadbang, port 2, then a byte after each of an empty list and `list foo` (each posts
#   `'list'`, the port stays 1), then `list 3`, a one-float list, which sets the port (2).
# - mdop_pin: the same on the run-time queue, from a `delay 5` that an `[r pin]` starts (the host bangs `pin` at
#   frame 0, the .events file): port 4, an empty list and `list bar` (each posts `'list'`, the port stays 3), then
#   the float 7 (port 6).

HOST_MIDI.mdop_load := 1
mdop_load-libpd mdop_load-pdlang: golden/libpd-midi/mdop_load.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.mdop_pin := 1
mdop_pin-libpd mdop_pin-pdlang: golden/libpd-midi/mdop_pin.out
	exact $@ $^
	trace $@ $^
