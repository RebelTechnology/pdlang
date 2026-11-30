# An early `tabwrite~` (one Pd runs before every reader of its table) whose recorded signal reads a block unit, in
# libpd and pdlang mode vs libpd (docs/DESIGN-block-unit.md BT5b21): euclidean_patterns1's `[pd bufferfx1s]` seam.
# `osc~ 440` into a `block~ N O` region (`rfft~ -> rifft~ -> *~ 1/(N O)`), whose output goes into `[pd looper]`: the
# reader's `phasor~ -> *~ 4000` chain is created first, then the `inlet~`, then the writer and its reader, so Pd runs
# the region, then the writer, then the reader. The cut tick records the writer in the segment after the region.
# pewa / pewb: `block~` 1024 4 and 512 2, a `metro 50` writer and a `tabread4~` reader; pewc: the region one canvas
# deeper; pewd: two writer / reader tables; pewe: a `tabread~` reader; pewf: a writer banged by the host
# (`pewf_host_1024_4.events`); pewg: a `loadbang` writer at `block~ 256 1`; pewh: no region, `rfft~ -> rifft~` at the
# root, so the writer records after two levels of units. Each row checks the audio and the print trace; the floors are
# the transforms' (libpd: binary32 neighbours of Pd's; pdlang: `fft-float`), as in blockunit.mk.

pewa_1024_4-libpd: golden/libpd/pewa_1024_4.out
	snr $@ $^ 333.27
	trace $@ $^

pewa_1024_4-pdlang: golden/libpd/pewa_1024_4.out
	snr $@ $^ 138.49
	trace $@ $^

pewb_512_2-libpd: golden/libpd/pewb_512_2.out
	snr $@ $^ 333.56
	trace $@ $^

pewb_512_2-pdlang: golden/libpd/pewb_512_2.out
	snr $@ $^ 139.08
	trace $@ $^

pewc_nest_1024_4-libpd: golden/libpd/pewc_nest_1024_4.out
	snr $@ $^ 333.27
	trace $@ $^

pewc_nest_1024_4-pdlang: golden/libpd/pewc_nest_1024_4.out
	snr $@ $^ 138.49
	trace $@ $^

pewd_two_1024_4-libpd: golden/libpd/pewd_two_1024_4.out
	snr $@ $^ 333.75
	trace $@ $^

pewd_two_1024_4-pdlang: golden/libpd/pewd_two_1024_4.out
	snr $@ $^ 138.30
	trace $@ $^

pewe_tabread_512_2-libpd: golden/libpd/pewe_tabread_512_2.out
	snr $@ $^ 334.97
	trace $@ $^

pewe_tabread_512_2-pdlang: golden/libpd/pewe_tabread_512_2.out
	snr $@ $^ 138.90
	trace $@ $^

pewf_host_1024_4-libpd: golden/libpd/pewf_host_1024_4.out
	snr $@ $^ 335.06
	trace $@ $^

pewf_host_1024_4-pdlang: golden/libpd/pewf_host_1024_4.out
	snr $@ $^ 138.27
	trace $@ $^

pewg_load_256_1-libpd: golden/libpd/pewg_load_256_1.out
	snr $@ $^ 332.40
	trace $@ $^

pewg_load_256_1-pdlang: golden/libpd/pewg_load_256_1.out
	snr $@ $^ 136.90
	trace $@ $^

pewh_root2-libpd: golden/libpd/pewh_root2.out
	snr $@ $^ 191.38
	trace $@ $^

pewh_root2-pdlang: golden/libpd/pewh_root2.out
	snr $@ $^ 137.95
	trace $@ $^
