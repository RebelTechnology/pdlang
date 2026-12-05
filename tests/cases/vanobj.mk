# Pd's vanilla control objects (value, switch~, the array subcommands, tables written at run time, set re-targets,
# route with symbol arguments, run-time symbol values, text, makefilename and run-time send names, the GUI aliases,
# table and text names chosen at run time, `vu`, `bag`, `poly`, clocks with a tempo unit, `list prepend`, `until`, the
# order of lets at one x, the value, switch, acoustics, list and pack classes on the static loadbang schedule, extra
# words after a send name, boxes the pd modes drop, host-fed GUIs, boxes with no creation argument, symbol values at
# load, `set` into a message box, `pipe` / `makenote` with many pending) and signal objects (`log~`, `slop~`, `pow~`,
# `lop~` with a signal cutoff, `samplerate~`, `tabreceive~` / `tabsend~`, `bang~`, `vsnapshot~`, `print~`, `clip~`'s
# inlets, table classes in sub-patches and reblocked canvases, a delay loop in a sub-tick `block~` canvas, `bp~`, a
# float into a signal inlet, NaN and signed zeros through `max~` / `min~` / `clip~`, a phase float into `osc~` /
# `phasor~`, unconnected signal inlets, a control float into `delread~`'s delay time, a capped `pipe` pool, `$0`
# delay-line names, Pd's DSP sort order around sub-patch delay lines and table writers, messages into an `inlet~`, `set`
# into a `floatatom`, live control in a reblocked canvas: floats into its scalar inlets, `bang~`, `tabsend~` in its
# sub-canvas, an early table writer, `line~` / `tabread4~`, a `block~` set at load and `lrshift~`, and a delay loop
# through `send~` / `receive~`) in libpd and pdlang mode vs libpd. Same row form as signal.mk. Every patch has its own
# dac~ and is driven from loadbang, metro and host [r] chains; each row checks the audio and the print trace. A patch with a patches/<patch>.events file gets those host events into its plain receives
# (tests/events.h); a patch with a RECEIVE_ALL argument is built with --host-receive-all without events
# (tests/README.md).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
RECEIVE_ALL.p155e_inlet := 1
RECEIVE_ALL.p155g_abs := 1
RECEIVE_ALL.p276a_sec := 1
RECEIVE_ALL.p276b_min := 1
RECEIVE_ALL.p276c_persec := 1
RECEIVE_ALL.p276d_permin := 1
RECEIVE_ALL.p276e_msec := 1
RECEIVE_ALL.p276f_tempo0 := 1
RECEIVE_ALL.p276g_amount_le0 := 1
RECEIVE_ALL.p276h_right_inlet := 1
RECEIVE_ALL.p276i_not_exact := 1
RECEIVE_ALL.p276n_two_units := 1
RECEIVE_ALL.p279i_loadbang_q := 1
RECEIVE_ALL.p306e_queue_del_s_extra_word_osc := 1
RECEIVE_ALL.p313a_set_bang := 1
RECEIVE_ALL.p313b_set_float := 1
RECEIVE_ALL.p313c_set_empty := 1
RECEIVE_ALL.p313d_set_symbol := 1
RECEIVE_ALL.p313e_set_gain := 1
RECEIVE_ALL.p315g_nbx_set_bang := 1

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
	trace $@ $^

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

# p235: the signal `log~` (no argument, a base 2 / 10 / 0.5 / 1 / 0 / -3 / near 1 / huge / denormal, a base sent to the
# right inlet by a message at load and by a metro counter, a `sig~` or a ramp into the right inlet with bases above 1,
# equal to 1, below 1 and at most 0), over a ramp through zero and negatives, `log~` into `log~`, huge and tiny inputs,
# two `log~` on one input.
p235a_bare-libpd p235a_bare-pdlang: golden/libpd/p235a_bare.out
	exact $@ $^
	trace $@ $^

p235b_base2-libpd p235b_base2-pdlang: golden/libpd/p235b_base2.out
	exact $@ $^
	trace $@ $^

p235c_base10-libpd p235c_base10-pdlang: golden/libpd/p235c_base10.out
	exact $@ $^
	trace $@ $^

p235d_mult1-libpd p235d_mult1-pdlang: golden/libpd/p235d_mult1.out
	exact $@ $^
	trace $@ $^

p235e_half-libpd p235e_half-pdlang: golden/libpd/p235e_half.out
	exact $@ $^
	trace $@ $^

p235f_msgbare-libpd p235f_msgbare-pdlang: golden/libpd/p235f_msgbare.out
	exact $@ $^
	trace $@ $^

p235g_msgarg-libpd p235g_msgarg-pdlang: golden/libpd/p235g_msgarg.out
	exact $@ $^
	trace $@ $^

p235h_sigramp-libpd p235h_sigramp-pdlang: golden/libpd/p235h_sigramp.out
	exact $@ $^
	trace $@ $^

p235i_sigconst-libpd p235i_sigconst-pdlang: golden/libpd/p235i_sigconst.out
	exact $@ $^
	trace $@ $^

p235j_chain-libpd p235j_chain-pdlang: golden/libpd/p235j_chain.out
	exact $@ $^
	trace $@ $^

p235k_exact-libpd p235k_exact-pdlang: golden/libpd/p235k_exact.out
	exact $@ $^
	trace $@ $^

p235l_extreme-libpd p235l_extreme-pdlang: golden/libpd/p235l_extreme.out
	exact $@ $^
	trace $@ $^

p235m_two-libpd p235m_two-pdlang: golden/libpd/p235m_two.out
	exact $@ $^
	trace $@ $^

p235n_metrobase-libpd p235n_metrobase-pdlang: golden/libpd/p235n_metrobase.out
	exact $@ $^
	trace $@ $^

p235o_metroarg-libpd p235o_metroarg-pdlang: golden/libpd/p235o_metroarg.out
	exact $@ $^
	trace $@ $^

p235p_near1-libpd p235p_near1-pdlang: golden/libpd/p235p_near1.out
	exact $@ $^
	trace $@ $^

p235q_hugebase-libpd p235q_hugebase-pdlang: golden/libpd/p235q_hugebase.out
	exact $@ $^
	trace $@ $^

p235r_denbase-libpd p235r_denbase-pdlang: golden/libpd/p235r_denbase.out
	exact $@ $^
	trace $@ $^

# p236: the signal `slop~` (no argument and five zeros; a plain low-pass over a square wave, noise and a step; each of the
# five inlets set by a creation argument, by a float message every 90 ms and by a signal (`phasor~`, `line~`, `sig~`); the
# positive and the negative slew branches alone and together; a frequency whose increment passes 1 and negative
# frequencies and limits; huge and tiny inputs (the block-end flush); two `slop~` in series; a float into the left inlet;
# a float into an inlet that has a signal), and the fan-in of three `slop~` and of three `log~` outputs into one inlet
# (Pd's DSP order).
p236a_default-libpd p236a_default-pdlang: golden/libpd/p236a_default.out
	exact $@ $^
	trace $@ $^

p236b_lowpass-libpd p236b_lowpass-pdlang: golden/libpd/p236b_lowpass.out
	exact $@ $^
	trace $@ $^

p236c_noise-libpd p236c_noise-pdlang: golden/libpd/p236c_noise.out
	exact $@ $^
	trace $@ $^

p236d_step-libpd p236d_step-pdlang: golden/libpd/p236d_step.out
	exact $@ $^
	trace $@ $^

p236e1_argfreq-libpd p236e1_argfreq-pdlang: golden/libpd/p236e1_argfreq.out
	exact $@ $^
	trace $@ $^

p236e2_argneglimit-libpd p236e2_argneglimit-pdlang: golden/libpd/p236e2_argneglimit.out
	exact $@ $^
	trace $@ $^

p236e3_argnegfreq-libpd p236e3_argnegfreq-pdlang: golden/libpd/p236e3_argnegfreq.out
	exact $@ $^
	trace $@ $^

p236e4_argposlimit-libpd p236e4_argposlimit-pdlang: golden/libpd/p236e4_argposlimit.out
	exact $@ $^
	trace $@ $^

p236e5_argposfreq-libpd p236e5_argposfreq-pdlang: golden/libpd/p236e5_argposfreq.out
	exact $@ $^
	trace $@ $^

p236f1_msgfreq-libpd p236f1_msgfreq-pdlang: golden/libpd/p236f1_msgfreq.out
	exact $@ $^
	trace $@ $^

p236f2_msgneglimit-libpd p236f2_msgneglimit-pdlang: golden/libpd/p236f2_msgneglimit.out
	exact $@ $^
	trace $@ $^

p236f3_msgnegfreq-libpd p236f3_msgnegfreq-pdlang: golden/libpd/p236f3_msgnegfreq.out
	exact $@ $^
	trace $@ $^

p236f4_msgposlimit-libpd p236f4_msgposlimit-pdlang: golden/libpd/p236f4_msgposlimit.out
	exact $@ $^
	trace $@ $^

p236f5_msgposfreq-libpd p236f5_msgposfreq-pdlang: golden/libpd/p236f5_msgposfreq.out
	exact $@ $^
	trace $@ $^

p236g1_sigfreq-libpd p236g1_sigfreq-pdlang: golden/libpd/p236g1_sigfreq.out
	exact $@ $^
	trace $@ $^

p236g2_signeglimit-libpd p236g2_signeglimit-pdlang: golden/libpd/p236g2_signeglimit.out
	exact $@ $^
	trace $@ $^

p236g3_signegfreq-libpd p236g3_signegfreq-pdlang: golden/libpd/p236g3_signegfreq.out
	exact $@ $^
	trace $@ $^

p236g4_sigposlimit-libpd p236g4_sigposlimit-pdlang: golden/libpd/p236g4_sigposlimit.out
	exact $@ $^
	trace $@ $^

p236g5_sigposfreq-libpd p236g5_sigposfreq-pdlang: golden/libpd/p236g5_sigposfreq.out
	exact $@ $^
	trace $@ $^

p236h1_posslew-libpd p236h1_posslew-pdlang: golden/libpd/p236h1_posslew.out
	exact $@ $^
	trace $@ $^

p236h2_negslew-libpd p236h2_negslew-pdlang: golden/libpd/p236h2_negslew.out
	exact $@ $^
	trace $@ $^

p236h3_bothslew-libpd p236h3_bothslew-pdlang: golden/libpd/p236h3_bothslew.out
	exact $@ $^
	trace $@ $^

p236h4_smalllimits-libpd p236h4_smalllimits-pdlang: golden/libpd/p236h4_smalllimits.out
	exact $@ $^
	trace $@ $^

p236i_clampfreq-libpd p236i_clampfreq-pdlang: golden/libpd/p236i_clampfreq.out
	exact $@ $^
	trace $@ $^

p236j_negclamp-libpd p236j_negclamp-pdlang: golden/libpd/p236j_negclamp.out
	exact $@ $^
	trace $@ $^

p236k_bigtiny-libpd p236k_bigtiny-pdlang: golden/libpd/p236k_bigtiny.out
	exact $@ $^
	trace $@ $^

p236l_midexp-libpd p236l_midexp-pdlang: golden/libpd/p236l_midexp.out
	exact $@ $^
	trace $@ $^

p236m_series-libpd p236m_series-pdlang: golden/libpd/p236m_series.out
	exact $@ $^
	trace $@ $^

p236n_fan3-libpd p236n_fan3-pdlang: golden/libpd/p236n_fan3.out
	exact $@ $^
	trace $@ $^

p236o_log3-libpd p236o_log3-pdlang: golden/libpd/p236o_log3.out
	exact $@ $^
	trace $@ $^

p236p_leftfloat-libpd p236p_leftfloat-pdlang: golden/libpd/p236p_leftfloat.out
	exact $@ $^
	trace $@ $^

p236q_fanin_msg-libpd p236q_fanin_msg-pdlang: golden/libpd/p236q_fanin_msg.out
	exact $@ $^
	trace $@ $^

# p237: the `vu` meter (a bare `vu`, a bang before any input, floats of both signs and of rounding cases and of the int
# range into each inlet, the two inlets interleaved, a denormal and an infinity ignored, a 12-atom record, an `empty`
# receive name and a receive name fed by a `send`, a `vu` between `f` and `+`, three `vu` in one patch, and a `vu` inside
# an abstraction with `$0` in its receive name, p237_vuabs.pd).
p237a_bang0-libpd p237a_bang0-pdlang: golden/libpd/p237a_bang0.out
	exact $@ $^
	trace $@ $^

p237b1_leftround-libpd p237b1_leftround-pdlang: golden/libpd/p237b1_leftround.out
	exact $@ $^
	trace $@ $^

p237b2_leftrange-libpd p237b2_leftrange-pdlang: golden/libpd/p237b2_leftrange.out
	exact $@ $^
	trace $@ $^

p237c1_rightround-libpd p237c1_rightround-pdlang: golden/libpd/p237c1_rightround.out
	exact $@ $^
	trace $@ $^

p237c2_rightrange-libpd p237c2_rightrange-pdlang: golden/libpd/p237c2_rightrange.out
	exact $@ $^
	trace $@ $^

p237d_interleaved-libpd p237d_interleaved-pdlang: golden/libpd/p237d_interleaved.out
	exact $@ $^
	trace $@ $^

p237e1_denormal-libpd p237e1_denormal-pdlang: golden/libpd/p237e1_denormal.out
	exact $@ $^
	trace $@ $^

p237e2_inf-libpd p237e2_inf-pdlang: golden/libpd/p237e2_inf.out
	exact $@ $^
	trace $@ $^

p237f_full12-libpd p237f_full12-pdlang: golden/libpd/p237f_full12.out
	exact $@ $^
	trace $@ $^

p237g1_emptyrcv-libpd p237g1_emptyrcv-pdlang: golden/libpd/p237g1_emptyrcv.out
	exact $@ $^
	trace $@ $^

p237g2_rcv-libpd p237g2_rcv-pdlang: golden/libpd/p237g2_rcv.out
	exact $@ $^
	trace $@ $^

p237h_between-libpd p237h_between-pdlang: golden/libpd/p237h_between.out
	exact $@ $^
	trace $@ $^

p237i_several-libpd p237i_several-pdlang: golden/libpd/p237i_several.out
	exact $@ $^
	trace $@ $^

p237j_abs-libpd p237j_abs-pdlang: golden/libpd/p237j_abs.out
	exact $@ $^
	trace $@ $^

p237k_list-libpd p237k_list-pdlang: golden/libpd/p237k_list.out
	exact $@ $^
	trace $@ $^

# p238: `samplerate~` (banged from loadbang, from a message box by a host event and from a step counter; its output as a
# value: `/ 1000` into a print and a `sig~`, `* 0.001` into a `line~`, a `f` right inlet, an `expr` and a `makefilename`;
# several in one patch; in an abstraction (p238_srabs.pd, p238_srblk.pd), a `pd` sub-patch and nested sub-patches; behind
# `t b b`, `spigot` and `select`; with an argument list; under a `block~` / `switch~` whose up-sampling is 1, 2, 4 or
# whose down-sampling is 2, 4, in its own canvas and in owner canvases).
p238a_loadbang-libpd p238a_loadbang-pdlang: golden/libpd/p238a_loadbang.out
	exact $@ $^
	trace $@ $^

p238b_host-libpd p238b_host-pdlang: golden/libpd/p238b_host.out
	exact $@ $^
	trace $@ $^

p238c_value-libpd p238c_value-pdlang: golden/libpd/p238c_value.out
	exact $@ $^
	trace $@ $^

p238d_several-libpd p238d_several-pdlang: golden/libpd/p238d_several.out
	exact $@ $^
	trace $@ $^

p238e_abs-libpd p238e_abs-pdlang: golden/libpd/p238e_abs.out
	exact $@ $^
	trace $@ $^

p238f_subpatch-libpd p238f_subpatch-pdlang: golden/libpd/p238f_subpatch.out
	exact $@ $^
	trace $@ $^

p238g_block11-libpd p238g_block11-pdlang: golden/libpd/p238g_block11.out
	exact $@ $^
	trace $@ $^

p238h_trigger-libpd p238h_trigger-pdlang: golden/libpd/p238h_trigger.out
	exact $@ $^
	trace $@ $^

p238i_chain-libpd p238i_chain-pdlang: golden/libpd/p238i_chain.out
	exact $@ $^
	trace $@ $^

p238j_args-libpd p238j_args-pdlang: golden/libpd/p238j_args.out
	exact $@ $^
	trace $@ $^

p238k_up-libpd p238k_up-pdlang: golden/libpd/p238k_up.out
	exact $@ $^
	trace $@ $^

p238l_down-libpd p238l_down-pdlang: golden/libpd/p238l_down.out
	exact $@ $^
	trace $@ $^

p238m_nested-libpd p238m_nested-pdlang: golden/libpd/p238m_nested.out
	exact $@ $^
	trace $@ $^

p238n_switch-libpd p238n_switch-pdlang: golden/libpd/p238n_switch.out
	exact $@ $^
	trace $@ $^

p238o_absblock-libpd p238o_absblock-pdlang: golden/libpd/p238o_absblock.out
	exact $@ $^
	trace $@ $^

# p239: `tabreceive~` over a read-only table (64, 16, 100 and 200 points, a `table` of zeros beside an `#X array`, two
# `tabreceive~` of one table, a `tabread~` of the same table, no argument, a `$0-` table in an abstraction
# (p239_tababs.pd), a `pd` sub-patch, `env~` and `snapshot~` readers, a host float into the gain, three tables summed).
p239a_t64-libpd p239a_t64-pdlang: golden/libpd/p239a_t64.out
	exact $@ $^
	trace $@ $^

p239b_t16-libpd p239b_t16-pdlang: golden/libpd/p239b_t16.out
	exact $@ $^
	trace $@ $^

p239c_t100-libpd p239c_t100-pdlang: golden/libpd/p239c_t100.out
	exact $@ $^
	trace $@ $^

p239d_t200-libpd p239d_t200-pdlang: golden/libpd/p239d_t200.out
	exact $@ $^
	trace $@ $^

p239e_table-libpd p239e_table-pdlang: golden/libpd/p239e_table.out
	exact $@ $^
	trace $@ $^

p239f_two-libpd p239f_two-pdlang: golden/libpd/p239f_two.out
	exact $@ $^
	trace $@ $^

p239g_readers-libpd p239g_readers-pdlang: golden/libpd/p239g_readers.out
	exact $@ $^
	trace $@ $^

p239h_noarg-libpd p239h_noarg-pdlang: golden/libpd/p239h_noarg.out
	exact $@ $^
	trace $@ $^

p239i_abs-libpd p239i_abs-pdlang: golden/libpd/p239i_abs.out
	exact $@ $^
	trace $@ $^

p239j_env-libpd p239j_env-pdlang: golden/libpd/p239j_env.out
	exact $@ $^
	trace $@ $^

p239k_host-libpd p239k_host-pdlang: golden/libpd/p239k_host.out
	exact $@ $^
	trace $@ $^

p239l_sub-libpd p239l_sub-pdlang: golden/libpd/p239l_sub.out
	exact $@ $^
	trace $@ $^

p239m_fan-libpd p239m_fan-pdlang: golden/libpd/p239m_fan.out
	exact $@ $^
	trace $@ $^

p239n_snap-libpd p239n_snap-pdlang: golden/libpd/p239n_snap.out
	exact $@ $^
	trace $@ $^

# p240: `tabsend~` over a table only `tabreceive~` reads, the sender before and after the receiver in Pd's DSP order (64,
# 16 and 200 points, samples Pd flushes to 0 above 2^65 and below 2^-63, two receivers of one table, a sender nothing
# reads and a nameless one, a `$0-` table in an abstraction of each order (p240_abse.pd, p240_absl.pd), `env~` and
# `snapshot~` readers, a host float into the sender's input, a sender with no input, a sender in a `pd` sub-patch).
p240a_early64-libpd p240a_early64-pdlang: golden/libpd/p240a_early64.out
	exact $@ $^
	trace $@ $^

p240b_late64-libpd p240b_late64-pdlang: golden/libpd/p240b_late64.out
	exact $@ $^
	trace $@ $^

p240c_early16-libpd p240c_early16-pdlang: golden/libpd/p240c_early16.out
	exact $@ $^
	trace $@ $^

p240d_late16-libpd p240d_late16-pdlang: golden/libpd/p240d_late16.out
	exact $@ $^
	trace $@ $^

p240e_early200-libpd p240e_early200-pdlang: golden/libpd/p240e_early200.out
	exact $@ $^
	trace $@ $^

p240f_late200-libpd p240f_late200-pdlang: golden/libpd/p240f_late200.out
	exact $@ $^
	trace $@ $^

p240g_big-libpd p240g_big-pdlang: golden/libpd/p240g_big.out
	exact $@ $^
	trace $@ $^

p240h_small-libpd p240h_small-pdlang: golden/libpd/p240h_small.out
	exact $@ $^
	trace $@ $^

p240i_two-libpd p240i_two-pdlang: golden/libpd/p240i_two.out
	exact $@ $^
	trace $@ $^

p240j_idle-libpd p240j_idle-pdlang: golden/libpd/p240j_idle.out
	exact $@ $^
	trace $@ $^

p240k_abs-libpd p240k_abs-pdlang: golden/libpd/p240k_abs.out
	exact $@ $^
	trace $@ $^

p240l_env-libpd p240l_env-pdlang: golden/libpd/p240l_env.out
	exact $@ $^
	trace $@ $^

p240m_snap-libpd p240m_snap-pdlang: golden/libpd/p240m_snap.out
	exact $@ $^
	trace $@ $^

p240n_host-libpd p240n_host-pdlang: golden/libpd/p240n_host.out
	exact $@ $^
	trace $@ $^

p240o_noin-libpd p240o_noin-pdlang: golden/libpd/p240o_noin.out
	exact $@ $^
	trace $@ $^

p240p_sub-libpd p240p_sub-pdlang: golden/libpd/p240p_sub.out
	exact $@ $^
	trace $@ $^

# p241: the signal `pow~` and Pd's guard (`0 ^ negative` and a negative base to a non-integer exponent are 0): a zero
# base against negative exponents, a ramp over [-1, 1) to integer and to fractional exponents, a base ramp against an
# exponent ramp over [-3, 3), a positive base, a bare `pow~` and an unconnected left inlet, a float message into the
# exponent inlet at load and every 40 ms, `*~` / `+~` chains, exponents of magnitude 2^31 and more with a negative base,
# tiny exponents, a base of +0 and -0, `pow~ 0.5`, a `sig~` exponent.
p241a_zeroneg-libpd p241a_zeroneg-pdlang: golden/libpd/p241a_zeroneg.out
	exact $@ $^
	trace $@ $^

p241b_negint-libpd p241b_negint-pdlang: golden/libpd/p241b_negint.out
	exact $@ $^
	trace $@ $^

p241c_negfrac-libpd p241c_negfrac-pdlang: golden/libpd/p241c_negfrac.out
	exact $@ $^
	trace $@ $^

p241d_sigexp-libpd p241d_sigexp-pdlang: golden/libpd/p241d_sigexp.out
	exact $@ $^
	trace $@ $^

p241e_posbase-libpd p241e_posbase-pdlang: golden/libpd/p241e_posbase.out
	exact $@ $^
	trace $@ $^

p241f_bare-libpd p241f_bare-pdlang: golden/libpd/p241f_bare.out
	exact $@ $^
	trace $@ $^

