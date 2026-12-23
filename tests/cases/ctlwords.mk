# A message an inlet of a control class has no method for: Pd posts its console line and does nothing else
# (`src/m_class.c` `pd_defaultanything`, `src/m_obj.c` `inlet_wrong`), so each row checks the trace, the posts included,
# and the audio in libpd and pdlang mode vs libpd. The forms: `w` a word with an atom (`foo 3`) and `s` a symbol
# (`symbol abc`) into the main inlet; `c` a list (`2 60`), `d` a word, `y` a symbol and `b` a bang into inlet 1. Each
# form goes into a box of its own, which gets a later message its class takes, so a value wrongly stored shows.
# `p389_c_`: one row per class, every form from a message box the host's bang fires; `p389_t_`: one per form, through a
# `[t a]`; `p389_l_`: one per form, fired by a `loadbang` with no receive in the patch; `p389_e_`: the edges;
# `p389_x_`: refused.

# The arithmetic.
p389_c_plus-libpd p389_c_plus-pdlang: golden/libpd/p389_c_plus.out
	exact $@ $^
	trace $@ $^

p389_c_minus-libpd p389_c_minus-pdlang: golden/libpd/p389_c_minus.out
	exact $@ $^
	trace $@ $^

p389_c_times-libpd p389_c_times-pdlang: golden/libpd/p389_c_times.out
	exact $@ $^
	trace $@ $^

p389_c_over-libpd p389_c_over-pdlang: golden/libpd/p389_c_over.out
	exact $@ $^
	trace $@ $^

p389_c_pow-libpd p389_c_pow-pdlang: golden/libpd/p389_c_pow.out
	exact $@ $^
	trace $@ $^

p389_c_log-libpd p389_c_log-pdlang: golden/libpd/p389_c_log.out
	exact $@ $^
	trace $@ $^

p389_c_max-libpd p389_c_max-pdlang: golden/libpd/p389_c_max.out
	exact $@ $^
	trace $@ $^

p389_c_min-libpd p389_c_min-pdlang: golden/libpd/p389_c_min.out
	exact $@ $^
	trace $@ $^

p389_c_eq-libpd p389_c_eq-pdlang: golden/libpd/p389_c_eq.out
	exact $@ $^
	trace $@ $^

p389_c_lt-libpd p389_c_lt-pdlang: golden/libpd/p389_c_lt.out
	exact $@ $^
	trace $@ $^

p389_c_band-libpd p389_c_band-pdlang: golden/libpd/p389_c_band.out
	exact $@ $^
	trace $@ $^

p389_c_lor-libpd p389_c_lor-pdlang: golden/libpd/p389_c_lor.out
	exact $@ $^
	trace $@ $^

p389_c_shl-libpd p389_c_shl-pdlang: golden/libpd/p389_c_shl.out
	exact $@ $^
	trace $@ $^

p389_c_pc-libpd p389_c_pc-pdlang: golden/libpd/p389_c_pc.out
	exact $@ $^
	trace $@ $^

p389_c_mod-libpd p389_c_mod-pdlang: golden/libpd/p389_c_mod.out
	exact $@ $^
	trace $@ $^

p389_c_div-libpd p389_c_div-pdlang: golden/libpd/p389_c_div.out
	exact $@ $^
	trace $@ $^

p389_c_atan2-libpd p389_c_atan2-pdlang: golden/libpd/p389_c_atan2.out
	exact $@ $^
	trace $@ $^

p389_c_mtof-libpd p389_c_mtof-pdlang: golden/libpd/p389_c_mtof.out
	exact $@ $^
	trace $@ $^

p389_c_sqrt-libpd p389_c_sqrt-pdlang: golden/libpd/p389_c_sqrt.out
	exact $@ $^
	trace $@ $^

p389_c_wrap-libpd p389_c_wrap-pdlang: golden/libpd/p389_c_wrap.out
	exact $@ $^
	trace $@ $^

p389_c_clip-libpd p389_c_clip-pdlang: golden/libpd/p389_c_clip.out
	exact $@ $^
	trace $@ $^

# The glue.
p389_c_swap-libpd p389_c_swap-pdlang: golden/libpd/p389_c_swap.out
	exact $@ $^
	trace $@ $^

