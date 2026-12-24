"""Reads the row files tests/cases/*.mk. A row is

    <patch>-<mode> [<patch>-<mode> ...]: [<golden.out>]
    <TAB><check> $@ $^ [args ...]
    ...

and applies its checks to each target. read() -> ([(target, [prerequisites], [(check, [args], file:line)])], errors);
the prerequisites start with <target>.out, which rules.mk adds. A line in no such form, or an argument line (below)
not in its form, is an error.

A row file also holds the arguments of its patches, one line each, `<NAME>.<key> := <value>` (ARGS), written only for
a patch that deviates from the default; make reads them as variables (rules.mk includes the row files) and
arguments(paths) -> ({NAME: {key: (value, file:line)}}, errors) returns them. A FAMILY_ARGS argument's key is a patch
or the file's own family (cases/<family>.mk: every patch of the file's rows; a patch's own value comes first):
- `RECEIVE_ALL.<name> := 1`: render.sh builds the patch with --host-receive-all although it has no host events;
- `WERROR.<name> := <warning>...`: render.sh builds the patch with -Werror=<warning> for each (a docs/CLI.md
  "Warnings" name);
- `HOST_MULT.<name> := <K>`: render.sh builds the patch with --host-block-multiple=<K> (the host's promise that every
  call's frame count is a multiple of K; the suite's host calls with 64 frames, or a host-block row's N);
- `COMPILE_ONLY.<name> := 1`: render.sh stops after the compile and its .log, so nothing is linked or run (a row
  whose checks judge only the compile: `compiles`, `refused`);
- `EXT_PATH.<patch> := <folder>`: the descriptor folder (relative to the suite's root, root_dir()) render.sh passes
  as --ext-path;
- `ORACLE_C.<patch> := <setup>=<source.c> ...`: the patch's libpd golden is rendered by an oracle with that C compiled
  and linked in, each setup function called before the patch opens (tests/oracle/libpd_c.c), its rows judged against
  golden/libpd-c/<patch>.out; render.sh links the same source for a setup the patch's build imports; the sources
  relative to the suite's root;
- `ORACLE_INC.<name> := <folder>...`: the include folders (relative to the suite's root) of the ORACLE_C sources'
  builds, `name` the file's own family or a patch;
- `ORACLE_SHARED.<patch> := <source.c>...`: the shared sources (relative to the suite's root; helpers the ORACLE_C
  classes call, defining no setup) of an ORACLE_C patch, compiled once into its oracle, render.sh's link of its classes
  and its EXT_LIB library;
- `ORACLE_ONLY.<patch> := <source.c>...`: sources (relative to the suite's root) of an ORACLE_C patch compiled into
  its oracle alone, never into pdlang's builds: the oracle's stand-in for what pdlang's externals runtime gives the
  classes (a `time` that reads 0, as the runtime's `pdlang_ext_time`);
- `WASM_GOLDEN.<patch> := 1`: hvcc's emcc build renders the patch otherwise than hvcc's native build (a libm result),
  so its wasm32 row is judged against golden/hvcc-wasm32<qualifiers>/<patch>.out, that emcc build's render;
- `FMATH_HOST.<patch> := <check>...`: the patch's rows also run built with -fmath=host (fmath_host_rows), with those
  checks;
- `HOST_BLOCKS.<name> := <N>...`: the host blocks of the `<row>-hb<N>` rows (host_block_rows), `name` the file's own
  family (every row of the file) or a patch of it;
- `HOST_ATOMS.<patch> := float`: render.sh builds the patch's rows with --host-atoms=float (a libpd / pdlang patch
  whose receivers take floats only, and a bang only as an `@hv_event` receiver);
- `HOST_PENDING.<patch> := <K>`: render.sh builds the patch's rows with --max-host-pending=<K> (the host messages
  pending at once; one past them is refused, a `!` event);
- `HOST_MAX_ATOMS.<patch> := <N>`: render.sh builds the patch's rows with --max-host-atoms=<N> (the most atoms of a
  host message; a message of more is refused, a `!` event);
- `HOST_HEAP.<patch> := <B>`: render.sh runs the patch's rows' host with --heap <B>: it places the ctx's blocks and
  gives pdlang_init_blocks a C externals heap of B bytes (a multiple of 16) in place of pdlang_init's
  pdlang_heap_size(); the object and the golden are the same;
- `HOST_SEND.<patch> := <name>[,<name>...]`: render.sh builds the patch's rows with --host-send=<names> and traces
  each host send (host.c --sends), and its libpd golden is rendered with libpd_render_hostsend --sends <names>
  (tests/oracle/libpd_hostsend.c: libpd binds the names, while the patch loads too, and traces each message to them in
  host.c's form);
- `HOST_GUI.<patch> := 1`: render.sh builds the patch's rows with -fhost-gui and links host.c's -fhost-gui build (its
  `.gui` events performed, each displayed value a trace line), and the rows are judged against
  golden/libpd-gui/<patch>.out, the GUI oracle's render (tests/oracle/libpd_gui.c);
- `HOST_MIDI.<patch> := 1`: render.sh runs the patch's rows' host with --sends (each host send, a MIDI output
  object's message among them, a trace line), and the rows are judged against golden/libpd-midi/<patch>.out, the
  MIDI oracle's render (tests/oracle/libpd_midi.c: libpd's MIDI output hooks print each message as that line);
- `ARM_CPU.<patch> := <cpu>`: the patch's hvcc-golden row also derives a thumbv7em row built and linked for that
  CPU (ARM_CPUS: `cortex-m7` -> `<patch>-hvcc-thumbv7em-m7`, derived_rows);
- `EXT_LIB.<patch> := 1`: the patch's pdlang row also derives the rows linked with the C externals library of
  externals/build.sh, one per target (ext_lib_rows);
- `EXT_LIB_TRACE_EXTRA.<patch> := <regex>`: an EXT_LIB patch whose `<row>-extlib` row's trace check is `trace-extra`
  with that regex in place of `trace`: the library build's posts its `-pdlang` row, whose classes allocate from libc,
  does not make (a message the externals runtime's heap cannot hold, dropped with one post); a check weaker than
  its row's, so deviations.tsv has a `<row>-extlib trace-extra` line (weakened_rows, validate.py);
- `EXT_LIB_WASM32_TOL.<patch> := ch<N>:<measure>=<value>...`: an EXT_LIB patch whose `<row>-extlib-wasm32` row's
  audio check is `tol` with those limits (tests/checks/tol) in place of `exact`: a class whose maths calls a libm or
  compiler-runtime function that wasi-libc and compiler-rt round otherwise than glibc and libgcc (`cexpf`,
  `__divsc3`); a check weaker than its row's, so deviations.tsv has a `<row>-extlib-wasm32 tol` line;
- `EXT_LIB_REFUSED.<patch> := <target> <text>`: an EXT_LIB patch whose class pdlang refuses on that target
  (EXT_LIB_REFUSE_TARGETS: `wasm32`, `thumbv7em`), so the target's derived row is a `refused` row holding the text
  in place of its other checks (ext_lib_refusals); the build links nothing, a check weaker than the row's, so
  deviations.tsv has a `<row>-extlib-<target> refused` line;
- `EXT_LIB_WASM32_STACK.<patch> := <bytes>`: render.sh links an EXT_LIB patch's `<row>-extlib-wasm32` module with a
  stack of that many bytes (`-Wl,-z,stack-size=`) in place of wasm-ld's default 64 KiB: a class whose frame that
  stack does not hold (`fiddle~`'s analysis); the checks are the same;
- `INEXACT.<patch> := <spec> <limit>... [<spec> <limit>...]`: the patch's rows also run built with each inexact
  spec (INEXACT_SPECS: `fprecision=single`, the row `<row>-fsingle`; `fmath=host`, `<row>-fmathowl`, linked with
  the OWL map; `fprecision=single+fmath=host`, `<row>-fsingleowl`), in the spec's modes (INEXACT_MODES), judged by
  the `tol` check against the row's own render with the limits that follow the spec, each
  `ch<N>:<measure>=<value>` (inexact_rows);
- `SOURCE.<patch> := <variable>/<file.pd>`: the patch is a file outside the repository, `<file.pd>` in the folder the
  environment variable (SOURCE_VARS) names, never copied into the tree; its rows take their name from `<patch>`, not
  from the file, so one file may be several patches (sources, link_sources).
The names derived.mk writes (GENERATED) are never written by hand.

An attribute that decides how an hvcc golden is rendered is part of its path (golden_dir):
golden/<base>[-sr<N>][-f<N>][-sends][-info]/<patch>.out, base `hvcc` or `hvcc-wasm32`, the qualifiers in that order:
`-sr<N>` a sample rate N other than SR, `-f<N>` a render of N frames other than FRAMES, `-sends` each host send
traced, `-info` the host-parameter descriptor written too (a `param-info` check). A libpd golden takes the first two,
golden/libpd[-sr<N>][-f<N>]/<patch>.out. The row line naming the golden is
the one place it is written; derived.mk gives the patch's row outputs the same values (make_vars).

derived_rows(rows) -> the rows no row file writes, which the suite derives from the hvcc-golden rows: each `<patch>-hvcc`
row judged against its patch's hvcc golden also runs as `<patch>-hvcc-wasm32` (pdlang's wasm32 build of the patch,
run under wasmtime, with the row's own checks against the same golden) and `<patch>-hvcc-thumbv7em` (pdlang's
thumbv7em build, linked with the suite's host, never run: the check `link`, and `fma` when the row has it, which on
thumbv7em reads the object; FMA_CHECK); a patch with an ARM_CPU argument also runs as `<patch>-hvcc-thumbv7em-m7`
(the thumbv7em build with `-mcpu=cortex-m7`, linked with the Cortex-M7's flags, never run: the checks `link` and
`decode cortex-m7`). Each derived row keeps the file:line
of the row it comes from. read(paths, derived=True) returns them after the rows of the files. A WASM_GOLDEN patch
(wasm_golden_patches) has its wasm32 row judged against its golden/hvcc-wasm32<qualifiers>/<patch>.out in place of
its native golden.

host_block_rows(rows, paths) -> the rows rendered with the host calling in blocks of N frames (tests/host.c --block
N), `<row>-hb<N>`, each with its row's checks but `fma`, for the HOST_BLOCKS arguments: a family's derives them from
each libpd / pdlang / hvcc row of cases/<family>.mk whose patch has no .events file, a patch's from each libpd /
pdlang / hvcc row of that patch. A row's golden is its own, or Pd's buffered render at that host block for a patch
with host events or an `adc~` box (golden/libpd-hb<N>[-in]/<patch>.out, see the function), which derives no hvcc row.
read(paths, derived=True) returns them after the derived wasm32 / thumbv7em rows.

fmath_host_rows(rows, paths) -> the rows built with -fmath=host, `<row>-fmathhost`, for each libpd / pdlang / hvcc row
of a FMATH_HOST patch: the row's build with every transcendental maths call made through the host's pdlang_* import,
linked with the libm map (examples/host-c/hostmath_libm.c, each import its libm function), judged against the row's
own render, `<row>.out`, by the argument's checks (`exact`, `trace`: byte for byte; `nolibm`: no transcendental libm
call left, a pdlang_* import for each the row's build makes). read(paths, derived=True) returns them after the
host-block rows.

ext_lib_rows(rows, paths) -> the rows linked with the C externals library (externals/build.sh native|wasm32|arm,
one libpdlang_ext.a per target of the classes alone, which rules.mk builds once a run; for a patch with an ORACLE_C
argument a library of those classes; no runtime library: the object carries the runtime), for the `<patch>-pdlang` row of each EXT_LIB patch:
`<row>-extlib`, the row's build for `-march=x86-64` linked with the native library, judged against the row's own
render, `exact` and `trace` (the library builds every class at -O2 with IEEE arithmetic, the row's render a class
libpd.a has with libpd.a's -O3 -ffast-math: one bit pattern for lrshift~ and choice, measured; bob~'s filter differs
in its last bits, so an EXT_LIB patch holds no bob~); `<row>-extlib-wasm32`, the wasm32 build linked with the wasm32 library and run under
wasmtime, judged `exact` and `trace` against `<row>-extlib.out` (native and wasm32 bit for bit; an
EXT_LIB_WASM32_TOL patch's `tol` with its limits in place of `exact`); and
`<row>-extlib-thumbv7em`, the thumbv7em build with the OWL device flags (`-fmath=host -fprecision=single`) linked
with the arm library and `-Wl,--gc-sections`, never run, the checks `link` and `header` (its `-emit-header` names the
library and each setup symbol, and the native build's header is C and C++); an EXT_LIB_REFUSED patch's row of the
refused target has the one check `refused` with the argument's text. read(paths, derived=True) returns them
after the -fmath=host rows. weakened_rows(rows, paths) -> the (row, check) pairs of the derived rows whose check is
weaker than their row's (an EXT_LIB_TRACE_EXTRA patch's `<row>-extlib` `trace-extra`, an EXT_LIB_WASM32_TOL
patch's `<row>-extlib-wasm32` `tol`, an EXT_LIB_REFUSED patch's refused row's `refused`), each needing a
deviations.tsv line of its own.

inexact_rows(rows, paths) -> the rows of the inexact builds (docs/DESIGN-inexact.md), for each row of an INEXACT
patch and each spec of its argument whose modes hold the row's (INEXACT_MODES: libpd and pdlang; hvcc too for
`fmath=host`): `<row><suffix>` (INEXACT_SPECS: `-fsingle`, the row's build with -fprecision=single; `-fmathowl`, with
-fmath=host linked with the OWL map; `-fsingleowl`, with both), its one prerequisite the row's own render,
`<row>.out`, and its check `tol` with the spec's limits (tests/checks/tol: SER, max absolute / relative error, cents,
spectrum, tests/checks/_tol.py), and for `-fmathowl` `nolibm` (INEXACT_CHECKS). An inexact build
cannot match Pd bit for bit, so it is held to how far it is from the default build, by limits written in its row file
and nowhere else. read(paths, derived=True) returns them last.

A check argument naming a golden (`golden/libpd/<patch>.out` or the patch's hvcc golden, after `$^`) is a second
golden of its row, the one that check compares with (`trace-differs` on a negative row): goldens() lists it with the
row's own, and the rules derived.mk holds give the row an order-only prerequisite on it (it is made before the
checks run, and stays out of `$^`). arg_goldens(checks) -> those arguments.

matching(rows, patterns) keeps the rows whose target matches one of the space-separated shell patterns in
`patterns` (fnmatch: `*`, `?`, `[...]`; make's `%` is read as `*`, so `p301%` and `p301*` are one pattern).

Command line (for rules.mk): cases.py --rows|--goldens|--derived-mk|--host-blocks [--match PATTERNS] FILE...: the
rows' targets (the derived rows' too), the goldens they name, the make text of the derived rows and the patches'
generated variables (rules.mk includes it), of the matching rows only with --match, or the host blocks the HOST_BLOCKS
arguments name. cases.py --link-sources FOLDER STAMPS FILE...: link_sources, then the SOURCE patches whose file is
missing; --missing-rows [--match PATTERNS] FILE...: the rows of those patches; --missing-results RESULTS
[--match PATTERNS] FILE...: a FAIL naming the variable for each check of those rows.
"""
import fnmatch
import glob
import os
import re
import shlex
import sys

