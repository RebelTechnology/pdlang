#!/usr/bin/env python3
"""pdlang re-proof sweep -- runs INSIDE pdlang-ci:c30.

The oracle logic is NOT re-implemented: every hvcc render, SNR, cluster and
differing-sample count comes from harness.py / emcc_oracle.py.

Per patch (one "row"):
  * oracles: native hvcc cluster (gcc 13.3 / glibc 2.39; N=--n, default 4) and the
    emcc hvcc cluster (hvcc's C built with emcc 6.0.13, run under wasmtime 50; N=--emcc-n, default
    2). noise~ patches are seed-pinned: hvcc seed 1, and the cRandom_init seeds hvcc
    baked in are passed to pdlang as --noise-seed.
  * candidates: native mul/ctx (gcc -O2 + shims, rendered), wasm mul/ctx (wasi-sdk
    34 + wasm shims, wasmtime 50, rendered), ARM mul/ctx (thumbv7em, hard-float
    link only -- no run).
  * reported: SNR vs native hvcc (native rows), wasm SNR vs emcc AND vs native hvcc,
    differing-sample counts vs emcc build0 / native build0, hvcc intra-cluster (both
    oracles), emcc-vs-native hvcc differing samples, llvm.fma.f32 count vs hvcc
    __hv_fma_f per target, pdlang.fmaf.cr helper calls, fast-math flags, ARM link /
    .f64 / vfma.f32.

Bar (a row FAILS on any of): native mul/ctx < 90 dB vs native hvcc; wasm mul/ctx
< 90 dB vs the emcc oracle (vs native hvcc with --no-emcc; with emcc the native
number is printed beside, not gated -- the CI convention); an hvcc intra-cluster
< 90 dB (the oracle itself is unstable); llvm.fma.f32 != hvcc __hv_fma_f on any
target/ABI; vfma.f32 != IR fma on ARM; any helper call; any fast-math flag; any
ARM link failure or .f64 instruction; any emit / link / run / hvcc / geometry
error; a missing corpus entry. Exit 1 iff any row fails (failing rows listed),
2 on a usage error.

Corpus (--corpus FILE): one entry per line, '#' comments, blank lines ignored.
  <path>                       a patch (relative to the repo root, or absolute)
  <path> as <name>             same, with an explicit row name
  <entry> @geom A:B:C [...]    any form above, also run at these geometries
  @anchors                     the `const TEST_*_PD` strings of the WORKING-TREE
                               crates/pdlang-codegen/src/lower.rs and crates/pdlang-front/src/pdparse.rs (read from
                               the files, not git), rows named
                               slice0_TEST_X_PD / pdparse_TEST_X_PD.
  <path> expect=error[:/RX/]   EXPECTED-ERROR marker: pdlang must REFUSE the
                               patch (rc 15, diagnostic matching RX); no oracle, no
                               @geom. See "Expected hard errors" below. RX must
                               not contain '#' (the corpus comment character).
Any other `expect=` marker is a failing row ("unknown marker").

That the SNR bar rejects a wrong candidate is held by tests/tools/test_sweep.py (SnrBar): a planted row whose
candidate render differs from its oracle must fail, its identity control must pass.

Expected hard errors (a rows file's refused shape, tests/corpus/corpus.txt's line format; hvcc
mode's expected refusals are the compliance suite's `refused` rows, tests/cases/hvrefused.mk): a
corpus line ending in `expect=error` or `expect=error:/REGEX/` (REGEX runs to the LAST
'/' of the line and may contain spaces) is an EXPECTED-ERROR row. No oracle is built
for it (no hvcc, no emcc, no render): every one of the 6 emit subcommands (SUBS6) is run
on the patch and the row PASSES iff each exits rc 15 (pdlang's GRAPH LOWERING FAILED
code) with a non-empty diagnostic on stderr that matches REGEX (re.search over the whole
stderr) when one is given. Any other rc -- 0 in particular: the refused shape started
compiling -- or an empty / non-matching diagnostic FAILS the row. Expected-error rows ignore
geometry (they run once, at the default) and obey the ordinary exit rule (exit 1 iff any
row fails), so a VALID patch marked `expect=error` makes the sweep exit 1.

ARM vfma check vs constant folding (the textual rule): the IR pdlang writes to
the `.ll` is the PRE-codegen IR, and the ARM backend folds an `llvm.fma.f32` call whose
three operands are ALL literal constants (outfix/o5_negzero_fanin.pd:
`fma(0.0, -1.0, -0.0)` -> no vfma.f32, every sample correct). So the rule is
    vfma.f32 count (objdump) == IR fma calls - IR fma calls with 3 literal-constant operands
(arm_fma_check(); a literal is a decimal/scientific or 0x-hex float constant, no SSA
value). Every OTHER fma must still produce a vfma.f32: a missing vfma on any fma with a
non-constant operand -- or an extra vfma -- fails the row. The table's `vfma` column shows
the objdump count; a row whose IR has folded fmas adds `armX_constfma` to rows.json.
tests/tools/test_sweep.py is the self-test (folded fma passes, a missing vfma on a
non-constant fma fails, the expect=error parser).

ARM vfma check vs the fmas that survive codegen: the literal-operand rule is too narrow. The
ARM backend also (a) removes an fma whose result nothing uses (czero~ / czero_rev~ outlet 0: the third fma feeds the
unused outlet 1), (b) folds an fma whose operands are constant RESULTS of pure arithmetic, not literals (cos~ of a
constant sig~: f80_cs18), (c) emits one vfma.f32 for two fmas that compute the same value (two vd~ at the same
delay: j86b), and (d) emits fma(x, +-1.0, y) as a plain fadd / fsub, since x * +-1 is exact (czero_rev~ outlet 1 with
a coefficient 1: f81_cr08). Every one is a row with correct audio (inf on all four columns) that the literal-operand
rule fails. The rule sweep_row applies is
    vfma.f32 count (objdump) == llvm.fma.f32 calls left in the row's .ll after LLVM's own
        `opt -passes=function(early-cse,instsimplify,dce)`, minus those with a literal +-1.0 multiplicand
        (ir_surviving_fmas())
i.e. the fmas any compiler has to emit: constants folded (instsimplify), unused results deleted (dce), equal values
merged (early-cse), nothing to fuse in an exact product (the +-1.0 case). The opt run uses no memory promotion, no
loop pass and no target information, so it cannot invent a
fusion or hide a lost one: a live fma on non-constant operands that the ARM object does not fuse still FAILS (a missing
vfma), and so does an extra vfma. Over the 500 ARM candidates of the 250 corpus rows this predicts the objdump count
exactly (tests/fixtures/vfma/crosscheck.py). arm_fma_check(ll, dis) without the
`surviving` argument is the textual literal-operand rule (kept for tests/tools/test_sweep.py); sweep_row always
passes it.
Self-test: tests/tools/test_sweep_fma.py (real IR / objects of the inventory rows, hand-made objects from llc, and the
mutation checks: an object that lost a fusion, an IR whose dead fma was made live, an extra vfma).

Channel layout vs a MONO hvcc render: pdlang's shims always write
TWO channels per block ([bs L][bs R]); hvcc writes one buffer per dac~ channel it has, so a
verbatim `dac~ 1` patch (test-line, test-phasor-signal, test-phasor-control) renders ONE
channel in hvcc. The row's channel count is read off the native hvcc build0 render
(len / (bs * blocks)). When it is 1, every candidate (native AND wasm, mul AND ctx) is
re-laid out before scoring by fit_to_oracle(): pdlang's LEFT channel (channel 0 = dac~ inlet 0) is
compared with hvcc's single channel (SNR vs both oracles, differing-sample counts), and
pdlang's RIGHT channel must be all +0.0 BITS: every other value, -0.0 included, is counted
as an extra-channel sample (rows.json `<mode>_xnz`), ADDED to that mode's dE/dN
differing counts (wasm), and FAILS the row ("... extra (right) channel ... not +0.0").
A 2-channel hvcc render is scored as is: the candidate is not touched and no
`<mode>_xnz` key is written. Mono
rows are listed after the table in a `# mono rows` block (their xnz counts); any other
channel count / a length that is not a whole number of blocks falls through to the
GEOMETRY length-mismatch error. Self-test: tests/tools/test_sweep.py (MonoLayout).

Inexact rows -- a NON-gating exactness report. The bar is SNR
(> 90 dB, C1), so a row can drift from 0 differing samples to 91 dB and still pass
(dacargs/f1_osc_fracarg_finding.pd: 90.85 dB, 47 723 differing). After the table
(and the mono block) the sweep prints ONE `# inexact rows` block listing every PASSING
sweep row with any non-zero pdlang-vs-hvcc differing count -- natM/natC dN (vs native hvcc
build0, rows.json `natM_diff_nat` / `natC_diff_nat`), wasmM/wasmC dE and
dN (vs emcc / native build0), and the mono extra-channel `xnz` counts -- with those counts
and the row's SNRs; the `# rows=` summary line carries `inexact=N`. Failing rows are NOT
listed (they are in the FAIL list), nor are expected-error rows, nor the hvcc-vs-hvcc em≠hv
count. The report never changes a row's status, the bar or any exit code. Self-test: tests/tools/test_sweep.py (InexactReport).

Non-finite renders. harness.snr_db is undefined on +-inf/NaN (inf - inf = NaN): two bit-identical
renders holding +inf would score -inf (FAIL) and the intra-hvcc column would read inf for ANY pair.
Every gated score (candidate vs oracle, hvcc intra-cluster, native and emcc) goes through
snr_x / snr_cluster_x / intra_cluster_min_snr_x: no non-finite sample on either side
-> harness.snr_db unchanged; bit-identical -> inf; otherwise every non-finite position must match
(+-inf by exact bits, NaN vs NaN whatever the payload/sign -- payload differences are counted, not
failed) or the score is -inf and the row FAILS ("... non-finite (+-inf/NaN) samples do not match
..."); the SNR is then over the finite positions. A NON-gating `# non-finite rows` block lists the
non-finite sample counts (hvcc build0 / emcc build0 / natM natC wasmM wasmC; rows.json `*_nonfin`)
and the summary carries `nonfinite=N`.

Dead hvcc chains. hvcc keeps signal chains that reach no output (a
`throw~` with no `catch~`, an `s~` with no `r~`, an `osc~` whose consumer it pruned) and their
__hv_fma_f calls; pdlang does not lower them. hvcc_dead_fmas() runs a backward liveness pass
over process()'s signal section, and the fma check is `live <= pdlang <= all` (equality, with
the plain-count message, when hvcc has no dead fma). The `hvfma` column stays the plain count; a
NON-gating `# hvcc dead-chain fmas` block lists rows with dead fmas and rows where the parser
fell back to the plain equality. Self-tests: tests/tools/test_sweep.py (NonFiniteRule, DeadChainRule).

--compare-bin OLD: anchor byte-identity mode (the job of an anchor script kept outside this repository) instead of the
sweep: for every selected patch, emit all 6 subcommands with OLD and with --bin,
cmp .ll and .o; noise~ patches get the same fixed --noise-seed list (1234+i) for
both binaries. Exit 1 iff any file differs or any emit fails on either binary.

Usage:
  sweep.py --bin <pdlang> [--corpus tests/corpus/corpus.txt] [--patches P ...]
           [--out DIR] [--jobs N] [--n 4] [--emcc-n 2] [--quick] [--no-emcc]
           [--select REGEX] [--geom SR:BS:BLOCKS ...] [--ctx-partition LIST]
           [--compare-bin OLD] [--shim-dir DIR]

Print hook in the signal shims: a module with a `print` op imports
pdlang_host_print (docs/STATE-ABI.md); the four signal shims define it (weak) as ONE stderr line
per call -- never stdout (the wasm shims' stdout is the audio) -- so a print + signal patch links
and renders. The wasm shims compile it only under -DPDLANG_PRINT_HOOK, which this sweep passes on
its wasm link (the CI's own link of pdlang_render.wasm does not, so that linked module has no
vfprintf). rows.json gains a NON-gating `<mode>_prints` key (hook lines
seen on the candidate's stderr) only when it is > 0. --shim-dir DIR links the candidates against
DIR's four shims instead of tests/tools/ (evidence only: an OLD-vs-NEW shim identity sweep).

Geometry: --geom SR:BS:BLOCKS (repeatable, default 48000:480:100) runs
every row at every geometry; a corpus line may add its own with a trailing
'@geom SR:BS:BLOCKS [SR:BS:BLOCKS ...]'. A row not at 48000/480/100 is named
<name>@sr/bs/blocks. The oracles, the native shims (argv) and the wasm shims
(-DSR=<sr>.0 -DBS=<bs> -DNBLK=<blocks>; #ifndef defaults = 48000.0/480/100, so the
CI wasm leg is unchanged) all use the row's geometry. --ctx-partition LIST sets
PDLANG_CTX_PARTITION for the NATIVE ctx candidate only; the wasm ctx shim has no
partition mode. --compare-bin ignores geometry (emit only).
"""
import argparse
import concurrent.futures as cf
import filecmp
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path

