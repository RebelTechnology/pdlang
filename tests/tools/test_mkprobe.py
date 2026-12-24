#!/usr/bin/env python3
"""Self-test of tests/tools/mkprobe.py (stdlib only, any host; ci/run.sh quick runs it).

Rebuilds six committed probes from specs and compares them byte for byte (one a `text define -k` with its `#A`
record, one an array, two hand-written sub-patch probes with `pd @hv_obj` boxes), then checks the `#A` forms, the
layout defaults, the `$<n>`, `,` and `;` escapes, raw records and the box indices they take, sub-patch blocks and their
port order, the port rules of `ports()` and every error case, in-process and through the command line. In the image
(the quick tier, after its `cargo build`) it also compiles two written probes with the debug `pdlang` and reads its
prints back: a comma message box is two messages, and wires around `#X scalar` / `#X declare` land on their boxes.
  python3 tests/tools/test_mkprobe.py
"""
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import mkprobe  # noqa: E402

SUITE_PATCHES = HERE.parent / "patches" / "vanobj"  # the suite's vanobj family (its p157, p194, p195 rows)

TSYM = """\
# p194a_tsym: [t a s b f] and [t s] on symbols
lb: obj loadbang @20,20
met: obj metro 7 @20,50
tbb: obj t b b @20,80
cnt: obj f @120,80
inc: obj + 1 @160,80
md: obj mod 3 @120,110
sel: obj sel 0 1 @120,140
mfoo: msg symbol foo @120,170
mbar: msg symbol bar @220,170
sym: obj symbol @20,200
tasbf: obj t a s b f @20,230
pa: obj print ta @20,290
ps: obj print ts @80,290
pb: obj print tb @140,290
pf: obj print tf @200,290
ts: obj t s @320,170
ptsf: obj print tsf @320,200
sig: obj sig~ @500,110
gain: obj *~ 0.05 @500,140
dac: obj dac~ @500,170
ts2: obj t s @420,80
ptsb: obj print tsb @420,110

lb -> met
met -> tbb
tbb:1 -> cnt
cnt -> inc
inc -> cnt:1
cnt -> md
md -> sel
sel:0 -> mfoo:0
sel:1 -> mbar
sel:2 -> ts
mfoo -> sym:1
mbar -> sym:1
tbb:0 -> sym
sym -> tasbf
tasbf:0 -> pa
tasbf:1 -> ps
tasbf:2 -> pb
tasbf:3 -> pf
ts -> ptsf
cnt -> sig
sig -> gain
gain -> dac
gain -> dac:1
tbb -> ts2
ts2 -> ptsb
"""

SEL1 = """\
lb: obj loadbang @20,20
met: obj metro 8 @20,50
tbb: obj t b b @20,80
cnt: obj f @120,80
inc: obj + 1 @160,80
md: obj mod 3 @120,110
sel: obj sel 0 1 @120,140
mfoo: msg symbol foo @120,170
mbar: msg symbol bar @220,170
sym: obj symbol @20,200
sfoo: obj sel foo @20,260
phit: obj print hit @20,290
pmiss: obj print miss @90,290
sbar: obj symbol bar @320,200
mfoo2: msg symbol foo @400,170
tb: obj t b @300,170
psr: obj print sr @320,230
mbar2: msg symbol bar @220,200
s1: obj sel 1 @120,260
pfhit: obj print fhit @120,290
pfmiss: obj print fmiss @190,290
m2: msg 2 @420,230
m0: msg 0 @460,230
sig: obj sig~ @500,110
gain: obj *~ 0.05 @500,140
dac: obj dac~ @500,170
lb -> met
met -> tbb
tbb:1 -> cnt
cnt -> inc
inc -> cnt:1
cnt -> md
md -> sel
sel -> mfoo
sel:1 -> mbar
mfoo -> sym:1
mbar -> sym:1
tbb -> sym
sym -> sfoo
sfoo -> phit
sfoo:1 -> pmiss
sel -> mfoo2
mfoo2 -> sbar
sel:2 -> tb
tb -> sbar
sbar -> sfoo:1
sbar -> psr
sel:1 -> mbar2
mbar2 -> sfoo:1
sel:1 -> m2
sel -> m0
m2 -> s1:1
m0 -> s1:1
md -> s1
s1 -> pfhit
s1:1 -> pfmiss
cnt -> sig
sig -> gain
gain -> dac
gain -> dac:1
"""

