# A pd-mode `hip~` whose cutoff inlet 1 has a control edge, in libpd and pdlang mode vs libpd. Such a cutoff is kept in
# a carrier (`control/desugar.rs` `pd_sigmeth_inlets`, `HipFc`) the kernel reads each sample. Each patch drives a
# `dac~` from an `osc~` through the `hip~`; each row checks the audio and the print trace. Each patch is committed,
# tests/tools/mkprobe.py's from a spec kept outside this repository.

# The cutoff from a `[* 0.9]` nothing feeds: no message ever reaches the carrier, so the `hip~` keeps its creation
# cutoff (2000 Hz on a 1000 Hz `osc~`).
phip_dead-libpd phip_dead-pdlang: golden/libpd/phip_dead.out
	exact $@ $^
	trace $@ $^

# A cut tick (a `tabwrite~` Pd runs before its table's `tabread4~`, so the tick runs as two segments): the `hip~`
# feeds the `dac~`, a sink of the last segment, while the queue delivers the cutoff (a host bang into [r pin] starts
# a `metro 20` whose counter, `mod 8` times 300 Hz, sets it) in the first; the last segment reads the carrier's cell.
phip_cut-libpd phip_cut-pdlang: golden/libpd/phip_cut.out
	exact $@ $^
	trace $@ $^

# The same cut tick into a `bp~ 500 2`: the counter, times 300 Hz, sets its centre frequency (inlet 1), a carrier
# the last segment reads as the `hip~`'s cutoff is read above.
phip_bpcut-libpd phip_bpcut-pdlang: golden/libpd/phip_bpcut.out
	exact $@ $^
	trace $@ $^

# The same cut tick into a `vcf~ 3` whose centre (inlet 1) is a `sig~ 800`: the counter, times 0.7, sets its q
# (inlet 2), a carrier the last segment reads.
phip_vcfcut-libpd phip_vcfcut-pdlang: golden/libpd/phip_vcfcut.out
	exact $@ $^
	trace $@ $^
