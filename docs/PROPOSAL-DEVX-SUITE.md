# PROPOSAL — pdlang Developer-Experience (DevX) test suite

**Status: adopted. Suite v0 is in `devx/` (`devx/README.md`).**

## 1. Purpose

The parity gates show that pdlang produces the *right* audio. They say nothing about whether pdlang is *pleasant and
efficient to use*. The DevX suite measures that. It runs on every **major release candidate**, uses an **LLM judge** for the
qualitative parts, and compares pdlang against **hvcc**, **clang** and **Pd vanilla** on the same tasks.

It answers four questions:
1. **Build:** how easy is it to turn one or many `.pd` files into usable artifacts for each target?
2. **Integrate:** how easy is it to *use* the output (link into C, run in a browser or wasm runtime, flash to a Cortex-M device)?
3. **Diagnose compile errors:** does the compiler point at the right object, at the right level of detail, in terms a patcher understands?
4. **Debug at runtime:** when audio goes wrong (NaN, blow-up, crash), can someone reading the `.pd` source get back to the responsible object?

## 2. Principles

- **Black-box, persona-driven.** Each scenario is a task given to a "user" persona, not a unit test. Two personas:
  *P1 patcher*: knows Pd well, knows C or the command line only a little. *P2 embedded/C developer*: knows clang, gdb and
  Make, knows Pd only a little.
- **Hybrid scoring.** Anything with a ground truth (exit code, whether the error names the right file, object and inlet,
  whether the artifact links, time to a working build) is scored **deterministically** by the runner. The LLM judge scores
  only what needs judgement: clarity, verbosity, actionability, discoverability, comparison with other tools. It must quote
  evidence from the transcript for every score.
- **Comparative.** Every scenario that makes sense for another tool is also run through hvcc (Python → C → cc), Pd vanilla
  (console messages; for diagnostics only) and clang. **clang is the reference standard** for CLI and diagnostic conventions:
  where pdlang differs from clang without a Pd-specific reason, that counts against it, even if it matches
  hvcc. hvcc is the baseline for *effort* (how much work the end-to-end workflow takes), not for conventions. The judge
  scores pdlang *relative* to these baselines, not in a vacuum.
- **Reproducible.** Runs happen inside the pinned build container (`ci/container.sh`). Each scenario is fixed data (patch files +
  task text + ground truth) and the runner captures a full transcript (commands, stdout, stderr, exit codes, wall time,
  artifacts).
- **Anti-gaming.** pdlang must not be tuned to the test. A **held-out** set (about 40% of the diagnostics and runtime
  scenarios) lives outside the repo, owned by the suite's maintainer, and is never shown to contributors. Visible and held-out scores are
  reported side by side; a large gap is a finding in itself.
- **Advisory first.** For the first two RCs the suite produces a report and a ranked improvement list, but does not gate. It
  then becomes a gate against *regression* only: no dimension may fall by more than one point versus the previous RC without
  the maintainer's sign-off.

## 3. Layout

```
devx/
  README.md                  how to run, how to add a scenario
  run_devx.py                runner: executes scenarios, captures transcripts, applies deterministic checks
  judge/
    rubric.md                dimensions + 1..5 anchors (below)
    judge_prompt.md          instructions to the LLM judge (blind labels, evidence quotes, JSON output)
    calibration/             3 hand-scored reference transcripts used to calibrate each run
  scenarios/
    A-build/  B-integrate/  C-diagnostics/  D-runtime/
      <id>/
        scenario.toml        persona, task text, tools to compare, deterministic checks, ground truth
        *.pd                 patch files (main + abstractions)
        host/                optional C / JS / firmware host code for integration tasks
```

A run's reports are written outside the tree: `<out>/DEVX-<rc>.md` (human report) and `<out>/DEVX-<rc>.json`
(machine-readable scores).

`scenario.toml` example (diagnostics):

```toml
id = "C07-nested-abstraction-bad-inlet"
persona = "P1"
task = "Compile main.pd for native. If it fails, find and explain the problem."
files = ["main.pd", "voice.pd", "env.pd"]
compare = ["hvcc", "pd-vanilla"]
[ground_truth]
file = "env.pd"
object = "lop~ 2000"
pd_location = "canvas env.pd, object #4 at (120, 85)"
cause = "connection into inlet 2 of lop~, which has inlets 0..1"
instance_path = "main.pd -> voice.pd (instance 2 of 4) -> env.pd"
[checks]
exit_code_nonzero = true
mentions_file = "env.pd"
mentions_object = "lop~"
mentions_instance_path = true
```

