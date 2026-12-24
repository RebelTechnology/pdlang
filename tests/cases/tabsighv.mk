# hvcc mode's table signal objects vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md):
# `tabread~` / `tabread4~` (hvcc's libs/pd graphs), `tabwrite~` and the readers over the table it writes, and
# `tabosc4~` (libs/pd/tabosc4~.pd). Each patch is built with --host-receive-all (the rows' hvcc golden switches it
# on, rules.mk) and judged on its audio (`exact`) and its print trace (`trace`; no patch prints). None has `noise~`,
# `random`, `adc~` or host events. hvcc's tables are not Pd's (a short `#A` row sizes hvcc's table, `table` has an
# extra cleared point, `tabwrite~`'s `clear` restarts the head), so these rows have no libpd or pdlang mode.

# p164: tabread~ / tabread4~ over tables nothing writes.
# p164a: both readers over an 8-point #A array, a ramp from -1 to 9 (both clamps, fractional for tabread4~).
p164a_ramp-hvcc: golden/hvcc/p164a_ramp.out
	exact $@ $^
	trace $@ $^

# p164b: an #X array of size 8 with 3 #A values: hvcc's table is 3 points, Pd's 8.
p164b_fewer-hvcc: golden/hvcc/p164b_fewer.out
	exact $@ $^
	trace $@ $^

# p164c: a `table` object (zeros), its readers summed with an osc~ so the output is audible.
p164c_table-hvcc: golden/hvcc/p164c_table.out
	exact $@ $^
	trace $@ $^

# p164d: negative and past-the-end indices, a ramp from -40 to +40 over 8 points.
p164d_wide-hvcc: golden/hvcc/p164d_wide.out
	exact $@ $^
	trace $@ $^

# p164e: sig~ constants: fractional, negative, past the end, huge.
p164e_sig-hvcc: golden/hvcc/p164e_sig.out
	exact $@ $^
	trace $@ $^

# p164f: a receive into sig~ (a loadbang sends it 4.6 through `s pin`): the index arrives as a control message.
p164f_recv-hvcc: golden/hvcc/p164f_recv.out
	exact $@ $^
	trace $@ $^

# p164g: tabread4~ over tables of 1-3 points (a 1-point `table`, #A arrays of 2 and 3 points), tabread~ over a
# 1-point #A array.
p164g_short-hvcc: golden/hvcc/p164g_short.out
	exact $@ $^
	trace $@ $^

# p164h: an osc~ index (smooth fractional positions both ways) into a 64-point #A table.
p164h_osc-hvcc: golden/hvcc/p164h_osc.out
	exact $@ $^
	trace $@ $^

# p164i: an unconnected reader inlet (hvcc's zero buffer) and a reader of an #X array with no #A values.
p164i_noin-hvcc: golden/hvcc/p164i_noin.out
	exact $@ $^
	trace $@ $^

# p164j: two readers of one table fed by a sum of two ramps (fan-in into the index).
p164j_fanin-hvcc: golden/hvcc/p164j_fanin.out
	exact $@ $^
	trace $@ $^

# p164k: a reader's output through more signal math (the reader inside a larger graph).
p164k_chain-hvcc: golden/hvcc/p164k_chain.out
	exact $@ $^
	trace $@ $^

# p164l: a signal into tabread4~'s inlet 1 (Pd's onset; hvcc's control inlet there does nothing).
p164l_onset-hvcc: golden/hvcc/p164l_onset.out
	exact $@ $^
	trace $@ $^

# p165: tabwrite~ and its readers.
# p165a: a loadbang starts the writer at sample 0; 100 points, read back over 120 (the clamp holds the last).
p165a_lb-hvcc: golden/hvcc/p165a_lb.out
	exact $@ $^
	trace $@ $^

# p165b: a receive bang (`del 7` -> `s go` -> `r go`), a start at a sample inside a block.
p165b_recv-hvcc: golden/hvcc/p165b_recv.out
	exact $@ $^
	trace $@ $^

# p165c: a float onset (`[37(`: hvcc restarts the head at 0) after `del 3`, over a sine.
p165c_float-hvcc: golden/hvcc/p165c_float.out
	exact $@ $^
	trace $@ $^

# p165d: stopped by `stop` after 1.5 ms (72 samples of 500 written).
p165d_stop-hvcc: golden/hvcc/p165d_stop.out
	exact $@ $^
	trace $@ $^

# p165e: `start 37`: written from point 37 to the end.
p165e_onset-hvcc: golden/hvcc/p165e_onset.out
	exact $@ $^
	trace $@ $^

# p165f: restarted while writing, a `metro 2` into a 200-point table.
p165f_restart-hvcc: golden/hvcc/p165f_restart.out
	exact $@ $^
	trace $@ $^