ROW = re.compile(r"^([^#\s:][^:]*):((?:\s+\S+)*)\s*$")
CHECK = re.compile(r"^\t(\S+) \$@ \$\^(.*)$")
# An argument line, `<NAME>.<key> := <value>` (any NAME: one not in ARGS is an error).
ARG = re.compile(r"^([A-Za-z_][A-Za-z0-9_]*)\.(\S+)\s*:=\s*(.*)$")
ARGS = ("RECEIVE_ALL", "EXT_PATH", "WASM_GOLDEN", "FMATH_HOST", "HOST_BLOCKS", "HOST_ATOMS", "HOST_PENDING",
        "HOST_MAX_ATOMS", "HOST_SEND", "HOST_GUI", "HOST_MIDI", "WERROR", "COMPILE_ONLY", "ARM_CPU", "EXT_LIB",
        "INEXACT", "ORACLE_C", "ORACLE_INC", "ORACLE_SHARED", "ORACLE_ONLY", "HOST_MULT", "HOST_HEAP", "EXT_LIB_TRACE_EXTRA",
        "EXT_LIB_WASM32_TOL", "EXT_LIB_REFUSED", "EXT_LIB_WASM32_STACK", "SOURCE")
# The variables a SOURCE argument may name (ci/container.sh mounts each one's folder), and the argument's form.
SOURCE_VARS = ("PDLANG_FM_SRC", "PDLANG_PLIB_SRC")
SOURCE_ITEM = re.compile(r"^([A-Za-z_][A-Za-z0-9_]*)/([^$\\]+\.pd)$")
# The arguments whose key may be the row file's own family (every patch of its rows) as well as a patch.
FAMILY_ARGS = ("RECEIVE_ALL", "HOST_BLOCKS", "WERROR", "COMPILE_ONLY", "ORACLE_INC", "HOST_MULT")
# The linked-C oracle's golden of an ORACLE_C patch's libpd / pdlang rows.
C_GOLDEN = re.compile(r"^golden/libpd-c/([^/]+)\.out$")
# An ORACLE_C item, `<setup>=<source.c>`.
ORACLE_ITEM = re.compile(r"^([A-Za-z_][A-Za-z0-9_]*)=(\S+)$")
# The GUI oracle's golden of a HOST_GUI patch's libpd / pdlang rows.
GUI_GOLDEN = re.compile(r"^golden/libpd-gui/([^/]+)\.out$")
# The MIDI oracle's golden of a HOST_MIDI patch's libpd / pdlang rows.
MIDI_GOLDEN = re.compile(r"^golden/libpd-midi/([^/]+)\.out$")
# The per-patch variables derived.mk writes (make_vars), taken from the qualifiers of the patch's goldens.
GENERATED = ("SR", "FRAMES", "HOST_SENDS", "PARAM_INFO", "HVCC_GOLDEN", "LIBPD_GOLDEN", "SOURCE_FAMILY")
# The check whose patches' builds also write their IR (fma_patches) and whose thumbv7em rows keep it (derived_rows).
FMA_CHECK = "fma"
# rules.mk's SR and FRAMES: a golden's -sr<N> / -f<N> qualifier names another value.
SR, FRAMES = 48000, 48128
# An hvcc or libpd golden's path (golden_dir).
GOLDEN = re.compile(r"^golden/(hvcc-wasm32|hvcc|libpd)((?:-sr([0-9]+))?(?:-f([0-9]+))?(-sends)?(-info)?)/([^/]+)\.out$")
# The derived rows' suffixes, after the -hvcc of the row they come from.
WASM32, THUMBV7EM = "-wasm32", "-thumbv7em"
# The ARM_CPU values (a CPU rules.mk has link flags for) and the suffix each adds to the thumbv7em row's: the
# `<patch>-hvcc-thumbv7em-m7` row (derived_rows).
ARM_CPUS = {"cortex-m7": "-m7"}
# The check of an ARM_CPU row: every instruction of its object decodes for that CPU (tests/checks/decode).
DECODE_CHECK = "decode"
# The host-block rows (host_block_rows): `<row>-hb<N>`, from the HOST_BLOCKS arguments.
HB = "-hb"
# The -fmath=host rows (fmath_host_rows): `<row>-fmathhost`, from the FMATH_HOST arguments.
FMATH = "-fmathhost"
# The C externals library rows (ext_lib_rows): `<row>-extlib`, `<row>-extlib-wasm32`, `<row>-extlib-thumbv7em`, from
# the EXT_LIB arguments, and the thumbv7em one's check beside `link`.
EXTLIB = "-extlib"
HEADER_CHECK = "header"
# The targets an EXT_LIB_REFUSED argument may name, each the suffix of its derived row after `-extlib`: the native
# build is the `-pdlang` row's own, which renders, so it is never refused.
EXT_LIB_REFUSE_TARGETS = {"wasm32": WASM32, "thumbv7em": THUMBV7EM}
REFUSED_CHECK = "refused"
# The inexact builds' rows (inexact_rows): each spec an INEXACT argument may name and the suffix of its row, the
# modes whose rows derive it (INEXACT_MODES: -fprecision=single changes a pd mode's build only, hvcc mode's maths
# being binary32 already) and the checks beside `tol` (INEXACT_CHECKS: an -fmath=host build's `nolibm`, a pdlang_*
# import for each maths call of the row's build and no libm call left); the check that judges each, and its limit,
# `ch<N>:<measure>=<value>` (tests/checks/tol). The `fmath=host` specs' rows link the OWL map (rules.mk OWL_HOSTMATH).
INEXACT_SPECS = {"fprecision=single": "-fsingle", "fmath=host": "-fmathowl",
                 "fprecision=single+fmath=host": "-fsingleowl"}
