# Message-box rows for the behaviour coverage reading (docs/DESIGN-suite-legs.md section 6), the non-GUI control
# objects and the signal objects' further methods that `covmsg` leaves: each patch drives one object or a small
# group with a message box per method of its first inlet and a wire into each further inlet, at load or from a
# `delay`, its output to `[print]` (control objects) or to `dac~` (signal objects). Each row checks the audio and
# the trace in libpd and pdlang mode vs libpd. Left out, as pdlang refuses them: `value`'s `send` / `symbol2`,
# `float`'s `send` / `symbol`, `int`'s `send`, `text define`'s `sort` / `send`, `text sequence`'s `auto` and name
# inlet, `text set`'s field inlet, `array define`'s `send`, `array get`'s onset inlet,
# `poly`'s `resize`, `fexpr~`'s `set` and `clear x#` / `clear y#`, `tabplay~`'s / `tabosc4~`'s / `tabsend~`'s /
# `tabreceive~`'s / `throw~`'s / `receive~`'s / `dac~`'s / `block~`'s `set`, `tabosc4~`'s `ft1`, `delwrite~`'s
# `clear`. `fudiformat` / `fudiparse`: `fudi.mk`; `oscformat` / `oscparse`: `oscpkt.mk`. `threshold~`'s `set` / `ft1`
# and `noise~`'s `seed`:
# `covsigm.mk`; `osc~`'s / `phasor~`'s `ft1`: `covsigin.mk`. `delay`'s / `metro`'s / `line`'s `ft1`, `timer`'s
# `bang2`, `makenote`'s `stop` / `clear` and `line~`'s ramp-time inlet: `ctlmeth.mk`. `fexpr~`'s `stop` / `start` /
# `clear`: `fxmeth.mk`.

# `list store 1 2 3`: `list`, `prepend`, `insert`, `delete`, `set`, `get`, `send` to a receive, then a bang.
pcctl_a_liststore-libpd pcctl_a_liststore-pdlang: golden/libpd/pcctl_a_liststore.out
	exact $@ $^
	trace $@ $^

# `bang`: a bang, a symbol, a list and an anything; `print`: a bang; `symbol foo`: a bang.
pcctl_b_bang-libpd pcctl_b_bang-pdlang: golden/libpd/pcctl_b_bang.out
	exact $@ $^
	trace $@ $^

# `int 7.5`: a bang.
pcctl_c2_int-libpd pcctl_c2_int-pdlang: golden/libpd/pcctl_c2_int.out
	exact $@ $^
	trace $@ $^

# `change`: `set 5`, then 5 and 6; `makefilename f%d`: a bang; `spigot 1`: a list and an anything; `until`: `bang2`.
pcctl_d_misc-libpd pcctl_d_misc-pdlang: golden/libpd/pcctl_d_misc.out
	exact $@ $^
	trace $@ $^

# `delay 20`, `metro 15`: a bang (the metro stopped after 70 ms); `timer`: a bang, then a bang into its right inlet
# after 50 ms; `pipe 10`: a list (a value and its delay).
pcctl_e_timers-libpd pcctl_e_timers-pdlang: golden/libpd/pcctl_e_timers.out
	exact $@ $^
	trace $@ $^

# `log` with no argument on the run-time queue (host events: the static schedule would fold a loadbang-only patch):
# 3 into its right inlet at load, a host float 2 there, then a host bang starts a `delay` that sends a bang into its
# left inlet, 8 and a second bang (Pd's `binop1_bang` on the stored left and right operands).
pcctl_f_log-libpd pcctl_f_log-pdlang: golden/libpd/pcctl_f_log.out
	exact $@ $^
	trace $@ $^

# `line`: a ramp time into its middle inlet and a target; `line~`: a target and a ramp time as one list;
# `snapshot~`: `set 3` and a bang; `vsnapshot~`: a bang.
pcctl_g_line-libpd pcctl_g_line-pdlang: golden/libpd/pcctl_g_line.out
	exact $@ $^
	trace $@ $^

# `line~`: a ramp as one list, then `stop` after 20 ms.
pcctl_g2_linestop-libpd pcctl_g2_linestop-pdlang: golden/libpd/pcctl_g2_linestop.out
	exact $@ $^
	trace $@ $^

# `makenote 60 50`: a velocity and a duration into its further inlets, then two pitches.
pcctl_h_makenote-libpd pcctl_h_makenote-pdlang: golden/libpd/pcctl_h_makenote.out
	exact $@ $^
	trace $@ $^

# `text define -k`: a bang; `text sequence`: `list`, `line 0` and `list` again.
pcctl_i_text-libpd pcctl_i_text-pdlang: golden/libpd/pcctl_i_text.out
	exact $@ $^
	trace $@ $^

# `array define`: a bang; `array set`: a list, read back by `array get`.
pcctl_j_array-libpd pcctl_j_array-pdlang: golden/libpd/pcctl_j_array.out
	exact $@ $^
	trace $@ $^

# `threshold~` on an `osc~`: a float into its right inlet after 20 ms.
pcctl_k_thresh-libpd pcctl_k_thresh-pdlang: golden/libpd/pcctl_k_thresh.out
	exact $@ $^
	trace $@ $^

# `tabplay~`: a list (onset and length).
pcctl_l3_tabplay-libpd pcctl_l3_tabplay-pdlang: golden/libpd/pcctl_l3_tabplay.out
	exact $@ $^
	trace $@ $^

# `list`'s right inlet; `list append`, `list prepend`, `text search`: a list; `stripnote`'s velocity inlet.
pcctl_n_list-libpd pcctl_n_list-pdlang: golden/libpd/pcctl_n_list.out
	exact $@ $^
	trace $@ $^

# `expr`: a list.
pcctl_o_expr-libpd pcctl_o_expr-pdlang: golden/libpd/pcctl_o_expr.out
	exact $@ $^
	trace $@ $^

# `print~`: a bang after 5 ms.
pcctl_t_printsig-libpd pcctl_t_printsig-pdlang: golden/libpd/pcctl_t_printsig.out
	exact $@ $^
	trace $@ $^

# `text insert`: a text's name into its right inlet, a line number and a list, read back by `text get`;
# `text fromlist`: the same name into its right inlet.
pcctl_v_textins-libpd pcctl_v_textins-pdlang: golden/libpd/pcctl_v_textins.out
	exact $@ $^
	trace $@ $^
