# MIDI output in the pd modes: noteout, ctlout, bendout, pgmout, touchout, polytouchout and midiout against vanilla
# Pd. Each patch has the HOST_MIDI argument (tools/cases.py): render.sh runs its rows' host with --sends, so each
# MIDI message pdlang sends (the pd modes lower each class through pdlang's copy of hvcc's abstraction of it, which
# ends in a send to the host, `__hv_<class>`) is a trace line, `send 0x<hash>: <values>`, and the rows are judged against
# golden/libpd-midi/<patch>.out, the MIDI oracle's render (oracle/libpd_midi.c: libpd's MIDI output hooks print each
# message Pd sends as that line, in the abstraction's value order, the channel 0-based). The hvcc-mode rows of the
# same classes, against hvcc's own C, are cases/hvmidi.mk's and hvfmidi.mk's.
#
# Each patch sends from its loadbang and again from a `delay 5` that an `[r pin]` starts (the host bangs `pin` at
# frame 0, the patch's .events file), so the later sends run on the run-time queue; a `[print mark]` after each
# group pins where the sends fall among the console lines.
#
# What Pd sends (src/x_midi.c, and libpd's hooks, src/s_libpdmidi.c): each value truncated toward zero (a C `int`)
# and clamped, a pitch, velocity, controller, value, touch or program to 0..127, a bend + 8192 to 0..16383, a
# midiout byte to 0..255; a program is `(int)(program - 1)`; the channel is `(int)(channel - 1)`, 0 below 0, with
# the port (channel / 16) clamped to 0..4095. midiout sends each float atom of a list as one byte with its port,
# `(int)(port - 1)` (0 below 1) clamped to 0..4095, and skips a symbol atom. hvcc's abstractions pass every value on
# unchanged (and midiout's port on a send of its own), so the pd modes expand each class to their own copy of the
# abstraction with Pd's rule before the `pack` (crates/pdlang-control/src/control/libs.rs `PD_LIB_NOTEOUT` ...): a
# midiout line is `send 0x6511de55: <byte> <port>`, as the oracle prints libpd's midibyte hook.
#
# - pmido_note, pmido_ctl, pmido_poly: noteout, ctlout and polytouchout, a list and a float into the left inlet, a
#   float into each other inlet (velocity / controller / pitch, channel 1..16).
# - pmido_two: bendout (-8192 and 8191, the range's ends), pgmout (1 and 128, its ends) and touchout, a list and
#   floats into the left inlet and a channel into the right.
# - pmido_raw: midiout, floats into the data inlet and a port into the right inlet, which sends nothing and sets the
#   port of the later bytes (port 2 is 1).
# - pmido_rawlist: a list `[list 144 60 100(` into midiout, three byte lines `send 0x6511de55: 144 0` ... as Pd sends
#   them (hvcc's abstraction would send the list whole, one line `144 60 100`).
# - pmido_port: the port's shapes: a byte before any port float (port 0), bytes after the port floats 2 (port 1),
#   3.6 (port 2) and 0 (port 0), the arguments 3 (port 2) and -2 (port 0), a byte 5000 (255), and a list
#   `144 foo 100` whose symbol atom is skipped.
# - pmido_clip: out-of-range and fractional values into each class: `60 127 0` (noteout 60.7, velocity 200, channel
#   0), ctlout -5 -> 0, bendout 9000 -> 16383, pgmout 200 -> 127, touchout 3.5 -> 3, polytouchout -1 -> 0, midiout
#   300 -> 255 (hvcc's abstractions would send 60.7 200 0, -5, 17192, 199, 3.5, -1, 300).
# - pmido_trunc: negative fractions (-0.5 -> 0), each range's ends and a value past them, a list of bytes into
#   midiout, channels 0, 16, 17 and past 65536 (65555 -> 65522: the port clamps to 4095, the low four bits stay),
#   on the load and again on the run-time queue.
# - pmido_sym: messages midiout has no method for, `foo 1` and `bar` (Pd posts `midiout: no method for 'foo'`, an
#   `error: ...` console line), and a `symbol foo` and a `bang` (its list method with one symbol atom, skipped, and
#   with none: no post), then a float that still sends, on the load and on the run-time queue.
# - pmido_psym: a `symbol foo` and a `bang` into the port inlet between two bytes: Pd's float inlet posts `inlet:
#   expected 'float' but got 'symbol'` (and `'bang'`) and keeps the port (port 2 is 1 for both bytes).
# - pmido_pany: anythings into the port inlet between two bytes, `foo` and `foo 2` on the load, `bar` and `bar 3 x`
#   on the run-time queue: Pd posts `inlet: expected 'float' but got 'foo'` (`'bar'`) and keeps the port.
# - pmido_plist: lists into the port inlet: `list 3 4`, `3 4`, `list 8 9 10` and `list foo bar` post `... but got
#   'list'` and keep the port; `list 7` and `list 4`, one float, set it (port 6, then 3). The empty list is not a
#   row: pdlang posts `'bang'` for it where Pd posts `'list'` (crates/pdlang-control/src/control/libs.rs
#   `PD_LIB_MIDIOUT`).

HOST_MIDI.pmido_note := 1
pmido_note-libpd pmido_note-pdlang: golden/libpd-midi/pmido_note.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_ctl := 1
pmido_ctl-libpd pmido_ctl-pdlang: golden/libpd-midi/pmido_ctl.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_poly := 1
pmido_poly-libpd pmido_poly-pdlang: golden/libpd-midi/pmido_poly.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_two := 1
pmido_two-libpd pmido_two-pdlang: golden/libpd-midi/pmido_two.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_raw := 1
pmido_raw-libpd pmido_raw-pdlang: golden/libpd-midi/pmido_raw.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_rawlist := 1
pmido_rawlist-libpd pmido_rawlist-pdlang: golden/libpd-midi/pmido_rawlist.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_clip := 1
pmido_clip-libpd pmido_clip-pdlang: golden/libpd-midi/pmido_clip.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_trunc := 1
pmido_trunc-libpd pmido_trunc-pdlang: golden/libpd-midi/pmido_trunc.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_port := 1
pmido_port-libpd pmido_port-pdlang: golden/libpd-midi/pmido_port.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_sym := 1
pmido_sym-libpd pmido_sym-pdlang: golden/libpd-midi/pmido_sym.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_psym := 1
pmido_psym-libpd pmido_psym-pdlang: golden/libpd-midi/pmido_psym.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_pany := 1
pmido_pany-libpd pmido_pany-pdlang: golden/libpd-midi/pmido_pany.out
	exact $@ $^
	trace $@ $^

HOST_MIDI.pmido_plist := 1
pmido_plist-libpd pmido_plist-pdlang: golden/libpd-midi/pmido_plist.out
	exact $@ $^
	trace $@ $^
