# Pd's vanilla control objects (value, switch~, the array subcommands, tables written at run time, set re-targets,
# route with symbol arguments, run-time symbol values, text, makefilename and run-time send names, the GUI aliases,
# table and text names chosen at run time) in libpd and pdlang mode vs libpd. Same row form as signal.mk. Every patch has its own
# dac~ and is driven from loadbang, metro and host [r] chains; each row checks the audio and the print trace. A patch
# with a patches/<patch>.events file gets those host events (Channel-A, Channel-B, pin, pinb into its plain receives,
# tests/events.h); a patch with a patches/<patch>.receive-all marker is built with --host-receive-all without events
# (tests/README.md).

# p154: `value` / `v`: one name across sub-patches and abstractions (p154e_vcell.pd, p154i_cell.pd), `$0-` names per
# instance, a bang before any set (0), a float from `[s]` and a `;` part in Pd's bind order, lists.
p154a_load-libpd p154a_load-pdlang: golden/libpd/p154a_load.out
	exact $@ $^
	trace $@ $^

p154b_metro-libpd p154b_metro-pdlang: golden/libpd/p154b_metro.out
	exact $@ $^
	trace $@ $^

p154c_hostidle-libpd p154c_hostidle-pdlang: golden/libpd/p154c_hostidle.out
	exact $@ $^
	trace $@ $^

p154d_subs-libpd p154d_subs-pdlang: golden/libpd/p154d_subs.out
	exact $@ $^
	trace $@ $^

p154e_abs-libpd p154e_abs-pdlang: golden/libpd/p154e_abs.out
	exact $@ $^
	trace $@ $^

p154f_zero-libpd p154f_zero-pdlang: golden/libpd/p154f_zero.out
	exact $@ $^
	trace $@ $^

p154g_send-libpd p154g_send-pdlang: golden/libpd/p154g_send.out
	exact $@ $^
	trace $@ $^

p154h_semi-libpd p154h_semi-pdlang: golden/libpd/p154h_semi.out
	exact $@ $^
	trace $@ $^

p154i_absglobal-libpd p154i_absglobal-pdlang: golden/libpd/p154i_absglobal.out
	exact $@ $^
	trace $@ $^

p154j_lists-libpd p154j_lists-pdlang: golden/libpd/p154j_lists.out
	exact $@ $^
	trace $@ $^

# p154g_send's patch with host floats into the name its `[r]`s, `[s]` and `value`s share: the receives that have an
# in-patch sender are host receivers too, and a host float sets the value (Pd's vcommon float method).
p154k_hostsent-libpd p154k_hostsent-pdlang: golden/libpd/p154k_hostsent.out
	exact $@ $^
	trace $@ $^

# p155: `switch~` without reblocking: off at load, on / off, a sub-patch control `inlet`, a bang while off, two
# instances of one abstraction (p155gabs.pd) switched differently, two outlet~s, the root.
p155a_off-libpd p155a_off-pdlang: golden/libpd/p155a_off.out
	exact $@ $^
	trace $@ $^

p155b_lbon-libpd p155b_lbon-pdlang: golden/libpd/p155b_lbon.out
	exact $@ $^
	trace $@ $^

p155c_metro-libpd p155c_metro-pdlang: golden/libpd/p155c_metro.out
	exact $@ $^
	trace $@ $^

p155d_host-libpd p155d_host-pdlang: golden/libpd/p155d_host.out
	exact $@ $^
	trace $@ $^

p155e_inlet-libpd p155e_inlet-pdlang: golden/libpd/p155e_inlet.out
	exact $@ $^
	trace $@ $^

p155f_bang-libpd p155f_bang-pdlang: golden/libpd/p155f_bang.out
	exact $@ $^
	trace $@ $^

p155g_abs-libpd p155g_abs-pdlang: golden/libpd/p155g_abs.out
	exact $@ $^
	trace $@ $^

p155h_root-libpd p155h_root-pdlang: golden/libpd/p155h_root.out
	exact $@ $^
	trace $@ $^

p155i_twoout-libpd p155i_twoout-pdlang: golden/libpd/p155i_twoout.out
	exact $@ $^
	trace $@ $^

# p157: the reading `array` subcommands (`define`, `size`, `sum`, `get`, `max`, `min`) over an `#X array` with saved
# contents, a `table` and an `array define`; onset / count in and out of range; a 64-point table's vectorised double
# sum.
p157a_load-libpd p157a_load-pdlang: golden/libpd/p157a_load.out
	exact $@ $^
	trace $@ $^

p157b_metro-libpd p157b_metro-pdlang: golden/libpd/p157b_metro.out
	exact $@ $^
	trace $@ $^

p157c_host-libpd p157c_host-pdlang: golden/libpd/p157c_host.out
	exact $@ $^
	trace $@ $^

p157d_get-libpd p157d_get-pdlang: golden/libpd/p157d_get.out
	exact $@ $^
	trace $@ $^

p157e_tables-libpd p157e_tables-pdlang: golden/libpd/p157e_tables.out
	exact $@ $^
	trace $@ $^

p157f_range-libpd p157f_range-pdlang: golden/libpd/p157f_range.out
	exact $@ $^
	trace $@ $^

p157g_long-libpd p157g_long-pdlang: golden/libpd/p157g_long.out
	exact $@ $^
	trace $@ $^

p157h_sub-libpd p157h_sub-pdlang: golden/libpd/p157h_sub.out
	exact $@ $^
	trace $@ $^

p157i_order-libpd p157i_order-pdlang: golden/libpd/p157i_order.out
	exact $@ $^
	trace $@ $^

# p158: tables written at run time (control `tabwrite`, `array set` with an onset and a list cut at the end) read by
# `tabread` and `array size`; Pd's index clamps (negative, past the end, a fraction, +-1e10); `#A` contents; a
# `table` without a size.
p158a_metro-libpd p158a_metro-pdlang: golden/libpd/p158a_metro.out
	exact $@ $^
	trace $@ $^

p158b_host-libpd p158b_host-pdlang: golden/libpd/p158b_host.out
	exact $@ $^
	trace $@ $^

p158c_clamp-libpd p158c_clamp-pdlang: golden/libpd/p158c_clamp.out
	exact $@ $^
	trace $@ $^

p158d_arrset-libpd p158d_arrset-pdlang: golden/libpd/p158d_arrset.out
	exact $@ $^
	trace $@ $^

p158e_init-libpd p158e_init-pdlang: golden/libpd/p158e_init.out
	exact $@ $^
	trace $@ $^

p158f_sub-libpd p158f_sub-pdlang: golden/libpd/p158f_sub.out
	exact $@ $^
	trace $@ $^

p158g_size-libpd p158g_size-pdlang: golden/libpd/p158g_size.out
	exact $@ $^
	trace $@ $^