# A `text define -k` with its `#A set` record (the final `;` as Pd writes it), read by `text get`.
TGET = """\
lb: obj loadbang @20,20
met: obj metro 7 @20,50
cnt: obj f @120,80
inc: obj + 1 @160,80
md: obj mod 5 @120,110
get: obj text get \\$0-t @120,140
pg: obj print tg @120,200
pt: obj print tt @220,200
def: obj text define -k \\$0-t @400,20
#A set 60 c 1 \\; 62 d 0.5 \\; 64 e 2 \\; 65 f 3 \\;;
sig: obj sig~ @500,110
gain: obj *~ 0.05 @500,140
dac: obj dac~ @500,170
pin: obj r pin @600,20
lb -> met
met -> cnt
cnt -> inc
inc -> md
md -> cnt:1
cnt -> get
get -> pg
get:1 -> pt
cnt -> sig
sig -> gain
gain -> dac
gain -> dac:1
"""

# A table filled at load: an `array` box (its graph) with its `#A` record, read by `array sum` / `array size`.
ALOAD = """\
tab: array p157ta 20 1 @600,20
#A 0 0.1 0.3 0.7 -1.3 2.9 0.01 -0.45 1.7 3.3 0.2 -2.1 0.9 0.05 1.15 -0.75 4.4 0.33 -0.6 1.1 0.07
lb: obj loadbang @20,20
t: obj t b b b b b b b @20,50
sall: obj array sum p157ta @20,110
psall: obj print sall @20,140
s39: obj array sum p157ta 3 9 @120,110
p39: obj print s39 @120,140
s1510: obj array sum p157ta 15 10 @220,110
p1510: obj print s1510 @220,140
s25: obj array sum p157ta 25 @320,110
p25: obj print s25 @320,140
sneg: obj array sum p157ta -4 5 @420,110
pneg: obj print sneg @420,140
size: obj array size p157ta @20,200
psize: obj print size @20,230
s24: obj array sum p157ta 2 4 @120,200
p24: obj print s24 @120,230
sig: obj sig~ @20,300
gain: obj *~ 0.05 @20,330
dac: obj dac~ @20,370
pin: obj r pin @200,300
lb -> t
t:6 -> sall
sall -> psall
t:5 -> s39
s39 -> p39
t:4 -> s1510
s1510 -> p1510
t:3 -> s25
s25 -> p25
t:2 -> sneg
sneg -> pneg
t:1 -> size
size -> psize
t:0 -> s24
s24 -> p24
sall -> sig
sig -> gain
gain -> dac
gain -> dac:1
"""

HVIR = HERE.parent / "patches" / "hvrefused"  # the suite's hvcc-mode refusals (its phvir_* rows)

# Hand-written sub-patch probes: a `[pd inner]` holding an `inlet~`, hvcc's IR box `pd @hv_obj` and an `outlet~`
# (its wires inside, before its `#X restore`); and nested `@hv_obj` boxes, two empty.
HVNESTED = """\
canvas 0 0 450 300 10
o: obj osc~ 220 @10,10
in: sub inner @10,50 {
  i: obj inlet~ @10,10
  h: sub @hv_obj __gt~f 0.5 @10,50 {}
  o2: obj outlet~ @10,90
  i -> h
  h -> o2
}
d: obj dac~ @10,90
o -> in
in -> d
"""

