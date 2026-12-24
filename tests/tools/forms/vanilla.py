#!/usr/bin/env python3
"""The inventory of vanilla Pd 0.56-5's built-in objects, with hvcc's support
and pdlang's result per mode (docs/FORMS.md, section "Vanilla Pd 0.56-5 objects"; crates/pdlang-front/data/vanilla-0.56-5.tsv).

Vanilla Pd is the authority: tests/tools/forms/pd_classes.c, linked against the image's /opt/libpd/lib/libpd.a (libpd
0.16.1 = Pd 0.56-5, pure-data f009fd8d), lists every creator of pd_objectmaker after libpd_init() and creates each box
(no arguments) in an opened empty canvas, one process per box, reporting its Pd class and its inlets / outlets
(signal or control, obj_issignalinlet / obj_issignaloutlet). The subcommand forms of the boxes Pd dispatches by their
first argument (`list`, `text`, `array`, `scalar`, `file`; SUBCOMMANDS below, from the dispatchers in Pd's source)
are rows of their own, each created the same way. A scan of `class_new` / `class_addcreator` in Pd's source (the
archive of f009fd8d, --pdsrc) is only a cross-check: a name it finds that Pd does not create is a row with `pd` =
`not created` and Pd's own message.

Each row gets one live probe (an idle [r pin] feeds every control inlet, a [sig~ 1] every signal inlet; every
signal outlet goes to [dac~]'s left inlet, every control outlet to a [print]; a [sig~ 1] -> [*~ 0] carrier into
[dac~]'s right inlet), compiled by
`pdlang -fcompat=<hvcc|libpd|pdlang> -c`: `lowered` (exit 0), `unknown` (the first error is pdlang's unknown-class
error), `refused: <the first error line>`, or `error: <crash / timeout>`.

A second probe per created row is the args probe (args_probe()): the box with
typical constant creation arguments (ARGS), every signal inlet fed by [sig~ 1], no control inlet connected except a
[loadbang] bang into the left inlet of a control box (no signal port, a name without `~`), every outlet observed as in
the first probe, plus
the partner a box needs (PARTNERS: a delwrite~ / delread~, s~, throw~ / catch~, table or text define) and, for the
boxes that only exist inside a patch (WRAPPED: inlet, inlet~, outlet, outlet~, pd), a subpatch around them. Its ports
are what Pd reports when it opens the probe (pd_classes --open). A mode that does not lower it on the static loadbang
schedule compiles it again with an idle [r pin] -> [print p145q] added (the run-time queue route); `lowered: on the
run-time queue route only` when only that lowers. `class gap` = libpd mode lowers the row under neither probe.

  vanilla.py --build --pdsrc DIR --pdlang BIN --scratch DIR [--raw DIR]   measure everything, write the tsv and
                                                                          the suite rows (below)
  vanilla.py --rows --pdlang BIN --scratch DIR                            re-measure (no Pd source), write the
                                                                          suite rows; exit 1 on any difference
                                                                          from the tsv
  vanilla.py --render                                                     write the docs/FORMS.md section
  vanilla.py --render-check                                               write nothing; exit 1 when the
                                                                          docs/FORMS.md section is stale (quick)
--build and --rows run inside the build image (ci/container.sh run ...): they need gcc and /opt/libpd. Nothing gates
the measurement itself: the suite's rows (tests/cases/vanilla.mk) hold pdlang's results per mode, tests/tools/validate.py
holds them to the tsv and to docs/VANILLA-SCOPE.md's tables, and the Pd columns depend on the image's libpd alone (an
image bump runs --rows, ci/README.md).

The suite rows (tests/README.md "Vanilla Pd's boxes"): each probe is a patch of tests/patches/vanilla/, named from its
box (slug(): `pvan_<slug>`, the args probe `pvan_<slug>_a`, the queue probe `pvan_<slug>_q`), with one row per mode in
tests/cases/vanilla.mk whose one check is the probe's result: `compiles` for `lowered`, `refused '<the first error's
whole message>'` for `refused` (the message from a `-fdiagnostics-format=json` compile, not the tsv cell, which
classify() cuts), `refused 'unknown object class'` for `unknown`. An args cell lowered on the run-time queue route
only is an args row `refused` (the static schedule's refusal) and a `_q` row `compiles`; every other refused args cell
also gets its `_q` row, `refused`. Each refused row's tests/deviations.tsv line is written here too, between the
DEV_BEGIN and DEV_END lines (suite_reason()). tests/tools/validate.py holds the rows to the tsv's cells. What the
row file and the block held before is kept where it still holds (keep_old): a `refused` pin the new first error still
contains (and that still starts its cell), and the deviations line (a hand-written reason and reference) of a row
refused before and now, of the same kind; so a measurement that changes nothing writes nothing.
`python3 tests/tools/forms/test_vanilla.py` self-tests these keep rules (no Pd, no pdlang).
"""
import argparse
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
TSV = ROOT / "crates/pdlang-front/data/vanilla-0.56-5.tsv"
FORMS = ROOT / "docs" / "FORMS.md"
SCOPE = ROOT / "docs" / "VANILLA-SCOPE.md"
PD_C = HERE / "pd_classes.c"
SUITE = ROOT / "tests"
SUITE_MK = SUITE / "cases" / "vanilla.mk"
SUITE_DIR = SUITE / "patches" / "vanilla"
DEVIATIONS = SUITE / "deviations.tsv"
DEV_BEGIN = "# cases/vanilla.mk's refused rows: written by tests/tools/forms/vanilla.py --rows / --build, never by hand"
DEV_END = "# end of cases/vanilla.mk's refused rows"
LIBPD = Path(os.environ.get("PDLANG_LIBPD", "/opt/libpd"))
PD_COMMIT = "f009fd8d7b537e209e09898d487fdf1bf547da2b"
PD_ARCHIVE = f"https://github.com/pure-data/pure-data/archive/{PD_COMMIT}.tar.gz"
PD_SHA256 = "29ad07f1f13dd199e2ebcd3c486dca4c496e4874dd856c925dc3891e11e58267"
MODES = ("hvcc", "libpd", "pdlang")
TIMEOUT = 60

# The boxes Pd 0.56-5 dispatches by their first argument, and the subcommands each dispatcher knows: list_new
# (src/x_list.c), text_new (src/x_text.c), arrayobj_new (src/x_array.c), scalarobj_new (src/x_scalar.c), file_new
# (src/x_file.c). `d` is the dispatchers' short form of `define`.
SUBCOMMANDS = {
    "list": ["append", "prepend", "split", "trim", "length", "fromsymbol", "tosymbol", "store"],
    "text": ["define", "d", "get", "set", "insert", "delete", "size", "tolist", "fromlist", "search", "sequence"],
    "array": ["define", "d", "size", "sum", "get", "set", "quantile", "random", "max", "min"],
    "scalar": ["define", "d"],
    "file": ["define", "handle", "which", "patchpath", "glob", "stat", "size", "isfile", "isdirectory", "mkdir",
             "delete", "copy", "move", "cwd", "split", "join", "splitext", "splitname", "isabsolute", "normalize"],
    "snake~": ["in", "out"],  # snake_tilde_new (src/d_misc.c)
}
# Creators that share a Pd class and its ports with another name but are not aliases (Pd's source):
VARIANTS = {
    "drawcurve": "drawpolygon: curve_new (src/g_template.c) reads the box name for its closed / bezier flags",
    "filledpolygon": "drawpolygon: curve_new (src/g_template.c) reads the box name for its closed / bezier flags",
    "filledcurve": "drawpolygon: curve_new (src/g_template.c) reads the box name for its closed / bezier flags",
    "vradio": "hradio: radio_donew (src/g_radio.c) makes a box whose name starts with 'v' vertical",
    "hdl": "hradio: dial_new (src/g_radio.c) is radio_donew with the old (compat) output",
    "vdl": "hradio: dial_new (src/g_radio.c), vertical, with the old (compat) output",
    "vsl": "hsl: slider_new (src/g_slider.c) makes a box whose name starts with 'v' vertical",
    "vslider": "hsl: slider_new (src/g_slider.c) makes a box whose name starts with 'v' vertical",
    "template": "struct: gtemplate_new_old (src/g_template.c), the old argument form",
    "switch~": "block~: switch_new (src/d_ugen.c) also switches DSP on and off",
}
# Creators that are not user boxes.
INTERNAL = {"libpd_receive": "libpd's own receiver (src/x_libpdreceive.c, made by libpd_bind), not a user box"}
GUI_FILES = {"g_bang.c", "g_toggle.c", "g_numbox.c", "g_slider.c", "g_radio.c", "g_vumeter.c", "g_mycanvas.c"}
STRUCT_FILES = {"g_template.c", "g_traversal.c", "x_scalar.c"}