## 4. Scenario catalogue (initial ~36 scenarios)

### A — Build (deterministic + judged)
| ID | Scenario |
|---|---|
| A01 | First contact: install, `pdlang --help`, compile the hello-world `osc~ → dac~` with no docs other than `--help`. Measures time-to-first-artifact and the number of commands. |
| A02 | Single file → native object + header; then the same for `--target wasm32` and `--target thumbv7em` (Cortex-M4F). |
| A03 | Multi-file: `main.pd` + 3 abstractions in a subdirectory, a `[declare -path lib]`, one abstraction instantiated 4× with `$1` arguments. |
| A04 | Subpatches (`[pd voice]`) and graph-on-parent mixed with abstractions. |
| A05 | Missing abstraction / wrong search path: should be a clear *build* error, not a parse error. |
| A06 | Incremental rebuild after editing one abstraction: what is rebuilt, how long, is the output deterministic? |
| A07 | Choosing options: sample rate, block size, optimisation level, debug info. Are they discoverable and named like clang's (`-O2`, `-g`)? |
| A08 | Build from a Makefile / CMake / cargo build script: is there a stable, scriptable CLI (exit codes, `--emit`, `-o`, `--json`)? |

### B — Integrate the output (optional per RC, deterministic + judged)
| ID | Scenario |
|---|---|
| B01 | Link the native object into a 40-line C host, process blocks, write a WAV. Is the generated API (`pdlang_ctx_size/init/process`) discoverable and documented in the header? |
| B02 | Run the wasm output in the browser via AudioWorklet and in wasmtime. How much glue is required compared with hvcc's JS target? |
| B03 | Cortex-M: link into a bare-metal / OWL-style firmware stub; memory footprint, static vs dynamic allocation, no libc surprises. |
| B04 | Parameters and messages: drive a `[r freq]` / control inlet from the host. (Exercises control-rate design once it exists; until then it is scored N/A, not 0.) |
| B05 | Compare with the equivalent hvcc workflow end to end: commands, generated files, lines of glue. |

### C — Compile-time diagnostics (ground truth + judged)
Graded simple → complex. Each has a precise ground-truth locus.
| ID | Error |
|---|---|
| C01 | Missing `;` / truncated record (file corruption). |
| C02 | Unknown object `oscc~` (typo); expected: "did you mean `osc~`". |
| C03 | **Valid Pd but not yet supported by pdlang** (e.g. `vcf~`). Must be clearly distinguished from C02: "unsupported", not "invalid". |
| C04 | Bad argument: `lop~ abc`. |
| C05 | Connection to a non-existent outlet or inlet. |
| C06 | Control outlet into a signal-only inlet (and the reverse), using Pd's actual rules. |
| C07 | The C05 error inside an abstraction three levels deep, instantiated many times: must name the **instance path**. |
| C08 | DSP cycle without a delay (`[+~]` feeding itself): must identify the cycle members. |
| C09 | Several independent errors in one patch: reported together? Deduplicated across instances? Cascades suppressed? |
| C10 | `$1` argument expansion producing an invalid value in one instance only. |
| C11 | Wrong `[declare]` / search path, and an abstraction that shadows a built-in object. |
| C12 | Large real-world patch (≥ 200 objects) with one subtle error: signal-to-noise of the output. |

For each, the deterministic checks are: exit code; whether the message names the file, the object (class + args), Pd's own
object index **and** canvas coordinates (so the user can find the object in the Pd GUI), the instance path; message count;
line count. The judge scores clarity, actionability, verbosity, and comparison with Pd vanilla's console, hvcc's error (often
a Python traceback or a C compiler error in generated code) and clang's caret-and-note style. An optional deterministic check
covers `--error-format=json`, needed for editors or a Pd GUI plugin that highlights the object.

