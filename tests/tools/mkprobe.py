#!/usr/bin/env python3
"""mkprobe.py: write a probe `.pd` file from a short text spec, so no `#X connect` line is indexed by hand.

  python3 tests/tools/mkprobe.py SPEC [-o OUT.pd]      (SPEC `-` reads stdin; no -o writes the patch to stdout)

The spec, one item per line (blank lines and lines starting with `#`, other than `#A`, are skipped):

  canvas 0 0 900 700 10            optional, before the first box: the `#N canvas` fields (this is the default)
  LABEL: KIND [TEXT] [@X,Y]        a box; KIND is obj, msg, floatatom, symbolatom, listbox, text or array
  LABEL: array NAME SIZE [FLAGS] [@X,Y]
                                   a graph holding one float array, as Pd's "Put > Array" saves it: `#N canvas 0 0
                                   450 300 (subpatch) 0;`, `#X array NAME SIZE float FLAGS;` (FLAGS default 1: save
                                   the contents; Pd adds 2 x the plot style and 8 to hide the name), its `#A` lines,
                                   `#X coords 0 1 SIZE -1 200 140 1 0 0;`, `#X restore X Y graph;` (one box, no ports);
                                   SIZE is an integer written as given, 0 or a negative size too
  LABEL: sub NAME [ARGS] [@X,Y] {  a subpatch box `[pd NAME ARGS]`: the lines up to the matching `}` line are its
  ...                              own canvas's spec (boxes, `#A` lines, wires, nested `sub` blocks), written as
  }                                `#N canvas 0 22 450 300 NAME 0;`, its boxes, its `#X connect` lines, then
                                   `#X restore X Y pd NAME ARGS;` (the sub-patch's box in the enclosing canvas). A
                                   `canvas X Y W H` line first in the block sets the window fields. `LABEL: sub NAME
                                   {}` is an empty subpatch (e.g. hvcc's IR box `pd @hv_obj CLASS ARGS`)
  #A RECORD                        the data record of the `obj` or `array` box just above, as Pd writes it after
                                   the box (`#A set 60 c 1 \\; 62 d 0.5 \\;;` after a `text define -k`; `#A 0 0.1 0.3`
                                   after an array: the first index, then the values, so the table is filled at load);
                                   the final `;` is optional. A box may have several; they are written after it (an
                                   array's after its `#X array` line), in spec order
  RAW: RECORD                      a record written as given (no escape added; the final `;` optional), for what the
  LABEL: raw RECORD                other forms do not write: `#X declare -path abs`, `#N struct t float x`, `#X scalar
                                   t 10 \\;`, `#X f 20`, a graph's `#X xlabel`. It takes the next box index of its
                                   canvas exactly when Pd makes a box for it (DESIGN-parser.md section 2.22: `#X obj`,
                                   `msg`, `floatatom`, `listbox`, `symbolatom`, `text`, `scalar`, and the editor
                                   commands that make one, `graph`, `bng`, `toggle`, ...); `#X declare`, `#X f`,
                                   `#X coords`, `#X xlabel`, `#N struct`, `#A` take none, so the boxes after them keep
                                   their indices. The labelled form names a record that takes an index, for its wires
                                   (a raw `#X obj X Y TEXT`'s ports are TEXT's class's; a scalar's none)
  LABEL[:OUT] -> LABEL[:IN]        a connection from outlet OUT to inlet IN (a missing port is 0); on a sub box a
                                   port may also be the label of its outlet / inlet box (`s:o2`: the port number
                                   that box gets, below)

LABEL is a letter or `_`, then letters, digits, `_`, `.` or `-`; labels are unique in the whole spec (`RAW` starts a
raw record, not a label). TEXT is the box text as Pd shows it in the box, a `, f 10` width suffix at its end. In an
obj, msg, text or sub text (and an array's NAME: `t: array $0-t 4` is `#X array \\$0-t 4 float 1;`), mkprobe writes what Pd's save escapes as Pd writes it: a `$<n>` (`$1`, `$0-t`) as `\\$<n>`,
so a message box's `$1` is a message-time argument in both Pd and pdlang (Pd expands an unescaped `$1` in a saved box
at load, against the patch's own arguments); a `,` as ` \\, ` and a `;` as ` \\; ` (`m: msg 1 2, 3 4` is the two
messages `1 2` and `3 4`, `#X msg 20 20 1 2 \\, 3 4;`; unescaped, the comma would end the record when Pd reads the
file); an already escaped `\\$1`, `\\,` or `\\;` is kept, and so is the trailing `, f N` width (a `$` before a
letter, `$f1` in an `expr`, Pd does not escape). An atom box's TEXT is its fields after X Y (default `5 0 0 0 - - - 0`, Pd 0.56's
for an unlabelled atom of width 5). `@X,Y` places the box; a box without one is placed in a column of its canvas, 30
px apart, a new column every 20 boxes. Each canvas lists its boxes in spec order (box N is the Nth box line of that
canvas, from 0, a raw record counted where Pd counts it; an `#A` line is not a box; an array's graph and a sub-patch
are one box each, their `#X restore` line), then one `#X connect` per connection written in that canvas, in spec
order.

Sub-patch ports: the `inlet` / `inlet~` boxes directly inside a sub-patch are its inlets, its `outlet` / `outlet~`
boxes its outlets, numbered from 0 by x position, left to right; boxes at equal x in reverse spec (file) order (Pd
0.56's `canvas_resortinlets` / `canvas_resortoutlets`, src/g_graph.c at f009fd8d, sort after the load). A sub named
`@hv_obj` (hvcc's IR object box) takes the ports of its hvcc class, so its ports are not checked.

Errors (exit 1, `mkprobe: FILE:LINE: ...`, nothing written): a line that is neither a box nor a connection, an
unknown KIND, a duplicate or unknown LABEL, a wire whose other end is in another canvas (a wire never crosses a
canvas: it is written in the block of the canvas holding both boxes), a named port that is no port box of
that sub, and a port past a box's outlets or inlets when
its class is known (`ports()`: messages, atoms, arrays, sub-patches and the common vanilla classes, with their
creation-argument rules from Pd 0.56's source; an unknown class, e.g. an abstraction, is not checked); an `array` box
whose text is not `NAME SIZE [FLAGS]` (SIZE an integer, FLAGS 0..15); a `sub` line that does not end with
`{` or `{}`, or has no NAME; a `}` with no open `sub` block and a `sub` block not closed at the end of the spec; a
`canvas` line after a box of its canvas (in a sub block: not `canvas X Y W H`); an `#A` line that is empty, comes
before any box, follows a connection, `canvas`, `{` or `}` line rather than its box, or follows a box that is not an
`obj` or an `array` (a raw box's data record is a `RAW: #A ...` line); a raw record that is not `#X`, `#N` or `#A`
and a selector, or is an `#N canvas`, `#X restore` or `#X connect` (the spec writes those); a labelled raw record
that takes no box index.

Not covered: a graph of several arrays, a graph-on-parent sub-patch (write them with raw records). A probe still follows the
probe rules of AGENTS.md section 6 (a `p<topic>_` file name; a static-path probe's idle `[r pin]` and `[*~ 0]`
carrier): the helper only writes the boxes and wires it is given.

A probe that prints after a scheduled `del` reaches the run-time queue only with an idle `[r pin] -> [print PIN]` beside
it (a print after a scheduled del is outside the static schedule; e.g. tests/patches/vanobj/p276a_sec.pd, which the
compliance suite builds with --host-receive-all through its RECEIVE_ALL.p276a_sec argument).
"""
import argparse
import re
import sys

