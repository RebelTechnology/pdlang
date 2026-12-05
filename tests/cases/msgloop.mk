# Synchronous message loops (docs/DESIGN-control-runtime.md section 100): a box whose output reaches it again within
# one message, as Pd's nested method calls. In hvcc mode `poly` is hvcc's own abstraction (libs/pd/poly.pd), whose
# voice search is a counted loop (`pd count`) that outputs from inside its body; the run-time queue builds it as a
# loop statement, and the pending-slot bound accepts it when each delay the body schedules is re-armed (a `clear`
# before its bang) and each `line~` it reaches only replaces its ramp (the one-slot rule, `bounds.rs`). The pd modes
# lower vanilla `poly` with no loop.
#
# The patches: shape F of section 100.1, `[poly 4 1]` with stealing into a `[pack]` printed, its voice numbers routed
# into a `[del 5]` (msgloop-poly, a float into the delay's left inlet sets its time and starts it), into a `line~`
# that sets an `osc~`'s level (msgloop-polyline), or into nothing (msgloop-polybare), driven by host notes and
# velocities into `[r nn]` / `[r vel]`. The `-hvcc` rows are judged against hvcc's own C (golden/hvcc/), the `-libpd`
# / `-pdlang` rows against libpd; every row is exact, trace line-exact.

# msgloop-unstop and msgloop-pipe (the loop refusals, at the end) have no events: their `[r go]` reaches the run-time
# queue only when exposed.
RECEIVE_ALL.msgloop-unstop := 1
RECEIVE_ALL.msgloop-pipe := 1

msgloop-poly-hvcc: golden/hvcc/msgloop-poly.out
	exact $@ $^
	trace $@ $^

msgloop-poly-libpd msgloop-poly-pdlang: golden/libpd/msgloop-poly.out
	exact $@ $^
	trace $@ $^

msgloop-polyline-hvcc: golden/hvcc/msgloop-polyline.out
	exact $@ $^
	trace $@ $^

msgloop-polyline-libpd msgloop-polyline-pdlang: golden/libpd/msgloop-polyline.out
	exact $@ $^
	trace $@ $^

msgloop-polybare-hvcc: golden/hvcc/msgloop-polybare.out
	exact $@ $^
	trace $@ $^

msgloop-polybare-libpd msgloop-polybare-pdlang: golden/libpd/msgloop-polybare.out
	exact $@ $^
	trace $@ $^

# Shape E of section 100.1 (PolySequer's step sequencer): a bang into `[r go]` fills an 8-point table with
# `[random 2]` through a counted `until` (`[8(` -> `until` -> `i` / `+ 1`, reset by a `[0(`), whose body writes the
# counter, `random`'s seed and the table, while `[r ck]` starts a `[metro 10]` into a `[pipe 35]` that keeps
# messages pending; host floats into `[r rd @hv_param 0 7 0]` read the table back. The timing rules see the cells the
# loop writes as unknown, and the pipe's bound reads none of them, so the pd modes build it as without the loop.
# hvcc mode expands `until` into hvcc's `libs/pd/until.pd`, a `[spigot]` recursion it builds as the same counted loop.
# Its row is msgloop-until8hv-hvcc: the same patch with `[r go]` and `[r ck]` as `@hv_param` receives, the only
# receives hvcc's build takes host events into (adding them to msgloop-until8.pd would change its pd-mode rows'
# parameter table).

msgloop-until8hv-hvcc: golden/hvcc/msgloop-until8hv.out
	exact $@ $^
	trace $@ $^

msgloop-until8-libpd msgloop-until8-pdlang: golden/libpd/msgloop-until8.out
	exact $@ $^
	trace $@ $^

# Shapes B and D of section 100.1 and a float sent back into a running `until`: a box re-entered from its own output
# before it has finished, with a stop that depends on run-time state, which the pd modes build as a re-entrant
# procedure (`QStmt::Reentrant`, each re-entry a nested call, as Pd's nested method calls). msgloop-karl
# (laserdave-karl.pd's `[pd lark]`): a `[metro 50]` into a counter `[f 0] x [+ 1]` whose limit comes from the host
# (`[r lim @hv_param 0 20 0]` into `[sel 17]`'s and `[>=]`'s right inlets); at the limit `[sel]` resets the count
# (`[0(` into the `[f]`) and `[>=]` -> `[change]` -> `[sel 1]` -> `[bang(` restarts the metro, which outputs into the
# `[f]` again at once: three entries of the `[f]` at the reset tick. msgloop-karlk: the same with `[sel 3]` /
# `[>= 3]`. msgloop-tgl (Randelope.pd's `[pd sample&hold]`): a gate into a toggle starts `[metro 1]`, whose first
# tick sends `[s pstop]` back into the toggle through a counter that is always 0, so the toggle's second entry stops
# the metro: one tick per gate. msgloop-ureent: a counted `until` (3) whose body sends `[2(` into its left inlet
# while it runs; Pd's nested `until_float` replaces the count, so it prints 0 1 2 3 4. hvcc mode builds the same
# procedures from hvcc's own `metro.pd`, `tgl.pd` and `until.pd`, as hvcc's C runs them (each outlet a direct call,
# so a re-entry is a nested call): the `-hvcc` rows are judged against hvcc's C, which prints `5` and `4` at
# msgloop-karl's first reset tick where Pd prints `0`, `1` and `4`.

