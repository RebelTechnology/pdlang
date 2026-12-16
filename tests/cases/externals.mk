# Pd's own C externals of extra/ the compiler builds in (`lrshift~`, `bob~`, `choice`: externals/descriptors/) in libpd
# and pdlang mode, vs libpd running the real external (the image's libpd.a carries all three). The compiled patch calls
# the external's own C through the externals runtime the object carries: tools/render.sh links, for each `<class>_setup` the
# object leaves undefined, the class's C from externals/src/<library>/, built with libpd.a's flags (-O3 -ffast-math)
# when libpd.a defines the class, so every row matches Pd bit for bit. One rule per patch; each row checks the audio
# (`exact`) and the print trace (`trace`). No row needs --ext-path; the two `_zz` patches (p249_zz_core_units,
# p250_zzz_core_control, between them all three classes) and the `pextlib` ones are built with
# --ext-path=externals/descriptors (their EXT_PATH arguments), the copies of the built-in descriptors a library user
# passes, which leave the classes built in (docs/DESIGN-externals.md 2.10). hvcc mode refuses these classes and has
# no row here.
# The externals of another library (cyclone's, the pdlang-cyclone repo) are that library's tests (ci/run.sh cyclone-ext).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_PATH.p249_zz_core_units := externals/descriptors
EXT_PATH.p250_zzz_core_control := externals/descriptors
HOST_BLOCKS.p252f_series := 37 32 480
EXT_PATH.pextlib_c_lrshift_phasor := externals/descriptors
EXT_PATH.pextlib_d_lrshift_noise := externals/descriptors
EXT_PATH.pextlib_e_lrshift_sig := externals/descriptors
EXT_PATH.pextlib_f_choice_heapfull := externals/descriptors
EXT_LIB.pextlib_c_lrshift_phasor := 1
EXT_LIB.pextlib_d_lrshift_noise := 1
EXT_LIB.pextlib_e_lrshift_sig := 1
EXT_LIB.pextlib_f_choice_heapfull := 1
HOST_HEAP.p364_heap_below_min := 16384

# p251: lrshift~: shifts 0, 1, 16, 63 (the largest in a block), 64 and 100 (past it), -5 and -64, no argument, a chain
# of two, a host message ([r fq], p251k_hostfreq.events) driving the source's frequency and the unit inside a [pd sub]
# sub-patch; the sources are phasor~, osc~ and noise~, the source on the dac~'s left inlet and the unit's output on the
# right.
p251a_shift0-libpd p251a_shift0-pdlang: golden/libpd/p251a_shift0.out
	exact $@ $^
	trace $@ $^

p251b_shift1-libpd p251b_shift1-pdlang: golden/libpd/p251b_shift1.out
	exact $@ $^
	trace $@ $^

p251c_shift16-libpd p251c_shift16-pdlang: golden/libpd/p251c_shift16.out
	exact $@ $^
	trace $@ $^

p251d_shift63-libpd p251d_shift63-pdlang: golden/libpd/p251d_shift63.out
	exact $@ $^
	trace $@ $^

p251e_shift64-libpd p251e_shift64-pdlang: golden/libpd/p251e_shift64.out
	exact $@ $^
	trace $@ $^

p251f_shift100-libpd p251f_shift100-pdlang: golden/libpd/p251f_shift100.out
	exact $@ $^
	trace $@ $^

p251g_shiftm5-libpd p251g_shiftm5-pdlang: golden/libpd/p251g_shiftm5.out
	exact $@ $^
	trace $@ $^

p251h_shiftm64-libpd p251h_shiftm64-pdlang: golden/libpd/p251h_shiftm64.out
	exact $@ $^
	trace $@ $^

p251i_noarg-libpd p251i_noarg-pdlang: golden/libpd/p251i_noarg.out
	exact $@ $^
	trace $@ $^

p251j_chain-libpd p251j_chain-pdlang: golden/libpd/p251j_chain.out
	exact $@ $^
	trace $@ $^

p251k_hostfreq-libpd p251k_hostfreq-pdlang: golden/libpd/p251k_hostfreq.out
	exact $@ $^
	trace $@ $^

p251l_subpatch-libpd p251l_subpatch-pdlang: golden/libpd/p251l_subpatch.out
	exact $@ $^
	trace $@ $^

