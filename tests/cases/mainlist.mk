# A list into the main signal inlet of a signal object with more inlets. Pd's `obj_list` (`src/m_obj.c`) sends atoms 2..
# to the inlets 1.. and then atom 1 to the main inlet, so a list `300 0.25` sets `osc~`'s frequency and its phase. The
# host bangs `[r pin]` once (each patch's `.events` file), which sends the list on the run-time queue. Each row checks
# the audio and the trace in libpd and pdlang mode vs libpd; a source pdlang does not lower is a `refused` row.
# `p387_c_`: one row per class, from a message box; `p387_s_`: one per source; `p387_e_`: the edges; `p387_x_`: refused.

# The signal binops with an argument: the list's second float is the right operand.
p387_c_add-libpd p387_c_add-pdlang: golden/libpd/p387_c_add.out
	exact $@ $^
	trace $@ $^

p387_c_sub-libpd p387_c_sub-pdlang: golden/libpd/p387_c_sub.out
	exact $@ $^
	trace $@ $^

p387_c_mul-libpd p387_c_mul-pdlang: golden/libpd/p387_c_mul.out
	exact $@ $^
	trace $@ $^

p387_c_div-libpd p387_c_div-pdlang: golden/libpd/p387_c_div.out
	exact $@ $^
	trace $@ $^

p387_c_max-libpd p387_c_max-pdlang: golden/libpd/p387_c_max.out
	exact $@ $^
	trace $@ $^

p387_c_min-libpd p387_c_min-pdlang: golden/libpd/p387_c_min.out
	exact $@ $^
	trace $@ $^

p387_c_pow-libpd p387_c_pow-pdlang: golden/libpd/p387_c_pow.out
	exact $@ $^
	trace $@ $^

# `log~` without an argument (`8 4`: the base into its signal inlet 1), and `dac~`'s two channels.
p387_c_log-libpd p387_c_log-pdlang: golden/libpd/p387_c_log.out
	exact $@ $^
	trace $@ $^

p387_c_dac-libpd p387_c_dac-pdlang: golden/libpd/p387_c_dac.out
	exact $@ $^
	trace $@ $^

# The oscillators: the frequency and the phase.
p387_c_osc-libpd p387_c_osc-pdlang: golden/libpd/p387_c_osc.out
	exact $@ $^
	trace $@ $^

p387_c_phasor-libpd p387_c_phasor-pdlang: golden/libpd/p387_c_phasor.out
	exact $@ $^
	trace $@ $^

p387_c_tabosc4-libpd p387_c_tabosc4-pdlang: golden/libpd/p387_c_tabosc4.out
	exact $@ $^
	trace $@ $^

# The filters, an `osc~` on the main inlet: Pd ignores the list's first float there and takes the others (the cutoff,
# `bp~`'s and `vcf~`'s q, `slop~`'s five).
p387_c_lop-libpd p387_c_lop-pdlang: golden/libpd/p387_c_lop.out
	exact $@ $^
	trace $@ $^

p387_c_hip-libpd p387_c_hip-pdlang: golden/libpd/p387_c_hip.out
	exact $@ $^
	trace $@ $^

p387_c_bp-libpd p387_c_bp-pdlang: golden/libpd/p387_c_bp.out
	exact $@ $^
	trace $@ $^

p387_c_vcf-libpd p387_c_vcf-pdlang: golden/libpd/p387_c_vcf.out
	exact $@ $^
	trace $@ $^

p387_c_slop-libpd p387_c_slop-pdlang: golden/libpd/p387_c_slop.out
	exact $@ $^
	trace $@ $^

p387_c_clip-libpd p387_c_clip-pdlang: golden/libpd/p387_c_clip.out
	exact $@ $^
	trace $@ $^

# The raw filters, real (two inlets) and complex (four), an `osc~` on the main inlet.
p387_c_rpole-libpd p387_c_rpole-pdlang: golden/libpd/p387_c_rpole.out
	exact $@ $^
	trace $@ $^

