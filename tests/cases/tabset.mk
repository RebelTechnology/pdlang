# A constant `set` that leaves the signal readers `tabread~` / `tabread4~` with no array, in libpd and pdlang mode
# (docs/DESIGN-symbols.md S5): a `set` naming no table of the patch (Pd's "NAME: no such array" at the `set`), a `set`
# with no argument (Pd unsets the name, no post) and a `set` with a float argument ("expected symbolic array name, got
# number instead"); Pd's `arrayvec_set` (src/d_array.c at f009fd8d) runs each, and the reader then reads 0 until a
# later `set` names a table. Each patch reads table `tsa` (8 points) from a `phasor~ 110`, scaled into both `dac~`
# channels; each row checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# A loadbang `set` (the reader, a `set` target, builds on the run-time queue): the `set` at load, so the reader reads 0
# from the start (the post at time 0). A tabread~ and a tabread4~ row of each.
ptset_a_unk-libpd ptset_a_unk-pdlang: golden/libpd/ptset_a_unk.out
	exact $@ $^
	trace $@ $^

ptset_b_empty-libpd ptset_b_empty-pdlang: golden/libpd/ptset_b_empty.out
	exact $@ $^
	trace $@ $^

ptset_c_num4-libpd ptset_c_num4-pdlang: golden/libpd/ptset_c_num4.out
	exact $@ $^
	trace $@ $^

ptset_g_unk4-libpd ptset_g_unk4-pdlang: golden/libpd/ptset_g_unk4.out
	exact $@ $^
	trace $@ $^

ptset_h_empty4-libpd ptset_h_empty4-pdlang: golden/libpd/ptset_h_empty4.out
	exact $@ $^
	trace $@ $^

ptset_i_num-libpd ptset_i_num-pdlang: golden/libpd/ptset_i_num.out
	exact $@ $^
	trace $@ $^

# The run-time queue: `[r pin]` -> `[delay 10]` -> the `set`, the host sending `pin` twice; the reader reads `tsa`
# until the first `set`. The last box sends `set zzz, set tsb`: the post, then `tsb`'s points.
ptset_d_qunk4-libpd ptset_d_qunk4-pdlang: golden/libpd/ptset_d_qunk4.out
	exact $@ $^
	trace $@ $^

ptset_e_qempty-libpd ptset_e_qempty-pdlang: golden/libpd/ptset_e_qempty.out
	exact $@ $^
	trace $@ $^

ptset_f_qback-libpd ptset_f_qback-pdlang: golden/libpd/ptset_f_qback.out
	exact $@ $^
	trace $@ $^
