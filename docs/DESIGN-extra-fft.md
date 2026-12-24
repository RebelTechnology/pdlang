# sigmund~ and fiddle~ as built-in C externals

How Pd's two FFT-based `extra/` analysers, `sigmund~` (`extra/sigmund~/sigmund~.c`) and `fiddle~`
(`extra/fiddle~/fiddle~.c`, Pd 0.56-5 at f009fd8d), become built-in classes of the libpd and pdlang modes the way
`loop~` is (docs/DESIGN-externals.md "What the core holds"): a vendored source, a descriptor the compiler embeds, the
class compiled into `libpdlang_ext.a`, and rows against libpd running the real external. It lists what the externals
runtime (`externals/extrt/extrt.c`) lacks for them, how each piece is provided, what an instance needs, which methods and
shapes are lowered or refused, and the build steps in order. `bonk~`, `pique` and `pd~` are not covered here.

Every number below was measured on the source named, in the CI image, unless it is marked **unmeasured**. "The
generator" is the descriptor generator, `tests/tools/ext_descgen.py`, run on a library manifest that names the class, its
shared sources and its options (a scratch copy of Pd's sources beside it); "the driver" is the generator's host driver
(`tests/tools/ext_descgen_driver.c`) running one script of messages and ticks.

## 1. What each class calls that the runtime lacks

The undefined symbols of the image's libpd objects (`nm -u` of `sigmund~.o` and `fiddle~.o` taken from
`/opt/libpd/lib/libpd.a`):

- `sigmund~`: `mayer_realfft`, `ilog2`, `qsort`, the table calls `garray_class` / `garray_getfloatwords` /
  `pd_findbyclass`, `clock_*`, `getbytes` / `resizebytes` / `freebytes`, `outlet_list`, `pd_compatibilitylevel`,
  `class_domainsignalin`, libm (`log`, `exp`, `pow`, `sinf`, `sincosf`) and glibc's vector libm (`_ZGVbN2v_log`: libpd is
  built `-O3 -ffast-math`).
- `fiddle~`: `pd_fft`, `class_addcreator`, `clock_*`, `sincos`, the vector `_ZGVbN2v_cos` / `_ZGVbN2v_sin`.

