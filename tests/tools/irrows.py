#!/usr/bin/env python3
"""irrows.py [TESTS]: the suite's rows as tests/tools/irdiff_mode.sh compares them, one line per patch a row of
TESTS/cases/*.mk names (TESTS: default the tests/ folder holding this file), in path order:

    <patch>\t<modes>\t<receive-all modes>\t<ext-path>\t<copy>

- <patch>: the patch's path as TESTS/patches/<family>/<patch>.pd (relative when TESTS is);
- <modes>: the modes its rows run (`libpd`, `pdlang`, `hvcc`, comma-separated, in that order);
- <receive-all modes>: those of its modes in which tools/render.sh builds it with --host-receive-all (`-` for
  none): every mode for a patch with a `.events` file or a RECEIVE_ALL argument (tools/cases.py ARGS: the patch's,
  or its family's, `RECEIVE_ALL.<family>`), hvcc mode for
  a patch with an hvcc golden (rules.mk's patch_receive_all, patch_hvcc_ref);
- <ext-path>: its EXT_PATH argument, the descriptor folder relative to the repository root (`-`: none);
- <copy>: the file the suite renders instead of the committed one, `tap` for `$BUILD/tap/<patch>.pd` (the family
  `sigexpr`), `sf` for `$BUILD/sf/<patch>.pd` (the family `soundfiler`), `-` for the patch itself (rules.mk's
  TAPPED, SOUNDED).

A file no row names (an abstraction, `patches/shared/` and its links) is not listed. A patch is listed once,
whatever the number of its rows.
"""
import glob
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import cases  # noqa: E402

MODES = ("libpd", "pdlang", "hvcc")
COPY = {"sigexpr": "tap", "soundfiler": "sf"}


def rows(tests):
    paths = sorted(glob.glob(os.path.join(tests, "cases", "*.mk")))
    found, _ = cases.read(paths)
    args = cases.arguments(paths)[0]
    modes, hvcc_ref = {}, set()
    for target, pre, _ in found:
        patch, _, mode = target.rpartition("-")
        if mode not in MODES or not patch:
            continue
        modes.setdefault(patch, set()).add(mode)
        if mode == "hvcc" and any(cases.hvcc_golden(p, patch) is not None for p in pre[1:]):
            hvcc_ref.add(patch)
    files = {}
    for f in glob.glob(os.path.join(tests, "patches", "*", "*.pd")):
        name = os.path.basename(f)[:-3]
        if name in modes and not os.path.islink(f):
            files[name] = f
    out = []
    for name, f in files.items():
        stem = f[:-3]
        ms = [m for m in MODES if m in modes[name]]
        family = os.path.basename(os.path.dirname(f))
        if os.path.exists(stem + ".events") or name in args["RECEIVE_ALL"] or family in args["RECEIVE_ALL"]:
            recv = ms
        else:
            recv = [m for m in ms if m == "hvcc" and name in hvcc_ref]
        ext = args["EXT_PATH"].get(name, ("-", ""))[0] or "-"
        copy = COPY.get(os.path.basename(os.path.dirname(f)), "-")
        out.append((f, ",".join(ms), ",".join(recv) or "-", ext, copy))
    return sorted(out)


if __name__ == "__main__":
    tests = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(HERE)
    for line in rows(tests):
        print("\t".join(line))
