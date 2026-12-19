"""Self-test of tests/tools/cases.py's `--rows-with-check CHECK [--match PATTERNS] FILE...` on a fabricated row file:
each row with the check is listed once per check line, with its arguments and its file:line, a row group's check
reaches every target of the group, a derived row (an hvcc-golden row's `-wasm32` copy) is listed too, `--match`
narrows the list, and a check no row has exits 1 with a note; an ORACLE_SHARED or ORACLE_ONLY argument is read as
one (no error) and makes its patch an ARG_PATCHES one; an EXT_LIB_TRACE_EXTRA patch's `-extlib` row checks its trace
with `trace-extra` and the argument's regex, an EXT_LIB_WASM32_TOL patch's `-extlib-wasm32` row its audio with `tol`
and the argument's limits, and HOST_HEAP is an argument; validate.py fails each such derived row without a
deviations.tsv line naming it, passes it with one, holds a line naming a derived row whose check is its row's stale,
and fails an EXT_LIB_WASM32_TOL limit `tol` does not take; an EXT_LIB_REFUSED patch's `-extlib-thumbv7em` row is a
`refused` row with the argument's text, its other derived rows kept, and validate.py fails it without its
deviations.tsv line and fails a value with no text, an unknown target or `native`; an EXT_LIB_WASM32_STACK value
past the default stack passes, one no larger fails. Run: python3 tests/tools/test_cases.py (exit 0 iff every case passes)."""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CASES = os.path.join(HERE, "cases.py")
sys.path.insert(0, HERE)
import cases  # noqa: E402

ROWS = """\
pa-libpd pa-pdlang: golden/libpd/pa.out
\tsnr $@ $^ 120
\ttrace $@ $^

pb-libpd: golden/libpd/pb.out
\texact $@ $^

pc-hvcc: golden/hvcc/pc.out
\tsnr $@ $^ 90
\tsnr $@ $^ 60 --channel 1
"""

# A row file of another repository's classes with a shared source of helpers they call.
EXT_ROWS = """\
EXT_PATH.pe := descriptors
ORACLE_C.pe := a_setup=src/a.c
ORACLE_SHARED.pe := src/shared/a.c src/shared/b.c
ORACLE_ONLY.pf := src/clock0.c
ORACLE_C.pf := b_setup=src/b.c
pe-libpd pe-pdlang: golden/libpd-c/pe.out
\texact $@ $^
pf-libpd: golden/libpd-c/pf.out
\texact $@ $^
"""

# Two C externals library patches of one class: one whose library build posts a dropped message, one given a heap.
LIB_ROWS = """\
EXT_LIB.pg := 1
EXT_LIB_TRACE_EXTRA.pg := ^pdlang: x heap full \\(8 bytes requested\\)
EXT_LIB.ph := 1
HOST_HEAP.ph := 4096
EXT_LIB_WASM32_TOL.ph := ch0:max_abs=1e-6 ch1:max_abs=1e-6
pg-libpd pg-pdlang: golden/libpd-c/pg.out
\texact $@ $^
\ttrace $@ $^
ph-libpd ph-pdlang: golden/libpd-c/ph.out
\texact $@ $^
\ttrace $@ $^
"""


def run(*argv):
    p = subprocess.run([sys.executable, CASES, *argv], capture_output=True, text=True)
    return p.returncode, p.stdout, p.stderr


