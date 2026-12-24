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
past the default stack passes, one no larger fails. A SOURCE patch (a file outside the repository) is linked with its
folder's other files, its links and stamps rewritten only when they change; with its variable unset, or its file not
there, its rows are listed as missing and each of their checks is a FAIL naming the variable; validate.py passes it
either way and fails a value of another form or a copy of the file in the tree. A libpd golden may carry `-sr<N>` and
`-f<N>`: derived.mk gives the patch's renders the same values, and validate.py fails another qualifier, a default or
misordered one, goldens of one patch that disagree, and one of a patch another oracle also renders. A HOST_BLOCKS
patch's hvcc row with an hvcc golden derives a `-hvcc-hb<N>` row per host block, against that golden and without
`fma`; a patch with host events or an `adc~`, or an hvcc row with no hvcc golden, derives none.
Run: python3 tests/tools/test_cases.py (exit 0 iff every case passes)."""
import os
import shutil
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
# A suite of a patch in the tree (pg) and one outside it (ps, the file Outside.pd): (name, the SOURCE value, the files
# added to the tree, the error or None). Each runs with the variable unset and with it set to a folder that holds the
# file: the form is judged alike, so a checkout without the folder validates.
SOURCE_ROWS = """\
pg-libpd pg-pdlang: golden/libpd/pg.out
\texact $@ $^
ps-libpd ps-pdlang: golden/libpd/ps.out
\texact $@ $^
\ttrace $@ $^
"""
SOURCE_VALUE = "PDLANG_FM_SRC/Outside.pd"
SOURCE_FORM = "not <variable>/<file.pd>"
COPY = "a copy in the tree of a patch read outside the repository"
VALIDATE_SOURCE_CASES = [
    ("a SOURCE patch passes", SOURCE_VALUE, {}, None),
    ("a SOURCE patch's .events file has no .pd beside it", SOURCE_VALUE, {"ps.events": "0 float x 1\n"}, None),
    ("an .events file of no patch still fails", SOURCE_VALUE, {"pz.events": "0 float x 1\n"}, "no patch pz.pd beside it"),
    ("a SOURCE of an unknown variable", "HOME/Outside.pd", {}, SOURCE_FORM),
    ("a SOURCE of an absolute path", "/inputs/Outside.pd", {}, SOURCE_FORM),
    ("a SOURCE of an absolute path in the folder's place", "PDLANG_FM_SRC//inputs/Outside.pd", {}, SOURCE_FORM),
    ("a SOURCE that leaves its folder", "PDLANG_FM_SRC/../Outside.pd", {}, SOURCE_FORM),
    ("a SOURCE that leaves its folder from inside", "PDLANG_FM_SRC/a/../../Outside.pd", {}, SOURCE_FORM),
    ("a SOURCE of no .pd file", "PDLANG_FM_SRC/Outside.txt", {}, SOURCE_FORM),
    ("a copy of a SOURCE patch under the patch's name", SOURCE_VALUE, {"ps.pd": PG_PD}, "patches/lib/ps.pd: " + COPY),
    ("a copy of a SOURCE patch under the file's name", SOURCE_VALUE, {"Outside.pd": PG_PD},
     "patches/lib/Outside.pd: " + COPY),
]
# The patch pg with a libpd golden, of another rate or length or beside a patch ph with hvcc rows only: (name, argument
# lines, the golden, further rows, the files added to the tree, the error or None).
PH_ROWS = "ph-hvcc: golden/hvcc/ph.out\n\texact $@ $^\n"
PH_LIMITS = " ch0:max_abs=1e-3 ch1:max_abs=1e-3"
QUAL_CASES = [
    ("a libpd golden at another rate passes", "", "libpd-sr44100", "", {}, None),
    ("a libpd golden of another length passes", "", "libpd-f144000", "", {}, None),
    ("a libpd golden of another rate and length passes", "", "libpd-sr44100-f144000", "", {}, None),
    ("a patch's libpd and hvcc goldens of one rate pass", "", "libpd-sr44100",
     "pg-hvcc: golden/hvcc-sr44100/pg.out\n\texact $@ $^\n", {}, None),
    ("a patch's libpd and hvcc goldens of two rates", "", "libpd-sr44100",
     "pg-hvcc: golden/hvcc/pg.out\n\texact $@ $^\n", {}, "pg: its goldens carry different qualifiers"),
    ("a libpd golden with host sends", "", "libpd-sends", "", {}, "not golden/libpd[-sr<N>][-f<N>]/<patch>.out"),
    ("a libpd golden with a descriptor", "", "libpd-f144000-info", "", {},
     "not golden/libpd[-sr<N>][-f<N>]/<patch>.out"),
    ("a libpd golden's qualifiers out of order", "", "libpd-f144000-sr44100", "", {},
     "not golden/libpd[-sr<N>][-f<N>]/<patch>.out"),
    ("a libpd golden at the default rate", "", "libpd-sr48000", "", {}, "a positive rate other than SR"),
    ("a libpd golden of the default length", "", "libpd-f48128", "", {}, "a positive length other than FRAMES"),
    ("a qualified libpd golden of a HOST_SEND patch", "HOST_SEND.pg := out\n", "libpd-f144000", "", {},
     "a HOST_SEND patch's golden is golden/libpd/pg.out"),
    ("a qualified libpd golden of a patch with a buffered host-block row", "HOST_BLOCKS.pg := 480\n", "libpd-f144000",
     "", {"pg.events": "0 float x 1\n"}, "a host-block row against Pd's buffered render"),
    ("a libpd golden at another rate of an INEXACT patch",
     "INEXACT.pg := fprecision=single ch0:max_abs=1e-3 ch1:max_abs=1e-3\n", "libpd-sr44100", "", {},
     "an INEXACT patch's golden has no -sr<N>"),
    ("an INEXACT patch with hvcc rows only passes under fmath=host", f"INEXACT.ph := fmath=host{PH_LIMITS}\n", "libpd",
     PH_ROWS, {"ph.pd": PG_PD}, None),
    ("a pd-mode spec of an INEXACT patch with hvcc rows only", f"INEXACT.ph := fprecision=single{PH_LIMITS}\n", "libpd",
     PH_ROWS, {"ph.pd": PG_PD}, "INEXACT.ph: fprecision=single: the patch has no libpd or pdlang row"),
    ("a pd-mode spec beside fmath=host of an INEXACT patch with hvcc rows only",
     f"INEXACT.ph := fmath=host{PH_LIMITS} fprecision=single{PH_LIMITS}\n", "libpd", PH_ROWS, {"ph.pd": PG_PD},
     "INEXACT.ph: fprecision=single: the patch has no libpd or pdlang row"),
]


def write_files(folder, files):
    for path, text in files.items():
        os.makedirs(os.path.dirname(os.path.join(folder, path)), exist_ok=True)
        with open(os.path.join(folder, path), "w") as f:
            f.write(text)


def validate(t, dev, rows=VALIDATE_ROWS, files=None, fm_src=None):
    """Runs validate.py on a suite of `rows` under t/v (its own ROOT_DIR and PATCHES_DIR) with deviations.tsv text
    `dev` and `files` ({name: text}) beside its patch pg.pd, PDLANG_FM_SRC set to `fm_src` (None: unset) -> (exit
    code, stdout and stderr)."""
    v = os.path.join(t, "v")
    shutil.rmtree(v, ignore_errors=True)
    write_files(v, {"cases/lib.mk": rows, "patches/lib/pg.pd": PG_PD, "deviations.tsv": dev})
    write_files(os.path.join(v, "patches", "lib"), files or {})
    env = dict(os.environ, ROOT_DIR=v, PATCHES_DIR=os.path.join(v, "patches"))
    env.pop("PDLANG_FM_SRC", None)
    if fm_src:
        env["PDLANG_FM_SRC"] = fm_src
    p = subprocess.run([sys.executable, os.path.join(HERE, "validate.py"), os.path.join(v, "deviations.tsv"),
                        os.path.join(os.path.dirname(HERE), "checks"), os.path.join(v, "cases", "lib.mk")],
                       capture_output=True, text=True, env=env)
    return p.returncode, p.stdout + p.stderr


def source_checks(t, check):
    """The SOURCE patch ps of t/s: cases.py's links, missing rows and results, with its variable set and unset."""
    s = os.path.join(t, "s")
    ext = os.path.join(s, "ext")
    write_files(s, {"lib.mk": f"SOURCE.ps := {SOURCE_VALUE}\n" + SOURCE_ROWS + "\nps2-hvcc: golden/hvcc/ps2.out\n"
                    "\texact $@ $^\nSOURCE.ps2 := PDLANG_FM_SRC/Gone.pd\n",
                    "ext/Outside.pd": PG_PD, "ext/helper.pd": PG_PD})
    mk = os.path.join(s, "lib.mk")
    src, stamps = os.path.join(s, "src"), os.path.join(s, "stamps")
    saved = os.environ.get("PDLANG_FM_SRC")

    def links():
        rc, out, err = run("--link-sources", src, stamps, mk)
        return rc, out.split(), err

    def times():
        return [os.stat(os.path.join(d, f)).st_mtime_ns for d, f in ((src, "ps.links"), (stamps, "ps.args"))]
    try:
        os.environ["PDLANG_FM_SRC"] = ext
        rc, gone, err = links()
        d = os.path.join(src, "ps")
        check("SOURCE: the patch is linked under its name, its folder's files under theirs", rc == 0
              and gone == ["ps2"] and sorted(os.listdir(d)) == ["Outside.pd", "helper.pd", "ps.pd"]
              and os.path.realpath(os.path.join(d, "ps.pd")) == os.path.realpath(os.path.join(ext, "Outside.pd")),
              f"rc={rc} missing={gone} err={err!r}")
        before = times()
        links()
        check("SOURCE: a second run rewrites neither the list of links nor the stamp", times() == before)
        os.unlink(os.path.join(ext, "helper.pd"))
        links()
        check("SOURCE: a file gone from the folder loses its link", sorted(os.listdir(d)) == ["Outside.pd", "ps.pd"])
        rc, out, err = run("--missing-rows", mk)
        check("SOURCE: the rows of a file its folder lacks are missing, the derived ones too", rc == 0
              and set(out.split()) == {"ps2-hvcc", "ps2-hvcc-wasm32", "ps2-hvcc-thumbv7em"}, f"rc={rc} out={out!r}")
        rc, out, err = run("--derived-mk", mk)
        check("SOURCE: derived.mk names the patch's family and its row file is a prerequisite", rc == 0
              and "SOURCE_FAMILY.ps := lib" in out.splitlines() and "ARG_PATCHES := ps ps2" in out.splitlines(),
              f"rc={rc} out={out!r} err={err!r}")
        del os.environ["PDLANG_FM_SRC"]
        rc, gone, err = links()
        check("SOURCE: with the variable unset nothing is linked and the patch is missing", rc == 0
              and gone == ["ps", "ps2"] and os.listdir(d) == [], f"rc={rc} missing={gone} err={err!r}")
        rc, out, err = run("--missing-rows", "--match", "ps-*", mk)
        check("SOURCE: --missing-rows lists the matching rows", rc == 0 and out.split() == ["ps-libpd", "ps-pdlang"],
              f"rc={rc} out={out!r} err={err!r}")
        res = os.path.join(s, "results")
        rc, out, err = run("--missing-results", res, "--match", "ps-pdlang", mk)
        got = {n: open(os.path.join(res, n)).read() for n in os.listdir(res)} if os.path.isdir(res) else {}
        check("SOURCE: each check of a missing row is a FAIL naming the variable", rc == 0
              and sorted(got) == ["ps-pdlang.exact", "ps-pdlang.trace"]
              and all(x.startswith("FAIL PDLANG_FM_SRC is unset") for x in got.values()), f"rc={rc} got={got!r}")
    finally:
        os.environ.pop("PDLANG_FM_SRC", None)
        if saved is not None:
            os.environ["PDLANG_FM_SRC"] = saved
    for name, value, files, want in VALIDATE_SOURCE_CASES:
        for how, folder in (("unset", None), ("set", ext)):
            rc, out = validate(t, "", f"SOURCE.ps := {value}\n" + SOURCE_ROWS, files, folder)
            check(f"validate: {name}{'' if want is None else ' fails'} (variable {how})",
                  (rc == 0) == (want is None) and (want is None or want in out), f"rc={rc} out={out!r}")


