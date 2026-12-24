# bonk~, pique, stdout and pd~: the last `extra/` externals, decided

Pd 0.56-5 bundles ten externals in `extra/`. Six are built-in classes of the libpd and pdlang modes, each running its
own C through the externals runtime (`lrshift~`, `bob~`, `loop~`, `choice`: docs/DESIGN-externals.md; `sigmund~`,
`fiddle~`: docs/DESIGN-extra-fft.md). This page decides the other four, `bonk~` (`extra/bonk~/bonk~.c`), `pique`
(`extra/pique/pique.c`), `stdout` (`extra/stdout/stdout.c`) and `pd~` (`extra/pd~/pd~.c`, at f009fd8d), the way a core
object is decided: built through the same route, with build steps a change takes as written, or excluded for a
reason that puts it outside the ABI (a child process, the network, files, a stream of the host process).

Every number below was measured on the source named, in the CI image, unless it is marked *hypothesis* (a claim no
run here tested) or "read in the source" (a property of the C read at the cited lines, no run). "The generator" is the
descriptor generator, `tests/tools/ext_descgen.py`; "the runtime" is `externals/extrt/extrt.c`; "Pd" is the image's libpd
(`/opt/libpd/lib/libpd.a`, which holds `bonk~.o`, `pique.o`, `stdout.o` and `pd~.o`) run by `tests/tools/plibpd.py` (512-frame
host blocks at 48 kHz, 94 blocks), whose traces are quoted.

## 1. The decisions

| Class | Decision | Why |
|---|---|---|
| `bonk~` | **built**, libpd and pdlang modes, as a signal unit with a raw list outlet per signal input and the cooked one, every creation flag included (section 4, steps B1-B4) | its analysis, `bang`, `print` and every threshold method run on the ABI; only `read` / `write` reach files and `learn` grows the heap at each hit, and those stay refused by name |
| `pique` | **built**, libpd and pdlang modes, on tables its message names as constants, saved or filled by one `tabwrite~` (section 5, steps P1-P3) | a control class whose one analysis, the `list` method, reads two tables the message names; a name only the running patch knows and any other writer stay refused by name |
| `stdout` | **excluded** (section 5) | it writes the host process's standard output (`printf`, `fwrite`, `putc`, `fflush` on `stdout`) and reads Pd's start-up flags (`pd_extraflags`); a compiled patch owns no stream of its host |
| `pd~` | **excluded** (section 6) | it forks and runs a second Pd process (`fork`, `execv`, `pipe`, `waitpid`) and exchanges its audio and messages over pipes |

hvcc mode refuses all four, as it refuses the six built ones.

## 2. Where they are used

Every `#X obj` box of the four classes in the patches the corpus lists (`tests/corpus/corpus.txt`, 182 entries that resolve),
the OWL patch library (120 `.pd` files), FascinationMachine (30), the FFT corpus of rjlib, brinkmann and Pd's
documentation patches kept beside this repository (27), hvcc's test patches (293), Pd's `doc/` (348) and `extra/` (26),
and the ELSE (`pd-else` ea4610c, 1,592) and cyclone (`pd-cyclone` 9bc7fd1, 201) checkouts, with the boxes wired into
each:

| Where | Box | Messages and inputs |
|---|---|---|
| Pd `doc/5.reference/help-intro.pd` | `bonk~`, `pique`, `stdout`, `pd~` | none (the reference list; no wire) |
| Pd `doc/5.reference/pd-messages.pd` | `pd~` | none |
| Pd `doc/7.stuff/tools/latency.pd` | `bonk~` | `[*~ 0.15]` in; its left (raw) outlet into a `bng` and `[s discontinuity]` |
| Pd `extra/bonk~/bonk~-help.pd` | `bonk~` (3 boxes, one wired) | `adc~ 1`, `thresh 2.5 5`, `mask 4 0.7`, `attack-frames 1`, `minvel 7`, `spew 0`, `useloudness 0`, `debug 0`, `print`, `print 1`, a `bng` (`bang`); in `[pd templates]`: `learn 10`, `learn 0`, `forget`, `debounce 0`, `write templates.txt`, `read templates.txt` |
| Pd `extra/pique/pique-help.pd` | `pique` (3 boxes, one wired) | `64 fft-real fft-imag 10`, the two arrays written by `rfft~` -> `tabwrite~` on a bang |
| Pd `extra/stdout/stdout-help.pd` | `stdout` (2 boxes), `stdout -cr`, `stdout -b`, `pd~` | `walk the dog`, `1`, `1 2`; into `-b` the bytes of a sentence |
| Pd `extra/pd~/pd~-help.pd`, `pd~-subprocess.pd` | `pd~` (3 boxes, one `-ninsig 2 -noutsig 2 -fifo 20 -sr 48000`), `stdout` (3) | `pd~ start ...`, `pd~ stop`, `pd~ vis 1`, `pd dsp $1`; in the subprocess `a b c`, a `bng`, a float, `[r foo]` into `stdout` |
| ELSE `Documentation/Live-Electronics-Tutorial/.../4.Onset.[bonk~] .pd` | `bonk~` | `player~ loop.wav 1 1` in, `minvel 50`; left outlet into a `bng` |
| ELSE `Documentation/Live-Electronics-Tutorial/.../7.pd~.pd`, `patch.pd` | `pd~ -ninsig 0 -noutsig 2`, `stdout` | `pd~ start patch.pd`, `tempo $1`; a float into `stdout` (the subprocess's patch) |
| ELSE `Abstractions/Audio/abs.pd~.pd`, `Documentation/Help-files/abs.pd~-help.pd`, `sendmidi-help.pd` | `pd~` (3 boxes) | two `inlet~`, a `[pd route & init]`; `sendmidi` |

None of the corpus, the OWL library, FascinationMachine, the FFT corpus, hvcc's tests or cyclone holds any of the four.
Every `bonk~` box is created with no argument; its messages are the thresholds, the mask, `minvel`, `print`, `bang`
and, in the help's `[pd templates]` only, `learn`, `forget`, `read` and `write`. Every `pique` box is fed one constant
`list` message naming two arrays written at run time. Every `stdout` box but the help's stands in a patch that `pd~`
runs as its subprocess, where `stdout` is how the subprocess sends to its parent.

## 3. What each class calls that the runtime lacks

Each source compiled with `externals/build.sh`'s flags for its target (`-O2`, `-DPD`, the runtime's allocator and
`fprintf` mapping), then linked with the runtime (`ld -r` of the class's and the runtime's objects; for wasm32 the
runtime's defined names subtracted): the names neither defines, libc and libm left out (the soft-double helpers, `sin`,
`cos`, `exp`, `sqrt`, `memcpy`, `strcmp`, ...):

