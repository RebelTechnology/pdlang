# pdlang's hvcc-mode probes of the forms batches' MIDI objects: the MIDI input objects (notein, ctlin, bendin, pgmin,
# touchin, polytouchin, midiin, midirealtimein, with and without arguments, and `[r __hv_<x>in]` alone, in
# sub-patches, abstractions and beside senders and signal objects), driven by host MIDI messages to hvcc's MIDI input
# receivers; the MIDI output objects (noteout, ctlout, bendout, pgmout, touchout, polytouchout, midiout, with and
# without arguments, and a user `[s __hv_<x>out @hv_param]`), whose host sends are lines of the trace (each patch's
# -sends golden); and MIDI input or output beside a signal path. All in hvcc mode vs mainline hvcc's own C (the
# hvcc goldens, golden/hvcc/; tests/README.md). Every row's trace is line-exact and its audio exact, and each also
# runs on wasm32 and thumbv7em (the derived rows).
#
# Each probe's .events file is the event list its host ran: hvcc's test_midi.cpp calls, `sendMessageToReceiverV` to a
# receiver's hash between `hv_processInline` calls of 1024 frames (64 for most m88_ / m89_ probes). A send at
# frame C with delay d is the line at the tick F before C with delay (C - F) / 48 + d ms, rounded up at four decimals
# (the same sample on both sides), a list of its floats to the receiver's hash (`0x67e37ca3` is `__hv_notein`,
# `0x41be0f9c` `__hv_ctlin`, `0x3083f0f7` `__hv_bendin`, `0x2e1ea03d` `__hv_pgmin`, `0x553925bd` `__hv_touchin`,
# `0xbc530f59` `__hv_polytouchin`, `0x149631be` `__hv_midiin`, `0x6fff0bcf` `__hv_midirealtimein`), as
# cases/hvmidi.mk sends them, or a float to a host parameter by its name (`Freq`, `Gain`). A probe with no .events
# runs from its loadbang. Each probe had a hand-written trace over the frames its event list ran, which its golden's
# trace equals line for line over those frames, a host send written as hvcc's test_midi_out.cpp hook prints it (a
# fixed count of values per send name; the trace also holds the `__hv_midioutport` sends that hook leaves out).

# `notein` driven by host MIDI messages to its receiver (batch 17's forms, f86_ni*).
hvfmidi-f86_ni01-hvcc: golden/hvcc/hvfmidi-f86_ni01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni02-hvcc: golden/hvcc/hvfmidi-f86_ni02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni03-hvcc: golden/hvcc/hvfmidi-f86_ni03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni04-hvcc: golden/hvcc/hvfmidi-f86_ni04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni05-hvcc: golden/hvcc/hvfmidi-f86_ni05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni06-hvcc: golden/hvcc/hvfmidi-f86_ni06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni07-hvcc: golden/hvcc/hvfmidi-f86_ni07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni08-hvcc: golden/hvcc/hvfmidi-f86_ni08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni09-hvcc: golden/hvcc/hvfmidi-f86_ni09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni10-hvcc: golden/hvcc/hvfmidi-f86_ni10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni11-hvcc: golden/hvcc/hvfmidi-f86_ni11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni14-hvcc: golden/hvcc/hvfmidi-f86_ni14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni15-hvcc: golden/hvcc/hvfmidi-f86_ni15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni16-hvcc: golden/hvcc/hvfmidi-f86_ni16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni17-hvcc: golden/hvcc/hvfmidi-f86_ni17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni18-hvcc: golden/hvcc/hvfmidi-f86_ni18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni19-hvcc: golden/hvcc/hvfmidi-f86_ni19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni20-hvcc: golden/hvcc/hvfmidi-f86_ni20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni22-hvcc: golden/hvcc/hvfmidi-f86_ni22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni23-hvcc: golden/hvcc/hvfmidi-f86_ni23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni24-hvcc: golden/hvcc/hvfmidi-f86_ni24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni26-hvcc: golden/hvcc/hvfmidi-f86_ni26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni29-hvcc: golden/hvcc/hvfmidi-f86_ni29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ni30-hvcc: golden/hvcc/hvfmidi-f86_ni30.out
	exact $@ $^
	trace $@ $^