# validate.py on a suite of one EXT_LIB_TRACE_EXTRA patch: its deviations.tsv text, and the error it fails with
# (None: it passes). The -extlib row's trace-extra is weaker than its row's trace, so it needs a line of its own; the
# -extlib-wasm32 row's trace is its row's check, so a line naming it is stale.
VALIDATE_ROWS = """\
EXT_LIB.pg := 1
EXT_LIB_TRACE_EXTRA.pg := ^pdlang: x heap full
pg-libpd pg-pdlang: golden/libpd/pg.out
\texact $@ $^
\ttrace $@ $^
"""
DEV_LINE = "pg-pdlang-extlib\ttrace-extra\tthe library build's heap drops a message\tREADME.md\n"
VALIDATE_CASES = [
    ("a weakened derived row without a deviations line fails", "",
     "pg-pdlang-extlib trace-extra: below exact, but not in deviations.tsv"),
    ("a weakened derived row with its deviations line passes", DEV_LINE, None),
    ("a line naming a derived row that is not weakened is stale",
     DEV_LINE + "pg-pdlang-extlib-wasm32\ttrace\tnone\tREADME.md\n",
     "pg-pdlang-extlib-wasm32 trace: matches no check in cases/"),
]
# The same suite with the -extlib-wasm32 row's audio judged within limits (EXT_LIB_WASM32_TOL): its `tol` is weaker
# than its row's `exact`, so it needs a line of its own; a limit tol does not take fails the argument.
TOL_DEV_LINE = "pg-pdlang-extlib-wasm32\ttol\twasi-libc rounds cexpf otherwise\tREADME.md\n"
VALIDATE_TOL_CASES = [
    ("a tol wasm32 row without a deviations line fails", "ch0:max_abs=1e-6", DEV_LINE,
     "pg-pdlang-extlib-wasm32 tol: below exact, but not in deviations.tsv"),
    ("a tol wasm32 row with its deviations line passes", "ch0:max_abs=1e-6", DEV_LINE + TOL_DEV_LINE, None),
    ("a limit of no tol measure fails the argument", "ch0:max_ulp=6", DEV_LINE + TOL_DEV_LINE,
     "EXT_LIB_WASM32_TOL.pg := ch0:max_ulp=6: not one or more limits"),
]
# A C externals library patch whose class is refused on thumbv7em (EXT_LIB_REFUSED): its -extlib-thumbv7em row is a
# `refused` row with the text, weaker than its row's checks, so it needs a line of its own; a malformed value fails.
REFUSED_TEXT = "`x~`: its frame is too large, so it is not lowered for thumbv7em"
REFUSED_ROWS = f"EXT_LIB_REFUSED.pg := thumbv7em {REFUSED_TEXT}\n"
REFUSED_DEV_LINE = "pg-pdlang-extlib-thumbv7em\trefused\tx~'s frame is too large for a device's stack\tREADME.md\n"
VALIDATE_REFUSED_CASES = [
    ("a refused thumbv7em row without a deviations line fails", REFUSED_ROWS, DEV_LINE,
     "pg-pdlang-extlib-thumbv7em refused: below exact, but not in deviations.tsv"),
    ("a refused thumbv7em row with its deviations line passes", REFUSED_ROWS, DEV_LINE + REFUSED_DEV_LINE, None),
    ("a refusal with no text fails the argument", "EXT_LIB_REFUSED.pg := thumbv7em\n", DEV_LINE,
     "EXT_LIB_REFUSED.pg := thumbv7em: no refusal text after the target"),
    ("a refusal of an unknown target fails the argument", "EXT_LIB_REFUSED.pg := riscv32 x is refused\n", DEV_LINE,
     "EXT_LIB_REFUSED.pg := riscv32 x is refused: not a target (wasm32, thumbv7em)"),
    ("a refusal of the native target fails the argument", "EXT_LIB_REFUSED.pg := native x is refused\n", DEV_LINE,
     "EXT_LIB_REFUSED.pg := native x is refused: the native build is the patch's -pdlang row's"),
    ("a wasm32 stack argument passes", "EXT_LIB_WASM32_STACK.pg := 262144\n", DEV_LINE, None),
    ("a wasm32 stack no larger than the default fails the argument", "EXT_LIB_WASM32_STACK.pg := 65536\n",
     DEV_LINE, "EXT_LIB_WASM32_STACK.pg := 65536: not a stack in bytes"),
]
PG_PD = "#N canvas 0 0 450 300 12;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 dac~;\n#X connect 0 0 1 0;\n"


def validate(t, dev, rows=VALIDATE_ROWS):
    """Runs validate.py on a suite of `rows` under t/v (its own ROOT_DIR and PATCHES_DIR) with deviations.tsv text
    `dev` -> (exit code, stdout and stderr)."""
    v = os.path.join(t, "v")
    os.makedirs(os.path.join(v, "cases"), exist_ok=True)
    os.makedirs(os.path.join(v, "patches", "lib"), exist_ok=True)
    for path, text in (("cases/lib.mk", rows), ("patches/lib/pg.pd", PG_PD), ("deviations.tsv", dev)):
        with open(os.path.join(v, path), "w") as f:
            f.write(text)
    env = dict(os.environ, ROOT_DIR=v, PATCHES_DIR=os.path.join(v, "patches"))
    p = subprocess.run([sys.executable, os.path.join(HERE, "validate.py"), os.path.join(v, "deviations.tsv"),
                        os.path.join(os.path.dirname(HERE), "checks"), os.path.join(v, "cases", "lib.mk")],
                       capture_output=True, text=True, env=env)
    return p.returncode, p.stdout + p.stderr