INEXACT_MODES = {"fprecision=single": ("libpd", "pdlang"), "fmath=host": ("libpd", "pdlang", "hvcc"),
                 "fprecision=single+fmath=host": ("libpd", "pdlang")}
INEXACT_CHECKS = {"fmath=host": ("nolibm",)}
TOL_CHECK = "tol"
TOL_LIMIT = re.compile(r"^ch([01]):([a-z_]+)=(\S+)$")


def golden_dir(g):
    """-> (base, qualifiers, sr, frames, sends, info, patch) of an hvcc or libpd golden path `g` (GOLDEN: base `hvcc`,
    `hvcc-wasm32` or `libpd`, qualifiers the rest of the folder's name, sr / frames None when the qualifier is absent,
    sends / info booleans, never set for libpd), or None for any other path."""
    m = GOLDEN.match(g)
    if not m or (m.group(1) == "libpd" and (m.group(5) or m.group(6))):
        return None
    return (m.group(1), m.group(2), int(m.group(3)) if m.group(3) else None,
            int(m.group(4)) if m.group(4) else None, bool(m.group(5)), bool(m.group(6)), m.group(7))


def hvcc_golden(g, patch):
    """-> the qualifiers of `g` when it is `patch`'s native hvcc golden (golden/hvcc<qualifiers>/<patch>.out), else
    None."""
    d = golden_dir(g)
    return d[1] if d and d[0] == "hvcc" and d[6] == patch else None