# `ctlin` driven by host MIDI messages to its receiver (batch 17's forms, f86_ct*).
hvfmidi-f86_ct01-hvcc: golden/hvcc/hvfmidi-f86_ct01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct02-hvcc: golden/hvcc/hvfmidi-f86_ct02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct03-hvcc: golden/hvcc/hvfmidi-f86_ct03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct04-hvcc: golden/hvcc/hvfmidi-f86_ct04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct05-hvcc: golden/hvcc/hvfmidi-f86_ct05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct06-hvcc: golden/hvcc/hvfmidi-f86_ct06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct07-hvcc: golden/hvcc/hvfmidi-f86_ct07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct08-hvcc: golden/hvcc/hvfmidi-f86_ct08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct09-hvcc: golden/hvcc/hvfmidi-f86_ct09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct10-hvcc: golden/hvcc/hvfmidi-f86_ct10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct11-hvcc: golden/hvcc/hvfmidi-f86_ct11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct12-hvcc: golden/hvcc/hvfmidi-f86_ct12.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct13-hvcc: golden/hvcc/hvfmidi-f86_ct13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct14-hvcc: golden/hvcc/hvfmidi-f86_ct14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct15-hvcc: golden/hvcc/hvfmidi-f86_ct15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct16-hvcc: golden/hvcc/hvfmidi-f86_ct16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct20-hvcc: golden/hvcc/hvfmidi-f86_ct20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct21-hvcc: golden/hvcc/hvfmidi-f86_ct21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct22-hvcc: golden/hvcc/hvfmidi-f86_ct22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct23-hvcc: golden/hvcc/hvfmidi-f86_ct23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct24-hvcc: golden/hvcc/hvfmidi-f86_ct24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct25-hvcc: golden/hvcc/hvfmidi-f86_ct25.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct27-hvcc: golden/hvcc/hvfmidi-f86_ct27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct28-hvcc: golden/hvcc/hvfmidi-f86_ct28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct29-hvcc: golden/hvcc/hvfmidi-f86_ct29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct31-hvcc: golden/hvcc/hvfmidi-f86_ct31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct34-hvcc: golden/hvcc/hvfmidi-f86_ct34.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct35-hvcc: golden/hvcc/hvfmidi-f86_ct35.out
	exact $@ $^
	trace $@ $^

# `bendin` driven by host MIDI messages to its receiver (batch 17's forms, f86_bd*).
hvfmidi-f86_bd01-hvcc: golden/hvcc/hvfmidi-f86_bd01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd02-hvcc: golden/hvcc/hvfmidi-f86_bd02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd03-hvcc: golden/hvcc/hvfmidi-f86_bd03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd04-hvcc: golden/hvcc/hvfmidi-f86_bd04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd05-hvcc: golden/hvcc/hvfmidi-f86_bd05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd06-hvcc: golden/hvcc/hvfmidi-f86_bd06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd07-hvcc: golden/hvcc/hvfmidi-f86_bd07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd08-hvcc: golden/hvcc/hvfmidi-f86_bd08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd09-hvcc: golden/hvcc/hvfmidi-f86_bd09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd10-hvcc: golden/hvcc/hvfmidi-f86_bd10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd11-hvcc: golden/hvcc/hvfmidi-f86_bd11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd14-hvcc: golden/hvcc/hvfmidi-f86_bd14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd15-hvcc: golden/hvcc/hvfmidi-f86_bd15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd16-hvcc: golden/hvcc/hvfmidi-f86_bd16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd17-hvcc: golden/hvcc/hvfmidi-f86_bd17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd18-hvcc: golden/hvcc/hvfmidi-f86_bd18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd19-hvcc: golden/hvcc/hvfmidi-f86_bd19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd20-hvcc: golden/hvcc/hvfmidi-f86_bd20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd22-hvcc: golden/hvcc/hvfmidi-f86_bd22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd23-hvcc: golden/hvcc/hvfmidi-f86_bd23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd24-hvcc: golden/hvcc/hvfmidi-f86_bd24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd26-hvcc: golden/hvcc/hvfmidi-f86_bd26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd29-hvcc: golden/hvcc/hvfmidi-f86_bd29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd30-hvcc: golden/hvcc/hvfmidi-f86_bd30.out
	exact $@ $^
	trace $@ $^

# `pgmin` driven by host MIDI messages to its receiver (batch 17's forms, f86_pg*).
hvfmidi-f86_pg01-hvcc: golden/hvcc/hvfmidi-f86_pg01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg02-hvcc: golden/hvcc/hvfmidi-f86_pg02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg03-hvcc: golden/hvcc/hvfmidi-f86_pg03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg04-hvcc: golden/hvcc/hvfmidi-f86_pg04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg05-hvcc: golden/hvcc/hvfmidi-f86_pg05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg06-hvcc: golden/hvcc/hvfmidi-f86_pg06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg07-hvcc: golden/hvcc/hvfmidi-f86_pg07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg08-hvcc: golden/hvcc/hvfmidi-f86_pg08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg09-hvcc: golden/hvcc/hvfmidi-f86_pg09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg10-hvcc: golden/hvcc/hvfmidi-f86_pg10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg11-hvcc: golden/hvcc/hvfmidi-f86_pg11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg14-hvcc: golden/hvcc/hvfmidi-f86_pg14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg15-hvcc: golden/hvcc/hvfmidi-f86_pg15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg16-hvcc: golden/hvcc/hvfmidi-f86_pg16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg17-hvcc: golden/hvcc/hvfmidi-f86_pg17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg18-hvcc: golden/hvcc/hvfmidi-f86_pg18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg19-hvcc: golden/hvcc/hvfmidi-f86_pg19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg20-hvcc: golden/hvcc/hvfmidi-f86_pg20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg22-hvcc: golden/hvcc/hvfmidi-f86_pg22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg23-hvcc: golden/hvcc/hvfmidi-f86_pg23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg24-hvcc: golden/hvcc/hvfmidi-f86_pg24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg26-hvcc: golden/hvcc/hvfmidi-f86_pg26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg29-hvcc: golden/hvcc/hvfmidi-f86_pg29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg30-hvcc: golden/hvcc/hvfmidi-f86_pg30.out
	exact $@ $^
	trace $@ $^

