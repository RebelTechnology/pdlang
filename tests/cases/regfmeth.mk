# A method or a float into a filter inside a reblocked canvas (`block~ N [O]` in a sub-patch: lower/unit/region.rs)
# in libpd and pdlang mode: vcf~'s q (inlet 2, `sigvcf_ft1`, src/d_osc.c), the coefficient inlet 1 of rpole~ / rzero~
# (a signal inlet whose float is its scalar) and a `clear` into lop~ / hip~'s left inlet (`siglop_clear` /
# `sighip_clear`, src/d_filter.c at f009fd8d), from the run-time queue (a metro sends every 50 ms) and at load. Pd
# applies each between DSP runs, so the filter takes it at the canvas's next run. Every built row is `exact` and its
# print trace line-exact vs libpd. hvcc mode has no row here.

# vcf~'s q from the queue in block~ 128 and in block~ 128 2 (the centre a constant signal into inlet 1).
rfm_vcfq128-libpd rfm_vcfq128-pdlang: golden/libpd/rfm_vcfq128.out
	exact $@ $^
	trace $@ $^

rfm_vcfq128x2-libpd rfm_vcfq128x2-pdlang: golden/libpd/rfm_vcfq128x2.out
	exact $@ $^
	trace $@ $^

# rpole~'s coefficient from the queue in block~ 128 and at load.
rfm_rpole128-libpd rfm_rpole128-pdlang: golden/libpd/rfm_rpole128.out
	exact $@ $^
	trace $@ $^

rfm_rpoleload-libpd rfm_rpoleload-pdlang: golden/libpd/rfm_rpoleload.out
	exact $@ $^
	trace $@ $^

# rzero~'s coefficient from the queue in block~ 128 and in block~ 128 2.
rfm_rzero128-libpd rfm_rzero128-pdlang: golden/libpd/rfm_rzero128.out
	exact $@ $^
	trace $@ $^

rfm_rzero128x2-libpd rfm_rzero128x2-pdlang: golden/libpd/rfm_rzero128x2.out
	exact $@ $^
	trace $@ $^

# A `clear` into lop~ and into hip~ (a constant 1 in, so each clear restarts the step response) from the queue in
# block~ 128 and in block~ 128 2.
rfm_lopclr128-libpd rfm_lopclr128-pdlang: golden/libpd/rfm_lopclr128.out
	exact $@ $^
	trace $@ $^

rfm_lopclr128x2-libpd rfm_lopclr128x2-pdlang: golden/libpd/rfm_lopclr128x2.out
	exact $@ $^
	trace $@ $^

rfm_hipclr128-libpd rfm_hipclr128-pdlang: golden/libpd/rfm_hipclr128.out
	exact $@ $^
	trace $@ $^

rfm_hipclr128x2-libpd rfm_hipclr128x2-pdlang: golden/libpd/rfm_hipclr128x2.out
	exact $@ $^
	trace $@ $^

# A `clear` into bp~ stays refused in a reblocked canvas: the pd modes do not lower bp~'s `clear` (`sigbp_clear`) at
# the root either, where it is ignored with a warning.
rfm_bpclr128-libpd rfm_bpclr128-pdlang:
	refused $@ $^ 'a float or message into `bp~` (object 1) inside the reblocked canvas is not built'
