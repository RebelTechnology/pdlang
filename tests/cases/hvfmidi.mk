# pdlang's hvcc-mode probes of the forms batches' MIDI input objects (notein, ctlin, bendin, pgmin, touchin,
# polytouchin, midiin, midirealtimein, with and without arguments, and `[r __hv_<x>in]` alone, in sub-patches,
# abstractions and beside senders and signal objects), driven by host MIDI messages to hvcc's MIDI input receivers,
# in hvcc mode vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md). Every row's trace is
# line-exact and its audio exact, and each also runs on wasm32 and thumbv7em (the derived rows).
#
# Each probe's .events file is the event list its host ran: hvcc's test_midi.cpp calls, `sendMessageToReceiverV` to a
# receiver's hash between `hv_processInline` calls of 1024 frames. A send at frame C with delay d is the line at the
# tick F before C with delay (C - F) / 48 + d ms, rounded up at four decimals (the same sample on both sides), a list
# of its floats to the receiver's hash (`0x67e37ca3` is `__hv_notein`, `0x41be0f9c` `__hv_ctlin`, `0x3083f0f7`
# `__hv_bendin`, `0x2e1ea03d` `__hv_pgmin`, `0x553925bd` `__hv_touchin`, `0xbc530f59` `__hv_polytouchin`,
# `0x149631be` `__hv_midiin`, `0x6fff0bcf` `__hv_midirealtimein`), as cases/hvmidi.mk sends them. Each probe had a
# hand-written trace over the frames its event list ran, which its golden's trace equals line for line over those
# frames.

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
