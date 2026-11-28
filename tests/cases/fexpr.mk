# fexpr~ in libpd and pdlang mode (hvcc mode refuses the class: hvcc has no fexpr~). Same row form as signal.mk.
# Every patch but p143c_yalone reads adc~ (tests/input.h) and snapshots its fexpr~ boxes on a [metro 50] into
# [print]s, so each row checks the audio and the print trace. The rules: docs/DESIGN-parser.md section 3.9.

# $x / $y history: a one-pole IIR, a 63-sample FIR, a cross-coupled pair, two $x inlets, int maths, libm calls,
# a fexpr~ in a subpatch.
p142a_iir-libpd p142a_iir-pdlang: golden/libpd/p142a_iir.out
	exact $@ $^
	trace $@ $^

p142b_fir-libpd p142b_fir-pdlang: golden/libpd/p142b_fir.out
	exact $@ $^
	trace $@ $^

p142c_x64-libpd p142c_x64-pdlang: golden/libpd/p142c_x64.out
	exact $@ $^
	trace-except $@ $^ "^(expr|fexpr~): "

p142d_cross-libpd p142d_cross-pdlang: golden/libpd/p142d_cross.out
	exact $@ $^
	trace $@ $^

p142e_twox-libpd p142e_twox-pdlang: golden/libpd/p142e_twox.out
	exact $@ $^
	trace $@ $^

p142f_int-libpd p142f_int-pdlang: golden/libpd/p142f_int.out
	exact $@ $^
	trace $@ $^

p142g_libm-libpd p142g_libm-pdlang: golden/libpd/p142g_libm.out
	exact $@ $^
	trace $@ $^

p142h_delsub-libpd p142h_delsub-pdlang: golden/libpd/p142h_delsub.out
	exact $@ $^
	trace $@ $^

# How the variables type inlet 1 (signal or Pd's ET_YO).
p143b_xbare_y1-libpd p143b_xbare_y1-pdlang: golden/libpd/p143b_xbare_y1.out
	exact $@ $^
	trace $@ $^

p143c_yalone-libpd p143c_yalone-pdlang: golden/libpd/p143c_yalone.out
	exact $@ $^
	trace $@ $^

p143d_x1_ybare-libpd p143d_x1_ybare-pdlang: golden/libpd/p143d_x1_ybare.out
	exact $@ $^
	trace $@ $^

p143f_two_ok-libpd p143f_two_ok-pdlang: golden/libpd/p143f_two_ok.out
	exact $@ $^
	trace $@ $^

p143g_y_xbare_x1-libpd p143g_y_xbare_x1-pdlang: golden/libpd/p143g_y_xbare_x1.out
	exact $@ $^
	trace $@ $^

p143h_y_x2-libpd p143h_y_x2-pdlang: golden/libpd/p143h_y_x2.out
	exact $@ $^
	trace $@ $^

p143j_x1hist_ybare-libpd p143j_x1hist_ybare-pdlang: golden/libpd/p143j_x1hist_ybare.out
	exact $@ $^
	trace $@ $^

p143k_y1_x1-libpd p143k_y1_x1-pdlang: golden/libpd/p143k_y1_x1.out
	exact $@ $^
	trace $@ $^

# Inlet 1 typed by a bare $y, and $x1 read back across Pd's 64-sample block.
p144a_xbare_ybare-libpd p144a_xbare_ybare-pdlang: golden/libpd/p144a_xbare_ybare.out
	exact $@ $^
	trace $@ $^

p144b_x1deep_ybare-libpd p144b_x1deep_ybare-pdlang: golden/libpd/p144b_x1deep_ybare.out
	exact $@ $^
	trace $@ $^

p144c_two_x1hist-libpd p144c_two_x1hist-pdlang: golden/libpd/p144c_two_x1hist.out
	exact $@ $^
	trace $@ $^
