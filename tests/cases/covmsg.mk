# Message-box rows for the behaviour coverage reading (docs/DESIGN-suite-legs.md section 6): each patch drives one
# object or a small group of one class family with a message box per method of its first inlet and a wire into each
# further inlet, at load, its output to `[print]` (control objects) or to `dac~` (signal objects). Each row checks
# the audio and the trace in libpd and pdlang mode vs libpd. Left out, as pdlang refuses it: a message into the
# main inlet of `log~`. The floats into the main inlet of the other unary signal classes and the `ft1` / `clear` of
# `hip~`, `lop~`, `osc~` and `phasor~` are the covsigin rows (covsigin.mk); `biquad~`'s `set` / `clear` / list and
# `slop~`'s `set` the covsigm rows (covsigm.mk).
# Left out as pdlang ignores them: the `clear` of
# `bp~` and `vcf~` at run time (at load it changes nothing). Left out as its output differs from libpd's by an ulp:
# `rsqrt~`. The rows whose methods change a filter's state (`set`, `reset`) also send them from a `[delay]` an
# `[r pin]` restarts (their `.events` file), on the run-time queue.

# `&` `&&` `|` `||` `<<` `>>`: a float into the right inlet, a float into the left, a bang into the left; `&&` and
# `||` also a 0 into the left.
pcmsg_a_bitlog-libpd pcmsg_a_bitlog-pdlang: golden/libpd/pcmsg_a_bitlog.out
	exact $@ $^
	trace $@ $^

# `<` `<=` `>` `>=` `==` `!=`: 5 into the right inlet, 3 then 5 into the left, a bang into the left.
pcmsg_b_cmp-libpd pcmsg_b_cmp-pdlang: golden/libpd/pcmsg_b_cmp.out
	exact $@ $^
	trace $@ $^

# `+` `-` `*` `/` `%` `div` `mod` `pow` `atan2`: 3 into the right inlet, -7 into the left, a bang into the left.
pcmsg_c_arith-libpd pcmsg_c_arith-pdlang: golden/libpd/pcmsg_c_arith.out
	exact $@ $^
	trace $@ $^

# `max` `min`: 4 into the right inlet, 2 then 9 into the left, a bang into the left.
pcmsg_d_minmax-libpd pcmsg_d_minmax-pdlang: golden/libpd/pcmsg_d_minmax.out
	exact $@ $^
	trace $@ $^

# `random 100`: `seed 7`, 5 into the right inlet (the range), three bangs.
pcmsg_e_random-libpd pcmsg_e_random-pdlang: golden/libpd/pcmsg_e_random.out
	exact $@ $^
	trace $@ $^

# A float into the main inlet of `-~ 1` `/~ 4` `max~ 0.5` `min~ 0.5` `pow~ 2`.
pcmsg_f_sigbin-libpd pcmsg_f_sigbin-pdlang: golden/libpd/pcmsg_f_sigbin.out
	exact $@ $^
	trace $@ $^

# A signal into the main inlet of `abs~`.
pcmsg_h_abs-libpd pcmsg_h_abs-pdlang: golden/libpd/pcmsg_h_abs.out
	exact $@ $^
	trace $@ $^

# A signal into the main inlet of `sqrt~`.
pcmsg_j_sqrt-libpd pcmsg_j_sqrt-pdlang: golden/libpd/pcmsg_j_sqrt.out
	exact $@ $^
	trace $@ $^

# `rpole~`: a coefficient into the right inlet and `clear` with an `osc~` as input; a second instance with a float
# as its constant input; a third with an `osc~` as input, `set 0.5` at load and `set -0.25` from the `[delay]`.
pcmsg_m_rpole-libpd pcmsg_m_rpole-pdlang: golden/libpd/pcmsg_m_rpole.out
	exact $@ $^
	trace $@ $^

# `rzero~`: as `pcmsg_m_rpole`.
pcmsg_n_rzero-libpd pcmsg_n_rzero-pdlang: golden/libpd/pcmsg_n_rzero.out
	exact $@ $^
	trace $@ $^

# `rzero_rev~`: as `pcmsg_m_rpole`.
pcmsg_o_rzerorev-libpd pcmsg_o_rzerorev-pdlang: golden/libpd/pcmsg_o_rzerorev.out
	exact $@ $^
	trace $@ $^

# `cpole~`: `sig~` into its three further inlets and `clear` with an `osc~` as input; a second instance with a
# float as its constant input; a third with an `osc~` as input, `set 0.5 0.2` at load and `set -0.3` (its
# imaginary part 0) from the `[delay]`.
pcmsg_p_cpole-libpd pcmsg_p_cpole-pdlang: golden/libpd/pcmsg_p_cpole.out
	exact $@ $^
	trace $@ $^

# `czero~`: as `pcmsg_p_cpole`.
pcmsg_q_czero-libpd pcmsg_q_czero-pdlang: golden/libpd/pcmsg_q_czero.out
	exact $@ $^
	trace $@ $^

# `czero_rev~`: as `pcmsg_p_cpole`.
pcmsg_r_czerorev-libpd pcmsg_r_czerorev-pdlang: golden/libpd/pcmsg_r_czerorev.out
	exact $@ $^
	trace $@ $^

# `bp~`: `clear` and a float into its q inlet; a second instance with `ft1 800` and `ft2 5` at load and `ft1 1500`
# and `ft2 0.5` from the `[delay]`.
pcmsg_t_bp-libpd pcmsg_t_bp-pdlang: golden/libpd/pcmsg_t_bp.out
	exact $@ $^
	trace $@ $^

# `vcf~`: a float into its q inlet, `clear`; a second instance with `ft1 6` at load and `ft1 0.7` from the `[delay]`.
pcmsg_u_vcf-libpd pcmsg_u_vcf-pdlang: golden/libpd/pcmsg_u_vcf.out
	exact $@ $^
	trace $@ $^

# `samphold~`: two holding an `osc~` at each wrap of a `phasor~ 100`, one with `set 0.5` at load and `set -0.4`
# from the `[delay]`, one with `reset 0.2` at load and `reset` (no argument: 1e20) from it.
pcmsg_v_samphold-libpd pcmsg_v_samphold-pdlang: golden/libpd/pcmsg_v_samphold.out
	exact $@ $^
	trace $@ $^
