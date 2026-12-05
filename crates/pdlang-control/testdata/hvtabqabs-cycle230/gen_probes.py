#!/usr/bin/env python3
"""Write the hvtabqabs-cycle230 probes: a control `tabwrite` / `tabread` of a `$0-` table inside a user abstraction.

Usage: python3 gen_probes.py OUTDIR

OUTDIR gets the two abstractions (`p230abs_tab.pd`, `p230abs_ctr.pd`), the probes (`.pd` + `.events.txt`) and, for the
refused shape, `p230abs_wr.pd`. The `.golden.txt` of each lowered probe is hvcc's own trace (README.md).

`p230abs_tab` ($1 = the table size): inlets value, index, read index; `table $0-t $1`, `tabwrite $0-t`, `tabread $0-t`;
outlet = the value read. `p230abs_ctr` ($1 = the size): a `metro` counter in the abstraction writes `10 c + 1` at index c
and reads it back. Every top patch has the host parameters `@hv_param -100 100 0` it feeds the abstraction from.
"""
import os
import sys


class Patch:
    """A canvas: boxes in order (the connect numbers), `conn(a, outlet, b, inlet)` wires them."""

    def __init__(self):
        self.lines = ["#N canvas 0 0 600 400 10;"]
        self.n = 0
        self.conns = []

    def box(self, text, x=20, y=None):
        y = 20 + 40 * self.n if y is None else y
        self.lines.append("#X %s;" % text.replace("@XY", "%d %d" % (x, y), 1))
        self.n += 1
        return self.n - 1

    def conn(self, a, ao, b, bi):
        self.conns.append((a, ao, b, bi))

    def sub(self, name, child, x=20, y=None):
        """Embed `child` (a Patch) as the sub-patch `pd NAME`; it counts as one box of this canvas."""
        y = 20 + 40 * self.n if y is None else y
        self.lines.append("#N canvas 0 0 450 300 %s 0;" % name)
        self.lines.extend(child.lines[1:])
        self.lines.extend("#X connect %d %d %d %d;" % c for c in child.conns)
        self.lines.append("#X restore %d %d pd %s;" % (x, y, name))
        self.n += 1
        return self.n - 1

    def text(self):
        return "\n".join(self.lines + ["#X connect %d %d %d %d;" % c for c in self.conns]) + "\n"


def abs_tab():
    """The abstraction: its own table `$0-t` of $1 points, written and read inside it."""
    p = Patch()
    iv = p.box("obj @XY inlet", 20, 20)
    ii = p.box("obj @XY inlet", 160, 20)
    ir = p.box("obj @XY inlet", 300, 20)
    p.box("obj @XY table \\$0-t \\$1", 400, 20)
    tw = p.box("obj @XY tabwrite \\$0-t", 20, 80)
    tr = p.box("obj @XY tabread \\$0-t", 300, 80)
    out = p.box("obj @XY outlet", 300, 140)
    p.conn(iv, 0, tw, 0)
    p.conn(ii, 0, tw, 1)
    p.conn(ir, 0, tr, 0)
    p.conn(tr, 0, out, 0)
    return p.text()


def abs_ctr():
    """The abstraction with its own metro counter: tick c writes tab[c] = 10 c + 1 and reads tab[c] back."""
    p = Patch()
    go = p.box("obj @XY inlet", 20, 20)
    p.box("obj @XY table \\$0-t \\$1", 400, 20)
    mt = p.box("obj @XY metro 1", 20, 60)
    fl = p.box("obj @XY f", 20, 100)
    pl = p.box("obj @XY + 1", 80, 100)
    md = p.box("obj @XY mod 4", 80, 130)
    tt = p.box("obj @XY t f f f", 20, 160)
    mul = p.box("obj @XY * 10", 60, 200)
    inc = p.box("obj @XY + 1", 60, 230)
    tw = p.box("obj @XY tabwrite \\$0-t", 20, 270)
    tr = p.box("obj @XY tabread \\$0-t", 200, 270)
    out = p.box("obj @XY outlet", 200, 310)
    p.conn(go, 0, mt, 0)
    p.conn(mt, 0, fl, 0)
    p.conn(fl, 0, tt, 0)
    p.conn(fl, 0, pl, 0)
    p.conn(pl, 0, md, 0)
    p.conn(md, 0, fl, 1)
    p.conn(tt, 2, tw, 1)
    p.conn(tt, 1, mul, 0)
    p.conn(mul, 0, inc, 0)
    p.conn(inc, 0, tw, 0)
    p.conn(tt, 0, tr, 0)
    p.conn(tr, 0, out, 0)
    return p.text()