p241g_msgload-libpd p241g_msgload-pdlang: golden/libpd/p241g_msgload.out
	exact $@ $^
	trace $@ $^

p241h_msgmetro-libpd p241h_msgmetro-pdlang: golden/libpd/p241h_msgmetro.out
	exact $@ $^
	trace $@ $^

p241i_chain-libpd p241i_chain-pdlang: golden/libpd/p241i_chain.out
	exact $@ $^
	trace $@ $^

p241j_huge-libpd p241j_huge-pdlang: golden/libpd/p241j_huge.out
	exact $@ $^
	trace $@ $^

p241k_tiny-libpd p241k_tiny-pdlang: golden/libpd/p241k_tiny.out
	exact $@ $^
	trace $@ $^

p241l_zeros-libpd p241l_zeros-pdlang: golden/libpd/p241l_zeros.out
	exact $@ $^
	trace $@ $^

p241m_sqrt-libpd p241m_sqrt-pdlang: golden/libpd/p241m_sqrt.out
	exact $@ $^
	trace $@ $^

p241n_sigconst-libpd p241n_sigconst-pdlang: golden/libpd/p241n_sigconst.out
	exact $@ $^
	trace $@ $^

# p245: `bag` (control, every step from a metro): a float added with the right inlet's velocity and read by bang, the
# first match removed at velocity 0 (a miss does nothing), duplicates removed and counted one by one, `bag -u` (a
# duplicate bangs the right outlet), `count`, `flush` and `clear`, `unique 1` mid-stream with duplicates already in, a
# bang feeding a `delay` and a `pipe`, lists (`x v` sets the velocity from atom 1), two bags in a chain, a fraction /
# negative / zero velocity, `-0` equal to 0, one element through a fan-out before the next.
p245a_addbang-libpd p245a_addbang-pdlang: golden/libpd/p245a_addbang.out
	exact $@ $^
	trace $@ $^

p245b_removefirst-libpd p245b_removefirst-pdlang: golden/libpd/p245b_removefirst.out
	exact $@ $^
	trace $@ $^

p245c_duplicates-libpd p245c_duplicates-pdlang: golden/libpd/p245c_duplicates.out
	exact $@ $^
	trace $@ $^

p245d_unique-libpd p245d_unique-pdlang: golden/libpd/p245d_unique.out
	exact $@ $^
	trace $@ $^

p245e_count-libpd p245e_count-pdlang: golden/libpd/p245e_count.out
	exact $@ $^
	trace $@ $^

p245f_flush-libpd p245f_flush-pdlang: golden/libpd/p245f_flush.out
	exact $@ $^
	trace $@ $^

p245g_clear-libpd p245g_clear-pdlang: golden/libpd/p245g_clear.out
	exact $@ $^
	trace $@ $^

p245h_uniquemid-libpd p245h_uniquemid-pdlang: golden/libpd/p245h_uniquemid.out
	exact $@ $^
	trace $@ $^

p245i_delayed-libpd p245i_delayed-pdlang: golden/libpd/p245i_delayed.out
	exact $@ $^
	trace $@ $^

p245j_list-libpd p245j_list-pdlang: golden/libpd/p245j_list.out
	exact $@ $^
	trace $@ $^

p245k_chain-libpd p245k_chain-pdlang: golden/libpd/p245k_chain.out
	exact $@ $^
	trace $@ $^

p245l_velocity-libpd p245l_velocity-pdlang: golden/libpd/p245l_velocity.out
	exact $@ $^
	trace $@ $^

p245m_values-libpd p245m_values-pdlang: golden/libpd/p245m_values.out
	exact $@ $^
	trace $@ $^

p245n_depthfirst-libpd p245n_depthfirst-pdlang: golden/libpd/p245n_depthfirst.out
	exact $@ $^
	trace $@ $^

# p246: `lop~` with a signal on its cutoff inlet (Pd's per-sample coefficient): a constant, swept, negative, zero,
# above-Nyquist and noise cutoff, a creation argument and none, noise through a swept cutoff, two in series, a float
# beside the signal edge (ignored), a cutoff that changes on a tick edge, mid-tick and by message, the block-end flush, a
# float into the input inlet.
p246a_sigconst-libpd p246a_sigconst-pdlang: golden/libpd/p246a_sigconst.out
	exact $@ $^
	trace $@ $^

p246b_sweep-libpd p246b_sweep-pdlang: golden/libpd/p246b_sweep.out
	exact $@ $^
	trace $@ $^

p246c_negsweep-libpd p246c_negsweep-pdlang: golden/libpd/p246c_negsweep.out
	exact $@ $^
	trace $@ $^

p246d_negzero-libpd p246d_negzero-pdlang: golden/libpd/p246d_negzero.out
	exact $@ $^
	trace $@ $^

p246e_highcut-libpd p246e_highcut-pdlang: golden/libpd/p246e_highcut.out
	exact $@ $^
	trace $@ $^

p246f_noisecut-libpd p246f_noisecut-pdlang: golden/libpd/p246f_noisecut.out
	exact $@ $^
	trace $@ $^

p246g_argsig-libpd p246g_argsig-pdlang: golden/libpd/p246g_argsig.out
	exact $@ $^
	trace $@ $^

p246h_noarg-libpd p246h_noarg-pdlang: golden/libpd/p246h_noarg.out
	exact $@ $^
	trace $@ $^

p246i_both-libpd p246i_both-pdlang: golden/libpd/p246i_both.out
	exact $@ $^
	trace $@ $^

p246j_series-libpd p246j_series-pdlang: golden/libpd/p246j_series.out
	exact $@ $^
	trace $@ $^

p246k_floatmsg-libpd p246k_floatmsg-pdlang: golden/libpd/p246k_floatmsg.out
	exact $@ $^
	trace $@ $^

p246l_tickedge-libpd p246l_tickedge-pdlang: golden/libpd/p246l_tickedge.out
	exact $@ $^
	trace $@ $^

p246m_midtick-libpd p246m_midtick-pdlang: golden/libpd/p246m_midtick.out
	exact $@ $^
	trace $@ $^

p246n_msgstep-libpd p246n_msgstep-pdlang: golden/libpd/p246n_msgstep.out
	exact $@ $^
	trace $@ $^

p246o_flush-libpd p246o_flush-pdlang: golden/libpd/p246o_flush.out
	exact $@ $^
	trace $@ $^

p246p_leftmsg-libpd p246p_leftmsg-pdlang: golden/libpd/p246p_leftmsg.out
	exact $@ $^
	trace $@ $^

# p247: `bang~` (Pd's per-tick bang, a control message at each tick start after the first): one line per tick, a
# loadbang line before the first, a bang into a `snapshot~` and a `tabwrite~` (the last sample of the tick before, the
# tick after), two `bang~` (the last created first), with an `env~` and a `threshold~` created in either order, into
# `del 0` and `del 1`, with a host bang at a block start, a `t b b` chain, a fan-out, a message box, a counter beside a
# loadbang `[; pd dsp 1(`.
p247a_first-libpd p247a_first-pdlang: golden/libpd/p247a_first.out
	exact $@ $^
	trace $@ $^

p247b_loadbang-libpd p247b_loadbang-pdlang: golden/libpd/p247b_loadbang.out
	exact $@ $^
	trace $@ $^

p247c_snaptab-libpd p247c_snaptab-pdlang: golden/libpd/p247c_snaptab.out
	exact $@ $^
	trace $@ $^

p247d_two-libpd p247d_two-pdlang: golden/libpd/p247d_two.out
	exact $@ $^
	trace $@ $^

p247e_envorder-libpd p247e_envorder-pdlang: golden/libpd/p247e_envorder.out
	exact $@ $^
	trace $@ $^

p247e2_envorder-libpd p247e2_envorder-pdlang: golden/libpd/p247e2_envorder.out
	exact $@ $^
	trace $@ $^

p247f_throrder-libpd p247f_throrder-pdlang: golden/libpd/p247f_throrder.out
	exact $@ $^
	trace $@ $^

p247g_del-libpd p247g_del-pdlang: golden/libpd/p247g_del.out
	exact $@ $^
	trace $@ $^

p247h_hostbang-libpd p247h_hostbang-pdlang: golden/libpd/p247h_hostbang.out
	exact $@ $^
	trace $@ $^

p247i_chain-libpd p247i_chain-pdlang: golden/libpd/p247i_chain.out
	exact $@ $^
	trace $@ $^

p247j_fanout-libpd p247j_fanout-pdlang: golden/libpd/p247j_fanout.out
	exact $@ $^
	trace $@ $^

p247k_msg-libpd p247k_msg-pdlang: golden/libpd/p247k_msg.out
	exact $@ $^
	trace $@ $^

p247l_dsp1-libpd p247l_dsp1-pdlang: golden/libpd/p247l_dsp1.out
	exact $@ $^
	trace $@ $^

# p258: `vsnapshot~` (the previous tick's block read at the message's own offset in its tick): a loadbang bang (0),
# `metro 1` and `metro 0.75`, three `del`s at fractional samples, two bangs in one tick, a `snapshot~` on the same bang, a
# host bang at a block start and into a `del`, a float beside the bang, two of them.
p258a_load-libpd p258a_load-pdlang: golden/libpd/p258a_load.out
	exact $@ $^
	trace $@ $^

p258b_metro-libpd p258b_metro-pdlang: golden/libpd/p258b_metro.out
	exact $@ $^
	trace $@ $^

p258c_del-libpd p258c_del-pdlang: golden/libpd/p258c_del.out
	exact $@ $^
	trace $@ $^

p258d_two-libpd p258d_two-pdlang: golden/libpd/p258d_two.out
	exact $@ $^
	trace $@ $^

p258e_vs_snap-libpd p258e_vs_snap-pdlang: golden/libpd/p258e_vs_snap.out
	exact $@ $^
	trace $@ $^

p258f_host-libpd p258f_host-pdlang: golden/libpd/p258f_host.out
	exact $@ $^
	trace $@ $^

p258h_float_scalar-libpd p258h_float_scalar-pdlang: golden/libpd/p258h_float_scalar.out
	exact $@ $^
	trace $@ $^

p258i_metro_fine-libpd p258i_metro_fine-pdlang: golden/libpd/p258i_metro_fine.out
	exact $@ $^
	trace $@ $^

p258k_twovs-libpd p258k_twovs-pdlang: golden/libpd/p258k_twovs.out
	exact $@ $^
	trace $@ $^

p258l_hostdel-libpd p258l_hostdel-pdlang: golden/libpd/p258l_hostdel.out
	exact $@ $^
	trace $@ $^

# p260: `print~` (nine console lines per armed tick: `label:` and eight rows of eight `%.4g  `, stamped with the tick
# end, after every control line of the tick): a `del` bang, two bangs in one tick (one post), two ticks, the float 3
# (three ticks), 2.7, a negative and 0.5, a float set over a count, no label (`print~`), `print~ 0`, `print~ A B` and a
# 64-byte label, no signal (zeros), three `print~` in Pd's order, a control print before and after, a host bang at a
# block start, and a block of the shapes `%.4g` is hard on (negative, -0, subnormal, inf, nan, ...).
p260a_one-libpd p260a_one-pdlang: golden/libpd/p260a_one.out
	exact $@ $^
	trace $@ $^

p260b_twosame-libpd p260b_twosame-pdlang: golden/libpd/p260b_twosame.out
	exact $@ $^
	trace $@ $^

p260c_twotick-libpd p260c_twotick-pdlang: golden/libpd/p260c_twotick.out
	exact $@ $^
	trace $@ $^

p260d_float3-libpd p260d_float3-pdlang: golden/libpd/p260d_float3.out
	exact $@ $^
	trace $@ $^

p260e_unnamed-libpd p260e_unnamed-pdlang: golden/libpd/p260e_unnamed.out
	exact $@ $^
	trace $@ $^

p260f_silent-libpd p260f_silent-pdlang: golden/libpd/p260f_silent.out
	exact $@ $^
	trace $@ $^

p260g_order-libpd p260g_order-pdlang: golden/libpd/p260g_order.out
	exact $@ $^
	trace $@ $^

p260h_next-libpd p260h_next-pdlang: golden/libpd/p260h_next.out
	exact $@ $^
	trace $@ $^

p260i_dsporder-libpd p260i_dsporder-pdlang: golden/libpd/p260i_dsporder.out
	exact $@ $^
	trace $@ $^

p260j_rearm-libpd p260j_rearm-pdlang: golden/libpd/p260j_rearm.out
	exact $@ $^
	trace $@ $^

p260k_host-libpd p260k_host-pdlang: golden/libpd/p260k_host.out
	exact $@ $^
	trace $@ $^

p260l_values-libpd p260l_values-pdlang: golden/libpd/p260l_values.out
	exact $@ $^
	trace $@ $^

p260m_label-libpd p260m_label-pdlang: golden/libpd/p260m_label.out
	exact $@ $^
	trace $@ $^

p260n_float_mix-libpd p260n_float_mix-pdlang: golden/libpd/p260n_float_mix.out
	exact $@ $^
	trace $@ $^

p260o_override-libpd p260o_override-pdlang: golden/libpd/p260o_override.out
	exact $@ $^
	trace $@ $^

# p274: a sub-patch's or abstraction's `inlet` / `outlet` objects at one x (Pd numbers the one later in the file first):
# two and three outlets at one x, two inlets, a tie among distinct x on both sides, `inlet~` / `outlet~` beside `inlet` /
# `outlet`, a nested sub-patch, an abstraction file (p274x_abs.pd), an unconnected let in the tie, a tie whose file order
# is not its y order.
p274a_outlets_tie_sub-libpd p274a_outlets_tie_sub-pdlang: golden/libpd/p274a_outlets_tie_sub.out
	exact $@ $^
	trace $@ $^

p274b_inlets_tie_sub-libpd p274b_inlets_tie_sub-pdlang: golden/libpd/p274b_inlets_tie_sub.out
	exact $@ $^
	trace $@ $^

p274c_three_outlets_tie-libpd p274c_three_outlets_tie-pdlang: golden/libpd/p274c_three_outlets_tie.out
	exact $@ $^
	trace $@ $^

p274d_tie_among_distinct_x-libpd p274d_tie_among_distinct_x-pdlang: golden/libpd/p274d_tie_among_distinct_x.out
	exact $@ $^
	trace $@ $^

p274e_sig_and_ctl_lets_tie-libpd p274e_sig_and_ctl_lets_tie-pdlang: golden/libpd/p274e_sig_and_ctl_lets_tie.out
	exact $@ $^
	trace $@ $^

p274f_nested_sub_outlets_tie-libpd p274f_nested_sub_outlets_tie-pdlang: golden/libpd/p274f_nested_sub_outlets_tie.out
	exact $@ $^
	trace $@ $^

p274g_abstraction_outlets_tie-libpd p274g_abstraction_outlets_tie-pdlang: golden/libpd/p274g_abstraction_outlets_tie.out
	exact $@ $^
	trace $@ $^

p274h_unconnected_lets_tie-libpd p274h_unconnected_lets_tie-pdlang: golden/libpd/p274h_unconnected_lets_tie.out
	exact $@ $^
	trace $@ $^

p274i_tie_ignores_y_order-libpd p274i_tie_ignores_y_order-pdlang: golden/libpd/p274i_tie_ignores_y_order.out
	exact $@ $^
	trace $@ $^

# p275: `poly` (control, every step from a metro; voices in queue cells, at most 16): notes taking the vacant voice freed
# longest ago (a never-used voice first), `poly 2 1` stealing the oldest voice (a flush, then the note), `poly 2 0`
# dropping the extra note, the same pitch held twice and an off taking the older one, an off for a pitch not held, `stop`
# in voice order, `clear` (silent, serials reset), `steal` mid-stream, a bare `poly` (one voice), a list `x v`, the right
# inlet's velocity (a fraction, a negative one is an off), truncated voice counts and a third creation argument, one
# outlet's fan-out before the next, `makenote` into a stealing `poly`.
p275a_notes-libpd p275a_notes-pdlang: golden/libpd/p275a_notes.out
	exact $@ $^
	trace $@ $^

p275b_steal-libpd p275b_steal-pdlang: golden/libpd/p275b_steal.out
	exact $@ $^
	trace $@ $^

p275c_full-libpd p275c_full-pdlang: golden/libpd/p275c_full.out
	exact $@ $^
	trace $@ $^

p275d_oldestmatch-libpd p275d_oldestmatch-pdlang: golden/libpd/p275d_oldestmatch.out
	exact $@ $^
	trace $@ $^

p275e_offmiss-libpd p275e_offmiss-pdlang: golden/libpd/p275e_offmiss.out
	exact $@ $^
	trace $@ $^

p275f_stop-libpd p275f_stop-pdlang: golden/libpd/p275f_stop.out
	exact $@ $^
	trace $@ $^

p275g_clear-libpd p275g_clear-pdlang: golden/libpd/p275g_clear.out
	exact $@ $^
	trace $@ $^

p275h_stealflag-libpd p275h_stealflag-pdlang: golden/libpd/p275h_stealflag.out
	exact $@ $^
	trace $@ $^

p275i_bare-libpd p275i_bare-pdlang: golden/libpd/p275i_bare.out
	exact $@ $^
	trace $@ $^

p275j_list-libpd p275j_list-pdlang: golden/libpd/p275j_list.out
	exact $@ $^
	trace $@ $^

p275k_velocity-libpd p275k_velocity-pdlang: golden/libpd/p275k_velocity.out
	exact $@ $^
	trace $@ $^

p275l_counts-libpd p275l_counts-pdlang: golden/libpd/p275l_counts.out
	exact $@ $^
	trace $@ $^

p275m_fanout-libpd p275m_fanout-pdlang: golden/libpd/p275m_fanout.out
	exact $@ $^
	trace $@ $^

p275n_makenote-libpd p275n_makenote-pdlang: golden/libpd/p275n_makenote.out
	exact $@ $^
	trace $@ $^

# p276: `delay` / `metro` / `timer` with a creation tempo and unit (`sec`, `min`, `msec`, `persec`, `permin`, `permsec`;
# from a loadbang): the unit's product / quotient, tempo 0, an amount <= 0, the right inlet in the unit, a value that is
# not exact in binary32, a metro stepped through a counter, a timer's two inlets, two units in one tick, the static
# schedule. p276a..p276i and p276n have a RECEIVE_ALL argument: their idle `[r pin]` only when exposed sends the patch
# to the run-time queue; the default build takes the static schedule, where the `del` bang's `print` is an op of its
# dispatch (docs/DESIGN-control-runtime.md, the static schedule's print rule).
p276a_sec-libpd p276a_sec-pdlang: golden/libpd/p276a_sec.out
	exact $@ $^
	trace $@ $^

p276b_min-libpd p276b_min-pdlang: golden/libpd/p276b_min.out
	exact $@ $^
	trace $@ $^

p276c_persec-libpd p276c_persec-pdlang: golden/libpd/p276c_persec.out
	exact $@ $^
	trace $@ $^

p276d_permin-libpd p276d_permin-pdlang: golden/libpd/p276d_permin.out
	exact $@ $^
	trace $@ $^

p276e_msec-libpd p276e_msec-pdlang: golden/libpd/p276e_msec.out
	exact $@ $^
	trace $@ $^

p276f_tempo0-libpd p276f_tempo0-pdlang: golden/libpd/p276f_tempo0.out
	exact $@ $^
	trace $@ $^

p276g_amount_le0-libpd p276g_amount_le0-pdlang: golden/libpd/p276g_amount_le0.out
	exact $@ $^
	trace $@ $^

p276h_right_inlet-libpd p276h_right_inlet-pdlang: golden/libpd/p276h_right_inlet.out
	exact $@ $^
	trace $@ $^

p276i_not_exact-libpd p276i_not_exact-pdlang: golden/libpd/p276i_not_exact.out
	exact $@ $^
	trace $@ $^

p276j_metro_sec-libpd p276j_metro_sec-pdlang: golden/libpd/p276j_metro_sec.out
	exact $@ $^
	trace $@ $^

p276k_metro_permsec-libpd p276k_metro_permsec-pdlang: golden/libpd/p276k_metro_permsec.out
	exact $@ $^
	trace $@ $^

p276l_timer_msec-libpd p276l_timer_msec-pdlang: golden/libpd/p276l_timer_msec.out
	exact $@ $^
	trace $@ $^

p276m_timer_sec-libpd p276m_timer_sec-pdlang: golden/libpd/p276m_timer_sec.out
	exact $@ $^
	trace $@ $^

p276n_two_units-libpd p276n_two_units-pdlang: golden/libpd/p276n_two_units.out
	exact $@ $^
	trace $@ $^

p276o_static_sec-libpd p276o_static_sec-pdlang: golden/libpd/p276o_static_sec.out
	exact $@ $^
	trace $@ $^

p276p_static_permin-libpd p276p_static_permin-pdlang: golden/libpd/p276p_static_permin.out
	exact $@ $^
	trace $@ $^

# p277: the same clocks started by a host message (an `[r]` the host sends to, events at block starts): a float and a
# bang into a delay's left inlet, the right inlet then a bang, a re-arm before the firing (a bang and a float), `stop`
# before it fires, a float 1 / 0 / 3 into a metro, its right inlet changing the period, a timer's left and right bangs, a
# row with no print and no `[r pin]`.
p277a_float_sec-libpd p277a_float_sec-pdlang: golden/libpd/p277a_float_sec.out
	exact $@ $^
	trace $@ $^

p277b_bang_min-libpd p277b_bang_min-pdlang: golden/libpd/p277b_bang_min.out
	exact $@ $^
	trace $@ $^

p277c_right_bang-libpd p277c_right_bang-pdlang: golden/libpd/p277c_right_bang.out
	exact $@ $^
	trace $@ $^

p277d_rearm_bang-libpd p277d_rearm_bang-pdlang: golden/libpd/p277d_rearm_bang.out
	exact $@ $^
	trace $@ $^

p277e_rearm_float-libpd p277e_rearm_float-pdlang: golden/libpd/p277e_rearm_float.out
	exact $@ $^
	trace $@ $^

p277f_stop-libpd p277f_stop-pdlang: golden/libpd/p277f_stop.out
	exact $@ $^
	trace $@ $^

p277g_metro_onoff-libpd p277g_metro_onoff-pdlang: golden/libpd/p277g_metro_onoff.out
	exact $@ $^
	trace $@ $^

p277h_metro_period-libpd p277h_metro_period-pdlang: golden/libpd/p277h_metro_period.out
	exact $@ $^
	trace $@ $^

p277i_metro_msec-libpd p277i_metro_msec-pdlang: golden/libpd/p277i_metro_msec.out
	exact $@ $^
	trace $@ $^

p277j_timer_msec-libpd p277j_timer_msec-pdlang: golden/libpd/p277j_timer_msec.out
	exact $@ $^
	trace $@ $^

p277k_timer_persec-libpd p277k_timer_persec-pdlang: golden/libpd/p277k_timer_persec.out
	exact $@ $^
	trace $@ $^

p277l_noprint_float-libpd p277l_noprint_float-pdlang: golden/libpd/p277l_noprint_float.out
	exact $@ $^
	trace $@ $^