| Class | native | wasm32 | thumbv7em (`arm-none-eabi-gcc`) |
|---|---|---|---|
| `bonk~` | `canvas_open`, `canvas_makefilename`, `sys_bashfilename`, `fopen`, `fdopen`, `fclose`, `__isoc99_fscanf`, `qrsqrt` | the same (`fscanf`) | the same (`fscanf`) |
| `pique` | none | none | none |
| `stdout` | does not compile: `s_stuff.h` (Pd's private header, not in `externals/include`); with Pd's `src/` on the include path: `atom_string`, `pd_extraflags`, `printf`, `puts`, `putc`, `fwrite`, `fflush`, `stdout` | the same | the same, `_impure_ptr` for `stdout` |
| `pd~` | does not compile: `s_stuff.h`, then `binarymsg.c` (a file of its own folder it includes) | does not compile: `sys/wait.h` | as native |

The image's libpd objects (`nm -u`) agree: `bonk~.o` also calls `clock_gettimesince`, `canvas_getcurrent` and the vector
`_ZGVbN2v_cos` / `_ZGVbN2v_sin` (libpd is built `-O3 -ffast-math`), which the runtime has or `-lm` gives; `pique.o` calls
`pd_findbyclass`, `garray_class`, `garray_getfloatwords`, which the runtime defines for a class whose descriptor has a
`tables` line; `pd~.o` calls `fork`, `execv`, `pipe`, `dup2`, `waitpid`, `signal`, `binbuf_*` and `sys_libdir`.

The generator on each source as Pd ships it stops at: `bonk~` `refused: calls canvas_makefilename`; `pique` `refused:
calls garray_class`; `stdout` `refused: does not compile ... s_stuff.h: No such file or directory`.

## 4. `bonk~`

### 4.1 Its descriptor, measured

To measure the rest of the class, `bonk~.c` was compiled unmodified inside a wrapper that renames its seven file calls
to stubs that fail as Pd does for a missing file (`canvas_open` -1, `fopen` / `fdopen` NULL, `fscanf` EOF) and defines
`qrsqrt` as Pd's (4.3), the stubs and `qrsqrt` in a shared source. The generator then describes it at its default creation:

```
creation           A_GIMME
inlets             s
outlets            c:list11 c:list3
methods            bang signal dsp(!) learn(f) forget() thresh(ff) mask(ff) debounce(f) minvel(f) print(F) debug(F) spew(F) useloudness(F) attack-bins(F) attack-frames(F) read(s) write(s)
size               9832
heap_ctor          const 22224
heap_msg           0
clocks             1
alloc_in_perform   no
emits_from_perform no
```

Its outlets are one raw list per signal inlet (one power per filter) and the cooked list (template number, velocity,
"temperature"), both sent from its clock (`bonk_tick`, set by `clock_delay(x_clock, 0)` in the perform routine), as
`sigmund~`'s and `fiddle~`'s lists are. Measured at one creation vector a run (the generator takes one let shape per
class):

| Creation | inlets | outlets | `heap_ctor` |
|---|---|---|---|
| none (`-npts 256 -hop 128 -nfilters 11 -halftones 6`) | `s` | `c:list11 c:list3` | 22,224 |
| `-npts 64` / `-npts 1024` / `-npts 4096` | `s` | the same | 12,928 / 58,720 / 204,688 |
| `-hop 64`, `-spew 1` | `s` | the same | 22,224 |
| `-nsigs 2` (and the old form `128 2`) / `-nsigs 8` | 2 / 8 x `s` | 2 / 8 x `c:list11`, `c:list3` | 32,864 / 96,752 |
| `-nfilters 30` / `-nfilters 64` | `s` | `c:list30` / `c:list64`, `c:list3` | 22,928 / 24,016 |
| `-nfilters 65`, `-nfilters 200` | | refused: `outlet 0 is a list outlet whose length is 65 atoms` (200), past the 64 atoms of one outlet message | |
| `-halftones 3` | `s` | `c:list11 c:list3` | 29,760 |

So the heap is set by four flags at once (`-npts`, `-nsigs`, `-nfilters` and the filter spacing, `-halftones`,
`-overlap`, `-firstbin`, `-minbandwidth`: each changes the kernels `bonk_newfilterbank` makes), and the lets by two
(`-nsigs`, `-nfilters`). Each signal input costs one `t_insig` of 9,616 bytes (200 filters' history whatever
`-nfilters` asks, read in the source, line 186) plus its input buffer.

### 4.2 Pd's output, measured

Pd's traces of probes a build's rows would take (a click train, `[phasor~ 8] -> [rzero~ 1]`, into the box; both
outlets printed; one second):

- **Default box**: seven hits, the first `@130.667 HIT: 0 53.4685 5.5643` with `RAW: 7.72379 7.75858 ... 13.22` (11
  values), then about every 125 ms (at 256.000, 381.333, 504.000, ... 880.000). `thresh 1 3, mask 2 0.5` from a
  loadbang gives the same fourteen lines on these strong clicks; `thresh 50 100` reports the second to seventh hits
  one analysis (128 samples) earlier (`@253.333` for `@256.000`), and `minvel 50, debounce 0.5, attack-frames 2` the
  fourth to seventh one analysis later (`@506.667` for `@504.000`), with the same values.
- **`bang` from a loadbang**: `@0.000 HIT: -1 0 0` and a raw list of 11 zeros (`bonk_bang` before the first analysis),
  then the seven hits.
- **`print`, `print 1`**: 8 and 31 console posts at load (`thresh 2.500000 5.000000`, ..., `number of templates 0`;
  then one `pow ... mask ... before ... count` line per filter and one `cf ... bw ... nhops ... npoints` line per
  filter, `bin size 187.50 Hz ... filters:`), Pd's `%f` formatting: a row compares them line for line.
- **`-npts 512 -hop 128 -nfilters 20`**: the creation posts `bonk~: only using 15 filters (ran past Nyquist)` and each
  raw list has 20 values, the last 5 zeros.
- **`-nsigs 2`**: two raw outlets, the second inlet's list first (`bonk_tick` sends from the last input to the
  first).
