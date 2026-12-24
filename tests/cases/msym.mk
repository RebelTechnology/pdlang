# Symbol creation arguments of the MIDI objects and of the signal buses, in each mode.
#
# hvcc mode, vs mainline hvcc's own C (the MIDI outputs' goldens are -sends goldens: each host send is a trace line).
# hvcc's libs/pd MIDI output abstractions write a creation argument into the `\$k` of an `[f \$k]`, which holds a
# symbol's hash (crates/pdlang-control/src/control/queue_libs.rs `midi_sym_args`):
# - msym_ctlout_foo: `[ctlout foo]`, a controller 5 into its cold inlet first, then 64, the list `65 9 2` and 66 at
#   load: `64 5 0`, `65 9 1`, `66 9 1`.
# - msym_ctlout_fooval: `[ctlout foo]` fed 64 before any controller: hvcc sends the hash of `foo` as the controller,
#   a hash element its send hook prints `?`; pdlang sends the float of the hash's bits (what `hv_msg_getFloat` reads
#   from that element), which tests/host.c prints as a number, so the row's trace is not compared (the audio is).
# - msym_noteout_foo, msym_ctlout7_foo, msym_chans_foo: a symbol channel (`noteout`, `ctlout 7`, `bendout`,
#   `pgmout`, `touchout`, `polytouchout`): hvcc's `[- 1]` sends nothing for the hash, so the channel is 0 until a
#   channel comes in.
# - msym_send_foo, msym_catch_foo, msym_sr_foo: `[send~ sx foo]`, `[catch~ cx foo]`, `[s~ a foo]`, `[r~ a bar]`,
#   `[receive~ a 5]`, `[throw~ b 3]`: pd2hv's signal send and receive read their first argument only.
#
# libpd / pdlang mode, vs vanilla Pd. `ctlin` reads its atoms with `atom_getfloatarg` (a symbol is 0): msym_ctlin_foo
# (`[ctlin foo]`: controller 0, every channel, the value and channel outlets), msym_ctlin_0 (`[ctlin 0]`, the same),
# msym_ctlin_7foo (`[ctlin 7 foo]`: controller 7, every channel), msym_ctlin_foo3 (`[ctlin foo 3]`: controller 0 on
# channel 3, the value outlet only) and msym_ctlin_foom1 (`[ctlin foo -1]`: controller 0, no channel filter, the value
# outlet only). The suite's libpd oracle sends no MIDI, so these rows hold the build and its silence on the trace;
# their MIDI input is measured with tests/tools/plibpd.py (controller messages to `__hv_ctlin`), each line-exact vs Pd.
# msym_midiin_foo: Pd's midiin creator declares no argument and creates `[midiin foo]` with no post. Every other MIDI
# class's creator is `A_DEFFLOAT`: Pd posts `bad arguments for message '<class>' to object 'objectmaker'` for a
# symbol there and does not create the box, and pdlang refuses it with that reason, one row each.

msym_ctlout_foo-hvcc: golden/hvcc-sends/msym_ctlout_foo.out
	exact $@ $^
	trace $@ $^

msym_ctlout_fooval-hvcc: golden/hvcc-sends/msym_ctlout_fooval.out
	exact $@ $^

msym_noteout_foo-hvcc: golden/hvcc-sends/msym_noteout_foo.out
	exact $@ $^
	trace $@ $^

msym_ctlout7_foo-hvcc: golden/hvcc-sends/msym_ctlout7_foo.out
	exact $@ $^
	trace $@ $^

msym_chans_foo-hvcc: golden/hvcc-sends/msym_chans_foo.out
	exact $@ $^
	trace $@ $^

msym_send_foo-hvcc: golden/hvcc/msym_send_foo.out
	exact $@ $^
	trace $@ $^

msym_catch_foo-hvcc: golden/hvcc/msym_catch_foo.out
	exact $@ $^
	trace $@ $^

msym_sr_foo-hvcc: golden/hvcc/msym_sr_foo.out
	exact $@ $^
	trace $@ $^

msym_ctlin_foo-libpd msym_ctlin_foo-pdlang: golden/libpd/msym_ctlin_foo.out
	exact $@ $^
	trace $@ $^

msym_ctlin_0-libpd msym_ctlin_0-pdlang: golden/libpd/msym_ctlin_0.out
	exact $@ $^
	trace $@ $^

msym_ctlin_7foo-libpd msym_ctlin_7foo-pdlang: golden/libpd/msym_ctlin_7foo.out
	exact $@ $^
	trace $@ $^

msym_ctlin_foo3-libpd msym_ctlin_foo3-pdlang: golden/libpd/msym_ctlin_foo3.out
	exact $@ $^
	trace $@ $^

msym_ctlin_foom1-libpd msym_ctlin_foom1-pdlang: golden/libpd/msym_ctlin_foom1.out
	exact $@ $^
	trace $@ $^

msym_midiin_foo-libpd msym_midiin_foo-pdlang: golden/libpd/msym_midiin_foo.out
	exact $@ $^
	trace $@ $^

msym_notein_foo-libpd msym_notein_foo-pdlang:
	refused $@ $^ '`notein` (object 1): `notein` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_pgmin_foo-libpd msym_pgmin_foo-pdlang:
	refused $@ $^ '`pgmin` (object 1): `pgmin` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_bendin_foo-libpd msym_bendin_foo-pdlang:
	refused $@ $^ '`bendin` (object 1): `bendin` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_touchin_foo-libpd msym_touchin_foo-pdlang:
	refused $@ $^ '`touchin` (object 1): `touchin` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_polytouchin_foo-libpd msym_polytouchin_foo-pdlang:
	refused $@ $^ '`polytouchin` (object 1): `polytouchin` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_midiout_foo-libpd msym_midiout_foo-pdlang:
	refused $@ $^ '`midiout` (object 2): `midiout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_pnoteout_foo-libpd msym_pnoteout_foo-pdlang:
	refused $@ $^ '`noteout` (object 2): `noteout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_pctlout_foo-libpd msym_pctlout_foo-pdlang:
	refused $@ $^ '`ctlout` (object 2): `ctlout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_pctlout7_foo-libpd msym_pctlout7_foo-pdlang:
	refused $@ $^ '`ctlout` (object 2): `ctlout` creation arg 2 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_pgmout_foo-libpd msym_pgmout_foo-pdlang:
	refused $@ $^ '`pgmout` (object 2): `pgmout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_bendout_foo-libpd msym_bendout_foo-pdlang:
	refused $@ $^ '`bendout` (object 2): `bendout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_touchout_foo-libpd msym_touchout_foo-pdlang:
	refused $@ $^ '`touchout` (object 2): `touchout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

msym_polytouchout_foo-libpd msym_polytouchout_foo-pdlang:
	refused $@ $^ '`polytouchout` (object 2): `polytouchout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'
