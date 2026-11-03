# DevX rubric (suite v0)

Source: `docs/PROPOSAL-DEVX-SUITE.md` section 5. The 1, 3 and 5 anchors are the proposal's words, unchanged. The 2 and 4
anchors are interpolated here: a 2 is "closer to the 1 anchor than to the 3 anchor", a 4 is "closer to the 5 anchor than to
the 3 anchor", with the concrete markers below. The judge scores whole numbers 1 to 5 per dimension, with evidence.

Who scores: the separate DevX judge (PLAN E1, proposal section 10.1). Not the loop judge, not the engineer who built the
suite. The deterministic half (exit codes, mentions, artifact checks, counts) is scored by `run_devx.py` and is NOT repeated here.

## Dimensions

Each scenario names the dimensions the judge scores (`judged = [...]` in its `scenario.toml`). Score only those. A dimension
that does not apply to a tool in that scenario is `null` with a one-line reason, never a 1.

### Discoverability
How easily a user finds the command and the options without reading source.

| Score | Anchor |
|---|---|
| 1 | Must read source code to find the command |
| 2 | The command is only found by guessing; `--help` exists but does not name it, or hides it behind internal-sounding names |
| 3 | `--help` is enough with some trial and error |
| 4 | `--help` names the command and the main options; one or two clang habits do not carry over |
| 5 | Obvious first try for a clang user; flags and output defaults match clang's |

### Effort (commands, glue, time)
How much work end to end: commands typed, glue written, time to a working result. Compare with hvcc as the baseline.

| Score | Anchor |
|---|---|
| 1 | Much worse than hvcc |
| 2 | Somewhat worse than hvcc (extra steps or glue a hvcc user does not need) |
| 3 | On par with hvcc |
| 4 | Somewhat simpler than hvcc (fewer commands or no glue), but not clang-simple |
| 5 | Clearly simpler than hvcc |

### Localisation (errors)
Does the message put the user at the right place in their own patch.

| Score | Anchor |
|---|---|
| 1 | No location, or a wrong one |
| 2 | A location that is right only in the tool's own terms (an internal node or record number the user cannot map to the patch) |
| 3 | File + object index |
| 4 | File + object (class, args) + one of: GUI coordinates, line number, instance path |
| 5 | File + object (class, args) + GUI coordinates + instance path |

(Single-file scenarios in v0 have no instance path; a 5 there needs file + object text + coordinates + a physical line.)

### Cause & fix
Is the stated cause correct, and does the message help the user repair it.

| Score | Anchor |
|---|---|
| 1 | Wrong or missing cause |
| 2 | A cause that is true but stated in the tool's internal terms, or only implied |
| 3 | Correct cause, no suggestion |
| 4 | Correct cause, plus a hint (valid range, what was expected) |
| 5 | Correct cause + actionable fix (did-you-mean, valid inlet range) |

### Verbosity
Is the amount of output right for the problem.

| Score | Anchor |
|---|---|
| 1 | Noise buries the message, or a bare code |
| 2 | The message is findable but surrounded by a large dump, or repeated for one cause |
| 3 | Acceptable |
| 4 | One headline per error, a little surrounding noise |
| 5 | One headline per error, details on demand (`-v`), cascades suppressed |

### Patcher vocabulary
Does the message speak Pd.

| Score | Anchor |
|---|---|
| 1 | Leaks compiler internals (IR names, Rust panics) |
| 2 | Mostly internal terms (node, record, lowering, stage names) with one Pd word |
| 3 | Mixed |
| 4 | Mostly Pd terms (object, inlet, outlet, canvas); one internal term |
| 5 | Speaks Pd: objects, inlets, outlets, canvases, abstractions |

For the clang reference rows the vocabulary is C; score it as the equivalent: a 5 means it speaks the user's language
(identifiers, types, members), a 1 means it leaks compiler internals.

### Runtime traceability
When audio or the program goes wrong, can the user get back to the responsible object.

| Score | Anchor |
|---|---|
| 1 | Bare address / silent |
| 2 | A crash or failure status, but nothing the user can follow |
| 3 | Can be traced with effort (map file, addr2line) |
| 4 | A tool-supplied report names the place, but not the patch object (a C source line of generated code) |
| 5 | Backtrace or probe names the object and instance directly |

### Scriptability
Can the tool be driven from make, CI and editors.

| Score | Anchor |
|---|---|
| 1 | Inconsistent exit codes, no machine-readable output |
| 2 | Exit codes are consistent but unlike clang's (or errors go to stdout), and no machine-readable output |
| 3 | Consistent exit codes |
| 4 | Consistent exit codes and one of: dependency files, a machine-readable result, quiet success |
| 5 | `--json` diagnostics, deterministic outputs, stable CLI |

## Rules for scoring

1. **Evidence or no score.** Every score carries at least one verbatim quote from the transcript (a command, a line of output,
   an exit status shown in the transcript) that justifies it. A score without a quote is invalid; the aggregator rejects it.
2. **Score what the transcript shows**, not what the tool might do. Do not infer features that were not exercised.
3. **Relative to the baselines.** clang is the reference for CLI and diagnostic conventions: where a tool differs from clang
   without a Pd-specific reason, that counts against it even when it matches hvcc. hvcc is the baseline for *effort*, not for
   conventions. Pd vanilla is N/A in v0: never score a comparison against it.
4. **Blind labels.** Tools appear as `tool-A`, `tool-B`, `tool-C`. Never guess or state which is which; judge what you see.
5. **Ground truth first.** Read the scenario's ground truth, then the transcripts. A "correct cause" is one that matches the
   ground truth cause; a location is "right" only if it points at the ground-truth file / object / line.
6. **Do not reward the deterministic half twice.** Exit codes and artifact checks are already counted. Use them as context,
   not as a reason for a higher or lower judged score on their own.
7. **Overall score** per tool per scenario: an integer 1 to 5, the judge's overall impression, not an average.
8. **Suggestions**: up to three per tool per scenario, ranked, each with `impact` (high / medium / low) and `effort`
   (high / medium / low). Suggestions are about the tool, never about the suite.
9. **Silence.** A tool that accepted an input the ground truth says is invalid, and printed nothing, scores 1 on localisation
   and on cause & fix (there is no location and no cause) and `null` on verbosity and patcher vocabulary (there is no message
   to judge). A tool that crashed without a message scores 1 on runtime traceability.
10. **Clipped output.** `[... N lines omitted ...]` means the middle of a long output was removed for reading. Judge the
    clipped text you can see; if the omitted part could change a score, say so in the `note`.

## What this rubric does not cover

Integration scenarios (B01 to B05) are not in suite v0 and B03 (embedded integration) is N/A by the operator's decision
(proposal section 10.4). Held-out scenarios belong to the operator and are not in this repository.
