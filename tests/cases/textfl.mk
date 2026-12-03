# `text fromlist` in libpd and pdlang mode (Pd 0.56-5 at f009fd8d, src/x_text.c `text_fromlist_list`: the text
# cleared, then `binbuf_restore` of the list; the symbols `;` / `,` end lines): built on the run-time queue as
# `text define`'s `set` of the list's atoms (crates/pdlang-control/src/control/text.rs, "Written texts"). Each
# patch runs from its own `loadbang` beside an `osc~ 440` tone; each row checks the audio and the trace vs libpd.

# Over a `-k` text that `text get` / `text size` read: line 1 before, then the count and lines 0 and 1 after.
ptf_read-libpd ptf_read-pdlang: golden/libpd/ptf_read.out
	exact $@ $^
	trace $@ $^

# Over a text `text insert` also writes: an insert, the list, an insert at line 0, then the count and each line.
ptf_written-libpd ptf_written-pdlang: golden/libpd/ptf_written.out
	exact $@ $^
	trace $@ $^

# A bang is an empty list: the `-k` text cleared (the count before and after, then line 0 past the end).
ptf_bang-libpd ptf_bang-pdlang: golden/libpd/ptf_bang.out
	exact $@ $^
	trace $@ $^

# A list with `,` and `;` lines and an empty line: each line's atoms, terminator and size, and one past the end.
ptf_semi-libpd ptf_semi-pdlang: golden/libpd/ptf_semi.out
	exact $@ $^
	trace $@ $^

# Two `text fromlist` boxes on one text in a row at load, then a third list 5 ms later from a `del`: each list
# replaces the whole text.
ptf_twice-libpd ptf_twice-pdlang: golden/libpd/ptf_twice.out
	exact $@ $^
	trace $@ $^

# Left refused: a list whose last line has no `;` or `,` (an unterminated line, which the queue's cells do not
# hold).
ptf_unterm-libpd ptf_unterm-pdlang:
	refused $@ $^ "(it writes the whole text from the list)"
