# Raw filters, clip~ and line~ in a canvas below one tick (`block~ N` with N < 64 in a sub-patch): Pd runs the canvas
# 64 / N times a tick, and each filter is a per-sample loop whose state the object carries from one run to the next,
# so the canvas lowers as a plain sub-patch (docs/DESIGN-block-unit.md "BT5b4d"). Each filter patch feeds a `block~ 1`
# or `block~ 16` canvas from a root `osc~ 440`; every patch prints once at load; each row checks the audio and the print
# trace in libpd and pdlang mode vs libpd. Same row form as subtick.mk.

# clip~ -0.5 0.5 on a 1.3 amplitude sine.
stk_clip1-libpd stk_clip1-pdlang: golden/libpd/stk_clip1.out
	exact $@ $^
	trace $@ $^

stk_clip16-libpd stk_clip16-pdlang: golden/libpd/stk_clip16.out
	exact $@ $^
	trace $@ $^

# rpole~ with its coefficient as an argument (0.5) and as a signal (a 3 Hz osc~ around 0.5, +- 0.4).
stk_rpole1-libpd stk_rpole1-pdlang: golden/libpd/stk_rpole1.out
	exact $@ $^
	trace $@ $^

stk_rpole16-libpd stk_rpole16-pdlang: golden/libpd/stk_rpole16.out
	exact $@ $^
	trace $@ $^

stk_rpsig1-libpd stk_rpsig1-pdlang: golden/libpd/stk_rpsig1.out
	exact $@ $^
	trace $@ $^

stk_rpsig16-libpd stk_rpsig16-pdlang: golden/libpd/stk_rpsig16.out
	exact $@ $^
	trace $@ $^

# cpole~ with its coefficients as arguments (0.5 0.3) and as signals (real part a 3 Hz osc~ around 0.3, +- 0.4;
# imaginary part a 2 Hz osc~, +- 0.3).
stk_cpole1-libpd stk_cpole1-pdlang: golden/libpd/stk_cpole1.out
	exact $@ $^
	trace $@ $^

stk_cpole16-libpd stk_cpole16-pdlang: golden/libpd/stk_cpole16.out
	exact $@ $^
	trace $@ $^

stk_cpsig1-libpd stk_cpsig1-pdlang: golden/libpd/stk_cpsig1.out
	exact $@ $^
	trace $@ $^

stk_cpsig16-libpd stk_cpsig16-pdlang: golden/libpd/stk_cpsig16.out
	exact $@ $^
	trace $@ $^

# Decay to silence: a 20 ms burst (a root line~ envelope on the sine) into `rpole~ 0.99`, `cpole~ 0.9 0.3` and
# `lop~ 100` in a `block~ 16` canvas, which ring down through Pd's PD_BIGORSMALL bounds: the state is flushed after each
# 16-sample run, as Pd's perform does.
stk_rpdec16-libpd stk_rpdec16-pdlang: golden/libpd/stk_rpdec16.out
	exact $@ $^
	trace $@ $^

stk_cpdec16-libpd stk_cpdec16-pdlang: golden/libpd/stk_cpdec16.out
	exact $@ $^
	trace $@ $^

stk_lpdec16-libpd stk_lpdec16-pdlang: golden/libpd/stk_lpdec16.out
	exact $@ $^
	trace $@ $^

# line~ in a `block~ N` canvas (N = 1, 8, 16, 32), fed through an `inlet`: a `1 30` ramp at load, retargeted to
# `-0.5 45` 17 ms in (a `delay 17` the host's `pin` at frame 0 starts); the canvas's line~ scales a root `osc~ 440`.
# Pd steps the ramp once a run of the canvas and counts its ms in runs of N samples.
stk_line1-libpd stk_line1-pdlang: golden/libpd/stk_line1.out
	exact $@ $^
	trace $@ $^

stk_line8-libpd stk_line8-pdlang: golden/libpd/stk_line8.out
	exact $@ $^
	trace $@ $^

stk_line16-libpd stk_line16-pdlang: golden/libpd/stk_line16.out
	exact $@ $^
	trace $@ $^

stk_line32-libpd stk_line32-pdlang: golden/libpd/stk_line32.out
	exact $@ $^
	trace $@ $^

# The same `block~ 16` line~ retargeted by the host: `pin` at frame 1024 sends `-0.5 45` into the canvas. Each row
# also renders with the host calling in blocks of 37 frames (`-hb37`), where the event comes inside a tick (frame
# 1036): libpd takes it at the next tick start, pdlang mode at its own sample, so its line~ retargets at the next
# 16-sample run (deviations.tsv).
HOST_BLOCKS.stk_linehost := 37

stk_linehost-libpd: golden/libpd/stk_linehost.out
	exact $@ $^
	trace $@ $^

stk_linehost-pdlang: golden/libpd/stk_linehost.out
	snr $@ $^ 34.17
	trace $@ $^

# rzero~ 0.5, rzero_rev~ 0.5, czero~ 0.5 0.3, czero_rev~ 0.5 0.3 and biquad~ 1.2 -0.5 0.3 0.2 0.1 (no flush).
stk_rz1-libpd stk_rz1-pdlang: golden/libpd/stk_rz1.out
	exact $@ $^
	trace $@ $^

stk_rz16-libpd stk_rz16-pdlang: golden/libpd/stk_rz16.out
	exact $@ $^
	trace $@ $^

stk_rzr1-libpd stk_rzr1-pdlang: golden/libpd/stk_rzr1.out
	exact $@ $^
	trace $@ $^

stk_rzr16-libpd stk_rzr16-pdlang: golden/libpd/stk_rzr16.out
	exact $@ $^
	trace $@ $^

stk_cz1-libpd stk_cz1-pdlang: golden/libpd/stk_cz1.out
	exact $@ $^
	trace $@ $^

stk_cz16-libpd stk_cz16-pdlang: golden/libpd/stk_cz16.out
	exact $@ $^
	trace $@ $^

stk_czr1-libpd stk_czr1-pdlang: golden/libpd/stk_czr1.out
	exact $@ $^
	trace $@ $^

stk_czr16-libpd stk_czr16-pdlang: golden/libpd/stk_czr16.out
	exact $@ $^
	trace $@ $^

stk_bq1-libpd stk_bq1-pdlang: golden/libpd/stk_bq1.out
	exact $@ $^
	trace $@ $^

stk_bq16-libpd stk_bq16-pdlang: golden/libpd/stk_bq16.out
	exact $@ $^
	trace $@ $^