HVTWO = """\
canvas 0 0 450 300 10
lb: obj loadbang @10,10
d: sub @hv_obj __delay @10,50 {
  r: sub @hv_obj random @10,10 {}
}
m: sub @hv_obj __min~i @10,90 {}
lb -> d
"""


class Rebuild(unittest.TestCase):
    def test_committed_probes_byte_for_byte(self):
        for spec, path in ((TSYM, SUITE_PATCHES / "p194a_tsym.pd"), (SEL1, SUITE_PATCHES / "p194g_sel1.pd"),
                           (TGET, SUITE_PATCHES / "p195a_get.pd"),
                           (ALOAD, SUITE_PATCHES / "p157a_load.pd"),
                           (HVNESTED, HVIR / "phvir_nested.pd"), (HVTWO, HVIR / "phvir_two.pd")):
            with self.subTest(probe=path.name):
                self.assertEqual(mkprobe.build(spec), path.read_text())

    def test_data_records(self):
        # Several records on one box, the final `;` optional, an escaped final `\\;` kept, comments between.
        pd = mkprobe.build("a: obj text define -k t\n#A set 1 \\;\n# a comment\n\n#A set 2;\nb: obj print x\n"
                           "a -> b\n")
        self.assertEqual(pd, "#N canvas 0 0 900 700 10;\n#X obj 20 20 text define -k t;\n#A set 1 \\;;\n"
                             "#A set 2;\n#X obj 20 50 print x;\n#X connect 0 0 1 0;\n")

    def test_array(self):
        # Default flags (1: save the contents), no record, the graph counted as one box between two others.
        pd = mkprobe.build("a: obj loadbang\nt: array ptab 4\nb: obj tabread ptab\na -> b\n")
        self.assertEqual(pd, "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n"
                             "#N canvas 0 0 450 300 (subpatch) 0;\n#X array ptab 4 float 1;\n"
                             "#X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 20 50 graph;\n"
                             "#X obj 20 80 tabread ptab;\n#X connect 0 0 2 0;\n")
        # Explicit flags (3: polygon), two records written after the `#X array` line.
        lines = mkprobe.build("t: array q 3 3 @5,6\n#A 0 1 2;\n#A 2 3\n").splitlines()
        self.assertEqual(lines[1:], ["#N canvas 0 0 450 300 (subpatch) 0;", "#X array q 3 float 3;", "#A 0 1 2;",
                                     "#A 2 3;", "#X coords 0 1 3 -1 200 140 1 0 0;", "#X restore 5 6 graph;"])
        # A dollar in the name is written as Pd saves it, `\$0-t` (an escaped one is kept); the box reading it too.
        lines = mkprobe.build("t: array $0-t 4\nr: obj tabread $0-t\nu: array \\$0-u 2\n").splitlines()
        self.assertEqual([lines[2], lines[5], lines[7]],
                         ["#X array \\$0-t 4 float 1;", "#X obj 20 50 tabread \\$0-t;", "#X array \\$0-u 2 float 1;"])
        # A size of 0 or a negative size is written as given.
        lines = mkprobe.build("t: array z 0\nu: array n -3 0\n").splitlines()
        self.assertEqual([lines[2], lines[3], lines[6], lines[7]],
                         ["#X array z 0 float 1;", "#X coords 0 1 0 -1 200 140 1 0 0;",
                          "#X array n -3 float 0;", "#X coords 0 1 -3 -1 200 140 1 0 0;"])


