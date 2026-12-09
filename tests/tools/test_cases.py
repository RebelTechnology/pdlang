"""Self-test of tests/tools/cases.py's `--rows-with-check CHECK [--match PATTERNS] FILE...` on a fabricated row file:
each row with the check is listed once per check line, with its arguments and its file:line, a row group's check
reaches every target of the group, a derived row (an hvcc-golden row's `-wasm32` copy) is listed too, `--match`
narrows the list, and a check no row has exits 1 with a note. Run: python3 tests/tools/test_cases.py (exit 0 iff
every case passes)."""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CASES = os.path.join(HERE, "cases.py")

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


def run(*argv):
    p = subprocess.run([sys.executable, CASES, *argv], capture_output=True, text=True)
    return p.returncode, p.stdout, p.stderr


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
        finally:
            os.chdir(env_cwd)
    print(f"tests/tools/test_cases.py: {bad} failure(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
