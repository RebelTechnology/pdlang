# `tabreceive~` over a table a control `tabwrite` / `array set` writes at run time, in libpd and pdlang mode vs libpd:
# Pd's `tabreceive_perform` copies the first min(points, N) of the table's current points at each run of its canvas,
# and a control write lands between DSP ticks. At the root (N = 64) and in a reblocked overlap canvas
# (`block~ 256 4 1`, `block~ 1024 2 1`), the writer outside the canvas or inside it, a `bang~ -> until` writer in
# the canvas, tables shorter and longer than the block. Each row checks the audio and the print trace. Same row form
# as signal.mk.

ptr_root-libpd ptr_root-pdlang: golden/libpd/ptr_root.out
	exact $@ $^
	trace $@ $^

ptr_rshort-libpd ptr_rshort-pdlang: golden/libpd/ptr_rshort.out
	exact $@ $^
	trace $@ $^

ptr_rlong-libpd ptr_rlong-pdlang: golden/libpd/ptr_rlong.out
	exact $@ $^
	trace $@ $^

ptr_aset-libpd ptr_aset-pdlang: golden/libpd/ptr_aset.out
	exact $@ $^
	trace $@ $^

ptr_blk-libpd ptr_blk-pdlang: golden/libpd/ptr_blk.out
	exact $@ $^
	trace $@ $^

ptr_bshort-libpd ptr_bshort-pdlang: golden/libpd/ptr_bshort.out
	exact $@ $^
	trace $@ $^

ptr_blong-libpd ptr_blong-pdlang: golden/libpd/ptr_blong.out
	exact $@ $^
	trace $@ $^

ptr_inblk-libpd ptr_inblk-pdlang: golden/libpd/ptr_inblk.out
	exact $@ $^
	trace $@ $^

ptr_basetin-libpd ptr_basetin-pdlang: golden/libpd/ptr_basetin.out
	exact $@ $^
	trace $@ $^

ptr_b1024-libpd ptr_b1024-pdlang: golden/libpd/ptr_b1024.out
	exact $@ $^
	trace $@ $^

ptr_bangw-libpd ptr_bangw-pdlang: golden/libpd/ptr_bangw.out
	exact $@ $^
	trace $@ $^