class Layout(unittest.TestCase):
    def test_defaults(self):
        pd = mkprobe.build("canvas 0 0 450 300 12\na: floatatom\nb: msg\nc: symbolatom 10 0 0 0 - - - 0\n"
                           "d: text hello there\na -> b\n")
        self.assertEqual(pd, "#N canvas 0 0 450 300 12;\n#X floatatom 20 20 5 0 0 0 - - - 0;\n#X msg 20 50;\n"
                             "#X symbolatom 20 80 10 0 0 0 - - - 0;\n#X text 20 110 hello there;\n"
                             "#X connect 0 0 1 0;\n")

    def test_columns_and_escapes(self):
        spec = "".join(f"b{k}: obj print p{k}\n" for k in range(21)) + "m: msg \\$1 \\; pin 0 @7,-3\n"
        lines = mkprobe.build(spec).splitlines()
        self.assertEqual(lines[0], "#N canvas 0 0 900 700 10;")
        self.assertEqual(lines[20], "#X obj 20 590 print p19;")
        self.assertEqual(lines[21], "#X obj 220 20 print p20;")
        self.assertEqual(lines[22], "#X msg 7 -3 \\$1 \\; pin 0;")

    def test_ports(self):
        cases = {("obj", "t b b f"): (1, 3), ("obj", "trigger"): (1, 2), ("obj", "sel"): (2, 2),
                 ("obj", "sel 3"): (2, 2), ("obj", "select 1 2 3"): (1, 4), ("obj", "route a"): (2, 2),
                 ("obj", "route a b"): (1, 3), ("obj", "route"): (2, 2), ("obj", "pack 0 0 0"): (3, 1),
                 ("obj", "unpack"): (1, 2), ("obj", "s x"): (1, 0), ("obj", "send"): (2, 0),
                 ("obj", "r pin"): (None, 1), ("obj", "dac~ 1 2 3"): (3, 0), ("obj", "line"): (3, 1),
                 ("obj", "pack f f, f 12"): (2, 1), ("obj", "myabs 1"): (None, None), ("msg", ""): (1, 1),
                 ("text", "a comment"): (0, 0), ("array", "t 10"): (0, 0)}
        for (kind, text), want in cases.items():
            with self.subTest(box=f"{kind} {text}"):
                self.assertEqual(mkprobe.ports(kind, text), want)

    def test_unknown_class_is_not_checked(self):
        self.assertIn("#X connect 0 5 1 7;", mkprobe.build("a: obj myabs\nb: obj otherabs\na:5 -> b:7\n"))

    def test_dollars_written_as_pd_saves_them(self):
        # Pd expands an unescaped `$1` in a saved box at load; mkprobe writes `\$1` (an escaped one is kept).
        pd = mkprobe.build("m: msg foo $1 7\no: obj pack $1 \\$2\nt: text see $0\n"
                           "s: sub p $1-x {}\nr: obj text define -k $0-t\n#A set $1\nm -> o\n")
        self.assertEqual(pd, "#N canvas 0 0 900 700 10;\n#X msg 20 20 foo \\$1 7;\n#X obj 20 50 pack \\$1 \\$2;\n"
                             "#X text 20 80 see \\$0;\n#N canvas 0 22 450 300 p 0;\n#X restore 20 110 pd p \\$1-x;\n"
                             "#X obj 20 140 text define -k \\$0-t;\n#A set $1;\n#X connect 0 0 1 0;\n")
        # `$` not before a digit (a symbol `$x`, a lone `$`) is not Pd's dollar argument and stays.
        self.assertIn("#X msg 20 20 a$x $ b;", mkprobe.build("m: msg a$x $ b\n"))

    def test_separators_written_as_pd_saves_them(self):
        # Pd saves a box's `,` / `;` atom as ` \, ` / ` \; ` (src/m_atom.c); unescaped, `,` would end the record.
        cases = {"msg 1 2, 3 4": "#X msg 20 20 1 2 \\, 3 4;",
                 "msg 1,2 ,3": "#X msg 20 20 1 \\, 2 \\, 3;",
                 "msg ; pd dsp 1": "#X msg 20 20 \\; pd dsp 1;",
                 "msg 5; r 6, 7": "#X msg 20 20 5 \\; r 6 \\, 7;",
                 "msg 1 \\, 2 \\; s 3": "#X msg 20 20 1 \\, 2 \\; s 3;",  # escaped already: kept
                 "msg 1, 2, f 10": "#X msg 20 20 1 \\, 2, f 10;",  # the trailing width stays unescaped
                 "obj expr $f1, $f1*2": "#X obj 20 20 expr $f1 \\, $f1*2;",  # `$f1`: no digit, no escape
                 "obj pack f f, f 12": "#X obj 20 20 pack f f, f 12;",
                 "text one, two; three": "#X text 20 20 one \\, two \\; three;",
                 "floatatom 5 0 0 0 - - - 0": "#X floatatom 20 20 5 0 0 0 - - - 0;"}
        for box, want in cases.items():
            with self.subTest(box=box):
                self.assertEqual(mkprobe.build(f"m: {box}\n").splitlines()[1], want)