p158h_ro-libpd p158h_ro-pdlang: golden/libpd/p158h_ro.out
	exact $@ $^
	trace $@ $^

p158i_rohost-libpd p158i_rohost-pdlang: golden/libpd/p158i_rohost.out
	exact $@ $^
	trace $@ $^

# p159: `array sum` / `get` / `max` / `min` over a run-time-written table: run-time onsets (negative, past the end) and
# counts, a range cut at the end, max / min ties (the first index), libpd's vector sum order, a 1024-point table.
p159a_sum-libpd p159a_sum-pdlang: golden/libpd/p159a_sum.out
	exact $@ $^
	trace $@ $^

p159b_onset-libpd p159b_onset-pdlang: golden/libpd/p159b_onset.out
	exact $@ $^
	trace $@ $^

p159c_count-libpd p159c_count-pdlang: golden/libpd/p159c_count.out
	exact $@ $^
	trace $@ $^

p159d_get-libpd p159d_get-pdlang: golden/libpd/p159d_get.out
	exact $@ $^
	trace $@ $^

p159e_tie-libpd p159e_tie-pdlang: golden/libpd/p159e_tie.out
	exact $@ $^
	trace $@ $^

p159f_arrset-libpd p159f_arrset-pdlang: golden/libpd/p159f_arrset.out
	exact $@ $^
	trace $@ $^

p159g_long-libpd p159g_long-pdlang: golden/libpd/p159g_long.out
	exact $@ $^
	trace $@ $^

p159h_order-libpd p159h_order-pdlang: golden/libpd/p159h_order.out
	exact $@ $^
	trace $@ $^

p159i_host-libpd p159i_host-pdlang: golden/libpd/p159i_host.out
	exact $@ $^
	trace $@ $^

# p160: `tabread~` / `tabread4~` (no onset and a signal onset) over a run-time-written table.
p160a_metro-libpd p160a_metro-pdlang: golden/libpd/p160a_metro.out
	exact $@ $^
	trace $@ $^

p160b_tr4-libpd p160b_tr4-pdlang: golden/libpd/p160b_tr4.out
	exact $@ $^
	trace $@ $^

p160c_tr4on-libpd p160c_tr4on-pdlang: golden/libpd/p160c_tr4on.out
	exact $@ $^
	trace $@ $^

p160d_arrset-libpd p160d_arrset-pdlang: golden/libpd/p160d_arrset.out
	exact $@ $^
	trace $@ $^

p160e_init-libpd p160e_init-pdlang: golden/libpd/p160e_init.out
	exact $@ $^
	trace $@ $^

p160f_clamp-libpd p160f_clamp-pdlang: golden/libpd/p160f_clamp.out
	exact $@ $^
	trace $@ $^

p160g_big-libpd p160g_big-pdlang: golden/libpd/p160g_big.out
	exact $@ $^
	trace $@ $^

p160h_ctlread-libpd p160h_ctlread-pdlang: golden/libpd/p160h_ctlread.out
	exact $@ $^
	trace $@ $^

p160i_define-libpd p160i_define-pdlang: golden/libpd/p160i_define.out
	exact $@ $^
	trace $@ $^

p160j_host-libpd p160j_host-pdlang: golden/libpd/p160j_host.out
	exact $@ $^
	trace $@ $^

# p161: `tabosc4~` (float and signal frequency, phase messages) and `tabplay~` (bang, a float start, a (start, length)
# list, its done outlet re-starting it) over a run-time-written table; a write in the same tick as a start.
p161a_float-libpd p161a_float-pdlang: golden/libpd/p161a_float.out
	exact $@ $^
	trace $@ $^

p161b_sigfreq-libpd p161b_sigfreq-pdlang: golden/libpd/p161b_sigfreq.out
	exact $@ $^
	trace $@ $^

p161c_phase-libpd p161c_phase-pdlang: golden/libpd/p161c_phase.out
	exact $@ $^
	trace $@ $^

p161d_arrset-libpd p161d_arrset-pdlang: golden/libpd/p161d_arrset.out
	exact $@ $^
	trace $@ $^

p161e_playdone-libpd p161e_playdone-pdlang: golden/libpd/p161e_playdone.out
	exact $@ $^
	trace $@ $^

p161f_start-libpd p161f_start-pdlang: golden/libpd/p161f_start.out
	exact $@ $^
	trace $@ $^

p161g_list-libpd p161g_list-pdlang: golden/libpd/p161g_list.out
	exact $@ $^
	trace $@ $^

p161h_arrA-libpd p161h_arrA-pdlang: golden/libpd/p161h_arrA.out
	exact $@ $^
	trace $@ $^

p161i_sametick-libpd p161i_sametick-pdlang: golden/libpd/p161i_sametick.out
	exact $@ $^
	trace $@ $^

p161j_host-libpd p161j_host-pdlang: golden/libpd/p161j_host.out
	exact $@ $^
	trace $@ $^

# p162: the control `tabread4` over read-only and run-time-written tables: indices below 1, at 1, inside, at and past
# n - 2, negative, +-1e10, +-inf; tables under 4 points; two readers.
p162a_rok-libpd p162a_rok-pdlang: golden/libpd/p162a_rok.out
	exact $@ $^
	trace $@ $^

p162b_rometro-libpd p162b_rometro-pdlang: golden/libpd/p162b_rometro.out
	exact $@ $^
	trace $@ $^

p162c_mtmetro-libpd p162c_mtmetro-pdlang: golden/libpd/p162c_mtmetro.out
	exact $@ $^
	trace $@ $^

p162d_mtclamp-libpd p162d_mtclamp-pdlang: golden/libpd/p162d_mtclamp.out
	exact $@ $^
	trace $@ $^

p162e_small-libpd p162e_small-pdlang: golden/libpd/p162e_small.out
	exact $@ $^
	trace $@ $^

p162f_host-libpd p162f_host-pdlang: golden/libpd/p162f_host.out
	exact $@ $^
	trace $@ $^

p162g_two-libpd p162g_two-pdlang: golden/libpd/p162g_two.out
	exact $@ $^
	trace $@ $^

p162h_arrset-libpd p162h_arrset-pdlang: golden/libpd/p162h_arrset.out
	exact $@ $^
	trace $@ $^

p162i_table-libpd p162i_table-pdlang: golden/libpd/p162i_table.out
	exact $@ $^
	trace $@ $^

p162j_roneg-libpd p162j_roneg-pdlang: golden/libpd/p162j_roneg.out
	exact $@ $^
	trace $@ $^

p162k_set-libpd p162k_set-pdlang: golden/libpd/p162k_set.out
	exact $@ $^
	trace $@ $^

# p163: `array quantile` and `array random` (a `seed` message, beside a `random`) over read-only and run-time-written
# tables.
p163a_qro-libpd p163a_qro-pdlang: golden/libpd/p163a_qro.out
	exact $@ $^
	trace $@ $^

