# MIDI output in the pd modes: noteout, ctlout, bendout, pgmout, touchout, polytouchout and midiout against vanilla
# Pd. Each patch has the HOST_MIDI argument (tools/cases.py): render.sh runs its rows' host with --sends, so each
# MIDI message pdlang sends (the pd modes lower each class through hvcc's abstraction of it, which ends in a send to
# the host, `__hv_<class>`) is a trace line, `send 0x<hash>: <values>`, and the rows are judged against
# golden/libpd-midi/<patch>.out, the MIDI oracle's render (oracle/libpd_midi.c: libpd's MIDI output hooks print each
# message Pd sends as that line, in the abstraction's value order).

HOST_MIDI.pmido_note := 1
pmido_note-libpd pmido_note-pdlang: golden/libpd-midi/pmido_note.out
	exact $@ $^
	trace $@ $^
