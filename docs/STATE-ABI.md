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
   k/b, hip~ b/g, bp~ b0/a1/a2) is computed once from `sr` in `pdlang_init`. To change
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
| 3 | `noiseI_x` | i32 | noise~ (LCG state, folded seed) |
| 4 | `srvarI` | f32 | delayed s~/r~ one-sample var |
| 5 | `oscI_inc` | i32 | osc~ / phasor~ increment |
| 6 | `filtI_k`? `filtI_b` `filtI_g`? `filtI_b0`? `filtI_a2`? | f32 | lop~ (k, b) / hip~ (b, g) / bp~ (a1 as `b`, b0, a2) |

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

## ARM (thumbv7em-none-eabihf, cortex-m4): float ABI caveat

`render-emit-ctx-arm` reuses `emit_object_for_triple(.., "thumbv7em-none-eabihf",
"cortex-m4", "+vfp4")`, the same plumbing as `render-emit-arm`. The object uses VFP
instructions (`vfma.f32`, ...), but its **calling convention is base AAPCS (soft-float
args)**: `sr` (double) arrives in `r2:r3` (`vmov d16, r2, r3` is the first instruction
of `pdlang_init`), and the object carries no `Tag_ABI_VFP_args`. This is
**pre-existing**: `render-emit-arm`'s `pdlang_render` behaves identically. So the
host must link with `-mfloat-abi=softfp`; a `-mfloat-abi=hard` link is refused by
`ld` ("uses VFP register arguments, .. does not"). Making it a true hard-float ABI
object (LLVM `FloatABIType::Hard` on the TargetMachine) would change
`render-emit-arm`'s bytes, so it is out of scope here and left for the judge to
schedule. Not run on hardware (D16).
