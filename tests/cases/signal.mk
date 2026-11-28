# Signal objects. One rule per patch: the targets are <patch>-<mode> for each mode the checks apply to; the
# prerequisite is the golden (each target's own output, <target>.out, is added by rules.mk); each recipe line is
# one check with its threshold. A mode that needs other checks gets its own rule for that patch.

osc-sweep-libpd osc-sweep-pdlang: golden/libpd/osc-sweep.out
	exact $@ $^

osc-sweep-hvcc: golden/libpd/osc-sweep.out
	snr $@ $^ 60
	level $@ $^ 0.1

max-clip-libpd max-clip-pdlang: golden/libpd/max-clip.out
	exact $@ $^

lop-noise-libpd lop-noise-pdlang: golden/libpd/lop-noise.out
	exact $@ $^

delay-read-libpd delay-read-pdlang: golden/libpd/delay-read.out
	exact $@ $^

sig-arith-libpd sig-arith-pdlang sig-arith-hvcc: golden/libpd/sig-arith.out
	exact $@ $^

netreceive-pdlang:
	refused $@ $^ "not lowered by pdlang"
