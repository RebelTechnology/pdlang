# A list the host sends into the main inlet of a class without a list method (libpd / pdlang mode): Pd's `obj_list`
# spreads it over the inlets, atoms 2.. first (docs/DESIGN-control-runtime.md section 27 item 9). Each receive gets
# a list, a float, a longer list, a float and a list. No row sends a signal object a bang: Pd posts `no method for
# 'bang'` for the host's, pdlang does not.
#
# - p392h_binop, _osc, _filt, _raw, _table, _fft, _rifft, _framp, _dac, _expr: every class of `main_list_inlets`
#   Pd has, `expr~` and `fexpr~`, with and without a signal on the main inlet.
# - p392h_control: `swap`, `int`, `moses`, `metro`, a bang too.
# - p392h_ways: through `t a`, `t l l`, `spigot`, `route` (a number, the rest, a selector the host sends) and
#   `list split`.
# - p392h_attr: an `[r NAME @hv_param]`; p392h_sender: a receive the patch sends to as well.
# - p392h_region, p392h_regexpr: boxes in a `block~ 256` canvas.
# - p392h_float: `--host-atoms=float`, whose builds spread no host list: single floats, and lists through an
#   `[unpack f f]` of the patch's own.
HOST_ATOMS.p392h_float := float

p392h_binop-libpd p392h_binop-pdlang: golden/libpd/p392h_binop.out
	exact $@ $^
	trace $@ $^

p392h_osc-libpd p392h_osc-pdlang: golden/libpd/p392h_osc.out
	exact $@ $^
	trace $@ $^

p392h_filt-libpd p392h_filt-pdlang: golden/libpd/p392h_filt.out
	exact $@ $^
	trace $@ $^

p392h_raw-libpd p392h_raw-pdlang: golden/libpd/p392h_raw.out
	exact $@ $^
	trace $@ $^

p392h_table-libpd p392h_table-pdlang: golden/libpd/p392h_table.out
	exact $@ $^
	trace $@ $^

p392h_fft-libpd p392h_fft-pdlang: golden/libpd/p392h_fft.out
	exact $@ $^
	trace $@ $^

p392h_rifft-libpd: golden/libpd/p392h_rifft.out
	snr $@ $^ 328.5
	trace $@ $^

p392h_rifft-pdlang: golden/libpd/p392h_rifft.out
	snr $@ $^ 143.7
	trace $@ $^

p392h_framp-libpd p392h_framp-pdlang: golden/libpd/p392h_framp.out
	exact $@ $^
	trace $@ $^

p392h_dac-libpd p392h_dac-pdlang: golden/libpd/p392h_dac.out
	exact $@ $^
	trace $@ $^

p392h_expr-libpd p392h_expr-pdlang: golden/libpd/p392h_expr.out
	exact $@ $^
	trace $@ $^

p392h_control-libpd p392h_control-pdlang: golden/libpd/p392h_control.out
	exact $@ $^
	trace $@ $^

p392h_ways-libpd p392h_ways-pdlang: golden/libpd/p392h_ways.out
	exact $@ $^
	trace $@ $^

p392h_attr-libpd p392h_attr-pdlang: golden/libpd/p392h_attr.out
	exact $@ $^
	trace $@ $^

p392h_sender-libpd p392h_sender-pdlang: golden/libpd/p392h_sender.out
	exact $@ $^
	trace $@ $^

p392h_region-libpd p392h_region-pdlang: golden/libpd/p392h_region.out
	exact $@ $^
	trace $@ $^

p392h_regexpr-libpd p392h_regexpr-pdlang: golden/libpd/p392h_regexpr.out
	exact $@ $^
	trace $@ $^

p392h_float-libpd p392h_float-pdlang: golden/libpd/p392h_float.out
	exact $@ $^
	trace $@ $^