# p165g: `clear` 2 ms after the start (hvcc restarts the head at 0; the table is not cleared).
p165g_clear-hvcc: golden/hvcc/p165g_clear.out
	exact $@ $^
	trace $@ $^

# p165h: tabread4~ at a fractional index (63.3 per cycle), the writer recording a ramp.
p165h_frac-hvcc: golden/hvcc/p165h_frac.out
	exact $@ $^
	trace $@ $^

# p165i: a reader before the writer in hvcc's order, feeding the writer's input (a loop through the table);
# `start` every 3 ms rewrites it from the reader's own output.
p165i_before-hvcc: golden/hvcc/p165i_before.out
	exact $@ $^
	trace $@ $^

# p165j: an `#X array` with `#A` rows (hvcc's table: the 16 values); `start 4` writes 12 of them.
p165j_array-hvcc: golden/hvcc/p165j_array.out
	exact $@ $^
	trace $@ $^

# p165k: rendered at 44.1 kHz (its golden's -sr44100): a 441-point table, a start every 7 ms (44.1 samples per ms
# is inexact in binary32).
p165k_sr-hvcc: golden/hvcc-sr44100/p165k_sr.out
	exact $@ $^
	trace $@ $^
p165k_sr-libpd p165k_sr-pdlang: golden/libpd-sr44100/p165k_sr.out
	exact $@ $^
	trace $@ $^

# p165k_sr48: a copy of p165k_sr with no rate qualifier, the same patch at 48 kHz.
p165k_sr48-hvcc: golden/hvcc/p165k_sr48.out
	exact $@ $^
	trace $@ $^

# p165l: the readers before the writer in the file (lower node numbers) but after it in hvcc's order.
p165l_order-hvcc: golden/hvcc/p165l_order.out
	exact $@ $^
	trace $@ $^

# p165m: onsets past the end and below 0 (`start 500` into 100 points, `start -3`, `start 99.5`), then a bang.
p165m_edges-hvcc: golden/hvcc/p165m_edges.out
	exact $@ $^
	trace $@ $^

# p165n: a `*~` straight into the writer, a `metro 4` restarting it.
p165n_mul-hvcc: golden/hvcc/p165n_mul.out
	exact $@ $^
	trace $@ $^

# t101: tabwrite~ shapes over a phasor~ 1000, read back by a tabread~: a loadbang start (start0), a `stop` after
# 10 ms (stop), a 700-point table written to its end (end), `start 300` (startf), a float 300 (float), a `metro 7`
# after `del 3.3` (metro).
t101_start0-hvcc: golden/hvcc/t101_start0.out
	exact $@ $^
	trace $@ $^

t101_stop-hvcc: golden/hvcc/t101_stop.out
	exact $@ $^
	trace $@ $^

t101_end-hvcc: golden/hvcc/t101_end.out
	exact $@ $^
	trace $@ $^

t101_startf-hvcc: golden/hvcc/t101_startf.out
	exact $@ $^
	trace $@ $^

t101_float-hvcc: golden/hvcc/t101_float.out
	exact $@ $^
	trace $@ $^

t101_metro-hvcc: golden/hvcc/t101_metro.out
	exact $@ $^
	trace $@ $^

# p192: tabosc4~.
# p192a: a constant frequency message at load.
p192a_const-hvcc: golden/hvcc/p192a_const.out
	exact $@ $^
	trace $@ $^

# p192b: a signal frequency.
p192b_sig-hvcc: golden/hvcc/p192b_sig.out
	exact $@ $^
	trace $@ $^

# p192c: a frequency that moves (FM from an osc~), over a table of 37 points (not a power of two).
p192c_fm-hvcc: golden/hvcc/p192c_fm.out
	exact $@ $^
	trace $@ $^

# p192d: a receive: `s pin` at load, then 1234 after 5 ms and 55.5 after 11 ms.
p192d_recv-hvcc: golden/hvcc/p192d_recv.out
	exact $@ $^
	trace $@ $^

# p192e: a negative frequency (hvcc's phasor wraps into [0, 1)).
p192e_neg-hvcc: golden/hvcc/p192e_neg.out
	exact $@ $^
	trace $@ $^

# p192f: tables of 4 and 5 points (2 and 3 interpolation segments), one per channel.
p192f_small-hvcc: golden/hvcc/p192f_small.out
	exact $@ $^
	trace $@ $^

# p192g: a 2-point table (every phase reads point 0).
p192g_two-hvcc: golden/hvcc/p192g_two.out
	exact $@ $^
	trace $@ $^

# p192h: a 1000-point table at a high frequency (several points per sample).
p192h_wide-hvcc: golden/hvcc/p192h_wide.out
	exact $@ $^
	trace $@ $^