def abs_wr():
    """The refused shape's abstraction: it writes the table its argument names, declared in the top patch."""
    p = Patch()
    iv = p.box("obj @XY inlet", 20, 20)
    ii = p.box("obj @XY inlet", 160, 20)
    tw = p.box("obj @XY tabwrite \\$1", 20, 80)
    p.conn(iv, 0, tw, 0)
    p.conn(ii, 0, tw, 1)
    return p.text()


def sub_access(table):
    """A sub-patch body: inlets value, index, read index; `tabwrite TABLE`, `tabread TABLE`; outlet = the value read."""
    s = Patch()
    iv = s.box("obj @XY inlet", 20, 20)
    ii = s.box("obj @XY inlet", 160, 20)
    ir = s.box("obj @XY inlet", 300, 20)
    tw = s.box("obj @XY tabwrite %s" % table, 20, 80)
    tr = s.box("obj @XY tabread %s" % table, 300, 80)
    out = s.box("obj @XY outlet", 300, 140)
    s.conn(iv, 0, tw, 0)
    s.conn(ii, 0, tw, 1)
    s.conn(ir, 0, tr, 0)
    s.conn(tr, 0, out, 0)
    return s


def abs_sub():
    """The abstraction of shape (b): `table $0-t $1` in its top canvas, the accesses in its `pd sub`."""
    p = Patch()
    p.box("obj @XY table \\$0-t \\$1", 400, 20)
    iv = p.box("obj @XY inlet", 20, 20)
    ii = p.box("obj @XY inlet", 160, 20)
    ir = p.box("obj @XY inlet", 300, 20)
    sb = p.sub("sub", sub_access("\\$0-t"), 20, 80)
    out = p.box("obj @XY outlet", 300, 140)
    p.conn(iv, 0, sb, 0)
    p.conn(ii, 0, sb, 1)
    p.conn(ir, 0, sb, 2)
    p.conn(sb, 0, out, 0)
    return p.text()


def abs_two():
    """The abstraction of shape (c), poly.pd's nesting: `table $0-t $1` in its top canvas; `pd on` writes it (inlets
    value, index); `pd off` reads it at its inlet's index and writes the value read + 100 back at that index."""
    on = Patch()
    iv = on.box("obj @XY inlet", 20, 20)
    ii = on.box("obj @XY inlet", 160, 20)
    tw = on.box("obj @XY tabwrite \\$0-t", 20, 80)
    on.conn(iv, 0, tw, 0)
    on.conn(ii, 0, tw, 1)
    off = Patch()
    ir = off.box("obj @XY inlet", 20, 20)
    tt = off.box("obj @XY t f f", 20, 60)
    tr = off.box("obj @XY tabread \\$0-t", 20, 100)
    pl = off.box("obj @XY + 100", 100, 140)
    tw = off.box("obj @XY tabwrite \\$0-t", 100, 180)
    out = off.box("obj @XY outlet", 20, 140)
    off.conn(ir, 0, tt, 0)
    off.conn(tt, 1, tw, 1)
    off.conn(tt, 0, tr, 0)
    off.conn(tr, 0, out, 0)
    off.conn(tr, 0, pl, 0)
    off.conn(pl, 0, tw, 0)
    p = Patch()
    p.box("obj @XY table \\$0-t \\$1", 400, 20)
    iv = p.box("obj @XY inlet", 20, 20)
    ii = p.box("obj @XY inlet", 160, 20)
    ir = p.box("obj @XY inlet", 300, 20)
    so = p.sub("on", on, 20, 80)
    sf = p.sub("off", off, 300, 80)
    out = p.box("obj @XY outlet", 300, 140)
    p.conn(iv, 0, so, 0)
    p.conn(ii, 0, so, 1)
    p.conn(ir, 0, sf, 0)
    p.conn(sf, 0, out, 0)
    return p.text()