KINDS = ("obj", "msg", "floatatom", "symbolatom", "listbox", "text", "array", "sub", "raw")
ATOM_DEFAULT = "5 0 0 0 - - - 0"
CANVAS_DEFAULT = "0 0 900 700 10"
# A sub-patch's window fields, as Pd 0.56 saves a new `[pd NAME]` (the name and the closed-window flag follow).
SUB_CANVAS_DEFAULT = "0 22 450 300"
# An array box's text: NAME SIZE [FLAGS]. The graph's own canvas and coords are Pd 0.56's "Put > Array" defaults.
ARRAY_RE = re.compile(r"^(\S+)\s+(-?\d+)(?:\s+(\d+))?$")
ARRAY_FLAGS_DEFAULT = 1
ARRAY_CANVAS = "0 0 450 300 (subpatch) 0"
LABEL = r"[A-Za-z_][A-Za-z0-9_.-]*"
BOX_RE = re.compile(rf"^({LABEL}):\s+(\S+)(?:\s+(.*?))?\s*$")
AT_RE = re.compile(r"^(.*?)\s*@(-?\d+),(-?\d+)$")
# A port is a number, or (on a sub box) the label of one of its inlet / outlet boxes.
CONN_RE = re.compile(rf"^({LABEL})(?::(\d+|{LABEL}))?\s*->\s*({LABEL})(?::(\d+|{LABEL}))?$")
CANVAS_RE = re.compile(r"^canvas((?:\s+-?\d+)+)$")
# A `$<n>` Pd would expand at load: not already escaped. Pd saves a box's dollar argument as `\$<n>`.
DOLLAR_RE = re.compile(r"(?<!\\)\$(?=\d)")
# A `,` or `;` atom Pd would read as the end of the record: not already escaped. Pd saves one inside a box as ` \, ` /
# ` \; ` (src/m_atom.c, `atom_string`), spaces around it.
SEPARATOR_RE = re.compile(r"(?<!\\)[ \t]*(?<!\\)([,;])[ \t]*")
# Pd's box-width suffix `, f N` at the end of a box's text (src/g_text.c `text_save`): layout, written unescaped.
WIDTH_RE = re.compile(r"(?<!\\),[ \t]*f[ \t]+\d+[ \t]*$")
ESCAPED_KINDS = ("obj", "msg", "text", "sub")
# A raw record (`RAW: RECORD`, `LABEL: raw RECORD`): the `#X` selectors that make a box, so take the next box index of
# their canvas (DESIGN-parser.md section 2.22, `pdtree::boxindex::x_record`, Pd 0.56's canvas methods): the saved
# boxes, `#X scalar`, and the editor commands that make one at the mouse (pdlang refuses a file with one).
RAW_INDEXED = ("obj", "msg", "floatatom", "listbox", "symbolatom", "text", "scalar", "graph", "bng", "toggle",
               "vslider", "hslider", "hdial", "vdial", "hradio", "vradio", "vumeter", "mycnv", "numbox")