HARNESS = Path(__file__).resolve().parent
REPO = HARNESS.parent.parent
sys.path.insert(0, str(HARNESS))
import harness as H  # noqa: E402
import emcc_oracle as E  # noqa: E402

SR, BS, BLOCKS = 48000, 480, 100
DEFAULT_GEOM = (48000, 480, 100)   # rows at this geometry carry no @sr/bs/blocks suffix
BAR_DB = H.SNR_PASS_DB
FM = re.compile(r"\b(fast|reassoc|contract|afn|nnan|ninf|nsz|arcp)\b")
SUBS6 = ["render-emit-mul", "render-emit-ctx", "render-emit-mul-wasm", "render-emit-ctx-wasm",
         "render-emit-mul-arm", "render-emit-ctx-arm"]
# (source file, row-name prefix). The lowering module's rows keep the prefix `slice0` because the gated
# baselines are keyed by the row name (slice0_TEST_X_PD).
ANCHOR_SRCS = (("crates/pdlang-codegen/src/lower.rs", "slice0"), ("crates/pdlang-front/src/pdparse.rs", "pdparse"))
# Every pdlang emit here is compared with hvcc, so it names hvcc mode explicitly (the driver default is pdlang), and
# exposes every receive to the host as hvcc does (`--host-receive-all`; the render commands' default is the public
# driver's rule).
HVCC_MODE = ["-fcompat=hvcc", "--host-receive-all"]
CONST_RE = re.compile(r'const (TEST_\w+_PD): &str = "((?:[^"\\]|\\.)*)";', re.S)


def shim_path(name):
    """The render/ctx shim the candidates link. Default: tests/tools/<name>.
    --shim-dir DIR (exported as PDLANG_SWEEP_SHIM_DIR so pool workers inherit it) links
    DIR/<name> instead -- evidence only, e.g. an OLD-vs-NEW shim identity sweep."""
    d = os.environ.get("PDLANG_SWEEP_SHIM_DIR")
    return (Path(d) / name) if d else (HARNESS / name)