p389_c_moses-libpd p389_c_moses-pdlang: golden/libpd/p389_c_moses.out
	exact $@ $^
	trace $@ $^

p389_c_change-libpd p389_c_change-pdlang: golden/libpd/p389_c_change.out
	exact $@ $^
	trace $@ $^

p389_c_random-libpd p389_c_random-pdlang: golden/libpd/p389_c_random.out
	exact $@ $^
	trace $@ $^

p389_c_spigot-libpd p389_c_spigot-pdlang: golden/libpd/p389_c_spigot.out
	exact $@ $^
	trace $@ $^

p389_c_value-libpd p389_c_value-pdlang: golden/libpd/p389_c_value.out
	exact $@ $^
	trace $@ $^

p389_c_expr-libpd p389_c_expr-pdlang: golden/libpd/p389_c_expr.out
	exact $@ $^
	trace $@ $^

p389_c_float-libpd p389_c_float-pdlang: golden/libpd/p389_c_float.out
	exact $@ $^
	trace $@ $^

p389_c_int-libpd p389_c_int-pdlang: golden/libpd/p389_c_int.out
	exact $@ $^
	trace $@ $^

p389_c_select-libpd p389_c_select-pdlang: golden/libpd/p389_c_select.out
	exact $@ $^
	trace $@ $^

p389_c_tgl-libpd p389_c_tgl-pdlang: golden/libpd/p389_c_tgl.out
	exact $@ $^
	trace $@ $^

# The timing classes: inlet 1 of `metro`, `delay` and `line` calls a method, with a list's first atom; `timer`'s takes a
# bang alone.
p389_c_metro-libpd p389_c_metro-pdlang: golden/libpd/p389_c_metro.out
	exact $@ $^
	trace $@ $^

p389_c_delay-libpd p389_c_delay-pdlang: golden/libpd/p389_c_delay.out
	exact $@ $^
	trace $@ $^

p389_c_timer-libpd p389_c_timer-pdlang: golden/libpd/p389_c_timer.out
	exact $@ $^
	trace $@ $^

p389_c_line-libpd p389_c_line-pdlang: golden/libpd/p389_c_line.out
	exact $@ $^
	trace $@ $^

p389_c_pipe-libpd p389_c_pipe-pdlang: golden/libpd/p389_c_pipe.out
	exact $@ $^
	trace $@ $^

# The note classes.
p389_c_makenote-libpd p389_c_makenote-pdlang: golden/libpd/p389_c_makenote.out
	exact $@ $^
	trace $@ $^

p389_c_stripnote-libpd p389_c_stripnote-pdlang: golden/libpd/p389_c_stripnote.out
	exact $@ $^
	trace $@ $^

p389_c_poly-libpd p389_c_poly-pdlang: golden/libpd/p389_c_poly.out
	exact $@ $^
	trace $@ $^

p389_c_bag-libpd p389_c_bag-pdlang: golden/libpd/p389_c_bag.out
	exact $@ $^
	trace $@ $^

# Each form through a `[t a]`.
p389_t_w-libpd p389_t_w-pdlang: golden/libpd/p389_t_w.out
	exact $@ $^
	trace $@ $^

p389_t_s-libpd p389_t_s-pdlang: golden/libpd/p389_t_s.out
	exact $@ $^
	trace $@ $^

p389_t_c-libpd p389_t_c-pdlang: golden/libpd/p389_t_c.out
	exact $@ $^
	trace $@ $^

p389_t_d-libpd p389_t_d-pdlang: golden/libpd/p389_t_d.out
	exact $@ $^
	trace $@ $^

p389_t_y-libpd p389_t_y-pdlang: golden/libpd/p389_t_y.out
	exact $@ $^
	trace $@ $^

p389_t_b-libpd p389_t_b-pdlang: golden/libpd/p389_t_b.out
	exact $@ $^
	trace $@ $^

# Each form from a `loadbang`.
p389_l_w-libpd p389_l_w-pdlang: golden/libpd/p389_l_w.out
	exact $@ $^
	trace $@ $^