# The records the spec writes itself: a raw one would break the nesting or the wires.
RAW_REFUSED = ("#N canvas", "#X restore", "#X connect")
RAW_PREFIX = "RAW:"
# Pd's names for a sub-patch's port boxes (vinlet_class / voutlet_class, src/g_io.c).
INLET_CLASSES = ("inlet", "inlet~")
OUTLET_CLASSES = ("outlet", "outlet~")


class SpecError(Exception):
    pass


# Classes whose inlet / outlet counts do not depend on their arguments: name -> (inlets, outlets).
FIXED = {}
for _names, _io in (
    ("loadbang", (0, 1)),
    ("inlet inlet~", (0, 1)),
    ("outlet outlet~", (1, 0)),
    ("bang b change mtof ftom dbtorms rmstodb dbtopow powtodb sqrt exp abs wrap sin cos tan atan", (1, 1)),
    ("float f int i symbol metro delay del random spigot atan2", (2, 1)),
    ("+ - * / pow max min > < >= <= == != && || % mod div << >> & |", (2, 1)),
    ("moses swap", (2, 2)),
    ("line clip", (3, 1)),
    ("print", (1, 0)),
    ("sig~ snapshot~", (1, 1)),
    ("+~ -~ *~ /~ max~ min~ osc~ phasor~ lop~ hip~ line~", (2, 1)),
    ("vline~", (3, 1)),
):
    for _n in _names.split():
        FIXED[_n] = _io


