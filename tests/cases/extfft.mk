# Pd's `sigmund~` (extra/sigmund~/sigmund~.c, vendored as externals/src/pd/sigmund~.c), a C external the compiler builds
# in (externals/descriptors/sigmund~.desc), in libpd and pdlang mode, vs libpd running the real external (the image's
# libpd.a carries it and Pd's FFT). The compiled patch calls the class's C through the externals runtime the object
# carries, its FFT tables taken from the runtime's heap before the constructors (`pdlang_ext_fft_points`, sized for the
# patch's largest transform); tools/render.sh links sigmund~.c and externals/build.sh's shared sources (pd/fft.c, Pd's
# FFT entry points over Ooura's FFT) built with libpd.a's flags (-O3 -ffast-math), so the rows match Pd bit for bit.
# Each lowered row checks the audio (`exact`) and the print trace (`trace`): the analysis posts a pitch and an envelope
# per hop. hvcc mode refuses `sigmund~` and has no row here.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
EXT_LIB.p366j_npts2048 := 1
EXT_LIB.p366k_pitch := 1
EXT_LIB.p368a_tone := 1
EXT_LIB.p373a_npts4096 := 1
EXT_LIB_WASM32_STACK.p373a_npts4096 := 114688
EXT_LIB_REFUSED.p373a_npts4096 := thumbv7em `sigmund~ -npts 4096`: an analysis of 4096 points takes a buffer of 98336 bytes on the stack (`sigmund_getrawpeaks`), more than a Cortex-M device's stack holds (up to 2048 points fit), so it is not lowered for thumbv7em
EXT_LIB.p373b_npts16384 := 1
EXT_LIB_WASM32_STACK.p373b_npts16384 := 409600
EXT_LIB_REFUSED.p373b_npts16384 := thumbv7em `sigmund~ -npts 16384`: an analysis of 16384 points takes a buffer of 393248 bytes on the stack (`sigmund_getrawpeaks`), more than a Cortex-M device's stack holds (up to 2048 points fit), so it is not lowered for thumbv7em
EXT_LIB_WASM32_STACK.p368a_tone := 262144
EXT_LIB_REFUSED.p368a_tone := thumbv7em `fiddle~`: its analysis (`sigfiddle_doit`) keeps its spectra on the stack, a frame of about 166 KB that a Cortex-M device's stack does not hold, so it is not lowered for thumbv7em

# p366a-b: the default box (`pitch env`, 1024 points, a hop of 512) on a 440 Hz tone and on a sweep (an osc~ driven
# from 200 to 1700 Hz by a phasor~ at 0.5 Hz, at a quarter of full scale).
p366a_tone-libpd p366a_tone-pdlang: golden/libpd/p366a_tone.out
	exact $@ $^
	trace $@ $^

p366b_sweep-libpd p366b_sweep-pdlang: golden/libpd/p366b_sweep.out
	exact $@ $^
	trace $@ $^

# p366c: `-npts 2048 peaks tracks notes`: `peaks` and `tracks` make list outlets whose lengths the descriptor's
# `words` line does not give, so the box is refused.
p366c_notes-libpd p366c_notes-pdlang:
	refused $@ $^ 'its creation words give `sigmund~` other outlets than its `outlets` line'

# p366d: two boxes of different sizes in one patch: the default on a tone plus noise and `-npts 512 -hop 128 pitch env`
# on the tone; the FFT tables are the larger box's.
p366d_two-libpd p366d_two-pdlang: golden/libpd/p366d_two.out
	exact $@ $^
	trace $@ $^

# p366e: a loadbang `hop 256` message into the default box.
p366e_hop-libpd p366e_hop-pdlang: golden/libpd/p366e_hop.out
	exact $@ $^
	trace $@ $^

# p366f-i: the refused forms: the `list` method (it analyses a table named at run time), the creation words `spectrum`
# and `-t`, and an `npts` message (the FFT tables are sized when the patch starts).
p366f_list-libpd p366f_list-pdlang:
	refused $@ $^ 'the `list` method reads a table named at run time, which is not built'

p366g_spectrum-libpd p366g_spectrum-pdlang:
	refused $@ $^ 'has the creation word `spectrum` at creation argument 1, which its descriptor'"'"'s `words` line refuses'