p163b_qedges-libpd p163b_qedges-pdlang: golden/libpd/p163b_qedges.out
	exact $@ $^
	trace $@ $^

p163c_qzero-libpd p163c_qzero-pdlang: golden/libpd/p163c_qzero.out
	exact $@ $^
	trace $@ $^

p163d_qonset-libpd p163d_qonset-pdlang: golden/libpd/p163d_qonset.out
	exact $@ $^
	trace $@ $^

p163e_qwrite-libpd p163e_qwrite-pdlang: golden/libpd/p163e_qwrite.out
	exact $@ $^
	trace $@ $^

p163f_rseed-libpd p163f_rseed-pdlang: golden/libpd/p163f_rseed.out
	exact $@ $^
	trace $@ $^

p163g_rtwo-libpd p163g_rtwo-pdlang: golden/libpd/p163g_rtwo.out
	exact $@ $^
	trace $@ $^

p163h_rfloat-libpd p163h_rfloat-pdlang: golden/libpd/p163h_rfloat.out
	exact $@ $^
	trace $@ $^

p163i_host-libpd p163i_host-pdlang: golden/libpd/p163i_host.out
	exact $@ $^
	trace $@ $^

# p166: a constant float into `array size` resizing its table (grow, shrink then grow, a size below 1, fractions);
# the control readers and writers past the old end.
p166a_grow-libpd p166a_grow-pdlang: golden/libpd/p166a_grow.out
	exact $@ $^
	trace $@ $^

p166b_shrink-libpd p166b_shrink-pdlang: golden/libpd/p166b_shrink.out
	exact $@ $^
	trace $@ $^

p166c_small-libpd p166c_small-pdlang: golden/libpd/p166c_small.out
	exact $@ $^
	trace $@ $^

p166d_read-libpd p166d_read-pdlang: golden/libpd/p166d_read.out
	exact $@ $^
	trace $@ $^

p166e_table-libpd p166e_table-pdlang: golden/libpd/p166e_table.out
	exact $@ $^
	trace $@ $^

p166f_define-libpd p166f_define-pdlang: golden/libpd/p166f_define.out
	exact $@ $^
	trace $@ $^

p166g_metro-libpd p166g_metro-pdlang: golden/libpd/p166g_metro.out
	exact $@ $^
	trace $@ $^

p166h_host-libpd p166h_host-pdlang: golden/libpd/p166h_host.out
	exact $@ $^
	trace $@ $^

p166i_loadsize-libpd p166i_loadsize-pdlang: golden/libpd/p166i_loadsize.out
	exact $@ $^
	trace $@ $^

# p167: a constant `set NAME` re-targeting a control `tabread` / `tabread4` / `tabwrite` between tables of different
# lengths and back.
p167a_read-libpd p167a_read-pdlang: golden/libpd/p167a_read.out
	exact $@ $^
	trace $@ $^

p167b_read4-libpd p167b_read4-pdlang: golden/libpd/p167b_read4.out
	exact $@ $^
	trace $@ $^

p167c_write-libpd p167c_write-pdlang: golden/libpd/p167c_write.out
	exact $@ $^
	trace $@ $^

p167d_three-libpd p167d_three-pdlang: golden/libpd/p167d_three.out
	exact $@ $^
	trace $@ $^

p167e_host-libpd p167e_host-pdlang: golden/libpd/p167e_host.out
	exact $@ $^
	trace $@ $^

p167f_metro-libpd p167f_metro-pdlang: golden/libpd/p167f_metro.out
	exact $@ $^
	trace $@ $^

p167g_metrow-libpd p167g_metrow-pdlang: golden/libpd/p167g_metrow.out
	exact $@ $^
	trace $@ $^

p167h_two-libpd p167h_two-pdlang: golden/libpd/p167h_two.out
	exact $@ $^
	trace $@ $^

p167i_writeback-libpd p167i_writeback-pdlang: golden/libpd/p167i_writeback.out
	exact $@ $^
	trace $@ $^

# p169: a constant `set NAME` re-targeting a signal `tabread~` / `tabread4~` between tables of different lengths and
# back.
p169a_load-libpd p169a_load-pdlang: golden/libpd/p169a_load.out
	exact $@ $^
	trace $@ $^

p169b_metro-libpd p169b_metro-pdlang: golden/libpd/p169b_metro.out
	exact $@ $^
	trace $@ $^

p169c_host-libpd p169c_host-pdlang: golden/libpd/p169c_host.out
	exact $@ $^
	trace $@ $^

p169d_r4load-libpd p169d_r4load-pdlang: golden/libpd/p169d_r4load.out
	exact $@ $^
	trace $@ $^

p169e_r4metro-libpd p169e_r4metro-pdlang: golden/libpd/p169e_r4metro.out
	exact $@ $^
	trace $@ $^

p169f_r4host-libpd p169f_r4host-pdlang: golden/libpd/p169f_r4host.out
	exact $@ $^
	trace $@ $^

p169g_write-libpd p169g_write-pdlang: golden/libpd/p169g_write.out
	exact $@ $^
	trace $@ $^

p169h_three-libpd p169h_three-pdlang: golden/libpd/p169h_three.out
	exact $@ $^
	trace $@ $^

p169i_two-libpd p169i_two-pdlang: golden/libpd/p169i_two.out
	exact $@ $^
	trace $@ $^

p169j_own-libpd p169j_own-pdlang: golden/libpd/p169j_own.out
	exact $@ $^
	trace $@ $^

p169l_onebox-libpd p169l_onebox-pdlang: golden/libpd/p169l_onebox.out
	exact $@ $^
	trace $@ $^

# p170: a constant `set NAME` re-targeting a signal `tabwrite~` (the write length follows the re-targeted table), read
# back by a `tabread~` of each table.
p170a_load-libpd p170a_load-pdlang: golden/libpd/p170a_load.out
	exact $@ $^
	trace $@ $^

p170b_metro-libpd p170b_metro-pdlang: golden/libpd/p170b_metro.out
	exact $@ $^
	trace $@ $^

p170c_host-libpd p170c_host-pdlang: golden/libpd/p170c_host.out
	exact $@ $^
	trace $@ $^

p170d_r4reader-libpd p170d_r4reader-pdlang: golden/libpd/p170d_r4reader.out
	exact $@ $^
	trace $@ $^

p170e_two-libpd p170e_two-pdlang: golden/libpd/p170e_two.out
	exact $@ $^
	trace $@ $^

p170f_three-libpd p170f_three-pdlang: golden/libpd/p170f_three.out
	exact $@ $^
	trace $@ $^

p170g_onebox-libpd p170g_onebox-pdlang: golden/libpd/p170g_onebox.out
	exact $@ $^
	trace $@ $^

