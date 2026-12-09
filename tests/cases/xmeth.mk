# Method calls of C externals that are units (a signal let: pdlang's built-in `bob~` and `lrshift~`, and `loop~` from
# the descriptor folder harness/testdata/extpath/descriptors, as cases/extpath.mk builds it), in libpd and pdlang mode,
# vs libpd running the real external. A message into a unit's main signal inlet that is not a float (`saturation 0.3`,
# `clear`, `set 0.5`, a bang) is a call of the class's method on the run-time queue, run in control time before the
# next tick's `perform`, as Pd runs it; a message the class has no method for (`clear` into lrshift~) posts Pd's
# `lrshift~: no method for 'clear'` line and changes nothing. A float into a signal inlet stays that inlet's constant
# signal. One rule per patch; each lowered row checks the audio (`exact`) and the print trace (`trace`, which holds
# the posts). hvcc mode refuses these classes and has no row.
#
# - xmeth_a: `saturation 0.3` into a bob~ (cutoff 800, resonance 3.5 from floats) from a [loadbang].
# - xmeth_b: `clear` into a resonant bob~ every 230 ms from a [metro] an [r pin] starts (the host bangs `pin` at
#   frame 0, the patch's .events file).
# - xmeth_c: `oversample 4` from a [loadbang], then `saturation 4` from a [delay 400] an [r pin] starts.
# - xmeth_d: `clear` into lrshift~ every 300 ms from a [metro]: lrshift~ has no `clear` method, so each is Pd's post.
# - xmeth_e: `set 0.5` into loop~ (its phase) from a [loadbang], a float 1 as its transposition and 1000 as its window.
# - xmeth_f: a bang into loop~ (the phase back to 0) every 170 ms from a [metro], its window an osc~.
# - xmeth_g, h, i: refused, each naming the class: `set foo` into loop~ (a symbol argument), `clear` into bob~'s
#   signal inlet 1 (Pd's signal inlet past the first takes only a float or a signal), and `saturation 2, 0.5` into
#   bob~ (the float 0.5 reaches the main signal inlet beside the call, Pd's scalar, which the queue does not set).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_PATH.xmeth_e_loop_set := harness/testdata/extpath/descriptors
EXT_PATH.xmeth_f_loop_bang_metro := harness/testdata/extpath/descriptors
EXT_PATH.xmeth_g_loop_set_symbol := harness/testdata/extpath/descriptors

xmeth_a_bob_saturation-libpd xmeth_a_bob_saturation-pdlang: golden/libpd/xmeth_a_bob_saturation.out
	exact $@ $^
	trace $@ $^

xmeth_b_bob_clear_metro-libpd xmeth_b_bob_clear_metro-pdlang: golden/libpd/xmeth_b_bob_clear_metro.out
	exact $@ $^
	trace $@ $^

xmeth_c_bob_sat_delay-libpd xmeth_c_bob_sat_delay-pdlang: golden/libpd/xmeth_c_bob_sat_delay.out
	exact $@ $^
	trace $@ $^

xmeth_d_lrshift_clear_metro-libpd xmeth_d_lrshift_clear_metro-pdlang: golden/libpd/xmeth_d_lrshift_clear_metro.out
	exact $@ $^
	trace $@ $^

xmeth_e_loop_set-libpd xmeth_e_loop_set-pdlang: golden/libpd/xmeth_e_loop_set.out
	exact $@ $^
	trace $@ $^

xmeth_f_loop_bang_metro-libpd xmeth_f_loop_bang_metro-pdlang: golden/libpd/xmeth_f_loop_bang_metro.out
	exact $@ $^
	trace $@ $^

xmeth_g_loop_set_symbol-libpd xmeth_g_loop_set_symbol-pdlang:
	refused $@ $^ '`loop~` (object 4): a message into a C external other than a bang, a float, a list of floats'

xmeth_h_bob_clear_inlet1-libpd xmeth_h_bob_clear_inlet1-pdlang:
	refused $@ $^ 'into `bob~` (object 3) inlet 1: the message `clear` is not a float, and a signal inlet of a C external past the first'

xmeth_i_bob_call_and_float-libpd xmeth_i_bob_call_and_float-pdlang:
	refused $@ $^ '`bob~` (object 3): a float or a list of floats into the main signal inlet of a C external'
