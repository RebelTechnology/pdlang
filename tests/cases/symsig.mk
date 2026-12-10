# A loadbang-time symbol on its way to a signal object, on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "Scope rule"): a `pack` with a symbol slot whose output reaches a signal object
# through `route` / `unpack`, and a symbol (or a selector the inlet has no method for) arriving at a signal object,
# which Pd drops with its console error: `<class>: no method for '<sel>'` at the main inlet (`pd_defaultanything`,
# src/m_class.c at f009fd8d), `inlet: expected 'float' but got '<sel>'` (or `'signal'`) at another inlet
# (`inlet_wrong`, src/m_obj.c). Each row checks the audio and the trace, the error lines included, in libpd and pdlang
# mode vs libpd.

# `[symbol freq( -> [pack s f]`, `[440(` into its right inlet, the list `freq 440` into `[route freq] -> [osc~]`:
# `route_list` matches a symbol case only against the selector (`list`), so nothing reaches `osc~` (0 Hz, a constant).
ssg_packrt-libpd ssg_packrt-pdlang: golden/libpd/ssg_packrt.out
	exact $@ $^
	trace $@ $^

# The same `pack s f` into `[unpack s f]`: the symbol printed, the float 220 into `osc~`.
ssg_packup-libpd ssg_packup-pdlang: golden/libpd/ssg_packup.out
	exact $@ $^
	trace $@ $^

# `[symbol foo(` into `osc~ 440`'s main inlet: `osc~: no method for 'symbol'`, the tone unchanged.
ssg_symosc-libpd ssg_symosc-pdlang: golden/libpd/ssg_symosc.out
	exact $@ $^
	trace $@ $^

# `[symbol foo(` into `[*~ 0.1]`'s float inlet: `inlet: expected 'float' but got 'symbol'`, the gain unchanged.
ssg_symgain-libpd ssg_symgain-pdlang: golden/libpd/ssg_symgain.out
	exact $@ $^
	trace $@ $^

# `[-gain 0.5(` into `[*~ 1]`'s float inlet: `inlet: expected 'float' but got '-gain'`.
ssg_selgain-libpd ssg_selgain-pdlang: golden/libpd/ssg_selgain.out
	exact $@ $^
	trace $@ $^

# `[pack s f] -> [unpack s f]`, the symbol slot into an `osc~`'s main inlet: `osc~: no method for 'symbol'` (0 Hz).
ssg_upsym-libpd ssg_upsym-pdlang: golden/libpd/ssg_upsym.out
	exact $@ $^
	trace $@ $^

# `[symbol q(` into `vcf~`'s q inlet (a float inlet) and `[symbol c(` into `lop~`'s cutoff (a signal inlet): one
# `inlet_wrong` line each, both coefficients unchanged.
ssg_filt-libpd ssg_filt-pdlang: golden/libpd/ssg_filt.out
	exact $@ $^
	trace $@ $^

# `[ssg_abs_up 330 hello]`: inside, `[f $1]` and `[symbol $2]` into `[pack f s] -> [unpack f s]`, the float 330 into
# `osc~`, the symbol printed.
ssg_absup-libpd ssg_absup-pdlang: golden/libpd/ssg_absup.out
	exact $@ $^
	trace $@ $^
