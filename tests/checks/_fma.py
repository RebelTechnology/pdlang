"""The fused multiply-add and fast-math rules of the `fma` check (tests/README.md "The forms sig leg in the suite"),
copied from tests/tools/sweep.py with their self-test cases (test_sweep.py and test_sweep_fma.py beside it), so the
suite imports none of the end-to-end runners' modules.

Standard library only; the rules that read an object or count the fmas LLVM keeps run the CI image's LLVM tools
(`opt`, `llvm-objdump`; the self-test also `llc`), as tests/tools/sweep.py does.

    python3 _fma.py --hvcc <C dir>     hvcc's facts of the C in <C dir> (tests/oracle/hvcc_gen.py's <out>/c), three
                                       lines: `fma_calls <n>`, `dead <d>`, `status <ok | fallback: why>`
    python3 _fma.py --self-test        the rules' cases (the `tests` leg runs it)

The rules:
- fma count (fma_count_error): the `llvm.fma.f32` calls of the row's lowering (its IR at -O0) equal hvcc's
  `__hv_fma_f` calls in Heavy_heavy.c*; where hvcc keeps fmas on signal chains that reach no output (hvcc_dead_fmas,
  a backward liveness pass over process()'s signal section), pdlang's count lies in [live, all].
- fast-math (C4; c4_errors): no fast-math flag and no unsafe-fp function attribute in the -O0 IR; none of
  reassoc / contract / afn / arcp / fast and no unsafe-fp attribute in the -O2 IR (nnan / ninf / nsz that LLVM
  infers from proven facts are allowed there).
- ARM (arm_fma_check, ir_surviving_fmas): the object's `vfma.f32` count equals the fmas left in its -O2 IR after
  `opt -passes=function(early-cse,instsimplify,dce)`, minus those with a literal +-1.0 multiplicand (x * +-1 is
  exact: nothing to fuse); and no `.f64` instruction (the Cortex-M4F has single-precision floats only).
- wasm32: no call of pdlang's correctly rounded fma helper, `pdlang.fmaf.cr`.
"""
import re
import shutil
import subprocess
import sys
from pathlib import Path

FM = re.compile(r"\b(fast|reassoc|contract|afn|nnan|ninf|nsz|arcp)\b")
FP_OP_RE = re.compile(r"= (fadd|fsub|fmul|fdiv|frem|fneg|fcmp|call|select|phi|fptrunc|fpext|uitofp|sitofp)\b")
FM_O2_BANNED = re.compile(r"\b(fast|reassoc|contract|afn|arcp)\b")
FP_ATTR_RE = re.compile(r'"(unsafe-fp-math|no-nans-fp-math|no-infs-fp-math|no-signed-zeros-fp-math)"="true"')
FMA_CALL = "call float @llvm.fma.f32("
FMA_CALL_RE = re.compile(r"call float @llvm\.fma\.f32\(([^)]*)\)")
HELPER = "pdlang.fmaf.cr"
SURVIVING_FMA_PASSES = "function(early-cse,instsimplify,dce)"


def fp_flag_lines(ll, fm=FM):
    """Lines of IR whose floating-point operation (or call) carries a fast-math flag that `fm` matches."""
    n = 0
    for line in ll.splitlines():
        s = line.strip()
        if FP_OP_RE.search(s) or s.startswith("call"):
            if fm.search(s.split("@")[0] if "call" in s else s):
                n += 1
    return n


def fp_attr_lines(ll):
    """Lines of IR (attribute groups, function headers) setting an unsafe-fp function attribute to "true"."""
    return sum(1 for line in ll.splitlines() if FP_ATTR_RE.search(line))


def c4_errors(lab, ll0, ll2):
    """The fast-math check on one build: `ll0` its -O0 IR, `ll2` its -O2 IR -> the error texts (none: a pass)."""
    out = []
    n0 = fp_flag_lines(ll0) + fp_attr_lines(ll0)
    n2 = fp_flag_lines(ll2, FM_O2_BANNED) + fp_attr_lines(ll2)
    if n0:
        out.append(f"{lab}: {n0} -O0 IR lines with fast-math flags or unsafe-fp attributes")
    if n2:
        out.append(f"{lab}: {n2} -O2 IR lines with reassoc/contract/afn/arcp/fast or unsafe-fp attributes")
    return out


