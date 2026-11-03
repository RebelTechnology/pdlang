# DevX suite v0: deterministic baseline

Run `baseline`; pdlang tip `bbb9316069c36b89fdcd2266b8ea48c9093a52b1`; pdlang version 0.0.1; hvcc 0.17.3; clang version 23.1.4 (https://github.com/llvm/llvm-project 7a941dfb2877a0b8cf30323fefa85ad019e0b0f5); image `pdlang-ci:c30`.

Judged dimensions are **pending (E1)**: the separate DevX judge scores them. Nothing below is a judged score. Pd vanilla is **N/A (not installed; Phase 4b libpd)**. clang is a convention reference run on an analogous C task, not a patch compiler.

## Deterministic results per scenario and tool

| Scenario | pdlang | hvcc | clang (reference) | Pd vanilla |
|---|---|---|---|---|
| A01-first-contact | 7 pass / 3 fail | 9 pass / 1 fail | 9 pass / 0 fail / 1 n/a | N/A |
| A02-three-targets | 7 pass / 2 fail | 8 pass / 1 fail | 8 pass / 0 fail / 1 n/a | N/A |
| A07-options | 6 pass / 6 fail | 5 pass / 6 fail / 1 n/a | 6 pass / 0 fail / 6 n/a | N/A |
| A08-makefile | 7 pass / 6 fail / 1 n/a | 7 pass / 4 fail / 3 n/a | 12 pass / 0 fail / 2 n/a | N/A |
| C01-truncated-record | 5 pass / 6 fail | 3 pass / 8 fail | 11 pass / 0 fail | N/A |
| C02-unknown-object | 4 pass / 9 fail | 6 pass / 7 fail | 11 pass / 0 fail / 2 n/a | N/A |
| C03-unsupported-object | 5 pass / 7 fail | 5 pass / 7 fail | 10 pass / 1 fail / 3 n/a | N/A |
| C04-bad-argument | 5 pass / 7 fail | 0 pass / 1 fail / 11 n/a | 9 pass / 1 fail / 2 n/a | N/A |
| C05-bad-connection | 7 pass / 6 fail | 6 pass / 7 fail | 12 pass / 0 fail / 2 n/a | N/A |
| C06-signal-control-mismatch | 4 pass / 8 fail | 4 pass / 8 fail | 10 pass / 0 fail / 2 n/a | N/A |
| D01-non-finite-output | 4 pass / 4 fail | 4 pass / 3 fail / 1 n/a | 6 pass / 0 fail / 3 n/a | N/A |
| D05-host-misuse | 2 pass / 9 fail | 1 pass / 5 fail / 5 n/a | 3 pass / 0 fail / 8 n/a | N/A |

Cell = deterministic checks passed / failed (/ not applicable). A failed check is a finding, not a test failure.

### A01-first-contact

Persona P2. First contact: from --help to a linkable artifact for the hello-world patch

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| help_exits_zero | fail | pass | pass |
| help_on_stdout | fail | pass | pass |
| build_exits_zero | pass | pass | pass |
| artifact_produced | pass | pass | pass |
| artifact_is_native_object | pass | pass | pass |
| artifact_links_and_runs | pass | pass | n/a |
| commands_to_first_artifact_le_2 | pass | fail | pass |
| time_to_first_artifact_le_10s | pass | pass | pass |
| build_is_quiet_le_2000_stdout_bytes | fail | pass | pass |
| no_unexpected_files | pass | pass | pass |

pdlang: 2 commands, first artifact after command 2 (0.03s); hvcc: 3 commands, first artifact after command 3 (1.34s); clang: 2 commands, first artifact after command 2 (0.03s)

Judged dimensions: discoverability = pending (E1), effort = pending (E1), verbosity = pending (E1)

### A02-three-targets

Persona P2. One patch to a native object and header, then to wasm32 and to Cortex-M4F

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| native_step_exits_zero | pass | pass | pass |
| wasm_step_exits_zero | pass | pass | pass |
| arm_step_exits_zero | pass | pass | pass |
| native_object_format | pass | pass | pass |
| wasm_object_format | pass | pass | pass |
| arm_object_format | pass | pass | pass |
| header_for_host_api | fail | pass | n/a |
| one_command_per_target | pass | fail | pass |
| native_step_is_quiet_le_2000_stdout_bytes | fail | pass | pass |

pdlang: 3 commands, first artifact after command 1 (0.02s); hvcc: 4 commands, first artifact after command 2 (1.31s); clang: 3 commands, first artifact after command 1 (0.01s)

Judged dimensions: discoverability = pending (E1), effort = pending (E1), verbosity = pending (E1)

### A07-options

Persona P2. Choosing options: optimisation level, debug info, sample rate, block size

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| help_lists_opt_level | fail | fail | pass |
| help_lists_debug_info | fail | fail | pass |
| help_lists_sample_rate | pass | fail | n/a |
| help_lists_block_size | fail | fail | n/a |
| opt_level_accepted | pass | pass | pass |
| debug_info_accepted | pass | pass | pass |
| sample_rate_flag_accepted | pass | fail | n/a |
| block_size_flag_accepted | pass | fail | n/a |
| clang_style_driver_accepted | fail | n/a | n/a |
| version_flag_accepted | pass | pass | pass |
| unknown_option_is_an_error | fail | pass | n/a |
| no_file_named_after_a_flag | fail | pass | pass |

pdlang: 8 commands, first artifact after command 2 (0.02s); hvcc: 7 commands, first artifact after command 3 (1.69s); clang: 4 commands, first artifact after command 2 (0.03s)

Judged dimensions: discoverability = pending (E1), scriptability = pending (E1), verbosity = pending (E1)

### A08-makefile

Persona P2. Build from a Makefile: scriptable CLI, exit codes, dependency files, machine-readable errors

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| build_ok | pass | pass | pass |
| build_is_quiet_le_2000_stdout_bytes | fail | pass | pass |
| second_make_does_nothing | pass | pass | pass |
| edit_triggers_rebuild | pass | pass | pass |
| rebuild_after_edit_gives_same_object | info | info | info |
| twelve_builds_give_one_object | pass | fail | pass |
| twelve_builds_give_one_source | pass | fail | n/a |
| error_stops_make | pass | pass | pass |
| error_exit_code_is_1 | fail | pass | pass |
| help_lists_depfile_option | fail | fail | pass |
| depfile_option_accepted | pass | n/a | pass |
| depfile_written | fail | n/a | pass |
| machine_readable_errors_on_stderr | fail | n/a | pass |
| machine_readable_errors_in_results_file | n/a | fail | n/a |
| no_unexpected_files | fail | pass | pass |

pdlang: 8 commands, first artifact after command 2 (0.03s); hvcc: 7 commands, first artifact after command 2 (1.34s); clang: 8 commands, first artifact after command 2 (0.03s)

Judged dimensions: scriptability = pending (E1), discoverability = pending (E1), verbosity = pending (E1)

### C01-truncated-record

Persona P1. Compile a patch whose last record is cut off (file corruption)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_damaged_file | pass | fail | pass |
| error_exit_code_is_1 | fail | fail | pass |
| names_the_file | fail | fail | pass |
| gives_file_line_location | fail | fail | pass |
| names_the_correct_location | pass | fail | pass |
| states_the_real_cause | fail | fail | pass |
| suggests_a_fix | fail | fail | pass |
| one_headline_per_error | pass | pass | pass |
| no_internal_stage_names | fail | pass | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | pass | fail | pass |

pdlang: 1 commands, no artifact; hvcc: 1 commands, first artifact after command 1 (0.28s); clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C02-unknown-object

Persona P1. A typo in an object name (oscc~ for osc~)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_patch | pass | pass | pass |
| error_exit_code_is_1 | fail | pass | pass |
| names_the_file | fail | fail | pass |
| gives_file_line_location | fail | fail | pass |
| names_the_object | pass | pass | pass |
| gives_the_objects_own_index | fail | fail | n/a |
| gives_canvas_coordinates | fail | fail | n/a |
| states_object_is_unknown | fail | pass | pass |
| suggests_the_right_name | fail | fail | pass |
| one_headline_per_error | pass | fail | pass |
| no_internal_stage_names | fail | fail | pass |
| diagnostic_lines_le_200_chars | fail | pass | pass |
| no_artifact_left_after_error | pass | pass | pass |

pdlang: 1 commands, no artifact; hvcc: 1 commands, no artifact; clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C03-unsupported-object

Persona P1. A valid Pure Data object the compiler does not support yet (expr~)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_patch | pass | pass | pass |
| error_exit_code_is_1 | fail | pass | pass |
| names_the_file | fail | fail | pass |
| gives_file_line_location | fail | fail | pass |
| names_the_object | pass | fail | pass |
| gives_canvas_coordinates | fail | fail | n/a |
| says_unsupported | fail | fail | pass |
| does_not_call_it_unknown_or_invalid | pass | pass | pass |
| one_headline_per_error | pass | pass | fail |
| no_internal_stage_names | fail | fail | pass |
| diagnostic_lines_le_200_chars | fail | fail | pass |
| no_artifact_left_after_error | pass | pass | pass |
| fft_rejected | info | info | n/a |
| fft_says_unsupported | info | info | n/a |

pdlang: 2 commands, no artifact; hvcc: 2 commands, no artifact; clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C04-bad-argument

Persona P1. A non-numeric creation argument (lop~ abc)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| refused_or_warned_not_silent | pass | fail | pass |
| refused_exit_code_is_1 | fail | n/a | pass |
| names_the_file | fail | n/a | pass |
| gives_file_line_location | fail | n/a | pass |
| names_the_object | pass | n/a | pass |
| names_the_bad_argument | fail | n/a | pass |
| gives_the_objects_own_index | pass | n/a | n/a |
| gives_canvas_coordinates | fail | n/a | n/a |
| suggests_a_valid_argument | fail | n/a | fail |
| one_headline_per_error | pass | n/a | pass |
| no_internal_stage_names | fail | n/a | pass |
| diagnostic_lines_le_200_chars | pass | n/a | pass |

pdlang: 1 commands, no artifact; hvcc: 1 commands, first artifact after command 1 (0.30s); clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C05-bad-connection

Persona P1. A connection to an inlet (and an outlet) that does not exist

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_patch | pass | pass | pass |
| error_exit_code_is_1 | fail | pass | pass |
| names_the_file | fail | pass | pass |
| gives_file_line_location | fail | fail | pass |
| names_the_connection_record_line | fail | fail | pass |
| names_the_object | pass | fail | pass |
| names_the_missing_inlet | pass | fail | pass |
| gives_the_valid_range | pass | fail | pass |
| gives_canvas_coordinates | fail | fail | n/a |
| one_headline_per_error | pass | pass | pass |
| no_internal_stage_names | fail | fail | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | pass | pass | pass |
| outlet_variant_rejected | info | info | n/a |

pdlang: 2 commands, no artifact; hvcc: 2 commands, no artifact; clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C06-signal-control-mismatch

Persona P1. A signal outlet into a control inlet (invalid), and a message into a signal inlet (valid)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_invalid_patch | fail | fail | pass |
| error_exit_code_is_1 | fail | fail | pass |
| names_the_file | fail | fail | pass |
| gives_file_line_location | fail | fail | pass |
| names_the_destination_object | fail | fail | pass |
| states_signal_into_control_cause | fail | fail | pass |
| gives_canvas_coordinates | fail | fail | n/a |
| one_headline_per_error | pass | pass | pass |
| no_internal_stage_names | pass | pass | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | fail | fail | pass |
| accepts_the_valid_message_into_signal_inlet | pass | pass | n/a |

pdlang: 2 commands, first artifact after command 1 (0.02s); hvcc: 2 commands, first artifact after command 1 (0.28s); clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### D01-non-finite-output

Persona P1. A NaN / inf reaches the output: which object produced it?

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| build_succeeds | pass | pass | pass |
| problem_observable_at_run_time | pass | pass | pass |
| names_the_responsible_object_or_source_line | fail | fail | pass |
| gives_a_source_location | fail | fail | pass |
| run_prints_a_diagnostic_not_only_a_status | pass | pass | pass |
| nan_check_is_documented_in_help | fail | fail | pass |
| debug_flag_accepted | pass | pass | n/a |
| debug_flag_does_not_leave_a_file_named_after_it | fail | n/a | n/a |
| division_by_zero_signal_stays_finite | info | info | n/a |

pdlang: 6 commands, first artifact after command 1 (0.02s); hvcc: 8 commands, first artifact after command 2 (1.11s); clang: 5 commands, first artifact after command 1 (0.04s)

Judged dimensions: runtime_traceability = pending (E1), discoverability = pending (E1), verbosity = pending (E1)

### D05-host-misuse

Persona P2. The host calls the generated code wrongly: what does the C developer get?

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| correct_use_runs_cleanly | pass | pass | n/a |
| no_init_exits_nonzero | fail | n/a | n/a |
| no_init_prints_a_clear_error | fail | n/a | n/a |
| small_ctx_exits_nonzero | pass | n/a | n/a |
| small_ctx_does_not_crash | fail | n/a | n/a |
| small_ctx_prints_a_clear_error | fail | n/a | n/a |
| short_out_does_not_crash | fail | fail | pass |
| short_out_prints_a_clear_error | fail | fail | pass |
| short_out_names_the_source_line | fail | fail | pass |
| zero_block_exits_nonzero | fail | fail | n/a |
| zero_block_prints_a_clear_error | fail | fail | n/a |

pdlang: 6 commands, first artifact after command 1 (0.02s); hvcc: 5 commands, first artifact after command 2 (1.09s); clang: 4 commands, first artifact after command 1 (0.05s)

Judged dimensions: runtime_traceability = pending (E1), cause_fix = pending (E1), verbosity = pending (E1)

## Observed today (facts only, no scores)

Each line is a fact read from a transcript in `devx/reports/baseline-transcripts/<scenario>/<tool>/transcript.txt`. None of it is a
judgement; the judged half is pending (E1). Commands are the ones the simulated user typed (see each scenario's `docs_allowed`).

**A01 first contact**
- pdlang reaches a linkable native object in 2 commands: `pdlang --help`, then `pdlang render-emit-ctx a01_hello.pd a01_hello.o`.
  The object links into the suite's C host and renders (peak 0.999743). hvcc needs 3 commands (`hvcc --help`,
  `hvcc a01_hello.pd -o out -n a01`, then `cc -c` and `c++ -c` on `out/c`): 28 generated files under `out/`, 11 objects, no Makefile.
  clang needs 2 commands.
- `pdlang --help` prints the usage on stderr and exits 2. `hvcc --help` and `clang --help` print on stdout and exit 0.
- The pdlang build command prints the parse dump and the whole LLVM IR on stdout: 3168 bytes for this two-object patch.
  The hvcc and clang builds print nothing on stdout.
- Time to the first artifact, one measurement: pdlang 0.02 s, clang 0.03 s, hvcc 1.3 s.

**A02 three targets**
- pdlang picks the target by command name (`render-emit-ctx`, `render-emit-ctx-wasm`, `render-emit-ctx-arm`); the three objects are
  an x86-64 ELF, a wasm module and an ARM ELF. pdlang writes no header; hvcc writes `out/c/Heavy_a02.h`.
- hvcc needs 4 commands: one `hvcc` run, then a compiler line per target (cc / c++, emcc / em++, arm-none-eabi-gcc / g++).
  The ARM compile exits 0 and prints 5489 characters of warnings on stderr.

**A07 options**
- `pdlang --help` lists `--max-sample-rate` and `--noise-seed`. It lists no optimisation, debug-info or block-size option.
  `hvcc --help` lists none of them either.
- pdlang exits 0 for `-O2`, `-g`, `--sample-rate 48000`, `--block-size 64`: the word after the output name is taken as the path of the
  optional `.ll` file, so a file named `-O2`, `-g`, `--sample-rate`, `--block-size` is written. `-MD` (A08) does the same.
- `pdlang -c a07_saw.pd -o a07_c.o` exits 2: `pdlang: error: unknown command '-c'`.
- hvcc exits 2 for `--sample-rate 48000` and for `--block-size 64`: `hvcc: error: unrecognized arguments: ...`.

**A08 Makefile**
- With a one-rule Makefile, pdlang and hvcc both: build, report `is up to date` on the second `make`, and rebuild after `touch` of the
  patch. clang does too.
- Twelve builds of the same patch: pdlang gives 1 distinct object and 1 distinct LLVM IR text; clang gives 1 distinct object; hvcc gives
  12 distinct generated `Heavy_a08.cpp` (the identifiers are random, for example `sPhasor_OfrOv1NY` in one build and
  `sPhasor_qsMjWCM0` in another, and a statement is sometimes reordered) and 2 distinct objects (the same 2 / 12 in 3 repeats).
  A single rebuild-and-`cmp` of `Heavy_a08.o` matched in 6 of 8 reruns for hvcc and in every run for pdlang and clang (recorded as
  `info` in the report).
- Each pdlang `make` prints 3276 bytes of LLVM IR on stdout.
- Exit status for an error in the patch: pdlang 15 (its other codes are 13 for an unreadable file and 14 for a parse error),
  hvcc 1, clang 1. `make` stops with status 2 on all three.
- `--help` of pdlang and hvcc mentions no dependency-file option. clang `-MD -MF a08_dep.d` writes `a08_dep.d`; pdlang takes `-MD` as
  the `.ll` path and writes no dependency file.
- hvcc `--results_path res.json` on the broken patch ends in a Python `TypeError: Object of type NotificationEnum is not JSON
  serializable` and leaves a 114-byte `res.json` that is not valid JSON. pdlang has no machine-readable diagnostics.
  `clang -fdiagnostics-format=sarif` prints JSON.

**C01 truncated record** (`c01_trunc.pd` ends in `#X connect 0 0 1`)
- pdlang, exit 14: ``PARSE FAILED: pd parse error (record 5): `#X connect` needs 4 integer fields``. No file name. Record 5 counts
  the `#N canvas` line; the cut-off line is line 4 of the file.
- hvcc exits 0 without a message and writes the C sources (8 `.c` files).

**C02 unknown object** (`oscc~ 440`, the first object, at x=30 y=30)
- pdlang, exit 15, one line of 412 characters:
  ``GRAPH LOWERING FAILED: node 1 inlet 0 is driven by `oscc~`, expected osc~/phasor~/sig~/...`` followed by the list of supported
  objects, which is printed twice. `node 1` is the `dac~`; `oscc~` is node 0. The words unknown, typo and did-you-mean do not appear.
- hvcc, exit 1: three errors for the one typo. The first is ``Error pd2hv:  in "" @ (x:0, y:0): Don't know how to parse object "oscc~"``;
  it gives (x:0, y:0) and no file name.
- clang on the C analogue: ``c02_ref.c:2:10: error: use of undeclared identifier 'ccount'; did you mean 'count'?``, the source line, a
  caret, a fix-it line and a note at the declaration.

**C03 unsupported object** (`expr~ \$v1*2`, valid in vanilla Pd)
- pdlang, exit 15: the same ``node 2 inlet 0 is driven by `expr~`, expected osc~/...`` form as the typo in C02. The word unsupported
  does not appear. `fft~` gives the same form.
- hvcc, exit 1: a Python traceback from its expression parser on the escaped form `\$v1*2`. `fft~`: ``Don't know how to parse object "fft~"``.

**C04 bad argument** (`lop~ abc`, the second object)
- pdlang, exit 15: ``GRAPH LOWERING FAILED: lop~ (node 1) cutoff arg is not a number``. No file name, no argument text.
- hvcc exits 0 without a message and writes the C sources.

**C05 bad connection** (`#X connect 0 0 1 5`, `dac~` has two inlets)
- pdlang, exit 15: ``GRAPH LOWERING FAILED: dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5``.
- `#X connect 0 3 1 0` (`osc~` has one outlet): pdlang exits 0 and writes an object. hvcc exits 1 for both patches
  (``connects to out-of-range let: list index out of range`` for the inlet).

**C06 signal and control**
- A signal outlet connected to the control inlet of `[print c06]`: pdlang and hvcc both exit 0, write their artifacts, and print no
  diagnostic.
- A message box connected to the right inlet of `[*~]`: pdlang and hvcc both exit 0.

**D01 non-finite output** (`osc~ 440` times 100 into `exp~`)
- pdlang and hvcc both give 625 non-finite output frames out of 4096, the first at frame 0 (`host: ... nonfinite=625
  first_nonfinite=0`). No tool output, build or run, names `exp~` or the patch. Neither `--help` contains nan, finite, probe,
  sanitizer or assert. pdlang accepts `-g` (exit 0) and writes the IR to a file named `-g`; hvcc accepts `-v`.
- The proposal's original patch (`osc~ 440` divided by `phasor~ 100` with `/~`, the divisor exactly 0 at each cycle start) stays
  finite in both tools (peak 479.066).
- clang with `-fsanitize=integer-divide-by-zero` on the C analogue prints ``d01_ref.c:2:12: runtime error: division by zero``.

**D05 host misuse** (the suite's host; the buffers are placed against a guard page)
- pdlang: `pdlang_process` before `pdlang_init` exits 0 with the same peak as correct use (0.999743). A state buffer 16 bytes
  smaller than `pdlang_ctx_size()` ends with SIGSEGV (exit 139) and no message; so does an output buffer of n instead of 2n floats.
  A block of 0 frames exits 0 and renders nothing.
- hvcc: an output buffer smaller than the channel count times n ends with SIGSEGV (139) and no message; a block of 0 frames exits 0.
  `no-init` and `small-ctx` do not exist (the library allocates the context).
- clang with AddressSanitizer on the C analogue: ``ERROR: AddressSanitizer: heap-buffer-overflow`` with the source line, exit 1.

**About this run**
- The suite ran twice on the same tip: every pass / fail / n/a result was identical in the two runs (568 check results). The only
  difference was one `info` line, the single rebuild-and-`cmp` for hvcc in A08 (fail in one run, pass in the other).
- Pd vanilla is not run (N/A: not installed in the image; Phase 4b libpd). Where this list says nothing about a vanilla behaviour,
  it is unknown.

