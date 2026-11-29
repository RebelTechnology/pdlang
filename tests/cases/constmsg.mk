# Pd's array method `const` sent to a table's name (a `;` part of a message box, `[s NAME]`, `[send NAME]`), in libpd and
# pdlang mode vs libpd: `garray_const` (src/g_array.c) sets every point at message time, 0 with no argument. Into a
# load-time table a control `tabread` reads (on the run-time queue and on the static loadbang schedule), one a
# `tabreceive~` copies too, a table a control `tabwrite` writes, and a table one `tabsend~` writes at the root or in a
# `block~ 256 4 1` canvas (longer than the block, so the points past it keep the constant; a read right after the
# `const`, before the next run); and the blur's clear, `[bang( -> [$0] -> [; $1-NAME const 0(`, its receiver realised.
# Each row checks the audio and the print trace. Same row form as signal.mk.

pcm_plainr-libpd pcm_plainr-pdlang: golden/libpd/pcm_plainr.out
	exact $@ $^
	trace $@ $^

pcm_plainz-libpd pcm_plainz-pdlang: golden/libpd/pcm_plainz.out
	exact $@ $^
	trace $@ $^

pcm_ldc-libpd pcm_ldc-pdlang: golden/libpd/pcm_ldc.out
	exact $@ $^
	trace $@ $^

pcm_plain-libpd pcm_plain-pdlang: golden/libpd/pcm_plain.out
	exact $@ $^
	trace $@ $^

pcm_ctl-libpd pcm_ctl-pdlang: golden/libpd/pcm_ctl.out
	exact $@ $^
	trace $@ $^

pcm_root-libpd pcm_root-pdlang: golden/libpd/pcm_root.out
	exact $@ $^
	trace $@ $^

pcm_sconst-libpd pcm_sconst-pdlang: golden/libpd/pcm_sconst.out
	exact $@ $^
	trace $@ $^

pcm_blk-libpd pcm_blk-pdlang: golden/libpd/pcm_blk.out
	exact $@ $^
	trace $@ $^

pcm_dolblk-libpd pcm_dolblk-pdlang: golden/libpd/pcm_dolblk.out
	exact $@ $^
	trace $@ $^