p366h_t-libpd p366h_t-pdlang:
	refused $@ $^ 'has the creation word `-t` at creation argument 0, which its descriptor'"'"'s `words` line refuses'

p366i_nptsmsg-libpd p366i_nptsmsg-pdlang:
	refused $@ $^ 'a `npts` message sets the analysis size at run time, and the FFT tables are sized when the patch starts'

# p366j: `-npts 2048 env pitch` on a 330 Hz tone: a 2048-point analysis (a transform of 4096, twice the default box's),
# and the two outlets in the other order, also linked with externals/build.sh's library (EXT_LIB): its analysis
# buffer (49,184 bytes on the stack in `sigmund_getrawpeaks`) fits wasm-ld's default stack, and this is the largest
# analysis built for thumbv7em.
p366j_npts2048-libpd p366j_npts2048-pdlang: golden/libpd/p366j_npts2048.out
	exact $@ $^
	trace $@ $^

# p366k: `sigmund~ pitch note` on a 440 Hz tone, also linked with externals/build.sh's library (EXT_LIB: its -extlib
# rows). That library builds every class IEEE (-O2), not with libpd.a's -O3 -ffast-math, so an envelope differs from
# Pd's in the sixth digit (96.9897 for 96.9898 at a tone of full scale); the pitch, 69 on every hop, and the note do not.
p366k_pitch-libpd p366k_pitch-pdlang: golden/libpd/p366k_pitch.out
	exact $@ $^
	trace $@ $^

# p373a-b: `-npts 4096` and `-npts 16384` (the largest size the descriptor takes) on a 440 Hz tone, also linked with
# externals/build.sh's library (EXT_LIB). The analysis (`sigmund_getrawpeaks`) allocas 4 * (8 + 6 * npts) bytes on the
# stack, 98,336 at 4096 and 393,248 at 16384, which overflows wasm-ld's default stack of 64 KiB (an out-of-bounds trap
# in `sigmund_getrawpeaks`), so each wasm32 module is linked with a larger one (EXT_LIB_WASM32_STACK). Linked by hand
# at sizes a multiple of 16 apart, the module renders bit for bit as the native -extlib row from 103,104 bytes at 4096
# (103,088 traps) and from 398,016 at 16384 (398,000 traps): the alloca plus 4,768 bytes at both sizes. The rows link
# 112 KiB and 400 KiB. A Cortex-M device's stack does not hold that buffer, so their thumbv7em -extlib rows are
# refused (EXT_LIB_REFUSED), as is every box of an analysis of 4096 points or more on that target.
p373a_npts4096-libpd p373a_npts4096-pdlang: golden/libpd/p373a_npts4096.out
	exact $@ $^
	trace $@ $^

p373b_npts16384-libpd p373b_npts16384-pdlang: golden/libpd/p373b_npts16384.out
	exact $@ $^
	trace $@ $^

# Pd's `fiddle~` (extra/fiddle~/fiddle~.c, vendored as externals/src/pd/fiddle~.c; externals/descriptors/fiddle~.desc),
# built and judged as `sigmund~` above, its outlets those its creation atoms give (at the default: note, attack, one
# pitch list, envelope): the analysis (half its points a hop) runs in perform and its clock puts out an envelope and a
# pitch list each hop, a note when one settles. A creation size from 128 to 8192 points sizes the FFT tables, and an `npoints` message no larger than the
# box's own runs in its tables and heap. hvcc mode refuses `fiddle~` and has no row here; on thumbv7em every box is
# refused (its analysis's stack frame), which p368a's `-extlib-thumbv7em` row pins (EXT_LIB_REFUSED).

# p368a: the default box on a 440 Hz tone, each of its four outlets printed (the attack outlet stays silent on a
# steady tone), also linked with externals/build.sh's library (EXT_LIB): its native and wasm32 -extlib rows render,
# its thumbv7em one is refused. The analysis's frame (about 166 KB) overflows wasm-ld's default stack of 64 KiB, and
# of 128 KiB (an out-of-bounds trap in `sigfiddle_doit`), so the wasm32 module is linked with 256 KiB
# (EXT_LIB_WASM32_STACK); from 192 KiB it renders bit for bit as the native -extlib row.
p368a_tone-libpd p368a_tone-pdlang: golden/libpd/p368a_tone.out
	exact $@ $^
	trace $@ $^

