# A flushed `pipe` and a stopped `makenote` fed from several `del` bodies on the run-time queue in the pd modes
# (docs/DESIGN-delay.md): each feeder runs a fixed number of times in a whole run, so the box holds at most the
# messages ever scheduled on it (bounds.rs `feed_total_bound`), and its flush sends them newest first. Each patch
# has a `metro 1000` so it takes the queue. Each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# 1, 2, 3, 4 into a `pipe 100` at 0, 10, 20, 30 ms (three from `del`s), flushed at 45 ms from a fourth `del`: 4 3 2 1;
# then 5 and 6, scheduled right after the flush, at 145 ms.
pfd_four-libpd pfd_four-pdlang: golden/libpd/pfd_four.out
	exact $@ $^
	trace $@ $^

# `makenote 64 500` fed 60 .. 64 at 0 .. 40 ms (four from `del`s), `stop` at 100 ms from a `del`: the note-offs of 64,
# 63, 62, 61, 60; then 70 and 72 from two more `del`s, their note-offs 500 ms later.
pfd_mkmany-libpd pfd_mkmany-pdlang: golden/libpd/pfd_mkmany.out
	exact $@ $^
	trace $@ $^

# 1, 2, 3 into a `pipe 100` at 0, 10, 20 ms; the 20 ms `del` also re-arms a `del 30` started at load (due at 50 ms),
# so the flush at 45 ms runs while it is pending: 3 2 1, then its 7 at 150 ms.
pfd_rearm-libpd pfd_rearm-pdlang: golden/libpd/pfd_rearm.out
	exact $@ $^
	trace $@ $^
