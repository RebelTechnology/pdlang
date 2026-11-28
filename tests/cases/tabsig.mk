# Pd's table signal objects (tabread~, tabread4~, tabwrite~, tabosc4~, tabplay~) in libpd and pdlang mode, and
# tabplay~ in hvcc mode, vs libpd. Same row form as signal.mk. Every patch has its own dac~; each row checks the
# audio and the print trace. A patch with a patches/<patch>.events file gets those host events (the OWL channel
# names Channel-Push / Channel-A / Channel-B into its plain receives, tests/events.h).

# p146: tabread~ / tabread4~ over a read-only table.
p146a_ramp-libpd p146a_ramp-pdlang: golden/libpd/p146a_ramp.out
	exact $@ $^
	trace $@ $^

p146b_adcneg-libpd p146b_adcneg-pdlang: golden/libpd/p146b_adcneg.out
	exact $@ $^
	trace $@ $^

p146c_huge-libpd p146c_huge-pdlang: golden/libpd/p146c_huge.out
	exact $@ $^
	trace $@ $^

p146d_short-libpd p146d_short-pdlang: golden/libpd/p146d_short.out
	exact $@ $^
	trace $@ $^

p146e_two-libpd p146e_two-pdlang: golden/libpd/p146e_two.out
	exact $@ $^
	trace $@ $^

p146f_onset-libpd p146f_onset-pdlang: golden/libpd/p146f_onset.out
	exact $@ $^
	trace $@ $^

p146g_ctlidx-libpd p146g_ctlidx-pdlang: golden/libpd/p146g_ctlidx.out
	exact $@ $^
	trace $@ $^

p146h_sizes-libpd p146h_sizes-pdlang: golden/libpd/p146h_sizes.out
	exact $@ $^
	trace $@ $^

# p147: a message-driven tabwrite~ (loadbang, metro, a host receive into sel, onset, past the end, stop, an #A
# array, no reader) and its tabread~ / tabread4~ readers.
p147a_load-libpd p147a_load-pdlang: golden/libpd/p147a_load.out
	exact $@ $^
	trace $@ $^

p147b_metro-libpd p147b_metro-pdlang: golden/libpd/p147b_metro.out
	exact $@ $^
	trace $@ $^

p147c_host-libpd p147c_host-pdlang: golden/libpd/p147c_host.out
	exact $@ $^
	trace $@ $^

p147d_onset-libpd p147d_onset-pdlang: golden/libpd/p147d_onset.out
	exact $@ $^
	trace $@ $^

p147e_pastend-libpd p147e_pastend-pdlang: golden/libpd/p147e_pastend.out
	exact $@ $^
	trace $@ $^

p147f_stopmid-libpd p147f_stopmid-pdlang: golden/libpd/p147f_stopmid.out
	exact $@ $^
	trace $@ $^

p147g_arraya-libpd p147g_arraya-pdlang: golden/libpd/p147g_arraya.out
	exact $@ $^
	trace $@ $^

p147h_noreader-libpd p147h_noreader-pdlang: golden/libpd/p147h_noreader.out
	exact $@ $^
	trace $@ $^

# p148: tabosc4~ at a float or swept frequency over read-only and tabwrite~-written tables. Pd posts "number of
# points (N) not a power of 2 plus three" for a table of another size (p148c's default 100 points, p148g's 3 and
# 6); pdlang posts nothing.
p148a_const-libpd p148a_const-pdlang: golden/libpd/p148a_const.out
	exact $@ $^
	trace $@ $^

p148b_sweep-libpd p148b_sweep-pdlang: golden/libpd/p148b_sweep.out
	exact $@ $^
	trace $@ $^

p148c_default-libpd p148c_default-pdlang: golden/libpd/p148c_default.out
	exact $@ $^
	trace-except $@ $^ "not a power of 2 plus three"

p148d_host-libpd p148d_host-pdlang: golden/libpd/p148d_host.out
	exact $@ $^
	trace $@ $^

p148e_two-libpd p148e_two-pdlang: golden/libpd/p148e_two.out
	exact $@ $^
	trace $@ $^