# Raw records around boxes: `#N struct`, `#X declare` and `#X f` take no box index, `#X scalar` and a raw `#X obj`
# take one (DESIGN-parser.md section 2.22), so the wires from the message box land on boxes 3 and 4.
RAW = """\
RAW: #N struct pt float x float y;
RAW: #X declare -path abs;
lb: obj loadbang
RAW: #X scalar pt 10 20 \\;
m: msg 5, 6
RAW: #X f 12
rp: raw #X obj 20 200 print rawp;
p: obj print pr
lb -> m
m -> p
m -> rp
"""
RAW_PD = """\
#N canvas 0 0 900 700 10;
#N struct pt float x float y;
#X declare -path abs;
#X obj 20 20 loadbang;
#X scalar pt 10 20 \\;;
#X msg 20 80 5 \\, 6;
#X f 12;
#X obj 20 200 print rawp;
#X obj 20 140 print pr;
#X connect 0 0 2 0;
#X connect 2 0 4 0;
#X connect 2 0 3 0;
"""
COMMA = "lb: obj loadbang\nm: msg 1 2, 3 4\np: obj print pc\nlb -> m\nm -> p\n"


class Raw(unittest.TestCase):
    def test_box_indices(self):
        self.assertEqual(mkprobe.build(RAW), RAW_PD)
        root = mkprobe.parse(RAW)
        self.assertEqual([root.index(k) for k in range(len(root.boxes))], [0, 0, 0, 1, 2, 3, 3, 4])

    def test_raw_in_a_sub_and_its_ports(self):
        # A raw `#X obj ... inlet` is a port of its sub (by x); a raw obj's class gives its ports.
        pd = mkprobe.build("s: sub p {\n  RAW: #X declare -path x\n  i: obj inlet @50,10\n"
                           "  j: raw #X obj 10 10 inlet\n  q: obj print q\n  i -> q\n  j -> q\n}\n"
                           "a: obj f\na -> s:i\na -> s:j\n")
        self.assertIn("#X declare -path x;\n#X obj 50 10 inlet;\n#X obj 10 10 inlet;\n#X obj 20 80 print q;\n"
                      "#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n", pd)
        self.assertTrue(pd.endswith("#X connect 1 0 0 1;\n#X connect 1 0 0 0;\n"), pd)
        self.assertEqual(mkprobe.ports("raw", "#X obj 1 2 t b b f"), (1, 3))
        self.assertEqual(mkprobe.ports("raw", "#X scalar pt 1 2 \\;"), (0, 0))
        self.assertEqual(mkprobe.ports("raw", "#X obj 1 2 myabs"), (None, None))


def pdlang_bin():
    """The debug `pdlang` the quick tier builds before the self-tests ($CARGO_TARGET_DIR/debug/pdlang), or None."""
    t = os.environ.get("CARGO_TARGET_DIR")
    p = Path(t) / "debug" / "pdlang" if t else None
    return p if p and p.is_file() and os.access(p, os.X_OK) else None


