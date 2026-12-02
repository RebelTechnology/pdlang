# Vanilla `soundfiler read` (docs/DESIGN-soundfiler.md section 1) in libpd and pdlang mode vs libpd, on the host route:
# the compiled patch imports `pdlang_host_load` and tools/render.sh links the reference host's
# (examples/host-c/pdlang_soundfile.c); the embedded route (-fembed-files) is covered by the driver's unit tests. The
# patches are committed (their generator is kept outside this repository); each reads `../snd/<file>`, the sound files
# tools/gen_sounds.py writes at build time (every frame a formula in its docstring; none is committed), and both sides
# render a copy of the patch with snd/ beside its folder (rules.mk "Sound-file patches"). Every row but the audible ones
# (psf_play, psf_semi, psf_semi_nosig, psf_semi_two, psf_sigsub, psf_sigsub_chain) is silent on both sides; each row
# checks the audio and the trace: the prints and Pd's posts, which the reference host posts as Pd does.
#
# A row does one load-time read from [loadbang] and prints the info outlet, the frames outlet, the table's size and
# some of its points afterwards. The arrays are saved with flags 0 (as the corpus's, not saved in the patch), except
# psf_resize_up's (flags 1), so only that row shows Pd's `clearing save-in-patch flag` post.
#
#   psf_resize_up, psf_resize_down           -resize into a table smaller (10) and larger (5000) than the file (1000
#                                            frames): both become 1000
#   psf_noresize_short, psf_noresize_long    no -resize: a short table takes the first points; a long one is zeroed
#                                            past the file
#   psf_maxsize                              -maxsize 500 implies -resize, truncates, and posts `truncated to 500
#                                            elements`
#   psf_missing, psf_badheader, psf_nosuchtable, psf_usage
#                                            the failures: Pd's post, both outlets (info `0 0 0 0 l`, frames 0), the
#                                            table untouched
#   psf_stereo2, psf_stereo1, psf_mono2, psf_difflen
#                                            channels to tables, and tables of different sizes
#   psf_notable                              no table: the frame count from the header
#   psf_skip, psf_aiff24, psf_float, psf_short, psf_empty
#                                            -skip, 24-bit AIFF, float WAVE, a truncated file, a file of no frames
#   psf_corpus_shape, psf_play               the FFT corpus's chain (counted, not copied): sample rate / frames into
#                                            [swap] [/], and the table played by tabread4~
#   psf_reread                               a second read at run time (a host bang at frame 128,
#                                            patches/psf_reread.events) moves the size then
#   psf_sum, psf_maxmin                      array sum / max / min over a table a -resize read sizes (1000 points over
#                                            10): no range, a range inside, cut at the end, at and past the end, a
#                                            count of -1 from an onset
#   psf_range_rt                             the same with a run-time onset (a float into inlet 0) and count (inlet 1)
#   psf_tabread                              the control tabread / tabread4 over that table: below 0, inside, at and
#                                            past the end, fractions
#   psf_loadtwice                            two load-time -resize reads of one table: both outlets fire twice, the
#                                            size is the second file's
#   psf_sigsub                               a read in a sub-patch beside a signal sub-patch (inlet~ -> [*~ 0.5] ->
#                                            outlet~, audible)
#   psf_sigsub_chain                         the FFT corpus's I04 shape beside that signal sub-patch: the file name
#                                            into [pd insample]'s inlet through [route bang], and a record inlet that
#                                            never fires
#   psf_semi                                 the corpus's I07 shape: [pd insample]'s [loadbang] -> [; psf-rs FILE( into
#                                            [r psf-rs] -> [t a b], beside a root [FILE( -> [s psf-rs] nothing feeds
#   psf_semi_two, psf_semi_nosig             table tA read twice through ONE [r psf-ra] chain, tB once between; both
#                                            tables played by tabread~ (tA through the signal sub-patch, or a root
#                                            [*~ 0.5] in psf_semi_nosig)

psf_aiff24-libpd psf_aiff24-pdlang: golden/libpd/psf_aiff24.out
	exact $@ $^
	trace $@ $^

psf_badheader-libpd psf_badheader-pdlang: golden/libpd/psf_badheader.out
	exact $@ $^
	trace $@ $^

psf_corpus_shape-libpd psf_corpus_shape-pdlang: golden/libpd/psf_corpus_shape.out
	exact $@ $^
	trace $@ $^

# Pd posts `arrays have different lengths, resizing...` when the tables of one read differ in size; pdlang resizes
# them alike and does not post it.
psf_difflen-libpd psf_difflen-pdlang: golden/libpd/psf_difflen.out
	exact $@ $^
	trace-except $@ $^ "arrays have different lengths, resizing"

