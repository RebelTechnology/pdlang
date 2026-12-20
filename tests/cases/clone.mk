# Vanilla `clone` in libpd and pdlang mode vs libpd (src/g_clone.c at f009fd8d,
# docs/DESIGN-clone.md): the loader expands the box into a `[pd]` sub-patch of the instances and a router of vanilla
# boxes. Each patch has the abstraction it clones beside it and a constant tone into its own dac~; a patch with a
# patches/<patch>.events file gets host bangs into its `[r goN]` receives (tests/events.h), each sending one message
# box into the clone. Each row checks the audio and the print trace; a row whose messages make Pd post an `error:` line
# leaves those lines out of the compare (Pd's console post, the message dropped in pdlang: docs/DESIGN-compat.md
# "clone-errors"). hvcc has no `clone`: one hvcc row keeps its refusal.

# p369a_n2: `clone p369_c 2`, `0 5` then `1 7 8`: `$1` per instance, the leading number routes and is removed, and
# the outlet puts the instance number back in front.
p369a_n2-libpd p369a_n2-pdlang: golden/libpd/p369a_n2.out
	exact $@ $^
	trace $@ $^

p369a_n2-hvcc:
	refused $@ $^ '`clone` (object 4): is not lowered by the run-time control queue'

# p369b_msgs: `clone p369_c 3` fed numbers out of range, a selector, a bang, a bare number, `1 symbol hi`, `1 foo 2`
# and `vis 0 1`: Pd posts an error for the first four, which reach no instance.
p369b_msgs-libpd p369b_msgs-pdlang: golden/libpd/p369b_msgs.out
	exact $@ $^
	trace-except $@ $^ '^error: clone'

# p369c_start1: `clone -s 1 p369_c 2`: the numbers 1 and 2 route, 0 and 3 are out of range.
p369c_start1-libpd p369c_start1-pdlang: golden/libpd/p369c_start1.out
	exact $@ $^
	trace-except $@ $^ '^error: clone: instance number'

# p369d_all: `all ...` reaches every instance, instance 0 first, each instance's output before the next instance; a
# bare `all` reaches none.
p369d_all-libpd p369d_all-pdlang: golden/libpd/p369d_all.out
	exact $@ $^
	trace $@ $^

# p369e_nextthis: `next 1`, `this 3`, `set 5` (the round-robin phase): the phase starts at the last instance, `next`
# moves it to instance 0 and `this` stays there; `set` sends nothing.
p369e_nextthis-libpd p369e_nextthis-pdlang: golden/libpd/p369e_nextthis.out
	exact $@ $^
	trace $@ $^

# p369f_loadbang: the instances' loadbangs run at load, instance 0 first, before the parent's own.
p369f_loadbang-libpd p369f_loadbang-pdlang: golden/libpd/p369f_loadbang.out
	exact $@ $^
	trace $@ $^

# p369g_outorder: two outlets; per instance, outlet 1 before outlet 0, and outlet 0's two receivers in connection
# order.
p369g_outorder-libpd p369g_outorder-pdlang: golden/libpd/p369g_outorder.out
	exact $@ $^
	trace $@ $^

# p369h_args: the creation arguments with `-x`, the count before the name and `-s 5`.
p369h_args-libpd p369h_args-pdlang: golden/libpd/p369h_args.out
	exact $@ $^
	trace $@ $^

# p369i_dollar0: each instance's `$0` is its own: its `$0-v` send reaches only its own receive.
p369i_dollar0-libpd p369i_dollar0-pdlang: golden/libpd/p369i_dollar0.out
	exact $@ $^
	trace $@ $^

# p369j_sig2: `sig~ 1` into `clone -s 1 p369_s 2`, each instance `*~ $1`: the outlet is the instances' sum, 3.
p369j_sig2-libpd p369j_sig2-pdlang: golden/libpd/p369j_sig2.out
	exact $@ $^
	trace $@ $^