# p279: `list prepend <atoms>` (the creation atoms are the stored list): one, two and symbol atoms, none, a `stop` atom,
# the seven message shapes from the host (`3 4`, `5`, `bang`, `symbol hi`, `foo 2`, `1 foo 2`, `foo`) and from a loadbang
# (the static schedule and the queue's init target), a host float, the right inlet set by a loadbang's message (a list, a
# symbol, a bang) with the left one fed from the host or the loadbang, and the clone router written out by hand (`route`
# / `t a a a` and three `list prepend $1` abstractions, p278_c.pd). p279i_loadbang_q has a RECEIVE_ALL argument: without
# its exposed `[r pin]` the patch stays on the static loadbang schedule, which does not model the value computation.
p279a_one-libpd p279a_one-pdlang: golden/libpd/p279a_one.out
	exact $@ $^
	trace $@ $^

p279b_two-libpd p279b_two-pdlang: golden/libpd/p279b_two.out
	exact $@ $^
	trace $@ $^

p279c_syms-libpd p279c_syms-pdlang: golden/libpd/p279c_syms.out
	exact $@ $^
	trace $@ $^

p279d_noatom-libpd p279d_noatom-pdlang: golden/libpd/p279d_noatom.out
	exact $@ $^
	trace $@ $^

p279e_right-libpd p279e_right-pdlang: golden/libpd/p279e_right.out
	exact $@ $^
	trace $@ $^

p279f_loadbang-libpd p279f_loadbang-pdlang: golden/libpd/p279f_loadbang.out
	exact $@ $^
	trace $@ $^

p279g_float-libpd p279g_float-pdlang: golden/libpd/p279g_float.out
	exact $@ $^
	trace $@ $^

p279h_manual-libpd p279h_manual-pdlang: golden/libpd/p279h_manual.out
	exact $@ $^
	trace $@ $^

p279i_loadbang_q-libpd p279i_loadbang_q-pdlang: golden/libpd/p279i_loadbang_q.out
	exact $@ $^
	trace $@ $^

p279j_stopatom-libpd p279j_stopatom-pdlang: golden/libpd/p279j_stopatom.out
	exact $@ $^
	trace $@ $^

p279k_float_noatom-libpd p279k_float_noatom-pdlang: golden/libpd/p279k_float_noatom.out
	exact $@ $^
	trace $@ $^

p279l_right_static-libpd p279l_right_static-pdlang: golden/libpd/p279l_right_static.out
	exact $@ $^
	trace $@ $^

p279m_right_init_q-libpd p279m_right_init_q-pdlang: golden/libpd/p279m_right_init_q.out
	exact $@ $^
	trace $@ $^

p279n_right_symbol-libpd p279n_right_symbol-pdlang: golden/libpd/p279n_right_symbol.out
	exact $@ $^
	trace $@ $^

p279o_right_bang-libpd p279o_right_bang-pdlang: golden/libpd/p279o_right_bang.out
	exact $@ $^
	trace $@ $^

# p286: a table class inside a plain signal `pd` sub-patch (Pd runs a sub-patch as one box of its parent's sort, at its
# `#N canvas` line; the reader runs before the writer in every row): a `tabwrite~` in a sub-patch read by `tabread~` /
# `tabread4~` of the root over 64, 200 and 1000 points, a `tabread~` / `tabread4~` in a sub-patch with an `outlet~` over
# a root writer's table, a writer fed through an `inlet~` and a reader indexed through one, both in sub-patches, two
# readers of one table, a writer two sub-patches deep, a metro re-starting the writer, and a `tabreceive~` of a read-only
# table in a sub-patch with signal lets.
p286a_wsub_rd64-libpd p286a_wsub_rd64-pdlang: golden/libpd/p286a_wsub_rd64.out
	exact $@ $^
	trace $@ $^

p286b_wsub_rd200-libpd p286b_wsub_rd200-pdlang: golden/libpd/p286b_wsub_rd200.out
	exact $@ $^
	trace $@ $^

p286c_wsub_rd4_200-libpd p286c_wsub_rd4_200-pdlang: golden/libpd/p286c_wsub_rd4_200.out
	exact $@ $^
	trace $@ $^

p286d_wsub_rd1000-libpd p286d_wsub_rd1000-pdlang: golden/libpd/p286d_wsub_rd1000.out
	exact $@ $^
	trace $@ $^

p286e_rsub_rd64-libpd p286e_rsub_rd64-pdlang: golden/libpd/p286e_rsub_rd64.out
	exact $@ $^
	trace $@ $^

p286f_rsub_rd200-libpd p286f_rsub_rd200-pdlang: golden/libpd/p286f_rsub_rd200.out
	exact $@ $^
	trace $@ $^

p286g_rsub_rd4_200-libpd p286g_rsub_rd4_200-pdlang: golden/libpd/p286g_rsub_rd4_200.out
	exact $@ $^
	trace $@ $^

p286h_wsubsig_rd64-libpd p286h_wsubsig_rd64-pdlang: golden/libpd/p286h_wsubsig_rd64.out
	exact $@ $^
	trace $@ $^

p286i_rsubsig_rd200-libpd p286i_rsubsig_rd200-pdlang: golden/libpd/p286i_rsubsig_rd200.out
	exact $@ $^
	trace $@ $^

p286j_both_sub_rd64-libpd p286j_both_sub_rd64-pdlang: golden/libpd/p286j_both_sub_rd64.out
	exact $@ $^
	trace $@ $^

p286k_wsub_two_readers-libpd p286k_wsub_two_readers-pdlang: golden/libpd/p286k_wsub_two_readers.out
	exact $@ $^
	trace $@ $^

p286l_wsub_nested-libpd p286l_wsub_nested-pdlang: golden/libpd/p286l_wsub_nested.out
	exact $@ $^
	trace $@ $^

p286m_wsub_metro-libpd p286m_wsub_metro-pdlang: golden/libpd/p286m_wsub_metro.out
	exact $@ $^
	trace $@ $^

p286n_rsub_recv_ro-libpd p286n_rsub_recv_ro-pdlang: golden/libpd/p286n_rsub_recv_ro.out
	exact $@ $^
	trace $@ $^

# p287: (A) a float into the main (signal) inlet 0 of `clip~` when no signal reaches it (a `sig~`): from a loadbang in
# range, above and below the bounds and in J09's `clip~ 1 999999` shape, from the host (`[r pin]` events), from both,
# with host floats into the bounds, from a `metro` counter; (B) a `tabreceive~` over a table one message-driven top-level
# `tabwrite~` writes, the receiver sorted before the writer: 64, 200 and 1000 points, a `metro` re-starting the writer,
# two receivers, a `start 10` and a `stop`, a host bang re-starting it.
p287a_clip_in_range-libpd p287a_clip_in_range-pdlang: golden/libpd/p287a_clip_in_range.out
	exact $@ $^
	trace $@ $^

p287b_clip_j09_shape-libpd p287b_clip_j09_shape-pdlang: golden/libpd/p287b_clip_j09_shape.out
	exact $@ $^
	trace $@ $^

p287c_clip_above-libpd p287c_clip_above-pdlang: golden/libpd/p287c_clip_above.out
	exact $@ $^
	trace $@ $^

p287d_clip_below-libpd p287d_clip_below-pdlang: golden/libpd/p287d_clip_below.out
	exact $@ $^
	trace $@ $^

p287e_clip_host-libpd p287e_clip_host-pdlang: golden/libpd/p287e_clip_host.out
	exact $@ $^
	trace $@ $^

p287f_clip_lb_host-libpd p287f_clip_lb_host-pdlang: golden/libpd/p287f_clip_lb_host.out
	exact $@ $^
	trace $@ $^

p287g_clip_bounds-libpd p287g_clip_bounds-pdlang: golden/libpd/p287g_clip_bounds.out
	exact $@ $^
	trace $@ $^

p287h_clip_metro_steps-libpd p287h_clip_metro_steps-pdlang: golden/libpd/p287h_clip_metro_steps.out
	exact $@ $^
	trace $@ $^

p287i_recv_w64-libpd p287i_recv_w64-pdlang: golden/libpd/p287i_recv_w64.out
	exact $@ $^
	trace $@ $^

p287j_recv_w200-libpd p287j_recv_w200-pdlang: golden/libpd/p287j_recv_w200.out
	exact $@ $^
	trace $@ $^

p287k_recv_w1000-libpd p287k_recv_w1000-pdlang: golden/libpd/p287k_recv_w1000.out
	exact $@ $^
	trace $@ $^

p287l_recv_metro-libpd p287l_recv_metro-pdlang: golden/libpd/p287l_recv_metro.out
	exact $@ $^
	trace $@ $^

p287m_recv_two-libpd p287m_recv_two-pdlang: golden/libpd/p287m_recv_two.out
	exact $@ $^
	trace $@ $^

p287n_recv_start_stop-libpd p287n_recv_start_stop-pdlang: golden/libpd/p287n_recv_start_stop.out
	exact $@ $^
	trace $@ $^

p287o_recv_host_bang-libpd p287o_recv_host_bang-pdlang: golden/libpd/p287o_recv_host_bang.out
	exact $@ $^
	trace $@ $^

# p288: a `tabreceive~` over a table one `tabwrite~` writes, the receiver sorted before the writer, in a reblocked
# `block~` canvas (512, 512 4, 256 2, a 1000-point table cut at 512, two receivers, two regions, a region beside a root
# receiver) or a plain sub-patch, and the writer in the root or in a sub-patch (also two deep, and the Hann window shape
# `loadbang -> bng -> samplerate~ -> / 512 -> osc~`); a `metro`, a `start` / `stop` and a host bang re-starting the
# writer.
p288a_reg_w512_ov1-libpd p288a_reg_w512_ov1-pdlang: golden/libpd/p288a_reg_w512_ov1.out
	exact $@ $^
	trace $@ $^

p288b_reg_w512_ov4-libpd p288b_reg_w512_ov4-pdlang: golden/libpd/p288b_reg_w512_ov4.out
	exact $@ $^
	trace $@ $^

p288c_reg_w256_ov2-libpd p288c_reg_w256_ov2-pdlang: golden/libpd/p288c_reg_w256_ov2.out
	exact $@ $^
	trace $@ $^

p288d_reg_w1000_n512-libpd p288d_reg_w1000_n512-pdlang: golden/libpd/p288d_reg_w1000_n512.out
	exact $@ $^
	trace $@ $^

p288e_reg_hann_shape-libpd p288e_reg_hann_shape-pdlang: golden/libpd/p288e_reg_hann_shape.out
	exact $@ $^
	trace $@ $^

p288f_reg_metro-libpd p288f_reg_metro-pdlang: golden/libpd/p288f_reg_metro.out
	exact $@ $^
	trace $@ $^

p288g_reg_two_recv-libpd p288g_reg_two_recv-pdlang: golden/libpd/p288g_reg_two_recv.out
	exact $@ $^
	trace $@ $^

p288h_reg_start_stop-libpd p288h_reg_start_stop-pdlang: golden/libpd/p288h_reg_start_stop.out
	exact $@ $^
	trace $@ $^

p288i_sub64_root_w-libpd p288i_sub64_root_w-pdlang: golden/libpd/p288i_sub64_root_w.out
	exact $@ $^
	trace $@ $^

p288j_root_recv_wsub-libpd p288j_root_recv_wsub-pdlang: golden/libpd/p288j_root_recv_wsub.out
	exact $@ $^
	trace $@ $^

p288k_reg_host_bang-libpd p288k_reg_host_bang-pdlang: golden/libpd/p288k_reg_host_bang.out
	exact $@ $^
	trace $@ $^

p288l_two_regions-libpd p288l_two_regions-pdlang: golden/libpd/p288l_two_regions.out
	exact $@ $^
	trace $@ $^

p288m_reg_and_plain-libpd p288m_reg_and_plain-pdlang: golden/libpd/p288m_reg_and_plain.out
	exact $@ $^
	trace $@ $^

p288n_reg_wsub_nested-libpd p288n_reg_wsub_nested-pdlang: golden/libpd/p288n_reg_wsub_nested.out
	exact $@ $^
	trace $@ $^

# p289: a table filled once at load by `[loadbang] -> [const V( -> [s NAME]` (Pd's array method `const`), read by a root
# and a region `tabreceive~` (a table shorter than the block: zeros after it), `tabread~`, `tabread4~`; a bare `const`
# (zeros), two sends, two chains of one value, the fill then written by a `tabwrite~`, and the corpus patch I03's shape
# (a Hann table and a filled gain table read by one `block~ 512 4` canvas).
p289a_fill_recv64-libpd p289a_fill_recv64-pdlang: golden/libpd/p289a_fill_recv64.out
	exact $@ $^
	trace $@ $^

p289b_fill_reg256-libpd p289b_fill_reg256-pdlang: golden/libpd/p289b_fill_reg256.out
	exact $@ $^
	trace $@ $^

p289c_fill_reg_short-libpd p289c_fill_reg_short-pdlang: golden/libpd/p289c_fill_reg_short.out
	exact $@ $^
	trace $@ $^

p289d_fill_tabread-libpd p289d_fill_tabread-pdlang: golden/libpd/p289d_fill_tabread.out
	exact $@ $^
	trace $@ $^

p289e_fill_zero-libpd p289e_fill_zero-pdlang: golden/libpd/p289e_fill_zero.out
	exact $@ $^
	trace $@ $^

p289f_fill_two_sends-libpd p289f_fill_two_sends-pdlang: golden/libpd/p289f_fill_two_sends.out
	exact $@ $^
	trace $@ $^

p289g_fill_two_msgs-libpd p289g_fill_two_msgs-pdlang: golden/libpd/p289g_fill_two_msgs.out
	exact $@ $^
	trace $@ $^

p289h_fill_then_write-libpd p289h_fill_then_write-pdlang: golden/libpd/p289h_fill_then_write.out
	exact $@ $^
	trace $@ $^

p289i_fill_hann_gain-libpd p289i_fill_hann_gain-pdlang: golden/libpd/p289i_fill_hann_gain.out
	exact $@ $^
	trace $@ $^

p289j_fill_tabread4-libpd p289j_fill_tabread4-pdlang: golden/libpd/p289j_fill_tabread4.out
	exact $@ $^
	trace $@ $^

p289k_fill_reg_ov4-libpd p289k_fill_reg_ov4-pdlang: golden/libpd/p289k_fill_reg_ov4.out
	exact $@ $^
	trace $@ $^

# p290: (A) a `tabread~` / `tabread4~` over a table one `tabwrite~` writes, the writer sorted before the reader (root or
# sub-patch writer, `loadbang -> bng` chains, a dead second writer of the table, a `metro`, a `start` / `stop`, a host
# bang, two readers, 1000 points); (B) a reblocked `block~ 512` canvas with no `outlet~` whose `tabsend~` table nothing
# reads (the corpus patch J09's `pd fft`); (C) control boxes no source can fire inside a live `block~ 256` canvas (atoms
# and a `tabread`, a `bng` -> `msg` -> `bng` chain).
p290a_root_tabread-libpd p290a_root_tabread-pdlang: golden/libpd/p290a_root_tabread.out
	exact $@ $^
	trace $@ $^

p290b_root_tabread4-libpd p290b_root_tabread4-pdlang: golden/libpd/p290b_root_tabread4.out
	exact $@ $^
	trace $@ $^

p290c_sub_writer-libpd p290c_sub_writer-pdlang: golden/libpd/p290c_sub_writer.out
	exact $@ $^
	trace $@ $^

p290d_sub_bandlimited-libpd p290d_sub_bandlimited-pdlang: golden/libpd/p290d_sub_bandlimited.out
	exact $@ $^
	trace $@ $^

p290e_dead_second_writer-libpd p290e_dead_second_writer-pdlang: golden/libpd/p290e_dead_second_writer.out
	exact $@ $^
	trace $@ $^

p290f_metro_restart-libpd p290f_metro_restart-pdlang: golden/libpd/p290f_metro_restart.out
	exact $@ $^
	trace $@ $^

p290g_start_stop-libpd p290g_start_stop-pdlang: golden/libpd/p290g_start_stop.out
	exact $@ $^
	trace $@ $^

p290h_host_bang-libpd p290h_host_bang-pdlang: golden/libpd/p290h_host_bang.out
	exact $@ $^
	trace $@ $^

p290i_two_readers-libpd p290i_two_readers-pdlang: golden/libpd/p290i_two_readers.out
	exact $@ $^
	trace $@ $^

p290j_table1000-libpd p290j_table1000-pdlang: golden/libpd/p290j_table1000.out
	exact $@ $^
	trace $@ $^

p290k_region_no_outlet-libpd p290k_region_no_outlet-pdlang: golden/libpd/p290k_region_no_outlet.out
	exact $@ $^
	trace $@ $^

p290l_region_dead_cluster-libpd p290l_region_dead_cluster-pdlang: golden/libpd/p290l_region_dead_cluster.out
	exact $@ $^
	trace $@ $^

p290m_region_dead_bng_msg-libpd p290m_region_dead_bng_msg-pdlang: golden/libpd/p290m_region_dead_bng_msg.out
	exact $@ $^
	trace $@ $^

# p293: a feedback delay line in a sub-tick `block~ N` sub-patch (N 1, 2, 4, 8, 16, 32: `inlet~ -> +~ -> delwrite~`, a
# `vd~` read through a `lop~` and a `*~` gain back into the `+~`, the delay, cutoff and gain from loadbang messages): a
# delay below and near the minimum lag, one past the line's length, a `noise~` source, a negative gain.
p293a_n1-libpd p293a_n1-pdlang: golden/libpd/p293a_n1.out
	exact $@ $^
	trace $@ $^

p293b_n2-libpd p293b_n2-pdlang: golden/libpd/p293b_n2.out
	exact $@ $^
	trace $@ $^

p293c_n4-libpd p293c_n4-pdlang: golden/libpd/p293c_n4.out
	exact $@ $^
	trace $@ $^

p293d_n8-libpd p293d_n8-pdlang: golden/libpd/p293d_n8.out
	exact $@ $^
	trace $@ $^

p293e_n16-libpd p293e_n16-pdlang: golden/libpd/p293e_n16.out
	exact $@ $^
	trace $@ $^

p293f_n32-libpd p293f_n32-pdlang: golden/libpd/p293f_n32.out
	exact $@ $^
	trace $@ $^

p293g_n1_below_min_lag-libpd p293g_n1_below_min_lag-pdlang: golden/libpd/p293g_n1_below_min_lag.out
	exact $@ $^
	trace $@ $^

p293h_n8_near_min_lag-libpd p293h_n8_near_min_lag-pdlang: golden/libpd/p293h_n8_near_min_lag.out
	exact $@ $^
	trace $@ $^

p293i_n32_beyond_line-libpd p293i_n32_beyond_line-pdlang: golden/libpd/p293i_n32_beyond_line.out
	exact $@ $^
	trace $@ $^

p293j_n2_noise_src-libpd p293j_n2_noise_src-pdlang: golden/libpd/p293j_n2_noise_src.out
	exact $@ $^
	trace $@ $^

p293k_n4_negative_gain-libpd p293k_n4_negative_gain-pdlang: golden/libpd/p293k_n4_negative_gain.out
	exact $@ $^
	trace $@ $^

# p294: the same loop's variants: no `lop~`, the outlet taken from the `lop~`, host floats changing the delay and the
# cutoff / gain mid-run, a short delay, two sub-tick canvases, one beside a plain sub-patch, a signal delay time at
# `block~ 16`.
p294a_no_lop-libpd p294a_no_lop-pdlang: golden/libpd/p294a_no_lop.out
	exact $@ $^
	trace $@ $^

p294b_out_from_lop-libpd p294b_out_from_lop-pdlang: golden/libpd/p294b_out_from_lop.out
	exact $@ $^
	trace $@ $^

p294c_ms_changes-libpd p294c_ms_changes-pdlang: golden/libpd/p294c_ms_changes.out
	exact $@ $^
	trace $@ $^

p294d_cut_gain_change-libpd p294d_cut_gain_change-pdlang: golden/libpd/p294d_cut_gain_change.out
	exact $@ $^
	trace $@ $^

p294e_small_line-libpd p294e_small_line-pdlang: golden/libpd/p294e_small_line.out
	exact $@ $^
	trace $@ $^

p294f_two_canvases-libpd p294f_two_canvases-pdlang: golden/libpd/p294f_two_canvases.out
	exact $@ $^
	trace $@ $^

p294g_beside_plain_canvas-libpd p294g_beside_plain_canvas-pdlang: golden/libpd/p294g_beside_plain_canvas.out
	exact $@ $^
	trace $@ $^

p294h_n16_signal_ms-libpd p294h_n16_signal_ms-pdlang: golden/libpd/p294h_n16_signal_ms.out
	exact $@ $^
	trace $@ $^

# p315: what a reblocked canvas and a table take from load time: a nameless `floatatom` passing its float on to a
# block~'s `set`, two receives of one name (a block~ `set` and a `*~` right inlet), an array `resize`d at load (shrunk,
# grown, shrunk to 1 then grown, read by `tabreceive~` and written by `tabwrite~`, the compressor's Hann shape), a `set`
# into a named `nbx` (stored without output, then a bang; a run-time `set` between bangs). p315g_nbx_set_bang has a
# RECEIVE_ALL argument: without its exposed receives (`[r p315g-hsl]`, `[r p315g-n]`) the patch stays on the static
# loadbang schedule, which does not model the value computation.
p315a_atom_set_queue-libpd p315a_atom_set_queue-pdlang: golden/libpd/p315a_atom_set_queue.out
	exact $@ $^
	trace $@ $^

p315b_two_recv_static-libpd p315b_two_recv_static-pdlang: golden/libpd/p315b_two_recv_static.out
	exact $@ $^
	trace $@ $^

p315c_two_recv_queue-libpd p315c_two_recv_queue-pdlang: golden/libpd/p315c_two_recv_queue.out
	exact $@ $^
	trace $@ $^

p315d_resize_read_write-libpd p315d_resize_read_write-pdlang: golden/libpd/p315d_resize_read_write.out
	exact $@ $^
	trace $@ $^

p315e_resize_shrink-libpd p315e_resize_shrink-pdlang: golden/libpd/p315e_resize_shrink.out
	exact $@ $^
	trace $@ $^

p315f_resize_grow-libpd p315f_resize_grow-pdlang: golden/libpd/p315f_resize_grow.out
	exact $@ $^
	trace $@ $^

p315g_nbx_set_bang-libpd p315g_nbx_set_bang-pdlang: golden/libpd/p315g_nbx_set_bang.out
	exact $@ $^
	trace $@ $^

p315h_nbx_set_runtime-libpd p315h_nbx_set_runtime-pdlang: golden/libpd/p315h_nbx_set_runtime.out
	exact $@ $^
	trace $@ $^

p315i_hann_resize_region-libpd p315i_hann_resize_region-pdlang: golden/libpd/p315i_hann_resize_region.out
	exact $@ $^
	trace $@ $^

p315j_resize_shrink_grow-libpd p315j_resize_shrink_grow-pdlang: golden/libpd/p315j_resize_shrink_grow.out
	exact $@ $^
	trace $@ $^

# p333: a run-time-queue `snapshot~` beside an `env~` (printed independently, the dB bangs the snapshot, a metro tick and
# an env~ output at one logical time, two snapshots), and Pd's `until` on the queue: a count per metro tick, a counter
# across ticks, counts 0, -2 and 2.7, a run-time `random` count, a bang stopped through the right inlet, a body that
# allocates queue state.
p333a_snapenv-libpd p333a_snapenv-pdlang: golden/libpd/p333a_snapenv.out
	exact $@ $^
	trace $@ $^