Of these the runtime defined neither `mayer_realfft`, `pd_fft` (Pd's `src/d_fft_fftsg.c`), `ilog2` (`src/d_ugen.c`) nor
`class_addcreator`; steps 1 and 2 (section 6) define them (the FFT entries in the core's shared source `fft.c`). It has
the table registry (its "tables" block), which only a class whose manifest names it on a `tables` line may reach. The
generator stops at a class's first refusal, so the refusals were found one at a time, each probe providing what the one
before lacked (in the first rows a shim with `ilog2` and a no-op `class_addcreator`, Pd's `d_fft_fftsg.c` compiled as a
shared source with `PD_INTERNAL` defined, as Pd builds it; in the last two the runtime and the generator of steps 1 and
2, with `externals/src/pd/fft.c` as the shared source):

| Step | `sigmund~` | `fiddle~` |
|---|---|---|
| nothing provided | `refused: calls garray_class` | `refused: calls class_addcreator` |
| shim, Pd's FFT; `sigmund~` on a `tables` line | `refused: crashed under the externals runtime (exit -11)` | `refused: allocates in perform (needs a heap_perform cap)` |
| `sigmund~` also on a `getbytes-header` line; `fiddle~` with the FFT's tables in a static pool | described (default creation only, below) | `refused: flags: ... fiddle version 1.1 TEST4` (a creation-size vector) |
| `fiddle~` with the empty creation vector only | | `refused: a list outlet on a class whose lets the sends measurement does not cover` |
| `sigmund~` with creation words and `-npts 1024;2048;4096` (a `ctorflag` line) | `refused: flags: -npts takes [36944, 17232, 26192] bytes ... matched by no rule` | |
| steps 1-2 built; `sigmund~` on `getbytes-header` and `tables sigmund~ method list` lines, vectors `-`; `fiddle~` vectors `-;1024 1 20 3` | described: `tables method list` (format 10), default shape | described: `aliases fiddle` (format 10), `outlets c:float c:bang c:list2 c:float` |
| the same, `fiddle~` vectors `1024 1 20 3;-;2048 1 20 3` (the peaks shape first) | | described: `outlets c:float c:bang c:list2 c:float c:list3` |
| the same, `sigmund~` vectors `-;pitch env` and `ctorflag sigmund~ -npts 1024;2048;4096` | ``refused: flags: `sigmund~ ` at 48000 Hz: pdlang: an FFT of 2048 points is past the externals' FFT tables (0 points): transform skipped`` | |

What each refusal is:

- **The crash.** `sigmund_preinit` takes `getbytes(PITCHSTEPS(npts))` bytes for its pitch buffer and `sigmund_npts`
  resizes it as `PITCHSTEPS(nwas) * sizeof(t_pitchpt)` (sigmund~.c lines 939 and 983): the old size it passes is 16
  times the block's. Pd's `resizebytes` is `realloc` and ignores it; the runtime's trusts it, copies past the block and
  frees that many bytes back to its heap, and the heap is corrupt by the first clock tick (AddressSanitizer on the
  driver, the class's blocks from libc: a read of 7,680 bytes from a 480-byte block in `sigmund_npts`, from
  `sigmund_new`). The manifest's `getbytes-header` line, the getbytes family that writes malloc's header (whose
  `resizebytes` and `freebytes` ignore the size passed), fixes it: with it the class runs every probe.
- **Allocation in perform.** `fiddle~` analyses in its perform routine (`sigfiddle_doit` from the perform), and Pd's FFT
  allocates its work tables the first time a size is used (`ooura_init`, `t_getbytes`). `sigmund~` analyses in its
  clock (`sigmund_tick`), so the same allocation happens there and the generator does not see it as a perform
  allocation; it shows as a heap that grows after the constructor (below).
- **The setup post.** `fiddle_tilde_setup` posts `fiddle version 1.1 TEST4` (fiddle~.c line 1512). The generator's
  creation-size measurement refuses a run with a post, and setup runs in every run, so any vector past the empty one was
  refused. libpd's start-up print hook drops a setup's posts (docs/DESIGN-externals.md 1.6), and so does the generator
  now (step 2): the driver gives a setup's posts as `setuppost` rows, which no measurement reads.
- **Lists from a clock.** `fiddle~` sends its lists (outlet 2, pitch and amplitude, 2 atoms; outlet 4, one list of 3
  atoms per peak when its fourth creation atom asks for peaks) from its clock. The generator measured the lengths of the
  lists a class sends from a method (`sends`) or from perform, not from a clock; step 2 measures a clock's too, in the
  blocks after each probe message: 2 and 3 atoms, `c:list2` and `c:list3` (the last two rows of the table).
- **The `-npts` heap.** The heap after the constructor, `dsp` and 16 ticks is 36,944 bytes at `-npts 1024` but 17,232
  and 26,192 at 2048 and 4096: at 1024 points the first analysis ran within the 16 ticks and allocated the FFT's tables,
  at the larger sizes it had not yet. No rule fits a heap that depends on when the first FFT runs; with the tables out of
  the instance heap (2.1) the measurement is the constructor's alone.
- **No FFT tables on the driver.** With steps 1 and 2 the FFT's tables are the ctx's area that `pdlang_ext_fft_points`
  takes, which the generator's driver never gives: each transform posts `pdlang: an FFT of <n> points is past the
  externals' FFT tables (0 points): transform skipped` once and leaves its input. The lets, the list lengths and the
  constructor heap are measured all the same (`fiddle~` sends its lists after a skipped analysis too), but a
  measurement that refuses a post (`sigmund~`'s `-npts` flag) stops there. The driver giving the tables, at the largest
  transform the manifest's vectors and flags ask for, is step 3's (6).

## 2. Providing the missing pieces

### 2.1 The FFT

Pd's `mayer_realfft`, `mayer_fft` / `mayer_ifft` and `pd_fft` are a prologue (lines 1-243 of `src/d_fft_fftsg.c`) over
Ooura's split-radix FFT (the rest of the file, 3,468 lines in all). The prologue keeps the work tables in five
`static PERTHREAD` globals (`ooura_maxn`, `ooura_bitrev`, `ooura_bitrevsize`, `ooura_costab`, `ooura_buffer`, lines
74-78), allocated by `t_getbytes` in `ooura_init(n)` (lines 80-125) when a transform larger than any before runs, and
`ooura_buffer` is also the transform's work vector. In libpd a process's FFTs (every `fft~`, `rfft~`, `sigmund~`,
`fiddle~`) share those tables. For a size of `N` points (`ooura_init(N)`) they hold `4 * (2 + 2^floor(log2(N) / 2))`
bytes of bit-reversal table, `4 N` bytes of cosines and `8 N` bytes of buffer (`FFTFLT` is `double`): 24,712 bytes at
`N = 2048`.

Measured on the prologue and the tables:

- **The tables' history does not change a result.** A `mayer_realfft` or `pd_fft` of `n` points gives the same bits with
  the tables built for `n` as with tables built first for a larger size (a C probe linking `d_fft_fftsg.c` built with
  libpd's flags: real and complex, `n` = 512, 1024, 2048 after 4096, 8192 and 16384 points: 0 differing words of
  1,024 to 4,096 each). So tables sized once for the largest transform a patch runs reproduce libpd, whatever order
  libpd's process ran its transforms in.
- **Code size** (`size` of the object, `-O2 -ffunction-sections`): `d_fft_fftsg.c` 28,996 bytes of `.text` native,
  35,337 for thumbv7em (`arm-none-eabi-gcc`, `externals/build.sh`'s arm flags), whose `double` arithmetic calls the
  soft-double helpers (`__aeabi_dadd`, `__aeabi_dmul`, ...): Cortex-M4's FPU is single precision. Its largest static
  frames are 448 bytes native, 1,024 for thumbv7em (`cftbsub`, `-fstack-usage`); `pd_fft` adds `16 * npoints` bytes by
  `alloca`.
- **thumbv7em needs a byte order.** `d_fft_fftsg.c` includes Pd's private `m_private_utils.h`, which stops with `unable
  to detect endianness` under newlib's headers; `-DBYTE_ORDER=1234 -DLITTLE_ENDIAN=1234 -DBIG_ENDIAN=4321` builds it.
  The prologue (b) includes only `m_pd.h`, so it needs no such flag.

The options:

- **(a) Vendor `d_fft_fftsg.c` unmodified, its statics mapped by `-D`.** A `-D` maps a function (`malloc`, `getbytes`:
  `ALLOC_FLAGS`) but cannot turn a `static` declaration into per-ctx storage. Unmodified, the five globals stay one per
  process: a second ctx that runs a larger transform frees the first's tables (`ooura_init` frees and reallocates them)
  from whichever heap they came from, and two ctxs on two threads share `ooura_buffer`, the work vector of a running
  transform. It also allocates when a transform first runs, in perform for `fiddle~`, against the host-allocates-all
  rule. It works for one ctx in one thread: every probe here used it so.
- **(b) A pdlang-written prologue over Ooura's code (taken; built).** `externals/src/pd/fft.c` defines
  `mayer_realfft`, `mayer_realifft`, `mayer_fft`, `mayer_ifft` and `pd_fft` with Pd's signatures and Pd's copy loops,
  `mayer_fht` as Pd's (a post) and `mayer_init` / `mayer_term` as no-ops, over Ooura's functions vendored unmodified
  (`externals/src/pd/fftsg.c`, lines 244 to the end of `d_fft_fftsg.c`, which `fft.c` includes; its sha256 in
  `externals/PROVENANCE`). It is a shared source of the classes' library, `libpdlang_ext.a` (`externals/build.sh`
  `CORE_SHARED`, built with `-Wall -Werror` for native, wasm32 and thumbv7em), not of the runtime. The tables are in the
  ctx's externals heap, the one the host gives (docs/DESIGN-extrt-host.md 5): the runtime's entry point
  `int pdlang_ext_fft_points(void *block, int npoints)` (`externals/extrt/extrt.c`, beside `pdlang_ext_start_block`)
  takes one block of `pdlang_ext_fft_bytes(npoints)` bytes for transforms of up to `npoints` points in Ooura's count
  (the size `ooura_init` is given, rounded down to a power of two as it rounds), and the state's `fft` points at it.
  The compiler will call it before the constructors with the largest transform of the patch's boxes (the analysis size
  of every `sigmund~` and `fiddle~` box, 2.5) and add its bytes to the heap the patch needs (steps 3 and 4); today no
  patch calls it. The prologue reaches the tables through the current state each `pdlang_ext_*` call sets
  (`pdlang_ext_fft_tables`), where Pd's `ooura_init` allocated: a transform past them posts once for the ctx
  (`pdlang: an FFT of <n> points is past the externals' FFT tables (<m> points): transform skipped`) and leaves its
  input, as Pd's prologue returns when its allocation fails. `pd_fft`'s work vector, an `alloca` in Pd's, is the tables'
  buffer. Nothing is allocated after the constructors. `ilog2` is the runtime's (2.2). Cost: the tables per ctx instead
  of per process, `pdlang_ext_fft_bytes(N)`: Pd's 12 bytes a point and bit-reversal table in whole 16-byte heap units,
  and one unit for the record (24,736 bytes at `N = 2048`; 393,760 at 32,768, the largest `mayer_fft` and `pd_fft` of
  16,384 points); `.text` of `fft.c` with `fftsg.c` 27,161 bytes native, 34,900 thumbv7em (`size -A` of the object,
  `externals/build.sh`'s flags; the runtime's own grew by 889 bytes native, 616 thumbv7em). Its arm object's only new
  undefined names beside the soft-double helpers the library already needs are `cos` and `sin` (the tables'
  `makewt` / `makect`; `atan(1.0)` is folded). **Measured bit for bit:** `externals/test_extrt_fft.c` (`make -C tests
  extlib`) runs each of the five entries (`pd_fft` forward and inverse) at each power of two from 64 to 16,384 points
  on a fixed input and compares the 64-bit FNV-1a hash of each output with the one Pd's own `d_fft_fftsg.c` gives (a
  table a program linking Pd's file printed, built with the test's `cc -O1`; at `-O2` the same table): all 54 equal,
  the sizes run smallest first in one ctx and largest first in another, and in two ctxs of different tables in turn.
- **(c) The compiler lowers the FFT as a kernel.** pdlang's own transforms (`fft~`, `rfft~`: `lower/unit/fft.rs`) are a
  radix-2 emitter over a compile-time size with compile-time tables, whose results are Pd's "up to the rounding of a
  different binary64 algorithm". The externals call the FFT from C at a size set by a message (`sigmund~`'s `npts`,
  `fiddle~`'s `npoints`), and a different rounding moves the analysers' pitch and peak outputs off libpd's: every row
  would be held below exact. Not taken.

`rfft~` / `fft~` do not share (b): they keep their own emitter and tables, and no box of either calls the externals' FFT.

### 2.2 The other missing calls

- **`ilog2`**: the runtime defines it, Pd's ten lines of `src/d_ugen.c` line 415 (cyclone's `cycle~` needs it too,
  docs/DESIGN-extrt-tables.md E-T1).
- **`class_addcreator`**: `fiddle~`'s setup adds the creator `fiddle` for the same constructor (fiddle~.c line 1510;
  vanilla accepts `[fiddle]`). The runtime defines it (step 2, every build) and records the creator in the setup pool;
  `pdlang_ext_new` makes a box of the creator's name with the class; the describe build prints it, and the descriptor
  gains an `aliases fiddle` line (format 10, docs/DESIGN-externals.md 2.3). The compiler looking a box's class up by its
  descriptor's aliases too is step 4's.
- **`sigmund~`'s size mismatch**: the class is built with the header-writing getbytes family (the manifest's
  `getbytes-header`; for a core class, the same flag on its entry in `externals/build.sh` and in the generator's core
  `MANIFEST`), in the library, the generator and the suite's native rows.
