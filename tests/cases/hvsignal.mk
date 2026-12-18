# hvcc's own signal test patches, its tests/pd/signal folder (all 16, verbatim copies, tests/PROVENANCE): each
# patch that compiles is a `-hvcc` row against mainline hvcc's own C (golden/hvcc/; tests/README.md), also run on
# wasm32 and thumbv7em (the derived rows), and `-libpd` / `-pdlang` rows against libpd, every row's audio `exact`
# and its trace line-exact. hvcc's tests/test_signal.py renders test-line and test-phasor-control for 48000 frames
# (100 calls of 480); every row here renders FRAMES (48128 frames, which holds those 48000) in calls of 64, as hvcc
# mode's signal path does not depend on the host block. `osc~` (test-osc) is exact in pdlang mode too: its 1-word
# kernel is chosen only where it is Pd's step exactly (docs/DESIGN-compat.md, `osc-1word`). `noise~` (test-noise) takes the seeds pdlang's hvcc mode
# gives it, which oracle/hvcc_gen.py writes into hvcc's C. `vd~ name` (test-vd) reads a delay line no `delwrite~`
# writes, silence on every side; Pd posts that to its console (`trace-except`), the pd modes warn it (`warned`,
# tests/cases/vdnodw.mk). test-clip and
# test-tabwrite have no `dac~` and no print: every mode renders them silent, as Pd and hvcc's C do. One patch no
# mode compiles, a `refused` row: test-biquad names `biquad`, a class neither hvcc nor Pd has. These rows replace the full gate's two `parity` legs (test-osc vs
# hvcc's gcc build and its emcc build by SNR cluster); hvcc's emcc build is `make golden-wasm-check`'s.
# test-osc is also built for the Cortex-M7 (OWL3), `-mcpu=cortex-m7` and linked with its FPv5-D16 flags: the derived
# row hvsignal-test-osc-hvcc-thumbv7em-m7, every instruction decoded for that CPU (`decode`).

ARM_CPU.hvsignal-test-osc := cortex-m7

hvsignal-test-biquad-hvcc hvsignal-test-biquad-libpd hvsignal-test-biquad-pdlang:
	refused $@ $^ "unknown object class 'biquad'"

hvsignal-test-bp-hvcc: golden/hvcc/hvsignal-test-bp.out
	exact $@ $^
	trace $@ $^

hvsignal-test-bp-libpd hvsignal-test-bp-pdlang: golden/libpd/hvsignal-test-bp.out
	exact $@ $^
	trace $@ $^

hvsignal-test-clip-hvcc: golden/hvcc/hvsignal-test-clip.out
	exact $@ $^
	trace $@ $^

hvsignal-test-clip-libpd hvsignal-test-clip-pdlang: golden/libpd/hvsignal-test-clip.out
	exact $@ $^
	trace $@ $^

hvsignal-test-delwrite-hvcc: golden/hvcc/hvsignal-test-delwrite.out
	exact $@ $^
	trace $@ $^

hvsignal-test-delwrite-libpd hvsignal-test-delwrite-pdlang: golden/libpd/hvsignal-test-delwrite.out
	exact $@ $^
	trace $@ $^

hvsignal-test-env-hvcc: golden/hvcc/hvsignal-test-env.out
	exact $@ $^
	trace $@ $^

hvsignal-test-env-libpd hvsignal-test-env-pdlang: golden/libpd/hvsignal-test-env.out
	exact $@ $^
	trace $@ $^

hvsignal-test-hip-hvcc: golden/hvcc/hvsignal-test-hip.out
	exact $@ $^
	trace $@ $^

hvsignal-test-hip-libpd hvsignal-test-hip-pdlang: golden/libpd/hvsignal-test-hip.out
	exact $@ $^
	trace $@ $^

hvsignal-test-line-hvcc: golden/hvcc/hvsignal-test-line.out
	exact $@ $^
	trace $@ $^

hvsignal-test-line-libpd hvsignal-test-line-pdlang: golden/libpd/hvsignal-test-line.out
	exact $@ $^
	trace $@ $^

hvsignal-test-lop-hvcc: golden/hvcc/hvsignal-test-lop.out
	exact $@ $^
	trace $@ $^

hvsignal-test-lop-libpd hvsignal-test-lop-pdlang: golden/libpd/hvsignal-test-lop.out
	exact $@ $^
	trace $@ $^

hvsignal-test-noise-hvcc: golden/hvcc/hvsignal-test-noise.out
	exact $@ $^
	trace $@ $^

hvsignal-test-noise-libpd hvsignal-test-noise-pdlang: golden/libpd/hvsignal-test-noise.out
	exact $@ $^
	trace $@ $^

hvsignal-test-osc-hvcc: golden/hvcc/hvsignal-test-osc.out
	exact $@ $^
	trace $@ $^

hvsignal-test-osc-libpd hvsignal-test-osc-pdlang: golden/libpd/hvsignal-test-osc.out
	exact $@ $^
	trace $@ $^

hvsignal-test-phasor-control-hvcc: golden/hvcc/hvsignal-test-phasor-control.out
	exact $@ $^
	trace $@ $^

hvsignal-test-phasor-control-libpd hvsignal-test-phasor-control-pdlang: golden/libpd/hvsignal-test-phasor-control.out
	exact $@ $^
	trace $@ $^

hvsignal-test-phasor-signal-hvcc: golden/hvcc/hvsignal-test-phasor-signal.out
	exact $@ $^
	trace $@ $^

hvsignal-test-phasor-signal-libpd hvsignal-test-phasor-signal-pdlang: golden/libpd/hvsignal-test-phasor-signal.out
	exact $@ $^
	trace $@ $^

hvsignal-test-send_receive-hvcc: golden/hvcc/hvsignal-test-send_receive.out
	exact $@ $^
	trace $@ $^

hvsignal-test-send_receive-libpd hvsignal-test-send_receive-pdlang: golden/libpd/hvsignal-test-send_receive.out
	exact $@ $^
	trace $@ $^

hvsignal-test-tabwrite-hvcc: golden/hvcc/hvsignal-test-tabwrite.out
	exact $@ $^
	trace $@ $^

hvsignal-test-tabwrite-libpd hvsignal-test-tabwrite-pdlang: golden/libpd/hvsignal-test-tabwrite.out
	exact $@ $^
	trace $@ $^

hvsignal-test-vd-hvcc: golden/hvcc/hvsignal-test-vd.out
	exact $@ $^
	trace $@ $^

hvsignal-test-vd-libpd hvsignal-test-vd-pdlang: golden/libpd/hvsignal-test-vd.out
	exact $@ $^
	trace-except $@ $^ "no such delwrite~"
	warned $@ $^ '`vd~` (object 1): no `delwrite~` writes `name`, so it outputs zeros, as in Pd (Pd posts `delread4~: name: no such delwrite~`)'

hvsignal-test-wrap-hvcc: golden/hvcc/hvsignal-test-wrap.out
	exact $@ $^
	trace $@ $^

hvsignal-test-wrap-libpd hvsignal-test-wrap-pdlang: golden/libpd/hvsignal-test-wrap.out
	exact $@ $^
	trace $@ $^
