#!/usr/bin/env python3
"""The abstractions a suite patch loads, for rules.mk's prerequisites and validate.py's missing-file check.

A row's output and its goldens depend on its patch file and on every abstraction file the patch instantiates,
directly or through another abstraction. Pd and pdlang look an `#X obj` box's class `NAME` up as `NAME.pd` (a class
with a folder part, `abs/load_another`, as that path) in the folder of the file holding the box, then in the folders
the root patch's root canvas names by `#X declare -path DIR` (relative to the root patch's folder, the last one first),
then in the root patch's folder (pdlang's loader, `crates/pdlang-front/src/pdtree.rs` `Expander::find`; Pd's
`canvas_open`). deps() follows that lookup recursively and keeps every file it finds on the way, the first match in
each folder of the search, so a name found in two of them (patches/ctlabs/: `a/which48`, `b/which48`) depends on both:
a dependency list that names one file more than a mode loads only rebuilds more. A class that names a built-in (Pd
vanilla's `mtof`) is still a dependency when a `NAME.pd` is found (hvcc mode loads the abstraction first). A class
written with a `$N` is followed with the creation arguments of the instance holding it (heavylib's `hv.filter~
lowpass` loads `hv.filters/$1`, which is `hv.filters/lowpass`), each file once per distinct argument list; one that
names `$0` or an argument the instance lacks (a root patch's `$1`) is not followed. A `clone` box depends on the
abstraction it names (clone_target(): after its flags, before or after the count), looked up as its class would be.
The suite's links `<family>/<name>.pd ->
../shared/<name>.pd` are listed by their path in the family folder; make reads a link's target's time.

missing(patch, known, ext_path) lists the classes of the patch and its abstractions that resolve to no file and are not
in `known`, the class names pdlang builds without a file: Pd vanilla's (crates/pdlang-front/src/vanilla_classes.rs), the
built-in external descriptors (externals/descriptors/<class>.desc), the descriptors of the patch's EXT_PATH argument's
folder (tools/cases.py ARGS), hvcc's library abstractions (hvcc's `hvcc/interpreters/pd2hv/libs/pd/<name>.pd`,
`$PDLANG_HVCC_SRC`) and the heavy-only classes hvcc's front end creates (HVCC_CLASSES). A row whose checks expect a
refusal (`refused`) is not judged: its patch names an unknown class on purpose.

Command line:
  absdeps.py --mk FILE...           the make text rules.mk includes: `absdeps.<patch> := $(TESTS)/patches/...`
                                    (`src/<patch>/...` for a SOURCE argument's patch) for
                                    each row's patch (cases/*.mk FILE...) that loads an abstraction, then
                                    `ABS_PATCHES := <patch>...`
  absdeps.py --list PATCH.pd...     each patch's dependencies, one `<patch>: <file>...` line each
  absdeps.py --self-test            the lookup on a planted tree in a temporary folder
"""
import glob
import os
import re
import sys
import tempfile

TESTS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = os.path.dirname(TESTS)

# A record ends at a `;` that no backslash escapes; its atoms are the words between spaces.
RECORD_END = re.compile(r"(?<!\\);")

# An `#X obj` record's box text ends at a `,` that no backslash escapes (`#X obj 0 0 loadbang, f 12;`: the box width).
WIDTH = re.compile(r"(?<!\\),")

# Classes hvcc's front end creates without a file of its libs/ folders and that Pd vanilla lacks: cyclone's comparison
# operators (hvcc's PdBinopObject, bare and with the `cyclone/` prefix) and `pd`.
CYCLONE_BINOPS = ("<~", "<=~", ">~", ">=~", "==~", "!=~", "lessthan~", "lessthaneq~", "greaterthan~",
                  "greaterthaneq~", "equals~", "notequals~")
HVCC_CLASSES = {"pd", *CYCLONE_BINOPS, *(f"cyclone/{c}" for c in CYCLONE_BINOPS)}


def records(text):
    """The records of a .pd text, each a list of atoms (`#X`, `obj`, `10`, `10`, `osc~`, ...); an `#X obj` record's
    without its width suffix."""
    out = []
    for r in RECORD_END.split(text):
        if r.split()[:2] == ["#X", "obj"]:
            r = WIDTH.split(r)[0]
        if r.strip():
            out.append(r.split())
    return out


def is_number(s):
    try:
        float(s)
    except ValueError:
        return False
    return True


