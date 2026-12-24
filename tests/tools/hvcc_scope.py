#!/usr/bin/env python3
"""The hvcc-mode scope probes: one probe per row of mainline hvcc's supported.md, written as the compliance suite's
`hvscope` family (tests/cases/hvscope.mk, tests/patches/hvscope/; docs/HVCC-SCOPE.md, tests/README.md).

The rows: one per object or abstraction listed in mainline hvcc's docs/reference/objects/supported.md (sections
Message Objects, Signal Objects, Cyclone, Other externals, Supported Abstractions). Each row gets one typical probe:
  * a box vanilla Pd 0.56-5 creates (crates/pdlang-front/data/vanilla-0.56-5.tsv `pd` = created):
    tests/tools/forms/vanilla.py's args probe, unchanged (vanilla.args_box / args_probe_text: its typical creation
    arguments, partners, a [loadbang] into a control box's left inlet, a [sig~ 1] into every signal inlet,
    every outlet observed), with the ports Pd reports when it opens the box (pd_classes --open);
  * one of Pd's own extra abstractions (complex-mod~, rev1~, rev2~, rev3~; the copies in tests/patches/hvscope/, or
    --pdsrc): the same args probe, the abstraction beside it, the ports as Pd reports them. `hilbert~` has no probe
    of its own: its row is cases/hvhilbert.mk's philbert_abs-hvcc, which loads it against hvcc's C (REUSE);
  * an hvcc library abstraction (pd2hv libs/cyclone, libs/else, libs/heavy): the same args-probe shape with the
    ports read from the abstraction's top-level inlet / inlet~ / outlet / outlet~ boxes (left to right);
  * an abstraction neither hvcc nor Pd ships (the ELSE library's else/above ...): the bare box, unconnected.
Each probe is compiled as the suite builds an hvcc row (`pdlang -fcompat=hvcc --host-receive-all -c`); a probe the
static route refuses is written in vanilla's queue shape instead (an idle [r pin] -> [print p145q], AGENTS.md) when
that one builds. hvcc's verdict comes from hvcc.compile_dataflow (the image's hvcc venv, PDLANG_HVCC_PY). The row:
  * hvcc generates C and pdlang builds it: `<patch>-hvcc` against hvcc's own C (golden/hvcc/), `exact` and `trace`;
  * hvcc refuses it: a `refused` row with pdlang's diagnostic, or a `warned` row with its dropped-box warning when
    pdlang drops the box (each needs a tests/deviations.tsv line, printed to stdout for the author to add);
  * hvcc generates C and pdlang refuses both shapes: stops (a finding, not a row to write).
Before each rule the line `# supported.md <row>, <section>: <name>` maps the supported.md row to the suite row;
`make -C tests validate` (tests/tools/validate.py) fails when the mapped rows differ from supported.md's.

  hvcc_scope.py --write --pdlang BIN --scratch DIR [--pdsrc DIR] [--jobs N]   write the probes and hvscope.mk
  hvcc_scope.py --suites                                                    print the hvcc tests/*.py method table
--write runs inside the build image (ci/container.sh run ...): it needs gcc, /opt/libpd and hvcc's venv. It
overwrites tests/cases/hvscope.mk and the phvs_*.pd probes; a check bar below exact is the author's edit after it.
"""
import argparse
import ast
import json
import os
import re
import shutil
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "forms"))
import vanilla  # noqa: E402  (read-only use: its probe shapes and Pd driver)

ROOT = HERE.parent.parent
FAMILY = ROOT / "tests" / "patches" / "hvscope"
MK = ROOT / "tests" / "cases" / "hvscope.mk"
HVCC_SRC = vanilla.HVCC_SRC
SUPPORTED_MD = HVCC_SRC / "docs" / "reference" / "objects" / "supported.md"
PD2HV_LIBS = vanilla.PD2HV / "libs"
HVCC_LIB_DIRS = ("pd", "cyclone", "else", "heavy")
HVCC_PY = os.environ.get("PDLANG_HVCC_PY", "/opt/hvcc-venv/bin/python")
SECTIONS = ("Message Objects", "Signal Objects", "Cyclone", "Other externals", "Supported Abstractions")
TIMEOUT = 120
PD_EXTRA = {"complex-mod~": ["complex-mod~.pd"], "rev1~": ["rev1~.pd", "rev1-stage.pd", "rev1-final.pd"],
            "rev2~": ["rev2~.pd"], "rev3~": ["rev3~.pd"]}
