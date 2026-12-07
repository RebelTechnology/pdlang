# A `clear` into the left inlet of bp~ (`sigbp_clear`, src/d_filter.c:320-323 at f009fd8d: both history words 0) and
# of vcf~ (`sigvcf_clear`, src/d_osc.c:345-349: its state re and im 0) in libpd and pdlang mode, each filter fed
# noise~. Pd runs the method between DSP ticks, so the reset lands at the next 64-sample block. Every row is `exact`
# and its print trace line-exact vs libpd. hvcc mode has no row here.

# bp~ and vcf~, a `clear` every 50 ms from a metro the `[r pin]` starts (the run-time queue).
fcl_bpq-libpd fcl_bpq-pdlang: golden/libpd/fcl_bpq.out
	exact $@ $^
	trace $@ $^

# bp~ with a float into its centre-frequency inlet 1 as well (1500, 120 ms after the `[r pin]`).
fcl_bpfc-libpd fcl_bpfc-pdlang: golden/libpd/fcl_bpfc.out
	exact $@ $^
	trace $@ $^

fcl_vcfq-libpd fcl_vcfq-pdlang: golden/libpd/fcl_vcfq.out
	exact $@ $^
	trace $@ $^

# bp~ and vcf~, one `clear` each from a loadbang + delay (100 ms, 300 ms; the static schedule).
fcl_st-libpd fcl_st-pdlang: golden/libpd/fcl_st.out
	exact $@ $^
	trace $@ $^

# bp~ and vcf~ inside a `block~ 128` canvas, a `clear` into each every 50 ms from the queue.
fcl_r128-libpd fcl_r128-pdlang: golden/libpd/fcl_r128.out
	exact $@ $^
	trace $@ $^