# p252: bob~: noise~ / phasor~ through cutoff and resonance floats (0.3 / 0.5, a resonance of 3.9 near self-oscillation,
# resonance 0 with the cutoff at 0 and at 100000), a swept cutoff (phasor~) and a swept resonance (line~), two in
# series, after lrshift~ 5, no inlet connected, signals into all three inlets, a host message ([r fq],
# p252j_hostfreq.events) driving the source, the unit inside a [pd sub] sub-patch and an extra creation argument
# (dropped as Pd does). bob~ is a double-precision solver whose last bits differ between a fast-math and an IEEE build,
# so its C is built with libpd.a's flags (-O3 -ffast-math).
p252a_noise_floats-libpd p252a_noise_floats-pdlang: golden/libpd/p252a_noise_floats.out
	exact $@ $^
	trace $@ $^

p252b_highres-libpd p252b_highres-pdlang: golden/libpd/p252b_highres.out
	exact $@ $^
	trace $@ $^

p252c_cut0_res0-libpd p252c_cut0_res0-pdlang: golden/libpd/p252c_cut0_res0.out
	exact $@ $^
	trace $@ $^

p252d_sweepcut-libpd p252d_sweepcut-pdlang: golden/libpd/p252d_sweepcut.out
	exact $@ $^
	trace $@ $^

p252e_sweepres-libpd p252e_sweepres-pdlang: golden/libpd/p252e_sweepres.out
	exact $@ $^
	trace $@ $^

p252f_series-libpd p252f_series-pdlang: golden/libpd/p252f_series.out
	exact $@ $^
	trace $@ $^

p252g_lrshift_bob-libpd p252g_lrshift_bob-pdlang: golden/libpd/p252g_lrshift_bob.out
	exact $@ $^
	trace $@ $^

p252h_unconnected-libpd p252h_unconnected-pdlang: golden/libpd/p252h_unconnected.out
	exact $@ $^
	trace $@ $^

p252i_threesignals-libpd p252i_threesignals-pdlang: golden/libpd/p252i_threesignals.out
	exact $@ $^
	trace $@ $^

p252j_hostfreq-libpd p252j_hostfreq-pdlang: golden/libpd/p252j_hostfreq.out
	exact $@ $^
	trace $@ $^

p252k_subpatch-libpd p252k_subpatch-pdlang: golden/libpd/p252k_subpatch.out
	exact $@ $^
	trace $@ $^

p252l_extraarg-libpd p252l_extraarg-pdlang: golden/libpd/p252l_extraarg.out
	exact $@ $^
	trace $@ $^

p252m_cutbig_res0-libpd p252m_cutbig_res0-pdlang: golden/libpd/p252m_cutbig_res0.out
	exact $@ $^
	trace $@ $^

# p259: choice, a control-only class: the run-time queue calls its methods and its outlet runs the downstream at once.
# Each row's wet channel is osc~ 330 times a sig~ of (the last index + 1.5) * 0.25: three adds (one short list) then
# lists, no template, clear, print (its posts are trace lines), choice 1 and the same list repeated, two boxes, a bang
# and floats, a [metro] counter through [pack] and through a message box, the outlet into two [print]s in both orders
# and with a [del] chain between them in both orders, and host floats into the inlet (p259o_host_float.events, at tick
# starts, so both modes agree).
p259a_add3_lists-libpd p259a_add3_lists-pdlang: golden/libpd/p259a_add3_lists.out
	exact $@ $^
	trace $@ $^

p259b_no_template-libpd p259b_no_template-pdlang: golden/libpd/p259b_no_template.out
	exact $@ $^
	trace $@ $^

p259c_clear-libpd p259c_clear-pdlang: golden/libpd/p259c_clear.out
	exact $@ $^
	trace $@ $^

p259d_print-libpd p259d_print-pdlang: golden/libpd/p259d_print.out
	exact $@ $^
	trace $@ $^

p259e_nonrepeat-libpd p259e_nonrepeat-pdlang: golden/libpd/p259e_nonrepeat.out
	exact $@ $^
	trace $@ $^

p259f_repeat-libpd p259f_repeat-pdlang: golden/libpd/p259f_repeat.out
	exact $@ $^
	trace $@ $^

p259g_two_boxes-libpd p259g_two_boxes-pdlang: golden/libpd/p259g_two_boxes.out
	exact $@ $^
	trace $@ $^

p259h_bang_float-libpd p259h_bang_float-pdlang: golden/libpd/p259h_bang_float.out
	exact $@ $^
	trace $@ $^

