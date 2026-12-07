# Pd's `trigger` / `t` list outlet `l` (src/x_connective.c at f009fd8d: `trigger_new` reads a cast by its first
# character, `l` an `outlet_list` outlet), in libpd and pdlang mode. A bang, a float, a `symbol` message and a list
# reach `trigger_list` (bang, float and symbol as 0 / 1-atom lists, `trigger_bang` / `trigger_float` /
# `trigger_symbol`), whose `l` outlet sends the atoms as a list: a bang the empty list (`print` writes `bang`), `5`
# the list `5`, `symbol foo` the list `foo` (`print` writes `symbol foo`), `list 2 7` the list `2 7`. A message with
# another selector is `trigger_anything`: a `b` outlet bangs, an `a` outlet passes it, and the `l` outlet posts
# `trigger: generic messages can only be converted to 'b' or 'a'` and sends nothing (the trace holds the post as an
# `error:` line). Each patch drives a `dac~`; each row checks the audio and the trace vs libpd. The `q` patches take
# the run-time queue (an `[r pin]` and host receives the `.events` file feeds), `static` the loadbang schedule,
# `timed` a `del` dispatch.

# The queue: constant boxes (`5`, `bang`, `symbol foo`, `list 2 7`, `list`, `list foo 3`, `foo 1`, `list 4`,
# `symbol`, `list bar`) into `[t l a b]`; `5`, `bang`, `symbol foo`, `list 2 7`, `list`, `list foo 3`, `list 4` and
# `7 2` into `[t b s f l]`; host bangs, floats and lists into `[r go] -> [t l b]`.
trl_a_q-libpd trl_a_q-pdlang: golden/libpd/trl_a_q.out
	exact $@ $^
	trace $@ $^

# The queue: `[t l]` into the list consumers `[list split 1]` (`5`, `bang`, `symbol foo`, `list 2 7`, `list foo 3`,
# `list`) and `[unpack f f]` (`2`, `2 7`, `7 2`, `list 4`), and into `[sel 0 2]` (`2`, `2 7`, `7 2`, `0`, `bang`,
# `symbol foo`; host floats and lists into `[r go]`).
trl_b_cons-libpd trl_b_cons-pdlang: golden/libpd/trl_b_cons.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: `5`, `bang`, `list 2 7`, `list`, `list foo 3`, `foo 1` and `list 4` into
# `[t l a b]`; `5`, `bang`, `list 2 7`, `list`, `list 4`, `7 2` and `float` into `[t b f l]`.
trl_c_static-libpd trl_c_static-pdlang: golden/libpd/trl_c_static.out
	exact $@ $^
	trace $@ $^

# A `del` dispatch at 10 ms: `5`, `bang`, `symbol foo`, `list 2 7`, `list`, `list foo 3`, `foo 1` and `list 4` into
# `[t l b]`; `2`, `7 2` and `list 2 7` through `[t l]` into `[sel 0 2]`.
trl_d_timed-libpd trl_d_timed-pdlang: golden/libpd/trl_d_timed.out
	exact $@ $^
	trace $@ $^