def ir_prints(pd_text):
    """pdlang's reading of a probe, by the prints its -O0 libpd-mode IR makes at load: [(print name, [floats])], in
    call order (each `pdlang_host_print` call names its `@pdlang_print_strN` / `@pdlang_print_atomsN` constants)."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("SCRATCH_DIR")) as d:
        pd, ll = Path(d) / "pmkread.pd", Path(d) / "pmkread.ll"
        pd.write_text(pd_text)
        r = subprocess.run([str(pdlang_bin()), "-fcompat=libpd", "-S", "-emit-llvm", "-O0", str(pd), "-o", str(ll)],
                           capture_output=True, text=True)
        if r.returncode:
            raise AssertionError(f"pdlang exit {r.returncode}: {r.stderr}")
        text = ll.read_text()
    strs = dict(re.findall(r'^@pdlang_print_str(\d+) = .*c"([^"]*)\\00"', text, re.M))
    atoms = {k: [float(v) for v in re.findall(r"float ([-+0-9.e]+)", body)]
             for k, body in re.findall(r"^@pdlang_print_atoms(\d+) = (.*)$", text, re.M)}
    calls = re.findall(r"call void @pdlang_host_print\(ptr %\w+, ptr @pdlang_print_str(\d+), i32 \d+, "
                       r"ptr @pdlang_print_atoms(\d+)", text)
    return [(strs[s], atoms[a]) for s, a in calls]


class PdlangReadsIt(unittest.TestCase):
    """mkprobe's output read back by pdlang's own parser (the debug binary; in the image only, where the quick tier
    has built it: a binary built in the image does not run on a host with an older glibc)."""

    def setUp(self):
        if pdlang_bin() is None:
            if os.environ.get("PDLANG_CONTAINER") == "1":
                self.fail("no debug pdlang at $CARGO_TARGET_DIR/debug/pdlang (the quick tier builds it first)")
            self.skipTest("no debug pdlang at $CARGO_TARGET_DIR/debug/pdlang (run in the image after cargo build)")

    def test_comma_box_is_two_messages(self):
        self.assertEqual(ir_prints(mkprobe.build(COMMA)), [("pc", [1.0, 2.0]), ("pc", [3.0, 4.0])])

    def test_raw_records_keep_the_wires_on_their_boxes(self):
        # The message's two messages reach `print pr` (box 4) and the raw `print rawp` (box 3), each in turn.
        self.assertEqual(ir_prints(RAW_PD), [("pr", [5.0]), ("rawp", [5.0]), ("pr", [6.0]), ("rawp", [6.0])])


class Sub(unittest.TestCase):
    def test_layout_and_canvas_line(self):
        # Inner boxes are laid out from 0 in their own canvas; `canvas X Y W H` sets the window; nesting.
        pd = mkprobe.build("a: obj loadbang\ns: sub box 1 2 {\n  canvas 5 6 70 80\n  i: obj inlet\n"
                           "  t: sub deep {\n    j: obj inlet\n    x: obj print d\n    j -> x\n  }\n  i -> t\n}\n"
                           "a -> s\n")
        self.assertEqual(pd, "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#N canvas 5 6 70 80 box 0;\n"
                             "#X obj 20 20 inlet;\n#N canvas 0 22 450 300 deep 0;\n#X obj 20 20 inlet;\n"
                             "#X obj 20 50 print d;\n#X connect 0 0 1 0;\n#X restore 20 50 pd deep;\n"
                             "#X connect 0 0 1 0;\n#X restore 20 50 pd box 1 2;\n#X connect 0 0 1 0;\n")

    PORTS = """\
