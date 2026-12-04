# devx: the pdlang developer-experience suite (v0)

Design: `docs/PROPOSAL-DEVX-SUITE.md` (PLAN D57, D107; adopted for Phase 4a). This directory is suite v0: the runner, the
rubric, the judge prompt, the calibration set, and 12 scenarios (A01, A02, A07, A08, C01 to C06, D01, D05). It measures how
pleasant and efficient pdlang is to use, next to hvcc (Python to C to cc), clang (the convention reference) and Pd vanilla
(N/A until Phase 4b).

Two halves:

- **Deterministic half**, scored here by `run_devx.py`: exit codes, whether a message names the right file / object / line /
  coordinates, artifact exists and has the right format, number of commands and time to the first artifact, quiet success,
  machine-readable errors. A failed check is a finding, not a test failure. The C (diagnostics) scenarios check no line
  length (`max_line_length` stays for other uses): pdlang prints each message whole on its line and each note as a fact
  of its own, wrapping only on a terminal (docs/CLI.md "Diagnostics").
- **Judged half**, scored by the separate DevX judge (PLAN escalation E1, proposal section 10.1): discoverability, effort,
  localisation, cause and fix, verbosity, patcher vocabulary, runtime traceability, scriptability. The runner never scores
  these: reports show `pending (E1)`.

## Run it

Needs docker and `SCRATCH_DIR`; everything runs in the pinned container (`ci/container.sh`, not modified here).

```bash
export SCRATCH_DIR=<your scratch>
python3 devx/run_devx.py run                    # builds pdlang (cargo build into scratch), runs all scenarios
python3 devx/run_devx.py run --only C02 D01     # scenario ids or prefixes
python3 devx/run_devx.py run --tools pdlang,hvcc --no-build
# output: $SCRATCH_DIR/devx-run/<run-id>/<scenario>/<tool>/{transcript.json,transcript.txt,work/}, run.json, report.{json,md}
python3 devx/run_devx.py report <run-dir> devx/reports/DEVX-<name> [--observed <md>] [--publish devx/reports/<dir>]
python3 devx/run_devx.py judge-packet <run-dir> <out-dir> [--seed S]      # blinded packets + LABEL-KEY.json
python3 devx/run_devx.py aggregate <samples-dir> [--packets <out-dir>]    # median, spread flag, calibration flag
python3 devx/run_devx.py calibration <run-dir> <out-dir>                  # rewrite CAL-*.txt from judge/calibration/sources.json
bash ci/container.sh run python3 -m unittest discover -s devx -p 'test_run_devx.py' -v   # the unit tests
```

The host's `python3` is 3.7: `run` only re-executes itself inside the container (Python 3.12). The other sub-commands read the
scenario files (`tomllib`, Python 3.11+), so run them in the container too:
`bash ci/container.sh run python3 devx/run_devx.py report <run-dir> devx/reports/DEVX-<name>`.

## Layout

```
devx/
  run_devx.py            runner, checks, report, blind labels, judge packets, aggregation
  test_run_devx.py       unittest (loader, every check kind, redaction, aggregation, runner mechanics)
  tools/hvcc             shim: the image has no `hvcc` console script; this is exactly `sys.exit(hvcc.main())`
  hosts/host_pdlang.c    the suite's stand-in for the user's own C application (pdlang ctx ABI)
  hosts/host_hvcc.c      the same for the Heavy C API
  judge/rubric.md        the 8 dimensions, anchors 1 to 5, scoring rules
  judge/judge_prompt.md  the instruction set of one judge sample, the JSON schema, the 3-sample procedure
  judge/calibration/     CAL-1..3.txt (blinded reference transcripts), reference-scores.json (provisional),
                         sources.json (OPERATOR ONLY: which tool each one is)
  scenarios/<group>/<id>/scenario.toml + patches + C analogues + Makefiles
  reports/               DEVX-<name>.md/.json and the transcripts they came from
```

## scenario.toml

```toml
id = "C02-unknown-object"          # <letter><nn>-<slug>
persona = "P1"                     # P1 patcher, P2 embedded / C developer
title = "..."
task = "..."                       # what the user is asked to do (the judge sees it)
compare = ["pdlang", "hvcc", "clang", "pd-vanilla"]   # pd-vanilla is always N/A in v0
judged = ["localisation", "cause_fix", ...]           # dimensions for the DevX judge (not scored here)
[ground_truth]                     # free keys; the judge sees them. file, object, pd_location, cause, fix, ...

[tools.pdlang]
docs_allowed = "..."               # REQUIRED: which docs the simulated user may use
files = ["c02_typo.pd"]            # copied into the work dir (stems are unique across the suite)
artifacts = ["c02_*.o"]            # globs that count as the usable artifact (time / command counts)
[[tools.pdlang.steps]]             # the commands the user types, in order
id = "build"
cmd = "pdlang render-emit-ctx c02_typo.pd c02_typo.o"
decisive = true                    # the step most checks look at (default: the last user step)
[[tools.pdlang.steps]]
id = "link"
suite = true                       # a suite step: not a user command, not counted

[[checks]]
id = "names_the_object"
kind = "mentions"                  # exit_code, step_exit, mentions, absent, max_lines, max_line_length,
pattern = { pdlang = "oscc~", hvcc = "oscc~", clang = "ccount" }   #   count_lines, stdout_max_bytes, json_output,
```

Check parameters: `step` (default: the decisive step), `steps` (search several steps), `stream` (`diagnostic` by default:
pdlang = stderr, hvcc = stdout + stderr, clang = stderr; or `stdout`, `stderr`, `all`), `flags = "i"`, `if_exit = "nonzero"`
(n/a unless the step exited that way), `tools = [...]` (apply to these tools only), `informational = true` (recorded as `info`,
not counted), and any parameter may be a table keyed by tool (`pattern = { pdlang = ".." }`; a tool without an entry is n/a).
Also: `artifact_exists`, `artifact_absent`, `artifact_format` (`glob`, `format` = elf-x86-64 | elf-arm | wasm),
`commands_max` / `commands_total_max` / `time_to_artifact_max_s` (`n`), `no_unexpected_files` (`allowed` globs), `not_in`
(exit codes that must not occur). Exit statuses are reported as a shell does: a process killed by SIGSEGV is 139.

## Add a scenario

1. `devx/scenarios/<group>/<id>/scenario.toml` plus its files. Hand-write small `.pd` files with a stem unique in the suite.
2. Write the ground truth first, then the commands a user of each tool would type given only `--help` and the docs you list
   in `docs_allowed`, then the checks. Add a C analogue for clang only where it is a fair convention reference.
3. `bash ci/container.sh run python3 -m unittest discover -s devx -p 'test_run_devx.py'` (it loads every scenario), then
   `python3 devx/run_devx.py run --only <id>`.
4. Held-out scenarios belong to the operator and live outside this repository (proposal section 10.2). Do not add any.

## Running the judged half (E1)

See `judge/judge_prompt.md`: `judge-packet`, three fresh judge sessions per scenario, `aggregate --packets`. The reference scores
for the calibration set are `provisional: operator to confirm`.

## Limits of v0

Pd vanilla is not run (N/A). Integration scenarios (B) and the scenarios that need abstractions, debug info or probes
(A03 to A06, C07 to C12, D02 to D04, D06, D07) are not in v0. The hvcc "user" uses a shim for the console script. The clang
rows run an analogous C task. Patches are small and hand-written. The host programs are the suite's, not a user's. wasm and
ARM objects are checked for format, not linked into a host. Wall times are single measurements on one machine.