COLS = ["name", "pd", "alias of", "kind", "pd class", "pd source", "inlets", "outlets", "inlet kinds",
        "outlet kinds", "hvcc", "hvcc mode", "libpd mode", "pdlang mode", "note",
        "args box", "args hvcc mode", "args libpd mode", "args pdlang mode", "class gap"]
PD_COLS = ["pd", "pd class", "inlets", "outlets", "inlet kinds", "outlet kinds"]
MODE_COLS = [f"{m} mode" for m in MODES]
ARGS_COLS = [f"args {m} mode" for m in MODES]
QUEUE_LOWERED = "lowered: on the run-time queue route only (the probe plus an idle [r pin] -> [print p145q])"

# ---- the args probe ----------------------------------------------------------------------------------------------
# Typical constant creation arguments per row (a row not listed is created bare, as in the first probe). Every name
# a probe uses starts with p145 (AGENTS.md: never an object name). `\$` is Pd's saved form of a `$` in a box.
_BINOPS = ["+", "-", "*", "/", "pow", "max", "min", "log", "==", "!=", ">", "<", ">=", "<=", "&", "&&", "|", "||",
           "<<", ">>", "%", "mod", "div", "atan2"]
ARGS = {**{op: f"{op} 1" for op in _BINOPS}, **{
    "osc~": "osc~ 440", "phasor~": "phasor~ 440", "lop~": "lop~ 1000", "hip~": "hip~ 10", "bp~": "bp~ 1000 5",
    "vcf~": "vcf~ 1", "env~": "env~ 1024", "threshold~": "threshold~ 0.5 10 0.1 10", "dac~": "dac~ 1 2",
    "adc~": "adc~ 1 2", "sig~": "sig~ 1", "biquad~": "biquad~ 0 0 1 0 0", "rpole~": "rpole~ 0.9",
    "rzero~": "rzero~ 0.9", "rzero_rev~": "rzero_rev~ 0.9", "cpole~": "cpole~ 0.9 0", "czero~": "czero~ 0.9 0",
    "czero_rev~": "czero_rev~ 0.9 0", "+~": "+~ 1", "-~": "-~ 1", "*~": "*~ 0.5", "/~": "/~ 2", "max~": "max~ 0",
    "min~": "min~ 0", "log~": "log~ 2", "pow~": "pow~ 2", "clip~": "clip~ -1 1",
    "delwrite~": "delwrite~ p145d 100", "delread~": "delread~ p145d 10", "delread4~": "delread4~ p145d",
    "vd~": "vd~ p145d", "send~": "send~ p145s", "s~": "s~ p145s", "receive~": "receive~ p145s", "r~": "r~ p145s",
    "catch~": "catch~ p145c", "throw~": "throw~ p145c", "tabwrite~": "tabwrite~ p145t", "tabplay~": "tabplay~ p145t",
    "tabread~": "tabread~ p145t", "tabread4~": "tabread4~ p145t", "tabsend~": "tabsend~ p145t",
    "tabreceive~": "tabreceive~ p145t", "tabosc4~": "tabosc4~ p145t", "tabread": "tabread p145t",
    "tabread4": "tabread4 p145t", "tabwrite": "tabwrite p145t", "table": "table p145t 64",
    "expr": "expr \\$f1+1", "expr~": "expr~ \\$v1+1", "fexpr~": "fexpr~ \\$x1[-1]+1",
    "block~": "block~ 64", "switch~": "switch~ 64", "print~": "print~ p145p", "print": "print p145p",
    "lrshift~": "lrshift~ 1",
    "int": "int 0", "i": "i 0", "f": "f 0", "float": "float 0", "select": "select 1", "sel": "sel 1",
    "route": "route 1", "pack": "pack f f", "unpack": "unpack f f", "trigger": "trigger b f", "t": "t b f",
    "spigot": "spigot 1", "moses": "moses 0.5", "change": "change 0", "swap": "swap 1", "fswap": "fswap 1",
    "delay": "delay 100", "del": "del 100", "metro": "metro 100", "line": "line 0 10", "pipe": "pipe 100",
    "random": "random 10", "value": "value p145v", "v": "v p145v", "send": "send p145r", "s": "s p145r",
    "receive": "receive p145r", "r": "r p145r", "makefilename": "makefilename p145%d", "clip": "clip 0 1",
    "makenote": "makenote 64 100", "poly": "poly 4", "namecanvas": "namecanvas p145n",
    "list append": "list append 1", "list prepend": "list prepend 1", "list split": "list split 1",
    "list store": "list store 1", "array define": "array define p145a 64", "array d": "array d p145a 64",
    "text define": "text define p145x", "text d": "text d p145x",
    # the GUI boxes as Pd 0.56 saves them (the commonest forms in the OWL library)
    "tgl": "tgl 19 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000 0 1",
    "hsl": "hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #c4c4fc #000000 #000000 0 1",
    "vsl": "vsl 15 128 0 1 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1",
    "nbx": "nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256",
    "bng": "bng 19 250 50 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000",
    "hradio": "hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
    "vradio": "vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0"}}
# An alias of a GUI class is created by its target's `_new` from the same arguments (Pd's class_addcreator): its args
# probe is the target's record under the alias's name. `hdl` / `vdl` (dial_new = radio_donew) read the radio's.
for _alias, _target in (("toggle", "tgl"), ("hslider", "hsl"), ("vslider", "vsl"), ("my_numbox", "nbx"),
                        ("rdb", "hradio"), ("radiobut", "hradio"), ("radiobutton", "hradio"), ("hdl", "hradio"),
                        ("vdl", "vradio")):
    ARGS[_alias] = _alias + ARGS[_target][len(_target):]
for _s in ("size", "sum", "get", "set", "quantile", "random", "max", "min"):
    ARGS[f"array {_s}"] = f"array {_s} p145t"
for _s in ("get", "set", "insert", "delete", "size", "tolist", "fromlist", "search", "sequence"):
    ARGS[f"text {_s}"] = f"text {_s} p145x"
# Partners: (box text, feed its signal inlet 0 from [sig~ 1], its signal outlet 0 into [dac~])
_TABLE = [("table p145t 64", False, False)]
PARTNERS = {
    **{n: [("delwrite~ p145d 100", True, False)] for n in ("delread~", "delread4~", "vd~")},
    **{n: [("s~ p145s", True, False)] for n in ("r~", "receive~")},
    "catch~": [("throw~ p145c", True, False)], "throw~": [("catch~ p145c", False, True)],
    "delwrite~": [("delread~ p145d 10", False, True)],
    **{n: _TABLE for n in ("tabwrite~", "tabplay~", "tabread~", "tabread4~", "tabsend~", "tabreceive~", "tabosc4~",
                          "tabread", "tabread4", "tabwrite")},
    **{f"array {s}": _TABLE for s in ("size", "sum", "get", "set", "quantile", "random", "max", "min")},
    **{f"text {s}": [("text define p145x", False, False)]
       for s in ("get", "set", "insert", "delete", "size", "tolist", "fromlist", "search", "sequence")},
}
# Control boxes whose left inlet has no bang method (Pd answers a bang with an error post, src/m_class.c
# pd_defaultbang): the args probe's [loadbang] reaches them through a message box holding this text instead.
# `text get` has only a float method (src/x_text.c:2237); `text search`'s list method posts for fewer atoms than keys
# (x_text.c:1315-1319). `poly` has only a float method (x_midi.c:1143), a bang is `no method for 'bang'`.
FEED = {"text get": "0", "text search": "0", "poly": "60"}
# Boxes that only exist inside a patch: a subpatch [pd p145w] holding them (its ports are the probed box's).
_SIGWRAP = ["#N canvas 0 0 300 200 p145w 0;", "#X obj 10 10 inlet~;", "#X obj 10 50 *~ 1;", "#X obj 10 100 outlet~;",
            "#X connect 0 0 1 0;", "#X connect 1 0 2 0;", "#X restore 200 150 pd p145w;"]
_CTLWRAP = ["#N canvas 0 0 300 200 p145w 0;", "#X obj 10 10 inlet;", "#X obj 10 100 outlet;",
            "#X connect 0 0 1 0;", "#X restore 200 150 pd p145w;"]
_SIGLABEL = "pd p145w [inlet~ -> *~ 1 -> outlet~]"
# `page` is an alias of `pd` (src/g_canvas.c, subcanvas_new): the same subpatch, closed by `#X restore ... page`.
_PAGEWRAP = _SIGWRAP[:-1] + ["#X restore 200 150 page p145w;"]
WRAPPED = {"inlet~": (_SIGWRAP, _SIGLABEL), "outlet~": (_SIGWRAP, _SIGLABEL), "pd": (_SIGWRAP, _SIGLABEL),
           "page": (_PAGEWRAP, "page p145w [inlet~ -> *~ 1 -> outlet~]"),
           "inlet": (_CTLWRAP, "pd p145w [inlet -> outlet]"), "outlet": (_CTLWRAP, "pd p145w [inlet -> outlet]")}