def scan(path):
    """-> (boxes, declared): the class and creation arguments of every `#X obj` box of the file, in every canvas,
    as (class, (arg, ...)) with the atoms as written (`\\$1`), and the folders its root canvas names by
    `#X declare -path DIR` (the record and the `[declare -path DIR]` box), in file order."""
    try:
        text = open(path, errors="replace").read()
    except OSError:
        return [], []
    boxes, declared, depth = [], [], 0
    for r in records(text):
        if r[:2] == ["#N", "canvas"]:
            depth += 1
        elif r[:2] == ["#X", "restore"]:
            depth -= 1
        elif r[:2] == ["#X", "obj"] and len(r) > 4:
            boxes.append((r[4], tuple(r[5:])))
            if depth == 1 and r[4] == "declare":
                declared.extend(paths_of_declare(r[5:]))
        elif r[:2] == ["#X", "declare"] and depth == 1:
            declared.extend(paths_of_declare(r[2:]))
    return boxes, declared


# How many distinct argument lists walk() follows one file with.
MAX_INSTANCES = 16

# A `$N` of an atom as a .pd file writes it (`\$1`; a hand-written file may leave out the backslash).
DOLLAR = re.compile(r"\\?\$(\d+)")


def substitute(atom, args):
    """`atom` with each `$N` (N >= 1) replaced by the instance's N-th creation argument `args[N-1]`, or None when one
    names `$0` or an argument the instance lacks (the atom is then resolved only per instance at load)."""
    ok = True

    def one(m):
        nonlocal ok
        n = int(m.group(1))
        if n < 1 or n > len(args):
            ok = False
            return m.group(0)
        return args[n - 1]

    out = DOLLAR.sub(one, atom)
    return out if ok else None


def paths_of_declare(args):
    """The DIR of each `-path DIR` pair of a declare's arguments."""
    return [args[i + 1] for i in range(len(args) - 1) if args[i] == "-path"]


def search_dirs(local, root_dir, declared):
    """The folders a box of a file in `local` is looked up in: its own, the root patch's declared folders (last
    first), the root patch's own."""
    out = []
    for d in [local, *[os.path.join(root_dir, p) for p in reversed(declared)], root_dir]:
        d = os.path.normpath(d)
        if d not in out:
            out.append(d)
    return out


def clone_target(args):
    """-> (name, instance arguments) of a `clone` box's arguments `args`, or None: the abstraction it instantiates
    after its flags (`-s N`, `-x`, the multichannel `-d` / `-di` / `-do`), the name before or after the count (a
    symbol second is the name, as Pd's `clone_new` reads it), and the arguments of its first instance (its number,
    none with `-x`, then the arguments after the name and count; crates/pdlang-front/src/pdtree/clone.rs)."""
    at, start, number = 0, "0", True
    while at < len(args) and args[at].startswith("-") and not is_number(args[at]):
        if args[at] == "-s" and at + 1 < len(args):
            start = args[at + 1]
            at += 2
            continue
        if args[at] == "-x":
            number = False
        at += 1
    rest = args[at:]
    if len(rest) < 2:
        return None
    if not is_number(rest[1]):
        name = rest[1]
    elif not is_number(rest[0]):
        name = rest[0]
    else:
        return None
    return name, ((start,) if number else ()) + tuple(rest[2:])


def walk(patch):
    """-> (deps, unresolved): every abstraction file the patch loads (sorted, normalised paths) and each class of the
    patch or of one of them that resolves to no file, as (file holding the box, class)."""
    patch = os.path.normpath(patch)
    root_dir = os.path.dirname(patch)
    _, declared = scan(patch)
    # each file is walked once per distinct argument list it is instantiated with, the root patch with none
    found, unresolved, todo, seen = set(), [], [(patch, ())], {(patch, ())}
    while todo:
        f, inst = todo.pop()
        boxes, _ = scan(f)
        dirs = search_dirs(os.path.dirname(f), root_dir, declared)
        for c, a in dict.fromkeys(boxes):
            c = substitute(c, inst)
            if c is None or c.startswith("/") or is_number(c):
                continue
            sub = tuple(s if s is not None else x for s, x in ((substitute(x, inst), x) for x in a))
            if c == "clone":
                target = clone_target(sub)
                if target is None:
                    continue
                c, sub = target
            hits = [p for p in (os.path.join(d, c + ".pd") for d in dirs) if os.path.isfile(p)]
            if not hits and (f, c) not in unresolved:
                unresolved.append((f, c))
            for p in hits:
                p = os.path.normpath(p)
                found.add(p)
                # a file instantiated with ever new arguments (an abstraction that loads itself) is walked with at
                # most MAX_INSTANCES of them
                if sum(q == p for q, _ in seen) >= MAX_INSTANCES:
                    continue
                if (p, sub) not in seen:
                    seen.add((p, sub))
                    todo.append((p, sub))
    found.discard(patch)
    return sorted(found), unresolved


