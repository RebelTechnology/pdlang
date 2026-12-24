#!/usr/bin/env python3
"""gen_objects.py -- docs/OBJECTS.md, the user's list of Pd objects, generated from docs/STATUS.md.

docs/STATUS.md is the per-object scoreboard (parser status and agreement with hvcc, native and wasm).
This script turns its two object tables and its rollup into a page in a user's words: what each parser
status means for a patch, what each agreement cell means, the objects pdlang refuses today, and one table
per kind of object.

  python3 tests/tools/gen_objects.py > docs/OBJECTS.md    # (re)generate: stdout redirected into the file
  python3 tests/tools/gen_objects.py --check              # exit 1 unless docs/OBJECTS.md equals the generated text

`ci/run.sh example` runs the --check (it needs python3 only). After editing docs/STATUS.md, regenerate
the page with the first command and commit both files. The script fails (exit 2) on a status word it has no
user text for, so a new status in docs/STATUS.md's legend cannot silently reach the page unexplained.

Stdlib only. Never writes a file itself.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from typing import Dict, List, Tuple

ROOT = Path(__file__).resolve().parent.parent.parent
STATUS = ROOT / "docs" / "STATUS.md"
OBJECTS = ROOT / "docs" / "OBJECTS.md"

# What the Parser column means to a user (docs/STATUS.md's legend, in plain words).
PARSER = {
    "full": (
        "every form hvcc accepts compiles",
        "Every way of writing the object that hvcc accepts (creation arguments, inlets, messages) is accepted by "
        "pdlang.",
    ),
    "subset": (
        "the forms pdlang has tested compile; any other form is refused",
        "The forms that appear in pdlang's tested patches compile. A form outside them (an argument or a message "
        "pdlang has not seen) is refused with an error that names the object. It is never compiled into something "
        "different.",
    ),
    "static": (
        "worked out at compile time for the patch's start-up",
        "pdlang evaluates the object while compiling, for the messages the patch sends at start-up (`loadbang`). "
        "Many of these objects also work with messages that arrive while the patch runs (`metro`, host messages, "
        "parameters), through pdlang's run-time control queue; where a patch needs more than pdlang can do, the "
        "error names the object.",
    ),
    "none": (
        "not supported: a patch that uses it is refused",
        "pdlang does not compile the object yet. A patch that contains it is refused with "
        "`error: unsupported object class '<name>': pdlang does not lower it yet`. Nothing is written.",
    ),
}

# What the Native / Wasm columns mean (docs/STATUS.md's legend). `—` is the cell of an object that is not supported.
AGREE = {
    "inf": "identical to hvcc, sample for sample",
    "trace": "prints and sends exactly what hvcc does",
    "via audio": "checked through the audio it drives",
    "pd only": "checked against vanilla Pd in libpd / pdlang mode, refused in hvcc mode (hvcc has no such object, or "
               "pdlang does not lower hvcc's form of it yet), except `tabplay~`, which hvcc mode lowers as Pd's class",
    "—": "not supported",
}

KINDS = [("## Signal objects", "Signal objects", "audio-rate objects (names ending in `~`)"),
         ("## Control objects", "Control objects", "message-rate objects")]


def split_row(line: str) -> List[str]:
    """Cells of a markdown table row; `\\|` inside a cell is a literal bar."""
    cells = re.split(r"(?<!\\)\|", line.strip())
    cells = cells[1:-1] if line.strip().endswith("|") else cells[1:]
    return [c.strip().replace("\\|", "|") for c in cells]


def agree_text(cell: str) -> str:
    """User text for an agreement cell: `inf`, `trace`, `via audio`, `—`, or `<N> dB` / `libm <N> dB`."""
    if cell in AGREE:
        return AGREE[cell]
    m = re.fullmatch(r"(libm )?(\d+(?:\.\d+)?) dB", cell)
    if m and m.group(1):
        return f"{m.group(2)} dB against hvcc, with the standard library's maths (the libm bar)"
    if m:
        return f"{m.group(2)} dB against hvcc (90 dB passes)"
    raise SystemExit(f"gen_objects.py: docs/STATUS.md has the agreement cell {cell!r}, which this script has no text for")


def read_status(text: str) -> Tuple[str, Dict[str, List[List[str]]], List[List[str]]]:
    """(last updated line, {section heading: object rows}, rollup rows)."""
    lines = text.splitlines()
    updated = ""
    for ln in lines:
        if ln.startswith("Last updated:"):
            updated = ln[len("Last updated:"):].strip()
            break
    if not updated:
        raise SystemExit("gen_objects.py: docs/STATUS.md has no 'Last updated:' line")
    sections: Dict[str, List[List[str]]] = {}
    rollup: List[List[str]] = []
    cur = None
    for ln in lines:
        if ln.startswith("## "):
            cur = ln.strip()
            continue
        if not ln.startswith("|") or cur is None:
            continue
        cells = split_row(ln)
        if all(re.fullmatch(r"-+", c) for c in cells if c):
            continue  # the header separator
        if cur in dict((k, 1) for k, _, _ in KINDS):
            if cells[0] == "Pd object":
                continue
            if len(cells) != 5:
                raise SystemExit(f"gen_objects.py: docs/STATUS.md row under {cur} does not have 5 cells: {ln!r}")
            sections.setdefault(cur, []).append(cells)
        elif cur == "## Rollup":
            if cells[0] == "Metric":
                continue
            rollup.append(cells)
    for k, _, _ in KINDS:
        if not sections.get(k):
            raise SystemExit(f"gen_objects.py: docs/STATUS.md has no object rows under {k!r}")
    return updated, sections, rollup


def role_text(role: str) -> str:
    """A role cell for a user: docs/STATUS.md's plan-phase tags mean nothing outside the project."""
    return re.sub(r"\s*\(Phase \d+\)", "", role)


