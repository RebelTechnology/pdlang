# A class with no built-in descriptor, compiled from a descriptor loaded with `--ext-path`: Pd's `loop~`
# (extra/loop~/loop~.c, vendored as externals/src/pd/loop~.c), in libpd and pdlang mode, vs libpd running the real
# external (libpd.a defines `loop~` itself, so the oracle links nothing more). Each patch has an argument
# EXT_PATH.<patch> naming the descriptor folder harness/testdata/extpath-cycle287/descriptors (its
# loop~.desc written by `harness/ext_descgen.py --class 'loop~' --setup loop_tilde_setup --src externals/src/pd/loop~.c`),
# so tools/render.sh builds it with --ext-path and links the shim and loop~.c, built with libpd.a's flags. One rule per
# patch; each row checks the audio (`exact`) and the print trace (`trace`). hvcc mode refuses the class and has no row.
#
# `loop~` has two signal inlets (the transposition, the window size in samples) and two signal outlets (the phase, 0 to
# 1, and the window it holds until the phase wraps). Each patch puts the phase on [dac~]'s left inlet and the window,
# scaled by `*~ 0.004`, on its right one. No patch sends `set` or `bang`: a method call of a unit with signal outlets
# is not lowered (the refusal is a driver test).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_PATH.p301a_float_window := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301b_sig_window := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301c_osc_transpose := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301d_neg_window := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301e_noise_transpose := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301f_float_main := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301g_no_window := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301h_host_window := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301i_two_boxes := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301j_beside_lrshift := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301k_subpatch := harness/testdata/extpath-cycle287/descriptors
EXT_PATH.p301l_host_print := harness/testdata/extpath-cycle287/descriptors

# p301a-d: the window as a float from a [loadbang] message box (100), as a swept signal, with an osc~-swept
# transposition, and as a negative float (-73).
p301a_float_window-libpd p301a_float_window-pdlang: golden/libpd/p301a_float_window.out
	exact $@ $^
	trace $@ $^

p301b_sig_window-libpd p301b_sig_window-pdlang: golden/libpd/p301b_sig_window.out
	exact $@ $^
	trace $@ $^

p301c_osc_transpose-libpd p301c_osc_transpose-pdlang: golden/libpd/p301c_osc_transpose.out
	exact $@ $^
	trace $@ $^

p301d_neg_window-libpd p301d_neg_window-pdlang: golden/libpd/p301d_neg_window.out
	exact $@ $^
	trace $@ $^

# p301e-g: the transposition as noise (often out of the class's range, where the phase stops) and as a float into the
# main inlet (its scalar); no window at all (the class's 1-sample clamp).
p301e_noise_transpose-libpd p301e_noise_transpose-pdlang: golden/libpd/p301e_noise_transpose.out
	exact $@ $^
	trace $@ $^

p301f_float_main-libpd p301f_float_main-pdlang: golden/libpd/p301f_float_main.out
	exact $@ $^
	trace $@ $^

p301g_no_window-libpd p301g_no_window-pdlang: golden/libpd/p301g_no_window.out
	exact $@ $^
	trace $@ $^

# p301h: the window from the host into [r win] (p301h_host_window.events: 80 at frame 0, 211 at 15360, -37 at 31232).
p301h_host_window-libpd p301h_host_window-pdlang: golden/libpd/p301h_host_window.out
	exact $@ $^
	trace $@ $^

# p301i-k: two boxes (windows 64 and 150, the phases summed), a box beside the built-in external `lrshift~ 5`, and the
# box inside a [pd sub] sub-patch.
p301i_two_boxes-libpd p301i_two_boxes-pdlang: golden/libpd/p301i_two_boxes.out
	exact $@ $^
	trace $@ $^

p301j_beside_lrshift-libpd p301j_beside_lrshift-pdlang: golden/libpd/p301j_beside_lrshift.out
	exact $@ $^
	trace $@ $^

p301k_subpatch-libpd p301k_subpatch-pdlang: golden/libpd/p301k_subpatch.out
	exact $@ $^
	trace $@ $^

# p301l: the host's windows (as p301h's, p301l_host_print.events) into the box and into a [print win] beside it.
p301l_host_print-libpd p301l_host_print-pdlang: golden/libpd/p301l_host_print.out
	exact $@ $^
	trace $@ $^
