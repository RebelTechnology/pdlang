#!/usr/bin/env python3
"""Summarise a ci/run.sh (or probe) log in a few dozen lines.

    python3 ci/logsum.py <log or log.gz> [--max N] [--drop-empty-results]
    python3 ci/logsum.py --self-test        (ci/run.sh quick runs it)

`--drop-empty-results` (ci/test.sh's option; the gates keep every crate's result) drops each
`test result: ... 0 passed ...` line when another `test result:` line of the log passed at least one
test, so a filtered `cargo test` shows the one crate that ran; a log whose every result is `0 passed`
keeps its first, so a run of no test stays visible.

Prints, in order: each tier / leg verdict line (`...: PASS`, `... tier: PASS`,
`SWEEP PASS`, `test result:`), every line holding `wall time` (each leg's time), a report-only pdref run's band counts, the gated
pdref leg's per-mode counts and FELL / MISSING rows, the driven OWL library leg's (plibpd) tallies,
its `plibpd moved (<mode>): N row(s) changed` total and FELL / TRACE / NEWERR / MISSING / ROSE / LEFT_INF rows, the test suite's
(`tests` leg) `validate:` / `check:` totals, validate errors and FAIL / MISSING rows, the midi gate leg's `# midi rows=`
total and its rows that are not PASS, the irlint tier's `irlint: modules=` total and its `LINT:` / `VERIFY:` module
lines (not the report lines below them), the stacks tier's `stacks: patches=` and per-mode `stacks (<mode>): built=`
totals (not its table), the sanitize tier's `sanitize: rows=` total and its `FINDING:` / `DIFFER:` rows, the
unitcov tier's `unitcov crate <name>:` rows, `unitcov: tests=` total, `unitcov: FAILED` tests, its counts against the
suite's lines (`unitcov: unit-only=`, `files only`) and `unitcov: neither` files, every
failing cargo test name, the `failures:`
details (panic location and message), compiler / clippy `error` blocks (first
lines), sweep rows whose verdict is not ok/pass, and the `CI FAIL:` line. The raw
log is never echoed, so a gate run costs a screen of context, not thousands of
lines; a log with no verdict line shows only its last 15 non-empty lines.
Past `--max` lines (default 60) the middle is cut, except each gated leg's per-mode
total line (`pdref-baseline mode=...`, `plibpd (<mode>): N rows`, `plibpd` / `fmpd`
`moved (<mode>): N row(s) changed` and `gate (<mode>): N failure(s)`, the `# midi rows=`, `irlint: modules=`,
`stacks`, `sanitize: rows=`, `unitcov: tests=` and `unitcov: unit-only=` totals) and each wall-time
line, kept in log order.
Exit 0 always (the gate's own exit code is what counts).
"""
import gzip
import re
import sys

VERDICT = re.compile(r"(: (PASS|FAIL)\b|tier: (PASS|FAIL)|SWEEP (PASS|FAIL)|^test result: |"
                     r"RESULT\s*: (PASS|FAIL)|^EXIT=|"
                     # an externals leg's dry run (PDLANG_EXT_NO_PIN=1): its pin-skip line and its end line
                     r"-ext: DRY|"
                     r"^pdcheck compat=|^refused only in |"  # pdcheck's tallies
                     # a finished report-only pdref run: its band counts and end line
                     r"^pdref summary: |^  banded by worst-channel |^  not banded: |"
                     r"pdref tier: done|"
                     # the gated pdref leg of `full`: per mode held / fell / still-low, its rows
                     r"^pdref-baseline mode=|"
                     # the driven OWL library leg (tests/tools/plibpd.py): tallies, failure count
                     r"^plibpd \(\S+\): \d+ rows|^plibpd gate \(\S+\): \d+ failure|"
                     # its count of rows moved vs the baseline (the per-row `moved` lines are not kept)
                     r"^plibpd moved \(\S+\): \d+ row\(s\) changed vs |"
                     # the FascinationMachine vs libpd leg (tests/tools/fmpd.py): moved total, failure count
                     r"^fmpd moved \(\S+\): \d+ row\(s\) changed vs |"
                     r"^fmpd gate \(\S+\): \d+ failure|"
                     # the compliance test suite's leg (make -C tests validate check): its totals
                     r"^validate: \d+ rows, |^check: \d+ passed, |"
                     # the midi gate leg (tests/tools/midi_vectors.py): its row total
                     r"^# midi rows=\d+ |"
                     # the irlint tier (tests/tools/irlint.sh): its module total
                     r"^irlint: modules=\d+ |"
                     # the report-only stacks tier (stack_report.py): its totals and end line
                     r"^stacks: patches=\d+ |^stacks \(\S+\): built=|stacks tier: done|"
                     # the report-only sanitize tier (tests/tools/sanitize.sh): its total and end line
                     r"^sanitize: rows=\d+ |sanitize tier: done|"
                     # the report-only unitcov tier (coverage.py unit / covsets): its per-crate rows, total, the
                     # set counts against the suite's lines, the files with most unrun lines and its end line
                     r"^unitcov crate \S+: |^unitcov: (tests=\d+ |FAILED |\S+-only=\d+ |files only |neither +\d+ )|"
                     r"unitcov tier: done)")
