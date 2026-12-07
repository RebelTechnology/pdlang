# Delay lines joined through a control path, in libpd and pdlang mode (docs/DESIGN-delay.md section 12): only Pd's
# signal connections enter its DSP sort (src/g_canvas.c:1451), so a `delread~` -> `snapshot~` / `env~` -> `sig~` ->
# `delwrite~` path orders nothing inside the DSP chain and each read keeps Pd's order against its own writer
# (src/d_delay.c:284, 407). Each patch writes an `osc~` into line `a`; the host bangs `pin` at frame 0 into the
# `metro` that bangs the `snapshot~` (a `[f 0]` into the `sig~` beside the `env~`), whose floats are printed. Each
# row checks the audio and the trace vs libpd. hvcc mode is not run: it keeps its refusals of these shapes.

# Line `b` feeds line `a` by a signal wire and line `a` feeds line `b` through `snapshot~` -> `sig~`, at the root, the
# `osc~` created last (dcc_a_root) or first (dcc_a2_root), and inside a sub-patch, its two `outlet~`s to the root `dac~`.
dcc_a_root-libpd dcc_a_root-pdlang: golden/libpd/dcc_a_root.out
	exact $@ $^
	trace $@ $^

dcc_a2_root-libpd dcc_a2_root-pdlang: golden/libpd/dcc_a2_root.out
	exact $@ $^
	trace $@ $^

dcc_b_sub-libpd dcc_b_sub-pdlang: golden/libpd/dcc_b_sub.out
	exact $@ $^
	trace $@ $^

# The same two lines with `env~` -> `[/ 100]` -> `sig~` in place of the metro-banged `snapshot~`.
dcc_e_env-libpd dcc_e_env-pdlang: golden/libpd/dcc_e_env.out
	exact $@ $^
	trace $@ $^

# One line whose read reaches its own writer only through `snapshot~` -> `sig~` -> `*~` -> `+~`, the `osc~` created
# last (dcc_s_self) or first (dcc_s2_self).
dcc_s_self-libpd dcc_s_self-pdlang: golden/libpd/dcc_s_self.out
	exact $@ $^
	trace $@ $^

dcc_s2_self-libpd dcc_s2_self-pdlang: golden/libpd/dcc_s2_self.out
	exact $@ $^
	trace $@ $^

# Controls: a pure signal cascade (line `a` into line `b`) and the control path from `a` into `b` with no wire back.
dcc_c1_sig-libpd dcc_c1_sig-pdlang: golden/libpd/dcc_c1_sig.out
	exact $@ $^
	trace $@ $^

dcc_c3_ctl-libpd dcc_c3_ctl-pdlang: golden/libpd/dcc_c3_ctl.out
	exact $@ $^
	trace $@ $^
