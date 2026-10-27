# Slice 0 — hvcc `osc~` recipe (Task 2.1 reference study)

> What pdlang must reproduce numerically to SNR-cluster with hvcc on
> `test-osc.pd`. Every claim cites the hvcc-generated C for that patch. Generated
> under `$KIROCREW_SCRATCH/pdlang_harness/build0/c/` by re-running the harness
> (`hvcc.compile_dataflow(test-osc.pd)`); re-generate if scratch was reclaimed.
>
> **Headline finding: hvcc's `osc~` is NOT a wavetable.** It is an *integer-phase
> phasor* + a *5th-order polynomial sine approximation* evaluated inline in the
> signal graph. There is no sine table, no interpolation. This overturns the
> cycle-1 plan risk R2 assumption ("static wavetable with a specific size/
> interpolation"); pdlang must match the *phasor bit-trick + polynomial*, not a
> table.

## The patch

`upstream/hvcc/tests/pd/signal/test-osc.pd`:
```
#X obj 23 47 dac~;
#X obj 23 21 osc~ 440;      -> dac~ left  (channel 0)
#X obj 78 21 osc~ 880;      -> dac~ right (channel 1)
#X connect 1 0 0 0;   (osc~440 -> dac~ in0)
#X connect 2 0 0 1;   (osc~880 -> dac~ in1)
```
So: **two independent oscillators**, 440 Hz → L, 880 Hz → R, into a **stereo**
`dac~`. No signal inputs (input-less patch — matches the harness driver).

## 1. The phasor (integer phase accumulator)

Source: `HvSignalPhasor.c` / `HvSignalPhasor.h`, `HV_SIMD_NONE` branch (the
harness compiles with `-DHV_SIMD_NONE`, and `HvUtils.h:109-115` sets
`HV_N_SIMD 1`, `hv_bufferf_t = float` — scalar, one sample per step).

Init — `sPhasor_k_init` → `sPhasor_k_updateFrequency` (`HvSignalPhasor.c`,
NONE branch):
```c
#define HV_PHASOR_2_32 4294967296.0            // 2^32
o->phase   = 0;                                 // sPhasor_k_init zeroes phase
o->step.s  = (hv_int32_t)(f * (HV_PHASOR_2_32 / r));   // integer phase increment
o->inc     = o->step.s;
```
with `f` = 440.0f or 880.0f (`Heavy_heavy.cpp` ctor:
`sPhasor_k_init(&sPhasor_fvWvai1O, 440.0f, sampleRate)` and `..., 880.0f, ...`),
`r` = sampleRate.

Per-sample output — `__hv_phasor_k_f`, `HV_SIMD_NONE` (`HvSignalPhasor.h`):
```c
union { float f; hv_uint32_t u; } uphase;
uphase.u = (o->phase >> 9) | 0x3F800000;   // top 23 bits -> mantissa of [1,2)
*bOut = uphase.f - 1.0f;                    // phase in [0,1)
o->phase += o->inc;                         // uint32, wraps mod 2^32
```
So phase is a **uint32 accumulator**; the float phase is produced by stuffing the
high 23 bits into an IEEE-754 float in `[1,2)` and subtracting 1 → `[0,1)`.
Increment is a **uint32 add that wraps mod 2^32** (this is the exact frequency/
phase semantics pdlang must match — not `fmodf(phase+inc, 1.0)`).

**Phase-increment formula:** `inc = (int32)(freq * 2^32 / sr)`, applied as
`uint32 += (bitcast-to-uint32 of that int32)`.

## 2. The sine: 5th-order polynomial of a folded phase

There is **no wavetable and no interpolation**. The generated graph
(`Heavy_heavy.cpp`, `Heavy_heavy::process`, `HV_SIMD_NONE`) computes the sine
inline. Exact op sequence for the 440 Hz oscillator (buffers Bf0..Bf4, scalar):

```
Bf0 = __hv_phasor_k_f(osc440)                 # p in [0,1)
Bf1 = 0.5
__hv_sub_f(Bf0, Bf1) -> Bf1                   # p - 0.5
__hv_abs_f(Bf1)      -> Bf1                   # |p - 0.5|        (fabsf, HvUtils.h:252)
Bf0 = 0.25
__hv_sub_f(Bf1, Bf0) -> Bf0                   # y = |p-0.5| - 0.25   in [-0.25, 0.25]
Bf1 = 6.283185307179586                       # 2*pi
__hv_mul_f(Bf0, Bf1) -> Bf1                   # x = y * 2*pi     in [-pi/2, pi/2]
__hv_mul_f(Bf1, Bf1) -> Bf0                   # x2 = x*x
__hv_mul_f(Bf1, Bf0) -> Bf2                   # x3 = x*x2
__hv_mul_f(Bf2, Bf0) -> Bf0                   # x5 = x3*x2
Bf3 = 0.007833333333333                       # c5
Bf4 = -0.166666666666667                      # c3 = -1/6
__hv_fma_f(Bf2, Bf4, Bf1) -> Bf1              # x + x3*c3      = x - x3/6     (fmaf)
__hv_fma_f(Bf0, Bf3, Bf1) -> Bf1              # (x - x3/6) + x5*c5            (fmaf)
__hv_add_f(Bf1, O0) -> O0                     # accumulate into left out
```
The 880 Hz oscillator is the identical sequence into `O1` (right).

### Exact constants (literal in the generated C)
- `2*pi`  = `6.283185307179586f`
- `c3`    = `-0.166666666666667f`   (= -1/6)
- `c5`    = `0.007833333333333f`    (tuned; NOT 1/120=0.008333 Taylor — a minimax-
  style fit, so pdlang must use **this** constant, not the Taylor one)

### Exact op semantics pdlang must match (HvMath.h / HvUtils.h, NONE branch)
- `__hv_sub_f(a,b)` = `a - b`                       (HvMath.h NONE)
- `__hv_abs_f(a)`   = `fabsf(a)`                     (HvUtils.h:252)
- `__hv_mul_f(a,b)` = `a * b`                        (HvMath.h NONE)
- `__hv_add_f(a,b)` = `a + b`                        (HvMath.h NONE)
- `__hv_fma_f(a,b,c)` = `hv_fma_f(a,b,c)` = **`fmaf(a,b,c)`** — a *true fused*
  multiply-add on this host (HvUtils.h:260-263; `HV_EMSCRIPTEN` is 0 for the gcc
  build, so the `(a*b)+c` fallback is NOT taken). pdlang must emit an
  `llvm.fma.f32` intrinsic for these two steps, **not** a separate `fmul`+`fadd`,
  or the last ~1 ulp per sample will differ. Fast-math stays OFF (charter C2).

So the mathematical identity is:
```
p   = phasor()                        # [0,1), integer-phase bit trick
y   = |p - 0.5| - 0.25                # triangle, [-0.25, 0.25]
x   = 2*pi * y                        # [-pi/2, pi/2]
sin ~= fma(x5, c5, fma(x3, c3, x))    # x - x^3/6 + c5*x^5, two fmaf
```
evaluated per sample in float32, with `x2=x*x`, `x3=x*x2`, `x5=x3*x2` in that
exact multiply order.

## 3. Output geometry (what the renderer must write)

Driver: `harness/render_driver.c` calls `hv_processInline(ctx, NULL, out, blockSize)`
per block and `fwrite`s `nOut * blockSize` floats per block, **channel-major
(non-interleaved)**: `[ch0 block][ch1 block]` per block (see `processInline` in
`Heavy_heavy.cpp`: `bOut[0]=outputBuffers+0*n4`, `bOut[1]=outputBuffers+1*n4`).

- `nOut` = **2** (stereo dac~; `hv_getNumInputChannels`=0, so input-less driver OK)
- Harness render params (`harness.py` argparse defaults): **sr=48000, bs=480,
  blocks=100**.
- Per build: `nOut * blockSize * numBlocks = 2 * 480 * 100 = 96000` float32 =
  **384000 bytes**. (Matches cycle-1 `render lens : {96000}`.)
- On-disk layout is **block-major then channel-major within each block**:
  for each of 100 blocks, 480 L samples then 480 R samples. pdlang's renderer
  must reproduce this exact ordering, not channel-major-over-the-whole-render,
  or the SNR comparison compares misaligned samples.

## 4. Consequences for pdlang's Slice-0 codegen

pdlang's emitted DSP function must, per sample:
1. keep a **uint32 phase** per oscillator, output `bitcast((phase>>9)|0x3F800000)
   as f32) - 1.0`, then `phase += inc` (uint32 wrap). `inc = (i32)(f*2^32/sr)`.
2. compute `sin` via the folded-phase polynomial above, using **`llvm.fma.f32`**
   for the two FMA steps and the **exact literal constants**.
3. write block-major, per block `[480 L][480 R]`, 100 blocks, f32.

Open question to resolve empirically in Task 2.3: whether an `fmul x,x` + the two
`fmaf` reproduce hvcc closely enough to clear 90 dB. The phasor bit trick is
integer-exact (no FP divergence there); the polynomial is the only FP-sensitive
part and should match to ~1 ulp if the op graph + fma intrinsic are identical.