- **`spew 1`** (`-hop 1024`): an output at every analysis, 47 of each list, the cooked number -1.
- **`learn 1`**: four hits, numbered 0, 1, 2, 0: each hit past the 200 ms learn debounce adds a template, and its
  number is the template it fits best (the fourth fits the first).

### 4.3 What it needs

- **The file methods.** `read` (`bonk_read`, lines 990-1036: `canvas_open`, `fdopen`, `fscanf`) and `write`
  (`bonk_write`, lines 1146-1172: `canvas_makefilename`, `fopen`, `fprintf`) are the only callers of the file
  functions (read in the source; the wrapper's descriptor above describes everything else). The class stays one
  class: it is built through a wrapper source of pdlang's, as measured, which includes `<stdio.h>` and `m_pd.h`, then
  renames the seven calls to stubs that fail as Pd does when the file is missing (so Pd's own `<name>: open failed` /
  `<name>: couldn't create` posts follow), then includes the vendored file. Measured: the wrapper's object, native
  and thumbv7em, names no file function but the stubs (*hypothesis*: a `-D` on the command line would not do, as it
  also renames glibc's `fscanf` declaration, whose asm label keeps the call on `__isoc99_fscanf`). The compiler refuses a message
  to either method by name, so no built patch reaches a stub, and the stubs are defined in the wrapper, not in the
  runtime: the generator keeps refusing every other class that calls a file function.
- **`learn`.** In learn mode each hit past the debounce grows the template block by one `t_template` (200 floats,
  800 bytes) per signal input (`bonk_tick`, line 551; measured: `learn 1` numbers its third hit 2, so three templates
  exist by then), until a `learn 0`; the number of hits is the input's, so no compile-time cap bounds the heap.
  `learn` with a constant 0 is lowered (it only leaves learn mode: `bonk_learn` resizes only for a non-zero count,
  lines 883-896); any other `learn` is refused by name. `forget` is lowered: with no template it resizes 0 bytes to 0
  (line 968). With no template every hit is number 0 (line 606).
- **The filter-bank list.** `bonk_newfilterbank` links each bank it makes into a `static` list (`bonk_filterbanklist`,
  lines 168 and 315-316) and `bonk_donew` shares a bank of equal parameters with a later box (lines 466-481). The banks
  come from the instance heap of the ctx that made the first box, and the list outlives it: the runtime never calls a
  class's free method when a ctx ends (it calls one only from `pd_free`), so after a second `pdlang_init`, or in a
  second ctx of the process, a box of equal parameters would take a bank in a heap that is no longer its own (read in
  the source; *hypothesis*: no two-ctx run was made). The vendored copy is edited so each box makes its own bank:
  lines 315-316 and the search of lines 466-481 removed, and the unlink of lines 400-407 with them. A bank is read only
  after it is made (`bonk_doit`), so sharing changes no output (read in the source); the heap measured above is that
  of a box with a bank of its own.
- **The getbytes with malloc's header.** `bonk_freefilterbank` frees each kernel as `k_filterpoints * sizeof(t_float)`
  bytes (line 411), half the `2 * sizeof(t_float) * filterpoints` it took (line 356), the size mismatch that crashed
  `sigmund~` (docs/DESIGN-extra-fft.md section 1). It is reached only from `bonk_free`, but the class is built on the
  manifest's `getbytes-header` line, as `sigmund~` is, so a `pd_free` cannot corrupt the heap.
- **`qrsqrt`.** Pd's approximate reciprocal square root (`src/d_math.c` lines 93-155: `q8_rsqrt` over a 256-entry
  exponent table and a 1,024-entry mantissa table, `getbytes`'d into statics on first use), called by `bonk_tick` per
  filter. The runtime gains `qrsqrt` (and `qsqrt`, the other half of the pair) with no table: each entry computed when
  it is read, by the expression that fills it, rounded to float as the table stores it (`1./sqrt(...)`). Measured:
  bit for bit the image's libpd `qrsqrt` (built `-O3 -ffast-math`) on 82,950 inputs (every 2^-10 mantissa step of
  the exponents -40..40, zeros, a negative, the extremes, infinity), both with Pd's tables and with none; 204 bytes of
  thumbv7em `.text`, no `.bss` (the arm runtime's `.bss` is held below 2,048 bytes).
- **Flags.** `-hop` and `-spew` move neither the lets nor the heap (measured); the others move one or both, by a rule
  over all of them at once that the descriptor's lines do not write. The compiler holds that rule (B3).
- **`debug 1`** posts from the perform routine (`attack: growth = ...`, line 732) and from the clock: a console post
  from perform, which the generator's probes (`debug 0`) did not reach. Measured in B2's row: the host's print hook
  takes it, one tick earlier than Pd posts it (B2).

### 4.4 Stack, size and target

`-fstack-usage` frames (largest first), `size` of the object:

| | native | wasm32 | thumbv7em |
|---|---|---|---|
| `bonk_tick` | 3,456 bytes + `alloca` | 1,680 + `alloca` | 1,736 + `alloca` |
| `bonk_read` / `bonk_write` | 1,920 / 1,088 | 1,856 / 1,056 | 1,864 / 1,032 |
| `bonk_perform` (with `bonk_doit` inlined) | 176 | 16 | 128 |
| `.text` | 14,805 bytes | 12,201 (+1,511 data) | 10,023 |

`bonk_tick` holds 200 atoms (`t_atom at[MAXNFILTERS]`, line 486) and `alloca`s 4 bytes a filter a signal input (line
497): at most 2,048 bytes at the 64 filters a list outlet allows and 8 inputs. Every frame fits wasm-ld's default
64 KiB stack and an OWL pedal's 80 KiB. The class computes its kernels and `qrsqrt` in `double`, soft-double on
thumbv7em (the `__aeabi_d*` helpers in its undefined names): its device cost is unmeasured. Its heap on thumbv7em is
unmeasured (the generator runs natively; `t_hist` and `t_template` hold no pointer, so it is near the native one less
the 64-bit pointers).

### 4.5 What stays refused

`read`, `write` (files), `learn` with anything but a constant 0 (an unbounded heap), and these creation atoms, each by
name:

- `-nfilters` past 64: the raw list has an atom a filter, and one outlet message holds 64.
- `-nfilters` below 1 and `-npts` below 64. `bonk_new` checks both, but stores its defaults in fields `bonk_donew` then
  overwrites with the values as given (read in the source). `-npts $1` in a patch with no argument is `-npts 0`: Pd did
  not return from it within 300 s.
- A negative hop (`-hop -8`, the old form `-8 1`): the shift of the input buffer in `bonk_perform_generic` then writes
  past the buffer's end and leaves its fill count past its size (read in the source). The generator did not return
  from its audio probe of `-hop -8` within 30 minutes.
- A flag `bonk~` lacks, a float where a flag belongs, and a flag with no float after it. `bonk_new` posts its usage on
  the first two and on a last flag with no value, and reads no further atom; a word after a flag it reads as 0.

### 4.6 Build steps

Each step is one change with its files, rows and checks, and passes the checks on its own.

- **B1. The runtime's `qrsqrt` and the vendored source. Built.** `externals/extrt/extrt.c` defines `qrsqrt` and
  `qsqrt` as 4.3, with no table (`rsqrt_exp_entry`, `rsqrt_mantissa_entry`). `externals/src/pd/bonk~.c` is Pd's file
  with the filter-bank edit of 4.3: lines 315-316 (the link into `bonk_filterbanklist`), 400-407 (its unlink in
  `bonk_freefilterbank`) and 466-477 (the search for a bank to share in `bonk_donew`) removed, so `bonk_donew` always
  makes a bank; its `externals/PROVENANCE` line marks it edited and names those lines. `externals/src/pd/bonk~_nofile.c`
  is the wrapper of 4.3, pdlang's own source (no PROVENANCE line; `tests/tools/test_ext_descgen.py` `OWN_SOURCES` holds it
  to the vendored file it includes): its seven stubs are `static`, defined before the renaming macros. Measured: built
  by `externals/build.sh --classes` for native, wasm32 and arm, the wrapper's object names no file function, and with
  the runtime leaves undefined only libc and libm (`memset`, `strcmp`, `sin`, `cos`, `exp`, `sqrt` and the soft-double
  helpers); the generator on it gives 4.1's descriptor line for line (`heap_ctor const 22224`), with no argument and
  with `--args '-hop 64'`. Checks: `externals/test_extrt_qrsqrt.c`, run by `make -C tests extlib`
  (`tests/tools/extlib.sh`), links the native runtime's `extrt.o` and holds `qrsqrt` and `qsqrt` on 4.3's inputs to the
  bits of Pd's own `src/d_math.c` lines (a 64-bit FNV-1a hash of each function's outputs and 11 pinned values, which a
  program linking those lines, built `-O2`, printed); the image's libpd gives the same `qrsqrt` but its `qsqrt` (built
  `-ffast-math`, its two multiplications reassociated) differs from Pd's source in the last bit on some inputs (1000:
  `0x41fcfb73` for `0x41fcfb72`), which `bonk~`, calling only `qrsqrt`, never reaches. The arm runtime's `.bss` bound
  is held by `tests/tools/extlib.sh` (`arm-none-eabi-size -A` of `extrt.o`, `arm_size.txt`): 1,660 bytes before and
  after; the runtime's thumbv7em `.text` grows by 432 bytes.