p170h_clamp-libpd p170h_clamp-pdlang: golden/libpd/p170h_clamp.out
	exact $@ $^
	trace $@ $^

# p190: a constant `symbol NAME` into an `array` subcommand's table-name inlet re-targeting `array size` / `sum` /
# `get` / `max` / `min` / `set` / `quantile` / `random`.
p190a_size-libpd p190a_size-pdlang: golden/libpd/p190a_size.out
	exact $@ $^
	trace $@ $^

p190b_sum-libpd p190b_sum-pdlang: golden/libpd/p190b_sum.out
	exact $@ $^
	trace $@ $^

p190c_get-libpd p190c_get-pdlang: golden/libpd/p190c_get.out
	exact $@ $^
	trace $@ $^

p190d_maxmin-libpd p190d_maxmin-pdlang: golden/libpd/p190d_maxmin.out
	exact $@ $^
	trace $@ $^

p190e_set-libpd p190e_set-pdlang: golden/libpd/p190e_set.out
	exact $@ $^
	trace $@ $^

p190f_quantile-libpd p190f_quantile-pdlang: golden/libpd/p190f_quantile.out
	exact $@ $^
	trace $@ $^

p190g_random-libpd p190g_random-pdlang: golden/libpd/p190g_random.out
	exact $@ $^
	trace $@ $^

p190h_three-libpd p190h_three-pdlang: golden/libpd/p190h_three.out
	exact $@ $^
	trace $@ $^

p190i_metro-libpd p190i_metro-pdlang: golden/libpd/p190i_metro.out
	exact $@ $^
	trace $@ $^

p190j_host-libpd p190j_host-pdlang: golden/libpd/p190j_host.out
	exact $@ $^
	trace $@ $^

p190k_written-libpd p190k_written-pdlang: golden/libpd/p190k_written.out
	exact $@ $^
	trace $@ $^

p190l_two-libpd p190l_two-pdlang: golden/libpd/p190l_two.out
	exact $@ $^
	trace $@ $^

# p191: `tabread~` / `tabread4~` / `tabosc4~` over a table `array size` grows and shrinks at run time (reads past the
# old end, lengths under 4, a `tabosc4~` running through the resize, a written table read after a resize).
p191a_trgrow-libpd p191a_trgrow-pdlang: golden/libpd/p191a_trgrow.out
	exact $@ $^
	trace $@ $^

p191b_trshrink-libpd p191b_trshrink-pdlang: golden/libpd/p191b_trshrink.out
	exact $@ $^
	trace $@ $^

p191c_tr4grow-libpd p191c_tr4grow-pdlang: golden/libpd/p191c_tr4grow.out
	exact $@ $^
	trace $@ $^

p191d_tr4short-libpd p191d_tr4short-pdlang: golden/libpd/p191d_tr4short.out
	exact $@ $^
	trace $@ $^

p191e_oscgrow-libpd p191e_oscgrow-pdlang: golden/libpd/p191e_oscgrow.out
	exact $@ $^
	trace $@ $^

p191f_oscwrite-libpd p191f_oscwrite-pdlang: golden/libpd/p191f_oscwrite.out
	exact $@ $^
	trace $@ $^

p191g_host-libpd p191g_host-pdlang: golden/libpd/p191g_host.out
	exact $@ $^
	trace $@ $^

p191h_load-libpd p191h_load-pdlang: golden/libpd/p191h_load.out
	exact $@ $^
	trace $@ $^

p191i_written-libpd p191i_written-pdlang: golden/libpd/p191i_written.out
	exact $@ $^
	trace $@ $^

p191j_define-libpd p191j_define-pdlang: golden/libpd/p191j_define.out
	exact $@ $^
	trace $@ $^

# p341: `route` with symbol arguments: `float`, `symbol`, `list` and `bang` cases by type, `route float foo`, a 1-atom
# `list 5` into `route list`, a symbol message into a selector box, the reject outlet's whole message, on the static
# schedule and on the run-time queue (metro).
p341a_static-libpd p341a_static-pdlang: golden/libpd/p341a_static.out
	exact $@ $^
	trace $@ $^

p341b_queue-libpd p341b_queue-pdlang: golden/libpd/p341b_queue.out
	exact $@ $^
	trace $@ $^

p341c_fltfoo-libpd p341c_fltfoo-pdlang: golden/libpd/p341c_fltfoo.out
	exact $@ $^
	trace $@ $^

p341d_list1-libpd p341d_list1-pdlang: golden/libpd/p341d_list1.out
	exact $@ $^
	trace $@ $^

p341e_sym-libpd p341e_sym-pdlang: golden/libpd/p341e_sym.out
	exact $@ $^
	trace $@ $^

p341f_bangflt-libpd p341f_bangflt-pdlang: golden/libpd/p341f_bangflt.out
	exact $@ $^
	trace $@ $^

p341g_qmix-libpd p341g_qmix-pdlang: golden/libpd/p341g_qmix.out
	exact $@ $^
	trace $@ $^

p341h_qlist-libpd p341h_qlist-pdlang: golden/libpd/p341h_qlist.out
	exact $@ $^
	trace $@ $^

# p193: run-time symbol values (docs/DESIGN-symbols.md S1 part 1): `symbol X` message boxes chosen by a metro counter's
# `sel`, a `spigot` or a second metro, stored in `[symbol]` cells (left and right inlet, Pd's float / anything / list
# methods, the empty symbol), banged later, compared by `sel`, passed between cells and through `send`, printed.
p193a_cell-libpd p193a_cell-pdlang: golden/libpd/p193a_cell.out
	exact $@ $^
	trace $@ $^

p193b_bang-libpd p193b_bang-pdlang: golden/libpd/p193b_bang.out
	exact $@ $^
	trace $@ $^

p193c_sel-libpd p193c_sel-pdlang: golden/libpd/p193c_sel.out
	exact $@ $^
	trace $@ $^

p193d_spigot-libpd p193d_spigot-pdlang: golden/libpd/p193d_spigot.out
	exact $@ $^
	trace $@ $^

p193e_empty-libpd p193e_empty-pdlang: golden/libpd/p193e_empty.out
	exact $@ $^
	trace $@ $^

p193f_any-libpd p193f_any-pdlang: golden/libpd/p193f_any.out
	exact $@ $^
	trace $@ $^

p193g_chain-libpd p193g_chain-pdlang: golden/libpd/p193g_chain.out
	exact $@ $^
	trace $@ $^

p193h_sel1-libpd p193h_sel1-pdlang: golden/libpd/p193h_sel1.out
	exact $@ $^
	trace $@ $^

p193i_twometro-libpd p193i_twometro-pdlang: golden/libpd/p193i_twometro.out
	exact $@ $^
	trace $@ $^

p193j_rotate-libpd p193j_rotate-pdlang: golden/libpd/p193j_rotate.out
	exact $@ $^
	trace $@ $^

