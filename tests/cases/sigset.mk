# A message box into a signal send or receive (`r~` / `receive~`, `s~` / `send~`, `throw~`, `catch~`), in libpd and
# pdlang mode (src/d_global.c at f009fd8d). `receive~` and `throw~` have a `set` method (`sigreceive_set`,
# `sigthrow_set`): a `set NAME` that only a `loadbang` sends re-targets the box before DSP starts, so it reads (or adds
# into) NAME's bus, at the root and inside a sub-patch. `send~` and `catch~` have no `set`, and `receive~` and `catch~`
# no `float`: Pd posts `error: <class>: no method for '<selector>'` each time such a message arrives and the box is
# unchanged; pdlang drops the edge with an `ignored-signal-message` warning and posts the same line, from a loadbang
# (the static schedule) or from a `[r pin]` the row's `.events` sends (the run-time queue). Every row is `exact`, and
# its print trace (the posts included) line-exact vs libpd, but for the DSP-time `no matching send` post of an `r~`
# no `s~` of its name feeds, which pdlang gives as a compile-time `unsent-receive` warning. hvcc mode has no row here
# (it refuses each shape).

sgst_rset-libpd sgst_rset-pdlang: golden/libpd/sgst_rset.out
	exact $@ $^
	trace $@ $^

sgst_rsetsub-libpd sgst_rsetsub-pdlang: golden/libpd/sgst_rsetsub.out
	exact $@ $^
	trace $@ $^

# The re-targeted `throw~` leaves `catch~ bar` with no thrower: silence on the right channel.
sgst_throwset-libpd sgst_throwset-pdlang: golden/libpd/sgst_throwset.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`catch~` (object 5): no throw~ is named `bar`: it outputs zero'

# The `s~` keeps its name: `r~ foo` has no sender, which Pd posts at DSP start.
sgst_sset-libpd sgst_sset-pdlang: golden/libpd/sgst_sset.out
	exact $@ $^
	trace-except $@ $^ "^error: receive~ foo: no matching send"
	warned $@ $^ '`s~` (object 3): a `set` message from object 1 into `s~` is ignored'
	warned $@ $^ '`r~` (object 4): no s~ is named `foo`: it reads zero'

sgst_rfloatq-libpd sgst_rfloatq-pdlang: golden/libpd/sgst_rfloatq.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`r~` (object 2): a `float` message from object 1 into `r~` is ignored'

sgst_rfloatlb-libpd sgst_rfloatlb-pdlang: golden/libpd/sgst_rfloatlb.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`r~` (object 2): a `float` message from object 1 into `r~` is ignored'

sgst_cfloatq-libpd sgst_cfloatq-pdlang: golden/libpd/sgst_cfloatq.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`catch~` (object 2): a `float` message from object 1 into `catch~` is ignored'

sgst_cfloatlb-libpd sgst_cfloatlb-pdlang: golden/libpd/sgst_cfloatlb.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`catch~` (object 2): a `float` message from object 1 into `catch~` is ignored'

sgst_csetq-libpd sgst_csetq-pdlang: golden/libpd/sgst_csetq.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`catch~` (object 2): a `set` message from object 1 into `catch~` is ignored'
