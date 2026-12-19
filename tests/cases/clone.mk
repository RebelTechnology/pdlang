# Vanilla `clone` of a control-only abstraction in libpd and pdlang mode vs libpd (src/g_clone.c at f009fd8d,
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

# p369e_nextthis: `next`, `this` and `set` (the round-robin phase) are refused by name.
p369e_nextthis-libpd p369e_nextthis-pdlang:
	refused $@ $^ 'clone: a message `next` to a clone is not lowered by pdlang (the instance it reaches depends on the clone'"'"'s round-robin phase)'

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

# p369j_sig2: an abstraction with a signal inlet and outlet is refused by name.
p369j_sig2-libpd p369j_sig2-pdlang:
	refused $@ $^ 'clone: abstraction `p369_s` has a signal inlet or outlet: not lowered by pdlang'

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