p259i_metro_pack-libpd p259i_metro_pack-pdlang: golden/libpd/p259i_metro_pack.out
	exact $@ $^
	trace $@ $^

p259j_metro_msgbox-libpd p259j_metro_msgbox-pdlang: golden/libpd/p259j_metro_msgbox.out
	exact $@ $^
	trace $@ $^

p259k_order_ab-libpd p259k_order_ab-pdlang: golden/libpd/p259k_order_ab.out
	exact $@ $^
	trace $@ $^

p259l_order_ba-libpd p259l_order_ba-pdlang: golden/libpd/p259l_order_ba.out
	exact $@ $^
	trace $@ $^

p259m_delay_chain-libpd p259m_delay_chain-pdlang: golden/libpd/p259m_delay_chain.out
	exact $@ $^
	trace $@ $^

p259n_delay_chain_ba-libpd p259n_delay_chain_ba-pdlang: golden/libpd/p259n_delay_chain_ba.out
	exact $@ $^
	trace $@ $^

p259o_host_float-libpd p259o_host_float-pdlang: golden/libpd/p259o_host_float.out
	exact $@ $^
	trace $@ $^

# p259z: choice's heap cap (docs/DESIGN-compat.md `ext-heap-cap`; libpd has none): a [metro 1] sends about 750 adds,
# the runtime's heap holds 372 templates, and the `list 1 0` at 800 ms answers from them (`idx: 0`). The audio, whose wet
# channel follows the index, matches Pd bit for bit. The trace is checked with pdlang's one line Pd does not post
# (`pdlang: choice heap full (16412 bytes requested), message dropped`, at 372 ms) left out (`trace-extra`); the
# rest, `idx: 0` at 800 ms, is line-exact.
p259z_heap_cap-libpd p259z_heap_cap-pdlang: golden/libpd/p259z_heap_cap.out
	exact $@ $^
	trace-extra $@ $^ "^pdlang: choice heap full \(16412 bytes requested\), message dropped"

# p364: the host's heap below the boxes' minimum (HOST_HEAP 16384, the minimum 16400): `pdlang_init_blocks` posts it
# to the print hook tests/host.c gives before the init, the one line of pdlang's trace Pd, with no heap, lacks
# (`trace-extra`). The choice of p250_zzz_core_control still takes its one template, so its `out: 0` and the audio
# match Pd exactly.
p364_heap_below_min-libpd p364_heap_below_min-pdlang: golden/libpd/p364_heap_below_min.out
	exact $@ $^
	trace-extra $@ $^ "^pdlang: the externals heap is 16384 bytes, the patch's boxes need at least 16400"

# p249:lrshift~ on a phasor~ or osc~ source into both dac~ inlets (the source on the left, the unit on the right):
# shifts 1, 16, 64, 100 (past a block), -5 and -64 and no argument, beside p251's; p249_zz_core_units chains
# lrshift~ 3 into a bob~ set from a [loadbang] (cutoff 900, resonance 2), both built-in units in one patch.
p249_b_shift1-libpd p249_b_shift1-pdlang: golden/libpd/p249_b_shift1.out
	exact $@ $^
	trace $@ $^

p249_c_shift16-libpd p249_c_shift16-pdlang: golden/libpd/p249_c_shift16.out
	exact $@ $^
	trace $@ $^

p249_e_shift64-libpd p249_e_shift64-pdlang: golden/libpd/p249_e_shift64.out
	exact $@ $^
	trace $@ $^

p249_f_shift100-libpd p249_f_shift100-pdlang: golden/libpd/p249_f_shift100.out
	exact $@ $^
	trace $@ $^

p249_g_shiftm5-libpd p249_g_shiftm5-pdlang: golden/libpd/p249_g_shiftm5.out
	exact $@ $^
	trace $@ $^

p249_h_shiftm64-libpd p249_h_shiftm64-pdlang: golden/libpd/p249_h_shiftm64.out
	exact $@ $^
	trace $@ $^

p249_i_noarg-libpd p249_i_noarg-pdlang: golden/libpd/p249_i_noarg.out
	exact $@ $^
	trace $@ $^

p249_zz_core_units-libpd p249_zz_core_units-pdlang: golden/libpd/p249_zz_core_units.out
	exact $@ $^
	trace $@ $^