BEGIN = "<!-- vanilla-0.56-5 begin: generated by tests/tools/forms/vanilla.py --render; do not edit -->"
END = "<!-- vanilla-0.56-5 end -->"


def sh(cmd, timeout=TIMEOUT, cwd=None):
    """Run cmd -> (rc or None on a timeout, stdout, stderr). cwd: a scratch dir, so a core file never lands in the
    tree."""
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, errors="replace", cwd=cwd)
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return None, "", ""


# ---- vanilla Pd ---------------------------------------------------------------------------------------------------
def build_driver(work: Path) -> Path:
    work.mkdir(parents=True, exist_ok=True)
    exe = work / "pd_classes"
    rc, _, err = sh(["gcc", "-O1", "-Wall", "-Werror", "-I", str(LIBPD / "include" / "libpd"), "-o", str(exe),
                     str(PD_C), str(LIBPD / "lib" / "libpd.a"), "-lm", "-lpthread", "-ldl"], timeout=300)
    if rc != 0:
        raise SystemExit(f"vanilla: pd_classes.c build failed (rc={rc}):\n{err[-2000:]}")
    (work / "p144_empty.pd").write_text("#N canvas 0 0 450 300 10;\n")
    return exe


def pd_list(exe: Path):
    """-> (creator names in table order, the slot creators, the raw output)."""
    rc, out, err = sh([str(exe), "--list"])
    if rc != 0:
        raise SystemExit(f"vanilla: pd_classes --list failed (rc={rc}): {err[-500:]}")
    table, slots, count = [], [], None
    for ln in out.splitlines():
        f = ln.split("\t")
        if f[0] == "maker":
            table.append(f[1])
        elif f[0] == "makers":
            count = int(f[1])
        elif f[0] == "slot":
            slots.append(f[1])
    if count != len(table):
        raise SystemExit(f"vanilla: pd_classes --list reported {count} makers but printed {len(table)}")
    return table, slots, out


def pd_create(exe: Path, work: Path, atoms):
    """Create one box -> dict of the PD_COLS plus `msgs` (Pd's console lines) and `raw`."""
    rc, out, err = sh([str(exe), "--create", str(work)] + list(atoms), cwd=work)
    msgs = [ln.split("\t", 1)[1] for ln in out.splitlines() if ln.startswith("pdmsg\t")]
    res = [ln for ln in out.splitlines() if ln.startswith("result\t")]
    raw = f"$ pd_classes --create {' '.join(atoms)}  (rc={rc})\n{out}{err}"
    if rc != 0 or not res:
        return {"pd": f"error: rc={rc}", "pd class": "", "inlets": "0", "outlets": "0", "inlet kinds": "",
                "outlet kinds": "", "msgs": msgs + [err.strip()[-200:]], "raw": raw}
    f = res[0].split("\t")
    kv = dict(x.split("=", 1) for x in f[2:])
    created = f[1] == "created"
    return {"pd": "created" if created else "not created", "pd class": kv["class"] if created else "",
            "inlets": kv["in"] if created else "0", "outlets": kv["out"] if created else "0",
            "inlet kinds": kv["sigin"] if created else "", "outlet kinds": kv["sigout"] if created else "",
            "msgs": msgs, "raw": raw}


def pd_open(exe: Path, work: Path, fname: str, index: int):
    """Open work/fname in Pd -> the PD_COLS of top-level object `index` (pd_classes --open), plus msgs and raw."""
    rc, out, err = sh([str(exe), "--open", str(work), fname, str(index)], cwd=work)
    msgs = [ln.split("\t", 1)[1] for ln in out.splitlines() if ln.startswith("pdmsg\t")]
    res = [ln for ln in out.splitlines() if ln.startswith("result\t")]
    raw = f"$ pd_classes --open {fname} {index}  (rc={rc})\n{out}{err}"
    if rc != 0 or not res or res[0].split("\t")[1] not in ("created", "notcreated"):
        return {"pd": f"error: rc={rc}", "inlet kinds": "", "outlet kinds": "", "msgs": msgs, "raw": raw}
    f = res[0].split("\t")
    kv = dict(x.split("=", 1) for x in f[2:])
    return {"pd": "created" if f[1] == "created" else "not created", "inlet kinds": kv["sigin"],
            "outlet kinds": kv["sigout"], "msgs": msgs, "raw": raw}


# ---- Pd's source (cross-check only) ---------------------------------------------------------------------------------
SYM = r'(?:gensym\(\s*"([^"]+)"\s*\)|&s_(\w+))'
RX_NEW = re.compile(r'\bclass_new\(\s*' + SYM + r'\s*,\s*([^,]+?)\s*,')
RX_CREATOR = re.compile(r'\bclass_addcreator\(\s*(?:\([^)]*\)\s*)?\w+\s*,\s*' + SYM)
RX_FILENEW = re.compile(r'\bfile_class_new\(\s*"([^"]+)"')


def scan_source(pdsrc: Path):
    """-> {name: (relative file, 'creator' | 'class only')} from class_new / class_addcreator / file_class_new."""
    found = {}
    files = sorted(pdsrc.glob("src/*.c")) + sorted(pdsrc.glob("extra/**/*.c"))
    for f in files:
        rel = str(f.relative_to(pdsrc))
        text = re.sub(r"\s+", " ", f.read_text(errors="replace"))
        for m in RX_NEW.finditer(text):
            name = m.group(1) or m.group(2)
            maker = m.group(3).strip()
            kind = "class only" if maker in ("0", "NULL", "(t_newmethod)0") else "creator"
            if found.get(name, (None, "class only"))[1] == "class only":
                found[name] = (rel, kind)
        for m in RX_CREATOR.finditer(text):
            found[m.group(1) or m.group(2)] = (rel, "creator")
        for m in RX_FILENEW.finditer(text):
            found[m.group(1)] = (rel, "creator")
    return found


# ---- hvcc ------------------------------------------------------------------------------------------------------------
def _dict_keys(text, var):
    m = re.search(var + r"\s*=\s*\{(.*?)\n\s*\}", text, re.S)
    return set(re.findall(r'"([^"]+)"\s*:', m.group(1))) if m else set()


def hvcc_names():
    """The box names hvcc's pd2hv parses (PdParser: __PD_CLASSES, PdBinopObject's dicts, the libs/ abstractions)
    plus block~, which pd2hv accepts and ignores."""
    src = os.environ.get("PDLANG_HVCC_SRC") or sys.exit("vanilla.py: set PDLANG_HVCC_SRC (the hvcc checkout)")
    pd2hv = Path(src) / "hvcc" / "interpreters" / "pd2hv"
    names = _dict_keys((pd2hv / "PdParser.py").read_text(), "__PD_CLASSES")
    binop = (pd2hv / "PdBinopObject.py").read_text()
    names |= _dict_keys(binop, "__PD_HEAVY_DICT_PD") | _dict_keys(binop, "__PD_HEAVY_DICT_CYCLONE")
    libs = pd2hv / "libs"
    for d, ext in (("pd", ".pd"), ("heavy", ".pd"), ("pd_converted", ".hv.json"), ("heavy_converted", ".hv.json")):
        names |= {p.name[: -len(ext)] for p in (libs / d).glob("*" + ext)}
    names |= {p.stem for p in libs.glob("*.pd")}
    if not names:
        raise SystemExit(f"vanilla: no hvcc object found under {pd2hv}")
    return names | {"block~"}


# ---- probes and pdlang -----------------------------------------------------------------------------------------------
def probe_text(box, inl, outl):
    """box = the box text; inl / outl = one 's' / 'c' per inlet / outlet, as Pd reported them."""
    ls = ["#N canvas 0 0 600 400 10;", "#X obj 10 10 r pin;", "#X obj 100 10 sig~ 1;", "#X obj 100 40 *~ 0;",
          "#X obj 10 360 dac~;", f"#X obj 200 150 {box};"]
    # objects: 0 [r pin], 1 [sig~ 1], 2 [*~ 0], 3 [dac~], 4 the box, 5... the prints
    conns = ["#X connect 1 0 2 0;", "#X connect 2 0 3 1;"]  # the carrier into dac~'s right inlet
    for i, k in enumerate(inl):
        conns.append(f"#X connect {1 if k == 's' else 0} 0 4 {i};")
    n = 5
    for j, k in enumerate(outl):
        if k == "s":
            conns.append(f"#X connect 4 {j} 3 0;")
        else:
            ls.append(f"#X obj {10 + 60 * j} 300 print P{j};")
            conns.append(f"#X connect 4 {j} {n} 0;")
            n += 1
    return "\n".join(ls + conns) + "\n"


