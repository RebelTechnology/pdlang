# The host's promise that every call's frame count is a multiple of K (`--host-block-multiple=<K>`, docs/CLI.md;
# docs/STATE-ABI.md "Host block multiple"): each patch's rows build with its HOST_MULT argument, and the suite's host,
# which calls with 64 frames, keeps the promise, so every row is exact against the golden of a build without it.
# phbm_osc is hvcc's tests/pd/signal/test-osc.pd (a verbatim copy, tests/PROVENANCE) at K = 8: its -hvcc row against
# hvcc's own C, also run on wasm32 and linked for thumbv7em (the derived rows), whose sample loop the flag builds with
# no remainder; its -libpd / -pdlang rows against libpd. phbm_filt, a hand probe at K = 4, runs the pd modes' tick runs
# (lop~, hip~) and a loadbang message into an osc~ under the mask, against libpd.

HOST_MULT.phbm_osc := 8
HOST_MULT.phbm_filt := 4

phbm_osc-hvcc: golden/hvcc/phbm_osc.out
	exact $@ $^
	trace $@ $^

phbm_osc-libpd phbm_osc-pdlang: golden/libpd/phbm_osc.out
	exact $@ $^
	trace $@ $^

phbm_filt-libpd phbm_filt-pdlang: golden/libpd/phbm_filt.out
	exact $@ $^
	trace $@ $^