def is_unit_literal(tok):
    """True for a literal +1.0 / -1.0 float operand (decimal, `f0x` float bits or 0x double bits)."""
    tok = tok.strip()
    try:
        if re.fullmatch(r"-?\d+(\.\d*)?([eE][+-]?\d+)?", tok):
            return abs(float(tok)) == 1.0
        if tok.lower().startswith("f0x"):
            return int(tok[3:], 16) in (0x3F800000, 0xBF800000)
        if tok.lower().startswith("0x"):
            return int(tok[2:], 16) in (0x3FF0000000000000, 0xBFF0000000000000)
    except ValueError:
        pass
    return False


def ir_surviving_fmas(ll):
    """The `llvm.fma.f32` calls left in the IR text `ll` after LLVM's own constant folding (instsimplify), dead-code
    elimination (dce) and common-subexpression elimination (early-cse), not counting one with a literal +1.0 / -1.0
    multiplicand: what any compiler has to fuse. No memory promotion, loop pass or target information, so it cannot
    invent a fusion or hide a lost one. Raises RuntimeError when `opt` is missing or rejects the text."""
    try:
        p = subprocess.run(["opt", "-S", "-passes=" + SURVIVING_FMA_PASSES, "-o", "-", "-"],
                           input=ll, capture_output=True, text=True)
    except OSError as e:
        raise RuntimeError(f"cannot count surviving fmas: opt not runnable ({e})")
    if p.returncode:
        first = (p.stderr.strip().splitlines() or [""])[0][:200]
        raise RuntimeError(f"cannot count surviving fmas: opt rc={p.returncode}: {first}")
    unit = 0
    for m in FMA_CALL_RE.finditer(p.stdout):
        ops = [o.strip().split(None, 1)[-1] for o in m.group(1).split(",")]
        if len(ops) == 3 and (is_unit_literal(ops[0]) or is_unit_literal(ops[1])):
            unit += 1
    return p.stdout.count(FMA_CALL) - unit


def arm_fma_check(ll, dis, surviving):
    """(vfma, IR fmas, IR fmas the backend need not emit, error or None): the object's `vfma.f32` count (`dis`, its
    llvm-objdump -d) against `surviving` (ir_surviving_fmas of its -O2 IR `ll`)."""
    irfma = ll.count(FMA_CALL)
    vfma = dis.count("vfma.f32")
    gone = irfma - surviving
    if vfma == surviving:
        return vfma, irfma, gone, None
    more = f" - {gone} folded / unused / duplicate" if gone else ""
    return vfma, irfma, gone, f"vfma.f32 {vfma} != IR fma {irfma}{more} ({surviving} expected)"


# hvcc keeps signal chains that reach no output in its process() loop (a `throw~` with no `catch~`, an `s~` with no
# `r~`, an `osc~` whose consumer it pruned) with their __hv_fma_f calls; pdlang does not lower them, and may keep a
# chain hvcc keeps dead. So the count is live <= pdlang <= all, live = all minus the fmas of process()'s signal section
# that a backward liveness pass proves dead: the section is the statements between `// process all signal functions`
# and `// save output vars`, each `__hv_<op>(<args>);` with args VIf(B) (read), VOf(B) (write), &sX (a state object) or
# a numeric literal (anything else, a buffer other than ZERO / I<n> / O<n> read before it is written, or no section:
# the rule falls back to the plain count, dead = 0); live at the end: O<n>; roots: every state object referenced
# outside the section other than by its own `*_init(&sX` call; least fixpoint: a statement is live iff it writes a live
# buffer or references a live state object, and then makes its read buffers and state objects live.
SIG_SECTION_RE = re.compile(r"// process all signal functions\n(.*?)\n[ \t]*// save output vars", re.S)
SIG_STMT_RE = re.compile(r"^(__hv_\w+)\((.*)\);$")
SIG_ARG_RE = re.compile(r"^(?:V([IO])([fi])\((\w+)\)|&(s\w+)|this|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?f?)$")
SIG_FREE_BUF_RE = re.compile(r"^(ZERO|[IO]\d+)$")
# hvcc names every object with a fresh random 8-character id at each build; a fallback status names none.
HVCC_ID_RE = re.compile(r"\b([sc][A-Z][A-Za-z0-9]*)_[A-Za-z0-9]{8}(?![A-Za-z0-9])")


