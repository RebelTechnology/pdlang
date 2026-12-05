#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): the `rorder` rewrite, Pd-equivalent: every group of 2+ [r NAME] / [receive NAME] of
one canvas becomes ONE receiver feeding a [t a a ...] that calls the group's targets in Pd's order.

Pd delivers a message sent to NAME to its receivers newest first (m_pd.c pd_bind puts a new binding at the head of
the bind list; probe r1: R3, R2, R1). pdlang delivers in creation order (R1, R2, R3). With K receivers r_0 (oldest)
.. r_{K-1} (newest), the rewrite adds a [t a ... a] N (K outlets) to the canvas, connects r_0 -> N:0, and moves every
connection of r_i's outlet to N's outlet i (in its original order): a trigger fires right to left, so r_{K-1}'s
targets go first, as in Pd. The other K-1 receivers stay, unconnected. `a` passes any message unchanged.

Pd-equivalent when every receiver of NAME is in that canvas (then the group's position among NAME's receivers is
the whole list). The rewrite therefore only touches a group whose name is `$0-...` (local to its canvas's instance)
or appears in no other canvas or file of the patch; `skipped` lines list the others. Run through variants.py.
"""
import re

from binbang import COUNTED, records, toks

RECV = ("r", "receive")


def recv_name(rec):
    t = toks(rec)
    if len(t) == 6 and t[:2] == ["#X", "obj"] and t[4] in RECV:
        return t[5]
    return None


def all_names(texts):
    """name -> number of canvases (over the given files) holding a receiver of it."""
    seen = {}
    for text in texts:
        depth_names = []
        for rec in records(text):
            t = toks(rec)
            if t[:2] == ["#N", "canvas"]:
                depth_names.append(set())
            elif t[:2] == ["#X", "restore"]:
                for nm in depth_names.pop():
                    seen[nm] = seen.get(nm, 0) + 1
            else:
                nm = recv_name(rec)
                if nm and depth_names:
                    depth_names[-1].add(nm)
        for s in depth_names:
            for nm in s:
                seen[nm] = seen.get(nm, 0) + 1
    return seen


def make(texts_all, fname, main):
    """The rewrite of file FNAME of a patch whose files are TEXTS_ALL (name -> text), MAIN its main file. A `$0` name
    is the file's instance's (every canvas of the file shares it): rewritten when all its receivers in FNAME are in one
    canvas. Any other name is global: rewritten only in MAIN (instantiated once) and when no other canvas of any file
    has a receiver of it."""
    seen_all = all_names(list(texts_all.values()))
    seen_file = all_names([texts_all[fname]])

    def other_binder(nm, texts):
        """NAME as a token of any record but an [r NAME] / [s NAME] (a GUI's receive name, value, array ...)."""
        for text in texts:
            for rec in records(text):
                t = toks(rec)
                if nm in t and not (t[:2] == ["#X", "obj"] and len(t) == 6 and t[4] in RECV + ("s", "send")):
                    return True
        return False

    def ok(nm):
        if nm.startswith("\\$0"):
            return seen_file.get(nm, 0) == 1 and not other_binder(nm, [texts_all[fname]])
        return (fname == main and seen_all.get(nm, 0) == 1
                and not other_binder(nm, list(texts_all.values())))

    def rewrite(text):
        recs = records(text)
        out, stack, log = [], [], []

        def close(c):
            objs = c["objs"]
            groups = {}
            for i, r in enumerate(objs):
                nm = recv_name(r)
                if nm:
                    groups.setdefault(nm, []).append(i)
            add, moved = [], {}
            n = len(objs)
            for nm, idx in groups.items():
                if len(idx) < 2:
                    continue
                if not ok(nm):
                    log.append(f"canvas {c['name']}: skipped {nm} (not provably the whole receiver list)")
                    continue
                add.append("#X obj 0 0 t " + " ".join(["a"] * len(idx)))
                add.append(f"#X connect {idx[0]} 0 {n} 0")
                for k, i in enumerate(idx):
                    moved[i] = (n, k)
                log.append(f"canvas {c['name']}: {nm}: receivers {idx} -> [t a x{len(idx)}] {n}")
                n += 1
            return add, moved

        def fix(c, add, moved):
            # A moved connection names the new trigger, so it goes after it (Pd needs both ends to exist); the
            # moved ones keep their relative order (an outlet's fan-out order is its connection order).
            body, later = [], []
            for r in out[c["start"]:]:
                if isinstance(r, tuple) and r[0] == c["id"] and r[1] in moved:
                    nn, k = moved[r[1]]
                    later.append((r[0], nn, k, r[3], r[4]))
                    continue
                body.append(r)
            out[c["start"]:] = body
            out.extend(add)
            out.extend(later)

        for rec in recs:
            t = toks(rec)
            if t[:2] == ["#N", "canvas"]:
                stack.append({"objs": [], "name": t[-2] if len(t) > 6 else "root", "start": len(out),
                              "id": len(out)})
                out.append(rec)
                continue
            if t[:2] == ["#X", "restore"]:
                c = stack.pop()
                add, moved = close(c)
                fix(c, add, moved)
                out.append(rec)
                stack[-1]["objs"].append(rec)
                continue
            if t[:2] == ["#X", "connect"]:
                out.append((stack[-1]["id"],) + tuple(int(x) for x in t[2:6]))
                continue
            if t[0] == "#X" and t[1] in COUNTED:
                stack[-1]["objs"].append(rec)
            out.append(rec)
        c = stack.pop()
        add, moved = close(c)
        fix(c, add, moved)
        lines = [(f"#X connect {r[1]} {r[2]} {r[3]} {r[4]}" if isinstance(r, tuple) else r) for r in out]
        return ";\n".join(lines) + ";\n", log

    return rewrite


if __name__ == "__main__":
    import sys
    from pathlib import Path
    src = Path(sys.argv[1])  # python3 rorder.py PATCH_DIR MAIN.pd: list what the rewrite would do
    texts = {p.name: p.read_text() for p in sorted(src.glob("*.pd"))}
    for name, text in texts.items():
        for ln in make(texts, name, sys.argv[2])(text)[1]:
            print(f"{name}: {ln}")
    _ = re
