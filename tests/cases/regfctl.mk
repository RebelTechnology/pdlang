# A float into a filter's coefficient inlet inside a reblocked canvas (`block~ N [O]` in a sub-patch:
# lower/unit/region.rs) in libpd and pdlang mode: lop~ / hip~'s cutoff (inlet 1) and bp~'s centre and q (inlets 1 / 2),
# from the run-time queue (a metro steps the value every 50 ms) and at load. Pd reads lop~'s scalar once a run and
# computes hip~ / bp~'s coefficients when the float arrives, from the canvas's rate (src/d_filter.c at f009fd8d), so
# the filter takes the value at the canvas's next run. Every row is `exact` and its print trace line-exact vs libpd.
# hvcc mode has no row here.

# lop~'s cutoff from the queue in block~ 128 and in block~ 128 2, and at load in block~ 128.
rfc_lop128-libpd rfc_lop128-pdlang: golden/libpd/rfc_lop128.out
	exact $@ $^
	trace $@ $^

rfc_lop128x2-libpd rfc_lop128x2-pdlang: golden/libpd/rfc_lop128x2.out
	exact $@ $^
	trace $@ $^

rfc_lopload-libpd rfc_lopload-pdlang: golden/libpd/rfc_lopload.out
	exact $@ $^
	trace $@ $^

# hip~'s cutoff from the queue in block~ 256.
rfc_hip256-libpd rfc_hip256-pdlang: golden/libpd/rfc_hip256.out
	exact $@ $^
	trace $@ $^

# bp~'s centre from the queue in block~ 128 and its q in block~ 128 2.
rfc_bpf128-libpd rfc_bpf128-pdlang: golden/libpd/rfc_bpf128.out
	exact $@ $^
	trace $@ $^

rfc_bpq128x2-libpd rfc_bpq128x2-pdlang: golden/libpd/rfc_bpq128x2.out
	exact $@ $^
	trace $@ $^
