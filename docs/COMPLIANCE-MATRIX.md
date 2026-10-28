# pdlang — Language Compliance Matrix

> **Owner: the JUDGE.** Updated once per judge cycle (see `tasks/TASKS.md` →
> "Standing judge duty: compliance matrix"). This is the single at-a-glance map of
> how much of the hvcc Pd object surface pdlang actually covers — the concrete,
> per-object expression of **G1 (parity)** and **G3 (real compiler: Rust parser +
> LLVM IR)**. It is DERIVED from verified evidence, never aspiration: a row only
> leaves `none` when the judge has reproduced the evidence itself (C6).
>
> **Parity definition (Charter):** the object surface below is hvcc's own
> `core/hv2ir/HLang*.py` set; "feature parity" (G1) = pdlang passes hvcc's
> `tests/pd/**` vectors for these objects under the SNR-cluster oracle.
>
> Last updated: **cycle 34 (judge wake — ACCEPT; NO new objects — output exactness + gate breadth. `dac~` now lowered as hvcc's accumulation (`O = 0.0f; O = s + O`, a plain `fadd s, +0.0` render + ctx, native/wasm32/thumbv7em; kept in the final objects as `vaddss` / `f32.add` / `vadd.f32`) → **signed zero at dac~ PASSES (R27 CLOSED)**; every `alloca` of `pdlang_render` hoisted to `entry` (B3, R23 CLOSED). Judge's own probes (`harness/evidence/judge-probes-cycle34/RESULTS.md`): 4 FRESH patches k1/k2 (3-edge fan-in with 1e8 / −1e8 cancellation, two connect orders), k3 (left dac inlet unconnected, right −0.0), k5 (two-signal `*~` by a zero signal) × 48000/480, 44100/37, 48000/1, 96000/64 with `--ctx-partition 1,7,64,480,13` → **16/16 rows inf, 0 differing on every column**; on base `1a6ce16` k3/k5 differ on 1473–27861 samples per row (signed zero) → the fix is what moved them. bs-1 renders at 44100/1/20000 (j21, p6) run on wasm (base: trap). `ci/run.sh full` EXIT 0 with the gated quick sweep at **111 rows** (vd~ probes + j20–j24 now in the corpus) 111/111 in 196.7 s; `ci/run.sh sweep-neg` (new, negative corpus) EXIT 0; `ci/run.sh model` (new) MODEL EXACT. Bench test-osc 1.0043 → 1.1504 ns/sample (+14.5 %, the extra `fadd`; ratio 0.2287 vs hvcc).)**
>
> _(cycle 33 header, retained):_ **cycle 33 (judge wake — ACCEPT; `vd~` / `delread4~` (variable delay read, hvcc `libs/pd/vd~.pd` op for op: tabhead, ×sr/1000, clamp [0, size−1], floor, wrap, 2 × tabread, fma interpolation; the writer keeps the mirror slot) lowered render + ctx, native/wasm32/thumbv7em → **34 signal objects**; hvcc VERBATIM `test-vd.pd` (a bare `table del-name 1024`, renders exact silence like hvcc — a weak test) → **9 verbatim**. Judge's own probes (`harness/evidence/judge-probes-cycle33/`): 5 FRESH vd~ patches j20–j24 (clamp at both ends, modulated feedback, fractional `delread4~` + read at exactly the write size, phasor-swept delay → hip~ → lop~, vd~ before its writer + fixed delread~) × 48000/480, 44100/37, 48000/1, 96000/64 + w1's 10 at 96000/64 → **40/40 rows: native render+ctx (partitioned) inf, wasm render+ctx inf vs emcc and native hvcc**, fma == hvcc, 0 fast-math, ARM link 0 `.f64`; +1-sample mutant 29.07 dB, gain mutant 77.37 dB; 5 hard errors. **NEW R27:** j22 shows 600 signed-zero samples (pdlang −0.0, hvcc +0.0: hvcc accumulates `out = y + 0.0f` at dac~) at inf dB — pre-existing, fix cycle 34. `--compare-bin` 86 patches × 12 **1032/1032 identical** vs `82fc17b`. **`ci/run.sh full` now GATES the 89-row quick sweep** (157 s) → R14 CLOSED. Control layer: `harness/control_model.py` (judge: verbatim test-line/test-phasor-signal + 2 fresh probes × 3 geometries incl. 96000/64, 12/12 0 differing vs native and emcc) — modelled, not lowered.)**
>
> _(cycle 32 header, retained):_ **cycle 32 (judge wake — ACCEPT; `delwrite~` / `delread~` (fixed delay) lowered as a static ring buffer with hvcc's float32 init chain (render + ctx, native/wasm32/thumbv7em; ctx ABI Option A: capacity at a compile-time max sr, `pdlang_ctx_max_sr()`); 32 signal objects; hvcc VERBATIM `test-delwrite.pd` passes → 8 verbatim signal tests. Judge's own probes (`harness/evidence/judge-probes-cycle32/`): 5 FRESH delay patches j15–j19 (sub-sample read clamp 0.01 ms + 33.3 ms on one line → hip~; feedback through lop~; two independent lines multiplied; the `trunc(D)==size` quirk at 2.5 ms + a 1 ms reader; reader created first in file order → bp~) + the verbatim patch, at 48000/480, 44100/37, 96000/64 and 48000/1 → **24/24 rows pass: native render+ctx (ctx through partition `1,7,64,480,13`) inf dB, wasm render+ctx inf dB / 0 differing vs the emcc oracle and vs native hvcc**, fma == hvcc, 0 fast-math, ARM link 0 `.f64`; onsets match the formula (e.g. 33.3 ms → 1598 samples, 2.5 ms @48k → 0 = quirk, @44.1k → 110). Committed `ci/run.sh sweep` (cycle-32 `harness/sweep.py`): 73-row corpus + w1's 8 delay patches + j16–j19 → 85/86 pass, the 1 failure = my own first j15 with a 0 ms reader, a deliberate hard error. Read ±1 sample mutants 18.66 / 15.25 dB. 7 hard errors reproduced. `sr > max` (11 values incl. 1e9/±inf/NaN/0/<0) under ASan with 4 KiB guards: no out-of-bounds write. `--compare-bin` 73 corpus rows × 6 subcommands × {.ll,.o} **876/876 byte-identical** vs master `3d41ebb` (judge-built).)**
>
> _(cycle 31 header, retained):_ **cycle 31 (judge wake — ACCEPT; `biquad~`, `cpole~`, `czero~`, `czero_rev~` lowered (render + ctx, native/wasm32/thumbv7em) as hardcoded expansions of hvcc's `libs/pd/*.pd` bodies; 30 signal objects. Judge's own sweep (`harness/evidence/judge-probes-cycle31/`) on 6 FRESH probes j9–j14 + the worker's 12 `q_*` probes: native render+ctx **36/36 inf dB**, wasm render+ctx **36/36 inf dB, 0 differing samples vs the emcc oracle** and vs native hvcc, emcc-hvcc == native-hvcc 18/18, `llvm.fma.f32` == hvcc `__hv_fma_f` on every target (65 fmas), 0 helper, 0 fast-math, ARM 36/36 hard-float link (0 `.f64`, `vfma` == IR fma); non-silent (hvcc rms 0.019–0.997); 4 judge mutants −21.78…1.58 dB; 4 hard errors reproduced. 47 anchors × 6 subcommands × {.ll,.o} **564/564 byte-identical** vs master `a644ed1` (judge-built). Delay lines: hvcc `delwrite~`/`delread~` MODELLED sample-exactly (`harness/delay_model.py`, judge: verbatim + 3 fresh probes, 5 geometries incl. bs 37, 0 differing vs native AND emcc hvcc) — not yet lowered.)**
>
> _(cycle 30 header, retained):_ Last updated: **cycle 30 (judge wake — ACCEPT; NO object changes — B6 part 2. **The wasm column is now vs the D54 emcc oracle** (hvcc C built with emcc 6.0.13 INSIDE `pdlang-ci:c30`, run under wasmtime 50). wasm fma is plain `llvm.fma.f32` → wasi-sdk-34 libc `fmaf` again (`wasmfma.rs` deleted, B5). Judge's own sweep (`harness/evidence/judge-probes-cycle30/`) on 55 patches (47 anchors + j1–j5 + 3 fresh j6–j8): wasm render+ctx **110/110 inf dB, 0 differing samples vs emcc-hvcc** and vs native hvcc; native render+ctx 110/110 inf; emcc-hvcc == native-hvcc bit-for-bit on all 55; fma == hvcc on every target, 0 helper, 0 fast-math; ARM 110/110 hard-float link. Own 4,000,000-triple fmaf set: wasi-sdk 34 and emcc 0 mismatches vs glibc (naive-double control 374,401). exp~ wasm inf / 0 differing → R21 CLOSED. `ci/run.sh full` EXIT 0 with the wasm leg gating on the emcc oracle.)**
>
> _(cycle 29 header, retained):_ Last updated: **cycle 29 (judge wake — ACCEPT; NO object changes — toolchain cycle. Every row below was RE-PROVEN on the new toolchain (LLVM 23.1.4 / inkwell 0.11, wasi-sdk 34, wasmtime 50, ARM GNU 15.2.1, hvcc oracle built by gcc 13.3 in the `pdlang-ci:c29` container): judge's own sweep of the 47 anchors native render+ctx 94/94 inf dB, wasm render+ctx 94/94 inf dB vs the container native-hvcc, fma == hvcc 47/47, 0 fast-math, ARM 94/94 hard-float link (0 `.f64`, 0 d16+, `vfma` == IR fma); 5 fresh probes (exp~, cos~→hip~, noise~→rzero~→clip~→lop~, sqrt~→bp~ + rpole~, wrap~/max~/min~//~) inf on all 4 candidates, ARM link OK. **emcc oracle (D54) built:** judge 6 patches × 2 NEW-toolchain wasm candidates vs hvcc-on-emcc 12/12 inf dB, 0 differing. `exp~` wasm now inf vs the container/emcc oracles (178.81 dB only vs the HOST glibc-2.26 hvcc). The wasm column switches to the emcc oracle in cycle 30 — until then "wasm inf" means vs the container's native hvcc.)**
>
> _(cycle 28 header, retained):_ Last updated: **cycle 28 (judge wake — ACCEPT; `sqrt~` (hvcc's masked composite: `x > 0 ? sqrtf(x) : +0.0` on HV_SIMD_NONE, where `__hv_and_f` is a float SELECT, not a bitwise and) and the raw filters `rpole~` / `rzero~` / `rzero_rev~` as user objects with a per-sample signal coefficient (one f32 state cell each), render + ctx. Judge-reproduced on 5 fresh patches: native render+ctx and wasm render+ctx **inf dB 20/20**, pdlang fma == hvcc 5/5, 0 NaN, ctx partition `1,7,64,480,13` byte-identical 5/5; 3-way judge mutant (rpole sign / rzero↔rev swap / unmasked sqrt) −inf…1.13 dB; 4 hard errors; 47 anchors × 6 subcommands + patch-less 285/285 byte-identical vs 4b94230; ARM 10/10 objects 0 `.f64`/d16+, `vfma` == IR fma, hard-float link OK. 26 signal objects. **wasm columns are vs the NATIVE-hvcc oracle; D54 switches the wasm oracle to hvcc-on-emcc — every wasm row must be re-proven against it (scheduled cycle 30).**)**
>
> _(cycle 27 header, retained):_ Last updated: **cycle 27 (judge wake — ACCEPT; SignalMath unary `abs~` / `exp~` / `q8_sqrt~` (`llvm.fabs/exp/sqrt.f32`) and the `cos~` composite (hvcc `libs/pd/cos~.pd` body, 2 inner fmas) lowered render + ctx; wasm32 objects now compute fma with a private correctly-rounded IR helper (R20 CLOSED). Judge-reproduced on 6 fresh patches: native render+ctx inf dB 6/6, wasm inf 4/6 and 176.37 / 180.06 dB on the two exp~ patches (R21: wasi `expf` not CR), pdlang fma == hvcc 6/6; 10,010,648-triple fma sweep 0 value mismatches vs glibc (stock wasi 18,706); 47 anchors native/ctx/ARM 190/190 byte-identical vs b94e7ad, wasm = fma replacement only; ARM 8/8 hard-float link. 22 signal objects.)**
>
> _(cycle 25 header, retained):_ Last updated: **cycle 25 (judge wake — ACCEPT; signal-inlet FAN-IN now SUMMED as a left fold in hvcc's effective `inlet_connections` order (connect order; `r~` then binop edges re-appended), render + ctx, unverified shapes hard errors — judge-reproduced inf dB native+wasm+ctx on 4 fresh fan-in patches incl. a connect-order permutation that renders −7.78 dB apart and still matches hvcc; R18 CLOSED. thumbv7em objects now AAPCS-VFP hard-float, VFPv4-D16 single-precision (0 `.f64`, 0 d16+), hard-float link OK on 7 patches × render+ctx — R17 CLOSED at emit/link level (no ARM run, D16). Native/wasm emission unchanged (380/380 cmp vs 39631b0). The "one connection per signal inlet" qualifier of cycle 24 is LIFTED; residual R16: a `*~` feeding a fan-in add is fused by hvcc (154.43 dB, passes).)**
>
> _(cycle 24 header, retained):_ Last updated: **cycle 24 (judge wake — ACCEPT; ADDITIVE persistent-state ABI `pdlang_ctx_size`/`pdlang_init`/`pdlang_process` via `render-emit-ctx[-wasm|-arm]`; judge-reproduced cmp-IDENTICAL to the whole-render path on all 47 anchors native+wasm (regular, random partitions 1..1100, two interleaved ctxs with different partitions, re-init mid-stream) and inf dB vs hvcc native+wasm on all 47. No object row changes. NEW judge finding R18: signal-inlet FAN-IN (two edges into one signal inlet, which Pd/hvcc sum) is SILENTLY mis-lowered (pdlang takes the first edge) — measured 0.17–6.01 dB on fresh patches; every object row below is therefore qualified to ONE connection per signal inlet.)**
>
> _(cycle 23 header, retained):_ Last updated: **cycle 23 (judge wake — ACCEPT; signal `s~`/`r~` (+ `send~`/`receive~`) lowered with hvcc's `__var~f` write/read semantics, decided PER `r~` by hvcc's file-order-dependent schedule (alias or one-sample delayed var); hvcc VERBATIM test-send_receive.pd now clusters — 7 verbatim `tests/pd/signal` patches pass: test-osc, test-wrap, test-noise, test-lop, test-hip, test-bp, test-send_receive).**
>
> _(cycle 22 header, retained):_ Last updated: **cycle 22 (judge wake — ACCEPT; `bp~ <fc> <q>` lowered as a composite over an INTERNAL `Signal::Biquad` (= hvcc `__biquad_k~f`, coefficients computed at init from the runtime sr in hvcc's f32 loadbang order); hvcc VERBATIM test-bp.pd now clusters (seed-pinned) — 6 verbatim `tests/pd/signal` patches pass: test-osc, test-wrap, test-noise, test-lop, test-hip, test-bp).**
>
> _(cycle 21 header, retained):_ Last updated: **cycle 21 (judge wake — ACCEPT; `noise~` lowered (int32 LCG + folded hvcc `random` init) under an opt-in SEED-PINNED hvcc oracle; hvcc VERBATIM test-noise.pd, test-lop.pd, test-hip.pd now cluster — 5 verbatim `tests/pd/signal` patches pass: test-osc, test-wrap, test-noise, test-lop, test-hip).**
>
> _(cycle 20 header, retained):_ Last updated: **cycle 20 (judge wake — ACCEPT; `hip~ <f>` added as the FOURTH composite object over the cycle-19 internal `RPole` (b = −c) plus pdlang's SECOND stateful primitive, an internal zero-init one-sample delay = hvcc `rzero~`/`__del1~f`, and a k-rate gain (c+1)·0.5).**
> Judge re-read hvcc `pd2hv/libs/pd/hip~.pd` (`@hv_arg $1 fc float 0 false`, `max 1` → `* 6.28319` → `/` sr → msg `1 $1` → `-` → `clip 0 1` → `t a a`: `+ 1`→`* 0.5`→`*~`; `* -1`→`sig~`→`__rpole~f` inlet 1),
> `rzero~.pd` (`x − __del1~f(x)·a`), `HvSignalDel1.h` NONE `*bOut = o->x; o->x = bIn0;`, `HvSignalDel1.c` `o->x = 0.0f`. Re-ran `ci/run.sh full` (env -i) on integration b4fe7e5: EXIT 0, fmt+clippy, 77/77,
> test-osc.pd native+wasm inf dB and IR byte-identical to the committed refs; master post-merge 27d17fc has the identical tree. FOURTEEN fresh judge hip~ patches all inf dB native+wasm (none silent);
> discrimination hip~ 441 vs 440 = 55.52 dB; lop~ IR (13 cycle-19 judge patches + test-osc/test-wrap, native+wasm) byte-identical to the cycle-19 binary.
>
> _(cycle 19 header, retained):_ Last updated: **cycle 19 (judge wake — ACCEPT; `lop~ <f>` added as the THIRD composite object and pdlang's FIRST stateful/feedback kernel, an internal one-pole `RPole` = hvcc `__rpole~f`).**
> Judge re-read hvcc `pd2hv/libs/pd/lop~.pd` (`@hv_arg $1 fc float 22050`, msg `6.28319 $1` → `/`, `clip 0 1`, `- 1` → `sig~` → `__rpole~f` inlet 1),
> `HvSignalRPole.h` NONE `*bOut = bIn0 - bIn1 * o->ym; o->ym = *bOut;`, `HvSignalRPole.c` `ym = 0.0f`. Re-ran `ci/run.sh full` (env -i) on integration 111813e AND on master 859f8af post-merge: EXIT 0, 69/69,
> native+wasm inf dB; test-osc.pd native+wasm IR byte-identical. Eleven FRESH judge patches + hvcc verbatim test-osc.pd/test-wrap.pd cluster inf dB native+wasm; discrimination `lop~ 441` vs `lop~ 440` = 55.76 dB.
>
> Previously (cycle 18): **cycle 18 (judge wake — ACCEPT; `wrap~` added as the SECOND composite object, `x − floor(x)` via an internal `llvm.floor.f32`; hvcc's own `tests/pd/signal/test-wrap.pd` now clusters END TO END).**
> Judge re-read hvcc `pd2hv/libs/pd/wrap~.pd` (`inlet~ → pd @hv_obj __floor~f → -~:1`, input also on `-~:0`), `heavy.ir.json` `__floor~f`,
> `SignalMath.py` → `__hv_floor_f`, `HvMath.h` HV_SIMD_NONE `hv_floor_f(bIn)`, `HvUtils.h` `floorf`. Eight FRESH judge patches + hvcc's verbatim
> test-wrap.pd cluster inf dB native+wasm; discrimination `*~ 7.2` vs `*~ 7.3` = 8.14 dB; test-osc.pd native+wasm IR byte-identical; 0 fast-math; 61/61 tests.
>
> Previously (cycle 17): **cycle 17 (judge wake — ACCEPT; standalone `phasor~ <f>` added as a constant-frequency SOURCE, hvcc k-rate `__phasor_k~f`).**
> Judge re-read hvcc `phasor~.pd` / `HLangPhasor.py` / `HvSignalPhasor.c/.h` (HV_SIMD_NONE): zero initial phase, `inc = (int32)(f*(2^32/sr))`,
> output `bitcast((phase>>9)|0x3F800000) − 1` BEFORE `phase += inc`, default freq 0. Six FRESH judge patches (not the worker's) cluster
> inf dB native+wasm; discrimination 524 vs 523 Hz = 3.01 dB; test-osc.pd native+wasm IR byte-identical; 0 fast-math; 56/56 tests.
>
> Previously (cycle 16): **cycle 16 (judge wake — ACCEPT; `clip~` added through the unified graph-walk pass as the FIRST composite/abstraction object, a hardcoded expansion to the cycle-15 `min~`/`max~` arms).**
> Cycle 16 lowers `clip~ <lo> <hi>` as `max(min(x, hi), lo)` — hvcc's REAL `pd2hv/libs/pd/clip~.pd` nesting
> (`inlet~ → min~ $2 → max~ $1 → outlet~`, `@hv_arg $1` lower default 0, `$2` upper default 1). The judge
> re-read the file: `#X text` lines count as objects, so 6=`min~ $2`, 7=`max~ $1`, connects `0→6→7→3`.
> This CORRECTS the cycle-15/16 wording `min(max(x,lo),hi)` (the two differ only when lo > hi; hvcc yields lo).
> Judge-reproduced on FRESH patches of my own (not the worker's): `sig~ 2 → clip~ -0.7 1.1`, `osc~ 330 →
> clip~ -0.3 0.6`, inverted `clip~ 0.4 -0.2`, and no-arg `clip~` all cluster with hvcc at inf dB native+wasm;
> discrimination (pdlang upper 0.55 vs hvcc 0.6) 23.57 dB sub-threshold; emitted IR
> `%min = call float @llvm.minnum.f32(float %s2, ...)` → `%max = call float @llvm.maxnum.f32(float %min, ...)`;
> 0 fast-math; test-osc.pd native+wasm IR byte-identical; 50/50 tests; `src` diff `slice0.rs` only.
>
> Previously (cycle 15): `max~` + `min~` added through the unified graph-walk pass as the two remaining elementary SignalMath binops — a genuinely NEW lowering KIND: comparison-min/max.
> Cycle 15 added `max~`/`min~` as `Signal::Max`/`Signal::Min` binop variants lowered via the
> `fmaxf`/`fminf`-equivalent LLVM intrinsics **`llvm.maxnum.f32` / `llvm.minnum.f32`** (declared lazily
> the same way `llvm.fma.f32`/`llvm.fabs.f32` are) — NOT an invented `fcmp ogt/olt + select` (which
> propagates NaN and mishandles signed zero, diverging from hvcc). This is the C1 match-hvcc point:
> hvcc maps `max~`/`min~` → `SignalMath` max/min (`PdBinopObject.py`) and the harness compiles the
> `HV_SIMD_NONE` path where `__hv_max_f`/`__hv_min_f` = scalar `fmaxf`/`fminf` (`HvUtils.h`), and
> `llvm.maxnum`/`minnum` are the exact LLVM equivalent. Intrinsics ARE available through inkwell 0.4 /
> llvm-sys-110 (verifier accepts them) — no fallback needed. Each reuses the shared `resolve_binop_right`
> (two-signal + signal×scalar), NO new DSP kernel, 0 fast-math (C2) — the `master..integration` `src/`
> diff is `slice0.rs` only. Judge-reproduced: I emitted the two-signal `osc~ 440 max~ osc~ 110 → dac~`
> and `min~` IR myself → `%max = call float @llvm.maxnum.f32(float %s2, float %s218)` /
> `%min = call float @llvm.minnum.f32(float %s2, float %s218)` (two SSA oscillator operands — genuinely
> two signals), 0 fast-math; `ci/run.sh full` exit 0 on the integration tree AND on master post-merge
> (45 tests: 39 + 6 new; native+wasm inf dB; `slice0_has_no_fast_math` + `graph_walk_has_no_fast_math`
> green); `test-osc.pd` native IR body byte-identical to the committed cycle-8…14 reference. Worker
> (collector-/judge-corroborated): two-signal + scalar `max~`/`min~` cluster with hvcc at inf dB
> native+wasm, discrimination (perturbed `osc~ 441` vs hvcc `440`) 0.92 dB sub-threshold. This completes
> the SignalMath binop family (`*~`/`+~`/`-~`/`/~`/`max~`/`min~`) and unlocks the `clip~` abstraction
> (hvcc `clip~.pd` = `min~ $2` → `max~ $1`). C6 fragment-commit bar held a 5th consecutive cycle.
> The cycle-14 note below is retained.
>
> _(cycle 14 note, retained):_ Cycle 14 added `sig~` as a `Signal::Sig(node, k)` SOURCE variant lowered to a plain `ConstantFP`
> (no signal inlet, no phase accumulator, no kernel, no arithmetic, 0 fast-math) — the
> `master..integration` `src/` diff is `slice0.rs` only. No-arg default 0 matches hvcc's `SignalVar`.
> Judge-reproduced on patches I emitted myself: `sig~ 0.25 → dac~` (bare constant store, no phase/FMA)
> and `osc~ 440 * sig~ 0.5 → dac~` (one phase slot, `fmul` with the sig~ constant as inlet-1 operand —
> genuinely a composed source, not a `*~ 0.5` scalar) each cluster with hvcc at **inf dB native+wasm**;
> perturbed `sig~ 0.6` → 13.98 dB sub-threshold. `test-osc.pd` native+wasm IR byte-identical to cycle
> 8…13; all eight arithmetic anchors green. `ci/run.sh full` exit 0 (39 tests: 34 + 5 new sig~ tests;
> `slice0_has_no_fast_math` + `graph_walk_has_no_fast_math` green). C6 fragment-commit bar held a 4th
> consecutive cycle. The cycle-13 note below is retained.
>
> _(cycle 13 note, retained):_ Cycle 13 added `-~` (signal subtract) + `/~` (signal divide).
> Cycle 13 added the last two siblings of `*~`/`+~` — `-~` (plain `fsub`) and `/~` (plain `fdiv`) —
> each a single new dispatch arm in `slice0::build_module_from_graph` reusing the shared
> `resolve_binop_right`, finishing the four-operation SignalMath arithmetic family. NO new DSP
> kernel, NO new builder, NO `pdparse.rs`/`lib.rs`/`main.rs` change — the `master..integration`
> `src/` diff is `slice0.rs` only. Judge-reproduced on patches I wrote myself: two-signal
> `osc~ 440 − osc~ 110 → dac~` (`%sub = fsub float %s2, %s218`) AND `osc~ 440 / osc~ 110 → dac~`
> (`%div = fdiv float %s2, %s218`) each cluster with hvcc's render of the SAME patch at **inf dB
> native+wasm**; scalar `-~ 0.5` / `/~ 2.0` forms too. Both ops are NON-COMMUTATIVE and the
> operand order is correct (inlet 0 = left, inlet 1/arg = right). **The one non-mechanical point —
> `/~` divide-by-zero:** hvcc's `__hv_div_f` forces `(divisor != 0) ? (a/b) : 0`, NOT a bare
> `fdiv`; pdlang MATCHES it via `fcmp oeq + select` (judge-reproduced in the emitted IR: a
> `%divzero = fcmp oeq … 0` → branch → `phi [0.0],[%div]` block, 0 fast-math) — this is match-hvcc
> (C1), not an invented guard. The two-signal `/~` patch's divisor (osc~ 110) crosses zero every
> cycle, so the guard is genuinely exercised, and its inf dB cluster is the proof the match is
> bit-exact. Discrimination holds (perturbed `/~` divisor osc~ 111 → −0.03 dB sub-threshold).
> ALL five regression anchors (`test-osc.pd` native+wasm IR byte-identical to cycle 8…12, both
> `*~`, both `+~`) still cluster inf dB through the unified pass (judge-reproduced). `ci/run.sh
> full` exit 0 (34 tests: 26 + 8 new `-~`/`/~` tests; `graph_walk_has_no_fast_math` extended to
> all eight `*~`/`+~`/`-~`/`/~` forms + `slice0_has_no_fast_math` green). The cycle-12 note below
> is retained.
>
> _(cycle 12 note, retained):_
> Cycle 12 added the FIRST object since the cycle-11 consolidation, and did so as a near-free
> test of that consolidation's generality: `+~` (signal add) is a single new dispatch arm in
> `slice0::build_module_from_graph` — the sibling of `*~`, a plain `fadd` instead of `fmul`,
> with the identical two-signal / signal×scalar operand shape (`MulRight` → shared `BinRight`,
> operand resolution factored into `resolve_binop_right`). NO new DSP kernel, NO new builder,
> NO `pdparse.rs` change. Judge-reproduced on patches I wrote myself: scalar
> `osc~ 440 → +~ 0.5 → dac~` AND two-signal `osc~ 440 + osc~ 110 → dac~` each cluster with
> hvcc's render of the SAME patch at **inf dB native+wasm**; the two-signal add is
> `%add = fadd float %s2, %s218` (sum of TWO oscillator SSA values, two phase accumulators —
> genuinely two signals, not a scalar in disguise), 0 fast-math; a same-topology `*~` emits
> `fmul` and `+~` emits `fadd` (class-driven dispatch, confirmed). Discrimination holds
> (perturbed two-signal osc~ 111 → −0.00 dB sub-threshold vs hvcc's original). BOTH `*~`
> patches still cluster inf dB through the unified pass, and `test-osc.pd` native+wasm IR is
> **byte-identical** to cycle 8/9/10/11 (judge-reproduced, 0 fast-math). `ci/run.sh full`
> exit 0 (26 tests: 21 + 5 new `+~` tests; `graph_walk_has_no_fast_math` extended to the `+~`
> forms + `slice0_has_no_fast_math` green). The cycle-11 note below is retained.
>
> _(cycle 11 note, retained):_
> Cycle 11 did NOT add a new object class — it paid down the cycle-10 debt. The two
> cycle-10 standalone per-chain builders (`build_slice0_module` for osc~/dac~ and
> `build_mul_module_from_chain` for osc~/`*~`/dac~) are replaced by ONE graph-walking
> lowering pass, `slice0::build_module_from_graph`, lowering `osc~`/`*~`/`dac~` from a
> single path driven by the parsed nodes+edges (resolve each dac~ inlet by walking parsed
> edges back through `*~` to `osc~`; one phase accumulator per interned `osc~`; each node
> evaluated once per sample via a memoised `eval_node` cache — correct Pd dataflow). The
> redundant second builder (`build_mul_module_from_chain`/`build_mul_module_from_text`/
> `mul_chain_from_patch`/`MulChain`) is DELETED (judge-reproduced: 0 grep hits). As a
> natural consequence the **two-signal `*~` (`osc~ * osc~`), a hard error in cycle 10, now
> works**: judge-reproduced on a NEW `osc~ 440 × osc~ 110 → dac~` patch, my render clusters
> with hvcc's render of the SAME patch at **inf dB native+wasm**, the multiply is
> `%mul = fmul float %s2, %s218` (product of TWO oscillator SSA values, two phase
> accumulators — genuinely two signals, not a scalar in disguise), 0 fast-math. The
> scalar-`*~` patch still clusters inf dB through the unified pass. Discrimination holds
> (perturbed two-signal osc~ 111 → −3.01 dB sub-threshold). `test-osc.pd` native+wasm IR
> **byte-identical** to cycle 8/9/10 (judge-reproduced), `ci/run.sh full` exit 0 (21 tests,
> new `graph_walk_has_no_fast_math` + `two_signal_differs_from_scalar` + C2 guard green).
> So `*~`'s status strengthens from `parsed (…scalar-arg) / native+wasm inf` (a standalone
> builder) to **`parsed (osc~→*~→dac~ via general graph-walk; scalar AND two-signal forms)
> / native+wasm inf`**. Still three objects (`osc~`, `*~`, `dac~`) — no new class — but now
> lowered from ONE pass that future objects plug into. The cycle-10/9/8 notes below are retained.
>
> _(cycle 9 note, retained):_ Cycle 9 hardened `pdparse.rs`'s node-index rule to count ALL node-creating records
> (`#X obj`/`#X msg`/`#X floatatom`/`#X symbolatom`/`#X text`/`#X restore` + any
> unrecognised `#X <class>` as a tracked placeholder, never skipped), proven by a new
> mixed-node test that mis-wires under the OLD `#X obj`-only rule (judge-reproduced: the
> test fails when the fix is reverted). `test-osc.pd` indices unchanged and its emitted
> IR byte-identical (0 fast-math, judge-reproduced), `ci/run.sh full` exit 0 native+wasm
> inf dB. So the `osc~`/`dac~` `parsed (test-osc.pd subset)` status is now **robust to
> mixed-node indexing** — still a one-patch subset, NOT general-object parsing, and no
> new object was emitted. The cycle-8 note below is retained.
>
> _(cycle 8 note, retained):_ **cycle 8 (judge wake — ACCEPT of the Phase-3 parser-opening cycle).**
> Cycle 8 landed pdlang's FIRST native Pd patch parser (`src/src/pdparse.rs`) and wired
> `build_slice0_module` to derive the osc~ frequencies + dac~ L/R routing from a PARSE of
> `test-osc.pd` (literals gone) — judge-reproduced: parsed-path IR byte-identical to the
> hand-built IR, 0 fast-math, native+wasm inf dB, `ci/run.sh full` exit 0 (after a
> one-time whitespace-only fmt fixup on the worker's file, D18). So `osc~`/`dac~` move
> from `n/a (hand-built)` to **`parsed (test-osc.pd subset)`** for the PATCH parser: the
> graph for THIS patch is now built from the parse, not hand-constructed. This is NOT
> full G3 object parsing — the parser handles only `#N canvas`/`#X obj`/`#X connect` for
> the osc~/dac~ classes this one patch names, and its node-index rule is still
> `#X obj`-only (cycle 9 hardens it). No new object; no audio-status change (still
> native inf / wasm inf). The cycle-7 note below is retained.
>
> _(cycle 7 note, retained):_ Cycle 7 changed NO emitted DSP code (methodology + docs
> only). The expr/`if` rows carry the **Phase-5 (D26)** note (own phase, native parser,
> not hvcc integration).
>
> _(cycle 6b note, retained):_ Cycle 6b added NO new object and NO fast-math; it
> changed only the native emit path's BACKEND `OptimizationLevel` (`Default`→
> `Aggressive`), which alters instruction selection but left osc~ audio parity
> bit-identical. The osc~ kernel is still the cycle-4/5 byte-identical 0-fast-math
> form (C2 guard 4/4, judge-reproduced), and osc~ audio verification stays
> **native inf dB / wasm inf dB** — I re-ran `ci/run.sh full` on the accepted
> master tree (`0ffa1ed`) this wake and it passed (native inf + wasm inf). Reflects what is VERIFIED as of the cycle-2 ACCEPT
> (native Slice 0) + cycle 3 ACCEPT (wasm32 Slice 0) + cycle 4 ACCEPT (ARM thumbv7em
> EMIT+LINK; ARM *run* descoped per Plan D16 — native+wasm is the Phase-1 bar). The
> thumb cells below are therefore `emit-only` (object emitted via pdlang's own
> inkwell TargetMachine + links with arm-none-eabi ld), NOT an audio-verified
> target: there is no ARM SNR number and D16 drops the ARM run gate. pdlang has NO
> Pd parser yet (D4: Slice 0 hand-builds the graph), so every "parser" cell is
> `none` by construction until Phase 2 begins the parser — that is expected, not a
> regression.

## Legend

**Parser status** — does pdlang's own (Rust) front end turn this Pd object into
the internal graph? (G3)
- `none` — not handled; no parser exists yet, or the object is unrecognized.
- `stub` — recognized/accepted by the parser but not fully lowered (placeholder).
- `partial` — common forms handled; creation args / edge cases missing.
- `full` — all hvcc-supported forms of this object parse to the correct graph.
- `n/a (hand-built)` — currently constructed directly in IR by the Slice-0 code
  path, NOT via a parser (D4). Counts for G1/G2 on that slice, NOT for G3.
- `parsed (test-osc.pd subset)` — *(cycle 8)* the object/connection is produced by
  pdlang's native parser, but ONLY for the record subset of `test-osc.pd`
  (`#N canvas`/`#X obj`/`#X connect`, this patch's classes). A first real G3 step on
  ONE proven patch — NOT `partial`/`full` general-object parsing, and not yet robust
  to mixed-node-kind patches (cycle 9 hardens the node-index rule).

**Audio verification status** — has the object's signal output been checked
against hvcc through the SNR-cluster oracle? (G1) Per target, since FP lowering
differs (C1).
- `none` — never rendered / never clustered against hvcc.
- `isolated` — verified only inside a larger slice, not on its own test patch.
- `native` / `wasm` / `thumb` — passed the oracle (≥90 dB, length-asserted) on
  that target. `inf` = bit-identical. Multiple targets listed when proven on each.
- `FAIL <dB>` — rendered and clustered but below the 90 dB threshold (with a gap
  hypothesis in the notes).

A row is **compliant** only when parser = `full` AND audio = passing on every
target that object is expected to run on. `n/a (hand-built)` is explicitly NOT
compliant for G3 — it is a slice proof, not language coverage.

---

## Signal objects (the DSP hot path — G1/G4 priority)

| Pd object | Role | Parser | Audio verification | Notes |
|---|---|---|---|---|
| `osc~` | cosine oscillator | parsed (test-osc.pd subset) | native inf, wasm inf; thumb emit-only | Slice 0. **Cycle 11: now lowered via the general graph-walk** (`build_module_from_graph`), which reproduces the hand-built osc~/dac~ emission order for `test-osc.pd` exactly → emitted IR BYTE-IDENTICAL to cycle 8/9/10 (judge-reproduced). **Cycle 8: graph for `test-osc.pd` BUILT FROM A PARSE** (freq 440/880 + L/R routing derived from the parse, not literals). Only this patch's `#X obj osc~` subset, NOT general `osc~` parsing. hvcc impl = int-phase phasor + 5th-order poly sine + `fmaf`; pdlang matches op-graph exactly → bit-identical. thumb object emitted via pdlang's own inkwell TargetMachine (true `vfma.f32`, 0 fast-math) + links; ARM *run* descoped (D16), so no thumb SNR. |
| `phasor~` | sawtooth phase ramp | parsed (standalone `phasor~ <f>` SOURCE via general graph-walk; 0/1 creation args) | native inf, wasm inf | **Cycle 17: standalone k-rate `phasor~ <f>` (hvcc `__phasor_k~f`)** lowered as a SOURCE with one interned uint32 phase slot per node and its own `phasor_sample` emitter (load → `lshr 9` → `or 0x3F800000` → bitcast → `fsub 1.0`; then `add inc`, store — output BEFORE advance, no polynomial/fma). Judge re-read hvcc: `HLangPhasor.reduce` → `__phasor_k~f` when inlet 0 has no signal; `sPhasor_k_init` zeroes phase, HV_SIMD_NONE `inc = (int32)(f*(2^32/sr))`; default freq 0. Judge-reproduced on FRESH patches: `phasor~ 523 → dac~`, `phasor~ 3 → *~ 1.7`, `phasor~ 100 −~ phasor~ 777` (two slots), `phasor~ 0.1 → *~ 1000`, `phasor~ 300 → clip~ 0.2 0.7`, `phasor~ 300 → *~ 2 → -~ 1` beside `osc~ 200` — all inf dB native+wasm; discrimination 524 vs 523 = 3.01 dB. 0 fast-math; test-osc.pd native+wasm IR byte-identical. Any edge into phasor~ (signal-rate `__phasor~f`, phase-reset inlet 1, AND — conservatively — a control message into inlet 0, which hvcc would keep k-rate) is a hard error: NOT supported yet. |
| `*~` | signal multiply | parsed (osc~→*~→dac~ via general graph-walk; scalar AND two-signal) | native inf, wasm inf | **Cycle 11: now lowered via the general graph-walk** (`build_module_from_graph`), not a standalone builder. Both forms work: scalar `*~ <k>` (`%mul = fmul float %s, <k>`) AND two-signal `osc~ * osc~` (`%mul = fmul float %sL, %sR`, two phase accumulators). Judge-reproduced: scalar patch (`osc~ 440 → *~ 0.5 → dac~`) and NEW two-signal patch (`osc~ 440 × osc~ 110 → dac~`) each cluster with hvcc's render of the SAME patch at inf dB native+wasm; perturbed two-signal (osc~ 111) → −3.01 dB sub-threshold (oracle discriminates). Reuses the EXISTING plain `fmul` (no new kernel, 0 fast-math — C2). _(cycle 10:_ first landed as scalar-arg via a second standalone builder, now consolidated.) |
| `+~` | signal add | parsed (osc~→+~→dac~ via general graph-walk; scalar AND two-signal) | native inf, wasm inf | **Cycle 12: added as a single dispatch arm** in the unified `build_module_from_graph` pass — the sibling of `*~`, lowered to a plain `fadd` (scalar `%add = fadd float %s, <k>`; two-signal `%add = fadd float %sL, %sR`, two phase accumulators). Judge-reproduced on patches I wrote myself: scalar (`osc~ 440 → +~ 0.5 → dac~`) and two-signal (`osc~ 440 + osc~ 110 → dac~`) each cluster with hvcc's render of the SAME patch at inf dB native+wasm; perturbed two-signal (osc~ 111) → −0.00 dB sub-threshold (oracle discriminates); hvcc self-consistent on both. Reuses the osc~ kernel + plain `fadd` (NO new DSP kernel, 0 fast-math — C2). Confirmed class-driven: same-topology `+~` emits `fadd`, `*~` emits `fmul`, no `fmul`-of-two-signals in the `+~` IR. Near-free addition (one arm + shared operand resolution) — exactly the generality the cycle-11 single pass was built to deliver. |
| `-~` | signal subtract | parsed (osc~→-~→dac~ via general graph-walk; scalar AND two-signal) | native inf, wasm inf | **Cycle 13: added as a single dispatch arm** in the unified `build_module_from_graph` pass — the non-commutative sibling of `*~`/`+~`, lowered to a plain `fsub` (scalar `%sub = fsub float %s, <k>`; two-signal `%sub = fsub float %sL, %sR`, two phase accumulators). Operand ORDER correct (inlet 0 − inlet 1). Judge-reproduced on patches I wrote myself: scalar (`osc~ 440 → -~ 0.5 → dac~`) and two-signal (`osc~ 440 − osc~ 110 → dac~`) each cluster with hvcc's render of the SAME patch at inf dB native+wasm. Reuses osc~ kernel + plain `fsub` (NO new DSP kernel, 0 fast-math — C2). |
| `/~` | signal divide | parsed (osc~→/~→dac~ via general graph-walk; scalar AND two-signal) | native inf, wasm inf | **Cycle 13: added as a single dispatch arm** lowered to a plain `fdiv` (operand order correct, inlet 0 / inlet 1). **Divide-by-zero MATCHES hvcc (C1):** hvcc's `__hv_div_f` emits `(divisor != 0) ? (a/b) : 0`, so pdlang wraps the `fdiv` in `fcmp oeq + select` (judge-reproduced in IR: `%divzero = fcmp oeq … 0` → branch → `phi [0.0],[%div]`, 0 fast-math) — match-hvcc, not an invented guard. Judge-reproduced: scalar (`osc~ 440 → /~ 2.0 → dac~`) and two-signal (`osc~ 440 / osc~ 110 → dac~`, divisor osc~ 110 crosses zero every cycle so the guard is exercised) each cluster with hvcc at inf dB native+wasm; perturbed divisor (osc~ 111) → −0.03 dB sub-threshold. NO new DSP kernel beyond the plain `fdiv`. This completes the +/−/×/÷ arithmetic family. |
| `max~` | signal maximum | parsed (osc~→max~→dac~ via general graph-walk; scalar AND two-signal) | native inf, wasm inf | **Cycle 15: added as a single dispatch arm** in the unified `build_module_from_graph` pass — a genuinely NEW lowering KIND (comparison-min/max, not arithmetic), lowered to `%max = call float @llvm.maxnum.f32(a, b)` (scalar `max~ <k>` with the arg as `b`; two-signal `osc~ a max~ osc~ b` with two phase accumulators). **C1 match-hvcc:** hvcc maps `max~` → `SignalMath` max → scalar `fmaxf` on the `HV_SIMD_NONE` path the harness compiles (`HvUtils.h` `hv_max_f=fmaxf`); `llvm.maxnum.f32` is the exact LLVM equivalent (returns the non-NaN operand when one is NaN, matching `fmaxf`), NOT a naive `fcmp ogt + select` (which diverges on NaN/signed-zero). Intrinsic declared lazily like `llvm.fma.f32`; available through inkwell 0.4/llvm-sys-110, no fallback. Judge-reproduced: I emitted the two-signal IR myself → `%max = call float @llvm.maxnum.f32(float %s2, float %s218)` (two SSA oscillator operands), 0 fast-math; two-signal + scalar `max~ 0` (half-wave rectifier) cluster with hvcc inf dB native+wasm; discrimination (perturbed osc~ 441) 0.92 dB sub-threshold. Reuses the shared `resolve_binop_right`, NO new DSP kernel, 0 fast-math (C2). |
| `min~` | signal minimum | parsed (osc~→min~→dac~ via general graph-walk; scalar AND two-signal) | native inf, wasm inf | **Cycle 15: added as the sibling dispatch arm** of `max~` — lowered to `%min = call float @llvm.minnum.f32(a, b)` = hvcc's `fminf` (`__hv_min_f`/`hv_min_f=fminf` on the `HV_SIMD_NONE` path), NOT an `fcmp olt + select` (C1 match-hvcc). Judge-reproduced: `%min = call float @llvm.minnum.f32(float %s2, float %s218)` (two SSA oscillator operands), 0 fast-math; two-signal + scalar `min~ 0` cluster with hvcc inf dB native+wasm. Reuses `resolve_binop_right`, NO new DSP kernel, 0 fast-math (C2). Completes the elementary SignalMath binop family and unlocks the `clip~` abstraction (hvcc `clip~.pd` = `min~ $2` → `max~ $1`). |
| `clip~` | signal clamp (abstraction) | parsed (sig~/osc~→clip~→dac~ via general graph-walk; 0/1/2 creation args) | native inf, wasm inf | **Cycle 16: the FIRST composite/abstraction object**, lowered as a hardcoded expansion (NOT a general sub-canvas/`$N` loader, D40) to the cycle-15 arms: `Signal::Max(clip, Min(inner, x, hi), lo)` = `max(min(x,hi),lo)`. **C1 match-hvcc:** hvcc's real `clip~.pd` applies `min~ $2` (upper) FIRST then `max~ $1` (lower); defaults lower=0, upper=1, independently. Judge-reproduced on my own fresh patches: DC `sig~ 2 → clip~ -0.7 1.1`, `osc~ 330 → clip~ -0.3 0.6` (crosses both rails), inverted `clip~ 0.4 -0.2` (order discriminator: hvcc yields lo), no-arg `clip~` — all inf dB native+wasm; perturbed-bound discrimination 23.57 dB. No new kernel/intrinsic, 0 fast-math (C2). Control inlets 1/2 (runtime bound changes) are an honest hard error — NOT supported yet. |
| `wrap~` | fractional part (abstraction) | parsed (phasor~/osc~/sig~/*~→wrap~→dac~ via general graph-walk; creation args ignored like hvcc) | native inf, wasm inf | **Cycle 18: the SECOND composite object**, a hardcoded expansion (no general loader) of hvcc's real `wrap~.pd`: `Sub(wrap, x, Floor(inner, x))` = `x − floor(x)`, the internal (non-user-facing) `Signal::Floor` lowered to `call float @llvm.floor.f32` = hvcc `floorf` (HV_SIMD_NONE), NOT an fptosi round-trip. Input memoised → lowered once per sample. Judge-reproduced: hvcc's VERBATIM `tests/pd/signal/test-wrap.pd` + FRESH patches `phasor~ 137 *~ 7.3`, `osc~ 300 *~ -2.7` (negative), `sig~ -3` (→0), `sig~ -0.0001` (→0.9999), fan-out `phasor~ 200 *~ 3` to wrap~ AND dac~ R (render step 0.0125 on both channels = one phase advance), chained `wrap~ → -~ 0.3 → wrap~`, `wrap~ → clip~ 0.2 0.8`, and `wrap~ 9 foo` (hvcc ignores args) — all inf dB native+wasm; discrimination 8.14 dB. 0 fast-math; test-osc.pd IR byte-identical (no `floor` declared). An edge into wrap~ inlet ≥ 1 is an honest hard error. |
| `abs~` | absolute value (abstraction `pd @hv_obj __abs~f`) | parsed (any signal source → abs~ via general graph-walk; creation args ignored like hvcc; edge into inlet ≠ 0 = hard error) | native inf, wasm inf (render + ctx) | **Cycle 27:** `Signal::Unary` → `llvm.fabs.f32` (= hvcc `fabsf`, HvUtils.h:251-253). Judge: k1/k6 inf dB native+wasm+ctx; ARM `vabs.f32`; inlet-1 hard error reproduced. Fan-in into its inlet works. |
| `exp~` | exponential (abstraction `pd @hv_obj __exp~f`) | parsed (as abs~) | native inf; wasm **inf, 0 differing** (render + ctx) vs the emcc oracle AND native hvcc (judge cycle 30: j1, j8; R21 CLOSED). _(cycle 29:)_ wasm inf on the cycle-29 toolchain vs the container native-hvcc AND vs hvcc-on-emcc (judge j1, 0/96000 differing); 178.81 dB vs the host glibc-2.26 hvcc. _(LLVM-11/wasi-sdk-12 era: 170–180 dB, R21.)_ | **Cycle 27:** `llvm.exp.f32` → target libm `expf` (per-sample; R15 widened). wasm mismatch = wasi-sdk-12 `expf` 1 ulp on 34–68 / 96000 samples (w1), glibc == CR on those inputs. ARM `bl expf` (R_ARM_THM_CALL). |
| `q8_sqrt~` | square root (abstraction `pd @hv_obj __sqrt~f`) | parsed (as abs~) | native inf, wasm inf (render + ctx); negative input → NaN bit-identical (w1) | **Cycle 27:** `llvm.sqrt.f32` (= `sqrtf`). Judge: k3/k6 inf dB; ARM `vsqrt.f32`. NOT `sqrt~` (masked composite — cycle 28). |
| `sqrt~` | square root, ≤ 0 → 0 (abstraction: `__sqrt~f` and-masked by `__gt~f(x, sig~ 0)`) | parsed (as abs~; edge into inlet ≠ 0 = hard error, as hvcc's "out-of-range let") | native inf, wasm inf (render + ctx) | **Cycle 28:** `fcmp ogt x,0` + `llvm.sqrt.f32` + select → +0.0 (hvcc HV_SIMD_NONE: HvMath.h:619 gt → 1.0f/0.0f, :706-709 and = select). NaN / ±0 / negatives → +0.0, +inf → +inf (w1 unit test). hvcc emits the `@hv_obj` kernels, not the `__gt~f` fallback body. Judge j1/j4: inf dB × 4 candidates, unmasked mutant −inf dB; ARM `vsqrt.f32`. |
| `cos~` | cosine of 2π·x (abstraction, 55-line hvcc body) | parsed (as abs~; input beyond [0,1) wrapped like hvcc) | native inf, wasm inf (render + ctx) | **Cycle 27: the SIXTH composite** — hardcoded `cos_expansion` of `libs/pd/cos~.pd` in hvcc op order (constants bit-exact: 0.5, 0.25, 6.28319, 0.166667, 0.00833333, 0.000198413, 2.75573e-06); 2 inner `llvm.fma.f32` where hvcc emits `__hv_fma_f`; outer FmaPlan still fuses a following `*~ → +~`. Judge k4/k5/k6: fma == hvcc (7/6/7), inf dB native+wasm+ctx. |
| `dac~` | audio output sink | parsed (2 channels; fan-in summed in hvcc order; unconnected inlet = +0.0) | native, wasm (bit-exact incl. signed zero); thumb emit-only | **Cycle 34 (judge):** hvcc's accumulation `O = 0.0f; O = s + O` (`fadd s, +0.0`, no fast-math) render + ctx, three targets → −0.0 stored as +0.0 like hvcc; judge k1/k2/k3/k5 × 4 geometries 16/16 0 differing (base 1473–27861 differing on k3/k5). Output buffer write proven on Slice 0 (channel-major geometry). **Cycle 8: dac~ node + its two inlet connections now parsed** from `test-osc.pd` and used to route L/R (inlet 0→osc~440, inlet 1→osc~880); only this patch's `#X obj dac~`/`#X connect` subset. thumb emitted+linked (part of the slice object); ARM run descoped (D16). |
| `adc~` | audio input source | none | none | Needs input-buffer plumbing in the render shim. |
| `line~` | signal ramp generator | none (MODELLED cycle 33: `harness/control_model.py`, `docs/DESIGN-control.md`) | none | SignalLine — control→signal. Judge cycle 33: model == hvcc 0 differing (native + emcc) on verbatim test-line / test-phasor-signal + 2 fresh probes × 3 geometries; per-sample dispatch, accumulated `x += m`. Lowering after R27 (D67). |
| `noise~` | white noise (abstraction) | parsed (noise~→…→dac~ via general graph-walk; creation args IGNORED like hvcc; any edge into its inlet = hard error) | native inf, wasm inf (SEED-PINNED oracle) | **Cycle 21: the FIRST source with integer state and the first oracle that needs a seed pin.** hvcc's `random` (inside `noise~.pd`) draws `int(random.uniform(-2147483647, 2147483648))` from Python's RNG per build, so UNPINNED hvcc-vs-hvcc on test-noise.pd = -3.02 dB (judge-measured). `harness.py --hvcc-seed S` (opt-in; default path unchanged) pins it; `--print-hvcc-seeds` reads the baked seeds from hvcc's generated `cRandom_init` calls; pdlang takes them via `render-emit-mul[-wasm] --noise-seed s1[,s2..]` (file order). A noise~ patch with no seed is a HARD ERROR (no fixed default). Lowering: init folded in Rust (`state = seed?seed:1; state = (u64)state·279470273 % 4294967291; x0 = (int)floorf((f32)(state>>9)·1.1920929e-7f·8388610.0f)`), one i32 slot per noise~, per sample wrapping `mul i32 ·16807` → store → `sitofp` → `fmul 4.65661e-10f`. Judge-reproduced: hvcc VERBATIM test-noise.pd (pins 999 and 424242), test-lop.pd (pin 31), test-hip.pd (pin 12345), THREE noise~ in one patch (file-order seeds), noise~→hip~ 200→lop~ 3000→*~ 2→clip~, noise~ *~ phasor~ → wrap~ / -~, noise~ fanned to max~/min~→lop~/hip~, noise~ /~ sig~ 4 -~ 0.1 — all inf dB native+wasm, non-silent; discrimination: seed off by one = -3.00 dB, rotated 3-seed order = -3.02 dB. Unknown: noise~ in sub-canvases (out of scope), hvcc SIMD per-lane streams (oracle is HV_SIMD_NONE), seed 2147483648 edge (never observed). |
| `sig~` | constant → signal | parsed (osc~/binop-adjacent via general graph-walk; constant SOURCE) | native inf, wasm inf | **Cycle 14: added as a NON-binop constant SOURCE node** in the unified `build_module_from_graph` pass — the FIRST non-oscillator, non-binop signal object. `Signal::Sig(node, k)`: emits its creation-arg constant as a plain `ConstantFP` (`store float <k>`) every sample/channel, NO signal inlet, NO phase accumulator, NO kernel call, NO arithmetic, 0 fast-math (C2). No-arg default = 0.0, matching hvcc's `SignalVar`/`__var_k~f` (k=0 → `__hv_zero_f` all zeros) — judge-reproduced by reading the hvcc source AND the no-arg cluster. Judge-reproduced on patches I emitted myself: `sig~ 0.25 → dac~` (pure constant store, no `%phase`/no `call llvm.fma`) and `osc~ 440 * sig~ 0.5 → dac~` (ONE phase slot — sig~ is stateless; `%mul = fmul float %s2, 0.5` where 0.5 is the sig~ source resolved on the `*~`'s inlet 1, the `*~` carrying no arg) each cluster with hvcc's render of the SAME patch at inf dB native+wasm; perturbed `sig~ 0.6` vs hvcc `sig~ 0.5` → 13.98 dB sub-threshold (oracle discriminates). Proves the graph-walk generalises to a leaf constant source that composes as a binop operand. |
| `lop~` | 1-pole low-pass (abstraction) | parsed (osc~/phasor~/sig~/+~→lop~→… via general graph-walk; 0/1 numeric creation arg) | native inf, wasm inf | **Cycle 19: the THIRD composite object and the FIRST stateful (per-sample feedback) kernel.** Hardcoded expansion (no general loader) of hvcc's real `lop~.pd` over an INTERNAL (non-user-facing) `Signal::RPole`: `y = x·k − b·ym; ym = y`, `b = k−1`, one f32 state slot per lop~ (zero-init), one load + one store per sample, plain fmul/fmul/fsub (no fma, 0 fast-math). `k = fmaxf(fminf(fc·((sr≠0)?6.28319f/sr:0),1),0)` computed ONCE at init from the RUNTIME sample rate in hvcc's f32 order (loadbang chain folded into the init constant). Default fc=22050 (k=1 → passthrough). Judge-reproduced on FRESH patches: `phasor~ 137→lop~ 333`, non-integer `lop~ 777.7`, `lop~ 0` and `lop~ -50` (k clips to 0 → silence on BOTH sides; degenerate/vacuous SNR, recorded as such), `lop~ 100000` (k=1), 3-stage cascade `lop~ 3000→700→150`, `lop~ 800→*~ 4→clip~ -0.5 0.5`, `phasor~ 90 *~ 3→lop~ 60→wrap~`, `osc~ 100 +~ sig~ 0.5→lop~ 50`, parallel `osc~ 600→lop~ 200 (L) / lop~ 2000 (R)`, lop~ output fanned into `*~ 0.5` and `+~` — all inf dB native+wasm; discrimination 441 vs 440 Hz = 55.76 dB. Edge into inlet 1 (runtime cutoff) and non-numeric arg are honest hard errors (judge-reproduced). Unknown: sr ≠ 48000, rare decimal→f64→f32 double rounding of fc. hvcc's VERBATIM `test-lop.pd` clusters inf dB native+wasm under the seed pin since cycle 21 (judge pin 31). |
| `hip~` | 1-pole high-pass (abstraction) | parsed (osc~/phasor~/sig~/+~/lop~→hip~→… via general graph-walk; 0/1 numeric creation arg) | native inf, wasm inf | **Cycle 20: the FOURTH composite object.** Hardcoded expansion (no general loader) of hvcc's real `hip~.pd`: the cycle-19 internal `Signal::RPole` reused with raw x input and b = c·−1 (`y = x + c·ym`), then an INTERNAL fused `Signal::RZero` (= hvcc `rzero~` with a = 1 over `__del1~f`: `d = load x1; store x → x1; z = x − d`, one zero-init f32 slot, one load + one store per sample), then `*~ g`, g = (c+1)·0.5. Init in hvcc's f32 order from the RUNTIME sr: `fce = max(fc,1); w = sr≠0 ? (fce·6.28319f)/sr : 0; c = max(min(1−w,1),0)`. hvcc keeps rzero~'s `*~ 1` as a real multiply; pdlang omits it (exact identity except sNaN) — still bit-identical. Default fc 0 → max 1 → 1 Hz (NOT a passthrough). Judge-reproduced on FOURTEEN fresh patches: `phasor~ 137→hip~ 333`, `hip~ 777.7`, `hip~ 0` and `hip~ -50` (both → 1 Hz, non-silent, max|x| 0.9998), `hip~ 100000` and `osc~ 5000→hip~ 9000` (c clips to 0 → g = 0.5, out = 0.5·(x−x₋₁), max|x| 0.4999), 3-stage cascade `hip~ 100→700→1500`, `hip~ 400→lop~ 1500`, `hip~ 800→*~ 4→clip~`, `phasor~ 90→hip~ 60→wrap~`, `osc~ 100 +~ sig~ 0.5→hip~ 50`, parallel `lop~ 200 (L) / hip~ 2000 (R)` on one osc~, hip~ fanned into `*~ 0.5` and `+~`, `hip~ 440` — all inf dB native+wasm; discrimination 441 vs 440 Hz = 55.52 dB. Edge into inlet 1 and non-numeric arg are honest hard errors (judge-reproduced). Unknown: sr ≠ 48000, fc double rounding, NaN fc. hvcc's VERBATIM `test-hip.pd` clusters inf dB native+wasm under the seed pin since cycle 21 (judge pin 12345). |
| `bp~` | 2-pole band-pass (abstraction) | parsed (noise~/osc~/phasor~/sig~/+~→bp~→… via general graph-walk; 0/1/2 numeric creation args, defaults fc 22050 / q 1) | native inf, wasm inf | **Cycle 22: the FIFTH composite object and the first 2-pole kernel.** Hardcoded expansion (no general loader) of hvcc's real `bp~.pd` over an INTERNAL (non-user-facing) `Signal::Biquad` = hvcc `__biquad_k~f` (HV_SIMD_NONE `y = b0·x + b1·xm1 + b2·xm2 − a1·ym1 − a2·ym2`, 4 zero-init f32 cells, plain fmul/fadd/fsub, no fma, 0 fast-math). Judge re-read the wiring: x→inlet 0, b0 = (2·onemr)·(onemr + r·ω) → inlet 1, a1 = (r·2cos ω)·−1 → inlet 4, a2 = ((r>0)?pow(r,2):0)·−1·−1 → inlet 5, b1/b2 unconnected (0); ω = fc·6.28319/sr, onemr = min(ω/max(q,0.001),1), r = 1 − onemr. Coefficients are computed in IR at init via `llvm.cos.f32` (→ glibc `cosf` natively, = hvcc); `pow(r,2)` emitted as `r·r` (judge-measured bit-equal to glibc 2.26 `powf(r,2)` on every float in [1, 65536), worker on (0,1]). Judge-reproduced: hvcc VERBATIM `test-bp.pd` under pins 77 and 314159 (inf/inf, max|x| 0.205/0.196), noise~→bp~ 1000 4→bp~ 3000 2→*~ 8, noise~→bp~ 0.5 1→*~ 100, osc~ 300→bp~ 440 −5 (q→0.001, clip), phasor~ 220→bp~ 660 (one arg)→clip~ / raw, osc~ 1000→bp~ 12000 1 (clip) L / bp~ 2000 0.3 R, sig~ 0.5 +~ osc~ 50→bp~ 50 20 — all inf dB native+wasm, non-silent; discrimination q 11 vs 10 = 20.62 dB, q 10.01 vs 10 = 60.18 dB, wrong noise seed −3.00 dB. Unstable `bp~ −1000 2` (r>1): bit-identical to hvcc for 1920 samples, then both overflow (SNR metric undefined — not a parity claim). Edges into inlets 1/2 and a non-numeric arg are honest hard errors. Unknown: wasm links wasi-libc `cosf`, which the worker measured 1 ULP off glibc on 20,112 of ~1.08e9 inputs in [0, 3.25) (not reproduced by the judge; never hit in any render) — R15; sr ≠ 48000; hvcc SIMD builds (double-domain coefficients). |
| `rpole~` | raw real 1-pole (abstraction: `__rpole~f(x, a·−1)`) | parsed (two signal inlets: 0 = x, 1 = per-sample coefficient; creation arg IGNORED like hvcc; unconnected coefficient = hvcc's ZERO buffer; inlet ≥ 2 = hard error) | native inf, wasm inf (render + ctx) | **Cycle 28:** `b = a·−1; y = x − b·ym; ym = y` (HvSignalRPole.h:121-122), own zero-init f32 cell, render + ctx shared lowering; no fma inside (as hvcc). Judge j2 (fma coef, noise x + `sig~ -0.6`), j4 (cascade), j5 (arg, unconnected): inf dB × 4; sign-flip mutant −0.04 dB. NaN coefficient untested. |
| `rzero~` `rzero_rev~` | raw real 1-zero (abstractions over `__del1~f`) | parsed (as rpole~; unconnected coefficient → rzero~ = x, rzero_rev~ = del1(x), from the generated C) | native inf, wasm inf (render + ctx) | **Cycle 28:** rzero~ `x − del1(x)·a`, rzero_rev~ `del1(x) − x·a` (HvSignalDel1.h:48-49), own f32 delay cell; the inner `*~` feeds `-~` inlet 1, so no fms (as hvcc). Judge j3 (fan-in x, bipolar `osc~ 2` coef; noise x), j4, j5: inf dB × 4; swap mutant 1.13 dB. |
| `cpole~` | raw complex 1-pole (abstraction: `__cpole~f(xr, xi, −cr, −ci)`) | parsed (4 signal inlets by hvcc x-order: 0 = re in, 1 = im in, 2 = coef re, 3 = coef im; 2 outlets re/im; in0 required, unconnected in1..in3 = hvcc ZERO buffer; creation args ignored like hvcc) | native inf, wasm inf vs emcc (render + ctx) | **Cycle 31:** `yr = xr − (b2·ymr − b3·ymi); yi = xi − (b2·ymi + b3·ymr)` (HvSignalCPole.h:290-295, NONE), two zero-init f32 cells, both outlets share ONE state update; fma exactly where hvcc's `fma_replacement` fuses. Judge j11 (sig~/osc~ coefs), j12 (→czero~), j14 (biquad→cpole→czero_rev→czero) + worker q_cp1–3: inf / 0 differing, all targets; coef-swap mutant 1.58 dB; unconnected in0 = hard error (reproduced). Unknown: hvcc SIMD builds. |
| `biquad~` | 2-pole/2-zero filter (abstraction over internal `biquad`) | parsed (signal inlet 0; 0..5 numeric creation args `fb1 fb2 ff1 ff2 ff3`, defaults 0 0 1 0 0; >5 / non-numeric args and ANY edge into a coefficient inlet = hard error) | native inf, wasm inf vs emcc (render + ctx) | **Cycle 31:** reuses cycle-22 `Signal::Biquad` with compile-time coefficients b0=$3, b1=$4, b2=$5, a1=f32($1·−1), a2=f32($2·−1) (`biquad~.pd` `@hv_arg` + loadbang `* -1`), sr-independent; no fma (as hvcc). Judge j9 (phasor→biquad lowpass), j10 (noise, 3-arg partial + 5-arg), j14 + worker q_bq1–3: inf / 0 differing; b1-sign mutant −0.00 dB (variant rms 0.001 vs 0.284); 6-arg and message-into-inlet hard errors reproduced. Runtime coefficient messages (Pd's list into the left inlet) are NOT supported (need control machinery, R25). |
| `czero~` `czero_rev~` | raw complex 1-zero (abstractions over two `__del1~f`) | parsed (4 signal inlets a,b,c,d = re in, im in, coef re, coef im; 2 outlets; ALL four inlets required — an unconnected one is a hard error, the rewritten hvcc graph is unverified) | native inf, wasm inf vs emcc (render + ctx) | **Cycle 31:** del1 on a and b (HvSignalDel1.h:47-50); czero~ `re = a + ((d·eb) − (ea·c))`, `im = b − fma(eb, c, ea·d)`; czero_rev~ `re = ea − ((a·c) − (b·d))`, `im = eb − fma(a, d, b·c)` — operation order and the single fma taken from the generated C. Judge j12 (cpole→czero, sig~ coefs), j13 (noise/osc/phasor → czero_rev → lop~), j14 + worker q_cz1–3, q_zr1–3: inf / 0 differing, all targets; czero coef-sign mutant −21.78 dB, czero_rev c/d swap −3.50 dB; unconnected inlet hard error reproduced. |
| `samphold~` | sample & hold | none | none | SignalSamphold. |
| `snapshot~` | signal → control sample | none | none | SignalSample. |
| `delread~` `delwrite~` | delay line read/write (fixed delay) | parsed (top-level patch; `delwrite~ <name> <ms>` one signal inlet; `delread~ <name> <ms>` signal outlet, NO edge into it; one writer per name, any number of readers; read ms ≤ write ms; 0 < ms finite; hard errors: edge into `delread~`, missing/duplicate writer, read > write, bad/0 ms, `$`/numeric names, writer without reader, a delay output feeding another delay line (cascade), any delay patch with `s~`/`r~`) | native inf, wasm inf vs emcc (render + ctx) | **Cycle 32:** static ring buffer, hvcc's f32 init chain (`f32(sr)/1000·ms`, `ceilf` → size; `maxnum(D,1)`, trunc → head; quirk `trunc(D)==size` → delay 0 reproduced), read-before-write only when the reader is in its own writer's input chain (feedback). Render ABI: internal zero-initialised global (non-re-entrant); ctx ABI: a slot of `cap+1` words at `--max-sample-rate` (96000 native/wasm, 48000 thumbv7em), size/head clamped so `sr > max` stays in bounds (judge ASan). Judge: verbatim `test-delwrite.pd` + j15–j19 at 4 geometries 24/24 inf / 0 differing (wasm vs emcc), + w1's 8 patches in the sweep; ±1 sample mutants 18.66 / 15.25 dB. Runtime delay messages, cascades, `s~`/`r~` mix and `delread~ 0` are hard errors (not yet verified). |
| `vd~` `delread4~` | variable delay read | parsed (top-level patch; one signal into inlet 0, reads a `delwrite~ <name>` ring or a bare `table del-<name> <size>` = zero table; hard errors: unconnected inlet, no writer/table, `$N`/numeric names, message edges, vd~ in another table's writer chain, delay time computed from a delay read) | native inf, wasm inf (vs emcc), ARM link | **Cycle 33 (judge):** 5 fresh probes × 4 geometries + w1's 10 at 96000/64 → 40/40 inf, wasm 0 differing except j22's 600 signed-zero samples (R27, a dac~ issue, not vd~ — **0 since cycle 34**; all 15 vd~ probes are gated corpus rows since cycle 34); verbatim `test-vd.pd` = silence == hvcc. BACKLOG B14 DONE. |
| `s~` `r~` (`send~` `receive~`) | signal bus by name | parsed (top-level patch; exactly one symbol name; 1 or 2 connected `s~` per name, any number of `r~`; `r~` output feeds any supported object) | native inf, wasm inf | **Cycle 23: the first NAMED (edge-less) signal route.** hvcc (`HeavyGraph.remap_send_receive`) turns one `s~` into a `__varwrite~f` of a `__var~f` and every `r~` into a `__varread~f` (2 sends → one var each + an `__add~f` per receive); there is no graph edge between write and read, so hvcc's `order_signal_objects` decides per `r~` whether it sees the CURRENT sample (pure alias, 0 IR) or the PREVIOUS one (zero-init f32 var, loaded at sample start, stored at sample end, R13-centralised). The answer is FILE-ORDER dependent (name registration order): alias for the verbatim/reversed/fan-out/crossing/spelling shapes, one-sample delay for feedback loops and for a later-registered name's `r~` feeding an earlier-registered name's `s~`. Judge read hvcc's GENERATED `process()` for a 3-name chain registered in reverse order (`q_chain3`: two cascaded delayed reads + two alias reads, exactly as pdlang's `SendRecvPlan` predicts). Judge-reproduced on FRESH patches: hvcc VERBATIM `test-send_receive.pd`; 3-name chain reversed (`q_chain3`) and forward (`r_chain3_fwd`) registration — both inf/inf, and the two renders differ from each other by 25.11 dB (the oracle discriminates the delay semantics); 2 sends (sig~ + phasor~) in reverse file order with mixed `s~`/`send~` + `r~`/`receive~` → bp~ / raw; `send~ w` read by both `r~ w` and `receive~ w`; feedback with the `r~` created first; noise~ + `r~ fb *~ 0.3` → hip~ → `s~ fb` (pins 7, 424242) — all native+wasm, non-silent. The noise/hip feedback patch clusters at **136.93 / 136.48 dB, not inf**: NOT an s~/r~ defect — hvcc's `HeavyGraph.fma_replacement` fuses `[*~ → +~]` into `__hv_fma_f` = `fmaf` and pdlang emits fmul+fadd; judge-reproduced on a plain `phasor~ *~ 0.3 +~ noise~` patch with no s~/r~ at **151.20 dB** → R16. Hard errors judge-reproduced: 3 sends to one name, an edge into `r~`, `r~` with no `s~` (hvcc silently drops it; pdlang refuses — not reproduced). Adjacent change ACCEPTED: an UNCONNECTED `dac~` inlet renders 0.0 like hvcc (judge `osc~ → clip~ → dac~` L-only: inf/inf). Unknown: s~/r~ inside sub-canvases/abstractions (no loader), 3+ sends, hvcc SIMD builds. |
| `throw~` `catch~` | signal bus (summing) | none | none | Signal routing, not arithmetic. |
| `tabread~` `tabread4~` `tabwrite~` `tabplay~` `tabosc4~` | table signal I/O | none | none | SignalTabread/Tabwrite/Tabhead + HeavyTable. |
| `expr~` `fexpr~` | signal expression | none | none | **OWN PHASE 5** (operator D26), NOT in Phase-3 breadth. A mini-language compiler; Phase 5 builds pdlang's OWN parser + inkwell IR emitter (NOT hvcc's expr→C/bitcode — the earlier "prebuilt bitcode" note is superseded by D26), first step a Rust/LLVM expr-engine research spike. `fexpr~` has a per-sample feedback recurrence (serial). |
| `env~` | envelope follower | none | none | SignalEnvelope. |
| `lorenz~` | Lorenz attractor | none | none | SignalLorenz (OWL fork extension; check presence in mainline). |

## Control / message objects (cold path — correctness, not speed)

| Pd object | Role | Parser | Audio verification | Notes |
|---|---|---|---|---|
| `+` `-` `*` `/` `pow` `min` `max` etc. | control binop | none | n/a (control) | ControlBinop. "Audio verification" n/a — verify via hvcc control test vectors, not SNR. |
| `>` `<` `==` `!=` `>=` `<=` | control comparison | none | n/a (control) | ControlBinop. |
| `sqrt` `abs` `exp` `log` `sin` `cos` `tan` etc. | control unop | none | n/a (control) | ControlUnop. |
| `float`/`f` `int`/`i` | number box / storage | none | n/a (control) | ControlVar. |
| `bang`/`b` | bang | none | n/a (control) | — |
| `message` (msg box) | message send | none | n/a (control) | ControlMessage. |
| `send`/`s` `receive`/`r` | control bus | none | n/a (control) | ControlSend/Receive. |
| `pack` `unpack` | list pack/unpack | none | n/a (control) | ControlPack. |
| `list` (append/prepend/split/…) | list ops | none | n/a (control) | ControlList. |
| `route` `select`/`sel` `moses` | routing/branch | none | n/a (control) | ControlSlice / ControlSwitchcase. |
| `spigot` `change` `swap` | gating/utility | none | n/a (control) | — |
| `delay`/`del` `metro` `timer` | timing | none | n/a (control) | ControlDelay — scheduler-coupled. |
| `random` | control random | none | n/a (control) | ControlRandom — determinism: pin seed for tests. |
| `print` | debug print | none | n/a (control) | ControlPrint. |
| `loadbang` | init bang | none | n/a (control) | ControlSystem. |
| `tabread` `tabwrite` `tabhead` (control) | table control I/O | none | n/a (control) | ControlTabread/Tabwrite/Tabhead. |
| `midiin` `notein` `ctlin` `makenote` … | MIDI | none | n/a (control) | hvcc `libs/` abstractions — large, deferred. |
| `if` / `expr` (control) | control expression | none | n/a (control) | ControlExpr / ControlIf — shares the `expr` grammar; part of the Phase-5 expr work (D26), not Phase-3 breadth. |

## Rollup

| Metric | Count | Of surface |
|---|---|---|
| Signal objects parsed (`full`) | 0 | ~22 |
| Signal objects parsed for a proven hvcc patch subset (cycle 8/10/12/13/14/15/16/17/18/19/20/21/22/23/27/28/31/32/33) | 34 (`osc~`, `dac~`, `*~`, `+~`, `-~`, `/~`, `sig~`, `max~`, `min~`, `clip~`, `phasor~`, `wrap~`, `lop~`, `hip~`, `noise~`, `bp~`, `s~`, `r~`, `abs~`, `exp~`, `q8_sqrt~`, `cos~`, `sqrt~`, `rpole~`, `rzero~`, `rzero_rev~`, `biquad~`, `cpole~`, `czero~`, `czero_rev~`, `delwrite~`, `delread~`, `vd~`, `delread4~`) | — |
| Signal objects hand-built & audio-verified ≥1 target | 34 (`osc~`, `dac~`, `*~`, `+~`, `-~`, `/~`, `sig~`, `max~`, `min~`, `clip~`, `phasor~`, `wrap~`, `lop~`, `hip~`, `noise~`, `bp~`, `s~`, `r~`, `abs~`, `exp~`, `q8_sqrt~`, `cos~`, `sqrt~`, `rpole~`, `rzero~`, `rzero_rev~`, `biquad~`, `cpole~`, `czero~`, `czero_rev~`, `delwrite~`, `delread~`, `vd~`, `delread4~`) | — |
| Signal objects audio-verified on ALL target(s) online (native vs native hvcc, wasm vs the D54 emcc oracle — RE-PROVEN cycle 30 by the judge on 55 patches: 110/110 native, 110/110 wasm inf dB, wasm 0 differing samples; the 4 cycle-31 objects judge-proven on 18 patches, 36/36 native + 36/36 wasm inf, 0 differing; the 2 cycle-32 delay objects judge-proven on 6 patches × 4 geometries, 24/24 rows inf / 0 differing; the 2 cycle-33 vd~ objects judge-proven on 15 patches, 40/40 rows inf) | 34 (`osc~`, `dac~`, `*~`, `+~`, `-~`, `/~`, `sig~`, `max~`, `min~`, `clip~`, `phasor~`, `wrap~`, `lop~`, `hip~`, `noise~`, `bp~`, `s~`, `r~`, `abs~`, `exp~`, `q8_sqrt~`, `cos~`, `sqrt~`, `rpole~`, `rzero~`, `rzero_rev~`, `biquad~`, `cpole~`, `czero~`, `czero_rev~`, `delwrite~`, `delread~`, `vd~`, `delread4~`) | — |
| hvcc VERBATIM `tests/pd/signal/*.pd` clustering native+wasm | 9 (test-osc, test-wrap, test-noise, test-lop, test-hip, test-bp, test-send_receive, test-delwrite, test-vd (silence); noise ones seed-pinned) | 16 files (test-clip/test-biquad have no dac~) |
| Persistent-state ABI (`render-emit-ctx`, cycle 24) cmp-identical to `pdlang_render` + inf dB vs hvcc, native+wasm | 47 anchors (40 TEST_*_PD + 7 verbatim; judge-reproduced) | all accepted graphs |
| Signal-inlet FAN-IN (≥2 edges into one signal inlet; Pd/hvcc implicit sum) | **PASS** — summed in hvcc order, render + ctx; judge cycle 25: 4 fresh patches (2-/3-/4-edge, mixed magnitude, binop + `r~` sources, `s~` fan-in, seeded noise~, every summed object) inf dB native+wasm+ctx; unverified shapes = hard error (R18 CLOSED; was FAIL-silent cycle 24) | every signal inlet of the 18 objects |
| ARM thumbv7em object ABI (render + ctx) | AAPCS-VFP hard-float, VFPv4-D16 SP, 0 `.f64` / 0 d16+, `-mfloat-abi=hard -mfpu=fpv4-sp-d16` link OK — judge cycle 25, 7 patches × 2 (emit+link only, D16; R17 CLOSED) | all accepted graphs |
| hvcc graph rewrite `fma_replacement` (`*~` → `+~`/fan-in add as one fused `fmaf`) | **PASS** — `llvm.fma.f32` on exactly hvcc's shapes, render + ctx; judge cycle 26: fma count == hvcc on 5/5 fresh patches, inf dB native+wasm+ctx; wasm bit-identity caveat R20 (wasi `fmaf`) | — |
| wasm32 fused multiply-add (`llvm.fma.f32` on wasm) | **PASS (bit-exact), via libc** — cycle 30 (B5): `@pdlang.fmaf.cr` DELETED; wasm32 emits `llvm.fma.f32` → wasi-sdk-34 `fmaf`, which is correctly rounded (judge own 4,000,000 triples 0 mismatches vs glibc, naive-double control 374,401; worker 6,500,002 triples 0). Judge sweep: wasm `llvm.fma` == hvcc fma on 55/55, 0 helper calls, wasm 0 differing vs emcc/native hvcc. R20/R22 CLOSED. _(cycle 29:)_ helper still in use on LLVM 23 (judge: `@pdlang.fmaf.cr` calls == fma count 94/94, 0 `llvm.fma` in wasm IR); removal iff wasi-sdk-34 `fmaf` is CR = cycle 30 (B5). — pdlang-emitted private `@pdlang.fmaf.cr` (exact f64 product + TwoSum + round-to-odd + one fptrunc), wasm32 only; judge cycle 27: 10,010,648 triples 0 value mismatches vs glibc `fmaf` (stock wasi-sdk-12 `fmaf` 18,706, 1 ulp); native/ARM bytes unchanged. R20 CLOSED. Perf cost R22 | — |
| Build toolchain (B6 COMPLETE, cycles 29–30) | cycle 30: + emcc 6.0.13 (emsdk commit + release tarball + node 24.19.0, sha256-checked) → image `pdlang-ci:c30` `sha256:de3392f0…cfb1`; judge COLD rebuild (`--no-cache`, 2026-10-28) succeeded and `ci/run.sh full` in it EXIT 0, refs IDENTICAL (B8: still live-archive dependent). _(cycle 29:)_ | **pinned container** `ci/Dockerfile` (base by digest, tarballs sha256, pip hashes, apt exact versions) — LLVM 23.1.4, inkwell 0.11 `llvm23-1`, Rust 1.99.1, wasi-sdk 34.0, wasmtime 50.0.0, ARM GNU 15.2.1, gcc 13.3.0, Python 3.12.3; `ci/run.sh full` EXIT 0 inside it (judge ×2). Cold rebuild unverified (B8) | — |
| wasm oracle hvcc-on-emcc (D54; IN CI since cycle 30) | `harness/emcc_oracle.py` — `direct` mode inside `pdlang-ci:c30` (emcc 6.0.13 pinned + sha256-checked in `ci/Dockerfile`, wasmtime 50), `docker` mode on the host (`owlprogram:develop`). `ci/run.sh full`'s wasm leg GATES on it (judge EXIT 0). Judge: host-docker vs in-container emcc renders cmp-IDENTICAL on 2 fresh probes; 110/110 wasm rows inf / 0 differing | — |
| Committed all-targets × both-oracles re-proof (`ci/run.sh sweep`, cycle 32 B12; cycle 33 `--geom`/`--ctx-partition`; cycle 34 `sweep-neg` + `model`) | **GATED in `ci/run.sh full`**: cycle 34 corpus **111 rows** (+ w1-vd's 10 vd~ probes incl. verbatim test-vd, + judge j20–j24, 6 rows with `@geom`), judge 111/111 in **196.7 s** (B20 trigger ~240 s). **Negative corpus** `harness/corpus-negative.txt` run by `ci/run.sh sweep-neg` (judge EXIT 0: exactly 7 expected SNR failures, 4 controls pass). **`ci/run.sh model`** (delay + control models, judge MODEL EXACT, ~68 s, not in `full`). _(cycle 33:)_ 89 rows, 157 s; `--compare-bin` 1032/1032 vs `82fc17b`. R14 CLOSED. | — |
| Signed zero at `dac~` (hvcc `out = y + 0.0f`) | **PASS (bit-exact)** — cycle 34: judge j22 in the gated corpus 0 differing (was 600); judge fresh k3/k5 × 4 geometries 0 differing (base 1473–27861 per row); `fadd s, +0.0` survives in native/wasm/ARM objects. R27 CLOSED. _(cycle 33: FAIL bit-level, 600 samples at inf dB.)_ | every patch whose output can be an exact −0.0 |
| `pdlang_render` stack use (no `alloca` outside `entry`, B3/R23) | **PASS** — cycle 34: judge scan 856 emitted `.ll`, 2695 allocas, 0 outside `entry` (base 61/274); bs-1 wasm renders of 9000–20000 blocks run (base: trap rc 134) | all accepted graphs |
| Control objects parsed (`full`) | 0 | ~25 |
| Objects fully compliant (parser `full` + audio pass all targets) | **0** | — |

**Reading this honestly:** pdlang has proven the *vertical pipeline* across all
three targets — native + wasm **RUN** bit-identical to hvcc (inf dB), and ARM
thumbv7em **emits + links** from the same IR (run descoped, D16) — **NOT** object
breadth. Zero objects are "compliant" in the G3 sense because there is no parser
yet (by design, D4). Phase 1 (three targets on the slice) is COMPLETE; from here
Phase 2 measures perf vs hvcc and only later (Phase 3) starts the Rust parser and
object breadth, so the matrix will stay mostly `none` through Phase 2 and fill in
dependency order; its job from here is to make that breadth — and any silent
drift — impossible to miss.

## Maintenance protocol (for the judge)

1. Once per judge cycle, after verifying the engineer's work, update every row
   whose status the cycle's VERIFIED evidence changed — and nothing you did not
   reproduce yourself (C6).
2. Bump "Last updated" to the current cycle; keep the rollup counts in sync.
3. When a new object is first touched, add its row (don't leave it implicit).
4. If an object regresses (was passing, now fails), set it to `FAIL <dB>` with
   the measured number and a gap hypothesis — never silently downgrade to `none`.
5. Source of truth for the object surface is hvcc `core/hv2ir/HLang*.py` +
   `generators/ir2c/`; when hvcc upstream moves, reconcile the row set.