# p192i: the last points: a tiny negative frequency starts the phase just below 1, for many samples.
p192i_last-hvcc: golden/hvcc/p192i_last.out
	exact $@ $^
	trace $@ $^

# p192j: a table a `tabwrite~` writes (restarted by a `metro 3`), read back by the tabosc4~.
p192j_written-hvcc: golden/hvcc/p192j_written.out
	exact $@ $^
	trace $@ $^

# p192k: the phase inlet: a constant-frequency oscillator whose phase is set to 0.25 after 2 ms and 0.9 after 7 ms.
p192k_phase-hvcc: golden/hvcc/p192k_phase.out
	exact $@ $^
	trace $@ $^

# p192l: tabosc4~ into the rest of the graph (`*~ 0.5` -> `+~` with a second tabosc4~), and an unconnected
# frequency inlet (frequency 0: point 0).
p192l_mix-hvcc: golden/hvcc/p192l_mix.out
	exact $@ $^
	trace $@ $^

# p358: the table objects inside a signal sub-patch, which hvcc runs contiguously at its place in its parent's
# signal order.
# p358a: a root tabwrite~ (restarted every 3 ms) and its tabread~ / tabread4~ readers in a sub-patch, the writer's
# boxes created first.
p358a_rootw-hvcc: golden/hvcc/p358a_rootw.out
	exact $@ $^
	trace $@ $^

# p358b: p358a with the readers' sub-patch created before the writer's boxes.
p358b_subfirst-hvcc: golden/hvcc/p358b_subfirst.out
	exact $@ $^
	trace $@ $^

# p358c: the writer in one sub-patch (its bang through a control inlet, its signal through an inlet~), the readers
# in another.
p358c_subw-hvcc: golden/hvcc/p358c_subw.out
	exact $@ $^
	trace $@ $^

# p358d: both readers in a sub-patch over an 8-point #A array nothing writes, a ramp from -1 to 9.
p358d_unwr-hvcc: golden/hvcc/p358d_unwr.out
	exact $@ $^
	trace $@ $^

# p358e: the reader in a sub-patch feeding the root writer's input (the reader runs first: a loop through the table).
p358e_loop-hvcc: golden/hvcc/p358e_loop.out
	exact $@ $^
	trace $@ $^

# p358f: the writer in a sub-patch, fed by a root reader (the reader runs first), `start` through its control inlet.
p358f_subwloop-hvcc: golden/hvcc/p358f_subwloop.out
	exact $@ $^
	trace $@ $^

# p358g: a root tabosc4~ over the table its tabwrite~ writes from a sub-patch.
p358g_osc-hvcc: golden/hvcc/p358g_osc.out
	exact $@ $^
	trace $@ $^

# p359: the table objects beside a delay line inside a signal sub-patch (docs/DESIGN-delay.md section 13). Each
# tabwrite~ is restarted every 3 ms over a 100-point `table`, read through a 50 Hz ramp from 0 to 120.
# p359a: ChiptuneGroovebox's shape: a root writer, its tabread~ in one sub-patch feeding a delwrite~ / delread~
# (20 ms) pair in another.
p359a_chip-hvcc: golden/hvcc/p359a_chip.out
	exact $@ $^
	trace $@ $^

# p359b: order-free: a root writer / reader pair sharing no signal path with a sub-patch delay line (1 ms).
p359b_free-hvcc: golden/hvcc/p359b_free.out
	exact $@ $^
	trace $@ $^

# p359c: the writer inside the sub-patch that holds the delay line (1 ms), the reader in another sub-patch.
p359c_subw-hvcc: golden/hvcc/p359c_subw.out
	exact $@ $^
	trace $@ $^

# p359d: a tabread4~ reader in a sub-patch feeding a delwrite~ in another, read back by a delread~ (1 ms) and a
# vd~ (3 ms).
p359d_tr4-hvcc: golden/hvcc/p359d_tr4.out
	exact $@ $^
	trace $@ $^

# p359e: the writer's input reads the delay line: a sub-patch delwrite~ / delread~ (2 ms) pair's output recorded at
# the root, its reader in another sub-patch.
p359e_dlin-hvcc: golden/hvcc/p359e_dlin.out
	exact $@ $^
	trace $@ $^

# p359f: a root tabread~ that sets a sub-patch vd~'s delay time (1 + 4 x the table's value, in ms).
p359f_vdtime-hvcc: golden/hvcc/p359f_vdtime.out
	exact $@ $^
	trace $@ $^

# p359g: the reader runs before its writer: a tabread~ in one sub-patch feeds a delwrite~ in another, whose second
# line's delread~ (5 ms) the root writer records.
p359g_late-hvcc: golden/hvcc/p359g_late.out
	exact $@ $^
	trace $@ $^