p193k_rejchain-libpd p193k_rejchain-pdlang: golden/libpd/p193k_rejchain.out
	exact $@ $^
	trace $@ $^

# p194: run-time symbol values (docs/DESIGN-symbols.md S1 part 2): `t s` / `t a` of an id, a bang, a float and a list;
# `pack` symbol slots; `$k` relays of a symbol message and of a list holding an id; a run-time selector into `route`,
# `[symbol]`, `t b a` and print; `route` on a symbol message; a one-argument `sel`'s right inlet set at run time.
p194a_tsym-libpd p194a_tsym-pdlang: golden/libpd/p194a_tsym.out
	exact $@ $^
	trace $@ $^

p194b_tchain-libpd p194b_tchain-pdlang: golden/libpd/p194b_tchain.out
	exact $@ $^
	trace $@ $^

p194c_packs-libpd p194c_packs-pdlang: golden/libpd/p194c_packs.out
	exact $@ $^
	trace $@ $^

p194d_dollar-libpd p194d_dollar-pdlang: golden/libpd/p194d_dollar.out
	exact $@ $^
	trace $@ $^

p194e_route-libpd p194e_route-pdlang: golden/libpd/p194e_route.out
	exact $@ $^
	trace $@ $^

p194f_routesym-libpd p194f_routesym-pdlang: golden/libpd/p194f_routesym.out
	exact $@ $^
	trace $@ $^

p194g_sel1-libpd p194g_sel1-pdlang: golden/libpd/p194g_sel1.out
	exact $@ $^
	trace $@ $^

p194h_anysel-libpd p194h_anysel-pdlang: golden/libpd/p194h_anysel.out
	exact $@ $^
	trace $@ $^

p194i_constdollar-libpd p194i_constdollar-pdlang: golden/libpd/p194i_constdollar.out
	exact $@ $^
	trace $@ $^

p194j_listmix-libpd p194j_listmix-pdlang: golden/libpd/p194j_listmix.out
	exact $@ $^
	trace $@ $^

p194k_sel1f-libpd p194k_sel1f-pdlang: golden/libpd/p194k_sel1f.out
	exact $@ $^
	trace $@ $^

# p195: read-only `text` (docs/DESIGN-symbols.md S2 part 1): `text define -k` contents of several line shapes read by
# `text get` at run-time and constant line numbers (whole lines, out of range lines, fields), `text size`, `text d`,
# `click` / `close`, the pointer into `print`, a note-name table and the lines' symbols relayed through `$k`, `t a`, `route`.
p195a_get-libpd p195a_get-pdlang: golden/libpd/p195a_get.out
	exact $@ $^
	trace $@ $^

p195b_shapes-libpd p195b_shapes-pdlang: golden/libpd/p195b_shapes.out
	exact $@ $^
	trace $@ $^

p195c_fields-libpd p195c_fields-pdlang: golden/libpd/p195c_fields.out
	exact $@ $^
	trace $@ $^

p195d_fieldin-libpd p195d_fieldin-pdlang: golden/libpd/p195d_fieldin.out
	exact $@ $^
	trace $@ $^

p195e_size-libpd p195e_size-pdlang: golden/libpd/p195e_size.out
	exact $@ $^
	trace $@ $^

p195f_const-libpd p195f_const-pdlang: golden/libpd/p195f_const.out
	exact $@ $^
	trace $@ $^

p195g_notes-libpd p195g_notes-pdlang: golden/libpd/p195g_notes.out
	exact $@ $^
	trace $@ $^

p195h_click-libpd p195h_click-pdlang: golden/libpd/p195h_click.out
	exact $@ $^
	trace $@ $^

p195i_relay-libpd p195i_relay-pdlang: golden/libpd/p195i_relay.out
	exact $@ $^
	trace $@ $^

# p196: read-only `text`'s whole-text clients (docs/DESIGN-symbols.md S2 part 2): `text tolist`, `text search` at
# constant and run-time keys (every match form, two keys, `range`), `text sequence` without `-g`, with `-g` (receivers
# in bus order, waits) and `-w sym` / `-w n`; a note-name lookup by `text search` + `text get`.
p196a_tolist-libpd p196a_tolist-pdlang: golden/libpd/p196a_tolist.out
	exact $@ $^
	trace $@ $^

p196b_search-libpd p196b_search-pdlang: golden/libpd/p196b_search.out
	exact $@ $^
	trace $@ $^

p196c_ops-libpd p196c_ops-pdlang: golden/libpd/p196c_ops.out
	exact $@ $^
	trace $@ $^

p196d_range-libpd p196d_range-pdlang: golden/libpd/p196d_range.out
	exact $@ $^
	trace $@ $^

p196e_seq-libpd p196e_seq-pdlang: golden/libpd/p196e_seq.out
	exact $@ $^
	trace $@ $^

p196f_seqg-libpd p196f_seqg-pdlang: golden/libpd/p196f_seqg.out
	exact $@ $^
	trace $@ $^

p196g_seqw-libpd p196g_seqw-pdlang: golden/libpd/p196g_seqw.out
	exact $@ $^
	trace $@ $^

p196h_notes-libpd p196h_notes-pdlang: golden/libpd/p196h_notes.out
	exact $@ $^
	trace $@ $^

p196i_seqline-libpd p196i_seqline-pdlang: golden/libpd/p196i_seqline.out
	exact $@ $^
	trace $@ $^

# p197: `makefilename` over finite input sets (docs/DESIGN-symbols.md S5 part 1): clock digits, colour bytes, constant
# floats, symbols and bangs into every conversion kind and a plain format, a made symbol taking a constant's `sel` case,
# a `%s` chain over ids, negative and fractional inputs, empty strings, a run-time id into number conversions.
p197a_clock-libpd p197a_clock-pdlang: golden/libpd/p197a_clock.out
	exact $@ $^
	trace $@ $^

p197b_const-libpd p197b_const-pdlang: golden/libpd/p197b_const.out
	exact $@ $^
	trace $@ $^

p197c_sel-libpd p197c_sel-pdlang: golden/libpd/p197c_sel.out
	exact $@ $^
	trace $@ $^

p197d_chain-libpd p197d_chain-pdlang: golden/libpd/p197d_chain.out
	exact $@ $^
	trace $@ $^

p197e_hex-libpd p197e_hex-pdlang: golden/libpd/p197e_hex.out
	exact $@ $^
	trace $@ $^

p197f_symcell-libpd p197f_symcell-pdlang: golden/libpd/p197f_symcell.out
	exact $@ $^
	trace $@ $^

p197g_neg-libpd p197g_neg-pdlang: golden/libpd/p197g_neg.out
	exact $@ $^
	trace $@ $^

