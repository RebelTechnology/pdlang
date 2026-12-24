# A `#X connect` into a MIDI input box (`notein`, `ctlin`, `pgmin`, `bendin`, `touchin`, `polytouchin`), which Pd
# creates with no inlet (`CLASS_NOINLET`), or from an outlet the box lacks for its channel argument (the channel
# outlet exists only for channel 0, `ctlin`'s controller-number outlet only with no controller number; src/x_midi.c
# at f009fd8d), in libpd and pdlang mode vs libpd. Pd posts "<patch> <src> <outlet> <sink> <inlet> (<a>-><b>)
# connection failed" at load (`canvas_connect`, src/g_editor.c:4617-4621) and loads the patch without the wire;
# pdlang drops it with a `dropped-connection` warning per wire. Each row checks the audio, the print trace without
# Pd's posts (`trace-except`) and the warnings. hvcc refuses a wire into these boxes (hv2ir: "connects to
# out-of-range let"; hvcc's library abstractions of them have no inlet): the queue patch's `-hvcc` row pins hvcc
# mode's text for a box with a channel argument. Each patch is committed, tests/tools/mkprobe.py's from a spec kept
# outside this repository.

# A loadbang `[1(` into inlet 0 of each of the six boxes (no arguments) and into a `[print k]`; each box's outlet 0
# into a `[print m]`, which never prints.
mdlt_a_static-libpd mdlt_a_static-pdlang: golden/libpd/mdlt_a_static.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 2 0 4 0`: [notein] (object 4) has no inlet 0 (it has 0); the connection is dropped, as vanilla Pd drops it ("connection failed")'
	warned $@ $^ '`#X connect 2 0 5 0`: [ctlin] (object 5) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 2 0 6 0`: [pgmin] (object 6) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 2 0 7 0`: [bendin] (object 7) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 2 0 8 0`: [touchin] (object 8) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 2 0 9 0`: [polytouchin] (object 9) has no inlet 0 (it has 0); the connection is dropped'

# The same from an `[r pin]` the host bangs at frame 0 (the run-time queue), into boxes with a channel argument
# (`notein 2`, `ctlin 7`, `pgmin 3`, `bendin 4`, `touchin 5`, `polytouchin 6`).
mdlt_b_queue-libpd mdlt_b_queue-pdlang: golden/libpd/mdlt_b_queue.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 1 0 3 0`: [notein] (object 3) has no inlet 0 (it has 0); the connection is dropped, as vanilla Pd drops it ("connection failed")'
	warned $@ $^ '`#X connect 1 0 4 0`: [ctlin] (object 4) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 1 0 5 0`: [pgmin] (object 5) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 1 0 6 0`: [bendin] (object 6) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 1 0 7 0`: [touchin] (object 7) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 1 0 8 0`: [polytouchin] (object 8) has no inlet 0 (it has 0); the connection is dropped'

mdlt_b_queue-hvcc:
	refused $@ $^ '`notein` (object 3): has no inlet 0 in hvcc'

# A wire from an outlet a channel argument removes: `[notein 1]` outlet 2, `[ctlin 7 1]` outlet 1, `[ctlin 7]`
# outlet 2, `[pgmin 1]` / `[bendin 1]` / `[touchin 1]` outlet 1, `[polytouchin 1]` outlet 2; the outlets each box
# has into a `[print m]`, and a loadbang `[5(` into a `[print k]`.
mdlt_c_outlets-libpd mdlt_c_outlets-pdlang: golden/libpd/mdlt_c_outlets.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 4 2 11 0`: [notein] (object 4) has no outlet 2 (it has 2); the connection is dropped, as vanilla Pd drops it ("connection failed")'
	warned $@ $^ '`#X connect 5 1 11 0`: [ctlin] (object 5) has no outlet 1 (it has 1); the connection is dropped'
	warned $@ $^ '`#X connect 6 2 11 0`: [ctlin] (object 6) has no outlet 2 (it has 2); the connection is dropped'
	warned $@ $^ '`#X connect 7 1 11 0`: [pgmin] (object 7) has no outlet 1 (it has 1); the connection is dropped'
	warned $@ $^ '`#X connect 8 1 11 0`: [bendin] (object 8) has no outlet 1 (it has 1); the connection is dropped'
	warned $@ $^ '`#X connect 9 1 11 0`: [touchin] (object 9) has no outlet 1 (it has 1); the connection is dropped'
	warned $@ $^ '`#X connect 10 2 11 0`: [polytouchin] (object 10) has no outlet 2 (it has 2); the connection is dropped'
