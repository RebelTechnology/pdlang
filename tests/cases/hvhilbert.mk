# Pd's extra abstraction `hilbert~` (patches/hvhilbert/hilbert~.pd, loaded from the patch's own folder) and a
# symbol-only message into a constant-argument `biquad~`'s inlet 0: in hvcc mode vs mainline hvcc's own C (the hvcc
# goldens, golden/hvcc/; tests/README.md), and in libpd and pdlang mode vs libpd. Each row checks the audio (`exact`)
# and the print trace (`trace`; no patch prints). Every patch feeds `sig~ 1` into the filter and puts the filter's
# output on dac~'s left inlet, the idle carrier `*~ 0` on its right one.
#
# hvcc builds `biquad~` from its libs/pd/biquad~.pd, where inlet 0's message fans through five `__slice`s into the five
# coefficient inlets of `__biquad_k~f`; every receiver (`cBinop_k_onMessage`, `sBiquad_k_onMessage`) acts only
# `if (msg_isFloat(m,0))`, so a symbol leaves the creation-argument coefficients unchanged, and hvcc mode drops the
# symbol message as well. A float or list message there changes a coefficient at run time, which hvcc mode refuses
# ("a message edge from `msg` (object 4) into the signal-only object `biquad~`"; the refusal's unit tests are in
# crates/pdlang-control/src/control/hpsig_cycle97_tests.rs), so philbert_floatmsg and philbert_listmsg have no hvcc
# row. In the pd modes the symbol `clear` is refused with the same diagnostic, so philbert_clearfire has no pd-mode
# row, while Pd's own float (the main signal inlet's scalar) and list (the five coefficients) into inlet 0 build.
# philbert_abs-hvcc is also the suite row of hvcc's supported.md row `hilbert~` (cases/hvscope.mk maps it here).

# philbert_abs: `hilbert~` loaded (its internal `[msg clear]` into four `biquad~` never fires: nothing is wired to
# the abstraction's control inlet); both outlets into dac~'s left inlet.
philbert_abs-hvcc: golden/hvcc/philbert_abs.out
	exact $@ $^
	trace $@ $^

philbert_abs-libpd philbert_abs-pdlang: golden/libpd/philbert_abs.out
	exact $@ $^
	trace $@ $^

# philbert_clearfire: `[loadbang] -> [msg clear] -> biquad~` inlet 0, a symbol message fired at run time.
philbert_clearfire-hvcc: golden/hvcc/philbert_clearfire.out
	exact $@ $^
	trace $@ $^

# philbert_floatmsg: `[loadbang] -> [msg 0.5] -> biquad~` inlet 0.
philbert_floatmsg-libpd philbert_floatmsg-pdlang: golden/libpd/philbert_floatmsg.out
	exact $@ $^
	trace $@ $^

# philbert_listmsg: `[loadbang] -> [msg 0.1 0.2 0.3 0.4 0.5] -> biquad~` inlet 0.
philbert_listmsg-libpd philbert_listmsg-pdlang: golden/libpd/philbert_listmsg.out
	exact $@ $^
	trace $@ $^