class Canvas:
    """One canvas of the spec: its `#N canvas` fields, boxes, connections, and (for a sub-patch) its box's label."""

    def __init__(self, fields, label=None, line=None):
        self.fields = fields
        self.label = label
        self.line = line
        # (label, kind, text, x, y, line, records, sub Canvas or None)
        self.boxes = []
        # (a, o, b, i, line) by label, resolved to box indices by parse()
        self.conns = []

    def where(self):
        return "the top canvas" if self.label is None else f"sub `{self.label}`"

    def index(self, pos):
        """The box index of the item at `pos` of `boxes` (Pd's: the items before it that make a box; a raw record
        that makes none, `#X declare`, `#X f N`, `#N struct`, takes no index)."""
        return sum(b[1] != "raw" or raw_record(b[2])[1] for b in self.boxes[:pos])


def class_name(text):
    """A box text's class (its first word, before any `, f N` width suffix), or None for an empty text."""
    words = re.split(r"(?<!\\),", text, maxsplit=1)[0].split()
    return words[0] if words else None


def as_obj(box):
    """(x, text) of an `obj` box or a raw `#X obj X Y TEXT` record, else None."""
    if box[1] == "obj":
        return box[3], box[2]
    if box[1] == "raw":
        w = box[2].split(None, 4)
        if w[:2] == ["#X", "obj"] and len(w) == 5 and re.fullmatch(r"-?\d+", w[2]):
            return int(w[2]), w[4]
    return None


def sub_ports(canvas):
    """(inlets, outlets) of a sub-patch: its `inlet` / `inlet~` and `outlet` / `outlet~` boxes."""
    names = [class_name(o[1]) for o in map(as_obj, canvas.boxes) if o]
    return (sum(n in INLET_CLASSES for n in names), sum(n in OUTLET_CLASSES for n in names))


def port_order(canvas, classes):
    """The labels of a sub-patch's port boxes of `classes`, in port order: by x, equal x in reverse file order
    (`canvas_resortinlets`, src/g_graph.c: it moves the rightmost box first, the earliest of equal x first)."""
    boxes = [(o[0], -k, b[0]) for k, (b, o) in enumerate((b, as_obj(b)) for b in canvas.boxes)
             if o and class_name(o[1]) in classes]
    return [lab for _, _, lab in sorted(boxes)]


def ports(kind, text, sub=None):
    """(inlets, outlets) of a box, either side None when unknown (then not checked). `sub` is a sub box's Canvas."""
    if kind == "raw":
        sel = text.split()[1]
        if sel in ("msg", "floatatom", "symbolatom", "listbox", "text", "scalar"):
            return ports(sel, "")
        o = as_obj((None, kind, text))
        return ports("obj", o[1]) if o else (None, None)
    if kind == "scalar":
        return (0, 0)
    if kind == "msg" or kind in ("floatatom", "symbolatom", "listbox"):
        return (1, 1)
    if kind in ("text", "array"):
        return (0, 0)
    if kind == "sub":
        if class_name(text) == "@hv_obj" or sub is None:
            return (None, None)
        return sub_ports(sub)
    # A `, f N` width suffix (Pd writes `pack f f, f 12`) is box layout, not a creation argument.
    words = re.split(r"(?<!\\),", text, maxsplit=1)[0].split()
    if not words:
        return (None, None)
    name, n = words[0], len(words) - 1
    if name in FIXED:
        return FIXED[name]
    if name in ("t", "trigger"):
        return (1, n or 2)
    if name in ("sel", "select"):
        return (2, 2) if n <= 1 else (1, n + 1)
    if name == "route":
        return (2 if n <= 1 else 1, max(n, 1) + 1)
    if name == "pack":
        return (n or 2, 1)
    if name == "unpack":
        return (1, n or 2)
    if name in ("s", "send"):
        return (1 if n else 2, 0)
    if name in ("r", "receive"):
        return (None, 1)
    if name == "dac~":
        return (n or 2, 0)
    return (None, None)


