"""Shared code of the check scripts: reading outputs, writing a result, and the signal maths.

Standard library only. A check is a pure function of its files and arguments: no clock, no randomness.

Command line of every check:  <check> <row> <output.out> [<golden.out>] [args ...]
It prints one line, "<row> <check>: PASS|FAIL <measured> <op> <threshold>[ <detail>]"; with RESULTS=<dir> (the suite's
rules.mk sets RESULTS=results) it writes the line without its "<row> <check>: " to <dir>/<row>.<check> instead and
prints nothing (RESULTS unset, empty or `-`: print). It exits 0 whether the check passed or failed. Exit 2 is a
usage error (a suite error). A render that ran past RENDER_TIMEOUT (tools/render.sh's `render-timeout <limit>` line
in its .log) fails every check (timed_out).

`python3 _dsp.py --self-test` tests the trace compares (same_text, same_value), the lines trace-except and trace-extra
leave out (without), the audio NaN rule (finite_pairs), the refused / warned match of a wrapped diagnostic
(wrapped_has), a timed-out render's failure (timed_out) and where a result goes (result: printed with RESULTS unset,
written to RESULTS=<dir>); the `tests` gate leg runs it.
"""
import cmath
import math
import os
import re
import struct
import sys


def usage(msg):
    sys.stderr.write(f"{os.path.basename(sys.argv[0])}: {msg}\n")
    sys.exit(2)


def args(min_files, nparams):
    """-> (check name, row, [files], [params]). Files are the arguments ending in .out, the row's own output
    (<row>.out) first: make's $^ lists the golden first, since a target's prerequisites from the rule with the
    recipe (the row's rule in cases/) come before those of its other rules (rules.mk's <row>: <row>.out)."""
    name = os.path.basename(sys.argv[0]).removesuffix(".py")
    a = sys.argv[1:]
    if not a:
        usage("missing row name")
    row, rest = a[0], a[1:]
    files = [x for x in rest if x.endswith(".out")]
    files.sort(key=lambda f: os.path.basename(f) != f"{row}.out")
    params = [x for x in rest if not x.endswith(".out")]
    if len(files) < min_files:
        usage(f"needs {min_files} .out file(s), got {len(files)}")
    if len(params) != nparams:
        usage(f"needs {nparams} parameter(s), got {len(params)}: {params}")
    timed_out(name, row, files)
    return name, row, files, params


# The line tools/render.sh adds to a render's .log when the compiled patch ran past RENDER_TIMEOUT and was killed.
_TIMEOUT = re.compile(r"^render-timeout (\S+)$", re.MULTILINE)


def timed_out(name, row, files):
    """Fail the check (result, which exits) when a render among `files` (.out paths) timed out: its .log beside it
    holds tools/render.sh's `render-timeout <limit>` line, so its empty audio and trace are no result. Every check
    that reads its files through args() calls it; a check that parses its own arguments calls it itself."""
    for f in files:
        log = f[:-len(".out")] + ".log"
        if os.path.isfile(log):
            with open(log) as g:
                m = _TIMEOUT.search(g.read())
            if m:
                result(name, row, False, f"render-timeout: {os.path.basename(f)[:-len('.out')]} ran past the "
                       f"{m.group(1)} s limit (RENDER_TIMEOUT) and was killed")


def num(s):
    """For a check whose argument is a number: anything else is a usage error (exit 2). Each check parses its
    own arguments; a check may take text (refused does) or any other form it documents."""
    try:
        return float(s)
    except ValueError:
        usage(f"not a number: {s!r}")


def result(name, row, passed, text):
    """Print the line "<row> <check>: PASS|FAIL ..."; with RESULTS=<dir> (the suite's rules set RESULTS=results)
    write <dir>/<row>.<check> instead. A check run by hand thus leaves no file behind."""
    line = ("PASS " if passed else "FAIL ") + text
    where = os.environ.get("RESULTS", "-") or "-"
    if where == "-":
        print(f"{row} {name}: {line}")
    else:
        os.makedirs(where, exist_ok=True)
        with open(os.path.join(where, f"{row}.{name}"), "w") as f:
            f.write(line + "\n")
    sys.exit(0)


def audio(path):
    """Stereo interleaved float32 -> [left, right]."""
    with open(path, "rb") as f:
        b = f.read()
    v = struct.unpack(f"<{len(b) // 4}f", b)
    return [list(v[0::2]), list(v[1::2])]