p389_l_s-libpd p389_l_s-pdlang: golden/libpd/p389_l_s.out
	exact $@ $^
	trace $@ $^

p389_l_c-libpd p389_l_c-pdlang: golden/libpd/p389_l_c.out
	exact $@ $^
	trace $@ $^

p389_l_d-libpd p389_l_d-pdlang: golden/libpd/p389_l_d.out
	exact $@ $^
	trace $@ $^

p389_l_y-libpd p389_l_y-pdlang: golden/libpd/p389_l_y.out
	exact $@ $^
	trace $@ $^

p389_l_b-libpd p389_l_b-pdlang: golden/libpd/p389_l_b.out
	exact $@ $^
	trace $@ $^

# The inlets past inlet 1 of `clip`, `line` and `makenote`.
p389_e_right-libpd p389_e_right-pdlang: golden/libpd/p389_e_right.out
	exact $@ $^
	trace $@ $^

# Several senders of one receive, into both inlets of a `+`.
p389_e_recv-libpd p389_e_recv-pdlang: golden/libpd/p389_e_recv.out
	exact $@ $^
	trace $@ $^

# `sel`'s match is a bang and its last outlet sends the symbol on.
p389_e_sel-libpd p389_e_sel-pdlang: golden/libpd/p389_e_sel.out
	exact $@ $^
	trace $@ $^

# `expr` with an inlet no variable reads, an integer variable, and no variable.
p389_e_expr-libpd p389_e_expr-pdlang: golden/libpd/p389_e_expr.out
	exact $@ $^
	trace $@ $^

# A method of the class beside a word it has no method for, from one message box.
p389_e_method-libpd p389_e_method-pdlang: golden/libpd/p389_e_method.out
	exact $@ $^
	trace $@ $^

# A word with and without an atom into a `delay` that runs.
p389_e_delay-libpd p389_e_delay-pdlang: golden/libpd/p389_e_delay.out
	exact $@ $^
	trace $@ $^

# Refused: `sel`'s inlet 1 and `unpack` on the static schedule, whose own lowering posts on the run-time queue alone,
# and `value`'s rename method.
p389_x_select-libpd p389_x_select-pdlang:
	refused $@ $^ 'a bang, a list or a symbol into the right inlet of `sel` is not modelled by the static loadbang schedule'

p389_x_unpack-libpd p389_x_unpack-pdlang:
	refused $@ $^ 'a message into `unpack` with an atom of another type than its slot'

p389_x_value-libpd p389_x_value-pdlang:
	refused $@ $^ '`symbol2` renames the box at run time) is not lowered in libpd / pdlang mode'

# A word that becomes a message's selector only inside the patch, and a list headed by a symbol. `p390_s_`: one row per
# source of the word, into inlets 0 and 1 of `+`, `metro`, `stripnote`, `swap` and `makenote`; `p390_l_`: the same fired
# by a `loadbang`; `p390_g_`: into a signal object; `p390_c_`: one row per class, from `route a`, a name `makefilename` makes and `list foo 3`; `p390_x_`:
# refused, or built with a receive the warning says never fires.
p390_s_route-libpd p390_s_route-pdlang: golden/libpd/p390_s_route.out
	exact $@ $^
	trace $@ $^

p390_s_words-libpd p390_s_words-pdlang: golden/libpd/p390_s_words.out
	exact $@ $^
	trace $@ $^

p390_s_trim-libpd p390_s_trim-pdlang: golden/libpd/p390_s_trim.out
	exact $@ $^
	trace $@ $^

p390_s_dollar-libpd p390_s_dollar-pdlang: golden/libpd/p390_s_dollar.out
	exact $@ $^
	trace $@ $^

p390_s_dolnum-libpd p390_s_dolnum-pdlang: golden/libpd/p390_s_dolnum.out
	exact $@ $^
	trace $@ $^

p390_s_dolfloat-libpd p390_s_dolfloat-pdlang: golden/libpd/p390_s_dolfloat.out
	exact $@ $^
	trace $@ $^

p390_s_dollist-libpd p390_s_dollist-pdlang: golden/libpd/p390_s_dollist.out
	exact $@ $^
	trace $@ $^

