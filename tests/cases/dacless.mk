# Patches with no `dac~`: Pd runs such a patch with its signal objects (they still compute, nothing reaches the
# output) and its control objects as usual, so each renders silence on both channels, with its prints and host
# sends. pdlang compiles a `dac~`-less patch nothing else refuses the same way in every mode, and reports the
# control plan's or the signal lowering's refusal, located at its box, where one refuses it (docs/DIAGNOSTICS.md
# `no-output`). Each row checks the audio and the trace vs libpd (the pd modes) or vs hvcc's own C (hvcc mode).
# The patches: a lone `bang~`, a lone `tgl`, a `r x` -> `pipe 10` -> `s y` chain fed host floats (its
# `.events`), and an `osc~` -> `*~ 0.1` chain that reaches no `dac~`. The `pipe` patch has no `-hvcc` row: hvcc's
# C takes a host event only into an `[r NAME @hv_param]`, so its oracle cannot send the `.events` to `r x`.

pdac_a_bangt-libpd pdac_a_bangt-pdlang: golden/libpd/pdac_a_bangt.out
	exact $@ $^
	trace $@ $^

pdac_a_bangt-hvcc: golden/hvcc/pdac_a_bangt.out
	exact $@ $^
	trace $@ $^

pdac_b_tgl-libpd pdac_b_tgl-pdlang: golden/libpd/pdac_b_tgl.out
	exact $@ $^
	trace $@ $^

pdac_b_tgl-hvcc: golden/hvcc/pdac_b_tgl.out
	exact $@ $^
	trace $@ $^

pdac_d_ctl_ok-libpd pdac_d_ctl_ok-pdlang: golden/libpd/pdac_d_ctl_ok.out
	exact $@ $^
	trace $@ $^

pdac_f_sig_nodac-libpd pdac_f_sig_nodac-pdlang: golden/libpd/pdac_f_sig_nodac.out
	exact $@ $^
	trace $@ $^

pdac_f_sig_nodac-hvcc: golden/hvcc/pdac_f_sig_nodac.out
	exact $@ $^
	trace $@ $^