# p369m_resize: `resize` (a run-time count) is refused by name.
p369m_resize-libpd p369m_resize-pdlang:
	refused $@ $^ 'clone: a message `resize` to a clone is not lowered by pdlang: the number of instances is fixed when the patch is loaded'

# p369n_inlets2: two inlets, each routed on its own; a bare 3 into the right one is out of range.
p369n_inlets2-libpd p369n_inlets2-pdlang: golden/libpd/p369n_inlets2.out
	exact $@ $^
	trace-except $@ $^ '^error: clone: instance number'

# p369o_plainlb: p369f's control, a plain abstraction in the clone's place: the same order.
p369o_plainlb-libpd p369o_plainlb-pdlang: golden/libpd/p369o_plainlb.out
	exact $@ $^
	trace $@ $^

# p369p_outproxy: what the outlet sends for a selector, a symbol, a bang, a float, a list and nothing: one list, the
# instance number first.
p369p_outproxy-libpd p369p_outproxy-pdlang: golden/libpd/p369p_outproxy.out
	exact $@ $^
	trace $@ $^

# p369r_frac: fractional instance numbers, which Pd truncates and pdlang drops (docs/DESIGN-compat.md
# "clone-fraction"); the whole number 1 routes. Pd's lines of the fractional numbers (payloads 11 to 15) are left out.
p369r_frac-libpd p369r_frac-pdlang: golden/libpd/p369r_frac.out
	exact $@ $^
	trace-except $@ $^ '^error: clone: instance number|1[1-5]$$'

# p369s_canvaslb: `; pd-sub loadbang` into a `[pd sub]` holding a clone, a plain abstraction and a `[loadbang]`: the
# instances' loadbangs run again, in Pd's order.
p369s_canvaslb-libpd p369s_canvaslb-pdlang: golden/libpd/p369s_canvaslb.out
	exact $@ $^
	trace $@ $^

# p369t_fakein: a clone of an abstraction with no inlet has one inlet that drops every message.
p369t_fakein-libpd p369t_fakein-pdlang: golden/libpd/p369t_fakein.out
	exact $@ $^
	trace $@ $^

# p369u_phase: `clone p369_c 3` and the phase: `next` wraps to 0 past the last instance, `set` out of range (5, -0.5)
# is 0 and a fraction is cut (1.7 is 1), `all` keeps the phase, a bare `next` moves it and sends nothing, `this foo
# 2` and `next symbol hi` send their selector, and a numbered message leaves the phase.
p369u_phase-libpd p369u_phase-pdlang: golden/libpd/p369u_phase.out
	exact $@ $^
	trace $@ $^

# p369v_start: `clone -s 1 p369_c 2`: the phase is an index from 0, not shifted by the first instance number (`set 1`
# is instance 2).
p369v_start-libpd p369v_start-pdlang: golden/libpd/p369v_start.out
	exact $@ $^
	trace $@ $^

# p369w_two: `clone p369_two 2`: one phase shared by both inlets; `next`, `this` and `set` into either move or read it.
p369w_two-libpd p369w_two-pdlang: golden/libpd/p369w_two.out
	exact $@ $^
	trace $@ $^

# p369x_lbnext: a loadbang's `next 1, next 2, this 3` into a clone, on the static loadbang schedule.
p369x_lbnext-libpd p369x_lbnext-pdlang: golden/libpd/p369x_lbnext.out
	exact $@ $^
	trace $@ $^

# p369y_recv: the phase's methods from a `[r cmd]`, the clone's only source: message boxes into `[s cmd]` send
# `next`, `this`, `set`, a numbered message, `all` and `this foo 7`.
p369y_recv-libpd p369y_recv-pdlang: golden/libpd/p369y_recv.out
	exact $@ $^
	trace $@ $^

# p369z_trig: the phase's methods through a `[t a]` into the clone, `next symbol hi` among them.
p369z_trig-libpd p369z_trig-pdlang: golden/libpd/p369z_trig.out
	exact $@ $^
	trace $@ $^