def args_box(name):
    """-> (the patch lines of the args probe's box: one top-level object, its label for the tsv, its partners)."""
    if name in WRAPPED:
        lines, label = WRAPPED[name]
        return list(lines), label, []
    text = ARGS.get(name, name)
    return [f"#X obj 200 150 {text};"], text, PARTNERS.get(name, [])


def args_probe_text(lines, partners, inl, outl, first, queue=False, inmsg=None):
    """The args probe: lines = the box (top-level object 4); inl / outl = its ports as Pd reports them in the probe;
    first = the box's first word. Objects: 0 [sig~ 1], 1 [*~ 0], 2 [dac~], 3 [loadbang], 4 the box, 5... the
    partners, then one [print] per control outlet. The [loadbang] bangs the left inlet of a control box (no signal
    inlet, no signal outlet, a name without `~`), which nothing else reaches; a signal box gets no control input.
    inmsg = a message (FEED) the [loadbang] sends the box instead, through a message box after the prints.
    queue=True appends an idle [r pin] -> [print p145q], which puts the patch on the run-time queue route (AGENTS.md)
    instead of the static loadbang schedule."""
    ls = ["#N canvas 0 0 600 400 10;", "#X obj 100 10 sig~ 1;", "#X obj 100 40 *~ 0;", "#X obj 10 360 dac~;",
          "#X obj 10 10 loadbang;"] + list(lines)
    conns = ["#X connect 0 0 1 0;", "#X connect 1 0 2 1;"]
    bang_in = inl and "s" not in inl + outl and not first.endswith("~")
    if bang_in and inmsg is None:
        conns.append("#X connect 3 0 4 0;")
    for i, k in enumerate(inl):
        if k == "s":
            conns.append(f"#X connect 0 0 4 {i};")
    n = 5
    for text, feed, todac in partners:
        ls.append(f"#X obj {300 + 80 * (n - 5)} 100 {text};")
        if feed:
            conns.append(f"#X connect 0 0 {n} 0;")
        if todac:
            conns.append(f"#X connect {n} 0 2 0;")
        n += 1
    for j, k in enumerate(outl):
        if k == "s":
            conns.append(f"#X connect 4 {j} 2 0;")
        else:
            ls.append(f"#X obj {10 + 60 * j} 300 print p145o{j};")
            conns.append(f"#X connect 4 {j} {n} 0;")
            n += 1
    if bang_in and inmsg is not None:
        ls.append(f"#X msg 10 40 {inmsg};")
        conns += [f"#X connect 3 0 {n} 0;", f"#X connect {n} 0 4 0;"]
        n += 1
    if queue:
        ls += ["#X obj 400 10 r pin;", "#X obj 400 40 print p145q;"]
        conns.append(f"#X connect {n} 0 {n + 1} 0;")
    return "\n".join(ls + conns) + "\n"


def classify(rc, out, err, probe_dir):
    txt = (err + out).replace(str(probe_dir) + "/", "")
    if rc is None:
        return f"error: timeout after {TIMEOUT} s"
    if rc == 0:
        return "lowered"
    if "panicked at" in txt or rc < 0 or rc >= 100:
        first = next((ln for ln in txt.splitlines() if "panicked at" in ln), "")
        return f"error: rc={rc} {first.strip()}"[:200]
    errs = [ln for ln in txt.splitlines() if "error: " in ln]
    if not errs:
        return f"error: rc={rc} without a diagnostic"
    first = errs[0].split("error: ", 1)[1].strip()
    # The error's code (` [<code>]`, docs/DIAGNOSTICS.md) is not part of its message; a warning's `[-W...]` flag is.
    first = re.sub(r" \[[a-z0-9][a-z0-9-]*\]$", "", first)
    if first.startswith("unknown object class"):
        return "unknown"
    return ("refused: " + first.replace("\t", " ").replace("|", "/"))[:200]


# A probe box with no port has no connection: the driver would drop it (with a warning) when its class is not lowered.
# These make that drop the refusal it is, so a dropped box never counts as `lowered` (an unknown class keeps its
# `unknown object class` error text, so it stays `unknown`).
DROP_AS_ERROR = ["-Werror=dropped-box", "-Werror=dropped-unknown-class"]


def first_error(bin_, mode, probe: Path, outdir: Path, text_err):
    """The first error's whole message, from the same compile with `-fdiagnostics-format=json` (the text form cuts a
    long one into `note:` lines), ended by the ` [-Werror,-W<name>]` the text form `text_err` gives it when -Werror
    made a warning that error; None when the JSON holds no error (a crash, a command-line error)."""
    o = outdir / f"{probe.stem}.{mode}.json.o"
    _, _, err = sh([bin_, f"-fcompat={mode}", *DROP_AS_ERROR, "--host-receive-all", "-fdiagnostics-format=json", "-c",
                    probe.name, "-o", str(o)], cwd=probe.parent)
    if o.exists():
        o.unlink()
    for ln in err.splitlines():
        if not ln.startswith("["):
            continue
        try:
            diags = json.loads(ln)
        except ValueError:
            continue
        for d in diags:
            if d.get("severity") == "error":
                flag = f" [-Werror,-W{d.get('code')}]"
                return d["message"] + (flag if flag.strip() in text_err else "")
    return None


def run_pdlang(bin_, probe: Path, outdir: Path):
    """-> ({"<mode> mode": result}, raw text, {mode: the first error's whole message, for a `refused` result, which
    the suite rows need})."""
    res = {}
    raw = []
    texts = {}
    for mode in MODES:
        o = outdir / f"{probe.stem}.{mode}.o"
        # run from the probe dir with a bare file name: the driver wraps a diagnostic at 200 characters including
        # its `<file>:line:col:` prefix, so the first line's text must not depend on the scratch path
        # `--host-receive-all`: a probe feeds its box from a plain `[r ...]`, which the host must be able to reach
        rc, out, err = sh([bin_, f"-fcompat={mode}", *DROP_AS_ERROR, "--host-receive-all", "-c", probe.name, "-o", str(o)],
                          cwd=probe.parent)
        res[f"{mode} mode"] = classify(rc, out, err, probe.parent)
        if res[f"{mode} mode"].startswith("refused: "):
            texts[mode] = first_error(bin_, mode, probe, outdir, err)
        raw.append(f"$ pdlang -fcompat={mode} -c {probe.name}  (rc={rc})\n" + "".join(
            (err + out).splitlines(True)[:4]).replace(str(probe.parent) + "/", ""))
        if o.exists():
            o.unlink()
    return res, "".join(raw), texts


# ---- the rows ----------------------------------------------------------------------------------------------------------
def candidate_boxes(table, slots):
    """-> [(box text, origin)] in a fixed order: single-word creators, slot creators, subcommand forms."""
    boxes = [(n, "maker") for n in table if " " not in n]
    boxes += [(n, "slot") for n in slots]
    for parent in sorted(SUBCOMMANDS):
        boxes += [(f"{parent} {s}", "subcommand") for s in SUBCOMMANDS[parent]]
    return boxes


def measure(exe, work, bin_, boxes, jobs):
    probes = work / "probes"
    probes.mkdir(parents=True, exist_ok=True)
    objs = work / "objs"
    objs.mkdir(exist_ok=True)

    def one(i_box):
        """-> the row's PD_COLS, MODE_COLS, ARGS_COLS and `args box`, plus `raw`, and the suite's inputs: `probes`
        {"box" | "args" | "q": the probe's text} and `texts` {(probe, mode): the first error's whole message} of the
        probes made, `q` the queue probe's results."""
        i, box = i_box
        r = pd_create(exe, work, box.split())
        probe = probes / f"p144_{i:03d}.pd"
        r["probes"] = {"box": probe_text(box, r["inlet kinds"], r["outlet kinds"])}
        probe.write_text(r["probes"]["box"])
        m, raw, texts = run_pdlang(bin_, probe, objs)
        r.update(m)
        r["raw"] += raw
        r["texts"] = {("box", k): v for k, v in texts.items()}
        r["q"] = {}
        r.update({c: "" for c in ARGS_COLS + ["args box"]})
        if r["pd"] == "created":
            lines, label, partners = args_box(box)
            r["args box"] = label
            skel = f"p145_{i:03d}_box.pd"
            (probes / skel).write_text("#N canvas 0 0 600 400 10;\n" + "\n".join(lines) + "\n")
            a = pd_open(exe, probes, skel, 0)
            r["raw"] += a["raw"]
            if a["pd"] != "created":
                why = " / ".join(x for x in a["msgs"] if x)[:120].replace("\t", " ").replace("|", "/")
                r.update({c: f"error: Pd does not create the args box ({a['pd']}): {why}" for c in ARGS_COLS})
            else:
                first = box.split()[0]
                aprobe = probes / f"p145_{i:03d}.pd"
                inmsg = FEED.get(box)
                r["probes"]["args"] = args_probe_text(lines, partners, a["inlet kinds"], a["outlet kinds"], first,
                                                      inmsg=inmsg)
                aprobe.write_text(r["probes"]["args"])
                m, raw, texts = run_pdlang(bin_, aprobe, objs)
                r["raw"] += raw
                r["texts"].update({("args", k): v for k, v in texts.items()})
                if any(v != "lowered" for v in m.values()):
                    qprobe = probes / f"p145_{i:03d}q.pd"
                    r["probes"]["q"] = args_probe_text(lines, partners, a["inlet kinds"], a["outlet kinds"], first,
                                                       queue=True, inmsg=inmsg)
                    qprobe.write_text(r["probes"]["q"])
                    q, raw, texts = run_pdlang(bin_, qprobe, objs)
                    r["raw"] += raw
                    r["q"] = q
                    r["texts"].update({("q", k): v for k, v in texts.items()})
                    for k in m:
                        if m[k] != "lowered" and q[k] == "lowered":
                            m[k] = QUEUE_LOWERED
                r.update({f"args {k}": v for k, v in m.items()})
        return r

    with ThreadPoolExecutor(max_workers=jobs) as ex:
        return list(ex.map(one, list(enumerate(boxes))))