def main():
    bad = 0

    def check(name, cond, detail=""):
        nonlocal bad
        print(("ok   " if cond else "FAIL ") + name + ("" if cond else f": {detail}"))
        bad += not cond

    with tempfile.TemporaryDirectory() as t:
        os.makedirs(os.path.join(t, "cases"))
        mk = os.path.join(t, "cases", "fam.mk")
        with open(mk, "w") as f:
            f.write(ROWS)
        env_cwd = os.getcwd()
        os.chdir(t)
        try:
            rc, out, err = run("--rows-with-check", "snr", "cases/fam.mk")
            want = [
                "pa-libpd\t120\tcases/fam.mk:2",
                "pa-pdlang\t120\tcases/fam.mk:2",
                "pc-hvcc\t90\tcases/fam.mk:9",
                "pc-hvcc\t60 --channel 1\tcases/fam.mk:10",
                "pc-hvcc-wasm32\t90\tcases/fam.mk:9",
                "pc-hvcc-wasm32\t60 --channel 1\tcases/fam.mk:10",
            ]
            check("snr: every row of the check, once per check line, derived rows too", rc == 0 and
                  out.splitlines() == want, f"rc={rc} out={out!r} err={err!r}")
            rc, out, err = run("--rows-with-check", "trace", "cases/fam.mk")
            check("trace: both targets of the group, no argument", rc == 0 and
                  out.splitlines() == ["pa-libpd\t\tcases/fam.mk:3", "pa-pdlang\t\tcases/fam.mk:3"],
                  f"rc={rc} out={out!r}")
            rc, out, err = run("--rows-with-check", "snr", "--match", "pc-%", "cases/fam.mk")
            check("--match narrows the list to the matching rows", rc == 0 and
                  [line.split("\t")[0] for line in out.splitlines()] == ["pc-hvcc", "pc-hvcc", "pc-hvcc-wasm32",
                                                                          "pc-hvcc-wasm32"], f"rc={rc} out={out!r}")
            rc, out, err = run("--rows-with-check", "spectral", "cases/fam.mk")
            check("a check no row has: exit 1, a note, no output", rc == 1 and out == "" and
                  "no row has the check 'spectral'" in err, f"rc={rc} out={out!r} err={err!r}")
            rc, out, err = run("--rows-with-check")
            check("no CHECK: exit 1 with the usage", rc == 1 and "usage:" in err, f"rc={rc} err={err!r}")
            ext = os.path.join(t, "cases", "ext.mk")
            with open(ext, "w") as f:
                f.write(EXT_ROWS)
            got, errs = cases.arguments([ext])
            check("ORACLE_SHARED: an argument, its value the shared sources", errs == [] and
                  got["ORACLE_SHARED"].get("pe", ("", ""))[0] == "src/shared/a.c src/shared/b.c",
                  f"errors={errs!r} value={got['ORACLE_SHARED']!r}")
            rc, out, err = run("--derived-mk", "cases/ext.mk")
            arg_line = [line for line in out.splitlines() if line.startswith("ARG_PATCHES :=")]
            check("ORACLE_ONLY: an argument, its value the oracle's own sources", errs == [] and
                  got["ORACLE_ONLY"].get("pf", ("", ""))[0] == "src/clock0.c", f"value={got['ORACLE_ONLY']!r}")
            check("ORACLE_SHARED, ORACLE_ONLY: their patches are ARG_PATCHES ones",
                  rc == 0 and arg_line == ["ARG_PATCHES := pe pf"], f"rc={rc} out={out!r} err={err!r}")
            lib = os.path.join(t, "cases", "lib.mk")
            with open(lib, "w") as f:
                f.write(LIB_ROWS)
            rows, errs = cases.read([lib], derived=True)
            by = {r: c for r, _, c in rows}
            want_nat = [("exact", []), ("trace-extra", [r"^pdlang: x heap full \(8 bytes requested\)"])]
            check("EXT_LIB_TRACE_EXTRA: the -extlib row's trace is trace-extra with the regex, the wasm32 row's trace",
                  errs == [] and [(c, a) for c, a, _ in by.get("pg-pdlang-extlib", [])] == want_nat
                  and [(c, a) for c, a, _ in by.get("pg-pdlang-extlib-wasm32", [])] == [("exact", []), ("trace", [])]
                  and [(c, a) for c, a, _ in by.get("ph-pdlang-extlib", [])] == [("exact", []), ("trace", [])],
                  f"errors={errs!r} rows={by!r}")
            check("EXT_LIB_WASM32_TOL: the -extlib-wasm32 row's audio check is tol with the limits, its trace kept",
                  [(c, a) for c, a, _ in by.get("ph-pdlang-extlib-wasm32", [])]
                  == [("tol", ["ch0:max_abs=1e-6", "ch1:max_abs=1e-6"]), ("trace", [])], f"rows={by!r}")
            got, _ = cases.arguments([lib])
            check("HOST_HEAP: an argument, its value the heap's bytes",
                  got["HOST_HEAP"].get("ph", ("", ""))[0] == "4096", f"value={got['HOST_HEAP']!r}")
            check("weakened_rows: the -extlib row's trace-extra and the -extlib-wasm32 row's tol only",
                  cases.weakened_rows(cases.read([lib])[0], [lib])
                  == {("pg-pdlang-extlib", "trace-extra"), ("ph-pdlang-extlib-wasm32", "tol")},
                  f"got={cases.weakened_rows(cases.read([lib])[0], [lib])!r}")
            ref = os.path.join(t, "cases", "ref.mk")
            with open(ref, "w") as f:
                f.write(REFUSED_ROWS + VALIDATE_ROWS)
            rows, errs = cases.read([ref], derived=True)
            by = {r: (pre, [(c, a) for c, a, _ in checks]) for r, pre, checks in rows}
            check("EXT_LIB_REFUSED: the thumbv7em row is refused with the text, the native and wasm32 rows kept",
                  errs == [] and by.get("pg-pdlang-extlib-thumbv7em")
                  == (["pg-pdlang-extlib-thumbv7em.out"], [("refused", [REFUSED_TEXT])])
                  and by.get("pg-pdlang-extlib-wasm32", (0, 0))[1] == [("exact", []), ("trace", [])]
                  and by.get("pg-pdlang-extlib", (0, 0))[1][0] == ("exact", []), f"errors={errs!r} rows={by!r}")
            check("weakened_rows: the refused row's refused",
                  ("pg-pdlang-extlib-thumbv7em", "refused") in cases.weakened_rows(cases.read([ref])[0], [ref]),
                  f"got={cases.weakened_rows(cases.read([ref])[0], [ref])!r}")
            rc, out, err = run("--derived-mk", "cases/ref.mk")
            check("EXT_LIB_REFUSED: derived.mk quotes the text for make", rc == 0 and
                  "\trefused $@ $^ '`x~`: its frame is too large, so it is not lowered for thumbv7em'" in out,
                  f"rc={rc} out={out!r} err={err!r}")
            for name, dev, want in VALIDATE_CASES:
                rc, out = validate(t, dev)
                check("validate: " + name, (rc == 0) == (want is None) and (want is None or want in out),
                      f"rc={rc} out={out!r}")
            for name, limits, dev, want in VALIDATE_TOL_CASES:
                rc, out = validate(t, dev, f"EXT_LIB_WASM32_TOL.pg := {limits}\n" + VALIDATE_ROWS)
                check("validate: " + name, (rc == 0) == (want is None) and (want is None or want in out),
                      f"rc={rc} out={out!r}")
            for name, arg, dev, want in VALIDATE_REFUSED_CASES:
                rc, out = validate(t, dev, arg + VALIDATE_ROWS)
                check("validate: " + name, (rc == 0) == (want is None) and (want is None or want in out),
                      f"rc={rc} out={out!r}")
        finally:
            os.chdir(env_cwd)
    print(f"tests/tools/test_cases.py: {bad} failure(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
