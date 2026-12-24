# Atom boxes as vanilla Pd makes them, in libpd and pdlang mode vs libpd: a fed `listbox` (src/g_text.c `gatom_list`,
# `gatom_set`, `gatom_bang` at f009fd8d: a non-empty list, a float or a symbol is stored and output, a bang or an
# empty list outputs what the box holds, `set` stores without output), and a name field read through
# `gatom_unescapit` (one leading `-` dropped: `-x` is the name `x`). A box with a send name sends its output to the
# name's receivers (`pd_list`), one with a receive name takes what is sent to it. Each patch drives a `dac~` from an
# `osc~`; each row checks the audio and the print trace. Each patch is committed, tests/tools/mkprobe.py's from a spec
# kept outside this repository.

# A listbox with the send name q433ds, fed [7 8( at load: it sends `7 8` to [r q433ds] (`viasend: 7 8`).
abn_a_lsend-libpd abn_a_lsend-pdlang: golden/libpd/abn_a_lsend.out
	exact $@ $^
	trace $@ $^

# A listbox with the receive name q433dr, fed [4 5( through [s q433dr] at load, into [print out1] (`out1: 4 5`).
abn_b_lrecv-libpd abn_b_lrecv-pdlang: golden/libpd/abn_b_lrecv.out
	exact $@ $^
	trace $@ $^

# A floatatom whose receive field is `-q433ex` has the receive name q433ex: [9( through [s q433ex] reaches it
# (`out1: 9`).
abn_c_dashr-libpd abn_c_dashr-pdlang: golden/libpd/abn_c_dashr.out
	exact $@ $^
	trace $@ $^

# A floatatom whose send field is `-q433fs` has the send name q433fs: fed [3(, it sends 3 to [r q433fs]
# (`viasend: 3`).
abn_d_dashs-libpd abn_d_dashs-pdlang: golden/libpd/abn_d_dashs.out
	exact $@ $^
	trace $@ $^

# An unnamed listbox fed [7 8( at load, into [print out1] (`out1: 7 8`).
abn_e_lplain-libpd abn_e_lplain-pdlang: golden/libpd/abn_e_lplain.out
	exact $@ $^
	trace $@ $^

# A bang into an empty listbox outputs a bang (`out1: bang`); after [3 4 5( (`out1: 3 4 5`) a bang outputs the stored
# list again.
abn_f_bang-libpd abn_f_bang-pdlang: golden/libpd/abn_f_bang.out
	exact $@ $^
	trace $@ $^

# A float, a `symbol` message and a list led by a symbol into a listbox, each followed by a bang: each is stored and
# output as Pd's `outlet_list` sends it (`out1: 5`, `out1: symbol foo`, `out1: list a 2`), twice.
abn_g_fsym-libpd abn_g_fsym-pdlang: golden/libpd/abn_g_fsym.out
	exact $@ $^
	trace $@ $^

# An empty list is a bang (`out1: 7 8` twice); `set 1` stores without output, so the next bang prints `out1: 1`;
# `set` alone empties the box and the last bang prints `out1: bang`.
abn_h_empty-libpd abn_h_empty-pdlang: golden/libpd/abn_h_empty.out
	exact $@ $^
	trace $@ $^

# A listbox with the send name abn_is on the run-time queue: a host bang into [r pin] starts a metro whose counter
# feeds the box (each count stored and sent to [r abn_is], `viasend: 0`, `viasend: 1`, ...); a host bang into
# [r pin2] sends the count the box holds again.
abn_i_queue-libpd abn_i_queue-pdlang: golden/libpd/abn_i_queue.out
	exact $@ $^
	trace $@ $^