# `touchin` driven by host MIDI messages to its receiver (batch 17's forms, f86_tc*).
hvfmidi-f86_tc01-hvcc: golden/hvcc/hvfmidi-f86_tc01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc02-hvcc: golden/hvcc/hvfmidi-f86_tc02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc03-hvcc: golden/hvcc/hvfmidi-f86_tc03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc04-hvcc: golden/hvcc/hvfmidi-f86_tc04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc05-hvcc: golden/hvcc/hvfmidi-f86_tc05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc06-hvcc: golden/hvcc/hvfmidi-f86_tc06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc07-hvcc: golden/hvcc/hvfmidi-f86_tc07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc08-hvcc: golden/hvcc/hvfmidi-f86_tc08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc09-hvcc: golden/hvcc/hvfmidi-f86_tc09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc10-hvcc: golden/hvcc/hvfmidi-f86_tc10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc11-hvcc: golden/hvcc/hvfmidi-f86_tc11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc14-hvcc: golden/hvcc/hvfmidi-f86_tc14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc15-hvcc: golden/hvcc/hvfmidi-f86_tc15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc16-hvcc: golden/hvcc/hvfmidi-f86_tc16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc17-hvcc: golden/hvcc/hvfmidi-f86_tc17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc18-hvcc: golden/hvcc/hvfmidi-f86_tc18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc19-hvcc: golden/hvcc/hvfmidi-f86_tc19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc20-hvcc: golden/hvcc/hvfmidi-f86_tc20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc22-hvcc: golden/hvcc/hvfmidi-f86_tc22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc23-hvcc: golden/hvcc/hvfmidi-f86_tc23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc24-hvcc: golden/hvcc/hvfmidi-f86_tc24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc26-hvcc: golden/hvcc/hvfmidi-f86_tc26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc29-hvcc: golden/hvcc/hvfmidi-f86_tc29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc30-hvcc: golden/hvcc/hvfmidi-f86_tc30.out
	exact $@ $^
	trace $@ $^

# `polytouchin` driven by host MIDI messages to its receiver (batch 17's forms, f86_pt*).
hvfmidi-f86_pt01-hvcc: golden/hvcc/hvfmidi-f86_pt01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt02-hvcc: golden/hvcc/hvfmidi-f86_pt02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt03-hvcc: golden/hvcc/hvfmidi-f86_pt03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt04-hvcc: golden/hvcc/hvfmidi-f86_pt04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt05-hvcc: golden/hvcc/hvfmidi-f86_pt05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt06-hvcc: golden/hvcc/hvfmidi-f86_pt06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt07-hvcc: golden/hvcc/hvfmidi-f86_pt07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt08-hvcc: golden/hvcc/hvfmidi-f86_pt08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt09-hvcc: golden/hvcc/hvfmidi-f86_pt09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt10-hvcc: golden/hvcc/hvfmidi-f86_pt10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt11-hvcc: golden/hvcc/hvfmidi-f86_pt11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt14-hvcc: golden/hvcc/hvfmidi-f86_pt14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt15-hvcc: golden/hvcc/hvfmidi-f86_pt15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt16-hvcc: golden/hvcc/hvfmidi-f86_pt16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt17-hvcc: golden/hvcc/hvfmidi-f86_pt17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt18-hvcc: golden/hvcc/hvfmidi-f86_pt18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt19-hvcc: golden/hvcc/hvfmidi-f86_pt19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt20-hvcc: golden/hvcc/hvfmidi-f86_pt20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt22-hvcc: golden/hvcc/hvfmidi-f86_pt22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt23-hvcc: golden/hvcc/hvfmidi-f86_pt23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt24-hvcc: golden/hvcc/hvfmidi-f86_pt24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt26-hvcc: golden/hvcc/hvfmidi-f86_pt26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt29-hvcc: golden/hvcc/hvfmidi-f86_pt29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt30-hvcc: golden/hvcc/hvfmidi-f86_pt30.out
	exact $@ $^
	trace $@ $^

