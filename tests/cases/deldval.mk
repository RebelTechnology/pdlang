# Value computation a scheduled `del` bang reaches, on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, the static schedule's dispatch rule): a control binop, a value / routing / conversion
# object and a `,` message box are folded at the dispatch's time, their state carried from the loadbang instant
# through the dispatches in Pd's order. Each patch drives an `osc~`'s frequency or gain into both `dac~` channels and
# most print the values; each row checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as
# lineprint.mk.

# A del bang into `[f]` -> `[+ 30]`; into `[f]` -> `[sel]` -> a message and `[mtof]` -> print; into `pack` /
# `unpack`; into a `[5(` -> `[+ 1]`; into a `,` message box.
pdva_delf-libpd pdva_delf-pdlang: golden/libpd/pdva_delf.out
	exact $@ $^
	trace $@ $^

pdvb_delsel-libpd pdvb_delsel-pdlang: golden/libpd/pdvb_delsel.out
	exact $@ $^
	trace $@ $^

pdvc_delpack-libpd pdvc_delpack-pdlang: golden/libpd/pdvc_delpack.out
	exact $@ $^
	trace $@ $^

pdvg_deladd-libpd pdvg_deladd-pdlang: golden/libpd/pdvg_deladd.out
	exact $@ $^
	trace $@ $^

pdve_delmsg-libpd pdve_delmsg-pdlang: golden/libpd/pdve_delmsg.out
	exact $@ $^
	trace $@ $^

# A counter three dels bang; a `[* 2]` a control line's grain ticks reach after a del retargets the line; a value
# the loadbang instant stores, read by a later dispatch; two dels at one time into one counter; two dels armed out
# of their time order into one counter.
pdvd_delcount-libpd pdvd_delcount-pdlang: golden/libpd/pdvd_delcount.out
	exact $@ $^
	trace $@ $^

pdvh_lineretarget-libpd pdvh_lineretarget-pdlang: golden/libpd/pdvh_lineretarget.out
	exact $@ $^
	trace $@ $^

pdvi_loadkept-libpd pdvi_loadkept-pdlang: golden/libpd/pdvi_loadkept.out
	exact $@ $^
	trace $@ $^

pdvj_samedel-libpd pdvj_samedel-pdlang: golden/libpd/pdvj_samedel.out
	exact $@ $^
	trace $@ $^

pdvk_order-libpd pdvk_order-pdlang: golden/libpd/pdvk_order.out
	exact $@ $^
	trace $@ $^
