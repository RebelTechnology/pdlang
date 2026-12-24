# hvcc mode's signal send / receive / throw / catch across graphs vs mainline hvcc's own C (the hvcc goldens,
# golden/hvcc/; tests/README.md): hvcc's `remap_send_receive` gives each connected send a `__varwrite~f` at the end
# of its graph's kept objects and each receive a `__varread~f` placed at the first leaf of its own graph that reaches
# it, a sub-patch running at its place in its parent (docs/DESIGN-delay.md section 13). Each row is judged on its audio
# (`exact`) and its print trace (`trace`; no patch prints). No patch has `noise~`, `random`, `adc~` or host events. The
# last patch also has its rows in the two Pd modes, against libpd.

# An `s~` in a sub-patch fed through a delay-line read there, read by a root `r~` into `dac~` (the read after the
# sub-patch's write: this sample).
hvbus-bell-hvcc: golden/hvcc/hvbus-bell.out
	exact $@ $^
	trace $@ $^

# An `s~` in a sub-patch, read by a root `r~` into `dac~`, no delay line.
hvbus-root-hvcc: golden/hvcc/hvbus-root.out
	exact $@ $^
	trace $@ $^

# A root `r~` into a sub-patch placed before the sub-patch holding its `s~`: the read runs first (the previous sample).
hvbus-early-hvcc: golden/hvcc/hvbus-early.out
	exact $@ $^
	trace $@ $^

# A `throw~` in a sub-patch, its root `catch~` into `dac~`.
hvbus-throw-hvcc: golden/hvcc/hvbus-throw.out
	exact $@ $^
	trace $@ $^

# Two `throw~` in two sub-patches, their root `catch~` into a sub-patch between them: one throw before the read, one
# after it.
hvbus-mix-hvcc: golden/hvcc/hvbus-mix.out
	exact $@ $^
	trace $@ $^

# Two names sent from one sub-patch to root `r~`s, and a root `s~` read inside a sub-patch that is a kept leaf of the
# root (it runs before the root's var writes).
hvbus-names-hvcc: golden/hvcc/hvbus-names.out
	exact $@ $^
	trace $@ $^

# A feedback bus inside one sub-patch: `r~` into a `delwrite~`, the `s~` fed by the line's `delread~`.
hvbus-echo-hvcc: golden/hvcc/hvbus-echo.out
	exact $@ $^
	trace $@ $^

# A root `r~` of an `s~` inside a signal sub-patch, in all three modes: hvcc orders the two across graphs, Pd by its
# DSP sort.
e71b_sr_root_and_sub-libpd e71b_sr_root_and_sub-pdlang: golden/libpd/e71b_sr_root_and_sub.out
	exact $@ $^
	trace $@ $^

e71b_sr_root_and_sub-hvcc: golden/hvcc/e71b_sr_root_and_sub.out
	exact $@ $^
	trace $@ $^