def finite_pairs(x, y):
    """The non-finite rule for audio (as tests/tools/sweep.py snr_x): a NaN sample equals any NaN sample, whatever its
    sign or payload; an infinity equals only itself. -> (x', y', mismatches, first): x' / y' the samples where
    both sides are finite, mismatches the count of positions where a non-finite sample is not matched so,
    first the first one's index."""
    fx, fy, bad, first = [], [], 0, None
    for i, (p, q) in enumerate(zip(x, y)):
        if math.isfinite(p) and math.isfinite(q):
            fx.append(p)
            fy.append(q)
        elif not ((p != p and q != q) or p == q):
            bad += 1
            first = i if first is None else first
    return fx, fy, bad, first


def trace(path):
    """-> [(ms, text)]."""
    path = path[:-len(".out")] + ".trace"
    lines = []
    with open(path) as f:
        for line in f:
            ms, _, text = line.rstrip("\n").partition("\t")
            lines.append((float(ms), text))
    return lines


# A NaN atom as Pd or the host's printf spells it: `nan`, `-nan`, `NaN`, `nan(0x8000)`, `-nan(ind)`.
_NAN = re.compile(r"[-+]?nan(\([0-9A-Za-z_]*\))?", re.IGNORECASE)


def same_text(a, b):
    """Two print lines' texts are equal: atom for atom (split at each space, so the spacing is compared too) the
    same text, or both NaN atoms. A NaN equals any NaN, whatever its sign or payload. Every other
    atom is compared as text: `-nan` is not `-inf`, a symbol ending in `-nan` is a symbol."""
    if a == b:
        return True
    x, y = a.split(" "), b.split(" ")
    return len(x) == len(y) and all(p == q or (_NAN.fullmatch(p) and _NAN.fullmatch(q)) for p, q in zip(x, y))


# A number atom as Pd prints it (%g: `3`, `-0.5`, `1e+06`, `.5`); `inf` and NaN are not numbers here.
_NUMBER = re.compile(r"[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?")


def same_value(a, b, tol):
    """As same_text, except that two number atoms are equal when |x - y| <= tol * max(|x|, |y|) (the trace-value
    check). Anything that is not a number atom compares as same_text compares it."""
    if same_text(a, b):
        return True
    x, y = a.split(" "), b.split(" ")
    if len(x) != len(y):
        return False
    for p, q in zip(x, y):
        if p == q or (_NAN.fullmatch(p) and _NAN.fullmatch(q)):
            continue
        if not (_NUMBER.fullmatch(p) and _NUMBER.fullmatch(q)):
            return False
        u, v = float(p), float(q)
        if abs(u - v) > tol * max(abs(u), abs(v)):
            return False
    return True


def same_line(p, q):
    """Two trace lines (ms, text) are equal: the same time and same_text."""
    return p[0] == q[0] and same_text(p[1], q[1])


def without(lines, rx):
    """-> (the trace lines (ms, text) whose text the compiled regex rx does not match (re.search), how many it
    matched): the lines trace-except leaves out of the golden and trace-extra out of pdlang's output."""
    kept = [p for p in lines if not rx.search(p[1])]
    return kept, len(lines) - len(kept)


def wrapped_has(lines, text):
    """Does `text` occur in the message the wrapped `lines` make (the refused / warned checks; each line with its
    diagnostic prefix already dropped)? Off a terminal the driver prints each message and each note whole on its
    line (crates/pdlang-driver/src/driver/diag.rs); on a terminal it wraps a long one at a space when one lies in the
    second half of the line, else inside a word (`chunks`), dropping the break's space. So each line break reads as
    a space or as nothing, whichever matches. Inside a line and in `text`, every whitespace run reads as one
    space."""
    words = text.split()
    if not words:
        return True
    brk = "\0"  # a line break: never in a line's text
    joined = brk.join(" ".join(ln.split()) for ln in lines)

    def word(w):  # a break may fall between any two characters of a word
        return f"{brk}?".join(re.escape(c) for c in w)
    return re.search(f"[ {brk}]".join(word(w) for w in words), joined) is not None


def energy(x):
    return sum(s * s for s in x)


def db(x):
    return math.inf if x == math.inf else (-math.inf if x <= 0 else 10 * math.log10(x))