# `midiin` driven by host MIDI messages to its receiver (batch 17's forms, f86_mi*).
hvfmidi-f86_mi01-hvcc: golden/hvcc/hvfmidi-f86_mi01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi02-hvcc: golden/hvcc/hvfmidi-f86_mi02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi03-hvcc: golden/hvcc/hvfmidi-f86_mi03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi04-hvcc: golden/hvcc/hvfmidi-f86_mi04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi07-hvcc: golden/hvcc/hvfmidi-f86_mi07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi08-hvcc: golden/hvcc/hvfmidi-f86_mi08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi09-hvcc: golden/hvcc/hvfmidi-f86_mi09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi10-hvcc: golden/hvcc/hvfmidi-f86_mi10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi11-hvcc: golden/hvcc/hvfmidi-f86_mi11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi12-hvcc: golden/hvcc/hvfmidi-f86_mi12.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi14-hvcc: golden/hvcc/hvfmidi-f86_mi14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi15-hvcc: golden/hvcc/hvfmidi-f86_mi15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi17-hvcc: golden/hvcc/hvfmidi-f86_mi17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi20-hvcc: golden/hvcc/hvfmidi-f86_mi20.out
	exact $@ $^
	trace $@ $^

# `midirealtimein` driven by host MIDI messages to its receiver (batch 17's forms, f86_mr*).
hvfmidi-f86_mr01-hvcc: golden/hvcc/hvfmidi-f86_mr01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr02-hvcc: golden/hvcc/hvfmidi-f86_mr02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr03-hvcc: golden/hvcc/hvfmidi-f86_mr03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr04-hvcc: golden/hvcc/hvfmidi-f86_mr04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr07-hvcc: golden/hvcc/hvfmidi-f86_mr07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr08-hvcc: golden/hvcc/hvfmidi-f86_mr08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr09-hvcc: golden/hvcc/hvfmidi-f86_mr09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr10-hvcc: golden/hvcc/hvfmidi-f86_mr10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr11-hvcc: golden/hvcc/hvfmidi-f86_mr11.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr12-hvcc: golden/hvcc/hvfmidi-f86_mr12.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr14-hvcc: golden/hvcc/hvfmidi-f86_mr14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr15-hvcc: golden/hvcc/hvfmidi-f86_mr15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr17-hvcc: golden/hvcc/hvfmidi-f86_mr17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr20-hvcc: golden/hvcc/hvfmidi-f86_mr20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr22-hvcc: golden/hvcc/hvfmidi-f86_mr22.out
	exact $@ $^
	trace $@ $^

# `[r __hv_<x>in]` alone, a user receive of a MIDI input receiver (f86_*25 / ct30 / mi16 / mr16).
hvfmidi-f86_ni25-hvcc: golden/hvcc/hvfmidi-f86_ni25.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct30-hvcc: golden/hvcc/hvfmidi-f86_ct30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd25-hvcc: golden/hvcc/hvfmidi-f86_bd25.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg25-hvcc: golden/hvcc/hvfmidi-f86_pg25.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc25-hvcc: golden/hvcc/hvfmidi-f86_tc25.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt25-hvcc: golden/hvcc/hvfmidi-f86_pt25.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi16-hvcc: golden/hvcc/hvfmidi-f86_mi16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr16-hvcc: golden/hvcc/hvfmidi-f86_mr16.out
	exact $@ $^
	trace $@ $^

# MIDI input objects with extra creation arguments (f86_*13 / ct19 / mi05 / mi06 / mr05 / mr06).
hvfmidi-f86_ni13-hvcc: golden/hvcc/hvfmidi-f86_ni13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_ct19-hvcc: golden/hvcc/hvfmidi-f86_ct19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_bd13-hvcc: golden/hvcc/hvfmidi-f86_bd13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pg13-hvcc: golden/hvcc/hvfmidi-f86_pg13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_tc13-hvcc: golden/hvcc/hvfmidi-f86_tc13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_pt13-hvcc: golden/hvcc/hvfmidi-f86_pt13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi05-hvcc: golden/hvcc/hvfmidi-f86_mi05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mi06-hvcc: golden/hvcc/hvfmidi-f86_mi06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr05-hvcc: golden/hvcc/hvfmidi-f86_mr05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f86_mr06-hvcc: golden/hvcc/hvfmidi-f86_mr06.out
	exact $@ $^
	trace $@ $^

# MIDI input receivers in sub-patches, abstractions, beside senders and signal objects (c87_*).
hvfmidi-c87_two-hvcc: golden/hvcc/hvfmidi-c87_two.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_sub-hvcc: golden/hvcc/hvfmidi-c87_sub.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_abs-hvcc: golden/hvcc/hvfmidi-c87_abs.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_snd-hvcc: golden/hvcc/hvfmidi-c87_snd.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_all8-hvcc: golden/hvcc/hvfmidi-c87_all8.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_sig-hvcc: golden/hvcc/hvfmidi-c87_sig.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_unp-hvcc: golden/hvcc/hvfmidi-c87_unp.out
	exact $@ $^
	trace $@ $^

hvfmidi-c87_r5402-hvcc: golden/hvcc/hvfmidi-c87_r5402.out
	exact $@ $^
	trace $@ $^