def hvcc_name_free(text):
    """`text` with every hvcc random object id replaced by `<id>` (`sSample_YnCnM9qp` -> `sSample_<id>`)."""
    return HVCC_ID_RE.sub(r"\1_<id>", text)


def hvcc_dead_fmas(cpp):
    """(dead __hv_fma_f count, status) of hvcc's Heavy_heavy.cpp text; status 'ok' or 'fallback: <why>' (dead 0)."""
    m = SIG_SECTION_RE.search(cpp)
    if not m:
        return 0, "fallback: no signal section"
    stmts = []
    for raw in m.group(1).splitlines():
        s = raw.strip()
        if not s:
            continue
        sm = SIG_STMT_RE.match(s)
        fn = hvcc_name_free(s.split("(", 1)[0])[:60]
        if not sm:
            return 0, f"fallback: unparsed statement {fn!r}"
        ins, outs, states = set(), set(), set()
        for a in (x.strip() for x in sm.group(2).split(",")) if sm.group(2).strip() else ():
            am = SIG_ARG_RE.match(a)
            if not am:
                return 0, f"fallback: unparsed argument {hvcc_name_free(a)[:40]!r} in {fn!r}"
            if am.group(1) == "I":
                ins.add(am.group(3))
            elif am.group(1) == "O":
                outs.add(am.group(3))
            elif am.group(4):
                states.add(am.group(4))
        stmts.append((sm.group(1), ins, outs, states))
    outside = cpp[:m.start()] + cpp[m.end():]
    all_states = set().union(*(st[3] for st in stmts)) if stmts else set()
    roots = {x for x in all_states
             if len(re.findall(r"\b" + re.escape(x) + r"\b", outside))
             > len(re.findall(r"_init\w*\(&" + re.escape(x) + r"\b", outside))}
    live_states = set(roots)
    while True:
        live = [False] * len(stmts)
        bufs = {b for st in stmts for b in st[1] | st[2] if re.fullmatch(r"O\d+", b)}
        grown = set(live_states)
        for i in range(len(stmts) - 1, -1, -1):
            _, ins, outs, states = stmts[i]
            if outs & bufs or states & grown:
                live[i] = True
                bufs = (bufs - outs) | ins
                grown |= states
        if grown == live_states:
            break
        live_states = grown
    if any(not SIG_FREE_BUF_RE.match(b) for b in bufs):
        return 0, f"fallback: buffers read before written {sorted(bufs)}"
    return sum(1 for i, st in enumerate(stmts) if st[0] == "__hv_fma_f" and not live[i]), "ok"


def fma_count_error(lab, pdlang_fma, hvfma, dead):
    """The fma-count rule (None: a pass): pdlang == hvcc, or live <= pdlang <= all when hvcc has `dead` fmas."""
    live = hvfma - dead
    if not dead:
        return None if pdlang_fma == hvfma else f"{lab}: llvm.fma.f32 {pdlang_fma} != hvcc __hv_fma_f {hvfma}"
    if live <= pdlang_fma <= hvfma:
        return None
    return f"{lab}: llvm.fma.f32 {pdlang_fma} outside hvcc __hv_fma_f [live {live}, all {hvfma}]"


def hvcc_facts(cdir):
    """hvcc's facts of its C in `cdir`: (fma calls over Heavy_heavy.c*, dead count, status)."""
    files = sorted(Path(cdir).glob("Heavy_heavy.c*"))
    if not files:
        raise SystemExit(f"_fma.py: no Heavy_heavy.c* in {cdir}")
    calls = sum(f.read_text().count("__hv_fma_f(") for f in files)
    dead, status = hvcc_dead_fmas((Path(cdir) / "Heavy_heavy.cpp").read_text())
    return calls, dead, status


def read_facts(path):
    """-> (fma calls, dead, status) of a file hvcc_facts' command line wrote."""
    kv = dict(ln.split(" ", 1) for ln in Path(path).read_text().splitlines() if " " in ln)
    return int(kv["fma_calls"]), int(kv["dead"]), kv["status"]