def class_gap(r):
    """'yes' when libpd mode lowers a created row under neither probe ('' for a row Pd does not create)."""
    if r["pd"] != "created":
        return ""
    return "no" if any(v.split(":")[0] == "lowered" for v in (r["libpd mode"], r["args libpd mode"])) else "yes"


def build_rows(table, slots, boxes, meas, scan, hv):
    rows = []
    by_class = {}
    for (box, origin), r in zip(boxes, meas):
        if r["pd"] == "created":
            by_class.setdefault(r["pd class"], []).append((box, r))
    for (box, origin), r in zip(boxes, meas):
        first = box.split()[0]
        row = {c: "" for c in COLS}
        row.update({k: r[k] for k in PD_COLS + MODE_COLS + ARGS_COLS + ["args box"]})
        row["class gap"] = class_gap(r)
        row["name"] = box
        notes = []
        if origin == "subcommand":
            notes.append(f"subcommand of [{first}]")
        if origin == "source scan":
            how = "a class_new with no creator: a class Pd uses internally" if scan[box][1] == "class only" \
                else "a creator the scan found"
            notes.append(f"found by the source scan only ({how})")
        if r["pd"] != "created":
            notes.append("Pd: " + " / ".join(m for m in r["msgs"] if m)[:160])
        cls = r["pd class"]
        if r["pd"] == "created" and box != cls:
            canon = dict(by_class.get(cls, [])).get(cls)
            if first in SUBCOMMANDS and origin != "subcommand":
                notes.append(f"with no subcommand Pd makes [{cls}]")
            elif box in VARIANTS:
                notes.append("variant of " + VARIANTS[box])
            elif box.endswith(" d"):
                row["alias of"] = f"{first} define"
            elif box == "page":  # subcanvas_new for both (src/g_canvas.c); their class `canvas` has no creator
                row["alias of"] = "pd"
            elif canon and (canon["inlet kinds"], canon["outlet kinds"]) == (r["inlet kinds"], r["outlet kinds"]):
                row["alias of"] = cls
        src = scan.get(box) or scan.get(cls) or scan.get(row["alias of"]) or (None, None)
        row["pd source"] = src[0] or ""
        if box in INTERNAL:
            notes.append("internal: " + INTERNAL[box])
        if r["pd"] != "created":
            row["kind"] = "not created"
        elif row["pd source"].startswith("extra/"):
            row["kind"] = "extra"
        elif Path(row["pd source"]).name in GUI_FILES:
            row["kind"] = "GUI"
        elif Path(row["pd source"]).name in STRUCT_FILES:
            row["kind"] = "structure"
        elif "s" in r["inlet kinds"] + r["outlet kinds"] or first.endswith("~"):
            row["kind"] = "signal"
        else:
            row["kind"] = "control"
        row["hvcc"] = "yes" if first in hv else "no"
        if " " in box and first in hv:
            notes.append(f"hvcc: [{first}] is supported, its subcommands are not checked here")
        if first == "block~":
            notes.append("hvcc accepts block~ and ignores it")
        row["note"] = "; ".join(notes).replace("\t", " ")
        rows.append(row)
    return rows


def write_tsv(rows, path=TSV):
    lines = ["\t".join(COLS)] + ["\t".join(r[c] for c in COLS) for r in rows]
    path.write_text("\n".join(lines) + "\n")


def read_tsv(path=TSV):
    ls = path.read_text().splitlines()
    cols = ls[0].split("\t")
    if cols != COLS:
        raise SystemExit(f"vanilla: {path} header differs from COLS")
    return [dict(zip(cols, ln.split("\t"))) for ln in ls[1:]]


# ---- render -------------------------------------------------------------------------------------------------------
def totals(rows):
    c = [r for r in rows if r["pd"] == "created"]
    t = {"rows": len(rows), "created": len(c), "aliases": sum(1 for r in c if r["alias of"]),
         "extra": sum(1 for r in c if r["kind"] == "extra"),
         "subcommand": sum(1 for r in c if "subcommand of" in r["note"]),
         "not created": len(rows) - len(c)}
    for k in ("signal", "control", "GUI", "structure"):
        t[k] = sum(1 for r in c if r["kind"] == k)
    for m in MODES:
        for res in ("lowered", "refused", "unknown", "error"):
            t[f"{m} {res}"] = sum(1 for r in c if r[f"{m} mode"].split(":")[0] == res)
            t[f"args {m} {res}"] = sum(1 for r in c if r[f"args {m} mode"].split(":")[0] == res)
    t["class gap"] = sum(1 for r in c if r["class gap"] == "yes")
    return t


def md(s):
    return s.replace("|", "\\|")


def section(rows):
    t = totals(rows)
    c = [r for r in rows if r["pd"] == "created"]
    out = [BEGIN, "", "## Vanilla Pd 0.56-5 objects", "",
           "Generated by `python3 tests/tools/forms/vanilla.py --render` from `crates/pdlang-front/data/vanilla-0.56-5.tsv`, which "
           "`vanilla.py --build` measured. The compliance test suite holds each probe's "
           "result per mode as a row "
           "(`tests/cases/vanilla.mk`, written by `vanilla.py --rows`; `tests/README.md` \"Vanilla Pd's boxes\"), "
           "and `quick` fails when this section is not the tsv's (`vanilla.py --render-check`).",
           "",
           "Vanilla Pd is the authority: `tests/tools/forms/pd_classes.c`, linked against the image's libpd 0.16.1 "
           "(Pd 0.56-5, pure-data f009fd8d), lists every creator of `pd_objectmaker` and creates each box with no "
           "arguments in an empty canvas, one process per box; its inlets / outlets (s = signal, c = control) are "
           "what Pd reports. The subcommand forms of `list`, `text`, `array`, `scalar` and `file` are rows of their "
           "own. A name a scan of Pd's source finds but Pd does not create is listed under \"Not created\". "
           "`hvcc` = hvcc's pd2hv parses the box name (for a subcommand row, its first word). Per mode, pdlang "
           "compiles one probe per row (`-fcompat=<mode> -c`; every inlet fed, every outlet observed): `lowered`, "
           "`refused` (its first error), `unknown` (pdlang's unknown-class error) or `error` (a crash or a timeout).",
           "",
           "The args probe compiles the box again with typical constant creation arguments (`args box`): every signal inlet fed by "
           "`[sig~ 1]`, no control inlet connected except a `[loadbang]` bang into the left inlet of a control box "
           "(no signal port, a name without `~`), every outlet observed, with the partner the box needs "
           "(`[delwrite~ p145d 100]` / `[delread~ p145d 10]`, "
           "`[s~ p145s]`, `[throw~ p145c]` / `[catch~ p145c]`, `[table p145t 64]`, `[text define p145x]`) and, for "
           "`inlet` / `inlet~` / `outlet` / `outlet~` / `pd`, a subpatch `[pd p145w]` around them. A mode that "
           "does not lower it compiles it again with an idle `[r pin] -> [print p145q]` (the run-time queue route; "
           "`lowered` there counts as lowered). "
           "`class gap` = libpd mode lowers the row under neither probe: the class itself is not lowered, or both "
           "probes hit a probe limit (each mode cell of the tsv holds the probe's first error).",
           "",
           f"Objects Pd creates: {t['created']} rows ({t['aliases']} aliases, {t['subcommand']} subcommand forms, "
           f"{t['extra']} `extra/` objects; {t['signal']} signal, {t['control']} control, {t['GUI']} GUI, "
           f"{t['structure']} structure). Names found by the source scan that Pd does not create: {t['not created']}.",
           "",
           "| probe | mode | lowered | refused | unknown | error |", "|---|---|---|---|---|---|"]
    for p, pre in (("fed inlets", ""), ("args", "args ")):
        for m in MODES:
            out.append(f"| {p} | {m} | " + " | ".join(str(t[f"{pre}{m} {k}"])
                                                    for k in ("lowered", "refused", "unknown", "error")) + " |")
    out += ["", f"Class gaps (libpd mode lowers neither probe): {t['class gap']} of {t['created']} created rows."]
    out += ["", "| object | alias of | kind | in | out | hvcc | hvcc mode | "
            "libpd mode | pdlang mode | args box | args hvcc | args libpd | args pdlang | class gap |",
            "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"]

    def short(v):
        return v.split(":")[0]
    for r in c:
        out.append("| " + " | ".join([f"`{md(r['name'])}`", md(r["alias of"]), r["kind"],
                                       r["inlet kinds"] or "-", r["outlet kinds"] or "-", r["hvcc"]]
                                      + [short(r[f"{m} mode"]) for m in MODES]
                                      + [f"`{md(r['args box'])}`"] + [short(r[f"args {m} mode"]) for m in MODES]
                                      + [r["class gap"]])
                   + " |")
    for res in ("refused", "unknown", "error"):
        for m in MODES:
            names = [r["name"] for r in c if short(r[f"{m} mode"]) == res]
            out += ["", f"{res.capitalize()} in {m} mode ({len(names)}): "
                    + (", ".join(f"`{n}`" for n in names) if names else "none") + "."]
    gaps = [r["name"] for r in c if r["class gap"] == "yes"]
    out += ["", f"Class gaps ({len(gaps)}): " + (", ".join(f"`{md(n)}`" for n in gaps) if gaps else "none") + "."]
    out += ["", "First refusal per object, pdlang mode (the tsv has every mode):", ""]
    for r in c:
        if short(r["pdlang mode"]) == "refused":
            out.append(f"- `{r['name']}`: {r['pdlang mode'][len('refused: '):]}")
    out += ["", "First args-probe refusal per object, libpd mode (the tsv has every mode):", ""]
    for r in c:
        if short(r["args libpd mode"]) in ("refused", "error"):
            out.append(f"- `{r['name']}` (`{md(r['args box'])}`): {md(r['args libpd mode'])}")
    nc = [r for r in rows if r["pd"] != "created"]
    out += ["", f"Not created ({len(nc)}; Pd's source names them, Pd does not create them as a box):", ""]
    for r in nc:
        out.append(f"- `{r['name']}` ({r['pd source']}): {r['note']}; pdlang: "
                   + ", ".join(f"{m} {short(r[f'{m} mode'])}" for m in MODES))
    out += ["", END]
    return "\n".join(out) + "\n"