# `noteout` sending to the host (batch 18's forms, f87_no*).
hvfmidi-f87_no01-hvcc: golden/hvcc-sends/hvfmidi-f87_no01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no02-hvcc: golden/hvcc-sends/hvfmidi-f87_no02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no03-hvcc: golden/hvcc-sends/hvfmidi-f87_no03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no04-hvcc: golden/hvcc-sends/hvfmidi-f87_no04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no05-hvcc: golden/hvcc-sends/hvfmidi-f87_no05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no06-hvcc: golden/hvcc-sends/hvfmidi-f87_no06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no07-hvcc: golden/hvcc-sends/hvfmidi-f87_no07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no08-hvcc: golden/hvcc-sends/hvfmidi-f87_no08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no09-hvcc: golden/hvcc-sends/hvfmidi-f87_no09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no12-hvcc: golden/hvcc-sends/hvfmidi-f87_no12.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no13-hvcc: golden/hvcc-sends/hvfmidi-f87_no13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no14-hvcc: golden/hvcc-sends/hvfmidi-f87_no14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no16-hvcc: golden/hvcc-sends/hvfmidi-f87_no16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no17-hvcc: golden/hvcc-sends/hvfmidi-f87_no17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no18-hvcc: golden/hvcc-sends/hvfmidi-f87_no18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no19-hvcc: golden/hvcc-sends/hvfmidi-f87_no19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no20-hvcc: golden/hvcc-sends/hvfmidi-f87_no20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no21-hvcc: golden/hvcc-sends/hvfmidi-f87_no21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no22-hvcc: golden/hvcc-sends/hvfmidi-f87_no22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no26-hvcc: golden/hvcc-sends/hvfmidi-f87_no26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no27-hvcc: golden/hvcc-sends/hvfmidi-f87_no27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no28-hvcc: golden/hvcc-sends/hvfmidi-f87_no28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no29-hvcc: golden/hvcc-sends/hvfmidi-f87_no29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no30-hvcc: golden/hvcc-sends/hvfmidi-f87_no30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no31-hvcc: golden/hvcc-sends/hvfmidi-f87_no31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no33-hvcc: golden/hvcc-sends/hvfmidi-f87_no33.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_no34-hvcc: golden/hvcc-sends/hvfmidi-f87_no34.out
	exact $@ $^
	trace $@ $^

# `ctlout` sending to the host (batch 18's forms, f87_ct*).
hvfmidi-f87_ct01-hvcc: golden/hvcc-sends/hvfmidi-f87_ct01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct02-hvcc: golden/hvcc-sends/hvfmidi-f87_ct02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct03-hvcc: golden/hvcc-sends/hvfmidi-f87_ct03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct04-hvcc: golden/hvcc-sends/hvfmidi-f87_ct04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct05-hvcc: golden/hvcc-sends/hvfmidi-f87_ct05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct06-hvcc: golden/hvcc-sends/hvfmidi-f87_ct06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct07-hvcc: golden/hvcc-sends/hvfmidi-f87_ct07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct08-hvcc: golden/hvcc-sends/hvfmidi-f87_ct08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct09-hvcc: golden/hvcc-sends/hvfmidi-f87_ct09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct13-hvcc: golden/hvcc-sends/hvfmidi-f87_ct13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct14-hvcc: golden/hvcc-sends/hvfmidi-f87_ct14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct15-hvcc: golden/hvcc-sends/hvfmidi-f87_ct15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct17-hvcc: golden/hvcc-sends/hvfmidi-f87_ct17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct18-hvcc: golden/hvcc-sends/hvfmidi-f87_ct18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct19-hvcc: golden/hvcc-sends/hvfmidi-f87_ct19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct20-hvcc: golden/hvcc-sends/hvfmidi-f87_ct20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct21-hvcc: golden/hvcc-sends/hvfmidi-f87_ct21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct22-hvcc: golden/hvcc-sends/hvfmidi-f87_ct22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct23-hvcc: golden/hvcc-sends/hvfmidi-f87_ct23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct27-hvcc: golden/hvcc-sends/hvfmidi-f87_ct27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct28-hvcc: golden/hvcc-sends/hvfmidi-f87_ct28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct29-hvcc: golden/hvcc-sends/hvfmidi-f87_ct29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct30-hvcc: golden/hvcc-sends/hvfmidi-f87_ct30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct31-hvcc: golden/hvcc-sends/hvfmidi-f87_ct31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct32-hvcc: golden/hvcc-sends/hvfmidi-f87_ct32.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct34-hvcc: golden/hvcc-sends/hvfmidi-f87_ct34.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct35-hvcc: golden/hvcc-sends/hvfmidi-f87_ct35.out
	exact $@ $^
	trace $@ $^

