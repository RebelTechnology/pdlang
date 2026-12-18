# A pd-mode `hip~` whose cutoff inlet 1 has a control edge, in libpd and pdlang mode vs libpd. Such a cutoff is kept in
# a carrier (`control/desugar.rs` `pd_sigmeth_inlets`, `HipFc`) the kernel reads each sample. Each patch drives a
# `dac~` from an `osc~` through the `hip~`; each row checks the audio and the print trace. Each patch is committed,
# harness/mkprobe.py's from a spec kept outside this repository.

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
