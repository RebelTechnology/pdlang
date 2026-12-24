# An `#X` record whose selector Pd's canvas has no method for, in libpd and pdlang mode vs libpd: Pd posts "error:
# canvas: no method for '<selector>'" at load (`pd_defaultanything`, src/m_class.c:300 at f009fd8d), makes no box and
# loads the rest of the file, so the record takes no box index and the `#X connect`s around it are Pd's. pdlang ignores
# it with an `unknown-record` warning (docs/CLI.md "Warnings"; docs/DESIGN-parser.md "Box indices"). Each patch is
# committed, tests/tools/mkprobe.py's from a spec kept outside this repository, with the record added by hand where it takes
# no index: between two boxes a connect names, before a `t b b` fan-out, after the connects, inside a sub-patch. A
# loadbang prints and sets a `sig~` into both `dac~` channels, so a miscount rewires or refuses the patch. Each row
# checks the audio, the print trace without Pd's console post (pdlang posts nothing at run time: `trace-except`) and the
# warning. hvcc mode refuses such a file, as hvcc does ("Don't know how to parse line"), so no hvcc row.

# `#X bogus 1 2;` between the loadbang (box 0) and the message box (box 1) it feeds.
pxr_a_between-libpd pxr_a_between-pdlang: golden/libpd/pxr_a_between.out
	exact $@ $^
	trace-except $@ $^ '^error: canvas: no method for '
	warned $@ $^ '`#X bogus` is ignored, as Pd ignores it (Pd: "canvas: no method for'

# `#X bogus 1 2;` before a `t b b` whose two outlets print in Pd's right-to-left order.
pxr_b_fanout-libpd pxr_b_fanout-pdlang: golden/libpd/pxr_b_fanout.out
	exact $@ $^
	trace-except $@ $^ '^error: canvas: no method for '
	warned $@ $^ '`#X bogus` is ignored, as Pd ignores it (Pd: "canvas: no method for'

# `#X frobnicate;` after the last `#X connect`.
pxr_c_after-libpd pxr_c_after-pdlang: golden/libpd/pxr_c_after.out
	exact $@ $^
	trace-except $@ $^ '^error: canvas: no method for '
	warned $@ $^ '`#X frobnicate` is ignored, as Pd ignores it (Pd: "canvas: no method for'

# `#X bogus;` inside a sub-patch, before the `t b b` its connects name, and `#X frobnicate 7;` in the root canvas
# after the sub-patch's box: two posts, two warnings (a row keeps one result per check: the sub-patch's is checked).
pxr_d_sub-libpd pxr_d_sub-pdlang: golden/libpd/pxr_d_sub.out
	exact $@ $^
	trace-except $@ $^ '^error: canvas: no method for '
	warned $@ $^ '`#X bogus` is ignored, as Pd ignores it (Pd: "canvas: no method for'