# `bendout` sending to the host (batch 18's forms, f87_bd*).
hvfmidi-f87_bd01-hvcc: golden/hvcc-sends/hvfmidi-f87_bd01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd02-hvcc: golden/hvcc-sends/hvfmidi-f87_bd02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd03-hvcc: golden/hvcc-sends/hvfmidi-f87_bd03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd04-hvcc: golden/hvcc-sends/hvfmidi-f87_bd04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd05-hvcc: golden/hvcc-sends/hvfmidi-f87_bd05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd06-hvcc: golden/hvcc-sends/hvfmidi-f87_bd06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd07-hvcc: golden/hvcc-sends/hvfmidi-f87_bd07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd08-hvcc: golden/hvcc-sends/hvfmidi-f87_bd08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd09-hvcc: golden/hvcc-sends/hvfmidi-f87_bd09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd13-hvcc: golden/hvcc-sends/hvfmidi-f87_bd13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd14-hvcc: golden/hvcc-sends/hvfmidi-f87_bd14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd16-hvcc: golden/hvcc-sends/hvfmidi-f87_bd16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd18-hvcc: golden/hvcc-sends/hvfmidi-f87_bd18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd20-hvcc: golden/hvcc-sends/hvfmidi-f87_bd20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd21-hvcc: golden/hvcc-sends/hvfmidi-f87_bd21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd26-hvcc: golden/hvcc-sends/hvfmidi-f87_bd26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd27-hvcc: golden/hvcc-sends/hvfmidi-f87_bd27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd28-hvcc: golden/hvcc-sends/hvfmidi-f87_bd28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd29-hvcc: golden/hvcc-sends/hvfmidi-f87_bd29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd30-hvcc: golden/hvcc-sends/hvfmidi-f87_bd30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd31-hvcc: golden/hvcc-sends/hvfmidi-f87_bd31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd33-hvcc: golden/hvcc-sends/hvfmidi-f87_bd33.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd34-hvcc: golden/hvcc-sends/hvfmidi-f87_bd34.out
	exact $@ $^
	trace $@ $^

# `pgmout` sending to the host (batch 18's forms, f87_pg*).
hvfmidi-f87_pg01-hvcc: golden/hvcc-sends/hvfmidi-f87_pg01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg02-hvcc: golden/hvcc-sends/hvfmidi-f87_pg02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg03-hvcc: golden/hvcc-sends/hvfmidi-f87_pg03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg04-hvcc: golden/hvcc-sends/hvfmidi-f87_pg04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg05-hvcc: golden/hvcc-sends/hvfmidi-f87_pg05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg06-hvcc: golden/hvcc-sends/hvfmidi-f87_pg06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg07-hvcc: golden/hvcc-sends/hvfmidi-f87_pg07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg08-hvcc: golden/hvcc-sends/hvfmidi-f87_pg08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg09-hvcc: golden/hvcc-sends/hvfmidi-f87_pg09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg13-hvcc: golden/hvcc-sends/hvfmidi-f87_pg13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg14-hvcc: golden/hvcc-sends/hvfmidi-f87_pg14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg16-hvcc: golden/hvcc-sends/hvfmidi-f87_pg16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg18-hvcc: golden/hvcc-sends/hvfmidi-f87_pg18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg20-hvcc: golden/hvcc-sends/hvfmidi-f87_pg20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg21-hvcc: golden/hvcc-sends/hvfmidi-f87_pg21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg26-hvcc: golden/hvcc-sends/hvfmidi-f87_pg26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg27-hvcc: golden/hvcc-sends/hvfmidi-f87_pg27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg28-hvcc: golden/hvcc-sends/hvfmidi-f87_pg28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg29-hvcc: golden/hvcc-sends/hvfmidi-f87_pg29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg30-hvcc: golden/hvcc-sends/hvfmidi-f87_pg30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg31-hvcc: golden/hvcc-sends/hvfmidi-f87_pg31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg33-hvcc: golden/hvcc-sends/hvfmidi-f87_pg33.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg34-hvcc: golden/hvcc-sends/hvfmidi-f87_pg34.out
	exact $@ $^
	trace $@ $^

# `touchout` sending to the host (batch 18's forms, f87_tc*).
hvfmidi-f87_tc01-hvcc: golden/hvcc-sends/hvfmidi-f87_tc01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc02-hvcc: golden/hvcc-sends/hvfmidi-f87_tc02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc03-hvcc: golden/hvcc-sends/hvfmidi-f87_tc03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc04-hvcc: golden/hvcc-sends/hvfmidi-f87_tc04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc05-hvcc: golden/hvcc-sends/hvfmidi-f87_tc05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc06-hvcc: golden/hvcc-sends/hvfmidi-f87_tc06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc07-hvcc: golden/hvcc-sends/hvfmidi-f87_tc07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc08-hvcc: golden/hvcc-sends/hvfmidi-f87_tc08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc09-hvcc: golden/hvcc-sends/hvfmidi-f87_tc09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc13-hvcc: golden/hvcc-sends/hvfmidi-f87_tc13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc14-hvcc: golden/hvcc-sends/hvfmidi-f87_tc14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc16-hvcc: golden/hvcc-sends/hvfmidi-f87_tc16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc17-hvcc: golden/hvcc-sends/hvfmidi-f87_tc17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc18-hvcc: golden/hvcc-sends/hvfmidi-f87_tc18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc20-hvcc: golden/hvcc-sends/hvfmidi-f87_tc20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc21-hvcc: golden/hvcc-sends/hvfmidi-f87_tc21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc26-hvcc: golden/hvcc-sends/hvfmidi-f87_tc26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc27-hvcc: golden/hvcc-sends/hvfmidi-f87_tc27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc28-hvcc: golden/hvcc-sends/hvfmidi-f87_tc28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc29-hvcc: golden/hvcc-sends/hvfmidi-f87_tc29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc30-hvcc: golden/hvcc-sends/hvfmidi-f87_tc30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc31-hvcc: golden/hvcc-sends/hvfmidi-f87_tc31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc33-hvcc: golden/hvcc-sends/hvfmidi-f87_tc33.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc34-hvcc: golden/hvcc-sends/hvfmidi-f87_tc34.out
	exact $@ $^
	trace $@ $^

