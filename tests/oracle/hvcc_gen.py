"""hvcc_gen.py <patch.pd> <out dir>: run mainline hvcc on a patch and write its C / C++ into <out dir>/c.

Run with the hvcc venv's Python (the CI image's $PDLANG_HVCC_PY, which imports hvcc from the checkout at
$PDLANG_HVCC_SRC), as tests/tools/harness.py's hvcc_generate_c does; standard library otherwise. Exits 1 when hvcc
reports an error notification for any of its generators, printing them. hvcc gives every object a fresh random id
on each run, so two runs' C differ in names; tests/oracle/hvcc_render.sh renders each and rules.mk keeps a golden
only when the two renders are identical.

Seeds: hvcc also draws a fresh seed per build for each `random` and `noise~` (its `cRandom_init(&cRandom_<id>,
<seed>)` in Heavy_heavy.cpp's constructor), so a golden that reads one would never render twice the same. pdlang's
hvcc mode without seed options seeds the k-th `random` / `noise~` (file order) with the state Pd's k-th object
starts at (docs/CLI.md `--noise-seed`, `--random-seed`), and this script writes those same seeds
into hvcc's C: the boxes of the patch file in record order (the boxes of a sub-patch, or of a user abstraction, a
`<name>.pd` beside the file, where it appears), each matched to the `cRandom_init` at its place in the constructor
(hvcc's order) and checked by the constant its `cRandom` output is multiplied by (the box's range: `random N`,
default 2, a `\\$N` in an abstraction taken from its box's arguments; a `noise~`'s `random 8.38861e+06`), so a mapping
that disagrees with hvcc's C fails the golden instead of seeding the wrong box. An abstraction found elsewhere (a
`declare -path`) is not read: a seeded box in it fails the golden by the count. Only the seed constants change.
"""
import re
import struct
import sys
from pathlib import Path

import hvcc

NOISE_RANGE = 8.38861e+06


def records(text):
    """The patch file's records (`;`-terminated, a `\\;` kept), each as its atoms."""
    out, start = [], 0
    for i, c in enumerate(text):
        if c == ";" and not (i > 0 and text[i - 1] == "\\"):
            r = text[start:i].split()
            if r:
                out.append(r)
            start = i + 1
    return out


def seed_boxes(pd, stack=(), args=()):
    """Every `random` / `noise~` box in record order as (kind, range), a user abstraction's boxes at its box's place
    with its `\\$N` taken from the box's arguments (absent: 0, as Pd)."""
    out = []
    for r in records(pd.read_text()):
        if r[:2] != ["#X", "obj"] or len(r) < 5:
            continue
        box = [re.sub(r"\\\$(\d+)", lambda m: args[int(m.group(1)) - 1] if 0 < int(m.group(1)) <= len(args) else "0", a)
               for a in r[4:]]
        if box[0] == "random":
            out.append(("random", float(box[1]) if len(box) > 1 else 2.0))
        elif box[0] == "noise~":
            out.append(("noise", NOISE_RANGE))
        else:
            ab = pd.parent / f"{box[0]}.pd"
            if ab.is_file() and ab.resolve() not in stack and ab.resolve() != pd.resolve():
                out += seed_boxes(ab, stack + (pd.resolve(),), box[1:])
    return out


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def noise_state(k):
    """Pd's k-th noise~ start state (d_osc.c): 307 * 1319^(k+1), 32-bit wrapping int."""
    v = 307
    for _ in range(k + 1):
        v = (v * 1319) & 0xFFFFFFFF
    return v - (1 << 32) if v >= 1 << 31 else v


def random_state(k):
    """Pd's k-th random start state (x_misc.c makeseed): 1489853723 stepped by * 435898247 + 938284287, unsigned,
    masked to 31 bits."""
    s = 1489853723
    for _ in range(k + 1):
        s = (s * 435898247 + 938284287) & 0xFFFFFFFF
    return s & 0x7FFFFFFF


def pin_seeds(pd, cpp_path):
    cpp = cpp_path.read_text()
    inits = list(re.finditer(r"cRandom_init\(&cRandom_(\w+), (-?\d+)\);", cpp))
    boxes = seed_boxes(pd)
    if len(inits) != len(boxes):
        raise SystemExit(f"hvcc_gen: {pd}: {len(inits)} cRandom_init in hvcc's C, {len(boxes)} random / noise~ "
                         "boxes in the file")
    rank = {"noise": 0, "random": 0}
    edits = []
    for (kind, rng), m in zip(boxes, inits):
        oid = m.group(1)
        head = r"cRandom_" + oid + r"_sendMessage\(HeavyContextInterface \*_c, int letIn, const HvMessage \*m\) \{\s*"
        k = re.search(head + r"cBinop_k_onMessage\(_c, NULL, HV_BINOP_MULTIPLY, ([-0-9.e+]+)f", cpp)
        if not k:
            # a range the right inlet can set: a stateful multiply, its range the cBinop's initial value
            v = re.search(head + r"cBinop_onMessage\(_c, &Context\(_c\)->cBinop_(\w+), HV_BINOP_MULTIPLY, 0,", cpp)
            k = v and re.search(r"cBinop_init\(&cBinop_" + v.group(1) + r", ([-0-9.e+]+)f\)", cpp)
        if not k or f32(float(k.group(1))) != f32(rng):
            raise SystemExit(f"hvcc_gen: {pd}: cRandom_{oid} multiplies by {k.group(1) if k else '?'}, the box in "
                             f"file order is a {kind} with range {rng}")
        seed = noise_state(rank[kind]) if kind == "noise" else random_state(rank[kind])
        rank[kind] += 1
        edits.append((m.start(2), m.end(2), str(seed)))
    for a, b, s in reversed(edits):
        cpp = cpp[:a] + s + cpp[b:]
    cpp_path.write_text(cpp)


pd, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
res = hvcc.compile_dataflow(pd, out, verbose=False)
errs = [(k, [str(e) for e in r.notifs.errors]) for k, r in res.root.items() if r.notifs.has_error]
if errs:
    print(f"hvcc_gen: {pd}: hvcc reports errors: {errs}", file=sys.stderr)
    sys.exit(1)
if not (out / "c" / "Heavy_heavy.h").is_file():
    print(f"hvcc_gen: {pd}: hvcc wrote no {out / 'c' / 'Heavy_heavy.h'}", file=sys.stderr)
    sys.exit(1)
pin_seeds(pd, out / "c" / "Heavy_heavy.cpp")
