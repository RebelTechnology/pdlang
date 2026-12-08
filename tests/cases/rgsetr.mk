# A message a filter's float inlet has no method for (`[set 3(` into hip~'s cutoff, bp~'s q or vcf~'s q, each an
# `inlet_new(.., &s_float, ft1)` inlet, src/d_filter.c / src/d_osc.c at f009fd8d), sent through `[s NAME]` /
# `[r NAME]` in libpd and pdlang mode. The receive hands it on unchanged (`receive_anything`, src/x_connective.c), so
# the inlet posts `error: inlet: expected 'float' but got 'set'` (`inlet_wrong`, src/m_obj.c) each time, as for a box
# wired in (`regmsg.mk`'s `rgmi_hipset`), and the coefficient is unchanged. A metro sends every 50 ms (run-time queue)
# unless the row says otherwise. Every row is `exact` and its print trace (the posts included) line-exact vs libpd.
# hvcc mode has no row here.

# On the root canvas: into hip~'s cutoff alone; from a loadbang (the static schedule, posted once at load).
rgsr_hipsetr-libpd rgsr_hipsetr-pdlang: golden/libpd/rgsr_hipsetr.out
	exact $@ $^
	trace $@ $^

rgsr_hipsetst-libpd rgsr_hipsetst-pdlang: golden/libpd/rgsr_hipsetst.out
	exact $@ $^
	trace $@ $^

# A `[t b b]` sends the `set` to hip~'s cutoff, then a `clear` through another receive into its main inlet (Pd: the
# post, then the clear).
rgsr_hipsetclr-libpd rgsr_hipsetclr-pdlang: golden/libpd/rgsr_hipsetclr.out
	exact $@ $^
	trace $@ $^

# Two senders, `[set 3(` and `[set 5(`, to one receive that feeds bp~'s q and then a `[print]`: one post per message,
# each before the receive's print line (its targets in connection order).
rgsr_bpsetr2-libpd rgsr_bpsetr2-pdlang: golden/libpd/rgsr_bpsetr2.out
	exact $@ $^
	trace $@ $^

# Inside a reblocked canvas: the hip~ and its receive in block~ 128, alone and beside the `clear` receive; a vcf~'s q
# in block~ 128 2.
rgsr_hipsetreg-libpd rgsr_hipsetreg-pdlang: golden/libpd/rgsr_hipsetreg.out
	exact $@ $^
	trace $@ $^

rgsr_hipsetclrreg-libpd rgsr_hipsetclrreg-pdlang: golden/libpd/rgsr_hipsetclrreg.out
	exact $@ $^
	trace $@ $^

rgsr_vcfsetreg-libpd rgsr_vcfsetreg-pdlang: golden/libpd/rgsr_vcfsetreg.out
	exact $@ $^
	trace $@ $^