p197h_empty-libpd p197h_empty-pdlang: golden/libpd/p197h_empty.out
	exact $@ $^
	trace $@ $^

p197i_ms-libpd p197i_ms-pdlang: golden/libpd/p197i_ms.out
	exact $@ $^
	trace $@ $^

p197j_id-libpd p197j_id-pdlang: golden/libpd/p197j_id.out
	exact $@ $^
	trace $@ $^

# p198: the send-name switches and `makefilename`'s `set` (docs/DESIGN-symbols.md S5 part 2a): a nameless `[s]`'s right
# inlet over a `makefilename` domain, constant symbols and a stored `[symbol]`, a `;` target `$1` / `$2`, a nameless
# `[v]`'s name inlet, ELSE's `%s-$1` send name in an abstraction (p198f_voice.pd), `set` among constant formats.
p198a_sndf-libpd p198a_sndf-pdlang: golden/libpd/p198a_sndf.out
	exact $@ $^
	trace $@ $^

p198b_const-libpd p198b_const-pdlang: golden/libpd/p198b_const.out
	exact $@ $^
	trace $@ $^

p198c_semi-libpd p198c_semi-pdlang: golden/libpd/p198c_semi.out
	exact $@ $^
	trace $@ $^

p198d_vname-libpd p198d_vname-pdlang: golden/libpd/p198d_vname.out
	exact $@ $^
	trace $@ $^

p198e_set-libpd p198e_set-pdlang: golden/libpd/p198e_set.out
	exact $@ $^
	trace $@ $^

p198f_else-libpd p198f_else-pdlang: golden/libpd/p198f_else.out
	exact $@ $^
	trace $@ $^

p198g_store-libpd p198g_store-pdlang: golden/libpd/p198g_store.out
	exact $@ $^
	trace $@ $^

p198h_semi2-libpd p198h_semi2-pdlang: golden/libpd/p198h_semi2.out
	exact $@ $^
	trace $@ $^

p198i_mkset_s-libpd p198i_mkset_s-pdlang: golden/libpd/p198i_mkset_s.out
	exact $@ $^
	trace $@ $^

# p199: written `text` (docs/DESIGN-symbols.md S3): ELSE stack.pd's push / pop, a deque of mixed shapes, `text set`
# (whole line, field writes, past the end, a run-time line), `text delete`, `text define`'s `clear`, a ring and a copy
# through `text get` -> writer chains, field reads, run-time symbols written and read back into `sel`.
p199a_stack-libpd p199a_stack-pdlang: golden/libpd/p199a_stack.out
	exact $@ $^
	trace $@ $^

p199b_deque-libpd p199b_deque-pdlang: golden/libpd/p199b_deque.out
	exact $@ $^
	trace $@ $^

p199c_set-libpd p199c_set-pdlang: golden/libpd/p199c_set.out
	exact $@ $^
	trace $@ $^

p199d_delete-libpd p199d_delete-pdlang: golden/libpd/p199d_delete.out
	exact $@ $^
	trace $@ $^

p199e_closure-libpd p199e_closure-pdlang: golden/libpd/p199e_closure.out
	exact $@ $^
	trace $@ $^

p199f_fields-libpd p199f_fields-pdlang: golden/libpd/p199f_fields.out
	exact $@ $^
	trace $@ $^

p199g_ids-libpd p199g_ids-pdlang: golden/libpd/p199g_ids.out
	exact $@ $^
	trace $@ $^

p199h_mid-libpd p199h_mid-pdlang: golden/libpd/p199h_mid.out
	exact $@ $^
	trace $@ $^

# p200: written `text` from message boxes and its readers (docs/DESIGN-symbols.md S4): `text define`'s `set` / `addline`
# of lines ending in the symbol atom `;` / `,`, `$1` beside one, an ELSE-style queue and a `pack` store, a printed
# message holding one; `text search` over a written text; `text get` with its field number and count from its inlets.
p200a_set-libpd p200a_set-pdlang: golden/libpd/p200a_set.out
	exact $@ $^
	trace $@ $^

p200b_addline-libpd p200b_addline-pdlang: golden/libpd/p200b_addline.out
	exact $@ $^
	trace $@ $^

p200c_print-libpd p200c_print-pdlang: golden/libpd/p200c_print.out
	exact $@ $^
	trace $@ $^

p200d_queue-libpd p200d_queue-pdlang: golden/libpd/p200d_queue.out
	exact $@ $^
	trace $@ $^

p200e_store-libpd p200e_store-pdlang: golden/libpd/p200e_store.out
	exact $@ $^
	trace $@ $^

p200f_mixed-libpd p200f_mixed-pdlang: golden/libpd/p200f_mixed.out
	exact $@ $^
	trace $@ $^

p200g_search-libpd p200g_search-pdlang: golden/libpd/p200g_search.out
	exact $@ $^
	trace $@ $^

p200h_srange-libpd p200h_srange-pdlang: golden/libpd/p200h_srange.out
	exact $@ $^
	trace $@ $^

p200i_fields-libpd p200i_fields-pdlang: golden/libpd/p200i_fields.out
	exact $@ $^
	trace $@ $^

# p202: vanilla Pd's GUI and control aliases (`toggle` `hslider` `vslider` `my_numbox` `my_canvas` `rdb` `radiobut`
# `radiobutton` `fswap`, a `page` sub-canvas), bare and with saved records, and bare `tgl` `hsl` `vsl` `nbx` `hradio`
# `vradio` boxes, from message boxes and host floats and bangs (patches/<patch>.events into `pin`), values past a
# slider's range or a radio's last cell.
p202a_toggle-libpd p202a_toggle-pdlang: golden/libpd/p202a_toggle.out
	exact $@ $^
	trace $@ $^

p202b_hslider-libpd p202b_hslider-pdlang: golden/libpd/p202b_hslider.out
	exact $@ $^
	trace $@ $^

p202c_vslider-libpd p202c_vslider-pdlang: golden/libpd/p202c_vslider.out
	exact $@ $^
	trace $@ $^

p202d_mynumbox-libpd p202d_mynumbox-pdlang: golden/libpd/p202d_mynumbox.out
	exact $@ $^
	trace $@ $^

p202e_rdb-libpd p202e_rdb-pdlang: golden/libpd/p202e_rdb.out
	exact $@ $^
	trace $@ $^

p202f_radiobut-libpd p202f_radiobut-pdlang: golden/libpd/p202f_radiobut.out
	exact $@ $^
	trace $@ $^

p202g_fswap-libpd p202g_fswap-pdlang: golden/libpd/p202g_fswap.out
	exact $@ $^
	trace $@ $^

p202h_page-libpd p202h_page-pdlang: golden/libpd/p202h_page.out
	exact $@ $^
	trace $@ $^

p202i_mycanvas-libpd p202i_mycanvas-pdlang: golden/libpd/p202i_mycanvas.out
	exact $@ $^
	trace $@ $^

