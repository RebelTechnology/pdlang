"""Reads the row files tests/cases/*.mk. A row is

    <patch>-<mode> [<patch>-<mode> ...]: [<golden.out>]
    <TAB><check> $@ $^ [args ...]
    ...

and applies its checks to each target. read() -> ([(target, [prerequisites], [(check, [args], file:line)])], errors);
the prerequisites start with <target>.out, which rules.mk adds. A line in no such form is an error.

derived_rows(rows) -> the rows no row file writes, which the suite derives from the hvcc-golden rows: each `<patch>-hvcc`
row judged against golden/hvcc/<patch>.out also runs as `<patch>-hvcc-wasm32` (pdlang's wasm32 build of the patch,
run under wasmtime, with the row's own checks against the same golden) and `<patch>-hvcc-thumbv7em` (pdlang's
thumbv7em build, linked with the suite's host, never run: the one check `link`). Each derived row keeps the file:line
of the row it comes from. read(paths, derived=True) returns them after the rows of the files. A patch with a
patches/<family>/<patch>.wasm-golden marker (wasm_golden_patches: hvcc's emcc build renders it otherwise than hvcc's
native build, a libm result) has its wasm32 row judged against golden/hvcc-wasm32/<patch>.out, that emcc build's
render, in place of golden/hvcc/<patch>.out.

host_block_rows(rows, paths) -> the rows rendered with the host calling in blocks of N frames (tests/host.c --block
N), `<row>-hb<N>`, each with its row's checks, for the markers patches/hostblock/<name>.host-blocks (one line of host
blocks): a family's marker derives them from each libpd / pdlang row of cases/<family>.mk whose patch has no .events
file, a patch's marker from each libpd / pdlang row of that patch. A row's golden is its own, or Pd's buffered render
at that host block for a patch with host events or an `adc~` box (golden/libpd-hb<N>[-in]/<patch>.out, see the
function). read(paths, derived=True) returns them after the derived wasm32 / thumbv7em rows.

fmath_host_rows(rows, paths) -> the rows built with -fmath=host, `<row>-fmathhost`, for each libpd / pdlang / hvcc row
of a patch with an empty marker patches/<family>/<patch>.fmath-host (fmath_host_patches): the row's build with every
transcendental maths call made through the host's pdlang_* import, linked with the libm map
(examples/host-c/hostmath_libm.c, each import its libm function), judged against the row's own render, `<row>.out`,
byte for byte (`exact`, `trace`) and by `nolibm` (no transcendental libm call left; a pdlang_* import for each the
row's build makes). read(paths, derived=True) returns them last.

A check argument naming a golden (`golden/libpd/<patch>.out` or `golden/hvcc/<patch>.out`, after `$^`) is a second
golden of its row, the one that check compares with (`trace-differs` on a negative row): goldens() lists it with the
row's own, and the rules derived.mk holds give the row an order-only prerequisite on it (it is made before the
checks run, and stays out of `$^`). arg_goldens(checks) -> those arguments.

matching(rows, patterns) keeps the rows whose target matches one of the space-separated shell patterns in
`patterns` (fnmatch: `*`, `?`, `[...]`; make's `%` is read as `*`, so `p301%` and `p301*` are one pattern).

Command line (for rules.mk): cases.py --rows|--goldens|--derived-mk|--host-blocks [--match PATTERNS] FILE...: the
rows' targets (the derived rows' too), the goldens they name, the make rules of the derived rows (rules.mk includes
them), of the matching rows only with --match, or the host blocks the markers name.
"""
import fnmatch
import glob
import os
import re
import shlex
import sys

ROW = re.compile(r"^([^#\s:][^:]*):((?:\s+\S+)*)\s*$")
CHECK = re.compile(r"^\t(\S+) \$@ \$\^(.*)$")
# The derived rows' suffixes, after the -hvcc of the row they come from.
WASM32, THUMBV7EM = "-wasm32", "-thumbv7em"
# The host-block rows (host_block_rows): `<row>-hb<N>`, from the markers in patches/hostblock/.
HB, HOSTBLOCK = "-hb", "hostblock"
# The -fmath=host rows (fmath_host_rows): `<row>-fmathhost`, from the markers patches/<family>/<patch>.fmath-host.
FMATH, FMATH_MARKER = "-fmathhost", ".fmath-host"
FMATH_CHECKS = ("exact", "trace", "nolibm")