def escape_dollars(text):
    """`$<n>` -> `\\$<n>`, as Pd saves a box's dollar argument; an escaped `\\$<n>` is kept."""
    return DOLLAR_RE.sub(r"\\$", text)


def escape_separators(text):
    """Each unescaped `,` / `;` -> ` \\, ` / ` \\; `, as Pd saves a box's comma and semicolon atoms (a message box's
    `1 2, 3 4` is two messages, `1 2 \\, 3 4` in the file); an escaped one is kept, and so is a trailing `, f N` (the
    box width, which Pd writes unescaped)."""
    width = WIDTH_RE.search(text)
    body, suffix = (text[: width.start()], text[width.start():]) if width else (text, "")
    return SEPARATOR_RE.sub(r" \\\1 ", body).strip() + suffix


def raw_record(rec):
    """A raw record's (text without its final `;`, takes a box index?, the box text after X Y of an `#X obj` /
    `#X msg`, for its ports), or a str: the reason it is refused."""
    if rec.endswith(";") and not rec.endswith("\\;"):
        rec = rec[:-1].rstrip()
    words = rec.split()
    if len(words) < 2 or words[0] not in ("#X", "#N", "#A"):
        return "a raw record is `#X ...`, `#N ...` or `#A ...` as Pd writes it"
    if any(rec == r or rec.startswith(r + " ") for r in RAW_REFUSED):
        return f"a raw `{' '.join(words[:2])}`: the spec writes it (`sub` blocks, `->` wires)"
    indexed = words[0] == "#X" and words[1] in RAW_INDEXED
    return rec, indexed, words[1], " ".join(words[4:])


