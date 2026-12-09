# Signal classes inside a `switch~` canvas that does not reblock (lower/switch.rs, docs/DESIGN-control-runtime.md
# section "switch~"), in libpd and pdlang mode vs libpd: the per-sample maths, the filters and the table readers. Each
# patch's canvas is switched on at load, off at 50 ms, on at 400 ms, off at 700 ms and on at 760 ms by `del` bangs into
# its control inlet; while off Pd skips the canvas's DSP code, so its filters keep their state and its outlet~ gives
# zeros. Same row form as signal.mk: each row checks the audio and the print trace.

# The maths classes: clip~ / wrap~ / abs~; sqrt~ / q8_sqrt~ / cos~; the unit conversions; pow~ and log~ with a float
# into the right inlet while off.
swc_a_clip-libpd swc_a_clip-pdlang: golden/libpd/swc_a_clip.out
	exact $@ $^
	trace $@ $^

swc_b_sqrt-libpd swc_b_sqrt-pdlang: golden/libpd/swc_b_sqrt.out
	exact $@ $^
	trace $@ $^

swc_c_conv-libpd swc_c_conv-pdlang: golden/libpd/swc_c_conv.out
	exact $@ $^
	trace $@ $^

swc_d_powlog-libpd swc_d_powlog-pdlang: golden/libpd/swc_d_powlog.out
	exact $@ $^
	trace $@ $^

# The filters: lop~ / hip~; bp~ / vcf~ / slop~; the raw real and complex poles and zeros; biquad~ / samphold~; a slow
# lop~ and rpole~ fed from the root through inlet~ while the input steps during the off span (a filter that ran while
# off would differ); messages into filters while off (cutoffs, a q, `clear`, a biquad~ list, a samphold~ `set`).
swc_e_lop-libpd swc_e_lop-pdlang: golden/libpd/swc_e_lop.out
	exact $@ $^
	trace $@ $^

swc_f_bp-libpd swc_f_bp-pdlang: golden/libpd/swc_f_bp.out
	exact $@ $^
	trace $@ $^

swc_g_pole-libpd swc_g_pole-pdlang: golden/libpd/swc_g_pole.out
	exact $@ $^
	trace $@ $^

swc_h_biquad-libpd swc_h_biquad-pdlang: golden/libpd/swc_h_biquad.out
	exact $@ $^
	trace $@ $^

swc_i_hold-libpd swc_i_hold-pdlang: golden/libpd/swc_i_hold.out
	exact $@ $^
	trace $@ $^

swc_j_msg-libpd swc_j_msg-pdlang: golden/libpd/swc_j_msg.out
	exact $@ $^
	trace $@ $^

# The table readers: tabreceive~ of a root tabsend~, tabread~ / tabread4~ of a saved table.
swc_k_tab-libpd swc_k_tab-pdlang: golden/libpd/swc_k_tab.out
	exact $@ $^
	trace $@ $^
