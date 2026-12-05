#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): the `binbang` rewrite, Pd-equivalent, of every .pd file of a library patch folder.

  python3 crates/pdlang-control/testdata/plibpin-cycle130/binbang.py SRC_DIR OUT_DIR
writes OUT_DIR/<file>.pd for every SRC_DIR/*.pd and prints one line per rewritten binop.

Pd's control binops (`+ - * / max min pow ...`, x_arithmetic.c binop1_bang) output `f1 op f2` on a bang into the
left inlet, with f1 the last float the left inlet got (0 before any). pdlang drops that bang (probe f1). For every
binop B, in every canvas, with a BANG-ONLY source S into its left inlet (a bng, a loadbang, a metro, a del, a
trigger's b outlet, a `bang` message box), the rewrite adds one new [f] N to B's canvas, moves S -> B:0 to
S -> N:0, adds N:0 -> B:0, and for every other source X -> B:0 (they may send floats) adds X -> N:1. N then
holds exactly B's f1 (both start at 0, and only those X set either), so a bang into N sends B the float f1 B already
holds: Pd's output is unchanged by construction (checked by cmp_pd.py on every run).
"""
import re
import sys
from pathlib import Path

BINOPS = {"+", "-", "*", "/", "max", "min", "pow", "==", "!=", ">", "<", ">=", "<=", "&", "&&", "|", "||",
          "%", "mod", "div", "<<", ">>", "atan2"}
COUNTED = {"obj", "msg", "floatatom", "symbolatom", "listbox", "text", "restore", "scalar"}


def records(text):
    return [r for r in re.split(r"(?<!\\);\n", text) if r.strip()]


def toks(rec):
    return rec.split()


def objname(rec):
    t = toks(rec)
    if len(t) >= 5 and t[0] == "#X" and t[1] == "obj":
        return t[4]
    return None


def bang_only(rec, outlet):
    t = toks(rec)
    if len(t) < 2 or t[0] != "#X":
        return False
    if t[1] == "msg":
        return " ".join(t[4:]) == "bang"
    nm = objname(rec)
    if nm in ("bng", "loadbang", "metro", "del", "delay"):
        return True
    if nm in ("t", "trigger"):
        args = t[5:]
        return outlet < len(args) and args[outlet] in ("b", "bang")
    return False


def rewrite(text):
    recs = records(text)
    out = []
    # per canvas: [object records by index, connect positions], processed when the canvas closes
    stack = []
    log = []

    def close(canvas):
        objs, conns = canvas["objs"], canvas["conns"]
        into = {}
        for (s, so, d, di) in conns:
            if di == 0 and d < len(objs) and objname(objs[d]) in BINOPS:
                into.setdefault(d, []).append((s, so))
        add = []
        drop = set()
        n = len(objs)
        for b, srcs in sorted(into.items()):
            bangs = [(s, so) for (s, so) in srcs if s < len(objs) and bang_only(objs[s], so)]
            if not bangs:
                continue
            add.append(f"#X obj 0 0 f")
            for (s, so) in srcs:
                if (s, so) in bangs:
                    drop.add((canvas["id"], s, so, b, 0))
                    add.append(f"#X connect {s} {so} {n} 0")
                else:
                    add.append(f"#X connect {s} {so} {n} 1")
            add.append(f"#X connect {n} 0 {b} 0")
            log.append(f"canvas {canvas['name']}: binop {b} [{' '.join(toks(objs[b])[4:])}] <- bang from "
                       f"{', '.join(str(s) for s, _ in bangs)}; new [f] {n}")
            n += 1
        return add, drop

    for rec in recs:
        t = toks(rec)
        if t[:2] == ["#N", "canvas"]:
            stack.append({"objs": [], "conns": [], "name": t[-2] if len(t) > 6 else "root", "start": len(out),
                          "id": len(out)})
            out.append(rec)
            continue
        if t[:2] == ["#X", "restore"]:
            c = stack.pop()
            add, drop = close(c)
            out[c["start"]:] = [r for r in out[c["start"]:] if not (isinstance(r, tuple) and r in drop)]
            out.extend(add)
            out.append(rec)
            stack[-1]["objs"].append(rec)
            continue
        if t[:2] == ["#X", "connect"]:
            k = tuple(int(x) for x in t[2:6])
            stack[-1]["conns"].append(k)
            out.append((stack[-1]["id"],) + k)
            continue
        if t[0] == "#X" and t[1] in COUNTED:
            stack[-1]["objs"].append(rec)
        out.append(rec)
    c = stack.pop()
    add, drop = close(c)
    out[c["start"]:] = [r for r in out[c["start"]:] if not (isinstance(r, tuple) and r in drop)]
    out.extend(add)
    lines = [(f"#X connect {r[1]} {r[2]} {r[3]} {r[4]}" if isinstance(r, tuple) else r) for r in out]
    return ";\n".join(lines) + ";\n", log


def main():
    src, dst = Path(sys.argv[1]), Path(sys.argv[2])
    dst.mkdir(parents=True, exist_ok=True)
    for p in sorted(src.glob("*.pd")):
        text, log = rewrite(p.read_text())
        (dst / p.name).write_text(text)
        for ln in log:
            print(f"{p.name}: {ln}")


if __name__ == "__main__":
    main()