# --- self-test -------------------------------------------------------------------------------------------------------
DECL = "declare float @llvm.fma.f32(float, float, float)\n"


def _module(body, ret):
    return DECL + "define float @f(float %a, float %b, float %c) {\n" + body + f"  ret float {ret}\n}}\n"


_LIVE2 = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                 "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n", "%s2")
_LIVE1 = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n", "%s1")
_DEAD = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
                "  %d = call float @llvm.fma.f32(float %a, float %a, float %c)\n"
                "  %d2 = fsub float 0.000000e+00, %d\n", "%s2")
_CONST = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                 "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
                 "  %m = fmul float 2.000000e+00, 3.000000e+00\n"
                 "  %k = call float @llvm.fma.f32(float %m, float 4.000000e+00, float 5.000000e+00)\n"
                 "  %r = fadd float %s2, %k\n", "%r")
_DUP = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
               "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
               "  %s3 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
               "  %r = fadd float %s2, %s3\n", "%r")
_UNIT = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
                "  %u1 = call float @llvm.fma.f32(float %s2, float 1.000000e+00, float %c)\n"
                "  %u2 = call float @llvm.fma.f32(float -1.000000e+00, float %u1, float %c)\n", "%u2")
# the second fma spelled fmul + fadd (strict FP: the backend must not fuse it): one fusion really lost
_LOST = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                "  %m = fmul float %s1, %b\n"
                "  %s2 = fadd float %m, %c\n", "%s2")


def _hv_cpp(body, outside=""):
    """A minimal Heavy_heavy.cpp around a signal section (hvcc's generated layout)."""
    return ("Heavy_heavy::Heavy_heavy(double sampleRate) {\n" + outside + "}\n"
            "int Heavy_heavy::process(float **inputBuffers, float **outputBuffers, int n) {\n"
            "      for (int n = 0; n < n4; n += HV_N_SIMD) {\n"
            "        __hv_zero_f(VOf(O0));\n        __hv_zero_f(VOf(O1));\n"
            "        // process all signal functions\n"
            + "".join("        " + line + "\n" for line in body.strip().splitlines())
            + "        // save output vars to output buffer\n"
            "      }\n}\n")


_OSC = """__hv_phasor_k_f(&sPhasor_{p}, VOf(Bf0));
__hv_var_k_f(VOf(Bf1), 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f);
__hv_mul_f(VIf(Bf0), VIf(Bf1), VOf(Bf1));
__hv_var_k_f(VOf(Bf4), -0.166666666666667f, -0.166666666666667f, 1e-05f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f);
__hv_fma_f(VIf(Bf0), VIf(Bf4), VIf(Bf1), VOf(Bf1));
__hv_fma_f(VIf(Bf0), VIf(Bf4), VIf(Bf1), VOf(Bf1));
"""
_INIT = ("  numBytes += sPhasor_k_init(&sPhasor_a, 220.7f, sampleRate);\n"
         "  numBytes += sPhasor_k_init(&sPhasor_b, 331.3f, sampleRate);\n"
         "  numBytes += sVarf_init(&sVarf_x, 0.0f, 0.0f, false);\n")
_LIVE_TAIL = _OSC.format(p="b") + "__hv_add_f(VIf(Bf1), VIf(O0), VOf(O0));\n"


def _arm_dis(ll):
    """llvm-objdump -d of the Cortex-M4F object llc makes of `ll` (the backend pdlang's thumbv7em build uses)."""
    import tempfile
    with tempfile.TemporaryDirectory() as d:
        src, obj = Path(d, "m.ll"), Path(d, "m.o")
        src.write_text(ll)
        c = subprocess.run(["llc", "-mtriple=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-O2", "-filetype=obj",
                            "-o", str(obj), str(src)], capture_output=True, text=True)
        assert c.returncode == 0, c.stderr
        return subprocess.run(["llvm-objdump", "-d", str(obj)], capture_output=True, text=True).stdout


