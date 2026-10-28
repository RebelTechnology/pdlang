# pdlang persistent-state ABI (cycle 24, Plan D48 / risk R13)

`pdlang_render(out, sr, bs, nblk)` renders ALL blocks in ONE call, with every state
cell an `alloca` in its entry block. A real host (OWL firmware, a wasm AudioWorklet,
a DAW plugin) calls a process function **per block** and owns the state between
calls. This ABI adds that, **additively**: `pdlang_render`, its subcommands and every
anchor's IR/object are byte-identical to before (proof:
`harness/evidence/state-abi-cycle24-native.txt`).

## Entry points (C-callable, every target)

```c
int32_t pdlang_ctx_size(void);                         /* bytes to allocate, a multiple of 16, >= 16 */
void    pdlang_init(void *ctx, double sr);             /* initialise EVERY state cell + k-rate constant */
void    pdlang_process(void *ctx, float *out, int32_t n); /* ONE block: out[0..n) = L, out[n..2n) = R */
```

Emitted by `pdlang render-emit-ctx | render-emit-ctx-wasm | render-emit-ctx-arm
<file.pd> <out.o> [out.ll] [--noise-seed s1[,s2..]]` (`main.rs`) via
`slice0::build_ctx_module_from_graph_seeded`. The accepted graphs, the hard errors and
their messages are exactly `render-emit-mul`'s (same `build_graph_module` front half).
`--noise-seed` has the same meaning: hvcc's per-build `cRandom_init` seeds, baked
into `pdlang_init` at compile time.

## Lifetime rules (host contract)

1. **The host allocates, aligns and frees the ctx.** Allocate `pdlang_ctx_size()`
   bytes with 16-byte alignment (e.g. `aligned_alloc(16, pdlang_ctx_size())`; the
   size is always a whole number of 16-byte units, so C11 `aligned_alloc` is valid).
   pdlang never allocates and uses no globals: the ctx module defines no global
   variables (unit test `ctx_instances_independent_and_reinit_resets`).
2. **`pdlang_init` before the first `pdlang_process`.** The ctx contents before init
   are irrelevant (the shims pre-fill it with `0xA5` garbage to prove it).