p333b_envbang-libpd p333b_envbang-pdlang: golden/libpd/p333b_envbang.out
	exact $@ $^
	trace $@ $^

p333c_metroenv-libpd p333c_metroenv-pdlang: golden/libpd/p333c_metroenv.out
	exact $@ $^
	trace $@ $^

p333d_twosnap-libpd p333d_twosnap-pdlang: golden/libpd/p333d_twosnap.out
	exact $@ $^
	trace $@ $^

p333e_until_k-libpd p333e_until_k-pdlang: golden/libpd/p333e_until_k.out
	exact $@ $^
	trace $@ $^

p333f_until_counter-libpd p333f_until_counter-pdlang: golden/libpd/p333f_until_counter.out
	exact $@ $^
	trace $@ $^

p333g_until_zero-libpd p333g_until_zero-pdlang: golden/libpd/p333g_until_zero.out
	exact $@ $^
	trace $@ $^

p333h_until_rt-libpd p333h_until_rt-pdlang: golden/libpd/p333h_until_rt.out
	exact $@ $^
	trace $@ $^

p333i_until_bang-libpd p333i_until_bang-pdlang: golden/libpd/p333i_until_bang.out
	exact $@ $^
	trace $@ $^

p333j_until_random-libpd p333j_until_random-pdlang: golden/libpd/p333j_until_random.out
	exact $@ $^
	trace $@ $^

# p334: a `clip~` whose lower bound is above its upper one (Pd's `CLIP_DO` gives `hi` for a sample at or over `lo`,
# `src/d_math.c` 38-39): constant bounds, one argument (the upper bound 0), equal bounds, bounds set at load in either
# order, swapped by a metro counter, from the host into both or the upper one, in a `block~ 256` canvas.
p334a_order_const-libpd p334a_order_const-pdlang: golden/libpd/p334a_order_const.out
	exact $@ $^
	trace $@ $^

p334b_order_one_arg-libpd p334b_order_one_arg-pdlang: golden/libpd/p334b_order_one_arg.out
	exact $@ $^
	trace $@ $^

p334c_order_equal-libpd p334c_order_equal-pdlang: golden/libpd/p334c_order_equal.out
	exact $@ $^
	trace $@ $^

p334d_order_load-libpd p334d_order_load-pdlang: golden/libpd/p334d_order_load.out
	exact $@ $^
	trace $@ $^

p334e_order_lo_after_hi-libpd p334e_order_lo_after_hi-pdlang: golden/libpd/p334e_order_lo_after_hi.out
	exact $@ $^
	trace $@ $^

p334f_order_metro_swap-libpd p334f_order_metro_swap-pdlang: golden/libpd/p334f_order_metro_swap.out
	exact $@ $^
	trace $@ $^

p334g_order_host-libpd p334g_order_host-pdlang: golden/libpd/p334g_order_host.out
	exact $@ $^
	trace $@ $^

p334h_order_host_one-libpd p334h_order_host_one-pdlang: golden/libpd/p334h_order_host_one.out
	exact $@ $^
	trace $@ $^

p334i_order_region_const-libpd p334i_order_region_const-pdlang: golden/libpd/p334i_order_region_const.out
	exact $@ $^
	trace $@ $^

p334j_order_region_host-libpd p334j_order_region_host-pdlang: golden/libpd/p334j_order_region_host.out
	exact $@ $^
	trace $@ $^

# p336: Pd's `until` on the static loadbang schedule (no `[r pin]` and no timing class): counts 3, 0, -2 and 2.7,
# one-float lists, a count of 1000 and 4096, a bang stopped by `sel` on a counter, a stop before a new count, nested
# loops, a creation argument, a `spigot` in the body, a re-entered loop.
p336a_counts-libpd p336a_counts-pdlang: golden/libpd/p336a_counts.out
	exact $@ $^
	trace $@ $^

p336b_list-libpd p336b_list-pdlang: golden/libpd/p336b_list.out
	exact $@ $^
	trace $@ $^

p336c_k1000-libpd p336c_k1000-pdlang: golden/libpd/p336c_k1000.out
	exact $@ $^
	trace $@ $^

p336d_bangsel-libpd p336d_bangsel-pdlang: golden/libpd/p336d_bangsel.out
	exact $@ $^
	trace $@ $^

p336e_stopnew-libpd p336e_stopnew-pdlang: golden/libpd/p336e_stopnew.out
	exact $@ $^
	trace $@ $^

p336f_nested-libpd p336f_nested-pdlang: golden/libpd/p336f_nested.out
	exact $@ $^
	trace $@ $^

p336g_arg-libpd p336g_arg-pdlang: golden/libpd/p336g_arg.out
	exact $@ $^
	trace $@ $^

p336h_spigot-libpd p336h_spigot-pdlang: golden/libpd/p336h_spigot.out
	exact $@ $^
	trace $@ $^

p336i_k4096-libpd p336i_k4096-pdlang: golden/libpd/p336i_k4096.out
	exact $@ $^
	trace $@ $^

p336j_reenter-libpd p336j_reenter-pdlang: golden/libpd/p336j_reenter.out
	exact $@ $^
	trace $@ $^

# p343: `list append` / `split` / `trim` / `length` on the run-time queue, each driven by a `metro` counter: append of a
# float, a list and a message, split longer than, equal to and shorter than its point, trim to a selector, length of
# each shape, symbol creation atoms, constants into the right inlets at load, `[list]` and `[list split]` with no atom.
p343a_append-libpd p343a_append-pdlang: golden/libpd/p343a_append.out
	exact $@ $^
	trace $@ $^

p343b_split_long-libpd p343b_split_long-pdlang: golden/libpd/p343b_split_long.out
	exact $@ $^
	trace $@ $^

p343c_split_equal-libpd p343c_split_equal-pdlang: golden/libpd/p343c_split_equal.out
	exact $@ $^
	trace $@ $^

p343d_split_short-libpd p343d_split_short-pdlang: golden/libpd/p343d_split_short.out
	exact $@ $^
	trace $@ $^

p343e_trim-libpd p343e_trim-pdlang: golden/libpd/p343e_trim.out
	exact $@ $^
	trace $@ $^

p343f_length-libpd p343f_length-pdlang: golden/libpd/p343f_length.out
	exact $@ $^
	trace $@ $^

p343g_symarg-libpd p343g_symarg-pdlang: golden/libpd/p343g_symarg.out
	exact $@ $^
	trace $@ $^

p343h_right_load-libpd p343h_right_load-pdlang: golden/libpd/p343h_right_load.out
	exact $@ $^
	trace $@ $^

p343i_noargs-libpd p343i_noargs-pdlang: golden/libpd/p343i_noargs.out
	exact $@ $^
	trace $@ $^

# p291: `f` / `float` / `i` / `int` fed from `loadbang` that reach a signal object on the static loadbang schedule:
# `sig~`, `osc~` (frequency and phase), a `*~` right inlet, `line~`; a bang and a float, a creation argument (`i 2.7`
# truncates), a negative fraction through `int`.
p291a_f_sig-libpd p291a_f_sig-pdlang: golden/libpd/p291a_f_sig.out
	exact $@ $^
	trace $@ $^

p291b_float_sig-libpd p291b_float_sig-pdlang: golden/libpd/p291b_float_sig.out
	exact $@ $^
	trace $@ $^

p291c_i_sig-libpd p291c_i_sig-pdlang: golden/libpd/p291c_i_sig.out
	exact $@ $^
	trace $@ $^

p291d_int_sig_neg-libpd p291d_int_sig_neg-pdlang: golden/libpd/p291d_int_sig_neg.out
	exact $@ $^
	trace $@ $^

p291e_f_osc_left-libpd p291e_f_osc_left-pdlang: golden/libpd/p291e_f_osc_left.out
	exact $@ $^
	trace $@ $^

p291f_f_osc_right-libpd p291f_f_osc_right-pdlang: golden/libpd/p291f_f_osc_right.out
	exact $@ $^
	trace $@ $^

p291g_f_mul_right-libpd p291g_f_mul_right-pdlang: golden/libpd/p291g_f_mul_right.out
	exact $@ $^
	trace $@ $^

p291h_f_line-libpd p291h_f_line-pdlang: golden/libpd/p291h_f_line.out
	exact $@ $^
	trace $@ $^

p291i_f_arg_bang-libpd p291i_f_arg_bang-pdlang: golden/libpd/p291i_f_arg_bang.out
	exact $@ $^
	trace $@ $^

p291j_i_arg_bang-libpd p291j_i_arg_bang-pdlang: golden/libpd/p291j_i_arg_bang.out
	exact $@ $^
	trace $@ $^

# p292: the same classes' semantics there: a right-inlet float stores without output, a left float replaces the value,
# `[f]` / `[+ 1]` and `[i]` / `[+ 1]` counters, two messages into one box, `f` into `i`, one value to a signal object
# and two prints, a control binop between them, a negative zero through `i`, one `f` into two signal objects, an `[f 3]`
# nothing feeds.
p292a_right_then_bang-libpd p292a_right_then_bang-pdlang: golden/libpd/p292a_right_then_bang.out
	exact $@ $^
	trace $@ $^

p292b_left_replaces-libpd p292b_left_replaces-pdlang: golden/libpd/p292b_left_replaces.out
	exact $@ $^
	trace $@ $^

p292c_f_counter-libpd p292c_f_counter-pdlang: golden/libpd/p292c_f_counter.out
	exact $@ $^
	trace $@ $^

p292d_i_counter-libpd p292d_i_counter-pdlang: golden/libpd/p292d_i_counter.out
	exact $@ $^
	trace $@ $^

p292e_two_sends_fanout-libpd p292e_two_sends_fanout-pdlang: golden/libpd/p292e_two_sends_fanout.out
	exact $@ $^
	trace $@ $^

p292f_f_into_i-libpd p292f_f_into_i-pdlang: golden/libpd/p292f_f_into_i.out
	exact $@ $^
	trace $@ $^

p292g_f_sig_and_print-libpd p292g_f_sig_and_print-pdlang: golden/libpd/p292g_f_sig_and_print.out
	exact $@ $^
	trace $@ $^

p292h_binop_chain-libpd p292h_binop_chain-pdlang: golden/libpd/p292h_binop_chain.out
	exact $@ $^
	trace $@ $^

p292i_right_twice_bang_twice-libpd p292i_right_twice_bang_twice-pdlang: golden/libpd/p292i_right_twice_bang_twice.out
	exact $@ $^
	trace $@ $^

p292j_int_zero_neg-libpd p292j_int_zero_neg-pdlang: golden/libpd/p292j_int_zero_neg.out
	exact $@ $^
	trace $@ $^

p292k_f_fanout_two_signals-libpd p292k_f_fanout_two_signals-pdlang: golden/libpd/p292k_f_fanout_two_signals.out
	exact $@ $^
	trace $@ $^

p292l_unfed_f-libpd p292l_unfed_f-pdlang: golden/libpd/p292l_unfed_f.out
	exact $@ $^
	trace $@ $^

# The p291 / p292 patches hvcc builds, hvcc mode vs hvcc's own C (golden/hvcc/): audio `exact`, the trace line-exact,
# and `fma`, the fused multiply-add and fast-math bars, each also on wasm32 and thumbv7em (the derived rows;
# tests/README.md "The forms sig leg in the suite").
p291a_f_sig-hvcc: golden/hvcc/p291a_f_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291c_i_sig-hvcc: golden/hvcc/p291c_i_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291d_int_sig_neg-hvcc: golden/hvcc/p291d_int_sig_neg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291e_f_osc_left-hvcc: golden/hvcc/p291e_f_osc_left.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291f_f_osc_right-hvcc: golden/hvcc/p291f_f_osc_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291g_f_mul_right-hvcc: golden/hvcc/p291g_f_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291i_f_arg_bang-hvcc: golden/hvcc/p291i_f_arg_bang.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p291j_i_arg_bang-hvcc: golden/hvcc/p291j_i_arg_bang.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292a_right_then_bang-hvcc: golden/hvcc/p292a_right_then_bang.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292c_f_counter-hvcc: golden/hvcc/p292c_f_counter.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292d_i_counter-hvcc: golden/hvcc/p292d_i_counter.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292e_two_sends_fanout-hvcc: golden/hvcc/p292e_two_sends_fanout.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292h_binop_chain-hvcc: golden/hvcc/p292h_binop_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292j_int_zero_neg-hvcc: golden/hvcc/p292j_int_zero_neg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p292l_unfed_f-hvcc: golden/hvcc/p292l_unfed_f.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# p295: `sel` / `select`, `route`, `spigot` and `moses` fed from `loadbang` that reach a signal object on the static
# loadbang schedule: `sig~`, an `osc~` inlet, a `*~` right inlet; matching and rejected floats, the thresholds.
p295a_sel_match_sig-libpd p295a_sel_match_sig-pdlang: golden/libpd/p295a_sel_match_sig.out
	exact $@ $^
	trace $@ $^

p295b_sel_reject_sig-libpd p295b_sel_reject_sig-pdlang: golden/libpd/p295b_sel_reject_sig.out
	exact $@ $^
	trace $@ $^

p295c_select_reject_osc-libpd p295c_select_reject_osc-pdlang: golden/libpd/p295c_select_reject_osc.out
	exact $@ $^
	trace $@ $^

p295d_route_match_osc_phase-libpd p295d_route_match_osc_phase-pdlang: golden/libpd/p295d_route_match_osc_phase.out
	exact $@ $^
	trace $@ $^

p295e_route_list_rest_osc-libpd p295e_route_list_rest_osc-pdlang: golden/libpd/p295e_route_list_rest_osc.out
	exact $@ $^
	trace $@ $^

p295f_route_reject_sig-libpd p295f_route_reject_sig-pdlang: golden/libpd/p295f_route_reject_sig.out
	exact $@ $^
	trace $@ $^

p295g_spigot_open_mul_right-libpd p295g_spigot_open_mul_right-pdlang: golden/libpd/p295g_spigot_open_mul_right.out
	exact $@ $^
	trace $@ $^

p295h_spigot_closed_sig-libpd p295h_spigot_closed_sig-pdlang: golden/libpd/p295h_spigot_closed_sig.out
	exact $@ $^
	trace $@ $^

p295i_moses_below_sig-libpd p295i_moses_below_sig-pdlang: golden/libpd/p295i_moses_below_sig.out
	exact $@ $^
	trace $@ $^

p295j_moses_above_osc-libpd p295j_moses_above_osc-pdlang: golden/libpd/p295j_moses_above_osc.out
	exact $@ $^
	trace $@ $^

p295k_moses_at_threshold-libpd p295k_moses_at_threshold-pdlang: golden/libpd/p295k_moses_at_threshold.out
	exact $@ $^
	trace $@ $^

# p296: the same classes' semantics there: a right inlet that sets the case, opens the gate or moves the threshold,
# several cases, `sel 0` and -0, a fan-out of two classes, a list into a two-case `route`, a bang `route` rejects, a
# chain through `f`, `moses`, `sel` and `spigot`.
p296a_sel_right_inlet_sets_case-libpd p296a_sel_right_inlet_sets_case-pdlang: golden/libpd/p296a_sel_right_inlet_sets_case.out
	exact $@ $^
	trace $@ $^

p296b_route_right_inlet_sets_case-libpd p296b_route_right_inlet_sets_case-pdlang: golden/libpd/p296b_route_right_inlet_sets_case.out
	exact $@ $^
	trace $@ $^

p296c_sel_cases_middle-libpd p296c_sel_cases_middle-pdlang: golden/libpd/p296c_sel_cases_middle.out
	exact $@ $^
	trace $@ $^

p296d_sel_cases_reject-libpd p296d_sel_cases_reject-pdlang: golden/libpd/p296d_sel_cases_reject.out
	exact $@ $^
	trace $@ $^

p296e_spigot_right_inlet_opens-libpd p296e_spigot_right_inlet_opens-pdlang: golden/libpd/p296e_spigot_right_inlet_opens.out
	exact $@ $^
	trace $@ $^

p296f_spigot_open_pass_close_block-libpd p296f_spigot_open_pass_close_block-pdlang: golden/libpd/p296f_spigot_open_pass_close_block.out
	exact $@ $^
	trace $@ $^

p296g_moses_right_inlet-libpd p296g_moses_right_inlet-pdlang: golden/libpd/p296g_moses_right_inlet.out
	exact $@ $^
	trace $@ $^

p296h_sel_zero_matches_minus_zero-libpd p296h_sel_zero_matches_minus_zero-pdlang: golden/libpd/p296h_sel_zero_matches_minus_zero.out
	exact $@ $^
	trace $@ $^

p296i_fanout_two_classes_one_sig-libpd p296i_fanout_two_classes_one_sig-pdlang: golden/libpd/p296i_fanout_two_classes_one_sig.out
	exact $@ $^
	trace $@ $^

p296j_route_two_cases_list-libpd p296j_route_two_cases_list-pdlang: golden/libpd/p296j_route_two_cases_list.out
	exact $@ $^
	trace $@ $^

p296k_route_bang_rejects-libpd p296k_route_bang_rejects-pdlang: golden/libpd/p296k_route_bang_rejects.out
	exact $@ $^
	trace $@ $^

p296l_chain_f_moses_sel_spigot-libpd p296l_chain_f_moses_sel_spigot-pdlang: golden/libpd/p296l_chain_f_moses_sel_spigot.out
	exact $@ $^
	trace $@ $^

# The p295 / p296 patches hvcc builds, hvcc mode vs hvcc's own C, checked as the p291 / p292 hvcc rows are. hvcc's
# `sel` / `route` ignore their right inlet and match a float by its bits, so p296a, p296b and p296h take the reject
# outlet here and the case outlet in Pd.
p295a_sel_match_sig-hvcc: golden/hvcc/p295a_sel_match_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295b_sel_reject_sig-hvcc: golden/hvcc/p295b_sel_reject_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295c_select_reject_osc-hvcc: golden/hvcc/p295c_select_reject_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295d_route_match_osc_phase-hvcc: golden/hvcc/p295d_route_match_osc_phase.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295e_route_list_rest_osc-hvcc: golden/hvcc/p295e_route_list_rest_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295f_route_reject_sig-hvcc: golden/hvcc/p295f_route_reject_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295g_spigot_open_mul_right-hvcc: golden/hvcc/p295g_spigot_open_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295h_spigot_closed_sig-hvcc: golden/hvcc/p295h_spigot_closed_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295i_moses_below_sig-hvcc: golden/hvcc/p295i_moses_below_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295j_moses_above_osc-hvcc: golden/hvcc/p295j_moses_above_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p295k_moses_at_threshold-hvcc: golden/hvcc/p295k_moses_at_threshold.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296a_sel_right_inlet_sets_case-hvcc: golden/hvcc/p296a_sel_right_inlet_sets_case.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296b_route_right_inlet_sets_case-hvcc: golden/hvcc/p296b_route_right_inlet_sets_case.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296c_sel_cases_middle-hvcc: golden/hvcc/p296c_sel_cases_middle.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296d_sel_cases_reject-hvcc: golden/hvcc/p296d_sel_cases_reject.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296e_spigot_right_inlet_opens-hvcc: golden/hvcc/p296e_spigot_right_inlet_opens.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296f_spigot_open_pass_close_block-hvcc: golden/hvcc/p296f_spigot_open_pass_close_block.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296g_moses_right_inlet-hvcc: golden/hvcc/p296g_moses_right_inlet.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296h_sel_zero_matches_minus_zero-hvcc: golden/hvcc/p296h_sel_zero_matches_minus_zero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296i_fanout_two_classes_one_sig-hvcc: golden/hvcc/p296i_fanout_two_classes_one_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296j_route_two_cases_list-hvcc: golden/hvcc/p296j_route_two_cases_list.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296k_route_bang_rejects-hvcc: golden/hvcc/p296k_route_bang_rejects.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p296l_chain_f_moses_sel_spigot-hvcc: golden/hvcc/p296l_chain_f_moses_sel_spigot.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# p302: `clip`, `mtof`, `ftom`, `dbtopow`, `dbtorms`, `powtodb`, `rmstodb`, `change` and `swap` fed from `loadbang` that
# reach a signal object on the static loadbang schedule: `sig~`, an `osc~` frequency, a `*~` right inlet.
p302a_clip_hi_sig-libpd p302a_clip_hi_sig-pdlang: golden/libpd/p302a_clip_hi_sig.out
	exact $@ $^
	trace $@ $^

p302b_clip_lo_osc-libpd p302b_clip_lo_osc-pdlang: golden/libpd/p302b_clip_lo_osc.out
	exact $@ $^
	trace $@ $^

p302c_clip_pass_mul_right-libpd p302c_clip_pass_mul_right-pdlang: golden/libpd/p302c_clip_pass_mul_right.out
	exact $@ $^
	trace $@ $^

p302d_mtof_osc-libpd p302d_mtof_osc-pdlang: golden/libpd/p302d_mtof_osc.out
	exact $@ $^
	trace $@ $^

p302e_mtof_floor_sig-libpd p302e_mtof_floor_sig-pdlang: golden/libpd/p302e_mtof_floor_sig.out
	exact $@ $^
	trace $@ $^

p302f_mtof_fraction_mul_right-libpd p302f_mtof_fraction_mul_right-pdlang: golden/libpd/p302f_mtof_fraction_mul_right.out
	exact $@ $^
	trace $@ $^

p302g_ftom_sig-libpd p302g_ftom_sig-pdlang: golden/libpd/p302g_ftom_sig.out
	exact $@ $^
	trace $@ $^

p302h_ftom_osc-libpd p302h_ftom_osc-pdlang: golden/libpd/p302h_ftom_osc.out
	exact $@ $^
	trace $@ $^

p302i_dbtorms_mul_right-libpd p302i_dbtorms_mul_right-pdlang: golden/libpd/p302i_dbtorms_mul_right.out
	exact $@ $^
	trace $@ $^

p302j_rmstodb_sig-libpd p302j_rmstodb_sig-pdlang: golden/libpd/p302j_rmstodb_sig.out
	exact $@ $^
	trace $@ $^

p302k_dbtopow_mul_right-libpd p302k_dbtopow_mul_right-pdlang: golden/libpd/p302k_dbtopow_mul_right.out
	exact $@ $^
	trace $@ $^

p302l_powtodb_osc-libpd p302l_powtodb_osc-pdlang: golden/libpd/p302l_powtodb_osc.out
	exact $@ $^
	trace $@ $^

p302m_change_sig-libpd p302m_change_sig-pdlang: golden/libpd/p302m_change_sig.out
	exact $@ $^
	trace $@ $^

p302n_change_osc-libpd p302n_change_osc-pdlang: golden/libpd/p302n_change_osc.out
	exact $@ $^
	trace $@ $^

p302o_swap_left_osc-libpd p302o_swap_left_osc-pdlang: golden/libpd/p302o_swap_left_osc.out
	exact $@ $^
	trace $@ $^

p302p_swap_right_mul_right-libpd p302p_swap_right_mul_right-pdlang: golden/libpd/p302p_swap_right_mul_right.out
	exact $@ $^
	trace $@ $^