p387_c_rzero-libpd p387_c_rzero-pdlang: golden/libpd/p387_c_rzero.out
	exact $@ $^
	trace $@ $^

p387_c_rzerorev-libpd p387_c_rzerorev-pdlang: golden/libpd/p387_c_rzerorev.out
	exact $@ $^
	trace $@ $^

p387_c_cpole-libpd p387_c_cpole-pdlang: golden/libpd/p387_c_cpole.out
	exact $@ $^
	trace $@ $^

p387_c_czero-libpd p387_c_czero-pdlang: golden/libpd/p387_c_czero.out
	exact $@ $^
	trace $@ $^

p387_c_czerorev-libpd p387_c_czerorev-pdlang: golden/libpd/p387_c_czerorev.out
	exact $@ $^
	trace $@ $^

# `samphold~` (value and control), `tabread4~` (index and onset), `fft~` and `ifft~` (real and imaginary part).
p387_c_samph-libpd p387_c_samph-pdlang: golden/libpd/p387_c_samph.out
	exact $@ $^
	trace $@ $^

p387_c_tabread4-libpd p387_c_tabread4-pdlang: golden/libpd/p387_c_tabread4.out
	exact $@ $^
	trace $@ $^

p387_c_fft-libpd p387_c_fft-pdlang: golden/libpd/p387_c_fft.out
	exact $@ $^
	trace $@ $^

p387_c_ifft-libpd p387_c_ifft-pdlang: golden/libpd/p387_c_ifft.out
	exact $@ $^
	trace $@ $^

# `300 0.25` into `osc~` through a `;` message and its receive, `s` and `r`, `t l`, `t a`, `list`, `spigot` and `pack`.
p387_s_semi-libpd p387_s_semi-pdlang: golden/libpd/p387_s_semi.out
	exact $@ $^
	trace $@ $^

p387_s_sendr-libpd p387_s_sendr-pdlang: golden/libpd/p387_s_sendr.out
	exact $@ $^
	trace $@ $^

p387_s_trigl-libpd p387_s_trigl-pdlang: golden/libpd/p387_s_trigl.out
	exact $@ $^
	trace $@ $^

p387_s_triga-libpd p387_s_triga-pdlang: golden/libpd/p387_s_triga.out
	exact $@ $^
	trace $@ $^

p387_s_list-libpd p387_s_list-pdlang: golden/libpd/p387_s_list.out
	exact $@ $^
	trace $@ $^

p387_s_gate-libpd p387_s_gate-pdlang: golden/libpd/p387_s_gate.out
	exact $@ $^
	trace $@ $^

p387_s_pack-libpd p387_s_pack-pdlang: golden/libpd/p387_s_pack.out
	exact $@ $^
	trace $@ $^

# A receive named by a dollar argument (`[; $1 300 0.25(`), a message box of dollar arguments (`[$1 $2(`), the outlets
# of `list append`, `list split`, `list store` and of `route` (a float, a word, no match), `array get` and `text get`.
p387_e_dyn-libpd p387_e_dyn-pdlang: golden/libpd/p387_e_dyn.out
	exact $@ $^
	trace $@ $^

p387_e_dol-libpd p387_e_dol-pdlang: golden/libpd/p387_e_dol.out
	exact $@ $^
	trace $@ $^

p387_e_append-libpd p387_e_append-pdlang: golden/libpd/p387_e_append.out
	exact $@ $^
	trace $@ $^

p387_e_splitr-libpd p387_e_splitr-pdlang: golden/libpd/p387_e_splitr.out
	exact $@ $^
	trace $@ $^

p387_e_store-libpd p387_e_store-pdlang: golden/libpd/p387_e_store.out
	exact $@ $^
	trace $@ $^

p387_e_route-libpd p387_e_route-pdlang: golden/libpd/p387_e_route.out
	exact $@ $^
	trace $@ $^

p387_e_routew-libpd p387_e_routew-pdlang: golden/libpd/p387_e_routew.out
	exact $@ $^
	trace $@ $^

