# Pd's vanilla control objects (value, switch~, the array subcommands, tables written at run time, set re-targets,
# route with symbol arguments) in libpd and pdlang mode vs libpd. Same row form as signal.mk. Every patch has its own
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