# p369z_lbtrig: a loadbang's `next 1, next 2, this 3, set 0, this 4` through a `[t a]` into a clone.
p369z_lbtrig-libpd p369z_lbtrig-pdlang: golden/libpd/p369z_lbtrig.out
	exact $@ $^
	trace $@ $^

# p374a_self: instance 0's output fed back into its own clone as `next 8` (`[route 0]` -> `[s cmd]`) while `next 1`
# reaches it: the inner `next` moves the phase, and the outer message reaches instance 0 alone.
p374a_self-libpd p374a_self-pdlang: golden/libpd/p374a_self.out
	exact $@ $^
	trace $@ $^

# p374b_selfset: the same loop sending `set 2`: the phase moves, and the outer `next 1` / `next 9` reach instance 0
# alone.
p374b_selfset-libpd p374b_selfset-pdlang: golden/libpd/p374b_selfset.out
	exact $@ $^
	trace $@ $^

# p376a_all: `all bang`, `all list`, `all 4`, `all list 7 8` and `all symbol hi` into `clone p376_k 3`, whose
# instances print what their inlet passes: each instance gets the bang and the empty list Pd sends, with no bare `all`
# sent to the clone (`all`'s path passes them on).
p376a_all-libpd p376a_all-pdlang: golden/libpd/p376a_all.out
	exact $@ $^
	trace $@ $^

# p376f_allargs: `all bang 5`, `all bang`, `all 3` and `all foo 2`: each instance gets a bang for `bang 5`, its
# arguments dropped as Pd's receiver drops them (`all`'s path makes a bang).
p376f_allargs-libpd p376f_allargs-pdlang: golden/libpd/p376f_allargs.out
	exact $@ $^
	trace $@ $^

# p376b_phase: `next bang 5`, `this bang 3`, `next bang`, `next 2` and `this symbol x`: the phase's instance gets a
# bang for each bang-led form (the phase's path makes a bang).
p376b_phase-libpd p376b_phase-pdlang: golden/libpd/p376b_phase.out
	exact $@ $^
	trace $@ $^

# p376g_phlist: `next list`, `this list`, `next bang`, `this bang`, `next 1` and `this list 4`: the empty list and
# the bang reach the phase's instance as Pd sends them, with no bare `next` or `this` sent to the clone.
p376g_phlist-libpd p376g_phlist-pdlang: golden/libpd/p376g_phlist.out
	exact $@ $^
	trace $@ $^

# p376c_two: `clone p376_k2 2` (two inlets): `all bang`, `next bang 4` and `this 6` into the left, `next bang`,
# `this bang 3` and `all list` into the right.
p376c_two-libpd p376c_two-pdlang: golden/libpd/p376c_two.out
	exact $@ $^
	trace $@ $^

# p376d_lb: a loadbang's `all list, all 4, next bang, this bang 3, this 5` into a clone, on the static loadbang
# schedule.
p376d_lb-libpd p376d_lb-pdlang: golden/libpd/p376d_lb.out
	exact $@ $^
	trace $@ $^

# p376e_refall: a box sending a bare `all` and `all list`: the router keeps `all`'s `[route bang]`, which cannot tell
# the two apart, and `all list` is refused by name.
p376e_refall-libpd p376e_refall-pdlang:
	refused $@ $^ 'clone: a message `all list` to a clone is not lowered by pdlang: the expansion cannot tell it from a bare `all`, which vanilla Pd drops'

# p376h_reflist: a loadbang's `all bang 5, all list` into a clone, on the static loadbang schedule: each instance
# takes the first as a bang and the second as the empty list Pd sends.
p376h_reflist-libpd p376h_reflist-pdlang: golden/libpd/p376h_reflist.out
	exact $@ $^
	trace $@ $^