def rendered_text(rows):
    text = FORMS.read_text()
    if BEGIN in text:
        text = text.split(BEGIN)[0]
        if not text.endswith("\n\n"):
            raise SystemExit("vanilla: docs/FORMS.md: text before the marker section is not followed by a blank line")
    else:
        text = text if text.endswith("\n") else text + "\n"
        text += "\n"
    return text + section(rows)


def render(check=False):
    """Write docs/FORMS.md's section from the tsv; with check, write nothing and exit 1 when the page differs."""
    text = rendered_text(read_tsv())
    if check:
        if FORMS.read_text() != text:
            print(f"vanilla: {FORMS.relative_to(ROOT)}'s section \"Vanilla Pd 0.56-5 objects\" is stale: run "
                  f"python3 tests/tools/forms/vanilla.py --render")
            return 1
        print(f"vanilla: {FORMS.relative_to(ROOT)}'s section is the tsv's")
        return 0
    FORMS.write_text(text)
    print(f"vanilla: wrote the section into {FORMS}")
    return 0


# ---- scope: docs/VANILLA-SCOPE.md's tables (tests/tools/validate.py holds them to the tsv and the suite rows) -------
def _scope_table(text, head):
    """Every backticked name in the Rows column of the "## <head> (N rows)" table of docs/VANILLA-SCOPE.md, in page
    order ([] when the section is missing)."""
    names = []
    m = re.search(rf"^## {head} \(\d+ rows\)$(.*?)(?=^## )", text, re.M | re.S)
    for ln in (m.group(1) if m else "").splitlines():
        cells = ln.split("|")
        if ln.startswith("|") and len(cells) >= 5 and not set(cells[1].strip()) <= set("-") \
                and cells[1].strip() != "Category":
            names += re.findall(r"`([^`]+)`", cells[3])
    return names


def scope_excluded(text):
    """docs/VANILLA-SCOPE.md's excluded names (the "## Excluded (N rows)" table), its deferred names (the optional
    "## Deferred (N rows)" table: neither excluded nor counted in scope) and its stated counts {"excluded": N,
    "deferred": D, "in scope": M} (None when a heading is missing)."""
    stated = {}
    for key, head in (("excluded", "Excluded"), ("deferred", "Deferred"), ("in scope", "In scope")):
        m = re.search(rf"^## {head} \((\d+) rows\)$", text, re.M)
        stated[key] = int(m.group(1)) if m else None
    return _scope_table(text, "Excluded"), _scope_table(text, "Deferred"), stated


# ---- the suite rows (tests/cases/vanilla.mk) -----------------------------------------------------------------------------
PROBE_SUFFIX = {"box": "", "args": "_a", "q": "_q"}
PROBE_WORDS = {"box": "box probe (no argument, every inlet fed)", "args": "args probe",
               "q": "queue probe (the args probe plus an idle [r pin] -> [print p145q])"}
UNKNOWN_TEXT = "unknown object class"
SUITE_HEAD = """\
# Vanilla Pd 0.56-5's boxes: written by tests/tools/forms/vanilla.py --rows (or --build) from a measurement that equals
# crates/pdlang-front/data/vanilla-0.56-5.tsv, never by hand (tests/README.md "Vanilla Pd's boxes"). One patch per probe of a box
# (patches/vanilla/pvan_<slug>.pd the box probe, _a its args probe, _q its queue probe) and one row per probe and mode,
# whose one check is the compile's result: `compiles`, or `refused` with the first error's whole message. Nothing
# renders: the family's rows compile only (COMPILE_ONLY), with the dropped-box warnings as errors (WERROR), every
# plain receive exposed (RECEIVE_ALL), as the inventory compiled them. tests/tools/validate.py holds each row to its
# tsv cell; a moved result is measured again with --rows (and the tsv with --build), never edited here.

RECEIVE_ALL.vanilla := 1
WERROR.vanilla := dropped-box dropped-unknown-class
COMPILE_ONLY.vanilla := 1
"""


def slug(name):
    """A box name as part of a patch name: `~` as `_t`, a space as `_`, any other character outside [A-Za-z0-9] as
    `x<hex>` (`+~` -> `x2b_t`, `list append` -> `list_append`, `rzero_rev~` -> `rzerox5frev_t`)."""
    out = []
    for ch in name:
        if ch == "~":
            out.append("_t")
        elif ch == " ":
            out.append("_")
        elif ch.isascii() and ch.isalnum():
            out.append(ch)
        else:
            out.append(f"x{ord(ch):02x}")
    return "".join(out)


def suite_patch(name, probe):
    """The suite patch of a box's probe ("box", "args" or "q")."""
    return f"pvan_{slug(name)}{PROBE_SUFFIX[probe]}"


def scope_names(text):
    """{name: (table, category, why)} of docs/VANILLA-SCOPE.md's Excluded and Deferred tables (table `excluded` or
    `deferred`), read as _scope_table reads them."""
    out = {}
    for head in ("Excluded", "Deferred"):
        m = re.search(rf"^## {head} \(\d+ rows\)$(.*?)(?=^## )", text, re.M | re.S)
        for ln in (m.group(1) if m else "").splitlines():
            cells = ln.split("|")
            if ln.startswith("|") and len(cells) >= 5 and not set(cells[1].strip()) <= set("-") \
                    and cells[1].strip() != "Category":
                for n in re.findall(r"`([^`]+)`", cells[3]):
                    out.setdefault(n, (head.lower(), cells[1].strip(), cells[2].strip()))
    return out


def suite_reason(name, probe, mode, kind, scope, note):
    """-> (reason, reference) of a refused row's deviations.tsv line: kind `unknown` (Pd creates no such box),
    `queue` (an args probe lowered on the run-time queue route only) or `refused`."""
    what = PROBE_WORDS[probe]
    if kind == "unknown":
        return (f"Pd 0.56-5 creates no box `{name}`, so pdlang has no class of that name ({note})",
                "crates/pdlang-front/data/vanilla-0.56-5.tsv")
    if name in scope:
        table, cat, why = scope[name]
        return (f"`{name}` is {table} from the vanilla scope ({cat}: {why}); its {what} is refused in {mode} mode",
                "docs/VANILLA-SCOPE.md")
    if kind == "queue":
        return (f"`{name}`'s args probe is lowered in {mode} mode on the run-time queue route only (its _q row "
                f"compiles): the static loadbang schedule refuses it", "docs/VANILLA-SCOPE.md")
    if mode == "hvcc":
        return f"hvcc mode does not lower `{name}`'s {what}: hvcc mode builds what hvcc builds", "docs/HVCC-SCOPE.md"
    return (f"`{name}` is in the vanilla scope and its {what} is not lowered yet in {mode} mode",
            "docs/VANILLA-SCOPE.md")


