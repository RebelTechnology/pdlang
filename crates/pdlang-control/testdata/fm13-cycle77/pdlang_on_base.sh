#!/bin/bash
# cycle 77 (w1-fm13): the BASE binary $PDLANG_REAL_BASE (master) with the internal switch ON (Rule I only), for
# compare_bin.sh `onon`. Never used by a gate.
PDLANG_ASSUME_PARAM_RANGE=1 exec "$PDLANG_REAL_BASE" "$@"