def libpd_golden(g, patch):
    """-> the qualifiers of `g` when it is `patch`'s libpd golden (golden/libpd[-sr<N>][-f<N>]/<patch>.out), else
    None."""
    d = golden_dir(g)
    return d[1] if d and d[0] == "libpd" and d[6] == patch else None


_PARSED = {}


def _parse(paths):
    """-> (rows, args, errors) of the row files `paths`, read once per process (a copy of the lists each call)."""
    key = tuple(os.path.abspath(p) for p in paths)
    if key not in _PARSED:
        _PARSED[key] = _parse_files(paths)
    rows, args, errors = _PARSED[key]
    return list(rows), args, list(errors)


def _parse_files(paths):
    rows, args, errors = [], {n: {} for n in ARGS}, []
    for path in paths:
        group = None
        for n, line in enumerate(open(path), 1):
            line = line.rstrip("\n")
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            m = ARG.match(line)
            if m:
                name, key, value = m.group(1), m.group(2), m.group(3).strip()
                where = f"{path}:{n}"
                if name in GENERATED:
                    errors.append(f"{where}: {name}.{key} is written by derived.mk from the patch's goldens' "
                                  f"qualifiers, never by hand: {line!r}")
                elif name not in ARGS:
                    errors.append(f"{where}: {name}.{key}: not an argument ({', '.join(ARGS)}): {line!r}")
                elif "#" in value:
                    errors.append(f"{where}: {name}.{key}: a comment on an argument line (make keeps the spaces "
                                  f"before it in the value): {line!r}")
                elif key in args[name]:
                    errors.append(f"{where}: {name}.{key}: written twice (also {args[name][key][1]})")
                else:
                    args[name][key] = (value, where)
                group = None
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
            errors.append(f"{path}:{n}: not a row, a check or an argument line: {line!r}")
    return rows, args, errors


