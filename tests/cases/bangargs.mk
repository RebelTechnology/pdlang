# A message led by `bang`, `float` or `symbol` with atoms the method does not read, in libpd and pdlang mode:
# `pd_typedmess` (src/m_class.c at f009fd8d) calls a box's bang method with no atom and its float and symbol methods
# with the first atom, before any anything method, so every box (`t a`, `print`, `list prepend`, an abstraction's
# `inlet`) takes `bang 7` as a bang, `float 3 4` as 3 and `symbol x 5` as `symbol x`. Each patch drives a `dac~`;
# each row checks the audio and the trace vs libpd.

# p377a_static: on the static loadbang schedule, `1 bang 7` out of `[route 1]` into `[t a]`, `[print]` and `[list
# prepend 0]`, `list bang 8` out of `[list trim]` into `[print]`, and `1 float 3 4` out of `[route 1]`.
p377a_static-libpd p377a_static-pdlang: golden/libpd/p377a_static.out
	exact $@ $^
	trace $@ $^

# p377b_queue: the same boxes fed from `[r pin]` on the run-time queue (one host bang at frame 0).
p377b_queue-libpd p377b_queue-pdlang: golden/libpd/p377b_queue.out
	exact $@ $^
	trace $@ $^

# p377c_inlet: `bang 7` and `float 3 4` out of `[route 1]` and `symbol x 5` out of `[list trim]` into an
# abstraction's `inlet`, which hands each to `[print]` and `[t a]` -> `[list prepend 1]` -> its `outlet`.
p377c_inlet-libpd p377c_inlet-pdlang: golden/libpd/p377c_inlet.out
	exact $@ $^
	trace $@ $^
