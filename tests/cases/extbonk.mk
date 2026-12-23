# Pd's `bonk~` (extra/bonk~/bonk~.c, vendored as externals/src/pd/bonk~.c with each box making its own filter bank), a C
# external the compiler builds in (externals/descriptors/bonk~.desc), in libpd and pdlang mode, vs libpd running the
# real external (the image's libpd.a carries it). The class is built through pdlang's wrapper
# externals/src/pd/bonk~_nofile.c, which renames its file calls to stubs: tools/render.sh links the wrapper, built with
# libpd.a's flags (-O3 -ffast-math) and the getbytes that writes malloc's header (externals/build.sh `CORE_HDR`), so the
# rows match Pd bit for bit. Every patch feeds a click train ([phasor~ 8] -> [rzero~ 1]) into the box and prints both
# outlets, the cooked list (`HIT`: template, velocity, temperature) and the raw list (`RAW`: one power per filter),
# which bonk~ sends from its clock after an analysis finds an attack; the audio is a 440 Hz tone. Each lowered row
# checks the audio (`exact`) and the print trace. hvcc mode refuses `bonk~` and has no row here.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_LIB.p380a_click := 1
EXT_LIB.p380k_two := 1
EXT_LIB.p391b_npts := 1
EXT_LIB.p391b_nsigs8 := 1

# p380a: the default box (256 points, a hop of 128, 11 filters): seven hits, the first at 130.667 ms. Also linked with
# externals/build.sh's library (EXT_LIB: its -extlib rows).
p380a_click-libpd p380a_click-pdlang: golden/libpd/p380a_click.out
	exact $@ $^
	trace $@ $^

# p380b: a loadbang `bang`: the cooked list `-1 0 0` and a raw list of zeros before the first analysis, then the hits.
p380b_bang-libpd p380b_bang-pdlang: golden/libpd/p380b_bang.out
	exact $@ $^
	trace $@ $^

# p380c-d: a loadbang `print` and `print 1`: the box's settings, then (with 1) a line per filter, Pd's `%f` posts.
p380c_print-libpd p380c_print-pdlang: golden/libpd/p380c_print.out
	exact $@ $^
	trace $@ $^

p380d_print1-libpd p380d_print1-pdlang: golden/libpd/p380d_print1.out
	exact $@ $^
	trace $@ $^

# p380e-g: the thresholds, the mask, and `minvel 50, debounce 0.5, attack-frames 2`, from a loadbang.
p380e_thresh-libpd p380e_thresh-pdlang: golden/libpd/p380e_thresh.out
	exact $@ $^
	trace $@ $^

p380f_mask-libpd p380f_mask-pdlang: golden/libpd/p380f_mask.out
	exact $@ $^
	trace $@ $^

p380g_minvel-libpd p380g_minvel-pdlang: golden/libpd/p380g_minvel.out
	exact $@ $^
	trace $@ $^

# p380h: `bonk~ -hop 1024` with `spew 1`: both lists at every analysis, the cooked number -1.
p380h_spew-libpd p380h_spew-pdlang: golden/libpd/p380h_spew.out
	exact $@ $^
	trace $@ $^

# p380i: `debug 1`: the clock's posts (`bonk out: ...`, `low velocity cancelled: ...`) and the posts bonk~ makes from
# its perform routine (`attack: growth = ...`) are in both traces, line for line, the perform posts one tick (1.333 ms)
# earlier than Pd's: Pd advances its logical time before it runs the DSP tick (src/m_sched.c sched_tick), the
# compiled patch stamps a post at the start of the tick it is made in.
p380i_debug-libpd p380i_debug-pdlang: golden/libpd/p380i_debug.out
	exact $@ $^
	trace-time $@ $^ 1.34

# p380j: `learn 0, forget`: leaves learn mode and forgets no template; the hits as the default box's.
p380j_learn0-libpd p380j_learn0-pdlang: golden/libpd/p380j_learn0.out
	exact $@ $^
	trace $@ $^

# p380k: two boxes in one patch, the default on the click train and `-hop 64 -spew 0` on it at half level, each with a
# filter bank of its own. Also linked with externals/build.sh's library (EXT_LIB).
p380k_two-libpd p380k_two-pdlang: golden/libpd/p380k_two.out
	exact $@ $^
	trace $@ $^

# p380l-n: the refused messages: `read` and `write` (a file) and `learn 1` (a template a hit, a heap no cap bounds).
p380l_read-libpd p380l_read-pdlang:
	refused $@ $^ 'a `read` / `write` message reads or writes a file'