p390_s_symbol-libpd p390_s_symbol-pdlang: golden/libpd/p390_s_symbol.out
	exact $@ $^
	trace $@ $^

p390_s_trigs-libpd p390_s_trigs-pdlang: golden/libpd/p390_s_trigs.out
	exact $@ $^
	trace $@ $^

p390_s_unpack-libpd p390_s_unpack-pdlang: golden/libpd/p390_s_unpack.out
	exact $@ $^
	trace $@ $^

p390_s_mkname-libpd p390_s_mkname-pdlang: golden/libpd/p390_s_mkname.out
	exact $@ $^
	trace $@ $^

p390_s_store-libpd p390_s_store-pdlang: golden/libpd/p390_s_store.out
	exact $@ $^
	trace $@ $^

p390_s_split-libpd p390_s_split-pdlang: golden/libpd/p390_s_split.out
	exact $@ $^
	trace $@ $^

p390_s_prep-libpd p390_s_prep-pdlang: golden/libpd/p390_s_prep.out
	exact $@ $^
	trace $@ $^

p390_s_get-libpd p390_s_get-pdlang: golden/libpd/p390_s_get.out
	exact $@ $^
	trace $@ $^

p390_s_seq-libpd p390_s_seq-pdlang: golden/libpd/p390_s_seq.out
	exact $@ $^
	trace $@ $^

p390_s_recv-libpd p390_s_recv-pdlang: golden/libpd/p390_s_recv.out
	exact $@ $^
	trace $@ $^

p390_s_head-libpd p390_s_head-pdlang: golden/libpd/p390_s_head.out
	exact $@ $^
	trace $@ $^

p390_l_route-libpd p390_l_route-pdlang: golden/libpd/p390_l_route.out
	exact $@ $^
	trace $@ $^

p390_l_trim-libpd p390_l_trim-pdlang: golden/libpd/p390_l_trim.out
	exact $@ $^
	trace $@ $^

p390_l_dollar-libpd p390_l_dollar-pdlang: golden/libpd/p390_l_dollar.out
	exact $@ $^
	trace $@ $^

p390_l_symbol-libpd p390_l_symbol-pdlang: golden/libpd/p390_l_symbol.out
	exact $@ $^
	trace $@ $^

p390_l_mkname-libpd p390_l_mkname-pdlang: golden/libpd/p390_l_mkname.out
	exact $@ $^
	trace $@ $^

p390_l_get-libpd p390_l_get-pdlang: golden/libpd/p390_l_get.out
	exact $@ $^
	trace $@ $^

p390_l_head-libpd p390_l_head-pdlang: golden/libpd/p390_l_head.out
	exact $@ $^
	trace $@ $^

p390_g_route-libpd p390_g_route-pdlang: golden/libpd/p390_g_route.out
	exact $@ $^
	trace $@ $^

p390_g_trim-libpd p390_g_trim-pdlang: golden/libpd/p390_g_trim.out
	exact $@ $^
	trace $@ $^

p390_c_rem-libpd p390_c_rem-pdlang: golden/libpd/p390_c_rem.out
	exact $@ $^
	trace $@ $^

p390_c_clip-libpd p390_c_clip-pdlang: golden/libpd/p390_c_clip.out
	exact $@ $^
	trace $@ $^

p390_c_moses-libpd p390_c_moses-pdlang: golden/libpd/p390_c_moses.out
	exact $@ $^
	trace $@ $^

p390_c_random-libpd p390_c_random-pdlang: golden/libpd/p390_c_random.out
	exact $@ $^
	trace $@ $^

p390_c_change-libpd p390_c_change-pdlang: golden/libpd/p390_c_change.out
	exact $@ $^
	trace $@ $^

p390_c_delay-libpd p390_c_delay-pdlang: golden/libpd/p390_c_delay.out
	exact $@ $^
	trace $@ $^

p390_c_line-libpd p390_c_line-pdlang: golden/libpd/p390_c_line.out
	exact $@ $^
	trace $@ $^

p390_c_spigot-libpd p390_c_spigot-pdlang: golden/libpd/p390_c_spigot.out
	exact $@ $^
	trace $@ $^

p390_c_mtof-libpd p390_c_mtof-pdlang: golden/libpd/p390_c_mtof.out
	exact $@ $^
	trace $@ $^