def deps(patch):
    return walk(patch)[0]


def vanilla_classes():
    """The class names of crates/pdlang-front/src/vanilla_classes.rs's VANILLA_CLASSES."""
    src = open(os.path.join(ROOT, "crates", "pdlang-front", "src", "vanilla_classes.rs")).read()
    body = src[src.index("VANILLA_CLASSES"):]
    body = body[: body.index("];")]
    return set(re.findall(r'"((?:[^"\\]|\\.)*)"', body))


def descriptor_classes(folder):
    return {os.path.basename(p)[: -len(".desc")] for p in glob.glob(os.path.join(folder, "*.desc"))}


def hvcc_lib_classes():
    """hvcc's library abstractions (`libs/<lib>/<name>.pd` of the checkout at $PDLANG_HVCC_SRC: `pd`, `cyclone`,
    `else`, `heavy`), each by its bare name and as `<lib>/<name>` (hvcc looks a bare name up in each folder), or none
    without the checkout."""
    src = os.environ.get("PDLANG_HVCC_SRC", "")
    pattern = os.path.join(src, "hvcc", "interpreters", "pd2hv", "libs", "*", "*.pd")
    out = set()
    for p in glob.glob(pattern) if src else []:
        name = os.path.basename(p)[:-3]
        out |= {name, f"{os.path.basename(os.path.dirname(p))}/{name}"}
    return out


def known_classes():
    """The class names pdlang builds without a file of the suite (missing()), less a patch's own EXT_PATH folder."""
    return vanilla_classes() | descriptor_classes(os.path.join(ROOT, "externals", "descriptors")) \
        | hvcc_lib_classes() | HVCC_CLASSES


def descriptor_library(folder, name):
    """The library word of the descriptor `<folder>/<name>.desc` (its `library` line's first value), or None."""
    try:
        for line in open(os.path.join(folder, name + ".desc")):
            t = line.split()
            if len(t) >= 2 and t[0] == "library":
                return t[1]
    except OSError:
        pass
    return None


def missing(patch, known, ext_path=None):
    """The (file, class) pairs of walk()'s unresolved classes that are not in `known` nor in the descriptors of the
    folder `ext_path` (the patch's EXT_PATH argument, relative to the repository root). A box `<lib>/<class>` is the
    class of a descriptor `<class>` there whose library is `<lib>`, as pdlang reads it in libpd / pdlang mode
    (docs/DESIGN-externals.md, the library prefix). ELSE's `args`, `default`, `var`, `canvas.edit`, `receiver` and
    `sender`, which pdlang's loader lowers itself with no descriptor (crates/pdlang-front/src/pdtree/elseargs.rs,
    elsedefault.rs, elsevar.rs, elsenames.rs), `dollsym`, which its loader rewrites with its canvas environment and
    its control layer lowers (elsedollsym.rs, crates/pdlang-control/src/control/dollsym.rs), `format`, which its
    control layer lowers (elseformat.rs, crates/pdlang-control/src/control/elseformat.rs), `canvas.setname`, whose
    name its control layer reads as a canvas's (crates/pdlang-control/src/control/desugar/canvasmeth.rs), and `sr~`, `nyquist~`, `message`
    and `click`, which its desugaring lowers or drops with no descriptor
    (crates/pdlang-control/src/control/desugar/extload/elseinit.rs), are
    known as `else/<class>`, and by the bare name when the folder holds a descriptor of the library `else`."""
    folder = os.path.join(ROOT, ext_path) if ext_path else None
    extra = descriptor_classes(folder) if folder else set()

    def described(c):
        lib, _, cls = c.partition("/")
        return c in extra or (folder and lib and cls in extra and descriptor_library(folder, cls) == lib)

    def else_loaded():
        return any(descriptor_library(folder, d) == "else" for d in sorted(extra))

    def lowered(c):
        names = ("args", "default", "var", "canvas.edit", "canvas.setname", "receiver", "sender", "dollsym",
                 "format", "sr~", "nyquist~", "message", "click")
        return c in ["else/" + n for n in names] or (c in names and folder is not None and else_loaded())

    return [(f, c) for f, c in walk(patch)[1] if c not in known and not described(c) and not lowered(c)]