# rows another family's row already judges against hvcc's C: no second probe (nothing runs twice)
REUSE = {"hilbert~": ("philbert_abs-hvcc", "cases/hvhilbert.mk: hilbert~ loaded, both outlets into dac~")}
# typical creation arguments of the rows vanilla.ARGS does not cover
ARGS = {"rev2~": "rev2~ 100 90 3000 20", "rev3~": "rev3~ 100 90 3000 20",
        "bitand~": "bitand~ 0 1", "bitor~": "bitor~ 0 1", "bitxor~": "bitxor~ 0 1", "bitnot~": "bitnot~ 1",
        "else/knob": "else/knob 50 0 127 0 0 empty empty",
        "else/popmenu": "else/popmenu 128 16 12 #ffffff #000000 0 empty empty",
        "pdnam~": "pdnam~ p162.nam"}
# the atom boxes are records of their own (#X floatatom / #X symbolatom), not #X obj
ATOMS = {"floatatom": "#X floatatom 200 150 5 0 0 0 - - - 0;", "symbolatom": "#X symbolatom 200 150 10 0 0 0 - - - 0;"}
# vanilla rows whose args box differs from vanilla.ARGS: hvcc's expr~ parser rejects Pd 0.56's saved `\$v1` (arpeggio
# NoMatch), so the probe uses the unescaped `$v1` of hvcc's own tests/pd/signal_expr patches (docs/HVCC-SCOPE.md);
# for control `expr` it copies the saved `\$f1` into its C (`return \((float)(args[0]))+1;`, which gcc rejects), so
# that probe uses the `$f1` of hvcc's tests/pd/control_expr patches
VANILLA_ARGS = {"expr~": "expr~ $v1+1", "expr": "expr $f1+1"}
# vanilla rows whose probe leaves an inlet supported.md says hvcc does not take a signal on unconnected (Pd 0.56
# reports it as a signal inlet): lop~ "right inlet does not support signals"
INLET_KINDS = {"lop~": "sc"}
# hvcc's own binop classes for cyclone's comparison boxes (pd2hv PdBinopObject, no libs/ file): two signal inlets
CYCLONE_BINOPS = vanilla._dict_keys((vanilla.PD2HV / "PdBinopObject.py").read_text(), "__PD_HEAVY_DICT_CYCLONE")
# rows whose audio is not exact vs hvcc's C: the check that replaces `exact` (its tests/deviations.tsv line says why)
BARS = {"cosh~": "snr $@ $^ 142.24"}
# rows hvcc's C renders silent where Pd and hvcc mode are heard (a constant or oscillator through a pass-through
# signal sub-patch: hvcc's process function adds ZERO for it): judged against libpd's golden until hvcc mode decides
# whether to reproduce that silence
LIBPD_JUDGED = {"pd", "inlet~", "outlet~"}
# a name of operator characters only, spelled out in its probe's file name
OPS = {"!": "not", "=": "eq", "%": "pct", "&": "amp", "|": "bar", "*": "times", "+": "plus", "-": "minus",
       "/": "slash", "<": "lt", ">": "gt"}
HVCC_SCRIPT = r"""
import json, random, sys, hvcc
from pathlib import Path
random.seed(162)  # hvcc draws the cRandom_init seeds from Python's random (tests/tools/harness.py SEED_PIN_LINE)
res = hvcc.compile_dataflow(Path(sys.argv[1]), Path(sys.argv[2]), verbose=False)
errs = []
for k, r in res.root.items():
    if r.notifs.has_error:
        errs += [m.message for m in r.notifs.errors] or [repr(r.notifs.exception)]
print("HVSCOPE " + json.dumps(errs))
"""