def one_instance(size=8, absname="p230abs_tab"):
    """Host value / index / read index into one `ABSNAME SIZE`; its read prints `R`."""
    p = Patch()
    wv = p.box("obj @XY r wv @hv_param -100 100 0", 20, 20)
    wi = p.box("obj @XY r wi @hv_param -100 100 0", 160, 20)
    rd = p.box("obj @XY r rd @hv_param -100 100 0", 300, 20)
    ab = p.box("obj @XY %s %d" % (absname, size), 20, 80)
    pr = p.box("obj @XY print R", 300, 140)
    p.conn(wv, 0, ab, 0)
    p.conn(wi, 0, ab, 1)
    p.conn(rd, 0, ab, 2)
    p.conn(ab, 0, pr, 0)
    return p.text()


def two_instances(absname="p230abs_tab"):
    """Two instances of the abstraction: own value (`wa`, `wb`), the same index and read index; prints `RA`, `RB`."""
    p = Patch()
    wa = p.box("obj @XY r wa @hv_param -100 100 0", 20, 20)
    wb = p.box("obj @XY r wb @hv_param -100 100 0", 160, 20)
    wi = p.box("obj @XY r wi @hv_param -100 100 0", 300, 20)
    rd = p.box("obj @XY r rd @hv_param -100 100 0", 440, 20)
    a = p.box("obj @XY %s 8" % absname, 20, 80)
    b = p.box("obj @XY %s 8" % absname, 160, 80)
    pa = p.box("obj @XY print RA", 20, 140)
    pb = p.box("obj @XY print RB", 160, 140)
    p.conn(wa, 0, a, 0)
    p.conn(wb, 0, b, 0)
    for x in (a, b):
        p.conn(wi, 0, x, 1)
        p.conn(rd, 0, x, 2)
    p.conn(a, 0, pa, 0)
    p.conn(b, 0, pb, 0)
    return p.text()


def counter():
    p = Patch()
    go = p.box("obj @XY r go @hv_param 0 1 0", 20, 20)
    ab = p.box("obj @XY p230abs_ctr 4", 20, 80)
    pr = p.box("obj @XY print R", 20, 140)
    p.conn(go, 0, ab, 0)
    p.conn(ab, 0, pr, 0)
    return p.text()


def split_refused():
    """The table is declared in the top patch (plain name `tq`); the abstraction writes it: declaration and writer
    sit in two canvases."""
    p = Patch()
    p.box("obj @XY table tq 4", 400, 20)
    wv = p.box("obj @XY r wv @hv_param -100 100 0", 20, 20)
    wi = p.box("obj @XY r wi @hv_param -100 100 0", 160, 20)
    ab = p.box("obj @XY p230abs_wr tq", 20, 80)
    p.conn(wv, 0, ab, 0)
    p.conn(wi, 0, ab, 1)
    return p.text()


def top_sub():
    """Shape (a): the top patch declares the plain `table tq 4`; its `pd sub` writes and reads it."""
    p = Patch()
    p.box("obj @XY table tq 4", 400, 20)
    wv = p.box("obj @XY r wv @hv_param -100 100 0", 20, 20)
    wi = p.box("obj @XY r wi @hv_param -100 100 0", 160, 20)
    rd = p.box("obj @XY r rd @hv_param -100 100 0", 300, 20)
    sb = p.sub("sub", sub_access("tq"), 20, 80)
    pr = p.box("obj @XY print R", 300, 140)
    p.conn(wv, 0, sb, 0)
    p.conn(wi, 0, sb, 1)
    p.conn(rd, 0, sb, 2)
    p.conn(sb, 0, pr, 0)
    return p.text()