p387_e_routerej-libpd p387_e_routerej-pdlang: golden/libpd/p387_e_routerej.out
	exact $@ $^
	trace $@ $^

p387_e_arrget-libpd p387_e_arrget-pdlang: golden/libpd/p387_e_arrget.out
	exact $@ $^
	trace $@ $^

p387_e_txtget-libpd p387_e_txtget-pdlang: golden/libpd/p387_e_txtget.out
	exact $@ $^
	trace $@ $^

# A `listbox` with a receive and a send name, and `text sequence`'s line (`line 0, step` over the text `300 0.25`).
p387_e_listbox-libpd p387_e_listbox-pdlang: golden/libpd/p387_e_listbox.out
	exact $@ $^
	trace $@ $^

p387_e_textseq-libpd p387_e_textseq-pdlang: golden/libpd/p387_e_textseq.out
	exact $@ $^
	trace $@ $^

# The object, and the message box, in a sub-patch; a list that enters a cycle of `spigot` and `t l l`.
p387_e_sub-libpd p387_e_sub-pdlang: golden/libpd/p387_e_sub.out
	exact $@ $^
	trace $@ $^

p387_e_subout-libpd p387_e_subout-pdlang: golden/libpd/p387_e_subout.out
	exact $@ $^
	trace $@ $^

p387_e_loop-libpd p387_e_loop-pdlang: golden/libpd/p387_e_loop.out
	exact $@ $^
	trace $@ $^

# A signal on both inlets of `lop~`: Pd reads neither float.
p387_e_two-libpd p387_e_two-pdlang: golden/libpd/p387_e_two.out
	exact $@ $^
	trace $@ $^

# A method and a list in one box: `clear` into `hip~` and `bp~`, `set` into `rpole~`, `ft1` into `osc~` (the phase).
p387_e_clrhip-libpd p387_e_clrhip-pdlang: golden/libpd/p387_e_clrhip.out
	exact $@ $^
	trace $@ $^

p387_e_clrbp-libpd p387_e_clrbp-pdlang: golden/libpd/p387_e_clrbp.out
	exact $@ $^
	trace $@ $^

p387_e_setrp-libpd p387_e_setrp-pdlang: golden/libpd/p387_e_setrp.out
	exact $@ $^
	trace $@ $^

p387_e_ft1osc-libpd p387_e_ft1osc-pdlang: golden/libpd/p387_e_ft1osc.out
	exact $@ $^
	trace $@ $^

# A symbol atom in the list, at an inlet 1.. (`300 foo`, `0 foo 5`: "inlet: expected 'float' but got 'symbol'") and at
# the main inlet (`list foo 0.25`: "osc~: no method for 'symbol'"), and a word `osc~` has no method for beside a list.
# The other inlets take their floats, and the trace holds Pd's line.
p387_e_sym2-libpd p387_e_sym2-pdlang: golden/libpd/p387_e_sym2.out
	exact $@ $^
	trace $@ $^

p387_e_sym3-libpd p387_e_sym3-pdlang: golden/libpd/p387_e_sym3.out
	exact $@ $^
	trace $@ $^

p387_e_symhead-libpd p387_e_symhead-pdlang: golden/libpd/p387_e_symhead.out
	exact $@ $^
	trace $@ $^

p387_e_badword-libpd p387_e_badword-pdlang: golden/libpd/p387_e_badword.out
	exact $@ $^
	trace $@ $^

# Refused by name: `[clear, 0 2000(` into `lop~`, whose cutoff inlet is then driven while `clear` resets its state;
# `set` beside a list into `tabread4~` and `slop~`; a list into `threshold~`; a list whose length `list append`'s right
# inlet sets at run time; a `pack` whose symbol slot is stored at run time.
p387_x_clrbox-libpd p387_x_clrbox-pdlang:
	refused $@ $^ 'lop~ (object 3) `clear` (from a box the compiler adds) with a signal cutoff is not supported'

p387_x_settab-libpd p387_x_settab-pdlang:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `msg` (object 5) outlet 0 -> `tabread4~` (object 4) inlet 0'

