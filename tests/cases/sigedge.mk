# Signal-graph shapes vanilla Pd runs although one of their inputs does nothing, in libpd and pdlang mode vs libpd:
# a signal into the right inlet of a signal binop with a creation argument (`+~` `-~` `*~` `/~` `max~` `min~` `log~`
# `pow~`: the argument makes the inlet a float inlet, src/d_arithmetic.c at f009fd8d), which Pd's DSP sort ignores
# with the console post "audio signal outlet connected to nonsignal inlet (ignored)" (`ugen_connect`,
# src/d_ugen.c:804-813) and pdlang drops with a `dropped-connection` warning; a signal into the inlet of an `r~` /
# `catch~` (a message inlet: Pd's sort ignores it with the same post, src/d_global.c), dropped the same way; a float
# into the frequency inlet of an `osc~` / `phasor~` that also has a signal there (the float sets the scalar the signal
# replaces: no post), dropped with an `ignored-signal-message` warning; an unconnected `rmstodb~` / `ftom~` /
# `powtodb~` input, Pd's main-inlet scalar 0 (src/d_math.c); and a control `s` / `r` / `receive` with a number word
# after its name (`receive_new` / `send_new` read one symbol, src/x_connective.c: Pd drops the rest with no post),
# dropped with an `extra-arguments` warning. Each row checks the audio, the print trace (without Pd's post where it
# makes one: `trace-except`) and the warning. hvcc mode refuses each signal shape (tests/cases/hvrefused.mk pins
# those texts) and reads a receive's non-zero integer word as a priority, so no hvcc row. Each patch is
# committed, tests/tools/mkprobe.py's from a spec kept outside this repository.

# `[osc~ 110] -> [pow~ 2]`, `[osc~ 55]` into its right inlet: Pd's `pow~ 2` of the left signal.
sedg_a_pow_sig-libpd sedg_a_pow_sig-pdlang: golden/libpd/sedg_a_pow_sig.out
	exact $@ $^
	trace-except $@ $^ '^error: audio signal outlet connected to nonsignal inlet'
	warned $@ $^ 'the signal connection from `osc~` (object 1) outlet 0 into inlet 1 is dropped, as vanilla Pd ignores it'

# `[osc~ 300] -> [min~ 0.3]`, `[phasor~ 100]` and a loadbang float 0.1 into its right inlet: the float sets the bound.
sedg_b_min_sig-libpd sedg_b_min_sig-pdlang: golden/libpd/sedg_b_min_sig.out
	exact $@ $^
	trace-except $@ $^ '^error: audio signal outlet connected to nonsignal inlet'
	warned $@ $^ 'the signal connection from `phasor~` (object 1) outlet 0 into inlet 1 is dropped, as vanilla Pd ignores it'

# `[log~ 2]` of `osc~ 110` mapped to [0.5, 1.5], `[phasor~ 7]` into its right inlet: Pd's base 2.
sedg_c_log_sig-libpd sedg_c_log_sig-pdlang: golden/libpd/sedg_c_log_sig.out
	exact $@ $^
	trace-except $@ $^ '^error: audio signal outlet connected to nonsignal inlet'
	warned $@ $^ 'the signal connection from `phasor~` (object 3) outlet 0 into inlet 1 is dropped, as vanilla Pd ignores it'

# `[sig~ 440]` and a loadbang `[220(` into `[osc~ 0]`'s frequency inlet: the signal's 440 Hz.
sedg_d_osc_msg-libpd sedg_d_osc_msg-pdlang: golden/libpd/sedg_d_osc_msg.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ 'a float into signal inlet 0 of `osc~` is ignored, as in Pd'

# `[sig~ 330]` and a loadbang `[110(` into `[phasor~ 0]`'s frequency inlet, a loadbang `[0.25(` into its phase inlet:
# the signal's 330 Hz from phase 0.25.
sedg_e_phasor_msg-libpd sedg_e_phasor_msg-pdlang: golden/libpd/sedg_e_phasor_msg.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ 'a float into signal inlet 0 of `phasor~` is ignored, as in Pd'

# An unconnected `[rmstodb~]` (Pd's 0 for an input <= 0) beside an `[osc~ 440]`, both into both `dac~` channels.
sedg_f_rmstodb-libpd sedg_f_rmstodb-pdlang: golden/libpd/sedg_f_rmstodb.out
	exact $@ $^
	trace $@ $^

# An unconnected `[ftom~]` (Pd's -1500) scaled by 0.0001 and an unconnected `[powtodb~]` (0), beside an `[osc~ 440]`.
sedg_g_ftom-libpd sedg_g_ftom-pdlang: golden/libpd/sedg_g_ftom.out
	exact $@ $^
	trace $@ $^

# `[osc~ 440] -> [s~ foo]`, `[r~ foo] -> [dac~]`, `[sig~ 1]` into the `r~`'s inlet: Pd's `r~` reads only its bus.
sedg_h_rsig-libpd sedg_h_rsig-pdlang: golden/libpd/sedg_h_rsig.out
	exact $@ $^
	trace-except $@ $^ '^error: audio signal outlet connected to nonsignal inlet'
	warned $@ $^ '`r~` (object 2): the signal connection from `sig~` (object 4) outlet 0 into inlet 0 is dropped, as vanilla Pd ignores it'

# `[osc~ 220.7] -> [throw~ a]`, `[catch~ a] -> [dac~]`, `[osc~ 331.3]` into the `catch~`'s inlet: Pd's `catch~` sums
# only its throws.
sedg_i_catchsig-libpd sedg_i_catchsig-pdlang: golden/libpd/sedg_i_catchsig.out
	exact $@ $^
	trace-except $@ $^ '^error: audio signal outlet connected to nonsignal inlet'
	warned $@ $^ '`catch~` (object 2): the signal connection from `osc~` (object 4) outlet 0 into inlet 0 is dropped, as vanilla Pd ignores it'

# A loadbang `[7(` into `[s foo]`, heard by `[r foo 0] -> [print a]` and `[receive foo 3 bar] -> [print b]`: Pd's
# receives read only their name, and print `b: 7` then `a: 7` (the last-bound receive first).
sedg_j_rnum-libpd sedg_j_rnum-pdlang: golden/libpd/sedg_j_rnum.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`receive` (object 5): the words `3 bar` after the name `foo` are ignored'

# A loadbang `[5(` into `[s foo 2]`, heard by `[r foo] -> [print a]`: Pd's `s` reads only its name, `a: 5`.
sedg_k_snum-libpd sedg_k_snum-pdlang: golden/libpd/sedg_k_snum.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`s` (object 2): the word `2` after the name `foo` is ignored'
