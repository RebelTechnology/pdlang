# Design: host-placed ctx blocks

How the one host-owned ctx (`docs/STATE-ABI.md`) is split into blocks that a host with tiered memory can place one by
one, what the ABI looks like, where the code changes, what it buys on the measured patches, and the build steps.
Background and the operator's prototype: `docs/RESEARCH-memory.md` section 4 and `844c83ab:harness/testdata/owl-math/RESULTS.md`
section 4 (one delay buffer moved to its own block: 3300 -> 900 cycles/sample on OWL Genius, output bit-identical).
Every code site below is named as it is at project commit e9cd8f9e. The measurements (section 5) and their scripts are
in the loop repo's `evidence/cycle199/w4-memdesign/` (`ctxsplit.py`, `summarize.py`, `table.md`, `probe/`).

## 1. Today

- **One allocation.** The host allocates `pdlang_ctx_size()` bytes (16-aligned), calls `pdlang_init(ctx, sr)`, then
  `pdlang_process(ctx, out, n)` (or `pdlang_process_in`) per block; `pdlang_send(ctx, ...)` and the imports
  `pdlang_host_print(ctx, ...)` / `pdlang_host_send(ctx, ...)` take the same pointer. pdlang allocates nothing and
  defines no globals in a ctx module.
- **One allocator, one addressing primitive.** Every state cell is created by `StateAlloc` (`lower/rt.rs`: `alloc`,
  `alloc_words`, `alloc_array`, `alloc_f64`) at the next 4-byte word, in the order `pdlang_init` is emitted; the
  address is always `ctx_slot_ptr(ctx, word)` = `getelementptr i8, ctx, 4 * word`, a constant offset from the one
  pointer. `pdlang_process` re-derives every slot pointer from its own `ctx` parameter (`emit_ctx_process`, `pp` and
  `remap`), so the whole layout is "a list of (name, first word, words) slots", in allocation order.
- **Computed offsets stay inside a slot.** A delay line's ring (`del<T>_buf`), a written table (`pdtabw<I>_st`), the
  queue block (`q_state`, with its env~ windows and the run-time tables, `QueueRt::mtab_words`) and the fexpr~ rings
  are each ONE slot, and every computed index (`w`, `r`, a `tabread4~` index, a queue node index) is added to that
  slot's own base. No code computes an address from one slot into another. This is what makes the split possible
  with no change to any kernel: moving a slot means changing only how its base pointer is formed.
- **The large slots sit in the middle.** Slots are allocated in init order: the k-rate constants and the queue block
  come after the delay buffers, so in a patch with a 375 KB delay every per-sample cell after it is reached with a
  `movw`/`movt` address on thumbv7em (a Thumb-2 `ldr` immediate reaches 4095 bytes, a `vldr` 1020; FascinationMachine I
  in pdlang mode: 62 `movw` in `pdlang_process`, `probe/work/fmI_pdlang/pdlang_O2.s`, counted in `probe/probe.log`).

## 2. The block model

### 2.1 Which state goes in which block

| Block | What goes in it (STATE-ABI.md group) | Access estimate | Count |
|---|---|---|---|
| **hot** (block 0) | every cell smaller than 1 KB: oscillator phases and increments (1, 5, 4j-4l), filter cells and coefficients (2, 6), noise~ (3), s~/r~ and throw~ vars (4), delay heads and sizes (4b, 4c, 7), the static schedule cells (4e, 4f, 4i, 8, 9), the timed-delivery cells, fexpr~ / tabosc4~ / tabplay~ slots, a written table's 130-word header (`TABW_PH` .. `TABW_VAL`), the 64-word previous-block rings `srblk<I>_buf`, the k-rate constants, the block base pointers (2.4); in the first steps also the whole queue block (below) | every cell is read or written every sample, or once per `pdlang_process` call (the k-rate constants) | 1 |
| **control** (part of hot until step B5) | the queue's node pool: times, links, targets, payloads, delay slots (`QLayout` `ts` .. `msk`); the static / timed schedules' arrays (`ctl_sts`, `ctl_ord`, `tev_*`, `tdv_*`) | per message / per tick; the queue's head words (`q_min`, `QW_HEAD`, the pd words) are read every sample and stay hot | 0-1 |
| **delay** | each `del<T>_buf` ring (cap + 1 words) | 1 write + 1 read per `delread~` per sample (vd~: 4 reads, its interpolation) | 1 per used `delwrite~` table |
| **table** | the points of each table written at run time: a `tabwrite~` writer's `pdtabw<I>_st` words 130.. (`TABW_BUF`); a run-time `tabwrite` / `array set` table's queue cells (`QueuePlan::mtabs`) | per reader per sample: 1 (`tabread~`, `tabplay~`), 4 (`tabread4~`, `tabosc4~`); 1 write per sample while a `tabwrite~` records; per message for a control `tabwrite` | 1 per table |
| **env** | one `env~`'s window weights and buffer (`1 + 3 * window` queue words, `env_words`), when 1 KB or more | 1 write per sample, the window sum once per period | 1 per large env~ |
| **init** | hvcc-mode control tables `tab<T>_buf` (STATE-ABI 4s): written by `pdlang_init`, never read or written after it (4s "Run time") | none at run time | 1 per table |

Rules:
- **The 1 KB rule.** An array slot of 256 words or more gets its own block; everything smaller joins the hot block.
  1 KB keeps every hot offset short and puts nothing a fast memory needs into a big block: on the measured rows the
  largest hot+control total is 13 KB (section 5), so the rule never fills TCM with state that is not touched every
  sample. The threshold is a compile-time constant; an option is not needed for the rows measured (question Q4).
- **The written-table header is split from its points.** A `tabwrite~` touches its header every sample (phase, the
  staged index and value); the points are touched once per sample and reader. The header goes to hot, the points to
  their table block, so the per-sample header traffic stays in fast memory even when a 562 KB looper table does not.
- **One block per buffer, not per class.** Two 375 KB delays are two blocks, so a first-fit heap can put one in D1
  and the other in SDRAM (FascinationMachine I-V, section 5).
- **A future block of the same kind.** The run-time symbol pool and written texts of `docs/DESIGN-symbols.md` (ESC14,
  loop PLAN.md K8: all modes static, caps at compile time) are queue-side state touched per message: the pool
  (`P * L / 4 + P` words, 17 KB at P 256, L 64) is a control-class block of its own; a written text's `2 C + 2` words
  join the hot block under 1 KB and are a table-class block above it.

### 2.2 Order and alignment

- **Order in the block table:** hot (0), then control, then delay / table / env blocks in allocation order, init
  blocks last. The table's order is only an index; the host chooses its own allocation order from the access class
  and size (section 3.3).
- **Alignment:** every block is 16-aligned and a multiple of 16 bytes, as the ctx is today (`CTX_ALIGN`). Inside a
  block the 4-byte grid is unchanged (`CTX_SLOT_BYTES`), except the base-pointer words (2.4), which take the target's
  pointer size and alignment (4 on thumbv7em and wasm32, 8 on a 64-bit native target). A host may over-align (32 for
  the Cortex-M7 D-cache line); pdlang never needs more than 16.
- **Back-to-back layout.** For the one-pointer entry points (3.2) the blocks are laid out in table order, each at
  the next 16-byte boundary; `pdlang_ctx_size()` is the end of the last one. The hot block is first, so every hot
  offset is small whatever the patch's buffers are.

### 2.3 How a block's base reaches the code

The hot block's base is the pointer every entry point already takes. Each other block's base is a **pointer word in
the hot block**, allocated (as a hot slot) when the block is created:
- `pdlang_init_blocks(blocks, sr)` (3.2) reads `blocks[i]` from its argument array when it creates block `i`, stores
  it in that word and uses it as the block's base for the rest of init (the memset / memcpy that initialise it);