def supported_rows():
    """-> [(section, name, limitations)] in supported.md's order (tests/tools/validate.py reads the names alike)."""
    rows, sec = [], None
    for ln in SUPPORTED_MD.read_text().splitlines():
        if ln.startswith("## "):
            sec = ln[3:].strip()
            continue
        m = re.match(r"\| (.+?) \| (.*)\|\s*$", ln)
        if sec in SECTIONS and m and m.group(1).strip() not in ("object", "---"):
            lim = re.sub(r"\s*<sup>(\d+)</sup>", r" (note \1)", m.group(2)).strip()
            rows.append((sec, m.group(1).replace("\\|", "|").strip(), lim.replace("\t", " ")))
    if not rows:
        raise SystemExit(f"hvcc_scope: no row read from {SUPPORTED_MD}")
    return rows


def slug(name):
    """-> the probe's file stem: phvs_ + the name, `~` as `_s`, `/ . -` as `_`, an operator spelled out."""
    if not re.search(r"[A-Za-z0-9]", name.rstrip("~")):
        s = "".join(OPS[c] for c in name.rstrip("~")) + ("_s" if name.endswith("~") else "")
    else:
        s = re.sub(r"[/.\-]", "_", name).replace("~", "_s")
    if not re.fullmatch(r"[A-Za-z0-9_]+", s):
        raise SystemExit(f"hvcc_scope: no file name for {name!r}")
    return "phvs_" + s


def hvcc_lib(name):
    """-> the pd2hv libs/<dir>/<name>.pd hvcc expands the box from (else/x -> libs/else/x.pd), or None."""
    base = name.split("/", 1)[1] if name.startswith("else/") else name
    for d in HVCC_LIB_DIRS:
        p = PD2HV_LIBS / d / f"{base}.pd"
        if p.is_file():
            return p
    return None


def abstraction_ports(path):
    """-> (inlet kinds, outlet kinds) of an abstraction: its top-level inlet(~) / outlet(~) boxes, left to right."""
    depth, ins, outs = 0, [], []
    for rec in re.split(r";\s*\n", path.read_text()):
        w = rec.split()
        if w[:2] == ["#N", "canvas"]:
            depth += 1
        elif w[:2] == ["#X", "restore"]:
            depth -= 1
        elif depth == 1 and len(w) >= 5 and w[:2] == ["#X", "obj"]:
            if w[4] in ("inlet", "inlet~"):
                ins.append((int(w[2]), "s" if w[4].endswith("~") else "c"))
            elif w[4] in ("outlet", "outlet~"):
                outs.append((int(w[2]), "s" if w[4].endswith("~") else "c"))
    return "".join(k for _, k in sorted(ins)), "".join(k for _, k in sorted(outs))


def sh(cmd, cwd, timeout=TIMEOUT):
    return vanilla.sh(cmd, timeout=timeout, cwd=cwd)


def run_hvcc(probe: Path, out: Path):
    """-> hvcc's verdict, `generates C` or `error: <its first error message>`."""
    if out.exists():
        shutil.rmtree(out)
    rc, so, se = sh([HVCC_PY, "-c", HVCC_SCRIPT, probe.name, str(out)], cwd=probe.parent)
    shutil.rmtree(out, ignore_errors=True)
    line = next((ln for ln in so.splitlines() if ln.startswith("HVSCOPE ")), None)
    if rc is None:
        return f"error: hvcc timeout after {TIMEOUT} s"
    if line is None:
        last = (se.strip().splitlines() or ["no output"])[-1]
        return f"error: hvcc rc={rc} {last}"[:200]
    errs = json.loads(line[len("HVSCOPE "):])
    if errs:
        return ("error: " + " ".join(str(errs[0]).replace(str(probe.parent) + "/", "").split()))[:200]
    return "generates C"


def run_pdlang(bin_, probe: Path):
    """-> (exit code, first `error: ` text, first `warning: ` text): the compile an hvcc row of the suite makes
    (tools/render.sh: `-fcompat=hvcc --host-receive-all -c`)."""
    o = probe.with_suffix(".o")
    rc, so, se = sh([bin_, "-fcompat=hvcc", "--host-receive-all", "-c", probe.name, "-o", o.name], cwd=probe.parent)
    if o.exists():
        o.unlink()
    if rc is None or rc < 0 or rc >= 100 or "panicked at" in se:
        raise SystemExit(f"hvcc_scope: pdlang crashed or timed out on {probe} (rc={rc}): {se[-500:]}")
    txt = (se + so).replace(str(probe.parent) + "/", "")

    def first(tag):
        return next((ln.split(tag, 1)[1].strip() for ln in txt.splitlines() if tag in ln), None)
    err = first("error: ")
    # The error's code (` [<code>]`, docs/DIAGNOSTICS.md) is not part of its message; a warning's `[-W...]` flag is.
    if err is not None:
        err = re.sub(r" \[[a-z0-9][a-z0-9-]*\]$", "", err)
    return rc, err, first("warning: ")