# p250: bob~ on noise~ or phasor~ (the source on dac~'s left inlet, bob~'s output on the right) with its cutoff and
# resonance set by [loadbang] messages, beside p252's: a constant pair (1000, 2), a phasor~-swept cutoff signal (200 to
# 2200, resonance 1.5), a high resonance (3.9), two in series, lrshift~ 8 before it, a float into each of its three
# inlets and no signal into the first (0.5 as its input, cutoff 700, resonance 0) and a negative resonance (-1);
# p250_zzz_core_control sends `choice` an `add 1 0 0` and a `1 0 0` from a [loadbang] and prints its answer, an
# osc~ 330 tone on dac~'s left inlet.
p250_a_constpair-libpd p250_a_constpair-pdlang: golden/libpd/p250_a_constpair.out
	exact $@ $^
	trace $@ $^

p250_b_sweep-libpd p250_b_sweep-pdlang: golden/libpd/p250_b_sweep.out
	exact $@ $^
	trace $@ $^

p250_c_highres-libpd p250_c_highres-pdlang: golden/libpd/p250_c_highres.out
	exact $@ $^
	trace $@ $^

p250_d_series-libpd p250_d_series-pdlang: golden/libpd/p250_d_series.out
	exact $@ $^
	trace $@ $^

p250_e_lrshiftbob-libpd p250_e_lrshiftbob-pdlang: golden/libpd/p250_e_lrshiftbob.out
	exact $@ $^
	trace $@ $^

p250_i_floatseach-libpd p250_i_floatseach-pdlang: golden/libpd/p250_i_floatseach.out
	exact $@ $^
	trace $@ $^

p250_j_negres-libpd p250_j_negres-pdlang: golden/libpd/p250_j_negres.out
	exact $@ $^
	trace $@ $^

p250_zzz_core_control-libpd p250_zzz_core_control-pdlang: golden/libpd/p250_zzz_core_control.out
	exact $@ $^
	trace $@ $^

# A method call of a C external with signal outlets, from a [loadbang] message, on the run-time queue: `saturation 3`
# into bob~, and `clear` into lrshift~, which has no `clear` method (Pd's post `lrshift~: no method for 'clear'`, in
# the trace). More shapes: cases/xmeth.mk.
p250_k_bob_saturation-libpd p250_k_bob_saturation-pdlang: golden/libpd/p250_k_bob_saturation.out
	exact $@ $^
	trace $@ $^

p250_l_lrshift_nomethod-libpd p250_l_lrshift_nomethod-pdlang: golden/libpd/p250_l_lrshift_nomethod.out
	exact $@ $^
	trace $@ $^

# pextlib: the patches a user links with the C externals library of externals/build.sh (docs/USER-GUIDE.md "C
# externals"): lrshift~ 5 on a phasor~, lrshift~ -3 on a noise~, lrshift~ 1 on a phasor~ times a sig~, and a choice
# whose heap fills (a [metro 1] adds a 10-float template every ms; a `list 1 0` at 800 ms). Each is built as the
# library's user builds it, with --ext-path=externals/descriptors (the built-in classes stay built in), and has
# EXT_LIB, so its pdlang row also derives the library rows (tools/cases.py ext_lib_rows): the native build linked
# with the native library against the row's own render, its wasm32 build with the wasm32 library bit for bit against
# that, and its thumbv7em build with the OWL device flags linked with the arm library, with the `header` check.
# pextlib_f's trace is checked with pdlang's heap-full post (docs/DESIGN-compat.md `ext-heap-cap`; Pd has no cap)
# left out, as p259z_heap_cap's.
pextlib_c_lrshift_phasor-libpd pextlib_c_lrshift_phasor-pdlang: golden/libpd/pextlib_c_lrshift_phasor.out
	exact $@ $^
	trace $@ $^

pextlib_d_lrshift_noise-libpd pextlib_d_lrshift_noise-pdlang: golden/libpd/pextlib_d_lrshift_noise.out
	exact $@ $^
	trace $@ $^

pextlib_e_lrshift_sig-libpd pextlib_e_lrshift_sig-pdlang: golden/libpd/pextlib_e_lrshift_sig.out
	exact $@ $^
	trace $@ $^

pextlib_f_choice_heapfull-libpd pextlib_f_choice_heapfull-pdlang: golden/libpd/pextlib_f_choice_heapfull.out
	exact $@ $^
	trace-extra $@ $^ "^pdlang: choice heap full \(16412 bytes requested\), message dropped"