- `pdlang_process`, `pdlang_send` and the queue functions load the word once, where `pdlang_process` derives
  its slot pointers today (`emit_ctx_process`'s `pp`), and address the block from it with the same constant offsets
  and computed indices as now. The queue functions get the hot pointer already (`pdlang_q_run(block, ctx, now)`, the
  print ctx), so a run-time table moved out of `q_state` is reached through the same word.

Two strides meet here and are easy to confuse: a block's base in the ctx is a **byte offset** (`ctx + offset_i`;
`ctx_slot_ptr` adds a count of 4-byte words), while the host's `blocks` parameter is a `void *const *` whose element
`i` (`&blocks[i]`, `ctx_slot_ptr_elem`) strides by the target's pointer size. Mixing them addresses the wrong place.

The alternative is one extra argument per block on every entry point. Measured on thumbv7em (cortex-m4) asm of
`pdlang_process`: pdlang's own `-O0` IR, rewritten by `probe/split_ir.py` (only the moved slots' base changes), then
`opt -passes='default<O2>'` and `llc -mcpu=cortex-m4` (`probe/run_probe.sh`, log `probe/probe.log`; the unrewritten
`base` reproduces pdlang's own `-O2` instruction count exactly on the probe `pmem_split.pd`, the operator's shape:
16 x `osc~ -> lop~ -> *~` and a 3000 ms delay):

| Case (mode, moved slots) | base | header word | header + packed hot block | argument |
|---|---|---|---|---|
| pmem_split (hvcc, 1 delay) | 559 | 561 (+2) | 558 (-1) | 558 (-1) |
| pmem_split (pdlang, 1 delay) | 707 | 709 (+2) | 706 (-1) | 708 (+1) |
| MonoLooper (pdlang, its 562 KB table) | 523 | 511 (-12) | 510 (-13) | 511 (-12) |
| FascinationMachine I (hvcc, 2 delays) | 2880 | 2878 (-2) | 2841 (-39) | 2854 (-26) |
| FascinationMachine I (pdlang, 2 delays) | 4619 | 4688 (+69) | 4526 (-93) | 4687 (+68) |

(Static instruction counts of the whole function, not cycles. On MonoLooper and FascinationMachine I, pdlang's own
pipeline (`midend.rs`: no SLP, its `simplifycfg` options) gives a different count from `default<O2>` (615, 3045,
5305), so compare along a row, never with pdlang's own build. "Packed" also moves every slot after a moved buffer
down by its size, i.e. the hot block of 2.2; it removes the `movw` addresses of 1.)
- The header word costs one `ldr` per moved block per `pdlang_process` call and, in the largest function, register
  pressure (+1.5% instructions: spills of the extra base); the argument form costs the same (+68), so arguments buy
  nothing. Packing the hot block first more than pays for it (-2%). The operator's prototype measured 786 vs 787
  instructions and no cycle cost on the device.
- So: **a pointer word per block in the hot block**, with the hot block packed first. Every entry point keeps its
  signature.

## 3. The ABI

### 3.1 The block table

```c
enum { PDLANG_ACCESS_SAMPLE = 0,   /* touched every sample (hot, delay, table, env)   */
       PDLANG_ACCESS_CONTROL = 1 };/* touched per message / per tick (an unread run-time table; control from B5) */
typedef struct {
  const char *name;      /* for tools: "hot", "control", "delwrite~ <table>", "tabwrite~ <table>",
                            "table <name>", "env~ <k>", "table <name> (init)"                       */
  uint32_t size;         /* bytes, a multiple of 16                                              */
  uint32_t align;        /* bytes, a power of two, 16                                            */
  int32_t  access;       /* PDLANG_ACCESS_*                                                      */
  uint32_t per_sample;   /* estimated 4-byte accesses per sample (reads + writes), 0 for CONTROL;
                            the hot block's is its cell count                                      */
  uint32_t offset;       /* the block's byte offset in the back-to-back layout of pdlang_init(ctx) */
} pdlang_block_info_t;
int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);   /* returns the block count */
```

The form is `pdlang_param_info`'s (STATE-ABI "Host parameters"): `info == NULL` gives the count; an index out of range
leaves `info` untouched; the strings are module constants. Block 0 is always hot; every other block follows by
descending `per_sample`, ties smallest-first (the block number is `blocks[i]`'s index in `pdlang_init_blocks`, a
stated contract, operator decision Q1/Q2). The enum has no `PDLANG_ACCESS_INIT` (operator Q2): a large hvcc-mode
control table written by init only is reported as a `SAMPLE` block with `per_sample` 0 until B7 drops it. The table is
the source of truth for sizes; `per_sample` is an estimate (the compiler counts the readers and writers of the block
in the per-sample body) to rank blocks, never a contract.

### 3.2 Entry points

```c
void    pdlang_init_blocks(void *const *blocks, double sr);  /* blocks[i]: block i's base, size and align from the table */
/* unchanged: */
int32_t pdlang_ctx_size(void);                 /* the back-to-back size of every block */
void    pdlang_init(void *ctx, double sr);     /* = pdlang_init_blocks with blocks[i] = ctx + offset_i */
void    pdlang_process(void *hot, float *const *out, int32_t n);   /* hot = blocks[0] (= ctx for pdlang_init) */
int32_t pdlang_send(void *hot, ...);           /* and pdlang_host_print / pdlang_host_send get hot */
```

- **A single-tier host keeps today's behaviour.** It keeps calling `pdlang_ctx_size` / `pdlang_init(ctx, sr)`;
  `pdlang_init` becomes a small function that fills a stack array with `ctx + offset_i` and calls
  `pdlang_init_blocks`, so the output is bit-identical to today's. Only the private layout changes (STATE-ABI already
  says: "always size from `pdlang_ctx_size()`").
- **A tiered host** reads the table, allocates each block where it wants, calls `pdlang_init_blocks(blocks, sr)`, then
  `pdlang_process(blocks[0], out, n)`. Re-init (a new sr) is `pdlang_init_blocks` with the same bases. The host owns
  and frees every block; their contents before init are irrelevant (the 0xA5 rule holds per block). The blocks must
  not overlap each other or a channel buffer: `pdlang_process` is compiled on that assumption (a `noalias` hot
  pointer and an alias scope per block, STATE-ABI.md "Aliasing").
- **The instance handle is the hot block.** `pdlang_host_print` / `pdlang_host_send` receive `blocks[0]`, which is
  what `pdlang_process` was given, so a host that maps the pointer to its instance keeps working.
- **Lifetime rules 1-5 hold per block** (caller-owned, no globals, no allocation inside the object, not thread-safe
  per instance). The render ABI (`pdlang_render`: allocas and internal globals) is unchanged.
- **wasm32 and native** export the same functions; a flat-memory host simply uses `pdlang_init`.

### 3.3 Placement on OWL

The firmware's heap is first fit over ITCM 56K, DTCM 80K, D1 512K, SDRAM 8M. Allocating, in order, the hot block,
the control block, then the SAMPLE blocks smallest first, then INIT blocks, gives the placement of section 5 with no
knowledge of the memory map in pdlang. OWL Genius and Pedal differ only in the host's heap, not in the object.

### 3.4 The C header (`-emit-header`) and versioning

- `crates/pdlang-driver/src/driver/header.rs` `generate` declares what the module exports; it adds the enum, the
  struct, `pdlang_block_info` and `pdlang_init_blocks`, and, for static allocation on firmware without a call,
  `#define PDLANG_NUM_BLOCKS <n>` and `#define PDLANG_BLOCK_<i>_SIZE <bytes>` per block.
- **Versioning.** The change is additive: every existing entry point keeps its name, signature and meaning, so an
  old host works unchanged. A new host finds the block API through the object's header (`#define PDLANG_BLOCKS_ABI 1`,
  per patch beside the block sizes; the whole ABI's version is `PDLANG_CTX_ABI` in the shared `include/pdlang.h`) and the
  symbols. No run-time version function exists today and none is needed for this step (question Q3).

### 3.5 The alternatives

