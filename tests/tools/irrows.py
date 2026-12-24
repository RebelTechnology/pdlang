#!/usr/bin/env python3
"""irrows.py [TESTS]: the suite's rows as tests/tools/irdiff_mode.sh and tests/tools/irlint.sh compile them, one line
per patch file a row of TESTS/cases/*.mk names (TESTS: default the tests/ folder holding this file), in path order:

    <patch>\t<modes>\t<receive-all modes>\t<ext-path>\t<copy>

- <patch>: the patch's path as TESTS/patches/<family>/<patch>.pd (relative when TESTS is), or, for a SOURCE patch (a
  file outside the repository, tools/cases.py ARGS), the file's own absolute path;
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
whatever the number of its rows, and so is a SOURCE file, whatever the number of patches it is: its modes and its
receive-all modes are the unions of its patches', so a mode in which one of them is built with --host-receive-all and
another without is listed as receive-all. (Two patches of one file with different EXT_PATH arguments are an error,
exit 1.) A SOURCE patch whose file is not there gives no line but a note on stderr: one `irrows.py: note:` line per
unset variable, one per file a set variable's folder lacks.

irrows.py --hvcc-golden [TESTS]: the paths alone, as above, of the patches with an hvcc golden (a SOURCE file: one of
its patches has one), one a line.
"""
import glob
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import cases  # noqa: E402

MODES = ("libpd", "pdlang", "hvcc")
COPY = {"sigexpr": "tap", "soundfiler": "sf"}


def in_order(modes):
    return ",".join(m for m in MODES if m in modes)


def source_files(paths, named):
    """-> {patch: path} of the SOURCE patches of `named` whose file is there; a note on stderr for the others."""
    out, unset, notes = {}, {}, []
    values = cases.arguments(paths)[0]["SOURCE"]
    for patch, (path, why) in cases.sources(paths).items():
        if patch not in named:
            continue
        item = cases.source_item(values[patch][0])
        if path is not None:
            out[patch] = path
        elif item is not None and not os.environ.get(item[0]):
            unset.setdefault(item[0], set()).add(item[1])
        else:
            notes.append(f"{why}: no row")
    notes = [f"{var} unset, the rows of its {len(files)} file(s) are skipped" for var, files in sorted(unset.items())] + notes
    for n in notes:
        print(f"irrows.py: note: {n}", file=sys.stderr)
    return out


def rows(tests):
    """-> ([the five columns of a line], {the path of each patch with an hvcc golden})."""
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
    events = {os.path.basename(f)[:-len(".events")] for f in glob.glob(os.path.join(tests, "patches", "*", "*.events"))}

    def receive_all(name, family):
        if name in events or name in args["RECEIVE_ALL"] or family in args["RECEIVE_ALL"]:
            return modes[name]
        return modes[name] & {"hvcc"} if name in hvcc_ref else set()

    def ext_path(name):
        return args["EXT_PATH"].get(name, ("-", ""))[0] or "-"

    files = {}
    for f in glob.glob(os.path.join(tests, "patches", "*", "*.pd")):
        name = os.path.basename(f)[:-3]
        if name in modes and not os.path.islink(f):
            files[name] = f
    out, golden = [], set()
    for name, f in files.items():
        family = os.path.basename(os.path.dirname(f))
        out.append((f, in_order(modes[name]), in_order(receive_all(name, family)) or "-", ext_path(name),
                    COPY.get(family, "-")))
        if name in hvcc_ref:
            golden.add(f)
    outside = {}
    for name, f in source_files(paths, modes).items():
        ms, recv, ext = outside.setdefault(f, (set(), set(), set()))
        ms |= modes[name]
        recv |= receive_all(name, cases.family_of(args["SOURCE"][name][1]))
        ext.add(ext_path(name))
        if name in hvcc_ref:
            golden.add(f)
    for f, (ms, recv, ext) in outside.items():
        if len(ext) > 1:
            sys.exit(f"irrows.py: {f}: its SOURCE patches have different EXT_PATH arguments: {', '.join(sorted(ext))}")
        out.append((f, in_order(ms), in_order(recv) or "-", ext.pop(), "-"))
    return sorted(out), golden


if __name__ == "__main__":
    argv = sys.argv[1:]
    only_golden = argv[:1] == ["--hvcc-golden"]
    argv = argv[only_golden:]
    lines, golden = rows(argv[0] if argv else os.path.dirname(HERE))
    for line in lines:
        if not only_golden:
            print("\t".join(line))
        elif line[0] in golden:
            print(line[0])
