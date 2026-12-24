# hvcc's tests/test_midi.py and tests/test_midi_out.py vectors and pdlang's own hvcc-mode MIDI probes: host MIDI input
# (the `__hv_<x>in` receivers of notein, ctlin, bendin, pgmin, touchin, polytouchin) and host MIDI output (noteout,
# ctlout, bendout, pgmout, touchout, polytouchout: hvcc's send hook), in hvcc mode vs mainline hvcc's own C (the hvcc
# goldens, golden/hvcc/; tests/README.md). Every row's trace is line-exact and its audio exact, and each also runs on
# wasm32 and thumbv7em (the derived rows).
#
# The vectors: the patches of hvcc's tests/pd/midi and tests/pd/midi_out, verbatim (tests/PROVENANCE), but the two
# whose tests hvcc's own suite skips (test_midiin, test_midiout). Each is driven by the host calls hvcc's
# tests/src/test_midi.cpp makes (test_midi_out.cpp's main is the same),
# crates/pdlang-codegen/testdata/midiin/midi_test_events.txt (made from the .mid file test_midi.cpp reads,
# tests/tools/midi_vectors.py --make-events): its 164 sends, every one before the first block, are the
# patch's .events file, a list to each receiver's hash at frame 0 (the one value that main leaves undefined, the
# second float of its MIDIREALTIMEIN send, is 0, as both of that file's drivers send). The midi_out
# patches have -sends goldens: their goldens' and rows' traces hold each host send, `send 0x<hash>: <floats>`
# (hvcc's HV_HASH_NOTEOUT 0x0d1d4ac2, HV_HASH_CTLOUT 0xe5e2a040, ...). hvcc's own test renders 1 block of 1024 frames;
# each golden's trace over those frames equals hvcc's .golden.txt of the patch line for line (the send lines as
# test_midi_out.cpp's sendHook prints them, by name with %.0f).
#
# The probes (p54a-d, j32-j34: input; p55a-e, j35b, j36, j37: output, with -sends goldens): two notes at one instant,
# a channel filter chain, a host message against a del due at its time, touchin's integer, bend / pgm with channel
# filters, a retrigger through del, touch against a metro, two outputs at one instant, noteout from a del, bendout's
# channel against a print, noteout beside a receive of the same note, an osc~ beside the vector list, ctlout's cold
# arguments, a metro into two outputs, clamped and rounded lists. Each had a hand-written trace over its first 1024
# frames, which its golden's trace equals; p54c's host calls came after a first call of 480 frames, which here are
# sent at frame 448 with the delay that lands them at the same sample (0.66667 ms is 32 samples at 48 kHz).

# hvcc's test_midi vectors: host MIDI input.
hvmidi-test-notein-hvcc: golden/hvcc/hvmidi-test-notein.out
	exact $@ $^
	trace $@ $^

hvmidi-test-notein-channel-hvcc: golden/hvcc/hvmidi-test-notein-channel.out
	exact $@ $^
	trace $@ $^

hvmidi-test-ctlin-hvcc: golden/hvcc/hvmidi-test-ctlin.out
	exact $@ $^
	trace $@ $^

hvmidi-test-ctlin-controller-hvcc: golden/hvcc/hvmidi-test-ctlin-controller.out
	exact $@ $^
	trace $@ $^

hvmidi-test-ctlin-controller-channel-hvcc: golden/hvcc/hvmidi-test-ctlin-controller-channel.out
	exact $@ $^
	trace $@ $^

hvmidi-test-bendin-hvcc: golden/hvcc/hvmidi-test-bendin.out
	exact $@ $^
	trace $@ $^

hvmidi-test-bendin-channel-hvcc: golden/hvcc/hvmidi-test-bendin-channel.out
	exact $@ $^
	trace $@ $^

hvmidi-test-polytouchin-hvcc: golden/hvcc/hvmidi-test-polytouchin.out
	exact $@ $^
	trace $@ $^

hvmidi-test-polytouchin-channel-hvcc: golden/hvcc/hvmidi-test-polytouchin-channel.out
	exact $@ $^
	trace $@ $^

hvmidi-test-pgmin-hvcc: golden/hvcc/hvmidi-test-pgmin.out
	exact $@ $^
	trace $@ $^

hvmidi-test-pgmin-channel-hvcc: golden/hvcc/hvmidi-test-pgmin-channel.out
	exact $@ $^
	trace $@ $^

hvmidi-test-touchin-hvcc: golden/hvcc/hvmidi-test-touchin.out
	exact $@ $^
	trace $@ $^

hvmidi-test-touchin-channel-hvcc: golden/hvcc/hvmidi-test-touchin-channel.out
	exact $@ $^
	trace $@ $^

# hvcc's test_midi_out vectors: host MIDI output.
hvmidi-test-noteout-hvcc: golden/hvcc-sends/hvmidi-test-noteout.out
	exact $@ $^
	trace $@ $^