| | Block table + host-placed blocks (this design) | Host allocator callback (Faust's `dsp_memory_manager`) | Compile-time memory map |
|---|---|---|---|
| Who decides placement | the host, from the table, before init | the host, answering per-block requests during init | the compiler, from a device description |
| ABI | 2 exports, all others unchanged | 1 import or a function-pointer argument; init allocates | per-block named globals / sections, a linker script |
| No allocation inside the object | kept | broken in spirit: init calls out to allocate, and a re-init (new sr) allocates again unless the callback caches | kept, but by globals: one instance per program, contrary to "no globals" (STATE-ABI rule 1) |
| Single-tier host | unchanged (`pdlang_init(ctx)`) | must supply an allocator, or a default one is linked | unchanged only for the device it was built for |
| OWL Pedal vs Genius | same object | same object | two objects |
| Tools (memory report, `-MD`-style metadata, device-ergonomics item 79f22480) | the table is the report | none without a dry run | the map |
| Cost | ~100 B of rodata/text for the table; one `ldr` per moved block per call | the same plus the callback's error path (a NULL block) | none at run time; a build per device |

The callback form is a ten-line host helper over the block table (walk the table, call the allocator, call
`pdlang_init_blocks`), so the table subsumes it without putting it in the object; `examples/host-c/` can carry that
helper (step B4). The compile-time map fixes the object to one firmware and needs globals. **Recommendation: the
block table with host-placed blocks**, as the backlog item leans; the allocator stays a host-side helper.

## 4. Every place that lays out or addresses ctx state today

At e9cd8f9e (`crates/pdlang-codegen/src/lower/` unless a path is given). "-> X" is the block the state moves to.

| File | Function / item | What it does today | Change |
|---|---|---|---|
| `rt.rs` | `StateAlloc` (`alloc`, `alloc_words`, `alloc_array`, `alloc_f64`, `words`, `index_of`, `ctx_size`), `CTX_SLOT_BYTES`, `CTX_ALIGN` | the one allocator: slot list (type, name, init pointer, first word, words), ctx size | each slot gets a block id and a word inside its block; `alloc_words` picks the block by size (2.1); a block's base in init is `blocks[i]`; `ctx_size` = back-to-back end; the block table data |
| `rt.rs` | `ctx_slot_ptr` | `ctx + 4 * word` | `base(block) + 4 * word` |
| `rt.rs` | `StateAbi` | Render / Ctx | unchanged (Render keeps allocas and globals) |
| `rt.rs` | `build_timed_init` | `tev_next`, `tev_n`, `tev_ts`, `tev_tpl`, `tev_f`, `tev_pts`, `tdv_*`; `snap_arm`, `snap_v`, `thr_*` | arrays -> control (hot until B5); cells -> hot |
| `rt.rs` | `build_ctl_rt` | `ctl_now`, `ctl_ev`, `ctl_pd_a`, `ctl_pd_tpt`, `ctl_sts`, `ctl_ord`, `line<I>_*`, `kph<I>_inc`, `kosc<I>_inc`, `ksig<I>_v`; the print ctx (`st.ctxp`) | cells -> hot; `ctl_sts` / `ctl_ord` -> control (hot until B5); the print ctx is the hot base |
| `rt.rs` | `DelayRt` (`tables`, `blk_bufs`, `vd_insts`) | the per-sample views of the delay buffers and previous-block rings | the buffer pointers are the delay blocks' bases (remapped like every slot) |
| `build.rs` | `bgm_entry` | defines `pdlang_init(ctx, sr)` and `StateAlloc::new(Some(ctxp))` | defines `pdlang_init_blocks(blocks, sr)`; `pdlang_init` becomes the back-to-back wrapper |
| `build.rs` | `bgm_osc_slots` | `phase_l`, `phase_r`, `phase<N>`, pd-mode `PD_OSC_WORDS` phase arrays | hot |
| `build.rs` | `bgm_filt_hv`, `bgm_filt_user`, `bgm_filt_pd` | lop~ / hip~ / bp~ / biquad~ / rpole~ ... cells, `pdrpole<I>_st`, `pdcpole<I>_st`, `pdvcf<I>_st`, samphold~ | hot |
| `build.rs` | `bgm_filt_tab` | `pdfexpr<I>_st` (fexpr~ rings), `pdtabosc<I>_st`, `pdtabplay<I>_st`, `pdtabw<I>_st` (header + points, `TABW_BUF + n` words) | fexpr~ / tabosc4~ / tabplay~ -> hot (a fexpr~ ring of 1 KB or more -> its own SAMPLE block); `pdtabw`: header -> hot, points -> table |
| `build.rs` | `bgm_state_slots` | `noise<I>_x`, `srvar<I>` | hot |
| `build.rs` | `bgm_blk_rings` | `srblk<I>_buf` (64 words), `srblk_tick` | hot |
| `build.rs` | `bgm_delay_lines` | `del<T>_w`, `delr<K>_r` heads; `del<T>_buf` rings | heads -> hot; each ring -> its delay block |
| `build.rs` | `bgm_vd_tables` | `pdvd_tick`, `del<T>_th` | hot |
| `build.rs` | `bgm_ctl_rt`, `bgm_queue_cells` | build the schedule / queue and record `QueueRt`'s cell words (`sig_words`, `inc_words`, `mtab_words`, ...) | unchanged until B3; then a run-time table's words are (block, word) |
| `build.rs` | `bgm_ctl_tables` | `tab<T>_buf`: hvcc construction contents, after every other slot | -> init (or dropped, Q2) |
| `build.rs` | `bgm_finish` | calls `emit_ctx_process` | passes the block list |
| `abi.rs` | `emit_ctx_process` | stores the k-rate constants (`store_const`: `osc<I>_inc`, `filt<I>_*`, `del<I>_size`, `vd_s1k`, `pdvd_srv`, `del<I>_pdlim`, `del<I>_szf` / `_szm1`, `phs_f2sc`, `pdphs_conv32`, `ctl_k<I>`); defines `pdlang_process` / `pdlang_process_in` and re-derives every slot pointer from its `ctx` (`pp`, `remap`); defines `pdlang_ctx_size`, `pdlang_num_inputs`, `pdlang_ctx_max_sr`, `pdlang_send` (`ctx_slot_ptr` of `ctl_now` and `q_state`), `pdlang_param_info` (each a stub where the patch does not use it); `emit_process_pair`, called by `bgm_finish` last, adds the process entry point the patch does not need as a call into the other | constants -> hot; `pp` loads each block base once from its hot word; `pdlang_send` the same; adds `pdlang_block_info` |
| `abi.rs` | `emit_block_loop` | the per-sample body: delay write / read through `dl.tables` (buffer, head, size), `srblk` rings (`dl.blk_bufs`), queue delivery | unchanged: it uses the remapped pointers |
| `queue_init.rs` | `QLayout::of` | the queue block's regions: `ts`, `sq`, `tg`, `pay`, `ds`, `sl`, `msk`, `cells`, `sr`, `sr64`, `dummy`, `hcnt`, `env`, the pd words, `fr`, `hint` | B3: the run-time tables leave `cells`; B5 (if needed): the node regions split from the head words |
| `queue_init.rs` | `build_queue_init` | allocates `q_state` (`st.alloc_array(.., "q_state", lay.words)`), stores every word, the cells (`q.cell`, `q.rcell`), the mtab contents | `q_state` -> hot (control from B5); each mtab -> a table block (B3) |
| `queue_init.rs` | `env_words`, `env_size`, `pd_env_base`, `build_env_init`, `build_pd_env_init`, `build_env_kernel`, `build_pd_env_kernel` | the env~ region in `q_state` | an env~ of 1 KB or more -> its env block (B5) |
| `queue_init.rs` | `QueueRt` (`base`, `cells_off`, `mtab_words`, ...), `qw`, `qwc`, `qf64`, `emit_queue_delivery`, `emit_pdlang_host_run` | the queue functions take `base` (`q_state`) and the ctx (print ctx) | unchanged; a moved region is reached from the hot pointer |
| `eval/tabsig.rs` | `tabw_word`, `mtab_buf`, `mtab_len`, `table_global` | a written table's word (from the `pdtabw` base), a run-time table's points (queue cells), the read-only tables' private constants | `tabw_word` at or past `TABW_BUF` -> the table block's base; `mtab_buf` -> the mtab's block base; `table_global` stays rodata |
| `delay.rs` | `pd_size_ir`, `pd_head_ir`, `pd_vd_ir` | Pd's delay size / head in init, vd~'s read through `v.buf` | unchanged (they get the buffer pointer) |
| `build.rs` (doc comment near line 97), `docs/STATE-ABI.md` | the ctx ABI's documentation | | the block table section, the per-block layout |
| `crates/pdlang-driver/src/driver/header.rs` | `generate` | the C header of the exports | 3.4 |
| host side: `examples/host-c/main.c`, `harness/pdlang_ctx_shim.c`, `harness/pdlang_param_shim.c`, `harness/pdlang_print_shim.c`, `harness/pdlang_midi_shim.c`, `harness/pdlang_ctx_shim_wasm.c`, the loop repo's `pdlang-tools/bench/bench_pd_driver.c`, `harness/owl/pdlang_owl_shim.c`, `devx/hosts/host_pdlang.c` | allocate `pdlang_ctx_size()` and call `pdlang_init` | unchanged (wrapper); one shim gains a block-placing mode for the self-check (B2), the OWL shim allocates per block (B6) |

## 5. Measurements

`ctxsplit.py` compiles every row with `pdlang -S -emit-llvm -O0 --target=thumbv7em-none-eabihf -fcompat=<mode>`
(release build of e9cd8f9e; thumbv7em's default `--max-sample-rate` 48000, as on the pedal) and reads `pdlang_init`'s
slot offsets and `pdlang_ctx_size` from the IR, then classifies every slot by 2.1 (`summarize.py`). Rows: the OWL
library's 70 main files (`harness/plib/main-files.txt`; "gate" = listed in `harness/plib/gate-patches.txt`, which are
also exactly the rows of `harness/baselines/plibpd-*.json`), FascinationMachine I-V, the 15 OWL device kit probes
(`harness/owl/devtest/probes/`). Log: `ctxsplit.log`, data `ctxsplit.json`, tables `table.md`.

Each cell: `ctx today -> hot+control [+ n large blocks: their total]`; `!` = today's ctx does not fit DTCM (80 KB);
`(init ..)` = init-only tables under 1 KB; `x` = the mode refuses the patch. K = 1024 bytes. The `owl` column is the
measured build's `-fcompat=owl`, a mode the compiler no longer has (equal to the `hvcc` column on every row but `_Lich_Melsputter`); the OWL
build is now `pdlang` or `hvcc` mode with the device flags (DESIGN-compat.md "The OWL target and the device flags").

| row | gate | hvcc | libpd | pdlang | owl |
|---|---|---|---|---|---|
| Granular_Delay | yes | 101.0 K! -> 7.2 K + 1: 93.8 K | 102.3 K! -> 8.3 K + 1: 94.0 K | 102.3 K! -> 8.3 K + 1: 94.0 K | 101.0 K! -> 7.2 K + 1: 93.8 K |
| Cloud_Delay | yes | 944.7 K! -> 7.2 K + 1: 937.5 K | 946.3 K! -> 8.6 K + 1: 937.8 K | 946.4 K! -> 8.6 K + 1: 937.8 K | 944.7 K! -> 7.2 K + 1: 937.5 K |
| 5_oscillator | yes | 7.6 K -> 7.6 K | 9.0 K -> 9.0 K | 9.1 K -> 9.1 K | 7.6 K -> 7.6 K |
| FmDronePoly |  | x | x | x | x |
| _Lich_Polysequencer |  | x | x | x | x |
| ACID_Groovebox | yes | 7.4 K -> 7.3 K (init 84 B) | 8.7 K -> 8.6 K (init 84 B) | 8.7 K -> 8.6 K (init 84 B) | 7.4 K -> 7.3 K (init 84 B) |
| 4_saw | yes | 7.2 K -> 7.2 K | 8.2 K -> 8.2 K | 8.3 K -> 8.3 K | 7.2 K -> 7.2 K |
| _LICH_Margot_Chorus | yes | 46.2 K -> 8.7 K + 2: 37.5 K | 48.0 K -> 10.0 K + 2: 38.0 K | 48.1 K -> 10.0 K + 2: 38.0 K | 46.2 K -> 8.7 K + 2: 37.5 K |
| FmPerc | yes | 7.2 K -> 7.2 K | 8.4 K -> 8.4 K | 8.4 K -> 8.4 K | 7.2 K -> 7.2 K |
| Fascination_I | yes | 760.7 K! -> 10.6 K + 2: 750.0 K | 763.3 K! -> 12.8 K + 2: 750.5 K | 763.3 K! -> 12.8 K + 2: 750.5 K | 760.7 K! -> 10.6 K + 2: 750.0 K |
| _Lich_Melsputter |  | 11.6 K -> 11.5 K (init 84 B) | x | x | 11.2 K -> 11.2 K (init 84 B) |
| Fascination_III | yes | 760.3 K! -> 10.3 K + 2: 750.0 K | 762.7 K! -> 12.1 K + 2: 750.5 K | 762.7 K! -> 12.2 K + 2: 750.5 K | 760.3 K! -> 10.3 K + 2: 750.0 K |
| Fascination_IV | yes | 761.0 K! -> 9.9 K + 2: 750.0 K (init 1.1 K) | 763.5 K! -> 11.9 K + 2: 750.5 K (init 1.1 K) | 763.5 K! -> 11.9 K + 2: 750.5 K (init 1.1 K) | 761.0 K! -> 9.9 K + 2: 750.0 K (init 1.1 K) |
| FmDroneDelay | yes | 382.2 K! -> 7.2 K + 1: 375.0 K | 383.7 K! -> 8.4 K + 1: 375.3 K | 383.7 K! -> 8.4 K + 1: 375.3 K | 382.2 K! -> 7.2 K + 1: 375.0 K |
| Karl_bird_generator |  | x | x | x | x |
| Kick_Drum | yes | 7.2 K -> 7.2 K | 8.4 K -> 8.4 K | 8.4 K -> 8.4 K | 7.2 K -> 7.2 K |
| ChiptuneGroovebox |  | x | x | x | x |
| complexoscV2 |  | x | x | x | x |
| PD_Sampler_Looper_tutorial | yes | 570.4 K! -> 7.9 K + 1: 562.5 K | 571.2 K! -> 8.6 K + 1: 562.5 K | 571.2 K! -> 8.7 K + 1: 562.5 K | 570.4 K! -> 7.9 K + 1: 562.5 K |
| Wavefolder | yes | 7.2 K -> 7.2 K | 8.7 K -> 8.7 K | 8.7 K -> 8.7 K | 7.2 K -> 7.2 K |
| Fascination_II |  | x | x | x | x |
| Fascination_V | yes | 758.0 K! -> 7.9 K + 2: 750.0 K | 760.0 K! -> 9.5 K + 2: 750.5 K | 760.1 K! -> 9.5 K + 2: 750.5 K | 758.0 K! -> 7.9 K + 2: 750.0 K |
| _Lich_TanhOD_Hyperbolic_Tangent_Overdive |  | 103.3 K! -> 7.3 K + 4: 96.0 K | 104.4 K! -> 8.4 K + 4: 96.0 K | 104.4 K! -> 8.4 K + 4: 96.0 K | 103.3 K! -> 7.3 K + 4: 96.0 K |
| _Lich_Randelope |  | x | x | x | x |
| _Lich_Dual_sample_and_hold | yes | 7.9 K -> 7.9 K | 9.0 K -> 9.0 K | 9.0 K -> 9.0 K | 7.9 K -> 7.9 K |
| Encrypter | yes | 13.6 K -> 9.0 K + 1: 4.6 K | 13.2 K -> 10.4 K + 1: 2.8 K | 13.2 K -> 10.4 K + 1: 2.8 K | 13.6 K -> 9.0 K + 1: 4.6 K |
| TralfamadorianDelay |  | x | x | x | x |
| Harmonic_Sweep | yes | 11.1 K -> 8.8 K + 1: 2.3 K | 12.2 K -> 10.2 K + 1: 2.0 K | 12.2 K -> 10.2 K + 1: 2.0 K | 11.1 K -> 8.8 K + 1: 2.3 K |
| Liches_Brew_v1 | yes | 8.3 K -> 8.3 K | 9.6 K -> 9.6 K | 9.6 K -> 9.6 K | 8.3 K -> 8.3 K |
| FlynnsFrontier | yes | 9.8 K -> 9.8 K | 11.1 K -> 11.1 K | 11.1 K -> 11.1 K | 9.8 K -> 9.8 K |
| PD_Sine_Wave_Tutorial | yes | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| gamAray |  | x | x | x | x |
| GlitchyMonoLooper | yes | 570.4 K! -> 7.9 K + 1: 562.5 K | 571.2 K! -> 8.7 K + 1: 562.5 K | 571.3 K! -> 8.8 K + 1: 562.5 K | 570.4 K! -> 7.9 K + 1: 562.5 K |
| Quad_LFO |  | x | x | x | x |
| grstlzr | yes | 7.2 K -> 7.2 K | 8.3 K -> 8.3 K | 8.3 K -> 8.3 K | 7.2 K -> 7.2 K |
| EggBeater |  | x | x | x | x |
| sawcv8stamp | yes | 7.2 K -> 7.2 K | 8.2 K -> 8.2 K | 8.3 K -> 8.3 K | 7.2 K -> 7.2 K |
| sawcvstnoamp | yes | 7.2 K -> 7.2 K | 8.2 K -> 8.2 K | 8.3 K -> 8.3 K | 7.2 K -> 7.2 K |
| addi_seq | yes | 8.1 K -> 8.1 K | 9.4 K -> 9.4 K | 9.4 K -> 9.4 K | 8.1 K -> 8.1 K |
| Filtremolo | yes | 7.8 K -> 7.8 K | 9.0 K -> 9.0 K | 9.0 K -> 9.0 K | 7.8 K -> 7.8 K |
| PD_Phaser | yes | 44.7 K -> 7.2 K + 2: 37.5 K | 46.8 K -> 8.7 K + 2: 38.0 K | 46.8 K -> 8.7 K + 2: 38.0 K | 44.7 K -> 7.2 K + 2: 37.5 K |
| modulAtron |  | x | x | x | x |
| PdSineOscTest | yes | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| Pluck |  | x | x | x | x |
| Jet_Engine | yes | 7.3 K -> 7.3 K | 8.4 K -> 8.4 K | 8.4 K -> 8.4 K | 7.3 K -> 7.3 K |
| MonoLooper | yes | 570.4 K! -> 7.9 K + 1: 562.5 K | 571.2 K! -> 8.7 K + 1: 562.5 K | 571.2 K! -> 8.7 K + 1: 562.5 K | 570.4 K! -> 7.9 K + 1: 562.5 K |
| improved_PD_template | yes | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| quadsine |  | x | x | x | x |
| _Lich_tuplet_trigger_sequencer | yes | 9.5 K -> 9.5 K | 11.2 K -> 11.2 K | 11.2 K -> 11.2 K | 9.5 K -> 9.5 K |
| _LICH_2LFO_GATER | yes | 7.6 K -> 7.6 K | 8.8 K -> 8.8 K | 8.8 K -> 8.8 K | 7.6 K -> 7.6 K |
| Desktop_Sampler | yes | 45.4 K -> 7.9 K + 2: 37.5 K | 46.1 K -> 8.6 K + 2: 37.5 K | 46.2 K -> 8.6 K + 2: 37.5 K | 45.4 K -> 7.9 K + 2: 37.5 K |
| Lich_DMTF | yes | 7.4 K -> 7.4 K | 8.5 K -> 8.5 K | 8.5 K -> 8.5 K | 7.4 K -> 7.4 K |
| Roto | yes | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| PhaseClocks | yes | 7.2 K -> 7.2 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.2 K -> 7.2 K |
| Flanjoe | yes | 11.0 K -> 7.2 K + 2: 3.8 K | 12.8 K -> 8.5 K + 2: 4.3 K | 12.8 K -> 8.6 K + 2: 4.3 K | 11.0 K -> 7.2 K + 2: 3.8 K |
| Gate_Logic_NOR_Lich_ | yes | 7.1 K -> 7.1 K | 8.1 K -> 8.1 K | 8.1 K -> 8.1 K | 7.1 K -> 7.1 K |
| Gate_Logic_XOR_Lich_ | yes | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| Gate_Logic_AND_Lich_ | yes | 7.1 K -> 7.1 K | 8.1 K -> 8.1 K | 8.1 K -> 8.1 K | 7.1 K -> 7.1 K |
| Gate_Logic_OR_Lich_ | yes | 7.1 K -> 7.1 K | 8.1 K -> 8.1 K | 8.1 K -> 8.1 K | 7.1 K -> 7.1 K |
| _LICH_ADSR_envelope | yes | 7.4 K -> 7.4 K | 8.5 K -> 8.5 K | 8.6 K -> 8.6 K | 7.4 K -> 7.4 K |
| Gate_Logic_NAND_Lich_ | yes | 7.1 K -> 7.1 K | 8.1 K -> 8.1 K | 8.1 K -> 8.1 K | 7.1 K -> 7.1 K |
| Gate_Logic_XNOR_Lich_ | yes | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| _LICH_VCA_and_LFO_vibratto | yes | 7.2 K -> 7.2 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.2 K -> 7.2 K |
| 1927 |  | x | x | x | x |
| Holdstill |  | x | x | x | x |
| Dustbowl |  | x | x | x | x |
| Grost |  | x | x | x | x |
| MagusCVTrigger | yes | 9.2 K -> 9.2 K | 10.5 K -> 10.5 K | 10.5 K -> 10.5 K | 9.2 K -> 9.2 K |
| SlowCollapse |  | x | x | x | x |
| messydelay | yes | 59.5 K -> 8.8 K + 3: 50.6 K | 61.4 K -> 10.0 K + 3: 51.4 K | 61.5 K -> 10.0 K + 3: 51.4 K | 59.5 K -> 8.8 K + 3: 50.6 K |
| FascinationMachineI |  | 760.7 K! -> 10.6 K + 2: 750.0 K | 763.3 K! -> 12.8 K + 2: 750.5 K | 763.3 K! -> 12.8 K + 2: 750.5 K | 760.7 K! -> 10.6 K + 2: 750.0 K |
| FascinationMachineII |  | 760.6 K! -> 10.6 K + 2: 750.0 K | 763.5 K! -> 12.9 K + 2: 750.5 K | 763.5 K! -> 13.0 K + 2: 750.5 K | 760.6 K! -> 10.6 K + 2: 750.0 K |
| FascinationMachineIII |  | 760.3 K! -> 10.3 K + 2: 750.0 K | 762.6 K! -> 12.1 K + 2: 750.5 K | 762.7 K! -> 12.1 K + 2: 750.5 K | 760.3 K! -> 10.3 K + 2: 750.0 K |
| FascinationMachineIV |  | 761.0 K! -> 9.9 K + 2: 750.0 K (init 1.1 K) | 763.5 K! -> 11.9 K + 2: 750.5 K (init 1.1 K) | 763.5 K! -> 11.9 K + 2: 750.5 K (init 1.1 K) | 761.0 K! -> 9.9 K + 2: 750.0 K (init 1.1 K) |
| FascinationMachineV |  | 758.0 K! -> 7.9 K + 2: 750.0 K | 760.0 K! -> 9.5 K + 2: 750.5 K | 760.0 K! -> 9.5 K + 2: 750.5 K | 758.0 K! -> 7.9 K + 2: 750.0 K |
| pdev_clip |  | 16 B -> 16 B | 32 B -> 32 B | 32 B -> 32 B | 16 B -> 16 B |
| pdev_combo |  | 187.6 K! -> 44 B + 1: 187.6 K | 187.9 K! -> 88 B + 1: 187.8 K | 187.9 K! -> 88 B + 1: 187.8 K | 187.6 K! -> 44 B + 1: 187.6 K |
| pdev_delay |  | 187.5 K! -> 28 B + 1: 187.5 K | 187.8 K! -> 20 B + 1: 187.8 K | 187.8 K! -> 20 B + 1: 187.8 K | 187.5 K! -> 28 B + 1: 187.5 K |
| pdev_hip |  | 32 B -> 32 B | 32 B -> 32 B | 32 B -> 32 B | 32 B -> 32 B |
| pdev_line |  | 224 B -> 224 B | 304 B -> 304 B | 320 B -> 320 B | 224 B -> 224 B |
| pdev_lop |  | 32 B -> 32 B | 48 B -> 48 B | 48 B -> 48 B | 32 B -> 32 B |
| pdev_noise |  | 16 B -> 16 B | 16 B -> 16 B | 16 B -> 16 B | 16 B -> 16 B |
| pdev_osc |  | 16 B -> 16 B | 32 B -> 32 B | 32 B -> 32 B | 16 B -> 16 B |
| pdev_param |  | 7.1 K -> 7.1 K | 8.2 K -> 8.2 K | 8.2 K -> 8.2 K | 7.1 K -> 7.1 K |
| pdev_phase |  | 224 B -> 224 B | 288 B -> 288 B | 304 B -> 304 B | 224 B -> 224 B |
| pdev_phasor |  | 16 B -> 16 B | 16 B -> 16 B | 16 B -> 16 B | 16 B -> 16 B |
| pdev_phhip |  | 32 B -> 32 B | 32 B -> 32 B | 32 B -> 32 B | 32 B -> 32 B |
| pdev_random |  | 208 B -> 208 B | 272 B -> 272 B | 288 B -> 288 B | 208 B -> 208 B |
| pdev_table |  | 16.9 K -> 932 B + 1: 16.0 K | 16.8 K -> 804 B + 1: 16.0 K | 16.8 K -> 820 B + 1: 16.0 K | 16.9 K -> 932 B + 1: 16.0 K |
| pdev_vcf |  | 32 B -> 32 B | 80 B -> 80 B | 80 B -> 80 B | 32 B -> 32 B |

Refusals (the same in every mode unless named; first error of pdlang mode, `ctxsplit.log` has each): MIDI input objects
whose control meets the signal graph (FmDronePoly, `_Lich_Melsputter` in the pd modes only), host parameters in a
shape pdlang does not take (TralfamadorianDelay, gamAray, modulAtron, Pluck, 1927), MIDI-input receivers (Holdstill,
Grost), table readers inside signal sub-patches (ChiptuneGroovebox, `_Lich_Randelope`, complexoscV2), other control
shapes (`_Lich_Polysequencer`, Karl_bird_generator, Fascination_II, Quad_LFO, EggBeater, quadsine, Dustbowl,
SlowCollapse).

**OWL Genius placement** (`summarize.py` `place`: the operator's first-fit heap over an EMPTY heap: ITCM 56K, DTCM
80K, D1 512K, SDRAM 8M; the firmware's own allocations are not modelled; hot, then control, then the large blocks
smallest first, init last). pdlang mode, every row whose ctx does not fit ITCM today (hvcc mode: `table.md`):

| row | ctx today | hot+ctl | large blocks (region) | SDRAM today -> split |
|---|---|---|---|---|
| Granular_Delay | 102.3 K D1 | 8.3 K ITCM | delay:del0_buf 94.0 K D1 | 0 B -> 0 B |
| Cloud_Delay | 946.4 K SDRAM | 8.6 K ITCM | delay:del0_buf 937.8 K SDRAM | 946.4 K -> 937.8 K |
| Fascination_I | 763.3 K SDRAM | 12.8 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 763.3 K -> 375.3 K |
| Fascination_III | 762.7 K SDRAM | 12.2 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 762.7 K -> 375.3 K |
| Fascination_IV | 763.5 K SDRAM | 13.0 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 763.5 K -> 375.3 K |
| FmDroneDelay | 383.7 K D1 | 8.4 K ITCM | delay:del0_buf 375.3 K D1 | 0 B -> 0 B |
| PD_Sampler_Looper_tutorial | 571.2 K SDRAM | 8.7 K ITCM | table:pdtabw0_st 562.5 K SDRAM | 571.2 K -> 562.5 K |
| Fascination_V | 760.1 K SDRAM | 9.5 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 760.1 K -> 375.3 K |
| _Lich_TanhOD_Hyperbolic_Tangent_Overdive | 104.4 K D1 | 8.4 K ITCM | init:tab0_buf 32.0 K ITCM, init:tab1_buf 32.0 K DTCM, init:tab2_buf 16.0 K DTCM, init:tab3_buf 16.0 K DTCM | 0 B -> 0 B |
| GlitchyMonoLooper | 571.3 K SDRAM | 8.8 K ITCM | table:pdtabw0_st 562.5 K SDRAM | 571.3 K -> 562.5 K |
| MonoLooper | 571.2 K SDRAM | 8.7 K ITCM | table:pdtabw0_st 562.5 K SDRAM | 571.2 K -> 562.5 K |
| messydelay | 61.5 K DTCM | 10.0 K ITCM | delay:del1_buf 9.6 K ITCM, delay:del0_buf 20.9 K ITCM, delay:del2_buf 20.9 K DTCM | 0 B -> 0 B |
| FascinationMachineI | 763.3 K SDRAM | 12.8 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 763.3 K -> 375.3 K |
| FascinationMachineII | 763.5 K SDRAM | 13.0 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 763.5 K -> 375.3 K |
| FascinationMachineIII | 762.7 K SDRAM | 12.1 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 762.7 K -> 375.3 K |
| FascinationMachineIV | 763.5 K SDRAM | 13.0 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 763.5 K -> 375.3 K |
| FascinationMachineV | 760.0 K SDRAM | 9.5 K ITCM | delay:del0_buf 375.3 K D1, delay:del1_buf 375.3 K SDRAM | 760.0 K -> 375.3 K |
| pdev_combo | 187.9 K D1 | 88 B ITCM | delay:del0_buf 187.8 K D1 | 0 B -> 0 B |
| pdev_delay | 187.8 K D1 | 20 B ITCM | delay:del0_buf 187.8 K D1 | 0 B -> 0 B |

Findings:
- **Every compiled row's hot+control blocks fit DTCM** (largest 13.0 KB, FascinationMachine II / IV in pdlang mode);
  so do the hot cells alone (at most 2.3 KB, Fascination_I in libpd mode). 18 rows have a ctx over 80 KB today; after the split none has hot
  state outside TCM on an empty heap.
- **What the split does not fix:** the buffers' own accesses. Cloud_Delay's 938 KB ring and the loopers' 562 KB
  table are bigger than D1 and stay in SDRAM; FascinationMachine I-V move one of two 375 KB delays into D1 (SDRAM
  bytes halved). The prototype's remaining 900 cycles/sample were these accesses (RESULTS.md section 4).
- **The queue dominates the hot side.** hot+control is 7-13 KB on most library patches; the hot cells alone are
  20 B - 2.3 KB. Most of the control part is the run-time queue's node pool (256 host-message nodes and their
  payloads, `QLayout` `ts` .. `pay`). This is why step B5 (splitting the node pool from the head words) is optional.
