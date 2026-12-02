# Vanilla Pd's old dials `hdl` / `vdl` in libpd and pdlang mode: `dial_new` (src/g_radio.c at f009fd8d) makes a
# radio with `x_compat` set, which sends an (index, 1) list, after an (old index, 0) list when the change flag is set
# and the index changes; `set` moves the index silently, `single_change` / `double_change` clear / set the change
# flag, the init flag bangs at load. pdlang lowers each to a graph of vanilla boxes (control/desugar/dial.rs). Each
# patch prints the lists and drives a `dac~`; each row checks the audio and the trace vs libpd. hvcc mode refuses
# the class (hvcc has no `hdl`: ERROR_UNKNOWN_OBJECT).

# The static loadbang schedule: floats in and out of range, a repeated index, fractions.
pgd_a_float-libpd pgd_a_float-pdlang: golden/libpd/pgd_a_float.out
	exact $@ $^
	trace $@ $^

# Bangs and `set` (two sets in a row, out of range both ways).
pgd_b_bang-libpd pgd_b_bang-pdlang: golden/libpd/pgd_b_bang.out
	exact $@ $^
	trace $@ $^

# The init flag, in load order with a [loadbang]; a saved index past the cells is clipped.
pgd_c_init-libpd pgd_c_init-pdlang: golden/libpd/pgd_c_init.out
	exact $@ $^
	trace $@ $^

# The change flag clear in the record, then `double_change` / `single_change`.
pgd_d_single-libpd pgd_d_single-pdlang: golden/libpd/pgd_d_single.out
	exact $@ $^
	trace $@ $^

# A send and a receive name: `[s drcv]` into the dial, its lists out of the outlet, then to `[r dsnd]`.
pgd_e_send-libpd pgd_e_send-pdlang: golden/libpd/pgd_e_send.out
	exact $@ $^
	trace $@ $^

# `vdl` with 4 cells, and a bare `vdl` (Pd's defaults).
pgd_f_vdl-libpd pgd_f_vdl-pdlang: golden/libpd/pgd_f_vdl.out
	exact $@ $^
	trace $@ $^

# The run-time queue (a `[delay]`): the messages of the rows above into one `hdl`.
pgd_g_queue-libpd pgd_g_queue-pdlang: golden/libpd/pgd_g_queue.out
	exact $@ $^
	trace $@ $^

# The run-time queue: a metro counter into a `vdl` with the init flag through its receive name, its send name
# printed, its outlet's index into an oscillator's frequency.
pgd_h_qsend-libpd pgd_h_qsend-pdlang: golden/libpd/pgd_h_qsend.out
	exact $@ $^
	trace $@ $^

# Lists of two or more atoms (a list is `radio_float` of its first atom), a `set` with two arguments, and one dial's
# lists into a second dial; at load on the static schedule, then after a `[delay]` on the run-time queue.
pgd_i_list-libpd pgd_i_list-pdlang: golden/libpd/pgd_i_list.out
	exact $@ $^
	trace $@ $^

# hvcc mode keeps its refusal.
pgd_a_float-hvcc:
	refused $@ $^ "is vanilla Pd's old dial"

# Left refused in the pd modes: the same send and receive name (Pd clears `x_put_in2out`).
pgd_r_samename-libpd pgd_r_samename-pdlang:
	refused $@ $^ "is vanilla Pd's old dial"

# Left refused: 0 cells (Pd posts an error and takes 1).
pgd_r_cells-libpd pgd_r_cells-pdlang:
	refused $@ $^ "is vanilla Pd's old dial"

# Left refused: a record that is not Pd's saved 15-atom one (Pd takes its defaults).
pgd_r_record-libpd pgd_r_record-pdlang:
	refused $@ $^ "is vanilla Pd's old dial"
