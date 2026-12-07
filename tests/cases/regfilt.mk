# The per-sample filters inside a reblocked canvas (`block~ N` with N > 64 in a sub-patch: lower/unit/region.rs
# `REGION_FILTERS`) in libpd and pdlang mode. Pd runs each filter's perform loop over the canvas's N samples once a
# run, its state carried in the object and, for the filters with a block-end `PD_BIGORSMALL` flush, flushed after the
# run's last sample (src/d_filter.c, src/d_osc.h at f009fd8d). Every row is `exact` and its print trace line-exact vs
# libpd. hvcc mode has no row here.

# lop~ in block~ 128 (noise in), hip~ in block~ 256, lop~ and hip~ in series beside an osc~ in block~ 256.
regfilt_lop128-libpd regfilt_lop128-pdlang: golden/libpd/regfilt_lop128.out
	exact $@ $^
	trace $@ $^

regfilt_hip256-libpd regfilt_hip256-pdlang: golden/libpd/regfilt_hip256.out
	exact $@ $^
	trace $@ $^

regfilt_series-libpd regfilt_series-pdlang: golden/libpd/regfilt_series.out
	exact $@ $^
	trace $@ $^

# A pulse into lop~ and rpole~ in block~ 512: between pulses their state decays to where Pd flushes it, after the last
# sample of each run of the canvas.
regfilt_flush-libpd regfilt_flush-pdlang: golden/libpd/regfilt_flush.out
	exact $@ $^
	trace $@ $^

# The other filters, noise in: bp~ in block~ 128, vcf~ with an osc~-swept centre (both outlets) in block~ 256, slop~
# in block~ 128, rpole~ -> rzero~ -> rzero_rev~ in block~ 256, cpole~ -> czero~ -> czero_rev~ (both outlets) in
# block~ 128, biquad~ in block~ 256, samphold~ on a phasor~ in block~ 128.
regfilt_bp128-libpd regfilt_bp128-pdlang: golden/libpd/regfilt_bp128.out
	exact $@ $^
	trace $@ $^

regfilt_vcf256-libpd regfilt_vcf256-pdlang: golden/libpd/regfilt_vcf256.out
	exact $@ $^
	trace $@ $^

regfilt_slop128-libpd regfilt_slop128-pdlang: golden/libpd/regfilt_slop128.out
	exact $@ $^
	trace $@ $^

regfilt_rpole256-libpd regfilt_rpole256-pdlang: golden/libpd/regfilt_rpole256.out
	exact $@ $^
	trace $@ $^

regfilt_cpole128-libpd regfilt_cpole128-pdlang: golden/libpd/regfilt_cpole128.out
	exact $@ $^
	trace $@ $^

regfilt_biquad256-libpd regfilt_biquad256-pdlang: golden/libpd/regfilt_biquad256.out
	exact $@ $^
	trace $@ $^

regfilt_samphold128-libpd regfilt_samphold128-pdlang: golden/libpd/regfilt_samphold128.out
	exact $@ $^
	trace $@ $^

# The filters that take no coefficient from the rate (rpole~, biquad~, samphold~) in a canvas of overlap 2 (block~ 256
# 2): Pd runs them over 256 samples every 128, the outputs overlap-added.
regfilt_overlap2-libpd regfilt_overlap2-pdlang: golden/libpd/regfilt_overlap2.out
	exact $@ $^
	trace $@ $^

# The filters whose coefficient Pd takes from the canvas's sample rate (`siglop_dsp`, `sighip_dsp`, `sigbp_dsp`,
# `slop_tilde_dsp` in src/d_filter.c, `sigvcf_dsp` in src/d_osc.c) in a canvas of overlap O, which runs at O times the
# patch's rate (src/d_ugen.c 1143), noise in: lop~, hip~, bp~, vcf~ (a constant centre, then an osc~-swept one) and
# slop~ in block~ 256 2; a lop~ with an osc~-swept signal cutoff in block~ 256 2; lop~ -> hip~ -> bp~ beside a swept
# vcf~ -> slop~ in block~ 512 4.
regfilt_lopx2-libpd regfilt_lopx2-pdlang: golden/libpd/regfilt_lopx2.out
	exact $@ $^
	trace $@ $^

regfilt_hipx2-libpd regfilt_hipx2-pdlang: golden/libpd/regfilt_hipx2.out
	exact $@ $^
	trace $@ $^

regfilt_bpx2-libpd regfilt_bpx2-pdlang: golden/libpd/regfilt_bpx2.out
	exact $@ $^
	trace $@ $^

regfilt_vcfx2-libpd regfilt_vcfx2-pdlang: golden/libpd/regfilt_vcfx2.out
	exact $@ $^
	trace $@ $^

regfilt_vcfswx2-libpd regfilt_vcfswx2-pdlang: golden/libpd/regfilt_vcfswx2.out
	exact $@ $^
	trace $@ $^

regfilt_slopx2-libpd regfilt_slopx2-pdlang: golden/libpd/regfilt_slopx2.out
	exact $@ $^
	trace $@ $^

regfilt_lopsigx2-libpd regfilt_lopsigx2-pdlang: golden/libpd/regfilt_lopsigx2.out
	exact $@ $^
	trace $@ $^

regfilt_x4-libpd regfilt_x4-pdlang: golden/libpd/regfilt_x4.out
	exact $@ $^
	trace $@ $^