def qualifier_checks(t, check):
    """Libpd goldens at another rate or length: the values derived.mk writes and validate.py's rules."""
    rows = "pg-libpd pg-pdlang: golden/{}/pg.out\n\texact $@ $^\n"
    write_files(t, {"cases/qual.mk": rows.format("libpd-sr44100-f144000")})
    rc, out, err = run("--derived-mk", "cases/qual.mk")
    want = {"LIBPD_GOLDEN.pg := golden/libpd-sr44100-f144000/pg.out", "SR.pg := 44100", "FRAMES.pg := 144000",
            "ARG_PATCHES := pg"}
    check("a qualified libpd golden: derived.mk gives the patch's renders its rate and length",
          rc == 0 and want <= set(out.splitlines()), f"rc={rc} out={out!r} err={err!r}")
    for name, args, folder, more, files, want in QUAL_CASES:
        rc, out = validate(t, "", args + rows.format(folder) + more, files)
        check("validate: " + name + ("" if want is None else " fails"),
              (rc == 0) == (want is None) and (want is None or want in out), f"rc={rc} out={out!r}")


def host_block_checks(t, check):
    """The `-hvcc-hb<N>` rows host_block_rows derives, each case a patch `ph` in a suite of its own."""
    pd_rows = "ph-libpd: golden/libpd/ph.out\n\texact $@ $^\n"
    hvcc_row = "ph-hvcc: golden/hvcc/ph.out\n\texact $@ $^\n\ttrace $@ $^\n\tfma $@ $^\n"
    refused_row = "ph-hvcc:\n\trefused $@ $^ 'no'\n"
    libpd_row = "ph-hvcc: golden/libpd/ph.out\n\texact $@ $^\n"
    pd_hb = [("ph-libpd-hb37", "golden/libpd/ph.out", ["exact"]), ("ph-libpd-hb480", "golden/libpd/ph.out", ["exact"])]
    hvcc_hb = [(f"ph-hvcc-hb{n}", "golden/hvcc/ph.out", ["exact", "trace"]) for n in (37, 480)]
    adc_pd = PG_PD.replace("osc~ 440", "adc~")
    # A folder per case: cases.py reads a row file and lists a patches folder once per path.
    for i, (name, arg, row, files, want) in enumerate([
        ("a patch's hvcc row derives one per block, without fma", "ph", hvcc_row, {}, pd_hb + hvcc_hb),
        ("a family's hvcc row derives one per block, without fma", "hb", hvcc_row, {}, pd_hb + hvcc_hb),
        ("a patch with host events derives no hvcc row", "ph", hvcc_row, {"ph.events": "0 float x 1\n"},
         [(r, f"golden/libpd-hb{r.rsplit('hb', 1)[1]}/ph.out", c) for r, _, c in pd_hb]),
        ("a patch with an adc~ derives no hvcc row", "ph", hvcc_row, {"ph.pd": adc_pd},
         [(r, f"golden/libpd-hb{r.rsplit('hb', 1)[1]}-in/ph.out", c) for r, _, c in pd_hb]),
        ("an hvcc row with no golden derives none", "ph", refused_row, {}, pd_hb),
        ("an hvcc row judged against libpd derives none", "ph", libpd_row, {}, pd_hb),
    ]):
        h = os.path.join(t, f"h{i}")
        write_files(h, {"cases/hb.mk": f"HOST_BLOCKS.{arg} := 37 480\n" + pd_rows + row})
        write_files(os.path.join(h, "patches", "hb"), {"ph.pd": PG_PD, **files})
        paths = [os.path.join(h, "cases", "hb.mk")]
        rows, errors = cases.read(paths)
        got = [(r, " ".join(pre[1:]), [c for c, _, _ in checks]) for r, pre, checks in cases.host_block_rows(rows, paths)]
        check("host blocks: " + name, not errors and got == want, f"errors={errors!r} got={got!r}")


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
            source_checks(t, check)
            qualifier_checks(t, check)
            host_block_checks(t, check)
        finally:
            os.chdir(env_cwd)
    print(f"tests/tools/test_cases.py: {bad} failure(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
