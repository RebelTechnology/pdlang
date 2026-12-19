# A message led by the symbol `float` out of a `route` case or a `list trim`, in libpd and pdlang mode vs libpd (Pd
# 0.56-5, pure-data f009fd8d): `route` and `list trim` send a message led by a symbol with `outlet_anything`
# (src/x_connective.c `route_list` / `route_anything`, src/x_list.c `list_trim_list`), and the receiver's
# `pd_typedmess` (src/m_class.c) takes the selector `float` by its float method, so the next box gets the float
# (`float` alone 0, the atoms after the float not read). Each patch plays a `sig~` into the `dac~`; each row checks the
# audio and the print trace. A patch with a patches/<patch>.events file gets host bangs into its `[r goN]` receives,
# each sending one message box on the run-time queue; the others run once at load, on the static schedule.

# p370a_q: on the queue, `1 float 5` -> `[route 1]` (`A: 5`), `1 symbol hi`, `1 list 2 3`, `1 bang`, `foo float 5`
# -> `[route foo]` (`E: 5`), `list float 7` -> `[list trim]` (`F: 7`), and `1 float 5` / `1 list 2 3` through
# `[route 1]` into `[list prepend 9]` (`G: 9 5`, `H: 9 2 3`).
p370a_q-libpd p370a_q-pdlang: golden/libpd/p370a_q.out
	exact $@ $^
	trace $@ $^

# p370b_s: p370a_q's messages at load, from one `[t b b b b b b b b]`.
p370b_s-libpd p370b_s-pdlang: golden/libpd/p370b_s.out
	exact $@ $^
	trace $@ $^

# p370c_zq: on the queue, `1 float` -> `[route 1]`, `foo float` -> `[route foo]` and `list float` -> `[list trim]`
# each print 0; `1 float 5 6` -> `[route 1]` prints 5; `all float 3` -> `[route all]` -> `[route bang]` sends 3 out of
# the reject outlet.
p370c_zq-libpd p370c_zq-pdlang: golden/libpd/p370c_zq.out
	exact $@ $^
	trace $@ $^

# p370d_zs: p370c_zq's messages at load, from one `[t b b b b b]`.
p370d_zs-libpd p370d_zs-pdlang: golden/libpd/p370d_zs.out
	exact $@ $^
	trace $@ $^

# p370e_bad: `1 float foo` -> `[route 1]` -> `[print A]`: Pd's `print` posts "bad arguments for message 'float' to
# object 'print'", a post naming the receiver's class, which pdlang does not model: refused.
p370e_bad-libpd p370e_bad-pdlang:
	refused $@ $^ 'a `float` message whose first argument is not a float, sent on by `route` or `list trim`'

# p372a_q: on the queue, a one-case `route` whose right inlet is connected: `[route foo]` given `symbol foo` there,
# then `foo float 5` (`P1: 6` through `[+ 1]`, `Q1: 5`) and `bar float 7` (rejected whole); `[route foo]` given
# `foo float 5` (`P2: 5`), then `symbol bar` there and `bar float 7` (`P2: 7`); `[route 1]` given `2` there, then
# `2 float 6` (`P3: 6`). And `2 float 4` into `[route 1 2]` (`P4: 4`), `3 float 5` into `[route 1]` (rejected whole).
p372a_q-libpd p372a_q-pdlang: golden/libpd/p372a_q.out
	exact $@ $^
	trace $@ $^

# p372b_s: at load, on the static schedule, `2 float 4` into `[route 1 2]` (`P1: 4`, `Q1: 5` through `[+ 1]`), and
# `3 float 5` (rejected whole) and `1 float 6` (`P2: 6`) into `[route 1]`.
p372b_s-libpd p372b_s-pdlang: golden/libpd/p372b_s.out
	exact $@ $^
	trace $@ $^
