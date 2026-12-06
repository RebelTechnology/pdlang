# DESIGN — Pd externals: the shim, the descriptor, the two seams

Pd modes only (`-fcompat=libpd`,
`-fcompat=pdlang`): hvcc has no such classes and keeps refusing them. A third-party external is pre-existing compiled C that
pdlang LINKS and never emits; pdlang emits the call sites and the host-placed state, the `m_pd.h` shim
is hand-written C, and clang builds the external and the shim. Arbitrary user-supplied externals stay out: only a curated,
generator-processed set with committed descriptors is in scope. `docs/PROPOSAL-EXTERNALS.md` is the earlier sketch; this
document supersedes its sections 3 and 4 where they differ.

**Sources and how every number was made.** pdlang files are cited as `path:line` of this tree; Pd files as `src/<file>.c` /
`extra/<dir>/<file>.c` of Pd 0.56-5 (`f009fd8d`, `sh harness/pd_src.sh`); cyclone is `pd-cyclone` `9bc7fd1`
(`/work/pd-libs/pd-cyclone`, `cyclone_objects/binaries/{audio,control}/*.c`, `shared/`); ELSE is
`pd-else` `ea4610c`.
Measured with the scripts kept with the spike's evidence; each is cited by file name:
`proto/` (`shim.c`, `descgen.c`, `build.sh`, `run_all.sh`, `oracle_lets.sh`, `bob_ser.sh`: the prototype of section 4),
`census_api.py` (the `m_pd.h` calls per source file), `coverage.py` + `rule.py` + `tiers.py` + `census_table.py` (the selection rule of 1.8),
`armbuild.sh`, `gccbuild.sh`, `wasmbuild.sh` (the cross-compile checks), `plan_files_check.sh` (every file the build plan names).
The image's `libpd.a` is a `-ffast-math` build (`docs/TOOLCHAIN.md`); `ar t /opt/libpd/lib/libpd.a` holds `bob~.o bonk~.o
choice.o fiddle~.o loop~.o lrshift~.o pique.o pd~.o sigmund~.o stdout.o`, and `libpd_init` calls their `*_setup` (`nm z_libpd.o`
shows `bob_tilde_setup`, `choice_setup`, `lrshift_tilde_setup`, ... undefined in it). Unknowns are listed in section 7.

## 1. Answers

Each answer: the decision, what it rests on, what stays unknown.

### 1.1 `getbytes` / `resizebytes` / `freebytes` against a host-placed block

**Decision.** An external's memory is served by two host-placed ctx blocks per instance, sized at compile time from the
descriptor: `ext<K>_obj` (the object struct, `class_new`'s `size` argument: `pd_new` returns this block) and `ext<K>_heap` (a
bump-and-free-list arena behind `getbytes` / `getzbytes` / `resizebytes` / `freebytes`). The heap size is
`heap_ctor + heap_msg`, both words of the descriptor:

- `heap_ctor` is what the constructor and the `dsp` method allocate. It is a function of the creation arguments (a pitch
  tracker's window length, a delay line's size), so the descriptor holds it as a **size rule over the creation arguments**
  (`const N`, `arg<i> * c`, `arg<i> * c + d`, a table of the arguments the committed patches use), found by the generator
  (section 2.3), which runs the constructor and `dsp` for several argument vectors and refuses a class whose measured peak is
  not matched by one rule at every probe. pdlang evaluates the rule at compile time on the patch's constant creation
  arguments (they are patch text after `$` expansion). A class whose size depends on a run-time value, or on an argument the
  rule does not cover, is refused with the arguments named (as a size not known at descriptor time is refused).
- `heap_msg` is what message methods may allocate later (`choice`'s `add` grows its template vector with `resizebytes`,
  `extra/choice/choice.c:67-68`; nothing bounds how many `add`s a patch sends). It is a per-class cap written in the
  descriptor by the person who audits the class (default 16 KiB): a compile-time cap where Pd is unbounded. An
  allocation that does not fit is **not served**: the shim posts once per instance (`pdlang: <class> heap full (<n> bytes
  requested), message dropped`) and abandons the method call by `longjmp` to the frame the call site set; the instance state
  stays as the external left it before the failing allocation (`choice_add` allocates first, so a failed `add` changes
  nothing). Listed as a `docs/DESIGN-compat.md` deviation row with a probe (section 3).
- An external that allocates **in `perform`** (`dsp_add`'s routine): the shim serves it from the same heap (a perform-time
  `getbytes` is legal C), but an allocation that does not fit in `perform` returns the call, zeroes the unit's outputs for
  that tick and posts once. The generator runs a short audio probe (zero, noise and a ramp input, 16 ticks) with allocation
  tracing and writes `alloc_in_perform: yes/no` in the descriptor; `yes` is accepted only with a `heap_perform` cap and is a
  second deviation row. None of the five classes of 1.7 allocates in `perform` (`lrshift~`, `avg~`: not at all; `bob~`,
  `peakamp~`, `choice`: only `getbytes` / `resizebytes` in the constructor or a message method).
- `malloc`, `calloc`, `realloc`, `free` called directly by an external are refused (no internal allocation): 7 of the
  201 cyclone classes (1.8).
- The class and symbol tables (`class_new`, `class_addmethod`, `gensym`) live in the ctx too, in one `ext_shim` block per ctx
  (caps of the native and wasm32 library: 32 classes, 64 methods per class, 256 symbols; the Cortex-M library's are in 1.1a).
  `setup` runs once per `pdlang_init`, so a second `pdlang_init` on the same ctx rebuilds them (STATE-ABI: init
  "also RESETS all state", `docs/STATE-ABI.md:66`).

*Rests on.* `docs/STATE-ABI.md:56-66,117-125` (the host allocates the ctx; blocks are addressed through a table stored at
init, so a ctx holds absolute pointers already and is not relocatable after init: an external's pointers are no new
restriction); `docs/DESIGN-memory.md` 2.1 and 6 and `lower/rt.rs:56,120,253,440` (`StateAlloc`: a slot of 256 words or more
gets a block of its own); `docs/DESIGN-block-unit.md` 5 (units' host-placed buffers); the prototype's arena
(`proto/shim.c`: the peak of each class's constructor is in `proto_desc_out.txt`: 80 B `avg~`, 144 B `peakamp~`, 80 B
`lrshift~`, 256 B `bob~`, 80 B `choice`, each including the object struct and the let records). *Unknown:* the heap
peak of `sigmund~`-sized classes (a 4096-point window); `heap_msg` defaults for the 124 admitted cyclone classes (33 of them
allocate: 1.8), set when each is audited.

### 1.1a The shim's pools in the Cortex-M library

The shim's whole state is one static `struct shim` (`S` in `externals/shim/pdshim.c`): 175,248 B with the defaults of the native and
wasm32 libraries, which an OWL2 pedal (144 KiB of patch RAM for the whole patch, of which everything but the shim takes about 30,000 B)
cannot hold. `externals/build.sh arm` builds the shim with smaller pools, set by `-D` (`PDSHIM_HEAP_BYTES`, `PDSHIM_OBJ_BYTES`,
`MAX_METHODS`, `MAX_SYMS`, `SYM_CHARS`, `MAX_SIG`, `CHAIN_WORDS`); the tables of the compiler's own limits (32 classes, 32 instances,
64 inlets and 64 outlets) keep their size. Each value is the measured use of the 56 lowered classes, rounded up with room (the
measurement is a host program that includes `pdshim.c`, runs the `<class>_setup` of all 56 classes in one shim, then creates one
instance of each and runs its `dsp` method). `externals/ext_pool_check.sh` is that measurement as a check: it reads the `-D` values out
of the `arm` case of `externals/build.sh`, prints each pool's measured use against its value, and exits 1 naming a pool the 56 classes
outgrow (the object pool, the symbols and their characters, the methods of one class, the signals and the chain words of one instance;
the heap is an information line, as below), so a class added later cannot silently outgrow a pool. `make -C tests extlib` (`tests/tools/extlib.sh`, the `tests` leg) runs it:

| Pool (arm sizes) | native, wasm32 | arm | The use it holds |
|---|---|---|---|
| `MAX_METHODS`, named methods of one class (16 B each, 32 classes) | 64 | 16 | 7: `onepole~` (`bang`, `float` and the like are slots, not counted) |
| `MAX_SYMS` x 12 B and `SYM_CHARS` | 256, 4,096 | 128, 1,024 | 77 symbols and 542 characters interned by the 56 setups and one instance of each; a patch's run-time `pdlang_ext_send` selectors add a few |
| `MAX_SIG` signal records of one instance (48 B, 32 instances) | 16 | 8 | 7: `svf~` and `scale~` (their signal lets) |
| `CHAIN_WORDS` of one instance's perform chain (4 B, 32 instances) | 160 | 24 | 11 words: `svf~` and `scale~`; a longer chain is refused with `pdlang: dsp chain full` |
| `PDSHIM_OBJ_BYTES`, the object structs | 16,384 | 6,144 | the largest `size` of a lowered class is 176 B (`bob~`) x the 32 instances a patch holds = 5,632 B; one instance of each of the 56 classes is 4,320 B (`midiflush`, 2,104 B, and `click~`, 1,104 B, are not lowered) |
| `PDSHIM_HEAP_BYTES`, the heap | 65,536 | 36,864 | `choice` is `heap_ctor` 16 + `heap_msg` 16,384 = 16,400 B, `scale` 32 + 16 = 48 B, every other class 0 (`externals/descriptors/*.desc`): two `choice` boxes and 30 `scale` boxes take 34,240 B |

With these `S` is 77,456 B on arm (`arm-none-eabi-nm -S` of `pdshim.o`; `make -C tests extlib` fails at 100,000 B), 39 KB less than the
pedal's remaining 117,000 B allow. A patch whose externals need more heap than the arm library holds (three `choice` boxes: 49,200 B)
is not refused at compile time: `pdlang_ext_set_heap` gives it the whole heap, posts once `pdlang: the patch's externals need <n>
bytes of heap, the library holds <m>` and counts it in `pdlang_ext_failed()`, and a `choice` that then runs out of heap drops its
message as in 1.1. The tables of the native and wasm32 libraries and these pools hold the same gated rows: `cyclone-ext`'s and
the compliance suite's `tests/cases/externals.mk` rows give the same results with the arm values as the defaults of a native build.

The arm shim formats its posts with its own formatter (`pdshim_vformat`, compiled with `-DPDSHIM_NO_STDIO`) in place of
`vsnprintf`, so the library references no libc stdio, heap or syscall; native and wasm32 keep `vsnprintf`, whose lines are gated
against libpd. The formatter does what a post needs: `%d %i %u %x %X %c %s %%`, the `l` and `z` length modifiers, a width, the `-` and `0`
flags, a precision, and `%f %e %g` of a double converted exactly (glibc's digits, `inf` and `nan` as glibc prints them), up to a
precision of 40; `externals/test_pdshim_fmt.c` compares it with `vsnprintf` on every format the shim and the classes use, on integers,
strings and the whole range of doubles. `externals/build.sh arm` also compiles the shim with `-Werror`: GCC's warning that
`va_arg(ap, t_atomtype)` names a type the default argument promotions change belongs to no `-W` option, and the object it
writes aborts at run time.

### 1.2 The control seam: the queue calls a method, an outlet injects back

**Decision.** One new statement and one new target kind; **no change to the unrolling, no raised cap, no injection buffer
for the method path.** Exact change in 2.6. In short:

- `QStmt::ExtCall { inst, method, args }`: the queue calls the shim, which finds the method of the class's table (`bang`,
  `float`, `list`, `symbol`, `anything` or a named one) and calls it. The method is **resolved at compile time**: the
  simulator knows the message shape (`QAtom`s) and the class's method list, and applies Pd's own default rules
  (`src/m_class.c:298-390`: `pd_defaultbang`, `pd_defaultfloat`, `pd_defaultsymbol`, `pd_defaultlist`, `pd_defaultanything`) to
  pick the method, so the run-time call carries a method index, not a selector.
- `outlet_float` / `outlet_bang` / `outlet_list` / `outlet_symbol` / `outlet_anything` inside the method call the pdlang-emitted
  dispatcher through a callback table the init code writes into the ext block. The dispatcher runs the downstream of that
  outlet **at once, depth first**, as Pd's `outlet_float` does (`src/m_obj.c:601-610`): it is a `QStmt::Call` of a shared
  procedure `QProc` that the simulator built for `(instance, outlet, message shape)` with the message's floats as parameters
  (the existing mechanism of `QProc`, `queue.rs:279-287`, `queue_gen.rs:54-100`). So the order of everything an external
  emits is the order of its `outlet_*` calls and each emission's downstream is complete before the next, exactly as in Pd, with
  no buffer and therefore no overflow to report in this path.
- What cannot be static is **which** outlet and **which shape** fire; the descriptor declares the shapes each outlet may emit
  (`out 0 float`, `out 0 list 3`, `out 1 bang`), the simulator builds one procedure per declared shape, and the dispatcher is a
  `switch` over `(instance, outlet, shape)`. An emission whose shape is not declared is dropped with one post per instance
  (`pdlang: <class> outlet <n> emitted an undeclared shape`): a deviation row. The five classes of 1.7 emit floats only
  (`avg~`, `peakamp~`, `choice`: `outlet_float`; `lrshift~`, `bob~`: signal outlets).
- **Re-entrancy is refused at build time**, not run: if the downstream procedure of an outlet reaches a `QStmt::ExtCall` of the
  same instance (a feedback loop through the external), the simulator refuses it by name. Pd would recurse until its own stack
  limit (`stackcount_add`, `src/m_obj.c:604`); pdlang's unrolling cannot. Loops through other objects are refused by the
  existing `MAX_DEPTH` / queue-size checks (`qsim.rs:1229-1231`).
- Time order inside a tick needs nothing new: a method call runs at the dispatch's own timestamp `ts` like every body.

*Why not the host-message path* (an external as a "host": `QStmt::HostSend` out, `pdlang_send` back): it needs no new
statement, but the messages come back as queue nodes delivered FIFO after the current dispatch, not depth first, so a chain
through two externals reorders against Pd; host targets carry at most four floats and a bang (`queue.rs:174-177`, the
`plain_host` shape); and every outlet would add a hashed name to `pdlang_param_info`. Rejected; kept as the fallback if the
`ExtCall` arm cannot be made to pass the analyses of 2.6.

*Rests on.* `crates/pdlang-control/src/control/queue.rs:163-277` (`QStmt`), `:279-319` (`QProc`, `QTarget`),
`qsim.rs:1221-1250` (`send_inner`: the per-class `is_*_box` branches, the `MAX_DEPTH` check, the run-time symbol refusal that an
external does not pass through `takes_sym_id`), `queue_gen.rs:2106-2116` (a `Call` is an LLVM call of `pdlang_q_p<j>`),
`build_queue::bq_passes`: pass 0 (fully unrolled) runs before pass 1 (memo) and every analysis reads
pass 0, so **the `ExtCall` arm and the ext-out procedures must be visible to pass 0's analyses** (a busy-key, a cell
reachability, `MAX_QUEUE_STMTS` / `MAX_QUEUE_FLAT_STMTS` counting): DE5's first step reads `build_queue.rs` `bq_passes` and the
nine files `git grep -ln 'QStmt::StoreAt\|QE::CellAt' crates` names, and adds the arm to each. *Unknown:* whether an analysis
that walks only `QTarget::body` (not `procs`) under-counts the ext-out procedures; found out by DE5's first test, a patch
whose external's downstream holds a `[delay]`.

### 1.3 The shim: the `m_pd.h` census

The shim implements the functions Pd's own `m_pd.h` (unmodified, vendored; `struct _signal`, `t_atom`, `t_object` layouts are
therefore Pd's) declares. Census of what the candidates call (`census_api.py` over each source; `census_table.py` for the
cyclone files; counts are source FILES that call the function, `class_new` = one per class file):

| Function | 1.7's five | 109 admitted cyclone files | Behaviour |
|---|---|---|---|
| `class_new`, `gensym`, `pd_new`, `outlet_new` | 5 | 109 | real: class and symbol tables, struct allocation, let records |
| `class_addmethod` | 5 | 82 | real: method table with Pd's arg-type list (`A_FLOAT`, `A_DEFFLOAT`, `A_SYMBOL`, `A_DEFSYM`, `A_GIMME`, `A_CANT`) |
| `dsp_add` | 4 | 47 | real: records `(routine, args)`; `perform` walks the chain |
| `outlet_float` | 3 | 56 | real: the callback of 1.2 |
| `class_addbang`, `class_doaddfloat` (`class_addfloat`), `class_addlist`, `class_addsymbol`, `class_addanything` | 2 / 0 / 1 / 0 / 0 | 51 / 66 / 29 / 13 / 15 | real: the five default-method slots |
| `inlet_new` / `floatinlet_new` / `symbolinlet_new` / `signalinlet_new` / `inlet_free` | 2 / 0 / 0 / 0 / 0 | 46 / 18 / 0 / 0 / 14 | real: let records (kind, message selector the inlet forwards) |
| `outlet_bang` / `outlet_list` / `outlet_symbol` / `outlet_anything` / `outlet_free` | 0 | 14 / 20 / 8 / 6 / 7 | real (symbol and anything shapes: a later DE10.. batch, 1.2) |
| `class_domainsignalin` (`CLASS_MAINSIGNALIN`), `nullfn` (the `"signal"` method) | 2 / 2 | 13 / 34 | real: the main inlet is a signal inlet (`src/m_class.c:632-640`, `:836-841`) |
| `getbytes`, `resizebytes`, `freebytes` | 1 | 27, 13, 30 | real: the arena of 1.1 |
| `atom_getfloat`, `atom_getfloatarg`, `atom_getsymbol`, `atom_getsymbolarg`, `atom_getintarg` | 0, 1, 0, 0, 0 | 5, 28, 2, 16, 1 | real, a few lines each |
| `post`, `pd_error`, `bug` | 2, 0, 0 | 6, 41, 1 | real: formatted by `vsnprintf` into the print hook (1.6 and section 3) |
| `sys_getsr`, `sys_getblksize` | 1, 0 | 9, 2 | real: the sample rate `pdlang_init` was given, 64 |
| `clock_new`, `clock_delay`, `clock_free` | 1 | 8 | real: the queue (2.7) |
| `clock_unset`, `clock_getlogicaltime`, `clock_gettimesince` | 0 | 2, 3, 1 | real: logical time only |
| `signal_setmultiout` | 1 | 1 | real, one channel only (a call with `nchans != 1` is a generator refusal) |
| `pd_float`, `pd_free`, `pd_error` self-sends | 0 | 24, 3, 41 | real when the target is a shim object, which is the only kind an external can reach |
| `class_sethelpsymbol`, `class_setsavefn`, `class_setpropertiesfn`, `canvas_getcurrent`, `canvas_update_dsp`, `canvas_dirty` | 0 | 13, ... | stubs (no-ops; `canvas_getcurrent` returns a dummy) |
| data: `s_float`, `s_signal`, `s_`, `s_list`, `s_bang`, `s_anything`, `s_symbol`, `pd_compatibilitylevel` (56) | 2, 1, 0, 0, 0, 0, 0, 1 | 50, 42, 13, 19, 13, 11, 2, 0 | real; `gensym("signal")` must return `&s_signal` (the prototype failed until it did) |

72 function and data names in all (`rule.py`'s `SHIM`), plus `pd_compatibilitylevel`. **Behaviours that need real code, the
rest being stubs:** `clock_*` (a queue node per clock), symbol interning (a table in the ctx), atom lists (`t_atom` as Pd's
header declares it), `post` / `pd_error` (printf into the print hook), the creation-argument marshalling of `pd_typedmess`
(`src/m_class.c:1001-1198`, up to `MAXPDARG` 5 typed arguments; the shim ports that switch, the licence allows it). **Refused
with a diagnostic** (each a category of 1.8, none a stub): the GUI (`sys_vgui`, `glist_*`, `class_setwidget`, `gfxstub_*`), files
(`canvas_open`, `open_via_path`, `sys_fopen`, `binbuf_read` / `write`, `fopen`), threads (`pthread_*`), named state (`pd_bind` /
`pd_unbind` / `pd_findbyclass` / `garray_*`), pointers (`class_addpointer`, `outlet_pointer`), patch-topology reads
(`linetraverser_*`, `obj_findsignalscalar`), the wall clock (`sys_getrealtime`, `time`), `malloc`, stdio. *Unknown:* the size of
the production shim: the prototype's `proto/shim.c` is 270 lines (235 of code) for the five classes' lets, methods, arena, atoms,
`dsp_add` chain and a clock list; the estimate for the full set (the `pd_typedmess` port, the default-method rules, the symbol
pool, the callback table, `setjmp` frames, `t_signal` building) is 900-1200 lines of C (an estimate, not measured).

### 1.4 The descriptor generator

**Decision.** The generator is the **runtime shim built in a logging mode**, driven by a small host program, plus the real
libpd as a cross-check. It runs once at integration time on a dev host; pdlang never runs C at compile time and the
descriptors are committed (`externals/descriptors/<class>.desc`, text).

1. Compile the external's source and `shim.c` with the host `cc` against Pd's own `m_pd.h` (the prototype does exactly this:
   `proto/build.sh`).
2. Run `<class>_setup()`, then the class's constructor with each creation-argument vector the manifest lists, through the same
   marshalling the runtime uses. The shim logs every `class_new` (name, `size`, flags, argument types), `class_addmethod` /
   `class_add*` (selector, argument types), `class_domainsignalin`, `inlet_new` / `floatinlet_new` / `signalinlet_new` (kind and
   forwarded selector), `outlet_new` (the type hint symbol, `&s_signal` or other), `clock_new` (count), and `getbytes` /
   `resizebytes` (sizes, peak). The output of one run is the transcript below; `proto_desc_out.txt` holds the five.
3. Optionally run a short audio probe (`dsp`, 16 ticks of zero, noise and ramp, `perform` each) with allocation tracing, for
   `alloc_in_perform` and for a perform-time outlet call (`outlet_*` in `perform` sets `emits_from_perform`).
4. **Cross-check against vanilla Pd**: the same classes are created by real libpd (`harness/forms/pd_classes.c` extended with
   the external's `*_setup`, `proto/oracle_lets.sh`) and the inlet and outlet kinds are compared (`obj_issignalinlet`,
   `obj_issignaloutlet`, `obj_ninlets`, `obj_noutlets`: `src/m_obj.c:879-921`). Any difference refuses the descriptor.

The descriptor is

```
class              avg~
setup              avg_tilde_setup
library            cyclone 9bc7fd1  cyclone_objects/binaries/audio/avg.c  sha256 <hex>  licence BSD-3
pd                 0.56-5 f009fd8d  shim 1
creation           (none)                  # argument types as class_new lists them: A_DEFFLOAT ...
inlets             s                       # one token per let, inlet 0 first: s signal, c control; c:<selector> names
                                           #   the message the let forwards (peakamp~: `s c:ft1`)
outlets            c:float                 # s signal, c:<type symbol> control (`c:float`; `c:anything` for outlet_new(o, 0))
methods            bang signal dsp(!)      # the fixed slots set, then the table as registered; ! = A_CANT, (none) if empty
size               64                      # class_new's size argument
heap_ctor          const 0                 # a size rule (const N / argI * c [+ d]) over the heap peak of constructor + dsp
heap_msg           0                       # the audited message-time cap (choice: 16384)
clocks             0
alloc_in_perform   no
emits_from_perform no
variadic           none                    # or: outlets = arg0 + 1 ; or: table [args] in <lets> out <lets> ; ...
inlet_scalars      1=arg0:0                # optional: the value a signal inlet starts at (below); absent when none gets one
sends              bang=0:1,1:1 clear=none # optional, last: the most messages each method sends from each outlet (below); control classes only
```

One `key value` pair per line, the key padded to 19 columns; the file has no comments (the `#` text above is this document's).

**`inlet_scalars`** (optional). A constructor can give a signal inlet its first scalar value with `pd_float((t_pd *)x->x_inlet, f)`
(`maximum~ 5` compares with 5 until a signal or a float arrives: Pd reads an unconnected signal inlet as the constant signal of
its scalar, `obj_findsignalscalar`, `src/m_obj.c` at f009fd8d lines 126-131 and 929-946). The shim keeps the last float a signal
inlet received (its description prints `inlet_scalar <inlet> <value>`, for the generator and the host driver only; at run time
nothing reads it), and the generator derives the line by running the constructor with no arguments, with two argument vectors
that differ at every position, with each prefix of the first, and with one argument held at values below 1. An entry is
`<inlet>=arg<i>:<default>`: the inlet's scalar is creation argument `i` (the default is its value when the argument is absent: 0 for
`maximum~`, but 1 and 24 for `degrade~`'s ratio and bit depth); `:min<m>` after it is a lower bound the constructor applies
(`downsamp~` keeps its factor at 1 or more); `<inlet>=const:<value>` is a value the arguments do not change. A value the runs do not
explain (the argument times two, a clamp from above) refuses the class, so a recorded line is a measured one. `control/ext.rs`
validates it: the inlet must be a signal inlet of the class and listed once, the argument must be a float the creation types list (any
position for an `A_GIMME` constructor), the numbers finite.

**`sends`** (optional; written for every class with no signal let and a fixed let shape). The control seam (2.6) runs each of a class's
arms at most once per call, so a class whose call sends more than one message cannot be lowered until the descriptor says how many.
The line holds one entry per method, in the order of `methods`: `<selector>=<outlet>:<count>[,<outlet>:<count>...]`, the most messages
one call of the method sends from each outlet that sends any, or `<selector>=none` for a method that sends nothing (`accum`'s `ft1`);
a class that sends one message per outlet per call keeps the key too, so that a reader never infers. A count is a positive integer or
`unbounded` where it depends on the state the object holds (`flush`'s `bang` ends every note held, and a pitch's count is a byte). The
bound a lowering reads is, for each method, its outlets' counts added (an upper bound for a method that sends from one outlet or the
other on each call, `split`), the largest over the methods, with no bound where a count is unbounded. The generator measures it: for
each method, on a fresh instance after a state-building sequence (a value written to every inlet but the first, then a stream of floats
to the first, and the same with no value written), it sends a bang twice, floats on both sides of any stored value, a list of three
floats, a longer one and an empty one, and a named method's own arguments (a method an inlet forwards, `c:ft1`, through that inlet),
and takes the largest number of `emit` lines of each outlet; a count that grows when the state-building sequence runs four times or
with the length of a list is `unbounded`, and a float to an inlet that is not a method's that sends is refused (the line has no word
for it). Each count above one is read against the class's own `outlet_*` calls (the tests and the task report cite them), and a
measured count that disagrees with the source is a finding. `control/ext.rs` validates the line: a selector must be one of `methods`
and listed once, every method must be listed, an outlet must be a control outlet of the class and listed once for its method, a count
a positive integer or `unbounded`; `ExtClass::messages_per_call` returns the bound (`None` for unbounded, and for a descriptor without
the line, which a caller must also refuse). `harness/ext_census.py` derives `docs/EXTERNALS.md`'s "Messages per call" column from the
same line.

`library` names the vendored file's upstream path, commit and sha256 (`externals/PROVENANCE` holds the same); a class the
generator describes from a user's file (`--class --setup --src`) reads `library byo <file> sha256 <hex> licence unknown`.

**Variadic externals** (the let shape depends on creation arguments): the manifest lists the argument vectors to probe, the
generator records the shape at each and fits, per let direction whose count varies, one of `arg<i> + c` or `count(args) + c`
(`variadic outlets = arg0 + 1`; items are joined by ` ; `); if no form fits at every probe, the descriptor holds the
measured **table**, one `[args] in <inlet tokens> out <outlet tokens>` row per probed vector, and pdlang refuses a patch
whose creation arguments are not a table row ("creation arguments (N) are not covered by the descriptor of `<class>`").
The `inlets` / `outlets` lines hold the shape at the first vector. None of the five is variadic;
cyclone's variadic classes (`pak`, `unpack`-like, `funnel`) are the first users, in DE9.

**Cross-check and refusal on mismatch** (proposal section 4, item 5), at four places: (a) the generator's libpd comparison
(above); (b) **link time**: pdlang emits an undefined reference to `<setup>` and to the shim's entry points, so a missing symbol
is a link error naming it, and the object carries a shim ABI version cell the shim checks at init; (c) **init time**: the
object's init code passes the let shape it compiled against (the descriptor's, constant) to `pdlang_ext_new`, which compares it
with the lets the constructor actually created; a difference makes `pdlang_ext_new` return failure, the instance inert (its
outputs zero, its methods no-ops) with one post, and sets the ext failure cell a test reads (`pdlang_init` returns void,
`docs/STATE-ABI.md:14`, so the failure cannot be its return value); (d) the leg's negative probe, a tampered descriptor, which
must fail. (b) and (c) are the memory-safety guard: a wrong let kind never reaches a `perform`.

### 1.5 Targets: where the C is compiled and linked

**Decision.** pdlang emits only its own object through `TargetMachine` (AGENTS.md section 3: unchanged). The external's C and the
shim are compiled by clang for the target as **non-DSP, non-emitted pieces** into one static library per
target, `externals/build.sh <target> <outdir>` (a new script modelled on `examples/host-c/build.sh:41-60`), and the host links
that library with the patch object, as it already links its own C. `-emit-header` gains an `externals` section naming the
setup symbols and the library the object needs.

| Target | Compiler (all in the image) | Libc | Measured |
|---|---|---|---|
| native | `/opt/llvm/bin/clang` (the image's) | glibc | the prototype builds with the host `cc` (gcc 7) too |
| wasm32 | wasi-sdk 34 `clang --target=wasm32-wasip1 --sysroot=/opt/wasi-sdk/share/wasi-sysroot` | wasi-libc | `wasmbuild.sh`: all five compile; undefined besides Pd's API: `log` (choice) and wasm's own `__indirect_function_table`, `__stack_pointer` |
| thumbv7em | `/opt/llvm/bin/clang --target=thumbv7em-none-eabihf -mcpu=cortex-m4 -mfpu=fpv4-sp-d16 -mfloat-abi=hard -Os -isystem /opt/arm-gnu/arm-none-eabi/include`; the OWL toolchain's `arm-none-eabi-gcc` builds the same sources too | newlib | `armbuild.sh`, `gccbuild.sh` |

thumbv7em, `-Os`, `.text + .data` bytes (clang / gcc): `lrshift~` 494 / 410, `avg~` 400 / 340, `peakamp~` 796 / 622, `choice`
1173 / 929, `bob~` 2238 / 2096. The undefined symbols besides Pd's API (`arm_compile_out.txt`): `lrshift~` `__aeabi_memclr4`; `avg~`
none; `peakamp~` `__aeabi_d2f / dmul / f2d`; `choice` the same plus `log`, `sqrt`; `bob~` soft-double helpers (`__aeabi_dadd` ...):
Cortex-M4's FPU is single precision and `bob~` computes in `double` (`extra/bob~/bob~.c:9`), so it links and is slow there. A
class that calls files, threads or `malloc` does not link on the device; the rule of 1.8 refuses them for every target, so one
admitted set serves all three. The libm the external links (`log`, `sqrt`, `cos` ...) is the target's libm, not pdlang's
`-fmath=host` hooks (those apply to emitted code only): the OWL link needs newlib's libm, an open flash-size question
(section 7, U6). Of the eight Pd `extra/` externals, `bonk~` (files: `canvas_open`, `fopen`), `pd~` (processes, `binbuf`) and `pique`
(a table: `garray_*`, `pd_findbyclass`) do not cross-compile to run on the device; `sigmund~`, `fiddle~`, `loop~` compile
(`armbuild.sh`); `loop~` needs nothing further, `sigmund~` needs `mayer_realfft` and a table (`garray_*`), `fiddle~` needs `pd_fft` (Pd's own
`d_fft.c`, which the shim would have to provide).

### 1.6 The oracle: libpd with the real external, and the leg

**Decision.** The oracle is libpd running the real external, in `-fcompat=libpd` and `-fcompat=pdlang`; hvcc mode keeps its
refusal and has no row. The built-in classes' rows (`lrshift~` `p251`, `bob~` `p252`, `choice` `p259`) are the compliance
suite's `tests/cases/externals.mk`: every row `exact` (bit for bit) with a line-exact trace in both pd modes, against the
suite's libpd oracle (`tests/oracle/`), the compiled patch linked with the shim and the class's C by `tests/tools/render.sh`.
A class compiled from a descriptor loaded with `--ext-path` and carried by libpd (`loop~`) is a row family of the suite
too, `tests/cases/extpath.mk`, held to the same `exact` and line-exact trace (each patch's `EXT_PATH` argument gives the
descriptor folder, `tests/README.md`). An externals library's rows (`cyclone-ext`), whose classes libpd lacks, are a
family of the same suite kept in the library's repository (`tests/README.md` "Running another repository's rows"): its
probes of control and signal behaviour (`tests/pd`), its signal probes (`tests/signal`) and its library patches
(`tests/lib`), each `exact` and `trace` in both pd modes against vanilla Pd running the real external, a check below
that a line of the family's `deviations.tsv`.

How libpd gets the real external: three of the five (`lrshift~`, `bob~`, `choice`) are **already in the image's libpd**
(`libpd_init` runs their `*_setup`), so their oracle needs nothing. For a cyclone class (`avg~`, `peakamp~`, and every cyclone
class of 1.8) the suite's linked-C oracle (`tests/oracle/libpd_c.c`, a row's `ORACLE_C` argument) is built with the class's C
compiled against the image's `m_pd.h` and its `*_setup` called after `libpd_init`, while libpd's start-up print hook still
drops every post (a class's setup-time posts belong to loading the class, and pdlang runs no setup). The pdlang side of a
row is linked by `tests/tools/render.sh` with `externals/shim/pdshim.c` and the same C for each `<class>_setup` the
compiled object imports. The
prototype did the same on `harness/forms/pd_classes.c` (`proto/oracle_lets.sh`): `avg~`, `peakamp~` created by libpd with the
cyclone objects linked, the lets read through `obj_issignalinlet`, identical to the shim's (4.1).

The expected margin: the external's C is the same in both sides; pdlang's build compiles it without fast-math, libpd's copy
of the extras is compiled `-ffast-math`. `proto/bob_ser.sh` compiles `bob~`'s C both ways and runs it through the shim over 25 600
samples of sine plus noise: **inf dB** (bit-equal, host gcc 7, x86_64). So the bar is expected to hold with room for the
`-ffast-math` classes. Measured against the image's `libpd.a` build of `lrshift~` (12 rows, shifts 0, 1, 16, 63, 64, 100, -5,
-64, no argument, a chain of two, a host message and a sub-patch, over `phasor~`, `osc~` and `noise~`): **inf dB** with the
print trace line-exact in both pd modes. Not measured against the image's `bob~`, nor for `choice`'s `log` / `sqrt`.

**A `clock_delay`-based external is judged like any other: by its outputs in logical time.** Pd's clocks run on the logical
clock, not the wall clock (`src/m_sched.c:147-160`; `sched_tick` runs every clock with `settime < next_sys_time` before the DSP
tick, `:365-388`), so `peakamp~`'s `clock_delay(x_clock, 0)` from `perform` fires at the next tick start in libpd, deterministically.
pdlang schedules it the same way (2.7), and the oracle compares its float output and its downstream `print` lines. An external
that reads the wall clock (`sys_getrealtime`, `time`, `clock_gettime`) has no deterministic oracle and is refused (1.8). The
deviation row for tick-start host messages already exists: `docs/DESIGN-compat.md`, row `sample-clock`, the sentence "Block
units: a patch with a block unit delivers host messages at the start of the next 64-sample tick, as libpd mode does"; the
externals' rows are in section 3.

### 1.7 The first five externals

| External | Source (licence) | Lets in -> out | Kind | Why | thumbv7em `-Os` |
|---|---|---|---|---|---|
| **`lrshift~`** | `extra/lrshift~/lrshift~.c`, 80 lines (Pd, BSD) | `s` -> `s` | signal-only | the smallest signal external: one creation float, `CLASS_MAINSIGNALIN`, `dsp_add`, no state, no method; calls `signal_setmultiout` with one channel; already in libpd | 494 B |
| **`bob~`** | `extra/bob~/bob~.c`, 258 lines (Pd, BSD, "BSD license" in the file) | `sss` -> `s` | signal lets, five message methods (`saturation`, `oversample`, `clear`, `print`, `error`) | a real stateful filter: three signal inlets by `inlet_new`, `double` Runge-Kutta, `pd_compatibilitylevel`, `post`; shows methods on a signal object; already in libpd | 2238 B (soft double) |
| **`choice`** | `extra/choice/choice.c`, 128 lines (Pd, MSP's permission notice, retained in the file) | `c` -> `c:float` | control-only | `A_GIMME` method (`add`), `list` method, `resizebytes` in a message method (the heap-cap case), `post` in `print`, `log` / `sqrt`; already in libpd | 1173 B |
| **`avg~`** | cyclone `.../audio/avg.c`, 64 lines (BSD-3) | `s` -> `c:float` | MIXED, minimal | a signal inlet by the `"signal"` method and a control outlet fired by `bang`: the smallest mixed object; no allocation, no clock | 400 B |
| **`peakamp~`** | cyclone `.../audio/peakamp.c`, 109 lines (BSD-3) | `sc` -> `c:float` | MIXED with a clock | `inlet_new(&s_float, "ft1")` a named control inlet, `sys_getsr()` in the constructor, `clock_delay(x_clock, 0)` from `perform`, `bang`; the clock case | 796 B |

Coverage:

| | signal-only | control-only | mixed | native | wasm32 | thumbv7em | in libpd already | needs a clock | allocates |
|---|---|---|---|---|---|---|---|---|---|
| `lrshift~` | yes | | | built | built | built, 494 B | yes | | |
| `bob~` | (yes, + methods) | | | built, run in the shim | built | built, soft double | yes | | ctor |
| `choice` | | yes | | built, run in the shim | built (`log`) | built (`log`, `sqrt`) | yes | | message |
| `avg~` | | | yes | built, run in the shim | built | built, 400 B | no (cyclone) | | |
| `peakamp~` | | | yes | built, run in the shim | built | built | no (cyclone) | yes | ctor |

"built" = compiled for the target by `armbuild.sh` / `wasmbuild.sh` / the host `cc`; "run in the shim" = executed through the
prototype's `descgen` (4.1). All five cross-compile to thumbv7em, so the device path can be proven on any; the plan proves it on
`avg~` (smallest, no libm) and lists `bob~` and `choice` as needing the soft-double and libm link. Every oracle is
deterministic: no GUI, no files, no threads, no wall-clock reads; `peakamp~`'s clock is logical. Rejected for these five: `bonk~`
(files, `canvas_open`; `clock_gettimesince`), `pd~` (a subprocess), `pique` (`garray_*`), `sigmund~` / `fiddle~` (1938 / 1838
lines, `mayer_realfft`, `pd_fft`, `garray`; candidates for a later cyclone-style batch), `loop~` (signal-only, 169 lines,
adds nothing `lrshift~` + `bob~` do not).

### 1.8 The target library, the rule, the counts

**Library: cyclone.** One licence for the whole library (`pd-cyclone/LICENSE.txt`, standard improved BSD, copyright notices kept
in each file); 192 class source files in `cyclone_objects/binaries/{audio,control}` and 11 shared C files; 6 files use
`CLASS_MULTICHANNEL`. ELSE: 373 class source files in `Source/{Audio,Control}`, **190** of them `CLASS_MULTICHANNEL`, 28 GUI, mixed
licences (the repository holds BSD, CC, FFTEASE, GNU, LGPL, MIT and WTFPL texts; the sources name GPL, BSD, MIT), so a
whole-library import needs a licence decision that cyclone does not. ELSE stays the follow-on library (its mono-capable classes
admit through the same rule).

**Selection rule** (driven by the generator's coverage; each step a command):

1. Population: the compiled cyclone classes the 2026-11-12 inventory records as unknown to pdlang.
   `awk -F'\t' '$1=="cyclone" && $3=="compiled" && $4=="" && $5 ~ /^unknown/' library-objects.tsv | wc -l` -> **201** (of 232
   compiled non-vanilla names; 28 are hvcc-lowered already, 3 refused; vanilla-named classes are not in scope).
2. For each class, its source file and the closure of the `shared/` C files it links. `python3 -I coverage.py $PD
   $CYCLONE $OUT` compiles the 192 files with the host `cc` against Pd's `m_pd.h` (191 compile; `scope_dialog.c` is a Tcl
   string) and the 11 shared files, and takes `nm -u` of each object: the Pd API it calls plus libc / libm.
3. A class is **admitted** if none of its undefined symbols is in a refusal category and every Pd API symbol is in the shim set
   (72 names, `rule.py`'s `SHIM`); otherwise it is refused with its first cause. `python3 -I rule.py library-objects.tsv
   cov_cyclone_files.tsv $CYCLONE --list` prints the per-class result.

Result (`rule_cyclone_out.txt`):

| Outcome | Classes (of 201) | Cause (symbols) |
|---|---|---|
| **admitted** | **124** (in 109 source files) | the shim set |
| refused: GUI | 22 | `sys_vgui`, `sys_gui`, `gfxstub_*`, `glist_*`, `class_setwidget`, `sys_hostfontsize` |
| refused: patch topology | 12 | `linetraverser_*`, `obj_nexttraverseoutlet`, `obj_findsignalscalar`, `canvas_setcurrent` |
| refused: proxy inlets | 11 | `class_addpointer` (the `bondo`, `buddy`, `gate`, `switch` proxy-inlet pattern, `Append`, `wave~`) |
| refused: named state | 9 | `pd_bind`, `pd_unbind`, `pd_findbyclass`, `garray_*`, `pd_pushsym` |
| refused: stdio / os | 7 | `stderr`, `fprintf`, `time`, `rand`, `sys_getrealtime` |
| refused: heap | 7 | `malloc`, `calloc`, `realloc`, `free` |
| refused: text / binbuf | 2 | `binbuf_*`, `atom_string` |
| not mapped to a file | 7 | `!-`, `!-~`, `!/`, `!/~`, `%~`, `+=~` (aliases made in `cyclone_lib.c`) and `cyclone` (the library class) |

124 + 22 + 12 + 11 + 9 + 7 + 7 + 2 + 7 = 201. Among the admitted: control 75, mixed (a `dsp_add` and a control outlet call) 33,
signal 16; 8 use a clock; 33 allocate (`getbytes` / `resizebytes`). The count is a function of the shim set, so the rule is
**driven by coverage**: `python3 -I tiers.py ...` gives the tiers (`tiers_out.txt`): the 25 API names the five classes of 1.7
need admit **14** classes; the message surface (50 names: all `outlet_*`, `floatinlet_new`, `class_add*`, `atom_*`, `pd_error`)
**76**; the full set (72 names) **124**. DE9 and the batches add the shim functions in that order and re-run the rule.
Refused classes get a diagnostic naming the category and the first symbol, and are listed in `docs/EXTERNALS.md` (new, DE9).
Not an estimate: each number above is the output of the command beside it; they depend on the inventory's file and the two
checkouts' commits named at the top. Two caveats (section 7): the rule is static (a class the generator then cannot describe,
e.g. a variadic with no fit, leaves the admitted set at DE9), and "admitted" means *can be described and linked*, not that its
output has been compared with libpd: that is each batch's own probes.

## 2. Mechanism

### 2.1 The pieces

```
 patch (.pd) ──► pdlang (Rust, emits IR) ──► patch.o  ── calls ──►  <setup>(), pdlang_ext_new / _dsp / _call ...
                     ▲                                                     │ undefined symbols, resolved at link
 externals/descriptors/<class>.desc  (committed, generated once)            ▼
                                                  externals/lib<target>.a = shim.c + the external's C (clang, per target)
```

pdlang's output for a patch with an external: the **descriptor-driven let shape** in the node tables, a **unit** (signal lets)
or **queue statements** (control lets), one `ext<K>_*` state group per instance, and an init sequence. It emits no C and no
function-pointer table of its own units.

### 2.2 The shim

`externals/shim/pdshim.c` (new, hand-written, one file) implements `m_pd.h`'s declared API (1.3) against a `struct ext_shim`
in the ctx: classes, symbols, the instance list, the callback table, the frame stack. Its entry points, called from the
emitted IR (all `pdlang_ext_*`, prefixed with `--symbol-prefix`): `ext_setup_done`, `ext_new(inst, class, argc, atoms,
expected_lets)`, `ext_dsp(inst, sig[])`, `ext_perform(inst)`, `ext_call(inst, method, argc, atoms)`, `ext_clock_fire(inst, c)`.
It holds a **current-ctx pointer** (Pd's API has no ctx argument; libpd without `PDINSTANCE` has the same global), set by each
entry; two threads must not run two ctxs of a patch with externals at once (section 3). A `frame` (the call site's `base`, the
dispatch `ts`, a `jmp_buf`, the mode `METHOD` / `PERFORM` / `INIT`) is pushed by `ext_call` / `ext_perform` and popped on
return, depth at most the instance count plus one (re-entrancy is refused at build time, 1.2).

### 2.3 The descriptor

1.4. The compiler reads descriptors through `crates/pdlang-control/src/control/ext.rs` (new: parse, validate, the class table;
no LLVM, so `harness/check_layers.py` is unaffected), builds the patch's `ExtInst` list (instance, class, constant creation
atoms, the size rule evaluated), makes the front end know the class (the names join `user_classes`, `pdtree.rs:1266`, as
abstraction stems do), and gives each node its let shape. A descriptor class is consulted in `libpd` / `pdlang` mode only; in
`hvcc` mode the class is refused as before.

### 2.4 The handle and the state block

One instance = one `t_object`-headed struct in `ext<K>_obj` (Pd's own layout, the external reads `x->x_obj.ob_outlet` and its
own fields), its heap `ext<K>_heap`, a `t_signal` array and a perform chain record in `ext<K>_sig` (a signal external only):
`n_in + n_out` `t_signal` structs whose `s_vec` point at the instance's `unit<K>_in<E>` / `unit<K>_out<P>` vectors
(`lower/unit.rs:15-16`), `s_n` 64, `s_sr` the init rate, `s_nchans` 1; `dsp_add` routines recorded as `(fn, args[<=16])`, at most
8 per instance. Names appear in `pdlang_block_info` (`docs/STATE-ABI.md`). Init order: the shim's `setup` of every class used,
every constructor in box order (`ext_new`), every `dsp` method, then the patch's `loadbang` chain, then ticks. The order of
`loadbang` and `dsp` is not fixed by this design: the oracle's host sends `pd dsp 1` BEFORE it opens the patch
(`harness/pd_io_driver.c:147-152`), so Pd's own order depends on where `canvas_loadbang` and `canvas_resume_dsp` run when a
patch loads; the five classes of 1.7 show no difference (their `dsp` only records the rate and the chain). Pd gives an unconnected signal inlet a scalar
vector filled from the field `CLASS_MAINSIGNALIN` names; the existing machinery that makes a float into a unit's inlet a constant
signal (`docs/DESIGN-block-unit.md` 4) does that, and the shim also stores a control float into that field as
`pd_floatforsignal` does (`src/m_class.c:819-826`). *Unknown:* whether an external reads that field itself in `perform`; the
five do not; checked per class by the generator's audio probe. The scalar of an `inlet_new` signal inlet is not in that field: a
constructor that gives it one (`pd_float` on the inlet it made) has it recorded in the descriptor's `inlet_scalars` (1.4), and the
lowering, not the shim, makes it the inlet's constant signal: an inlet nothing reaches whose scalar is not 0 gets a `sig~` of it, and
the message-driven `sig~` of a float message into the inlet starts at it (`lower/unit/ext.rs` `ext_unit_inlets`), so a signal or a
float that arrives replaces it as in Pd. The module keeps the rule that nothing calls the shim for control values at run time.

### 2.5 The signal seam

The unit-body-kind hook of `DESIGN-block-unit.md` 2.6 made concrete. `UnitClass` (`lower/unit.rs:63-67`) is today
`{ n_in, n_out, body: fn }` found by name; it becomes `{ n_in, n_out, body: UnitBody }` with
`UnitBody::Emitted(UnitBodyFn) | UnitBody::External(ExtId)`, and `unit_class(name)` (`unit.rs:71`) takes the patch's descriptor
table. The callers are `lower/build.rs:998`, `lower/delay.rs:641,659`, `lower/resolve.rs:165,521-522` and `unit.rs:268`: all
change in DE3. The body of an `External` unit is one call, `pdlang_ext_perform(inst)`, emitted at `unit.rs:496-508` where the
emitted bodies are called; the cut, levels, taps, `UnitOut` seeds and the cycle check are unchanged and apply to the external as
to `fft~`. Two additions the external needs and `fft~` did not:

- **A unit with no signal outlet** (`avg~`, `peakamp~`) is never read by a tree, so the walk of `build_plan` never reaches it.
  An external unit is a **sink unit**: always instantiated, its inputs fed in the segment of its level, called once per tick in
  `pd_dsp_order`, and counted in `sinks` of the last segment's roots (its position among units follows `delay.rs`'s
  `pd_order_src`, to which the ext classes are added, and the `pd_sigctl_src` skip of control sources that `params.rs:1041`
  names: a signal object with a control outlet is not a control source).
- **A unit that emits control messages from `perform`** (`avg~` does not; `peakamp~`'s `perform` calls `clock_delay`): see 2.7.

A patch with a signal external takes the unit rules unchanged: the host call size `n % 64 == 0` until the staging queue lands,
host messages at the tick start (section 3), no reblocked canvas around it (refused by name until the region unit exists), the DSP-loop
check.

### 2.6 The control seam: the exact change

In `crates/pdlang-control/src/control/queue.rs`:

```rust
// QStmt, after Recur:
/// Call method `method` of external instance `inst` ([`QueuePlan::exts`]) with the message's floats `args` (a bang has none).
/// The shim's outlet calls re-enter the dispatch through [`QExtOut::proc`] depth first.
ExtCall { inst: u32, method: u32, args: Vec<QV> },

pub struct QueuePlan { ..., pub exts: Vec<QExt> }      // empty on every earlier plan: layout and IR unchanged

pub struct QExt {
    pub node: usize,                  // the patch node
    pub class: String, pub setup: String, pub creation: Vec<QAtom>,   // constants
    pub methods: Vec<QExtMethod>,     // { selector, shape: Vec<QShape> }, the resolved ones the patch calls
    pub outs: Vec<QExtOut>,           // { outlet, shape: Vec<QShape>, proc: u32 }  one QProc per declared shape
    pub clocks: u32, pub heap_msg: u32,
}
// QTarget gets: pub ext_clock: Option<(u32, u32)>   // (instance, clock): the target a clock's queue node runs
```

`QueuePlan::capacity` (the queue-node count, `queue.rs:406`) gains one node per external clock and per `perform`-time outlet
slot (2.7). The simulator arm is `send_inner`'s `if is_ext_box(n) { return self.ext_q(node, n, inlet, msg, out, depth); }`
(`qsim.rs:1221`, after the `takes_sym_id` check), in a new `control/ext_q.rs`: it resolves the method, pushes
`QStmt::ExtCall`, builds (once per outlet and shape) the shared `QProc` whose body is the downstream propagation the simulator
already produces for a built-in object's outlet (`send` to each connection in Pd's order). The reference machine (`queue.rs`'s
interpreter) takes an `ExtHost` trait object for `ExtCall` so unit tests run a scripted external without C. Lowering
(`queue_gen.rs`): an `ExtCall` is a call of `pdlang_ext_call(frame{base, pctx, ts}, inst, method, argc, atoms)`; the callback
table the init code stores holds the internal function `pdlang_q_ext_emit(base, pctx, ts, inst, outlet, shape, args...)`, a
`switch` over `(inst, outlet, shape)` calling `pdlang_q_p<proc>` (`queue_gen.rs:54-100`). A function-pointer table is right
here: the callee is an external's C, which cannot name an internal LLVM function.

The files a statement change touches (`git grep -ln 'QStmt::StoreAt\|QE::CellAt' crates`): `lower/queue_gen.rs`,
`control/{bounds,build_queue,qsim,queue,range,t4,text}.rs` and the test file `mtabrange_tests.rs`; with `QueuePlan`
fields, also `control.rs`, `lower/abi.rs`, `lower/build.rs`, `lower/queue_init.rs` (the `tabp_dones` users).

### 2.7 Clocks, and messages an external emits from `perform`

Two contexts call `outlet_*` and `clock_*`: a message method or clock callback (**method context**, the queue is dispatching)
and `perform` (**perform context**, inside a unit call).

- **Method context.** `outlet_*` -> depth-first callback (1.2). `clock_delay(c, ms)` / `clock_set` / `clock_unset`: a queue node
  of `QTarget { ext_clock: Some((inst, c)) }` is inserted at Pd time `cur + ms` (`cur` = the dispatched node's time), replacing a
  pending node of the same clock (Pd's `clock_set` unsets first, `src/m_sched.c:88-95`); the node's body is
  `ExtCall { method: clock c }`, which the shim runs as `clock->c_fn(owner)`. The node count is fixed (one per clock).
- **Perform context.** `clock_delay(c, 0)` from `perform` is Pd's idiom for "emit after the DSP tick" (`peakamp~`; `tabplay~`
  does the same, which pdlang already lowers: `build_pd_tabpdone_kernel`, `lower/queue_init.rs:2456-2480`: the clock is queued
  at Pd's time `A`, the next tick start, in per-sample call order). The shim, seeing the `PERFORM` frame, calls the same
  scheduling function with `A` as the time. An `outlet_*` called directly in `perform` is **scheduled, not run**: the
  shim writes it as a queue node of the `(inst, outlet, shape)` target at time `A` through the `sched_out` entry of the
  callback table (the way `env~` / `threshold~` queue their messages, `QEnv`, `queue.rs:321-340`). So a message from `perform`
  is delivered at the next tick start, where Pd delivers it mid-tick (a deviation row: it matters only to a downstream signal
  object that would read the new value later in the same tick). Per-instance cap `heap`-style: `emit_slots` nodes (default 8);
  an overflow drops the message and posts once.
- `clock_getlogicaltime` / `clock_gettimesince` read the queue's Pd time (the logical clock the queue keeps, `control::pd_tpt`).

### 2.8 Build, link, header

`externals/` (new directory): `shim/pdshim.c`, `include/m_pd.h` (Pd's, vendored with its licence), `src/<library>/<class>.c`
(vendored unmodified with licence and a `PROVENANCE` line: upstream path, commit, sha256), `descriptors/<class>.desc`,
`build.sh`. `pdlang -c -emit-header` lists the setup symbols and the ext ABI version in the header (`driver/header.rs`);
`examples/host-c/build.sh` is unchanged (`tone.pd` has no external) and the harness builds the classes it links itself
(`harness/plibpd.py` `ext_link_objects`); a user's build is `externals/build.sh` (2.9).

### 2.9 The built library, the header and what linking costs (measured)

`sh externals/build.sh native|wasm32|arm <outdir>` writes `<outdir>/libpdlang_ext.a`: the shim and one object per class of
`PD_LOWERED_EXTERNALS` and `PD_LOWERED_CONTROL_EXTERNALS`, all with the harness's `EXT_LINKED_FLAGS` (`-O2`, IEEE) plus
`-ffunction-sections -fdata-sections`, and `<outdir>/classes.txt`. **21 of 21 classes build for each of native, wasm32 and
arm.** One class did not at first: `phasewrap~` on wasm32 and arm, `error: use of undeclared identifier 'SHARED_LOWOFFSET'`
(cyclone's `shared.h` names the byte order of a `double` only for Linux, the BSDs and Windows); `build.sh` passes
`-DSHARED_HIOFFSET=1 -DSHARED_LOWOFFSET=0` for those two little-endian targets, with no change to the vendored file. A class
that fails to compile is named with its first error in `classes.txt` and the script exits 1; the compliance suite's library build (`make -C tests extlib`, the `-extlib` rows) fails then.

- **wasm32 flags** (settled; `docs/TOOLCHAIN.md`): `-mllvm -wasm-enable-sjlj -mexception-handling -mllvm -wasm-use-legacy-eh=false`
  for the library; wasmtime 50 refuses the legacy `try` form clang emits by default. wasi-sdk 34's sysroot carries
  `libsetjmp.a`, so the shim keeps its `setjmp` / `longjmp` and the host links `-lsetjmp`. The `choice` patch
  (`pextlib_f_choice_heapfull`) reaches the heap-full exit under wasmtime and posts the same line as natively, so no
  other exit mechanism was needed.
- **Renders.** The ctx hosts (`pdlang_ctx_shim.c`, `pdlang_ctx_shim_wasm.c`) are the render hosts of a ctx module: the
  `pdlang_render` hosts speak the render ABI, which refuses a patch with a block unit (`avg~ ... does not build the render
  ABI (use the ctx ABI) yet`). Six patches (`avg~` from `phasor~` and `noise~`, `lrshift~` from `phasor~`, `noise~` and
  `sig~`, `choice`) render **equal bit for bit native vs wasm32** (94 blocks of 512 frames: a ctx with a unit takes
  multiples of 64, and 480 is not one: it renders silence). Native is built with `-march=x86-64`; the default
  `-march=native` can use fused multiply-add, which wasm32 does not. Only the `choice` patch links libm (`log`, `sqrt`:
  glibc natively, wasi-libc on wasm32) and it renders equal too; a class that calls `log`, `pow` or `fmod` in the
  rendered path would differ by what the two libraries differ by (U6), which is why the patches avoid `osc~`'s cosine table.
- **The header.** `-emit-header` declares the `pdlang_ext_*` imports (`header.rs`
  `EXT_IMPORTS`, from the signatures of `pdshim.c`), with the comment block that names each class, its setup symbol and
  the library. A patch without externals gets the header byte for byte as before (a unit test on `examples/host-c/tone.pd`).
- **Linking for thumbv7em.** An `avg~` patch (`-fmath=host -fprecision=single`) links with `arm-none-eabi-gcc`; sizes and the
  soft-double and libm calls of each class are in `docs/OWL-PROFILING.md` section 11. `.text` +14,552 bytes over the same
  graph without the external (`--gc-sections`), `.bss` +175,256 (the shim's state), no soft-double helper the baseline lacks.
- **An integer pair for the clock entries.** `pdlang_ext_set_systime` and `pdlang_ext_clock_take` take
  and return a `double`; in the `peakamp~` image the soft-double calls of the clock path are in `clock_delay`,
  `pdlang_ext_clock_fire`, `pdlang_ext_clock_take`, `peakamp_dsp` / `peakamp_new` and two functions of the object. The helper
  *set* the link holds does not change (the object's own double queue time under `-fprecision=single` and any stdio need the
  same helpers), so an integer pair would save no code size; it would save the calls per tick of a patch that has a clock
  class, which is a cycle count not measured on the pedal. Revisit it when a pedal run of a `peakamp~` patch shows those calls.

### 2.10 The descriptor path

A user's own external reaches the compiler as a descriptor file, without a change to the compiler: `pdlang -c
--ext-path=<dir> patch.pd` (repeatable, also `--ext-path <dir>`; the render commands take it too, which `harness/plibpd.py
--pdlang-arg=--ext-path=<dir>` passes).

- **Search order.** After the load, `compile::build` (`crates/pdlang-codegen/src/compile.rs`, `with_ext_path`) hands the
  class names of the loaded patch's boxes (abstractions and sub-patches inlined) to `ExtClass::load_ext_path`
  (`crates/pdlang-control/src/control/ext.rs`): for each name, the first `<dir>/<class>.desc` in command-line order is read,
  validated by the same `parse_descriptor` as the built-in ones and registered; `ext_class` then answers a loaded descriptor
  before a built-in one, so a loaded descriptor of a built-in class replaces it, with one `pdlang: warning:` naming both
  files. A descriptor equal to the built-in one (a directory holding a copy of `externals/descriptors/`) is not
  registered: the class stays built in, with no warning. This runs before the driver's class check (a loaded class is a
  known one) and the lowering. A name `cyclone/<class>` is searched for as `<class>` (`control/desugar.rs`
  `cyclone_prefixed_external` renames the box once the class is known), so a patch that writes only the prefixed name finds the descriptor; any other name with a path
  separator, or one that starts with a dot, is not searched for. libpd / pdlang mode only: hvcc mode loads nothing and
  refuses the class as before.
- **The exact file name.** A descriptor is found by its exact file name, whatever the filesystem's case rule: each
  directory is listed once per compile (`read_dir`; one that cannot be listed is an error naming it), and a dir holds
  `<class>.desc` only when one of its entries has that name byte for byte (`desc_in_listing`). Opening
  `<dir>/<class>.desc` directly would, on a case-insensitive filesystem (macOS's default APFS), give vanilla's `clip~`
  cyclone's `Clip~.desc`, and the compile would stop on the `class` key check; with the listing `clip~` stays vanilla's
  built-in class and `Clip~` loads its descriptor, each its own class (`extpath_tests.rs`
  `vanilla_clip_and_cyclone_clip_are_two_classes`; the listing test pins the macOS case on any host).
- **The registry is the process's.** The control plan runs on a thread of its own (`ControlPlan::build`, a larger stack), so
  a thread-local table would not reach it; loaded descriptors go into one process-wide list that is never shrunk (the
  `&'static ExtClass` a lookup returns stays valid). The command-line driver compiles one patch per process; unit tests load
  classes under names no other test uses: the fixture descriptors `harness/testdata/extpath/fixtures/pfx*.desc`
  (one per shape the lowering builds: a signal unit with inlet scalars, a mixed unit with and without a clock, control
  classes with forwarding and float inlets, list outlets of one and two atoms; no C defines them, the tests read the IR,
  the queue plan and the header) or descriptors a test writes to a temp dir.
- **The derived kinds.** Lowerability is read from the descriptor's lets (`ExtClass::kind`), not from a class list: a class
  with a signal let is a unit (the signal seam, 2.5); one with no signal let is a control class (the queue calls it, 2.6);
  a unit is also a call target (mixed) when it has a clock or when every outlet is a message one (at least one), so that
  what it sends reaches the patch only as messages (`avg~`, `peakamp~`). A class that sends from `perform`, or that has a
  clock and a signal outlet, is not lowered: its load is an error. `externals/descriptors/` holds the embedded descriptors
  byte for byte, and they derive `bob~` and `lrshift~` units and `choice` a control class (a unit test,
  `extpath_tests.rs`). No reader uses a class list: every one asks the descriptor (`ExtClass::is_unit`,
  `is_control`, `is_mixed`; `control/build_queue.rs` `pd_ctl_outlet`, `lower/delay.rs` `ctl_outlet`, `lower/resolve.rs`),
  and the harness reads the kind a library manifest gives (`harness/ext_descgen.py` `MANIFEST` for the core's classes).
- **Errors.** A `<dir>` that is not a directory, in every mode (`the --ext-path directory '<dir>' does not exist or is not
  a directory`: a mistyped folder that silently loses a class is worse than for `-I`); a descriptor that fails validation
  (`<file>: ` and `parse_descriptor`'s text, which names the class and the key); a file named for another class (key
  `class`); a class the lowering cannot build (`kind`'s reason). A class with no descriptor anywhere keeps the
  `unsupported object class` error, with the note `no '<class>.desc' in the --ext-path directories (...)` (in hvcc mode the
  note says that hvcc mode reads none).
- **What a user links.** `-emit-header` names a loaded class's setup symbol and its descriptor's `library` line, says it is
  not in `libpdlang_ext.a` (which holds the built-in classes only) and that the user links its own C, and declares its
  setup function apart from the built-in classes'. For a class the library does not build, the user compiles the external's C
  with `-DPD` (as Pd's `extra/makefile.subdir` does; Pd's `loop~.c` defines its class only under it, and
  `harness/ext_descgen.py` compiles with it too) and `-I externals/include`, and links it before `libpdlang_ext.a`, which
  holds the shim (docs/USER-GUIDE.md, "Your own external").
- **The test external.** Pd's `extra/loop~/loop~.c`, vendored unmodified as `externals/src/pd/loop~.c` (a PROVENANCE line)
  but in neither `externals/descriptors/` nor `externals/build.sh`; its descriptor is
  `harness/testdata/extpath/descriptors/loop~.desc`, written by `ext_descgen.py --class 'loop~' --setup
  loop_tilde_setup --src externals/src/pd/loop~.c` (`test_ext_descgen.py` checks it byte for byte). The 12 `p301` patches
  of the suite's `tests/cases/extpath.mk` (`tests/patches/extpath/`) render it bit for bit as libpd does (`exact`) with a
  line-exact trace in both pd modes.
- **Not done.** A message that calls a method of a unit with signal outlets (`loop~`'s `set` and `bang`) is refused as for
  every unit (only a float, the inlet's scalar, is lowered; 2.5): the mixed path treats every outlet of its class as a
  message one, so it does not serve such a class. `dev queue-diag` does not take `--ext-path`.
- **The cyclone repo.** The cyclone externals also live in their own repository, `pdlang-cyclone` (beside
  this one), written to be copied as the template of another externals library: the vendored C verbatim under `src/` with
  `PROVENANCE` and `licenses/` (the repo's own files are GPL-3.0-or-later), `manifest.txt` (one row per class: setup, source,
  upstream path, licence, kind, `heap_msg`, creation-argument vectors; and the library's include directories, cross-target
  flags and library name: everything library-specific), `descriptors/` (committed), `tests/signal`, `tests/pd` and `tests/lib`
  (patches that create a cyclone class), `tests/suite/` (those patches as a family of the compliance suite, written by its
  `scripts/gen_suite.py`) and a Makefile with no cyclone logic. Its targets run in this project's image with `PDLANG=<checkout>` and write only under `O=`: `descriptors`
  (`harness/ext_descgen.py --manifest`, the bring-your-own path over a whole manifest: the 65 descriptors equal
  `externals/descriptors/` byte for byte), `check-descriptors`, `check-lets` (`ext_descgen.py --check --manifest`), `lib
  TARGET=native|wasm32|arm` (`externals/build.sh --classes`: the classes alone, linked beside the shim alone, `build.sh
  --shim-only`), `check-provenance` and `check`. This tree pins the repo's git tree in `ci/cyclone.pin` and mounts it
  read-only from `PDLANG_CYCLONE_SRC`; the leg `cyclone-ext` (not in `quick` or `full`, which never read the repo) checks the
  pin, runs `make check`, the arm pool checks and the repo's `make suite`: its family through `make -C tests validate
  check` with `--ext-path=<repo>/descriptors` and the repo's C, the `tests/lib` patches also linked with a library of their
  classes and the shim alone (`ci/README.md`). The repo also
  holds cyclone's census (`census/ext_census.py`, its `docs/EXTERNALS.md`) and the tests of its classes through the shim.
  Pd's `extra/` classes (`lrshift~`, `bob~`, `loop~`, `choice`) stay here: they are vanilla Pd's and the core's test
  externals for the descriptor and link path.
- **What the core holds.** The compiler embeds only Pd's `extra/` descriptors (`DESCRIPTORS` of `control/ext.rs`: `bob~`,
  `choice`, `lrshift~`; `externals/descriptors/` holds those three and `externals/build.sh` builds them): a cyclone class
  lowers only from a descriptor loaded with `--ext-path` (the pdlang-cyclone repo's `descriptors/`), and a box of one
  without it is an `unknown object class`. The core's tests and legs create no cyclone class: the unit tests use the
  built-ins, `loop~` and the fixture descriptors (above), and the compliance suite's `tests/cases/externals.mk` (its `-extlib` rows and `make -C tests extlib` among them) the built-ins. The
  compiler reads no class name of an externals library: a method a descriptor lists is a call (`scale`'s `classic`
  among them, measured against libpd by the repo's `p273a33_scale_classic` row). The class lists of `classes.rs`
  (`PD_LOWERED_EXTERNALS`, `PD_LOWERED_CONTROL_EXTERNALS`, `PD_LOWERED_MIXED_EXTERNALS`) are read by no test, harness
  or compiler path, and leave with the next change to that file.

## 3. Deviations and constraints

**Deviation rows** (`docs/DESIGN-compat.md`; `PDLANG_DEVIATIONS`, `pdparse.rs:280`, gates those that are pdlang-mode only):

1. **Host messages at the tick start** in a patch with a signal external (a unit): the existing `sample-clock` row's
   "Block units" sentence applies unchanged (libpd mode does this anyway). A patch whose externals have **no signal let**
   (`choice`) has no unit, no cut, and keeps sample-accurate delivery.
2. `ext-heap-cap`: a message-time allocation beyond `heap_msg` is dropped with one post; Pd's allocation never fails.
3. `ext-outlet-shape`: an emission of a shape the descriptor did not declare is dropped with one post.
4. `ext-perform-out`: a message an external emits from `perform` is delivered at the next tick start.
5. `ext-no-reentry`: a feedback path from an external's outlet to its own inlet through control objects is refused at compile time
   (Pd recurses to its stack limit).
6. `ext-post`: `post` / `pd_error` text goes to the print hook as a console line; compared by value like every console post.

**What a patch with an external cannot do.** Use it in `-fcompat=hvcc`; create or load an external at run time; use a class the
selection rule refuses (GUI, files, threads, named state, proxy inlets, `malloc`, wall clock); send a run-time symbol or a list
of run-time length into a method (`QUEUE_SYMID_REFUSAL`, `qsim.rs:1238`);
put a signal external in a `switch~` or reblocked canvas (refused by name until the region unit exists); feed it a multichannel
signal (pdlang's signals are mono: one channel); run two ctxs of the patch concurrently on two threads (the shim's current-ctx
pointer); expect the external's `getbytes` to fail; expect `post` ordering relative to `[print]` beyond the queue's own order;
supply an external of its own (arbitrary externals remain out of scope: a descriptor the generator wrote and the project
committed is the only entry).

**Constraints inherited:** one host-allocated ctx, no internal allocation, caps where Pd is unbounded; `n % 64 == 0` per
`pdlang_process` call for a patch with a signal external until the staging queue lands; DSP-loop check and `delread~`-pair refusal
(`lower/delay/unit_pairs.rs`) apply to external units; no fast-math in pdlang's output (the external's C is compiled without it).

## 4. The prototype

### 4.1 What was built and what it showed

`proto/shim.c` (270 lines, 235 of code) + `proto/descgen.c` (34 lines) implement the shim of 1.4 for five real sources, compiled
unmodified against Pd's own `m_pd.h` with the host `cc`. Each class's `setup` and constructor ran and the descriptor printed;
real libpd (harness `pd_classes.c` + the cyclone setups) created the same objects and the lets matched in every one of the
five (`proto_desc_out.txt` vs `proto_oracle_out.txt`): `avg~` `s`/`c`, `peakamp~` `sc`/`c`, `lrshift~` `s`/`s`, `bob~` `sss`/`s`,
`choice` `c`/`c`. A run mode drove `avg~` (3 ticks of a ramp, then `bang`: 0.815 = the mean absolute value, `proto_run_out.txt`) and
`peakamp~ 10` (10 ticks: `clock_delay` called from `perform`, the clock fired, `outlet_float` 1.13) through `dsp`, `perform`,
a message method and a clock.

**Beyond the census** the five needed: the macro-hidden functions (`class_doaddfloat` behind `class_addfloat`,
`class_domainsignalin` behind `CLASS_MAINSIGNALIN`, the casting wrappers `class_addbang` etc. which a definition must `#undef`),
the data symbols (`s_float`, `s_signal`, `pd_compatibilitylevel`), and two behaviours the census cannot show, each of which cost
a failed run: `gensym("signal")` must be the same pointer as `&s_signal` (without it `lrshift~`'s outlet and `avg~`'s main inlet read as
control), and `dsp_add`'s chain keeps the routine as `w[0]` with the arguments after it (`perform` reads `w[1]`). A class
creation call that takes a typed float needs a typed call (the prototype covers none / one / two float arguments; the shim proper
ports Pd's marshalling). The shim stayed within 270 lines for five classes.

### 4.2 Not shown

`outlet_*` into a downstream (the prototype prints the call), the ctx-resident tables, `setjmp` frames, `pd_typedmess`
marshalling beyond floats, `inlet_new` with a destination other than the owner (the proxy pattern, refused), and anything on the
device. The `bob~` SER of 1.6 is host `cc` against host `cc`, not against libpd.

## 5. Build plan

A class with a descriptor (built in, `externals/descriptors/`, or loaded from `--ext-path`, 2.10) whose kind the lowering
builds is a lowered external (`is_lowered_external`, `crates/pdlang-control/src/control/classes.rs`); its rows vs libpd
with the real external loaded are the compliance suite's `tests/cases/externals.mk`, and an externals library's rows
are `cyclone-ext`'s suite family.

## 6. Escalations

The design's open questions are in section 7.

## 7. Questions, unknowns and defects found

- **U1** The production shim's size (estimate 900-1200 lines) and the real cost of the `pd_typedmess` port.
- **U2** Whether the `ExtCall` arm survives every analysis that reads pass 0 of `bq_passes` (1.2).
- **U3** The `-ffast-math` margin against the image's own `libpd.a` build of `bob~` and `choice`: only the host-gcc `bob~` run is measured (inf).
- **U4** How `post` / `pd_error` text reaches the trace in pdlang (the print hook's label and atom form): the leg compares console posts by value, so the form is free; line-exact is open.
- **U5** Whether any external reads the `CLASS_MAINSIGNALIN` field in `perform` (2.4).
- **U6** OWL: the block size a pdlang patch is called with, the device time of any external, the flash cost of newlib's libm and soft-double (the unit design's U2, still open).
- **U7** The 7 unmapped cyclone names, and the admitted classes the generator may still fail to describe (a variadic with no fitting size rule, a perform-time allocation).
- **U8** `sigmund~`-class heap rules (arguments a 4096-point window): the first variadic-size class, not among the five of 1.7.
- **U9** `proxy inlets` (11 classes) need `inlet_new` to a second object and message forwarding; designed no further, refused in v1.
- **U10** Pd's order between `loadbang` and an object's `dsp` method when a patch opens with DSP already on (2.4).
- **U11** Whether `pdlang_ext_*` calls from a unit body need the object's `--symbol-prefix`; the callback table makes the shim -> pdlang direction prefix-free, the pdlang -> shim names are prefixed by the build script (`externals/build.sh`).
- **D1 (defect in the inventory)** `libinv` counts `lrshift~`, `bob~`, `choice`, `loop~`, `sigmund~`, `bonk~`, `fiddle~`, `pique` as vanilla (`vanilla-0.56-5.tsv:251-260` "refused: unsupported object class"), though they are externals shipped in `extra/`: the three Pd-extra classes of 1.7 are therefore already "known" and refused today by name, not unknown.