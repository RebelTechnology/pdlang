#!/bin/bash
# cycle 77 (w1-fm13): run the pdlang binary $PDLANG_REAL_BIN with the internal switch ON (Rule I + Rule T; measurement
# wrapper for harnesses that exec a binary path: compare_bin.sh `on` / `onon`, fm_report.py). Never used by a gate.
PDLANG_ASSUME_PARAM_RANGE=1 exec "$PDLANG_REAL_BIN" "$@"
