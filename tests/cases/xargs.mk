# An `array` or `text` box with a creation argument its Pd constructor never reads, in libpd and pdlang mode vs
# libpd: Pd posts "warning: <class> ignoring extra argument: ..." (src/x_array.c 154, 407, 542; src/x_text.c 294,
# 804, 1120, 1174 at f009fd8d) and builds the box without it; pdlang drops it in the front end with an
# `extra-arguments` warning (docs/CLI.md "Warnings"). One patch per class shape (`array define` / `size` / `sum` /
# `get` / `max`, `text define` / `size` / `get` / `tolist`), each box's output at load printed and driving a `sig~`.
# Each row checks the audio, the print trace without Pd's console post (pdlang posts nothing at run time:
# `trace-except`; the post is two trace lines, the warning and ` <word>`, postatom's own line) and the warning. hvcc
# mode refuses these classes, so no hvcc row.

pxarg_adefine-libpd pxarg_adefine-pdlang: golden/libpd/pxarg_adefine.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`array` (object 1): the extra argument `9` after `array define xt 8` is ignored'

pxarg_asize-libpd pxarg_asize-pdlang: golden/libpd/pxarg_asize.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`array` (object 2): the extra argument `9` after `array size xt` is ignored'

pxarg_asum-libpd pxarg_asum-pdlang: golden/libpd/pxarg_asum.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`array` (object 2): the extra argument `9` after `array sum xt 1 4` is ignored'

pxarg_aget-libpd pxarg_aget-pdlang: golden/libpd/pxarg_aget.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`array` (object 2): the extra argument `9` after `array get xt 2 3` is ignored'

pxarg_amax-libpd pxarg_amax-pdlang: golden/libpd/pxarg_amax.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`array` (object 2): the extra argument `9` after `array max xt 0 6` is ignored'

pxarg_tdefine-libpd pxarg_tdefine-pdlang: golden/libpd/pxarg_tdefine.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`text` (object 0): the extra argument `x` after `text define -k tt` is ignored'

pxarg_tsize-libpd pxarg_tsize-pdlang: golden/libpd/pxarg_tsize.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`text` (object 2): the extra argument `1` after `text size tt` is ignored'

pxarg_tget-libpd pxarg_tget-pdlang: golden/libpd/pxarg_tget.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`text` (object 3): the extra argument `9` after `text get tt 0 2` is ignored'

pxarg_ttolist-libpd pxarg_ttolist-pdlang: golden/libpd/pxarg_ttolist.out
	exact $@ $^
	trace-except $@ $^ '^(warning: [a-z ]* ignoring extra argument: | [^ ]+)$$'
	warned $@ $^ '`text` (object 2): the extra argument `9` after `text tolist tt` is ignored'
