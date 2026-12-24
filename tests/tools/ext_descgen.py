#!/usr/bin/env python3
"""Descriptor generator for Pd externals (docs/DESIGN-externals.md section 1.4).

The generator runs an external's own C through the externals runtime (externals/extrt/extrt.c, built with -DEXTRT_DESCRIBE)
under a host driver (tests/tools/ext_descgen_driver.c): setup, then the constructor for each creation-argument vector, then
`dsp` and a 16-tick audio probe (zero, noise, ramp) with allocation tracing, and writes the descriptor
externals/descriptors/<class>.desc. `--check` creates each described class in the image's real libpd and compares the
inlet and outlet counts and kinds with the descriptor.

  python3 tests/tools/ext_descgen.py --all [--out DIR]       regenerate the committed descriptors (default: in the tree)
  python3 tests/tools/ext_descgen.py --check [--desc-dir D]  cross-check descriptors against libpd (inside the CI image)
  python3 tests/tools/ext_descgen.py --class NAME --setup FN --src FILE.c [--inc DIR]... [--shared FILE.c]... [--args "1 2"]...
                                                         describe an unseen external; the descriptor goes to stdout
                                                         (the bring-your-own path)
  python3 tests/tools/ext_descgen.py --manifest FILE --out DIR
                                                         the bring-your-own path for a whole externals library: every
                                                         class row of a library manifest (`read_manifest`), its
                                                         descriptor written to DIR/<class>.desc
  python3 tests/tools/ext_descgen.py --check --manifest FILE --desc-dir D
                                                         the libpd cross-check of a library manifest's classes
  python3 tests/tools/ext_descgen.py --survey --manifest FILE --desc-dir D
                                                         the creation-value lets survey (`survey`): each described class
                                                         at 0 to 5 float creation atoms and at a set of values in each,
                                                         one line per class whose lets at a shape pdlang does not refuse
                                                         are not the descriptor's (a crash named), then a summary line
  python3 tests/tools/ext_descgen.py --shapes 'bonk~'        the lets and the heap of a core class whose shape the compiler
                                                         computes, at each vector of its table
                                                         (crates/pdlang-control/testdata/extbonk/shapes.tsv is this output)

A class that calls a function the runtime does not define (GUI, files, threads, named state, stdio, the wall clock but
`time`) is refused: `externals: <class>: refused: calls <symbol>` on stderr and exit 1; so is one that calls a helper of
a shared source (`--shared`, a manifest's `shared` lines) which calls such a function (`refusal_symbol`). Scratch is
$SCRATCH_DIR.
"""
import argparse
import hashlib
import math
import os
import re
import shutil
import struct
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXT = os.path.join(ROOT, "externals")
EXTRT = os.path.join(EXT, "extrt", "extrt.c")
INCLUDE = os.path.join(EXT, "include")
DRIVER = os.path.join(ROOT, "tests", "tools", "ext_descgen_driver.c")
POOL_DIR = os.path.join(EXT, "descriptors")
PD_COMMIT = "f009fd8d"
LIBPD = "/opt/libpd"

# The core's classes, Pd's extra/ externals the compiler embeds (crates/pdlang-control/src/control/ext.rs `DESCRIPTORS`):
# setup symbol, vendored source, upstream path, licence, the creation-argument vectors probed, the audited message-time
# heap cap, whether the image's libpd already holds the class, and the kind a library manifest gives a class
# (`MANIFEST_KINDS` below). Another library's classes come from its own manifest (`--manifest`, `read_manifest`).
MANIFEST = {
    "lrshift~": dict(setup="lrshift_tilde_setup", src="src/pd/lrshift~.c", up="extra/lrshift~/lrshift~.c", lib="pd-extra",
                     commit=PD_COMMIT, licence="BSD-3", vectors=["0", "3", "-5"], heap_msg=0, in_libpd=True, kind="signal"),
    "bob~": dict(setup="bob_tilde_setup", src="src/pd/bob~.c", up="extra/bob~/bob~.c", lib="pd-extra",
                 commit=PD_COMMIT, licence="BSD-3", vectors=[""], heap_msg=0, in_libpd=True, kind="signal"),
    "choice": dict(setup="choice_setup", src="src/pd/choice.c", up="extra/choice/choice.c", lib="pd-extra",
                   commit=PD_COMMIT, licence="BSD-3 + MSP permission notice", vectors=["0", "1"], heap_msg=16384, in_libpd=True,
                   kind="control"),
    "loop~": dict(setup="loop_tilde_setup", src="src/pd/loop~.c", up="extra/loop~/loop~.c", lib="pd-extra",
                  commit=PD_COMMIT, licence="BSD-3", vectors=[""], heap_msg=0, in_libpd=True, kind="signal"),
    # its C resizes a getbytes block by a size it did not take (getbytes_header), reads a table only in its `list`
    # method, and calls Pd's FFT (the core's shared fft.c, whose tables the driver gives: `measure_fft`)
    "sigmund~": dict(setup="sigmund_tilde_setup", src="src/pd/sigmund~.c", up="extra/sigmund~/sigmund~.c", lib="pd-extra",
                     commit=PD_COMMIT, licence="BSD-3", vectors=["", "pitch env"], heap_msg=0, in_libpd=True, kind="signal",
                     shared=["src/pd/fft.c"], getbytes_header=True, tables_method="list",
                     ctorflag=[("-npts", ["128", "512", "1024", "2048", "4096", "16384"])],
                     # its creation words, each an outlet of its own (sigmund_new); `-t` analyses only a table its
                     # `list` method names, and `spectrum`'s outlet (made with no selector) sends a list of 48 atoms an
                     # octave of the analysis size, past the 64 atoms of one outlet message
                     words=["pitch", "env", "note", "notes", "quality", "evenness", "peaks", "tracks"],
                     refused_words=["-t", "spectrum"]),
    # calls Pd's FFT (the core's shared fft.c), its first creation atom the analysis size (128 to 8192 points; Pd posts
    # an error and takes 1024 outside them); the vectors are of its default outlets (no peaks outlet, one pitch list);
    # its fourth atom is the peaks it puts out, an 8-byte record each, truncated and clipped to 0..100 (sigfiddle_doinit)
    "fiddle~": dict(setup="fiddle_tilde_setup", src="src/pd/fiddle~.c", up="extra/fiddle~/fiddle~.c", lib="pd-extra",
                    commit=PD_COMMIT, licence="BSD-3", vectors=["", "128", "2048", "8192"], heap_msg=0, in_libpd=True,
                    kind="signal", shared=["src/pd/fft.c"], heap_shape=[(3, 0, 100)]),
    # built through pdlang's wrapper (src), which includes the vendored file (vendored, whose sha256 the library line
    # names) with its file calls renamed to stubs; its filter-bank free takes half the bytes it took (getbytes_header);
    # `-hop` moves neither the lets nor the heap. Its other flags move both together, by a rule the compiler holds
    # (ext.rs `bonk_shape`) and no line of the descriptor; `shapes` are the vectors that rule is checked at (`--shapes`)
    "bonk~": dict(setup="bonk_tilde_setup", src="src/pd/bonk~_nofile.c", vendored="src/pd/bonk~.c",
                  up="extra/bonk~/bonk~.c", lib="pd-extra", commit=PD_COMMIT, licence="BSD-3", vectors=["", "-hop 64"],
                  heap_msg=0, in_libpd=True, kind="signal", getbytes_header=True,
                  shapes=["", "-hop 64", "-spew 1", "-npts 64", "-npts 1024", "-npts 4096", "-nsigs 2", "-nsigs 8",
                          "-nfilters 1", "-nfilters 30", "-nfilters 64", "-halftones 3",
                          "-npts 512 -hop 128 -nfilters 20", "-npts 700 -nfilters 40 -halftones 2 -overlap 2",
                          "-npts 2048 -nsigs 3 -nfilters 50 -halftones 1.3 -firstbin 5 -minbandwidth 4",
                          "-npts 2048 -hop 256 -nsigs 3 -nfilters 50 -halftones 1.3 -firstbin 5 -minbandwidth 4 "
                          "-overlap 1.5",
                          "-npts 4096 -nfilters 64 -halftones 1 -overlap 3 -firstbin 0.7",
                          "-npts 100 -nfilters 64 -halftones 12",
                          "-npts 256 -minbandwidth 0.1 -firstbin 9.5 -halftones 0.5",
                          # the clips, a repeated flag and a fraction, then the old form (hop, signal inputs)
                          "-nsigs 12 -halftones 0 -overlap 0 -firstbin 0", "-nsigs 0 -halftones 20",
                          "-nsigs 3 -nsigs 1 -nfilters 11.9", "128", "128 2", "64 3 -npts 512"]),
    # reads two tables only in its `list` method, which names them (`<points> <real> <imaginary> <peaks>`); its one
    # creation float is the most peaks it reports (100 below 1), four vectors of that many floats
    "pique": dict(setup="pique_setup", src="src/pd/pique.c", up="extra/pique/pique.c", lib="pd-extra",
                  commit=PD_COMMIT, licence="MSP permission notice", vectors=["", "10", "1", "2"], heap_msg=0,
                  in_libpd=True, kind="control", tables_method="list"),
}

# Undefined symbols an external may have besides the runtime's own: libc string and math functions, formatting into a
# buffer, and compiler runtime (malloc and its kin are the runtime's: ALLOC_FLAGS). Everything else (strdup, printf, fopen,
# pthread_*, gettimeofday ...) is a refusal cause (`time` is the runtime's: ALLOC_FLAGS).
ALLOWED = set("""memcpy memmove memset memcmp memchr strlen strcmp strncmp strcpy strncpy strcat strncat strchr strrchr strstr
abs labs atoi atof strtod strtol strtoul qsort snprintf sprintf vsnprintf sin cos tan asin acos atan atan2 sinh cosh tanh
exp exp2 expm1 log log2 log10 log1p pow sqrt cbrt fabs floor ceil round trunc fmod hypot ldexp frexp modf rint lround
sinf cosf tanf asinf acosf atanf atan2f sinhf coshf tanhf asinh acosh atanh asinhf acoshf atanhf expf exp2f logf log2f log10f powf sqrtf cbrtf fabsf floorf ceilf
roundf truncf fmodf hypotf ldexpf frexpf modff rintf sincos sincosf fmax fmaxf fmin fminf remainder remainderf cexpf
__divsc3 __mulsc3 __stack_chk_fail __stack_chk_guard _GLOBAL_OFFSET_TABLE_
__indirect_function_table __stack_pointer __memory_base __table_base __gnu_Unwind_Find_exidx""".split())
ALLOWED_PREFIX = ("__aeabi_", "__sprintf_chk", "__snprintf_chk", "__vsnprintf_chk", "__memcpy_chk", "__memset_chk",
                  "__strcpy_chk", "__isoc99_", "__builtin_", "__divdi3", "__udivdi3", "__moddi3", "__umoddi3", "__ctzdi2")


# libc's allocator in an external's source is the runtime's, served from its heap (extrt.c `pdlang_ext_malloc`), so the
# heap measurement counts its blocks, and so is `time`, which reads 0 (`pdlang_ext_time`: a class seeded from the clock
# draws the same numbers on every run); externals/build.sh compiles the library with the same flags (`allocflags`)
ALLOC_FLAGS = ["-Dmalloc=pdlang_ext_malloc", "-Dcalloc=pdlang_ext_calloc", "-Drealloc=pdlang_ext_realloc",
               "-Dfree=pdlang_ext_free", "-Dtime=pdlang_ext_time"] + [
    # `fprintf` is the runtime's, which drops the stream and posts the line (`pdlang_ext_eprintf`), so a class that
    # reports to `stderr` (ELSE's `buffer_bug`) references no stdio; with fortify off, glibc's inline `fprintf` (which
    # would call `__fprintf_chk` with the stream) is not defined
    "-U_FORTIFY_SOURCE", "-Dfprintf(f,...)=pdlang_ext_eprintf(__VA_ARGS__)"]
# The runtime's table calls (extrt.c "tables"): only a class a manifest names on a `tables` line may reach them, so every
# other class that names a Pd table stays refused for the first of them it calls, as when the runtime defined none
TABLE_SYMBOLS = frozenset(["garray_class", "garray_getfloatwords", "garray_npoints", "garray_usedindsp", "garray_redraw",
                           "pd_findbyclass"])
# a class a manifest names on a `getbytes-header` line (its C reallocs or frees a getbytes block) also gets the getbytes
# family that writes malloc's header (extrt.c `pdlang_ext_hdr_getbytes`), as externals/build.sh compiles it (`hdrflags`):
# its measured heap holds that header unit per live getbytes block
HDR_GETBYTES_FLAGS = ["-Dgetbytes=pdlang_ext_hdr_getbytes", "-Dgetzbytes=pdlang_ext_hdr_getzbytes",
                      "-Dfreebytes=pdlang_ext_hdr_freebytes", "-Dresizebytes=pdlang_ext_hdr_resizebytes"]


class Refused(Exception):
    pass


def sh(cmd, **kw):
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, **kw)


def scratch():
    d = os.environ.get("SCRATCH_DIR")
    if not d:
        sys.exit("ext_descgen: set SCRATCH_DIR")
    d = os.path.join(d, "ext_descgen")
    os.makedirs(d, exist_ok=True)
    return d


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def cc():
    return os.environ.get("CC", "cc")


def nm_tool():
    for n in ("llvm-nm", "nm"):
        if shutil.which(n):
            return n
    for p in ("/opt/llvm/bin/llvm-nm",):
        if os.path.exists(p):
            return p
    sys.exit("ext_descgen: no nm")


def nm(obj, flag):
    out = sh([nm_tool(), flag, obj]).stdout
    return [ln.split()[-1] for ln in out.splitlines() if ln.strip()]


# The method-table entries of one class the describe build holds (extrt.c `MAX_METHODS`): more than any described class adds
# (ELSE's pm6~ adds 66). The patch build sizes its table from the descriptors, so this bounds only what can be described: a
# setup past it posts METHOD_TABLE_FULL, and the class is refused (`probe_vector`) rather than described without its last
# methods.
DESCRIBE_METHODS = 256
METHOD_TABLE_FULL = "method table full"
# The instances one describe run creates: the driver's per-instance tables (`MAXI` in tests/tools/ext_descgen_driver.c) hold 16,
# the describe build's state (extrt.c `MAX_INST`) 128. `measure_sends` makes an instance per method and per float inlet no
# method takes, which a class of many methods takes past either, so it runs them in batches of this many; no class is
# refused for its count of methods.
DESCRIBE_INSTANCES = 16


def build_extrt(work):
    obj = os.path.join(work, "extrt_describe.o")
    r = sh([cc(), "-std=c99", "-O1", "-Wall", "-DEXTRT_DESCRIBE", "-DMAX_METHODS=%d" % DESCRIBE_METHODS, "-I" + INCLUDE, "-c",
            EXTRT, "-o", obj])
    if r.returncode:
        sys.exit("ext_descgen: externals runtime build failed\n" + r.stdout)
    return obj


def build_shared(srcs, incs, work):
    """The objects of a library's shared sources (a manifest's `shared` lines), each compiled once as a class is, with
    every function and datum in a section of its own (-ffunction-sections -fdata-sections), so that `refusal_symbol`
    follows only the sections a class reaches and the driver's link (-Wl,--gc-sections) keeps only those. A shared source
    that does not compile stops the run."""
    objs = []
    for src in srcs:
        o = os.path.join(work, "shared_%s.o" % re.sub(r"[^A-Za-z0-9]", "_", os.path.basename(src)))
        r = sh([cc(), "-O1", "-w", "-DPD", "-ffunction-sections", "-fdata-sections"] + ALLOC_FLAGS + ["-I" + INCLUDE]
               + ["-I" + i for i in incs] + ["-c", src, "-o", o])
        if r.returncode:
            sys.exit("ext_descgen: shared source %s does not compile\n%s" % (src, r.stdout))
        objs.append(o)
    return objs


def obj_sections(obj):
    """An object's symbols and relocations by section (objdump): -> ({global symbol: section}, {local symbol: section},
    {section: [relocation targets]}); a target is a symbol or, for a reference to a static, its section's name."""
    glob, local = {}, {}
    for ln in sh(["objdump", "-t", obj]).stdout.splitlines():
        m = re.match(r"^[0-9a-f]+ (.{7}) (\S+)\s+[0-9a-f]+\s+(.+)$", ln)
        if not m or m.group(2) in ("*UND*", "*ABS*"):
            continue
        (local if m.group(1)[0] == "l" else glob)[m.group(3).split()[-1]] = m.group(2)
    relocs, sec = {}, None
    for ln in sh(["objdump", "-r", obj]).stdout.splitlines():
        m = re.match(r"^RELOCATION RECORDS FOR \[(.+)\]:$", ln)
        if m:
            sec = m.group(1)
            relocs[sec] = []
            continue
        f = ln.split()
        if sec and len(f) == 3 and re.fullmatch(r"[0-9a-f]+", f[0]):
            relocs[sec].append(re.sub(r"[+-]0x[0-9a-f]+$", "", f[2]))
    return glob, local, relocs


def refusal_symbol(ext_obj, extrt_obj, shared_objs=(), tables=False):
    """The first undefined symbol the external reaches that neither the runtime nor the allowed libc / libm defines, or None.
    A symbol a shared object defines is followed into its section, and from there through that section's relocations
    (the functions and statics it uses, depth first), so a class that calls a shared helper is refused for what that
    helper calls, and not for what the other functions of the shared source call. The runtime's TABLE_SYMBOLS count as
    defined only with `tables` (a manifest's `tables` class)."""
    defined = set(nm(extrt_obj, "--defined-only"))
    if not tables:
        defined -= TABLE_SYMBOLS
    shared = [(o,) + obj_sections(o) for o in shared_objs]
    seen = set()

    def ok(s):
        return s in defined or s in ALLOWED or s.startswith(ALLOWED_PREFIX)

    def visit(o, glob, local, relocs, sec):
        if (o, sec) in seen:
            return None
        seen.add((o, sec))
        for t in relocs.get(sec, []):
            if t in relocs or t.startswith("."):
                bad = visit(o, glob, local, relocs, t)
            elif t in local:
                bad = visit(o, glob, local, relocs, local[t])
            else:
                bad = follow(t)
            if bad:
                return bad
        return None

    def follow(s):
        if ok(s):
            return None
        for o, glob, local, relocs in shared:
            if s in glob:
                return visit(o, glob, local, relocs, glob[s])
        return s

    for s in nm(ext_obj, "-u"):
        bad = follow(s)
        if bad:
            return bad
    return None


def reached_symbols(ext_obj, shared_objs=()):
    """Every symbol the external's object leaves undefined, and every one the sections of the shared objects it reaches
    leave undefined (followed as `refusal_symbol` follows them): the functions the class may call."""
    shared = [(o,) + obj_sections(o) for o in shared_objs]
    seen, out = set(), set()

    def visit(o, glob, local, relocs, sec):
        if (o, sec) in seen:
            return
        seen.add((o, sec))
        for t in relocs.get(sec, []):
            if t in relocs or t.startswith("."):
                visit(o, glob, local, relocs, t)
            elif t in local:
                visit(o, glob, local, relocs, local[t])
            else:
                follow(t)

    def follow(s):
        if s in out:
            return
        out.add(s)
        for o, glob, local, relocs in shared:
            if s in glob:
                visit(o, glob, local, relocs, glob[s])

    for s in nm(ext_obj, "-u"):
        follow(s)
    return out


# A class that asks which of its inlets are connected walks its canvas's connections (g_canvas.h's `linetraverser_start`,
# as ELSE's and cyclone's "magic" does) and acts on the answer: it reads an unconnected signal inlet's scalar in place of
# its input, and may take a float there as an event (ELSE's sine~ resets its phase to it, then sets the scalar to NaN).
# The runtime answers from the inlet kinds the compiled patch passes, so each such inlet must reach it as `k` when no signal
# reaches it, its scalar the constructor's and a float into it a write of that scalar, as in Pd: every signal inlet of
# such a class is `<inlet>=ctor` (docs/DESIGN-externals.md 2.4).
CONNECTION_QUERY = "linetraverser_start"


def connection_scalars(inlets):
    """The `inlet_scalars` entries of a class that asks for its connections: `<k>=ctor` for each signal inlet k."""
    return ["%d=ctor" % k for k, t in enumerate(inlets) if t == "s"]


# A `tables` class is probed beside one table the driver's `setup` registers (extrt.c `pdlang_ext_table`), TABLE_PROBE
# of TABLE_PROBE_POINTS points holding 0, 1, 2 ..., and with one more creation vector, the table's name, so that the
# measurements see what the class does with a table it finds (`tabreader`'s float method sends a float only then).
TABLE_PROBE = "pdlang-probe"
TABLE_PROBE_POINTS = 64
TABLE_PROBE_SETUP = "pdlang_descgen_table_setup"


def table_probe(work):
    """The object of the probe table's setup (TABLE_PROBE_SETUP), compiled in `work`."""
    src = os.path.join(work, "table_probe.c")
    with open(src, "w") as f:
        f.write("int pdlang_ext_table(const char *name, const float *cells, int n);\n"
                "static float cells[%d];\n"
                "void %s(void);\n"
                "void %s(void)\n{\n    int k;\n    for (k = 0; k < %d; k++) cells[k] = (float)k;\n"
                "    pdlang_ext_table(\"%s\", cells, %d);\n}\n"
                % (TABLE_PROBE_POINTS, TABLE_PROBE_SETUP, TABLE_PROBE_SETUP, TABLE_PROBE_POINTS, TABLE_PROBE,
                   TABLE_PROBE_POINTS))
    obj = src[:-2] + ".o"
    r = sh([cc(), "-std=c99", "-O1", "-Wall", "-c", src, "-o", obj])
    if r.returncode:
        sys.exit("ext_descgen: the probe table's build failed\n" + r.stdout)
    return obj


# A class that reads a table only in a method (`tables <class> method <selector>`) is given two pairs of probe tables
# after each `setup` (the driver's `table`), as a compiled patch registers the tables a message names before the message
# runs: each pair the real and the imaginary half of the DFT of TABLE_PROBE_POINTS points of `cos(2 pi 5.3 n / N)`, and
# of `cos(2 pi 5.3 n / N) + 0.5 cos(2 pi 12 n / N + 0.7)` (one peak, two peaks), so that a message naming them makes the
# method send as it does on a patch's data. TABLE_PAIRS: {kind: ((name, cells), (name, cells))}; TABLE_NONE names none.
def _dft(x):
    n = len(x)
    re_ = [sum(x[t] * math.cos(2 * math.pi * k * t / n) for t in range(n)) for k in range(n)]
    im_ = [-sum(x[t] * math.sin(2 * math.pi * k * t / n) for t in range(n)) for k in range(n)]
    return re_, im_


def _probe_pair(tag, waves):
    n = TABLE_PROBE_POINTS
    x = [sum(a * math.cos(2 * math.pi * f * t / n + ph) for a, f, ph in waves) for t in range(n)]
    re_, im_ = _dft(x)
    return (("pdlang-probe-re%s" % tag, re_), ("pdlang-probe-im%s" % tag, im_))


TABLE_PAIRS = {"one": _probe_pair("1", [(1, 5.3, 0)]), "two": _probe_pair("", [(1, 5.3, 0), (0.5, 12, 0.7)])}
TABLE_NONE = "pdlang-probe-none"
# the most atoms of a message the search of a method's table atoms tries (`measure_table_atoms`)
TABLE_ATOMS_MOST = 6
# {driver executable: the `table` lines each of its scripts runs after `setup`}
PROBE_TABLES = {}
# {driver executable: (the selector of the method whose table atoms were measured, its `table_probe_messages`)}
TABLE_METHOD_PROBES = {}


def table_lines():
    """The driver's `table` lines of TABLE_PAIRS."""
    return ["table %s %s" % (nm, " ".join("%.9g" % v for v in cells))
            for pair in TABLE_PAIRS.values() for nm, cells in pair]


def table_message(sel, atoms):
    """The driver's line of a message `sel atoms` into inlet 0 of instance 0."""
    return ("msg 0 0 %s %s" % (sel, " ".join(atoms))).strip()


def table_call(exe, name, vec, sel, atoms):
    """The emit rows and the post rows of one `sel atoms` message into a fresh `name vec` given the probe tables."""
    rows = run_script(exe, ["reset 48000 64 0", "setup", "new %s %s" % (name, vec), "mark", table_message(sel, atoms)])
    after = rows[next((i for i, r in enumerate(rows) if r == ["mark"]), len(rows)) + 1:]
    return [r for r in after if r[0] == "emit"], [r for r in after if r[0] == "post"]


def table_call_heap(exe, name, vec, sel, atoms):
    """The runtime's allocator calls (`heap_calls`) one `sel atoms` message makes, on the probe tables: a block it
    takes and frees may come from the constructor's freed space, so the high-water mark need not move."""
    rows = run_script(exe, ["reset 48000 64 0", "setup", "new %s %s" % (name, vec), "describe 0",
                            table_message(sel, atoms), "describe 0"])
    starts = [i for i, r in enumerate(rows) if r[0] == "d" and r[1].startswith("class ")]
    calls = [int(describe_rows(rows[a:b])["heap_calls"]) for a, b in zip(starts, starts[1:] + [len(rows)])]
    return calls[-1] - calls[0] if len(calls) == 2 else 0


def table_atoms_message(n, places, pair, spec):
    """A message of `n` atoms with the names of the probe pair `pair` at the positions `places` (the real half first)
    and every other atom TABLE_PROBE_POINTS (a symbol `x` where a typed method takes one)."""
    out = ["x" if spec and spec[i] in "sS" else str(TABLE_PROBE_POINTS) for i in range(n)]
    for (nm, _), i in zip(TABLE_PAIRS[pair], places):
        out[i] = nm
    return out


def measure_table_atoms(exe, name, method, vec):
    """The atoms of the method `method` (a `methods` word) that name the tables it reads, measured on the probe tables:
    the first message, by its number of atoms (the method's own for a typed one, else 1 to TABLE_ATOMS_MOST), then by
    one name before two and by position, that sends something and posts nothing when it names the two-peak pair; of its
    names, those whose replacement by a name no table has stops the method sending. Returns (those positions, the
    message's atoms with `%re` / `%im` at them), or None when no message sends or the one found takes heap (sigmund~'s
    `list` takes a buffer of its analysis size): the `tables` line has no `atoms`, and the compiler refuses the method."""
    sel, _, spec = method.partition("(")
    spec = spec.rstrip(")")
    typed = bool(spec) and "g" not in spec
    for n in ([len(spec)] if typed else range(1, TABLE_ATOMS_MOST + 1)):
        free = [i for i in range(n) if not typed or spec[i] in "sS"]
        for k in (1, 2):
            for places in ([(i,) for i in free] if k == 1 else [(i, j) for i in free for j in free if i < j]):
                atoms = table_atoms_message(n, places, "two", spec if typed else "")
                emits, posts = table_call(exe, name, vec, sel, atoms)
                if not emits or posts:
                    continue
                read = [i for i in places
                        if not table_call(exe, name, vec, sel, atoms[:i] + [TABLE_NONE] + atoms[i + 1:])[0]]
                if not read:
                    continue
                grows = table_call_heap(exe, name, vec, sel, atoms)
                if grows:
                    # the descriptor's heap holds no message's blocks: such a message stays refused
                    print("externals: %s: tables: %s allocates (%d heap calls), so the `tables` line gives no `atoms`"
                          % (name, message_text(sel, atoms), grows), file=sys.stderr, flush=True)
                    return None
                tmpl = list(atoms)
                for i, tag in zip(places, ("%re", "%im")):
                    tmpl[i] = tag if i in read else tmpl[i]
                return read, tmpl
    return None


def table_probe_messages(tmpl):
    """The probe messages of a method whose table atoms were measured (`measure_table_atoms`'s template): the one-peak
    pair's (kind `short`) and the two-peak pair's (kind `long`), so a method whose count of messages follows the tables'
    cells is measured `unbounded`."""
    out = []
    for kind, pair in (("short", "one"), ("long", "two")):
        (re_name, _), (im_name, _) = TABLE_PAIRS[pair]
        out.append((kind, [re_name if a == "%re" else im_name if a == "%im" else a for a in tmpl]))
    return out


def probe_line(inst, inlet, text):
    """The driver's line for one probe message: into an inlet (`msg N INLET ...`), or with inlet None to the object itself
    (`call N ...`), as Pd's canvas sends `loadbang` to a box, which a class with no inlet (CLASS_NOINLET, ELSE's closebang)
    takes too."""
    if inlet is None:
        return "call %d %s" % (inst, text)
    return "msg %d %d %s" % (inst, inlet, text)


def compile_class(src, incs, obj, getbytes_header=False):
    """Compile an external's source to `obj` as `build_class` does; a source that does not compile is refused."""
    hdr = HDR_GETBYTES_FLAGS if getbytes_header else []
    r = sh([cc(), "-O1", "-w", "-DPD"] + ALLOC_FLAGS + hdr + ["-I" + INCLUDE] + ["-I" + i for i in incs] + ["-c", src, "-o", obj])
    if r.returncode:
        # the compiler's first error line: a failure inside an included header starts with `In file included from`
        lines = r.stdout.strip().splitlines() or ["?"]
        raise Refused("does not compile: " + next((ln for ln in lines if "error" in ln), lines[0]))


def build_class(name, setup, src, incs, work, extrt_obj, shared_objs=(), getbytes_header=False, tables=False, needs=None):
    """Compile the external and link it with the driver, the runtime and the library's shared objects (`build_shared`);
    returns the driver binary. The external is compiled with -DPD, as Pd's own build compiles its externals (Pd 0.56-5's
    extra/makefile.subdir): a source that wraps its Pd code in `#ifdef PD` (extra/loop~/loop~.c) defines its class only
    then. `getbytes_header` (a manifest's `getbytes-header` class) adds HDR_GETBYTES_FLAGS; `tables` (a manifest's
    `tables` class) lets it reach the runtime's table calls (`refusal_symbol`); `needs` (a manifest's `needs` class: a
    function of a shared source that makes what the class reads and its setup does not make) is run before the setup, as
    the setup of another class of the patch runs it in Pd."""
    tag = re.sub(r"[^A-Za-z0-9]", "_", name)
    ext_obj = os.path.join(work, "ext_%s.o" % tag)
    compile_class(src, incs, ext_obj, getbytes_header)
    bad = refusal_symbol(ext_obj, extrt_obj, shared_objs, tables)
    if bad:
        raise Refused("calls " + bad)
    setups, probe = "X(%s)" % setup, []
    if needs:
        setups = "X(%s) %s" % (needs, setups)
    if tables:
        if not TABLE_SYMBOLS & reached_symbols(ext_obj, shared_objs):
            raise Refused("a `tables` class that reaches no table call")
        probe = [table_probe(work)]
        setups += " X(%s)" % TABLE_PROBE_SETUP
    drv_obj = os.path.join(work, "drv_%s.o" % tag)
    r = sh([cc(), "-std=c99", "-O1", "-Wall", "-I" + INCLUDE, "-DEXTRT_DESCRIBE", "-DDRV_SETUPS=" + setups,
            "-c", DRIVER, "-o", drv_obj])
    if r.returncode:
        sys.exit("ext_descgen: driver build failed\n" + r.stdout)
    exe = os.path.join(work, "drv_" + tag)
    r = sh([cc(), drv_obj, ext_obj, extrt_obj] + probe + list(shared_objs)
           + ["-lm", "-Wl,--gc-sections", "-o", exe])
    if r.returncode:
        sym = re.search(r"undefined reference to `([^']+)'", r.stdout)
        raise Refused("calls " + sym.group(1) if sym else "does not link")
    return exe


