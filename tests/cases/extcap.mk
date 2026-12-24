# The externals runtime's per-patch caps (`ext_boxes` in crates/pdlang-control/src/control/ext_q.rs): a patch holds at
# most 128 C external instances and 256 inlets (those `inlet_new` / `floatinlet_new` / `signalinlet_new` make, every
# inlet but a box's first) and 256 outlets, in libpd and pdlang mode. The boxes sit in abstractions of eight beside the
# patches: `p367_x8` chains eight `lrshift~ 0`, `p367_b8` eight `bob~` whose cutoff inlets all take the abstraction's
# second inlet, `p367_r8` eight `pfxcres~`. A patch at a cap is built and matches libpd running the real external
# (`exact`); the box past a cap is refused, naming the count and the table. hvcc mode refuses these classes and has no
# row here.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_PATH.p367d_lets_past := crates/pdlang-control/testdata/extpath/fixtures

# p367a: `osc~ 440` through 16 `p367_x8`, 128 `lrshift~ 0` (128 instances, no inlet past a box's first, 128 outlets),
# to both dac~ inlets.
p367a_inst_cap-libpd p367a_inst_cap-pdlang: golden/libpd/p367a_inst_cap.out
	exact $@ $^

# p367b: `osc~ 440` through 16 `p367_b8`, 128 `bob~` (128 instances, 256 inlets: each `bob~` makes two beside its own,
# 128 outlets), `sig~ 10000` into every cutoff inlet, to both dac~ inlets.
p367b_lets_cap-libpd p367b_lets_cap-pdlang: golden/libpd/p367b_lets_cap.out
	exact $@ $^

# p367c: p367a with one more `lrshift~ 0` before the dac~: the 129th instance is refused.
p367c_inst_past-libpd p367c_inst_past-pdlang:
	refused $@ $^ "a patch with 129 C external instances is not lowered in libpd / pdlang mode: the externals runtime's table of C external instances holds 128 per patch"

# p367d: `osc~ 440` through 11 `p367_r8`, 88 `pfxcres~` (a fixture descriptor of crates/pdlang-control/testdata/extpath/fixtures with
# four signal inlets, no C: the row is never rendered), each making three inlets beside its own: the 86th box takes the
# inlets to 258 and is refused.
p367d_lets_past-libpd p367d_lets_past-pdlang:
	refused $@ $^ "a patch with 258 C external inlets is not lowered in libpd / pdlang mode: the externals runtime's table of C external inlets holds 256 per patch"