def parse(src, fname="<spec>"):
    """The spec text -> the top Canvas, its sub-patches' Canvases nested in their boxes, each canvas's `conns`
    resolved to (box index, outlet, box index, inlet)."""
    root = Canvas(CANVAS_DEFAULT)
    stack = [root]
    # label -> (Canvas, box index)
    labels = {}
    # The box a `#A` line attaches to: (Canvas, index) of the last box, while only its own `#A` lines (or blank /
    # comment lines) follow it.
    owner = None
    for ln, raw in enumerate(src.splitlines(), 1):
        line = raw.strip()
        cur = stack[-1]

        def err(msg):
            raise SpecError(f"{fname}:{ln}: {msg}")

        if line == "#A" or line.startswith(("#A ", "#A\t")):
            rec = line[2:].strip()
            # Pd ends the record with an unescaped `;` (`#A set 1 \; 2 \;;`); the spec may keep it or not.
            if rec.endswith(";") and not rec.endswith("\\;"):
                rec = rec[:-1].rstrip()
            if not rec:
                err("empty `#A` record")
            if owner is None:
                err("`#A` record must follow its box line (or that box's `#A` lines)" if labels or cur.boxes
                    else "`#A` record before any box")
            box = owner[0].boxes[owner[1]]
            if box[1] not in ("obj", "array"):
                err(f"`#A` record after a `{box[1]}` box `{box[0]}`: only an `obj` box "
                    "(e.g. `text define -k`) or an `array` carries one")
            box[6].append(rec)
            continue
        if not line or line.startswith("#"):
            continue
        owner = None

        if line == "}":
            if len(stack) == 1:
                err("`}` with no open `sub` block")
            stack.pop()
            continue
        m = CONN_RE.match(line)
        if m:
            a, o, b, i = m.group(1), m.group(2) or "0", m.group(3), m.group(4) or "0"
            cur.conns.append((a, o, b, i, ln))
            continue
        m = CANVAS_RE.match(line)
        if m:
            if cur.boxes:
                err("`canvas` must come before the first box" + ("" if cur is root else " of its sub block"))
            nums = m.group(1).split()
            if cur is not root and len(nums) != 4:
                err("a sub block's `canvas` line is `canvas X Y W H` (the window; the name and flag follow it)")
            if cur is root and len(nums) != 5:
                err("`canvas` takes the 5 `#N canvas` fields: X Y W H FONT")
            cur.fields = " ".join(nums)
            continue
        if line.startswith(RAW_PREFIX):
            label, kind, rest = None, "raw", line[len(RAW_PREFIX):].strip()
        else:
            m = BOX_RE.match(line)
            if not m:
                err(f"not a box (`LABEL: KIND TEXT`), a raw record (`RAW: RECORD`) or a connection "
                    f"(`LABEL:OUT -> LABEL:IN`): {line!r}")
            label, kind, rest = m.group(1), m.group(2), m.group(3) or ""
        if kind not in KINDS:
            err(f"unknown box kind `{kind}` (one of {', '.join(KINDS)})")
        if label in labels:
            c, k = labels[label]
            err(f"duplicate label `{label}` (first on line {c.boxes[k][5]})")
        if kind == "raw":
            raw = raw_record(rest)
            if isinstance(raw, str):
                err(raw)
            if label is not None and not raw[1]:
                err(f"raw record `{label}` takes no box index (`{raw[0]}`), so no wire can name it: write it "
                    f"`RAW: {raw[0]}`")
            if label is not None:
                labels[label] = (cur, len(cur.boxes))
            cur.boxes.append((label, kind, raw[0], None, None, ln, [], None))
            continue
        opens = closed = False
        if kind == "sub":
            if rest.endswith("{}"):
                rest, closed = rest[:-2].rstrip(), True
            elif rest.endswith("{"):
                rest, opens = rest[:-1].rstrip(), True
            else:
                err(f"`sub` box `{label}`: the line ends with `{{` (its block follows, up to `}}`) or `{{}}`")
        x = y = None
        am = AT_RE.match(rest)
        if am:
            rest, x, y = am.group(1), int(am.group(2)), int(am.group(3))
        if kind in ("obj", "text", "sub") and not rest:
            err(f"`{kind}` box `{label}` has no " + ("NAME" if kind == "sub" else "text"))
        if kind == "array":
            am = ARRAY_RE.match(rest)
            if not am or int(am.group(3) or 0) > 15:
                err(f"`array` box `{label}`: expected `NAME SIZE [FLAGS]` (SIZE an integer, FLAGS 0..15), got {rest!r}")
        if kind in ESCAPED_KINDS:
            rest = escape_separators(escape_dollars(rest))
        elif kind == "array":
            # Pd saves the array's name as it saves a box's text: `#X array \$0-t 4 float 1;`.
            rest = escape_dollars(rest)
        if x is None:
            k = cur.index(len(cur.boxes))
            x, y = 20 + 200 * (k // 20), 20 + 30 * (k % 20)
        sub = Canvas(SUB_CANVAS_DEFAULT, label, ln) if kind == "sub" else None
        labels[label] = (cur, len(cur.boxes))
        if kind != "sub":
            owner = (cur, len(cur.boxes))
        cur.boxes.append((label, kind, rest, x, y, ln, [], sub))
        if opens:
            stack.append(sub)
    if len(stack) > 1:
        raise SpecError(f"{fname}: `sub` block `{stack[-1].label}` (line {stack[-1].line}) is not closed with `}}`")
    resolve(root, labels, fname)
    return root


def port_number(box, lab, port, classes, what, fname, ln):
    """A connection's port: a number as given, or the label of an inlet / outlet box inside the sub box `box`,
    turned into its port number (`port_order`)."""
    if port.isdigit():
        return int(port)
    sub = box[7]
    order = port_order(sub, classes) if sub is not None else []
    if port not in order:
        raise SpecError(f"{fname}:{ln}: `{lab}` has no {what} box `{port}` (a named port is the label of an "
                        f"{' / '.join(classes)} box directly inside a sub)")
    return order.index(port)


def resolve(canvas, labels, fname):
    """Check each connection of `canvas` and its sub-patches and turn its labels into box indices."""
    out = []
    for a, o, b, i, ln in canvas.conns:
        for lab in (a, b):
            if lab not in labels:
                raise SpecError(f"{fname}:{ln}: unknown label `{lab}`")
            if labels[lab][0] is not canvas:
                raise SpecError(f"{fname}:{ln}: `{lab}` is in {labels[lab][0].where()}, the wire in "
                                f"{canvas.where()}: a wire never crosses a canvas")
        sa, sb = canvas.boxes[labels[a][1]], canvas.boxes[labels[b][1]]
        o = port_number(sa, a, o, OUTLET_CLASSES, "outlet", fname, ln)
        i = port_number(sb, b, i, INLET_CLASSES, "inlet", fname, ln)
        nout = ports(sa[1], sa[2], sa[7])[1]
        nin = ports(sb[1], sb[2], sb[7])[0]
        if nout is not None and o >= nout:
            raise SpecError(f"{fname}:{ln}: `{a}` ({sa[1]} {sa[2]}) has {nout} outlet(s): no outlet {o}")
        if nin is not None and i >= nin:
            raise SpecError(f"{fname}:{ln}: `{b}` ({sb[1]} {sb[2]}) has {nin} inlet(s): no inlet {i}")
        out.append((canvas.index(labels[a][1]), o, canvas.index(labels[b][1]), i))
    canvas.conns = out
    for box in canvas.boxes:
        if box[7] is not None:
            resolve(box[7], labels, fname)


def render_boxes(canvas, out):
    """Append a canvas's box lines (each followed by its `#A` lines; an array's graph with its `#A` lines after the
    `#X array` line; a sub-patch's whole canvas, then its `#X restore`) and its connections to `out`."""
    for _, kind, text, x, y, _, records, sub in canvas.boxes:
        if kind == "raw":
            out.append(f"{text};")
            continue
        if kind == "array":
            name, size, flags = ARRAY_RE.match(text).groups()
            out += [f"#N canvas {ARRAY_CANVAS};",
                    f"#X array {name} {size} float {flags or ARRAY_FLAGS_DEFAULT};"]
            out += [f"#A {rec};" for rec in records]
            out += [f"#X coords 0 1 {size} -1 200 140 1 0 0;", f"#X restore {x} {y} graph;"]
            continue
        if kind == "sub":
            out.append(f"#N canvas {sub.fields} {class_name(text)} 0;")
            render_boxes(sub, out)
            out.append(f"#X restore {x} {y} pd {text};")
            continue
        if kind in ("floatatom", "symbolatom", "listbox"):
            text = text or ATOM_DEFAULT
        out.append(f"#X {kind} {x} {y}" + (f" {text}" if text else "") + ";")
        out += [f"#A {rec};" for rec in records]
    out += [f"#X connect {a} {o} {b} {i};" for a, o, b, i in canvas.conns]


def render(root):
    """The `.pd` text: the top canvas line, then its boxes and connections (sub-patches nested in place)."""
    out = [f"#N canvas {root.fields};"]
    render_boxes(root, out)
    return "\n".join(out) + "\n"


def build(src, fname="<spec>"):
    return render(parse(src, fname))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog=__doc__.split("\n\n", 1)[1])
    ap.add_argument("spec", help="the spec file, `-` for stdin")
    ap.add_argument("-o", "--output", help="the .pd to write (default: stdout)")
    a = ap.parse_args(argv)
    try:
        src = sys.stdin.read() if a.spec == "-" else open(a.spec, encoding="utf-8").read()
    except OSError as ex:
        print(f"mkprobe: {ex}", file=sys.stderr)
        return 2
    try:
        pd = build(src, a.spec)
    except SpecError as ex:
        print(f"mkprobe: {ex}", file=sys.stderr)
        return 1
    if a.output:
        with open(a.output, "w", encoding="utf-8") as f:
            f.write(pd)
    else:
        sys.stdout.write(pd)
    return 0


if __name__ == "__main__":
    sys.exit(main())
