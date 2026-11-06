#!/usr/bin/env python3
"""Summarise a ci/run.sh (or probe) log in a few dozen lines.

    python3 ci/logsum.py <log or log.gz> [--max N]

Prints, in order: each tier / leg verdict line (`...: PASS`, `... tier: PASS`,
`SWEEP PASS`, `test result:`), every failing cargo test name, the `failures:`
details (panic location and message), compiler / clippy `error` blocks (first
lines), sweep rows whose verdict is not ok/pass, and the `CI FAIL:` line. The raw
log is never echoed, so a gate run costs a screen of context, not thousands of
lines. Exit 0 always (the gate's own exit code is what counts).
"""
import gzip
import re
import sys

VERDICT = re.compile(r"(: (PASS|FAIL)\b|tier: (PASS|FAIL)|SWEEP (PASS|FAIL)|^test result: |"
                     r"RESULT\s*: (PASS|FAIL)|^EXIT=|"
                     r"^pdcheck compat=|^refused only in |^pdcheck (leg )?wall time: )")  # pdcheck's tallies (cycle 106)
# a pdcheck crash line (cycle 106): `<patch> crash <compat> <emit>: <first panic line>`, or a missing patch
PDCHECK = re.compile(r"^\S+ (crash (pdlib|hvcc) (drv|mul|ctx): |MISSING \()")
TEST_FAIL = re.compile(r"^test \S+ \.\.\. FAILED")
# a sweep / vector row that failed; negative-control rows ("EXPECTED-FAIL ok") passed
ROW = re.compile(r"^([A-Za-z0-9_@./-]+)\s+(fail|FAIL|ERR|error|mismatch|MISMATCH|crash)\b(?!.*EXPECTED-FAIL ok)")


def lines_of(path):
    opener = gzip.open if path.endswith(".gz") else open
    with opener(path, "rt", errors="replace") as f:
        return f.read().splitlines()


def summarise(lines, cap=60):
    out, i = [], 0
    while i < len(lines):
        ln = lines[i]
        if PDCHECK.match(ln):
            out.append(ln[:400])  # the patch path is long; keep the panic message after it
        elif VERDICT.search(ln) or TEST_FAIL.match(ln) or ROW.match(ln):
            out.append(ln[:200])
        elif ln.startswith("CI FAIL:"):
            out.append(ln[:300])
        elif ln.startswith("---- ") and ln.endswith(" ----"):  # a failed test's captured output
            block = [ln[:200]] + [x[:200] for x in lines[i + 1:i + 8] if x.strip()][:5]
            out.extend(block)
        elif re.match(r"^error(\[E\d+\])?: ", ln) or re.match(r"^warning: .*(denied|-D warnings)", ln):
            out.extend(x[:200] for x in lines[i:i + 6])  # message + the source location lines
            i += 5
        i += 1
    seen, uniq = set(), []
    for x in out:  # a verdict repeated per sub-leg is shown once
        if x not in seen:
            seen.add(x)
            uniq.append(x)
    if len(uniq) > cap:
        uniq = uniq[:cap // 2] + [f"... {len(uniq) - cap} lines cut (grep the log) ..."] + uniq[-cap // 2:]
    return uniq or ["(no verdict lines found: the run probably stopped early; tail the log)"]


def main(argv):
    if not argv:
        sys.exit(__doc__)
    cap = int(argv[argv.index("--max") + 1]) if "--max" in argv else 60
    lines = lines_of(argv[0])
    print("\n".join(summarise(lines, cap)))
    print(f"({len(lines)} log lines in {argv[0]})")


if __name__ == "__main__":
    main(sys.argv[1:])