# p378a_osc3: `osc~ 441` into `clone -s 1 p378_g 3` (`*~ $1`, `*~ 0.1`, `lop~ 3000` each): the outlet sums the
# instances in Pd's order, ((x0 + x1) + x2), which a plain fan-in of the three would not match exactly.
p378a_osc3-libpd p378a_osc3-pdlang: golden/libpd/p378a_osc3.out
	exact $@ $^
	trace $@ $^

# p378b_two: two signal inlets and two signal outlets (`clone p378_m 2`): each inlet reaches its inlet of every
# instance, each outlet sums its outlet of the instances.
p378b_two-libpd p378b_two-pdlang: golden/libpd/p378b_two.out
	exact $@ $^
	trace $@ $^

# p378c_mixed: a signal and a control inlet (`clone p378_c 2`): a loadbang's `0 0.25, 1 0.75` sets each instance's
# gain through the control inlet's router while `osc~ 330` reaches both through the signal inlet.
p378c_mixed-libpd p378c_mixed-pdlang: golden/libpd/p378c_mixed.out
	exact $@ $^
	trace $@ $^

# p378d_one: one instance (`clone -s 2 p378_g 1`): its outlet straight into the clone's.
p378d_one-libpd p378d_one-pdlang: golden/libpd/p378d_one.out
	exact $@ $^
	trace $@ $^

# p378e_float: a loadbang's `0.5` into the signal inlet of `clone -s 1 p369_s 2` with no signal wired to it, the
# inlet's value in every instance (1.5 out); and into a second one that `osc~ 441` feeds, where the signal wins.
p378e_float-libpd p378e_float-pdlang: golden/libpd/p378e_float.out
	exact $@ $^
	trace $@ $^

# p378f_block: a signal clone inside a `[pd b]` with `block~ 128`, and a clone of an abstraction holding its own
# `block~ 128`.
p378f_block-libpd p378f_block-pdlang: golden/libpd/p378f_block.out
	exact $@ $^
	trace $@ $^

# p378g_multi: the multichannel flag `-d` stays refused by name.
p378g_multi-libpd p378g_multi-pdlang:
	refused $@ $^ 'clone: the flag `-d` (multichannel signals) is not lowered by pdlang'

# p378h_outmsg: a message an instance sends through its `outlet~` stays refused, as through any signal sub-patch's.
p378h_outmsg-libpd p378h_outmsg-pdlang:
	refused $@ $^ '`inlet~` / `outlet~` is not lowered (only its signal connections are)'

# p379a_g50: `osc~ 220` into `clone -s 1 p379_gr 50`, each instance a grain-like body: the input recorded into its own
# `table $0-buf 1024` by a `tabwrite~` that a `loadbang` -> `metro 100` restarts, read back by `phasor~ 2` ->
# `tabread~`, scaled by `*~ $1`; on the run-time queue (one timer per instance).
p379a_g50-libpd p379a_g50-pdlang: golden/libpd/p379a_g50.out
	exact $@ $^
	trace $@ $^

# p379b_nest: a clone inside a clone: `all 10` into `clone p379_out 3`, each instance sending `all <10 + $1>` into its
# own `clone p379_in 2 $1` (`[+ $1]` -> `[* $2]`), on the static loadbang schedule.
p379b_nest-libpd p379b_nest-pdlang: golden/libpd/p379b_nest.out
	exact $@ $^
	trace $@ $^

# p379c_g256: p379a's body at 256 instances, each table recorded once (a `loadbang` -> `[t b]` in the metro's place):
# about 12 s to compile in either pd mode.
p379c_g256-libpd p379c_g256-pdlang: golden/libpd/p379c_g256.out
	exact $@ $^
	trace $@ $^

# p379d_own: `clone -s 1 p379_own 4`, each instance recording `*~ $1` of the input into its own `$0-buf` and playing it
# back unscaled: the sum is 1 + 2 + 3 + 4 times the input only if every instance reads its own table.
p379d_own-libpd p379d_own-pdlang: golden/libpd/p379d_own.out
	exact $@ $^
	trace $@ $^

