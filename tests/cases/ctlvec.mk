# hvcc's tests/test_control.py vectors in hvcc mode vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/;
# tests/README.md): the patches of hvcc's tests/pd/control, verbatim (tests/PROVENANCE), with the abstractions they
# load (variable_args.pd and abs/, which keep their names because the patches name them). Every row's trace is
# line-exact and its audio exact (silent but for the few patches with a dac~), and each also runs on wasm32 and
# thumbv7em (the derived rows). The golden is hvcc's HV_SIMD_NONE build by gcc only, rendered FRAMES frames in
# 64-frame calls; hvcc's own test renders num_iterations blocks of 1024 frames, more than FRAMES for test-metro,
# test-pipe and test-threshold, whose -f<N> goldens give that length. test_list_store2 is not a row: hvcc's own
# emcc build prints garbage for it (docs/HVCC-SCOPE.md).

# One control object or operator each, from its own loadbang.
ctlvec-test-width-hvcc: golden/hvcc/ctlvec-test-width.out
	exact $@ $^
	trace $@ $^

ctlvec-test-print-hvcc: golden/hvcc/ctlvec-test-print.out
	exact $@ $^
	trace $@ $^

ctlvec-test-trigger-hvcc: golden/hvcc/ctlvec-test-trigger.out
	exact $@ $^
	trace $@ $^

ctlvec-test-naked_dollar-hvcc: golden/hvcc/ctlvec-test-naked_dollar.out
	exact $@ $^
	trace $@ $^

ctlvec-test-add-hvcc: golden/hvcc/ctlvec-test-add.out
	exact $@ $^
	trace $@ $^

ctlvec-test-subtract-hvcc: golden/hvcc/ctlvec-test-subtract.out
	exact $@ $^
	trace $@ $^

ctlvec-test-multiply-hvcc: golden/hvcc/ctlvec-test-multiply.out
	exact $@ $^
	trace $@ $^

ctlvec-test-divide-hvcc: golden/hvcc/ctlvec-test-divide.out
	exact $@ $^
	trace $@ $^

ctlvec-test-div-hvcc: golden/hvcc/ctlvec-test-div.out
	exact $@ $^
	trace $@ $^

ctlvec-test-empty_patch-hvcc: golden/hvcc/ctlvec-test-empty_patch.out
	exact $@ $^
	trace $@ $^

ctlvec-test-hanging_binop-hvcc: golden/hvcc/ctlvec-test-hanging_binop.out
	exact $@ $^
	trace $@ $^

ctlvec-test-msg-hvcc: golden/hvcc/ctlvec-test-msg.out
	exact $@ $^
	trace $@ $^

ctlvec-test-msg_remote_args-hvcc: golden/hvcc/ctlvec-test-msg_remote_args.out
	exact $@ $^
	trace $@ $^

ctlvec-test-remote-msg-hvcc: golden/hvcc/ctlvec-test-remote-msg.out
	exact $@ $^
	trace $@ $^

ctlvec-test-send_receive-hvcc: golden/hvcc/ctlvec-test-send_receive.out
	exact $@ $^
	trace $@ $^

ctlvec-test-eq-hvcc: golden/hvcc/ctlvec-test-eq.out
	exact $@ $^
	trace $@ $^

ctlvec-test-neq-hvcc: golden/hvcc/ctlvec-test-neq.out
	exact $@ $^
	trace $@ $^

ctlvec-test-greaterthan-hvcc: golden/hvcc/ctlvec-test-greaterthan.out
	exact $@ $^
	trace $@ $^

ctlvec-test-greaterthaneq-hvcc: golden/hvcc/ctlvec-test-greaterthaneq.out
	exact $@ $^
	trace $@ $^

ctlvec-test-lessthan-hvcc: golden/hvcc/ctlvec-test-lessthan.out
	exact $@ $^
	trace $@ $^

ctlvec-test-lessthaneq-hvcc: golden/hvcc/ctlvec-test-lessthaneq.out
	exact $@ $^
	trace $@ $^

ctlvec-test-max-hvcc: golden/hvcc/ctlvec-test-max.out
	exact $@ $^
	trace $@ $^

ctlvec-test-min-hvcc: golden/hvcc/ctlvec-test-min.out
	exact $@ $^
	trace $@ $^

ctlvec-test-pow-hvcc: golden/hvcc/ctlvec-test-pow.out
	exact $@ $^
	trace $@ $^

ctlvec-test-mod-hvcc: golden/hvcc/ctlvec-test-mod.out
	exact $@ $^
	trace $@ $^

