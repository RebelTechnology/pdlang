# FFT / reblocking test patches (operator, 2026-11-21)

A corpus the operator curated to exercise reblocked-canvas + FFT work (the block-unit seam's BT4/BT5, and the
`fft~`/`rfft~`/`rifft~`/`framp~` classes already lowered at the 64-point tick). Ordered by what each patch tests. All
are from collections the operator has already verified, so each one's CURRENT pdlang refusal is known going in. Three
come with a measured libpd reference level (they make sound in libpd with NO input), so a render can be compared
directly; those are marked with their libpd RMS.

Relevant because the B134 spike census found the gated collections hold almost no FFT patches at the default block
(OWL PatchLibrary 0, FascinationMachine 0, ELSE 127 but all reblocked) — this corpus is the missing coverage for
proving reblocking end to end, and feeds G6 / B129 (widening the measured collections).

## Tier 1 — reblocking alone, no overlap, no audio input
- **J09.bandlimited.pd** — `block~ 512`, builds a table with `rfft~` + `tabsend~`. Pd docs examples, Improved BSD.
  https://github.com/pure-data/pure-data/tree/master/doc/3.audio.examples
- **I02.Hann.window.pd** — `block~ 512`, `rfft~` with a `tabreceive~` window. Same folder (Pd docs, Improved BSD).
- **e_resonzq-help.pd** — `block~ 4096 1`, `rfft~`. rjlib (BSD), https://github.com/rjdj/rjlib (`rj/e_resonzq.pd` and
  its help patch; operator's copy via PdParty samples).

## Tier 2 — overlap-add resynthesis, no audio input
- **I03.resynthesis.pd** — `block~ 512 4`, `rfft~`, `rifft~`, `tabreceive~`. The textbook case. Pd docs, Improved BSD.
- **e_vocoder-help.pd** — `block~ 1024 4`; **libpd RMS 0.258** (reference level). rjlib (BSD), `rj/e_vocoder-help.pd`.
- **sprayloops.pd** — `block~ 512 4`, `rifft~` only; **libpd RMS 0.022**. Brinkmann (LGPL2 / CC BY-SA per his
  pd-patches.html), https://www.martin-brinkmann.de/genmusic/sprayloops.zip

## Tier 3 — generative patches with sound in libpd (good for render comparison)
- **clickstrings1.pd** — **libpd RMS 0.119**. Brinkmann, https://www.martin-brinkmann.de/genmusic/clickstrings1.zip
- **euclidean_patterns1.pd** — **libpd RMS 0.122**. Brinkmann,
  https://www.martin-brinkmann.de/genmusic/euclidean_patterns1.zip
  (NOTE: generativemusic.html, source of the tier 2-3 archives, states NO licence — a licence gap to resolve before
  committing these as gated fixtures.)

## Tier 4 — effects with adc~ (the OWL use case)
- **I04.noisegate.pd, I05.compressor.pd, I06.timbre.stamp.pd, I07.phase.vocoder.pd** — the classic spectral effects.
  Pd docs, Improved BSD. They load `doc/sound/` files with `soundfiler`, so include that folder.
- **timbrestamp1.pd** (`block~ 1024 4`) and **morf2.pd** (`block~ 4096 4`) — Brinkmann instruments archive
  (LGPL2 / CC BY-SA), https://www.martin-brinkmann.de/mnb_instruments_wip.zip (`instruments/`).

## Tier 5 — larger stress test
- **qtfm1.pd** — 9 files, `block~ 4096 4 1`, `tabsend~`/`tabreceive~` between sub-patches; **libpd RMS 0.046**.
  Brinkmann, https://www.martin-brinkmann.de/pd/qtfm1.zip

## Licences (operator's summary)
- Pd docs examples: Standard Improved BSD.
- rjlib: BSD.
- Brinkmann: LGPL2 and CC BY-SA per his pd-patches.html. generativemusic.html (tier 2-3 archives) states NO licence —
  resolve before gating those (clickstrings1, euclidean_patterns1, sprayloops, and any other genmusic archive).

## Excluded by the operator
Patches needing externals (`playlist`, `sfz~`, `rj_*~`) or sample files from Brinkmann's own disk were left out.

## Suggested use (operator did not prescribe; Planner decides)
- The three reference-level patches (e_vocoder-help 0.258, sprayloops 0.022, qtfm1 0.046) plus clickstrings1 /
  euclidean_patterns1 give a libpd-comparable render WITHOUT needing input audio or external oracle — the cheapest
  path to a reblocking gate leg.
- Tier 1 proves reblocking with no overlap first (the simplest BT4 shape); tiers 2/5 add overlap-add; tier 4 adds
  `adc~` input (the OWL effect use case).
- Licence gap on the no-licence Brinkmann archives must be cleared before any of those become committed gate fixtures.