# p379e_m256: p379a at 256 instances: 256 metros, one run-time queue dispatch target each (docs/DESIGN-compat.md
# "Static capacities", `queue-targets-cap`); about 14 s to compile in either pd mode.
p379e_m256-libpd p379e_m256-pdlang: golden/libpd/p379e_m256.out
	exact $@ $^
	trace $@ $^

# p379f_saved: a saved clone's `#A set <i>` / `#A saved <atoms>` records, which Pd sends to the instances' `savestate`
# boxes while the file is read: instance 0 gets `5 a`, instance 2 gets `7`.
p379f_saved-libpd p379f_saved-pdlang: golden/libpd/p379f_saved.out
	exact $@ $^
	trace $@ $^

# p383a_noset: an `#A saved` record with no `#A set` before it restores the last instance (the phase starts at n-1).
p383a_noset-libpd p383a_noset-pdlang: golden/libpd/p383a_noset.out
	exact $@ $^
	trace $@ $^

# p383b_past: `#A set` truncates toward zero (`-0.5` is instance 0, `2.9` instance 2); a record while the phase is past
# the last instance (5) or below 0 (-1) is dropped, as `clone_saved` drops it, with no post.
p383b_past-libpd p383b_past-pdlang: golden/libpd/p383b_past.out
	exact $@ $^
	trace $@ $^

# p383c_set0: a final `#A set 0` starts the round-robin phase at instance 0: a loadbang's `next 1, next 2, this 3`
# reaches instances 1, 2, 2.
p383c_set0-libpd p383c_set0-pdlang: golden/libpd/p383c_set0.out
	exact $@ $^
	trace $@ $^

# p383d_frac: a final `#A set 1.7` is the phase 1: the same messages reach instances 2, 0, 0.
p383d_frac-libpd p383d_frac-pdlang: golden/libpd/p383d_frac.out
	exact $@ $^
	trace $@ $^

# p383e_abs: a saved clone inside an abstraction (`p383_hold`, `clone p379_ss $1`), its records bound in that file and
# its count read with the file's arguments: `p383_hold 3` restores instances 1 and 2, `p383_hold 2` instance 1 only.
p383e_abs-libpd p383e_abs-pdlang: golden/libpd/p383e_abs.out
	exact $@ $^
	trace $@ $^

# p383f_out: a final `#A set 7`, past the last of 3 instances: `this` reaches instance 0 and `next` steps to instance 0
# (`clone_in_this`, `clone_in_next`), as from no other phase.
p383f_out-libpd p383f_out-pdlang: golden/libpd/p383f_out.out
	exact $@ $^
	trace $@ $^

# p383g_neg: the same messages after a final `#A set -2`, below the first instance: the same instances.
p383g_neg-libpd p383g_neg-pdlang: golden/libpd/p383g_neg.out
	exact $@ $^
	trace $@ $^

# p383h_dollar: a clone's `#A saved` record holding a `$` stays refused, as an abstraction instance's.
p383h_dollar-libpd p383h_dollar-pdlang:
	refused $@ $^ '`#A saved` record: it holds a `$$`, which Pd expands against the arguments of the file holding the record; pdlang does not model that, so the record is refused'

# p383i_setsym: an `#A set` of a symbol: Pd posts an error and keeps the phase (instance 2 gets `5`).
p383i_setsym-libpd p383i_setsym-pdlang:
	refused $@ $^ 'clone: an `#A set` record needs a number (`foo` here): Pd posts "bad arguments for message'

# p383j_order: a record for instance 0 after one for instance 1: Pd sends them in file order (`got1: 4`, then `got0:
# 3 c`), the expansion in instance order, so it is refused.
p383j_order-libpd p383j_order-pdlang:
	refused $@ $^ '`#A saved` record: it restores instance 0 of its `clone` after a record restored instance 1; Pd sends the records in file order, pdlang in instance order (the order Pd saves them in), so the record is refused'
