# A `#X connect` into an atom box (`floatatom`, `symbolatom`, `listbox`) that has a receive name, or out of one that
# has a send name, in libpd and pdlang mode vs libpd. Pd makes an atom box's inlet only without a receive name and its
# outlet only without a send name (`canvas_atom`, src/g_text.c:1183-1194 at f009fd8d; a name field reads through
# `gatom_unescapit`: `-` is no name, a leading `-` is dropped from any other), so it posts "<patch> <src> <outlet>
# <sink> <inlet> (<a>-><b>) connection failed" at load (`canvas_connect`, src/g_editor.c) and loads the patch without
# the wire; pdlang drops it with a `dropped-connection` warning per wire. Each row checks the audio, the print trace
# without Pd's posts (`trace-except`) and the warnings. Each patch is committed, tests/tools/mkprobe.py's from a spec kept
# outside this repository.

# A floatatom with the receive name gal_ar: the loadbang's [5( into it is dropped; [9( reaches it through [s gal_ar]
# and it prints 9.
gal_a_frcv-libpd gal_a_frcv-pdlang: golden/libpd/gal_a_frcv.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 2 0 5 0`: [floatatom] (object 5) has no inlet 0 (it has 0); the connection is dropped, as vanilla Pd drops it ("connection failed")'

# A floatatom with the send name gal_bs: [7( reaches it; its wire to [print out] is dropped and it sends 7 to
# [r gal_bs].
gal_b_fsnd-libpd gal_b_fsnd-pdlang: golden/libpd/gal_b_fsnd.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 2 0 3 0`: [floatatom] (object 2) has no outlet 0 (it has 0); the connection is dropped, as vanilla Pd drops it ("connection failed")'

# Two symbolatoms: one with the receive name gal_cr ([symbol foo( into it is dropped, [symbol bar( reaches it through
# [s gal_cr]), one with the send name gal_cs (its wire to [print out2] is dropped, it sends baz to [r gal_cs]).
gal_c_sym-libpd gal_c_sym-pdlang: golden/libpd/gal_c_sym.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 2 0 6 0`: [symbolatom] (object 6) has no inlet 0 (it has 0); the connection is dropped'
	warned $@ $^ '`#X connect 8 0 9 0`: [symbolatom] (object 8) has no outlet 0 (it has 0); the connection is dropped'

# A listbox with the receive name gal_dr: [1 2 3( into it is dropped and nothing else sends to it, so its
# [print out1] never prints; [4 5( into [print out] shows the loadbang ran.
gal_d_list-libpd gal_d_list-pdlang: golden/libpd/gal_d_list.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 2 0 5 0`: [listbox] (object 5) has no inlet 0 (it has 0); the connection is dropped'

# A floatatom whose receive field is `-gal_ex` has the receive name gal_ex, so no inlet ([5( into it is dropped); a
# floatatom whose names are `-` has none and keeps its inlet and outlet ([3( prints 3).
gal_e_dash-libpd gal_e_dash-pdlang: golden/libpd/gal_e_dash.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'
	warned $@ $^ '`#X connect 2 0 4 0`: [floatatom] (object 4) has no inlet 0 (it has 0); the connection is dropped'
