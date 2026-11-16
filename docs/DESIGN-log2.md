# DESIGN — hvcc's `__log2~f` and `ftom~` / `powtodb~` / `rmstodb~` (BACKLOG B33, cycle 40)

Status: **LANDED in cycle 41** (`w1-log2`, §6). Written as characterisation in cycle 40 (`w2-shimlog2`; no `src/` change then). Until cycle 41 pdlang refused all three
abstractions (`GRAPH LOWERING FAILED: ftom~ (node 3) needs hvcc's `__log2~f` primitive …`,
`35ea9b65:harness/evidence/shimlog2-cycle40/log2/pdlang_refusal.txt`). This doc is the recipe for the cycle that lowers them.
All hvcc quotes are from mainline hvcc at `../owl-hvcc-migration/upstream/hvcc/` (git `6fa166d`, "Merge branch
'v0.17.3'"). Evidence: `35ea9b65:harness/evidence/shimlog2-cycle40/log2/`.

## 1. What `__log2~f` is (quoted)

`hvcc/core/hv2ir/HLangUnop.py:29` maps `log2` → `["__log2", "__log2~f"]`; `hvcc/generators/ir2c/SignalMath.py:38`
maps `"__log2~f": "__hv_log2_f"`; `hvcc/core/json/heavy.ir.json` `"__log2~f"`: one `~f>` inlet, one `~f>` outlet,
no args, signal-only. The body, `hvcc/generators/ir2c/static/HvMath.h:75-102`, verbatim:

```c
static inline void __hv_log2_f(hv_bInf_t bIn, hv_bOutf_t bOut) {
#if HV_SIMD_AVX
  hv_assert(0); // __hv_log2_f() not implemented
#elif HV_SIMD_SSE
  // https://en.wikipedia.org/wiki/Fast_inverse_square_root
  __m128i a = _mm_castps_si128(bIn);
  __m128i b = _mm_srli_epi32(a, 23);
  __m128i c = _mm_sub_epi32(b, _mm_set1_epi32(127)); // exponent (int)
  __m128 d = _mm_cvtepi32_ps(c); // exponent (float)
  __m128i e = _mm_or_si128(_mm_andnot_si128(_mm_set1_epi32(0xFF800000), a), _mm_set1_epi32(0x3F800000));
  __m128 f = _mm_castsi128_ps(e); // 1+m (float)
  __m128 g = _mm_add_ps(d, f); // e + 1 + m
  __m128 h = _mm_add_ps(g, _mm_set1_ps(-0.9569643f)); // e + 1 + m + (sigma-1)
  *bOut = h;
#elif HV_SIMD_NEON
  int32x4_t a = vreinterpretq_s32_f32(bIn);
  int32x4_t b = vshrq_n_s32(a, 23);
  int32x4_t c = vsubq_s32(b, vdupq_n_s32(127));
  float32x4_t d = vcvtq_f32_s32(c);
  int32x4_t e = vorrq_s32(vbicq_s32(a, vdupq_n_s32(0xFF800000)), vdupq_n_s32(0x3F800000));
  float32x4_t f = vreinterpretq_f32_s32(e);
  float32x4_t g = vaddq_f32(d, f);
  float32x4_t h = vaddq_f32(g, vdupq_n_f32(-0.9569643f));
  *bOut = h;
#else // HV_SIMD_NONE
  *bOut = 1.442695040888963f * hv_log_f(bIn);
#endif
}
```

with `#define hv_log_f(a) logf(a)` (`HvUtils.h:254`) and `#define hv_assert(e) assert(e)` (`HvUtils.h:201`).

Per flavour (selection: `HvUtils.h:57-63`, `HV_SIMD_SSE` = SSE…SSE4.1, `HV_SIMD_AVX` = `__AVX__ && HV_SIMD_SSE`,
`HV_SIMD_NEON` = `__ARM_NEON__`, else `HV_SIMD_NONE`):

| flavour | what it computes | libm? |
|---|---|---|
| **`HV_SIMD_NONE`** (scalar) — **what BOTH oracles build** (`harness/harness.py:177` and `harness/emcc_oracle.py:94` pass `-DHV_SIMD_NONE`) | `1.442695040888963f * logf(x)`: a libm **`logf`** (natural log, NOT `log2f`) call, then one binary32 multiply by `0x3FB8AA3B` (= 1.4426950216293335) | **yes, `logf`** |
| `HV_SIMD_SSE` (also SSE + `HV_SIMD_FMA`: log2 has no FMA branch; `HV_SIMD_FMA` only changes `__hv_fma_f`) | bit trick: `(float)(exponent−127) + (1+mantissa) − 0.9569643f` (Mitchell's linear approx., σ-centred) | no |
| `HV_SIMD_NEON` | the same bit trick, NEON intrinsics | no |
| `HV_SIMD_AVX` | **nothing**: `hv_assert(0)` aborts in a debug build; with `NDEBUG` the output is never written (uninitialised) | — |

The SSE/NEON approximation's error vs exact `log2` (computed over 2^20 mantissas,
`log2/constants_and_simd_error.txt`) is −0.0430356 … +0.0430357, i.e. up to **±0.52 semitones** through `ftom~`,
±0.13 dB through `powtodb~` and ±0.26 dB through `rmstodb~`. So hvcc's SIMD and scalar builds of these objects do not
agree with each other, and AVX hvcc has no `__log2~f` at all. pdlang matches the oracles, so it follows **`HV_SIMD_NONE`**.
(The OWL `c2owl/deps/HvUtils.h:276-280` `hv_log2_f` macro, `log2f` or `1.44269504088896f*logf`, is a *utility* macro, not
`__hv_log2_f`. It is not on this path.)

## 2. The three abstractions (quoted, `hvcc/interpreters/pd2hv/libs/pd/`)

`ftom~.pd`, objects `0 outlet~, 1 inlet~, 2 __log2~f, 3 *~ 12, 4 *~ 0.122312205855086, 5 max~ 0`, connects
`1→5, 5→4, 4→2, 2→3, 3→0`:  **in → `max~ 0` → `*~ 0.122312205855086` → `__log2~f` → `*~ 12` → out**

`powtodb~.pd`, objects `0 outlet~, 1 inlet~, 2 __log2~f, 3 max~ 0, 4 +~ 100, 5 *~ 3.010299956639812, 6 max~ 0`,
connects `1→3, 3→2, 2→5, 5→4, 4→6, 6→0`:  **in → `max~ 0` → `__log2~f` → `*~ 3.010299956639812` → `+~ 100` → `max~ 0` → out**

`rmstodb~.pd`, objects `0 outlet~, 1 inlet~, 2 __log2~f, 3 *~ 6.020599913279624, 4 max~ 0, 5 +~ 100, 6 max~ 0`,
connects `1→4, 4→2, 2→3, 3→5, 5→6, 6→0`:  **in → `max~ 0` → `__log2~f` → `*~ 6.020599913279624` → `+~ 100` → `max~ 0` → out**

What hvcc actually emits after its own fusion (`Heavy_heavy.cpp` `process()`, the two probes in
`log2/m1_ftom_ramp.pd` / `log2/m2_powtodb_rmstodb.pd`, quoted in `log2/hvcc_process_ops.txt`):

```c
// ftom~                                         // powtodb~ (rmstodb~ identical with 6.020599913279624f)
__hv_zero_f(VOf(Bf1));                           __hv_zero_f(VOf(Bf1));
__hv_max_f(VIf(Bf2), VIf(Bf1), VOf(Bf1));        __hv_max_f(VIf(Bf2), VIf(Bf1), VOf(Bf1));
__hv_var_k_f(VOf(Bf2), 0.122312205855086f, …);   __hv_log2_f(VIf(Bf1), VOf(Bf1));
__hv_mul_f(VIf(Bf1), VIf(Bf2), VOf(Bf2));        __hv_var_k_f(VOf(Bf0), 3.010299956639812f, …);
__hv_log2_f(VIf(Bf2), VOf(Bf2));                 __hv_var_k_f(VOf(Bf3), 100.0f, …);
__hv_var_k_f(VOf(Bf1), 12.0f, …);                __hv_fma_f(VIf(Bf1), VIf(Bf0), VIf(Bf3), VOf(Bf3));
__hv_mul_f(VIf(Bf2), VIf(Bf1), VOf(Bf1));        __hv_zero_f(VOf(Bf0));
                                                 __hv_max_f(VIf(Bf3), VIf(Bf0), VOf(Bf0));
```

`*~ k` → `+~ 100` is fused into ONE `__hv_fma_f` (`fmaf`, or `(a*b)+c` under `HV_EMSCRIPTEN`, `HvUtils.h:260-262`).
`ftom~`'s `*~ 12` stays a plain `__hv_mul_f` (no add follows inside the abstraction). `max~ 0` is
`__hv_max_f(x, 0)` = `fmaxf(x, 0.0f)` (`HvMath.h:551-559`, `HvUtils.h:234`). Every one of those ops is already lowered by
pdlang (`max~`, `*~`, the mul+add→fma fusion that the sweep's `fma` column checks). **`__log2~f` is the only new op.**

## 3. Recipe — the exact op sequence pdlang must emit (IR level, every target)

For each `__log2~f` (per sample, inside the existing signal loop):

```llvm
declare float @logf(float)                                   ; target libm, resolved at link time
...
%l  = call float @logf(float %x) #NB                          ; #NB = attributes { nobuiltin }
%y  = fmul float 0x3FF7154760000000, %l                       ; 1.442695040888963f = 0x3FB8AA3B, constant FIRST
```

- **A real `logf` call, not `log2f`, not `llvm.log2.f32`.** hvcc's scalar op is `1.442695040888963f * logf(x)`. A
  `log2f` (or `log`→`log2` rewrite) is a different function and rounds differently. The multiply is a separate binary32
  `fmul` (no fma: there is no add, and the next consumer is another mul / an fma's multiplicand). Operand order does
  not matter bit-wise (IEEE `fmul` is commutative); the constant-first form just mirrors the C.
- **`nobuiltin` on the call site** (or an equivalent that stops LLVM treating it as the `logf` libfunc): it keeps
  LLVM from **constant-folding** `logf` on a constant input with the HOST's math, from vectorising it through a veclib,
  and from substituting the `llvm.log.f32` intrinsic. That matters because the target `logf` is **not** correctly
  rounded: on 35 067 132 inputs it differs from round-to-binary32(double `log`) on **6 874** (§4, identical on all
  three libms). A compile-time fold that used a correctly rounded log would disagree on exactly those. (Whether LLVM 23's
  folder actually differs on any of them is **not measured**; `nobuiltin` removes the question.)
- No fast-math flags (C2). `logf(+0) = −inf`, `logf(<0) = NaN`, `logf(NaN) = NaN` come from libm, as in hvcc. After
  `max~ 0` the input is never negative (fmaxf(NaN, 0) = 0). So `ftom~(x ≤ 0) = −inf` (hvcc's `ftom~` has no Pd-vanilla
  `−1500` floor: 398 of the 96 000 `m1` samples are −inf in hvcc's own render), and `powtodb~` / `rmstodb~(x ≤ 0) =
  max(−inf·k + 100, 0) = 0`.
- Abstractions, built from existing lowerings plus the op above:
  - `ftom~` = `fmaxf(x,0)` → `fmul 0x3DFA7ED2 (0.122312205855086f)` → **log2** → `fmul 0x41400000 (12.0f)`
  - `powtodb~` = `fmaxf(x,0)` → **log2** → `fma(·, 0x4040A8C1 (3.010299956639812f), 0x42C80000 (100.0f))` → `fmaxf(·,0)`
  - `rmstodb~` = the same with `0x40C0A8C1 (6.020599913279624f)`
  (binary32 bit patterns: `log2/constants_and_simd_error.txt`). The fma follows pdlang's existing `__hv_fma_f` rule
  per target (native `llvm.fma.f32`; wasm what the emcc oracle's `(a*b)+c` needs; ARM vfma). Nothing new there.
- Control-rate `log2` (`__log2`, `HV_UNOP_LOG2`, `ControlUnop.py:39`) is a different op. It is out of scope here.

## 4. Measurement — expected bit-exactness per target (R15's question)

`log2/measure.sh` (in `pdlang-ci:c30`; log `log2/measure.log`). Toolchain: gcc 13.3.0 / glibc 2.39, emcc 6.0.13,
wasi-sdk 34.0, wasmtime 50.0.0, arm-none-eabi-gcc 15.2.1.

1. **`logf` on three libms, 35 067 142 inputs** (`log2/logf_probe.c`: 10 specials + every 61st float bit pattern
   `0x00000001..0x7F7FFFFF`, i.e. positive subnormals and normals):

   | | glibc vs emcc | glibc vs wasi-libc | emcc vs wasi-libc |
   |---|---|---|---|
   | `logf(x)` differing | **0** | **0** | **0** |
   | `1.442695040888963f*logf(x)` (= hvcc scalar `__hv_log2_f`) differing | **0** | **0** | **0** |

   All three differ from round-to-binary32(double `log`) on the SAME count, 6 874 / 35 067 132. The specials
   (±0 → −inf, 1 → 0, inf → inf, −inf / −1 / NaN → NaN, 2^-149 → −149, 2^-126−ulp → −126, 2 → 1) are identical on
   all three. Reading: glibc, emscripten's libc and wasi-libc ship the same `logf` (same algorithm, same tables). It is
   not correctly rounded, but it is bit-identical across the native and both wasm libcs on this sweep.
2. **hvcc vs itself across libcs** (the oracle renders, 48000/480/100, 96 000 samples, N=2 each):
   `m1_ftom_ramp` (phasor ramp −100…23 900 → `ftom~`): native build0 vs build1 0, emcc build0 vs build1 0,
   **native vs emcc differing = 0** (incl. the 398 −inf samples). `m2_powtodb_rmstodb` (−0.05…1.15 → `powtodb~` L /
   `rmstodb~` R): **native vs emcc differing = 0**.
3. **ARM (thumbv7em, newlib, link only, D16).** The linked ELF has `logf` + `__ieee754_logf`. That is newlib's
   fdlibm-derived `logf`, NOT the optimized-routines one (no `__logf_data`). So on ARM, `logf` is a different
   implementation. Its agreement with glibc is **unknown** (no ARM run here; `qemu-system-arm` absent).

**Expected bit-exactness of the recipe**

- **native x86-64:** pdlang's `call @logf` links glibc's `logf`, the native oracle's own function, and the `fmul` is
  exact IEEE. **Bit-exact** expected (= hvcc native, measured 0 differing vs emcc too).
- **wasm32:** pdlang links wasi-libc `logf`; the gate is the emcc oracle. Measured identical to emcc's on all
  35 M inputs, so **bit-exact** expected vs the emcc oracle AND vs native hvcc.
- **thumbv7em:** pdlang links newlib's `logf`, the same function hvcc-for-OWL would call on the device, so pdlang =
  hvcc **on the same target** by construction. Agreement with the native oracle is unknown (R15 stays open for
  ARM). Link only, as for every ARM row (D16).

## 5. Recommendation

**Lower it** in the next signal-breadth cycle. Do not keep it refused. The scalar op is one libm call plus one
multiply; the three abstractions are otherwise ops pdlang already lowers bit-exactly; and the only libm risk on the
gated targets (native, wasm) is measured to be zero (§4.1, §4.2). Concretely:

1. Add a `log2~f` signal op lowered as §3 (`call @logf` with `nobuiltin` + `fmul 0x3FB8AA3B`, no fast-math).
2. Expand `ftom~` / `powtodb~` / `rmstodb~` by hvcc's abstraction bodies (§2), so hvcc's own mul+add→fma fusion
   reproduces (`powtodb~` / `rmstodb~`: 1 fma each; `ftom~`: 0).
3. Retire the three refusal rows `herr38_e03_ftom` / `herr38_e04_powtodb` / `herr38_e05_rmstodb`
   (`harness/corpus-errors.txt:95-97`, patches `harness/testdata/sigbr-cycle38/herr/e0{3,4,5}_*.pd`), replacing them
   with a still-refused shape under a new diagnostic per the B26 contract. Add sweep rows (the two probes here are
   ready: `log2/m1_ftom_ramp.pd`, `log2/m2_powtodb_rmstodb.pd`) × the 4 standard geometries, including inputs ≤ 0
   (−inf / 0 outputs; the B30 non-finite rule already scores matching −inf).
4. Keep R15 open for ARM only: record newlib's `__ieee754_logf` as the ARM `logf`. If an ARM run ever becomes
   possible, measure it against glibc with `log2/logf_probe.c`. Per the core-library rule, a ≤1-ulp ARM difference is
   reported as-is, not worked around.

Not recommended: re-implementing `logf` in IR (bit tricks or a polynomial) to get "libm-independence". That would
diverge from the oracle's libm on exactly the 6 874-class inputs, and it is the elaborate core-library workaround the
operator rule forbids. Following hvcc's SSE/NEON approximation would miss the scalar oracle by up to 0.043 in log2.

## 6. Landed (cycle 41, `w1-log2`, branch `cycle41/w1-log2`)

Evidence: `35ea9b65:harness/evidence/log2-cycle41.txt` (index) and `35ea9b65:harness/evidence/log2-cycle41/`.

- **`__log2~f`** = `UnOp::Log2` in `crates/pdlang-codegen/src/lower/` (`log2_f32`, `kernels.rs`): `declare float @logf(float)` (external), ONE call per
  `__log2~f` carrying the call-site attribute `nobuiltin`, then `fmul float f0x3FB8AA3B, %logf` (constant first, `LOG2_K =
  f32::from_bits(0x3FB8_AA3B)`; a unit test parses hvcc's literal `1.442695040888963` and checks the bits). No `llvm.log*`,
  no `log2f`, no fast-math flag. Same IR on native / wasm32 / thumbv7em (`log2-cycle41/ir_quotes.txt`). The linked
  objects resolve it from the target libc: native `logf@GLIBC_2.27`; wasm wasi-libc `logf` (defined in the linked
  module); ARM newlib `logf` + `__ieee754_logf` (`log2-cycle41/arm_link_symbols.txt`).
- **Abstractions**, §2 / §3 op for op: `ftom~` = `maxnum(x,0)` → `fmul 0x3DFA7ED2` → log2 → `fmul 12` (0 fma);
  `powtodb~` / `rmstodb~` = `maxnum(x,0)` → log2 → `llvm.fma(log2, k, 100)` → `maxnum(·,0)` (1 fma each, = hvcc's
  `__hv_fma_f`). No fusion across the abstraction boundary (as `mtof~`): `l8_chain` (`ftom~ → +~ 0.25`) keeps hvcc's count.
- **Parity:** 8 probes (`l1`–`l8`: the two cycle-40 probes, inputs ≤ 0, ±inf/NaN inputs, denormals, ~3e38 inputs, the
  0-dB crossing of `powtodb~`/`rmstodb~`, a chain through `mtof~`/`dbtopow~`/`dbtorms~`) × 48000/480/100, 44100/37/300,
  48000/1/3000, 96000/64/500, `--ctx-partition 1,7,64,480,13`: **32/32 pass, every native / ctx / wasm / wasm-ctx column
  inf with 0 differing samples vs both oracles, fma == hvcc on every target, ARM links, `inexact=0`**; non-finite
  positions match exactly (B30). The §4 expectation (bit-exact on native and wasm) holds on these inputs.
- **Still refused** (new diagnostics, `log2_family_checks`; B26 rows `herr41_e01`–`e03` replace `herr38_e03`–`e05`):
  a creation argument (hvcc ACCEPTS `ftom~ 5` and ignores it, its process() is the bare body — measured, not lowered),
  an edge into inlet 1 (hvcc REFUSES it: `connects to out-of-range let`), and no signal into inlet 0 (hvcc feeds its
  ZERO buffer straight into `__hv_log2_f`, dropping the `max~ 0` — measured, not lowered). `log2-cycle41/herr/hvcc_on_refusals.txt`.
- **ARM newlib `logf` agreement (R15): UNKNOWN** (no ARM run, D16): the image has no newlib source and no `qemu-arm`, so
  newlib's fdlibm `__ieee754_logf` cannot be run on the host. Per the core-library rule nothing is worked around; ARM
  rows are link-only as before.