p387_x_setslop-libpd p387_x_setslop-pdlang:
	refused $@ $^ '`slop~` (object 3): the `set` message is not lowered'

p387_x_thresh-libpd p387_x_thresh-pdlang:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `msg` (object 4) outlet 0 -> `threshold~` (object 3) inlet 0'

p387_x_apright-libpd p387_x_apright-pdlang:
	refused $@ $^ '`list append`: a run-time right inlet is not lowered by pdlang'

p387_x_packs-libpd p387_x_packs-pdlang:
	refused $@ $^ 'a run-time symbol (a `symbol` box'

# The same rule for `expr~`, `fexpr~` and the control classes without a list method (`swap`, `int`, `moses`, `metro`):
# `p388_c_`: one row per class, from a message box; `p388_s_`: one per source, a list `1 60` into `expr~`, `swap`, `int`,
# `moses` and `metro` at once; `p388_e_`: the edges; `p388_x_`: refused.

# `expr~` and `fexpr~`: two and three inlets, a signal inlet (`$v2`, `$x2`) and a float inlet (`$f2`).
p388_c_expr-libpd p388_c_expr-pdlang: golden/libpd/p388_c_expr.out
	exact $@ $^
	trace $@ $^

p388_c_expr3-libpd p388_c_expr3-pdlang: golden/libpd/p388_c_expr3.out
	exact $@ $^
	trace $@ $^

p388_c_fexpr-libpd p388_c_fexpr-pdlang: golden/libpd/p388_c_fexpr.out
	exact $@ $^
	trace $@ $^

p388_c_fexprx-libpd p388_c_fexprx-pdlang: golden/libpd/p388_c_fexprx.out
	exact $@ $^
	trace $@ $^

# `swap` / `fswap` (the right value), `int` / `i` (the first float is sent), `moses` (the split point) and `metro` (the
# interval).
p388_c_swap-libpd p388_c_swap-pdlang: golden/libpd/p388_c_swap.out
	exact $@ $^
	trace $@ $^

p388_c_fswap-libpd p388_c_fswap-pdlang: golden/libpd/p388_c_fswap.out
	exact $@ $^
	trace $@ $^

p388_c_int-libpd p388_c_int-pdlang: golden/libpd/p388_c_int.out
	exact $@ $^
	trace $@ $^

p388_c_i-libpd p388_c_i-pdlang: golden/libpd/p388_c_i.out
	exact $@ $^
	trace $@ $^

p388_c_moses-libpd p388_c_moses-pdlang: golden/libpd/p388_c_moses.out
	exact $@ $^
	trace $@ $^

p388_c_metro-libpd p388_c_metro-pdlang: golden/libpd/p388_c_metro.out
	exact $@ $^
	trace $@ $^

# A message box, a `;` message and its receive, `s` and `r`, `t l`, `t a`, `list`, `spigot`, `pack`, and a message box
# `loadbang` fires.
p388_s_msg-libpd p388_s_msg-pdlang: golden/libpd/p388_s_msg.out
	exact $@ $^
	trace $@ $^

p388_s_semi-libpd p388_s_semi-pdlang: golden/libpd/p388_s_semi.out
	exact $@ $^
	trace $@ $^

p388_s_sendr-libpd p388_s_sendr-pdlang: golden/libpd/p388_s_sendr.out
	exact $@ $^
	trace $@ $^

p388_s_trigl-libpd p388_s_trigl-pdlang: golden/libpd/p388_s_trigl.out
	exact $@ $^
	trace $@ $^

p388_s_triga-libpd p388_s_triga-pdlang: golden/libpd/p388_s_triga.out
	exact $@ $^
	trace $@ $^

p388_s_list-libpd p388_s_list-pdlang: golden/libpd/p388_s_list.out
	exact $@ $^
	trace $@ $^

p388_s_gate-libpd p388_s_gate-pdlang: golden/libpd/p388_s_gate.out
	exact $@ $^
	trace $@ $^

