# tests/baselines/: the pd-mode baselines

The pd modes' regression check (gated in `ci/run.sh full`; see "The gate" below) compares a current `tests/tools/pdref.py --json` report against `pdref-pd.json` with
`tests/tools/pdref_baseline.py` (rows keyed by row name, so the `pd` -> `libpd` rename does not matter): a row
that was >= 90 dB SNR vs libpd here must stay >= 90 dB, unless the deviations file lists it.

`pdref-pd.json` is from an earlier tree, before the
`-fcompat=pd` -> `-fcompat=libpd` rename. Paths inside the files (`bin`, `rows_file`, pdcheck's `patch`) point at the
worktree and scratch of the run that took them; only row names, verdicts and SNRs are meant to be compared.

| File | What |
|---|---|
| `pdref-pd.json` | pdref corpus report, pd mode (the baseline) |
| `pdref-held-libpd.json`, `pdref-held-pdlang.json` | the held pdref reports per pd mode (section below) |
| `plibpd-<mode>.json`, `fmpd-<mode>.json` | the driven library and FascinationMachine legs' baselines (sections below) |

## Commands

From the worktree root, `SCRATCH_DIR` set to the session's own scratch, run one after another. The file
names keep `pd`, the libpd mode's name when `pdref-pd.json` was taken; pdlang refuses `-fcompat=pd`, so a report of
that mode is taken with `libpd`.

    bash ci/gate.sh pdref --pdlang-arg=-fcompat=libpd --json $SCRATCH_DIR/pdref-pd1.json   # a report like pdref-pd.json
    bash ci/gate.sh pdref --pdlang-arg=-fcompat=libpd --json $SCRATCH_DIR/pdref-pd2.json   # run-to-run check
    bash ci/gate.sh pdref --pdlang-arg=-fcompat=hvcc  --json $SCRATCH_DIR/pdref-hvcc.json  # the hvcc-mode reference
    bash ci/gate.sh pdcheck --json $SCRATCH_DIR/pdcheck-pd.json                            # pdcheck's verdicts

The hvcc-mode report (`pdref-hvcc.json`) and pdcheck's crash / refusal verdicts in pd mode (`pdcheck-pd.json`) of the
run that took `pdref-pd.json` are not in the tree; no gate or script reads them. The Counts section's hvcc row and
pdcheck line were read from them.

## The gate

`ci/run.sh full` checks against `pdref-pd.json` for each mode in `PDREF_GATE_MODES` (`ci/run.sh`: libpd and
pdlang): `pdref_gate_run` renders the corpus with `-fcompat=<mode>` and runs `tests/tools/pdref_baseline.py`.
It fails on a row >= 90 dB here that is below 90 dB in the current report, unless `deviations-<mode>.txt` lists it, and on a row
missing from the current report. It then checks the same report against `pdref-held-<mode>.json`
(section at the end). `deviations-pdlang.txt` has the file format in its header. `ci/run.sh pdref-gate` runs just this leg.

pdref defaults: rows `tests/corpus/corpus.txt` (206 rows when `pdref-pd.json` was taken, 250 renders = row x geometry), `--n-pd 2`, `--jobs 4`.

## Run-to-run spread

Two pd-mode runs of the corpus agree exactly: all 250 rows have identical `pd,pdlang`, `pd,hvcc` and `hvcc,pdlang` SNRs
on every channel and identical `pd_intra` (pd against itself: inf on all 250 rows). Spread 0 dB, so the
comparator needs no tolerance.

## Counts

pdref, by worst-channel snr(pd, pdlang) (pdref.py's bands; 250 renders):

| Mode | inf | >= 90 dB | 60-90 dB | < 60 dB | error | pd-create-err | noise~ | pd-unstable |
|---|---|---|---|---|---|---|---|---|
| pd (baseline) | 127 | 67 | 2 | 54 | 0 | 0 | 0 | 0 |
| hvcc (reference) | 18 | 15 | 77 | 109 | 0 | 0 | 31 | 0 |

So 194 rows (inf + >= 90 dB) are held to the bar; 56 are below it. In pd mode the 31 noise~ rows are compared
sample-wise (pdlang uses Pd's generator) and banded. pdref has no "refused" category: a refusal would show as
`error`, and there are none.

pdcheck, pd mode: 458 patches (corpus.txt, corpus-errors.txt, corpus-negative.txt), 3 emits each
(`drv`, `mul`, `ctx`) = 1374 emits: ok 672 (224 patches), refused 702 (234 patches), crashed 0, missing 0.

## plibpd-libpd.json, plibpd-pdlang.json

The driven OWL library leg of `full` (`plibpd_gate_run`, per mode of `PDREF_GATE_MODES`): compact per-row records
(`seo`, `state` audible / silent / refused / error, worst-channel `db`, `trace` exact / differs, first `error` line)
of `tests/tools/plibpd.py` on the 45 patches of `tests/tools/plib/gate-patches.txt`, compared by `plibpd.py --baseline`
(`compare()`; rules in its docstring and `ci/README.md`). A file is taken with `--write-baseline`:

    ci/container.sh run env CARGO_TARGET_DIR=$SCRATCH_DIR/pdlang_cargo_target python3 tests/tools/plibpd.py \
      --mode libpd --work $SCRATCH_DIR/plibpd --json $SCRATCH_DIR/driven_libpd.json \
      --write-baseline tests/baselines/plibpd-libpd.json --note "project master <commit>"
    # the same with --mode pdlang -> plibpd-pdlang.json

Two runs give identical records in both modes (run-to-run spread 0), so no tolerance. Retake a file only for an
accepted change that moves a row for a reason (`--write-baseline`), and say so in the commit.

`plibpd-deviations-<mode>.txt`: the leg's exception list, the format of `deviations-pdlang.txt`
with plibpd's `seo` as the row; read by default by `plibpd.py --baseline` when the mode's file exists (`--deviations
FILE|none` overrides), so a listed row that falls is `LISTED`, not a failure. `plibpd-deviations-pdlang.txt` has no
entries (FmPerc is inf in both pd modes on the tree the files were taken on).

### How the files were taken

Both files are `plibpd.py --write-baseline` records of one tree, taken with the debug pdlang
of `ci/gate.sh pdref-gate`; `plibpd-gate` prints 0 moved rows and 0 failures on it in both modes. They hold 37 audible
(all >= 90 dB), 8 silent on both sides, 0 refused, 0 error, in both modes; traces 36 line-exact / 9 differ (libpd),
41 / 4 (pdlang).

## fmpd-libpd.json, fmpd-pdlang.json

`fmpd_gate_run` compares `tests/tools/fmpd.py` (FascinationMachine I-V vs libpd) against these. Both match the tree
the held baselines were taken on: `bash ci/gate.sh fmpd-gate` printed 0 moved rows in both modes on it.

## pdref-held-libpd.json, pdref-held-pdlang.json: the held baselines

`pdref-pd.json` is libpd mode's acceptance baseline and stays as it is, but it holds only the 194 rows that were
>= 90 dB when it was taken: the 56 rows that improved since could fall back unnoticed. The held baselines are the
`tests/tools/pdref.py --json` reports of each pd mode on one tree: 250 renders, 239 inf and 11 >= 90 dB in
both modes. The gate (`pdref_gate_run`) runs `pdref_baseline.py` twice per mode on the same report: against
`pdref-pd.json` (unchanged), then against `pdref-held-<mode>.json` by the same >= 90 dB rule. `deviations-<mode>.txt`,
when it exists, applies to both.

Inf rows: held at inf in libpd mode, not in pdlang mode. `pdref_baseline.py --hold-inf` (self-test `test_hold_inf`) makes
a row that is inf in the baseline fall as soon as it is finite; the gate passes it in the modes of `PDREF_HOLD_INF_MODES`
(`libpd`). libpd mode is defined as matching vanilla Pd exactly, so a bit-exact row turning merely >= 90 dB there is a
real divergence. pdlang mode may trade exactness for speed within the 90 dB bar (its deviations in
`docs/DESIGN-compat.md`), so an inf row moving to, say, 120 dB there is allowed and holding it at inf would block that.

The files are run 1's reports of two `ci/gate.sh pdref-gate` runs on that tree (debug build). Their
run-to-run spread is 0 in both modes (every row's snr on every pair and channel, pd_intra, category). Retake a held
file the same way (two runs, run 1's report kept once run 2 agrees), only for an accepted change that moves a row for a
reason (an improvement, or a listed deviation), and say so in the commit.
