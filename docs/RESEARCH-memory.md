# pdlang research: memory model (static ctx, fixed pools, host-placed blocks)

How pdlang manages run-time state, how the reference compilers (hvcc, Faust, Cmajor) manage theirs, and the rules that
follow. Written 2026-11-17 (operator design session) from the ESC13/ESC14 discussion and the OWL testing in
`844c83ab:harness/testdata/owl-math/` (summary there).

## 1. pdlang today

A compiled patch has one mutable state block, the **ctx**, whose size is fixed at compile time
(`docs/STATE-ABI.md`): the host allocates `pdlang_ctx_size()` bytes (16-aligned), calls `pdlang_init(ctx, sr)` once,
then `pdlang_process(ctx, out, n)` per block. pdlang itself **never allocates and uses no globals**. Everything that
would be dynamic in Pd is made compile-time instead:

- Constant symbols are interned into a **rodata table** with `u32` ids; a message atom is an id, not a pointer
  (`docs/DESIGN-symbols.md`). This is pdlang's version of hvcc's `const char *` symbol pointers, one step better: an id
  compares in one op and costs no per-atom pointer.
- A `text`'s line **shapes** (the type vector of each line) are a finite set the compiler computes, so per-line width
  is bounded by the widest known shape — no per-line size cap is needed. The run-time-unbounded dimensions are the
  **line count** per text and the **byte storage** of run-time-created symbols; those get configurable compile-time
  caps (ESC14: Q1 line-count cap, Q2 symbol pool P*L, Q3 TEXT_SHAPE_CAP as a code-size bound).
- The message queue is fixed-size; a queued message carries floats (`QV`) and compile-time symbol ids (`QAtom::Id`).

## 2. The reference compilers

### hvcc
Allocates **once, at instantiation, then runs allocation-free.** `hv_malloc` = `aligned_alloc(32, n)` builds the
message pool, tables and delay lines when the patch is created (`HvMessagePool.c` `mp_init(mp, numKB)`: one
`hv_malloc` of a fixed buffer, carved into 512-byte blocks managed by per-size free lists; `HvMessageQueue.c`
`MessageNode`s likewise). The audio thread never mallocs. Symbols in a message are `const char *s` — pointers to
compile-time-constant strings hvcc does not own or copy (`HvMessage.h` `Element` union). **hvcc has no `text` and no
`makefilename`** (absent from `pd2hv/libs/pd/` and `supported.md`): it dodges run-time symbols entirely by refusing
those patches.

### Faust
**Compile-time fixed memory; no run-time allocation in generated DSP.** The compiler knows every delay line and table
size at compile time and emits a fixed-size DSP class (FIR -> one backend). Where blocks are large or need placement
(e.g. ESP32 PSRAM) Faust exposes a `dsp_memory_manager` so the HOST decides where the fixed blocks live — but the
AMOUNT is compile-time, not grown at run time. Faust has no run-time-created symbols (no language feature for them).

### Cmajor
**No heap allocation in the processor; fixed state + fixed-size endpoints** ("no allocation, which suits OWL
firmware", `docs/RESEARCH-architecture.md` 1.3). The language omits run-time dynamic allocation in the DSP graph; the
`Performer` API moves data through pre-sized event/stream endpoint buffers.

### Summary

| System | Run-time alloc in audio path | Model |
|---|---|---|
| Faust | none | compile-time fixed state; host memory-manager for placement |
| Cmajor | none | fixed state + fixed-size endpoints; no heap by language design |
| hvcc | only at init (`hv_malloc`); none per-sample | pre-allocated node pool + free list |
| pdlang | none | fixed ctx, static symbol table, pre-sized pools |

## 3. Rules that follow

1. **No per-sample allocation.** A hard rule; all three reference compilers obey it (Faust/Cmajor forbid run-time
   allocation outright, hvcc allocates only at init).
2. **Fixed, pre-sized pools set by compile-time options.** hvcc's `numKB` message pool is the precedent; pdlang's
   queue-size and symbol-pool-size flags are the same idea. All modes stay static — there is no strict-static flag,
   because static IS the default and only model.
3. **Constant symbols as rodata ids** — better than hvcc's raw pointers, same zero-allocation property.
4. **Run-time symbols / text** are the one area no reference compiler solves (none supports `text`). pdlang bounds
   them with configurable caps and refuses the genuinely unbounded cases (run-time-length messages, run-time `%g`),
   each deferred to a backlog item if a measured patch needs it (ESC14).

## 4. Host-placed blocks (the one extension beyond "one fixed ctx")

OWL testing (`844c83ab:harness/testdata/owl-math/`) showed the single-ctx model is all-or-nothing on tiered memory: a ctx
larger than the fast region lands entirely in slow SDRAM, including hot per-sample state, costing 3-5x on
delay/table-heavy patches. The extension (backlog item "Memory layout: split the ctx into blocks the host can place",
5f589be6) groups ctx state into blocks by access class (hot per-sample first; each large delay line / table its own
block), exports a block table (size, alignment, access estimate), and lets the host place each block. Single-tier
hosts allocate the blocks back-to-back and behave as today. This keeps every property of section 1 (caller-owned, no
globals, no internal allocation) and changes only placement, so output stays bit-exact. It is the mechanism the
ESC14 symbol-pool / text storage would use to live outside the hot ctx.
The design (block model, ABI, code sites, per-patch measurements, build steps): `docs/DESIGN-memory.md`.