p380m_write-libpd p380m_write-pdlang:
	refused $@ $^ 'a `read` / `write` message reads or writes a file'

p380n_learn1-libpd p380n_learn1-pdlang:
	refused $@ $^ 'a `learn` message grows `bonk~`'"'"'s heap at every hit'

# p380o: `-npts 512` alone: an analysis twice the default's, at the default hop.
p380o_npts-libpd p380o_npts-pdlang: golden/libpd/p380o_npts.out
	exact $@ $^
	trace $@ $^

# p380p-q: the two uses of `bonk~` outside its help, each fed the click train in place of its input. p380p is Pd's
# doc/7.stuff/tools/latency.pd chain (`bp~ 220 0.7`, two `rzero~ -1`, `*~ 0.15` into the box), its raw outlet into a
# `bng` and `[s discontinuity]`, both printed: seven hits, line for line.
p380p_latency-libpd p380p_latency-pdlang: golden/libpd/p380p_latency.out
	exact $@ $^
	trace $@ $^

# p380q: the ELSE onset tutorial's shape (`minvel 50` from a loadbang, the raw outlet into a `bng`) with vanilla boxes
# for its ELSE ones: each hit restarts a `vline~` envelope (`1 10, 0 100 10`) on an `osc~ 880`. pdlang mode's sample
# clock starts each segment at its exact time (docs/DESIGN-compat.md `vline-time`): 199.73 dB.
p380q_onset-libpd: golden/libpd/p380q_onset.out
	exact $@ $^
	trace $@ $^

p380q_onset-pdlang: golden/libpd/p380q_onset.out
	snr $@ $^ 199
	trace $@ $^

# p391b: the creation flags. Each patch feeds the click train into every signal inlet (inlet k at 1 / (k + 1) of its
# level), prints every raw list (`R0`, `R1`, ...) and the cooked one (`HIT`), and sends the box a loadbang `print`; the
# posts of the constructor are in the trace.
# `-npts 512 -hop 128 -nfilters 20`: the constructor posts `only using 15 filters (ran past Nyquist)`, and the last five
# values of each raw list are 0. Also linked with externals/build.sh's library (EXT_LIB).
p391b_npts-libpd p391b_npts-pdlang: golden/libpd/p391b_npts.out
	exact $@ $^
	trace $@ $^

# `-nsigs 2` and `-nsigs 8` (also EXT_LIB): a signal inlet and a raw outlet per input, the last input's list first.
p391b_nsigs-libpd p391b_nsigs-pdlang: golden/libpd/p391b_nsigs.out
	exact $@ $^
	trace $@ $^

p391b_nsigs8-libpd p391b_nsigs8-pdlang: golden/libpd/p391b_nsigs8.out
	exact $@ $^
	trace $@ $^

# `-nfilters 64`: raw lists of 64 atoms, the most an outlet message holds.
p391b_nf64-libpd p391b_nf64-pdlang: golden/libpd/p391b_nf64.out
	exact $@ $^
	trace $@ $^

# Every flag but `-spew` together.
p391b_all-libpd p391b_all-pdlang: golden/libpd/p391b_all.out
	exact $@ $^
	trace $@ $^

# The old form `bonk~ 128 2`: the hop, then the signal inputs.
p391b_old-libpd p391b_old-pdlang: golden/libpd/p391b_old.out
	exact $@ $^
	trace $@ $^

# The values the constructor clips (`-nsigs 12 -halftones 0 -overlap 0 -firstbin 0`), and a repeated flag, whose last
# value counts, beside a fraction, which is truncated (`-nsigs 3 -nsigs 1 -nfilters 11.9`).
p391b_clip-libpd p391b_clip-pdlang: golden/libpd/p391b_clip.out
	exact $@ $^
	trace $@ $^

p391b_dup-libpd p391b_dup-pdlang: golden/libpd/p391b_dup.out
	exact $@ $^
	trace $@ $^

# The refused values: a raw list past 64 atoms, an analysis below 64 points (`-npts $1` in a patch with no argument is
# `-npts 0`, on which Pd does not return) and a negative hop (on which the class's C, run by itself, does not either).
p391b_nf65-libpd p391b_nf65-pdlang:
	refused $@ $^ 'asks for 65 filters (`-nfilters`), and `bonk~` is built with 1 to 64'

p391b_dollar-libpd p391b_dollar-pdlang:
	refused $@ $^ 'asks for an analysis of 0 points (`-npts`), and `bonk~` is built from 64 points on'

p391b_neghop-libpd p391b_neghop-pdlang:
	refused $@ $^ 'asks for a hop of -8 samples, and with a negative hop `bonk~` writes past its input buffer'