def row_patches(paths):
    """The patch file of each row of the row files `paths` (cases/*.mk), found in patches/*/ or named by a SOURCE
    argument (one whose file is missing is left out): {patch: path}."""
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import cases

    files = {}
    for p in sorted(glob.glob(os.path.join(cases.patches_dir(paths), "*", "*.pd"))):
        files.setdefault(os.path.basename(p)[:-3], p)
    names = {r.rsplit("-", 1)[0] for r, _, _ in cases.read(paths)[0]}
    files.update((n, p) for n, (p, _) in cases.sources(paths).items() if p)
    return {n: files[n] for n in sorted(names) if n in files}


# The checks of a row that expects pdlang to refuse its patch, or to drop a box of it, which may name an unknown class.
REFUSAL_CHECKS = ("refused", "warned")


def problems(paths):
    """validate.py's missing-abstraction check: one line per class a row's patch (cases/*.mk `paths`) or one of its
    abstractions instantiates that resolves to no file and is not a class pdlang knows (known_classes()), naming the
    file holding the box and the abstraction file the lookup expected beside it. The patches of a row with a
    REFUSAL_CHECKS check are not judged."""
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import cases

    refusing = {r.rsplit("-", 1)[0] for r, _, checks in cases.read(paths)[0]
                if any(c in REFUSAL_CHECKS for c, _, _ in checks)}
    known = known_classes()
    ext = {k: v for k, (v, _) in cases.arguments(paths)[0]["EXT_PATH"].items()}
    out = []
    for name, path in row_patches(paths).items():
        if name in refusing:
            continue
        for f, c in missing(path, known, ext.get(name)):
            want = os.path.relpath(os.path.join(os.path.dirname(f), c + ".pd"), TESTS)
            via = "" if f == path else f" (through its abstraction {os.path.relpath(f, TESTS)})"
            out.append(f"{os.path.relpath(path, TESTS)}{via} instantiates `{c}`, which is no class pdlang knows "
                       f"and no abstraction file: {want} is missing")
    return out


def make_text(paths):
    """The text of absdeps.mk. A SOURCE patch's abstractions are named as the build folder links them,
    `src/<patch>/<file>` (cases.link_sources), so the text holds no path outside the repository; one outside the
    patch's folder has no link and is left out."""
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import cases

    outside = cases.sources(paths)
    lines, with_deps = [], []
    for name, path in row_patches(paths).items():
        if name in outside:
            rel = [os.path.relpath(p, os.path.dirname(path)) for p in deps(path)]
            d = [f"src/{name}/{p}" for p in rel if not p.startswith("..")]
        else:
            d = ["$(TESTS)/" + os.path.relpath(p, TESTS) for p in deps(path)]
        if d:
            with_deps.append(name)
            lines.append(f"absdeps.{name} := {' '.join(d)}")
    lines.append(f"ABS_PATCHES := {' '.join(with_deps)}")
    return "\n".join(lines) + "\n"