def self_test():
    """The rules' cases; True when all pass. The opt / llc cases need the CI image's LLVM tools."""
    fails = []

    def eq(what, got, want):
        if got != want:
            fails.append(f"{what}: got {got!r}, want {want!r}")

    def has(what, got, part):
        if got is None or part not in got:
            fails.append(f"{what}: {part!r} not in {got!r}")

    # fast-math
    eq("O0 clean", c4_errors("x", "  %a = fadd float %b, %c\n", ""), [])
    eq("O0 nnan", len(c4_errors("x", "  %a = fadd nnan float %b, %c\n", "")), 1)
    eq("O0 call flag", len(c4_errors("x", "  %a = call fast float @llvm.sqrt.f32(float %b)\n", "")), 1)
    eq("O2 nnan allowed", c4_errors("x", "", "  %a = fmul nnan nsz float %b, %c\n"), [])
    has("O2 contract", " ".join(c4_errors("x", "", "  %a = fmul contract float %b, %c\n")), "-O2 IR lines")
    has("O2 reassoc select", " ".join(c4_errors("x", "", "  %s = select reassoc i1 %c, float %a, float %b\n")),
        "-O2 IR lines")
    has("attribute", " ".join(c4_errors("x", "", 'attributes #0 = { "unsafe-fp-math"="true" }\n')), "-O2 IR lines")
    eq("attribute false", c4_errors("x", 'attributes #0 = { "unsafe-fp-math"="false" }\n', ""), [])
    # the unit literal and the fma count rule
    for tok in ("1.000000e+00", "-1.000000e+00", "1.0", "-1", "f0x3F800000", "f0xBF800000", "0x3FF0000000000000",
                "0xBFF0000000000000"):
        eq(f"unit {tok}", is_unit_literal(tok), True)
    for tok in ("2.000000e+00", "0.000000e+00", "%x", "f0x3F800001", "1.000001", "0x3FF0000000000001", "f0xZZ", ""):
        eq(f"not unit {tok}", is_unit_literal(tok), False)
    eq("count equal", fma_count_error("n", 4, 4, 0), None)
    eq("count short", fma_count_error("n", 2, 4, 0), "n: llvm.fma.f32 2 != hvcc __hv_fma_f 4")
    eq("count over", fma_count_error("n", 5, 4, 0) is None, False)
    for n in (2, 3, 4):
        eq(f"dead bound {n}", fma_count_error("n", n, 4, 2), None)
    for n in (0, 1, 5):
        has(f"dead bound {n}", fma_count_error("n", n, 4, 2), "outside hvcc __hv_fma_f [live 2, all 4]")
    # hvcc's dead chains
    eq("throw without catch", hvcc_dead_fmas(_hv_cpp(_OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n"
                                                     + _LIVE_TAIL, _INIT)), (2, "ok"))
    eq("pruned consumer", hvcc_dead_fmas(_hv_cpp(_OSC.format(p="a") + _LIVE_TAIL, _INIT)), (2, "ok"))
    eq("send with reader", hvcc_dead_fmas(_hv_cpp(_OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n"
                                                  + _LIVE_TAIL + "__hv_varread_f(&sVarf_x, VOf(Bf2));\n"
                                                  "__hv_add_f(VIf(Bf2), VIf(O1), VOf(O1));\n", _INIT)), (0, "ok"))
    eq("root outside", hvcc_dead_fmas(_hv_cpp(_OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n"
                                              + _LIVE_TAIL, _INIT + "  cSnapshot_read(&Context(_c)->sVarf_x, m);\n")),
       (0, "ok"))
    eq("all live", hvcc_dead_fmas(_hv_cpp(_LIVE_TAIL, _INIT)), (0, "ok"))
    eq("snapshot reader", hvcc_dead_fmas(_hv_cpp(
        _OSC.format(p="a") + "__hv_sample_f(this, &sSample_a, VIf(Bf1), &sSample_a_sendMessage);\n" + _LIVE_TAIL,
        _INIT + "  sSample_a_sendMessage(_c, 0, m);\n")), (0, "ok"))
    for body in (_OSC.format(p="a") + _LIVE_TAIL + "if (x) { y(); }\n",
                 _OSC.format(p="a") + _LIVE_TAIL + "__hv_foo_f(VIf(Bf1), n + 1);\n",
                 "__hv_add_f(VIf(Bf3), VIf(O0), VOf(O0));\n" + _OSC.format(p="a") + _LIVE_TAIL):
        d, why = hvcc_dead_fmas(_hv_cpp(body, _INIT))
        eq("fallback dead", d, 0)
        eq("fallback status", why.startswith("fallback"), True)
    eq("no section", hvcc_dead_fmas("no signal section here"), (0, "fallback: no signal section"))
    eq("name free", hvcc_name_free("&sSample_YO5KN7x0_sendMessage"), "&sSample_<id>_sendMessage")
    tools = all(shutil.which(t) for t in ("opt", "llc", "llvm-objdump"))
    if tools:
        try:
            ir_surviving_fmas("this is not LLVM IR\n")
            fails.append("garbage IR: no RuntimeError")
        except RuntimeError:
            pass
        eq("no fma", ir_surviving_fmas("define float @f(float %a) {\n  ret float %a\n}\n"), 0)
        for a, b, c, n in (("%x", "1.0", "%y", 0), ("1.0", "%x", "%y", 0), ("%x", "-1.0", "%y", 0),
                           ("-1.0", "%x", "%y", 0), ("%x", "%y", "1.0", 1), ("%x", "2.0", "%y", 1)):
            text = (DECL + "define float @f(float %x, float %y) {\n"
                    f"  %r = call float @llvm.fma.f32(float {a}, float {b}, float {c})\n  ret float %r\n}}\n")
            eq(f"unit multiplicand {a} {b} {c}", ir_surviving_fmas(text), n)
        # each cause of a missing vfma, as the real ARM backend treats it, is predicted exactly
        for what, ll, ir, surv in (("two live", _LIVE2, 2, 2), ("unused result", _DEAD, 3, 2),
                                   ("constant through arithmetic", _CONST, 3, 2), ("one value", _DUP, 3, 2),
                                   ("unit multiplicand", _UNIT, 4, 2)):
            dis = _arm_dis(ll)
            eq(f"{what}: backend vfma", dis.count("vfma.f32"), surv)
            eq(f"{what}: rule", arm_fma_check(ll, dis, ir_surviving_fmas(ll)), (surv, ir, ir - surv, None))
        # mutations: each must fail
        has("lost fusion", arm_fma_check(_LIVE2, _arm_dis(_LOST), ir_surviving_fmas(_LIVE2))[3],
            "vfma.f32 1 != IR fma 2")
        has("extra vfma", arm_fma_check(_LIVE1, _arm_dis(_LIVE2), ir_surviving_fmas(_LIVE1))[3],
            "vfma.f32 2 != IR fma 1")
        two = _UNIT.replace("float %s2, float 1.000000e+00", "float %s2, float 2.000000e+00")
        has("unit made two", arm_fma_check(two, _arm_dis(_UNIT), ir_surviving_fmas(two))[3], "vfma.f32 2 != IR fma 4")
        used = _module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                       "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
                       "  %d = call float @llvm.fma.f32(float %a, float %a, float %c)\n"
                       "  %r = fsub float %s2, %d\n", "%r")
        has("dead made live", arm_fma_check(used, _arm_dis(_DEAD), ir_surviving_fmas(used))[3],
            "vfma.f32 2 != IR fma 3")
        distinct = _DUP.replace("%s3 = call float @llvm.fma.f32(float %a, float %b, float %c)",
                                "%s3 = call float @llvm.fma.f32(float %a, float %c, float %b)")
        has("duplicate made distinct", arm_fma_check(distinct, _arm_dis(_DUP), ir_surviving_fmas(distinct))[3],
            "vfma.f32 2 != IR fma 3")
    for f in fails:
        print(f"_fma.py self-test: FAIL {f}")
    print(f"_fma.py self-test: {'PASS' if not fails else 'FAIL'} ({len(fails)} failing; LLVM tool cases "
          f"{'run' if tools else 'skipped: opt / llc / llvm-objdump not on PATH'})")
    return not fails


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        sys.exit(0 if self_test() else 1)
    if len(sys.argv) == 3 and sys.argv[1] == "--hvcc":
        n, d, s = hvcc_facts(sys.argv[2])
        print(f"fma_calls {n}\ndead {d}\nstatus {s}")
        sys.exit(0)
    sys.stderr.write("usage: _fma.py --hvcc <C dir> | --self-test\n")
    sys.exit(2)