# a gated leg's per-mode total line (pdref held / fell counts, plibpd / fmpd moved and failure totals, the
# test suite's validate and check totals): kept outside the cap, since a Definition of Done cites them and a
# `full` run's summary is longer than it
TOTAL = re.compile(r"^pdref-baseline mode=|^(plibpd|fmpd) moved \(\S+\): \d+ row\(s\) changed vs |"
                   r"^plibpd \(\S+\): \d+ rows|^(plibpd|fmpd) gate \(\S+\): \d+ failure|"
                   r"^validate: \d+ rows, |^check: \d+ passed, |^# midi rows=\d+ |^irlint: modules=\d+ |"
                   r"^stacks: patches=\d+ |^stacks \(\S+\): built=|^sanitize: rows=\d+ |"
                   r"^unitcov: (tests=\d+ |\S+-only=\d+ )")
# any leg's wall-time line (`tests wall time: 578 s`, `plibpd gate wall time (libpd): 24 s`, `# wall time 253 s
# of work`): kept, and kept outside the cap like a total line, so the summary holds every leg's time
WALL = re.compile(r"wall time")


def uncut(line):
    """A summary line the `--max` cap never cuts: a per-mode total or a wall-time line."""
    return bool(TOTAL.match(line) or WALL.search(line))
# a row of the test suite that failed (tests/tools/report.py: `FAIL <row> <check> ...`, `MISSING <row> <check>`,
# `ERROR ...`), or a validate error
SUITE_ROW = re.compile(r"^(FAIL|MISSING) \S+-(libpd|pdlang|hvcc) \S+|^validate: (?!\d+ rows, )|^ERROR \S")
# a pdcheck crash line: `<patch> crash <compat> <emit>: <first panic line>`, or a missing patch
PDCHECK = re.compile(r"^\S+ (crash (libpd|pdlang|hvcc) (drv|mul|ctx): |MISSING \()")
# a row a gated pdref / plibpd / fmpd leg failed on (tests/tools/pdref_baseline.py, plibpd.py, fmpd.py)
PDREF_ROW = re.compile(r"^(FELL|MISSING) +\S+: |^plibpd gate \(\S+\): (FELL|MISSING|TRACE|NEWERR|ROSE|LEFT_INF) |"
                       r"^fmpd gate \(\S+\): (FELL|BELOW90|BELOW80|ERROR|MISSING|NEW) ")