hvmidi-test-noteout-pack-hvcc: golden/hvcc-sends/hvmidi-test-noteout-pack.out
	exact $@ $^
	trace $@ $^

hvmidi-test-noteout-pack-chan-hvcc: golden/hvcc-sends/hvmidi-test-noteout-pack-chan.out
	exact $@ $^
	trace $@ $^

hvmidi-test-ctlout-hvcc: golden/hvcc-sends/hvmidi-test-ctlout.out
	exact $@ $^
	trace $@ $^

hvmidi-test-ctlout-pack-hvcc: golden/hvcc-sends/hvmidi-test-ctlout-pack.out
	exact $@ $^
	trace $@ $^

hvmidi-test-polytouchout-hvcc: golden/hvcc-sends/hvmidi-test-polytouchout.out
	exact $@ $^
	trace $@ $^

hvmidi-test-polytouchout-pack-hvcc: golden/hvcc-sends/hvmidi-test-polytouchout-pack.out
	exact $@ $^
	trace $@ $^

hvmidi-test-pgmout-hvcc: golden/hvcc-sends/hvmidi-test-pgmout.out
	exact $@ $^
	trace $@ $^

hvmidi-test-pgmout-pack-hvcc: golden/hvcc-sends/hvmidi-test-pgmout-pack.out
	exact $@ $^
	trace $@ $^

hvmidi-test-touchout-hvcc: golden/hvcc-sends/hvmidi-test-touchout.out
	exact $@ $^
	trace $@ $^

hvmidi-test-touchout-pack-hvcc: golden/hvcc-sends/hvmidi-test-touchout-pack.out
	exact $@ $^
	trace $@ $^

hvmidi-test-bendout-hvcc: golden/hvcc-sends/hvmidi-test-bendout.out
	exact $@ $^
	trace $@ $^

hvmidi-test-bendout-pack-hvcc: golden/hvcc-sends/hvmidi-test-bendout-pack.out
	exact $@ $^
	trace $@ $^

# pdlang's probes: host MIDI input.
hvmidi-p54a_two_notein-hvcc: golden/hvcc/hvmidi-p54a_two_notein.out
	exact $@ $^
	trace $@ $^

hvmidi-p54b_chan_filter_chain-hvcc: golden/hvcc/hvmidi-p54b_chan_filter_chain.out
	exact $@ $^
	trace $@ $^

hvmidi-p54c_host_vs_del-hvcc: golden/hvcc/hvmidi-p54c_host_vs_del.out
	exact $@ $^
	trace $@ $^

hvmidi-p54d_touch_int-hvcc: golden/hvcc/hvmidi-p54d_touch_int.out
	exact $@ $^
	trace $@ $^

hvmidi-j32_bend_pgm_filter-hvcc: golden/hvcc/hvmidi-j32_bend_pgm_filter.out
	exact $@ $^
	trace $@ $^

hvmidi-j33_notein_retrigger_del-hvcc: golden/hvcc/hvmidi-j33_notein_retrigger_del.out
	exact $@ $^
	trace $@ $^

hvmidi-j34_touch_vs_metro-hvcc: golden/hvcc/hvmidi-j34_touch_vs_metro.out
	exact $@ $^
	trace $@ $^

# pdlang's probes: host MIDI output.
hvmidi-p55a_two_outs_one_instant-hvcc: golden/hvcc-sends/hvmidi-p55a_two_outs_one_instant.out
	exact $@ $^
	trace $@ $^

hvmidi-p55b_noteout_from_del-hvcc: golden/hvcc-sends/hvmidi-p55b_noteout_from_del.out
	exact $@ $^
	trace $@ $^

hvmidi-p55c_bendout_chan_vs_print-hvcc: golden/hvcc-sends/hvmidi-p55c_bendout_chan_vs_print.out
	exact $@ $^
	trace $@ $^

hvmidi-p55d_noteout_and_receive-hvcc: golden/hvcc-sends/hvmidi-p55d_noteout_and_receive.out
	exact $@ $^
	trace $@ $^

hvmidi-p55e_r54_04_with_osc-hvcc: golden/hvcc-sends/hvmidi-p55e_r54_04_with_osc.out
	exact $@ $^
	trace $@ $^

hvmidi-j35b_ctlout_args_cold_wired-hvcc: golden/hvcc-sends/hvmidi-j35b_ctlout_args_cold_wired.out
	exact $@ $^
	trace $@ $^

hvmidi-j36_metro_two_outs-hvcc: golden/hvcc-sends/hvmidi-j36_metro_two_outs.out
	exact $@ $^
	trace $@ $^

hvmidi-j37_clamp_round_lists-hvcc: golden/hvcc-sends/hvmidi-j37_clamp_round_lists.out
	exact $@ $^
	trace $@ $^
