# `pack` creation arguments in libpd and pdlang mode vs libpd, read as Pd's `pack_new` reads them
# (src/x_connective.c:725-755 at f009fd8d): a number is a float slot holding it, a symbol led by `s` a symbol slot,
# one led by `p` a pointer slot, and any other symbol a float slot holding 0 (`foo`, `bar`, `a`); one not led by
# `f` also makes Pd post "pack: <sym>: bad type" when the box is created, a post pdlang does not make, so those rows
# check the trace without it (`trace-except`). Each patch drives an `osc~` into `dac~`; each row checks the audio
# and the print trace. hvcc mode refuses every such argument (hvcc's ERROR_PACK_FLOAT_ARGUMENTS:
# cases/ctlvec.mk `ctlvec-test-pack_wrong_args-hvcc`, cases/hvrefused.mk), so no hvcc row. Each patch is committed,
# tests/tools/mkprobe.py's from a spec kept outside this repository.

# The static loadbang schedule: `[pack foo f]`, `[pack f bar 9]`, `[pack fred 2]` and `[pack a]`, a float into
# each left inlet.
pkta_a_static-libpd pkta_a_static-pdlang: golden/libpd/pkta_a_static.out
	exact $@ $^
	trace-except $@ $^ '^error: pack: .*: bad type'

# The static schedule's timed path, a loadbang `delay 2`: floats into `[pack foo f]`'s left inlet and
# `[pack f bar 9]`'s cold inlet 1, then a bang into `[pack f bar 9]`.
pkta_b_timed-libpd pkta_b_timed-pdlang: golden/libpd/pkta_b_timed.out
	exact $@ $^
	trace-except $@ $^ '^error: pack: .*: bad type'

# The run-time queue (the host bangs `pin` into a `delay 1`): `[pack foo f]`, `[pack f bar 9]` and `[pack x y]`,
# a float or a list into each left inlet.
pkta_c_queue-libpd pkta_c_queue-pdlang: golden/libpd/pkta_c_queue.out
	exact $@ $^
	trace-except $@ $^ '^error: pack: .*: bad type'

# Beside a symbol slot, on the queue: `[pack foo s]` (a symbol into slot 1, then a float into slot 0) and
# `[pack q s]` banged (its symbol slot holds `symbol` until set).
pkta_d_symq-libpd pkta_d_symq-pdlang: golden/libpd/pkta_d_symq.out
	exact $@ $^
	trace-except $@ $^ '^error: pack: .*: bad type'

# A pointer slot (`[pack f p]`): Pd holds a pointer there, pdlang has none and refuses the box.
pkta_e_ptr-libpd pkta_e_ptr-pdlang:
	refused $@ $^ 'a `pack` argument led by `p` (vanilla Pd makes it a pointer slot, which holds a pointer) is not lowered'