TEST_FAIL = re.compile(r"^test \S+ \.\.\. FAILED")
# a module the irlint tier failed (tests/tools/irlint.sh: `LINT: <patch> <mode> <target> (<module>):`, `VERIFY: ...`)
IRLINT_ROW = re.compile(r"^(LINT|VERIFY): \S+ (libpd|pdlang|hvcc) (host|wasm32|thumbv7em)\b")
# a row the sanitize tier reported (tests/tools/sanitize.sh: `FINDING: <row> <kind> <frame>`, `DIFFER: <row> <why>`)
SANITIZE_ROW = re.compile(r"^(FINDING|DIFFER): \S+ ")
# a sweep / vector row that failed; negative-control rows ("EXPECTED-FAIL ok") passed
ROW = re.compile(r"^([A-Za-z0-9_@./-]+)\s+(fail|FAIL|ERR|error|mismatch|MISMATCH|crash)\b(?!.*EXPECTED-FAIL ok)")
# a tests/tools/midi_vectors.py row (`<row> <exp> <8 columns> <result> <wall_s> <detail>`, an optional ninth column
# hvT=N) whose result is not PASS / EXPECTED-FAIL ok; ORACLE-BLOCKED is kept too, since the midi gate fails on it
MIDI_ROW = re.compile(r"^\S+ +(pass|fail) +(\S+ +){8,9}(FAIL|ERROR|ORACLE-BLOCKED|UNEXPECTED PASS|EVENTS-MISMATCH|"
                      r"HVCC-OK) +\d")


def lines_of(path):
    opener = gzip.open if path.endswith(".gz") else open
    with opener(path, "rt", errors="replace") as f:
        return f.read().splitlines()


EMPTY_RESULT = re.compile(r"^test result: \S+\. 0 passed;")
ANY_RESULT = re.compile(r"^test result: \S+\. (\d+) passed;")


def drop_empty_results(uniq):
    """Drop the `test result: ... 0 passed ...` lines when another result line passed a test; a log whose
    every result is `0 passed` keeps its first, so a run of no test stays visible."""
    counts = [int(m.group(1)) for m in map(ANY_RESULT.match, uniq) if m]
    keep_first = not any(counts)  # every result empty: one stays
    kept = []
    for x in uniq:
        if EMPTY_RESULT.match(x):
            if not keep_first:
                continue
            keep_first = False
        kept.append(x)
    return kept