def mk_quote(text):
    """`text` as one single-quoted shell word in a make recipe (`$` as `$$`, `'` as `'"'"'`: cases/hvrefused.mk)."""
    return "'" + text.replace("$", "$$").replace("'", "'\"'\"'") + "'"


def cell_text(text):
    """A whole first-error message as classify() turns it into a tsv cell, before its cut at 200 characters."""
    return "refused: " + text.replace("\t", " ").replace("|", "/")


def mk_unquote(word):
    """mk_quote's inverse: one single-quoted shell word of a make recipe -> its text."""
    return word[1:-1].replace("'\"'\"'", "'").replace("$$", "$")


def read_old_suite(mk_text, dev_text):
    """The rows written before, kept where they still hold (keep_old): -> ({row: (check, text or None)} of the row
    file `mk_text`, {row: (reason, reference)} of the deviations block DEV_BEGIN .. DEV_END of `dev_text`)."""
    checks, targets = {}, []
    for ln in mk_text.splitlines():
        if ln.startswith("\t") and targets:
            body = ln[1:]
            check = body.split(" ", 1)[0]
            rest = body[len(check):].strip()
            if rest.startswith("$@ $^"):
                rest = rest[len("$@ $^"):].strip()
            text = mk_unquote(rest) if len(rest) >= 2 and rest[0] == rest[-1] == "'" else None
            for t in targets:
                checks[t] = (check, text)
            targets = []
        elif ln.endswith(":") and not ln.startswith("#"):
            targets = ln[:-1].split()
    devs = {}
    lines = dev_text.splitlines()
    if DEV_BEGIN in lines:
        start = lines.index(DEV_BEGIN)
        for ln in lines[start + 1:]:
            if ln == DEV_END:
                break
            f = ln.split("\t")
            if len(f) >= 4 and f[1] == "refused":
                devs[f[0]] = (f[2], f[3])
    return checks, devs


def old_kind(box, probe, mode, old_checks):
    """The deviation kind (suite_rows) a row had in the old row file, or None when it was not refused."""
    check, pin = old_checks.get(f"{suite_patch(box, probe)}-{mode}", (None, None))
    if check != "refused":
        return None
    if pin == UNKNOWN_TEXT:
        return "unknown"
    if probe == "args" and old_checks.get(f"{suite_patch(box, 'q')}-{mode}", (None,))[0] == "compiles":
        return "queue"
    return "refused"


def stale_scope_reason(box, reason, scope):
    """Whether a deviations reason names a scope table (suite_reason's "`box` is excluded / deferred from the vanilla
    scope" form) that the box is not in now (`scope` scope_names()'s map): such a reason no longer holds whatever the
    row's state."""
    m = re.match(rf"`{re.escape(box)}` is (excluded|deferred) from the vanilla scope \(", reason)
    return m is not None and scope.get(box, (None,))[0] != m.group(1)


def keep_old(box, rows, cells, old, scope=None):
    """Keep what a refused row had where it still holds, so a measurement writes no change a person must restore.
    `rows` [(probe, mode, check, text, kind)] (suite_rows), `cells` {(probe, mode): its tsv cell} of the box and args
    rows, `old` read_old_suite's pair, `scope` scope_names()'s map -> (rows with the kept pins, {row: (reason,
    reference)} of the kept deviations).
    - A row's old `refused` pin stays when the new first error still holds it (a `refused <text>` check passes on a
      diagnostic holding the text, tests/README.md) and, for a box or args row refused at the static schedule, the pin
      still starts its cell as tests/tools/validate.py holds it (cell_text(pin) starts with the cell). An `unknown`
      row's pin is always UNKNOWN_TEXT.
    - A row's old deviations line (a hand-written reason and reference included) stays when the row's state is
      unchanged: refused before and now, of the same kind (`unknown`, `queue` or `refused`); a row whose state
      changes gets suite_reason()'s line, and so does one whose old reason names a scope table the box has left
      (stale_scope_reason: a box moved out of Excluded or Deferred)."""
    old_checks, old_devs = old
    scope = scope or {}
    out, kept = [], {}
    for probe, m, check, text, kind in rows:
        row = f"{suite_patch(box, probe)}-{m}"
        pin = old_checks.get(row, (None, None))[1]
        if check == "refused" and kind != "unknown" and pin is not None and text is not None and pin in text:
            cell = cells.get((probe, m)) if kind == "refused" else None
            if cell is None or cell_text(pin).startswith(cell):
                text = pin
        if check == "refused" and old_kind(box, probe, m, old_checks) == kind and row in old_devs \
                and not stale_scope_reason(box, old_devs[row][0], scope):
            kept[row] = old_devs[row]
        out.append((probe, m, check, text, kind))
    return out, kept


def suite_rows(boxes, meas, scope, notes, old=({}, {})):
    """-> ({patch: probe text}, the row file's text, [deviations.tsv line], [problem], {check: rows}) from the
    measurement `meas` of `boxes`; `notes` {name: the tsv's note} (an unknown row's reason); `old` the rows written
    before (read_old_suite), whose pins and deviations lines are kept where they still hold (keep_old)."""
    files, out, devs, bad = {}, [SUITE_HEAD.rstrip("\n")], [], []
    count = {"compiles": 0, "refused": 0}
    for box, r in zip(boxes, meas):
        probes = [("box", {m: r[f"{m} mode"] for m in MODES})]
        if r["pd"] == "created":
            if "args" not in r["probes"]:
                bad.append(f"{box}: no args probe ({r[ARGS_COLS[0]]}): the suite has no row form for it")
            else:
                probes.append(("args", {m: r[f"args {m} mode"] for m in MODES}))
        queue = {}
        rows = []  # (probe, mode, check, text or None, deviation kind)
        for probe, cells in probes:
            for m, cell in cells.items():
                text = r["texts"].get((probe, m))
                if cell == "lowered":
                    rows.append((probe, m, "compiles", None, None))
                elif cell == "unknown":
                    rows.append((probe, m, "refused", UNKNOWN_TEXT, "unknown"))
                elif cell.startswith("refused: ") or (probe == "args" and cell == QUEUE_LOWERED):
                    if text is None or (cell != QUEUE_LOWERED and not cell_text(text).startswith(cell)):
                        bad.append(f"{box}: {probe} probe, {m} mode: the JSON compile's first error {text!r} is not "
                                   f"the cell {cell!r}")
                        continue
                    rows.append((probe, m, "refused", text, "queue" if cell == QUEUE_LOWERED else "refused"))
                    if probe == "args":
                        queue[m] = cell == QUEUE_LOWERED
                else:
                    bad.append(f"{box}: {probe} probe, {m} mode: {cell!r} has no row form (a crash or a timeout)")
        for m, lowered in queue.items():
            q = r["q"].get(f"{m} mode", "")
            text = r["texts"].get(("q", m))
            if lowered and q == "lowered":
                rows.append(("q", m, "compiles", None, None))
            elif not lowered and q == "unknown":
                rows.append(("q", m, "refused", UNKNOWN_TEXT, "unknown"))
            elif not lowered and q.startswith("refused: ") and text is not None and cell_text(text).startswith(q):
                rows.append(("q", m, "refused", text, "refused"))
            else:
                bad.append(f"{box}: queue probe, {m} mode: {q!r} (message {text!r}) is not what its args cell needs")
        rows, kept = keep_old(box, rows, {(p, m): c for p, cs in probes for m, c in cs.items()}, old, scope)
        out.append(f"\n# [{box}]")
        for probe in ("box", "args", "q"):
            prow = [x for x in rows if x[0] == probe]
            if not prow:
                continue
            patch = suite_patch(box, probe)
            files[patch] = r["probes"][probe]
            groups = {}
            for _, m, check, text, _ in prow:
                groups.setdefault((check, text), []).append(f"{patch}-{m}")
            for (check, text), targets in groups.items():
                out.append(" ".join(targets) + ":")
                out.append(f"\t{check} $@ $^" + (f" {mk_quote(text)}" if text is not None else ""))
                count[check] += len(targets)
            for _, m, check, _, kind in prow:
                if check == "refused":
                    reason, ref = kept.get(f"{patch}-{m}") or suite_reason(box, probe, m, kind, scope,
                                                                          notes.get(box, ""))
                    devs.append(f"{patch}-{m}\trefused\t{reason.replace(chr(9), ' ')}\t{ref}")
    names = [suite_patch(b, p) for b in boxes for p in PROBE_SUFFIX]
    if len(set(names)) != len(names):
        bad.append("two probes share a suite patch name: " + " ".join(sorted({n for n in names if names.count(n) > 1})))
    return files, "\n".join(out) + "\n", devs, bad, count