def wasm_golden_patches(paths):
    """The patches with a patches/<family>/<patch>.wasm-golden marker, in the patches/ folder beside the row files'
    cases/: their wasm32 rows are judged against hvcc's emcc build (golden/hvcc-wasm32/<patch>.out)."""
    out = set()
    for d in {os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(p))), "patches") for p in paths}:
        out |= {os.path.basename(m)[:-len(".wasm-golden")] for m in glob.glob(os.path.join(d, "*", "*.wasm-golden"))}
    return out


def read(paths, derived=False):
    rows, errors = [], []
    for path in paths:
        group = None
        for n, line in enumerate(open(path), 1):
            line = line.rstrip("\n")
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            m = ROW.match(line)
            if m:
                targets, pre = m.group(1).split(), m.group(2).split()
                group = [(t, [f"{t}.out", *pre], []) for t in targets]
                rows.extend(group)
                continue
            m = CHECK.match(line)
            if m and group:
                for _, _, checks in group:
                    checks.append((m.group(1), shlex.split(m.group(2)), f"{path}:{n}"))
                continue
            errors.append(f"{path}:{n}: not a row or a check line: {line!r}")
    if derived:
        written = list(rows)
        rows.extend(derived_rows(written, wasm_golden_patches(paths)))
        rows.extend(host_block_rows(written, paths))
        rows.extend(fmath_host_rows(written, paths))
    return rows, errors


def derived_rows(rows, wasm_golden=()):
    """`wasm_golden`: the patches whose wasm32 row is judged against golden/hvcc-wasm32/<patch>.out, hvcc's emcc
    build, in place of the native golden (wasm_golden_patches)."""
    out = []
    for row, pre, checks in rows:
        patch = row[:-len("-hvcc")]
        native = f"golden/hvcc/{patch}.out"
        if not row.endswith("-hvcc") or native not in pre[1:]:
            continue
        where = checks[0][2] if checks else "?"
        wpre = [f"golden/hvcc-wasm32/{patch}.out" if p == native and patch in wasm_golden else p for p in pre[1:]]
        out.append((row + WASM32, [row + WASM32 + ".out", *wpre], list(checks)))
        out.append((row + THUMBV7EM, [row + THUMBV7EM + ".out"], [("link", [], where)]))
    return out


def patches_dir(paths):
    """The patches/ folder beside the row files' cases/."""
    return os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(paths[0]))), "patches") if paths else ""


def host_block_markers(paths):
    """-> {name: (path, [N...] or None when malformed)} of the markers patches/hostblock/<name>.host-blocks, each one line
    of host blocks (positive integers), `name` a row family (cases/<name>.mk) or a patch."""
    out = {}
    for m in sorted(glob.glob(os.path.join(patches_dir(paths), HOSTBLOCK, "*.host-blocks"))):
        words = open(m).read().split()
        ok = bool(words) and all(w.isdigit() and int(w) > 0 for w in words) and open(m).read().count("\n") <= 1
        out[os.path.basename(m)[: -len(".host-blocks")]] = (m, [int(w) for w in words] if ok else None)
    return out