s: sub p {
  i0: obj inlet @50,10
  i1: obj inlet~ @10,10
  i2: obj inlet @50,40
  o0: obj outlet @30,90
  o1: obj outlet~ @0,90
}
"""

    def test_port_order(self):
        # By x; equal x in reverse file order (`canvas_resortinlets`, src/g_graph.c).
        sub = mkprobe.parse(self.PORTS).boxes[0][7]
        self.assertEqual(mkprobe.port_order(sub, mkprobe.INLET_CLASSES), ["i1", "i2", "i0"])
        self.assertEqual(mkprobe.port_order(sub, mkprobe.OUTLET_CLASSES), ["o1", "o0"])
        self.assertEqual(mkprobe.ports("sub", "p", sub), (3, 2))
        pd = mkprobe.build(self.PORTS + "a: obj f\nb: obj print x\na -> s:i0\na -> s:i2\ns:o0 -> b\ns:1 -> b\n")
        self.assertTrue(pd.endswith("#X connect 1 0 0 2;\n#X connect 1 0 0 1;\n#X connect 0 1 2 0;\n"
                                    "#X connect 0 1 2 0;\n"), pd)

    def test_hv_obj_ports_unchecked(self):
        self.assertIn("#X connect 0 3 1 0;", mkprobe.build("h: sub @hv_obj __foo {}\nb: obj print x\nh:3 -> b\n"))


ERRORS = [
    ("a: obj loadbang\na -> nope\n", "<spec>:2: unknown label `nope`"),
    ("a: obj loadbang\nb: obj print x\na:1 -> b\n", "<spec>:3: `a` (obj loadbang) has 1 outlet(s): no outlet 1"),
    ("a: obj loadbang\nb: obj print x\na -> b:1\n", "<spec>:3: `b` (obj print x) has 1 inlet(s): no inlet 1"),
    ("m: msg 1\ns: obj sel 0 1\nm -> s:1\n", "<spec>:3: `s` (obj sel 0 1) has 1 inlet(s): no inlet 1"),
    ("a: obj f\na: obj f\n", "<spec>:2: duplicate label `a` (first on line 1)"),
    ("a: box f\n", "<spec>:1: unknown box kind `box`"),
    ("a obj f\n", "<spec>:1: not a box"),
    ("a: obj\n", "<spec>:1: `obj` box `a` has no text"),
    ("a: obj f\ncanvas 0 0 10 10 10\n", "<spec>:2: `canvas` must come before the first box"),
    ("#A set 1;\na: obj text define t\n", "<spec>:1: `#A` record before any box"),
    ("a: obj text define t\nb: obj print x\na -> b\n#A set 1;\n",
     "<spec>:4: `#A` record must follow its box line (or that box's `#A` lines)"),
    ("a: msg 1\n#A set 1;\n", "<spec>:2: `#A` record after a `msg` box `a`: only an `obj` box"),
    ("a: obj text define t\n#A ;\n", "<spec>:2: empty `#A` record"),
    ("t: array tab\n", "<spec>:1: `array` box `t`: expected `NAME SIZE [FLAGS]`"),
    ("t: array tab 2.5\n", "<spec>:1: `array` box `t`: expected `NAME SIZE [FLAGS]`"),
    ("t: array tab 4 16\n", "<spec>:1: `array` box `t`: expected `NAME SIZE [FLAGS]`"),
    ("t: array tab 4\nb: obj print x\nt -> b\n", "<spec>:3: `t` (array tab 4) has 0 outlet(s): no outlet 0"),
    # Sub-patch blocks.
    ("s: sub p {\n  a: obj f\n", "<spec>: `sub` block `s` (line 1) is not closed with `}`"),
    ("s: sub p {\n  t: sub q {\n  }\n", "<spec>: `sub` block `s` (line 1) is not closed with `}`"),
    ("a: obj f\n}\n", "<spec>:2: `}` with no open `sub` block"),
    ("s: sub p\n", "<spec>:1: `sub` box `s`: the line ends with `{`"),
    ("s: sub {}\n", "<spec>:1: `sub` box `s` has no NAME"),
    ("a: obj f\ns: sub p {\n  b: obj print x\n  a -> b\n}\n",
     "<spec>:4: `a` is in the top canvas, the wire in sub `s`: a wire never crosses a canvas"),
    ("a: obj f\ns: sub p {\n  b: obj print x\n}\na -> b\n",
     "<spec>:5: `b` is in sub `s`, the wire in the top canvas: a wire never crosses a canvas"),
    ("a: obj f\ns: sub p {\n  i: obj inlet\n}\na -> s:1\n", "<spec>:5: `s` (sub p) has 1 inlet(s): no inlet 1"),
    ("a: obj f\ns: sub p {\n  i: obj inlet\n}\ns -> a\n", "<spec>:5: `s` (sub p) has 0 outlet(s): no outlet 0"),
    ("a: obj f\ns: sub p {\n  i: obj inlet\n}\na -> s:x\n", "<spec>:5: `s` has no inlet box `x`"),
    ("a: obj f\nb: obj f\na -> b:i\n", "<spec>:3: `b` has no inlet box `i`"),
    ("s: sub p {\n  a: obj f\n  canvas 0 0 1 1\n}\n", "<spec>:3: `canvas` must come before the first box of"),
    ("s: sub p {\n  canvas 0 0 1 1 10\n}\n", "<spec>:2: a sub block's `canvas` line is `canvas X Y W H`"),
    ("canvas 0 0 1 1\n", "<spec>:1: `canvas` takes the 5 `#N canvas` fields"),
    ("s: sub p {\n#A set 1\n}\n", "<spec>:2: `#A` record must follow its box line"),
    # Raw records.
    ("RAW: hello\n", "<spec>:1: a raw record is `#X ...`, `#N ...` or `#A ...`"),
    ("RAW: #X\n", "<spec>:1: a raw record is `#X ...`, `#N ...` or `#A ...`"),
    ("RAW: #N canvas 0 0 10 10 x 0;\n", "<spec>:1: a raw `#N canvas`: the spec writes it"),
    ("RAW: #X restore 1 2 pd x\n", "<spec>:1: a raw `#X restore`: the spec writes it"),
    ("RAW: #X connect 0 0 1 0\n", "<spec>:1: a raw `#X connect`: the spec writes it"),
    ("d: raw #X declare -path abs\n", "<spec>:1: raw record `d` takes no box index (`#X declare -path abs`)"),
    ("m: msg 1\nsc: raw #X scalar pt 1 2 \\;\nm -> sc\n",
     "<spec>:3: `sc` (raw #X scalar pt 1 2 \\;) has 0 inlet(s): no inlet 0"),
    ("m: msg 1\nrp: raw #X obj 1 2 print x\nm -> rp:1\n",
     "<spec>:3: `rp` (raw #X obj 1 2 print x) has 1 inlet(s): no inlet 1"),
    ("a: raw #X obj 1 2 f\na: obj f\n", "<spec>:2: duplicate label `a` (first on line 1)"),
    ("RAW: #X obj 1 2 text define t\n#A set 1\n", "<spec>:2: `#A` record must follow its box line"),
]


class Errors(unittest.TestCase):
    def test_errors(self):
        for spec, want in ERRORS:
            with self.subTest(want=want):
                with self.assertRaises(mkprobe.SpecError) as cm:
                    mkprobe.build(spec)
                self.assertTrue(str(cm.exception).startswith(want), str(cm.exception))

    def test_cli(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("SCRATCH_DIR")) as d:
            spec, out = Path(d) / "p.txt", Path(d) / "p.pd"
            spec.write_text("a: obj loadbang\nb: obj print x\na -> b\n")
            r = subprocess.run([sys.executable, str(HERE / "mkprobe.py"), str(spec), "-o", str(out)],
                               capture_output=True, text=True)
            self.assertEqual((r.returncode, r.stderr), (0, ""))
            self.assertEqual(out.read_text(), "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n"
                                              "#X obj 20 50 print x;\n#X connect 0 0 1 0;\n")
            bad = Path(d) / "bad.txt"
            bad.write_text("a: obj loadbang\na -> b\n")
            r = subprocess.run([sys.executable, str(HERE / "mkprobe.py"), str(bad), "-o", str(Path(d) / "q.pd")],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 1)
            self.assertEqual(r.stderr, f"mkprobe: {bad}:2: unknown label `b`\n")
            self.assertFalse((Path(d) / "q.pd").exists())


if __name__ == "__main__":
    unittest.main()
