# The test rows: one rule per patch and mode. The target is <patch>-<mode>; its prerequisites are pdlang's
# output and the golden it is compared with; each recipe line is one check (a script in tests/checks/) with its
# threshold. Any check other than `exact` or `trace` needs a line in deviations.tsv (make validate).

osc-sweep-libpd: osc-sweep-libpd.out golden/libpd/osc-sweep.out
	exact $@ $^

osc-sweep-pdlang: osc-sweep-pdlang.out golden/libpd/osc-sweep.out
	snr $@ $^ 90
	xcorr $@ $^ 0.99999
	spectral $@ $^ 1

osc-sweep-hvcc: osc-sweep-hvcc.out golden/libpd/osc-sweep.out
	snr $@ $^ 40
	level $@ $^ 0.1

max-clip-libpd: max-clip-libpd.out golden/libpd/max-clip.out
	exact $@ $^

max-clip-pdlang: max-clip-pdlang.out golden/libpd/max-clip.out
	exact $@ $^

lop-noise-libpd: lop-noise-libpd.out golden/libpd/lop-noise.out
	exact $@ $^

lop-noise-pdlang: lop-noise-pdlang.out golden/libpd/lop-noise.out
	exact $@ $^

delay-read-libpd: delay-read-libpd.out golden/libpd/delay-read.out
	exact $@ $^

delay-read-pdlang: delay-read-pdlang.out golden/libpd/delay-read.out
	exact $@ $^

route-sym-libpd: route-sym-libpd.out golden/libpd/route-sym.out
	trace $@ $^

route-sym-pdlang: route-sym-pdlang.out golden/libpd/route-sym.out
	trace $@ $^

metro-count-libpd: metro-count-libpd.out golden/libpd/metro-count.out
	trace $@ $^

metro-count-pdlang: metro-count-pdlang.out golden/libpd/metro-count.out
	trace $@ $^

netreceive-pdlang: netreceive-pdlang.out
	refused $@ $^ "not lowered by pdlang"
