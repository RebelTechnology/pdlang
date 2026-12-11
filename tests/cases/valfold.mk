# The load-time fold of a nameless `[v]` in libpd and pdlang mode (crates/pdlang-control/src/control/symvals.rs
# `pd_value_folds`, docs/DESIGN-else-canvas.md section 2 option (c)): a `[v]` whose name inlet gets one constant
# `[symbol <name>(` once, from a `loadbang` (through `trigger`s), shares the empty name's `vcommon` until then and the
# name's after (Pd's `value_symbol2`, src/x_connective.c at f009fd8d); the name's `vcommon`, bound at load, is first
# in its bus, so a float sent to the name sets it before any receive made at creation gets the message.

# Two `[v]` named `foo` at load, the second by a later `loadbang`: `[9( -> [s foo]` sets the first one's `vcommon`
# (`first: 9`), and the second, still on the empty name, reads 0.
pefo_a_two-libpd pefo_a_two-pdlang: golden/libpd/pefo_a_two.out
	exact $@ $^
	trace $@ $^

# A `[v]` named `foo` at load, no named `value`: a `metro` counter into `[s foo]`, whose `[r foo]` (bound at
# creation) bangs the `[v]`: each read is the float just sent.
pefo_b_metro-libpd pefo_b_metro-pdlang: golden/libpd/pefo_b_metro.out
	exact $@ $^
	trace $@ $^

# A `[v]` named at load with a name a named `value` binds: it shares that `vcommon` (`read: 7`).
pefo_c_named-libpd pefo_c_named-pdlang: golden/libpd/pefo_c_named.out
	exact $@ $^
	trace $@ $^

# A `[v]` named `foo` twice at load, a name `[s foo]` sends to: the second `symbol` frees and remakes its `vcommon`,
# a re-bind the fold does not take.
pefo_d_twice-libpd pefo_d_twice-pdlang:
	refused $@ $^ 'a nameless `value` whose name inlet may give it a name no named `value` binds while the patch sends to that name'