ctlvec-test-atan2-hvcc: golden/hvcc/ctlvec-test-atan2.out
	exact $@ $^
	trace $@ $^

ctlvec-test-and-hvcc: golden/hvcc/ctlvec-test-and.out
	exact $@ $^
	trace $@ $^

ctlvec-test-binary-and-hvcc: golden/hvcc/ctlvec-test-binary-and.out
	exact $@ $^
	trace $@ $^

ctlvec-test-binary-or-hvcc: golden/hvcc/ctlvec-test-binary-or.out
	exact $@ $^
	trace $@ $^

ctlvec-test-binary-bitshift_left-hvcc: golden/hvcc/ctlvec-test-binary-bitshift_left.out
	exact $@ $^
	trace $@ $^

ctlvec-test-binary-bitshift_right-hvcc: golden/hvcc/ctlvec-test-binary-bitshift_right.out
	exact $@ $^
	trace $@ $^

ctlvec-test-abs-hvcc: golden/hvcc/ctlvec-test-abs.out
	exact $@ $^
	trace $@ $^

ctlvec-test-sin-hvcc: golden/hvcc/ctlvec-test-sin.out
	exact $@ $^
	trace $@ $^

ctlvec-test-cos-hvcc: golden/hvcc/ctlvec-test-cos.out
	exact $@ $^
	trace $@ $^

ctlvec-test-tan-hvcc: golden/hvcc/ctlvec-test-tan.out
	exact $@ $^
	trace $@ $^

ctlvec-test-atan-hvcc: golden/hvcc/ctlvec-test-atan.out
	exact $@ $^
	trace $@ $^

ctlvec-test-exp-hvcc: golden/hvcc/ctlvec-test-exp.out
	exact $@ $^
	trace $@ $^

ctlvec-test-log-hvcc: golden/hvcc/ctlvec-test-log.out
	exact $@ $^
	trace $@ $^

ctlvec-test-log2-hvcc: golden/hvcc/ctlvec-test-log2.out
	exact $@ $^
	trace $@ $^

ctlvec-test-log10-hvcc: golden/hvcc/ctlvec-test-log10.out
	exact $@ $^
	trace $@ $^

ctlvec-test-sqrt-hvcc: golden/hvcc/ctlvec-test-sqrt.out
	exact $@ $^
	trace $@ $^

ctlvec-test-wrap-hvcc: golden/hvcc/ctlvec-test-wrap.out
	exact $@ $^
	trace $@ $^

# Value, routing and conversion objects (some from hvcc's libs/pd abstractions, which the front end embeds).
ctlvec-test-int-hvcc: golden/hvcc/ctlvec-test-int.out
	exact $@ $^
	trace $@ $^

ctlvec-test-bang-hvcc: golden/hvcc/ctlvec-test-bang.out
	exact $@ $^
	trace $@ $^

ctlvec-test-change-hvcc: golden/hvcc/ctlvec-test-change.out
	exact $@ $^
	trace $@ $^

ctlvec-test-moses-hvcc: golden/hvcc/ctlvec-test-moses.out
	exact $@ $^
	trace $@ $^

ctlvec-test-select_float-hvcc: golden/hvcc/ctlvec-test-select_float.out
	exact $@ $^
	trace $@ $^

ctlvec-test-select-min-hvcc: golden/hvcc/ctlvec-test-select-min.out
	exact $@ $^
	trace $@ $^

ctlvec-test-route_float-hvcc: golden/hvcc/ctlvec-test-route_float.out
	exact $@ $^
	trace $@ $^

ctlvec-test-spigot-hvcc: golden/hvcc/ctlvec-test-spigot.out
	exact $@ $^
	trace $@ $^

ctlvec-test-swap-hvcc: golden/hvcc/ctlvec-test-swap.out
	exact $@ $^
	trace $@ $^

ctlvec-test-pack-hvcc: golden/hvcc/ctlvec-test-pack.out
	exact $@ $^
	trace $@ $^

ctlvec-test-unpack-hvcc: golden/hvcc/ctlvec-test-unpack.out
	exact $@ $^
	trace $@ $^

ctlvec-test-clip-hvcc: golden/hvcc/ctlvec-test-clip.out
	exact $@ $^
	trace $@ $^

ctlvec-test-mtof-hvcc: golden/hvcc/ctlvec-test-mtof.out
	exact $@ $^
	trace $@ $^

ctlvec-test-ftom-hvcc: golden/hvcc/ctlvec-test-ftom.out
	exact $@ $^
	trace $@ $^

