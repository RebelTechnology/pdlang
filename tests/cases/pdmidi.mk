# MIDI output in the pd modes: noteout, ctlout, bendout, pgmout, touchout, polytouchout and midiout against vanilla
# Pd. Each patch has the HOST_MIDI argument (tools/cases.py): render.sh runs its rows' host with --sends, so each
# MIDI message pdlang sends (the pd modes lower each class through hvcc's abstraction of it, which ends in a send to
# the host, `__hv_<class>`) is a trace line, `send 0x<hash>: <values>`, and the rows are judged against
# golden/libpd-midi/<patch>.out, the MIDI oracle's render (oracle/libpd_midi.c: libpd's MIDI output hooks print each
# message Pd sends as that line, in the abstraction's value order, the channel 0-based). The hvcc-mode rows of the
# same classes, against hvcc's own C, are cases/hvmidi.mk's and hvfmidi.mk's.
#
# Each patch sends from its loadbang and again from a `delay 5` that an `[r pin]` starts (the host bangs `pin` at
# frame 0, the patch's .events file), so the later sends run on the run-time queue; a `[print mark]` after each
# group pins where the sends fall among the console lines. Every value is an integer in MIDI's range: Pd truncates
# and clips a value (x_midi.c, s_libpdmidi.c), the abstractions pass it on unchanged (pmido_clip below).
#
# - pmido_note, pmido_ctl, pmido_poly: noteout, ctlout and polytouchout, a list and a float into the left inlet, a
#   float into each other inlet (velocity / controller / pitch, channel 1..16).
# - pmido_two: bendout (-8192 and 8191, the range's ends), pgmout (1 and 128, its ends) and touchout, a list and
#   floats into the left inlet and a channel into the right.
# - pmido_raw: midiout, floats into the data inlet and a port into the right inlet. The abstraction sends the port on
#   its own send, __hv_midioutport (0x165707e4), at load and on each port float; Pd has no such message (it passes
#   the port with each byte), so those lines are left out (`trace-extra`). The port itself is not compared.
# - pmido_rawlist (negative, `trace-differs`): a list `[list 144 60 100(` into midiout. Pd sends each float as a byte, three
#   lines `send 0x6511de55: 144` ...; the abstraction sends the list whole, one line `send 0x6511de55: 144 60 100`
#   (and the port line at load).
# - pmido_clip (negative, `trace-differs`): out-of-range and fractional values into each class. Pd's lines are
#   `60 127 0` (noteout 60.7, velocity 200, channel 0), ctlout -5 -> 0, bendout 9000 -> 16383, pgmout 200 -> 127,
#   touchout 3.5 -> 3, polytouchout -1 -> 0, midiout 300 -> 255; pdlang sends each value unchanged (60.7 200 0, -5,
#   17192, 199, 3.5, -1, 300).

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
	trace-extra $@ $^ '^send 0x165707e4: '

HOST_MIDI.pmido_rawlist := 1
pmido_rawlist-libpd pmido_rawlist-pdlang: golden/libpd-midi/pmido_rawlist.out
	exact $@ $^
	trace-differs $@ $^

HOST_MIDI.pmido_clip := 1
pmido_clip-libpd pmido_clip-pdlang: golden/libpd-midi/pmido_clip.out
	exact $@ $^
	trace-differs $@ $^