def family_of(where):
    """The family of a row file, from a `file:line` place in it (cases/<family>.mk:<n> -> <family>)."""
    return os.path.splitext(os.path.basename(where.rsplit(":", 1)[0]))[0]


def arguments(paths):
    """-> ({NAME: {key: (value, file:line)}} for each NAME of ARGS, [error])."""
    _, args, errors = _parse(paths)
    return args, errors


def read(paths, derived=False):
    rows, _, errors = _parse(paths)
    if derived:
        rows.extend(all_derived(rows, paths))
    return rows, errors


def all_derived(rows, paths):
    """Every row the suite derives from the written `rows`, in read()'s order."""
    return (derived_rows(rows, wasm_golden_patches(paths), arm_cpus(paths)) + host_block_rows(rows, paths)
            + fmath_host_rows(rows, paths) + ext_lib_rows(rows, paths) + inexact_rows(rows, paths))


def wasm_golden_patches(paths):
    """The WASM_GOLDEN patches: their wasm32 rows are judged against hvcc's emcc build
    (golden/hvcc-wasm32<qualifiers>/<patch>.out)."""
    return set(arguments(paths)[0]["WASM_GOLDEN"])


def arm_cpus(paths):
    """-> {patch: cpu} of the ARM_CPU arguments (their values as written; validate.py holds them to ARM_CPUS)."""
    return {p: v for p, (v, _) in arguments(paths)[0]["ARM_CPU"].items()}


def derived_rows(rows, wasm_golden=(), cpus=None):
    """`wasm_golden`: the patches whose wasm32 row is judged against golden/hvcc-wasm32<qualifiers>/<patch>.out,
    hvcc's emcc build, in place of the native golden (wasm_golden_patches). `cpus` ({patch: cpu}, arm_cpus): a patch
    of an ARM_CPU argument also has `<patch>-hvcc-thumbv7em<ARM_CPUS[cpu]>`, its thumbv7em build for that CPU
    (`-mcpu=<cpu>`, linked with the CPU's flags, never run), with the checks `link` and `decode <cpu>`."""
    cpus = cpus or {}
    out = []
    for row, pre, checks in rows:
        patch = row[:-len("-hvcc")]
        if not row.endswith("-hvcc"):
            continue
        native = next((p for p in pre[1:] if hvcc_golden(p, patch) is not None), None)
        if native is None:
            continue
        where = checks[0][2] if checks else "?"
        wasm = f"golden/hvcc-wasm32{hvcc_golden(native, patch)}/{patch}.out"
        wpre = [wasm if p == native and patch in wasm_golden else p for p in pre[1:]]
        out.append((row + WASM32, [row + WASM32 + ".out", *wpre], list(checks)))
        arm = [("link", [], where)] + [(c, [], w) for c, _, w in checks if c == FMA_CHECK]
        out.append((row + THUMBV7EM, [row + THUMBV7EM + ".out"], arm))
        cpu = cpus.get(patch)
        if cpu in ARM_CPUS:
            name = row + THUMBV7EM + ARM_CPUS[cpu]
            out.append((name, [name + ".out"], [("link", [], where), (DECODE_CHECK, [cpu], where)]))
    return out


def fma_patches(rows):
    """The patches with a row that has the `fma` check: render.sh writes their builds' IR (IR_FACTS) and their rows
    wait for hvcc's facts of their C (rules.mk's golden/hvcc/<patch>.fma)."""
    return sorted({r.split("-hvcc", 1)[0] for r, _, checks in rows if any(c == FMA_CHECK for c, _, _ in checks)})


def patches_dir(paths):
    """The suite's patches folder: PATCHES_DIR from the environment (rules.mk exports its location variable), else
    the patches/ folder beside the row files' cases/."""
    if os.environ.get("PATCHES_DIR"):
        return os.path.abspath(os.environ["PATCHES_DIR"])
    return os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(paths[0]))), "patches") if paths else ""


_PATCH_FILES = {}


def patch_files(pdir):
    """-> {patch: [path, ...]}: each `<pdir>/*/<patch>.pd`, in glob's order, from one listing of the folders, kept
    for the process (a glob per row over the family folders takes about 10 s over the suite's rows)."""
    if pdir not in _PATCH_FILES:
        index = {}
        for path in glob.glob(os.path.join(pdir, "*", "*.pd")):
            index.setdefault(os.path.basename(path)[:-3], []).append(path)
        _PATCH_FILES[pdir] = index
    return _PATCH_FILES[pdir]


def source_item(value):
    """-> (variable, file) of a SOURCE value, or None when it is not `<variable>/<file.pd>`: the variable one of
    SOURCE_VARS, the file a path inside its folder, written the shortest way (no `..`, `.` or double slash)."""
    m = SOURCE_ITEM.match(value)
    if not m or m.group(1) not in SOURCE_VARS or m.group(2).startswith(("/", "../")) \
            or os.path.normpath(m.group(2)) != m.group(2):
        return None
    return m.group(1), m.group(2)


def sources(paths):
    """-> {patch: (path, why)} of the SOURCE arguments: the file's path and None, or None and why there is no file
    (the variable is unset, its folder has no such file, or the value is malformed)."""
    out = {}
    for patch, (value, _) in arguments(paths)[0]["SOURCE"].items():
        item = source_item(value)
        if item is None:
            out[patch] = (None, f"SOURCE.{patch} := {value}: not <variable>/<file.pd>, the variable one of "
                                f"{', '.join(SOURCE_VARS)}")
            continue
        var, name = item
        folder = os.environ.get(var)
        path = os.path.join(os.path.abspath(folder), name) if folder else ""
        if not folder:
            out[patch] = (None, f"{var} is unset: set it to the folder that holds {name}, the patch of {patch}")
        elif not os.path.isfile(path):
            out[patch] = (None, f"{var} names a folder without {name}, the patch of {patch}")
        else:
            out[patch] = (path, None)
    return out


def _write_changed(path, text):
    """Write `text` to `path` unless it holds it already: the file's time moves only with its content."""
    if os.path.isfile(path) and open(path).read() == text:
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


