# A `vd~` whose delay comes from a control float, which Pd sorts after its `delwrite~`, in libpd and pdlang mode
# (docs/DESIGN-block-unit.md "BT5b4d"). With no signal into its inlet Pd keeps the float as the inlet's scalar, so the
# reader is a source of the DSP sort at its own place: created before the `inlet~` (or the root chain) that feeds the
# writer, it is reached after the writer and lags `clamp(delay, 1, c_n - N)` behind the writer's input (N the canvas's
# block, 64 on the root canvas), where a reader sorted first lags `clamp(delay, N + 1, c_n)`. Each patch writes
# `phasor~ 0.5` (a ramp of 1 / 96000 a frame) into `delwrite~ d 100` and sends the reader to the left channel, the ramp to
# the right; its `.events` file sends the delay in ms to `[r go]` every 3584 frames: 0, 1, 2, 3, 4.8, 24, 48, 64, 96, 960
# and 4752 samples, then 150 ms, past the line. Each row checks the audio and the trace vs libpd.

# The reader in a sub-patch `[pd c]` (`inlet~ -> delwrite~ d 100`, `block~ N`, a control `inlet` into `vd~ d`, `vd~ ->
# outlet~`, the `vd~` created first), N = 1, 8, 32 and 64.
vdwf_n1-libpd vdwf_n1-pdlang: golden/libpd/vdwf_n1.out
	exact $@ $^
	trace $@ $^

vdwf_n8-libpd vdwf_n8-pdlang: golden/libpd/vdwf_n8.out
	exact $@ $^
	trace $@ $^

vdwf_n32-libpd vdwf_n32-pdlang: golden/libpd/vdwf_n32.out
	exact $@ $^
	trace $@ $^

vdwf_n64-libpd vdwf_n64-pdlang: golden/libpd/vdwf_n64.out
	exact $@ $^
	trace $@ $^

# vdwf_n8 with `delread4~` (Pd's other name of the class).
vdwf_n8_d4-libpd vdwf_n8_d4-pdlang: golden/libpd/vdwf_n8_d4.out
	exact $@ $^
	trace $@ $^

# The same on the root canvas, no `block~`: `[r go] -> [vd~ d]` created before `phasor~ -> delwrite~` (writer first),
# and created after it (vdwf_rootrd: Pd sorts the reader first).
vdwf_root-libpd vdwf_root-pdlang: golden/libpd/vdwf_root.out
	exact $@ $^
	trace $@ $^

vdwf_rootrd-libpd vdwf_rootrd-pdlang: golden/libpd/vdwf_rootrd.out
	exact $@ $^
	trace $@ $^

# The delay past the line from frame 0 (150 ms), so the read sits at the line's limit from the first tick, then the
# delays above: at N = 1 and 64 and on the root canvas.
vdwf_n1_lim-libpd vdwf_n1_lim-pdlang: golden/libpd/vdwf_n1_lim.out
	exact $@ $^
	trace $@ $^

vdwf_n64_lim-libpd vdwf_n64_lim-pdlang: golden/libpd/vdwf_n64_lim.out
	exact $@ $^
	trace $@ $^

vdwf_root_lim-libpd vdwf_root_lim-pdlang: golden/libpd/vdwf_root_lim.out
	exact $@ $^
	trace $@ $^