p202j_baretgl-libpd p202j_baretgl-pdlang: golden/libpd/p202j_baretgl.out
	exact $@ $^
	trace $@ $^

p202k_baresliders-libpd p202k_baresliders-pdlang: golden/libpd/p202k_baresliders.out
	exact $@ $^
	trace $@ $^

p202l_barenbx-libpd p202l_barenbx-pdlang: golden/libpd/p202l_barenbx.out
	exact $@ $^
	trace $@ $^

p202m_bareradio-libpd p202m_bareradio-pdlang: golden/libpd/p202m_bareradio.out
	exact $@ $^
	trace $@ $^

# p204: a run-time `set $k` into the control `tabread`, `tabread4` and `tabwrite` (docs/DESIGN-symbols.md S5 part 2b):
# `makefilename` ids over a counter, relays, a list write, a `[symbol]` box, a fan-out; an id no declared table binds
# (Pd's `error: NAME: no such array` on each float).
p204a_read-libpd p204a_read-pdlang: golden/libpd/p204a_read.out
	exact $@ $^
	trace $@ $^

p204b_read4-libpd p204b_read4-pdlang: golden/libpd/p204b_read4.out
	exact $@ $^
	trace $@ $^

p204c_write-libpd p204c_write-pdlang: golden/libpd/p204c_write.out
	exact $@ $^
	trace $@ $^

p204d_relay-libpd p204d_relay-pdlang: golden/libpd/p204d_relay.out
	exact $@ $^
	trace $@ $^

p204e_mixed-libpd p204e_mixed-pdlang: golden/libpd/p204e_mixed.out
	exact $@ $^
	trace $@ $^

p204f_wlist-libpd p204f_wlist-pdlang: golden/libpd/p204f_wlist.out
	exact $@ $^
	trace $@ $^

p204g_symbox-libpd p204g_symbox-pdlang: golden/libpd/p204g_symbox.out
	exact $@ $^
	trace $@ $^

p204h_fan-libpd p204h_fan-pdlang: golden/libpd/p204h_fan.out
	exact $@ $^
	trace $@ $^

# p205: a run-time table name into an `array` subcommand's name inlet (docs/DESIGN-symbols.md S5 part 2b): `makefilename`
# ids over a counter (and a `[symbol]` box through `t a`) into `array size` / `sum` / `get` / `max` / `min` / `set` /
# `quantile` / `random`, one id naming no table (Pd's "array: couldn't find named array" line), a constant `symbol`.
p205a_size-libpd p205a_size-pdlang: golden/libpd/p205a_size.out
	exact $@ $^
	trace $@ $^

p205b_sum-libpd p205b_sum-pdlang: golden/libpd/p205b_sum.out
	exact $@ $^
	trace $@ $^

p205c_get-libpd p205c_get-pdlang: golden/libpd/p205c_get.out
	exact $@ $^
	trace $@ $^

p205d_maxmin-libpd p205d_maxmin-pdlang: golden/libpd/p205d_maxmin.out
	exact $@ $^
	trace $@ $^

p205e_set-libpd p205e_set-pdlang: golden/libpd/p205e_set.out
	exact $@ $^
	trace $@ $^

p205f_quantile-libpd p205f_quantile-pdlang: golden/libpd/p205f_quantile.out
	exact $@ $^
	trace $@ $^

p205g_random-libpd p205g_random-pdlang: golden/libpd/p205g_random.out
	exact $@ $^
	trace $@ $^

p205h_symbox-libpd p205h_symbox-pdlang: golden/libpd/p205h_symbox.out
	exact $@ $^
	trace $@ $^

p205i_beside-libpd p205i_beside-pdlang: golden/libpd/p205i_beside.out
	exact $@ $^
	trace $@ $^

p205j_two-libpd p205j_two-pdlang: golden/libpd/p205j_two.out
	exact $@ $^
	trace $@ $^

# p206: a run-time text name into a `text` client's name inlet (docs/DESIGN-symbols.md S5 part 2b): `makefilename` ids
# over a counter (and a `[symbol]` box through `t a`) into `text size` / `get` / `tolist` / `search` / `set` / `insert` /
# `delete`, one id naming no text (Pd's "text: couldn't find text buffer" line), a constant `symbol`, two clients of one name.
p206a_size-libpd p206a_size-pdlang: golden/libpd/p206a_size.out
	exact $@ $^
	trace $@ $^

p206b_get-libpd p206b_get-pdlang: golden/libpd/p206b_get.out
	exact $@ $^
	trace $@ $^

p206c_tolist-libpd p206c_tolist-pdlang: golden/libpd/p206c_tolist.out
	exact $@ $^
	trace $@ $^

p206d_search-libpd p206d_search-pdlang: golden/libpd/p206d_search.out
	exact $@ $^
	trace $@ $^

p206e_set-libpd p206e_set-pdlang: golden/libpd/p206e_set.out
	exact $@ $^
	trace $@ $^

p206f_insdel-libpd p206f_insdel-pdlang: golden/libpd/p206f_insdel.out
	exact $@ $^
	trace $@ $^

p206g_symbox-libpd p206g_symbox-pdlang: golden/libpd/p206g_symbox.out
	exact $@ $^
	trace $@ $^

p206h_missing-libpd p206h_missing-pdlang: golden/libpd/p206h_missing.out
	exact $@ $^
	trace $@ $^

p206i_beside-libpd p206i_beside-pdlang: golden/libpd/p206i_beside.out
	exact $@ $^
	trace $@ $^

p206j_two-libpd p206j_two-pdlang: golden/libpd/p206j_two.out
	exact $@ $^
	trace $@ $^

# p207: the fed-name ordering trap: a run-time name switch (a counter-driven `makefilename` naming a `send`, a `;` target,
# a nameless `value`, or a `text` client's name inlet) together with a `text` client or a `makefilename` in one patch:
# a constant-named `text insert` / `set` / `size` / `delete` beside the switch, a run-time text name beside a written text.
p207a_sendinsert-libpd p207a_sendinsert-pdlang: golden/libpd/p207a_sendinsert.out
	exact $@ $^
	trace $@ $^

p207b_sendset-libpd p207b_sendset-pdlang: golden/libpd/p207b_sendset.out
	exact $@ $^
	trace $@ $^

p207c_sendsize-libpd p207c_sendsize-pdlang: golden/libpd/p207c_sendsize.out
	exact $@ $^
	trace $@ $^

p207d_senddelete-libpd p207d_senddelete-pdlang: golden/libpd/p207d_senddelete.out
	exact $@ $^
	trace $@ $^

p207e_sendall-libpd p207e_sendall-pdlang: golden/libpd/p207e_sendall.out
	exact $@ $^
	trace $@ $^