def link_sources(paths, folder, stamps):
    """Makes `<folder>/<patch>/` for each SOURCE patch: a link to every entry of its file's folder, so its
    abstractions are beside it, and `<patch>.pd`, the link to the file itself. `<folder>/<patch>.links` lists the
    links (or why there are none), and `<stamps>/<patch>.args` holds the argument's value: each is rewritten only
    when it changes, so what depends on it is made again then and only then. -> the patches whose file is missing."""
    values = arguments(paths)[0]["SOURCE"]
    missing = []
    for patch, (path, why) in sorted(sources(paths).items()):
        want = {}
        if path is None:
            missing.append(patch)
        else:
            src = os.path.dirname(path)
            want = {n: os.path.join(src, n) for n in os.listdir(src) if not n.startswith(".")}
            want[patch + ".pd"] = path
        d = os.path.join(folder, patch)
        have = {n: os.readlink(os.path.join(d, n)) for n in os.listdir(d)} if os.path.isdir(d) else {}
        os.makedirs(d, exist_ok=True)
        for n in have:
            if want.get(n) != have[n]:
                os.unlink(os.path.join(d, n))
        for n in want:
            if have.get(n) != want[n]:
                os.symlink(want[n], os.path.join(d, n))
        _write_changed(d + ".links", why + "\n" if why else "".join(f"{n} -> {want[n]}\n" for n in sorted(want)))
        _write_changed(os.path.join(stamps, patch + ".args"), values[patch][0] + "\n")
    return missing


def missing_rows(paths):
    """-> [(row, why)] of the rows, derived ones too, of the SOURCE patches whose file is missing (sources)."""
    why = {p: w for p, (path, w) in sources(paths).items() if path is None}
    out = []
    for patch in sorted(why):
        own = [r for r in _parse(paths)[0] if r[0].rpartition("-")[0] == patch]
        out += [(r, why[patch]) for r in own + all_derived(own, paths)]
    return out


def root_dir():
    """The folder the arguments' relative paths (EXT_PATH, ORACLE_C, ORACLE_INC, ORACLE_SHARED, ORACLE_ONLY) are
    relative to: ROOT_DIR from the environment (rules.mk exports its location variable), else this repository's root."""
    return os.path.abspath(os.environ.get("ROOT_DIR") or
                           os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))


def oracle_items(value):
    """-> [(setup, source)] of an ORACLE_C value, or None when a word is not `<setup>=<source.c>` or there is none."""
    items = [ORACLE_ITEM.match(w) for w in value.split()]
    if not items or not all(items):
        return None
    return [(m.group(1), m.group(2)) for m in items]


def host_blocks(paths):
    """-> {name: (file:line, [N...] or None when malformed)} of the HOST_BLOCKS arguments, each a list of host blocks
    (positive integers), `name` the family of its file (cases/<name>.mk) or a patch."""
    out = {}
    for name, (value, where) in arguments(paths)[0]["HOST_BLOCKS"].items():
        words = value.split()
        ok = bool(words) and all(w.isdigit() and int(w) > 0 for w in words)
        out[name] = (where, [int(w) for w in words] if ok else None)
    return out


def host_block_rows(rows, paths):
    """The `<row>-hb<N>` rows (the HOST_BLOCKS arguments, host_blocks): for a family's, each libpd / pdlang / hvcc row
    of cases/<family>.mk whose patch has no .events file; for a patch's, each libpd / pdlang / hvcc row of the patch.
    Each renders with the host calling in blocks of N frames and keeps its row's checks but `fma`, which reads the
    build: that is the row's own, and its facts file is made for the written row only. Its golden is the row's own,
    or, for a patch with host events or an `adc~` box, Pd's buffered render at that host block:
    golden/libpd-hb<N>/<patch>.out (events, no input: computed ahead) or golden/libpd-hb<N>-in/<patch>.out (an
    `adc~`: 64 frames late; tests/oracle/libpd_render.c --host-block N [--in]). An hvcc row derives one only against
    its own hvcc golden: none for a row without one, nor for a patch with host events or an `adc~`, as hvcc's render
    has no other host block (events that all fall on a start of both blocks would have the same golden; they are not
    told apart here)."""
    blocks_of = host_blocks(paths)
    if not blocks_of:
        return []
    pdir = patches_dir(paths)
    outside = sources(paths)
    family = {os.path.splitext(os.path.basename(p))[0]: os.path.abspath(p) for p in paths}
    out = []
    for row, pre, checks in rows:
        patch, _, mode = row.rpartition("-")
        if mode not in ("libpd", "pdlang", "hvcc"):
            continue
        where = (checks[0][2] if checks else "?").rsplit(":", 1)[0]
        fam = os.path.splitext(os.path.basename(where))[0]
        if patch not in blocks_of and fam not in blocks_of:
            continue
        found = patch_files(pdir).get(patch, [])
        stem = found[0][:-3] if found else ""
        if patch in outside:
            stem = os.path.join(pdir, fam, patch)
            found = [outside[patch][0]] if outside[patch][0] else []
        events = bool(stem) and os.path.isfile(stem + ".events")
        blocks = None
        if patch in blocks_of:
            blocks = blocks_of[patch][1]
        elif fam in blocks_of and family.get(fam) and not events:
            blocks = blocks_of[fam][1]
        if not blocks:
            continue
        adc = bool(found) and re.search(r"(^|[ ;])adc~[ ;\n]", open(found[0]).read()) is not None
        if mode == "hvcc" and (adc or events or not any(g.startswith("golden/hvcc") for g in pre[1:])):
            continue
        for n in blocks:
            if adc:
                gold = [f"golden/libpd-hb{n}-in/{patch}.out"]
            elif events:
                gold = [f"golden/libpd-hb{n}/{patch}.out"]
            else:
                gold = pre[1:]
            name = f"{row}{HB}{n}"
            out.append((name, [name + ".out", *gold], [c for c in checks if c[0] != FMA_CHECK]))
    return out


