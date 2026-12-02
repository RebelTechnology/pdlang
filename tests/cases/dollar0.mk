# `$0` in libpd and pdlang mode vs libpd. pdlang counts `$0` as Pd does but from 1001 (the root canvas and its
# sub-patches 1001, the k-th abstraction instance 1001 + k); Pd counts from the canvases made since start-up
# (`canvas_getdollarzero`, src/g_canvas.c:273 at f009fd8d), so the two numbers differ by one constant
# (docs/DESIGN-compat.md "`$0`").
# A `$0` inside a name (a delay line, a signal bus, a send / receive) only makes the name unique to its canvas: the
# pdz rows render exactly and print as Pd does, with no warning. A box that uses the number itself (`[f $0]`) gets the
# `dollar-zero-value` warning (docs/CLI.md "Warnings"): the pdzv row's audio is exact, its print differs from Pd's
# (`trace-differs`: the printed number) and it checks the warning. hvcc mode's `$0` is hvcc's own counter, so no hvcc
# row.

# pdz_two: two instances of an abstraction whose delay line, `s~` / `r~` and `throw~` / `catch~` names use `$0`, fed
# by different tones, plus the root's own `$0-dl` delay line: each instance writes and reads its own lines.
pdz_two-libpd pdz_two-pdlang: golden/libpd/pdz_two.out
	exact $@ $^
	trace $@ $^

# pdz_pluck: the root canvas's `$0` names, in a sub-patch as the Patch Library's Pluck has them: `adc~` into
# `[pd body~]`, its `delwrite~ $0-dl` read back by a `delread~ $0-dl 12` into `s~ $0-s`, `r~ $0-s` into
# `throw~ $0-t`, the root's `catch~ $0-t` at the output, and `s $0-freq` at load to an `r $0-freq` that prints.
pdz_pluck-libpd pdz_pluck-pdlang: golden/libpd/pdz_pluck.out
	exact $@ $^
	trace $@ $^

# pdzv_f: `[loadbang] -> [f $0] -> [print a]` beside a tone.
pdzv_f-libpd pdzv_f-pdlang: golden/libpd/pdzv_f.out
	exact $@ $^
	trace-differs $@ $^
	warned $@ $^ '`f $$0` uses a `$$0` number as a value (`f 1001` here)'