p148f_metro-libpd p148f_metro-pdlang: golden/libpd/p148f_metro.out
	exact $@ $^
	trace $@ $^

p148g_sizes-libpd p148g_sizes-pdlang: golden/libpd/p148g_sizes.out
	exact $@ $^
	trace-except $@ $^ "not a power of 2 plus three"

p148h_hostfreq-libpd p148h_hostfreq-pdlang: golden/libpd/p148h_hostfreq.out
	exact $@ $^
	trace $@ $^

p148i_fast-libpd p148i_fast-pdlang: golden/libpd/p148i_fast.out
	exact $@ $^
	trace $@ $^

# p149: tabplay~ driven by bang / float / list / stop (loadbang, metro, a host receive into sel) over read-only
# and tabwrite~-written tables. hvcc mode lowers tabplay~ as Pd's class (a vanilla row of docs/DESIGN-compat.md),
# so the p149 / p150 rows also run in hvcc mode against the libpd golden, except six rows whose cause is no
# tabplay~ one: hvcc's size-less `table` has 0 points where Pd's has 100 (p149f); the table is written from osc~,
# whose hvcc kernel is not Pd's (p150f); `delread~ ... 0` ms is refused in hvcc mode (p150g, p150h, p150i); the hvcc
# queue route lowers no threshold~ (p150j).
p149a_load-libpd p149a_load-pdlang p149a_load-hvcc: golden/libpd/p149a_load.out
	exact $@ $^
	trace $@ $^

p149b_list-libpd p149b_list-pdlang p149b_list-hvcc: golden/libpd/p149b_list.out
	exact $@ $^
	trace $@ $^

p149c_float-libpd p149c_float-pdlang p149c_float-hvcc: golden/libpd/p149c_float.out
	exact $@ $^
	trace $@ $^

p149d_stop-libpd p149d_stop-pdlang p149d_stop-hvcc: golden/libpd/p149d_stop.out
	exact $@ $^
	trace $@ $^

p149e_pastend-libpd p149e_pastend-pdlang p149e_pastend-hvcc: golden/libpd/p149e_pastend.out
	exact $@ $^
	trace $@ $^

p149f_default-libpd p149f_default-pdlang: golden/libpd/p149f_default.out
	exact $@ $^
	trace $@ $^

p149g_host-libpd p149g_host-pdlang: golden/libpd/p149g_host.out
	exact $@ $^
	trace $@ $^

# hvcc mode's tabwrite~ (hvcc's kernel) writes the table tabplay~ plays.
p149g_host-hvcc: golden/libpd/p149g_host.out
	snr $@ $^ 133.2
	trace $@ $^

p149h_two-libpd p149h_two-pdlang p149h_two-hvcc: golden/libpd/p149h_two.out
	exact $@ $^
	trace $@ $^

# p150: tabplay~'s right (done) outlet into a print, a counter, a delay and its own inlet; stop and an onset past
# the end (no bang); delread~ order with table readers as delwrite~ sources.
p150a_print-libpd p150a_print-pdlang p150a_print-hvcc: golden/libpd/p150a_print.out
	exact $@ $^
	trace $@ $^

p150b_loop-libpd p150b_loop-pdlang p150b_loop-hvcc: golden/libpd/p150b_loop.out
	exact $@ $^
	trace $@ $^

p150c_count-libpd p150c_count-pdlang p150c_count-hvcc: golden/libpd/p150c_count.out
	exact $@ $^
	trace $@ $^

p150d_stop-libpd p150d_stop-pdlang p150d_stop-hvcc: golden/libpd/p150d_stop.out
	exact $@ $^
	trace $@ $^

p150e_pastend-libpd p150e_pastend-pdlang p150e_pastend-hvcc: golden/libpd/p150e_pastend.out
	exact $@ $^
	trace $@ $^

p150f_written-libpd p150f_written-pdlang: golden/libpd/p150f_written.out
	exact $@ $^
	trace $@ $^

