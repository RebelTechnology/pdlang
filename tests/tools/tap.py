#!/usr/bin/env python3
"""tap.py: give a .pd patch an audio tap of its top-level `expr~` / `fexpr~` boxes.

The sigexpr rows of the suite (cases/sigexpr.mk: hvcc's tests/pd/signal_expr patches, the p137 and p141 probes) have
no dac~: their only output is snapshot~ -> print, so their audio would be silent on both sides and an audio check would
prove nothing (C6). This appends one `dac~` to the top-level canvas and connects every outlet of every top-level expr~ /
fexpr~ box to both of its inlets, so each row's expr~ output is compared vs its golden (libpd's, or hvcc's C for a
-hvcc row) on every sample, not only where a
snapshot~ samples it. A sink adds nothing to what the patch computes or prints. Subpatches and abstractions are left
alone. rules.mk applies it at build time to a copy (tap/<patch>.pd), never to a file in patches/.

  python3 tap.py IN.pd OUT.pd     (IN and OUT may be the same file)
Exit 0 with `tap: <OUT> <n> box(es) <m> outlet(s)` on stdout; exit 3 (OUT not written) when the top level holds none.
"""
import re
import sys

# Records that are a box of their canvas (they take an object index there); `#X restore` closes a subpatch, which is
# then a box of the parent canvas.
BOX = ("obj", "msg", "floatatom", "symbolatom", "listbox", "text")


def records(text):
    """Split a .pd file into its records: a record ends at a `;` not escaped by `\\`."""
    out, cur, esc = [], [], False
    for ch in text:
        cur.append(ch)
        if esc:
            esc = False
        elif ch == "\\":
            esc = True
        elif ch == ";":
            out.append("".join(cur).strip())
            cur = []
    tail = "".join(cur).strip()
    if tail:
        out.append(tail)
    return out


def tap(text):
    recs = records(text)
    depth, index, taps = 0, 0, []
    for r in recs:
        w = r.split()
        if len(w) < 2:
            continue
        if w[0] == "#N" and w[1] == "canvas":
            depth += 1
            continue
        if w[0] != "#X":
            continue
        if w[1] == "restore":
            depth -= 1
            if depth == 1:
                index += 1
            continue
        if depth == 1 and w[1] in BOX:
            if w[1] == "obj" and len(w) > 4 and w[4].rstrip(";") in ("expr~", "fexpr~"):
                body = r.split(None, 5)[5] if len(w) > 5 else ""
                taps.append((index, len(re.findall(r"\\;", body)) + 1))
            index += 1
    if not taps:
        return None, 0, 0
    lines = recs + ["#X obj 0 0 dac~;"]
    for i, outs in taps:
        for o in range(outs):
            lines.append(f"#X connect {i} {o} {index} 0;")
            lines.append(f"#X connect {i} {o} {index} 1;")
    return "\n".join(lines) + "\n", len(taps), sum(o for _, o in taps)


def main(argv):
    if len(argv) != 3:
        sys.exit(__doc__)
    with open(argv[1]) as f:
        new, nbox, nout = tap(f.read())
    if new is None:
        print(f"tap: {argv[1]}: no top-level expr~ / fexpr~ box", file=sys.stderr)
        return 3
    with open(argv[2], "w") as f:
        f.write(new)
    print(f"tap: {argv[2]} {nbox} box(es) {nout} outlet(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