def probe_for(name, d, stem, exe, pdsrc, van):
    """Writes the probe(s) into d -> (source, probe label, probe path, queue-variant probe path or None)."""
    d.mkdir(parents=True, exist_ok=True)
    first = name.split()[0]
    vr = van.get(name)
    if name in ATOMS:
        source, lines, label, partners = "vanilla", [ATOMS[name]], ATOMS[name][3:-1], []
    elif vr is not None and vr["pd"] == "created":
        source = "vanilla"
        lines, label, partners = vanilla.args_box(name)
        if name in VANILLA_ARGS:
            label = VANILLA_ARGS[name]
            lines = [f"#X obj 200 150 {label};"]
        if name in INLET_KINDS:
            label += " (right inlet unconnected)"
    elif name in CYCLONE_BINOPS:
        text = ARGS.get(name, name)
        p, q = write_probe(d, stem, [f"#X obj 200 150 {text};"], [], "ss", "s", first)
        return "hvcc built-in (pd2hv PdBinopObject)", text, p, q
    elif name in PD_EXTRA:
        source = "pd extra abstraction"
        for f in PD_EXTRA[name]:
            shutil.copyfile(pdsrc / f, d / f)
        text = ARGS.get(name, name)
        lines, label, partners = [f"#X obj 200 150 {text};"], text, []
    else:
        lib = hvcc_lib(name)
        text = ARGS.get(name, name)
        lines, label, partners = [f"#X obj 200 150 {text};"], text, []
        if lib is None:
            p = d / f"{stem}.pd"
            p.write_text("#N canvas 0 0 600 400 10;\n" + lines[0] + "\n")
            return "not shipped by hvcc or Pd", label + " (bare, unconnected)", p, None
        source = f"hvcc libs/{lib.parent.name}"
        if name == "pdnam~":
            source += " (needs a .nam model file; hvcc's checkout has none)"
        inl, outl = abstraction_ports(lib)
        p, q = write_probe(d, stem, lines, partners, inl, outl, first)
        return source, label, p, q
    (d / "p162_box.pd").write_text("#N canvas 0 0 600 400 10;\n" + "\n".join(lines) + "\n")
    a = vanilla.pd_open(exe, d, "p162_box.pd", 0)
    (d / "p162_box.pd").unlink()
    if a["pd"] != "created":
        raise SystemExit(f"hvcc_scope: Pd does not create the probe box of {name}: {a['msgs']}")
    p, q = write_probe(d, stem, lines, partners, INLET_KINDS.get(name, a["inlet kinds"]), a["outlet kinds"], first)
    return source, label, p, q


def write_probe(d, stem, lines, partners, inl, outl, first):
    p, q = d / f"{stem}.pd", d / "queue" / f"{stem}.pd"
    q.parent.mkdir(exist_ok=True)
    p.write_text(vanilla.args_probe_text(lines, partners, inl, outl, first))
    q.write_text(vanilla.args_probe_text(lines, partners, inl, outl, first, queue=True))
    for f in d.glob("*.pd"):  # the abstractions beside the queue variant too
        if f != p:
            shutil.copyfile(f, q.parent / f.name)
    return p, q