def run_script(exe, lines, typed=False):
    """The driver's output rows, each split at its tabs. Only a newline ends a row: a selector the class names may hold
    any other byte (sig2float~'s `\\f`), which the descriptor writes escaped (`escape_selector`). A class that calls
    Pd's FFT (FFT_TABLES) is given its tables after each `reset`, as a compiled patch gives them before its
    constructors; a class that reads a table only in a method (PROBE_TABLES) is given the probe tables after each
    `setup`. With `typed` the driver runs with `-t`: each emitted atom `f:<value>` or `s:<name>`."""
    if FFT_TABLES.get(exe):
        lines = [x for ln in lines for x in ([ln, "fft %d" % FFT_TABLES[exe]] if ln.split()[:1] == ["reset"] else [ln])]
    if PROBE_TABLES.get(exe):
        lines = [x for ln in lines for x in ([ln] + PROBE_TABLES[exe] if ln.split()[:1] == ["setup"] else [ln])]
    r = subprocess.run([exe] + (["-t"] if typed else []), input=("\n".join(lines) + "\n").encode("utf-8", "surrogateescape"),
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode:
        raise Refused("crashed under the externals runtime (exit %d)" % r.returncode)
    out = r.stdout.decode("utf-8", "surrogateescape")
    rows = [ln.split("\t") for ln in out.split("\n") if ln]
    # a command the driver's tables cannot hold did nothing, so no measurement of the run stands
    errors = [ln[1] for ln in rows if ln[0] == "error" and len(ln) > 1]
    if errors:
        raise Refused("the descriptor generator's driver: " + errors[0])
    if ["table", "failed"] in rows:
        raise Refused("the descriptor generator's driver did not register the probe tables")
    if ["fft", "failed"] in rows:
        raise Refused("the driver's heap does not hold the FFT tables of %d points" % FFT_TABLES[exe])
    return rows


# Pd's FFT entry points (externals/src/pd/fft.c): a class that reaches one is given FFT tables on the driver, for the
# largest transform its vectors and creation flags run (`measure_fft`), each script's `fft` line after its `reset`
FFT_ENTRIES = frozenset(["mayer_realfft", "mayer_realifft", "mayer_fft", "mayer_ifft", "pd_fft"])
# {driver executable: the points of the FFT tables its scripts are given}
FFT_TABLES = {}
# the runtime's post for a transform past a ctx's tables (extrt.c `pdlang_ext_fft_tables`), once a ctx
FFT_POST = re.compile(r"pdlang: an FFT of (\d+) points is past the externals' FFT tables \(\d+ points\)")
# the blocks a transform-size probe runs: an analysis of up to FFT_TICKS * 64 points fills its window within them
FFT_TICKS = 512
# the float a method's probe sends (`fft_methods`): a transform size past the base vector's, within FFT_TICKS' window
FFT_METHOD_PROBE = 8192
# the largest tables the driver gives (Ooura's count; 393,760 heap bytes): Pd's largest mayer_fft / pd_fft, 16,384 points
FFT_POINTS_MAX = 32768


def fft_points(exe, name, args, msg=None):
    """The points of the largest transform an instance of `name args` runs in FFT_TICKS blocks of a tone with noise (after
    the message `msg`, sent to inlet 0 after `dsp`, when given): 0 when it runs none. Each run gives the tables of the
    size the one before posted, until a run posts none (the runtime posts once a ctx, for the first transform past its
    tables)."""
    n = 0
    saved = FFT_TABLES.get(exe)
    try:
        while True:
            FFT_TABLES[exe] = n
            script = ["reset 48000 64 0", "setup", "new %s %s" % (name, args), "dsp 0"]
            if msg:
                script.append(probe_line(0, 0, msg))
            rows = run_script(exe, script + ["in 0 0 gen 0.5 0.0575958 0 1 0.1", "tick 0 %d" % FFT_TICKS])
            if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
                raise Refused("fft: the constructor failed for `%s %s`" % (name, args))
            sizes = [int(m.group(1)) for r in rows if r[0] == "post" and len(r) > 2 for m in [FFT_POST.search(r[2])] if m]
            if not sizes:
                return n
            if max(sizes) <= n or max(sizes) > FFT_POINTS_MAX:
                raise Refused("fft: `%s %s` runs a transform of %d points, past the %d the driver gives"
                              % (name, args, max(sizes), FFT_POINTS_MAX if max(sizes) > n else n))
            n = max(sizes)
    finally:
        FFT_TABLES[exe] = saved


def fft_methods(exe, name, methods, base_args):
    """The float methods (`sel(f)`) whose message FFT_METHOD_PROBE makes an instance of `name base_args` run a transform
    past the one its creation gives: a message to one sets the transform size at run time."""
    out = []
    points = fft_points(exe, name, base_args)
    for m in methods:
        if re.fullmatch(r".+\(f\)", m):
            sel = method_selector(m)
            if fft_points(exe, name, base_args, "%s %d" % (sel, FFT_METHOD_PROBE)) > points:
                out.append(sel)
    return out


def measure_fft(exe, name, vectors, flags):
    """The `fft_points` value of a class that calls Pd's FFT: the size rule of its largest transform over the creation
    vectors (`fit_rule`, as `heap_ctor`'s; for an empty vector beside sized ones, `const <its size>` then the sizing
    atom's entry, `fft_atom`), then ` ; <flag> <rule>` for each manifest `ctorflag` flag whose values move it (the rule
    over the value, `arg0`), then (in `describe_class`) ` ; <selector> message [arg<i>]` for each float method that sets
    it at run time (`fft_methods`, `fft_message_atom`); and the largest size measured, which the driver's tables are
    given at from then on. A size no rule fits is a refusal."""
    sizes = [fft_points(exe, name, v) for v in vectors]
    rule = fit_rule(sizes, vectors) if len(vectors) > 1 else "const %d" % sizes[0]
    empty = [s for v, s in zip(vectors, sizes) if not v.strip()]
    sized = [(v, s) for v, s in zip(vectors, sizes) if v.strip()]
    atom = None
    if rule is None and len(empty) == 1 and len(sized) > 1:
        # the empty vector's transform is the rule, the others measure a sizing atom (`fft_atom`)
        rule = "const %d" % empty[0]
        atom = fft_atom(exe, name, [v for v, _ in sized], [s for _, s in sized])
    if rule is None:
        raise Refused("fft: the transform sizes %s are matched by no rule over the creation arguments %s" % (sizes, vectors))
    out, top = [rule] + ([atom] if atom else []), max(sizes)
    for flag, values in flags or []:
        got = [fft_points(exe, name, "%s %s" % (flag, v)) for v in values]
        r = fit_rule(got, values) if len(values) > 1 else "const %d" % got[0]
        if r is None:
            raise Refused("fft: `%s` runs transforms of %s points at the values %s, matched by no rule over the value"
                          % (flag, got, ";".join(values)))
        top = max([top] + got)
        if r == rule:
            continue
        # between the values the tables the rule gives (rounded down to a power of two, as pdlang_ext_fft_points
        # rounds) must hold the transform
        xs = sorted(float(v) for v in values)
        for lo, hi in zip(xs, xs[1:]):
            mid = math.floor((lo + hi) / 2) + 1
            want, tables = fft_points(exe, name, "%s %d" % (flag, mid)), rule_value(r, mid)
            if want and (tables < 4 or want > 1 << (int(tables).bit_length() - 1)):
                raise Refused("fft: `%s %d` runs a transform of %d points, past the rule `%s` (%d)" % (flag, mid, want, r, tables))
        out.append("%s %s within %d %d" % (escape_selector(flag), r, xs[0], xs[-1]))
    return out, top


def fft_atom(exe, name, vectors, sizes):
    """The `fft_points` entry `arg<i> <rule> within LO HI` of a class whose creation atom `i` sets its transform size
    (`fiddle~ 2048`): the vectors past the empty one (floats of one length) differ at that atom alone, their transform
    sizes are fitted over it (`fit_rule`), and between each two values the tables the rule gives (rounded down to a power
    of two, as pdlang_ext_fft_points rounds) must hold the transform, as for a flag's entry (`measure_fft`). The compiler
    refuses a box whose atom is outside LO..HI. Vectors that hold a symbol or differ at other than one atom, or sizes no
    rule fits, are a refusal."""
    nums = vector_atoms(vectors)
    if any(None in n for n in nums) or len(set(len(n) for n in nums)) > 1:
        raise Refused("fft: the vectors %s past the empty one are not floats of one length" % ";".join(vectors))
    varying = [i for i in range(len(nums[0])) if len(set(n[i] for n in nums)) > 1]
    if len(varying) != 1:
        raise Refused("fft: the vectors %s differ at %d atoms, not one" % (";".join(vectors), len(varying)))
    i = varying[0]
    xs = [n[i] for n in nums]
    r = fit_rule(sizes, vectors)
    if r is None or not re.fullmatch(r"const \d+|arg%d \* \d+(?: \+ -?\d+)?" % i, r):
        raise Refused("fft: the transform sizes %s at the vectors %s are matched by no rule over creation atom %d"
                      % (sizes, ";".join(vectors), i))
    one = re.sub(r"^arg%d " % i, "arg0 ", r)
    order = sorted(range(len(xs)), key=lambda k: xs[k])
    for a, b in zip(order, order[1:]):
        mid = math.floor((xs[a] + xs[b]) / 2) + 1
        if mid >= xs[b]:
            continue
        vec = " ".join("%.9g" % (mid if k == i else v) for k, v in enumerate(nums[a]))
        want, tables = fft_points(exe, name, vec), rule_value(one, mid)
        if want and (tables < 4 or want > 1 << (int(tables).bit_length() - 1)):
            raise Refused("fft: `%s %s` runs a transform of %d points, past the rule `%s` (%d)" % (name, vec, want, r, tables))
    lo, hi = xs[order[0]], xs[order[-1]]
    if lo != int(lo) or hi != int(hi) or lo < 0:
        raise Refused("fft: the values %s of creation atom %d are not non-negative integers" % (xs, i))
    return "arg%d %s within %d %d" % (i, r, lo, hi)


def fft_message_atom(exe, name, sel, i, vectors):
    """Whether the float method `sel`, which sets the transform size at run time, sizes it as creation atom `i` does
    (`fiddle~`'s `npoints` and its first atom): at each pair of the sized vectors `vectors` (floats differing at atom
    `i`), an instance made with the larger value given the message of the smaller runs the transform the smaller's
    vector runs, and MSGHEAP_CALLS such messages run, with no post, in a heap of the bytes that instance takes after
    its constructor, `dsp` and 16 ticks (`flag_heap`; the runtime makes a call's frees at once when it needs their
    room). Then `<sel> message arg<i>` tells the compiler that a constant message no larger than the box's own size
    needs no more FFT tables or heap than the box (`ExtClass::message_refusal`)."""
    nums = vector_atoms(vectors)
    order = sorted(range(len(vectors)), key=lambda k: nums[k][i])
    for a, b in ((a, b) for k, a in enumerate(order) for b in order[k + 1:]):
        x = "%.9g" % nums[a][i]
        if fft_points(exe, name, vectors[b], "%s %s" % (sel, x)) != fft_points(exe, name, vectors[a]):
            return False
        heap = flag_heap(exe, name, vectors[b], MSGHEAP_SR)
        rows = run_script(exe, ["reset %d 64 %d" % (MSGHEAP_SR, heap), "setup", "new %s %s" % (name, vectors[b]),
                                "dsp 0", "tick 0 16"] + [probe_line(0, 0, "%s %s" % (sel, x))] * MSGHEAP_CALLS
                          + ["tick 0 16"])
        if (not any(r[0] == "new" and r[1].startswith("inst=") for r in rows) or any(r[0] == "post" for r in rows)
                or any(r[0] == "msg" and r[1] != "ok" for r in rows)
                or sum(r[0] == "msg" for r in rows) != MSGHEAP_CALLS):
            return False
    return True


def measure_words(exe, name, words, refused):
    """The `words` value of a class whose creation words choose its outlets (`sigmund~ peaks env`): for each word of the
    manifest's, `<word>=<let>,...`, the outlets an instance made with that word alone has, as created; for each word the
    manifest refuses (a mode the class runs only from a message pdlang refuses, `sigmund~ -t`), `<word>=refused`."""
    out = []
    for w in words:
        p = probe_vector(exe, name, w)
        out.append("%s=%s" % (escape_selector(w), ",".join(map(escape_let, p["outlets"]))))
    out += ["%s=refused" % escape_selector(w) for w in refused]
    return " ".join(out)


def rule_value(rule, x):
    """A `fit_rule` rule of one argument (`const N`, `arg0 * c [+ d]`) at the float x, the argument read as an integer
    (floor), as the compiler evaluates it."""
    m = re.fullmatch(r"const (-?\d+)", rule)
    if m:
        return int(m.group(1))
    m = re.fullmatch(r"arg0 \* (-?\d+)(?: \+ (-?\d+))?", rule)
    if not m:
        raise Refused("fft: the rule `%s` reads no single argument" % rule)
    return int(m.group(1)) * int(math.floor(x)) + int(m.group(2) or 0)


# The bytes a selector in a descriptor writes as `\xHH`: the ones that end or split a token or a line, that the
# descriptor's syntax gives a meaning (`c:sel`, `sel(args)`, `sel=outlet:count,...`), and the escape's own characters.
# An empty selector (`gensym("")`) is `""`. crates/pdlang-control/src/control/ext.rs `unescape_selector` reads them.
SELECTOR_SPECIAL = set(b'\\"():=,')


def escape_selector(sel):
    """`sel` as a descriptor token: `""` when empty, else each byte outside printable ASCII (space included) and each of
    SELECTOR_SPECIAL as `\\xHH` (lower-case hex), every other byte as it is."""
    if sel == "":
        return '""'
    return "".join("\\x%02x" % b if b <= 0x20 or b >= 0x7f or b in SELECTOR_SPECIAL else chr(b)
                   for b in sel.encode("utf-8", "surrogateescape"))


def escape_let(token):
    """A `c:<selector>` let with its selector escaped; `s`, `c` as they are."""
    head, colon, sel = token.partition(":")
    return head + colon + escape_selector(sel) if colon else token


def escape_method(token):
    """A `methods` word, `<selector>` or `<selector>(<types>)`, with its selector escaped (the runtime writes the types as
    letters and `!`)."""
    if token.endswith(")") and "(" in token:
        sel, _, types = token[:-1].rpartition("(")
        return escape_selector(sel) + "(" + types + ")"
    return escape_selector(token)


def probe_vector(exe, name, args):
    """One creation-argument vector: constructor, dsp, a 48-tick audio probe; returns the description dict."""
    script = ["reset 48000 64 0", "setup", "new %s %s" % (name, args)]
    rows = run_script(exe, script + ["describe 0"])
    # the runtime posts it from the setup, whose posts the driver gives as `setuppost` rows, which no measurement reads
    full = [r[2] for r in rows if r[0] in ("post", "setuppost") and len(r) > 2 and METHOD_TABLE_FULL in r[2]]
    if full:
        raise Refused("its setup adds more than the %d method-table entries a class has in the describe build (%s)"
                      % (DESCRIBE_METHODS, full[0]))
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        # a `post LEVEL TEXT` line: the runtime's own (a heap too small for the constructor's allocation) or the class's
        posts = "; ".join(r[2] for r in rows if r[0] == "post" and len(r) > 2)
        raise Refused("constructor failed" + (" (" + posts + ")" if posts else ""))
    # a constructor the runtime refuses (an inlet to another object) leaves the instance inert: its reason, not the dsp's
    if describe_rows(rows).get("refusal"):
        raise Refused(describe_rows(rows)["refusal"])
    nsig_in = sum(1 for t in describe_rows(rows)["inlets"] if t[0] == "s")
    script += ["dsp 0", "describe 0"]
    for gen in ("zero", "gen 0.5 0.1 0 777 0.25", "ramp -1 0.03"):
        script += ["in 0 %d %s" % (k, gen) for k in range(nsig_in)] + ["tick 0 16"]
    rows = run_script(exe, script + ["describe 0"])
    if any(r[0] == "dsp" and r[1] != "ok" for r in rows):
        raise Refused("dsp method failed")
    starts = [i for i, r in enumerate(rows) if r[0] == "d" and r[1].startswith("class ")]
    d = describe_rows(rows[starts[-1]:])
    d["heap_ctor"] = int(describe_rows(rows[starts[0]:starts[1]])["heap_hi"])
    return d


def describe_rows(rows):
    d = {}
    for r in rows:
        if r[0] != "d" or len(r) < 2 or " " not in r[1] and r[1] != "none":
            continue
        k, _, v = r[1].partition(" ")
        if k == "inlet_scalar":
            inlet, _, value = v.partition(" ")
            d.setdefault("inlet_scalars", {})[int(inlet)] = float(value)
            continue
        if k in ("proxy_class", "proxy_methods"):
            inlet, _, value = v.partition(" ")
            p = d.setdefault("proxies", {}).setdefault(int(inlet), {})
            p["class" if k == "proxy_class" else "methods"] = value if k == "proxy_class" else [w for w in value.split(" ") if w]
            continue
        d[k] = v
    # the runtime separates the words with one space; a selector may hold another whitespace byte (`\f`)
    for k in ("inlets", "outlets", "methods", "creation"):
        d[k] = [w for w in d.get(k, "").split(" ") if w]
    d.setdefault("inlet_scalars", {})
    d.setdefault("proxies", {})
    return d


def proxy_entries(proxies):
    """The `proxy_inlets` value: `<inlet>=<class>:<method>,<method>...` per proxy inlet (describe_rows' `proxies`), its class
    name and methods escaped as the `methods` line's."""
    return " ".join("%d=%s:%s" % (k, escape_selector(p.get("class", "")), ",".join(map(escape_method, p.get("methods", []))))
                    for k, p in sorted(proxies.items()))


def f32(x):
    """x as the single-precision float the runtime stores."""
    return struct.unpack("f", struct.pack("f", x))[0]


def ctor_describe(exe, name, args):
    """The runtime's description of an instance made with these creation atoms (a list of numbers and symbols, a
    symbol a str), as describe_rows reads
    it; None when the constructor fails for them."""
    atoms = " ".join(a if isinstance(a, str) else "%.9g" % a for a in args)
    rows = run_script(exe, ["reset 48000 64 0", "setup", "new %s %s" % (name, atoms), "describe 0"])
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        return None
    return describe_rows(rows)


def probe_alias(exe, alias, args):
    """The runtime's description (describe_rows) of a box of the creator name `alias` (class_addcreator) made with the
    creation atoms `args` (a vector's text); None when the constructor fails for them."""
    rows = run_script(exe, ["reset 48000 64 0", "setup", "new %s %s" % (alias, args), "describe 0"])
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        return None
    return describe_rows(rows)


def ctor_scalars(exe, name, args):
    """The scalar each signal inlet holds after the constructor ran with these creation atoms (a list of numbers):
    {inlet: value}; None when the constructor fails for them."""
    d = ctor_describe(exe, name, args)
    return None if d is None else d["inlet_scalars"]


# Creation vectors the scalar derivation runs: two with different values at every position, and the values one argument takes
# for the lower-bound test. They are positive, fractional and distinct, so an inlet that equals one argument at both is bound to it.
# They have five positions, the most any class of the batches takes (`scale~`); a position past a class's own arguments is ignored.
SCALAR_V1 = [3.5, 7.25, 11.75, 13.5, 17.25]
SCALAR_V2 = [5.75, 9.5, 2.25, 4.5, 6.75]
SCALAR_EDGES = [-3.0, 0.0, 0.5, 1.0, 2.0]
# The symbol atom put before the vectors for a constructor whose first creation type is a symbol and that takes no float
# there (cyclone's `buffir~`, `A_DEFSYM A_DEFFLOAT A_DEFFLOAT`: Pd refuses a float for an `A_DEFSYM` but 0)
SCALAR_SYMBOL = "pdlang-scalar"
SYMBOL_TYPES = ("A_SYMBOL", "A_DEFSYM")


def derive_inlet_scalars(exe, name):
    """The `inlet_scalars` value of a class (docs/DESIGN-externals.md 2.5): for each signal inlet the constructor gave a float
    with `pd_float` on the inlet it made, which creation argument the value is and what it is when the argument is absent.
    The constructor runs under the runtime with no arguments, with two different argument vectors, with each argument position
    held at values below 1, and with each prefix of the first vector. Returns the entries, `1=arg0:0`:
    inlet=arg<j>:<default> (the value is argument j, or the default when it is absent), inlet=arglast:<default> (the value
    is the last argument, whatever its position: each prefix of the first vector gives its own last value), either with
    `:min<M>` when the constructor raises a smaller argument to M, inlet=const:<value> (the same for every argument), and
    inlet=ctor for a value these runs do not explain (`rand.f~` truncates its arguments; `xfade~`'s mix inlet moves with
    its first argument): the compiler cannot compute it, so the runtime gives the inlet the value the constructor left when
    nothing reaches it. An inlet the class makes only for some arguments (past the inlets of the no-argument
    instance, the shape the descriptor records) gets no `ctor` entry. A constructor that fails for five arguments (ELSE's
    pm6~ takes at most one float) is run with the longest prefix of both vectors it takes, so that a class that takes
    none is explained by its no-argument run alone (`const`). A constructor that takes no float first atom and whose first
    creation type is a symbol is run with SCALAR_SYMBOL before each vector (symbol_led_scalars). [] when no inlet got a
    value, or when the constructor fails with no arguments."""
    base = ctor_scalars(exe, name, [])
    if base is None:
        return []
    n = len(SCALAR_V1)
    while n and (ctor_scalars(exe, name, SCALAR_V1[:n]) is None or ctor_scalars(exe, name, SCALAR_V2[:n]) is None):
        n -= 1
    if not n and ctor_describe(exe, name, [])["creation"][:1] in [[t] for t in SYMBOL_TYPES]:
        return symbol_led_scalars(exe, name, base)
    one = ctor_scalars(exe, name, SCALAR_V1[:n])
    two = ctor_scalars(exe, name, SCALAR_V2[:n])
    if not (base or one or two):
        return []
    n_inlets = len(ctor_describe(exe, name, [])["inlets"])
    entries = []
    for k in sorted(set(base) | set(one) | set(two)):
        entry = explain_scalar(exe, name, k, base, one, two, n)
        if entry is None and k < n_inlets:
            entry = "%d=ctor" % k
        if entry is not None:
            entries.append(entry)
    return entries


def symbol_led_scalars(exe, name, base):
    """The `inlet_scalars` entries (derive_inlet_scalars) of a class whose first creation atom is a symbol: the constructor
    run with SCALAR_SYMBOL before the longest prefix of both vectors it takes. An inlet whose value the floats move is
    `ctor`: pdlang refuses a symbol at or before an atom an `arg<j>` entry reads (ext.rs `symbol_args_refusal`), so the
    runtime gives it the constructor's value; one they leave at its no-argument value is `const`. `buffir~ t 0 4` gives
    its offset and size inlets 0 and 4."""
    n = len(SCALAR_V1)
    while n and (ctor_scalars(exe, name, [SCALAR_SYMBOL] + SCALAR_V1[:n]) is None
                 or ctor_scalars(exe, name, [SCALAR_SYMBOL] + SCALAR_V2[:n]) is None):
        n -= 1
    one = ctor_scalars(exe, name, [SCALAR_SYMBOL] + SCALAR_V1[:n]) or {}
    two = ctor_scalars(exe, name, [SCALAR_SYMBOL] + SCALAR_V2[:n]) or {}
    if not (base or one or two):
        return []
    n_inlets = len(ctor_describe(exe, name, [])["inlets"])
    entries = []
    for k in sorted(set(base) | set(one) | set(two)):
        default = base.get(k, 0.0)
        if one.get(k) == two.get(k) == default:
            entries.append("%d=const:%.9g" % (k, default))
        elif k < n_inlets:
            entries.append("%d=ctor" % k)
    return entries


def explain_scalar(exe, name, k, base, one, two, n):
    """The entry of signal inlet k (derive_inlet_scalars) when the runs explain its value by the creation arguments, else
    None. `base`, `one`, `two`: the scalars with no arguments and with the first `n` atoms of SCALAR_V1 and SCALAR_V2, the
    most the constructor takes."""
    v1, v2 = SCALAR_V1[:n], SCALAR_V2[:n]
    default = base.get(k, 0.0)
    bound = [j for j in range(n) if one.get(k) == f32(v1[j]) and two.get(k) == f32(v2[j])]
    if not bound:
        if one.get(k) == two.get(k) == default:
            return "%d=const:%.9g" % (k, default)
        return None
    j = bound[0]
    prefixes = [(ctor_scalars(exe, name, v1[:m]) or {}).get(k, 0.0) for m in range(n + 1)]
    # bound to the last position: the value may be the last argument wherever it is (`glide~` keeps the last float); of
    # one argument at most, it is that argument
    last = n > 1 and j == n - 1 and prefixes == [default] + [f32(v) for v in v1]
    for m, got in enumerate(prefixes):
        want = f32(v1[j]) if j < m else default
        if got != want and not last:
            return None
    kind = "arglast" if last else "arg%d" % j
    edge = []
    for e in SCALAR_EDGES:
        args = list(v1)
        args[j] = e
        edge.append((ctor_scalars(exe, name, args) or {}).get(k, 0.0))
    low = edge[0]
    if edge == [f32(e) for e in SCALAR_EDGES]:
        return "%d=%s:%.9g" % (k, kind, default)
    if low > f32(SCALAR_EDGES[0]) and edge == [max(f32(e), low) for e in SCALAR_EDGES]:
        return "%d=%s:%.9g:min%.9g" % (k, kind, default, low)
    return None


# The `sends` measurement (docs/DESIGN-externals.md 1.4): for each method, the most messages one call sends from each outlet.
# Each method is probed on a fresh instance after a state-building sequence (a value written to every inlet but the first, then a
# stream of floats to the first: a class that holds state, as `peak` its extreme or `flush` its notes, then has some to report;
# the sequence is also run with no value written, so a class whose right inlets are bounds, as `split`, keeps its creation ones),
# with a bang twice, floats that fall on both sides of any stored value, a list of three floats, a longer one and an empty one,
# and a named method's own arguments, the first of these sent twice in a row (a class that sends a repeated message from
# another outlet than a new one, as ELSE's `changed`, then shows it). A count that grows when the state-building sequence runs four times (`flush`'s bang: a
# pitch's count is a byte), or with the length of a list, is `unbounded`.
SEND_FLOATS = ["0.5", "1.5", "100000", "-100000"]
SEND_STREAM = ["60", "144", "60", "100"]
SEND_INLET_VALUES = [None, "1", "100"]
SEND_REPEAT = 4
SEND_LISTS = (("short", "1 2 3"), ("long", "1 2 3 4 5 6 7 8 9"), ("short", ""))
PLAIN_SELECTORS = ("bang", "float", "list", "symbol")


def send_probes(token, inlets):
    """The messages that exercise one method, as (inlet, message text, kind) with kind `long` for the probe whose argument list is
    longer than the others'. `token` is a `methods` word (`ft1(f)`); a method an inlet forwards (`c:ft1`) is probed through
    that inlet with a float, as Pd delivers it. The first message is sent twice in a row (a bang's two are that pair), but
    `loadbang`'s, the one call a compiled patch makes."""
    probes = method_probes(token, inlets)
    if token.partition("(")[0] == "loadbang" or probes[1:2] == probes[:1]:
        return probes
    return probes[:1] + probes


def method_probes(token, inlets):
    """send_probes' messages, each one once."""
    sel, _, spec = token.partition("(")
    spec = spec.rstrip(")")
    bound = [i for i, t in enumerate(inlets) if t == "c:" + sel]
    if sel not in PLAIN_SELECTORS and bound:
        if "g" in spec:
            return [(bound[0], ("list %s" % a).strip(), kind) for kind, a in SEND_LISTS]
        return [(bound[0], "float " + v, "short") for v in SEND_FLOATS]
    if sel == "bang":
        return [(0, "bang", "short")] * 2
    if sel == "float":
        return [(0, "float " + v, "short") for v in SEND_FLOATS]
    if sel == "symbol":
        return [(0, "symbol x", "short")]
    if sel == "loadbang":
        # the one call a compiled patch makes, at load: `loadbang` with Pd's LB_LOAD (0), to the object itself as Pd sends it
        return [(None, "loadbang 0", "short")]
    if sel in ("list", "anything") or "g" in spec:
        return [(0, ("%s %s" % (sel, a)).strip(), kind) for kind, a in SEND_LISTS]
    if spec:
        return [(0, ("%s %s" % (sel, " ".join(v if c == "f" else "x" for c in spec))), "short") for v in SEND_FLOATS]
    return [(0, sel, "short")]


# The `symatoms` measurement (docs/DESIGN-externals.md 2.12, 2.13): the methods a constant name may reach, each with
# the probes that hold a name at its atom 0 (the `symbol` slot's `symbol x`, the `anything` slot's messages of a
# selector that is no method, with floats after it and without, the `list` slot's `list x 2 3` and `list x`), and for
# the `list` and `anything` slots the probes that hold names past atom 0 too (SEND_LISTS' short list with a name at
# each atom, and names at every atom). The atoms of an A_GIMME method are not measured: the line admits no name there.
# The `list` slot and the names past atom 0 are measured only for a class its manifest also lists under `outshapes` or
# `echoparts` (whose outlets may send a name on), so no descriptor of a class without either line moves.
SYMATOMS_SLOTS = ("symbol", "list", "anything")
SYMATOMS_NAMES = ("x", "y", "z", "u", "v")
# the selectors a message's emit row may carry when it holds only floats (or nothing): the outlet hook's
SYMATOMS_FLOAT_SELECTORS = ("bang", "float", "list")


def anything_name(methods):
    """The name of SYMATOMS_NAMES that is no method of the class (`methods` its selectors) a probe of its `anything`
    slot is sent under; None when each is a method."""
    return next((n for n in SYMATOMS_NAMES if n not in methods), None)


def symatoms_probes(sel, methods):
    """The probe messages `measure_symatoms` sends the slot `sel`, each holding a name at atom 0: `symbol x`; for
    `list` `list x 2 3` and `list x`; for `anything` a name of SYMATOMS_NAMES that is no method of the class
    (`methods` its selectors, `anything_name`), as the selector, with SEND_LISTS' short list after it and with
    nothing."""
    if sel == "symbol":
        return ["symbol " + SYMATOMS_NAMES[0]]
    if sel == "list":
        return ["list %s 2 3" % SYMATOMS_NAMES[0], "list " + SYMATOMS_NAMES[0]]
    name = anything_name(methods)
    if name is None:
        raise Refused("symatoms: every name of %s is a method of the class" % ", ".join(SYMATOMS_NAMES))
    return ["%s %s" % (name, SEND_LISTS[0][1]), name]


def symatoms_star_probes(sel, methods):
    """The probe messages that admit a name at every atom of the slot `sel` (`<slot>=*`) beside `symatoms_probes`'
    ones: SEND_LISTS' short list (`1 2 3`) with a name at each atom and names at all three, under `list`
    (`list 1 x 3`, `list 1 2 x`, `list x y z`), or after the `anything` slot's name (`x y 2`, `x 1 y`, `x y z`); none
    for the `symbol` slot, which carries one atom."""
    if sel == "symbol":
        return []
    lead = anything_name(methods) if sel == "anything" else None
    others = [n for n in SYMATOMS_NAMES if n not in methods and n != lead]
    if sel == "anything":
        return ["%s %s 2" % (lead, others[0]), "%s 1 %s" % (lead, others[0]), "%s %s %s" % (lead, others[0], others[1])]
    return ["list 1 %s 3" % others[0], "list 1 2 %s" % others[0],
            "list %s" % " ".join(others[:3])]


def symatoms_default_probes(methods):
    """The probe messages Pd's defaults hand the `anything` method of a class with no `list` one (`methods` its
    selectors), as (the ones of atom 0, the ones of names past it): with no `bang` method a bang (`pd_defaultbang`,
    under `bang`) and the empty list, with no `float` one a float (`pd_defaultfloat`) and a list of it, with no
    `symbol` one a symbol (`pd_defaultsymbol`) and a list of it, and lists of two or more atoms (`pd_defaultlist`,
    under `list`)."""
    if "anything" not in methods or "list" in methods:
        return [], []
    name = SYMATOMS_NAMES[0]
    lead = ([] if "bang" in methods else ["bang", "list"]) + ([] if "float" in methods else ["float 5", "list 5"])
    star = [] if "symbol" in methods else ["symbol " + name, "list " + name]
    return lead + ["list " + SEND_LISTS[0][1]], star + ["list %s 1" % name]


def message_words(text):
    """The atoms of the probe message `text`, its selector first, as (type, value) pairs (`f` or `s`), as Pd hands them
    to the method it calls: a list of one float is that float's `float` message, of one name its `symbol` one
    (`pd_defaultlist`)."""
    w = text.split()
    if w[0] == "list" and len(w) == 2:
        w[0] = "float" if is_float_atom(w[1]) else "symbol"
    return [("s", w[0])] + [("f" if is_float_atom(a) else "s", a) for a in w[1:]]


def is_echo_part(words, sel, atoms):
    """Whether the message of the selector `sel` and the atoms `atoms` ((type, value) pairs, a float's value its `%.9g`
    text) is a part of the message `words` (`message_words`): a run of its atoms that starts at a symbol atom (the
    selector is one), sent with that atom as its selector, and ends before a symbol atom or at the end."""
    def same(a, b):
        return a[0] == b[0] and (a[1] == b[1] if a[0] == "s" else "%.9g" % float(a[1]) == "%.9g" % float(b[1]))

    n = len(atoms) + 1
    return any(words[i] == ("s", sel) and all(map(same, words[i + 1:i + n], atoms))
               and (i + n == len(words) or words[i + n][0] == "s") for i in range(len(words) - n + 1))


def message_forms(text, methods=()):
    """The forms (`message_words`) a class of the methods `methods` (their selectors) may send the probe message `text`
    on in whole: the message as it is spelt, which Pd's `pd_defaultlist` hands the `anything` method of a class with no
    method for the list's one atom (`router` sends `list 5` on), and for a list of one atom or none the message that
    atom or the empty list stands for (`robin` sends a float, a symbol or a bang). A bang, a float or a symbol a class
    has no method for reaches its `list` method (`pd_defaultbang`, `pd_defaultfloat`, `pd_defaultsymbol`), so the list
    of that atom or none is a form too (`routeall` sends `list 5` for `float 5`)."""
    w = text.split()
    atoms = [("f" if is_float_atom(a) else "s", a) for a in w[1:]]
    spelt = [("s", w[0])] + atoms
    other = [("s", "bang")] if w == ["list"] else message_words(text)
    if w[0] in ("bang", "float", "symbol") and w[0] not in methods and "list" in methods:
        other = [("s", "list")] + atoms
    return [spelt] if other == spelt else [spelt, other]


def is_echo_whole(forms, sel, atoms):
    """Whether the message of the selector `sel` and the atoms `atoms` is one of `forms` (`message_forms`), whole."""
    return any(len(words) == len(atoms) + 1 and is_echo_part(words, sel, atoms) for words in forms)


def outlet_atoms(token):
    """The atom count a message out of the outlet `token` (an `outlets` word) carries in a compiled call, as the queue
    binds it (ext_q.rs `ext_arms`): 0 for `c:bang`, 1 for `c:float`, N for `c:list<N>`; None for any other outlet,
    which no compiled call sends from."""
    if token == "c:bang":
        return 0
    if token == "c:float":
        return 1
    m = re.fullmatch(r"c:list(\d+)", token)
    return int(m.group(1)) if m else None


def outshape_fits(shape, sel, atoms, name):
    """Whether a message of the selector `sel` and the untyped atoms `atoms` (a float its `%.9g` text, a symbol its
    name) is the `outshapes` shape `shape` (`<selector>:<atoms>`) of a probe that gave the name `name` (or the names
    of the set `name`): the selector the shape's constant, or a name given for a given selector `(s)`; each atom of
    the shape's run's type, a float for `f`, a name given for `s`, the constant for `c<name>`. A shape with a made
    symbol (`n`, `(n)`) fits nothing."""
    names = {name} if isinstance(name, str) else set(name)
    want, _, runs = shape.partition(":")
    if want != ("(s)" if sel in names else sel):
        return False
    types = []
    for run in ([] if runs == "-" else runs.split("+")):
        if run[0] == "c":
            types.append(run)
        elif run[0] in "fs":
            types += [run[0]] * int(run[1:])
        else:
            return False
    return len(types) == len(atoms) and all(
        is_float_atom(a) if t == "f" else (a in names if t == "s" else a == t[1:]) for t, a in zip(types, atoms))


# The lengths of the messages `symatoms_dealt_probes` sends, and the floats a rule's inlet is given before them
SYMATOMS_DEALT_TOP = 9
SYMATOMS_DEALT_WRITES = ("1", "2", "3")


def symatoms_dealt_probes(sel, methods):
    """The probe messages that admit a name at every atom of the slot `sel` (`list` or `anything`) of a class whose
    `listsends` rule says where each atom leaves: for each length 1..SYMATOMS_DEALT_TOP a name at the first, the middle
    and the last atom of a list of floats, and names at every atom, no two atoms of a message alike. An `anything`
    message's atom 0 is its selector (`anything_name`), a name in each."""
    lead = anything_name(methods) if sel == "anything" else None
    out = []
    for n in range(1, SYMATOMS_DEALT_TOP + 1):
        for at in ({0}, {n // 2}, {n - 1}, set(range(n))):
            atoms = ["%s%d" % (SYMATOMS_NAMES[0], i) if i in at else str(i + 1) for i in range(n)]
            text = " ".join([lead] + atoms[1:] if lead else ["list"] + atoms)
            if text not in out:
                out.append(text)
    return out


def dealt_misfit(emits, want):
    """Why the messages `emits` ([(outlet, selector, atom texts)] in the order sent) are not those `want` ([(outlet,
    atom texts)], `listsends_predict`) names, each a `list` or, of one atom, the `float` or `symbol` of it; None when
    they are."""
    def same(a, b):
        if is_float_atom(a) and is_float_atom(b):
            return "%.9g" % float(a) == "%.9g" % float(b)
        return a == b

    for i, (o, sel, atoms) in enumerate(emits):
        plain = ("list",) if len(atoms) != 1 else ("list", "float" if is_float_atom(atoms[0]) else "symbol")
        if (sel not in plain or i >= len(want) or want[i][0] != o or len(want[i][1]) != len(atoms)
                or not all(map(same, atoms, want[i][1]))):
            return "it sends `%s` from outlet %d, not what its `listsends` rule gives" % (" ".join([sel] + atoms), o)
    if len(emits) < len(want):
        return "it sends %d message(s), and its `listsends` rule gives %d" % (len(emits), len(want))
    return None


def symatoms_fits(rows, outlets, shapes=None, name=None, slack=0, parts=(), words=None, want=None):
    """Why the rows of one probe call (between its marks: the heap before it, its result, posts and emits, the heap
    after it) do not keep to a float-only call into a class of the outlets `outlets` (the `outlets` line's tokens): a
    failed call, a post, a message out with a symbol (or another selector than SYMATOMS_FLOAT_SELECTORS), one of
    another atom count than its outlet's (`outlet_atoms`: the outlet hook of a compiled call drops it), or a heap past
    the one before the call by more than `slack` bytes (the class's `heap_msg`, a share a call may take and give back
    before it returns); None when it keeps to it. A message out of an outlet of the class's `outshapes` line
    (`shapes`, {outlet: [shape]}) keeps to it when it is one of the outlet's shapes for the probe's name `name` (or
    names, a set; `outshape_fits`: `symbol2any`'s `(s):-` the name sent on as a selector, `listfunnel`'s
    `list:f1+s1` an index and a name), one out of an outlet of its `echoparts` line (`parts`) when it is a part of one
    of the forms `words` of the probe's message (`message_forms`, `is_echo_part`). With `want`, what the class's
    `listsends` rule gives for the message (`listsends_predict`), the messages out are held to that alone
    (`dealt_misfit`). A call of a class with an `outshapes` line may post when it sends nothing (`listspread`'s error
    for a name first): the compiled call posts the class's own line. The `sends` line's counts are no bound
    here: they are measured in the states its own sequence reaches (onebang's records only its right outlet, the
    sequence closing it before each probe), and the queue runs an arm per message whatever their number."""
    his = [int(describe_rows([r])["heap_hi"]) for r in rows if r[0] == "d" and r[1].startswith("heap_hi ")]
    emits = [(int(r[2]), r[4], r[5:]) for r in rows if r[0] == "emit"]
    for r in rows:
        if r[0] == "msg" and r[1] != "ok":
            return "the call failed"
        if r[0] == "post" and (emits or not shapes):
            return "it posts `%s`" % ": ".join(r[2:])
        if r[0] == "emit" and want is None:
            o = int(r[2])
            if shapes and o in shapes:
                if not any(outshape_fits(s, r[4], r[5:], name) for s in shapes[o]):
                    return "it sends `%s` from outlet %d, no shape of its `outshapes` entry" % (
                        " ".join(r[4:]), o)
                continue
            if o in parts:
                atoms = [("f" if is_float_atom(a) else "s", a) for a in r[5:]]
                if not any(is_echo_part(w, r[4], atoms) for w in words):
                    return "it sends `%s` from outlet %d, no part of the message" % (" ".join(r[4:]), o)
                continue
            if r[4] not in SYMATOMS_FLOAT_SELECTORS:
                return "it sends `%s` from outlet %d" % (r[4], o)
            for a in r[5:]:
                try:
                    float(a)
                except ValueError:
                    return "it sends the symbol `%s` from outlet %d" % (a, o)
            if (outlet_atoms(outlets[o]) if o < len(outlets) else None) != len(r) - 5:
                return "it sends %d atom(s) from outlet %d, a `%s` outlet" % (
                    len(r) - 5, o, outlets[o] if o < len(outlets) else "?")
    why = dealt_misfit(emits, want) if want is not None else None
    if why:
        return why
    if his and max(his) - his[0] > slack:
        return "it takes heap (%s bytes)" % " -> ".join(map(str, his))
    return None


def dealt_rule(listsends):
    """The rule of the `list` entry of the `listsends` value `listsends` as `listsends_predict` reads it, when it says
    which atom of the message each atom sent is (`groups`, `split` and `deal`); None for any other value."""
    for e in (listsends or "").split():
        m = re.fullmatch(r"list=(groups|split|deal)(?::(\d+):(\d+))?(@.*)?", e)
        if m:
            return m.group(1), None if m.group(2) is None else (int(m.group(2)), int(m.group(3)))
    return None


def measure_symatoms(exe, name, vectors, d, sends, msgheap_sels, outshapes=None, heap_msg=0, echoparts=None,
                     listsends=None, row_vectors=()):
    """The `symatoms` value of a class its manifest lists under `symatoms` (ext.rs `ExtClass::symatoms`; format 15):
    `<slot>=0` for each slot of SYMATOMS_SLOTS among its methods where every probe of `symatoms_probes`, on a fresh
    instance of each creation vector, sent twice and again after SEND_STREAM's floats, runs, posts nothing, sends only
    floats, each message of its outlet's atom count (`symatoms_fits`: no symbol out, the outlet hook of a compiled call
    taking floats), or a shape of its outlet's entry of the class's `outshapes` value `outshapes` (the probe's name
    sent on under an `(s)` selector), and takes no heap past the heap before it but the class's `heap_msg` bytes,
    and past the heap after its first call none (`symbol2any`'s copy of the name, freed before the method returns:
    a call that keeps heap is no share); a slot with a `msgheap` entry
    (`msgheap_sels`) is not admitted. A message out of an outlet of the class's `echoparts` value `echoparts` fits when
    it is a part of the probe's message, and such a class's `anything` slot is probed with the messages Pd's defaults
    hand it too (`symatoms_default_probes`). For a class with either value the `list` slot is measured too, and a
    slot of `list` or `anything` whose probes of `symatoms_star_probes` (names past atom 0, each message's names the
    probe's given ones) fit as well is `<slot>=*` (format SYMATOMS_ALL_FORMAT), one where only atom 0 does `<slot>=0`.
    With `listsends`, the class's value, whose `list` rule names the atoms it sends (`dealt_rule`: `delace`,
    `unmerge`), the `list` and `anything` slots are `<slot>=*` (format SYMATOMS_DEALT_FORMAT) when every message of
    `symatoms_dealt_probes` sends what the rule gives for its atoms, the `anything` slot's selector atom 0, on an
    instance of each creation vector and of each of `row_vectors` (its `letshapes` rows') and after a float of
    SYMATOMS_DEALT_WRITES into the rule's inlet; such a slot may hold a `msgheap` entry, which counts its atoms.
    The slots the line leaves out, and the `0` slots' reasons, are returned as notes for the caller to print.
    Refused for a class with none of the slots or with no `sends` line (a class with a signal let, which is no call
    target of the queue)."""
    shapes = {int(o): v.split(",") for o, v in (e.split("=", 1) for e in (outshapes or "").split())}
    parts = echo_outlets(echoparts, d["outlets"]) if echoparts else set()
    rule = dealt_rule(listsends)
    sels = [method_selector(m) for m in d["methods"]]
    slots = [s for s in SYMATOMS_SLOTS if s in sels and (s != "list" or shapes or parts or rule)]
    default, default_star = symatoms_default_probes(sels) if parts else ([], [])
    if not slots:
        raise Refused("its manifest lists it under `symatoms`, and it has no `symbol` or `anything` method")
    if sends is None:
        raise Refused("its manifest lists it under `symatoms`, and it has no `sends` line (a signal let)")

    def unfit(sel, probes, dealt=None):
        """Why a probe of `probes` into the slot `sel` does not keep to a call, on any creation vector, or with the
        rule `dealt` to what that gives; None when each does."""
        writes = [(dealt[1][1], v) for v in SYMATOMS_DEALT_WRITES] if dealt and dealt[1] else []
        slack = math.inf if dealt and sel in msgheap_sels else heap_msg
        for vec in vectors + list(row_vectors) if dealt else vectors:
            # each probe between two marks, the instance described right before it and again after it
            script = ["reset 48000 64 0", "setup", "new %s %s" % (name, vec)]
            calls, wants = [], []
            outs = len(lets_of(exe, name, vec)[1]) if dealt else 0
            for lead in [[], [(0, f) for f in SEND_STREAM]] + [[w] for w in writes]:
                script += ["msg 0 %d float %s" % w for w in lead]
                for text in [t for t in probes for _ in range(2)] if dealt else probes * 2:
                    calls.append(text)
                    atoms = text.split()[0 if sel == "anything" else 1:]
                    wants.append(listsends_predict(dealt, dict(vector=vec, outlets=outs, n=len(atoms), atoms=atoms,
                                                               writes=[w for w in lead if w[0]])) if dealt else None)
                    script += ["describe 0", "mark", "msg 0 0 %s" % text, "describe 0", "mark"]
            rows = run_script(exe, script)
            if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
                raise Refused("symatoms: the constructor failed for `%s %s`" % (name, vec))
            marks = [i for i, r in enumerate(rows) if r[0] == "mark"]
            peak = {}
            for k, text in enumerate(calls):
                a, b = marks[2 * k], marks[2 * k + 1]
                before = [r for r in rows[:a] if r[0] == "d" and r[1].startswith("heap_hi ")][-1:]
                # the names the probe gave: its symbol atoms, the `anything` slot's selector among them
                given = {w for w in text.split()[0 if sel == "anything" else 1:] if not is_float_atom(w)}
                why = symatoms_fits(before + rows[a + 1:b], d["outlets"], shapes, given, slack, parts,
                                    message_forms(text, sels), wants[k])
                after = [int(describe_rows([r])["heap_hi"]) for r in rows[a + 1:b]
                         if r[0] == "d" and r[1].startswith("heap_hi ")][-1:]
                if dealt and calls[max(k - 1, 0):k] != [text]:
                    # `heap_hi` is a high-water mark: a longer message since this one was last sent raises it
                    peak.pop(text, None)
                if not why and after and after[0] > peak.setdefault(text, after[0]):
                    why = "it keeps heap (%d -> %d bytes over two calls)" % (peak[text], after[0])
                if why:
                    return "`%s` into `%s %s`: %s" % (text, name, vec, why)
        return None

    words, notes = [], []
    for sel in slots:
        if rule and sel != "symbol":
            why = unfit(sel, symatoms_dealt_probes(sel, sels), rule)
            if why:
                notes.append("symatoms `%s`: not admitted: %s" % (sel, why))
            else:
                words.append("%s=*" % escape_selector(sel))
            continue
        lead, tail = (default, default_star) if sel == "anything" else ([], [])
        why = ("it allocates (a `msgheap` entry)" if sel in msgheap_sels
               else unfit(sel, symatoms_probes(sel, sels) + lead))
        if why:
            notes.append("symatoms `%s`: not admitted: %s" % (sel, why))
            continue
        star = symatoms_star_probes(sel, sels) + tail if shapes or parts else []
        past = unfit(sel, star) if star else "no probe"
        if past is None:
            words.append("%s=*" % escape_selector(sel))
            continue
        if star:
            notes.append("symatoms `%s`: atom 0 only: %s" % (sel, past))
        words.append("%s=0" % escape_selector(sel))
    return " ".join(words), notes


# The `outshapes` measurement (docs/DESIGN-externals.md 2.13): the bounds of one outlet's line, which the compiler's
# reader holds too (ext.rs `OUTSHAPE_ATOMS_MAX`, `OUTSHAPES_MAX`): a shape's atoms (the outlet hook's buffer,
# PDLANG_EXT_OUTLET_MAX) and the shapes of one outlet
OUTSHAPE_ATOMS_MAX = 64
OUTSHAPES_MAX = 32
# the bytes a shape's selector may not hold: the line's own separators
OUTSHAPE_SEPARATORS = ",:="
# the name a second run gives in place of each probe's symbol `x`: a symbol out that follows it is one the class was
# given (`s`), one that stays the same is a constant of its C (`c`), any other one it made (`n`)
OUTSHAPE_RENAME = ("x", "w")


def outshape_atoms(types):
    """The `<atoms>` of a shape from its atoms' codes in order (`f`, `s`, `n` or `c<name>`): runs of `f`, `s` and `n`
    as `<code><n>`, a `c<name>` each on its own, the entries joined by `+` (`f2+cfoo+f1`), `-` for none."""
    out = []
    for t in types:
        if out and t in "fsn" and out[-1][0] == t:
            out[-1] = (t, out[-1][1] + 1)
        else:
            out.append((t, 1))
    return "+".join(("%s%d" % w) if w[0] in "fsn" else w[0] for w in out) or "-"


def outprobe_set(extra):
    """The probe set of a manifest's `outprobes` lines (`extra`, [(selector, [vector])]), as `send_sets` gives one:
    each message once into the first inlet, in the lines' order; None for no line."""
    if not extra:
        return None
    return ("outprobes", [(0, " ".join([sel] + expand_vector(v)), "short") for sel, vs in extra for v in vs])


def outshape_sets(exe, d, extra=None):
    """The probe sets of the `outshapes` measurement: `send_sets`' and the `outprobes` lines' (`extra`,
    `outprobe_set`), each probe of the `anything` slot sent under the name `anything_name` gives (a name that is no
    method, as Pd's `pd_typedmess` hands such a message to the slot) in place of the selector `anything`, which a
    class sending its selector on would echo as if a constant of its C."""
    sets = send_sets(exe, d)
    if outprobe_set(extra):
        sets.append(outprobe_set(extra))
    any_name = anything_name([method_selector(m) for m in d["methods"]])
    if any_name is None:
        return sets
    return [(label, [(i, " ".join([any_name if w[0] == "anything" else w[0]] + w[1:]), kind)
                     for i, text, kind in probes for w in [text.split()]]) for label, probes in sets]


def outshape_runs(exe, name, vectors, d, rename, extra=None, inlet_values=None):
    """The typed emit rows of the `sends` sequence and probes (`outshape_sets`, one instance per set, each sent each of
    SEND_INLET_VALUES' state, or `inlet_values`', and its probes once), and of the `outprobes` lines' messages
    (`extra`, `outprobe_set`: one instance more), over every creation vector, as (vector, outlet, selector, [(type,
    value)]) in the order the class sent them; with `rename` each probe's symbol atom OUTSHAPE_RENAME[0] is
    OUTSHAPE_RENAME[1], its selector too (the `anything` slot's name)."""
    sets = outshape_sets(exe, d, extra)
    if rename:
        old, new = OUTSHAPE_RENAME
        # a method's own selector is never renamed: only the `anything` slot's name, which is no method
        keep = {method_selector(m) for m in d["methods"]}
        sets = [(label, [(i, " ".join(new if a == old and (k or a not in keep) else a
                                      for k, a in enumerate(text.split())), kind)
                         for i, text, kind in probes]) for label, probes in sets]
    inlets = d["inlets"]
    out = []
    for vec in vectors:
        for value in SEND_INLET_VALUES if inlet_values is None else inlet_values:
            for first in range(0, max(len(sets), 1), DESCRIBE_INSTANCES):
                part = sets[first:first + DESCRIBE_INSTANCES]
                script = ["reset 48000 64 0", "setup"] + ["new %s %s" % (name, vec)] * len(part)
                for inst, (_, probes) in enumerate(part):
                    script += ["msg %d %d float %s" % (inst, i, value) for i in range(1, len(inlets)) if value]
                    script += ["msg %d 0 float %s" % (inst, f) for f in SEND_STREAM]
                    script += [probe_line(inst, inlet, text) for inlet, text, _ in probes]
                for r in run_script(exe, script, typed=True):
                    if r[0] == "emit":
                        atoms = [tuple(a.split(":", 1)) for a in r[5:]]
                        if any(len(a) != 2 or a[0] not in "fs" for a in atoms):
                            raise Refused("outshapes: outlet %s sends an atom that is neither a float nor a symbol"
                                          % r[2])
                        out.append((vec, int(r[2]), r[4], atoms))
    return out


def measure_outshapes(exe, name, vectors, d, extra=None, inlet_values=None):
    """The `outshapes` value of a class its manifest lists under `outshapes` (ext.rs `ExtClass::outshapes`; format 16):
    `<outlet>=<shape>[,<shape>...]` per outlet that sends, in outlet order, each shape `<selector>:<atoms>`
    (`outshape_atoms`), the distinct (selector, atom types) pairs in the order the class first sent them under the
    `sends` sequence and probes and the manifest's `outprobes` messages (`extra`; `outshape_runs`, `inlet_values` the
    state's values past the first inlet). A symbol atom is `s` when its name is one the probes or the creation
    atoms gave, `c<name>` when a second run whose probes give another name sends it the same, else `n`; a selector
    likewise is `(s)` when it is a name the probes gave and the second run sends the other name in its place
    (`symbol2any`'s echo), itself when the second run sends it the same, else `(n)` (a line holding either is
    OUTSHAPES_SEL_FORMAT). Refused for a constant selector holding OUTSHAPE_SEPARATORS (or empty), a shape of more
    than OUTSHAPE_ATOMS_MAX atoms, more than OUTSHAPES_MAX shapes on an outlet, or a class with no `sends` line."""
    any_name = anything_name([method_selector(m) for m in d["methods"]])
    given = {a for v in vectors for a in v.split() if not is_float_atom(a)}
    given |= {a for _, probes in outshape_sets(exe, d, extra) for _, text, _ in probes for w in [text.split()]
              for a in w[0 if w[0] == any_name else 1:] if not is_float_atom(a)}
    first = outshape_runs(exe, name, vectors, d, False, extra, inlet_values)
    again = outshape_runs(exe, name, vectors, d, True, extra, inlet_values)
    if len(again) != len(first):
        # the renamed run sent other messages: no symbol of it is known to be a constant
        again = [None] * len(first)
    old, new = OUTSHAPE_RENAME
    shapes = {}
    for (vec, o, sel, atoms), other in zip(first, again):
        if len(atoms) > OUTSHAPE_ATOMS_MAX:
            raise Refused("outshapes: outlet %d sends %d atoms, past the %d of a shape" % (o, len(atoms),
                                                                                       OUTSHAPE_ATOMS_MAX))
        # the selector: a name the probes gave that follows the renamed run, one that stays the same, or one made
        sel_given = sel in given and other is not None and other[1:3] == (o, new if sel == old else sel)
        if sel_given:
            word = "(s)"
        elif other is None and sel in given:
            word = "(n)"
        elif other is None or other[1:3] == (o, sel):
            if not sel or any(c in sel for c in OUTSHAPE_SEPARATORS) or escape_selector(sel) != sel:
                raise Refused("outshapes: outlet %d sends the selector `%s`, which the line cannot hold" % (o, sel))
            word = sel
        else:
            word = "(n)"
        same = (other is not None and other[1] == o and (sel_given or other[2] == sel)
                and len(other[3]) == len(atoms))
        types = []
        for i, (t, v) in enumerate(atoms):
            if t == "f":
                types.append("f")
            elif v in given:
                types.append("s")
            elif same and other[3][i] == (t, v):
                if not v or any(c in v for c in OUTSHAPE_SEPARATORS + "+") or escape_selector(v) != v:
                    raise Refused("outshapes: outlet %d sends the constant symbol `%s`, which the line cannot hold"
                                  % (o, v))
                types.append("c" + v)
            else:
                types.append("n")
        shape = "%s:%s" % (word, outshape_atoms(types))
        seen = shapes.setdefault(o, [])
        if shape not in seen:
            seen.append(shape)
    for o, seen in shapes.items():
        if len(seen) > OUTSHAPES_MAX:
            raise Refused("outshapes: outlet %d sends %d shapes, past the %d of an outlet" % (o, len(seen), OUTSHAPES_MAX))
    if not shapes:
        raise Refused("its manifest lists it under `outshapes`, and no probe sends from an outlet")
    return " ".join("%d=%s" % (o, ",".join(shapes[o])) for o in sorted(shapes))


def echo_outlets(value, outlets):
    """The outlets, a set of indices, the `echoparts` value `value` (None or empty: no line) gives a box of the outlets
    `outlets`: `*` every one, else those it names."""
    words = [w for w in (value or "").split() if w != "whole"]
    return set(range(len(outlets))) if words == ["*"] else {int(w) for w in words}


def echo_calls(exe, name, vectors, d, extra=None, inlet_values=None):
    """What a class sends for its `echoparts` measurement at the creation vectors `vectors`, whose lets `d` describes:
    ({outlet: whether each of its messages was its call's message whole (`is_echo_whole`)}, {outlet: its first message
    that is no part of its call's}). The calls: the probes of `outshape_sets` (the `sends` probes and the manifest's
    `outprobes` messages `extra`) and `symatoms_default_probes`' ones, each twice in a row (`changed` sends a message
    it gets again from another outlet), a fresh instance per set, creation vector and value of SEND_INLET_VALUES (or
    `inlet_values`) into the inlets past the first, after SEND_STREAM's floats, which are calls too, and before as
    many more floats as the box has outlets (`robin` sends from each in turn)."""
    sels = [method_selector(m) for m in d["methods"]]
    sets = [probes for _, probes in outshape_sets(exe, d, extra)]
    sets.append([(0, text, "short") for probes in symatoms_default_probes(sels) for text in probes])
    stream = [(0, "float " + f, "short") for f in SEND_STREAM]
    whole, bad = {}, {}
    for vec in vectors:
        for value in SEND_INLET_VALUES if inlet_values is None else inlet_values:
            state = [(i, "float " + value, "short") for i in range(1, len(d["inlets"])) if value]
            for probes in sets:
                calls = state + stream + [p for p in probes for _ in range(2)]
                calls += [(0, "float %d" % k, "short") for k in range(len(d["outlets"]))]
                script = ["reset 48000 64 0", "setup", "new %s %s" % (name, vec), "mark"]
                for inlet, text, _ in calls:
                    script += [probe_line(0, inlet, text), "mark"]
                rows = run_script(exe, script, typed=True)
                if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
                    raise Refused("echoparts: the constructor failed for `%s %s`" % (name, vec))
                marks = [i for i, r in enumerate(rows) if r[0] == "mark"]
                for k, (_, text, _) in enumerate(calls):
                    forms = message_forms(text, sels)
                    for r in rows[marks[k] + 1:marks[k + 1]]:
                        if r[0] != "emit":
                            continue
                        o, atoms = int(r[2]), [tuple(a.split(":", 1)) for a in r[5:]]
                        whole[o] = whole.get(o, True) and is_echo_whole(forms, r[4], atoms)
                        if (any(a[0] not in "fs" for a in atoms)
                                or not any(is_echo_part(words, r[4], atoms) for words in forms)):
                            bad.setdefault(o, "`%s` into `%s %s`: it sends `%s`" % (
                                text, name, vec, " ".join([r[4]] + [a[-1] for a in atoms])))
    return whole, bad


def measure_echoparts(exe, name, vectors, d, extra=None, rows=()):
    """The `echoparts` value of a class its manifest lists under `echoparts` (ext.rs `ExtClass::echoparts`; format 19):
    the outlets, ascending, that send and each of whose messages is a part of the message its call got
    (`is_echo_part`, `echo_calls`), then `whole` when each is that message whole (format ECHOPARTS_WHOLE_FORMAT, as
    `*` is). For a class with `letshapes` rows (`rows`, each row's creation vectors and inlet values,
    `letshape_points`) the outlets are `*`, every one of every box, when each
    outlet of the class's lines and of each row was measured so, else there is no line. Returned with a note per
    outlet left out, naming its first message that is no part, or that no probe sent from it."""
    whole, bad = echo_calls(exe, name, vectors, d, extra)
    if not whole:
        raise Refused("its manifest lists it under `echoparts`, and no probe sends from an outlet")
    notes = ["echoparts: outlet %d sends no part of the message: %s" % (o, bad[o]) for o in sorted(bad)]
    good = sorted(set(whole) - set(bad))
    if not rows:
        words = [str(o) for o in good]
        return " ".join(words + ["whole"] * bool(good and all(whole[o] for o in good))), notes
    every = all(whole.values())
    boxes = [(vectors[0], d, whole, bad)]
    for vecs, values in rows:
        e = shape_describe(exe, name, vecs[0])
        row_whole, row_bad = echo_calls(exe, name, vecs, e, extra, values)
        every = every and all(row_whole.values())
        boxes.append((vecs[0], e, row_whole, row_bad))
        notes += ["echoparts: outlet %d sends no part of the message: %s" % (o, row_bad[o]) for o in sorted(row_bad)]
    notes += ["echoparts: no probe sends from outlet %d of `%s %s`" % (o, name, vec)
              for vec, e, sent, _ in boxes for o in range(len(e["outlets"])) if o not in sent]
    return "" if notes else "* whole" if every else "*", notes


# The `stored` measurement (docs/DESIGN-externals.md 2.13, "Messages stored and sent later"): the messages each inlet
# is sent, one of every form the compiler's model tells apart (ext_q.rs `kept_message`), names at every atom among
# them, and one of the outlet hook's most atoms (OUTSHAPE_ATOMS_MAX) under each selector; `STORED_SET` for a class
# with a `set` method; `STORED_LEAD` before each opens and closes a class that sends from its clock.
STORED_PROBES = ("float 3", "list 1 2 3", "x 4", "y", "symbol z", "list x 5 y", "list 1 y 3", "list 1 2 z", "list x",
                 "x y 2", "x 1 y", "x y z", "bang", "list", "list 5", "list " + " ".join(["7"] * OUTSHAPE_ATOMS_MAX),
                 "x " + " ".join(["7"] * OUTSHAPE_ATOMS_MAX))
STORED_SET = ("set 7", "set 7 8 x", "set", "set u 9 v", "set y", "set symbol v", "set list 5", "set list", "set float 5",
              "set bang")
STORED_LEAD = "x 1"
# the ms between two runs of the clocks: past what a class of the probed creation vectors waits
STORED_WAIT_MS = 1000


def kept_message(text, bang, takes_set):
    """The message `text` makes a class keep, as (selector, [(type, value)]), its floats as `%.9g`, by the rules of the
    compiler (ext_q.rs `kept_message`): the empty list a bang, a list of one atom its `float` or `symbol` message;
    after `set` (`takes_set`) the message as it is spelt, `set float ...` the float the class held (its value None).
    None when it keeps nothing: `set` alone, or a bang not kept (`bang` false)."""
    def typed(words):
        return [("f", "%.9g" % float(a)) if is_float_atom(a) else ("s", a) for a in words]

    def as_list(atoms):
        if not atoms:
            return ("bang", []) if bang else None
        return ({"f": "float", "s": "symbol"}[atoms[0][0]] if len(atoms) == 1 else "list", atoms)

    w = text.split()
    if w[0] == "set" and takes_set:
        if len(w) == 1:
            return None
        if is_float_atom(w[1]):
            return as_list(typed(w[1:]))
        if w[1] in ("bang", "float"):
            return ("bang", []) if w[1] == "bang" else ("float", [("f", None)])
        return (w[1], typed(w[2:3] if w[1] == "symbol" else w[2:]))
    if w[0] == "bang":
        return as_list([])
    return as_list(typed(w[1:])) if w[0] == "list" else (w[0], typed(w[1:]))


def stored_misfit(events, clock, pairs, bang, takes_set, zero):
    """The index of the first of the `events` of one instance that does not fit, and why: [(what, inlet, text, [(outlet, selector, atoms)])] in order with `what` `msg` or
    `clock`, against a class of the `stored` line of these fields (`pairs` its {outlet: inlet}); None when all fit. A `call` class sends from each outlet, on each call but a `set`, what its inlet holds, and nothing where
    it holds nothing; a `clock` class on a call the call's own message or nothing, and from a clock what the inlet
    holds or nothing."""
    def same(got, want):
        return want is not None and got[0] == want[0] and len(got[1]) == len(want[1]) and all(
            a[0] == b[0] and (b[1] is None or a[1] == b[1]) for a, b in zip(got[1], want[1]))

    held = {i: (("float", [("f", "0")]) if zero else None) for i in pairs.values()}
    for k, (what, inlet, text, sent) in enumerate(events):
        own = kept_message(text, bang, takes_set) if what == "msg" else None
        silent = what == "msg" and takes_set and text.split()[0] == "set"
        if own is not None or silent:
            if inlet in held:
                held[inlet] = own
        where = "`%s` into inlet %s" % (text[:40], inlet) if what == "msg" else "a clock"
        for o, i in pairs.items():
            got = [(sel, atoms) for at, sel, atoms in sent if at == o]
            want = own if clock and what == "msg" and inlet == i else held[i]
            if clock and what == "msg" and inlet != i or not clock and what == "clock" or silent:
                want = None
            if not clock and (len(got) != (want is not None)) or len(got) > 1 or got and not same(got[0], want):
                return k, "%s: outlet %d sends %s, not %s" % (
                    where, o, " and ".join("`%s`" % " ".join([s] + [a[1] for a in at])[:40] for s, at in got) or "nothing",
                    "`%s`" % " ".join([want[0]] + [str(a[1]) for a in want[1]])[:40] if want else "nothing")
        if any(o not in pairs for o, _, _ in sent):
            return k, "%s: outlet %d sends, which keeps no inlet's message" % (
                where, next(o for o, _, _ in sent if o not in pairs))
    return None


def kept_whole(text, methods):
    """The message `text` makes an inlet of the methods `methods` keep in a class of a `stored bang` line, as
    `kept_message` writes one, by the rules of the compiler (ext_q.rs `kept_whole`): the message as Pd's defaults hand
    it to an `anything` method, a list of one atom a list. None for a bang or the empty list where a `bang` method
    takes them."""
    w = text.split()
    if w in (["bang"], ["list"]) and "bang" in methods:
        return None
    return w[0], [("f", "%.9g" % float(a)) if is_float_atom(a) else ("s", a) for a in w[1:]]


def created_message(vec):
    """The message the creation atoms `vec` spell, as `kept_whole` writes one: led by a name that name's, one float a
    float, more a list, no atom the empty selector (ext_q.rs `created_message`)."""
    w = vec.split()
    if not w:
        return "", []
    lead = [] if not is_float_atom(w[0]) else ["float"] if len(w) == 1 else ["list"]
    return kept_whole(" ".join(lead + w), [])


def stored_bang_misfit(events, vec, methods, args, sent, echo):
    """`stored_misfit` for a `stored bang` line: the `events` of an instance of the creation atoms `vec` (`args`: the
    message they spell is the first kept) whose inlets have the methods `methods` ({inlet: selectors}). A bang into
    the first inlet, or the empty list, sends what was kept last from each outlet of `sent`; another message there is
    kept, and sent itself once at most from one of `sent` or `echo`; one into another inlet is kept and sends nothing."""
    held = created_message(vec) if args else None
    for k, (_, inlet, text, out) in enumerate(events):
        own = kept_whole(text, methods[inlet])
        got = [(o, (sel, atoms)) for o, sel, atoms in out]
        if inlet == 0 and own is None:
            fits = got == [(o, held) for o in sorted(sent, reverse=True) if held is not None]
        else:
            held = own if own is not None else held
            fits = not got or inlet == 0 and len(got) == 1 and got[0][0] in sent | echo and got[0][1] == own
        if not fits:
            return k, "`%s` into inlet %s: it sends %s" % (text[:40], inlet, " and ".join(
                "`%s` from outlet %d" % (" ".join([m[0]] + [a[1] for a in m[1]])[:40], o) for o, m in got) or "nothing")
    return None


def measure_stored_bang(exe, name, vectors, d, heap_msg, echo):
    """`measure_stored` for a class with a `bang` method and no `list` one: `bang <map> [args]` (format
    STORED_BANG_FORMAT), each outlet a bang sends from mapped to each control inlet, when `stored_bang_misfit` fits a
    bang on a fresh instance of each creation vector and then each of STORED_PROBES, twice and before a bang, into each
    of those inlets. `echo` are the outlets of the class's `echoparts` line."""
    runs, sent = [], set()
    for vec in vectors:
        e = shape_describe(exe, name, vec)
        ins = [i for i, t in enumerate(e["inlets"]) if t == "c"]
        asks = [(0, "bang")] + [a for i in ins for p in STORED_PROBES for a in ((i, p), (i, p), (0, "bang"))]
        events, note = stored_events(exe, name, vec, asks, heap_msg)
        if note:
            return None, [], note
        methods = {i: [method_selector(m) for m in (e["proxies"][i]["methods"] if i in e["proxies"] else e["methods"])]
                   for i in ins}
        sent |= {o for _, i, text, out in events if i == 0 and kept_whole(text, methods[0]) is None for o, _, _ in out}
        runs.append((vec, events, ins, methods))
    why = (-1, "a bang sends nothing")
    for args in (False, True) if sent else ():
        bad = next(((m[0], "`%s %s`: %s" % (name, vec, m[1])) for vec, ev, _, methods in runs
                    for m in [stored_bang_misfit(ev, vec, methods, args, sent, echo)] if m), None)
        if bad is None:
            pairs = ",".join("%d=%d" % (o, i) for o in sorted(sent) for i in runs[0][2])
            slots = ["%s=*" % s for s in ("symbol", "anything") if s in runs[0][3][0]]
            return " ".join(["bang", pairs] + ["args"] * args), slots, None
        why = max(why, bad, key=lambda w: w[0])
    return None, [], "stored: no line gives what it sends: " + why[1]


def stored_events(exe, name, vec, asks, heap_msg):
    """The events of one instance of `name vec` sent `asks`, each (inlet, message) or (None, None) for a run of the
    clocks STORED_WAIT_MS later, as `stored_misfit` reads them, and None; or None and the note naming the first call
    that fails or posts, or the heap taken past `heap_msg`."""
    script, now = ["reset 48000 64 0", "setup", "new %s %s" % (name, vec), "describe 0", "mark"], 0
    for inlet, text in asks:
        if text is None:
            now += STORED_WAIT_MS
        script += ["clocks %d" % now if text is None else "msg 0 %d %s" % (inlet, text), "mark"]
    rows = run_script(exe, script + ["describe 0"], typed=True)
    marks = [i for i, r in enumerate(rows) if r[0] == "mark"]
    if len(marks) != len(asks) + 1:
        raise Refused("stored: the probes of `%s %s` do not run" % (name, vec))
    events = []
    for k, (inlet, text) in enumerate(asks):
        part = rows[marks[k] + 1:marks[k + 1]]
        for r in part:
            if r[0] == "post" or r[0] == "msg" and r[1] != "ok":
                return None, "stored: `%s` into inlet %s of `%s %s`: %s" % (
                    (text or "")[:40], inlet, name, vec, "it posts `%s`" % ": ".join(r[2:]) if r[0] == "post" else "it fails")
        events.append(("clock" if text is None else "msg", inlet, text or "",
                       [(int(r[2]), r[4], [tuple(a.split(":", 1)) for a in r[5:]]) for r in part if r[0] == "emit"]))
    heap = [int(describe_rows([r])["heap_hi"]) for r in rows if r[0] == "d" and r[1].startswith("heap_hi ")]
    if heap[-1] - heap[0] > heap_msg:
        return None, "stored: `%s %s` takes heap past its `heap_msg` (%d -> %d bytes)" % (name, vec, heap[0], heap[-1])
    return events, None


def measure_stored(exe, name, vectors, d, heap_msg=0, echo=()):
    """The `stored` value of a class its manifest lists under `stored` (ext.rs `Stored`; format 20): `<when> <map> [bang]
    [set] [zero]`, the first line whose model (`stored_misfit`) gives every message out of the class under
    STORED_PROBES (and STORED_SET) into each of its control inlets that takes any message, each after STORED_LEAD and
    before a bang into the first inlet, the clocks run between them, on a fresh instance of each creation vector.
    `<map>` is `*=*` for as many outlets as such inlets, two or more, else `0=0`; `clock` is tried for a class with a
    clock and needs a message from one. A probe that fails, posts or takes more than the class's `heap_msg` past the
    heap before it is a misfit. Returned with the slots whose messages hold names at every atom (`symatoms` entries;
    `symbol=0`) and a note, or None and the note naming the first misfit. A class with a `bang` method and no `list` one
    is `measure_stored_bang`'s, `echo` the outlets of its `echoparts` line."""
    sels = [method_selector(m) for m in d["methods"]]
    if "bang" in sels and "list" not in sels:
        return measure_stored_bang(exe, name, vectors, d, heap_msg, set(echo))
    takes_set = "set" in sels
    clocks = int(d["clocks"])
    runs = []
    for vec in vectors:
        e = shape_describe(exe, name, vec)
        ins = [i for i, t in enumerate(e["inlets"]) if t == "c"]
        asks = [(0, "bang")] + [a for i in ins for p in STORED_PROBES + (STORED_SET if takes_set else ())
                                for a in ((i, STORED_LEAD), (0 if p == "bang" else i, p), (None, None), (0, "bang"), (None, None))]
        events, note = stored_events(exe, name, vec, asks, heap_msg)
        if note:
            return None, [], note
        outs = len(e["outlets"])
        runs.append((vec, events, {o: o for o in range(outs)} if outs == len(ins) > 1 else {0: 0}))
    whole = {len(p) > 1 for _, _, p in runs}
    if len(whole) > 1:
        return None, [], "stored: its creation vectors have both one outlet that sends what an inlet keeps and several"
    # the misfit of the line that gives the most of the messages
    why = (-1, "nothing is sent")
    for clock in [False] + [True] * (clocks > 0):
        if clock and not any(w == "clock" and sent for _, ev, _ in runs for w, _, _, sent in ev):
            continue
        for bang, zero in ((False, False), (False, True), (True, False), (True, True)):
            bad = next(((m[0], "`%s %s`: %s" % (name, vec, m[1])) for vec, ev, pairs in runs
                        for m in [stored_misfit(ev, clock, pairs, bang, takes_set, zero)] if m), None)
            if bad is None:
                slots = ["%s=%s" % (s, "0" if s == "symbol" else "*")
                         for s in ("symbol", "list", "anything") + (("set",) if takes_set else ()) if s in sels]
                line = ["clock" if clock else "call", "*=*" if whole == {True} else "0=0"]
                return " ".join(line + ["bang"] * bang + ["set"] * takes_set + ["zero"] * zero), slots, None
            why = max(why, bad, key=lambda w: w[0])
    return None, [], "stored: no line gives what it sends: " + why[1]


def send_batch(exe, name, vec, value, rep, sets, inlets, got, lengths, one_atom):
    """One describe run of `measure_sends`: an instance of `name vec` per entry of `sets`, each sent the state-building
    sequence `rep` times and then its probes. `got` gets, per (set label, outlet), the most messages one probe sent from
    that outlet, as {"short": n, "long": n} by the probe's kind; `lengths` and `one_atom` are `measure_sends`'s."""
    script = ["reset 48000 64 0", "setup"] + ["new %s %s" % (name, vec)] * len(sets)
    meta, atoms = [], []
    for inst, (label, probes) in enumerate(sets):
        for _ in range(rep):
            script += ["msg %d %d float %s" % (inst, i, value) for i in range(1, len(inlets)) if value]
            script += ["msg %d 0 float %s" % (inst, f) for f in SEND_STREAM]
            # one message per inlet past the first (none for a class with no inlet, closebang)
            extra = max(len(inlets) - 1, 0) if value else 0
            meta += [None] * (extra + len(SEND_STREAM))
            atoms += [(inst, 1)] * (extra + len(SEND_STREAM))
        for inlet, text, kind in probes:
            script.append(probe_line(inst, inlet, text))
            meta.append((label, kind))
            atoms.append((inst, max(len(text.split()) - 1, 0)))
    calls, cur, cur_lens, wide = [], {}, [], set()
    for r in run_script(exe, script):
        if r[0] == "emit":
            cur[int(r[2])] = cur.get(int(r[2]), 0) + 1
            cur_lens.append((int(r[2]), len(r) - 5))
            if lengths is not None:
                lengths.setdefault(int(r[2]), set()).add(len(r) - 5)
        elif r[0] in ("msg", "call"):
            calls.append(cur)
            # an instance that got a message of two or more atoms may hold it (a later bang sends it again)
            inst, n_atoms = atoms[len(calls) - 1]
            if n_atoms > 1:
                wide.add(inst)
            elif one_atom is not None and inst not in wide:
                for o, n in cur_lens:
                    one_atom.setdefault(o, set()).add(n)
            cur, cur_lens = {}, []
    for m, c in zip(meta, calls):
        if m is None:
            continue
        for o, n in c.items():
            e = got.setdefault((m[0], o), {"short": 0, "long": 0})
            e[m[1]] = max(e[m[1]], n)


def send_sets(exe, d):
    """The probe sets of `measure_sends` for the class described by `d`, as (label, probes): one per method (labelled by
    its selector), per proxy inlet method (labelled (inlet, selector)) and per inlet past the first that is no method's
    (labelled `@<inlet>`, probed with SEND_FLOATS)."""
    inlets = d["inlets"]
    proxies = d.get("proxies", {})
    sets = [(t.partition("(")[0], send_probes(t, inlets)) for t in d["methods"] if t != "(none)"]
    # the method that reads the tables it names is probed naming the probe tables (`table_probe_messages`)
    if exe in TABLE_METHOD_PROBES:
        tsel, msgs = TABLE_METHOD_PROBES[exe]
        sets = [(s, [(0, " ".join([tsel] + atoms), kind) for kind, atoms in msgs] if s == tsel else ps)
                for s, ps in sets]
    method_inlets = {i for _, ps in sets for i, _, _ in ps if i is not None and i > 0}
    # a proxy inlet's methods are probed through it, as the class's are through the first inlet (labelled (inlet, selector))
    for k, p in sorted(proxies.items()):
        sets += [((k, t.partition("(")[0]), [(k, text, kind) for _, text, kind in send_probes(t, [])]) for t in p.get("methods", [])]
    sets += [("@%d" % i, [(i, "float " + v, "short") for v in SEND_FLOATS]) for i in range(1, len(inlets))
             if i not in method_inlets and i not in proxies]
    return sets


def measure_sends(exe, name, vectors, d, lengths=None, one_atom=None, inlet_values=None, first_reach=False, alone=False):
    """The `sends` value of a control class: `<selector>=<outlet>:<count>[,<outlet>:<count>...]` per method, in the order of the
    `methods` line (`<selector>=none` for a method that sends nothing), the count being the most messages one call sends from
    that outlet or `unbounded`, the largest over the creation-argument `vectors`. A float to an inlet that is not a method's sends
    nothing in every class so far; one that does is refused, for the line has no word for it. `d` is the class's description.
    `lengths`, when given, collects the atom count of every message sent, as {outlet: {count, ...}}, for `list_outlets`; `one_atom`
    the same for the calls whose own message carries at most one atom (a bang, a float, a list of one or none) on an instance
    that has had no longer message, which is what a class sends for the path a float or a bang takes (`scale` sends as many
    atoms as the list it got, a bang or an empty list included, as it keeps the last one). `inlet_values` replaces
    SEND_INLET_VALUES, the values the state-building sequence writes to the inlets past the first; with `first_reach` an
    outlet's count grows only when it is not 0 after the short list, or after one round of state (a count going from 0
    to 1 is an outlet first reached by the longer list or the later rounds, not one that grows): a `letshapes` row's
    measurement (`measure_letshapes`). With `alone` each probe is also sent to an instance that got nothing before it: a
    list into `chance` replaces the weights its creation atoms gave, by which its bang picks the outlet
    (`measure_table_lets`)."""
    tokens = d["methods"]
    inlets = d["inlets"]
    proxies = d.get("proxies", {})
    sets = send_sets(exe, d)
    singles = [(label, [p]) for label, probes in sets for p in dict.fromkeys(probes)] if alone else []
    most = {}
    for vec in vectors:
        got = {}
        for first in range(0, len(singles), DESCRIBE_INSTANCES):
            send_batch(exe, name, vec, None, 0, singles[first:first + DESCRIBE_INSTANCES], inlets, got, lengths, one_atom)
        for key, e in got.items():
            if most.get(key) != "unbounded":
                most[key] = max(most.get(key, 0), *e.values())
        for value in SEND_INLET_VALUES if inlet_values is None else inlet_values:
            by_rep = {}
            for rep in (1, SEND_REPEAT):
                got = {}
                # one instance per set, at most DESCRIBE_INSTANCES of them in one run (a class with none runs once)
                for first in range(0, max(len(sets), 1), DESCRIBE_INSTANCES):
                    send_batch(exe, name, vec, value, rep, sets[first:first + DESCRIBE_INSTANCES], inlets, got, lengths, one_atom)
                by_rep[rep] = got
            zero = {"short": 0, "long": 0}
            for key in set(by_rep[1]) | set(by_rep[SEND_REPEAT]):
                once, again = by_rep[1].get(key, zero), by_rep[SEND_REPEAT].get(key, zero)
                grows = (any(e["long"] > e["short"] and (e["short"] or not first_reach) for e in (once, again))
                         or max(again.values()) > max(once.values()) and (max(once.values()) or not first_reach))
                old = most.get(key, 0)
                most[key] = "unbounded" if grows or old == "unbounded" else max(old, *once.values(), *again.values())
    for label, o in most:
        if isinstance(label, str) and label.startswith("@"):
            raise Refused("a float to inlet %s sends from outlet %d, and the `sends` line holds only methods" % (label[1:], o))
    words = []

    def word(label, head):
        outs = sorted(o for (s, o) in most if s == label)
        words.append("%s=%s" % (head, ",".join("%d:%s" % (o, most[(label, o)]) for o in outs) if outs else "none"))
    for t in tokens:
        if t != "(none)":
            word(t.partition("(")[0], escape_selector(t.partition("(")[0]))
    # a proxy method's entry is `<inlet>:<selector>=...` (a selector writes `:` escaped)
    for k, p in sorted(proxies.items()):
        for t in p.get("methods", []):
            sel = t.partition("(")[0]
            word((k, sel), "%d:%s" % (k, escape_selector(sel)))
    return " ".join(words) or "(none)"


# Pd's `LB_CLOSE` (g_canvas.h): the argument of the `loadbang` call `canvas_closebang` makes to each box of a sub-patch or an
# abstraction when it closes (src/g_canvas.c `canvas_closebang`, from `glist_delete`).
LB_CLOSE = 2


def measure_close_sends(exe, name, vectors, methods):
    """The `close_sends` value of a class with a `loadbang` method: what Pd's close-time call, `loadbang` with LB_CLOSE, sends,
    in the `sends` form (`loadbang=<outlet>:<count>[,...]`, the most messages one call sends from each outlet over the
    creation-argument `vectors`, a fresh instance each); None when the class has no such method or the call sends nothing."""
    if "loadbang" not in [t.partition("(")[0] for t in methods]:
        return None
    most = {}
    for vec in vectors:
        got = {}
        for r in run_script(exe, ["reset 48000 64 0", "setup", "new %s %s" % (name, vec), probe_line(0, None, "loadbang %d" % LB_CLOSE)]):
            if r[0] == "emit":
                got[int(r[2])] = got.get(int(r[2]), 0) + 1
            elif r[0] == "call" and r[1:] != ["ok"]:
                raise Refused("the `loadbang` call with LB_CLOSE did not run (`call %s`)" % " ".join(r[1:]))
        for o, n in got.items():
            most[o] = max(most.get(o, 0), n)
    if not most:
        return None
    return "loadbang=" + ",".join("%d:%d" % (o, most[o]) for o in sorted(most))


# The most atoms one message out of an outlet carries to the queue: the runtime's outlet hook buffer (`PDLANG_EXT_OUTLET_MAX` in
# externals/extrt/extrt.c) and `LIST_OUTLET_MAX` in crates/pdlang-control/src/control/ext.rs.
LIST_OUTLET_MAX = 64


# The blocks `measure_perform_lists` runs after each float: 64 blocks of 64 samples at 48 kHz, 85 ms, past a fade of the
# default length (`xgate~`'s `time` 0, one sample) and of the vectors' own.
PERFORM_LIST_TICKS = 64


def measure_perform_lists(exe, name, vectors, d):
    """The atom counts of the messages a class with signal lets sends from its perform routine or from a clock out of its
    message outlets, as ({outlet: {count, ...}} for `list_outlets`, or {} when it sent none, and whether any of them came
    from perform). `sends` covers control classes alone; a signal class's list outlet is measured here: `xgate~`'s status
    list, sent from perform when a channel's fade ends, and `fiddle~`'s pitch lists, sent by the clock its perform sets
    after each analysis. Per creation-argument `vectors`, an instance with a constant input of 1 gets each of SEND_FLOATS
    in turn (a channel opened, then another, then none), with PERFORM_LIST_TICKS blocks after each, whose clocks run as
    each block ends; a `mark` after each run of blocks closes its rows. A message a method sends, before its `msg` row,
    is `sends`' business and not counted."""
    nsig_in = sum(1 for t in d["inlets"] if t[0] == "s")
    lengths, from_perform = {}, False
    for vec in vectors:
        script = ["reset 48000 64 0", "setup", "new %s %s" % (name, vec), "dsp 0"]
        script += ["in 0 %d const 1" % k for k in range(nsig_in)] + ["tick 0 1", "mark"]
        for f in SEND_FLOATS:
            script += ["msg 0 0 float %s" % f, "tick 0 %d" % PERFORM_LIST_TICKS, "mark"]
        ticking = False
        for r in run_script(exe, script):
            if r[0] in ("dsp", "msg"):
                ticking = True
            elif r[0] == "mark":
                ticking = False
            elif r[0] == "emit" and (int(r[3]) == M_PERFORM or ticking and int(r[3]) == M_METHOD):
                lengths.setdefault(int(r[2]), set()).add(len(r) - 5)
                from_perform = from_perform or int(r[3]) == M_PERFORM
    return lengths, from_perform


# The runtime's frame modes of a method call or a clock's function and of a perform routine (externals/extrt/extrt.c
# `M_METHOD`, `M_PERFORM`), the third field of an `emit` line.
M_METHOD = 2
M_PERFORM = 3


def list_outlets(outlets, lengths, one_atom, listsends=False, parts=()):
    """The outlet tokens with each `c:list` given its length, `c:list<N>`: the one atom count of every message the class sent from
    that outlet while `measure_sends` probed it. The queue builds an arm of N floats for it, so a length that is not one
    constant in 1..64 (a longer one than the runtime's hook buffer is clipped) is refused naming the class. An untyped outlet
    (`c:anything`: `outlet_new(.., 0)`) that sends one atom whenever the message it got carried at most one (`one_atom`) is
    `c:list1`, whatever it sends for a longer list (`scale` sends as many atoms as it got: the queue calls such a class with no
    list of two or more floats), and so is a list outlet of that kind whose lengths differ (`op`); with `listsends` (the
    manifest lists the class there, whose `listsends` line gives what each outlet sends), a list outlet whose lengths differ
    and that sent at most one atom, or nothing, for such a message is `c:list1` too (`slice`'s outlet 1, which a float
    reaches only at a negative count); an untyped outlet of the class's `echoparts` line (`parts`) is `c:list1` as well,
    for the token is read for a float call alone there, whose one part is that float (`[break x]` sends the bare
    selector `x` for `symbol x`, a message of no atom); any other untyped outlet is left as it is. A bang outlet (`outlet_new(.., &s_bang)`, `c:bang`, which the queue sends on as a bang) that sends
    atoms (`changed`'s second, which sends the message it got when it is the last one again) is written as an untyped one
    by what it sends: `c:list1` by the same rule, else `c:anything`. A float outlet (`outlet_new(.., &s_float)`)
    that sends a list (`outlet_list`, ELSE's noteinfo) is written by what it sends: `c:list<N>` when every message from it
    has N >= 2 atoms, a refusal when it also sends a bang, a float or lists of another length. `outlets` is the
    description's outlet tokens."""
    out = []
    for i, t in enumerate(outlets):
        if t == "c:float" and any(n >= 2 for n in lengths.get(i, ())):
            seen = sorted(lengths[i])
            if len(seen) != 1 or not 2 <= seen[0] <= LIST_OUTLET_MAX:
                raise Refused("outlet %d is a float outlet that sends messages of %s atoms, not one constant of 2..%d"
                              % (i, "/".join(map(str, seen)), LIST_OUTLET_MAX))
            t = "c:list%d" % seen[0]
        elif t == "c:bang" and any(n for n in lengths.get(i, ())):
            t = "c:list1" if sorted(one_atom.get(i, ())) == [1] else "c:anything"
        elif t == "c:list" and len(set(lengths.get(i, ()))) > 1 and (
                sorted(one_atom.get(i, ())) == [1] or listsends and set(one_atom.get(i, ())) <= {1}):
            t = "c:list1"
        elif t == "c:list":
            seen = sorted(lengths.get(i, ()))
            if len(seen) != 1 or not 1 <= seen[0] <= LIST_OUTLET_MAX:
                raise Refused("outlet %d is a list outlet whose length is %s, not one constant of 1..%d atoms"
                              % (i, "never sent" if not seen else "%s atoms" % "/".join(map(str, seen)), LIST_OUTLET_MAX))
            t = "c:list%d" % seen[0]
        elif t == "c:anything" and (i in parts or sorted(one_atom.get(i, ())) == [1]):
            t = "c:list1"
        out.append(t)
    return out


def vector_atoms(vectors):
    """Each vector's atoms, a float as a float and a symbol (`-init`) as None: a rule over an argument position holds
    only where every vector has a float there."""
    def atom(x):
        try:
            return float(x)
        except ValueError:
            return None
    return [[atom(x) for x in v.split()] for v in vectors]


def fit_rule(values, vectors):
    """A size rule over the creation arguments: const N, argI * c + d, or count * c + d (the number of arguments) fitted
    to every probed vector."""
    if len(set(values)) == 1:
        return "const %d" % values[0]
    nums = vector_atoms(vectors)
    for i in range(min(len(n) for n in nums)):
        xs = [n[i] for n in nums]
        if None in xs or len(set(xs)) < 2:
            continue
        b = next(j for j, x in enumerate(xs) if x != xs[0])
        c = (values[b] - values[0]) / (xs[b] - xs[0])
        d = values[0] - c * xs[0]
        if all(abs(c * x + d - v) < 1e-9 for x, v in zip(xs, values)) and c == int(c) and d == int(d):
            return "arg%d * %d + %d" % (i, int(c), int(d)) if d else "arg%d * %d" % (i, int(c))
    lens = [len(n) for n in nums]
    if len(set(lens)) > 1:
        a = lens.index(min(lens))
        b = lens.index(max(lens))
        c = (values[b] - values[a]) / (lens[b] - lens[a])
        d = values[a] - c * lens[a]
        if all(abs(c * n + d - v) < 1e-9 for n, v in zip(lens, values)) and c == int(c) and d == int(d):
            return "count * %d + %d" % (int(c), int(d)) if d else "count * %d" % int(c)
    return None


def fit_count(counts, vectors):
    nums = vector_atoms(vectors)
    if len(set(counts)) == 1:
        return "const %d" % counts[0]
    for i in range(min(len(n) for n in nums)):
        if any(n[i] is None for n in nums):
            continue
        diffs = {counts[j] - nums[j][i] for j in range(len(nums))}
        if len(diffs) == 1:
            return "arg%d + %d" % (i, int(diffs.pop()))
    diffs = {counts[j] - len(nums[j]) for j in range(len(nums))}
    if len(diffs) == 1:
        return "count(args) + %d" % diffs.pop()
    return None


# The post of the runtime's `signal_setmultiout` for more than one channel (externals/extrt/extrt.c), its count after it.
MULTIOUT_POST = "pdlang: multichannel signals are not supported ("
# The most float atoms a `multiout` probe gives the constructor or a method: one past two shows that each one adds a channel.
MULTIOUT_ATOMS = 3
# The values a `multiout` probe gives one atom (a creation atom, a method's first): a class whose count is set by a value
# shows one channel for 1 and more for each value above its bound.
MULTIOUT_VALUES = (1, 2, 3, 4)


def out_channels(exe, name, lets, args, msg=None):
    """The channel count Pd's `dsp` gives the signal outlets of an instance made as a compiled patch makes it (`newlets`:
    `lets` the inlet kinds, a signal inlet `s` connected to a mono signal or `k` unconnected), with the creation atoms
    `args`, after its `dsp` and, with `msg`, a message into its main inlet and a second `dsp` (a class that changes its
    count asks for one with `canvas_update_dsp`). None when the constructor fails, or the message has no method."""
    script = ["reset 48000 64 0", "setup", "newlets %s %s %s" % (lets, name, args), "dsp 0"]
    if msg is not None:
        script += ["msg 0 0 " + msg, "dsp 0"]
    rows = run_script(exe, script)
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        return None
    if any(r[0] == "msg" and r[1] != "ok" for r in rows):
        return None
    counts = [r[2].split(MULTIOUT_POST, 1)[1].split()[0] for r in rows if r[0] == "post" and len(r) > 2 and MULTIOUT_POST in r[2]]
    if counts:
        return int(counts[-1])
    if any(r[0] == "dsp" and r[1] != "ok" for r in rows):
        raise Refused("dsp method failed")
    return 1


def atoms_threshold(counts, what):
    """The `n` of a `multiout` entry from the channel counts of 0, 1, ... float atoms (None where the class refused them):
    one channel up to `n` atoms and more past them; None when every count is one. Any other pattern is refused."""
    counts = [c for c in counts if c is not None]
    if all(c == 1 for c in counts):
        return None
    n = next(k for k, c in enumerate(counts) if c != 1) - 1
    if n < 0 or any(c == 1 for c in counts[n + 1:]):
        raise Refused("%s: the output channels of 0..%d float atoms are %s, not one channel up to a number of atoms and more "
                      "past it" % (what, len(counts) - 1, counts))
    return n


def value_threshold(counts, what):
    """The `n` of a value entry of a `multiout` line from the channel counts of the values MULTIOUT_VALUES in one atom
    (None where the class refused it): one channel up to the value `n` and more above it; None when the first value's
    count is not one (the atoms, not the value, make the output multichannel: `atoms_threshold` reads those) or every
    count is one. Any other pattern is refused."""
    if counts[0] != 1:
        return None
    vals = [(v, c) for v, c in zip(MULTIOUT_VALUES, counts) if c is not None]
    if all(c == 1 for _, c in vals):
        return None
    j = next(k for k, (_, c) in enumerate(vals) if c != 1)
    if any(c == 1 for _, c in vals[j:]):
        raise Refused("%s: the output channels of the values %s are %s, not one channel up to a value and more above it"
                      % (what, list(MULTIOUT_VALUES), counts))
    return vals[j - 1][0]


def measure_multiout(exe, name, d, flags=()):
    """The `multiout` value of a class its manifest lists under `multiout` (ext.rs `MultiOut`): the shapes for which Pd's
    `dsp` gives its outlets more than one channel, with its signal inlets unconnected: `args=<n>` when creation atoms of
    more than n floats do (`ffdelay~ 10 20`), `arg<i>=<n>` when creation atom i's value above n does (`repeat~ 4`),
    `m:<selector>=<n>` for each method whose message of more than n atoms does (`time 10 20`) and `v:<selector>=<n>` for
    each whose first atom's value above n does (`ch 2`), and `f:<flag>=<n>` for each creation flag of `flags` (the
    class's `ctorflag` flags) followed by more than n floats that does (`-mc 220 330`, probed with 1..MULTIOUT_ATOMS
    floats; none beside an `args` entry, which counts a flag's floats too). The atom counts are probed with 0..MULTIOUT_ATOMS float atoms,
    the values with each of MULTIOUT_VALUES in one atom (creation atom i after i atoms of 1; a method on an instance with
    no creation atom). `unconnected=<k>` comes first when a mono signal into signal inlet k alone gives each of the
    atom-count shapes one channel, and `vunconnected=<k>` next when it gives each of the value shapes one channel (ELSE's
    `dust~` takes its `list`'s channels only with nothing into its inlet, its `ch` always). A class that the probes show
    no such shape is refused: its manifest line is wrong."""
    free = "".join("k" if t == "s" else "c" for t in d["inlets"])
    floats = lambda k: " ".join(str(i + 1) for i in range(k))
    shapes, vshapes, entries = [], [], []
    counts = [out_channels(exe, name, free, floats(k)) for k in range(MULTIOUT_ATOMS + 1)]
    n = atoms_threshold(counts, "creation")
    if n is not None:
        entries.append("args=%d" % n)
        shapes += [(floats(k), None) for k in range(n + 1, MULTIOUT_ATOMS + 1) if counts[k] is not None]
    for i in range(MULTIOUT_ATOMS):
        made = lambda v: " ".join(["1"] * i + [str(v)])
        counts = [out_channels(exe, name, free, made(v)) for v in MULTIOUT_VALUES]
        n = value_threshold(counts, "creation atom %d" % i)
        if n is not None:
            entries.append("arg%d=%d" % (i, n))
            vshapes += [(made(v), None) for v, c in zip(MULTIOUT_VALUES, counts) if v > n and c is not None]
    for t in d["methods"]:
        sel = t.partition("(")[0]
        # an A_CANT method, `signal`, and `dsp` however it was declared (`lrshift~`'s takes no A_CANT) are no message
        if "!" in t or sel in ("signal", "dsp"):
            continue
        counts = [out_channels(exe, name, free, "", (sel + " " + floats(k)).strip()) for k in range(MULTIOUT_ATOMS + 1)]
        n = atoms_threshold(counts, "method `%s`" % sel)
        if n is not None:
            entries.append("m:%s=%d" % (escape_selector(sel), n))
            shapes += [("", (sel + " " + floats(k)).strip()) for k in range(n + 1, MULTIOUT_ATOMS + 1) if counts[k] is not None]
        counts = [out_channels(exe, name, free, "", "%s %d" % (sel, v)) for v in MULTIOUT_VALUES]
        n = value_threshold(counts, "method `%s`'s first atom" % sel)
        if n is not None:
            entries.append("v:%s=%d" % (escape_selector(sel), n))
            vshapes += [("", "%s %d" % (sel, v)) for v, c in zip(MULTIOUT_VALUES, counts) if v > n and c is not None]
    # an `args` entry counts every float, a flag's too (`ffdelay~ -size 1 2 3`), so it holds what a flag entry would
    for flag in flags if not any(e.startswith("args=") for e in entries) else ():
        # 1..MULTIOUT_ATOMS floats after the flag (a flag that takes a list: `wavetable~ -mc 220 330`)
        made = lambda k: "%s %s" % (flag, floats(k))
        counts = [out_channels(exe, name, free, made(k)) for k in range(1, MULTIOUT_ATOMS + 1)]
        n = atoms_threshold(counts, "flag `%s`" % flag)
        if n is not None:
            entries.append("f:%s=%d" % (flag, n + 1))
            shapes += [(made(k), None) for k in range(n + 2, MULTIOUT_ATOMS + 1) if counts[k - 1] is not None]
    if not entries:
        raise Refused("its manifest lists it under `multiout`, and no creation atoms or method message of up to %d floats "
                      "or of one value up to %d makes its output multichannel" % (MULTIOUT_ATOMS, MULTIOUT_VALUES[-1]))
    conds = []
    for key, group in (("unconnected", shapes), ("vunconnected", vshapes)):
        for k, t in enumerate(d["inlets"]):
            lets = free[:k] + "s" + free[k + 1:]
            if group and t == "s" and all(out_channels(exe, name, lets, a, m) == 1 for a, m in group):
                conds.append("%s=%d" % (key, k))
                break
    return " ".join(conds + entries)


# The float creation atoms a `letvalues` probe sets the value of, one at a time (the atoms before it 1), and the grid of
# values it gives each: every integer k of LETVALUE_INTS, k - LETVALUE_EPS and k + LETVALUE_EPS, and LETVALUE_LOW. A
# constructor that truncates its value (`(int) f`, ELSE's `xfade~`) has the same lets on each [k, k+1), one that compares
# the float itself (`i < n`, `xgate2~`) on each (k, k+1]: the grid settles each bound and whether it is closed. A class
# whose lets the values set (`xfade~ 2`, `spread~ 3 2`, `autofade2~ 10 10 2`) shows other lets at 2..4.
LETVALUE_ATOMS = 3
LETVALUE_INTS = tuple(range(-2, 9))
LETVALUE_EPS = 2.0 ** -8
LETVALUE_LOW = -100


def shape_describe(exe, name, args):
    """The runtime's description (describe_rows) of an instance with the creation atoms `args` (a vector's text) right
    after its constructor (no `dsp`: a class whose lets differ from another shape's may fail it), its `heap_hi` the
    constructor's heap; None when the constructor fails."""
    rows = run_script(exe, ["reset 48000 64 0", "setup", "new %s %s" % (name, args), "describe 0"])
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        return None
    return describe_rows(rows)


def lets_of(exe, name, args):
    """The inlet and outlet tokens the constructor gives an instance with the creation atoms `args` (shape_describe), or
    None when the constructor fails."""
    d = shape_describe(exe, name, args)
    return None if d is None else (tuple(d["inlets"]), tuple(d["outlets"]))


def value_text(v):
    """A grid value as a creation atom and a range bound write it: an integer without a point."""
    return str(int(v)) if float(v).is_integer() else repr(float(v))


def letvalue_pieces(lets_at, what):
    """The value line cut at LETVALUE_INTS, ascending: (lo, hi, lets) per piece, a bound `(value, closed)` or None for
    none: below the first integer (measured at LETVALUE_LOW and just below it), each integer k itself, each (k, k+1)
    (measured at k + LETVALUE_EPS and k + 1 - LETVALUE_EPS). `lets_at(v)` gives the lets at value v. Refused (`what`
    names the atom) when the lets change inside a piece, or when an integer's lets are neither those of the piece below
    nor those above it (the last integer's are not checked: nothing above it is measured): steps the grid cannot place."""
    ks, e = LETVALUE_INTS, LETVALUE_EPS

    def same(a, b):
        la, lb = lets_at(a), lets_at(b)
        if la != lb:
            raise Refused("its lets at %s %s and %s differ, a step between the points of the grid (the integers %d..%d, "
                          "each +- %s, and %s) that it cannot place"
                          % (what, value_text(a), value_text(b), ks[0], ks[-1], value_text(e), value_text(LETVALUE_LOW)))
        return la

    pieces = [(None, (ks[0], False), same(LETVALUE_LOW, ks[0] - e))]
    for j, k in enumerate(ks):
        pieces.append(((k, True), (k, True), lets_at(k)))
        if j + 1 < len(ks):
            pieces.append(((k, False), (k + 1, False), same(k + e, k + 1 - e)))
    for j in range(1, len(pieces) - 1, 2):
        if pieces[j][2] not in (pieces[j - 1][2], pieces[j + 1][2]):
            raise Refused("its lets at %s %d are neither those just below it nor just above it, a step the grid (the "
                          "integers %d..%d, each +- %s) cannot place"
                          % (what, pieces[j][0][0], ks[0], ks[-1], value_text(e)))
    return pieces


def letvalue_runs(pieces):
    """The pieces (`letvalue_pieces`) with each run of adjacent pieces of the same lets joined, ascending: (lo, hi, lets,
    [the joined pieces' indexes])."""
    runs = []
    for j, (lo, hi, lets) in enumerate(pieces):
        if runs and runs[-1][2] == lets:
            runs[-1] = (runs[-1][0], hi, lets, runs[-1][3] + [j])
        else:
            runs.append((lo, hi, lets, [j]))
    return runs


def range_text(lo, hi):
    """A range from the bound `lo` (`(value, closed)` or None for none) to `hi`, as a `letvalues` entry writes it (ext.rs
    `LetRange`): `v`, `<b`, `<=b`, `a..<b`, `a..<=b`, `a<..<b` or `a<..<=b`."""
    h = ("<=" if hi[1] else "<") + value_text(hi[0])
    if lo is None:
        return h
    if lo == hi:
        return value_text(lo[0])
    return value_text(lo[0]) + ("" if lo[1] else "<") + ".." + h


def letvalue_ranges(pieces, base):
    """The ranges of the pieces whose lets are `base`, adjacent pieces joined, as a `letvalues` entry writes them
    (`range_text`), `,`-separated."""
    return ",".join(range_text(lo, hi) for lo, hi, lets, _ in letvalue_runs(pieces) if lets == base)


def piece_points(lo, hi):
    """The grid values a piece of `letvalue_pieces` was measured at: LETVALUE_LOW and just below the first integer for the
    piece below it, the integer for an integer's, k + LETVALUE_EPS and k + 1 - LETVALUE_EPS for (k, k+1)."""
    if lo is None:
        return [LETVALUE_LOW, hi[0] - LETVALUE_EPS]
    if lo == hi:
        return [lo[0]]
    return [lo[0] + LETVALUE_EPS, hi[0] - LETVALUE_EPS]


def row_inlet_values(points):
    """The values a `letshapes` row's `sends` measurement writes to the inlets past the first: SEND_INLET_VALUES and
    each integer 0..n-1, n the row's largest point rounded up (a float into `router`'s right inlet opens the outlet it
    names, into `selector`'s last proxy the input)."""
    n = max(1, max(int(math.ceil(v)) for v in points))
    return list(SEND_INLET_VALUES) + [str(j) for j in range(n) if str(j) not in SEND_INLET_VALUES]


def letshape_points(exe, name, vector, letvalues):
    """What each row `measure_letshapes` writes for the class is measured at (its arguments the same), as (the creation
    vectors, the values its inlets past the first are given): the points of each run of values whose lets are neither
    the lines' nor a failed constructor's, and `row_inlet_values`."""
    i = parse_letvalues(letvalues)[0][0]
    vec = lambda v: " ".join(["1"] * i + [value_text(v)])
    pieces = letvalue_pieces(lambda v: lets_of(exe, name, vec(v)), "creation atom %d's values" % i)
    base = lets_of(exe, name, vector)
    runs = [[p for j in idx for p in piece_points(*pieces[j][:2])] for _, _, lets, idx in letvalue_runs(pieces)
            if lets is not None and lets != base]
    return [([vec(p) for p in points], row_inlet_values(points)) for points in runs]


def letshape_vectors(exe, name, vector, letvalues):
    """A creation vector of each row `measure_letshapes` writes for the class: the first of `letshape_points`'."""
    return [vecs[0] for vecs, _ in letshape_points(exe, name, vector, letvalues)]


def measure_letshapes(exe, name, vector, letvalues, sends, outshapes=False, extra=None):
    """The `letshapes` value of a class its manifest lists under `letshapes` (ext.rs `LetShape`): over the grid of the
    atom of its `letvalues` line's one entry (`letvalue_pieces`, the atoms before it 1), one row per run of adjacent
    pieces whose lets are neither the creation atoms `vector`'s (the lines') nor a failed constructor's, ` ; `-joined,
    `arg<i>=<range> in <lets> out <lets> heap <bytes>`, then `scalars <inlet>=ctor ...` for each signal inlet the
    constructor gave a scalar at a point of the run (its value is the constructor's), `proxies <entries>` (the
    `proxy_inlets` form) and, for a class with a `sends` line (`sends`), `sends <entries>`, `measure_sends` at every
    point of the run with the inlet values of `row_inlet_values` and `first_reach`, which also gives the list outlets
    their lengths (`list_outlets`), and for a class its manifest lists under `outshapes` (`outshapes`) `outshapes
    <entries>`, `measure_outshapes` at the same points and inlet values with the `outprobes` messages `extra`; a
    signal class's list outlet has its length from `measure_perform_lists`. The heap is
    the largest over the run's points (`piece_points`). Refused when the `letvalues` line is not one entry, when the
    proxy inlets differ between the run's points, or when no run gives other lets."""
    entries = parse_letvalues(letvalues)
    if len(entries) != 1:
        raise Refused("its manifest lists it under `letshapes`, and its `letvalues` line (`%s`) is not one entry" % letvalues)
    i = entries[0][0]
    base = lets_of(exe, name, vector)
    vec = lambda v: " ".join(["1"] * i + [value_text(v)])
    pieces = letvalue_pieces(lambda v: lets_of(exe, name, vec(v)), "creation atom %d's values" % i)
    rows = []
    for lo, hi, lets, idx in letvalue_runs(pieces):
        if lets == base or lets is None:
            continue
        points = [p for j in idx for p in piece_points(pieces[j][0], pieces[j][1])]
        what = "creation atom %d's values %s" % (i, range_text(lo, hi))
        ds = [shape_describe(exe, name, vec(p)) for p in points]
        proxies = sorted({proxy_entries(d["proxies"]) for d in ds})
        if len(proxies) > 1:
            raise Refused("its proxy inlets at %s differ (%s)" % (what, " / ".join(proxies)))
        d = ds[0]
        outs = d["outlets"]
        words = []
        if sends:
            lengths, one_atom = {}, {}
            words = ["sends", measure_sends(exe, name, [vec(p) for p in points], d, lengths, one_atom,
                                            row_inlet_values(points), True)]
            outs = list_outlets(outs, lengths, one_atom)
            if outshapes:
                words += ["outshapes", measure_outshapes(exe, name, [vec(p) for p in points], d, extra,
                                                         row_inlet_values(points))]
        elif "c:list" in outs and any(t[0] == "s" for t in d["inlets"] + outs):
            lengths, _ = measure_perform_lists(exe, name, [vec(p) for p in points], d)
            outs = list_outlets(outs, lengths, {})
        scalars = sorted({k for e in ds for k in e["inlet_scalars"]})
        row = ["arg%d=%s" % (i, range_text(lo, hi)), "in"] + [escape_let(t) for t in d["inlets"]]
        row += ["out"] + [escape_let(t) for t in outs] + ["heap", str(max(int(e["heap_hi"]) for e in ds))]
        if scalars:
            row += ["scalars"] + ["%d=ctor" % k for k in scalars]
        if proxies[0]:
            row += ["proxies", proxies[0]]
        rows.append(" ".join(row + words))
    if not rows:
        raise Refused("its manifest lists it under `letshapes`, and no value of the grid of creation atom %d gives it "
                      "lets other than its `inlets` / `outlets` lines that its constructor makes" % i)
    return " ; ".join(rows)


# A creation vector's atom that is a float or a symbol, in the row of a class its manifest lists under `tablelets`.
ROW_ANY = "*"
# The names a `*` stands for in turn, and the floats a row's variants hold at every float atom.
ROW_NAMES = ("x", "pdlang-b", "pdlang-c", "pdlang-d", "pdlang-e", "pdlang-f", "pdlang-g", "pdlang-h")
ROW_FLOATS = ("0", "-1", "2.5", "100")


def row_variants(vector):
    """The creation vectors a `variadic table` row written `vector` is measured at, for a class its manifest lists under
    `tablelets`: with n atoms, 1..n in each rotation (each float of 1..n at each atom once, so that a class that picks
    its outlet by the atom a message equals reaches every outlet), 100 at each atom in turn with 0 at the others (one
    that draws its outlet by weight does too) and each of ROW_FLOATS at every atom, a symbol atom left as it is; for a
    vector with a `*` also names at each `*`, and a name and a float in turn, both ways round."""
    atoms = vector.split()
    n = len(atoms)
    free = [a == ROW_ANY or is_float_atom(a) for a in atoms]
    fills = [[str((k + r) % n + 1) for k in range(n)] for r in range(n)]
    fills += [["100" if k == r else "0" for k in range(n)] for r in range(n)] + [[f] * n for f in ROW_FLOATS]
    out = [" ".join(x if fr else a for a, fr, x in zip(atoms, free, fill)) for fill in fills] or [""]
    if ROW_ANY in atoms:
        if n > len(ROW_NAMES):
            raise Refused("tablelets: the vector `%s` has more than %d atoms" % (vector, len(ROW_NAMES)))
        for named in (lambda k: True, lambda k: k % 2 == 0, lambda k: k % 2 == 1):
            out.append(" ".join(ROW_NAMES[k] if a == ROW_ANY and named(k) else str(k + 1) if fr else a
                                for k, (a, fr) in enumerate(zip(atoms, free))))
    return list(dict.fromkeys(out))


def measure_row(exe, name, vector):
    """The description (`probe_vector`) of a `variadic table` row written `vector` of a class its manifest lists under
    `tablelets`, `heap_ctor` the largest over its variants (`row_variants`), and the variants. Refused when the lets,
    the proxy inlets or the inlets given a scalar differ between them: a row is matched by its atoms' kinds alone."""
    variants = row_variants(vector)
    ds = [probe_vector(exe, name, v) for v in variants]
    shape = lambda d: (d["inlets"], d["outlets"], proxy_entries(d["proxies"]), sorted(d["inlet_scalars"]))
    for v, d in zip(variants, ds):
        if d.get("refusal"):
            raise Refused(d["refusal"])
        if shape(d) != shape(ds[0]):
            raise Refused("its manifest lists it under `tablelets`, and the values of its creation atoms, not their "
                          "kinds, set its lets: `%s %s` has other ones than `%s %s`" % (name, v, name, variants[0]))
    return dict(ds[0], heap_ctor=max(d["heap_ctor"] for d in ds)), variants


def measure_table_lets(exe, name, d, variants, sends, listsends, parts):
    """What a `variadic table` row of other lets than the lines' has after its atoms (ext.rs `ShapeRow::lets`; format
    TABLE_LETS_FORMAT), `d` and `variants` `measure_row`'s: `in <lets> out <lets> heap <bytes>`, then `scalars`,
    `proxies` and, for a class with a `sends` line (`sends`), `sends` entries as a `letshapes` row's
    (`measure_letshapes`), the counts and the list outlets' lengths the largest over the variants. `parts`: every
    outlet is of the class's `echoparts` line. Refused when no probe sends from an outlet of a class with a `sends`
    line, whose count would then say it sends nothing."""
    outs, words = d["outlets"], []
    if sends:
        lengths, one_atom = {}, {}
        value = measure_sends(exe, name, variants, d, lengths, one_atom, None, True, True)
        silent = set(range(len(outs))) - {int(o) for o in re.findall(r"[=,](\d+):", value)}
        if silent:
            raise Refused("tablelets: no probe sends from outlet %d of `%s %s`" % (min(silent), name, variants[0]))
        words = ["sends", value]
        outs = list_outlets(outs, lengths, one_atom, listsends, range(len(outs)) if parts else ())
        # with no `list` method the compiler reads a row's `c:list1` as one atom for a list of any length (`pack2 5`)
        long = [o for o, t in enumerate(outs) if t == "c:list1" and lengths[o] != {1}]
        if long and "list" not in [method_selector(m) for m in d["methods"]]:
            raise Refused("tablelets: outlet %d of `%s %s` sends messages of %s atoms, and the class has no `list` method"
                          % (long[0], name, variants[0], "/".join(map(str, sorted(lengths[long[0]])))))
    elif "c:list" in outs:
        lengths, _ = measure_perform_lists(exe, name, variants, d)
        outs = list_outlets(outs, lengths, {})
    row = ["in"] + [escape_let(t) for t in d["inlets"]] + ["out"] + [escape_let(t) for t in outs]
    row += ["heap", str(d["heap_ctor"])]
    if d["inlet_scalars"]:
        row += ["scalars"] + ["%d=ctor" % k for k in sorted(d["inlet_scalars"])]
    if d["proxies"]:
        row += ["proxies", proxy_entries(d["proxies"])]
    return " ".join(row + words)


# The lists `measure_listsends` sends a method: `list` the empty one and, for each L of 1..LISTSENDS_TOP, the L floats
# from each start of LISTSENDS_STARTS (`1 2 .. L`, `0 1 .. L-1`, ...), so that an outlet a list's values pick shows
# (`routeall`); `float` one float from each start. The values each inlet past the first is given first (the
# state-building writes of `measure_sends`: SEND_INLET_VALUES, the integers 0..4, then -1..-3) and those a rule's
# creation atom is given (each integer 0..4 and it +- LETVALUE_EPS, then the same of -1..-3): a negative count picks
# `slice`'s other outlet, and its +- LETVALUE_EPS shows the count truncated toward zero.
LISTSENDS_TOP = 16
LISTSENDS_STARTS = (1, 0, 2, 3)
LISTSENDS_INLET_VALUES = (list(SEND_INLET_VALUES) + [str(j) for j in range(5) if str(j) not in SEND_INLET_VALUES]
                          + [str(-j) for j in range(1, 4)])
LISTSENDS_ATOM_VALUES = (sorted({k + d for k in range(5) for d in (-LETVALUE_EPS, 0, LETVALUE_EPS)})
                         + sorted({-k + d for k in range(1, 4) for d in (-LETVALUE_EPS, 0, LETVALUE_EPS)}))
# The methods a `listsends` entry is for, in the order the line writes them.
LISTSENDS_SELECTORS = ("float", "list")
# The rules that say which atom of the list each atom sent is (ext.rs `ListKind::names_atoms`)
DEALT_KINDS = ("groups", "split", "deal")


def listsends_lists(sel):
    """The (length, atoms) of each message `measure_listsends` sends the method `sel`, in the order it sends them."""
    if sel == "float":
        return [(1, [value_text(s)]) for s in LISTSENDS_STARTS]
    return [(0, [])] + [(n, [value_text(s + j) for j in range(n)]) for n in range(1, LISTSENDS_TOP + 1)
                        for s in LISTSENDS_STARTS]


def listsends_vectors(vectors, letshapes):
    """The creation vectors `measure_listsends` makes instances of: the class's `vectors`, each grid point of its
    `letshapes` rows (`letshape_rows`, the atoms before the row's 1), and for each creation atom a of
    0..LETVALUE_ATOMS-1 the first vector with atom a set to each of LISTSENDS_ATOM_VALUES (the atoms before it the
    vector's, or 1 past its end), each once, in that order."""
    out = list(vectors)
    rows = letshape_rows(letshapes) if letshapes else []
    grid = [LETVALUE_LOW] + [x for k in LETVALUE_INTS for x in (k - LETVALUE_EPS, k, k + LETVALUE_EPS)]
    for i, r, _ in rows:
        out += [" ".join(["1"] * i + [value_text(x)]) for x in grid if in_let_range(r, x)]
    first = vectors[0].split()
    for a in range(LETVALUE_ATOMS):
        head = first[:a] + ["1"] * (a - len(first[:a]))
        out += [" ".join(head + [value_text(x)] + first[a + 1:]) for x in LISTSENDS_ATOM_VALUES]
    seen = []
    for v in out:
        if v not in seen:
            seen.append(v)
    return seen


def listsends_calls(exe, name, vectors, sel):
    """Every call `measure_listsends` measures of the method `sel`: for each creation vector whose constructor succeeds
    and each value of LISTSENDS_INLET_VALUES (None: no write), an instance given that value as a float into each inlet
    past the first, then the messages of `listsends_lists`, in order. -> [dict(vector, outlets (the instance's count),
    writes [(inlet, value)], n (the length), atoms, sent [(outlet, [atom texts])] in the order sent)]."""
    jobs = []
    for vec in vectors:
        lets = lets_of(exe, name, vec)
        if lets is None:
            continue
        for value in LISTSENDS_INLET_VALUES:
            writes = [(i, value) for i in range(1, len(lets[0]))] if value is not None else []
            jobs.append((vec, len(lets[1]), writes))
    lists = listsends_lists(sel)
    out = []
    for first in range(0, len(jobs), DESCRIBE_INSTANCES):
        batch = jobs[first:first + DESCRIBE_INSTANCES]
        script = ["reset 48000 64 0", "setup"] + ["new %s %s" % (name, vec) for vec, _, _ in batch]
        meta = []
        for inst, (vec, n_out, writes) in enumerate(batch):
            script += ["msg %d %d float %s" % (inst, i, v) for i, v in writes]
            meta += [None] * len(writes)
            for n, atoms in lists:
                script.append(("msg %d 0 %s %s" % (inst, sel, " ".join(atoms))).rstrip())
                meta.append(dict(vector=vec, outlets=n_out, writes=writes, n=n, atoms=atoms, sent=[]))
        sent, k = [], 0
        for r in run_script(exe, script):
            if r[0] == "emit":
                atoms = r[5:] if r[4] in PLAIN_SELECTORS else [r[4]] + r[5:]
                sent.append((int(r[2]), atoms))
            elif r[0] in ("msg", "call"):
                if meta[k] is not None:
                    meta[k]["sent"] = sent
                    out.append(meta[k])
                sent, k = [], k + 1
    return out


def listsends_predict(rule, call):
    """What the `listsends` rule `rule` (`(name, params)`) says the call sends, as `call`'s `sent` holds it: [(outlet,
    atoms)], an atom the class makes None (ext.rs `ListRule::calls`)."""
    kind, p = rule
    n, atoms = call["n"], call["atoms"]

    def last_write(inlet):
        ws = [v for i, v in call["writes"] if i == inlet]
        return ws[-1] if ws else None

    if kind in ("each", "one"):
        return [(o, [None] * n) for o in p]
    if kind == "widest":
        # a float written into inlet 1 is a right operand of one atom
        k = 1 if last_write(1) is not None else max(1, sum(x is not None for x in vector_atoms([call["vector"]])[0]))
        return [(p[0], [None] * max(n, k))]
    def count(a, i):
        w = last_write(i)
        if w is not None:
            return f32(float(w))
        v = vector_atoms([call["vector"]])[0]
        return f32(v[a]) if a < len(v) and v[a] is not None else 0.0

    if kind == "split":
        k = int(math.trunc(count(*p)))
        if n == 1:
            return [(1 if k < 0 else 0, atoms)]
        cut = n if k == 0 else min(k, n) if k > 0 else max(n + k, 0)
        return [(o, a) for o, a in ((1, atoms[cut:]), (0, atoms[:cut])) if a]
    if kind == "groups":
        s = count(*p)
        g = int(math.trunc(s)) if s >= 1 else 1
        m = call["outlets"] - 1
        out = [(m, atoms[m * g:])] if n > m * g else []
        return out + [(j, atoms[j * g:min(n, (j + 1) * g)]) for j in range(m - 1, -1, -1) if j * g < min(n, (j + 1) * g)]
    # deal
    m = call["outlets"]
    if m == 0:
        return []
    size = -(-n // m)
    step = -(-n // size)
    return [(j, atoms[j::step]) for j in range(min(m, n) - 1, -1, -1)]


def listsends_fits(rule, call):
    """Does the rule predict the call: by outlet, order and count, and for `groups`, `split` and `deal` atom for atom."""
    want = listsends_predict(rule, call)
    got = call["sent"]
    if rule[0] == "one":
        return len(got) == 1 and got[0][0] in rule[1] and len(got[0][1]) == call["n"]
    if [(o, len(a)) for o, a in want] != [(o, len(a)) for o, a in got]:
        return False
    if rule[0] in DEALT_KINDS:
        return all(f32(float(x)) == f32(float(y)) for (_, wa), (_, ga) in zip(want, got) for x, y in zip(wa, ga))
    return True


def listsends_rule_text(rule):
    kind, p = rule
    if kind == "each":
        return "each:" + ",".join(map(str, p))
    if kind == "one":
        return "one:" + "|".join(map(str, p))
    if kind == "widest":
        return "widest:%d" % p[0]
    if kind in ("groups", "split"):
        return "%s:%d:%d" % ((kind,) + tuple(p))
    return "deal"


def call_text(name, sel, call):
    """A measured call as the generator's note quotes it."""
    box = ("%s %s" % (name, call["vector"])).strip()
    writes = "".join(", %s into inlet %d" % (v, i) for i, v in call["writes"])
    msg = ("%s %s" % (sel, " ".join(call["atoms"]))).strip()
    sent = "; ".join("outlet %d `%s`" % (o, " ".join(a)) for o, a in call["sent"]) or "nothing"
    return "`%s`%s, then `%s`: it sent %s" % (box, writes, msg, sent)


def fit_listsends(name, sel, calls, inlets):
    """(the `listsends` entry `<sel>=<rule>[@0=<outlet>:<atoms>]` of the calls `listsends_calls` measured, or None when
    no rule fits, [notes]): a note names the first call by which every rule has missed one, or an empty list's call
    that leaves the entry with no suffix. The rules are tried in this order: `each` (the
    outlets of the first list's messages), `one` (every outlet a list sent from, sorted), `widest` (the outlet of the
    first list's message; a class with an inlet 1 only), `groups` and then `split` (each float inlet `c:float` i and
    each creation atom a of 0..LETVALUE_ATOMS-1) and `deal`; the first that predicts every call of a list of one or more
    atoms is written (`slice` at a positive count is `groups` too: its counts 0 and below tell them apart).
    `each` comes first: a one-outlet class that sends the list back (`ceil` of the integers) is `deal` atom for atom
    too. An empty list's calls give the suffix: none when they send nothing, `@0=<o>:<k>` when each sends one message
    of k atoms from outlet o; none either, with a note, when they send another way (`routeall`'s bang from its last
    outlet, which the box's atoms move): the empty list then keeps the path it has without the line, and no rule of
    DEALT_KINDS is written."""
    full = [c for c in calls if c["n"] >= 1]
    empty = [c for c in calls if c["n"] == 0]
    shapes = []
    for c in empty:
        s = tuple((o, len(a)) for o, a in c["sent"])
        if s not in shapes:
            shapes.append(s)
    notes = []
    if len(shapes) > 1 or (shapes and len(shapes[0]) > 1):
        # no suffix: the empty list keeps the path it has without the line
        bad = next(c for c in empty if tuple((o, len(a)) for o, a in c["sent"]) != shapes[0]) if len(shapes) > 1 \
            else empty[0]
        notes.append("an empty list sends no one message from one outlet, so the entry has no `@0` suffix: %s"
                     % call_text(name, sel, bad))
        shapes = []
    suffix = "@0=%d:%d" % shapes[0][0] if shapes and shapes[0] else ""
    head = full[0]["sent"]
    rules = [("each", [o for o, _ in head])]
    rules.append(("one", sorted({o for c in full for o, _ in c["sent"]})))
    if len(inlets) > 1 and head:
        rules.append(("widest", [head[0][0]]))
    for kind in ("groups", "split"):
        rules += [(kind, (a, i)) for i, t in enumerate(inlets) if t == "c:float" for a in range(LETVALUE_ATOMS)]
    rules.append(("deal", None))
    if notes:
        # a rule that names its atoms says an empty list with no suffix sends nothing
        rules = [r for r in rules if r[0] not in DEALT_KINDS]
    latest = 0
    for rule in rules:
        miss = next((j for j, c in enumerate(full) if not listsends_fits(rule, c)), None)
        if miss is None:
            return "%s=%s%s" % (sel, listsends_rule_text(rule), suffix), notes
        latest = max(latest, miss)
    return None, notes + ["no rule predicts every call; by this one each has missed one: %s"
                          % call_text(name, sel, full[latest])]


def measure_listsends(exe, name, vectors, d, letshapes):
    """The `listsends` value of a class its manifest lists under `listsends` (ext.rs `ListRule`; docs/DESIGN-externals.md
    2.11): for each of its `float` and `list` methods, the entry `fit_listsends` gives over the calls of
    `listsends_calls` at the creation vectors of `listsends_vectors`, space-separated; a method no rule fits gets no
    entry. The notes of `fit_listsends` are returned for the caller to print. Refused for a class with no `list` method or no `c:list1` outlet at its lines or a
    `letshapes` row: the line is for a class that sends the list it got. -> (value or None, [notes])."""
    sels = [method_selector(m) for m in d["methods"]]
    outs = list(d["outlets"]) + [t for row in (letshapes.split(" ; ") if letshapes else [])
                                 for t in re.search(r" out (.*?) heap ", row).group(1).split()]
    if "list" not in sels:
        raise Refused("its manifest lists it under `listsends`, and it has no `list` method")
    if "c:list1" not in outs:
        raise Refused("its manifest lists it under `listsends`, and it has no `c:list1` outlet at its lines or a "
                      "`letshapes` row")
    vecs = listsends_vectors(vectors, letshapes)
    entries, notes = [], []
    for sel in LISTSENDS_SELECTORS:
        if sel not in sels:
            continue
        entry, said = fit_listsends(name, sel, listsends_calls(exe, name, vecs, sel), d["inlets"])
        if entry:
            entries.append(entry)
        notes += ["listsends `%s`: %s" % (sel, n) for n in said]
    return " ".join(entries) or None, notes


def listsends_msgheap(exe, name, methods, state, given):
    """The `msgheap` entries of a `listsends` class's `float` and `list` methods (`op`'s output buffer, which grows to
    the longest result): for each such method the manifest's `msgheap` lines do not name (`given`), the messages of
    `listsends_lists` from the start 1 that take heap on a fresh instance made as `state` says (`msgheap_calls` at
    MSGHEAP_SR), as `measure_msgheap`'s (selector, vectors); none when no message takes any."""
    sels = [method_selector(m) for m in methods]
    out = []
    for sel in LISTSENDS_SELECTORS:
        if sel not in sels or sel in given:
            continue
        grow = []
        for n, atoms in listsends_lists(sel):
            if n == 0 or atoms[0] != value_text(LISTSENDS_STARTS[0]):
                continue
            his = msgheap_calls(exe, name, state, sel, atoms, MSGHEAP_SR)
            if his[1] > his[0]:
                grow.append(" ".join(atoms))
        if grow:
            out.append((sel, grow))
    return out


def measure_letvalues(exe, name, vector):
    """The `letvalues` value of a class its manifest lists under `letvalues` (ext.rs `LetValues`): for each float creation
    atom i of 0..LETVALUE_ATOMS-1 whose grid values (LETVALUE_INTS, the atoms before it 1) give lets other than those of
    the creation atoms `vector` (the first vector: the `inlets` / `outlets` lines) at some value and those at another,
    `arg<i>=<range>[,<range>...]`, the ranges of values that give those lets (`letvalue_ranges`; a range ends at the last
    integer of the grid, past which nothing is measured). An atom no value gives them at is no entry: the count of
    atoms, not a value, sets the lets there, which the manifest's vectors measure as a `variadic table`. A class whose
    lets change between the grid's points other than at an integer is refused (`letvalue_pieces`), and so is one the
    probes show no entry for: its manifest line is wrong."""
    base = lets_of(exe, name, vector)
    entries = []
    for i in range(LETVALUE_ATOMS):
        pieces = letvalue_pieces(lambda v: lets_of(exe, name, " ".join(["1"] * i + [value_text(v)])),
                                 "creation atom %d's values" % i)
        keep = [p for p in pieces if p[2] == base]
        if keep and len(keep) < len(pieces):
            entries.append("arg%d=%s" % (i, letvalue_ranges(pieces, base)))
    if not entries:
        raise Refused("its manifest lists it under `letvalues`, and no value of the integers %d..%d (each +- %s) in float "
                      "creation atoms 0..%d gives it lets other than its `inlets` / `outlets` lines while another value "
                      "gives it those" % (LETVALUE_INTS[0], LETVALUE_INTS[-1], value_text(LETVALUE_EPS),
                                          LETVALUE_ATOMS - 1))
    return " ".join(entries)


def parse_let_range(text):
    """One range of a `letvalues` entry as `letvalue_ranges` writes it and ext.rs `parse_let_range` reads it: (lo, hi),
    `lo` a bound `(value, closed)` or None for none, `hi` a bound; None when `text` is no range or an empty one."""
    def bound(s):
        try:
            x = float(s)
        except ValueError:
            return None
        return x if math.isfinite(x) and s.strip() == s and "_" not in s else None

    def upper(h):
        if h.startswith("<="):
            b = bound(h[2:])
            return None if b is None else (b, True)
        if h.startswith("<"):
            b = bound(h[1:])
            return None if b is None else (b, False)
        return None

    if ".." in text:
        lo_text, h = text.split("..", 1)
        a = bound(lo_text[:-1] if lo_text.endswith("<") else lo_text)
        lo = None if a is None else (a, not lo_text.endswith("<"))
        hi = upper(h)
        if lo is None or hi is None:
            return None
    elif text.startswith("<"):
        lo, hi = None, upper(text)
        if hi is None:
            return None
    else:
        v = bound(text)
        if v is None:
            return None
        lo, hi = (v, True), (v, True)
    if lo is not None and (lo[0] > hi[0] or (lo[0] == hi[0] and not (lo[1] and hi[1]))):
        return None
    return (lo, hi)


def in_let_range(r, x):
    """Whether the value x is in the range r (`parse_let_range`), as ext.rs `LetRange::contains` decides it."""
    lo, (b, hc) = r
    above = lo is None or x > lo[0] or (lo[1] and x == lo[0])
    return above and (x < b or (hc and x == b))


def parse_letvalues(value):
    """A descriptor's `letvalues` value (`arg<i>=<range>[,<range>...]` entries, ascending by i; ext.rs `parse_letvalues`)
    -> [(i, [range, ...])], the inverse of what `measure_letvalues` writes; Refused naming the entry that is none."""
    out = []
    for e in value.split():
        lhs, eq, vals = e.partition("=")
        if not eq or not re.fullmatch(r"arg[0-9]+", lhs):
            raise Refused("`%s` is not `arg<i>=<range>[,<range>...]`" % e)
        arg = int(lhs[3:])
        if out and out[-1][0] >= arg:
            raise Refused("`%s`: the entries are not ascending by argument, or one is listed twice" % e)
        ranges = []
        for x in vals.split(","):
            r = parse_let_range(x)
            if r is None:
                raise Refused("`%s`: `%s` is not a value or a non-empty range (`<b`, `<=b`, `a..<b`, `a..<=b`, `a<..<b`, "
                              "`a<..<=b`) of finite numbers" % (e, x))
            if ranges and (r[0] is None or ranges[-1][1][0] > r[0][0]
                           or (ranges[-1][1][0] == r[0][0] and ranges[-1][1][1] and r[0][1])):
                raise Refused("`%s`: the range `%s` is not above the one before it" % (e, x))
            ranges.append(r)
        out.append((arg, ranges))
    return out


def letvalues_build(entries, atoms):
    """Whether pdlang's `check_shape` builds the creation atoms `atoms` (floats, as text) by the `letvalues` entries
    (`parse_letvalues`): every listed atom present holds a value (read as the runtime's single-precision float) in one
    of its ranges."""
    return all(i >= len(atoms) or any(in_let_range(r, f32(float(atoms[i]))) for r in ranges) for i, ranges in entries)


# The sample rate the `msgheap` rules are measured at, and the one that tells a rule that grows with the rate (`sr`):
# crates/pdlang-control/src/control/ext.rs `MsgHeap::SR`.
MSGHEAP_SR = 48000
MSGHEAP_SR2 = 96000
# The calls of each measured message: a second call that takes nothing is a resize (`peak`), three that each take the
# same is a leak (`each`).
MSGHEAP_CALLS = 3
# The most atoms the driver's `msg` command passes (its `atoms` buffer, tests/tools/ext_descgen_driver.c): it cuts a longer
# message, so a vector past it is refused rather than measured short.
MSGHEAP_ATOMS = 64


def method_selector(token):
    """The selector of a `methods` word as the runtime describes it, `size(F)` -> `size`."""
    return token[:-1].rpartition("(")[0] if token.endswith(")") and "(" in token else token


def expand_vector(text):
    """A manifest message vector's atoms: its words, each `<k>*<atom>` standing for k copies of the atom (`40*1`)."""
    out = []
    for w in text.split():
        k, star, atom = w.partition("*")
        out += [atom] * int(k) if star and k.isdigit() and atom else [w]
    return out


def message_text(selector, atoms):
    """A message as a refusal quotes it, `` `size 400` ``."""
    return "`%s`" % " ".join([selector] + list(atoms))


def msgheap_calls(exe, name, state, selector, atoms, sr):
    """The heap (`heap_hi`) of a fresh instance at sample rate `sr` after its constructor, `dsp` and the state's
    messages, then after each of MSGHEAP_CALLS calls of `selector` with `atoms`. A post, a failed call or a refusal of
    the instance is a refusal: the measurement would not be the class's own."""
    args, lead = state
    script = ["reset %d 64 0" % sr, "setup", "new %s %s" % (name, args), "dsp 0"]
    script += ["msg 0 0 %s" % m for m in lead] + ["describe 0"]
    script += ["msg 0 0 %s %s" % (selector, " ".join(atoms)), "describe 0"] * MSGHEAP_CALLS
    rows = run_script(exe, script)
    what = message_text(selector, atoms)
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        raise Refused("msgheap: the constructor failed for `%s %s`" % (name, args))
    posts = [": ".join(r[2:]) for r in rows if r[0] == "post"]
    if posts or any(r[0] == "msg" and r[1] != "ok" for r in rows):
        raise Refused("msgheap: %s at %d Hz: %s" % (what, sr, posts[0] if posts else "the call failed"))
    starts = [i for i, r in enumerate(rows) if r[0] == "d" and r[1].startswith("class ")]
    return [int(describe_rows(rows[a:b])["heap_hi"]) for a, b in zip(starts, starts[1:] + [len(rows)])]


def msgheap_kind(what, his):
    """(kind, value) of the heaps `msgheap_calls` measured: (`peak`, the heap after one call) when the calls after the
    first take nothing, (`each`, what a call takes) when every call takes the same; a call that takes nothing past the
    constructor's heap, or growth of neither kind, is a refusal."""
    steps = [b - a for a, b in zip(his, his[1:])]
    if steps[0] <= 0:
        raise Refused("msgheap: %s takes no heap past the %d bytes before it: give the manifest a vector it grows at"
                      % (what, his[0]))
    if not any(steps[1:]):
        return "peak", his[1]
    if len(set(steps)) == 1:
        return "each", steps[0]
    raise Refused("msgheap: %s takes %s bytes over %d calls: neither a resize (`peak`) nor the same each call (`each`)"
                  % (what, ", ".join(map(str, steps)), len(steps)))


def measure_msgheap(exe, name, methods, entries, state):
    """The `msgheap` value (docs/DESIGN-externals.md 2.3): for each (selector, vectors) of `entries` (the manifest's
    `msgheap` lines of the class), the heap each vector's message takes on a fresh instance made as `state` says
    (`msgheap_calls`, `msgheap_kind`), at MSGHEAP_SR and MSGHEAP_SR2, and a size rule over the message's atoms fitted to
    the values (`fit_rule`, `count` the message's atoms) at MSGHEAP_SR: `<selector> <rule> <kind>`, with ` sr` when the
    rule at MSGHEAP_SR2 has twice the slope and the same offset (the argument is a duration). The entries are in the
    order of `methods` and joined by ` ; `. A selector that is not a method, a vector past MSGHEAP_ATOMS, kinds that differ
    between vectors, values no rule fits and a rule that moves with the rate otherwise are refusals naming the method."""
    sels = [method_selector(m) for m in methods]
    out = []
    for selector, vectors in sorted(entries, key=lambda e: sels.index(e[0]) if e[0] in sels else -1):
        if selector not in sels:
            raise Refused("msgheap: `%s` is not one of the methods of the class (%s)" % (selector, " ".join(sels)))
        atoms = [expand_vector(v) for v in vectors]
        for a in atoms:
            if len(a) > MSGHEAP_ATOMS:
                raise Refused("msgheap: a `%s` of %d atoms is past the %d the driver passes" % (selector, len(a), MSGHEAP_ATOMS))
        rules = []
        for sr in (MSGHEAP_SR, MSGHEAP_SR2):
            kinds = [msgheap_kind("%s at %d Hz" % (message_text(selector, a), sr), msgheap_calls(exe, name, state, selector, a, sr))
                     for a in atoms]
            if len(set(k for k, _ in kinds)) > 1:
                raise Refused("msgheap: `%s` is a %s at the vectors %s" % (
                    selector, " and a ".join(sorted(set(k for k, _ in kinds))), ";".join(vectors)))
            values = [v for _, v in kinds]
            rule = fit_rule(values, [" ".join(a) for a in atoms]) if len(atoms) > 1 else "const %d" % values[0]
            if rule is None:
                raise Refused("msgheap: `%s` takes %s bytes at %d Hz, matched by no rule over the message's atoms %s"
                              % (selector, values, sr, ";".join(vectors)))
            rules.append((kinds[0][0], rule))
        (kind, rule), (kind2, rule2) = rules
        if kind2 != kind:
            raise Refused("msgheap: `%s` is a %s at %d Hz and a %s at %d Hz" % (selector, kind, MSGHEAP_SR, kind2, MSGHEAP_SR2))
        sr = sr_suffix("msgheap: `%s`" % selector, rule, rule2)
        out.append("%s %s %s%s" % (escape_selector(selector), rule, kind, sr))
    return " ; ".join(out)


def is_flag(token):
    """Is `token` a creation flag, a word `-<word>` (`-suspoint`), as a manifest's `ctorflag` and `leak` lines write one?"""
    return re.fullmatch(r"-[^\s\d.-]\S*", token) is not None


def leak_steps(exe, name, state, call):
    """What each of MSGHEAP_CALLS calls of the message `call` (a selector and its atoms) adds to the heap of a fresh
    instance made as `state` says (`msgheap_calls`, at MSGHEAP_SR)."""
    sel, _, atoms = call.partition(" ")
    his = msgheap_calls(exe, name, state, sel, atoms.split(), MSGHEAP_SR)
    return [b - a for a, b in zip(his, his[1:])]


def measure_leaks(exe, name, methods, entries, args):
    """The `leaks` value (docs/DESIGN-externals.md 2.3): for each (trigger, value, lead-in messages, call) of `entries`
    (the manifest's `leak` lines of the class), the generator checks that the trigger turns on a heap leak of the call,
    on an instance of the creation atoms `args` given the lead-in messages first: with the trigger at `value` (a flag
    `<trigger> <value>` added to the creation atoms; a method, the message `<trigger> <value>` sent before the lead-in)
    each call takes the same bytes again and keeps them (a `msgheap` line's `each`); without the trigger, and for a flag at
    0 too, no call takes any. The value is `<trigger> <call selector>` per entry, joined by ` ; ` in the manifest's
    order. A trigger or call that is not a method of the class (a flag: not a word `-<word>`), a leak the trigger does not
    turn on and a call that takes heap without it (which a `msgheap` line measures) are refusals naming the class."""
    sels = [method_selector(m) for m in methods]
    out = []
    for trigger, value, lead, call in entries:
        csel = call.split()[0]
        if csel not in sels:
            raise Refused("leaks: `%s` is not one of the methods of the class (%s)" % (csel, " ".join(sels)))
        flag = is_flag(trigger)
        if not flag and trigger not in sels:
            raise Refused("leaks: `%s` is neither a flag `-<word>` nor one of the methods of the class" % trigger)

        def state(v):
            if v is None:
                return (args, lead)
            if flag:
                return (("%s %s %s" % (args, trigger, v)).strip(), lead)
            return (args, ["%s %s" % (trigger, v)] + lead)

        what = message_text(csel, call.split()[1:])
        on = leak_steps(exe, name, state(value), call)
        if on[0] <= 0 or len(set(on)) != 1:
            raise Refused("leaks: %s after `%s %s` takes %s bytes over %d calls, not the same bytes again on each call"
                          % (what, trigger, value, ", ".join(map(str, on)), len(on)))
        offs = [(None, "without `%s`" % trigger)] + ([("0", "after `%s 0`" % trigger)] if flag else [])
        for v, how in offs:
            steps = leak_steps(exe, name, state(v), call)
            if any(steps):
                raise Refused("leaks: %s %s takes %s bytes over %d calls: the leak is not the trigger's (a `msgheap` "
                              "line measures a method's own heap)" % (what, how, ", ".join(map(str, steps)), len(steps)))
        out.append("%s %s" % (escape_selector(trigger), escape_selector(csel)))
    return " ; ".join(out)


def describe_class(name, setup, src, incs, vectors, heap_msg, meta, work, extrt_obj, shared_objs=()):
    needs = meta.get("needs")
    exe = build_class(name, setup, src, incs, work, extrt_obj, shared_objs, meta.get("getbytes_header", False),
                      meta.get("tables", False), needs[0] if needs else None)
    ext_obj = os.path.join(work, "ext_%s.o" % re.sub(r"[^A-Za-z0-9]", "_", name))
    fft = None
    if FFT_ENTRIES & reached_symbols(ext_obj, shared_objs):
        # measured first: every later script is given the tables of the largest transform
        fft, FFT_TABLES[exe] = measure_fft(exe, name, vectors, meta.get("ctorflag"))
    # a class that reads the tables its creation atoms name is probed with the probe table's name too; one that reads a
    # table only in a method (`tables <class> method <selector>`) is not
    if meta.get("tables") and not meta.get("tables_method") and TABLE_PROBE not in vectors:
        vectors = list(vectors) + [TABLE_PROBE]
    # a `tablelets` class: each row as the manifest writes it, and its variants, whose first stands for it below
    written, variants = list(vectors), [[v] for v in vectors]
    if meta.get("tablelets"):
        other = [k for k in ("letvalues", "outshapes", "stored", "words", "refused_words") if meta.get(k)]
        if other:
            raise Refused("its manifest lists it under both `tablelets` and `%s`" % other[0])
        per, variants = map(list, zip(*(measure_row(exe, name, v) for v in vectors)))
        vectors = [vs[0] for vs in variants]
    else:
        per = [probe_vector(exe, name, v) for v in vectors]
    d = per[0]
    for p in per:
        if p.get("refusal"):
            raise Refused(p["refusal"])
    tables_method = meta.get("tables_method")
    table_atoms = None
    if fft is not None:
        atom = next((m for m in (re.fullmatch(r"arg(\d+) .* within \d+ \d+", e) for e in fft) if m), None)
        sized = [v for v in vectors if v.strip()]
        fft += ["%s message%s" % (escape_selector(sel), " arg%s" % atom.group(1)
                                  if atom and fft_message_atom(exe, name, sel, int(atom.group(1)), sized) else "")
                for sel in fft_methods(exe, name, d["methods"], vectors[0])]
    if tables_method:
        sels = [method_selector(m) for m in d["methods"]]
        if tables_method not in sels:
            raise Refused("tables: `%s` is not one of the methods of the class (%s)" % (tables_method, " ".join(sels)))
        if any(int(p.get("table_finds", 0)) for p in per):
            raise Refused("tables: the class looks a table up outside its `%s` method (in its constructor, dsp or perform)"
                          % tables_method)
        # the method's table atoms, measured on the probe tables; its probes in `sends` then name them
        PROBE_TABLES[exe] = table_lines()
        token = next(m for m in d["methods"] if method_selector(m) == tables_method)
        table_atoms = measure_table_atoms(exe, name, token, vectors[0])
        if table_atoms:
            TABLE_METHOD_PROBES[exe] = (tables_method, table_probe_messages(table_atoms[1]))
    if d.get("creators"):
        raise Refused("a creator of its constructor takes other creation arguments than the class (`creators %s`)"
                      % d["creators"])
    aliases = [a for a in d.get("aliases", "").split(" ") if a]
    for a in aliases:
        alias = probe_alias(exe, a, vectors[0])
        if alias is None or (alias["inlets"], alias["outlets"]) != (per[0]["inlets"], per[0]["outlets"]):
            raise Refused("a box of its creator `%s` is not made as one of the class (%s)" % (
                a, "the constructor failed" if alias is None else "inlets %s, outlets %s" % (
                    " ".join(alias["inlets"]), " ".join(alias["outlets"]))))
    if any(int(p.get("alloc_perform", 0)) for p in per):
        raise Refused("allocates in perform (needs a heap_perform cap)")
    shapes = [(tuple(p["inlets"]), tuple(p["outlets"])) for p in per]
    variadic = "none"
    if len(set(shapes)) > 1:
        items = []
        for what, idx in (("inlets", 0), ("outlets", 1)):
            counts = [len(s[idx]) for s in shapes]
            if len(set(counts)) == 1:
                continue
            f = fit_count(counts, vectors)
            if f is None:
                items = None
                break
            items.append("%s = %s" % (what, f))
        variadic = "table" if items is None or meta.get("tablelets") else " ; ".join(items)
    elif meta.get("tablelets"):
        raise Refused("its manifest lists it under `tablelets`, and no vector gives it lets other than the first's")
    # `sends`, the list lengths and a table class's heap rule are measured at the vectors of the first one's shape (every
    # vector for a class of one shape): the lets the `inlets` / `outlets` lines hold
    base = [v for vs, s in zip(variants, shapes) if s == shapes[0] for v in vs]
    others = [vs for vs, s in zip(variants, shapes) if s != shapes[0]] if meta.get("tablelets") else []
    fit = [variadic != "table" or s == shapes[0] for s in shapes]
    fitted = [v for v, f in zip(vectors, fit) if f]
    ctor = [p["heap_ctor"] for p, f in zip(per, fit) if f]
    rule = fit_rule(ctor, fitted) if len(fitted) > 1 else "const %d" % ctor[0]
    heap_args = None
    empty = [c for v, c in zip(fitted, ctor) if not v.strip()]
    sized = [v for v in fitted if v.strip()]
    if rule is None and len(empty) == 1 and len(sized) > 1:
        # the empty vector's heap is `heap_ctor`, the others measure a sizing atom (`measure_heap_args`)
        rule = "const %d" % empty[0]
        atom = [re.fullmatch(r"arg(\d+) .* within \d+ (\d+)", e) for e in fft or []]
        bound = next(((int(m.group(1)), int(m.group(2))) for m in atom if m), None)
        heap_args = measure_heap_args(exe, name, sized, empty[0], bound)
    if rule is None:
        raise Refused("heap_ctor %s is not matched by one rule over the creation arguments %s" % (ctor, fitted))
    heap_sr = measure_heap_sr(exe, name, empty[0]) if len(empty) == 1 else 0
    sends = lengths = one_atom = None
    if variadic in ("none", "table") and all(t[0] == "c" for t in d["inlets"] + d["outlets"]):
        lengths, one_atom = {}, {}
        sends = measure_sends(exe, name, base, d, lengths, one_atom)
    tick_lists = perform_lists = False
    if "c:list" in d["outlets"] and sends is None and any(t[0] == "s" for t in d["inlets"] + d["outlets"]):
        lengths, perform_lists = measure_perform_lists(exe, name, base, d)
        tick_lists = bool(lengths)
    if "c:list" in d["outlets"]:
        if sends is None and not tick_lists:
            raise Refused("a list outlet on a class whose lets the `sends` measurement does not cover")
    echoparts = None
    if meta.get("echoparts"):
        if sends is None:
            raise Refused("its manifest lists it under `echoparts`, and it has no `sends` line (a signal let)")
        if meta.get("outshapes"):
            raise Refused("its manifest lists it under both `outshapes` and `echoparts`")
        rows = []
        if meta.get("letshapes") and meta.get("letvalues"):
            rows = letshape_points(exe, name, vectors[0], measure_letvalues(exe, name, vectors[0]))
        rows += [(vs, SEND_INLET_VALUES) for vs in others]
        echoparts, notes = measure_echoparts(exe, name, base, d, meta.get("outprobes"), rows)
        for note in notes:
            print("externals: %s: %s" % (name, note), file=sys.stderr, flush=True)
    if sends is not None or tick_lists:
        d["outlets"] = list_outlets(d["outlets"], lengths, one_atom or {}, bool(meta.get("listsends")),
                                    echo_outlets(echoparts, d["outlets"]))
    if variadic == "table":
        # a row of the first vector's shape has the lines' lets, list lengths measured; another row's are as created, or
        # for a `tablelets` class measured with all that goes with them
        rows = []
        for v, s, p, vs in zip(written, shapes, per, variants):
            if s != shapes[0] and meta.get("tablelets"):
                rows.append("[%s] %s" % (v or "-", measure_table_lets(
                    exe, name, p, vs, sends is not None, bool(meta.get("listsends")), (echoparts or "").startswith("*"))))
                continue
            ins, outs = (d["inlets"], d["outlets"]) if s == shapes[0] else s
            rows.append("[%s] in %s out %s" % (v or "-", " ".join(map(escape_let, ins)), " ".join(map(escape_let, outs))))
        variadic = "table " + " ; ".join(rows)
    lines = [
        ("class", name), ("setup", setup),
        ("library", meta["library"]), ("pd", "0.56-5 %s  extrt 1" % PD_COMMIT),
        ("creation", " ".join(d["creation"])), ("inlets", " ".join(map(escape_let, d["inlets"]))),
        ("outlets", " ".join(map(escape_let, d["outlets"]))),
        ("methods", " ".join(map(escape_method, d["methods"])) or "(none)"), ("size", d["size"]), ("heap_ctor", rule), ("heap_msg", str(heap_msg)),
        ("clocks", d["clocks"]),
        ("alloc_in_perform", "no"),
        ("emits_from_perform", "yes" if perform_lists or any(int(p.get("emit_perform", 0)) for p in per) else "no"),
        ("variadic", variadic),
    ]
    if CONNECTION_QUERY in reached_symbols(ext_obj, shared_objs):
        scalars = connection_scalars(d["inlets"])
    else:
        scalars = derive_inlet_scalars(exe, name)
    if scalars:
        lines.append(("inlet_scalars", " ".join(scalars)))
    if d["proxies"]:
        lines.append(("proxy_inlets", proxy_entries(d["proxies"])))
    if sends is not None:
        lines.append(("sends", sends))
    close_sends = measure_close_sends(exe, name, base, d["methods"])
    if close_sends:
        lines.append(("close_sends", close_sends))
    if meta.get("multiout"):
        lines.append(("multiout", measure_multiout(exe, name, d, [f for f, _ in meta.get("ctorflag") or []])))
    letvalues = measure_letvalues(exe, name, vectors[0]) if meta.get("letvalues") else None
    if letvalues:
        lines.append(("letvalues", letvalues))
    if meta.get("letshapes"):
        if letvalues is None:
            raise Refused("its manifest lists it under `letshapes` and not under `letvalues`")
        if variadic != "none" or meta.get("words") or meta.get("refused_words"):
            raise Refused("its manifest lists it under `letshapes`, and its %s gives its outlets already"
                          % ("`variadic` line" if variadic != "none" else "`words` line"))
        lines.append(("letshapes", measure_letshapes(exe, name, vectors[0], letvalues, sends is not None,
                                                     bool(meta.get("outshapes")), meta.get("outprobes"))))
    msgheap = list(meta.get("msgheap") or [])
    if meta.get("listsends"):
        value, notes = measure_listsends(exe, name, vectors, d, dict(lines).get("letshapes"))
        for note in notes:
            # a method no rule fits (no entry: it keeps the long-list refusal), an empty list no suffix gives
            print("externals: %s: %s" % (name, note), file=sys.stderr, flush=True)
        if value:
            lines.append(("listsends", value))
            every = echo_outlets(echoparts, d["outlets"]) == set(range(len(d["outlets"])))
            if echoparts and re.search(r"(^|\s)list=", value) and not (every and echoparts.endswith("whole")):
                raise Refused("its manifest lists it under both `listsends` and `echoparts`, whose value `%s` is not "
                              "every outlet, `whole`" % echoparts)
        # the heap a float or a list takes (`op`'s result buffer), measured over the same lists
        msgheap += listsends_msgheap(exe, name, d["methods"], meta.get("msgheap_state") or (vectors[0], []),
                                     {sel for sel, _ in msgheap})
    outshapes = None
    if meta.get("outshapes"):
        if sends is None:
            raise Refused("its manifest lists it under `outshapes`, and it has no `sends` line (a signal let)")
        outshapes = measure_outshapes(exe, name, base, d, meta.get("outprobes"))
    stored = None
    if meta.get("stored"):
        if sends is None:
            raise Refused("its manifest lists it under `stored`, and it has no `sends` line (a signal let)")
        on_bang = {"bang", "list"} & {method_selector(m) for m in d["methods"]} == {"bang"}
        if meta.get("outshapes") or meta.get("symatoms") or meta.get("echoparts") and not on_bang:
            raise Refused("its manifest lists it under `stored` beside `outshapes` or `symatoms`, or beside `echoparts` "
                          "with no `bang` method or with a `list` one")
        rows = letshape_vectors(exe, name, vectors[0], letvalues) if meta.get("letshapes") else []
        stored, slots, note = measure_stored(exe, name, base + rows, d, heap_msg, echo_outlets(echoparts, d["outlets"]))
        if note:
            print("externals: %s: %s" % (name, note), file=sys.stderr, flush=True)
        else:
            lines.append(("symatoms", " ".join(slots)))
    if meta.get("symatoms"):
        # a slot's probes may send their name on in a shape of the `outshapes` line (`symbol2any`'s `(s):-`) or as a
        # part of the message (`break`)
        listsends = dict(lines).get("listsends")
        rows = (letshape_vectors(exe, name, vectors[0], letvalues)
                if meta.get("letshapes") and dealt_rule(listsends) else [])
        value, notes = measure_symatoms(exe, name, base, d, sends, {sel for sel, _ in msgheap}, outshapes, heap_msg,
                                        echoparts, listsends, rows)
        for note in notes:
            # a slot whose probe sends a symbol out, posts or allocates: no entry (a name there stays refused)
            print("externals: %s: %s" % (name, note), file=sys.stderr, flush=True)
        if value:
            lines.append(("symatoms", value))
    if outshapes:
        lines.append(("outshapes", outshapes))
    if echoparts:
        lines.append(("echoparts", echoparts))
    if stored:
        lines.append(("stored", stored))
    if msgheap:
        state = meta.get("msgheap_state") or (vectors[0], [])
        lines.append(("msgheap", measure_msgheap(exe, name, d["methods"], msgheap, state)))
    flags = []
    if meta.get("ctorflag"):
        flags.append(measure_flags(exe, name, shapes[0], d["outlets"], sends, vectors[0], meta["ctorflag"]))
    for flag in meta.get("ctorhang") or []:
        flags.append(measure_ctorhang(exe, name, vectors[0], flag))
    if any(flags):
        lines.append(("flags", " ; ".join(f for f in flags if f)))
    if heap_args:
        lines.append(("heap_args", heap_args))
    if heap_sr:
        lines.append(("heap_sr", str(heap_sr)))
    if tables_method:
        # the class reads a table only in that method, which a message names at run time (sigmund~'s `list`); `atoms`:
        # the message's atoms that name the tables, when the probe tables measured them (`measure_table_atoms`)
        lines.append(("tables", "method " + escape_selector(tables_method)
                      + ("" if not table_atoms else " atoms " + " ".join(map(str, table_atoms[0])))))
    elif meta.get("tables"):
        # the class reads the tables its creation atoms name (ELSE's buffer.c, cyclone's cybuf.c); `ch`: at the channel
        # they give (a manifest's `tables <class> ch`), else channel 0
        lines.append(("tables", "creation ch" if meta.get("tables_ch") else "creation"))
    if fft is not None:
        # the transform sizes the compiler gives the FFT tables at (pdlang_ext_fft_points)
        lines.append(("fft_points", " ; ".join(fft)))
    if meta.get("words") or meta.get("refused_words"):
        lines.append(("words", measure_words(exe, name, meta.get("words") or [], meta.get("refused_words") or [])))
    # the words whose outlets the `words` line gives (a list outlet of an unmeasured length refuses the box)
    shape_words = [w for w in meta.get("words") or [] if "c:list" not in probe_vector(exe, name, w)["outlets"]]
    if meta.get("heap_shape") or shape_words:
        heap_shape = measure_heap_shape(exe, name, sized, meta.get("ctorflag") or [], meta.get("heap_shape") or [],
                                        shape_words)
        if heap_shape:
            lines.append(("heap_shape", heap_shape))
    if aliases:
        # the other box names of the class (class_addcreator with the class's constructor and creation types)
        lines.append(("aliases", " ".join(escape_selector(a) for a in aliases)))
    if meta.get("leak"):
        lines.append(("leaks", measure_leaks(exe, name, d["methods"], meta["leak"], vectors[0])))
    if needs:
        if not needs[1]:
            raise Refused("`needs`: no other class of the library reaches `%s`" % needs[0])
        lines.append(("needs", " ".join([needs[0]] + needs[1])))
    if meta.get("heappow2"):
        # the rule's heap with no creation atom is the bare box's, which its vectors could not make
        value, bare = measure_heap_pow2(exe, name, meta["heappow2"])
        lines = [(k, "const %d" % bare if k == "heap_ctor" else v) for k, v in lines]
        lines.append(("heap_pow2", value))
    return desc_text(lines)


def needs_makers(fn, name, rows, head, work):
    """The classes of the manifest's `rows` but `name` whose code reaches the shared function `fn` (`reached_symbols`
    over the class's object and the shared objects): the classes a box of which makes, in Pd, what a `needs` class
    reads. Only a source whose text names `fn` is compiled; one that does not compile makes nothing."""
    shared_objs = [os.path.join(work, "shared_%s.o" % re.sub(r"[^A-Za-z0-9]", "_", os.path.basename(s)))
                   for s in head["shared"]]
    out = []
    for other, m in rows.items():
        if other == name:
            continue
        with open(m["src"], errors="replace") as f:
            if not re.search(r"\b%s\b" % re.escape(fn), f.read()):
                continue
        obj = os.path.join(work, "needs_%s.o" % re.sub(r"[^A-Za-z0-9]", "_", other))
        try:
            compile_class(m["src"], head["include"], obj, other in head["getbytes-header"])
        except Refused:
            continue
        if fn in reached_symbols(obj, shared_objs):
            out.append(other)
    return sorted(out)


# The rates past MSGHEAP_SR at which `measure_heap_sr` measures the empty vector's heap.
HEAP_SR_RATES = (MSGHEAP_SR2, 192000)


def heap_sr_eval(ctor, d, sr):
    """The bytes `heap_ctor` of `ctor` bytes and the `heap_sr` value `d` give at the rate `sr`, as
    crates/pdlang-control/src/control/ext.rs `ExtClass::ctor_heap` reads them: `ctor` plus
    ceil(d * (sr - MSGHEAP_SR) / MSGHEAP_SR) above MSGHEAP_SR, `ctor` at or below it."""
    return ctor + (-(-d * max(sr - MSGHEAP_SR, 0) // MSGHEAP_SR))


def measure_heap_sr(exe, name, ctor):
    """The `heap_sr` value (docs/DESIGN-externals.md 2.3) of a class whose empty vector's `heap_ctor` is `ctor` bytes:
    the heap after its constructor, `dsp` and 16 ticks with no creation atom, measured at MSGHEAP_SR and at each of
    HEAP_SR_RATES (`flag_heap`, its posts tolerated as `probe_vector` tolerates them), as the least integer D for which
    `heap_sr_eval` covers each rate's heap; 0 when the heap does not grow with the rate. A heap that grows by more than
    its first step per 48 kHz, past the 16-byte rounding of each step (a buffer whose size is not linear in the rate), is
    a refusal naming the class: the rule would not hold between the measured rates."""
    heaps = {sr: flag_heap(exe, name, "", sr, posts_ok=True) for sr in (MSGHEAP_SR,) + HEAP_SR_RATES}
    step = heaps[MSGHEAP_SR2] - heaps[MSGHEAP_SR]
    d = 0
    for sr in HEAP_SR_RATES:
        k = (sr - MSGHEAP_SR) // MSGHEAP_SR
        if heaps[sr] - heaps[MSGHEAP_SR] > k * (max(step, 0) + 16):
            raise Refused("heap_sr: `%s` takes %s bytes at %s Hz with no creation atom: not one step per 48 kHz"
                          % (name, ", ".join(str(heaps[r]) for r in sorted(heaps)), ", ".join(str(r) for r in sorted(heaps))))
        need = heaps[sr] - ctor
        if need > 0:
            d = max(d, (need - 1) * MSGHEAP_SR // (sr - MSGHEAP_SR) + 1)
    return d


# The values past the largest measured one at which `measure_heap_args` also measures a sizing atom: the runtime gives
# out 16-byte units, so a buffer of c * x bytes rounds up by a different amount at each x modulo 16, and a rule fitted
# at the manifest's values is raised by what these take past it.
HEAP_ARGS_SLACK = 15


def heap_args_eval(entry, x, sr):
    """The bytes the parsed `heap_args` entry (arg, upto, c, d, per_sample_rate) gives for the atom `x` at the rate
    `sr`, as crates/pdlang-control/src/control/ext.rs `ExtClass::ctor_heap` reads it (`MsgHeap::eval`): x rounded up,
    an `sr` entry's then scaled from MSGHEAP_SR."""
    _, _, c, d, per_sr = entry
    a = math.ceil(x)
    if per_sr:
        a = math.ceil(a * sr / MSGHEAP_SR)
    return c * a + d


def measure_heap_args(exe, name, vectors, ctor, bound=None):
    """The `heap_args` value (docs/DESIGN-externals.md 2.3) of a class whose heap the creation vectors `vectors` (every
    one of floats, the manifest's vectors but the empty one) size past its `heap_ctor` of `ctor` bytes: the vectors
    differ at one atom `i`, and the heap `flag_heap` measures at MSGHEAP_SR and MSGHEAP_SR2 is fitted over that atom
    (`fit_rule`): `arg<i> heap arg<i> * c + d`, with ` sr` when the rule at MSGHEAP_SR2 has twice the slope
    (`sr_suffix`), `d` raised to cover the atom's HEAP_ARGS_SLACK values past the largest measured one (none past HI when
    `bound` is `(i, HI)`, an `fft_points` atom entry's range, outside which the compiler refuses the box); when no rule
    fits at a rate (a size the C caps, or one that does not grow linearly), `arg<i> upto V heap const H`, H the largest
    heap measured and V the largest value. Each vector's heap is checked against the larger of `ctor` and the entry.
    Vectors that hold a symbol or differ at other than one atom are a refusal."""
    nums = vector_atoms(vectors)
    if any(None in n for n in nums) or len(set(len(n) for n in nums)) > 1:
        raise Refused("heap_args: the vectors %s past the empty one are not floats of one length" % ";".join(vectors))
    varying = [i for i in range(len(nums[0])) if len(set(n[i] for n in nums)) > 1]
    if len(varying) != 1:
        raise Refused("heap_args: the vectors %s differ at %d atoms, not one" % (";".join(vectors), len(varying)))
    i = varying[0]
    xs = [n[i] for n in nums]
    if any(x < 0 for x in xs):
        raise Refused("heap_args: a negative value of atom %d in %s" % (i, ";".join(vectors)))
    rates = (MSGHEAP_SR, MSGHEAP_SR2)
    heaps = {sr: [flag_heap(exe, name, v, sr) for v in vectors] for sr in rates}
    rules = [fit_rule(heaps[sr], vectors) for sr in rates]

    def at(x):
        return " ".join("%.9g" % (x if k == i else v) for k, v in enumerate(nums[0]))

    if None not in rules:
        per_sr = sr_suffix("heap_args: `arg%d`" % i, *rules)
        m = re.fullmatch(r"(?:const (-?\d+))|(?:arg(\d+) \* (-?\d+)(?: \+ (-?\d+))?)", rules[0])
        if m.group(1) is not None:
            c, d = 0, int(m.group(1))
        else:
            c, d = int(m.group(3)), int(m.group(4) or 0)
        if c < 0:
            raise Refused("heap_args: `arg%d` takes less heap as it grows (%s)" % (i, rules[0]))
        top = max(xs)
        slope = [i, None, c, 0, bool(per_sr)]
        for k in range(1, HEAP_ARGS_SLACK + 1):
            if bound is not None and bound[0] == i and top + k > bound[1]:
                break
            for sr in rates:
                d = max(d, flag_heap(exe, name, at(top + k), sr) - heap_args_eval(slope, top + k, sr))
        entry = [i, None, c, d, bool(per_sr)]
        text = ("arg%d * %d + %d" % (i, c, d) if d else "arg%d * %d" % (i, c)) if c else "const %d" % d
        value = "arg%d heap %s%s" % (i, text, per_sr if c else "")
    else:
        top = max(xs)
        if top != int(top):
            raise Refused("heap_args: the largest value of atom %d (%s) is not an integer" % (i, top))
        h = max(heaps[MSGHEAP_SR] + heaps[MSGHEAP_SR2])
        entry = [i, int(top), 0, h, False]
        value = "arg%d upto %d heap const %d" % (i, int(top), h)
    for sr in rates:
        for v, x, got in zip(vectors, xs, heaps[sr]):
            if max(ctor, heap_args_eval(entry, x, sr)) < got:
                raise Refused("heap_args: `%s %s` takes %d bytes at %d Hz, past the `%s` entry" % (name, v, got, sr, value))
    return value


# The most copies of one creation word `measure_heap_shape` makes an instance with.
HEAP_SHAPE_WORDS = 12


def fit_shape(points):
    """`(c, d)`, integers with c >= 0, for which max(0, c * n + d) is no smaller than h at every (n, h) of `points` (a
    count and the heap past the default shape's), c the rounded-up slope between the smallest and the largest count of
    a heap past 0 and d the least offset over those points; None when no heap is past 0 (the shape adds nothing)."""
    pos = [(n, h) for n, h in points if h > 0]
    if not pos:
        return None
    n0, n1 = min(n for n, _ in pos), max(n for n, _ in pos)
    h0, h1 = max(h for n, h in pos if n == n0), max(h for n, h in pos if n == n1)
    c = max(0, -(-(h1 - h0) // (n1 - n0))) if n1 > n0 else 0
    return c, max(h - c * n for n, h in pos)


def shape_rule(var, c, d):
    """A `heap_shape` term's rule text: `const D`, or `<var> * c [+ d]`."""
    if not c:
        return "const %d" % d
    return "%s * %d" % (var, c) + (" + %d" % d if d else "")


def shape_heaps(exe, name, vecs, base):
    """The heap past `base` (the default shape's) of an instance made with each vector of `vecs`, at MSGHEAP_SR; the
    same at MSGHEAP_SR2, or a refusal naming the vector (a term has no sample-rate form)."""
    out = []
    for v in vecs:
        h = [flag_heap(exe, name, v, sr) - base[sr] for sr in (MSGHEAP_SR, MSGHEAP_SR2)]
        if h[0] != h[1]:
            raise Refused("heap_shape: `%s %s` takes %d bytes past the default shape at %d Hz and %d at %d Hz"
                          % (name, v, h[0], MSGHEAP_SR, h[1], MSGHEAP_SR2))
        out.append(h[0])
    return out


def measure_heap_shape(exe, name, sized, flags, args, words):
    """The `heap_shape` value (docs/DESIGN-externals.md 2.3): the heap the creation shapes add past the default shape's,
    which every other heap rule was measured at. For each `(i, lo, hi)` of `args` (the manifest's: creation atom i, which
    the C truncates and clips to lo..hi, a missing atom 0), the instance made with the atoms before i 0 (each as absent)
    and each integer lo..hi at i: `arg<i> clip <lo> <hi> heap <rule>`; the value below lo, past hi and twice hi must take
    the heap of the bound, and a fraction that of its integer, else a refusal naming the value. For a class with `words`
    (those whose outlets the descriptor gives: no list outlet of an unmeasured length), the instance made with 1 to
    HEAP_SHAPE_WORDS copies of each word and with every word once: `words heap <rule>`, counted per outlet word. Each
    rule is fitted by `fit_shape` and holds as a bound at every point; none is written for a shape that adds nothing.
    The heap a term adds must be the same at the largest count over each sized vector of `sized` with fewer atoms than
    i (a float atom's term) and after each flag of `flags` at its largest value (the words' term), else a refusal: the
    term would not add to the other rules."""
    rates = (MSGHEAP_SR, MSGHEAP_SR2)
    base = {sr: flag_heap(exe, name, "", sr) for sr in rates}
    out = []
    for i, lo, hi in args:
        def at(x):
            return " ".join(["0"] * i + ["%.9g" % x])
        ns = list(range(lo, hi + 1))
        hs = shape_heaps(exe, name, [at(n) for n in ns], base)
        mid = (lo + hi) // 2
        for x, same in ((lo - 1, lo), (hi + 1, hi), (2 * hi + 1, hi), (mid + 0.75, mid)):
            got = shape_heaps(exe, name, [at(x)], base)[0]
            if got != hs[same - lo]:
                raise Refused("heap_shape: `%s %s` takes %d bytes past the default shape, not the %d of `%s` (atom %d is "
                              "not truncated and clipped to %d..%d)" % (name, at(x), got, hs[same - lo], at(same), i, lo, hi))
        fit = fit_shape(list(zip(ns, hs)))
        if fit is None:
            continue
        for v in sized:
            atoms = v.split()
            if len(atoms) >= i:
                continue
            padded = " ".join(atoms + ["0"] * (i - len(atoms)) + [str(hi)])
            got = flag_heap(exe, name, padded, MSGHEAP_SR) - flag_heap(exe, name, v, MSGHEAP_SR)
            if got != hs[-1]:
                raise Refused("heap_shape: `%s %s` takes %d bytes past `%s %s`, not the %d atom %d adds to the default "
                              "shape" % (name, padded, got, name, v, hs[-1], i))
        out.append("arg%d clip %d %d heap %s" % (i, lo, hi, shape_rule("arg%d" % i, *fit)))
    if words:
        vecs = [(j, " ".join([w] * j)) for w in words for j in range(1, HEAP_SHAPE_WORDS + 1)]
        vecs.append((len(words), " ".join(words)))
        hs = shape_heaps(exe, name, [v for _, v in vecs], base)
        fit = fit_shape([(n, h) for (n, _), h in zip(vecs, hs)])
        if fit is not None:
            for flag, values in flags:
                v = "%s %s" % (flag, values[-1])
                got = flag_heap(exe, name, "%s %s" % (v, vecs[-1][1]), MSGHEAP_SR) - flag_heap(exe, name, v, MSGHEAP_SR)
                if got != hs[-1]:
                    raise Refused("heap_shape: `%s %s %s` takes %d bytes past `%s %s`, not the %d its words add to the "
                                  "default shape" % (name, v, vecs[-1][1], got, name, v, hs[-1]))
            out.append("words heap %s" % shape_rule("words", *fit))
    return " ; ".join(out)


def flag_heap(exe, name, args, sr, posts_ok=False):
    """The heap high-water mark (`heap_hi`) of an instance made with the creation atoms `args` at sample rate `sr`, after
    its constructor, `dsp` and 16 ticks. A failed constructor or (unless `posts_ok`) a post is a refusal naming the
    atoms: the measurement would not be the class's own."""
    rows = run_script(exe, ["reset %d 64 0" % sr, "setup", "new %s %s" % (name, args), "dsp 0", "tick 0 16", "describe 0"])
    if not any(r[0] == "new" and r[1].startswith("inst=") for r in rows):
        raise Refused("flags: the constructor failed for `%s %s`" % (name, args))
    posts = [] if posts_ok else [": ".join(r[2:]) for r in rows if r[0] == "post"]
    if posts or any(r[0] == "dsp" and r[1] != "ok" for r in rows):
        raise Refused("flags: `%s %s` at %d Hz: %s" % (name, args, sr, posts[0] if posts else "the dsp method failed"))
    starts = [i for i, r in enumerate(rows) if r[0] == "d" and r[1].startswith("class ")]
    return int(describe_rows(rows[starts[-1]:])["heap_hi"])


def flag_lines_differ(exe, name, vec, shape, outlets, sends):
    """Does an instance made with `vec` have other lets than `shape` (the first vector's (inlets, outlets) as created), or,
    for a control class (`sends` not None), other `sends` or outlet tokens (`list_outlets`) than the descriptor's
    `sends` and `outlets`? A measurement the class's messages refuse is a difference too."""
    p = probe_vector(exe, name, vec)
    if (tuple(p["inlets"]), tuple(p["outlets"])) != shape:
        return True
    if sends is None:
        return False
    lengths, one_atom = {}, {}
    try:
        s = measure_sends(exe, name, [vec], p, lengths, one_atom)
        outs = list_outlets(p["outlets"], lengths, one_atom)
    except Refused:
        return True
    return s != sends or outs != outlets


def sr_suffix(what, rule, rule2):
    """`` sr`` when the rule fitted at MSGHEAP_SR2 has twice the slope of the one at MSGHEAP_SR and the same offset (the
    argument is a duration), `` `` when they are equal; a refusal naming `what` otherwise."""
    if rule2 == rule:
        return ""
    m, m2 = (re.fullmatch(r"(arg\d+) \* (-?\d+)( \+ -?\d+)?", r) for r in (rule, rule2))
    if not (m and m2 and m.group(1) == m2.group(1) and int(m2.group(2)) == 2 * int(m.group(2))
            and m.group(3) == m2.group(3)):
        raise Refused("%s is `%s` at %d Hz and `%s` at %d Hz: not one rule of an argument that grows with the sample rate"
                      % (what, rule, MSGHEAP_SR, rule2, MSGHEAP_SR2))
    return " sr"


def log2_value(rule, x):
    """A rule `fit_log2` wrote, at the float x: `a * floor(x) + e * floor(log2(floor(x))) + d`."""
    m = re.fullmatch(r"arg0 \* (-?\d+) \+ ilog2 \* (-?\d+)(?: \+ (-?\d+))?", rule)
    n = int(math.floor(x))
    return int(m.group(1)) * n + int(m.group(2)) * (n.bit_length() - 1) + int(m.group(3) or 0)


def fit_log2(values, xs):
    """`arg0 * a + ilog2 * e + d`: the heap over a flag's float x as a line in x plus a line in floor(log2(x)) (a class that
    keeps a buffer of x points beside one of a few entries per octave of x: `sigmund~ -npts`), the same integers giving
    every value. Fitted to the first three of four or more values, each a power of two (a class that rounds its float to
    one is measured where it does not); None when no such rule gives them."""
    try:
        ns = [int(x) for x in xs]
    except ValueError:
        return None
    if len(ns) < 4 or any(n < 1 or n & (n - 1) or str(n) != x for n, x in zip(ns, xs)) or len(set(ns)) != len(ns):
        return None
    ls = [n.bit_length() - 1 for n in ns]
    # a * n + e * l + d at the first three: two differences give a and e
    (n0, n1, n2), (l0, l1, l2), (v0, v1, v2) = ns[:3], ls[:3], values[:3]
    det = (n1 - n0) * (l2 - l0) - (n2 - n0) * (l1 - l0)
    if not det:
        return None
    a = ((v1 - v0) * (l2 - l0) - (v2 - v0) * (l1 - l0)) / det
    e = ((n1 - n0) * (v2 - v0) - (n2 - n0) * (v1 - v0)) / det
    d = v0 - a * n0 - e * l0
    if not all(abs(k - round(k)) < 1e-9 for k in (a, e, d)):
        return None
    rule = "arg0 * %d + ilog2 * %d" % (round(a), round(e)) + (" + %d" % round(d) if round(d) else "")
    return rule if all(log2_value(rule, n) == v for n, v in zip(ns, values)) else None


def log2_bound(exe, name, flag, values, rule, sr):
    """` within LO HI`: a `fit_log2` rule of a flag holds between its smallest and largest value, checked as a bound (no
    smaller than the heap) at the float halfway between each two values, which a class that rounds it posts; the
    heap is not a line there. A heap past the rule is a refusal."""
    xs = sorted(int(v) for v in values)
    for lo, hi in zip(xs, xs[1:]):
        mid = (lo + hi) // 2 + 1
        h = flag_heap(exe, name, "%s %d" % (flag, mid), sr, posts_ok=True)
        if h > log2_value(rule, mid):
            raise Refused("flags: `%s %d` takes %d bytes at %d Hz, past the rule `%s` (%d)"
                          % (flag, mid, h, sr, rule, log2_value(rule, mid)))
    return " within %d %d" % (xs[0], xs[-1])


def measure_flags(exe, name, shape, outlets, sends, base, entries):
    """The `flags` value (docs/DESIGN-externals.md 2.3): for each (flag, values) of `entries` (the manifest's `ctorflag`
    lines of the class, in their order), the instance made with the creation atoms `<flag> <value>` alone at each value.
    `<flag> refused` when one has other lets or sends than the descriptor's lines (`flag_lines_differ`); else
    `<flag> heap <rule>`, the rule over the value (`arg0`) fitted to the heaps `flag_heap` measured at MSGHEAP_SR, with
    ` sr` when the rule at MSGHEAP_SR2 has twice the slope (`sr_suffix`); no entry when the heap is a constant no larger
    than the base vector's `base` (the flag sizes nothing: `-seed`). Then, for each two flags of `heap` entries, the
    instance made with `<a> <x> <b> <y>` at each pair of their values: `<a> <b> pair A B C D` when the same integers
    fit the heaps at both rates as A x y + B x + C y + D (`fit_pair`), no entry otherwise (pdlang refuses the two
    together). Entries joined by ` ; `; a heap no rule fits is a refusal naming the flag."""
    out, sized = [], []
    base_heap = flag_heap(exe, name, base, MSGHEAP_SR)
    for flag, values in entries:
        vecs = ["%s %s" % (flag, v) for v in values]
        if any(flag_lines_differ(exe, name, v, shape, outlets, sends) for v in vecs):
            out.append("%s refused" % escape_selector(flag))
            continue
        rules = []
        within = ""
        for sr in (MSGHEAP_SR, MSGHEAP_SR2):
            heaps = [flag_heap(exe, name, v, sr) for v in vecs]
            rule = fit_rule(heaps, values) if len(values) > 1 else "const %d" % heaps[0]
            if rule is None:
                rule = fit_log2(heaps, values)
                if rule is not None:
                    within = log2_bound(exe, name, flag, values, rule, sr)
            if rule is None:
                raise Refused("flags: `%s` takes %s bytes at %d Hz at the values %s, matched by no rule over the value"
                              % (flag, heaps, sr, ";".join(values)))
            rules.append(rule)
        sr = sr_suffix("flags: `%s`" % flag, *rules) + within
        m = re.fullmatch(r"const (\d+)", rules[0])
        if m and not sr and int(m.group(1)) <= base_heap:
            continue
        out.append("%s heap %s%s" % (escape_selector(flag), rules[0], sr))
        sized.append((flag, values))
    for i, (a, xs) in enumerate(sized):
        for b, ys in sized[i + 1:]:
            coef = [fit_pair(xs, ys, [[flag_heap(exe, name, "%s %s %s %s" % (a, x, b, y), sr) for y in ys] for x in xs])
                    for sr in (MSGHEAP_SR, MSGHEAP_SR2)]
            if coef[0] is not None and coef[0] == coef[1]:
                out.append("%s %s pair %s" % (escape_selector(a), escape_selector(b), " ".join(map(str, coef[0]))))
    return " ; ".join(out)


def fit_pair(xs, ys, heaps):
    """[A, B, C, D], integers, with `heaps[i][j]` = A x y + B x + C y + D for x = xs[i], y = ys[j] at every point of the
    grid, or None when no such integers fit it."""
    x, y = [float(v) for v in xs], [float(v) for v in ys]
    slope = [(heaps[1][j] - heaps[0][j]) / (x[1] - x[0]) for j in range(len(y))]
    icpt = [heaps[0][j] - slope[j] * x[0] for j in range(len(y))]
    a = (slope[1] - slope[0]) / (y[1] - y[0])
    c = (icpt[1] - icpt[0]) / (y[1] - y[0])
    coef = [a, slope[0] - a * y[0], c, icpt[0] - c * y[0]]
    if any(k != int(k) for k in coef):
        return None
    coef = [int(k) for k in coef]
    ok = all(abs(coef[0] * x[i] * y[j] + coef[1] * x[i] + coef[2] * y[j] + coef[3] - heaps[i][j]) < 1e-9
             for i in range(len(x)) for j in range(len(y)))
    return coef if ok else None


# How long a constructor may run before `measure_ctorhang` takes it as one that never returns, in seconds: every
# class's constructor under the runtime returns in well under one.
CTORHANG_SECONDS = 10


def measure_ctorhang(exe, name, base, flag):
    """The `flags` entry `<flag> hangs` (docs/DESIGN-externals.md 2.3) of a manifest's `ctorhang` line: the instance made
    with the creation atoms `base <flag>` must not return within CTORHANG_SECONDS (ELSE's `fdn.rev~` reads `-exp`
    without moving past it, so its argument loop never ends); a constructor that returns is a refusal naming the
    flag."""
    script = "\n".join(["reset 48000 64 0", "setup", "new %s %s %s" % (name, base, flag)]) + "\n"
    try:
        subprocess.run([exe], input=script.encode(), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                       timeout=CTORHANG_SECONDS)
    except subprocess.TimeoutExpired:
        return "%s hangs" % escape_selector(flag)
    raise Refused("ctorhang: the constructor returned for `%s %s %s`" % (name, base, flag))


def extrt_heap_bytes():
    """The heap of the runtime's introspection build, the most one instance the generator measures may take
    (externals/extrt/extrt.c `EXTRT_HEAP_BYTES`, a `(1 << k)` or a decimal)."""
    with open(EXTRT) as f:
        m = re.search(r"#define EXTRT_HEAP_BYTES \((?:1 << (\d+)|(\d+))\)", f.read())
    return 1 << int(m.group(1)) if m.group(1) else int(m.group(2))


def heap_pow2_term(pow2, mul, n):
    """A `heap_pow2` term's bytes at the integer n."""
    return mul * (2 ** n if pow2 else n)


def measure_heap_pow2(exe, name, entries):
    """The `heap_pow2` value (docs/DESIGN-externals.md 2.3) and the bare box's heap, from the manifest's `heappow2`
    entries of the class ((flag, pow2, default, lo, hi, values), read in its source): the instance made with every flag
    at once, `<flag> <v> ...`, at each point of the grid of their values, its heap (`flag_heap`) at MSGHEAP_SR and
    MSGHEAP_SR2. Each factor is the step of the heap between the first two values of its flag, the others at their
    first ones (a whole number of bytes, not negative), the constant what the first point leaves; the sum must give every
    point's heap at both rates, and each flag at one below its lower bound the heap at the bound (the clip; posts
    tolerated there). The bare
    box's heap is the sum at the defaults, which no vector measures (`fdn.rev~` mallocs 2^23 floats, past the runtime's
    heap), and `upto` the runtime's heap (`extrt_heap_bytes`). A heap the sum does not give is a refusal naming the
    point."""
    def atoms(point):
        return " ".join("%s %d" % (e[0], v) for e, v in zip(entries, point))

    first = [e[5][0] for e in entries]
    heaps = {}

    def heap(point, sr, posts_ok=False):
        key = (tuple(point), sr)
        if key not in heaps:
            heaps[key] = flag_heap(exe, name, atoms(point), sr, posts_ok)
        return heaps[key]

    h0 = heap(first, MSGHEAP_SR)
    muls = []
    for k, (flag, pow2, _, _, _, values) in enumerate(entries):
        p = list(first)
        p[k] = values[1]
        step = heap_pow2_term(pow2, 1, values[1]) - heap_pow2_term(pow2, 1, values[0])
        d = heap(p, MSGHEAP_SR) - h0
        if d < 0 or d % step:
            raise Refused("heap_pow2: `%s` takes %d bytes more at `%s` than at `%s`: no whole factor of %s"
                          % (name, d, atoms(p), atoms(first), flag))
        muls.append(d // step)
    add = h0 - sum(heap_pow2_term(e[1], m, v) for e, m, v in zip(entries, muls, first))

    def rule(point):
        return add + sum(heap_pow2_term(e[1], m, v) for e, m, v in zip(entries, muls, point))

    grid = [[]]
    for e in entries:
        grid = [g + [v] for g in grid for v in e[5]]
    for point in grid:
        for sr in (MSGHEAP_SR, MSGHEAP_SR2):
            if heap(point, sr) != rule(point):
                raise Refused("heap_pow2: `%s %s` takes %d bytes at %d Hz, the rule %d"
                              % (name, atoms(point), heap(point, sr), sr, rule(point)))
    for k, (flag, _, _, lo, _, _) in enumerate(entries):
        below, at = list(first), list(first)
        below[k], at[k] = lo - 1, lo
        # at its bound a class may post what the bound refuses (`fdn.rev~ -max 4` drops its default list of 8)
        if heap(below, MSGHEAP_SR, True) != heap(at, MSGHEAP_SR, True):
            raise Refused("heap_pow2: `%s %s` takes %d bytes and `%s` %d: %s is not clipped to %d"
                          % (name, atoms(below), heap(below, MSGHEAP_SR), atoms(at), heap(at, MSGHEAP_SR), flag, lo))
    terms = ["%s %s %d default %d %s" % (escape_selector(e[0]), "pow2" if e[1] else "line", m, e[2],
                                          "clip %d %d" % (e[3], e[4]) if e[4] is not None else "min %d" % e[3])
             for e, m in zip(entries, muls)]
    bare = rule([e[2] for e in entries])
    return " ; ".join(terms + ["const %d" % add, "upto %d" % extrt_heap_bytes()]), bare


# The descriptor format of each key that a format above 1 added (crates/pdlang-control/src/control/ext.rs `KEYS` pairs
# each key with its format). Every other key is format 1, the format of a descriptor with no `format` line.
LATER_KEYS = {"flags": 2, "heap_args": 3, "heap_sr": 4, "tables": 5, "close_sends": 6, "leaks": 7, "needs": 8,
              "heap_pow2": 9, "aliases": 10, "fft_points": 10, "words": 10, "heap_shape": 11, "letshapes": 12,
              "listsends": 13, "symatoms": 15, "outshapes": 16, "echoparts": 19, "stored": 20}
# The keys of LATER_KEYS the compiler's reader does not know yet (its `KEYS` table): a descriptor that holds one could
# not be embedded or read by a library's leg until the reader takes it. Empty: the reader takes every key.
UNREAD_KEYS = frozenset()
# The format of a `flags` line holding a `hangs` entry, of a `tables method <selector>` line, of a `flags` line
# holding an `ilog2` rule (`fit_log2`), and of a `tables method <selector> atoms <k>...` line (`measure_table_atoms`).
HANGS_FORMAT = 9
TABLES_METHOD_FORMAT = 10
LOG2_FORMAT = 10
TABLES_ATOMS_FORMAT = 14
# The format of an `outshapes` entry (the class's line or a `letshapes` row's) holding a selector class, `(s)` or
# `(n)`: a reader of format 16 would take it for a literal selector.
OUTSHAPES_SEL_FORMAT = 17
# The format of a `symatoms` line holding a `<slot>=*` entry (every atom of the slot): a reader of format 17 would
# refuse it as malformed.
SYMATOMS_ALL_FORMAT = 18
# The format of a `symatoms` line with a `list` or `anything` entry beside a `listsends` rule that names the atoms sent
# (`dealt_rule`): a reader of format 21 would build the call's arms for floats and drop each message with a name.
SYMATOMS_DEALT_FORMAT = 22
# The format of an `echoparts` line with `*` or `whole` and of a `stored bang` line: a reader of format 20 would refuse
# either as malformed.
ECHOPARTS_WHOLE_FORMAT = 21
STORED_BANG_FORMAT = 21
# The format of an `echoparts` line beside a `listsends` entry of the `list` method (`routeall`): a reader of format 22
# would refuse a list with a name the `symatoms` line admits, and send a one-atom list on as the atom.
ECHOPARTS_LIST_FORMAT = 23
# The format of a `variadic table` row with a `*` atom or with parts after its lets (`measure_table_lets`): a reader of
# format 23 would read `*` as a symbol and a part's words as lets.
TABLE_LETS_FORMAT = 24


def desc_text(lines):
    """A descriptor's text from its (key, value) lines: a `format <n>` line first only when a key is of a format n above
    1 (`LATER_KEYS`; a `flags` line with a `hangs` entry HANGS_FORMAT, a `tables method` line TABLES_METHOD_FORMAT, one
    with `atoms` TABLES_ATOMS_FORMAT, an `outshapes` entry with a selector class OUTSHAPES_SEL_FORMAT, a `symatoms`
    entry `<slot>=*` SYMATOMS_ALL_FORMAT, one beside a rule of DEALT_KINDS SYMATOMS_DEALT_FORMAT, an `echoparts` line
    with `*` or `whole` ECHOPARTS_WHOLE_FORMAT, one beside a `listsends` entry of the `list` method
    ECHOPARTS_LIST_FORMAT, a `stored bang` line STORED_BANG_FORMAT, a `variadic table` row with a `*` atom or a `heap`
    TABLE_LETS_FORMAT), so a descriptor of today's keys stays readable by every pdlang that knows them."""
    fmt = max([LATER_KEYS.get(k, 1) for k, _ in lines] + [1]
              + [HANGS_FORMAT for k, v in lines if k == "flags" and re.search(r"(^|; )\S+ hangs( ;|$)", v)]
              + [TABLES_METHOD_FORMAT for k, v in lines if k == "tables" and v.startswith("method ")]
              + [TABLES_ATOMS_FORMAT for k, v in lines if k == "tables" and " atoms " in v]
              + [LOG2_FORMAT for k, v in lines if k == "flags" and " ilog2 " in v]
              + [OUTSHAPES_SEL_FORMAT for k, v in lines
                 if k in ("outshapes", "letshapes") and re.search(r"[=,]\([sn]\):", v)]
              + [SYMATOMS_ALL_FORMAT for k, v in lines if k == "symatoms" and re.search(r"=\*(\s|$)", v)]
              + [SYMATOMS_DEALT_FORMAT for k, v in lines if k == "symatoms" and re.search(r"(^|\s)(list|anything)=", v)
                 and dealt_rule(dict(lines).get("listsends"))]
              + [ECHOPARTS_WHOLE_FORMAT for k, v in lines if k == "echoparts" and re.search(r"\*|whole", v)]
              + [ECHOPARTS_LIST_FORMAT for k, _ in lines if k == "echoparts"
                 and re.search(r"(^|\s)list=", dict(lines).get("listsends", ""))]
              + [STORED_BANG_FORMAT for k, v in lines if k == "stored" and v.startswith("bang ")]
              + [TABLE_LETS_FORMAT for k, v in lines if k == "variadic" and re.search(r"[\[ ]\*[\] ]| heap ", v)])
    if fmt > 1:
        lines = [("format", str(fmt))] + list(lines)
    return "".join("%-19s%s\n" % (k, v) for k, v in lines)


def library_line(lib, commit, up, path, licence):
    return "%s %s  %s  sha256 %s  licence %s" % (lib, commit, up, sha256(path), licence)


def describe_known(name, work, extrt_obj):
    m = MANIFEST[name]
    src = os.path.join(EXT, m["src"])
    meta = dict(library=library_line(m["lib"], m["commit"], m["up"], os.path.join(EXT, m.get("vendored", m["src"])),
                                     m["licence"]),
                getbytes_header=m.get("getbytes_header", False), tables=bool(m.get("tables_method")),
                tables_method=m.get("tables_method"), ctorflag=m.get("ctorflag"), words=m.get("words"),
                refused_words=m.get("refused_words"), heap_shape=m.get("heap_shape"))
    shared_objs = build_shared([os.path.join(EXT, s) for s in m.get("shared", [])], [], work)
    return describe_class(name, m["setup"], src, [], m["vectors"], m["heap_msg"], meta, work, extrt_obj, shared_objs)


SHAPES_HEAD = "# atoms\tinlets\toutlets\theap_ctor"


def shape_table(name, work, extrt_obj):
    """`--shapes`: what the constructor of the MANIFEST class `name` makes at each vector of its `shapes`, a line of tab
    separated fields each: the creation atoms (`-` for none), the inlets, the outlets (a list outlet with the length it
    sends) and the heap of the constructor and `dsp` in bytes, as the descriptor's lines of those names write them."""
    m = MANIFEST[name]
    shared_objs = build_shared([os.path.join(EXT, s) for s in m.get("shared", [])], [], work)
    exe = build_class(name, m["setup"], os.path.join(EXT, m["src"]), [], work, extrt_obj, shared_objs,
                      m.get("getbytes_header", False), bool(m.get("tables_method")))
    lines = [SHAPES_HEAD]
    for v in m["shapes"]:
        d = probe_vector(exe, name, v)
        if d.get("refusal"):
            raise Refused("`%s %s`: %s" % (name, v, d["refusal"]))
        lengths, _ = measure_perform_lists(exe, name, [v], d)
        outs = list_outlets(d["outlets"], lengths, {})
        lines.append("\t".join([v or "-", " ".join(d["inlets"]), " ".join(outs), str(d["heap_ctor"])]))
    return "\n".join(lines) + "\n"


# The kinds a library manifest gives a class: how pdlang builds it (docs/DESIGN-externals.md 2.10, "The derived kinds"):
# `signal` a unit, `control` a call target of the queue, `mixed` both, `described` a descriptor the lowering does not
# build. The generator does not read the kind; the library's tests and the leg that runs them do.
MANIFEST_KINDS = ("signal", "control", "mixed", "described")
MANIFEST_COLUMNS = ("class", "setup", "source", "upstream", "licence", "kind", "heap_msg", "vectors")
MANIFEST_KEYS = ("library", "commit", "include", "shared", "cross-cflags", "lib", "multiout", "letvalues", "letshapes",
                 "tablelets", "listsends", "symatoms", "outshapes", "echoparts", "stored", "outprobes", "getbytes-header",
                 "msgheap",
                 "msgheap-state", "ctorflag", "tables", "leak", "needs", "heappow2", "ctorhang")
# the header keys that name a class row, each repeatable
MANIFEST_CLASS_KEYS = ("multiout", "letvalues", "letshapes", "tablelets", "listsends", "symatoms", "outshapes",
                       "echoparts", "stored", "getbytes-header", "tables")
# the header keys that name a class row and say more of it (`read_msgheap`), each repeatable
MANIFEST_MSGHEAP_KEYS = ("msgheap", "msgheap-state", "ctorflag", "leak", "heappow2", "ctorhang", "outprobes")
HEAPPOW2_LINE = re.compile(r"(\S+) (-\S+) (pow2|line) default (\d+) (?:clip (\d+) (\d+)|min (\d+)) values (\S+)")


def read_msgheap(head, key, value, where):
    """One `msgheap`, `msgheap-state`, `ctorflag` or `leak` header line into `head[key]`: `msgheap <class> <selector>
    <vector>;<vector>...` adds (selector, vectors) to the class's list (each method once; a vector `-` is the message with
    no atom), `msgheap-state <class> <atoms> [, <message>]...` sets the class's (creation atoms, lead-in messages) (once
    per class; atoms `-` for none), `ctorflag <class> <flag> <value>;<value>...` adds (flag, values) to the class's
    list (each flag, a word `-<word>`, once; each value one float), and `leak <class> <trigger> <value> [, <message>]...
    , <call>` adds (trigger, value, lead-in messages, call) to the class's list (each trigger once; the value one float).
    `heappow2 <class> <flag> pow2|line default <d> clip <lo> <hi>|min <lo> values <v>;<v>...` adds (flag, pow2, d, lo,
    hi, [values]) to the class's list (each flag once; the default and bounds read in the class's source, the values
    integers within them), `ctorhang <class> <flag>` adds the flag to the class's list (each flag once) and
    `outprobes <class> <selector> <vector>;<vector>...` adds (selector, vectors) to the class's list as `msgheap` does
    (each selector once). A malformed line exits naming `where`."""
    if key == "heappow2":
        m = HEAPPOW2_LINE.fullmatch(" ".join(value.split()))
        if not m:
            sys.exit("ext_descgen: %s: want `heappow2 <class> <flag> pow2|line default <d> clip <lo> <hi>|min <lo> "
                     "values <v>;<v>...`" % where)
        name, flag, kind, d, lo, hi, lo2, vals = m.groups()
        lo, hi = int(lo if lo is not None else lo2), None if hi is None else int(hi)
        values = vals.split(";")
        if (not all(re.fullmatch(r"\d+", v) for v in values) or len(set(values)) < 2
                or any(int(v) < lo or (hi is not None and int(v) > hi) for v in values)
                or int(d) < lo or (hi is not None and int(d) > hi) or (kind == "pow2" and hi is None)):
            sys.exit("ext_descgen: %s: `heappow2` values are two or more integers and the default within the bounds; "
                     "a `pow2` flag has `clip`" % where)
        entries = head[key].setdefault(name, [])
        if any(e[0] == flag for e in entries):
            sys.exit("ext_descgen: %s: `heappow2 %s %s` given twice" % (where, name, flag))
        entries.append((flag, kind == "pow2", int(d), lo, hi, [int(v) for v in values]))
        return
    if key == "ctorhang":
        parts = value.split()
        if len(parts) != 2 or not is_flag(parts[1]):
            sys.exit("ext_descgen: %s: want `ctorhang <class> <flag>`, the flag `-<word>`" % where)
        entries = head[key].setdefault(parts[0], [])
        if parts[1] in entries:
            sys.exit("ext_descgen: %s: `ctorhang %s %s` given twice" % (where, parts[0], parts[1]))
        entries.append(parts[1])
        return
    if key == "leak":
        parts = [p.strip() for p in value.split(",")]
        head_words = parts[0].split()
        if len(parts) < 2 or not all(parts) or len(head_words) != 3 or not is_float_atom(head_words[2]):
            sys.exit("ext_descgen: %s: want `leak <class> <trigger> <value> [, <message>]... , <call>`, the value one float"
                     % where)
        name, trigger, v = head_words
        entries = head[key].setdefault(name, [])
        if any(t == trigger for t, _, _, _ in entries):
            sys.exit("ext_descgen: %s: `leak %s %s` given twice" % (where, name, trigger))
        entries.append((trigger, v, parts[1:-1], parts[-1]))
        return
    if key == "ctorflag":
        parts = value.split(None, 2)
        if len(parts) < 3 or not re.fullmatch(r"-\S+", parts[1]):
            sys.exit("ext_descgen: %s: want `ctorflag <class> <flag> <value>;<value>...`, the flag `-<word>`" % where)
        name, flag, rest = parts
        entries = head[key].setdefault(name, [])
        if any(f == flag for f, _ in entries):
            sys.exit("ext_descgen: %s: `ctorflag %s %s` given twice" % (where, name, flag))
        values = [v.strip() for v in rest.split(";")]
        if not all(is_float_atom(v) for v in values):
            sys.exit("ext_descgen: %s: a `ctorflag` value is one float" % where)
        entries.append((flag, values))
        return
    if key in ("msgheap", "outprobes"):
        parts = value.split(None, 2)
        if len(parts) < 3:
            sys.exit("ext_descgen: %s: want `%s <class> <selector> <vector>;<vector>...`" % (where, key))
        name, selector, rest = parts
        entries = head[key].setdefault(name, [])
        if any(s == selector for s, _ in entries):
            sys.exit("ext_descgen: %s: `%s %s %s` given twice" % (where, key, name, selector))
        raw = [v.strip() for v in rest.split(";")]
        if "" in raw:
            sys.exit("ext_descgen: %s: an empty vector (`-` is the message with no atom)" % where)
        entries.append((selector, ["" if v == "-" else v for v in raw]))
        return
    parts = value.split(None, 1)
    msgs = [m.strip() for m in parts[1].split(",")] if len(parts) == 2 else []
    if not msgs or not all(msgs):
        sys.exit("ext_descgen: %s: want `msgheap-state <class> <atoms> [, <message>]...` (`-` for no atom)" % where)
    if parts[0] in head[key]:
        sys.exit("ext_descgen: %s: `msgheap-state %s` given twice" % (where, parts[0]))
    head[key][parts[0]] = ("" if msgs[0] == "-" else msgs[0], msgs[1:])


def read_manifest(path):
    """An externals library's manifest (the template: pdlang-cyclone's `manifest.txt`): `#` comment lines, blank lines, header
    lines `<key> <value>` and one class row per line, `|`-separated columns:

        library       cyclone                    the library word of each descriptor's `library` line
        commit        9bc7fd1                    the upstream commit the sources were copied from (the same line)
        include       src/shared                 an include directory of the sources (repeatable)
        shared        src/shared/random.c        a source of helpers the classes call (repeatable): compiled once and
                                                 linked with each class (`build_shared`), and into the library
                                                 (externals/build.sh --shared)
        cross-cflags  -DX=1                      C flags of the wasm32 and arm builds only (externals/build.sh --cross-flags)
        lib           pdlang_cyclone             the static library's name, lib<lib>.a
        multiout      ffdelay~                   a class of a row below whose multichannel shapes the generator probes
                                                 (`measure_multiout`, the descriptor's `multiout` line; repeatable)
        letvalues     xfade~                     a class of a row below whose lets a creation value sets, whose values
                                                 the generator probes (`measure_letvalues`, the descriptor's `letvalues`
                                                 line; repeatable)
        letshapes     xfade~                     a class of a `letvalues` line below whose lets at the values its
                                                 `letvalues` entry leaves out the generator measures
                                                 (`measure_letshapes`, the descriptor's `letshapes` line, format 12;
                                                 repeatable)
        tablelets     routeall                   a class of a row below whose lets the count or the kinds of its
                                                 creation atoms set: each of its vectors is measured at more values
                                                 (`row_variants`), and one of other lets than the first's is a
                                                 `variadic table` row with the heap, scalars, proxies and sends of
                                                 its own (`measure_table_lets`, format 24); a vector's `*` is an atom
                                                 of either kind (repeatable)
        listsends     unmerge                    a class of a row below that sends the list it got, whose calls of a
                                                 float and of lists of 0..16 atoms the generator measures and fits to
                                                 a rule (`measure_listsends`, the descriptor's `listsends` line,
                                                 format 13; no line, a note printed, when no rule fits), and whose
                                                 `float` / `list` heap it measures over those lists (`msgheap`
                                                 entries, `listsends_msgheap`; repeatable)
        symatoms      onebang                    a control class of a row below whose `symbol` and `anything` slots
                                                 the generator probes with a name at atom 0 (`measure_symatoms`, the
                                                 descriptor's `symatoms` line, format 15; a slot whose probe sends a
                                                 symbol out, posts or allocates gets no entry, a note printed; for a
                                                 class with an `outshapes` or `echoparts` line also the `list` slot,
                                                 and names past atom 0, `<slot>=*`, format 18; for one
                                                 with a `listsends` rule that places each atom, the `list`
                                                 and `anything` slots against that rule, format 22). An
                                                 opt-in, as `listsends`: the probes run only for the classes a library
                                                 lists, so no other descriptor moves (repeatable)
        outshapes     float2bits                 a control class of a row below whose outlets' messages the generator
                                                 records by selector and atom types under its `sends` probes
                                                 (`measure_outshapes`, the descriptor's `outshapes` line, format 16),
                                                 an opt-in as `symatoms` is (repeatable)
        echoparts     break                      a control class of a row below whose outlets send parts of the
                                                 message a call got, each a run of its atoms led by a symbol atom:
                                                 the generator measures which outlets do (`measure_echoparts`, the
                                                 descriptor's `echoparts` line, format 19; `whole`, format 21,
                                                 where each message is the call's whole; `*`, every outlet of
                                                 every box, for a class of a `letshapes` line; an outlet that sends
                                                 anything else is left out, a note printed), and the class's
                                                 `symatoms` slots take a part as they do a shape of an `outshapes`
                                                 line; not beside an `outshapes` line (repeatable)
        stored        hot                        a control class of a row below that keeps the last message an inlet
                                                 got and sends it on a later call or from a clock: the generator
                                                 finds the line whose model gives every message out under its probes
                                                 (`measure_stored`, the descriptor's `stored` line, format 20, and
                                                 its `symatoms` line; none, with a note, when no line does); `stored
                                                 bang`, format 21, for a class with a `bang` method that sends the
                                                 message and no `list` one (`changed`), which may be listed under
                                                 `echoparts` too for the outlets that send only the call's own message;
                                                 not beside `outshapes` or `symatoms` (repeatable)
        outprobes     factor float 1;2;4         messages (a selector, then its vectors as `msgheap` writes them) into
                                                 the first inlet of a class of an `outshapes` or `echoparts` line, sent
                                                 to one more instance under its measurement (`outprobe_set`), so that
                                                 shapes no `sends` probe reaches are measured: a list of each length
                                                 `factor` sends; repeatable, each selector of a class once
        getbytes-header limit                   a class of a row below whose C reallocs or frees a block it took with
                                                 getbytes (Pd's libc build allows it): compiled with the getbytes family
                                                 that writes malloc's header (HDR_GETBYTES_FLAGS), here, in the library
                                                 (externals/build.sh) and in the suite's native rows
                                                 (tests/tools/render.sh); its heap_ctor counts the header (repeatable)
        msgheap       mov.avg~ size 100;400;1000 a method of a class of a row below that allocates past the constructor,
                                                 and the message vectors (`;`-separated, `-` none, a word `<k>*<atom>`
                                                 k copies of the atom) the generator sends it to measure the heap each
                                                 takes (`measure_msgheap`, the descriptor's `msgheap` line; repeatable,
                                                 each method of a class once)
        msgheap-state limit 10 , bang            the instance those measurements make: its creation atoms (`-` none;
                                                 without the line, the class's first vector) and the messages sent to
                                                 it first, `,`-separated (`limit` stores a message only once a first
                                                 one has closed it; once per class)
        ctorflag      rand.hist -size 100;1000   a creation flag of a class of a row below and the values (`;`-separated,
                                                 one float each) the generator makes an instance with, `<flag> <value>`
                                                 alone, to measure what the flag does (`measure_flags`, the
                                                 descriptor's `flags` line; repeatable, each flag of a class once)
        leak          envgen~ -suspoint 2 , list 0 20 1 50 0.6 100 0 , attack
                                                 a trigger of a class of a row below (a creation flag, or a method)
                                                 that turns on a heap leak: at the value, after the lead-in messages
                                                 (`,`-separated), each call of the last message keeps a block it never
                                                 frees (`measure_leaks`, the descriptor's `leaks` line; repeatable,
                                                 each trigger of a class once)
        tables        tabreader~                a class of a row below that reads the Pd tables its creation atoms name
                                                 (ELSE's buffer.c): it may call the runtime's table calls
                                                 (TABLE_SYMBOLS), which refuse every other class, and its descriptor
                                                 has the line `tables creation`; `tables <class> ch` for a class that
                                                 passes `buffer_init` a channel its creation atoms give (`tabreader~`),
                                                 the line `tables creation ch`; `tables <class> method <selector>` for
                                                 a class that looks a table up only in that method, which a message
                                                 names at run time (sigmund~'s `list`): the line `tables method
                                                 <selector>` (format 10), the class probed with no table name and
                                                 refused when its constructor, dsp or perform looks one up or the
                                                 selector is none of its methods (each class once)
        needs         xmod~ init_sine_table      a class of a row below that reads what a function of a shared source
                                                 makes (ELSE's sine table) and its setup does not make: the generator
                                                 runs the function before the class's setup, and the descriptor's
                                                 `needs` line names it and the other classes of the rows whose code
                                                 reaches it (`needs_makers`; repeatable, each class once)
        heappow2      fdn.rev~ -size pow2 default 23 clip 16 30 values 16;17;18
                                                 a flag of a class of a row below whose float sizes a buffer of
                                                 2^n (`pow2`) or n (`line`) units, its default and bounds read in
                                                 the class's source (`clip lo hi`, or `min lo`), and the values the
                                                 generator measures the grid of the class's flags at
                                                 (`measure_heap_pow2`, the descriptor's `heap_pow2` line, which
                                                 replaces its `heap_ctor` rule; repeatable, each flag once)
        ctorhang      fdn.rev~ -exp              a flag with which the class's constructor never returns
                                                 (`measure_ctorhang`, the `flags` entry `<flag> hangs`; repeatable)
        <class> | <setup> | <source> | <upstream path> | <licence> | <kind> | <heap_msg> | <vectors>

    A source and an include directory are relative to the manifest's directory. The vectors are the creation-argument vectors
    the generator probes, `;`-separated, `-` for the empty one (no argument). -> (header {key: value, `include`: [dirs], `shared`: [sources], `multiout` / `letvalues` / `letshapes` / `listsends` / `symatoms` / `outshapes` / `echoparts` / `getbytes-header` / `tables`: [classes], `tables-ch`: [the `tables` classes of `ch`], `tables-method`: {class: selector},
    `msgheap` / `outprobes`: {class: [(selector, [vectors])]}, `msgheap-state`: {class: (atoms, [messages])},
    `ctorflag`: {class: [(flag, [values])]}, `leak`: {class: [(trigger, value, [messages], call)]}},
    {class: dict(setup, src, up, licence, kind, heap_msg, vectors)}) in the file's order, paths absolute; a malformed line
    exits naming its line number."""
    root = os.path.dirname(os.path.abspath(path))
    head = {"include": [], "shared": []}
    head.update((k, []) for k in MANIFEST_CLASS_KEYS)
    head["tables-ch"] = []
    head["tables-method"] = {}
    head["needs"] = {}
    head.update((k, {}) for k in MANIFEST_MSGHEAP_KEYS)
    rows = {}
    with open(path) as f:
        for no, ln in enumerate(f, 1):
            ln = ln.strip()
            if not ln or ln.startswith("#"):
                continue
            where = "%s:%d" % (path, no)
            if "|" not in ln:
                key, _, value = ln.partition(" ")
                if key not in MANIFEST_KEYS or not value.strip():
                    sys.exit("ext_descgen: %s: want `<key> <value>` with a key of %s, or a class row" % (where, ", ".join(MANIFEST_KEYS)))
                if key in ("include", "shared"):
                    head[key].append(os.path.join(root, value.strip()))
                elif key == "tables":
                    words = value.split()
                    if not (len(words) == 1 or words[1:] == ["ch"] or len(words) == 3 and words[1] == "method"):
                        sys.exit("ext_descgen: %s: want `tables <class>`, `tables <class> ch` or `tables <class> method "
                                 "<selector>`" % where)
                    if words[0] in head[key]:
                        sys.exit("ext_descgen: %s: `tables %s` given twice" % (where, words[0]))
                    head[key].append(words[0])
                    if words[1:] == ["ch"]:
                        head["tables-ch"].append(words[0])
                    elif words[1:]:
                        head["tables-method"][words[0]] = words[2]
                elif key == "needs":
                    words = value.split()
                    if len(words) != 2 or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", words[1]):
                        sys.exit("ext_descgen: %s: want `needs <class> <function>`, the function a C name" % where)
                    if words[0] in head[key]:
                        sys.exit("ext_descgen: %s: `needs %s` given twice" % (where, words[0]))
                    head[key][words[0]] = words[1]
                elif key in MANIFEST_CLASS_KEYS:
                    head[key].append(value.strip())
                elif key in MANIFEST_MSGHEAP_KEYS:
                    read_msgheap(head, key, value.strip(), where)
                elif key in head:
                    sys.exit("ext_descgen: %s: `%s` given twice" % (where, key))
                else:
                    head[key] = value.strip()
                continue
            cols = [c.strip() for c in ln.split("|")]
            if len(cols) != len(MANIFEST_COLUMNS):
                sys.exit("ext_descgen: %s: a class row has %d columns, not the %d of `%s`" % (
                    where, len(cols), len(MANIFEST_COLUMNS), " | ".join(MANIFEST_COLUMNS)))
            name, setup, src, up, licence, kind, heap_msg, vectors = cols
            if name in rows:
                sys.exit("ext_descgen: %s: class `%s` listed twice" % (where, name))
            if kind not in MANIFEST_KINDS:
                sys.exit("ext_descgen: %s: kind `%s` is not one of %s" % (where, kind, ", ".join(MANIFEST_KINDS)))
            if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", setup) or not heap_msg.isdigit() or not vectors:
                sys.exit("ext_descgen: %s: want a C setup name, a heap_msg in bytes and the vectors (`-` for none)" % where)
            rows[name] = dict(setup=setup, src=os.path.join(root, src), up=up, licence=licence, kind=kind, heap_msg=int(heap_msg),
                              vectors=["" if v.strip() == "-" else v.strip() for v in vectors.split(";")])
    for key in ("library", "commit"):
        if key not in head:
            sys.exit("ext_descgen: %s: no `%s` line" % (path, key))
    if not rows:
        sys.exit("ext_descgen: %s: no class row" % path)
    for key in MANIFEST_CLASS_KEYS + MANIFEST_MSGHEAP_KEYS + ("needs",):
        for name in head[key]:
            if name not in rows:
                sys.exit("ext_descgen: %s: `%s %s` names no class row" % (path, key, name))
    for name in head["msgheap-state"]:
        if name not in head["msgheap"]:
            sys.exit("ext_descgen: %s: `msgheap-state %s` names a class no `msgheap` line measures" % (path, name))
    for name in head["outprobes"]:
        if name not in head["outshapes"] + head["echoparts"]:
            sys.exit("ext_descgen: %s: `outprobes %s` names a class no `outshapes` line lists" % (path, name))
    return head, rows


def describe_manifest(path, out, work, extrt_obj):
    """Every class row of the manifest at `path` through `describe_class`, written to `out`/<class>.desc. -> exit status."""
    head, rows = read_manifest(path)
    os.makedirs(out, exist_ok=True)
    rc = 0
    shared_objs = build_shared(head["shared"], head["include"], work)
    for name, m in rows.items():
        meta = dict(library=library_line(head["library"], head["commit"], m["up"], m["src"], m["licence"]),
                    multiout=name in head["multiout"], letvalues=name in head["letvalues"],
                    letshapes=name in head["letshapes"], listsends=name in head["listsends"], symatoms=name in head["symatoms"], outshapes=name in head["outshapes"], getbytes_header=name in head["getbytes-header"], msgheap=head["msgheap"].get(name),
                    msgheap_state=head["msgheap-state"].get(name), ctorflag=head["ctorflag"].get(name),
                    tables=name in head["tables"], tables_ch=name in head["tables-ch"],
                    tables_method=head["tables-method"].get(name), leak=head["leak"].get(name),
                    heappow2=head["heappow2"].get(name), ctorhang=head["ctorhang"].get(name),
                    outprobes=head["outprobes"].get(name), echoparts=name in head["echoparts"],
                    stored=name in head["stored"], tablelets=name in head["tablelets"])
        if name in head["needs"]:
            fn = head["needs"][name]
            meta["needs"] = (fn, needs_makers(fn, name, rows, head, work))
        try:
            text = describe_class(name, m["setup"], m["src"], head["include"], m["vectors"], m["heap_msg"], meta, work, extrt_obj,
                                  shared_objs)
        except Refused as e:
            print("externals: %s: refused: %s" % (name, e), file=sys.stderr)
            rc = 1
            continue
        with open(os.path.join(out, name + ".desc"), "w") as f:
            f.write(text)
        # flushed: a log of stdout and stderr together keeps each line whole
        print("wrote %s" % os.path.join(out, name + ".desc"), flush=True)
    return rc


def parse_desc(path):
    d = {}
    with open(path) as f:
        for ln in f:
            if ln.strip():
                k, _, v = ln.rstrip("\n").partition(" ")
                d[k] = v.strip()
    return d


def kinds(tokens):
    return "".join(t[0] for t in tokens.split())


def known_entries():
    """The classes of MANIFEST as `libpd_lets` takes them: {class: dict(setup, src (absolute), in_libpd, vectors)}."""
    return {n: dict(setup=m["setup"], src=os.path.join(EXT, m["src"]), in_libpd=m["in_libpd"], vectors=m["vectors"])
            for n, m in MANIFEST.items()}


def libpd_lets(classes, entries, incs, work, shared=()):
    """Create each class (name + creation args as a patch line) in the image's libpd; returns {class: result fields}.
    `entries` holds each class's setup and source (`known_entries`); a class libpd lacks is compiled from its source with
    the include directories `incs` and linked in."""
    L = LIBPD
    if not os.path.exists(L + "/lib/libpd.a"):
        sys.exit("ext_descgen: --check needs the CI image's libpd (%s); run it with ci/container.sh run" % L)
    with open(os.path.join(ROOT, "tests", "tools", "forms", "pd_classes.c")) as f:
        text = f.read()
    extra = [c for c in classes if not entries[c[0]]["in_libpd"]]
    decls = "".join("void %s(void);\n" % entries[c[0]]["setup"] for c in extra)
    calls = "".join("  %s();\n" % entries[c[0]]["setup"] for c in extra)
    text = text.replace('#include "g_canvas.h"\n', '#include "g_canvas.h"\n' + decls, 1)
    text = text.replace("  libpd_init();\n", "  libpd_init();\n" + calls, 1)
    main_c = os.path.join(work, "pd_classes_ext.c")
    with open(main_c, "w") as f:
        f.write(text)
    with open(os.path.join(work, "p144_empty.pd"), "w") as f:
        f.write("#N canvas 0 0 450 300 10;\n")
    with open(os.path.join(work, "pargs.pd"), "w") as f:
        f.write("#N canvas 0 0 450 300 10;\n")
        for name, args in classes:
            f.write("#X obj 10 10 %s %s;\n" % (name, args))
    objs = []
    built = set()
    # the library's shared sources, linked with the classes as Pd's build of the library links them
    for src in shared:
        o = os.path.join(work, "oracle_shared_%s.o" % re.sub(r"[^A-Za-z0-9]", "_", os.path.basename(src)))
        r = sh(["gcc", "-O1", "-w", "-I%s/include/libpd" % L] + ["-I" + i for i in incs] + ["-c", src, "-o", o])
        if r.returncode:
            sys.exit("ext_descgen: oracle build of %s failed\n%s" % (src, r.stdout))
        objs.append(o)
    for name, _ in extra:
        # a source that makes several classes (a second name of a class, made by its own setup in the same file) is
        # compiled and linked once
        if entries[name]["src"] in built:
            continue
        built.add(entries[name]["src"])
        o = os.path.join(work, "oracle_%s.o" % re.sub(r"[^A-Za-z0-9]", "_", name))
        r = sh(["gcc", "-O1", "-w", "-I%s/include/libpd" % L] + ["-I" + i for i in incs] + ["-c", entries[name]["src"], "-o", o])
        if r.returncode:
            sys.exit("ext_descgen: oracle build of %s failed\n%s" % (name, r.stdout))
        objs.append(o)
    exe = os.path.join(work, "pd_classes_ext")
    r = sh(["gcc", "-O1", "-w", "-I%s/include/libpd" % L, "-o", exe, main_c] + objs + [L + "/lib/libpd.a", "-lm", "-lpthread", "-ldl"])
    if r.returncode:
        sys.exit("ext_descgen: oracle build failed\n" + r.stdout)
    res = {}
    for i, (name, _) in enumerate(classes):
        out = sh([exe, "--open", work, "pargs.pd", str(i)]).stdout
        for ln in out.splitlines():
            if ln.startswith("result\t"):
                res[name] = dict(f.split("=", 1) if "=" in f else ("status", f) for f in ln.split("\t")[1:])
    return res


def check(desc_dir, manifest=None):
    """The lets of each class of MANIFEST (or of the library manifest at `manifest`, whose classes the image's libpd
    lacks) that has a descriptor in `desc_dir`, created in libpd, against the descriptor's."""
    work = os.path.join(scratch(), "check")
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    if manifest:
        head, rows = read_manifest(manifest)
        entries = {n: dict(m, in_libpd=False) for n, m in rows.items()}
        incs, shared = head["include"], head["shared"]
    else:
        entries, incs, shared = known_entries(), [], []
    names = sorted(n for n in entries if os.path.exists(os.path.join(desc_dir, n + ".desc")))
    if not names:
        sys.exit("ext_descgen: no descriptors in " + desc_dir)
    classes = [(n, entries[n]["vectors"][0]) for n in names]
    res = libpd_lets(classes, entries, incs, work, shared)
    bad = 0
    for n in names:
        d = parse_desc(os.path.join(desc_dir, n + ".desc"))
        r = res.get(n, {})
        if r.get("status") != "created" or r.get("object") != "1":
            print("check %s: MISMATCH libpd did not create it" % n)
            bad += 1
            continue
        for what, key, rk in (("inlet", "inlets", "sigin"), ("outlet", "outlets", "sigout")):
            want, got = kinds(d[key]), r[rk]
            if want == got:
                continue
            bad += 1
            if len(want) != len(got):
                print("check %s: MISMATCH %s count: descriptor %d, libpd %d" % (n, what, len(want), len(got)))
            for i, (a, b) in enumerate(zip(want, got)):
                if a != b:
                    print("check %s: MISMATCH %s %d: descriptor %r, libpd %r" % (n, what, i, a, b))
        if not bad:
            pass
        print("check %s: inlets %s outlets %s %s" % (n, kinds(d["inlets"]), kinds(d["outlets"]),
              "ok" if kinds(d["inlets"]) == r["sigin"] and kinds(d["outlets"]) == r["sigout"] else "differ"))
    return 1 if bad else 0


# The creation shapes `--survey` creates each class at: 0 to SURVEY_ATOMS float atoms (`1 2 3`), and each value of
# SURVEY_VALUES in each float atom 0..SURVEY_ATOMS-1, the atoms before it 1 (`1 1 -1`).
SURVEY_ATOMS = 5
SURVEY_VALUES = (1, 2, 3, 4, 0, -1, 0.5, 1.5, 2.5)


def survey_shapes():
    shapes = [" ".join(str(k) for k in range(1, n + 1)) for n in range(SURVEY_ATOMS + 1)]
    for i in range(SURVEY_ATOMS):
        for v in SURVEY_VALUES:
            s = " ".join(["1"] * i + [value_text(v)])
            if s not in shapes:
                shapes.append(s)
    return shapes


def is_float_atom(token):
    try:
        float(token)
    except ValueError:
        return False
    return True


def table_rows(variadic):
    """A `variadic table` value's rows: [(for each of the row's atoms whether a float matches it, lets as `kinds` writes
    them, whether the row has the parts a box of its lets is built from)]."""
    out = []
    for row in variadic[len("table "):].split(" ; "):
        m = re.fullmatch(r"\[(.*?)\] in (.*?) out (.*?)( heap \d+.*)?", row.strip())
        if not m:
            raise Refused("its `variadic` table row `%s` is not `[<atoms>] in <lets> out <lets>`" % row.strip())
        atoms = [] if m.group(1) == "-" else m.group(1).split()
        out.append(([t == ROW_ANY or is_float_atom(t) for t in atoms], kinds(m.group(2)) + "/" + kinds(m.group(3)),
                    m.group(4) is not None))
    return out


def survey_row(d, atoms):
    """The `table_rows` row of a box of the descriptor `d` at the float creation atoms `atoms` (ext.rs `table_row`): of as
    many atoms as an `A_GIMME` constructor is given, or as a typed one takes. None when no row has them."""
    creation = d.get("creation", "(none)")
    n = len(atoms)
    if creation != "A_GIMME":
        n = min(n, 0 if creation == "(none)" else len(creation.split()))
    return next((r for r in table_rows(d["variadic"]) if r[0] == [True] * n), None)


def survey_builds(d, atoms):
    """Whether pdlang builds a class of the descriptor `d` (`parse_desc`) at the float creation atoms `atoms` with its
    `inlets` / `outlets` lines' lets (ext.rs `check_shape`): its `variadic table` row (`survey_row`) has those lets, and
    each `letvalues` entry's atom holds a value in one of its ranges."""
    if d.get("variadic", "none").startswith("table"):
        row = survey_row(d, atoms)
        if row is None or row[1] != kinds(d["inlets"]) + "/" + kinds(d["outlets"]):
            return False
    return letvalues_build(parse_letvalues(d.get("letvalues", "")), atoms)


def letshape_rows(value):
    """A descriptor's `letshapes` value (ext.rs `LetShape`) -> [(atom, range, lets as `kinds` writes them: inlets `/`
    outlets)], a range as `parse_let_range` reads it; Refused naming a row that is none."""
    out = []
    for row in value.split(" ; ") if value else []:
        m = re.fullmatch(r"arg([0-9]+)=(\S+) in(.*?) out(.*?) heap \S+.*", row.strip())
        r = parse_let_range(m.group(2)) if m else None
        if r is None:
            raise Refused("its `letshapes` row `%s` is not `arg<i>=<range> in <lets> out <lets> heap <bytes> ...`"
                          % row.strip())
        out.append((int(m.group(1)), r, kinds(m.group(3)) + "/" + kinds(m.group(4))))
    return out


def survey_expect(d, atoms):
    """The lets a class of the descriptor `d` has at the float creation atoms `atoms` by its descriptor, as `kinds`
    writes them: a `letshapes` row's when the row's atom holds a value of its range (read as the runtime's
    single-precision float), a `variadic table` row's when it has parts (`survey_row`), else the lines' when pdlang
    builds them there (`survey_builds`); None when it refuses."""
    row = survey_row(d, atoms) if d.get("variadic", "none").startswith("table") else None
    if row is not None and row[2]:
        return row[1]
    for i, r, lets in letshape_rows(d.get("letshapes", "")):
        if i < len(atoms) and in_let_range(r, f32(float(atoms[i]))):
            return lets
    return kinds(d["inlets"]) + "/" + kinds(d["outlets"]) if survey_builds(d, atoms) else None


def survey_class(d, lets_at, shapes):
    """The shapes of `shapes` at which a class of the descriptor `d` has lets that are not those its descriptor gives
    there (`survey_expect`: a `letshapes` row's, or the lines' where pdlang builds them), skipping the shapes it refuses:
    `lets_at(shape)` gives the lets an instance gets (`kinds` of its inlets, `/`, of its outlets), None when the
    constructor fails, or the crash it made (`crashed ...`). -> ["[<shape>] <lets or crash>", ...]."""
    bad = []
    for s in shapes:
        want = survey_expect(d, s.split())
        if want is None:
            continue
        got = lets_at(s)
        if got is not None and got != want:
            bad.append("[%s] %s" % (s or "-", got))
    return bad


def survey_lets(exe, name, args):
    """The lets `survey_class` compares: an instance's, None when the constructor fails, or its crash."""
    try:
        r = lets_of(exe, name, args)
    except Refused as e:
        return str(e)
    return None if r is None else kinds(" ".join(r[0])) + "/" + kinds(" ".join(r[1]))


def survey(manifest, desc_dir):
    """`--survey`: each class of the library manifest with a descriptor in `desc_dir`, created under the runtime (the
    generator's driver: the constructor and `describe`, no `dsp`) at each shape of `survey_shapes`, its lets against
    those its descriptor gives there (`survey_expect`: a `letshapes` row's, or the lines' where pdlang builds them).
    Prints one line per class with a shape whose lets are neither those nor refused by pdlang, or that crashes, then a
    summary line. -> 1 when a class does not build or its descriptor's `letvalues`, `letshapes` or `variadic` line
    cannot be read, else 0."""
    head, rows = read_manifest(manifest)
    work = os.path.join(scratch(), "survey")
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    extrt_obj = build_extrt(work)
    shared_objs = build_shared(head["shared"], head["include"], work)
    shapes = survey_shapes()
    hits, crashing, total, rc = [], 0, 0, 0
    for name, m in rows.items():
        p = os.path.join(desc_dir, name + ".desc")
        if not os.path.exists(p):
            continue
        total += 1
        d = parse_desc(p)
        try:
            exe = build_class(name, m["setup"], m["src"], head["include"], work, extrt_obj, shared_objs,
                              name in head["getbytes-header"], name in head["tables"])
            bad =survey_class(d, lambda s: survey_lets(exe, name, s), shapes)
        except Refused as e:
            print("%-18s refused: %s" % (name, e), flush=True)
            rc = 1
            continue
        if bad:
            hits.append(name)
            crashing += any("crashed" in b for b in bad)
            print("%-18s lines %s/%s variadic %s%s%s: %s" % (
                name, kinds(d["inlets"]), kinds(d["outlets"]), d.get("variadic", "none").split(" ")[0],
                " letvalues" if d.get("letvalues") else "", " letshapes" if d.get("letshapes") else "",
                "; ".join(bad)), flush=True)
    print("survey: %d described classes, %d shapes each, %d with lets pdlang neither refuses nor builds (%d crashing)%s"
          % (total, len(shapes), len(hits), crashing, (": " + " ".join(hits)) if hits else ""))
    return rc


def args_joined(argv):
    """`argv` with each `--args VALUE` pair joined into `--args=VALUE`: argparse reads a separate value that starts
    with a dash (a flag argument of the external, `-hop 64`) as an option, or as an abbreviation of one (`-h`)."""
    out, i = [], 0
    while i < len(argv):
        if argv[i] == "--args" and i + 1 < len(argv):
            out.append("--args=" + argv[i + 1])
            i += 2
        else:
            out.append(argv[i])
            i += 1
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--all", action="store_true", help="regenerate the committed descriptors")
    ap.add_argument("--out", default=POOL_DIR, help="directory --all writes to (default externals/descriptors)")
    ap.add_argument("--check", action="store_true", help="compare descriptors with the lets real libpd creates")
    ap.add_argument("--desc-dir", default=POOL_DIR, help="descriptors --check reads")
    ap.add_argument("--class", dest="cls", help="class name to describe (bring-your-own external)")
    ap.add_argument("--setup", help="the external's setup function, e.g. foo_tilde_setup")
    ap.add_argument("--src", help="the external's C source")
    ap.add_argument("--inc", action="append", default=[], help="extra include directory (repeatable)")
    ap.add_argument("--shared", action="append", default=[], help="a shared source of helpers the external calls (repeatable)")
    ap.add_argument("--args", action="append", default=None, help='one creation-argument vector, e.g. "1 2" (repeatable)')
    ap.add_argument("--heap-msg", type=int, default=0, help="audited message-time heap cap in bytes")
    ap.add_argument("--multiout", action="store_true", help="probe the shapes Pd makes multichannel (the `multiout` line)")
    ap.add_argument("--letvalues", action="store_true",
                    help="probe the creation values that keep the `inlets` / `outlets` lines' lets (the `letvalues` line)")
    ap.add_argument("--letshapes", action="store_true",
                    help="with --letvalues: measure the lets at the values the `letvalues` entry leaves out (the "
                    "`letshapes` line)")
    ap.add_argument("--tablelets", action="store_true",
                    help="measure the heap, scalars, proxies and sends of each vector of other lets than the first's (a "
                    "`variadic table` row of format 24); an `*` in --args is a float or a symbol")
    ap.add_argument("--listsends", action="store_true",
                    help="measure what a float or a list of any length sends (the `listsends` line), and the heap they "
                    "take (`msgheap` entries of `float` and `list`)")
    ap.add_argument("--symatoms", action="store_true",
                    help="measure the `symbol` and `anything` slots with a name at atom 0 (the `symatoms` line)")
    ap.add_argument("--outshapes", action="store_true",
                    help="record each outlet's messages by selector and atom types (the `outshapes` line)")
    ap.add_argument("--outprobe", action="append", default=[], metavar="'SELECTOR VECTOR;VECTOR...'",
                    help="with --outshapes or --echoparts: messages into the first inlet the measurement also sends, as a "
                    "manifest's `outprobes` line writes them (repeatable)")
    ap.add_argument("--echoparts", action="store_true",
                    help="measure the outlets that send parts of the message a call got (the `echoparts` line)")
    ap.add_argument("--stored", action="store_true",
                    help="measure the outlets that send a message an earlier call kept (the `stored` line)")
    ap.add_argument("--manifest", help="an externals library's manifest (read_manifest): describe its classes into --out, "
                    "or with --check cross-check them")
    ap.add_argument("--survey", action="store_true", help="with --manifest and --desc-dir: the creation shapes at which a "
                    "described class's lets are neither those pdlang builds nor refused by it (`survey`)")
    ap.add_argument("--shapes", metavar="CLASS", choices=[n for n, m in MANIFEST.items() if m.get("shapes")],
                    help="print the lets and the heap of a core class at each creation shape of its table (`shape_table`)")
    a = ap.parse_args(args_joined(sys.argv[1:]))
    if a.survey:
        if not a.manifest:
            ap.error("--survey needs --manifest (and --desc-dir, its descriptors)")
        return survey(a.manifest, a.desc_dir)
    if a.check:
        return check(a.desc_dir, a.manifest)
    if a.manifest and a.out == POOL_DIR:
        ap.error("--manifest needs --out (the committed descriptors of the core are --all's)")
    work = os.path.join(scratch(), "gen")
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    extrt_obj = build_extrt(work)
    if a.shapes:
        try:
            sys.stdout.write(shape_table(a.shapes, work, extrt_obj))
        except Refused as e:
            print("externals: %s: refused: %s" % (a.shapes, e), file=sys.stderr)
            return 1
        return 0
    if a.manifest:
        return describe_manifest(a.manifest, a.out, work, extrt_obj)
    if a.all:
        os.makedirs(a.out, exist_ok=True)
        rc = 0
        for name in MANIFEST:
            try:
                text = describe_known(name, work, extrt_obj)
            except Refused as e:
                print("externals: %s: refused: %s" % (name, e), file=sys.stderr)
                rc = 1
                continue
            with open(os.path.join(a.out, name + ".desc"), "w") as f:
                f.write(text)
            print("wrote %s" % os.path.join(a.out, name + ".desc"))
        return rc
    if a.cls and a.setup and a.src:
        src = os.path.abspath(a.src)
        meta = dict(library="byo %s  sha256 %s  licence unknown" % (os.path.basename(src), sha256(src)), multiout=a.multiout,
                    letvalues=a.letvalues, letshapes=a.letshapes, listsends=a.listsends, symatoms=a.symatoms,
                    outshapes=a.outshapes, echoparts=a.echoparts, stored=a.stored, tablelets=a.tablelets)
        if a.outprobe:
            head = {"outprobes": {}}
            for v in a.outprobe:
                read_msgheap(head, "outprobes", a.cls + " " + v.strip(), "--outprobe")
            meta["outprobes"] = head["outprobes"][a.cls]
        incs = [os.path.abspath(i) for i in a.inc]
        shared_objs = build_shared([os.path.abspath(s) for s in a.shared], incs, work)
        try:
            sys.stdout.write(describe_class(a.cls, a.setup, src, incs, a.args or [""], a.heap_msg, meta, work, extrt_obj,
                                            shared_objs))
        except Refused as e:
            print("externals: %s: refused: %s" % (a.cls, e), file=sys.stderr)
            return 1
        return 0
    ap.error("one of --all, --check, --manifest or --class/--setup/--src")


if __name__ == "__main__":
    sys.exit(main())
