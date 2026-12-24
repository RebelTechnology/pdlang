# Pd's `loop~` (extra/loop~/loop~.c, vendored as externals/src/pd/loop~.c), a C external the compiler builds in
# (externals/descriptors/loop~.desc), and `byogain~`, a class with no built-in descriptor compiled from a descriptor
# loaded with `--ext-path`, in libpd and pdlang mode, vs libpd running the real external. One rule per patch; each row
# checks the audio (`exact`) and the print trace (`trace`). hvcc mode refuses both classes and has no row.
#
# p301: `loop~`, which libpd.a carries itself; tools/render.sh links loop~.c, built with libpd.a's flags. It has two
# signal inlets (the transposition, the window size in samples) and two signal outlets (the phase, 0 to 1, and the
# window it holds until the phase wraps). Each patch puts the phase on [dac~]'s left inlet and the window, scaled by
# `*~ 0.004`, on its right one. No patch here sends `set` or `bang`: those method calls are cases/xmeth.mk's rows.
# p301a also has the C externals library rows (its EXT_LIB argument).
#
# p365: `byogain~` (crates/pdlang-control/testdata/extpath/src/byogain~.c: a signal times a gain, its creation argument or its
# `gain` method's float), which neither pdlang nor libpd carries. Each patch has an argument EXT_PATH.<patch> naming
# the descriptor folder crates/pdlang-control/testdata/extpath/descriptors (its byogain~.desc written by `tests/tools/ext_descgen.py
# --class 'byogain~' --setup byogain_tilde_setup --src crates/pdlang-control/testdata/extpath/src/byogain~.c`), so tools/render.sh
# builds it with --ext-path, and an argument ORACLE_C.<patch> naming the class's C, which render.sh links into
# pdlang's build and the oracle into libpd's (golden/libpd-c/).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_LIB.p301a_float_window := 1
EXT_PATH.p365a_arg_gain := crates/pdlang-control/testdata/extpath/descriptors
EXT_PATH.p365b_float_main := crates/pdlang-control/testdata/extpath/descriptors
EXT_PATH.p365c_gain_method := crates/pdlang-control/testdata/extpath/descriptors
EXT_PATH.p365d_host_gain := crates/pdlang-control/testdata/extpath/descriptors
EXT_PATH.p365e_beside_loop := crates/pdlang-control/testdata/extpath/descriptors
ORACLE_C.p365a_arg_gain := byogain_tilde_setup=crates/pdlang-control/testdata/extpath/src/byogain~.c
ORACLE_C.p365b_float_main := byogain_tilde_setup=crates/pdlang-control/testdata/extpath/src/byogain~.c
ORACLE_C.p365c_gain_method := byogain_tilde_setup=crates/pdlang-control/testdata/extpath/src/byogain~.c
ORACLE_C.p365d_host_gain := byogain_tilde_setup=crates/pdlang-control/testdata/extpath/src/byogain~.c
ORACLE_C.p365e_beside_loop := byogain_tilde_setup=crates/pdlang-control/testdata/extpath/src/byogain~.c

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

# p365a-c: an osc~ times the creation argument's gain (0.5); a float (0.25) from a [loadbang] into the main inlet, the
# inlet's constant signal times 2; a `gain 0.3` from a [loadbang] (a method call on the run-time queue), the osc~
# beside it on the right channel.
p365a_arg_gain-libpd p365a_arg_gain-pdlang: golden/libpd-c/p365a_arg_gain.out
	exact $@ $^
	trace $@ $^

p365b_float_main-libpd p365b_float_main-pdlang: golden/libpd-c/p365b_float_main.out
	exact $@ $^
	trace $@ $^

p365c_gain_method-libpd p365c_gain_method-pdlang: golden/libpd-c/p365c_gain_method.out
	exact $@ $^
	trace $@ $^

# p365d: the host's gains into [r g] (p365d_host_gain.events: 0.8 at frame 0, -0.4 at 15360, 1.5 at 31232), each a
# `gain $1` call and a [print g] line. p365e: a byogain~ 0.75 on the phase of the built-in loop~ (transposition 0.5,
# window 150 from a [loadbang]), the phase itself on the right channel.
p365d_host_gain-libpd p365d_host_gain-pdlang: golden/libpd-c/p365d_host_gain.out
	exact $@ $^
	trace $@ $^

p365e_beside_loop-libpd p365e_beside_loop-pdlang: golden/libpd-c/p365e_beside_loop.out
	exact $@ $^
	trace $@ $^