# `polytouchout` sending to the host (batch 18's forms, f87_pt*).
hvfmidi-f87_pt01-hvcc: golden/hvcc-sends/hvfmidi-f87_pt01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt02-hvcc: golden/hvcc-sends/hvfmidi-f87_pt02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt03-hvcc: golden/hvcc-sends/hvfmidi-f87_pt03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt04-hvcc: golden/hvcc-sends/hvfmidi-f87_pt04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt05-hvcc: golden/hvcc-sends/hvfmidi-f87_pt05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt06-hvcc: golden/hvcc-sends/hvfmidi-f87_pt06.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt07-hvcc: golden/hvcc-sends/hvfmidi-f87_pt07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt08-hvcc: golden/hvcc-sends/hvfmidi-f87_pt08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt09-hvcc: golden/hvcc-sends/hvfmidi-f87_pt09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt12-hvcc: golden/hvcc-sends/hvfmidi-f87_pt12.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt13-hvcc: golden/hvcc-sends/hvfmidi-f87_pt13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt14-hvcc: golden/hvcc-sends/hvfmidi-f87_pt14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt16-hvcc: golden/hvcc-sends/hvfmidi-f87_pt16.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt17-hvcc: golden/hvcc-sends/hvfmidi-f87_pt17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt18-hvcc: golden/hvcc-sends/hvfmidi-f87_pt18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt19-hvcc: golden/hvcc-sends/hvfmidi-f87_pt19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt20-hvcc: golden/hvcc-sends/hvfmidi-f87_pt20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt21-hvcc: golden/hvcc-sends/hvfmidi-f87_pt21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt22-hvcc: golden/hvcc-sends/hvfmidi-f87_pt22.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt26-hvcc: golden/hvcc-sends/hvfmidi-f87_pt26.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt27-hvcc: golden/hvcc-sends/hvfmidi-f87_pt27.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt28-hvcc: golden/hvcc-sends/hvfmidi-f87_pt28.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt29-hvcc: golden/hvcc-sends/hvfmidi-f87_pt29.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt30-hvcc: golden/hvcc-sends/hvfmidi-f87_pt30.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt31-hvcc: golden/hvcc-sends/hvfmidi-f87_pt31.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt33-hvcc: golden/hvcc-sends/hvfmidi-f87_pt33.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt34-hvcc: golden/hvcc-sends/hvfmidi-f87_pt34.out
	exact $@ $^
	trace $@ $^

# A user `[s __hv_midiout]` beside `[r __hv_midiout]`, and a user `[s __hv_midiout @hv_param]` (batch 18's forms,
# f87_mo21 / mo22).
hvfmidi-f87_mo21-hvcc: golden/hvcc-sends/hvfmidi-f87_mo21.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo22-hvcc: golden/hvcc-sends/hvfmidi-f87_mo22.out
	exact $@ $^
	trace $@ $^

# `midiout` sending to the host (batch 18's forms, f87_mo*; not here: f87_mo06, a symbol into the data inlet, where
# hvcc's own native and emcc builds disagree, and f87_mo11 / mo16, refused with true texts).
hvfmidi-f87_mo01-hvcc: golden/hvcc-sends/hvfmidi-f87_mo01.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo02-hvcc: golden/hvcc-sends/hvfmidi-f87_mo02.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo03-hvcc: golden/hvcc-sends/hvfmidi-f87_mo03.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo04-hvcc: golden/hvcc-sends/hvfmidi-f87_mo04.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo05-hvcc: golden/hvcc-sends/hvfmidi-f87_mo05.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo07-hvcc: golden/hvcc-sends/hvfmidi-f87_mo07.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo08-hvcc: golden/hvcc-sends/hvfmidi-f87_mo08.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo09-hvcc: golden/hvcc-sends/hvfmidi-f87_mo09.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo10-hvcc: golden/hvcc-sends/hvfmidi-f87_mo10.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo12-hvcc: golden/hvcc-sends/hvfmidi-f87_mo12.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo13-hvcc: golden/hvcc-sends/hvfmidi-f87_mo13.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo14-hvcc: golden/hvcc-sends/hvfmidi-f87_mo14.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo15-hvcc: golden/hvcc-sends/hvfmidi-f87_mo15.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo17-hvcc: golden/hvcc-sends/hvfmidi-f87_mo17.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo18-hvcc: golden/hvcc-sends/hvfmidi-f87_mo18.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo19-hvcc: golden/hvcc-sends/hvfmidi-f87_mo19.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo20-hvcc: golden/hvcc-sends/hvfmidi-f87_mo20.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo23-hvcc: golden/hvcc-sends/hvfmidi-f87_mo23.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo24-hvcc: golden/hvcc-sends/hvfmidi-f87_mo24.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_mo25-hvcc: golden/hvcc-sends/hvfmidi-f87_mo25.out
	exact $@ $^
	trace $@ $^