- **`qsort`**: an allowed libc call (the generator's `ALLOWED`); glibc and newlib carry it. Whether newlib's links into a
  thumbv7em patch is **unmeasured** (the arm object leaves it undefined; no link was made).
- **The vector libm** (`_ZGVbN2v_*`): only a `-ffast-math` build calls it. The classes built with libpd's flags
  (`-O3 -ffast-math`) link with `-lm` alone (the probe's fast build below links so).
- **Setup posts and lists from a clock**: generator measurements (section 6, step 2, built), not runtime calls.

## 3. What an instance needs

Native is x86_64 (`cc -O2`, the generator's driver); thumbv7em is `arm-none-eabi-gcc -O2` with `externals/build.sh`'s
arm flags. Heap is the driver's heap high-water mark after the constructor, `dsp` and 48 ticks.

| | `sigmund~` (default: `-npts 1024`, `pitch env`) | `fiddle~` (default: 1024 points) |
|---|---|---|
| object (`size`) | 1,072 bytes native; thumbv7em **unmeasured** | 864 bytes native; thumbv7em **unmeasured** |
| constructor heap | 12,368 bytes (with the header build) | 10,336 bytes |
| FFT tables (2.1, per ctx) | `N = 2 * npts`: 24,712 bytes at 1024 points (the driver's heap grew 24,576 bytes at the first analysis) | `N = npoints`: the descriptor's `fft_points const 1024`, measured on the driver (the transform of each analysis, 1024 points at the default, the first creation atom's points from 128 to 8192); the tables are the runtime's `pdlang_ext_fft_bytes(N)`, counted in the patch's heap, not the box's |
| clocks | 1 | 1 |
| largest static stack frame, native | `sigmund_doit` 320 bytes, `sigmund_tweak` 304, `sigmund_getrawpeaks` 272 | `sigfiddle_doit` 166,752 bytes |
| same, thumbv7em | 232, 224, 184 bytes | `sigfiddle_doit` 166,200 bytes |
| `alloca` per analysis | `sigmund_getrawpeaks` `4 * (8 + 6 * npts)` bytes (24,608 at 1024 points; on the stack below 400,000 bytes, else from the heap); `sigmund_outspectrum` one atom per pitch step plus one (`48 * log2(npts) + 1`: 481 atoms, 7,696 bytes native at 1024 points), only for a `spectrum` outlet | `pd_fft` `8 * npoints` bytes (8,192 at 1024 points, 65,536 at the largest, 8,192 points) |
| `.text` | 20,797 bytes native, 14,512 thumbv7em | 15,128 native, 10,477 thumbv7em |

`-fstack-usage` reports `sigmund_outspectrum` as a frame of 1,047,888 bytes native, 523,928 thumbv7em: the compiler's bound
for its `alloca` of `(nsteps & 0xffff) + 1` atoms, not a size the class reaches.

`fiddle~`'s two spectrum arrays are locals of `sigfiddle_doit` (fiddle~.c lines 352-356: `4 * 8192 + 8192 + 4 * FILTSIZE`
floats; `static` only under `#ifdef MSP`), so its frame is 166 KB whatever its creation size. An OWL2 pedal's stack
(docs/OWL-PROFILING.md: its link script ends the stack 80 KiB past the patch RAM's start, the image's sections below
it) cannot hold it. Moving them off the stack is a source edit, so on thumbv7em
`fiddle~` is refused by name (2.5). `sigmund~` fits a thumbv7em stack at its default size (about 25 KB of `alloca` and
frames per analysis, in its clock), and its FFT runs in soft double there: its device cost is **unmeasured** (a device
run of a patch with it). Its `alloca` grows with the analysis, 49,184 bytes at 2048 points and 98,336 at 4096, which
that stack cannot hold, so on thumbv7em a box whose analysis is 4096 points or more (its `-npts` after Pd's rounding
down to a power of two, `ExtClass::target_refusal`) is refused by name, naming the box, its analysis size and the
buffer; 2048 points and less build.

## 4. The bar its rows are held to

The suite builds a class libpd.a defines with libpd's flags (`tests/tools/render.sh`: `-O3 -ffast-math`), so both sides
run one build of the same C. The FFT, a shared source, must be built so too: the class and the FFT built with
`-O3 -ffast-math` against `-O2` (`externals/build.sh`'s flags) differ on the driver, on a tone with noise and then a
quieter one (640 ticks at 48 kHz): `sigmund~ pitch env peaks tracks notes` 602 of 14,380 outlet values (the largest
difference 6.1e-05, a peak's amplitude), `fiddle~ 1024 1 20 3` 26 of 962 (largest 7.7e-06), each value as the driver
prints it (9 significant digits). So:

- **Native rows, both pd modes**: `exact` with a line-exact trace against libpd, the class and the FFT built with libpd's
  flags. The prologue (b) over Ooura's functions is bit-exact with Pd's own `d_fft_fftsg.c` built with the same flags
  (2.1, `cc -O1` and `-O2`), and its build with libpd's flags is bit-exact with libpd's own `d_fft_fftsg.o` on every
  `sigmund~` row (step 3, built: each `exact` and line-exact, so no row needs an `snr` line).
- **`libpdlang_ext.a`** (the library a user links) keeps `externals/build.sh`'s IEEE `-O2`: its outputs differ from libpd's
  by the amounts above. That is a property of the shipped library, as for `bob~` (docs/DESIGN-externals.md 1.5), not of
  a row.
- **wasm32 / thumbv7em rows**: the `-extlib-wasm32` rows run under wasmtime, the `-thumbv7em` rows link only (never
  run); `fiddle~` refused by name on thumbv7em, which `p368a_tone`'s `-extlib-thumbv7em` row pins (`EXT_LIB_REFUSED`).
  On wasm32 `fiddle~`'s frame, `sigfiddle_doit` 166,384 bytes (clang's `-fstack-usage` on the wasm32 library, the one
  frame of the described classes past 16 KiB), traps under wasm-ld's default 64 KiB stack (and 128 KiB); from 192 KiB it
  renders bit for bit as the native build, so `p368a_tone`'s `-extlib-wasm32` row links 256 KiB (`EXT_LIB_WASM32_STACK`).
  A host links it so too: the user guide's wasm32 link ([USER-GUIDE.md](USER-GUIDE.md#c-externals)) gives the flag.
  `sigmund~`'s analysis `alloca` (3) passes the default stack from `-npts 4096`: the least stack that renders bit for bit
  as the native build is 103,104 bytes at `-npts 4096` and 398,016 at `-npts 16384` (the `alloca` plus 4,768 bytes; 16
  bytes less traps in `sift`), so `p373a_npts4096` and `p373b_npts16384` link 112 KiB and 400 KiB. Their
  `-extlib-thumbv7em` rows are refused (`EXT_LIB_REFUSED`, section 3), and `p366j_npts2048`'s, the largest analysis
  built there, links.

## 5. Methods and shapes

`sigmund~` (descriptor measured at the default creation: `creation A_GIMME`, `inlets s`, `outlets c:float c:float`):

- **Lowered**: its creation words `pitch`, `env`, `note` / `notes`, `quality`, `evenness`, any number in any order
  (Shapes, below; `peaks`, one 5-atom list per peak, and `tracks`, one 4-atom list per track, are refused there) and flags `-npts` (128 to 16384),
  `-hop`, `-npeak`, `-maxfreq`, `-vibrato`, `-stabletime`, `-growth`, `-minpower`; the float methods `param1`-`param3`,
  `hop`, `maxfreq`, `vibrato`, `stabletime`, `growth`, `minpower`, `amppowerlaw`, `quality`, `nharmonics`,
  `harmonicweights`, `clear`, `print`, `printnext`, and `npeak`, which moves neither the heap nor the size the
  generator measures. The FFT tables and the heap are sized for the patch's largest `-npts`; an `npts` message is
  refused (``a `npts` message sets the analysis size at run time, and the FFT tables are sized when the patch starts``).
- **Refused by name**: the `list` method, which analyses a table the message names (`sigmund_list`, line 1520: a
  run-time table name, docs/DESIGN-extrt-tables.md E-T4), the `-t` table mode, until E-T4 lands, and on thumbv7em
  an analysis of 4096 points or more (its stack buffer, section 3). The descriptor's
  table line is not `tables creation` (the class reads no table its creation atoms name): the generator takes the
  manifest form `tables sigmund~ method list` and writes `tables method list` (step 2, built; checked: no table lookup
  in the constructor, `dsp` or perform), the compiler is to refuse a message to that
  method with ``sigmund~`: the `list` method reads a table named at run time``, and the class reaches the table calls
  only through it. `spectrum` (a list of `48 * log2(npts) + 1` atoms, 481 at 1024 points, past the 64 atoms of one
  outlet message, docs/STATE-ABI.md) and an `npts` / `npeak` the compiler cannot bound.
- **Shapes**: the creation words choose the outlets (one per word, in order). The compiler takes a box's outlets from
  its words, each word's outlet kind from the descriptor's `words` line (`ExtClass::box_outlets`; the `outlets` line,
  `c:float c:float`, for a box with no word): `sigmund~ pitch` has one float outlet, `pitch env note` three (step 4b,
  built). Each word past two grows the outlet array (`t_resizebytes`) by one 16-byte heap unit past the descriptor's
  other heap rules, measured with two: its `heap_shape` line, `words heap words * 16 + -32` (docs/DESIGN-externals.md
  2.3), which the compiler adds to the box's heap. A `peaks` or `tracks` word, whose list length the
  `words` line does not give, is refused with ``its creation words give `sigmund~` other outlets than its `outlets`
  line``.

`fiddle~` (measured on the driver: `creation A_DEFFLOAT` x4, `inlets s`, `outlets c:float c:bang c:list c:float` at the
default; a fifth outlet, a 3-atom list per peak, when the fourth creation atom is past 0):

- **Lowered**: creation sizes from 128 to 8192 points, the methods `bang`, `amp-range`, `reattack`, `vibrato`,
  `npartial`, `auto`, `print`, `debug`; `npoints` with a constant the compiler sees, from 128 to 8192 and no larger
  than the box's own size (the descriptor's `npoints message arg0`: the generator measured that such a message needs
  neither more FFT tables nor more heap than the box).
- **Refused by name**: every `fiddle~` box on thumbv7em (its 166 KB frame, section 3); an `npoints` the compiler
  cannot bound, outside 128..8192 or past the box's size; a creation size outside 128..8192 or a symbol (Pd posts
  `fiddle~: npoints out of range; using 1024`).
- **Shapes**: the creation atoms choose the outlets by `sigfiddle_doinit`'s rule (`ExtClass::box_outlets`): one pitch
  list per pitch asked for (up to 3; `fiddle~ 1024 2` has two) and a fifth, peaks, outlet when the fourth atom is past
  0 (`fiddle~ 1024 1 20 3`), each lowered (step 4b, built). The peaks buffer is 8 bytes a peak, past the one heap unit
  of `getbytes(0)` the descriptor's other heap rules were measured with: its `heap_shape` line, `arg3 clip 0 100 heap
  arg3 * 8 + -8` (an upper bound on the buffer's 16-byte units, docs/DESIGN-externals.md 2.3), which the compiler adds
  to the box's heap.

## 6. Build steps

Each step is one change, with its owned files, its rows and its checks; each passes the gates on its own.

1. **The FFT prologue (2.1 b), `ilog2` (done).** `externals/extrt/extrt.c`: `ilog2`, Pd's; the FFT tables in the
   ctx's externals heap, taken by the new entry point `pdlang_ext_fft_points(block, npoints)` before the constructors
   (its bytes `pdlang_ext_fft_bytes(npoints)`, which the heap the host gives holds; no ABI bump, no compiler change: steps
   3 and 4 make the compiler call it and count its bytes in the patch's heap), reached by the prologue through
   `pdlang_ext_fft_tables`. `externals/src/pd/fft.c` (the prologue) and `externals/src/pd/fftsg.c` (Ooura's part,
   unmodified bytes), `externals/PROVENANCE`, `externals/build.sh` (the core's shared source, `CORE_SHARED`, in
   `libpdlang_ext.a` for native, wasm32 and arm; no byte-order flag is needed: the prologue does not include Pd's
   `m_private_utils.h`), `docs/STATE-ABI.md` (the entry point), `docs/DESIGN-extrt-host.md` 5.3 (what the heap holds).
   Checks: `externals/test_extrt_fft.c`, run by `make -C tests extlib` (2.1: each entry's output bit for bit Pd's on
   64-16384 points, both orders, two ctxs of different tables in turn; a transform past a ctx's tables, or in a ctx with
   none, leaves its input and posts once; a heap that does not hold the tables refuses them with one post and one
   failure); the three library builds.
2. **The generator's measurements (done).** `tests/tools/ext_descgen_driver.c`: the posts its `setup` command makes are
   `setuppost` rows, which no measurement reads (the method-table check still does); a `mark` command, a row that
   tells a script's commands' rows apart. `tests/tools/ext_descgen.py`: `measure_perform_lists` also counts the lists a
   clock sends in the blocks after each probe message (a clock runs as a method; a `mark` closes the blocks' rows),
   without making `emits_from_perform yes`; the manifest form `tables <class> method <selector>` writes `tables method
   <selector>`, probed with no table-name vector and refused when the constructor, `dsp` or perform looks a table up
   (the describe build's `table_finds`) or the selector is no method; `aliases <name>...` from the describe build's
   creators, each name checked to make a box of the class's lets, a creator of other creation types refused. Both
   new forms are format 10 (`LATER_KEYS`, `UNREAD_KEYS`, `TABLES_METHOD_FORMAT`), which the compiler does not read
   yet. `externals/extrt/extrt.c`: `class_addcreator` in every build (the creators in the setup pool, listed once
   over the starts; a box of a creator's name made with its class and the creator's types), the describe build's
   `aliases`, `creators other_types` and `table_finds` lines. Checks: `tests/tools/test_ext_descgen.py` (314 cases), with
   a synthetic class per measurement in `tests/fixtures/externals-desc/`: `synsetpost.c` (a setup that posts,
   measured by `msgheap`), `synclk.c` (lists of 2 and 3 atoms from a clock; lists of two lengths refused),
   `syntab.c` (`tables method read`; a constructor lookup and a selector that is no method refused; the malformed
   lines), `synalias.c` (`aliases synal.b`; a creator of other types refused); `externals/test_extrt_objects.c`
   (`make -C tests extlib`: a creator recorded once over two starts, a box of its name, its description; the arm
   runtime's `.bss` 1,660 bytes, below its 2,048); `--all` byte for byte, `--check`, and the ELSE and cyclone legs'
   descriptors byte for byte (no committed descriptor changes). Measured on Pd's classes: section 1's table, its last
   three rows.
3. **`sigmund~`.** Before its rows, the generator's driver gives the FFT tables (1, "No FFT tables on the driver"):
   `pdlang_ext_fft_points` at the largest transform the manifest's vectors and flags ask for, so the `-npts` flag is
   measured. Owned: `externals/src/pd/sigmund~.c` (vendored), `externals/descriptors/sigmund~.desc`,
   `externals/build.sh` `CLASSES` (with the header getbytes), `tests/tools/ext_descgen.py` `MANIFEST`,
   `crates/pdlang-control/src/control/ext.rs` `DESCRIPTORS` and the compiler's refusals of 5, `tests/cases/vanilla.mk`
   (`pvan_sigmund_*` from refused to rows), `docs/STATUS.md`, `docs/OBJECTS.md`, `docs/VANILLA-SCOPE.md`. Rows, both pd
   modes, native `exact` and line-exact trace (or 4's `snr`): default `pitch env` on a tone and a sweep, `peaks tracks
   notes` at `-npts 2048`, a `hop` and an `npts` message, two boxes of different sizes in one patch (one FFT area); the
   refused `list`, `spectrum` and `-t` rows; wasm32 and thumbv7em link rows.

   **Step 3, built.** `sigmund~` is a built-in class (`externals/descriptors/sigmund~.desc`, format 10: `heap_ctor
   const 12368`, `fft_points const 2048 ; -npts arg0 * 2 within 128 16384 ; npts message`, the `words` line). The
   compiler calls `pdlang_ext_fft_points` once, after the setups and before the first constructor, with the patch's
   largest transform, and counts `pdlang_ext_fft_bytes` of it in the patch's heap. The suite's native rows
   (`tests/tools/render.sh`) and `tests/tools/plibpd.py` build the class as `externals/build.sh` builds it into
   `libpdlang_ext.a`, read from that script (`build.sh getbytes-header`, `build.sh shared`): with the getbytes that writes
   malloc's header, and with `pd/fft.c` beside it, both with libpd's `-O3 -ffast-math`. Rows (`tests/cases/extfft.mk`,
   both pd modes, 6 patches lowered, each `exact` and line-exact vs libpd): the default box on a 440 Hz tone (92 pitch
   and 92 envelope lines) and on a 200-1700 Hz sweep, two boxes of 1024 and 512 points (`-hop 128`) in one patch, a
   loadbang `hop 256`, `-npts 2048 env pitch`, and `pitch note`, whose `-extlib` rows link `libpdlang_ext.a` (IEEE
   `-O2`: its pitch and note equal Pd's; an envelope differs in the sixth printed digit, 96.9897 for 96.9898, which
   is why that patch prints no envelope) natively, on wasm32 (`exact` and line-exact vs the native `-extlib` row) and
   on thumbv7em (link and header). Refused rows: `-npts 2048 peaks tracks notes` (Shapes, 5), the `list` method,
   `spectrum`, `-t` and an `npts` message. The FFT prologue built with libpd's flags is bit-exact with libpd's own
   (section 7's first question).
4. **`fiddle~`.** Owned: `externals/src/pd/fiddle~.c`, `externals/descriptors/fiddle~.desc`, `externals/build.sh`
   `CLASSES`, `tests/tools/ext_descgen.py` `MANIFEST`, the compiler's `DESCRIPTORS` and refusals, the `aliases` lookup in
   `control/ext.rs`, `tests/cases/vanilla.mk` (`pvan_fiddle_*`), `docs/STATUS.md`, `docs/OBJECTS.md`,
   `docs/VANILLA-SCOPE.md`; rows in `tests/cases/extfft.mk`. It needs: its descriptor measured with the tables on the
   driver (12,424 bytes expected at 1024 points), the compiler's `aliases` lookup (`[fiddle]`), the refusal of every
   box on thumbv7em, and, for the default box's four outlets (`c:float c:bang c:list c:float`) and the fifth a fourth
   creation atom past 0 adds, the outlets chosen from the creation atoms (as `sigmund~`'s words, Shapes in 5). The
   suite and plibpd need no change: they build a `CLASSES` entry as step 3's do. Rows, both pd modes, native as 3: the
   default, `fiddle~ 2048 1 20 3` (the peaks outlet), `[fiddle]`, `auto 0` with `bang`, `npoints`, a `sigmund~` and a
   `fiddle~` in one patch; the refused thumbv7em row; a wasm32 link row.

   **Step 4a, built.** `fiddle~` and its creator `[fiddle]` are built-in classes of libpd and pdlang mode at the
   default outlet shape (`externals/descriptors/fiddle~.desc`, format 10: `heap_ctor const 10336`, `heap_args arg0
   heap arg0 * 10 + 96`, `fft_points const 1024 ; arg0 arg0 * 1 within 128 8192 ; npoints message arg0`, `aliases
   fiddle`). The generator measures a creation atom that sizes the transform (`arg<i> <rule> within LO HI`, the
   creation-size vectors one atom apart) and a message that sizes it as that atom does (`<sel> message arg<i>`: the
   message's transform is the atom's, and a box created at the larger size runs the message on a heap of its own
   size). The compiler finds a box's class by its aliases and refuses every `fiddle~` box for thumbv7em when it emits
   the externals' init. Rows (`tests/cases/extfft.mk`, both pd modes, each `exact` and line-exact vs libpd): the
   default box on a 440 Hz tone, `fiddle~ 2048`, `[fiddle]`, `auto 0` with a `bang`, an `npoints 512` 100 ms after
   load, a `sigmund~` and a `fiddle~` in one patch, and `npoints 512` from a loadbang with its note, pitch and
   envelope printed (step 4b part 3). Refused rows: `npoints 2048` on a 1024-point box, and `fiddle~ 100`.

   **Step 4b.** Three parts. Part 1, built: a box's outlets chosen from its creation atoms (`fiddle~`'s second or third
   pitch outlet and its peaks outlet, by `sigfiddle_doinit`'s rule) and from its creation words (`sigmund~`'s, by the
   `words` line), read by every reader of a box's outlets in place of the class's `outlets` line (the runtime's let
   kinds and table counts, the outlet arms of its calls, the dropped-connection check, the lowering's edge filters),
   with the heap each shape takes past the descriptor's (Shapes, section 5); the runtime needed no change, as the C
   constructor makes its own outlets. Rows (`tests/cases/extfft.mk`, both pd modes, each `exact` and line-exact vs
   libpd, every outlet printed): `fiddle~ 1024 1 20 3`, `fiddle~ 1024 2`, `fiddle~ 2048 1 20 3`, `sigmund~ pitch` and
   `sigmund~ pitch env note`; `-npts 2048 peaks tracks notes` stays refused. Part 2, built: `p368a_tone`'s `-extlib`
   rows (`tests/cases/extfft.mk`): the native and wasm32 builds linked with `libpdlang_ext.a`, each `exact` and
   line-exact (the wasm32 one with a stack of 256 KiB, `EXT_LIB_WASM32_STACK`, section 4), and the thumbv7em one a
   `refused` row holding the refusal (`EXT_LIB_REFUSED`, the row form for a class built in `libpdlang_ext.a` but
   refused on one target, `tests/README.md`). Part 3, built: Pd's order of the
   loadbangs before `dsp` (docs/DESIGN-externals.md 2.4), for every C external unit: `fiddle~`'s `dsp` sets the attack
   and vibrato bins from the size, so a loadbang `npoints 512` settles a note at 53.333 ms on a 440 Hz tone, as Pd,
   and the same message from a `[delay 0]` the loadbang starts, which fires in the first tick after `dsp`, at
   26.667 ms (the bins of 1024 points), as Pd. Rows: the loadbang `npoints 512` with its note printed, and the
   `[delay 0]` form, each `exact` and line-exact vs libpd.

The order is 1, 2, then 3 and 4 in either order (3 first: it needs no `aliases`). The corpus uses (rjlib's
`e_forcepitch` scenes and two Pd help examples for `sigmund~`, two for `fiddle~`) are rows of the step that builds the
class, once its own rows pass.

## 7. Open questions

- Is the image's `cc` build of the prologue over Ooura's functions bit-exact with libpd's `d_fft_fftsg.o` in a row?
  Yes: every `sigmund~` row of step 3, the prologue built with libpd's flags, is `exact` and line-exact vs libpd.
- `sigmund~`'s stack and run time on a pedal at its default and largest built `npts`, 2048 (a device run).
- `fiddle~`'s FFT tables on the driver: measured with the tables the driver gives (step 4a): `fft_points const 1024`
  at the default, the creation atom's points from 128 to 8192, its constructor heap 10,336 bytes without them.
- Whether newlib's `qsort` links in a thumbv7em patch: it does (step 3's `-extlib-thumbv7em` link row).
