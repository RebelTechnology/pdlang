# pdlang persistent-state ABI

`pdlang_render(out, sr, bs, nblk)` renders ALL blocks in ONE call, with every state
cell an `alloca` in its entry block. A real host (OWL firmware, a wasm AudioWorklet,
a DAW plugin) calls a process function **per block** and owns the state between
calls. This ABI adds that, **additively**: it leaves `pdlang_render`, its subcommands and every
anchor's IR/object byte-identical.

## Entry points (C-callable, every target)

```c
int32_t pdlang_ctx_size(void);                         /* bytes to allocate, a multiple of 16, >= 16: the blocks, then the heap */
void    pdlang_init(void *ctx, double sr);             /* initialise EVERY state cell + k-rate constant */
void    pdlang_process(void *ctx, float *const *out, int32_t n); /* ONE block: out[0] = L, out[1] = R, n floats each */
/* host-placed blocks (DESIGN-memory.md): the block table and the per-block init. In EVERY ctx
   module. pdlang_init(ctx) is a wrapper that fills blocks[i] = ctx + offset_i (the
   back-to-back offsets, block-table order) and gives the C externals heap of pdlang_heap_size() bytes after the
   last block (ctx + pdlang_ctx_size() - pdlang_heap_size()), then calls pdlang_init_blocks, so a single-tier host
   is unchanged: */
int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);  /* the block table; returns the count */
void    pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes); /* blocks[i] = block i's
                                                       base (its size/align/offset from the table); heap: the C externals heap */
uint32_t pdlang_heap_size(void);                       /* the least C externals heap, a multiple of 16; 0 without C externals */
int32_t pdlang_heap_stats(void *ctx, pdlang_heap_stats_t *stats); /* the heap's size, use and failures; 0 without C externals */
void    pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n); /* with audio input */
int32_t pdlang_num_inputs(void);                       /* the adc~ channels; 0 without an adc~ */
int32_t pdlang_ctx_max_sr(void);                       /* Hz the delay lines are sized for; INT32_MAX without one */
/* `receiver` = the receiver's pdlang_param_info index (see "Host message input"; pdlang.h's pdlang_send_message is
   a static inline wrapper over it, no ABI symbol): */
int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);
int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);  /* the host parameters ("Host parameters") */
/* IMPORTED (declared, never defined) only by a patch with a MIDI output object or a user
   `s __hv_<x>out @hv_param`, or an extern parameter send (see "Host output"); `send` = the send's pdlang_param_info
   index: */
void    pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);
/* IMPORTED only by a libpd / pdlang-mode patch with a `print~` (see "`print~`: the `pdlang_host_print_str` import"): */
void    pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);
```

**Every ctx object defines every entry point above**, the twelve of `include/pdlang.h`, in every mode and target and
under `--symbol-prefix`, so a host links any patch with plain declarations and needs no weak fallbacks. An entry
point the patch does not use is a stub:

| Entry point | Without | The stub |
|---|---|---|
| `pdlang_num_inputs` | an `adc~` | returns 0 |
| `pdlang_process_in` | an `adc~` | ignores `in` and calls `pdlang_process(ctx, out, n)` (`in` may be NULL) |
| `pdlang_process` | (a patch WITH an `adc~`) | zeroes `out[0]` and calls `pdlang_process_in` with every `in[c]` = `out[0]`: the patch reads silence (in place is allowed, "The channel buffers"), the output is exactly `pdlang_process_in`'s with zero inputs |
| `pdlang_ctx_max_sr` | a delay line | returns `INT32_MAX` (2147483647): no buffer bounds the rate, every `sr` fits |
| `pdlang_send` | a host receiver | refuses every call (returns 0), queues nothing |
| `pdlang_param_info` | a host parameter, receiver or send | 0 entries: returns 0 for every index, NULL `info` or not, and never writes `info` |
| `pdlang_heap_size` | a C external that allocates | returns 0 (also with C externals whose boxes allocate nothing) |
| `pdlang_heap_stats` | C externals | fills the five fields of `*stats` with 0 and returns 0 |
| `pdlang_init_blocks`' `heap` | C externals | ignores `heap` and `heap_bytes` (NULL and 0 are fine) |

The exception is `-fhost-gui`'s entry points, `pdlang_box_count` and `pdlang_box_info` ("Host GUI table"),
`pdlang_gui_input` and `pdlang_box_click` ("Host GUI input and display"): only an object compiled with the flag
defines them, with no stub elsewhere, so every object built without it is unchanged.

A host that reads `pdlang_num_inputs()` and calls `pdlang_process_in` when it is above 0, else `pdlang_process`, runs
every patch through its real entry point (`tests/host.c`, `tests/tools/pdlang_param_shim.c`); one that always calls
`pdlang_process_in` gets the same output for every patch, one call deeper for a patch without an `adc~`. Each stub is
a few instructions (a call into the real entry point for the process pair, never a second copy of it; unit tests
`process_stub_of_each_kind_matches_the_real_entry_point`, `send_entry_only_with_host_receivers`). Adding them changed
no signature, so they did not raise `PDLANG_CTX_ABI`.

`pdlang_init` is the single-tier wrapper over `pdlang_init_blocks` ("Blocks"): it fills the block array and calls
`pdlang_init_blocks`, a call the compiler never inlines (`noinline` at the call site), so an object holds one copy of
the block init, the exported `pdlang_init_blocks`, and `pdlang_init` stays a few instructions (docs/OWL-PROFILING.md
"pdlang_init calls pdlang_init_blocks").

### The C headers: `include/pdlang.h` and `-emit-header`

The C declarations of the ABI are one fixed file shipped with the compiler, `include/pdlang.h`: the types
(`pdlang_atom`, `pdlang_param_info_t`, `pdlang_block_info_t`, `PDLANG_ACCESS_*`), every entry point an object may define
(unprefixed), every host hook it may call (`pdlang_host_print`, `pdlang_host_print_str`, `pdlang_host_send`) and every
`-fmath=host` import in both widths, inside one `extern "C"` block, and `#define PDLANG_CTX_ABI 3`. It is generated from
the tables of `crates/pdlang-driver/src/driver/header.rs`; the unit test
`the_committed_shared_header_is_the_generated_one` (quick tier) fails when the committed file differs and names the
command that rewrites it (`ci/container.sh run env PDLANG_WRITE_SHARED_HEADER=1 cargo test -p pdlang-driver
shared_header`). A host compiles with `-I <pdlang>/include`.

**The version rule.** `PDLANG_CTX_ABI` is raised on every incompatible change to anything `pdlang.h` declares: a
signature, a struct's layout, a constant's value or meaning. An addition (a new entry point or hook) is compatible and
keeps it. A host written against one version stops a build against another with
`#if PDLANG_CTX_ABI != 3` / `#error ...` / `#endif` (`examples/host-c/main.c` does). There is no run-time version
function. The versions:

- **2** changed `pdlang_host_send` (the send's descriptor index and `pdlang_atom`s, "Host output"), added
  the type-5 descriptor entries ("Host parameters") and removed the hash-addressed `pdlang_send_message` from the ABI
  (`pdlang_send` by index is the host input; `pdlang.h` defines a `static inline` `pdlang_send_message` over it that takes
  the index, "Host message input"). Version 2 was not released, so these steps shared one number.
- **3** removes hvcc's hash of the name from `pdlang_param_info_t` (the struct is one field shorter: `name`, then
  `type`): an entry's identity is its index, which a host finds by name once after `pdlang_init` ("Host message
  input"), and the C externals heap becomes the host's: `pdlang_init_blocks` takes it (`heap`, `heap_bytes`),
  `pdlang_heap_size` and `pdlang_heap_stats` (with `pdlang_heap_stats_t`) are new entry points of every object, and
  `pdlang_ctx_size` counts the heap `pdlang_init` places after the last block ("C externals as units"). Version 3 is
  not released yet, so both changes share its number.

**The per-patch header.** `-emit-header` writes the header of one object, which `#include "pdlang.h"`s and adds only what
differs per patch: the target check (`PDLANG_TARGET_TRIPLE`, docs/CLI.md `-emit-header`), the block table's sizes
(`PDLANG_BLOCKS_ABI`, `PDLANG_NUM_BLOCKS`, `PDLANG_BLOCK_<i>_SIZE`, and the heap's `PDLANG_HEAP_SIZE`, a ctx module only,
"Blocks" below), the C externals block (the `pdlang_ext_*` imports and `<class>_setup` functions: only a patch with
externals links that library, so they stay per patch), and under `--symbol-prefix=<id>` the declarations of the
`<id>pdlang_*` entry points the object defines (all twelve). A comment lists the entry points the object defines (the
same twelve for every patch), the hooks the
host must define and the maths imports it calls, read from the module. A host includes the object's header and
declares no `pdlang_*` function itself, so a changed signature or struct is a compile error in the host rather than a
silent mismatch at the link. A per-patch header named `pdlang.h` would
include itself instead of the shared one: the driver refuses it (`cannot write the header '<path>': it has the name of
the shared header it includes; name it with '-emit-header=<file>'`). A C++ host defines its hooks in an
`extern "C"` block, where a definition that does not match `pdlang.h` is a compile error, not an overload
(`examples/host-c/abi_check.c` defines every hook so, and `build.sh` compiles it as C and as C++).

### The channel buffers

The process entry points take one buffer pointer per channel, as hvcc's `process(float **in, float **out, int n)`
does, so a host passes its own channel buffers and copies nothing:

```c
void pdlang_process(void *ctx, float *const *out, int32_t n);
void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);  /* "Audio input" */
```

- `out[0]` is the left channel's buffer and `out[1]` the right's, each `n` floats; the module writes every sample
  of both. `in[c]` is input channel `c + 1`'s buffer of `n` floats, for `c < pdlang_num_inputs()`.
- Every patch exports both. A patch with an `adc~` (`pdlang_num_inputs() > 0`) is compiled into
  `pdlang_process_in`, and its `pdlang_process` runs that on silence; every other patch is compiled into
  `pdlang_process`, and its `pdlang_process_in` ignores `in` ("Entry points", the stubs).
- **In place is allowed:** `in[c]` may be the same pointer as any `out[k]` (an OWL host passes its AudioBuffer's
  channels as both). The module reads every input of sample `i` before it writes any output of sample `i` ("When
  it is read" under "Audio input"; unit test `adc_in_place_host_is_safe`, with `in[0] == out[0]` and
  `in[1] == out[1]`).
- Otherwise the buffers must not overlap: `out[0] != out[1]`, no input buffer overlaps another input or an output
  except by being the same pointer, and no channel buffer overlaps the ctx or a host-placed block. The compiled
  code relies on this ("Aliasing" below).
- The module loads the channel pointers once per call, at entry, never per sample (unit test
  `channel_pointers_load_in_the_entry_block_only`); the arrays need only live for the call.
- The render ABI (`pdlang_render(out, ...)`, one planar buffer) is unchanged.
- **A clean break:** the earlier planar entry points (`pdlang_process(ctx, float *out, n)` with L in `out[0..n)`
  and R in `out[n..2n)`, and the planar `in`) are gone, with no compatibility wrapper. A host of a planar buffer
  passes its two halves: `float *ch[2] = {buf, buf + n}; pdlang_process(ctx, ch, n);`.

### Aliasing

During one `pdlang_process` / `pdlang_process_in` call the module assumes, and LLVM optimises on, these facts; a
host that breaks one gets undefined behaviour (in practice: state or audio read stale from a register):