# p303: the same classes' semantics there: `clip` with lo above hi, its right inlets and a bang, the acoustics clamps
# and floors, round trips, `change` dropping a repeat and a bang, `swap`'s right inlet and a bang, a chain of the
# classes and a fan-out of two into one `sig~`.
p303a_clip_lo_above_hi_sig-libpd p303a_clip_lo_above_hi_sig-pdlang: golden/libpd/p303a_clip_lo_above_hi_sig.out
	exact $@ $^
	trace $@ $^

p303b_clip_right_inlets_then_bang-libpd p303b_clip_right_inlets_then_bang-pdlang: golden/libpd/p303b_clip_right_inlets_then_bang.out
	exact $@ $^
	trace $@ $^

p303c_clip_bang_repeats_stored-libpd p303c_clip_bang_repeats_stored-pdlang: golden/libpd/p303c_clip_bang_repeats_stored.out
	exact $@ $^
	trace $@ $^

p303d_mtof_clamp_ftom_sig-libpd p303d_mtof_clamp_ftom_sig-pdlang: golden/libpd/p303d_mtof_clamp_ftom_sig.out
	exact $@ $^
	trace $@ $^

p303e_ftom_negative_floor-libpd p303e_ftom_negative_floor-pdlang: golden/libpd/p303e_ftom_negative_floor.out
	exact $@ $^
	trace $@ $^

p303f_rmstodb_powtodb_floor-libpd p303f_rmstodb_powtodb_floor-pdlang: golden/libpd/p303f_rmstodb_powtodb_floor.out
	exact $@ $^
	trace $@ $^

p303g_dbtorms_clamp_rmstodb-libpd p303g_dbtorms_clamp_rmstodb-pdlang: golden/libpd/p303g_dbtorms_clamp_rmstodb.out
	exact $@ $^
	trace $@ $^

p303h_dbtopow_dbtorms_floor-libpd p303h_dbtopow_dbtorms_floor-pdlang: golden/libpd/p303h_dbtopow_dbtorms_floor.out
	exact $@ $^
	trace $@ $^

p303i_dbtopow_round_trip-libpd p303i_dbtopow_round_trip-pdlang: golden/libpd/p303i_dbtopow_round_trip.out
	exact $@ $^
	trace $@ $^

p303j_change_drops_repeat-libpd p303j_change_drops_repeat-pdlang: golden/libpd/p303j_change_drops_repeat.out
	exact $@ $^
	trace $@ $^

p303k_change_bang_outputs_stored-libpd p303k_change_bang_outputs_stored-pdlang: golden/libpd/p303k_change_bang_outputs_stored.out
	exact $@ $^
	trace $@ $^

p303l_change_arg_drops_equal-libpd p303l_change_arg_drops_equal-pdlang: golden/libpd/p303l_change_arg_drops_equal.out
	exact $@ $^
	trace $@ $^

p303m_swap_right_then_bang-libpd p303m_swap_right_then_bang-pdlang: golden/libpd/p303m_swap_right_then_bang.out
	exact $@ $^
	trace $@ $^

p303n_swap_bang_first-libpd p303n_swap_bang_first-pdlang: golden/libpd/p303n_swap_bang_first.out
	exact $@ $^
	trace $@ $^

p303o_chain_clip_mtof_change_swap-libpd p303o_chain_clip_mtof_change_swap-pdlang: golden/libpd/p303o_chain_clip_mtof_change_swap.out
	exact $@ $^
	trace $@ $^

p303p_fanout_clip_mtof_one_sig-libpd p303p_fanout_clip_mtof_one_sig-pdlang: golden/libpd/p303p_fanout_clip_mtof_one_sig.out
	exact $@ $^
	trace $@ $^

# The p302 / p303 patches hvcc builds, hvcc mode vs hvcc's own C, checked as the p291 / p292 hvcc rows are. p303d has
# no hvcc row: hvcc's `mtof` (libs/pd/mtof.pd) has no clamp, so `mtof 1600` overflows to inf there and the render is
# non-finite (Pd clamps at 1499).
p302a_clip_hi_sig-hvcc: golden/hvcc/p302a_clip_hi_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302b_clip_lo_osc-hvcc: golden/hvcc/p302b_clip_lo_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302c_clip_pass_mul_right-hvcc: golden/hvcc/p302c_clip_pass_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302d_mtof_osc-hvcc: golden/hvcc/p302d_mtof_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302e_mtof_floor_sig-hvcc: golden/hvcc/p302e_mtof_floor_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302f_mtof_fraction_mul_right-hvcc: golden/hvcc/p302f_mtof_fraction_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302g_ftom_sig-hvcc: golden/hvcc/p302g_ftom_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302h_ftom_osc-hvcc: golden/hvcc/p302h_ftom_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302i_dbtorms_mul_right-hvcc: golden/hvcc/p302i_dbtorms_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302j_rmstodb_sig-hvcc: golden/hvcc/p302j_rmstodb_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302k_dbtopow_mul_right-hvcc: golden/hvcc/p302k_dbtopow_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302l_powtodb_osc-hvcc: golden/hvcc/p302l_powtodb_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302m_change_sig-hvcc: golden/hvcc/p302m_change_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302n_change_osc-hvcc: golden/hvcc/p302n_change_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302o_swap_left_osc-hvcc: golden/hvcc/p302o_swap_left_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p302p_swap_right_mul_right-hvcc: golden/hvcc/p302p_swap_right_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303a_clip_lo_above_hi_sig-hvcc: golden/hvcc/p303a_clip_lo_above_hi_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303b_clip_right_inlets_then_bang-hvcc: golden/hvcc/p303b_clip_right_inlets_then_bang.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303c_clip_bang_repeats_stored-hvcc: golden/hvcc/p303c_clip_bang_repeats_stored.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303e_ftom_negative_floor-hvcc: golden/hvcc/p303e_ftom_negative_floor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303f_rmstodb_powtodb_floor-hvcc: golden/hvcc/p303f_rmstodb_powtodb_floor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303g_dbtorms_clamp_rmstodb-hvcc: golden/hvcc/p303g_dbtorms_clamp_rmstodb.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303h_dbtopow_dbtorms_floor-hvcc: golden/hvcc/p303h_dbtopow_dbtorms_floor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303i_dbtopow_round_trip-hvcc: golden/hvcc/p303i_dbtopow_round_trip.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303j_change_drops_repeat-hvcc: golden/hvcc/p303j_change_drops_repeat.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303k_change_bang_outputs_stored-hvcc: golden/hvcc/p303k_change_bang_outputs_stored.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303l_change_arg_drops_equal-hvcc: golden/hvcc/p303l_change_arg_drops_equal.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303m_swap_right_then_bang-hvcc: golden/hvcc/p303m_swap_right_then_bang.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303n_swap_bang_first-hvcc: golden/hvcc/p303n_swap_bang_first.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303o_chain_clip_mtof_change_swap-hvcc: golden/hvcc/p303o_chain_clip_mtof_change_swap.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p303p_fanout_clip_mtof_one_sig-hvcc: golden/hvcc/p303p_fanout_clip_mtof_one_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# p306: extra words after a send / receive name, which Pd never reads and the pd modes drop with an `extra-arguments`
# warning: `s` / `send` / `r` / `receive` on the static schedule and on the run-time queue (a `del`, a `metro` counter),
# beside an `@hv_param` receive, and the signal buses `throw~` / `r~` / `receive~`. p306e_queue_del_s_extra_word_osc
# has a RECEIVE_ALL argument: its idle `[r pin]` only when exposed sends the patch to the run-time queue; the default
# build refuses a control send reached from a scheduled `del` bang.
p306a_s_extra_word_osc-libpd p306a_s_extra_word_osc-pdlang: golden/libpd/p306a_s_extra_word_osc.out
	exact $@ $^
	trace $@ $^

p306b_send_two_extra_words_osc-libpd p306b_send_two_extra_words_osc-pdlang: golden/libpd/p306b_send_two_extra_words_osc.out
	exact $@ $^
	trace $@ $^

p306c_r_extra_word_osc-libpd p306c_r_extra_word_osc-pdlang: golden/libpd/p306c_r_extra_word_osc.out
	exact $@ $^
	trace $@ $^

p306d_both_extra_words_mul_right-libpd p306d_both_extra_words_mul_right-pdlang: golden/libpd/p306d_both_extra_words_mul_right.out
	exact $@ $^
	trace $@ $^

p306e_queue_del_s_extra_word_osc-libpd p306e_queue_del_s_extra_word_osc-pdlang: golden/libpd/p306e_queue_del_s_extra_word_osc.out
	exact $@ $^
	trace $@ $^

p306f_queue_metro_counter_s_extra_word-libpd p306f_queue_metro_counter_s_extra_word-pdlang: golden/libpd/p306f_queue_metro_counter_s_extra_word.out
	exact $@ $^
	trace $@ $^

p306g_extra_word_beside_hv_param-libpd p306g_extra_word_beside_hv_param-pdlang: golden/libpd/p306g_extra_word_beside_hv_param.out
	exact $@ $^
	trace $@ $^

p306h_throw_extra_word-libpd p306h_throw_extra_word-pdlang: golden/libpd/p306h_throw_extra_word.out
	exact $@ $^
	trace $@ $^

p306i_r_tilde_extra_word-libpd p306i_r_tilde_extra_word-pdlang: golden/libpd/p306i_r_tilde_extra_word.out
	exact $@ $^
	trace $@ $^

p306j_receive_tilde_extra_words_beside_s-libpd p306j_receive_tilde_extra_words_beside_s-pdlang: golden/libpd/p306j_receive_tilde_extra_words_beside_s.out
	exact $@ $^
	trace $@ $^

# p308: an unconnected, unnamed box with no effect without input beside a tone (`openpanel`, `key`, `pdcontrol`, `env~`,
# `vu`, `hdl`, `nbx`, a Pd 0.56 `floatatom`, `print~`, `sigmund~`; beside the run-time queue too): the pd modes drop one
# pdlang does not lower with a `dropped-box` warning.
p308a_openpanel-libpd p308a_openpanel-pdlang: golden/libpd/p308a_openpanel.out
	exact $@ $^
	trace $@ $^

p308b_key-libpd p308b_key-pdlang: golden/libpd/p308b_key.out
	exact $@ $^
	trace $@ $^

p308c_pdcontrol-libpd p308c_pdcontrol-pdlang: golden/libpd/p308c_pdcontrol.out
	exact $@ $^
	trace $@ $^

p308d_env-libpd p308d_env-pdlang: golden/libpd/p308d_env.out
	exact $@ $^
	trace $@ $^

p308e_vu-libpd p308e_vu-pdlang: golden/libpd/p308e_vu.out
	exact $@ $^
	trace $@ $^

p308f_hdl-libpd p308f_hdl-pdlang: golden/libpd/p308f_hdl.out
	exact $@ $^
	trace $@ $^

p308g_nbx-libpd p308g_nbx-pdlang: golden/libpd/p308g_nbx.out
	exact $@ $^
	trace $@ $^

p308h_floatatom-libpd p308h_floatatom-pdlang: golden/libpd/p308h_floatatom.out
	exact $@ $^
	trace $@ $^

p308i_print_tilde-libpd p308i_print_tilde-pdlang: golden/libpd/p308i_print_tilde.out
	exact $@ $^
	trace $@ $^

p308j_sigmund-libpd p308j_sigmund-pdlang: golden/libpd/p308j_sigmund.out
	exact $@ $^
	trace $@ $^

p308k_queue_beside_env_and_openpanel-libpd p308k_queue_beside_env_and_openpanel-pdlang: golden/libpd/p308k_queue_beside_env_and_openpanel.out
	exact $@ $^
	trace $@ $^

p308l_listbox-libpd p308l_listbox-pdlang: golden/libpd/p308l_listbox.out
	exact $@ $^
	trace $@ $^

# p310: a value GUI whose receive name has no in-patch sender fed by the host (patches/<patch>.events: `floatatom` with
# and without limits and with a send name, `tgl` 0 / 1 / a nonzero value / a bang, `bng` a bang and a float) driving a
# signal object; a `symbolatom` / `listbox` whose receive never fires (no events: the host sends no symbol or list).
p310a_floatatom_osc-libpd p310a_floatatom_osc-pdlang: golden/libpd/p310a_floatatom_osc.out
	exact $@ $^
	trace $@ $^

p310b_floatatom_limits-libpd p310b_floatatom_limits-pdlang: golden/libpd/p310b_floatatom_limits.out
	exact $@ $^
	trace $@ $^

p310c_tgl_on_off-libpd p310c_tgl_on_off-pdlang: golden/libpd/p310c_tgl_on_off.out
	exact $@ $^
	trace $@ $^

p310d_tgl_float_value-libpd p310d_tgl_float_value-pdlang: golden/libpd/p310d_tgl_float_value.out
	exact $@ $^
	trace $@ $^

p310e_tgl_bang_nonzero-libpd p310e_tgl_bang_nonzero-pdlang: golden/libpd/p310e_tgl_bang_nonzero.out
	exact $@ $^
	trace $@ $^

p310f_bng_bang-libpd p310f_bng_bang-pdlang: golden/libpd/p310f_bng_bang.out
	exact $@ $^
	trace $@ $^

p310g_bng_float-libpd p310g_bng_float-pdlang: golden/libpd/p310g_bng_float.out
	exact $@ $^
	trace $@ $^

p310h_symbolatom_print-libpd p310h_symbolatom_print-pdlang: golden/libpd/p310h_symbolatom_print.out
	exact $@ $^
	trace $@ $^

p310i_listbox_print-libpd p310i_listbox_print-pdlang: golden/libpd/p310i_listbox_print.out
	exact $@ $^
	trace $@ $^

p310j_floatatom_send_name-libpd p310j_floatatom_send_name-pdlang: golden/libpd/p310j_floatatom_send_name.out
	exact $@ $^
	trace $@ $^

# p312: a chain that never sends on a headless device (an unfed `hsl` / `bng` / message box, `openpanel`, `key`; Pd's
# extra/output~.pd `pd color` verbatim) or a display chain (`env~` only displayed) holding a box pdlang does not lower,
# beside a tone: the pd modes drop it with a `never-fires` / `display-chain` warning; an init-set `hsl` and a box with a
# live input as well stay.
p312a_hsl_chain_listbox-libpd p312a_hsl_chain_listbox-pdlang: golden/libpd/p312a_hsl_chain_listbox.out
	exact $@ $^
	trace $@ $^

p312b_msg_chain_listbox-libpd p312b_msg_chain_listbox-pdlang: golden/libpd/p312b_msg_chain_listbox.out
	exact $@ $^
	trace $@ $^

p312c_env_display-libpd p312c_env_display-pdlang: golden/libpd/p312c_env_display.out
	exact $@ $^
	trace $@ $^

p312d_openpanel_and_key-libpd p312d_openpanel_and_key-pdlang: golden/libpd/p312d_openpanel_and_key.out
	exact $@ $^
	trace $@ $^

p312e_output_pd_color-libpd p312e_output_pd_color-pdlang: golden/libpd/p312e_output_pd_color.out
	exact $@ $^
	trace $@ $^

p312f_hsl_init_stays-libpd p312f_hsl_init_stays-pdlang: golden/libpd/p312f_hsl_init_stays.out
	exact $@ $^
	trace $@ $^

p312g_live_and_dead_fan_in-libpd p312g_live_and_dead_fan_in-pdlang: golden/libpd/p312g_live_and_dead_fan_in.out
	exact $@ $^
	trace $@ $^

p312h_openpanel_fed-libpd p312h_openpanel_fed-pdlang: golden/libpd/p312h_openpanel_fed.out
	exact $@ $^
	trace $@ $^

p312i_env_display_chain-libpd p312i_env_display_chain-pdlang: golden/libpd/p312i_env_display_chain.out
	exact $@ $^
	trace $@ $^

p312j_dead_send-libpd p312j_dead_send-pdlang: golden/libpd/p312j_dead_send.out
	exact $@ $^
	trace $@ $^

# p314: `pack` / `unpack` with float slots fed from `loadbang` that reach a signal object on the static loadbang
# schedule: unpack's right-to-left outlets, a truncated and a short list, pack's right inlets, a bang, a spread list,
# the default slots, chains through both into `sig~`, an `osc~` frequency, a `*~` right inlet; `pack 0 50` into `line~`
# (the run-time queue's). Their hvcc-mode rows follow the p314 rows below.
p314a_unpack_right_sig-libpd p314a_unpack_right_sig-pdlang: golden/libpd/p314a_unpack_right_sig.out
	exact $@ $^
	trace $@ $^

p314b_unpack_left_osc-libpd p314b_unpack_left_osc-pdlang: golden/libpd/p314b_unpack_left_osc.out
	exact $@ $^
	trace $@ $^

p314c_unpack_mul_right-libpd p314c_unpack_mul_right-pdlang: golden/libpd/p314c_unpack_mul_right.out
	exact $@ $^
	trace $@ $^

p314d_unpack_order_into_plus-libpd p314d_unpack_order_into_plus-pdlang: golden/libpd/p314d_unpack_order_into_plus.out
	exact $@ $^
	trace $@ $^

p314e_unpack_order_last_wins-libpd p314e_unpack_order_last_wins-pdlang: golden/libpd/p314e_unpack_order_last_wins.out
	exact $@ $^
	trace $@ $^

p314f_unpack_float-libpd p314f_unpack_float-pdlang: golden/libpd/p314f_unpack_float.out
	exact $@ $^
	trace $@ $^

p314g_unpack_long_list_truncated-libpd p314g_unpack_long_list_truncated-pdlang: golden/libpd/p314g_unpack_long_list_truncated.out
	exact $@ $^
	trace $@ $^

p314h_unpack_short_list_right_silent-libpd p314h_unpack_short_list_right_silent-pdlang: golden/libpd/p314h_unpack_short_list_right_silent.out
	exact $@ $^
	trace $@ $^

p314i_pack_right_then_left_sig-libpd p314i_pack_right_then_left_sig-pdlang: golden/libpd/p314i_pack_right_then_left_sig.out
	exact $@ $^
	trace $@ $^

p314j_pack_unpack_osc-libpd p314j_pack_unpack_osc-pdlang: golden/libpd/p314j_pack_unpack_osc.out
	exact $@ $^
	trace $@ $^

p314k_pack_bang_outputs_stored-libpd p314k_pack_bang_outputs_stored-pdlang: golden/libpd/p314k_pack_bang_outputs_stored.out
	exact $@ $^
	trace $@ $^

p314l_pack_list_spreads-libpd p314l_pack_list_spreads-pdlang: golden/libpd/p314l_pack_list_spreads.out
	exact $@ $^
	trace $@ $^

p314m_pack_default_two_slots-libpd p314m_pack_default_two_slots-pdlang: golden/libpd/p314m_pack_default_two_slots.out
	exact $@ $^
	trace $@ $^

p314n_pack_long_list_truncated-libpd p314n_pack_long_list_truncated-pdlang: golden/libpd/p314n_pack_long_list_truncated.out
	exact $@ $^
	trace $@ $^

p314o_unpack_into_pack_order-libpd p314o_unpack_into_pack_order-pdlang: golden/libpd/p314o_unpack_into_pack_order.out
	exact $@ $^
	trace $@ $^

p314p_pack_line_ramp-libpd p314p_pack_line_ramp-pdlang: golden/libpd/p314p_pack_line_ramp.out
	exact $@ $^
	trace $@ $^

p314q_pack_unpack_sig_and_osc-libpd p314q_pack_unpack_sig_and_osc-pdlang: golden/libpd/p314q_pack_unpack_sig_and_osc.out
	exact $@ $^
	trace $@ $^

# The p314 patches, hvcc mode vs hvcc's own C, checked as the p291 / p292 hvcc rows are (hvcc's `unpack` fans out to
# its last `__slice` first, as Pd's outlets go right to left).
p314a_unpack_right_sig-hvcc: golden/hvcc/p314a_unpack_right_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314b_unpack_left_osc-hvcc: golden/hvcc/p314b_unpack_left_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314c_unpack_mul_right-hvcc: golden/hvcc/p314c_unpack_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314d_unpack_order_into_plus-hvcc: golden/hvcc/p314d_unpack_order_into_plus.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314e_unpack_order_last_wins-hvcc: golden/hvcc/p314e_unpack_order_last_wins.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314f_unpack_float-hvcc: golden/hvcc/p314f_unpack_float.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314g_unpack_long_list_truncated-hvcc: golden/hvcc/p314g_unpack_long_list_truncated.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314h_unpack_short_list_right_silent-hvcc: golden/hvcc/p314h_unpack_short_list_right_silent.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314i_pack_right_then_left_sig-hvcc: golden/hvcc/p314i_pack_right_then_left_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314j_pack_unpack_osc-hvcc: golden/hvcc/p314j_pack_unpack_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314k_pack_bang_outputs_stored-hvcc: golden/hvcc/p314k_pack_bang_outputs_stored.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314l_pack_list_spreads-hvcc: golden/hvcc/p314l_pack_list_spreads.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314m_pack_default_two_slots-hvcc: golden/hvcc/p314m_pack_default_two_slots.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314n_pack_long_list_truncated-hvcc: golden/hvcc/p314n_pack_long_list_truncated.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314o_unpack_into_pack_order-hvcc: golden/hvcc/p314o_unpack_into_pack_order.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314p_pack_line_ramp-hvcc: golden/hvcc/p314p_pack_line_ramp.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p314q_pack_unpack_sig_and_osc-hvcc: golden/hvcc/p314q_pack_unpack_sig_and_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# p316: `list append` / `prepend` / `split` / `trim` / `length` and `[list <float>...]` fed from `loadbang` that reach a
# signal object on the static loadbang schedule: Pd's creation arguments, the right inlets, split's three outlets (a
# shorter list, a negative point), the length of a bang, into `sig~`, an `osc~` frequency, a `*~` right inlet.
p316a_append_args_sig-libpd p316a_append_args_sig-pdlang: golden/libpd/p316a_append_args_sig.out
	exact $@ $^
	trace $@ $^

p316b_append_noarg_osc-libpd p316b_append_noarg_osc-pdlang: golden/libpd/p316b_append_noarg_osc.out
	exact $@ $^
	trace $@ $^

p316c_append_right_then_bang_mul-libpd p316c_append_right_then_bang_mul-pdlang: golden/libpd/p316c_append_right_then_bang_mul.out
	exact $@ $^
	trace $@ $^

p316d_prepend_args_sig-libpd p316d_prepend_args_sig-pdlang: golden/libpd/p316d_prepend_args_sig.out
	exact $@ $^
	trace $@ $^

p316e_prepend_right_osc-libpd p316e_prepend_right_osc-pdlang: golden/libpd/p316e_prepend_right_osc.out
	exact $@ $^
	trace $@ $^

p316f_split_head_sig-libpd p316f_split_head_sig-pdlang: golden/libpd/p316f_split_head_sig.out
	exact $@ $^
	trace $@ $^

p316g_split_tail_osc-libpd p316g_split_tail_osc-pdlang: golden/libpd/p316g_split_tail_osc.out
	exact $@ $^
	trace $@ $^

p316h_split_short_third_outlet-libpd p316h_split_short_third_outlet-pdlang: golden/libpd/p316h_split_short_third_outlet.out
	exact $@ $^
	trace $@ $^

p316i_split_right_inlet_point-libpd p316i_split_right_inlet_point-pdlang: golden/libpd/p316i_split_right_inlet_point.out
	exact $@ $^
	trace $@ $^