psf_empty-libpd psf_empty-pdlang: golden/libpd/psf_empty.out
	exact $@ $^
	trace $@ $^

psf_float-libpd psf_float-pdlang: golden/libpd/psf_float.out
	exact $@ $^
	trace $@ $^

psf_loadtwice-libpd psf_loadtwice-pdlang: golden/libpd/psf_loadtwice.out
	exact $@ $^
	trace $@ $^

psf_maxmin-libpd psf_maxmin-pdlang: golden/libpd/psf_maxmin.out
	exact $@ $^
	trace $@ $^

psf_maxsize-libpd psf_maxsize-pdlang: golden/libpd/psf_maxsize.out
	exact $@ $^
	trace $@ $^

psf_missing-libpd psf_missing-pdlang: golden/libpd/psf_missing.out
	exact $@ $^
	trace $@ $^

psf_mono2-libpd psf_mono2-pdlang: golden/libpd/psf_mono2.out
	exact $@ $^
	trace $@ $^

psf_noresize_long-libpd psf_noresize_long-pdlang: golden/libpd/psf_noresize_long.out
	exact $@ $^
	trace $@ $^

psf_noresize_short-libpd psf_noresize_short-pdlang: golden/libpd/psf_noresize_short.out
	exact $@ $^
	trace $@ $^

# A read into a table the patch does not define is refused (Pd posts `no such table` and reads nothing).
psf_nosuchtable-libpd psf_nosuchtable-pdlang:
	refused $@ $^ "which is not a table of the patch, is refused"

psf_notable-libpd psf_notable-pdlang: golden/libpd/psf_notable.out
	exact $@ $^
	trace $@ $^

psf_play-libpd psf_play-pdlang: golden/libpd/psf_play.out
	exact $@ $^
	trace $@ $^

psf_range_rt-libpd psf_range_rt-pdlang: golden/libpd/psf_range_rt.out
	exact $@ $^
	trace $@ $^

# A read at run time is not built: only a read the load cascade sends is. (Single quotes: the recipe's shell would
# run the backquotes.)
psf_reread-libpd psf_reread-pdlang:
	refused $@ $^ 'a `soundfiler read` at run time is not built'

psf_resize_down-libpd psf_resize_down-pdlang: golden/libpd/psf_resize_down.out
	exact $@ $^
	trace $@ $^

# Pd's `verbose(2)` post `warning: array t: clearing save-in-patch flag` when a -resize read resizes an array saved
# with its contents (B18, docs/DESIGN-soundfiler.md section 1: not modelled).
psf_resize_up-libpd psf_resize_up-pdlang: golden/libpd/psf_resize_up.out
	exact $@ $^
	trace-except $@ $^ "clearing save-in-patch flag"

psf_semi-libpd psf_semi-pdlang: golden/libpd/psf_semi.out
	exact $@ $^
	trace $@ $^

psf_semi_nosig-libpd psf_semi_nosig-pdlang: golden/libpd/psf_semi_nosig.out
	exact $@ $^
	trace $@ $^

psf_semi_two-libpd psf_semi_two-pdlang: golden/libpd/psf_semi_two.out
	exact $@ $^
	trace $@ $^

psf_short-libpd psf_short-pdlang: golden/libpd/psf_short.out
	exact $@ $^
	trace $@ $^

psf_sigsub-libpd psf_sigsub-pdlang: golden/libpd/psf_sigsub.out
	exact $@ $^
	trace $@ $^

psf_sigsub_chain-libpd psf_sigsub_chain-pdlang: golden/libpd/psf_sigsub_chain.out
	exact $@ $^
	trace $@ $^

psf_skip-libpd psf_skip-pdlang: golden/libpd/psf_skip.out
	exact $@ $^
	trace $@ $^

psf_stereo1-libpd psf_stereo1-pdlang: golden/libpd/psf_stereo1.out
	exact $@ $^
	trace $@ $^

psf_stereo2-libpd psf_stereo2-pdlang: golden/libpd/psf_stereo2.out
	exact $@ $^
	trace $@ $^

psf_sum-libpd psf_sum-pdlang: golden/libpd/psf_sum.out
	exact $@ $^
	trace $@ $^

psf_tabread-libpd psf_tabread-pdlang: golden/libpd/psf_tabread.out
	exact $@ $^
	trace $@ $^

# A read that Pd answers with its usage error (no file name) is refused: Pd reads nothing.
psf_usage-libpd psf_usage-pdlang:
	refused $@ $^ "that Pd answers with its usage error"