ctlvec-test-dbtopow-hvcc: golden/hvcc/ctlvec-test-dbtopow.out
	exact $@ $^
	trace $@ $^

ctlvec-test-dbtorms-hvcc: golden/hvcc/ctlvec-test-dbtorms.out
	exact $@ $^
	trace $@ $^

ctlvec-test-powtodb-hvcc: golden/hvcc/ctlvec-test-powtodb.out
	exact $@ $^
	trace $@ $^

ctlvec-test-rmstodb-hvcc: golden/hvcc/ctlvec-test-rmstodb.out
	exact $@ $^
	trace $@ $^

# hvcc's list objects, pack with symbol slots, until.
ctlvec-test-list_append-hvcc: golden/hvcc/ctlvec-test-list_append.out
	exact $@ $^
	trace $@ $^

ctlvec-test-list_prepend-hvcc: golden/hvcc/ctlvec-test-list_prepend.out
	exact $@ $^
	trace $@ $^

ctlvec-test-list_length-hvcc: golden/hvcc/ctlvec-test-list_length.out
	exact $@ $^
	trace $@ $^

ctlvec-test-list_trim-hvcc: golden/hvcc/ctlvec-test-list_trim.out
	exact $@ $^
	trace $@ $^

ctlvec-test-list_split-hvcc: golden/hvcc/ctlvec-test-list_split.out
	exact $@ $^
	trace $@ $^

ctlvec-test-list_store-hvcc: golden/hvcc/ctlvec-test-list_store.out
	exact $@ $^
	trace $@ $^

ctlvec-test-list_store3-hvcc: golden/hvcc/ctlvec-test-list_store3.out
	exact $@ $^
	trace $@ $^

ctlvec-test-pack-symbol-hvcc: golden/hvcc/ctlvec-test-pack-symbol.out
	exact $@ $^
	trace $@ $^

ctlvec-test-until-hvcc: golden/hvcc/ctlvec-test-until.out
	exact $@ $^
	trace $@ $^

# Timed objects: del, pipe and timer on the static schedule, metro and control line on the run-time queue,
# makenote, random, stripnote, tgl and the empty box.
ctlvec-test-delay-hvcc: golden/hvcc/ctlvec-test-delay.out
	exact $@ $^
	trace $@ $^

ctlvec-test-pipe-hvcc: golden/hvcc-f102400/ctlvec-test-pipe.out
	exact $@ $^
	trace $@ $^

ctlvec-test-timer-hvcc: golden/hvcc/ctlvec-test-timer.out
	exact $@ $^
	trace $@ $^

ctlvec-test-metro-hvcc: golden/hvcc-f102400/ctlvec-test-metro.out
	exact $@ $^
	trace $@ $^

ctlvec-test-line-hvcc: golden/hvcc/ctlvec-test-line.out
	exact $@ $^
	trace $@ $^

ctlvec-test-stripnote-hvcc: golden/hvcc/ctlvec-test-stripnote.out
	exact $@ $^
	trace $@ $^

ctlvec-test-random-hvcc: golden/hvcc/ctlvec-test-random.out
	exact $@ $^
	trace $@ $^

ctlvec-test-makenote-hvcc: golden/hvcc/ctlvec-test-makenote.out
	exact $@ $^
	trace $@ $^

ctlvec-test-tgl-hvcc: golden/hvcc/ctlvec-test-tgl.out
	exact $@ $^
	trace $@ $^

ctlvec-test-null_object-hvcc: golden/hvcc/ctlvec-test-null_object.out
	exact $@ $^
	trace $@ $^

# Sub-patches and abstractions: hvcc's search order (declare -path, a name with a folder), $0 / $N, several
# loadbangs in hvcc's order.
ctlvec-test-subpatch-hvcc: golden/hvcc/ctlvec-test-subpatch.out
	exact $@ $^
	trace $@ $^

ctlvec-test-declare-hvcc: golden/hvcc/ctlvec-test-declare.out
	exact $@ $^
	trace $@ $^

ctlvec-test-local-search-hvcc: golden/hvcc/ctlvec-test-local-search.out
	exact $@ $^
	trace $@ $^

ctlvec-test-dollar_arg-hvcc: golden/hvcc/ctlvec-test-dollar_arg.out
	exact $@ $^
	trace $@ $^

ctlvec-test-route-hvcc: golden/hvcc/ctlvec-test-route.out
	exact $@ $^
	trace $@ $^

ctlvec-test-loadbang-hvcc: golden/hvcc/ctlvec-test-loadbang.out
	exact $@ $^
	trace $@ $^