def abs_writer():
    """Shape (d): the top patch declares `tq` and reads it; the abstraction `p230abs_wr tq` writes it."""
    p = Patch()
    p.box("obj @XY table tq 4", 400, 20)
    wv = p.box("obj @XY r wv @hv_param -100 100 0", 20, 20)
    wi = p.box("obj @XY r wi @hv_param -100 100 0", 160, 20)
    rd = p.box("obj @XY r rd @hv_param -100 100 0", 300, 20)
    ab = p.box("obj @XY p230abs_wr tq", 20, 80)
    tr = p.box("obj @XY tabread tq", 300, 80)
    pr = p.box("obj @XY print R", 300, 140)
    p.conn(wv, 0, ab, 0)
    p.conn(wi, 0, ab, 1)
    p.conn(rd, 0, tr, 0)
    p.conn(tr, 0, pr, 0)
    return p.text()


def top_write_sub_read():
    """Shape (e): the top patch declares `tq` and writes it; its `pd sub` reads it."""
    p = Patch()
    p.box("obj @XY table tq 4", 400, 20)
    wv = p.box("obj @XY r wv @hv_param -100 100 0", 20, 20)
    wi = p.box("obj @XY r wi @hv_param -100 100 0", 160, 20)
    rd = p.box("obj @XY r rd @hv_param -100 100 0", 300, 20)
    tw = p.box("obj @XY tabwrite tq", 20, 80)
    rs = Patch()
    i = rs.box("obj @XY inlet", 20, 20)
    tr = rs.box("obj @XY tabread tq", 20, 60)
    o = rs.box("obj @XY outlet", 20, 100)
    rs.conn(i, 0, tr, 0)
    rs.conn(tr, 0, o, 0)
    sb = p.sub("sub", rs, 300, 80)
    pr = p.box("obj @XY print R", 300, 140)
    p.conn(wv, 0, tw, 0)
    p.conn(wi, 0, tw, 1)
    p.conn(rd, 0, sb, 0)
    p.conn(sb, 0, pr, 0)
    return p.text()


def ev(*lines):
    return "\n".join(lines) + "\n"


ABSTRACTIONS = {
    "p230abs_tab": abs_tab(),
    "p230abs_ctr": abs_ctr(),
    "p230abs_wr": abs_wr(),
    "p230abs_sub": abs_sub(),
    "p230abs_two": abs_two(),
}

