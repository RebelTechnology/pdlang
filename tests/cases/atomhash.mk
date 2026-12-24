# Atom box names with a dollar, in libpd and pdlang mode vs libpd: a `floatatom`, `symbolatom` or `listbox` reads
# its label, receive and send fields through `gatom_unescapit` (src/g_text.c at f009fd8d: a field with a leading `-`
# loses it and nothing else; any other field has each `#`, how Pd before 0.52 saved a `$`, bashed to `$`), then binds
# its receive name and sends to its send name through `canvas_realizedollar`, so `$0` is the canvas's (a sub-patch's
# its owner's) and `$N` the abstraction instance's argument N. Each patch drives a `dac~` from an `osc~`; each row
# checks the audio and the print trace. Each patch is committed, tests/tools/mkprobe.py's from a spec kept outside this
# repository.

# A floatatom whose send field is `#0-fx`, fed [3( at load: it sends 3 to [r $0-fx] (`viasend: 3`).
ahs_a_fsend-libpd ahs_a_fsend-pdlang: golden/libpd/ahs_a_fsend.out
	exact $@ $^
	trace $@ $^

# A floatatom whose receive field is `#0-fr`: [4( through [s $0-fr] at load reaches it (`out1: 4`).
ahs_b_frecv-libpd ahs_b_frecv-pdlang: golden/libpd/ahs_b_frecv.out
	exact $@ $^
	trace $@ $^

# A symbolatom whose send field is `#0-sx`, fed [symbol foo( at load (`viasend: symbol foo`).
ahs_c_ssend-libpd ahs_c_ssend-pdlang: golden/libpd/ahs_c_ssend.out
	exact $@ $^
	trace $@ $^

# A listbox whose send field is `#0-lx`, fed [7 8( at load (`viasend: 7 8`).
ahs_d_lsend-libpd ahs_d_lsend-pdlang: golden/libpd/ahs_d_lsend.out
	exact $@ $^
	trace $@ $^

# Two instances of ahs_abs (`one 1`, `two 2`), whose loadbang sends `$2` into a floatatom with the send field `#1-fa`
# and one with `#0-fz`, received inside by [r $1-fa] and [r $0-fz]: each instance's names are its own (`a: 1`,
# `z: 1`, `a: 2`, `z: 2`).
ahs_e_abs-libpd ahs_e_abs-pdlang: golden/libpd/ahs_e_abs.out
	exact $@ $^
	trace $@ $^

# A listbox whose send field is `\$0-ly` (how Pd 0.52 and later saves the `$`), fed [7 8( (`viasend: 7 8`).
ahs_f_ldollar-libpd ahs_f_ldollar-pdlang: golden/libpd/ahs_f_ldollar.out
	exact $@ $^
	trace $@ $^

# A floatatom whose send field is `\$0-fy`, fed [3( (`viasend: 3`).
ahs_g_fdollar-libpd ahs_g_fdollar-pdlang: golden/libpd/ahs_g_fdollar.out
	exact $@ $^
	trace $@ $^

# A symbolatom whose receive field is `#0-sr`: [symbol bar( through [s $0-sr] reaches it (`out1: symbol bar`).
ahs_h_srecv-libpd ahs_h_srecv-pdlang: golden/libpd/ahs_h_srecv.out
	exact $@ $^
	trace $@ $^

# A listbox whose receive field is `#0-lr`: [4 5( through [s $0-lr] reaches it (`out1: 4 5`).
ahs_i_lrecv-libpd ahs_i_lrecv-pdlang: golden/libpd/ahs_i_lrecv.out
	exact $@ $^
	trace $@ $^

# A floatatom whose send field is `-#0-x` has the literal send name `#0-x`: fed [3(, it reaches [r #0-x]
# (`viasend: 3`) and not [r $0-x].
ahs_j_dashhash-libpd ahs_j_dashhash-pdlang: golden/libpd/ahs_j_dashhash.out
	exact $@ $^
	trace $@ $^

# A floatatom in a sub-patch with the label `#0-lab` and the send field `#0-kx`, fed [3(: the sub-patch's `$0` is the
# root's, so [r $0-kx] at the root prints `viasend: 3`.
ahs_k_label-libpd ahs_k_label-pdlang: golden/libpd/ahs_k_label.out
	exact $@ $^
	trace $@ $^