def summarise(lines, cap=60, drop_empty=False):
    out, i = [], 0
    while i < len(lines):
        ln = lines[i]
        if PDCHECK.match(ln) or PDREF_ROW.match(ln):
            out.append(ln[:400])  # the patch path is long; keep the panic message after it
        elif (VERDICT.search(ln) or WALL.search(ln) or TEST_FAIL.match(ln) or ROW.match(ln)
              or SUITE_ROW.match(ln) or MIDI_ROW.match(ln) or IRLINT_ROW.match(ln) or SANITIZE_ROW.match(ln)):
            out.append(ln[:200])
        elif ln.startswith("CI FAIL:") or ln.startswith("RESULT "):  # any tier's `RESULT ...` line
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
    if drop_empty:
        uniq = drop_empty_results(uniq)
    rest = [k for k, x in enumerate(uniq) if not uncut(x)]
    if len(rest) > cap:  # cut the middle of the other lines; every total and wall-time line stays, in log order
        cut = set(rest[cap // 2:len(rest) - cap // 2])
        kept, marked = [], False
        for k, x in enumerate(uniq):
            if k not in cut:
                kept.append(x)
            elif not marked:
                kept.append(f"... {len(cut)} lines cut (grep the log) ...")
                marked = True
        uniq = kept
    if not uniq:  # show why the run stopped (e.g. docker's last words), cut like every other line
        tail = [x[:200] for x in lines if x.strip()][-TAIL:]
        return ["(no verdict lines found: the run probably stopped early; tail the log)",
                f"--- the log's last {len(tail)} non-empty line(s) ---"] + tail
    return uniq


TAIL = 15  # non-empty lines shown from a log with no verdict line


def self_test():
    """`python3 ci/logsum.py --self-test` (run by ci/run.sh quick). Exit 1 on a failed check."""
    report_only = ["=== pdref: tests/tools/pdref.py (vanilla Pd vs hvcc vs pdlang, report-only) ===",
                   "verbatim_test-osc                             2              inf  ...",
                   "pdref summary: 250 renders (row x geometry, the sweep's set; report-only, no verdict)",
                   "  banded by worst-channel snr(pd,pdlang): inf: 127  >=90: 67  60-90: 2  <60: 54",
                   "  not banded: error: 0  pd-create-err: 0  noise~: 0  pd-unstable: 0",
                   "  intra-pd: 250 rows rendered N>=2 times", "pdref wall time: 15.6 s",
                   "pdref: 250 renders (report-only, no verdict)", "pdref tier wall time: 40 s",
                   "", "=== pdref tier: done (report-only) ==="]
    gated = ["=== pdref gate (libpd): tests/tools/pdref.py --pdlang-arg=-fcompat=libpd vs pdref-pd.json ===",
             "FELL   m1_osc@48000: >=90 (inf dB) -> 60-90 (70.00 dB)",
             "MISSING m2_gone: <60 (10.00 dB) in the baseline, no row in the current report",
             "IMPROVED m3: <60 (1.00 dB) -> inf (inf dB)",
             "pdref-baseline mode=libpd: held=193 improved=1 fell=1 listed=0 still-low=54 new=0 missing=1"
             " baseline=pdref-pd.json",
             "RESULT: FAIL (1 row(s) ...)", "pdref gate wall time (libpd): 41 s",
             "x.pd crash pdlang mul: exit 101: boom"]
    plibpd = ["Jet_Engine                            67.08 audible  0/0 same           ch=67.08/70.00",
              "plibpd moved (pdlang): Jet_Engine: audible 95.00 dB -> audible 67.08 dB",
              "plibpd moved (pdlang): 1 row(s) changed vs tests/baselines/plibpd-pdlang.json",
              "plibpd (pdlang): 45 rows: 32 audible (21 >= 90 dB), 8 silent on both sides, 5 refused, 0 error; ...",
              "plibpd gate (pdlang): MOVED Kick: 97.20 -> 96.00 dB",
              "plibpd gate (pdlang): IMPROVED Flanjoe: was 51.55 dB, now 142.48 dB",
              "plibpd gate (pdlang): FELL Jet_Engine: was 95.00 dB, now 67.08 dB (bar 90 dB)",
              "plibpd gate (pdlang): TRACE addi: the print / host-send trace was line-exact, now differs",
              "plibpd gate (pdlang): NEWERR Roto: was audible, now error: PDLANG: boom",
              "plibpd gate (pdlang): ROSE Chorus: was 147.03, now inf dB: retake the baseline (--write-baseline) "
              "with this change",
              "plibpd gate (pdlang): LEFT_INF Delay: was inf, now 150.00 dB: the row is no longer exact",
              "plibpd gate (pdlang): 5 failure(s), 1 improvement(s) vs tests/baselines/plibpd-pdlang.json",
              "plibpd gate wall time (pdlang): 90 s"]
    # a `full`-sized log: 100 leg verdicts with every gated leg's totals in the middle
    totals = ["pdref-baseline mode=libpd: held=193 improved=0 fell=0 listed=0 still-low=54 new=0 missing=0",
              "pdref-baseline mode=pdlang: held=190 improved=0 fell=0 listed=0 still-low=57 new=0 missing=0",
              "plibpd moved (libpd): 0 row(s) changed vs tests/baselines/plibpd-libpd.json",
              "plibpd (libpd): 45 rows: 32 audible", "plibpd gate (libpd): 0 failure(s), 0 improvement(s)",
              "plibpd moved (pdlang): 2 row(s) changed vs tests/baselines/plibpd-pdlang.json",
              "plibpd (pdlang): 45 rows: 32 audible", "plibpd gate (pdlang): 0 failure(s), 0 improvement(s)",
              "fmpd moved (libpd): 1 row(s) changed vs tests/baselines/fmpd-libpd.json",
              "fmpd gate (libpd): 0 failure(s), 0 improvement(s)"]
    long_log = ([f"leg a{n:02d}: PASS" for n in range(50)] + totals[:5] + [f"leg b{n:02d}: PASS" for n in range(10)]
                + totals[5:] + [f"leg c{n:02d}: PASS" for n in range(40)])
    long_out = summarise(long_log)
    # a `full` run's wall-time lines (two pdcheck lines repeat, once per pd mode) and a tier's (cyclone-ext), among
    # filler past the cap
    walls = ["example wall time: 3 s", "inexact gate wall time: 325 s", "sweep (quick) wall time: 47 s",
             "pdcheck wall time: 6 s", "pdcheck leg wall time: 6 s", "pdref wall time: 17.5 s",
             "pdref gate wall time (libpd): 18 s", "plibpd gate wall time (libpd): 24 s",
             "fmpd gate wall time (libpd): 5 s", "pdcheck wall time: 6 s", "pdcheck leg wall time: 6 s",
             "pdref wall time: 17.3 s", "pdref gate wall time (pdlang): 18 s", "plibpd gate wall time (pdlang): 23 s",
             "fmpd gate wall time (pdlang): 5 s", "tests wall time: 578 s", "extlib wall time: 7 s",
             "cyclone-ext wall time: 9 s", "fm gate wall time: 157 s", "# wall time 253 s of work",
             "plib gate wall time: 110 s"]
    wall_log = [x for n, w in enumerate(walls)
                for x in (f"leg w{n:02d}a: PASS", "noise", w, f"leg w{n:02d}b: PASS", f"leg w{n:02d}c: PASS")]
    wall_out = summarise(wall_log)
    walls_once = list(dict.fromkeys(walls))  # a repeated line is shown once, as every other line is
    # a filtered `cargo test`: one crate runs the match, the other test targets report `0 passed`
    empty_results = [f"test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; {n} filtered out; "
                     "finished in 0.00s" for n in range(10, 16)]
    passing = "test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.31s"
    checks = [
        ("a log longer than the cap keeps every per-leg total line, in log order, and cuts the rest's middle",
         long_out if [x for x in long_out if x in totals] == totals else ["(totals out of order)"],
         totals + ["leg a00: PASS", "leg a29: PASS", "... 40 lines cut (grep the log) ...", "leg c10: PASS",
                   "leg c39: PASS"],
         ["leg a30: PASS", "leg b05: PASS", "leg c09: PASS", "(totals out of order)"]),
        ("a log longer than the cap keeps every wall-time line, in log order, and cuts the rest's middle",
         wall_out if [x for x in wall_out if WALL.search(x)] == walls_once else ["(wall times missing or out of order)"],
         walls_once + ["leg w00a: PASS", "leg w09c: PASS", "... 3 lines cut (grep the log) ...", "leg w11a: PASS",
                       "leg w20c: PASS"],
         ["leg w10a: PASS", "leg w10b: PASS", "leg w10c: PASS", "noise", "(wall times missing or out of order)"]),
        ("a finished report-only pdref run is summarised, not a false alarm",
         summarise(report_only),
         ["pdref summary: 250 renders", "  banded by worst-channel snr(pd,pdlang): inf: 127",
          "  not banded: error: 0", "pdref tier wall time: 40 s", "=== pdref tier: done (report-only) ==="],
         ["no verdict lines found", "verbatim_test-osc"]),
        ("the gated pdref leg: its counts, failing rows and time, per mode",
         summarise(gated),
         ["FELL   m1_osc@48000:", "MISSING m2_gone:",
          "pdref-baseline mode=libpd: held=193 improved=1 fell=1 listed=0 still-low=54 new=0 missing=1"
          " baseline=pdref-pd.json",
          "RESULT: FAIL", "pdref gate wall time (libpd): 41 s", "x.pd crash pdlang mul: exit 101: boom"],
         ["IMPROVED m3"]),
        ("the driven OWL library leg (plibpd): tallies, moved-row total, failing rows, count and time; "
         "improvements and per-row moved lines not",
         summarise(plibpd),
         ["plibpd (pdlang): 45 rows:", "plibpd gate (pdlang): FELL Jet_Engine:", "plibpd gate (pdlang): TRACE addi:",
          "plibpd moved (pdlang): 1 row(s) changed vs tests/baselines/plibpd-pdlang.json",
          "plibpd gate (pdlang): NEWERR Roto:", "plibpd gate (pdlang): ROSE Chorus:",
          "plibpd gate (pdlang): LEFT_INF Delay:", "plibpd gate (pdlang): 5 failure(s)", "plibpd gate wall time (pdlang): 90 s"],
         ["IMPROVED Flanjoe", "MOVED Kick", "plibpd moved (pdlang): Jet_Engine:"]),
        ("every `RESULT ` line passes through, whatever follows; `RESULTS` and indented ones do not",
         summarise(["=== a new tier ===", "RESULT variants: 2 specs, 0 changed", "RESULT      : SKIP (no hvcc)",
                    "RESULT newtier (pdlang): 3 rows held", "RESULTS.md written", "  RESULT inner: x", "noise"]),
         ["RESULT variants: 2 specs, 0 changed", "RESULT      : SKIP (no hvcc)",
          "RESULT newtier (pdlang): 3 rows held"],
         ["RESULTS.md written", "RESULT inner", "noise", "no verdict lines found"]),
        ("an empty or cut-off log still says so", summarise(["=== cargo build ===", "Compiling x"]),
         ["(no verdict lines found", "=== cargo build ===", "Compiling x"], []),
        ("a log with no verdict line shows its last 15 non-empty lines, each cut to 200",
         summarise([f"line {n:02d}" for n in range(1, 31)] + ["", "   ",
                   "docker: Error response from daemon: " + "x" * 300]),
         ["(no verdict lines found", "the log's last 15 non-empty line(s)", "line 17", "line 30",
          "docker: Error response from daemon: " + "x" * 164],
         ["line 16", "x" * 165]),
        ("the test suite's leg: its totals, failing and missing rows, validate errors and time; make's noise not",
         summarise(["=== tests: make -C tests validate check (-j 8) ===",
                    "gcc -O2 -Wall -c tests/host.c -o host.o",
                    "validate: tests/cases/x.mk:3: not a row or a check line: 'oops'",
                    "validate: 55 rows, 94 checks, 5 deviations, 1 errors",
                    "FAIL p142c_x64-pdlang trace : line 3: pdlang 50.000 'y64: 4608' / pd 1.333 'expr: x'",
                    "MISSING osc-sweep-hvcc snr (the check did not run: see the make output above)",
                    "check: 92 passed, 1 failed, 1 missing", "tests wall time: 3 s",
                    "make[1]: *** [rules.mk:32: check] Error 1"]),
         ["validate: tests/cases/x.mk:3: not a row", "validate: 55 rows, 94 checks, 5 deviations, 1 errors",
          "FAIL p142c_x64-pdlang trace : line 3:", "MISSING osc-sweep-hvcc snr",
          "check: 92 passed, 1 failed, 1 missing", "tests wall time: 3 s"],
         ["gcc -O2", "make[1]"]),
        ("the midi gate leg: its total, its bad and oracle-blocked rows and time; its passing rows and header not",
         summarise(["=== midi gate: tests/tools/midi_vectors.py --midi-out --gate ===",
                    "midi_vectors: 26 row(s); pdlang=/s/pdlang; events=/e.txt; cc=gcc; emcc=True; verbatim=False",
                    "row                                exp  hvN=G  hvE=G  natG   natH   wasmG  wasmE  wasmH  arm    "
                    "result            wall_s  detail",
                    "test_notein                        pass MATCH  MATCH  MATCH  MATCH  MATCH  MATCH  MATCH  OK     "
                    "PASS                 5.2  lines G=58 hvN=58",
                    "test_ctlin                         pass MATCH  MATCH  DIFF   DIFF   MATCH  MATCH  MATCH  OK     "
                    "FAIL                 5.2  lines G=41 hvN=41 [natG] line 3",
                    "test_pgmin                         pass DIFF   MATCH  MATCH  DIFF   MATCH  MATCH  DIFF   OK     "
                    "ORACLE-BLOCKED       4.3  lines G=10 hvN=9 [hvN=G] line 9",
                    "test_touchin                       pass -      -      -      -      -      -      -      -      "
                    "ERROR                0.1  test_touchin.golden.txt missing",
                    "# midi rows=26 pass=23 expected_fail_ok=0 oracle_blocked=1 hvcc_ok=0 bad=3 wall=30.6s",
                    "midi gate wall time: 33 s",
                    "CI FAIL: midi gate: a MIDI vector row is not PASS, or a runner error (midi_vectors.py rc=1; rows above)"]),
         ["test_ctlin ", "test_pgmin ", "test_touchin ",
          "# midi rows=26 pass=23 expected_fail_ok=0 oracle_blocked=1 hvcc_ok=0 bad=3 wall=30.6s",
          "midi gate wall time: 33 s", "CI FAIL: midi gate"],
         ["test_notein", "midi_vectors: 26 row(s)", "result            wall_s"]),
        ("a passing midi gate leg: its total, time and verdict",
         summarise(["test_notein                        pass MATCH  MATCH  MATCH  MATCH  MATCH  MATCH  MATCH  OK     "
                    "PASS                 5.2  lines G=58 hvN=58",
                    "# midi rows=26 pass=26 expected_fail_ok=0 oracle_blocked=0 hvcc_ok=0 bad=0 wall=30.6s",
                    "midi gate wall time: 33 s", "midi gate: PASS (hvcc's test_midi.py + test_midi_out.py vectors)"]),
         ["# midi rows=26 pass=26", "midi gate wall time: 33 s", "midi gate: PASS"], ["test_notein"]),
        ("a failing irlint tier: its failing modules, kept total past the cap, time and CI FAIL; not the reports",
         summarise(["=== irlint: tests/tools/irlint.sh (opt -passes=verify,lint on every suite module, --jobs 4) ==="]
                   + [f"LINT: tests/patches/f/p{k}.pd hvcc wasm32 (/s/mod/p{k}.hvcc.wasm32.ll):" for k in range(70)]
                   + ["    Undefined behavior: Memory reference address is misaligned",
                      "VERIFY: tests/patches/f/q.pd libpd host (/s/mod/q.libpd.host.ll):",
                      "    Instruction does not dominate all uses!",
                      "irlint: modules=9 clean=5 lint=70 verify=1 refused=1 known=0 wall=3s",
                      "irlint wall time: 5 s",
                      "CI FAIL: irlint: a module fails the verifier or has a lint report (irlint.sh rc=1)"]),
         ["LINT: tests/patches/f/p0.pd hvcc wasm32", "VERIFY: tests/patches/f/q.pd libpd host",
          "irlint: modules=9 clean=5 lint=70 verify=1", "irlint wall time: 5 s", "CI FAIL: irlint", "lines cut"],
         ["Undefined behavior", "dominate"]),
        ("a stacks tier: its totals past the cap, time and end line; not the table rows",
         summarise(["=== stacks: stack_report.py (thumbv7em frames and call chains) ==="]
                   + [f"| P{k} | hvcc | 24 | 264 | pdlang_process > pdlang_q_p0 | 64 | 104 | 17 | 4594 | 4594 |"
                      for k in range(70)]
                   + ["stacks: patches=61 modes=3 rows=183 built=183 refused=0 wall=17s",
                      "stacks (hvcc): built=61 refused=0 max-process-frame=1328 (P1) deepest-process-chain=1608",
                      "stacks wall time: 40 s", "=== stacks tier: done (report-only; table in /s/stacks.md) ==="]),
         ["stacks: patches=61 modes=3 rows=183", "stacks (hvcc): built=61", "stacks wall time: 40 s",
          "stacks tier: done"], ["| P0 |"]),
        ("a failing sanitize tier: its findings and differing rows, kept total past the cap, time and CI FAIL",
         summarise(["=== sanitize: tests/tools/sanitize.sh (ASan + UBSan) ===",
                    "sanitize: (b) 379 suite rows, plain and with -fsanitize=address (--jobs 8)"]
                   + [f"FINDING: p{k}-libpd heap-buffer-overflow pdlang_process (/s/p{k}-libpd.exe+0x10)" for k in range(70)]
                   + ["DIFFER: q-pdlang the audio differs: a b differ: char 13, line 1",
                      "sanitize: wall time 218 s", "sanitize: rows=391 clean=320 findings=70 differ=1",
                      "sanitize wall time: 229 s",
                      "CI FAIL: sanitize: a sanitizer report or a differing render (sanitize.sh rc=1)"]),
         ["FINDING: p0-libpd heap-buffer-overflow", "DIFFER: q-pdlang", "sanitize: rows=391 clean=320 findings=70",
          "sanitize wall time: 229 s", "CI FAIL: sanitize", "lines cut"], ["plain and with"]),
        ("a unitcov tier: per-crate rows, its totals past the cap, the neither files, time and end line",
         summarise(["=== unitcov: cargo test --workspace --no-fail-fast, -C instrument-coverage ===",
                    "unitcov: cargo test rc=0, 209 s, 23 profiles (/s/pdlang_unitcov/test.log)",
                    "unitcov crate front:   lines=  11438/12870 (88.87%) functions=    1230/1344 (91.52%)"]
                   + [f"test m::t{k} ... FAILED" for k in range(70)]
                   + ["unitcov: tests=4566 failed=0 lines=126649/135782 (93.27%) functions=12362/13046 (94.76%)",
                      "unitcov: unit-only=82023 suite-only=8 neither=8021 both=37231 (lines of the 129 files both name)",
                      "unitcov: files only unit names=4 (410 lines, 325 covered) only suite names=0 (0 lines, 0 covered)",
                      "unitcov: neither    882 crates/pdlang-front/src/pdtree.rs",
                      "unitcov wall time: 227 s", "=== unitcov tier: done (report-only; /s/unit.lcov) ==="]),
         ["unitcov crate front:", "unitcov: tests=4566 failed=0 lines=126649/135782",
          "unitcov: unit-only=82023 suite-only=8 neither=8021", "unitcov wall time: 227 s", "unitcov tier: done",
          "lines cut"], ["cargo test rc=0"]),
        ("a failing unitcov tier: the failing test and CI FAIL",
         summarise(["unitcov: FAILED lower::tests::osc_phase",
                    "unitcov: tests=4565 failed=1 lines=126640/135782 (93.27%)",
                    "CI FAIL: unitcov: a unit test failed or did not run (cargo test rc=101)"]),
         ["unitcov: FAILED lower::tests::osc_phase", "unitcov: tests=4565 failed=1", "CI FAIL: unitcov"], []),
        ("--drop-empty-results: six results of which one passes give that one line",
         summarise(empty_results[:2] + [passing] + empty_results[2:5], drop_empty=True),
         [passing], ["0 passed"]),
        ("--drop-empty-results: a log whose every result is `0 passed` keeps one",
         summarise(empty_results, drop_empty=True), [empty_results[0]], [empty_results[1]]),
        ("without --drop-empty-results every result line stays",
         summarise(empty_results[:2] + [passing] + empty_results[2:5]),
         [passing] + empty_results[:5], []),
    ]
    bad = 0
    for name, out, want, unwanted in checks:
        text = "\n".join(out)
        miss = [w for w in want if w not in text] + [u for u in unwanted if u in text]
        print(("ok   " if not miss else "FAIL ") + name + (f": {miss}" if miss else ""))
        bad += bool(miss)
    print(f"logsum self-test: {len(checks) - bad}/{len(checks)} passed")
    return 1 if bad else 0


def main(argv):
    if not argv:
        sys.exit(__doc__)
    if argv[0] == "--self-test":
        sys.exit(self_test())
    cap = int(argv[argv.index("--max") + 1]) if "--max" in argv else 60
    lines = lines_of(argv[0])
    print("\n".join(summarise(lines, cap, "--drop-empty-results" in argv)))
    print(f"({len(lines)} log lines in {argv[0]})")


if __name__ == "__main__":
    main(sys.argv[1:])