p388_s_pack-libpd p388_s_pack-pdlang: golden/libpd/p388_s_pack.out
	exact $@ $^
	trace $@ $^

p388_s_load-libpd p388_s_load-pdlang: golden/libpd/p388_s_load.out
	exact $@ $^
	trace $@ $^

# A bang beside the list calls the class's bang: `[0 100, bang(` into `metro`, `[1 2 3, bang, 5(` into `swap`, `int` from
# one box and through one `[t a]`, and into `swap` from another sender of the receive's name. `moses` has none and posts.
p388_e_bangbox-libpd p388_e_bangbox-pdlang: golden/libpd/p388_e_bangbox.out
	exact $@ $^
	trace $@ $^

p388_e_swap3-libpd p388_e_swap3-pdlang: golden/libpd/p388_e_swap3.out
	exact $@ $^
	trace $@ $^

p388_e_intset-libpd p388_e_intset-pdlang: golden/libpd/p388_e_intset.out
	exact $@ $^
	trace $@ $^

p388_e_intbang-libpd p388_e_intbang-pdlang: golden/libpd/p388_e_intbang.out
	exact $@ $^
	trace $@ $^

p388_e_name-libpd p388_e_name-pdlang: golden/libpd/p388_e_name.out
	exact $@ $^
	trace $@ $^

p388_e_mosbang-libpd p388_e_mosbang-pdlang: golden/libpd/p388_e_mosbang.out
	exact $@ $^
	trace $@ $^

# A method beside the list: `metro`'s `stop` (in one box with the list, whose new interval counts from its first bang,
# and through a `[t a]`) and `ft1`, `int`'s `send`. A list that `route` passes on into `moses`.
p388_e_stopbox-libpd p388_e_stopbox-pdlang: golden/libpd/p388_e_stopbox.out
	exact $@ $^
	trace $@ $^

p388_e_stop-libpd p388_e_stop-pdlang: golden/libpd/p388_e_stop.out
	exact $@ $^
	trace $@ $^

p388_e_ft1-libpd p388_e_ft1-pdlang: golden/libpd/p388_e_ft1.out
	exact $@ $^
	trace $@ $^

p388_e_intsend-libpd p388_e_intsend-pdlang: golden/libpd/p388_e_intsend.out
	exact $@ $^
	trace $@ $^

p388_e_mosroute-libpd p388_e_mosroute-pdlang: golden/libpd/p388_e_mosroute.out
	exact $@ $^
	trace $@ $^

# A word without a method and a symbol atom: Pd's console lines are in the trace.
p388_e_word-libpd p388_e_word-pdlang: golden/libpd/p388_e_word.out
	exact $@ $^
	trace $@ $^

p388_e_sym-libpd p388_e_sym-pdlang: golden/libpd/p388_e_sym.out
	exact $@ $^
	trace $@ $^

p388_e_exprword-libpd p388_e_exprword-pdlang: golden/libpd/p388_e_exprword.out
	exact $@ $^
	trace $@ $^

p388_e_exprsym-libpd p388_e_exprsym-pdlang: golden/libpd/p388_e_exprsym.out
	exact $@ $^
	trace $@ $^

# A signal on `expr~`'s main inlet: Pd does not read the list's first float there.
p388_e_exprsig-libpd p388_e_exprsig-pdlang: golden/libpd/p388_e_exprsig.out
	exact $@ $^
	trace $@ $^

# Refused by name: `metro`'s `tempo` beside a list, and `fexpr~`'s `set` and a list from one message box, straight and
# through a `[t a]`.
p388_x_tempo-libpd p388_x_tempo-pdlang:
	refused $@ $^ 'a `tempo` message (Pd'\''s run-time time units, `clock_setunit`) is not supported in libpd / pdlang mode'

p388_x_fexprset-libpd p388_x_fexprset-pdlang:
	refused $@ $^ '`fexpr~` (object 4): a message connection into inlet 0'

p388_x_fexprta-libpd p388_x_fexprta-pdlang:
	refused $@ $^ '`fexpr~` (object 4): a message connection into inlet 0'