ctlvec-test-top_level_dollar_args-hvcc: golden/hvcc/ctlvec-test-top_level_dollar_args.out
	exact $@ $^
	trace $@ $^

# Control tables: table, #X array, tabread, tabwrite.
ctlvec-test-table-hvcc: golden/hvcc/ctlvec-test-table.out
	exact $@ $^
	trace $@ $^

ctlvec-test-tabread-hvcc: golden/hvcc/ctlvec-test-tabread.out
	exact $@ $^
	trace $@ $^

ctlvec-test-tabwrite-hvcc: golden/hvcc/ctlvec-test-tabwrite.out
	exact $@ $^
	trace $@ $^

ctlvec-test-array-hvcc: golden/hvcc/ctlvec-test-array.out
	exact $@ $^
	trace $@ $^

ctlvec-test-variable_args-hvcc: golden/hvcc/ctlvec-test-variable_args.out
	exact $@ $^
	trace $@ $^

ctlvec-test-tabwrite_hv_table-hvcc: golden/hvcc/ctlvec-test-tabwrite_hv_table.out
	exact $@ $^
	trace $@ $^

ctlvec-test-extern_table-hvcc: golden/hvcc/ctlvec-test-extern_table.out
	exact $@ $^
	trace $@ $^

ctlvec-test-array_long-hvcc: golden/hvcc/ctlvec-test-array_long.out
	exact $@ $^
	trace $@ $^

# GUI value objects, a receive with no in-patch sender, signal to control (snapshot~, a sub-patch's inlet~,
# threshold~), poly.
ctlvec-test-float-hvcc: golden/hvcc/ctlvec-test-float.out
	exact $@ $^
	trace $@ $^

ctlvec-test-gui-hvcc: golden/hvcc/ctlvec-test-gui.out
	exact $@ $^
	trace $@ $^

ctlvec-test-gui-send-receive-hvcc: golden/hvcc/ctlvec-test-gui-send-receive.out
	exact $@ $^
	trace $@ $^

ctlvec-test-inlet-hvcc: golden/hvcc/ctlvec-test-inlet.out
	exact $@ $^
	trace $@ $^

ctlvec-test-threshold-hvcc: golden/hvcc-f122880/ctlvec-test-threshold.out
	exact $@ $^
	trace $@ $^

ctlvec-test-poly-hvcc: golden/hvcc/ctlvec-test-poly.out
	exact $@ $^
	trace $@ $^

# hvcc's expect-error / expect-warning vectors. The four hvcc refuses pdlang refuses too, with a diagnostic naming
# hvcc's own cause (no golden: hvcc builds no C).
ctlvec-test-pack_wrong_args-hvcc:
	refused $@ $^ '`pack` argument 1 is not supported (hvcc: ERROR_PACK_FLOAT_ARGUMENTS)'

# The same patch in libpd and pdlang mode vs libpd: Pd builds `[pack s f]` (a symbol slot), `[pack a]` and
# `[pack l]` (a float slot holding 0 each, with Pd's "bad type" post at creation, which pdlang does not make).
ctlvec-test-pack_wrong_args-libpd ctlvec-test-pack_wrong_args-pdlang: golden/libpd/ctlvec-test-pack_wrong_args.out
	exact $@ $^
	trace-except $@ $^ '^error: pack: .*: bad type'

ctlvec-test-trigger_invalid_args-hvcc:
	refused $@ $^ 'trigger cast `e` is not supported (only a, b, f): hvcc rejects it too (ERROR_TRIGGER_ABFS'

ctlvec-test-extern_names_capitals-hvcc:
	refused $@ $^ 'conflicting input parameter names `1_Test` and `1_test` (extern names become capitalised enums; capital letters may not be the only difference): hvcc rejects it too'

ctlvec-test-top_level_lets-hvcc:
	refused $@ $^ 'top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'

# An empty message box: hvcc warns and compiles it, and so does pdlang (the trace vs hvcc's).
ctlvec-test-empty_message-hvcc: golden/hvcc/ctlvec-test-empty_message.out
	exact $@ $^
	trace $@ $^

# An argless tabread: hvcc refuses it (ERROR_MISSING_REQUIRED_ARGUMENT); the box has no connection and no name, so
# pdlang drops it with its `dropped-box` warning (docs/CLI.md "Warnings") and compiles the patch.
ctlvec-test-tabread_no_args-hvcc:
	warned $@ $^ '`tabread` (object 10): an unconnected, unnamed `tabread` box has no effect without input: dropped'