- **B2. `bonk~` at its default shape. Built.** `externals/build.sh` `CLASSES` names the wrapper as the class's source
  and `CORE_HDR` holds the class (the header getbytes); its `sources` query prints each `<class>:<source>` item, which
  the suite's and plibpd's search for a class's source (`tests/tools/render.sh`, `tests/tools/plibpd.py`) reads first, as
  the file that defines `bonk_tilde_setup` is the vendored `bonk~.c` the wrapper includes; nothing else searches
  `externals/src` for a setup (read in `ci/`, `tests/tools/`, `harness/`). `tests/tools/ext_descgen.py` `MANIFEST` holds
  the wrapper with `getbytes-header` and the vectors `-` and `-hop 64`, its library line the vendored file's sha256
  (the manifest's `vendored` key). The generated `externals/descriptors/bonk~.desc` is 4.1's lines but
  `heap_ctor const 22464`: the header getbytes adds 16 bytes to each of the constructor's 15 blocks (22,224 without it,
  as 4.1 measured). `crates/pdlang-control/src/control/ext.rs` holds the class in `DESCRIPTORS` and refuses by name, in
  both pd modes: a `read` / `write` message (``a `read` / `write` message reads or writes a file``), `learn` with any
  count but a constant 0 (``a `learn` message grows `bonk~`'s heap at every hit``; `learn 0` and `forget` are built).
  `bonk~` left
  `PD_DEFERRED` and moved into docs/VANILLA-SCOPE.md's scope; its vanilla probes `pvan_bonk_t`, `pvan_bonk_t_a`
  compile in the pd modes (each line-exact vs libpd: the loadbang bang's two lists). Rows (`tests/cases/extbonk.mk`,
  `p380a`-`n`, both pd modes, the class built with libpd's flags): the default box on the click train, `bang` at load,
  `print` and `print 1`, `thresh 50 100`, `mask 2 0.5`, `minvel 50, debounce 0.5, attack-frames 2`, `spew 1` at
  `-hop 1024`, `debug 1`, `learn 0, forget` and two boxes in one patch, each `exact` with a line-exact trace vs libpd
  but `debug 1`; the refused rows `read`, `write` and `learn 1`; the default box and the two-box patch
  linked with externals/build.sh's library (native `exact` and `trace`, wasm32 the same, thumbv7em `link`).
  Measured for `debug 1` (4.3's last point): the posts of the clock (`bonk out: ...`) are line-exact, and the posts
  of the perform routine (`attack: growth = ...`) reach the trace in the same order and text but one tick (1.333 ms)
  early, as Pd advances its logical time before it runs the DSP tick (`src/m_sched.c` lines 386-388), so the row is
  `trace-time` within 1.34 ms. plibpd's host takes no perform post into its trace (the posts are made outside a method
  or clock call, and go to the ctx's print hook). An unconnected `bonk~` is now built, as `sigmund~` and `fiddle~`
  are, not dropped; the lowering (`lower/unit/ext.rs`) needed no change.
- **B3. The creation flags. Built.** `crates/pdlang-control/src/control/ext.rs` `CREATION_RULES` holds a rule for the
  class, `bonk_shape`: it reads and clips the atoms as `bonk_new` does (`BonkArgs`: the old form, else pairs of a flag
  and a float, the last of a repeated flag winning), and gives the box's signal inlets and heap (`ExtClass::box_lets`)
  and its outlets (`ExtClass::box_outlets`). The heap is the sum of the constructor's getbytes blocks, the kernels'
  lengths computed by `bonk_newfilterbank`'s arithmetic. The descriptor stays that of the default box.
  - *The measured table.* `ext_descgen.py --shapes 'bonk~'` prints the lets and the heap the C makes at the 25 vectors of
    the manifest's `shapes`; `crates/pdlang-control/testdata/extbonk/shapes.tsv` is that output, with the header getbytes (12,880 to
    1,079,488 bytes). `tests/tools/test_ext_descgen.py` holds the file to the generator and a unit test of `ext_tests.rs` the
    rule to the file, byte for byte.
  - *The heap is an upper bound.* The rule computes in double and counts a kernel within 1e-5 of the next point as that
    point, and a filter within 1e-5 of Nyquist as made. Measured on 400,000 pseudo-random shapes (64 to 8,192 points, 1
    to 64 filters), the kernels' bytes only: the C's arithmetic gives the same lengths built `-O2` natively and for
    wasm32 (run under wasmtime); built `-O3 -ffast-math` it gives other bytes at 74 shapes, more at 38 of them. The rule
    is below neither build at any shape and above the `-O2` one at 3,215, by at most 416 bytes. Arithmetic on
    thumbv7em was not run.
  - *Rows* (`tests/cases/extbonk.mk`, both pd modes, `exact` with line-exact traces, the constructor's posts included):
    `p380o` (`-npts 512`) and `p391b_*` (`-npts 512 -hop 128 -nfilters 20`, `-nsigs 2`, `-nsigs 8`, `-nfilters 64`, all
    flags but `-spew` together, `128 2`, the clipped values, a repeated flag); the first and `-nsigs 8` also linked with
    externals/build.sh's library (native, wasm32, thumbv7em `link`). Refused rows: `-nfilters 65`, `-npts $1`,
    `-hop -8`. The row of all flags together is not linked with that library, which is built `-O2` without
    `-ffast-math`: there one velocity prints as 79.6751 where Pd prints 79.6753.
- **B4. The census's uses** (Pd's `latency.pd` and the ELSE onset tutorial, each with its input replaced by a probe
  signal) as rows of B2, once its rows pass. **Built.** `tests/cases/extbonk.mk` `p380p_latency` (latency.pd's
  `bp~ 220 0.7 -> rzero~ -1 -> rzero~ -1 -> *~ 0.15` chain into the box on the click train, its raw outlet into a `bng`
  and `[s discontinuity]`) is `exact` with a 14-line trace line-exact in both pd modes; `p380q_onset` (`minvel 50` from
  a loadbang, the raw outlet into a `bng` that restarts a `vline~` envelope on an `osc~ 880`, vanilla boxes for the
  tutorial's ELSE ones) is `exact` in libpd mode and 199.73 dB in pdlang mode, its 3-line trace line-exact in both.
  Measured: the pdlang-mode distance is `vline-time` (the sample clock's segment starts), not the `osc~` kernel: the
  same patch with an `osc~ 100` (below the 1-word bound) gives 199.69 dB. Both build on the run-time queue.

## 5. `pique`

### 5.1 The class

`pique` (243 lines) takes the real and imaginary halves of an unwindowed FFT from two tables a `list` message names,
`<points> <real table> <imaginary table> <peaks>`, and sends one list of five atoms per peak found (index, frequency,
amplitude, its real and imaginary parts), from the method: a control class with no signal and no clock. Its one
creation float is the most peaks it reports (100 below 1), four blocks of that many floats taken in `pique_new` (lines
36-39). `errthresh <f>` sets a fit threshold. Its setup posts `pique 0.1 for PD version 23` (line 241), which libpd's
start-up print hook drops and the generator reads as a setup post. It computes in `t_float` with `sin`, `cos` and
`sqrt` of `double` arguments and reads the sample rate from `sys_getsr()`, which the runtime has.

Its table calls, `pd_findbyclass(sym, garray_class)` then `garray_getfloatwords` (lines 190-197), take their names
from the message, never from the creation atoms: the shape of `sigmund~`'s `list` method, which its descriptor marks
`tables method list` and the compiler refuses (docs/DESIGN-extra-fft.md section 5). With the manifest line `tables
pique method list` the generator refuses it: `outlet 0 is a list outlet whose length is never sent, not one constant of
1..64 atoms` (the method form is probed with no table name, so the class never sends).

### 5.2 Pd's output, measured

Two 64-point arrays holding the DFT of `cos(2 pi 5.3 n / 64) + 0.5 cos(2 pi 12 n / 64 + 0.7)`, and
`[64 pkre pkim 10(` from a loadbang:

```
@0.000 PK: 0 3974.16 0.999641 -0.305793 0.951721
@0.000 PK: 1 8991.04 0.500899 0.394784 0.308294
```

(5.3 and 12 bins of 750 Hz; amplitudes 1 and 0.5). `pique 2` and `errthresh 0.5` first give the same two lines; a
missing table posts `error: nosuch: missing or bad array` and sends nothing. The help's shape, `osc~ 3000 -> rfft~`
into two `tabwrite~` banged at 100 ms and the message at 200 ms, gives `@200.000 PK: 0 3000 1 1 -5.55112e-17`.

### 5.3 Stack, size and target

Frames: `pique_list` 416 bytes native, 80 wasm32, 264 thumbv7em; `.text` 4,278 native, 2,620 wasm32, 2,721 thumbv7em.
Linked with the runtime it leaves no name undefined on any target (section 3). Its arithmetic is `double` (soft-double
on thumbv7em), its device cost unmeasured.

### 5.4 What it needs, and what stays refused

- **The generator** measures a `tables <class> method <selector>` class with probe tables: the method sent with the
  names of two probe tables of known peaks (5.2's), so the outlet's list length (5 atoms, `c:list5`) and the heap of
  the creation vectors (`-`, `10`, `1`) are measured.
- **A table named by a constant message.** The compiler reads the `list` message's second and third atoms where they
  are constants the patch shows (a message box's own symbols) and registers each named table for the box as a
  creation-named table is registered (`ExtClass::patch_tables`, E-T1), before the message can run; Pd binds every
  array of a loaded patch before a loadbang, so the box finds both (*hypothesis* for every order of the census: its
  one use sends the message from a bang). This is the first part of E-T4, a set of one name per atom.
- **Tables a `tabwrite~` fills.** The census's one use reads tables `tabwrite~` writes at perform time. A table one
  `tabwrite~` writes, a box that names it alone and gets a message, is registered with its own cells in the ctx
  (`pdlang_ext_table_live`), and each lookup reads them as they stand (P3). A `tabwrite~` no message reaches never
  records (Pd starts it stopped), so it is no writer and its table keeps its saved points.
- **Stays refused**: a `list` whose names are not constants of the patch (a `$` symbol, a list built at run time: E-T4's
  open sets), until E-T4; a table with any other run-time writer (`message_table`,
  `crates/pdlang-control/src/control/ext.rs`): a second `tabwrite~`, one a `set` re-targets from the table or points at
  it, one that names several tables, a `tabsend~`, a `soundfiler`, a message to the table, and a control `tabwrite` or
  `array set` (by the table-access check).

### 5.5 Build steps

- **P1. The generator's probe tables** for `tables <class> method <selector>`. **Built.** The driver's `table NAME
  V...` registers a table of those cells (`pdlang_ext_table`) until the next `reset`; the generator gives such a class
  two pairs of probe tables after each `setup` (each the real and imaginary halves of a 64-point DFT: of
  `cos(2 pi 5.3 n / 64)`, one peak, and of 5.2's signal, two peaks) and measures the message's table atoms
  (`measure_table_atoms`): the first message, by its atom count (1 to 6, or a typed method's own) and then by position,
  that sends and posts nothing when it names the two-peak pair, every other atom 64; its atoms whose replacement by a
  name no table has stops the sending are the table atoms. The method is then probed in `sends` with the one-peak and
  the two-peak pair, so its list lengths are measured and a count that follows the cells is `unbounded`. A message
  that calls the allocator gets no atoms (the descriptor's heap holds no message's blocks), with a note. The line is
  `tables method <selector> atoms <k>...`, format 14 (`TABLES_ATOMS_FORMAT`; the compiler reads it, `ExtClass::
  table_atoms`, `FORMAT_MAX` 14, and still refuses the method). Measured: `pique` (Pd's file, `tables pique method
  list`, vectors `-`, `10`, `1`, `2`) is `inlets c`, `outlets c:list5`, `sends list=0:unbounded errthresh=none`,
  `heap_ctor const 1600`, `heap_args arg0 upto 10 heap const 192`, `tables method list atoms 1 2`; `sigmund~`'s `list`
  is found at `<table> 64 <symbol> 64` but takes a buffer of its points, so its descriptor is byte for byte unchanged
  (`tables method list`). Checks: `tests/tools/test_ext_descgen.py` `test_tables_method` with `synpair.c` (two tables at
  atoms 1 and 2, `unbounded`; `SYNPAIR_ONE` `list=0:1`; `SYNPAIR_HEAP` no atoms) and the driver's `table`.
- **P2, its runtime part: a call that carries symbols.** **Built.** A compiled patch called an external's method
  only through `pdlang_ext_call_f`, whose atoms are floats, so the `list` message's names could not reach `pique`
  (`atom_getsymbolarg` of a float is the empty symbol). `externals/extrt/extrt.c` now has `pdlang_ext_call_fs`, the
  same call with a `const char *const *syms` beside the floats (atom `i` the symbol `syms[i]` when that is not NULL),
  as `pdlang_ext_new_atoms` has for creation, each name looked up in the ctx's symbol table at the call; `EXTRT_ABI`
  stays 4 (docs/DESIGN-externals.md 2.12 has the entry, the choice of interning at each call and its measured cost).
  `pique.c` is vendored unmodified (`externals/src/pd/pique.c`, its `externals/PROVENANCE` line) for the runtime's test
  only: not in `externals/build.sh` `CLASSES`, no descriptor. Measured (`externals/test_extrt_callsym.c`, run by
  `make -C tests extlib`; 5.2's two tables registered with `pdlang_ext_table`, the outlet printed as `[print PK]`
  prints it): `list 64 pkre pkim 10` gives 5.2's two `PK:` lines in `pique` and in `pique 2`, `64 nosuch pkim 10`
  posts Pd's `error: nosuch: missing or bad array` and sends nothing, the float-only call is unchanged (the names the
  empty symbol), and a name past a full symbol table is the empty symbol with the table's post. pique's `list` is the
  fixed `list` slot (method 3), not an entry of its method table.
- **P2, its compiler part. `pique` on constant tables.** **Built.** DESIGN-externals.md 2.12's step 2, by its decisions: the
  queue's `ExtCall` carries the message's constant names (`syms`), a constant name at each of the descriptor's table
  atoms (`tables method list atoms 1 2`) is admitted and each such name of a patch's `#X array` is registered at init,
  the lowering calls `pdlang_ext_call_fs`, the header and docs/STATE-ABI.md list it. Files: 2.12's step 2 list
  (`crates/pdlang-control/src/control/queue.rs`, `ext_q.rs`, `ext.rs`, `build_queue.rs`, `bounds.rs`, `qsim.rs`, two
  test files, `crates/pdlang-codegen/src/lower/queue_gen.rs`, `queue_gen/ext.rs`, `lower/unit/ext.rs`,
  `crates/pdlang-driver/src/driver/header.rs`, `docs/STATE-ABI.md`), and pique's own: `externals/build.sh` `CLASSES`,
  `tests/tools/ext_descgen.py` `MANIFEST` (`tables pique method list`), `externals/descriptors/pique.desc`,
  `crates/pdlang-control/src/control/ext.rs` (`DESCRIPTORS`), `crates/pdlang-front/src/pdtree.rs` (`pique` out of
  `PD_DEFERRED`), `tests/cases/vanilla.mk` (`pvan_pique*`, whose pd-mode refusals move), `docs/STATUS.md`,
  `docs/OBJECTS.md`, `docs/VANILLA-SCOPE.md`. Rows (both pd modes, native `exact`
  and line-exact vs libpd, in a `tests/cases/extpique.mk`): 5.2's two peaks, `pique 2`, `errthresh 0.5`, a missing
  table (Pd's error post), `pique 1` (one peak); refused: names from a `$1` and from a list built at run time, a table
  a `tabwrite` writes; wasm32 and thumbv7em `-extlib` link rows. Measured (`tests/cases/extpique.mk`, p381a-i): the
  five lowered rows are bit-exact and line-exact vs libpd in both pd modes (`pique` and `pique 2` print 5.2's two
  `PK:` lines, `errthresh 0.5` keeps both, `pique 1` the first, `nosuch` posts Pd's error), p381a also through the
  externals library on native, wasm32 and thumbv7em; the `$1` name and the run-time list are refused as a table only
  the running patch knows, and a control `tabwrite` into `pkre` by the table-access check (the message into `pique` a
  second writer); a `tabwrite~` into `pkim` that gets no message (p381h) builds by P3. The vanilla inventory's `pique` args
  and queue probes (a loadbang `bang`, Pd's `bad npoints or npeak` and `missing or bad array` posts) now lower in both
  pd modes, exact and line-exact vs libpd; its box probe (`[r pin]` into the box) is refused as a run-time table name.
- **P3. Tables a vanilla signal writer fills** (`tabwrite~`, at perform time, read by an external at message time).
  **Built.** The control side sorts each table a message names (`message_table`): saved points, live (5.4's one
  `tabwrite~`), or refused with the writer's name; a message box that only hands names to such a class is no writer of
  the tables it names (`names_tables_to_read`), so the `tabwrite~` and a `tabread~` beside it lower as without `pique`.
  The lowering passes the writer's cells, in its slot or for a large table in their own block, to
  `pdlang_ext_table_live` in `pdlang_init` in place of `pdlang_ext_table` and a constant. The runtime's words are those
  cells on a 32-bit target; on a 64-bit host `garray_getfloatwords` copies the cells into the table's `t_word` copy at
  each lookup, a pass over the table a message, whatever number of points the message asks for. A message and a bang
  into the writers in one tick, in either order, read what the writers stored up to the tick before, as in Pd.
  Rows (`tests/cases/extpique.mk`, p391p), both pd modes: the help's shape, the bangs and the message in one tick in
  both orders, 1024-point tables, one written and one saved table, one `tabwrite~` with no message, the writers in a
  sub-patch, a `tabread~` of a written table beside `pique`; refused, a second `tabwrite~` and a `set` away from and at
  the table. Measured against libpd: every row's audio is exact and its trace line-exact in libpd mode. In pdlang mode
  the audio is exact but the `tabread~` row's (141.74 dB), and some lines differ in the last printed digit (0.228975
  for Pd's 0.228976, 8 of 50), all from that mode's binary32 `rfft~` (`fft-float`, docs/DESIGN-compat.md): with a
  live `framp~` in the patch, which turns the deviation off, the same patches are exact, and so is the 1024-point row,
  whose sines reach the tables without a transform. The rows' sine is at 2990 Hz, off the bins: at 3000 Hz, a bin of 64
  points, the imaginary part is a rounding residue (Pd's -5.55112e-17 of 5.2, 4.16334e-17 in libpd mode, -1.49012e-08
  in pdlang mode), which no check by digits can compare. The help's row and the 1024-point one also run through the
  externals library on native and wasm32 and link on thumbv7em. `externals/test_extrt_tablelive.c` tests the entry.

## 6. `stdout`, excluded

`stdout` formats each message it gets (FUDI with a `;`, or without it under `-cr`) and writes it to the process's
standard output with `printf`, writes bytes with `fwrite` under `-b`, and with `pd~`'s `-b` start-up flag
(`pd_extraflags`, Pd's private `s_stuff.h`) writes binary atoms for a parent `pd~` (lines 79-176). Every one of its
outputs is a stream of the host process, which a compiled patch does not own: the ABI's outputs are its audio, its
`print` hook and its host sends (docs/STATE-ABI.md). Mapping it onto the print hook would not be Pd's output (a host
reading Pd's standard output reads none of it). The census's uses are a `pd~` subprocess's sends to its parent, which
section 7's exclusion of `pd~` leaves without a reader. Beside that, `stdout_binary` keeps a 65,535-byte buffer on the
stack (a 65,616-byte frame native, 65,560 thumbv7em, 65,568 wasm32 in `stdout_anything`, where it is inlined), past an
OWL pedal's stack and wasm-ld's default 64 KiB.

## 7. `pd~`, excluded

`pd~` starts a second Pd as a child process (`fork`, `execv`, `pipe`, `dup2`, `waitpid`,
`signal`), sends it messages and audio over pipes and reads its replies (`binbuf_*`, `fread`, `getc`), from its
`binarymsg.c`. A child process is outside the ABI, as `netsend` and `netreceive`'s sockets are. Its source does not
compile against the externals' headers (section 3), and on wasm32 not against the system's (`sys/wait.h`).

## 8. The scope

`stdout` and `pd~` are in docs/VANILLA-SCOPE.md's "Excluded" table, moved from "Deferred": `pd~` in the row of the
classes that need sockets, a child process or wall-clock time, `stdout` in a row of its own ("Process streams", the
host process's standard output), and the compiler's lists with them (`PD_EXCLUDED`, `PD_DEFERRED` in
`crates/pdlang-front/src/pdtree.rs`). Their rows stay refused in every mode, now as excluded classes: `stdout`'s libpd
and pdlang mode box rows refuse it with the excluded text, `` class `stdout` is not lowered by pdlang: it writes the
host process's standard output, which a compiled patch does not own, so it is outside pdlang's scope ``; `pd~`'s are
refused before that text is reached (`unsupported object class 'pd~'`), so only their deviations reasons moved.
B2 moved `bonk~` into scope and P2 `pique`: no class of the vanilla inventory is deferred.

## 9. Open questions

- `bonk~`'s heap on thumbv7em, and its run time and `pique`'s on a pedal (soft double; a device run).
- Whether a console post from perform (`debug 1`) can be stamped at the end of its tick, as Pd stamps it (B2 measured
  it one tick early).