# p368b: `fiddle~ 2048` (a transform of 2048, twice the default box's) on a 330 Hz tone at half scale.
p368b_npts2048-libpd p368b_npts2048-pdlang: golden/libpd/p368b_npts2048.out
	exact $@ $^
	trace $@ $^

# p368c: `[fiddle]`, the class's creator, found by its descriptor's `aliases` line.
p368c_alias-libpd p368c_alias-pdlang: golden/libpd/p368c_alias.out
	exact $@ $^
	trace $@ $^

# p368d: `auto 0` at load and a metro's `bang` every 25 ms (the last analysis put out on demand), the tone stepping from
# 440 to 660 Hz after 500 ms.
p368d_auto-libpd p368d_auto-pdlang: golden/libpd/p368d_auto.out
	exact $@ $^
	trace $@ $^

# p368e: a loadbang `npoints 512` into the default box, note, pitch and envelope printed. The message runs before the
# box's `dsp`, as Pd runs the loadbangs before it starts DSP, so `dsp` sets the attack and vibrato bins from the hop of
# 256 and the note settles at 53.333 ms on this tone.
p368e_nptsmsg-libpd p368e_nptsmsg-pdlang: golden/libpd/p368e_nptsmsg.out
	exact $@ $^
	trace $@ $^

# p371a: the same message from a `[delay 0]` the loadbang starts: the delay fires in the first tick, after `dsp`, as
# in Pd, so the bins stay those of 1024 points and the note settles one hop earlier (26.667 ms).
p371a_nptsdel0-libpd p371a_nptsdel0-pdlang: golden/libpd/p371a_nptsdel0.out
	exact $@ $^
	trace $@ $^

# p368k: the same message 100 ms after load (a loadbang into a delay), once DSP runs, as in Pd: the note printed too.
p368k_nptslate-libpd p368k_nptslate-pdlang: golden/libpd/p368k_nptslate.out
	exact $@ $^
	trace $@ $^

# p368f: a `sigmund~` and a `fiddle~` on one tone plus noise, one FFT area sized for sigmund~'s transform of 2048.
p368f_both-libpd p368f_both-pdlang: golden/libpd/p368f_both.out
	exact $@ $^
	trace $@ $^

# p368g-h: creation atoms that give other outlets than the descriptor's, each outlet printed: `fiddle~ 1024 1 20 3`
# on a 440 Hz tone (a fifth outlet, three 3-atom peak lists each analysis), and `fiddle~ 1024 2` on 440 Hz plus 660 Hz
# at half scale (a second pitch list before the envelope).
p368g_peaks-libpd p368g_peaks-pdlang: golden/libpd/p368g_peaks.out
	exact $@ $^
	trace $@ $^

p368h_pitch2-libpd p368h_pitch2-pdlang: golden/libpd/p368h_pitch2.out
	exact $@ $^
	trace $@ $^

# p368n: `fiddle~ 2048 1 20 3`, the peaks outlet at a transform of 2048, on a 330 Hz tone at half scale.
p368n_peaks2048-libpd p368n_peaks2048-pdlang: golden/libpd/p368n_peaks2048.out
	exact $@ $^
	trace $@ $^

# p368l-m: `sigmund~` with other outlets than its descriptor's two, each printed: `sigmund~ pitch` (one float outlet)
# on a 440 Hz tone, and `sigmund~ pitch env note` (three) on a 330 Hz tone at half scale.
p368l_sigpitch-libpd p368l_sigpitch-pdlang: golden/libpd/p368l_sigpitch.out
	exact $@ $^
	trace $@ $^

p368m_sigthree-libpd p368m_sigthree-pdlang: golden/libpd/p368m_sigthree.out
	exact $@ $^
	trace $@ $^

# p368i: a loadbang `npoints 2048` into the default box: past its own 1024 points (its tables and heap).
p368i_bigmsg-libpd p368i_bigmsg-pdlang:
	refused $@ $^ 'a `npoints 2048` message sets the analysis size of `fiddle~` to 2048 points, past the box'"'"'s own 1024'

# p368j: `fiddle~ 100`, below the 128 points the size was measured from (Pd posts `fiddle~: npoints out of range; using
# 1024` and takes its default).
p368j_small-libpd p368j_small-pdlang:
	refused $@ $^ 'has 100 at creation argument 0: the analysis size of `fiddle~` was measured for 128 to 8192 only'
