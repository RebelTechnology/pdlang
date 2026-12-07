# A float into a pd-mode `sel` / `select` / `route`, in libpd and pdlang mode vs libpd. Pd compares the float with
# each case by the float `==` (src/x_connective.c at f009fd8d: `sel1_float`, `sel2_float`, `route_list`), so -0
# matches a 0 case and a -0 case matches 0, and a NaN matches nothing; hvcc's `__switchcase` compares the float's
# bits. A box's type is its first argument's (`select_new`, `route_new`): with a float first argument a symbol case
# is the float 0 (`atom_getfloatarg`), with a symbol first argument a float matches no case.

# The run-time queue: `[r pin] -> [metro 10]` drives a counter whose `[mod 3] -> [* -1] -> [expr ...]` gives -0, -1
# and a NaN (`sqrt(-2)`), each into `sel 0`, `sel 0 1`, `sel a`, `sel 1 a`, `sel a 0` and `sel 5 -0`.
qfe_qs-libpd qfe_qs-pdlang: golden/libpd/qfe_qs.out
	exact $@ $^
	trace $@ $^

# The same values into `route 0`, `route 0 1` and `route 1 a`.
qfe_qr-libpd qfe_qr-pdlang: golden/libpd/qfe_qr.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: `[loadbang] -> [0( -> [* -1]`, a -0, into `sel 0`, `sel 0 1`, `sel 1 a`,
# `sel 5 -0`, `route 0` and `route 0 1`.
qfe_ls-libpd qfe_ls-pdlang: golden/libpd/qfe_ls.out
	exact $@ $^
	trace $@ $^
