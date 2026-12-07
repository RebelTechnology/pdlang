# A float into a pd-mode `sel` / `select` / `route`, in libpd and pdlang mode vs libpd. Pd compares the float with
# each case by the float `==` (src/x_connective.c at f009fd8d: `sel1_float`, `sel2_float`, `route_list`), so -0
# matches a 0 case and a -0 case matches 0. libpd is built with -ffast-math: that `==` is `comiss` and `je` alone, true
# for an unordered compare, so a NaN (the float or the case a wired right inlet set) matches the case, the first case
# of a float box with several. hvcc's `__switchcase` compares the float's bits. A box's type is its first argument's (`select_new`, `route_new`): with a float first argument a symbol case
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

# A one-argument `sel 0` / `route 0` with its right inlet wired (`sel1`; `route_new`'s `floatinlet_new`), on the
# run-time queue: the counter's -0, -1 and NaN into a box whose right inlet a loadbang set to 0, and 0 or 1 into a
# box whose right inlet takes the -0, -1 and NaN first.
qfe_qw-libpd qfe_qw-pdlang: golden/libpd/qfe_qw.out
	exact $@ $^
	trace $@ $^

# The same boxes on the static loadbang schedule: a 0 into a case of -0, then a 1 into a case of NaN.
qfe_lw-libpd qfe_lw-pdlang: golden/libpd/qfe_lw.out
	exact $@ $^
	trace $@ $^

# A symbol into a float box (`sel1_symbol`, `sel2_symbol`, `route_list` with a symbol first atom): `sel 0`,
# `sel 0 1`, `route 0`, `route 0 1` and a `sel 0` whose right inlet is wired send it to the reject outlet.
qfe_qy-libpd qfe_qy-pdlang: golden/libpd/qfe_qy.out
	exact $@ $^
	trace $@ $^

# Host receives straight into the right inlet of a one-argument `route 0` and `sel 0` (Pd's float inlet,
# `floatinlet_new`): a float sets the case, a list or a bang is the inlet's "inlet: expected 'float'" post and sets
# nothing (src/m_obj.c `inlet_wrong`); the floats into the left inlet then show the case.
qfe_hw-libpd qfe_hw-pdlang: golden/libpd/qfe_hw.out
	exact $@ $^
	trace $@ $^