p316j_split_negative_point-libpd p316j_split_negative_point-pdlang: golden/libpd/p316j_split_negative_point.out
	exact $@ $^
	trace $@ $^

p316k_split_noarg_mul-libpd p316k_split_noarg_mul-pdlang: golden/libpd/p316k_split_noarg_mul.out
	exact $@ $^
	trace $@ $^

p316l_trim_sig-libpd p316l_trim_sig-pdlang: golden/libpd/p316l_trim_sig.out
	exact $@ $^
	trace $@ $^

p316m_length_osc-libpd p316m_length_osc-pdlang: golden/libpd/p316m_length_osc.out
	exact $@ $^
	trace $@ $^

p316n_length_bang_zero-libpd p316n_length_bang_zero-pdlang: golden/libpd/p316n_length_bang_zero.out
	exact $@ $^
	trace $@ $^

p316o_list_bare_sig-libpd p316o_list_bare_sig-pdlang: golden/libpd/p316o_list_bare_sig.out
	exact $@ $^
	trace $@ $^

p316p_list_bare_two_mul-libpd p316p_list_bare_two_mul-pdlang: golden/libpd/p316p_list_bare_two_mul.out
	exact $@ $^
	trace $@ $^

p316q_float_into_list_bare-libpd p316q_float_into_list_bare-pdlang: golden/libpd/p316q_float_into_list_bare.out
	exact $@ $^
	trace $@ $^

p316r_split_three_outlets-libpd p316r_split_three_outlets-pdlang: golden/libpd/p316r_split_three_outlets.out
	exact $@ $^
	trace $@ $^

p316s_list_chain_osc-libpd p316s_list_chain_osc-pdlang: golden/libpd/p316s_list_chain_osc.out
	exact $@ $^
	trace $@ $^

# The p316 patches hvcc compiles with Pd's meaning, hvcc mode vs hvcc's own C, checked as the p291 / p292 hvcc rows
# are; a creation argument, which hvcc drops, and a bang into `split` / `length` keep their refusals in hvcc mode.
p316b_append_noarg_osc-hvcc: golden/hvcc/p316b_append_noarg_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p316c_append_right_then_bang_mul-hvcc: golden/hvcc/p316c_append_right_then_bang_mul.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p316e_prepend_right_osc-hvcc: golden/hvcc/p316e_prepend_right_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p316k_split_noarg_mul-hvcc: golden/hvcc/p316k_split_noarg_mul.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p316l_trim_sig-hvcc: golden/hvcc/p316l_trim_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

p316m_length_osc-hvcc: golden/hvcc/p316m_length_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

# p322: a bare `osc~` (no creation argument): frequency 0 and phase 0 until a float sets it: unconnected (DC 1), set at
# load by a message, through `unpack`'s left outlet, a nameless `floatatom` or `[f]`, its phase only, both, two bare
# `osc~`s into one `+~`, and set by host floats into `[r freq]` (patches/<patch>.events) after or without a load-time
# value.
p322a_bare_unconnected_dc-libpd p322a_bare_unconnected_dc-pdlang: golden/libpd/p322a_bare_unconnected_dc.out
	exact $@ $^
	trace $@ $^

p322b_bare_msg_osc-libpd p322b_bare_msg_osc-pdlang: golden/libpd/p322b_bare_msg_osc.out
	exact $@ $^
	trace $@ $^

p322c_bare_unpack_osc-libpd p322c_bare_unpack_osc-pdlang: golden/libpd/p322c_bare_unpack_osc.out
	exact $@ $^
	trace $@ $^

p322d_bare_floatatom_osc-libpd p322d_bare_floatatom_osc-pdlang: golden/libpd/p322d_bare_floatatom_osc.out
	exact $@ $^
	trace $@ $^

p322e_bare_load_then_host-libpd p322e_bare_load_then_host-pdlang: golden/libpd/p322e_bare_load_then_host.out
	exact $@ $^
	trace $@ $^

p322f_bare_phase_dc-libpd p322f_bare_phase_dc-pdlang: golden/libpd/p322f_bare_phase_dc.out
	exact $@ $^
	trace $@ $^

p322g_bare_freq_and_phase-libpd p322g_bare_freq_and_phase-pdlang: golden/libpd/p322g_bare_freq_and_phase.out
	exact $@ $^
	trace $@ $^

p322h_two_bare_osc-libpd p322h_two_bare_osc-pdlang: golden/libpd/p322h_two_bare_osc.out
	exact $@ $^
	trace $@ $^

p322i_bare_host_only-libpd p322i_bare_host_only-pdlang: golden/libpd/p322i_bare_host_only.out
	exact $@ $^
	trace $@ $^

p322j_bare_f_store_osc-libpd p322j_bare_f_store_osc-pdlang: golden/libpd/p322j_bare_f_store_osc.out
	exact $@ $^
	trace $@ $^

# p324: `bp~` as Pd's sigbp: `noise~` / `osc~` sources at fc 100..15000 and q 3, 5, 30, no arguments, q 0 and negative,
# and a run-time centre frequency from `metro` / `random`, `line`, a list and the host (p324p_host.events).
p324a_n100_q3-libpd p324a_n100_q3-pdlang: golden/libpd/p324a_n100_q3.out
	exact $@ $^
	trace $@ $^

p324b_n1000_q3-libpd p324b_n1000_q3-pdlang: golden/libpd/p324b_n1000_q3.out
	exact $@ $^
	trace $@ $^

p324c_n3000_q3-libpd p324c_n3000_q3-pdlang: golden/libpd/p324c_n3000_q3.out
	exact $@ $^
	trace $@ $^

p324d_n6000_q3-libpd p324d_n6000_q3-pdlang: golden/libpd/p324d_n6000_q3.out
	exact $@ $^
	trace $@ $^

p324e_n10000_q3-libpd p324e_n10000_q3-pdlang: golden/libpd/p324e_n10000_q3.out
	exact $@ $^
	trace $@ $^

p324f_n10000_q30-libpd p324f_n10000_q30-pdlang: golden/libpd/p324f_n10000_q30.out
	exact $@ $^
	trace $@ $^

p324g_o1000_q5-libpd p324g_o1000_q5-pdlang: golden/libpd/p324g_o1000_q5.out
	exact $@ $^
	trace $@ $^

p324h_o10000_q3-libpd p324h_o10000_q3-pdlang: golden/libpd/p324h_o10000_q3.out
	exact $@ $^
	trace $@ $^

p324i_n15000_q3-libpd p324i_n15000_q3-pdlang: golden/libpd/p324i_n15000_q3.out
	exact $@ $^
	trace $@ $^

p324j_noargs-libpd p324j_noargs-pdlang: golden/libpd/p324j_noargs.out
	exact $@ $^
	trace $@ $^

p324k_q0-libpd p324k_q0-pdlang: golden/libpd/p324k_q0.out
	exact $@ $^
	trace $@ $^

p324l_qneg-libpd p324l_qneg-pdlang: golden/libpd/p324l_qneg.out
	exact $@ $^
	trace $@ $^

p324m_metro-libpd p324m_metro-pdlang: golden/libpd/p324m_metro.out
	exact $@ $^
	trace $@ $^

p324n_line-libpd p324n_line-pdlang: golden/libpd/p324n_line.out
	exact $@ $^
	trace $@ $^

p324o_list-libpd p324o_list-pdlang: golden/libpd/p324o_list.out
	exact $@ $^
	trace $@ $^

p324p_host-libpd p324p_host-pdlang: golden/libpd/p324p_host.out
	exact $@ $^
	trace $@ $^

# p330: the control boxes with no creation argument (Pd's `select_new` / `route_new`: a one-case box over the float 0,
# its right inlet the compared value; `unpack_new`: two float outlets): a bare `sel`, `select`, `route` and `unpack` fed
# at load and by host floats (patches/<patch>.events), a long and a float input to `unpack`, and each on the run-time
# queue from a `metro` counter.
p330a_sel-libpd p330a_sel-pdlang: golden/libpd/p330a_sel.out
	exact $@ $^
	trace $@ $^

p330b_sel_right-libpd p330b_sel_right-pdlang: golden/libpd/p330b_sel_right.out
	exact $@ $^
	trace $@ $^

p330c_select-libpd p330c_select-pdlang: golden/libpd/p330c_select.out
	exact $@ $^
	trace $@ $^

p330d_route-libpd p330d_route-pdlang: golden/libpd/p330d_route.out
	exact $@ $^
	trace $@ $^

p330f_unpack-libpd p330f_unpack-pdlang: golden/libpd/p330f_unpack.out
	exact $@ $^
	trace $@ $^

p330g_unpack_long-libpd p330g_unpack_long-pdlang: golden/libpd/p330g_unpack_long.out
	exact $@ $^
	trace $@ $^

p330h_unpack_float-libpd p330h_unpack_float-pdlang: golden/libpd/p330h_unpack_float.out
	exact $@ $^
	trace $@ $^

p330i_metro_sel-libpd p330i_metro_sel-pdlang: golden/libpd/p330i_metro_sel.out
	exact $@ $^
	trace $@ $^

p330j_metro_route-libpd p330j_metro_route-pdlang: golden/libpd/p330j_metro_route.out
	exact $@ $^
	trace $@ $^

p330k_metro_unpack-libpd p330k_metro_unpack-pdlang: golden/libpd/p330k_metro_unpack.out
	exact $@ $^
	trace $@ $^

# p332: a bang into `unpack` (Pd's empty list: nothing out), a one-case `route`'s float right inlet (it sets the case)
# and a host float through `[f]` into a one-case `sel` whose right inlet is connected, on the static schedule and on the
# run-time queue (host events into `[r pin]`, `[r go]`, `[r rset]`); a list `3 4` into `f`, `hsl`, `vsl`, `nbx`, `tgl`,
# `hradio` and a float atom (Pd outputs the first float alone).
p332a_unpack_bang-libpd p332a_unpack_bang-pdlang: golden/libpd/p332a_unpack_bang.out
	exact $@ $^
	trace $@ $^

p332b_unpack_bang_route-libpd p332b_unpack_bang_route-pdlang: golden/libpd/p332b_unpack_bang_route.out
	exact $@ $^
	trace $@ $^

p332c_unpack_bang_sel-libpd p332c_unpack_bang_sel-pdlang: golden/libpd/p332c_unpack_bang_sel.out
	exact $@ $^
	trace $@ $^

p332d_unpack_bang_q-libpd p332d_unpack_bang_q-pdlang: golden/libpd/p332d_unpack_bang_q.out
	exact $@ $^
	trace $@ $^

p332e_metro_unpack_bang-libpd p332e_metro_unpack_bang-pdlang: golden/libpd/p332e_metro_unpack_bang.out
	exact $@ $^
	trace $@ $^

p332f_route_right-libpd p332f_route_right-pdlang: golden/libpd/p332f_route_right.out
	exact $@ $^
	trace $@ $^

p332g_route_right_lift-libpd p332g_route_right_lift-pdlang: golden/libpd/p332g_route_right_lift.out
	exact $@ $^
	trace $@ $^

p332h_route_right_q-libpd p332h_route_right_q-pdlang: golden/libpd/p332h_route_right_q.out
	exact $@ $^
	trace $@ $^

p332i_route_right_host-libpd p332i_route_right_host-pdlang: golden/libpd/p332i_route_right_host.out
	exact $@ $^
	trace $@ $^

p332j_sel_right_before-libpd p332j_sel_right_before-pdlang: golden/libpd/p332j_sel_right_before.out
	exact $@ $^
	trace $@ $^

p332k_sel_right_after-libpd p332k_sel_right_after-pdlang: golden/libpd/p332k_sel_right_after.out
	exact $@ $^
	trace $@ $^

p332l_list_f-libpd p332l_list_f-pdlang: golden/libpd/p332l_list_f.out
	exact $@ $^
	trace $@ $^

p332m_list_hsl-libpd p332m_list_hsl-pdlang: golden/libpd/p332m_list_hsl.out
	exact $@ $^
	trace $@ $^

p332n_list_vsl-libpd p332n_list_vsl-pdlang: golden/libpd/p332n_list_vsl.out
	exact $@ $^
	trace $@ $^

p332o_list_nbx-libpd p332o_list_nbx-pdlang: golden/libpd/p332o_list_nbx.out
	exact $@ $^
	trace $@ $^

p332p_list_tgl-libpd p332p_list_tgl-pdlang: golden/libpd/p332p_list_tgl.out
	exact $@ $^
	trace $@ $^

p332q_list_hradio-libpd p332q_list_hradio-pdlang: golden/libpd/p332q_list_hradio.out
	exact $@ $^
	trace $@ $^

p332r_list_atom-libpd p332r_list_atom-pdlang: golden/libpd/p332r_list_atom.out
	exact $@ $^
	trace $@ $^

# p339: symbol values at load on the static schedule: `symbol` (a word, a `$0-` word, `set`, its right inlet, bare),
# `pack s s` / `pack 0 s` / an anything into pack, symbol and `set` message boxes, `t a b` / `t s b`, `$1` of a symbol,
# `list prepend` / `append` on a symbol, the corpus read chain.
p339a_symbol_word_bang-libpd p339a_symbol_word_bang-pdlang: golden/libpd/p339a_symbol_word_bang.out
	exact $@ $^
	trace $@ $^

p339b_symbol_dollar0_arg-libpd p339b_symbol_dollar0_arg-pdlang: golden/libpd/p339b_symbol_dollar0_arg.out
	exact $@ $^
	trace $@ $^

p339c_symbol_set_is_anything-libpd p339c_symbol_set_is_anything-pdlang: golden/libpd/p339c_symbol_set_is_anything.out
	exact $@ $^
	trace $@ $^

p339d_symbol_right_inlet-libpd p339d_symbol_right_inlet-pdlang: golden/libpd/p339d_symbol_right_inlet.out
	exact $@ $^
	trace $@ $^

p339e_symbol_bare_and_float-libpd p339e_symbol_bare_and_float-pdlang: golden/libpd/p339e_symbol_bare_and_float.out
	exact $@ $^
	trace $@ $^

p339f_pack_s_s-libpd p339f_pack_s_s-pdlang: golden/libpd/p339f_pack_s_s.out
	exact $@ $^
	trace $@ $^

p339g_pack_0_s-libpd p339g_pack_0_s-pdlang: golden/libpd/p339g_pack_0_s.out
	exact $@ $^
	trace $@ $^

p339h_symbol_message_and_anything-libpd p339h_symbol_message_and_anything-pdlang: golden/libpd/p339h_symbol_message_and_anything.out
	exact $@ $^
	trace $@ $^

p339i_set_then_bang-libpd p339i_set_then_bang-pdlang: golden/libpd/p339i_set_then_bang.out
	exact $@ $^
	trace $@ $^

p339j_trigger_a_b-libpd p339j_trigger_a_b-pdlang: golden/libpd/p339j_trigger_a_b.out
	exact $@ $^
	trace $@ $^

p339k_trigger_s_b-libpd p339k_trigger_s_b-pdlang: golden/libpd/p339k_trigger_s_b.out
	exact $@ $^
	trace $@ $^

p339l_dollar_from_symbol-libpd p339l_dollar_from_symbol-pdlang: golden/libpd/p339l_dollar_from_symbol.out
	exact $@ $^
	trace $@ $^

p339m_list_prepend_symbol-libpd p339m_list_prepend_symbol-pdlang: golden/libpd/p339m_list_prepend_symbol.out
	exact $@ $^
	trace $@ $^

p339n_list_append_symbol-libpd p339n_list_append_symbol-pdlang: golden/libpd/p339n_list_append_symbol.out
	exact $@ $^
	trace $@ $^

p339o_pack_anything-libpd p339o_pack_anything-pdlang: golden/libpd/p339o_pack_anything.out
	exact $@ $^
	trace $@ $^

p339p_read_message_chain-libpd p339p_read_message_chain-pdlang: golden/libpd/p339p_read_message_chain.out
	exact $@ $^
	trace $@ $^

# p340: a control float into a signal inlet with no signal there is the inlet's Pd scalar, from 0: `vcf~` inlets 0 / 1
# (not its creation argument), `samphold~` inlets 0 / 1, `bp~` inlet 0, each at load then from a `delay`, and from a
# `metro` on the run-time queue.
p340a_vcf0c-libpd p340a_vcf0c-pdlang: golden/libpd/p340a_vcf0c.out
	exact $@ $^
	trace $@ $^

p340b_vcf0m-libpd p340b_vcf0m-pdlang: golden/libpd/p340b_vcf0m.out
	exact $@ $^
	trace $@ $^

p340c_vcf1c-libpd p340c_vcf1c-pdlang: golden/libpd/p340c_vcf1c.out
	exact $@ $^
	trace $@ $^

p340d_vcf1m-libpd p340d_vcf1m-pdlang: golden/libpd/p340d_vcf1m.out
	exact $@ $^
	trace $@ $^

p340e_vcf1z-libpd p340e_vcf1z-pdlang: golden/libpd/p340e_vcf1z.out
	exact $@ $^
	trace $@ $^

p340f_sh0c-libpd p340f_sh0c-pdlang: golden/libpd/p340f_sh0c.out
	exact $@ $^
	trace $@ $^

p340g_sh0m-libpd p340g_sh0m-pdlang: golden/libpd/p340g_sh0m.out
	exact $@ $^
	trace $@ $^

p340h_sh1c-libpd p340h_sh1c-pdlang: golden/libpd/p340h_sh1c.out
	exact $@ $^
	trace $@ $^

p340i_sh1m-libpd p340i_sh1m-pdlang: golden/libpd/p340i_sh1m.out
	exact $@ $^
	trace $@ $^

p340j_bp0c-libpd p340j_bp0c-pdlang: golden/libpd/p340j_bp0c.out
	exact $@ $^
	trace $@ $^

p340k_bp0m-libpd p340k_bp0m-pdlang: golden/libpd/p340k_bp0m.out
	exact $@ $^
	trace $@ $^

# p342: `set` into a message box of floats on the run-time queue: one and two floats, the box's output into another box,
# the corpus clickstrings1 shapes into `line~`, a `set` at load before the first bang, several sets between bangs, one
# setter into two boxes.
p342a_set_one_float-libpd p342a_set_one_float-pdlang: golden/libpd/p342a_set_one_float.out
	exact $@ $^
	trace $@ $^

p342b_set_two_floats-libpd p342b_set_two_floats-pdlang: golden/libpd/p342b_set_two_floats.out
	exact $@ $^
	trace $@ $^

p342c_set_retriggers_box-libpd p342c_set_retriggers_box-pdlang: golden/libpd/p342c_set_retriggers_box.out
	exact $@ $^
	trace $@ $^

p342d_cs1_jump_and_ramp-libpd p342d_cs1_jump_and_ramp-pdlang: golden/libpd/p342d_cs1_jump_and_ramp.out
	exact $@ $^
	trace $@ $^

p342e_cs1_ramp_down-libpd p342e_cs1_ramp_down-pdlang: golden/libpd/p342e_cs1_ramp_down.out
	exact $@ $^
	trace $@ $^

p342f_set_before_first_bang-libpd p342f_set_before_first_bang-pdlang: golden/libpd/p342f_set_before_first_bang.out
	exact $@ $^
	trace $@ $^

p342g_sets_between_bangs-libpd p342g_sets_between_bangs-pdlang: golden/libpd/p342g_sets_between_bangs.out
	exact $@ $^
	trace $@ $^

p342h_set_two_boxes-libpd p342h_set_two_boxes-pdlang: golden/libpd/p342h_set_two_boxes.out
	exact $@ $^
	trace $@ $^

# p346: `max~` / `min~` and `expr~` max / min over a NaN (inf - inf) and signed zeros, as libpd's -ffast-math object
# computes them (two signals: inlet 0's value on a tie or a NaN; a scalar right operand); a `metro` prints each result's
# `snapshot~` (`-0`, `nan` exact in the trace).
p346a_max_nan_left-libpd p346a_max_nan_left-pdlang: golden/libpd/p346a_max_nan_left.out
	exact $@ $^
	trace $@ $^

p346b_max_zeros-libpd p346b_max_zeros-pdlang: golden/libpd/p346b_max_zeros.out
	exact $@ $^
	trace $@ $^

p346c_min_nan_left-libpd p346c_min_nan_left-pdlang: golden/libpd/p346c_min_nan_left.out
	exact $@ $^
	trace $@ $^

p346d_min_zeros-libpd p346d_min_zeros-pdlang: golden/libpd/p346d_min_zeros.out
	exact $@ $^
	trace $@ $^

p346e_max_arg_zeros-libpd p346e_max_arg_zeros-pdlang: golden/libpd/p346e_max_arg_zeros.out
	exact $@ $^
	trace $@ $^

p346f_min_arg_zeros-libpd p346f_min_arg_zeros-pdlang: golden/libpd/p346f_min_arg_zeros.out
	exact $@ $^
	trace $@ $^

p346g_arg_nan-libpd p346g_arg_nan-pdlang: golden/libpd/p346g_arg_nan.out
	exact $@ $^
	trace $@ $^

p346h_right_unconnected-libpd p346h_right_unconnected-pdlang: golden/libpd/p346h_right_unconnected.out
	exact $@ $^
	trace $@ $^

p346i_expr_sig-libpd p346i_expr_sig-pdlang: golden/libpd/p346i_expr_sig.out
	exact $@ $^
	trace $@ $^

p346j_expr_sig_rev-libpd p346j_expr_sig_rev-pdlang: golden/libpd/p346j_expr_sig_rev.out
	exact $@ $^
	trace $@ $^

p346k_expr_sig_const-libpd p346k_expr_sig_const-pdlang: golden/libpd/p346k_expr_sig_const.out
	exact $@ $^
	trace $@ $^

# p347: `pipe` / `makenote` with many messages pending at once (the run-time queue's timed pool), loadbang-driven, each
# output printed, beside a tone: a fan-out into `pipe 5`, messages a ms apart into `pipe 10` / `30` / `100`, more
# pending than hvcc's 8, `makenote`, a `flush` and a `clear` with messages pending.
p347a_r04-libpd p347a_r04-pdlang: golden/libpd/p347a_r04.out
	exact $@ $^
	trace $@ $^

p347b_pi18-libpd p347b_pi18-pdlang: golden/libpd/p347b_pi18.out
	exact $@ $^
	trace $@ $^

p347c_pi22-libpd p347c_pi22-pdlang: golden/libpd/p347c_pi22.out
	exact $@ $^
	trace $@ $^

p347d_mk24-libpd p347d_mk24-pdlang: golden/libpd/p347d_mk24.out
	exact $@ $^
	trace $@ $^

p347e_v2-libpd p347e_v2-pdlang: golden/libpd/p347e_v2.out
	exact $@ $^
	trace $@ $^

p347f_v3-libpd p347f_v3-pdlang: golden/libpd/p347f_v3.out
	exact $@ $^
	trace $@ $^

p347g_twelve-libpd p347g_twelve-pdlang: golden/libpd/p347g_twelve.out
	exact $@ $^
	trace $@ $^

p347h_flush-libpd p347h_flush-pdlang: golden/libpd/p347h_flush.out
	exact $@ $^
	trace $@ $^

p347i_clear-libpd p347i_clear-pdlang: golden/libpd/p347i_clear.out
	exact $@ $^
	trace $@ $^

