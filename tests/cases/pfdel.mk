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

# A box fed both by such bodies and by a periodic source: the finite total plus what the periodic source alone keeps
# pending, by a timing rule on the plan without the other schedules on the box (bounds.rs `split_feed`); these
# patches take the queue through their periodic source.

# 1, 2, 3 into a `pipe 100` at 0, 10, 20 ms and 8 every 30 ms from a `metro 30` started at load (stopped at 200 ms),
# flushed at 45 ms: 8 3 2 8 1, then the metro's 8 every 30 ms from 160 ms.
pfm_mix-libpd pfm_mix-pdlang: golden/libpd/pfm_mix.out
	exact $@ $^
	trace $@ $^

# 1 and 2 into a `pipe 100` at 0 and 10 ms and 7 from a `del 30` that re-arms itself (stopped at 200 ms), flushed at
# 45 ms: 7 2 1, then the del's 7 every 30 ms from 160 ms.
pfm_rearm-libpd pfm_rearm-pdlang: golden/libpd/pfm_rearm.out
	exact $@ $^
	trace $@ $^

# `makenote 64 100` fed 60 and 61 at 0 and 10 ms and 66 from a `metro 50` (stopped at 200 ms), `stop` at 45 ms: the
# note-offs of 61, 66, 60, then the metro's notes and their note-offs 100 ms later.
pfm_mk-libpd pfm_mk-pdlang: golden/libpd/pfm_mk.out
	exact $@ $^
	trace $@ $^