- **The ctx, each host-placed block and the channel buffers are disjoint.** No two blocks overlap (block 0 is the
  `ctx` the call is given; `pdlang_init`'s back-to-back placement satisfies this), no channel buffer overlaps a
  block, and the `in` / `out` pointer arrays overlap no block. `in[c]` and `out[k]` may still be the same buffer
  (in place, above): the module never assumes an input and an output apart.
- **Nothing else touches them during the call.** A host callback the module calls from inside the process function
  (`pdlang_host_print`, `pdlang_host_print_str`, `pdlang_host_send`, `-fmath=host`'s maths imports) reads or writes
  neither the ctx, a block nor a channel buffer; it may keep and compare the `ctx` pointer it is given (the instance
  handle) but not dereference it, and it must not call back into the module (`pdlang_send` is called
  between process calls). No other thread touches them either (the ABI is not thread-safe per instance). The one
  other party is the C externals runtime: inside `pdlang_ext_perform` it reads and writes a C external unit's
  signal vectors, which are ctx words, through the pointers `pdlang_ext_dsp` gave it, none of them based on the
  `ctx` the call is given; those vectors may alias each other, since an output may re-inhabit the vector of an
  input Pd frees at that box.

How the module says it (`mark_process_aliasing`, `crates/pdlang-codegen/src/lower/abi.rs`): the `ctx` parameter is
`noalias` (memory reached through a pointer based on `ctx` is reached through no other pointer during the call; a
block base and a channel pointer are loaded from memory, so they are not based on `ctx`), and the process
function's loads and stores carry scoped alias metadata in one domain per function: a scope per block and one for
the audio buffers, each access with its own scope as `!alias.scope` and every other as `!noalias`. An access whose
address may come from anything else (a pointer loaded from state, a global) is left untagged. The effect is code
motion only, never a value: a filter's state, a delay line's write and read indices and an oscillator's phase stay
in registers across the samples of a call, loaded before the sample loop and stored after it, instead of being
reloaded after every output store (unit tests `lop_state_stays_out_of_the_sample_loop`,
`block_resident_delay_keeps_only_its_buffer_access_in_the_loop`, `inputs_and_outputs_share_the_audio_scope`,
`optimised_in_place_run_matches_separate_buffers`). In the pd modes a `tabwrite~`'s staged writes (the 64 indices
and 64 values of its slot, addressed by the sample's place in the tick) have one more scope, `staged`, apart from
every block's, the slot's own included: the code that forms a staged word's address records its loads and stores
(`eval/tabsig.rs` `take_staged`), rather than the pass inferring it from the address. It is sound because no
other scoped access reaches a staged word: the slot's other accesses are its phase and tick words, at constant
words, and its points, at an index the readers clamp to the table and the commit takes from a staged index in
`0..n`; the commit's `memset` back to -1 is a call and carries no scope. So the sample clock and the writer's phase
stay in registers across a recording run (unit test `tabwrite_staged_writes_have_their_own_scope`); hvcc mode's
writer stages nothing and gets no such scope. Not covered: two other pieces of state in one block, when one of them
is an array indexed at run time (a `block~` region's ring, a table), still may alias each other, as does state the
inlined control queue touches; the render ABI carries none of this. The externals runtime's accesses are
declared by a capture: before each `pdlang_ext_perform` call the module stores the `ctx` pointer to a volatile
alloca (`ext.ctx_esc`, `crates/pdlang-codegen/src/lower/unit/ext.rs` `emit_perform`), so LLVM treats the call as
reading and writing any ctx word and forwards no value stored into an input past it to a read of the output that
re-inhabits that input.

Emitted by `pdlang render-emit-ctx | render-emit-ctx-wasm | render-emit-ctx-arm
<file.pd> <out.o> [out.ll] [--noise-seed s1[,s2..]]` (`main.rs`) via
`lower::build_ctx_module_from_graph_seeded`. The accepted graphs, the hard errors and
their messages are exactly `render-emit-mul`'s (same `build_graph_module` front half).
`--noise-seed` has the same meaning: hvcc's per-build `cRandom_init` seeds, baked
into `pdlang_init` at compile time.

## Symbol prefix (`--symbol-prefix=<id>`)

By default the entry points above have exactly these names, the same in every object. The driver's
`--symbol-prefix=<id>` prepends `<id>` to the names of the entry points the object **defines** — the
render ABI's `pdlang_render`, and the ctx ABI's `pdlang_ctx_size`, `pdlang_ctx_max_sr`,
`pdlang_init`, `pdlang_init_blocks`, `pdlang_heap_size`, `pdlang_heap_stats`, `pdlang_num_inputs`, `pdlang_process`,
`pdlang_process_in`, `pdlang_send`, `pdlang_param_info`, `pdlang_block_info` (pdlang.h's `pdlang_send_message` wrapper calls the
unprefixed `pdlang_send`, so a prefixed object's host calls `<id>pdlang_send` itself) — so two patches compiled with
different prefixes (`a_`, `b_`) link into one binary without colliding on `pdlang_init` /
`pdlang_process` / etc. (`a_pdlang_init`, `b_pdlang_init`, ...). The default is empty: the names are
unchanged, so a default build's object and header are bit-identical to a build without the flag.

The host-**defined** hooks `pdlang_host_print`, `pdlang_host_print_str` and `pdlang_host_send` are **never** prefixed, and
neither are `-fmath=host`'s maths imports (`pdlang_expf`, ...): the host provides them, so coexisting
patches share one definition of each. (Per-patch hooks — a prefix on the hooks too, with the host
defining one per patch — are a possible later addition; today the flag draws the line at what the
module defines.) `<id>` must be a C identifier prefix (letters, digits, underscore; not a leading
digit). `-emit-header` declares the prefixed entry points in the object's header and lists the hooks
under their base names (`pdlang.h` declares the hooks and the unprefixed entry points), so the header
always matches the object it describes.

## Host block multiple (`--host-block-multiple=<K>`)

A host may promise that every `pdlang_process` / `pdlang_process_in` call's `n` is a multiple of `K`, one of 1, 2, 4,
8, 16, 32 and 64 (the driver's and the render commands' `--host-block-multiple=<K>`; 1, the default, promises
nothing and builds the object a build without the flag writes, byte for byte). The object then runs each call over
`n & -K` frames: each exported process entry computes `%n.k = and i32 %n, -K`, returns when it is 0 and otherwise calls
the patch's process body, now `<entry>.hbm` (internal, inlined at `-O1` and above), with it, and the body masks its
`n` again, so every loop over the call's frames has a
trip count LLVM knows to be a multiple of `K`: a loop unrolled by a count that divides `K` needs no remainder code
(on thumbv7em, where the sample loops are unrolled, the object is smaller: BENCH.md "Host block multiple"). A host
that keeps the promise gets the output of a build without it, sample for sample.

A call that breaks the promise is still memory-safe: it is exactly a call of `n & -K` frames (the largest multiple of
`K` not above `n`). It reads and writes the first `n & -K` frames of each channel buffer, leaves the frames after
them unwritten (they keep what the host put there), and the patch's state, its sample clock and the ticks it runs
advance by `n & -K` frames only: the next call goes on from there, as if the host had passed `n & -K`. A call with
`0 < n < K` returns at once: it writes nothing and changes no state (an `adc~` patch's `pdlang_process` zeroes only
the `n & -K` frames it runs). `n <= 0` is undefined, as without the flag (rule 4 below). The render ABI's
`pdlang_render` ignores the flag. A unit patch's staging (`unit_stage_*`, "Calls of any length") still takes a call
of any multiple of `K` below 64: for `K` < 64 it is unchanged. The unit tests `compile::hostmult_tests` run both
contracts on the JIT in every mode.

## Lifetime rules (host contract)

1. **The host allocates, aligns and frees the ctx.** Allocate `pdlang_ctx_size()`
   bytes with 16-byte alignment (e.g. `aligned_alloc(16, pdlang_ctx_size())`; the
   size is always a whole number of 16-byte units, so C11 `aligned_alloc` is valid).
   pdlang never allocates and uses no globals: the ctx module defines no global
   variables (unit test `ctx_instances_independent_and_reinit_resets`); its constants
   (strings, the counts of a patch with C externals) never change. A patch with C
   externals keeps its runtime state in the ctx too (its `externals` block); the
   externals runtime, a library linked beside the object, holds what every ctx of the
   process shares: the classes' setup pool, the builtin symbols, the print hooks the host
   sets per ctx (16 at most, keyed by the ctx's address) and the pointer to the state of
   the call running ("C externals as units").
2. **`pdlang_init` before the first `pdlang_process`.** The ctx contents before init
   are irrelevant (the shims pre-fill it with `0xA5` garbage to prove it).
3. **`sr` is fixed per init.** Every k-rate constant (osc~/phasor~ increment, lop~
   k/b, hip~ b/g, bp~ b0/a1/a2) is computed once from `sr` in `pdlang_init`
   (biquad~'s coefficients do not depend on `sr`: they are literals). To change
   the sample rate, call `pdlang_init` again: this also RESETS all state (phases,
   filter memories, noise~ LCG, s~/r~ vars) to the patch's initial state.
4. **`n >= 1`.** Any block size, and it may vary call to call: the output is
   bit-identical to `pdlang_render` for every partition of the same sample stream
   (evidence (b)). `n` is zero-extended (as `pdlang_render`'s `bs`), so `n <= 0` is
   undefined. `out[0]` and `out[1]` must each hold `n` floats ("The channel buffers"). Under
   `--host-block-multiple=<K>` a call runs `n & -K` frames ("Host block multiple").
   In libpd mode (`-fcompat=libpd`) a patch whose control plan has a
   libpd run-time queue or a libpd static tick schedule (and no timed plan) runs a block loop: control is delivered
   only at the absolute tick starts 0, 64, 128, ... counted from `pdlang_init` (the ctx's sample clock, not the start
   of a call), and the samples of a tick run with the message-written values loaded once. A call of any length
   `n` still works and gives the same output for every partition: a call that starts or ends inside a tick runs
   that tick's remaining or first samples and delivers nothing until the next absolute tick start. A host whose calls
   are multiples of 64 (OWL) never splits a tick. hvcc mode, and every other libpd-mode plan, keep the
   per-sample loop and its contract.
   pdlang mode (the default) runs per block too, for a plan with a sample-clock
   run-time queue or a sample-clock static schedule (and no timed plan): the patch's own messages at the absolute
   tick starts, a host message (`pdlang_send`) at its own sample, so a tick's samples run in at most a few
   runs, split where a waiting host message is due. The output is the per-sample loop's, bit for bit, for every
   partition: a call of any length works, and `delay_ms` keeps its meaning (offset k of the next buffer). A timed
   plan keeps the per-sample loop.
5. **Not thread-safe per ctx.** Distinct ctxs are fully independent (any number,
   any interleaving, any threads); one ctx must not be used by two calls at once.
   Ctxs with C externals (of one patch or several, prefixed or not) are independent
   the same way, one call at a time per ctx: each runtime call is given its ctx's
   `externals` block and makes it the current state for the call. That pointer is
   thread-local in the native runtime, so two such ctxs may run on two threads at once;
   the wasm32 and Cortex-M runtimes keep one plain pointer (one thread). Their
   `pdlang_init` and `pdlang_ext_set_print` calls must not run at once on two threads
   (nor while another ctx runs): the classes' setups run in `pdlang_init`, and the setup
   pool, the classes' own statics and the print hook table (16 ctxs) are the process's.
   A class whose method keeps a run-time value in a static (cyclone's `scale`) shares
   it between threads (docs/DESIGN-extrt-host.md "Threads and many ctxs, measured").

## Ctx layout (pdlang-private; hosts must not read or write it)

A flat array of 4-byte slots (every cell pdlang emits today is an `f32` or `i32`),
slot `k` at byte offset `4*k`, addressed in IR as
`bitcast (getelementptr inbounds i8, i8* %ctx, i32 4k) to T*`. Slots are assigned by
the ONE state allocator (`StateAlloc::alloc`, lower/rt.rs) in the order the
`pdlang_render` path allocates its allocas, then the k-rate constants.

**Blocks** (docs/DESIGN-memory.md 2.1, 2.2). The ctx is a sequence of blocks laid out back to back. A slot of 256 words
(1 KB) or more is a block of its own; every smaller slot is in the **hot block** (block 0), which comes first, at the
next 4-byte word, in the order below. The exceptions: `q_state` (4r) stays in the hot block whatever its size, except
that a run-time table (a table a control `tabwrite` / `array set` writes, `QueuePlan::mtabs`) of 256 points or more
leaves its state cells for a block of its own, `mtab_<name>` (its base-pointer word the last two words of `q_state`,
below), and a
written table's slot (`pdtabwI_st`, `TABW_BUF` = 130 header words then its n points) with n >= 256 is split, the header
a hot slot and the points the block `pdtabwI_st_pts` (with n < 256 it stays one hot slot). Every other block follows
the hot block in allocation order, each at the next 16-byte boundary and a multiple of 16 bytes; `pdlang_ctx_size()`
is the end of the last block (at least 16). So the slot orders below are the hot block's, with each large slot (a
delay ring `delT_buf`, a `pdfexprI_st` of 256 words or more, a large control table `tabT_buf`, ...) moved after it. A
module with no such slot has the single hot block, the layout below unchanged.

**Host-placed blocks (DESIGN-memory.md 2.3, 3.1, 3.2).** A tiered host may place each block where it
wants. `pdlang_block_info(index, info)` reports the block table (`info == NULL` returns the count, an out-of-range
index leaves `info` untouched, as `pdlang_param_info`): per block `{const char *name; uint32_t size; uint32_t align;
int32_t access; uint32_t per_sample; uint32_t offset}`, with `align` 16, `access` `PDLANG_ACCESS_SAMPLE` (0) or
`PDLANG_ACCESS_CONTROL` (1: a run-time table's block that no signal reader reads, touched per message only, `per_sample`
0; a run-time table a `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` reads is SAMPLE), its `name` `table <name>`
for a run-time table, `per_sample` an estimate used only to rank blocks, and `offset` the block's byte
offset in the back-to-back layout `pdlang_init(ctx)` uses. Block 0 is the hot block; every other block follows by
descending `per_sample`, ties smallest-first (the block number is its `blocks[i]` index, a stated contract). The host
allocates each block (its `size`, 16-aligned) and calls `pdlang_init_blocks(blocks, sr, heap, heap_bytes)` with `blocks[i]`
block `i`'s base and the C externals heap (NULL and 0 for a patch without C externals), then `pdlang_process(blocks[0], out, n)` (`blocks[0]` is the hot block, the pointer every other entry point
takes). Each non-hot block's base is kept in a **base-pointer word** in the hot block (two 4-byte words, a pointer on
every target, `align 4`): `pdlang_init_blocks` stores `blocks[i]` there and initialises the block through it, and
`pdlang_process` / `pdlang_send` / the queue functions load it once and address the block from it. A single-tier
host keeps calling `pdlang_ctx_size` / `pdlang_init(ctx)`: `pdlang_init` fills a stack array `blocks[i] = ctx +
offset_i` and calls `pdlang_init_blocks` with the heap's minimum after the last block, so the output is bit-identical
to a flat ctx. The block API is in EVERY ctx
module, so a module with one block exports it with a one-entry table. Lifetime rules 1-5 hold per block
(the host owns and frees each; the 0xA5 garbage rule holds per block).

| order | slots | type | per |
|---|---|---|---|
| 1 | `phase_l`, `phase_r`, `phaseN` | i32 | osc~ / phasor~ (first-encounter order) |
| 2 | `lopI_ym` / `hipI_ym`, `hipI_x1` / `bpI_xm1`, `_xm2`, `_ym1`, `_ym2` | f32 | lop~ / hip~ / bp~ (intern order) |
| 2 (cont.) | `rpoleI_ym` / `rzeroI_x1`; `biquadI_xm1`, `_xm2`, `_ym1`, `_ym2` / `cpoleI_ymr`, `cpoleI_ymi` / `czeroI_xa`, `czeroI_xb` / `czrevI_xa`, `czrevI_xb` | f32 | rpole~ / rzero~ / rzero_rev~; biquad~ / cpole~ / czero~ / czero_rev~ — same filter table, same intern order |
| 3 | `noiseI_x` | i32 | noise~ (LCG state, folded seed) |
| 2 (cont.) | `sampholdI_x1`, `sampholdI_s` | f32 | samphold~ — same filter table, same intern order |
| 4 | `srvarI` | f32 | delayed s~/r~ (or throw~/catch~) one-sample var |
| 5 | `oscI_inc` | i32 | osc~ / phasor~ increment |
| 6 | `filtI_k`? `filtI_b` `filtI_g`? `filtI_b0`? `filtI_a2`? | f32 | lop~ (k, b) / hip~ (b, g) / bp~ (a1 as `b`, b0, a2) |

**Delay lines.** Only in a patch with a reached `delread~`, these
slots follow group 4 (s~/r~ vars) and precede group 5, and one k-rate slot follows group 6:

| order | slots | type | per |
|---|---|---|---|
| 4b | `delT_w` | i32 | write head, per used `delwrite~` table (first-use order) |
| 4c | `delrJ_r` | i32 | read head, per used `delread~` (first-encounter order) |
| 4d | `delT_buf` | f32 × (cap + 1) | ring buffer, ONE slot of `cap + 1` words per table |
| 7 | `delT_size` | i32 | the table size for the init `sr` |

`cap` = the table size at the compile-time max sample rate (below); the `+ 1` word is
hvcc's `HV_N_SIMD` mirror slot (`allocated = size + HV_N_SIMD`), reserved and never read
by a fixed-delay read. Example: verbatim `test-delwrite.pd` at the native default max
96 kHz = noise (1) + w + r + size (3) + 5630 + 1 words = 22 540 B → `pdlang_ctx_size()`
= **22 544**; at `--max-sample-rate=48000` (the thumbv7em default): 2815 + 1 + 4 words
→ **11 280**.

## Blocks: `pdlang_block_info`, `pdlang_init_blocks` and the header defines

Every ctx module (every target) exports the block API; the render ABI (`pdlang_render`) has none. A host that wants one flat
allocation ignores it and keeps `pdlang_ctx_size()` / `pdlang_init(ctx, sr)`.

**The block table.** `int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info)` returns the number of blocks and, for
an `index` in range and `info != NULL`, fills one entry; `info == NULL` returns only the count, and an index out of range leaves
`info` untouched. The entry:

| field | meaning |
|---|---|
| `name` | for tools: `hot`, `table <name>`, `delwrite~ <slot>`, `externals` (the C externals runtime's state, "C externals as units"), ... (a module constant) |
| `size` | bytes, a multiple of 16 |
| `align` | bytes, 16 |
| `access` | `PDLANG_ACCESS_SAMPLE` (0): touched every sample; `PDLANG_ACCESS_CONTROL` (1): touched per message or tick only |
| `per_sample` | estimated 4-byte accesses per sample, a rank between blocks and not a contract; 0 for CONTROL |
| `offset` | the block's byte offset in the back-to-back layout `pdlang_init(ctx)` uses |

Block 0 is the hot block. The other blocks follow by descending `per_sample`, ties smallest first; the block number is the
index into the `blocks` array of `pdlang_init_blocks`.

**Allocation order.** A host that places blocks in different memories allocates the hot block first, then the CONTROL blocks,
then the SAMPLE blocks smallest first. Each block is `size` bytes at `align` alignment (16), owned and freed by the host; its
contents before init are irrelevant.

**Init.** `void pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes)` takes `blocks[i]` as
block `i`'s base and `heap`, `heap_bytes` bytes at an address 16 divides, as the C externals heap ("C externals as units":
at least `pdlang_heap_size()`; a patch without C externals ignores both, NULL and 0 are fine). Every other entry point takes
the hot block, `blocks[0]`, as its `ctx`. `pdlang_init(ctx, sr)` is the same call with `blocks[i] = (char *)ctx + offset_i`
and a heap of `pdlang_heap_size()` bytes at `(char *)ctx + pdlang_ctx_size() - pdlang_heap_size()`, after the last block,
so a ctx that is one allocation of `pdlang_ctx_size()` bytes and blocks placed separately render the same samples bit for
bit (`examples/check_example.py` renders the example both ways and compares; `make -C tests extlib` a patch with C
externals, its heap placed apart).

**The header.** `-emit-header` writes, for a ctx module, `#define PDLANG_BLOCKS_ABI 2`, `#define PDLANG_NUM_BLOCKS <n>`,
`#define PDLANG_BLOCK_<i>_SIZE <bytes>` for `i` in `0..n-1` (the values `pdlang_block_info` returns for `size`) and
`#define PDLANG_HEAP_SIZE <bytes>` (`pdlang_heap_size()`), for a host that allocates statically (firmware without a call
to size at run time). A header of the render ABI defines none of them. They are per patch, so they are in the object's
header, not in `pdlang.h` (which declares the block table's type and the functions for every object).

**Versioning.** A host tests `PDLANG_BLOCKS_ABI` in the object's header (`#ifdef`, and its value) for the compile-time
sizes; a revision of the block API raises its value: 2 is `pdlang_init_blocks` with the heap and `PDLANG_HEAP_SIZE`. The version of the whole ABI is `PDLANG_CTX_ABI` in `pdlang.h` ("The C headers" above). There is no
run-time version function.

## Delay lines and the compile-time max sample rate

```c
int32_t pdlang_ctx_max_sr(void);   /* Hz; INT32_MAX in a module without a delwrite~/delread~ */
```

Every ctx module defines it; in one without delay lines no buffer is sized by the rate, so it returns `INT32_MAX`
(2147483647) and a host's `sr <= pdlang_ctx_max_sr()` check passes for every rate.

A `delwrite~ T <ms>` table holds `size(sr) = ceil(f32(f32(f32(sr) / 1000) * ms))`
samples (hvcc's float32 init chain, `docs/DESIGN-delay.md` §1), which grows with `sr`
while `pdlang_ctx_size(void)` has no `sr`. So the capacity is fixed at compile time:
`cap = size(max_sr)`, with `max_sr` set by the driver's `--max-sample-rate=<hz>`
(docs/CLI.md), which the `render-emit-*` subcommands take too (defaults: **96000** for
native and wasm32, **48000** for thumbv7em). The same rate sizes each C external's heap
(docs/DESIGN-externals.md) and, in pdlang mode, bounds which `osc~` boxes run the 1-word
kernel (docs/DESIGN-compat.md `osc-1word`). `size` is
monotone in `sr` (every f32 op is), so every `sr <= pdlang_ctx_max_sr()` fits and gives
hvcc's exact table and delays. `pdlang_ctx_size()` keeps its signature and includes the
buffers at `max_sr`; it is still a whole number of 16-byte units.

**`sr > pdlang_ctx_max_sr()` (defined, never out of bounds).** `pdlang_init` clamps the
table to its capacity: `size = min(max(ceilf(n), 1), cap)` and each reader's
`h = min(max(D, 1), size)` (so `0 <= r0 = size - h < size`); every head stays in
`[0, size)` and every buffer access is inside the ctx. The output is then NOT hvcc's:
delays are shortened to fit (`trunc(D) >= size` gives a read head equal to the write
head). The same clamps make a non-finite, zero or negative `sr` safe (size 1 or `cap`).
For every `sr <= max_sr` the clamps are the identity. Hosts that need a higher rate
recompile with a larger `--max-sample-rate` (a runtime-sized ctx is not
implemented). Unit test: `delay_sr_above_max_is_clamped_in_bounds` (guard bytes after
`pdlang_ctx_size()` untouched for sr 96000 > 48000, 1e9, ±inf, NaN, 0, −48000).

The render ABI (`pdlang_render`) uses the same `cap`: its buffer is an internal
zero-initialised module global (`@pdlang_delT_buf`, `[cap + 1 x float]`, re-zeroed at
every call) — not a stack array (up to `4·cap` bytes would not fit a wasm32 or
Cortex-M stack). So a render module with a delay line is not re-entrant; ctx modules
still define no globals. Modules without delay lines have no delay slot, global, symbol or
`memset`.

**`biquad~`, `cpole~`, `czero~`, `czero_rev~`.** These four filters add only zero-initialised state cells to
group 2 (one filter-table entry each, so `I` is the shared filter index):
`biquad~` = hvcc `SignalBiquad_k` NONE (`xm1 xm2 ym1 ym2`), `cpole~` = `SignalCPole`
NONE (`ymr ymi`), `czero~` / `czero_rev~` = two `SignalDel1` (`x` of the real input a,
then of the imaginary input b). They add NO group-6 slot: `biquad~`'s five
coefficients come from its creation args (b0 = `$3`, b1 = `$4`, b2 = `$5`,
a1 = `$1 * -1`, a2 = `$2 * -1`) and are compile-time f32 literals in
`pdlang_process`, exactly as in `pdlang_render`; the complex filters' coefficients are
per-sample signals. Every patch without these objects keeps its layout and bytes.

**`samphold~`, `throw~` / `catch~`.** `samphold~` adds two zero-initialised group-2 cells (one
filter-table entry, `I` = the shared filter index): `x1` = the control's hvcc `SignalDel1`
`x` (`sDel1_init` 0.0f), then `s` = `SignalSamphold::s` (`sSamphold_init` 0.0f). No
group-6 slot. `throw~`/`catch~` reuse the group-4 `srvarI` cell, one per throw~ whose
read is DELAYED (a catch~ inside an earlier-scheduled throw's input chain), in
first-encounter order, exactly like a delayed s~/r~; a current-sample catch~ (alias
or sum) has no state. `mtof~` / `dbtopow~` / `dbtorms~` are stateless. Every patch
without these objects keeps its layout and bytes.

**The static loadbang event schedule** (`crates/pdlang-control/src/control/`,
`docs/DESIGN-control.md` §8). Only in a patch with control (a `msg` / `loadbang` / `t` /
`del` / `bng` / `line~`, or an edge into a `phasor~`), the state cells (4e-4j) follow
the delay-line cells (4d) and precede group 5, and the k-rate slots (8, 9) follow group 7
(a patch without control has none of them, so its layout is unchanged):

| order | slots | type | per |
|---|---|---|---|
| 4e | `ctl_now` | i32 | absolute sample counter (wraps at 2^32 like hvcc's timestamps) |
| 4f | `ctl_ev` | i32 | next undelivered dispatch rank |
| 4g | `ctl_sts` | i32 × D | per rank: the dispatch timestamp (only if D > 0 scheduled `del` bangs) |
| 4h | `ctl_ord` | i32 × D | per rank: the dispatch index |
| 4i | `lineI_n`, `lineI_x`, `lineI_m`, `lineI_t` | i32, f32 ×3 | per `line~` (file order), hvcc `SignalLine` NONE |
| 4j | `kphI_inc` | i32 | per message-driven `phasor~`: the mutable increment (init = its arg's) |
| 8 | `phs_f2sc` | f32 | `(float)(2^32/sr)`, once, if a signal-rate `phasor~` (`__phasor~f`) exists |
| 9 | `ctl_kK` | i32 | per sr-dependent op: a `line~` ramp's `(int) ms2samples(ms)`, a `phasor~` frequency's `(int32)(f * 2^32/sr)` |

A signal-rate `phasor~` uses its group-1 phase slot (and an unused group-5 `inc`). The
message-driven `phasor~`'s phase is its group-1 slot. `pdlang_init` computes every
timestamp `ts = ts(parent) + (u32)(fmaxf(0, ms) * sr / 1000.0)` (f64, then u32 wrap
add), orders the dispatches as hvcc's message queue does (by ts, then the parent's
dispatch rank, then insertion order — an unrolled O(D²) selection, D ≤ 64), stores
`ctl_sts` / `ctl_ord`, and applies the loadbang instant (ts 0). `pdlang_process` per
sample: deliver every rank with `ctl_sts[ev] <= now` (a `switch` on `ctl_ord[ev]`),
then the `line~` / message-`phasor~` kernels, the signal graph, `now += 1`. All of it
lives in ctx, so any host block partition renders the same samples (proven with
`PDLANG_CTX_PARTITION=1,7,64,480,13`). No f64 in
`pdlang_process` (ARM: soft-double calls only in `pdlang_init`). The render ABI keeps
the same cells as `entry` allocas (`ctl_sts` / `ctl_ord` as `[D x i32]`). Examples:
verbatim test-line.pd = now, ev, 2+2 table words, 4 line~ cells, 2 ramp lengths = 12
slots = **48** bytes; test-phasor-signal.pd / test-phasor-control.pd = **48**; probe
p2 (depth-2 chain) and p6 = **64**.

**Message-driven `sig~` / `osc~`** (`docs/DESIGN-control.md` §9).
Only in a control patch that has a `sig~` or `osc~` receiving a schedule message, two
cell groups are appended right after 4j (so a control patch without them keeps the layout above):

| order | slots | type | per |
|---|---|---|---|
| 4k | `koscI_inc` | i32 | per message-driven `osc~` (file order, reached): the mutable increment of its inner `__phasor_k~f` (init = its arg's, exactly as the constant osc~); the phase is its group-1 slot |
| 4l | `ksigI_v` | f32 | per message-driven `sig~` (file order): `__var~f`'s value `v` (init = the creation arg, default 0) |

An osc~ frequency message reuses group 9 (`ctl_kK` = `(int32)(f * 2^32/sr)`); a phase
message is a literal u32 store into the group-1 phase slot; a sig~ message is a literal
f32 store. Per sample both groups are read after the due dispatches (osc~ = the
unchanged osc~ kernel with the cell's increment; sig~ = a load). The render ABI holds
the same cells as `entry` allocas.

**The timed print-event table** (`control::TimedPlan`, docs/DESIGN-control-runtime.md section 13).
Only in a control patch the TIMED path lowers (a `del` / `pipe` / `timer` dispatch reaching `print`), these cells follow
4l:

| order | slots | type | per |
|---|---|---|---|
| 4m | `tev_next` | i32 | next undelivered event |
| 4n | `tev_n` | i32 | events in the leaf `pdlang_init` chose for the run-time sr |
| 4o | `tev_ts` | i32 x cap | per event: its delivery sample (u32 samples; hvcc mode: its message timestamp; libpd / pdlang mode: the first sample of the 64-sample tick that holds its Pd time) |
| 4p | `tev_tpl` | i32 x cap | per event: its print template (label + atoms in rodata) |
| 4q | `tev_f` | f32 x cap*nf | per event: its `timer` values (only if some template has one; nf = the most per template) |

`cap` = the largest leaf. `pdlang_init` computes each distinct `(hv_uint32_t)(fmaxf(0,ms)*sr/1000.0)` term once (f64, then
`fptoui`), walks the plan's decision tree (`icmp ule` of u32 sums), and stores the chosen leaf; a `timer` value is
`((float) now - (float) start) / ((float) sr / 1000)`, f32 (`select` on `k != 0`, hvcc's `[/]`). It prints NOTHING.
`pdlang_process`, per sample before the sample, delivers every event with `ts <= now` in table order through
`pdlang_host_print(ctx, label, ts, atoms, n)` with the event's own `ts`; a template with a `timer` atom fills an entry-block
`pdlang_atom` array first. Delivery is per sample in ctx, so any host partition gives the same calls, and an event whose
`ts` is never reached is never printed (unit test `process_time_delivery_and_horizon`). The render ABI holds the same
cells as `entry` allocas and passes a NULL ctx. Example: test-pipe.pd = now, ev + 2 + 3 + 3 = 10 slots = **48** bytes.

**The pd modes' delivery sample.** Under `-fcompat=libpd` / `pdlang` (`TEvent::pd` set)
`pdlang_init` stores in 4o, instead of hvcc's sample, the first sample `64 k` of the tick `k` that holds the event's Pd
time `s` (Pd's tick rule: everything a patch schedules runs at the start of its tick, `m_sched.c` `sched_tick`). libpd
mode: the tick with `A_k <= s < A_(k+1)`, Pd's f64 tick ends (`A_(k+1) = A_k + TPT`, TPT the binary32 tick of
`control::pd_tpt`), counted at init by the internal function `pdlang_tev_pd_tick` (`control::pd_effect`). pdlang mode
(`sample-clock`): the tick holding `s * 2^16` units on the sample clock's tick (`control::SClockTick::holding`, as the
static schedule's ranks). The delivery test `ts <= now`, the event order, the decision tree, the `timer` values and
the print stamps (`tev_pts`, rule P) are hvcc mode's, and so is the layout (no cell added). The deferred events (4qa-4qe) keep their delivery rule.

**The deferred (`list store` `send`) events** (`control::TimedPlan::deferred`, DESIGN-control-runtime
section 20). Only in a timed plan whose simulation made a `list store` `send` reach a `receive` -> `print`, these cells
follow 4q (allocated after 4q, before the decision tree's stores; every other plan has an EMPTY `deferred` and none of
these cells):

| order | slots | type | per |
|---|---|---|---|
| 4qa | `tdv_next` | i32 | next undelivered deferred event |
| 4qb | `tdv_n` | i32 | deferred events in the chosen leaf |
| 4qc | `tdv_ts` | i32 x dcap | per event: the SEND timestamp (u32 samples) |
| 4qd | `tdv_tpl` | i32 x dcap | per event: its print template (shared with 4p) |
| 4qe | `tdv_prev` | i32 | the first sample of the previous block (0 at init) |

`dcap` = the largest leaf's deferred count (>= 1). `pdlang_init` stores the chosen leaf's deferred events with 4m-4q.
At the FIRST sample of every block (`i == 0` of a `pdlang_process` call; of a render block in the render ABI), before
that sample's 4m-4q delivery, `pdlang_process` prints every deferred event with `ts < now` in table order with
`pdlang_host_print(ctx, label, prev, atoms, n)`, then sets `prev = now` (hvcc: the send went into the input queue
stamped `blockStartTimestamp`, drained at the start of the next `process()`). **These calls depend on the host's
block partition, exactly as hvcc's do** (unit test `deferred_list_store_send_delivery`: blocks of 1024, 1000, and
7 / 1500 samples); an event sent in the last processed block is never printed.

**The signal -> control cells** (`control::SigCtl`, DESIGN-control-runtime section 21). Only in a timed
plan of a patch with a `snapshot~` and / or a `threshold~` (`ControlPlan::sigctl` is `Some`), these cells follow every
earlier timed cell (after 4q and 4qa-4qe, allocated after the decision tree's stores); every other plan has none of
them. A message-driven `sig~` of such a plan uses its 4l value cell (`ksig<i>_v`), also written by the
timed table's actions.

| order | slots | type | per |
|---|---|---|---|
| 4qf | `snap_arm` | i32 | (`snapshot~` only) 1 = a read is due at the end of this sample (hvcc's `o->i` set), else 0 |
| 4qg | `snap_v` | f32 | (`snapshot~` only) the last value read; a `TAtom::Snap` print atom reads it |
| 4qh | `thr_state` | f32 | (`threshold~` only) `SignalSchmitt.state` / Pd's `x_state` (0 / 1; 0 at init) |
| 4qi | `thr_cnt` | i32 | (`threshold~`, hvcc mode only) `debounceCounter` (0 at init) |
| 4qj | `thr_tk` | i32 | (`threshold~`, hvcc mode only) `(int)(tDeb * sr / 1000.0)` in double, computed once by `pdlang_init` |
| 4qk | `thr_rk` | i32 | (`threshold~`, hvcc mode only) `(int)(rDeb * sr / 1000.0)` |
| 4qi' | `thr_wait` | f32 | (`threshold~`, libpd / pdlang mode only, in place of 4qi-4qk) Pd's `x_deadwait`, the dead time left in ms (0 at init) |
| 4qi'a | `thr_act` | f32 | (libpd / pdlang `threshold~`) 1 while this tick still looks for a crossing, else 0; set at each tick's first sample (0 at init) |
| 4qi'b | `thr_hi` | f32 | (libpd / pdlang `threshold~`) `x_hithresh`: the first creation argument at init, a `set`'s first float after |
| 4qi'c | `thr_lo` | f32 | (libpd / pdlang `threshold~`) `x_lothresh`: the third creation argument (clamped to 4qi'b when above it) at init, a `set`'s third after |
| 4qi'd | `thr_hidead` | f32 | (libpd / pdlang `threshold~`) `x_hideadtime` in ms: the second creation argument (below 0: 0) at init, a `set`'s second after |
| 4qi'e | `thr_lodead` | f32 | (libpd / pdlang `threshold~`) `x_lodeadtime` in ms: the fourth creation argument (below 0: 0) at init, a `set`'s fourth after |
| 4qi'f | `thr_mspt` | f32 | (libpd / pdlang `threshold~`) `x_msecpertick`, `(float)(64000.0 / sr)` in double, computed once by `pdlang_init` |
| 4ql | `thr_pend` | i32 | (printing `threshold~` only) 0, or outlet + 1 of a bang made at the LAST sample of a `pdlang_process` call, held for the next call (0 at init) |
| 4qm | `thr_pts` | i32 | (printing `threshold~` only) the held bang's sample timestamp; the next call prints it, stamped 4qm, before its first sample's timed delivery |

A timed template is a print OR an action (`TimedPlan::acts`, empty in every other plan): delivered like a print
(before the sample, table order), an action stores a `sig~` value, sets 4qh := (v != 0) ? 1 : 0 and 4qi := 0 (hvcc)
or 4qi' := 0 (libpd / pdlang; `threshold~`'s right inlet), sets 4qi'b-4qi'e (libpd / pdlang, a `set` into
`threshold~`'s left inlet; the state and 4qi' stay), or sets 4qf := 1. After the sample's signal, `pdlang_process`
evaluates the `snapshot~` input (if 4qf: 4qg := that sample, then 4qf := 0) and runs the `threshold~` kernel on its
input: hvcc mode `__hv_schmitt_f` (4qh / 4qi); libpd / pdlang mode Pd's `threshold_tilde_perform` one sample at a
time (at a tick's first sample 4qi' > 0 loses 4qi'f and 4qi'a := 0, else 4qi'a := 1; while 4qi'a, a crossing flips
4qh, loads 4qi' with the dead time and clears 4qi'a), calling `pdlang_host_print(ctx, label, now, [bang], 1)` for
each print an outlet's bang reaches (the pd modes stamp it with the end of its tick). No call
depends on the host's block partition (unit test `sigctl_targets_delivery`: blocks of 1024 and 7 / 1500 / 64).

**Several `snapshot~`s; timed plans below the sample-rate floor** (DESIGN-control-runtime section 24).
A plan with K root `snapshot~`s allocates K (4qf, 4qg) pairs, in `SigCtl::snaps` order (hvcc's signal-function order),
where the cells 4qf / 4qg stood; a `TAtom::Snap(k)` atom reads pair k's 4qg, a `TAct::SnapArm(k)` action sets pair k's
4qf. With K = 1 the layout is the table's above (one pair, same position). After the sample's signal,
`pdlang_process` services the pairs in that order.

*Timed plans below the sample-rate floor (defined, never out of bounds).* A timed tree that the unrestricted
exploration cannot tabulate (more than 64 sample-rate-dependent orderings) is built again assuming `sr >=
TIMED_SR_FLOOR_HZ` (8000 Hz); the plan records it (`TimedPlan::sr_floor`). `pdlang_init` still evaluates every remaining
guard on the run-time u32 sums. For `sr >= 8000` the trace is hvcc's. Below it, two timestamps that only tie (or invert by
the one-sample `snapshot~` term) at such a rate keep the order they have at 8 kHz: the output is then NOT necessarily
hvcc's (as for `sr > pdlang_ctx_max_sr()`), every table index stays in bounds. Every plan the unrestricted exploration
tabulates has `sr_floor = None` and is unchanged. Unit test `b62_floor_only_when_unrestricted_tree_is_too_large`.

**The run-time control queue** (`control::QueuePlan`, docs/DESIGN-control-runtime.md section 14).
Only in a control patch the RUN-TIME QUEUE path lowers (a self-rearming delay: `metro`, control `line`, a `del` /
`pipe` re-arming its own left inlet), ONE block of 4-byte words follows the cells of 4a-4l (such a patch has no 4m-4q
table):

| order | words | type | per |
|---|---|---|---|
| 4r | `q_state` | i32 / f32 x W | the queue, laid out below (word offsets inside the block) |

| words | type | content |
|---|---|---|
| 0 | u32 | `q_min`: a lower bound of the earliest queued ts (`0xFFFFFFFF` = empty); `pdlang_process` calls the dispatcher only when `q_min <= now` |
| 1 | i32 | `q_head`, the first node of the pending list (`-1` = empty) |
| N | u32 | `ts` per queue node (the message's timestamp, samples) |
| N | i32 | `next` per node, the next node in its list (pending or free; `-1` = none) |
| N | i32 | `tgt` per node: the dispatch target (0 = the loadbang); meaningful only while the node is pending |
| N x P | f32 | the payload floats per node (P = the most floats of any scheduled message) |
| D | u32 | per `__delay`: its delay in samples (`cDelay_init`'s `hv_millisecondsToSamples` at the run-time sr) |
| S | i32 | per `__delay`, in delay order: its slots, the node index or `-1`. hvcc mode: 8 each (`HvControlDelay.h:20`), S = 8 x D. libpd / pdlang mode: `max(8, bound)` each, the proven pending bound (at most the pool cap: 256 by default, `--max-pending-messages=<n>`, docs/CLI.md), so S = 8 x D unless a delay's bound is above 8; a capped pool (`delay-pool-cap`) holds exactly the cap, below 8 too |
| K | u32 | the samples of each distinct CONSTANT ms a dispatch sets as a delay (computed once by init) |
| C | f32 | the state cells: `__var` values, stateful binop `k`s, `__if` `k`s (init = their creation values); a run-time table's points (ctx ABI: only a table of fewer than 256 points; a larger one's points are its own block, `mtab_<name>`, and the cells after it move down by its points) |
| 1 | f32 | `(float) sr` (`system samplerate`) |
| 2 | u32 | the bits of the f64 `sr` (lo, hi): a run-time ms -> samples conversion in f64 |
| 1 | i32 | scratch (a branchless cancel's sink); libpd / pdlang mode: `q_hint`, the node `pdlang_q_ins` linked in last while it is still pending (`-1` = none) |
| 1 | i32 | hvcc mode only, the LAST word of the block (after `q_hcnt` and the env~ words): `q_free`, the first node of the free list (`-1` = none). libpd / pdlang mode keep `q_free` in word 0 instead (below) |
| U | u32 | libpd / pdlang mode only, after the pd words: per `__delay`, in delay order, its used-slot bitmap of `ceil(slots / 32)` words (bit `s % 32` of word `s / 32` set while slot `s` holds a node; the bits past the last slot always set). A schedule takes the lowest free slot from it (docs/DESIGN-delay.md section 11, "The pool as data") |
| N | i32 | libpd / pdlang mode only: per node, the slot of its delay's pool it was last scheduled into (0 at init); a dispatch frees that slot when it still holds the node |
| 1 + F | u32 | libpd / pdlang mode only, with a newest-first pool (a flushed `pipe` / `makenote` that may hold more than one message, `QDelay::newest_first`): the schedule counter (0 at init), then per such delay in delay order one word per slot, the schedule number of the slot's node (the counter's value when a schedule took the slot); its flush sends the used slots newest first by it. None without such a pool |
| 2 x M | ptr | ctx ABI, after every other word: per run-time table of 256 points or more (M of them, plan order), its block's base-pointer word (two words, `align 4`); `pdlang_init_blocks` stores the block's base there and the queue functions load it |

**hvcc mode's queue is hvcc's `HvMessageQueue`.** A pool of the N nodes, a free list and a
pending list sorted by `ts`, linked through `next`: `pdlang_init` puts node 0 (the loadbang) alone on the pending list
and nodes 1 .. N-1 on the free list in index order. `pdlang_q_ins(block, ts)` takes the free list's head, sets its
`ts` and links it after every pending node with `ts <=` its own (`mq_addMessageByTimestamp`: FIFO on equal times,
so no insertion number is kept) and lowers `q_min`; the caller sets `tgt` and the payload. `pdlang_q_unlink(block, k)`
walks the pending list from the head to `k`, unlinks it and pushes it on the free list (`mq_removeMessage`): a
delay's `stop` / retrigger (`cDelay_clearAll`), a flushed node after its body, and the dispatched node after its body
(`mq_pop`, found at the head). `pdlang_q_run` then pops from the head instead of scanning: while the head is due it
clears the head's delay slot, calls its body with its own `ts` and unlinks it; else it stores the head's `ts` (or
`-1`) as `q_min`. A new message costs O(1) for the node plus a walk over the pending nodes due no later than it, a
pop O(1), a delay's clear a walk to the node. libpd / pdlang mode use the same pool and list (section "libpd mode: the run-time
queue on Pd's 64-sample tick" below).

`N = S + 1 + F` (S = the slots above, D = `__delay` objects, F = delays some dispatch flushes): every queued message
sits in one of its delay's slots, plus the one node being dispatched (the loadbang node, or a delay's message whose slot
it clears first, `cDelay_clearExecutingMessage`) and one per flush in progress. The compiler PROVES at most 8 pending
messages per delay in hvcc mode, at most its pool's size in libpd / pdlang mode (a sound bound over every dispatch
body, `QDelay::bound`; DESIGN-control-runtime.md section 46) or refuses the patch, so the queue can never overflow at
run time. `pdlang_init` stores every word (node 0 = hvcc's ctor bang @ ts 0 to `__hv_init`; the
rest free; slots `-1`; delays and constant-ms samples from the run-time sr, f64 math in init) and prints NOTHING.
`pdlang_process`, per sample before the sample, runs `pdlang_q_run(block, ctx, now)` when `q_min <= now`: it
repeatedly takes the pending list's head (above); if its ts is later than `now` it stores it as `q_min` and returns;
else it clears that node's delay slot, calls the target's body (`pdlang_q_t<k>(block, ctx, ts, payload)`, the
message's OWN ts) and frees the node (`mq_pop` after `sendMessage`). A body evaluates hvcc's graph from the
delay's outlet in f32 (state cells read and written in place), calls `pdlang_host_print(ctx, label, ts, atoms, n)`,
and schedules / cancels / flushes / re-times delays in the block. Delivery is per sample in the block, so any host
partition gives the same calls (unit test `queue_delivery_tests`). The render ABI holds the block as an entry
`[W x i32]` alloca and passes a NULL ctx. A run-time ms (a computed float into a `del` / `pipe` right inlet) is
converted in f64 inside the dispatch (ARM: soft-double calls there). Examples (measured from the emitted IR):
test-metro.pd: D = 2, N = 17, W = **81** words, `pdlang_ctx_size()` = **336**; test-line.pd: W = **157**,
**640** bytes. (hvcc mode: W is one more, `q_free`, within the same ctx sizes 336 / 640 / 7280 of test-metro, test-line
and test-notein.)

**Control tables** (`control::table_defs`, docs/DESIGN-control-runtime.md section 18). Only in
a patch that USES control tables (`control::uses_control_tables`: a `tabread` / `tabwrite` box or an `#X array`
record), one slot per declared table (a `table NAME [SIZE [@hv_table]]` object or an `#X array` record) follows
EVERY other slot of the module (4a-4r and the k-rate constants), in declaration order (`#X array` records in
file order, then `table` objects in node order):

| order | words | type | per |
|---|---|---|---|
| 4s | `tabT_buf` | f32 x `len` | one control table: hvcc's `HvTable` buffer (`hTable_getLength` = `hTable_getSize` = `len` under HV_SIMD_NONE) |

* **Size.** `len` is hvcc's: an `#X array` with `n` `#A` values = `n` when `n > 0` (HLangTable), after pd2hv's
  `finalize_array` appended `max(SIZE, n) - SIZE` zeros to an array it finalizes
  (DESIGN-control-runtime §18), else `int(SIZE)`; a `table` object = its integer SIZE, 0 when absent. A zero-length table gets NO slot.
  At most 2^20 floats per table (4 MiB), else refused (r50_08). No SIMD padding and no mirror word: nothing pdlang
  emits reads past `len` (hvcc allocates `size + HV_N_SIMD`; under HV_SIMD_NONE `size == len`).
* **Alignment.** 4 bytes (the slot grid). hvcc's SIMD buffer alignment is not needed: no vector load touches a table.
* **Init.** `pdlang_init` writes hvcc's CONSTRUCTION contents into the garbage ctx: a table with any non-zero bit
  pattern is `memcpy`'d from a private constant `pdlang_tabT_init` (`[len x float]`, each `#A` value rounded once to
  binary32 exactly as hvcc's `{float(v)}f` C literal, then zeros); an all-zero table is `memset` to 0
  (`hTable_init` / `hTable_initWithData` zero the buffer first). `#A` start indices are ignored and rows appended in
  record order, as pd2hv does.
* **Run time.** Nothing reads or writes these words after `pdlang_init` yet: every `tabread` / `tabwrite` reachable
  from the static or timed schedule is FOLDED at compile time on a copy of the same contents (its reads become
  print atoms), and a table reached from the run-time queue (`metro`) or by a signal object (`tabwrite~`, and
  `tabosc4~` in hvcc mode) is refused; hvcc mode's `tabplay~` reads the table as Pd's class does (`hv_table_of`).
  An hvcc-mode `tabread~` / `tabread4~`
  over a table nothing writes reads a private constant copy of hvcc's table (these contents, `table_defs`), not these
  words; one over a table a control `tabwrite` writes is refused. In libpd / pdlang mode a read-only table
  (nothing in the patch writes, loads or sends to it) is read by `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` from a
  private constant copy of the
  table as vanilla Pd sizes it (`lower/eval/tabsig.rs`), not from these words. So the ctx copy is hvcc's state at
  `hv_<name>_new` (before the loadbang), not after the compile-time writes. There is no host API (`hv_table_get` /
  `@hv_table` accessors).
* **A written table in libpd / pdlang mode.** A table a message-driven `tabwrite~`
  writes (one writer, every `tabread~` / `tabread4~` of it run before the writer in Pd's DSP order,
  `lower/eval/tabsig.rs` `tabw_writer`) gets a run-time copy of its own, in a filter slot (`FilterKind::PdTab`, keyed
  by the writer, allocated with the other filter slots, so it sits where they do, not after 4s): `130 + n` 4-byte words
  for a table of `n` points as vanilla Pd sizes it. Word 0: the writer's phase (f32, Pd's `d_phase`; >= `n` is
  MAX_PHASE, not recording; init 2^31); word 1: the sample's index in Pd's 64-sample tick (i32, init 0); words 2-65:
  the tick's staged write indices (i32, -1 none, init -1); words 66-129: their values (f32, `PD_BIGORSMALL` -> 0);
  words 130-: the table's points (init: the `#A` values or zeros, from a private constant). Each sample the writer
  takes its queue command (below), stages `x` at `phase` while `phase < n` and advances `phase`; after a tick's last
  sample the 64 staged writes are committed, so a reader sees a tick's writes from the next tick on, as in Pd (whose
  readers run first). The readers read words 130- of the slot instead of the constant copy. Render ABI: the same
  layout in an internal global, re-initialised at every call.
  In the block loop (a writer no `set` re-targets) the run's place in the tick gives a sample's place; off a cut tick
  (a patch with no block unit) word 1 is then the tick's mark instead (i32, init 0): 1 once a run of the tick recorded (`phase < n` at the run's start, after its
  command). A run whose writers are all idle stages nothing, and only a marked tick commits; the commit then sets
  words 2-65 back to -1 and the mark to 0, so every tick starts with no staged write. The layout and size are as above.
  Run-time queue (4r): two cells per writer (`QueuePlan::tabw_cells`), the `start` onset and a pending command (0 none,
  1 `start` / `bang`, 2 `stop`), both 0 at init; a tick's last message wins, and the signal side sets
  `phase = onset > 0 ? trunc(onset) : 0` (start) or MAX_PHASE (stop) and clears the command. A writer that takes no
  message never records: its table stays read-only (the constant copy, no slot).
* **`tabosc4~` in libpd / pdlang mode.** Each `tabosc4~` gets one filter slot
  (`FilterKind::PdTabOsc`, keyed by its node, allocated with the other filter slots) of 6 4-byte words
  (`lower/eval/tabsig.rs` `TABOSC_*`): words 0-1 Pd's `x_phase` (f64, init 0: `pd_new` zeroes the object), words 2-3
  the running `dphase` of the tick (f64, recomputed from `x_phase` at each tick start, init 0), word 4 the sample's
  index in Pd's 64-sample tick (i32, init 0), word 5 `x_conv` (f32, `1.0f / sr`, set by `pdlang_init` as
  `tabosc4_tilde_dsp` does). After a tick's last sample `x_phase` is renormalised as d_osc.c does. A read-only table is
  read from its private constant copy, a table a message-driven `tabwrite~` writes (readers first) from words 130- of
  the writer's `PdTab` slot. f64 words are accessed with `align 4`. Render ABI: the same words in an entry-block
  alloca. The phase inlet takes queue cells (below); `set` is refused.
* **`tabosc4~`'s phase inlet in libpd / pdlang mode.** A `tabosc4~` with a
  control edge into inlet 1 (Pd's float inlet `ft1`) takes the run-time queue route (4r) and gets two queue cells
  (`QueuePlan::tabo_cells`, allocated after the `tabwrite~` and `tabplay~` cells and before the `sig~` cells): the
  phase (f32, Pd's t_float) and a pending flag (0 none, 1 set), both 0 at init. A float (or a list whose first atom is
  a float) stores both; a bang changes nothing (Pd's `inlet_wrong`). Before each sample's signal, when the sample is a
  tick start (slot word 4 is 0) and the flag is set, the signal side writes the phase (f32 -> f64) into words 0-1, Pd's
  `x_phase` (`tabosc4_tilde_ft1`), over the previous tick's renormalised value, and clears the flag; on any other
  sample the flag waits. So the last phase before a tick start wins, as in Pd, where messages run between ticks and the
  perform reads `x_phase` only at the tick start. In pdlang mode a host message delivered mid-tick at its own sample
  therefore takes effect at the next tick start. The filter slot is unchanged (6 words).
* **`tabplay~` in libpd / pdlang mode.** Each `tabplay~` a signal tree reaches gets
  one filter slot (`FilterKind::PdTabPlay`, keyed by its node, allocated with the other filter slots) of 2 4-byte words
  (`lower/eval/tabsig.rs` `TABPLAY_*`): word 0 Pd's `d_phase` (i32, init 0x7fffffff: not playing, as
  `tabplay_tilde_new`), word 1 Pd's `x_limit` (i32, init 0). Each sample it outputs `table[phase]` and advances `phase`
  while `phase < min(n, limit)`, else 0. It reads a read-only table from its private constant copy, a table a
  message-driven `tabwrite~` writes (readers first) from words 130- of the writer's `PdTab` slot. Render ABI: the same
  words in an entry-block alloca.
  Run-time queue (4r): three cells per message-driven player (`QueuePlan::tabp_cells`): the list's onset and length
  (f32, a `bang` 0 0, a float `f 0`) and a pending command (0 none, 1 the list method, 2 `stop`), all 0 at init; the
  last message of a sample wins. Before the sample's signal the signal side applies it as `tabplay_tilde_list` does
  (64-bit truncation, `start < 0 -> 0`, `limit = length > 0 ? (int)(start + length) : 0x7fffffff`, `phase = start`;
  an onset of 2^31 or more, where Pd reads outside the array, leaves it silent) or `_stop` (`phase = 0x7fffffff`) and
  clears the command. A player that takes no message never plays (no cells).
* **`tabplay~`'s right (done) outlet in libpd / pdlang mode.** A message-driven
  player whose right outlet is connected (`QueuePlan::tabp_dones`) gets one more queue cell, the fired mark (f32, 0 at
  init), appended after every earlier cell (after the `threshold~` cells), and one queue target, the bang out of
  outlet 1 (`tabplay_tilde_tick`). Each sample its kernel `pdlang_qtpdone<k>` (after the sample's signal, in Pd's DSP
  order among the `env~` / `threshold~` clocks) sets the mark when that sample's step reached `min(n, limit)`; at the
  tick's last sample a set mark is cleared and the target queued at Pd's time `A`, so the bang leaves at the next tick
  start (one per tick at most). Its filter slot is unchanged (2 words); a player whose signal reaches nothing still
  gets its slot and steps each sample. A player that takes no message gets no cell and no target (it never plays).
* **`bang~` in libpd / pdlang mode (additive).** A `bang~` with a connected outlet (`QueuePlan::bangs`) adds one queue
  node to the capacity (`N` gains one node per `bang~`) and one queue target, the bang out of outlet 0
  (`bang_tilde_tick`), and no cell, no state word and no filter slot: it reads no signal. Each sample its kernel
  `pdlang_qbang<k>` (in Pd's DSP order among the `env~` / `threshold~` / `tabplay~` clocks) queues the target at Pd's
  time `A` when the sample is the tick's last (`bang_tilde_perform`'s `clock_delay(x_clock, 0)`), so the bang leaves at
  the next tick start, one per tick. A patch with a `bang~` and a host message also gets `pdlang_q_ins_host`, the
  sorted insert a host message uses: it goes before the pending nodes of its own time that a signal-side clock
  (`env~`, `threshold~`, a `tabplay~` done outlet, `bang~`) queued, as Pd runs a host message at once, before the
  clocks the last tick set. A patch without a `bang~` or without a host message is unchanged.
* **`vsnapshot~` in libpd / pdlang mode (additive).** Each `vsnapshot~` (a `QueuePlan::snaps` entry with `vsnap` set; one
  signal edge into inlet 0, a bang from a message) adds 130 queue cells (f32 words, 0 at init), appended after every
  earlier cell (after the `snapshot~` and `threshold~` cells): 64 words of stage, 64 of held block and 2 for the held
  block's time (`x_time`: the tick end `A`, two words as the f64 bits, or as the i64 clock count in pdlang mode). Each
  sample its kernel `pdlang_qsnap<k>` (the `snapshot~` call slot) writes the input sample to its place in the stage;
  at the tick's last sample it copies the stage to the held block and the queue's `A` (which the tick's start has
  advanced, Pd's `pd_systime` during `dsp_tick`) to the time words. It queues nothing, and no queue node or target is
  added beyond the one every `snapshot~` entry reserves. A bang loads `held[idx]`, `idx = (int)((cur - x_time) / 14112 *
  (double)(sr / 1000.0f))` clamped to 0..63 (pdlang mode's sample clock: `(cur - x_time + eps) / us`), `cur` the Pd time
  of the message, so a bang reads the previous tick's block at its own offset in its tick (`vsnapshot_tilde_bang`); a
  bang before the first tick reads the zero block. A patch without a `vsnapshot~` is unchanged.
* **`print~` in libpd / pdlang mode (additive).** Each `print~` (a `QueuePlan::snaps` entry with `print` set: its label)
  adds `65 + ceil((len + 2 + 8 * 97 + 1) / 4)` queue cells (`len` the label's bytes, 64 at most: 260 cells for a
  one-byte label, 276 for 64), appended after every earlier cell (after the `vsnapshot~` cells), and one queue node
  and target like every `snapshot~` entry. Word 0 is the count (an f32 holding the integer Pd's `x_count` holds; 0 at
  init); words 1 to 64 are the stage; the rest is the text buffer. A bang stores 1 into the count, a float stores
  itself (the kernel reads its integer part: a negative, a fraction below 1 and a NaN arm nothing), so a later
  message replaces the count, as Pd's `print_bang` / `print_float` do. The stage and the text are not initialised by
  `pdlang_init` (a tick fills the stage before its last sample reads it). Each sample the kernel `pdlang_qsnap<k>`
  (the `snapshot~` call slot, taking the ctx as a fourth argument) writes the input sample (0 with no signal edge)
  to the stage; at the tick's last sample a count above 0 is decremented and the text is built and posted (next
  section). The queue block stays in the hot block, so a patch's `pdlang_block_info` is still one block: a
  `phasor~ -> dac~` patch with a `del 10` and a `print`, an idle `r pin -> print` to put it on the queue, is
  8608 bytes (`PDLANG_NUM_BLOCKS 1`), and the same patch with a `print~ A` fed by the `phasor~` and banged by the
  `del` is 9680 (`PDLANG_NUM_BLOCKS 1`, `PDLANG_BLOCK_0_SIZE 9680`). A patch without a `print~` is unchanged.
* **`tabsend~` / `tabreceive~` in libpd / pdlang mode (additive).** A `tabreceive~` keeps the sample's index in Pd's
  64-sample tick in the previous-block rings' tick cell (`srblk_tick`, 4 bytes, the one cell a patch with a
  `tabreceive~` and no ring adds). A `tabsend~` that runs before no `tabreceive~` of its table in Pd's DSP order adds
  nothing (the receivers evaluate its input directly, in the same sample). A `tabsend~` that runs after a
  `tabreceive~` of its table adds one 64-word ring `srblk<I>_buf`, as every previous-block ring is (in
  `blk_sends` order, interned with the rings of `s~` / `throw~` writers): `ring[tick]` holds the point the sender stored at
  that place of the previous tick (`PD_BIGORSMALL` -> 0), and the ring is seeded at init with the table's first
  `min(points, 64)` points (the `#A` values, the rest 0), so a receiver that runs before the sender's first store sees
  Pd's table as loaded. Render ABI: the same ring as an internal global, re-seeded at every call. No new block-table
  entry: the ring is the existing hot-block `srblk<I>_buf` class (docs/DESIGN-memory.md, the hot block's row).
* **Unused tables.** A patch whose `table` objects nothing reads or writes (hvcc's test-table: one `table hello
  256`) gets no slot: nothing could observe it.
* **Delay tables.** A `table del-NAME` the delay-line plan owns (a bare vd~ table) keeps its delay-line
  slot only (no second copy).
* **Render ABI.** `pdlang_render` holds no table storage (nothing reads it at run time); its print trace is the same
  folded trace.

Example (measured from the emitted IR): test-tabread.pd = 2 earlier words + `tab0_buf` (3 words, `{1, 0, -1}`) at
byte offset 8 = 20 B -> `pdlang_ctx_size()` = **32**. Unit test `ctx_control_table_storage_init` runs `pdlang_init` on
a 0xA5 ctx and reads the words back.

`dac~` channel arguments change no state: they only select which dac~
inlet feeds pdlang's L / R output channel. The output stays two channels (`out[0]` = L, `out[1]` = R); a
`dac~ 1` patch (one channel in hvcc) writes `+0.0` on R.

`pdlang_ctx_size()` = `max(16, roundup(4 * slots, 16))` (a stateless patch still
returns 16, since `malloc(0)` is not portable). Example: test-osc.pd = 2 phases + 2 incs =
16 bytes; the every-kind unit-test patch (osc~, phasor~, lop~, hip~, bp~, noise~,
feedback s~/r~) = 20 slots = 80 bytes. The layout may change between pdlang
versions: always size from `pdlang_ctx_size()`.

## Block units: the cut tick (libpd / pdlang mode, ctx ABI; docs/DESIGN-block-unit.md section 2)

A block unit is a node whose body is a function over whole 64-sample vectors (`fft~`, `ifft~`, `rfft~`, `rifft~`,
`framp~`; the tests register an identity unit; a C external's body is the external's own `perform`, below). A patch with a unit runs each Pd tick as segments: the per-sample loop over what the
level-0 units read, those units, the next segment, ..., the last segment (every sink: `dac~`, `s~` / `throw~` rings,
delay writers). Message delivery and the loading of message-written cells happen in the first segment; the sample
clock (`ctl_now`) and the tick cells (`srblk_tick`, `pdvd_tick`) advance in the last. A patch without a unit has one
segment and its code is unchanged. The ctx holds, in the hot block (64 words each, zeroed by `pdlang_init`, SAMPLE
class in `pdlang_block_info`):

| Slot | Words | Holds |
|---|---|---|
| `unit<K>_in<E>` | 64 | the tick's input vector `E` of unit `K` (units in the order the walk reached them), written by the segment that feeds it |
| `unit<K>_out<P>` | 64 | the tick's output vector `P` of unit `K`, written by the unit's body, read by every later segment that uses it |
| `tap<K>` | 64 | a node (a stateful one, a message-driven kernel or a delay read) one segment evaluates and a later segment also reads: evaluated once, stored at the sample's place in the tick, seeded into the later segment's per-sample memo |

- **A reblocked canvas is a unit too** (`block~ N [overlap]` over a sub-patch, `crates/pdlang-codegen/src/lower/unit/region.rs`):
  its signal `inlet~`s are the unit's input vectors and its `outlet~`s its output vectors, in node order, and its body keeps
  the ring state below in the ctx (SAMPLE class, zeroed by `pdlang_init`; a slot of 256 words or more is a block of its
  own, 2.1 of `docs/DESIGN-memory.md`). `R` counts the patch's regions in node order:

  | Slot | Words | Holds |
  |---|---|---|
  | `reg<R>_slot` | 1 (i32) | the tick counter modulo `N / 64` (an up-sampling region's modulo its period `N / 64 U`, 0 when that is below 2; a down-sampling region's 0), starting at 0; a nested region's (below) too, the tick counter, where Pd's phase counts its owner's runs modulo `N / N'`: the two are 0 together at the owner's first run of a due tick, the only run that can be due; with a hop below one tick the owner's runs due in a tick are the same every tick (their piece a multiple of the hop), and the slot (0 when `N <= 64`) only places the tick in the rings; one a `switch~` made: the tick counter modulo `N / N'` |
  | `reg<R>_in<E>` | `N`; an up-sampling region's `max(64 U, N)` (one more for a `lin` inlet); a down-sampling region's `max(64 / D, N)` | inlet `E`'s last `N` input samples, tick slot `t` at words `64 t .. 64 t + 63`; an up-sampling region's: the resampled samples, the tick's `64 U` at words `64 U t ..`, a `lin` inlet's last word the previous tick's last input sample; a down-sampling region's: the tick's `64 / D` decimated samples; a nested region's: tick sample `s` at word `(64 t + s + 64 - N') mod N`, the first `N'` before the run, the other `64 - N'` after it; one with a hop `H` below one tick: tick sample `s` at word `(64 t + s) mod N`, stored group by group of `H` around each run (below); one a `switch~` made: tick sample `s` at word `(64 t + s - N') mod N`, stored at each run of the owner |
  | `reg<R>_out<P>` | `N`; an up-sampling region's `max(64 U, N)`; a down-sampling region's `max(64 / D, N)` (one more for a `lin` outlet) | outlet `P`'s overlap-add accumulator, read and zeroed 64 words a tick at `64 t` (a nested region's with a hop `H` below one tick: `H` words a group, at `(64 t + g H) mod N`; one a `switch~` made: `N'` words a run of the owner, at `(64 t + i N') mod N`); an up-sampling region's `64 U` words at `64 U t`, decimated; a down-sampling region's `64 / D` words, up-sampled to 64 by the outlet's method, a `lin` outlet's last word the previous tick's last inner sample |
  | `reg<R>_runs` | 1 (i32) | only in a `switch~` region with an overlap `O` above 1: its runs modulo `O`, starting at 0, advanced only by a run |
  | `reg<R>_phase` | 1 (i32) | only in a nested region a `switch~` made (below): 0 while the region was off in the last tick, else 1 + the phase, the owner's runs modulo `N / N'`; starting at 0 |

  Each tick the body stores the 64 input samples at slot `t`; every `N / overlap / 64` ticks (`t` a multiple of it) it runs
  the inner graph over `N` samples (sample `s` reads inlet word `(64 (t + 1) + s) mod N`, and adds the outlets' values to
  outlet word `(64 t + s) mod N`, or, with `reg<R>_runs` = `k`, word `(k N / O + s) mod N`, as Pd's outlet write head
  advances by the hop per run and a run skipped while off does not move it); then it copies and zeroes outlet words
  `64 t .. 64 t + 63` into the output vectors and advances `t`. The output is Pd's: the input `N - 64` samples late, the
  overlapping windows added. The inner objects' own state (an `osc~` phase) lives in the ctx as for any `osc~` and
  advances `N` samples a run. A host call of any length reaches it through the unit patch's staging (below), which keeps
  its tick counter on whole ticks; a region adds no import.

  An up-sampling region (`block~ N 1 U`, `N >= 64`) makes `64 U` inlet words a tick from the tick's 64 samples by the
  inlet's method (`hold`, `pad`, `lin`). With `N <= 64 U` it runs every tick with `reg<R>_slot` kept at 0: it writes all
  `64 U` inlet words, runs `64 U / N` times, run `k` over words `k N .. k N + N - 1` (its outlets added there), copies
  outlet word `U j` to output sample `j` and zeroes the whole outlet ring; its output has no latency. With `N > 64 U` it
  is a plain region at `64 U` words a tick: tick slot `t` (modulo `N / 64 U`) takes inlet words `64 U t ..`, a run at
  `t = 0` reads inlet word `(64 U (t + 1) + s) mod N` and adds at outlet word `64 U t + s`, and each tick copies outlet
  word `64 U t + U j` to output sample `j` and zeroes those `64 U` words. Its output is Pd's: the input `N / U - 64`
  samples late.

  A nested region (`block~ N`, `N > 64` a power of two, overlap 1, or `block~ N O` below, inside a canvas below one
  tick whose block is `N'`)
  is a unit at its place in its owner's tick with a plain region's slots and run: the window from inlet word `64 (t +
  1) mod N` oldest first, the add head and the output read at `64 t`. Only its inlet store differs: the tick's first
  `N'` samples (the owner's first run) go to words `64 t + 64 - N' ..` before the run and the other `64 - N'` to words
  `64 (t + 1) mod N ..` after it, so the run's window ends `N'` samples into the tick (Pd's `inlet~` stores each run of
  the owner, and the body runs at the first). Its output is Pd's: the input `N - N'` samples late, a generator in it
  from sample 0. With an overlap `O` (2 or 4) and a hop `H = N / O` of at least 64 it is the same, a run due every
  `H / 64` ticks. With a hop below one tick (`N' <= H < 64`) the body runs at every `H / N'`th run of the owner, so
  several times a tick, and the tick is handled in groups of `H` samples: group `g` (tick samples `g H ..`) is ring
  words `w = (64 t + g H) mod N` (`t` the `reg<R>_slot`, kept at 0 when `N <= 64`); the group's first `N'` input
  samples go to inlet words `w ..`, the run reads its window from word `(w + N') mod N` oldest first and adds its `N`
  outputs from outlet word `w` (wrapping), then the group's other `H - N'` input samples go to words `w + N' ..`, and
  the group's `H` output samples are read and zeroed at outlet words `w ..`. A ring of `N < 64` words (`block~ 32 2`)
  holds less than a tick: the groups wrap it.

  A nested region a `switch~ N` made (`N > N'` a power of two, overlap 1) is stepped one run of the owner at a time,
  whether on or off. Run `i` of tick `t` (`j = (64 / N') t + i`, `P = N / N'`) copies its `N'` input samples to inlet
  word `((j - 1) mod P) N'`; when the region is on and the phase is 0 it runs the body, sample `s` reading inlet word
  `s` and adding at outlet word `s`; while on it advances the phase modulo `P`; then it reads and zeroes the `N'` outlet
  words at `(j mod P) N'`. The flag is read once, before the tick's first run: an on after a tick that was off sets the
  phase to `t mod P`, an off sets `reg<R>_phase` to 0. As the phase counts runs of the owner and is set from the tick
  count, a run may fall at any `j`; its window is then rotated against the input, as Pd's is.

  **A region that holds a transform** (`fft~`, `ifft~`, `rfft~`, `rifft~` inside the canvas, over its `N` points, `N` a power
  of two) cuts its inner graph as the patch's own is cut: a per-sample loop over the `N` samples per segment, each unit's
  kernel between two loops on whole `N`-word vectors. `K` counts the canvas's units in the order the walk reached them, `T` its
  taps, `R` the region as above. The buffers are written in full before they are read (no `pdlang_init` zeroing); none exists
  for a region without a transform:

  | Slot | Words | Holds |
  |---|---|---|
  | `reg<R>_u<K>_in<E>` | `N` | the window's input vector `E` of inner unit `K`, written by the segment that feeds it |
  | `reg<R>_u<K>_out<P>` | `N` | output vector `P` of inner unit `K`, written by its kernel, read by every later segment that uses it |
  | `reg<R>_tap<T>` | `N` | an inner node one segment evaluates and a later segment also reads (a `noise~` read by a transform and by an outlet): evaluated once, stored at the sample's place in the window, seeded into the later segment's memo |
  | `reg<R>_scratch` | `2 N` (binary32 kernel), `4 N` (binary64) for `fft~` / `ifft~` / `rfft~`; `2 N` more for `rifft~` | the transforms' work vectors (in the patch's own 64-point tick they are a stack array), shared by the canvas's units, which run one after another; a canvas with no transform has none. At `N` = 4096 and binary64 `rifft~` it is 24576 words (96 KB) |
  | `reg<R>_tabring<K>` | `N` | a `tabreceive~` of the canvas that Pd's sort runs before the `tabsend~` writing its table: the sender's input at each sample of the window (a `PD_BIGORSMALL` sample as 0), read at the same index at the next run; loaded with the table's points at `pdlang_init`; absent when every receiver runs after its sender |

  The units of the canvas are not units of the patch's own cut: an `rfft~` in the canvas and another beside it (64 points) are
  two different units. A region's transform reads its inputs from the window of the canvas's own graph, so it adds the
  `N - 64` delay once, with the region's, not again.
- **Calls of any length.** A tick always runs over 64 whole samples; a unit patch's `pdlang_process` /
  `pdlang_process_in(ctx, ..., n)` takes any `n` through a staging in the hot block (zeroed by `pdlang_init`, SAMPLE
  class; `crates/pdlang-codegen/src/lower/unit.rs` `Stage`, `emit_tick_loop`):

  | Slot | Words | Holds |
  |---|---|---|
  | `unit_stage_l`, `unit_stage_r` | 64 each | the output of the last tick run into the staging |
  | `unit_stage_in<C>` | 64 per `adc~` channel (`pdlang_process_in` only) | the input frames collected for the next tick |
  | `unit_stage_n` | 1 (i32) | without `adc~`: the staged output frames not yet handed over (0..63, the last of `unit_stage_l/r`); with `adc~`: the input frames collected (0..63) |
  | `unit_stage_on` | 1 (i32, `pdlang_process_in` only) | 1 from the first call whose `n` is not a multiple of 64 on |

  - Without `adc~` the patch computes ahead, with no latency: a call first hands over the staged frames, then runs each
    whole tick that fits straight into the host's buffers, then, for a remainder of `r` frames, one more tick into the
    staging, of which it hands over the first `r` and keeps the other `64 - r`. The output is the 64-frame host's sample
    for sample, whatever the calls' lengths; a host that always calls with a multiple of 64 runs the tick loop alone.
  - With `adc~` a tick needs its 64 input frames. While every call's `n` is a multiple of 64, the ticks run straight on
    the host's buffers without latency. From the first call of another `n` on (`unit_stage_on`), every call copies its
    input into `unit_stage_in<C>` and its output from the staging, and a tick runs as soon as its 64 input frames are
    in: the output is 64 frames late, with 64 frames of silence where the staging starts. (A tick that ran ahead would
    read input the host has not given yet; a fixed latency of 64 for every `n` would move the output of the host that
    calls in whole ticks, which has none today.)
  - A host message (`pdlang_send`) is delivered at the start of the next tick the patch computes after the
    send, in both pd modes, as a buffering libpd host delivers it (with computing ahead that tick may start before the
    call's first frame).
  - `n <= 0` is a no-op; a call of 0 changes no state.

  The suite renders rows at host blocks 37, 32 and 480 (`tests/cases/hostblock.mk`).
- **Host messages in pdlang mode** reach a unit patch at the start of the next tick, as in libpd mode: the run split at a
  host message's own sample is not taken, because the segments after the first would see it at earlier samples.
- **Not carried yet** (the lowering refuses the patch naming the first it finds; `bgm_units` in
  `crates/pdlang-codegen/src/lower/build.rs`): the render ABI, a one-sample `s~` / `r~` variable, table writers and a
  `tabreceive~` over a table a `tabsend~` writes, the static control schedule's `snapshot~` / `threshold~`, a signal ->
  control object off Pd's run-time queue, `vsnapshot~`, `print~`, an hvcc-mode `vd~`, a timed control plan. A
  `delwrite~` / `delread~` pair across a unit must be a tick or more apart: the reads run in the first segment and the
  writes in the last.
- **Carried beside a unit**: `adc~` (the first segment reads the input channels and taps them for the later ones;
  `tests/cases/morf.mk` `pmorf_g_adcclip`, also at host blocks in `tests/cases/hostblock.mk`); the pd queue's `env~`,
  `threshold~` and `snapshot~`, sinks of the last segment that queue their messages at their sample's time; a pd-mode
  `vd~`, refused by name only where it would read its line in the same tick across the cut (`tests/cases/blockunit.mk`
  `p307*`, `p337*`).
- **A signal loop is refused in every mode** (before any tree is walked): `<class> (node N) is in a signal loop: Pd
  does not schedule it (DSP loop)`, naming a unit when one is among the objects Pd's sort leaves unscheduled. A feedback
  through `delwrite~` / `delread~` or `s~` / `r~` / `throw~` / `catch~` has no signal edge between its halves and is no
  loop.

### C externals as units (libpd / pdlang mode; docs/DESIGN-externals.md sections 2.4, 2.5)

A C external the lowering builds as a unit (a descriptor with a signal let: Pd's built-in `lrshift~` and `bob~`, and from
`--ext-path` cyclone's `atodb~`, `dbtoa~`, `delta~`, `phasewrap~`, `trunc~`, `maximum~`, `minimum~`, `rdiv~`, `rminus~`, `modulo~`,
`Pow~`, `downsamp~`, `Clip~`, `thresh~`, `degrade~`, `zerox~`, whose two signal outlets are the unit's two outputs, `avg~`
and `peakamp~`, which have no signal outlet: sink units, see below, and the audio classes `onepole~`, `lores~`, `reson~`,
`phaseshift~`, `deltaclip~`, `round~`, `cross~` (two signal outlets, like `zerox~`), `triangle~`, `svf~` (four signal
outlets), `scale~` and `trapezoid~`, and the four whose main inlet has a float method, run for their signal path only
(`change~`, `overdrive~`, `mstosamps~` and `sampstoms~`, the last two with a control outlet nothing may connect to);
`crates/pdlang-codegen/src/lower/unit/ext.rs`) is a unit whose body
is the external's own `perform` routine, run by the externals runtime `externals/extrt/extrt.c`. Its `unit<K>_in<E>` / `unit<K>_out<P>`
vectors are the ones above; the cut, the levels, the taps and the rules of the list above (calls of any length, host messages at
the tick start, the DSP-loop refusal) apply unchanged. hvcc mode keeps refusing the class. The compiled module calls these
symbols; the object pdlang writes carries the runtime that defines them (`extrt.c`, each definition in a COMDAT group of
its own), and the host links the external's C (a user builds it into `libpdlang_ext.a` with `externals/build.sh`, classes
only; an object built with `-fextrt=external` imports the runtime and also links `build.sh --extrt-only`'s
`libpdlang_extrt.a`; `docs/USER-GUIDE.md` "C externals" has the link line per target, and `-emit-header` names the
library; the tests build the classes themselves, `tests/tools/render.sh`):

| Import | Called | With |
|---|---|---|
| `pdlang_extrt_abi_4(void)` | in `pdlang_init`, first | no argument, and it does nothing: its name is the runtime's entry-point ABI version (`EXTRT_ABI`, 4), which only a runtime of this version defines: the runtime the object carries, or for an object built with `-fextrt=external` the `libpdlang_extrt.a` the host links, where one of another version fails the link with `undefined reference to pdlang_extrt_abi_4` (a patch without externals references none) |
| `int pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *n, double sr, const void *ctx, void *heap, size_t heap_bytes)` | in `pdlang_init` (`pdlang_init_blocks`), after `pdlang_extrt_abi_4` | the ctx's `externals` block, its size, the counts it is laid out for (a constant of the module), the ctx's sample rate, the ctx (block 0; the key of its print hook, NULL in the render ABI) and the ctx's one externals heap (`pdlang_init_blocks`' `heap` and `heap_bytes`, below): a fresh runtime whose state is in that block, 64-sample blocks, every box allocating from that heap. A heap below the counts' `heap_bytes` is posted (`pdlang: the externals heap is <n> bytes, the patch's boxes need at least <m>`) and counted, and the runtime still runs on it |
| `int pdlang_ext_fft_points(void *block, int npoints)` | the compiled patch's `pdlang_init`, once, after the classes' setups and before the first creation, in a patch with a box whose descriptor has an `fft_points` line (`sigmund~`; its size the line's rule at the box's creation arguments, the largest of the patch's boxes; docs/DESIGN-extra-fft.md); a patch without one does not import it | the largest transform its boxes run, in Ooura's count (the size Pd's `ooura_init` is given: `n` for a `mayer_realfft` or `mayer_realifft` of `n` points, `2n` for a `mayer_fft`, `mayer_ifft` or `pd_fft`), rounded down to a power of two: the runtime takes the FFT tables for that size from the ctx's heap, `size_t pdlang_ext_fft_bytes(int npoints)` bytes (Pd's tables, 12 bytes a point and the bit-reversal table, in whole 16-byte units, and one unit: 24,736 at 2,048 points), which `pdlang_heap_size()` counts beside the boxes' heaps; Pd's FFT entry points in `libpdlang_ext.a` (`externals/src/pd/fft.c`) use them and allocate nothing. A heap that does not hold them posts `pdlang: the externals heap does not hold the FFT tables of <n> points (<b> bytes)` and is counted; a transform past a ctx's tables posts `pdlang: an FFT of <n> points is past the externals' FFT tables (<m> points): transform skipped` once and leaves its input. The entry is new beside the others, so `EXTRT_ABI` stays 4 |
| `pdlang_ext_setup(void *block, void (*)(void))` | in `pdlang_init`, once per class, in the order the instances first use them | the class's setup function (`lrshift_tilde_setup`, `bob_tilde_setup`, `delta_tilde_setup`, ...), also an import |
| `pdlang_ext_table(void *block, const char *name, const float *cells, int n)` | in `pdlang_init`, after every setup, once per table a box of a class with the descriptor line `tables creation` (or `tables creation ch`) reads (a module without one imports none), among the creations where Pd makes the table: right before the creation of the first reader Pd makes after it (Pd makes the boxes and binds an `#X array`'s name in file order), or after the last creation, so a constructor that looks the table up misses it exactly where Pd's does; and once per table a constant name of a `tables method` message (`pique`'s `list`) names that a creation reader does not, after the last creation (a message runs after the load) | binds the table `name` to Pd's `garray_class`, so the class's `pd_findbyclass(gensym(name), garray_class)`, `garray_getfloatwords` and `garray_npoints` find it. `cells` is the module's private constant of the table's `n` saved points (f32, the rest of its size 0) and `name` its text, the loader's realisation. Its memory is the externals block's object pool: a record (a `t_pd`, the words pointer and `n`; 32 bytes on a 64-bit host, 16 on wasm32 and thumbv7em) and, on a 64-bit host where a `t_word` is 8 bytes, a `t_word` copy of the cells (`n * 8` rounded up to 16), which `struct pdlang_ext_counts`' `obj_bytes` counts; on a 32-bit target the words are the cells themselves, read in place. A full pool posts `pdlang: object pool full, the table '<name>' (<n> points) not registered` and the readers find no table, as Pd's `no such array`. Nothing writes the cells (a table a `tabwrite~` fills goes to `pdlang_ext_table_live`; the compiler refuses one with another run-time writer). The entry is new beside the others, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_table` |
| `pdlang_ext_table_live(void *block, const char *name, const float *cells, int n)` | in `pdlang_init`, after the last creation, in place of `pdlang_ext_table` for a table a constant name of a `tables method` message names and one `tabwrite~` fills (a module without one does not import it) | as `pdlang_ext_table`, but `cells` are the table's own `n` cells in the ctx (in the writer's state, or for a large table their own block), which `pdlang_process` writes, so they must stay where they are while the ctx lives, as every ctx block does. A class's `garray_getfloatwords` gives the cells as they stand at that call: on a 32-bit target the words are the cells, on a 64-bit host the call copies them into the record's `t_word` copy (what a class stores in the copy does not reach the cells). It takes the object pool bytes `pdlang_ext_table` takes and posts the same line on a full pool. The entry is new beside the others, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_table_live` |
| `pdlang_ext_new_floats(void *block, const char *class, int n, const double *args, const char *in_lets, const char *out_lets)` | in `pdlang_init`, per external box of the patch in the order of the boxes' node indices | the box's constant creation arguments, the descriptor's let kinds (`s` signal, `c` control, the main inlet first; `k` a signal inlet whose scalar is the constructor's own, `<inlet>=ctor`, and that no signal reaches: the runtime fills its input with the inlet's scalar before each `perform`, which a float into the inlet, a `pdlang_ext_call_f` of `EXT_INLET_METHOD + <inlet>`, sets); a class whose lets differ is inert (outputs stay zero); the instance allocates from the ctx's one heap |
| `pdlang_ext_new_atoms(void *block, const char *class, int n, const double *args, const char *const *syms, const char *in_lets, const char *out_lets)` | in its box's place among the creations, for a box with a symbol creation argument (a module whose boxes have none imports only `pdlang_ext_new_floats`) | as `pdlang_ext_new_floats`, the atoms of either type: atom `i` is the symbol `syms[i]` when that is not NULL, else the float `args[i]` (0 where the atom is a symbol); the runtime interns each symbol with its `gensym` in the block's symbol table (a full table posts `pdlang: symbol table full, '<text>' not interned` and hands `&s_`), then marshals the atoms for the constructor as `pd_typedmess` does. The texts are the module's constants, the loader's realisation of the box (`$0-x` is `1001-x`, an abstraction's `$1` its instance's argument). The entry is new beside the others, none of which changes, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_new_atoms` |
| `pdlang_ext_dsp(void *block, int inst, float *const *vecs, int n)` | per unit, after every box is created: in `pdlang_init`, or, in a patch on the run-time queue, in the first `pdlang_process` call after the load-time messages (as Pd starts DSP after the loadbangs) | the instance's signal vectors (inputs first, then outputs) in the ctx |
| `pdlang_ext_perform(void *block, int inst)` | in `pdlang_process`, once per tick, where an emitted unit body would run | the instance number: the box's position among every external box of the patch (unit, control and mixed alike) in node order, 0 for the first |
| `pdlang_ext_perform_f(void *block, void *ud, outf, int inst)` | in a queue target of `pdlang_process`'s call, in place of `pdlang_ext_perform`, for an instance whose `perform` sends out of a wired message outlet | as `pdlang_ext_perform`, with `outf` the module's outlet hook of `pdlang_ext_call_f` and `ud` its frame: each outlet call of the routine runs its downstream at once. The entry is new beside the others, none of which changes, so `EXTRT_ABI` stays as it is: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_perform_f` |
| `int pdlang_ext_call_fs(void *block, void *ud, outf, post, int inst, int method, int argc, const float *argv, const char *const *syms)` | in a queue target, in place of `pdlang_ext_call_f`, for a call of a message with a constant symbol atom (`pique`'s `list` naming its tables; a module whose calls carry no symbol imports none) | as `pdlang_ext_call_f`, for a message with a symbol atom: atom `i` is the symbol `syms[i]` (looked up in the ctx's symbol table at the call) when that is not NULL, else the float `argv[i]`. `syms` is the module's private constant array of the call's `argc` pointers, `NULL` at a float atom and each name a private constant C string; the bound, the hooks, the method numbering and the result are `pdlang_ext_call_f`'s. The entry is new beside the others, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_call_fs` |
| `int pdlang_ext_call_a(void *block, void *ud, outa, post, int inst, int method, int argc, const float *argv, const char *const *syms)` | in a queue target, in place of `pdlang_ext_call_f` / `pdlang_ext_call_fs`, for a call one of whose arms matches a message's selector (a class whose descriptor has an `outshapes` line: ELSE's `float2bits`; a module whose arms are all matched by count imports none) | as `pdlang_ext_call_fs` (`syms` NULL for a float-only message), with the atom hook `outa(ud, inst, outlet, mode, sel, argc, argv, syms)` in place of `outf`: each message the external sends out of an outlet during the call reaches it with its selector (`sel`, never NULL; `""` for none), its floats (`argv`, 0 at a symbol atom) and, when one of its atoms is a symbol, `syms` (`argc` pointers, NULL at a float atom; NULL when no atom is one); a pointer atom drops the message with the shape post, and a message is clipped to 64 atoms as `outf`'s is. A `pdlang_ext_call_f`, `_call_fs`, `_perform_f` or `_clock_fire_f` nested in the hook keeps its own float hook and restores the atom hook on return. The entry is new beside the others, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_call_a` |
| `int pdlang_ext_clock_fire_a(void *block, void *ud, outa, post, int inst, int n)` | in the queue target of a clock, in place of `pdlang_ext_clock_fire_f`, when one of the target's arms matches a message's selector (a class that sends from its clock a message it kept, the descriptor's `stored clock` line: ELSE's `limit` given a message with a name; a module whose clocks send floats alone imports none) | as `pdlang_ext_clock_fire_f`, with the atom hook `outa` of `pdlang_ext_call_a` in place of `outf`. The entry is new beside the others, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_clock_fire_a` |
| `pdlang_ext_shape_drop(void *block, int inst, int outlet)` | in the module's outlet hook of a `pdlang_ext_call_f`, `pdlang_ext_clock_fire_f` or `pdlang_ext_perform_f`, for a message of floats from an outlet with an arm whose count no arm of that outlet takes (an outlet with no arm calls nothing) | posts `pdlang: <class> outlet <n> emitted a message of an undeclared shape, dropped` to the running call's print hook, once per instance: the line and the flag of the runtime's drop of a message that is not floats, so either drop posts and the other then does not (`ext-outlet-shape`, docs/DESIGN-compat.md). The entry is new beside the others, none of which changes, so `EXTRT_ABI` stays 4: an object that imports it fails to link with a runtime without it, naming `pdlang_ext_shape_drop` |
| `pdlang_extrt_set_print`, `pdlang_extrt_failed`, `pdlang_extrt_inert`, `pdlang_extrt_heap_stats` | only by the host entries below, which the module defines over them | the ctx (set_print) or its `externals` block |

Every call after the start passes the ctx's `externals` block first (`block` above; so do the message and clock calls,
`pdlang_ext_call_f`, `pdlang_ext_call_fs`, `pdlang_ext_call_a`, `pdlang_ext_set_systime`, `pdlang_ext_clock_take`, `pdlang_ext_clock_fire_f`,
`pdlang_ext_clock_fire_a`, `pdlang_ext_perform_f`, `pdlang_ext_shape_drop`): `pdlang_init_blocks`
its own pointer, every other function the block's base pointer it loads from the ctx's hot block (a private function of
the module, `ext.state`), the render ABI its array `ext.block`. The runtime makes that block's state the current one for
the call (the state the m_pd.h functions an external calls, `gensym`, `pd_new`, `outlet_float`, ..., work on) and
restores the caller's on return, so nested calls (an outlet into another box's method) and ctxs of other patches
interleave freely. A block the runtime did not start (never started, or refused: its first word, which a refused start
zeroes, is not the started mark) is the refused state: every call on it does nothing.

- **The names are the runtime's, not the module's:** `--symbol-prefix` does not prefix `pdlang_ext_*`, `pdlang_extrt_*` or an
  external's setup symbol (two modules with different prefixes in one program share one runtime library, each ctx with
  a state of its own). It prefixes the host entries the module defines (`<id>pdlang_ext_set_print`,
  `<id>pdlang_ext_failed`, `<id>pdlang_ext_inert`, and `<id>pdlang_heap_stats`), as every entry point the module defines.
- **What the host does around `pdlang_init`.** A failure in `pdlang_init`'s external sequence does not stop it and is not
  returned: a box whose class the library lacks (`pdlang: <class>: no such class`), whose let shape differs from its
  descriptor (`pdlang: <class>: let shape differs from its descriptor (inlets <..>, outlets <..>)`), whose constructor
  outgrows the runtime's object pool or heap (`pdlang: <class> object pool full (<n> bytes requested), call abandoned`,
  likewise `heap full`) leaves that box inert (it does nothing and its outputs stay zero) and the rest of the patch
  running; a heap smaller than the boxes need is posted at the start (above). Each failure is posted once and counted. The posts
  of `pdlang_init` are made outside any method call, so they reach only the print hook of the ctx: the host calls
  `int pdlang_ext_set_print(void *ctx, void (*print)(void *ud, int level, const char *line), void *ud)` before
  `pdlang_init` (the runtime keeps the hook for the ctx's address, across every later `pdlang_init`; without it those
  posts are dropped; it returns 0 when the runtime's table of 16 hooks is full, a NULL `print` frees the ctx's entry),
  and after it tests `int pdlang_ext_failed(void *ctx)` (the failures of this ctx since its `pdlang_init` began, 0 when
  every external box runs: another ctx's failures are its own) and, per box, `int pdlang_ext_inert(void *ctx, int k)` (1
  when instance `k`, numbered as below, is inert). The three are defined by the object (prefixed under
  `--symbol-prefix`) over the runtime's `pdlang_extrt_*` on the ctx's block and declared by the header `-emit-header`
  writes for a patch with externals (the object never calls them). A post made inside a method call
  (`pdlang_ext_call_f`, a clock callback) goes to that call's hook, the module's, which forwards it to
  `pdlang_host_print` (label `pdlang_post`, the line its one atom).
- **The `externals` block.** The runtime's state for the ctx (its header, object pool and the clock, class, method,
  instance, symbol, inlet and outlet tables; docs/DESIGN-extrt-host.md 1.1) is a block of the ctx's block table named
  `externals`, always a block of its own whatever its size (a few KB for most patches). Its size is the runtime's
  `extrt_block_bytes` of the patch's counts (`struct pdlang_ext_counts`: the eleven sizes of those tables), which the
  compiler computes with a mirror of the runtime's layout for the target it builds for: the seven pools past the heap
  count (which is the heap's minimum, below, and sizes nothing in this block) from the
  descriptors, and the symbol table, its characters and the perform chain words of one instance at the values of the
  target's library (256, 4,096 and 160 native and wasm32; 128, 1,024 and 24 thumbv7em). The mirror holds for the runtime
  built by `externals/build.sh` for x86-64 and the other LP64 hosts (aarch64: the same record sizes are assumed, not
  measured), wasm32 and thumbv7em; `make -C tests extlib` checks it against the runtime on the three targets. Its access is
  `PDLANG_ACCESS_SAMPLE` with `per_sample` the number of the patch's boxes the runtime performs (a unit or mixed class,
  whose `perform` reads its object every tick: an estimate, no descriptor records how often a class reads its memory),
  and `PDLANG_ACCESS_CONTROL` with `per_sample` 0 in a patch of control classes only. `pdlang_init` passes it with its
  size and the counts to `pdlang_ext_start_block`, which zeroes it, so its contents before init are irrelevant like any
  block's. The header gives its index and the counts (`#define PDLANG_EXT_BLOCK <i>`, its size `PDLANG_BLOCK_<i>_SIZE`;
  `#define PDLANG_EXT_COUNTS {...}`, in the struct's field order) and declares the struct with the start. The render ABI
  (`pdlang_render`), which has no blocks, starts the runtime the same way on an array of the module (`ext.block`, private,
  zero-initialised, 16-aligned, of the same size for the same counts): the one global a render-ABI module with externals
  defines. The runtime library holds no state and no pool of its own (`externals/extrt/extrt.c`: the setup pool, the
  builtin symbols and the host's hooks are its only storage), so the header gives no pool lines and one library of a target
  serves every patch.
- **The heap, the host's.** Every external box of the ctx allocates from one heap (its constructor, methods, `dsp` and
  `perform`), which the host gives `pdlang_init_blocks` (`heap`, `heap_bytes` bytes at an address 16 divides), so a host
  can put it in slower memory, an SDRAM, and keep the `externals` block, a few KB, in fast RAM, and can give more than the
  minimum so messages of run-time sizes allocate. The minimum is `uint32_t pdlang_heap_size(void)`, a constant of the
  object and the count `heap_bytes` (the header's `PDLANG_HEAP_SIZE`): each box's heap (`heap_ctor` for its arguments,
  grown by the constant messages of a method with a `msgheap` rule, plus `heap_msg`, docs/DESIGN-externals.md 1.1b;
  `choice` 16 + 16,384, ELSE's `comb.rev~` 768,080, cyclone's `scale` 48, ELSE's `mov.avg~` given `size 400` 3,264)
  rounded up to 16 and added, plus, when more than one box has a heap, the constructor's heap of each box a constant
  `peak` message grows past it, rounded up to 16 (its `realloc` may hold the old block beside the new one); 0 for a patch
  whose boxes have no heap. `pdlang_init(ctx, sr)` gives a heap of exactly the minimum after the last block
  (`pdlang_ctx_size()` counts it). `pdlang_init_blocks` hands the heap to the start, which lays it out from its first
  address 16 divides in whole 16-byte units, so its contents before init are irrelevant; a heap below the minimum (NULL
  and 0 is a heap of 0 bytes) is still used: the start posts `pdlang: the externals heap is <n> bytes, the patch's boxes
  need at least <m>` to the ctx's print hook and `pdlang_ext_failed(ctx)` counts 1, a box whose constructor the rest
  cannot hold is inert (posted and counted), and a constant message that does not fit is dropped as at run time. A
  method call that needs more than the heap has free is dropped and undone (the box keeps the struct and the blocks it
  had), posted and counted. The render ABI gives the heap an array of the module (`ext.heap`, private,
  zero-initialised, 16-aligned, of the minimum). `int32_t pdlang_heap_stats(void *ctx, pdlang_heap_stats_t *stats)`,
  defined by the object (prefixed under `--symbol-prefix`) over the runtime's `int pdlang_extrt_heap_stats(void *block,
  struct pdlang_heap_stats *stats)` on the ctx's `externals` block, fills `{size, in_use, peak, failed, dropped}` (the
  bytes allocations come from, those allocated now, the most allocated at once, the allocations refused, the method
  calls dropped for the heap) and returns 1, or zeros and 0 for a block the runtime did not start; called between
  process calls, from the thread that calls them. The object of a patch without C externals defines `pdlang_heap_size`
  as 0 and `pdlang_heap_stats` as a stub that fills zeros and returns 0 ("Entry points").
- **Many ctxs with externals per process.** Each ctx's runtime state is its own `externals` block, which every call
  names, so ctxs of several patches (each under its own `--symbol-prefix`) and of one patch several times run in one
  process, interleaved call by call, each rendering what it renders alone (lifetime rule 5 for threads;
  `externals/test_extrt_two.c`, `make -C tests extlib`). The state keeps the addresses of the vectors it was given, so
  the ctx (each of its blocks) must not move or be copied after `pdlang_init`. What a class keeps in its own statics is
  the process's, set by the setup each `pdlang_init` runs: a class that reads at run time a symbol or class pointer its
  setup cached sees the one of the ctx started last (`bob~`, `choice` and `lrshift~` read none). A patch holds at most 32 classes, 128 instances and 256 inlets
  and 256 outlets (the compiler's caps, `ext_boxes` in `crates/pdlang-control/src/control/ext_q.rs`; the lets
  are the inlets `inlet_new` / `floatinlet_new` / `signalinlet_new` make, so every inlet but a box's first, and the outlets
  `outlet_new` makes); its `externals` block holds as many as its boxes use. A patch with one box of each of 31 of the 35 lowered unit classes and `choice` uses 32 classes,
  the class cap, and 32 instances; the 56 lowered classes together (35 units and 21 control classes) do not fit one patch (the 35 unit classes alone are
  past the 32 classes). The caps are enforced at build time,
  per patch, not per library: the compiler refuses the box that takes a table past its size, naming the table and the count
  (`a patch with 129 C external instances is not lowered ...: the externals runtime's table of C external instances holds 128 per patch`;
  likewise `classes`, `inlets` and `outlets`; the outlet table is reached by `svf~`, which has four outlets: 64
  boxes use 256 entries and the 65th is refused at 260; `peak` and `trough` have three: 85 boxes use 255 and the 86th is refused
  at 258, and two-outlet classes fill it with 128 instances exactly, as two-inlet classes (`bob~`) fill the inlet table). The lets are counted from the
  descriptors' `inlets` / `outlets` lines (`externals/descriptors/<class>.desc`), which the constructor's own calls
  produced.
- **Order of `dsp` against `loadbang`:** `pdlang_init` runs every `dsp` before any message of the patch is delivered. Pd's
  own order is unmeasured (DESIGN-externals.md U10); none of the lowered classes depends on it.
- **One numbering of all external boxes.** The instance number of a box is its position among every external box of the
  patch in node order, the same in `pdlang_ext_new_floats` / `pdlang_ext_new_atoms` (creation order), `pdlang_ext_dsp`, `pdlang_ext_perform` and the
  `inst` of `pdlang_ext_call_f`. A unit box whose outlets nothing reads is created but has no `dsp` call and no
  `perform` (its `perform` would have no effect these classes could show); a unit with no signal outlet is a sink and
  always has both (next item).
- **A sink unit (`avg~`, a signal inlet and no signal outlet) is called every tick.** No tree reads it, so the resolver
  adds it to the units itself: it has its `unit<K>_in0` vector (the zero vector when nothing is connected), no output
  vector, and one `pdlang_ext_perform` call per tick in the segment of its level, in Pd's DSP order among the other
  units of that segment where the order is modelled. The patch is cut like any patch with a unit, even when the sink is
  its only unit. Its message side (`avg~`'s `bang`) is a control call of the same instance, `pdlang_ext_call_f` as for
  `choice`; the ctx gains no cell for it (the sums live in the external's own struct in the runtime heap).
- **A float into a signal inlet is that inlet's constant signal; another message into the main inlet is a method
  call.** Pd's `inlet_float` on a signal inlet (`src/m_obj.c` at f009fd8d, lines 126-131) sets the scalar the inlet reads
  when nothing is connected, for the main inlet (`CLASS_MAINSIGNALIN`) and for each `inlet_new(.., &s_signal, &s_signal)`
  alike. The lowering gives such an inlet the message-driven `sig~` the FFT units get, so `bob~`'s three inlets take
  floats. A main inlet that a class declares with a `signal` method instead (the descriptor's `methods` holds `signal`
  and no `float`: cyclone's `trunc~`, `avg~`, `delta~`) has no scalar: a float into it is a call like the messages
  below, which the queue gives to the class's list method or answers with Pd's `<class>: no method for 'float'` post
  (`pd_defaultfloat`), and the inlet reads 0 or its signal connection. A message into the main inlet that is not a float (`saturation 3`, `clear`, `set 2`, a bang from a
  `loadbang`) is a call of the C class's method on the run-time queue, the same `pdlang_ext_call_f` of the unit's own
  instance a control class gets (below), with the method index and float arguments picked by Pd's rules; it runs in
  control time before the next tick's `perform`, as Pd's `sched_tick` runs the messages due before `dsp_tick`
  (`src/m_sched.c`), so that tick's signal sees what the method changed. A unit's signal outlets are not arms of the
  call. A message the class has no method for (`clear` into `lrshift~`, a bang into `delta~`) calls nothing: the queue
  posts Pd's `<class>: no method for '<selector>'` (`pd_defaultanything`) as an `error` print. Any message into a
  control inlet of a unit (a `floatinlet_new` inlet, `c:float`: `lastvalue~`'s) is the queue's write into the object, as
  for a control class. Still refused, naming the class: a message with a symbol argument (`set foo`; run-time symbols
  into C externals are not lowered), a message that is not a float into a signal inlet past the first (Pd's inlet
  posts `inlet: expected 'signal'`), and a float or list of floats that reaches a `CLASS_MAINSIGNALIN` main inlet beside a
  method call of the same message box (`saturation 2, 0.5`: Pd sets the scalar, which the queue does not). A float into
  such an inlet that also has a signal connection keeps the control check's refusal (`... into the signal-only object
  ...`). The exception is the main inlet of a class with a float method
  (`change~`, `overdrive~`, `mstosamps~`, `sampstoms~`: the descriptor's `methods` holds `float`): a float there is a call of
  that method, not a constant signal, so any edge into inlet 0 that is not a signal is refused naming the class (`... into
  `change~` (node N) inlet 0: the main inlet of `change~` has a float method ... not lowered yet`), and so is an edge out of
  the control outlet of `mstosamps~` or `sampstoms~`, which only that method sends from.
- **A creation argument that is an inlet's scalar is that inlet's constant signal.** A constructor that gives a signal
  inlet its first value (`maximum~ 5`: `pd_float` on the inlet it made) has it in the descriptor's `inlet_scalars` line
  (docs/DESIGN-externals.md 1.4). The runtime drops that float at run time, so the lowering makes it: an inlet nothing
  reaches whose scalar is not 0 is fed a constant `sig~` of it (a creation argument, or the class's default: `degrade~`'s
  ratio is 1 and its bit depth 24 with none), and the `sig~` a float message drives starts at it instead of 0. A signal
  connected to the inlet replaces the scalar, as in Pd. The module gains no import.
- **Creation arguments:** a class whose constructor lists `A_GIMME` (`phasewrap~`) takes any atoms unchecked, and a class
  with no creation type drops every argument as Pd does (`trunc~ 3`, `delta~ 1 2`). A box whose arguments are floats is
  created by `pdlang_ext_new_floats`, one with a symbol argument (`rescale -exp 4 0.1 5`, `white~ -seed 1`) by
  `pdlang_ext_new_atoms`. A symbol is refused where a positional rule of the descriptor reads a float (an
  `inlet_scalars` `arg<j>` entry or `arglast`, a `letvalues` entry, a `multiout` `arg<i>` entry: the generator measured
  them with float atoms; `... has the symbol `foo` at creation argument 1: its descriptor's ...`), and a flag `-<sel>`
  of a `multiout` `v:<sel>` entry followed by a value above its bound or by no float (`white~ -ch 2`, `xselect.mc~ -n 2`).
- **Control-only externals (a descriptor with no signal let: `choice`, and cyclone's (`--ext-path`) `acos` `asin` `acosh`
  `asinh` `atanh` `cosh` `sinh` `rdiv` `rminus` `mean` `accum` `peak` `trough` `poltocar` `cartopol` `split` `maximum` `minimum`) add no ctx state but their share of the
  `externals` block and of the heap.** The class has no unit, no signal vector and no queue cell: its object is in the
  `externals` block and its heap is its share of the host's heap (above), and the rest of the ctx
  layout is that of the same patch without the box. `pdlang_init` makes the instances
  (`pdlang_ext_start_block(block, bytes, &counts, sr, ctx, heap, heap_bytes)`, `pdlang_ext_setup(<class>_setup)` once
  per class, then per box in box order `pdlang_ext_new_floats(...)`, whose order is the instance
  number a call names; a patch that also holds a unit external numbers all the boxes together and the units' `dsp` calls
  follow the creations). A box's share of the heap is the descriptor's `heap_ctor` for its creation arguments, grown by
  the constant messages of its `msgheap` methods (docs/DESIGN-externals.md 1.1b), and `heap_msg` (`choice`: 16 + 16384):
  a message that needs more than the heap has free is dropped and undone with one post. Each message into the box is one `pdlang_ext_call_f(frame, outf, post, inst, method, argc, floats)` from
  the dispatch: `frame` is a three-word record on the stack (`base`, the host's `pctx`, the dispatch's `ts`) that the two
  internal hooks read, `outf` runs the downstream of the outlet the external sent a message of floats out of before the method
  goes on (depth first; the arm that runs is the one whose outlet and number of floats match the message: one float for a
  `c:float` outlet, N for a `c:list<N>` one, `linedrive`'s `c:list2` and `scale`'s `c:list1`; a message from an outlet
  with an arm that matches none of them is dropped and `outf` calls `pdlang_ext_shape_drop(block, inst, outlet)`, which
  posts `pdlang: <class> outlet <n> emitted a message of an undeclared shape, dropped` once per instance, the line and
  flag of the runtime's own drop of a message that is not floats; an outlet with no arm is silent), and `post` hands each `post` line to the host's print hook as a print labelled `pdlang_post` with the line
  as its one symbol atom. The module imports `pdlang_host_print` for it, so a patch with such a box needs the print hook
  linked, as for a `[print]`. The runtime holds one global state, so the same one-ctx rule applies.
- **The `method` of `pdlang_ext_call_f` is part of the ABI** (the module's call and the runtime's `pdlang_ext_call` agree on
  it; `QStmt::ExtCall::method` in `crates/pdlang-control/src/control/queue.rs`): 0 to 4 are the class's `bang`, `float`,
  `symbol`, `list` and `anything` slots and `5 + i` the `i`-th entry of its method table (a method past the table is
  refused with a return of 0); from `1 << 30` (`EXT_INLET_METHOD`, `PDLANG_EXT_INLET_METHOD` in the runtime) up to `1 << 31` the
  call is a **write into an inlet**: `method - (1 << 30)` is the inlet (the descriptor's numbering: the object's own first
  inlet is 0, so a write names an inlet from 1 on) and `argv[0]` the float, which the runtime passes to the inlet as a `float`
  message does in Pd. A `floatinlet_new` inlet (the descriptor's `c:float` past the first inlet: the right inlet of `rdiv`,
  `rminus`, `poltocar`, `cartopol`, `maximum` and `minimum`, both of `split`) stores it in the object's slot (`src/m_obj.c:247-250`) and no
  method runs, so the call sends nothing out of an outlet and the statement has no arms; any other inlet handles it as the
  runtime's `inlet_recv` does (the main inlet, and a signal inlet's scalar). The call needs `argc` 1 and a float, and returns 0
  otherwise. A message the inlet would reject in Pd (a bang, a symbol, a list of two or more atoms: `inlet_wrong`, which posts
  and changes nothing) never reaches the call: the queue lowers it to no statement. A method of `(1 << 30) + ((m + 1) << 8) +
  k` (`PDLANG_EXT_PROXY_SHIFT` 8, `EXT_PROXY_SHIFT` in `ext_q.rs`) is a **message into proxy inlet `k`**: the runtime calls
  method `m` (the slots and table entries as above) of the inlet's destination, an object of the proxy class the instance owns
  (the descriptor's `proxy_inlets`), with the call's floats, and returns 0 when inlet `k` is no proxy inlet or `m` is past its
  class's methods. The plain `(1 << 30) + k` keeps its meaning, so the ABI version is unchanged.
  **The message-length bound is part of the call's contract:** one `pdlang_ext_call_f` carries at most 256 floats
  (`EXT_CALL_MAX_FLOATS` in `ext_q.rs`, `PDLANG_EXT_CALL_MAX` in the runtime, kept equal: the runtime's call buffer, on its stack
  because a call inside an outlet hook nests, and cyclone's own bound on a list, `PDCYMAXN` of `maximum` and `minimum`). The
  compiler refuses at build time a message that would call a method with more floats, naming the class and the bound (a list
  of 256 into `maximum` is a call with 256 arguments, 257 is refused); the runtime's `pdlang_ext_call_f` returns 0 and runs
  nothing for an `argc` past it, which only a hand-written host can send: it never truncates, so a call never runs a
  shorter message than the one sent. A message that reaches a method of one float (a list into a class with only a `float`
  method) is no longer than the call, whatever the message's length. **The outlet hook carries at most 64 floats** (`float f[64]`
  in the runtime's `emit`, `LIST_OUTLET_MAX` in `ext.rs`, kept equal): a message out of an outlet is clipped past them, so the
  descriptor's `c:list<N>` outlet type is refused for an N above 64 and the generator refuses a list outlet that sends more.
  `EXT_CLOCK_METHOD` (`1 << 31` and up) names a
  clock of the instance and is `pdlang_ext_clock_fire_f`'s call, not `pdlang_ext_call_f`'s. hvcc mode has no external, so
  none of this reaches its output.
- **A C external with a clock (`peakamp~`) adds queue state.** Each `clock_new` of an instance (the descriptor's `clocks`,
  numbered in creation order) is one state cell of the queue (`QueuePlan::ext_clocks`, appended after the cells that exist
  without it) holding the clock's pending node's index plus one as an f32 (0 = not set), one dispatch target that fires
  the clock, and two queue nodes in the capacity (the pending one, and the running one while its callback sets the clock
  again); a patch with no external clock has none of them. Three more runtime entries
  carry the clock path, all called only in a patch with such a box: `pdlang_ext_set_systime(double units)` before each
  `perform` (the tick end `A` in Pd time units) and each call or firing (the dispatched node's time), so `clock_delay` reads
  Pd's logical time; `pdlang_ext_clock_take(int inst, int n)` after each of them, which returns -1 when the external did not
  touch clock `n`, -2 when it unset it and else the delay in Pd time units until it fires, and clears that record (the
  module then takes the pending node off the queue's list and queues a new one at `time + delay`: Pd's `clock_set` unsets
  first); and `pdlang_ext_clock_fire_f(frame, outf, post, inst, n)`, the firing's own call, which runs the callback with
  the hooks of `pdlang_ext_call_f`. Every `perform` that sets a clock does it at `A`, so with delay 0 the node runs at the
  next tick start, before that tick's signal, ordered among the due nodes by time and then insertion; a host message at
  that tick start runs first (`pdlang_q_ins_host`'s rule, extended to a patch with an external clock).
- **Not Pd's built-in classes:** a lowered cyclone class is looked up by the loader like any non-vanilla name, so a
  `<class>.pd` abstraction on `-I` is inlined in its place (a vanilla class such as `lrshift~` is never inlined). hvcc mode
  refuses the cyclone classes as unknown ones.

## Why it is bit-identical to `pdlang_render`

- `pdlang_init` runs the **unchanged** init instruction sequence (same f32/f64 op
  order, same intrinsics, same folded noise seeds). Only where each value is stored
  changes: ctx slots instead of allocas.
- Each k-rate constant is stored to its slot as the exact f32/i32 value, and
  `pdlang_process` loads it once per call. A store/load round trip is exact.
- `pdlang_process` runs the SAME per-sample body (`emit_block_loop`, shared with the
  render path) with `block_base = 0`, `bs = n`. No arithmetic is added or reordered;
  0 fast-math flags.

## ARM (thumbv7em-none-eabihf, cortex-m4): hard-float ABI, FPv4-SP-D16

`render-emit-ctx-arm` (and `render-emit-mul-arm`) emit through
`lib.rs` `emit_arm_object` = `emit_object_for_triple(.., ARM_TRIPLE
"thumbv7em-none-eabihf", ARM_CPU "cortex-m4", ARM_FEATURES "+vfp4d16sp")`. The
object is a true **Cortex-M4F** object:

- **AAPCS-VFP (hard-float) calling convention**: `sr` (double) arrives in `d0`
  (`pdlang_init`: `vmov rX, rY, d0`), `out` in `r0`, `n` in `r1`; the object
  carries `Tag_ABI_VFP_args: VFP registers`.
- **FPv4-SP-D16 instructions only**: `Tag_FP_arch: VFPv4-D16`,
  `Tag_ABI_HardFP_use: SP only`; 0 `.f64` instructions and 0 `d16`–`d31`
  references. The k-rate f64 math in `pdlang_init` (`2^32/sr`, the coefficient
  formulas) is lowered by LLVM to libgcc soft-double calls (`__aeabi_ddiv`,
  `__aeabi_dmul`, `__aeabi_d2iz`, `__aeabi_d2f`) — IEEE-754 correctly-rounded, i.e.
  the same values as VFPv4-D32 double instructions. The per-sample loop is
  f32-only.

Link with the OWL flags: `arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb
-mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs <host.c> <obj> -lm` (`-lm`
because patches with bp~/hip~/lop~ call `cosf`/`fminf` etc. at init).

LLVM's `Triple` constructor parses an UN-normalized string positionally (arch-vendor-OS-env),
so `emit_object_for_triple` normalizes the triple (as `llc -mtriple` does) to
`thumbv7em-none-unknown-eabihf`, whose environment gives the hard-float ABI; the module is
stamped with that normalized string (`wasm32-unknown-unknown` is already normalized).
LLVM's `+vfp4` feature means VFPv4-**D32 with double precision**, which a Cortex-M4F
lacks; `+vfp4d16sp` (= the cortex-m4 default FPU) is its FPU.
Not run on hardware or an emulator (no `qemu-system-arm` here).

## Maths imports: `-fmath=host`

With `-fmath=host` (any mode, any target) the object DECLARES, never defines, one host function for each
transcendental maths function it calls, and calls it where the default build calls libm or an LLVM maths intrinsic:

```c
float  pdlang_<name>f(float x);            /* for <name>f and llvm.<name>.f32 */
double pdlang_<name>(double x);            /* for <name>  and llvm.<name>.f64 */
float  pdlang_powf(float x, float y);      double pdlang_pow(double x, double y);
float  pdlang_atan2f(float y, float x);    double pdlang_atan2(double y, double x);
```

`<name>` is one of exp, exp2, expm1, log, log2, log10, log1p, pow, sin, cos, tan, asin, acos, atan, atan2, sinh, cosh,
tanh, asinh, acosh, atanh, cbrt, erf, erfc (`pdlang_codegen::compile::hostmath::HOST_MATHS`; the intrinsics are those of
`HOST_INTRINSICS`). Each must return what the libm function of the same name returns, or the host's approximation of it.
The declarations carry `nounwind willreturn nofree nosync memory(inaccessiblemem: read)`: the host's function may read
memory the object cannot see (its own tables) and must not write memory the object can see, `errno` included, unwind,
or block. The calls run inside `pdlang_init` and `pdlang_process` (coefficients, control maths on the run-time queue,
per-sample kernels), on the caller's thread. Values the compiler computes while compiling (the static start-up schedule)
never call the host. `pdlang.h` declares every import; `-emit-header` lists each one the object calls, after the hooks; the object leaves each
undefined, so a link without them fails with the names. `examples/host-c/hostmath_libm.c` defines every one as its libm
function (the output is then the default build's, byte for byte: the `-fmathhost` rows of `tests/cases/hostmath.mk`).

## Control output: the `pdlang_host_print` import

A module whose static control schedule contains a `print` (hvcc `HLangPrint.py` → `__print`,
`ControlPrint.py:46-47` `cPrint_onMessage(_c, m, "<label>")`) DECLARES — never defines —

```c
typedef struct { uint32_t type; /* 0 bang, 1 float, 2 symbol */ float f; const char *s; } pdlang_atom;
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples,
                       const pdlang_atom *atoms, int32_t n);
```

- **Additive.** The declaration (and its rodata) is emitted ONLY when a `print` op exists; no
  other module has them. `pdlang_init` / `pdlang_process` keep their
  signatures; the host resolves the symbol at link time (native: the host object; wasm32: the shim,
  linked by wasi-sdk, so it is not an import of the final wasm module; thumbv7em: the firmware).
- **Arguments.** `ctx` = the pointer the host passed to `pdlang_init` (ctx ABI) or NULL (the
  `pdlang_render` ABI has no context). `label` = hvcc's label: the RAW text of `print`'s first arg
  token, default `print` (measured: `print 012` → `012`, `print 1.50` → `1.50`, `print x y` → `x`).
  `atoms[0..n)` = the message, n ≥ 1, compile-time constants in private rodata: floats rounded to
  binary32 exactly as hvcc's `{float}f` literal; symbols (`symbol`, `dog`, `$`, `stop`) as
  NUL-terminated strings. A run-time symbol (libpd / pdlang mode run-time queue, docs/DESIGN-symbols.md) is a `type 2`
  atom whose `s` points into the plan's symbol table, private rodata `pdlang_qsyms` (its strings) and `pdlang_qsymoff`
  (one `u32` offset per id), emitted only when such a symbol is printed: no ctx word. The struct is laid out by LLVM's data layout = the target's C ABI
  (16 bytes on x86-64, 12 on wasm32 / thumbv7em). `ts_samples` = hvcc's message timestamp; today
  always 0 (see scope). Under `-fcompat=libpd` every path's `ts_samples` is instead Pd's logical time while
  the print runs, `floor(s * 64 / TPT + 2^-7)` (docs/DESIGN-pd-ticks.md "`print` time as built"; the timed path
  keeps it in the libpd-mode-only per-event tables `tev_pts` / `tdv_pts`), not the delivery sample.
- **When.** From `pdlang_init`, for the loadbang instant, in hvcc's synchronous depth-first dispatch
  order (trigger outlets right to left), interleaved with the schedule's other ts-0 state updates.
  hvcc delivers the same messages in its FIRST `process()` call, before sample 0; the trace is
  identical because the text depends only on (label, atoms, ts).
- **Formatting is the host's** (the module never formats text: no libc `snprintf` on Cortex-M).
  hvcc's text, op for op, is `tests/tools/pdlang_print_shim.c`: `printf("[@ %.3f] %s: %s\n",
  (float)(1000.0*ts/sr), label, <atoms joined by ONE space: "bang" / "%g" of the f32 / "%s">)`
  (`tests/src/test_control.c:25-27`, `HeavyContext.hpp:38`, `HvMessage.c:161-201`).
- **No dac~.** A patch with no `dac~` compiles in every mode and renders silent stereo (+0.0), as
  Pd runs it: its signal objects reach no output channel (none is written), and its control part
  runs as usual (prints, host sends, MIDI, GUI values). hvcc's `test-empty_patch` (no nodes; hvcc
  builds a `nodsp` context and its trace is empty), `test-hanging_binop` (a print that nothing
  reaches), `test-clip` and `test-tabwrite` (signal objects only) are such patches; the module
  exports the usual entry points. Whatever refuses such a patch (the control plan, the run-time
  queue, the signal lowering) reports its own text, located at its box; one hvcc-mode shape keeps
  a refusal of its own: a `bang~` only the run-time queue builds, when the queue refuses the patch,
  reports the queue's text (the static schedule's plan holds no `bang~`). A patch with a `print`
  op may also have a `dac~` with no connected inlet; without one (or a host send) that `dac~` is
  refused (`no-output`).
- **Non-finite argument text:** `inf` / `infinity` / `nan` creation-argument TEXT (any case, signed) where
  hvcc expects a float is refused before lowering (`pdparse::check_nonfinite_args`; hvcc fails at
  generation). Numeric overflow (`1e39` -> +inf) is a number and stays accepted (`s3_b34_overflow_ok`).
- **Timed prints:** a `print` reached from a `del` / `pipe` / `timer` dispatch is lowered by the timed
  path (cells 4m-4q above): called from `pdlang_process` with the message's own `ts_samples`, not from
  `pdlang_init` (in the pd modes at the start of the tick holding its Pd time, reporting rule P's stamp).
- **Deferred prints:** a `print` behind a `receive` that a `list store` `send` reaches is called at the first sample of the
  NEXT block with the start of the block the send was made in as its `ts` (cells 4qa-4qe): the only print whose
  calls depend on the host's block size (hvcc's do too).
- **Run-time queue prints:** a `print` reached from a run-time-queue dispatch (`metro`, control `line`, a self-rearming
  `del` / `pipe`; cell group 4r) is called from `pdlang_process` with the message's own `ts_samples`; its float
  atoms are run-time f32 values (an entry-block `pdlang_atom` array filled per call).
- **The static schedule's dispatches (libpd / pdlang mode):** a `print` a scheduled `del` bang or a control
  `line`'s grain tick reaches, in a patch no other route lowers (e.g. a dispatch that also drives a signal object), is
  called from `pdlang_process` by the dispatch's case of the dispatch switch, its `ts_samples` the dispatch's own
  (rule P: libpd mode the sample of its Pd time, pdlang mode of its sample-clock time), set at init in one i32 state
  cell per dispatch that prints (`ctl_pts<d>`; docs/DESIGN-control-runtime.md, the static schedule's print rule).
- **Scope (refused, hard errors):** a `print` reached from a scheduled `del` bang in an hvcc-mode patch the
  timed path does not lower (e.g. a dispatch that also drives a signal object), a label with `$`, backslash or quote
  (`herr39_e04`), a symbol atom in a message box that can reach anything but a `print`
  (`herr39_e03`), and everything the static schedule already refused.
- **Known gap:** the signal sweep's render shims do not define the hook, so a print + signal patch
  is not a `tests/corpus/corpus.txt` row (its link would fail); its trace and its audio are gated by the
  compliance suite's row `ctlprobe-p3_order_width_dac-hvcc` (`tests/cases/ctlprobe.mk`, `trace` and `exact` vs
  hvcc's own C, through `tests/host.c`, which defines the hook).

## `print~`: the `pdlang_host_print_str` import (libpd / pdlang mode)

A module with a `print~` (the run-time queue's `QSnap::print`, above) DECLARES — never defines —

```c
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);
```

- **Additive.** The declaration, `pdlang_fmt_g4` (the internal `%.4g` formatter) and the kernel exist only in a module
  with a `print~`; no other module has them. A host defines the hook only to link a patch that uses
  `print~`. hvcc mode lowers no `print~` (hvcc rejects the class). The name is never prefixed (`--symbol-prefix`).
- **Arguments.** `ctx` is the pointer the host passed to `pdlang_init`. `ts_samples` is the sample count of the tick's
  end (`64 (k + 1)` for the tick `k`), in the unit of `pdlang_host_print`'s `ts_samples`; at 48 kHz the first tick's
  is 64, 1.333 ms. `s` is a NUL-terminated string valid only during the call (it is in the module's ctx: copy it to
  keep it): `label:` and a newline, then eight rows, each the eight values of the tick's 64 samples, every value
  `%.4g` followed by two spaces, and a newline after the eighth. That is nine lines, each ended by `\n`, exactly the
  console lines Pd's `print_perform` posts (`startpost("%.4g  ")`, `endpost()`; pdlang's signals are mono, so there
  is no `channel N:` line). `label` is the creation argument, `print~` when there is none (or the float 0); a
  nonzero float is refused by name, as Pd refuses to create the box.
- **Formatting is the module's.** `%.4g` is glibc's text byte for byte for every binary32 (`nan` with the sign of the
  value: `nan` or `-nan`; `inf`, `-inf`; a subnormal as `1e-40`), built in integer arithmetic: no libc, no libm, no
  `double`, no allocation. The longest value is 10 bytes (`-1.234e+38`), so the text is at most `len + 2 + 8 * 97
  + 1` bytes. A host that prints the text prints each line as it prints a control `print`'s: the harness shims print
  `[@ <ms>] <line>` per line (`tests/tools/pdlang_param_shim.c`).
- **When.** The call is made from `pdlang_process`, once per armed tick, at the tick's last sample, after every control
  line of the tick (a message handled in the tick's start, or, in pdlang mode, at its own sample, has already
  armed it). Several `print~` post in Pd's DSP order (the last created first when they share a source). A message that
  arms the count during tick `k` posts the block of tick `k`: a `del 10` bang (sample 480, in tick 7) posts at 512
  the samples 448 to 511. Do not call `pdlang_send` or `pdlang_process` from inside the hook.
- **Cost** (thumbv7em, cortex-m4, `-fcompat=pdlang`, a patch on the run-time queue with and without one `print~`):
  `.text` + 2740 bytes, `.rodata` + 56 bytes (the `5^0 .. 5^13` table), the only new undefined symbol
  `pdlang_host_print_str` (no `memcpy`, `memset`, `snprintf` or `__aeabi_*` call is new); wasm32 `CODE` + 2984, `DATA` + 65;
  x86-64 `.text` + 5056, `.rodata` + 636. One armed tick (64 values, 522 bytes of text) takes about 8.0 us native
  (`-O2`, a hook that only counts); an unarmed `print~` adds the stage store and the tick-end test to each sample:
  about 18 ns per 64-sample tick (71 against 53 ns for a `phasor~ -> dac~` patch).

## Host message input: `pdlang_send` (by descriptor index since host ABI 2)

```c
int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms,
                    const pdlang_atom *atoms, int32_t n);   /* 1 = queued, 0 = refused */
```

hvcc's `hv_sendMessageToReceiver(c, hash, delayMs, m)` for a message of `n` floats (quotes:
`crates/pdlang-codegen/testdata/midiin/hvcc_quotes.txt` [Q1]-[Q7]), addressed by the receiver's index in `pdlang_param_info`'s
table instead of hvcc's hash (docs/DESIGN-host-abi.md sections 4, 5 and 9). The hash-addressed, float-only
`pdlang_send_message` of ABI 1 is no ABI symbol: no module exports it, and `include/pdlang.h` keeps only a source-compatibility
`static inline` wrapper of that name over `pdlang_send` that takes the INDEX and up to `PDLANG_SEND_MESSAGE_MAX` (16)
floats (DESIGN-host-abi.md section 1; it answers 0 for `n` outside 0..16 and otherwise what `pdlang_send` answers). Every
ctx module defines it ("Entry points"); it queues a message only in a patch with a HOST receiver: a patch holding a MIDI
input object (`notein ctlin bendin pgmin touchin polytouchin midiin midirealtimein`), whose every `r` of one of hvcc's
MIDI receiver names (`__hv_notein`, `__hv_ctlin`, ... [C1]) is host-addressed (a user `r __hv_<midi>` alone suffices);
an extern receive ("Host parameters"); and a plain `r NAME` exposed to the host ("Plain host receivers" below: the
public driver and the `render-emit-*` commands expose only the names `--host-receive` lists, every connected one with
`--host-receive-all`). In every other module it is the stub that answers 0 for every call. `pdlang_render` has no host
input: there a host receiver never fires.

- **Receiver identity = the index of its input entry** (type 0, 2 or 4) in `pdlang_param_info`; a host finds it by name
  once after `pdlang_init`. The entry carries no hash: a host ported from hvcc's API looks hvcc's fixed names
  (`__hv_notein`, ...) up by name. The call is a bounds check and a load from a rodata table, one word per descriptor
  entry: the entry's dispatch target and the counts it takes (hvcc mode: a count range; libpd / pdlang mode: a kind
  mask, bit 16 + n for each count n, DESIGN-host-abi.md section 5), or -1 for an output entry. Each atom must be a
  float (`type` 1), whose `f` is copied.
- **Timestamp:** `ts = now + (uint32_t)(max(0, delay_ms) * (sr / 1000.0))`, f64, with `now` = the samples processed
  so far = hvcc's `blockStartTimestamp` between `process` calls [Q1] (a NaN / huge delay is C UB in hvcc; pdlang's
  `fptoui` is not characterised).
- **Queue order:** the message becomes a node of the run-time control queue (4r) (inserted
  directly into the sorted pending list after every node due no later, `pdlang_q_ins`;
  hvcc's `HvLightPipe` buffer is not built: draining it at the next `process` would insert the same nodes in the same
  order, after a copy, so the direct insert is the same order with less work), so it runs at its `ts`, FIFO behind every message already queued for that ts — hvcc drains its input queue into `mq`
  at the start of the next `process()` and `mq_addMessageByTimestamp` is FIFO on ties [Q4] [Q6]; nothing runs between a
  host's call and that next `process`, so the order is the same. The constructor's loadbang (node 0, ts 0) precedes
  every host message at ts 0 [Q2]; probe p54c (a `del 10` queued at ts 0 vs host messages sent at 10 ms with delay 0
  and 5) MATCHES hvcc.
- **Dispatch:** each receiver of the name, in hvcc's receiver order (the bus order), gets the floats as one message
  ([Q3]; probe p54a: two `notein`).
- **What a receiver takes, by `--host-atoms=` (docs/CLI.md; one setting for the build):** at `all`, the default, in
  libpd and pdlang mode each message `[r NAME]` passes on: 1..=M floats (`M` = `--max-host-atoms`, 4 by default), a
  bang, `symbol S` of a symbol the patch knows (atoms `s:symbol s:S`) and each selector of a `route` the receive feeds,
  alone or with 1..M-1 floats (atom 0 the selector), each where the receiver's boxes take it, and a symbol after the
  first atom (`1 x 2`, `foo 1 bar`, at most 4 atoms); in hvcc
  mode a bang into every receiver and, into a receiver whose first-hop boxes are all `[print]`s, any typed element
  list of 1..=4 elements (a bang, float or symbol each; DESIGN-host-abi.md section 2). At `float`, in every mode,
  1..=4 floats only, and a bang only to an `@hv_event` or a plain receiver no one sends to. A symbol atom is one the
  plan's symbol table holds (hvcc mode's: the patch's message boxes' symbols) until the run-time pool (S6).
- **Results:** `1` queued; `0` for an index out of range (negative included), an output entry's index, an atom that is
  not a float (a symbol the receiver has no arm for, or one the plan's symbol table lacks; a bang atom: a bang is `n ==
  0`, and Pd's messages hold no bang atom; in hvcc mode a bang element is taken where the receiver has the arm, and
  one bang element is the bang), a count the receiver does not take (1..=4 floats, `HOST_MAX_FLOATS`: the
  counts the receiver's one dispatch target has an arm for; hvcc would deliver any count — a pdlang limit; `n == 0`, a
  bang: at `--host-atoms=float` only for an `@hv_event` or a plain receiver, at `all` for every receiver, as Pd's
  `[r NAME]` passes one on and hvcc's `hv_sendBangToReceiver` sends one, unless the receiver's bang arm does not compile, which is then left out
  and answered 0, DESIGN-host-abi.md section 2), the entry of a receive
  hvcc delivers to but this plan could not make a host target ("Receives that HAVE an in-patch sender" below),
  and when `K` host messages are already pending, `K` = `--max-host-pending` (256 by default, `HOST_NODES`; unit
  test `max_host_pending_bounds_the_pending_host_messages`, row `phab_pend` at `K` = 4 in every mode) (hvcc returns false when its 11 KB input ring buffer is
  full; the capacities differ). hvcc's `1` for a hash no receiver has (it queues the message and drops it at the drain,
  [Q3] `default: return;`) has no counterpart: such a name has no entry, so a host has no index to send to (the suite's
  `tests/host.c` skips such a hash event and counts it on stderr). A message of more than `N` atoms is refused, `N` =
  `--max-host-atoms` (4 by default, 1..12; docs/CLI.md): at `N` > 4 a receiver takes lists of up to `N` floats and a
  selector with up to `N` - 1 floats (unit test `max_host_atoms_takes_a_selector_past_4_atoms`; rows `phab_list6` at
  `N` = 8 in every mode, `phab_list6d` at the default, its 6-atom events refused), while a message with a symbol after
  its first atom and hvcc mode's typed element lists stay at most 4 atoms. hvcc mode's typed elements into a receiver
  feeding anything but `[print]`s and a pd-mode `list`-led message are refused. Unit tests `host_send_results_and_bound` (the reference machine),
  `jit_equals_reference_host_input`, `crates/pdlang-codegen/src/lower/abi/send_index_tests.rs` (`--host-atoms=float`:
  `host_atoms_float_takes_floats_only`) and `midi_index_tests.rs` (hvcc and pdlang mode); `cases/hostabi.mk`'s
  `phab_range` / `phab_outidx` hold the refusals of an index out of range and of an output entry, `phab_h3bang` a bang
  into a plain `@hv_param` receive, `phab_h3sym` / `phab_h3route` / `phab_h3notab` `symbol S`, selectors and unknown
  symbols, and `phab_h3float` the `float` build (libpd and pdlang mode).
- **Contract:** call it between `pdlang_process` calls (not from inside `pdlang_host_print`: hvcc would stamp such
  a message with the block start and run it next block, pdlang with the current sample — not modelled); not
  thread-safe per ctx (rule 5).

### The hosts in the tree

The MIDI input names (`__hv_notein`, ...) have type-4 entries like any other host receiver ("Host parameters"), so a MIDI
message is sent to the index of its receiver's entry (`notein`: the floats note, velocity, 0-based channel to
`__hv_notein`). Every host in the tree sends through `pdlang_send`: the suite's `tests/host.c` (an event by name to its
entry's index, an event by hvcc hash to the index of the input entry whose name has that hash, one whose hash no entry has
skipped and counted on stderr, as hvcc drops it), `tests/tools/pdlang_param_shim.c`, `tests/tools/pdlang_midi_shim.c`,
`tests/tools/owl/pdlang_owl_shim.c` (each `send <hash>` line to the index of the input entry
whose name has that hash, so their Python drivers write hashes) and `examples/host-c/main.c` (by the index of its `Freq` entry, once through
`pdlang_send` and once through the `pdlang_send_message` wrapper). The OWL wrapper (`PdlangPatch.cpp`) does the same lookup for `Channel-A` / `Channel-B` (`tests/tools/owl/README.md`).
Each of these hosts that takes a hash computes hvcc's hash (`hv_string_to_hash`, MurmurHash2 [Q7]) of every entry's name
once, with its own copy of hvcc's function, as it also does to print the trace and descriptor lines the harness compares
with hvcc's. The hash is no part of the ABI; inside the compiler the control layer and the reference machine still key a
host receiver by it, as hvcc does (hvcc's MIDI input hashes are test_midi.cpp's, `HV_HASH_NOTEIN 0x67E37CA3` [D4];
unit test `midi_receiver_hashes_are_hvccs`).

**Layout (cell group 4r, additive).** In a queue patch with host targets the node count is `N = S + 1 + F +
K` (S = the delay slots, 8 x D in hvcc mode; `K` = `--max-host-pending`, 256 by default), the payload width `P >= M + 1`
(`M` = `--max-host-atoms`, 4 by default), and ONE word follows the scratch word: `q_hcnt` (u32, pending host messages,
init 0; incremented by a send, decremented when such a node is dispatched). A host message's node holds its `n` atoms in
payload words 0..n and the message **header** in word `M` (`QTarget::host_hdr_word`): `n` in bits 0-7, atom `i`'s kind
in bits `8 + 2i`, `9 + 2i` (0 bang, 1 float, 2 symbol), a bang 0; at `M` <= 4 a symbol atom 0's id in bits 16-31, past
4 in word 0 as its f32 value (docs/DESIGN-host-abi.md section 3, the header after the atoms). Each host receiver is ONE dispatch target: its body
reads the header and branches on it to one arm per message it takes (1 float, then 2..M floats, then the bang of a
receiver that takes one), each arm the message sent into the receives; `pdlang_send` reads the target from its entry's
index-table word, which also gives the counts the target has an arm for (0 for another), and stores the header. Example (measured from the
emitted IR, hvcc mode): verbatim `test-notein.pd` (`tests/patches/hvmidi/hvmidi-test-notein.pd`, D = 0): N = 257, P = 5, 2
dispatch targets (the loadbang + `__hv_notein`), `pdlang_ctx_size()` = **8304** (7280 with a target per float count and
P = 4). hvcc mode adds `q_free` as the block's last word; libpd / pdlang mode
keep `q_free` and `q_hint` in two words of the block; the 256 host nodes are reserved in N
and `q_hcnt` bounds them (the
257th pending send returns 0; unit tests `hvqueue_tests::host_limit_and_pool_reuse` and
`pdqueue_tests::host_limit_and_pool_reuse`). libpd / pdlang mode's direct insert is `pdlang_q_ins` at Pd's
time `A + 14112 * max(0, delay_ms)`; the limits (1-4 floats or a bang, 256 pending, the host receivers) are hvcc mode's.
pdlang mode inserts at the sample-clock time `A + units(max((float)delay_ms, 0))`, the exact ms ("libpd mode: the
run-time queue" below, its pdlang-mode item); the API and its limits are the same.

**pdlang mode: sample accuracy for host messages only (the `sample-clock` deviation).** A host message is sample-accurate: it is set at the sample-clock time of
the next sample to be processed plus its delay, `now + units(max((float)delay_ms, 0) * per)` (`now` = the samples
processed so far), and is delivered at its own sample. A host stamps a message with its position k in the buffer being
processed (the sample a control event belongs to) by sending it after that `pdlang_process` returns with `delay_ms = k *
1000 / sr` (k samples in ms, as a double): it takes effect at offset k of the next buffer, exactly (the 1/128-sample
slack absorbs the f32 rounding of `delay_ms`). The latency is fixed, one buffer: samples are computed up to
offset k without the message, the message is delivered, processing goes on to the next message's offset or the
buffer's end. Messages at one offset keep their send order. `delay_ms = 0` is offset 0 (the next buffer's first
sample). Everything the patch schedules itself (`del`, `metro`, `pipe`, `line`, feedback loops, the static schedule)
follows Pd's tick rule on the sample clock: a message runs at the start of the 64-sample tick that holds its time.
What a host message's body schedules into the tick it runs in (whose start has passed) runs at once, and a patch
message whose time is after a host message still waiting in the same tick waits for it (messages always run in time
order). A host `line~` ramp starts at its offset (`control::PdLine::msg_mid`: from the current output, reaching the
target at the end of its `nticks`-th tick); a `line~` message delivered at a tick start keeps rule L. So with offsets
of zero on tick-aligned buffers pdlang mode's timing is libpd mode's: a host that wants libpd's timing passes, as each
message's offset, libpd mode's delivery sample relative to the buffer (the start of the tick that holds the message's
time). Unit tests `pdsample_tests` (host offsets k = 0, 1, 63, 64, 100 of a 256-sample buffer,
`del`, `metro` over 1100 periods, `pipe`, `line`, `timer`, the static schedule, what a host body schedules, the
`line~` ramp; 48 and 44.1 kHz, every host block size 256 / 64 / 37 / 1). libpd mode keeps Pd's rule: `A` is the last
tick end and delivery is at tick starts (a message at k lands at the start of the tick holding `A + k`). hvcc mode:
hvcc's own sample delivery (`blockStartTimestamp + samples(delay_ms)`).

**Plain host receivers: a `r NAME` that nothing in the patch sends to.** hvcc keeps EVERY receive that has
an outgoing connection as a receiver the host addresses by the hash of its name, `@hv_param` / `@hv_event` or not (quotes
HR01-HR05, HR09, HR10); `getParameterInfo` lists only the externed ones (HR11).
**Which plain receives are exposed** (this paragraph and the next describe the exposed ones): in the public driver and the
`render-emit-*` commands only the names `--host-receive=<name>,...` lists, or every connected one with `--host-receive-all`
(hvcc's and libpd's rule, and the library's default); a value GUI's generated receive with no in-patch sender always is. Any other plain
receive is internal: with an in-patch sender it has no dispatch target and no type-4 entry; with none it never fires, is compiled
as a comment and is warned (`unexposed-receive`, docs/CLI.md). So an exposed receive is a HOST receiver on the ctx ABI, with the same entry point, timestamp, queue order and result codes as
above: one dispatch target taking 1..4 floats **and a bang** (`n = 0`, as an `@hv_event` takes it: hvcc's
`hv_sendBangToReceiver`, HR14 HR15), and at `--host-atoms=all` in the pd modes every message kind above; a descriptor
entry of type 4 ("Host parameters": hvcc's getParameterInfo lists none, `pdlang_param_info` does, so a patch whose only
host receivers are plain ones has entries); no extra cell. The receives of one name are one receiver whose connections run in
hvcc's priority order (deeper first, same level in file order, HR02 HR04). Which receives: a connected `r` / `receive` (or a GUI's
generated `receive`) with a plain name that is no extern and no MIDI input name. For a receive NOTHING sends to (this
paragraph's subject; the ones with a sender are below) a proof rule must hold: **no object can send to a name chosen
at run time** (no `list store`, no `s` whose right inlet is connected, no `s` with a name pdlang cannot read) and **no connected `s`
or `;` part of the patch sends to that name**. A receive with NO outgoing
connection is no receiver in hvcc (HR03) and cannot do anything: it is accepted as inert. The patch
takes the run-time queue path when that path lowers it (with or without a signal graph: the host-parameter path's couplings, `osc~`
frequency, `sig~`, binop vars, `line~`, ...); otherwise it takes another control path (the inert lowering with a warning, or a
refusal, followed by the queue's own cause: `; the run-time control queue refuses it: <cause>`).
Recorded limits: **(1)** what a receiver takes is "What a receiver takes" above: floats up to `--max-host-atoms`, the bang,
and at `--host-atoms=all` symbols and selectors (pd modes) or typed element lists into `[print]` receivers (hvcc mode);
any other message answers 0 (hvcc's `hv_sendSymbolToReceiver` / `hv_sendMessageToReceiverV` deliver more). **(2)**
`pdlang_render` has no host input: there such a receive never fires, and the build prints one `warning:` per name
saying so (stderr only; the bytes are the same without it).
Probes with hvcc's own traces and audio: the `hvfpar-p93*-hvcc` rows of `tests/cases/hvfpar.mk` (11 rows).

**Receives that HAVE an in-patch sender.** hvcc's receiver switch ignores senders (quotes `hostr`
HR04 HR10 HR13), so a host message to `r NAME` reaches it although an `s NAME` or a `;` part of the patch also sends to it:
the probe j93e (`loadbang -> 4 -> s hostM`, `r hostM -> print P`, a host 2 to `hostM`) prints `P: 4`, `P: 2` in hvcc.
Every exposed connected `r` (plain name,
no extern, no MIDI input name) is a host receiver with the same target, type-4 entry, timestamp and queue order as above, whether or not
anything sends to it, when it is exposed (above). The in-patch `s` is a synchronous call into the receivers' code and the host message a queued one stamped
`now + delay`, so at one timestamp a host message runs after the nodes already queued for it and before those queued later
(FIFO on ties; quotes HA01-HA04), and the constructor's loadbang runs
before a host message of ts 0. A patch with such a receive takes the run-time queue plan FIRST when the queue accepts it (so a
static patch with an `s` / `r` pair gains the queueing `pdlang_send` and the queue layout: `docs/DESIGN-modules.md`). **No
silent success:** (a) a plan the queue does not take (a `;` remote send; a queue bound) stays on the static or timed
schedule, so the name has no entry and `pdlang_send` is the stub (every call answers 0), and the compiler warns, once
per receive name, on the ctx ABI; (b) a queue plan built WITHOUT the sent names (a bound: more dispatch targets or statements) exports the function and
**returns 0** for the entry of each name left out (hvcc delivers; the reference machine answers 0 for its hash, never the 1 of
a hash nothing receives), with the same warning. hvcc's 1 for a hash with no receiver at all (`sendMessageToReceiver` never
looks at the hash, HA08) has no index to send to. An `s` whose right inlet is connected is
an hvcc error (HA05) and keeps its refusal. **A limit:** each such receive costs five dispatch targets with its whole body (~0.7 KB of
code; a first host receiver costs the ~9 KB queue runtime), so a patch makes at most 8 GLOBAL names and 2 `$0`-derived
(instance-private, "1002-x") names that have an in-patch sender host receivers, in file order (`SENT_HOST_GLOBAL_MAX`,
`SENT_HOST_LOCAL_MAX` in `control/host.rs`); the rest are case (b) above (one warning per cause, answered 0). The limit holds under
`--host-receive-all` only, where nobody chose the names; a receive the user exposed by name (`--host-receive=NAME`) is
admitted whatever the count, and only the queue's own bounds (`MAX_QUEUE_TARGETS`, `MAX_QUEUE_STMTS`) can leave it out,
with their cause (docs/DESIGN-host-abi.md section 7; unit test `sent_receives_exposed_by_name_are_not_capped`).
FascinationMachine V's thumbv7em object `.text` with this rule: hvcc mode 19242 B with no plain
receive exposed, 20036 B under `--host-receive-all` (3 of its 17 sent names admitted), 22496 B with all 17 named; pdlang mode
35182 / 36976 / 41232 B. Probes: the `hvfpar-h94*-hvcc` rows of `tests/cases/hvfpar.mk` (8 trace / audio rows; the `;`
sender h94g is the documented exception, a warning and no entry point).

## Host output: the `pdlang_host_send` import

```c
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);
```

hvcc's send hook (`hv_setSendHook`, `HvSendHook_t(context, sendName, sendHash, msg)`; quotes:
`crates/pdlang-codegen/testdata/midiout/hvcc_quotes.txt` [G1] [G4] [G5]) for the EXTERN sends of the MIDI output objects. Like
`pdlang_host_print` it is an import the host defines (native: the host object; wasm32: the shim, linked by wasi-sdk;
thumbv7em: the firmware).

- **When declared.** ONLY in a module whose run-time queue plan calls it: a patch holding `noteout` `ctlout` `bendout`
  `pgmout` `touchout` or `polytouchout`, whose libs/pd text ends in `s __hv_<x>out @hv_param` (pd2hv: an extern send, [P1]).
  Also a patch holding `midiout` (libs/pd/midiout.pd: `s __hv_midiout @hv_param` fed directly by
  the data inlet, `s __hv_midioutport @hv_param` fed by `[f $1]`; the pd modes' copy, `control/libs.rs` `PD_LIB_MIDIOUT`, has
  only the `__hv_midiout` send, the port passed with each byte), and a patch holding a USER `s __hv_<x>out @hv_param` with no
  MIDI object (hvcc's generated function calls the send hook for any extern send, quote
  MO10), and a patch with a plain `[s NAME]` / `[send NAME]`
  or a `;` part to a name `--host-send=NAME` lists ("Host output from a `--host-send` name" under "Host parameters").
  No other module declares it, so its host need not define it (every object defines every entry point, but declares
  a hook, which the host defines, only where it calls it). Both ABIs
  declare it, with the same `ctx` argument the run-time queue passes to `pdlang_host_print` (the ctx ABI: the host's
  `ctx`).
- **Arguments (since `PDLANG_CTX_ABI` 2).** `send` = the index of the send's `pdlang_param_info` entry ("Host parameters"):
  a "send out" entry (type 5) for a MIDI output send, a type-1 / type-3 entry for an extern parameter / event send. A name
  has one output entry, so the index names the send; `pdlang_param_info(send, &info)` gives its name (`__hv_noteout`,
  `__hv_ctlout`, `__hv_polytouchout`, `__hv_pgmout`, `__hv_touchout`, `__hv_bendout`, `__hv_midiout`, the raw MIDI byte
  message, and `__hv_midioutport`, the port, hvcc mode only), where hvcc's hook is given hvcc's hash of it
  (`hv_string_to_hash`: `__hv_noteout` 0x0D1D4AC2, `__hv_ctlout` 0xE5E2A040, `__hv_polytouchout` 0xD5ACA9D1,
  `__hv_pgmout` 0x8753E39E, `__hv_touchout` 0x476D4387, `__hv_bendout` 0xE8458013 (= test_midi_out.cpp's
  `HV_HASH_*OUT`, [D3]; unit test `midi_out_send_hashes_are_hvccs`); `__hv_midiout` 0x6511DE55 and `__hv_midioutport`
  0x165707E4, for which hvcc's test hook has no case). A host that dispatches on its output names looks their indices up
  once after `pdlang_init` and switches on the index. `ts_samples` = the
  message's timestamp (cPack_onMessage stamps its output with the incoming message's ts, [G2]). `atoms[0..n)` = the message's
  atoms, each a float (`pdlang_atom` type 1, its `f`; `s` is NULL), `n` = what the abstraction's `pack` sends: 3 for noteout
  / ctlout / polytouchout, 2 for pgmout / touchout / bendout (the indices hvcc's test hook reads, [D4]); a pointer to a
  per-call stack array (valid during the call only). Unit tests `host_send_passes_the_entry_index_and_float_atoms`,
  `host_send_passes_the_param_entry_index`.
  A USER send (or `midiout`'s) passes the message AS IT ARRIVES: `n` = the message's float count, which for the six
  fixed sends is at least what the hook reads (a LONGER list passes whole, the hook reads its first floats; a shorter one is
  refused: hvcc aborts on an hv_assert), and for `__hv_midiout` / `__hv_midioutport` any `n >= 1` (a list of bytes is ONE call; the
  test hook prints element 0 only), or **`n = 0` = a bang** (the hook reads 0, MO07). A symbol or a mixed message is never passed.
  In the pd modes `midiout` calls `__hv_midiout` once per float atom of its data with `n = 2`, `<byte> <port>`, what libpd's
  midibyte hook gets (src/x_midi.c `midiout_list`, src/s_libpdmidi.c `outmidi_byte` at f009fd8d): the byte `(int)` and
  0..255, the port `(int)(port - 1)`, 0 below 1, clamped to 0..4095; a bang, a symbol atom and a message with a symbol
  selector send nothing, and there is no `__hv_midioutport` call or entry. A selector midiout has no method for
  (`foo 1`) is a `print` call instead, Pd's post `midiout: no method for 'foo'` with label `error`, and a `symbol` or
  a bang into the port inlet one of `inlet: expected 'float' but got 'symbol'` (or `'bang'`), the port kept.
- **When called.** Synchronously from the dispatch, at the point hvcc's generated `cSend_*_sendMessage` calls the hook:
  BEFORE the in-patch receivers of the same name ([G1], probe p55d) and in dispatch order relative to `print` calls
  (probe p55c), from `pdlang_process` (or `pdlang_init` for the loadbang instant, as a print would).
- **Formatting is the host's.** `tests/tools/pdlang_midi_shim.c` prints test_midi_out.cpp's text from it
  (`[@ %.3f] noteout: %.0f %.0f %.0f`, ..., selected by the entry's name); `tests/host.c` prints `send 0x<hash>:`
  lines, `<hash>` hvcc's hash of the entry's name, as the hvcc oracle prints its hook's.
- **Layout.** No ctx cell is added (the array is an `alloca` in the dispatch function); a MIDI-output-only patch
  has no host receiver, so its `pdlang_send` is the stub and it has no `q_hcnt` word (unit test
  `host_send_import_only_when_needed`), but its `pdlang_param_info` lists its type-5 entries.
- **Scope (refused).** A MIDI output object in a patch whose control part touches the signal graph through a coupling the
  host-parameter path does not lower (r55_02 itself is lowered, see "Run-time control into the signal graph" below);
  creation args beyond the abstraction's `\$k` (r55_03; `midiout 3 5` reads 3 and is lowered, as the MIDI input objects'
  extra arguments are, BF-29; a non-number creation argument stays refused); a message into a `s __hv_<x>out @hv_param` with fewer
  floats than the hook reads or a non-float element (r55_04, HOST_SEND_SHAPE_REFUSAL), a symbol or a mixed message into
  `__hv_midiout` / `__hv_midioutport` (HOST_SEND_ANY_SHAPE_REFUSAL), a symbol stored by `midiout`'s `[f $1]` (a symbol into the
  port inlet: QUEUE_VALUE_REFUSAL, hvcc mode only; the pd modes post Pd's error and keep the port). `midiout` and both sends are LOWERED, and
  neither `__hv_midiout` nor `__hv_midioutport` is a host parameter (hvcc filters them from its out parameters like the
  other six, MO15): like them, each has a type-5 entry, never a type-1 one. Any other `s <name> @hv_param` is a host
  parameter send ("Host parameters" below).

## Sound files: the `pdlang_host_load` import (libpd / pdlang mode)

```c
typedef struct { float *data; uint32_t capacity; } pdlang_table_buf;
typedef struct { uint32_t frames; float sample_rate; int32_t header_size, channels, bytes_per_sample, big_endian; }
    pdlang_load_result;
int32_t pdlang_host_load(void *ctx, const char *dir, const char *name, uint32_t skip, uint32_t max_frames,
                         int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result);
```

A load-time `soundfiler read` that is not embedded (`--embed-file`, `-fembed-files`) is made by the host. Only an
object that holds one imports the hook (no other object declares it), the header (`include/pdlang.h`,
`-emit-header`) declares it and its two structs, and `--symbol-prefix` never prefixes them: the host defines the hook,
and `ctx` tells coexisting objects apart. docs/DESIGN-soundfiler.md sections 2-4 have the design.

- **When.** Only during `pdlang_init` (and `pdlang_init_blocks`), once per read, in Pd's load order, after the ctx is
  set and before the load cascade runs: the cascade then sends each soundfiler's info list and frames from the result
  (Pd's `soundfiler_read` `done:`), whatever the return value. A read after load is refused at compile time.
- **Arguments.** `dir` is the soundfiler's canvas folder relative to the root patch's (`""` at the root; a
  soundfiler inside an abstraction is refused), `name` the file name after the fold of the load cascade
  (`[read -resize $1 $2(` with its symbols), `skip` is `-skip` (0 if absent), `max_frames` `-maxsize` (`UINT32_MAX`
  if absent). `tables[i]` is the `i`-th table the message names.
- **Tables.** A read without `-resize` passes each table's own block (`data`, `capacity` = its points): the host
  writes `min(file, capacity)` frames and zeroes the rest. A `-resize` read (or `-maxsize`, or tables of different
  lengths, Pd's B8) passes `data = NULL`, `capacity = 0`: the host allocates `n = min(file, max_frames)` floats
  (on wasm in the module's linear memory), writes them and returns `data` and `capacity = n`; it owns the buffer until
  it releases the ctx. Such a table keeps a base-pointer word and a length cell in the queue block, which start as its
  declared block and size; on a 0 return they become the host's `data` and `capacity`, and its readers (`array
  size`, `tabread~`, `tabread4~`) load them once per block. A non-zero return leaves the table as it was. Channel `i`
  goes to table `i`, extra channels are dropped, tables past the file's channels are zeroed (or allocated).
- **Result and posts.** The host sets `result` as Pd's outlets would (a failed open: `0 0 0 0 l`, frames 0; B13's
  empty `-resize` file: the header's info, frames 0) and posts Pd's lines itself: the open / header error (B4, B5),
  `truncated to n elements` (B3), the short file warning (B12), `resize failed` (B13). It returns 0 if it wrote the
  tables, non-zero if nothing changed.
- **The reference host** is `examples/host-c/pdlang_soundfile.c`: `pdlang_sf_decode` decodes WAVE PCM 16 / 24 bit,
  WAVE float 32 (and `WAVE_FORMAT_EXTENSIBLE`), AIFF 16 / 24 bit and AIFC `NONE` / `sowt` / `fl32` from memory with
  Pd's arithmetic (the same floats as the compiler's embedding decoder, `driver/soundfile.rs`, unit-tested), and its
  `pdlang_host_load` reads `$PDLANG_FILE_DIR/<dir><name>`, posts through `pdlang_host_print_str` and allocates with
  `malloc` (`pdlang_sf_release` frees). `tests/tools/plibpd.py` links it when an object imports the hook, with
  `PDLANG_FILE_DIR` the row's folder.
- **Render ABI.** A `-resize` host read is refused there (no blocks); the ctx ABI builds it.

## Host parameters: `pdlang_param_info`, extern receives and sends

```c
/* One entry of the host descriptor (pdlang_param_info): a receive the host may send to or a send that
 * reaches the host. The entry's index is the handle of both calls that address it: pdlang_send takes
 * an input entry's (type 0, 2 or 4), pdlang_host_send passes an output entry's (type 1, 3 or 5). A
 * host finds an index by name, once. Entry order: types 0-3 as hvcc lists them (types 0 and 2 in
 * hvcc's order, then type 1, then type 3), then type 4 by name, then type 5 by name. */
typedef struct {
  const char *name;    /* the receive / send name as written */
  int32_t type;        /* 0 parameter in  (r <name> @hv_param ...)
                          1 parameter out (s <name> @hv_param ...)
                          2 event in      (r <name> @hv_event)
                          3 event out     (s <name> @hv_event)
                          4 receive in    (a plain receive the host may send to)
                          5 send out      (a MIDI output send, or a --host-send name) */
  float min, max, def; /* a parameter's range and default; 0, 0, 0 for every other type */
  const char *raw;     /* the @raw / @owl value ("" if none) */
  const char *vtype;   /* a parameter's @hv_param type ("float" if not given); "" for an
                          @raw / @owl parameter without @hv_param and for every other type */
} pdlang_param_info_t;
int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);  /* returns the entry count */
```

hvcc's `hv_getParameterInfo(c, index, info)` (quotes: `crates/pdlang-codegen/testdata/hvparam/hvcc_quotes.txt` [G4] [H1] [H5])
extended: the first five fields are `HvParameterInfo`'s without its `hash`, in its order (types 0-3 are hvcc's
`HvParameterType`, 4 and 5 pdlang's own, which hvcc lists neither of); `raw` and `vtype` are added (hvcc keeps them only in its IR
json / generator metadata). Defined by every ctx module (never by the render ABI); a patch has entries when it has an
extern receive or send of the parameter path, a host receiver (type 4) or a MIDI output or `--host-send` send (type 5);
every other module's is the stub of 0 entries (returns 0, never writes `info`; "Entry points"). Unit tests
`param_info_only_when_needed`, `param_info_reads_back_the_plan`.

- **Which declarations.** `r` / `receive` / `s` / `send` whose 2nd argument is `@hv_param` or `@hv_event`, or whose arguments
  hold a whole `@raw` or (deprecated) `@owl` element, exactly as pd2hv decides it ([P1] [P3] [P5]): `@hv_param [min max default
  type]` starts from 0 / 1 / 0.5 / "float" and is overwritten in order; `@raw` / `@owl` (every `owl` in every token read as `raw`,
  so `@owl Bowl` gives raw `Braw`) set raw = the next token, min / max / default from the up to three numbers after it, or from
  `@raw_min` / `@raw_max` / `@raw_default`; a default never given is `(max - min) / 2` (NOT the midpoint); `@raw` / `@owl` force
  the kind to "param" and are not range-checked (witch-template's `Rate @owl E 4000 10 1000` has min 4000 > max 10). The MIDI
  output abstractions' `s __hv_<x>out @hv_param` are MIDI output sends ("Host output" above; hvcc filters them from its out
  parameters too, [C2], `__hv_midiout` and `__hv_midioutport` included).
- **Which entries, in what order.** hvcc drops a receive with no outgoing connection and a send with no incoming one before
  anything else ([V6] [V7]); the rest: entries `0 .. k-1` = the extern RECEIVERS in hvcc's key order (all receives of one name
  grouped, [V3]; the key is the name with a `_` before a leading digit, [V4]; params and events interleaved, as
  getParameterInfo lists them), then the out PARAMETERS, then the out EVENTS, each in key order ([C2] [G5]: hvcc lists sends
  only in its header enums). hvcc's getParameterInfo returns `k` (receivers only); `pdlang_param_info` returns ALL entries.
  After all of those come the **type-4 "receive in" entries**: one per host receiver that is no extern (the exposed plain
  receives of "Plain host receivers", the ones with a sender admitted as host receivers, and the MIDI input names a patch
  listens on, `__hv_notein`, `__hv_ctlin`, ... of "Host message input"; never a library expansion's internal receive), in
  byte order of the name (the MIDI names merged with the plain ones, not a group of their own), with name = the name as
  written, min / max / def = 0, `raw` = `vtype` = "". hvcc's entries
  keep their indices. A patch whose only host receivers are plain or MIDI input ones therefore has entries (a device
  wrapper registers just the receive names the patch uses); a module with no entry has the stub of 0 entries. Same rule in
  all three modes. A host calls `pdlang_send` with the entry's index; every host in the tree finds that index once, by
  name or by hvcc's hash of the name, which it computes ("Host message input").
  After the type-4 entries come the **type-5 "send out" entries** (since `PDLANG_CTX_ABI` 2): one per MIDI output send name of
  the expanded patch (`s __hv_<x>out @hv_param`, a MIDI output object's or a user's: `__hv_noteout`, ...,
  `__hv_midiout`, `__hv_midioutport`) and per `--host-send` name a plain send uses ("Host output from a `--host-send`
  name" below), in byte order of the name, after the type-4 ones rather than merged with them (an
  input and an output entry are never one list for a host), with name = the send name, min / max / def = 0, `raw` = `vtype` = "". `pdlang_host_send` passes the index of a send's
  output entry, a type-1 / type-3 entry for an extern parameter / event send, a type-5 entry for a MIDI output send
  ("Host output"); a module with such a send therefore always has entries. The type-4 entries and hvcc's
  keep their indices. The harness's comparisons with hvcc's `HvParameterInfo` drop the type-4 and type-5 lines
  (`tests/checks/param-info`, `tests/tools/param_vectors.py` `hvcc_view_of_info`), so pdlang's own entries leave them
  unchanged. A MIDI output send keeps its type-5 entry in every mode, hvcc mode included: hvcc's own extern metadata
  lists no MIDI output send among its out parameters (hvcc/compiler.py `generate_extern_info` applies
  `filter_midi_from_out_parameters` to every `__hv_<x>out` name `count_midi_objects` finds; quoted as MO15), so with the type-5 lines dropped pdlang's descriptor
  is hvcc's. The suite's hvcc oracle (`tests/oracle/hvcc_meta.py`, the out entries of hvcc's golden `.info`) applies the
  same filter; `tests/tools/param_vectors.py` `write_meta` (the harness legs' hvcc metadata, part of the hvcc reference
  store's code key) still lists every `@hv_param` send. **No hash field** (since `PDLANG_CTX_ABI` 3): `pdlang_send`
  and `pdlang_host_send` take the index. The tree's hosts compute hvcc's hash of each entry's name where they need it
  (`tests/host.c` maps a `0x` event to the input entry whose name has that hash and prints the hash of an output entry's
  name, as the hvcc oracle's trace and descriptor lines carry it; the shims map a `send <hash>` line and print the hash
  in their `info` lines), so every trace and descriptor line the harness compares is as before.
- **Values.** `min` / `max` / `def` = hvcc's `{{v.attributes.min}}f` (the Python float's repr read as a C float literal,
  `c_float_literal`); an event (in or out) carries 0 / 0 / 0 as getParameterInfo does. Measured equal to hvcc's metadata
  field by field (floats as IEEE-754 bits) on every host-parameter probe and both OWL targets (`tests/tools/param_vectors.py`
  columns descN / descW / descD). Every mode reads the declarations and builds the descriptor by these rules.
- **Arguments.** `info == NULL`: only the count. `index` in range: the entry (pointers to module constants, valid for the
  module's lifetime). Out of range: hvcc's `"invalid parameter index"`, type 0, 0 / 0 / 0, `raw` = `vtype` = "".
  Callable at any time (it reads no ctx state; no `ctx` argument).
- **Host input to an extern receive** = `pdlang_send(ctx, receiver, delay_ms, atoms, n)` with its entry's index ("Host message input"): every
  extern receive name is a HOST receiver (one dispatch target taking 1..=4 floats), and an `@hv_event` receiver also takes
  **`n = 0` = a bang** (hvcc's `hv_sendBangToReceiver`, [H2] [H3]); `n = 0` to a float-only receiver returns 0. hvcc never
  sends a parameter's default at init ([G3]: the constructor schedules only the loadbang) and never clamps a host value to
  [min, max] (metadata only; probe p58a sends 12 to a max-10 receiver and both print 12). The same timestamps, queue order and
  results as "Host message input"; an unconnected extern receive is a target that dispatches to nothing (hvcc: queued and dropped).
- **Host output from an extern send** = `pdlang_host_send(ctx, send, ts, atoms, n)` ("Host output"): called synchronously
  BEFORE the in-patch receivers of the name ([G2], probe p58b), with `send` the index of the send's type-1 / type-3 entry and
  `n` = 1..=4 float atoms or **`n = 0` = a bang**; any other message (a symbol, 5+ floats) is refused
  (PARAM_SEND_SHAPE_REFUSAL, r58_04). The entry gives the NAME (`tests/tools/pdlang_param_shim.c` prints it).
- **Host output from a `--host-send` name** (docs/DESIGN-host-abi.md section 6, every mode): a plain `[s NAME]` /
  `[send NAME]`, or a message box's `;` part to `NAME`, whose name the flag lists makes the same call, before the in-patch
  receivers of the name, with `send` the index of the name's type-5 entry (merged in byte order with the MIDI output
  sends' entries) and the same shapes, a bang or 1..=4 floats; any other message is refused at compile time, the text
  naming the flag and the name. A name an extern send also uses keeps that send's own entry, and its plain sends make
  no call. A patch with such a send goes to the run-time queue as one with an extern send does (`has_host_param`).
  Unit tests `host_send_flag_calls_the_hook_with_the_names_entry` (hvcc and pdlang mode), driver
  `host_send_names_a_plain_send_and_an_unused_name_warns`; row `phab_hsend` (libpd and pdlang mode, the libpd oracle
  binding the names, `tests/oracle/libpd_hostsend.c --sends`).
- **Layout.** As the host input's (cell group 4r with `q_hcnt`) whenever the patch has an extern receive; an
  `@hv_event` name adds one bang target. No cell is added for the descriptor (constants) or for a send.
- **Scope (refused).** A host parameter in a patch whose control part has an edge to or from a signal object
  (PARAM_SIGNAL_REFUSAL, r58_01: both OWL targets stop here, hvcc accepts) — **except the couplings of
  "Run-time control into the signal graph" below**; shapes hvcc REJECTS, with hvcc's cause (default
  outside [min, max] r58_03, conflicting attributes r58_02 or kinds r58_09 of one receiver name, a `@raw_*` key without a
  value r58_07, a name outside [A-Za-z0-9_] r58_08, names differing only in case); shapes pdlang does not reproduce, the
  cause named (PARAM_SHAPE_REFUSAL): a non-numeric min / max / default (hvcc warns and keeps the values read so far, r58_06),
  a result that depends on Python's set iteration order (`@raw`'s numbers and a `@raw_<key>` for the same key, r58_05: hvcc
  gives min 0.0 or 0.2 depending on PYTHONHASHSEED, measured), a non-finite value, a numeric name / raw value / type token,
  a priority beside `@raw`, two extern sends of one name with different attributes. In libpd and pdlang mode these
  texts name pdlang's host-parameter rule (its table holds finite numbers, a symbol type and one entry per send name)
  and what Pd does with the box (a plain `receive` / `send` that ignores its further arguments; a numeric name is a box
  Pd does not create), never hvcc's handling.
- **Host parameter ranges are a host contract.**
  The declared range of a host parameter -- the `min max` of `@hv_param` / `@owl` (PARAMETER_IN entries of
  `pdlang_param_info`) -- is a CONTRACT on the host: it sends only floats in [min, max] to that receiver. The compiler's
  compile-time proofs rely on it: the run-time queue's pending bounds (a `pipe` / `del` delay, a `metro` period, a burst
  length derived from a parameter; DESIGN-control-runtime sections 41-44, Rules I / T / T4) assume every such float lies
  in its declared range, by DEFAULT. A float OUTSIDE the declared range is UNDEFINED BEHAVIOUR, as in hvcc: hvcc does not
  clamp either, and its build may abort (`hv_assert`, `HvControlDelay.c:61`, a 9th pending message in a `__delay`; what
  pdlang's emitted code then does is not specified and not measured). **No clamping is emitted**; the ABI (every entry
  point, layout and descriptor above) and the emitted code are the same with or without the contract -- it only decides which patches
  are admitted. The sample-rate
  floor applies and is NOT part of this contract: Rules T / T4 are proven only for
  sr >= 8000 Hz (`TIMED_SR_FLOOR_HZ`, `QueuePlan::sr_floor`, below); below that rate the pending bound is not proven: a schedule
  that finds the delay's 8 slots (or the queue) full is dropped by the emitted guard (defined, never out of bounds). An INTERNAL, measurement-only opt-out, the compiler's
  environment variable `PDLANG_ASSUME_PARAM_RANGE=0`, drops the range assumption (such
  patches are refused); it is not a flag and not part of this ABI.

## Host GUI table: `pdlang_box_count`, `pdlang_box_info` (`-fhost-gui`, libpd / pdlang mode)

```c
#define PDLANG_BOX_IN  1u   /* the box takes a user action from the host (pdlang_gui_input, pdlang_box_click) */
#define PDLANG_BOX_OUT 2u   /* the box reports its displayed value to the host (pdlang_host_gui) */
typedef struct { const char *id; const char *cls; uint32_t flags; } pdlang_box_info_t;
int32_t pdlang_box_count(void);
int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info);  /* 1, or 0 for an index out of range */
```

Defined only by an object compiled with `-fhost-gui` (docs/DESIGN-host-gui.md; docs/CLI.md), prefixed by
`--symbol-prefix` as every entry point the object defines, and declared by `include/pdlang.h` and, for such an
object, listed by its `-emit-header` header. No ctx argument: the table is the build's, rodata, as
`pdlang_param_info`'s.

- **The entries**: one per GUI or message box of the patch, abstraction instances and sub-patches included, dense from
  0, depth first in file order (a canvas's boxes in index order, each sub-canvas's boxes at the place of its box). The
  listed boxes are `bng`, `tgl`, `hsl`, `vsl`, `nbx`, `hradio`, `vradio`, `hdl`, `vdl`, `knob`, `floatatom`,
  `symbolatom`, `listbox` (IN and OUT), `msg` (IN) and `vu` (OUT); `cls` is the canonical name, the same for every
  creator of the class (`toggle` is `tgl`, `rdb` / `radiobut` / `radiobutton` are `hradio`, `my_numbox` is `nbx`,
  `else/knob` is `knob`). The old dials `hdl` / `vdl` keep their own names: Pd makes them as radios whose output is an
  `<index> <0|1>` pair, not a radio's float. A box the lowering drops as inert (an
  unconnected GUI) is listed all the same: the table is read from the patch's records, not from the lowered graph.
- **The id**: the box's index path from the root canvas (docs/DESIGN-parser.md 2.22, "A box's id path"): `"12"` for root
  box 12, `"7/3"` for box 3 of the canvas whose box is root box 7 (a `[pd ...]`, a graph-on-parent sub-patch or an
  abstraction instance), each index the one the box's own file's `#X connect` lines use. Two instances of one
  abstraction give the same box two ids (`"7/3"`, `"9/3"`).
- **The calls**: `pdlang_box_count()` is the number of entries (0 for a patch without such boxes);
  `pdlang_box_info(i, info)` with `0 <= i < count` writes entry `i` to `info` (unless `info` is NULL) and returns 1;
  any other `i` (a negative one too) returns 0 and leaves `info` untouched. The strings are static, NUL-terminated.
- **Layout**: an entry is two pointers and a `uint32_t` in the target's C layout (12 bytes on wasm32 and thumbv7em, 24
  on x86-64 with the padding); one string per id and one per class name, shared by its entries.

A build without the flag computes no table and defines neither entry point, so its object is byte-identical to one
built before the flag existed. The table's boxes take user actions and report their values through the entry points
and the import of the next section.

## Host GUI input and display: `pdlang_gui_input`, `pdlang_box_click`, the `pdlang_host_gui` import (`-fhost-gui`)

```c
int32_t pdlang_gui_input(void *ctx, int32_t index, double delay_ms,
                         const pdlang_atom *atoms, int32_t n);          /* 1 = queued, 0 = refused */
int32_t pdlang_box_click(void *ctx, int32_t index, double delay_ms);    /* 1 = queued, 0 = refused */
void pdlang_host_gui(void *ctx, int32_t index, uint32_t ts_samples,
                     const pdlang_atom *atoms, int32_t n);              /* the host defines it */
```

Defined (the two entry points) and imported (`pdlang_host_gui`) only by an object compiled with `-fhost-gui`, as the
table ("Entry points": the exception); `index` is the box's entry in the table above, found by its id through
`pdlang_box_info` once after `pdlang_init`. What each class's user action and displayed value are, with the Pd source
of each, is docs/DESIGN-host-gui.md section 3; the run-time model is its section 4.

- **The user action, `pdlang_gui_input`**: Pd's mouse or keyboard action on the box, set and output (through its
  outlet and its send name, whatever the box's `x_put_in2out` says): `n` 0 is a click (a `tgl` flips between 0 and
  its nonzero value, a `bng` bangs); one float atom sets a `tgl`, slider, `nbx`, radio, old dial, `knob` or
  `floatatom` to the value and outputs it; one symbol atom (`type` 2) sets a `symbolatom`; 1..N atoms, each a float or
  a symbol, set a `listbox` (N = `--max-host-atoms` up to 4) and output them as Pd's `outlet_list` does (one float a
  float, one symbol a `symbol` message, a list led by a symbol with `list`).
- **The clip**: a slider's or a `knob`'s float is clipped to its range (min..max in either order, from the box's
  record), a radio's or old dial's truncated toward zero to an integer and clipped to its cells 0..number-1, as the
  pointer could reach; an `nbx` and a `floatatom` take the value as typed, unclipped; a `knob` in its infinite mode
  (the record's `x_circular` 2) is not clipped. The clip is done before the message is queued.
- **The click, `pdlang_box_click`**: a `msg` box only, Pd's `message_click`: the box's contents run with one float
  argument 0 (`$1` is 0; a `$2` and up posts Pd's `error: $2: argument number out of range` line through
  `pdlang_host_print` and reads 0).
- **Refusals (0, nothing queued)**: `pdlang_gui_input` answers 0 for an index out of range (negative included), a box
  without an input target (an OUT-only `vu`; a `msg`, which takes only `pdlang_box_click`; a box whose user action the
  build does not lower, the `host-gui-box` warning of docs/CLI.md), `n` past `--max-host-atoms`, a count the box does
  not take (its kind mask, as `pdlang_send`'s: a slider takes 1 atom, a `tgl` 0 or 1, a `bng` 0, a `listbox` 1..N),
  an atom of a kind the box does not take (a float box takes floats, a `symbolatom` symbols, a `listbox` both), a
  symbol the plan's symbol table does not name (as `pdlang_send`, until the run-time symbol pool), and a full pending
  pool. `pdlang_box_click` answers 0 for any box but a `msg` with its target, and for a full pool. A build whose
  plan has no input target defines both as stubs that answer 0 for every call, so a host that names them links.
- **Timing**: as `pdlang_send`'s ("Host message input"): the action is a node of the run-time queue with the same
  header and payload words, the same pool (`--max-host-pending`, shared with `pdlang_send`) and the same timestamp,
  delivered `delay_ms` after the start of the next `pdlang_process` call, sample-accurate in pdlang mode, at Pd's tick
  in libpd mode, FIFO behind every message already queued for that time. The contract is `pdlang_send`'s: call them
  between `pdlang_process` calls, not from inside a host hook; not thread-safe per ctx.
- **The displayed value, `pdlang_host_gui`**: called at the end of `pdlang_process`, after every block of the call
  (its audio and all its dispatch, so after every `pdlang_host_print`, `pdlang_host_print_str` and
  `pdlang_host_send` call the call made), at most once per box, in box-index order, for each box whose value changed
  during the call: `atoms` the value the box outputs on a bang (1 float for a float box, a `vu`'s rms then peak in dB
  rounded to hundredths, a `symbolatom`'s symbol, a `listbox`'s 0..N atoms, none for a `bng`, which is called when it
  banged), `ts_samples` the time of the last change in the run's samples (as `pdlang_host_print`'s `ts`; in libpd mode
  Pd's logical time, "Control output"). A change is a store that changes the value's bits: several actions in one
  call give one call with the last value, a value changed and changed back within the call gives none, an action that
  sets the value the box already has gives none (it still outputs). The first `pdlang_process` call reports every
  listed value box once (a `bng` only if it banged), the state `pdlang_init`'s loadbang left, with ts 0 for an
  unchanged box: a host needs no read call. `atoms` and its strings are valid during the call only. An object with no
  box whose value is reported does not import `pdlang_host_gui`.
- **Tests**: `crates/pdlang-codegen/src/lower/abi/hostgui_tests.rs` (the report, the user action, the refusals, per
  class, JIT), the suite's `tests/cases/hostgui.mk` rows (every class against Pd by box index, `tests/README.md`), whose
  host `tests/host.c -DHOST_GUI` is the reference: it maps ids to indices, performs `<patch>.gui`'s events and prints
  each `pdlang_host_gui` call as a trace line.

## Run-time control into the signal graph: queue-driven `sig~` / `osc~` cells

Quotes: hvcc's source, cited by tag ([P1]-[P4], [V1]-[V3], [S1]-[S4], [Q1]-[Q4]); hvcc's generated C
of HeavyTest.pd and two probes was read beside it.

- **Which patches.** A host-parameter patch (the run-time queue path of "Host parameters") whose control part meets the signal graph only
  through control edges into (a) a `sig~` — including the `sig~ 0` / `sig~ <k>` pdlang inserts for pd2hv's `var` at a
  vanilla signal binop inlet fed only by control ([P1] [P2]; hv2ir `fc`, [V2]) — or (b) the frequency inlet of an `osc~`
  with no signal there (its inner phasor is `__phasor_k~f`, [V3]). Any other coupling keeps PARAM_SIGNAL_REFUSAL; a
  run-time message into an osc~'s phase inlet sets its phase cells (docs/HVCC-SCOPE.md "Phase messages"); a binop inlet fed by a signal AND control is
  refused with hvcc's own cause (MIXED_INLET_REFUSAL: hvcc rejects it).
  A MIDI patch (a MIDI input object, a user `[r __hv_<x>in]` or a MIDI output object) whose control
  part meets the signal graph takes the SAME coupling rules and the same cells (`control::plan::midi_signal_plan`): a host
  MIDI message is a queue message like a parameter's (quotes MS02
  MS04-MS09), and a MIDI output send still calls `pdlang_host_send` from the dispatch (MS20). No symbol, cell or entry
  point is added; any other coupling keeps the MIDI object's / receiver's text with the failing edge appended.
- **Layout.** No new cell group: each such `sig~` / `osc~` owns ONE word of the queue's state-cell area (4r `cells`),
  allocated FIRST in node order (`QueuePlan::sig_cells` / `osc_cells`). A `sig~` cell holds its f32 value, init = the
  sig~'s arg (the inserted var: 0, or the binop's arg for `fc` — `sVarf_init(.., k, ..)`, [S1]). An `osc~` cell holds the
  **i32 phase increment** (written by `pdlang_init` after the queue block: the creation arg's increment, 0 for a bare
  `osc~` — `sPhasor_k_init(.., 0.0f, ..)` in hvcc's C). Its phase stays in the osc~'s own phase slot. A queue plan with
  neither has empty lists and no such word.
  **`-fcompat=libpd` only (`QueuePlan::pd_osc_lo`):** an `osc~` cell (not a `phasor~`'s) is followed by a
  second word, the low 11 bits of Pd's 2^-43-cycle step (`pdlang_init` copies the creation arg's; a frequency message
  writes both words), so a libpd-mode ctx with a queue-driven `osc~` is one word per such `osc~` larger (the ctx size
  stays a multiple of 16). hvcc and pdlang mode (`osc-1word`) keep one word.
- **Writes (dispatch time).** A float into a sig~ cell = `v = f` (`sVarf_onMessage` HV_SIMD_NONE, [S1]: floats only, a bang
  / symbol is ignored). A float into an osc~ cell = `inc = (int32)(f * (2^32 / sr))` with the product in DOUBLE and the
  run-time sample rate (the queue's f64 sr words, `sPhasor_k_updateFrequency` [S3]); the phase is kept.
- **Reads (per sample).** In `pdlang_process`'s per-sample loop, after that sample's due queue messages (`pdlang_q_run`,
  [Q2]: hvcc delivers every message with ts < t + 1 before sample t's signal functions), each sig~ cell is loaded
  (`__hv_varread_f`, [S2]) and each osc~ runs its kernel with the cell's increment. So a message with timestamp t changes
  sample t's sig~ value and the osc~ increment applied AFTER sample t's output (the phasor outputs before it increments).
  A host send with delay d ms lands at `now + (uint32)(d * sr / 1000)` ("Host message input"), i.e. mid-block when d > 0.
- **Measured.** HeavyTest.pd (verbatim) and probes p59a-e, r58_01: audio = hvcc native gcc HV_SIMD_NONE and emcc, inf dB
  (`param_vectors.py` `--probe-audio` rows).
- **Patches without a host parameter.** The same cells are also allocated for a patch with NO host parameter whose
  in-patch run-time control (`metro`, ...) reaches only these targets (j44, p60a, p60e: audio inf dB vs hvcc native and
  emcc). Such a patch's `pdlang_send` / `pdlang_param_info` take only what its own receivers need (j44's descriptor
  is empty, as hvcc's: `descN/W/D MATCH`). The run-time binops / unops are SSA values inside the dispatch
  bodies: no new word in the queue block, no new import or export; the libm functions they call (`sinf cosf tanf atanf
  expf logf atan2f`) are resolved by the target libc at link time, like the cyclone kernels'.

## Audio input: `adc~`, `pdlang_process_in` and `pdlang_num_inputs`

Quotes: hvcc's source (21 blocks, none stale); hvcc's generated C of the two
OWL templates and of six `adc~` shapes was read beside it.

```c
/* In every ctx module; a patch with an adc~ (hvcc numInputBuffers > 0) is compiled into pdlang_process_in: */
int32_t pdlang_num_inputs(void);   /* = hvcc's getNumInputChannels() = max channel over EVERY adc~ (connected or not); 0 without */
void    pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);
        /* in[c] = input channel c+1's n floats for c < pdlang_num_inputs(); out as pdlang_process's (out[0] = L, out[1] = R) */
```

- **Which modules.** Every ctx module (the driver's objects, `render-emit-ctx | -ctx-wasm | -ctx-arm`) defines both
  process entry points and `pdlang_num_inputs`. A patch containing `adc~` is compiled into `pdlang_process_in`; its
  `pdlang_process` zeroes `out[0]` and runs `pdlang_process_in` with every input channel `out[0]` (silence). A module
  without `adc~` is compiled into `pdlang_process(ctx, out, n)` by the same code, its `pdlang_process_in` ignores `in`
  and calls it, and its `pdlang_num_inputs` returns 0 ("Entry points"). The render ABI (`pdlang_render`,
  `render-emit-mul*`, the sweep oracle path) still refuses `adc~` ("node N inlet K is driven by `adc~`, expected ...").
  The hosts in the tree call `pdlang_process_in` when `pdlang_num_inputs()` is above 0, else `pdlang_process`
  (`tests/host.c`, `tests/tools/pdlang_param_shim.c`).
- **Channels.** hvcc's rules ([P2] [V1] [V2] [V4]): no creation arg = channels `[1, 2]`; else Python `int()` of each arg;
  outlet k reads input channel `channels[k]` (one-indexed). `pdlang_num_inputs()` = the maximum channel over every
  `adc~` of the patch, including an unconnected one (`adc~ 4` alone = 4 inputs, measured: hvcc_gen_C.txt g4). A
  non-integer arg or a channel outside 1..64 is refused (hvcc's int() raises; channel 0 makes hvcc index buffer -1);
  any edge into an `adc~` is refused (hvcc's adc has no inlet; libpd and pdlang mode refuse it too, since pdlang does not
  lower Pd's `set` message, which chooses the `adc~`'s input channels).
- **Layout.** One buffer per channel, as hvcc's `process(float **inputBuffers, ...)` ([C2]): `in[c]` holds `n`
  samples of channel `c + 1` (`pdlang_num_inputs()` pointers). The module loads every `in[c]` once per call. The host
  must supply every channel: hvcc reads `inputBuffers[i]` for every i < numInputBuffers without a bound ([C2] [C3]);
  c2owl's OWL wrapper passes its two buffers in place ([O1]), so on OWL a channel > 2 is out of bounds in hvcc too. The
  param drivers zero-fill channels beyond their 2-channel input file (`tests/tools/param_hv_main.c`, `pdlang_param_shim.c`).
- **When it is read.** At the START of each sample, before the sample's control dispatch and before any output store,
  one f32 load per reached `adc~` outlet (`Signal::Adc`, pre-seeded into the per-sample memo): hvcc loads every input
  buffer after the sample's messages and before the signal functions ([C2]); the order against control is
  unobservable (a load). So an in-place host (c2owl's: `in[c] == out[c]`, or any `in[c] == out[k]`) is safe: sample
  i's inputs are read before sample i's outputs are written, and no later sample's input is overwritten (unit test
  `adc_in_place_host_is_safe`). The
  value is the input bits (`__hv_load_f` = `*bOut = *bIn`, [C5]); through a `dac~` it gets the dac~'s `x + 0.0`, so an
  input `-0.0` comes out `+0.0`, as in hvcc.
- **Ctx state.** None: `adc~` adds no slot (`pdlang_ctx_size()` unchanged by it), no import, no global.
- **Measured** (`param_vectors.py --probe-audio`, one shared deterministic input):
  OwlProgram `witch-template.pd` and `template.pd` (verbatim) trace + descriptor line-exact and audio inf dB vs hvcc
  native gcc HV_SIMD_NONE and emcc, native + wasm, ARM link; probes p61a / c / d / e the same; n61 (a mutant golden)
  rejected by hvcc's build and pdlang's.

## `env~` on the run-time queue: the env~ words of cell group 4r

Quotes: hvcc's source, cited by tag ([E1]-[E10], [Q1]-[Q5], [M1]-[M4]; none stale).

- **Which modules.** A queue patch with a queue-lowered `env~` (control.rs `c64_queue_entry`: every env~ has a signal input
  and an output edge).
- **Layout (additive).** After the scratch word of 4r (or `q_hcnt`), per env~ in plan order
  (hvcc's signal-function order): 1 word `n` (i32, `numSamplesInBuffer`), `window` f32 hanning weights, `2 x window`
  f32 buffer (hvcc's `bufferLength = 2 * windowSize`, [E5]). The node count gains one node per env~: `N = S + 1 + F
  (+ K host, `--max-host-pending`) + E` (S = the delay slots); at most one env~ message is pending per env~ (stamped at or before the next frame, dispatched
  before it, [Q2]). The payload width P is at least 1 (the dB float).
- **Init.** `pdlang_init` calls `pdlang_env_init<k>(block)`: `n = 0`; the hanning weights computed AT RUN TIME with the
  target libm's `cosf` (nobuiltin) in hvcc's f32 order ([E5]), so native and wasm each match their own oracle. The
  buffer is not initialised (hvcc's `hv_malloc` neither; only words below `n` are read).
- **Per sample.** After the sample's signal (hvcc runs sEnv_process among the signal functions, [E7]): `pdlang_env<k>(
  block, x, ts)` with `ts` = the `pdlang_process` call's START sample + 1 (hvcc's `hv_getCurrentSample` =
  `blockStartTimestamp`, [Q1]): a completed window queues one node (target = the env~'s outlet target, payload = the dB
  value, the next insertion number) exactly as `pdlang_q_push` does. So the printed stamp of an env~ message depends on
  the host's block partition, as in hvcc (probe p64a: blocks of 1000 -> 20.854 ms twice; unit test
  `env_stamp_is_block_start_plus_one`: blocks of 1 -> the completing frame + 1).
- **Ctx state.** `pdlang_ctx_size()` grows by `(1 + 3 x window) x 4` bytes per env~ (test-00-fire: 4 x 12292 bytes); no
  new import or export.

## libpd mode (`-fcompat=libpd`): the static schedule on Pd's 64-sample tick

Design: `docs/DESIGN-pd-ticks.md` (rules T, X, O; section 3 item 1). Only a patch compiled with `-fcompat=libpd` whose
control plan is the static loadbang schedule with at least one `del` dispatch (D > 0) and no timed or queue part
(`ControlPlan::pd_ticks`) changes; hvcc mode (the default) and every other plan keep the layout above.

- **Cells 4g / 4h become:**

  | order | slots | type | per |
  |---|---|---|---|
  | 4g' | `ctl_pd_a` | f64 (2 words) | Pd's end of the current tick `A`, in Pd time units (14112 per ms); 0 at init |
  | 4h' | `ctl_pd_tpt` | f64 (2 words) | Pd's tick length `TPT = (double)((float)64 / (float)sr) * 14112000` (`m_sched.c:21-24`), set by `pdlang_init` |

  Both sit on a 4-byte slot boundary (the ctx is a flat array of 4-byte slots), so every load / store of them is
  emitted `align 4`. Every later cell keeps its order; the ctx is the same size as hvcc mode's (4 words replace
  `2 x D` words: equal at D = 2, smaller for D > 2, larger by 2 words at D = 1).
- **The dispatch table is not state.** Pd times do not depend on the sample rate, so the plan orders the dispatches by
  `(s, set order)` at compile time and the module holds two private constants: `ctl_pd_sts` (`[D x double]`, each
  dispatch's Pd time `s = s(parent) + 14112 * (double) ms`) and `ctl_pd_ord` (`[D x i32]`, the dispatch index per
  rank). `pdlang_init` computes no timestamps and runs no ordering selection.
- **Delivery in `pdlang_process`.** At a sample with `ctl_now & 63 == 0`: `A += TPT`, then every rank with
  `ctl_pd_sts[ev] < A` is delivered (the same `switch` on the dispatch index). At every other sample nothing is
  delivered. `ctl_now` counts samples from 0 across calls, so any host block partition renders the same samples
  (render ABI = ctx ABI = ctx with partition 1,7,64,480,13).
- **f64 in `pdlang_process`.** This is the one libpd-mode exception to "no f64 in `pdlang_process`": on thumbv7em
  (single-precision FPU) the tick costs one `__aeabi_dadd` per 64 samples and one `__aeabi_dcmplt` per pending
  dispatch checked at a tick start; `pdlang_init` calls `__aeabi_d2f`, `__aeabi_f2d`, `__aeabi_dmul` once.
- **hvcc's timing in libpd mode:** the timed path (prints, `timer`, `snapshot~`) keeps hvcc's timing and its
  hvcc-mode cells. The run-time queue runs on Pd's tick (next section); `line~` takes Pd's block ramp
  (section "libpd mode: `line~`'s block ramp" below).
- **A libpd-mode `osc~` phase slot is 4 words** (cell group 1; `kernels.rs` `PD_OSC_WORDS`): word 0 the usual
  u32 phase (2^-32 cycles; every other reader and writer of an osc~ phase sees only it), word 1 the 11 bits below it,
  word 2 the low 11 bits of the constant increment, word 3 the sample count in Pd's 64-sample block. hvcc mode: 1 word.

- **pdlang mode (`-fcompat=pdlang`, the `sample-clock` deviation):
  each dispatch at the start of the tick that holds its sample-clock time.** pdlang mode keeps hvcc mode's cells 4g /
  4h (`ctl_sts`, `ctl_ord`: `[D x i32]` each, state) and none of the above (no `ctl_pd_a` / `ctl_pd_tpt`, no constant
  tables, no f64). `pdlang_init` computes each dispatch's sample-clock time `s = s(parent) + units(max(ms, 0))`
  (i64, the exact ms, compile-time constants, the queue's `units`), orders the ranks by `(s, parent rank, dfs)` with the
  unrolled selection hvcc mode uses on its sample stamps (Pd's order), and stores in `ctl_sts` each rank's tick start
  `64 * n`, `n` the tick holding `s` on Pd's binary32 tick (`control::SClockTick::holding`: two i64 divisions per rank
  in `pdlang_init`); `pdlang_process` delivers with hvcc mode's compare `ctl_sts[ev] <= now`. The ctx is hvcc mode's
  size (2 x D words for 4g / 4h). `line~` keeps rule L (Pd's block
  ramp). Unit test `pdsample_tests::static_schedule_at_its_tick_start`.

## libpd mode (`-fcompat=libpd`): the run-time queue on Pd's 64-sample tick

Design: `docs/DESIGN-pd-ticks.md` section 3 item 2 and "Step 2 as built". Only a queue plan (cell group 4r) compiled
with `-fcompat=libpd` (`QueuePlan::pd`) changes; hvcc mode keeps the 4r layout above.

- **4r changes in libpd mode:**

  | words | type | content |
  |---|---|---|
  | 0 | i32 | `q_min` is not used (the pd word `pmin` replaces it); the word holds `q_free`, the first node of the free list (`-1` = none) |
  | 2 N | f64 | `s` per node, `align 4`: the message's Pd time (14112 units per ms), replacing the u32 `ts` (N words) |
  | D | f32 | per `__delay`: its delay in ms, `max(ms, 0)` (NaN -> 0), replacing the samples |
  | K | f32 | each distinct constant ms a dispatch sets as a delay, as `max(ms, 0)`, replacing its samples |
  | 8 (at the end of the block) | f64 x 4 | `pmin` (the least pending `s`, +inf = none), `cur` (the Pd time of the node being dispatched), Pd's tick end `A` (0 at init) and `TPT = (double)((float)64 / (float)sr) * 14112000` (set by `pdlang_init`, the static schedule's arithmetic) |

  Every other word keeps its meaning and order. The block has `N + 8` words more than the 4r table above without hvcc
  mode's last word `q_free` (`4 N + 32` bytes; `pdlang_ctx_size`: t04 `metro 7` 192 -> 272, q02 `metro` -> `del` ->
  `del 0` 464 -> 592): word 0 holds `q_free`, word 1 `q_head`, the `next` region and the scratch word `q_hint` (the
  4r table above).
- **The queue: Pd's `clock_set` list on hvcc mode's pool.** The pending nodes form one list
  sorted by `s`, linked through `next`; the free nodes a second list. `pdlang_init` puts node 0 (the loadbang, `s = 0`)
  alone on the pending list and nodes 1 .. N-1 on the free list (a loop, not N stores). `pdlang_q_ins(block, s)` (f64
  `s`) takes the free list's head, links it in after every pending node with `s' <= s` (`clock_set`'s walk: FIFO on
  equal times, so the list order is the least `(s, insertion)` order with no insertion number) and lowers
  `pmin`; the caller sets `tgt` and the payload. The walk starts at `q_hint` (the node linked in last) when that node
  is still pending and its `s' <= s` (every node before it is then `<= s` too), else at the head: K messages at one
  time cost O(K), not O(K^2). `pdlang_q_unlink(block, k)` walks from the head to `k`, unlinks it, pushes it on the
  free list and drops `q_hint` when it is `k`; it serves a delay's `stop` / retrigger, a flushed node after its body
  and the dispatched node. Both are `noinline` (as in hvcc mode). Unit tests `pdqueue_tests` (JIT against
  `QueuePlan::run_host` in both pd modes).
- **Scheduling.** A delay's message is set at `s = cur + 14112 * (double) ms` (Pd's `clock_delay`, never truncated);
  a host message (`pdlang_send`) and an `env~` / `snapshot~` message at `s = A` (+ `14112 * ms` for a host
  delay): Pd's time between ticks and during a tick's signal computation is the last tick end.
- **Delivery in `pdlang_process`.** At a sample with `now & 63 == 0`: `A += TPT`; when `pmin < A`, `pdlang_q_run` pops
  the list's head (the least `(s, insertion)` node) while `s < A` (Pd's `sched_tick` loop), so a node set inside the
  tick with `s < A` also runs, and leaves `pmin` = the head's `s` (+inf when empty). A body runs with ts = `now`
  (prints and `system currentTime` see the delivery sample). At every other sample nothing is delivered.
- **f64 in `pdlang_process`** (thumbv7em, single-precision FPU): one `__aeabi_dadd` per tick, one `__aeabi_dcmplt` per
  pop and at the end of a delivering tick, `__aeabi_dcmple` per pending node walked past in `pdlang_q_ins`, and
  `__aeabi_f2d` / `__aeabi_dmul` / `__aeabi_dadd` per scheduled message.
- **pdlang mode (`-fcompat=pdlang`): the sample clock.** The same list, words and delivery, but every time is an
  integer (`control::SClock`, `QueuePlan::sclock`; its unit and words are the next item's) in the same two words
  (`align 4`). `pmin`, `cur`, `A` and each node's `s` are i64 (`pmin` = `i64::MAX` when empty). A time is converted
  once per scheduled message, f32 and integer only. A delay's message is at `cur + units(...)`, a host message at the
  next sample's start plus `units(...)` (a NaN delay is 0), an `env~` / `snapshot~` message at `A`. Delivery: `A`
  advances by a tick at a tick start only (Pd's tick end), and at every sample, while `pmin < A`, `pdlang_q_run` pops
  the head (signed i64 compares) unless it is a host message whose own sample is not reached yet (rule P's slack, next
  item): then it stops and that message waits, and so does every node after it. So a patch node runs at the start of
  the tick that holds its time, a host message at its own sample, and what a host message's body schedules into the
  current tick runs at once; FIFO on equal times, the loadbang first. A pd-mode `line~` message delivered mid-tick
  (`now & 63 != 0`) starts its ramp there (`control::PdLine::msg_mid`: `inc = (v - c) / (64 nticks - o)`, `biginc =
  64 inc`, `f = c`, `value = c - o inc`, `c` the current output) and a mid-tick `stop` holds the current output. An
  `env~` / `threshold~` output keeps its tick timing (queued at `A` during a tick's last sample, delivered at the next
  tick start) and a `snapshot~` still returns the last sample of the last whole tick. A `print` reports its sample with
  rule P's 1/128 sample slack and `timer` reads the time since its start, an i64 in its two cells (next item). No f64
  is left in `pdlang_q_ins`, the queue part of `pdlang_process` or the host message input. The deviation
  `sample-clock` (docs/DESIGN-compat.md). `libpd` mode keeps Pd's f64 time exactly.
- **pdlang mode: the clock counts Pd's own time.** A time is an i64 count of 2^-16
  Pd time units (`control::SClock`, 14112 << 16 per ms), so a delay is exact; the pd words are 12 (libpd mode's 8 and 16
  more ctx bytes): the `TPT` slot holds Pd's tick (libpd mode's
  binary32 `TPT` times 2^16) as an i64, then word 8 `us = (14112000 << 16) / sr` (u32, the units per sample), word 9
  the tick's 32 fraction bits below the unit, word 10 `A`'s own 32 fraction bits, word 11 a pad (all set by
  `pdlang_init`; `TPT` in f64 there). A delay word holds its f32 ms, as in libpd mode (a `SetSamples` converts
  as libpd mode does). Per scheduled message, f32 and integer only: `w = fptoui.sat.i32(ms)`, `y = (ms - (float)w) *
  2^21`, `w2 = fptoui.sat.i32(y)`, `f = fptoui.sat.i32((y - (float)w2) * 441 + 0.5)`, `units = w * (14112 << 16) + w2 *
  441 + f` (exact for any ms with at most 21 fraction bits). A host message is at `A - (-now & 63) * us + units(...)`;
  at a tick start `A += TPT` with the carry of word 10; a host message is due when `s + (us >> 7) < A - (63 - (now &
  63)) * us`; a `print` / host output reports `(cur + (us >> 7)) / us` (an i64 division); `timer` reads `(float)(cur -
  start) / (float)(14112 << 16)`. Range: 2^63 units = 115 days; a delay of 2^32 ms or more saturates.

## libpd / pdlang mode: raw filter scalars and queue-driven `biquad~` coefficients

hvcc mode has none of this (no cell).

- **Raw filter scalars: no new cell kind.** A control edge into an inlet of `rpole~` `rzero~` `rzero_rev~` `cpole~`
  `czero~` `czero_rev~` that has no signal connection is lowered through an inserted message-driven `sig~` (init: Pd's
  scalar, the creation arg or 0), so it is a 4r `sig_cells` word on the queue path ("queue-driven `sig~` / `osc~`
  cells" above) and a folded constant on the static path. One word per such inlet.
- **`biquad~`: five words per queue-driven biquad~** (`QueuePlan::biquad_cells`) in the 4r state-cell area: `fb1 fb2 ff1
  ff2 ff3` (f32, Pd's `x_fb1` .. `x_ff3`), initialised to `sigbiquad_list` of the creation args (an unstable pole pair:
  all five 0). A list into the left inlet writes all five (Pd's stability test at dispatch time); a float there is the
  input scalar, unused while a signal is connected, and writes nothing. Each sample, after its due messages, the five
  words are loaded as the sig~ words are and the filter (`sigbiquad_perform`) reads them. A queue plan with no such
  biquad~ has an empty list and no such word.
- **The filter state is cell group 2's:** a pd-mode biquad~ keeps the four f32 slots of cell group 2 (`biquadI_xm1` = Pd's
  `x_last`, `_xm2` = `x_prev`; `_ym1` / `_ym2` are unused), so `pdlang_ctx_size` changes only by the queue words above.

## Control `line` in libpd / pdlang mode

Design: `docs/DESIGN-pd-ticks.md` "Control `line` as built".
hvcc mode keeps hvcc's line.pd and its cells. In a pd-mode
queue plan a control `line` is one `__pd_line` primitive plus a `__delay` (one delay word and its slots, as any
`__delay`) instead of line.pd's objects, and holds Pd's `t_line` in 11 consecutive 4r cells from its first cell
(`control::PL_TARGET` ..):

| cell | type | content |
|---|---|---|
| 0 | f32 | `x_targetval` (init: the first argument) |
| 1 | f32 | `x_setval` (init: the first argument) |
| 2, 3 | f64 / i64 | `x_prevtime` (init 0): libpd mode Pd's f64 time, pdlang mode the sample clock's i64 (low word first, `align 4`) |
| 4, 5 | f64 / i64 | `x_targettime` (init 0), as cells 2, 3 |
| 6, 7 | f64 | `x_1overtimediff` (init 1.0), per time unit of the mode's clock |
| 8 | f32 | `x_in1`, the ramp time in ms (Pd's double is a converted float, so f32 is exact) |
| 9 | f32 | `x_grain` (init: the second argument, as given) |
| 10 | f32 | `x_gotinlet` (0.0 / 1.0) |

Only queue statements write them (`PdLineRamp`, `PdLineInv`, `PdLineStop` and `Store`s); the analyses treat all 11
as written by a non-`Store`. A pd-mode patch with a control `line` has none of line.pd's
cells and delays; the `examples/host-c` patches have no control `line`. The
value and time arithmetic is f64 in both pd modes (thumbv7em: soft-double calls per `line` message and tick).

## `fexpr~` in libpd / pdlang mode: the history rings

Design: `docs/DESIGN-parser.md` §3.9. hvcc mode refuses `fexpr~`. Each pd-mode `fexpr~` box is one filter slot (`FilterKind::PdFexpr`, cell group 2, in slot
order with the other filters; `pdfexprI_st`) of `1 + depth * (X + Y)` words (one more in a case below), all zeroed by `pdlang_init` (Pd's
`expr_dsp` callocs its previous-block buffers):

| word | type | content |
|---|---|---|
| 0 | i32 | the ring position, 0 .. depth-1: where this sample's values go |
| 1 + r * depth + j | f32 | ring r's word j: the `$x` inlets read with an index below 0 first (inlet order), then the expressions read as `$y` (box order) |
| 1 + depth * (X + Y) | i32 | only when inlet 1 ends typed by a bare `$y` (Pd's ET_YO) and the box reads `$x1` back, or when the box has a history index computed at every sample: the sample's position in Pd's 64-sample block, 0 .. 63; with ET_YO a `$x1[-m]` read at a position below m is 0 (Pd never saves inlet 1's block then); a run-time index reads it for Pd's out-of-bound rule (docs/DESIGN-parser.md §3.9) |

`depth` is the largest number of samples the box reads back (1 .. 64; a constant fractional index reads one sample
further than its integer part; a box that reads only `$xN` itself has depth 0 and one word). A box with a history
index computed at every sample (`$x1[-$x2]`) has depth 128, Pd's current and previous 64-sample blocks of each
inlet and expression it reads back: `1 + 128 * (X + Y) + 1` words. Each sample loads the words it reads, computes
every expression, stores this sample's inputs and results at the position and advances it (mod depth). The rings
span process calls of any length: they hold samples, not Pd's blocks.

A box with a lowered method into its left inlet (`stop`, `start`, `clear`, `clear x#` / `clear y#`, `set`:
docs/DESIGN-parser.md §3.9) has more f32 words after those: the count of bare `clear` messages last applied, then one
per distinct `clear x#` / `clear y#` / `set` method, its count last applied (each 0 at init). The stop flag and the
counts are carrier `sig~` cells of their own; while the flag is set the box's words keep their values. A changed
count applies its method to the rings at that sample (a tick's first): `clear` zeroes a ring, `set`'s value i goes
to the ring word `(position - 1 - i) mod depth`.

## Tables written at run time in libpd / pdlang mode

Design: `docs/DESIGN-control-runtime.md` section 50. hvcc mode keeps
its static `__tabwrite` (no cell). In a pd-mode queue plan each table that a control `tabwrite NAME` or
`array set NAME` writes is a run of `len` consecutive 4r cells (f32, one per point, `QueuePlan::mtabs` = (name, first
cell, len)), initialised by `pdlang_init` with Pd's load-time contents (an `#X array`'s `#A` values, the rest 0;
`table` / `array define` zeros; `len` = Pd's size, 100 when absent or below 1; at most 65536). Each `tabwrite` box adds
one cell after it (its `x_ft1`, the index inlet, init 0) and each `array set` box with a connected onset inlet adds two
(`x_onset` = the creation onset, a scratch word 0). The cells are allocated where the queue simulation first reaches
the table or box, among the other 4r state cells, so the ctx of such a patch grows by these words and the following
cells move; a patch with no such table has no such cell. Only `StoreAt` (a write at
an index clamped to `0 .. len - 1`) and `Store` write them; `CellAt` reads them. A pd-mode
`tabread~` / `tabread4~` over such a table reads the same cells in the sample loop (`QueueRt::mtab_words`); it adds no
cell. A pd-mode `tabosc4~` / `tabplay~` over such a table reads
the same cells too, and adds no cell.

## libpd mode (`-fcompat=libpd`): `line~`'s block ramp

Design: `docs/DESIGN-pd-ticks.md` rule L and "Step 3 as built"; Pd 0.56-5 `d_ctl.c:92-124, 164-193`. A `line~` on the
static schedule of a libpd-mode plan with no timed part (`ControlPlan::pd_ticks` is `Some`, also with no
`del` dispatch) or on a libpd-mode queue (`QueuePlan::pd`) has seven cells instead of hvcc's four. hvcc mode, and a
libpd-mode plan with a timed part, keep the four cells and hvcc's kernel.

| cell | type | content (`crate::control::PdLine`) |
|---|---|---|
| `lineI_n` / 4r word +0 | i32 | `ticksleft`: whole 64-sample ticks left in the ramp |
| `lineI_x` / +1 | f32 | `value`: the ramp's value at the last tick border |
| `lineI_m` / +2 | f32 | `inc = (1/64) * biginc`, the per-sample step |
| `lineI_t` / +3 | f32 | `target` |
| `lineI_pdbi` / +4 | f32 | `biginc = (target - value) / nticks`, the per-tick step |
| `lineI_pdf` / +5 | f32 | `f`, the running output inside the current tick |
| `lineI_pdrt` / +6 | i32 | `retarget`: a pending ramp's `nticks` (0 = none), Pd's `x_retarget` with `x_inletwas` folded in |

All seven are 0 at init. Static cells 4i keep their order; the `3 x L` `pd*` cells come right after the last
`lineI_t` (line 0's three, then line 1's, ...). On the queue the seven words are consecutive in the 4r cell words.
A queue `line~` with an edge into its right inlet has an eighth word right after them, `x_inletvalue` (f32, 0 at
init; `QSim::line_in_cell`): a float into the right inlet stores it, the next float into the left inlet ramps over
it when it is > 0 (then stores 0) and jumps otherwise (`d_ctl.c:164-178`). A `line~` with no such edge keeps seven.
On the static schedule the same value is the compile-time simulation's (`Sim::pd_line_in`), with no cell.

- **Messages** (`line_tilde_float` / `line_tilde_stop`): a ramp `<v> <ms>` with `ms > 0` stores `target = v`,
  `retarget = nticks`, `nticks = max(1, fptosi.sat((float) ms * ((float) sr / 64000)))`; on the static schedule
  `nticks` is a `ctl_kK` constant computed by `pdlang_init` (cell 9 then holds nticks, not samples), on the queue it
  is computed in the body from 4r's `sr64` words. A jump (`<v>`, `ms <= 0` or NaN) stores `value = target = v`,
  `ticksleft = retarget = 0`. `stop` stores `target = value`, `ticksleft = retarget = 0`.
- **Kernel, per sample, with `lo = now & 63`.** At `lo == 0`: `value = 0` if `PD_BIGORSMALL(value)` (bits 29 and 30
  equal); if `retarget != 0`: `ticksleft = retarget`, `biginc = (target - value) / (float) retarget`,
  `inc = (1/64) * biginc`, `retarget = 0`; then `f = value` if `ticksleft != 0`, else `value = target`. Output `f`
  (then `f += inc`) while `ticksleft != 0`, else `target`. At `lo == 63` with `ticksleft != 0`: `value += biginc`,
  `ticksleft -= 1`. Straight-line selects, f32 only (no f64 in the kernel).
- **A `line~` in a region** (a `block~ N [overlap]` canvas, libpd / pdlang mode; `QueuePlan::line_blocks`): the same
  seven queue words, in runs of the canvas instead of ticks. Always on the queue. Its ramp's
  `nticks = max(1, fptosi.sat((float) ms * (((float) sr * overlap) / (1000 N))))` (no mid-tick ramp); the region's run
  steps it, with `lo` the run's sample `0 .. N - 1`, `inc = (1/N) * biginc` and the update at `lo == N - 1`; the block
  loop does not.
