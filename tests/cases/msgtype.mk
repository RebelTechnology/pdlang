# A message whose atoms do not fit its selector or its receiver's method, in libpd and pdlang mode. A message box
# sends through its responder (`messresponder`, src/g_text.c at f009fd8d) with `pd_typedmess` (src/m_class.c): a
# `float` message whose first argument is not a float is `badarg`, Pd's "bad arguments for message 'float' to object
# 'messresponder'" post, and the box sends nothing; `float -2 x` is `float -2`; `symbol 5` is the empty symbol.
# Pd's `pack` (src/x_connective.c) posts "pack_symbol: wrong type" for a symbol into a float slot 0, its float
# inlets (`floatinlet_new`, src/m_obj.c) "inlet: expected 'float' but got '<selector>'", and neither sets a slot; a
# float-case `route` rejects `list foo` as `symbol foo`. pdlang posts the same errors, so each row checks the audio
# and the trace, Pd's posts included, vs libpd. The `s` patches run on the static loadbang schedule, the `t` patches
# from a `del` dispatch at 10 ms (the timed path), the `q` patches on the run-time queue (an `[r pin]` the `.events`
# file bangs, then a `del` at 10 ms). The `-hvcc` rows pin hvcc mode's result for the static-schedule patches.

# `[float foo(` into `[print P]`.
mtyp_s_fprint-libpd mtyp_s_fprint-pdlang: golden/libpd/mtyp_s_fprint.out
	exact $@ $^
	trace $@ $^

mtyp_t_fprint-libpd mtyp_t_fprint-pdlang: golden/libpd/mtyp_t_fprint.out
	exact $@ $^
	trace $@ $^

mtyp_q_fprint-libpd mtyp_q_fprint-pdlang: golden/libpd/mtyp_q_fprint.out
	exact $@ $^
	trace $@ $^

mtyp_s_fprint-hvcc: golden/hvcc/mtyp_s_fprint.out
	exact $@ $^
	trace $@ $^

# `[float foo(` then a bang into `[f]`: `f` keeps its 0.
mtyp_s_ff-libpd mtyp_s_ff-pdlang: golden/libpd/mtyp_s_ff.out
	exact $@ $^
	trace $@ $^

mtyp_t_ff-libpd mtyp_t_ff-pdlang: golden/libpd/mtyp_t_ff.out
	exact $@ $^
	trace $@ $^

mtyp_q_ff-libpd mtyp_q_ff-pdlang: golden/libpd/mtyp_q_ff.out
	exact $@ $^
	trace $@ $^

mtyp_s_ff-hvcc:
	refused $@ $^ '`f` (object 4): a symbol into `f` / `float` (hvcc stores the symbol'

# `[float foo(` then `[3(` into `[+ 1]`.
mtyp_s_fadd-libpd mtyp_s_fadd-pdlang: golden/libpd/mtyp_s_fadd.out
	exact $@ $^
	trace $@ $^

mtyp_t_fadd-libpd mtyp_t_fadd-pdlang: golden/libpd/mtyp_t_fadd.out
	exact $@ $^
	trace $@ $^

mtyp_q_fadd-libpd mtyp_q_fadd-pdlang: golden/libpd/mtyp_q_fadd.out
	exact $@ $^
	trace $@ $^

mtyp_s_fadd-hvcc: golden/hvcc/mtyp_s_fadd.out
	exact $@ $^
	trace $@ $^

# `[symbol 5(` into `[print S]`: the empty symbol.
mtyp_s_sprint-libpd mtyp_s_sprint-pdlang: golden/libpd/mtyp_s_sprint.out
	exact $@ $^
	trace $@ $^

mtyp_t_sprint-libpd mtyp_t_sprint-pdlang: golden/libpd/mtyp_t_sprint.out
	exact $@ $^
	trace $@ $^

mtyp_q_sprint-libpd mtyp_q_sprint-pdlang: golden/libpd/mtyp_q_sprint.out
	exact $@ $^
	trace $@ $^

mtyp_s_sprint-hvcc: golden/hvcc/mtyp_s_sprint.out
	exact $@ $^
	trace $@ $^

