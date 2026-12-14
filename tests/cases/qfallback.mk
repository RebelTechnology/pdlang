# The pd modes' queue fallback (docs/DESIGN-control-runtime.md section 107): a patch the static loadbang schedule
# refuses for a box's class is built on the run-time control queue, with a `queue-fallback` warning at that box.
# Each rescued shape is a loadbang chain whose value sets the gain of an `osc~ 220` and is printed, with one box the
# static schedule refuses: an unfed `tgl` (user input only: it never sends in a headless Pd) wired into the value
# box, or, for the `tgl` value box, a loadbang bang into it; the control-only shapes (`random`, `timer`) are a `metro`
# the unfed `tgl` starts. Each is valid in Pd (no post), built under the public receive rule.
WERROR.qfb_r_werror := queue-fallback

# The value box: a `tgl` banged at load, a number box, an `hsl`, an `nbx`, an `hradio`.
qfb_a_tgl-libpd qfb_a_tgl-pdlang: golden/libpd/qfb_a_tgl.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ "built on the run-time control queue: runtime / host input is outside the static loadbang schedule"

qfb_b_fatom-libpd qfb_b_fatom-pdlang: golden/libpd/qfb_b_fatom.out
	exact $@ $^
	trace $@ $^

qfb_c_hsl-libpd qfb_c_hsl-pdlang: golden/libpd/qfb_c_hsl.out
	exact $@ $^
	trace $@ $^

qfb_d_nbx-libpd qfb_d_nbx-pdlang: golden/libpd/qfb_d_nbx.out
	exact $@ $^
	trace $@ $^

qfb_e_hradio-libpd qfb_e_hradio-pdlang: golden/libpd/qfb_e_hradio.out
	exact $@ $^
	trace $@ $^

# `f`, `int`, `list append`, `pack` (into an `unpack`), `unpack`, `route`, `sel`.
qfb_f_f-libpd qfb_f_f-pdlang: golden/libpd/qfb_f_f.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule"

qfb_g_int-libpd qfb_g_int-pdlang: golden/libpd/qfb_g_int.out
	exact $@ $^
	trace $@ $^

qfb_h_list-libpd qfb_h_list-pdlang: golden/libpd/qfb_h_list.out
	exact $@ $^
	trace $@ $^

qfb_i_pack-libpd qfb_i_pack-pdlang: golden/libpd/qfb_i_pack.out
	exact $@ $^
	trace $@ $^

qfb_j_unpack-libpd qfb_j_unpack-pdlang: golden/libpd/qfb_j_unpack.out
	exact $@ $^
	trace $@ $^

qfb_k_route-libpd qfb_k_route-pdlang: golden/libpd/qfb_k_route.out
	exact $@ $^
	trace $@ $^

qfb_l_sel-libpd qfb_l_sel-pdlang: golden/libpd/qfb_l_sel.out
	exact $@ $^
	trace $@ $^

# A 3000-step load-time `until` count; two root loadbangs into one `f`.
qfb_m_until-libpd qfb_m_until-pdlang: golden/libpd/qfb_m_until.out
	exact $@ $^
	trace $@ $^

qfb_n_lborder-libpd qfb_n_lborder-pdlang: golden/libpd/qfb_n_lborder.out
	exact $@ $^
	trace $@ $^

# A load-time `random` draw and a load-time `timer` reading, beside a `metro` the unfed `tgl` starts.
qfb_o_random-libpd qfb_o_random-pdlang: golden/libpd/qfb_o_random.out
	exact $@ $^
	trace $@ $^

qfb_p_timer-libpd qfb_p_timer-pdlang: golden/libpd/qfb_p_timer.out
	exact $@ $^
	trace $@ $^

# Stays refused: `[select 3]` given `3 4`, whose lifted build refuses the list into `select` by its own cause (Pd
# spreads the list, 4 setting the case first; the queue does not).
qfb_q_sellist-libpd qfb_q_sellist-pdlang:
	refused $@ $^ "value computation is not modelled by the static loadbang schedule"

# `-Werror=queue-fallback`: the `f` shape's warning is an error.
qfb_r_werror-libpd qfb_r_werror-pdlang:
	refused $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule"

# A message `sig~` has no method for reaches a `sig~` past the refused box: Pd posts `sig~: no method for '...'`,
# the queue drops the message without the post (the audio and every other line the same), and the warning names
# Pd's post. An `until`'s bang; an empty list (`[list split 1]`'s outlet 1 given `1`, `[list append]` given `bang`);
# a symbol (`[unpack s 0]` given `list foo 3`, `[spigot 1]` given `symbol x`); `[route 3]` given `3 x` (the
# selector `x`); `[route 3]` given `7 8` in its right inlet (Pd's and the queue's `inlet: expected` post, the case
# kept), then `3` (a bang).
qfb_s_untilsig-libpd qfb_s_untilsig-pdlang: golden/libpd/qfb_s_untilsig.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'bang'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'bang'\` here; the queue drops the message"

qfb_t_lsplit-libpd qfb_t_lsplit-pdlang: golden/libpd/qfb_t_lsplit.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'bang'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'bang'\` here; the queue drops the message"

qfb_u_lappend-libpd qfb_u_lappend-pdlang: golden/libpd/qfb_u_lappend.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'bang'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'bang'\` here; the queue drops the message"

qfb_v_unpack-libpd qfb_v_unpack-pdlang: golden/libpd/qfb_v_unpack.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'symbol'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'symbol'\` here; the queue drops the message"

qfb_w_spigot-libpd qfb_w_spigot-pdlang: golden/libpd/qfb_w_spigot.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'symbol'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'symbol'\` here; the queue drops the message"

qfb_x_route-libpd qfb_x_route-pdlang: golden/libpd/qfb_x_route.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'x'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'x'\` here; the queue drops the message"

qfb_y_routebang-libpd qfb_y_routebang-pdlang: golden/libpd/qfb_y_routebang.out
	exact $@ $^
	trace-except $@ $^ "sig~: no method for 'bang'"
	warned $@ $^ "built on the run-time control queue: value computation is not modelled by the static loadbang schedule; Pd posts \`sig~: no method for 'bang'\` here; the queue drops the message"