p150g_delorder-libpd p150g_delorder-pdlang: golden/libpd/p150g_delorder.out
	exact $@ $^
	trace $@ $^

p150h_delorder2-libpd p150h_delorder2-pdlang: golden/libpd/p150h_delorder2.out
	exact $@ $^
	trace $@ $^

p150i_tpdel-libpd p150i_tpdel-pdlang: golden/libpd/p150i_tpdel.out
	exact $@ $^
	trace $@ $^

p150j_nosig-libpd p150j_nosig-pdlang: golden/libpd/p150j_nosig.out
	exact $@ $^
	trace $@ $^

# p151: tabosc4~'s phase inlet (Pd's tabosc4_tilde_ft1) from loadbang, a metro hard sync, a host receive,
# out-of-range phases, two in one tick, a tabplay~ done outlet, a written table and a list.
p151a_load-libpd p151a_load-pdlang: golden/libpd/p151a_load.out
	exact $@ $^
	trace $@ $^

p151b_sync-libpd p151b_sync-pdlang: golden/libpd/p151b_sync.out
	exact $@ $^
	trace $@ $^

p151c_host-libpd p151c_host-pdlang: golden/libpd/p151c_host.out
	exact $@ $^
	trace $@ $^

p151d_range-libpd p151d_range-pdlang: golden/libpd/p151d_range.out
	exact $@ $^
	trace $@ $^

p151e_two-libpd p151e_two-pdlang: golden/libpd/p151e_two.out
	exact $@ $^
	trace $@ $^

p151f_tabplay-libpd p151f_tabplay-pdlang: golden/libpd/p151f_tabplay.out
	exact $@ $^
	trace $@ $^

p151g_written-libpd p151g_written-pdlang: golden/libpd/p151g_written.out
	exact $@ $^
	trace $@ $^

p151h_list-libpd p151h_list-pdlang: golden/libpd/p151h_list.out
	exact $@ $^
	trace $@ $^

# p152: a float tabosc4~ frequency (loadbang, metro, a host receive, line, with the phase inlet, beside a
# tabread4~) over a readers-first tabwrite~-written table.
p152a_load-libpd p152a_load-pdlang: golden/libpd/p152a_load.out
	exact $@ $^
	trace $@ $^

p152b_metro-libpd p152b_metro-pdlang: golden/libpd/p152b_metro.out
	exact $@ $^
	trace $@ $^

p152c_host-libpd p152c_host-pdlang: golden/libpd/p152c_host.out
	exact $@ $^
	trace $@ $^

p152d_line-libpd p152d_line-pdlang: golden/libpd/p152d_line.out
	exact $@ $^
	trace $@ $^

p152e_phase-libpd p152e_phase-pdlang: golden/libpd/p152e_phase.out
	exact $@ $^
	trace $@ $^

p152f_two-libpd p152f_two-pdlang: golden/libpd/p152f_two.out
	exact $@ $^
	trace $@ $^

# p153: a user's own `sig~ 0` created last into a tabosc4~ (over a written and a read-only table, beside an
# inserted one).
p153a_usersig0-libpd p153a_usersig0-pdlang: golden/libpd/p153a_usersig0.out
	exact $@ $^
	trace $@ $^

p153b_readonly-libpd p153b_readonly-pdlang: golden/libpd/p153b_readonly.out
	exact $@ $^
	trace $@ $^

p153c_mixed-libpd p153c_mixed-pdlang: golden/libpd/p153c_mixed.out
	exact $@ $^
	trace $@ $^

p153d_clock-libpd p153d_clock-pdlang: golden/libpd/p153d_clock.out
	exact $@ $^
	trace $@ $^

p153e_gui-libpd p153e_gui-pdlang: golden/libpd/p153e_gui.out
	exact $@ $^
	trace $@ $^

# Host events (tests/events.h): a bang and a float into plain receives that print, at frame 0 and later frames,
# the float also into a sig~ to the dac~.
pevents_rprint-libpd pevents_rprint-pdlang pevents_rprint-hvcc: golden/libpd/pevents_rprint.out
	exact $@ $^
	trace $@ $^
