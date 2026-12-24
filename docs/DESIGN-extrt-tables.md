# C externals that read and write Pd tables, in libpd / pdlang mode

The design for the C externals of ELSE, cyclone and Pd's `extra` that reach a Pd table (a `t_garray`) by name:
`pd_findbyclass(name, garray_class)` then `garray_getfloatwords`, `garray_usedindsp`, `garray_redraw` and, for two
classes, `garray_resize_long` / `garray_vec` or the template internals behind them. The externals runtime refuses
every such class today: the descriptor generator refuses a class that calls a name the runtime does not define
(`tests/tools/ext_descgen.py`, `refusal_symbol`), and `garray_*` / `pd_findbyclass` are named state
(DESIGN-externals.md 1.5). hvcc mode has no C externals and is not touched: every option below stays refused there.
Section 1 is the census, section 2 the options, section 3 the recommendation and the build steps, section 4 the open
questions.

Measured basis: a source census script (per class, the entry points Pd calls: `new`, each method, `dsp`, the perform
routine its `dsp` adds, the clock routine its `clock_new` names; for each, the call graph through the class's source
and its shared helper, collecting the table calls, the point reads and writes through a `t_word *` and the template
internals), a box census script over the `.pd` files of the 126 ELSE abstractions the ELSE census ranks, all 319 ELSE
abstraction files, the corpus's `.pd` files and an FFT corpus, a grep of the same class names over the
corpus paths, a per-class link of each class's object against the runtime's object listing the other names it needs,
and a prototype (a host that defines `garray_class`, `pd_findbyclass` and the `garray_*` calls over a registry, starts
the runtime in a block and runs ELSE's `tabreader~` unchanged against transcribed vanilla `tabread~` / `tabread4~`).
Sources: Pd f009fd8d, ELSE ea4610c, cyclone 9bc7fd1. No box text is quoted; names are generalised (`$0`, `$k`, a
plain name, none).

## 1. The census

### 1.1 How the classes reach a table

ELSE's shared `buffer.c` and cyclone's `cybuf.c` are the same helper under two prefixes. A lookup is
`pd_findbyclass(name, garray_class)`, `garray_getfloatwords`, and `garray_usedindsp` when called from `dsp`
(ELSE `Shared/buffer.c:293-315`, cyclone `shared/signal/cybuf.c:19-31`); the `t_word *` and the size are cached in the
helper, and the perform routine reads or writes through the cache. A multichannel instance names channel `k` of a
table `n` as the table `k-n` (`buffer.c:340`, `:457`; `cybuf.c:69`, `:201`), and a missing table `n` falls back to
`0-n` (`buffer.c:420-427`). `buffer_redraw` / `cybuf_redraw` call `garray_redraw` (`buffer.c:368-413`,
`cybuf.c:101-146`); `buffer_bug` / `cybuf_bug` write to `stderr` with `fprintf` (`buffer.c:356`, `cybuf.c:88`), dead
code for a table that never goes away but linked into every class.

In Pd the calls do this: `pd_findbyclass` (`src/m_pd.c:201-224`) returns the one object of the class bound to the
name (the last of several, with a "multiply defined" post); `garray_getfloatwords` (`src/g_array.c:892-907`) gives the
array's `t_word` vector and size when its one field is a float; `garray_usedindsp` (`g_array.c:833-836`) only sets a
flag that makes a later resize call `canvas_update_dsp`; `garray_redraw` (`g_array.c:848-862`) queues a GUI redraw,
nothing without a GUI; `garray_resize_long` (`g_array.c:1327-1341`) reallocates and, when the flag is set, calls
`canvas_update_dsp` so every `dsp` method runs again and looks its table up again. Vanilla `tabread~` looks its
table up at every perform (`dsparray_get_array`, `src/d_array.c:28-63`, called from the perform at `:441-467`;
`tabread4~` at `:530-577`), and vanilla `tabwrite~` writes straight into the array in DSP order
(`d_array.c:187-224`). Each scheduler tick runs the clocks due, then `dsp_tick` (`src/m_sched.c:365-388`), so a
message-time write is seen by every perform of the same tick.

### 1.2 The classes

When: the entry points whose call graph reaches a table call (`new`, `dsp`, a method by selector, `perform`, `clock`).
R / W: point reads / writes through a table's `t_word *`. Name: where the table's name comes from. Lacks: the other
names the class's object needs that the runtime does not define (besides the table calls and `fprintf` / `stderr`).

| Class | Table calls, when | R / W | Name | Lacks besides |
|---|---|---|---|---|
| ELSE `conv.filt~` | new, dsp, `set` | R dsp, perform | creation arg, `set` | - |
| ELSE `shaper~` | new, dsp, `set` | R dsp, perform | creation arg, `set` | - (`calloc`, `free`: the runtime's heap) |
| ELSE `tabplayer~` | new, dsp, `set` | R dsp, perform | creation arg (multichannel), `set` | `pd_bind`, `pd_unbind`, `value_getfloat` |
| ELSE `tabreader~` | new, dsp, `set`, `channel` | R dsp, perform | creation arg, `set`, `channel` | - |
| ELSE `tabwriter~` | new, dsp, `set`, `rec` / `stop` / float / bang / clock (redraw) | W dsp, perform; a lookup each perform | creation arg (multichannel), `set` | `pd_bind`, `pd_unbind` (`pd-dsp-stopped`) |
| ELSE `wavetable~`, `wt~`, `wt2d~` | new, dsp, `table` | R dsp, perform | creation arg, `table` | - (`malloc`, `free`: the runtime's heap) |
| ELSE `tabreader` (control) | new, `set`, `channel`, float (a lookup each float) | R float | creation arg, `set`, `channel` | - |
| ELSE `conv~` | new, `set`, `size`, clock | R (a copy at each) | creation arg, `set` | `malloc`, `free`, `fwrite`, `fputc`, `stderr` |
| ELSE `buffer` | `set`, list | template internals | creation arg, `set` | does not compile against the runtime's header (`t_template`) |
| ELSE `sfload` | new, `load`, clock | W, `garray_resize_long`, `garray_vec` | `set` / creation arg | does not compile (`avcodec.h`); files, threads |
| cyclone `buffir~`, `index~`, `lookup~`, `wave~` | new, dsp, `set` (`index~` `ft1`: a channel, the table `<k-1>-n`) | R dsp, perform | creation arg, `set` (`index~`'s `ft1` refused) | - (`cybuf.c` built beside them) |
| cyclone `cycle~` | new, dsp, `set`, `setall` / `buffer` | R (a copy into its own table at each) | creation arg, `set` | `ilog2` (the runtime's) |
| cyclone `peek~` | new, `set`, `channel`, float, clock (redraw) | R and W float | creation arg, `set` | - |
| cyclone `poke~` | new, dsp, `set`, `ft2`, float, perform, clock | W float, perform | creation arg, `set` | - |
| cyclone `record~` | new, dsp, `set`, perform, clock | W perform; a lookup each perform | creation arg (multichannel), `set` | `pd_bind`, `pd_unbind` (`pd-dsp-stopped`) |
| cyclone `play~` | new, dsp, `set` | R dsp, perform | creation arg (multichannel), `set` | `magic_inlet_connection` |
| cyclone `funbuff` | `interptab` | R | the message | files, `binbuf_*`, `pd_bind`, its own tree |
| Pd `sigmund~` | the list method | R (a copy) | the message only | `ilog2`, `mayer_realfft`, `qsort` |
| Pd `pique` | the list method | R | the message only | - |

H1 (every access goes through `pd_findbyclass` and `garray_getfloatwords`, no class walks the array's internals)
holds for 22 of the 24 classes; the two that do not are ELSE `buffer` (`garray_getarray`, `template_find_field`,
`array_resize_and_redraw`) and `sfload` (`garray_resize_long`, writing through `garray_vec`). H2 (most names are
creation arguments) holds in the sources: every class but `sigmund~`, `pique` and `funbuff` takes its table name as a
creation argument (`buffer_init` / `cybuf_init` from `new`, or a flag's argument), and all 21 of them also rename it at run time by a message.
The table is looked up again at every `dsp`, so a lookup at `new` that misses (a table later in the file) is retried
when DSP starts; ELSE `tabreader` (control) has no `dsp`: its `new` lookup posts when it misses, and each float looks
the table up again (`buffer_validate`, `tabreader.c:57`), so it finds a table made after it.

### 1.3 The boxes

| Set | Boxes (files) | Name kinds |
|---|---|---|
| the 126 ranked ELSE abstractions | `buffer` 8 (2), `sfload` 5 (5), `tabreader~` 3 (2), `wavetable~` 1 (1), `sigmund~` 1 (1) | `buffer` 8 `$0`; `sfload` 2 `$0`, 3 none (named by a `set` message); `tabreader~` 2 `$0`, 1 none (fed a name from an `[r]`); `wavetable~` 1 none |
| all 319 ELSE abstraction files | `buffer` 19 (9), `sfload` 5 (5), `tabplayer~` 1 (1), `tabreader~` 9 (5), `wavetable~` 2 (2), `sigmund~` 1 (1) | `buffer` 13 `$0`, 6 none (renamed by a message of a creation argument); `tabreader~` 2 `$0`, 3 `$k`, 4 none (from an `[r]` or a `set`); `tabplayer~` 1 none (from an `[r]`); `wavetable~` 2 none |
| the corpus (182 `.pd` files) and the FFT corpus (27) | 0 | - |

No cyclone or Pd `pique` box appears in any set. The one `sigmund~` box reads no table: its argument is an outlet
flag, and it is sent no list naming one. The tables the ELSE `tabreader~` boxes read are filled by vanilla control
writers (an `array` / `tabwrite` chain in a generating abstraction) or by an `#X array`'s saved contents: in pdlang
these are the control-written queue cells of STATE-ABI.md ("Tables written at run time") and the constant global
of a read-only table. The `buffer` boxes sit beside an `#X array` of the same `$0` name.

### 1.4 pdlang's tables today

A read-only table is a private constant global of f32. A table control writers write is `n` queue cells of f32 at
stride 4 (`QueuePlan::mtabs`, at most `PD_MTAB_MAX_LEN` 65536). A table `tabwrite~` writes is a filter slot whose
writes are staged and committed at the tick's end, its readers placed before the writer in Pd's DSP order
(`lower/eval/tabsig.rs` `tabw_writer`, `lower/delay.rs`). A resize to a size not known at compile time is refused.
The externals runtime keeps one block per ctx (DESIGN-extrt-host.md 2.2); the compiler creates an instance with
`pdlang_ext_new_floats` (`lower/unit/ext.rs`), or with `pdlang_ext_new_atoms` for a box with a symbol creation argument,
its texts the module's constants as the loader realised them (`$0-x`; docs/STATE-ABI.md), which the runtime interns and
hands the constructor as atoms (`externals/extrt/extrt.c`). Init order
is the block's start, each class's setup, each box's `new` (with the tables registered among them, section 4 "Load
order"), each unit's `dsp`, so every lookup at `new` and `dsp` happens at init.

`t_word` is a union of `t_float` and a pointer (`externals/include/m_pd.h:206-214`): measured, 8 bytes on x86_64 and
4 on thumbv7em and wasm32, `w_float` at offset 0 on all three. On a 32-bit target f32 cells at stride 4 are already a
`t_word` vector; on a 64-bit host they are not: in the prototype `tabreader~` given f32 cells as `t_word *` gave 1 of
64 samples right (it reads every other cell and past the end).

## 2. Options

### (a) A per-ctx table registry the runtime's `pd_findbyclass` and `garray_*` read

The module hands the runtime, at init, one entry per table an external names: the name's symbol, a `t_word *` and a
size. `garray_class` is a runtime class; `pd_findbyclass(s, garray_class)` returns the entry bound to `s`;
`garray_getfloatwords` returns its words and size; `garray_usedindsp` and `garray_redraw` are no-ops (no resize to
follow, no GUI); `garray_npoints` the size; `garray_resize_long` refuses the instance at run time and the generator
keeps refusing a class whose object calls it.

- Cost: an entry is a symbol pointer, a word pointer and a size (12 bytes on a 32-bit target, 24 on x86_64) in the
  ctx's block. The prototype's registry is 92 bytes of code, 4 of data and 9 of bss on thumbv7em at `-Os`. Calls per
  tick: none for the buffer-helper classes but `tabwriter~` and `record~`, whose perform validates (one lookup per
  instance per tick, `buffer.c:415-427`); measured, 3 lookups per `tabreader~` instance over `new` and `dsp`
  (15 lookups, 15 `garray_getfloatwords`, 15 `garray_usedindsp`, 0 failures over five instances).
- Storage: the entry's words are the table's own storage where the layouts agree (a 32-bit target: queue cells and
  the constant global as they are), else a `t_word` vector (a copy of a constant table at init, or the table's cells
  laid out at the `t_word` stride on a 64-bit host); see 4.
- DSP order: a message-time access (a method, a clock) runs on the queue between ticks, as Pd's clocks run before
  `dsp_tick`. A perform-time read of a table only control writers write sees every message-time write of the tick, as
  in Pd. A perform-time writer (`tabwriter~`, `record~`, `poke~`) writes the storage directly, as vanilla `tabwrite~`
  does in Pd, so the order of its unit against a vanilla signal reader or writer of the same table must be Pd's DSP
  order (the `pd_dsp_order_tab` rule of `lower/delay.rs`); a shape whose order is not shown is refused.
- Run-time `set`: a name a message gives must be looked up at run time: a symbol method argument to the runtime, the
  name an id from the queue's symbol set, refused when the set is open (as DESIGN-else-canvas.md E3 refuses an open
  set). The entry list holds every table of the patch a run-time name may reach.
- Resize: refused, as for vanilla tables (no option resizes).
- ARM / thumbv7em: the runtime is linked into the patch object (DESIGN-extrt-host.md 3.4); the registry is in the
  runtime and its entries in the ctx's block, so nothing global is added. `t_word` is 4 bytes there, so tables are
  shared with no copy.
- hvcc mode: refused, unchanged.
- The prototype ran ELSE's `tabreader~` unchanged on such a registry: `-index -none` against vanilla `tabread~`, 64 of
  64 samples bit-equal, out-of-range indices included.

### (b) The runtime keeps its own copies, synced at block edges

Each table an external names has a copy in the runtime's heap; the module copies pdlang's table into it before the
externals' units run and back after.

- Cost: `n` words of heap per table and per tick `n` words copied each way for every table, whether touched or not.
- DSP order: not Pd's. A vanilla `tabwrite~` before an external reader in one tick writes the array that tick in Pd
  (`d_array.c:187-224`); with copies taken at the block edge the reader sees the previous tick's samples, one block
  late. A perform-time writer's samples reach a vanilla reader one tick late the same way.
- Run-time `set`, resize, ARM, hvcc: as (a), plus the heap for the copies on thumbv7em.
- Not exact for any writer; for a read-only table it is (a) with a per-tick copy that buys nothing.

### (c) Each class replaced by vanilla boxes

The loader rewrites a box into vanilla boxes (as DESIGN-else-canvas.md option (a) does for `var`), e.g. ELSE
`tabreader~` into `tabread~` or `tabread4~`.

- Cost: none in the runtime; a rewrite per class and per flag set in the loader.
- Exactness, measured: `tabreader~ -index -none` against `tabread~` 64 of 64 bit-equal; `-index -lagrange` against
  `tabread4~` 46 of 64 (45 of the 55 interior: ELSE interpolates in double and does not clamp the index to Pd's
  guard points); `-index -lin` 1 of 64; the default spline 0 of 64. Only one flag set of one class is exact.
- DSP order, run-time `set`, resize, ARM, hvcc: those of the vanilla boxes, already built.
- Reaches only the classes that are a vanilla box under another name; none of the 24 is that in all its flags.

## 3. Recommendation and steps

Option (a). It runs the externals' own C on pdlang's storage, costs nothing per tick for every reader, keeps Pd's
order for message-time accesses by construction, and on a 32-bit target shares the tables with no copy. (b) is late by
a block wherever a writer meets a reader. (c) is exact for one flag set of one class.

Rows: pdlang-else and pdlang-cyclone suites, `pel_<prefix>_*` and the cyclone suite's rows, a prefix chosen per
step when it is built. Checks for every step: the rows exact and trace against libpd running the same C, in both pd
modes; the generator's refusal of every class the step does not admit unchanged; the census rerun.

| Step | Scope | Owned files | Admits | Checks |
|---|---|---|---|---|
| E-T1 tables an external reads, named at creation | built for ELSE `tabreader~`, `tabreader` and `conv.filt~` (ELSE's part is done) and cyclone `index~`, `lookup~`, `buffir~`, `wave~` and `cycle~` (cyclone's part is done). The runtime's registry: `garray_class`, `pd_findbyclass`, `garray_getfloatwords`, `garray_npoints`, no-op `garray_usedindsp` / `garray_redraw` (extrt.c "tables"), filled by the entry `pdlang_ext_table(block, name, cells, n)`, which the module calls once per table after the setups, right before the `new` of the first reader Pd makes after the table, or after the last `new` (section 4 "Load order"; docs/STATE-ABI.md "C externals as units"); the record and, on a 64-bit host, the `t_word` copy of the cells come from the object pool, which the compiler sizes for them (`ExtClass::table_obj_bytes`), and on a 32-bit target the record points at the module's f32 constant. A class opts in by its descriptor's `tables creation` line (format 5; the manifest's `tables <class>` line), which the generator measures over a probe table; every other class that calls a table function stays refused for it. The line says how the class reads its name, a property of its `buffer_init` call: `tables creation ch` (the manifest's `tables <class> ch`) for a class that passes the channel its creation atoms give (`tabreader~`, `tabreader`: `-ch <k>` before the name or a float after it, the table `<k-1>-n`), `tables creation` for one that passes channel 0 (`conv.filt~`, `shaper~`, `wavetable~`: the first symbol that is no flag is the name, read as `n` or `0-n`, and a float after it is the class's own, `wavetable~ t 220 0.25` a frequency and a phase; `ExtClass::table_names`). `fprintf` is the runtime's `pdlang_ext_eprintf` (the stream dropped, the line posted), with `-U_FORTIFY_SOURCE`, in the library and the generator alike. The compiler refuses by name: a creation name no table of the patch has (`n` and `0-n`, or `<k-1>-n` for channel k), a `$` the loader left, a table something writes at run time (E-T2), a message that renames the table (E-T4: a method of the descriptor whose one argument is a symbol, `set(s)` or `wavetable~`'s `table(s)`, and `channel` for a class of `ch`; `ExtClass::renames_table`), a message into a control inlet past the first (E-T4: `index~`'s `ft1`, whose channel names the table `<k-1>-n` at run time; `ext_q.rs`, `table_inlet_refusal`), and a reader whose order against its table in Pd's creation order the patch does not show or the module's box order cannot give (section 4 "Load order"). `conv.filt~` needed only its vendored file, its manifest lines and descriptor (`tables creation`, a 32 KB constructor heap: its 2 x 4096-float history), and rows. cyclone's `lookup~`, `buffir~`, `wave~` and `cycle~` needed their vendored files, `cybuf.c` for the first three (the manifest's `shared` line: built beside the classes, in the library and the generator alike; `cycle~` reads its table itself), a manifest `tables <class>` line each (no `ch`: `lookup~`, `buffir~` and `wave~` hand `cybuf_init` single mode 0, and `index~` hands it 1, so its creation channel names no table), descriptors, rows, and one generator change: a constructor whose first creation atom is a symbol (`buffir~ t 0 8`) has its inlet scalars measured with a probe name before the floats (`inlet_scalars 1=ctor 2=ctor`), where the shrinking float vectors found none. `wave~` builds with one signal outlet (its other outlets a refused shape), its `set` and `lookup~`'s / `buffir~`'s / `cycle~`'s `set` and `cycle~`'s `buffer` / `setall` refused by name (E-T4), as is a `lookup~` with no name. `index~` needed that refusal of a message into its right inlet, which picks channel k at run time (the table `<k-1>-n`, read by `cybuf_getchannel`), and its rows: its creation forms `index~ t`, `index~ t 2` (the float names no channel), a `$0-t` in an abstraction and no name (it reads no table and outputs zeros, as in Pd); a message into its main inlet is refused by its float method, which is not lowered | `externals/extrt/extrt.c`, `externals/build.sh`, `crates/pdlang-codegen/src/lower/unit/ext.rs`, `crates/pdlang-control/src/control/ext.rs`, `ext_q.rs`, `tests/tools/ext_descgen.py`, the suites' generators and rows | 8 built (ELSE `tabreader~`, `tabreader`, `conv.filt~`; cyclone `index~`, `lookup~`, `buffir~`, `wave~`, `cycle~`); none left | pdlang-else `pel_tb_*`: an `#X array` read with and without interpolation, a `$0-t` name in two instances of an abstraction, `-ch` and `k-n` names, `tabreader` driven by floats, the refused shapes, and `pel_tb_pre_*`, a `tabreader~` and a `tabreader` made before their tables (Pd's `no such array` post in the trace); `pel_cf_*`: `conv.filt~` over an `#X array` on a ramp and a sine, the box before its table, no name, a `clear` at a host tick, a 4100-point table (the class reads 4096), a `$0-` name in two instances of an abstraction, a refused `set`; `pel_tb_lib_reader` and `pel_cf_lib_ir` native, wasm32 and thumbv7em; unit tests in `ext_tests.rs`; pdlang-cyclone `p382*`: each built class over an `#X array` filled at load, a moving read and the creation floats (`wave~ t 0.25 0.75`, `buffir~ t 2 5`, `lookup~ t 2 5`), `index~ t 2` reading `t` beside a `1-t`, all five in two instances of an abstraction over a `$0-t`, an `index~` with no name, the refused `set` of `buffir~`, `cycle~` and `lookup~`, `index~`'s refused channel float and main-inlet message, `wave~`'s second outlet and a `lookup~` naming no table of the patch, `p382h_lib_lookup` native, wasm32 and thumbv7em; the generator's self-test case for a symbol-first constructor |
| E-T2 tables control writers write | the entry's words are the table's queue cells (as they are on a 32-bit target; at the `t_word` stride on a 64-bit host); message-time readers and writers (`peek~`) beside vanilla control writers; `PD_MTAB_UNBUILT_READERS` unchanged | `crates/pdlang-control/src/control/plan.rs` (the cells' stride), `crates/pdlang-codegen/src/lower/queue_gen.rs`, `lower/unit/ext.rs`, the suites' rows | cyclone `peek~` (1) and E-T1's classes on written tables (the ELSE `tabreader~` boxes' shape) | a vanilla `array set` / `tabwrite` then an external reader in the same tick; `peek~` writing then vanilla `tabread`; both pd modes |
| E-T3 externals writing at perform time | ext writer units placed in Pd's DSP order against vanilla signal readers and writers of the table (the `pd_dsp_order_tab` rule extended to ext units), an unshown order refused; `pd_bind` / `pd_unbind` of `pd-dsp-stopped` only, a no-op (DSP never stops in a module) | `crates/pdlang-codegen/src/lower/delay.rs`, `lower/eval/tabsig.rs`, `externals/extrt/extrt.c`, `tests/tools/ext_descgen.py`, rows | 3: cyclone `poke~`, `record~`; ELSE `tabwriter~` | writer before and after a vanilla `tabread~` in DSP order; two writers of one table refused; both pd modes |
| E-T4 run-time names | a symbol method argument to an external (`set`, `table`, `channel`, a list starting with a name) from a finite set of the queue's symbol ids, each looked up in the registry; an open set refused; the entry list holds every table such a set reaches | `crates/pdlang-control/src/control/ext_q.rs`, `lower/unit/ext.rs`, `externals/extrt/extrt.c`, rows | Pd `pique` (1); the run-time `set` boxes of E-T1-E-T3's classes; `sigmund~` with `mayer_realfft` and `qsort` ported (1) | a `set` from a `msg` and from a `sel`-chosen symbol; an open set refused; a name with no table at run time (Pd posts, the instance outputs zeros) |
| E-T5 the heap classes | built for ELSE `shaper~`, `wavetable~` and its alias `wt~`: the runtime already serves `malloc` / `calloc` / `free` from the instance heap (extrt.c's header; `ALLOC_FLAGS` in the generator and the library build), so each needed only its vendored file, its manifest lines (`tables`, and for `wavetable~` / `wt~` `multiout` and `ctorflag -mc`) and descriptor, and rows. `shaper~`'s constructor heap is 263,296 bytes (its 65,536-point table and 256 coefficients, `calloc`'d), counted in the box's heap; its thumbv7em link builds. `wavetable~`'s output has one channel per frequency of a list or of `-mc` with no signal into its left inlet: its `multiout` line `unconnected=0 m:list=1 f:-mc=1` refuses both by name; its `set <i> <f>` (one frequency of the list) is a call. `wt2d~` is `wavetable~` with a fifth signal inlet, its table cut into `-n <columns> <rows>` frames its last two inlets crossfade: built with the same lines and no generator change; its `n` message is refused by name (`ExtClass::undefined_arg_refusal`: `wt2d_slices` reads two floats where the class registers `n` with one, so Pd's second is whatever its caller left in the register) | `tests/tools/ext_descgen.py` (the `tables ... ch` line, the `f:` entry), `crates/pdlang-control/src/control/ext.rs`, `ext_q.rs`, the suite's rows | 4 built (ELSE `shaper~`, `wavetable~`, `wt~`, `wt2d~`) | pdlang-else `pel_shp_*`: Chebyshev coefficients with no table, an `#X array` read before and after the box, the flags before the name, a list and `clip` / `dc` at load, a `$0-` name in two instances of an abstraction, a refused `set`; `pel_wt_*`: the frequency and phase arguments, a signal frequency, the four signal inlets with `-n 2` slices, `set 1 330`, a `$0-` name in two instances, `wt~` once, a refused `table` and `-mc 220 330`; `pel_w2d_*`: a 2 x 2 frame table crossfaded by constant and signal inlets, `lin` at load, the phase argument, `set 1 330`, a `$0-` name in two instances, a refused `table`, `-mc 220 330` and `n 2 2`; `pel_shp_lib_tf` and `pel_w2d_lib_xfade` native, wasm32 and thumbv7em; unit tests in `ext_tests.rs` |

Stay refused, each for its own reason: ELSE `buffer` (template internals and resize; the class with the most boxes,
19, whose shape is an `#X array` of its own name, is a candidate for option (c) as a vanilla `array define`, to be
measured), `sfload` (files, codecs, resize), `conv~` (stdio), `tabplayer~` (a bound name and `value_getfloat`),
cyclone `play~` (patch topology), `funbuff` (files, binbuf).

## 4. Open questions

- The 64-bit layout: decided for E-T1, a constant table is a `t_word` copy on a 64-bit host (no queue cells), made by
  the runtime from the module's f32 cells into its object pool at `pdlang_ext_table`. E-T2
  either lays a written table's cells at the `t_word` stride or keeps a mirror the queue writes beside the cells; which
  costs less in the queue's emitted code is not measured, and on a 32-bit target neither is needed. A table a
  `tabwrite~` fills and a message names (Pd's `pique`, docs/DESIGN-extra-bonk-pique.md 5.5 P3) takes a third way, built:
  `pdlang_ext_table_live` keeps the pointer to the table's own cells and `garray_getfloatwords` refreshes the `t_word`
  copy from them at each lookup, so the writer's code does not change and the lookup costs a pass over the table. It
  serves a reader that looks its table up at each message; a class that keeps the words from its creation or its `dsp`
  and reads them at perform time (E-T1's) would see the copy of that lookup, so its written tables stay refused.
- Load order, answered: Pd creates boxes in file order, a sub-patch's and an abstraction's where it stands, and binds
  an `#X array`'s name when it reads that record, so a `new` lookup of a table defined later in the file misses there
  (`tabreader~` and `tabreader` post `no such array` through `buffer.c`'s complaining lookup; `conv.filt~` looks up
  without complaint and posts nothing) and is found at `dsp`, or by `tabreader`'s lookup at each float. The module
  registers each table right before the `new` of the first reader Pd makes after it, or after the last `new`
  (`ExtClass::patch_tables`, `ExtTable::before`), so the runtime's own `buffer.c` misses and posts as Pd does. A
  box's place in Pd's order is its record serial the flattening keeps (`Patch::nesting`); an array's is the number of
  box records before its `#X array` record in the same numbering (`ArrayDecl::serial`, set by the front end's
  `array_decls` over the file with its abstractions inlined), so it falls after every box above it in the file and
  before every box below it, whatever canvas holds it: each array of a graph holding several, a graph beside an empty
  sub-patch, a graph nested in sub-patches or in an abstraction instance. Refused by name: a reader whose constructor
  would find another table than Pd's because the module makes the C external boxes in the patch's box order (a
  sub-patch's after its parent's) while Pd makes a sub-patch's where it stands. Rows: `pel_tb_pre_sig` (a
  `tabreader~` before its table, another after it), `pel_tb_pre_ctl` (`tabreader` before its table, floats at load),
  `pel_cf_pre`, and over several arrays: `pel_tb_ord_two` (two `tabreader~` reading the two arrays of one graph),
  `pel_tb_ord_cf2` (two `conv.filt~` over them), `pel_tb_ord_empty` (an empty `[pd e]` before the graph),
  `pel_tb_ord_pre2` (a reader of the graph's second array before it, one of its first after it), `pel_tb_ord_abs`
  (an abstraction holding a two-array `$0-` graph, twice), `pel_tb_ord_deep` (a two-array graph two canvases deep, a
  reader before it in the enclosing sub-patch); each exact and trace in both pd modes, Pd's post included; the order
  and the refusal are unit tests in `ext_tests.rs`, the arrays' places in `pdtree/arrayplace_tests.rs`.
- Multichannel names: `k-n` names are made by `sprintf` and `gensym` at run time; E-T1 registers the `k-n` tables the
  patch has, and the `0-n` fallback is a second lookup. A row for each.
- A resize cap: every option refuses a resize; whether a cap known at compile time (as DESIGN-extrt-host.md caps a
  heap) is worth it for `sfload`'s shape is open.
- The boxes: the census counts few boxes (19 in ELSE abstractions at most, none in the corpus); the order of the
  steps is by classes admitted. Which of the ELSE `tabreader~` boxes' tables are only constant (E-T1) and which are
  control-written (E-T2) is not measured per box.