def fmt(x, digits=2):
    return "inf" if x == math.inf else ("-inf" if x == -math.inf else f"{x:.{digits}f}")


def fft(x):
    """Radix-2 FFT of a real list (length a power of two)."""
    n = len(x)
    a = [complex(s) for s in x]
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j |= bit
        if i < j:
            a[i], a[j] = a[j], a[i]
    size = 2
    while size <= n:
        w = cmath.exp(-2j * math.pi / size)
        for start in range(0, n, size):
            wk = 1
            for k in range(size // 2):
                t = wk * a[start + k + size // 2]
                a[start + k + size // 2] = a[start + k] - t
                a[start + k] += t
                wk *= w
        size *= 2
    return a


def spectrum_db(x):
    """Hann-windowed power spectrum in dB over the largest power-of-two prefix of x."""
    n = 1 << (len(x).bit_length() - 1)
    w = [0.5 - 0.5 * math.cos(2 * math.pi * i / (n - 1)) for i in range(n)]
    f = fft([x[i] * w[i] for i in range(n)])
    return [db(abs(c) ** 2) for c in f[: n // 2 + 1]]


def _result_place():
    """Run the `compiles` check on a compiled row, in an empty folder as its current directory, with RESULTS unset and
    with RESULTS=<folder>/r -> [(what it printed, the files the folder then holds, the results file's text)] for each."""
    import subprocess
    import tempfile
    env = {k: v for k, v in os.environ.items() if k != "RESULTS"}
    got = []
    for where in (None, "r"):
        with tempfile.TemporaryDirectory() as t, tempfile.TemporaryDirectory() as io:
            out = os.path.join(io, "x.out")
            open(out, "wb").close()
            with open(os.path.join(io, "x.log"), "w") as f:
                f.write("pdlang-rc 0\n")
            p = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "compiles"),
                                "x", out], capture_output=True, text=True, cwd=t,
                               env=env if where is None else {**env, "RESULTS": os.path.join(t, where)})
            files = sorted(os.path.relpath(os.path.join(d, n), t) for d, _, ns in os.walk(t) for n in ns)
            text = open(os.path.join(t, files[0])).read() if files else None
            got.append((p.stdout, files, text))
    return got


def _run_check(check, log, *params, gold=False, line=False):
    """Run the check script `check` (beside this file) on a row whose .log is `log`, with `params` after its .out
    (and an empty golden with `gold`) -> "PASS" / "FAIL", or with `line` the whole result line (or its output when
    it printed no result line)."""
    import subprocess
    import tempfile
    with tempfile.TemporaryDirectory() as t:
        out = os.path.join(t, "r.out")
        open(out, "wb").close()
        outs = [out]
        if gold:
            outs.append(os.path.join(t, "g.out"))
            open(outs[-1], "wb").close()
        with open(os.path.join(t, "r.log"), "w") as f:
            f.write(log)
        p = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), check), "r",
                            *outs, *params], capture_output=True, text=True, env={**os.environ, "RESULTS": "-"})
    got = p.stdout.split(": ", 1)[-1].strip()
    if got.split(" ", 1)[0] not in ("PASS", "FAIL"):
        return p.stdout + p.stderr
    return got if line else got.split(" ", 1)[0]