def sh(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def first_line(s, n=200):
    """First line of a tool's stderr (the diagnostic), capped at n chars."""
    lines = s.strip().splitlines()
    return lines[0][:n] if lines else ""


def fmt(x):
    return "inf" if x == float("inf") else f"{x:.2f}"


def passes(x):
    return x == float("inf") or x >= BAR_DB


FP_OP_RE = re.compile(r"= (fadd|fsub|fmul|fdiv|frem|fneg|fcmp|call|select|phi|fptrunc|fpext|uitofp|sitofp)\b")


def fp_flag_lines(ll, fm=FM):
    """Lines of IR carrying a fast-math flag that `fm` matches (default: any flag; same rule as sweep30/31.py,
    and the select / phi / conversions that may also carry one)."""
    n = 0
    for line in ll.splitlines():
        s = line.strip()
        if FP_OP_RE.search(s) or s.startswith("call"):
            if fm.search(s.split("@")[0] if "call" in s else s):
                n += 1
    return n


# No fast-math on the IR that ships (C4). -O0 (the lowering): no fast-math flag at all and
# no unsafe-fp function attribute (an opt-in kernel would be listed here; none exist). -O2 (the default emit): no
# reassoc / contract / afn / arcp / fast flag and no unsafe-fp attribute; nnan / ninf / nsz that LLVM infers from
# proven operand facts are allowed and only counted (`<mode>_o2fm`).
FM_O2_BANNED = re.compile(r"\b(fast|reassoc|contract|afn|arcp)\b")
FM_O2_INFERRED = ("nnan", "ninf", "nsz")
FP_ATTR_RE = re.compile(r'"(unsafe-fp-math|no-nans-fp-math|no-infs-fp-math|no-signed-zeros-fp-math)"="true"')


def fp_attr_lines(ll):
    """Lines of IR (attribute groups, function headers) setting an unsafe-fp function attribute to "true"."""
    return sum(1 for line in ll.splitlines() if FP_ATTR_RE.search(line))


def c4_check(r, mode, t0, t2):
    """The fast-math rule on one emit: `t0` the -O0 IR, `t2` the emitted -O2 IR. Sets `<mode>_fm` (-O0 violations),
    `<mode>_fm2` (-O2 violations) and `<mode>_o2fm` (the inferred flags' line counts, report-only)."""
    r[mode + "_fm"] = fp_flag_lines(t0) + fp_attr_lines(t0)
    r[mode + "_fm2"] = fp_flag_lines(t2, FM_O2_BANNED) + fp_attr_lines(t2)
    inf = {f: fp_flag_lines(t2, re.compile(rf"\b{f}\b")) for f in FM_O2_INFERRED}
    r[mode + "_o2fm"] = {f: n for f, n in inf.items() if n}


def c4_errors(r, modes):
    """The rows' fast-math rule errors (see [`c4_check`])."""
    out = []
    for m in modes:
        if r.get(m + "_fm"):
            out.append(f"{m}: {r[m + '_fm']} -O0 IR lines with fast-math flags or unsafe-fp attributes")
        if r.get(m + "_fm2"):
            out.append(f"{m}: {r[m + '_fm2']} -O2 IR lines with reassoc/contract/afn/arcp/fast or unsafe-fp attributes")
    return out


def lowering_ir(binp, sub, pd, d, mode, extra, r):
    """The row's IR before the mid-end (`sub ... -O0`), as text ("" and an error on failure).
    The rules about what pdlang's lowering writes (no fast-math flag, C4; llvm.fma.f32 count vs hvcc's
    __hv_fma_f) read it: at -O2 LLVM unrolls / vectorises loops and infers `nnan` where it proves it."""
    o0, ll0 = d / f"{mode}.O0.o", d / f"{mode}.O0.ll"
    e = sh([binp, sub, str(pd), str(o0), str(ll0)] + extra + HVCC_MODE + ["-O0"])
    if e.returncode:
        r["errors"].append(f"{mode}: -O0 emit rc={e.returncode}: {first_line(e.stderr)}")
        return ""
    return ll0.read_text()


FMA_CALL_RE = re.compile(r"call float @llvm\.fma\.f32\(([^)]*)\)")
FLOAT_LIT_RE = re.compile(r"^float\s+(-?\d+(\.\d*)?([eE][+-]?\d+)?|0x[0-9A-Fa-f]+)$")
EMIT_ERR_RC = 15  # pdlang's exit code for GRAPH LOWERING FAILED (a refused patch)


def ir_fma_counts(ll):
    """(all `call float @llvm.fma.f32(` calls, those whose 3 operands are ALL literal
    float constants) in an .ll text. The total matches the historical t.count(...)."""
    total = ll.count("call float @llvm.fma.f32(")
    const = 0
    for m in FMA_CALL_RE.finditer(ll):
        ops = [o.strip() for o in m.group(1).split(",")]
        if len(ops) == 3 and all(FLOAT_LIT_RE.match(o) for o in ops):
            const += 1
    return total, const


SURVIVING_FMA_PASSES = "function(early-cse,instsimplify,dce)"


def ir_surviving_fmas(ll):
    """The number of `call float @llvm.fma.f32(` left in the .ll text `ll` after LLVM's own
    constant folding (instsimplify), dead-code elimination (dce) and common-subexpression
    elimination (early-cse), NOT counting an fma with a literal +1.0 / -1.0 multiplicand: x * +-1 is
    exact, so fma(x, +-1, y) is a plain fadd / fsub, which the ARM backend emits as such (czero_rev~
    with a coefficient 1: f81_cr08) -- there is nothing to fuse. Runs `opt` (the pinned image's LLVM,
    on PATH like llvm-objdump). Raises RuntimeError when opt is missing or rejects the text -- never a
    silent fallback."""
    try:
        p = subprocess.run(["opt", "-S", "-passes=" + SURVIVING_FMA_PASSES, "-o", "-", "-"],
                           input=ll, capture_output=True, text=True)
    except OSError as e:
        raise RuntimeError(f"cannot count surviving fmas: opt not runnable ({e})")
    if p.returncode:
        raise RuntimeError(f"cannot count surviving fmas: opt rc={p.returncode}: {first_line(p.stderr)}")
    unit = 0
    for m in FMA_CALL_RE.finditer(p.stdout):
        ops = [o.strip().split(None, 1)[-1] for o in m.group(1).split(",")]
        if len(ops) == 3 and (is_unit_literal(ops[0]) or is_unit_literal(ops[1])):
            unit += 1
    return p.stdout.count("call float @llvm.fma.f32(") - unit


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


def arm_disassemble(obj):
    """llvm-objdump -d of an ARM object, decoded for the Cortex-M7 (FPv5-D16, a superset of the Cortex-M4F's
    encodings). With the object's own build attributes llvm-objdump decodes by them, and an object whose attributes
    do not describe its code (one merged by `ld -r` from objects built for two CPUs) prints those instructions as
    `<unknown>`, a double-precision one included, so a `.f64` count over that text is 0."""
    return sh(["llvm-objdump", "-d", "--mcpu=cortex-m7", str(obj)])


def arm_f64_count(dis):
    """The double-precision instructions in `dis` (arm_disassemble's text): each `.f64` mnemonic, and each
    instruction the disassembler does not know (`<unknown>`), which cannot be shown to be single-precision."""
    return dis.count(".f64") + dis.count("<unknown>")


def arm_fma_check(ll, dis, surviving=None):
    """ARM structural check: vfma.f32 in the objdump == the fmas the object is expected to hold.
    Returns (vfma, irfma, constfma, err) with err None on a pass, else the failure message.
      surviving given (what sweep_row passes; ir_surviving_fmas(ll)): expected = surviving,
        constfma = irfma - surviving = the IR fmas the backend need not emit (constant operands,
        unused result, or a duplicate of another fma).
      surviving None (the textual rule, kept for tests/tools/test_sweep.py): expected = IR fmas minus
        those whose 3 operands are all literal constants; constfma = that literal count."""
    irfma, constfma = ir_fma_counts(ll)
    vfma = dis.count("vfma.f32")
    if surviving is not None:
        constfma = irfma - surviving
        if vfma == surviving:
            return vfma, irfma, constfma, None
        gone = f" - {constfma} folded / unused / duplicate" if constfma else ""
        return vfma, irfma, constfma, f"vfma.f32 {vfma} != IR fma {irfma}{gone} (surviving fmas: {surviving} expected)"
    want = irfma - constfma
    if vfma == want:
        return vfma, irfma, constfma, None
    folded = f" - {constfma} all-constant (folded)" if constfma else ""
    return vfma, irfma, constfma, f"vfma.f32 {vfma} != IR fma {irfma}{folded}"


# --- hvcc fmas on DEAD signal chains -----------------------------------------------
# hvcc keeps signal chains that reach no output in its process() loop: a `throw~` with no
# `catch~` / an `s~` with no `r~` (the chain ends in `__hv_varwrite_f(&sVarf_X, ..)` and
# sVarf_X is never read) and an `osc~` whose only consumer was pruned (its result buffer is
# simply overwritten). Those fmas cannot change a
# sample, so they carry no parity constraint, and pdlang does not lower such chains. But a
# chain can also be dead in hvcc and LIVE in pdlang (negzero-probes/k3_right_only_negzero:
# hvcc drops `*~ 0`'s connection, leaving osc~ dead; pdlang keeps x*-1*0 and renders bit-
# identically), so "pdlang == live" is refuted by the corpus. The fma-count check is therefore
#     live <= pdlang llvm.fma.f32 <= all         (fma_count_error; == all when dead == 0)
# with all = every __hv_fma_f( in Heavy_heavy.c* (the column `hvfma`, unchanged) and
# live = all minus the fmas of process()'s signal section that a backward liveness pass
# proves dead:
#   * the section = the statements between `// process all signal functions` and
#     `// save output vars`; every one must be `__hv_<op>(<args>);` with args VIf(B) (read),
#     VOf(B) (write), &sX (a state object) or a numeric literal -- anything else, a buffer
#     other than ZERO / I<n> / O<n> read before it is written, or a missing section, and the
#     rule FALLS BACK to the plain count (dead = 0: the equality check, never laxer);
#   * live at the section end: O<n> (stored to the output buffers right after it);
#   * roots: every state object referenced outside the section other than by its own
#     `*_init(&sX` call (e.g. an sVarf a message handler writes, a table, a snapshot read);
#   * least fixpoint: a statement is live iff it writes a live buffer or references a live
#     state object; a live statement makes its read buffers and its state objects live.
# A statement that is not live is dead; dead = the number of dead `__hv_fma_f` statements.
SIG_SECTION_RE = re.compile(r"// process all signal functions\n(.*?)\n[ \t]*// save output vars", re.S)
SIG_STMT_RE = re.compile(r"^(__hv_\w+)\((.*)\);$")
SIG_ARG_RE = re.compile(r"^(?:V([IO])([fi])\((\w+)\)|&(s\w+)|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?f?)$")
SIG_FREE_BUF_RE = re.compile(r"^(ZERO|[IO]\d+)$")


# hvcc names every object with a fresh random 8-character id at each build (`sSample_YnCnM9qp`,
# `cRandom_ynGG1IpS`; harness.gen_info), and its signal schedule (so its buffer numbers, `VIf(Bf2)` vs
# `VIf(Bf3)`) can follow those ids. A fallback status is stored in the hvcc reference store's gen-info
# entry, so it names only the statement's function and the unparsed argument, free of ids: with the ids
# in it, two `verify` runs of one patch can store entries that differ.
# An id follows a `s<Class>_` / `c<Class>_` name and may carry a suffix (`&sSample_YO5KN7x0_sendMessage`).
HVCC_ID_RE = re.compile(r"\b([sc][A-Z][A-Za-z0-9]*)_[A-Za-z0-9]{8}(?![A-Za-z0-9])")


def hvcc_name_free(text):
    """`text` with every hvcc random object id replaced by `<id>` (`sSample_YnCnM9qp` -> `sSample_<id>`)."""
    return HVCC_ID_RE.sub(r"\1_<id>", text)


def hvcc_dead_fmas(cpp):
    """(dead __hv_fma_f count, status) of hvcc's Heavy_heavy.cpp text: the fmas on chains that reach no output
    (the dead count `fma_count_error` allows for).
    status is 'ok' or 'fallback: <why>' (then dead is 0); a fallback's quoted C is name-free
    (hvcc_name_free), so the status is the same for every build of a patch."""
    m = SIG_SECTION_RE.search(cpp)
    if not m:
        return 0, "fallback: no signal section"
    stmts = []
    for raw in m.group(1).splitlines():
        s = raw.strip()
        if not s:
            continue
        sm = SIG_STMT_RE.match(s)
        fn = hvcc_name_free(s.split("(", 1)[0])[:60]  # the statement's function only: buffer numbers vary per build
        if not sm:
            return 0, f"fallback: unparsed statement {fn!r}"
        ins, outs, states = set(), set(), set()
        for a in (x.strip() for x in sm.group(2).split(",")) if sm.group(2).strip() else ():
            am = SIG_ARG_RE.match(a)
            if not am:
                return 0, f"fallback: unparsed argument {hvcc_name_free(a)[:40]!r} in {fn!r}"
            if am.group(1) == "I":  # float (f) and int (i) buffers are distinct variables
                ins.add(am.group(3))
            elif am.group(1) == "O":
                outs.add(am.group(3))
            elif am.group(4):
                states.add(am.group(4))
        stmts.append((sm.group(1), ins, outs, states))
    outside = cpp[:m.start()] + cpp[m.end():]
    all_states = set().union(*(st[3] for st in stmts)) if stmts else set()
    roots = {x for x in all_states
             if len(re.findall(r"\b" + re.escape(x) + r"\b", outside)) > len(re.findall(r"_init\w*\(&" + re.escape(x) + r"\b", outside))}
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


def gen_facts(pd, work, seed):
    """What sweep_row reads of hvcc's generated C (seeds, fma count, the dead-fma analysis of
    Heavy_heavy.cpp, `hvcc_dead_fmas`) via harness.gen_info, i.e. through the hvcc reference store. The key holds
    the source of the analysis and of every pattern it uses; only these values are stored, not hvcc's C,
    whose object ids are random at every build."""
    import inspect
    src = inspect.getsource(hvcc_dead_fmas) + inspect.getsource(hvcc_name_free) + repr([(x.pattern, x.flags) for x in
                                                    (SIG_SECTION_RE, SIG_STMT_RE, SIG_ARG_RE, SIG_FREE_BUF_RE, HVCC_ID_RE)])
    return H.gen_info(pd, work, seed, hvcc_dead_fmas, src)


def fma_count_error(lab, pdlang_fma, hvfma, dead):
    """The fma-count check (None = pass). No dead hvcc fma: pdlang == hvcc (the plain-count
    rule and message). With `dead` fmas on dead chains: live <= pdlang <= all, since
    pdlang must fuse every fma that reaches an output and may, but need not, keep a chain
    hvcc keeps dead (negzero-probes/k3_right_only_negzero: hvcc prunes `*~ 0`'s chain to
    dead code, pdlang keeps both fmas and renders bit-identically)."""
    live = hvfma - dead
    if not dead:
        return None if pdlang_fma == hvfma else f"{lab}: llvm.fma.f32 {pdlang_fma} != hvcc __hv_fma_f {hvfma}"
    if live <= pdlang_fma <= hvfma:
        return None
    return f"{lab}: llvm.fma.f32 {pdlang_fma} outside hvcc __hv_fma_f [live {live}, all {hvfma}] (dead-chain rule)"


PDLANG_CHANNELS = 2  # the shims' fixed layout: [bs L][bs R] per block
POS_ZERO_BITS = b"\0\0\0\0"


def oracle_channels(ref_len, bs, blocks):
    """Channel count of an hvcc render of ref_len samples (None if not whole blocks)."""
    per = bs * blocks
    if per <= 0 or ref_len % per:
        return None
    return ref_len // per


def fit_to_oracle(ref_len, c, bs, blocks):
    """(candidate as scored, extra-channel count) -- the mono layout.

    hvcc render with ONE channel and a 2-channel pdlang candidate of the right length:
    returns pdlang's left channel (block by block) and the number of right-channel
    samples whose bits are not +0.0 (-0.0 counts). Any other case (2-channel hvcc, a
    length mismatch): the candidate unchanged and 0, so it is scored as is (a mismatch
    still raises GEOMETRY in snr_cluster)."""
    nch = oracle_channels(ref_len, bs, blocks)
    if nch != 1 or len(c) != PDLANG_CHANNELS * bs * blocks:
        return c, 0
    left, extra = [], 0
    for b in range(blocks):
        base = b * PDLANG_CHANNELS * bs
        left.extend(c[base: base + bs])
        right = c[base + bs: base + 2 * bs]
        extra += sum(1 for x in right if struct.pack("<f", x) != POS_ZERO_BITS)
    return left, extra


# --- renders that contain +-inf / NaN ----------------------------------------------
# harness.snr_db is undefined on non-finite samples: inf - inf = NaN, so two BIT-IDENTICAL
# renders holding +inf score NaN, which snr_cluster's `s > best` drops (-> -inf, FAIL) and
# intra_cluster_min_snr's `s < worst` drops (-> inf, a silent PASS of ANY pair). The rule
# below wraps snr_db (harness.py is not edited) and is used by EVERY score the sweep gates:
#   1. a render with no non-finite sample on either side -> harness.snr_db unchanged;
#   2. otherwise, candidate bit-identical to the reference -> inf;
#   3. otherwise every position where EITHER side is non-finite must MATCH: +inf/-inf by
#      their exact bits (sign included); NaN vs NaN at the same position matches whatever
#      the two sign/payload bits are (NaN payload rule: IEEE 754 leaves the payload of an
#      invalid-operation NaN to the implementation -- x86 SSE produces the negative default
#      NaN 0xffc00000, wasm arithmetic NaNs have a nondeterministic sign -- so a payload
#      difference is counted (`nanpay`, non-gating) but is not a mismatch). Any non-finite vs
#      finite, or +inf vs -inf, or inf vs NaN, is a MISMATCH: the score is -inf (row FAILS);
#   4. with every non-finite position matched, the score is harness.snr_db over the FINITE
#      positions only (both sides finite there by 3), i.e. today's SNR of the finite part.
def nonfinite_count(v):
    """Number of +-inf / NaN samples. The fast test is exact: the f64 sum of f32 values
    cannot overflow (|x| < 3.5e38, n << 1e269), so it is finite iff every sample is."""
    if math.isfinite(sum(v)):
        return 0
    return sum(1 for x in v if not math.isfinite(x))


def snr_x(ref, cand):
    """The non-finite-aware SNR of `cand` vs `ref` -> (snr, mismatches, nanpay). mismatches = non-finite
    positions that do not match (rule 3; snr is then -inf); nanpay = NaN-vs-NaN positions
    with different bits (counted, never a failure)."""
    if len(ref) != len(cand) or (math.isfinite(sum(ref)) and math.isfinite(sum(cand))):
        return H.snr_db(ref, cand), 0, 0  # rule 1 (a length mismatch raises there, as before)
    n = len(ref)
    rb, cb = struct.pack("<%df" % n, *ref), struct.pack("<%df" % n, *cand)
    if rb == cb:
        return float("inf"), 0, 0  # rule 2
    fr, fc, bad, nanpay = [], [], 0, 0
    for i, (r, c) in enumerate(zip(ref, cand)):
        rf, cf = math.isfinite(r), math.isfinite(c)
        if rf and cf:
            fr.append(r)
            fc.append(c)
        elif r != r and c != c:  # NaN vs NaN
            if rb[4 * i:4 * i + 4] != cb[4 * i:4 * i + 4]:
                nanpay += 1
        elif rf or cf or rb[4 * i:4 * i + 4] != cb[4 * i:4 * i + 4]:
            bad += 1  # finite vs non-finite, +inf vs -inf, inf vs NaN
    if bad:
        return float("-inf"), bad, nanpay
    return H.snr_db(fr, fc), 0, nanpay  # rule 4


def snr_cluster_x(refs, cand):
    """harness.snr_cluster under the non-finite rule (snr_x) -> (best snr, mismatches) where mismatches is
    the FEWEST non-finite mismatches against any reference (0 if some reference has none).
    Same best-match loop as harness.snr_cluster, so finite rows score identically."""
    best, fewest = float("-inf"), None
    for ref in refs:
        s, bad, _ = snr_x(ref, cand)
        if s > best:
            best = s
        fewest = bad if fewest is None else min(fewest, bad)
    return best, (fewest or 0)


def block_channels(v, nch, bs, blocks):
    """A [bs ch0][bs ch1].. per block render -> per-channel vectors (pdref.channels' layout)."""
    out = [[] for _ in range(nch)]
    for b in range(blocks):
        base = b * nch * bs
        for ch in range(nch):
            out[ch].extend(v[base + ch * bs: base + (ch + 1) * bs])
    return out


def segser_cluster_x(refs, cand, bs, blocks):
    """REPORT-ONLY: harness.segment_snr_db of `cand` vs the BEST cluster member (the reference
    snr_cluster_x picks: highest snr_x, first on a tie) -> (db, channel, segment), or None when the render
    is not whole blocks of 1 or more channels (a GEOMETRY row) or the computation fails: report-only, so it
    never turns a row into an error."""
    try:
        if not refs or any(len(x) != len(cand) for x in refs):
            return None
        nch = oracle_channels(len(cand), bs, blocks)
        if not nch:
            return None
        best, bref = float("-inf"), refs[0]
        for ref in refs:
            s = snr_x(ref, cand)[0]
            if s > best:
                best, bref = s, ref
        return H.segment_snr_db(block_channels(bref, nch, bs, blocks), block_channels(cand, nch, bs, blocks))
    except Exception:  # noqa: BLE001
        return None


def segser_fields(r, key, seg, sr):
    """Store a segser_cluster_x result on row r: r[key] = the dB (fmt), r[key + 'pos'] = [channel, segment,
    the segment's start in seconds]."""
    if seg is None:
        return
    r[key] = fmt(seg[0])
    if seg[1] is not None:
        r[key + "pos"] = [seg[1], seg[2], round(seg[2] * H.SEG_LEN / sr, 4)]


SEGSER_MODES = ("natM", "natC", "wasmM", "wasmC")


def seg_band(x):
    """pdref's bands of a dB value (inf, >=90, 60-90, <60), or 'nan'."""
    if x != x:
        return "nan"
    return "inf" if x == float("inf") else ">=90" if x >= BAR_DB else "60-90" if x >= 60.0 else "<60"


def segser_lines(rows):
    """REPORT-ONLY: per mode, the band counts of the global SNR and the worst-segment SER, and every
    row whose global SNR passes while its worst segment is below the bar. Each line starts '# segser'."""
    out = [f"# segser (report-only, no verdict): worst {H.SEG_LEN}-sample segment SER vs the gated "
           f"oracle's best member, near-silent floor {H.SEG_FLOOR:g} of the channel's mean power"]
    hidden = []
    for mode in SEGSER_MODES:
        pairs = []
        for r in rows:
            if r.get("expect_error") or mode + "_seg" not in r:
                continue
            gk = mode if mode in r else mode + "_nat"  # wasm with --no-emcc: the native-hvcc number is the gate
            try:
                gv, sv = float(r[gk]), float(r[mode + "_seg"])
            except (TypeError, ValueError, KeyError):
                continue
            pairs.append((r, gv, sv))
        cnt = {}
        for _, gv, sv in pairs:
            cnt[("g", seg_band(gv))] = cnt.get(("g", seg_band(gv)), 0) + 1
            cnt[("s", seg_band(sv))] = cnt.get(("s", seg_band(sv)), 0) + 1
        bands = ("inf", ">=90", "60-90", "<60", "nan")
        out.append(f"# segser {mode}: rows={len(pairs)} global " + " ".join(f"{b}={cnt.get(('g', b), 0)}" for b in bands)
                   + " | worst-segment " + " ".join(f"{b}={cnt.get(('s', b), 0)}" for b in bands))
        for r, gv, sv in pairs:
            if passes(gv) and not passes(sv):
                pos = r.get(mode + "_segpos") or ["-", "-", "-"]
                hidden.append(f"# segser hidden {mode} {r['anchor']} global={fmt(gv)} seg={r[mode + '_seg']} "
                              f"ch={pos[0]} segment={pos[1]} t={pos[2]}s")
    out.append(f"# segser hidden (global >= {BAR_DB:g} dB, worst segment below): {len(hidden)}")
    return out + hidden


def intra_cluster_min_snr_x(renders):
    """harness.intra_cluster_min_snr under the non-finite rule (snr_x; same loop) -> (worst, pairs)."""
    worst, pairs = float("inf"), 0
    for i in range(len(renders)):
        for j in range(i + 1, len(renders)):
            s = snr_x(renders[i], renders[j])[0]
            pairs += 1
            if s < worst:
                worst = s
    return worst, pairs


def nonfinite_error(mode, bad):
    """The row error for unmatched non-finite samples (None when there are none)."""
    if not bad:
        return None
    return (f"{mode}: {bad} non-finite (+-inf/NaN) samples do not match the closest reference build "
            f"bit for bit (non-finite rule)")


def extra_channel_error(mode, extra):
    """The row error for a non-+0.0 extra channel (None when clean)."""
    if not extra:
        return None
    return (f"{mode}: {extra} samples in pdlang's extra (right) channel are not +0.0 "
            f"(hvcc renders 1 channel)")


def fresh_dir(p: Path):
    if p.exists():
        shutil.rmtree(p)
    p.mkdir(parents=True)
    return p


# --- corpus ------------------------------------------------------------------
def extract_anchors(outdir: Path):
    """`const TEST_*_PD` strings from the working-tree sources (same unescaping as
    the anchor extractor kept outside this repository, but reading the FILES, not `git show`)."""
    outdir.mkdir(parents=True, exist_ok=True)
    entries = []
    for f, prefix in ANCHOR_SRCS:
        src = (REPO / f).read_text()
        for m in CONST_RE.finditer(src):
            n, body = m.group(1), m.group(2)
            body = re.sub(r'\\\n\s*', '', body)
            body = body.replace('\\n', '\n').replace('\\"', '"').replace('\\\\', '\\')
            key = prefix + "_" + n
            p = outdir / (key + ".pd")
            p.write_text(body)
            entries.append({"name": key, "pd": str(p)})
    return entries


def parse_geom(s: str):
    """'SR:BS:BLOCKS' -> (sr, bs, blocks), all positive ints; ValueError otherwise."""
    parts = s.split(":")
    if len(parts) != 3:
        raise ValueError(f"geometry {s!r} is not SR:BS:BLOCKS")
    try:
        v = tuple(int(x) for x in parts)
    except ValueError:
        raise ValueError(f"geometry {s!r} is not SR:BS:BLOCKS (integers)") from None
    if min(v) <= 0:
        raise ValueError(f"geometry {s!r} has a non-positive field")
    return v


def geom_name(name, geom):
    return name if tuple(geom) == DEFAULT_GEOM else f"{name}@{geom[0]}/{geom[1]}/{geom[2]}"


def resolve(path_s: str):
    p = Path(path_s)
    return p if p.is_absolute() else (REPO / p)


def parse_corpus(corpus: Path, anchor_dir: Path):
    """The rows of a corpus file (its header documents the forms). A path that starts with `$NAME/` or
    `${NAME}/` (NAME `[A-Z_][A-Z0-9_]*`) is expanded from the environment, so an input checkout outside
    the tree is named by its variable (`$PDLANG_HVCC_SRC/tests/...`); an unset or empty NAME makes the
    entry a failing row whose error names the variable. A relative path is resolved against the repo root."""
    entries = []
    for lineno, raw in enumerate(corpus.read_text().splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        if line == "@anchors":
            entries.extend(extract_anchors(anchor_dir))
            continue
        if line.startswith("@"):
            entries.append({"name": f"corpus:{lineno}", "pd": None,
                            "error": f"unknown directive {line!r}"})
            continue
        expect_error, err_rx = False, None
        m = re.match(r"^(.*?)\s+expect=(error:/.*/|\S+)$", line)
        if m:
            line = m.group(1).strip()
            mk = m.group(2)
            if mk == "error" or mk.startswith("error:/"):
                expect_error = True
                if mk != "error":
                    try:
                        err_rx = mk[len("error:/"):-1]
                        re.compile(err_rx)
                    except re.error as ex:
                        entries.append({"name": f"corpus:{lineno}", "pd": None,
                                        "error": f"corpus line {lineno}: bad expect=error regex: {ex}"})
                        continue
            else:
                entries.append({"name": f"corpus:{lineno}", "pd": None,
                                "error": f"corpus line {lineno}: unknown marker expect={mk!r}"})
                continue
        line_geoms, geom_err = [], None
        if re.search(r"(^|\s)@geom(\s|$)", line):
            line, gspec = re.split(r"(?:^|\s)@geom(?:\s|$)", line, maxsplit=1)
            line = line.strip()
            try:
                line_geoms = [parse_geom(x) for x in gspec.split()]
                if not line_geoms:
                    raise ValueError("@geom with no geometry")
            except ValueError as ex:
                geom_err = f"corpus line {lineno}: {ex}"
        name = None
        m = re.match(r"^(.*?)\s+as\s+(\S+)$", line)
        if m:
            line, name = m.group(1).strip(), m.group(2)
        m = re.match(r"^\$(?:\{([A-Z_][A-Z0-9_]*)\}|([A-Z_][A-Z0-9_]*))/", line)
        if m:
            var = m.group(1) or m.group(2)
            val = os.environ.get(var)
            if not val:
                entries.append({"name": name or Path(line).stem, "pd": None,
                                "error": f"corpus line {lineno}: ${var} is not set (the path {line!r} names it)"})
                continue
            line = val.rstrip("/") + line[m.end() - 1:]
        pd = resolve(line)
        if name is None:
            name = pd.stem
        e = {"name": name, "pd": str(pd), "geoms": line_geoms}
        if expect_error:
            e["expect_error"] = True
            e["error_regex"] = err_rx
            if line_geoms:
                geom_err = geom_err or f"corpus line {lineno}: expect=error rows take no @geom (no render)"
        if geom_err:
            e["error"] = geom_err
        entries.append(e)
    return entries


def patches_from_args(paths):
    entries = []
    for s in paths:
        p = resolve(s)
        if p.is_dir():
            entries += [{"name": q.stem, "pd": str(q)} for q in sorted(p.glob("*.pd"))]
        else:
            entries.append({"name": p.stem, "pd": str(p)})
    return entries


# --- one expected-error row ----------------------------------------------------
def error_row(entry, binp, out):
    """expect=error row: every SUBS6 emit must exit EMIT_ERR_RC with a non-empty
    diagnostic on stderr (matching entry['error_regex'] if set). No oracle."""
    name = entry["name"]
    r = {"anchor": name, "pd": entry["pd"], "errors": [], "expect_error": True,
         "error_regex": entry.get("error_regex"), "subs": {}}
    if entry.get("error"):
        r["errors"].append(entry["error"])
        return r
    pd = Path(entry["pd"])
    if not pd.is_file():
        r["errors"].append(f"MISSING {pd}")
        return r
    d = out / re.sub(r"[^\w.=-]", "_", name)
    d.mkdir(parents=True, exist_ok=True)
    rx = re.compile(entry["error_regex"]) if entry.get("error_regex") else None
    for sub in SUBS6:
        o, ll = d / f"{sub}.o", d / f"{sub}.ll"
        for p in (o, ll):
            if p.exists():
                p.unlink()
        e = sh([binp, sub, str(pd), str(o), str(ll)] + HVCC_MODE)
        diag = e.stderr.strip()
        r["subs"][sub] = {"rc": e.returncode, "diag": first_line(diag, 300)}
        if e.returncode != EMIT_ERR_RC:
            what = "COMPILED (the refused shape is accepted)" if e.returncode == 0 else "wrong exit code"
            r["errors"].append(f"{sub}: rc={e.returncode}, expected {EMIT_ERR_RC}: {what}")
        elif not diag:
            r["errors"].append(f"{sub}: rc={EMIT_ERR_RC} but no diagnostic on stderr")
        elif rx and not rx.search(diag):
            r["errors"].append(f"{sub}: diagnostic does not match /{rx.pattern}/: {first_line(diag)}")
    r["diag"] = next((v["diag"] for v in r["subs"].values() if v["diag"]), "")
    return r


def error_table_line(r):
    rcs = ",".join(str(v["rc"]) for v in r.get("subs", {}).values()) or "-"
    st = "FAIL" if r["errors"] else "ok"
    return f"{r['anchor'][:40].ljust(40)} {st:>4} rc[6]={rcs:<17} {r.get('diag', '')[:110]}"


# --- one sweep row -----------------------------------------------------------
def sweep_row(entry, binp, out, n_nat, n_em, use_emcc, geom=None, ctx_partition=None):
    """Same per-patch procedure as filter-delay-probes/sweep31.py. `geom` =
    (sr, bs, blocks) for the oracles AND every candidate (default: the module
    globals SR/BS/BLOCKS); `ctx_partition` = PDLANG_CTX_PARTITION for the NATIVE
    ctx candidate only (the wasm ctx shim has no partition mode)."""
    sr, bs, blocks = geom or (SR, BS, BLOCKS)
    name = entry["name"]
    r = {"anchor": name, "pd": entry["pd"], "errors": [],
         "geom": f"{sr}/{bs}/{blocks}"}
    if ctx_partition:
        r["ctx_partition"] = ctx_partition
    if entry.get("error"):
        r["errors"].append(entry["error"])
        return r
    pd = Path(entry["pd"])
    if not pd.is_file():
        r["errors"].append(f"MISSING {pd}")
        return r
    d = out / re.sub(r"[^\w.=-]", "_", name)
    d.mkdir(parents=True, exist_ok=True)
    noisy = "noise~" in pd.read_text()
    seed = 1 if noisy else None
    r["noise"] = noisy
    extra = []
    try:
        if noisy:
            seeds = gen_facts(pd, d / "seedc", 1)["seeds"]  # through the hvcc reference store
            extra = ["--noise-seed=" + ",".join(str(s) for s in seeds)]
            r["noise_seeds"] = seeds
        nat = H.render_n(pd, n_nat, sr, bs, blocks, d / "hv", seed, None)
        r["hv_nonfin"] = nonfinite_count(nat[0])  # non-gating report
        intra, _ = intra_cluster_min_snr_x(nat)
        r["nat_intra"] = fmt(intra)
        if n_nat > 1 and not passes(intra):
            r["errors"].append(f"native hvcc intra-cluster {fmt(intra)} dB < {BAR_DB}")
        em = None
        if use_emcc:
            em, _ = E.render_n_emcc(pd, n_em, sr, bs, blocks, d / "em", seed)
            r["em_nonfin"] = nonfinite_count(em[0])
            em_intra, _ = intra_cluster_min_snr_x(em)
            r["em_intra"] = fmt(em_intra)
            if n_em > 1 and not passes(em_intra):
                r["errors"].append(f"emcc hvcc intra-cluster {fmt(em_intra)} dB < {BAR_DB}")
            r["em_vs_nat_diff"] = E.diff_stats(nat[0], em[0])[1]
        gi = gen_facts(pd, d / "fmac", seed)  # fma count + dead-chain analysis of the C, through the store
        hvfma = gi["fma_calls"]
        # fmas on chains that reach no output bound the check (fma_count_error)
        dead, r["hvfma_rule"] = gi["analysis"]
        r["hvfma"] = hvfma  # the table column stays hvcc's plain count
        if dead:
            r["hvfma_dead"], r["hvfma_live"] = dead, hvfma - dead
        if oracle_channels(len(nat[0]), bs, blocks) == 1:
            r["hv_channels"] = 1  # mono hvcc render: candidates are re-laid out (fit_to_oracle)
    except Exception as ex:  # hvcc / emcc / render failure: a reported row, never skipped
        r["errors"].append("ORACLE_ERR: " + str(ex).strip().splitlines()[0][:300])
        return r

    def score(mode, refs, c):
        try:
            s, bad = snr_cluster_x(refs, c)  # harness.snr_cluster on finite renders
        except ValueError as ex:  # length mismatch = geometry error, not a number
            r["errors"].append(f"{mode}: GEOMETRY {ex}")
            return None, 0
        return s, bad

    for mode, sub, shim in (("natM", "render-emit-mul", "pdlang_render_shim.c"),
                            ("natC", "render-emit-ctx", "pdlang_ctx_shim.c")):
        o, ll = d / f"{mode}.o", d / f"{mode}.ll"
        e = sh([binp, sub, str(pd), str(o), str(ll)] + extra + HVCC_MODE)
        if e.returncode:
            r[mode] = f"EMIT_ERR{e.returncode}"
            r["errors"].append(f"{mode}: emit rc={e.returncode}: {first_line(e.stderr)}")
            continue
        exe = d / mode
        lk = sh(["gcc", "-O2", "-o", str(exe), str(shim_path(shim)), str(o), "-lm"])
        if lk.returncode:
            r[mode] = "LINK_ERR"
            r["errors"].append(f"{mode}: link: {lk.stderr.strip()[-200:]}")
            continue
        f = d / f"{mode}.f32"
        if f.exists():
            f.unlink()
        env = None
        if mode == "natC" and ctx_partition:
            env = dict(os.environ, PDLANG_CTX_PARTITION=ctx_partition)
        rr = sh([str(exe), str(f), str(sr), str(bs), str(blocks)], env=env)
        if rr.returncode:
            r[mode] = "RUN_ERR"
            r["errors"].append(f"{mode}: run rc={rr.returncode}")
            continue
        npr = (rr.stderr or "").count("pdlang_host_print:")  # the shims' stderr hook line
        if npr:
            r[mode + "_prints"] = npr  # non-gating evidence key (absent when 0)
        if env is not None:  # the ctx shim reports the partition it actually used
            pm = re.search(r"partition=(\S+) process_calls=(\d+)", rr.stdout)
            if not pm or pm.group(1) != ctx_partition:
                r["errors"].append(f"{mode}: ctx shim did not confirm partition {ctx_partition!r}")
            else:
                r["natC_process_calls"] = int(pm.group(2))
        c, xnz = fit_to_oracle(len(nat[0]), H.read_f32(f), bs, blocks)
        if r.get("hv_channels") == 1:
            r[mode + "_xnz"] = xnz
            xerr = extra_channel_error(mode, xnz)
            if xerr:
                r["errors"].append(xerr)
        s, bad = score(mode, nat, c)
        if s is None:
            r[mode] = "GEOMETRY"
            continue
        r[mode] = fmt(s)
        r[mode + "_nonfin"] = nonfinite_count(c)  # non-gating report
        segser_fields(r, mode + "_seg", segser_cluster_x(nat, c, bs, blocks), sr)  # report-only
        if not passes(s):
            r["errors"].append(f"{mode}: {fmt(s)} dB vs native hvcc < {BAR_DB}")
        if bad:
            r["errors"].append(nonfinite_error(mode, bad))
        # differing samples vs native hvcc build0 (+ extra-channel samples), for the
        # NON-gating `# inexact rows` report only -- not a bar, not in the table
        r[mode + "_diff_nat"] = E.diff_stats(nat[0], c)[1] + xnz
        t = ll.read_text()
        r[mode + "_fma"] = t.count("call float @llvm.fma.f32(")
        t0 = lowering_ir(binp, sub, pd, d, mode, extra, r)
        r[mode + "_fma0"] = t0.count("call float @llvm.fma.f32(")
        c4_check(r, mode, t0, t)

    for mode, sub, shim in (("wasmM", "render-emit-mul-wasm", "pdlang_render_shim_wasm.c"),
                            ("wasmC", "render-emit-ctx-wasm", "pdlang_ctx_shim_wasm.c")):
        o, ll = d / f"{mode}.o", d / f"{mode}.ll"
        e = sh([binp, sub, str(pd), str(o), str(ll)] + extra + HVCC_MODE)
        if e.returncode:
            r[mode] = f"EMIT_ERR{e.returncode}"
            r["errors"].append(f"{mode}: emit rc={e.returncode}: {first_line(e.stderr)}")
            continue
        w = d / f"{mode}.wasm"
        wasi = os.environ["WASI_SDK"]
        # the wasm shims compile the geometry in (#ifndef defaults 48000.0/480/100)
        lk = sh([f"{wasi}/bin/clang", "--target=wasm32-wasip1", f"--sysroot={wasi}/share/wasi-sysroot", "-O2",
                 f"-DSR={sr}.0", f"-DBS={bs}", f"-DNBLK={blocks}", "-DPDLANG_PRINT_HOOK",
                 "-o", str(w), str(shim_path(shim)), str(o)])
        if lk.returncode:
            r[mode] = "LINK_ERR"
            r["errors"].append(f"{mode}: link: {lk.stderr.strip()[-200:]}")
            continue
        f = d / f"{mode}.f32"
        with open(f, "wb") as fh:
            rr = subprocess.run([os.environ.get("WASMTIME", "/opt/wasmtime/wasmtime"), "run", str(w)],
                                stdout=fh, stderr=subprocess.PIPE)
        if rr.returncode:
            r[mode] = "RUN_ERR"
            r["errors"].append(f"{mode}: wasmtime rc={rr.returncode}")
            continue
        npr = rr.stderr.decode(errors="replace").count("pdlang_host_print:")
        if npr:
            r[mode + "_prints"] = npr
        c, xnz = fit_to_oracle(len(nat[0]), H.read_f32(f), bs, blocks)
        if r.get("hv_channels") == 1:
            r[mode + "_xnz"] = xnz
            xerr = extra_channel_error(mode, xnz)
            if xerr:
                r["errors"].append(xerr)
        r[mode + "_nonfin"] = nonfinite_count(c)  # non-gating report
        s_nat, bad_nat = score(mode + "(nat)", nat, c)
        r[mode + "_nat"] = "GEOMETRY" if s_nat is None else fmt(s_nat)
        if s_nat is not None:  # extra-channel samples count as differing (0 on 2-channel rows)
            r[mode + "_diff_nat"] = E.diff_stats(nat[0], c)[1] + xnz
        if em is not None:
            s_em, bad_em = score(mode + "(em)", em, c)
            r[mode] = "GEOMETRY" if s_em is None else fmt(s_em)
            if s_em is not None:
                r[mode + "_diff_em"] = E.diff_stats(em[0], c)[1] + xnz
            gate, gate_name, gate_bad = s_em, "emcc oracle", bad_em
        else:  # --no-emcc: no emcc column; the native-hvcc number is the gate
            gate, gate_name, gate_bad = s_nat, "native hvcc (--no-emcc)", bad_nat
        if gate is not None:  # report-only: vs the gated oracle's best member
            segser_fields(r, mode + "_seg", segser_cluster_x(em if em is not None else nat, c, bs, blocks), sr)
        if gate is not None and not passes(gate):
            r["errors"].append(f"{mode}: {fmt(gate)} dB vs {gate_name} < {BAR_DB}")
        if gate_bad:  # only the GATED oracle's non-finite mismatches fail the row
            r["errors"].append(nonfinite_error(f"{mode} vs {gate_name}", gate_bad))
        t = ll.read_text()
        r[mode + "_llfma"] = t.count("call float @llvm.fma.f32(")
        r[mode + "_helper"] = t.count("pdlang.fmaf.cr")
        t0 = lowering_ir(binp, sub, pd, d, mode, extra, r)
        r[mode + "_fma0"] = t0.count("call float @llvm.fma.f32(")
        c4_check(r, mode, t0, t)

    for mode, sub in (("armM", "render-emit-mul-arm"), ("armC", "render-emit-ctx-arm")):
        o, ll = d / f"{mode}.o", d / f"{mode}.ll"
        e = sh([binp, sub, str(pd), str(o), str(ll)] + extra + HVCC_MODE)
        if e.returncode:
            r[mode] = f"EMIT_ERR{e.returncode}"
            r["errors"].append(f"{mode}: emit rc={e.returncode}: {first_line(e.stderr)}")
            continue
        shim = "pdlang_render_shim.c" if mode == "armM" else "pdlang_ctx_shim.c"
        armbin = os.environ["ARM_GNU_BIN"]
        lk = sh([f"{armbin}/arm-none-eabi-gcc", "-mcpu=cortex-m4", "-mthumb", "-mfloat-abi=hard",
                 "-mfpu=fpv4-sp-d16", "--specs=nosys.specs", "-o", str(d / f"{mode}.elf"),
                 str(shim_path(shim)), str(o), "-lm"])
        dj = arm_disassemble(o)
        dis = dj.stdout
        if dj.returncode:
            r["errors"].append(f"{mode}: llvm-objdump rc={dj.returncode}: {first_line(dj.stderr)}")
        r[mode] = "OK" if lk.returncode == 0 else "LINKFAIL"
        if lk.returncode:
            r["errors"].append(f"{mode}: hard-float link failed: {lk.stderr.strip()[-200:]}")
        r[mode + "_f64"] = arm_f64_count(dis)
        t = ll.read_text()
        try:
            surv = ir_surviving_fmas(t)  # the fmas that survive folding / dce / cse
            vf, irf, cf_, verr = arm_fma_check(t, dis, surv)
        except RuntimeError as e:  # opt missing / rejected the .ll: the row FAILS, no silent fallback
            vf, irf, cf_, verr = dis.count("vfma.f32"), ir_fma_counts(t)[0], 0, str(e)
        r[mode + "_vfma"] = vf
        r[mode + "_irfma"] = irf
        if cf_:
            r[mode + "_constfma"] = cf_
        if verr:
            r[mode + "_vfma_err"] = verr
        t0 = lowering_ir(binp, sub, pd, d, mode, extra, r)
        r[mode + "_fma0"] = t0.count("call float @llvm.fma.f32(")
        c4_check(r, mode, t0, t)

    # cross-checks of the IR / object facts. The fma count vs hvcc and the fast-math rule
    # read the lowering's IR (-O0, `<mode>_fma0`); the ARM vfma rule above reads the emitted (-O2) IR.
    for k, lab in (("natM_fma0", "native mul"), ("natC_fma0", "native ctx"), ("wasmM_fma0", "wasm mul"),
                   ("wasmC_fma0", "wasm ctx"), ("armM_fma0", "arm mul"), ("armC_fma0", "arm ctx")):
        if k in r:
            ferr = fma_count_error(lab, r[k], r["hvfma"], r.get("hvfma_dead") or 0)
            if ferr:
                r["errors"].append(ferr)
    for m in ("armM", "armC"):
        if m + "_f64" in r and r[m + "_f64"]:
            r["errors"].append(f"{m}: {r[m + '_f64']} .f64 instructions (or ones the disassembler does not know)")
        if r.get(m + "_vfma_err"):
            r["errors"].append(f"{m}: {r[m + '_vfma_err']}")
    for m in ("wasmM", "wasmC"):
        if r.get(m + "_helper"):
            r["errors"].append(f"{m}: {r[m + '_helper']} pdlang.fmaf.cr helper calls")
    r["errors"].extend(c4_errors(r, ("natM", "natC", "wasmM", "wasmC", "armM", "armC")))
    return r


# --- output ------------------------------------------------------------------
def g(r, k, dflt="-"):
    v = r.get(k, dflt)
    return str(v)


def judge_line(r):
    """The exact column layout of kernel-probes-2/31 rows.txt (for diffing)."""
    f64 = (r.get("armM_f64", 0) or 0) + (r.get("armC_f64", 0) or 0)
    return (f"{r['anchor']} | {g(r, 'hvfma')} | {g(r, 'natM')} {g(r, 'natC')} | "
            f"{g(r, 'wasmM')} {g(r, 'wasmM_nat')} {g(r, 'wasmM_diff_em')} {g(r, 'wasmM_diff_nat')} | "
            f"{g(r, 'wasmC')} {g(r, 'wasmC_nat')} {g(r, 'wasmC_diff_em')} {g(r, 'wasmC_diff_nat')} | "
            f"{g(r, 'wasmM_llfma')}/{g(r, 'wasmC_llfma')} "
            f"{(r.get('wasmM_helper', 0) or 0) + (r.get('wasmC_helper', 0) or 0)} | "
            f"{g(r, 'armM')}/{g(r, 'armC')} {f64} {g(r, 'armM_vfma')}/{g(r, 'armC_vfma')} | "
            f"{g(r, 'em_vs_nat_diff')}")


COLS = [("patch", None, 40), ("st", None, 4), ("hvfma", "hvfma", 5),
        ("hvI", "nat_intra", 4), ("emI", "em_intra", 4), ("em≠hv", "em_vs_nat_diff", 5),
        ("natM", "natM", 6), ("natC", "natC", 6),
        ("wM/em", "wasmM", 6), ("wM/hv", "wasmM_nat", 6), ("dE", "wasmM_diff_em", 5), ("dN", "wasmM_diff_nat", 5),
        ("wC/em", "wasmC", 6), ("wC/hv", "wasmC_nat", 6), ("dE", "wasmC_diff_em", 5), ("dN", "wasmC_diff_nat", 5),
        ("fma n/w/a", None, 11), ("fm", None, 3), ("hlp", None, 3), ("arm", None, 7), ("f64", None, 3),
        ("vfma", None, 7)]


def table_line(r):
    cells = []
    for title, key, w in COLS:
        if title == "patch":
            v = r["anchor"]
        elif title == "st":
            v = "FAIL" if r["errors"] else "ok"
        elif title == "fma n/w/a":
            v = (f"{g(r, 'natM_fma')}{'' if r.get('natM_fma') == r.get('natC_fma') else '|' + g(r, 'natC_fma')}/"
                 f"{g(r, 'wasmM_llfma')}{'' if r.get('wasmM_llfma') == r.get('wasmC_llfma') else '|' + g(r, 'wasmC_llfma')}/"
                 f"{g(r, 'armM_irfma')}{'' if r.get('armM_irfma') == r.get('armC_irfma') else '|' + g(r, 'armC_irfma')}")
        elif title == "fm":
            v = str(sum((r.get(m + "_fm", 0) or 0) + (r.get(m + "_fm2", 0) or 0)
                        for m in ("natM", "natC", "wasmM", "wasmC", "armM", "armC")))
        elif title == "hlp":
            v = str((r.get("wasmM_helper", 0) or 0) + (r.get("wasmC_helper", 0) or 0))
        elif title == "arm":
            v = f"{g(r, 'armM')}/{g(r, 'armC')}"
        elif title == "f64":
            v = str((r.get("armM_f64", 0) or 0) + (r.get("armC_f64", 0) or 0))
        elif title == "vfma":
            v = f"{g(r, 'armM_vfma')}/{g(r, 'armC_vfma')}"
        else:
            v = g(r, key)
        cells.append(v[:w].ljust(w) if title == "patch" else v.rjust(w))
    return " ".join(cells)


def table_header():
    return " ".join(t.ljust(w) if t == "patch" else t.rjust(w) for t, _, w in COLS)


# --- non-gating inexact report --------------------------------------------------
# (label, rows.json key): every pdlang-vs-hvcc differing-sample count a row carries.
# natM/natC dN = vs native hvcc build0 (natX_diff_nat); wasm dE/dN = vs emcc / native
# build0 (already incl. xnz); xnz = mono extra-channel non-+0.0 samples. The hvcc-vs-hvcc
# count em≠hv is NOT pdlang's and is not listed.
INEXACT_KEYS = (("natM.dN", "natM_diff_nat"), ("natC.dN", "natC_diff_nat"),
                ("wasmM.dE", "wasmM_diff_em"), ("wasmM.dN", "wasmM_diff_nat"),
                ("wasmC.dE", "wasmC_diff_em"), ("wasmC.dN", "wasmC_diff_nat"),
                ("natM.xnz", "natM_xnz"), ("natC.xnz", "natC_xnz"),
                ("wasmM.xnz", "wasmM_xnz"), ("wasmC.xnz", "wasmC_xnz"))


def inexact_counts(r):
    """[(label, count)] of the non-zero differing counts of a PASSING sweep row; [] for an
    exact row, a failing row (already in the FAIL list) or an expected-error row."""
    if r.get("errors") or r.get("expect_error"):
        return []
    out = []
    for lab, k in INEXACT_KEYS:
        v = r.get(k)
        if isinstance(v, int) and v:
            out.append((lab, v))
    return out


def inexact_rows(rows):
    """[(row, counts)] for every passing row with any non-zero differing count, in row order."""
    return [(r, c) for r in rows for c in (inexact_counts(r),) if c]


def inexact_lines(rows):
    """The `# inexact rows` block (header + one line per row; header only when none).
    NON-gating: it reports, it never changes a row's status or the exit code (C1)."""
    inx = inexact_rows(rows)
    lines = ["", f"# inexact rows (NON-gating: passing rows with any non-zero differing count; the bar is "
                 f"SNR > {BAR_DB} dB, unchanged): {len(inx)}"]
    for r, c in inx:
        snr = f"natM={g(r, 'natM')} natC={g(r, 'natC')} wM/em={g(r, 'wasmM')} wC/em={g(r, 'wasmC')}"
        lines.append(f"{r['anchor'][:40].ljust(40)} {' '.join(f'{lab}={v}' for lab, v in c)}  ({snr})")
    return lines


# --- non-gating non-finite report ------------------------------------------------
NONFIN_KEYS = (("hv", "hv_nonfin"), ("em", "em_nonfin"), ("natM", "natM_nonfin"), ("natC", "natC_nonfin"),
               ("wasmM", "wasmM_nonfin"), ("wasmC", "wasmC_nonfin"))


def nonfinite_rows(rows):
    """[row] for every sweep row whose hvcc (build0) or pdlang render holds a +-inf/NaN."""
    return [r for r in rows if not r.get("expect_error")
            and any(isinstance(r.get(k), int) and r.get(k) for _, k in NONFIN_KEYS)]


def nonfinite_lines(rows):
    """The `# non-finite rows` block (header + one line per row; header only when none).
    NON-gating: the counts are reported; the non-finite RULE (snr_x) is what gates such a row."""
    nf = nonfinite_rows(rows)
    lines = ["", f"# non-finite rows (NON-gating report: rows whose native hvcc build0 / emcc build0 / pdlang "
                 f"renders hold +-inf or NaN samples; the non-finite rule: identical -> inf, non-finite samples must match "
                 f"bit for bit (NaN any payload), SNR over the finite rest): {len(nf)}"]
    for r in nf:
        lines.append(f"{r['anchor'][:40].ljust(40)} {'FAIL' if r['errors'] else 'ok':>4} "
                     + " ".join(f"{lab}={g(r, k)}" for lab, k in NONFIN_KEYS))
    return lines


# --- non-gating dead-chain report ------------------------------------------------
def deadfma_lines(rows):
    """The `# hvcc dead-chain fmas` block: rows whose hvcc C has fmas the dead-chain liveness rule
    removed from the comparison (hvfma = live count), and rows where the rule fell back."""
    dead = [r for r in rows if r.get("hvfma_dead")]
    fb = [r for r in rows if str(r.get("hvfma_rule", "ok")).startswith("fallback")]
    lines = ["", f"# hvcc dead-chain fmas (where hvcc's C has fmas on chains that reach no output, every pdlang "
                 f"llvm.fma.f32 count must lie in [live, all]; rows with dead fmas listed; rule fell back to the plain "
                 f"equality on {len(fb)} row(s)): {len(dead)}"]
    for r in dead:
        lines.append(f"{r['anchor'][:40].ljust(40)} {'FAIL' if r['errors'] else 'ok':>4} hvfma_all={r['hvfma']} "
                     f"dead={r['hvfma_dead']} live={r['hvfma_live']} pdlang n/w/a="
                     f"{g(r, 'natM_fma')}|{g(r, 'natC_fma')}/{g(r, 'wasmM_llfma')}|{g(r, 'wasmC_llfma')}/"
                     f"{g(r, 'armM_irfma')}|{g(r, 'armC_irfma')}")
    for r in fb:
        lines.append(f"{r['anchor'][:40].ljust(40)} fallback: {r['hvfma_rule'][len('fallback: '):][:100]}")
    return lines


# --- compare-bin ----------------------------------------
def compare_entry(entry, old, new, out):
    pd = Path(entry["pd"])
    res = {"anchor": entry["name"], "same": 0, "diff": [], "err": []}
    if entry.get("error") or not pd.is_file():
        res["err"].append(("*", entry.get("error") or f"MISSING {pd}"))
        return res
    nn = pd.read_text().count("noise~")
    extra = ["--noise-seed=" + ",".join(str(1234 + i) for i in range(nn))] if nn else []
    for sub in SUBS6:
        if entry.get("expect_error"):  # both binaries must refuse it identically (rc + diagnostic)
            outs = []
            for tag, b in (("old", old), ("new", new)):
                dd = out / tag / re.sub(r"[^\w.=-]", "_", entry["name"])
                dd.mkdir(parents=True, exist_ok=True)
                rr = sh([b, sub, str(pd), str(dd / f"{sub}.o"), str(dd / f"{sub}.ll")] + HVCC_MODE)
                outs.append((rr.returncode, rr.stderr.strip()))
            if outs[0][0] != EMIT_ERR_RC or outs[1][0] != EMIT_ERR_RC:
                res["err"].append((sub, f"expect=error: old rc={outs[0][0]} new rc={outs[1][0]}"))
            elif outs[0][1] == outs[1][1]:
                res["same"] += 1
            else:
                res["diff"].append(f"{sub}.diagnostic")
            continue
        files = {}
        for tag, b in (("old", old), ("new", new)):
            dd = out / tag / re.sub(r"[^\w.=-]", "_", entry["name"])
            dd.mkdir(parents=True, exist_ok=True)
            o, ll = dd / f"{sub}.o", dd / f"{sub}.ll"
            rr = sh([b, sub, str(pd), str(o), str(ll)] + extra + HVCC_MODE)
            files[tag] = (o, ll, rr.returncode)
        if files["old"][2] or files["new"][2]:
            res["err"].append((sub, f"old rc={files['old'][2]} new rc={files['new'][2]}"))
            continue
        for i in (0, 1):
            if filecmp.cmp(files["old"][i], files["new"][i], shallow=False):
                res["same"] += 1
            else:
                res["diff"].append(f"{sub}{files['new'][i].suffix}")
    return res


def main():
    ap = argparse.ArgumentParser(description="pdlang all-targets x both-oracles re-proof sweep")
    ap.add_argument("--bin", default=os.path.join(os.environ.get("CARGO_TARGET_DIR", ""), "debug", "pdlang"),
                    help="pdlang binary (default $CARGO_TARGET_DIR/debug/pdlang)")
    ap.add_argument("--corpus", nargs="?", const=str(HARNESS.parent / "corpus" / "corpus.txt"), default=None,
                    help="corpus manifest (bare --corpus = tests/corpus/corpus.txt)")
    ap.add_argument("--patches", nargs="+", default=[], help=".pd files and/or directories of .pd files")
    ap.add_argument("--out", default=None, help="output dir (default $SCRATCH_DIR/pdlang_sweep)")
    ap.add_argument("--jobs", type=int, default=1, help="patches in parallel (default 1)")
    ap.add_argument("--n", type=int, default=1, help="native hvcc builds per patch (default 1; pass --n 4 for a stability check)")
    ap.add_argument("--emcc-n", type=int, default=1, help="emcc hvcc builds per patch (default 1; pass --emcc-n 2 for a stability check)")
    ap.add_argument("--quick", action="store_true", help="N=1 native, 1 emcc (now the default too)")
    ap.add_argument("--no-emcc", action="store_true", help="skip the emcc oracle (wasm gated vs native hvcc)")
    ap.add_argument("--select", default=None, help="only rows whose name matches this regex")
    ap.add_argument("--geom", action="append", default=None, metavar="SR:BS:BLOCKS",
                    help="geometry (repeatable; default 48000:480:100). Every row runs at every --geom, plus any "
                         "per-line '@geom' of the corpus; rows not at 48000/480/100 get an @sr/bs/blocks suffix")
    ap.add_argument("--ctx-partition", default=None, metavar="LIST",
                    help="PDLANG_CTX_PARTITION (e.g. 1,7,64,480,13) for the NATIVE ctx candidate only "
                         "(the wasm ctx shim has no partition mode)")
    ap.add_argument("--compare-bin", default=None, metavar="OLD_PDLANG",
                    help="byte-identity mode: OLD vs --bin, .ll+.o for all 6 subcommands")
    ap.add_argument("--shim-dir", default=None, metavar="DIR",
                    help="link the candidates against DIR/pdlang_{render,ctx}_shim{,_wasm}.c instead of "
                         "tests/tools/ (for OLD-vs-NEW shim identity sweeps)")
    a = ap.parse_args()
    if a.shim_dir:
        sd = Path(a.shim_dir).resolve()
        for nm in ("pdlang_render_shim.c", "pdlang_ctx_shim.c",
                   "pdlang_render_shim_wasm.c", "pdlang_ctx_shim_wasm.c"):
            if not (sd / nm).is_file():
                ap.error(f"--shim-dir {sd}: missing {nm}")
        os.environ["PDLANG_SWEEP_SHIM_DIR"] = str(sd)
        print(f"sweep: shims from {sd}", flush=True)
    if a.quick:
        a.n, a.emcc_n = 1, 1
    if not a.corpus and not a.patches:
        ap.error("give --corpus and/or --patches")
    binp = str(Path(a.bin).resolve())
    if not os.access(binp, os.X_OK):
        ap.error(f"pdlang binary not executable: {binp}")
    out = Path(a.out or Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "pdlang_sweep").resolve()
    out.mkdir(parents=True, exist_ok=True)

    entries = []
    if a.corpus:
        entries += parse_corpus(resolve(a.corpus), out / "anchors_src")
    entries += patches_from_args(a.patches)
    try:
        cli_geoms = [parse_geom(s) for s in a.geom] if a.geom else [(SR, BS, BLOCKS)]
    except ValueError as ex:
        ap.error(str(ex))
    if a.ctx_partition is not None and not re.fullmatch(r"[1-9]\d*(,[1-9]\d*)*", a.ctx_partition):
        ap.error(f"--ctx-partition {a.ctx_partition!r} is not a comma list of positive ints")
    if not a.compare_bin:  # each row x each geometry (CLI geoms, then the line's own @geom)
        expanded = []
        for e in entries:
            if e.get("expect_error"):  # no render: one row, default geometry, no suffix
                expanded.append(dict(e, geom=DEFAULT_GEOM))
                continue
            gs = []
            for gm in cli_geoms + list(e.get("geoms") or []):
                if gm not in gs:
                    gs.append(gm)
            for gm in gs:
                expanded.append(dict(e, name=geom_name(e["name"], gm), geom=gm))
        entries = expanded
    if a.select:
        rx = re.compile(a.select)
        entries = [e for e in entries if rx.search(e["name"])]
    names = [e["name"] for e in entries]
    dups = sorted({n for n in names if names.count(n) > 1})
    if dups:
        ap.error(f"duplicate row names: {dups}")
    t0 = time.time()

    if a.compare_bin:
        old = str(Path(a.compare_bin).resolve())
        print(f"compare-bin: old={old}\n             new={binp}\n             patches={len(entries)}", flush=True)
        with cf.ProcessPoolExecutor(max_workers=max(1, a.jobs)) as ex:
            res = list(ex.map(compare_entry, entries, [old] * len(entries), [binp] * len(entries),
                              [out / "compare"] * len(entries)))
        same = sum(x["same"] for x in res)
        diff = sum(len(x["diff"]) for x in res)
        err = sum(len(x["err"]) for x in res)
        for x in res:
            for dname in x["diff"]:
                print("DIFFER", x["anchor"], dname)
            for sub, msg in x["err"]:
                print("EMIT_ERR", x["anchor"], sub, msg)
        (out / "compare.json").write_text(json.dumps(res, indent=1))
        print(f"patches={len(entries)} files identical={same} differing={diff} emit_errors={err}")
        print(f"wall time: {time.time() - t0:.1f} s")
        return 0 if diff == 0 and err == 0 else 1

    if (a.n > 1 or a.emcc_n > 1) and (os.environ.get("PDLANG_REFCACHE", "on").strip().lower() or "on") == "on":
        # --n / --emcc-n > 1 is a STABILITY run (hvcc's build-to-build spread). It needs fresh builds,
        # not stored ones, so it turns the hvcc reference store off (PDLANG_REFCACHE=verify stays verify).
        os.environ["PDLANG_REFCACHE"] = "off"
        print("sweep: --n / --emcc-n > 1 is a stability run: hvcc reference store OFF (PDLANG_REFCACHE=off)", flush=True)
    use_emcc = not a.no_emcc
    print(f"sweep: bin={binp}\n       patches={len(entries)} native-hvcc N={a.n} "
          f"emcc-hvcc N={a.emcc_n if use_emcc else 'off'} jobs={a.jobs} "
          f"geoms={' '.join('%d/%d/%d' % gm for gm in cli_geoms)} (+ per-line @geom) "
          f"ctx-partition={a.ctx_partition or 'off'}\n"
          f"       out={out}", flush=True)
    rows = [None] * len(entries)
    with cf.ProcessPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        futs = {(ex.submit(error_row, e, binp, out / "errrows") if e.get("expect_error") else
                 ex.submit(sweep_row, e, binp, out / "rows", a.n, a.emcc_n, use_emcc, e["geom"], a.ctx_partition)): i
                for i, e in enumerate(entries)}
        for fu in cf.as_completed(futs):
            i = futs[fu]
            try:
                rows[i] = fu.result()
            except Exception as exn:  # a crash in one row is a failing row, not a lost one
                rows[i] = {"anchor": entries[i]["name"], "errors": [f"SWEEP_CRASH: {exn}"]}
            st = "FAIL" if rows[i]["errors"] else "ok"
            print(f"  [{sum(r is not None for r in rows)}/{len(rows)}] {st} {rows[i]['anchor']}", flush=True)
    wall = time.time() - t0

    srows = [r for r in rows if not r.get("expect_error")]
    erows = [r for r in rows if r.get("expect_error")]
    lines = ([table_header()] + [table_line(r) for r in srows]) if srows else []
    if erows:
        lines += ["", f"# expected-error rows (expect=error: all 6 emits rc {EMIT_ERR_RC} + matching diagnostic)",
                  f"{'patch'.ljust(40)} {'st':>4} rc[6] (mul,ctx,mul-wasm,ctx-wasm,mul-arm,ctx-arm) / diagnostic"]
        lines += [error_table_line(r) for r in erows]
    mrows = [r for r in srows if r.get("hv_channels") == 1]
    if mrows:
        lines += ["", "# mono rows (hvcc renders 1 channel; pdlang's left channel is scored, its right channel must be "
                      "all +0.0 bits): extra-channel non-+0.0 samples natM/natC/wasmM/wasmC"]
        lines += [f"{r['anchor'][:40].ljust(40)} {'FAIL' if r['errors'] else 'ok':>4} xnz="
                  f"{g(r, 'natM_xnz')}/{g(r, 'natC_xnz')}/{g(r, 'wasmM_xnz')}/{g(r, 'wasmC_xnz')}" for r in mrows]
    if srows:  # NON-gating exactness report (never touches `fails` or the exit code)
        lines += inexact_lines(srows)
        lines += nonfinite_lines(srows)  # NON-gating non-finite sample counts
        lines += deadfma_lines(srows)  # rows whose hvcc C has dead-chain fmas
    fails = [r for r in rows if r["errors"]]
    summary = (f"rows={len(rows)} pass={len(rows) - len(fails)} fail={len(fails)} "
               f"expect_error_rows={len(erows)} inexact={len(inexact_rows(srows))} "
               f"nonfinite={len(nonfinite_rows(srows))} "
               f"total_hvfma={sum(r.get('hvfma', 0) or 0 for r in rows)} wall={wall:.1f}s")
    (out / "rows.json").write_text(json.dumps(rows, indent=1))
    (out / "table.txt").write_text("\n".join(lines + ["# " + summary]) + "\n")
    (out / "judge_rows.txt").write_text("\n".join(judge_line(r) for r in sorted(rows, key=lambda r: r["anchor"])) + "\n")
    print()
    print("\n".join(lines))
    print("\n# " + summary)
    print("# columns: hvI/emI = hvcc intra-cluster (native/emcc); em≠hv = differing samples emcc build0 vs native build0;")
    print("#   natM/natC = SNR vs native hvcc; wM|wC/em = wasm SNR vs emcc oracle (gated), /hv = vs native hvcc (beside);")
    print("#   dE/dN = differing samples vs emcc build0 / native build0; fma n/w/a = llvm.fma.f32 native/wasm/arm (mul|ctx);")
    print("#   fm = fast-math IR lines; hlp = pdlang.fmaf.cr calls; arm = hard-float link M/C; vfma = vfma.f32 M/C")
    print(f"# outputs: {out / 'table.txt'}  {out / 'rows.json'}  {out / 'judge_rows.txt'}")
    if srows:  # report-only, after every other line (so those lines do not move)
        seg = segser_lines(srows)
        (out / "segser.txt").write_text("\n".join(seg) + "\n")
        print("\n".join(seg))
    if fails:
        print(f"\nSWEEP FAIL: {len(fails)} row(s) fail the bar:")
        for r in fails:
            for e in r["errors"]:
                print(f"  FAIL {r['anchor']}: {e}")
        return 1
    print("\nSWEEP PASS: every row passes the bar")
    return 0


if __name__ == "__main__":
    sys.exit(main())
