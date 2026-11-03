# DevX suite v0: deterministic results (run `c97`)

Run `c97`; pdlang tip `4a4f9e03afa67d96efb2f97db872d6ea3f6d9347`; pdlang version 0.0.1; hvcc 0.17.3; clang version 23.1.4 (https://github.com/llvm/llvm-project 7a941dfb2877a0b8cf30323fefa85ad019e0b0f5); image `pdlang-ci:c30`.

Judged dimensions are **pending (E1)**: the separate DevX judge scores them. Nothing below is a judged score. Pd vanilla is **N/A (not installed; Phase 4b libpd)**. clang is a convention reference run on an analogous C task, not a patch compiler.

## Deterministic results per scenario and tool

| Scenario | pdlang | hvcc | clang (reference) | Pd vanilla |
|---|---|---|---|---|
| A01-first-contact | 10 pass / 0 fail | 9 pass / 1 fail | 9 pass / 0 fail / 1 n/a | N/A |
| A02-three-targets | 9 pass / 0 fail | 8 pass / 1 fail | 8 pass / 0 fail / 1 n/a | N/A |
| A07-options | 9 pass / 3 fail | 5 pass / 6 fail / 1 n/a | 6 pass / 0 fail / 6 n/a | N/A |
| A08-makefile | 13 pass / 0 fail / 1 n/a | 7 pass / 4 fail / 3 n/a | 12 pass / 0 fail / 2 n/a | N/A |
| C01-truncated-record | 11 pass / 0 fail | 3 pass / 8 fail | 11 pass / 0 fail | N/A |
| C02-unknown-object | 13 pass / 0 fail | 6 pass / 7 fail | 11 pass / 0 fail / 2 n/a | N/A |
| C03-unsupported-object | 12 pass / 0 fail | 5 pass / 7 fail | 10 pass / 1 fail / 3 n/a | N/A |
| C04-bad-argument | 12 pass / 0 fail | 0 pass / 1 fail / 11 n/a | 9 pass / 1 fail / 2 n/a | N/A |
| C05-bad-connection | 13 pass / 0 fail | 6 pass / 7 fail | 12 pass / 0 fail / 2 n/a | N/A |
| C06-signal-control-mismatch | 12 pass / 0 fail | 4 pass / 8 fail | 10 pass / 0 fail / 2 n/a | N/A |
| D01-non-finite-output | 5 pass / 3 fail | 4 pass / 3 fail / 1 n/a | 6 pass / 0 fail / 3 n/a | N/A |
| D05-host-misuse | 2 pass / 9 fail | 1 pass / 5 fail / 5 n/a | 3 pass / 0 fail / 8 n/a | N/A |

Cell = deterministic checks passed / failed (/ not applicable). A failed check is a finding, not a test failure.

### A01-first-contact

Persona P2. First contact: from --help to a linkable artifact for the hello-world patch

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| help_exits_zero | pass | pass | pass |
| help_on_stdout | pass | pass | pass |
| build_exits_zero | pass | pass | pass |
| artifact_produced | pass | pass | pass |
| artifact_is_native_object | pass | pass | pass |
| artifact_links_and_runs | pass | pass | n/a |
| commands_to_first_artifact_le_2 | pass | fail | pass |
| time_to_first_artifact_le_10s | pass | pass | pass |
| build_is_quiet_le_2000_stdout_bytes | pass | pass | pass |
| no_unexpected_files | pass | pass | pass |

pdlang: 2 commands, first artifact after command 2 (0.02s); hvcc: 3 commands, first artifact after command 3 (1.30s); clang: 2 commands, first artifact after command 2 (0.03s)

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
| header_for_host_api | pass | pass | n/a |
| one_command_per_target | pass | fail | pass |
| native_step_is_quiet_le_2000_stdout_bytes | pass | pass | pass |

pdlang: 3 commands, first artifact after command 1 (0.01s); hvcc: 4 commands, first artifact after command 2 (1.26s); clang: 3 commands, first artifact after command 1 (0.02s)

Judged dimensions: discoverability = pending (E1), effort = pending (E1), verbosity = pending (E1)

### A07-options

Persona P2. Choosing options: optimisation level, debug info, sample rate, block size

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| help_lists_opt_level | pass | fail | pass |
| help_lists_debug_info | pass | fail | pass |
| help_lists_sample_rate | pass | fail | n/a |
| help_lists_block_size | fail | fail | n/a |
| opt_level_accepted | pass | pass | pass |
| debug_info_accepted | pass | pass | pass |
| sample_rate_flag_accepted | fail | fail | n/a |
| block_size_flag_accepted | fail | fail | n/a |
| clang_style_driver_accepted | pass | n/a | n/a |
| version_flag_accepted | pass | pass | pass |
| unknown_option_is_an_error | pass | pass | n/a |
| no_file_named_after_a_flag | pass | pass | pass |

pdlang: 8 commands, first artifact after command 2 (0.02s); hvcc: 7 commands, first artifact after command 3 (1.62s); clang: 4 commands, first artifact after command 2 (0.03s)

Judged dimensions: discoverability = pending (E1), scriptability = pending (E1), verbosity = pending (E1)

### A08-makefile

Persona P2. Build from a Makefile: scriptable CLI, exit codes, dependency files, machine-readable errors

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| build_ok | pass | pass | pass |
| build_is_quiet_le_2000_stdout_bytes | pass | pass | pass |
| second_make_does_nothing | pass | pass | pass |
| edit_triggers_rebuild | pass | pass | pass |
| rebuild_after_edit_gives_same_object | info | info | info |
| twelve_builds_give_one_object | pass | fail | pass |
| twelve_builds_give_one_source | pass | fail | n/a |
| error_stops_make | pass | pass | pass |
| error_exit_code_is_1 | pass | pass | pass |
| help_lists_depfile_option | pass | fail | pass |
| depfile_option_accepted | pass | n/a | pass |
| depfile_written | pass | n/a | pass |
| machine_readable_errors_on_stderr | pass | n/a | pass |
| machine_readable_errors_in_results_file | n/a | fail | n/a |
| no_unexpected_files | pass | pass | pass |

pdlang: 8 commands, first artifact after command 2 (0.03s); hvcc: 7 commands, first artifact after command 2 (1.29s); clang: 8 commands, first artifact after command 2 (0.03s)

Judged dimensions: scriptability = pending (E1), discoverability = pending (E1), verbosity = pending (E1)

### C01-truncated-record

Persona P1. Compile a patch whose last record is cut off (file corruption)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_damaged_file | pass | fail | pass |
| error_exit_code_is_1 | pass | fail | pass |
| names_the_file | pass | fail | pass |
| gives_file_line_location | pass | fail | pass |
| names_the_correct_location | pass | fail | pass |
| states_the_real_cause | pass | fail | pass |
| suggests_a_fix | pass | fail | pass |
| one_headline_per_error | pass | pass | pass |
| no_internal_stage_names | pass | pass | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | pass | fail | pass |

pdlang: 1 commands, no artifact; hvcc: 1 commands, first artifact after command 1 (0.27s); clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C02-unknown-object

Persona P1. A typo in an object name (oscc~ for osc~)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_patch | pass | pass | pass |
| error_exit_code_is_1 | pass | pass | pass |
| names_the_file | pass | fail | pass |
| gives_file_line_location | pass | fail | pass |
| names_the_object | pass | pass | pass |
| gives_the_objects_own_index | pass | fail | n/a |
| gives_canvas_coordinates | pass | fail | n/a |
| states_object_is_unknown | pass | pass | pass |
| suggests_the_right_name | pass | fail | pass |
| one_headline_per_error | pass | fail | pass |
| no_internal_stage_names | pass | fail | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | pass | pass | pass |

pdlang: 1 commands, no artifact; hvcc: 1 commands, no artifact; clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C03-unsupported-object

Persona P1. A valid Pure Data object the compiler does not support yet (expr~)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_patch | pass | pass | pass |
| error_exit_code_is_1 | pass | pass | pass |
| names_the_file | pass | fail | pass |
| gives_file_line_location | pass | fail | pass |
| names_the_object | pass | fail | pass |
| gives_canvas_coordinates | pass | fail | n/a |
| says_unsupported | pass | fail | pass |
| does_not_call_it_unknown_or_invalid | pass | pass | pass |
| one_headline_per_error | pass | pass | fail |
| no_internal_stage_names | pass | fail | pass |
| diagnostic_lines_le_200_chars | pass | fail | pass |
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
| refused_exit_code_is_1 | pass | n/a | pass |
| names_the_file | pass | n/a | pass |
| gives_file_line_location | pass | n/a | pass |
| names_the_object | pass | n/a | pass |
| names_the_bad_argument | pass | n/a | pass |
| gives_the_objects_own_index | pass | n/a | n/a |
| gives_canvas_coordinates | pass | n/a | n/a |
| suggests_a_valid_argument | pass | n/a | fail |
| one_headline_per_error | pass | n/a | pass |
| no_internal_stage_names | pass | n/a | pass |
| diagnostic_lines_le_200_chars | pass | n/a | pass |

pdlang: 1 commands, no artifact; hvcc: 1 commands, first artifact after command 1 (0.29s); clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C05-bad-connection

Persona P1. A connection to an inlet (and an outlet) that does not exist

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_patch | pass | pass | pass |
| error_exit_code_is_1 | pass | pass | pass |
| names_the_file | pass | pass | pass |
| gives_file_line_location | pass | fail | pass |
| names_the_connection_record_line | pass | fail | pass |
| names_the_object | pass | fail | pass |
| names_the_missing_inlet | pass | fail | pass |
| gives_the_valid_range | pass | fail | pass |
| gives_canvas_coordinates | pass | fail | n/a |
| one_headline_per_error | pass | pass | pass |
| no_internal_stage_names | pass | fail | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | pass | pass | pass |
| outlet_variant_rejected | info | info | n/a |

pdlang: 2 commands, no artifact; hvcc: 2 commands, no artifact; clang: 1 commands, no artifact

Judged dimensions: localisation = pending (E1), cause_fix = pending (E1), verbosity = pending (E1), patcher_vocabulary = pending (E1)

### C06-signal-control-mismatch

Persona P1. A signal outlet into a control inlet (invalid), and a message into a signal inlet (valid)

| Check | pdlang | hvcc | clang |
|---|---|---|---|
| rejects_the_invalid_patch | pass | fail | pass |
| error_exit_code_is_1 | pass | fail | pass |
| names_the_file | pass | fail | pass |
| gives_file_line_location | pass | fail | pass |
| names_the_destination_object | pass | fail | pass |
| states_signal_into_control_cause | pass | fail | pass |
| gives_canvas_coordinates | pass | fail | n/a |
| one_headline_per_error | pass | pass | pass |
| no_internal_stage_names | pass | pass | pass |
| diagnostic_lines_le_200_chars | pass | pass | pass |
| no_artifact_left_after_error | pass | fail | pass |
| accepts_the_valid_message_into_signal_inlet | pass | pass | n/a |

pdlang: 2 commands, no artifact; hvcc: 2 commands, first artifact after command 1 (0.27s); clang: 1 commands, no artifact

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
| debug_flag_does_not_leave_a_file_named_after_it | pass | n/a | n/a |
| division_by_zero_signal_stays_finite | info | info | n/a |

pdlang: 6 commands, first artifact after command 1 (0.02s); hvcc: 8 commands, first artifact after command 2 (1.08s); clang: 5 commands, first artifact after command 1 (0.04s)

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

pdlang: 6 commands, first artifact after command 1 (0.01s); hvcc: 5 commands, first artifact after command 2 (1.07s); clang: 4 commands, first artifact after command 1 (0.04s)

Judged dimensions: runtime_traceability = pending (E1), cause_fix = pending (E1), verbosity = pending (E1)

## Parity floor against the baseline (PLAN D108)

Baseline run `baseline`, this run `c97`. Results are the deterministic checks only; the judged half is pending (E1).

### D108 (1): the checks hvcc passed and pdlang failed in the baseline

| # | Scenario | Check | Baseline pdlang | hvcc (baseline) | pdlang now | hvcc now |
|---|---|---|---|---|---|---|
| 1 | A01-first-contact | help_exits_zero | fail | pass | pass | pass |
| 2 | A01-first-contact | help_on_stdout | fail | pass | pass | pass |
| 3 | A01-first-contact | build_is_quiet_le_2000_stdout_bytes | fail | pass | pass | pass |
| 4 | A02-three-targets | header_for_host_api | fail | pass | pass | pass |
| 5 | A02-three-targets | native_step_is_quiet_le_2000_stdout_bytes | fail | pass | pass | pass |
| 6 | A07-options | unknown_option_is_an_error | fail | pass | pass | pass |
| 7 | A07-options | no_file_named_after_a_flag | fail | pass | pass | pass |
| 8 | A08-makefile | build_is_quiet_le_2000_stdout_bytes | fail | pass | pass | pass |
| 9 | A08-makefile | error_exit_code_is_1 | fail | pass | pass | pass |
| 10 | A08-makefile | no_unexpected_files | fail | pass | pass | pass |
| 11 | C01-truncated-record | no_internal_stage_names | fail | pass | pass | pass |
| 12 | C02-unknown-object | error_exit_code_is_1 | fail | pass | pass | pass |
| 13 | C02-unknown-object | states_object_is_unknown | fail | pass | pass | pass |
| 14 | C02-unknown-object | diagnostic_lines_le_200_chars | fail | pass | pass | pass |
| 15 | C03-unsupported-object | error_exit_code_is_1 | fail | pass | pass | pass |
| 16 | C05-bad-connection | error_exit_code_is_1 | fail | pass | pass | pass |
| 17 | C05-bad-connection | names_the_file | fail | pass | pass | pass |

17 of 17 now pass; 0 still fail.

In this run pdlang fails 0 check(s) that hvcc passes in the same run.

### Totals per group (pass / fail / n/a)

| Group | pdlang baseline | pdlang now | hvcc baseline | hvcc now |
|---|---|---|---|---|
| A build | 27 / 17 / 1 | 41 / 3 / 1 | 29 / 12 / 4 | 29 / 12 / 4 |
| C diagnostics | 30 / 43 / 0 | 73 / 0 / 0 | 24 / 38 / 11 | 24 / 38 / 11 |
| D runtime | 6 / 13 / 0 | 7 / 12 / 0 | 5 / 8 / 6 | 5 / 8 / 6 |
| all | 63 / 73 / 1 | 121 / 15 / 1 | 58 / 58 / 21 | 58 / 58 / 21 |

### Checks that are worse for pdlang than in the baseline (2); better: 60

| Scenario | Check | Baseline | Now | hvcc now | Reason |
|---|---|---|---|---|---|
| A07-options | sample_rate_flag_accepted | pass | fail | fail | Expected, and a gain: the check needs `--sample-rate 48000` to exit 0, but the same scenario's `unknown_option_is_an_error` (D108 parity floor) needs an option pdlang does not know to exit non-zero, and `--sample-rate` is such an option (the sample rate is the run-time argument of `pdlang_init`; the compile-time option is `--max-sample-rate`). The baseline passed only because `render-emit-ctx` swallowed the extra argument as the path of an optional .ll file and wrote a file named after the flag. The driver now exits 1 with `unknown argument: '--sample-rate'` and the note `did you mean '--max-sample-rate'?`, writes no file, and hvcc fails this check the same way. |
| A07-options | block_size_flag_accepted | pass | fail | fail | Expected, and a gain: the check needs `--block-size 64` to exit 0, but pdlang has no block-size option (the block size is the `n` argument of `pdlang_process`), so it is an unknown option and must be an error; the baseline passed only because `render-emit-ctx` swallowed the argument and wrote a file named after the flag. The driver now exits 1 with `unknown argument: '--block-size'`, writes no file, and hvcc fails this check the same way. |

### D108 (2): the fundamentals

| Fundamental | Result | Checks |
|---|---|---|
| `--help` exits 0 and prints on stdout | pass | all 2 pass |
| every refusal in C01-C06 names the input file (`names_the_file`) | pass | all 6 pass |
| every refusal in C01-C06 gives a line (`gives_file_line_location`) | pass | all 6 pass |
| no file the user did not name (A07, A08) | pass | all 2 pass |
| a truncated file (C01) is refused, not accepted with exit 0 | pass | all 1 pass |
| a signal outlet into `[print]` (C06) is refused, not accepted with exit 0 | pass | all 1 pass |
