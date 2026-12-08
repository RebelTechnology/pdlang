# A float or a method into a filter inside a reblocked canvas (`block~ N [O]` in a sub-patch: lower/unit/region.rs) in
# libpd and pdlang mode, from the run-time queue (a metro sends every 50 ms): a float into a filter's main inlet with
# no signal into it, or into `slop~`'s cutoff and `rzero_rev~`'s coefficient (each a signal inlet whose float is its
# scalar, `CLASS_MAINSIGNALIN` / `signalinlet_new`, src/d_filter.c at f009fd8d); a float Pd ignores, into a signal
# inlet a signal feeds; and a `clear` with arguments into hip~ / lop~ (Pd's `pd_typedmess` drops the atoms past those
# a method declares). Pd applies each between DSP runs, so the filter takes it at the canvas's next run. Every row is
# `exact` and its print trace line-exact vs libpd. hvcc mode has no row here.

# A float into lop~'s left inlet with no signal into it (the inlet's scalar), in block~ 128.
rgmi_lopmain-libpd rgmi_lopmain-pdlang: golden/libpd/rgmi_lopmain.out
	exact $@ $^
	trace $@ $^

# Floats into lop~'s left inlet beside a signal (ignored), in block~ 128.
rgmi_lopsigflt-libpd rgmi_lopsigflt-pdlang: golden/libpd/rgmi_lopsigflt.out
	exact $@ $^
	trace $@ $^

# Floats into lop~'s cutoff inlet beside a signal cutoff (ignored), in block~ 128.
rgmi_lopcutsig-libpd rgmi_lopcutsig-pdlang: golden/libpd/rgmi_lopcutsig.out
	exact $@ $^
	trace $@ $^

# slop~'s cutoff and rzero_rev~'s coefficient from the queue, in block~ 128.
rgmi_slopcut-libpd rgmi_slopcut-pdlang: golden/libpd/rgmi_slopcut.out
	exact $@ $^
	trace $@ $^

rgmi_rzrevcoef-libpd rgmi_rzrevcoef-pdlang: golden/libpd/rgmi_rzrevcoef.out
	exact $@ $^
	trace $@ $^

# `[clear 1(` into hip~ in block~ 128 and `[clear 1 2(` into lop~ in block~ 128 2 (a constant 1 in, so each clear
# restarts the step response).
rgmi_hipclr1-libpd rgmi_hipclr1-pdlang: golden/libpd/rgmi_hipclr1.out
	exact $@ $^
	trace $@ $^

rgmi_lopclr2x2-libpd rgmi_lopclr2x2-pdlang: golden/libpd/rgmi_lopclr2x2.out
	exact $@ $^
	trace $@ $^

# A `clear` sent through `[s cl]` / `[r cl]` (only `clear` boxes send to the name): into lop~ in block~ 128, into bp~
# in block~ 128 2 (`[clear 1(`), and into hip~ on the root canvas. Pd calls the method as for a box wired in.
rgmi_lopclrr-libpd rgmi_lopclrr-pdlang: golden/libpd/rgmi_lopclrr.out
	exact $@ $^
	trace $@ $^

rgmi_bpclrr-libpd rgmi_bpclrr-pdlang: golden/libpd/rgmi_bpclrr.out
	exact $@ $^
	trace $@ $^

rgmi_hipclrroot-libpd rgmi_hipclrroot-pdlang: golden/libpd/rgmi_hipclrroot.out
	exact $@ $^
	trace $@ $^

# A receive whose senders are a `[clear(` and a `[0.5(` into lop~'s left inlet, a signal also into it: Pd calls
# `clear` for the first and ignores the float beside the signal. In block~ 128, and on the root canvas.
rgmi_lopclrmix-libpd rgmi_lopclrmix-pdlang: golden/libpd/rgmi_lopclrmix.out
	exact $@ $^
	trace $@ $^

rgmi_lopclrmixroot-libpd rgmi_lopclrmixroot-pdlang: golden/libpd/rgmi_lopclrmixroot.out
	exact $@ $^
	trace $@ $^

# `[set 3(` into hip~'s cutoff and into vcf~'s q, float inlets (`inlet_new(.., &s_float, ft1)`), in block~ 128: Pd's
# inlet has no method for `set` and posts `error: inlet: expected 'float' but got 'set'` (`inlet_wrong`,
# src/m_obj.c), changing nothing. The post is in the trace.
rgmi_hipset-libpd rgmi_hipset-pdlang: golden/libpd/rgmi_hipset.out
	exact $@ $^
	trace $@ $^

rgmi_vcfset-libpd rgmi_vcfset-pdlang: golden/libpd/rgmi_vcfset.out
	exact $@ $^
	trace $@ $^