p207f_semiinsert-libpd p207f_semiinsert-pdlang: golden/libpd/p207f_semiinsert.out
	exact $@ $^
	trace-trim $@ $^

p207g_valsize-libpd p207g_valsize-pdlang: golden/libpd/p207g_valsize.out
	exact $@ $^
	trace $@ $^

p207h_rtname-libpd p207h_rtname-pdlang: golden/libpd/p207h_rtname.out
	exact $@ $^
	trace $@ $^

p207i_rtget-libpd p207i_rtget-pdlang: golden/libpd/p207i_rtget.out
	exact $@ $^
	trace $@ $^

# p208: a run-time `set $k` into the signal readers `tabread~` / `tabread4~` (docs/DESIGN-symbols.md S5 part 2b): ids,
# relays, a `[symbol]` box, mixed constant and run-time names, tables of different lengths, a fan-out; an id no declared
# table binds (Pd's one `no such array` post at the `set`, then 0).
p208a_read-libpd p208a_read-pdlang: golden/libpd/p208a_read.out
	exact $@ $^
	trace $@ $^

p208b_read4-libpd p208b_read4-pdlang: golden/libpd/p208b_read4.out
	exact $@ $^
	trace $@ $^

p208c_relay-libpd p208c_relay-pdlang: golden/libpd/p208c_relay.out
	exact $@ $^
	trace $@ $^

p208d_symbox-libpd p208d_symbox-pdlang: golden/libpd/p208d_symbox.out
	exact $@ $^
	trace $@ $^

p208e_mixed-libpd p208e_mixed-pdlang: golden/libpd/p208e_mixed.out
	exact $@ $^
	trace $@ $^

p208f_symx-libpd p208f_symx-pdlang: golden/libpd/p208f_symx.out
	exact $@ $^
	trace $@ $^

p208g_difflen-libpd p208g_difflen-pdlang: golden/libpd/p208g_difflen.out
	exact $@ $^
	trace $@ $^

p208h_fan-libpd p208h_fan-pdlang: golden/libpd/p208h_fan.out
	exact $@ $^
	trace $@ $^

# p209: a run-time `set $k` into the signal writer `tabwrite~` (docs/DESIGN-symbols.md S5 part 2b): tables from
# `makefilename`, a relay, an id no declared table binds, a `[symbol]` box, read back by `tabread4~`, mixed names; every
# `set` stops the writer until its next `bang` / `start`.
p209a_direct-libpd p209a_direct-pdlang: golden/libpd/p209a_direct.out
	exact $@ $^
	trace $@ $^

p209b_relay-libpd p209b_relay-pdlang: golden/libpd/p209b_relay.out
	exact $@ $^
	trace $@ $^

p209c_unbound-libpd p209c_unbound-pdlang: golden/libpd/p209c_unbound.out
	exact $@ $^
	trace $@ $^

p209d_symbox-libpd p209d_symbox-pdlang: golden/libpd/p209d_symbox.out
	exact $@ $^
	trace $@ $^

p209e_read4-libpd p209e_read4-pdlang: golden/libpd/p209e_read4.out
	exact $@ $^
	trace $@ $^

p209f_mixed-libpd p209f_mixed-pdlang: golden/libpd/p209f_mixed.out
	exact $@ $^
	trace $@ $^

p209g_stop-libpd p209g_stop-pdlang: golden/libpd/p209g_stop.out
	exact $@ $^
	trace $@ $^

p209h_start-libpd p209h_start-pdlang: golden/libpd/p209h_start.out
	exact $@ $^
	trace $@ $^

# p210: the signal table objects' candidate list narrowed to the id range: a declared table outside the range that
# another object writes or reads (out of range for `tabwrite~`, `tabread~`, `tabread4~`), an in-range control writer,
# the range's ends read and written, an id no table binds.
p210a_outofrange-libpd p210a_outofrange-pdlang: golden/libpd/p210a_outofrange.out
	exact $@ $^
	trace $@ $^

p210b_read_oor-libpd p210b_read_oor-pdlang: golden/libpd/p210b_read_oor.out
	exact $@ $^
	trace $@ $^

p210c_read4_oor-libpd p210c_read4_oor-pdlang: golden/libpd/p210c_read4_oor.out
	exact $@ $^
	trace $@ $^

p210d_inrange_ctlw-libpd p210d_inrange_ctlw-pdlang: golden/libpd/p210d_inrange_ctlw.out
	exact $@ $^
	trace $@ $^

p210e_ends_read-libpd p210e_ends_read-pdlang: golden/libpd/p210e_ends_read.out
	exact $@ $^
	trace $@ $^

p210f_ends_write-libpd p210f_ends_write-pdlang: golden/libpd/p210f_ends_write.out
	exact $@ $^
	trace $@ $^

p210g_unbound-libpd p210g_unbound-pdlang: golden/libpd/p210g_unbound.out
	exact $@ $^
	trace $@ $^

p210h_read4_oor-libpd p210h_read4_oor-pdlang: golden/libpd/p210h_read4_oor.out
	exact $@ $^
	trace $@ $^

# p216: `text sequence` over a written text (docs/DESIGN-symbols.md S4): after `set`, `insert`, `delete`, an append, a
# global (`-g`) sequence, `-w` waits by symbol and by count, a `,` line, a start mid-line, the end of the text, waits
# across lines.
p216a_set-libpd p216a_set-pdlang: golden/libpd/p216a_set.out
	exact $@ $^
	trace $@ $^

p216b_insert-libpd p216b_insert-pdlang: golden/libpd/p216b_insert.out
	exact $@ $^
	trace $@ $^

p216c_delete-libpd p216c_delete-pdlang: golden/libpd/p216c_delete.out
	exact $@ $^
	trace $@ $^

p216d_append-libpd p216d_append-pdlang: golden/libpd/p216d_append.out
	exact $@ $^
	trace $@ $^

p216e_global-libpd p216e_global-pdlang: golden/libpd/p216e_global.out
	exact $@ $^
	trace $@ $^

p216f_waitsym-libpd p216f_waitsym-pdlang: golden/libpd/p216f_waitsym.out
	exact $@ $^
	trace $@ $^

p216g_waitn-libpd p216g_waitn-pdlang: golden/libpd/p216g_waitn.out
	exact $@ $^
	trace $@ $^

p216h_comma-libpd p216h_comma-pdlang: golden/libpd/p216h_comma.out
	exact $@ $^
	trace $@ $^

p216i_midline-libpd p216i_midline-pdlang: golden/libpd/p216i_midline.out
	exact $@ $^
	trace $@ $^

p216j_end-libpd p216j_end-pdlang: golden/libpd/p216j_end.out
	exact $@ $^
	trace $@ $^

p216k_waitlines-libpd p216k_waitlines-pdlang: golden/libpd/p216k_waitlines.out
	exact $@ $^
	trace $@ $^
