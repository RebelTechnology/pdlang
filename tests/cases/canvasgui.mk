# Messages sent to a canvas by its name in libpd and pdlang mode (docs/CLI.md "Warnings", `canvas-gui-method`).
# Each Pd canvas binds `pd-<its name>` (src/g_canvas.c `canvas_bind` at f009fd8d): a `[pd sub]` `pd-sub`, the root
# patch and each abstraction instance `pd-<file>.pd`. The canvas's GUI methods `vis`, `dirty`, `goprect` and
# `donecanvasdialog` change only its window or saved state, which a headless Pd has none of: pdlang drops each with
# the warning, and the audio and the trace are libpd's. Every other canvas method (dynamic patching: `obj`,
# `connect`, `clear`; `loadbang`, ...) is refused by name. hvcc mode reads no canvas name, so no hvcc row.

# pcgm_a: `[loadbang] -> [t b b b b]` into four `;` boxes, `; pd-sub dirty 0`, `vis 0`, `goprect 0 0 100 100` and
# `donecanvasdialog 0 0 0`, beside a `[pd sub]`, then a print (the static schedule).
pcgm_a-libpd pcgm_a-pdlang: golden/libpd/pcgm_a.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`dirty` to the canvas name `pd-sub` dropped'
	warned $@ $^ '`vis` to the canvas name `pd-sub` dropped'
	warned $@ $^ '`goprect` to the canvas name `pd-sub` dropped'
	warned $@ $^ '`donecanvasdialog` to the canvas name `pd-sub` dropped'

# pcgm_b: a `metro 100` into `[dirty 0(` and `[vis 0(`, both into `[s pd-sub]`, and a print (the run-time queue).
pcgm_b-libpd pcgm_b-pdlang: golden/libpd/pcgm_b.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`dirty` to the canvas name `pd-sub` dropped'
	warned $@ $^ '`vis` to the canvas name `pd-sub` dropped'

# pcgm_two: one box of two GUI messages, `[dirty 0, vis 0(`, into `[s pd-sub]` at load.
pcgm_two-libpd pcgm_two-pdlang: golden/libpd/pcgm_two.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`dirty` to the canvas name `pd-sub` dropped'
	warned $@ $^ '`vis` to the canvas name `pd-sub` dropped'

# pcgm_abs: the root's `; pd-pcgm_abs.pd dirty 0` (the root patch's name) and, in the abstraction `pcgm_absx`,
# `; pd-pcgm_absx.pd vis 0, goprect 0 0 50 50` (the instance's name), each beside a print at load.
pcgm_abs-libpd pcgm_abs-pdlang: golden/libpd/pcgm_abs.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`dirty` to the canvas name `pd-pcgm_abs.pd` dropped'
	warned $@ $^ '`vis` to the canvas name `pd-pcgm_absx.pd` dropped'
	warned $@ $^ '`goprect` to the canvas name `pd-pcgm_absx.pd` dropped'

# pcgm_edit: `; pd-sub obj 10 10 f 2` and `; pd-sub connect 0 0 1 0` at load: dynamic patching, refused.
pcgm_edit-libpd pcgm_edit-pdlang:
	refused $@ $^ '`obj` sent to the canvas name `pd-sub` (an editing method: dynamic patching changes the canvas the compile has built) is not supported in libpd / pdlang mode'

# pcgm_lb: `[loadbang(` into `[s pd-sub]`, whose `[pd sub]` holds a loadbang into a print: Pd bangs it again.
pcgm_lb-libpd pcgm_lb-pdlang:
	refused $@ $^ '`loadbang` from `msg` (object 1) sent to the canvas name `pd-sub` (it sends `loadbang` to the canvas'"'"'s boxes again) is not supported in libpd / pdlang mode'
