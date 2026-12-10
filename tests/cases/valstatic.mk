# Vanilla Pd's `value` / `v` (src/x_connective.c:1572-1708 at f009fd8d) on the static loadbang schedule in libpd and
# pdlang mode (docs/DESIGN-control-runtime.md section 47): a `value` chain every input of which is a loadbang-time
# constant builds on the static schedule, one float per name; a patch whose chain a run-time input reaches keeps the
# run-time queue (the p154 rows, vanobj.mk). Each row checks the audio and the trace in libpd and pdlang mode vs
# libpd.

# A loadbang float stored into a name and a bang of another box of the name into a `*~` gain, an `osc~` frequency, an
# `osc~` phase inlet and a `[$1 100(` into `line~`; a `v` and an abstraction's `$0-` name (vst_bab.pd).
vst_a_mul-libpd vst_a_mul-pdlang: golden/libpd/vst_a_mul.out
	exact $@ $^
	trace $@ $^

vst_b_vabs-libpd vst_b_vabs-pdlang: golden/libpd/vst_b_vabs.out
	exact $@ $^
	trace $@ $^

vst_c_oscfreq-libpd vst_c_oscfreq-pdlang: golden/libpd/vst_c_oscfreq.out
	exact $@ $^
	trace $@ $^

vst_e_phase-libpd vst_e_phase-pdlang: golden/libpd/vst_e_phase.out
	exact $@ $^
	trace $@ $^

vst_g_line-libpd vst_g_line-pdlang: golden/libpd/vst_g_line.out
	exact $@ $^
	trace $@ $^

# The same chain into a `lop~` cutoff and a `vcf~` q, on the static schedule too (the inlet's `sig~` or carrier,
# docs/DESIGN-control-runtime.md section 106; tests/cases/filtstatic.mk).
vst_d_lop-libpd vst_d_lop-pdlang: golden/libpd/vst_d_lop.out
	exact $@ $^
	trace $@ $^

vst_f_vcfq-libpd vst_f_vcfq-pdlang: golden/libpd/vst_f_vcfq.out
	exact $@ $^
	trace $@ $^

# A float sent to the name by `[s]` (vst_h_send) and by a `;` part (vst_i_semi, which also stores a `list 2 3`'s first
# float): the name's receives created before and after its first `value` box print in Pd's bind order around the
# `vcommon`'s store.
vst_h_send-libpd vst_h_send-pdlang: golden/libpd/vst_h_send.out
	exact $@ $^
	trace $@ $^

vst_i_semi-libpd vst_i_semi-pdlang: golden/libpd/vst_i_semi.out
	exact $@ $^
	trace $@ $^

# Two instances of an abstraction (vst_jab.pd), each with its own `$0-` name and both writing one global name, which
# the parent's loadbang reads after theirs; a control `expr` that reads and stores the name into an `osc~` frequency.
vst_j_abs0-libpd vst_j_abs0-pdlang: golden/libpd/vst_j_abs0.out
	exact $@ $^
	trace $@ $^

vst_k_expr-libpd vst_k_expr-pdlang: golden/libpd/vst_k_expr.out
	exact $@ $^
	trace $@ $^

# A `del` dispatch that stores a new float into the name and reads it into the `*~` gain: the schedule folds the value
# at the dispatch's time (`Sim::folds_at`).
vst_l_del-libpd vst_l_del-pdlang: golden/libpd/vst_l_del.out
	exact $@ $^
	trace $@ $^