def self_test():
    """The lookup on a planted tree: a nested abstraction, a sub-folder class, a declared folder, a link to a shared
    file, a missing class, a `$` class and a patch with no abstraction."""
    fails = []
    with tempfile.TemporaryDirectory() as t:
        def put(rel, body):
            p = os.path.join(t, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            open(p, "w").write("#N canvas 0 0 100 100 10;\n" + body)
            return p

        top = put("fam/top.pd", "#X declare -path lib;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 outer 1;\n"
                  "#X obj 0 0 sub/inner;\n#X obj 0 0 \\$1;\n#X obj 0 0 nosuch;\n#X msg 0 0 outer;\n"
                  "#N canvas 0 0 10 10 deep 0;\n#X obj 0 0 deep1;\n#X restore 0 0 pd deep;\n")
        outer = put("fam/outer.pd", "#X obj 0 0 leaf;\n")
        leaf = put("fam/lib/leaf.pd", "#X obj 0 0 +~;\n")
        inner = put("fam/sub/inner.pd", "#X obj 0 0 dac~;\n")
        put("shared/deep1.pd", "#X obj 0 0 print x;\n")
        os.symlink("../shared/deep1.pd", os.path.join(t, "fam", "deep1.pd"))
        deep1 = os.path.join(t, "fam", "deep1.pd")
        plain = put("fam/plain.pd", "#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n")
        got, unresolved = walk(top)
        want = sorted([outer, leaf, inner, deep1])
        if got != want:
            fails.append(f"deps of top.pd: {got}, not {want}")
        # a `$N` class resolved with the instance's arguments, through a sub-folder, and an argument passed on
        dyn = put("fam/dyn.pd", "#X obj 0 0 pick a;\n#X obj 0 0 self 1;\n")
        pick = put("fam/pick.pd", "#X obj 0 0 dyn/\\$1 \\$1b;\n")
        dyna = put("fam/dyn/a.pd", "#X obj 0 0 \\$1;\n")
        ab = put("fam/ab.pd", "#X obj 0 0 +~;\n")
        put("fam/dyn/b.pd", "#X obj 0 0 +~;\n")
        # an abstraction that loads itself with a new argument each time: the walk ends
        selfp = put("fam/self.pd", "#X obj 0 0 self \\$1x;\n")
        got = deps(dyn)
        want = sorted([pick, dyna, ab, selfp])
        if got != want:
            fails.append(f"deps of dyn.pd: {got}, not {want}")
        if substitute("\\$2", ("x",)) is not None or substitute("\\$0-a", ("x",)) is not None:
            fails.append("a `$N` past the instance's arguments, or `$0`, is substituted")
        names = sorted(c for _, c in unresolved)
        if names != sorted(["+~", "dac~", "nosuch", "osc~", "print"]):
            fails.append(f"unresolved classes of top.pd: {names}")
        miss = missing(top, {"osc~", "dac~", "print", "+~"})
        if miss != [(top, "nosuch")]:
            fails.append(f"missing classes of top.pd: {miss}, not [({top!r}, 'nosuch')]")
        if deps(plain):
            fails.append(f"plain.pd loads no abstraction, deps {deps(plain)}")
        # a `clone` box's abstraction, the name after or before the count, after `-s N` / `-x`, its instance's `$1`
        # its number and its own `$2` the argument after the count
        cl = put("fam/cl.pd", "#X obj 0 0 clone c1 2;\n#X obj 0 0 clone 3 c2;\n#X obj 0 0 clone -s 1 c3 2;\n"
                 "#X obj 0 0 clone -x 2 c4;\n#X obj 0 0 clone -s 4 cd 2 k;\n#X obj 0 0 clone;\n")
        cls = [put(f"fam/c{i}.pd", "#X obj 0 0 +~;\n") for i in range(1, 5)]
        cd = put("fam/cd.pd", "#X obj 0 0 cd\\$1\\$2;\n")
        cd4k = put("fam/cd4k.pd", "#X obj 0 0 +~;\n")
        got = deps(cl)
        want = sorted([*cls, cd, cd4k])
        if got != want:
            fails.append(f"deps of cl.pd: {got}, not {want}")
        if clone_target(("-x", "2", "c4", "a")) != ("c4", ("a",)) or clone_target(("1", "2")) is not None:
            fails.append("clone_target: `-x 2 c4 a` is not (c4, (a,)), or `1 2` names an abstraction")
        os.remove(leaf)
        if leaf in deps(top) or ("leaf" not in [c for _, c in walk(top)[1]]):
            fails.append("a removed leaf.pd is still a dependency, or not unresolved")
    for f in fails:
        print("absdeps self-test:", f)
    print(f"absdeps self-test: {'FAIL' if fails else 'PASS'} ({len(fails)} failures)")
    return 1 if fails else 0


if __name__ == "__main__":
    if sys.argv[1:2] == ["--self-test"]:
        sys.exit(self_test())
    if sys.argv[1:2] == ["--mk"]:
        sys.stdout.write(make_text(sys.argv[2:]))
    elif sys.argv[1:2] == ["--list"]:
        for p in sys.argv[2:]:
            print(f"{p}: {' '.join(deps(p))}")
    else:
        sys.exit("usage: absdeps.py --mk FILE... | --list PATCH.pd... | --self-test")