def host_block_rows(rows, paths):
    """The `<row>-hb<N>` rows (HOSTBLOCK markers, host_block_markers): for a family marker, each libpd / pdlang row of
    cases/<family>.mk whose patch has no .events file; for a patch marker, each libpd / pdlang row of the patch. Each
    renders with the host calling in blocks of N frames and keeps its row's checks. Its golden is the row's own, or,
    for a patch with host events or an `adc~` box, Pd's buffered render at that host block:
    golden/libpd-hb<N>/<patch>.out (events, no input: computed ahead) or golden/libpd-hb<N>-in/<patch>.out (an
    `adc~`: 64 frames late; tests/oracle/libpd_render.c --host-block N [--in])."""
    markers = host_block_markers(paths)
    if not markers:
        return []
    pdir = patches_dir(paths)
    family = {os.path.splitext(os.path.basename(p))[0]: os.path.abspath(p) for p in paths}
    out = []
    for row, pre, checks in rows:
        patch, _, mode = row.rpartition("-")
        if mode not in ("libpd", "pdlang"):
            continue
        where = (checks[0][2] if checks else "?").rsplit(":", 1)[0]
        fam = os.path.splitext(os.path.basename(where))[0]
        found = glob.glob(os.path.join(pdir, "*", patch + ".pd"))
        stem = found[0][:-3] if found else ""
        events = bool(stem) and os.path.isfile(stem + ".events")
        blocks = None
        if patch in markers:
            blocks = markers[patch][1]
        elif fam in markers and family.get(fam) and not events:
            blocks = markers[fam][1]
        if not blocks:
            continue
        adc = bool(stem) and re.search(r"(^|[ ;])adc~[ ;\n]", open(found[0]).read()) is not None
        for n in blocks:
            if adc:
                gold = [f"golden/libpd-hb{n}-in/{patch}.out"]
            elif events:
                gold = [f"golden/libpd-hb{n}/{patch}.out"]
            else:
                gold = pre[1:]
            name = f"{row}{HB}{n}"
            out.append((name, [name + ".out", *gold], list(checks)))
    return out


def fmath_host_patches(paths):
    """The patches with a patches/<family>/<patch>.fmath-host marker, in the patches/ folder beside the row files'
    cases/."""
    pattern = os.path.join(patches_dir(paths), "*", "*" + FMATH_MARKER)
    return {os.path.basename(m)[: -len(FMATH_MARKER)] for m in glob.glob(pattern)} if paths else set()


def fmath_host_rows(rows, paths):
    """The `<row>-fmathhost` rows: each libpd / pdlang / hvcc row of a patch with a .fmath-host marker, built with
    -fmath=host and linked with the libm map, its one prerequisite the row's own output (not a golden) and its
    checks FMATH_CHECKS against it."""
    marked = fmath_host_patches(paths)
    out = []
    for row, _, checks in rows:
        patch, _, mode = row.rpartition("-")
        if mode not in ("libpd", "pdlang", "hvcc") or patch not in marked:
            continue
        where = checks[0][2] if checks else "?"
        name = row + FMATH
        out.append((name, [name + ".out", row + ".out"], [(c, [], where) for c in FMATH_CHECKS]))
    return out


def arg_goldens(checks):
    return [a for _, args, _ in checks for a in args if a.startswith("golden/") and a.endswith(".out")]


def goldens(rows):
    return sorted({p for _, pre, checks in rows for p in pre[1:] + arg_goldens(checks) if p.startswith("golden/")})


def matching(rows, patterns):
    pats = [p.replace("%", "*") for p in patterns.split()]
    return [r for r in rows if any(fnmatch.fnmatchcase(r[0], p) for p in pats)]


def make_rules(rows, others=()):
    """The derived rows as row-file text: `<row>: [<golden>]` and a `<check> $@ $^ [args]` line per check; then, for
    each row of `rows` and `others` whose checks name a golden (arg_goldens), `<row>: | <golden>...`."""
    lines = []
    for row, pre, checks in rows:
        lines.append(f"{row}:{''.join(' ' + p for p in pre[1:])}")
        lines.extend(f"\t{c} $@ $^{''.join(' ' + shlex.quote(a) for a in args)}" for c, args, _ in checks)
    for row, _, checks in [*others, *rows]:
        if arg_goldens(checks):
            lines.append(f"{row}: | {' '.join(sorted(set(arg_goldens(checks))))}")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    args = sys.argv[2:]
    match = None
    if args[:1] == ["--match"]:
        match, args = args[1], args[2:]
    rows, _ = read(args, derived=True)
    written = read(args)[0]
    if sys.argv[1] == "--derived-mk":
        rows = (derived_rows(written, wasm_golden_patches(args)) + host_block_rows(written, args)
                + fmath_host_rows(written, args))
    if match is not None:
        rows = matching(rows, match)
    if sys.argv[1] == "--host-blocks":
        print(" ".join(str(n) for n in sorted({n for _, b in host_block_markers(args).values() for n in b or []})))
    elif sys.argv[1] == "--rows":
        print(" ".join(r for r, _, _ in rows))
    elif sys.argv[1] == "--derived-mk":
        sys.stdout.write(make_rules(rows, written))
    else:
        print(" ".join(goldens(rows)))