# A user `[s __hv_<x>out @hv_param]` of a list, sent to the host as the object's own send is (f87_*32 / ct33).
hvfmidi-f87_no32-hvcc: golden/hvcc-sends/hvfmidi-f87_no32.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pt32-hvcc: golden/hvcc-sends/hvfmidi-f87_pt32.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_tc32-hvcc: golden/hvcc-sends/hvfmidi-f87_tc32.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_bd32-hvcc: golden/hvcc-sends/hvfmidi-f87_bd32.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_pg32-hvcc: golden/hvcc-sends/hvfmidi-f87_pg32.out
	exact $@ $^
	trace $@ $^

hvfmidi-f87_ct33-hvcc: golden/hvcc-sends/hvfmidi-f87_ct33.out
	exact $@ $^
	trace $@ $^

# Two midiouts in one block, a port change between two bytes, a list of three bytes and a longer user list, and the
# order of two loadbangs, midiout's own port init and the user's (m89_*).
hvfmidi-m89_two_outs-hvcc: golden/hvcc-sends/hvfmidi-m89_two_outs.out
	exact $@ $^
	trace $@ $^

hvfmidi-m89_port_between-hvcc: golden/hvcc-sends/hvfmidi-m89_port_between.out
	exact $@ $^
	trace $@ $^

hvfmidi-m89_list3-hvcc: golden/hvcc-sends/hvfmidi-m89_list3.out
	exact $@ $^
	trace $@ $^

hvfmidi-m89_init_order-hvcc: golden/hvcc-sends/hvfmidi-m89_init_order.out
	exact $@ $^
	trace $@ $^

# MIDI output beside a signal path, on the trace and the audio (m89_out_*).
hvfmidi-m89_out_dac-hvcc: golden/hvcc-sends/hvfmidi-m89_out_dac.out
	exact $@ $^
	trace $@ $^

hvfmidi-m89_out_thru_dac-hvcc: golden/hvcc-sends/hvfmidi-m89_out_thru_dac.out
	exact $@ $^
	trace $@ $^

hvfmidi-m89_out_freq-hvcc: golden/hvcc-sends/hvfmidi-m89_out_freq.out
	exact $@ $^
	trace $@ $^

hvfmidi-m89_out_usersend-hvcc: golden/hvcc-sends/hvfmidi-m89_out_usersend.out
	exact $@ $^
	trace $@ $^

# Each MIDI input object, and a user `[r __hv_notein]`, into a signal target, on the trace and the audio (m88_*).
hvfmidi-m88_r5401-hvcc: golden/hvcc/hvfmidi-m88_r5401.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_recv_osc-hvcc: golden/hvcc/hvfmidi-m88_recv_osc.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_ctlin_osc-hvcc: golden/hvcc/hvfmidi-m88_ctlin_osc.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_bendin_sig-hvcc: golden/hvcc/hvfmidi-m88_bendin_sig.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_pgmin_line-hvcc: golden/hvcc/hvfmidi-m88_pgmin_line.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_touchin_lop-hvcc: golden/hvcc/hvfmidi-m88_touchin_lop.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_polytouch_phasor-hvcc: golden/hvcc/hvfmidi-m88_polytouch_phasor.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_midiin_binop-hvcc: golden/hvcc/hvfmidi-m88_midiin_binop.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_rtin_sig-hvcc: golden/hvcc/hvfmidi-m88_rtin_sig.out
	exact $@ $^
	trace $@ $^

# Timing: two notes in one block, a note at a block's last sample, a MIDI message before, after and with a host
# parameter's (m88_*). The two with a host parameter (`r Freq @hv_param`, `r Gain @hv_param`) also check its
# descriptor (`param-info`, their -info goldens). No row with MIDI output checks its descriptor.
hvfmidi-m88_two_notes-hvcc: golden/hvcc/hvfmidi-m88_two_notes.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_last_sample-hvcc: golden/hvcc/hvfmidi-m88_last_sample.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_midi_param_order-hvcc: golden/hvcc-info/hvfmidi-m88_midi_param_order.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfmidi-m88_midi_and_param-hvcc: golden/hvcc-info/hvfmidi-m88_midi_and_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# MIDI output (a thru) beside a signal path, on the trace and the audio (m88_out_*).
hvfmidi-m88_out_r5502-hvcc: golden/hvcc-sends/hvfmidi-m88_out_r5502.out
	exact $@ $^
	trace $@ $^

hvfmidi-m88_out_thru-hvcc: golden/hvcc-sends/hvfmidi-m88_out_thru.out
	exact $@ $^
	trace $@ $^