# `[float foo(` into `[t a f s]`: no outlet sends.
mtyp_s_ftrig-libpd mtyp_s_ftrig-pdlang: golden/libpd/mtyp_s_ftrig.out
	exact $@ $^
	trace $@ $^

mtyp_t_ftrig-libpd mtyp_t_ftrig-pdlang: golden/libpd/mtyp_t_ftrig.out
	exact $@ $^
	trace $@ $^

mtyp_q_ftrig-libpd mtyp_q_ftrig-pdlang: golden/libpd/mtyp_q_ftrig.out
	exact $@ $^
	trace $@ $^

mtyp_s_ftrig-hvcc: golden/hvcc/mtyp_s_ftrig.out
	exact $@ $^
	trace $@ $^

# `[float -2 x(` into `[t a f s]`: `float -2`.
mtyp_s_fxtrig-libpd mtyp_s_fxtrig-pdlang: golden/libpd/mtyp_s_fxtrig.out
	exact $@ $^
	trace $@ $^

mtyp_t_fxtrig-libpd mtyp_t_fxtrig-pdlang: golden/libpd/mtyp_t_fxtrig.out
	exact $@ $^
	trace $@ $^

mtyp_q_fxtrig-libpd mtyp_q_fxtrig-pdlang: golden/libpd/mtyp_q_fxtrig.out
	exact $@ $^
	trace $@ $^

mtyp_s_fxtrig-hvcc: golden/hvcc/mtyp_s_fxtrig.out
	exact $@ $^
	trace $@ $^

# `[foo(` then `[7(` into `[pack 0 0]`: "pack_symbol: wrong type", then `7 0`.
mtyp_s_psym-libpd mtyp_s_psym-pdlang: golden/libpd/mtyp_s_psym.out
	exact $@ $^
	trace $@ $^

mtyp_t_psym-libpd mtyp_t_psym-pdlang: golden/libpd/mtyp_t_psym.out
	exact $@ $^
	trace $@ $^

mtyp_q_psym-libpd mtyp_q_psym-pdlang: golden/libpd/mtyp_q_psym.out
	exact $@ $^
	trace $@ $^

mtyp_s_psym-hvcc: golden/hvcc/mtyp_s_psym.out
	exact $@ $^
	trace $@ $^

# `[bang(` into `[pack 0 0]`'s right inlet, then `[7(`: "inlet: expected 'float' but got 'bang'", then `7 0`.
mtyp_s_pbang-libpd mtyp_s_pbang-pdlang: golden/libpd/mtyp_s_pbang.out
	exact $@ $^
	trace $@ $^

mtyp_t_pbang-libpd mtyp_t_pbang-pdlang: golden/libpd/mtyp_t_pbang.out
	exact $@ $^
	trace $@ $^

mtyp_q_pbang-libpd mtyp_q_pbang-pdlang: golden/libpd/mtyp_q_pbang.out
	exact $@ $^
	trace $@ $^

mtyp_s_pbang-hvcc: golden/hvcc/mtyp_s_pbang.out
	exact $@ $^
	trace $@ $^

# `[list foo(` into `[route 1 2]`: rejected as `symbol foo`.
mtyp_s_rlist-libpd mtyp_s_rlist-pdlang: golden/libpd/mtyp_s_rlist.out
	exact $@ $^
	trace $@ $^

mtyp_t_rlist-libpd mtyp_t_rlist-pdlang: golden/libpd/mtyp_t_rlist.out
	exact $@ $^
	trace $@ $^

mtyp_q_rlist-libpd mtyp_q_rlist-pdlang: golden/libpd/mtyp_q_rlist.out
	exact $@ $^
	trace $@ $^

mtyp_s_rlist-hvcc: golden/hvcc/mtyp_s_rlist.out
	exact $@ $^
	trace $@ $^

# On the queue, `[symbol]`'s stored symbol (a run-time symbol) into `[pack 0 0]`, then `[7(`: "pack_symbol: wrong
# type", then `7 0`.
mtyp_q_rtsym-libpd mtyp_q_rtsym-pdlang: golden/libpd/mtyp_q_rtsym.out
	exact $@ $^
	trace $@ $^