def self_test():
    """The cases of same_text / same_line / same_value; True when all pass."""
    cases = [
        ("nan == -nan", same_text("o14: -nan", "o14: nan"), True),
        ("a list of NaNs", same_text("x: nan -nan NaN", "x: -nan nan -nan(ind)"), True),
        ("NaN payloads", same_text("x: nan(0x8000)", "x: -NAN"), True),
        ("-nan != -inf", same_text("x: -nan", "x: -inf"), False),
        ("nan != 0", same_text("x: nan", "x: 0"), False),
        ("-1 != 1", same_text("x: -1", "x: 1"), False),
        ("a symbol ending in -nan", same_text("s: x-nan", "s: xnan"), False),
        ("a symbol ending in -nan is no NaN", same_text("s: x-nan", "s: nan"), False),
        ("a symbol nan2 is no NaN", same_text("s: nan2", "s: nan"), False),
        ("a print label is text", same_text("nan: 1", "-nan: 1"), False),
        ("atom count", same_text("x: nan nan", "x: nan"), False),
        ("spacing", same_text("x:  nan", "x: nan"), False),
        ("equal text", same_text("x: 1 2 foo", "x: 1 2 foo"), True),
        ("same time and NaN", same_line((5.0, "x: -nan"), (5.0, "x: nan")), True),
        ("another time", same_line((5.0, "x: nan"), (5.001, "x: nan")), False),
        ("value: equal text", same_value("x: 1 2 foo", "x: 1 2 foo", 1e-5), True),
        ("value: 1 ulp printed", same_value("c: 0.793701", "c: 0.7937", 1e-5), True),
        ("value: within tol", same_value("x: 1.00001 -3", "x: 1 -3", 1e-5), True),
        ("value: past tol", same_value("x: 1.0001", "x: 1", 1e-5), False),
        ("value: sign", same_value("x: -0.5", "x: 0.5", 1e-5), False),
        ("value: int vs float spelling", same_value("x: 3", "x: 3.0", 1e-5), True),
        ("value: exponent spelling", same_value("x: 1e+06", "x: 1000000", 1e-5), True),
        ("value: NaN vs NaN", same_value("x: -nan 2", "x: nan 2.000001", 1e-5), True),
        ("value: NaN vs a number", same_value("x: nan", "x: 0", 1e-5), False),
        ("value: inf vs a number", same_value("x: inf", "x: 3.40282e+38", 1e-5), False),
        ("value: a different word", same_value("x: 1 foo", "x: 1 bar", 1e-5), False),
        ("value: a label is text", same_value("x1: 1", "x2: 1", 1e-5), False),
        ("value: atom count", same_value("x: 1 1", "x: 1", 1e-5), False),
        ("value: 1_0 is no number", same_value("x: 1_0", "x: 10", 1e-5), False),
        ("audio: NaN vs -NaN", finite_pairs([1.0, math.nan], [1.0, -math.nan])[2:], (0, None)),
        ("audio: finite kept", finite_pairs([1.0, math.nan, 2.0], [1.5, math.nan, 3.0])[:2], ([1.0, 2.0], [1.5, 3.0])),
        ("audio: inf vs inf", finite_pairs([math.inf], [math.inf])[2], 0),
        ("audio: inf vs -inf", finite_pairs([0.0, math.inf], [0.0, -math.inf])[2:], (1, 1)),
        ("audio: NaN vs a number", finite_pairs([math.nan], [0.0])[2], 1),
        ("without: one line out", without([(1.0, "a: 1"), (372.0, "pdlang: choice heap full"), (800.0, "idx: 0")],
                                          re.compile(r"^pdlang: choice heap full")),
         ([(1.0, "a: 1"), (800.0, "idx: 0")], 1)),
        ("without: none matches", without([(1.0, "a: 1")], re.compile("heap"))[1], 0),
        ("without: search, not match", without([(1.0, "x: heap full")], re.compile("heap"))[1], 1),
        ("without: every line", without([(1.0, "e: 1"), (2.0, "e: 2")], re.compile("^e:")), ([], 2)),
        # a wrapped diagnostic (diag.rs `chunks`): a break at a space drops it, a break inside a word adds none
        ("wrapped: one line", wrapped_has(["hvcc rejects it too (ERROR_X)"], "rejects it  too"), True),
        ("wrapped: break at a space", wrapped_has(["hvcc rejects it", "too (ERROR_X)"], "rejects it too"), True),
        ("wrapped: break inside a word",
         wrapped_has(["(use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIG", "NAL_LETS)"],
                     "hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)"), True),
        ("wrapped: break right after a word", wrapped_has(["it too", "(ERROR_X)"], "too (ERROR_X)"), True),
        ("wrapped: two breaks", wrapped_has(["a lo", "ng wo", "rd here"], "a long word here"), True),
        ("wrapped: no space inside a line", wrapped_has(["ERROR_NO TOPLEVEL"], "ERROR_NOTOPLEVEL"), False),
        ("wrapped: no space in the text", wrapped_has(["rejects it too"], "rejectsit too"), False),
        ("wrapped: another word", wrapped_has(["ERROR_NO_TOPLEVEL_SIG", "NAL_LETS"], "ERROR_NO_TOPLEVEL_SIGNALS"),
         False),
        ("wrapped: a regex character is text", wrapped_has(["inlet~ (or) outlet~"], "inlet~ (or) outlet~"), True),
        ("wrapped: a regex character is no pattern", wrapped_has(["ab"], "a."), False),
    ]
    # The refused / warned scripts themselves on the driver's logs (each message whole on its line, each note a fact of
    # its own) and on a log copied from a terminal, whose message the driver wrapped inside a word.
    path = "/a/long/worktree/path/tests/patches/ctlvec/p.pd"
    refused_log = (f"{path}:3:1: error: top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): "
                   "hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)\n#X obj 10 10 inlet~;\n^\n"
                   f"{path}:3:1: note: object 0 is [inlet~] at canvas position (10, 10)\npdlang-rc 15\n")
    warned_log = (f"{path}:2:1: warning: an unconnected tabread with no array name has no effect [-Wdropped-box]\n"
                  "#X obj 10 40 tabread;\n^\n"
                  f"{path}:2:1: note: object 1 is [tabread] at canvas position (10, 40)\npdlang-rc 0\n")
    term_log = (f"{path}:2:1: warning: an unconnected tabread with no arr\n"
                "                    ay name has no effect [-Wdropped-box]\npdlang-rc 0\n")
    cases += [
        ("refused: the whole message",
         _run_check("refused", refused_log, "hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)"), "PASS"),
        ("refused: across spaces", _run_check("refused", refused_log, "(use adc~ and dac~): hvcc"), "PASS"),
        ("refused: a note's fact", _run_check("refused", refused_log, "[inlet~] at canvas position"), "PASS"),
        ("refused: another text", _run_check("refused", refused_log, "ERROR_NO_TOPLEVEL_SIGNAL_LET)"), "FAIL"),
        ("refused: a compiled patch", _run_check("refused", warned_log, "tabread"), "FAIL"),
        ("warned: the whole message", _run_check("warned", warned_log, "with no array name has no effect"), "PASS"),
        ("warned: a note's fact", _run_check("warned", warned_log, "[tabread] at canvas position"), "PASS"),
        ("warned: another text", _run_check("warned", warned_log, "no arrays name"), "FAIL"),
        ("warned: a refused patch", _run_check("warned", refused_log, "hvcc"), "FAIL"),
        ("refused: a terminal's break inside a word", _run_check("refused", refused_log.replace("SIGNAL_LETS",
         "SIG\n" + " " * 20 + "NAL_LETS"), "(ERROR_NO_TOPLEVEL_SIGNAL_LETS)"), "PASS"),
        ("warned: a terminal's break is not a warning line", _run_check("warned", term_log, "no array name"), "FAIL"),
    ]
    # A render tools/render.sh killed at RENDER_TIMEOUT: every check fails naming the limit, whatever the compile did.
    hung_log = warned_log + "render-timeout 10\n"
    hung = "FAIL render-timeout: r ran past the 10 s limit (RENDER_TIMEOUT) and was killed"
    cases += [
        ("timeout: warned", _run_check("warned", hung_log, "with no array name has no effect", line=True), hung),
        ("timeout: refused", _run_check("refused", hung_log, "tabread", line=True), hung),
        ("timeout: compiles", _run_check("compiles", hung_log, line=True), hung),
        ("timeout: compiles without it", _run_check("compiles", warned_log), "PASS"),
        ("timeout: exact", _run_check("exact", hung_log, gold=True, line=True), hung),
        ("timeout: exact without it", _run_check("exact", warned_log, gold=True), "PASS"),
        ("timeout: trace", _run_check("trace", hung_log, gold=True, line=True), hung),
    ]
    # A check run by hand prints its line and leaves no file; the suite's RESULTS=<dir> gets the file and no output.
    by_hand, in_dir = _result_place()
    cases += [
        ("result: RESULTS unset prints the line, no file", by_hand, ("x compiles: PASS compiled (rc 0)\n", [], None)),
        ("result: RESULTS=<dir> writes <dir>/<row>.<check>", in_dir, ("", ["r/x.compiles"], "PASS compiled (rc 0)\n")),
    ]
    bad = [name for name, got, want in cases if (bool(got) if isinstance(want, bool) else got) != want]
    for name in bad:
        print(f"_dsp self-test FAIL: {name}")
    print(f"_dsp self-test: {len(cases) - len(bad)}/{len(cases)} passed")
    return not bad


if __name__ == "__main__":
    if sys.argv[1:] != ["--self-test"]:
        sys.exit("usage: _dsp.py --self-test")
    sys.exit(0 if self_test() else 1)
