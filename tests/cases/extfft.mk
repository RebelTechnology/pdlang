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
EXT_LIB.p366k_pitch := 1

# p366a-b: the default box (`pitch env`, 1024 points, a hop of 512) on a 440 Hz tone and on a sweep (an osc~ driven
# from 200 to 1700 Hz by a phasor~ at 0.5 Hz, at a quarter of full scale).
p366a_tone-libpd p366a_tone-pdlang: golden/libpd/p366a_tone.out
	exact $@ $^
	trace $@ $^

p366b_sweep-libpd p366b_sweep-pdlang: golden/libpd/p366b_sweep.out
	exact $@ $^
	trace $@ $^

# p366c: `-npts 2048 peaks tracks notes`: the outlets those words make (two lists and a float) are not the descriptor's
# two float outlets, so the box is refused.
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
# and the two outlets in the other order.
p366j_npts2048-libpd p366j_npts2048-pdlang: golden/libpd/p366j_npts2048.out
	exact $@ $^
	trace $@ $^

# p366k: `sigmund~ pitch note` on a 440 Hz tone, also linked with externals/build.sh's library (EXT_LIB: its -extlib
# rows). That library builds every class IEEE (-O2), not with libpd.a's -O3 -ffast-math, so an envelope differs from
# Pd's in the sixth digit (96.9897 for 96.9898 at a tone of full scale); the pitch, 69 on every hop, and the note do not.
p366k_pitch-libpd p366k_pitch-pdlang: golden/libpd/p366k_pitch.out
	exact $@ $^
	trace $@ $^
