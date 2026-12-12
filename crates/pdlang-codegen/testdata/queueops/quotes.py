#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt ((a) run-time control into the signal graph WITHOUT a host
parameter, (b) every hvcc ControlBinop / ControlUnop evaluated on the run-time control queue).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Prints the hvcc source lines the queue's operators rely on, verbatim with line numbers. Each block is (tag, file, first,
last, why, anchor). A block whose first line no longer contains its anchor text is reported as STALE (a moved hvcc pin
is caught); exit 1 then. (paramsig-cycle59/quotes.py shape.) Block X1 is a deterministic GREP (every line of hv2ir /
ir2c that mentions `extern`), the evidence that nothing but the receive / send / table / metadata code depends on an
extern. hvcc's GENERATED C of witch-template.pd and of j44 / j44b is in hvcc_gen_C.txt (gen_c.py runs hvcc itself).
"""
import os
import re
import sys
from pathlib import Path

if len(sys.argv) > 1:
    H, H_SHOWN = Path(sys.argv[1]), sys.argv[1]
elif os.environ.get("PDLANG_HVCC_SRC"):
    H, H_SHOWN = Path(os.environ["PDLANG_HVCC_SRC"]), "$PDLANG_HVCC_SRC"
else:
    sys.stderr.write("quotes.py: PDLANG_HVCC_SRC (the hvcc checkout) is not set and no HVCC_ROOT given\n")
    sys.exit(2)
P = "hvcc/interpreters/pd2hv/"
L = P + "libs/pd/"
S = "hvcc/generators/ir2c/static/"
G = "hvcc/generators/ir2c/"
V = "hvcc/core/hv2ir/"

BLOCKS = [
    # --- the run-time evaluation (HV_SIMD_NONE and every other mode: these are plain scalar C) -----------------
    ("B1", S + "HvControlBinop.c", 24, 61,
     "cBinop_perform_op, EVERY control binop hvcc evaluates at run time, f32: + - * ; `/` = (k != 0) ? f/k : 0; "
     "INT_DIV `ik = (int) k; ik != 0 ? (float)(((int) f) / ik) : 0`; MOD_BIPOLAR (`%`) the same with C `%` (sign of "
     "the dividend, truncation); MOD_UNIPOLAR (`mod`) `f = (k == 0.0f) ? 0 : (float)((int) f % (int) k); (f < 0) ? f "
     "+ fabsf(k) : f` -- NB the test is on the FLOAT k, so 0 < |k| < 1 makes `(int) k` = 0 and `%` divides by zero "
     "(C UB, x86 SIGFPE); `<<` `>>` `&` `^` `|` on (int) casts; the comparisons 1.0f / 0.0f; `&&` / `||` on == 0.0f; "
     "hv_max_f / hv_min_f; POW (f > 0) ? powf : 0; ATAN2 (f == 0 && k == 0) ? 0 : atan2f(f, k)",
     "static float cBinop_perform_op(BinopType op, float f, float k) {"),
    ("B2", S + "HvControlBinop.c", 63, 100,
     "cBinop_onMessage (stateful, both inlets wired: inlet 0 float -> element 1 if a float replaces k, then "
     "perform_op(f, k) out; inlet 1 float -> k) and cBinop_k_onMessage (the `_k` form, k a constant: element 1 if a "
     "float is used for THIS message only); a bang / symbol in element 0 sends nothing",
     "void cBinop_onMessage(HeavyContextInterface *_c, ControlBinop *o, BinopType op, int letIn,"),
    ("U1", S + "HvControlUnop.c", 19, 51,
     "cUnop_onMessage, EVERY control unop at run time, f32, element 0 a float only: sin sinh cos cosh tan tanh asin "
     "asinh acos acosh atan atanh exp abs via hv_*_f; SQRT / LOG `(f > 0) ? .. : 0`; LOG2 / LOG10 `(f > 0) ? (K * "
     "logf(f)) : 0` with the float literals 1.442695040888963f / 0.434294481903252f; ceil floor round",
     "void cUnop_onMessage(HeavyContextInterface *_c, UnopType op, const HvMessage *m,"),
    ("H1", S + "HvUtils.h", 234, 258,
     "the hv_*_f the two switches call: plain libm (fmaxf fminf sinf sinhf cosf coshf tanf tanhf asinf asinhf acosf "
     "acoshf atanf atanhf atan2f expf fabsf sqrtf logf ceilf floorf roundf powf), outside any HV_SIMD_* branch, so "
     "HV_SIMD_NONE (and every SIMD mode) calls libm. D-OP1: pdlang calls the same libm (nobuiltin) or the exact LLVM "
     "intrinsic (fabs, sqrt, floor, ceil, minnum / maxnum = IEEE fminf / fmaxf)",
     "#define hv_max_f(a, b) fmaxf(a, b)"),
    # --- how the vanilla object names reach them -----------------------------------------------------------------
    ("M1", P + "PdBinopObject.py", 28, 57,
     "pd2hv: the vanilla control binop names (incl. `mod`, `%`, `<<`, `>>`, `&`, `&&`, `|`, `||`, `pow`) map to the "
     "heavy binop of the same spelling (no `div` / `atan2` here: those are libs/pd abstractions, L3 / L4)",
     "__PD_HEAVY_DICT_PD = {"),
    ("M2", V + "HLangBinop.py", 27, 51,
     "hv2ir: heavy binop -> IR objects; `mod` -> __unimod / __unimod_k, `%` -> __bimod / __bimod_k, `>>` / `<<` -> "
     "__shiftright / __shiftleft, `atan2` -> __atan2; the plain name = both inlets wired (stateful), `_k` = constant k",
     "__HEAVY_DICT = {"),
    ("M3", G + "ControlBinop.py", 23, 73,
     "ir2c: IR binop -> the C enum the generated message function passes to cBinop_onMessage / cBinop_k_onMessage "
     "(__unimod -> HV_BINOP_MOD_UNIPOLAR, __bimod -> HV_BINOP_MOD_BIPOLAR, __intdiv -> HV_BINOP_INT_DIV, ...). "
     "`__^` (XOR), `__==`, `__!=` are reachable from no HLangBinop entry (M2 has no `^`)",
     "__OPERATION_DICT = {"),
    ("M4", V + "HLangUnop.py", 26, 49,
     "hv2ir: heavy unop names; reached from Pd ONLY through the libs/pd abstractions (L1..L8, each a `pd @hv_obj __x` "
     "sub-patch) or an explicit `pd @hv_obj <name>` sub-patch spelling; asin / acos / sinh / ... have no libs/pd "
     "abstraction, so a vanilla patch reaches them only as `pd @hv_obj asin` (pdlang's front end lowers that spelling "
     "only for log2 / log10, unchanged this cycle)",
     "__HEAVY_DICT = {"),
    ("M5", G + "ControlUnop.py", 24, 46,
     "ir2c: IR unop -> HV_UNOP_* (no `__wrap`: wrap is the L5 abstraction, no `__round` in M4: ROUND is unreachable)",
     "__OPERATION_DICT = {"),
    ("L1", L + "sin.pd", 1, 9, "vanilla `sin` = inlet -> pd @hv_obj __sin -> outlet (cos.pd / tan.pd / atan.pd / "
     "log.pd / abs.pd are the same shape with __cos / __tan / __atan / __log / __abs)", "#N canvas"),
    ("L2", L + "sqrt.pd", 1, 9, "vanilla `sqrt` = pd @hv_obj __sqrt", "#N canvas"),
    ("L3", L + "div.pd", 1, 13, "vanilla `div` = pd @hv_obj __intdiv $1, BOTH inlets wired (stateful), k default 1",
     "#N canvas"),
    ("L4", L + "atan2.pd", 1, 12, "vanilla `atan2` = pd @hv_obj __atan2, both inlets wired (no $1: no creation arg)",
     "#N canvas"),
    ("L5", L + "wrap.pd", 1, 21,
     "vanilla `wrap` = __cast_f -> [t a a]: RIGHT outlet first -> __floor -> [-] inlet 1 (k), then LEFT -> [-] "
     "inlet 0: out = x - floorf(x), the f32 subtraction", "#N canvas"),
    ("L6", L + "exp.pd", 1, 11,
     "vanilla `exp` = [min 87.3365] (cBinop_k_onMessage: a list's element 1 replaces 87.3365 for that message) -> "
     "pd @hv_obj __exp", "#N canvas"),
    ("L7", L + "log.pd", 1, 9, "vanilla `log` = pd @hv_obj __log", "#N canvas"),
    ("L8", L + "abs.pd", 1, 9, "vanilla `abs` = pd @hv_obj __abs", "#N canvas"),
    # --- does anything depend on an extern? ---------------------------------------------------------------------
    ("V6", V + "HLangReceive.py", 40, 57,
     "the only extern-dependent graph rewrite on the receive side: a receive with no outlet connection is REMOVED "
     "(cycle 58 V6). A CONNECTED extern receive (j44b's `r Dummy @hv_param`) stays; nothing else changes",
     "def reduce(self) -> Optional[tuple]:"),
]

GREP_DIRS = ("hvcc/core/hv2ir", "hvcc/generators/ir2c")


def grep_extern() -> list:
    out = []
    for d in GREP_DIRS:
        for f in sorted((H / d).glob("*.py")):
            for i, ln in enumerate(f.read_text().splitlines(), 1):
                if re.search(r"\bextern\b", ln):
                    out.append(f"{f.relative_to(H)}:{i}: {ln.strip()}")
    return out


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 60 (w1-queueops), generated by quotes.py -- do not edit by hand")
    print(f"# hvcc root: {H_SHOWN}")
    for tag, rel, a, b, why, anchor in BLOCKS:
        p = H / rel
        try:
            text = p.read_text().splitlines()
        except OSError as e:
            print(f"\n[{tag}] {rel}:{a}-{b}  MISSING ({e})")
            stale += 1
            continue
        first = text[a - 1] if a - 1 < len(text) else ""
        ok = anchor in first
        if not ok:
            stale += 1
        print(f"\n[{tag}] {rel}:{a}-{b}{'' if ok else '  STALE (anchor ' + repr(anchor) + ' not on line ' + str(a) + ')'}")
        print(f"# why: {why}")
        for i in range(a, min(b, len(text)) + 1):
            print(f"{i:5d}  {text[i - 1]}")
    g = grep_extern()
    print(f"\n[X1] grep -n '\\bextern\\b' {' '.join(GREP_DIRS)}/*.py  ({len(g)} lines)")
    print("# why: every hv2ir / ir2c line that mentions an extern is receive / send / table / parameter-metadata code;")
    print("# no line touches metro, delay, the message queue, var, phasor or a binop / unop, so a signal-coupled control")
    print("# path is lowered the same with or without an extern receive (measured in hvcc_gen_C.txt: j44 vs j44b)")
    for ln in g:
        print(f"  {ln}")
    print(f"\n# blocks={len(BLOCKS) + 1} stale={stale}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