def write_suite(files, mk_text, devs):
    """Write the probes (tests/patches/vanilla/, removing a pvan_*.pd no probe names), the row file and the
    deviations block (DEV_BEGIN .. DEV_END, appended to deviations.tsv the first time); a file whose content is
    unchanged is not rewritten (its time stamp decides which rows make renders again). -> files written or removed."""
    SUITE_DIR.mkdir(parents=True, exist_ok=True)
    wrote = 0

    def put(path, text):
        nonlocal wrote
        if not path.exists() or path.read_text() != text:
            path.write_text(text)
            wrote += 1
    for name, text in files.items():
        put(SUITE_DIR / f"{name}.pd", text)
    for p in sorted(SUITE_DIR.glob("pvan_*.pd")):
        if p.stem not in files:
            p.unlink()
            wrote += 1
    put(SUITE_MK, mk_text)
    old = DEVIATIONS.read_text().splitlines()
    block = [DEV_BEGIN] + devs + [DEV_END]
    if DEV_BEGIN in old and DEV_END in old[old.index(DEV_BEGIN):]:
        start = old.index(DEV_BEGIN)
        end = old.index(DEV_END, start)
        new = old[:start] + block + old[end + 1:]
    else:
        new = old + block
    put(DEVIATIONS, "\n".join(new) + "\n")
    return wrote


def suite_main(boxes, meas, notes):
    """Write the suite rows of a measurement -> the problems (each a reason the rows are not the measurement's).
    The rows written before keep their pins and deviations lines where they still hold (keep_old)."""
    old = read_old_suite(SUITE_MK.read_text() if SUITE_MK.exists() else "",
                         DEVIATIONS.read_text() if DEVIATIONS.exists() else "")
    files, mk_text, devs, bad, count = suite_rows([b for b, _ in boxes], meas, scope_names(SCOPE.read_text()), notes,
                                                  old)
    if bad:
        return bad
    wrote = write_suite(files, mk_text, devs)
    print(f"vanilla suite: {count['compiles'] + count['refused']} rows ({count['compiles']} compiles, "
          f"{count['refused']} refused) of {len(files)} patches, {len(devs)} deviations lines; "
          f"{wrote} files written or removed ({SUITE_MK.relative_to(ROOT)}, {SUITE_DIR.relative_to(ROOT)}/, "
          f"{DEVIATIONS.relative_to(ROOT)})")
    return []


def differences(boxes, meas, want):
    """The measurement vs the tsv rows `want`: the row set, the Pd columns, the per-mode results, the args box and
    the derived class gap; -> [difference]."""
    bad = []
    got_names = [b for b, _ in boxes]
    if got_names != [r["name"] for r in want]:
        a, b = set(got_names), {r["name"] for r in want}
        bad.append(f"row set differs: new {sorted(a - b)}, gone {sorted(b - a)}, or the order changed")
    for (box, _), r in zip(boxes, meas):
        w = next((x for x in want if x["name"] == box), None)
        if w is None:
            continue
        for c in PD_COLS + MODE_COLS + ["args box"] + ARGS_COLS:
            if r[c] != w[c]:
                bad.append(f"{box}: {c}: tsv {w[c]!r}, measured {r[c]!r}")
        if class_gap(w) != w["class gap"]:
            bad.append(f"{box}: class gap: tsv {w['class gap']!r}, derived {class_gap(w)!r}")
    return bad


# ---- main --------------------------------------------------------------------------------------------------------------
def pdsrc_refusal(pdsrc):
    """Why `--pdsrc` is not Pd's source (a directory holding `src/m_pd.h`), naming the path; None when it is, or when
    it is not given."""
    if pdsrc is None:
        return None
    if not Path(pdsrc).is_dir():
        return f"--pdsrc {pdsrc}: not a directory (want the extracted archive of pure-data {PD_COMMIT})"
    if not (Path(pdsrc) / "src" / "m_pd.h").is_file():
        return f"--pdsrc {pdsrc}: no src/m_pd.h there (want the extracted archive of pure-data {PD_COMMIT})"
    return None


def collect(args, with_scan):
    work = Path(args.scratch)
    exe = build_driver(work)
    table, slots, list_raw = pd_list(exe)
    scan = scan_source(Path(args.pdsrc)) if with_scan else {}
    boxes = candidate_boxes(table, slots)
    if with_scan:
        known = set(table) | set(slots) | {b for b, _ in boxes}
        boxes += [(n, "source scan") for n in sorted(scan) if n not in known and " " not in n]
    else:
        boxes += [(r["name"], "source scan") for r in read_tsv() if "found by the source scan only" in r["note"]]
    meas = measure(exe, work, args.pdlang, [b for b, _ in boxes], args.jobs)
    return table, slots, list_raw, scan, boxes, meas


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--build", action="store_true")
    g.add_argument("--render", action="store_true")
    g.add_argument("--render-check", action="store_true",
                   help="write nothing; exit 1 when docs/FORMS.md's section is not --render's")
    g.add_argument("--rows", action="store_true", help="re-measure and write the suite rows (tests/cases/vanilla.mk)")
    ap.add_argument("--pdsrc", help="the extracted archive of pure-data " + PD_COMMIT)
    ap.add_argument("--pdlang")
    ap.add_argument("--scratch")
    ap.add_argument("--raw", help="--build: write the drivers' raw output here")
    ap.add_argument("--jobs", type=int, default=8)
    args = ap.parse_args()
    # a wrong --pdsrc would scan no source and rewrite the tsv and the probes from that: refused before any write
    bad = pdsrc_refusal(args.pdsrc)
    if bad:
        ap.error(bad)
    if args.render or args.render_check:
        return render(check=args.render_check)
    if not (args.pdlang and args.scratch) or (args.build and not args.pdsrc):
        ap.error("--build needs --pdsrc --pdlang --scratch; --rows needs --pdlang --scratch")
    t0 = time.time()
    table, slots, list_raw, scan, boxes, meas = collect(args, args.build)
    if args.build:
        rows = build_rows(table, slots, boxes, meas, scan, hvcc_names())
        unreached = [n for n in table if " " in n and n not in
                     {r["pd class"] for r in rows if r["pd"] == "created"}]
        write_tsv(rows)
        if args.raw:
            raw = Path(args.raw)
            raw.mkdir(parents=True, exist_ok=True)
            (raw / "pd-list.txt").write_text(list_raw)
            (raw / "pd-create-and-pdlang.txt").write_text("".join(r["raw"] for r in meas))
            scan_lines = [f"{n}\t{f}\t{k}\t{'in Pd' if n in set(table) | set(slots) else 'NOT in Pd'}"
                          for n, (f, k) in sorted(scan.items())]
            miss = [n for n in table + slots if n not in scan]
            (raw / "source-scan.txt").write_text(
                "# name\tfile\tclass_new kind\tin pd_objectmaker?\n" + "\n".join(scan_lines) + "\n"
                + "# creators Pd lists that the scan did not find: " + " ".join(miss) + "\n"
                + "# space-named creators no subcommand row reached: " + " ".join(unreached) + "\n")
        t = totals(rows)
        print(f"vanilla: makers {len(table)} + slots {len(slots)} ({' '.join(slots)}); rows {t['rows']}, "
              f"created {t['created']}, not created {t['not created']}; unreached space-named creators: "
              f"{' '.join(unreached) or 'none'}")
        for m in MODES:
            print(f"vanilla {m}: " + " ".join(f"{k} {t[f'{m} {k}']}" for k in ("lowered", "refused", "unknown",
                                                                                  "error")))
            print(f"vanilla args {m}: " + " ".join(f"{k} {t[f'args {m} {k}']}" for k in ("lowered", "refused",
                                                                                            "unknown", "error")))
        print(f"vanilla: class gaps {t['class gap']}")
        print(f"vanilla: wrote {TSV} in {time.time() - t0:.0f} s")
        bad = suite_main(boxes, meas, {r["name"]: r["note"] for r in rows})
        for b in bad:
            print("vanilla suite: " + b)
        return 1 if bad else 0
    want = read_tsv()
    bad = differences(boxes, meas, want)
    for b in bad:
        print("vanilla --rows DIFF " + b)
    problems = suite_main(boxes, meas, {r["name"]: r["note"] for r in want})
    for b in problems:
        print("vanilla suite: " + b)
    print(f"vanilla --rows: {len(boxes)} rows re-measured in {time.time() - t0:.0f} s, {len(bad)} differences "
          f"from {TSV.name}" + (" (run --build to measure the tsv again)" if bad else ""))
    return 1 if bad or problems else 0


if __name__ == "__main__":
    sys.exit(main())
