# A root `s~` / `r~` block send and a root `throw~` / `catch~` ring in a patch with a block unit (a `block~ 128`
# canvas: `osc~ 220 -> outlet~`, or `inlet~ -> *~ 0.5 -> outlet~` where a row says the reader feeds it), in libpd and
# pdlang mode vs libpd: the cut tick orders each reader against its sender as Pd's DSP sort does (lower/build.rs
# `bgm_units`). Pd starts its sort from the objects without signal inputs, the last created first: a reader created
# after its sender runs before it and reads the block the sender stored a tick ago (the sender's ring, read in the
# unit's segment); one created before its sender runs after it and reads this tick's block (the sender's input). A
# sender fed by a unit created last runs after the unit, before the reader; a unit created first runs after the reader.
# A `catch~` sums one term per `throw~`, each placed by its own throw's order. Same row form as tsunit.mk.

# srun_sfirst: root osc~ 440 -> s~ x, created before r~ x -> *~ 0.1 -> dac~ right; the unit -> *~ 0.1 -> dac~ left
# (the ring)
srun_sfirst-libpd srun_sfirst-pdlang: golden/libpd/srun_sfirst.out
	exact $@ $^

# srun_rfirst: as srun_sfirst, the r~ created before the osc~ and the s~ (this tick's block)
srun_rfirst-libpd srun_rfirst-pdlang: golden/libpd/srun_rfirst.out
	exact $@ $^

# srun_throw: osc~ 440 -> throw~ y and osc~ 330 -> throw~ y, both created before catch~ y -> dac~ right (two rings)
srun_throw-libpd srun_throw-pdlang: golden/libpd/srun_throw.out
	exact $@ $^

# srun_throw_cfirst: as srun_throw, the catch~ created first (both throws' blocks of this tick)
srun_throw_cfirst-libpd srun_throw_cfirst-pdlang: golden/libpd/srun_throw_cfirst.out
	exact $@ $^

# srun_throw_mid: as srun_throw, the catch~ created between the two throws (the 440 throw's ring, the 330 throw's
# block of this tick)
srun_throw_mid-libpd srun_throw_mid-pdlang: golden/libpd/srun_throw_mid.out
	exact $@ $^

# srun_unitfed: the unit's output into s~ x, r~ x -> dac~ both channels, created r~, s~, the unit (this tick's block)
srun_unitfed-libpd srun_unitfed-pdlang: golden/libpd/srun_unitfed.out
	exact $@ $^

# srun_unitfed_ufirst: as srun_unitfed, created the unit, s~, r~ (the ring)
srun_unitfed_ufirst-libpd srun_unitfed_ufirst-pdlang: golden/libpd/srun_unitfed_ufirst.out
	exact $@ $^

# srun_throw_unitfed: the unit's output into throw~ y, catch~ y -> dac~ both channels, created the unit, throw~,
# catch~ (the ring)
srun_throw_unitfed-libpd srun_throw_unitfed-pdlang: golden/libpd/srun_throw_unitfed.out
	exact $@ $^

# srun_into: osc~ 440 -> s~ x, created before r~ x, which feeds the unit's inlet~ (inlet~ -> *~ 0.5 -> outlet~) into
# dac~ both channels (the ring, read in the unit's segment)
srun_into-libpd srun_into-pdlang: golden/libpd/srun_into.out
	exact $@ $^

# srun_into_rfirst: as srun_into, the r~ created first (this tick's block, read in the unit's segment)
srun_into_rfirst-libpd srun_into_rfirst-pdlang: golden/libpd/srun_into_rfirst.out
	exact $@ $^

# srun_into_catch: as srun_into with osc~ 440 -> throw~ y, created before catch~ y into the unit (the ring)
srun_into_catch-libpd srun_into_catch-pdlang: golden/libpd/srun_into_catch.out
	exact $@ $^

# srun_loop: r~ x into the unit (inlet~ -> *~ 0.5, plus osc~ 220, -> outlet~), the unit's output into s~ x and dac~
# both channels, the r~ created first (a loop closed through the ring)
srun_loop-libpd srun_loop-pdlang: golden/libpd/srun_loop.out
	exact $@ $^

# srun_env: srun_sfirst plus r~ x -> env~ 256 -> print E (the run-time queue, from the host's `pin`, printed by print
# P): the env~, a sink of the tick's last segment, reads the ring read the unit's segment seeds
srun_env-libpd srun_env-pdlang: golden/libpd/srun_env.out
	exact $@ $^
	trace $@ $^