3. **`sr` is fixed per init.** Every k-rate constant (osc~/phasor~ increment, lop~
   k/b, hip~ b/g, bp~ b0/a1/a2) is computed once from `sr` in `pdlang_init`
   (biquad~'s coefficients do not depend on `sr`: they are literals, cycle 31). To change
   the sample rate, call `pdlang_init` again: this also RESETS all state (phases,
   filter memories, noise~ LCG, s~/r~ vars) to the patch's initial state.
4. **`n >= 1`.** Any block size, and it may vary call to call: the output is
   bit-identical to `pdlang_render` for every partition of the same sample stream
   (evidence (b)). `n` is zero-extended (as `pdlang_render`'s `bs`), so `n <= 0` is
   undefined. `out` must hold `2*n` floats.
5. **Not thread-safe per ctx.** Distinct ctxs are fully independent (any number,
   any interleaving, any threads); one ctx must not be used by two calls at once.

## Ctx layout (pdlang-private; hosts must not read or write it)

A flat array of 4-byte slots (every cell pdlang emits today is an `f32` or `i32`),
slot `k` at byte offset `4*k`, addressed in IR as
`bitcast (getelementptr inbounds i8, i8* %ctx, i32 4k) to T*`. Slots are assigned by
the ONE state allocator (`StateAlloc::alloc`, slice0.rs) in the order the
`pdlang_render` path allocates its allocas, then the k-rate constants:

| order | slots | type | per |
|---|---|---|---|
| 1 | `phase_l`, `phase_r`, `phaseN` | i32 | osc~ / phasor~ (first-encounter order) |
| 2 | `lopI_ym` / `hipI_ym`, `hipI_x1` / `bpI_xm1`, `_xm2`, `_ym1`, `_ym2` | f32 | lop~ / hip~ / bp~ (intern order) |
| 2 (cont.) | `rpoleI_ym` / `rzeroI_x1` (cycle 28); `biquadI_xm1`, `_xm2`, `_ym1`, `_ym2` / `cpoleI_ymr`, `cpoleI_ymi` / `czeroI_xa`, `czeroI_xb` / `czrevI_xa`, `czrevI_xb` (cycle 31) | f32 | rpole~ / rzero~ / rzero_rev~; biquad~ / cpole~ / czero~ / czero_rev~ — same filter table, same intern order |
| 3 | `noiseI_x` | i32 | noise~ (LCG state, folded seed) |
| 4 | `srvarI` | f32 | delayed s~/r~ one-sample var |
| 5 | `oscI_inc` | i32 | osc~ / phasor~ increment |
| 6 | `filtI_k`? `filtI_b` `filtI_g`? `filtI_b0`? `filtI_a2`? | f32 | lop~ (k, b) / hip~ (b, g) / bp~ (a1 as `b`, b0, a2) |

**Cycle 31 (additive).** The four new filters add only zero-initialised state cells to
group 2 (one filter-table entry each, so `I` is the shared filter index):
`biquad~` = hvcc `SignalBiquad_k` NONE (`xm1 xm2 ym1 ym2`), `cpole~` = `SignalCPole`
NONE (`ymr ymi`), `czero~` / `czero_rev~` = two `SignalDel1` (`x` of the real input a,
then of the imaginary input b). They add NO group-6 slot: `biquad~`'s five
coefficients come from its creation args (b0 = `$3`, b1 = `$4`, b2 = `$5`,
a1 = `$1 * -1`, a2 = `$2 * -1`) and are compile-time f32 literals in
`pdlang_process`, exactly as in `pdlang_render`; the complex filters' coefficients are
per-sample signals. Every patch without these objects keeps its layout and bytes.

`pdlang_ctx_size()` = `max(16, roundup(4 * slots, 16))` (a stateless patch still
returns 16, since `malloc(0)` is not portable). Example: test-osc.pd = 2 phases + 2 incs =
16 bytes; the every-kind unit-test patch (osc~, phasor~, lop~, hip~, bp~, noise~,
feedback s~/r~) = 20 slots = 80 bytes. The layout may change between pdlang
versions: always size from `pdlang_ctx_size()`.

## Why it is bit-identical to `pdlang_render`

- `pdlang_init` runs the **unchanged** init instruction sequence (same f32/f64 op
  order, same intrinsics, same folded noise seeds). Only where each value is stored
  changes: ctx slots instead of allocas.
- Each k-rate constant is stored to its slot as the exact f32/i32 value, and
  `pdlang_process` loads it once per call. A store/load round trip is exact.
- `pdlang_process` runs the SAME per-sample body (`emit_block_loop`, shared with the
  render path) with `block_base = 0`, `bs = n`. No arithmetic is added or reordered;
  0 fast-math flags (C2).

## ARM (thumbv7em-none-eabihf, cortex-m4): hard-float ABI, FPv4-SP-D16

`render-emit-ctx-arm` (and `render-emit-arm` / `render-emit-mul-arm`) emit through
`lib.rs` `emit_arm_object` = `emit_object_for_triple(.., ARM_TRIPLE
"thumbv7em-none-eabihf", ARM_CPU "cortex-m4", ARM_FEATURES "+vfp4d16sp")`. Since
cycle 25 (R17) the object is a true **Cortex-M4F** object:

- **AAPCS-VFP (hard-float) calling convention**: `sr` (double) arrives in `d0`
  (`pdlang_init`: `vmov rX, rY, d0`), `out` in `r0`, `n` in `r1`; the object
  carries `Tag_ABI_VFP_args: VFP registers`.
- **FPv4-SP-D16 instructions only**: `Tag_FP_arch: VFPv4-D16`,
  `Tag_ABI_HardFP_use: SP only`; 0 `.f64` instructions and 0 `d16`–`d31`
  references. The k-rate f64 math in `pdlang_init` (`2^32/sr`, the coefficient
  formulas) is lowered by LLVM to libgcc soft-double calls (`__aeabi_ddiv`,
  `__aeabi_dmul`, `__aeabi_d2iz`, `__aeabi_d2f`) — IEEE-754 correctly-rounded, i.e.
  the same values the VFPv4-D32 instructions produced. The per-sample loop is
  f32-only and unchanged.

Link with the OWL flags: `arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb
-mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs <host.c> <obj> -lm` (`-lm`
because patches with bp~/hip~/lop~ call `cosf`/`fminf` etc. at init).

Root cause of the pre-cycle-25 soft-float objects (fixed): LLVM's `Triple`
constructor parses an UN-normalized string positionally (arch-vendor-OS-env), so
`thumbv7em-none-eabihf` had environment = Unknown, `isTargetHardFloat()` was false
and the TargetMachine defaulted to `FloatABI::Soft`. `emit_object_for_triple` now
normalizes the triple (as `llc -mtriple` does) to `thumbv7em-none-unknown-eabihf`;
the module is stamped with that normalized string (the only `.ll` change). And
LLVM's `+vfp4` feature means VFPv4-**D32 with double precision**, which a
Cortex-M4F lacks; `+vfp4d16sp` (= the cortex-m4 default FPU) is correct. Native and
wasm bytes are unaffected (`wasm32-unknown-unknown` is already normalized).
Not run on hardware or an emulator (D16; no `qemu-system-arm` here).
