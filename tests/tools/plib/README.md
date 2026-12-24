# tests/tools/plib -- the OWL patch library report

`ci/run.sh plib [plib_report.py args]` runs pdlang and mainline hvcc over the 70 Pure Data patches of the OWL patch
library that have a source file, and prints one line per patch plus the tallies. It is REPORT-ONLY (exit 0 whatever the
per-patch result; non-zero only when the harness breaks) and not part of `full`. Its gate mode, `ci/run.sh plib-gate`, is
part of `full` (next section).

## The gate

`ci/run.sh plib-gate` (also the leg of `ci/run.sh full` after the fm gate) runs `plib_report.py --gate`: only the patches in
`gate-patches.txt` (`<seoName> MATCH|MATCH-SILENT`), through the same route as the report (same generated events, same
comparisons), then one `plib gate:` line per patch.

* PASS (exit 0): every listed patch keeps its pinned verdict. A pinned `MATCH` must stay `MATCH` (a drop to `MATCH-SILENT`
  means hvcc's render went silent: the audio check is gone). A pinned `MATCH-SILENT` may be `MATCH-SILENT` or `MATCH`.
* FAIL (exit 1): a listed patch is `REFUSED` / `MISMATCH` / `LIMIT` / `HVCC-FAIL`, drops as above, or did not run. A
  `MISMATCH` (a wrong output) is also named on its own line.
* Harness error (exit 2): the library or the binary is missing, `main-files.txt` is stale, the gate list is malformed or
  names a patch the library does not have. A host without the library therefore FAILS the gate, as `fm-gate` does without
  the FascinationMachine corpus; `ci/container.sh` mounts `PDLANG_PLIB_SRC` when it exists.
* A patch that is not listed and newly matches is never a failure. The gate runs only the listed patches; `ci/run.sh
  plib-gate --gate-all` (arguments are passed to `plib_report.py`) runs all 70 and prints `plib gate: NEW <patch>` lines;
  `ci/run.sh plib` shows them too.
* Stability: events come from hvcc's IR and the fixed phase table (no randomness). The reference store does not keep a build
  with a `random` / `noise~` seed, so hvcc rebuilds it every run with a fresh seed; pdlang is seeded from that build's own
  `cRandom_init` values (`plib_seeds`), so both sides draw the same stream.
* To gate a patch that newly matches, append `<seoName> <verdict>` to `gate-patches.txt`. `--gate FILE` takes another list
  (used for the mutation check, a temporary list in scratch).

## Traces and `--show-diff`

* The two native traces each compiled row compares are written to `<evidence>/traces/<seoName>/ref.txt` (hvcc's)
  and `pdlang.txt`, so a `natH=DIFF` can be read line by line.
* `--show-diff` appends a section after the report: for each row whose `descN` or `natH` is DIFF, the differing
  descriptor lines (at most 40) and the first 20 differing trace lines, as unified-diff lines with no context (`-`
  hvcc's, `+` pdlang's), each prefixed `#  <seoName>: `. The report above it is unchanged.

## A probe corpus (`--corpus <dir>`)

`--corpus` runs any directory laid out as the library is: `INDEX.json` (`[{"seoName": ..., "files": [{"file":
...}]}]`), `<seoName>/<main>.pd`, and its own `main-files.txt` (the map, read in place of this directory's, re-derived
and checked against `INDEX.json` as for the library). A `<main stem>.events.txt` beside a probe replaces its generated
event list. Give the directory as an absolute path. Each probe is checked against mainline hvcc and goes through the
same reference-store routes as the library's rows, keyed by its own content. The inventory self-test
(`tests/tools/test_plib.py`) reads only the library's map; a probe corpus needs no listing there.

The corpus (`../owl-patch-repos/PatchLibrary`, env `PDLANG_PLIB_SRC`) is mounted read-only by `ci/container.sh` and used
in place. Its authors' licences are unstated: nothing of it is copied into this repo. Only facts about it are committed
(names, counts, which objects a file holds, and the report).

| file | what |
|---|---|
| `plib_report.py` | the report: hvcc probe through the reference store, generated events, the three emits, the parity row, the tallies |
| `inventory.py` | reads `INDEX.json` + `patch.json`, derives each patch's main file; `--map` writes `main-files.txt`, default writes `INVENTORY.md`, `--check` fails if the map is stale (plib re-checks it on every run) |
| `gate-patches.txt` | the patches `ci/run.sh plib-gate` keeps matching, with the verdict each must keep (hand-edited; see "The gate") |
| `main-files.txt` | `<seoName> <main file> <note>`: generated, do not edit |
| `INVENTORY.md` | the 81 library entries / 70 with a source file, their main file, `adc~`, MIDI inputs, annotations and library parameters: generated, do not edit |
| `events/` | (optional) a hand-written `<main file stem>.events.txt` in param_vectors.py's format replaces the generated list for that patch; none yet (a probe corpus keeps its lists beside its probes) |
| `../test_plib.py` | self-test (main-file rule, event generator, seed mapping, cause normalisation, subnormal count, the OWL wrapper's `owl_params.h` and the OWL host drive `tests/tools/owl/pdlang_owl_shim.c`); runs first in `ci/run.sh plib` |

## Verdicts

`MATCH` and `MATCH-SILENT` (hvcc's own render is all zero under the events: a weak audio check, though the trace of
hvcc's `s` sends / `print`s is still compared line by line; `trace=<n>lines` says how many there were) mean all three emits
succeed and fm_report's parity row passes: hvcc native (gcc) and emcc against pdlang native and wasm, same events, trace and
parameter descriptor equal, audio equal or >= 90 dB, ARM links. `MISMATCH` = pdlang compiles it and the output
differs: a wrong output, printed first. `REFUSED` = an emit fails (the first diagnostic is shown; `pdlang dev queue-diag
--all` then lists every run-time-queue blocker of the patch, summarised at the end). `LIMIT` = the harness could not decide.
`HVCC-FAIL` = hvcc does not compile the patch.

## Events

See the docstring of `plib_report.py`: 94 blocks of 512 samples in four phases; every hvcc host parameter (`@hv_param` /
`@owl`) and OWL-legacy receiver (`Channel-A..H`, `Channel-Push`) visits four positions of its range; buttons pulse; a few MIDI
notes where hvcc has `__hv_notein` (and cc / bend / program / touch where it has those); the shared adc input
of param_vectors.py is fed to every patch (a patch without `adc~` ignores it).

## Harness limits fixed and found

1. seed mapping (hvcc's `cRandom_init` seeds to the file's `random` / `noise~` boxes): the multiplier is also read from a
   `cBinop_init` constant, `pd @hv_obj random` boxes are accepted (range unchecked and reported as unverified);
2. a `\$1` creation argument of `random` (unset in a top-level patch = 0) does not abort the run;
3. the directory the shared `adc_input.f32` is written into is created (`fm_report.py` `parity`, which `ci/run.sh fm` runs too);
4. a patch with no `dac~`: both param drivers (`param_hv_main.c`, `pdlang_param_shim.c`) clear the output block before
   every `process <n>`, so an unwritten output reads as 0.0, not as heap junk or the previous block's samples. Subnormals
   are not flushed: the bar sees raw samples, and the row's `subnormals=` column only counts them (information, never a
   verdict).
