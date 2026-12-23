# Pd's `pique` (extra/pique/pique.c, vendored as externals/src/pd/pique.c), a C external the compiler builds in
# (externals/descriptors/pique.desc), in libpd and pdlang mode, vs libpd running the real external (the image's libpd.a
# carries it). Every p381 patch holds two 64-point arrays, `pkre` / `pkim`, the DFT (real, imaginary) of
# cos(2 pi 5.3 n / 64) + 0.5 cos(2 pi 12 n / 64 + 0.7), and a loadbang sends `pique` a message naming them; the box's
# outlet prints as PK (one `index frequency amplitude real imaginary` list a peak: 3974.16 Hz at 0.9996 and 8991.04
# Hz at 0.5009) and a 440 Hz tone makes the audio. A message's
# constant names reach the box's call as symbols (pdlang_ext_call_fs) and their tables are registered at init. Each
# lowered row checks the audio (`exact`) and the print trace. hvcc mode refuses `pique` and has no row here.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_LIB.p381a_two := 1

# p381a: the default box (100 peaks) on `64 pkre pkim 10`: the two peaks. Also linked with externals/build.sh's library
# (EXT_LIB: its -extlib rows).
p381a_two-libpd p381a_two-pdlang: golden/libpd/p381a_two.out
	exact $@ $^
	trace $@ $^

# p381b: `pique 2`, the same message: the two peaks.
p381b_two2-libpd p381b_two2-pdlang: golden/libpd/p381b_two2.out
	exact $@ $^
	trace $@ $^

# p381c: `errthresh 0.5` before the list (a float method): both peaks fit within it and print.
p381c_errthresh-libpd p381c_errthresh-pdlang: golden/libpd/p381c_errthresh.out
	exact $@ $^
	trace $@ $^

# p381d: a name no table has (`nosuch`): pique's `missing or bad array` error and no list.
p381d_miss-libpd p381d_miss-pdlang: golden/libpd/p381d_miss.out
	exact $@ $^
	trace $@ $^

# p381e: `pique 1`: the larger peak alone.
p381e_one-libpd p381e_one-pdlang: golden/libpd/p381e_one.out
	exact $@ $^
	trace $@ $^

# p381h: a `tabwrite~ pkim` that gets no message, so never writes: p381a's two peaks.
p381h_tabwritet-libpd p381h_tabwritet-pdlang: golden/libpd/p381h_tabwritet.out
	exact $@ $^
	trace $@ $^

# p381f, g, i: the refused forms: a table name a `$1` carries (a run-time float off [random]), a list built at run time
# ([list prepend] / [list append]), and a table a control `tabwrite` writes (refused by the table-access check, the
# message into `pique` naming the table too).
p381f_dollar-libpd p381f_dollar-pdlang:
	refused $@ $^ 'message names a table only the running patch knows, which is not built'

p381g_rtlist-libpd p381g_rtlist-pdlang:
	refused $@ $^ 'message names a table only the running patch knows, which is not built'

p381i_tabwrite-libpd p381i_tabwrite-pdlang:
	refused $@ $^ '`tabwrite` over table `pkre`: `msg` (object 3) may write it'

# p391p: the class's help shape. A sine at 2990 Hz (off the bins of a 64-point transform) goes through `rfft~` into
# `tabwrite~ pkre` and `tabwrite~ pkim`, and a message names both tables to `pique`, which reads the cells as they stand
# at the message. The sine at a tenth is the audio. pdlang mode's `rfft~` is binary32 (`fft-float`), which moves the last
# printed digit of some peaks: those rows compare the prints by value (`trace-value`).
EXT_LIB.p391p_help := 1
EXT_LIB.p391p_long := 1

# p391p_help: the bangs into the writers 100 ms after the load, the message 200 ms after it. Also linked with
# externals/build.sh's library.
p391p_help-libpd p391p_help-pdlang: golden/libpd/p391p_help.out
	exact $@ $^
	trace $@ $^

# p391p_same, p391p_msgfirst: the bangs and the message in one tick, every 20 ms, in either order: the message reads
# what the writers stored up to the tick before.
p391p_same-libpd: golden/libpd/p391p_same.out
	exact $@ $^
	trace $@ $^

p391p_same-pdlang: golden/libpd/p391p_same.out
	exact $@ $^
	trace-value $@ $^ 1e-5

p391p_msgfirst-libpd: golden/libpd/p391p_msgfirst.out
	exact $@ $^
	trace $@ $^

p391p_msgfirst-pdlang: golden/libpd/p391p_msgfirst.out
	exact $@ $^
	trace-value $@ $^ 1e-5

# p391p_long: tables of 1024 points (their cells a block of their own in the ctx), two sines straight into them, and
# `1024 pkre pkim 10` into `pique 5` every 30 ms.
p391p_long-libpd p391p_long-pdlang: golden/libpd/p391p_long.out
	exact $@ $^
	trace $@ $^

# p391p_mixed: only `pkre` has a `tabwrite~`; p391p_idle: `pkim`'s gets no message. `pkim` keeps its saved points.
p391p_mixed-libpd: golden/libpd/p391p_mixed.out
	exact $@ $^
	trace $@ $^

p391p_mixed-pdlang: golden/libpd/p391p_mixed.out
	exact $@ $^
	trace-value $@ $^ 1e-5

p391p_idle-libpd: golden/libpd/p391p_idle.out
	exact $@ $^
	trace $@ $^

p391p_idle-pdlang: golden/libpd/p391p_idle.out
	exact $@ $^
	trace-value $@ $^ 1e-5

# p391p_sub: the tables, the transform and the writers in a sub-patch, banged through a send.
p391p_sub-libpd: golden/libpd/p391p_sub.out
	exact $@ $^
	trace $@ $^

p391p_sub-pdlang: golden/libpd/p391p_sub.out
	exact $@ $^
	trace-value $@ $^ 1e-5

# p391p_reader: a `tabread~` of `pkre` beside `pique`, which is the audio (141.74 dB in pdlang mode).
p391p_reader-libpd: golden/libpd/p391p_reader.out
	exact $@ $^
	trace $@ $^

p391p_reader-pdlang: golden/libpd/p391p_reader.out
	snr $@ $^ 141.73
	trace-value $@ $^ 1e-5

# The refused writers: a second `tabwrite~` of the table, one a `set` re-targets to another table, and one of another
# table a `set` points at this one.
p391p_two-libpd p391p_two-pdlang:
	refused $@ $^ 'names the table `pkre`, which `tabwrite~` (object 14) writes at run time: it writes the table, a second writer'

p391p_setaway-libpd p391p_setaway-pdlang:
	refused $@ $^ 'names the table `pkre`, which `tabwrite~` (object 5) writes at run time: a `set` message re-targets it'

p391p_setto-libpd p391p_setto-pdlang:
	refused $@ $^ 'names the table `pkre`, which `tabwrite~` (object 5) writes at run time: a `set` message points it at the table'