p390_c_timer-libpd p390_c_timer-pdlang: golden/libpd/p390_c_timer.out
	exact $@ $^
	trace $@ $^

p390_c_value-libpd p390_c_value-pdlang: golden/libpd/p390_c_value.out
	exact $@ $^
	trace $@ $^

p390_c_tgl-libpd p390_c_tgl-pdlang: golden/libpd/p390_c_tgl.out
	exact $@ $^
	trace $@ $^

p390_c_pipe-libpd p390_c_pipe-pdlang: golden/libpd/p390_c_pipe.out
	exact $@ $^
	trace $@ $^

p390_c_expr-libpd p390_c_expr-pdlang: golden/libpd/p390_c_expr.out
	exact $@ $^
	trace $@ $^

p390_c_poly-libpd p390_c_poly-pdlang: golden/libpd/p390_c_poly.out
	exact $@ $^
	trace $@ $^

p390_c_bag-libpd p390_c_bag-pdlang: golden/libpd/p390_c_bag.out
	exact $@ $^
	trace $@ $^

# The word comes from a receive, which is built only where it is exposed. A `+` keeps the patch buildable without it.
RECEIVE_ALL.p390_x_pack_metro := 1
RECEIVE_ALL.p390_x_pack_plus := 1
RECEIVE_ALL.p390_x_prepr_metro := 1
RECEIVE_ALL.p390_x_prepr_plus := 1
RECEIVE_ALL.p390_x_write_metro := 1

p390_x_pack_metro-libpd p390_x_pack_metro-pdlang:
	refused $@ $^ '`list` (object 7): a run-time symbol (a `symbol` box'

p390_x_pack_plus-libpd p390_x_pack_plus-pdlang:
	warned $@ $^ 'is not lowered by the run-time queue (under -fcompat=libpd or pdlang it is lowered into `symbol`'

p390_x_prepr_metro-libpd p390_x_prepr_metro-pdlang:
	refused $@ $^ '`list prepend`: a run-time right inlet is not lowered by pdlang'

p390_x_prepr_plus-libpd p390_x_prepr_plus-pdlang:
	warned $@ $^ '`list prepend`: a run-time right inlet is not lowered by pdlang'

p390_x_write_metro-libpd p390_x_write_metro-pdlang:
	refused $@ $^ '`list` (object 10): a run-time symbol (a `symbol` box'

# A message box's selector with a `$k` inside its name, which Pd builds from the message that fires the box. One row per
# shape, into `+` and `metro` (inlets 0 and 1), `stripnote`, `change`, `line` and `swap`: `5` into `[x$1 3(`, `symbol op`
# into `[st$1(` (the method `stop`), `symbol foo` into `[$1-a 3(`, `7 b` into `[p$1-$2 3(`, `[x$0 3(` (`$0` is 0 there),
# `[; NAME x$1 3(` through a receive, and a name `makefilename` makes; `p391w_x_bang`: a bang, which has no atom 1.
p391w_num-libpd p391w_num-pdlang: golden/libpd/p391w_num.out
	exact $@ $^
	trace $@ $^

p391w_method-libpd p391w_method-pdlang: golden/libpd/p391w_method.out
	exact $@ $^
	trace $@ $^

p391w_lead-libpd p391w_lead-pdlang: golden/libpd/p391w_lead.out
	exact $@ $^
	trace $@ $^

p391w_two-libpd p391w_two-pdlang: golden/libpd/p391w_two.out
	exact $@ $^
	trace $@ $^

p391w_zero-libpd p391w_zero-pdlang: golden/libpd/p391w_zero.out
	exact $@ $^
	trace $@ $^

p391w_remote-libpd p391w_remote-pdlang: golden/libpd/p391w_remote.out
	exact $@ $^
	trace $@ $^

p391w_mkfn-libpd p391w_mkfn-pdlang: golden/libpd/p391w_mkfn.out
	exact $@ $^
	trace $@ $^

p391w_x_bang-libpd p391w_x_bang-pdlang:
	refused $@ $^ 'message atom `x$$1`: `$$1` beyond the incoming 0-atom message'
