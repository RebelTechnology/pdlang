# A message `lop~`'s cutoff has no method for, and a receive that mixes such messages with floats into a filter's
# cutoff, in libpd and pdlang mode. `lop~`'s cutoff is a signal inlet (`signalinlet_new`, `siglop_new`,
# src/d_filter.c at f009fd8d): a `set` or `clear` into it posts `error: inlet: expected 'signal' but got '<sel>'`
# (`inlet_wrong`, src/m_obj.c) and the cutoff is unchanged, wired in or through `[s NAME]` / `[r NAME]`
# (`receive_anything`, src/x_connective.c, hands each message on unchanged). A receive that both a `[set 3(` and a float
# box reach, into hip~'s or lop~'s cutoff, posts for the `set` (`expected 'float'` for hip~) and the float sets the
# cutoff. A `[r pin]` -> `[delay 1]` fires the run-time queue (each row's `.events` sends `pin`) unless the row says
# otherwise. Every row is `exact` and its print trace (the posts included) line-exact vs libpd. hvcc mode has no row
# here.

# On the root canvas: a `set` through a receive; from a loadbang (the static schedule, posted once at load); wired
# straight in; a `clear` through a receive.
lpsr_lopsetr-libpd lpsr_lopsetr-pdlang: golden/libpd/lpsr_lopsetr.out
	exact $@ $^
	trace $@ $^

lpsr_lopsetst-libpd lpsr_lopsetst-pdlang: golden/libpd/lpsr_lopsetst.out
	exact $@ $^
	trace $@ $^

lpsr_lopsetw-libpd lpsr_lopsetw-pdlang: golden/libpd/lpsr_lopsetw.out
	exact $@ $^
	trace $@ $^

lpsr_lopclr-libpd lpsr_lopclr-pdlang: golden/libpd/lpsr_lopclr.out
	exact $@ $^
	trace $@ $^

# Inside a reblocked canvas: the lop~ and its receive in block~ 128, the `set` from the root.
lpsr_lopsetreg-libpd lpsr_lopsetreg-pdlang: golden/libpd/lpsr_lopsetreg.out
	exact $@ $^
	trace $@ $^

# A `[t b b]` sends the `set`, then the float, through one name into hip~'s cutoff (the queue and, from a loadbang, the
# static schedule) and into lop~'s cutoff.
lpsr_hipmix-libpd lpsr_hipmix-pdlang: golden/libpd/lpsr_hipmix.out
	exact $@ $^
	trace $@ $^

lpsr_hipmixst-libpd lpsr_hipmixst-pdlang: golden/libpd/lpsr_hipmixst.out
	exact $@ $^
	trace $@ $^

lpsr_lopmix-libpd lpsr_lopmix-pdlang: golden/libpd/lpsr_lopmix.out
	exact $@ $^
	trace $@ $^