- **Dead state.** hvcc-mode control tables (`tab<T>_buf`, the init class) are never read after `pdlang_init`
  (STATE-ABI 4s "Run time"), yet `_Lich_TanhOD_Hyperbolic_Tangent_Overdive` carries 96 KB of them (its whole ctx goes
  to D1 today for 8 KB of live state), and Desktop_Sampler stores its 18.8 KB table twice (`tab0_buf` and the
  `tabwrite~` copy `pdtabw0_st`). Question Q2.
- **No row measured has a run-time table in the queue cells** (`mtab` 0 everywhere; MonoLooper's 32 reads are
  `tabread4~` over a `tabwrite~` table, the `pdtabw` class), and no `env~` region over 4.6 KB (Encrypter, hvcc mode).
- Limits: the split is read from IR names, so a slot whose GEP codegen preparation folded into another (`splitgep`)
  is counted in its neighbour; this moves at most a few words between hot and control (the large slots are always
  named). The `mtab` size is read from the patch text, not the IR.

## 6. Build steps

Each is one Worker task; each keeps the output bit-identical in every mode (checked by the full gate: the pdref,
plibpd, fmpd, plib and fm legs keep their baselines) and, where named, by a release `irdiff_mode.sh` per mode.

- **B1. Block classes in the allocator, back-to-back in the one ctx (no ABI change).** `StateAlloc` gets a block id
  per slot (2.1's rule, the `pdtabw` header / points split included); the layout is hot first, then each block at the
  next 16-byte boundary; `ctx_slot_ptr` adds the block's compile-time offset. Check: release irdiff in every mode is
  identical on every row with no slot of 1 KB or more, and on the others differs only in ctx offsets and
  `pdlang_ctx_size` (each block rounded to 16); unit test: every slot inside its block, the hot block first, the
  blocks disjoint and inside `pdlang_ctx_size`; the full gate.
  **Done.** `StateAlloc` (`lower/rt.rs`) records each slot's block; a block's pointer in `pdlang_init` is built at
  offset 0 and given its offset by `StateAlloc::finish` once the last slot is allocated, so a module with only hot
  slots builds the same IR. A split written table (`StateAlloc::alloc_tabw`) keeps addressing its points from the
  header's pointer: every point index adds `FilterInstance::tabw_pts` (the header-to-points distance in words, 130
  when unsplit) instead of `TABW_BUF`, which B2 replaces with the points block's base. Unit tests
  `lower/rt/layout_tests.rs` (a delay, a pd-mode and an hvcc-mode `tabwrite~` looper, fexpr~, an hvcc-mode control
  table, a queue patch with a 1 KB+ `q_state`; each ctx module also renders the render module's output bit for bit
  with guard bytes after the ctx). Release `irdiff_mode.sh` vs master, default rows (1731 rows, 6962 comparisons
  per mode): hvcc 157 differing (53 rows), libpd and pdlang 200 each (67 rows); every differing row has a slot of
  1 KB or more other than `q_state` and every row without one is identical (checked from each row's slot list; 2
  pd-mode rows with one are identical, their only large slot allocated last after a 16-aligned hot end). The
  lowering's own IR (`-O0`) of those rows differs only in ctx offsets, `pdlang_ctx_size`, and, on a row with a split
  written table, its points slot's pointer, its zeroing memset split in two and the points index constant; the
  optimised IR also in what LLVM derives from the offsets (`initializes` ranges, merged memsets, thumbv7em's split
  GEPs of offsets past 4095). pdref, plibpd and fmpd gates: 0 rows moved. Evidence: the loop repo's
  `evidence/cycle202/w1-blocks/RESULTS.md`.
