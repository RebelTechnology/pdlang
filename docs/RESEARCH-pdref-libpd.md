# The pdref corpus rows still below 90 dB in `libpd` / `pdlang` mode: causes and fix order

Cycle 131 measurement (w3-pdreflow) at project master 6b5ebc4d. Evidence, commands and every number:
`35ea9b65:harness/evidence/pdreflow-cycle131/RESULTS.md`. Pd is vanilla Pd 0.56-5 (the libpd library). The companion documents
for the library patches and FascinationMachine are `docs/RESEARCH-plib-libpd.md` and `docs/RESEARCH-fm-libpd.md`.

## What was measured

`ci/gate.sh pdref-gate` lists 9 rows in libpd mode and 19 in pdlang mode that were below 90 dB vs libpd in the pre-D1
baseline (`harness/baselines/pdref-pd.json`) and still are ("still-low": the gate counts them but does not fail on them).
A pdlang-mode run without `osc-1word` (`35ea9b65:harness/evidence/pdfmasplit-cycle129/no-osc-1word.patch`) splits the pdlang list:

- 10 rows are `osc-1word` only (inf without it). E5, which `osc~` to keep, is open, so they wait for it.
- 9 rows are the libpd-mode 9, at exactly their libpd-mode SNR without `osc-1word`. pdlang mode has no cause of its own here.

So four libpd-mode causes account for every remaining non-`osc~` gap in the corpus. Each is pinned by probes against Pd,
with a Pd-equivalent variant (a byte-identical Pd render) that pdlang matches at inf where one exists.

## The causes

| Cause | Rows (libpd mode) | What Pd does | Where pdlang differs |
|---|---|---|---|
| A. `vd~` / `delread4~` last-sample band (**done, cycle 132**) | j20_clampboth, j20_clampboth@44100/37/300, v3_mod, v3_mod@96000/64/500, v9_mulin | for `delsamps` in `[limit - 1, limit)` (`limit = c_n - 64`) its 4-point window reads its block-written `c_n`-sample ring | per-sample ring of `c_n + 1`: `src/lower/delay.rs:628-629` (`pd_cap_at`), read in `pd_vd_ir` `src/lower/delay.rs:842`, ring index `:891`; known limit in the doc comment `:839` |
| B. Duplicate `s~` / `catch~` name (**done, cycle 132**) | tc8, slice0_TEST_SR_MULTISEND_PD | "multiply defined": `throw~` feeds only the first-created `catch~`, `r~` reads only the first-created `s~` | hvcc's rule kept: every `catch~` sums every `throw~` (`pd_reads`, `src/lower/sendrecv.rs:291`, `ReadKind::Mix` `:225`); an `r~` with 2 `s~` sums both (`ReadKind::Sum2`, `:250-251`, skipped by `pd_reads` at `:306`) |
| C. Fan-in sum order (**done, cycles 132-133**) | k1_cancel_order_a | adds each source into the inlet when the DSP sort schedules it (newest-created source first) | hvcc's connection-order left fold in every mode: `src/lower/resolve.rs:58` (`InletOrder`, `src/lower/plans.rs:155`) |
| D. `biquad~` default ff1 (**done, cycle 132**) | q_bq3_cascade_partial | a missing coefficient is 0 (`atom_getfloatarg`) | was: ff1 defaulted to hvcc's 1 in every mode. Now `biquad_args_mode` (`src/lower/filters.rs`) gives 0 in pd modes, called from `src/lower/build.rs`; hvcc mode keeps 1 |

Notes:

- A: the band is narrower than the comment at `delay.rs:839` says ("up to 3 samples"). The clamp itself, both constant
  clamps, and delays 1.6 samples or more below `limit` all match at inf, in both DSP sort orders. Every libpd-mode
  difference run of the five rows lies in the band (`band.py`), and the first difference of each row is predicted from
  the patch to within one sample (`firstband.py`). `docs/RESEARCH-fm-libpd.md`'s moving-delay gap on FascinationMachine
  (45-82 dB) may be the same cause. It is not measured.
- B: both rows print Pd's `multiply defined` warning, so they are likely among B105's "7 pd-console rows" (not confirmed:
  B105 does not name them).
- C: `pd_dsp_order` (`src/lower/delay.rs:536`) already gives Pd's sort for a flat patch. A patch it refuses (sub-patches,
  unknown classes) keeps today's order.
