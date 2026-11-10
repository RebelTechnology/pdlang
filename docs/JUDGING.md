# Judging a pdlang change

How to verify a change to pdlang before it is accepted: which checks to run on
the merged tree, when, and what each must show. Every number in a ruling comes
from a check you ran yourself on that tree (C6); an engineer's report or a "should
work" is not evidence.

All commands run from the root of the tree under review, with `KIROCREW_SCRATCH`
set to your own scratch directory. Give each gate run a timeout of 1800 s. The
gates print one summary per leg and the path of the full log: read a log only
where the summary points, never whole.

## 1. The full gate

    bash ci/gate.sh full

It must exit 0. It covers fmt, clippy and the unit tests, the corpus sweep
(native, wasm and ARM against hvcc), the forms, control, MIDI and parameter
vectors, the OWL patch library gate, the user guide and examples, and the check
that `docs/OBJECTS.md` matches `docs/STATUS.md`.

## 2. The hvcc reference store, checked cold (D105)

Decide this BEFORE the first gate run of the review. The check is due when the
change touched any of:

- the hvcc pin;
- the build container or the toolchain (`ci/Dockerfile`, `docs/TOOLCHAIN.md`);
- harness or shim code that generates, builds or runs hvcc;

or when it last ran 5 or more cycles ago (your rulings record when it ran).

When it is due, the one full gate run of the review is the verify run, with every
hvcc reference rebuilt and compared byte for byte with the store:

    PDLANG_REFCACHE=verify bash ci/gate.sh full

The variable carries through any wrapper that runs the full gate. Do not run a
plain full gate before or after it: the verify run checks everything the plain
one does. A mismatch fails the gate.

## 3. The hvcc stability sweep

When the same triggers as in section 2 apply, also run:

    PDLANG_REFCACHE=off bash ci/gate.sh sweep --n 4 --emcc-n 2

Every row's hvcc intra-cluster score must be `inf` or at least 90 dB. A lower
score means the reference itself is unstable: record it as a blocker, and do not
accept on single-build numbers.

## 4. The OWL patch library report

    bash ci/gate.sh plib --evidence "$KIROCREW_SCRATCH/plib-evidence"

Report-only (the gated part already ran in the full gate). Its counts feed the
library row of the Rollup in `docs/STATUS.md`. Keep the evidence directory with
the evidence your ruling cites.

## 5. Your own probes

Write probes for the shapes the change's own rows miss (other arguments, other
geometries, the edge cases a reader would try). Put them in the tree under review,
in `harness/evidence/judge-probes-cycle<N>/`, because the build container mounts
only the tree it runs from, and run them there:

    ci/probe.sh harness/evidence/judge-probes-cycle<N>/rows.txt
    ci/probe.sh harness/evidence/judge-probes-cycle<N>/my_probe.pd

Do not commit them to the branch under review: a commit after the gate ran means
the tree you would accept is not the tree the gate passed. Copy the probes and
their results into the evidence your ruling cites.

## 6. The object scoreboard

Reproduce every row of `docs/STATUS.md` that the change moved (its own evidence
and your probes), following the maintenance protocol at the end of that file. A
row whose status you could not reproduce is a finding, not an accepted status.

## 7. Score the change

- Each goal G1..G6 and each constraint C1..C6: the movement, or the violation,
  with the number that shows it.
- Parity claims are SNR-cluster results against the oracles of the same target,
  never bitwise comparisons (C1).
- The ruling cites the gate logs, probe results and evidence by path.
