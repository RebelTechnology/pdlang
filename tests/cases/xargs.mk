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

# A typed class with creation arguments past the ones its Pd creator reads: `pd_typedmess` (src/m_class.c 1094-1156
# at f009fd8d) takes one atom per wanted type and never reads the rest, and Pd posts nothing, so the trace is the
# whole one. One patch per class shape: a control unop (`sqrt 2 9`), `f 3 2 1`, `stripnote 1`, `moses 5 9` (an
# hvcc libs/pd abstraction with a default), `mtof~ 3`, `ftom~ 3` and `biquad~` with six arguments. hvcc mode refuses
# them (tests/cases/hvrefused.mk), so no hvcc row.

pxarg_unop-libpd pxarg_unop-pdlang: golden/libpd/pxarg_unop.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`sqrt` (object 2): the extra arguments `2 9` after `sqrt` are ignored'

pxarg_f-libpd pxarg_f-pdlang: golden/libpd/pxarg_f.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`f` (object 1): the extra arguments `2 1` after `f 3` are ignored'

pxarg_strip-libpd pxarg_strip-pdlang: golden/libpd/pxarg_strip.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`stripnote` (object 2): the extra argument `1` after `stripnote` is ignored'

pxarg_moses-libpd pxarg_moses-pdlang: golden/libpd/pxarg_moses.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`moses` (object 2): the extra argument `9` after `moses 5` is ignored'

pxarg_mtof-libpd pxarg_mtof-pdlang: golden/libpd/pxarg_mtof.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`mtof~` (object 1): the extra argument `3` after `mtof~` is ignored'

pxarg_ftom-libpd pxarg_ftom-pdlang: golden/libpd/pxarg_ftom.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`ftom~` (object 1): the extra argument `3` after `ftom~` is ignored'

pxarg_biquad-libpd pxarg_biquad-pdlang: golden/libpd/pxarg_biquad.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`biquad~` (object 1): the extra argument `7` after `biquad~ 0.5 -0.2 0.3 0.2 0.1` is ignored'