# p348: `clip~` over a NaN (inf - inf) and signed zeros, as libpd's -ffast-math `clip_perform` computes it (a NaN gives
# lo, a zero at the lower bound keeps its sign, a zero at the upper bound takes the bound's), printed through
# `snapshot~` and heard as `expr~ atan2($v1, -1)`. The NaN row runs in libpd mode only: pdlang mode's `clip~` assumes no
# NaN (docs/DESIGN-compat.md `minmax-nm`), so its value for one is not Pd's.
p348a_nan-libpd: golden/libpd/p348a_nan.out
	exact $@ $^
	trace $@ $^

p348b_zero_at_lo-libpd p348b_zero_at_lo-pdlang: golden/libpd/p348b_zero_at_lo.out
	exact $@ $^
	trace $@ $^

p348c_zero_at_hi-libpd p348c_zero_at_hi-pdlang: golden/libpd/p348c_zero_at_hi.out
	exact $@ $^
	trace $@ $^

p348d_zero_between-libpd p348d_zero_between-pdlang: golden/libpd/p348d_zero_between.out
	exact $@ $^
	trace $@ $^

p348e_equal_zero-libpd p348e_equal_zero-pdlang: golden/libpd/p348e_equal_zero.out
	exact $@ $^
	trace $@ $^

p348f_equal_signed-libpd p348f_equal_signed-pdlang: golden/libpd/p348f_equal_signed.out
	exact $@ $^
	trace $@ $^

p348g_msg_hi-libpd p348g_msg_hi-pdlang: golden/libpd/p348g_msg_hi.out
	exact $@ $^
	trace $@ $^

p348h_msg_lo-libpd p348h_msg_lo-pdlang: golden/libpd/p348h_msg_lo.out
	exact $@ $^
	trace $@ $^

# p350: a float into the phase inlet of an `osc~` / `phasor~` on the run-time queue (a `metro 100` sends it every 100
# ms; Pd stores any float), beside nothing else.
p350a_osc_one-libpd p350a_osc_one-pdlang: golden/libpd/p350a_osc_one.out
	exact $@ $^
	trace $@ $^

p350b_osc_frac-libpd p350b_osc_frac-pdlang: golden/libpd/p350b_osc_frac.out
	exact $@ $^
	trace $@ $^

p350c_osc_neg-libpd p350c_osc_neg-pdlang: golden/libpd/p350c_osc_neg.out
	exact $@ $^
	trace $@ $^

p350d_osc_wide-libpd p350d_osc_wide-pdlang: golden/libpd/p350d_osc_wide.out
	exact $@ $^
	trace $@ $^

p350e_phasor_one-libpd p350e_phasor_one-pdlang: golden/libpd/p350e_phasor_one.out
	exact $@ $^
	trace $@ $^

p350f_phasor_wide-libpd p350f_phasor_wide-pdlang: golden/libpd/p350f_phasor_wide.out
	exact $@ $^
	trace $@ $^

p350g_osc_counter-libpd p350g_osc_counter-pdlang: golden/libpd/p350g_osc_counter.out
	exact $@ $^
	trace $@ $^

p350h_phasor_counter-libpd p350h_phasor_counter-pdlang: golden/libpd/p350h_phasor_counter.out
	exact $@ $^
	trace $@ $^

p350i_osc_sigfreq-libpd p350i_osc_sigfreq-pdlang: golden/libpd/p350i_osc_sigfreq.out
	exact $@ $^
	trace $@ $^

p350j_osc_sigfreq_counter-libpd p350j_osc_sigfreq_counter-pdlang: golden/libpd/p350j_osc_sigfreq_counter.out
	exact $@ $^
	trace $@ $^

p350k_phase_then_freq-libpd p350k_phase_then_freq-pdlang: golden/libpd/p350k_phase_then_freq.out
	exact $@ $^
	trace $@ $^

p350l_freq_then_phase-libpd p350l_freq_then_phase-pdlang: golden/libpd/p350l_freq_then_phase.out
	exact $@ $^
	trace $@ $^

p350m_osc_small-libpd p350m_osc_small-pdlang: golden/libpd/p350m_osc_small.out
	exact $@ $^
	trace $@ $^

p350n_osc_small_neg-libpd p350n_osc_small_neg-pdlang: golden/libpd/p350n_osc_small_neg.out
	exact $@ $^
	trace $@ $^

# p351: a signal inlet with no connection reads zeros, as in Pd: `lop~`, `hip~`, `abs~`, `wrap~`, `sqrt~`, `clip~`,
# `cos~`, `mtof~`, `biquad~`, `vcf~` (its inlets, its q, outlet 1), `delread~` / `vd~` of an unfed `delwrite~` and a
# `[pd]` whose `inlet~` the parent does not feed, each into the right inlet of a `+~` under an `osc~ 220`.
p351a_zero_lop-libpd p351a_zero_lop-pdlang: golden/libpd/p351a_zero_lop.out
	exact $@ $^
	trace $@ $^

p351b_zero_hip-libpd p351b_zero_hip-pdlang: golden/libpd/p351b_zero_hip.out
	exact $@ $^
	trace $@ $^

p351c_zero_abs-libpd p351c_zero_abs-pdlang: golden/libpd/p351c_zero_abs.out
	exact $@ $^
	trace $@ $^

p351d_zero_wrap-libpd p351d_zero_wrap-pdlang: golden/libpd/p351d_zero_wrap.out
	exact $@ $^
	trace $@ $^

p351e_zero_sqrt-libpd p351e_zero_sqrt-pdlang: golden/libpd/p351e_zero_sqrt.out
	exact $@ $^
	trace $@ $^

p351f_zero_clip-libpd p351f_zero_clip-pdlang: golden/libpd/p351f_zero_clip.out
	exact $@ $^
	trace $@ $^

p351g_zero_cos-libpd p351g_zero_cos-pdlang: golden/libpd/p351g_zero_cos.out
	exact $@ $^
	trace $@ $^

p351h_zero_mtof-libpd p351h_zero_mtof-pdlang: golden/libpd/p351h_zero_mtof.out
	exact $@ $^
	trace $@ $^

p351i_zero_biquad-libpd p351i_zero_biquad-pdlang: golden/libpd/p351i_zero_biquad.out
	exact $@ $^
	trace $@ $^

p351j_zero_vcf-libpd p351j_zero_vcf-pdlang: golden/libpd/p351j_zero_vcf.out
	exact $@ $^
	trace $@ $^

p351k_zero_vcf_q-libpd p351k_zero_vcf_q-pdlang: golden/libpd/p351k_zero_vcf_q.out
	exact $@ $^
	trace $@ $^

p351l_zero_vcf_noq-libpd p351l_zero_vcf_noq-pdlang: golden/libpd/p351l_zero_vcf_noq.out
	exact $@ $^
	trace $@ $^

p351m_zero_vcf_out1-libpd p351m_zero_vcf_out1-pdlang: golden/libpd/p351m_zero_vcf_out1.out
	exact $@ $^
	trace $@ $^

p351n_zero_delread-libpd p351n_zero_delread-pdlang: golden/libpd/p351n_zero_delread.out
	exact $@ $^
	trace $@ $^

p351o_zero_vd-libpd p351o_zero_vd-pdlang: golden/libpd/p351o_zero_vd.out
	exact $@ $^
	trace $@ $^

p351p_zero_sub-libpd p351p_zero_sub-pdlang: golden/libpd/p351p_zero_sub.out
	exact $@ $^
	trace $@ $^

# p297: a float into `delread~`'s delay-time inlet on every route: a loadbang message (a float, a list, `float 40`, over
# a creation delay), a host receive (straight, through `* 2`, two floats in one block), a `metro` counter, a `del`, a
# metro and a host receive into one reader. Pd's rule (src/d_delay.c `sigdelread_float`): the delay is read once a
# block, so a message takes effect at the next 64-sample tick.
p297a_lb_msg-libpd p297a_lb_msg-pdlang: golden/libpd/p297a_lb_msg.out
	exact $@ $^
	trace $@ $^

p297b_lb_msg_arg-libpd p297b_lb_msg_arg-pdlang: golden/libpd/p297b_lb_msg_arg.out
	exact $@ $^
	trace $@ $^

p297c_lb_list-libpd p297c_lb_list-pdlang: golden/libpd/p297c_lb_list.out
	exact $@ $^
	trace $@ $^

p297d_lb_float-libpd p297d_lb_float-pdlang: golden/libpd/p297d_lb_float.out
	exact $@ $^
	trace $@ $^

p297e_host-libpd p297e_host-pdlang: golden/libpd/p297e_host.out
	exact $@ $^
	trace $@ $^

p297f_host_mul-libpd p297f_host_mul-pdlang: golden/libpd/p297f_host_mul.out
	exact $@ $^
	trace $@ $^

p297g_metro-libpd p297g_metro-pdlang: golden/libpd/p297g_metro.out
	exact $@ $^
	trace $@ $^

p297h_lb_del-libpd p297h_lb_del-pdlang: golden/libpd/p297h_lb_del.out
	exact $@ $^
	trace $@ $^

p297i_metro_host-libpd p297i_metro_host-pdlang: golden/libpd/p297i_metro_host.out
	exact $@ $^
	trace $@ $^

p297j_host_two-libpd p297j_host_two-pdlang: golden/libpd/p297j_host_two.out
	exact $@ $^
	trace $@ $^

# p298: Pd's delay rule (d_delay.c `sigdelread_float`): delay 0 with the writer and with the reader sorted first, a
# negative delay, one past the line, the half-sample rounding, a reader in an abstraction (p298f_rd.pd), two readers of
# one line, a reader-first reader stepped by a metro, a 1 ms metro (the last float of a tick wins), a 1000 ms line, an
# `env~` of a metro-stepped reader.
p298a_zero_wfirst-libpd p298a_zero_wfirst-pdlang: golden/libpd/p298a_zero_wfirst.out
	exact $@ $^
	trace $@ $^

p298b_zero_rfirst-libpd p298b_zero_rfirst-pdlang: golden/libpd/p298b_zero_rfirst.out
	exact $@ $^
	trace $@ $^

p298c_negative-libpd p298c_negative-pdlang: golden/libpd/p298c_negative.out
	exact $@ $^
	trace $@ $^

p298d_beyond-libpd p298d_beyond-pdlang: golden/libpd/p298d_beyond.out
	exact $@ $^
	trace $@ $^

p298e_round-libpd p298e_round-pdlang: golden/libpd/p298e_round.out
	exact $@ $^
	trace $@ $^

p298f_sub-libpd p298f_sub-pdlang: golden/libpd/p298f_sub.out
	exact $@ $^
	trace $@ $^

p298g_two_readers-libpd p298g_two_readers-pdlang: golden/libpd/p298g_two_readers.out
	exact $@ $^
	trace $@ $^

p298h_rfirst_metro-libpd p298h_rfirst_metro-pdlang: golden/libpd/p298h_rfirst_metro.out
	exact $@ $^
	trace $@ $^

p298i_metro_fast-libpd p298i_metro_fast-pdlang: golden/libpd/p298i_metro_fast.out
	exact $@ $^
	trace $@ $^

p298j_long_line-libpd p298j_long_line-pdlang: golden/libpd/p298j_long_line.out
	exact $@ $^
	trace $@ $^

p298k_env-libpd p298k_env-pdlang: golden/libpd/p298k_env.out
	exact $@ $^
	trace $@ $^

# p299: a `pipe` whose pending bound no rule proves, on the capped pool of 64 slots (`delay-pool-cap`): `env~`- or
# host-fed, its delay set by the host, beside a provable `pipe`, two capped boxes, sprayloops' `env~ -> change -> moses
# -> random -> route` chain into two pipes, host `clear`s.
p299a_env_pipe-libpd p299a_env_pipe-pdlang: golden/libpd/p299a_env_pipe.out
	exact $@ $^
	trace $@ $^

p299b_env_float-libpd p299b_env_float-pdlang: golden/libpd/p299b_env_float.out
	exact $@ $^
	trace $@ $^

p299c_host-libpd p299c_host-pdlang: golden/libpd/p299c_host.out
	exact $@ $^
	trace $@ $^

p299d_env_ms-libpd p299d_env_ms-pdlang: golden/libpd/p299d_env_ms.out
	exact $@ $^
	trace $@ $^

p299e_beside-libpd p299e_beside-pdlang: golden/libpd/p299e_beside.out
	exact $@ $^
	trace $@ $^

p299f_two-libpd p299f_two-pdlang: golden/libpd/p299f_two.out
	exact $@ $^
	trace $@ $^

p299g_spray-libpd p299g_spray-pdlang: golden/libpd/p299g_spray.out
	exact $@ $^
	trace $@ $^

p299h_clear-libpd p299h_clear-pdlang: golden/libpd/p299h_clear.out
	exact $@ $^
	trace $@ $^

# p300: `$0` delay-line names in the root file: `delwrite~` / `delread~` / `vd~` / `delread4~` at the root, inside a
# name, two root lines, a root `$1-d` line, an abstraction reading or writing the root's line through its argument,
# beside an abstraction's own `$0` line, a reader a loadbang message sets.
p300a_root-libpd p300a_root-pdlang: golden/libpd/p300a_root.out
	exact $@ $^
	trace $@ $^

p300b_root_vd-libpd p300b_root_vd-pdlang: golden/libpd/p300b_root_vd.out
	exact $@ $^
	trace $@ $^

p300c_root_d4-libpd p300c_root_d4-pdlang: golden/libpd/p300c_root_d4.out
	exact $@ $^
	trace $@ $^

p300d_abs_arg-libpd p300d_abs_arg-pdlang: golden/libpd/p300d_abs_arg.out
	exact $@ $^
	trace $@ $^

p300e_abs_own-libpd p300e_abs_own-pdlang: golden/libpd/p300e_abs_own.out
	exact $@ $^
	trace $@ $^

p300f_two_lines-libpd p300f_two_lines-pdlang: golden/libpd/p300f_two_lines.out
	exact $@ $^
	trace $@ $^

p300g_infix-libpd p300g_infix-pdlang: golden/libpd/p300g_infix.out
	exact $@ $^
	trace $@ $^

p300h_msg_delay-libpd p300h_msg_delay-pdlang: golden/libpd/p300h_msg_delay.out
	exact $@ $^
	trace $@ $^

p300i_abs_writer-libpd p300i_abs_writer-pdlang: golden/libpd/p300i_abs_writer.out
	exact $@ $^
	trace $@ $^

p300j_root_dollar1-libpd p300j_root_dollar1-pdlang: golden/libpd/p300j_root_dollar1.out
	exact $@ $^
	trace $@ $^

# p301: `tabreceive~` / `tabread~` / `tabread4~` / `tabosc4~` beside a delay line inside a sub-patch (an abstraction),
# no table writer: the reader inside the abstraction, two abstraction lines, a `tabread4~` indexed by the delay read, a
# `tabosc4~` whose frequency it is.
p301a_tabreceive-libpd p301a_tabreceive-pdlang: golden/libpd/p301a_tabreceive.out
	exact $@ $^
	trace $@ $^

p301b_tabread4-libpd p301b_tabread4-pdlang: golden/libpd/p301b_tabread4.out
	exact $@ $^
	trace $@ $^

p301c_tabosc4-libpd p301c_tabosc4-pdlang: golden/libpd/p301c_tabosc4.out
	exact $@ $^
	trace $@ $^

p301d_tabread-libpd p301d_tabread-pdlang: golden/libpd/p301d_tabread.out
	exact $@ $^
	trace $@ $^

p301e_inside-libpd p301e_inside-pdlang: golden/libpd/p301e_inside.out
	exact $@ $^
	trace $@ $^

p301f_two_lines-libpd p301f_two_lines-pdlang: golden/libpd/p301f_two_lines.out
	exact $@ $^
	trace $@ $^

p301g_read_index-libpd p301g_read_index-pdlang: golden/libpd/p301g_read_index.out
	exact $@ $^
	trace $@ $^

p301h_osc_freq-libpd p301h_osc_freq-pdlang: golden/libpd/p301h_osc_freq.out
	exact $@ $^
	trace $@ $^

# p304: Pd's DSP sort order where hvcc mode refuses a shape inside a sub-patch for hvcc's per-graph schedule: a throw~ /
# catch~ beside a sub-patch delay line, inside it or at the root; signal sends of two names in one sub-patch, an `s~`
# fed by a delay read, a root `s~` into a sub-patch `r~`; two queue snapshot~s in a sub-patch; a sub-patch tabreceive~,
# catch~, and a throw~ and catch~ in two sub-patches.
p304a_throw_root-libpd p304a_throw_root-pdlang: golden/libpd/p304a_throw_root.out
	exact $@ $^
	trace $@ $^

p304b_throw_inside-libpd p304b_throw_inside-pdlang: golden/libpd/p304b_throw_inside.out
	exact $@ $^
	trace $@ $^

p304c_catch_inside-libpd p304c_catch_inside-pdlang: golden/libpd/p304c_catch_inside.out
	exact $@ $^
	trace $@ $^

p304d_two_names-libpd p304d_two_names-pdlang: golden/libpd/p304d_two_names.out
	exact $@ $^
	trace $@ $^

p304e_send_chain-libpd p304e_send_chain-pdlang: golden/libpd/p304e_send_chain.out
	exact $@ $^
	trace $@ $^

p304f_root_send-libpd p304f_root_send-pdlang: golden/libpd/p304f_root_send.out
	exact $@ $^
	trace $@ $^

p304g_two_snaps-libpd p304g_two_snaps-pdlang: golden/libpd/p304g_two_snaps.out
	exact $@ $^
	trace $@ $^

p304h_tabreceive_sub-libpd p304h_tabreceive_sub-pdlang: golden/libpd/p304h_tabreceive_sub.out
	exact $@ $^
	trace $@ $^

p304i_catch_sub-libpd p304i_catch_sub-pdlang: golden/libpd/p304i_catch_sub.out
	exact $@ $^
	trace $@ $^

p304j_throw_catch_subs-libpd p304j_throw_catch_subs-pdlang: golden/libpd/p304j_throw_catch_subs.out
	exact $@ $^
	trace $@ $^

# p305: a sub-patch box's connected signal outlets walked in outlet order (x, Pd's tie rule) beside a delay line: the
# writer on outlet 0 or 1, ties in x, nested boxes, three outlets, five boxes of three, a control outlet ranked among
# them, three throw~s of one catch~.
p305a_writer_rank0-libpd p305a_writer_rank0-pdlang: golden/libpd/p305a_writer_rank0.out
	exact $@ $^
	trace $@ $^

p305b_writer_rank1-libpd p305b_writer_rank1-pdlang: golden/libpd/p305b_writer_rank1.out
	exact $@ $^
	trace $@ $^

p305c_tie_writer-libpd p305c_tie_writer-pdlang: golden/libpd/p305c_tie_writer.out
	exact $@ $^
	trace $@ $^

p305d_tie_reader-libpd p305d_tie_reader-pdlang: golden/libpd/p305d_tie_reader.out
	exact $@ $^
	trace $@ $^

p305e_nested-libpd p305e_nested-pdlang: golden/libpd/p305e_nested.out
	exact $@ $^
	trace $@ $^

p305f_three-libpd p305f_three-pdlang: golden/libpd/p305f_three.out
	exact $@ $^
	trace $@ $^

p305g_many_boxes-libpd p305g_many_boxes-pdlang: golden/libpd/p305g_many_boxes.out
	exact $@ $^
	trace $@ $^

p305h_ctl_outlet-libpd p305h_ctl_outlet-pdlang: golden/libpd/p305h_ctl_outlet.out
	exact $@ $^
	trace $@ $^

p305i_throw_sum-libpd p305i_throw_sum-pdlang: golden/libpd/p305i_throw_sum.out
	exact $@ $^
	trace $@ $^

# p311: messages into a signal sub-patch's `inlet~` as Pd delivers them (src/m_obj.c `inlet_float`, src/g_io.c
# `vinlet_fwd`): a float as the inlet's constant (with and without a signal connected, from inside at load), `level` / a
# bang / a symbol out of its right outlet into a `route`, an `inlet~` straight to an `outlet~`, an empty `outlet~`,
# `extra/output~.pd`'s switch and front.
p311a_float_nosig-libpd p311a_float_nosig-pdlang: golden/libpd/p311a_float_nosig.out
	exact $@ $^
	trace $@ $^

p311b_float_sig-libpd p311b_float_sig-pdlang: golden/libpd/p311b_float_sig.out
	exact $@ $^
	trace $@ $^

p311c_inner_float-libpd p311c_inner_float-pdlang: golden/libpd/p311c_inner_float.out
	exact $@ $^
	trace $@ $^

p311d_fwd_level-libpd p311d_fwd_level-pdlang: golden/libpd/p311d_fwd_level.out
	exact $@ $^
	trace $@ $^

p311e_fwd_bang-libpd p311e_fwd_bang-pdlang: golden/libpd/p311e_fwd_bang.out
	exact $@ $^
	trace $@ $^

p311f_fwd_symbol-libpd p311f_fwd_symbol-pdlang: golden/libpd/p311f_fwd_symbol.out
	exact $@ $^
	trace $@ $^

p311g_straight-libpd p311g_straight-pdlang: golden/libpd/p311g_straight.out
	exact $@ $^
	trace $@ $^

p311h_empty_outlet-libpd p311h_empty_outlet-pdlang: golden/libpd/p311h_empty_outlet.out
	exact $@ $^
	trace $@ $^

p311i_switch_float-libpd p311i_switch_float-pdlang: golden/libpd/p311i_switch_float.out
	exact $@ $^
	trace $@ $^

p311j_switch_sig-libpd p311j_switch_sig-pdlang: golden/libpd/p311j_switch_sig.out
	exact $@ $^
	trace $@ $^

p311k_front-libpd p311k_front-pdlang: golden/libpd/p311k_front.out
	exact $@ $^
	trace $@ $^

# p313: a `set` into a `floatatom` as Pd's gatom_set (stored without output, a symbol 0, an empty `set` nothing;
# output~'s set-gain shape, a run-time `set` between bangs), `set` boxes that reach no table object beside a `tabwrite~`
# / `tabreceive~` pair, a `[set tab(` into `tabread~`. p313a..p313e have a RECEIVE_ALL argument: their atom's receive
# name, only when exposed, sends the patch to the run-time queue; the default build refuses the atom (`f`: its value
# computation is not modelled by the static loadbang schedule).
p313a_set_bang-libpd p313a_set_bang-pdlang: golden/libpd/p313a_set_bang.out
	exact $@ $^
	trace $@ $^

p313b_set_float-libpd p313b_set_float-pdlang: golden/libpd/p313b_set_float.out
	exact $@ $^
	trace $@ $^

p313c_set_empty-libpd p313c_set_empty-pdlang: golden/libpd/p313c_set_empty.out
	exact $@ $^
	trace $@ $^

p313d_set_symbol-libpd p313d_set_symbol-pdlang: golden/libpd/p313d_set_symbol.out
	exact $@ $^
	trace $@ $^

p313e_set_gain-libpd p313e_set_gain-pdlang: golden/libpd/p313e_set_gain.out
	exact $@ $^
	trace $@ $^

p313f_set_runtime-libpd p313f_set_runtime-pdlang: golden/libpd/p313f_set_runtime.out
	exact $@ $^
	trace $@ $^