- A (done, cycle 132, w4-pdvdband, `35ea9b65:harness/evidence/pdvdband-cycle132/RESULTS.md`): the pd-mode ring holds `c_n + 2`
  samples, and with the reader first a window sample `c_n` or more behind Pd's write pointer reads the newer sample, as
  Pd's `c_n`-sample ring does. All 5 rows are inf in libpd mode. In pdlang mode v9_mulin is inf and v3_mod /
  v3_mod@96000 are inf on the left; what remains on j20 x2 and the v3_mod right channels is `osc-1word` (inf without
  it), below K5's 80 dB. Not fixed: the writer-first band at tick 0 (probe a10), where Pd reads a sample 63 ahead.
- B (done, cycle 132, w2-pdsigdup, `35ea9b65:harness/evidence/pdsigdup-cycle132/RESULTS.md`): a duplicate `s~` / `catch~` name
  binds the first-created object in libpd and pdlang mode (`SendRecvPlan::pd_reads`, `ReadKind::Zero`). tc8 and
  slice0_TEST_SR_MULTISEND_PD are inf in both modes; probes b1-b6 inf.
- C (done, cycle 132 w2-pdsigdup and cycle 133 w2-pdsnapfanin, `35ea9b65:harness/evidence/pdsigdup-cycle132/RESULTS.md`,
  `35ea9b65:harness/evidence/pdsnapfanin-cycle133/RESULTS.md`): a signal fan-in is the left fold in `pd_dsp_order` in libpd and
  pdlang mode (`resolve_fanin` / `pd_fanin_order`, identity binops included). k1_cancel_order_a is inf in both modes
  (o2_fanin3 and d4_dac21_fanin moved 148 dB -> inf); probes c1-c3 inf. Cycle 133 added the fan-in into a queue-lowered
  `snapshot~` / `threshold~` / `env~` (probe l1 -inf -> inf) and `pd_dsp_order` for sub-patches and abstractions (each
  canvas sorted on its own, a sub-canvas's chain added where its box is scheduled; probes n1-n8 inf).
- D (done, cycle 132, `35ea9b65:harness/evidence/pdbiquad-cycle132/RESULTS.md`): q_bq3_cascade_partial -inf -> 136.28 dB in both
  pd modes (left channel -inf -> inf, right 136.28 unchanged); probes d0-d2's left channel -inf -> inf, d3 and d0's right
  unchanged. No other pdref row moved in either mode, and hvcc mode's IR is identical on the 31 `biquad~` rows.
- None of the four is one of B105's named leftovers (j107e, r2_dac21_freq0, the `noise~` spectral rows). Cycle 130's
  `osc-1word` rows are the other 10 (`35ea9b65:harness/evidence/oschybrid-cycle130/RESULTS.md` section 2).

## Fix order

Each fix is libpd / pdlang mode only and leaves hvcc mode's IR unchanged. Each is checked line-exact or at inf against
its probes in `35ea9b65:harness/evidence/pdreflow-cycle131/probes/` (a9/a10, b1-b6, c1-c3, d0-d3) and then on its rows with
`ci/gate.sh pdref-gate`.

| Fix | Files | Clears (libpd mode; pdlang mode the same up to `osc-1word`) | Size |
|---|---|---|---|
| D (done, cycle 132) | `src/lower/filters.rs` (mode-dependent ff1 default), `src/lower/build.rs` (its one call site, :1396) | 1 row | smallest |
| B (done, cycle 132) | `src/lower/sendrecv.rs` (`pd_reads`: first-created `s~` / `catch~` per name; the rest read silence) | 2 rows | small |
| C (done, cycles 132-133) | `src/lower/resolve.rs` (`resolve_fanin`: in pd modes, order the fan-in by `pd_dsp_order`, which it only calls) | 1 row | small |
| A (done, cycle 132) | `src/lower/delay.rs` (`pd_vd_ir`: Pd's ring read for `delsamps` in `[limit - 1, limit)`) | 5 rows (pdlang: v3_mod@96000 and v9 to inf, j20 x2 and v3_mod to their `osc-1word` level) | largest |

**All four can run in parallel** when A stays inside `delay.rs`, because their files are then disjoint. If A has to change
the ring's capacity, which `build.rs` allocates, it shares `build.rs` with D: then run D first (a one-line change) and A
after it. Each fix that moves an object's status edits `docs/STATUS.md` / `docs/OBJECTS.md`, which are shared files, so the
planner assigns them to one worker or orders those edits.

After the four, the corpus's still-low rows in libpd mode are 0. In pdlang mode only the `osc-1word` rows remain (10 now,
13 if j20 x2 and v3_mod keep their `osc-1word` share), and those wait on E5.