msgloop-karl-hvcc: golden/hvcc/msgloop-karl.out
	exact $@ $^
	trace $@ $^

msgloop-karl-libpd msgloop-karl-pdlang: golden/libpd/msgloop-karl.out
	exact $@ $^
	trace $@ $^

msgloop-karlk-hvcc: golden/hvcc/msgloop-karlk.out
	exact $@ $^
	trace $@ $^

msgloop-karlk-libpd msgloop-karlk-pdlang: golden/libpd/msgloop-karlk.out
	exact $@ $^
	trace $@ $^

msgloop-tgl-hvcc: golden/hvcc/msgloop-tgl.out
	exact $@ $^
	trace $@ $^

msgloop-tgl-libpd msgloop-tgl-pdlang: golden/libpd/msgloop-tgl.out
	exact $@ $^
	trace $@ $^

msgloop-ureent-hvcc: golden/hvcc/msgloop-ureent.out
	exact $@ $^
	trace $@ $^

msgloop-ureent-libpd msgloop-ureent-pdlang: golden/libpd/msgloop-ureent.out
	exact $@ $^
	trace $@ $^

# Pd's limit on nested outlet calls (`STACKITER`, src/m_obj.c): the outlet call that would be an event's 1000th
# nested one sets Pd's `overflow`, and until the event's outermost outlet call returns every outlet call posts
# `error: stack overflow` and delivers nothing. msgloop-deep: a counter `[f]` -> `[+ 1]` -> `[moses 600]` back into
# `[f]` (3 nested outlet calls a step) stops at the limit, so `[print done600]` never prints and the post comes once
# (the refused call is the last the chain makes), while `[r go]`'s next connection `[print last600]` still prints; the
# same to 300 from `[r go2]` stays under it. msgloop-deept: the counter through a `[t b f f]` (4 calls a step) whose
# right outlet stores each count in a second `[f]`, read back by `[r show]`, and whose unconnected left outlet is
# called again after the recursion returns: past the limit each level's left outlet posts once more. msgloop-deepn:
# `[f]` -> `[+ 1]` back into `[f]` with no stop, each count stored in a second `[f]` first: Pd ends it at the limit
# with one post. msgloop-subcnt (the harness probe pc223h_host_print, hvcc's `poly.pd` count: a `[spigot]` recursion
# in a `[pd count]` sub-patch, fed host counts): its counts up to 20 print whole, and a count of 400 stops at the
# limit, which the sub-patch's `inlet` and `outlet` boxes (each one more of Pd's outlet calls) move by a step. The pd
# modes build the loops counting Pd's outlet calls (docs/DESIGN-control-runtime.md 100.4 S5).

msgloop-deep-libpd msgloop-deep-pdlang: golden/libpd/msgloop-deep.out
	exact $@ $^
	trace $@ $^

msgloop-deept-libpd msgloop-deept-pdlang: golden/libpd/msgloop-deept.out
	exact $@ $^
	trace $@ $^

msgloop-deepn-libpd msgloop-deepn-pdlang: golden/libpd/msgloop-deepn.out
	exact $@ $^
	trace $@ $^

msgloop-subcnt-libpd msgloop-subcnt-pdlang: golden/libpd/msgloop-subcnt.out
	exact $@ $^
	trace $@ $^

# The loops the run-time queue refuses, named in the patch's terms (docs/DESIGN-control-runtime.md 100.5). Each patch
# falls back to the static schedule, which keeps its `[r go]` inert: the `-Wunsent-receive` warning names the queue's
# refusal. msgloop-unstop: `[r go]` -> `[until]` -> a counter, nothing into the until's right inlet: a bang would loop
# about 4 billion times in Pd, which never returns (so no golden, and no events). msgloop-pipe: a counted `until`
# (`[4(`) whose body sends each count into a `[pipe 10]`, whose pending messages pdlang cannot bound in a loop.

msgloop-unstop-libpd msgloop-unstop-pdlang:
	warned $@ $^ '`r` (object 0): receive `go` has no in-patch sender and is not lowered as a host receiver in this patch (the run-time control queue refuses this patch: `until` (object 1): a bang starts a loop that nothing in the patch stops (no path reaches its right inlet)'

msgloop-pipe-libpd msgloop-pipe-pdlang:
	warned $@ $^ '(the run-time control queue refuses this patch: a counted loop'
	warned $@ $^ 'body sends into a box whose pending messages (a `pipe`, `delay` or `metro`) or state pdlang cannot bound in a loop: it bounds how many messages each `delay`, `pipe` or `metro` keeps pending only outside a loop), so it never fires'