- **B2. Base pointer words, `pdlang_init_blocks`, `pdlang_block_info`.** The hot pointer words of 2.3, `pdlang_init`
  as the wrapper, the table of 3.1. Check: a unit test that places the blocks of a delay patch, a looper and a queue
  patch in separate buffers (reverse order, gaps, 0xA5 guard bytes around each) and renders bit-identical output to
  `pdlang_init(ctx)` over every partition of `PDLANG_CTX_PARTITION`, with every guard untouched; the table's
  self-check (sizes multiples of 16, offsets back-to-back, sum = `pdlang_ctx_size`, block 0 hot); the full gate.
  **Done.** Each non-hot block gets a base-pointer word (two 4-byte words, a pointer on every target, stored and
  loaded `align 4`) allocated as a hot slot when the block is created (`StateAlloc::new_block_base`, lower/rt.rs).
  `pdlang_init_blocks(void *const *blocks, double sr)` is the real init: it loads `blocks[0]` as the hot base, and
  for each non-hot block `i` loads `blocks[i]`, stores it in the block's pointer word and initialises the block
  through it; `pdlang_process` / `pdlang_send` / the queue functions load the word once (where
  `emit_ctx_process` derives its slot pointers) and address the block with the same constant offsets and computed
  indices as before. `pdlang_init(ctx, sr)` is a wrapper that fills a stack array with `ctx + offset_i` and calls
  `pdlang_init_blocks`, so a single-tier host renders bit for bit as before (the init body is byte-identical, only
  the ctx is `blocks[0]`). A split written table's points are reached from the points block's base
  (`FilterInstance::pts_ptr`), replacing the header-relative `tabw_pts`; the readers (`tabread~` / `tabread4~`) and
  writers (`hv_tabw_sample`, `tabw_sample`, `tabw_sample_sel`) take the points base, `None` when they follow the
  header (unchanged IR). `pdlang_block_info` reports the table (name, size, align 16, access `SAMPLE`, `per_sample`,
  offset) ordered by descending `per_sample` with block 0 the hot block, ties smallest-first; NULL info gives the
  count, an out-of-range index leaves info untouched, the strings are module constants. `pdlang_ctx_size` is the
  furthest `offset + size` over all blocks, not the last-created block's: `block_layout` is indexed by creation
  order while offsets are assigned in exposed order (the block table's order), so a block created early can be
  placed last in the ctx. A patch with a `tabplay~` reading each of two split written tables of different sizes
  hits this: both points blocks share a `per_sample`, so the table orders them smallest-first and the larger,
  first-created block lands last, past the last-created one; taking only the last-created block's end under-sized
  the ctx and `pdlang_init` wrote a table past the host allocation. Two strides meet in the base-pointer-word
  indirection and are easy to confuse: a block's base in the ctx is a BYTE offset (`ctx + offset_i`, `ctx_slot_ptr`
  by 4-byte words), while `&blocks[i]` is an ELEMENT index into the `void *const *` array (`ctx_slot_ptr_elem`,
  stride the target pointer size). Unit tests
  `lower/rt/blocks_tests.rs` (the delay, looper, queue, a single-hot-block patch, and two split written tables a
  `tabplay~` loops and stops over; each placed in separate guarded
  buffers in reverse order and rendered bit for bit vs `pdlang_init(ctx)` over the `PDLANG_CTX_PARTITION` shapes
  `[64]`, `[1,7,64,480,13]`, `[1]`, `[13,1,7]`, whole-block, every guard intact; the block-table self-check).
  Release `irdiff_mode.sh` vs master, default rows (1744 rows, 7014 comparisons per mode): the render kinds are
  byte-identical (`mul` / `muls`: 0 differing in every mode — the render ABI `pdlang_render` is untouched); every ctx
  module changes (`drv` / `ctx` / `arm` all differing on 1244 hvcc / 1485 pd-mode rows), each by the new exported
  `pdlang_init_blocks` / `pdlang_block_info` and the `pdlang_init` wrapper, plus, on a row with a block (a 1 KB+
  slot), the base-pointer-word loads and stores (a single-hot-block row has none: `test-osc.pd.ctx` differs only in
  the three functions, its init body byte-identical). The lowering's own IR of a 1 KB+ row loads each block's base
  once from its hot pointer word and addresses the block from it; the optimised IR also in what LLVM derives from the
  indirection. Evidence: the loop repo's `evidence/cycle203/w1-blocks-b2/` (the three `irdiff_*.log`). The eval.rs
  reader change (three lines, `lops[s].ym_ptr` -> `lops[s].pts_ptr.unwrap_or(lops[s].ym_ptr)`) ships as
  `eval.rs-nonowned.patch` (eval.rs was not in the task's owned files).
- **B3. Run-time tables out of the queue block.** `QueuePlan::mtabs` cells become table blocks (`mtab_buf`, the
  queue's `StoreAt` / `CellAt` through the hot word). Check: the vanilla-object and table rows of `tests` keep inf dB
  and their traces; B2's placement test on a run-time-table probe.
  **Done.** In the ctx ABI each run-time table (`QueuePlan::mtabs`: a table a control `tabwrite` / `array set`
  writes) of `BLOCK_MIN_WORDS` (256) points or more leaves the queue block's `cells` region for a block of its own,
  the slot `mtab_<name>` (`QLayout::mt`, `StateAlloc::alloc_block_in`, lower/queue_init.rs and lower/rt.rs). Its
  base-pointer word is not a hot slot of its own but two words appended to `q_state` (which the queue functions
  already receive), so `pdlang_init_blocks` stores `blocks[i]` there, `pdlang_process` loads it with the other
  block bases, and the queue code (`q_run`: `CellAt` / `StoreAt` / `Cell4` / `CellRange` / `CellQuant`) loads it at
  each access and indexes the points with the same clamped index as before, from word 0 of the block. Every other
  plan cell keeps its plan index; its queue-block word is `QLayout::cw(c)`, `cells + c` less the points of each
  moved table before it, so the queue block shrinks by the moved points and the words after a moved table move
  down. The render ABI and a ctx module with no such table keep the old layout (`QLayout::mt` empty, `cw(c) = cells +
  c`, no instruction added). A table of fewer than 256 points and an `array size` length cell stay queue cells. The
  access class is decided once the per-sample body is built (so `StateAlloc::finish` now runs after
  `pdlang_process`'s body): `eval::tabsig::mtab_buf` records each moved table a signal reader (`tabread~`,
  `tabread4~`, `tabosc4~`, `tabplay~`) reads; such a block is SAMPLE with `per_sample` 1, every other moved table
  CONTROL (`PDLANG_ACCESS_CONTROL`) with `per_sample` 0, so it sorts after the SAMPLE blocks. `pdlang_block_info`
  names the block `table <name>`. Unit tests: `lower/rt/blocks_tests.rs` `rt_table_blocks_placed_separately` (a
  1024-point `table t` a metro `tabwrite`s, read by a control `tabread`, with and without a `tabread~`: the block
  is listed, 4096 bytes, SAMPLE / CONTROL; placed in guarded buffers in reverse order over the
  `PDLANG_CTX_PARTITION` shapes, bit-identical to `pdlang_init(ctx)`, every guard intact, the table self-check) and
  `lower/rt/layout_tests.rs` `rt_table_points_are_their_own_block` (the 1024-point table plus an 8-point table
  whose cells follow it, written by `tabwrite`, read by `tabread~`, a control `tabread4` and `array sum`: the large
  table is its own block, the small one stays in `q_state`, and the ctx module renders the render module's output
  bit for bit); both fail on the parent commit, where the table's 4096 bytes are inside `q_state`. The table and
  vanilla-object rows pass (their run-time-table probes with 259 to 1024 points among them), and plibpd moves 0 rows in
  both pd modes. Release `irdiff_mode.sh` vs 0ee6cb52, default rows (1752 rows, 7046 comparisons per mode): hvcc 0
  differing (no run-time table in hvcc mode); libpd and pdlang 18 differing each, `drv` / `ctx` / `arm` of exactly
  the 6 rows with a run-time table of 256 points or more (`p159g_long`, `p160g_big`, `p161a_float`,
  `p161e_playdone`, `p161f_start`, `p161g_list`); the render kinds (`mul` / `muls`) 0 differing in every mode. A
  differing row's IR differs by the block-table entry, the base-pointer word's store in `pdlang_init_blocks` and its
  loads, the init stores of the points into the block, and the queue-block words after the moved cells (offsets
  down by the table's points). Evidence: the loop repo's `evidence/cycle205/w1-blocks-b3/` (the three
  `irdiff_*.log`). lower/queue_gen.rs (the queue code's cell words and run-time-table accesses) was changed with it
  although outside the task's owned files.
- **B4. Header, documentation and a host example.** `-emit-header` (3.4), `docs/STATE-ABI.md` "Blocks",
  `docs/USER-GUIDE.md`, and `examples/host-c/` placing each block with its own allocation (and the allocator helper of
  3.5), checked against the one-ctx run in the example's gate leg.
  **Done (cycle 206, w1-blocks-b4).** `header.rs` `block_sizes` reads each block's size from the constants of the
  module's own `pdlang_block_info` (so the defines equal what the function returns), and `generate` writes
  `PDLANG_BLOCKS_ABI 1`, `PDLANG_NUM_BLOCKS` and `PDLANG_BLOCK_<i>_SIZE` only when the module defines
  `pdlang_block_info` (no render-ABI header has them). Test
  `driver::tests::emit_header_defines_the_block_table_for_a_ctx_module_only` (a metro-written 1024-point table: 3
  blocks, 4096 bytes for each table block; a module without the function: no defines). `examples/host-c/main.c` has
  `place_blocks` (hot, control, SAMPLE smallest first, one `aligned_alloc` each) and `-DPDLANG_HOST_ONE_CTX` for the
  flat form; `examples/check_example.py` builds both and compares the audio and stdout. STATE-ABI.md "Blocks" and the
  user guide's "The ABI from the host's side" describe it. No codegen file changed, so no release irdiff.
- **B5 (only if a measured patch needs it). The queue's node pool as a control block.** `QLayout`'s node regions
  leave the hot block (the head words, cells and pd words stay). Check: as B2, on the host-parameter rows.
- **B6. OWL host.** `harness/owl/pdlang_owl_shim.c` and the OwlProgram wrapper allocate hot, control, then the
  SAMPLE blocks smallest first; the device kit (`harness/owl/devtest/build.sh`) rebuilt. Check: the kit's native
  renders unchanged; the operator measures FascinationMachine I-V, MonoLooper and Cloud_Delay cycles per sample on
  the device (D6).
  **Done.** `pdlang_owl_shim.c` now places each ctx block with its own allocation: a
  `place_blocks` helper (modelled on `examples/host-c/main.c`'s, hot block first, then CONTROL, then SAMPLE
  smallest-first) reads `pdlang_block_info`, `aligned_alloc`s each block, fills it with 0xA5 and calls
  `pdlang_init_blocks`; `blocks[0]` (the hot block) is the ctx every other call takes. `-DPDLANG_HOST_ONE_CTX` keeps
  the flat `pdlang_ctx_size` + `pdlang_init(ctx)` form as the bit-identical reference. The `test_plib.py` `OwlDrive`
  fake gained `pdlang_block_info` (one 16-byte hot block) and `pdlang_init_blocks`, so the shim links and drives it
  with the trace and audio unchanged (`harness/test_plib.py`, 19 tests pass). `harness/owl/README.md` section 3 and
  the device-link recipe tell the operator the `PdlangPatch.hpp` wrapper allocates each block from
  `pdlang_block_info` (hot first, in DTCM) and calls `pdlang_init_blocks`. Verified against a real 3-block module (a
  1024-point run-time table: hot + two 4096-byte table blocks): the block-placing drive renders byte-identical trace
  and audio to the `-DPDLANG_HOST_ONE_CTX` flat drive, and the device kit's 30 native references are sha256-identical
  to the base build (`build.sh` drives them through `pdlang_param_shim.c`, not the OWL shim, so it was unchanged). No
  codegen file changed, so no release irdiff. Left to the operator: the device render and the FascinationMachine I-V /
  MonoLooper / Cloud_Delay cycles-per-sample measurement (D6).
- **B7. Init-only tables** per the answer to Q2. **B8.** The symbol pool and written texts of DESIGN-symbols.md as
  blocks (2.1), when those steps land.

## 7. Recommendation and questions

**Recommendation:** the block table with host-placed blocks (3.5): a hot block that holds every cell under 1 KB and
one pointer word per other block, each delay ring / written table / large env~ its own block, `pdlang_init_blocks`
and `pdlang_block_info` added, every existing entry point unchanged. Reasons: it moves every compiled row's hot state
into TCM (section 5) with no kernel change (1: computed offsets never cross a slot), keeps caller-owned memory and no
globals, keeps single-tier hosts and their output as they are, gives tools the memory report for free, and costs one
load per block per call (2.3; the packed hot block more than pays it back in the largest function). The allocator
callback is a host helper over the table; the compile-time map ties an object to one firmware.

Questions for the operator:
- **Q1. Always export the block API?** (a) `pdlang_block_info` / `pdlang_init_blocks` in every ctx module (one block
  for a small patch: uniform host code, ~100 B more per module, every module's IR changes); (b) only when a module has
  more than one block (every small module byte-identical; a host links them weak).
  Recommendation: (a), for one OWL wrapper with no weak symbols. (Decided (a); every other entry point followed:
  every ctx object now defines every entry point of `pdlang.h`, a stub where the patch does not use it, STATE-ABI.md
  "Entry points".)
- **Q2. The hvcc-mode control tables nothing reads** (`tab<T>_buf`, 96 KB in `_Lich_TanhOD...`): (a) keep them as
  init blocks (for a future host table API, `hv_table_get`); (b) drop them (smaller ctx, no observable change today).
  Recommendation: (b) now; a host table API brings them back as blocks when it lands.
- **Q3. A run-time ABI version** (`int32_t pdlang_abi_version(void)`) beside the header macro? Recommendation: not for
  this additive change; when the first incompatible change comes.
- **Q4. The 1 KB threshold:** fixed, or an option (`-fblock-min=`)? Recommendation: fixed until a measured host needs
  another value.
