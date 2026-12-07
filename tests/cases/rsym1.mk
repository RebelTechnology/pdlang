# A one-argument symbol `route` with its right inlet wired, in libpd and pdlang mode vs libpd. Pd gives the box a symbol
# inlet that replaces its case (src/x_connective.c at f009fd8d: `route_new`'s `symbolinlet_new`), and the left inlet
# routes against the case it last set: `route_anything` keys a message by its selector, `route_list` a list by its
# type (`list` for 2 or more atoms, `bang` for none, `float` or `symbol` for one). The symbol inlet's class has only a
# symbol method (a one-symbol list reaches it, `pd_defaultlist`) and `inlet_wrong` for anything else
# (src/m_obj.c), which posts "inlet: expected 'symbol' but got '<selector>'" and keeps the case.

# Host bangs into message boxes: `symbol bar` sets the case, then `bar 2`, `foo 1`, `bar`, `bar x 3`, `list 1 2`,
# `float 3`, `bang` and `symbol z` into the left inlet; then the cases `float`, `list`, `bang` and `symbol`, each with
# the messages of its type and of another.
rs1_q-libpd rs1_q-pdlang: golden/libpd/rs1_q.out
	exact $@ $^
	trace $@ $^

# A bang, `float 4`, `list a b`, an empty list, `other 1` and `1 2` into the right inlet (each Pd's post, the case
# kept); a `[symbol]` box's run-time symbol into the right inlet, which a `[$1 7(` of the same symbol then matches as
# a run-time selector; a one-symbol list and an empty `symbol` into the right inlet.
rs1_r-libpd rs1_r-pdlang: golden/libpd/rs1_r.out
	exact $@ $^
	trace $@ $^
