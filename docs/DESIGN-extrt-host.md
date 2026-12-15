# Design: the C externals runtime's memory from the host, and the runtime in the patch object

The C externals runtime (`externals/extrt/extrt.c`, built into `libpdlang_extrt.a`; its compile-time sizes are
`EXTRT_*` and `MAX_*` macros; the descriptor's `pd` line ends `extrt 1`) is the hand-written C that implements the part of
Pd's `m_pd.h` a compiled external calls. Two things about it are this design's subject:

- **Its memory.** Every allocation an external makes (`getbytes`, its own `malloc`, `pd_new`'s instance struct, a class
  setup's cached table) comes from fixed static arrays in the runtime, not from memory the host gives, as the host
  gives the ctx blocks (docs/DESIGN-memory.md, docs/STATE-ABI.md "Blocks").
- **Where it lives.** It is a separate library that each host builds per target and links after the class libraries,
  with nothing that checks it matches the compiler that built the patch.

Section 1 measures today's model, section 2 sets out the options for host-provided memory, section 3 the options for
carrying the runtime in the patch object, and section 4 gives the recommendation and its build steps. Every size below is
a measurement, made in the pinned image with `externals/build.sh`'s flags for each target. The two measurement scripts
(`measure.sh`, `measure2.sh`, with the helpers `sizes.c` and `hoststub.c`) and their logs are kept with this design's
measurements, outside the tree. Their numbered sections are cited as "(m1)" ... "(m6)". The code read is the tree before the rename, where the file is `externals/shim/pdshim.c`, the
macros are `PDSHIM_*` and the library is `libpdlang_shim.a`. Line numbers below are that file's.

## 1. Today, measured

### 1.1 The state: `S` and `K`

The runtime's whole state is two statics: `static struct shim S` (pdshim.c:140-161: the heap, the object pool and the
class, method, symbol, instance, let and clock tables) and `static struct keep K` (:168-174: the setup pool, outside `S`
so that a reset keeps it). Their sizes are fixed when the runtime is compiled: the `#ifndef` defaults at :35-86, and for
the arm library the `-D` flags of `externals/build.sh` :142-145.

| Target (build) | `S` | `K` | object `.bss` (or wasm DATA) | Command |
|---|---|---|---|---|
| native (defaults) | 9,593,808 B | 1,049,632 B | 10,643,508 B | (m1) `nm -S`, `size` of `obj/pdshim.o` |
| wasm32 (defaults) | 9,534,864 B | 1,049,104 B | DATA section 10,585,996 B | (m1) `llvm-nm -S`, `llvm-objdump -h` |
| thumbv7em (build.sh's arm flags) | 80,784 B | 1,104 B | 81,956 B | (m1) `arm-none-eabi-nm -S`, `arm-none-eabi-size -A` |

This table is the state before the block layout; `externals/build.sh`'s comment and docs/DESIGN-externals.md 1.1a give
the sizes since (below). The arm value is under the 100,000 B bound that `make -C tests extlib` checks. The runtime reaches its state only
through its current-state pointer `extrt_cur` (`S` in extrt.c is `*extrt_cur`). Since E3 the state is a header and its
tables laid out in one block from counts (the layout below the field table). Since E4b no library build has static
state: every patch starts the runtime on a block of its own (`pdlang_ext_start_block`), and `extrt_state` (then 80,768 B
arm, 9,593,952 B native, 9,534,848 B wasm32, `nm -S`) is defined only in the introspection build (`-DEXTRT_DESCRIBE`) the
descriptor generator and `externals/ext_pool_check.sh` compile ("E4b, measured").

Field by field (m5: `sizes.c` includes the runtime's source and defines one array per field, so `nm -S` prints the
sizes for each target's flags):

| Field | native | wasm32 | thumbv7em |
|---|---|---|---|
| `heap` | 8,388,608 | 8,388,608 | 36,864 |
| `objpool` | 1,048,576 | 1,048,576 | 6,144 |
| `insts` (32 instance records) | 86,784 | 51,328 | 20,608 |
| `classes` (32 class records) | 52,480 | 34,816 | 10,240 |
| `syms` + `symchars` | 6,144 + 4,096 | 3,072 + 4,096 | 1,536 + 1,024 |
| `inlets` + `outlets` (64 each) | 4,096 + 2,048 | 2,304 + 1,280 | 2,304 + 1,280 |
| `clocks` (16) | 768 | 640 | 640 |
| one class record (`t_class`) | 1,640 | 1,088 | 320 |
| one instance record (`inst_t`) | 2,712 | 1,604 | 644 |
| `K.pool` + `K.rec` | 1,048,576 + 1,024 | 1,048,576 + 512 | 1,024 + 64 |

The record sizes depend on the target's pointer width and on other caps (`MAX_METHODS` in a class record; `MAX_SIG`,
`CHAIN_WORDS` and `MAX_LETS` in an instance record), so no fixed per-record size holds across targets or builds.

**The layout as built (E3).** The table above is the state before E3, one struct of fixed arrays. Now the state is laid out
from `struct pdlang_ext_counts` (extrt.c): `heap_bytes`, `obj_bytes`, `classes`, `methods`, `inst`, `lets`, `sig`, `clocks`
(the eight a patch's descriptors bound) and `syms`, `sym_chars`, `chain_words` (the three no descriptor bounds). The
records no longer hold arrays sized by other caps: a class's methods and an instance's signal records, fills, chain words
and inlet kinds are its rows of tables of their own, indexed by the record's number. In block order:

| Part | Entries | Alignment |
|---|---|---|
| the header `struct extrt` (the counts, the scalars, a pointer to each table but the last two) | 1 | its type's (8) |
| `heap`, `objpool` | `heap_bytes`, `obj_bytes` bytes | 16 |
| `clocks` | `clocks` | its type's |
| `classes`, `meths` | `classes`; `classes` x `methods` | its type's |
| `insts`, `sigs`, `fills`, `chains` | `inst`; `inst` x `sig`, `inst` x `sig`, `inst` x `chain_words` | its type's |
| `syms`, `inlets`, `outlets` | `syms`; `lets`; `lets` | its type's |
| the symbols' characters, the instances' inlet kinds | `sym_chars`; `inst` x (`lets` + 2) | 1 (they follow the outlets) |

Each part starts at the first offset its alignment divides, so the only padding is before the heap and at the end. The
block's address is a multiple of 16 (the heap's `UNIT`), and its size, `extrt_block_bytes(counts)`, is rounded up to a
multiple of 16. The header is 192 B on thumbv7em (the size of `extrt_refused`, a header alone).

### 1.2 The runtime's code

| Target | Code | Read-only data | Command |
|---|---|---|---|
| native | 23,573 B (`.text*`) | 2,943 B | (m1) `size -A`, summed by section prefix |
| wasm32 | 32,084 B (CODE section) | (in DATA) | (m1) `llvm-size -A` |
| thumbv7em | 19,060 B (`.text*`), 138 functions, 19,018 B of code symbols | 1,522 B | (m1), (m6) |

The largest arm functions (m4: `arm-none-eabi-nm -S --size-sort -t d`) are `call_meth` 2,026 B (the typed-argument
marshalling of a method call), `vsay_as` 1,668 B (posts), `do_new` 1,388 B, `pdlang_ext_new` 792 B and `heap_alloc` 572 B.

**What a patch pays.** The runtime is built with `-ffunction-sections -fdata-sections`, so a link with `--gc-sections`
drops the functions a patch does not reach. Two thumbv7em links of a patch with `hoststub.c` (a host that calls
`pdlang_init`, `pdlang_process` and `pdlang_ext_failed`) and the arm `libpdlang_ext.a`, measured by summing the sizes of
the runtime's own symbols in the image (m6):

| Patch | Runtime code kept | Runtime state kept |
|---|---|---|
| `tests/patches/externals/p250_e_lrshiftbob.pd` (`lrshift~`, `bob~`) | 39 functions, 9,684 B | `S` + `K` 81,888 B |
| `tests/patches/externals/p259g_two_boxes.pd` (two `choice`) | 49 functions, 13,156 B | `S` + `K` 81,888 B |

So a patch pays about half of the runtime's code but all of its state. The state is one array whatever the patch uses.

### 1.3 The pools one patch needs

`-emit-header` gives, for a patch with externals, the pools its boxes need (`ExtClass::extrt_pools`,
`crates/pdlang-control/src/control/ext.rs`, written by `crates/pdlang-driver/src/driver/header.rs`).
`externals/build.sh arm <dir> --extrt-only --pools-from <header>` builds the runtime with exactly those values. These are
four patches compiled for `thumbv7em-none-eabihf`: three suite rows and one ELSE leg row (m2, m3; the headers are kept with
the measurements):

| Patch | Classes | `HEAP` | `OBJ` | `CLASSES` / `METHODS` / `INST` / `LETS` / `SIG` / `CLOCKS` | arm `S` built `--pools-from` | ctx (`PDLANG_BLOCK_0_SIZE`) |
|---|---|---|---|---|---|---|
| p1 `tests/patches/externals/p250_e_lrshiftbob.pd` | `lrshift~`, `bob~` | 16 | 240 | 2 / 6 / 2 / 2 / 4 / 1 | 4,176 B | 2,848 B |
| p2 `tests/patches/externals/p259g_two_boxes.pd` | `choice` x 2 | 32,800 | 128 | 1 / 3 / 2 / 2 / 1 / 1 | 36,320 B | 1,952 B |
| p3 pdlang-cyclone `tests/signal/p270_zb_series_trapezoid_scale_svf.pd` | `trapezoid~`, `scale~`, `svf~` | 16 | 288 | 3 / 7 / 3 / 9 / 7 / 1 | 5,680 B | 5,392 B |
| p4 pdlang-else `tests/signal/pel_s_comb_rev.pd` | `comb.rev~` | 768,080 | 144 | 1 / 4 / 1 / 4 / 6 / 1 | 771,792 B | 2,160 B |

`K` is 1,104 B in each of the four (the arm target's `EXTRT_KEEP_BYTES`: no descriptor bounds a setup's allocations, so
`--pools-from` keeps the target's value). The patch's own state (the ctx) is the smaller part in p1 and p2: 2,848 B of
ctx against 4,176 B of runtime state, and 1,952 B against 36,320 B. p4's runtime state, 771,792 B, does not fit the patch
RAM of any OWL pedal (144 KiB on OWL2) at any build of the library. A host-placed block could hold it: it is load-time
memory (the descriptor's `heap_ctor`, allocated by the constructor), which a host can put in SDRAM.

### 1.4 The link model

- **The module imports the runtime.** A patch with externals calls `pdlang_ext_start` (since E4a `pdlang_ext_start_block`
  in the ctx ABI, since E4b in the render ABI too, and `pdlang_ext_start` is gone), `pdlang_ext_heap` (since E5, in place
  of `pdlang_ext_set_heap`),
  `pdlang_ext_setup`, `pdlang_ext_new_floats`, `pdlang_ext_dsp`, `pdlang_ext_perform`, `pdlang_ext_call_f`,
  `pdlang_ext_set_systime`, `pdlang_ext_clock_take` and `pdlang_ext_clock_fire_f` (header.rs `EXT_IMPORTS`; since E6
  each given the ctx's block). The host calls `pdlang_ext_set_print`, `pdlang_ext_failed` and `pdlang_ext_inert` (since
  E6 defined by the module over the runtime's `pdlang_extrt_*`, each taking the ctx and prefixed by `--symbol-prefix`;
  header.rs `EXT_HOST_ENTRIES`). None of the runtime's names is prefixed by `--symbol-prefix`.
- **The host builds and orders it.** Per target, from the pdlang checkout that compiled the patch:
  `externals/build.sh <target> <dir> --extrt-only`. The host links the patch object, then the class libraries, then
  the runtime archive, in that order (docs/USER-GUIDE.md "C externals"; pdlang-cyclone `README.md` "Using the library").
- **Nothing checks the match.** The descriptor format, the entry points and the pool sizes belong to one pdlang version.
  A runtime of another version links without complaint. A pool too small for the patch is found only at run time, when
  `pdlang_init` posts it and counts it in `pdlang_ext_failed()`.
- **One process, one state.** `pdlang_init` resets `S`. Two ctxs with externals (two patches, or one patch twice) cannot
  run at once (until E6: each call now names its ctx's state, STATE-ABI.md "C externals as units").
- **The module's own rule.** STATE-ABI.md lifetime rule 1: the ctx module defines no global variables. Today the
  runtime's statics are in the separate library, so the rule holds for the patch object. Since E4b the ctx module still
  defines none, and a render-ABI module, which has no blocks, holds the runtime's state in a private zeroed array of its
  own (`ext.block`).

### 1.5 What the externals' own C keeps process-wide

An external's source keeps state in its own statics, which a link has once per program whatever the number of ctxs:

- **Its class pointer**, `static t_class *x_class`, set by its setup. The vendored sources have 65 such statics in
  pdlang-cyclone's `src/` and 230 in pdlang-else's (`grep -rn 'static t_class \*' src | wc -l`). The runtime refuses
  `pd_new` outside a constructor (pdshim.c:827), so the pointer is read only during the setup and the constructor of a
  `pdlang_init` that has just run that setup. In both repositories' `src/` no class compares an object's class with its
  static (`grep -rnE '(==|!=) *[a-z_]+_class\b'`: 0 lines), and none guards its setup with an `if (!x_class)`
  (`grep -rnE 'if *\( *!? *[a-z_]+_class *\)'`: 0 lines).
- **A setup's cached tables.** For example, ELSE's sine and fade tables are allocated once and kept in a static. The
  runtime serves these from `K` and keeps `K` across resets (pdshim.c:163-167), because the static survives and a later
  setup allocates nothing.

So the setup pool has process lifetime by the external's own design. Every other allocation (instance structs, heaps, a
message's allocations) belongs to one ctx.

## 2. Memory from the host: the options

### 2.1 What moves and what stays

The per-ctx part of `S` moves to host memory: the heap, the object pool, the instance, let and clock tables, the class
and symbol tables, and the scalars (`sr`, `systime`, the hooks, the frame chain, the failure count). The class and symbol
tables can move with it: each `pdlang_init` runs every setup again into a fresh table (it does so today), and 1.5 shows
that the classes' statics are read only right after their own ctx's setup. The setup pool `K` cannot move into a ctx,
because a ctx freed before another would leave the second ctx's class statics pointing into freed memory.

### 2.2 Option M1: one externals block per ctx

The compiler adds one block to the ctx's block table, `externals`, which holds the runtime's per-ctx state for this
patch. The runtime lays it out from counts the module passes (as built in E3, 1.1's layout): the header, the heap and the
object pool, then the clock, class, method, instance, per-instance (signal, fill, chain), symbol, inlet and outlet tables,
then the symbol characters and the instances' inlet kinds. Its size is `extrt_block_bytes(counts)`, the `--pools-from`
state of 1.3 plus at most 64 B (p1 4,224 B, p2 36,384 B, p3 5,744 B, p4 771,856 B on thumbv7em: "E3, measured" in section
4). The host allocates it like any other block, and `pdlang_init` (single-tier) puts it at its offset in the ctx.

- **Sizing.** The compiler computes the bytes from the counts it already derives (`extrt_pools`) and the runtime's record
  sizes per target (1.1: they depend on the pointer width and on caps), so the compiler and the runtime must agree on
  the layout. Until the runtime is part of the compiler (section 3), that is a layout function mirrored in Rust, a test
  that compares it with the runtime's own `extrt_block_bytes(counts)` on each target, and the link-time version symbol of
  3.2 so that a mismatched library does not link.
- **Access.** A unit's `perform` reads the heap and its object every tick, so the block is `PDLANG_ACCESS_SAMPLE`. Its
  `per_sample` would be an estimate from the units' signal lets (no descriptor records how often a class reads its
  memory).
- **ABI change (STATE-ABI.md "Blocks", "C externals as units").**
  - The block table gains one entry. This is additive: the table is data, `pdlang.h` and `PDLANG_BLOCKS_ABI` are
    unchanged, and the new `PDLANG_BLOCK_<i>_SIZE` lines replace the `PDLANG_EXT_POOL_*` lines.
  - The module-to-runtime calls change: `pdlang_ext_start(double sr)` becomes a start that takes the block's base and
    the counts, and every later `pdlang_ext_*` call passes the block. These imports are declared only in the per-patch
    header, not in `pdlang.h`, so `PDLANG_CTX_ABI` keeps its value. They are still an incompatible change for any host
    that builds its own runtime.
  - `externals/build.sh --pools-from` and the arm library's pool flags have no use left. `externals/ext_pool_check.sh`
    keeps checking the caps no descriptor bounds (`MAX_SYMS`, `SYM_CHARS`, `CHAIN_WORDS`).
- **As built (E4a).** The block is a block of its own whatever its size (below `BLOCK_MIN_WORDS` too: one block per ctx,
  never a slot of the hot block), named `externals` in the block table, and its base-pointer word is a hot slot like any
  block's. Its access is SAMPLE with `per_sample` the boxes the runtime performs (a unit or mixed class), and CONTROL with
  `per_sample` 0 for a patch of control classes only. Its size is `ExtrtCounts::block_bytes` (the control crate's
  `ext.rs`): `extrt_layout` mirrored in Rust with each record's size and alignment per target, measured with `sizeof` and
  the runtime's `ALIGN_OF` (LP64 on x86-64: header 288 B, clock 48, class 104, method 24, instance 88, signal 72, fill and
  chain word 8, symbol 24, inlet 64, outlet 32, all 8-aligned; wasm32 and thumbv7em agree record for record: 192, 40, 64,
  16, 64, 48, 4, 4, 12, 36, 20, the header and the clock 8-aligned, the rest 4). aarch64 is x86-64's (both LP64),
  measured by a cross-compile with no aarch64 host ("Threads and many ctxs, measured"). The counts (`ExtClass::extrt_counts`) are `extrt_pools`'s eight and
  the target library's symbol, character and chain counts (256, 4,096, 160 native and wasm32; build.sh's arm 128, 1,024,
  24), a constant of the module (`[11 x i32]`, private: lifetime rule 1 forbids a global that changes, not a constant).
  `pdlang_init_blocks` calls `pdlang_ext_start_block(block, bytes, &counts, sr)` where it called `pdlang_ext_start(sr)`;
  the render ABI, which has no blocks, kept `pdlang_ext_start` until E4b ("E4b, measured"). `pdlang_ext_set_heap` stayed
  until E5: the block's heap was the sum of the instances' heaps rounded up to 16, and the call capped it at the sum, so a
  message past a descriptor's heap was dropped at the byte it was before (since E5 each instance has its own heap, "E5,
  measured"; the record sizes here are E4a's, E5's header and instance are larger). `EXTRT_ABI` stayed 1 at E4a: no entry point a compiled patch calls changed its signature or meaning
  (`pdlang_ext_start_block` is E3's, in every runtime of ABI 1 since then), and a runtime of ABI 1 from before E3 lacks it,
  so the link fails naming `pdlang_ext_start_block`. The header gives `#define PDLANG_EXT_BLOCK <i>` and `#define
  PDLANG_EXT_COUNTS {...}` and declares `struct pdlang_ext_counts` with the start; E4b removed the `PDLANG_EXT_POOL_*`
  lines.

### 2.3 Option M2: M1, with a block per large instance heap

The ctx already gives a slot of 256 words (1 KiB) or more a block of its own (DESIGN-memory.md 2.1). Applied to the
externals, each instance whose heap (`heap_ctor` for its arguments, grown by the constant messages of a method with a
`msgheap` rule, plus `heap_msg`: DESIGN-externals.md 1.1b) is 1 KiB or more gets its own block,
named `externals <class> <k> heap`. The small heaps stay in the `externals` block. In p4 this moves `comb.rev~`'s
768,080 B delay memory into a block the host can put in SDRAM, and leaves 771,792 − 768,080 = 3,712 B (arithmetic on the
two measured values) in the externals block, which fits fast RAM. A heap block's access is SAMPLE for a unit or mixed
class and CONTROL for a control class (`choice`'s templates are touched per message only).

The runtime gets one heap per instance. It already knows which instance is running: `frame_inst()`, pdshim.c:479, is the
instance of the constructor, method, `dsp` or `perform` in progress. An allocation goes to that instance's heap, and an
allocation in a setup goes to `K`. One instance can then no longer exhaust another's heap, which is closer to the
descriptor's per-class `heap_msg` cap than today's shared heap is. The ABI change is M1's, plus block-table entries per
instance (additive).

As built (E5): the heaps below 1 KiB are carved, in box order, from a heap table in the `externals` block, and
`pdlang_ext_set_heap` is replaced by `pdlang_ext_heap(mem, bytes)` before each `new` ("E5, measured" in section 4).

### 2.4 Option M3: keep the static pools, size them per patch

This was `externals/build.sh --pools-from`, which E4b removed. It fits each patch's needs, but the memory stays in the patch binary's `.bss`, where the
host cannot place it, and the state stays process-global. It answers neither placement nor two patches per process.
There is no ABI change.

### 2.5 Option M4: the host allocates at the runtime's request

The runtime calls a host hook (for example `pdlang_host_alloc(bytes)`) for its pools during `pdlang_init`. This is
consistent with the project rule that the module never allocates and the host allocates all memory, the rule that
already lets `pdlang_host_load` allocate a table during `pdlang_init`. But the compiler knows every size at compile time,
so a hook adds a host obligation and a failure path that the block table already avoids. A hook called at message time
(to grow `choice`'s templates) would be allocation at run time, which the same rule forbids ("every mode stays static").

### 2.6 Two patches in one process: per-ctx state

The m_pd.h API has no context argument: `gensym`, `pd_new`, `getbytes`, `outlet_float` and `clock_delay` find the
runtime's state themselves. So per-ctx state means a **current-state pointer** in the runtime. Each `pdlang_ext_*` entry
point sets it from the block it is given and restores the caller's on return; the runtime nests calls already through an
outlet hook (`S.frame`, pdshim.c:138, 470-478). With it:

- Two ctxs with externals in one process work, one call at a time. Two threads calling two ctxs at once would race on the
  pointer. On native it can be `_Thread_local`; wasm32 (no threads in the build) and Cortex-M (one thread) keep a plain
  pointer. This changes lifetime rule 5 ("distinct ctxs are fully independent ... any threads") for ctxs with externals.
- `pdlang_ext_failed()`, `pdlang_ext_inert(k)` and `pdlang_ext_set_print` read per-ctx state, so they need the ctx. They
  become functions the module defines (prefixed under `--symbol-prefix`) that take the ctx, find the externals block
  through its base-pointer word and call the runtime. This is a change to the host's API.
- `K` stays process-wide (2.1), with two choices:
  - **K1:** a static of the runtime, as today, sized per target (1,104 B on arm). It stays in the patch binary's
    `.bss`, but it is small, and no class built for the device allocates in its setup (DESIGN-externals.md 1.1a).
  - **K2:** a pool the host provides once per process (`pdlang_ext_set_keep(mem, bytes)`), sized by a new descriptor key
    for the setup's allocations, which the descriptor generator can measure because it runs the setups. This is needed
    only if a class that caches large setup tables (ELSE's sine tables on native) must stay out of the binary's `.bss`.
- STATE-ABI.md lifetime rule 1 ("the ctx module defines no global variables") still holds for the patch object while the
  runtime is a separate library. It no longer holds once the runtime is inside the object (section 3), because the
  object then defines the current pointer and `K`.

### 2.7 An allocation past the block

- **Pd's behaviour.** `getbytes` is `calloc` and `resizebytes` is `realloc`, unbounded. On failure they post
  `pd: getbytes() failed -- out of memory` (or `resizebytes() failed`) and return NULL (`src/m_memory.c:17-31,48-64`
  at f009fd8d), and the external usually dereferences the NULL.
- **A refusal (today's rule, kept).** The runtime posts once per instance (`pdlang: <class> heap full (<n> bytes
  requested), message dropped` / `call abandoned` / `tick skipped`) and leaves the external's call by `longjmp`; the
  instance keeps the state it had before the failing allocation (pdshim.c:481-495, 542-574; docs/DESIGN-compat.md
  `ext-heap-cap`). With a block sized from the descriptors, only a `heap_msg` past its cap can reach this (a `choice`
  given more `add`s than its 16 KiB holds), as today.
- **What the project's memory rule allows.** The module never allocates, the host allocates all memory, and where Pd is
  unbounded there is a compile-time cap whose overflow is posted once and listed as a deviation with a probe. The refusal
  is exactly that. Pd's unbounded growth would need allocation at run time, which the rule rules out.

## 3. The runtime in the patch object: the options

### 3.1 The constraint that shapes every option: one m_pd.h namespace per program

The class libraries call the m_pd.h API by its global names (`gensym`, `class_new`, `outlet_float`, ...), and a program
links each class library once. So a program has exactly one definition of each API function, whatever the number of
patch objects. Two patch objects that each carried a private, per-patch-sized copy of the runtime would define every API
function twice, and a class library can bind to only one of them. This rules out "the runtime compiled per patch with
the pools as constants": per-patch constants would need private copies. Under M1 or M2 the sizes reach the runtime with
the block at run time anyway, so no constant is left to fold.

### 3.2 Option R1: keep the archive, add a link-time version check

The module references one undefined symbol named by the runtime's ABI version, `pdlang_extrt_abi_<N>`, and the runtime
defines it. A runtime of another version then fails the link with `undefined reference to pdlang_extrt_abi_<N>`,
which costs nothing at run time. The host still builds, ships and orders the archive. The ABI change is one new import,
named in the per-patch header.

### 3.3 Option R2: pdlang writes the runtime object

pdlang carries the runtime per target as LLVM bitcode, built when pdlang is built, and a driver command writes it as an
object (`pdlang -emit-extrt --target=<t> -o extrt.o`) through pdlang's own `TargetMachine`. The runtime then always
comes from the same pdlang as the patch, with R1's symbol to check it. An object, unlike an archive, links whole and in
any order, so link order no longer matters. A host still has one more file to make and link per program.

### 3.4 Option R3: pdlang links the runtime into each patch object

The driver links the runtime's bitcode into the patch's LLVM module before emission. Each of its definitions goes in a
COMDAT group whose name carries the ABI version, `pdlang_extrt_<N>.<name>` (one group for the whole runtime defeats
`--gc-sections`: "E7, measured" in section 4), and the API functions keep strong external linkage. A host then links
the patch objects and the class libraries, and nothing else:

- **Several patch objects of the same pdlang** carry the same group, and the linker keeps one copy (ELF and wasm COMDAT).
- **Patch objects of two pdlang versions** carry groups of different names that both define `gensym` as a strong symbol.
  The link fails with a duplicate definition rather than picking one silently. This is the version check a link gets
  for free.
- **Mach-O has no COMDAT** (LLVM refuses a comdat for a Mach-O target). A macOS host needs the definitions weak, where
  the linker keeps one silently, or R2's separate object.

Costs and risks to measure before building it:

- **Function sections.** pdlang's objects have one `.text` (a thumbv7em `p250_e_lrshiftbob.o` has `.text`, `.ARM.exidx`
  and `.rodata.str1.1` only: `arm-none-eabi-size -A`). So a `--gc-sections` link could not drop the runtime functions a
  patch does not reach (1.2: about half of them) unless each runtime function is emitted in its own section (a `section`
  attribute per function in the linked module).
- **wasm32 setjmp.** The runtime leaves a refused allocation by `longjmp`. The wasm32 library is built with
  `-mllvm -wasm-enable-sjlj -mexception-handling -mllvm -wasm-use-legacy-eh=false` (build.sh:129). These are LLVM command-line
  options of the backend, so pdlang's own wasm32 emission would have to set them, and they are global to the LLVM in
  the compiler's process.
- **Cortex-M with clang.** The arm runtime is built with `arm-none-eabi-gcc` today (`-Werror` because of a GCC-only
  `va_arg` trap, build.sh:137-138). As bitcode it is compiled by clang against newlib's headers. The suite's thumbv7em
  link rows, `externals/test_extrt_fmt.c` and the cyclone and ELSE legs must show that clang's build behaves the same.
- **libc imports.** `memset`, `memcpy`, `strcmp`, `setjmp` / `longjmp`, and on native and wasm32 `vsnprintf` become
  imports of the patch object. Every host links a libc already.
- **The module's globals.** The current-state pointer and `K` become globals of the patch object, which changes
  lifetime rule 1 (2.6).

### 3.5 What the project's rules allow

- **The goal of a real compiler** ("an external's own perform / message methods are pre-existing compiled C that
  pdlang links, the same as any host code; pdlang emits the call sites and host-placed state, and still generates no
  C. The generic m_pd.h shim is hand-written C"): under R2 and R3 the runtime stays hand-written C, compiled once when
  pdlang is built. pdlang generates no C, and "pdlang links" becomes literal. Whether linking it into the patch's own
  object is within the goal is an open reading (decision B in section 4).
- **AGENTS.md section 3** ("Every target is emitted through pdlang's own inkwell `TargetMachine`; clang only for
  non-DSP shims"): the runtime is a non-DSP shim (the externals' DSP is their own C), so clang may compile it to
  bitcode. Under R2 and R3 its machine code is then emitted by pdlang's `TargetMachine`, which keeps the first half of
  the rule more closely than today's gcc and wasi-sdk builds do.
- **The toolchain at pdlang build time.** Building the bitcode needs a clang of the same LLVM as pdlang's inkwell.
  The pinned image has one: `/opt/llvm/bin/clang --version` prints 23.1.4 and `llvm-config --version` 23.1.4
  (`Cargo.toml`: inkwell `llvm23-1`). A user who builds pdlang against an LLVM without clang has no runtime to embed.
  This dependency is an open decision (decision C in section 4).

## 4. Recommendation and steps

**Recommendation.**

1. **Memory first, with M2.** One `externals` block per ctx, plus a block per instance heap of 1 KiB or more, laid out
   by the runtime from counts the module passes. The state is per ctx, reached through a current-state pointer. `K`
   stays process-wide as K1. The refusal past a block is kept.
   - This fixes the high-severity problems without touching where the runtime lives: the RAM a patch pays for in
     `.bss` (80,768 B on arm, whatever the patch), the placement the host cannot choose, the size a prebuilt
     library cannot fit, and two patches per process.
2. **Then the runtime, with R3.** R1's version symbol goes first, as M2's guard. R2's separate object remains the
   opt-out (`-fextrt=external`) for Mach-O hosts and for builds of pdlang without clang.

Steps (each one outcome; the files it changes; its check):

| Step | Outcome | Files | Acceptance check |
|---|---|---|---|
| E1 | A runtime of another version does not link (R1) | `crates/pdlang-codegen/src/lower/unit/ext.rs` (the import in `pdlang_init`), `crates/pdlang-driver/src/driver/header.rs` (`EXT_IMPORTS`), `externals/extrt/extrt.c`, `docs/STATE-ABI.md` | a codegen unit test: the IR of a patch with externals references `pdlang_extrt_abi_1` and that of a patch without none does; `tests/tools/extlib.sh`: the patch linked with a runtime built `-DEXTRT_ABI=0` fails naming the symbol; the suite's externals rows and both externals legs pass |
| E2 | The runtime's state is reached through a pointer, with no behaviour change | `externals/extrt/extrt.c` | `make -C tests extlib` (`test_*.c`), the suite's externals and `EXT_LIB` rows and `cyclone-ext` / `else-ext` pass unchanged; arm state of `extrt.o` (`extrt_state`) within 64 B of 80,784 |
| E3 | The runtime lays out its per-ctx state in a block it is given, and refuses a block too small by name (done: `struct pdlang_ext_counts`, `size_t extrt_block_bytes(const struct pdlang_ext_counts *)` and `int pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *, double sr)`; a block shorter than its counts need posts `pdlang: the externals block is <n> bytes, the patch's counts need <m>`, one not at an address 16 divides `pdlang: the externals block is not at an address 16 divides`; "E3, measured" below) | `externals/extrt/extrt.c`, `externals/test_extrt_init.c` (new case) | a host-given block of `extrt_block_bytes(counts)` runs `bob~` with nothing posted; one 16 B smaller posts the block and its size and counts 1 in `pdlang_ext_failed()` |
| E4a | The compiler emits the `externals` block (M1) and `pdlang_init` starts the runtime on it (done: "E4a, measured" below) | `crates/pdlang-control/src/control/ext.rs` (`ExtClass::extrt_counts`, `ExtrtCounts::block_bytes`: the counts and a mirror of `extrt_layout` per target), `crates/pdlang-codegen/src/lower/rt.rs` (`StateAlloc::alloc_own_block`), `crates/pdlang-codegen/src/lower/unit/ext.rs` (the block, the start), `crates/pdlang-codegen/src/lower/abi.rs` (its block-table entry), `crates/pdlang-driver/src/driver/header.rs` (`PDLANG_EXT_BLOCK`, `PDLANG_EXT_COUNTS`, the start's declaration), `tests/tools/extlib.sh`, `docs/STATE-ABI.md`, `docs/USER-GUIDE.md` | the compiler's block size equals the runtime's `extrt_block_bytes` on native, wasm32 and thumbv7em for p1-p4 of 1.3 (p1, p2 in `make -C tests extlib`); a native host renders p1 flat and with placed blocks bit for bit equal (`make -C tests extlib`); the suite's externals rows, both externals legs and `plibpd-gate` pass; the hvcc-mode irdiff `differing=0` |
| E4b | The static storage and the static pools go (done: `pdlang_ext_start(double)` removed; `extrt_state`, `extrt_defaults` and `pdlang_ext_reset` only in the introspection build, `-DEXTRT_DESCRIBE`; the render ABI starts on a private zeroed 16-aligned `[N x i8]` array of its module; the header's `PDLANG_EXT_POOL_*` lines and `build.sh --pools-from` gone, `--pools-from` a usage error; `ext_pool_check.sh` checks the symbols, their characters and the chain words, the rest information lines; `EXTRT_ABI` stays 1; "E4b, measured" below) | `externals/extrt/extrt.c`, `externals/test_extrt_*.c`, `crates/pdlang-codegen/src/lower/unit/ext.rs`, `crates/pdlang-control/src/control/ext.rs` (`extrt_pools` folded into `extrt_counts`), `externals/build.sh`, `externals/ext_pool_check.sh`, `ci/run.sh` (the legs' tamper cases), `crates/pdlang-driver/src/driver/header.rs`, `tests/tools/extlib.sh`, `docs/DESIGN-externals.md` 1.1a, `docs/STATE-ABI.md`, `docs/USER-GUIDE.md` | arm `.bss` of `extrt.o` under 2,048 B (`K`, the builtin symbols, the hooks, `extrt_refused`): 1,380 B, checked by `make -C tests extlib`; the suite's externals rows, both externals legs and `plibpd-gate` pass |
| E5 | Each instance heap of 1 KiB or more is a block of its own (M2) (done: a heap per instance; `void pdlang_ext_heap(void *mem, unsigned bytes)` names the next `new`'s heap, a block or a carve of the externals block's heap table; `pdlang_ext_set_heap` removed; `EXTRT_ABI` 2; the header's `PDLANG_EXT_HEAP_BLOCKS` and a line per heap block; "E5, measured" below) | `externals/extrt/extrt.c`, `externals/test_extrt_*.c` (`test_extrt_heap.c` new), `crates/pdlang-codegen/src/lower/unit/ext.rs`, `crates/pdlang-control/src/control/ext.rs`, `crates/pdlang-driver/src/driver/header.rs`, `tests/tools/extlib.sh`, `docs/STATE-ABI.md`, `docs/USER-GUIDE.md`, `docs/DESIGN-externals.md`, `docs/DESIGN-compat.md` | p4's thumbv7em block table lists a heap block of 768,080 B and an `externals` block of 3,824 B; `p259g_two_boxes` renders the same flat and with its two `choice` heap blocks placed apart (`make -C tests extlib`); the `ext-heap-cap` probe posts and drops as before |
| E6 | Two ctxs with externals run in one process: every `pdlang_ext_*` call after the start passes the block (the current-state pointer of 2.6) (done: `EXTRT_ABI` 3, the start takes the ctx; the module defines `pdlang_ext_failed(ctx)`, `pdlang_ext_inert(ctx, k)` and `pdlang_ext_set_print(ctx, ...)` over the runtime's `pdlang_extrt_*`; `PDLANG_CTX_ABI` stays 2; "E6, measured" below) | `externals/extrt/extrt.c` (the current pointer, `_Thread_local` on native), `crates/pdlang-codegen/src/lower/unit/ext.rs` (module-defined `pdlang_ext_failed(ctx)`, `pdlang_ext_inert(ctx, k)`, `pdlang_ext_set_print(ctx, ...)`), `crates/pdlang-driver/src/driver/header.rs` (`EXT_HOST_BLOCK`), `examples/host-c/`, `tests/host.c`, `externals/test_extrt_two.c` (new), `docs/STATE-ABI.md` (lifetime rules 1 and 5), `docs/USER-GUIDE.md` | a native program linking p1 and p3 under `--symbol-prefix=a_` / `b_`, and p1 twice in two ctxs, renders each output bit for bit equal to the patch alone; needs decision A below |
| E7 | Measured: the runtime as bitcode linked into a module works on each target (done: "E7, measured" below) | `research/extrt-embed/` | evidence: the suite's native externals rows render equal to the archive build; a wasm32 row with a refused allocation runs under wasmtime; a thumbv7em link with `--gc-sections` keeps no more runtime code than 1.2's link of the same patch (needs per-function sections) |
| E8 | pdlang carries the runtime and links it into the object (R3), `-fextrt=external` keeps the archive (done: `crates/pdlang-extrt/`, `compile::write_object` / `write_object_with`, groups `pdlang_extrt_3.<name>`, the driver's `-fextrt=embed\|external` on all three targets, `external` the default on Mach-O and from a pdlang built without clang; "E8, measured" below) | a new crate `crates/pdlang-extrt/` (`build.rs` compiles `externals/extrt/extrt.c` per target with the LLVM prefix's clang; the bitcode included), `crates/pdlang-codegen/src/compile.rs` (link before emit, the COMDAT), `crates/pdlang-driver/src/driver/` (the flag), `docs/CLI.md`, `docs/TOOLCHAIN.md` | an object of each target defines `gensym` in the group `pdlang_extrt_1.gensym`; a native program linking two patch objects and a class library (no runtime archive) keeps one `gensym` (`nm`) and renders as E6; two objects of different ABI numbers fail the link with a duplicate `gensym`; needs decisions B, C and D below |
| E9 | Hosts link a patch with externals as any other patch plus its class libraries (done: "E9, measured" below) | `docs/USER-GUIDE.md`, `tests/tools/render.sh`, `harness/plibpd.py` (`ext_link_objects`), `tests/tools/extlib.sh`, pdlang-cyclone and pdlang-else `README.md` and `Makefile` | the suite's `EXT_LIB` rows, `cyclone-ext`, `else-ext` and `plibpd-gate` pass with link lines that name no runtime library |

Each step depends on the one before it, except E7, which may run at any time. E1 to E5 need no decision: they change no
`pdlang.h` declaration and keep every project rule. The later steps wait for these decisions:

- **A (before E6).** The host functions `pdlang_ext_failed`, `pdlang_ext_inert` and `pdlang_ext_set_print` take the ctx
  and are defined by the module. A ctx with externals may not be called from two threads at once, unless the native
  current pointer is `_Thread_local`.
- **B (before E8).** Is linking the hand-written runtime into the patch object, from bitcode the compiler carries, within
  the goal that pdlang links externals' compiled C and generates no C?
- **C (before E8).** A clang of the same LLVM is needed to build pdlang with an embedded runtime. Is it required, optional
  (without it, only `-fextrt=external`), or replaced by committed bitcode?
- **D (before E8).** On Mach-O (no COMDAT), should a mismatch go unchecked (weak definitions), or should `-fextrt=external`
  be the default there?
- **Also before E8.** Lifetime rule 1 changes: a patch object with externals defines the runtime's current pointer and `K`.

### E3, measured

The runtime lays its state out from `struct pdlang_ext_counts` (1.1, "The layout as built") in a block the host gives,
`pdlang_ext_start_block(block, bytes, &counts, sr)`, or in its static storage `extrt_state`, which `pdlang_ext_start(sr)`
lays out for the `-D` values as counts, so a compiled patch's calls are unchanged and `EXTRT_ABI` stays 1. Every cap test
reads its table's count. A block shorter than `extrt_block_bytes(&counts)` is refused: one post, `pdlang: the externals
block is <n> bytes, the patch's counts need <m>` (one not at an address 16 divides: `pdlang: the externals block is not
at an address 16 divides`), `pdlang_ext_failed()` 1, and the state is `extrt_refused`, a header with no tables, on which
`pdlang_ext_setup`, `pdlang_ext_new` and `pdlang_ext_heap` do nothing and every instance is inert; nothing is written
to the block. A block that fits is zeroed up to `extrt_block_bytes`, as the static state was before each start.

- **The host's hooks.** `pdlang_ext_set_print` and `pdlang_ext_hooks` set process-wide hooks, outside every state, as `K`
  is: every start keeps them, on the static storage or on any block, so a host still sets them once before `pdlang_init`.
  E6 (decision A) makes them per ctx.
- **The static storage.** `extrt_state` is 80,768 B on thumbv7em with build.sh's arm flags (E2's 80,784 B less 16),
  9,593,952 B native and 9,534,848 B wasm32 with the defaults (`nm -S` of the libraries' `obj/extrt.o`). The arm `extrt.o`
  also holds `extrt_refused` (192 B) and the hooks (16 B).
- **p1-p4 of 1.3.** `extrt_block_bytes` for their pools (1.3's columns; the symbol table, its characters and the chain words
  at the arm values 128, 1,024 and 24, as `--pools-from` keeps them), evaluated by `arm-none-eabi-gcc` with build.sh's arm
  flags: a function `size_t pN(void)` returning it for constant counts, in a unit that includes `extrt.c`, built with
  `__attribute__((flatten))`, which folds it to a constant read from `arm-none-eabi-objdump -d` (the image runs no
  Cortex-M code); beside it the static storage of the runtime built with the counts as `-D` flags (`arm-none-eabi-nm -S`
  of `extrt_state`), 1.3's measure:

| Patch | 1.3 "arm S built `--pools-from`" | `extrt_block_bytes`, arm | `extrt_state` built with the counts | Difference |
|---|---|---|---|---|
| p1 | 4,176 B | 4,224 B | 4,224 B | +48 B |
| p2 | 36,320 B | 36,384 B | 36,384 B | +64 B |
| p3 | 5,680 B | 5,744 B | 5,744 B | +64 B |
| p4 | 771,792 B | 771,856 B | 771,856 B | +64 B |

The difference is the header: it now holds the eleven counts (44 B) and twelve table pointers (48 B), and no longer the
host's hooks (16 B), while the padding the old struct had between its arrays is gone.

R3 built by hand, outside the compiler (`research/extrt-embed/README.md` has the recipe, its scripts and the table of
results). The runtime is compiled by the image's clang 23.1.4 to bitcode with `externals/build.sh`'s flags, rewritten
through LLVM's C API (a section per function, COMDAT groups), `llvm-link`ed with the patch's `-emit-llvm` module and
emitted by `llc` with the settings of pdlang's TargetMachine. That `llc` gives pdlang's own native objects byte for
byte (`emitcheck.sh`). The runtime is the one at the commit measured, before its state pointer and version symbol.

- **Native: no difference.** All 164 native rows of `tests/cases/externals.mk`, `extpath.mk` and `swext.mk` render
  `.out` and `.trace` equal to today's link, 160 of them with the runtime in the module (the four `swx_*` rows import
  none of it). The `-extlib` rows link the archive beside the object, and nothing pulls its runtime (`rows.sh native`).
- **wasm32: works, with two global backend options.** The four `-extlib-wasm32` rows run under wasmtime equal to
  today's, `pextlib_f_choice_heapfull`'s refused allocation posted the same. The module must be emitted with
  `-wasm-enable-sjlj -wasm-use-legacy-eh=false`; without them every link fails on `undefined symbol: setjmp`. They
  leave a patch without `setjmp` byte for byte the same, so pdlang can set them once per process (`rows.sh wasm32`,
  `wasm32-nosjlj`, `comdat.sh`).
- **COMDAT: the version check works, but only with a group per definition.** On native, thumbv7em and wasm32 two
  patch objects of one version link with the classes and keep one `gensym`, and two versions fail on a duplicate
  `gensym` (`comdat.sh`). GNU ld keeps or drops a group whole, so one group for the whole runtime keeps all of it in a
  thumbv7em `--gc-sections` link (133 functions, 29,490 B for either patch). With a group per definition,
  `pdlang_extrt_<N>.<name>`, the link keeps what a separate object of the same build keeps. The groups need one
  rule: every object of one version must carry the same definitions, so the runtime is linked in after the mid-end
  and no pass removes or inlines its parts. Mach-O has no COMDAT: `llc` refuses the grouped module (decision D).
- **thumbv7em: clang's build costs code, and its enums differ.** Kept by `p250_e_lrshiftbob` / `p259g_two_boxes`
  (design 1.2: 39 functions, 9,684 B / 49, 13,156 B with gcc): 34, 16,726 B / 45, 19,896 B at clang `-O2`, and
  42, 8,890 B / 53, 12,128 B at clang `-Os` (`arm.sh`). The difference is the compiler, not the embedding: clang's
  `-O2` runtime is 29,490 B of code against gcc's 19,018 B (the posts' `vsay_as` alone is 4,074 B against 1,668 B), its
  `-Os` one 17,234 B. clang's default enums are 4 bytes where gcc's arm-none-eabi ones, and so the classes', are 1, so every
  link warns about enum sizes. `-fshort-enums` matches them, and needs `-Wno-varargs` under `-Werror`: clang refuses
  `class_new`'s and `class_addmethod`'s `va_start` after a `t_atomtype` parameter.
- **The formatter.** `externals/test_extrt_fmt.c` built by clang passes (1,567,529 checks, 0 failures), run natively.
  The image runs no Cortex-M code, so clang's thumbv7em build itself is not run.
- **The object carries the whole runtime.** One patch object grows from 7,040 B to 129,408 B native, from 3,708 B to
  104,064 B on thumbv7em, and from 2,376 B to 10.6 MB on wasm32, whose object holds the zero state `S` and `K` as
  data, as today's `extrt.o` does. A link drops the copies and the unreached code (above), but not the state: M1 and
  M2 take the state out of the object.

For R3's costs: E8 builds the runtime for thumbv7em with `-Os -fshort-enums -Wno-varargs`, which keeps less code than
today's gcc build, links it in after the pipeline with a section and a group per definition, and sets the two wasm32
options. The objects' size and the wasm32 state are the costs left. Mach-O still needs R2 or weak definitions.

### E4a, measured

A patch with externals compiled for the ctx ABI has the block `externals` (2.2, "As built"), and its `pdlang_init` starts the
runtime on it. The compiler's size is the runtime's on each target for p1-p4 of 1.3. The compiler's is
`PDLANG_BLOCK_<PDLANG_EXT_BLOCK>_SIZE` of the patch's `-emit-header` (`pdlang <patch> [--ext-path=<repo>/descriptors]
[--target=wasm32 | --target=thumbv7em-none-eabihf] -emit-header=<h> -c -o <o>`). The runtime's is `extrt_block_bytes` of the
header's `PDLANG_EXT_COUNTS`: natively and on wasm32 a program linked with the library's `obj/extrt.o` prints it (run under
wasmtime on wasm32); on thumbv7em `arm-none-eabi-gcc -O2 -S` with build.sh's arm flags folds a function returning it for the
constant counts in a unit that includes `extrt.c` (`__attribute__((flatten))`) to `movw r0, #<n>` or a `.word <n>`, E3's
method. `make -C tests extlib` checks p1 and p2 this way; p3 and p4 were measured by hand with the same commands (the script
and its output are kept with this step's measurements, outside the tree):

| Patch | counts (`PDLANG_EXT_COUNTS`, native / wasm32; thumbv7em's last three 128, 1,024, 24) | native | wasm32 | thumbv7em |
|---|---|---|---|---|
| p1 | 16, 240, 2, 6, 2, 2, 4, 1, 256, 4,096, 160 | 14,912 B | 9,920 B | 4,224 B |
| p2 | 32,800, 128, 1, 3, 2, 2, 1, 1, 256, 4,096, 160 | 46,784 B | 42,080 B | 36,384 B |
| p3 | 16, 288, 3, 7, 3, 9, 7, 1, 256, 4,096, 160 | 18,384 B | 11,984 B | 5,744 B |
| p4 | 768,080, 144, 1, 4, 1, 4, 6, 1, 256, 4,096, 160 | 781,248 B | 777,008 B | 771,856 B |

In each cell the compiler's size and the runtime's are equal; the thumbv7em column is "E3, measured"'s. p1's hot block grows
from 2,848 B to 2,864 B (the block's base-pointer word). A native host rendering p1 750 ticks with `pdlang_init` on one
allocation and with `pdlang_init_blocks` on one `aligned_alloc` per block (each filled with `0xA5` first) writes the same
384,000 bytes (`make -C tests extlib`). The arm `extrt.o` is unchanged (`extrt_state` 80,768 B): its static storage goes in
E4b. hvcc mode, which has no externals, is unchanged (`harness/irdiff_mode.sh hvcc`: `comparisons=4859 identical=4859
differing=0`); in libpd mode the 56 differing comparisons (`differing=56` of 5,815) are the drv and arm builds of 28 suite
patches, each with a C external: each base build calls `pdlang_ext_start`, each branch build `pdlang_ext_start_block`.

### E4b, measured

The runtime has one start, `pdlang_ext_start_block(block, bytes, &counts, sr)`, and no state of its own. A ctx-ABI patch
starts it on its `externals` block (E4a). A render-ABI module, which has no blocks, defines a private
`[ExtrtCounts::block_bytes x i8]` array, `ext.block`, zero-initialised and 16-aligned, and starts it there with the same
`ext.counts` constant (a codegen unit test reads the IR; the render ABI builds only control classes, so the test's patch
is a `choice`). The thumbv7em `extrt.o`'s `.bss`, from `ci/container.sh run sh externals/build.sh arm <dir> --extrt-only`,
then `arm-none-eabi-size -A <dir>/obj/extrt.o` and `arm-none-eabi-nm -S`:

| Section | Before (the base) | After |
|---|---|---|
| `.bss.extrt_state` | 80,768 B | (none) |
| `.bss.K` (the setup pool and its records) | 1,104 B | 1,104 B |
| `.bss.extrt_refused` (the state of a refused block) | 192 B | 192 B |
| `.bss.dummy_canvas`, `.bss.H` (the hooks), `.bss.zero.1` | 64 + 16 + 4 B | 64 + 16 + 4 B |
| all `.bss*` | 82,148 B | 1,380 B |

`make -C tests extlib` checks the sum is under 2,048 B and that `arm-none-eabi-nm` shows no `extrt_state`.

- **What stays static, and why.** The introspection build (`-DEXTRT_DESCRIBE`) keeps `extrt_state`, `extrt_defaults`
  (the `-D` counts) and `pdlang_ext_reset`. The descriptor generator (`harness/ext_descgen_driver.c`) and
  `externals/ext_pool_check.sh`'s measure (`externals/ext_pool_main.inc`) run classes outside any patch and so have no
  block; neither is linked into a patch. `K` stays process-wide (1.5).
- **The pool `-D` macros.** `EXTRT_HEAP_BYTES`, `EXTRT_OBJ_BYTES` and `MAX_CLASSES` ... `CHAIN_WORDS` are defaults of the
  introspection build only. build.sh's arm `-DMAX_SYMS=128 -DSYM_CHARS=1024 -DCHAIN_WORDS=24` size nothing in the library:
  they are the values `ExtClass::extrt_counts` gives a thumbv7em patch, which `externals/ext_pool_check.sh` reads to check
  a library's classes against. `EXTRT_KEEP_BYTES` / `MAX_KEEP` size `K` and stay.
- **`EXTRT_ABI` stays 1.** No entry point a patch calls changed its signature or meaning. A patch built before E4b for the
  render ABI calls `pdlang_ext_start`, which the runtime no longer defines, so its link fails naming it, which is what a
  new number would give.
- **The header and build.sh.** `-emit-header` writes no `PDLANG_EXT_POOL_*` line (a driver unit test);
  `PDLANG_EXT_BLOCK` and `PDLANG_EXT_COUNTS` stay. `externals/build.sh --pools-from` exits 2 naming the patch's
  `externals` block (`make -C tests extlib`).
- **The pool check.** `externals/ext_pool_check.sh` checks the symbols, their characters and the chain words of one
  instance; the object pool, the methods of one class, the signals and the heap are information lines. pdlang-cyclone's
  known `object pool` line and pdlang-else's eight object-pool lines and its methods line print `known (not checked)`;
  pdlang-else's symbols (447) and characters (3,099) stay `KNOWN:`. The legs' tamper cases lower build.sh's chain words,
  then its symbols (with the repo's `symbols` known line dropped), one below the use, and each must fail naming the pool.
- **Unchanged output.** `harness/irdiff_mode.sh hvcc`: `comparisons=4859 identical=4859 differing=0` (suite: `rows=1657
  comparisons=3314 differing=0`); `libpd`: `comparisons=5819 identical=5819 differing=0` (suite: `rows=2137
  comparisons=4274 differing=0`). The ctx-ABI builds the irdiff compares already called `pdlang_ext_start_block`, and its
  suite rows use only the driver kinds, so the render ABI's new array is not among them. The suite's externals rows
  (`check: 344 passed, 0 failed`), `cyclone-ext`, `else-ext` and `plibpd-gate` pass.

### E5, measured

Each instance has a heap of its own (`struct xheap` in its record), and an allocation goes to the heap of `frame_inst()`;
a setup's allocation goes to `K` as before, and the introspection build (`pdlang_ext_reset`) keeps one heap its instances
share. `pdlang_init` calls `pdlang_ext_heap(mem, bytes)` before each box's `pdlang_ext_new_floats` when the box has a heap
(its descriptor's `heap_ctor` for its arguments, grown by the constant messages of a method with a `msgheap` rule, plus
`heap_msg`, rounded up to 16: DESIGN-externals.md 1.1b):

- **A heap of 1 KiB or more** (`HEAP_BLOCK_MIN`, the ctx's own rule for a block of its own) is a block of the block table,
  `StateAlloc::alloc_own_block`, named `externals <class> <k> heap` with `k` the box's instance number, its access SAMPLE
  for a unit or mixed class and CONTROL for a control class; `mem` is the block. The render ABI, which has no blocks, gives
  it a private zeroed 16-aligned `[n x i8]` array of the module, `ext.heap<k>`.
- **A smaller heap** is carved, in box order, from the `externals` block's heap table (`mem` NULL), whose count
  `heap_bytes` is the sum of these heaps, at least 16. A host that started the runtime on counts of its own with a table
  too small gets the post `pdlang: the patch's externals need <n> bytes of heap, the externals block holds <m>` and a count
  in `pdlang_ext_failed()`, and that instance no heap (each of its allocations is dropped as a full heap's). A `mem` not at
  an address 16 divides posts `pdlang: the heap block of <n> bytes is not at an address 16 divides` and is counted the same.

`-emit-header` lists each heap block with its index (` *   block <i> \`externals <class> <k> heap\`` and
`#define PDLANG_EXT_HEAP_BLOCKS <n>`), and declares `pdlang_ext_heap` when the patch has one.

**p4, before and after** (`pel_s_comb_rev`, ELSE's `comb.rev~`; `ci/container.sh run <pdlang> -c pel_s_comb_rev.pd -o x.o
--ext-path=<desc> [--target=thumbv7em-none-eabihf] -emit-header=p4.h` with `<desc>` the patch's pdlang-else descriptors,
at the base and at this step):

| Block (thumbv7em) | Before | After |
|---|---|---|
| 0 `hot` | 2,160 B | 2,176 B |
| 1 `externals` | 771,856 B | 3,824 B |
| 2 `externals comb.rev~ 0 heap` (SAMPLE) | (none) | 768,080 B |

Natively the `externals` block goes from 781,248 B to 13,248 B plus the same 768,080 B heap block. The hot block grows by
the new block's base-pointer word; the `externals` block is 2.3's 3,712 B plus the larger records below and a 16 B heap
table (thumbv7em counts `{16,144,1,4,1,4,6,1,128,1024,24}`). The 3,824 B fit an OWL's fast RAM; the heap block is the
host's to put in SDRAM.

- **The records.** The header is 320 B on x86-64 and 208 B on wasm32 and thumbv7em (288 and 192 before), the instance
  120 and 80 B (88 and 64): each holds a heap (base, limit, used, free list). `ExtrtCounts::block_bytes` mirrors them and
  `make -C tests extlib` checks the compiler's block equals `extrt_block_bytes` on the three targets (p250: 15,008,
  9,968 and 4,272 B; p259g: 14,096, 9,344 and 3,648 B). The arm `extrt.o`'s `.bss` is 1,396 B (`.bss.extrt_refused`
  208 B, the header's size; the rest as E4b).
- **`pdlang_ext_set_heap` goes, `EXTRT_ABI` is 2.** One cap over a shared heap has no meaning when each instance has its
  own: the heap a `new` takes is given per instance, which `pdlang_ext_heap` does. Two entry points a compiled patch
  relies on changed meaning, `pdlang_ext_new` (the instance's heap is the pending one, with none it allocates nothing) and
  the `heap_bytes` count (the table of small heaps, not every heap), so a patch of ABI 1 run on this runtime would start
  every instance without a heap. The version symbol is `pdlang_extrt_abi_2`, and a patch of either version linked with a
  runtime of the other fails naming the symbol (`make -C tests extlib`, the runtime built `-DEXTRT_ABI=1`). The
  descriptors' `pd ... extrt 1` line is the introspection build's version, which this step leaves as it was (one shared
  heap, the same measures), so it stays 1 and no descriptor is regenerated.
- **The cap.** `test_extrt_heap.c` gives two instances 256 B carves, one a 4,096 B block and one no heap: each allocates
  only in its own, the first's overflow posts `pdlang: eat heap full (100 bytes requested), message dropped` with the
  second's heap untouched, and the one without a heap allocates nothing. `p259z_heap_cap` (`ext-heap-cap`) posts and drops
  as before, its `choice` heap now a block.
- **Placed apart.** `make -C tests extlib` renders `p259g_two_boxes` (two `choice` boxes, block 2 and block 3 of
  16,400 B each) flat and with each block placed apart by `pdlang_init_blocks`: equal.
- **Output.** `harness/irdiff_mode.sh hvcc`: `comparisons=4859 identical=4859 differing=0` (suite: `rows=1657
  comparisons=3314 differing=0`). `libpd`: `comparisons=5825 identical=5769 differing=56` (suite: `rows=2140
  comparisons=4280 differing=56`), the 56 the `drv` and `arm` kinds of 28 suite rows, each holding a C external
  (`--tag --sel 'bob~|choice|lrshift~|loop~'`: `own` for all 28, `loop~` the extpath descriptor's): their IR names
  `pdlang_extrt_abi_2` and, with a heap, calls `pdlang_ext_heap`. The suite's externals rows (`check: 344 passed,
  0 failed`), `cyclone-ext`, `else-ext` and `plibpd-gate` pass.

### E6, measured

Every runtime entry a compiled patch calls after the start takes the ctx's `externals` block first
(`pdlang_ext_setup`, `_new_floats`, `_heap`, `_dsp`, `_perform`, `_call_f`, `_set_systime`, `_clock_take`,
`_clock_fire_f`), and `pdlang_ext_start_block` takes the ctx last. Each entry makes the block's state current for the call
and restores the caller's on return (`ENTER` / `LEAVE` in extrt.c), so an outlet into another box's method, a ctx of
another patch and a host's own state interleave freely. The current pointer is `__thread` on native and a plain static on
wasm32 and the bare-metal arm build (one thread). A state carries a started mark (`magic`, its first word) and the
ctx's address (`key`): a block never started, or refused (a refused start zeroes the mark), is `extrt_refused`, on which
every call does nothing. `pdlang_init_blocks` passes the block pointer it has; every other function gets it from the
private `ext.state(ctx)` the module defines (the block's base word in the hot block); the render ABI passes its
`ext.block` array and no ctx. The m_pd.h functions an external calls (`gensym`, `pd_new`, `outlet_*`, `clock_*`) keep
using the current state, and the introspection build (`-DEXTRT_DESCRIBE`) keeps the block-less signatures over its one
static state (the descriptor generator and `externals/ext_pool_main.inc` call it so).

- **The host's three entries take the ctx.** The module defines `pdlang_ext_set_print(ctx, print, ud)`,
  `pdlang_ext_failed(ctx)` and `pdlang_ext_inert(ctx, k)`, prefixed under `--symbol-prefix` like every entry it defines,
  over the runtime's `pdlang_extrt_set_print(ctx, ..)`, `pdlang_extrt_failed(block)` and `pdlang_extrt_inert(block, k)`.
  A print hook set before `pdlang_init` cannot live in the block (the start zeroes it), so the runtime keeps a table of
  16 hooks keyed by the ctx's address (`EXTRT_PRINT_HOOKS`; 192 B on arm), which the start's `ctx` argument looks up; a
  post outside any call goes to the hook of the current state's ctx, else to the process hook of `pdlang_ext_hooks`.
  `PDLANG_CTX_ABI` stays 2: `pdlang.h` is unchanged, the new entries are declared by the patch's header.
- **`EXTRT_ABI` is 3.** Every entry's signature changed, so a patch of ABI 2 linked with this runtime fails naming
  `pdlang_extrt_abi_2`, and one of ABI 3 with an older runtime naming `pdlang_extrt_abi_3` (`make -C tests extlib`, the
  runtime built `-DEXTRT_ABI=2`). The descriptors' `extrt 1` line (the introspection build) stays.
- **The records.** The header grows by the mark and the key: 328 B on x86-64 (320 before) and 216 B on wasm32 and
  thumbv7em (208). `ExtrtCounts::block_bytes` follows (`EXTRT_RECORDS_LP64` / `_ILP32`); the compiler's block equals
  `extrt_block_bytes` on the three targets (`make -C tests extlib`): p250 15,024, 9,984 and 4,288 B (15,008, 9,968 and
  4,272 before); p259g 14,112, 9,360 and 3,664 B. p4 (`pel_s_comb_rev`) is 3,840 B on thumbv7em, 13,264 B natively. The
  arm `extrt.o`'s `.bss` is 1,600 B (`.bss.K` 1,104, `.bss.extrt_refused` 216, `.bss.P` 192 the hook table, `.bss.dummy_canvas`
  64, `.bss.H` 16, `.bss.nprint` 4, 4 more), under the 2,048 B limit.
- **Two patches, one patch twice.** `externals/test_extrt_two.c` (`make -C tests extlib`, check 8) links p250 under
  `--symbol-prefix=a_`, p259g under `b_` and p250 unprefixed with the native library, renders each alone (a process each,
  750 blocks of 64 frames), then in one process starts a ctx of a, a state of the host's own whose object pool (128 B) is
  below `bob~`'s 176 B, a ctx of p, of b and a second of p, and renders the four block by block in turn: each render
  equals its patch's alone bit for bit (`extlib: ctx p2 among four equals p alone, 384000 B`); the refused state counts
  its one failure and posts `pdlang: bob~ object pool full (176 bytes requested), call abandoned` to its own hook, while
  every ctx's `pdlang_ext_failed(ctx)` is 0 and its hook gets nothing. At the base the same four renders (the base ABI,
  no per-ctx entries) each differ from the patch alone (a, p and p2 from byte 257, b from byte 3,841): every call ran on
  the state the last `pdlang_init` started.
- **What stays shared.** The setup pool `K`, the builtin symbols, the hook table and the classes' own statics are the
  process's: the setups run in every `pdlang_init`, so two ctxs' `pdlang_init` must not run on two threads at once, and a
  class that reads at run time a symbol or class pointer its setup cached sees the one of the ctx started last
  (`bob~`, `choice` and `lrshift~` read none).
- **Output.** `harness/irdiff_mode.sh hvcc`: `comparisons=4859 identical=4859 differing=0` (suite: `rows=1657
  comparisons=3314 differing=0`). The suite's rows `p25* p26* %-extlib %-extlib-wasm32 %-extlib-thumbv7em`
  (`check: 340 passed, 0 failed, 0 missing`), `make -C tests extlib` (`19 passed, 0 failed`), `cyclone-ext` and
  `else-ext` pass.

### E8, measured

R3 is built for the embedding, with no opt-out yet. The crate `crates/pdlang-extrt/` compiles `externals/extrt/extrt.c`
to bitcode when pdlang is built (`build.rs`, with `$LLVM_SYS_231_PREFIX/bin/clang`: the native triple at `-O2 -fPIC`,
wasm32-wasip1 and thumbv7em-none-eabihf with `externals/build.sh`'s flags, thumbv7em at `-Os -fshort-enums -Wno-varargs`;
`docs/TOOLCHAIN.md`). `compile::write_object` (`crates/pdlang-codegen/src/compile.rs`), which the object emit calls after
the mid-end, links the target's runtime into a copy of a module that declares a `pdlang_ext_*` function, each definition
in its own COMDAT group `pdlang_extrt_<EXTRT_ABI>.<name>` (now `pdlang_extrt_3.gensym`) and, on ELF, its own section
(`.text.<name>`, `.rodata.<name>`, `.bss.<name>`, `.data.<name>`, `.tbss.<name>` / `.tdata.<name>` for the native
current-state pointer). The module the caller holds is left as it was, so a `render-emit-*` command's `.ll` and
`-emit-llvm` are unchanged. A module without externals, a Mach-O triple and a pdlang built with no clang (no runtime:
`PDLANG_EXTRT_CLANG=/nonexistent` at build time) write the object as before: p250_e_lrshiftbob, p259g_two_boxes and
a patch without externals compiled by that build are byte for byte the base's on all three targets, and the branch's
objects of 41 patches without externals (`tests/patches/{vanilla,control,fexpr}`, 123 objects, every target) are the
base's. pdlang's wasm32 emit sets `-wasm-enable-sjlj -wasm-use-legacy-eh=false` once per process.

- **Object sizes** (p250_e_lrshiftbob / p259g_two_boxes, the base's object, then with the runtime): native 7,800 ->
  140,280 B / 26,616 -> 158,992 B; wasm32 2,893 -> 1,107,996 B / 19,275 -> 1,124,626 B (the setup pool `K`, 1 MiB at the
  default `EXTRT_KEEP_BYTES`, is zero data in a wasm object); thumbv7em 4,320 -> 101,416 B / 18,804 -> 115,760 B. A
  native object has 211 COMDAT groups.
- **What a thumbv7em `--gc-sections` link keeps** (with `research/extrt-embed/hoststub.c` and the classes alone, no
  runtime library; the runtime's 146 functions in the object): p250_e_lrshiftbob 47 functions, 10,902 B; p259g_two_boxes
  58 functions, 14,266 B, against today's link of the archive (gcc's runtime) 44 functions, 11,516 B and 56 functions,
  15,308 B; the images' `.text` 26,057 B against 26,916 B and 43,428 B against 44,832 B. E7's 42 / 8,890 B and 53 /
  12,128 B were of the runtime before E4b-E6 (the blocks, the current-state pointer); the archive kept 39 / 9,684 B and
  49 / 13,156 B then. No link warns about enum sizes.
- **Two objects, one program** (`make -C tests extlib` 9): p250_e_lrshiftbob as `a_`, p259g_two_boxes as `b_` and
  p250_e_lrshiftbob unprefixed, linked with `externals/test_extrt_two.c` and the classes alone, define `gensym` once and
  render each ctx alone and the four in one process bit for bit as with the runtime library. The `b_` object made with a
  runtime built `-DEXTRT_ABI=4` fails the link: 118 duplicate definitions, `multiple definition of 'gensym'`
  (`.text.gensym[pdlang_extrt_4.gensym]` against `[pdlang_extrt_3.gensym]`). Linked beside the runtime library, as
  today's lines do, the objects take no member of it (`--trace-symbol=gensym`: the definition is `a_`'s object's).
- **The hosts that compile the runtime themselves.** `tests/tools/render.sh` and `harness/plibpd.py`
  (`ext_link_objects`) tell a patch with externals by an undefined `pdlang_ext_*`, then compile `extrt.c` and link it
  as an object beside the patch's; an object carrying the runtime imports none, so they link no class C (`undefined
  reference to 'lrshift_tilde_setup'`), and an `extrt.o` beside it would define `gensym` twice. They need to tell such an
  object by its defined `pdlang_extrt_abi_<N>` and link the classes alone, as does `tests/checks/header`, which reads the
  ABI symbol from the undefined ones; with that, the suite's externals, `extpath` and `swext` rows pass with the runtime
  in every native object (`check: 376 passed, 0 failed`), and `cyclone-ext`, `else-ext` and `plibpd-gate` pass.
- **IR.** The IR is unchanged: `harness/irdiff_mode.sh hvcc` `comparisons=4859 identical=4859 differing=0` (suite:
  `rows=1657 comparisons=3314 differing=0`).
- **The opt-out, `-fextrt=embed|external`** (docs/CLI.md). The public driver's `-c` passes it on every target:
  `compile::emit_object_with` for native and wasm32, `compile::write_object_with` for thumbv7em (whose TargetMachine
  the driver builds itself, `stamp`). Without the flag the object embeds the runtime where it can (ELF, wasm32, a pdlang
  built with clang) and imports it otherwise, Mach-O always (decision D); `-fextrt=embed` where it cannot is an error
  naming why (`compile::extrt_embed_refusal`: Mach-O's missing COMDAT, or no runtime for the triple, naming
  `PDLANG_EXTRT_CLANG`). The `render-emit-*` commands embed where they can, as before. Measured on release builds:
  p250_e_lrshiftbob and p259g_two_boxes compiled `-fextrt=external` on native, wasm32 and thumbv7em-none-eabihf are byte
  for byte the objects of a no-clang build with no flag (6 of 6, the wasm32 sjlj options leaving them unchanged), and
  `-fextrt=embed` gives the no-flag objects (6 of 6); the no-clang build's `-fextrt=embed` is the error on all three
  targets and writes no object. A native `-fextrt=external` p250_e_lrshiftbob object linked with `tests/host.c`, the
  lrshift~ / bob~ / choice class objects of `externals/build.sh native` and `--extrt-only`'s `libpdlang_extrt.a`
  renders 48,128 frames equal (`cmp`) to the `-fextrt=embed` object linked with `tests/host.c` and the classes alone;
  without `libpdlang_extrt.a` the external object's link fails on the runtime's symbols. The flag moves no IR:
  `harness/irdiff_mode.sh hvcc` `comparisons=4859 identical=4859 differing=0` (suite: `rows=1657 comparisons=3314
  differing=0`).

### E9, measured

A class library holds classes only. `externals/build.sh <target> <dir>` writes `libpdlang_ext.a` with the built-in
classes and no runtime; `--extrt-only`'s `libpdlang_extrt.a`, the runtime alone, is what an object built with
`-fextrt=external` (or by a pdlang built without clang) links, after its class libraries. The members (`ar t`, each of
native, wasm32 and arm): `libpdlang_ext.a` `pd_lrshift~.o pd_bob~.o pd_choice.o` (before: `extrt.o` and those three);
`libpdlang_extrt.a` `extrt.o`.

- **The link lines.** The suite's built-in `-extlib*` rows link `patch.o <host> extlib/<target>/libpdlang_ext.a` as
  before, the archive now without `extrt.o`. A row of another repository's classes (an `ORACLE_C` argument: the
  `cyclone-ext` and `else-ext` legs' `tests/lib` rows) linked `extlib-c/<patch>/<target>/libpdlang_c.a
  extrt/<target>/libpdlang_extrt.a` and now links `extlib-c/<patch>/<target>/libpdlang_c.a` alone; the legs' build dirs
  hold no `extrt/`. The user guide's cyclone line was `cc ... patch.o <dir>/lib/native/libpdlang_cyclone.a
  <extrtdir>/libpdlang_extrt.a -lm`, now `cc ... patch.o <dir>/lib/native/libpdlang_cyclone.a -lm` (the pdlang-cyclone
  and pdlang-else READMEs alike, each with a note that a `-fextrt=external` object still links the runtime).
  `tests/tools/render.sh` and `harness/plibpd.py` compile `extrt.c` beside an object only when it imports `pdlang_ext_*`
  and defines no `pdlang_extrt_abi_*`, which only a pdlang without the runtime writes. The thumbv7em rows link with the
  arm class library alone, so the driver's thumbv7em object carries the runtime too.
- **The header.** `-emit-header` says the object carries the runtime and names the class libraries to link
  (`libpdlang_ext.a`, `sh externals/build.sh <target> <outdir>`), and that an object built with `-fextrt=external` also
  links `libpdlang_extrt.a` (`... --extrt-only`).
- **The checks.** `make -C tests extlib` builds the runtime alone beside the libraries (`$BUILD/extrt/<target>/`) for its
  checks of the runtime itself (the formatter, the init failures, the block, the arm `.bss`: 1,600 B, under 2,048), checks
  that no library has an `extrt.o` member or defines `gensym` or `pdlang_extrt_abi_*`, and links its four ctxs of three
  objects with `libpdlang_ext.a` and no runtime library: the program defines `gensym` once, from `a_`'s object
  (`--trace-symbol`), and each ctx renders as alone, bit for bit. An object carrying a runtime of another pdlang version
  (ABI 4) fails that link: 118 duplicate definitions, `multiple definition of 'gensym'`. `extlib: 20 passed, 0 failed`.
- **Results.** The externals rows (`ROWS='pextlib_* p250_* p259*'`): `check: 144 passed, 0 failed, 0 missing (72 rows,
  of which 4 wasm32 renders, 4 thumbv7em links, 12 C externals library rows, ...)`. `cyclone-ext`: PASS, `check: 2956
  passed, 0 failed, 0 missing (1478 rows, ..., 6 C externals library rows, ...)`. `else-ext`: PASS, `check: 1230 passed,
  0 failed, 0 missing (625 rows, ..., 9 C externals library rows, ...)`. `plibpd-gate`: PASS in both pd modes.

### Threads and many ctxs, measured

What E6 left to the host: two ctxs on two threads, the classes' statics, the hook table's cap and the records on aarch64.
No compiler change: the runtime, the IR and every mode's output are as before.

- **Three ctxs on three threads.** `externals/test_extrt_two.c threads` (`make -C tests extlib`, check 8b) starts, on the
  main thread, two ctxs of `p250_e_lrshiftbob` (unprefixed) and one of `p259g_two_boxes` (`b_`), then renders each on a
  thread of its own (pthreads), the three released at once by a barrier, 750 blocks of 64 frames; it does so 8 times,
  each round from a new `pdlang_init` of the three on the main thread, and checks that every round renders what the
  first did. Each ctx's first round equals its patch's alone render bit for bit (`extlib: ctx p2 on its own thread
  equals p alone, 384000 B`), no ctx posts, fails or has an inert box. The same program on a runtime whose current pointer
  is a plain static (objects built `-fextrt=external`, `extrt.c` compiled `-D__thread=`) crashed in each of 50 runs (49
  `Segmentation fault`, 1 `Bus error`), while the same link with the runtime as built passed all 50, each render equal to
  alone. With one round instead of 8 the plain pointer failed 15 runs of 20 and with a barrier before every block 22 of
  50: one round need not show it. The calls that must stay on one thread at a time are those that touch what the process
  shares: every `pdlang_init` (the setups, the setup pool `K`, the classes' statics) and `pdlang_ext_set_print` (the hook
  table, which has no lock). A host sets the hooks and runs every `pdlang_init` before its threads start, as the test does.
- **The classes' statics.** Every file-scope and function-scope variable of the source of each class pdlang-cyclone
  (65 descriptors) and pdlang-else (247) describe, of the local headers it includes and of the manifest's `shared`
  sources, with each function that names it, classified by the class's setup (the manifest's setup and any `*setup`
  alias), the newmethods a setup passes to `class_new`, and every other function (run time). The grep that finds them,
  per repository: `grep -rnE '^[[:space:]]*static[[:space:]]' src | grep -vE '^[^:]*:[0-9]*:[[:space:]]*static[^=;(]*[(][^*]'`
  (72 lines in pdlang-cyclone's `src/`, 259 in pdlang-else's, none inside a function); non-static file-scope variables
  are 5 more class pointers in pdlang-else (`peak~`, `rms~`, `vu~`, `xmod2~`, `giga.rev~`). The vendored sources are
  read, not modified (pdlang-cyclone fecb1bd, pdlang-else aa44783). A class pointer or a symbol a setup caches and only
  the setup or the constructor reads is not listed: the constructor runs in the `pdlang_init` that has just run that
  setup, so it reads its own ctx's (pdlang-cyclone: 65 class pointers, and `onepole~` and `svf~`'s `ps_hz`, `ps_linear`,
  `ps_radians`, read by their constructors; pdlang-else: 247 class pointers). The variables a run-time function reads,
  or that the process shares in a way that reaches two ctxs:

  | Class (repository) | Static | Read or written | Two ctxs |
  |---|---|---|---|
  | `scale` (pdlang-cyclone, `src/control/scale.c`) | `ptrtoscaling`, a function pointer | written by `check` (called by `scale_list` and `scale_classic`) from the instance's own mode; read by `scale_list` right after its `check` | on one thread none: each call sets it right before it reads it. On two threads at once a data race: one ctx's `scale` may scale with another's mode. Not setup-cached |
  | 24 classes of pdlang-else calling `random_get_id` in their constructor (`brown~`, `chance`, `dust~`, `lfnoise~`, `moog~`, `pink~`, `rand.f`, `rand.i~`, `stepnoise~`, `white~`, ...) (`src/shared/random.c`) | `instance_number`, a counter | incremented by each constructor; the id seeds the instance (`get_seed`: an argument, else `time(NULL) * id`) | none: a class's `time` reads 0 (`pdlang_ext_time`), so an unseeded instance's seed is 0 whatever its id, as in its alone render; the counter moves in `pdlang_init` only, which runs on one thread |
  | 36 classes of pdlang-else calling `init_sine_table`, `init_cosine_table`, `init_gauss_table`, `init_parabolic_table`, `init_sinsqr_table` or `init_fade_tables` in their setup (`src/shared/buffer.c`) | `sintable`, `costable`, `gausstable`, `partable`, `sinsqrtable`, `fadetables` and the six `tab_fade_*` | written once, by the first setup (each `init_*` returns when its table is set); read at run time by `read_sintab`, `read_fadetab`, ... | none: each table is in the setup pool `K`, which lives as long as the process and is the same in every ctx, read-only after it is made (`make -C tests extlib`'s `test_extrt_keep.c`: three starts, one table) |

  No other run-time read of a static: the other 64 cyclone classes read none, and the 247 ELSE classes only the shared
  tables above. Two ctxs of one or two patches see their own class tables and symbols in every call; only `scale` needs
  one thread at a time across ctxs.
- **The hook table's cap.** 16 ctxs of a process can hold a print hook (`EXTRT_PRINT_HOOKS`, `P[]` in extrt.c, 192 B on
  arm). For a 17th `pdlang_ext_set_print` returns 0 and sets nothing; a ctx in the table can still change its hook, and
  one set to NULL frees its entry for another. The posts of a ctx with no entry go to the process hook of
  `pdlang_ext_hooks`, else are dropped. `externals/test_extrt_two.c hooks` (check 8c) checks each: `the 18th ctx's
  state: bob~ -1, 1 posts to the process hook, the first: pdlang: bob~ object pool full (176 bytes requested), call
  abandoned; 0 to the ctxs' hooks`. `docs/USER-GUIDE.md` ("C externals") says the same for hosts.
- **The records on aarch64.** The image's clang compiles for `--target=aarch64-linux-gnu` but has no aarch64 sysroot,
  so the records are read from a cross-compile, not a run: a file that includes `extrt.c` and holds each record's
  `sizeof` and alignment (`ALIGN_OF`, `_Alignof` for the header) in a constant array, compiled `-S -ffreestanding` over
  declaration-only `string.h`, `stdio.h`, `setjmp.h`, `time.h` and `assert.h` (no record holds a libc type), its array's
  directives read. aarch64: header 328 B, clock 48, class 104, method 24, instance 120, signal 72, fill and chain word 8,
  symbol 24, inlet 64, outlet 32, all 8-aligned: x86-64's record for record, so `EXTRT_RECORDS_LP64` holds for both. The
  same file compiled for x86-64, wasm32 and thumbv7em gives `EXTRT_RECORDS_LP64` and `EXTRT_RECORDS_ILP32` exactly.
- **`ExtrtCounts` and `ExtrtTarget` stay unexported.** No code outside `control/ext.rs` and its tests names either
  (`git grep -n 'ExtrtCounts\|ExtrtTarget' crates`: `ext_tests.rs` only); the code generator reaches both through
  `ExtClass::extrt_counts` and `ExtClass::EXTRT_NATIVE`, so `control.rs` needs no re-export.
- **Results.** `make -C tests extlib`: `22 passed, 0 failed`.
