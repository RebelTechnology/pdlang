#!/usr/bin/env python3
"""Write the soundfiler patches of the test suite, tests/patches/soundfiler/psf_*.pd (each from a spec through harness/mkprobe.py,
the spec in a temporary folder) and tests/patches/soundfiler/psf_reread.events. Re-run to regenerate; the patches and the events
file are committed, the rows are tests/cases/soundfiler.mk. The sound files they read come from gen_sounds.py, which
the suite runs at build time (tests/rules.mk "Sound-file patches").

Every row is one load-time read: [loadbang] -> [t b b b b], the rightmost outlet sends the `read` message to
[soundfiler] (its info outlet -> [print info], its frames outlet -> [print frames]), then the other outlets query the
table afterwards: [array size T] -> [print size] and two [array get T ONSET N] -> [print head] / [print tail]. A probe
reads `../snd/<file>`, so it also pins that a relative name is found from the patch's own folder.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
PATCHES = HERE.parent / "patches" / "soundfiler"
MKPROBE = HERE.parent.parent / "harness" / "mkprobe.py"


def read_row(msg, tables, queries, extra=(), flags=0):
    """tables: [(name, size, #A record or None)]; queries: [(table, onset, n)] printed as head, tail, ...
    flags: the arrays' `#X array` flags. 0 (not saved in the patch, as the corpus's arrays) keeps Pd's
    `clearing save-in-patch flag` post out of the console; 1 makes a `-resize` post it."""
    lines = ["lb: obj loadbang", f"tr: obj t {' '.join(['b'] * (2 + len(queries)))}"]
    for k, (name, size, rec) in enumerate(tables):
        lines.append(f"arr{k}: array {name} {size} {flags}")
        if rec:
            lines.append(f"#A {rec}")
    lines += [f"rd: msg {msg}", "sf: obj soundfiler", "pf: obj print frames", "pi: obj print info"]
    first = tables[0][0] if tables else "t"
    lines += [f"sz: obj array size {first}", "ps: obj print size"]
    for k, (name, onset, n) in enumerate(queries):
        lines += [f"g{k}: obj array get {name} {onset} {n}", f"p{k}: obj print get-{name}-{onset}"]
    lines += list(extra)
    nq = len(queries)
    lines += ["lb -> tr", f"tr:{nq + 1} -> rd", "rd -> sf", "sf:0 -> pf", "sf:1 -> pi", f"tr:{nq} -> sz", "sz -> ps"]
    for k in range(nq):
        lines += [f"tr:{nq - 1 - k} -> g{k}", f"g{k} -> p{k}"]
    return "\n".join(lines) + "\n"


M16 = "../snd/m16.wav"
ROWS = {
    # -resize into a smaller table (10 < 1000 frames) and into a larger one (5000 > 1000)
    "psf_resize_up": read_row(f"read -resize {M16} t", [("t", 10, None)], [("t", 0, 3), ("t", 997, 3)], flags=1),
    "psf_resize_down": read_row(f"read -resize {M16} t", [("t", 5000, None)], [("t", 0, 3), ("t", 997, 3)]),
    # no -resize: a short table takes its first points; a long one is zeroed past the file (the #A 9s go)
    "psf_noresize_short": read_row(f"read {M16} t", [("t", 10, None)], [("t", 0, 3), ("t", 7, 3)]),
    "psf_noresize_long": read_row(f"read {M16} t", [("t", 2000, "995 9 9 9 9 9 9 9 9 9 9")],
                                  [("t", 997, 6), ("t", 1999, 1)]),
    # -maxsize implies -resize and truncates
    "psf_maxsize": read_row(f"read -maxsize 500 {M16} t", [("t", 10, None)], [("t", 497, 3)]),
    # a missing file and an unreadable header: Pd's post, the outlets, the table untouched
    "psf_missing": read_row("read -resize ../snd/nofile.wav t", [("t", 10, "0 7 7 7")], [("t", 0, 4)]),
    "psf_badheader": read_row("read -resize ../snd/bad.wav t", [("t", 10, "0 7 7 7")], [("t", 0, 4)]),
    # a table that does not exist
    "psf_nosuchtable": read_row(f"read -resize {M16} t nope", [("t", 10, "0 7 7 7")], [("t", 0, 4)]),
    # channels: 2 into 2 tables, 2 into 1 table (the left only), 1 into 2 tables (the second zeroed)
    "psf_stereo2": read_row("read -resize ../snd/s16.wav a b", [("a", 10, None), ("b", 10, None)],
                            [("a", 1, 2), ("b", 1, 2), ("b", 599, 1)]),
    "psf_stereo1": read_row("read -resize ../snd/s16.wav a", [("a", 10, None)], [("a", 1, 2)]),
    "psf_mono2": read_row(f"read -resize {M16} a b", [("a", 10, None), ("b", 10, "0 5 5 5")],
                          [("a", 0, 2), ("b", 0, 3)], extra=["bs: obj array size b", "pbs: obj print size-b",
                                                              "tr:0 -> bs", "bs -> pbs"]),
    # no -resize, two tables of different sizes: Pd resizes both
    "psf_difflen": read_row(f"read {M16} a b", [("a", 10, None), ("b", 20, None)], [("b", 0, 1)],
                            extra=["bs: obj array size b", "pbs: obj print size-b", "tr:0 -> bs", "bs -> pbs"]),
    # no table: the frame count from the header, nothing read
    "psf_notable": read_row(f"read {M16}", [("t", 10, None)], []),
    # -skip
    "psf_skip": read_row(f"read -skip 100 -resize {M16} t", [("t", 10, None)], [("t", 0, 2)]),
    # other formats: 24-bit AIFF (big-endian), 32-bit float WAVE
    "psf_aiff24": read_row("read -resize ../snd/m24.aiff t", [("t", 10, None)], [("t", 0, 2), ("t", 150, 2)]),
    "psf_float": read_row("read -resize ../snd/f32.wav t", [("t", 10, None)], [("t", 1, 2), ("t", 99, 1)]),
    # a header that promises more frames than the file holds; a file of no frames
    "psf_short": read_row("read -resize ../snd/short.wav t", [("t", 10, None)], [("t", 399, 1)]),
    "psf_empty": read_row("read -resize ../snd/empty.wav t", [("t", 10, "0 7 7 7")], [("t", 0, 2)]),
    # no file name: the usage posts
    "psf_usage": read_row("read -resize", [("t", 10, None)], []),
}

# The corpus shape (counted, not copied: docs/DESIGN-soundfiler.md section 1): a file-name message into
# [t a b] -> [pack s s] with [symbol $0-sample] -> [read -resize $1 $2( -> [soundfiler]; the info outlet's
# sample rate into [swap]'s cold inlet, the frames into its hot one, [/] = sample rate / frames (the loop
# frequency), and the frames (the loop length) printed.
ROWS["psf_corpus_shape"] = "\n".join([
    "lb: obj loadbang", "fn: msg ../snd/m16.wav", "ta: obj t a b", "sy: obj symbol \\$0-sample",
    "pk: obj pack s s", "rd: msg read -resize \\$1 \\$2", "sf: obj soundfiler", "sr: msg \\$1",
    "sw: obj swap", "dv: obj /", "phz: obj print hz", "psz: obj print size", "pi: obj print info",
    "arr0: array \\$0-sample 155944 0",
    "lb -> fn", "fn -> ta", "ta:0 -> pk", "ta:1 -> sy", "sy -> pk:1", "pk -> rd", "rd -> sf",
    "sf:1 -> sr", "sf:1 -> pi", "sr -> sw:1", "sf:0 -> sw", "sf:0 -> psz", "sw:0 -> dv", "sw:1 -> dv:1", "dv -> phz",
]) + "\n"

# The same chain playing the table, as the corpus does: [r hz] -> [phasor~] -> [*~] (right inlet [r size]) ->
# [tabread4~ $0-sample] -> [dac~]. Its render (the .f32 run.sh writes) walks the table at 44100 / 1000 Hz * 1000
# points / 48000 = 0.91875 points per sample (the file's rate is not converted), from index 0 (tabread4~ clamps it
# to 1), so it pins what a pdlang build must render.
ROWS["psf_play"] = ROWS["psf_corpus_shape"] + "\n".join([
    "shz: obj s \\$0-hz", "ssz: obj s \\$0-size", "rhz: obj r \\$0-hz", "rsz: obj r \\$0-size",
    "ph: obj phasor~", "ml: obj *~", "tr4: obj tabread4~ \\$0-sample", "dac: obj dac~",
    "dv -> shz", "sf:0 -> ssz", "rhz -> ph", "rsz -> ml:1", "ph -> ml", "ml -> tr4", "tr4 -> dac", "tr4 -> dac:1",
]) + "\n"


# A second read at run time: the load reads m16.wav (1000 frames) into t, then a host bang into [r again] at sample
# 128 (psf_reread.events: the start of tick 2) reads s16.wav (600 frames, its left channel) with -resize: the size
# moves at run time and the frames outlet fires then.
ROWS["psf_reread"] = read_row(f"read -resize {M16} t", [("t", 10, None)], [("t", 0, 1)], extra=[
    "ra: obj r again", "tb: obj t b b", "rd2: msg read -resize ../snd/s16.wav t", "sz2: obj array size t",
    "ps2: obj print size-again", "ra -> tb", "tb:1 -> rd2", "rd2 -> sf", "tb:0 -> sz2", "sz2 -> ps2"])
EVENTS = {"psf_reread": "128 bang again\n"}
# Two load-time `-resize` reads of one table (m16.wav, then s16.wav's left channel): both outlets fire twice, and the
# table ends at the second file's 600 frames. A host-loaded build allocates twice (pdlang's `soundfile-reread` warning).
ROWS["psf_loadtwice"] = "\n".join([
    "lb: obj loadbang", "tr: obj t b b b", "arr0: array t 10 0", f"rd: msg read -resize {M16} t",
    "rd2: msg read -resize ../snd/s16.wav t", "sf: obj soundfiler", "pf: obj print frames", "pi: obj print info",
    "sz: obj array size t", "ps: obj print size", "lb -> tr", "tr:2 -> rd", "tr:1 -> rd2", "rd -> sf", "rd2 -> sf",
    "sf:0 -> pf", "sf:1 -> pi", "tr:0 -> sz", "sz -> ps"]) + "\n"


def readers_row(readers):
    """A `-resize` read of m16.wav (1000 frames) into a 10-point `t`, then the scalar readers of `t`, each
    `(label, box, msgs)`: `msgs` the message boxes sent into it after the read, in order, as `(inlet, text)` (a
    `[t b ...]` bangs them right to left); its outlet 0 prints `label`, an `array max` / `min`'s outlet 1 (the index,
    first) `label-idx`."""
    n = len(readers)
    lines = ["lb: obj loadbang", f"tr: obj t {' '.join(['b'] * (n + 1))}", "arr0: array t 10 0",
             f"rd: msg read -resize {M16} t", "sf: obj soundfiler", "pf: obj print frames"]
    wires = ["lb -> tr", f"tr:{n} -> rd", "rd -> sf", "sf:0 -> pf"]
    for k, (label, box, msgs) in enumerate(readers):
        lines += [f"r{k}: obj {box}", f"p{k}: obj print {label}"]
        wires += [f"r{k}:0 -> p{k}"]
        if box.startswith(("array max", "array min")):
            lines.append(f"x{k}: obj print {label}-idx")
            wires.append(f"r{k}:1 -> x{k}")
        lines.append(f"t{k}: obj t {' '.join(['b'] * len(msgs))}")
        wires.append(f"tr:{n - 1 - k} -> t{k}")
        for j, (inlet, text) in enumerate(msgs):
            lines.append(f"m{k}_{j}: msg {text}")
            wires += [f"t{k}:{len(msgs) - 1 - j} -> m{k}_{j}", f"m{k}_{j} -> r{k}:{inlet}"]
    return "\n".join(lines + wires) + "\n"


BANG = [(0, "bang")]
# The scalar readers of a table a `-resize` read sizes (1000 points over a 10-point declaration): `array sum` / `max`
# / `min` with no range (count -1), a range inside, one cut at the end, one past the end (sum 0, max -1 / -1e+30,
# min -1 / 1e+30); a run-time onset (a float into inlet 0, which runs the operation) and count (into inlet 1); the
# control `tabread` / `tabread4` below 0, inside, at and past the end, at fractions.
ROWS["psf_sum"] = readers_row([
    ("sum-all", "array sum t", BANG), ("sum-995-3", "array sum t 995 3", BANG),
    ("sum-998-10", "array sum t 998 10", BANG), ("sum-2000-3", "array sum t 2000 3", BANG),
    ("sum-1000-1", "array sum t 1000 1", BANG), ("sum-990-m1", "array sum t 990 -1", BANG)])
ROWS["psf_maxmin"] = readers_row([
    ("max", "array max t", BANG), ("min", "array min t", BANG), ("max-990-5", "array max t 990 5", BANG),
    ("max-2000-3", "array max t 2000 3", BANG), ("min-2000-3", "array min t 2000 3", BANG),
    ("min-998-m1", "array min t 998 -1", BANG)])
ROWS["psf_range_rt"] = readers_row([
    ("sum-rt", "array sum t 0 1", [(1, "3"), (0, "996")]),
    ("max-rt", "array max t", [(1, "5"), (0, "990")]),
    ("min-rt", "array min t 0 4", [(0, "1500")]),
    ("sum-rt-m1", "array sum t 0 2", [(1, "-1"), (0, "997")]),
    ("max-rt-neg", "array max t 0 3", [(0, "-7")])])
ROWS["psf_tabread"] = readers_row([
    ("tabread", "tabread t", [(0, "0 \\, 5 \\, 9 \\, 10 \\, 500.7 \\, 999 \\, 1000 \\, -3")]),
    ("tabread4", "tabread4 t", [(0, "-3 \\, 0 \\, 1 \\, 1.5 \\, 500.25 \\, 997 \\, 997.5 \\, 998 \\, 999.5 \\, 1000")])])


# A signal sub-patch at the root, `[sig~ 0.25] -> [pd sig] -> [dac~]` with `inlet~ -> [*~ 0.5] -> outlet~` inside:
# the FFT corpus's patches hold one (`[pd fft-analysis]`) beside the sub-patch that reads the sample.
SIG_SUB = [
    "sg: sub sig {", "ii: obj inlet~", "ml: obj *~ 0.5", "oo: obj outlet~", "ii -> ml", "ml -> oo", "}",
    "src: obj sig~ 0.25", "dac: obj dac~", "src -> sg", "sg -> dac", "sg -> dac:1"]


def insample(feed):
    """The corpus's read chain inside `[pd insample]` (`feed`: the boxes and wires that send `[t a b]` the file name,
    `ta` the label), the table `$0-sample` in it: `[t a b] -> [pack s s]` with `[symbol $0-sample]` -> `[read -resize
    $1 $2( -> [soundfiler]`; the info outlet into `print info`, the frames outlet into `[t f b]`, whose bang leaves
    through the sub-patch's outlet into the root's `[array size $0-sample] -> [print size]` (an `array` reader inside
    a sub-patch of a patch with a signal sub-patch is refused), then the frames are printed."""
    return ["is: sub insample {", "arr0: array \\$0-sample 10 0"] + feed + [
        "ta: obj t a b", "sy: obj symbol \\$0-sample", "pk: obj pack s s", "rd: msg read -resize \\$1 \\$2",
        "sf: obj soundfiler", "pi: obj print info", "tf: obj t f b", "pf: obj print frames", "ob: obj outlet",
        "ta:0 -> pk", "ta:1 -> sy", "sy -> pk:1", "pk -> rd", "rd -> sf", "sf:1 -> pi", "sf:0 -> tf",
        "tf:1 -> ob", "tf:0 -> pf", "}", "sz: obj array size \\$0-sample", "ps: obj print size", "is -> sz", "sz -> ps"]


# A read in a sub-patch beside a signal sub-patch: the host-loaded read is built there (its tables are written during
# `pdlang_init`, before any DSP tick). `[pd x]` holds table `t` and its `[loadbang]` read; the root's `[loadbang]`,
# which Pd fires after the sub-patch's, queries the table.
ROWS["psf_sigsub"] = "\n".join([
    "x: sub x {", "xl: obj loadbang", "arr0: array t 10 0", f"rd: msg read -resize {M16} t", "sf: obj soundfiler",
    "pf: obj print frames", "pi: obj print info", "xl -> rd", "rd -> sf", "sf:0 -> pf", "sf:1 -> pi", "}",
    "lb: obj loadbang", "tr: obj t b b b", "sz: obj array size t", "ps: obj print size", "g0: obj array get t 0 3",
    "p0: obj print get-t-0", "g1: obj array get t 997 3", "p1: obj print get-t-997", "lb -> tr", "tr:2 -> sz",
    "sz -> ps", "tr:1 -> g0", "g0 -> p0", "tr:0 -> g1", "g1 -> p1"] + SIG_SUB) + "\n"
# I04's shape: the root's `[loadbang] -> [../snd/m16.wav(` into `[pd insample]`'s left inlet, through `[route bang]`'s
# reject outlet into the chain; its right inlet records (a root `bng` nothing feeds -> `tabwrite~ $0-sample`, with
# `adc~ 1` into it), which never fires (pdlang drops it with a `never-fires` warning; Pd's `tabwrite~` starts idle).
ROWS["psf_sigsub_chain"] = "\n".join(
    insample(["in: obj inlet @20,10", "rb: obj route bang", "in -> rb", "rb:1 -> ta",
              "ir: obj inlet @300,10", "adc: obj adc~ 1", "tw: obj tabwrite~ \\$0-sample", "ir -> tw", "adc -> tw"])
    + ["lb: obj loadbang", "fn: msg ../snd/m16.wav",
       "bg: obj bng 19 250 50 0 empty empty empty 0 -10 0 12 #dfdfdf #000000 #000000",
       "lb -> fn", "fn -> is", "bg -> is:1"] + SIG_SUB) + "\n"
# I07's shape: `[pd insample]`'s `[loadbang] -> [; psf-rs ../snd/m16.wav(` sends the file name to `[r psf-rs] -> [t a
# b]` (an anything, the name its selector); the root's `[../snd/s16.wav( -> [s psf-rs]` is a second sender nothing
# feeds (a click in Pd).
ROWS["psf_semi"] = "\n".join(
    insample(["il: obj loadbang", "sm: msg \\; psf-rs ../snd/m16.wav", "rr: obj r psf-rs", "il -> sm", "rr -> ta"])
    + ["f2: msg ../snd/s16.wav", "ss: obj s psf-rs", "f2 -> ss"] + SIG_SUB) + "\n"


def semi_two(sig):
    """`[pd insample]`'s `[loadbang] -> [; psf-ra M16; psf-rb S16; psf-ra S16(` reads root table `tA` twice through
    ONE `[r psf-ra]` (`-resize`, so 1000 then 600 points) and `tB` once between, each through I07's chain `[r] -> [t a
    b]`, `[symbol T]` into `[pack s s]`'s right inlet, `[read -resize $1 $2( -> [soundfiler]` (`tA`'s info outlet into
    `print infoA`, its frames through `[t f b]` into `print framesA`; `tB`'s frames into `print framesB`). The tables
    are played: `[phasor~ 220] -> [*~ 1000] -> [tabread~ tA] / [tabread~ tB]`, `tA` through `sig` (the boxes from
    `tabread~ tA`'s output `qa` to the `dac~`'s left inlet), `tB` straight into the right."""
    s16 = "../snd/s16.wav"

    def chain(x, t):
        return [f"r{x}: obj r psf-r{x}", f"t{x}: obj t a b", f"y{x}: obj symbol {t}", f"k{x}: obj pack s s",
                f"d{x}: msg read -resize \\$1 \\$2", f"s{x}: obj soundfiler", f"r{x} -> t{x}", f"t{x}:0 -> k{x}",
                f"t{x}:1 -> y{x}", f"y{x} -> k{x}:1", f"k{x} -> d{x}", f"d{x} -> s{x}"]
    return "\n".join(
        ["is: sub insample {", "il: obj loadbang", f"sm: msg \\; psf-ra {M16} \\; psf-rb {s16} \\; psf-ra {s16}",
         "il -> sm"] + chain("a", "tA") + chain("b", "tB")
        + ["pia: obj print infoA", "tfa: obj t f b", "pfa: obj print framesA", "pfb: obj print framesB",
           "sa:1 -> pia", "sa:0 -> tfa", "tfa:0 -> pfa", "sb:0 -> pfb", "}",
           "arrA: array tA 10 0", "arrB: array tB 10 0", "ph: obj phasor~ 220", "ms: obj *~ 1000",
           "qa: obj tabread~ tA", "qb: obj tabread~ tB", "dac: obj dac~", "ph -> ms", "ms -> qa", "ms -> qb",
           "qb -> dac:1"] + sig) + "\n"


# Two load-time reads of one table through ONE receive (a `;` message box that names `[r psf-ra]` twice): the host
# makes one load per send, in the box's order, and the chain runs once per load with that load's result. With the
# table played through a signal sub-patch (`inlet~ -> [*~ 0.5] -> outlet~`), and with a root `[*~ 0.5]` in its place.
ROWS["psf_semi_two"] = semi_two([
    "sg: sub sig {", "ii: obj inlet~", "ml: obj *~ 0.5", "oo: obj outlet~", "ii -> ml", "ml -> oo", "}",
    "qa -> sg", "sg -> dac"])
ROWS["psf_semi_nosig"] = semi_two(["hm: obj *~ 0.5", "qa -> hm", "hm -> dac"])


def main():
    for name, ev in EVENTS.items():
        (PATCHES / f"{name}.events").write_text(ev)
    with tempfile.TemporaryDirectory() as tmp:
        for name, spec in ROWS.items():
            sp = Path(tmp) / f"{name}.spec"
            sp.write_text(spec)
            p = subprocess.run([sys.executable, str(MKPROBE), str(sp), "-o", str(PATCHES / f"{name}.pd")],
                               capture_output=True, text=True)
            if p.returncode:
                sys.exit(f"{name}: {p.stderr}")
    print(f"wrote {len(ROWS)} patches")


if __name__ == "__main__":
    main()