def names_of(cell: str) -> List[str]:
    """The object names in a first cell: backticked words."""
    return re.findall(r"`([^`]+)`", cell)


def render(status_text: str) -> str:
    updated, sections, rollup = read_status(status_text)
    out: List[str] = []
    w = out.append
    w("# Which Pure Data objects pdlang compiles")
    w("")
    w(f"*Generated from `docs/STATUS.md` (last updated: {updated}) by `tests/tools/gen_objects.py`. Do not edit this file: "
      "edit `docs/STATUS.md` and run `python3 tests/tools/gen_objects.py > docs/OBJECTS.md`. `ci/run.sh example` fails "
      "when the page is stale.*")
    w("")
    w("This page lists every object pdlang has a status for, in the order of the project's scoreboard. A name that "
      "is not a Pure Data object at all (a typo) is refused with `error: unknown object class '<name>'`; a vanilla "
      "Pure Data object that is not listed here is refused with `error: unsupported object class '<name>'` (see "
      "[USER-GUIDE.md](USER-GUIDE.md), \"Diagnostics\").")
    w("")
    w("hvcc (the Heavy compiler) is the reference pdlang is measured against: for every object listed as "
      "matching, pdlang's output was compared with the output of a patch built by hvcc. Vanilla Pure Data is not "
      "the reference yet; objects and forms that hvcc does not have are not listed.")
    w("")
    w("## What the columns mean")
    w("")
    w("**Compiles** (the *Parser* status in `docs/STATUS.md`)")
    w("")
    w("| Status | Meaning |")
    w("|---|---|")
    for k in ["full", "subset", "static", "none"]:
        short, long = PARSER[k]
        w(f"| `{k}` | **{short[0].upper() + short[1:]}.** {long} |")
    w("")
    w("**Matches hvcc** (the *Native* and *Wasm* columns of `docs/STATUS.md`): the object was run in a patch on the host "
      "CPU and as WebAssembly and compared with hvcc's build of the same patch. When both targets agree the table "
      "says \"native and wasm\".")
    w("")
    w("| Cell | Meaning |")
    w("|---|---|")
    w("| `inf` | The audio is identical to hvcc's, sample for sample. |")
    w("| `<N> dB` | The audio is close to hvcc's: a signal-to-noise ratio of N dB or better, where 90 dB is the pass "
      "mark. |")
    w("| `libm <N> dB` | As `<N> dB`, but pdlang computes the maths with the target's standard library where "
      "hvcc uses its own approximation. |")
    w("| `trace` | The patch prints and sends to the host exactly what hvcc's build does (the text, the values "
      "and the order). |")
    w("| `via audio` | Checked only through the audio the object drives. |")
    w("| `pd only` | Checked against vanilla Pure Data in libpd / pdlang mode (the default), where it compiles; in hvcc "
      "mode it is refused, because hvcc has no such object or pdlang does not lower hvcc's form of it yet (`tabread~` "
      "`tabread4~` `tabwrite~` `tabosc4~`), except `tabplay~`, which hvcc mode lowers as Pd's class. |")
    w("| `—` | Not supported. |")
    w("")
    w("An object is fully compliant when it compiles in `full` and matches on both targets. The ARM (Cortex-M) "
      "target is compiled and linked for every patch that is tested, but not run on a device: ARM output is not "
      "compared with hvcc (see the *Known limits* of [USER-GUIDE.md](USER-GUIDE.md)).")
    w("")

    allrows = [r for k, _, _ in KINDS for r in sections[k]]
    for r in allrows:
        if r[2] not in PARSER:
            raise SystemExit(f"gen_objects.py: docs/STATUS.md has the parser status {r[2]!r}, which this script has no text for")
    nones = [(n, r[1]) for r in allrows if r[2] == "none" for n in names_of(r[0])]
    w("## Objects pdlang refuses today")
    w("")
    if nones:
        w("These objects are known and not supported yet.")
        w("")
        for n, role in nones:
            w(f"* `{n}`: {role_text(role)}")
        w("")
    else:
        w("None.")
        w("")
    w("The control `expr` (and `if` in it) is lowered at the loadbang instant and on the run-time control queue, "
      "and `expr~` per sample, each with hvcc's semantics in hvcc mode and vanilla Pd's in libpd / pdlang mode; "
      "`fexpr~` is lowered per sample with vanilla Pd's semantics in libpd / pdlang mode only (constant integer "
      "history indices; hvcc has no `fexpr~`).")
    w("")

    for key, title, blurb in KINDS:
        w(f"## {title}")
        w("")
        w(f"{blurb[0].upper() + blurb[1:]}. Names in one row are variants of one object.")
        w("")
        w("| Pd object | What it does | Compiles | Matches hvcc |")
        w("|---|---|---|---|")
        for cells in sections[key]:
            obj, role, parser, nat, wasm = cells
            if nat == wasm:
                match = agree_text(nat) if nat == "—" else f"{agree_text(nat)} (native and wasm)"
            else:
                match = f"native: {agree_text(nat)}; wasm: {agree_text(wasm)}"
            w(f"| {obj} | {role_text(role)} | `{parser}` | {match} |")
        w("")

    w("## Totals")
    w("")
    w("Object names counted in the tables above (a row with several names counts each name):")
    w("")
    w("| | Signal | Control | Together |")
    w("|---|---|---|---|")
    counts = {}
    for key, _, _ in KINDS:
        for cells in sections[key]:
            for _n in names_of(cells[0]):
                counts[(key, cells[2])] = counts.get((key, cells[2]), 0) + 1
    sig, ctl = KINDS[0][0], KINDS[1][0]
    for st in ["full", "subset", "static", "none"]:
        a, b = counts.get((sig, st), 0), counts.get((ctl, st), 0)
        w(f"| `{st}` | {a} | {b} | {a + b} |")
    ta = sum(v for (k, _s), v in counts.items() if k == sig)
    tb = sum(v for (k, _s), v in counts.items() if k == ctl)
    w(f"| all | {ta} | {tb} | {ta + tb} |")
    w("")
    w("The project's wider test counts (hvcc's own test patches, the OWL patch library, FascinationMachine) are in "
      "the *Rollup* of `docs/STATUS.md`.")
    w("")
    return "\n".join(out).rstrip("\n") + "\n"