def measure(a):
    work = Path(a.scratch).resolve() / "hvcc_scope"
    if work.exists():
        shutil.rmtree(work)
    exe = vanilla.build_driver(work / "pd")
    van = {r["name"]: r for r in vanilla.read_tsv()}
    pdsrc = Path(a.pdsrc).resolve() / "extra" if a.pdsrc else FAMILY
    rows = supported_rows()
    stems = {}
    for _, name, _ in rows:
        if name not in REUSE:
            s = slug(name)
            if s in stems.values():
                raise SystemExit(f"hvcc_scope: {name!r} and another row both make {s}.pd")
            stems[name] = s

    def one(i_row):
        i, (sec, name, lim) = i_row
        r = {"section": sec, "name": name, "limitations": lim}
        if name in REUSE:
            return dict(r, row=REUSE[name][0], kind="reuse", note=REUSE[name][1])
        stem = stems[name]
        source, label, p, q = probe_for(name, work / f"r{i:03d}", stem, exe, pdsrc, van)
        rc, err, warn = run_pdlang(a.pdlang, p)
        shape = p
        if rc != 0 and q is not None:
            qrc, qerr, qwarn = run_pdlang(a.pdlang, q)
            if qrc == 0:
                shape, rc, err, warn = q, qrc, qerr, qwarn
        hv = run_hvcc(shape, shape.parent / "hvcc_out")
        r.update(row=f"{stem}-hvcc", stem=stem, source=source, probe=label, path=shape, hvcc=hv,
                 queue=shape == q)
        if hv == "generates C":
            if rc != 0:
                raise SystemExit(f"hvcc_scope: hvcc generates C for {name} and pdlang refuses it: {err}")
            r["kind"] = "golden"
        elif rc != 0:
            r.update(kind="refused", text=err)
        elif warn:
            r.update(kind="warned", text=warn)
        else:
            raise SystemExit(f"hvcc_scope: hvcc refuses {name} ({hv}) and pdlang builds it without a warning")
        return r

    with ThreadPoolExecutor(max_workers=a.jobs) as ex:
        return list(ex.map(one, list(enumerate(rows))))


def quote(text):
    """A check argument in a make recipe: single-quoted for the shell, `$` doubled for make."""
    return "'" + text.replace("'", "'\"'\"'").replace("$", "$$") + "'"


MK_HEAD = """\
# hvcc mode's scope: one row per object or abstraction of mainline hvcc's docs/reference/objects/supported.md, each a
# typical probe of it (patches/hvscope/phvs_*.pd), written by tests/tools/hvcc_scope.py --write (its docstring: the
# probe shapes; docs/HVCC-SCOPE.md). A probe hvcc compiles is a -hvcc row against hvcc's own C (golden/hvcc/), the
# audio `exact` and the print trace `trace` (every control outlet into a [print p145oN]); a probe hvcc refuses is a
# `refused` row with pdlang's diagnostic today, or a `warned` row with its dropped-box warning when pdlang drops the
# box, each with a deviations.tsv line. The line before each rule, `# supported.md <row>, <section>: <name>`, maps the
# supported.md row to the suite row: make validate fails when the mapped rows differ from supported.md's (a new
# supported.md row needs its row here: run the generator again). A row another family judges against hvcc's C
# already is mapped to that row and has no probe here.
"""


def mk_text(rows):
    out = [MK_HEAD]
    for r in rows:
        out.append(f"\n# supported.md {r['row']}, {r['section']}: {r['name']}\n")
        if r["limitations"]:
            out.append(f"# limitations: {r['limitations']}\n")
        if r["kind"] == "reuse":
            out.append(f"# the row of {r['note']}\n")
            continue
        q = " (queue shape: the static route refuses the plain probe)" if r["queue"] else ""
        out.append(f"# {r['source']}; probe `{r['probe']}`{q}\n")
        if r["kind"] == "golden" and r["name"] in LIBPD_JUDGED:
            out.append("# hvcc's C renders silence for this probe (the signal through the pass-through sub-patch is "
                       "dropped),\n# where Pd and hvcc mode are heard: judged against libpd's golden (docs/DESIGN-compat.md"
                       "\n# \"A constant or oscillator through a pass-through sub-patch\")\n"
                       f"{r['row']}: golden/libpd/{r['stem']}.out\n\texact $@ $^\n\ttrace $@ $^\n")
        elif r["kind"] == "golden":
            audio = BARS.get(r["name"], "exact $@ $^")
            out.append(f"{r['row']}: golden/hvcc/{r['stem']}.out\n\t{audio}\n\ttrace $@ $^\n")
        else:
            out.append(f"# hvcc: {r['hvcc']}\n{r['row']}:\n\t{r['kind']} $@ $^ {quote(r['text'])}\n")
    return "".join(out)


