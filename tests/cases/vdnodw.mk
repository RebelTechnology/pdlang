# A delay reader of a line no `delwrite~` writes, in libpd and pdlang mode vs libpd. Pd creates the box, and its
# `dsp` method finds no delay line of the name, posts `delread4~: <name>: no such delwrite~` (a `vd~`, the alias of
# `delread4~`, or a `delread4~`) or `delread~: <name>: no such delwrite~` (a `delread~`) and adds a zero vector
# (`sigvd_dsp`, `sigdelread_dsp`, src/d_delay.c:299-300, 422-423 at f009fd8d): the reader outputs zeros. A
# `table del-<name>` beside it plays no part. The empty name (a name 0, which Pd reads as the empty symbol) posts
# nothing. pdlang lowers each such reader as zeros, with a `missing-delwrite` warning naming Pd's post (none for the
# empty name); a named `delread~` with no delay time stays refused. Each row checks the audio (the reader into the
# left `dac~` inlet, an `osc~ 440` into the right), the print trace without Pd's post and the warning. hvcc mode
# refuses each reader (tests/cases/hvrefused.mk pins those texts), so no hvcc row. Each patch is committed,
# tests/tools/mkprobe.py's from a spec kept outside this repository.

# `[sig~ 1] -> [vd~ pvdna]`.
pvdn_a_vd-libpd pvdn_a_vd-pdlang: golden/libpd/pvdn_a_vd.out
	exact $@ $^
	trace-except $@ $^ "no such delwrite~"
	warned $@ $^ '`vd~` (object 1): no `delwrite~` writes `pvdna`, so it outputs zeros, as in Pd (Pd posts `delread4~: pvdna: no such delwrite~`)'

# `[sig~ 1] -> [vd~ pvdnb]` beside `[table del-pvdnb 1024]`, which a loadbang fills with 0.5 (`; del-pvdnb const 0.5`).
pvdn_b_vdtab-libpd pvdn_b_vdtab-pdlang: golden/libpd/pvdn_b_vdtab.out
	exact $@ $^
	trace-except $@ $^ "no such delwrite~"
	warned $@ $^ '`vd~` (object 1): no `delwrite~` writes `pvdnb`, so it outputs zeros, as in Pd (Pd posts `delread4~: pvdnb: no such delwrite~`)'

# `[sig~ 2] -> [delread4~ pvdnc]`.
pvdn_c_d4-libpd pvdn_c_d4-pdlang: golden/libpd/pvdn_c_d4.out
	exact $@ $^
	trace-except $@ $^ "no such delwrite~"
	warned $@ $^ '`delread4~` (object 1): no `delwrite~` writes `pvdnc`, so it outputs zeros, as in Pd (Pd posts `delread4~: pvdnc: no such delwrite~`)'

# `[delread~ pvdnd 5]`.
pvdn_d_dr-libpd pvdn_d_dr-pdlang: golden/libpd/pvdn_d_dr.out
	exact $@ $^
	trace-except $@ $^ "no such delwrite~"
	warned $@ $^ '`delread~` (object 0): no `delwrite~` writes `pvdnd`, so it outputs zeros, as in Pd (Pd posts `delread~: pvdnd: no such delwrite~`)'

# `[delread~ 0 10]`: the empty name; Pd posts nothing.
pvdn_e_empty-libpd pvdn_e_empty-pdlang: golden/libpd/pvdn_e_empty.out
	exact $@ $^
	trace $@ $^