def fmath_host_rows(rows, paths):
    """The `<row>-fmathhost` rows: each libpd / pdlang / hvcc row of a FMATH_HOST patch, built with -fmath=host and
    linked with the libm map, its one prerequisite the row's own output (not a golden) and its checks the argument's
    against it."""
    marked = {p: v.split() for p, (v, _) in arguments(paths)[0]["FMATH_HOST"].items()}
    out = []
    for row, _, checks in rows:
        patch, _, mode = row.rpartition("-")
        if mode not in ("libpd", "pdlang", "hvcc") or patch not in marked:
            continue
        where = checks[0][2] if checks else "?"
        name = row + FMATH
        out.append((name, [name + ".out", row + ".out"], [(c, [], where) for c in marked[patch]]))
    return out


def ext_lib_rows(rows, paths):
    """The C externals library rows of each EXT_LIB patch's `<patch>-pdlang` row: `<row>-extlib` (`exact`, `trace`
    against `<row>.out`; an EXT_LIB_TRACE_EXTRA patch's `trace-extra` with its regex), `<row>-extlib-wasm32`
    (`exact`, `trace` against `<row>-extlib.out`; an EXT_LIB_WASM32_TOL patch's `tol` with its limits in place of
    `exact`) and `<row>-extlib-thumbv7em` (`link`, `header`); an EXT_LIB_REFUSED patch's row of the refused target
    has `refused` with the argument's text in place of its checks."""
    args = arguments(paths)[0]
    marked, extra, tol = set(args["EXT_LIB"]), args["EXT_LIB_TRACE_EXTRA"], args["EXT_LIB_WASM32_TOL"]
    refused = {p: r for p, r in ext_lib_refusals(paths).items() if r[1]}
    out = []
    for row, _, checks in rows:
        patch, _, mode = row.rpartition("-")
        if mode != "pdlang" or patch not in marked:
            continue
        where = checks[0][2] if checks else "?"
        nat, wasm, arm = row + EXTLIB, row + EXTLIB + WASM32, row + EXTLIB + THUMBV7EM
        same = [("exact", [], where), ("trace", [], where)]
        nat_trace = ("trace-extra", [extra[patch][0]], extra[patch][1]) if patch in extra else same[1]
        out.append((nat, [nat + ".out", row + ".out"], [same[0], nat_trace]))
        wasm_audio = (TOL_CHECK, tol[patch][0].split(), tol[patch][1]) if patch in tol else same[0]
        derived = [(wasm, [wasm + ".out", nat + ".out"], [wasm_audio, same[1]]),
                   (arm, [arm + ".out"], [("link", [], where), (HEADER_CHECK, [], where)])]
        if patch in refused:
            where_r, target, text = refused[patch]
            name = row + EXTLIB + EXT_LIB_REFUSE_TARGETS[target]
            derived = [(r, [r + ".out"], [(REFUSED_CHECK, [text], where_r)]) if r == name else (r, pre, c)
                       for r, pre, c in derived]
        out.extend(derived)
    return out


def ext_lib_refusals(paths):
    """-> {patch: (file:line, target, text)} of the EXT_LIB_REFUSED arguments, the value's first word the target and
    the rest the refusal's text; target and text None when malformed (a target EXT_LIB_REFUSE_TARGETS lacks, or no
    text; validate.py names it)."""
    out = {}
    for patch, (value, where) in arguments(paths)[0]["EXT_LIB_REFUSED"].items():
        target, _, text = value.partition(" ")
        ok = target in EXT_LIB_REFUSE_TARGETS and text.strip()
        out[patch] = (where, target if ok else None, text.strip() if ok else None)
    return out


def weakened_rows(rows, paths):
    """-> {(derived row, check)}: the derived rows' checks weaker than the check of their row they stand in for, each
    of which needs a deviations.tsv line naming the derived row (validate.py): an EXT_LIB_TRACE_EXTRA patch's
    `<row>-extlib` `trace-extra` (its `-extlib-wasm32` row keeps `trace`, against the `-extlib` row's render), an
    EXT_LIB_WASM32_TOL patch's `<row>-extlib-wasm32` `tol` and an EXT_LIB_REFUSED patch's refused row's `refused`."""
    return {(r, c) for r, _, checks in ext_lib_rows(rows, paths) for c, _, _ in checks
            if c in ("trace-extra", TOL_CHECK, REFUSED_CHECK)}


def inexact_specs(paths):
    """-> {patch: (file:line, [(spec, [limit...])] or None when malformed)} of the INEXACT arguments: the value's
    words, each spec (a word that is no limit, TOL_LIMIT) followed by its limits. Malformed: an empty value, a value
    that starts with a limit, a spec INEXACT_SPECS lacks or named twice, or a spec with no limit."""
    out = {}
    for patch, (value, where) in arguments(paths)[0]["INEXACT"].items():
        specs = []
        for w in value.split():
            if TOL_LIMIT.match(w):
                if not specs:
                    specs = None
                    break
                specs[-1][1].append(w)
            elif w in INEXACT_SPECS and w not in [s for s, _ in specs]:
                specs.append((w, []))
            else:
                specs = None
                break
        if not specs or any(not lims for _, lims in specs):
            specs = None
        out[patch] = (where, specs)
    return out


def inexact_rows(rows, paths):
    """The `<row><suffix>` rows of each INEXACT patch's rows, one per spec of its argument (INEXACT_SPECS) whose
    modes (INEXACT_MODES) hold the row's, each judged by `tol` with the spec's limits against `<row>.out`, and by the
    spec's INEXACT_CHECKS. A malformed argument (inexact_specs: validate.py names it) derives none."""
    marked = {p: s for p, (_, s) in inexact_specs(paths).items() if s}
    out = []
    for row, _, checks in rows:
        patch, _, mode = row.rpartition("-")
        if patch not in marked:
            continue
        where = checks[0][2] if checks else "?"
        for spec, lims in marked[patch]:
            if mode not in INEXACT_MODES[spec]:
                continue
            name = row + INEXACT_SPECS[spec]
            more = [(c, [], where) for c in INEXACT_CHECKS.get(spec, ())]
            out.append((name, [name + ".out", row + ".out"], [(TOL_CHECK, list(lims), where)] + more))
    return out


def arg_goldens(checks):
    return [a for _, args, _ in checks for a in args if a.startswith("golden/") and a.endswith(".out")]


def goldens(rows):
    return sorted({p for _, pre, checks in rows for p in pre[1:] + arg_goldens(checks) if p.startswith("golden/")})