# name -> (patch text, events); the refused shape has no events (no golden row)
PROBES = {
    "hq230a_write_read": (
        one_instance(),
        ev("# hq230a: in the abstraction, write 42 at index 3 and read it back; a read before the write is 0.",
           "send rd 0 3", "process 96",
           "send wi 0 3", "send wv 0 42", "process 96",
           "send rd 0 3", "process 96"),
    ),
    "hq230b_unwritten": (
        one_instance(4),
        ev("# hq230b: an index never written reads the declared value (0); a written index the new value.",
           "send rd 0 0", "send rd 0 3", "process 96",
           "send wi 0 1", "send wv 0 -9", "process 96",
           "send rd 0 0", "send rd 0 1", "send rd 0 2", "process 96"),
    ),
    "hq230c_host_fed": (
        one_instance(),
        ev("# hq230c: host-fed value and index: several indices, an overwrite, a dropped out-of-range write index, clamped reads.",
           "send wi 0 2", "send wv 0 5", "process 96",
           "send wi 0 6", "send wv 0 7", "send wv 0 8", "process 96",
           "send wi 0 20", "send wv 0 99", "process 96",
           "send rd 0 2", "send rd 0 6", "send rd 0 4", "send rd 0 20", "send rd 0 -3", "process 96"),
    ),
    "hq230d_metro_counter": (
        counter(),
        ev("# hq230d: a metro counter inside the abstraction writes tab[c] = 10 c + 1 and reads tab[c], c = 0 .. 3 repeating.",
           "send go 0 1", "process 480",
           "send go 0 0", "process 96"),
    ),
    "hq230e_two_instances": (
        two_instances(),
        ev("# hq230e: two instances write different values at the same index; each reads only its own table.",
           "send wi 0 2", "send wa 0 5", "send wb 0 7", "process 96",
           "send rd 0 2", "send rd 0 0", "process 96",
           "send wa 0 11", "send rd 0 2", "process 96"),
    ),
    "hq230f_split_refused": (split_refused(), None),
    "hq230g_a_top_table_sub_access": (
        top_sub(),
        ev("# hq230g_a: the top patch declares `table tq 4`; its pd sub writes and reads it. A read before a write is 0.",
           "send rd 0 3", "process 96",
           "send wi 0 3", "send wv 0 42", "process 96",
           "send rd 0 3", "send rd 0 1", "process 96",
           "send wv 0 7", "send wi 0 1", "send wv 0 -9", "process 96",
           "send rd 0 3", "send rd 0 1", "send rd 0 0", "process 96"),
    ),
    "hq230g_b_abs_table_sub_access": (
        one_instance(4, "p230abs_sub"),
        ev("# hq230g_b: `table $0-t $1` in the abstraction's top canvas; its pd sub writes and reads it. A read before a write is 0.",
           "send rd 0 3", "process 96",
           "send wi 0 3", "send wv 0 42", "process 96",
           "send rd 0 3", "send rd 0 1", "process 96",
           "send wv 0 7", "send wi 0 1", "send wv 0 -9", "process 96",
           "send rd 0 3", "send rd 0 1", "send rd 0 0", "process 96"),
    ),
    "hq230g_c_two_subs": (
        one_instance(4, "p230abs_two"),
        ev("# hq230g_c: the table in the abstraction's top canvas; pd on writes it, pd off reads it and writes the value + 100 back.",
           "send rd 0 2", "process 96",
           "send wi 0 2", "send wv 0 5", "process 96",
           "send rd 0 2", "process 96",
           "send rd 0 2", "send rd 0 1", "process 96",
           "send wi 0 1", "send wv 0 -20", "send rd 0 1", "process 96",
           "send rd 0 1", "send rd 0 3", "send rd 0 3", "process 96"),
    ),
    "hq230g_d_abs_writer": (
        abs_writer(),
        ev("# hq230g_d: the top patch declares `table tq 4` and reads it; the abstraction p230abs_wr tq writes it.",
           "send rd 0 3", "process 96",
           "send wi 0 3", "send wv 0 42", "process 96",
           "send rd 0 3", "send rd 0 1", "process 96",
           "send wv 0 7", "send wi 0 1", "send wv 0 -9", "process 96",
           "send rd 0 3", "send rd 0 1", "send rd 0 0", "process 96"),
    ),
    "hq230g_e_top_write_sub_read": (
        top_write_sub_read(),
        ev("# hq230g_e: the top patch declares `table tq 4` and writes it; its pd sub reads it.",
           "send rd 0 3", "process 96",
           "send wi 0 3", "send wv 0 42", "process 96",
           "send rd 0 3", "send rd 0 1", "process 96",
           "send wv 0 7", "send wi 0 1", "send wv 0 -9", "process 96",
           "send rd 0 3", "send rd 0 1", "send rd 0 0", "process 96"),
    ),
    "hq230g_f_two_instances_sub": (
        two_instances("p230abs_sub"),
        ev("# hq230g_f: two instances of the abstraction whose table is read and written in its pd sub: each reads only its own table.",
           "send wi 0 2", "send wa 0 5", "send wb 0 7", "process 96",
           "send rd 0 2", "send rd 0 0", "process 96",
           "send wa 0 11", "send rd 0 2", "process 96"),
    ),
}

if __name__ == "__main__":
    d = sys.argv[1]
    os.makedirs(d, exist_ok=True)
    for name, text in ABSTRACTIONS.items():
        with open(os.path.join(d, name + ".pd"), "w") as f:
            f.write(text)
    for name, (text, events) in PROBES.items():
        with open(os.path.join(d, name + ".pd"), "w") as f:
            f.write(text)
        if events is not None:
            with open(os.path.join(d, name + ".events.txt"), "w") as f:
                f.write(events)