def write(rows):
    FAMILY.mkdir(parents=True, exist_ok=True)
    for old in FAMILY.glob("phvs_*.pd"):
        old.unlink()
    for r in rows:
        if r["kind"] != "reuse":
            shutil.copyfile(r["path"], FAMILY / f"{r['stem']}.pd")
    MK.write_text(mk_text(rows))
    for r in rows:
        if r["kind"] in ("refused", "warned"):
            print(f"hvcc_scope: deviations.tsv line: {r['row']}\t{r['kind']}\thvcc refuses it too ({r['hvcc']})"
                  f"\tdocs/HVCC-SCOPE.md")


# ---- the hvcc test suites ---------------------------------------------------------------------------------------
def _str_const(x):
    """A string literal's value (ast.Constant from 3.8, ast.Str on 3.7), else None."""
    if type(x).__name__ == "Constant" and isinstance(x.value, str):
        return x.value
    if type(x).__name__ == "Str":
        return x.s
    return None


def _expr(n):
    """A decorator as text (`unittest.skip("why")`, `unittest.SkipTest`); Python 3.7 has no ast.unparse."""
    if isinstance(n, ast.Name):
        return n.id
    if isinstance(n, ast.Attribute):
        return f"{_expr(n.value)}.{n.attr}"
    if isinstance(n, ast.Call):
        args = [json.dumps(_str_const(x)) if _str_const(x) is not None else "..." for x in n.args]
        return f"{_expr(n.func)}({', '.join(args)})"
    return "..."


def _skipped(fn):
    for d in fn.decorator_list:
        t = "@" + _expr(d)
        if "skip" in t.lower():
            return t
    return ""


def suites():
    """-> [(file, methods, {method: skip decorator}, [commented-out methods], module-level skip)]."""
    out = []
    for f in sorted((HVCC_SRC / "tests").glob("test_*.py")):
        text = f.read_text()
        tree = ast.parse(text)
        mod_skip = any(isinstance(n, ast.Raise) and n.exc is not None and "SkipTest" in _expr(n.exc)
                       for n in tree.body)
        methods, skips = [], {}
        for n in ast.walk(tree):
            if isinstance(n, ast.FunctionDef) and n.name.startswith("test_"):
                methods.append(n.name)
                s = _skipped(n)
                if s:
                    skips[n.name] = s
        commented = re.findall(r"^\s*#\s*def (test_\w+)", text, re.M)
        out.append((f.name, methods, skips, commented, mod_skip))
    return out


def print_suites():
    print("file\tmethods\tskipped\tcommented out\tmodule skipped")
    for name, methods, skips, commented, mod_skip in suites():
        sk = ", ".join(f"{m} ({s})" for m, s in skips.items())
        print(f"{name}\t{len(methods)}\t{sk or '-'}\t{', '.join(commented) or '-'}\t{'yes' if mod_skip else 'no'}")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--write", action="store_true")
    g.add_argument("--suites", action="store_true")
    ap.add_argument("--pdlang")
    ap.add_argument("--pdsrc", help="the extracted archive of pure-data " + vanilla.PD_COMMIT +
                    " (default: its extra/ abstractions copied in " + str(FAMILY.relative_to(ROOT)) + ")")
    ap.add_argument("--scratch")
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    if a.suites:
        print_suites()
        return 0
    if not (a.pdlang and a.scratch):
        ap.error("--write needs --pdlang and --scratch")
    a.pdlang = str(Path(a.pdlang).resolve())
    t0 = time.time()
    rows = measure(a)
    write(rows)
    kinds = {}
    for r in rows:
        kinds[r["kind"]] = kinds.get(r["kind"], 0) + 1
    print(f"hvcc_scope: {len(rows)} supported.md rows: " + ", ".join(f"{n} {k}" for k, n in sorted(kinds.items()))
          + f" ({time.time() - t0:.0f} s); wrote {MK.relative_to(ROOT)} and {FAMILY.relative_to(ROOT)}/")
    return 0


if __name__ == "__main__":
    sys.exit(main())
