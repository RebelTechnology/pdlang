# Pd's `pique` (extra/pique/pique.c, vendored as externals/src/pd/pique.c), a C external the compiler builds in
# (externals/descriptors/pique.desc), in libpd and pdlang mode, vs libpd running the real external (the image's libpd.a
# carries it). Every patch holds two 64-point arrays, `pkre` / `pkim`, the DFT (real, imaginary) of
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

# p381f-i: the refused forms: a table name a `$1` carries (a run-time float off [random]), a list built at run time
# ([list prepend] / [list append]), a table a `tabwrite~` writes, and a table a control `tabwrite` writes (refused by the
# table-access check, the message into `pique` naming the table too).
p381f_dollar-libpd p381f_dollar-pdlang:
	refused $@ $^ 'message names a table only the running patch knows, which is not built'

p381g_rtlist-libpd p381g_rtlist-pdlang:
	refused $@ $^ 'message names a table only the running patch knows, which is not built'

p381h_tabwritet-libpd p381h_tabwritet-pdlang:
	refused $@ $^ 'names the table `pkim`, which `tabwrite~` (object 10) writes at run time'

p381i_tabwrite-libpd p381i_tabwrite-pdlang:
	refused $@ $^ '`tabwrite` over table `pkre`: `msg` (object 3) may write it'