def rel(p: str) -> str:
    try:
        return str(Path(p).resolve().relative_to(ROOT))
    except ValueError:
        return str(p)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    ap.add_argument("--check", action="store_true", help="exit 1 unless docs/OBJECTS.md equals the generated text")
    ap.add_argument("--status", default=str(STATUS), help="docs/STATUS.md to read")
    ap.add_argument("--objects", default=str(OBJECTS), help="the page --check compares against")
    a = ap.parse_args()
    text = render(Path(a.status).read_text(encoding="utf-8"))
    if not a.check:
        sys.stdout.write(text)
        return 0
    have = Path(a.objects).read_text(encoding="utf-8") if Path(a.objects).exists() else None
    if have == text:
        print(f"gen_objects.py --check: {rel(a.objects)} is up to date with {rel(a.status)}")
        return 0
    print(f"gen_objects.py --check: {rel(a.objects)} is STALE (or missing). Regenerate it:\n"
          f"  python3 tests/tools/gen_objects.py > docs/OBJECTS.md", file=sys.stderr)
    if have is not None:
        import difflib
        d = list(difflib.unified_diff(have.splitlines(), text.splitlines(), "docs/OBJECTS.md", "generated", lineterm="", n=0))
        for ln in d[:20]:
            print(ln, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    sys.exit(main())