### D — Runtime debugging (ground truth + judged)
| ID | Situation |
|---|---|
| D01 | `/~` by a signal that reaches 0 → inf/NaN at the output. Can the user find *which object* first produced a non-finite value? |
| D02 | Feedback blow-up through a filter with unstable coefficients. |
| D03 | Denormal slowdown (decaying feedback) on native and Cortex-M. |
| D04 | Out-of-range table or delay access (once tables and delays exist): crash or silent garbage, and how is it reported? |
| D05 | Host misuse: wrong buffer size, `process` before `init`, ctx too small. Is there a clear error in debug builds? |
| D06 | A crash (trap) in wasm and a HardFault on ARM: does the backtrace or fault address map back to `file.pd`, object index, class, instance path? With `-g`, does gdb / lldb / wasmtime show frames such as `lop~#4 @ env.pd (voice instance 2)`? |
| D07 | "Probe" workflow: dump the signal at a chosen object (Pd's `[print~]` equivalent) or assert finiteness in debug builds, without editing the patch. |

These depend on capabilities pdlang doesn't have yet (debug info, NaN checks, probes). Until they exist, the scenario runs
and records what the user actually gets (most likely: a bare address and no mapping). That *is* the finding.

## 5. Rubric (judge scores 1–5 per dimension, with evidence quotes)

| Dimension | 1 | 3 | 5 |
|---|---|---|---|
| **Discoverability** | Must read source code to find the command | `--help` is enough with some trial and error | Obvious first try for a clang user; flags and output defaults match clang's |
| **Effort** (commands, glue, time) | Much worse than hvcc | On par with hvcc | Clearly simpler than hvcc |
| **Localisation** (errors) | No location, or a wrong one | File + object index | File + object (class, args) + GUI coordinates + instance path |
| **Cause & fix** | Wrong or missing cause | Correct cause, no suggestion | Correct cause + actionable fix (did-you-mean, valid inlet range) |
| **Verbosity** | Noise buries the message, or a bare code | Acceptable | One headline per error, details on demand (`-v`), cascades suppressed |
| **Patcher vocabulary** | Leaks compiler internals (IR names, Rust panics) | Mixed | Speaks Pd: objects, inlets, outlets, canvases, abstractions |
| **Runtime traceability** | Bare address / silent | Can be traced with effort (map file, addr2line) | Backtrace or probe names the object and instance directly |
| **Scriptability** | Inconsistent exit codes, no machine-readable output | Consistent exit codes | `--json` diagnostics, deterministic outputs, stable CLI |

Each scenario also gets an overall score and **up to three ranked improvement suggestions**, each with an expected impact
and an effort estimate. The report merges these into a single ranked improvement list for the RC.

## 6. Judging protocol

- **Independent judge:** a separate model run, not a reviewer of pdlang's code, with no access to pdlang's source code, only to
  transcripts, scenario files and the rubric (so it judges experience, not intent).
- **Blind labels:** transcripts are shown as Tool A/B/C where the tool's identity isn't obvious from the output. (pdlang's
  name in its own messages is redacted; the comparison itself is not.)
- **Calibration:** each run first scores the three calibration transcripts. If the judge deviates by more than one point on
  any dimension, the run is flagged.
- **Variance control:** 3 independent judge samples per scenario; report the median and flag any spread above 1.
- **Output:** JSON per scenario (scores, quoted evidence, suggestions) → `<out>/DEVX-<rc>.json`; plus a markdown report
  with a score table, the change versus the previous RC, visible-vs-held-out comparison, and the ranked improvement list.

## 7. Integration with the release process

- Runs at each **major release candidate**, and on demand by the suite's maintainer. Not on every change: cost, and
  it would encourage tuning to the test.
- The ranked improvement list becomes **backlog input**: its suggestions are triaged into the project's backlog (high-impact,
  low-effort items first) like any other finding.
- Gate policy as described in §2: advisory for two RCs, then a regression gate with the maintainer's sign-off.

## 8. Enabling work (prerequisites; pdlang's current state)

The suite scores the command line and the diagnostics pdlang has; both follow clang's conventions (§2), and `docs/CLI.md`
lists the options, the exit codes and the diagnostic format. The scenarios that need what suite v0 does not cover
(A03–A06, C07–C12, D02–D04, D06, D07) are listed in `devx/README.md` "Limits of v0".

## 9. Rollout

**Suite v0** (`devx/`) holds the runner, rubric, judge prompt, calibration set and scenarios A01–A02, A07–A08, C01–C06,
D01, D05. The other scenarios of §4 are not in v0.

## 10. Decisions

1. **DevX judge is separate** from any reviewer of pdlang's code (its own role or model, with no source access).
2. **The suite's maintainer curates the held-out scenarios**, stored outside the repo. Contributors never author, read or tune
   against them.
3. **Any CLI work follows clang's conventions** (§2).
4. **The embedded integration target (B03: OWL firmware vs a generic Cortex-M host) is scored N/A.**