def matching(rows, patterns):
    pats = [p.replace("%", "*") for p in patterns.split()]
    return [r for r in rows if any(fnmatch.fnmatchcase(r[0], p) for p in pats)]


def qualified(rows):
    """-> {patch: qualifiers} of each patch with a golden whose folder carries qualifiers (golden_dir), from the
    goldens of `rows` (the first one found; validate.py holds each patch to one set)."""
    out = {}
    for _, pre, checks in rows:
        for g in pre[1:] + arg_goldens(checks):
            d = golden_dir(g)
            if d and d[1]:
                out.setdefault(d[6], d)
    return out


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


def make_vars(rows, paths):
    """The generated variables of `rows` (all the rows, derived ones too) as make text: for each patch whose
    golden is qualified (qualified()), `HVCC_GOLDEN.<patch>` (its native hvcc golden), `LIBPD_GOLDEN.<patch>` (its
    libpd golden at the same rate and length, when either is qualified) and the values its rows' renders
    take from the qualifiers, `SR.<patch>`, `FRAMES.<patch>`, `HOST_SENDS.<patch>` and `PARAM_INFO.<patch>` (each only
    when the qualifier is there); `SOURCE_FAMILY.<patch>`, the family of a SOURCE patch (the row file that names it);
    then `ARG_PATCHES`, the patches whose row outputs depend on their row file: those
    with an argument (their own, or a FAMILY_ARGS one of their row file's family), a derived host-block row or a
    qualified golden."""
    lines = []
    quals = qualified(rows)
    for patch, (_, q, sr, frames, sends, info, _) in sorted(quals.items()):
        lines.append(f"HVCC_GOLDEN.{patch} := golden/hvcc{q}/{patch}.out")
        pd_q = (f"-sr{sr}" if sr else "") + (f"-f{frames}" if frames else "")
        lines += [f"LIBPD_GOLDEN.{patch} := golden/libpd{pd_q}/{patch}.out"] if pd_q else []
        lines += [f"SR.{patch} := {sr}"] if sr else []
        lines += [f"FRAMES.{patch} := {frames}"] if frames else []
        lines += [f"HOST_SENDS.{patch} := 1"] if sends else []
        lines += [f"PARAM_INFO.{patch} := 1"] if info else []
    names = {r.rsplit("-", 1)[0] for r, _, _ in rows if r.rsplit("-", 1)[-1] in ("libpd", "pdlang", "hvcc")}
    args = arguments(paths)[0]
    lines += [f"SOURCE_FAMILY.{p} := {family_of(w)}" for p, (_, w) in sorted(args["SOURCE"].items())]
    with_args = {k for n in ARGS for k in args[n] if k in names}
    fams = {k for n in FAMILY_ARGS if n != "HOST_BLOCKS" for k, (_, w) in args[n].items() if k == family_of(w)}
    with_args |= {r.rsplit("-", 1)[0] for r, _, checks in rows
                  if r.rsplit("-", 1)[0] in names and checks and family_of(checks[0][2]) in fams}
    hb = {r[: r.rindex(HB)].rsplit("-", 1)[0] for r, _, _ in host_block_rows(rows, paths)}
    lines.append(f"ARG_PATCHES := {' '.join(sorted(with_args | hb | set(quals)))}")
    lines.append(f"FMA_PATCHES := {' '.join(fma_patches(rows))}")
    return "\n".join(lines) + "\n"


def rows_with_check(rows, check):
    """-> [(row, args, file:line)] of each check named `check` (a tests/checks/ name: `snr`, `trace`, ...) of `rows`,
    in row order; a row with that check twice gives two entries."""
    return [(row, args, where) for row, _, checks in rows for c, args, where in checks if c == check]


if __name__ == "__main__":
    args = sys.argv[2:]
    match = check = None
    if sys.argv[1] == "--rows-with-check":
        # --rows-with-check CHECK [--match PATTERNS] FILE...: each row (derived ones too) with check CHECK, one line
        # `<row><TAB><its args><TAB><file:line>`; exit 1 with a note when no row has it.
        if not args:
            sys.exit("usage: cases.py --rows-with-check CHECK [--match PATTERNS] cases/*.mk")
        check, args = args[0], args[1:]
    if sys.argv[1] == "--link-sources":
        print(" ".join(link_sources(args[2:], args[0], args[1])))
        sys.exit(0)
    results = None
    if sys.argv[1] == "--missing-results":
        results, args = args[0], args[1:]
    if args[:1] == ["--match"]:
        match, args = args[1], args[2:]
    if sys.argv[1] in ("--missing-rows", "--missing-results"):
        gone = {r[0]: (r, why) for r, why in missing_rows(args)}
        gone = [gone[r[0]] for r in (matching([r for r, _ in gone.values()], match) if match is not None
                                     else [r for r, _ in gone.values()])]
        if results is None:
            print(" ".join(r[0] for r, _ in gone))
        for (row, _, checks), why in gone if results is not None else []:
            os.makedirs(results, exist_ok=True)
            for c, _, _ in checks:
                with open(os.path.join(results, f"{row}.{c}"), "w") as f:
                    f.write(f"FAIL {why}\n")
        sys.exit(0)
    rows, _ = read(args, derived=True)
    written = read(args)[0]
    if sys.argv[1] == "--derived-mk":
        rows = all_derived(written, args)
    if match is not None:
        rows = matching(rows, match)
    if sys.argv[1] == "--host-blocks":
        print(" ".join(str(n) for n in sorted({n for _, b in host_blocks(args).values() for n in b or []})))
    elif sys.argv[1] == "--rows":
        print(" ".join(r for r, _, _ in rows))
    elif check is not None:
        found = rows_with_check(rows, check)
        for row, cargs, where in found:
            print(f"{row}\t{' '.join(shlex.quote(a) for a in cargs)}\t{where}")
        if not found:
            sys.exit(f"cases.py: no row has the check {check!r} (the checks: the files of tests/checks/)")
    elif sys.argv[1] == "--derived-mk":
        sys.stdout.write(make_rules(rows, written) + make_vars(written + rows, args))
    else:
        print(" ".join(goldens(rows)))