p313g_set_beside_tabs-libpd p313g_set_beside_tabs-pdlang: golden/libpd/p313g_set_beside_tabs.out
	exact $@ $^
	trace $@ $^

p313h_set_tabread-libpd p313h_set_tabread-pdlang: golden/libpd/p313h_set_tabread.out
	exact $@ $^
	trace $@ $^

p313i_set_to_route-libpd p313i_set_to_route-pdlang: golden/libpd/p313i_set_to_route.out
	exact $@ $^
	trace $@ $^

# p318: a float into a reblocked `block~` canvas's scalar inlet (`*~`'s right inlet, `clip~`'s lower bound, I05 / I06's
# `[r] -> [expr] -> clip~` upper bound) at `block~ 1024 4`, `1024 1` and `256 1`: at load and from the host before ticks
# 0, 8 and 24, and through a root number box with receive and send names (I05's squelch): Pd applies it from the
# region's first run at or after the tick it precedes. Each region is an abstraction (`p318ab_<kind>.pd`, `block~ $1 $2`
# inside).
p318a_mul_1024_4a-libpd p318a_mul_1024_4a-pdlang: golden/libpd/p318a_mul_1024_4a.out
	exact $@ $^
	trace $@ $^

p318b_mul_1024_4c-libpd p318b_mul_1024_4c-pdlang: golden/libpd/p318b_mul_1024_4c.out
	exact $@ $^
	trace $@ $^

p318c_mul_1024_1a-libpd p318c_mul_1024_1a-pdlang: golden/libpd/p318c_mul_1024_1a.out
	exact $@ $^
	trace $@ $^

p318d_mul_1024_1c-libpd p318d_mul_1024_1c-pdlang: golden/libpd/p318d_mul_1024_1c.out
	exact $@ $^
	trace $@ $^

p318e_mul_256_1a-libpd p318e_mul_256_1a-pdlang: golden/libpd/p318e_mul_256_1a.out
	exact $@ $^
	trace $@ $^

p318f_mul_256_1c-libpd p318f_mul_256_1c-pdlang: golden/libpd/p318f_mul_256_1c.out
	exact $@ $^
	trace $@ $^

p318g_clip_1024_4a-libpd p318g_clip_1024_4a-pdlang: golden/libpd/p318g_clip_1024_4a.out
	exact $@ $^
	trace $@ $^

p318h_clip_1024_4c-libpd p318h_clip_1024_4c-pdlang: golden/libpd/p318h_clip_1024_4c.out
	exact $@ $^
	trace $@ $^

p318i_clip_1024_1a-libpd p318i_clip_1024_1a-pdlang: golden/libpd/p318i_clip_1024_1a.out
	exact $@ $^
	trace $@ $^

p318j_clip_1024_1c-libpd p318j_clip_1024_1c-pdlang: golden/libpd/p318j_clip_1024_1c.out
	exact $@ $^
	trace $@ $^

p318k_clip_256_1a-libpd p318k_clip_256_1a-pdlang: golden/libpd/p318k_clip_256_1a.out
	exact $@ $^
	trace $@ $^

p318l_clip_256_1c-libpd p318l_clip_256_1c-pdlang: golden/libpd/p318l_clip_256_1c.out
	exact $@ $^
	trace $@ $^

p318m_expr_1024_4a-libpd p318m_expr_1024_4a-pdlang: golden/libpd/p318m_expr_1024_4a.out
	exact $@ $^
	trace $@ $^

p318n_expr_1024_4c-libpd p318n_expr_1024_4c-pdlang: golden/libpd/p318n_expr_1024_4c.out
	exact $@ $^
	trace $@ $^

p318o_expr_1024_1a-libpd p318o_expr_1024_1a-pdlang: golden/libpd/p318o_expr_1024_1a.out
	exact $@ $^
	trace $@ $^

p318p_expr_1024_1c-libpd p318p_expr_1024_1c-pdlang: golden/libpd/p318p_expr_1024_1c.out
	exact $@ $^
	trace $@ $^

p318q_expr_256_1a-libpd p318q_expr_256_1a-pdlang: golden/libpd/p318q_expr_256_1a.out
	exact $@ $^
	trace $@ $^

p318r_expr_256_1c-libpd p318r_expr_256_1c-pdlang: golden/libpd/p318r_expr_256_1c.out
	exact $@ $^
	trace $@ $^

p318s_expr_atom-libpd p318s_expr_atom-pdlang: golden/libpd/p318s_expr_atom.out
	exact $@ $^
	trace $@ $^

# p319: `bang~` in a region (`p319ab_bang`: `bang~ -> [f] x [+ 1] -> print` and into the region's argument-less `*~`,
# over a `sig~ 1` carrier) at `block~` 256 1, 1024 4, 512 2, 2048 4 and 64 1 (no region: a bang a tick); I04's mask loop
# (`p319ab_i04`) restarted by host floats; two regions in one patch; a root `bang~` counter beside a region; the counter
# in a plain sub-canvas (`p319nb`) inside a region, out through a control `outlet` (I04L's `pd calculate-mask`). Pd's
# rule: one bang per run, at the start of the tick after it.
p319a_bang_256_1-libpd p319a_bang_256_1-pdlang: golden/libpd/p319a_bang_256_1.out
	exact $@ $^
	trace $@ $^

p319b_bang_1024_4-libpd p319b_bang_1024_4-pdlang: golden/libpd/p319b_bang_1024_4.out
	exact $@ $^
	trace $@ $^

p319c_bang_64_1-libpd p319c_bang_64_1-pdlang: golden/libpd/p319c_bang_64_1.out
	exact $@ $^
	trace $@ $^

p319d_bang_512_2-libpd p319d_bang_512_2-pdlang: golden/libpd/p319d_bang_512_2.out
	exact $@ $^
	trace $@ $^

p319e_bang_2048_4-libpd p319e_bang_2048_4-pdlang: golden/libpd/p319e_bang_2048_4.out
	exact $@ $^
	trace $@ $^

p319f_bang_i04-libpd p319f_bang_i04-pdlang: golden/libpd/p319f_bang_i04.out
	exact $@ $^
	trace $@ $^

p319g_bang_two-libpd p319g_bang_two-pdlang: golden/libpd/p319g_bang_two.out
	exact $@ $^
	trace $@ $^

p319h_bang_root-libpd p319h_bang_root-pdlang: golden/libpd/p319h_bang_root.out
	exact $@ $^
	trace $@ $^

p319i_bang_nest-libpd p319i_bang_nest-pdlang: golden/libpd/p319i_bang_nest.out
	exact $@ $^
	trace $@ $^

# p321: a `tabsend~` in a plain sub-canvas of a region, the region reading its table with `tabreceive~`: `*~ 0.5 ->
# tabsend~` (`p321s_send`) at `block~` 1024 4, 256 1, 2048 4, I04's ring (`p321s_ring`, the `tabreceive~` before the
# `tabsend~`) at 1024 4 and at 512 2 over a table shorter than the block, both two sub-canvases down (`p321s_mid`); and
# the chains that never fire: I04L's recorder `p321s_rec` fed by an unnamed `bng` only (its `tabwrite~` over `adc~ 1`
# and its `samplerate~` resize dropped) beside a root `tabread4~`, and the resize chain alone at the root. The transform
# rows of this shape are tests/cases/blockunit.mk's p321 rows.
p321a_send_1024_4-libpd p321a_send_1024_4-pdlang: golden/libpd/p321a_send_1024_4.out
	exact $@ $^
	trace $@ $^

p321b_ring_1024_4-libpd p321b_ring_1024_4-pdlang: golden/libpd/p321b_ring_1024_4.out
	exact $@ $^
	trace $@ $^

p321d_nest_1024_4-libpd p321d_nest_1024_4-pdlang: golden/libpd/p321d_nest_1024_4.out
	exact $@ $^
	trace $@ $^

p321e_send_256_1-libpd p321e_send_256_1-pdlang: golden/libpd/p321e_send_256_1.out
	exact $@ $^
	trace $@ $^

p321f_ring_512_2-libpd p321f_ring_512_2-pdlang: golden/libpd/p321f_ring_512_2.out
	exact $@ $^
	trace $@ $^

p321h_rec-libpd p321h_rec-pdlang: golden/libpd/p321h_rec.out
	exact $@ $^
	trace $@ $^

p321i_sr-libpd p321i_sr-pdlang: golden/libpd/p321i_sr.out
	exact $@ $^
	trace $@ $^

p321j_ringnest_256_1-libpd p321j_ringnest_256_1-pdlang: golden/libpd/p321j_ringnest_256_1.out
	exact $@ $^
	trace $@ $^

p321k_send_2048_4-libpd p321k_send_2048_4-pdlang: golden/libpd/p321k_send_2048_4.out
	exact $@ $^
	trace $@ $^

# p323: the early writer: a `tabwrite~` Pd runs before every `tabreceive~` reader of its table in a region (`p323r_win`,
# or `p323r_win2`: I05L's window twice), its boxes or its sub-canvas box created after the region and its carrier:
# I05L's Hann chain at the root and in a plain sub-canvas (`p323s_hann`) at `block~` 1024 4, 512 1, 256 2, 2048 4, a
# `metro` re-starting the writer (in a sub-canvas and at the root), host bangs starting it, two receivers, a root
# `tabread~` of the region's table, a root `tabreceive~` with no region, two regions over one table.
p323a_root_1024_4-libpd p323a_root_1024_4-pdlang: golden/libpd/p323a_root_1024_4.out
	exact $@ $^
	trace $@ $^

p323b_sub_1024_4-libpd p323b_sub_1024_4-pdlang: golden/libpd/p323b_sub_1024_4.out
	exact $@ $^
	trace $@ $^

p323c_sub_512_1-libpd p323c_sub_512_1-pdlang: golden/libpd/p323c_sub_512_1.out
	exact $@ $^
	trace $@ $^

p323d_sub_256_2-libpd p323d_sub_256_2-pdlang: golden/libpd/p323d_sub_256_2.out
	exact $@ $^
	trace $@ $^

p323e_metro_1024_4-libpd p323e_metro_1024_4-pdlang: golden/libpd/p323e_metro_1024_4.out
	exact $@ $^
	trace $@ $^

p323f_rootmetro_256_2-libpd p323f_rootmetro_256_2-pdlang: golden/libpd/p323f_rootmetro_256_2.out
	exact $@ $^
	trace $@ $^

p323g_host_1024_4-libpd p323g_host_1024_4-pdlang: golden/libpd/p323g_host_1024_4.out
	exact $@ $^
	trace $@ $^

p323h_win2_1024_4-libpd p323h_win2_1024_4-pdlang: golden/libpd/p323h_win2_1024_4.out
	exact $@ $^
	trace $@ $^

p323i_rootread_1024_4-libpd p323i_rootread_1024_4-pdlang: golden/libpd/p323i_rootread_1024_4.out
	exact $@ $^
	trace $@ $^

p323j_rootrecv-libpd p323j_rootrecv-pdlang: golden/libpd/p323j_rootrecv.out
	exact $@ $^
	trace $@ $^

p323k_two_1024_4_256_1-libpd p323k_two_1024_4_256_1-pdlang: golden/libpd/p323k_two_1024_4_256_1.out
	exact $@ $^
	trace $@ $^

p323l_sub_2048_4-libpd p323l_sub_2048_4-pdlang: golden/libpd/p323l_sub_2048_4.out
	exact $@ $^
	trace $@ $^

# p329: `line~` and `tabread4~` in a region: a region `line~` steps once a run of its canvas, its ramp counted in runs;
# a `set` and an onset float into a region `tabread4~` apply from its next run (`p329ab_line`, `p329ab_jump`: a jump and
# `stop` mid-ramp, `p329ab_tab`, `p329ab_tabline`: clickstrings1's `[0, 12 <ms>( -> line~ -> tabread4~`, `p329ab_i07`:
# I07's read-windows counted); a root `tabread4~` whose onset a host float sets.
p329a_line_256_1-libpd p329a_line_256_1-pdlang: golden/libpd/p329a_line_256_1.out
	exact $@ $^
	trace $@ $^

p329b_line_1024_4-libpd p329b_line_1024_4-pdlang: golden/libpd/p329b_line_1024_4.out
	exact $@ $^
	trace $@ $^

p329c_line_2048_4-libpd p329c_line_2048_4-pdlang: golden/libpd/p329c_line_2048_4.out
	exact $@ $^
	trace $@ $^

p329d_line_512_2-libpd p329d_line_512_2-pdlang: golden/libpd/p329d_line_512_2.out
	exact $@ $^
	trace $@ $^

p329e_lineshort_1024_4-libpd p329e_lineshort_1024_4-pdlang: golden/libpd/p329e_lineshort_1024_4.out
	exact $@ $^
	trace $@ $^

p329f_linelong_1024_1-libpd p329f_linelong_1024_1-pdlang: golden/libpd/p329f_linelong_1024_1.out
	exact $@ $^
	trace $@ $^

p329g_jump_1024_4-libpd p329g_jump_1024_4-pdlang: golden/libpd/p329g_jump_1024_4.out
	exact $@ $^
	trace $@ $^

p329h_jump_256_1-libpd p329h_jump_256_1-pdlang: golden/libpd/p329h_jump_256_1.out
	exact $@ $^
	trace $@ $^

p329i_tab_256_1-libpd p329i_tab_256_1-pdlang: golden/libpd/p329i_tab_256_1.out
	exact $@ $^
	trace $@ $^

p329j_tab_1024_4-libpd p329j_tab_1024_4-pdlang: golden/libpd/p329j_tab_1024_4.out
	exact $@ $^
	trace $@ $^

p329k_tabline_1024_4-libpd p329k_tabline_1024_4-pdlang: golden/libpd/p329k_tabline_1024_4.out
	exact $@ $^
	trace $@ $^

p329l_tabline_2048_4-libpd p329l_tabline_2048_4-pdlang: golden/libpd/p329l_tabline_2048_4.out
	exact $@ $^
	trace $@ $^

p329m_i07_1024_4-libpd p329m_i07_1024_4-pdlang: golden/libpd/p329m_i07_1024_4.out
	exact $@ $^
	trace $@ $^

p329n_rootonset-libpd p329n_rootonset-pdlang: golden/libpd/p329n_rootonset.out
	exact $@ $^
	trace $@ $^

# p331: I07L: the block size a `set` at load gives (`[r NAME] -> [set $1 O( -> [block~]` in `p331ab_fold<O>`, NAME sent
# by a root `[loadbang] -> [; NAME N(` and a click-only `[512( -> [s NAME]`, a root number box receiving NAME) at 256 1,
# 1024 4, 2048 4, built without `--host-receive-all` as every patch without host events is (nothing the host can send
# reaches NAME, so the `block~` is `block~ N O` throughout); `lrshift~ S` in a region (`p331ab_shift`) for S = 1, -1, 0,
# N and -N - 5 (clamped to -N) at `block~` 256 1, 512 2, 1024 4 (pdlang hosts `lrshift~` as a C external:
# tools/render.sh links Pd's own C of it, externals/src/pd/lrshift~.c).
p331a_fold_256_1-libpd p331a_fold_256_1-pdlang: golden/libpd/p331a_fold_256_1.out
	exact $@ $^
	trace $@ $^

p331b_fold_1024_4-libpd p331b_fold_1024_4-pdlang: golden/libpd/p331b_fold_1024_4.out
	exact $@ $^
	trace $@ $^

p331c_fold_2048_4-libpd p331c_fold_2048_4-pdlang: golden/libpd/p331c_fold_2048_4.out
	exact $@ $^
	trace $@ $^

p331d_shift_256_1_p1-libpd p331d_shift_256_1_p1-pdlang: golden/libpd/p331d_shift_256_1_p1.out
	exact $@ $^
	trace $@ $^

p331e_shift_256_1_m1-libpd p331e_shift_256_1_m1-pdlang: golden/libpd/p331e_shift_256_1_m1.out
	exact $@ $^
	trace $@ $^

p331f_shift_256_1_z-libpd p331f_shift_256_1_z-pdlang: golden/libpd/p331f_shift_256_1_z.out
	exact $@ $^
	trace $@ $^

p331g_shift_256_1_n-libpd p331g_shift_256_1_n-pdlang: golden/libpd/p331g_shift_256_1_n.out
	exact $@ $^
	trace $@ $^

p331h_shift_256_1_mn5-libpd p331h_shift_256_1_mn5-pdlang: golden/libpd/p331h_shift_256_1_mn5.out
	exact $@ $^
	trace $@ $^

p331i_shift_512_2_p1-libpd p331i_shift_512_2_p1-pdlang: golden/libpd/p331i_shift_512_2_p1.out
	exact $@ $^
	trace $@ $^

p331j_shift_512_2_m1-libpd p331j_shift_512_2_m1-pdlang: golden/libpd/p331j_shift_512_2_m1.out
	exact $@ $^
	trace $@ $^

p331k_shift_512_2_z-libpd p331k_shift_512_2_z-pdlang: golden/libpd/p331k_shift_512_2_z.out
	exact $@ $^
	trace $@ $^

p331l_shift_512_2_n-libpd p331l_shift_512_2_n-pdlang: golden/libpd/p331l_shift_512_2_n.out
	exact $@ $^
	trace $@ $^

p331m_shift_512_2_mn5-libpd p331m_shift_512_2_mn5-pdlang: golden/libpd/p331m_shift_512_2_mn5.out
	exact $@ $^
	trace $@ $^

p331n_shift_1024_4_p1-libpd p331n_shift_1024_4_p1-pdlang: golden/libpd/p331n_shift_1024_4_p1.out
	exact $@ $^
	trace $@ $^

p331o_shift_1024_4_m1-libpd p331o_shift_1024_4_m1-pdlang: golden/libpd/p331o_shift_1024_4_m1.out
	exact $@ $^
	trace $@ $^

p331p_shift_1024_4_z-libpd p331p_shift_1024_4_z-pdlang: golden/libpd/p331p_shift_1024_4_z.out
	exact $@ $^
	trace $@ $^

p331q_shift_1024_4_n-libpd p331q_shift_1024_4_n-pdlang: golden/libpd/p331q_shift_1024_4_n.out
	exact $@ $^
	trace $@ $^

p331r_shift_1024_4_mn5-libpd p331r_shift_1024_4_mn5-pdlang: golden/libpd/p331r_shift_1024_4_mn5.out
	exact $@ $^
	trace $@ $^

# p335: a signal table writer (`tabwrite~` / `tabsend~`) beside a delay line inside a sub-patch (an abstraction), in
# Pd's DSP order: a root tabwrite~ with no signal path to the line, the abstraction's delay read into its own tabwrite~
# and a tabread4~ into its delwrite~ (either box created first), both couplings in one abstraction (`delread~ 0` sorted
# after and before its writer), across two abstractions, a root tabsend~ / tabreceive~ pair beside the line, a root
# tabsend~ whose tabreceive~ feeds the abstraction's delwrite~.
p335a_no_path-libpd p335a_no_path-pdlang: golden/libpd/p335a_no_path.out
	exact $@ $^
	trace $@ $^

p335b_rd2tw_wfirst-libpd p335b_rd2tw_wfirst-pdlang: golden/libpd/p335b_rd2tw_wfirst.out
	exact $@ $^
	trace $@ $^

p335c_rd2tw_rfirst-libpd p335c_rd2tw_rfirst-pdlang: golden/libpd/p335c_rd2tw_rfirst.out
	exact $@ $^
	trace $@ $^

p335d_tr2dw_wfirst-libpd p335d_tr2dw_wfirst-pdlang: golden/libpd/p335d_tr2dw_wfirst.out
	exact $@ $^
	trace $@ $^

p335e_tr2dw_rfirst-libpd p335e_tr2dw_rfirst-pdlang: golden/libpd/p335e_tr2dw_rfirst.out
	exact $@ $^
	trace $@ $^

p335f_coupled_wfirst-libpd p335f_coupled_wfirst-pdlang: golden/libpd/p335f_coupled_wfirst.out
	exact $@ $^
	trace $@ $^

p335g_coupled_rfirst-libpd p335g_coupled_rfirst-pdlang: golden/libpd/p335g_coupled_rfirst.out
	exact $@ $^
	trace $@ $^

p335h_two_canvases-libpd p335h_two_canvases-pdlang: golden/libpd/p335h_two_canvases.out
	exact $@ $^
	trace $@ $^

p335i_tabsend_root-libpd p335i_tabsend_root-pdlang: golden/libpd/p335i_tabsend_root.out
	exact $@ $^
	trace $@ $^

p335j_tabreceive_inside-libpd p335j_tabreceive_inside-pdlang: golden/libpd/p335j_tabreceive_inside.out
	exact $@ $^
	trace $@ $^

# p349: a delay line's feedback loop closed through a `send~` / `receive~` pair (the `receive~` is a source in Pd's
# sort): `vd~` at 0 ms, 1, 64 and 120 samples with the reader or the writer sorted first, a `*~ 0.5` in the loop,
# `delread~ 0` / `delread~ 1` in place of the `vd~`, two lines each with its own loop; and `[r p349-len] -> [lop~ 0.6]
# -> vd~` created before and after the line's `delwrite~` (the `lop~` a source at its own place).
p349a_rfirst_0ms-libpd p349a_rfirst_0ms-pdlang: golden/libpd/p349a_rfirst_0ms.out
	exact $@ $^
	trace $@ $^

p349b_wfirst_0ms-libpd p349b_wfirst_0ms-pdlang: golden/libpd/p349b_wfirst_0ms.out
	exact $@ $^
	trace $@ $^

p349c_rfirst_1samp-libpd p349c_rfirst_1samp-pdlang: golden/libpd/p349c_rfirst_1samp.out
	exact $@ $^
	trace $@ $^

p349d_rfirst_64samp-libpd p349d_rfirst_64samp-pdlang: golden/libpd/p349d_rfirst_64samp.out
	exact $@ $^
	trace $@ $^

p349e_rfirst_120samp-libpd p349e_rfirst_120samp-pdlang: golden/libpd/p349e_rfirst_120samp.out
	exact $@ $^
	trace $@ $^

p349f_wfirst_120samp-libpd p349f_wfirst_120samp-pdlang: golden/libpd/p349f_wfirst_120samp.out
	exact $@ $^
	trace $@ $^

p349g_rfirst_gain-libpd p349g_rfirst_gain-pdlang: golden/libpd/p349g_rfirst_gain.out
	exact $@ $^
	trace $@ $^

p349h_wfirst_gain-libpd p349h_wfirst_gain-pdlang: golden/libpd/p349h_wfirst_gain.out
	exact $@ $^
	trace $@ $^

p349i_delread_rfirst-libpd p349i_delread_rfirst-pdlang: golden/libpd/p349i_delread_rfirst.out
	exact $@ $^
	trace $@ $^

p349j_delread_wfirst-libpd p349j_delread_wfirst-pdlang: golden/libpd/p349j_delread_wfirst.out
	exact $@ $^
	trace $@ $^

p349k_two_lines-libpd p349k_two_lines-pdlang: golden/libpd/p349k_two_lines.out
	exact $@ $^
	trace $@ $^

p349l_lop_before_writer-libpd p349l_lop_before_writer-pdlang: golden/libpd/p349l_lop_before_writer.out
	exact $@ $^
	trace $@ $^

p349m_lop_after_writer-libpd p349m_lop_after_writer-pdlang: golden/libpd/p349m_lop_after_writer.out
	exact $@ $^
	trace $@ $^
